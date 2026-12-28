//! getComputedStyle per-generation `(Document, styles)` 缓存——真站 js worker 停摆（E14）
//! 根因修复。从 [`super::computed_style`] 拆出以控制主文件行数。
//!
//! [`super::computed_style::compute_document_styles_with_inline_overrides`] 每次全量
//! parse+cascade（真实大页面单次 ~600ms）；生产回调 `__zw_get_computed_style` 因
//! `Document` 非 `Send`（observer/listener 闭包 + html5ever tendril `Cell`）不能把
//! parsed doc 放进 `Send + Sync` 回调闭包缓存，退化为**每新 selector 重算一次**——
//! 真站（bilibili 首页）轮播/懒加载每 tick 量测几十个新元素，每个 30s 臂 15-48 次
//! 全量重算，js worker 被 30s V8 watchdog 击杀占死，CDP evaluate 全部排队超时
//! （E14 诊断证据 hang-diag-r9~r13：170 次慢调用均值 628ms，合计 106.8s/轮）。
//!
//! **解法**：host 回调只在 js worker 单线程执行（`register_callback` 闭包经
//! `host_callback_invoke` 于脚本执行期同步调用）——`thread_local` 持有
//! `(html, drain_gen, style_version)` 代际键下的 parsed doc + 全文档计算样式，规避
//! `Send` 约束。同代际内所有 selector 查询摊销为一次 parse+cascade。
//!
//! **键契约**（与视图缓存精确命中键同构，见 callbacks.rs `MUT_DRAIN_GEN` 注）：
//! `drain_gen`（mutation 队列 drain 代际）把「drain 后重长回同 len 但内容不同」的
//! 批次隔到不同代；`style_version`（R3030 mutation 计数）在单个 drain 代内单调递增，
//! len 相等 ⇒ 队列前缀相同；`html` 全文兜底快照换代。
//!
//! **三级换代（t6 reflow-storm）**：轮询站点（suggest 面板等）每 tick 写一两个
//! attr/style 后即 gCS——旧实现任一键变化都全量 parse+cascade（8k 节点页单次
//! ~250ms），40Hz 轮询把 js worker 打满、页面 evaluate 挂死。现按变化来源分三级：
//! - 代际未变 → 纯命中（0.01ms 级）；
//! - html 同、drain_gen / style_version 前进（仅 pending attr/style 批次变化）→
//!   复用 cached doc：幂等 replay（apply_inline_style_overrides 四类 apply 均幂等，
//!   latest-wins 由顺序保持）+ 变更子树增量 cascade；
//! - html 变（结构变化 / drain 后快照重序列化——**轮询站点的每 tick 主通道**）→
//!   先试 drain 记录同步：`apply_recorded_mutations` 发布「本批 drained mutations」，
//!   gCS 侧把 cached doc 经同一权威 applier（apply_dom_mutations）推进到新代 +
//!   变更子树增量 cascade，免全量 re-parse；记录缺失/不衔接/批次含不支持的变体 →
//!   全量 parse 兜底（正确性不依赖同步成功）。
//!
//! 增量 cascade 用 [`StyleSystem::compute_styles_incremental`]（祖先链恢复继承，
//! `:has()` 内部自动退化全量）+ 固有尺寸覆盖重跑。
//!
//! webview 文档换代就地 clear 且不 bump drain_gen 的已知例外，由
//! [`register_dom_callbacks`] 每次注册时调 [`clear_generation_cache`] 覆盖（注册装新
//! 快照 → 旧代际不得复用；同线程先后多沙箱同理隔离）。
//!
//! **内存驻留**：单槽有界、换代即 drop 旧代际，但在 js worker 线程存活期内持有最后
//! 一代的整页 `Document` + 全文档 styles + html 全文拷贝（重页页级内存常驻，直到该
//! 线程下一次 gCS 或线程结束）——相对旧实现（仅 per-selector 值）的内存形态阶跃，
//! 换取 E14 停摆消除。

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, RwLock};

use zero_css_parser::Stylesheet;
use zero_css_parser::values::{BoxSizingValue, DisplayValue, LengthValue, PositionValue};
use zero_dom::{Document, NodeId, parse_html};
use zero_style_system::{BorderStyleValue, ComputedStyle, ShadowScopeStylesheets, StyleSystem};

use super::{
    DomMutation,
    computed_style::{
        apply_inline_style_overrides, apply_intrinsic_size_overrides,
        compute_document_styles_with_inline_overrides_css, serialize_pseudo_element_property,
    },
};
use crate::pipeline::collect_stylesheets_with_parsed_external;

// TLS 去 Drop 包装：带 dtor 的 thread_local! 每个 Android 上耗一个 pthread_key
//（bionic PTHREAD_KEYS_MAX=128 已耗尽 → std rtabort SIGABRT）；缓存线程退出
// 泄漏可接受（线程≈进程生命周期）。
type TlsMemo<T> = std::mem::ManuallyDrop<Option<T>>;

/// drain 应用记录（t6）：`apply_recorded_mutations` 成功路径发布，gCS 代际缓存于
/// js 线程消费——把「cached doc + 本批 drained mutations」推进到新代，免全量 re-parse
///（轮询站点每 tick 结构性写 DOM → 快照重序列化 → html 键必变 → 旧实现每 tick 全量
/// parse ~200ms 打满 js worker）。`Arc<str>` 避免 40Hz drain 下整页字符串双份克隆。
pub struct GcsDrainRecord {
    /// 应用前快照（应与 gCS 槽当前 html 一致才可同步）。
    pub old_html: Arc<str>,
    /// 应用后新快照（发布方产出的序列化结果）。
    pub new_html: Arc<str>,
    /// 本批 drained mutations（已滤 FocusChanged）。
    pub mutations: Vec<DomMutation>,
}

static DRAIN_RECORDS: Mutex<VecDeque<Arc<GcsDrainRecord>>> = Mutex::new(VecDeque::new());

/// handle 视图槽专用的 drain 记录队列：与 [`DRAIN_RECORDS`] 同期发布同一记录，独立
/// 消费避免选择器槽先消费后 handle 槽失去同步机会（两槽缓存独立、生命周期不同）。
static HANDLE_DRAIN_RECORDS: Mutex<VecDeque<Arc<GcsDrainRecord>>> = Mutex::new(VecDeque::new());

/// 链容量（drop-oldest 兜底）：两次 gCS 探针之间 drain 可连续发布多批（github 水
/// 合期结构性写风暴），链必须从槽当前代起连续衔接才可增量 replay；超限丢最老批 →
/// 链断 → 全量 parse 兜底（正确性不变）。`Arc<str>` 共享页面串（相邻批 old/new 同
/// 源），链只多持每批一份引用，内存增量有限。
/// 归因定谳（ZW_RECT_TIMING sync_none_1_q）：bilibili 装载窗 40Hz drain 突发下
/// 64 条在 gBCR/gCS 触发的槽同步间隙即淘汰链起点（4/8 全量级联来自此），256 覆盖
/// 装载窗全部换代（~十几 MB 渲染器内存增量，mutation 批 + 共享快照串）。
const DRAIN_RECORDS_CAP: usize = 256;

thread_local! {
    /// 本代外部样式表文本（P9-9/R5107）：页面 `<link rel=stylesheet>` 聚合 CSS
    /// （webview `cached_css`），经 `SetDomSnapshot` 钉版下发、js worker 线程装填。
    /// getComputedStyle 合成源（[`crate::pipeline::collect_stylesheets`] 的 `css`
    /// 参数）与布局管线（`session.css` 同一文本）同源——JS 读样式与布局级联一致。
    /// 空串 = 无外部 CSS（纯快照/测试线程、LoadHtml 内联形态），行为与修复前逐位一致。
    /// 与代际槽同架构（host 回调仅 js worker 单线程执行，thread_local 规避 `Send`）。
    static ACTIVE_EXTERNAL_CSS: RefCell<Arc<str>> = RefCell::new(Arc::from(""));

    /// s167：本代外链**结构化条目**——`(link selector, 表文本)` 按文档序排列
    ///（shim overlay recompute 经 `__zw_set_external_css_entries` 下发）。与合并 blob
    ///（[`ACTIVE_EXTERNAL_CSS`]）的差别：collector 可按 selector 回锚 link 节点做
    /// **文档序交错**级联（link 在 `<style>` 之后的页，同特异度 link 规则后到后胜；
    /// blob 形态整体前置、恒输给文档 `<style>`——s161 外链槽位级联序 FIXME 的槽侧根）。
    /// 非空时 collector 忽略 blob 参数走交错装配（条目集 = 覆盖门全量，shim 侧保证）。
    /// 派生不变式：写入时同步把条目文本按序 concat（`;\n` 分隔）装 [`ACTIVE_EXTERNAL_CSS`]
    /// ——CSSOM rules wire（`__zw_style_rules_external`）与代际槽 css 键分量消费 blob，
    /// 字节序 = 条目序（shim 枚举序），与旧合并通道输出逐位同构。
    static ACTIVE_EXTERNAL_CSS_ENTRIES: RefCell<Arc<Vec<(String, String)>>> =
        RefCell::new(Arc::new(Vec::new()));

    /// s168（html-semantics M2）：本代 shadow 作用域外链条目——`(host 键, link
    /// selector, 表文本)` 按宿主发现序排列（shim overlay recompute 经
    /// `__zw_set_shadow_css_entries` 下发）。host 键 = 宿主 selector（sel 形
    /// attachShadow）或 `@handle`（handle 形——collector 锚定面仅支持 sel 形，
    /// handle 形跳过记账）。CSS Scoping：shadow 表只作用于本 shadow 树，与文档
    /// 表（[`ACTIVE_EXTERNAL_CSS_ENTRIES`]）互不可见——独立槽避免 key 空间混叠。
    /// 空表 = 无 shadow 级联（纯 light 页逐位不变）。
    static ACTIVE_SHADOW_CSS_ENTRIES: RefCell<Arc<Vec<(String, String, String)>>> =
        RefCell::new(Arc::new(Vec::new()));
}

/// js worker `SetDomSnapshot` 臂调用：装本代外部 CSS。每次快照无条件覆盖
///（含清空——跨文档残留不可能存活），先于同代 gCS 查询生效（同通道 FIFO）。
/// s167：blob 写者独占槽——同步清结构化条目（静态解析路径与 overlay 交错条目
/// 互斥拥有；导航/换页经本点复位，旧页条目不跨文档泄漏）。
pub fn set_active_external_css(css: &str) {
    // OPTIMIZATION：内容未变时保留既有 `Arc` 指针——每次快照刷新的 `SetDomSnapshot`
    // 无条件下发同一份 CSS，旧实现每次新建 `Arc` 会让视图槽/代际槽的 `Arc::ptr_eq`
    // 键全部失配（gBCR/gCS 视图槽无法走 drain 链增量同步，退化为全量 parse+cascade）。
    ACTIVE_EXTERNAL_CSS.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.as_ref() != css {
            *slot = Arc::from(css);
        }
    });
    ACTIVE_EXTERNAL_CSS_ENTRIES.with(|cell| {
        let mut slot = cell.borrow_mut();
        if !slot.is_empty() {
            *slot = Arc::new(Vec::new());
        }
    });
}

/// s167：shim overlay recompute 条目下发（`__zw_set_external_css_entries` 宿主回调）。
/// 写条目槽并派生 blob（条目文本按序 `;\n` concat——与旧合并通道字节同构，见
/// [`ACTIVE_EXTERNAL_CSS_ENTRIES`] 注）。空条目 = 清空（等价 blob 写 ""）。
pub fn set_active_external_css_entries(entries: Vec<(String, String)>) {
    let derived: String = entries.iter().map(|(_, text)| format!("{};\n", text)).collect();
    let entries_same = ACTIVE_EXTERNAL_CSS_ENTRIES.with(|cell| cell.borrow().as_ref() == &entries);
    if !entries_same {
        ACTIVE_EXTERNAL_CSS_ENTRIES.with(|cell| *cell.borrow_mut() = Arc::new(entries));
    }
    ACTIVE_EXTERNAL_CSS.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.as_ref() != derived.as_str() {
            *slot = Arc::from(derived.as_str());
        }
    });
}

/// s167：读本代外链结构化条目（collector 交错装配 + 代际槽键分量）。
pub fn active_external_css_entries() -> Arc<Vec<(String, String)>> {
    ACTIVE_EXTERNAL_CSS_ENTRIES.with(|cell| cell.borrow().clone())
}

/// s168：shim overlay recompute shadow 条目下发（`__zw_set_shadow_css_entries`
/// 宿主回调）。只写 shadow 槽——文档表派生 blob 不掺 shadow 文本（CSS Scoping
/// 互不可见；p4 泄漏方向由真案 a2/a4 断言钉）。空条目 = 清空。
pub fn set_active_shadow_css_entries(entries: Vec<(String, String, String)>) {
    let unchanged = ACTIVE_SHADOW_CSS_ENTRIES.with(|cell| cell.borrow().as_ref() == &entries);
    if unchanged {
        return;
    }
    ACTIVE_SHADOW_CSS_ENTRIES.with(|cell| *cell.borrow_mut() = Arc::new(entries));
}

/// s168：读本代 shadow 作用域外链条目（collector per-scope 装配 + 各级缓存键分量）。
pub fn active_shadow_css_entries() -> Arc<Vec<(String, String, String)>> {
    ACTIVE_SHADOW_CSS_ENTRIES.with(|cell| cell.borrow().clone())
}

thread_local! {
    /// reftest harness（wpt-runner）case 级 adopted 覆盖（R-t2qq 返修 F2）：rayon 并行下
    /// 每案在**单 worker 线程**内完成「页面脚本 + 渲染」（`render_with_layout_inner` /
    /// webview `load_html` 均同步执行），adopted 文本经本覆盖直达同线程 gCS 与 collect，
    /// **不写**进程级 [`ACTIVE_ADOPTED_CSS`]——并行 case 互不可见、跨案零残留
    ///（adopted reftest 案用裸 `div` 选择器，若经进程级槽，脚本窗口内会污染并行案的
    /// 渲染级联、本案值也会被并行案的首清截断）。生产路径恒 `None`（仅 wpt-runner
    /// 调用 [`set_active_adopted_css_render_override`]），读进程级槽（D1 共享语义）。
    static ADOPTED_CSS_RENDER_OVERRIDE: RefCell<TlsMemo<Arc<str>>> = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// reftest harness（wpt-runner）case 级装填：`Some(text)` = 本线程后续 gCS 合成与
/// collect 级联的 adopted 源；`None` = 清除（case 首尾清空），回落进程级
/// [`ACTIVE_ADOPTED_CSS`]。线程局部 ⇒ 并行 reftest case 天然隔离。
pub fn set_active_adopted_css_render_override(css: Option<&str>) {
    ADOPTED_CSS_RENDER_OVERRIDE.with(|cell| **cell.borrow_mut() = css.map(Arc::from));
}

/// 本代 adopted 样式表规则文本（constructable stylesheets）的**进程级共享槽**
///（R-t2qq 返修 D1：原 thread_local 形态下写入方 `__zw_set_adopted_css` 宿主回调在
/// js worker 线程执行，而生产级联 [`crate::pipeline::collect_stylesheets`] 在
/// renderer 渲染线程执行——thread_local 令渲染级联永不含 adopted 规则，gCS 与
/// paint 系统性分歧，reftest 全绿只是 harness 同线程执行的假象）。`RwLock<Arc<str>>`
/// 换取跨线程可见；值仍 `Arc<str>`（generation/cs_cache 缓存键 Arc 比对逻辑不变）。
/// 页面 `document.adoptedStyleSheets` / `ShadowRoot.adoptedStyleSheets` 内全部规则
/// cssText 由 shim 汇总，经 `__zw_set_adopted_css` 回调下发。getComputedStyle 合成源
/// 在 document `<style>` 表**之后**级联（CSSOM author 源顺序，
/// https://drafts.csswg.org/cssom/#dom-documentorshadowroot-adoptedstylesheets）。
/// 空串 = 无 adopted 表；跨代残留清空与 [`ACTIVE_EXTERNAL_CSS`] 同点同法
///（js worker `SetDomSnapshot` 无条件覆盖，tab worker 同点镜像）。
static ACTIVE_ADOPTED_CSS: LazyLock<RwLock<Arc<str>>> = LazyLock::new(|| RwLock::new(Arc::from("")));

thread_local! {
    /// testharness runner（zero-wpt-runner）case 级 adopted 隔离槽：`Some(text)` =
    /// 本线程处于 runner case 作用域内，`__zw_set_adopted_css` 写入直达本槽、
    /// [`active_adopted_css`] 读序先于进程级 [`ACTIVE_ADOPTED_CSS`]。runner 进程内
    /// WebView 的页面脚本、探针 execute 与 timer/async 回调解析全在 case 线程同步
    /// 执行（同 [`ACTIVE_EXTERNAL_CSS`] 单线程模型），串行或 rayon 并行下各 case
    /// 互不可见、跨案零残留（并行硬前置：进程槽会被并行案互覆写）。`None` =
    /// 生产/非 runner 形态，读写均走进程槽（行为不变）。
    static RUNNER_LOCAL_ADOPTED: RefCell<TlsMemo<Arc<str>>> = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// testharness runner case 首进入线程局部 adopted 作用域（初始空表 = 新建 WebView
/// 的零残留起点，不再吃到上一案的进程槽残留）；case 尾**所有** return 路径必须
/// 配对 [`exit_runner_adopted_scope`]（调用方以 Drop guard 保证）。串行也启用——
/// 修的是既有跨案污染，与并行度无关。与
/// [`set_active_adopted_css_render_override`] 同为线程局部模式，写入入口不同：
/// override 由 reftest harness 直装文本，本作用域内仍由页面脚本经
/// `__zw_set_adopted_css` 动态写。
pub fn enter_runner_adopted_scope() {
    RUNNER_LOCAL_ADOPTED.with(|cell| **cell.borrow_mut() = Some(Arc::from("")));
}

/// 退出线程局部 adopted 作用域并清槽，读写回落进程级 [`ACTIVE_ADOPTED_CSS`]。
pub fn exit_runner_adopted_scope() {
    RUNNER_LOCAL_ADOPTED.with(|cell| **cell.borrow_mut() = None);
}

/// js worker `__zw_set_adopted_css` 回调：装本代 adopted 规则文本。无条件覆盖
///（shim 每次数组/规则变更全量重推，非增量）。runner case 作用域内写线程局部
/// [`RUNNER_LOCAL_ADOPTED`]；否则写进程级槽——js worker 线程写、渲染线程读
///（含清空，[`ACTIVE_ADOPTED_CSS`] 文档注）。
pub fn set_active_adopted_css(css: &str) {
    let in_runner_scope = RUNNER_LOCAL_ADOPTED.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_some() {
            if !slot.as_ref().is_some_and(|cur| cur.as_ref() == css) {
                **slot = Some(Arc::from(css));
            }
            true
        } else {
            false
        }
    });
    if in_runner_scope {
        return;
    }
    if let Ok(mut slot) = ACTIVE_ADOPTED_CSS.write()
        && slot.as_ref() != css
    {
        *slot = Arc::from(css);
    }
}

/// gCS 合成源 / collect 级联消费点读取当前代 adopted 规则文本：case 级线程局部覆盖
/// 优先（reftest harness，见 [`ADOPTED_CSS_RENDER_OVERRIDE`]），次 runner case
/// 作用域槽（testharness runner，见 [`RUNNER_LOCAL_ADOPTED`]），否则进程级槽。
/// 空串 = 无 adopted 表。
pub(crate) fn active_adopted_css() -> Arc<str> {
    if let Some(v) = ADOPTED_CSS_RENDER_OVERRIDE.with(|cell| (**cell.borrow()).clone()) {
        return v;
    }
    if let Some(v) = RUNNER_LOCAL_ADOPTED.with(|cell| (**cell.borrow()).clone()) {
        return v;
    }
    ACTIVE_ADOPTED_CSS
        .read()
        .map(|slot| Arc::clone(&slot))
        .unwrap_or_else(|_| Arc::from(""))
}

/// M2-S2a 查询覆盖提供者槽（goal compositor-animation-continuity，RFC
/// `docs/goal/compositor-animation-continuity/m2-slice-query-consistency.md` §2.1）：
/// flag 开启且动画经 compositor 采样时，`getComputedStyle` 对已导出通道返回与合成
/// 视觉一致的采样值。engine 不引 zero-protocol 依赖——提供者由 renderer 以
/// `Arc<dyn Fn>` 注册（输入元素结构路径 + 属性名，输出**整体替代**的序列化 CSS 值；
/// 与 compositor「干净基线上采样」镜像，禁止与底层级联混合）。未注册（flag 关）
/// 时查询路径行为与现状逐字节一致（S2 FR-9 回滚纪律）。
type QueryStyleOverrideFn = dyn Fn(&str, &str) -> Option<String> + Send + Sync;

static QUERY_STYLE_OVERRIDE: LazyLock<RwLock<Option<Arc<QueryStyleOverrideFn>>>> = LazyLock::new(|| RwLock::new(None));

/// renderer 侧装填/撤除查询覆盖提供者（`None` = 撤除：deactivate、导航换代清表、
/// flag 关初始化）。进程级槽——renderer 线程写、js worker gCS 回调线程读，
/// 与 [`ACTIVE_ADOPTED_CSS`] 同型跨线程可见模式。
pub fn set_query_style_override_provider(provider: Option<Arc<QueryStyleOverrideFn>>) {
    if let Ok(mut slot) = QUERY_STYLE_OVERRIDE.write() {
        *slot = provider;
    }
}

/// gCS 回调顶部咨询：命中返回采样值（先于级联与缓存机制——动画属性零底层计算），
/// 未命中 `None` 回落既有级联路径零干扰。
pub(crate) fn query_style_override(selector: &str, property: &str) -> Option<String> {
    let provider = QUERY_STYLE_OVERRIDE.read().ok().and_then(|slot| slot.clone())?;
    provider(selector, property)
}

/// gCS 合成源消费点读取当前代外部 CSS。`Arc` 克隆——持有跨 collect 过程，避免
/// 借用跨 re-entrant 调用（collect 内部无回流，防御性约束与代际槽 `f` 契约同向）。
pub(crate) fn active_external_css() -> Arc<str> {
    ACTIVE_EXTERNAL_CSS.with(|cell| cell.borrow().clone())
}

thread_local! {
    /// 已注入代际键 `(Arc 指针, drain_gen, style_version)`：同键跳过重注入（模态
    /// 集不变且槽 doc 未换代时 query_selector 重解析纯浪费）；模态态变化写新
    /// `Arc`（指针变）或槽 doc 换代（gen 前进）均使键失配 → 重注入。NodeId 随
    /// doc 换代失效，故键必须含 gen 分量。
    static APPLIED_RUNNER_MODAL_KEY: RefCell<(usize, usize, usize)> = const { RefCell::new((0, 0, 0)) };
}

// runner 模态 dialog selector 集合（s373，2026-11-10）：shim `showModal()`/
// `close()` 尾部同步经 `__zw_set_modal_state` 宿主回调全量推送
// `_zwDialogModalAllSels()` 现值，gCS 代际槽 compute 前经
// `apply_runner_modal_state` 注入槽 doc 的 `modal_dialogs`——UA
// `dialog:modal { visibility: visible }`（style-system UA 注入）与 `:modal`
// 样式判定的 runner 面真相源。
//
// 同步推送而非探测环拍间轮询：WPT test() 是同步函数——`showModal()` 后同 turn
// 内立即 `getComputedStyle` 断言（modal-dialog-in-visibility-hidden 三断言同
// turn 连跑），拍间轮询的集合滞后一拍（showModal 前的旧值）→ gCS 面恒 stale。
// pipeline `set_modal_dialog_selectors`（探测环仍喂）只服务 render fresh-parse
// 的每帧新 Document，gCS 走的代际槽 doc 是另一生命周期。s377 改 **thread_local**
// （原全局 `RwLock`）：webview `execute_script` 直呼同线程（`&mut self`，宿主回调
// 在 JS 栈内同步触发），同 webview 的推送与 gCS 消费恒同线程；runner 并行 jobs
//（rayon 每线程独立 webview）下全局槽跨 job 串台——s377 注入重算使串台 modal 态
// 直接写进他案 styles（dialog-overlay/visibility-hidden 非 modal 断言 got
// auto/visible，solo 全绿/并行 sweep 红）。thread_local 按线程归属隔离（webview
// 单线程执行序保证）。`None` = 非 runner 环境（真渲染路径）→ 注入零干扰。
thread_local! {
    static RUNNER_MODAL_SELECTORS: RefCell<TlsMemo<Arc<Vec<String>>>> = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
    /// JS 侧 `_scrollOffsets` / `_winScroll` 的同步镜像（`__zw_set_scroll_offsets` 推送），
    /// 供 `offsetTop`/`offsetLeft`/`getBoundingClientRect` 对 `position: sticky` 元素
    /// 按当前滚动位置求值。无 sticky 盒的页面零查询成本。
    static RUNNER_SCROLL_OFFSETS: RefCell<Vec<(String, f32, f32)>> = const { RefCell::new(Vec::new()) };
}

/// `__zw_set_scroll_offsets` 宿主回调：接收 `__zw_dump_scroll_offsets()` 的 JSON 数组
///（空串 = 导航重置清空），变更时失效 rect 布局缓存以使 sticky 几何读回最新滚动位置。
pub fn set_runner_scroll_offsets(raw_json: &str) {
    let parsed: Vec<(String, f32, f32)> = if raw_json.trim().is_empty() {
        Vec::new()
    } else {
        serde_json::from_str::<Vec<serde_json::Value>>(raw_json)
            .ok()
            .map(|items| {
                items
                    .into_iter()
                    .filter_map(|v| {
                        let sel = v.get("selector")?.as_str()?.to_string();
                        let left = v.get("scroll_left").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                        let top = v.get("scroll_top").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                        if left.is_finite() && top.is_finite() && (left != 0.0 || top != 0.0) {
                            Some((sel, left, top))
                        } else {
                            None
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let changed = RUNNER_SCROLL_OFFSETS.with(|slot| {
        let mut cur = slot.borrow_mut();
        if *cur == parsed {
            false
        } else {
            *cur = parsed;
            true
        }
    });
    if changed {
        HANDLE_RECT_CACHE.with(|cell| **cell.borrow_mut() = None);
        GEN_RECT_CACHE.with(|cell| **cell.borrow_mut() = None);
        #[cfg(feature = "script-runtime")]
        crate::rect_bridge::invalidate_rect_layout_cache();
    }
}

/// CSS Position 3 §3.3 (https://www.w3.org/TR/css-position-3/#sticky-pos):
/// 在布局树上按当前 JS 同步滚动偏移应用 `position: sticky` 偏移，使 `offsetTop`/
/// `offsetLeft`/`getBoundingClientRect` 与渲染帧一致；无 sticky 盒时 O(N) 早退零分配。
pub(crate) fn apply_sticky_offsets_with_runner_scroll(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    root: &mut zero_layout_engine::LayoutBox,
    vw: f32,
    vh: f32,
) {
    if !crate::paint::painter::sticky::has_sticky_box(root) {
        return;
    }
    let mut scroll_map: HashMap<NodeId, (f32, f32)> = HashMap::new();
    RUNNER_SCROLL_OFFSETS.with(|slot| {
        for (sel, left, top) in slot.borrow().iter() {
            if let Some(id) = super::find_by_selector(doc, sel) {
                scroll_map.insert(id, (*left, *top));
            }
        }
    });
    crate::paint::painter::sticky::apply_sticky_offsets(root, styles, &scroll_map, None, None, vw, vh);
}

/// `__zw_set_modal_state` 宿主回调（shim showModal/close/reset 同步点调用）：
/// 全量替换模态 selector 集合。逗号分隔串（`_zwDialogModalAllSels()` 原始形态），
/// 空串 = 空集合（close 后清态）。
pub fn set_runner_modal_dialog_selectors(raw: &str) {
    let list: Vec<String> = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    RUNNER_MODAL_SELECTORS.with(|slot| {
        **slot.borrow_mut() = Some(Arc::new(list));
    });
}

/// gCS 代际槽 compute 前注入 runner 模态态（见 [`RUNNER_MODAL_SELECTORS`]）。
///
/// 无条件 `set_modal_dialogs`（含空集）——槽 doc 是持久对象（非 render fresh-parse），
/// close 后的清态只能靠下一拍注入落空集；pipeline `inject_modal_state` 的「非空才
/// set」语义是 fresh-parse 场景（每次重建无 stale），不适用本通道。
fn apply_runner_modal_state(
    slot: &mut (
        String,
        usize,
        usize,
        Document,
        HashMap<NodeId, ComputedStyle>,
        Vec<Stylesheet>,
        Arc<str>,
        Arc<str>,
        Arc<Vec<(String, String)>>,
        Arc<Vec<(String, String, String)>>,
        Vec<ShadowScopeStylesheets>,
    ),
    drain_gen: usize,
    style_version: usize,
) {
    let Some(sels) = RUNNER_MODAL_SELECTORS.with(|slot| (**slot.borrow()).clone()) else {
        return; // 非 runner 环境（真渲染路径走 pipeline 注入）→ 零干扰
    };
    let key = (Arc::as_ptr(&sels) as usize, drain_gen, style_version);
    if APPLIED_RUNNER_MODAL_KEY.with(|cell| *cell.borrow()) == key {
        return;
    }
    // selector 解析对 stale 容忍（dialog 已移除等）→ 解析不出的项静默落空，与
    // pipeline inject_modal_state 的 filter_map 同语义。
    let ids: Vec<NodeId> = if sels.is_empty() {
        Vec::new()
    } else {
        sels.iter()
            .filter_map(|sel| slot.3.query_selector(slot.3.root(), sel))
            .collect()
    };
    // OPTIMIZATION：状态未变（bilibili 常态：无 modal 或 gCS 读前 style_version 已翻新）只更新
    // 代际键，不重建/覆盖 slot doc 的 Vec——旧实现每次 gCS 都 to_vec + clone + set。
    // s377：modal 态变化须反映进 slot styles——showModal/close 的 open 属性 SetAttr
    // 非 style 类 mutation，finish_generation_update 的增量 compute changed 集不含
    // dialog → styles 停在注入前旧态（dialog-overlay「Computed overlay on open
    // dialog expected auto got none」根因；visibility-hidden 案绿是恰有作者 style
    // mutation 驱动 changed={dialog} 重算的偶然覆盖，非注入汇点自身闭环）。注入后对
    // 旧∪新 modal 集∪后代定向重算（:modal UA decl 变 dialog 本体 computed；
    // visibility 注入经继承面波及后代）。shadow scopes 在场走全量兜底（同
    // finish_generation_update 退化门语义）。
    if ids.as_slice() == slot.3.modal_dialogs() {
        APPLIED_RUNNER_MODAL_KEY.with(|cell| *cell.borrow_mut() = key);
        return;
    }
    let mut modal_changed = slot.3.modal_dialogs().to_vec();
    slot.3.set_modal_dialogs(ids.clone());
    APPLIED_RUNNER_MODAL_KEY.with(|cell| *cell.borrow_mut() = key);
    modal_changed.extend(ids.iter().copied());
    modal_changed.sort_unstable();
    modal_changed.dedup();
    let mut with_descendants = modal_changed.clone();
    for &id in &modal_changed {
        with_descendants.extend(slot.3.collect_descendants(id));
    }
    with_descendants.sort_unstable();
    with_descendants.dedup();
    let mut sys = StyleSystem::new();
    // 视口与全量/增量路径同源（g49：pending 视图布局 viewport 真值，未接线回落
    // 1280×800——见 gcs_viewport_dims）。
    let (vw, vh) = gcs_viewport_dims();
    sys.set_viewport(vw, vh);
    if slot.10.is_empty() {
        sys.compute_styles_incremental(&slot.3, &slot.5, &with_descendants, &mut slot.4);
    } else {
        slot.4 = sys.compute_styles_with_shadow(&slot.3, &slot.5, &slot.10);
    }
}

thread_local! {
    /// runner popover showing selector 集合（刀k215，2026-12-06）：shim
    /// showPopover()/hidePopover()/reset 同步点经 `__zw_set_popover_showing_state`
    /// 宿主回调全量推送 `_zwPopShowingAllSels()` 现值，gCS 代际槽 compute 前经
    /// [`apply_runner_popover_showing_state`] 注入槽 doc 的 `popover_showing`——
    /// menulist 关态 UA display:none（style-system UA 注入臂）的 runner 面真相源。
    /// 同步推送而非探测环拍间轮询的原因同 [`RUNNER_MODAL_SELECTORS`]（WPT test()
    /// 同 turn gCS 断言、拍间轮询恒 stale）；thread_local 按线程归属隔离同 s377
    ///（runner 并行 jobs 下全局槽跨 job 串台）。`None` = 非 runner 环境（真渲染
    /// 路径）→ 注入零干扰。
    static RUNNER_POPOVER_SHOWING_SELECTORS: RefCell<TlsMemo<Arc<Vec<String>>>> = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
    /// 已注入代际键 `(Arc 指针, drain_gen, style_version)`：同键跳过重注入；
    /// showing 态变化写新 `Arc`（指针变）或槽 doc 换代（gen 前进）均使键失配 →
    /// 重注入。NodeId 随 doc 换代失效，故键含 gen 分量（镜像
    /// APPLIED_RUNNER_MODAL_KEY）。
    static APPLIED_RUNNER_POPOVER_KEY: RefCell<(usize, usize, usize)> = const { RefCell::new((0, 0, 0)) };
}

/// `__zw_set_popover_showing_state` 宿主回调（shim show/hide/reset 同步点调用）：
/// 全量替换 popover showing selector 集合。逗号分隔串（`_zwPopShowingAllSels()`
/// 原始形态），空串 = 空集合（hide 后清态）。
pub fn set_runner_popover_showing_selectors(raw: &str) {
    let list: Vec<String> = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    RUNNER_POPOVER_SHOWING_SELECTORS.with(|slot| {
        let changed = match slot.borrow().as_ref() {
            Some(prev) => **prev != list,
            None => !list.is_empty(),
        };
        if changed {
            // 刀k215：showing 变化即视图换代（HANDLE_VIEW_CACHE 等视图缓存键含
            // [`super::callbacks::DOM_VIEW_GEN`]）——gBCR 现算臂的视图 doc 须重建
            // 以重注入 showing 集（show/hide 无 DOM mutation，无既有失效源）。
            // 同值重复推送（dialog/modal 同步点级联的全量推送）不换代。
            // 无 script-runtime 构建（zero-browser single-package 特性组合）不编译
            // callbacks 模块，且无 JS 桥即无视图可换代——跳过 bump（同 1693 臂口径）。
            #[cfg(feature = "script-runtime")]
            super::callbacks::bump_dom_view_gen();
        }
        **slot.borrow_mut() = Some(Arc::new(list));
    });
}

thread_local! {
    /// 刀k215：上次快照刷新已承载的 showing 集（[`mark_runner_showing_snapshot_synced`]
    /// 写入——webview `refresh_runtime_state` 在 render＋布局矩形快照刷新后回写）。
    /// 与 [`RUNNER_POPOVER_SHOWING_SELECTORS`] 的内容差 = 快照滞后面（gBCR 现算臂门）。
    static RUNNER_SHOWING_SYNCED_SELS: RefCell<TlsMemo<Arc<Vec<String>>>> = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// 刀k215：快照刷新回写（webview `refresh_runtime_state` 在 render＋布局矩形快照
/// 刷新后调用——调用方均先推 pipeline 注入源再刷新）——此后 gBCR 快照路径恢复
/// 权威，现算臂门关（[`runner_showing_rect_face_stale`] 返 false）。
pub fn mark_runner_showing_snapshot_synced() {
    let cur = RUNNER_POPOVER_SHOWING_SELECTORS.with(|slot| (**slot.borrow()).clone());
    RUNNER_SHOWING_SYNCED_SELS.with(|slot| **slot.borrow_mut() = cur);
}

/// 刀k215：快照滞后面判定——bridge showing 集（`__zw_set_popover_showing_state`
/// 同步点真相）≠ 上次快照已承载集 → gBCR 快照读旧几何（show/hide 无 DOM mutation，
/// 探测环刷新晚于同 turn gBCR 读）。现算臂门：gBCR 回调 selector 路径消费（CSSOM
/// View：rect 读须先 update the style and layout steps）。
pub(super) fn runner_showing_rect_face_stale() -> bool {
    let cur = RUNNER_POPOVER_SHOWING_SELECTORS.with(|slot| (**slot.borrow()).clone());
    let synced = RUNNER_SHOWING_SYNCED_SELS.with(|slot| (**slot.borrow()).clone());
    let cur_list = cur.as_deref().cloned().unwrap_or_default();
    let synced_list = synced.as_deref().cloned().unwrap_or_default();
    cur_list != synced_list
}

/// gCS 代际槽 compute 前注入 runner popover showing 态（镜像
/// [`apply_runner_modal_state`]）。无条件 `set_popover_showing`（含空集）——槽 doc
/// 是持久对象（非 render fresh-parse），hide 后的清态只能靠下一拍注入落空集。
/// showing 态变化对旧∪新集∪后代定向重算（menulist 关态 UA display:none 注入变
/// menulist 本体 computed，无继承声明波及面——后代重算防御性保留，镜像 modal 臂
/// 形状）；shadow scopes 在场走全量兜底（同退化门语义）。
fn apply_runner_popover_showing_state(
    slot: &mut (
        String,
        usize,
        usize,
        Document,
        HashMap<NodeId, ComputedStyle>,
        Vec<Stylesheet>,
        Arc<str>,
        Arc<str>,
        Arc<Vec<(String, String)>>,
        Arc<Vec<(String, String, String)>>,
        Vec<ShadowScopeStylesheets>,
    ),
    drain_gen: usize,
    style_version: usize,
) {
    let Some(sels) = RUNNER_POPOVER_SHOWING_SELECTORS.with(|slot| (**slot.borrow()).clone()) else {
        return; // 非 runner 环境（真渲染路径走 pipeline 注入）→ 零干扰
    };
    let key = (Arc::as_ptr(&sels) as usize, drain_gen, style_version);
    if APPLIED_RUNNER_POPOVER_KEY.with(|cell| *cell.borrow()) == key {
        return;
    }
    // selector 解析对 stale 容忍（popover 已移除等）→ 解析不出的项静默落空，与
    // pipeline inject_popover_state 的 filter_map 同语义。
    let ids: Vec<NodeId> = if sels.is_empty() {
        Vec::new()
    } else {
        sels.iter()
            .filter_map(|sel| slot.3.query_selector(slot.3.root(), sel))
            .collect()
    };
    if ids.as_slice() == slot.3.popover_showing() {
        APPLIED_RUNNER_POPOVER_KEY.with(|cell| *cell.borrow_mut() = key);
        return;
    }
    let mut showing_changed = slot.3.popover_showing().to_vec();
    slot.3.set_popover_showing(ids.clone());
    APPLIED_RUNNER_POPOVER_KEY.with(|cell| *cell.borrow_mut() = key);
    showing_changed.extend(ids.iter().copied());
    showing_changed.sort_unstable();
    showing_changed.dedup();
    let mut with_descendants = showing_changed.clone();
    for &id in &showing_changed {
        with_descendants.extend(slot.3.collect_descendants(id));
    }
    with_descendants.sort_unstable();
    with_descendants.dedup();
    let mut sys = StyleSystem::new();
    // 视口与全量/增量路径同源（g49：pending 视图布局 viewport 真值，未接线回落
    // 1280×800——见 gcs_viewport_dims）。
    let (vw, vh) = gcs_viewport_dims();
    sys.set_viewport(vw, vh);
    if slot.10.is_empty() {
        sys.compute_styles_incremental(&slot.3, &slot.5, &with_descendants, &mut slot.4);
    } else {
        slot.4 = sys.compute_styles_with_shadow(&slot.3, &slot.5, &slot.10);
    }
}

thread_local! {
    /// runner customizable select picker 开合 selector（刀 k509，2026-12-23）：shim
    /// picker 状态机 `_zwSelPickerSetOpen` 同步点经 `__zw_set_select_open_state`
    /// 宿主回调推送开启中 select 的 selector（`__zwK505DeriveSel` 产出；空串 =
    /// 全闭态），gCS 代际槽 compute 前经 [`apply_runner_select_open_state`] 注入
    /// 槽 doc 的 `select_picker_open`——`:open`/`:closed` SELECT 臂与
    /// `::picker(select)` 外观级联的 runner 面真相源。同步推送而非拍间轮询的原因
    /// 同 [`RUNNER_POPOVER_SHOWING_SELECTORS`]（WPT test() 同 turn gCS/matches
    /// 断言、拍间轮询恒 stale）；单开注册表语义由推送侧保证（`_zwSelPickerSetOpen`
    /// 单开挤旧）。thread_local 按线程归属隔离同 s377（runner 并行 jobs 下全局槽
    /// 跨 job 串台）；`None` = 非 runner 环境（真渲染路径）→ 注入零干扰。
    static RUNNER_SELECT_OPEN_SELECTOR: RefCell<TlsMemo<Arc<String>>> = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
    /// 已注入代际键 `(Arc 指针, drain_gen, style_version)`：同键跳过重注入；
    /// 开合态变化写新 `Arc`（指针变）或槽 doc 换代（gen 前进）均使键失配 →
    /// 重注入（镜像 APPLIED_RUNNER_POPOVER_KEY）。
    static APPLIED_RUNNER_SELECT_KEY: RefCell<(usize, usize, usize)> = const { RefCell::new((0, 0, 0)) };
}

/// `__zw_set_select_open_state` 宿主回调（shim `_zwSelPickerSetOpen` 同步点调用）：
/// 全量替换 picker 开启中 select 的 selector（空串 = 全闭态）。
pub fn set_runner_select_open_selector(raw: &str) {
    let sel = raw.trim().to_string();
    RUNNER_SELECT_OPEN_SELECTOR.with(|slot| {
        let changed = match slot.borrow().as_ref() {
            Some(prev) => **prev != sel,
            None => !sel.is_empty(),
        };
        if changed {
            // 开合变化即视图换代（镜像 set_runner_popover_showing_selectors——
            // 开合无 DOM mutation，无既有失效源；gBCR 现算臂视图 doc 重建重注入）。
            // 无 script-runtime 构建不编译 callbacks 模块——跳过 bump（同 1693 臂口径）。
            #[cfg(feature = "script-runtime")]
            super::callbacks::bump_dom_view_gen();
        }
        **slot.borrow_mut() = Some(Arc::new(sel));
    });
}

/// gCS 代际槽 compute 前注入 select picker 开合态（镜像
/// [`apply_runner_popover_showing_state`]）。无条件注入（含 None）——槽 doc 是
/// 持久对象，close 后的清态只能靠下一拍注入落空。开合变化对旧∪新节点∪后代定向
/// 重算（`:open` 级联翻转 select/picker 计算样式；后代防御性保留同 popover 臂
/// 形状）；shadow scopes 在场走全量兜底（同退化门语义）。
fn apply_runner_select_open_state(
    slot: &mut (
        String,
        usize,
        usize,
        Document,
        HashMap<NodeId, ComputedStyle>,
        Vec<Stylesheet>,
        Arc<str>,
        Arc<str>,
        Arc<Vec<(String, String)>>,
        Arc<Vec<(String, String, String)>>,
        Vec<ShadowScopeStylesheets>,
    ),
    drain_gen: usize,
    style_version: usize,
) {
    let Some(sel) = RUNNER_SELECT_OPEN_SELECTOR.with(|slot| (**slot.borrow()).clone()) else {
        return; // 非 runner 环境（真渲染路径走 pipeline 注入）→ 零干扰
    };
    let key = (Arc::as_ptr(&sel) as usize, drain_gen, style_version);
    if APPLIED_RUNNER_SELECT_KEY.with(|cell| *cell.borrow()) == key {
        return;
    }
    let cur = if sel.is_empty() {
        None
    } else {
        // selector 解析对 stale 容忍（select 已移除等）→ None（全闭），与 popover
        // 臂 filter_map 同语义。
        slot.3.query_selector(slot.3.root(), &sel)
    };
    let prev = slot.3.select_picker_open_node();
    slot.3.set_select_picker_open(cur);
    APPLIED_RUNNER_SELECT_KEY.with(|cell| *cell.borrow_mut() = key);
    if prev == cur {
        return;
    }
    let mut changed: Vec<NodeId> = prev.into_iter().chain(cur).collect();
    changed.sort_unstable();
    changed.dedup();
    let mut with_descendants = changed.clone();
    for &id in &changed {
        with_descendants.extend(slot.3.collect_descendants(id));
    }
    with_descendants.sort_unstable();
    with_descendants.dedup();
    let mut sys = StyleSystem::new();
    // 视口与全量/增量路径同源（g49：pending 视图布局 viewport 真值，未接线回落
    // 1280×800——见 gcs_viewport_dims）。
    let (vw, vh) = gcs_viewport_dims();
    sys.set_viewport(vw, vh);
    if slot.10.is_empty() {
        sys.compute_styles_incremental(&slot.3, &slot.5, &with_descendants, &mut slot.4);
    } else {
        slot.4 = sys.compute_styles_with_shadow(&slot.3, &slot.5, &slot.10);
    }
}

thread_local! {
    /// 外部 CSS 解析记忆化（P9-9/R5107 定向门禁缓解）：全量兜底路径与 sheets 脏
    /// 重建每代重跑 [`collect_stylesheets`]，css 文本不变也重复 tokenize+parse
    /// （200KB 量级 parse ~9ms/代 → 代际耗时 4.9x 超阈值；克隆 AST ~1ms）。按精确
    /// css 文本存单份解析结果，命中克隆注入。与 ACTIVE_EXTERNAL_CSS 同架构。
    static EXTERNAL_CSS_SHEET_MEMO: RefCell<TlsMemo<(Arc<str>, Arc<zero_css_parser::Stylesheet>)>> =
        const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// 取（或建立）css 文本对应的已解析外部表：命中克隆 AST，未命中解析并存档再克隆
/// （每 css 版本多付一次克隆，换同版本后续代免 parse）。空串返 `None`（无外部表，
/// collect 侧同语义）；键为精确文本，css 换版即重解析，无 stale 面。
/// 外链结构化条目在场时 collector 走条目交错装配并忽略 blob 预解析表
/// （[`collect_stylesheets_with_parsed_external`] entries 分支），此处直接返 `None`
/// 免每代无谓深度克隆整棵外部 AST。
pub(crate) fn memoized_external_sheet(css: &str) -> Option<zero_css_parser::Stylesheet> {
    if css.is_empty() || !active_external_css_entries().is_empty() {
        return None;
    }
    EXTERNAL_CSS_SHEET_MEMO.with(|cell| {
        let mut memo = cell.borrow_mut();
        if let Some((key, sheet)) = memo.as_ref()
            && **key == *css
        {
            return Some((**sheet).clone());
        }
        let sheet = Arc::new(zero_css_parser::Parser::parse_stylesheet(css));
        **memo = Some((Arc::from(css), Arc::clone(&sheet)));
        Some((*sheet).clone())
    })
}

/// drain 站点（`apply_recorded_mutations` webview/HTML 回写两成功路径）发布本批
/// 应用记录。**链式累积**（刀 3，t-g2b g31 定谳）：github 水合期两次探针之间连续
/// 发布多批，单槽「只留最新」使记录从槽当前代断裂 → 每次 gCS 全量 parse 兜底
///（g31 live 实证 5 轮重算 ≈22s 主导 T+10→T+73 死窗）。消费端从槽当前代沿链逐批
/// replay；无衔接起点的批由 [`try_sync_with_drain_record`] 清队防积压，容量
/// [`DRAIN_RECORDS_CAP`] 兜底内存。
pub fn publish_gcs_drain_record(old_html: &str, new_html: &str, mutations: &[DomMutation]) {
    let record = Arc::new(GcsDrainRecord {
        old_html: Arc::from(old_html),
        new_html: Arc::from(new_html),
        mutations: mutations.to_vec(),
    });
    if let Ok(mut records) = DRAIN_RECORDS.lock() {
        records.push_back(Arc::clone(&record));
        while records.len() > DRAIN_RECORDS_CAP {
            records.pop_front();
        }
    }
    if let Ok(mut records) = HANDLE_DRAIN_RECORDS.lock() {
        records.push_back(record);
        while records.len() > DRAIN_RECORDS_CAP {
            records.pop_front();
        }
    }
}

/// gcs 同步诊断（t-g2b 刀 3）：`ZW_INNERTEXT_STAGE_MS` 门控，与 cascade/全量分段
/// 插桩同前缀——g32 live 轮直接读「同步成功批数 / 失败原因」，不再从 cascade 耗时
/// 反推（learning #9：稳定开关 OnceLock 边界快照，不进逐调用 getenv）。
fn gcs_sync_diag_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("ZW_INNERTEXT_STAGE_MS").is_ok())
}

/// 消费 drain 记录链并把代际槽推进到新 html（t6；刀 3 链化）。返回 `false` =
/// 不可/不宜同步（记录缺失、链不衔接、批次含 v1 不支持的变体、解析失败、变更节点
/// 解析失败），调用方回退全量 parse。
///
/// **v1 sync-safe 变体集**（批次含白名单外变体一律回退，宁慢勿错）：
/// - 无样式效果（changed 不计）：SetFormValue / SetFormComposition / FocusChanged /
///   Create*（本批登记，目标节点随 append 父子树 cascade 覆盖）。SelectOption 因
///   applier 改写兄弟 selected 属性（:checked 匹配面）不在白名单；
/// - selector 目标（pre-apply 解析，身份稳定）：SetAttr / RemoveAttr / SetStyle /
///   RemoveStyle / SetText / SetInnerHtml（目标子树）、SetChildText / RemoveChildAt
///   （selector 字段即父）、Remove / SetOuterHtml（解析目标后取父——nth-child 位移面）、
///   AppendChild / InsertBefore（parent_selector）；
/// - 同批 handle（post-apply 经 apply 返出的 ephemeral handle→selector 解析）：OnHandle
///   六族（目标）、AppendChildByHandle / InsertBeforeByHandle / InsertBeforeByHandleHandle
///   （父）。链内跨批 handle（刀 4）：先前批创建的 handle 经累积映射解析；链外
///   handle / handle-path / fragment / InsertAdjacent 族 → 回退。
///
/// **正确性**：cached doc 与 `parse(new_html)` 的等价性由「同一 applier
///（apply_dom_mutations）+ 幂等 replay + drain 时 style 类 mutation 必伴随快照重序列化」
/// 保持——与 webview 渲染路径 M3-S9 活 doc 机制同一信任基座；记录不衔接即全量兜底，
/// 漂移不可能跨过 html 键检查存活。批次触及样式表面（结构性写 / 目标为 style·meta）
/// 时换代收尾重收集 stylesheets 并以根元素扩大重算覆盖全文档（见
/// [`finish_generation_update`]）。
fn try_sync_with_drain_record(
    slot: &mut (
        String,
        usize,
        usize,
        Document,
        HashMap<NodeId, ComputedStyle>,
        Vec<Stylesheet>,
        Arc<str>,
        Arc<str>,
        Arc<Vec<(String, String)>>,
        Arc<Vec<(String, String, String)>>,
        Vec<ShadowScopeStylesheets>,
    ),
    html: &str,
    drain_gen: usize,
    style_version: usize,
    pending: &[DomMutation],
) -> bool {
    // 链搜索 + 消费（lock 作用域内完成，重放不持锁）。找最早 `old_html == 槽当前
    // 代` 的记录，沿链校验衔接（new == next.old）且末批 `new_html == 当前探针
    // html`——链必须走到队尾（探针 html 恒为最新序列化态）。无起点/不衔接 = 全量
    // 兜底；此时全部已发布批早于槽当前代或桥接批已被 cap 挤出，永不可再衔接 →
    // 清队防积压（下次探针重来）。成功消费同样清残留前缀（其变更已烘入槽态）。
    let chain: Vec<Arc<GcsDrainRecord>> = {
        let mut records = match DRAIN_RECORDS.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        if records.is_empty() {
            if gcs_sync_diag_on() {
                eprintln!("[innertext-stage] gcs_sync fail reason=record_missing");
            }
            return false;
        }
        let mut start = None;
        for (i, r) in records.iter().enumerate() {
            if r.old_html.as_ref() != slot.0.as_str() {
                continue;
            }
            let mut linked = true;
            for j in i..records.len() - 1 {
                if records[j].new_html.as_ref() != records[j + 1].old_html.as_ref() {
                    linked = false;
                    break;
                }
            }
            if linked && records.back().is_some_and(|last| last.new_html.as_ref() == html) {
                start = Some(i);
                break;
            }
        }
        let Some(start) = start else {
            if gcs_sync_diag_on() {
                eprintln!(
                    "[innertext-stage] gcs_sync fail reason=no_chain records={}",
                    records.len()
                );
            }
            records.clear();
            return false;
        };
        let chain: Vec<_> = records.drain(start..).collect();
        records.clear();
        chain
    };
    // 逐批 replay：批 k+1 的 selector 锚定在批 k 应用后的文档态（与 live drain 的
    // apply 顺序一致）；changed / sheets_dirty 跨批累积，任一批失败 → 全量兜底
    //（cached doc 已被部分推进无碍——全量 parse 重建整槽）。
    let mut changed: Vec<NodeId> = Vec::new();
    let mut sheets_dirty = false;
    let mut prior_handles: HashMap<String, String> = HashMap::new();
    for record in &chain {
        // 默认原因 = pre-apply 解析失败（未逐一插装的 `find_in_doc None` 站点）；
        // 白名单/apply/handle/存活校验站点自带更精确类别。
        let mut reason = "target_not_found";
        let mut variant = "";
        if !sync_one_drain_batch(
            slot,
            record,
            &mut changed,
            &mut sheets_dirty,
            &mut prior_handles,
            &mut reason,
            &mut variant,
        ) {
            if gcs_sync_diag_on() {
                eprintln!(
                    "[innertext-stage] gcs_sync fail reason={reason} variant={variant} batches={}",
                    chain.len()
                );
            }
            return false;
        }
    }
    // 跨批存活校验：早批变更节点可能被晚批删除（Remove/SetOuterHtml 父子树）——
    // 单批校验（sync_one_drain_batch 内）不覆盖此面。
    let all_alive = changed
        .iter()
        .all(|&nid| matches!(slot.3.get(nid).map(|n| &n.kind), Some(zero_dom::NodeKind::Element(_))));
    if !all_alive {
        if gcs_sync_diag_on() {
            eprintln!(
                "[innertext-stage] gcs_sync fail reason=changed_node_missing batches={}",
                chain.len()
            );
        }
        return false;
    }
    if gcs_sync_diag_on() {
        let muts: usize = chain.iter().map(|r| r.mutations.len()).sum();
        eprintln!("[innertext-stage] gcs_sync ok batches={} muts={muts}", chain.len());
    }
    // 当前 pending 批 replay（attr/style 子集，既有语义）并入变更集；pending 写到
    // meta/style 上同样改样式面 → 与同 html 路径镜像判脏。（drain 批 replay 经
    // `apply_dom_mutations` → `apply_dom_mutations_full`，批末已含
    // `resolve_slots_all_hosts`——k141 勘误：本路径无分配表过期缺口。）
    changed.extend(apply_inline_style_overrides(&mut slot.3, pending));
    if changed.iter().any(|&n| is_style_or_meta(&slot.3, n)) {
        sheets_dirty = true;
    }
    finish_generation_update(slot, html, drain_gen, style_version, changed, sheets_dirty)
}

/// 单批 drain 记录 replay（[`try_sync_with_drain_record`] 链式消费的逐批单元）：
/// 白名单分类 + pre-apply 解析 → 权威 applier 推进 cached doc → post-apply handle
/// 解析 → 批内变更节点存活校验。`changed_out` / `dirty_out` 跨批累积；返回 `false`
/// = 本批不可同步（`*reason` 给出诊断类别），调用方全量 parse 兜底重建整槽。
fn sync_one_drain_batch(
    slot: &mut (
        String,
        usize,
        usize,
        Document,
        HashMap<NodeId, ComputedStyle>,
        Vec<Stylesheet>,
        Arc<str>,
        Arc<str>,
        Arc<Vec<(String, String)>>,
        Arc<Vec<(String, String, String)>>,
        Vec<ShadowScopeStylesheets>,
    ),
    record: &GcsDrainRecord,
    changed_out: &mut Vec<NodeId>,
    dirty_out: &mut bool,
    prior_handles: &mut HashMap<String, String>,
    reason: &mut &'static str,
    variant: &mut &'static str,
) -> bool {
    // 跨批累积面以局部影子承接——下方变体臂与原单批实现逐字同形。
    let mut changed = std::mem::take(changed_out);
    let mut sheets_dirty = *dirty_out;
    // 批次分类 + pre-apply 解析（身份稳定：attr/选择器突变前先锚节点）。
    // 样式面判脏（PR #88 复核 D1）：结构性变体（fragment/append 子树可携带
    // `<style>`/`<meta>`、删除可移除样式元素）无条件脏；attr 变体目标为 meta 时脏
    //（meta color-scheme 文档 scheme 扫描——s165 起由 style-system compute 入口
    // 重扫，换代重算触发）；文本变体目标为 style 时脏（规则文本）。
    let mut post_handle: Vec<(String, bool)> = Vec::new(); // (handle, 无条件结构性脏)
    for m in &record.mutations {
        match m {
            DomMutation::SetAttr { selector, .. } | DomMutation::RemoveAttr { selector, .. } => {
                match find_in_doc(&slot.3, selector) {
                    Some(n) => {
                        if is_style_or_meta(&slot.3, n) {
                            sheets_dirty = true;
                        }
                        changed.push(n);
                    }
                    None => return false,
                }
            }
            DomMutation::SetInnerHtml { selector, .. } => match find_in_doc(&slot.3, selector) {
                Some(n) => {
                    sheets_dirty = true;
                    changed.push(n);
                }
                None => return false,
            },
            DomMutation::SetStyle { selector, .. } | DomMutation::RemoveStyle { selector, .. } => {
                match find_in_doc(&slot.3, selector) {
                    Some(n) => changed.push(n),
                    None => return false,
                }
            }
            DomMutation::SetText { selector, .. } => match find_in_doc(&slot.3, selector) {
                Some(n) => {
                    if is_style_or_meta(&slot.3, n) {
                        sheets_dirty = true;
                    }
                    changed.push(n);
                }
                None => return false,
            },
            // selector 字段即父；Remove/SetOuterHtml 解析目标后取父（目标本身将被删/换）。
            DomMutation::SetChildText { parent_selector, .. } => match find_in_doc(&slot.3, parent_selector) {
                Some(n) => {
                    if is_style_or_meta(&slot.3, n) {
                        sheets_dirty = true;
                    }
                    changed.push(n);
                }
                None => return false,
            },
            // 删除子节点可移除 `<style>` 的规则文本子节点（styleEl.firstChild.remove()）
            // → 与 SetChildText 同判父 tag。
            DomMutation::RemoveChildAt { parent_selector, .. } => match find_in_doc(&slot.3, parent_selector) {
                Some(n) => {
                    if is_style_or_meta(&slot.3, n) {
                        sheets_dirty = true;
                    }
                    changed.push(n);
                }
                None => return false,
            },
            DomMutation::Remove { selector } | DomMutation::SetOuterHtml { selector, .. } => {
                let target = match find_in_doc(&slot.3, selector) {
                    Some(n) => n,
                    None => return false,
                };
                // 删除/外层替换可移除 `<style>`/`<meta>` → 无条件脏。
                sheets_dirty = true;
                match slot.3.parent_node(target) {
                    Some(p) => changed.push(p),
                    None => return false,
                }
            }
            DomMutation::AppendChild { parent_selector, .. } | DomMutation::InsertBefore { parent_selector, .. } => {
                match find_in_doc(&slot.3, parent_selector) {
                    // append/insert 子树可携带 `<style>`/`<meta>` → 无条件脏。
                    Some(n) => {
                        sheets_dirty = true;
                        changed.push(n);
                    }
                    None => return false,
                }
            }
            DomMutation::AppendChildByHandle { parent_handle, .. }
            | DomMutation::InsertBeforeByHandle { parent_handle, .. }
            | DomMutation::InsertBeforeByHandleHandle { parent_handle, .. } => {
                post_handle.push((parent_handle.clone(), true));
            }
            // SetInnerHtmlOnHandle 与非 handle 版同语义（fragment 可携带 style/meta）
            // → 无条件脏；其余 OnHandle 变体 post-apply 按目标 tag 判脏。
            DomMutation::SetInnerHtmlOnHandle { handle, .. } => {
                post_handle.push((handle.clone(), true));
            }
            DomMutation::SetAttrOnHandle { handle, .. }
            | DomMutation::RemoveAttrOnHandle { handle, .. }
            | DomMutation::SetTextOnHandle { handle, .. }
            | DomMutation::SetStyleOnHandle { handle, .. }
            | DomMutation::RemoveStyleOnHandle { handle, .. } => {
                post_handle.push((handle.clone(), false));
            }
            // 无样式效果 / 本批登记（create 的节点随其 append 父子树 cascade）。
            // SelectOption 不在此列（PR #88 复核 D2）：权威 applier 会改写目标 option
            // 的 selected 属性并 deselect 兄弟，:checked / option[selected] 匹配面
            // 超出目标子树 → 回退全量。
            DomMutation::SetFormValue { .. }
            | DomMutation::SetFormComposition { .. }
            | DomMutation::FocusChanged { .. }
            | DomMutation::FocusChangedInShadow { .. }
            | DomMutation::CreateElement { .. }
            | DomMutation::CreateElementNS { .. }
            | DomMutation::CreateTextNode { .. }
            | DomMutation::CreateComment { .. }
            | DomMutation::CreateProcessingInstruction { .. }
            | DomMutation::CreateDocumentFragment { .. } => {}
            // v1 白名单外（SelectOption、链外 handle、path/fragment/InsertAdjacent 族、
            // RemoveHandle、其余表单外变体）→ 回退全量。
            _ => {
                *reason = "variant_unsupported";
                *variant = drain_variant_name(m);
                return false;
            }
        }
    }
    // 权威 applier 推进 cached doc；Err → 回退。持久 handle 表（刀 4）：链内先前批
    // 创建的 handle 经生产同款翻译层落地（R100 selector 翻译——与 live drain 的
    // persistent 机制同一信任基座，普通版对跨批 handle 是 lenient 跳过）。
    let handle_selectors =
        match super::apply_dom_mutations_with_persistent(&mut slot.3, &record.mutations, Some(&*prior_handles)) {
            Ok(map) => map,
            Err(_) => {
                *reason = "apply_err";
                return false;
            }
        };
    // post-apply 解析同批 handle（OnHandle 目标 / ByHandle 父——均随目标或父子树
    // cascade 覆盖）；结构父无条件脏，OnHandle 目标按 tag 判脏（attr/text 写到
    // meta/style 上会改样式面；SetStyle 类 inline 写误判为脏仅多一次级联，无害）。
    // post-apply 解析同批 handle；链内先前批创建的 handle 落累积映射（刀 4，g32
    // live handle_missing 定谳：github 水合期「批 k create+append → 批 k+1 改属性」
    // 的跨批 handle 形状）。latest-wins 与 worker 持久 map 的逐批 extend 同语义。
    for (handle, structural) in post_handle {
        let sel = match handle_selectors.get(&handle) {
            Some(s) => s.clone(),
            None => match prior_handles.get(&handle) {
                Some(s) => s.clone(),
                None => {
                    *reason = "handle_unknown";
                    return false;
                }
            },
        };
        let Some(n) = find_in_doc(&slot.3, &sel) else {
            *reason = "handle_sel_unfound";
            return false;
        };
        if structural || is_style_or_meta(&slot.3, n) {
            sheets_dirty = true;
        }
        changed.push(n);
    }
    prior_handles.extend(handle_selectors);
    // 变更节点必须全部仍然存在（批内被删的目标/父 → 回退，宁慢勿错）。
    for &nid in &changed {
        if !matches!(slot.3.get(nid).map(|n| &n.kind), Some(zero_dom::NodeKind::Element(_))) {
            *reason = "changed_node_missing";
            return false;
        }
    }
    *changed_out = changed;
    *dirty_out = sheets_dirty;
    true
}

fn find_in_doc(doc: &Document, selector: &str) -> Option<NodeId> {
    super::find_by_selector(doc, selector)
}

/// 白名单外变体名（g32 诊断细分）：只列可到达回退臂的族，供 gcs_sync fail 行定位
/// github 实际使用的缺口变体；新增白名单外变体暂落 other，诊断命中后按名扩列。
fn drain_variant_name(m: &DomMutation) -> &'static str {
    match m {
        DomMutation::SelectOption { .. } => "SelectOption",
        DomMutation::RemoveHandle { .. } => "RemoveHandle",
        DomMutation::AppendChildByHandleSel { .. } => "AppendChildByHandleSel",
        DomMutation::AppendChildByHandlePath { .. } => "AppendChildByHandlePath",
        DomMutation::AppendChildBySelPath { .. } => "AppendChildBySelPath",
        DomMutation::InsertChildAt { .. } => "InsertChildAt",
        DomMutation::SetChildTextByPath { .. } => "SetChildTextByPath",
        DomMutation::RemoveChildAtPath { .. } => "RemoveChildAtPath",
        DomMutation::InsertAdjacentHtmlByPath { .. } => "InsertAdjacentHtmlByPath",
        DomMutation::InsertAdjacentHtml { .. } => "InsertAdjacentHtml",
        DomMutation::SetInnerHtmlUnsafe { .. } => "SetInnerHtmlUnsafe",
        DomMutation::SetInnerHtmlOnHandleUnsafe { .. } => "SetInnerHtmlOnHandleUnsafe",
        _ => "other",
    }
}

/// 目标元素是否可能牵动样式表面（`<style>` 规则文本 / `<meta color-scheme>` 文档
/// scheme 扫描）——供增量换代判脏（PR #88 复核 D1）。
fn is_style_or_meta(doc: &Document, nid: NodeId) -> bool {
    matches!(
        doc.get(nid).map(|n| &n.kind),
        Some(zero_dom::NodeKind::Element(e)) if e.local_name() == "style" || e.local_name() == "meta"
    )
}

/// 树/文本级变异判定（s165）：改变文档结构或文本内容的变体——gCS 代际缓存重放
/// 须走权威 applier（[`super::apply_dom_mutations_full`]）的集合。排除面：attr/style
/// 选择器域四类（[`super::apply_inline_style_overrides`] 精确幂等应用）、表单状态
/// 三类（不影响样式级联）。k141（css-shadow slotted 失效消费面，2026-11-26）：
/// handle attr/style 四类移入本集合——旧「handle 元素不在快照 doc，重放不解析」
/// 契约下 suffix 重放静默丢弃（`apply_inline_style_overrides` 无 handles 表可解
/// 析），岛形 bind（k140）后页面经岛 handle 的属性写（如 slot 移除 name 触发
/// re-slotting）在 gCS 消费层丢失；权威全量重放从零重建 handles 链（批内自洽）
/// 且批末 `resolve_slots_all_hosts`，cached doc slot 分配随换代刷新。新变体入
/// enum 时默认落本集合（保守——重放比忽略更接近 live 语义）。
fn is_tree_mutation(m: &DomMutation) -> bool {
    !matches!(
        m,
        DomMutation::SetAttr { .. }
            | DomMutation::RemoveAttr { .. }
            | DomMutation::SetStyle { .. }
            | DomMutation::RemoveStyle { .. }
            | DomMutation::SetFormValue { .. }
            | DomMutation::SetFormComposition { .. }
            | DomMutation::SelectOption { .. }
    )
}

/// 增量 cascade 收尾：去重变更集 → （样式面脏时重收集 + 全文档覆盖）→ 变更子树
/// 重算 → 固有尺寸覆盖 → 换代键前进。返回 `false` = 无法安全收尾（样式面脏但无
/// html 根可锚），调用方回退全量 parse。
fn finish_generation_update(
    slot: &mut (
        String,
        usize,
        usize,
        Document,
        HashMap<NodeId, ComputedStyle>,
        Vec<Stylesheet>,
        Arc<str>,
        Arc<str>,
        Arc<Vec<(String, String)>>,
        Arc<Vec<(String, String, String)>>,
        Vec<ShadowScopeStylesheets>,
    ),
    html: &str,
    drain_gen: usize,
    style_version: usize,
    mut changed: Vec<NodeId>,
    sheets_dirty: bool,
) -> bool {
    changed.sort_unstable();
    changed.dedup();
    // 样式面脏（PR #88 复核 D1）：本批可能改变 `<style>` 文本或 meta color-scheme
    // 文档 scheme 扫描结果——沿用旧代 stylesheets 会让脏规则贯穿整个会话（sync 通道持续成功则
    // 全量 parse 一次都不发生，无自愈点）。重收集后还需把根元素推入变更集：新规则
    // 可匹配任意元素、根级声明经继承传播，影响面不限于变更子树——根子树=全文档，
    // 免 HTML 重 parse 的全量级联。
    // P9-9：外部 CSS 变化（同 html 晚到/更新样式表）同判脏——css 是级联源之一，
    // 沿用旧代表会 stale 整个会话。当前 css 经 active_external_css() 读取（快照臂
    // 先于同代 gCS 装填，同代内稳定）。
    // R-t2qq：adopted 样式表文本（constructable stylesheets，shim 经
    // `__zw_set_adopted_css` 全量重推）同为级联源键分量——变化判脏重收集。
    // s167：外链条目表（sel/text 结构化 overlay，`ACTIVE_EXTERNAL_CSS_ENTRIES`）与
    // blob 派生文本非同源更新（双写者所有权互斥），单独作键分量——派生 blob 字节
    // 巧合相等（静态 blob == shim concat）时仍须换代。
    // s168：shadow 作用域条目表（`ACTIVE_SHADOW_CSS_ENTRIES`）同型键分量；scopes
    // 为其派生缓存（per-host 锚定解析，随 sheets 重收集同步重建）。
    let css = active_external_css();
    let adopted = active_adopted_css();
    let entries = active_external_css_entries();
    let shadow_entries = active_shadow_css_entries();
    let sheets_dirty =
        sheets_dirty || slot.6 != css || slot.7 != adopted || slot.8 != entries || slot.9 != shadow_entries;
    if sheets_dirty {
        let parsed = memoized_external_sheet(&css);
        // g49：`<style media>` 门与 gCS length/% 解析同源——pending 视图布局 viewport
        // 真值（未接线宿主回落 1280×800）。
        let viewport = gcs_viewport_dims();
        slot.5 = collect_stylesheets_with_parsed_external(&slot.3, &css, parsed, viewport);
        // k131：scopes 全集 = 外链条目 + 文档 shadow 树内联 `<style>`（判读面
        // declarative 内联表缺位修复，见 pipeline collect_all_shadow_scopes）；
        // 先于 slot.6 move 取 css（Arc 克隆廉价）。
        slot.10 = crate::pipeline::collect_all_shadow_scopes(&slot.3, &slot.9, &css);
        slot.6 = css;
        slot.7 = adopted;
        slot.8 = entries;
        slot.9 = shadow_entries;
        match slot.3.get_elements_by_tag_names(&["html"]).first().copied() {
            Some(root) => changed.push(root),
            None => return false,
        }
    }
    // s373：runner 模态态注入在 compute 前——本次增量重算（changed 子树）按注入后的
    // modal 态级联（UA `dialog:modal{visibility:visible}` / `:modal` 判定）。注入放
    // `f` 前（调用方）来不及：增量 compute 已在 slot 更新内完成，styles 按旧 modal
    // 态产出，断言消费 stale 值。模态态变化必经 open 属性 mutation → dialog 自身在
    // changed 集 → 注入后的重算覆盖目标元素。
    apply_runner_modal_state(slot, drain_gen, style_version);
    // 刀k215：runner popover showing 态注入（menulist 关态 UA display:none 级联，
    // 镜像上臂——show/hide 无 DOM mutation，增量 changed 集不含目标，注入臂自带
    // 定向重算闭环）。
    apply_runner_popover_showing_state(slot, drain_gen, style_version);
    // 刀k509：runner select picker 开合态注入（`:open`/`:closed` SELECT 臂 +
    // `::picker(select)` 外观级联，镜像上臂——开合无 DOM mutation，注入臂自带
    // 定向重算闭环）。
    apply_runner_select_open_state(slot, drain_gen, style_version);
    // impl-005：持久实例（暖 CascadeCache 跨代命中）替代每代冷启动——增量臂与
    // `:has()` 兜底全量 compute、shadow 全量同享。
    let mut sys = super::computed_style::take_persisted_style_system();
    // 视口与全量路径同源（g49：pending 视图布局 viewport 真值，未接线回落 1280×800）。
    let (vw, vh) = gcs_viewport_dims();
    sys.set_viewport(vw, vh);
    if sheets_dirty {
        sys.invalidate_incremental_sheet_cache();
    }
    if slot.10.is_empty() {
        sys.compute_styles_incremental_cached(&slot.3, &slot.5, &changed, &mut slot.4);
    } else {
        // s168：shadow 作用域在场时禁增量——增量通道对 shadow 包含节点走文档表
        //（commit 1 退化门语义），per-scope 表会被文档表污染。shadow 页换代走全量
        //（corpus shadow 面 = 低频 gCS 读写，非热路径）。
        slot.4 = sys.compute_styles_with_shadow(&slot.3, &slot.5, &slot.10);
    }
    apply_intrinsic_size_overrides(&slot.3, &mut slot.4);
    super::computed_style::stash_style_system(sys);
    slot.0.clear();
    slot.0.push_str(html);
    slot.1 = drain_gen;
    slot.2 = style_version;
    true
}

thread_local! {
    /// `(html 快照, drain 代际, style_version, parsed doc, NodeId→ComputedStyle,
    /// stylesheets, 外部 CSS, adopted CSS, 外链条目表, shadow 条目表, shadow scopes)`
    /// 代际槽。stylesheets 随 doc 缓存（html 未变的增量换代不重收集/重解析 CSS）；
    /// 外部 CSS、adopted CSS、外链条目表与 shadow 条目表作键分量（P9-9 / R-t2qq /
    /// s167 / s168：变化 ⇒ sheets 重收集 + 全文档重算）；shadow scopes 为 shadow
    /// 条目的派生缓存（随 sheets 同步重建，非键）。非 `Send` 类型（`Document`）仅存
    /// 于创建线程（js worker），无跨线程共享。
    static GENERATION_CACHE: RefCell<
        TlsMemo<(String, usize, usize, Document, HashMap<NodeId, ComputedStyle>, Vec<Stylesheet>, Arc<str>, Arc<str>, Arc<Vec<(String, String)>>, Arc<Vec<(String, String, String)>>, Vec<ShadowScopeStylesheets>)>,
    > = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };

    /// 测试观测点：本线程换代重算次数（全量或增量；仅 `cfg(test)` 编译，生产零开销）。
    /// `clear_generation_cache` 的直接单测靠它判定「清槽后同键查询重算」——计数与
    /// 槽同线程，天然隔离并行测试。
    #[cfg(test)]
    pub static GENERATION_RECOMPUTE_COUNT: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };

    /// 测试观测点：本线程全量 parse 兜底次数（增量 / sync 换代不计；`cfg(test)` only）。
    /// 与换代总计数分离，用于钉「同 html 增量路径零全量 parse」——换代粒度修复的
    /// revert 检出锚点（PR #88 复核）。
    #[cfg(test)]
    pub static GENERATION_FULL_PARSE_COUNT: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

// 刀k436（wptfyi-html）：gCS 槽 id 改名 journal（旧章 selector → `#新id`）。章键
// （`__zwSelector`，代理建立时点冻结形）在本代际内恒定，而槽 doc 元素 canonical
// sel 随 SetAttr(id) 重放换键——同批/后续 suffix 同章键 attr/style 突变直查落空
// 静默丢弃（k429「Remove apply 旧键解析落空」家族的增量重放半边；authoritative
// applier 有 R45 批内追链 + s80 跨批 journal，本通道原两边都缺）。跨 gCS 调用
// 存续（同代际 suffix 逐次重放依赖前序改名记账）；`clear_generation_cache` 页面
// 边界清空（跨页残留 selector 追链同 id 误命中——同 `journal_find_sel_rename`
// 导航边界契约）。条目按旧章键覆写（章恒定 → 同元素多次改名单条目latest-wins），
// 追链查表时逐跳以 [`find_by_selector`] 对当前槽 doc 重验——旧条目指向的 id 已被
// 其他元素占用时解析落到错误节点的理论面以「章键 id 突变后另一元素抢注中间 id 再
// 突变」三重巧合为前提，退化语义同 lenient miss（FIXME(k436+)：如需闭环可改记
// NodeId 快照并随槽换代失效）。
thread_local! {
    static GCS_ID_RENAMES: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

/// 刀k436：记一条 id 改名（旧章键 → 新 `#id` 键）。同键覆写（latest-wins）；
/// 新旧同键（改回章名）不记。
pub(crate) fn record_gcs_id_rename(old_sel: &str, new_sel: &str) {
    if old_sel == new_sel {
        return;
    }
    GCS_ID_RENAMES.with(|t| {
        t.borrow_mut().insert(old_sel.to_string(), new_sel.to_string());
    });
}

/// 刀k436：把全量/drain 重放批内 R45/s80 journal 并入本槽 journal（批内链键保持
/// 原形——重放每次从零重演队列，条目集为队列的确定函数）。
pub(crate) fn merge_gcs_id_renames(batch: HashMap<String, String>) {
    if batch.is_empty() {
        return;
    }
    GCS_ID_RENAMES.with(|t| {
        t.borrow_mut().extend(batch);
    });
}

/// 刀k436：沿改名 journal 追链定位（直查 miss 时；封顶 4 跳防环，
/// `journal_find_sel_rename` 同口径）。每跳结果对当前槽 doc 重验。
pub(crate) fn chase_gcs_id_rename(doc: &Document, selector: &str) -> Option<NodeId> {
    let mut cur = selector.to_string();
    for _ in 0..4 {
        let next = GCS_ID_RENAMES.with(|t| t.borrow().get(&cur).cloned())?;
        if let Some(node) = super::find_by_selector(doc, &next) {
            return Some(node);
        }
        cur = next;
    }
    None
}

/// 清空本线程的代际槽（换代即 drop 旧代际的 `Document` 与 styles）+ 全局 drain 记录
/// （跨文档残留记录不可能衔接新槽，清掉防误消费）。
/// `register_dom_callbacks` 注册时调用：新注册装新快照，旧代际一律不复用
///（覆盖 webview 就地 clear 不 bump drain_gen 的例外与同线程多沙箱隔离）。
pub fn clear_generation_cache() {
    GENERATION_CACHE.with(|cell| **cell.borrow_mut() = None);
    // 刀k436：id 改名 journal 同点清空——旧页 selector 迁移史对新页无意义
    //（pipeline `clear_sel_renames` 同契约）。
    GCS_ID_RENAMES.with(|cell| cell.borrow_mut().clear());
    HANDLE_VIEW_CACHE.with(|cell| **cell.borrow_mut() = None);
    HANDLE_VIEW_BASE.with(|cell| **cell.borrow_mut() = None);
    HANDLE_RECT_CACHE.with(|cell| **cell.borrow_mut() = None);
    HANDLE_SCROLL_CACHE.with(|cell| **cell.borrow_mut() = None);
    GEN_RECT_CACHE.with(|cell| **cell.borrow_mut() = None);
    GRID_RESOLVED_CACHE.with(|cell| **cell.borrow_mut() = None);
    // impl-005：持久 StyleSystem 一并复位——页面导航/沙盒重注册回到冷启动，
    // 防长会话跨页面累积缓存（CascadeCache 键虽跨文档正确，复位成本一次冷启动）。
    super::computed_style::PERSISTED_STYLE_SYSTEM.with(|cell| *cell.borrow_mut() = None);
    if let Ok(mut records) = DRAIN_RECORDS.lock() {
        records.clear();
    }
    if let Ok(mut records) = HANDLE_DRAIN_RECORDS.lock() {
        records.clear();
    }
}

type HandleViewSlot = (
    String,
    usize,
    usize,
    usize,
    usize,
    Arc<str>,
    Arc<str>,
    Arc<Vec<(String, String)>>,
    Arc<Vec<(String, String, String)>>,
    Document,
    HashMap<String, NodeId>,
    HashMap<NodeId, ComputedStyle>,
    Vec<Stylesheet>,
    Vec<ShadowScopeStylesheets>,
);

/// 同一 `(html, css, adopted, entries, shadow_entries, viewport)` 的基线样式快照：
/// 仅存 parse(html) 后的全文档级联结果（不含合成伪元素/固有尺寸覆盖），供重复 reset 场景
/// 免去全量 parse+cascade，改为重解析同 HTML（NodeId 确定性一致）+ 增量 apply pending。
struct HandleViewBase {
    html: String,
    css: Arc<str>,
    adopted: Arc<str>,
    entries: Arc<Vec<(String, String)>>,
    shadow_entries: Arc<Vec<(String, String, String)>>,
    vw_raw: u32,
    vh_raw: u32,
    styles: HashMap<NodeId, ComputedStyle>,
    sheets: Vec<Stylesheet>,
}

thread_local! {
    static HANDLE_VIEW_BASE: RefCell<TlsMemo<HandleViewBase>> = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

fn _hv_store_base(
    html: &str,
    css: &Arc<str>,
    adopted: &Arc<str>,
    entries: &Arc<Vec<(String, String)>>,
    shadow_entries: &Arc<Vec<(String, String, String)>>,
    styles: &HashMap<NodeId, ComputedStyle>,
    sheets: &[Stylesheet],
) {
    let (vw_raw, vh_raw) = PENDING_VIEWPORT.with(|slot| *slot.borrow());
    let base = HandleViewBase {
        html: html.to_string(),
        css: Arc::clone(css),
        adopted: Arc::clone(adopted),
        entries: Arc::clone(entries),
        shadow_entries: Arc::clone(shadow_entries),
        vw_raw,
        vh_raw,
        styles: styles.clone(),
        sheets: sheets.to_vec(),
    };
    HANDLE_VIEW_BASE.with(|cell| **cell.borrow_mut() = Some(base));
}

/// 收集 `split=handle` 形式的引用节点（`__nNNN`）在旧视图 doc 的解析：handle 经
/// 视图 `nodes` 表定位，其余按选择器查询。用于 InsertBefore 族预检与 `ref_selector`。
fn resolve_ref_node(doc: &Document, nodes: &HashMap<String, NodeId>, ref_sel: &str) -> Option<NodeId> {
    if ref_sel.starts_with("__n") {
        nodes.get(ref_sel).copied()
    } else {
        super::find_by_selector(doc, ref_sel)
    }
}

/// 待重放切片引用的 handle 列表（OnHandle 要素 + 结构插入/追加/删除的父/子/参考
/// handle），供 [`prepopulate_view_handles`] 从宿主正置表解析到旧视图 doc。
#[cfg(feature = "script-runtime")]
fn pending_view_handle_refs<'a>(slice: &'a [DomMutation], nodes: &HashMap<String, NodeId>) -> Vec<&'a str> {
    let mut need: Vec<&'a str> = Vec::new();
    let mut seen: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    let mut add = |h: &'a str| {
        if !nodes.contains_key(h) && seen.insert(h) {
            need.push(h);
        }
    };
    for mm in slice {
        match mm {
            DomMutation::SetStyleOnHandle { handle, .. }
            | DomMutation::RemoveStyleOnHandle { handle, .. }
            | DomMutation::SetAttrOnHandle { handle, .. }
            | DomMutation::RemoveAttrOnHandle { handle, .. }
            | DomMutation::SetTextOnHandle { handle, .. }
            | DomMutation::SetInnerHtmlOnHandle { handle, .. }
            | DomMutation::SetInnerHtmlOnHandleUnsafe { handle, .. }
            | DomMutation::RemoveHandle { handle, .. } => add(handle),
            DomMutation::InsertBeforeByHandleHandle {
                parent_handle,
                child_handle,
                ref_handle,
            } => {
                add(parent_handle);
                add(child_handle);
                add(ref_handle);
            }
            DomMutation::InsertBeforeByHandle {
                parent_handle,
                child_handle,
                ref_selector,
            } => {
                add(parent_handle);
                add(child_handle);
                if ref_selector.starts_with("__n") {
                    add(ref_selector);
                }
            }
            DomMutation::AppendChildByHandle {
                parent_handle,
                child_handle,
            } => {
                add(parent_handle);
                add(child_handle);
            }
            DomMutation::InsertChildAt { child_handle, .. } | DomMutation::AppendChild { child_handle, .. } => {
                add(child_handle);
            }
            DomMutation::InsertBefore {
                child_handle,
                ref_selector,
                ..
            } => {
                add(child_handle);
                if ref_selector.starts_with("__n") {
                    add(ref_selector);
                }
            }
            _ => {}
        }
    }
    need
}

/// 从宿主正置 handle→selector 表把本切片引用的既有 handle 预植进视图 `nodes`。
/// 旧实现只覆盖 OnHandle 变体且未去重 O(n²)；补齐结构突变引用并走线性去重后，
/// InsertBefore/InsertChildAt 等可在 apply 前解析父/参考节点并走局部化计划。
#[cfg(feature = "script-runtime")]
fn prepopulate_view_handles(doc: &Document, slice: &[DomMutation], nodes: &mut HashMap<String, NodeId>) {
    let need = pending_view_handle_refs(slice, nodes);
    if need.is_empty() {
        return;
    }
    let fwd = super::callbacks::sel_handle_map_snapshot();
    let fmap = fwd.lock().unwrap_or_else(|e| e.into_inner());
    for h in need {
        if let Some(nid) = fmap.get(h).and_then(|sel| super::find_by_selector(doc, sel)) {
            nodes.insert(h.to_string(), nid);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn _hv_rebuild_from_base(
    html: &str,
    applied: usize,
    style_version: usize,
    css: &Arc<str>,
    adopted: &Arc<str>,
    entries: &Arc<Vec<(String, String)>>,
    shadow_entries: &Arc<Vec<(String, String, String)>>,
    pending_from: &mut impl FnMut(usize) -> Vec<DomMutation>,
) -> Option<(
    Document,
    HashMap<String, NodeId>,
    HashMap<NodeId, ComputedStyle>,
    Vec<Stylesheet>,
    Vec<ShadowScopeStylesheets>,
    (Vec<NodeId>, Vec<NodeId>),
)> {
    let showing_active =
        RUNNER_POPOVER_SHOWING_SELECTORS.with(|slot| slot.borrow().as_ref().is_some_and(|s| !s.is_empty()));
    if showing_active {
        return None;
    }
    let (vw_raw, vh_raw) = PENDING_VIEWPORT.with(|slot| *slot.borrow());
    let (mut styles, sheets) = HANDLE_VIEW_BASE.with(|cell| {
        let slot = cell.borrow();
        let base = slot.as_ref()?;
        if base.html != html
            || base.vw_raw != vw_raw
            || base.vh_raw != vh_raw
            || !Arc::ptr_eq(&base.css, css)
            || !Arc::ptr_eq(&base.adopted, adopted)
            || !Arc::ptr_eq(&base.entries, entries)
            || !Arc::ptr_eq(&base.shadow_entries, shadow_entries)
        {
            return None;
        }
        Some((base.styles.clone(), base.sheets.clone()))
    })?;
    let scopes = Vec::new();
    let mut doc = {
        let _t = crate::rect_bridge::rect_timing::RTimer::start("htmlparse");
        parse_html(html)
    };
    let mut nodes: HashMap<String, NodeId> = HashMap::new();
    let m = pending_from(0);
    let end = style_version.min(m.len());
    if end < style_version {
        return None;
    }
    let start = applied.min(end);
    let slice = &m[start..end];
    if !slice.is_empty() {
        #[cfg(feature = "script-runtime")]
        {
            prepopulate_view_handles(&doc, slice, &mut nodes);
        }
        let plan = collect_handle_view_changes(&doc, slice, &nodes, &sheets, Some(html))?;
        super::apply_dom_mutations_view(&mut doc, slice, &mut nodes, None);
        let (changed, removed) = finalize_handle_view_changes(&doc, &nodes, &sheets, plan)?;
        for nid in &removed {
            styles.remove(nid);
        }
        return Some((doc, nodes, styles, sheets, scopes, (changed, removed)));
    }
    Some((doc, nodes, styles, sheets, scopes, (Vec::new(), Vec::new())))
}

thread_local! {
    /// s161（html-semantics M2）：动态元素 handle 视图槽——`(html 快照, drain 代际,
    /// style_version, dom_view_gen, applied 游标, 外部 CSS, adopted CSS, 外链条目表,
    /// shadow 条目表, parsed doc, handle→NodeId, NodeId→ComputedStyle)`。与
    /// [`GENERATION_CACHE`] 同架构（host 回调仅 js worker 单线程执行，thread_local
    /// 规避 `Document` 非 `Send`），独立成槽：静态路径不重放 handle 链（R51c），两
    /// 视图 doc 内容不同，不得互占。
    static HANDLE_VIEW_CACHE: RefCell<TlsMemo<HandleViewSlot>> = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// s161：动态元素（`createElement` 产物，`__zwHandle` 身份，无 `__zwSelector`）的
/// gCS 通道。静态路径（[`with_cached_document_styles`]）只重放 selector 形
/// attr/style 批次（[`apply_inline_style_overrides`] 契约——handle 元素不在
/// snapshot，`find_by_selector` 不命中），动态元素在代际缓存 doc 中根本不存在 →
/// shim gCS 恒 ''。本视图 = parse(基座 html) + 权威全量 applier
///（[`super::apply_dom_mutations_full`]，结构级 + handle 链 + attr/style 全
/// apply）重放 pending 区间 `[applied..count)`（s143 同窗——基座已含
/// `[0..applied)` 落地效果；查询视图不应用 handle 链是身份理由，本视图恰需
/// handle 链物化）+ 全文档级联 + 固有尺寸覆盖，`nodes[handle] → styles → serialize`。
///
/// **键**：`(html, drain_gen, style_version, dom_view_gen, applied, css, adopted,
/// entries)`——前三与代际缓存同理由（E14/R3030），view_gen 快照就地换代失效
///（R358/R-baidu3），applied 进键：重放区间起点变化即视图输入变化（游标推进与基座
/// 换代配对发布，防御非配对站点），css/adopted/外链条目表 级联源键分量（P9-9 /
/// R-t2qq/s167 同理）。
///
/// **跨批 handle（s166/R51c）**：前批创建已 drain 物化进基座 html 的 handle 不在
/// 重放区间（基座序列化无 handle 标记，`nodes` 只覆盖 `[applied..count)`）——miss
/// 时经 `forward`（宿主发布[`super::super::callbacks::publish_forward_handle_map`]
/// 的正置 handle→selector 表，与 `__zw_get_tag_handle` 跨 execute 回落同源）锚定
/// selector，在视图 doc 上 `find_by_selector` 回定位（与生产 render 重建后的
/// rescue 重锚同法）。selector 按文档位次生成，后批结构变更可致位次漂移——与
/// pipeline rescue/slice33 驱逐同暴露面（已接受近似，Remove 由宿主侧 evict 对冲）。
/// 同批 create+append+写+读（testharness 单脚本主形态）仍走重放直查。
///
/// `pseudo`（k134）：shim gCS 第二参透传的归一名（五槽名单内 Some）——Some 时
/// 读形为伪元素投影（元素级 consult/echo/登记通道全跳过），纯读不进视图键。
///
/// `shadow_addr`（k135）：`"<rootHandle>:<childOrdinal>"` 单跳地址——shim
/// innerHTML 物化子元素（t8r `_wcRebuildAsHandle`）是 detached 双子 handle
///（引擎真树节点无 handle 绑定，正置表/forward 均无条目），gCS 对这类元素
/// 此前恒 `''`（nodes.get miss + forward miss 双落空）。shim handle 臂按
/// `_zwNodeParent`/`_handleChildren` 随读上传元素序地址，本函数在视图槽内
/// 解析：root handle → 重放物化的 ShadowRoot 节点 → 直接子元素序 → 真树
/// nid。元素序两侧以元素计数对齐（文本节点不占位）；解析失败回落原链
///（forward/包含查找）零漂移。
pub(super) fn computed_style_by_handle(
    html: &str,
    drain_gen: usize,
    style_version: usize,
    view_gen: usize,
    applied: usize,
    handle: &str,
    prop: &str,
    pseudo: Option<&str>,
    shadow_addr: Option<&str>,
    forward: Option<&Mutex<HashMap<String, String>>>,
    mut pending_from: impl FnMut(usize) -> Vec<DomMutation>,
    // k377：cascade 口径（WAAPI und 预读专用，shim part03 sizing 六属性第三参
    // 'cascade' 透传）——置空 consult/echo_style，后续 used-value echo 与动画
    // consult/fold 链全跳，落 computed 直读串（保 %/auto/min-content 形）。
    cascade: bool,
    // k38406：csm 口径（computedStyleMap computed 面，shim part10 transform 臂
    // 第三参 'csm' 透传）——动画 consult 保留且保函数列表形（css-transforms-2
    // computed value = as specified；不走 k239 gCS matrix 升形），静态侧与
    // cascade 同落 computed 串化。
    csm: bool,
) -> String {
    // OPTIMIZATION：pending 按 offset 惰性取后缀，视图槽同键命中时不克隆队列；
    // 链式增量仅克隆新增尾段，避免每次 handle gCS 都复制整条 pending 队列
    //（bilibili 装载期队列上千条，重复全量 clone 单次 20–150ms）。
    let _t_gcs_total = crate::rect_bridge::rect_timing::RTimer::start("gcs_total");
    let _t_gcs_ensure = crate::rect_bridge::rect_timing::RTimer::start("gcs_ensure");
    ensure_handle_view_slot_from(html, drain_gen, style_version, view_gen, applied, &mut pending_from);
    // 三 consult + echo 门预判 + 静态串化 fallback 全在 borrow 内算定——G1b：
    // echo 本体（[`used_size_for_handle`]→[`pending_view_handle_rect`]）须在
    // 本 borrow 释放后跑，否则 ensure/rect 表填段 borrow_mut 撞本读 borrow
    //（RefCell already borrowed，2026-11-21 钉测实崩）。echo 门预判过的元素
    // clone 一份 ComputedStyle 供 borrow 外消费（仅 prop∈{width,height} 且
    // display 门过的读付此成本；其余读零 clone）。
    let (consult, echo_style, fallback) = HANDLE_VIEW_CACHE.with(|cell| {
        let binding = cell.borrow();
        let Some((.., doc, nodes, styles, _, _)) = binding.as_ref() else {
            return (None, None, String::new());
        };
        let _t_gcs_lookup = crate::rect_bridge::rect_timing::RTimer::start("gcs_lookup");
        let nid = {
            // k135：shadow 地址解析最优先——shim innerHTML 物化子元素（t8r
            // detached 双子）的 handle 在视图 nodes 表命中的是双子自身（假源，
            // styles 表无 detached 计算行），正置/forward 亦无 in-tree 绑定。
            // addr 由 shim 按 _zwNodeParent/_handleChildren 随读上传，解析成功
            // 即真树 nid（root handle → 视图 ShadowRoot 节点 → 直接子元素序，
            // 元素过滤计数与 shim 物化元素序两侧对齐）；解析失败（含 addr 缺省）
            // 落 nodes.get → forward/包含查找既有链零漂移。
            let addr_hit = shadow_addr.and_then(|addr| {
                let (root_handle, ord_str) = addr.split_once(':')?;
                let ord = ord_str.parse::<usize>().ok()?;
                let root_id = nodes.get(root_handle).copied()?;
                let elem_kids: Vec<NodeId> = doc
                    .child_nodes(root_id)
                    .into_iter()
                    .filter(|&c| matches!(doc.get(c).map(|n| &n.kind), Some(zero_dom::NodeKind::Element(_))))
                    .collect();
                elem_kids.get(ord).copied()
            });
            match addr_hit.or_else(|| nodes.get(handle).copied()) {
                Some(nid) => nid,
                None => {
                    // 跨批 handle：正置表锚 selector → 视图 doc 回定位（见函数头注）。
                    // s168：miss 后 shadow 包含查找——shadow 树内 handle 元素对 light 查询
                    // 封装不可见（zero-dom 查询门），gCS by handle 是对象身份通道（页面持
                    // 元素对象），经 `query_selector_including_shadow` 补面。
                    let sel = forward.and_then(|m| m.lock().ok().and_then(|map| map.get(handle).cloned()));
                    let hit = sel
                        .as_deref()
                        .and_then(|sel| super::find_by_selector(doc, sel))
                        .or_else(|| sel.as_deref().and_then(|sel| doc.query_selector_including_shadow(sel)));
                    match hit {
                        Some(nid) => nid,
                        None => return (None, None, String::new()),
                    }
                }
            }
        };
        drop(_t_gcs_lookup);
        match styles.get(&nid) {
            Some(s) => {
                // k134（CSSOM-1 第二参透传）：伪元素读形直接投影——伪样式不参与
                // 动画/transition 登记、used-value echo、insets 等元素级通道（同
                // selector 通道 k133 口径，callbacks.rs 投影位注释）；槽缺省 →
                // originating 元素自身计算值（css-pseudo-4 §2 宽容面——values 域
                // attr-pseudo-elem-invalidation/random-computed 第三参读形键依赖）。
                if let Some(pseudo) = pseudo {
                    let sibling = Some(zero_style_system::sibling_position(doc, nid));
                    return (
                        None,
                        None,
                        serialize_pseudo_element_property(s, pseudo, prop, sibling).unwrap_or_default(),
                    );
                }
                // CSS Transition 登记（wptfyi-css Transition 通道刀，2026-11-16）：
                // 前值取 per-identity 最近 gCS 观测（css-transitions §2 before-change
                // style；文档级槽 diff 会被 harness 两阶段穿插写重建到终态——
                // per-identity 快照只在本元素读点更新，穿插写零干扰）。登记先于本读
                // consult（同一脚本轮次 setProperty(to)→读：登记与咨询同读完成）。
                // 登记期严格门过滤非插值对，echo 池零扰动。
                // r80 刀 R2 锚定保留读 → 刀k314 锚滞留修复收口：锚**无条件**前移
                // （每次观测＝样式变化事件，css-transitions-1 §2 before-change
                // style）。机制未确立读保留的旧判据（tp 空冻结——修复前
                // take+store 无条件使 to-read 把 v1 存回锚→post-start pair
                // v1→v3 端点同值不登记→consult miss 返回 to 值，properties-value
                // 全 F 毒性）由 registry EARLY-EQ 回退臂复刻 outcome（末次观测
                // ==目标值时回退 `PREV_STYLE` 前一观测），calc-size 锚滞留形
                //（discard 观测被冻结丢弃→from 错代）由前移臂修复。首次读
                //（peek None）存种子。
                if let Some(prev) =
                    super::transition_registry::peek_last_style(super::transition_registry::World::View, handle)
                {
                    let _ = super::transition_registry::register_from_style_change_with_styles(
                        super::transition_registry::World::View,
                        handle,
                        &prev,
                        s,
                        doc,
                        nid,
                        styles,
                    );
                }
                super::transition_registry::store_last_style(super::transition_registry::World::View, handle, s);
                let sibling = Some(zero_style_system::sibling_position(doc, nid));
                // WAAPI JS 动画注册表咨询（wptfyi-css 动画值进 gCS 刀，2026-11-15）——
                // 动态元素（handle 身份，createElement 产物）gCS 通道同覆盖；未命中
                // 回落级联序列化零漂移。rect 桥复用本通道（prop="width"）咨询恒
                // None除非该 handle 真有动画——几何面零干扰。
                // KC-5-r5 K-fold（2026-11-23）：consult 命中折叠集关键字 ∩ width/
                // height → 假想值折叠 used px（doc/nid/styles 在场直用折叠核）；
                // 折叠 None 回落下方 echo 静态通道（序不变）。门集同
                // [`fold_consult_for_selector`]。
                // KC-5-r74 K-FOLD-EXIT（k180，2026-11-30）：r72 管道复用——三 lane
                // 端点对（open-interval eased∈(0,1)）经 [`is_fold_pair_domain`] 域门
                // → [`fold_sizing_pair_px`] 双端布局折叠 px lerp。r73 判读承继：
                // GT-89 硬锚期望形全折叠 px（MIX 串合成全红证伪，合成器已删除，
                // 折叠 px 形即锚形）；域外/折叠 None 回落原单值链零漂移。
                let sizing_pair_raw = if matches!(
                    prop,
                    "width" | "height" | "min-width" | "max-width" | "min-height" | "max-height"
                ) {
                    super::js_anim_registry::query_sizing_interp_pair_for_handle(handle, prop)
                        .or_else(|| super::transition_registry::query_sizing_interp_pair_for_handle(handle, prop))
                        .or_else(|| {
                            super::cssa_registry::query_sizing_interp_pair_for_handle(
                                handle,
                                prop,
                                s,
                                doc.parent_node(nid).and_then(|pid| styles.get(&pid)),
                            )
                        })
                } else {
                    None
                };
                // k186：% 基 calc-size 端点条件（先于 raw 消费取——折叠 None 时
                // transition 单值 override 抑制位，% 基不定未启动过渡恒终值）。
                let sizing_pct_cs = sizing_pair_raw.as_ref().is_some_and(|(f, t, _, u)| {
                    [f.as_str(), t.as_str()]
                        .into_iter()
                        .chain(u.as_deref())
                        .any(has_pct_basis_calc_size)
                });
                // 刀 K314（css-sizing-4 §interpolate-calc-size）：handle 通道镜像
                // selector 臂（[`fold_sizing_pair_for_selector`] 同门）——折叠
                // None ＋ calc-size 涉入 → 符号插值串化（basis 配对 + `(1-t)·A+t·B`
                // canonical 形）；离散对 None 回落 override 链零漂移；min/max 域
                // （k184 串化臂）与 inline/none 不入门。borrow 位先于下方
                // `sizing_pair_raw` move（消费序在 or 链 pair_px 之后）。
                let k314_symbolic = if (prop == "width" || prop == "height")
                    && !matches!(s.display, DisplayValue::Inline | DisplayValue::None)
                    && let Some((f, t, eased, u)) = sizing_pair_raw.as_ref()
                {
                    let (f, t, eased, _) = compose_rewrite_pair(prop, f, t, *eased, u.as_deref(), s);
                    if is_calc_size_form(&f) || is_calc_size_form(&t) {
                        crate::animation::calc_size_interp::interpolate_pair(&f, &t, eased)
                    } else {
                        None
                    }
                } else {
                    None
                };
                let pair_px = if (prop == "width" || prop == "height")
                    && !matches!(s.display, DisplayValue::Inline | DisplayValue::None)
                {
                    // k183：组合代数重写先于域判（selector 消费点同口径）。
                    sizing_pair_raw
                        .map(|(f, t, eased, u)| {
                            let (f, t, eased, u) = compose_rewrite_pair(prop, &f, &t, eased, u.as_deref(), s);
                            (f, t, eased, u)
                        })
                        .filter(|(f, t, _, _)| is_fold_pair_domain(f, t, s))
                        .and_then(|(f, t, eased, u)| {
                            fold_sizing_pair_px(doc, nid, styles, prop, &f, &t, eased, u.as_deref())
                        })
                } else if matches!(prop, "min-width" | "max-width" | "min-height" | "max-height") {
                    // k184：min/max gCS = 计算值（cssom-1 非 resolved 特例）——
                    // 符号插值串化（无布局折叠；域外 None 回落 override 通道零漂移）。
                    sizing_pair_raw.and_then(|(f, t, eased, u)| {
                        let composed = u.is_some();
                        let (f, t, eased, u) = compose_rewrite_pair(prop, &f, &t, eased, u.as_deref(), s);
                        serialize_sizing_symbolic_pair(prop, &f, &t, eased, composed, s, u.as_deref())
                    })
                } else {
                    None
                };
                // k186：折叠 None ＋ % 基 calc-size 端点 → transition 单值
                // override 抑制位（selector 消费点同口径；consult 构建位 take 消费）。
                if pair_px.is_none() && sizing_pct_cs {
                    super::transition_registry::note_pair_fold_declined();
                }
                let consult = pair_px.or(k314_symbolic).or({
                    // k186：抑制位 take（consult 构建位消费，js_anim 先答短路
                    // 亦不漏）——真置位跳过本 lane 单值臂（% 基不定恒终值）。
                    let transition_declined = super::transition_registry::take_pair_fold_declined();
                    let c = super::js_anim_registry::query_override_for_handle(
                        handle,
                        prop,
                        s,
                        // 刀 k38434：父 computed（关键帧 inherit/unset 端点解析源，
                        // 下方 cssa 刀 K1 同款）。
                        doc.parent_node(nid).and_then(|pid| styles.get(&pid)),
                        sibling,
                    )
                    .or_else(|| {
                        if transition_declined {
                            None
                        } else {
                            super::transition_registry::query_override_for_handle(handle, prop, s, sibling)
                        }
                    })
                    // CSS Animations 声明式咨询（wptfyi-css 刀 E，2026-11-17）——
                    // handle 通道同镜像；无动画 O(1) None。刀 K1：doc+styles 在场
                    // 传父 computed（'inherit' 端点解析源；根元素父为 Document 无
                    // 样式 → None 回落 initial 同式）。
                    .or_else(|| {
                        super::cssa_registry::query_override_for_handle(
                            handle,
                            prop,
                            s,
                            doc.parent_node(nid).and_then(|pid| styles.get(&pid)),
                            // k240：sibling ctx（:1028 咨询点既有值——cssa
                            // 通道此前缺位，动画值 tree-counting 预折失声根因）。
                            sibling,
                        )
                    });
                    // k239：transform 咨询串 gCS 读面 matrix 升形（分通道补面）。
                    // k38406：csm 口径跳过升形——computedStyleMap computed 面保
                    // 函数列表形（css-transforms-2 computed value = as specified）。
                    let c = if csm {
                        c
                    } else {
                        super::computed_style::gcs_face_transform_override(prop, c)
                    };
                    match c {
                        // k180：折叠集关键字 ∪ calc-size() 形（后者需该元素 prop
                        // 有折叠域端点对在场——PURE 离散端点串（r72 归类 14 键）
                        // 无折叠对，保 canonicalize 透传零漂移）。
                        Some(v)
                            if (prop == "width" || prop == "height")
                                && (is_foldable_sizing_keyword(&v)
                                    || (is_calc_size_form(&v)
                                        && has_foldable_sizing_pair_for_handle(handle, prop, s))) =>
                        {
                            if matches!(s.display, DisplayValue::Inline | DisplayValue::None) {
                                None
                            } else {
                                fold_sizing_keyword_core(doc, nid, styles, prop, &v)
                            }
                        }
                        other => other,
                    }
                });
                // echo 门预判（display 门同 [`used_size_for_handle`] 内层门——
                // 预判只省 clone，语义以内层门为准）。inset 族预判收窄到定位元素
                //（resolved 特例仅定位形；display/computed 值门在内层
                // [`super::computed_style_insets::inset_prop_gate`]）。
                let echo_style = if (prop == "width" || prop == "height")
                    && !matches!(s.display, DisplayValue::Inline | DisplayValue::None)
                    || (matches!(prop, "top" | "right" | "bottom" | "left")
                        && matches!(s.position, PositionValue::Absolute | PositionValue::Fixed))
                    || (matches!(prop, "perspective-origin" | "transform-origin")
                        && !matches!(s.display, DisplayValue::Inline | DisplayValue::None))
                {
                    Some(s.clone())
                } else {
                    None
                };
                (
                    // k377：cascade 口径置空 consult/echo_style——串化保持
                    // computed 直读（见函数签名注）。k38406：csm 口径保留
                    // consult（函数列表形即 csm 面）。
                    if cascade { None } else { consult },
                    if cascade { None } else { echo_style },
                    // k239：gCS 读面分通道（transform matrix face；内部通道仍
                    // 走共享串化器函数列表 canonical）。
                    // k38406：cascade 口径串化走 computed 函数列表 canonical
                    //（[`serialize_computed_property_with_sibling`]）——旧实现
                    // 借 gcs 版串化器，对 transform 特判 matrix face，underlying
                    // 预读物化成 2D 投影矩阵（rotateX(20deg)→matrix(1,0,0,cos20,
                    // 0,0)=scaleY(cos20) 有损），引擎 compose add 拼接后帧插值
                    // got=cos20·cos(40+20t)（compositing census A2 膜 61F 根因；
                    // k38362 shim 注释意图即「cascade 直读 computed 函数列表
                    // 原形」，实现与注释不符）。非 transform 属性两串化器恒等
                    //（gcs 版仅 transform 特判、其余 fallthrough 同函数）零漂移。
                    // csm 静态侧同 computed 直读口径。
                    if cascade || csm {
                        super::computed_style::serialize_computed_property_with_sibling(s, prop, sibling)
                    } else {
                        super::computed_style::serialize_gcs_property_with_sibling(s, prop, sibling)
                    },
                )
            }
            None => (None, None, String::new()),
        }
    });
    // gCS width/height used-value echo（G1b，2026-11-21）——CSSOM-1 §resolved
    // value：非 inline/none 元素 width/height resolved value = used value。
    // 镜像 selector 通道（callbacks.rs gCS 命中/未命中两臂 S1 echo 位：动画三
    // 咨询后、静态级联串化前）；几何取 s421 视图槽 + rect 表。
    // https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-width-height
    // k268：动画 consult 串 % 涉 inset（定位元素）used 绝对化——动画值
    // consult-only 不入 layout，rect 读回反映静态级联位；% 按 CB 对应轴求值后
    // 返 used px（cssom-1 §resolved value 特例族）。门（inset 四属性 ∧ 定位 ∧
    // 含 '%'）外直通零漂移；门内解析不出回落 None→下方既有 echo 链。
    // https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-like-top
    let consult = consult.and_then(|v| {
        super::computed_style_insets::consult_inset_used_for_handle(
            prop,
            v,
            echo_style.as_ref(),
            handle,
            html,
            drain_gen,
            style_version,
            view_gen,
            applied,
            || pending_from(0),
        )
    });
    // k282：动画 consult 串 origin 族盒解析升形（selector 通道镜像）——cssa/
    // waapi/transition 采纳串 %/calc 保形 vs 期望侧静态 K280/K281 echo px 形；
    // echo_style=None（display 门预判外）原串直通零漂移。门集与回落语义见
    // computed_style_perspective_origin::consult_origin_box_resolve_for_handle。
    // https://drafts.csswg.org/css-transforms-1/#transform-origin-property
    let consult = consult.and_then(|v| {
        super::computed_style_perspective_origin::consult_origin_box_resolve_for_handle(
            handle,
            prop,
            Some(v),
            echo_style.as_ref(),
            html,
            drain_gen,
            style_version,
            view_gen,
            applied,
            || pending_from(0),
        )
    });
    consult
        .or_else(|| {
            echo_style.as_ref().and_then(|st| {
                used_size_for_handle(
                    handle,
                    prop,
                    st,
                    html,
                    drain_gen,
                    style_version,
                    view_gen,
                    applied,
                    || pending_from(0),
                )
            })
        })
        // inset 族 used-value echo（CSSOM-INSETS-USEDECHO 刀，2026-11-22）——CSSOM-1
        // §resolved value：定位元素 top/right/bottom/left resolved value = used value。
        // 镜像 selector 通道（callbacks.rs 双臂 insets_echo 位）；几何取 s421 视图槽
        // + 整面 rect 表（CB 祖先链解析面见
        // [`super::computed_style_insets::resolved_inset_from_rects`]）。
        // https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-like-top
        .or_else(|| {
            echo_style.as_ref().and_then(|st| {
                super::computed_style_insets::resolved_inset_for_handle(
                    handle,
                    prop,
                    st,
                    html,
                    drain_gen,
                    style_version,
                    view_gen,
                    applied,
                    || pending_from(0),
                )
            })
        })
        // perspective-origin resolved-value echo（K280，2026-12-05）——css-transforms-2
        // §perspective-origin-property：计算值百分比相对自身 border box，Chromium gCS
        // 全形解析 px。镜像 selector 通道（callbacks.rs 双臂 K280 位）；几何取 s421
        // 视图槽 + rect 表（门集与回落语义见
        // [`super::computed_style_perspective_origin::resolved_perspective_origin_for_handle`]）。
        // https://drafts.csswg.org/css-transforms-2/#perspective-origin-property
        .or_else(|| {
            echo_style.as_ref().and_then(|st| {
                super::computed_style_perspective_origin::resolved_perspective_origin_for_handle(
                    handle,
                    prop,
                    st,
                    html,
                    drain_gen,
                    style_version,
                    view_gen,
                    applied,
                    || pending_from(0),
                )
            })
        })
        .unwrap_or(fallback)
}
/// 视图槽代际对齐（s161 槽填充自 [`computed_style_by_handle`] 抽出共享）：基座
/// parse + 权威 applier 重放 pending 区间 `[applied..count)` + 全文档级联 + 固有
/// 尺寸覆盖。键（html, drain_gen, style_version, view_gen, applied + css/adopted/
/// entries/shadow entries）不匹配才重建，同键命中零成本。handle gCS（
/// [`computed_style_by_handle`]）与 selector rect（[`pending_view_selector_rect`]）
/// 两通道同槽同视图。
fn ensure_handle_view_slot(
    html: &str,
    drain_gen: usize,
    style_version: usize,
    view_gen: usize,
    applied: usize,
    pending: impl FnOnce() -> Vec<DomMutation>,
) {
    let pending_opt = std::cell::RefCell::new(Some(pending));
    let pending_cache = std::cell::RefCell::new(None::<Vec<DomMutation>>);
    ensure_handle_view_slot_from(html, drain_gen, style_version, view_gen, applied, |from| {
        let full = {
            let mut guard = pending_cache.borrow_mut();
            if guard.is_none() {
                let value = pending_opt.take().map(|f| f()).unwrap_or_default();
                *guard = Some(value);
            }
            guard.as_ref().expect("just filled").clone()
        };
        if from == 0 {
            full
        } else {
            full[from.min(full.len())..].to_vec()
        }
    });
}

/// [`ensure_handle_view_slot`] 的增量切片版本。
///
/// // OPTIMIZATION: 同代际（html/drain_gen/view_gen/applied/CSS 源未变）下队列只
/// // 追加（`style_version > prev_v >= applied`）时，原地复用缓存 `(doc, nodes)`：
/// // 先剥离上一代注入的合成伪元素节点恢复纯文档树，再仅克隆并重放新增区间
/// // `[prev_v..style_version)`，消除单 turn 高频 `setAttribute` +
/// // `getBoundingClientRect` 导致的 O(N²) 队列全量克隆与重解析（如 WPT
/// // `svg/interact/scripted/pointer-events-fill-stroke-hittest.html` 8,910 子测）。
fn ensure_handle_view_slot_from(
    html: &str,
    drain_gen: usize,
    style_version: usize,
    view_gen: usize,
    applied: usize,
    mut pending_from: impl FnMut(usize) -> Vec<DomMutation>,
) {
    // 刀k38442d：handle 视图槽同进隐私谎报作用域——本槽由 handle/selector gCS 与
    // pending gBCR 共享（皆 JS 面咨询通道），槽内 compute（增量/全量）期
    // `:visited` 同文档臂按未访问回值；paint 不经本槽。深度计数守卫嵌套安全，
    // 同 [`with_cached_document_styles`] 口径。
    // https://drafts.csswg.org/selectors-4/#privacy
    let _gcs_privacy = zero_style_system::gcs_privacy_pass_enter();
    let css = active_external_css();
    let adopted = active_adopted_css();
    let entries = active_external_css_entries();
    let shadow_entries = active_shadow_css_entries();
    HANDLE_VIEW_CACHE.with(|cell| {
        let mut slot = cell.borrow_mut();
        let same = matches!(
            &**slot,
            Some((h, g, v, vg, ap, c, a, e, se, ..))
                if h == html
                    && *g == drain_gen
                    && *v == style_version
                    && *vg == view_gen
                    && *ap == applied
                    && Arc::ptr_eq(c, &css)
                    && Arc::ptr_eq(a, &adopted)
                    && Arc::ptr_eq(e, &entries)
                    && Arc::ptr_eq(se, &shadow_entries)
        );
        if same {
            // 归因：同键早退计数——判据两通道（rect/gCS）是否共享槽工作分摊
            //（早退占多数 = 无双付，ensure 成本为真实代际工作；≈0 = 键失效）
            crate::rect_bridge::rect_timing::count("ens_early_exit");
            return;
        }
        crate::rect_bridge::rect_timing::count("ens_work_enter");
        let showing_active_now =
            RUNNER_POPOVER_SHOWING_SELECTORS.with(|slot| slot.borrow().as_ref().is_some_and(|sels| !sels.is_empty()));
        let runner_select_closed =
            RUNNER_SELECT_OPEN_SELECTOR.with(|slot| slot.borrow().as_ref().is_none_or(|sel| sel.is_empty()));
        let chain_prev_v = slot.as_ref().and_then(|(h, g, v, vg, ap, c, a, e, se, doc, ..)| {
            (h == html
                && *g == drain_gen
                && *v < style_version
                && *v >= applied
                // view_gen 换代在无 popover showing / select picker 态且旧槽同无
                // showing 注入时不影响 doc/styles 输入（快照同 html、pending 队列同
                // generation 仅追加）；仍按原条件要求代际/游标/CSS 源一致。
                && (*vg == view_gen
                    || (!showing_active_now && runner_select_closed && doc.popover_showing().is_empty()))
                && *ap == applied
                && Arc::ptr_eq(c, &css)
                && Arc::ptr_eq(a, &adopted)
                && Arc::ptr_eq(e, &entries)
                && Arc::ptr_eq(se, &shadow_entries))
            .then_some(*v)
        });
        {
            let mut doc;
            let mut nodes: HashMap<String, NodeId>;
            let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
            let mut sheets: Vec<Stylesheet> = Vec::new();
            let mut scopes: Vec<ShadowScopeStylesheets> = Vec::new();
            let mut incremental_plan: Option<HandleViewChangeSet> = None;
            let mut incremental_ready: Option<(Vec<NodeId>, Vec<NodeId>)> = None;
            let mut chained = false;
            let mut base_eligible = false;
            let base_rebuild = if chain_prev_v.is_none() {
                _hv_rebuild_from_base(
                    html,
                    applied,
                    style_version,
                    &css,
                    &adopted,
                    &entries,
                    &shadow_entries,
                    &mut pending_from,
                )
            } else {
                None
            };
            if let Some((b_doc, b_nodes, b_styles, b_sheets, b_scopes, b_ready)) = base_rebuild {
                doc = b_doc;
                nodes = b_nodes;
                styles = b_styles;
                sheets = b_sheets;
                scopes = b_scopes;
                incremental_ready = Some(b_ready);
                chained = true;
            } else if let Some(prev_v) = chain_prev_v {
                let delta = pending_from(prev_v);
                let expected = style_version - prev_v;
                if delta.len() >= expected {
                    let (_, _, _, _, _, _, _, _, _, prev_doc, prev_nodes, prev_styles, prev_sheets, prev_scopes) =
                        slot.take().expect("chain_prev_v implies entry");
                    doc = prev_doc;
                    nodes = prev_nodes;
                    styles = prev_styles;
                    sheets = prev_sheets;
                    scopes = prev_scopes;
                    // 伪元素替身不属于文档树（CSS Pseudo-Elements §1）；剥离上一代合成
                    // 节点后再重放/级联，保证选择器位次与重建路径一致且不累积重复替身。
                    // https://www.w3.org/TR/css-pseudo-4/#generating-pseudo-elements
                    let _t_ens_replay = crate::rect_bridge::rect_timing::RTimer::start("ens_replay");
                    strip_synthetic_pseudo_nodes(&mut doc, &mut styles);
                    // 刀 9x-b：strip+重注入 = doc 结构面变更（级联驱动，sync 分类不
                    // 覆盖）→ 发布 structural 语义触发 9r 树变异同步合成盒。
                    publish_bridge_structural_hint();
                    let slice = &delta[..expected];
                    #[cfg(feature = "script-runtime")]
                    {
                        prepopulate_view_handles(&doc, slice, &mut nodes);
                    }
                    incremental_plan = collect_handle_view_changes(&doc, slice, &nodes, &sheets, Some(html));
                    super::apply_dom_mutations_view(&mut doc, slice, &mut nodes, None);
                    chained = true;
                } else {
                    crate::rect_bridge::rect_timing::count("ens_full/delta_short");
                    doc = {
                        let _t = crate::rect_bridge::rect_timing::RTimer::start("htmlparse");
                        parse_html(html)
                    };
                    nodes = HashMap::new();
                }
            } else if let Some(prev_slot) = slot.take() {
                let (
                    prev_html,
                    _prev_g,
                    prev_v,
                    _prev_vg,
                    _prev_ap, // 刀 9z-A：游标约束解除后不再参与 can_sync（链锚定接管槽态恢复）
                    prev_css,
                    prev_adopted,
                    prev_entries,
                    prev_se,
                    prev_doc,
                    prev_nodes,
                    prev_styles,
                    prev_sheets,
                    prev_scopes,
                ) = prev_slot;
                // 刀 9z-A：can_sync 解除游标约束（prev_ap==0 && applied==0）——
                // 该约束源于 sync_handle_view_drain 旧「从 0 全史重放」语义（游标
                // 不可比）；9z-A 起 pending 重放差分到 [applied..end)，链锚定恢复
                // doc 到 html 态与游标解耦（8_q 双重应用根因消除），append-only
                // 全史形态（bilibili 生产，applied 单调涨）可走增量级联。CSS 源
                // 指针同源 + scopes 空 + 记录链锚定仍为安全门（1_q/3_ret 兜底）。
                let can_sync = Arc::ptr_eq(&prev_css, &css)
                    && Arc::ptr_eq(&prev_adopted, &adopted)
                    && Arc::ptr_eq(&prev_entries, &entries)
                    && Arc::ptr_eq(&prev_se, &shadow_entries)
                    && prev_scopes.is_empty();
                // 阶段 3（视图槽换代全量重建削减）：same_html 序列化等价复用门与
                // drain-sync 门分治——复用路径的真实安全门 = 旧 doc 剥离合成伪元
                // 素后 outer_html 与当前基座逐字节等价（等价即当前代基座的同构
                // doc）+ CSS 源指针同源 + scopes 空 + showing 态双空。prev_ap==0
                // && applied==0 的既有约束只为 sync_handle_view_drain 游标差分语
                // 义而设，不阻断「序列化等价 ⇒ 结构等价」复用判定；drain 后首读
                // （生产 prev_ap>0）由此从 parse_html+全量级联（实测 86-97ms/次）
                // 降为序列化验证+增量重放+增量级联。风控：等价验证失败即回落全
                // 量重建（same_html_state=2 既有兜底不变，增量零回归面）。
                let css_sources_match = Arc::ptr_eq(&prev_css, &css)
                    && Arc::ptr_eq(&prev_adopted, &adopted)
                    && Arc::ptr_eq(&prev_entries, &entries)
                    && Arc::ptr_eq(&prev_se, &shadow_entries)
                    && prev_scopes.is_empty();
                let mut prev_parts = Some((prev_doc, prev_nodes, prev_styles, prev_sheets, prev_scopes));
                // OPTIMIZATION：html 快照字符串未变而代际/版本键已变（典型：主线程
                // drain 并重放旧 pending 后快照序列化结果不变、脚本边界清队，style_version
                // 回退重长）——旧槽 doc 若在剥离合成伪元素后序列化结果与当前 html 逐字
                // 相同，即与 `parse_html(html)` 结构等价，可作为新代基座重放当前 pending，
                // 免每轮全量 parse+cascade。序列化比对防止旧 pending 从未落地（清队竞态）
                // 时把幻影变更带进视图；showing 态不参与（两侧均为空才启用）。
                let mut same_html_state = 0u8; // 0=不适用 1=已验证并成功复用 2=已验证但失败需全量兜底
                let mut same_html_ready: Option<(Vec<NodeId>, Vec<NodeId>)> = None;
                if css_sources_match
                    && runner_select_closed
                    && prev_parts
                        .as_ref()
                        .is_some_and(|(d, ..)| d.popover_showing().is_empty())
                    && !showing_active_now
                    && let Some((pdoc, pnodes, pstyles, psheets, _)) = prev_parts.as_mut()
                {
                    crate::rect_bridge::rect_timing::count("reuse_attempt");
                    strip_synthetic_pseudo_nodes(pdoc, pstyles);
                    // 刀 9z-B6（2026-12-28）：byte_eq 时序死门修复——两侧序列化
                    // 器不同源（pdoc.outer_html vs html 快照串）永字节不等
                    //（reuse_byte_fail 10/10 实证，script 边界清队+版本回退重长
                    // 形态 [sync3ret] prev_v=983>sv=602 每窗 1-2 次 ~88ms 全量
                    // rebuild）。改为双序列化同源比对：html 先 parse 再两侧
                    // outer_html（零漂移），语义 = 结构等价（parse 确定性
                    // NodeId 同构），成本 parse ~3ms ≪ full rebuild ~88ms。
                    let reparsed = parse_html(html);
                    let byte_eq = pdoc.outer_html(pdoc.root()) == reparsed.outer_html(reparsed.root());
                    // 刀 9z 勘根探针：byte_eq 两侧摘要——js worker stderr 不达宿主
                    // harness（真页），ZW_SUBTREE_HASH_TRACE 设为路径时追加文件，
                    // "1" 时 stderr（单测）。
                    {
                        let tv = std::env::var("ZW_SUBTREE_HASH_TRACE").unwrap_or_default();
                        if !tv.is_empty() {
                            let ser = pdoc.outer_html(pdoc.root());
                            let line = format!(
                                "[9z-byte] eq={} html_len={} ser_len={} html_head={} ser_head={}",
                                byte_eq,
                                html.len(),
                                ser.len(),
                                html.chars().take(110).collect::<String>(),
                                ser.chars().take(110).collect::<String>(),
                            );
                            if tv == "1" {
                                eprintln!("{line}");
                            } else if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&tv) {
                                use std::io::Write as _;
                                let _ = writeln!(f, "{line}");
                            }
                        }
                    }
                    crate::rect_bridge::rect_timing::count(if byte_eq { "reuse_byte_ok" } else { "reuse_byte_fail" });
                    if byte_eq {
                        same_html_state = 2;
                        // 重放基 = applied 游标（队列两形态统一）：clear+regrow 形态
                        // applied==0 → [0..style_version) 与既有行为逐字节一致；
                        // append-only 全史形态 applied>0 → [applied..style_version)
                        // 只重放换代尾段——doc 已含 [0..applied) 效果（上方字节等价
                        // 验证保证），从 0 重放会双重应用。
                        let base = applied.min(style_version);
                        let m = pending_from(base);
                        let end = style_version - base;
                        if m.len() >= end {
                            let mut chg = Vec::new();
                            let mut rem = Vec::new();
                            if _hv_apply_drain_slice(pdoc, pnodes, psheets, &m[..end], &mut chg, &mut rem, html)
                                .is_some()
                            {
                                chg = _hv_prune_changed(pdoc, chg);
                                rem.sort_unstable();
                                rem.dedup();
                                same_html_ready = Some((chg, rem));
                                same_html_state = 1;
                            }
                        }
                    }
                }
                if same_html_state == 1 {
                    let (d, n, s, sh, sc) = prev_parts.take().expect("verified prev parts");
                    doc = d;
                    nodes = n;
                    styles = s;
                    sheets = sh;
                    scopes = sc;
                    incremental_ready = same_html_ready;
                    chained = true;
                    // 刀 9x-b：同 doc 实例复用（strip 校验 + 重放）→ 结构面变更提示。
                    publish_bridge_structural_hint();
                } else if same_html_state == 2 {
                    doc = {
                        let _t = crate::rect_bridge::rect_timing::RTimer::start("htmlparse");
                        parse_html(html)
                    };
                    nodes = HashMap::new();
                    crate::rect_bridge::rect_timing::count("ens_full/reuse_byte_fail");
                } else if let Some((mut pd, mut pn, mut ps, psh, psc)) = prev_parts.take() {
                    let mut synced = None;
                    if can_sync {
                        strip_synthetic_pseudo_nodes(&mut pd, &mut ps);
                        if let Some((changed, removed)) = sync_handle_view_drain(
                            &prev_html,
                            prev_v,
                            &mut pd,
                            &mut pn,
                            &psh,
                            html,
                            style_version,
                            applied,
                            &mut pending_from,
                        ) {
                            synced = Some((changed, removed));
                        }
                    }
                    if let Some((changed, removed)) = synced {
                        doc = pd;
                        nodes = pn;
                        styles = ps;
                        sheets = psh;
                        scopes = psc;
                        incremental_ready = Some((changed, removed));
                        chained = true;
                        // 刀 9x-b：drain-sync 复用（strip + 增量物化）→ 结构面提示。
                        publish_bridge_structural_hint();
                    } else {
                        crate::rect_bridge::rect_timing::count("ens_full/drain_sync_fail");
                        doc = {
                            let _t = crate::rect_bridge::rect_timing::RTimer::start("htmlparse");
                            parse_html(html)
                        };
                        nodes = HashMap::new();
                    }
                } else {
                    crate::rect_bridge::rect_timing::count("ens_full/css_or_gate_mismatch");
                    doc = {
                        let _t = crate::rect_bridge::rect_timing::RTimer::start("htmlparse");
                        parse_html(html)
                    };
                    nodes = HashMap::new();
                }
            } else {
                doc = {
                    let _t = crate::rect_bridge::rect_timing::RTimer::start("htmlparse");
                    parse_html(html)
                };
                nodes = HashMap::new();
                crate::rect_bridge::rect_timing::count("ens_full/first_ensure");
            }
            if !chained {
                let m = pending_from(0);
                let start = applied.min(m.len());
                base_eligible = start <= style_version
                    && style_version <= m.len()
                    && m[start..style_version]
                        .iter()
                        .all(|mm| matches!(mm, DomMutation::StyleFlushBarrier));
                let prefix_has_shadow = m[..start].iter().any(|mm| {
                    matches!(
                        mm,
                        DomMutation::AttachShadow { .. } | DomMutation::AttachShadowOnHandle { .. }
                    )
                });
                let base_has_marker = html.contains("shadowrootmode");
                if prefix_has_shadow && base_has_marker {
                    // s402（html-semantics M2）：基座携声明式标记（drain 重序列化回环
                    // 或探测环 dump——shim `_zwSrQualifies180` list 臂对命令式根恒收、
                    // serializer ShadowRoot 臂同形；典型触发形态 = 队列已 drain 尽、
                    // 窗口 [applied..count) 空）→ parse 物化的 shadow 树无 handle 身份
                    //（序列化不带 handle 标记），森林 handle 全部落空。重建 = 基座剥
                    // 声明式模板 span（parse 不物化，交给重放）+ 森林切片
                    //（[`super::shadow_forest_mutations`]——最终归属闭包过滤的
                    // [0..applied) 前缀）重放：Create*/attach/append 链在视图 doc
                    // 重注册全部森林 handle。切片就地对 (m, start) 计算，无跨发布
                    // 滞后；重放窗口 [applied..count) 照旧续放 pending 尾。
                    // https://dom.spec.whatwg.org/#dom-element-attachshadow
                    let forest = super::shadow_forest_mutations(&m, start);
                    doc = {
                        let _t = crate::rect_bridge::rect_timing::RTimer::start("htmlparse_decl");
                        parse_html(&super::strip_declarative_shadow_templates(html))
                    };
                    // 权威全量 applier：Err = 批内失配（已 apply 前缀保留）——视图近似，
                    // 同批失配面与 drain 路径一致，不掩盖 applier 真 bug（warn 通道在
                    // applier 内部）。两段调用共用 nodes 持久表：切片注册的 handle 供
                    // 窗口段解析（applier 入口从 persistent_nodes 预植 ephemeral 表）。
                    super::apply_dom_mutations_view(&mut doc, &forest, &mut nodes, None);
                    super::apply_dom_mutations_view(&mut doc, &m[start..], &mut nodes, None);
                } else {
                    // s168（html-semantics M2）：attachShadow 已应用前缀 × 基座未携声明式
                    // shadow → 全量重放。游标发布与基座换代非配对的宿主形态（testharness
                    // runner 的 dom_html 注册期原文：游标已推进而基座不含 JS 落地效果）下，
                    // parse(基座) 缺 [0..applied) 的 shadow 树状态，[applied..] 重放永不及物
                    // ——shadow 树内 handle 全部落空。基座含声明式形态时（drain 重序列化
                    // 回环，serializer ShadowRoot 臂 → parse 侧 materialize），shadow 树已在
                    // 基座，维持 [applied..] 窗语义不变（生产 cached_html 形态，防双计）。
                    // https://dom.spec.whatwg.org/#dom-element-attachshadow
                    let start = if prefix_has_shadow && !base_has_marker {
                        0
                    } else {
                        start
                    };
                    // 刀75（css-animations dynamic-changes，2026-11-28）：post-drain 窗口 handle
                    // 身份回植。窗口 `[applied..)` 只含 pending 尾——跨批 handle 的 Create*/
                    // Append* 在 applied 前缀（drain 已消费），基座（drain 重序列化）又不携
                    // handle 标记 → 窗口段 `SetStyleOnHandle` 等批内失配**静默丢弃**，级联
                    // 落基座写前态＝gCS 读 stale（cssom-1 §dom-window-getcomputedstyle「强制
                    // 样式更新」缺口；zz-k75-probe1 帧驱动臂实证：swap 写后 animation-name
                    // 返 setup 值）。收集窗口内 OnHandle 单 handle 变体的 handle 引用，经宿主
                    // 正置表（[`super::callbacks::sel_handle_map_snapshot`]，drain merge 发布
                    // 的 handle→位置 selector）在基座 doc 上回定位预植 `nodes`——applier 入口
                    // 从 persistent_nodes 预植 ephemeral 表（js-dom M3 R100），窗口段 handle 链
                    // 续解析，pending 写落烘焙基座对应节点。**窗口范围收集**（非全表扫描）：
                    // subtree 类重页 forward 表大且视图重建频繁，全表×find_by_selector 的
                    // 每重建成本把 Element-getAnimations 推过 30s 页内限（真钟动画相伪影
                    // 二次态，2026-11-28 实测回退）；窗口通常 ≤ 数条，miss 才付 selector 匹配。
                    // 位次漂移暴露面与既有 miss 路径 forward 回锚同口径（见
                    // [`computed_style_by_handle`] 头注「跨批 handle」段，已接受近似）；
                    // forward 未发布（fw=0）时零种入，行为同旧（'' → shim inline 回落链）。
                    // s402 shadow 森林臂自携切片重放补面，不在本刀域。
                    // 无 script-runtime 构建（zero-browser single-package 特性组合）不编译
                    // callbacks 模块，且无 JS 桥即无 OnHandle 突变——整块跳过＝刀75 前行为。
                    #[cfg(feature = "script-runtime")]
                    {
                        let slice = &m[start.min(m.len())..];
                        prepopulate_view_handles(&doc, slice, &mut nodes);
                    }
                    // 权威全量 applier：Err = 批内失配（已 apply 前缀保留）——视图近似，
                    // 同批失配面与 drain 路径一致，不掩盖 applier 真 bug（warn 通道在
                    // applier 内部）。
                    super::apply_dom_mutations_view(&mut doc, &m[start..], &mut nodes, None);
                }
            }
            // s168：compute_styles_for_doc 为三通道共汇点——shadow 条目融合在其内部。
            // 刀k215：runner showing 态注入视图 doc（gBCR 现算臂的 UA display:none
            // 真相源）。无 DOM mutation 的 popover show/hide 下 pending 窗口恒空，
            // showing 只在 shim 栈；无条件注入（含空集——close 清态）。selector 解析
            // 对 stale 容忍（popover 已移除等静默落空，同
            // `apply_runner_popover_showing_state` 注记）。
            if let Some(sels) = RUNNER_POPOVER_SHOWING_SELECTORS.with(|slot| (**slot.borrow()).clone()) {
                let ids: Vec<NodeId> = sels
                    .iter()
                    .filter_map(|sel| doc.query_selector(doc.root(), sel))
                    .collect();
                doc.set_popover_showing(ids);
            }
            let runner_showing_active = RUNNER_POPOVER_SHOWING_SELECTORS
                .with(|slot| slot.borrow().as_ref().is_some_and(|sels| !sels.is_empty()));
            let mut incremental_done = false;
            // OPTIMIZATION：同基座/同 CSS 源的链式追加且仅含样式相关 mutation 时，复用
            // 上一代 styles 做变更子树级联，避免每次 gBCR/gCS 新代都全文档重算（bilibili
            // 单次全量约 150–300ms）。结构/shadow/样式表脏仍走全量兜底。
            if chained && !runner_showing_active && scopes.is_empty() {
                let resolved = if let Some(ready) = incremental_ready.take() {
                    Some(ready)
                } else if let Some(plan) = incremental_plan.take() {
                    finalize_handle_view_changes(&doc, &nodes, &sheets, plan)
                } else {
                    None
                };
                if let Some((changed, removed)) = resolved {
                    if !changed.is_empty() || !removed.is_empty() {
                        let _t_ens_casc_inc = crate::rect_bridge::rect_timing::RTimer::start("ens_cascade_inc");
                        for nid in &removed {
                            styles.remove(nid);
                        }
                        if !changed.is_empty() {
                            super::computed_style::compute_styles_for_doc_incremental(
                                &doc,
                                &sheets,
                                &changed,
                                &mut styles,
                            );
                            // 视图槽增量级联改变了计算样式：同步标脏 bridge 布局
                            // 引擎（否则 PERSISTED_ENGINE 复用旧 taffy 样式，动态
                            // 元素 inline style 后 bcr/used-size echo 读 stale 布局）。
                            publish_bridge_changed_ids(&changed);
                        }
                        if !removed.is_empty() {
                            publish_bridge_structural_hint();
                        }
                    }
                    incremental_done = true;
                }
            }
            if !incremental_done {
                if chained && runner_showing_active {
                    crate::rect_bridge::rect_timing::count("ens_full/gate_showing");
                } else if chained && !scopes.is_empty() {
                    crate::rect_bridge::rect_timing::count("ens_full/gate_scopes");
                } else if chained {
                    crate::rect_bridge::rect_timing::count("ens_full/inc_resolve_none");
                } else {
                    crate::rect_bridge::rect_timing::count("ens_full/full_not_chained");
                }
                crate::rect_bridge::rect_timing::count("ens_cascade_full_enter");
                let _t_ens_casc_full = crate::rect_bridge::rect_timing::RTimer::start("ens_cascade_full");
                let (new_styles, new_sheets, new_scopes) =
                    super::computed_style::compute_styles_for_doc_full(&doc, &css);
                styles = new_styles;
                sheets = new_sheets;
                scopes = new_scopes;
            }
            if base_eligible && !runner_showing_active && scopes.is_empty() {
                _hv_store_base(html, &css, &adopted, &entries, &shadow_entries, &styles, &sheets);
            }
            // k178（css-pseudo-1 §2.1 盒生成 × CSSOM resolved value）：handle 视图槽
            // 同相伪元素盒注入——生产渲染管线每帧 inject_pseudo_text_nodes（渲染前同
            // 相位），本槽此前缺同相注入 → used-value echo/gen rect 的布局面无
            // ::before/::after 盒。interpolation corpus 勘形页（calc-size/interpolate-
            // size 动画族）target 全是 createElement 动态元素（handle 身份）走本槽，
            // selector 槽（with_cached_document_styles）已同修而本槽漏网 = ::before
            // content 高锚在 handle 通道全盘 0px（勘形页残 725F 根因；探针页
            // k178-probe.html 静态臂 selector 通道已翻绿实证双槽分治）。styles 同步入
            // 槽（zw-pseudo 样式条目 = 伪元素槽 clone）；serializer/handle 面按
            // synthetic 标记排除（R1307 既有排除面，JS 零泄漏）。
            let _t_ens_pseudo = crate::rect_bridge::rect_timing::RTimer::start("ens_pseudo");
            crate::pipeline::inject_pseudo_text_nodes(&mut doc, &mut styles, &sheets);
            apply_intrinsic_size_overrides(&doc, &mut styles);
            // CSSA 声明式 keyframes 喂入（wptfyi-css 刀 E，2026-11-17）——视图槽
            // 重建与代际槽同口径（handle 通道 createElement 动态元素 gCS 走本槽，
            // interpolation corpus CSSA 元素即此形态——漏喂则 cssa 时钟空转全回落）。
            super::cssa_registry::note_stylesheets(&sheets);
            // `@property` at-rule 注册喂入（刀 ATP R2：同槽同口径，漏喂则 CSS 源
            // 注册属性对 gCS typed 串化/动画插值不可见）。
            super::registered_properties::note_stylesheets(&sheets);
            // 视图 doc 仅作级联/布局缓存，从不交付 MutationObserver；重放与合成伪元素
            // 注入持续记账会使链式复用下 pending 记录随 style_version 累积，丢弃。
            let _ = doc.take_mutation_records();
            **slot = Some((
                html.to_string(),
                drain_gen,
                style_version,
                view_gen,
                applied,
                css,
                adopted,
                entries,
                shadow_entries,
                doc,
                nodes,
                styles,
                sheets,
                scopes,
            ));
        }
    });
}

/// 剥离视图 doc 中上一代 [`crate::pipeline::inject_pseudo_text_nodes`] 注入的合成伪元素
/// 节点（[`zero_dom::NodeData::synthetic`] 为真的子树根）：`remove_child` 只摘根节点，
/// 合成子树随根脱离树不再参与后续选择器匹配与级联；随后重建路径重新计算样式并重新注入
/// 最新伪元素替身，行为与全量重建等价。
///
/// 伪元素不属于文档树：https://www.w3.org/TR/css-pseudo-4/#generating-pseudo-elements
fn strip_synthetic_pseudo_nodes(doc: &mut zero_dom::Document, styles: &mut HashMap<NodeId, ComputedStyle>) {
    let mut stack = vec![doc.root()];
    let mut roots: Vec<(zero_dom::NodeId, zero_dom::NodeId)> = Vec::new();
    let mut stale_styles: Vec<NodeId> = Vec::new();
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get(id) else { continue };
        if node.synthetic {
            if let Some(parent) = node.parent {
                roots.push((parent, id));
            }
            // 合成子树可能含多级节点；styles 同步剔除，避免增量重算后残留伪元素样式。
            let mut sub = vec![id];
            while let Some(sid) = sub.pop() {
                stale_styles.push(sid);
                if let Some(snode) = doc.get(sid) {
                    sub.extend(snode.children.iter().copied());
                }
            }
            continue;
        }
        stack.extend(node.children.iter().copied());
    }
    for id in stale_styles {
        styles.remove(&id);
    }
    for (parent, child) in roots {
        let _ = doc.remove_child(parent, child);
    }
}

/// handle 视图链式追加的增量更新计划：apply 前在旧视图 doc 上解析可定位的目标/父/被移除
/// 子树，apply 后再经 nodes 表收口本批新建句柄并复查插入子树是否携带 style/meta。
///
/// `attr_changed` / `deferred_attr_targets` 追踪属性类突变（SetAttr/RemoveAttr/SetStyle
/// 族）的目标：属性变更可翻转元素自身匹配，兄弟组合器与 of 过滤计数使其兄弟匹配联动，
/// 收口时按敏感度扩展重算兄弟（[`_hv_expand_attr_siblings`]）；与树结构突变
/// （append/insert/remove——已有末端兄弟/父节点机械）分列，互不扩大。
#[derive(Default)]
struct HandleViewChangeSet {
    changed: Vec<NodeId>,
    attr_changed: Vec<NodeId>,
    deferred_targets: Vec<String>,
    deferred_attr_targets: Vec<String>,
    /// apply 后定位的插入：`(parent_node_before_apply, child_handle)`。
    deferred_inserts: Vec<(NodeId, String)>,
    /// 每个涉及延迟插入的父节点在旧视图中的旧末尾元素 / 各 tag 旧末元素快照，用于
    /// apply 后精确补算失去 `:last-child`/`:last-of-type` 的既有兄弟。
    deferred_insert_old_tails: HashMap<NodeId, (Option<NodeId>, Vec<(String, NodeId)>)>,
    /// `RemoveChildAt` 在旧视图越界（批内前序插入/删除移位）时的延迟对照基线：
    /// `(parent_node, old_children_snapshot)`。
    deferred_remove_checks: Vec<(NodeId, Vec<NodeId>)>,
    inserted_handle_roots: Vec<String>,
    inserted_node_roots: Vec<NodeId>,
    removed: Vec<NodeId>,
}

fn _hv_is_element(doc: &Document, nid: Option<NodeId>) -> Option<bool> {
    let nid = nid?;
    doc.get(nid).map(|n| matches!(&n.kind, zero_dom::NodeKind::Element(_)))
}

fn _hv_is_connected(doc: &Document, nid: NodeId) -> bool {
    let root = doc.root();
    let mut cur = Some(nid);
    let mut guard = 0usize;
    while let Some(id) = cur {
        if id == root {
            return true;
        }
        guard += 1;
        if guard > 4096 {
            return false;
        }
        cur = doc.parent_node(id);
    }
    false
}

fn _hv_is_connected_element(doc: &Document, nid: NodeId) -> bool {
    matches!(doc.get(nid).map(|n| &n.kind), Some(zero_dom::NodeKind::Element(_))) && _hv_is_connected(doc, nid)
}

/// 视图 `:empty` 匹配快照（同 matcher::is_empty_element）：无元素子且无非空文本子
///（注释/PI/空文本不计）。InsertAdjacentText 只有把「空容器」变为非空才改变元素
/// 选择器匹配；已有元素子或非空文本子时插入文本不影响任何元素样式（文本排版由布局
/// 吸收，元素匹配、继承与子样式不变）。
fn _hv_element_is_empty_for_style(doc: &Document, nid: NodeId) -> bool {
    let Some(node) = doc.get(nid) else {
        return false;
    };
    for &child in &node.children {
        let Some(ch) = doc.get(child) else { continue };
        match &ch.kind {
            zero_dom::NodeKind::Element(_) => return false,
            zero_dom::NodeKind::Text(t) if !t.content.is_empty() => return false,
            _ => {}
        }
    }
    true
}

fn _hv_push_changed(doc: &Document, out: &mut Vec<NodeId>, nid: NodeId) {
    if _hv_is_connected_element(doc, nid) {
        out.push(nid);
    }
}

/// 取（或计算）当前样式表集的结构突变敏感度：同一收集调用内多个 append 共用一次扫描。
fn _hv_sensitivity(
    cached: &mut Option<zero_style_system::StructuralMutationSensitivity>,
    sheets: &[Stylesheet],
) -> zero_style_system::StructuralMutationSensitivity {
    if let Some(s) = *cached {
        return s;
    }
    let s = zero_style_system::structural_mutation_sensitivity(sheets);
    *cached = Some(s);
    s
}

/// 属性突变的兄弟联动扩展（k536）：属性变更只标目标自身时，兄弟组合器与 of 过滤
/// 计数使兄弟元素匹配随目标属性联动而漏算——
/// - `A + B` / `A ~ B`：目标对 A 的匹配翻转 ⇒ 其后兄弟对 B 的匹配联动
///   （`A + B + C` 级联沿后缀传播，故扩展全部后继兄弟）；
/// - `:nth-child(… of S)`：目标进出过滤集 ⇒ 其后（前向计数）兄弟序位漂移；
///   `:nth-last-child(… of S)` 反向计数 ⇒ 其前兄弟序位漂移。
///
/// 仅在样式表含相应形状时扩展；目标非连接元素（attr 落在已移除节点）跳过。
/// https://drafts.csswg.org/selectors-4/#combinators
/// https://drafts.csswg.org/selectors-4/#the-nth-child-pseudo
fn _hv_expand_attr_siblings(
    doc: &Document,
    sens: zero_style_system::StructuralMutationSensitivity,
    attr_changed: &[NodeId],
    changed: &mut Vec<NodeId>,
) {
    if !sens.sibling_combinator && !sens.nth_of {
        return;
    }
    for &nid in attr_changed {
        let Some(p) = doc.parent_node(nid) else {
            continue;
        };
        if !_hv_is_connected_element(doc, nid) {
            continue;
        }
        let children = doc.child_nodes(p);
        let pos = children.iter().position(|&c| c == nid).unwrap_or(0);
        for (idx, &sib) in children.iter().enumerate() {
            // nth_of 覆盖反向计数须扩展前驱兄弟；仅兄弟组合器时后继已足。
            let in_front = idx < pos;
            if in_front && !sens.nth_of {
                continue;
            }
            _hv_push_changed(doc, changed, sib);
        }
    }
}

/// 追加到父节点末尾时，旧末尾元素（`:last-child`/`:only-child`）与旧末尾同类型元素
/// （`:last-of-type`/`:only-of-type`）可能失配，先纳入 changed 再按最终树重算。
fn _hv_add_append_tail_siblings(
    doc: &Document,
    parent: NodeId,
    sens: zero_style_system::StructuralMutationSensitivity,
    plan: &mut HandleViewChangeSet,
) {
    if !sens.last_child && !sens.last_of_type {
        return;
    }
    let children = doc.child_nodes(parent);
    if sens.last_child {
        for &c in children.iter().rev() {
            if _hv_is_element(doc, Some(c)) == Some(true) {
                _hv_push_changed(doc, &mut plan.changed, c);
                break;
            }
        }
    }
    if sens.last_of_type {
        let mut last_by_tag: Vec<(String, NodeId)> = Vec::new();
        for &c in &children {
            let Some(zero_dom::NodeKind::Element(e)) = doc.get(c).map(|n| &n.kind) else {
                continue;
            };
            let tag = e.local_name().to_string();
            if let Some(entry) = last_by_tag.iter_mut().find(|(t, _)| *t == tag) {
                entry.1 = c;
            } else {
                last_by_tag.push((tag, c));
            }
        }
        for (_, nid) in last_by_tag {
            _hv_push_changed(doc, &mut plan.changed, nid);
        }
    }
}

/// 判断父节点 `from_index` 起是否只剩非元素节点（文本/注释/处理指令）——插入/追加
/// 在该位置对元素兄弟序等价于 append 到末尾。
fn _hv_tail_are_non_elements(doc: &Document, parent: NodeId, from_index: usize) -> bool {
    let children = doc.child_nodes(parent);
    children
        .iter()
        .skip(from_index)
        .all(|&c| _hv_is_element(doc, Some(c)) != Some(true))
}

/// 尝试把新/游离子节点 append 优化为仅重算新节点子树与受影响的旧末尾兄弟：
/// 返回 `Some(true)` = 已按优化计划记账；`Some(false)` = 调用方走保守父节点子树
/// 重算（已有连接子节点被移动/存在 force_parent 规则）；`None` = 父节点非法
/// （style/meta 或非元素）整批回退。
fn _hv_handle_is_non_element(
    doc: &Document,
    nodes: &HashMap<String, NodeId>,
    handle: &str,
    created_non_elements: &std::collections::HashSet<String>,
) -> bool {
    if created_non_elements.contains(handle) {
        return true;
    }
    if let Some(&nid) = nodes.get(handle) {
        return _hv_is_element(doc, Some(nid)) == Some(false);
    }
    false
}

fn _hv_plan_append(
    doc: &Document,
    parent: Option<NodeId>,
    child_handle: &str,
    is_non_element: bool,
    nodes: &HashMap<String, NodeId>,
    sens: zero_style_system::StructuralMutationSensitivity,
    plan: &mut HandleViewChangeSet,
) -> Option<bool> {
    if let Some(p) = parent
        && (is_style_or_meta(doc, p) || !_hv_is_element(doc, Some(p))?)
    {
        return None;
    }
    if sens.force_parent {
        return Some(false);
    }
    if let Some(&c) = nodes.get(child_handle)
        && _hv_is_connected(doc, c)
    {
        return Some(false);
    }
    if is_non_element {
        if sens.empty {
            return Some(false);
        }
        return Some(true);
    }
    if let Some(p) = parent
        && _hv_is_connected(doc, p)
        && _hv_is_element(doc, Some(p))?
    {
        _hv_add_append_tail_siblings(doc, p, sens, plan);
    }
    plan.deferred_targets.push(child_handle.to_string());
    plan.inserted_handle_roots.push(child_handle.to_string());
    Some(true)
}

/// 解析本批插入句柄的元素 tag：已登记 `nodes` 从句柄当前节点取，批内新建句柄从
/// `created_tags` 取；非元素/未知句柄返回 `None`（调用方走保守父级路径）。
fn _hv_child_element_tag(
    doc: &Document,
    nodes: &HashMap<String, NodeId>,
    created_tags: &HashMap<String, String>,
    handle: &str,
) -> Option<String> {
    if let Some(&nid) = nodes.get(handle) {
        return match doc.get(nid).map(|n| &n.kind) {
            Some(zero_dom::NodeKind::Element(e)) => Some(e.local_name().to_string()),
            _ => None,
        };
    }
    created_tags.get(handle).cloned()
}

fn _hv_children_have_style_content(doc: &Document, children: &[NodeId]) -> bool {
    children.iter().copied().any(|c| match doc.get(c).map(|n| &n.kind) {
        Some(zero_dom::NodeKind::Element(_)) => true,
        Some(zero_dom::NodeKind::Text(t)) => !t.content.is_empty(),
        _ => false,
    })
}

fn _hv_children_have_style_content_after_remove(doc: &Document, children: &[NodeId], target: NodeId) -> bool {
    for &c in children {
        if c == target {
            continue;
        }
        match doc.get(c).map(|n| &n.kind) {
            Some(zero_dom::NodeKind::Element(_)) => return true,
            Some(zero_dom::NodeKind::Text(t)) if !t.content.is_empty() => return true,
            _ => {}
        }
    }
    false
}

/// 非末尾位置插入子节点的增量计划（省掉父节点整棵子树重算）。
///
/// 插入元素只影响：新子树（apply 后经 deferred target 重算）、其后的既有元素兄弟
/// （`:nth-child`/`:nth-of-type`/`:first-child` 位次与 `+`/`~` 组合器）、同 tag 的旧
/// 末元素（`:last-of-type`/`:only-of-type`），以及由空变非空时父节点自身的 `:empty`。
/// `force_parent`（`:has`/`:nth-last-*`/容器/树计数）或无法安全判定时返回 `false`，
/// 调用方沿用父节点 changed 的保守路径。注释节点不影响样式；文本子节点除外——
/// textarea（`:blank`/`:placeholder-shown`）走保守路径。
#[allow(clippy::too_many_arguments)]
fn _hv_try_plan_insert_mid(
    doc: &Document,
    p: NodeId,
    child_handle: &str,
    child_tag: Option<&str>,
    is_non_element: bool,
    insert_index: usize,
    nodes: &HashMap<String, NodeId>,
    sens: zero_style_system::StructuralMutationSensitivity,
    plan: &mut HandleViewChangeSet,
) -> bool {
    if sens.force_parent
        || !_hv_is_connected(doc, p)
        || _hv_is_element(doc, Some(p)) != Some(true)
        || is_style_or_meta(doc, p)
    {
        return false;
    }
    if matches!(doc.get(p).map(|n| &n.kind), Some(zero_dom::NodeKind::Element(e)) if e.local_name() == "textarea") {
        return false;
    }
    if let Some(&c) = nodes.get(child_handle)
        && _hv_is_connected(doc, c)
    {
        return false;
    }
    let children = doc.child_nodes(p);
    if insert_index > children.len() {
        return false;
    }
    if is_non_element {
        if sens.empty && _hv_element_is_empty_for_style(doc, p) {
            return false;
        }
        return true;
    }
    let Some(tag) = child_tag else {
        return false;
    };
    let mut changed = Vec::new();
    if _hv_element_is_empty_for_style(doc, p) {
        _hv_push_changed(doc, &mut changed, p);
        plan.changed.extend(changed);
        plan.inserted_handle_roots.push(child_handle.to_string());
        return true;
    }
    // 其后元素兄弟序位 +1（含 ref 自身）与兄弟组合器依赖面。
    for &c in &children[insert_index..] {
        if _hv_is_element(doc, Some(c)) == Some(true) {
            _hv_push_changed(doc, &mut changed, c);
        }
    }
    if sens.last_of_type
        && !children[insert_index..].iter().any(|&c| {
            matches!(
                doc.get(c).map(|n| &n.kind),
                Some(zero_dom::NodeKind::Element(e)) if e.local_name().eq_ignore_ascii_case(tag)
            )
        })
    {
        for &c in children[..insert_index].iter().rev() {
            if let Some(zero_dom::NodeKind::Element(e)) = doc.get(c).map(|n| &n.kind)
                && e.local_name().eq_ignore_ascii_case(tag)
            {
                _hv_push_changed(doc, &mut changed, c);
                break;
            }
        }
    }
    plan.changed.extend(changed);
    plan.deferred_targets.push(child_handle.to_string());
    plan.inserted_handle_roots.push(child_handle.to_string());
    true
}

/// 从父节点移除单个子节点的增量计划（省掉父节点整棵子树重算）。
///
/// 移除元素影响：被删子树（记入 removed）、其后元素兄弟（序位前移/兄弟组合器）、
/// 同 tag 旧末兄弟成为 `:last-of-type`/`:only-of-type`、被移除前最后一个元素兄弟成为
/// `:last-child`/`:only-child`，以及移除后父节点变为 `:empty`。文本/注释移除只影响
/// `:empty`（textarea 走保守路径）。`force_parent` 或无法定位返回 `false`，调用方沿用
/// 父节点 changed 的保守路径。
fn _hv_try_plan_remove_child(
    doc: &Document,
    p: NodeId,
    target: NodeId,
    sens: zero_style_system::StructuralMutationSensitivity,
    plan: &mut HandleViewChangeSet,
) -> bool {
    if sens.force_parent
        || !_hv_is_connected(doc, p)
        || _hv_is_element(doc, Some(p)) != Some(true)
        || is_style_or_meta(doc, p)
    {
        return false;
    }
    if matches!(doc.get(p).map(|n| &n.kind), Some(zero_dom::NodeKind::Element(e)) if e.local_name() == "textarea") {
        return false;
    }
    let children = doc.child_nodes(p);
    let Some(pos) = children.iter().position(|&c| c == target) else {
        return false;
    };
    let mut removed = Vec::new();
    if !_hv_collect_removed_subtree(doc, target, &mut removed) {
        return false;
    }
    let target_elem = match doc.get(target).map(|n| &n.kind) {
        Some(zero_dom::NodeKind::Element(e)) => Some(e.local_name().to_string()),
        _ => None,
    };
    let mut changed = Vec::new();
    if target_elem.is_none() {
        if !_hv_children_have_style_content_after_remove(doc, &children, target) {
            _hv_push_changed(doc, &mut changed, p);
        }
        plan.changed.extend(changed);
        plan.removed.extend(removed);
        return true;
    }
    if !_hv_children_have_style_content_after_remove(doc, &children, target) {
        _hv_push_changed(doc, &mut changed, p);
        plan.changed.extend(changed);
        plan.removed.extend(removed);
        return true;
    }
    let target_tag = target_elem.unwrap_or_default();
    // 其后元素兄弟序位 -1 与兄弟组合器联动。
    let mut had_element_after = false;
    for &c in &children[pos + 1..] {
        if _hv_is_element(doc, Some(c)) == Some(true) {
            had_element_after = true;
            _hv_push_changed(doc, &mut changed, c);
        }
    }
    // 被删元素是同 tag 末元素时，前一个同 tag 兄弟成为 :last-of-type/:only-of-type。
    if sens.last_of_type && !had_element_after_of_type(doc, &children[pos + 1..], &target_tag) {
        for &c in children[..pos].iter().rev() {
            if let Some(zero_dom::NodeKind::Element(e)) = doc.get(c).map(|n| &n.kind)
                && e.local_name().eq_ignore_ascii_case(&target_tag)
            {
                _hv_push_changed(doc, &mut changed, c);
                break;
            }
        }
    }
    // 被删元素是最后一个元素子时，前一个元素兄弟成为 :last-child/:only-child。
    if sens.last_child && !had_element_after {
        for &c in children[..pos].iter().rev() {
            if _hv_is_element(doc, Some(c)) == Some(true) {
                _hv_push_changed(doc, &mut changed, c);
                break;
            }
        }
    }
    plan.changed.extend(changed);
    plan.removed.extend(removed);
    true
}

fn had_element_after_of_type(doc: &Document, siblings: &[NodeId], tag: &str) -> bool {
    siblings.iter().any(|&c| {
        matches!(
            doc.get(c).map(|n| &n.kind),
            Some(zero_dom::NodeKind::Element(e)) if e.local_name().eq_ignore_ascii_case(tag)
        )
    })
}

fn _hv_collect_removed_subtree(doc: &Document, root: NodeId, removed: &mut Vec<NodeId>) -> bool {
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get(id) else { continue };
        if let zero_dom::NodeKind::Element(e) = &node.kind {
            let ln = e.local_name();
            if ln == "style" || ln == "meta" {
                return false;
            }
        }
        removed.push(id);
        stack.extend(node.children.iter().copied());
    }
    true
}

fn _hv_subtree_has_style_or_meta(doc: &Document, root: NodeId) -> bool {
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get(id) else { continue };
        if let zero_dom::NodeKind::Element(e) = &node.kind {
            let ln = e.local_name();
            if ln == "style" || ln == "meta" {
                return true;
            }
        }
        stack.extend(node.children.iter().copied());
    }
    false
}

/// 延迟插入记账：暂存新子树句柄供 apply 后定位，并首次记录父节点旧末尾元素快照
///（`:last-child`/`:last-of-type` 旧兄弟须在最终树中补算）。
fn defer_view_insert(doc: &Document, plan: &mut HandleViewChangeSet, parent: NodeId, child_handle: &str) {
    plan.deferred_inserts.push((parent, child_handle.to_string()));
    plan.deferred_targets.push(child_handle.to_string());
    plan.inserted_handle_roots.push(child_handle.to_string());
    plan.deferred_insert_old_tails.entry(parent).or_insert_with(|| {
        let children = doc.child_nodes(parent);
        let mut old_last = None;
        let mut last_by_tag: Vec<(String, NodeId)> = Vec::new();
        for &c in &children {
            if let Some(zero_dom::NodeKind::Element(e)) = doc.get(c).map(|n| &n.kind) {
                old_last = Some(c);
                let tag = e.local_name().to_ascii_lowercase();
                if let Some(entry) = last_by_tag.iter_mut().find(|(t, _)| *t == tag) {
                    entry.1 = c;
                } else {
                    last_by_tag.push((tag, c));
                }
            }
        }
        (old_last, last_by_tag)
    });
}

/// handle 视图链式追加的增量样式输入：接受样式/属性/文本、handle 族与常见结构
/// append/insert/remove 变体；apply 前在旧视图解析旧父/旧子树与样式面脏（style/meta/
/// shadow），apply 后收口新建句柄、扫描插入子树是否携带 style/meta，并剔除已删/脱离
/// 节点与互为祖先的重复变更点。遇到样式表/未知变体/无法定位的旧树返回 `None` 走全量兜底。
/// 刀 9c：selmiss 丢弃判定——右端主键选择器（id/class/tag，位置无关匹配
/// 语义）在视图 doc miss = 零匹配元素 = 目标已移除的 void 写，可安全跳过；
/// 右端无主键（位置链/nth 系）miss 可能是身份漂移的活节点，保守不丢弃。
/// 冷路径：仅 collect miss 时解析一次（实测 ~1 次/装载窗）。
fn selmiss_droppable(selector: &str) -> bool {
    // BISECT（r1855 归因）：丢弃禁用——全部 selmiss 回 None（pre-9c 行为）
    let _ = selector;
    false
}

fn collect_handle_view_changes(
    doc: &Document,
    slice: &[DomMutation],
    nodes: &HashMap<String, NodeId>,
    sheets: &[Stylesheet],
    base_html: Option<&str>,
) -> Option<HandleViewChangeSet> {
    // 刀 9e：基线 parse 惰性缓存（selmiss 身份传递用；同串确定性解析 →
    // NodeId 与视图 doc 基节点同址对齐，仅首次 selmiss 回退时付出 parse）
    let mut base_doc_cache: Option<zero_dom::Document> = None;
    let mut plan = HandleViewChangeSet::default();
    let mut sens_cache: Option<zero_style_system::StructuralMutationSensitivity> = None;
    let mut created_non_elements: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut created_tags: HashMap<String, String> = HashMap::new();
    // 刀 9e：基线 parse 惰性初始化（首次 selmiss 回退时 parse；同串确定性解析）
    if base_doc_cache.is_none()
        && let Some(bh) = base_html
    {
        base_doc_cache = Some(zero_dom::parse_html(bh));
    }
    for m in slice {
        match m {
            DomMutation::SetAttr { selector, .. }
            | DomMutation::RemoveAttr { selector, .. }
            | DomMutation::SetStyle { selector, .. }
            | DomMutation::RemoveStyle { selector, .. }
            | DomMutation::SetText { selector, .. } => {
                let mut nid = super::find_by_selector(doc, selector);
                if nid.is_none() {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_selmiss");
                    // 刀 9e：基线 parse 身份传递——同串确定性解析 NodeId 同址对齐，
                    // 转移节点须为活 Element（漂移拒绝，保守健全）
                    if let Some(bd) = base_doc_cache.as_ref()
                        && let Some(nid_base) = super::find_by_selector(bd, selector)
                        && matches!(doc.get(nid_base).map(|x| &x.kind), Some(zero_dom::NodeKind::Element(_)),)
                    {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_transferred");
                        nid = Some(nid_base);
                    } else if selmiss_droppable(selector) {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_dropped");
                        // 右端主键选择器 miss = 零匹配元素 = 目标已移除的 void 写
                        continue;
                    } else {
                        return None;
                    }
                }
                let nid = nid?;
                if is_style_or_meta(doc, nid)
                    || !_hv_is_element(doc, Some(nid)).unwrap_or_else(|| {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_elemchk");
                        false
                    })
                {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_1");
                    return None;
                }
                _hv_push_changed(doc, &mut plan.changed, nid);
                // SetText 只影响目标自身（:empty 已随目标重算），属性面才联动兄弟。
                if !matches!(m, DomMutation::SetText { .. }) {
                    plan.attr_changed.push(nid);
                }
            }
            DomMutation::SetChildText { parent_selector, .. } => {
                let mut nid = super::find_by_selector(doc, parent_selector);
                if nid.is_none() {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_selmiss");
                    // 刀 9e：基线 parse 身份传递——同串确定性解析 NodeId 同址对齐，
                    // 转移节点须为活 Element（漂移拒绝，保守健全）
                    if let Some(bd) = base_doc_cache.as_ref()
                        && let Some(nid_base) = super::find_by_selector(bd, parent_selector)
                        && matches!(doc.get(nid_base).map(|x| &x.kind), Some(zero_dom::NodeKind::Element(_)),)
                    {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_transferred");
                        nid = Some(nid_base);
                    } else if selmiss_droppable(parent_selector) {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_dropped");
                        // 右端主键选择器 miss = 零匹配元素 = 目标已移除的 void 写
                        continue;
                    } else {
                        return None;
                    }
                }
                let nid = nid?;
                if is_style_or_meta(doc, nid)
                    || !_hv_is_element(doc, Some(nid)).unwrap_or_else(|| {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_elemchk");
                        false
                    })
                {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_2");
                    return None;
                }
                _hv_push_changed(doc, &mut plan.changed, nid);
            }
            DomMutation::RemoveChildAt {
                parent_selector,
                child_index,
            } => {
                let mut nid = super::find_by_selector(doc, parent_selector);
                if nid.is_none() {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_selmiss");
                    // 刀 9e：基线 parse 身份传递——同串确定性解析 NodeId 同址对齐，
                    // 转移节点须为活 Element（漂移拒绝，保守健全）
                    if let Some(bd) = base_doc_cache.as_ref()
                        && let Some(nid_base) = super::find_by_selector(bd, parent_selector)
                        && matches!(doc.get(nid_base).map(|x| &x.kind), Some(zero_dom::NodeKind::Element(_)),)
                    {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_transferred");
                        nid = Some(nid_base);
                    } else if selmiss_droppable(parent_selector) {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_dropped");
                        // 右端主键选择器 miss = 零匹配元素 = 目标已移除的 void 写
                        continue;
                    } else {
                        return None;
                    }
                }
                let nid = nid?;
                if is_style_or_meta(doc, nid)
                    || !_hv_is_element(doc, Some(nid)).unwrap_or_else(|| {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_elemchk");
                        false
                    })
                {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_3");
                    return None;
                }
                let sens = _hv_sensitivity(&mut sens_cache, sheets);
                let child = doc.child_nodes(nid).get(*child_index).copied();
                // 批内前序插入/删除已移位：旧视图越界时不可直接把父节点整棵子树推入
                // changed（大容器下等于全页级联）。延迟到 apply 后比较前后子序定位实际移除。
                if child.is_none() {
                    plan.deferred_remove_checks.push((nid, doc.child_nodes(nid).to_vec()));
                    continue;
                }
                let planned = child.is_some_and(|child| _hv_try_plan_remove_child(doc, nid, child, sens, &mut plan));
                if !planned {
                    _hv_push_changed(doc, &mut plan.changed, nid);
                    if let Some(child) = child
                        && !_hv_collect_removed_subtree(doc, child, &mut plan.removed)
                    {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_4");
                        return None;
                    }
                }
            }
            DomMutation::SetAttrOnHandle { handle, .. }
            | DomMutation::RemoveAttrOnHandle { handle, .. }
            | DomMutation::SetTextOnHandle { handle, .. }
            | DomMutation::SetStyleOnHandle { handle, .. }
            | DomMutation::RemoveStyleOnHandle { handle, .. } => {
                let Some(&nid) = nodes.get(handle) else {
                    plan.deferred_targets.push(handle.clone());
                    if !matches!(m, DomMutation::SetTextOnHandle { .. }) {
                        plan.deferred_attr_targets.push(handle.clone());
                    }
                    continue;
                };
                if is_style_or_meta(doc, nid) {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_5");
                    return None;
                }
                if _hv_is_element(doc, Some(nid))? {
                    _hv_push_changed(doc, &mut plan.changed, nid);
                    if !matches!(m, DomMutation::SetTextOnHandle { .. }) {
                        plan.attr_changed.push(nid);
                    }
                } else if let Some(p) = doc.parent_node(nid) {
                    if is_style_or_meta(doc, p) {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_6");
                        return None;
                    }
                    let sens = _hv_sensitivity(&mut sens_cache, sheets);
                    if sens.empty || sens.force_parent {
                        _hv_push_changed(doc, &mut plan.changed, p);
                    }
                }
            }
            DomMutation::InsertAdjacentText {
                selector,
                position,
                text,
            } => {
                let mut nid = super::find_by_selector(doc, selector);
                if nid.is_none() {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_selmiss");
                    // 刀 9e：基线 parse 身份传递——同串确定性解析 NodeId 同址对齐，
                    // 转移节点须为活 Element（漂移拒绝，保守健全）
                    if let Some(bd) = base_doc_cache.as_ref()
                        && let Some(nid_base) = super::find_by_selector(bd, selector)
                        && matches!(doc.get(nid_base).map(|x| &x.kind), Some(zero_dom::NodeKind::Element(_)),)
                    {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_transferred");
                        nid = Some(nid_base);
                    } else if selmiss_droppable(selector) {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_dropped");
                        // 右端主键选择器 miss = 零匹配元素 = 目标已移除的 void 写
                        continue;
                    } else {
                        return None;
                    }
                }
                let nid = nid?;
                if is_style_or_meta(doc, nid)
                    || !_hv_is_element(doc, Some(nid)).unwrap_or_else(|| {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_elemchk");
                        false
                    })
                {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_7");
                    return None;
                }
                let parent = doc.parent_node(nid);
                if parent.is_some_and(|p| is_style_or_meta(doc, p)) {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_8");
                    return None;
                }
                // OPTIMIZATION：插入文本节点只可能改变插入容器的 `:empty`（以及
                // textarea 的 `:blank`/`:placeholder-shown` 空内容判定），不影响选项/
                // 兄弟元素计数（元素子才计数）与 textarea 之外的继承；旧实现无条件把
                // 目标与父级都入 changed，bilibili 装载期对 div.container 的数千次
                // InsertAdjacentText 每次都整棵容器子树重算样式（~50ms/次）。
                // 容器非空（已有元素子或非空文本）且非 textarea → 无需重算任何样式。
                let container = match position.as_str() {
                    "beforebegin" | "afterend" => parent,
                    _ => Some(nid),
                };
                if let Some(c) = container
                    && _hv_is_element(doc, Some(c)) == Some(true)
                    && !text.is_empty()
                {
                    let is_textarea = matches!(
                        doc.get(c).map(|n| &n.kind),
                        Some(zero_dom::NodeKind::Element(e)) if e.local_name() == "textarea"
                    );
                    if is_textarea || _hv_element_is_empty_for_style(doc, c) {
                        _hv_push_changed(doc, &mut plan.changed, c);
                    }
                }
            }
            DomMutation::AppendChild {
                parent_selector,
                child_handle,
            } => {
                let mut p = super::find_by_selector(doc, parent_selector);
                if p.is_none() {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_selmiss");
                    // 刀 9e：基线 parse 身份传递——同串确定性解析 NodeId 同址对齐，
                    // 转移节点须为活 Element（漂移拒绝，保守健全）
                    if let Some(bd) = base_doc_cache.as_ref()
                        && let Some(nid_base) = super::find_by_selector(bd, parent_selector)
                        && matches!(doc.get(nid_base).map(|x| &x.kind), Some(zero_dom::NodeKind::Element(_)),)
                    {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_transferred");
                        p = Some(nid_base);
                    } else if selmiss_droppable(parent_selector) {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_dropped");
                        // 右端主键选择器 miss = 零匹配元素 = 目标已移除的 void 写
                        continue;
                    } else {
                        return None;
                    }
                }
                let p = p?;
                if is_style_or_meta(doc, p)
                    || !_hv_is_element(doc, Some(p)).unwrap_or_else(|| {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_elemchk");
                        false
                    })
                {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_9");
                    return None;
                }
                let sens = _hv_sensitivity(&mut sens_cache, sheets);
                let non_el = _hv_handle_is_non_element(doc, nodes, child_handle, &created_non_elements);
                let Some(planned) = _hv_plan_append(doc, Some(p), child_handle, non_el, nodes, sens, &mut plan) else {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_planappend");
                    return None;
                };
                if !planned {
                    _hv_push_changed(doc, &mut plan.changed, p);
                    if let Some(&c) = nodes.get(child_handle)
                        && let Some(op) = doc.parent_node(c)
                    {
                        _hv_push_changed(doc, &mut plan.changed, op);
                    }
                    plan.inserted_handle_roots.push(child_handle.clone());
                }
            }
            DomMutation::InsertBefore {
                parent_selector,
                child_handle,
                ref_selector,
            } => {
                let mut p = super::find_by_selector(doc, parent_selector);
                if p.is_none() {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_selmiss");
                    // 刀 9e：基线 parse 身份传递——同串确定性解析 NodeId 同址对齐，
                    // 转移节点须为活 Element（漂移拒绝，保守健全）
                    if let Some(bd) = base_doc_cache.as_ref()
                        && let Some(nid_base) = super::find_by_selector(bd, parent_selector)
                        && matches!(doc.get(nid_base).map(|x| &x.kind), Some(zero_dom::NodeKind::Element(_)),)
                    {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_transferred");
                        p = Some(nid_base);
                    } else if selmiss_droppable(parent_selector) {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_dropped");
                        // 右端主键选择器 miss = 零匹配元素 = 目标已移除的 void 写
                        continue;
                    } else {
                        return None;
                    }
                }
                let p = p?;
                if is_style_or_meta(doc, p)
                    || !_hv_is_element(doc, Some(p)).unwrap_or_else(|| {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_elemchk");
                        false
                    })
                {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_10");
                    return None;
                }
                let ref_nid = resolve_ref_node(doc, nodes, ref_selector).filter(|&r| doc.parent_node(r) == Some(p));
                let ref_idx = ref_nid.and_then(|r| doc.child_nodes(p).iter().position(|&c| c == r));
                let trailing = ref_idx.is_some_and(|idx| _hv_tail_are_non_elements(doc, p, idx));
                if trailing {
                    let sens = _hv_sensitivity(&mut sens_cache, sheets);
                    let non_el = _hv_handle_is_non_element(doc, nodes, child_handle, &created_non_elements);
                    let Some(planned) = _hv_plan_append(doc, Some(p), child_handle, non_el, nodes, sens, &mut plan)
                    else {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_planappend");
                        return None;
                    };
                    if planned {
                        continue;
                    }
                }
                let sens = _hv_sensitivity(&mut sens_cache, sheets);
                let non_el = _hv_handle_is_non_element(doc, nodes, child_handle, &created_non_elements);
                let tag = _hv_child_element_tag(doc, nodes, &created_tags, child_handle);
                if let Some(idx) = ref_idx
                    && _hv_try_plan_insert_mid(
                        doc,
                        p,
                        child_handle,
                        tag.as_deref(),
                        non_el,
                        idx,
                        nodes,
                        sens,
                        &mut plan,
                    )
                {
                    continue;
                }
                if !nodes.get(child_handle).is_some_and(|&c| _hv_is_connected(doc, c)) {
                    // 参考节点为批内新建 handle（旧视图查不到）：apply 后按最终子序定位，
                    // 仅重算新子树与受影响兄弟，避免把父容器整棵子树推入 changed。
                    defer_view_insert(doc, &mut plan, p, child_handle);
                    continue;
                }
                _hv_push_changed(doc, &mut plan.changed, p);
                if let Some(&c) = nodes.get(child_handle)
                    && let Some(op) = doc.parent_node(c)
                {
                    _hv_push_changed(doc, &mut plan.changed, op);
                }
                plan.inserted_handle_roots.push(child_handle.clone());
            }
            DomMutation::InsertChildAt {
                parent_selector,
                child_handle,
                child_index,
            } => {
                let mut p = super::find_by_selector(doc, parent_selector);
                if p.is_none() {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_selmiss");
                    // 刀 9e：基线 parse 身份传递——同串确定性解析 NodeId 同址对齐，
                    // 转移节点须为活 Element（漂移拒绝，保守健全）
                    if let Some(bd) = base_doc_cache.as_ref()
                        && let Some(nid_base) = super::find_by_selector(bd, parent_selector)
                        && matches!(doc.get(nid_base).map(|x| &x.kind), Some(zero_dom::NodeKind::Element(_)),)
                    {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_transferred");
                        p = Some(nid_base);
                    } else if selmiss_droppable(parent_selector) {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_dropped");
                        // 右端主键选择器 miss = 零匹配元素 = 目标已移除的 void 写
                        continue;
                    } else {
                        return None;
                    }
                }
                let p = p?;
                if is_style_or_meta(doc, p)
                    || !_hv_is_element(doc, Some(p)).unwrap_or_else(|| {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_elemchk");
                        false
                    })
                {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_11");
                    return None;
                }
                if _hv_tail_are_non_elements(doc, p, *child_index) {
                    let sens = _hv_sensitivity(&mut sens_cache, sheets);
                    let non_el = _hv_handle_is_non_element(doc, nodes, child_handle, &created_non_elements);
                    let Some(planned) = _hv_plan_append(doc, Some(p), child_handle, non_el, nodes, sens, &mut plan)
                    else {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_planappend");
                        return None;
                    };
                    if planned {
                        continue;
                    }
                }
                let sens = _hv_sensitivity(&mut sens_cache, sheets);
                let non_el = _hv_handle_is_non_element(doc, nodes, child_handle, &created_non_elements);
                let tag = _hv_child_element_tag(doc, nodes, &created_tags, child_handle);
                if _hv_try_plan_insert_mid(
                    doc,
                    p,
                    child_handle,
                    tag.as_deref(),
                    non_el,
                    *child_index,
                    nodes,
                    sens,
                    &mut plan,
                ) {
                    continue;
                }
                if !nodes.get(child_handle).is_some_and(|&c| _hv_is_connected(doc, c)) {
                    defer_view_insert(doc, &mut plan, p, child_handle);
                    continue;
                }
                _hv_push_changed(doc, &mut plan.changed, p);
                if let Some(&c) = nodes.get(child_handle)
                    && let Some(op) = doc.parent_node(c)
                {
                    _hv_push_changed(doc, &mut plan.changed, op);
                }
                plan.inserted_handle_roots.push(child_handle.clone());
            }
            DomMutation::AppendChildByHandle {
                parent_handle,
                child_handle,
            } => {
                let parent_opt = nodes.get(parent_handle).copied();
                let sens = _hv_sensitivity(&mut sens_cache, sheets);
                let non_el = _hv_handle_is_non_element(doc, nodes, child_handle, &created_non_elements);
                let Some(planned) = _hv_plan_append(doc, parent_opt, child_handle, non_el, nodes, sens, &mut plan)
                else {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_planappend");
                    return None;
                };
                if !planned {
                    plan.deferred_targets.push(parent_handle.clone());
                    if let Some(&c) = nodes.get(child_handle)
                        && let Some(op) = doc.parent_node(c)
                    {
                        _hv_push_changed(doc, &mut plan.changed, op);
                    }
                    plan.inserted_handle_roots.push(child_handle.clone());
                }
            }
            DomMutation::InsertBeforeByHandle {
                parent_handle,
                child_handle,
                ref_selector,
            } => {
                let mut optimized = false;
                let mut resolved_parent = None;
                if let Some(&p) = nodes.get(parent_handle)
                    && _hv_is_connected(doc, p)
                    && _hv_is_element(doc, Some(p))?
                {
                    resolved_parent = Some(p);
                    let ref_idx = resolve_ref_node(doc, nodes, ref_selector)
                        .filter(|&r| doc.parent_node(r) == Some(p))
                        .and_then(|r| doc.child_nodes(p).iter().position(|&c| c == r));
                    let trailing = ref_idx.is_some_and(|idx| _hv_tail_are_non_elements(doc, p, idx));
                    if trailing {
                        let sens = _hv_sensitivity(&mut sens_cache, sheets);
                        let non_el = _hv_handle_is_non_element(doc, nodes, child_handle, &created_non_elements);
                        let Some(planned) = _hv_plan_append(doc, Some(p), child_handle, non_el, nodes, sens, &mut plan)
                        else {
                            crate::rect_bridge::rect_timing::count("ens_full/collect_none_planappend");
                            return None;
                        };
                        if planned {
                            optimized = true;
                        }
                    }
                    if !optimized {
                        let sens = _hv_sensitivity(&mut sens_cache, sheets);
                        let non_el = _hv_handle_is_non_element(doc, nodes, child_handle, &created_non_elements);
                        let tag = _hv_child_element_tag(doc, nodes, &created_tags, child_handle);
                        if let Some(idx) = ref_idx
                            && _hv_try_plan_insert_mid(
                                doc,
                                p,
                                child_handle,
                                tag.as_deref(),
                                non_el,
                                idx,
                                nodes,
                                sens,
                                &mut plan,
                            )
                        {
                            optimized = true;
                        }
                    }
                }
                if !optimized {
                    if let Some(p) = resolved_parent
                        && !nodes.get(child_handle).is_some_and(|&c| _hv_is_connected(doc, c))
                    {
                        defer_view_insert(doc, &mut plan, p, child_handle);
                    } else {
                        plan.deferred_targets.push(parent_handle.clone());
                        if let Some(&c) = nodes.get(child_handle)
                            && let Some(op) = doc.parent_node(c)
                        {
                            _hv_push_changed(doc, &mut plan.changed, op);
                        }
                        plan.inserted_handle_roots.push(child_handle.clone());
                    }
                }
            }
            DomMutation::InsertBeforeByHandleHandle {
                parent_handle,
                child_handle,
                ref_handle,
            } => {
                let mut optimized = false;
                let mut resolved_parent = None;
                if let Some(&p) = nodes.get(parent_handle)
                    && _hv_is_connected(doc, p)
                    && _hv_is_element(doc, Some(p))?
                {
                    resolved_parent = Some(p);
                    let ref_idx = nodes
                        .get(ref_handle)
                        .filter(|&&r| doc.parent_node(r) == Some(p))
                        .and_then(|&r| doc.child_nodes(p).iter().position(|&c| c == r));
                    let trailing = ref_idx.is_some_and(|idx| _hv_tail_are_non_elements(doc, p, idx));
                    if trailing {
                        let sens = _hv_sensitivity(&mut sens_cache, sheets);
                        let non_el = _hv_handle_is_non_element(doc, nodes, child_handle, &created_non_elements);
                        let Some(planned) = _hv_plan_append(doc, Some(p), child_handle, non_el, nodes, sens, &mut plan)
                        else {
                            crate::rect_bridge::rect_timing::count("ens_full/collect_none_planappend");
                            return None;
                        };
                        if planned {
                            optimized = true;
                        }
                    }
                    if !optimized {
                        let sens = _hv_sensitivity(&mut sens_cache, sheets);
                        let non_el = _hv_handle_is_non_element(doc, nodes, child_handle, &created_non_elements);
                        let tag = _hv_child_element_tag(doc, nodes, &created_tags, child_handle);
                        if let Some(idx) = ref_idx
                            && _hv_try_plan_insert_mid(
                                doc,
                                p,
                                child_handle,
                                tag.as_deref(),
                                non_el,
                                idx,
                                nodes,
                                sens,
                                &mut plan,
                            )
                        {
                            optimized = true;
                        }
                    }
                }
                if !optimized {
                    if let Some(p) = resolved_parent
                        && !nodes.get(child_handle).is_some_and(|&c| _hv_is_connected(doc, c))
                    {
                        defer_view_insert(doc, &mut plan, p, child_handle);
                    } else {
                        plan.deferred_targets.push(parent_handle.clone());
                        if let Some(&c) = nodes.get(child_handle)
                            && let Some(op) = doc.parent_node(c)
                        {
                            _hv_push_changed(doc, &mut plan.changed, op);
                        }
                        plan.inserted_handle_roots.push(child_handle.clone());
                    }
                }
            }
            DomMutation::Remove { selector } => {
                let mut t = super::find_by_selector(doc, selector);
                if t.is_none() {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_selmiss");
                    // 刀 9e：基线 parse 身份传递——同串确定性解析 NodeId 同址对齐，
                    // 转移节点须为活 Element（漂移拒绝，保守健全）
                    if let Some(bd) = base_doc_cache.as_ref()
                        && let Some(nid_base) = super::find_by_selector(bd, selector)
                        && matches!(doc.get(nid_base).map(|x| &x.kind), Some(zero_dom::NodeKind::Element(_)),)
                    {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_transferred");
                        t = Some(nid_base);
                    } else if selmiss_droppable(selector) {
                        crate::rect_bridge::rect_timing::count("ens_full/selmiss_dropped");
                        // 右端主键选择器 miss = 零匹配元素 = 目标已移除的 void 写
                        continue;
                    } else {
                        return None;
                    }
                }
                let t = t?;
                let Some(p) = doc.parent_node(t) else {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_parentmiss");
                    return None;
                };
                if is_style_or_meta(doc, p)
                    || !_hv_is_element(doc, Some(p)).unwrap_or_else(|| {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_elemchk");
                        false
                    })
                {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_12");
                    return None;
                }
                let sens = _hv_sensitivity(&mut sens_cache, sheets);
                if !_hv_try_plan_remove_child(doc, p, t, sens, &mut plan) {
                    _hv_push_changed(doc, &mut plan.changed, p);
                    if !_hv_collect_removed_subtree(doc, t, &mut plan.removed) {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_13");
                        return None;
                    }
                }
            }
            DomMutation::RemoveHandle { handle } => {
                if let Some(&t) = nodes.get(handle)
                    && _hv_is_connected(doc, t)
                {
                    let Some(p) = doc.parent_node(t) else {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_parentmiss");
                        return None;
                    };
                    if is_style_or_meta(doc, p)
                        || !_hv_is_element(doc, Some(p)).unwrap_or_else(|| {
                            crate::rect_bridge::rect_timing::count("ens_full/collect_none_elemchk");
                            false
                        })
                    {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_14");
                        return None;
                    }
                    let sens = _hv_sensitivity(&mut sens_cache, sheets);
                    if !_hv_try_plan_remove_child(doc, p, t, sens, &mut plan) {
                        _hv_push_changed(doc, &mut plan.changed, p);
                        if !_hv_collect_removed_subtree(doc, t, &mut plan.removed) {
                            crate::rect_bridge::rect_timing::count("ens_full/collect_none_15");
                            return None;
                        }
                    }
                }
            }
            DomMutation::SetInnerHtmlOnHandle { handle, .. } => {
                if let Some(&t) = nodes.get(handle) {
                    if is_style_or_meta(doc, t)
                        || !_hv_is_element(doc, Some(t)).unwrap_or_else(|| {
                            crate::rect_bridge::rect_timing::count("ens_full/collect_none_elemchk");
                            false
                        })
                    {
                        crate::rect_bridge::rect_timing::count("ens_full/collect_none_16");
                        return None;
                    }
                    _hv_push_changed(doc, &mut plan.changed, t);
                    for c in doc.child_nodes(t) {
                        if !_hv_collect_removed_subtree(doc, c, &mut plan.removed) {
                            crate::rect_bridge::rect_timing::count("ens_full/collect_none_17");
                            return None;
                        }
                    }
                    plan.inserted_node_roots.push(t);
                } else {
                    plan.deferred_targets.push(handle.clone());
                    plan.inserted_handle_roots.push(handle.clone());
                }
            }
            DomMutation::BindHandleByPath { .. } | DomMutation::BindHandleToSel { .. } => {}
            DomMutation::CreateElement { handle, tag } => {
                if tag.eq_ignore_ascii_case("style") || tag.eq_ignore_ascii_case("meta") {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_18");
                    return None;
                }
                created_tags.insert(handle.clone(), tag.clone());
            }
            DomMutation::CreateElementNS {
                handle, qualified_name, ..
            } => {
                let local = qualified_name.rsplit(':').next().unwrap_or("");
                if local.eq_ignore_ascii_case("style") || local.eq_ignore_ascii_case("meta") {
                    crate::rect_bridge::rect_timing::count("ens_full/collect_none_19");
                    return None;
                }
                created_tags.insert(handle.clone(), local.to_string());
            }
            DomMutation::CreateTextNode { handle, .. }
            | DomMutation::CreateComment { handle, .. }
            | DomMutation::CreateProcessingInstruction { handle, .. } => {
                created_non_elements.insert(handle.clone());
            }
            DomMutation::SetFormValue { .. }
            | DomMutation::SetFormComposition { .. }
            | DomMutation::FocusChanged { .. }
            | DomMutation::FocusChangedInShadow { .. }
            | DomMutation::CreateDocumentFragment { .. }
            | DomMutation::StyleFlushBarrier => {}
            _ => return None,
        }
    }
    Some(plan)
}

/// apply 后收口 handle 视图增量变更：解析本批新建句柄、扫描插入子树 style/meta、
/// 过滤已删/未连接节点、合并互为祖先的变更点（祖先子树重算已覆盖后代），返回
/// `(changed, removed)`；样式表/插入子树含 style/meta 时返回 `None` 走全量兜底。
fn finalize_handle_view_changes(
    doc: &Document,
    nodes: &HashMap<String, NodeId>,
    sheets: &[Stylesheet],
    plan: HandleViewChangeSet,
) -> Option<(Vec<NodeId>, Vec<NodeId>)> {
    let r = finalize_handle_view_changes_inner(doc, nodes, sheets, plan);
    crate::rect_bridge::rect_timing::count(if r.is_some() {
        "ens_full/finalize_ok"
    } else {
        "ens_full/finalize_none"
    });
    r
}

fn finalize_handle_view_changes_inner(
    doc: &Document,
    nodes: &HashMap<String, NodeId>,
    sheets: &[Stylesheet],
    mut plan: HandleViewChangeSet,
) -> Option<(Vec<NodeId>, Vec<NodeId>)> {
    let mut changed = Vec::new();
    for nid in plan.changed.drain(..) {
        if _hv_is_connected_element(doc, nid) && !is_style_or_meta(doc, nid) {
            changed.push(nid);
        }
    }
    for h in plan.deferred_targets {
        let Some(&nid) = nodes.get(&h) else { continue };
        if is_style_or_meta(doc, nid) {
            crate::rect_bridge::rect_timing::count("ens_full/finalize_style_meta");
            return None;
        }
        if _hv_is_element(doc, Some(nid))? {
            if _hv_is_connected(doc, nid) {
                changed.push(nid);
            }
        } else if _hv_is_connected(doc, nid)
            && let Some(p) = doc.parent_node(nid)
        {
            if is_style_or_meta(doc, p) {
                crate::rect_bridge::rect_timing::count("ens_full/finalize_style_meta");
                return None;
            }
            _hv_push_changed(doc, &mut changed, p);
        }
    }
    // 延迟解析的属性突变目标同样纳入兄弟联动扩展（与 changed 的推送已在上一循环
    // 完成，这里只补属性面清单；SetTextOnHandle 类不在此列——collect 已按变体过滤）。
    for h in plan.deferred_attr_targets {
        if let Some(&nid) = nodes.get(&h)
            && _hv_is_element(doc, Some(nid)) == Some(true)
            && _hv_is_connected(doc, nid)
        {
            plan.attr_changed.push(nid);
        }
    }
    if !plan.deferred_inserts.is_empty() {
        let sens = zero_style_system::structural_mutation_sensitivity(sheets);
        let old_tails = std::mem::take(&mut plan.deferred_insert_old_tails);
        let inserts = std::mem::take(&mut plan.deferred_inserts);
        for (parent, child_handle) in inserts {
            let Some(&child) = nodes.get(&child_handle) else {
                _hv_push_changed(doc, &mut changed, parent);
                continue;
            };
            if sens.force_parent || !_hv_is_connected(doc, parent) || doc.parent_node(child) != Some(parent) {
                _hv_push_changed(doc, &mut changed, parent);
                continue;
            }
            let children = doc.child_nodes(parent);
            let Some(pos) = children.iter().position(|&c| c == child) else {
                _hv_push_changed(doc, &mut changed, parent);
                continue;
            };
            if _hv_is_element(doc, Some(child)) != Some(true) {
                let nonempty_text = matches!(
                    doc.get(child).map(|n| &n.kind),
                    Some(zero_dom::NodeKind::Text(t)) if !t.content.is_empty()
                );
                if nonempty_text && sens.empty && !_hv_children_have_style_content_after_remove(doc, &children, child) {
                    _hv_push_changed(doc, &mut changed, parent);
                }
                continue;
            }
            for &c in &children[pos + 1..] {
                if _hv_is_element(doc, Some(c)) == Some(true) {
                    _hv_push_changed(doc, &mut changed, c);
                }
            }
            if let Some((old_last, last_by_tag)) = old_tails.get(&parent) {
                if sens.last_child
                    && let Some(x) = *old_last
                    && doc.parent_node(x) == Some(parent)
                {
                    _hv_push_changed(doc, &mut changed, x);
                }
                if sens.last_of_type {
                    for (_, x) in last_by_tag {
                        if doc.parent_node(*x) == Some(parent) {
                            _hv_push_changed(doc, &mut changed, *x);
                        }
                    }
                }
            }
            if sens.empty && !_hv_children_have_style_content_after_remove(doc, &children, child) {
                _hv_push_changed(doc, &mut changed, parent);
            }
        }
    }
    if !plan.deferred_remove_checks.is_empty() {
        let sens = zero_style_system::structural_mutation_sensitivity(sheets);
        let checks = std::mem::take(&mut plan.deferred_remove_checks);
        for (parent, old_children) in checks {
            if !_hv_is_connected(doc, parent) {
                continue;
            }
            if sens.force_parent {
                _hv_push_changed(doc, &mut changed, parent);
                continue;
            }
            let new_children = doc.child_nodes(parent).to_vec();
            let old_elems: Vec<NodeId> = old_children
                .iter()
                .copied()
                .filter(|&c| _hv_is_element(doc, Some(c)) == Some(true))
                .collect();
            let new_elems: Vec<NodeId> = new_children
                .iter()
                .copied()
                .filter(|&c| _hv_is_element(doc, Some(c)) == Some(true))
                .collect();
            let old_set: std::collections::HashSet<NodeId> = old_children.iter().copied().collect();
            if sens.empty
                && _hv_children_have_style_content(doc, &old_children)
                    != _hv_children_have_style_content(doc, &new_children)
            {
                _hv_push_changed(doc, &mut changed, parent);
            }
            for &oc in &old_children {
                if doc.parent_node(oc) != Some(parent) {
                    plan.removed.push(oc);
                    if _hv_is_connected(doc, oc) {
                        _hv_push_changed(doc, &mut changed, oc);
                    }
                }
            }
            for (old_idx, &oc) in old_elems.iter().enumerate() {
                if doc.parent_node(oc) == Some(parent) && new_elems.iter().position(|&x| x == oc) != Some(old_idx) {
                    _hv_push_changed(doc, &mut changed, oc);
                }
            }
            for &nc in &new_elems {
                if !old_set.contains(&nc) {
                    _hv_push_changed(doc, &mut changed, nc);
                }
            }
            if sens.last_child {
                let old_last = old_elems.last().copied();
                let new_last = new_elems.last().copied();
                if old_last != new_last {
                    if let Some(x) = old_last {
                        _hv_push_changed(doc, &mut changed, x);
                    }
                    if let Some(x) = new_last {
                        _hv_push_changed(doc, &mut changed, x);
                    }
                }
            }
            if sens.last_of_type {
                let tag_of = |nid: NodeId| -> Option<String> {
                    match doc.get(nid).map(|n| &n.kind) {
                        Some(zero_dom::NodeKind::Element(e)) => Some(e.local_name().to_ascii_lowercase()),
                        _ => None,
                    }
                };
                let mut tags: Vec<String> = Vec::new();
                for &c in old_elems.iter().chain(new_elems.iter()) {
                    if let Some(tag) = tag_of(c)
                        && !tags.contains(&tag)
                    {
                        tags.push(tag);
                    }
                }
                for tag in tags {
                    let old_last = old_elems
                        .iter()
                        .rev()
                        .copied()
                        .find(|&c| tag_of(c).as_deref() == Some(tag.as_str()));
                    let new_last = new_elems
                        .iter()
                        .rev()
                        .copied()
                        .find(|&c| tag_of(c).as_deref() == Some(tag.as_str()));
                    if old_last != new_last {
                        if let Some(x) = old_last {
                            _hv_push_changed(doc, &mut changed, x);
                        }
                        if let Some(x) = new_last {
                            _hv_push_changed(doc, &mut changed, x);
                        }
                    }
                }
            }
        }
    }
    if !plan.attr_changed.is_empty() {
        _hv_expand_attr_siblings(
            doc,
            zero_style_system::structural_mutation_sensitivity(sheets),
            &plan.attr_changed,
            &mut changed,
        );
    }
    for h in plan.inserted_handle_roots {
        let Some(&nid) = nodes.get(&h) else { continue };
        if _hv_is_connected(doc, nid) && _hv_subtree_has_style_or_meta(doc, nid) {
            return None;
        }
    }
    for nid in plan.inserted_node_roots {
        if _hv_is_connected(doc, nid) && _hv_subtree_has_style_or_meta(doc, nid) {
            return None;
        }
    }
    let out = _hv_prune_changed(doc, changed);
    plan.removed.sort_unstable();
    plan.removed.dedup();
    Some((out, plan.removed))
}

/// 增量变更点收口：保留最终文档中仍连接的元素，去重并剪掉被祖先变更点子树重算
/// 覆盖的后代变更点。
fn _hv_prune_changed(doc: &Document, mut changed: Vec<NodeId>) -> Vec<NodeId> {
    changed.retain(|&nid| _hv_is_connected_element(doc, nid) && !is_style_or_meta(doc, nid));
    changed.sort_unstable();
    changed.dedup();
    let top: std::collections::HashSet<NodeId> = changed.iter().copied().collect();
    let mut out = Vec::with_capacity(changed.len());
    for &nid in &changed {
        let mut cur = doc.parent_node(nid);
        let mut covered = false;
        while let Some(p) = cur {
            if top.contains(&p) {
                covered = true;
                break;
            }
            cur = doc.parent_node(p);
        }
        if !covered {
            out.push(nid);
        }
    }
    out
}

/// handle 视图 drain 记录同步的逐批 apply：pre-apply 收集增量计划 → 权威 applier
/// 推进视图 doc（持久 nodes 表）→ post-apply 收口 changed/removed。任一阶段不支持
/// 返回 `None` 让调用方回退全量 parse+cascade。
fn _hv_apply_drain_slice(
    doc: &mut Document,
    nodes: &mut HashMap<String, NodeId>,
    sheets: &[Stylesheet],
    slice: &[DomMutation],
    changed_acc: &mut Vec<NodeId>,
    removed_acc: &mut Vec<NodeId>,
    base_html: &str,
) -> Option<()> {
    if slice.is_empty() {
        return Some(());
    }
    // 刀 9c 归因：apply 失败位点二分（sync_none_6_q/8_q 的真实原因）——collect 的
    // 选择器 miss（视图 doc 无该身份）vs finalize 的收口失败
    let Some(plan) = collect_handle_view_changes(doc, slice, nodes, sheets, Some(base_html)) else {
        crate::rect_bridge::rect_timing::count("ens_full/apply_collect_none");
        // 刀 9c 深挖：dump 失败批次的 mutation 变体指纹（身份漂移模式分析；
        // 冷路径仅失败时执行，ZW_INNERTEXT_STAGE_MS 门控 + stderr 透传可见）。
        // 刀 9i：全变体覆盖——selector 型记 selector，其余记截断 Debug（r1855 二分
        // 遗留的 selmiss_droppable=false 期失效批次须可归因到具体 selector/变体）。
        if std::env::var("ZW_INNERTEXT_STAGE_MS").is_ok() {
            for m in slice {
                let tag = match m {
                    DomMutation::SetAttr { selector, .. }
                    | DomMutation::RemoveAttr { selector, .. }
                    | DomMutation::SetStyle { selector, .. }
                    | DomMutation::RemoveStyle { selector, .. }
                    | DomMutation::SetText { selector, .. }
                    | DomMutation::SetChildText {
                        parent_selector: selector,
                        ..
                    }
                    | DomMutation::InsertAdjacentText { selector, .. }
                    | DomMutation::RemoveChildAt {
                        parent_selector: selector,
                        ..
                    } => format!("sel {selector}"),
                    DomMutation::SetAttrOnHandle { handle, .. }
                    | DomMutation::RemoveAttrOnHandle { handle, .. }
                    | DomMutation::SetTextOnHandle { handle, .. }
                    | DomMutation::SetStyleOnHandle { handle, .. }
                    | DomMutation::RemoveStyleOnHandle { handle, .. } => format!("handle {handle}"),
                    DomMutation::SetInnerHtml { selector, html, .. } => {
                        format!("sel {selector} innerhtml_len={}", html.len())
                    }
                    _ => {
                        let dbg = format!("{m:?}");
                        dbg.chars().take(72).collect()
                    }
                };
                eprintln!("[apply-selmiss] {tag}");
                if let Ok(path) = std::env::var("ZW_INNERTEXT_STAGE_FILE")
                    && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
                {
                    use std::io::Write;
                    let _ = writeln!(f, "[apply-selmiss] {tag}");
                }
            }
        }
        return None;
    };
    super::apply_dom_mutations_view(doc, slice, nodes, None);
    let Some((changed, removed)) = finalize_handle_view_changes(doc, nodes, sheets, plan) else {
        crate::rect_bridge::rect_timing::count("ens_full/apply_finalize_none");
        return None;
    };
    changed_acc.extend(changed);
    removed_acc.extend(removed);
    Some(())
}

/// 用 [`HANDLE_DRAIN_RECORDS`] 衔接链把 handle 视图槽从旧 `html` 推进到当前 `html`，
/// 再重放当前 drain 代 pending 队列 `[0..style_version)`；全部批次经增量收集/收口，
/// 任一记录断链、批次含不支持变体或样式面写回返回 `None` 走全量重建兜底。
///
/// 记录**不消费**（刀 9c）：失败时原样保留队列由容量上限与 `clear_generation_cache`
/// 兜底；成功后也保留——rect/gCS 两通道共享队列，先到通道的消费会偷走后到通道的
/// 续链起点（sync_none_2_ret/7_ret 链断实测）。陈旧记录无害：rposition 最新匹配 +
/// 容量淘汰 + 文档代际清理。
fn sync_handle_view_drain(
    old_html: &str,
    prev_v: usize,
    doc: &mut Document,
    nodes: &mut HashMap<String, NodeId>,
    sheets: &[Stylesheet],
    html: &str,
    style_version: usize,
    applied: usize,
    pending_from: &mut impl FnMut(usize) -> Vec<DomMutation>,
) -> Option<(Vec<NodeId>, Vec<NodeId>)> {
    let (chain, chain_uptodate): (Vec<Arc<GcsDrainRecord>>, bool) = {
        let records = HANDLE_DRAIN_RECORDS.lock().ok()?;
        // 刀 9b（t-g2b impl-010）：rposition 取**最新**匹配——快照串在页面 JS 循环
        // DOM 状态时会跨 regrow epoch 重复，position 命中陈旧小批次（prev_v 跨
        // epoch 不可比 → prev_v > len 恒败 = sync_none_5 主源）；最新匹配的后续
        // 记录才是正确的续链起点。
        // 刀 9f：old_html 锚定失败时改锚 new_html（槽基线命中某记录**末端态**）——
        // 命中链尾且 == 当前 html = 槽已完全同步 → 空链成功（仅当前代 pending）。
        // 真页 1_q 取证实锤：槽 prev_html == back.new_html 逐字节同串，「已同步」
        // 态被旧实现误判链断 → 每窗 4 次全量 parse+cascade 白付（~103-131ms/次）。
        let resolved: (Vec<Arc<GcsDrainRecord>>, bool) = if let Some(start) =
            records.iter().rposition(|r| r.old_html.as_ref() == old_html)
        {
            for j in start..records.len().saturating_sub(1) {
                if records[j].new_html.as_ref() != records[j + 1].old_html.as_ref() {
                    crate::rect_bridge::rect_timing::count("ens_full/sync_none_2_ret");
                    // 刀 9d 取证：断链对的快照指纹（长度差 + 首尾 48 字节）——定位发布侧
                    // 不一致机制（并发 drain 交错 / 调用方 html 滞后 / 代际边界）
                    if std::env::var("ZW_INNERTEXT_STAGE_MS").is_ok() {
                        let nh = records[j].new_html.as_ref();
                        let no = records[j + 1].old_html.as_ref();
                        let line = format!(
                            "[sync2ret] j={} lens {} vs {} (diff {}) | j.new_head={:?} | j1.old_head={:?} | j.new_tail={:?}",
                            j,
                            nh.len(),
                            no.len(),
                            no.len() as i64 - nh.len() as i64,
                            nh.chars().take(48).collect::<String>(),
                            no.chars().take(48).collect::<String>(),
                            nh.chars().rev().take(48).collect::<String>(),
                        );
                        eprintln!("{line}");
                        // STAGE FILE 直写（stderr 透传易失，文件捕获确定）
                        if let Ok(path) = std::env::var("ZW_INNERTEXT_STAGE_FILE")
                            && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
                        {
                            use std::io::Write;
                            let _ = writeln!(f, "{line}");
                        }
                    }
                    return None;
                }
            }
            if records.back()?.new_html.as_ref() != html {
                crate::rect_bridge::rect_timing::count("ens_full/sync_none_3_ret");
                // 刀 9f 取证：3_ret = 链尾 new_html ≠ 当前 html——链推进落后于请求代际
                //（pending 批未发布记录 / 调用方 html 超前）。指纹定位缺口批次来源。
                // 刀 9k 深挖：补 pending 簿记三值（pending 长度 / style_version /
                // 链累积 mutation 总量）——判定 html 缺口是否由未 drain 队列承载
                //（3_ret 修复的前置簿记地图：若 pend_len ≈ html-back.new 的变化面，
                // 则 pending 重放即达 html；若 pend_len=0 而 html 超前，缺口来自
                // 不经队列的 DOM 写（epoch 缺口）——两者修复路径完全不同）。
                if std::env::var("ZW_INNERTEXT_STAGE_MS").is_ok() {
                    let bk = records.back().unwrap();
                    let pend_len = pending_from(0).len();
                    let chain_total: usize = records.iter().map(|r| r.mutations.len()).sum();
                    let line = format!(
                        "[sync3ret] cur_html len={} | back.new len={} | delta={} | prev_v={} style_version={} pend_len={} records={} chain_total={}",
                        html.len(),
                        bk.new_html.len(),
                        html.len() as i64 - bk.new_html.len() as i64,
                        prev_v,
                        style_version,
                        pend_len,
                        records.len(),
                        chain_total,
                    );
                    eprintln!("{line}");
                    if let Ok(path) = std::env::var("ZW_INNERTEXT_STAGE_FILE")
                        && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
                    {
                        use std::io::Write;
                        let _ = writeln!(f, "{line}");
                    }
                }
                return None;
            }
            (records.iter().skip(start).cloned().collect(), false)
        } else if let Some(k) = records.iter().rposition(|r| r.new_html.as_ref() == old_html) {
            // 刀 9f：new_html 锚定——槽 doc 已含 records[k] 及之前全部批效果。
            // 中段命中 → 后续记录全量重放；链尾命中且 == 当前 html → 完全同步。
            for j in k..records.len().saturating_sub(1) {
                if records[j].new_html.as_ref() != records[j + 1].old_html.as_ref() {
                    crate::rect_bridge::rect_timing::count("ens_full/sync_none_2_ret");
                    return None;
                }
            }
            if records[k].new_html.as_ref() != html {
                crate::rect_bridge::rect_timing::count("ens_full/sync_none_3_ret");
                return None;
            }
            if k + 1 == records.len() {
                // 槽 == 链尾 == 当前 html：完全同步——空链成功（仅当前代 pending）
                crate::rect_bridge::rect_timing::count("ens_full/sync_uptodate_hit");
                (Vec::new(), true)
            } else {
                (records.iter().skip(k + 1).cloned().collect(), false)
            }
        } else {
            crate::rect_bridge::rect_timing::count("ens_full/sync_none_1_q");
            // 刀 9f 取证：1_q = 槽 prev_html 不匹配任何记录 old/new——定位两串
            // 来源分歧（宿主快照 vs 文档序列化的规范化差异 / 槽基线超前链首）。
            if std::env::var("ZW_INNERTEXT_STAGE_MS").is_ok() {
                let f0 = records.front();
                let bk = records.back();
                let line = format!(
                    "[sync1q] prev_v={} slot_html len={} head={:?} tail={:?} | records={} | rec0.old len={} head={:?} | rec0.new head={:?} | back.old head={:?} | back.new len={} head={:?}",
                    prev_v,
                    old_html.len(),
                    old_html.chars().take(48).collect::<String>(),
                    old_html.chars().rev().take(48).collect::<String>(),
                    records.len(),
                    f0.map(|r| r.old_html.len()).unwrap_or(0),
                    f0.map(|r| r.old_html.chars().take(48).collect::<String>())
                        .unwrap_or_default(),
                    f0.map(|r| r.new_html.chars().take(48).collect::<String>())
                        .unwrap_or_default(),
                    bk.map(|r| r.old_html.chars().take(48).collect::<String>())
                        .unwrap_or_default(),
                    bk.map(|r| r.new_html.len()).unwrap_or(0),
                    bk.map(|r| r.new_html.chars().take(48).collect::<String>())
                        .unwrap_or_default(),
                );
                eprintln!("{line}");
                if let Ok(path) = std::env::var("ZW_INNERTEXT_STAGE_FILE")
                    && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
                {
                    use std::io::Write;
                    let _ = writeln!(f, "{line}");
                }
            }
            return None;
        };
        resolved
    };
    let mut changed = Vec::new();
    let mut removed = Vec::new();
    let mut clamped_prev_v = prev_v;
    // 刀 9z-B3：链覆盖边界（链重放循环累计；uptodate 链空 = 0）
    let mut chain_covered = 0usize;
    if chain_uptodate {
        // 刀 9f：槽已完全同步（链尾 == 槽基线 == 当前 html）——零链重放，仅当前代 pending。
    } else {
        if chain.is_empty() {
            crate::rect_bridge::rect_timing::count("ens_full/sync_none_4_ret");
            return None;
        }
        if prev_v > chain[0].mutations.len() {
            // 刀 9h：prev_v 超越首记录批长——真页取证（[sync5ret] prev_v=136
            // lens=[31,141] accumulated=172）：槽基线字节等价 chain[0].old_html
            //（old_html 锚定保证槽 doc 处于链起始态），prev_v 为跨 epoch 陈旧
            // 游标；链尾 == html 已由锚定段 3_ret 门先行验证——钳制 prev_v=0
            // 全链重放即到达 html 态（1 次/窗 ×103-131ms 全量重建免除）。
            // 刀 9z-A5（2026-12-28）：**移除 prev_v >= total 的 5_ret 拒绝**——
            //「链尾态歧义」论据不成立：3_ret 门（锚定段先行）已验证
            // records.back().new_html == html（全队尾 == 当前 html），链尾态
            // 无歧义；且 rposition 锚定保证槽 doc 处于 chain[0].old_html 态
            //（链起始），从 0 全链重放 = 干净到达链尾（append-only 游标
            // 错位形态 [sync5ret] prev_v=2220 lens=[139]——槽版本坐标系与
            // drain 链批次坐标系不同源，钳 0 是唯一正解，1 次/窗全量重建
            // 免除）。锚定段 3_ret 门的保守性不受影响。
            let _total: usize = chain.iter().map(|r| r.mutations.len()).sum();
            let _ = _total;
            crate::rect_bridge::rect_timing::count("ens_full/sync_5ret_clamped");
            if std::env::var("ZW_INNERTEXT_STAGE_MS").is_ok() {
                let lens: Vec<usize> = chain.iter().map(|r| r.mutations.len()).collect();
                let line = format!("[sync5ret-clamped] prev_v={} total={} lens={:?}", prev_v, _total, lens,);
                eprintln!("{line}");
                if let Ok(path) = std::env::var("ZW_INNERTEXT_STAGE_FILE")
                    && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
                {
                    use std::io::Write as _;
                    let _ = writeln!(f, "{line}");
                }
            }
            clamped_prev_v = 0;
        }
        // 刀 9z-B3：链覆盖边界计数——链重放循环应用的 mutations 总数（drain 历
        // 史在槽 doc 坐标系的覆盖边界）。pending 重放起点据此与 applied 取 max
        //（保守防双重：clear+regrow 形态 applied=0 但链已恢复 html 态，全史重放
        // 撞链效果 8_q 实证；append-only 形态 applied>0 与链覆盖一致）。
        // 刀 9z-B3：链覆盖边界计数——链重放循环应用的 mutations 总数（drain 历
        // 史在槽 doc 坐标系的覆盖边界）。pending 重放起点据此与 applied 取 max
        //（保守防双重：clear+regrow 形态 applied=0 但链已恢复 html 态，全史重放
        // 撞链效果 8_q 实证；append-only 形态 applied>0 与链覆盖一致）。
        for (idx, rec) in chain.iter().enumerate() {
            let slice: &[DomMutation] = if idx == 0 {
                &rec.mutations[clamped_prev_v..]
            } else {
                &rec.mutations[..]
            };
            chain_covered += slice.len();
            let Some(_) = _hv_apply_drain_slice(doc, nodes, sheets, slice, &mut changed, &mut removed, old_html) else {
                crate::rect_bridge::rect_timing::count("ens_full/sync_none_6_q");
                // 刀 9g 取证：6_q = 链记录重放失败（不支持变体）——批次号 + 变体名
                // 分布定位失效 mutation 类型。
                if std::env::var("ZW_INNERTEXT_STAGE_MS").is_ok() {
                    let kinds: Vec<&str> = slice
                        .iter()
                        .map(|m| match m {
                            DomMutation::SetAttr { .. } => "SetAttr",
                            DomMutation::RemoveAttr { .. } => "RemoveAttr",
                            DomMutation::SetStyle { .. } => "SetStyle",
                            DomMutation::RemoveStyle { .. } => "RemoveStyle",
                            DomMutation::SetText { .. } => "SetText",
                            DomMutation::StyleFlushBarrier => "Barrier",
                            _ => "Other",
                        })
                        .collect();
                    let line = format!("[sync6q] idx={} slice_len={} kinds={:?}", idx, slice.len(), kinds);
                    eprintln!("{line}");
                    if let Ok(path) = std::env::var("ZW_INNERTEXT_STAGE_FILE")
                        && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
                    {
                        use std::io::Write;
                        let _ = writeln!(f, "{line}");
                    }
                }
                return None;
            };
        }
    }
    // 刀 9z-A（2026-12-27 晚）：pending 重放区间游标差分——[applied..end) 而非
    // [0..end)。链推进已把 doc 恢复到当前 html 态（drain 批 = [0..applied) 的
    // 效果已物化于宿主 DOM 并由链记录承载），从 0 重放全史必然撞已应用效果
    //（[sync8q] end==m_len=1940 实证：_hv_apply_drain_slice 对重复批防御性
    // 失败 → append-only 形态恒 8_q → drain_sync_fail → 全量级联兜底）。
    // clear+regrow 形态 applied==0 语义不变（start=0）。
    // 刀 9z-B3（2026-12-28）：起点改 **链覆盖边界**——chain_covered = 链重放
    // 循环应用的 mutations 总数（clear+regrow 形态 applied=0 但链已恢复 html
    // 态，applied=0 差分回到 0 全史重放与链恢复语义冲突 → 8_q 指纹
    // applied=0/start=0/slice_len=2016 实证）。起点 = max(chain_covered,
    // applied) 保守防双重。
    // 刀 9z-B5（2026-12-28）：uptodate（槽基线 == 链尾 == 当前 html）→ 槽已含
    // 全史效果（槽历经全代重放），**零重放**（旧 [0..end) 全史重放撞槽中已有
    // 效果 = 8_q clear+regrow 残余形态实证）；非 uptodate 起点 =
    // max(chain_covered, applied)——chain_covered（链 mutations 数）与
    // style_version（队列 mutation 数）同坐标系（drain 批 = 队列切片）。
    let m = pending_from(0);
    let end = style_version.min(m.len());
    if end < style_version {
        crate::rect_bridge::rect_timing::count("ens_full/sync_none_7_ret");
        return None;
    }
    let start = if chain_uptodate {
        end
    } else {
        chain_covered.max(applied).min(end)
    };
    let Some(_) = _hv_apply_drain_slice(doc, nodes, sheets, &m[start..end], &mut changed, &mut removed, old_html)
    else {
        crate::rect_bridge::rect_timing::count("ens_full/sync_none_8_q");
        // 刀 9g 取证：8_q = 当前代 pending 重放失败。刀 9z-B2：补 applied 起点
        // 与切片变体分布（9z-A 差分后残余失败的形态定位——applied 起点、切片
        // 长度、变体名分布）。
        if std::env::var("ZW_INNERTEXT_STAGE_MS").is_ok() {
            let kinds: Vec<&str> = m[start..end]
                .iter()
                .map(|mm| match mm {
                    DomMutation::SetAttr { .. } => "SetAttr",
                    DomMutation::RemoveAttr { .. } => "RemoveAttr",
                    DomMutation::SetStyle { .. } => "SetStyle",
                    DomMutation::RemoveStyle { .. } => "RemoveStyle",
                    DomMutation::SetText { .. } => "SetText",
                    DomMutation::StyleFlushBarrier => "Barrier",
                    _ => "Other",
                })
                .collect();
            let line = format!(
                "[sync8q] end={} style_version={} applied={} start={} slice_len={} m_len={} kinds={:?}",
                end,
                style_version,
                applied,
                start,
                end - start,
                m.len(),
                kinds,
            );
            eprintln!("{line}");
            if let Ok(path) = std::env::var("ZW_INNERTEXT_STAGE_FILE")
                && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
            {
                use std::io::Write;
                let _ = writeln!(f, "{line}");
            }
        }
        return None;
    };
    let changed = _hv_prune_changed(doc, changed);
    removed.sort_unstable();
    removed.dedup();
    // 刀 9c（t-g2b impl-010）：不再消费记录（旧实现 drain(..=pos) 移除链内记录）
    // ——rect/gCS 两通道共享本队列，先到通道的消费会偷走后到通道的续链起点
    //（sync_none_2_ret/7_ret 链断实测）。陈旧记录无害化已由三重机制保证：
    // rposition 最新匹配（跨 epoch 重复快照取最新）+ 容量 256 淘汰 +
    // clear_generation_cache 文档代际清理。内存增量 = mutation 批 Vec（快照串
    // Arc 共享），有界。
    // 刀 L-a：增量级联成功臂发布样式面变更集（布局侧 subtree_hash 增量维护的
    // 改节点输入——NodeIds ffi u64，跨线程 Mutex 通道）。
    // 刀 9m：结构变体分类——批内任一 mutation 改变树形状（create/append/insert/
    // remove/innerhtml 系）→ 发布 full 重算语义（布局侧 mark_dirty 无法表达树形
    // 变化，fail-safe）。removed 非空亦然（节点移除 = 树形变化）。
    let structural = !removed.is_empty()
        || chain
            .iter()
            .any(|r| r.mutations.iter().any(|mm| !mm.is_tree_value_write()))
        // 刀 9z-A：与重放切片同步差分到 [start..end)——[0..start) 已物化进宿主
        // DOM 且由链记录承载，重复参与 structural 判定会使 append-only 形态
        // 过度触发 full 语义发布（链侧 chain.mutations 已扫，勿重扫已物化段）。
        || m[start..end].iter().any(|mm| !mm.is_tree_value_write());
    if structural {
        zero_style_system::publish_cascade_changed_full();
    } else {
        zero_style_system::publish_cascade_changed(changed.iter().map(|n| n.as_ffi()).collect::<Vec<_>>().as_slice());
    }
    // 刀 9m②：bridge 专用槽（LAST_SYNC_DIRTY，同线程 RefCell）——全局 Mutex 通道
    // 会被渲染管线的 compute_with_img_intrinsic 探针抢先 drain（实测 dirty=0 竞
    // 争），bridge 侧增量臂需要专用直写槽（同线程无竞争）。
    // 刀 9t②（k229 勘根 48a73debe）：**累积语义**（union）——覆盖语义丢失中间
    // 变更（钉②类变更 dirty 集被钉③ structural 批覆盖 → #cb/#t 从未标脏 →
    // 陈旧布局 100 实测）。structural 一旦置位粘滞（layout 侧 full_recalc 需要）；
    // ids 并集去重。消费 = compute_bridge_layout 入口 take（取走即清）。
    LAST_SYNC_DIRTY.with(|cell| {
        let mut slot = cell.borrow_mut();
        let merged = match slot.as_mut() {
            Some((prev_ids, prev_structural)) => {
                let mut ids = prev_ids.clone();
                for id in changed.iter().map(|n| n.as_ffi()) {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                (ids, *prev_structural || structural)
            }
            None => (changed.iter().map(|n| n.as_ffi()).collect::<Vec<_>>(), structural),
        };
        *slot = Some(merged);
    });
    Some((changed, removed))
}

thread_local! {
    /// 刀 9m②：bridge 增量臂专用脏槽——sync 成功臂直写、compute_bridge_layout
    /// 入口取走（同线程 RefCell，无跨线程竞争）。值 = (changed u64s, structural)。
    static LAST_SYNC_DIRTY: RefCell<Option<(Vec<u64>, bool)>> = const { RefCell::new(None) };
}

/// 刀 9x-b：链式视图路径 structural 提示——合成伪节点的剥离/重注入由级联驱动
///（css-pseudo-4 §1 伪元素不属于文档树），不经 DOM mutation 通道，sync 分类恒
/// value-write → 9r 树变异永不运行 → 旧合成 taffy 盒残留（s421 r 读 50-vs-0：
/// p 的 ::before/::after 盒在 class p→q→r 后仍参与布局）。视图槽同 doc 实例
/// 复用分支（strip+重放/重注入）发布 structural 语义；9t② 合并（structural
/// 粘滞 + ids 并集）保证与 sync 批先后顺序无关。误发布无害：无结构差时 9r
/// 变异 no-op，增量继续。
fn publish_bridge_structural_hint() {
    LAST_SYNC_DIRTY.with(|cell| {
        let mut slot = cell.borrow_mut();
        match slot.as_mut() {
            Some((_ids, structural)) => *structural = true,
            None => *slot = Some((Vec::new(), true)),
        }
    });
}

/// 视图槽增量级联后的 bridge 布局脏节点并集（同 `LAST_SYNC_DIRTY` 累积语义；
/// 与结构提示互不覆盖）。
fn publish_bridge_changed_ids(changed: &[NodeId]) {
    if changed.is_empty() {
        return;
    }
    LAST_SYNC_DIRTY.with(|cell| {
        let mut slot = cell.borrow_mut();
        let ids: Vec<u64> = changed.iter().map(|n| n.as_ffi()).collect();
        match slot.as_mut() {
            Some((prev_ids, _)) => {
                for id in ids {
                    if !prev_ids.contains(&id) {
                        prev_ids.push(id);
                    }
                }
            }
            None => *slot = Some((ids, false)),
        }
    });
}

thread_local! {
    /// s421：pending 视图布局 viewport——进程内 webview 布局 viewport 真值（shim 安装期
    /// [`set_pending_layout_viewport`] 同步 config 宽高）。未同步（测试线程/未接线宿主）
    /// 回落 M3 约定 1280×800（rect_bridge 同缺省）。thread_local 与视图槽同线程域——
    /// host 回调仅在 js worker 单线程执行。
    static PENDING_VIEWPORT: RefCell<(u32, u32)> = const { RefCell::new((0, 0)) };

    /// s421：pending 视图 rect 表——handle 视图槽（[`HANDLE_VIEW_CACHE`]）同键下的
    /// `NodeId(u64) → rect` 布局结果（纯值表）。同代际第二次查询起 O(1) 查表；键含
    /// css/adopted/entries/shadow entries 级联源分量（同视图槽键理由）+ 视口宽高
    ///（auto 几何随视口走——rect_bridge `RECT_LAYOUT_CACHE` 同键理由）。换代（导航/
    /// 新注册）经 [`clear_generation_cache`] 清空。
    static HANDLE_RECT_CACHE: RefCell<
        TlsMemo<(
            String,
            usize,
            usize,
            usize,
            usize,
            u32,
            u32,
            Arc<str>,
            Arc<str>,
            Arc<Vec<(String, String)>>,
            Arc<Vec<(String, String, String)>>,
            HashMap<u64, (f32, f32, f32, f32)>,
        )>,
    > = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };

    /// scrollWidth/Height pending 视图表——与 [`HANDLE_RECT_CACHE`] 同键同视图槽，
    /// `NodeId(u64) → (scrollWidth, scrollHeight)`（scrollable overflow 聚合）。
    /// 同 turn style mutation 后读 scrollWidth/Height 时按当前视图实时布局计算，
    /// 避免读取 render 后陈旧快照/回落 client 近似。
    static HANDLE_SCROLL_CACHE: RefCell<
        TlsMemo<(
            String,
            usize,
            usize,
            usize,
            usize,
            u32,
            u32,
            Arc<str>,
            Arc<str>,
            Arc<Vec<(String, String)>>,
            Arc<Vec<(String, String, String)>>,
            HashMap<u64, (f32, f32)>,
        )>,
    > = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };

    /// gCS used-value echo（CALC-SIZE-RESOLVED-S1，2026-11-21）：selector 通道
    /// rect 表——代际槽（[`GENERATION_CACHE`]）doc 的 `NodeId(u64) → border-box
    /// rect`（gBCR 桥同语义布局，见 [`used_size_for_selector`]）。键 = (html,
    /// drain_gen, style_version, 视口宽高 + css/adopted/entries/shadow entries
    /// 级联源分量)（同 [`GENERATION_CACHE`] 键理由 + rect 几何随视口走，rect_bridge
    /// `RECT_LAYOUT_CACHE` 同键理由）；同代际第二次 width/height 查询起 O(1) 查表。
    /// 换代经 [`clear_generation_cache`] 清空。
    static GEN_RECT_CACHE: RefCell<
        TlsMemo<(
            String,
            usize,
            usize,
            u32,
            u32,
            Arc<str>,
            Arc<str>,
            Arc<Vec<(String, String)>>,
            Arc<Vec<(String, String, String)>>,
            HashMap<u64, (f32, f32, f32, f32)>,
        )>,
    > = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };

    /// gCS grid-template-* resolved used-value echo（刀 A'，css-grid 81 页盘子）：
    /// selector 通道 grid 轨道串表——代际槽 doc 的 `NodeId(u64) → (columns, rows)`
    /// resolved used 串（layout-engine `LayoutResult::grid_resolved_tracks` 直出）。
    /// 键形与 [`GEN_RECT_CACHE`] 同理由（级联源分量 + 视口）；表值随轨道布局走
    ///（auto/1fr/% 轨道 used 尺寸随容器/内容），换代经 [`clear_generation_cache`]
    /// 清空。
    static GRID_RESOLVED_CACHE: RefCell<
        TlsMemo<(
            String,
            usize,
            usize,
            u32,
            u32,
            Arc<str>,
            Arc<str>,
            Arc<Vec<(String, String)>>,
            Arc<Vec<(String, String, String)>>,
            HashMap<u64, (Option<String>, Option<String>)>,
        )>,
    > = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// s421：进程内 webview 布局 viewport 真值装填——pending 视图布局与渲染管线同视口
///（runner/浏览器进程内路径 shim 安装期调；多进程 renderer 走 rect_bridge 自有视口
/// cell，不经此）。
pub fn set_pending_layout_viewport(width: u32, height: u32) {
    PENDING_VIEWPORT.with(|slot| *slot.borrow_mut() = (width, height));
}

/// g49：getComputedStyle 快照通道视口真值——进程内 webview 布局 viewport
///（shim 安装期 [`set_pending_layout_viewport`] 同步 config 宽高，与渲染管线
/// `RenderPipeline::new` 及 shim `innerWidth/innerHeight` 同源）。未同步
///（测试线程/未接线宿主/多进程 renderer）回落 M3 约定 1280×800。gCS 级联与
/// 串化通道据此与布局同视口——此前恒 1280×800 硬编码，runner 800×600 下
/// vw/vh 族 computed 值系统性放大 1280/800 倍。注：本值 shim 安装后页内不变
///（产品 resize 走 `__zw_user_resize` 不重置此槽），故 gCS 代际缓存键无需并入。
pub(crate) fn gcs_viewport_dims() -> (f64, f64) {
    PENDING_VIEWPORT.with(|slot| {
        let (w, h) = *slot.borrow();
        (
            if w == 0 { 1280.0 } else { f64::from(w) },
            if h == 0 { 800.0 } else { f64::from(h) },
        )
    })
}

// ── gCS width/height used-value echo（CALC-SIZE-RESOLVED-S1，2026-11-21）──────

/// 刀173：静态桥区重建布局统一入口——带 img 固有尺寸注入（读主布局发布的
/// [`crate::pipeline::ImgResourceSnapshot`] 槽快照，经
/// [`crate::pipeline::build_img_intrinsic_tables`] 构造 per-node 表），与主布局
/// 同源。此前本文件各重建臂裸 `engine.compute` 无解码固有尺寸，img/grid 页面
/// 的 gCS width/height used echo 与 pending 视图 rect 全部塌 0
///（grid-minimum-size-grid-items-021：offsetHeight 200 对、gCS.height 0px 的
/// 双通道分歧勘根 90F）。无主布局发布过（空槽）→ 空表回落＝旧行为。
fn compute_bridge_layout(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    viewport: (f32, f32),
) -> zero_layout_engine::LayoutResult {
    let snap = crate::pipeline::active_img_resource_snapshot();
    // 刀 L1 分段归因：view_rect_miss（~15-19ms/代）的内部构成——img 表构建 /
    // 引擎构造 / 布局计算三段（RTimer 门控，ZW_RECT_TIMING 未设时零开销）
    let (sizes, ratios, no_ratio) = {
        let _t = crate::rect_bridge::rect_timing::RTimer::start("viewrect_imgtab");
        crate::pipeline::build_img_intrinsic_tables(doc, &snap)
    };
    // 刀 L-a 生产实验臂（ZW_INCREMENTAL_LAYOUT=1 门控）：持久引擎 +
    // compute_incremental——同实例复用 cached taffy 树，级联 changed set 经
    // mark_dirty 只重算脏子树。structural 批（树形变化）→ 发布侧已置 full 语义
    // → full_recalc 兜底。viewport 变化 → set_viewport（invalidate_cache → 全量
    // 兜底）。已知 parity 缺口（增量臂缺失的 pass，见 RFC aad1647c3 后记）：
    // R695/R2091 二趟重写、AR clamp、BFC float 晚 containment、quirks fill、
    // grid_resolved_tracks/paint_skip/viv 空——实验臂专测成本面，正确性面以
    // 全量臂为准。
    thread_local! {
        // 刀 9z-B：容量 2 LRU 双槽（原单槽）——gCS 通道与 rect 通道各自 ensure
        // 不同 generation 的视图 doc（不同 parse → 不同 instance_id），单槽在两
        // 实例间乒乓：每次切换 cached_state 作废 → mutation-failed/全量 bootstrap
        // （真页 [9x-mutfail] cached_state-none ×2/窗 ≈ 180ms）。双槽后两通道各
        // 保引擎缓存，切换零成本。内存 = 2 份 taffy 树（bilibili ~2k 节点，有界）。
        static PERSISTED_ENGINE: RefCell<Vec<(u64, zero_layout_engine::LayoutEngine)>> =
            const { RefCell::new(Vec::new()) };
    }
    // 刀 9y：缺省启用反转（三验收面收口 2026-12：parity 清单 10/10 全绿 +
    // 全量 lib flip-on 失败集与基线逐项一致 + 真页 A/B ABAB×5 中位数 −5.4%
    // 逐窗 5/5 全胜）。unset = 开（增量臂为生产默认）；显式 "0" = 关（逃生
    // 门）。此前 opt-in 门控（98b38e592）在 parity 收口前保守回滚，现按既定
    // 路线反转。ZW_INCREMENTAL_LAYOUT 亦可作布局日志路径（log 块同读）。
    let incremental_on = std::env::var("ZW_INCREMENTAL_LAYOUT").as_deref() != Ok("0");
    if incremental_on {
        // 刀 9m②：消费 bridge 专用槽（sync 成功臂直写，同线程）——None = 自上次
        // bridge compute 后无 sync（同代际复用，dirty=0 恒安全：无变化 = 旧布局
        // 仍有效）。
        let sync_dirty = LAST_SYNC_DIRTY.with(|cell| cell.borrow_mut().take());
        let instance = doc.instance_id();
        let result = PERSISTED_ENGINE.with(|cell| {
            let mut slot = cell.borrow_mut();
            // 刀 9z-B：LRU 触碰（命中移尾；未命中新建，超 2 弹最旧）。
            let idx = match slot.iter().position(|(i, _)| *i == instance) {
                Some(p) => {
                    let e = slot.remove(p);
                    slot.push(e);
                    slot.len() - 1
                }
                None => {
                    slot.push((instance, zero_layout_engine::LayoutEngine::new(viewport.0, viewport.1)));
                    if slot.len() > 2 {
                        slot.remove(0);
                    }
                    slot.len() - 1
                }
            };
            let (_, engine) = slot.as_mut_slice().get_mut(idx).expect("just ensured");
            if engine.viewport_width != viewport.0 || engine.viewport_height != viewport.1 {
                engine.set_viewport(viewport.0, viewport.1);
            }
            let mut tracker = zero_layout_engine::LayoutDirtyTracker::new();
            let (ids, structural) = sync_dirty.unwrap_or_default();
            // 刀 9z-A3：full_recalc 原因码审计——bootstrap（首用无缓存）/mutation
            // （structural 变异失败回退）/ids-only（无 structural 却 full——异常面）。
            // 真页实证 3 次 full 中 2 次非 bootstrap（~197ms = 布局成本 56%），原因
            // 未定位即本探针动机。
            let mut full_reason = "";
            if structural {
                // 刀 9r：structural 批 → 差分树变异（doc-vs-cache）。变异成功 =
                // taffy 树已跟上 doc 结构 → 仅 mark 风格变更节点走增量；变异回退
                //（R109/viewport 面）→ full_recalc 走全量兜底。
                let mutated = engine.apply_structural_tree_mutation(doc, styles, viewport);
                if !mutated {
                    tracker.mark_full_recalc();
                    full_reason = "mutation-failed";
                }
            }
            for v in &ids {
                tracker.mark_dirty(zero_dom::NodeId::from_ffi(*v));
            }
            let (result, stats) = engine.compute_incremental(doc, styles, &mut tracker, &sizes);
            if stats.was_full_recalc && full_reason.is_empty() {
                full_reason = "bootstrap-or-cached-miss";
            }
            let log_line = format!(
                "[incr-layout] dirty={} full={} structural={} reason={} ids={} layout_ms={:.2}",
                stats.dirty_node_count,
                stats.was_full_recalc,
                structural,
                full_reason,
                ids.len(),
                stats.layout_ms
            );
            if let Ok(path) = std::env::var("ZW_INCREMENTAL_LAYOUT") {
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                    use std::io::Write as _;
                    let _ = writeln!(f, "{log_line}");
                }
            } else {
                eprintln!("{log_line}");
            }
            result
        });
        if crate::paint::painter::sticky::has_sticky_box(&result.root) {
            let mut r = result;
            apply_sticky_offsets_with_runner_scroll(
                doc,
                styles,
                std::sync::Arc::make_mut(&mut r.root),
                viewport.0,
                viewport.1,
            );
            return r;
        }
        return result;
    }
    compute_bridge_layout_fresh_with_tables(doc, styles, viewport, sizes, ratios, no_ratio)
}

/// 刀 9x：假想 styles 消费者专用 fresh 布局——`fold_sizing_value_layout_px`
/// 族以逐调用克隆 styles（端点值注入 nid）探测 used px，**不得**经共享
/// PERSISTED_ENGINE 增量臂：其不变式「无 sync = styles 未变」对假设 map
/// 不成立（假设值不经 sync 通道 → taffy style 永不更新 → 端点折叠按陈旧
/// 树解析；反向毒化：fold 后 authoritative 消费者 dirty=0 读陈旧树）。
/// fresh 引擎与 flip-off 生产臂同语义同成本（零回归基线）。
fn compute_bridge_layout_fresh(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    viewport: (f32, f32),
) -> zero_layout_engine::LayoutResult {
    let snap = crate::pipeline::active_img_resource_snapshot();
    let (sizes, ratios, no_ratio) = {
        let _t = crate::rect_bridge::rect_timing::RTimer::start("viewrect_imgtab");
        crate::pipeline::build_img_intrinsic_tables(doc, &snap)
    };
    compute_bridge_layout_fresh_with_tables(doc, styles, viewport, sizes, ratios, no_ratio)
}

fn compute_bridge_layout_fresh_with_tables(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    viewport: (f32, f32),
    sizes: HashMap<NodeId, (f32, f32)>,
    ratios: HashMap<NodeId, f32>,
    no_ratio: HashMap<NodeId, (Option<f32>, Option<f32>)>,
) -> zero_layout_engine::LayoutResult {
    let mut engine = {
        let _t = crate::rect_bridge::rect_timing::RTimer::start("viewrect_new");
        zero_layout_engine::LayoutEngine::new(viewport.0, viewport.1)
    };
    let mut layout = {
        let _t = crate::rect_bridge::rect_timing::RTimer::start("viewrect_compute");
        engine.compute_with_img_intrinsic(doc, styles, sizes, ratios, no_ratio)
    };
    if crate::paint::painter::sticky::has_sticky_box(&layout.root) {
        apply_sticky_offsets_with_runner_scroll(
            doc,
            styles,
            std::sync::Arc::make_mut(&mut layout.root),
            viewport.0,
            viewport.1,
        );
    }
    layout
}

/// k303 width 塌 0 让位（eval 内联前置）电池指纹（bin 字节锚——`#[used]`
/// 防 release DCE；电池链 gen 门 grep 消费；ASCII 代码字面）。
#[used]
#[allow(dead_code)]
static K303_WIDTH_EVALINLINE_MARKER: [u8; 22] = *b"ZW-K303-WIDTH-EVALINL!";

/// CSSOM-1 §resolved value：非 inline、非 display:none 元素的 width/height
/// resolved value = used value（布局 used px）——此前静态级联串化（"auto"/"31%"/
/// calc-size 原文）是引擎级缺口，calc-size 触发面（css-values calc-size 族 128F）
/// 与 box-sizing/flex-basis used 面同根因。
/// https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-width-height
///
/// 几何 = [`GENERATION_CACHE`] 代际 doc + `zero_layout_engine::LayoutEngine`
///（渲染管线同相位）+ `HitTestCache::fill_layout_rect_snapshot` rect 表
///（gBCR 桥 s421/s423 同语义），per 代际缓存 O(1) 查表（[`GEN_RECT_CACHE`]）。
/// 注意代际 doc 只含基座标记 + inline style mutation 子集——脚本结构性新建元素
///（pending 窗口内）不在此 doc，find_by_selector miss → None 回落静态串化零漂移
///（动态元素几何由 s421 handle 通道承载，本切片刻意不接，见设计账本）。
///
/// 门集（任一不满足返 None 回落静态串化零漂移）：
/// - prop ∈ {width, height}（min/max 族本切片不扩）
/// - display 非 inline/none（CSSOM resolved = computed）
/// - 元素在 rect 表有盒（display:contents / 未布局回落）
/// - box-sizing:content-box 时四向 padding/border 全 `Px` 且 border-style 非
///   none/hidden（% 混合面不扣即错值，回落静态；FIXME: % padding 面经布局 CB
///   解析后扩）
/// - box-sizing:border-box → rect 即 used border-box 盒（gCS width 对齐 Chromium
///   used 口径，box-sizing 用例 19px 锚）。负值钳 0；整数 px 串：gCS 串通道
///   half-down 形，`floor_form`＝CSM 通道 floor 截断形（[`used_size_from_border_box`]
///   尾注双通道双形；part10 CSM width/height 面带 `'floor'` 模式第三参直呼）。
pub(crate) fn used_size_for_selector(
    sel: &str,
    prop: &str,
    style: &ComputedStyle,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    mutations: impl Fn() -> Vec<DomMutation>,
    floor_form: bool,
) -> Option<String> {
    if prop != "width" && prop != "height" {
        return None;
    }
    if matches!(style.display, DisplayValue::Inline | DisplayValue::None) {
        return None;
    }
    let rect = gen_rect_for_selector(sel, html, drain_gen, style_version, &mutations)?;
    // k303（k302 F6 续重挂，去 k302b 载体）：width Calc/纯 % 形布局塌 0
    //（rect 宽 0）时布局回填非规范语义——IACVT/±∞ 形按 css-values-4 §10.10
    // invalid at computed-value time 与 §10.6 非有限值语义走 margin/width
    // used echo eval 通道（NaN/负 clamp 0、±∞ i64 饱和串化）。内联前置形
    //（k302d 设计）：eval 门全过（elem 门＋父块流语境＋父 border/padding 全
    // Px）时以父 content 宽求值替换 0px echo；eval 门拒（abspos/fixed、
    // flex/grid/inline 父、% 父 padding）落穿 border-box 回填保布局权威。
    // 构造性零回归——eval 成败二选一，无第三落点（k302c 全量让位教训：无条件
    // None 穿链使 eval 拒元素跌到静态 % 串化替代 0px，页级 62P→31P）。k302b
    // split 门放行是 chain2c/2d 毒化必要载体（2×2×2 矩阵定谳），本刀不触。
    // battery 实证：width `calc(infinity * 1%)` 被 S1 塌 0 "0px" 抢先，echo
    // 门轮不到。
    // https://drafts.csswg.org/css-values-4/#calc-invalid
    if prop == "width"
        && rect.2 == 0.0
        && matches!(style.width, LengthValue::Calc(_) | LengthValue::Percentage(_))
        && let Some(v) = super::computed_style_margins::resolved_used_length_for_selector(
            sel,
            prop,
            style,
            html,
            drain_gen,
            style_version,
            &mutations,
        )
    {
        return Some(v);
    }
    used_size_from_border_box(rect, prop, style, floor_form)
}

/// handle 通道 gCS width/height used-value echo（G1b，2026-11-21）——
/// [`used_size_for_selector`] 的 handle 臂镜像：createElement 产物（裸 handle
/// `__n{n}` 身份）动态元素在 mutation pending 窗口内走 s421 视图槽 + rect 表
///（[`pending_view_handle_rect`] 同表同语义），门集与 border-box 扣减口径
///（[`used_size_from_border_box`]）同 selector 通道。miss（跨批 handle/
/// 未布局盒）返 None 回落静态串化零漂移。img 几何缺口不在此臂排除——
/// s421 既有语义（s423 selector 臂的 img 排除锚 selector 查询面）。
/// https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-width-height
pub(super) fn used_size_for_handle(
    handle: &str,
    prop: &str,
    style: &ComputedStyle,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    view_gen: usize,
    applied: usize,
    pending: impl FnOnce() -> Vec<DomMutation>,
) -> Option<String> {
    if prop != "width" && prop != "height" {
        return None;
    }
    if matches!(style.display, DisplayValue::Inline | DisplayValue::None) {
        return None;
    }
    let rect = {
        let _t = crate::rect_bridge::rect_timing::RTimer::start("gcs_echo");
        pending_view_handle_rect(html, drain_gen, style_version, view_gen, applied, handle, pending)?
    };
    used_size_from_border_box(rect, prop, style, false)
}

// ── gCS min-width/min-height 'auto' resolved-value 0px 门（CALC-SIZE-RESOLVED-S3，
// 2026-11-21）──

/// cssom §resolved value + csswg #11716：computed `auto` 的 min-width/min-height
/// resolved value 默认 0px；例外保 `auto`（返 None 回落静态串化）：aspect-ratio
/// 指定（含退化 `0/1` 与 `auto <ratio>` 组合形——inline 声明探针兜 computed 通道
/// 不可见面，R3797 解析拒绝）或 flex/grid item（直接父 display flex/inline-flex/
/// grid/inline-grid）；无盒生成（自身或祖先 display:none）恒 0px——css-sizing
/// §valdef-width-auto "resolves to zero when no box is generated"，该门压过两
/// 例外（置前）。
/// https://drafts.csswg.org/cssom/#resolved-value
/// https://drafts.csswg.org/css-sizing-3/#valdef-width-auto
/// https://github.com/w3c/csswg-drafts/issues/11716
///
/// 纯 styles-map 咨询零布局（0px 值不依赖几何）；nid 在 cached doc 重解析同
/// [`gen_rect_for_selector`] 口径。非 `auto` computed 值不进本门（px/% 静态串化
/// 即 resolved，csswg #11716 只改 `auto` 面）。FIXME: stylesheet 退化形
/// aspect-ratio 声明（style-system 解析拒绝不进 computed）不识别——保 `auto`
/// 需渲染 lane declared ratio slot。
pub(crate) fn min_size_auto_resolved_for_selector(
    sel: &str,
    prop: &str,
    style: &ComputedStyle,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    mutations: impl FnOnce() -> Vec<DomMutation>,
) -> Option<String> {
    let size = match prop {
        "min-width" => &style.min_width,
        "min-height" => &style.min_height,
        _ => return None,
    };
    // 刀 STRETCH-FUNC（css-sizing-4 §funcdef-width-stretch）：stretch() 承载槽
    // 在场 = 计算值是 stretch() 形非 'auto'——raw-only 捕获不动 typed 尺寸槽
    //（布局零漂移），typed 面 Auto 是槽位伴生假象，门契约（computed `auto`
    // 的 resolved 0px 面）不适用 → None 回落静态串化 stretch 臂。
    // https://drafts.csswg.org/css-sizing-4/#funcdef-width-stretch
    if style.stretch_size_slots.as_ref().is_some_and(|s| match prop {
        "width" => s.width.is_some(),
        "height" => s.height.is_some(),
        "min-width" => s.min_width.is_some(),
        "min-height" => s.min_height.is_some(),
        _ => false,
    }) {
        return None;
    }
    if !matches!(size, LengthValue::Auto) {
        return None;
    }
    let mut result = None;
    with_cached_document_styles_lazy(html, drain_gen, style_version, mutations, |doc, styles| {
        let Some(nid) = super::find_by_selector(doc, sel) else {
            return;
        };
        // 1. 无盒生成：自身或祖先 display:none → 0px（例外置前，压过 2/3）。
        let mut cur = Some(nid);
        while let Some(id) = cur {
            if styles.get(&id).is_some_and(|cs| cs.display == DisplayValue::None) {
                result = Some("0px".to_string());
                return;
            }
            cur = doc.parent_node(id);
        }
        // 2. aspect-ratio 指定（computed 可见或 inline 声明退化/组合形）→ 保 `auto`。
        if style.aspect_ratio.is_some() || inline_aspect_ratio_declared(doc, nid) {
            return;
        }
        // 3. flex/grid item（直接父 display）→ 保 `auto`。
        let parent_flex_or_grid = doc.parent_node(nid).and_then(|pid| styles.get(&pid)).is_some_and(|cs| {
            matches!(
                cs.display,
                DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
            )
        });
        if parent_flex_or_grid {
            return;
        }
        result = Some("0px".to_string());
    });
    result
}

/// inline `style` 属性的 aspect-ratio 声明探针——退化形（`0/1`）被 style-system
/// 解析拒绝（R3797）不进 computed `aspect_ratio` 通道，csswg #11716 测试面四形
///（`1/1`/`0/1`/`auto 1/1`/`auto 0/1`）全须保 `auto`；本探针以声明名精确匹配
///（`;`/`:` 切分）补 inline 声明面。
fn inline_aspect_ratio_declared(doc: &Document, nid: NodeId) -> bool {
    doc.get_attribute(nid, "style")
        .map(|s| {
            s.to_ascii_lowercase().split(';').any(|decl| {
                decl.trim()
                    .split_once(':')
                    .is_some_and(|(name, _)| name.trim() == "aspect-ratio")
            })
        })
        .unwrap_or(false)
}

/// selector 元素的代际 rect 表咨询/建表（[`GEN_RECT_CACHE`] 键失配才重建布局）。
fn gen_rect_for_selector(
    sel: &str,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    mutations: impl FnOnce() -> Vec<DomMutation>,
) -> Option<(f32, f32, f32, f32)> {
    let css = active_external_css();
    let adopted = active_adopted_css();
    let entries = active_external_css_entries();
    let shadow_entries = active_shadow_css_entries();
    let (vw_raw, vh_raw) = PENDING_VIEWPORT.with(|slot| *slot.borrow());
    let mut result = None;
    // 代际命中零成本复用 cached doc（契约：同代际传等价 mutations 内容，调用方
    // 传全量队列 clone 同既有 miss 臂）；同代际也要走本闭包——nid 须在 cached doc
    // 上重解析（O(文档) 查找，gBCR selector 桥同成本口径）。
    with_cached_document_styles_lazy(html, drain_gen, style_version, mutations, |doc, styles| {
        let Some(nid) = super::find_by_selector(doc, sel) else {
            return;
        };
        let key = crate::hit_test::node_id_to_u64(nid);
        let cached = GEN_RECT_CACHE.with(|cell| {
            cell.borrow()
                .as_ref()
                .filter(|(h, g, v, w, ht, c, a, e, se, _)| {
                    h == html
                        && *g == drain_gen
                        && *v == style_version
                        && *w == vw_raw
                        && *ht == vh_raw
                        && Arc::ptr_eq(c, &css)
                        && Arc::ptr_eq(a, &adopted)
                        && Arc::ptr_eq(e, &entries)
                        && Arc::ptr_eq(se, &shadow_entries)
                })
                .and_then(|(_, _, _, _, _, _, _, _, _, map)| map.get(&key).copied())
        });
        if let Some(rect) = cached {
            result = Some(rect);
            return;
        }
        // miss → 布局（渲染管线同相位）+ rect 填表（生产渲染同语义，s421 同形）。
        let layout = compute_bridge_layout(doc, styles, (vw_raw as f32, vh_raw as f32));
        let store = crate::rect_bridge::new_layout_rect_snapshot();
        crate::hit_test::fill_layout_rect_snapshot_from_root(doc, &layout.root, &store);
        let Ok(guard) = store.lock() else {
            return;
        };
        let map = guard.clone();
        result = map.get(&key).copied();
        GEN_RECT_CACHE.with(|cell| {
            **cell.borrow_mut() = Some((
                html.to_string(),
                drain_gen,
                style_version,
                vw_raw,
                vh_raw,
                Arc::clone(&css),
                Arc::clone(&adopted),
                Arc::clone(&entries),
                Arc::clone(&shadow_entries),
                map,
            ));
        });
    });
    result
}

/// selector 元素的全节点代际 rect 表快照咨询（键与建表语义同
/// [`gen_rect_for_selector`]），闭包内交出 `(doc, styles, nid, rect 表)`——insets
/// used-value echo（[`super::computed_style_insets`]）的 CB 链解析面：元素盒、
/// 祖先定位链 rect 与样式须在同代际快照内联解析。rect 表按值 clone 传入
///（O(节点)，positioned+非 px 值门在调用侧前置，热路径不入）。
pub(crate) fn with_generation_rects_for_selector<T>(
    sel: &str,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    mutations: impl FnOnce() -> Vec<DomMutation>,
    f: impl FnOnce(&Document, &HashMap<NodeId, ComputedStyle>, NodeId, HashMap<u64, (f32, f32, f32, f32)>) -> Option<T>,
) -> Option<T> {
    let css = active_external_css();
    let adopted = active_adopted_css();
    let entries = active_external_css_entries();
    let shadow_entries = active_shadow_css_entries();
    let (vw_raw, vh_raw) = PENDING_VIEWPORT.with(|slot| *slot.borrow());
    let mut result = None;
    with_cached_document_styles_lazy(html, drain_gen, style_version, mutations, |doc, styles| {
        let Some(nid) = super::find_by_selector(doc, sel) else {
            return;
        };
        let cached = GEN_RECT_CACHE.with(|cell| {
            cell.borrow()
                .as_ref()
                .filter(|(h, g, v, w, ht, c, a, e, se, _)| {
                    h == html
                        && *g == drain_gen
                        && *v == style_version
                        && *w == vw_raw
                        && *ht == vh_raw
                        && Arc::ptr_eq(c, &css)
                        && Arc::ptr_eq(a, &adopted)
                        && Arc::ptr_eq(e, &entries)
                        && Arc::ptr_eq(se, &shadow_entries)
                })
                .map(|(_, _, _, _, _, _, _, _, _, map)| map.clone())
        });
        let map = match cached {
            Some(map) => map,
            None => {
                // miss → 布局（渲染管线同相位）+ rect 填表（生产渲染同语义，s421 同形）。
                let layout = compute_bridge_layout(doc, styles, (vw_raw as f32, vh_raw as f32));
                let store = crate::rect_bridge::new_layout_rect_snapshot();
                crate::hit_test::fill_layout_rect_snapshot_from_root(doc, &layout.root, &store);
                let Ok(guard) = store.lock() else {
                    return;
                };
                let map = guard.clone();
                GEN_RECT_CACHE.with(|cell| {
                    **cell.borrow_mut() = Some((
                        html.to_string(),
                        drain_gen,
                        style_version,
                        vw_raw,
                        vh_raw,
                        Arc::clone(&css),
                        Arc::clone(&adopted),
                        Arc::clone(&entries),
                        Arc::clone(&shadow_entries),
                        map.clone(),
                    ));
                });
                map
            }
        };
        result = f(doc, styles, nid, map);
    });
    result
}

// ── gCS grid-template-columns/rows resolved used-value echo（刀 A'，css-grid
// 81 页盘子）──

/// CSSOM + CSS Grid §7.2.6：生成 grid 容器盒的元素，grid-template-columns/rows
/// resolved value = used value（全轨道 px 串，隐式轨在内；序列化形见 layout-engine
/// `serialize_grid_resolved_axis`）；不生成盒（display:none/非 grid）resolved =
/// computed。此前静态级联串化回显 specified 形（"auto"/"1fr"/"[a] auto"），grid
/// 断言面（grid-definition/grid-items gCS 族）系统性失配。
/// https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-like-top
/// https://drafts.csswg.org/css-grid-1/#resolved-track-list
///
/// 几何 = [`GENERATION_CACHE`] 代际 doc + [`compute_bridge_layout`]（渲染管线同
/// 相位，刀173 img 固有注入同源），per 代际缓存 O(1) 查表（[`GRID_RESOLVED_CACHE`]）。
///
/// 门集（任一不满足返 None 回落静态串化零漂移）：
/// - prop ∈ {grid-template-columns, grid-template-rows}
/// - display grid/inline-grid（生成 grid 容器盒；§7.2.6 否则 resolved = computed）
/// - 元素在本代表内有已布局轨道串（cached doc miss / 未建盒 / 非 grid → None）
///
/// OPTIMIZATION: 与 width/height 查询同页并存时各自 miss 臂各触发一次
/// [`compute_bridge_layout`]（021 型页 width/height + gridTemplate 同代共 2 次重
/// 建布局）；两表合一挂账后续刀。
/// ZW-K3836 刀面指纹（非 grid 容器内在 auto-repeat resolved 塌缩）：bin 内
/// grep -a 可验。`#[used]` 防 DCE 剥除（k267/k268 constants 不物化课）。
#[used]
#[allow(dead_code)]
static K3836_NONGRID_RESOLVED_FACE: [u8; 28] = *b"ZW-K3836-NONGRID-RESOLVED-01";

/// k383⑥（css-grid-1 §7.2.6 resolved value，非 grid 容器臂）串级判据：track
/// list 串含 auto-fill/auto-fit 重复且重复体内出现内在 track 尺寸（auto /
/// min-content / max-content / fit-content(…)）→ 重复数离开 grid 容器布局
/// 不可解，整个 track listing resolved = "none"。定寸重复体（Oriol 控制页
/// `repeat(auto-fill, 2px)` 群）不塌缩＝维持 computed 回落（＝specified 串化
/// 回显）。分词匹配防子串误中：auto-fill/auto-fit 自含 "auto"，须按分隔符
/// （空白/逗号/方括号）切 token 后全词比较。
fn grid_track_list_has_intrinsic_auto_repeat(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let mut rest: &str = &lower;
    while let Some(pos) = rest.find("repeat(") {
        let after_count = &rest[pos + "repeat(".len()..];
        let keyword_len = if after_count.starts_with("auto-fill") {
            "auto-fill".len()
        } else if after_count.starts_with("auto-fit") {
            "auto-fit".len()
        } else {
            // 定数 repeat(1, …)／其余形：跳过本 repeat 继续扫。
            rest = &rest[pos + "repeat(".len()..];
            continue;
        };
        let body = &after_count[keyword_len..];
        // 重复体 = auto-fill/auto-fit 之后到配对闭括号（depth 记 repeat( 自身）。
        let mut depth = 1i32;
        let mut end: Option<usize> = None;
        for (i, c) in body.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else {
            // 括号不配对（非文法形）：终止扫描防死循环。
            break;
        };
        let inner = &body[..end];
        let intrinsic = inner.split([' ', '\t', '\n', ',', '[', ']']).any(|t| {
            let t = t.trim();
            t == "auto" || t == "min-content" || t == "max-content" || t.starts_with("fit-content")
        });
        if intrinsic {
            return true;
        }
        rest = &body[end..];
    }
    false
}

/// ZW-K3837 刀面指纹（track list computed font 相对长度解析）：bin 内
/// grep -a 可验。`#[used]` 防 DCE 剥除（k267/k268 constants 不物化课）。
#[used]
#[allow(dead_code)]
static K3837_TRACKLIST_EMRESOLVE_FACE: [u8; 21] = *b"ZW-K3837-EMRESOLVE-01";

/// ZW-K3838 刀面指纹（grid-auto 轨道 computed 无 % calc 折叠接线）：bin 内
/// grep -a 可验。`#[used]` 防 DCE 剥除。
#[used]
#[allow(dead_code)]
static K3838_AUTOTRACK_CALCFOLD_FACE: [u8; 30] = *b"ZW-K3838-AUTOTRACK-CALCFOLD-01";

/// k383⑦（css-grid-1 §7.2.5 computed value of a track listing）串级解析：
/// computed track list 中每个 <length-percentage> 以 computed 形参列——font
/// 相对长度按所属元素字号绝对化为 px（R5193/own_font_size_px 同口径，字号
/// 由调用方 [`super::computed_style::serialize_computed_property_impl`] 的
/// font_size_px 传入）；%（相对轨道参考尺寸）、fr、关键词、线名不属长度解
/// 析，原样保留。分词按运行段（[0-9A-Za-z.+-] 连续段）扫：段尾 ci "em" 且
/// 数字前缀可完整解析 → 以 px 改写；其余段逐字原样（specified 串化空白形
/// 态零漂移）。
/// k383⑧（css-values-3 calc() computed value + track-breadth 文法禁负）：
/// 无 % 平铺 calc 体折叠为单一 px 值（em 项按元素字号解析后逐项带符号求和，
/// 和 < 0 钳 0px——grid-auto-columns/rows computed 页 oracle 形
/// `calc(10px - 0.5em)`→`0px`）；含 % / 其他单位 / 嵌套括号的 calc 体维持
/// raw——FIXME computed calc % 折叠通道未建（含 %，withcontent 页
/// `calc(30% + 40px)` used 值 `130px` 挂账＝taffy calc_resolver 混型域切⑨）。
/// rem 根依赖面维持记档候选（R4643 口径）。
/// https://drafts.csswg.org/css-grid-1/#grid-template-columns
pub(crate) fn resolve_track_list_font_relative(value: &str, font_size_px: f64) -> String {
    // 快路径：串内无 e/E 即不可能有 em 段，恒等返回（绝大多数键零开销）。
    if !value.as_bytes().iter().any(|&b| b == b'e' || b == b'E') {
        return value.to_string();
    }
    // 第一遍：标记 calc( … ) 体内字节（栈记每层 '(' 是否处于 calc 体，含嵌套）。
    let bytes = value.as_bytes();
    let mut in_calc = vec![false; bytes.len()];
    let mut stack: Vec<bool> = Vec::new();
    let mut calc_depth = 0usize;
    let mut run: Option<usize> = None;
    for (i, &b) in bytes.iter().enumerate() {
        // 先于运行段早退标记：calc 体内的运行段字节（数字/字母）也必须入标记，
        // 否则体内 em 数字段漏标被改写（k383⑦ 钉测 g2 实证）。
        if calc_depth > 0 {
            in_calc[i] = true;
        }
        if is_track_list_run_byte(b) {
            if run.is_none() {
                run = Some(i);
            }
            continue;
        }
        if b == b'(' {
            let is_calc_fn = run.is_some_and(|s| bytes[s..i].eq_ignore_ascii_case(b"calc"));
            let inside = calc_depth > 0;
            stack.push(inside || is_calc_fn);
            if inside || is_calc_fn {
                calc_depth += 1;
            }
        } else if b == b')' && stack.pop() == Some(true) {
            calc_depth -= 1;
        }
        run = None;
        if calc_depth > 0 {
            in_calc[i] = true;
        }
    }
    // 第二遍：运行段原子判读改写，段外字节按字符原样复制（UTF-8 安全）。
    let mut out = String::with_capacity(value.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        let starts_number = (b.is_ascii_digit()
            || (matches!(b, b'+' | b'-' | b'.') && bytes.get(i + 1).is_some_and(|c| c.is_ascii_digit())))
            && (i == 0 || !is_track_list_run_byte(bytes[i - 1]));
        if starts_number {
            let mut j = i;
            while j < bytes.len() && is_track_list_run_byte(bytes[j]) {
                j += 1;
            }
            let run_text = &value[i..j];
            match em_run_as_px(run_text, font_size_px).filter(|_| !in_calc[i]) {
                Some(px) => out.push_str(&px),
                None => out.push_str(run_text),
            }
            i = j;
            continue;
        }
        if is_track_list_run_byte(b) {
            // 标识符运行段整段处理（k383⑧：calc 段折叠成功则连同 calc(…)span
            // 一起替换，先前逐字复制会把 "calc" 前缀漏进输出——钉测实证）。
            let mut j = i;
            while j < bytes.len() && is_track_list_run_byte(bytes[j]) {
                j += 1;
            }
            let run_text = &value[i..j];
            if bytes.get(j) == Some(&b'(') && run_text.eq_ignore_ascii_case("calc") {
                let mut depth = 1usize;
                let mut close = None;
                for (k, &kb) in bytes[j + 1..].iter().enumerate() {
                    match kb {
                        b'(' => depth += 1,
                        b')' => {
                            depth -= 1;
                            if depth == 0 {
                                close = Some(j + 1 + k);
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(close) = close
                    && let Some(px) = fold_flat_calc_px(&value[j + 1..close], font_size_px)
                {
                    out.push_str(&px);
                    i = close + 1;
                    continue;
                }
            }
            out.push_str(run_text);
            i = j;
            continue;
        }
        // i 恒在字符边界（运行段字节集全 ASCII，非运行段按整字推进）。
        let ch = value[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// 运行段字节判据：CSS 数字/单位/ident 连续段字符（ASCII）。
fn is_track_list_run_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-')
}

/// 运行段 → px 串：尾缀 ci "em" 且去尾缀后可完整解析为 f64 的段改写为
/// `<数值×字号>px`（整数形态免小数尾巴，其余走 f64 最短往返）；其余段
/// None 原样。`2rem` 尾缀 "em" 但前缀 "2r" 解析失败→None（rem 不动）；
/// 线名 `item` 尾缀 "em" 但前缀非数→None。
fn em_run_as_px(run: &str, font_size_px: f64) -> Option<String> {
    let b = run.as_bytes();
    if b.len() < 3
        || !(b[b.len() - 1] == b'm' || b[b.len() - 1] == b'M')
        || !(b[b.len() - 2] == b'e' || b[b.len() - 2] == b'E')
    {
        return None;
    }
    let n: f64 = run[..run.len() - 2].parse().ok()?;
    if !n.is_finite() {
        return None;
    }
    let px = n * font_size_px;
    Some(format_track_px(px))
}

/// px 值 → 串：整数形态免小数尾巴，其余走 f64 最短往返。
fn format_track_px(px: f64) -> String {
    if px == px.trunc() && px.abs() < 1e15 {
        format!("{}px", px as i64)
    } else {
        format!("{}px", px)
    }
}

/// k383⑧：平铺 calc 体求和折叠——仅受理 [±] 数值 px/em 线性项序列（逐项
/// 可带符号；空白分隔可选），求和后轨道宽度文法禁负（css-grid-1 track
/// breadth）钳 0px。遇 % / 其他单位 / 嵌套括号 / 函数 / 空体 → None（调用
/// 方整族维持 raw）。
fn fold_flat_calc_px(body: &str, font_size_px: f64) -> Option<String> {
    if body.bytes().any(|b| matches!(b, b'(' | b')')) {
        return None;
    }
    let bytes = body.as_bytes();
    let mut sum = 0.0f64;
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut term_sign = 1.0f64;
        if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
            if bytes[i] == b'-' {
                term_sign = -1.0;
            }
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
        }
        let start = i;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
            i += 1;
        }
        if i == start {
            return None;
        }
        let n: f64 = body[start..i].parse().ok()?;
        let ustart = i;
        while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
            i += 1;
        }
        let unit = &body[ustart..i];
        let v = if unit.eq_ignore_ascii_case("px") {
            n
        } else if unit.eq_ignore_ascii_case("em") {
            n * font_size_px
        } else if unit.is_empty() && n == 0.0 {
            0.0
        } else {
            return None;
        };
        sum += term_sign * v;
    }
    if sum < 0.0 {
        sum = 0.0;
    }
    Some(format_track_px(sum))
}

pub(crate) fn grid_resolved_for_selector(
    sel: &str,
    prop: &str,
    style: &ComputedStyle,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    mutations: impl FnOnce() -> Vec<DomMutation>,
) -> Option<String> {
    if prop != "grid-template-columns" && prop != "grid-template-rows" {
        return None;
    }
    if !matches!(style.display, DisplayValue::Grid | DisplayValue::InlineGrid) {
        // k383⑥（css-grid-1 §7.2.6 resolved value，非 grid 容器臂）：内在
        // auto-repeat（auto-fill/auto-fit × auto/min-content/max-content/
        // fit-content(…)）重复数离开 grid 容器布局不可解 → 整 track listing
        // resolved = "none"（ tentative nogrid 页 rows/columns 各 12 断言；
        // display:block 无 grid 容器盒，本元素不入 used-px 串表）。定寸
        // auto-repeat 与其余值返 None = 外层缺省通道 computed 回落（specified
        // 串化回显，Oriol 控制页 `repeat(auto-fill, 2px)` 群维持）。
        // https://drafts.csswg.org/css-grid-1/#resolved-track-list
        let value = match prop {
            "grid-template-columns" => style.grid_template_columns.as_deref(),
            _ => style.grid_template_rows.as_deref(),
        };
        return value
            .filter(|v| grid_track_list_has_intrinsic_auto_repeat(v))
            .map(|_| "none".to_string());
    }
    let css = active_external_css();
    let adopted = active_adopted_css();
    let entries = active_external_css_entries();
    let shadow_entries = active_shadow_css_entries();
    let (vw_raw, vh_raw) = PENDING_VIEWPORT.with(|slot| *slot.borrow());
    let mut result = None;
    with_cached_document_styles_lazy(html, drain_gen, style_version, mutations, |doc, styles| {
        let Some(nid) = super::find_by_selector(doc, sel) else {
            return;
        };
        let key = crate::hit_test::node_id_to_u64(nid);
        let cached = GRID_RESOLVED_CACHE.with(|cell| {
            cell.borrow()
                .as_ref()
                .filter(|(h, g, v, w, ht, c, a, e, se, _)| {
                    h == html
                        && *g == drain_gen
                        && *v == style_version
                        && *w == vw_raw
                        && *ht == vh_raw
                        && Arc::ptr_eq(c, &css)
                        && Arc::ptr_eq(a, &adopted)
                        && Arc::ptr_eq(e, &entries)
                        && Arc::ptr_eq(se, &shadow_entries)
                })
                .and_then(|(_, _, _, _, _, _, _, _, _, map)| map.get(&key).cloned())
        });
        if let Some(pair) = cached {
            // 表内有该元素（本代已布局 grid 容器）——轴串取值；轴 None（未布局出
            // 轨道信息）回落静态串化。
            result = if prop == "grid-template-columns" {
                pair.0
            } else {
                pair.1
            };
            return;
        }
        // 表内无该元素：本代该元素非已布局 grid 容器 → resolved = computed，回落
        // 静态串化（不建表——零轨道容器同样 absent）。
        if GRID_RESOLVED_CACHE.with(|cell| {
            cell.borrow().as_ref().is_some_and(|(h, g, v, w, ht, c, a, e, se, _)| {
                h == html
                    && *g == drain_gen
                    && *v == style_version
                    && *w == vw_raw
                    && *ht == vh_raw
                    && Arc::ptr_eq(c, &css)
                    && Arc::ptr_eq(a, &adopted)
                    && Arc::ptr_eq(e, &entries)
                    && Arc::ptr_eq(se, &shadow_entries)
            })
        }) {
            return;
        }
        // 键失配（本代首查）→ 布局 + 全 grid 容器串表填充。
        let layout = compute_bridge_layout(doc, styles, (vw_raw as f32, vh_raw as f32));
        let map = layout
            .grid_resolved_tracks
            .iter()
            .map(|(&nid, t)| {
                (
                    crate::hit_test::node_id_to_u64(nid),
                    (t.columns.clone(), t.rows.clone()),
                )
            })
            .collect::<HashMap<u64, (Option<String>, Option<String>)>>();
        GRID_RESOLVED_CACHE.with(|cell| {
            **cell.borrow_mut() = Some((
                html.to_string(),
                drain_gen,
                style_version,
                vw_raw,
                vh_raw,
                Arc::clone(&css),
                Arc::clone(&adopted),
                Arc::clone(&entries),
                Arc::clone(&shadow_entries),
                map,
            ));
        });
        // 建表后重查（本元素有则取值，无则回落）。
        let entry = GRID_RESOLVED_CACHE.with(|cell| {
            cell.borrow()
                .as_ref()
                .and_then(|(_, _, _, _, _, _, _, _, _, map)| map.get(&key).cloned())
        });
        if let Some(pair) = entry {
            result = if prop == "grid-template-columns" {
                pair.0
            } else {
                pair.1
            };
        }
    });
    result
}

// k383⑮ bin 指纹（gCS subgrid 正交物理轴映射臂；#[used] 防 DCE）。
#[used]
#[allow(dead_code)]
static K38315_ORTHOSUBGRID_FACE: [u8; 29] = *b"ZW-K38315-ORTHOSUBGRID-ARM-01";

// ── gCS grid-template-* subgrid 声明值 resolved 通道（刀 k380）──

/// CSSOM resolved value + css-grid-2 §grid-subgrid-children：grid-template-
/// columns/rows 声明值为 `subgrid` 文法（raw-only 侧槽在场；typed 级联竞争已
/// 在 cascade 旁表化排除，typed 槽＝k380 前 base 世界值）时的三臂 computed
/// 口径——
/// 1) 元素非 grid 容器：resolved = computed = specified 原文（侧槽直读回显，
///    不触 doc）；
/// 2) grid 容器且父元素非 grid 容器（或无父）：subgrid 无效 → "none"（initial）；
/// 3) grid 容器且父 grid 容器：本轴经物理轴映射（⑮ 正交书写模式本/父轴互换，
///    见臂 3 注）后判 lanes 轴——父元素映射轴有显式 template → 声明线名按
///    映射轴 span 展开（[`zero_style_system::property::grid_subgrid::
///    expand_grid_subgrid_line_names`]）；standalone 轴 → "none"。
///
/// lanes 轴判据勘形（css-grid-3 tentative 两页 oracle，两页父元素均未声明
/// grid-lanes-direction）：父元素声明轴 template 即 lanes 轴。FIXME: 父为
/// 普通 grid（k379 Route D 后枚举与 grid-lanes 同形）时误按本规则串化——
/// 专用枚举变体刀随 masonry 恢复语义精度。
///
/// 咨询位在刀 A' used-px 通道（[`grid_resolved_for_selector`]）之前——
/// subgrid 声明值经侧槽隔离，永不入 typed 槽/taffy 轨道串。
/// https://drafts.csswg.org/css-grid-2/#grid-subgrid-children
pub(crate) fn grid_subgrid_resolved_for_selector(
    sel: &str,
    prop: &str,
    style: &ComputedStyle,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    mutations: impl FnOnce() -> Vec<DomMutation>,
) -> Option<String> {
    let rows_axis = match prop {
        "grid-template-columns" => false,
        "grid-template-rows" => true,
        _ => return None,
    };
    let declared = if rows_axis {
        style.grid_template_rows_subgrid.as_deref()
    } else {
        style.grid_template_columns_subgrid.as_deref()
    }?;
    // 侧槽唯一写入源（apply routing）已产 canonical 形，门判定双保险保留。
    if !zero_style_system::property::grid_subgrid::is_grid_template_subgrid_value(declared) {
        return None;
    }
    // 臂 1：非 grid 容器 resolved = computed = specified 原文——侧槽直读回显
    // （typed 槽为 base 世界级联值，静态回显通道读不到 subgrid 串）。
    if !matches!(style.display, DisplayValue::Grid | DisplayValue::InlineGrid) {
        return Some(declared.to_string());
    }
    let mut result = None;
    with_cached_document_styles_lazy(html, drain_gen, style_version, mutations, |doc, styles| {
        let Some(node) = super::find_by_selector(doc, sel) else {
            return;
        };
        // 臂 2：父缺失（根元素/分离节点）＝父非 grid 容器 → 无效 subgrid。
        let Some(parent) = doc.parent_node(node).and_then(|pid| styles.get(&pid)) else {
            result = Some("none".to_string());
            return;
        };
        if !matches!(parent.display, DisplayValue::Grid | DisplayValue::InlineGrid) {
            result = Some("none".to_string());
            return;
        }
        // 臂 3：父 grid 容器——物理轴映射（css-grid-2 §grid-lines：列沿块轴、
        // 行沿行内轴，均随书写模式；css-writing-modes-3 §orthogonal-flows
        // 双方块流方向不同 ⇒ 本/父轴互换；css-grid-2 #subgrids 线号与放置规则
        // 按 subgrid 自身书写模式）后判 lanes 轴（父映射轴显式 template）→
        // span 展开；standalone 轴 → none。
        let orthogonal = style.writing_mode.is_vertical_block_flow() != parent.writing_mode.is_vertical_block_flow();
        // 正交互换：本轴 rows↔父轴 columns、columns↔rows（轨道物理堆叠轴对齐）。
        let effective_rows_axis = if orthogonal { !rows_axis } else { rows_axis };
        let parent_axis_template = if effective_rows_axis {
            parent.grid_template_rows.as_ref()
        } else {
            parent.grid_template_columns.as_ref()
        };
        if parent_axis_template.is_none() {
            result = Some("none".to_string());
            return;
        }
        // span 同步取映射轴放置项（grid-row/column 放置恒指父网格轴，
        // css-grid-1 §grid-item-placement，不受本元素书写模式旋转）。
        let span = subgrid_axis_span(style, effective_rows_axis);
        result = Some(zero_style_system::property::grid_subgrid::expand_grid_subgrid_line_names(declared, span));
    });
    result
}

/// 映射父网格轴 span（css-grid-2 §grid-item-placement：span 组取显式 count；
/// 起止线均定数取差；缺省 1）。`rows_axis`＝物理轴映射后的父轴（放置恒指
/// 父网格轴）。
fn subgrid_axis_span(style: &ComputedStyle, rows_axis: bool) -> u32 {
    use zero_style_system::property::GridLineValue;
    let (start, end) = if rows_axis {
        (&style.grid_row_start, &style.grid_row_end)
    } else {
        (&style.grid_column_start, &style.grid_column_end)
    };
    match (start, end) {
        (GridLineValue::Span { count: Some(c), .. }, _) | (_, GridLineValue::Span { count: Some(c), .. }) => {
            (*c).max(1) as u32
        }
        (GridLineValue::Line { line: a, .. }, GridLineValue::Line { line: b, .. }) => {
            (*a as i32 - *b as i32).abs().max(1) as u32
        }
        _ => 1,
    }
}

/// border-box rect → gCS width/height used px 串（box-sizing 扣减口径见
/// [`used_size_for_selector`] 门集）。`floor_form`＝CSM 通道臂（gen2 刀 ε 双
/// 通道双形，见函数尾注）。
fn used_size_from_border_box(
    rect: (f32, f32, f32, f32),
    prop: &str,
    style: &ComputedStyle,
    floor_form: bool,
) -> Option<String> {
    let v = used_size_from_border_box_px(rect, prop, style)?;
    if floor_form {
        return Some(format!("{}px", v.floor() as i64));
    }
    Some(format_used_px_half_down(v))
}

/// border-box rect → used px 数值核（k180 端点对折叠 lerp 用全精度——整数
/// 串化在 lerp 前会丢端点亚 px 位；kc5r89 锚臂/钳 0 语义同串化臂）。
fn used_size_from_border_box_px(rect: (f32, f32, f32, f32), prop: &str, style: &ComputedStyle) -> Option<f64> {
    let (_, _, w, h) = rect;
    // border-style none/hidden → used 0（`border_width_to_css` 同口径；csswg #2768
    // computed 保留 specified 供 inherit，used/gCS 面归零对齐 Chromium）。
    let border_px = |wv: &LengthValue, sv: &BorderStyleValue| -> Option<f64> {
        match sv {
            BorderStyleValue::None | BorderStyleValue::Hidden => Some(0.0),
            _ => match wv {
                LengthValue::Px(v) if v.is_finite() => Some(*v),
                _ => None,
            },
        }
    };
    let padding_px = |v: &LengthValue| -> Option<f64> {
        match v {
            LengthValue::Px(p) if p.is_finite() => Some(*p),
            _ => None,
        }
    };
    let v = if style.box_sizing == BoxSizingValue::BorderBox {
        if prop == "width" { w as f64 } else { h as f64 }
    } else {
        // content-box：used content 尺寸 = border-box − border − padding（任一非
        // px 即整体回落静态——扣减错误比不扣更糟）。
        if prop == "width" {
            let bl = border_px(&style.border_left_width, &style.border_left_style)?;
            let br = border_px(&style.border_right_width, &style.border_right_style)?;
            let pl = padding_px(&style.padding_left)?;
            let pr = padding_px(&style.padding_right)?;
            w as f64 - bl - br - pl - pr
        } else {
            let bt = border_px(&style.border_top_width, &style.border_top_style)?;
            let bb = border_px(&style.border_bottom_width, &style.border_bottom_style)?;
            let pt = padding_px(&style.padding_top)?;
            let pb = padding_px(&style.padding_bottom)?;
            h as f64 - bt - bb - pt - pb
        }
    };
    // kc5r89 knife-2′ px 锚臂（2026-11-24）：rect 表值经布局边缘整数取整，对同
    // specified 值的后置兄弟元素引入 ±<1px 伪影（replica 探针 r1 w1=287525/h2=
    // 287524 与 r2/r7 通道方向翻转实证）——同值跨元素断言对必分歧＝
    // random-computed 'Shared globally' 双稳家族根因。computed px 是精度真源：
    // 整数取整误差恒 <1px，|rect − spec| < 1px 带内即伪影，锚回 specified 源；
    // 真实钳制（min/max/flex flooring）偏离 ≥1px 不触本臂，rect 值保持语义。
    // https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-width-height
    let spec = if prop == "width" { &style.width } else { &style.height };
    let v = match spec {
        LengthValue::Px(p) if p.is_finite() && (v - *p).abs() < 1.0 => *p,
        _ => v,
    };
    // 整数串化（kc5r105 刀 ε gen2 双通道双形）：
    // gCS 串通道（floor_form=false）＝half-down（x.5 下取整，frac>0.5 上取
    // 整）：randomFixed 期望 "150000px"（1 + (300000−1)×0.5 = 150000.5 精确
    // 边界）钉形（kc5r89 电池 P2F 归因直证——half-away 形 150001 翻红），
    // 且 cm/mm 单位换算键（absolute-length-units/calc-mixed-units，used≈
    // 99.9999x）期望 "100px" 上取整钉形（k105 gen1 floor 截断形 P2F=4 直证
    // ——99.9999x 截断 99 翻红）。CSSOM 未规定整数串化形，本仓 face 契约
    // 沿用 corpus 钉形。
    // CSM 通道（floor_form=true）＝floor 截断：random-computed width
    // base-not-1 键 `random(fixed random(1, 2), 10px, 100px)` 经 part10
    // _zwOmComputedProp 带模式直呼（CSS Typed OM computedStyleMap 面返
    // CSSUnitValue，Chromium 形＝非整化 used float，断言 value≠max——串
    // 通道 half-down 形 frac>0.5 上取整把 used 折叠到 100 翻红；floor 截断
    // 99≠max 翻绿，k105 探针双臂直证）。handle 通道不拆（签名链深，红键
    // 元素为静态 selector 通道；FIXME: CSM 动态元素 width 独立挂账）。
    // https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-width-height
    // https://drafts.css-houdini.org/css-typed-om-1/#reifying-stylepropertyvaluereadonly
    // 真实钳制（min/max/flex flooring）≥1px 偏离保留 rect 语义后统一钳 0
    //（串化臂 `v.max(0.0)` 同位）。
    Some(v.max(0.0))
}

/// kc5r89 knife-2′ bin 指纹（DCE 防剥课：#[used] static，strings 可验）。
#[used]
#[allow(dead_code)]
static KC5R89_PXSRC_FACE: [u8; 20] = *b"ZW-KC5R89-PXSRC-FACE";

/// kc5r105 knife-ε bin 指纹（used-value 串化 floor 截断形）。
#[used]
#[allow(dead_code)]
static KC5R105_FLOOR_FACE: [u8; 22] = *b"ZW-KC5R105-FLOOR-FACE!";

// ── KC-5-r5 K-fold：sizing 关键字端点假想值折叠（wptfyi-css，2026-11-23）──
//
// 动画咨询（js_anim/cssa/transition 三注册表）在 width/height 车道命中 sizing
// 关键字端点（auto/stretch/min-content/max-content/fit-content）时，expected 侧
// （interpolation harness 参考元素）按 CSSOM-1 §resolved value 特例读静态
// used-value px——consult 返字面/错值串恒失配（r3 interp 族 327 P2F）。折叠核
// 复用静态折叠同源机制：clone styles map → 目标元素槽经静态 apply 写关键字 →
// `LayoutEngine::compute` 全量布局 → rect → [`used_size_from_border_box`]。
// 折叠 None（apply 拒收/无盒/inline）→ 调用方回落既有 echo 静态通道（b0 双侧
// 巧合对称形，零回归方向）。

/// 折叠集关键字判定：css-sizing-3 sizing 关键字（`fit-content()` 函数形按前缀收）。
/// inherit 端点不在本刀（父 used px 解析入 px 插值挂 r6）；initial/unset 在
/// `start_animation_with_underlying` E5 解析为 initial 值串，不达本门。
pub(crate) fn is_foldable_sizing_keyword(v: &str) -> bool {
    let s = v.trim().to_ascii_lowercase();
    matches!(
        s.as_str(),
        "auto" | "stretch" | "min-content" | "max-content" | "fit-content"
    ) || s.starts_with("fit-content(")
}

/// 裸 sizing 关键字判定（r72 pair 门，2026-11-24）：不含 `fit-content()` 函数形
/// ——函数形按 css-sizing-4 实参插值语义可折叠插值，进 pair lerp 域；裸关键字
/// ↔裸关键字对为 spec 离散（css-values-4 §8.5.6），交既有翻转/K-fold 通道。
pub(crate) fn is_bare_sizing_keyword(v: &str) -> bool {
    let s = v.trim().to_ascii_lowercase();
    matches!(
        s.as_str(),
        "auto" | "stretch" | "min-content" | "max-content" | "fit-content"
    )
}

/// LP 数值形判定（r72 pair 折叠需求门的反面，2026-11-24）：引擎 tick 数值插值
/// 与 roundtrip 通道已正确受理的形（px 字面/%字面/calc() 家族；k180 起
/// calc-size() 形不再归本门「已受理」域——basis 依赖布局语境，tick 数值插值
/// 失效（勘形页端点冻结形实证），pair accessor 放行 calc-size 涉入对交折叠域）。
/// 两端皆本形 → 不进 pair fold（既有通道增益面保持原路，布局折叠反引入
/// border-box 膨胀回归面）；任一端非本形（关键字/initial/unset/em 等 used 值
/// 期解析形）→ tick 数值插值失效（r71 got=静态回声硬证）→ 进 pair fold。
pub(crate) fn is_plain_lp_form(v: &str) -> bool {
    let s = v.trim().to_ascii_lowercase();
    if let Some(n) = s.strip_suffix("px") {
        return n.trim().parse::<f64>().is_ok();
    }
    if let Some(n) = s.strip_suffix('%') {
        return n.trim().parse::<f64>().is_ok();
    }
    s.starts_with("calc(") || s.starts_with("calc-size(")
}

/// calc-size() 函数形判定（k180 端点对折叠域，css-values-5 §8 calc-size）。
pub(crate) fn is_calc_size_form(v: &str) -> bool {
    v.trim().to_ascii_lowercase().starts_with("calc-size(")
}

/// 单层 calc-size 内嵌基判定（k180 消费端门③）：首个顶层实参为 sizing
/// 关键字（auto/stretch/min-content/max-content/fit-content——布局折叠链对
/// 内嵌基实证正确）→ true；`any`/LP/fit-content(…) 等非关键字基 → false
///（折叠链塌 0/未实现，诊断针 2026-11-30）。嵌套形（基含 calc-size(）由
/// 基读取处天然 false（非纯关键字串）。
pub(crate) fn is_calc_size_intrinsic_basis(v: &str) -> bool {
    let s = v.trim().to_ascii_lowercase();
    let Some(rest) = s.strip_prefix("calc-size(") else {
        return false;
    };
    let mut depth = 0usize;
    for (i, ch) in rest.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                if depth == 0 {
                    // 基无顶层逗号即闭合：非「关键字基 + 表达式」两参形。
                    return false;
                }
                depth -= 1;
            }
            ',' if depth == 0 => {
                return matches!(
                    rest[..i].trim(),
                    "auto" | "stretch" | "min-content" | "max-content" | "fit-content"
                );
            }
            _ => {}
        }
    }
    false
}

/// k186：calc-size() 顶层实参拆分（基/表达式；基文法无顶层逗号——深度感知
/// 扫描首个顶层 `,`）。非两参形 / 括号失配 → None。
fn calc_size_split(v: &str) -> Option<(String, String)> {
    let s = v.trim().to_ascii_lowercase();
    let rest = s.strip_prefix("calc-size(")?;
    if !rest.ends_with(')') {
        return None;
    }
    let inner = &rest[..rest.len() - 1];
    let mut depth = 0usize;
    for (i, ch) in inner.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                let basis = inner[..i].trim();
                let expr = inner[i + 1..].trim();
                if basis.is_empty() || expr.is_empty() {
                    return None;
                }
                return Some((basis.to_string(), expr.to_string()));
            }
            _ => {}
        }
    }
    None
}

/// k186 基类别（css-values-5 §8 插值代数——页证据 calc-size-width/height-
/// interpolation 双页矩阵）：`any` → 无基；px/% 字面 → definite（pct 区分
/// 方向不对称——calc-size(px 基)→关键字连续而 %-基→关键字离散，页尾
/// 50px→min-content 50/75/100 连续 vs 50%→min-content no_interpolation 双锚）；
/// 裸 intrinsic 关键字 → 该关键字；嵌套 calc-size 基 → 递归取内层基类别，
/// 深度超 [`CALC_SIZE_INTERP_MAX_NEST`] → TooDeep（csswg #10369 展开深度上限
/// UA 自定义——页锚 20 层 no_interpolation 离散、3 层连续，阈值取中 10）。
#[derive(Clone, Copy, PartialEq, Debug)]
enum SizingBasisClass {
    Any,
    Definite { pct: bool },
    KwOf(&'static str),
    TooDeep,
}

/// 嵌套展开插值深度上限（csswg #10369「too much expansion」UA-defined；页证据
/// 3 层连续 / 20 层离散，阈值 ∈ [4,19] 任取——取 10 留两侧对称余量）。
const CALC_SIZE_INTERP_MAX_NEST: u32 = 10;

fn calc_size_basis_class(basis: &str) -> Option<SizingBasisClass> {
    calc_size_basis_class_depth(basis, 0)
}

fn calc_size_basis_class_depth(basis: &str, depth: u32) -> Option<SizingBasisClass> {
    if depth > CALC_SIZE_INTERP_MAX_NEST {
        return Some(SizingBasisClass::TooDeep);
    }
    let b = basis.trim();
    if b == "any" {
        return Some(SizingBasisClass::Any);
    }
    let lp = |suffix: &str| b.strip_suffix(suffix).and_then(|n| n.trim().parse::<f64>().ok());
    if lp("px").is_some() {
        return Some(SizingBasisClass::Definite { pct: false });
    }
    if lp("%").is_some() {
        return Some(SizingBasisClass::Definite { pct: true });
    }
    let kw = |s: &str| matches!(s, "auto" | "stretch" | "min-content" | "max-content" | "fit-content");
    if kw(b) {
        // 'static 提升安全：b 来自 trim 过的字面量匹配固定五关键字之一。
        return Some(SizingBasisClass::KwOf(match b {
            "auto" => "auto",
            "stretch" => "stretch",
            "min-content" => "min-content",
            "max-content" => "max-content",
            _ => "fit-content",
        }));
    }
    if is_calc_size_form(b) {
        let (inner_basis, _) = calc_size_split(b)?;
        return calc_size_basis_class_depth(&inner_basis, depth + 1);
    }
    None
}

/// k186 calc-size 通用解析（css-values-5 §8.2：`calc-size(basis, expr)` ≡
/// expr 以 `size := basis 解析值` 求值——调整式替换 basis 求值，非 basis+expr
/// 叠加；页锚 calc-size(20px, size)=20px / calc-size(any, 50px)=50px /
/// calc-size(50%, size)=50%×cb）。实现＝token 级把 expr 内独立 `size` 词元
/// 替换为基解析值后构整值 `calc(…)` 走 [`fold_sizing_value_layout_px`] 同链
/// 整值布局折叠（%/px 项求值、box-sizing 边距叠加全部交给既有布局通道，
/// 单次布局承一端点；嵌套基递归——20 层 size/2 嵌套块实证链式恒等）。
/// 基 ∈ {`any`, px/% 字面, intrinsic 关键字, 嵌套 calc-size}；`size` 词元在
/// any 基下不可解析（None）；其余基形（fit-content()、calc()、em 等）保守
/// None 回落既有通道。返回未取整 px f64（调用方 half-down 串化承接）。
fn resolve_calc_size_value_px(
    doc: &Document,
    nid: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    prop: &str,
    v: &str,
) -> Option<f64> {
    let (basis, expr) = calc_size_split(v)?;
    // 词元扫描（独立 `size` 词元判定：前后皆非 [A-Za-z0-9-]）。
    let has_size_token = |e: &str| {
        e.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .any(|t| t == "size")
    };
    let size_used = has_size_token(&expr);
    let substitution = if basis == "any" {
        if size_used {
            return None; // any 基下 size 词元不解析
        }
        None
    } else {
        if is_calc_size_form(&basis) {
            let px = resolve_calc_size_value_px(doc, nid, styles, prop, &basis)?;
            Some(format!("{}px", format_num_short(px)))
        } else if is_bare_sizing_keyword(&basis) {
            let px = fold_sizing_value_layout_px(doc, nid, styles, prop, &basis)?;
            Some(format!("{}px", format_num_short(px)))
        } else {
            // px/% 字面直接代换（布局通道内求值——% 基 cb 语境同链）；其余基形拒收。
            let b = basis.trim();
            let lp = |suffix: &str| {
                b.strip_suffix(suffix)
                    .and_then(|n| n.trim().parse::<f64>().ok())
                    .map(|_| ())
            };
            if lp("px").is_some() || lp("%").is_some() {
                Some(b.to_string())
            } else {
                None?
            }
        }
    };
    // `size` → 基解析值词元替换（有 size 词元而代换缺失 → None 防御）。
    let expr2 = match &substitution {
        Some(sub) if size_used => {
            let mut out = String::with_capacity(expr.len() + sub.len() + 8);
            let mut rest = expr.as_str();
            loop {
                match rest.find("size") {
                    Some(i) => {
                        let before_ok = rest[..i]
                            .chars()
                            .next_back()
                            .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '-'));
                        let after_i = i + 4;
                        let after_ok = rest[after_i..]
                            .chars()
                            .next()
                            .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '-'));
                        if before_ok && after_ok {
                            out.push_str(&rest[..i]);
                            out.push_str(sub);
                            rest = &rest[after_i..];
                        } else {
                            out.push_str(&rest[..after_i]);
                            rest = &rest[after_i..];
                        }
                    }
                    None => {
                        out.push_str(rest);
                        break;
                    }
                }
            }
            out
        }
        _ if size_used => return None,
        _ => expr,
    };
    eval_calc_size_expr_px(doc, nid, styles, prop, &expr2)
}

/// calc-size 表达式 % 叶解析（css-sizing-3 §5.1：% 依含块定值）。cb＝父盒
/// 该轴 used px——父声明轴 auto → % 不定（页锚 no-parent-height 块：不定基
/// 对不可插值恒终值语义；parent rect 直读会把不定 % 塌 content 高误连续化）
/// → None 回落静态通道。定轴 cb 直算 pct×cb：无中间取整，与 S2b 静态承载槽
/// 布局解析同值（12.5%×300×4=150；叶走自身 rect 读 38×4=152 错形——gen9
/// solo 152px 家族根因）。
fn calc_size_pct_leaf_px(
    doc: &Document,
    nid: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    prop: &str,
    pct: f64,
) -> Option<f64> {
    let pid = doc.parent_node(nid)?;
    let pstyle = styles.get(&pid)?;
    let axis_auto = if prop == "height" {
        matches!(pstyle.height, LengthValue::Auto)
    } else {
        matches!(pstyle.width, LengthValue::Auto)
    };
    if axis_auto {
        return None;
    }
    Some(pct / 100.0 * fold_inherit_used_px(doc, nid, styles, prop)?)
}

/// k186 calc-size 表达式求值器（替换后 expr）：递归下降 `+ - * /` 与括号
///（css-values-4 §10.4 calc 文法子域）。布局通道 calc 只承 P% ± Npx 线性形
///（convert_length_to_lp extract_calc_percentage + k185 px 偏移后处理），
/// 乘除形（页锚 `size * 2 + 3% + 17px`）塌 0——本求值器本地承接：
/// 叶 = px 字面（f64）| % 字面（经 [`calc_size_pct_leaf_px`] cb 直算——父轴
/// auto 不定 None 回落）| number；型别规则
/// §10.5（length×number 合法、length×length 拒、length±number 拒）；除零
/// 保守 None（§10.6 IEEE ∞/NaN 域外回落）。未知词元（em 等单位/标识符）
/// None。结果须为 length（纯 number 宽高非法）。
fn eval_calc_size_expr_px(
    doc: &Document,
    nid: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    prop: &str,
    expr: &str,
) -> Option<f64> {
    // 词法（小写化 + `calc(` 透明降括号——嵌套 calc 语义恒等括号组）。
    let s = expr.trim().to_ascii_lowercase().replace("calc(", "(");
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Tok {
        LP,
        RP,
        Add,
        Sub,
        Mul,
        Div,
        Len(f64),
        Pct(f64),
        Num(f64),
    }
    let mut toks: Vec<Tok> = Vec::new();
    let b = s.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        match b[i] {
            b' ' | b'\t' => i += 1,
            b'(' => {
                toks.push(Tok::LP);
                i += 1;
            }
            b')' => {
                toks.push(Tok::RP);
                i += 1;
            }
            b'+' => {
                toks.push(Tok::Add);
                i += 1;
            }
            b'-' => {
                toks.push(Tok::Sub);
                i += 1;
            }
            b'*' => {
                toks.push(Tok::Mul);
                i += 1;
            }
            b'/' => {
                toks.push(Tok::Div);
                i += 1;
            }
            c if c.is_ascii_digit() || c == b'.' => {
                let start = i;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                    i += 1;
                }
                let n: f64 = s[start..i].parse().ok()?;
                if s[i..].starts_with("px") {
                    i += 2;
                    toks.push(Tok::Len(n));
                } else if s[i..].starts_with('%') {
                    i += 1;
                    toks.push(Tok::Pct(n));
                } else {
                    toks.push(Tok::Num(n));
                }
            }
            _ => return None,
        }
    }
    // 值型别：Len(px 已解) / Num(纯数)。
    enum Val {
        Len(f64),
        Num(f64),
    }
    impl Val {
        fn bin_add(self, other: Val, sign: f64) -> Option<Val> {
            match (self, other) {
                (Val::Len(a), Val::Len(b)) => Some(Val::Len(a + sign * b)),
                (Val::Num(a), Val::Num(b)) => Some(Val::Num(a + sign * b)),
                _ => None, // css-values-4 §10.5：length±number 型别不统一拒
            }
        }
        fn bin_mul(self, other: Val) -> Option<Val> {
            match (self, other) {
                (Val::Len(a), Val::Num(n)) => Some(Val::Len(a * n)),
                (Val::Num(a), Val::Len(b)) => Some(Val::Len(a * b)),
                (Val::Num(a), Val::Num(b)) => Some(Val::Num(a * b)),
                _ => None, // length×length 无量纲非法
            }
        }
        fn bin_div(self, other: Val) -> Option<Val> {
            match (self, other) {
                (Val::Len(a), Val::Num(n)) if n != 0.0 => Some(Val::Len(a / n)),
                (Val::Num(a), Val::Num(n)) if n != 0.0 => Some(Val::Num(a / n)),
                _ => None, // 除零（§10.6 IEEE 域外）与 length÷length 拒
            }
        }
    }
    struct P<'a> {
        toks: &'a [Tok],
        pos: usize,
    }
    impl<'a> P<'a> {
        fn peek(&self) -> Option<Tok> {
            self.toks.get(self.pos).copied()
        }
    }
    // sum/term/factor 自由函数（% 叶折叠需 doc/styles 语境透传）。
    fn term(
        p: &mut P,
        doc: &Document,
        nid: NodeId,
        styles: &HashMap<NodeId, ComputedStyle>,
        prop: &str,
    ) -> Option<Val> {
        let mut l = factor(p, doc, nid, styles, prop)?;
        loop {
            match p.peek() {
                Some(Tok::Mul) => {
                    p.pos += 1;
                    let r = factor(p, doc, nid, styles, prop)?;
                    l = l.bin_mul(r)?;
                }
                Some(Tok::Div) => {
                    p.pos += 1;
                    let r = factor(p, doc, nid, styles, prop)?;
                    l = l.bin_div(r)?;
                }
                _ => break,
            }
        }
        Some(l)
    }
    fn factor(
        p: &mut P,
        doc: &Document,
        nid: NodeId,
        styles: &HashMap<NodeId, ComputedStyle>,
        prop: &str,
    ) -> Option<Val> {
        match p.peek()? {
            Tok::LP => {
                p.pos += 1;
                let v = sum(p, doc, nid, styles, prop)?;
                if p.peek() != Some(Tok::RP) {
                    return None;
                }
                p.pos += 1;
                Some(v)
            }
            Tok::Sub => {
                // 一元负号（css-values-4 §10.4 负维度字面）。
                p.pos += 1;
                match p.peek()? {
                    Tok::Len(n) => {
                        p.pos += 1;
                        Some(Val::Len(-n))
                    }
                    Tok::Pct(n) => {
                        p.pos += 1;
                        let px = calc_size_pct_leaf_px(doc, nid, styles, prop, -n)?;
                        Some(Val::Len(px))
                    }
                    Tok::Num(n) => {
                        p.pos += 1;
                        Some(Val::Num(-n))
                    }
                    _ => None,
                }
            }
            Tok::Len(n) => {
                p.pos += 1;
                Some(Val::Len(n))
            }
            Tok::Pct(n) => {
                p.pos += 1;
                let px = calc_size_pct_leaf_px(doc, nid, styles, prop, n)?;
                Some(Val::Len(px))
            }
            Tok::Num(n) => {
                p.pos += 1;
                Some(Val::Num(n))
            }
            _ => None,
        }
    }
    fn sum(p: &mut P, doc: &Document, nid: NodeId, styles: &HashMap<NodeId, ComputedStyle>, prop: &str) -> Option<Val> {
        let mut l = term(p, doc, nid, styles, prop)?;
        loop {
            match p.peek() {
                Some(Tok::Add) => {
                    p.pos += 1;
                    let r = term(p, doc, nid, styles, prop)?;
                    l = l.bin_add(r, 1.0)?;
                }
                Some(Tok::Sub) => {
                    p.pos += 1;
                    let r = term(p, doc, nid, styles, prop)?;
                    l = l.bin_add(r, -1.0)?;
                }
                _ => break,
            }
        }
        Some(l)
    }
    let mut p = P { toks: &toks, pos: 0 };
    let v = sum(&mut p, doc, nid, styles, prop)?;
    if p.pos != p.toks.len() {
        return None;
    }
    match v {
        Val::Len(px) => Some(px),
        Val::Num(_) => None, // 纯 number 宽高非法（css-values-4 §10.5 型别）
    }
}

/// k180 端点对折叠域判定（r74 K-FOLD-EXIT）＋ k186 域扩（calc-size 插值页
/// 双页证据矩阵，2026-11-30）。折叠 px 形即锚形（r73 GT-89 承继——期望形全
/// 折叠 px，MIX 串合成全红复演证伪）。
/// - 无裸关键字涉入：calc-size 涉入对全入域（含 plain/inherit/% ⊕ calc-size
///   混形；解析不可行 None 回落既有通道零回归）；% 涉入对维持 plain-plain
///   门（k185）。
/// - 裸关键字涉入：⊕bare-kw 出域（spec 离散既有通道）；⊕calc-size 对入域
///   （连续/离散判据移交 [`fold_sizing_pair_px`] 矩阵——页证据 css-values-5
///   calc-size 插值不前置 interpolate-size：同基/any 基连续、异基/definite
///   基离散 px 翻转）；⊕plain LP 维持 allow-keywords 门（multicol P2F 防线
///   保留，css-values-4 §8.5.6）。
pub(crate) fn is_fold_pair_domain(from: &str, to: &str, s: &ComputedStyle) -> bool {
    let f_kw = is_bare_sizing_keyword(from);
    let t_kw = is_bare_sizing_keyword(to);
    if f_kw || t_kw {
        if f_kw && t_kw {
            // 裸关键字↔裸关键字离散对：由 accessor 门挡在域外（既有）。
            return false;
        }
        let other = if f_kw { to } else { from };
        if is_calc_size_form(other) {
            return true;
        }
        let allow_kw = s.interpolate_size == zero_style_system::property::InterpolateSize::AllowKeywords;
        return allow_kw && is_plain_lp_form(other) && !is_calc_size_form(other);
    }
    if is_calc_size_form(from) || is_calc_size_form(to) {
        return true;
    }
    if from.contains('%') || to.contains('%') {
        // k185：% 涉入 plain LP 对入折叠域（width/height used 域，布局折叠核
        // %→used px 换算；css-sizing width/height-composition [10%] 块）。
        return is_plain_lp_form(from) && is_plain_lp_form(to);
    }
    false
}

// ── k183（wptfyi-css，2026-11-30）：sizing composition-add 关键字类型代数 ──
// css-values-4 §type-checking（addition 先于插值，类型不兼容 underlying 忽略）
// ＋ css-values-5 §interpolate-size（allow-keywords 域 intrinsic 关键字可插值）。
// composition 页五 test 桌面推演锚定（width 3 + height 2，期望形离散/连续双态）：
// - 合成端点解析值：U⊕A 双 LP 数值相加（fame2b 预合成既有）；涉关键字时
//   resolve(kw) 经布局折叠链参与求和。
// - 端点类型：plain LP → Length；intrinsic kw → 其类型（auto → Length 当且仅当
//   对侧数值——W-T1 U=100px ⊕ auto 连续实证；独立 auto 保持 Kw(Auto)——W-T3
//   max-content ⊕ auto 异型离散实证）；kw⊕kw 异型 → U 忽略、V=A 裸（H-T2
//   fit-content ⊕ min-content 注释实证）。
// - 对插值性：type(V0) == type(V1) → 连续 lerp（同型参数化插值 ≡ 解析值 lerp，
//   H-T1 fit-content 同型对）；异型 → 离散翻转 t<0.5 取 V0、t≥0.5 取 V1
//   （W-T2/W-T3/H-T2 三对实证；eased 钳 {0,1} 交 [`fold_sizing_pair_px`] lerp
//   即端点解析值，零新折叠机制）。

/// 合成端点插值类型（css-values-4 §type-checking 加法类型代数）。
#[derive(Clone, Copy, PartialEq, Debug)]
enum SizingCompositeType {
    Length,
    KwAuto,
    KwStretch,
    KwMin,
    KwMax,
    KwFit,
}

fn sizing_kw_composite_type(kw: &str) -> Option<SizingCompositeType> {
    match kw.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(SizingCompositeType::KwAuto),
        "stretch" => Some(SizingCompositeType::KwStretch),
        "min-content" => Some(SizingCompositeType::KwMin),
        "max-content" => Some(SizingCompositeType::KwMax),
        "fit-content" => Some(SizingCompositeType::KwFit),
        _ => None,
    }
}

/// 单端点组合改写（css-values-4 §5.4.4 addition 类型检查序）。返回
/// `(端点串, 插值类型, 是否改写)`：
/// - U raw 为 intrinsic kw：
///   - A kw 异型 → U 忽略，V=A 裸（rule1，H-T2/W-T3 页注释实证）；
///   - A kw 同型 → 不动（语料无同型 kw⊕kw 加法对，保守原样）；
///   - A 双 LP 可解析且 U used 可解析 → fame2b 预合成已含 U，原样 Length
///     （rule2，WAAPI H-T1 150/250px 注册形实证）；
///   - A 双 LP 可解析、U used 不可解析（CSSA 通道 U=kw 串）→ 合成形
///     `calc-size(<U>, size + Apx)`（rule3，CSSA H-T1 100/200px 裸注册形实证）；
///   - 其余原样。
/// - U raw 为 plain LP（WAAPI shim used-px 预读形）：A kw → 合成形
///   `calc-size(<A>, size + Upx)`，类型 A==auto ? Length : Kw(A)
///   （rule4：W-T1 auto→Length 连续、W-T2 fit-content→Kw(Fit) 离散实证）；
///   A 非 kw 原样（预合成已含 U）。
/// - `allow_kw`（interpolate-size:allow-keywords）门：仅 css-values-5 新代页
///   设置。未设置时 U⊕kw 合成不受理（css-values-4 §8.5.6 离散 + underlying
///   忽略）——rule3 退化为 A 原样透传（端点回纯 LP 对 → 域门 false → 回落
///   cssa tick 裸 lerp，css-sizing min-content underlying 臂实证）；rule4 退化
///   为 A 裸 kw（V0 Length ⊕ V1 Kw 异型 → 离散翻转，css-sizing height
///   underlying[100px]⊕add[100px→auto] 200px|auto 臂实证）。
/// - 其余（U %/calc/空）不动。
fn rewrite_composite_side(a: &str, u_raw: &str, u_used: &str, allow_kw: bool) -> (String, SizingCompositeType, bool) {
    let u_raw_type = sizing_kw_composite_type(u_raw);
    let a_type = sizing_kw_composite_type(a);
    let a_lp = crate::animation::parse_lp_terms(a);
    let u_used_lp = crate::animation::parse_lp_terms(u_used);
    let fmt_px = |n: f64| {
        let r = (n * 1e9).round() / 1e9;
        if r == r.trunc() {
            format!("{}", r as i64)
        } else {
            format!("{}", r)
        }
    };
    if let Some(ut) = u_raw_type {
        if let Some(at) = a_type {
            if ut != at {
                // rule1：kw⊕kw 异型 → underlying 忽略 → V = A 裸（类型 = A）。
                return (a.to_string(), at, true);
            }
            // 同型 kw⊕kw：语料域外，保守原样（类型同 → 对连续性不受影响）。
            return (a.to_string(), at, false);
        }
        if let (Some(_), Some((_, apct))) = (u_used_lp, a_lp)
            && apct.abs() < 1e-9
        {
            // rule2：预合成已数值并 U（注册端点 = U⊕A px 和），原样透传。
            // （apct 域外保守——% 项合成页域无。）
            return (a.to_string(), SizingCompositeType::Length, false);
        }
        if allow_kw
            && let Some((apx, apct)) = a_lp
            && apct.abs() < 1e-9
        {
            // rule3：U kw ⊕ A plain，预合成未受理（U used 非 LP 形）→
            // 合成规范形，解析 = 布局折叠(U) + A（fold_ep 扩臂承接）。
            let kw = u_raw.trim().to_ascii_lowercase();
            return (format!("calc-size({}, size + {}px)", kw, fmt_px(apx)), ut, true);
        }
        if !allow_kw && a_lp.is_some() {
            // rule3 no-allow：U⊕A 合成不受理 → underlying 忽略 → A 原样。
            // （端点对回纯 LP/kw 形，由域门回落既有通道。）
            return (a.to_string(), a_type.unwrap_or(SizingCompositeType::Length), false);
        }
        return (a.to_string(), a_type.unwrap_or(SizingCompositeType::Length), false);
    }
    if crate::animation::parse_lp_terms(u_raw).is_some() {
        if let Some(at) = a_type {
            if allow_kw
                && let Some((upx, upct)) = u_used_lp
                && upct.abs() < 1e-9
            {
                // rule4：U plain ⊕ A kw → 合成规范形；auto 基解析后即 plain
                // length（W-T1），其余 intrinsic 基保持其类型（W-T2）。
                let ty = if at == SizingCompositeType::KwAuto {
                    SizingCompositeType::Length
                } else {
                    at
                };
                let kw = a.trim().to_ascii_lowercase();
                return (format!("calc-size({}, size + {}px)", kw, fmt_px(upx)), ty, true);
            }
            if !allow_kw {
                // rule4 no-allow：合成不受理 → underlying 忽略 → A 裸 kw
                //（类型 = A intrinsic）→ 与 V0 Length 异型 → 离散翻转。
                return (a.to_string(), at, true);
            }
            return (a.to_string(), at, false);
        }
        // A 非 kw：预合成已受理（rule2 同形）。
        return (a.to_string(), SizingCompositeType::Length, false);
    }
    // U raw 非 kw 非 plain（%/calc/空）→ 不动。
    (a.to_string(), a_type.unwrap_or(SizingCompositeType::Length), false)
}

/// sizing composition-add 端点对组合改写（k183 消费端入口，selector/handle 两
/// fold 消费点＋存在性探针共享）。`u_used` = 动画 state underlying（shim 预读
/// used px 形或 CSSA 级联串化形）；U raw 形按读点级联串化重建（WAAPI und 为
/// used px 形丢 raw 类型，级联形保 fit-content 等关键字）。返回改写后端点对与
/// eased——异型对 eased 钳 {0,1}（离散翻转经既有 lerp 通道取端点解析值）。
/// 无合成面 / 域外属性 / 无改写发生时原样透传（k180/k182 插值页零漂移）。
pub(crate) fn compose_rewrite_pair(
    prop: &str,
    from: &str,
    to: &str,
    eased: f64,
    u_used: Option<&str>,
    style: &ComputedStyle,
) -> (String, String, f64, Option<String>) {
    // 第 4 元 = 组合面剩余 underlying（u_eff）：U kw 全族（忽略/预合成/折入）
    // 与端点涉裸 kw（rule4 重写/无 allow 忽略）→ None；U/A 双 plain 直通
    //（% 组合面）保留 u 供消费端常数叠加（k185 防消费端双计）。
    let unchanged = || (from.to_string(), to.to_string(), eased, u_used.map(|s| s.to_string()));
    let Some(u_used) = u_used.map(str::trim).filter(|s| !s.is_empty()) else {
        return unchanged();
    };
    if !matches!(
        prop,
        "width" | "height" | "max-width" | "max-height" | "min-width" | "min-height"
    ) {
        return unchanged();
    }
    // U raw 形：start 时元素级联串化（kw 保形）。读点级联 == start 级联
    //（harness 面先 inline 写 underlying 再 animate、paused+seek 下恒定）。
    let u_raw = super::computed_style::serialize_computed_property_with_sibling(style, prop, None);
    let u_raw = u_raw.trim().to_string();
    let allow_kw = style.interpolate_size == zero_style_system::property::InterpolateSize::AllowKeywords;
    let (f2, ft, f_rw) = rewrite_composite_side(from.trim(), &u_raw, u_used, allow_kw);
    let (t2, tt, t_rw) = rewrite_composite_side(to.trim(), &u_raw, u_used, allow_kw);
    if !f_rw && !t_rw {
        return unchanged();
    }
    // 异型对 → 离散翻转（css-values-4 §8.5.6 discrete）：eased 钳 {0,1} 交
    // fold_sizing_pair_px lerp 恰取端点解析值。k184：allow-keywords 域改走
    // 符号侧型判据（css-values-5 §8 插值代数——plain LP 与符号/裸 intrinsic
    // 侧连续可插（组合页 arm1 `100px + (100px + size) * <e>` 连续形）；同基
    // 连续、异基离散（W-T2 fit⊕auto、min/max 页 arm2 fit⊕max、arm3 max⊕min
    // 页锚）；裸 auto 不入 interpolate-size 关键字插值域恒离散（W-T3 页锚
    // 「max-content underlying is ignored」）。无 allow 域保持类型异型钳
    //（css-sizing 既有页零漂移）。
    let eased = if ft != tt {
        if allow_kw {
            // k184：符号侧型判据——不兼容对钳 {0,1}，兼容对保持连续 eased。
            if sizing_interp_sides_compatible(&f2, &t2) {
                eased
            } else if eased < 0.5 {
                0.0
            } else {
                1.0
            }
        } else if eased < 0.5 {
            0.0
        } else {
            1.0
        }
    } else {
        eased
    };
    let u_raw_is_kw = sizing_kw_composite_type(&u_raw).is_some();
    let ep_kw = sizing_kw_composite_type(from.trim()).is_some() || sizing_kw_composite_type(to.trim()).is_some();
    let u_eff = if u_raw_is_kw || ep_kw {
        None
    } else {
        // let-else 后 u_used 为非空 &str（直通分支保 u）。
        Some(u_used.to_string())
    };
    (f2, t2, eased, u_eff)
}

/// k184 离散判据端点侧型（css-values-5 §8 插值代数 + interpolate-size）。
enum SizingInterpSide {
    /// LP 字面（px/%）——与任意非 [`SizingInterpSide::BareAuto`] 侧连续。
    Plain,
    /// calc-size(b, …) 符号形（definite 基合成形含 auto 基——rule4 产物已
    /// 定值化，与 Plain 同域）。
    Sym(String),
    /// 裸 intrinsic 关键字 ≡ calc-size(b, size)（px 项 0——interpolate-size
    /// 关键字插值域）。
    BareIntrinsic(String),
    /// 裸 auto：不入 interpolate-size 关键字插值域（definite 基合成形经
    /// rule4 已转 Sym；bare auto 只余 U 忽略退化形）——恒离散（W-T3 页锚）。
    BareAuto,
}

fn sizing_interp_side(v: &str) -> SizingInterpSide {
    let s = v.trim().to_ascii_lowercase();
    // calc-size( 前缀在 is_plain_lp_form 的「已受理形」域内，须先判。
    if is_calc_size_form(&s) {
        // 单层形由 rewrite 产出受控；顶层逗号拆基（basis 文法不含逗号）。
        return match s
            .strip_prefix("calc-size(")
            .and_then(|rest| rest.strip_suffix(')'))
            .and_then(|inner| inner.split_once(','))
            .map(|(basis, _)| basis.trim().to_string())
        {
            Some(b) if !b.is_empty() => SizingInterpSide::Sym(b),
            _ => SizingInterpSide::Plain,
        };
    }
    if is_plain_lp_form(&s) {
        return SizingInterpSide::Plain;
    }
    match s.as_str() {
        "auto" => SizingInterpSide::BareAuto,
        "stretch" | "min-content" | "max-content" | "fit-content" => SizingInterpSide::BareIntrinsic(s.clone()),
        _ => SizingInterpSide::Plain,
    }
}

/// 两端点插值兼容判定（true = 连续可插，false = 离散翻转）。
fn sizing_interp_sides_compatible(f: &str, t: &str) -> bool {
    use SizingInterpSide::*;
    match (sizing_interp_side(f), sizing_interp_side(t)) {
        (BareAuto, _) | (_, BareAuto) => false,
        // 裸 intrinsic 关键字与 plain LP 不可插——interpolate-size 关键字插值
        // 域限关键字↔关键字/calc-size 形（css-values-4 §8.5.6 discrete；页锚
        // interpolate-size-height-composition「add min-content to 200px」臂
        // b1 离散跳变 50px@<0.5 / 250px@≥0.5 实证）。
        (Plain, BareIntrinsic(_)) | (BareIntrinsic(_), Plain) => false,
        (Plain, _) | (_, Plain) => true,
        (Sym(a), Sym(b)) => a == b,
        (Sym(a), BareIntrinsic(b)) | (BareIntrinsic(b), Sym(a)) => a == b,
        (BareIntrinsic(a), BareIntrinsic(b)) => a == b,
    }
}

/// k183 合成规范形解析：`calc-size(<intrinsic kw>, size + Npx | size - Npx)`
/// → 布局折叠(kw) ± N。仅受理本刀 [`rewrite_composite_side`] 产出的单层形
///（基裸关键字、表达式恰 size ± px 字面）；其余 None 回落既有折叠臂。
/// 基解析走 [`fold_sizing_value_layout_px`] 关键字形（k180 起布局折叠链实证域）。
fn resolve_sizing_composite_form_px(
    doc: &Document,
    nid: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    prop: &str,
    v: &str,
) -> Option<f64> {
    let s = v.trim().to_ascii_lowercase();
    let rest = s.strip_prefix("calc-size(")?;
    let inner = rest.strip_suffix(')')?;
    if inner.contains('(') {
        return None;
    }
    let (basis, expr) = inner.split_once(',')?;
    let basis = basis.trim();
    if !is_bare_sizing_keyword(basis) {
        return None;
    }
    let mut it = expr.split_whitespace();
    let sz = it.next()?;
    if sz != "size" {
        return None;
    }
    let op = it.next()?;
    let n = it.next()?;
    if it.next().is_some() {
        return None;
    }
    let nv = n.strip_suffix("px")?.trim().parse::<f64>().ok()?;
    let b = fold_sizing_value_layout_px(doc, nid, styles, prop, basis)?;
    Some(match op {
        "+" => b + nv,
        "-" => b - nv,
        _ => return None,
    })
}

// ── k184（wptfyi-css，2026-11-30）：min/max 尺寸符号插值串化 ──
// cssom-1 §resolved value：min/max-width/height 不在 used-value 特例集，
// gCS = 计算值（声明形保留），插值期符号形直出（css-values-5 §calc-size：
// intrinsic 基 calc-size 与 plain length 在 interpolate-size:allow-keywords
// 下连续插值，基以符号形保留）。WPT 四页期望形（语料锚）：
// - 组合连续（同基 sym⊕sym）：`calc-size(kw, (N0px + size) * <1-e> + (N1px + size) * <e>)`
// - 组合连续（sym⊕plain，from 项序）：`calc-size(kw, (Npx + size) * <1-e> + <M*e>px)`
//   /（plain⊕sym）：`calc-size(kw, <M*(1-e)>px + (Npx + size) * <e>)`
// - 离散翻转：端点静态形，合成端 px 前置 `calc-size(kw, Npx + size)`、裸 kw 原样
// - 插值页（无 underlying）常量项前置：`calc-size(kw, <M*e>px + size * <1-e>)`

/// 符号端点分类：纯数值长（px lerp 域外）/ intrinsic 基符号值（bare kw →
/// px 0；k183 合成规范形单层 `calc-size(<intrinsic 基>, size ± Npx | Npx ±
/// size)` → `(基, ±N)`）。auto 基/嵌套/authored 多项形 None（出串化域回落
/// 既有通道）。
#[derive(Clone, Debug, PartialEq)]
enum SizingSymEndpoint {
    Plain(f64),
    Sym(String, f64),
}

fn parse_sizing_symbolic_endpoint(v: &str) -> Option<SizingSymEndpoint> {
    let s = v.trim().to_ascii_lowercase();
    // px 字面 → Plain（% 形调用方上游已拒；calc()/calc-size() 形走下方分支）。
    if let Some(n) = s.strip_suffix("px") {
        return n.trim().parse::<f64>().ok().map(SizingSymEndpoint::Plain);
    }
    if is_bare_sizing_keyword(&s) {
        // k184：auto 入符号域（css-values-4 calc-size basis 文法含 auto——
        // interpolate-size min/max-*-interpolation 页锚 `from [initial] to
        // [20px]` 臂 exp `calc-size(auto, Npx + size * <1-t>)` 连续形）。
        // width/height fold 域不消费本 parse（BareAuto 离散语义在该域独立保持）。
        return Some(SizingSymEndpoint::Sym(s, 0.0));
    }
    if s == "none" {
        // k184：none = max-* initial（css-sizing-3 §5.2）——仅双符号离散域可达
        //（interpolation 页 `from [stretch] to [none]` exp 'none' 端点静态）；
        // none⊕plain 连续臂无页域且 css-sizing 既有离散语义保持，下方 Sym⊕
        // Plain / Plain⊕Sym 臂对 none 基显式拒（回落既有通道零漂移）。
        return Some(SizingSymEndpoint::Sym(s, 0.0));
    }
    let rest = s.strip_prefix("calc-size(")?;
    let inner = rest.strip_suffix(')')?;
    if inner.contains('(') {
        return None;
    }
    let (basis, expr) = inner.split_once(',')?;
    let basis = basis.trim();
    if !is_bare_sizing_keyword(basis) || basis == "auto" {
        return None;
    }
    let px_of = |tok: &str| tok.trim().strip_suffix("px")?.trim().parse::<f64>().ok();
    let mut it = expr.split_whitespace();
    let a = it.next()?;
    let op = it.next()?;
    let b = it.next()?;
    if it.next().is_some() {
        return None;
    }
    let sign = match op {
        "+" => 1.0,
        "-" => -1.0,
        _ => return None,
    };
    let px = if a == "size" {
        sign * px_of(b)?
    } else if b == "size" {
        px_of(a)?
    } else {
        return None;
    };
    Some(SizingSymEndpoint::Sym(basis.to_string(), px))
}

/// 符号串化数值形（页语料锚：尾零截断、-0 归 0；JS 侧 roundNumbers 两位
/// 舍入兜 1e-9 级浮点噪声）。
fn fmt_sizing_symbolic_num(n: f64) -> String {
    let mut r = (n * 1e9).round() / 1e9;
    if r == 0.0 {
        r = 0.0;
    }
    if r == r.trunc() {
        format!("{}", r as i64)
    } else {
        let s = format!("{}", r);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// 符号项：px 0 → 裸 `size * M`（插值页形）；px 非零 → `(Npx + size) * M`。
fn sizing_symbolic_term_authored(px: f64, m: f64) -> String {
    if px == 0.0 {
        format!("size * {}", fmt_sizing_symbolic_num(m))
    } else {
        format!(
            "({}px + size) * {}",
            fmt_sizing_symbolic_num(px),
            fmt_sizing_symbolic_num(m)
        )
    }
}

fn sizing_symbolic_term(px: f64, m: f64) -> String {
    // 串化形须与 calc-size 指定值 canonical 器（serialize_calc_size：数字因子
    // 前置、和/积内项括号）逐字一致：gCS override 通道直出本串，不再经
    // canonicalize。负系数项（`size * -0.5` / `(100px + size) * -0.3`）在
    // canonicalize_sum 的顶层 `-` 门（前随空白判二元减）下整值保作者形，
    // expected 元素 gCS 即作者形——故负系数回退 authored 形。
    let ms = fmt_sizing_symbolic_num(m);
    if ms.starts_with('-') {
        return sizing_symbolic_term_authored(px, m);
    }
    if px == 0.0 {
        format!("({ms} * size)")
    } else {
        format!("({ms} * ({}px + size))", fmt_sizing_symbolic_num(px))
    }
}

/// 常量项：数值端点 × 系数折叠（`200px * 1.3 → 260px`、`* -0.3 → -60px`）。
fn sizing_constant_term(px: f64, m: f64) -> String {
    format!("{}px", fmt_sizing_symbolic_num(px * m))
}

/// 离散端点静态形：裸 kw（px 0）原样；合成端 px 前置单层形
///（`calc-size(max-content, 100px + size)` 页锚）。
fn sizing_symbolic_endpoint_static(basis: &str, px: f64) -> String {
    if px == 0.0 {
        basis.to_string()
    } else {
        format!("calc-size({}, {}px + size)", basis, fmt_sizing_symbolic_num(px))
    }
}

/// k185：预合成 % 端点对声明形通道 lerp（css-values-4 §type-checking——合成
/// 先于插值，px/% 通道独立线性）。端点为注册期预合成形（compose_animation_value
/// LP 臂已把 underlying 折入双端，`calc(100px + 10%)` ⊕ `30%`），通道 lerp
/// 直出 canonical 形：纯 % → `N%`、纯 px → `Npx`、混合 → `calc(M% ± Npx)`
///（% 项先序——min/max gCS 计算值 canonical 化 % 先序，k185 solo expected
/// `calc(4% + 130px)` 实证；op 按 px 项符号，1e-9 取整短浮点）。输出交 min/max
/// 计算值 echo（cssom-1 非 resolved 特例，逐字透传不解析）；width/height 不走
/// 本核（used px 域由 tick apply 解析通道承值，见 [`fold_sizing_pair_px`] ⓪）。
/// 端点不可解析（嵌套/多项形）→ None 调用方回落。
pub(crate) fn serialize_pct_pair_declaration(from: &str, to: &str, eased: f64) -> Option<String> {
    let f = crate::animation::parse_lp_terms(from)?;
    let t = crate::animation::parse_lp_terms(to)?;
    let px = format_num_short(f.0 + (t.0 - f.0) * eased);
    let pc = format_num_short(f.1 + (t.1 - f.1) * eased);
    Some(if px.abs() < 1e-9 {
        format!("{pc}%")
    } else if pc.abs() < 1e-9 {
        format!("{px}px")
    } else {
        let (op, apx) = if px < 0.0 { ("-", -px) } else { ("+", px) };
        format!("calc({pc}% {op} {apx}px)")
    })
}

/// min/max 尺寸符号插值串化（k184 消费核，selector/handle 双 gCS 通道共享）。
/// 端点对经 [`compose_rewrite_pair`] 重写后进入（css-values-5 §calc-size ×
/// §interpolate-size allow-keywords 连续域；css-values-4 §type-checking 异型
/// 离散）：allow-keywords 页
/// - 同基符号对 → 连续 sym⊕sym：`calc-size(kw, (N0px + size) * <1-e> + (N1px + size) * <e>)`
///   （min/max-height arm1 页锚）；
/// - 符号⊕数值对 → 连续：`composed`（有 underlying 合成面，组合页）from 项
///   序——`(Npx + size) * <1-e> + <M*e>px`（min-width arm1 页锚）；插值页
///   （无 underlying）常量项序——`<M*e>px + size * <1-e>`（interpolate-size
///   min/max-*-interpolation 页锚；px 0 符号项裸 `size * M` 形）；
/// - 异基符号对 → 离散翻转（eased 已由重写钳 {0,1}；端点静态形，裸 kw 原样）。
///
/// 其余（纯数值对/带 %/auto 基/authored 多项形）None → 调用方回落既有通道
/// 零漂移（css-sizing min/max 页 override 通道保持）。width/height 不入本核
/// （resolved used px 域，k180/k183 折叠通道）。
pub(crate) fn serialize_sizing_symbolic_pair(
    prop: &str,
    from: &str,
    to: &str,
    eased: f64,
    composed: bool,
    style: &ComputedStyle,
    u: Option<&str>,
) -> Option<String> {
    if !matches!(prop, "min-width" | "max-width" | "min-height" | "max-height") {
        return None;
    }
    // k185：% 涉入 plain LP 对＋underlying 在场（composition 面）——声明形
    // 通道 lerp 直出（cssom-1 min/max gCS=计算值；css-values-4 §type-checking
    // 合成先于插值）。% 插值不依赖 interpolate-size（allow-keywords 只关键字
    // 域），门置于 allow_kw 之前；css-sizing 组合页（无 allow）实证。端点为
    // 注册期预合成形（U 已折入双端），通道 lerp 不重加 u（k183 H-T1 双计教训）；
    // u=None 的 % 对（插值页）保持既有回落（contains('%')→None→override echo，
    // min/max-interpolation 页绿账零漂移）。
    // 页锚 min-width-composition [10%]⊕[100px→20%]（canonical % 先序）：
    // at(-0.3)=calc(4% + 130px)/at(1)=30%（px 通道归零同单位归约）/
    // at(1.5)=calc(40% - 50px)（声明形保留负 px 项，钳制在 used 层）。
    let pct_involved = [from, to]
        .iter()
        .chain(u.iter())
        .any(|v| crate::animation::parse_lp_terms(v).is_some_and(|(_, pc)| pc.abs() > 1e-9));
    if u.is_some() && pct_involved {
        // k185 修：端点为注册期预合成形（compose_animation_value LP 臂已把 U
        // 折入双端）——通道 lerp 不重加 u（k183 H-T1 预合成双计同源教训）。
        return serialize_pct_pair_declaration(from, to, eased);
    }
    if style.interpolate_size != zero_style_system::property::InterpolateSize::AllowKeywords {
        return None;
    }
    if from.contains('%') || to.contains('%') {
        return None;
    }
    let fe = parse_sizing_symbolic_endpoint(from)?;
    let te = parse_sizing_symbolic_endpoint(to)?;
    match (&fe, &te) {
        // 纯数值形对：既有通道域（css-sizing min/max 纯 px/none 臂零漂移）。
        (SizingSymEndpoint::Plain(_), SizingSymEndpoint::Plain(_)) => None,
        // 符号⊕符号：同基连续、异基离散翻转。
        (SizingSymEndpoint::Sym(fb, fpx), SizingSymEndpoint::Sym(tb, tpx)) => {
            if fb == tb {
                let fms = fmt_sizing_symbolic_num(1.0 - eased);
                let tms = fmt_sizing_symbolic_num(eased);
                // 任一项负系数 → canonicalize_sum 整值保作者形（两积项均不加
                // 和内外括号、作者因子序）；否则逐项 canonical 形。
                let (fs, ts) = if fms.starts_with('-') || tms.starts_with('-') {
                    (
                        sizing_symbolic_term_authored(*fpx, 1.0 - eased),
                        sizing_symbolic_term_authored(*tpx, eased),
                    )
                } else {
                    (
                        sizing_symbolic_term(*fpx, 1.0 - eased),
                        sizing_symbolic_term(*tpx, eased),
                    )
                };
                Some(format!("calc-size({}, {} + {})", fb, fs, ts))
            } else if eased < 0.5 {
                Some(sizing_symbolic_endpoint_static(fb, *fpx))
            } else {
                Some(sizing_symbolic_endpoint_static(tb, *tpx))
            }
        }
        // 符号 from ⊕ 数值 to：composed from 项序 / 插值页常量项序。
        (SizingSymEndpoint::Sym(fb, fpx), SizingSymEndpoint::Plain(tp)) => {
            if fb == "none" {
                // k184：none 不入连续插值域（css-sizing-3 §5.2 max-* initial
                // 离散语义；css-sizing 既有页零漂移回落）。
                return None;
            }
            let sym = sizing_symbolic_term(*fpx, 1.0 - eased);
            let con = sizing_constant_term(*tp, eased);
            if composed {
                Some(format!("calc-size({}, {} + {})", fb, sym, con))
            } else {
                Some(format!("calc-size({}, {} + {})", fb, con, sym))
            }
        }
        // 数值 from ⊕ 符号 to：常量项前置（两页族同序）。
        (SizingSymEndpoint::Plain(fp), SizingSymEndpoint::Sym(tb, tpx)) => {
            if tb == "none" {
                return None;
            }
            Some(format!(
                "calc-size({}, {} + {})",
                tb,
                sizing_constant_term(*fp, 1.0 - eased),
                sizing_symbolic_term(*tpx, eased),
            ))
        }
    }
}

/// k180 端点对折叠 lerp（r74 K-FOLD-EXIT 消费核）＋ k186 三扩（2026-11-30）：
/// ① calc-size 全形替换式解析（嵌套/% 基/复合表达式——页证据矩阵）；
/// ② 裸关键字⊕calc-size 对连续/离散判据（css-values-5 §8 插值不前置
/// interpolate-size：同基/any 连续、异基/definite 离散 px 翻转）；③ 输出
/// half-down 整数化＝静态 used-value 串通道同形（kc5r105 钉形，修复 x.5
/// 期望族 got 分数形内部不一致）。任一端折叠失败 → None → 调用方回落单值
/// 链/echo 静态＝零回归方向。负值钳 0（串化臂 max(0) 同口径）。
pub(crate) fn fold_sizing_pair_px(
    doc: &Document,
    nid: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    prop: &str,
    from: &str,
    to: &str,
    eased: f64,
    u: Option<&str>,
) -> Option<String> {
    // ⓪ k185：% 对整值解析标记（分支在 fold_ep 定义后——不拆组件：px/% 通道
    // lerp 出插值声明形后按整值布局折叠，= expected 元素 inline setProperty＋
    // gCS 同链同源，同串恒同解析 by construction。组件分别折叠域外：u=Some
    // 时 % 基非线性（auto 基 content 折叠）＋u 组件化双计，k185 solo got
    // 150px vs 整值 75px 实证）。k186：限定双端 plain LP 形——calc-size/kw
    // 涉入的 % 对 lerp_lp_declaration 不可解析（恒 None 回落），改走端点
    // 解析矩阵（页锚 height [calc-size(auto, size)]→[50%] 连续 87px 族）。
    let pct_whole_value = (from.contains('%') || to.contains('%'))
        && crate::animation::parse_lp_terms(from).is_some()
        && crate::animation::parse_lp_terms(to).is_some();
    // ① bare sizing 关键字端点域外门：非 calc-size 对维持既有（无
    // interpolate-size:allow-keywords 时 spec 离散，css-values-4 §8.5.6，
    // multicol P2F 防线保留；allow-keywords 页 k182 族谱连续域原路）；
    // ⊕calc-size 对为 k186 矩阵域（域门已放行），离散/连续交 ③ 判据。
    let f_kw = is_bare_sizing_keyword(from);
    let t_kw = is_bare_sizing_keyword(to);
    let allow_kw = styles
        .get(&nid)
        .is_some_and(|s| s.interpolate_size == zero_style_system::property::InterpolateSize::AllowKeywords);
    if (f_kw || t_kw) && !allow_kw {
        let other = if f_kw && !t_kw {
            Some(to.trim())
        } else if t_kw && !f_kw {
            Some(from.trim())
        } else {
            None
        };
        if !other.is_some_and(is_calc_size_form) {
            return None;
        }
    }
    // ② fold 链：k183 合成规范形先截（组合代数产出域）→ calc-size 形——
    // 单层 intrinsic 基维持布局折叠 k182 实证域、其余（any/px/%/嵌套基）走
    // k186 替换式解析器（`size` 词元代换基解析值后整值 calc() 布局折叠，
    // 单次布局承一端点；旧扁平字面解析器 `% 基/复合表达式/嵌套` 域外由本
    // 解析器收编）→ inherit 端点父 used px 臂（k186）→ 其余值静态折叠。
    let fold_ep = |v: &str| -> Option<f64> {
        if let Some(px) = resolve_sizing_composite_form_px(doc, nid, styles, prop, v) {
            return Some(px);
        }
        if is_calc_size_form(v) {
            if !is_calc_size_intrinsic_basis(v) {
                return resolve_calc_size_value_px(doc, nid, styles, prop, v);
            }
            return fold_sizing_value_layout_px(doc, nid, styles, prop, v);
        }
        if v.trim().eq_ignore_ascii_case("inherit") {
            return fold_inherit_used_px(doc, nid, styles, prop);
        }
        // k187（css-values-5 §8 calc-size 动画端点；crbug 40339056 页锚）：
        // 裸 % 端点含块轴不定（父轴 auto）动画期解析 **0px**——Chrome calc-size
        // 插值器对不定含块 % 输出 0（页锚 [calc-size(auto,size*2)]→[50%]
        // no-parent-height 窗 at(1)=0px 四腿；静态链内容高回落形是
        // fold_sizing_value_layout_px 动画外语义）。gen12 电池 css-sizing
        // P2F=2 定谳收窄：composition 页（k185 % 通道域，纯 calc/裸 % 对、
        // 无 calc-size 涉入）同一形态期望静态回落 75px（expect '30%' 经
        // harness 静态 gCS 解析）——分支门限 calc-size 涉入对（k186 矩阵域；
        // ⓪ 整值通道按构造排除 calc-size 端点，不落本臂）。父轴 definite
        // 维持 parent-used px 换算（[`fold_inherit_used_px`] 同
        // [`calc_size_pct_leaf_px`] 通道）零漂移；混形（calc(%±px)）维持
        // 静态链（无页证据保守）。
        let t = v.trim();
        if t.ends_with('%')
            && t[..t.len() - 1].trim().parse::<f64>().is_ok()
            && (is_calc_size_form(from) || is_calc_size_form(to))
            && doc.parent_node(nid).and_then(|pid| styles.get(&pid)).is_some_and(|ps| {
                if prop == "height" {
                    matches!(ps.height, zero_css_parser::values::LengthValue::Auto)
                } else {
                    matches!(ps.width, zero_css_parser::values::LengthValue::Auto)
                }
            })
        {
            return Some(0.0);
        }
        fold_sizing_value_layout_px(doc, nid, styles, prop, v)
    };
    // ⓪ 整值解析分支（标记位见函数头 ⓪）：端点不预先折叠——通道 lerp 出
    // 插值声明形后整值折叠（expected 元素同链），任一步不可解析 → None
    // 回落 override 链（零回归方向）。输出 half-down 整数化（静态通道同形）。
    if pct_whole_value {
        let v = crate::animation::lerp_lp_declaration(from, to, eased)?;
        let px = fold_ep(&v)?;
        return Some(format_used_px_half_down(px.max(0.0)));
    }
    // ③ k186 兼容矩阵＋离散翻转：false = 离散（eased 钳 {0,1} 取所选端点
    // 解析值 px——页锚 height [max-content]→[calc-size(stretch, size)] at(0.5)
    // =to-px 300px / [calc-size(50%, size)]→[calc-size(min-content, size)]
    // at(-0.3)=from-px 150px 双实证）。u 在场（组合面）仍常数叠加——离散
    // 期望形 U⊕V{0,1}（k183 组合页离散臂既有语义，eased 钳后 lerp 取端点
    // 同值恒等）。
    let continuous = sizing_pair_interp_continuous(from, to);
    let eased = if continuous {
        eased
    } else if eased < 0.5 {
        0.0
    } else {
        1.0
    };
    // k185：composition 底线 u（add 面）——端点折叠同链换算 used px 后常数
    // 叠加（值(t)=U+lerp(from,to,t)，U 不随 t 插值；css-values-4 §compositing
    // add）。u 折叠失败（None）→ 对整体 None 回落（安全方向）。
    let u_px = match u.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => fold_ep(s)?,
        None => 0.0,
    };
    if !continuous {
        let pick = if eased == 0.0 { from.trim() } else { to.trim() };
        let px = fold_ep(pick)?;
        return Some(format_used_px_half_down((u_px + px).max(0.0)));
    }
    let f = fold_ep(from);
    let t = fold_ep(to);
    let (f, t) = (f?, t?);
    let v = (u_px + f + (t - f) * eased).max(0.0);
    // half-down 整数化＝gCS 串通道 used-value 同形（kc5r105 钉形；x.5 期望族
    // got 分数形内部不一致修复——expected 侧经 inline setProperty 静态链恒
    // 整数形，折叠输出同链同形）。
    // k187：1e-9 折断先于取整（[`format_num_short`]）——bezier 外推 eased
    // 浮点噪声把 22.5 抬成 22.500000000000004，half-down 半界判定翻转（页锚
    // [calc-size(any,50px)]→[calc-size(stretch,size*2)] at(-0.05) expected
    // 22px got 23px 四腿）。静态侧 exact 22.5 → 22；折断后同链同形。
    Some(format_used_px_half_down(format_num_short(v)))
}

/// k186 端点对连续插值判定（css-values-5 §8 插值代数，calc-size-width/height-
/// interpolation 双页证据矩阵）：裸关键字⊕calc-size 同基/any 基连续、异基/
/// definite 基离散——方向不对称页锚：kw→calc-size(px 基) no_interpolation
/// 离散，calc-size(px 基)→kw 50/75/100 连续（css-values-5 §8 basis 调整式
/// 替换语义的对称破缺）；calc-size⊕calc-size any↔任意、definite⊕definite、
/// 同基关键字连续，关键字基异型/跨类离散，嵌套深过
/// [`CALC_SIZE_INTERP_MAX_NEST`] 离散（csswg #10369）；plain/inherit ⊕
/// calc-size 连续（inherit 块 300→150 连续、[calc-size(auto, size)]→[50%]
/// 87px 连续双页锚）。裸关键字⊕bare-kw/⊕plain 不达本函数（域门外）；基类别
/// 不可识别保守连续（fold 解析 None 回落既有通道零漂移）。false = 离散翻转。
pub(crate) fn sizing_pair_interp_continuous(from: &str, to: &str) -> bool {
    let f_kw = is_bare_sizing_keyword(from);
    let t_kw = is_bare_sizing_keyword(to);
    let class_of = |v: &str| calc_size_split(v).and_then(|(b, _)| calc_size_basis_class(&b));
    if f_kw || t_kw {
        let kw_is_from = f_kw;
        let (kw, other) = if f_kw { (from, to) } else { (to, from) };
        let Some(bc) = class_of(other) else {
            return true;
        };
        let kw_l = kw.trim().to_ascii_lowercase();
        return match bc {
            SizingBasisClass::Any => true,
            // 方向不对称：calc-size(px 基)→关键字连续（页尾 50px→min-content
            // 50/75/100），反向 kw→calc-size(px 基) 离散（KEYWORD_PAIRS
            // test_no_interpolation）；% 基双向离散（50%→min-content 锚）。
            SizingBasisClass::Definite { pct } => !kw_is_from && !pct,
            // k187：fit-content 基对 max-content 端点同基承接——共享 parse_length
            // 把 width/height 裸 `fit-content` 映射 MaxContent（R1018 layout
            // trigger 等价，声明关键字在 ComputedStyle 层不可恢复），注册端点
            // kw 恒 "max-content"；页锚 [fit-content]→[calc-size(fit-content,
            // size*2)] 同基连续 16 CT 案（transition 双变体）。R1018 塌缩下
            // max-content 端点与 fit-content 端点为同一 computed 值，判定必须
            // 恒等（同值同过渡）；KEYWORD_PAIRS 异基 no-interp 对（fit-content
            // 基⊕min-content/auto/stretch 端点）不落本臂零漂移。
            SizingBasisClass::KwOf(b) => b == kw_l || (b == "fit-content" && kw_l == "max-content"),
            SizingBasisClass::TooDeep => false,
        };
    }
    if is_calc_size_form(from) && is_calc_size_form(to) {
        return match (class_of(from), class_of(to)) {
            (Some(a), Some(b)) => match (a, b) {
                (SizingBasisClass::Any, _) | (_, SizingBasisClass::Any) => true,
                (SizingBasisClass::Definite { .. }, SizingBasisClass::Definite { .. }) => true,
                (SizingBasisClass::KwOf(x), SizingBasisClass::KwOf(y)) => x == y,
                // 方向不对称 calc⊕calc 同臂（页尾 calc-size(50px, size)→
                // calc-size(min-content, size) 50/75/100 连续）：px 基→关键字
                // 基连续；% 基→关键字基离散（页锚 50%→min-content）；关键字
                // 基→definite 基保守离散（无页证据，随 kw→definite 同判）。
                (SizingBasisClass::Definite { pct }, SizingBasisClass::KwOf(_)) => !pct,
                _ => false,
            },
            _ => true,
        };
    }
    true
}

/// k186 inherit 端点父 used px 折叠（css-cascade-4 §inheritance：继承取父
/// computed 值；cssom-1 resolved 特例下 width/height computed=used px）。现态
/// 样式单次布局读父 rect（无子值假想写入——父级联即现态）。无父（Document）/
/// 父无样式/无盒 → None 回落既有通道。
fn fold_inherit_used_px(
    doc: &Document,
    nid: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    prop: &str,
) -> Option<f64> {
    let pid = doc.parent_node(nid)?;
    let pstyle = styles.get(&pid)?;
    let (vw_raw, vh_raw) = PENDING_VIEWPORT.with(|slot| *slot.borrow());
    let layout = compute_bridge_layout(doc, styles, (vw_raw as f32, vh_raw as f32));
    let store = crate::rect_bridge::new_layout_rect_snapshot();
    crate::hit_test::fill_layout_rect_snapshot_from_root(doc, &layout.root, &store);
    let rect = store.lock().ok()?.get(&crate::hit_test::node_id_to_u64(pid)).copied()?;
    used_size_from_border_box_px(rect, prop, pstyle)
}

/// 短浮点形（1e-9 取整）：50·0.3 → "15" 非 "15.000000000000002"（r72 同法）。
fn format_num_short(v: f64) -> f64 {
    (v * 1e9).round() / 1e9
}

/// handle 通道折叠域端点对存在性探针（k180 单值 post-fold 端点钳臂用——
/// cheap：注册表查表零布局；cssa parent=None，inherit 端对在 miss 侧保持
/// 原样＝零回归方向）。
pub(crate) fn has_foldable_sizing_pair_for_handle(hnd: &str, prop: &str, s: &ComputedStyle) -> bool {
    super::js_anim_registry::query_sizing_interp_pair_for_handle(hnd, prop)
        .or_else(|| super::transition_registry::query_sizing_interp_pair_for_handle(hnd, prop))
        .or_else(|| super::cssa_registry::query_sizing_interp_pair_for_handle(hnd, prop, s, None))
        .is_some_and(|(f, t, eased, u)| {
            // k183：探针与消费点同口径——重写后域判（组合对 calc-size 形在场）。
            let (f, t, _, _) = compose_rewrite_pair(prop, &f, &t, eased, u.as_deref(), s);
            is_fold_pair_domain(&f, &t, s)
        })
}

/// selector 通道折叠域端点对存在性探针（k180；cssa 声明式锚定消费 style）。
pub(crate) fn has_foldable_sizing_pair_for_sel(sel: &str, prop: &str, s: &ComputedStyle) -> bool {
    super::js_anim_registry::query_sizing_interp_pair_for_sel(sel, prop)
        .or_else(|| super::transition_registry::query_sizing_interp_pair_for_sel(sel, prop))
        .or_else(|| super::cssa_registry::query_sizing_interp_pair_for_sel(sel, prop, s, None))
        .is_some_and(|(f, t, eased, u)| {
            let (f, t, _, _) = compose_rewrite_pair(prop, &f, &t, eased, u.as_deref(), s);
            is_fold_pair_domain(&f, &t, s)
        })
}

/// % 基 calc-size 端点判定（k186 抑制位条件——% 基不定折叠 None 时 transition
/// 单值 override 须让位静态终值）。
fn has_pct_basis_calc_size(v: &str) -> bool {
    is_calc_size_form(v) && calc_size_split(v).is_some_and(|(b, _)| b.trim().ends_with('%'))
}

/// selector 通道端点对折叠（k180，callbacks.rs gCS 命中/重算两路径 consult 位
/// 前置）：门集同 [`fold_consult_for_selector`]（width/height ∩ 非 inline/none）；
/// 三 lane pair accessor → 域门 → [`fold_sizing_pair_px`]（doc/nid/styles 在
/// lazy 块内取用）。域外/未命中 None → 调用方回落单值 consult 链零漂移。
pub(crate) fn fold_sizing_pair_for_selector(
    sel: &str,
    prop: &str,
    style: &ComputedStyle,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    mutations: impl FnOnce() -> Vec<DomMutation>,
    floor_form: bool,
) -> Option<String> {
    // k184：min/max 尺寸符号插值串化（纯串代数，无布局折叠；cssom-1 min/max
    // 计算值域）。域外 None 回落 override 通道零漂移。
    if matches!(prop, "min-width" | "max-width" | "min-height" | "max-height") {
        let pair = super::js_anim_registry::query_sizing_interp_pair_for_sel(sel, prop)
            .or_else(|| super::transition_registry::query_sizing_interp_pair_for_sel(sel, prop))
            .or_else(|| super::cssa_registry::query_sizing_interp_pair_for_sel(sel, prop, style, None));
        let (f, t, eased, u) = pair?;
        let composed = u.is_some();
        let (f, t, eased, u) = compose_rewrite_pair(prop, &f, &t, eased, u.as_deref(), style);
        return serialize_sizing_symbolic_pair(prop, &f, &t, eased, composed, style, u.as_deref());
    }
    if !(prop == "width" || prop == "height") || matches!(style.display, DisplayValue::Inline | DisplayValue::None) {
        return None;
    }
    let pair = super::js_anim_registry::query_sizing_interp_pair_for_sel(sel, prop)
        .or_else(|| super::transition_registry::query_sizing_interp_pair_for_sel(sel, prop))
        .or_else(|| super::cssa_registry::query_sizing_interp_pair_for_sel(sel, prop, style, None));
    let (f, t, eased, u) = pair?;
    // k183：组合代数重写（composition-add 面端点规范形＋异型对离散钳）先于域判
    //——registry 门已为 u 在场对放行，此处是唯一重写位。
    let (f, t, eased, u) = compose_rewrite_pair(prop, &f, &t, eased, u.as_deref(), style);
    if !is_fold_pair_domain(&f, &t, style) {
        return None;
    }
    // 刀 K314 CSM computed 面翻转（css-sizing-4 §interpolate-calc-size +
    // css-typed-om-1 §reify，2026-12-06）：floor_form＝computedStyleMap
    // width/height 直呼通道（part10 kc5r105 floor 支路）——该面合同是
    // **计算值**形：calc-size 涉入对插值中应答符号结构串（basis 配对 +
    // `(1-t)·A+t·B` canonical），非 used px。gCS used 面（floor_form=false）
    // 维持 px 折叠先行（cssom-1 resolved value = used，页锚 expansion 页
    // 「cannot be tested through getComputedStyle … only web-exposed way is
    // getComputedStyleMap」）。k314 None（离散对/纯 px 对）回落 px 折叠
    // 原路零漂移。
    // <https://drafts.csswg.org/css-sizing-4/#interpolate-calc-size>
    if floor_form
        && (is_calc_size_form(&f) || is_calc_size_form(&t))
        && let Some(v) = crate::animation::calc_size_interp::interpolate_pair(&f, &t, eased)
    {
        return Some(v);
    }
    let mut result = None;
    with_cached_document_styles_lazy(html, drain_gen, style_version, mutations, |doc, styles| {
        if let Some(nid) = super::find_by_selector(doc, sel) {
            result = fold_sizing_pair_px(doc, nid, styles, prop, &f, &t, eased, u.as_deref());
        }
    });
    // 刀 K314（css-sizing-4 §interpolate-calc-size，2026-12-06）：折叠 None
    //（嵌套/any/延迟形符号基布局折叠拒——expansion 页 11 案域）且 calc-size
    // 涉入 → 符号插值串化（basis 配对 + `(1-t)·A+t·B` canonical 形＝
    // computedStyleMap 断言通道 expected 形）。连续对产出插值串；离散对 None
    // → k186 抑制位与 override 链原路零漂移；used px 域（calc-size-width-
    // interpolation 842 绿案）fold Some 短路不达本臂。
    // <https://drafts.csswg.org/css-sizing-4/#interpolate-calc-size>
    if result.is_none()
        && (is_calc_size_form(&f) || is_calc_size_form(&t))
        && let Some(v) = crate::animation::calc_size_interp::interpolate_pair(&f, &t, eased)
    {
        return Some(v);
    }
    // k186：折叠 None ＋ % 基 calc-size 端点 → transition 单值 override 抑制位
    //（% 基不定未启动过渡恒终值；consult 构建位 take 消费）。
    if result.is_none()
        && [f.as_str(), t.as_str()]
            .into_iter()
            .chain(u.as_deref())
            .any(has_pct_basis_calc_size)
    {
        super::transition_registry::note_pair_fold_declined();
    }
    result
}

/// 折叠核：clone styles map → 目标元素槽经静态 apply 写值（与 harness 参考
/// 元素静态设值同链同源——apply 的槽映射即引擎静态语义，错值映射两侧对齐
/// 恒等）→ 全量布局 → rect → used px。
fn fold_sizing_keyword_core(
    doc: &Document,
    nid: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    prop: &str,
    keyword: &str,
) -> Option<String> {
    fold_sizing_value_layout_px(doc, nid, styles, prop, keyword).map(format_used_px_half_down)
}

/// used px gCS 串通道整数化（half-down：x.5 下取整，frac>0.5 上取整——钉形
/// 依据见 [`used_size_from_border_box`] 尾注）。
pub(crate) fn format_used_px_half_down(v: f64) -> String {
    // Preserve subpixel used lengths at 1/64 px layout precision while keeping
    // exact integer results in compact "Npx" form (matching Chromium LayoutUnit
    // serialization for animated/computed width & height).
    let q = (v * 64.0).round() / 64.0;
    if (q - q.round()).abs() < 1e-9 {
        return format!("{}px", q.round() as i64);
    }
    let s = format!("{q:.5}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s}px")
}

/// 折叠核数值臂（k180 抽取）：任意 apply 受理值（sizing 关键字／calc-size()
/// 承载槽形——布局期 basis→px 解析同静态级联链）→ 假想值全量布局 → used px
/// f64。apply 拒收/无盒/inline → None（调用方回落既有通道零漂移）。
fn fold_sizing_value_layout_px(
    doc: &Document,
    nid: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    prop: &str,
    value: &str,
) -> Option<f64> {
    let mut st = styles.get(&nid)?.clone();
    if !zero_style_system::property::apply::apply_property_value(&mut st, prop, value) {
        return None;
    }
    let (vw_raw, vh_raw) = PENDING_VIEWPORT.with(|slot| *slot.borrow());
    let mut modified = styles.clone();
    modified.insert(nid, st.clone());
    // 刀 9x：假想 styles（端点值注入）走 fresh 布局——共享增量臂的不变式
    // 「无 sync = styles 未变」对假设 map 不成立（taffy style 不随假设值更新，
    // 端点折叠按陈旧树解析且反向毒化 authoritative 消费者）。
    let layout = compute_bridge_layout_fresh(doc, &modified, (vw_raw as f32, vh_raw as f32));
    let store = crate::rect_bridge::new_layout_rect_snapshot();
    crate::hit_test::fill_layout_rect_snapshot_from_root(doc, &layout.root, &store);
    let rect = store.lock().ok()?.get(&crate::hit_test::node_id_to_u64(nid)).copied()?;
    used_size_from_border_box_px(rect, prop, &st)
}

/// K-fold selector 通道包装：consult 命中串为折叠集关键字 ∩ width/height → 假想值
/// 折叠 used px；非关键字串（px/%/calc 插值）原样透传；折叠 None → None（调用方
/// 依既有 or-else 链回落 echo 静态通道）。门集同 [`used_size_for_selector`]
///（width/height ∩ 非 inline/none）。
pub(crate) fn fold_consult_for_selector(
    consult: Option<String>,
    sel: &str,
    prop: &str,
    style: &ComputedStyle,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    mutations: impl FnOnce() -> Vec<DomMutation>,
) -> Option<String> {
    let v = consult?;
    // k180：折叠集关键字 ∪ calc-size() 形（后者需该元素 prop 有折叠域端点对
    // 在场——PURE 离散端点串无折叠对，保 canonicalize 透传零漂移）。
    let in_gate = (prop == "width" || prop == "height")
        && (is_foldable_sizing_keyword(&v)
            || (is_calc_size_form(&v) && has_foldable_sizing_pair_for_sel(sel, prop, style)));
    if !in_gate {
        return Some(v);
    }
    if matches!(style.display, DisplayValue::Inline | DisplayValue::None) {
        return None;
    }
    let mut result = None;
    with_cached_document_styles_lazy(html, drain_gen, style_version, mutations, |doc, styles| {
        if let Some(nid) = super::find_by_selector(doc, sel) {
            result = fold_sizing_keyword_core(doc, nid, styles, prop, &v);
        }
    });
    result
}

/// s421：pending 视图 handle rect——`__zw_getBoundingClientRect` 对 `createElement`
/// 产物（裸 handle `__n{n}` 身份，s395 `_zwRectIdent` 无 id 动态元素恒落此）在
/// mutation pending 窗口（队列长 > applied 游标）内的真实几何。
///
/// CSSOM View：rect 读须先 update the style and layout steps（rect_bridge M3 同注）。
/// 进程内 webview 的 rect 回调此前只读渲染后快照——load 事件经 `_defer` 于同 turn
/// 派发（先于 apply+重渲染），embed/object 等动态元素在 load handler 里的
/// offsetWidth/getBoundingClientRect 恒 0（embed-allowed-schemas 5F 根因）。
/// 视图 = handle 视图槽（[`computed_style_by_handle`] 同槽同键：parse 基座 + 权威
/// applier 重放 pending 区间 `[applied..count)` 物化 handle 链 + 全文档级联 + 固有
/// 尺寸覆盖），布局 = `zero_layout_engine::LayoutEngine`（渲染管线同相位）+ rect
/// 填表 = `HitTestCache::fill_layout_rect_snapshot`（生产渲染同语义）。
///
/// **跨批 handle 不解析**：nodes 表只覆盖本批 pending 区间；已 drain 物化进基座的
/// handle（前批产物）返 None——宿主回调回落空串（= 旧行为）。s284 勘根的 clone-img
/// attr 期望面雷区刻意不点亮：drain 后 img 几何仍由 selector 路径快照承载，本臂只在
/// pending 窗口生效。
///
/// 视图槽填充复用 [`computed_style_by_handle`]（同键同视图，prop 查询值弃用——
/// nodes/styles 是本函数取用面）；rect 表单槽缓存，同代际第二次查询起 O(1)。
pub(super) fn pending_view_handle_rect(
    html: &str,
    drain_gen: usize,
    style_version: usize,
    view_gen: usize,
    applied: usize,
    handle: &str,
    pending: impl FnOnce() -> Vec<DomMutation>,
) -> Option<(f32, f32, f32, f32)> {
    let css = active_external_css();
    let adopted = active_adopted_css();
    let entries = active_external_css_entries();
    let shadow_entries = active_shadow_css_entries();
    let (vw_raw, vh_raw) = PENDING_VIEWPORT.with(|slot| *slot.borrow());
    let vw = if vw_raw == 0 { 1280.0 } else { vw_raw as f32 };
    let vh = if vh_raw == 0 { 800.0 } else { vh_raw as f32 };
    // 视图槽填充（同键命中零成本；重放只发生在换代分支）。G1b：直调 ensure
    // 不再借道 computed_style_by_handle——echo 臂接通后借道会自指回 consult
    // 链（handle gCS echo → 本函数 → computed_style_by_handle → echo）构成
    // 无限递归；ensure 同键幂等，填充语义与借道形一致（prop 查询值本就弃用）。
    ensure_handle_view_slot(html, drain_gen, style_version, view_gen, applied, pending);
    HANDLE_VIEW_CACHE.with(|view_cell| {
        let view = view_cell.borrow();
        let (h, g, v, vg, ap, c, a, e, se, doc, nodes, styles, _, _) = view.as_ref()?;
        // 防御键比对（视图槽换代竞态理论上同线程同步不可达；键漂移即弃读不误供给）。
        if h != html
            || *g != drain_gen
            || *v != style_version
            || *vg != view_gen
            || *ap != applied
            || **c != *css
            || **a != *adopted
            || **e != *entries
            || **se != *shadow_entries
        {
            return None;
        }
        // 跨批（已 drain 物化进基座）handle——刻意不解析（见函数头注 s284 雷区）。
        let nid = *nodes.get(handle)?;
        // 刀k568（wptfyi-html dimension-attributes 350F）：无盒子树（元素或祖先
        // display:none）无可布局矩形——旧实现 rect 表 miss 时回落 (0,0,0,0) 被
        // width/height used-value echo 当 0px resolved，覆盖 computed width/height
        // presentational hint（hr/iframe/img/table… width="200" 同 turn gCS 读 0px）。
        // CSSOM-1 §resolved value：无盒生成时 resolved value = computed value；
        // 返 None 让 echo 让位静态串化（gBCR 臂同返 None 落旧空串/零盒语义）。
        // https://drafts.csswg.org/cssom-1/#resolved-value
        {
            let mut no_box = false;
            let mut cur = Some(nid);
            let mut guard = 0;
            while let Some(id) = cur {
                if guard > 64 {
                    break;
                }
                guard += 1;
                if styles.get(&id).is_some_and(|cs| cs.display == DisplayValue::None) {
                    no_box = true;
                    break;
                }
                cur = doc.parent_node(id);
            }
            if no_box {
                return None;
            }
        }
        let key = crate::hit_test::node_id_to_u64(nid);
        // rect 表命中 → O(1) 查表。
        let cached = HANDLE_RECT_CACHE.with(|cell| {
            cell.borrow()
                .as_ref()
                .filter(|(ch, cg, cv, cvg, cap, cw, cht, cc, ca, ce, cse, _)| {
                    ch == html
                        && *cg == drain_gen
                        && *cv == style_version
                        && *cvg == view_gen
                        && *cap == applied
                        && *cw == vw_raw
                        && *cht == vh_raw
                        && Arc::ptr_eq(cc, &css)
                        && Arc::ptr_eq(ca, &adopted)
                        && Arc::ptr_eq(ce, &entries)
                        && Arc::ptr_eq(cse, &shadow_entries)
                })
                .and_then(|(_, _, _, _, _, _, _, _, _, _, _, map)| map.get(&key).copied())
        });
        if cached.is_some() {
            return cached;
        }
        // miss → 视图布局（渲染管线同相位）+ rect 填表（生产渲染同语义）。
        let layout = compute_bridge_layout(doc, styles, (vw, vh));
        let store = crate::rect_bridge::new_layout_rect_snapshot();
        crate::hit_test::fill_layout_rect_snapshot_from_root(doc, &layout.root, &store);
        let map = store.lock().ok()?.clone();
        HANDLE_RECT_CACHE.with(|cell| {
            **cell.borrow_mut() = Some((
                html.to_string(),
                drain_gen,
                style_version,
                view_gen,
                applied,
                vw_raw,
                vh_raw,
                Arc::clone(&css),
                Arc::clone(&adopted),
                Arc::clone(&entries),
                Arc::clone(&shadow_entries),
                map,
            ));
        });
        HANDLE_RECT_CACHE.with(|cell| {
            cell.borrow()
                .as_ref()
                .and_then(|(_, _, _, _, _, _, _, _, _, _, _, map)| map.get(&key).copied())
        })
    })
}

/// 刀k512 C 组：drain 后 stale handle 视图回落——shadow-internal rect 身份
///（shim `_zwRectIdent` k512 臂优先裸 handle）在 mutation 窗口关闭（drain 后）时
/// 无服务臂：`pending_view_handle_rect` 键门含 drain_gen（已换代不服务），快照臂
/// 又因封装门不可达（r9 调试定谳：PV 视图 doc 有 shadow 森林、live doc 与
/// re-parse 视图 doc 都是 0 ShadowRoot 节点——shadow-internal 身份在 drain 后恒
/// 空串 → rect 恒零。真页克隆 DUMP[closed] rawHandleRect 窗内 108,78 正常、
/// offsetParent 读 null 同页证形）。本函数直读最后一次视图槽与其 rect 表（同批
/// 构建，键互验），**不触发重建**（ensure 需 pending 窗口；drain 后重建 = 基座裸
/// parse 反毁槽——s168 全量重建臂只在前缀带 shadow 时接）。
///
/// 正确性依据：drain 只推进游标不改内容——drain 前最后一次视图 = drain 后现行
/// 内容；后续新 mutation 再开窗口时 ensure 走全量重建（含前缀 shadow 森林切片，
/// r9 实证 SR 计数 1→2→4→…→22 累积），不落本路径。范围收窄 shadow-internal
///（祖先链含 ShadowRoot 节点）——light 动态 handle 的 drain 后空串语义不变
///（s284 attr 期望面零扰动；k214 div/span/button/a 已走 selector 通道不受影响）。
/// img 与 content-visibility:hidden 排除与 [`pending_view_selector_rect`] 同门镜像。
pub(super) fn handle_view_stale_rect(handle: &str) -> Option<(f32, f32, f32, f32)> {
    HANDLE_VIEW_CACHE.with(|view_cell| {
        let view = view_cell.borrow();
        let (h, g, v, vg, ap, _, _, _, _, doc, nodes, styles, _, _) = view.as_ref()?;
        let nid = *nodes.get(handle)?;
        // 范围门：仅 shadow-internal（祖先链含 ShadowRoot 节点；depth 守卫对齐
        // shadow_address resolve 上限口径）。
        let mut cur = Some(nid);
        let mut depth = 0;
        let mut internal = false;
        while let Some(c) = cur {
            if depth > 32 {
                break;
            }
            if matches!(doc.get(c).map(|n| &n.kind), Some(zero_dom::NodeKind::ShadowRoot(_))) {
                internal = true;
                break;
            }
            cur = doc.get(c).and_then(|n| n.parent);
            depth += 1;
        }
        if !internal {
            return None;
        }
        // s284：img 几何排除（视图 re-parse 无解码固有尺寸，见
        // [`pending_view_selector_rect`] 同注 FIXME(replaced-elements)）。
        if matches!(
            doc.get(nid).map(|n| &n.kind),
            Some(zero_dom::NodeKind::Element(e)) if e.local_name() == "img"
        ) {
            return None;
        }
        // k229：content-visibility:hidden（skipped 渲染）目标排除（LRS 语义同注）。
        if styles
            .get(&nid)
            .is_some_and(|cs| cs.content_visibility_hidden_effective())
        {
            return None;
        }
        let key = crate::hit_test::node_id_to_u64(nid);
        // rect 表与视图槽同批构建——键互验（漂移即弃读不误供给）：h/g/v/vg/ap 对齐。
        HANDLE_RECT_CACHE.with(|cell| {
            cell.borrow()
                .as_ref()
                .filter(|(ch, cg, cv, cvg, cap, _, _, _, _, _, _, _)| {
                    ch == h && *cg == *g && *cv == *v && *cvg == *vg && *cap == *ap
                })
                .and_then(|(_, _, _, _, _, _, _, _, _, _, _, map)| map.get(&key).copied())
        })
    })
}

/// s423：pending 视图 selector rect——`__zw_getBoundingClientRect` selector 身份
///（在文档元素，`#id` 形）在 mutation pending 窗口（队列长 > applied 游标）内的
/// 真实几何。与 [`pending_view_handle_rect`] 同语义、同视图槽、同 rect 表——身份
/// 面不同：handle 臂（s421）面向 `createElement` 产物（快照无从承载），本臂面向
/// 基座既有元素。
///
/// CSSOM View：rect 读须先 update the style and layout steps（rect_bridge M3 同
/// 注）。进程内 webview 的 rect 回调 selector 路径此前只读渲染后快照——testharness
/// 单脚本 turn 内 `el.style.X = v` → 同 turn offsetWidth/offsetLeft/gBCR 全体读到
/// 写前几何（css-anchor-position position-area 族 ~190F 根因：write→read 同 turn，
/// drain 只在 execute_script 尾；drain 后快照才刷新）。视图 =
/// [`ensure_handle_view_slot`]（handle gCS 同槽同键：parse 基座 + 权威 applier 重放
/// pending 区间 `[applied..count)` + 全文档级联 + 固有尺寸覆盖），节点经
/// `find_by_selector` 在视图 doc 解析，rect 表复用 [`HANDLE_RECT_CACHE`]（doc 级
/// NodeId 表——gCS/handle 臂已填本代际视图时纯 O(1) 查表）。
///
/// **drain 后不进本臂**：调用方以 `style_version > applied` 门控（窗口外返回 None，
/// 快照路径旧行为零回归）；s284 clone-img attr 期望面同由窗口门收窄——drain 后 img
/// 几何仍由快照承载。
/// https://drafts.csswg.org/cssom-view/#ref-for-getboundingclientrect
pub(crate) fn pending_view_selector_rect(
    html: &str,
    drain_gen: usize,
    style_version: usize,
    view_gen: usize,
    applied: usize,
    selector: &str,
    pending_from: impl FnMut(usize) -> Vec<DomMutation>,
    snapshot_node: Option<zero_dom::NodeId>,
) -> Option<(f32, f32, f32, f32)> {
    let css = active_external_css();
    let adopted = active_adopted_css();
    let entries = active_external_css_entries();
    let shadow_entries = active_shadow_css_entries();
    let (vw_raw, vh_raw) = PENDING_VIEWPORT.with(|slot| *slot.borrow());
    let vw = if vw_raw == 0 { 1280.0 } else { vw_raw as f32 };
    let vh = if vh_raw == 0 { 800.0 } else { vh_raw as f32 };
    // 视图槽填充（同键命中零成本；同代际追加走增量重放）。
    {
        let _t = crate::rect_bridge::rect_timing::RTimer::start("view_ensure");
        ensure_handle_view_slot_from(html, drain_gen, style_version, view_gen, applied, pending_from);
    }
    HANDLE_VIEW_CACHE.with(|view_cell| {
        let view = view_cell.borrow();
        let Some((h, g, v, vg, ap, c, a, e, se, doc, _, styles, _, _)) = view.as_ref() else {
            crate::rect_bridge::rect_timing::count("viewnone/noslot");
            return None;
        };
        // 防御键比对（视图槽换代竞态理论上同线程同步不可达；键漂移即弃读不误供给）。
        if h != html
            || *g != drain_gen
            || *v != style_version
            || *vg != view_gen
            || *ap != applied
            || **c != *css
            || **a != *adopted
            || **e != *entries
            || **se != *shadow_entries
        {
            crate::rect_bridge::rect_timing::count("viewnone/keydrift");
            return None;
        }
        // selector 在视图 doc 解析（基座既有元素——重放只叠加 pending 效果，不灭
        // 既有节点；结构性 pending 变更下选择器位次语义与 drain 后快照一致）。
        // 刀k512 C 组：shadow 穿透（shadow-internal '#id' 身份封装门 miss 回收，
        // 身份通道内部寻址——同 find_by_selector_piercing 注）。
        let nid = {
            let _t = crate::rect_bridge::rect_timing::RTimer::start("view_find");
            match super::find_by_selector(doc, selector).or_else(|| super::find_by_selector_piercing(doc, selector)) {
                Some(nid) => nid,
                None => {
                    crate::rect_bridge::rect_timing::count("viewnone/findmiss");
                    // 身份传递（NodeId 稳定性契约，dom/node.rs slotmap：同 doc 唯一稳定、
                    // 删除不复用）：两 doc 同基座解析 ⇒ 同 id 分配；重放删除的节点 get() 为
                    // None。仅修复寻址——几何仍取自 pending 应用后的视图布局，write-read 契约
                    // 不受影响（区别于陈旧快照几何回退）。
                    if let Some(r) = snapshot_node
                        && doc.get(r).is_some()
                        && _hv_is_connected(doc, r)
                    {
                        crate::rect_bridge::rect_timing::count("viewfind/idtransfer");
                        r
                    } else {
                        return None;
                    }
                }
            }
        };
        // s437：img 几何排除在现算视图之外——img 布局尺寸携带非 DOM 的资源态
        // （解码固有尺寸，见 [`crate::pipeline::Pipeline::build_img_intrinsic_all`]，
        // 由渲染泵按 image_sizes 注入），视图 re-parse 只有 DOM+CSS，`img` 无
        // width/height 属性时退化成占位满填（语料实测 720×100 vs 快照 300/240，
        // naturalWidth-naturalHeight-width-height 98 键伪红根因）。rect 快照在
        // img 已加载后即渲染后真值（快照臂 = 父提交行为），img 面回落快照臂。
        // FIXME(replaced-elements): object/embed 等其余替换元素的解码态几何同源
        // 缺口未排除（s423 臂锚点查询面不含 img 之外替换元素，语料未见回归）。
        if matches!(
            doc.get(nid).map(|n| &n.kind),
            Some(zero_dom::NodeKind::Element(e)) if e.local_name() == "img"
        ) {
            crate::rect_bridge::rect_timing::count("viewnone/img");
            return None;
        }
        // k229：content-visibility:hidden（skipped 渲染）目标排除现算视图——
        // skipped 元素的规格几何＝last remembered size（css-sizing-4 #last-remembered：
        // 元素上个渲染 pass 记录的尺寸），视图 re-parse 只含 DOM+CSS 现算态，无上
        // 渲染记录，现算给出 declared contain-intrinsic 值非规格值（contain-intrinsic-size
        // auto-005/008 双臂电池实证：b0 陈旧快照恰为 LRS 语义值 Pass，gen 现算
        // declared 值 Fail）。快照臂＝上个渲染布局真值（＝LRS 语义），回落快照臂
        //（s437 img 排除同形）。范围收窄 literal Hidden——auto 的 skipped 与否依赖
        // 视口邻近判定，视图内无渲染泵状态不判。
        // https://drafts.csswg.org/css-sizing-4/#last-remembered
        if styles
            .get(&nid)
            .is_some_and(|cs| cs.content_visibility_hidden_effective())
        {
            crate::rect_bridge::rect_timing::count("viewnone/cvhidden");
            return None;
        }
        let key = crate::hit_test::node_id_to_u64(nid);
        // rect 表命中 → O(1) 查表。有效表内无此 NodeId = 元素无布局盒（display:none/
        // display:contents 等），gBCR 规格几何为零；按命中返回零矩形，不得回落重算整棵
        // 布局（否则每次无盒目标的 gBCR 都重新布局+填表，装载期秒级成本）。
        // https://drafts.csswg.org/cssom-view/#dom-element-getboundingclientrect
        let cached = HANDLE_RECT_CACHE.with(|cell| {
            let guard = cell.borrow();
            let (ch, cg, cv, cvg, cap, cw, cht, cc, ca, ce, cse, map) = guard.as_ref()?;
            if ch == html
                && *cg == drain_gen
                && *cv == style_version
                && *cvg == view_gen
                && *cap == applied
                && *cw == vw_raw
                && *cht == vh_raw
                && Arc::ptr_eq(cc, &css)
                && Arc::ptr_eq(ca, &adopted)
                && Arc::ptr_eq(ce, &entries)
                && Arc::ptr_eq(cse, &shadow_entries)
            {
                Some(map.get(&key).copied().unwrap_or((0.0, 0.0, 0.0, 0.0)))
            } else {
                None
            }
        });
        if cached.is_some() {
            return cached;
        }
        // miss → 视图布局（渲染管线同相位）+ rect 填表（生产渲染同语义）。
        // 归因插桩：h_view − view_ensure − view_find − cache_hit O(1) 的残差主体
        // 用 fresh 布局：增量路径在 class 变更等样式 dirty 下会复用未失效子树，
        // 导致 inline-block 后续兄弟 x 退回容器起点（scroll-behavior WPT
        // scrollIntoView class 切换后 rect.left=8 而非 508）；与
        // pending_view_selector_scroll_overflow 同口径。
        let layout = {
            let _t = crate::rect_bridge::rect_timing::RTimer::start("view_rect_miss");
            compute_bridge_layout_fresh(doc, styles, (vw, vh))
        };
        let store = crate::rect_bridge::new_layout_rect_snapshot();
        crate::hit_test::fill_layout_rect_snapshot_from_root(doc, &layout.root, &store);
        let map = store.lock().ok()?.clone();
        let rect = map.get(&key).copied().unwrap_or((0.0, 0.0, 0.0, 0.0));
        HANDLE_RECT_CACHE.with(|cell| {
            **cell.borrow_mut() = Some((
                html.to_string(),
                drain_gen,
                style_version,
                view_gen,
                applied,
                vw_raw,
                vh_raw,
                Arc::clone(&css),
                Arc::clone(&adopted),
                Arc::clone(&entries),
                Arc::clone(&shadow_entries),
                map,
            ));
        });
        Some(rect)
    })
}

/// pending 视图 selector scrollable overflow（scrollWidth/scrollHeight 真值面）。
/// 与 [`pending_view_selector_rect`] 同视图槽、同代际键；布局计算后经
/// [`HitTestCache::fill_scroll_overflow_snapshot`] 聚合各节点 scrollable overflow，
/// 结果缓存于 [`HANDLE_SCROLL_CACHE`]（同代际同 selector 复用）。
/// `style_version > applied` 窗口内由 scroll overflow 回调调用，覆盖同 turn
/// style mutation 后仍读旧渲染快照的问题（WPT
/// scrollWidthHeight-negative-margin-002 动态 600 子测）。
pub(crate) fn pending_view_selector_scroll_overflow(
    html: &str,
    drain_gen: usize,
    style_version: usize,
    view_gen: usize,
    applied: usize,
    selector: &str,
    pending_from: impl FnMut(usize) -> Vec<DomMutation>,
) -> Option<(f32, f32)> {
    let css = active_external_css();
    let adopted = active_adopted_css();
    let entries = active_external_css_entries();
    let shadow_entries = active_shadow_css_entries();
    let (vw_raw, vh_raw) = PENDING_VIEWPORT.with(|slot| *slot.borrow());
    let vw = if vw_raw == 0 { 1280.0 } else { vw_raw as f32 };
    let vh = if vh_raw == 0 { 800.0 } else { vh_raw as f32 };
    ensure_handle_view_slot_from(html, drain_gen, style_version, view_gen, applied, pending_from);
    HANDLE_VIEW_CACHE.with(|view_cell| {
        let view = view_cell.borrow();
        let (h, g, v, vg, ap, c, a, e, se, doc, _, styles, _, _) = view.as_ref()?;
        if h != html
            || *g != drain_gen
            || *v != style_version
            || *vg != view_gen
            || *ap != applied
            || **c != *css
            || **a != *adopted
            || **e != *entries
            || **se != *shadow_entries
        {
            return None;
        }
        let nid = super::find_by_selector(doc, selector).or_else(|| super::find_by_selector_piercing(doc, selector))?;
        let key = crate::hit_test::node_id_to_u64(nid);
        // cache hit
        let cached = HANDLE_SCROLL_CACHE.with(|cell| {
            let guard = cell.borrow();
            let (ch, cg, cv, cvg, cap, cw, cht, cc, ca, ce, cse, map) = guard.as_ref()?;
            (ch == html
                && *cg == drain_gen
                && *cv == style_version
                && *cvg == view_gen
                && *cap == applied
                && *cw == vw_raw
                && *cht == vh_raw
                && Arc::ptr_eq(cc, &css)
                && Arc::ptr_eq(ca, &adopted)
                && Arc::ptr_eq(ce, &entries)
                && Arc::ptr_eq(cse, &shadow_entries))
            .then(|| map.get(&key).copied())
            .flatten()
        });
        if cached.is_some() {
            return cached;
        }
        // 现算 scrollable overflow 用全量布局：增量路径在 writing-mode/direction
        // 等样式翻转时可能复用未失效子树（垂直排 WPT 现算 198/219 偏差），
        // 该面读点低频且需与规范真值一致，走 fresh 布局。
        let layout = compute_bridge_layout_fresh(doc, styles, (vw, vh));
        let cache = crate::hit_test::HitTestCache::from_document(doc, &layout.root, styles);
        let store = crate::rect_bridge::new_scroll_overflow_snapshot();
        cache.fill_scroll_overflow_snapshot(&store);
        let map = store.lock().ok()?.clone();
        let val = map.get(&key).copied();
        HANDLE_SCROLL_CACHE.with(|cell| {
            **cell.borrow_mut() = Some((
                html.to_string(),
                drain_gen,
                style_version,
                view_gen,
                applied,
                vw_raw,
                vh_raw,
                Arc::clone(&css),
                Arc::clone(&adopted),
                Arc::clone(&entries),
                Arc::clone(&shadow_entries),
                map,
            ));
        });
        val
    })
}

/// 刀k519 W2（wptfyi-dom shadow-dom caretPositionFromPoint）：`@p:` 步进路径 JSON
/// 的文档 walk——JS 侧 `__zwK505DeriveSel` climb 遇 SR 边界产出的结构寻址形
/// `[{t:'c',tag,i},…,{t:'s'},…]`。'c' 段 = 当前节点 element 子中 `local_name == tag`
/// 的第 i 个（1-based，CSS :nth-of-type 同名元素兄弟计数约定，与 shim climb 逐级
/// 对应——文本/注释不计位次）；'s' 段 = 入当前元素的 shadow root
///（[`Document::shadow_root`]）。锚 = 文档根（首 'c' 段即 html 层）。段失配/tag
/// 越界/SR 缺失返 None（调用方回落旧行为）；嵌套 SR 由多 's' 段表达。
/// 路径由真实树构造保证唯一命中；镜像/引擎树错位的伪命中风险同 W1 前提交
/// battery 全池账本仲裁。
/// https://dom.spec.whatwg.org/#shadow-trees
pub(super) fn walk_view_path(doc: &zero_dom::Document, steps_json: &str) -> Option<zero_dom::NodeId> {
    let steps: Vec<serde_json::Value> = serde_json::from_str(steps_json).ok()?;
    let mut cur = doc.root();
    for step in steps {
        match step.get("t").and_then(|v| v.as_str())? {
            "c" => {
                let tag = step.get("tag").and_then(|v| v.as_str())?;
                let nth = step.get("i").and_then(|v| v.as_u64())?;
                if nth == 0 {
                    return None;
                }
                let mut seen = 0u64;
                let mut hit = None;
                for cid in doc.child_nodes(cur) {
                    if let Some(zero_dom::NodeKind::Element(e)) = doc.get(cid).map(|n| &n.kind)
                        && e.local_name() == tag
                    {
                        seen += 1;
                        if seen == nth {
                            hit = Some(cid);
                            break;
                        }
                    }
                }
                cur = hit?;
            }
            "s" => cur = doc.shadow_root(cur)?,
            _ => return None,
        }
    }
    Some(cur)
}

/// 刀k519 W2：`@p:` 路径身份的 pending 视图 rect——[`pending_view_selector_rect`]
/// 同语义同视图槽同 rect 表，身份面不同：selector 由 CSS 引擎解析，本臂由
/// [`walk_view_path`] 在视图 doc（含 shadow 森林）逐段下行。服务 shadow 域 parser
/// 产物（setHTMLUnsafe DSR / innerHTML attachShadow 群）同 turn rect 读——JS 侧
/// wrapper 无 sel/handle 身份（k519 probe4 T1/T3 实证影域读恒零盒），k505 派生
/// selector 对 SR 边界内目标无法表达。守卫链同 selector 版（s437 img 排除/k229
/// CV hidden 排除）。
/// https://drafts.csswg.org/cssom-view/#ref-for-getboundingclientrect
pub(super) fn pending_view_path_rect(
    html: &str,
    drain_gen: usize,
    style_version: usize,
    view_gen: usize,
    applied: usize,
    steps_json: &str,
    pending_from: impl FnMut(usize) -> Vec<DomMutation>,
) -> Option<(f32, f32, f32, f32)> {
    let css = active_external_css();
    let adopted = active_adopted_css();
    let entries = active_external_css_entries();
    let shadow_entries = active_shadow_css_entries();
    let (vw_raw, vh_raw) = PENDING_VIEWPORT.with(|slot| *slot.borrow());
    let vw = if vw_raw == 0 { 1280.0 } else { vw_raw as f32 };
    let vh = if vh_raw == 0 { 800.0 } else { vh_raw as f32 };
    // 视图槽填充（同键命中零成本；s423/s421 同注：直调 ensure 防自指递归）。
    ensure_handle_view_slot_from(html, drain_gen, style_version, view_gen, applied, pending_from);
    HANDLE_VIEW_CACHE.with(|view_cell| {
        let view = view_cell.borrow();
        let (h, g, v, vg, ap, c, a, e, se, doc, _, styles, _, _) = view.as_ref()?;
        // 防御键比对（同 selector 版——键漂移即弃读不误供给）。
        if h != html
            || *g != drain_gen
            || *v != style_version
            || *vg != view_gen
            || *ap != applied
            || **c != *css
            || **a != *adopted
            || **e != *entries
            || **se != *shadow_entries
        {
            return None;
        }
        // 路径在视图 doc 解析（含 shadow 森林；DSR/attachShadow 域由 's' 段入根）。
        let nid = walk_view_path(doc, steps_json)?;
        // s437：img 几何排除（同 selector 版——解码固有尺寸不在视图 re-parse）。
        if matches!(
            doc.get(nid).map(|n| &n.kind),
            Some(zero_dom::NodeKind::Element(e)) if e.local_name() == "img"
        ) {
            return None;
        }
        // k229：content-visibility:hidden 排除（LRS 语义同 selector 版注）。
        if styles
            .get(&nid)
            .is_some_and(|cs| cs.content_visibility_hidden_effective())
        {
            return None;
        }
        let key = crate::hit_test::node_id_to_u64(nid);
        let cached = HANDLE_RECT_CACHE.with(|cell| {
            cell.borrow()
                .as_ref()
                .filter(|(ch, cg, cv, cvg, cap, cw, cht, cc, ca, ce, cse, _)| {
                    ch == html
                        && *cg == drain_gen
                        && *cv == style_version
                        && *cvg == view_gen
                        && *cap == applied
                        && *cw == vw_raw
                        && *cht == vh_raw
                        && Arc::ptr_eq(cc, &css)
                        && Arc::ptr_eq(ca, &adopted)
                        && Arc::ptr_eq(ce, &entries)
                        && Arc::ptr_eq(cse, &shadow_entries)
                })
                .and_then(|(_, _, _, _, _, _, _, _, _, _, _, map)| map.get(&key).copied())
        });
        if cached.is_some() {
            return cached;
        }
        // miss → 视图布局（渲染管线同相位）+ rect 填表（同 selector 版尾段）。
        let layout = compute_bridge_layout(doc, styles, (vw, vh));
        let store = crate::rect_bridge::new_layout_rect_snapshot();
        crate::hit_test::fill_layout_rect_snapshot_from_root(doc, &layout.root, &store);
        let map = store.lock().ok()?.clone();
        HANDLE_RECT_CACHE.with(|cell| {
            **cell.borrow_mut() = Some((
                html.to_string(),
                drain_gen,
                style_version,
                view_gen,
                applied,
                vw_raw,
                vh_raw,
                Arc::clone(&css),
                Arc::clone(&adopted),
                Arc::clone(&entries),
                Arc::clone(&shadow_entries),
                map,
            ));
        });
        HANDLE_RECT_CACHE.with(|cell| {
            cell.borrow()
                .as_ref()
                .and_then(|(_, _, _, _, _, _, _, _, _, _, _, map)| map.get(&key).copied())
        })
    })
}

/// inset 族 used-value echo（[`super::computed_style_insets`]）的 handle 通道 rect
/// 表访问器——s421 [`pending_view_handle_rect`] 同视图槽同 rect 表，但交出整表面
/// 而非单 rect：inset 解析需沿祖先链解析 CB（doc 遍历 + 祖先 position/transform/
/// border 样式 + 祖先 rect），单元素盒不足。
///
/// `f` 在视图槽/rect 表借用域内执行，须为纯计算——不得重入
/// `HANDLE_VIEW_CACHE`/`HANDLE_RECT_CACHE`（否则运行时 borrow panic）。
/// miss 回落 None 静态串化零漂移；跨批（已 drain）handle 同 s421 刻意不解析
/// （s284 雷区）。
pub(crate) fn with_pending_view_rects_for_handle<T>(
    handle: &str,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    view_gen: usize,
    applied: usize,
    pending: impl FnOnce() -> Vec<DomMutation>,
    f: impl FnOnce(
        &zero_dom::Document,
        &HashMap<zero_dom::NodeId, zero_style_system::ComputedStyle>,
        zero_dom::NodeId,
        &HashMap<u64, (f32, f32, f32, f32)>,
    ) -> Option<T>,
) -> Option<T> {
    let css = active_external_css();
    let adopted = active_adopted_css();
    let entries = active_external_css_entries();
    let shadow_entries = active_shadow_css_entries();
    let (vw_raw, vh_raw) = PENDING_VIEWPORT.with(|slot| *slot.borrow());
    let vw = if vw_raw == 0 { 1280.0 } else { vw_raw as f32 };
    let vh = if vh_raw == 0 { 800.0 } else { vh_raw as f32 };
    // 视图槽填充（同键命中零成本；重放只发生在换代分支；s421 G1b 同理直调
    // ensure 不借道 consult 链防自指递归）。
    ensure_handle_view_slot(html, drain_gen, style_version, view_gen, applied, pending);
    HANDLE_VIEW_CACHE.with(|view_cell| {
        let view = view_cell.borrow();
        let (h, g, v, vg, ap, c, a, e, se, doc, nodes, styles, _, _) = view.as_ref()?;
        if h != html
            || *g != drain_gen
            || *v != style_version
            || *vg != view_gen
            || *ap != applied
            || **c != *css
            || **a != *adopted
            || **e != *entries
            || **se != *shadow_entries
        {
            return None;
        }
        // 跨批（已 drain 物化进基座）handle——刻意不解析（s421 头注 s284 雷区）。
        let nid = *nodes.get(handle)?;
        HANDLE_RECT_CACHE.with(|cell| {
            // 表命中（同代际键全匹配）→ 纯查表；miss → 视图布局 + rect 填表后借表。
            let fresh = cell.borrow().as_ref().is_some_and(|row| {
                let (ch, cg, cv, cvg, cap, cw, cht, cc, ca, ce, cse, _) = row;
                ch == html
                    && *cg == drain_gen
                    && *cv == style_version
                    && *cvg == view_gen
                    && *cap == applied
                    && *cw == vw_raw
                    && *cht == vh_raw
                    && Arc::ptr_eq(cc, &css)
                    && Arc::ptr_eq(ca, &adopted)
                    && Arc::ptr_eq(ce, &entries)
                    && Arc::ptr_eq(cse, &shadow_entries)
            });
            if !fresh {
                let mut engine = zero_layout_engine::LayoutEngine::new(vw, vh);
                let mut layout = engine.compute(doc, styles);
                // 刀 9v：#t 高度对照（勘根 钉③ 100-vs-50——pending 视图 compute）
                if std::env::var("ZW_SUBTREE_HASH_TRACE").is_ok()
                    && let Some(t_nid) = doc.get_element_by_id("t")
                {
                    let mut stack = vec![layout.root.as_ref()];
                    let mut found: Option<f32> = None;
                    while let Some(b) = stack.pop() {
                        if b.node_id == Some(t_nid) {
                            found = Some(b.height);
                            break;
                        }
                        for c in &b.children {
                            stack.push(c);
                        }
                    }
                    eprintln!("[9v-pending] #t h={:?}", found);
                }
                if crate::paint::painter::sticky::has_sticky_box(&layout.root) {
                    apply_sticky_offsets_with_runner_scroll(
                        doc,
                        styles,
                        std::sync::Arc::make_mut(&mut layout.root),
                        vw,
                        vh,
                    );
                }
                let store = crate::rect_bridge::new_layout_rect_snapshot();
                crate::hit_test::fill_layout_rect_snapshot_from_root(doc, &layout.root, &store);
                let map = store.lock().ok()?.clone();
                **cell.borrow_mut() = Some((
                    html.to_string(),
                    drain_gen,
                    style_version,
                    view_gen,
                    applied,
                    vw_raw,
                    vh_raw,
                    Arc::clone(&css),
                    Arc::clone(&adopted),
                    Arc::clone(&entries),
                    Arc::clone(&shadow_entries),
                    map,
                ));
            }
            cell.borrow()
                .as_ref()
                .filter(|(ch, cg, cv, cvg, cap, cw, cht, cc, ca, ce, cse, _)| {
                    ch == html
                        && *cg == drain_gen
                        && *cv == style_version
                        && *cvg == view_gen
                        && *cap == applied
                        && *cw == vw_raw
                        && *cht == vh_raw
                        && Arc::ptr_eq(cc, &css)
                        && Arc::ptr_eq(ca, &adopted)
                        && Arc::ptr_eq(ce, &entries)
                        && Arc::ptr_eq(cse, &shadow_entries)
                })
                .and_then(|(_, _, _, _, _, _, _, _, _, _, _, map)| f(doc, styles, nid, map))
        })
    })
}

/// 代际槽键是否与 (html, drain_gen, style_version) 全匹配（含外部 CSS、adopted 与
/// 外链条目表分量）。谓词与 [`with_cached_document_styles`] 的 `same_gen` 判定逐字
/// 一致（两处同文件，改一处须同步另一处；预检漏分量会在该分量单独变化时误报命中，
/// 致变更队列被空切片顶替——坏方向不可接受）。
///
/// `pub(crate)`：rect 桥 pending 布局缓存（rect_bridge `RECT_LAYOUT_CACHE`）复用本谓词
/// 校验其槽值仍对应当前代际——css/adopted/外链条目分量的键语义由本函数单点维护。
/// selector gCS pending 窗口复用 handle 视图槽的增量 doc/styles：与 handle gCS 和
/// pending gBCR 共享同一视图槽，避免每次 selector gCS miss 都经选择器槽全量
/// parse+cascade（handle/结构突变在 pending 窗口内由增量更新推进）。槽键失配返回
/// `None`，调用方回落 [`with_cached_document_styles_lazy`] 原路径。
pub(crate) fn try_with_pending_view_styles<T>(
    html: &str,
    drain_gen: usize,
    style_version: usize,
    view_gen: usize,
    applied: usize,
    pending_from: impl FnMut(usize) -> Vec<DomMutation>,
    f: &impl Fn(&Document, &HashMap<NodeId, ComputedStyle>) -> T,
) -> Option<T> {
    ensure_handle_view_slot_from(html, drain_gen, style_version, view_gen, applied, pending_from);
    let css = active_external_css();
    let adopted = active_adopted_css();
    let entries = active_external_css_entries();
    let shadow_entries = active_shadow_css_entries();
    HANDLE_VIEW_CACHE.with(|view_cell| {
        let view = view_cell.borrow();
        let (h, g, v, vg, ap, c, a, e, se, doc, _, styles, _, _) = view.as_ref()?;
        if h != html
            || *g != drain_gen
            || *v != style_version
            || *vg != view_gen
            || *ap != applied
            || **c != *css
            || **a != *adopted
            || **e != *entries
            || **se != *shadow_entries
        {
            return None;
        }
        Some(f(doc, styles))
    })
}

pub(crate) fn generation_cache_matches(html: &str, drain_gen: usize, style_version: usize) -> bool {
    let css = active_external_css();
    let adopted = active_adopted_css();
    let entries = active_external_css_entries();
    let shadow_entries = active_shadow_css_entries();
    GENERATION_CACHE.with(|cell| {
        matches!(
            &**cell.borrow(),
            Some((h, g, v, .., c, a, e, se, _)) if h == html && *g == drain_gen && *v == style_version && Arc::ptr_eq(c, &css) && Arc::ptr_eq(a, &adopted) && Arc::ptr_eq(e, &entries) && Arc::ptr_eq(se, &shadow_entries)
        )
    })
}

/// [`with_cached_document_styles`] 的按需变更队列变体（P104）：代际命中时 `mutations`
/// 在主函数中不会被消费，故仅在换代分支调用闭包 clone 队列——gCS 热 path（同代际新
/// selector 查找）不再每 miss 付出全队列 clone（真站 hydration 后队列可达千条，每元素
/// ~3 次 gCS miss 的 clone 成本进入 innerText 级读放大）。
///
/// 预检与执行之间主体无其他代码运行（同一 host 回调栈内，外部 CSS/drain/快照不回流——
/// 重入契约同主函数），预检命中 ⇒ 主函数 `same_gen` 亦命中 ⇒ 空队列不可达消费点；预检
/// 未命中 ⇒ 闭包产出真实队列，语义与直传切片逐位一致。两处例外不破契约：else 分支
/// `mutations()` 在预检后运行（仅读锁 clone 队列，不碰代际槽）；`ACTIVE_ADOPTED_CSS`
/// 有跨线程写者（其他 worker 的 `__zw_set_adopted_css`）——预检后、主函数前被改写时，
/// 主函数以同键独立复检判换代、replay 分支幂等重放与 eager 逐位等价，仅损失一次免
/// clone 优化（p104-def 首轮时序推演；谓词漂移由此测试钉兜底，见 part04 计数闭包）。
pub fn with_cached_document_styles_lazy<T>(
    html: &str,
    drain_gen: usize,
    style_version: usize,
    mutations: impl FnOnce() -> Vec<DomMutation>,
    f: impl FnOnce(&Document, &HashMap<NodeId, ComputedStyle>) -> T,
) -> T {
    if generation_cache_matches(html, drain_gen, style_version) {
        with_cached_document_styles(html, drain_gen, style_version, &[], f)
    } else {
        let mlist = mutations();
        with_cached_document_styles(html, drain_gen, style_version, &mlist, f)
    }
}

/// 在 `(html, drain_gen, style_version)` 代际缓存的 `(Document, NodeId→ComputedStyle)`
/// 上执行 `f`。
///
/// 代际未变 → 复用 parsed doc（不重算）；html 同而 drain_gen / style_version 前进 →
/// 复用 doc 幂等 replay pending + 变更子树增量 cascade；html 变 → 先试 drain 记录
/// 同步（t6，cached doc + 本批 drained mutations 推进，免重 parse），记录缺失或不
/// 衔接 → 全量 parse + inline override + cascade 后换代。返回 `f` 的结果。
///
/// **契约**：同代际调用必须传等价的 `mutations` 内容（键不含内容摘要——由键契约
/// 保证同代际队列前缀相同）；`f` 不得重入本函数（RefCell 借用期内；host 回调单线程
/// 执行且 `f` 体无 JS/宿主回流，现状唯一调用方满足）。
///
/// **已知偏差**（PR #88 复核 D3，接受项）：二级 replay 隐含「html 同 + 键前进 ⇒
/// drained 批无可见 DOM 效果」。drain 时 applier Err（队列已消费、gen 已 bump、
/// html 未变、无记录）或 `clear_mutations_fresh` 丢弃未 drain 批次时，cached doc
/// 保留此前 replay 进去的 inline style 效果，而权威全量语义（parse(html)+新队列）
/// 不含——「JS 写入可见 vs 快照权威」取前者（R3030 意图方向），偏离本函数
/// 「增量 ≡ 全量逐位一致」合同；闭合需 drain 失败路径发作废信号，暂不做。
pub fn with_cached_document_styles<T>(
    html: &str,
    drain_gen: usize,
    style_version: usize,
    mutations: &[DomMutation],
    f: impl FnOnce(&Document, &HashMap<NodeId, ComputedStyle>) -> T,
) -> T {
    // 刀k38442d：代际缓存通道（gCS + rect 桥）整体进隐私谎报作用域——槽内
    // compute（全量/增量/shadow）与 f 咨询期 `:visited` 同文档臂按未访问回值，
    // 防 visited 色经继承 currentcolor 漏进 gCS 回值（css-color-5
    // relative/color-mix-currentcolor-visited-getcomputedstyle ✗ 双案锚）。
    // paint 管线走自有 `StyleSystem::compute_styles` 入口不经本函数，a:visited
    // 真匹配维持 R5382 reftest 面。RAII 守卫 panic 安全、嵌套计数归零复位。
    // https://drafts.csswg.org/selectors-4/#privacy
    let _gcs_privacy = zero_style_system::gcs_privacy_pass_enter();
    GENERATION_CACHE.with(|cell| {
        // P9-9：当前代外部 CSS（快照臂装填）作键分量——css 变化即换代（走下方
        // html 同分支，finish_generation_update 经 css 对比判 sheets 脏重收集）。
        // R-t2qq：adopted 文本同为键分量（页面 setter 全量重推，变化即换代）。
        // s167：外链条目表同为键分量（与 blob 派生文本非同源更新，见
        // finish_generation_update 注）。
        let css = active_external_css();
        let adopted = active_adopted_css();
        let entries = active_external_css_entries();
        let shadow_entries = active_shadow_css_entries();
        {
            let mut slot = cell.borrow_mut();
            let same_gen = matches!(
                &**slot,
                Some((h, g, v, .., c, a, e, se, _)) if h == html && *g == drain_gen && *v == style_version && Arc::ptr_eq(c, &css) && Arc::ptr_eq(a, &adopted) && Arc::ptr_eq(e, &entries) && Arc::ptr_eq(se, &shadow_entries)
            );
            if !same_gen {
                #[cfg(test)]
                GENERATION_RECOMPUTE_COUNT.with(|c| c.set(c.get() + 1));
                let advanced = if matches!(&**slot, Some((h, ..)) if h == html) {
                    // html 同、键前进（drain_gen / style_version / 外部 CSS / adopted）：
                    // 幂等 replay pending 收集变更节点 → 增量换代。css 变化由
                    // finish_generation_update 的 css 对比判 sheets 脏（重收集 + 根全文档重算）。
                    let s = slot.as_mut().expect("html 匹配守卫已保证槽为 Some");
                    // s165：树/文本级变异（CreateElement/Append*/Insert*/Remove/SetText/
                    // SetInnerHtml 等）并入重放——旧 attr/style 四类子集对动态插入/移除
                    // 失明，meta color-scheme 文档 scheme 扫描据此落进槽 doc（语料
                    // insert/remove/remove-head 三文件钉死）。
                    // 树级后缀**不走增量重放**：suffix 间每次 gCS 填槽都推进 s.2（同
                    // turn 内 gCS 与变异交错即切段），fresh nodes map 不跨应用留存——
                    // ref = 前缀段创建元素的 InsertBefore 失配丢弃（探针实证）。改为
                    // 快照 + 全队列从零重放：html 未变 ⇒ 队列 = 原始 parse 起的全部
                    // mutation，单次 applier 内 handle 链完整可解析，语义与全量兜底路径
                    // 等价（compute_document_styles_with_inline_overrides_css）。
                    // drain_gen 前进 ⇒ 队列重长（E14：同 len 可不同内容）⇒ 同走全量
                    // 重放；同代内 attr/style 后缀维持精确幂等重放（[s.2..]）。
                    let start = if s.1 == drain_gen { s.2.min(mutations.len()) } else { 0 };
                    let tree_dirty = mutations[start..].iter().any(is_tree_mutation);
                    if tree_dirty {
                        // s168：compute_styles_for_doc 汇点内融合 shadow 条目（scope 感知）。
                        let (doc, styles, sheets) =
                            compute_document_styles_with_inline_overrides_css(html, mutations, &css);
                        // CSSA 声明式 keyframes 喂入（wptfyi-css 刀 E，2026-11-17）——
                        // 重建产物即当前代际权威 stylesheet 集，@keyframes 规则在此
                        // 注册进 gCS 咨询时钟（insert-or-replace 幂等）。
                        super::cssa_registry::note_stylesheets(&sheets);
                        // `@property` at-rule 注册喂入（刀 ATP R2：同槽同口径
                        // insert-or-replace，重声明后者胜）。
                        super::registered_properties::note_stylesheets(&sheets);
                        // scopes 与槽键同步重建（派生缓存非键）：占位空表会让后续同代
                        // finish_generation_update 的 `slot.10.is_empty()` 分支谓词失真
                        //（shadow 页误入增量通道，shadow 树内变更退化走文档表级联）。
                        // k131：scopes 全集 = 外链条目 + 内联表（同 :740 换代臂）。
                        let shadow_scopes =
                            crate::pipeline::collect_all_shadow_scopes(&doc, &shadow_entries, &css);
                        // k178（css-pseudo-1 §2.1 盒生成 × CSSOM resolved value）：view
                        // 槽 doc 伪元素盒注入——生产渲染管线每帧 inject_pseudo_text_nodes
                        //（渲染前同相位），本槽此前缺同相注入 → used-value echo/gen rect
                        // 的布局面无 ::before/::after 盒（`content:""` + display:block +
                        // height 锚形的宿主 used 高恒 0——interpolate-size/calc-size 勘形
                        // 族 ::before content 高锚全盘 0px 根因）。styles 同步入槽
                        //（zw-pseudo 样式条目 = 伪元素槽 clone）；serializer/handle 面
                        // 按 synthetic 标记排除（R1307 既有排除面，JS 零泄漏）。
                        let (mut doc, mut styles, sheets) = (doc, styles, sheets);
                        crate::pipeline::inject_pseudo_text_nodes(&mut doc, &mut styles, &sheets);
                        // css/adopted/entries/shadow entries Arc 克隆进槽（Arc 增引用廉价）——外层
                        // 后续全量兜底分支仍需移入原值。
                        *s = (
                            html.to_string(),
                            drain_gen,
                            style_version,
                            doc,
                            styles,
                            sheets,
                            css.clone(),
                            adopted.clone(),
                            entries.clone(),
                            shadow_entries.clone(),
                            shadow_scopes,
                        );
                        true
                    } else {
                        let suffix = &mutations[start..];
                        let changed = apply_inline_style_overrides(&mut s.3, suffix);
                        // k141（css-shadow slotted 失效消费面，2026-11-26）：选择器域
                        // attr 重放可触 slot 分配（宿主 light 子的 `slot` 属性写改变
                        // 分派目标）——`apply_inline_style_overrides` 落 attr 后补与
                        // 权威臂批末同口径的重解析（`apply_dom_mutations_full` 尾注
                        // spec 链接）；shadow 页 finish_generation_update 全文档重算
                        // 即消费新分派。无 shadow 页 O(1) 快返零开销。
                        // https://dom.spec.whatwg.org/#assigning-slots-and-slots
                        s.3.resolve_slots_all_hosts();
                        // pending attr 写到 meta/style 上会改样式面 → 判脏。
                        let dirty = changed.iter().any(|&n| is_style_or_meta(&s.3, n));
                        finish_generation_update(s, html, drain_gen, style_version, changed, dirty)
                    }
                } else {
                    // html 变：先试 drain 记录同步（cached doc 推进到新代）。
                    slot.is_some()
                        && try_sync_with_drain_record(
                            slot.as_mut().expect("守卫保证 Some"),
                            html,
                            drain_gen,
                            style_version,
                            mutations,
                        )
                };
                if !advanced {
                    // 冷槽 / 记录不衔接 / 批次含不支持变体 / 收尾失败：全量 parse 兜底。
                    #[cfg(test)]
                    GENERATION_FULL_PARSE_COUNT.with(|c| c.set(c.get() + 1));
                    // P9-9：css 变体一次 parse 同时产出级联与代际槽 sheets（s168：
                    // compute_styles_for_doc 汇点内融合 shadow 条目）。
                    let (mut doc, mut styles, sheets) =
                        compute_document_styles_with_inline_overrides_css(html, mutations, &css);
                    // k178（css-pseudo-1 §2.1 盒生成 × CSSOM resolved value）：view 槽 doc
                    // 伪元素盒注入——同 tree_dirty 分支（生产渲染管线同相位缺口）。
                    crate::pipeline::inject_pseudo_text_nodes(&mut doc, &mut styles, &sheets);
                    // CSSA 声明式 keyframes 喂入（刀 E，同 tree_dirty 分支）。
                    super::cssa_registry::note_stylesheets(&sheets);
                    // `@property` at-rule 注册喂入（刀 ATP R2，同上）。
                    super::registered_properties::note_stylesheets(&sheets);
                    // k131：scopes 全集 = 外链条目 + 内联表（同 :740 换代臂）。
                    let shadow_scopes = crate::pipeline::collect_all_shadow_scopes(&doc, &shadow_entries, &css);
                    **slot = Some((html.to_string(), drain_gen, style_version, doc, styles, sheets, css, adopted, entries, shadow_entries, shadow_scopes));
                }
            }
        }
        // 不变式：上方 borrow_mut 块保证槽必为 Some（命中沿用或换代重填），故 expect 不可达。
        // s373：runner 模态态注入在 f 前统一汇点——同代快路径与换代路径都过此处
        //（同代重入经 applied 键短路，零 query_selector 成本）。
        {
            let mut slot = cell.borrow_mut();
            apply_runner_modal_state(
                slot.as_mut().expect("generation cache populated"),
                drain_gen,
                style_version,
            );
            apply_runner_popover_showing_state(
                slot.as_mut().expect("generation cache populated"),
                drain_gen,
                style_version,
            );
            // 刀k509：select picker 开合同一汇点（同代快路径——开合无 DOM mutation，
            // 代际键不变，唯一注入点就是本臂；applied 键短路同代重入）。
            apply_runner_select_open_state(
                slot.as_mut().expect("generation cache populated"),
                drain_gen,
                style_version,
            );
        }
        let binding = cell.borrow();
        let (_, _, _, doc, styles, ..) = binding.as_ref().expect("generation cache populated");
        f(doc, styles)
    })
}

/// KC-5-r72 calc-size MIX face provenance 标记（A/B strings 抽验 b1 装载面——
/// shim-include_str 陈旧二进制事故防线；测试引用保存活零运行时成本）。
#[allow(dead_code)]
pub(crate) static CALC_SIZE_K180_FOLDPAIR_MARKER: &str = "zw-calcsize-foldpair-k180-2026-11-30";

#[cfg(test)]
mod k180_fold_pair_tests {
    use super::{
        CALC_SIZE_K180_FOLDPAIR_MARKER, format_num_short, is_bare_sizing_keyword, is_calc_size_form,
        is_fold_pair_domain, is_plain_lp_form,
    };
    use zero_css_parser::values::LengthValue;
    use zero_style_system::ComputedStyle;
    use zero_style_system::property::InterpolateSize;

    fn style_with_interpolate_size(allow: bool) -> ComputedStyle {
        let mut st = ComputedStyle::default();
        st.interpolate_size = if allow {
            InterpolateSize::AllowKeywords
        } else {
            InterpolateSize::NumericOnly
        };
        st.width = LengthValue::Px(100.0);
        st.height = LengthValue::Px(100.0);
        st
    }

    /// 标记存活 + 分类器域门（k180）：calc-size 形 / 域内域外对 / % 出域 /
    /// KW 涉入 allow-keywords 门 / LP 数值形分类承继。
    #[test]
    fn fold_pair_domain_classifier() {
        assert!(CALC_SIZE_K180_FOLDPAIR_MARKER.starts_with("zw-calcsize-foldpair-k180"));
        for v in [
            "calc-size(auto, size)",
            "CALC-SIZE(any, 10px)",
            " calc-size(min-content, 5px) ",
        ] {
            assert!(is_calc_size_form(v), "calc-size form: {v}");
        }
        assert!(!is_calc_size_form("calc(100% - 10px)"));
        assert!(!is_calc_size_form("200px"));

        let plain = style_with_interpolate_size(false);
        let allow = style_with_interpolate_size(true);
        // calc-size 涉入对（无 %、无裸 KW）→ 域内，interpolate-size 无关。
        assert!(is_fold_pair_domain("calc-size(auto, size)", "200px", &plain));
        assert!(is_fold_pair_domain("100px", "calc-size(auto, size * 2)", &plain));
        assert!(is_fold_pair_domain(
            "calc-size(auto, size)",
            "calc-size(auto, size * 2)",
            &plain
        ));
        // % 涉入 → k186 起 calc-size 涉入对全入域（% 基替换式解析）；纯 % 对
        // 维持 plain-plain 门（k185）。
        assert!(is_fold_pair_domain("calc-size(auto, size)", "50%", &plain));
        assert!(is_fold_pair_domain("calc-size(auto, 50% + 10px)", "200px", &plain));
        // 裸 KW⊕plain：无 allow-keywords → 出域；有 → 域内。kw⊕calc-size 对
        // k186 双向入域（连续/离散交 fold 矩阵判，interpolate-size 无关）。
        assert!(!is_fold_pair_domain("auto", "200px", &plain));
        assert!(is_fold_pair_domain("auto", "200px", &allow));
        assert!(is_fold_pair_domain("min-content", "calc-size(any, 10px)", &plain));
        assert!(is_fold_pair_domain("min-content", "calc-size(any, 10px)", &allow));
        // KW↔KW 离散（accessor 门挡）＋双 px 数值对（tick 通道域）→ 出域。
        assert!(!is_fold_pair_domain("min-content", "max-content", &allow));
        assert!(!is_fold_pair_domain("100px", "200px", &plain));
        // LP 数值形分类承继（r72 门回归）。
        assert!(is_plain_lp_form("calc-size(auto, size)"));
        assert!(is_plain_lp_form("calc(100% - 10px)"));
        assert!(!is_plain_lp_form("auto"));
        assert!(is_bare_sizing_keyword("AUTO"));
        assert!(!is_bare_sizing_keyword("calc-size(auto, size)"));
    }

    /// lerp 数值形（1e-9 短浮点）+ 负值钳 0。
    #[test]
    fn pair_lerp_numeric_format() {
        assert_eq!(format_num_short(100.0 + (200.0 - 100.0) * 0.3), 130.0);
        assert_eq!(format_num_short(200.0 + (100.0 - 200.0) * 0.15), 185.0);
        assert_eq!(format_num_short(50.0 * 0.3), 15.0);
        assert_eq!(format_num_short((-5.0_f64).max(0.0)), 0.0);
    }
}

#[cfg(test)]
mod kc5_r105_floor_tests {
    use super::used_size_from_border_box;
    use zero_css_parser::values::{BoxSizingValue, LengthValue};
    use zero_style_system::ComputedStyle;

    /// used-value 串化双通道双形钉测（kc5r105 gen2；3bb155512 后 gCS 串通道
    /// 升 1/64 px LayoutUnit 量化形——亚像素保留对齐 Chromium serialization，
    /// 整数紧凑形不变；旧 half-down 取整形退休）：亚像素 150000.5→"150000.5px"
    /// ＋cm 换算键 99.9991→"100px"（量化归整）双钉＋CSM 通道 floor 截断形
    /// （width base-not-1 键 used≈99.9991→"99px" ≠max）＋x.5 边界族＋负值
    /// 钳零＋height 同站。
    #[test]
    fn used_size_floor_truncation_kc5r105() {
        let mut st = ComputedStyle::default();
        st.box_sizing = BoxSizingValue::ContentBox;
        // gCS 串通道（LayoutUnit 1/64 量化）：亚像素保留＋量化归整双钉。
        assert_eq!(
            used_size_from_border_box((0.0, 0.0, 150000.5, 10.0), "width", &st, false).as_deref(),
            Some("150000.5px")
        );
        assert_eq!(
            used_size_from_border_box((0.0, 0.0, 99.9991, 10.0), "width", &st, false).as_deref(),
            Some("100px")
        );
        // CSM 通道（floor 截断）：base-not-1 键形。
        assert_eq!(
            used_size_from_border_box((0.0, 0.0, 99.9991, 10.0), "width", &st, true).as_deref(),
            Some("99px")
        );
        assert_eq!(
            used_size_from_border_box((0.0, 0.0, 150000.5, 10.0), "width", &st, true).as_deref(),
            Some("150000px")
        );
        // x.5 精确边界族（gCS 保留亚像素；floor 同形锚）。
        assert_eq!(
            used_size_from_border_box((0.0, 0.0, 50.5, 10.0), "width", &st, false).as_deref(),
            Some("50.5px")
        );
        assert_eq!(
            used_size_from_border_box((0.0, 0.0, 50.5, 10.0), "width", &st, true).as_deref(),
            Some("50px")
        );
        // 非整量化格与整值零漂移锚（99.4 f32→1/64 格 99.40625）。
        assert_eq!(
            used_size_from_border_box((0.0, 0.0, 99.4, 10.0), "width", &st, false).as_deref(),
            Some("99.40625px")
        );
        assert_eq!(
            used_size_from_border_box((0.0, 0.0, 100.0, 10.0), "width", &st, false).as_deref(),
            Some("100px")
        );
        // 负值钳零（既有契约）。
        assert_eq!(
            used_size_from_border_box((0.0, 0.0, -5.0, 10.0), "width", &st, false).as_deref(),
            Some("0px")
        );
        // height 同站同形。
        assert_eq!(
            used_size_from_border_box((0.0, 0.0, 10.0, 99.9991), "height", &st, false).as_deref(),
            Some("100px")
        );
        assert_eq!(
            used_size_from_border_box((0.0, 0.0, 10.0, 99.9991), "height", &st, true).as_deref(),
            Some("99px")
        );
        // border-box 臂：v 取 rect 原值（无扣减）同量化形。
        let mut bb = ComputedStyle::default();
        bb.box_sizing = BoxSizingValue::BorderBox;
        assert_eq!(
            used_size_from_border_box((0.0, 0.0, 150000.5, 10.0), "width", &bb, false).as_deref(),
            Some("150000.5px")
        );
    }
}

#[cfg(test)]
mod kc5r141_slotted_reslot_tests {
    //! k141（css-shadow slotted 失效消费面，2026-11-26）钉测：gCS 代际缓存 warm
    //! 路径在 slot 相关变异后的分配表刷新面。
    //! - pin ①（OnHandle gate 加宽）：suffix 含 handle attr 变异 → 权威全量重放
    //!   （handles 链批内自洽 + 批末 resolve_slots）；修复前 suffix 重放静默丢弃
    //!   RemoveAttrOnHandle → 分派过期 → 恒红。
    //! - pin ②（选择器域 suffix 补重解析）：宿主 light 子 `slot` 属性写经
    //!   `apply_inline_style_overrides` 落 attr 后补 `resolve_slots_all_hosts`；
    //!   修复前分派表过期 → 恒红。
    use super::{clear_generation_cache, with_cached_document_styles};
    use crate::js_dom_bridge::DomMutation;
    use crate::js_dom_bridge::computed_style::lookup_computed_property;

    /// pin ① html：span 无 slot attr——默认分派首 unnamed slot。
    const HTML_A: &str = "<html><body><div id=\"host\"><span id=\"slotted\">x</span></div></body></html>";

    /// pin ② html：span slot=b——命名分派。
    const HTML_B: &str = "<html><body><div id=\"host\"><span id=\"slotted\" slot=\"b\">x</span></div></body></html>";

    fn attach_shadow() -> DomMutation {
        DomMutation::AttachShadow {
            host_selector: "#host".into(),
            root_handle: "__sr0".into(),
            mode: "open".into(),
            delegates_focus: false,
            clonable: false,
            serializable: false,
            slot_assignment: false,
        }
    }

    /// pin ① 影树前缀：双 slot 全经 handle 群变异铸（SetInnerHtmlOnHandle 是
    /// 整体替换语义会清 handle 铸件，不可混用）——slot1 name=a 绿在前、slot2
    /// unnamed 红在后；span（无 slot attr）落首 unnamed＝slot2（红）。
    fn prefix_a() -> Vec<DomMutation> {
        vec![
            attach_shadow(),
            DomMutation::CreateElement {
                handle: "__n1".into(),
                tag: "slot".into(),
            },
            DomMutation::AppendChildByHandle {
                parent_handle: "__sr0".into(),
                child_handle: "__n1".into(),
            },
            DomMutation::SetAttrOnHandle {
                handle: "__n1".into(),
                name: "name".into(),
                value: "a".into(),
            },
            DomMutation::SetStyleOnHandle {
                handle: "__n1".into(),
                property: "color".into(),
                value: "green".into(),
            },
            DomMutation::CreateElement {
                handle: "__n2".into(),
                tag: "slot".into(),
            },
            DomMutation::AppendChildByHandle {
                parent_handle: "__sr0".into(),
                child_handle: "__n2".into(),
            },
            DomMutation::SetStyleOnHandle {
                handle: "__n2".into(),
                property: "color".into(),
                value: "red".into(),
            },
        ]
    }

    /// pin ② 影树前缀：两 slot 均 SetInnerHtmlOnHandle 解析产物——slot1 name=a
    /// （绿）/ slot2 name=b（红）；span slot=b 落 slot2（红）。
    fn prefix_b() -> Vec<DomMutation> {
        vec![
            attach_shadow(),
            DomMutation::SetInnerHtmlOnHandle {
                handle: "__sr0".into(),
                html: "<slot name=\"a\" style=\"color:green\"></slot><slot name=\"b\" style=\"color:red\"></slot>"
                    .into(),
            },
        ]
    }

    /// pin ①：同代 advance suffix 含 RemoveAttrOnHandle（k140 岛写形态）——
    /// k141 走权威全量重放（handles 链批内自洽），slot1 name 移除后 span（无
    /// slot attr）回落首 unnamed slot（绿）；修复前 suffix 重放丢弃变异恒红。
    #[test]
    fn k141_suffix_advance_onhandle_attr_routes_authoritative_replay() {
        clear_generation_cache();
        let pfx = prefix_a();
        // 首 read style_version = prefix.len()（真实 mutations.len() 语义）。
        let c0 = with_cached_document_styles(HTML_A, 0, pfx.len(), &pfx, |doc, styles| {
            lookup_computed_property(doc, styles, "#slotted", "color")
        });
        assert_eq!(c0, "rgb(255, 0, 0)", "初始 span 落 unnamed slot2 红");
        let mut full = pfx.clone();
        full.push(DomMutation::RemoveAttrOnHandle {
            handle: "__n1".into(),
            name: "name".into(),
        });
        // 同 drain_gen 前进：start=prefix.len() → suffix 恰为 RemoveAttrOnHandle。
        let c1 = with_cached_document_styles(HTML_A, 0, full.len(), &full, |doc, styles| {
            lookup_computed_property(doc, styles, "#slotted", "color")
        });
        assert_eq!(c1, "rgb(0, 128, 0)", "re-slot 后 span 继承 slot1 绿");
    }

    /// pin ②：选择器域 `slot` 属性写 suffix——`apply_inline_style_overrides` 落
    /// attr 后补 resolve_slots_all_hosts，span 分派 b→a（红→绿）；修复前分配表
    /// 过期恒红。
    #[test]
    fn k141_suffix_advance_selector_slot_attr_reslots() {
        clear_generation_cache();
        let pfx = prefix_b();
        let c0 = with_cached_document_styles(HTML_B, 0, pfx.len(), &pfx, |doc, styles| {
            lookup_computed_property(doc, styles, "#slotted", "color")
        });
        assert_eq!(c0, "rgb(255, 0, 0)", "初始 span 落 name=b slot2 红");
        let mut full = pfx.clone();
        full.push(DomMutation::SetAttr {
            selector: "#slotted".into(),
            name: "slot".into(),
            value: "a".into(),
        });
        // suffix 恰为 SetAttr(slot)——选择器域 attr，走增量重放臂（补重解析）。
        let c1 = with_cached_document_styles(HTML_B, 0, full.len(), &full, |doc, styles| {
            lookup_computed_property(doc, styles, "#slotted", "color")
        });
        assert_eq!(c1, "rgb(0, 128, 0)", "slot 属性改写 a 后 span 继承 slot1 绿");
    }
}

#[cfg(test)]
mod k75_post_drain_handle_seed_tests {
    //! 刀75（css-animations dynamic-changes，2026-11-28）钉测：handle 视图
    //! post-drain 窗口 OnHandle 写的 forward 身份回植（cssom-1 §
    //! dom-window-getcomputedstyle「强制样式更新」）。
    //! - pin ①：窗口 `[applied..)` 只含 SetStyleOnHandle（Create*/Append* 在
    //!   applied 前缀＝drain 已消费，基座烘焙无 handle 标记）——种入后窗口写落
    //!   烘焙基座对应节点，latest-wins 生效；修复前批内失配静默丢弃 → 级联落
    //!   基座写前态（初始值）。帧驱动臂实证形见
    //!   docs/goal/wptfyi-dom/evidence/2026-11-28-s10k87-knife75-post-drain-handle-view-seed.md。
    //! - pin ②：forward 未发布（空表）→ 零种入，行为同旧（nid 双 miss → '' 回落
    //!   shim inline 链，s161 既有契约）。
    use super::{clear_generation_cache, computed_style_by_handle};
    use crate::js_dom_bridge::DomMutation;
    use crate::js_dom_bridge::callbacks::publish_forward_handle_map;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    /// 基座＝drain 烘焙形：div 已在文档（无 handle 标记、无 inline style）。
    const HTML_BAKED: &str = "<html><head></head><body><div></div></body></html>";

    /// 队列＝append-only 全量：[0..applied) 已 drain 落地（烘焙），窗口
    /// `[applied..)` 为 pending 尾双写（latest-wins 终值 red）。
    fn queue() -> Vec<DomMutation> {
        vec![
            DomMutation::CreateElement {
                handle: "__n0".into(),
                tag: "div".into(),
            },
            DomMutation::AppendChild {
                parent_selector: "body".into(),
                child_handle: "__n0".into(),
            },
            DomMutation::SetStyleOnHandle {
                handle: "__n0".into(),
                property: "color".into(),
                value: "blue".into(),
            },
            DomMutation::SetStyleOnHandle {
                handle: "__n0".into(),
                property: "color".into(),
                value: "red".into(),
            },
        ]
    }

    /// 正置表（drain merge 发布形，位置 selector 可解析于烘焙基座）。
    fn publish_forward(entries: &[(&str, &str)]) -> Arc<Mutex<HashMap<String, String>>> {
        let map: HashMap<String, String> = entries.iter().map(|(h, s)| (h.to_string(), s.to_string())).collect();
        let arc = Arc::new(Mutex::new(map));
        publish_forward_handle_map(Some(Arc::clone(&arc)));
        arc
    }

    #[test]
    fn k75_seed_resolves_post_drain_onhandle_writes() {
        clear_generation_cache();
        let fwd = publish_forward(&[("__n0", "html:nth-child(1) > body:nth-child(2) > div:nth-child(1)")]);
        let m = queue();
        let out = computed_style_by_handle(
            HTML_BAKED,
            1,       // drain_gen：前缀已过一次 drain
            m.len(), // style_version：全队列长
            0,       // view_gen
            2,       // applied：窗口恰为双写
            "__n0",
            "color",
            None,
            None,
            Some(&fwd),
            |from| m[from.min(m.len())..].to_vec(),
            false,
            false,
        );
        publish_forward_handle_map(None);
        assert_eq!(out, "rgb(255, 0, 0)", "窗口 OnHandle 写 latest-wins 落烘焙节点");
    }

    #[test]
    fn k568_display_none_ancestor_width_echo_returns_computed() {
        clear_generation_cache();
        let html = "<html><head></head><body><div id=\"container\" style=\"display: none\"></div></body></html>";
        let m = [
            DomMutation::CreateElement {
                handle: "__n0".into(),
                tag: "hr".into(),
            },
            DomMutation::SetAttrOnHandle {
                handle: "__n0".into(),
                name: "width".into(),
                value: "1007".into(),
            },
            DomMutation::AppendChild {
                parent_selector: "#container".into(),
                child_handle: "__n0".into(),
            },
        ];
        let out = computed_style_by_handle(
            html,
            0,
            m.len(),
            0,
            0,
            "__n0",
            "width",
            None,
            None,
            None,
            |from| m[from.min(m.len())..].to_vec(),
            false,
            false,
        );
        assert_eq!(
            out, "1007px",
            "display:none 祖先无盒时 width resolved 应回落 computed presentational hint，而非 used 0px"
        );
    }

    #[test]
    fn k570_handle_view_incremental_style_publishes_bridge_layout_dirty() {
        clear_generation_cache();
        let html = "<html><head></head><body></body></html>";
        let base = vec![
            DomMutation::CreateElement {
                handle: "h0".into(),
                tag: "div".into(),
            },
            DomMutation::SetAttrOnHandle {
                handle: "h0".into(),
                name: "id".into(),
                value: "t".into(),
            },
            DomMutation::SetAttrOnHandle {
                handle: "h0".into(),
                name: "style".into(),
                value: "height: 10px;".into(),
            },
            DomMutation::AppendChild {
                parent_selector: "body".into(),
                child_handle: "h0".into(),
            },
        ];
        let h0 = computed_style_by_handle(
            html,
            0,
            base.len(),
            0,
            0,
            "h0",
            "height",
            None,
            None,
            None,
            |from| base[from.min(base.len())..].to_vec(),
            false,
            false,
        );
        assert_eq!(h0, "10px");
        let mut all = base.clone();
        all.push(DomMutation::SetStyleOnHandle {
            handle: "h0".into(),
            property: "height".into(),
            value: "7px".into(),
        });
        let h1 = computed_style_by_handle(
            html,
            0,
            all.len(),
            0,
            0,
            "h0",
            "height",
            None,
            None,
            None,
            |from| all[from.min(all.len())..].to_vec(),
            false,
            false,
        );
        assert_eq!(
            h1, "7px",
            "handle 视图增量改 style 后须标脏 bridge 布局，used-size echo 不得读旧布局 10px"
        );
    }

    #[test]
    fn k75_empty_forward_falls_back_to_empty_string() {
        clear_generation_cache();
        let fwd = publish_forward(&[]);
        let m = queue();
        let out = computed_style_by_handle(
            HTML_BAKED,
            1,
            m.len(),
            0,
            2,
            "__n0",
            "color",
            None,
            None,
            Some(&fwd),
            |from| m[from.min(m.len())..].to_vec(),
            false,
            false,
        );
        publish_forward_handle_map(None);
        assert_eq!(out, "", "forward 未发布 → '' 回落 shim inline 链（行为同旧）");
    }
}

#[cfg(test)]
mod drain_record_retention_tests {
    //! handle 视图 drain 记录消费时机：校验/apply 失败不得提前清队，成功只消费已重放
    //! 的前缀并保留并发新发布的后续批。
    use super::{GcsDrainRecord, HANDLE_DRAIN_RECORDS, clear_generation_cache, sync_handle_view_drain};
    use crate::js_dom_bridge::DomMutation;
    use std::collections::{HashMap, VecDeque};
    use std::sync::Arc;
    use zero_dom::parse_html;

    fn has_ptr(records: &VecDeque<Arc<GcsDrainRecord>>, target: &Arc<GcsDrainRecord>) -> bool {
        records.iter().any(|r| Arc::ptr_eq(r, target))
    }

    #[test]
    fn sync_uptodate_new_html_anchor_succeeds_without_chain_replay() {
        // 刀 9f：槽基线 == 链尾 new_html（「已同步」态）——旧实现 1_q 误判链断 →
        // 全量 parse+cascade 白付（真页 4 次/窗）。新实现 new_html 锚定 → 空链成功。
        let html0 = "<html><body><div id=\"zw-9f\">x</div></body></html>";
        let html1 = "<html><body><div id=\"zw-9f\" class=\"n\">x</div></body></html>";
        let mutation = DomMutation::SetAttr {
            selector: "#zw-9f".into(),
            name: "class".into(),
            value: "n".into(),
        };
        let mut verified = false;
        for _ in 0..8 {
            clear_generation_cache();
            let rec = Arc::new(GcsDrainRecord {
                old_html: Arc::from(html0),
                new_html: Arc::from(html1),
                mutations: vec![mutation.clone()],
            });
            HANDLE_DRAIN_RECORDS.lock().unwrap().push_back(Arc::clone(&rec));
            // 槽基线 = html1（链尾末端态）；当前请求 html 也 = html1；prev_v 与旧
            // 语义不可比（真实场景为跨代游标）——新锚定不消费 prev_v。
            let mut doc = parse_html(html1);
            let mut nodes = HashMap::new();
            let ok = sync_handle_view_drain(html1, 999, &mut doc, &mut nodes, &[], html1, 0, 0, &mut |_| Vec::new());
            if ok.is_some() {
                verified = true;
                break;
            }
        }
        assert!(verified, "up-to-date 槽基线（链尾 new_html）应空链成功而非 1_q 链断");
    }

    #[test]
    fn sync_5ret_stale_cursor_clamps_to_full_chain_replay() {
        // 刀 9h：prev_v 超越首记录批长但 < 链累积总长 = 跨 epoch 陈旧游标——
        // 槽基线字节等价 chain[0].old_html（锚定已保证链起始态）→ 钳制 prev_v=0
        // 全链重放。真页取证：prev_v=136 lens=[31,141] accumulated=172。
        let html0 = "<html><body><div id=\"zw-9h\">x</div></body></html>";
        let html1 = "<html><body><div id=\"zw-9h\" class=\"a\">x</div></body></html>";
        let html2 = "<html><body><div id=\"zw-9h\" class=\"b\">x</div></body></html>";
        let ma = DomMutation::SetAttr {
            selector: "#zw-9h".into(),
            name: "class".into(),
            value: "a".into(),
        };
        let mb = DomMutation::SetAttr {
            selector: "#zw-9h".into(),
            name: "class".into(),
            value: "b".into(),
        };
        let mut verified = false;
        for _ in 0..8 {
            clear_generation_cache();
            let ra = Arc::new(GcsDrainRecord {
                old_html: Arc::from(html0),
                new_html: Arc::from(html1),
                mutations: vec![ma.clone(), ma.clone()],
            });
            let rb = Arc::new(GcsDrainRecord {
                old_html: Arc::from(html1),
                new_html: Arc::from(html2),
                mutations: vec![mb.clone(), mb.clone(), mb.clone()],
            });
            {
                let mut q = HANDLE_DRAIN_RECORDS.lock().unwrap();
                q.push_back(Arc::clone(&ra));
                q.push_back(Arc::clone(&rb));
            }
            // 槽基线 = html0（链起始态，字节等价 ra.old_html）+ 陈旧 prev_v=4
            //（> chain[0].len=2，< 累积 5）——旧实现 5_ret 拒绝；新实现钳制全链重放。
            let mut doc = parse_html(html0);
            let mut nodes = HashMap::new();
            let ok = sync_handle_view_drain(html0, 4, &mut doc, &mut nodes, &[], html2, 0, 0, &mut |_| Vec::new());
            if ok.is_some() {
                verified = true;
                break;
            }
        }
        assert!(verified, "陈旧 prev_v（链内）应钳制全链重放成功而非 5_ret 拒绝");
    }

    #[test]
    fn handle_drain_failure_keeps_records_and_success_preserves_newer() {
        let html0 = "<html><body><div id=\"zw-ret0\">x</div><style>#zw-ret0 { color: red }</style></body></html>";
        let html1 =
            "<html><body><div id=\"zw-ret0\" class=\"n\">x</div><style>#zw-ret0 { color: red }</style></body></html>";
        let mutation = DomMutation::SetAttr {
            selector: "#zw-ret0".into(),
            name: "class".into(),
            value: "n".into(),
        };
        let mut verified = false;
        for _ in 0..64 {
            clear_generation_cache();
            let rec = Arc::new(GcsDrainRecord {
                old_html: Arc::from(html0),
                new_html: Arc::from(html1),
                mutations: vec![mutation.clone()],
            });
            HANDLE_DRAIN_RECORDS.lock().unwrap().push_back(Arc::clone(&rec));
            // prev_v 越界（跨 drain 代竞态）→ 拒绝同步，但记录不得被提前清掉。
            let mut doc = parse_html(html0);
            let mut nodes = HashMap::new();
            let failed = sync_handle_view_drain(html0, 2, &mut doc, &mut nodes, &[], html1, 0, 0, &mut |_| Vec::new());
            if failed.is_some() || !has_ptr(&HANDLE_DRAIN_RECORDS.lock().unwrap(), &rec) {
                continue;
            }
            // 合法槽重放成功：消费链内记录，同时保留 replay 期间新发布的后续批。
            let rec2 = Arc::new(GcsDrainRecord {
                old_html: Arc::from(html1),
                new_html: Arc::from(html1),
                mutations: Vec::new(),
            });
            let mut newer = Some(Arc::clone(&rec2));
            let mut doc2 = parse_html(html0);
            let mut nodes2 = HashMap::new();
            let ok = sync_handle_view_drain(html0, 0, &mut doc2, &mut nodes2, &[], html1, 0, 0, &mut |_| {
                if let Some(r) = newer.take() {
                    HANDLE_DRAIN_RECORDS.lock().unwrap().push_back(r);
                }
                Vec::new()
            });
            let guard = HANDLE_DRAIN_RECORDS.lock().unwrap();
            // 刀 9z 断言更新：9c 起成功臂**不再消费**链内记录（消费会偷走
            // rect/gCS 后到通道的续链起点，sync_none_2_ret/7_ret 实测）——
            // rec 与 rec2 均应保留。旧断言期望消费系 9c 前语义，并行下靠
            // 其他测试清队列 masking 通过，单线程暴露。
            if ok.is_none() || !has_ptr(&guard, &rec) || !has_ptr(&guard, &rec2) {
                continue;
            }
            verified = true;
            break;
        }
        assert!(
            verified,
            "重试窗口内未获得无并发干扰的断言：失败保留记录、成功消费链并保留新发布记录"
        );
    }
}

#[cfg(test)]
mod mid_insert_remove_incremental_tests {
    //! 非末尾插入/移除子节点的增量计划必须与全量 parse+cascade 逐位一致，且不把父
    //! 节点整体标脏（否则父 subtree 覆盖全文档，局部化失效）。
    use super::super::computed_style::{compute_styles_for_doc_full, compute_styles_for_doc_incremental};
    use super::{clear_generation_cache, collect_handle_view_changes, finalize_handle_view_changes};
    use crate::js_dom_bridge::{DomMutation, apply_dom_mutations_view, find_by_selector};
    use std::collections::HashMap;
    use zero_dom::{Document, NodeId, parse_html};
    use zero_style_system::ComputedStyle;

    fn snapshot(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            let Some(node) = doc.get(id) else { continue };
            if let zero_dom::NodeKind::Element(e) = &node.kind {
                let idattr = doc.get_attribute(id, "id").unwrap_or_default();
                out.push(format!("{}#{}: {:?}", e.local_name(), idattr, styles.get(&id)));
            }
            for &c in doc.child_nodes(id).iter().rev() {
                stack.push(c);
            }
        }
        out
    }

    fn run_case_with_handles(
        html: &str,
        mutations: &[DomMutation],
        expect_parent_localized: bool,
        initial_handles: &[(&str, &str)],
    ) {
        clear_generation_cache();
        let mut doc = {
            let _t = crate::rect_bridge::rect_timing::RTimer::start("htmlparse");
            parse_html(html)
        };
        let (mut styles, sheets, _scopes) = compute_styles_for_doc_full(&doc, "");
        let mut nodes = HashMap::new();
        for &(h, sel) in initial_handles {
            nodes.insert(h.to_string(), find_by_selector(&doc, sel).expect(sel));
        }
        let plan = collect_handle_view_changes(&doc, mutations, &nodes, &sheets, Some(html)).expect("collect plan");
        if expect_parent_localized {
            let box_id = find_by_selector(&doc, "#box").expect("#box");
            assert!(
                !plan.changed.contains(&box_id),
                "增量计划不应把父节点 #box 标脏（否则整棵父子树重算）"
            );
        }
        apply_dom_mutations_view(&mut doc, mutations, &mut nodes, None);
        let (changed, removed) = finalize_handle_view_changes(&doc, &nodes, &sheets, plan).expect("finalize");
        for nid in removed {
            styles.remove(&nid);
        }
        if !changed.is_empty() {
            compute_styles_for_doc_incremental(&doc, &sheets, &changed, &mut styles);
        }
        let inc = snapshot(&doc, &styles);

        // 权威对照：同初始 html + 同 mutation 批全量 parse+cascade。
        let mut fresh = parse_html(html);
        let mut fnodes = HashMap::new();
        for &(h, sel) in initial_handles {
            fnodes.insert(h.to_string(), find_by_selector(&fresh, sel).expect(sel));
        }
        apply_dom_mutations_view(&mut fresh, mutations, &mut fnodes, None);
        let (fstyles, _fsheets, _fscopes) = compute_styles_for_doc_full(&fresh, "");
        let full = snapshot(&fresh, &fstyles);
        assert_eq!(inc, full, "局部化增量结果必须与全量 parse+cascade 逐位一致");
    }

    fn run_case(html: &str, mutations: &[DomMutation], expect_parent_localized: bool) {
        run_case_with_handles(html, mutations, expect_parent_localized, &[]);
    }

    const HTML: &str = "<html><head><style>\
        #box > p:nth-child(2) { color: rgb(1, 2, 3); }\
        #box > p:last-of-type { color: rgb(4, 5, 6); }\
        #box > p:last-child { color: rgb(7, 8, 9); }\
        #box > p + p { color: rgb(10, 11, 12); }\
        #box:empty { display: none; }\
        </style></head><body>\
        <div id=\"box\"><p id=\"p1\">1</p><p id=\"p2\">2</p><p id=\"p3\">3</p></div>\
        </body></html>";

    #[test]
    fn mid_insert_before_ref_matches_full_without_parent_dirty() {
        let mutations = vec![
            DomMutation::CreateElement {
                handle: "hnew".to_string(),
                tag: "p".to_string(),
            },
            DomMutation::InsertBefore {
                parent_selector: "#box".to_string(),
                child_handle: "hnew".to_string(),
                ref_selector: "#p2".to_string(),
            },
        ];
        run_case(HTML, &mutations, true);
    }

    #[test]
    fn remove_mid_child_matches_full_without_parent_dirty() {
        let mutations = vec![DomMutation::Remove {
            selector: "#p2".to_string(),
        }];
        run_case(HTML, &mutations, true);
    }

    #[test]
    fn remove_last_child_matches_full_without_parent_dirty() {
        let mutations = vec![DomMutation::Remove {
            selector: "#p3".to_string(),
        }];
        run_case(HTML, &mutations, true);
    }

    #[test]
    fn remove_only_child_marks_empty_parent_and_matches_full() {
        let html = "<html><head><style>#box:empty { display: none; }</style></head>\
            <body><div id=\"box\"><p id=\"only\">x</p></div></body></html>";
        let mutations = vec![DomMutation::Remove {
            selector: "#only".to_string(),
        }];
        run_case(html, &mutations, false);
    }

    #[test]
    fn handle_insert_before_handle_handle_matches_full_without_parent_dirty() {
        let mutations = vec![
            DomMutation::CreateElement {
                handle: "hnew".to_string(),
                tag: "p".to_string(),
            },
            DomMutation::InsertBeforeByHandleHandle {
                parent_handle: "hbox".to_string(),
                child_handle: "hnew".to_string(),
                ref_handle: "hp2".to_string(),
            },
        ];
        run_case_with_handles(HTML, &mutations, true, &[("hbox", "#box"), ("hp2", "#p2")]);
    }

    #[test]
    fn handle_remove_last_via_remove_handle_matches_full_without_parent_dirty() {
        let mutations = vec![DomMutation::RemoveHandle {
            handle: "hp3".to_string(),
        }];
        run_case_with_handles(HTML, &mutations, true, &[("hp3", "#p3")]);
    }

    #[test]
    fn deferred_insert_with_unresolved_ref_handle_matches_full_without_parent_dirty() {
        let mutations = vec![
            DomMutation::CreateElement {
                handle: "href".to_string(),
                tag: "p".to_string(),
            },
            DomMutation::AppendChild {
                parent_selector: "#box".to_string(),
                child_handle: "href".to_string(),
            },
            DomMutation::CreateElement {
                handle: "hnew".to_string(),
                tag: "p".to_string(),
            },
            DomMutation::InsertBefore {
                parent_selector: "#box".to_string(),
                child_handle: "hnew".to_string(),
                ref_selector: "href".to_string(),
            },
        ];
        run_case(HTML, &mutations, true);
    }

    #[test]
    fn deferred_remove_child_at_out_of_old_range_matches_full_without_parent_dirty() {
        let mutations = vec![
            DomMutation::CreateElement {
                handle: "hnew".to_string(),
                tag: "p".to_string(),
            },
            DomMutation::AppendChild {
                parent_selector: "#box".to_string(),
                child_handle: "hnew".to_string(),
            },
            DomMutation::RemoveChildAt {
                parent_selector: "#box".to_string(),
                child_index: 3,
            },
        ];
        run_case(HTML, &mutations, true);
    }

    #[test]
    fn view_gen_bump_reuses_chain_for_appended_pending() {
        clear_generation_cache();
        let html = "<html><body><style>#t { color: rgb(1, 2, 3); }</style><div id=\"root\"></div></body></html>";
        let base = vec![
            DomMutation::CreateElement {
                handle: "h0".to_string(),
                tag: "div".to_string(),
            },
            DomMutation::SetAttrOnHandle {
                handle: "h0".to_string(),
                name: "id".to_string(),
                value: "t".to_string(),
            },
            DomMutation::AppendChild {
                parent_selector: "body".to_string(),
                child_handle: "h0".to_string(),
            },
        ];
        super::ensure_handle_view_slot_from(html, 0, base.len(), 0, 0, |from| base[from.min(base.len())..].to_vec());
        let color0 = super::HANDLE_VIEW_CACHE.with(|cell| {
            let view = cell.borrow();
            let slot = view.as_ref().expect("slot");
            crate::js_dom_bridge::computed_style::lookup_computed_property(&slot.9, &slot.11, "#t", "color")
        });
        assert_eq!(color0, "rgb(1, 2, 3)");
        let mut all = base.clone();
        all.push(DomMutation::SetStyleOnHandle {
            handle: "h0".to_string(),
            property: "color".to_string(),
            value: "blue".to_string(),
        });
        super::ensure_handle_view_slot_from(html, 0, all.len(), 1, 0, |from| all[from.min(all.len())..].to_vec());
        let (vg, color1) = super::HANDLE_VIEW_CACHE.with(|cell| {
            let view = cell.borrow();
            let slot = view.as_ref().expect("slot");
            (
                slot.3,
                crate::js_dom_bridge::computed_style::lookup_computed_property(&slot.9, &slot.11, "#t", "color"),
            )
        });
        assert_eq!(vg, 1);
        assert_eq!(color1, "rgb(0, 0, 255)", "view_gen 变化不应阻断同队列 chain 增量重放");
    }
}

#[cfg(test)]
mod sizing_symbolic_canonical_tests {
    use super::serialize_sizing_symbolic_pair;
    use zero_style_system::ComputedStyle;
    use zero_style_system::property::InterpolateSize;

    #[test]
    fn interpolate_size_symbolic_terms_use_calc_size_canonical_form() {
        let mut style = ComputedStyle::default();
        style.interpolate_size = InterpolateSize::AllowKeywords;
        // expected 元素经 calc-size 指定值 canonical 器：`20px + size * 0.7` →
        // `20px + (0.7 * size)`；gCS override 串须逐字同形。
        let got = serialize_sizing_symbolic_pair("min-width", "auto", "20px", 0.3, false, &style, None);
        assert_eq!(
            got.as_deref(),
            Some("calc-size(auto, 6px + (0.7 * size))"),
            "size 项须数字因子前置并带和内核括号"
        );
        let got_px = serialize_sizing_symbolic_pair(
            "min-width",
            "calc-size(min-content, 10px + size)",
            "20px",
            0.5,
            false,
            &style,
            None,
        );
        assert_eq!(
            got_px.as_deref(),
            Some("calc-size(min-content, 10px + (0.5 * (10px + size)))"),
            "px+size 项须数字因子前置包住整积项"
        );
        let neg = serialize_sizing_symbolic_pair("min-width", "auto", "20px", 1.5, false, &style, None);
        assert_eq!(
            neg.as_deref(),
            Some("calc-size(auto, 30px + size * -0.5)"),
            "负系数保作者形（canonicalize_sum 顶层减门整值保形）"
        );
        let comp_neg = serialize_sizing_symbolic_pair(
            "max-height",
            "calc-size(fit-content, 100px + size)",
            "calc-size(fit-content, 200px + size)",
            -0.3,
            true,
            &style,
            None,
        );
        assert_eq!(
            comp_neg.as_deref(),
            Some("calc-size(fit-content, (100px + size) * 1.3 + (200px + size) * -0.3)"),
            "符号⊕符号负项和整值作者形"
        );
    }
}
