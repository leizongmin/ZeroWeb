//! 渲染管线 — 编排 HTML→CSS→Layout→Paint 全流程。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use slotmap::Key;
use zero_css_parser::Stylesheet;
use zero_css_parser::media_query::PrefersColorSchemeValue;
use zero_css_parser::values::ContentListItem;
use zero_dom::{Document, NodeId, NodeKind};
use zero_layout_engine::{LayoutEngine, LayoutResult};
use zero_render_foundation::color::Color;
use zero_render_foundation::display_list::DisplayList;
use zero_render_foundation::geometry::Rect;
use zero_render_foundation::primitive::{PaintAnimationScope, RenderPrimitives, RenderStats};
use zero_style_system::ComputedStyle;
use zero_style_system::StyleSystem;

use crate::animation::compositor_export::{ExportedAnimationDeclaration, ExportedAnimationSet};
use crate::animation::{AnimationClock, AnimationState};
use crate::dirty::DirtyTracker;
use crate::hit_test;
use crate::paint::Painter;
use crate::transition::TransitionClock;

mod css_vars;
mod extract;
pub(crate) mod frame_fingerprint;
pub(crate) mod initial_letter;
pub use css_vars::*;
pub use extract::*;

/// 动画事件类型（R3249/R3250/R3251）——区分 animationend（完成）/ animationiteration（迭代边界）/
/// animationstart（启动），CSS Animations 事件族。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationEventKind {
    /// animationstart（CSS Animations §animationstart）——动画首次进入活跃间隔派发（elapsedTime=0）。
    Start,
    /// animationend（CSS Animations §animationend）——有限动画完成时派发。
    End,
    /// animationiteration（CSS Animations §animationiteration）——迭代边界派发（infinite 循环回调）。
    Iteration,
    /// animationcancel（CSS Animations §animationcancel）——动画被取消派发（元素 display:none 等；
    /// elapsedTime=取消时的活跃时长）。
    Cancel,
}

impl AnimationEventKind {
    /// 映射到 `AnimationEvent` 构造器的事件类型字符串（`new AnimationEvent(as_event_type(), {...})`）。
    /// 三类动画事件的 init dict 完全相同（{animationName, elapsedTime, bubbles}），仅事件名不同
    /// （CSS Animations §animationstart / §animationend / §animationiteration）。
    pub fn as_event_type(self) -> &'static str {
        match self {
            AnimationEventKind::Start => "animationstart",
            AnimationEventKind::End => "animationend",
            AnimationEventKind::Iteration => "animationiteration",
            AnimationEventKind::Cancel => "animationcancel",
        }
    }
}

/// 过渡事件类型（R3248 end + R3252 run/start，CSS Transitions 事件族）——区分 transitionrun（创建）/
/// transitionstart（delay 过后活跃）/ transitionend（完成）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionEventKind {
    /// transitionrun（CSS Transitions §transitionrun）——过渡被创建即派发（可能在 delay 期）。
    Run,
    /// transitionstart（CSS Transitions §transitionstart）——delay 过后首次进入活跃间隔派发（elapsedTime=0）。
    Start,
    /// transitionend（CSS Transitions §transitionend）——过渡完成派发（elapsedTime=duration）。
    End,
    /// transitioncancel（CSS Transitions §transitioncancel）——过渡被取消派发（元素 display:none /
    /// 从文档移除等使过渡不再相关；elapsedTime=取消时的活跃时长）。
    Cancel,
}

impl TransitionEventKind {
    /// 映射到 `TransitionEvent` 构造器的事件类型字符串（`new TransitionEvent(as_event_type(), {...})`）。
    /// 三类过渡事件的 init dict 完全相同（{propertyName, elapsedTime, bubbles}），仅事件名不同
    /// （CSS Transitions §transitionrun / §transitionstart / §transitionend）。
    pub fn as_event_type(self) -> &'static str {
        match self {
            TransitionEventKind::Run => "transitionrun",
            TransitionEventKind::Start => "transitionstart",
            TransitionEventKind::End => "transitionend",
            TransitionEventKind::Cancel => "transitioncancel",
        }
    }
}

/// 「已派发待消费」的过渡事件（R3248 end + R3252 run/start）——宿主据此向 JS 派发 `TransitionEvent`。
#[derive(Debug, Clone)]
pub struct TransitionEvent {
    /// 事件类型（Run → transitionrun / Start → transitionstart / End → transitionend）。
    pub kind: TransitionEventKind,
    /// 元素选择器（unique_selector_for_node 产出）。
    pub selector: String,
    /// 推送时元素 key（NodeId::as_ffi）——DOM 换代 flush 按此重锚 selector（刀71）。
    /// 0 = 推送方无 NodeId（renderer cssa 路径），重锚时原样保留。
    pub node_key: u64,
    /// 属性名（propertyName）。
    pub property: String,
    /// 时长（elapsedTime，秒；run/start=0，end=duration）。
    pub elapsed: f64,
}

/// 「已派发待消费」的动画事件（R3249/R3250）——宿主据此向 JS 派发 `AnimationEvent`。
#[derive(Debug, Clone)]
pub struct AnimationEvent {
    /// 事件类型（End → animationend / Iteration → animationiteration）。
    pub kind: AnimationEventKind,
    /// 元素选择器（unique_selector_for_node 产出）。
    pub selector: String,
    /// 推送时元素 key（NodeId::as_ffi）——DOM 换代 flush 按此重锚 selector（刀71）。
    /// 0 = 推送方无 NodeId（renderer cssa 路径），重锚时原样保留。
    pub node_key: u64,
    /// 动画名（animationName）。
    pub name: String,
    /// 时长（elapsedTime，秒）。
    pub elapsed: f64,
}

/// 用户打印页面方向（T61 打印预览设置面板；CSS Paged Media `size` 的方向分量）。
/// https://www.w3.org/TR/css-page-3/#page-size-prop
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintOrientation {
    /// 纵向（A4 793.7 × 1122.5 px @96dpi）。
    Portrait,
    /// 横向（A4 宽高互换 1122.5 × 793.7 px）。
    Landscape,
}

/// 用户打印页面设置（T61 打印预览：方向 + 页边距；份数不参与渲染，留在宿主层）。
///
/// 优先级：`@page { size/margin }` 显式声明 > 用户设置 > 引擎默认（A4 纵向 + 0 边距）——
/// 页面 size/margin 是页面盒子属性，作者显式声明覆盖宿主 UI 默认（CSS Paged Media §7/§8）。
/// https://www.w3.org/TR/css-page-3/#page-based-counters
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrintPageSetup {
    /// 页面方向。
    pub orientation: PrintOrientation,
    /// 四边统一页边距（毫米；mm→px 按 96dpi 换算，负值按 0 处理）。
    pub margin_mm: f32,
}

/// 渲染管线 — 编排 HTML→CSS→Layout→Paint 全流程。
///
/// 整合 DOM 解析、CSS 解析、样式计算、布局计算和绘制命令生成，
/// 提供完整的端到端渲染能力。
pub struct RenderPipeline {
    /// R3268 canvas 显示链路：CanvasRegistry（JS getContext 与 painter 共享）。
    pub(crate) canvas_registry: Option<std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>>>,
    /// S1 指纹 canvas 基线：导航起点 registry context 数（webview 换代时下推）。
    /// 当前长度偏离基线 = 本文档发生过 getContext → 指纹键禁用（见
    /// `frame_fingerprint` 模块注记；T13 S5 同址重入不清 registry，遗留死文档
    /// context 计入基线、不禁用）。
    pub(crate) canvas_ctx_baseline: usize,
    /// 视口宽度。
    pub(crate) viewport_width: f32,
    /// 视口高度。
    pub(crate) viewport_height: f32,
    /// 样式系统。
    pub(crate) style_system: StyleSystem,
    /// 布局引擎。
    pub(crate) layout_engine: LayoutEngine,
    /// 脏区域追踪器。
    dirty_tracker: DirtyTracker,
    /// CSS 动画时钟。
    pub(crate) animation_clock: AnimationClock,
    /// CSS 过渡时钟。
    transition_clock: TransitionClock,
    /// R342：宿主（webview 泵 / run_page_scripts 两步 apply）预置的过渡检测基线——
    /// 结构 mutation 应用后、样式 mutation 应用前的「before-change style」快照，
    /// [`Self::tick_animation_clock`] 首个 tick 一次性消费（take）。None = 常规路径。
    pending_transition_baseline: Option<HashMap<NodeId, ComputedStyle>>,
    /// 「已派发待消费」的过渡事件（R3248 transitionend + R3252 transitionrun/transitionstart）——元素选择器、
    /// 事件类型（Run/Start/End）、属性名（propertyName）、时长（elapsedTime）。过渡创建/启动/完成帧由
    /// `start_transitions` + `tick()` 收集 + `unique_selector_for_node` 映射元素后存此；宿主经
    /// `take_pending_transition_events()` 取出派发。
    pending_transition_events: Vec<TransitionEvent>,
    /// 「已派发待消费」的动画事件（R3249 animationend + R3250 animationiteration + R3251 animationstart）——
    /// 元素选择器、事件类型（Start/End/Iteration）、动画名（animationName）、时长（elapsedTime）。动画
    /// 启动/完成/迭代边界帧由 `tick()` 收集 + `unique_selector_for_node` 映射元素后存此；宿主经
    /// `take_pending_animation_events()` 取出派发。统一 enum 避免并行 channel 重复管线（transition 见
    /// `pending_transition_events`）。
    pending_animation_events: Vec<AnimationEvent>,
    /// 缓存的基础样式（用于过渡检测，存储覆盖前的原始计算样式）。
    pub(crate) cached_styles: HashMap<NodeId, ComputedStyle>,
    /// 文本表单控件的页面级当前值，独立于 HTML 内容属性。
    pub(crate) form_control_values: HashMap<NodeId, String>,
    /// js-dom M3 R100：跨 apply 的 handle→NodeId 持久表（同一 `cached_doc` 生命周期内，
    /// JS shim 的 `__n{n}` handle 直达 NodeId——`apply_dom_mutations_full` 的优先解析层。
    /// 文本节点等无唯一选择器的 handle 只能经此锚定）。`render_html`（全量重建 doc）
    /// 时清空——slotmap 换代后旧 NodeId 无效。
    pub(crate) persistent_handle_nodes: HashMap<String, NodeId>,
    /// uievents-compat M3 尾簇 4：跨批 detach→re-insert 移动语义记账（selector→NodeId，
    /// FIFO 封顶）——页内 remove 落 listener turn、re-append 落 cleanup turn 的两批
    /// 之间，insert 类 child 失配时复用摘下节点（[`DetachedNodeStash`]）。`render_html`
    /// 全量重建时清空（slotmap 换代旧 NodeId 无效）。
    pub(crate) detached_sel_nodes: crate::js_dom_bridge::DetachedNodeStash,
    /// s80（html-semantics）：跨批 id 改名 journal（改名前 selector → 改名后 selector）
    /// ——R45 批内追链的跨批半边：id 改名落 doc 后，后续批携带的旧 `#id` 属性
    /// mutation（selector 取自 proxy 建立时点）恒失配走 lenient skip（属性写静默
    /// 丢失）。attr 失配臂查表追链重试。**同页全量重建不清**（`render_html` 的
    /// refresh 重建来自 shim 序列化——改名后 id 已在其中，selector 空间延续；本表是
    /// selector→selector 映射非 NodeId，不受 slotmap 换代失效约束——与
    /// `persistent_handle_nodes` 的 R100 不变式分叉）。导航边界清（webview
    /// `clear_sel_renames`——旧文档 selector 迁移史对新文档无意义）。
    pub(crate) sel_renames: HashMap<String, String>,
    /// 文本表单控件尚未提交的 IME preedit。
    pub(crate) form_control_compositions: HashMap<NodeId, (String, usize, usize)>,
    /// 脚本批量渲染 defer 开关（宿主 `begin_script_batch`/`end_script_batch` 控制）。
    /// 置位时 [`Self::render_with_dom_mutations_persistent`] 照常应用 DOM 变更与快照，
    /// 但跳过 style/layout/paint 管线（返回 `None` 渲染结果），由宿主在批量边界
    /// [`Self::render_after_deferred_batch`] 统一渲染一次。
    /// 依据：HTML Standard event loop「update the rendering」——同一脚本 task 内的
    /// DOM 变更在渲染机会批量处理，不逐脚本同步 layout/paint
    ///（https://html.spec.whatwg.org/multipage/webappapis.html#update-the-rendering）。
    /// 2026-10-02 bilibili 取证：21 个页面脚本 8 次逐脚本全量渲染（169KB/数千节点
    /// 单次 ~1s）占死 renderer 主循环 9s+，后续导航 IPC 15s 超时（ERR_FAILED）。
    defer_render: bool,
    /// 宿主维护的页面焦点所有者 selector。
    focused_selector: Option<String>,
    /// R-s31：运行时模态 dialog selector 列表（宿主/runner 经 shim
    /// `_zwDialogModalAllSels()` 轮询注入）。`:modal` 判定与 `dialog:modal` UA 定位
    /// 的真相源——render 每帧 fresh-parse 不携带模态性（只在 shim JS 栈），parse 后
    /// `inject_modal_state` 显式注入（镜像 `focused_selector`/`inject_focus_state`）。
    modal_dialog_selectors: Vec<String>,
    /// 刀k215：运行时 popover showing selector 列表（宿主/runner 经 shim
    /// `_zwPopShowingAllSels()` 轮询注入）。menulist 关态 UA display:none 的
    /// render fresh-parse 真相源——showing 态只在 shim JS top-layer 表（DOM 序列化
    /// 不携带），parse 后 `inject_popover_state` 显式注入（镜像 `inject_modal_state`）。
    popover_showing_selectors: Vec<String>,
    /// 当前焦点是否来自键盘导航（Tab/Shift+Tab）——UA 默认键盘焦点环的绘制条件
    ///（点击/JS 聚焦不画环，对齐 Chrome :focus-visible 键盘启发式的保守替代）。
    focused_from_keyboard: bool,
    /// R4353：脚本化滚动偏移（selector 未解析态）——paint 期解析 NodeId 并应用
    /// 内容 origin 平移 + local 背景相位。
    scroll_offsets: Vec<(String, f32, f32)>,
    /// R5052：脚本化文本选区（reftest harness 自 shim `_textSelection` 回流，照
    /// R4241/R4353 模式）——paint 期经 doc 解析 selector → NodeId，消费 ::selection
    /// 伪样式绘制选中行高亮与字形色。
    text_selections: Vec<(String, usize, usize)>,
    /// R5384：Selection 插入点（reftest harness 自 shim `__zw_dump_ce_caret` 回流，
    /// 照 R5052 模式；产品 renderer 路径不回流同账挂起）——(CE 宿主 selector, 宿主内
    /// childNodes 索引路径, 偏移, 端点是否文本)。paint 期经
    /// [`RenderPipeline::inject_ce_caret_target`] 解析为 NodeId 三元组注入 painter
    /// （css-ui-4 caret-shape/caret-color 插入点定位）。
    ce_caret_spec: Option<(String, Vec<usize>, usize, bool)>,
    /// 是否跳过属性指示器（默认跳过：指示器是调试标记，不属于网页内容；
    /// reftest 像素对比与生产渲染均保持关闭，仅指示器专项测试显式开启）。
    pub(crate) skip_indicators: bool,
    /// XML 文档形态旗标（刀k448）：render_html 解析出的 Document 打 `set_xml_form`，
    /// 语言解析（dom `element_language`）按形态分流（XML 形态 `xml:lang` 全 ns 生效；
    /// HTML 形态 per-node ns 规则）。默认 false＝HTML 形态，既有渲染路径零变化；
    /// runner reftest 语料按页面扩展名（.xht）置位。
    pub(crate) xml_form: bool,
    /// M2-S1b（compositor-animation-continuity）：合成动画采样 flag——开启时 render_html
    /// 在 R3882 静态求值前导出可合成声明（`compositor_export`）、paint 发射动画作用域、
    /// 静态路径跳写已导出属性（renderer 按 `ZW_COMPOSITOR_ANIMATIONS` × FramePublishMode
    /// 计算后注入，见 [`Self::set_compositor_animations`]）。默认关，flag 关零行为变化。
    pub(crate) compositor_animations: bool,
    /// M2-S1b：最近一次全量渲染（render_html）的导出声明 + 已修复作用域。增量臂
    ///（paint-only / 表单值 / resize 重绘）不重导出，原样携带——几何不变的增量帧上
    /// 作用域仍有效，且 renderer 侧声明集稳定不触发虚假代际清理。None = flag 关或
    /// 最近全量帧无导出。
    pub(crate) compositor_export_cache: Option<(Vec<ExportedAnimationDeclaration>, Vec<PaintAnimationScope>)>,
    /// 图像固有尺寸缓存（image_key hash → (width, height)）。
    pub(crate) image_sizes: HashMap<u64, (f32, f32)>,
    /// R4553：图像纯色缓存（url_hash → RGBA，ImageData::solid_color）——clip:text url
    /// 背景层恒色性判定（css-backgrounds-4 §background-clip:text）。宿主注入（image_sizes
    /// 同款模式）；未注入 → url 层恒色性不可判 → 恒色染色禁用（现状行为）。
    pub(crate) image_solid_colors: HashMap<u64, [u8; 4]>,
    /// R3906：图像自然位图尺寸（image_key hash → (width, height)），paint 层专用。
    pub(crate) image_natural_sizes: HashMap<u64, (f32, f32)>,
    /// 仅含宽高比、无确定固有尺寸的图像信号（image_key hash → ratio）。
    ///
    /// 仅 %-dim / viewBox-only SVG 出现（CSS §10.3.2）：这些 SVG 无确定固有尺寸，
    /// 仅有 viewBox 宽高比。布局须以 ratio-only 处理（不设确定 size，仅设 aspect_ratio），
    /// 让 taffy/flex 按上下文 ratio-derive。由调用方从解码后的 ImageCache 填充。
    pub(crate) image_ratios: HashMap<u64, f32>,
    /// no-ratio 图像信号（image_key hash → (真实固有宽, 真实固有高)，各 Option）。
    ///
    /// 仅 no-ratio SVG 出现（CSS §10.3.2）：width/height 非双绝对且无 viewBox，既无确定
    /// 固有尺寸也无固有宽高比。usvg 对缺失维的默认值非真实固有尺寸。值为真实固有维
    ///（仅 abs 属性存在的维，缺失维 None）；布局须**不设 aspect_ratio**，缺失维按
    /// default object size（宽 300 / 高 150）回退。由调用方从解码后的 ImageCache 填充。
    pub(crate) image_no_ratio: HashMap<u64, (Option<f32>, Option<f32>)>,
    /// CSS font-family 查找表（字体族名 → FontId）。
    pub(crate) font_resolver: HashMap<String, u32>,
    /// R4276：渲染侧字体加载器（filter url() 非常量链 isolate 离屏栅格化前提）。
    /// 未设置时 isolate 机制整体旁路（行为回 R4273 态）。
    pub(crate) font_loader: Option<std::sync::Arc<zero_render_foundation::font::loader::FontLoader>>,
    /// R4279：文档基准目录（filter url() 链内 feImage 相对 href 的 file 解析基准）。
    pub(crate) document_base: Option<std::path::PathBuf>,
    /// R4282：渲染侧 ImageCache 共享句柄（isolate 离屏栅格化用）。
    pub(crate) shared_image_cache:
        Option<std::sync::Arc<std::sync::Mutex<zero_render_foundation::image_cache::ImageCache>>>,
    /// 当前文档 URL（用于解析相对 `<img src>` 与 image_sizes 键）。
    pub(crate) document_url: Option<String>,
    /// R5382：文档级语义 URL（`:visited` 同文档臂、document.URL native 读等 DOM 层
    /// 判定专用）——与 [`Self::document_url`]（子资源解析）分离：测试 harness
    /// （reftest runner）页面无真实导航 URL，图片插入键按 raw src 哈希，若复用
    /// document_url 注入会让 painter 侧解析键与插入键错位（R4996 链条，corpus
    /// 2182F 实证）。真实导航两值同源；仅 harness 语境分叉。
    pub(crate) selector_document_url: Option<String>,
    /// 文档 referrer（来源页 URL；`document.referrer` 读，导航层注入 = 导航前的页面 URL）。
    pub(crate) referrer: Option<String>,
    /// T61：用户打印页面设置（打印预览设置面板注入；None = 沿用 `@page`/引擎默认，
    /// reftest 等引擎直用路径不注入、零行为变更）。
    pub(crate) print_page_setup: Option<PrintPageSetup>,
    /// S1 文档级指纹缓存（设计卡 §2.1：文档级输入指纹 → 跨代整帧复用；结构与
    /// kill-switch 见 [`frame_fingerprint`]）。
    pub(crate) frame_fingerprint_cache: frame_fingerprint::FrameFingerprintCache,
    /// 缓存的布局结果。
    pub(crate) cached_layout: Option<LayoutResult>,
    /// T102（K2 publish 组装税摊销）：主线程命中测试快照复用槽。`from_document`
    /// 全量重建（LayoutBox 树深拷＋逐元素 meta 字符串＋唯一 selector O(N²) 构建）是
    /// publish 组装段最大单面（T102 探针 cnblogs 18.4ms/90.6%，probe-split.json），
    /// 而加载相逐级 publish 间 doc/layout/styles 三输入常不变（T97 实测重/基线图元
    /// 计数相同）。失效模型：三输入字段（`cached_doc`/`cached_layout`/`cached_styles`）
    /// 任一被替换即置脏（见 `invalidate_hit_test_cache` 调用点）——DOM mutation 均
    /// 经样式+布局重算路径（`apply_dom_mutations_and_render` 族），故字段替换覆盖
    /// 全部内容变化；导航换代替换 `cached_doc` 同理。`RefCell` 与 `cached_doc` 同源
    /// 单线程约束（无并发 borrow）；`Arc` 而非 `Rc` 因下游 js_worker 共享槽跨线程
    /// 消费（`HitTestCache` 已为 Send+Sync——既有 `Arc::new(cache.clone())` 路径为证）。
    pub(crate) hit_test_cache: RefCell<Option<std::sync::Arc<hit_test::HitTestCache>>>,
    /// T102 诊断：最近一次 [`Self::build_hit_test_cache`] 是否命中复用槽（1=复用）。
    /// ZW_RESIZE_TRACE 遥测消费（`publish assemble` 行 `hitreuse=` 字段）。
    pub(crate) hit_test_last_reuse: Cell<bool>,
    /// 缓存的 DOM（用于命中测试）。`Rc<RefCell<Document>>` 共享（P1b L1a，R3106）——
    /// 原生 DOM 绑定（engine::dom_bindings）经 [`Self::cached_doc_shared`] 取同一句柄，
    /// 读/写同一 live Document（闭合 R3097 read-only 快照限制；详见
    /// `docs/specs/p1b-v8-native-bindings-rfc.md` §3.7）。`RefCell` 单线程顺序 borrow
    /// （脚本执行与渲染顺序，无并发 borrow_mut）。
    pub(crate) cached_doc: Option<Rc<RefCell<Document>>>,
    /// CSS 解析缓存（repaint_cached_viewport 路径）：外部 css 文本与对应 stylesheets。
    ///
    /// `render_incremental`（resize/color-scheme/media 帧）每帧调用
    /// `repaint_cached_viewport` 重新 `collect_stylesheets`——tokenize+parse 相同 CSS
    /// 文本是纯浪费（动画/交互帧每帧重复）。文本相同（DOM 未变——见失效点）直接复用
    /// 解析结果。`render_html` 族替换 cached_doc 时置 None 失效。
    pub(crate) cached_css_text: Option<String>,
    /// 与 `cached_css_text` 配对的解析结果。
    pub(crate) cached_stylesheets: Vec<Stylesheet>,
}

/// 管线阶段耗时。
#[derive(Debug, Clone, Default)]
pub struct PipelineTimings {
    /// HTML 解析耗时（毫秒）。
    pub parse_ms: f64,
    /// 样式计算耗时（毫秒）。
    pub style_ms: f64,
    /// 布局计算耗时（毫秒）。
    pub layout_ms: f64,
    /// 绘制命令生成耗时（毫秒）。
    pub paint_ms: f64,
    /// 管线内提交段耗时（毫秒）——绘制完成后缓存写回/换代清零/结果组装/指纹回填
    /// 等收尾副作用。仅预算路径（`advance_budgeted_render`）计时，其余路径恒 0.0；
    /// 不计入 `total_ms`（total 语义 = parse+style+layout+paint 四段和，冻结不扩，
    /// 消费方按四段口径读）。例外：指纹命中臂（`hit`）无四段工作，`total_ms` 即
    /// 命中耗时且 `commit_ms` 同值（DF-F2 口径注释，基线既有行为，消费方
    /// `runtime.rs` 直读 total 判命中快径，不经四段和）。
    pub commit_ms: f64,
    /// 总耗时（毫秒）。
    pub total_ms: f64,
    /// 本次渲染执行 HTML 解析的次数。
    pub parse_count: u32,
    /// 本次渲染执行样式计算的次数。
    pub style_count: u32,
    /// 本次渲染执行布局计算的次数。
    pub layout_count: u32,
    /// 本次渲染执行绘制的次数。
    pub paint_count: u32,
}

/// 渲染结果 — 包含 display list、布局、计时和统计信息。
///
/// Clone（S1 帧指纹缓存）：命中路径从 [`FrameFingerprintCache`](crate::pipeline::frame_fingerprint::FrameFingerprintCache)
/// 复制整帧（layout root 已 Arc 共享 O(1)，图元克隆为 O(n) 数据拷贝）。
#[derive(Clone)]
pub struct RenderResult {
    /// 本帧 display list（图元 + 脏区域）。
    pub display_list: DisplayList,
    /// 布局结果。
    pub layout: LayoutResult,
    /// 各阶段计时。
    pub timings: PipelineTimings,
    /// 渲染统计信息（draw call 估算、图元数量、剔除数量）。
    pub stats: RenderStats,
    /// R3268 canvas 显示链路：本帧 canvas 像素快照（ctx_id, w, h, rgba），
    /// 调用方在渲染前注入 ImageCache（图元 image_key = ctx_id）。
    pub canvas_images: Vec<(u64, u32, u32, Vec<u8>)>,
    /// M2-S1b：本帧可合成动画声明集（flag 关闭恒空；renderer 换算协议
    /// `CompositorAnimationState` 并维护单调钟锚点）。
    pub animation_declarations: Vec<ExportedAnimationDeclaration>,
    /// M2-S1b：本帧 paint 动画作用域（已过视口剔除区间修复；flag 关闭恒空）。
    pub animation_scopes: Vec<PaintAnimationScope>,
}

impl RenderResult {
    /// 本帧图元序列（`display_list.primitives` 的便捷访问）。
    pub fn primitives(&self) -> &RenderPrimitives {
        &self.display_list.primitives
    }

    /// 整帧渲染结果常驻字节估算（T79 账外域仪拍：env 门测量读数，非行为路径）。
    ///
    /// 口径：图元（[`RenderPrimitives::estimated_resident_bytes`]）与脏区域
    /// 槽位、布局树（[`LayoutResult::estimated_resident_bytes`]，按布局根
    /// `Arc` 指针经 `seen_roots` 去重——跨活帧/缓存条目共享同一树时只计一次）、
    /// canvas 像素缓冲、动画声明/作用域槽位之和。timings/stats 为纯标量不计。
    /// 图元/canvas 等深拷贝面是真实分配，逐份持有各自计数。
    pub fn estimated_resident_bytes(&self, seen_roots: &mut std::collections::HashSet<usize>) -> u64 {
        fn vec_cap<T>(v: &Vec<T>) -> u64 {
            (std::mem::size_of::<T>().saturating_mul(v.capacity())) as u64
        }
        let mut total = self
            .display_list
            .primitives
            .estimated_resident_bytes()
            .saturating_add(vec_cap(&self.display_list.dirty_rects));
        let root_ptr = std::sync::Arc::as_ptr(&self.layout.root) as usize;
        if seen_roots.insert(root_ptr) {
            total = total.saturating_add(self.layout.estimated_resident_bytes());
        }
        total = total.saturating_add(vec_cap(&self.canvas_images));
        for (_, _, _, rgba) in &self.canvas_images {
            total = total.saturating_add(rgba.capacity() as u64);
        }
        total = total
            .saturating_add(vec_cap(&self.animation_declarations))
            .saturating_add(vec_cap(&self.animation_scopes));
        total
    }
}

/// 从图元与脏区域组装 [`RenderResult`]（S1 DisplayList 契约）。
pub(crate) fn make_render_result(
    primitives: RenderPrimitives,
    dirty_rects: Vec<(f32, f32, f32, f32)>,
    layout: LayoutResult,
    timings: PipelineTimings,
    mut stats: RenderStats,
    canvas_images: Vec<(u64, u32, u32, Vec<u8>)>,
    animation_declarations: Vec<ExportedAnimationDeclaration>,
    animation_scopes: Vec<PaintAnimationScope>,
) -> RenderResult {
    let display_list = DisplayList::new(primitives, dirty_rects.clone());
    display_list.apply_stats_dirty_rects(&mut stats);
    RenderResult {
        display_list,
        layout,
        timings,
        stats,
        canvas_images,
        animation_declarations,
        animation_scopes,
    }
}

/// 从布局树收集指定 DOM 节点的脏矩形（视口 CSS 像素）。
fn layout_dirty_rects_for_nodes(
    root: &zero_layout_engine::LayoutBox,
    node_ids: &[NodeId],
    viewport_w: f32,
    viewport_h: f32,
) -> Vec<(f32, f32, f32, f32)> {
    use std::collections::HashSet;
    let targets: HashSet<NodeId> = node_ids.iter().copied().collect();
    let mut out = Vec::new();
    collect_node_dirty_rects(root, 0.0, 0.0, &targets, &mut out);
    if out.is_empty() {
        vec![(0.0, 0.0, viewport_w, viewport_h)]
    } else {
        out
    }
}

fn collect_node_dirty_rects(
    layout_box: &zero_layout_engine::LayoutBox,
    offset_x: f32,
    offset_y: f32,
    targets: &std::collections::HashSet<NodeId>,
    out: &mut Vec<(f32, f32, f32, f32)>,
) {
    let abs_x = offset_x + layout_box.x;
    let abs_y = offset_y + layout_box.y;
    if layout_box.node_id.is_some_and(|id| targets.contains(&id)) {
        out.push((abs_x, abs_y, layout_box.width, layout_box.height));
    }
    let child_ox = abs_x + layout_box.content_x;
    let child_oy = abs_y + layout_box.content_y;
    for child in &layout_box.children {
        collect_node_dirty_rects(child, child_ox, child_oy, targets, out);
    }
}

/// `FontFamilyMetrics` 映射 → style-system `FontRelativeMetrics` 映射（f32 比率 →
/// f64，六字段全量）。`RenderPipeline::set_font_metric_map` 与 headless 宿主
/// @font-face 增量刷新（webview `load_page_font_faces` 装载页内 face 后合并回推
/// pipeline 实例 + 进程级兜底双通道）共用同一换算——两侧口径漂移即 gCS 与盒宽
/// 分裂（zeroweb-guidelines #3 度量单一 owner，同 `build_style_metric_map` 口径）。
pub fn relative_metrics_from_family_map(
    map: &zero_render_foundation::font::FontFamilyMetricMap,
) -> std::collections::HashMap<String, zero_style_system::FontRelativeMetrics> {
    map.iter()
        .map(|(family, metrics)| {
            (
                family.clone(),
                zero_style_system::FontRelativeMetrics {
                    ex_height: f64::from(metrics.ex_height),
                    cap_height: f64::from(metrics.cap_height),
                    ch_width: f64::from(metrics.ch_width),
                    ic_width: f64::from(metrics.ic_width),
                    ic_height: f64::from(metrics.ic_height),
                    size_adjust: f64::from(metrics.size_adjust),
                },
            )
        })
        .collect()
}

/// 进程级兜底度量通道写入口（webview headless @font-face 增量刷新用——webview 不
/// 直依 zero-style-system，经 engine 边界转发；采纳进各 `StyleSystem::new()` 实例
/// 仍走实例 setter 的 `ZW_FIRST_AVAILABLE_FONT_METRICS` 灭活阀）。
pub fn set_process_font_relative_metrics(
    relative: &std::collections::HashMap<String, zero_style_system::FontRelativeMetrics>,
) {
    zero_style_system::set_process_font_metric_map(relative);
}

impl RenderPipeline {
    /// 设置页面焦点所有者，供原生控件状态外观使用。
    pub fn set_focused_selector(&mut self, selector: Option<&str>) {
        self.focused_selector = selector.map(str::to_string);
    }

    /// R-s31：注入运行时模态 dialog selector 列表（runner 探测环/host 经 shim
    /// `_zwDialogModalAllSels()` 轮询——模态性只在 shim JS 栈，DOM 序列化不携带）。
    /// CSS `:modal` 判定与 `dialog:modal` UA `position:fixed` 定位共用本真相源
    ///（HTML 渲染规范 #modal-dialogs + Selectors L4 `:modal-pseudo`）。
    pub fn set_modal_dialog_selectors(&mut self, selectors: Vec<String>) {
        self.modal_dialog_selectors = selectors;
    }

    /// 刀k215：注入运行时 popover showing selector 列表（runner 探测环/host 经 shim
    /// `_zwPopShowingAllSels()` 轮询——showing 态只在 shim JS top-layer 表，DOM 序列化
    /// 不携带）。menulist 关态 UA display:none 的 render 真相源（HTML §6.12.1
    /// popover showing state + 渲染规范 UA stylesheet menulist 关态面）。
    pub fn set_popover_showing_selectors(&mut self, selectors: Vec<String>) {
        self.popover_showing_selectors = selectors;
    }

    /// 设置当前焦点是否来自键盘导航（Tab/Shift+Tab）。仅键盘焦点绘制 UA 默认
    /// 焦点环（点击/JS 聚焦不画，对齐 Chrome :focus-visible 行为）。
    pub fn set_focused_from_keyboard(&mut self, from_keyboard: bool) {
        self.focused_from_keyboard = from_keyboard;
    }

    /// R4353：脚本化滚动偏移（reftest harness 自 scrollTop/scrollLeft 记录回流）。
    /// paint 期经 doc 解析 selector → NodeId，应用内容 origin 平移 + local 背景相位。
    pub fn set_scroll_offsets(&mut self, offsets: Vec<(String, f32, f32)>) {
        self.scroll_offsets = offsets;
    }

    /// R5052：脚本化文本选区回流（selector 未解析态；仅 reftest harness 注入——产品
    /// 路径不回流，生产选区高亮属后续切片）。
    pub fn set_text_selections(&mut self, selections: Vec<(String, usize, usize)>) {
        self.text_selections = selections;
    }

    /// R5384：Selection 插入点回流（css-ui-4 caret 定位；selector 未解析态；仅
    /// reftest harness 注入——产品路径不回流，与 text_selections 同账）。
    pub fn set_ce_caret(&mut self, spec: Option<(String, Vec<usize>, usize, bool)>) {
        self.ce_caret_spec = spec;
    }

    /// 返回当前宿主焦点 selector。
    pub fn focused_selector(&self) -> Option<&str> {
        self.focused_selector.as_deref()
    }

    /// R4241：焦点注入 render Document（`:focus`/`:focus-within` 样式判定源，Selectors L4 §13/§14）。
    /// render 路径的 Document 每帧从 HTML 重建，retained 焦点（`focused_selector`——宿主经 shim
    /// FocusChanged 同步；native 路径则由 `.focus()` 桥直接写 live Document）不携带 → parse 后
    /// 显式注入。painter 的 `set_focused_node` 只管原生控件焦点外观，此处补样式匹配面。
    fn inject_focus_state(&self, doc: &mut zero_dom::Document) {
        if let Some(selector) = self.focused_selector.as_deref()
            // 45 号 shadow-dom-rendering M1：经 [`find_by_selector`] 单漏斗解析——
            // `doc.query_selector` 带封装门（不降 ShadowRoot 子树）且不识 zwsh 形态，
            // shadow 树内焦点（`zwsh<len>:<host>|<local>`，R3254-M7' FocusChanged 通道
            // 的 shadow 臂铸造地址）解析恒 miss → `:focus` 永不命中宿主（B4
            // focus-pseudo-on-shadow-host 勘根）。单漏斗含 shadow 域 fastpath，常规
            // selector 路径行为不变（structural fastpath + 通用引擎同序）。
            && let Some(id) = crate::js_dom_bridge::find_by_selector(doc, selector)
        {
            doc.set_focus_element(Some(id));
        }
    }

    /// R5384：Selection 插入点解析注入——spec（CE 宿主 selector + 宿主内 childNodes
    /// 索引路径 + 偏移 + 端点是否文本）解析为 (宿主, 文本容器, 字符偏移) 写入 painter
    /// （css-ui-4 caret-shape/caret-color 插入点定位；shim 端点语义见
    /// `__zw_dump_ce_caret` 注释）。元素端点（child 索引 k = 插入位在 child[k-1] 与
    /// child[k] 之间）落相邻文本子：前驱文本 → 其末尾（collapseToEnd/selectAllChildren
    /// 的行尾形态、block-fallback 的元素前插入位），否则后继文本 → 其起点。stale
    /// selector / 路径越界 / 无相邻文本 → 不注入（不绘 caret）。
    fn inject_ce_caret_target(&self, doc: &zero_dom::Document, painter: &mut Painter) {
        let Some((selector, path, offset, is_text)) = self.ce_caret_spec.as_ref() else {
            return;
        };
        let Some(host) = doc.query_selector(doc.root(), selector) else {
            return;
        };
        let mut container = host;
        let mut path_ok = true;
        for &idx in path {
            match doc.get(container).and_then(|n| n.children.get(idx).copied()) {
                Some(c) => container = c,
                None => {
                    path_ok = false;
                    break;
                }
            }
        }
        if !path_ok {
            return;
        }
        let target = if *is_text {
            // 端点 = 文本节点：偏移即字符位。UTF-16 码元 ≈ char（BMP/ASCII 语料等价；
            // 代理对面 painter 钳制到片段字符数，FIXME astral）。
            Some((host, container, *offset))
        } else {
            // 端点 = 元素：插入位在 child[k-1] 与 child[k] 之间，落相邻文本子。
            let kids: Vec<zero_dom::NodeId> = doc.get(container).map(|n| n.children.clone()).unwrap_or_default();
            let text_len = |id: zero_dom::NodeId| -> usize {
                match doc.get(id).map(|n| &n.kind) {
                    Some(zero_dom::NodeKind::Text(t)) => t.content.chars().count(),
                    _ => 0,
                }
            };
            if *offset > 0
                && let Some(&prev) = kids.get(offset - 1)
                && matches!(doc.get(prev).map(|n| &n.kind), Some(zero_dom::NodeKind::Text(_)))
            {
                Some((host, prev, text_len(prev)))
            } else if let Some(&next) = kids.get(*offset)
                && matches!(doc.get(next).map(|n| &n.kind), Some(zero_dom::NodeKind::Text(_)))
            {
                Some((host, next, 0))
            } else {
                // 两侧均非文本（纯替换元素/空宿主）——插入点无文本锚，不注入
                //（空宿主 caret 由盒级 paint_empty_editable_caret 路径承担）。
                None
            }
        };
        // 归因替身 = 文本节点的父元素（IFC 对 inline 包裹文本按父元素归因；div 直属
        // 文本片段归因文本节点自身——两形探针实证，painter 双臂匹配）。
        if let Some((_, container_id, char_off)) = target {
            let alt = doc.parent_node(container_id).filter(|&p| p != container_id);
            painter.set_ce_caret_target(container_id, alt, char_off);
        }
    }

    /// R-s31：模态 dialog 状态注入 render Document（`:modal` 样式判定 + `dialog:modal`
    /// UA `position:fixed` 定位开关）。render 路径的 Document 每帧从 HTML 重建，模态性
    /// 只在 shim JS 栈（DOM 序列化不携带）→ parse 后从 `modal_dialog_selectors` 显式
    /// 注入（镜像 `inject_focus_state`；Selectors L4 `:modal-pseudo` + 渲染规范
    /// #modal-dialogs）。selector 解析失败的项跳过（dialog 已移除的 stale 残留）。
    fn inject_modal_state(&self, doc: &mut zero_dom::Document) {
        if self.modal_dialog_selectors.is_empty() {
            return;
        }
        let ids: Vec<NodeId> = self
            .modal_dialog_selectors
            .iter()
            .filter_map(|selector| doc.query_selector(doc.root(), selector))
            .collect();
        if !ids.is_empty() {
            doc.set_modal_dialogs(ids);
        }
    }

    /// 刀k215：popover showing 注入 render Document（menulist 关态 UA display:none
    /// 样式判定源，镜像 `inject_modal_state`；HTML §6.12.1
    /// https://html.spec.whatwg.org/multipage/popover.html#popover-showing-state）。
    /// selector 解析失败的项跳过（popover 已移除的 stale 残留）。空集**不早退注入**：
    /// fresh-parse doc 恒初态（空集＝全关），镜像 modal 的「非空才 set」在此等价
    ///（fresh-parse 每次重建无 stale 可清）。
    fn inject_popover_state(&self, doc: &mut zero_dom::Document) {
        if self.popover_showing_selectors.is_empty() {
            return;
        }
        let ids: Vec<NodeId> = self
            .popover_showing_selectors
            .iter()
            .filter_map(|selector| doc.query_selector(doc.root(), selector))
            .collect();
        if !ids.is_empty() {
            doc.set_popover_showing(ids);
        }
    }

    /// R3268：设置 CanvasRegistry（宿主创建，与 register_dom_callbacks 共享同一实例——
    /// canvas 显示链路：JS getContext 写入的像素经 painter 桥接为图元）。
    pub fn set_canvas_registry(
        &mut self,
        registry: Option<std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>>>,
    ) {
        self.canvas_registry = registry;
    }

    /// S1 指纹 canvas 基线下推：文档换代时由宿主传入导航起点的 registry context
    /// 数（`WebView::prepare_document_state` 的 T13 S5 清理/保留决策之后取值）。
    pub fn set_canvas_ctx_baseline(&mut self, baseline: usize) {
        self.canvas_ctx_baseline = baseline;
    }

    /// 创建新的渲染管线。
    ///
    /// # 参数
    ///
    /// - `viewport_width` — 视口宽度（像素）
    /// - `viewport_height` — 视口高度（像素）
    pub fn new(viewport_width: f32, viewport_height: f32) -> Self {
        // S1：构造即把视口同步进样式系统（Style 步每会话幂等重放同值）——若留
        // StyleSystem 侧 None 初始态，首会话 Style 步 None→Some 会 bump
        // `context_version`，令首个 styled 帧的指纹键与后续同输入会话漂移。
        let mut style_system = StyleSystem::new();
        style_system.set_viewport(f64::from(viewport_width), f64::from(viewport_height));
        Self {
            canvas_registry: None,
            canvas_ctx_baseline: 0,
            viewport_width,
            viewport_height,
            style_system,
            layout_engine: LayoutEngine::new(viewport_width, viewport_height),
            dirty_tracker: DirtyTracker::new(),
            animation_clock: AnimationClock::new(),
            transition_clock: TransitionClock::new(),
            pending_transition_baseline: None,
            pending_transition_events: Vec::new(),
            pending_animation_events: Vec::new(),
            cached_styles: HashMap::new(),
            form_control_values: HashMap::new(),
            persistent_handle_nodes: HashMap::new(),
            detached_sel_nodes: crate::js_dom_bridge::DetachedNodeStash::default(),
            sel_renames: HashMap::new(),
            form_control_compositions: HashMap::new(),
            defer_render: false,
            focused_selector: None,
            modal_dialog_selectors: Vec::new(),
            popover_showing_selectors: Vec::new(),
            focused_from_keyboard: false,
            scroll_offsets: Vec::new(),
            text_selections: Vec::new(),
            ce_caret_spec: None,
            cached_layout: None,
            hit_test_cache: RefCell::new(None),
            hit_test_last_reuse: Cell::new(false),
            cached_doc: None,
            cached_css_text: None,
            cached_stylesheets: Vec::new(),
            skip_indicators: true,
            xml_form: false,
            compositor_animations: false,
            compositor_export_cache: None,
            image_sizes: HashMap::new(),
            image_solid_colors: HashMap::new(),
            image_natural_sizes: HashMap::new(),
            image_ratios: HashMap::new(),
            image_no_ratio: HashMap::new(),
            font_resolver: HashMap::new(),
            font_loader: None,
            document_base: None,
            shared_image_cache: None,
            document_url: None,
            selector_document_url: None,
            referrer: None,
            print_page_setup: None,
            frame_fingerprint_cache: frame_fingerprint::FrameFingerprintCache::new(4),
        }
    }

    /// 设置当前文档 URL（导航时由 webview 传入，供相对路径子资源解析）。
    pub fn set_document_url(&mut self, url: Option<&str>) {
        self.document_url = url.map(str::to_string);
    }

    /// R5382：设置文档级语义 URL（DOM 层判定专用，见 `selector_document_url` 字段注）。
    /// 未设置时回落 [`Self::document_url`]（真实导航两值同源）。
    pub fn set_selector_document_url(&mut self, url: Option<&str>) {
        self.selector_document_url = url.map(str::to_string);
    }

    /// 当前文档 URL。
    pub fn document_url(&self) -> Option<&str> {
        self.document_url.as_deref()
    }

    /// 设置文档 referrer（导航时由 webview 传入 = 导航前的页面 URL，供 `document.referrer` 读）。
    pub fn set_referrer(&mut self, referrer: Option<&str>) {
        self.referrer = referrer.map(str::to_string);
    }

    /// 文档 referrer（来源页 URL）。
    pub fn referrer(&self) -> Option<&str> {
        self.referrer.as_deref()
    }

    /// 设置是否跳过属性指示器。
    ///
    /// 指示器是绘制在元素边角的调试标记（如 border-collapse 橙色双线），
    /// 不属于网页内容，新建 pipeline 默认跳过（生产/reftest 干净渲染）；
    /// 调试可视化或指示器专项测试可调 `set_skip_indicators(false)` 显式开启。
    pub fn set_skip_indicators(&mut self, skip: bool) {
        self.skip_indicators = skip;
    }

    /// 设置 XML 文档形态旗标（刀k448）：开启时 render_html 解析出的 Document 带
    /// XML 形态标记（语言解析分流消费面）。默认关，flag 关零行为变化。
    pub fn set_xml_form(&mut self, on: bool) {
        self.xml_form = on;
    }

    /// M2-S1b：设置合成动画采样 flag（renderer 由 `compositor_animations_enabled()`
    /// × `FramePublishMode::Compositor` 计算；仅影响 render_html 导出/作用域路径，
    /// flag 关闭时渲染输出逐字节不变）。
    pub fn set_compositor_animations(&mut self, enabled: bool) {
        self.compositor_animations = enabled;
    }

    /// 设置图像固有尺寸缓存。
    ///
    /// 用于 background-image 的 background-size: auto 计算。
    /// 键为图像 URL 的 hash 值，值为 (width, height) 像素尺寸。
    pub fn set_image_sizes(&mut self, sizes: HashMap<u64, (f32, f32)>) {
        self.image_sizes = sizes;
    }

    /// R4553：注入图像纯色缓存（宿主从 ImageCache 提取，image_sizes 同款模式）。
    pub fn set_image_solid_colors(&mut self, colors: HashMap<u64, [u8; 4]>) {
        self.image_solid_colors = colors;
    }

    /// 设置 ratio-only 图像信号缓存（CSS §10.3.2，仅 SVG 出现）。
    ///
    /// 键为图像 URL 的 hash 值，值为 viewBox 宽高比（width/height）。这些图像无确定
    /// 固有尺寸，布局须仅设 aspect_ratio、不设确定 size。
    pub fn set_image_ratios(&mut self, ratios: HashMap<u64, f32>) {
        self.image_ratios = ratios;
    }

    /// 设置 no-ratio 图像信号缓存（CSS §10.3.2，仅 no-ratio SVG 出现）。
    ///
    /// 键为图像 URL 的 hash 值，值为 (真实固有宽, 真实固有高)（各 Option，缺失维 None）。
    /// 这些 SVG 既无确定固有尺寸也无固有宽高比，布局须不设 aspect_ratio、缺失维按
    /// default object size（宽 300 / 高 150）回退。
    pub fn set_image_no_ratio(&mut self, no_ratio: HashMap<u64, (Option<f32>, Option<f32>)>) {
        self.image_no_ratio = no_ratio;
    }

    /// R3906：设置图像自然位图尺寸缓存（所有已解码图像，含 ratio-only SVG 的 usvg
    /// tree.size）。不参与布局 sizing，仅供 paint 层（border-image 9-slice 源矩形）消费。
    pub fn set_image_natural_sizes(&mut self, sizes: HashMap<u64, (f32, f32)>) {
        self.image_natural_sizes = sizes;
    }

    /// 一次 DOM 遍历同时构建三个 img 固有尺寸信号（旧实现 3 次全树遍历）。
    /// R34xx：canvas width/height 内容属性 → 固有尺寸（spec "rules for parsing
    /// non-negative integers"：可选前导 '+' + 前导 ASCII 数字，余忽略；'100.999' →
    /// 100、'0x100' → 0、'+100' → 100、'100e1' → 100；空/无数字 → None）。
    fn parse_nonnegative_int_attr(attr: Option<String>) -> Option<f32> {
        let binding = attr?;
        let s = binding.trim();
        let s = s.strip_prefix('+').unwrap_or(s);
        let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse::<f32>().ok()
    }

    pub(crate) fn build_img_intrinsic_all(
        &self,
        doc: &Document,
    ) -> (
        HashMap<NodeId, (f32, f32)>,
        HashMap<NodeId, f32>,
        HashMap<NodeId, (Option<f32>, Option<f32>)>,
    ) {
        let snapshot = ImgResourceSnapshot {
            sizes: self.image_sizes.clone(),
            ratios: self.image_ratios.clone(),
            no_ratio: self.image_no_ratio.clone(),
            document_url: self.document_url.clone(),
            viewport: (self.viewport_width, self.viewport_height),
        };
        // 刀173：主布局构造产物同步发布静态桥区槽——js_dom_bridge 的重建布局
        //（gCS used echo / pending 视图 rect）经 [`build_img_intrinsic_tables`]
        // 读同一快照构造 per-node 表，与主布局同源（此前桥区裸 compute 无解码
        // 固有尺寸，img/grid 页面 used 值塌 0——grid-minimum-size-grid-items-021
        // 90F 勘根）。
        set_active_img_resource(std::sync::Arc::new(snapshot));
        build_img_intrinsic_tables(doc, &active_img_resource_snapshot())
    }

    /// R2439：`content:url()` 普通元素 element-becomes-replaced 的 sizing pass。
    ///
    /// 对 `content:url(...)` 的普通元素（非 `<img>` 自身），按 image 固有尺寸（`image_sizes`
    /// 经 `extract_css_image_urls` property-agnostic 抓取）设置 width/height（仅 Auto 侧），
    /// 使元素盒自身 sizing 为图尺寸——build_subtree 已抑制其子节点，paint_img_element 渲染图片。
    /// 绕 R109 IFC（IFC 不测 inline replaced img，见 R2438 child-injection 证伪）。
    /// kill-switch `ZW_CONTENT_REPLACE=0`。
    pub(crate) fn apply_content_url_replaced_sizing(
        &self,
        doc: &zero_dom::Document,
        styles: &mut HashMap<NodeId, ComputedStyle>,
    ) {
        if std::env::var("ZW_CONTENT_REPLACE").as_deref() == Ok("0") {
            return;
        }
        use zero_css_parser::values::LengthValue;
        use zero_style_system::property::types::ContentComputedValue;
        // 先收集（nid, w, h），避免迭代 styles 时 mutate 借用冲突。
        // content==Url 已 gate：正常 `<img src=x>`（content Normal）不受影响；仅 content:url
        // 元素（含 content:url 的 `<img>`，on-replaced-element）触发——content:url 覆盖 src。
        // R4044（css-content-3 #2831 on-replaced-element）：元素带 HTML width/height 维度属性时
        // 跳过——维度属性是 presentational hint（css-sizing used size 非 auto），content:url()
        // 只替换 *content* 不改元素自身定尺寸语义；无脑写 Auto 侧会把 `<video width=100
        // height=100>` 压成固有 100×50（element-replacement-on-replaced-element ref 页实证，
        // 页面对 diff 1.04%）。普通元素（span/before 注入 img 等，无维度属性）照旧按图固有尺寸。
        let mut targets: Vec<(NodeId, f32, f32)> = Vec::new();
        for (&nid, st) in styles.iter() {
            // R5022：filter() 图像函数内层 url 同样按图像固有尺寸定尺（剥壳取 url）。
            // g46/R5596：image-set() 选源定尺（css-images-4 #image-set-notation）——
            // 选中选项 url 查解码尺寸，密度校正固有维（÷dppx：0.5x 的 100×50 →
            // 200×100 CSS-px，与设备 DPR 无关）；选源目标=设备 DPR 1.0
            //（FIXME: DPR 布管后透传）。
            let url_density: Option<(String, f64)> = match st.content.inner() {
                ContentComputedValue::Url(u) => Some((u.clone(), 1.0)),
                ContentComputedValue::ImageSet(is) => crate::paint::resolve_image_set_source(&is.options, 1.0),
                _ => None,
            };
            let Some((u, dppx)) = url_density else {
                continue;
            };
            if doc.get(nid).is_some_and(|n| match &n.kind {
                zero_dom::NodeKind::Element(e) => {
                    e.get_attribute("width").is_some() || e.get_attribute("height").is_some()
                }
                _ => false,
            }) {
                continue;
            }
            let key = crate::paint::image_resource_key(&u, self.document_url.as_deref());
            if let Some(&(w, h)) = self.image_sizes.get(&key)
                && w > 0.0
                && h > 0.0
            {
                targets.push((nid, w / dppx as f32, h / dppx as f32));
            }
        }
        for (nid, w, h) in targets {
            if let Some(st) = styles.get_mut(&nid) {
                if matches!(st.width, LengthValue::Auto) {
                    st.width = LengthValue::Px(w.into());
                }
                if matches!(st.height, LengthValue::Auto) {
                    st.height = LengthValue::Px(h.into());
                }
            }
        }
    }

    /// s306（html-semantics M2）：picture `source` 维度属性 → img 缺省尺寸
    ///（R4044 同款 Auto→Px post-style pass——source width/height 不进
    /// style-system presentational hints（crate 边界不混写），img 自身属性
    /// 仍在 hints 面）。spec：选中 source 的 width/height 在 img 自身缺对应
    /// 属性时逐轴充作 img 维度属性缺省；作者 CSS/自身属性在场（style 非
    /// Auto）时让位。
    /// https://html.spec.whatwg.org/multipage/embedded-content.html#the-source-element
    pub(crate) fn apply_source_dimension_defaults(
        &self,
        doc: &zero_dom::Document,
        styles: &mut HashMap<NodeId, ComputedStyle>,
    ) {
        use zero_css_parser::values::LengthValue;
        let ctx = self.media_context();
        let mut targets: Vec<(NodeId, Option<f32>, Option<f32>)> = Vec::new();
        for img_id in doc.get_elements_by_tag_name("img") {
            let Some(src_id) = select_source_element(doc, img_id, &ctx) else {
                continue;
            };
            let w = if doc.get_attribute(img_id, "width").is_none() {
                Self::parse_nonnegative_int_attr(doc.get_attribute(src_id, "width"))
            } else {
                None
            };
            let h = if doc.get_attribute(img_id, "height").is_none() {
                Self::parse_nonnegative_int_attr(doc.get_attribute(src_id, "height"))
            } else {
                None
            };
            if w.is_some() || h.is_some() {
                targets.push((img_id, w, h));
            }
        }
        for (nid, w, h) in targets {
            if let Some(st) = styles.get_mut(&nid) {
                if let Some(w) = w
                    && matches!(st.width, LengthValue::Auto)
                {
                    st.width = LengthValue::Px(w.into());
                }
                if let Some(h) = h
                    && matches!(st.height, LengthValue::Auto)
                {
                    st.height = LengthValue::Px(h.into());
                }
            }
        }
    }

    /// 设置 CSS font-family 查找表。
    ///
    /// 由调用方从 `FontLoader::build_font_resolver()` 构建并传入。
    /// 用于将 CSS font-family 列表解析为具体的 FontId。
    /// R4276：设置渲染侧字体加载器（filter url() 非常量链 isolate 离屏栅格化）。
    pub fn set_font_loader(
        &mut self,
        loader: Option<std::sync::Arc<zero_render_foundation::font::loader::FontLoader>>,
    ) {
        self.font_loader = loader;
    }

    /// R4279：设置文档基准目录（filter url() 链内 feImage 相对 href 解析基准）。
    pub fn set_document_base(&mut self, base: Option<std::path::PathBuf>) {
        self.document_base = base;
    }

    /// R4283：设置渲染侧 ImageCache 共享句柄（filter url() isolate 离屏栅格化用）。
    ///
    /// 宿主在构建页面 ImageCache 后注入 Arc 句柄，`apply_filter_isolates` 的离屏
    /// `render_full_scene` 才能解析子树里的 `<img>` 图元；未注入时收 `None`
    /// （离屏无页面图像，含 `<img>` 的 filter 子树渲染为空）。
    pub fn set_shared_image_cache(
        &mut self,
        cache: Option<std::sync::Arc<std::sync::Mutex<zero_render_foundation::image_cache::ImageCache>>>,
    ) {
        self.shared_image_cache = cache;
    }

    /// R4276：filter url() 非常量链 isolate 应用（svg-filter-reference-isolation-design
    /// 方案 C 步骤 2-4）：子树旁路图元 → render_full_scene 离屏栅格化 → 像素 PNG
    /// data-URI 包装 `<image filter="url(#id)">` 过 resvg（rasterize_svg_at 既有通路）
    /// → 输出 rgba 回注 canvas_images（主遍占位 ImagePrimitive 同 key）。
    /// 链应用失败 → 全透明回退（与 spec 链输出透明一致；抑制已发生不可撤销）。
    fn apply_filter_isolates(
        &self,
        painter: &mut Painter,
        doc: &zero_dom::Document,
        canvas_images: &mut Vec<(u64, u32, u32, Vec<u8>)>,
    ) {
        let isolates = painter.take_filter_isolates();
        if isolates.is_empty() {
            return;
        }
        let Some(loader) = self.font_loader.as_deref() else {
            return;
        };
        let mut glyph_cache = zero_render_foundation::font::cache::GlyphCache::new(64);
        for iso in isolates {
            let w = iso.region.size.width.ceil().max(1.0) as u32;
            let h = iso.region.size.height.ceil().max(1.0) as u32;
            // R4282：页面 ImageCache 注入——含 <img> 的 filter 子树离屏渲染不再为空。
            let mut cache_guard = self
                .shared_image_cache
                .as_ref()
                .map(|c| c.lock().unwrap_or_else(|e| e.into_inner()));
            // R4283：dual-matte 直 alpha 光栅化（alpha 保真 slice 2）——SourceGraphic
            // 携带真实透明语义：region 余量透明（白底会经占位 ImagePrimitive 把余量
            // 涂白，彩色背景漏白盒），resvg 链的 SourceAlpha 不再恒 255。
            let fb = zero_render_foundation::cpu::render_full_scene_straight_alpha(
                w,
                h,
                1.0,
                &iso.primitives,
                loader,
                &mut glyph_cache,
                cache_guard.as_deref_mut(),
                &[],
                &[],
                &[],
                &[],
            );
            // R4283 slice 3：链步骤按 CSS <filter-value-list> **声明序**交错应用
            //（filter-effects-1 §7.1 顺序合成）——function 项走 CPU 直 alpha 应用
            //（straight-alpha 语义：Opacity 写 A 分量、色算子 A 透传），url 项走
            // resvg 链；上一步输出作为下一步 SourceGraphic。
            let mut pixels: Option<Vec<u8>> = None;
            for step in &iso.steps {
                let source = pixels.take().unwrap_or_else(|| fb.data.clone());
                match step {
                    crate::paint::svg_filter_chain::FilterStep::Function(kind) => {
                        let mut step_fb = zero_render_foundation::surface::FrameBuffer::from_rgba(source, w, h)
                            .expect("isolate 像素长度由离屏栅格化保证");
                        zero_render_foundation::cpu::apply_filter_straight_alpha(
                            &mut step_fb,
                            std::slice::from_ref(kind),
                            1.0,
                        );
                        pixels = Some(step_fb.data);
                    }
                    crate::paint::svg_filter_chain::FilterStep::Url(fid) => {
                        let applied = (|| -> Option<Vec<u8>> {
                            let Some(wrapper) = crate::paint::svg_filter_chain::build_wrapper_svg(
                                doc,
                                *fid,
                                &iso.region,
                                &source,
                                self.document_base.as_deref(),
                            ) else {
                                if std::env::var("ZW_URL_CHAIN_DEBUG").as_deref() == Ok("1") {
                                    eprintln!("[url-chain] key={} build_wrapper_svg -> None", iso.key);
                                }
                                return None;
                            };
                            match zero_render_foundation::image_cache::rasterize_svg_at(wrapper.as_bytes(), w, h) {
                                Ok(data) => Some(data.pixels),
                                Err(e) => {
                                    if std::env::var("ZW_URL_CHAIN_DEBUG").as_deref() == Ok("1") {
                                        eprintln!("[url-chain] key={} rasterize err: {e}", iso.key);
                                    }
                                    None
                                }
                            }
                        })();
                        pixels = applied;
                        if pixels.is_none() {
                            break; // 链应用失败 → 全透明回退
                        }
                    }
                }
            }
            let applied = pixels.unwrap_or_else(|| [0, 0, 0, 0].repeat(w as usize * h as usize));
            if std::env::var("ZW_URL_CHAIN_DEBUG").as_deref() == Ok("1") {
                let non_zero = applied.chunks(4).filter(|p| p.iter().any(|c| *c != 0)).count();
                let center = ((h as usize / 2) * w as usize + w as usize / 2) * 4;
                eprintln!(
                    "[url-chain] key={} w={w} h={h} applied_nonzero_px={non_zero} offscreen_nonzero_px={} center={:?}",
                    iso.key,
                    fb.data.chunks(4).filter(|p| p.iter().any(|c| *c != 0)).count(),
                    applied.get(center..center + 4).map(|c| [c[0], c[1], c[2], c[3]]),
                );
            }
            canvas_images.push((iso.key, w, h, applied));
        }
    }

    /// 由调用方从 `FontLoader::build_font_resolver()` 构建并传入。
    pub fn set_font_resolver(&mut self, resolver: HashMap<String, u32>) {
        self.layout_engine.set_font_resolver(resolver.clone());
        if std::env::var("ZW_SHAPED_TEXT").as_deref() != Ok("0")
            // OPTIMIZATION: all-text shaping remains opt-in after its 37x layout
            // regression. Explicit author faces use the same source by default;
            // generic/系统字体 run 走 hmtx 批量测量（ZRG-2026-08-15 修复 A）。
            && (std::env::var("ZW_SHAPED_LAYOUT").as_deref() == Ok("1")
                || std::env::var("ZW_AUTHOR_SHAPED_LAYOUT").as_deref() != Ok("0"))
        {
            self.layout_engine
                .set_advance_source(std::rc::Rc::new(crate::text_metrics::ShapedAdvanceSource::new(
                    generic_font_ids_from_resolver(&resolver),
                )));
        }
        self.font_resolver = resolver;
    }

    /// 注入 per-family 行度量与字体相对单位 aspect 映射。
    ///
    /// 调用方从 `FontLoader::build_line_metric_map()` 构建并传入（拥有所有权，避
    /// FontLoader Rc-share 冲突）。包装为 `FontMetricMap` provider 注入 LayoutEngine，
    /// 经 compute_final_inline_layouts + measure_text_content 双路径触达 IFC，使
    /// 字体 aspect 始终供 style-system 解析字体相对单位。`line-height:normal` 默认对
    /// 显式族名使用真实度量；`ZW_PERFONT_LINEHEIGHT=1` 连 generic 族一并打开，
    /// `=0` 回到历史常数比。
    pub fn set_font_metric_map(&mut self, map: zero_render_foundation::font::FontFamilyMetricMap) {
        let relative_metrics = relative_metrics_from_family_map(&map);
        self.style_system.set_font_metric_map(&relative_metrics);
        let provider: std::rc::Rc<dyn zero_layout_engine::FontMetricProvider> =
            match std::env::var("ZW_PERFONT_LINEHEIGHT").as_deref() {
                Ok("1") => std::rc::Rc::new(zero_layout_engine::FontMetricMap::new(map, true)),
                Ok("0") => std::rc::Rc::new(zero_layout_engine::FontMetricMap::new(map, false)),
                _ => std::rc::Rc::new(zero_layout_engine::FontMetricMap::with_explicit_platform_metrics(map)),
            };
        self.layout_engine.set_font_metric_provider(provider);
    }

    /// 设置用户颜色方案偏好。
    pub fn set_prefers_color_scheme(&mut self, scheme: PrefersColorSchemeValue) {
        self.style_system.set_prefers_color_scheme(scheme);
    }

    /// 设置渲染媒体类型（`@media print/screen/all` 级联过滤据此生效，DC-12）。
    ///
    /// 默认 `Screen`（`StyleSystem` 初始值）= 零行为变更。`Print` 使 `@media print`
    /// 规则在级联中生效、`@media screen` 失效——用于打印预览与 reftest `--media=print`
    /// 量真实 WPT yield（R1991）。镜像 `set_prefers_color_scheme` 的全栈接线入口。
    pub fn set_media_type(&mut self, media_type: zero_css_parser::media_query::MediaType) {
        self.style_system.set_media_type(media_type);
        // R1999：同步传到 layout_engine，使 layout 层可判 Print 模式触发分页 post-process
        //（cascade 已用 style_system.media_type；layout 此前无 media 感知——R1998 缺口）。
        self.layout_engine.set_media_type(media_type);
    }

    /// 设置用户打印页面设置（T61 打印预览设置面板；`None` 清除回 `@page`/引擎默认链）。
    ///
    /// 与 `set_media_type` 同为宿主注入面：真实优先级在 `extract_print_page_geometry`
    /// 统一裁决（`@page` 显式声明 > 用户设置 > A4/0 默认）。
    pub fn set_print_page_setup(&mut self, setup: Option<PrintPageSetup>) {
        self.print_page_setup = setup;
    }

    /// 更新视口尺寸（保留 DOM 缓存，后续需 `repaint_cached_viewport` 重布局）。
    pub fn set_viewport(&mut self, width: f32, height: f32) {
        if (self.viewport_width - width).abs() < f32::EPSILON && (self.viewport_height - height).abs() < f32::EPSILON {
            return;
        }
        self.viewport_width = width;
        self.viewport_height = height;
        self.layout_engine.set_viewport(width, height);
    }

    /// 当前视口的媒体查询上下文（R3881 条件规则展开用；静态偏好取引擎默认）。
    pub(crate) fn media_context(&self) -> zero_css_parser::media_query::MediaContext {
        zero_css_parser::media_query::MediaContext::new(self.viewport_width as f64, self.viewport_height as f64)
    }

    /// 获取动画时钟的可变引用。
    pub fn animation_clock_mut(&mut self) -> &mut AnimationClock {
        &mut self.animation_clock
    }

    /// 获取过渡时钟的可变引用。
    pub fn transition_clock_mut(&mut self) -> &mut TransitionClock {
        &mut self.transition_clock
    }

    /// 取出「自上次 render 后新产生」的过渡事件（R3248 transitionend + R3252 transitionrun/transitionstart）。
    /// 返回 [`TransitionEvent`] 列表（`kind` 区分 Run/Start/End）；每次调用清空缓冲。宿主据此向 JS 派发
    /// `new TransitionEvent(kind.as_event_type(), {propertyName, elapsedTime, bubbles:true})`。
    pub fn take_pending_transition_events(&mut self) -> Vec<TransitionEvent> {
        std::mem::take(&mut self.pending_transition_events)
    }

    /// 取出「自上次 render 后新产生」的动画事件（R3249 animationend + R3250 animationiteration + R3251
    /// animationstart）。返回 [`AnimationEvent`] 列表（`kind` 区分 Start/End/Iteration）；每次调用清空缓冲。
    /// 宿主据此向 JS 派发 `new AnimationEvent(kind.as_event_type(), {animationName, elapsedTime, bubbles:true})`。
    pub fn take_pending_animation_events(&mut self) -> Vec<AnimationEvent> {
        std::mem::take(&mut self.pending_animation_events)
    }

    /// js-dom R342：动画时钟推进泵（runner 动画用例基建）——对 `cached_doc` 重算样式 +
    /// 推进 transition/animation 时钟 + 收集事件到 `pending_*` 缓冲，宿主随后
    /// `take_pending_*_events` 取用派发（与渲染路径同汇流点）。
    ///
    /// 背景：`run_page_scripts` 只执行脚本不重渲染；页面脚本设置 `transition/animation`
    /// 后没有第二轮 `compute_styles`，时钟永不 tick，事件永不产生（WPT
    /// EventListener-invoke-legacy / Event-dispatch-on-disabled-elements 的 CSS 动画
    /// promise_test 依赖此链）。真实时间作为时钟源——宿主在 probe 等待循环中按
    /// 墙钟间隔调用即可自然推进 30ms/100ms 量级的测试动画。
    ///
    /// 无缓存文档/样式表（未渲染过）时 no-op 返 false。
    pub fn tick_animation_clock(&mut self, current_time: f64) -> bool {
        let Some(doc_rc) = self.cached_doc.clone() else {
            return false;
        };
        // R342：宿主两步 apply 预置的过渡基线（before-change style）——一次性消费。
        if let Some(baseline) = self.pending_transition_baseline.take() {
            self.cached_styles = baseline;
            self.invalidate_hit_test_cache();
        }
        let stylesheets = self.cached_stylesheets.clone();
        let doc = doc_rc.borrow();
        // 插值后的 styles 仅用于渲染层——此处丢弃。`cached_styles` 已由
        // `tick_animation_styles` 步骤 4b 写入「原始 computed 基线」（未叠加插值），
        // 下一次 tick 的过渡检测必须与原始基线比较：若把插值后的样式写回，
        // old（插值中间值）≠ new（目标值）会每帧重启过渡、重复发 transitionrun/start。
        let _styles = self.tick_animation_styles(&doc, &stylesheets, current_time);
        drop(doc);
        true
    }

    /// R342：过渡检测基线快照/回种（webview 泵专用）——mutation apply 路径
    /// （`paint_only_incremental`）已把应用后样式写入 `cached_styles`，泵若直接 tick，
    /// 过渡检测「old=应用后 vs new=应用后」恒无差异，transitionrun/start 被吞（探针实证
    /// old_op=0,new_op=0）。泵在 apply 前取基线、apply 后回种，恢复「前样式 vs 后样式」
    /// 的 spec 比较（css-transitions §starting-of-transitions 的 before-change style）。
    pub fn cached_styles_snapshot(&self) -> HashMap<NodeId, ComputedStyle> {
        self.cached_styles.clone()
    }

    /// R342：预置过渡检测基线（见 [`Self::pending_transition_baseline`]）——
    /// 由 [`Self::tick_animation_clock`] 首个 tick 一次性消费。
    pub fn seed_transition_baseline(&mut self, styles: HashMap<NodeId, ComputedStyle>) {
        self.pending_transition_baseline = Some(styles);
    }

    /// R342：对缓存文档重算样式并作为过渡检测基线（不启动过渡、不 tick 时钟）——
    /// 泵「先结构后样式」两步 apply 的第一步消费：结构 mutation（建元素等）应用后
    /// 物化各元素的 before-change style（≈ 真浏览器 gCS flush 的强制样式更新，
    /// css-transitions §starting-of-transitions）。无缓存文档时 no-op。
    pub fn restyle_cached_baseline(&mut self) {
        let Some(doc_rc) = self.cached_doc.clone() else {
            return;
        };
        let stylesheets = self.cached_stylesheets.clone();
        let doc = doc_rc.borrow();
        let styles = compute_styles_for_doc(&mut self.style_system, &doc, &stylesheets);
        drop(doc);
        self.cached_styles = styles;
        self.invalidate_hit_test_cache();
    }

    /// [`Self::tick_animation_clock`] 与渲染路径共用的「重算样式 + 时钟 tick + 事件
    /// 收集」段（自 `render_html_animated` 的 4b–cleanup 段抽取；行为等价重构）。
    /// 返回本轮计算的新样式表（调用方负责写回 `cached_styles`）。
    fn tick_animation_styles(
        &mut self,
        doc: &zero_dom::Document,
        stylesheets: &[zero_css_parser::Stylesheet],
        current_time: f64,
    ) -> HashMap<NodeId, ComputedStyle> {
        self.animation_clock
            .register_from_stylesheets(stylesheets, &self.media_context());
        let mut styles = compute_styles_for_doc(&mut self.style_system, doc, stylesheets);

        // 4b. 过渡检测：比较新旧基础样式，启动必要的过渡
        {
            let old = std::mem::replace(&mut self.cached_styles, styles.clone());
            for (nid, ns) in &styles {
                if let Some(os) = old.get(nid) {
                    self.transition_clock
                        .start_transitions(nid.data().as_ffi(), os, ns, current_time);
                }
            }
        }
        // T102 审查修复（tv F2）：本 helper 经 mem::replace 写 `cached_styles`（动画
        // pump 路径 `tick_animation_clock` 与渲染路径共用），样式基线已换代即置脏
        // hit_test 复用槽——漏置脏则 pump 后命中快照陈旧（hidden/pointer-events
        // 过期元素仍可命中）。渲染路径尾部既有置脏与此幂等。
        self.invalidate_hit_test_cache();

        // 5. 启动动画并应用插值覆盖（事件 → pending 缓冲，宿主取用派发）。
        for (nid, kind, name, elapsed) in
            apply_animation_overrides(&mut self.animation_clock, &mut styles, current_time, None, Some(doc))
        {
            if let Some(sel) = crate::js_dom_bridge::unique_selector_for_node(doc, nid) {
                self.pending_animation_events.push(AnimationEvent {
                    kind,
                    selector: sel,
                    node_key: nid.data().as_ffi(),
                    name,
                    elapsed,
                });
            }
        }

        // 5b. 应用活跃的过渡插值
        let node_ids: Vec<NodeId> = styles.keys().copied().collect();
        for nid in &node_ids {
            let key = nid.data().as_ffi();
            let props = self.transition_clock.tick(key, current_time);
            if !props.is_empty()
                && let Some(s) = styles.get_mut(nid)
            {
                TransitionClock::apply_to_computed_style(&props, s);
            }
        }
        // 过渡事件收集（Run → Start → End 派发序）。
        {
            let mut key_to_nid: HashMap<u64, NodeId> = HashMap::new();
            for nid in &node_ids {
                key_to_nid.insert(nid.data().as_ffi(), *nid);
            }
            let map_sel = |ek: &u64| -> Option<(NodeId, String)> {
                let nid = key_to_nid.get(ek)?;
                let sel = crate::js_dom_bridge::unique_selector_for_node(doc, *nid)?;
                Some((*nid, sel))
            };
            for r in self.transition_clock.drain_just_run() {
                if let Some((nid, sel)) = map_sel(&r.element_key) {
                    self.pending_transition_events.push(TransitionEvent {
                        kind: TransitionEventKind::Run,
                        selector: sel,
                        node_key: nid.data().as_ffi(),
                        property: r.property,
                        elapsed: 0.0,
                    });
                }
            }
            for s in self.transition_clock.drain_just_started() {
                if let Some((nid, sel)) = map_sel(&s.element_key) {
                    self.pending_transition_events.push(TransitionEvent {
                        kind: TransitionEventKind::Start,
                        selector: sel,
                        node_key: nid.data().as_ffi(),
                        property: s.property,
                        elapsed: 0.0,
                    });
                }
            }
            for fin in self.transition_clock.drain_just_finished() {
                if let Some((nid, sel)) = map_sel(&fin.element_key) {
                    self.pending_transition_events.push(TransitionEvent {
                        kind: TransitionEventKind::End,
                        selector: sel,
                        node_key: nid.data().as_ffi(),
                        property: fin.property,
                        elapsed: fin.duration,
                    });
                }
            }
        }
        // R347（CSS Transitions §transitioncancel / CSS Animations §animationcancel）：
        // display:none 的元素其运行中的过渡/动画不再渲染相关 → 取消并派发 cancel 事件。
        // 扫描本轮 computed styles（attached 元素集合），对 display==None 的元素取消时钟条目。
        {
            let now = current_time;
            let mut hidden_keys: std::collections::HashSet<u64> = std::collections::HashSet::new();
            for (nid, st) in &styles {
                if st.display == zero_css_parser::values::DisplayValue::None {
                    hidden_keys.insert(nid.data().as_ffi());
                }
            }
            if !hidden_keys.is_empty() {
                // key→nid 映射（取消事件须映射回元素选择器；node_ids 本轮 5b 已收集）。
                let mut cancel_key_to_nid: HashMap<u64, NodeId> = HashMap::new();
                for nid in &node_ids {
                    cancel_key_to_nid.insert(nid.data().as_ffi(), *nid);
                }
                let mut cancelled_transitions: Vec<(u64, String, f64)> = Vec::new();
                self.transition_clock
                    .cancel_display_none(&hidden_keys, now, &mut cancelled_transitions);
                for (key, property, elapsed) in cancelled_transitions {
                    if let Some(nid) = cancel_key_to_nid.get(&key)
                        && let Some(sel) = crate::js_dom_bridge::unique_selector_for_node(doc, *nid)
                    {
                        self.pending_transition_events.push(TransitionEvent {
                            kind: TransitionEventKind::Cancel,
                            selector: sel,
                            node_key: nid.data().as_ffi(),
                            property,
                            elapsed,
                        });
                    }
                }
                let mut cancelled_animations: Vec<(u64, String, f64)> = Vec::new();
                self.animation_clock
                    .cancel_display_none(&hidden_keys, &mut cancelled_animations);
                for (key, name, elapsed) in cancelled_animations {
                    if let Some(nid) = cancel_key_to_nid.get(&key)
                        && let Some(sel) = crate::js_dom_bridge::unique_selector_for_node(doc, *nid)
                    {
                        self.pending_animation_events.push(AnimationEvent {
                            kind: AnimationEventKind::Cancel,
                            selector: sel,
                            node_key: nid.data().as_ffi(),
                            name,
                            elapsed,
                        });
                    }
                }
            }
        }
        self.transition_clock.cleanup_finished();
        styles
    }

    /// 渲染 HTML 文档（带动画）。
    ///
    /// 与 `render_html` 相同管线，但在样式计算后注册 @keyframes、
    /// 为有 `animation-name` 的元素启动动画、推进时钟并将
    /// 插值属性叠加到 ComputedStyle 上，再进行布局和绘制。
    ///
    /// # 参数
    ///
    /// - `html` — HTML 字符串
    /// - `css` — CSS 字符串
    /// - `current_time` — 当前时间（秒），用于动画时钟推进
    pub fn render_html_animated(&mut self, html: &str, css: &str, current_time: f64) -> RenderResult {
        let total_start = Instant::now();

        // 1. 解析 HTML → DOM
        let parse_start = Instant::now();
        // 刀k522：渲染管线 doc＝活树序列化的 re-parse 视图——selectedcontent 回退面
        // 关闭（判据见 [`zero_dom::parse_html_query_view`]；本 doc 经
        // `cached_doc_shared` 发布为 LIVE_QUERY_DOC，回退面重施会把 AAA/瞬态序列化
        // 形态下已结账的 sc 清空，live-first 查询与活树相悖）。
        let mut doc = zero_dom::parse_html_query_view(html);
        // 刀k448：XML 文档形态旗标下推（语言解析 `element_language` 分流消费——
        // XML 形态 `xml:lang` 全 ns 生效；HTML 形态 per-node ns 规则）。默认关零变化。
        if self.xml_form {
            doc.set_xml_form(true);
        }
        // R5382 补 R3169 同款页面 URL 注入（render_html_in_rect / budget 恢复路径
        // 均已有，本入口此前漏注入——文档 URL 感知特性如 :visited 同文档臂、
        // document.URL native 读在本管线恒 None）。优先 selector_document_url
        //（harness 语境与子资源解析 URL 分离，见字段注），未设置回落 document_url。
        // 双 None 透传无行为面。
        doc.set_url(self.selector_document_url.clone().or(self.document_url.clone()));
        self.inject_focus_state(&mut doc);
        self.inject_modal_state(&mut doc);
        self.inject_popover_state(&mut doc);
        let parse_ms = parse_start.elapsed().as_secs_f64() * 1000.0;

        // 2. 解析 CSS → Stylesheets
        let stylesheets = collect_stylesheets(&doc, css, (self.viewport_width as f64, self.viewport_height as f64));
        // R2010/R2011/R2013：从 `@page { size; margin }` 解析 Print 页几何注入 layout_engine（Screen 零影响）。
        let (page_w, page_h, m_top, m_right, m_bottom, m_left) =
            extract_print_page_geometry(&stylesheets, self.print_page_setup.as_ref());
        self.layout_engine.set_print_page_height(page_h);
        self.layout_engine.set_print_page_width(page_w);
        self.layout_engine.set_print_page_margins(m_top, m_bottom);
        self.layout_engine.set_print_horizontal_margins(m_left, m_right);

        // 3. 注册 @keyframes 到动画时钟
        self.animation_clock
            .register_from_stylesheets(&stylesheets, &self.media_context());

        // 4. 计算样式
        let style_start = Instant::now();
        self.style_system
            .set_viewport(self.viewport_width as f64, self.viewport_height as f64);
        // R342：动画/过渡段（4b–cleanup）抽取为 `tick_animation_styles` 共用 helper
        //（runner 的 `tick_animation_clock` 泵复用同一段；行为等价重构零语义变化）。
        let mut styles = self.tick_animation_styles(&doc, &stylesheets, current_time);
        let style_ms = style_start.elapsed().as_secs_f64() * 1000.0;
        self.apply_source_dimension_defaults(&doc, &mut styles);

        // 6. 计算布局
        let layout_start = Instant::now();
        zero_style_system::zoom::apply_effective_zoom_to_styles(&mut styles);
        let (img_sizes, img_ratios, img_no_ratio) = self.build_img_intrinsic_all(&doc);
        let layout_result =
            self.layout_engine
                .compute_with_img_intrinsic(&doc, &styles, img_sizes, img_ratios, img_no_ratio);
        let layout_ms = layout_start.elapsed().as_secs_f64() * 1000.0;

        // 7. 生成绘制命令
        let paint_start = Instant::now();
        let mut painter = Painter::new();
        painter.skip_indicators = self.skip_indicators;
        painter.image_sizes.clone_from(&self.image_sizes);
        painter.image_solid_colors.clone_from(&self.image_solid_colors);
        painter.image_natural_sizes.clone_from(&self.image_natural_sizes);
        painter.image_no_ratio_keys = self.image_no_ratio.clone();
        painter.image_ratio_keys = self.image_ratios.clone();
        painter.set_form_control_values(self.form_control_values.clone());
        painter.set_form_control_compositions(self.form_control_compositions.clone());
        painter.set_focused_node(
            self.focused_selector
                .as_deref()
                .and_then(|selector| doc.query_selector(doc.root(), selector)),
        );
        painter.set_focused_from_keyboard(self.focused_from_keyboard);
        // R5384：Selection 插入点注入（css-ui-4 caret 定位，reftest 回流面）。
        self.inject_ce_caret_target(&doc, &mut painter);
        painter.set_font_resolver(self.font_resolver.clone());
        painter.set_scroll_offsets(self.scroll_offsets.clone());
        // R5052：文本选区随渲染参数回流（照 R4353 滚动偏移模式）。
        painter.set_text_selections(self.text_selections.clone());
        painter.set_document_url(self.document_url.as_deref());
        painter.set_canvas_registry(self.canvas_registry.clone());
        painter.register_counter_styles(&flatten_conditional_rules(&stylesheets, &self.media_context()));
        painter.viewport_w = self.viewport_width;
        painter.viewport_h = self.viewport_height;
        painter.paint_skip_nodes = layout_result.paint_skip_node_ids.clone();
        painter.grid_gap_geometry = layout_result.grid_gap_geometry.clone();
        painter.viv_leaf_ifc_unconstrained = layout_result.viv_leaf_ifc_unconstrained_node_ids.clone();
        painter.paint(&layout_result.root, &styles, Some(&doc));
        let canvas_images = painter.canvas_images.clone();
        let mut primitives = painter.into_primitives();
        let viewport = paint_cull_viewport(self.viewport_width, self.viewport_height, &layout_result.root);
        // S7b：cull_invisible 原位剔除（primitives 变量即结果，不再返回新对象）
        let stats = primitives.cull_invisible(viewport);
        // 性能门禁优化 S7（2026-08-08）：draw_order 路径下 batch_fills 是纯 clone
        // no-op（ops.rs:273-275），跳过免全量克隆（4400 元素页每帧 ~11k fills）
        let primitives = if primitives.draw_order.is_empty() {
            primitives.batch_fills()
        } else {
            primitives
        };
        let dirty_rects = vec![(0.0, 0.0, viewport.size.width, viewport.size.height)];
        let paint_ms = paint_start.elapsed().as_secs_f64() * 1000.0;

        let total_ms = total_start.elapsed().as_secs_f64() * 1000.0;

        self.form_control_values.clear();
        self.form_control_compositions.clear();
        self.cached_doc = Some(Rc::new(RefCell::new(doc)));
        self.invalidate_hit_test_cache();
        // R100：doc 全量重建（slotmap 换代）——旧 handle→NodeId 全部失效。
        self.persistent_handle_nodes.clear();
        // DOM 已替换：CSS 解析缓存失效（新文档的 <style>/meta 内容可能不同）。
        self.cached_css_text = None;

        let layout = LayoutResult {
            root: layout_result.root.clone(),
            viewport_width: layout_result.viewport_width,
            viewport_height: layout_result.viewport_height,
            paint_skip_node_ids: layout_result.paint_skip_node_ids.clone(),
            viv_leaf_ifc_unconstrained_node_ids: layout_result.viv_leaf_ifc_unconstrained_node_ids.clone(),
            grid_resolved_tracks: layout_result.grid_resolved_tracks.clone(),
            grid_gap_geometry: layout_result.grid_gap_geometry.clone(),
        };
        self.cached_layout = Some(layout_result);
        self.invalidate_hit_test_cache();

        make_render_result(
            primitives,
            dirty_rects,
            layout,
            PipelineTimings {
                parse_ms,
                style_ms,
                layout_ms,
                paint_ms,
                commit_ms: 0.0,
                total_ms,
                parse_count: 1,
                style_count: 1,
                layout_count: 1,
                paint_count: 1,
            },
            stats,
            canvas_images,
            // M2-S1b：动画泵路径（runner 真时间轴）不导出——合成采样域只挂静态
            // 渲染路径（render_html，compositor 发布源）。
            Vec::new(),
            Vec::new(),
        )
    }

    /// 命中测试链接，返回点击位置处 `<a href>` 的目标 URL。
    pub fn hit_test_link(&self, x: f32, y: f32) -> Option<String> {
        let doc = self.cached_doc.as_ref()?.borrow();
        let layout = self.cached_layout.as_ref()?;
        hit_test::hit_test_link(&doc, &layout.root, &self.cached_styles, x, y)
    }

    /// 命中测试图片，返回 `src`（文档原始值）。
    pub fn hit_test_image(&self, x: f32, y: f32) -> Option<String> {
        let doc = self.cached_doc.as_ref()?.borrow();
        let layout = self.cached_layout.as_ref()?;
        hit_test::hit_test_image(&doc, &layout.root, &self.cached_styles, x, y)
    }

    /// 命中测试元素，返回点击位置处最深元素及其布局盒。
    pub fn hit_test_element(&self, x: f32, y: f32) -> Option<hit_test::ElementHit> {
        let doc = self.cached_doc.as_ref()?.borrow();
        let layout = self.cached_layout.as_ref()?;
        hit_test::hit_test_element(&doc, &layout.root, &self.cached_styles, x, y)
    }

    /// 构建主线程只读命中测试快照（与当前缓存 DOM/布局一致）。
    ///
    /// OPTIMIZATION（T102/K2 publish 组装税摊销）：`from_document` 全量重建是
    /// publish 组装段最大单面（探针 cnblogs 18.4ms/90.6%，probe-split.json），
    /// 而相邻 publish 间 doc/layout/styles 三输入常不变（T97 重/基线图元计数
    /// 相同）。本方法跨调用复用上一次快照（失效模型见 [`Self::hit_test_cache`]），
    /// 命中时仅 `Arc` 克隆（指针计数，深拷消失）；任一输入字段被替换即经
    /// [`Self::invalidate_hit_test_cache`] 置空、下次全量重建。复用与否记录于
    /// [`Self::hit_test_last_reuse`] 供 `publish assemble` 遥测判读。
    pub fn build_hit_test_cache(&self) -> Option<std::sync::Arc<hit_test::HitTestCache>> {
        if let Some(cache) = self.hit_test_cache.borrow().clone() {
            self.hit_test_last_reuse.set(true);
            return Some(cache);
        }
        let doc = self.cached_doc.as_ref()?.borrow();
        let layout = self.cached_layout.as_ref()?;
        let cache = std::sync::Arc::new(hit_test::HitTestCache::from_document(
            &doc,
            &layout.root,
            &self.cached_styles,
        ));
        *self.hit_test_cache.borrow_mut() = Some(cache.clone());
        self.hit_test_last_reuse.set(false);
        Some(cache)
    }

    /// T102：三输入字段（`cached_doc`/`cached_layout`/`cached_styles`）任一被
    /// 替换即调用——置空命中测试复用槽，下次 [`Self::build_hit_test_cache`]
    /// 全量重建。调用点覆盖该三字段的全部赋值处（含 pipeline_budget.rs 预算
    /// 两臂与动画 pump 路径——审查修复 tv F1/df D1/tv F2）。
    pub(crate) fn invalidate_hit_test_cache(&self) {
        *self.hit_test_cache.borrow_mut() = None;
    }

    /// T102：最近一次 [`Self::build_hit_test_cache`] 是否命中复用槽（遥测读数）。
    pub fn hit_test_last_reuse(&self) -> bool {
        self.hit_test_last_reuse.get()
    }

    /// uievents-compat M3 尾簇 4：导航边界清跨批 detached 片段 stash（webview 载入
    /// 新页面内容时调用——跨页 stale 片段不复活；页内 remove→re-append 间隔的宿主
    /// 管线全量重建不清——序列化片段跨重建有效）。
    pub fn clear_detached_sel_nodes(&mut self) {
        self.detached_sel_nodes.clear();
    }

    /// slice37（mm-regression 根修）：导航边界清 handle→NodeId 持久表（webview
    /// 文档换代时调用）。`render_html`/`render_html_animated` 全量重建自清（slotmap
    /// 换代语义，R100）；预算渲染路径（`advance_budgeted_render`，renderer 生产导航
    /// 的 AsyncPageLoad 渲染入口）换代不清——旧文档条目残留，下一文档首个
    /// `apply_dom_mutations_full` 预植旧 handle 进 ephemeral map 并经 handle_selectors
    /// 返出，re-pollute worker/webview 反查表（slice37 diag 实证：同 URL 重导航
    /// 逐迭代累积 `__n0..__n10`，`__zw_handle_for_selector` 值扫描命中任意一个，
    /// gEBI 包装绑死旧 identity）。
    pub fn clear_persistent_handle_nodes(&mut self) {
        self.persistent_handle_nodes.clear();
    }

    /// T80 G4（峰域刀）：跨文档换代清 S1 帧指纹缓存（webview 文档换代时调用，
    /// 与 [`Self::clear_persistent_handle_nodes`] 同一导航边界）。
    ///
    /// 条目为整帧深拷贝（文档纯净树 + 计算样式 + 样式表 + 布局结果），单条目
    /// ~9 MiB 级、容量 4 ——键为内容寻址、跨文档不可达（新文档输入必异键），
    /// 死文档条目仅纯滞留（diag 实证：C1→C2 交互期 4 entries 35.16 MiB 零增长，
    /// 无一命中）。S1 同文档重渲染短路径不受影响：条目在文档代内照常读写，
    /// 换代清空只斩跨文档滞留；同址重入由调用方与 canvas 代际门同门跳过
    /// （同内容同键覆盖，滞留无害）。
    pub fn clear_frame_fingerprint_cache(&mut self) {
        self.frame_fingerprint_cache.clear();
    }

    /// s80（html-semantics）：导航边界清跨批 id 改名 journal（旧文档的 selector
    /// 迁移史对新文档无意义——镜像 [`Self::clear_detached_sel_nodes`] 的清空点；
    /// 同页 `render_html` 重建不清——selector 空间延续，见字段文档）。
    pub fn clear_sel_renames(&mut self) {
        self.sel_renames.clear();
    }
}

/// 刀173：主布局 img 资源状态快照（resource 表 + 文档 URL + viewport）——
/// [`Pipeline::build_img_intrinsic_all`] 每次构造时发布到线程内槽
/// （[`ACTIVE_IMG_RESOURCE`]），静态桥区重建布局读同槽构造 per-node 表。
#[derive(Clone)]
pub(crate) struct ImgResourceSnapshot {
    pub sizes: HashMap<u64, (f32, f32)>,
    pub ratios: HashMap<u64, f32>,
    pub no_ratio: HashMap<u64, (Option<f32>, Option<f32>)>,
    pub document_url: Option<String>,
    pub viewport: (f32, f32),
}

thread_local! {
    static ACTIVE_IMG_RESOURCE: std::cell::RefCell<Option<std::sync::Arc<ImgResourceSnapshot>>> =
        const { std::cell::RefCell::new(None) };
}

/// 发布主布局资源快照（线程内最新者胜——同线程同步布局序，无并发覆盖面）。
pub(crate) fn set_active_img_resource(snapshot: std::sync::Arc<ImgResourceSnapshot>) {
    ACTIVE_IMG_RESOURCE.with(|cell| *cell.borrow_mut() = Some(snapshot));
}

/// 取当前快照（无主布局发生过 → None，桥区重建臂按空表回落＝旧行为）。
pub(crate) fn active_img_resource_snapshot() -> std::sync::Arc<ImgResourceSnapshot> {
    ACTIVE_IMG_RESOURCE.with(|cell| {
        cell.borrow().clone().unwrap_or_else(|| {
            std::sync::Arc::new(ImgResourceSnapshot {
                sizes: HashMap::new(),
                ratios: HashMap::new(),
                no_ratio: HashMap::new(),
                document_url: None,
                viewport: (0.0, 0.0),
            })
        })
    })
}
/// 刀173：img/canvas/video/object/embed/applet 固有尺寸表构造——主布局与静态桥区
/// 重建布局（js_dom_bridge gCS used echo / pending 视图 rect / sizing 关键字折算）
/// 共用的单点实现（各分支语义注释保留原样）。`snap` 为主布局发布的
/// [`ImgResourceSnapshot`]（resource 表 + document_url + viewport）。
pub(crate) fn build_img_intrinsic_tables(
    doc: &Document,
    snap: &ImgResourceSnapshot,
) -> (
    HashMap<NodeId, (f32, f32)>,
    HashMap<NodeId, f32>,
    HashMap<NodeId, (Option<f32>, Option<f32>)>,
) {
    let mut sizes = HashMap::new();
    let mut ratios = HashMap::new();
    let mut no_ratio = HashMap::new();
    for img_id in doc.get_elements_by_tag_name("img") {
        // s306：src → srcset → picture/source 有效图源，paint 键与 shim
        // select-an-image-source 选源同口径（R4162 首候选近似 → 密度择优）。
        // 选源 None 时回落旧首候选近似取键——全候选 invalid 且无 src 的
        // broken 形态（r5386 '9e999…x'）密度折算面恒 +Inf → dim 0，键
        // 缺席会把该面从 dim 0 退化成无条目 NaN（shim naturalWidth 0 面）。
        let src = crate::img_selected_source_url(doc, img_id, snap.viewport.0 as f64, snap.viewport.1 as f64)
            .or_else(|| crate::effective_img_src(doc, img_id));
        if let Some(src) = src {
            let key = crate::paint::image_resource_key(&src, snap.document_url.as_deref());
            if let Some(&size) = snap.sizes.get(&key) {
                sizes.insert(img_id, size);
            }
            if let Some(&ratio) = snap.ratios.get(&key) {
                ratios.insert(img_id, ratio);
            }
            if let Some(&dims) = snap.no_ratio.get(&key) {
                no_ratio.insert(img_id, dims);
            }
            // s219：密度折算（spec density-corrected intrinsic dimensions
            // https://html.spec.whatwg.org/multipage/images.html#density-corrected-intrinsic-width-and-height
            // ——选中像素密度作用 layout 固有尺寸，布局盒/clientWidth 同源
            // ；与 shim naturalWidth 密度校正同语义面。比率不折（(w/d)/
            // (h/d) = w/h）；picture `source` 分支不在本面）。
            if (sizes.contains_key(&img_id) || no_ratio.contains_key(&img_id))
                && let Some(d) =
                    extract::img_selected_pixel_density(doc, img_id, snap.viewport.0 as f64, snap.viewport.1 as f64)
            {
                let ds = d as f32;
                if let Some(s) = sizes.get_mut(&img_id) {
                    *s = (s.0 / ds, s.1 / ds);
                }
                if let Some(nr) = no_ratio.get_mut(&img_id) {
                    nr.0 = nr.0.map(|v| v / ds);
                    nr.1 = nr.1.map(|v| v / ds);
                }
            }
        }
    }
    // R34xx：canvas 固有尺寸 = width/height 内容属性（HTML spec §4.8.11——
    // "rules for parsing non-negative integers" 前导数字；缺省 300/150）。
    // getComputedStyle(canvas).width === "100px" 断言
    //（2d.canvas.host.size.attributes.parse.*——'100.999' → 100、'0x100' → 0）。
    for canvas_id in doc.get_elements_by_tag_name("canvas") {
        let w = RenderPipeline::parse_nonnegative_int_attr(doc.get_attribute(canvas_id, "width")).unwrap_or(300.0);
        let h = RenderPipeline::parse_nonnegative_int_attr(doc.get_attribute(canvas_id, "height")).unwrap_or(150.0);
        sizes.insert(canvas_id, (w, h));
    }
    // media-playback M1b：video 固有尺寸 = 解码首帧尺寸（image_sizes 键 =
    // image_resource_key(src)）。仅当调用方注入了解码尺寸时生效——生产侧尚未
    // 接解码器时 map 为空，video 布局保持占位行为（零回归）。
    // https://html.spec.whatwg.org/multipage/media.html#video-media-elements
    //（videoWidth/videoHeight = 媒体资源的固有尺寸）。
    for video_id in doc.get_elements_by_tag_name("video") {
        if let Some(src) = doc.get_attribute(video_id, "src").filter(|s| !s.trim().is_empty()) {
            let key = crate::paint::image_resource_key(&src, snap.document_url.as_deref());
            if let Some(&size) = snap.sizes.get(&key) {
                sizes.insert(video_id, size);
            }
        }
    }
    // R4159：object/embed/applet 位图资源的固有尺寸桥接（HTML §4.8 embedded
    // content）。R3995 已把三元素的资源接入解码（harness extract_replaced_resource_srcs
    // / webview extract）与 paint（paint_img_element 发 ImagePrimitive），但本函数此前
    // 只遍历 img/canvas/video——解码出的固有尺寸从不落到 NodeId，tree.rs 的
    // apply_replaced_element_sizing（`img_intrinsic_sizes.get`）查不到 → 无 width/height
    // 属性的 `<object data=png>` 布局塌 0×0（margin-border-padding-003 的 div3 应
    // 48×16 内容盒实塌 0；replaced-intrinsic-005 同链）。仅当解码尺寸已在 image_sizes
    // 且为**真实固有尺寸**时注入：ratio-only SVG（无确定固有维，usvg pixmap
    // 是 default-size bogus）不注入——其替换元素固有语义归 R3995 余账
    //（replaced-element-020 保持归档态）。no-ratio SVG 一维 abs 时按真实维注入
    // no_ratio map（005 → 60×150）；双维全缺失（002 的隐式 100%×100%）不注入保持
    // 基线塌 0。无解码保持占位行为（零回归）。
    // https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-object-element
    for replaced_id in doc.get_elements_by_tag_names(&["object", "embed", "applet"]) {
        let attr = match doc.get(replaced_id) {
            Some(n) => match &n.kind {
                NodeKind::Element(e) => match e.local_name() {
                    "object" => "data",
                    _ => "src",
                },
                _ => continue,
            },
            None => continue,
        };
        if let Some(src) = doc.get_attribute(replaced_id, attr).filter(|s| !s.trim().is_empty()) {
            let key = crate::paint::image_resource_key(&src, snap.document_url.as_deref());
            // no-ratio SVG（一维 abs + 另一维缺失 + 无 viewBox，如 005 的 width=60px）：
            // 真实固有维走 no_ratio map（tree.rs no-ratio 分支对缺失维回退 default
            // object size 300/150——005 应 60×150）。双维全缺失（002 的隐式 100%×100%）
            // 不注入——default 300×150 会把红 rect 放大可见，保持基线塌 0 行为。
            if let Some(&dims) = snap.no_ratio.get(&key) {
                if dims.0.is_some() || dims.1.is_some() {
                    no_ratio.insert(replaced_id, dims);
                }
                continue;
            }
            // R4160：ratio-only SVG（viewBox 比、无确定固有维）桥 ratios map——
            // tree.rs R2440 的 `aspect-ratio: auto <ratio>` 固有比优先 +
            // ratio-only 分支消费（replaced-element-020：viewBox 1:1 + `auto 5/1`
            // + width:100px 应 100×100）。仅比无确定维，sizes/no_ratio 不注入
            //（防 default-size bogus pixmap 参与替换元素 sizing，R4159 教训）。
            if let Some(&ratio) = snap.ratios.get(&key) {
                ratios.insert(replaced_id, ratio);
                continue;
            }
            if let Some(&size) = snap.sizes.get(&key) {
                sizes.insert(replaced_id, size);
            }
        }
    }
    (sizes, ratios, no_ratio)
}

/// T71 返修（DF-1 根修）：[`RenderPipeline::rebind_handle_node`] 的结果分类——
/// 绑定成功与三类 lenient skip 原因。宿主据此做原因分类计数（T71 TV-1
/// 可观测性），跳过语义本身不变（宁漏勿错：冲突/缺失/歧义候选一律不锚定）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandleRebindOutcome {
    /// 唯一命中且注册表无他柄冲突，已写入 `persistent_handle_nodes`（含同柄自
    /// reclaim：节点本主回锚自己的节点）。
    Bound,
    /// selector 无命中（元素确被移除）或重建 doc 未就绪——lenient skip。
    TargetMissing,
    /// selector 在新 doc 命中多个节点（editing-compat 守卫）——lenient skip，
    /// 留空走 unknown-handle 既有语义，好于按猜测锚定。
    Ambiguous,
    /// 唯一命中节点已被其他 handle 持久锚定（注册表唯一所有权不变量）——
    /// lenient skip，死引用写保持不可见基线，双柄同锚禁止。
    ClaimedByOtherHandle,
}

impl RenderPipeline {
    /// uievents-compat M3 尾簇 4：handle→NodeId 重绑——全量 `render_html` 重建会清
    /// `persistent_handle_nodes`（R100），此后 handle 型 mutation（页内
    /// createElement 产物的后续写）报 unknown handle。结构性刷新方持 shim 侧
    /// handle→selector 正置表，重建后按 selector 在新 doc 重查 NodeId 回填。目标
    /// 缺失（元素确被移除）→ 静默跳过。
    ///
    /// editing-compat（2026-10-31，inline-host shift×normal 100F 根修）：注册时唯一
    /// 的裸 tag selector（append 批 apply 时 `br` 恰为全文唯一——span 刚被
    /// SetInnerHtml 清空）在后续变异后失唯一（Enter 向 span 补 br）。重建重绑按
    /// `query_selector` 首见命中回填 = **按猜测锚定**：`__n2` 被改锚到 span 的
    ///无辜 br，RemoveHandle 随之删错节点、真目标永生（探针 [rebind] 实录
    /// `sel=br -> 20v1 parent=DIV` → `parent=SPAN` 两跳实证）。selector 在**新
    /// doc** 非唯一命中时跳过重绑——留空走 unknown-handle 既有 lenient 语义，好于
    /// 静默锚错。
    ///
    /// T71 返修（DF-1 根修）：新增**注册表唯一所有权检查**——唯一命中节点已被
    /// 其他 handle 持久锚定时跳过（返回
    /// [`HandleRebindOutcome::ClaimedByOtherHandle`]）。`persistent_handle_nodes`
    /// 是节点所有权唯一权威，任何路径不得把同一节点交给两个 handle 同时持久
    /// 锚定；冲突候选 lenient skip（宁漏勿错），死引用写保持不可见基线。同柄自
    /// reclaim（节点本主回锚自己的节点）保留。返回值供宿主做 lenient skip 的
    /// 原因分类计数（T71 TV-1 可观测性），不改变任何跳过语义。
    pub fn rebind_handle_node(&mut self, handle: &str, selector: &str) -> HandleRebindOutcome {
        let Some(doc_rc) = &self.cached_doc else {
            return HandleRebindOutcome::TargetMissing;
        };
        let doc = doc_rc.borrow();
        let sel = selector.trim();
        let matches = doc.query_selector_all(doc.root(), sel);
        let id = match matches.as_slice() {
            [] => return HandleRebindOutcome::TargetMissing,
            [only] => *only,
            _ => return HandleRebindOutcome::Ambiguous,
        };
        if self
            .persistent_handle_nodes
            .iter()
            .any(|(h, owned)| *owned == id && h != handle)
        {
            return HandleRebindOutcome::ClaimedByOtherHandle;
        }
        self.persistent_handle_nodes.insert(handle.to_string(), id);
        HandleRebindOutcome::Bound
    }

    /// T71 返修（DF-2）：handle 所锚节点（含子树）内持久锚定的全部 handle——
    /// RemoveHandle 摘除命中整棵子树，后代在册柄同属本批合法移除（宿主换代
    /// 掉项 warn 的豁免集输入）。handle 无锚（未注册/已移除）→ 空表。
    pub fn handles_anchored_to_handle_subtree(&self, handle: &str) -> Vec<String> {
        let Some(doc_rc) = &self.cached_doc else {
            return Vec::new();
        };
        let doc = doc_rc.borrow();
        let Some(&root) = self.persistent_handle_nodes.get(handle) else {
            return Vec::new();
        };
        self.handles_anchored_within_subtree(&doc, root)
    }

    /// T71 返修（DF-2）：selector 首见命中节点（含子树）内持久锚定的全部
    /// handle——`Remove { selector }` 的被移除节点在 apply 后失寻，宿主须在
    /// apply 前调用预解析。游离/缺失 → 空表。
    pub fn handles_anchored_to_selector_subtree(&self, selector: &str) -> Vec<String> {
        let Some(doc_rc) = &self.cached_doc else {
            return Vec::new();
        };
        let doc = doc_rc.borrow();
        let Some(root) = doc.query_selector(doc.root(), selector.trim()) else {
            return Vec::new();
        };
        self.handles_anchored_within_subtree(&doc, root)
    }

    /// T71 返修（DF-2）：以 `root` 为根的子树内持久锚定的全部 handle（含根自身）。
    fn handles_anchored_within_subtree(&self, doc: &Document, root: NodeId) -> Vec<String> {
        let mut subtree = std::collections::HashSet::new();
        let mut queue = vec![root];
        while let Some(id) = queue.pop() {
            if !subtree.insert(id) {
                continue;
            }
            if let Some(node) = doc.get(id) {
                for child in &node.children {
                    queue.push(*child);
                }
            }
        }
        self.persistent_handle_nodes
            .iter()
            .filter(|(_, node)| subtree.contains(*node))
            .map(|(h, _)| h.clone())
            .collect()
    }

    /// T71（G1 Gap A 根修）：当前在册 handle 键集快照（`persistent_handle_nodes`）。
    /// 宿主在批量边界换代前后各取一次，差集 = 换代导致注册表掉项的实际掉项集
    ///（T69 §6.3「换代导致注册表掉项须可观测」的判定基础）。
    pub fn registered_handle_ids(&self) -> Vec<String> {
        self.persistent_handle_nodes.keys().cloned().collect()
    }

    /// 取缓存 live Document 的共享句柄（`Rc<RefCell<Document>>` 克隆）。
    ///
    /// P1b L1a（R3106）：原生 DOM 绑定（engine::dom_bindings）经此取**同一** live Document，
    /// 读/写直接反映渲染状态（闭合 R3097 read-only 快照限制）。无缓存（未渲染）→ `None`，
    /// 调用方回落 re-parse 快照。详见 `docs/specs/p1b-v8-native-bindings-rfc.md` §3.7。
    pub fn cached_doc_shared(&self) -> Option<Rc<RefCell<Document>>> {
        self.cached_doc.clone()
    }

    /// 从当前 live Document 查询 selector 对应的 opaque NodeId handle。
    pub fn page_node_handle_for_selector(&self, selector: &str) -> Option<u64> {
        let doc = self.cached_doc.as_ref()?.borrow();
        crate::js_dom_bridge::find_by_selector(&doc, selector).map(crate::hit_test::node_id_to_u64)
    }

    /// 从当前 live Document 查询 selector 匹配的全部 opaque NodeId handle（文档序）。
    pub fn page_node_handles_for_selector(&self, selector: &str) -> Vec<u64> {
        let Some(doc) = self.cached_doc.as_ref() else {
            return Vec::new();
        };
        let doc = doc.borrow();
        doc.query_selector_all(doc.root(), selector)
            .into_iter()
            .map(crate::hit_test::node_id_to_u64)
            .collect()
    }

    /// 将当前 live Document 的 opaque node handle 解析为唯一选择器。
    pub fn selector_for_page_node_handle(&self, handle: u64) -> Option<String> {
        let doc = self.cached_doc.as_ref()?.borrow();
        let node = crate::hit_test::node_id_from_u64(handle);
        doc.get(node)?;
        crate::js_dom_bridge::unique_selector_for_node(&doc, node)
            .or_else(|| crate::js_dom_bridge::shadow_content_entry_selector(&doc, node))
    }

    /// 返回文本表单控件的 live value 覆盖表，键为当前文档中的唯一选择器。
    ///
    /// dirty value 不写回 HTML 内容属性；表单提交需消费该快照，而 reset 后的默认值
    /// 也会通过 [`crate::js_dom_bridge::DomMutation::SetFormValue`] 更新此表。
    /// https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#concept-fe-value
    pub fn form_control_value_overrides(&self) -> HashMap<String, String> {
        let Some(doc) = self.cached_doc.as_ref() else {
            return HashMap::new();
        };
        let doc = doc.borrow();
        self.form_control_values
            .iter()
            .filter_map(|(node, value)| {
                crate::js_dom_bridge::unique_selector_for_node(&doc, *node).map(|selector| (selector, value.clone()))
            })
            .collect()
    }

    /// 渲染 HTML 文档（全流程）。
    ///
    /// 执行完整的 HTML→CSS→Style→Layout→Paint 管线。
    ///
    /// # 参数
    ///
    /// - `html` — HTML 字符串
    /// - `css` — CSS 字符串
    pub fn render_html(&mut self, html: &str, css: &str) -> RenderResult {
        // css-variables-1 §3（https://drafts.csswg.org/css-variables-1/#using）：var() 在
        // computed-value 时间按元素级联的自定义属性解析（style-system
        // `resolve_var_in_cascaded` + R2873 pending 简写展开）。bing-t5 期引入的文本级
        // var() 预替换（含 R5106 冲突门 / R5386 @property 跳过）整体移除：文本级
        // last-wins 代入对同页多声明的自定义属性（主题变体/媒体查询分支）是错值，且使
        // 本路径与 `repaint_cached_viewport`（raw css）和预算会话各持一种替换形态——
        // 同 DOM 渲染出不同几何。全渲染路径统一 raw css + 原生级联解析，同源收敛。
        let total_start = Instant::now();

        // 1. 解析 HTML → DOM
        let parse_start = Instant::now();
        // 刀k522：渲染管线 doc＝活树序列化的 re-parse 视图——selectedcontent 回退面
        // 关闭（判据见 [`zero_dom::parse_html_query_view`]；本 doc 经
        // `cached_doc_shared` 发布为 LIVE_QUERY_DOC，回退面重施会把 AAA/瞬态序列化
        // 形态下已结账的 sc 清空，live-first 查询与活树相悖）。
        let mut doc = zero_dom::parse_html_query_view(html);
        // 刀k448：XML 文档形态旗标下推（语言解析 `element_language` 分流消费——
        // XML 形态 `xml:lang` 全 ns 生效；HTML 形态 per-node ns 规则）。默认关零变化。
        if self.xml_form {
            doc.set_xml_form(true);
        }
        // R5382 补 R3169 同款页面 URL 注入（render_html_in_rect / budget 恢复路径
        // 均已有，本入口此前漏注入——文档 URL 感知特性如 :visited 同文档臂、
        // document.URL native 读在本管线恒 None）。优先 selector_document_url
        //（harness 语境与子资源解析 URL 分离，见字段注），未设置回落 document_url。
        // 双 None 透传无行为面。
        doc.set_url(self.selector_document_url.clone().or(self.document_url.clone()));
        self.inject_focus_state(&mut doc);
        self.inject_modal_state(&mut doc);
        self.inject_popover_state(&mut doc);
        let parse_ms = parse_start.elapsed().as_secs_f64() * 1000.0;

        // 2. 解析 CSS → Stylesheets（外部 CSS + HTML 内 `<style>`）
        let stylesheets = collect_stylesheets(&doc, css, (self.viewport_width as f64, self.viewport_height as f64));
        // R2010/R2011/R2013：从 `@page { size; margin }` 解析 Print 页几何注入 layout_engine（分页 + 页边界分隔线共用）。
        let (page_w, page_h, m_top, m_right, m_bottom, m_left) =
            extract_print_page_geometry(&stylesheets, self.print_page_setup.as_ref());
        self.layout_engine.set_print_page_height(page_h);
        self.layout_engine.set_print_page_width(page_w);
        self.layout_engine.set_print_page_margins(m_top, m_bottom);
        self.layout_engine.set_print_horizontal_margins(m_left, m_right);

        // 3. 计算样式
        let style_start = Instant::now();
        self.style_system
            .set_viewport(self.viewport_width as f64, self.viewport_height as f64);
        let mut styles = compute_styles_for_doc(&mut self.style_system, &doc, &stylesheets);
        // 3.2 R3882：静态动画首帧（CSS Animations §4 未知时间轴下的渲染近似）——
        // `render_html` 是无时间轴的静态渲染路径（reftest 截图、首帧绘制），对声明了
        // animation-name 的元素按 t=0 求值一次插值（fill-mode/backwards 与负 delay
        // seek 生效），使 `animation: green 4s both` 这类动画的起始帧可见。
        // 状态纪律：在 clone 的 AnimationClock 上求值后**丢弃**——主时钟的活跃动画
        // 状态不受污染，`tick_animation_clock`（webview 泵，真实时间轴）仍是唯一状态
        // 权威；keyframes 注册是纯注册（无动画状态），先在主时钟注册再 clone。
        // driving: at-supports-content-003 / at-media-content-003、css-backgrounds/animations 族。
        // M2-S1b：可合成动画导出集（flag 开启且页面有动画声明时为 Some；声明出协议、
        // 作用域随 paint 收集）。
        let mut export_set: Option<ExportedAnimationSet> = None;
        if styles
            .values()
            .any(|s| s.animation_name.iter().any(|n| !n.is_empty() && n != "none"))
        {
            self.animation_clock
                .register_from_stylesheets(&stylesheets, &self.media_context());
            // M2-S1b：flag 开启时在 t=0 叠加前导出（underlying 快照 = 此处 styles；
            // 已导出属性的叠加由 apply_animation_overrides 跳写，compositor 在干净
            // 基线上采样）。
            if self.compositor_animations {
                export_set = Some(crate::animation::compositor_export::export_composable_animations(
                    &self.animation_clock,
                    &doc,
                    &styles,
                ));
            }
            let mut static_clock = self.animation_clock.clone();
            for (nid, kind, _name, _elapsed) in
                apply_animation_overrides(&mut static_clock, &mut styles, 0.0, export_set.as_ref(), Some(&doc))
            {
                // 事件丢弃（t=0 求值是渲染近似，非真实时间轴事件）；
                // 只保留插值对 styles 的叠加。
                let _ = (nid, kind);
            }
        }
        let style_ms = style_start.elapsed().as_secs_f64() * 1000.0;

        // 3.5 把 ::before/::after 伪元素的 content 文本注入为合成文本子节点（doc 每帧
        // 重建，合成节点无累积、JS 不可见）。build_subtree 随后按普通文本子节点测量/绘制。
        inject_pseudo_text_nodes(&mut doc, &mut styles, &stylesheets);
        initial_letter::inject_initial_letter_boxes(
            &mut doc,
            &mut styles,
            self.font_loader.as_deref(),
            &self.font_resolver,
        );

        // 3.6 R2439：`content:url()` 普通元素 element-becomes-replaced——元素盒自身按
        // image 固有尺寸 sizing（width/height Auto 时设为图尺寸），build_subtree 已抑制其
        // 子节点，paint_img_element 渲染图片。绕 R109 IFC（见 R2438 child-injection 证伪）。
        self.apply_content_url_replaced_sizing(&doc, &mut styles);
        self.apply_source_dimension_defaults(&doc, &mut styles);
        zero_style_system::zoom::apply_effective_zoom_to_styles(&mut styles);

        // 4. 计算布局
        let layout_start = Instant::now();
        let (img_sizes, img_ratios, img_no_ratio) = self.build_img_intrinsic_all(&doc);
        let layout_result =
            self.layout_engine
                .compute_with_img_intrinsic(&doc, &styles, img_sizes, img_ratios, img_no_ratio);
        let layout_ms = layout_start.elapsed().as_secs_f64() * 1000.0;

        // 5. 生成绘制命令
        let paint_start = Instant::now();
        let mut painter = Painter::new();
        painter.skip_indicators = self.skip_indicators;
        painter.image_sizes.clone_from(&self.image_sizes);
        painter.image_solid_colors.clone_from(&self.image_solid_colors);
        painter.image_natural_sizes.clone_from(&self.image_natural_sizes);
        painter.image_no_ratio_keys = self.image_no_ratio.clone();
        painter.image_ratio_keys = self.image_ratios.clone();
        painter.set_form_control_values(self.form_control_values.clone());
        painter.set_form_control_compositions(self.form_control_compositions.clone());
        painter.set_focused_node(
            self.focused_selector
                .as_deref()
                .and_then(|selector| doc.query_selector(doc.root(), selector)),
        );
        painter.set_focused_from_keyboard(self.focused_from_keyboard);
        // R5384：Selection 插入点注入（css-ui-4 caret 定位，reftest 回流面）。
        self.inject_ce_caret_target(&doc, &mut painter);
        painter.set_font_resolver(self.font_resolver.clone());
        painter.set_scroll_offsets(self.scroll_offsets.clone());
        // R5052：文本选区随渲染参数回流（照 R4353 滚动偏移模式）。
        painter.set_text_selections(self.text_selections.clone());
        painter.set_document_url(self.document_url.as_deref());
        painter.set_canvas_registry(self.canvas_registry.clone());
        painter.register_counter_styles(&flatten_conditional_rules(&stylesheets, &self.media_context()));
        painter.viewport_w = self.viewport_width;
        painter.viewport_h = self.viewport_height;
        painter.paint_skip_nodes = layout_result.paint_skip_node_ids.clone();
        painter.grid_gap_geometry = layout_result.grid_gap_geometry.clone();
        painter.viv_leaf_ifc_unconstrained = layout_result.viv_leaf_ifc_unconstrained_node_ids.clone();
        // R4276：渲染侧 loader 可用性门控 painter 的 isolate 收集（未设置 = 旁路）。
        painter.set_font_loader_ready(self.font_loader.is_some());
        // M2-S1b：导出通道表注入 painter（空表 = flag 关，paint 行为不变）。
        if let Some(set) = &export_set {
            painter.set_compositor_animation_channels(set.channels.clone());
        }
        painter.paint(&layout_result.root, &styles, Some(&doc));
        let mut canvas_images = painter.canvas_images.clone();
        // R4276：filter url() 非常量链 isolate 应用（离屏栅格化 + resvg 链 + 回注
        // canvas_images 占位 key）。
        self.apply_filter_isolates(&mut painter, &doc, &mut canvas_images);
        // M2-S1b：取走 paint 期收集的动画作用域（url() filter isolate 不在导出域——
        // 导出门要求 filter 干净，作用域区间不受 isolate 追加图元影响）。
        let mut animation_scopes = painter.take_animation_scopes();
        let mut primitives = painter.into_primitives();
        if std::env::var("ZW_URL_CHAIN_DEBUG").as_deref() == Ok("1") {
            for img in &primitives.images {
                if img.image_key.0 >= crate::paint::svg_filter_chain::FILTER_KEY_BASE {
                    eprintln!(
                        "[url-chain] placeholder key={} rect=({},{},{},{})",
                        img.image_key.0,
                        img.rect.origin.x,
                        img.rect.origin.y,
                        img.rect.size.width,
                        img.rect.size.height
                    );
                }
            }
        }
        // 视口剔除 — 移除视口外的图元（高度取文档布局范围，供浏览器滚动消费）
        let viewport = paint_cull_viewport(self.viewport_width, self.viewport_height, &layout_result.root);
        // S7b：cull_invisible 原位剔除（primitives 变量即结果，不再返回新对象）。
        // M2-S1b：flag 开启时同点修复动画作用域的 draw 区间/transform 槽位
        //（cull 重建 draw_order/transforms 后 paint 期原索引失效）。
        let stats =
            primitives.cull_invisible_with_scopes(viewport, export_set.is_some().then_some(&mut animation_scopes));
        let dirty_rects = vec![(0.0, 0.0, viewport.size.width, viewport.size.height)];
        // 对填充图元进行批处理优化（S7：draw_order 路径跳过——纯 clone no-op）
        let mut primitives = if primitives.draw_order.is_empty() {
            primitives.batch_fills()
        } else {
            primitives
        };
        // R2001 P1.5：Print 分页页边界分隔线（render-path 从 layout extent 重算）。
        inject_print_page_dividers(
            &mut primitives,
            self.style_system.media_type(),
            self.viewport_width,
            &layout_result.root,
            page_h,
        );
        let paint_ms = paint_start.elapsed().as_secs_f64() * 1000.0;

        let total_ms = total_start.elapsed().as_secs_f64() * 1000.0;

        self.form_control_values.clear();
        self.form_control_compositions.clear();
        self.cached_doc = Some(Rc::new(RefCell::new(doc)));
        self.invalidate_hit_test_cache();
        // R100：doc 全量重建（slotmap 换代）——旧 handle→NodeId 全部失效。
        self.persistent_handle_nodes.clear();
        // M2-S1b：缓存本次导出（声明 + 已修复作用域）供增量臂携带；flag 关恒 None。
        self.compositor_export_cache = if self.compositor_animations {
            export_set
                .as_ref()
                .map(|set| (set.declarations.clone(), animation_scopes.clone()))
        } else {
            None
        };
        self.cached_styles = styles;
        self.invalidate_hit_test_cache();
        // R342：缓存 stylesheets——runner 的动画时钟泵（tick_animation_clock）依赖
        // 此缓存对 cached_doc 重算样式（与 render_with_dom_mutations_persistent 对齐）。
        self.cached_stylesheets = stylesheets;
        // DOM 已替换：CSS 解析缓存失效（新文档的 <style>/meta 内容可能不同）。
        self.cached_css_text = None;

        // 缓存布局结果
        let layout = LayoutResult {
            root: layout_result.root.clone(),
            viewport_width: layout_result.viewport_width,
            viewport_height: layout_result.viewport_height,
            paint_skip_node_ids: layout_result.paint_skip_node_ids.clone(),
            viv_leaf_ifc_unconstrained_node_ids: layout_result.viv_leaf_ifc_unconstrained_node_ids.clone(),
            grid_resolved_tracks: layout_result.grid_resolved_tracks.clone(),
            grid_gap_geometry: layout_result.grid_gap_geometry.clone(),
        };
        self.cached_layout = Some(layout_result);
        self.invalidate_hit_test_cache();

        make_render_result(
            primitives,
            dirty_rects,
            layout,
            PipelineTimings {
                parse_ms,
                style_ms,
                layout_ms,
                paint_ms,
                commit_ms: 0.0,
                total_ms,
                parse_count: 1,
                style_count: 1,
                layout_count: 1,
                paint_count: 1,
            },
            stats,
            canvas_images,
            // M2-S1b：声明集与作用域随帧出引擎（flag 关恒空）。
            export_set.map(|set| set.declarations).unwrap_or_default(),
            animation_scopes,
        )
    }

    /// 仅重新计算样式和布局（增量更新）。
    ///
    /// 在 DOM 或样式表变化后调用，重新计算样式和布局，
    /// 然后重新生成绘制命令。
    pub fn recompute_styles(
        &mut self,
        doc: &Document,
        stylesheets: &[Stylesheet],
    ) -> (RenderPrimitives, HashMap<NodeId, ComputedStyle>, LayoutResult) {
        // 计算样式
        self.style_system
            .set_viewport(self.viewport_width as f64, self.viewport_height as f64);
        let mut styles = compute_styles_for_doc(&mut self.style_system, doc, stylesheets);
        self.apply_source_dimension_defaults(doc, &mut styles);
        zero_style_system::zoom::apply_effective_zoom_to_styles(&mut styles);

        // 计算布局
        let (img_sizes, img_ratios, img_no_ratio) = self.build_img_intrinsic_all(doc);
        let layout_result =
            self.layout_engine
                .compute_with_img_intrinsic(doc, &styles, img_sizes, img_ratios, img_no_ratio);

        // 生成绘制命令
        let mut painter = Painter::new();
        painter.skip_indicators = self.skip_indicators;
        painter.set_font_resolver(self.font_resolver.clone());
        painter.set_scroll_offsets(self.scroll_offsets.clone());
        // R5052：文本选区随渲染参数回流（照 R4353 滚动偏移模式）。
        painter.set_text_selections(self.text_selections.clone());
        painter.set_document_url(self.document_url.as_deref());
        painter.viewport_w = self.viewport_width;
        painter.viewport_h = self.viewport_height;
        painter.paint_skip_nodes = layout_result.paint_skip_node_ids.clone();
        painter.grid_gap_geometry = layout_result.grid_gap_geometry.clone();
        painter.viv_leaf_ifc_unconstrained = layout_result.viv_leaf_ifc_unconstrained_node_ids.clone();
        painter.paint(&layout_result.root, &styles, Some(doc));
        let primitives = painter.into_primitives();

        let layout = LayoutResult {
            root: layout_result.root.clone(),
            viewport_width: layout_result.viewport_width,
            viewport_height: layout_result.viewport_height,
            paint_skip_node_ids: layout_result.paint_skip_node_ids.clone(),
            viv_leaf_ifc_unconstrained_node_ids: layout_result.viv_leaf_ifc_unconstrained_node_ids.clone(),
            grid_resolved_tracks: layout_result.grid_resolved_tracks.clone(),
            grid_gap_geometry: layout_result.grid_gap_geometry.clone(),
        };
        self.cached_layout = Some(layout_result);
        self.invalidate_hit_test_cache();

        (primitives, styles, layout)
    }

    /// 增量渲染 — 标记脏区域后重新渲染。
    ///
    /// 标记指定节点为脏区域，然后仅重绘受影响的区域。
    /// 如果脏区域覆盖率超过阈值（50%视口面积），退化为全量重绘。
    pub fn incremental_render(
        &mut self,
        html: &str,
        css: &str,
        dirty_node_layout: &zero_layout_engine::LayoutBox,
    ) -> RenderResult {
        // 标记脏区域
        self.dirty_tracker.mark_node_dirty(dirty_node_layout, 0.0, 0.0);

        // 合并重叠脏区域以优化重绘
        self.dirty_tracker.merge_overlapping();

        // 计算脏区域占视口面积的比例
        let viewport_area = self.viewport_width * self.viewport_height;
        let dirty_area = self.dirty_tracker.dirty_area();

        // 如果脏区域面积超过视口的 50%，退化为全量重绘
        let is_large = if viewport_area > 0.0 {
            dirty_area > viewport_area * 0.5
        } else {
            true
        };

        if is_large {
            self.dirty_tracker.mark_full_redraw();
        }

        // 执行渲染（全量管线，但后续可优化为只重绘脏区域内的节点）
        let result = self.render_html(html, css);
        self.dirty_tracker.clear();
        result
    }

    /// 增量渲染（仅重绘脏区域内的节点）。
    ///
    /// 与 `incremental_render` 不同，此方法使用已有的 DOM 和样式，
    /// 仅重绘脏区域内的节点，生成更少的图元。
    pub fn incremental_paint(
        &mut self,
        doc: &Document,
        stylesheets: &[Stylesheet],
        dirty_rect: Rect,
    ) -> Option<(
        RenderPrimitives,
        Vec<(u64, u32, u32, Vec<u8>)>,
        Vec<PaintAnimationScope>,
    )> {
        self.incremental_paint_inner(doc, stylesheets, dirty_rect, false)
    }

    /// `paint_full_document`：缓存视口重绘要发布完整文档图元，不能只画当前视口。
    /// 浏览器滚动和 compositor 都按文档坐标消费这份快照。
    /// https://drafts.csswg.org/cssom-view/#scrolling
    fn incremental_paint_inner(
        &mut self,
        doc: &Document,
        stylesheets: &[Stylesheet],
        dirty_rect: Rect,
        paint_full_document: bool,
    ) -> Option<(
        RenderPrimitives,
        Vec<(u64, u32, u32, Vec<u8>)>,
        Vec<PaintAnimationScope>,
    )> {
        // 计算样式（全量——本路径无变更节点上下文；存 cached_styles 供 mutation
        // 增量路径作 base）
        self.style_system
            .set_viewport(self.viewport_width as f64, self.viewport_height as f64);
        let mut styles = compute_styles_for_doc(&mut self.style_system, doc, stylesheets);
        // B-1/K4b：重级联覆盖 styles 整表后回 graft 伪元素替身样式（caret 参与布局、
        // tooltip 替身恢复 display:none——见 regraft_pseudo_standin_styles）；先于布局，
        // 替身盒以正确样式参与本次 relayout。（增量路径与全量同源：经
        // compute_styles_for_doc 保 shadow scope 处理，R5478-R5481 重构形态。）
        regraft_pseudo_standin_styles(doc, &mut styles);
        self.cached_styles = styles.clone();
        self.invalidate_hit_test_cache();
        self.apply_source_dimension_defaults(doc, &mut styles);
        zero_style_system::zoom::apply_effective_zoom_to_styles(&mut styles);

        // 计算布局
        let (img_sizes, img_ratios, img_no_ratio) = self.build_img_intrinsic_all(doc);
        let layout_result =
            self.layout_engine
                .compute_with_img_intrinsic(doc, &styles, img_sizes, img_ratios, img_no_ratio);
        self.cached_layout = Some(LayoutResult {
            root: layout_result.root.clone(),
            viewport_width: layout_result.viewport_width,
            viewport_height: layout_result.viewport_height,
            paint_skip_node_ids: layout_result.paint_skip_node_ids.clone(),
            viv_leaf_ifc_unconstrained_node_ids: layout_result.viv_leaf_ifc_unconstrained_node_ids.clone(),
            grid_resolved_tracks: layout_result.grid_resolved_tracks.clone(),
            grid_gap_geometry: layout_result.grid_gap_geometry.clone(),
        });
        self.invalidate_hit_test_cache();

        // 默认只绘制脏区域内的节点；缓存视口重绘走完整文档绘制。
        let mut painter = Painter::new();
        painter.skip_indicators = self.skip_indicators;
        painter.image_sizes.clone_from(&self.image_sizes);
        painter.image_solid_colors.clone_from(&self.image_solid_colors);
        painter.image_natural_sizes.clone_from(&self.image_natural_sizes);
        painter.image_no_ratio_keys = self.image_no_ratio.clone();
        painter.image_ratio_keys = self.image_ratios.clone();
        painter.set_form_control_values(self.form_control_values.clone());
        painter.set_form_control_compositions(self.form_control_compositions.clone());
        painter.set_focused_node(
            self.focused_selector
                .as_deref()
                .and_then(|selector| doc.query_selector(doc.root(), selector)),
        );
        painter.set_focused_from_keyboard(self.focused_from_keyboard);
        // R5384：Selection 插入点注入（css-ui-4 caret 定位，reftest 回流面）。
        self.inject_ce_caret_target(doc, &mut painter);
        painter.set_font_resolver(self.font_resolver.clone());
        painter.set_scroll_offsets(self.scroll_offsets.clone());
        // R5052：文本选区随渲染参数回流（照 R4353 滚动偏移模式）。
        painter.set_text_selections(self.text_selections.clone());
        painter.set_document_url(self.document_url.as_deref());
        painter.viewport_w = self.viewport_width;
        painter.viewport_h = self.viewport_height;
        painter.paint_skip_nodes = layout_result.paint_skip_node_ids.clone();
        painter.grid_gap_geometry = layout_result.grid_gap_geometry.clone();
        painter.viv_leaf_ifc_unconstrained = layout_result.viv_leaf_ifc_unconstrained_node_ids.clone();
        // M2-S1b：增量臂复用最近全量帧的导出通道表（不重跑分类），painter 照常
        // 发射作用域——本帧 draw_order 全新，缓存作用域区间不可跨帧复用。
        if self.compositor_animations
            && let Some((declarations, _)) = &self.compositor_export_cache
        {
            painter.set_compositor_animation_channels(ExportedAnimationSet::channels_from_declarations(declarations));
        }
        if paint_full_document {
            // 与 render_html 相同：剔除矩形高度扩到完整文档，滚动后仍能画到视口外内容。
            let viewport = paint_cull_viewport(self.viewport_width, self.viewport_height, &layout_result.root);
            painter.paint(&layout_result.root, &styles, Some(doc));
            let canvas_images = painter.canvas_images.clone();
            let mut animation_scopes = painter.take_animation_scopes();
            let mut primitives = painter.into_primitives();
            let _ = primitives
                .cull_invisible_with_scopes(viewport, self.compositor_animations.then_some(&mut animation_scopes));
            Some((primitives, canvas_images, animation_scopes))
        } else {
            painter.paint_in_rect(&layout_result.root, &styles, &dirty_rect, Some(doc));
            let canvas_images = painter.canvas_images.clone();
            let animation_scopes = painter.take_animation_scopes();
            Some((painter.into_primitives(), canvas_images, animation_scopes))
        }
    }

    /// 在已有 DOM 缓存上重绘（resize、iframe 落定、运行时图片补表等）。
    ///
    /// 发布完整文档图元，不只当前视口。浏览器滚动与 compositor 按文档坐标平移
    /// 这份快照；只画视口会在滚动中变成空白，停下后再一次全量绘制才恢复。
    /// https://drafts.csswg.org/cssom-view/#scrolling
    pub fn repaint_cached_viewport(&mut self, css: &str) -> Option<RenderResult> {
        let total_start = Instant::now();
        let doc_rc = self.cached_doc.take()?;
        self.invalidate_hit_test_cache();
        let dirty = zero_render_foundation::geometry::Rect::new(0.0, 0.0, self.viewport_width, self.viewport_height);
        // CSS 解析缓存：外部 css 文本相同（cached_doc 未变——render_html 族替换时已置
        // None 失效）直接复用解析结果，免每帧重新 tokenize+parse 全部 CSS。take 出 Rc 后放回
        //（incremental_paint 是 &mut self，无法与字段借用共存——take Rc 释放字段，borrow RefCell 不借字段）。
        let stylesheets = if self.cached_css_text.as_deref() == Some(css) {
            std::mem::take(&mut self.cached_stylesheets)
        } else {
            self.cached_css_text = Some(css.to_string());
            let doc = doc_rc.borrow();
            collect_stylesheets(&doc, css, (self.viewport_width as f64, self.viewport_height as f64))
        };
        // R2010/R2011/R2013 + T61：Print 页几何在增量路径同样重注入——worker 打印预览
        // 设置变更走 `render_incremental`，不经 render_html 的注入点；缺此则布局停留在
        // 旧页几何（与 render_html 全量路径同源，单一真相 `extract_print_page_geometry`）。
        let (page_w, page_h, m_top, m_right, m_bottom, m_left) =
            extract_print_page_geometry(&stylesheets, self.print_page_setup.as_ref());
        self.layout_engine.set_print_page_height(page_h);
        self.layout_engine.set_print_page_width(page_w);
        self.layout_engine.set_print_page_margins(m_top, m_bottom);
        self.layout_engine.set_print_horizontal_margins(m_left, m_right);
        let (primitives, canvas_images, animation_scopes) = {
            let doc = doc_rc.borrow();
            self.incremental_paint_inner(&doc, &stylesheets, dirty, true)?
        };
        self.cached_stylesheets = stylesheets;
        self.cached_doc = Some(doc_rc);
        self.invalidate_hit_test_cache();
        let layout_ref = self.cached_layout.as_ref()?;
        let layout = LayoutResult {
            root: layout_ref.root.clone(),
            viewport_width: layout_ref.viewport_width,
            viewport_height: layout_ref.viewport_height,
            paint_skip_node_ids: layout_ref.paint_skip_node_ids.clone(),
            viv_leaf_ifc_unconstrained_node_ids: layout_ref.viv_leaf_ifc_unconstrained_node_ids.clone(),
            grid_resolved_tracks: layout_ref.grid_resolved_tracks.clone(),
            grid_gap_geometry: layout_ref.grid_gap_geometry.clone(),
        };
        let dirty_rects = vec![(0.0, 0.0, self.viewport_width, self.viewport_height)];
        // M2-S1b：声明携带最近全量帧导出（本路径不重导出；None → 空）；作用域为
        // 本帧 paint 期新发射（draw 区间锚本帧 draw_order，不可跨帧复用）。
        let export_decls = self
            .compositor_export_cache
            .as_ref()
            .map(|(d, _)| d.clone())
            .unwrap_or_default();
        Some(make_render_result(
            primitives,
            dirty_rects,
            layout,
            PipelineTimings {
                total_ms: total_start.elapsed().as_secs_f64() * 1000.0,
                style_count: 1,
                layout_count: 1,
                paint_count: 1,
                ..Default::default()
            },
            RenderStats::default(),
            canvas_images,
            export_decls,
            animation_scopes,
        ))
    }

    /// 脚本批量渲染开关（见字段 [`RenderPipeline::defer_render`] 文档）。
    pub fn set_defer_render(&mut self, defer: bool) {
        self.defer_render = defer;
    }

    /// DOM 变更增量渲染（M3-S9 第一刀：消除 HTML 往返）。
    ///
    /// 把 JS 侧记录的 [`DomMutation`] 直接应用到缓存的活 DOM（`cached_doc`），
    /// 再走 `repaint_cached_viewport`（不重新 parse HTML——旧路径 `apply_mutations_to_html`
    /// 序列化回 HTML 后 `parse_html` 全量重建，大页面 parse 占整页渲染 ~30%）。
    ///
    /// # 返回
    ///
    /// `(可选 RenderResult, 可选新 HTML 快照, handle selector 表)`——纯表单当前值变更
    /// 不修改内容属性，因而不生成整页 HTML 快照；其余 DOM 变更返回快照供调用方同步
    /// `cached_html`。批量渲染 defer 置位时（[`RenderPipeline::defer_render`]）DOM 变更
    /// 照常应用但不渲染，`RenderResult` 为 `None`，由
    /// [`Self::render_after_deferred_batch`] 在批量边界统一渲染。
    pub fn render_with_dom_mutations(
        &mut self,
        mutations: &[crate::js_dom_bridge::DomMutation],
        css: &str,
    ) -> Result<(Option<RenderResult>, Option<String>, HashMap<String, String>), String> {
        self.render_with_dom_mutations_persistent(mutations, css, None)
    }

    /// js-dom M3 R100：[`render_with_dom_mutations`] 的持久 handle 表版。
    ///
    /// `persistent`（handle→selector）传给 `apply_dom_mutations_with_persistent`——
    /// 跨 execute 引用的 handle（后续脚本对旧 `__n{n}` 的写）翻译成 selector 应用，
    /// 不再 `unknown handle` 硬错。生产方：webview `selector_handle_map` 的正置视图。
    pub fn render_with_dom_mutations_persistent(
        &mut self,
        mutations: &[crate::js_dom_bridge::DomMutation],
        css: &str,
        persistent: Option<&HashMap<String, String>>,
    ) -> Result<(Option<RenderResult>, Option<String>, HashMap<String, String>), String> {
        let doc_rc = self.cached_doc.take().ok_or("no cached document")?;
        self.invalidate_hit_test_cache();
        let all_form_value_only = !mutations.is_empty()
            && mutations
                .iter()
                .all(|mutation| Self::is_form_value_only_mutation(&doc_rc.borrow(), mutation));
        // 刀k233：BindHandleToSel-only 批＝纯记账（apply 只入 handles 表＋收养表刷新，
        // doc 零改动）——跳过整页序列化快照与渲染增量分支。快照→cached_html→批末
        // render_html 全量重解析的往返对 `<pre>` 前导 \n 固有有损（解析规则丢弃
        // <pre> 首个 \n，序列化器逐字输出不会补回：`<pre>\n\nx</pre>` → live "\nx"
        // → serialize "\nx" → reparse "x"；initial-linefeed-pre 五案实证）。收养注册
        // 使每查询页都排 BindHandleToSel 批＝该往返在静态页首次激活。混合批（含真实
        // 变异）保持既有路径。
        let all_bookkeeping_only = !mutations.is_empty()
            && mutations
                .iter()
                .all(|mutation| matches!(mutation, crate::js_dom_bridge::DomMutation::BindHandleToSel { .. }));
        // 当前值先进入页面级 retained 状态；纯当前值编辑不改变 DOM 内容属性，也不序列化整页。
        {
            let doc = doc_rc.borrow();
            for mutation in mutations {
                match mutation {
                    crate::js_dom_bridge::DomMutation::SetFormValue { selector, value } => {
                        if let Some(node_id) = doc.query_selector(doc.root(), selector.trim()) {
                            self.form_control_values.insert(node_id, value.clone());
                            self.form_control_compositions.remove(&node_id);
                        } else {
                            // R3254-L12：selector 失配（页面 JS 重排 DOM 后）——输入无法落到
                            // 活 DOM，静默丢弃会表现为「打字无效果」。记 warn 而非静默。
                            tracing::warn!("SetFormValue: selector 失配，输入丢弃: {selector}");
                        }
                    }
                    crate::js_dom_bridge::DomMutation::SetFormComposition {
                        selector,
                        text,
                        selection_start,
                        selection_end,
                    } => {
                        if let Some(node_id) = doc.query_selector(doc.root(), selector.trim()) {
                            if text.is_empty() {
                                self.form_control_compositions.remove(&node_id);
                            } else {
                                self.form_control_compositions
                                    .insert(node_id, (text.clone(), *selection_start, *selection_end));
                            }
                        } else {
                            tracing::warn!("SetFormComposition: selector 失配: {selector}");
                        }
                    }
                    _ => {}
                }
            }
        }
        let (mut handle_selectors, html_snapshot) = {
            let mut doc = doc_rc.borrow_mut();
            let hs = match crate::js_dom_bridge::apply_dom_mutations_full(
                &mut doc,
                mutations,
                persistent,
                Some(&mut self.persistent_handle_nodes),
                Some(&mut self.detached_sel_nodes),
                Some(&mut self.sel_renames),
            ) {
                Ok(hs) => hs,
                Err(e) => {
                    // js-dom M3 R100：apply 失败（如跨 execute 引用已失效的 ephemeral handle）
                    // 时先把 doc_rc 放回 cached_doc 再返回错误——旧 `?` 早退把 take 出的 Rc
                    // 直接 drop，cached_doc 永久 None，后续所有 render_with_dom_mutations 报
                    // "no cached document"（一次坏 mutation 拖死整个页面的后续脚本执行）。
                    drop(doc);
                    self.cached_doc = Some(doc_rc);
                    self.invalidate_hit_test_cache();
                    return Err(e);
                }
            };
            let snapshot = (!all_form_value_only && !all_bookkeeping_only).then(|| doc.outer_html(doc.root()));
            (hs, snapshot)
        };
        let retained_form_values = (!all_form_value_only).then(|| {
            let doc = doc_rc.borrow();
            self.form_control_values
                .iter()
                .filter_map(|(node, value)| {
                    crate::js_dom_bridge::unique_selector_for_node(&doc, *node)
                        .map(|selector| (selector, value.clone()))
                })
                .collect::<HashMap<_, _>>()
        });
        if html_snapshot.is_some() {
            // DOM 已变（<style>/meta 内容可能变）：CSS 解析缓存失效。
            self.cached_css_text = None;
        }
        // 增量分层（mutation 全部同类时走轻量路径，否则全量兜底）：
        // 1. SetStyle/RemoveStyle 布局无关属性（paint-only 白名单）→ 布局不变，
        //    复用 cached_layout 只重 style + paint（省 100% 布局）
        // 2. 其他（含 SetText/结构变更）→ 全量布局（taffy style 单节点更新为后续专项）
        //
        // SetText 曾走 compute_incremental 增量布局（M3-S9 ea2bd91a1，"与全量一致"
        // 的验证只覆盖双块无定位页）。slice14 实证该臂产出错误几何：compute_incremental
        // 复用 taffy 缓存、不跑全量 compute 的后处理族——compute_final_inline_layouts
        //（inline 锚 reported rect 丢失 → gBCR 回退行盒全宽）、margin 折叠逃逸 + abs
        // 定位修正（abs 兄弟整体 +margin 漂移）、float/root-margin 等——突变后的布局与
        // 同页静态渲染不一致（repro：s14-a-unrelated，abs 兄弟 +10、锚 gBCR
        // (0,10,800,23)）。撤用该臂：SetText 与结构变更同走快照全量重建，保证突变后
        // 布局 ≡ 同内容静态加载（DOM Standard §mutation-algorithms：突变生效后，渲染
        // 与几何查询须反映突变后 DOM；https://dom.spec.whatwg.org/#mutation-algorithms）。
        // 重新启用前置条件见 incremental_parity_experiment 头注（后处理族补齐）。
        let all_paint_only = mutations.iter().all(Self::is_paint_only_mutation);
        // 增量分支：borrow RefCell（&mut self 方法与 Ref borrow 不冲突——后者借堆 RefCell 非字段），
        // 工作后 drop borrow 再把 doc_rc 放回；repaint 分支：先放回 doc_rc 再 repaint（它 take 自字段）。
        let result = if self.defer_render {
            // 脚本批量模式：跳过 style/layout/paint 分支，仅保留 apply 段产出
            //（cached_doc 未换代、handle 表/表单值保持有效），渲染由宿主在批量
            // 边界 `render_after_deferred_batch` 统一执行一次。
            self.cached_doc = Some(doc_rc);
            self.invalidate_hit_test_cache();
            None
        } else if all_bookkeeping_only {
            // 纯记账批：doc 零改动，无渲染增量可言（结构性/样式/表单值分支均不适用）；
            // handle_selectors 照常返回（调用方 R100 映射/收养 wiring 消费）。
            self.cached_doc = Some(doc_rc);
            self.invalidate_hit_test_cache();
            None
        } else if all_form_value_only {
            let r = {
                let doc = doc_rc.borrow();
                self.paint_form_value_mutations(&doc, mutations)
            };
            self.cached_doc = Some(doc_rc);
            self.invalidate_hit_test_cache();
            r
        } else if all_paint_only {
            let r = {
                let doc = doc_rc.borrow();
                self.paint_only_incremental(&doc, mutations, css)
            };
            self.cached_doc = Some(doc_rc.clone());
            self.invalidate_hit_test_cache();
            // R342：paint-only 分支不刷新 cached_stylesheets——inline `transition` 声明
            // 进不了时钟泵的注册表，tick 检测不到 transition-property（探针实证：
            // `el.style.transition`+`el.style.opacity` 两 mutation 后泵恒 0 事件）。
            if r.is_some() {
                let doc = doc_rc.borrow();
                self.cached_stylesheets =
                    collect_stylesheets(&doc, css, (self.viewport_width as f64, self.viewport_height as f64));
            }
            r
        } else {
            // A structural mutation invalidates the retained layout tree. Repainting it would
            // omit newly appended descendants, even though they are present in the live DOM.
            // Rebuild from the post-mutation snapshot until the layout engine has a structural
            // incremental-update path.
            let snapshot = html_snapshot
                .as_deref()
                .expect("non-value DOM mutation must produce an HTML snapshot")
                .to_string();
            // js-dom M3 R100：结构性重建前**抢救** handle→NodeId 持久表——render_html
            // 重解析 snapshot 使 slotmap 换代、旧 NodeId 全灭（且尾部 clear 会把
            // apply 刚回填的表清空）。重建后按 `handle_selectors`（handle→唯一选择器，
            // apply 产出）在新 doc 上重新锚定；无唯一选择器的 handle（文本节点等）
            // 无法重锚——从表剔除（后续引用该 handle 的写 mutation 走 lenient 跳过，
            // JS 侧读仍经共享队列 latest-wins 兜底，渲染像素级正确性为已知限制）。
            let rescued: Vec<(String, String)> = handle_selectors.iter().map(|(h, s)| (h.clone(), s.clone())).collect();
            // 刀71：动画实例随 slotmap 换代按唯一选择器抢救（与 handle/form-value 同模式）；
            // pending 事件按 node_key 重锚（engine doc 落后 live DOM 的位移在此收敛）。
            let rescued_anims = {
                let doc = doc_rc.borrow();
                self.reanchor_pending_event_selectors(&doc);
                self.rescue_animations_before_reparse(&doc)
            };
            // 刀k316（wptfyi-html）：重解析换代走共享重锚方法（k314 marker 机制泛化
            // 版——pn 死代剔除＋marker 重锚＋adopt 表随换代重锚＋剥标）；marker
            // 命中的 fresh 唯一选择器回灌本批 handle_selectors（正置表出版消费）。
            let (result, fresh_pairs) = self.render_html_with_handle_reanchor(doc_rc.clone(), &snapshot, css, &rescued);
            for (h, fresh) in fresh_pairs {
                handle_selectors.insert(h, fresh);
            }
            if let Some(doc_rc2) = self.cached_doc.as_ref() {
                let doc = doc_rc2.borrow();
                Self::restore_animations_after_reparse(&mut self.animation_clock, &doc, rescued_anims);
            }
            if let Some(values) = retained_form_values {
                self.restore_form_control_values(values);
            }
            Some(result)
        };
        Ok((result, html_snapshot, handle_selectors))
    }

    /// 刀k316（wptfyi-html）：带 handle 重锚的全量重解析——k314 marker 重锚机制自
    /// mutation reparse 分支泛化给探针刷新路径（`refresh_if_html_changed` 的重解析
    /// 同为 slotmap 换代：此前裸 `render_html` 清 `persistent_handle_nodes` 后仅靠
    /// 选择器重绑，frozen/fresh 位置漂移即失绑，收养 handle 无回入路径＝身份丢失，
    /// popover-top-layer-combinations ex4/ex5 NotSupportedError 定谳链）。流程：
    /// pn 死代剔除（pre-render 与 `old_doc` 同代，`get=None` ⇔ 已移除，无 slot 复用
    /// 歧义）→ marker 打标 → `render_html` 换代 → marker 优先重锚＋选择器回落 →
    /// adopt 表随换代重锚 → 剥标。返回渲染结果与 marker 命中对 (handle, fresh
    /// selector)（调用方 rebind/forward 消费）；pn 重绑在方法内完成。
    pub fn render_html_with_handle_reanchor(
        &mut self,
        old_doc: std::rc::Rc<std::cell::RefCell<Document>>,
        snapshot: &str,
        css: &str,
        rescued: &[(String, String)],
    ) -> (RenderResult, Vec<(String, String)>) {
        const REANCHOR_MARKER: &str = "data-zw-reanchor";
        // 打标前 pn 死代剔除：此刻 doc 尚未 render_html 换代，与 pn id 同代，
        // `get=None` ⇔ 节点已移除。不剔则 reparse 后旧代 id 落 slotmap 复用槽＝批尾
        // 现算 unique selector 把他人节点的选择器灌进 fresh 表（__n13 fresh 被毒化
        // 成 ex4 的 `dialog.fullscreen` 身份劫持链实证），后续每拍持续供毒。
        {
            let doc = old_doc.borrow_mut();
            let dead: Vec<String> = self
                .persistent_handle_nodes
                .iter()
                .filter(|(_, id)| doc.get(**id).is_none())
                .map(|(h, _)| h.clone())
                .collect();
            for h in &dead {
                self.persistent_handle_nodes.remove(h);
            }
        }
        let mut marked = false;
        if !rescued.is_empty() {
            let mut doc = old_doc.borrow_mut();
            for (h, _) in rescued.iter() {
                if let Some(&id) = self.persistent_handle_nodes.get(h)
                    && matches!(&doc.get(id).map(|n| &n.kind), Some(zero_dom::NodeKind::Element(_)))
                {
                    doc.set_attribute(id, REANCHOR_MARKER, h);
                    marked = true;
                }
            }
        }
        let marked_snapshot = if marked {
            let doc = old_doc.borrow();
            doc.outer_html(doc.root())
        } else {
            snapshot.to_string()
        };
        let result = self.render_html(&marked_snapshot, css);
        let mut fresh_pairs: Vec<(String, String)> = Vec::new();
        if let Some(doc_rc2) = self.cached_doc.as_ref() {
            let mut marker_hits: Vec<(String, zero_dom::NodeId)> = Vec::new();
            {
                let doc = doc_rc2.borrow();
                let mut reanchored: Vec<(String, String, Option<zero_dom::NodeId>)> = Vec::with_capacity(rescued.len());
                for (h, s) in rescued.iter() {
                    // marker 优先重锚（树构建搬移不破锚），miss 回落既有结构选择器
                    //（无标记 handle 行为不变）。命中即以新 doc 现算 fresh 唯一选择器
                    // 刷新（`merge_handle_selectors`/rebind 消费——click 解析链宿主
                    // cached_doc 与 shim R145 反查双端可达）。
                    let mut hit = None;
                    let mut fresh_sel: Option<String> = None;
                    let mut via_marker = false;
                    if marked {
                        let marker_sel = format!("[{REANCHOR_MARKER}=\"{h}\"]");
                        if let Some(id) = doc.query_selector(doc.root(), &marker_sel) {
                            via_marker = true;
                            fresh_sel = crate::js_dom_bridge::unique_selector_for_node(&doc, id);
                            hit = Some(id);
                        }
                    }
                    if hit.is_none() && !s.trim().is_empty() {
                        hit = doc.query_selector(doc.root(), s.trim());
                    }
                    if let Some(id) = hit {
                        self.persistent_handle_nodes.insert(h.clone(), id);
                        if let Some(fresh) = fresh_sel {
                            fresh_pairs.push((h.clone(), fresh.clone()));
                            reanchored.push((h.clone(), fresh, hit));
                        } else {
                            reanchored.push((h.clone(), s.clone(), hit));
                        }
                        if via_marker {
                            marker_hits.push((h.clone(), id));
                        }
                    } else {
                        reanchored.push((h.clone(), s.clone(), hit));
                    }
                }
                // 刀k233：收养表随 slotmap 换代重锚（adopt_after_apply 产出的反查表
                // 键是旧代 NodeId，换代后全灭）；消费上方已解析命中，零额外走查。
                crate::js_dom_bridge::adopt_reanchor_after_reparse(doc.instance_id(), &reanchored);
            }
            // 剥除 reparse 输入标记——渲染 doc 不携带引擎内部 attr。
            if !marker_hits.is_empty() {
                let mut doc = doc_rc2.borrow_mut();
                for (_, id) in &marker_hits {
                    doc.remove_attribute(*id, REANCHOR_MARKER);
                }
            }
        }
        (result, fresh_pairs)
    }

    /// 刀k316（wptfyi-html）：take 当前 cached doc——探针刷新路径换代重锚消费
    /// （旧代 doc 传入 [`Self::render_html_with_handle_reanchor`] 作打标与死代剔除
    /// 底座）。
    pub fn take_cached_doc(&mut self) -> Option<std::rc::Rc<std::cell::RefCell<Document>>> {
        self.cached_doc.take()
    }

    /// 刀k316（wptfyi-html）：pn 现算重锚对（元素条目 → (handle, 唯一选择器)）——
    /// 探针刷新路径 reparse 前消费（marker 打标＋回落选择器）；无选择器条目（文本
    /// 等）不产出，死代条目由 [`Self::render_html_with_handle_reanchor`] 的剔除判据
    /// 兜底。
    pub fn handle_reanchor_pairs(&self) -> Vec<(String, String)> {
        let Some(doc_rc) = self.cached_doc.as_ref() else {
            return Vec::new();
        };
        let doc = doc_rc.borrow();
        self.persistent_handle_nodes
            .iter()
            .filter_map(|(h, id)| crate::js_dom_bridge::unique_selector_for_node(&doc, *id).map(|s| (h.clone(), s)))
            .collect()
    }

    /// DOM 换代（render_html 重解析，slotmap 换代 NodeId 全灭）前抢救动画实例：
    /// 按旧 doc 的唯一选择器导出 [`AnimationClock`] 全量状态——与 handle/form-value
    /// 抢救同模式。缺这一步时幸存元素的动画占位按旧 key 成孤儿，下一轮样式 tick
    /// 按新实例重启 → animationstart/animationend 二次派发（刀71 实证：
    /// dom/events/EventListener-invoke-legacy「unexpected animationend event」）。
    fn rescue_animations_before_reparse(&self, doc: &Document) -> Vec<(String, Vec<AnimationState>)> {
        self.animation_clock
            .export_animations()
            .into_iter()
            .filter_map(|(key, anims)| {
                let nid = NodeId::from(slotmap::KeyData::from_ffi(key));
                crate::js_dom_bridge::unique_selector_for_node(doc, nid).map(|sel| (sel, anims))
            })
            .collect()
    }

    /// DOM 换代（flush 应用结构 mutation 后、重解析前）重锚 pending 过渡/动画事件的
    /// selector：事件推送时的 selector 可能已被同期 removeChild 等位移（engine doc
    /// 经 dispatch 的渲染路径 tick 时仍未 flush——live DOM 领先 engine doc），按
    /// `node_key`（推送时 NodeId，reparse 前恒有效）重新生成唯一 selector；元素已
    /// 脱档的事件按移除语义丢弃（css-animations-1 §animationcancel）。
    /// `node_key == 0`（renderer cssa 路径，无 NodeId）原样保留。
    fn reanchor_pending_event_selectors(&mut self, doc: &Document) {
        let reanchor = |events: &mut Vec<AnimationEvent>| {
            events.retain_mut(|ev| {
                if ev.node_key == 0 {
                    return true;
                }
                let nid = NodeId::from(slotmap::KeyData::from_ffi(ev.node_key));
                if doc.get(nid).is_none() {
                    return false;
                }
                if let Some(sel) = crate::js_dom_bridge::unique_selector_for_node(doc, nid) {
                    ev.selector = sel;
                }
                true
            });
        };
        reanchor(&mut self.pending_animation_events);
        self.pending_transition_events.retain_mut(|ev| {
            if ev.node_key == 0 {
                return true;
            }
            let nid = NodeId::from(slotmap::KeyData::from_ffi(ev.node_key));
            if doc.get(nid).is_none() {
                return false;
            }
            if let Some(sel) = crate::js_dom_bridge::unique_selector_for_node(doc, nid) {
                ev.selector = sel;
            }
            true
        });
    }

    /// DOM 换代后按唯一选择器重锚抢救出的动画实例到新 NodeId；无法重锚的条目按
    /// 移除语义丢弃（css-animations-1 §animationcancel：动画实例随元素脱离文档销毁）。
    /// 取 `clock` 参数而非 `&mut self`——调用点处于 cached_doc 的 `Ref` 借用下，
    /// 字段级互斥借用可编译、整体 `&mut self` 不可。
    fn restore_animations_after_reparse(
        clock: &mut AnimationClock,
        doc: &Document,
        rescued: Vec<(String, Vec<AnimationState>)>,
    ) {
        let entries: Vec<(u64, Vec<AnimationState>)> = rescued
            .into_iter()
            .filter_map(|(sel, anims)| {
                let nid = doc.query_selector(doc.root(), sel.trim())?;
                Some((nid.data().as_ffi(), anims))
            })
            .collect();
        clock.restore_animations(entries);
    }

    /// 在因其他 DOM 变更重建文档后，保留未受影响控件的 live value。
    ///
    /// https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#concept-fe-value
    fn restore_form_control_values(&mut self, values: HashMap<String, String>) {
        let Some(doc) = self.cached_doc.as_ref() else {
            return;
        };
        let doc = doc.borrow();
        self.form_control_values = values
            .into_iter()
            .filter_map(|(selector, value)| doc.query_selector(doc.root(), &selector).map(|node| (node, value)))
            .collect();
    }

    /// 脚本批量边界（`defer_render` 置位期间累积的 DOM 变更）的统一渲染出口。
    ///
    /// 与 [`Self::render_with_dom_mutations_persistent`] 全量臂的尾段同语义：
    /// 全量重建 + handle 重锚 + 表单 live value 保留 +
    /// 动画实例按唯一选择器抢救重锚（刀71）。
    /// `render_html` 重解析使 slotmap 换代，批量期间 apply 建立的 handle NodeId
    /// 全灭。重锚不能只看本批 `reanchor`：更早创建、且本批 apply 没再算出唯一
    /// 选择器的 handle 仍可能被页面脚本继续写。这里按换代前仍存活的持久
    /// 元素 handle 打身份标记，再回落到调用方给出的 selector。
    /// https://dom.spec.whatwg.org/#mutation-algorithms
    pub fn render_after_deferred_batch(
        &mut self,
        html: &str,
        css: &str,
        reanchor: &[(String, String)],
    ) -> RenderResult {
        // 换代前按旧 doc 的 NodeId 生成表单值 selector（restore 需要字符串锚点）。
        let retained: HashMap<String, String> = match self.cached_doc.as_ref() {
            Some(doc) => {
                let doc = doc.borrow();
                self.form_control_values
                    .iter()
                    .filter_map(|(node, value)| {
                        crate::js_dom_bridge::unique_selector_for_node(&doc, *node)
                            .map(|selector| (selector, value.clone()))
                    })
                    .collect()
            }
            None => HashMap::new(),
        };
        // 刀71：动画实例随 slotmap 换代按唯一选择器抢救（与表单值 selector 锚点同窗）；
        // pending 事件按 node_key 重锚（engine doc 落后 live DOM 的位移在此收敛）。
        let rescued_anims: Vec<(String, Vec<AnimationState>)> = match self.cached_doc.clone() {
            Some(doc_rc) => {
                let doc = doc_rc.borrow();
                self.reanchor_pending_event_selectors(&doc);
                self.rescue_animations_before_reparse(&doc)
            }
            None => Vec::new(),
        };
        // 身份重锚覆盖换代前仍在册的元素 handle；selector 只作标记未命中时的回落。
        let mut rescued: Vec<(String, String)> = Vec::new();
        if let Some(doc_rc) = self.cached_doc.as_ref() {
            let doc = doc_rc.borrow();
            for (handle, id) in &self.persistent_handle_nodes {
                if doc
                    .get(*id)
                    .is_some_and(|node| matches!(node.kind, NodeKind::Element(_)))
                {
                    rescued.push((handle.clone(), String::new()));
                }
            }
        }
        for (handle, selector) in reanchor {
            if let Some(existing) = rescued.iter_mut().find(|(known, _)| known == handle) {
                existing.1 = selector.clone();
            } else {
                rescued.push((handle.clone(), selector.clone()));
            }
        }
        let result = if let Some(old_doc) = self.cached_doc.clone() {
            let (result, _fresh) = self.render_html_with_handle_reanchor(old_doc, html, css, &rescued);
            result
        } else {
            let result = self.render_html(html, css);
            if let Some(doc) = self.cached_doc.as_ref() {
                let doc = doc.borrow();
                let mut reanchored: Vec<(String, String, Option<zero_dom::NodeId>)> =
                    Vec::with_capacity(reanchor.len());
                for (h, s) in reanchor {
                    let hit = if s.trim().is_empty() {
                        None
                    } else {
                        doc.query_selector(doc.root(), s.trim())
                    };
                    if let Some(id) = hit {
                        self.persistent_handle_nodes.insert(h.clone(), id);
                    }
                    reanchored.push((h.clone(), s.clone(), hit));
                }
                crate::js_dom_bridge::adopt_reanchor_after_reparse(doc.instance_id(), &reanchored);
            }
            result
        };
        if let Some(doc) = self.cached_doc.as_ref() {
            let doc = doc.borrow();
            Self::restore_animations_after_reparse(&mut self.animation_clock, &doc, rescued_anims);
        }
        self.restore_form_control_values(retained);
        result
    }

    /// 当前值不改变文本输入框的外部几何；没有依赖 `value` 的选择器时可只重绘。
    fn is_form_value_only_mutation(doc: &Document, mutation: &crate::js_dom_bridge::DomMutation) -> bool {
        let selector = match mutation {
            crate::js_dom_bridge::DomMutation::SetFormValue { selector, .. }
            | crate::js_dom_bridge::DomMutation::SetFormComposition { selector, .. } => selector,
            _ => return false,
        };
        let Some(node_id) = doc.query_selector(doc.root(), selector.trim()) else {
            return false;
        };
        let Some(node) = doc.get(node_id) else {
            return false;
        };
        let NodeKind::Element(element) = &node.kind else {
            return false;
        };
        if element.local_name().eq_ignore_ascii_case("textarea") {
            return true;
        }
        if !element.local_name().eq_ignore_ascii_case("input") {
            return false;
        }
        matches!(
            element
                .get_attribute("type")
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "" | "text" | "search" | "url" | "tel" | "email" | "password"
        )
    }

    fn paint_form_value_mutations(
        &mut self,
        doc: &Document,
        mutations: &[crate::js_dom_bridge::DomMutation],
    ) -> Option<RenderResult> {
        let total_start = Instant::now();
        if self.cached_styles.is_empty() {
            return None;
        }
        let changed: Vec<NodeId> = mutations
            .iter()
            .filter_map(|mutation| match mutation {
                crate::js_dom_bridge::DomMutation::SetFormValue { selector, .. }
                | crate::js_dom_bridge::DomMutation::SetFormComposition { selector, .. } => {
                    doc.query_selector(doc.root(), selector.trim())
                }
                _ => None,
            })
            .collect();
        if changed.is_empty() {
            return None;
        }
        let layout = self.cached_layout.as_ref()?;
        let paint_start = Instant::now();
        let mut painter = Painter::new();
        painter.skip_indicators = self.skip_indicators;
        painter.image_sizes.clone_from(&self.image_sizes);
        painter.image_solid_colors.clone_from(&self.image_solid_colors);
        painter.image_natural_sizes.clone_from(&self.image_natural_sizes);
        painter.image_no_ratio_keys = self.image_no_ratio.clone();
        painter.image_ratio_keys = self.image_ratios.clone();
        painter.set_form_control_values(self.form_control_values.clone());
        painter.set_form_control_compositions(self.form_control_compositions.clone());
        painter.set_focused_node(
            self.focused_selector
                .as_deref()
                .and_then(|selector| doc.query_selector(doc.root(), selector)),
        );
        painter.set_focused_from_keyboard(self.focused_from_keyboard);
        // R5384：Selection 插入点注入（css-ui-4 caret 定位，reftest 回流面）。
        self.inject_ce_caret_target(doc, &mut painter);
        painter.set_font_resolver(self.font_resolver.clone());
        painter.set_scroll_offsets(self.scroll_offsets.clone());
        // R5052：文本选区随渲染参数回流（照 R4353 滚动偏移模式）。
        painter.set_text_selections(self.text_selections.clone());
        painter.set_document_url(self.document_url.as_deref());
        painter.viewport_w = self.viewport_width;
        painter.viewport_h = self.viewport_height;
        painter.paint_skip_nodes = layout.paint_skip_node_ids.clone();
        painter.grid_gap_geometry = layout.grid_gap_geometry.clone();
        painter.viv_leaf_ifc_unconstrained = layout.viv_leaf_ifc_unconstrained_node_ids.clone();
        // M2-S1b：增量臂复用最近全量帧的导出通道表（同 incremental_paint 注释）。
        if self.compositor_animations
            && let Some((declarations, _)) = &self.compositor_export_cache
        {
            painter.set_compositor_animation_channels(ExportedAnimationSet::channels_from_declarations(declarations));
        }
        let paint_styles = zero_style_system::zoom::with_effective_zoom(&self.cached_styles);
        painter.paint(&layout.root, &paint_styles, Some(doc));
        let canvas_images = painter.canvas_images.clone();
        let animation_scopes = painter.take_animation_scopes();
        let primitives = painter.into_primitives();
        let paint_ms = paint_start.elapsed().as_secs_f64() * 1000.0;
        let dirty_rects =
            layout_dirty_rects_for_nodes(&layout.root, &changed, self.viewport_width, self.viewport_height);
        Some(make_render_result(
            primitives,
            dirty_rects,
            LayoutResult {
                root: layout.root.clone(),
                viewport_width: layout.viewport_width,
                viewport_height: layout.viewport_height,
                paint_skip_node_ids: layout.paint_skip_node_ids.clone(),
                viv_leaf_ifc_unconstrained_node_ids: layout.viv_leaf_ifc_unconstrained_node_ids.clone(),
                grid_resolved_tracks: layout.grid_resolved_tracks.clone(),
                grid_gap_geometry: layout.grid_gap_geometry.clone(),
            },
            PipelineTimings {
                paint_ms,
                total_ms: total_start.elapsed().as_secs_f64() * 1000.0,
                paint_count: 1,
                ..Default::default()
            },
            RenderStats::default(),
            canvas_images,
            // M2-S1b：声明携带最近全量帧导出；作用域为本帧新发射。
            self.compositor_export_cache
                .as_ref()
                .map(|(d, _)| d.clone())
                .unwrap_or_default(),
            animation_scopes,
        ))
    }

    /// mutation 是否只改布局无关（paint-only）样式——布局不变，可复用 cached_layout。
    fn is_paint_only_mutation(m: &crate::js_dom_bridge::DomMutation) -> bool {
        match m {
            crate::js_dom_bridge::DomMutation::SetStyle { property, .. }
            | crate::js_dom_bridge::DomMutation::RemoveStyle { property, .. } => Self::is_paint_only_property(property),
            _ => false,
        }
    }

    /// 布局无关（paint-only）属性白名单：这些属性只影响绘制，不影响 taffy 布局
    ///（尺寸/位置/流），故样式变更后可复用 cached_layout（省 100% 布局重算）。
    /// 白名单保守——未列属性（含未知）一律按布局相关走全量。
    fn is_paint_only_property(property: &str) -> bool {
        let p = property.trim();
        p == "color"
            || p == "opacity"
            || p == "visibility"
            || p == "z-index"
            || p == "box-shadow"
            || p == "text-shadow"
            || p == "filter"
            || p == "backdrop-filter"
            || p == "cursor"
            || p == "user-select"
            || p == "pointer-events"
            || p == "mix-blend-mode"
            || p == "isolation"
            || p == "clip-path"
            || p == "will-change"
            || p == "scroll-behavior"
            || p == "text-overflow"
            || p == "transform"
            || p == "transform-origin"
            || p.starts_with("background") // background / background-*
            || p.starts_with("border-radius") // border-radius / border-*-radius
            || p.starts_with("border-color") // border-color / border-*-color（仅颜色，无布局影响）
            || p.starts_with("text-decoration") // 绘制下划线等，无布局影响
            || p.starts_with("outline") // outline 不占布局
    }

    /// 布局无关样式变更增量渲染：全量 style（paint 消费新样式）+ 复用 cached_layout
    ///（布局不变——paint-only 白名单保证）+ 全量 paint。
    fn paint_only_incremental(
        &mut self,
        doc: &Document,
        mutations: &[crate::js_dom_bridge::DomMutation],
        css: &str,
    ) -> Option<RenderResult> {
        let stylesheets = collect_stylesheets(doc, css, (self.viewport_width as f64, self.viewport_height as f64));
        self.style_system
            .set_viewport(self.viewport_width as f64, self.viewport_height as f64);
        // 增量样式：只重算变更节点子树（base = cached_styles，全量路径已存）。
        // 变更节点 = SetStyle/RemoveStyle 的 selector 目标；selector 未定位到 → 无
        // 变更可重算，返回 None（调用方全量兜底）。
        let changed: Vec<NodeId> = mutations
            .iter()
            .filter_map(|m| match m {
                crate::js_dom_bridge::DomMutation::SetStyle { selector, .. }
                | crate::js_dom_bridge::DomMutation::RemoveStyle { selector, .. } => {
                    doc.query_selector(doc.root(), selector.trim())
                }
                _ => None,
            })
            .collect();
        if changed.is_empty() {
            return None;
        }
        if self.cached_styles.is_empty() {
            // 首帧（render_html 路径不维护 cached_styles）：全量计算并作为 base。
            let s = compute_styles_for_doc(&mut self.style_system, doc, &stylesheets);
            self.cached_styles = s;
            self.invalidate_hit_test_cache();
        } else {
            self.style_system
                .compute_styles_incremental(doc, &stylesheets, &changed, &mut self.cached_styles);
        }
        let layout = self.cached_layout.as_ref()?;
        let mut painter = Painter::new();
        painter.skip_indicators = self.skip_indicators;
        painter.image_sizes.clone_from(&self.image_sizes);
        painter.image_solid_colors.clone_from(&self.image_solid_colors);
        painter.image_natural_sizes.clone_from(&self.image_natural_sizes);
        painter.image_no_ratio_keys = self.image_no_ratio.clone();
        painter.image_ratio_keys = self.image_ratios.clone();
        painter.set_form_control_values(self.form_control_values.clone());
        painter.set_form_control_compositions(self.form_control_compositions.clone());
        painter.set_focused_node(
            self.focused_selector
                .as_deref()
                .and_then(|selector| doc.query_selector(doc.root(), selector)),
        );
        painter.set_focused_from_keyboard(self.focused_from_keyboard);
        // R5384：Selection 插入点注入（css-ui-4 caret 定位，reftest 回流面）。
        self.inject_ce_caret_target(doc, &mut painter);
        painter.set_font_resolver(self.font_resolver.clone());
        painter.set_scroll_offsets(self.scroll_offsets.clone());
        // R5052：文本选区随渲染参数回流（照 R4353 滚动偏移模式）。
        painter.set_text_selections(self.text_selections.clone());
        painter.set_document_url(self.document_url.as_deref());
        painter.viewport_w = self.viewport_width;
        painter.viewport_h = self.viewport_height;
        // M2-S1b：增量臂复用最近全量帧的导出通道表（同 incremental_paint 注释）。
        if self.compositor_animations
            && let Some((declarations, _)) = &self.compositor_export_cache
        {
            painter.set_compositor_animation_channels(ExportedAnimationSet::channels_from_declarations(declarations));
        }
        let paint_styles = zero_style_system::zoom::with_effective_zoom(&self.cached_styles);
        painter.paint(&layout.root, &paint_styles, Some(doc));
        let canvas_images = painter.canvas_images.clone();
        let animation_scopes = painter.take_animation_scopes();
        let primitives = painter.into_primitives();
        let dirty_rects =
            layout_dirty_rects_for_nodes(&layout.root, &changed, self.viewport_width, self.viewport_height);
        Some(make_render_result(
            primitives,
            dirty_rects,
            LayoutResult {
                root: layout.root.clone(),
                viewport_width: layout.viewport_width,
                viewport_height: layout.viewport_height,
                paint_skip_node_ids: layout.paint_skip_node_ids.clone(),
                viv_leaf_ifc_unconstrained_node_ids: layout.viv_leaf_ifc_unconstrained_node_ids.clone(),
                grid_resolved_tracks: layout.grid_resolved_tracks.clone(),
                grid_gap_geometry: layout.grid_gap_geometry.clone(),
            },
            PipelineTimings {
                style_count: 1,
                paint_count: 1,
                ..Default::default()
            },
            RenderStats::default(),
            canvas_images,
            // M2-S1b：声明携带最近全量帧导出；作用域为本帧新发射。
            self.compositor_export_cache
                .as_ref()
                .map(|(d, _)| d.clone())
                .unwrap_or_default(),
            animation_scopes,
        ))
    }

    /// 获取当前布局结果。
    pub fn layout(&self) -> Option<&LayoutResult> {
        self.cached_layout.as_ref()
    }

    /// 当前已渲染文档中 selector 命中元素的布局盒（文档坐标 `(x, y, width, height)`）。
    /// 供 iframe 子文档（不进主布局树）按需独立排版后读取元素几何。
    pub fn layout_rect_for_selector(&self, selector: &str) -> Option<(f32, f32, f32, f32)> {
        let doc_rc = self.cached_doc.as_ref()?;
        let doc = doc_rc.borrow();
        let node = doc.query_selector(doc.root(), selector.trim())?;
        let layout = self.cached_layout.as_ref()?;
        fn find_rect(
            layout_box: &zero_layout_engine::LayoutBox,
            node: NodeId,
            offset_x: f32,
            offset_y: f32,
        ) -> Option<(f32, f32, f32, f32)> {
            let abs_x = offset_x + layout_box.x;
            let abs_y = offset_y + layout_box.y;
            if layout_box.node_id == Some(node) {
                return Some((abs_x, abs_y, layout_box.width, layout_box.height));
            }
            let child_x = abs_x + layout_box.content_x;
            let child_y = abs_y + layout_box.content_y;
            for child in &layout_box.children {
                if let Some(rect) = find_rect(child, node, child_x, child_y) {
                    return Some(rect);
                }
            }
            None
        }
        find_rect(&layout.root, node, 0.0, 0.0)
    }

    /// 文档布局高度（CSS 逻辑像素，含溢出内容）。
    pub fn document_height(&self) -> Option<f32> {
        self.cached_layout
            .as_ref()
            .map(|layout| layout_extent_y(&layout.root, 0.0))
    }

    /// 获取视口宽度。
    pub fn viewport_width(&self) -> f32 {
        self.viewport_width
    }

    /// 获取视口高度。
    pub fn viewport_height(&self) -> f32 {
        self.viewport_height
    }

    /// 获取脏区域追踪器引用。
    pub fn dirty_tracker(&self) -> &DirtyTracker {
        &self.dirty_tracker
    }

    /// 获取脏区域追踪器可变引用。
    pub fn dirty_tracker_mut(&mut self) -> &mut DirtyTracker {
        &mut self.dirty_tracker
    }
}

fn layout_extent_y(b: &zero_layout_engine::LayoutBox, offset_y: f32) -> f32 {
    layout_extent_y_at(b, offset_y, 0)
}

fn layout_extent_y_at(b: &zero_layout_engine::LayoutBox, offset_y: f32, depth: usize) -> f32 {
    // 滚动区包含 in-flow 盒的 margin box 底边（CSS Overflow 3 滚动溢出区）：
    // 文档末尾块元素的 margin-bottom 即使不撑开父盒高度（margin 折叠），仍计入
    // 根滚动高度——Chrome 在列表末项 margin-bottom:20px 下 scrollHeight 多 20px
    // （末项贴底栏问题的 20px 底部留白）。按各盒自身 border-box 底 + 自身
    // margin_bottom 取 max：折叠链上父子底边重合只计一次，非折叠时父盒高度已
    // 含子 margin。html/body 自身 margin（depth 0/1）不计：Chrome 根滚动高度
    // 不含 body margin-bottom（实测 tall 内容 2028 = 8+2000+20，不含 body 下 8）。
    let extra_margin = if depth >= 2 { b.margin_bottom.max(0.0) } else { 0.0 };
    let mut max_y = offset_y + b.y + b.height + extra_margin;
    for child in &b.children {
        // Fixed-position descendants are anchored to the viewport and are not
        // part of the root scrollable overflow area.
        // https://drafts.csswg.org/css-position-3/#fixed-pos
        if child.is_fixed {
            continue;
        }
        max_y = max_y.max(layout_extent_y_at(child, offset_y + b.y, depth + 1));
    }
    max_y
}

/// R2001 P1.5：Print 分页页边界分隔线——在每页边界（k × page_height）处绘制浅灰细线，
/// 使 Ctrl+P 打印预览的分页可视化（满页内容相邻处无 gap，分隔线标记边界）。
///
/// 仅 `media_type==Print` + 分页启用时绘制；Screen 零影响。页边界从 layout extent 重算
/// （`ceil(extent/page_height)`，与 `paginate_for_print` 的 push 目标 k×page_height 一致），
/// 避免 LayoutResult 新字段（types/tests 多处构造点 churn）。
fn inject_print_page_dividers(
    primitives: &mut RenderPrimitives,
    media_type: zero_css_parser::media_query::MediaType,
    viewport_w: f32,
    layout_root: &zero_layout_engine::LayoutBox,
    page_h: f32,
) {
    use zero_layout_engine::print_pagination;
    if !matches!(media_type, zero_css_parser::media_query::MediaType::Print)
        || !print_pagination::print_paginate_enabled()
    {
        return;
    }
    // R2010 P4：页高由 `@page { size }` 解析传入（default A4，与 paginate_for_print 同源）。
    // R2018 P5a：页边界经 `compute_print_page_sequence` 算（与 paginate/divider 单一真相）。
    // 分隔线用物理页边界（physical_top），边距传 0（分隔线标记物理页 break，与 margin 无关）。
    let extent = layout_extent_y(layout_root, 0.0);
    let pages = print_pagination::compute_print_page_sequence(extent, page_h, 0.0, 0.0);
    if pages.len() < 2 {
        return; // 单页：无内部页边界。
    }
    let color = Color::rgb(170, 170, 170);
    // 页 1..N-1 的物理顶 = 页间分隔线位置（页 0 顶 = 文档顶，不画）。
    for page in pages.iter().skip(1) {
        primitives.add_fill(Rect::new(0.0, page.physical_top, viewport_w, 2.0), color);
    }
}

/// 绘制阶段剔除矩形：宽度仍限视口，高度扩展到完整文档，避免浏览器滚动时丢失页内图元。
pub(crate) fn paint_cull_viewport(
    viewport_w: f32,
    viewport_h: f32,
    layout_root: &zero_layout_engine::LayoutBox,
) -> Rect {
    let doc_h = layout_extent_y(layout_root, 0.0);
    Rect::new(0.0, 0.0, viewport_w, doc_h.max(viewport_h))
}

/// 把 `::before`/`::after` 伪元素的 `content` 文本注入为元素的合成文本子节点。
///
/// 在 `compute_styles` 之后、布局之前调用。`Document` 每次渲染由 `parse_html` 重建，
/// 故合成节点天然无累积、对 JS 不可见。`before` 经 `insert_before` 插为首个子节点
/// （保证渲染在元素内容之前），`after` 经 `append_child` 追加为末子节点。伪元素的
/// `ComputedStyle` 写入 `styles`，使测量/绘制按该样式渲染（颜色、字号等）。
///
/// 复用全部既有机制（文本测量、匿名盒包裹、绘制）——伪元素合成节点即普通文本子节点。
/// R3884：counter 名是否处于「布局前可确定值」语境——元素自身或祖先链的
/// `counter-increment`/`counter-set`/`counter-reset` 涉及该名时，真实值依赖计数器
/// 状态（布局期 paint 侧才可求），布局前注入固定 0 值会显示错值（content-counter-009/010
/// false-pass 显形教训）；仅「无任何 counter 动作」的页面，counter 隐式初值恒 0
///（CSS Lists §counter），注入 0 值表示是正确语义（at-supports/media-content-004 driving）。
fn counter_value_before_paint_by_name(
    doc: &Document,
    nid: NodeId,
    counter_name: &str,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> Option<i64> {
    // R3885：沿祖先链（元素自身 → 根）静态求 counter 值。两遍语义：
    // ① 任何链上元素（含自身）声明了涉该名的 increment → 值依赖计数器推进
    //    （paint 期 update_counters 才可求），返回 None 不注入——注入固定值 = 错值
    //   （content-counter-009 教训：span inline `counter-reset: c 19` + 规则
    //   `counter-increment: c` 同元素并存，spec 顺序 reset→increment，真值 20；
    //   首版「遇 reset 即 break」漏检同元素 increment 注入了 19）。
    // ② 无 increment 时：离元素最近的 reset/set 决定值（spec 顺序同元素 set 胜出）；
    //    无任何动作 = 隐式初值 0（CSS Lists §counter）。
    // 注：兄弟累计/多作用域复杂语境由 ① 的 increment 缺席 + 最近 reset 近似兜底；
    // 纯兄弟 increment（无自身 increment）语境父级不可静态求——由 None 兜底不覆盖，
    // 与 R3884 守卫一致。
    let mut has_increment = false;
    let mut value: Option<i64> = None;
    let mut current = Some(nid);
    while let Some(id) = current {
        if let Some(st) = styles.get(&id) {
            if st
                .counter_increment
                .iter()
                .any(|a| a.name.eq_ignore_ascii_case(counter_name))
            {
                has_increment = true;
            }
            if value.is_none() {
                // spec 求值顺序 reset → set：同元素两者并存时 set 胜出。
                for action in &st.counter_reset {
                    if action.name.eq_ignore_ascii_case(counter_name) {
                        value = Some(action.value.unwrap_or(0));
                    }
                }
                for action in &st.counter_set {
                    if action.name.eq_ignore_ascii_case(counter_name) {
                        value = Some(action.value.unwrap_or(0));
                    }
                }
            }
        }
        current = doc.get(id).and_then(|n| n.parent);
    }
    if has_increment {
        return None;
    }
    Some(value.unwrap_or(0))
}

/// R5340：计数器作用域栈条目——值 + 作用域建立元素。`counters()` 嵌套链只沿祖先轴
///（css-lists-3 §counter-inheritance），兄弟轴 reset 须替换而非叠层，故条目须携带
/// 创建者以供 walk 的 reset 臂做祖先判定（`simulate_document_counters` 内部用；
/// 对外快照 `CounterStackMaps` 仍存纯值表）。
type CounterScopeStack = Vec<(i64, NodeId)>;

/// R3888：静态（无 Painter 状态）counter 动作应用——reset 压栈 / set 覆盖 / increment
/// 累加（spec 求值顺序），记录压栈的作用域名供 `pop_counter_scopes_static` 弹出。
/// 伪元素无子树且作用域快照后立即弹出（R3888 语义不变），不做 R5340 祖先轴替换。
fn apply_counter_actions(
    counters: &mut HashMap<String, CounterScopeStack>,
    resets: &[zero_css_parser::values::CounterActionValue],
    sets: &[zero_css_parser::values::CounterActionValue],
    increments: &[zero_css_parser::values::CounterActionValue],
    pushed: &mut Vec<String>,
    creator: NodeId,
) {
    for action in resets {
        counters
            .entry(action.name.clone())
            .or_default()
            .push((action.value.unwrap_or(0), creator));
        pushed.push(action.name.clone());
    }
    for action in sets {
        let stack = counters.entry(action.name.clone()).or_default();
        match stack.last_mut() {
            Some(top) => top.0 = action.value.unwrap_or(0),
            None => {
                stack.push((action.value.unwrap_or(0), creator));
                pushed.push(action.name.clone());
            }
        }
    }
    for action in increments {
        let v = action.value.unwrap_or(1);
        let stack = counters.entry(action.name.clone()).or_default();
        match stack.last_mut() {
            Some(top) => top.0 += v,
            None => {
                stack.push((v, creator));
                pushed.push(action.name.clone());
            }
        }
    }
}

/// R3888：弹出 `apply_counter_actions` 压入的作用域（伪元素无子树 → 快照后立即弹）。
fn pop_counter_scopes_static(counters: &mut HashMap<String, CounterScopeStack>, pushed: &[String]) {
    for name in pushed {
        if let Some(stack) = counters.get_mut(name) {
            stack.pop();
            if stack.is_empty() {
                counters.remove(name);
            }
        }
    }
}

/// R3887：全文档树序计数器模拟——与 paint 期 update_counters/pop_counter_scopes 完全
/// 同构（reset → set → increment 顺序；reset 开新作用域压栈、子树结束弹出），对每个
/// 元素记录其 ::before/::after 时刻的 counter 值快照（CSS2 §12.4：伪元素 counter 继承
/// 含宿主自身 increment 后的值）。文档静态 → 布局前即可精确求值，inject 据此注入真值
/// （取代 R3885 的逐元素启发式 counter_value_before_paint——后者无法覆盖兄弟累计，
/// content-counter-009 的 28 个 span 序列即此）。
/// 返回 (宿主元素 id → (::before 值表, ::after 值表))，值表为 counter 名 → 值。
fn simulate_document_counters(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> (CounterValueMaps, CounterStackMaps) {
    use zero_style_system::property::types::ContentComputedValue;

    // 预收集「需要 counter 值的宿主元素」——walk 只需在这些元素的 ::before/::after
    // 时刻快照（全量快照浪费内存）。
    // R3891：Counters（counters()）需要**整栈快照**（嵌套作用域由外到内 join），
    // 用第三张表单独记录；Counter 只需栈顶值。
    let mut need_names: HashMap<NodeId, (Vec<String>, Vec<String>)> = HashMap::new();
    for (&nid, st) in styles {
        let collect = |items: &[zero_css_parser::values::ContentListItem]| -> Vec<String> {
            items
                .iter()
                .filter_map(|item| match item {
                    zero_css_parser::values::ContentListItem::Counter { name, .. } => Some(name.clone()),
                    zero_css_parser::values::ContentListItem::Counters { name, .. } => Some(name.clone()),
                    _ => None,
                })
                .collect()
        };
        let mut before_names = Vec::new();
        let mut after_names = Vec::new();
        if let Some(before) = &st.before_pseudo {
            match &before.content {
                ContentComputedValue::Counter { name, .. } => before_names.push(name.clone()),
                ContentComputedValue::Counters { name, .. } => before_names.push(name.clone()),
                ContentComputedValue::List(items) => before_names.extend(collect(items)),
                _ => {}
            }
        }
        if let Some(after) = &st.after_pseudo {
            match &after.content {
                ContentComputedValue::Counter { name, .. } => after_names.push(name.clone()),
                ContentComputedValue::Counters { name, .. } => after_names.push(name.clone()),
                ContentComputedValue::List(items) => after_names.extend(collect(items)),
                _ => {}
            }
        }
        if !before_names.is_empty() || !after_names.is_empty() {
            need_names.insert(nid, (before_names, after_names));
        }
    }
    if need_names.is_empty() {
        return (HashMap::new(), HashMap::new());
    }

    // 树序遍历。counter 状态 = 名 → 作用域栈（栈顶为当前值）。
    // 关键：先到达元素自身时应用其 reset/set/increment，再快照 ::before（继承含自身
    // increment 后的值），子树遍历完毕弹出本元素 reset 的作用域。
    #[allow(clippy::too_many_arguments)]
    fn walk(
        doc: &Document,
        id: NodeId,
        styles: &HashMap<NodeId, ComputedStyle>,
        counters: &mut HashMap<String, CounterScopeStack>,
        ancestors: &mut Vec<NodeId>,
        need_names: &HashMap<NodeId, (Vec<String>, Vec<String>)>,
        out: &mut CounterValueMaps,
        stacks: &mut CounterStackMaps,
    ) -> Vec<String> {
        let Some(node) = doc.get(id) else { return Vec::new() };
        let is_element = matches!(node.kind, zero_dom::NodeKind::Element(_));
        let children: Vec<NodeId> = node.children.clone();
        let my_resets: Vec<String> = if is_element {
            styles
                .get(&id)
                .map(|st| st.counter_reset.iter().map(|a| a.name.clone()).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if is_element {
            ancestors.push(id);
        }

        if is_element {
            // 1. 应用本元素 counter 动作（reset → set → increment；spec 顺序）。
            //    R5340：reset 压栈前先弹出栈顶所有「创建者非本元素祖先」的既有作用域
            //   （css-lists-3 §counter-inheritance：counters() 嵌套链只沿**祖先轴**建立；
            //    后续兄弟的 reset 对同名计数器是**替换**而非再嵌套——counter-hebrew-nested
            //    实证：span18 reset 19 后期望 א.כ="1.20"，叠层会渲染 "1.17.20"）。
            if let Some(st) = styles.get(&id) {
                for action in &st.counter_reset {
                    let stack = counters.entry(action.name.clone()).or_default();
                    while let Some((_, creator)) = stack.last() {
                        if !ancestors.contains(creator) {
                            stack.pop();
                        } else {
                            break;
                        }
                    }
                    stack.push((action.value.unwrap_or(0), id));
                }
                for action in &st.counter_set {
                    let stack = counters.entry(action.name.clone()).or_default();
                    match stack.last_mut() {
                        Some(top) => top.0 = action.value.unwrap_or(0),
                        None => stack.push((action.value.unwrap_or(0), id)),
                    }
                }
                for action in &st.counter_increment {
                    let v = action.value.unwrap_or(1);
                    let stack = counters.entry(action.name.clone()).or_default();
                    match stack.last_mut() {
                        Some(top) => top.0 += v,
                        None => stack.push((v, id)),
                    }
                }
            }
            // 2. 快照本元素 ::before 时刻的 counter 值（含自身 increment 后）。
            //    R3888：::before 自身的 counter-reset/set/increment 先应用再快照
            //   （CSS2 §12.4.1：伪元素可携带 counter 动作，如
            //   `#one:before { counter-reset: one 1; content: counter(one) }` → 显示 1；
            //    旧实现未模拟 → 注入隐式 0，'0' vs '1' 宽度近似致 false-pass）。
            //    伪元素无子树 → 动作作用域在快照后立即弹出，不影响后续文档。
            if let Some((before_names, _)) = need_names.get(&id) {
                let pseudo_actions = styles.get(&id).and_then(|st| st.before_pseudo.as_deref());
                let mut pushed: Vec<String> = Vec::new();
                if let Some(pseudo) = pseudo_actions {
                    apply_counter_actions(
                        counters,
                        &pseudo.counter_reset,
                        &pseudo.counter_set,
                        &pseudo.counter_increment,
                        &mut pushed,
                        id,
                    );
                }
                let mut snapshot: HashMap<String, i64> = HashMap::new();
                let mut stack_snapshot: HashMap<String, Vec<i64>> = HashMap::new();
                for name in before_names {
                    if let Some(&(v, _)) = counters.get(name).and_then(|s| s.last()) {
                        snapshot.insert(name.clone(), v);
                    }
                    // R3891：counters() 需要整栈（嵌套作用域由外到内 join）。
                    if let Some(stack) = counters.get(name) {
                        stack_snapshot.insert(name.clone(), stack.iter().map(|(v, _)| *v).collect());
                    }
                }
                pop_counter_scopes_static(counters, &pushed);
                if !snapshot.is_empty() {
                    out.insert(id, (snapshot, HashMap::new()));
                }
                if !stack_snapshot.is_empty() {
                    stacks.insert(id, (stack_snapshot, HashMap::new()));
                }
            }
        }

        // 3. 递归子树（文档序）。R5340：子元素 reset 的作用域收集到本层退出时再弹
        //（CSS2 §12.4 / css-lists-3 §counter-scoping：reset 作用域覆盖元素、后代
        // 与**后续兄弟**及其后代——counter-hebrew-nested driving：#test 首 span 的
        // reset 须对全部后继兄弟 span 存活，否则嵌套 counters() 退化为单层）。
        let mut child_resets: Vec<String> = Vec::new();
        for child in &children {
            child_resets.extend(walk(doc, *child, styles, counters, ancestors, need_names, out, stacks));
        }

        // 4. ::after 快照（子树结束、作用域弹出前——本元素 reset 的作用域仍存活）。
        //    R3888：::after 自身的 counter 动作同 ::before 语义（快照前应用、快照后弹出）。
        if is_element
            && let Some((_, after_names)) = need_names.get(&id)
            && !after_names.is_empty()
        {
            let pseudo_actions = styles.get(&id).and_then(|st| st.after_pseudo.as_deref());
            let mut pushed: Vec<String> = Vec::new();
            if let Some(pseudo) = pseudo_actions {
                apply_counter_actions(
                    counters,
                    &pseudo.counter_reset,
                    &pseudo.counter_set,
                    &pseudo.counter_increment,
                    &mut pushed,
                    id,
                );
            }
            let mut snapshot: HashMap<String, i64> = HashMap::new();
            let mut stack_snapshot: HashMap<String, Vec<i64>> = HashMap::new();
            for name in after_names {
                if let Some(&(v, _)) = counters.get(name).and_then(|s| s.last()) {
                    snapshot.insert(name.clone(), v);
                }
                if let Some(stack) = counters.get(name) {
                    stack_snapshot.insert(name.clone(), stack.iter().map(|(v, _)| *v).collect());
                }
            }
            pop_counter_scopes_static(counters, &pushed);
            if let Some(entry) = out.get_mut(&id) {
                entry.1 = snapshot;
            } else if !snapshot.is_empty() {
                out.insert(id, (HashMap::new(), snapshot));
            }
            if let Some(entry) = stacks.get_mut(&id) {
                entry.1 = stack_snapshot;
            } else if !stack_snapshot.is_empty() {
                stacks.insert(id, (HashMap::new(), stack_snapshot));
            }
        }

        // 5. 弹出子元素层的作用域（R5340 前弹本元素自身——旧语义在元素子树结束即
        // 弹，reset 作用域不覆盖后续兄弟，与 CSS2 §12.4 相悖；本元素自身的作用域
        // 交由父层第 5 步弹出）。
        for name in child_resets {
            if let Some(stack) = counters.get_mut(&name) {
                stack.pop();
                if stack.is_empty() {
                    counters.remove(&name);
                }
            }
        }
        if is_element {
            ancestors.pop();
        }
        my_resets
    }

    let mut counters: HashMap<String, CounterScopeStack> = HashMap::new();
    let mut ancestors: Vec<NodeId> = Vec::new();
    let mut out: CounterValueMaps = HashMap::new();
    let mut stacks: CounterStackMaps = HashMap::new();
    // 根层 reset 作用域无父层可弹（模拟结束即废弃），返回值丢弃。
    let _ = walk(
        doc,
        doc.root(),
        styles,
        &mut counters,
        &mut ancestors,
        &need_names,
        &mut out,
        &mut stacks,
    );
    (out, stacks)
}

/// R3887：文档树序 counter 模拟输出——宿主元素 → (::before 时刻值表, ::after 时刻值表)。
/// R3891：新增整栈快照表（::before 时刻, ::after 时刻）供 counters() 嵌套 join。
pub(crate) type CounterValueMaps = HashMap<NodeId, (HashMap<String, i64>, HashMap<String, i64>)>;
pub(crate) type CounterStackMaps = HashMap<NodeId, (HashMap<String, Vec<i64>>, HashMap<String, Vec<i64>>)>;

/// R5237（CSS Content §content-property 多 item 序列）：content 复合序列的注入部件。
/// 序列顺序保真——`counter(c) url(i) " t"` 语义 = 图片夹在计数与文本之间。
#[derive(Debug, Clone)]
enum PseudoPart {
    /// 文本段（string/counter/counters/attr/引号字形累积）。
    Text(String),
    /// 图片段（序列内 url() 项，注入为 `<img>` 元素）。
    Image(String),
}

/// content 列表是否含 compound 项（url/attr/引号关键字——R5237 前解析 defer、
/// 整伪元素无生成内容的形态）。kill-switch 只对含此类项的列表回退旧行为。
fn list_has_compound_items(items: &[zero_css_parser::values::ContentListItem]) -> bool {
    items.iter().any(|i| {
        matches!(
            i,
            ContentListItem::Url(_)
                | ContentListItem::Attr(_)
                | ContentListItem::OpenQuote
                | ContentListItem::CloseQuote
                | ContentListItem::NoOpenQuote
                | ContentListItem::NoCloseQuote
        )
    })
}

/// quotes 值的第 depth 层引号字形（`close` 取闭引号）。CSS2 §12.4：超出对数重复
/// 最后一对（idx 钳制）；quotes:none → 空串（无字形）；auto → 典型英文弯引号对兜底。
fn quote_pair_glyph(
    quotes: &zero_style_system::property::types::QuotesComputedValue,
    depth: i32,
    close: bool,
) -> String {
    let pairs: &[(String, String)] = match quotes {
        zero_style_system::property::types::QuotesComputedValue::Pairs(p) => p,
        // quotes:none 时 open/close-quote 均无字形（CSS2 §12.4）。
        zero_style_system::property::types::QuotesComputedValue::None => return String::new(),
        // auto：无 UA quotes 表时的典型英文弯引号对兜底。
        zero_style_system::property::types::QuotesComputedValue::Auto => {
            &[("\u{201C}".to_string(), "\u{201D}".to_string())]
        }
    };
    if pairs.is_empty() {
        return String::new();
    }
    let idx = (depth.max(0) as usize).min(pairs.len() - 1);
    let (open, close_glyph) = &pairs[idx];
    if close { close_glyph.clone() } else { open.clone() }
}

/// R5237（CSS2 §12.4 generated content）：content 多 item 序列解析为注入部件。
/// 文本项（string/counter/counters/attr/open-quote/close-quote）累积为 `Text` 部件，
/// `url()` 项切断文本流产出一个 `Image` 部件。`quote_depth` 跨 ::before→::after
/// 传递（同元素引号嵌套层级）。返回 `None` = 整伪元素无生成内容（空 counter 文本
/// 中止，旧 List 臂同语义）。
fn resolve_list_parts(
    doc: &Document,
    host: NodeId,
    items: &[zero_css_parser::values::ContentListItem],
    pseudo_style: &ComputedStyle,
    is_before: bool,
    counter_value_maps: &CounterValueMaps,
    counter_stack_maps: &CounterStackMaps,
    counter_styles: &HashMap<String, zero_css_parser::ast::CounterStyleRule>,
    styles: &HashMap<NodeId, ComputedStyle>,
    quote_depth: &mut i32,
) -> Option<Vec<PseudoPart>> {
    let mut parts: Vec<PseudoPart> = Vec::new();
    let mut text = String::new();
    for item in items {
        match item {
            ContentListItem::Str(value) => text.push_str(value),
            ContentListItem::Counter { name, style } => {
                // R3887：与单 Counter 分支同源——树序模拟值优先，静态兜底。
                let value = counter_value_maps
                    .get(&host)
                    .and_then(|(b, a)| if is_before { b.get(name) } else { a.get(name) })
                    .copied()
                    .or_else(|| counter_value_before_paint_by_name(doc, host, name, styles));
                match pseudo_disclosure_counter_text(style, pseudo_style, counter_styles) {
                    Some(t) => text.push_str(&t),
                    None => {
                        if let Some(v) = value {
                            let t = crate::paint::painter::text::text_list::format_counter_text(
                                v,
                                style,
                                pseudo_style,
                                counter_styles,
                            );
                            if t.is_empty() {
                                return None;
                            }
                            text.push_str(&t);
                        }
                    }
                }
            }
            // R3891：counters() 整栈快照由外到内 join（单 Counters 分支同源）。
            ContentListItem::Counters { name, separator, style } => {
                let stack = counter_stack_maps
                    .get(&host)
                    .and_then(|(b, a)| if is_before { b.get(name) } else { a.get(name) })
                    .cloned()
                    .unwrap_or_else(|| vec![0]);
                for (i, v) in stack.iter().enumerate() {
                    if i > 0 {
                        text.push_str(separator);
                    }
                    match pseudo_disclosure_counter_text(style, pseudo_style, counter_styles) {
                        Some(t) => text.push_str(&t),
                        None => {
                            let t = crate::paint::painter::text::text_list::format_counter_text(
                                *v,
                                style,
                                pseudo_style,
                                counter_styles,
                            );
                            if t.is_empty() {
                                return None;
                            }
                            text.push_str(&t);
                        }
                    }
                }
            }
            ContentListItem::Url(url) => {
                if !text.is_empty() {
                    parts.push(PseudoPart::Text(std::mem::take(&mut text)));
                }
                parts.push(PseudoPart::Image(url.clone()));
            }
            ContentListItem::Attr(name) => {
                // attr() 缺属性 → 空串（CSS Values §attr()：序列中段缺属性只空缺该段，
                // 不整体不注入——与单 item 分支的 None-不注入语义不同）。
                if let Some(v) = doc.get(host).and_then(|n| match &n.kind {
                    zero_dom::NodeKind::Element(elem) => elem.get_attribute(name),
                    _ => None,
                }) {
                    text.push_str(&v);
                }
            }
            // CSS2 §12.4：open-quote 产出 quotes[depth] 开引号后深度 +1；close-quote
            // 深度已 0 时无字形，否则深度 -1 后产出匹配闭引号；no-open/no-close 只移
            // 深度不产出。
            ContentListItem::OpenQuote => {
                text.push_str(&quote_pair_glyph(&pseudo_style.quotes, *quote_depth, false));
                *quote_depth += 1;
            }
            ContentListItem::CloseQuote => {
                if *quote_depth > 0 {
                    *quote_depth -= 1;
                    text.push_str(&quote_pair_glyph(&pseudo_style.quotes, *quote_depth, true));
                }
            }
            ContentListItem::NoOpenQuote => *quote_depth += 1,
            ContentListItem::NoCloseQuote => *quote_depth = (*quote_depth - 1).max(0),
        }
    }
    if !text.is_empty() {
        parts.push(PseudoPart::Text(text));
    }
    Some(parts)
}

pub(crate) fn inject_pseudo_text_nodes(
    doc: &mut Document,
    styles: &mut HashMap<NodeId, ComputedStyle>,
    stylesheets: &[Stylesheet],
) {
    // 阶段 3（视图槽重建热路径）：伪元素面缺席快路径——styles 无任何
    // ::before/::after 条目时整个注入面为 no-op（counter 模拟 + 规则扫描实测
    // ~10ms/次 × 16 次/装载窗 = ~165ms），谓词 O(styles) 单遍廉价判定。
    // https://drafts.csswg.org/css-content-3/#content-property
    let has_pseudo_face = styles
        .values()
        .any(|st| st.before_pseudo.is_some() || st.after_pseudo.is_some());
    if !has_pseudo_face {
        return;
    }
    use zero_css_parser::ast::Rule;
    use zero_css_parser::values::{DisplayValue, FloatValue, PositionValue};
    use zero_style_system::property::types::ContentComputedValue;

    let mut counter_styles: HashMap<String, zero_css_parser::ast::CounterStyleRule> = HashMap::new();
    for rule in stylesheets.iter().flat_map(|sheet| sheet.rules.iter()) {
        if let Rule::CounterStyle(counter_style) = rule {
            counter_styles
                .entry(counter_style.name.clone())
                .or_insert_with(|| counter_style.clone());
        }
    }

    // R3887：全文档树序 counter 模拟——为 increment 语境的伪元素求真值（兄弟累计、
    // 同元素 reset+increment 组合均精确；与 paint 期 update_counters 同构）。
    let (counter_value_maps, counter_stack_maps) = simulate_document_counters(doc, styles);

    // 先收集待注入项，避免在遍历 styles 时变更它。
    // (parent, is_before, text, pseudo_style)
    let mut pending: Vec<(NodeId, bool, String, ComputedStyle)> = Vec::new();
    // R1988：content:url() 图片 content（parent, is_before, url, pseudo_style）——注入 `<img>`
    // 元素，图片已由 extract_css_image_urls 抓取+缓存，build_layout_tree 按替换元素处理。
    let mut pending_img: Vec<(NodeId, bool, String, ComputedStyle)> = Vec::new();
    // R5237：复合 content 含 url() 部件（parent, is_before, parts, pseudo_style）——注入
    // zw-pseudo 盒并按序列顺序挂 text/img 子节点（两级结构镜像 R3806）。
    let mut pending_mixed: Vec<(NodeId, bool, Vec<PseudoPart>, ComputedStyle)> = Vec::new();
    // R5237 kill-switch：ZW_PSEUDO_COMPOUND_CONTENT=0 时含 compound 项（url/attr/引号
    // 关键字）的 content 列表回退旧 defer（整伪元素无生成内容）。
    let compound_content_enabled = std::env::var("ZW_PSEUDO_COMPOUND_CONTENT").as_deref() != Ok("0");
    for (&nid, st) in styles.iter() {
        // 解析伪元素 content 的文本：String 直接用；attr(name) 读宿主元素（nid）的
        // 属性值（CSS generated content 的 attr() 函数，如 `content: attr(bgcolor)`
        // 显示属性值）；counter()/counters() 在布局前注入为文本，使 ::before/::after
        // 的 measured width 与绘制一致。
        let resolve_text =
            |content: &ContentComputedValue, pseudo_style: &ComputedStyle, is_before: bool| -> Option<String> {
                match content {
                    ContentComputedValue::String(s) => Some(s.clone()),
                    ContentComputedValue::Attr(name) => doc.get(nid).and_then(|n| match &n.kind {
                        zero_dom::NodeKind::Element(elem) => elem.get_attribute(name).as_deref().map(str::to_string),
                        _ => None,
                    }),
                    // R3884：通用 counter 表示（与 paint 侧 format_counter_text 同源）。
                    // 此前仅 disclosure 特例，其余 counter-style 的 ::before/::after 全部
                    // 无文本（content-004 驱动）。
                    // R3887：值优先取全文档树序模拟快照（兄弟累计/同元素组合全精确）；
                    // 模拟无值（无任何 counter 动作涉该名）→ 隐式初值 0（CSS Lists §counter）；
                    // R3885 的 counter_value_before_paint（逐元素启发式）仅作模拟缺席时的
                    // 静态兜底。
                    ContentComputedValue::Counter { name, style } => {
                        let value = counter_value_maps
                            .get(&nid)
                            .and_then(|(b, a)| if is_before { b.get(name) } else { a.get(name) })
                            .copied()
                            .or_else(|| counter_value_before_paint_by_name(doc, nid, name, styles));
                        match value {
                            Some(v) => {
                                let text = crate::paint::painter::text::text_list::format_counter_text(
                                    v,
                                    style,
                                    pseudo_style,
                                    &counter_styles,
                                );
                                (!text.is_empty()).then_some(text)
                            }
                            None => pseudo_disclosure_counter_text(style, pseudo_style, &counter_styles),
                        }
                    }
                    // R3891：counters(name, sep[, style])——嵌套作用域由外到内逐层表示后
                    // 用 sep 连接（CSS Lists §counters）。值取树序模拟的整栈快照；空栈 =
                    // 计数器未声明 → 按隐式 0 单层表示（counter(name) 等价单层语义）。
                    ContentComputedValue::Counters { name, separator, style } => {
                        let stack = counter_stack_maps
                            .get(&nid)
                            .and_then(|(b, a)| if is_before { b.get(name) } else { a.get(name) })
                            .cloned()
                            .unwrap_or_else(|| vec![0]);
                        let mut text = String::new();
                        for (i, v) in stack.iter().enumerate() {
                            if i > 0 {
                                text.push_str(separator);
                            }
                            text.push_str(&crate::paint::painter::text::text_list::format_counter_text(
                                *v,
                                style,
                                pseudo_style,
                                &counter_styles,
                            ));
                        }
                        (!text.is_empty()).then_some(text)
                    }
                    // R5237：List 多 item 序列不再在此解析——统一交由下方 resolve_parts /
                    // resolve_list_parts（compound 项 url/attr/quote 与按序拆部件通道）。
                    _ => None,
                }
            };
        // R1988：content:url() → 图片 url。R5022：filter() 图像函数剥壳取内层 url。
        let resolve_url = |content: &ContentComputedValue| -> Option<String> {
            match content.inner() {
                ContentComputedValue::Url(u) => Some(u.clone()),
                _ => None,
            }
        };
        // R5237：content 多 item 序列 → 部件列表。含 Image 部件走 pending_mixed（zw-pseudo
        // 盒 + 按序 text/img 子）；纯文本部件 join 后走既有 pending 文本通道（单值路径
        // 行为不变）。CSS2 §12.4：引号嵌套深度跨同元素 ::before→::after 传递。
        let mut quote_depth = 0i32;
        let mut resolve_parts = |content: &ContentComputedValue,
                                 pseudo_style: &ComputedStyle,
                                 is_before: bool|
         -> Option<Vec<PseudoPart>> {
            match content {
                ContentComputedValue::List(items) => {
                    if list_has_compound_items(items) && !compound_content_enabled {
                        None
                    } else {
                        resolve_list_parts(
                            doc,
                            nid,
                            items,
                            pseudo_style,
                            is_before,
                            &counter_value_maps,
                            &counter_stack_maps,
                            &counter_styles,
                            styles,
                            &mut quote_depth,
                        )
                    }
                }
                _ => resolve_text(content, pseudo_style, is_before).map(|t| vec![PseudoPart::Text(t)]),
            }
        };
        if let Some(b) = st.before_pseudo.as_ref() {
            match resolve_parts(&b.content, b, true) {
                Some(parts) if parts.iter().any(|p| matches!(p, PseudoPart::Image(_))) => {
                    pending_mixed.push((nid, true, parts, (**b).clone()));
                }
                Some(parts) => {
                    let text = parts
                        .into_iter()
                        .map(|p| match p {
                            PseudoPart::Text(t) => t,
                            PseudoPart::Image(_) => String::new(),
                        })
                        .collect::<String>();
                    pending.push((nid, true, text, (**b).clone()));
                }
                None => {
                    if let Some(u) = resolve_url(&b.content) {
                        pending_img.push((nid, true, u, (**b).clone()));
                    }
                }
            }
        }
        if let Some(a) = st.after_pseudo.as_ref() {
            match resolve_parts(&a.content, a, false) {
                Some(parts) if parts.iter().any(|p| matches!(p, PseudoPart::Image(_))) => {
                    pending_mixed.push((nid, false, parts, (**a).clone()));
                }
                Some(parts) => {
                    let text = parts
                        .into_iter()
                        .map(|p| match p {
                            PseudoPart::Text(t) => t,
                            PseudoPart::Image(_) => String::new(),
                        })
                        .collect::<String>();
                    pending.push((nid, false, text, (**a).clone()));
                }
                None => {
                    if let Some(u) = resolve_url(&a.content) {
                        pending_img.push((nid, false, u, (**a).clone()));
                    }
                }
            }
        }
    }

    for (parent, is_before, text, mut pseudo_style) in pending {
        // content 字段对文本节点测量无意义（测量读 doc 文本）；清为 Normal 防止下游
        // 把合成文本节点误当伪元素再处理。
        pseudo_style.content = ContentComputedValue::Normal;
        // R1307：需要独立盒的伪元素（position != static / float != none / display != inline）
        // 且 content 为空（content:""）→ 创建 ELEMENT 节点（zw-pseudo），让 build_layout_tree
        // 产出正确的 positioned/floated/block 盒。旧 text-node 注入只把 content 作 inline 文本
        // 渲染，忽略伪元素上的 position/float/display/width/height（before-after-positioned-
        // 002/003/004：content:"" + position:fixed/absolute/relative + width/height → 应是
        // 50×100 盒而非空 inline 文本）。非空 content 或 inline-static 伪元素仍走 text-node
        // 路径（保留 102 通过的 generated-content 案 + 不触 content-list 多 token，避 R554
        // net-negative）。kill-switch ZW_PSEUDO_BOX=0。
        // R3928：块级伪元素（display != inline）即使 content 非空也要独立盒——文本节点
        // 路径只绘字形，伪元素上的 background/border/padding 全部丢失（css-backgrounds
        // background-color-body-propagation-010 / -root-propagation-003：`body::before
        // { content: "…"; display: block; background-color: green }` 应渲染绿底文本带）。
        // 收窄门控（A/B 实证）：仅「块级 + 有装饰」（背景色非透明 / 背景图 / 边框）走
        // element 路径——无装饰的块级伪元素保持旧文本路径（装饰缺席时盒化无收益；
        // R4581 定谳：当时归因的「行内上下文布局发散」实为掩蔽 unmask，见下方第三臂）。
        let has_decoration = !matches!(
            pseudo_style.background_color,
            zero_css_parser::values::ColorValue::Transparent
        ) || !pseudo_style.background_image.is_empty()
            || pseudo_style.border_top_style != zero_style_system::property::types::BorderStyleValue::None
            || pseudo_style.border_bottom_style != zero_style_system::property::types::BorderStyleValue::None
            || pseudo_style.border_left_style != zero_style_system::property::types::BorderStyleValue::None
            || pseudo_style.border_right_style != zero_style_system::property::types::BorderStyleValue::None;
        // 门控再收窄（两轮 A/B 实证）：块级+装饰的 element 化仅对 html/body 宿主伪元素启用
        //——本轮 driving 案正是 CSS Backgrounds §special-backgrounds 的 root/body 伪元素
        // 背景（canvas 传播交互域）。通用放开会改变 query-style-color（div::before）与
        // ruby-inlinize（ruby::before）的行内上下文布局，双页自比对发散（-2 实证）。
        // R4581（归因轮→通用化落地）：R3928 时 -2 的真因经定向探针定谳——两净负页均为
        // **掩蔽 unmask** 而非盒化回归：① query-style-color 翻红 = `@container style()`
        // 条件无 AST 变体（ContainerCondition 仅 Size/InlineSize）无法求值 → test 页 base
        // red 残留 vs ref 硬编码绿；element 化把盒真画出后色彩分歧暴露（71.97% 纯色彩域，
        // 双侧 grid 几何逐像素同构——R4575「grid track 重排」疑点证伪）。② ruby-inlinize-
        // blocks-005 翻红 = css-ruby-1 §anon-gen-inlinize 未实现（Chrome 把 ruby 内块级盒
        // inlinize 与 ref 的 inline-block 同形）+ **inline 宿主的 inline-level 伪元素盒在
        // 下游被丢弃**（既有缺口：span/ruby 宿主 + inline-block 伪元素退 text-node，与
        // R3928 无关）→ test（block 盒化生效断行）vs ref（inline-block 落 text-node 裸
        // 字形）不对称。今日树无排除 probe A/B = +2 绿（before-as-flex-container /
        // content-171）/ -2 红 = 实净 0；ruby 族宿主排除后 = +2/-1 净 +1。排除理由：
        // inlinize 语义落地前 ruby 上下文内块级盒化语义错误（test 块盒 vs ref text-node
        // 不对称），维持双侧 text-node 掩蔽 pass，随 ruby inlinize 专项重开。
        let parent_is_ruby_family = doc.get(parent).is_some_and(|n| match &n.kind {
            zero_dom::NodeKind::Element(elem) => {
                matches!(
                    elem.local_name().to_ascii_lowercase().as_str(),
                    "ruby" | "rb" | "rt" | "rbc" | "rtc"
                )
            }
            _ => false,
        });
        // R4571：whitespace-only content（如 content:" "）按 CSS Text 白空间处理折叠为无
        // 内容——盒化判定与 content:"" 同型（块内可折叠空白无行盒）。旧门 `text.is_empty()`
        // 把空格当真文本 → positioned/block 伪元素落 text-node 路径，盒装饰（背景/边框/
        // 尺寸/定位）全丢（driving: corner-shape-inset-shadow ref 页 ::before/::after 均
        // content:" "+display:block+position:absolute → ref 整页空白）。whitespace 文本
        // 不落 zw-pseudo 子节点（Chrome 同语义：空盒高度由装饰/样式决定）。
        // https://drafts.csswg.org/css-text-3/#white-space-processing
        let text_blank = text.trim().is_empty();
        // R4572：out-of-flow（positioned/float）+ 有装饰（背景/边框）→ element 盒化（含
        // 真文本子节点）。旧门对非空文本伪元素一律落 text-node 路径 → 盒装饰全丢（只有
        // 字形）。与 R3928 净负先例（R4581 定谳 = 掩蔽 unmask 非盒化回归，见上方第三臂
        // 注释）的本质区别：positioned/float 伪元素**脱离流内布局**，盒化不影响宿主
        // 行内格式化上下文。static 域 R4581 起通用化（块级+装饰），ruby 族宿主排除。
        let out_of_flow = pseudo_style.position != PositionValue::Static || pseudo_style.float != FloatValue::None;
        let needs_box = std::env::var("ZW_PSEUDO_BOX").as_deref() != Ok("0")
            && ((text_blank && (out_of_flow || pseudo_style.display != DisplayValue::Inline))
                || (out_of_flow && has_decoration)
                // R5166（css-text-3 line-breaking-019 组 ①）：**positioned**（absolute/fixed）
                // + 非空文本伪元素 element 盒化——旧门落 text-node 路径，positioned 伪文本被
                // 当宿主流内文本渲染（019 ::before/::after 渲进 <b> 行内流，test ≠ ref 根因
                // 之一）。R4572 同论证：positioned 伪元素脱离流内布局，盒化不扰动宿主 IFC；
                // 盒化后走 OofAnchor 行内静态位锚定（layout-engine abspos pass）。**float 不
                // 入此臂**——float 伪文本的 text-node 近似路径已被 corpus 锁定（floats-114
                // `.c:after{float:left}` ON 0.0216 翻红实证），盒化语义随 float 专项重开。
                // ruby 族宿主排除同臂 3（inlinize 未落地）。kill-switch
                // `ZW_PSEUDO_OOF_TEXT_BOX=0` 回退。
                || (pseudo_style.position != PositionValue::Static
                    && !text_blank
                    && !parent_is_ruby_family
                    && std::env::var("ZW_PSEUDO_OOF_TEXT_BOX").as_deref() != Ok("0"))
                || (pseudo_style.display != DisplayValue::Inline && has_decoration && !parent_is_ruby_family)
                // R5238（CSS2 §12.1）：inline-static 伪元素带装饰（背景/边框）+ 真文本
                // → element 盒化。text-node 路径只绘字形——伪元素自身的 background/
                // color/white-space 挂在文本节点条目上，flatten 归因 owner 后背景无处
                // 落地、color/white-space 读 owner 继承（content-174：inline span 宿主
                // ::before 绿底白字 nowrap 单行全丢，✗1.72%）。盒化后伪元素=真实 inline
                // 元素，装饰与行内语义走既有元素路径（ref 文档即 <div display:inline>
                // 直书同形态）。ruby 族排除同 R3928 臂（inlinize 未落地）。kill-switch
                // ZW_PSEUDO_INLINE_DECORATED_BOX=0。
                || (pseudo_style.display == DisplayValue::Inline
                    && has_decoration
                    && !text_blank
                    && !parent_is_ruby_family
                    && std::env::var("ZW_PSEUDO_INLINE_DECORATED_BOX").as_deref() != Ok("0"))
                // R5295（CSS2 §9.2.1 / css-pseudo-4）：inline-block 伪元素 + 真文本
                // → element 盒化（不要求装饰）。atomic inline 是有自身盒模型的原子盒，
                // text-node 路径结构上容不下 display/width/height——c547-indent-001 ref
                // `p.eight:before { display: inline-block; width: 50% }` 无装饰落
                // text-node，shrink-to-fit 文本宽（~162px）冒充 392px 盒，首行缩进
                // 全错（style-system 侧伪样式本就正确，纯此处门控缺口）。块级
                // （display:block 等）无装饰臂仍维持 R3928 保守门（盒化收益域未证）；
                // ruby 族宿主排除同上。kill-switch ZW_PSEUDO_INLINEBLOCK_TEXT_BOX=0。
                || (pseudo_style.display == DisplayValue::InlineBlock
                    && !text_blank
                    && !parent_is_ruby_family
                    && std::env::var("ZW_PSEUDO_INLINEBLOCK_TEXT_BOX").as_deref() != Ok("0")));
        let new_id = if needs_box {
            let el = doc.create_element("zw-pseudo");
            // 合成节点打标记（serialization 排除面，见 NodeData::synthetic——zinc
            // 定谳的序列化泄漏第三分量）。
            doc.get_mut(el).expect("just-created node").synthetic = true;
            // 刀109' Face D（wptfyi-dom，click-on-absolute-pseudo）：替身携伪类名——
            // runner 指针扫描命中替身时按宿主重定目标并透传伪类名给 shim
            // pseudoTarget 槽（合成节点不进序列化，属性不泄漏）。
            doc.set_attribute(el, "data-zw-pseudo", if is_before { "::before" } else { "::after" });
            if !text_blank {
                let text_id = doc.create_text_node(&text);
                doc.get_mut(text_id).expect("just-created node").synthetic = true;
                let _ = doc.append_child(el, text_id);
            }
            el
        } else {
            let text_id = doc.create_text_node(&text);
            doc.get_mut(text_id).expect("just-created node").synthetic = true;
            text_id
        };
        styles.insert(new_id, pseudo_style);
        let inserted = if is_before {
            // before：插为首个子节点（content 渲染在元素内容之前）。
            match doc.get(parent).and_then(|n| n.children.first().copied()) {
                Some(fc) => doc.insert_before(parent, new_id, fc).is_ok(),
                None => doc.append_child(parent, new_id).is_ok(),
            }
        } else {
            doc.append_child(parent, new_id).is_ok()
        };
        if !inserted {
            // 插入失败（如 parent 不存在）则回滚 styles 条目，避免悬空引用。
            styles.remove(&new_id);
        }
    }

    // R1988：content:url() → 注入 `<img src=url>` 元素。图片已由 extract_css_image_urls
    //（property-agnostic 扫所有 url()）在 fetch_image_subresources 抓取+解码+缓存（image_sizes
    // 含其固有尺寸，image_cache 含像素）。build_layout_tree 把 `<img>` 当替换元素按 image_sizes
    // 定尺寸，painter 渲染缓存图。伪元素 content:url()（如 `::before { content: url(icon.png) }`）
    // 渲染为 inline 替换图片。
    for (parent, is_before, url, mut pseudo_style) in pending_img {
        pseudo_style.content = ContentComputedValue::Normal;
        // R3806：伪元素带盒语义（border/padding/position/float/display != inline）时，注入
        // 「zw-pseudo 盒（持伪元素样式）> <img>（干净 inline 样式）」两级结构——镜像
        // `pseudo-element-inline-box` ref 的 `<span border><img></span>`：边框属伪元素盒，
        // 图片是其内容。旧实现把伪元素样式（含 border）clone 到 <img> 上，图片与边框
        // 结构错位（+Url gate 打开后该族 3% 失配实证）。
        let has_box_semantics = pseudo_style.position != PositionValue::Static
            || pseudo_style.float != FloatValue::None
            || pseudo_style.display != DisplayValue::Inline
            || pseudo_style.border_top_style != zero_style_system::property::types::BorderStyleValue::None
            || pseudo_style.border_right_style != zero_style_system::property::types::BorderStyleValue::None
            || pseudo_style.border_bottom_style != zero_style_system::property::types::BorderStyleValue::None
            || pseudo_style.border_left_style != zero_style_system::property::types::BorderStyleValue::None;
        let img_id = doc.create_element("img");
        doc.get_mut(img_id).expect("just-created node").synthetic = true;
        doc.set_attribute(img_id, "src", &url);
        let insert_target = if has_box_semantics {
            let box_id = doc.create_element("zw-pseudo");
            doc.get_mut(box_id).expect("just-created node").synthetic = true;
            // 刀109' Face D：伪类名印记（runner 指针重定目标透传面，同上文）。
            doc.set_attribute(box_id, "data-zw-pseudo", if is_before { "::before" } else { "::after" });
            let pseudo_zoom = pseudo_style.effective_zoom;
            styles.insert(box_id, pseudo_style);
            // img 自身干净替换元素样式（UA img 语义：InlineBlock；border/padding/margin 归零，
            // 边框属外层伪元素盒）——尺寸由 image_sizes 固有注入（build_img_intrinsic_all）。
            let mut img_style = zero_style_system::ComputedStyle::default();
            img_style.display = DisplayValue::InlineBlock;
            img_style.effective_zoom = pseudo_zoom;
            styles.insert(img_id, img_style);
            box_id
        } else {
            styles.insert(img_id, pseudo_style);
            img_id
        };
        if let Some(st) = styles.get_mut(&insert_target) {
            st.content = ContentComputedValue::Normal;
        }
        let inserted = if is_before {
            match doc.get(parent).and_then(|n| n.children.first().copied()) {
                Some(fc) => doc.insert_before(parent, insert_target, fc).is_ok(),
                None => doc.append_child(parent, insert_target).is_ok(),
            }
        } else {
            doc.append_child(parent, insert_target).is_ok()
        };
        if !inserted {
            styles.remove(&img_id);
        } else if insert_target != img_id {
            // img 是 zw-pseudo 的子节点：append（insert_before 仅在 is_before 定 pseudo 位置时相关）
            let _ = doc.append_child(insert_target, img_id);
        }
    }

    // R5237：复合 content 含 url() 部件 → zw-pseudo 盒（持伪元素样式，content 清 Normal）
    // + 按序列顺序挂 text/img 子节点。两级结构镜像 R3806：盒语义（border/padding/定位）
    // 属伪元素盒，子内容持干净样式；序列顺序保真——`counter(c) url(i) " t"` 语义 =
    // 图片夹在计数与文本之间。
    for (parent, is_before, parts, mut pseudo_style) in pending_mixed {
        pseudo_style.content = ContentComputedValue::Normal;
        let box_id = doc.create_element("zw-pseudo");
        doc.get_mut(box_id).expect("just-created node").synthetic = true;
        // 刀109' Face D：伪类名印记（runner 指针重定目标透传面，同上文）。
        doc.set_attribute(box_id, "data-zw-pseudo", if is_before { "::before" } else { "::after" });
        let pseudo_zoom = pseudo_style.effective_zoom;
        styles.insert(box_id, pseudo_style);
        let mut child_ids: Vec<NodeId> = Vec::new();
        for part in parts {
            let child_id = match part {
                PseudoPart::Text(text) => {
                    let text_id = doc.create_text_node(&text);
                    doc.get_mut(text_id).expect("just-created node").synthetic = true;
                    text_id
                }
                PseudoPart::Image(url) => {
                    let img_id = doc.create_element("img");
                    doc.get_mut(img_id).expect("just-created node").synthetic = true;
                    doc.set_attribute(img_id, "src", &url);
                    // img 自身干净替换元素样式（R3806 同口径），尺寸由 image_sizes 固有注入。
                    let mut img_style = zero_style_system::ComputedStyle::default();
                    img_style.display = DisplayValue::InlineBlock;
                    img_style.effective_zoom = pseudo_zoom;
                    styles.insert(img_id, img_style);
                    img_id
                }
            };
            child_ids.push(child_id);
            let _ = doc.append_child(box_id, child_id);
        }
        let inserted = if is_before {
            match doc.get(parent).and_then(|n| n.children.first().copied()) {
                Some(fc) => doc.insert_before(parent, box_id, fc).is_ok(),
                None => doc.append_child(parent, box_id).is_ok(),
            }
        } else {
            doc.append_child(parent, box_id).is_ok()
        };
        if !inserted {
            // 插入失败（如 parent 不存在）则回滚盒与子节点的 styles 条目。
            styles.remove(&box_id);
            for cid in child_ids {
                styles.remove(&cid);
            }
        }
    }
}

/// B-1/K4b fresh 臂伪元素替身样式回 graft：`incremental_paint` 的 compute_styles
/// 全量重级联覆盖 styles 整表，`inject_pseudo_text_nodes` 为合成替身节点写入的
/// 条目随之丢失——替身回落默认 inline，caret（content:""+inline-block 0×0 三角）
/// 不再参与布局，display:none 态 tooltip 替身内联化泄漏文本（zinc live19 fresh 臂
/// right 459×21 vs heal 483×29、btnGroup 50×24 vs 75×28 定谳；heal 臂经
/// render_after_deferred_batch → render_html 重注入无此缺口）。
///
/// 按 inject 的位置与样式契约只读回插（doc 不可变，替身节点已存在无需重建）：
/// 宿主 recomputed `before_pseudo`/`after_pseudo` 每次级联都重算（内容与样式随当前
/// 级联最新，viewport 媒体查询重解后仍正确）；宿主首子 synthetic = ::before 替身、
/// 尾子 synthetic = ::after 替身（inject 的插入位置契约；解析所得原文档节点从不带
/// synthetic 标记），按注入臂同构回插样式——文本节点/zw-pseudo 盒/img 直挂条目持
/// 伪样式（content 清 Normal 同 inject 口径），zw-pseudo 内层 img（R3806/R5237 两级
/// 结构）持干净替换元素样式（default + InlineBlock），盒内文本子无条目同 inject。
///
/// 内容漂移边界：本路径只适配「替身结构已在、伪元素内容集合不变」的增量 repaint
/// （viewport 变化等）；内容变化（伪元素新增/消失）由 band/drain 路径经 render_html
/// 全量重注入兜底（async_load drift 检测），此处对「fresh 已无 pseudo 而替身仍在」
/// 不 graft 也不移除节点（替身回落默认样式，等 band 重渲染收敛）。
fn regraft_pseudo_standin_styles(doc: &Document, styles: &mut HashMap<NodeId, ComputedStyle>) {
    use zero_css_parser::values::DisplayValue;
    use zero_style_system::property::types::ContentComputedValue;

    // （替身, 样式）先收集后写——styles 迭代借用与插入互斥。
    let mut pending: Vec<(NodeId, ComputedStyle)> = Vec::new();
    for (&nid, st) in styles.iter() {
        let (before, after) = (st.before_pseudo.as_ref(), st.after_pseudo.as_ref());
        if before.is_none() && after.is_none() {
            continue;
        }
        let Some(node) = doc.get(nid) else {
            continue;
        };
        if node.children.is_empty() {
            continue;
        }
        let targets = [
            (before, node.children.first().copied()),
            (after, node.children.last().copied()),
        ];
        for (pseudo_style, target) in targets {
            let Some(pseudo) = pseudo_style else {
                continue;
            };
            let Some(tid) = target else {
                continue;
            };
            let Some(tnode) = doc.get(tid) else {
                continue;
            };
            if !tnode.synthetic {
                continue;
            }
            let mut style = (**pseudo).clone();
            // content 字段对替身自身测量/绘制无意义（文本读 doc 文本；下游不得把
            // 替身再当伪元素处理）——与 inject 同口径清 Normal。
            style.content = ContentComputedValue::Normal;
            pending.push((tid, style));
            if let zero_dom::NodeKind::Element(el) = &tnode.kind
                && el.local_name().eq_ignore_ascii_case("zw-pseudo")
            {
                // 盒语义注入臂的内层 img（R3806 img 臂 / R5237 mixed 臂）：干净
                // 替换元素样式，尺寸由 image_sizes 固有注入。
                for &cid in &tnode.children {
                    let Some(cnode) = doc.get(cid) else {
                        continue;
                    };
                    if let zero_dom::NodeKind::Element(ce) = &cnode.kind
                        && ce.local_name().eq_ignore_ascii_case("img")
                    {
                        let mut img_style = zero_style_system::ComputedStyle::default();
                        img_style.display = DisplayValue::InlineBlock;
                        pending.push((cid, img_style));
                    }
                }
            }
        }
    }
    for (id, style) in pending {
        styles.insert(id, style);
    }
}

fn pseudo_disclosure_counter_text(
    counter_style: &Option<String>,
    style: &ComputedStyle,
    registry: &HashMap<String, zero_css_parser::ast::CounterStyleRule>,
) -> Option<String> {
    let name = counter_style.as_deref()?;
    let resolved = resolve_disclosure_counter_name(name, registry, 0)?;
    Some(disclosure_counter_symbol(resolved == "disclosure-open", style).to_string())
}

fn resolve_disclosure_counter_name<'a>(
    name: &'a str,
    registry: &'a HashMap<String, zero_css_parser::ast::CounterStyleRule>,
    depth: usize,
) -> Option<&'a str> {
    if depth > 16 {
        return None;
    }
    match name {
        "disclosure-open" | "disclosure-closed" => Some(name),
        _ => match &registry.get(name)?.system {
            zero_css_parser::ast::CounterSystem::Extends(base) => {
                resolve_disclosure_counter_name(base, registry, depth + 1)
            }
            _ => None,
        },
    }
}

/// https://drafts.csswg.org/css-counter-styles-3/#disclosure-open
fn disclosure_counter_symbol(open: bool, style: &ComputedStyle) -> &'static str {
    use zero_style_system::{DirectionValue, WritingModeValue};
    if open {
        return match style.writing_mode {
            WritingModeValue::VerticalRl => "◂",
            WritingModeValue::VerticalLr => "▸",
            WritingModeValue::HorizontalTb => "▾",
        };
    }

    match (&style.writing_mode, &style.direction) {
        (WritingModeValue::HorizontalTb, DirectionValue::Rtl) => "◂",
        (WritingModeValue::VerticalLr | WritingModeValue::VerticalRl, DirectionValue::Rtl) => "▴",
        (WritingModeValue::VerticalLr | WritingModeValue::VerticalRl, DirectionValue::Ltr) => "▾",
        (WritingModeValue::HorizontalTb, DirectionValue::Ltr) => "▸",
    }
}

/// 收集样式表：外部 CSS 字符串 + 文档内 `<style>` 元素文本。
/// 从 font resolver 提取 generic 族（sans-serif 等）映射的字体 id 集合，
/// 供 ShapedAdvanceSource 区分「generic run 走 hmtx / author run 走 shaping」。
fn generic_font_ids_from_resolver(resolver: &HashMap<String, u32>) -> std::collections::HashSet<u32> {
    const GENERIC_FAMILIES: [&str; 6] = ["sans-serif", "serif", "monospace", "cursive", "fantasy", "system-ui"];
    resolver
        .iter()
        .filter(|(name, _)| {
            let family = name.split(':').next().unwrap_or(name);
            GENERIC_FAMILIES
                .iter()
                .any(|generic| family.eq_ignore_ascii_case(generic))
        })
        .map(|(_, &id)| id)
        .collect()
}

pub(crate) fn collect_stylesheets(doc: &Document, css: &str, viewport: (f64, f64)) -> Vec<Stylesheet> {
    // OPTIMIZATION: 主渲染线程多帧复用同一外部 CSS 文本的已解析 AST，免每帧 tokenize/parse；
    // 交由 memo 按精确 css 文本换版，混合 @mixin 情形由 collect 侧按预解析表适用门自行回退。
    let parsed = crate::js_dom_bridge::memoized_external_sheet(css);
    collect_stylesheets_with_parsed_external(doc, css, parsed, viewport)
}

/// 同 [`collect_stylesheets`]，但外部 `css` 表用调用方提供的已解析结果（`css` 非空
/// 且 `parsed_css` 为 `Some` 时跳过重复 parse）。js_dom_bridge 全量兜底路径每代重建
/// sheets（R5107）——按 css 文本记忆化解析后在注入，免每代 tokenize+parse 全量外部
/// CSS；`None` 时与 [`collect_stylesheets`] 逐位一致。`viewport` = `<style media>`
/// 门求值视口（g49：渲染管线传会话真视口；gCS 快照通道传 pending 视图布局视口）。
pub(crate) fn collect_stylesheets_with_parsed_external(
    doc: &Document,
    css: &str,
    parsed_css: Option<Stylesheet>,
    viewport: (f64, f64),
) -> Vec<Stylesheet> {
    // meta color-scheme 不在此合成根级声明（旧实现 R2285/R2286 注入最低优先级
    // `html { color-scheme: … }` stylesheet，已移除）：HTML §4.2.5.3 meta 只改文档
    // used-scheme，不改根元素 computed color-scheme（gCS 序列化须保持 "normal"），
    // 且 shadow tree 内 meta 不参与、无效 content 跳过——合成 decl 三者皆违背。
    // 现由 style-system `scan_document_color_scheme` 在 compute 入口统一扫描
    //（used-scheme fallback；author CSS 经元素级联自然覆盖文档 scheme）。
    let style_ids = doc.get_elements_by_tag_name("style");
    // s167：外链结构化条目在槽 → 文档序交错装配（link 在 `<style>` 之后的页，
    // 同特异度 link 规则后到后胜——blob 形态整体前置恒输给文档 `<style>`，s161
    // 外链槽位级联序 FIXME 的槽侧根）。条目集由 shim 覆盖门保证为全量；条目空
    // 回落 blob 前置形态（静态解析路径 / 未触发 recompute 的页逐位不变）。
    let entries = crate::js_dom_bridge::active_external_css_entries();
    // k131：两分支各产表文本序列（位次 = 聚合 order），adopted 汇总文本尾接后统一
    // 携文档级 `@mixin` 聚合逐表 parse——adopted 内 `@mixin` 定义参与跨表展开
    //（CSSOM author 源末位；判据页 mixin-shadow-dom host3 赖 adopted 定义聚合）。
    // memo 门 i==0 语义保持（交错分支无 blob 首表，不沿用 memo）。
    let (mut texts, pre_parsed) = if entries.is_empty() {
        (document_sheet_texts(doc, css, &style_ids, viewport), parsed_css)
    } else {
        (collect_interleaved_texts(doc, &entries, &style_ids, viewport), None)
    };
    // Constructable stylesheets（CSSOM）：`document.adoptedStyleSheets` /
    // `ShadowRoot.adoptedStyleSheets` 的汇总规则文本（进程级共享槽：js worker 经
    // `__zw_set_adopted_css` 写、本渲染线程读——R-t2qq 返修 D1；reftest harness 走
    // 线程局部 case 覆盖优先，见 computed_style_cache `ADOPTED_CSS_RENDER_OVERRIDE`）。
    // 级联序 = document sheets **之后**（CSSOM author
    // 源顺序，https://drafts.csswg.org/cssom/#dom-documentorshadowroot-adoptedstylesheets
    // ——document 表、adopted 表同属 author origin，adopted 按文档序尾接）。空串不产表
    //（无 adopted 语义逐位不变）。k131：并入聚合序列尾位携 defs parse（此前独立
    // 单表 parse——无聚合 defs，adopted 内 `@apply` 不展开）。
    let adopted_css = crate::js_dom_bridge::active_adopted_css();
    if !adopted_css.is_empty() {
        let order = texts.len() as u32;
        texts.push((order, adopted_css.to_string()));
    }
    parse_sheets_with_doc_mixins(texts, pre_parsed)
}

/// k131：文档面表文本序列（blob 外部 css 首表 + 各 `<style>` 文本，文档序位次 =
/// 聚合 order）——[`collect_stylesheets_with_parsed_external`] 第一分支与 shadow
/// 作用域收集 [`document_mixin_defs`] 共用单源（保证 defs 聚合与 document 面解析
/// 一致）。三门语义见 [`style_eligible_text`]。
fn document_sheet_texts(doc: &Document, css: &str, style_ids: &[NodeId], viewport: (f64, f64)) -> Vec<(u32, String)> {
    let mut texts: Vec<(u32, String)> = Vec::new();
    if !css.is_empty() {
        texts.push((0, css.to_string()));
    }
    for style_id in style_ids {
        if let Some(t) = style_eligible_text(doc, *style_id, viewport) {
            let order = texts.len() as u32;
            texts.push((order, t));
        }
    }
    texts
}

/// `<style>` sheet 装配三门（s160）＋文本提取（k116 拆分）：①type 门（精确匹配
/// `text/css`）、②media 门（不匹配 → 不入级联）、③disabled 内容属性门；过门后取
/// 文本（CDATA 剥除 + XML #PCDATA 实体解码，R4022）返回——调用方先以此聚合
/// 文档级 `@mixin`（`MixinDefs::collect`），再携聚合逐表
/// `parse_stylesheet_with_mixins`。三门语义逐字节不变。
fn style_eligible_text(doc: &Document, style_id: NodeId, viewport: (f64, f64)) -> Option<String> {
    // ⓪ s413（html-semantics M2）：声明式 CSS module parse 期身份标记——宿主载入期
    // 对 type=module style 元素插入（webview prepare_declarative_style_modules）。
    // tentative 提案：元素 kind 在 parse 期固定——后续移除 type/specifier、移除重插
    // 均不使元素转回普通 style（style-element-fixed 四「kind 固定」子测钉面；标记
    // 以属性载体随序列化快照跨 mutation 重 parse 存活——本引擎突变渲染路径重 parse
    // html 快照、NodeId 标记不跨代）。
    // https://github.com/MicrosoftEdge/MSEdgeExplainers/blob/main/ShadowDOM/explainer.md
    if doc.get_attribute(style_id, "data-zw-declmod").is_some() {
        return None;
    }
    // ① style-eligible（type 门）：type 属性存在且非空且非 ASCII 大小写不敏感
    // `text/css` → sheet 未创建（规则不入级联）。spec 精确匹配（无 trimming、无
    // parameters）——WPT style_type_html 钉："" 应用、TEXT/CsS 应用、" text/css " /
    // "text/css; charset=utf-8" 不应用。
    // https://html.spec.whatwg.org/multipage/semantics.html#update-a-style-block
    if let Some(t) = doc.get_attribute(style_id, "type")
        && !t.is_empty()
        && !t.eq_ignore_ascii_case("text/css")
    {
        return None;
    }
    // ② media 门：media 属性存在且非空 → 按媒体查询列表对 screen 环境求值，全不
    // 匹配 → sheet 已创建（仍入 document.styleSheets）但**不应用**（级联排除）。
    // cssom：sheet 注册与 media 匹配无关（style_non_matching_media「media=unknown
    // 长度 1」钉 shim 注册面不过滤），应用才查 media。
    // g49：求值视口由调用方传入（渲染管线 = 会话真视口；gCS 快照通道 = pending
    // 视图布局视口，未接线回落 1280×800）——此前恒 1280×800 硬编码，runner
    // 800×600 下宽度条件媒体查询系统性错判。
    // https://drafts.csswg.org/cssom/#dom-stylesheet-media
    // https://drafts.csswg.org/mediaqueries/#evaluating
    if let Some(m) = doc.get_attribute(style_id, "media") {
        let m = m.trim();
        if !m.is_empty() {
            let ctx = zero_css_parser::media_query::MediaContext::new(viewport.0, viewport.1);
            let matches = zero_css_parser::media_query::parse_media_query(m).is_some_and(|qs| {
                qs.iter()
                    .any(|q| zero_css_parser::media_query::evaluate_media_query(q, &ctx))
            });
            if !matches {
                return None;
            }
        }
    }
    // ③ disabled 门：disabled 内容属性存在 = sheet disabled flag（shim 布尔反射以
    // 内容属性存储的既有近似——R2998/R5006 通道）。CSSOM：disabled 只禁应用、不销
    // sheet 对象（styleSheets 注册面不过滤，同②）。
    // FIXME: spec sheet.disabled 是 sheet 态非内容属性——setAttribute('disabled')
    // 亦触发禁用（语义偏差），语料无负案形态。
    // https://drafts.csswg.org/cssom/#dom-stylesheet-disabled
    if doc.get_attribute(style_id, "disabled").is_some() {
        return None;
    }
    let css_text = doc.text_content(style_id)?;
    let css_text = css_text.trim();
    // R4022（XML #PCDATA 实体解码）：XHTML 文档（content_is_xml）的 <style> 内容
    // 按 XML 语义是 **已解析字符数据**——`&gt;` 等实体应在文档解析期解码。ZW 对
    // .xht 用 HTML tokenizer（<style> = raw text，实体保留），致 `body &gt; div`
    // 以实体串进入 CSS 解析器（选择器损坏：inline-table-width-001a/001b/002a/002b
    // 的 width/display 规则错位命中父子 div）。纯 HTML 文档 <style> raw text
    // 不解码实体（HTML 语义，chromium 同），故仅 content_is_xml gate。
    // R5426：CDATA 段内实体**不**解码（XML 1.0 §2.7 CDATA Sections——段内不识别
    // markup，字符引用按字面文本保留；strip_cdata 先剥壳会让 R4022 臂误吞段内实体，
    // content-177 的 `content:'TEST &#x46;...'` 被解成 "TEST FAIL" 实证）。XML 侧
    // 解码须先于任何剥壳（段按首个 `]]>` 收口，不嵌套）；HTML 侧 strip_cdata 为
    // 前后缀锚定匹配，须 trim 后调用（原口径）。
    let css_text = if doc.content_is_xml() {
        decode_xml_style_css(css_text)
    } else {
        strip_cdata(css_text).into_owned()
    };
    if css_text.is_empty() {
        return None;
    }
    Some(css_text)
}

/// k131：shadow 作用域 `@apply` 展开的文档级 `@mixin` 聚合——表文本与 document
/// 面解析同源单源（entries 空 → [`document_sheet_texts`]、非空 →
/// [`collect_interleaved_texts`]），adopted 汇总尾接（与
/// [`collect_stylesheets_with_parsed_external`] 聚合序列一致，仅省 memo 首表）。
/// `css` = 通道在手的外部 blob 文本；pipeline shadow 收集通道不在手传 ""——
/// FIXME 外链 blob `@mixin` 不参与该通道 shadow 展开（gCS 通道 css 在手为准绳）。
/// media 门视口取 gCS pending 视图 viewport（g49 先例——签名免穿）。无 `@mixin`
/// 文档 `MixinDefs::collect` 零成本 bail，聚合空 → 调用方回落单表 parse。
fn document_mixin_defs(doc: &Document, css: &str) -> zero_css_parser::MixinDefs {
    let viewport = crate::js_dom_bridge::gcs_viewport_dims();
    let style_ids = doc.get_elements_by_tag_name("style");
    let entries = crate::js_dom_bridge::active_external_css_entries();
    let mut texts = if entries.is_empty() {
        document_sheet_texts(doc, css, &style_ids, viewport)
    } else {
        collect_interleaved_texts(doc, &entries, &style_ids, viewport)
    };
    let adopted_css = crate::js_dom_bridge::active_adopted_css();
    if !adopted_css.is_empty() {
        let order = texts.len() as u32;
        texts.push((order, adopted_css.to_string()));
    }
    let mut defs = zero_css_parser::MixinDefs::new();
    for (order, text) in &texts {
        defs.collect(*order, text);
    }
    defs
}

/// k131 shadow 作用域表高段聚合序（scope 定义同名胜 document 预填——per-host
/// 文本以 `BASE + 位次` 注册，document 面 order 为低位次；k117 同层晚序裁决使
/// scope 定义覆盖 document 同名）。u32 高段，与文档序位次无碰撞。
const SHADOW_SCOPE_ORDER_BASE: u32 = 1 << 31;

/// k131：shadow 作用域表文本序列携 defs 聚合 parse——`@apply` 跨表可见（shadow
/// 内定义块在 apply 块之后＝host2 形、document/adopted 预填定义＝host1/host3
/// 形）；`doc_defs` = [`document_mixin_defs`] 文档级预填（scope 定义不回灌
/// document 面——CSS Scoping 树作用域隔离，host4 红线）。聚合空逐表回落单程
/// parse（逐位旧形）；表内无 `@apply` 单表 parse（展开站免入，defs 已在聚合轮
/// 建好）。
fn parse_shadow_scoped_sheets(texts: Vec<(u32, String)>, doc_defs: &zero_css_parser::MixinDefs) -> Vec<Stylesheet> {
    let mut defs = doc_defs.clone();
    for (order, text) in &texts {
        defs.collect(SHADOW_SCOPE_ORDER_BASE + *order, text);
    }
    if defs.is_empty() {
        return texts
            .into_iter()
            .map(|(_, text)| zero_css_parser::Parser::parse_stylesheet(&text))
            .collect();
    }
    texts
        .into_iter()
        .map(|(order, text)| {
            if text.contains("@apply") {
                zero_css_parser::Parser::parse_stylesheet_with_mixins(&text, &defs, SHADOW_SCOPE_ORDER_BASE + order)
            } else {
                zero_css_parser::Parser::parse_stylesheet(&text)
            }
        })
        .collect()
}

/// 文档样式表 parse 记忆缓存（线程局部）：`parse_sheets_with_doc_mixins` 在无
/// `@mixin` 文档（defs 空）逐表重建，外链条目交错通道与 `<style>` 内联表每次全量
/// 重解析——bilibili 393KB 外链 CSS 单次 parse ≈39ms、clone ≈2.8ms，而整套
/// stylesheet 列表每代/每帧重建（compute_styles_for_doc_full、renderer 帧），
/// 命中缓存只付浅 AST 克隆。按文本逐字节相等确认（不依赖哈希，零碰撞风险），
/// 条目数与文本总字节双上限防无界驻留；超限或文本过大不入缓存。
const SHEET_PARSE_CACHE_MAX_ENTRIES: usize = 8;
const SHEET_PARSE_CACHE_MAX_TEXT_BYTES: usize = 4 * 1024 * 1024;

thread_local! {
    static PARSED_SHEET_TEXT_CACHE: RefCell<Vec<(String, Stylesheet)>> = const { RefCell::new(Vec::new()) };
}

fn parse_stylesheet_cached(text: &str) -> Stylesheet {
    let cached = PARSED_SHEET_TEXT_CACHE.with(|cell| {
        let cache = cell.borrow();
        cache
            .iter()
            .rev()
            .find(|(cached_text, _)| cached_text.as_str() == text)
            .map(|(_, sheet)| sheet.clone())
    });
    if let Some(sheet) = cached {
        return sheet;
    }
    let sheet = zero_css_parser::Parser::parse_stylesheet(text);
    if text.len() <= SHEET_PARSE_CACHE_MAX_TEXT_BYTES {
        PARSED_SHEET_TEXT_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            let mut total_bytes: usize = cache.iter().map(|(t, _)| t.len()).sum();
            while !cache.is_empty()
                && (cache.len() >= SHEET_PARSE_CACHE_MAX_ENTRIES
                    || total_bytes + text.len() > SHEET_PARSE_CACHE_MAX_TEXT_BYTES)
            {
                if let Some((old, _)) = cache.first() {
                    total_bytes = total_bytes.saturating_sub(old.len());
                } else {
                    break;
                }
                cache.remove(0);
            }
            cache.push((text.to_string(), sheet.clone()));
        });
    }
    sheet
}

/// k116：表文本序列（文档序位次）→ 文档级 `@mixin` 聚合 → 逐表携注册 parse。
/// 聚合空（全文档无 `@mixin`）逐表回落单程 [`Parser::parse_stylesheet`]（逐位
/// 旧形）；`pre_parsed` = blob 路径 memo 形的首表（外部 css）已解析结果——沿用
/// 门＝聚合空或该表文本无 `@apply`（注册表不参与其展开，memo 键单表文本仍
/// 充分）；否则弃用重 parse 携聚合（跨表定义参与展开裁决）。
fn parse_sheets_with_doc_mixins(texts: Vec<(u32, String)>, mut pre_parsed: Option<Stylesheet>) -> Vec<Stylesheet> {
    let mut defs = zero_css_parser::MixinDefs::new();
    for (order, text) in &texts {
        defs.collect(*order, text);
    }
    let mut out = Vec::with_capacity(texts.len());
    for (i, (order, text)) in texts.into_iter().enumerate() {
        if i == 0
            && (defs.is_empty() || !text.contains("@apply"))
            && let Some(sheet) = pre_parsed.take()
        {
            out.push(sheet);
            continue;
        }
        let sheet = if defs.is_empty() {
            parse_stylesheet_cached(&text)
        } else {
            zero_css_parser::Parser::parse_stylesheet_with_mixins(&text, &defs, order)
        };
        out.push(sheet);
    }
    out
}

/// s167：外链条目**文档序交错**装配——`get_elements_by_tag_names(&["style","link"])`
/// 单次 DFS 即文档序元素序列；link 条目经 selector 回锚节点（`find_by_selector`，与
/// gCS 跨批回落同源；s145 祖先锚定保证结构路径跨代稳定），按节点位次插入级联
///（https://drafts.csswg.org/css-cascade-5/#cascade-sort——author origin 按引入元素
/// 文档序）。
/// - style 节点：先消费锚定其上的 @import 取回条目（s164 通道文本；spec import 表
///   先于该表自身后继规则级联——旧合并通道 blob 前置对单 style 页同相对序，多源页
///   由本装配归位），再推 base sheet（三门共用 [`style_eligible_text`]）。
/// - link 节点：消费锚定条目文本；走查期再核 rel/href 资格（下发与换代间 rel 变更
///   窗口——不合格消费即弃，不尾接复活已移除表）。
/// - 未锚定条目尾接（selector 漂移/节点已移除——保留「表在场」注册语义，位置近似；
///   漂移暴露面与 pipeline rescue/slice33 同源记账）。
///
/// 媒体门不在 link 条目侧重复：shim 下发文本已按 live media wrap（s161 overlay 门），
/// 静态路径在 webview 取回期门（s161 加载期门）。
/// k131：外链条目文档序交错表文本序列（位次 = 聚合 order）——style 节点先消费
/// 锚定 @import 条目再推 base 表文本，link 节点消费锚定条目，未锚定条目尾接。
fn collect_interleaved_texts(
    doc: &Document,
    entries: &[(String, String)],
    style_ids: &[NodeId],
    viewport: (f64, f64),
) -> Vec<(u32, String)> {
    let mut entry_by_node: HashMap<NodeId, usize> = HashMap::new();
    for (idx, (sel, _)) in entries.iter().enumerate() {
        if let Some(nid) = crate::js_dom_bridge::find_by_selector(doc, sel) {
            entry_by_node.insert(nid, idx);
        }
    }
    let style_set: std::collections::HashSet<NodeId> = style_ids.iter().copied().collect();
    let link_set: std::collections::HashSet<NodeId> = doc.get_elements_by_tag_name("link").into_iter().collect();
    let mut consumed = vec![false; entries.len()];
    // k116 两轮式：先按交错序收表文本（位次即聚合 order），聚合后携注册逐表
    // parse——@import 取回文本（含 `@mixin` 定义）参与文档级聚合（driving:
    // mixin-from-import），聚合空回落单程逐位旧形。
    let mut texts: Vec<(u32, String)> = Vec::new();
    for id in doc.get_elements_by_tag_names(&["style", "link"]) {
        if style_set.contains(&id) {
            // s164 style @import 取回条目：锚定消费，先于 base sheet（import 位次）。
            if let Some(&idx) = entry_by_node.get(&id)
                && !consumed[idx]
            {
                consumed[idx] = true;
                let text = &entries[idx].1;
                if !text.is_empty() {
                    let order = texts.len() as u32;
                    texts.push((order, text.clone()));
                }
            }
            if let Some(t) = style_eligible_text(doc, id, viewport) {
                let order = texts.len() as u32;
                texts.push((order, t));
            }
        } else if link_set.contains(&id) {
            let Some(&idx) = entry_by_node.get(&id) else {
                continue;
            };
            consumed[idx] = true;
            if !link_entry_eligible(doc, id) {
                continue;
            }
            let text = &entries[idx].1;
            if !text.is_empty() {
                let order = texts.len() as u32;
                texts.push((order, text.clone()));
            }
        }
    }
    for (idx, (_, text)) in entries.iter().enumerate() {
        if !consumed[idx] && !text.is_empty() {
            let order = texts.len() as u32;
            texts.push((order, text.clone()));
        }
    }
    texts
}

/// s167：link 条目走查期资格复核——rel 分词含 `stylesheet`（WHATWG ASCII whitespace
/// 五字符集，不含 U+000B——s158 shim `_zwLinkRelTokens` 同口径）且 href 非空。
fn link_entry_eligible(doc: &Document, id: NodeId) -> bool {
    let rel = doc.get_attribute(id, "rel").unwrap_or_default();
    let is_sheet = rel
        .split(['\t', '\n', '\x0C', '\r', ' '])
        .any(|t| t.eq_ignore_ascii_case("stylesheet"));
    is_sheet && doc.get_attribute(id, "href").is_some_and(|h| !h.is_empty())
}

/// s168（html-semantics M2）：shadow 作用域外链条目 → per-root stylesheets。CSS
/// Scoping：shadow 表只作用于本 shadow 树（与文档表互不可见）——条目按 host 键
/// 分组（发现序），宿主锚定（sel 形 `find_by_selector`——宿主在 light 域；miss 回落
/// `query_selector_including_shadow`——嵌套 shadow 内宿主）后取 `doc.shadow_root`。
/// `@handle` 形宿主暂不锚定（代际槽路径无 nodes map，FIXME 记账）。k131：per-host
/// 表文本经 [`parse_shadow_scoped_sheets`] 携文档 defs 聚合 parse（shadow 内
/// `@apply` 可见 document/adopted/host 组内定义）；`css` = 通道在手的外部 blob
/// 文本（defs 聚合单源，见 [`document_mixin_defs`]）。锚定失败条目组跳过（表在场
/// 语义——宿主漂移不误入文档级联）。
pub(crate) fn collect_shadow_scoped_sheets(
    doc: &Document,
    entries: &[(String, String, String)],
    css: &str,
) -> Vec<zero_style_system::ShadowScopeStylesheets> {
    if entries.is_empty() {
        return Vec::new();
    }
    let doc_defs = document_mixin_defs(doc, css);
    let mut order: Vec<String> = Vec::new();
    let mut by_host: HashMap<String, Vec<(u32, String)>> = HashMap::new();
    for (host_key, _, text) in entries {
        if !by_host.contains_key(host_key) {
            order.push(host_key.clone());
        }
        if !text.is_empty() {
            let host_texts = by_host.entry(host_key.clone()).or_default();
            let order = host_texts.len() as u32;
            host_texts.push((order, text.clone()));
        }
    }
    let mut out = Vec::new();
    for host_key in order {
        let texts = by_host.remove(&host_key).unwrap_or_default();
        if host_key.starts_with('@') {
            continue;
        }
        let Some(host_id) = crate::js_dom_bridge::find_by_selector(doc, &host_key)
            .or_else(|| doc.query_selector_including_shadow(&host_key))
        else {
            continue;
        };
        let Some(root) = doc.shadow_root(host_id) else {
            continue;
        };
        let sheets = parse_shadow_scoped_sheets(texts, &doc_defs);
        out.push(zero_style_system::ShadowScopeStylesheets { root, sheets });
    }
    out
}

/// k131（Face A）：gCS 通道 shadow scopes 全集——外链条目 per-host 表（s168）＋
/// 文档 shadow 树内联 `<style>`（45-M1 [`collect_inline_shadow_scopes`]）合并
///（同 root 条目 sheets 并序：外链条目先、内联表后）。此前 gCS 判读通道只接
/// 外链条目——declarative 内联表在判读面整体缺位（zwsh 寻址已解析 shadow 内
/// 元素、级联却无 scope 表 = mixin-shadow-dom 判读黑的根因面）。
pub(crate) fn collect_all_shadow_scopes(
    doc: &Document,
    entries: &[(String, String, String)],
    css: &str,
) -> Vec<zero_style_system::ShadowScopeStylesheets> {
    let mut scopes = collect_shadow_scoped_sheets(doc, entries, css);
    let inline = collect_inline_shadow_scopes(doc, css);
    if inline.is_empty() {
        return scopes;
    }
    if scopes.is_empty() {
        return inline;
    }
    for scope in inline {
        match scopes.iter_mut().find(|s| s.root == scope.root) {
            Some(existing) => existing.sheets.extend(scope.sheets),
            None => scopes.push(scope),
        }
    }
    scopes
}

/// 45 号 M1（CSS Scoping §3，https://drafts.csswg.org/css-scoping/#declarations-in-shadow-trees）：
/// shadow 树内联 `<style>` 作用域表收集——每个 shadow root 一个 [`ShadowScopeStylesheets`]，
/// 作者级联源 = 本树 `<style>`（树序）。走查本 shadow 子树、**跳过嵌套 ShadowRoot 子树**
///（各归其作用域）；`<style>` 过 [`style_eligible_text`] 三门（type/media/disabled）与
/// 文档面同语义。无 shadow 树 / 树内无表 → 空向量（调用方回落 [`StyleSystem::compute_styles`]，
/// 非 shadow 页零行为变化、仅一次 shadow_root_ids 扫描开销）。k131：表文本经
/// [`parse_shadow_scoped_sheets`] 携文档 defs 聚合 parse（shadow 内 `@apply` 跨表
/// 可见）；`css` = 通道在手的外部 blob 文本（defs 聚合单源，见 [`document_mixin_defs`]）。
///
/// FIXME(45-M2+)：`<link rel=stylesheet>` 外部表与 `ShadowRoot.adoptedStyleSheets` 不在
/// 本收集面（M1 语料为树内联 `<style>`；外部表经 gCS 通道 [`collect_shadow_scoped_sheets`]
/// 已接，主管线待 M2 一并接入）。
pub(crate) fn collect_inline_shadow_scopes(
    doc: &Document,
    css: &str,
) -> Vec<zero_style_system::ShadowScopeStylesheets> {
    // g49：`<style media>` 门视口取 pending 视图布局 viewport 真值（未接线宿主回落
    // 1280×800）——签名免穿（compute_styles_for_doc 六调用点链路不扩散）；管线会话
    // resize 后本值不随动，媒体门在 shadow 内联表上取 shim 安装期视口（可接受近似，
    // 文档面链路为准绳）。
    let viewport = crate::js_dom_bridge::gcs_viewport_dims();
    let doc_defs = document_mixin_defs(doc, css);
    let mut out = Vec::new();
    for root in doc.shadow_root_ids() {
        let mut texts = Vec::new();
        collect_shadow_inline_texts(doc, root, &mut texts, viewport);
        if !texts.is_empty() {
            let sheets = parse_shadow_scoped_sheets(texts, &doc_defs);
            out.push(zero_style_system::ShadowScopeStylesheets { root, sheets });
        }
    }
    out
}

/// [`collect_inline_shadow_scopes`] 的树序走查：元素 `<style>` 过门收**文本**
///（k131 位次 = 聚合 order）；嵌套 ShadowRoot 子树整体跳过（其 `<style>` 属该层
/// 作用域）；其余元素递归下降。
fn collect_shadow_inline_texts(doc: &Document, node: NodeId, texts: &mut Vec<(u32, String)>, viewport: (f64, f64)) {
    for child in doc.child_nodes(node) {
        match doc.get(child).map(|n| &n.kind) {
            Some(NodeKind::Element(e)) if e.name.local.as_ref().eq_ignore_ascii_case("style") => {
                if let Some(text) = style_eligible_text(doc, child, viewport) {
                    let order = texts.len() as u32;
                    texts.push((order, text));
                }
            }
            // 嵌套 shadow 树：整棵子树不进本级收集（CSS Scoping：树内 `<style>`
            // 只影响本树——嵌套树走其自身 ShadowRoot 的作用域条目）。
            Some(NodeKind::ShadowRoot(_)) => {}
            Some(NodeKind::Element(_)) => {
                collect_shadow_inline_texts(doc, child, texts, viewport);
            }
            _ => {}
        }
    }
}

/// 45 号 M1：全量样式计算统一入口——文档含带表 shadow 树时走
/// [`StyleSystem::compute_styles_with_shadow`]（CSS Scoping 作用域级联 + `:host`
/// 宿主段），否则原 [`StyleSystem::compute_styles`]（逐位一致）。六个主管线
/// compute 调用点共用；gCS/handle 视图通道已有各自接入（computed_style.rs）。
pub(crate) fn compute_styles_for_doc(
    style_system: &mut StyleSystem,
    doc: &Document,
    stylesheets: &[Stylesheet],
) -> HashMap<NodeId, ComputedStyle> {
    // k131：内联 scope 表携文档 defs 聚合 parse；blob 外部 css 文本本通道不在手
    //（stylesheets 已由调用方解析传入）——FIXME 外链 blob `@mixin` 不参与 pipeline
    // 通道 shadow 展开（gCS 通道 [`collect_all_shadow_scopes`] css 在手为准绳）。
    let shadow_scopes = collect_inline_shadow_scopes(doc, "");
    if shadow_scopes.is_empty() {
        style_system.compute_styles(doc, stylesheets)
    } else {
        style_system.compute_styles_with_shadow(doc, stylesheets, &shadow_scopes)
    }
}

/// XHTML `<style>` 内容的 CDATA 感知实体解码（R4022 + R5426）。
///
/// XML 1.0 §2.7（CDATA Sections，https://www.w3.org/TR/xml/#sec-cdata-sect）：
/// 段内不识别 markup——字符引用按字面文本保留；段外为已解析字符数据，
/// 实体照常解码（R4022）。逐段解码后剥壳拼接：[`strip_cdata`] 只处理整体单壳
/// （CSS21 套件绝大多数），此函数额外覆盖段中段与多段情形；未闭合 `<![CDATA[`
/// 视整个剩余文本为段（标记不识别），字面保留。
pub(crate) fn decode_xml_style_css(css: &str) -> String {
    const OPEN: &str = "<![CDATA[";
    const CLOSE: &str = "]]>";
    if !css.contains(OPEN) {
        return decode_xml_char_references(css);
    }
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find(OPEN) {
        out.push_str(&decode_xml_char_references(&rest[..start]));
        let after_open = &rest[start + OPEN.len()..];
        match after_open.find(CLOSE) {
            Some(close) => {
                out.push_str(&after_open[..close]);
                rest = &after_open[close + CLOSE.len()..];
            }
            None => {
                out.push_str(after_open);
                rest = "";
            }
        }
    }
    out.push_str(&decode_xml_char_references(rest));
    out
}

/// R4022：解码 XML 字符引用（`&gt;` `&lt;` `&amp;` `&quot;` `&apos;` + 十进制/
/// 十六进制数字实体）——XHTML 文档 <style> #PCDATA 语义（HTML tokenizer raw text
/// 不解码，需在此补齐）。未知实体原样保留（宽容，避免破坏 CSS 内容中的字面 `&`）。
pub(crate) fn decode_xml_char_references(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let semi = after.find(';');
        let Some(semi) = semi else {
            out.push('&');
            rest = after;
            continue;
        };
        let entity = &after[..semi];
        let decoded: Option<char> = match entity {
            "gt" => Some('>'),
            "lt" => Some('<'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => {
                if let Some(num) = entity.strip_prefix('#') {
                    let value = if let Some(hex) = num.strip_prefix(['x', 'X']) {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        num.parse::<u32>().ok()
                    };
                    value.and_then(char::from_u32)
                } else {
                    None
                }
            }
        };
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// 从样式表中提取 Print 分页页几何（R2010 P4 `@page { size }` + R2011 `@page { margin }`
/// + T61 用户打印设置）。
///
/// 扫描首个有效 `@page` 的 `size`/`margin` 描述符；无 `@page` 或描述符无效时回退
/// `user`（T61 打印预览用户设置：方向定 A4 纵/横 + 四边统一 mm 边距）再回引擎默认
///（A4 纵向 + 0 边距）。`@page` 显式声明的分量不被用户设置覆盖（CSS Paged Media：
/// 页面盒子属性作者声明优先宿主 UI 默认）。仅 `media_type==Print` 时
/// `paginate_for_print` / `inject_print_page_dividers` 消费；Screen 不调用。
pub(crate) fn extract_print_page_geometry(
    stylesheets: &[Stylesheet],
    user: Option<&PrintPageSetup>,
) -> (f32, f32, f32, f32, f32, f32) {
    use zero_css_parser::ast::Rule;
    let mut width = zero_layout_engine::print_pagination::PRINT_PAGE_WIDTH_A4;
    let mut height = zero_layout_engine::print_pagination::PRINT_PAGE_HEIGHT_A4;
    let mut margin_top = 0.0;
    let mut margin_right = 0.0;
    let mut margin_bottom = 0.0;
    let mut margin_left = 0.0;
    let mut size_from_page = false;
    let mut margin_from_page = false;
    for ss in stylesheets {
        for rule in &ss.rules {
            if let Rule::Page(page) = rule {
                if let Some((w, h)) = page.size {
                    size_from_page = true;
                    if w > 0.0 {
                        width = w;
                    }
                    if h > 0.0 {
                        height = h;
                    }
                }
                if let Some((mt, mr, mb, ml)) = page.margin {
                    margin_from_page = true;
                    if mt >= 0.0 {
                        margin_top = mt;
                    }
                    if mr >= 0.0 {
                        margin_right = mr;
                    }
                    if mb >= 0.0 {
                        margin_bottom = mb;
                    }
                    if ml >= 0.0 {
                        margin_left = ml;
                    }
                }
            }
        }
    }
    // T61：用户打印设置只补 `@page` 未显式声明的分量（方向定 A4 纵/横、四边统一边距）。
    if let Some(setup) = user {
        if !size_from_page {
            let (w, h) = match setup.orientation {
                PrintOrientation::Portrait => (
                    zero_layout_engine::print_pagination::PRINT_PAGE_WIDTH_A4,
                    zero_layout_engine::print_pagination::PRINT_PAGE_HEIGHT_A4,
                ),
                PrintOrientation::Landscape => (
                    zero_layout_engine::print_pagination::PRINT_PAGE_HEIGHT_A4,
                    zero_layout_engine::print_pagination::PRINT_PAGE_WIDTH_A4,
                ),
            };
            width = w;
            height = h;
        }
        if !margin_from_page {
            let m = (setup.margin_mm.max(0.0) / 25.4) * 96.0;
            margin_top = m;
            margin_right = m;
            margin_bottom = m;
            margin_left = m;
        }
    }
    (width, height, margin_top, margin_right, margin_bottom, margin_left)
}

/// 为有 animation-name 的元素启动动画并将插值属性叠加到 ComputedStyle。
///
/// 遍历所有元素的样式，检查 animation-name 列表，
/// 通过 AnimationClock 启动/推进动画，然后应用插值结果。
///
/// 返回「本轮新产生」的动画事件（R3249 animationend + R3250 animationiteration + R3251 animationstart）——
/// `(NodeId, kind, animationName, elapsedTime)` 列表（animated_ids 持 elem_key↔NodeId 双键，故直接返 NodeId，
/// 调用方免往返）。调用方据此映射 selector 后存 pending 待宿主派发。
pub(crate) fn apply_animation_overrides(
    clock: &mut AnimationClock,
    styles: &mut HashMap<NodeId, ComputedStyle>,
    current_time: f64,
    // M2-S1b：已导出合成通道集——命中的插值属性不写样式（compositor 在干净基线上
    // 采样）；None = 非导出路径（动画泵真时间轴），行为不变。
    compositor_export: Option<&ExportedAnimationSet>,
    // 刀 K1：关键帧 'inherit' 端点的父 computed 源（css-cascade-4 §inheritance）。
    doc: Option<&zero_dom::Document>,
) -> Vec<(NodeId, AnimationEventKind, String, f64)> {
    // 收集有动画名称的元素 ID
    let animated_ids: Vec<(u64, NodeId)> = styles
        .iter()
        .filter(|(_, s)| !s.animation_name.is_empty() && s.animation_name.iter().any(|n| !n.is_empty() && n != "none"))
        .map(|(id, _)| {
            // 将 slotmap NodeId 转为 u64
            (id.data().as_ffi(), *id)
        })
        .collect();

    // elem_key(u64) → NodeId 索引。刀76：以全样式集为域（name 移除取消面的元素
    // 已退出 animated 过滤集——animation-name 清空后 filter 不再命中，但 NodeId
    // 仍在 styles，须可映射回元素派发 animationcancel）。
    let key_to_nid: HashMap<u64, NodeId> = styles.keys().map(|id| (id.data().as_ffi(), *id)).collect();
    // 刀76：本轮 processed 元素集（name 移除对账的缺席元素判定域）。
    let processed_keys: std::collections::HashSet<u64> = animated_ids.iter().map(|(k, _)| *k).collect();

    for (elem_key, node_id) in animated_ids {
        let Some(style) = styles.get(&node_id) else {
            continue;
        };

        // 为元素启动动画（如果尚未启动）。父 computed 供关键帧 'inherit' 端点
        // 解析（刀 K1）；父不在样式集（根元素）回 None 维持原值回退。
        let parent_style = doc
            .and_then(|d| d.parent_node(node_id))
            .and_then(|pid| styles.get(&pid));
        clock.start_from_computed_style(elem_key, style, current_time, parent_style);

        // 刀76（css-animations-2 §animations）：computed animation-name 列表对账——
        // 上一轮列表中本轮不再出现的名字使动画失联 → 取消（animationcancel，
        // 排序见 drain 处注）。过滤口径与 start_from_computed_style 一致。
        let current_names: Vec<String> = style
            .animation_name
            .iter()
            .filter(|n| !n.is_empty() && *n != "none")
            .cloned()
            .collect();
        clock.reconcile_name_list(elem_key, &current_names, current_time);

        // R342：animation-delay 变更的 seek 语义——运行中的动画按当前 computed delay
        // 更新（WPT 在 animationstart 回调里改 delay 负值 seek 迭代边界）。
        for (i, name) in style.animation_name.iter().enumerate() {
            if name.is_empty() || name == "none" {
                continue;
            }
            if let Some(delay) = style.animation_delay.get(i) {
                clock.refresh_delay(elem_key, name, *delay);
            }
            // M2-S3b（CSS Animations §play-state）：暂停/恢复对账——此前 play-state
            // 仅解析无运行时语义（预存在缺口），此处逐动画对账后 tick 冻结/重基。
            let paused = matches!(
                style.animation_play_state.get(i),
                Some(zero_css_parser::values::AnimationPlayStateValue::Paused)
            );
            clock.reconcile_play_state(elem_key, name, paused, current_time);
        }

        // 推进时钟并获取插值属性
        let mut props = clock.tick(elem_key, current_time);
        // k180（css-values-5 §8，2026-11-30 切片 r6）：calc-size 形 width/height
        // 插值不落样式槽——共享 applier 对嵌套/复杂表达式形部分解错值，槽污染
        // 顶掉 consult 链（canonicalize 字面域门 / fold 消费端门 / echo 静态）
        // 按形分信的服务（r6 切片嵌套臂 got 100px vs 级联静态 400px 实证）。
        // k182（2026-11-30）：bare sizing 关键字形同域排除——kw 端点对的离散
        // 翻转/连续 lerp 服务在 gCS consult 链按 interpolate-size 分域，泵槽
        // 离散翻转值先写会顶掉 allow-keywords 页连续 lerp（css-values-5
        // §interpolate-size）。普通 px 插值产出不受影响（引擎 tick 数值域）。
        props.retain(|p| {
            !matches!(p.name.as_str(), "width" | "height")
                || !(crate::js_dom_bridge::js_anim_registry::is_calc_size_form(&p.value)
                    || crate::js_dom_bridge::js_anim_registry::is_bare_sizing_keyword(&p.value))
        });
        // M2-S1b：已导出通道的插值不落样式——paint 中性化基线 + compositor 采样
        // 承担该属性的可见值（RFC §2.3-1/3）。
        if let Some(set) = compositor_export {
            props.retain(|p| !set.skips_property(elem_key, &p.name));
        }

        if !props.is_empty() {
            // 将插值属性叠加到 ComputedStyle
            if let Some(style) = styles.get_mut(&node_id) {
                AnimationClock::apply_to_computed_style(&props, style);
            }
        }
    }

    // 刀76：先对账缺席元素（name 全移除/文档移除的已登记元素以空列表对账 →
    // animationcancel；须在 tick 后调用以捕获本轮所有移除形态）。
    clock.reconcile_absent_elements(&processed_keys, current_time);
    // 刀76（css-animations-2 §animation-composite-order）：drain 本轮 name 移除取消
    // → 置于 start 之前（cancel 事件按取消时刻排序且排在未取消位置之前——同一
    // style tick 的替换形「旧名 cancel + 新名 start」cancel 先派，event-dispatch
    // 「Replacing a running animation」族断言序）。
    let mut events: Vec<(NodeId, AnimationEventKind, String, f64)> = clock
        .drain_just_cancelled()
        .into_iter()
        .filter_map(|c| {
            key_to_nid
                .get(&c.element_key)
                .map(|nid| (*nid, AnimationEventKind::Cancel, c.name, c.elapsed))
        })
        .collect();
    // R3251（CSS Animations §animationstart）：drain 本轮新启动动画 → 映射 element_key→NodeId，返
    // (NodeId, Start, name, elapsedTime=0)。置首（spec：animationstart 先于 animationend/animationiteration
    // 派发，即使同帧——瞬时动画先 start 再 end）。
    events.extend(clock.drain_just_started().into_iter().filter_map(|s| {
        key_to_nid
            .get(&s.element_key)
            .map(|nid| (*nid, AnimationEventKind::Start, s.name, 0.0))
    }));
    // R3249：drain 本轮新完成动画 → 映射 element_key→NodeId，返 (NodeId, End, name, elapsedTime) 供调用方派发。
    events.extend(clock.drain_just_finished().into_iter().filter_map(|fin| {
        key_to_nid
            .get(&fin.element_key)
            .map(|nid| (*nid, AnimationEventKind::End, fin.name, fin.duration))
    }));
    // R3250（CSS Animations §animationiteration）：drain 本轮跨越的迭代边界 → 映射 element_key→NodeId，
    // 返 (NodeId, Iteration, name, elapsedTime)。infinite 动画永不 finish（无 animationend），靠此驱动循环回调。
    events.extend(clock.drain_just_iterated().into_iter().filter_map(|it| {
        key_to_nid
            .get(&it.element_key)
            .map(|nid| (*nid, AnimationEventKind::Iteration, it.name, it.elapsed))
    }));
    events
}

/// 账外域读数集（T79 账外域仪拍）：T78 九域之外管线侧保留面的字节读数，
/// 经 `WebView::offledger_readings` 直通 renderer 录数块。单位字节（计数域
/// 除外）；估算口径见各域估算器文档——服务 MB 量级归因，非 allocator 级
/// 精确核算。
#[derive(Debug, Clone, Copy, Default)]
pub struct OffLedgerReadings {
    /// 活文档树（`cached_doc`）常驻字节。
    pub dom_tree_bytes: u64,
    /// 计算样式保留面字节：`cached_styles` + `pending_transition_baseline`
    /// 两 map 槽位 + ComputedStyle 堆承载（custom_properties Arc 去重）。
    pub style_map_bytes: u64,
    /// 布局结果树字节（`cached_layout`；与指纹缓存条目共享 Arc 时去重计一次）。
    pub layout_result_bytes: u64,
    /// taffy 增量布局状态字节（`layout_engine.estimated_state_bytes`）。
    pub taffy_state_bytes: u64,
    /// 帧指纹缓存字节（整帧深拷条目：doc + styles + stylesheets + result）。
    pub fingerprint_cache_bytes: u64,
    /// 帧指纹缓存条目数。
    pub fingerprint_cache_entries: u64,
    /// 样式表缓存字节：`cached_stylesheets` AST + `cached_css_text` 原文。
    pub stylesheets_bytes: u64,
}

/// T79 账外域仪拍：管线侧保留面读数（env 门测量读数，非行为路径）。
impl RenderPipeline {
    /// 聚合账外域读数。共享面去重：布局根 Arc（`cached_layout` 与指纹缓存
    /// 条目常共享同一树）经 `seen_roots` 只走查一次；`custom_properties` Arc
    /// 继承链共享经 `seen_props` 只计一次。
    pub fn offledger_readings(&self) -> OffLedgerReadings {
        let mut seen_roots = std::collections::HashSet::new();
        let mut seen_props = std::collections::HashSet::new();
        let dom_tree_bytes = self
            .cached_doc
            .as_ref()
            .map_or(0, |doc| doc.borrow().estimated_resident_bytes());
        fn style_map_slots(styles: &HashMap<NodeId, ComputedStyle>) -> u64 {
            (std::mem::size_of::<NodeId>()
                .saturating_add(std::mem::size_of::<ComputedStyle>())
                .saturating_mul(styles.capacity())) as u64
        }
        let mut styles_slots: u64 = style_map_slots(&self.cached_styles);
        if let Some(baseline) = &self.pending_transition_baseline {
            styles_slots = styles_slots.saturating_add(style_map_slots(baseline));
        }
        for style in self.cached_styles.values() {
            styles_slots = styles_slots.saturating_add(style.estimated_heap_bytes_dedup(&mut seen_props));
        }
        if let Some(baseline) = &self.pending_transition_baseline {
            for style in baseline.values() {
                styles_slots = styles_slots.saturating_add(style.estimated_heap_bytes_dedup(&mut seen_props));
            }
        }
        let mut layout_result_bytes = 0u64;
        if let Some(layout) = &self.cached_layout {
            let root_ptr = std::sync::Arc::as_ptr(&layout.root) as usize;
            if seen_roots.insert(root_ptr) {
                layout_result_bytes = layout_result_bytes.saturating_add(layout.estimated_resident_bytes());
            }
        }
        let mut stylesheets_bytes: u64 =
            (std::mem::size_of::<Stylesheet>().saturating_mul(self.cached_stylesheets.capacity())) as u64;
        for sheet in &self.cached_stylesheets {
            stylesheets_bytes = stylesheets_bytes.saturating_add(sheet.estimated_resident_bytes());
        }
        stylesheets_bytes =
            stylesheets_bytes.saturating_add(self.cached_css_text.as_ref().map_or(0, |s| s.len() as u64));
        let fingerprint_cache_bytes = self
            .frame_fingerprint_cache
            .estimated_resident_bytes(&mut seen_roots, &mut seen_props);
        OffLedgerReadings {
            dom_tree_bytes,
            style_map_bytes: styles_slots,
            layout_result_bytes,
            taffy_state_bytes: self.layout_engine.estimated_state_bytes(),
            fingerprint_cache_bytes,
            fingerprint_cache_entries: self.frame_fingerprint_cache.entry_count() as u64,
            stylesheets_bytes,
        }
    }
}

#[cfg(test)]
mod pseudo_tests {
    use super::*;
    use zero_css_parser::values::ContentListItem;
    use zero_style_system::property::types::ContentComputedValue;
    use zero_style_system::property::types::DirectionValue;

    /// 递归查找首个标签名为 `tag` 的元素 NodeId。
    fn find_element(doc: &Document, id: NodeId, tag: &str) -> Option<NodeId> {
        if let Some(n) = doc.get(id) {
            if let zero_dom::NodeKind::Element(e) = &n.kind
                && e.local_name().eq_ignore_ascii_case(tag)
            {
                return Some(id);
            }
            for child in doc.child_nodes(id) {
                if let Some(found) = find_element(doc, child, tag) {
                    return Some(found);
                }
            }
        }
        None
    }

    /// `inject_pseudo_text_nodes`：::before content 注入为元素的首个文本子节点，
    /// 且其 ComputedStyle 进入 styles 供测量/绘制按伪元素样式渲染。
    #[test]
    fn inject_before_pseudo_as_first_text_child() {
        let html = r#"<html><body><div>X</div></body></html>"#;
        let mut doc = zero_dom::parse_html(html);
        // 找到 div
        let div = find_element(&doc, doc.root(), "div").expect("div 存在");
        let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
        let mut div_style = ComputedStyle::default();
        div_style.before_pseudo = Some(Box::new(ComputedStyle {
            content: ContentComputedValue::String("Y".to_string()),
            ..ComputedStyle::default()
        }));
        styles.insert(div, div_style);

        inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

        // div 的首个子节点应为注入的文本节点 "Y"
        let first_child = doc
            .get(div)
            .and_then(|n| n.children.first().copied())
            .expect("有子节点");
        match &doc.get(first_child).unwrap().kind {
            zero_dom::NodeKind::Text(t) => assert_eq!(t.content, "Y"),
            other => panic!("首个子节点应为文本节点，实际 {other:?}"),
        }
        // 注入节点的样式已进入 styles（content 被清为 Normal）
        let inj_style = styles.get(&first_child).expect("注入节点有样式");
        assert!(matches!(inj_style.content, ContentComputedValue::Normal));
        // 原 "X" 文本节点仍是 div 的第二个子节点
        let second = doc.get(div).unwrap().children.get(1).copied();
        assert!(matches!(
            doc.get(second.unwrap()).map(|n| &n.kind),
            Some(zero_dom::NodeKind::Text(_))
        ));
    }

    /// R1988：::before `content: url(icon.png)` → 注入 `<img src="icon.png">` 元素
    ///（非文本节点）。图片已由 extract_css_image_urls 抓取+缓存（fetch_image_subresources），
    /// build_layout_tree 按替换元素处理，painter 渲染缓存图。
    #[test]
    fn inject_before_pseudo_url_as_img_element() {
        let html = r#"<html><body><div>X</div></body></html>"#;
        let mut doc = zero_dom::parse_html(html);
        let div = find_element(&doc, doc.root(), "div").expect("div 存在");
        let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
        let mut div_style = ComputedStyle::default();
        div_style.before_pseudo = Some(Box::new(ComputedStyle {
            content: ContentComputedValue::Url("icon.png".to_string()),
            ..ComputedStyle::default()
        }));
        styles.insert(div, div_style);

        inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

        let first_child = doc
            .get(div)
            .and_then(|n| n.children.first().copied())
            .expect("有子节点");
        match &doc.get(first_child).unwrap().kind {
            zero_dom::NodeKind::Element(e) => {
                assert_eq!(e.local_name(), "img", "应为 img 元素");
                assert_eq!(e.get_attribute("src").as_deref(), Some("icon.png"));
            }
            other => panic!("首个子节点应为 img 元素，实际 {other:?}"),
        }
        let inj_style = styles.get(&first_child).expect("注入节点有样式");
        assert!(matches!(inj_style.content, ContentComputedValue::Normal));
    }

    /// R5340（CSS2 §12.4 / css-lists-3 §counter-inheritance）：reset 作用域覆盖元素、
    /// 后代与**后续兄弟**，且 counters() 嵌套链只沿祖先轴——兄弟轴 reset 是替换而非叠层。
    /// 镜像 counter-hebrew-nested 形：body reset + p 预增外层 → 值序 "1.1","1.2"（旧
    /// 「元素退出即弹」退化 "1","2"）；替换腿 span3 reset c 9 替换兄弟作用域 → "1.10"
    /// （旧语义 "10"；规范字面「嵌套进全部同名列」则 "1.2.10"，ref 取替换）。
    #[test]
    fn counters_scope_extends_to_following_siblings_r5340() {
        use zero_css_parser::values::CounterActionValue;
        let html = r#"<html><body><p></p><div><span></span><span></span><span></span></div></body></html>"#;
        let mut doc = zero_dom::parse_html(html);
        let div = find_element(&doc, doc.root(), "div").expect("div 存在");
        let spans: Vec<NodeId> = doc.get(div).unwrap().children.clone();
        assert_eq!(spans.len(), 3);
        let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
        // body: counter-reset: c（祖先轴外层作用域，镜像驱动案 `body` 选择器）。
        let body = find_element(&doc, doc.root(), "body").expect("body 存在");
        let mut body_style = ComputedStyle::default();
        body_style.counter_reset = vec![CounterActionValue {
            name: "c".to_string(),
            value: None,
            reversed: false,
        }];
        styles.insert(body, body_style);
        // p: counter-increment: c（外层预增至 1，镜像驱动案 `p` 选择器）。
        let p = doc.get(body).unwrap().children[0];
        let mut p_style = ComputedStyle::default();
        p_style.counter_increment = vec![CounterActionValue {
            name: "c".to_string(),
            value: None,
            reversed: false,
        }];
        styles.insert(p, p_style);
        for (i, &sp) in spans.iter().enumerate() {
            let mut st = ComputedStyle::default();
            st.counter_increment = vec![CounterActionValue {
                name: "c".to_string(),
                value: None,
                reversed: false,
            }];
            // span1：counter-reset: c（嵌套作用域源）；span3：counter-reset: c 9（替换腿）。
            match i {
                0 => {
                    st.counter_reset = vec![CounterActionValue {
                        name: "c".to_string(),
                        value: None,
                        reversed: false,
                    }]
                }
                2 => {
                    st.counter_reset = vec![CounterActionValue {
                        name: "c".to_string(),
                        value: Some(9),
                        reversed: false,
                    }]
                }
                _ => {}
            }
            st.before_pseudo = Some(Box::new(ComputedStyle {
                content: ContentComputedValue::Counters {
                    name: "c".to_string(),
                    separator: ".".to_string(),
                    style: Some("decimal".to_string()),
                },
                ..ComputedStyle::default()
            }));
            styles.insert(sp, st);
        }

        inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

        let read_text = |doc: &Document, sp: NodeId| -> String {
            let first = doc
                .get(sp)
                .and_then(|n| n.children.first().copied())
                .expect("span 有子节点");
            match &doc.get(first).unwrap().kind {
                zero_dom::NodeKind::Text(t) => t.content.clone(),
                other => panic!("span 首子应为注入文本节点，实际 {other:?}"),
            }
        };
        assert_eq!(read_text(&doc, spans[0]), "1.1");
        // 兄弟延续腿：span1 的作用域对 span2 存活（旧语义此处为 "2"）。
        assert_eq!(read_text(&doc, spans[1]), "1.2");
        // 祖先轴替换腿：span3 的 reset 9 替换 span1 的兄弟作用域（旧弹出语义 "10"；
        // 规范字面「嵌套进全部同名列」则 "1.2.10"，ref 取替换）。
        assert_eq!(read_text(&doc, spans[2]), "1.10");
    }

    /// R1307：需要独立盒的伪元素（position != static / float / display != inline）且
    /// content 为空（content:""）→ 注入 ELEMENT 节点（zw-pseudo），让 build_layout_tree
    /// 产出 positioned/floated/block 盒。旧路径注入 text node，忽略 position/float/display/
    /// width/height（before-after-positioned-002/003/004）。default-on PASS / kill=0 回退
    /// text node（首个子为 Text）。load-bearing：守护 element-node 路径。
    #[test]
    fn inject_positioned_empty_pseudo_as_element_node() {
        use zero_css_parser::values::PositionValue;
        let html = r#"<html><body><div>X</div></body></html>"#;
        let mut doc = zero_dom::parse_html(html);
        let div = find_element(&doc, doc.root(), "div").expect("div 存在");
        let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
        let mut div_style = ComputedStyle::default();
        div_style.before_pseudo = Some(Box::new(ComputedStyle {
            content: ContentComputedValue::String(String::new()),
            position: PositionValue::Absolute,
            ..ComputedStyle::default()
        }));
        styles.insert(div, div_style);

        inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

        let first_child = doc
            .get(div)
            .and_then(|n| n.children.first().copied())
            .expect("有子节点");
        // R1307 default-on：positioned empty-content 伪元素 = ELEMENT 节点（非 text）。
        match &doc.get(first_child).unwrap().kind {
            zero_dom::NodeKind::Element(_) => {}
            other => panic!("R1307: positioned empty-content 伪元素应为 ELEMENT 节点，实际 {other:?}"),
        }
        let inj_style = styles.get(&first_child).expect("注入元素有样式");
        assert_eq!(
            inj_style.position,
            PositionValue::Absolute,
            "zw-pseudo 元素须携带 position:absolute"
        );
    }

    /// R4571：whitespace-only content（content:" "）+ positioned → 与 content:"" 同型
    /// 盒化（zw-pseudo ELEMENT 节点），且不落文本子节点（CSS Text 白空间处理——块内
    /// 可折叠空白折叠为无行盒，Chrome 同语义）。旧门 `text.is_empty()` 把空格当真文本
    /// → 落 text-node 路径，盒装饰全丢（driving: corner-shape-inset-shadow ref 页
    /// ::before/::after 均 content:" "+display:block+position:absolute → ref 整页空白）。
    #[test]
    fn inject_whitespace_positioned_pseudo_as_element_node_r4571() {
        use zero_css_parser::values::PositionValue;
        let html = r#"<html><body><div>X</div></body></html>"#;
        let mut doc = zero_dom::parse_html(html);
        let div = find_element(&doc, doc.root(), "div").expect("div 存在");
        let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
        let mut div_style = ComputedStyle::default();
        div_style.before_pseudo = Some(Box::new(ComputedStyle {
            content: ContentComputedValue::String(" ".to_string()),
            position: PositionValue::Absolute,
            ..ComputedStyle::default()
        }));
        styles.insert(div, div_style);

        inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

        let first_child = doc
            .get(div)
            .and_then(|n| n.children.first().copied())
            .expect("有子节点");
        // whitespace content + positioned = ELEMENT 节点（非 text）。
        match &doc.get(first_child).unwrap().kind {
            zero_dom::NodeKind::Element(_) => {}
            other => panic!("R4571: whitespace positioned 伪元素应为 ELEMENT 节点，实际 {other:?}"),
        }
        // zw-pseudo 无文本子节点（whitespace 折叠，空盒由装饰/样式决定高度）。
        let has_text_child = doc
            .child_nodes(first_child)
            .iter()
            .any(|c| matches!(doc.get(*c).map(|n| &n.kind), Some(zero_dom::NodeKind::Text(_))));
        assert!(!has_text_child, "whitespace content 不应落文本子节点");
    }

    /// R4572：out-of-flow（positioned）+ 有装饰（背景/边框）的**真文本**伪元素 → element
    /// 盒化路径且携带文本子节点（盒装饰 + 字形同绘）。旧门非空文本一律 text-node 路径 →
    /// 只有字形无盒装饰。与 R3928 净负先例的区别：positioned/float 脱离流内布局，盒化不
    /// 影响宿主 IFC；static 域维持 root/body 窄门不动。
    #[test]
    fn inject_positioned_decorated_text_pseudo_as_element_node_r4572() {
        use zero_css_parser::values::ColorValue;
        use zero_css_parser::values::PositionValue;
        let html = r#"<html><body><div>X</div></body></html>"#;
        let mut doc = zero_dom::parse_html(html);
        let div = find_element(&doc, doc.root(), "div").expect("div 存在");
        let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
        let mut div_style = ComputedStyle::default();
        div_style.before_pseudo = Some(Box::new(ComputedStyle {
            content: ContentComputedValue::String("badge".to_string()),
            position: PositionValue::Absolute,
            background_color: ColorValue::Rgba(0, 128, 0, 255),
            ..ComputedStyle::default()
        }));
        styles.insert(div, div_style);

        inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

        let first_child = doc
            .get(div)
            .and_then(|n| n.children.first().copied())
            .expect("有子节点");
        // positioned + 装饰 + 真文本 = ELEMENT 节点（非 text）。
        match &doc.get(first_child).unwrap().kind {
            zero_dom::NodeKind::Element(_) => {}
            other => panic!("R4572: positioned 装饰真文本伪元素应为 ELEMENT 节点，实际 {other:?}"),
        }
        // 真文本须携带为子节点（盒装饰与字形同绘）。
        let has_text_child = doc
            .child_nodes(first_child)
            .iter()
            .any(|c| matches!(doc.get(*c).map(|n| &n.kind), Some(zero_dom::NodeKind::Text(_))));
        assert!(has_text_child, "真文本伪元素须落文本子节点");
    }

    /// R4581：块级+装饰伪元素 element 化**通用化**（去 R3928 root/body 收窄）——普通
    /// div 宿主的 `display:block + background` 真文本伪元素走 ELEMENT 盒化路径且携带
    /// 文本子节点。driving：css-pseudo before-as-flex-container / CSS2 content-171。
    #[test]
    fn inject_block_decorated_text_pseudo_generic_host_r4581() {
        use zero_css_parser::values::{ColorValue, DisplayValue};
        let html = r#"<html><body><div><span>x</span></div></body></html>"#;
        let mut doc = zero_dom::parse_html(html);
        let div = find_element(&doc, doc.root(), "div").expect("div 存在");
        let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
        let mut div_style = ComputedStyle::default();
        div_style.before_pseudo = Some(Box::new(ComputedStyle {
            content: ContentComputedValue::String("A B".to_string()),
            display: DisplayValue::Block,
            background_color: ColorValue::Rgba(0, 128, 0, 255),
            ..ComputedStyle::default()
        }));
        styles.insert(div, div_style);

        inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

        let first_child = doc
            .get(div)
            .and_then(|n| n.children.first().copied())
            .expect("有子节点");
        match &doc.get(first_child).unwrap().kind {
            zero_dom::NodeKind::Element(_) => {}
            other => panic!("R4581: div 宿主块级装饰伪元素应为 ELEMENT 节点，实际 {other:?}"),
        }
        let has_text_child = doc
            .child_nodes(first_child)
            .iter()
            .any(|c| matches!(doc.get(*c).map(|n| &n.kind), Some(zero_dom::NodeKind::Text(_))));
        assert!(has_text_child, "真文本须携带为 zw-pseudo 子节点");
    }

    /// R4581：ruby 族宿主排除——`display:block + background` 伪元素在 ruby/rb/rbc 宿主
    /// 维持 text-node 路径（css-ruby-1 §anon-gen-inlinize 未实现，ruby 上下文内块级盒化
    /// 对 test/ref 双侧不对称翻红；排除后双侧同走 text-node 掩蔽 pass）。
    #[test]
    fn inject_block_decorated_pseudo_ruby_host_stays_text_r4581() {
        use zero_css_parser::values::{ColorValue, DisplayValue};
        let html = r#"<html><body><ruby>b</ruby></body></html>"#;
        let mut doc = zero_dom::parse_html(html);
        let ruby = find_element(&doc, doc.root(), "ruby").expect("ruby 存在");
        let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
        let mut ruby_style = ComputedStyle::default();
        ruby_style.before_pseudo = Some(Box::new(ComputedStyle {
            content: ContentComputedValue::String("a".to_string()),
            display: DisplayValue::Block,
            background_color: ColorValue::Rgba(255, 255, 0, 255),
            ..ComputedStyle::default()
        }));
        styles.insert(ruby, ruby_style);

        inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

        let first_child = doc
            .get(ruby)
            .and_then(|n| n.children.first().copied())
            .expect("有子节点");
        match &doc.get(first_child).unwrap().kind {
            zero_dom::NodeKind::Text(t) => assert_eq!(t.content, "a"),
            other => panic!("R4581: ruby 宿主伪元素应维持 text-node 路径，实际 {other:?}"),
        }
    }

    /// R5238：inline-static 伪元素带装饰+真文本 → ELEMENT 盒化（单测试函数顺序执行——
    /// kill-switch 相会临时改设 ZW_PSEUDO_INLINE_DECORATED_BOX 进程级 env，与其余读该
    /// 变量的注入相并行会竞态，故全部读者收敛到本函数内）：
    /// ① inline + background + 真文本 → zw-pseudo ELEMENT（content-174 形态：装饰与
    ///    字形同绘，white-space/color/background 挂伪元素自身样式走元素路径）；
    /// ② inline 无装饰（仅 color）→ 维持 text-node 路径（门不扩无装饰域）；
    /// ③ kill-switch=0 → 盒化门关闭，同形态回 text-node 路径。
    #[test]
    fn inject_inline_decorated_text_pseudo_as_element_node_r5238() {
        use zero_css_parser::values::{ColorValue, DisplayValue};
        // ---- 相①：inline + 装饰 + 真文本 → ELEMENT ----
        {
            let html = r#"<html><body><div><span>x</span></div></body></html>"#;
            let mut doc = zero_dom::parse_html(html);
            let span = find_element(&doc, doc.root(), "span").expect("span 存在");
            let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
            let mut span_style = ComputedStyle::default();
            span_style.before_pseudo = Some(Box::new(ComputedStyle {
                content: ContentComputedValue::String("T".to_string()),
                display: DisplayValue::Inline,
                background_color: ColorValue::Rgba(0, 128, 0, 255),
                ..ComputedStyle::default()
            }));
            styles.insert(span, span_style);

            inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

            let first_child = doc
                .get(span)
                .and_then(|n| n.children.first().copied())
                .expect("有子节点");
            match &doc.get(first_child).unwrap().kind {
                zero_dom::NodeKind::Element(_) => {}
                other => panic!("R5238: inline 装饰真文本伪元素应为 ELEMENT 节点，实际 {other:?}"),
            }
            let has_text_child = doc
                .child_nodes(first_child)
                .iter()
                .any(|c| matches!(doc.get(*c).map(|n| &n.kind), Some(zero_dom::NodeKind::Text(_))));
            assert!(has_text_child, "真文本须携带为 zw-pseudo 子节点");
        }
        // ---- 相②：inline 无装饰 → 维持 text-node ----
        {
            let html = r#"<html><body><div><span>x</span></div></body></html>"#;
            let mut doc = zero_dom::parse_html(html);
            let span = find_element(&doc, doc.root(), "span").expect("span 存在");
            let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
            let mut span_style = ComputedStyle::default();
            span_style.before_pseudo = Some(Box::new(ComputedStyle {
                content: ContentComputedValue::String("T".to_string()),
                display: DisplayValue::Inline,
                ..ComputedStyle::default()
            }));
            styles.insert(span, span_style);

            inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

            let first_child = doc
                .get(span)
                .and_then(|n| n.children.first().copied())
                .expect("有子节点");
            match &doc.get(first_child).unwrap().kind {
                zero_dom::NodeKind::Text(t) => assert_eq!(t.content, "T"),
                other => panic!("R5238: inline 无装饰伪元素应维持 text-node 路径，实际 {other:?}"),
            }
        }
        // ---- 相③：kill-switch=0 → 回 text-node ----
        {
            let html = r#"<html><body><div><span>x</span></div></body></html>"#;
            let mut doc = zero_dom::parse_html(html);
            let span = find_element(&doc, doc.root(), "span").expect("span 存在");
            let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
            let mut span_style = ComputedStyle::default();
            span_style.before_pseudo = Some(Box::new(ComputedStyle {
                content: ContentComputedValue::String("T".to_string()),
                display: DisplayValue::Inline,
                background_color: ColorValue::Rgba(0, 128, 0, 255),
                ..ComputedStyle::default()
            }));
            styles.insert(span, span_style);

            unsafe { std::env::set_var("ZW_PSEUDO_INLINE_DECORATED_BOX", "0") };
            inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);
            unsafe { std::env::remove_var("ZW_PSEUDO_INLINE_DECORATED_BOX") };

            let first_child = doc
                .get(span)
                .and_then(|n| n.children.first().copied())
                .expect("有子节点");
            match &doc.get(first_child).unwrap().kind {
                zero_dom::NodeKind::Text(t) => assert_eq!(t.content, "T"),
                other => panic!("R5238: kill-switch=0 应回 text-node 路径，实际 {other:?}"),
            }
        }
    }

    /// R5295：inline-block 伪元素 + 真文本（无装饰）→ ELEMENT 盒化（单测试函数顺序执行
    /// ——kill-switch 相会临时改设 ZW_PSEUDO_INLINEBLOCK_TEXT_BOX 进程级 env，与其余读
    /// 该变量的注入相并行会竞态，故全部读者收敛到本函数内）：
    /// ① inline-block + 真文本 + 无装饰 → zw-pseudo ELEMENT（c547-indent-001 ref 形态：
    ///    `p.eight:before { display: inline-block; width: 50% }` 无 background/border，
    ///    旧门落 text-node 后 display/width 结构性丢失，shrink-to-fit 文本宽冒充 50% 盒）；
    /// ② kill-switch=0 → 回 text-node 路径。
    #[test]
    fn inject_inlineblock_text_pseudo_as_element_node_r5295() {
        use zero_css_parser::values::DisplayValue;
        // ---- 相①：inline-block + 真文本 + 无装饰 → ELEMENT，样式携带 width ----
        {
            let html = r#"<html><body><div><span>x</span></div></body></html>"#;
            let mut doc = zero_dom::parse_html(html);
            let span = find_element(&doc, doc.root(), "span").expect("span 存在");
            let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
            let mut span_style = ComputedStyle::default();
            span_style.before_pseudo = Some(Box::new(ComputedStyle {
                content: ContentComputedValue::String("generated content before".to_string()),
                display: DisplayValue::InlineBlock,
                width: zero_css_parser::values::LengthValue::Percentage(50.0),
                ..ComputedStyle::default()
            }));
            styles.insert(span, span_style);

            inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

            let first_child = doc
                .get(span)
                .and_then(|n| n.children.first().copied())
                .expect("有子节点");
            match &doc.get(first_child).unwrap().kind {
                zero_dom::NodeKind::Element(_) => {}
                other => panic!("R5295: inline-block 真文本伪元素应为 ELEMENT 节点，实际 {other:?}"),
            }
            let has_text_child = doc
                .child_nodes(first_child)
                .iter()
                .any(|c| matches!(doc.get(*c).map(|n| &n.kind), Some(zero_dom::NodeKind::Text(_))));
            assert!(has_text_child, "真文本须携带为 zw-pseudo 子节点");
            let pseudo_style = styles.get(&first_child).expect("zw-pseudo 盒有样式");
            assert_eq!(
                pseudo_style.display,
                DisplayValue::InlineBlock,
                "盒样式须保留 inline-block"
            );
            assert_eq!(
                pseudo_style.width,
                zero_css_parser::values::LengthValue::Percentage(50.0),
                "盒样式须保留 width:50%"
            );
        }
        // ---- 相②：kill-switch=0 → 回 text-node ----
        {
            let html = r#"<html><body><div><span>x</span></div></body></html>"#;
            let mut doc = zero_dom::parse_html(html);
            let span = find_element(&doc, doc.root(), "span").expect("span 存在");
            let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
            let mut span_style = ComputedStyle::default();
            span_style.before_pseudo = Some(Box::new(ComputedStyle {
                content: ContentComputedValue::String("T".to_string()),
                display: DisplayValue::InlineBlock,
                ..ComputedStyle::default()
            }));
            styles.insert(span, span_style);

            unsafe { std::env::set_var("ZW_PSEUDO_INLINEBLOCK_TEXT_BOX", "0") };
            inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);
            unsafe { std::env::remove_var("ZW_PSEUDO_INLINEBLOCK_TEXT_BOX") };

            let first_child = doc
                .get(span)
                .and_then(|n| n.children.first().copied())
                .expect("有子节点");
            match &doc.get(first_child).unwrap().kind {
                zero_dom::NodeKind::Text(t) => assert_eq!(t.content, "T"),
                other => panic!("R5295: kill-switch=0 应回 text-node 路径，实际 {other:?}"),
            }
        }
    }

    /// R5237：复合 content 注入全相（单测试函数顺序执行——kill-switch 相会临时改设
    /// ZW_PSEUDO_COMPOUND_CONTENT 进程级 env，与其余读该变量的注入相并行会竞态，故
    /// 全部读者收敛到本函数内）：
    /// ① List 含 url 项 → zw-pseudo 盒 + 按序 text/img 子（序列顺序保真）；
    /// ② open/close-quote 按 quotes 产出字形，纯文本序列走 text-node 通道；
    /// ③ attr(class) 读宿主属性拼入序列；
    /// ④ 引号深度跨同元素 ::before→::after 传递（CSS2 §12.4）；
    /// ⑤ kill-switch=0：compound 列表回退旧 defer（整伪元素无生成内容）。
    #[test]
    fn inject_compound_content_phases_r5237() {
        use zero_style_system::property::types::QuotesComputedValue;
        // ---- 相①：混合部件 → 盒化 + 按序子节点 ----
        {
            let html = r#"<html><body><div>X</div></body></html>"#;
            let mut doc = zero_dom::parse_html(html);
            let div = find_element(&doc, doc.root(), "div").expect("div 存在");
            let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
            let mut div_style = ComputedStyle::default();
            div_style.before_pseudo = Some(Box::new(ComputedStyle {
                content: ContentComputedValue::List(vec![
                    ContentListItem::Str("A ".to_string()),
                    ContentListItem::Url("i.png".to_string()),
                    ContentListItem::Str(" B".to_string()),
                ]),
                ..ComputedStyle::default()
            }));
            styles.insert(div, div_style);

            inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

            let first_child = doc
                .get(div)
                .and_then(|n| n.children.first().copied())
                .expect("有子节点");
            let box_id = match &doc.get(first_child).unwrap().kind {
                zero_dom::NodeKind::Element(_) => first_child,
                other => panic!("R5237 相①: 复合 content 应盒化为 ELEMENT，实际 {other:?}"),
            };
            let kids = doc.child_nodes(box_id);
            assert_eq!(kids.len(), 3, "text/img/text 三部件按序");
            match &doc.get(kids[0]).unwrap().kind {
                zero_dom::NodeKind::Text(t) => assert_eq!(t.content, "A "),
                other => panic!("相① 部件 0 应为文本，实际 {other:?}"),
            }
            match &doc.get(kids[1]).unwrap().kind {
                zero_dom::NodeKind::Element(el) => {
                    assert_eq!(el.local_name(), "img");
                    assert_eq!(el.get_attribute("src").as_deref(), Some("i.png"));
                }
                other => panic!("相① 部件 1 应为 img 元素，实际 {other:?}"),
            }
            match &doc.get(kids[2]).unwrap().kind {
                zero_dom::NodeKind::Text(t) => assert_eq!(t.content, " B"),
                other => panic!("相① 部件 2 应为文本，实际 {other:?}"),
            }
            // img 干净替换样式（InlineBlock，R3806 同口径），盒样式条目存在。
            let img_style = styles.get(&kids[1]).expect("img 有样式");
            assert!(matches!(
                img_style.display,
                zero_css_parser::values::DisplayValue::InlineBlock
            ));
            assert!(styles.contains_key(&box_id), "zw-pseudo 盒有样式");
        }
        // ---- 相②：open/close-quote 字形（纯文本序列 → text-node 通道）----
        {
            let html = r#"<html><body><div>X</div></body></html>"#;
            let mut doc = zero_dom::parse_html(html);
            let div = find_element(&doc, doc.root(), "div").expect("div 存在");
            let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
            let mut div_style = ComputedStyle::default();
            div_style.before_pseudo = Some(Box::new(ComputedStyle {
                content: ContentComputedValue::List(vec![
                    ContentListItem::OpenQuote,
                    ContentListItem::Str("B".to_string()),
                    ContentListItem::CloseQuote,
                ]),
                quotes: QuotesComputedValue::Pairs(vec![("«".to_string(), "»".to_string())]),
                ..ComputedStyle::default()
            }));
            styles.insert(div, div_style);

            inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

            let first_child = doc
                .get(div)
                .and_then(|n| n.children.first().copied())
                .expect("有子节点");
            match &doc.get(first_child).unwrap().kind {
                zero_dom::NodeKind::Text(t) => assert_eq!(t.content, "«B»", "开闭引号字形包裹文本"),
                other => panic!("R5237 相②: 纯文本复合序列应注入文本节点，实际 {other:?}"),
            }
        }
        // ---- 相③：attr(class) 读宿主属性 ----
        {
            let html = r#"<html><body><div class="K">X</div></body></html>"#;
            let mut doc = zero_dom::parse_html(html);
            let div = find_element(&doc, doc.root(), "div").expect("div 存在");
            let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
            let mut div_style = ComputedStyle::default();
            div_style.before_pseudo = Some(Box::new(ComputedStyle {
                content: ContentComputedValue::List(vec![
                    ContentListItem::Str("x".to_string()),
                    ContentListItem::Attr("class".to_string()),
                ]),
                ..ComputedStyle::default()
            }));
            styles.insert(div, div_style);

            inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

            let first_child = doc
                .get(div)
                .and_then(|n| n.children.first().copied())
                .expect("有子节点");
            match &doc.get(first_child).unwrap().kind {
                zero_dom::NodeKind::Text(t) => assert_eq!(t.content, "xK", "attr(class) 取宿主 class 值"),
                other => panic!("R5237 相③: attr 复合序列应注入文本节点，实际 {other:?}"),
            }
        }
        // ---- 相④：引号深度跨 ::before→::after（超出对数钳制最后一对）----
        {
            let html = r#"<html><body><div>X</div></body></html>"#;
            let mut doc = zero_dom::parse_html(html);
            let div = find_element(&doc, doc.root(), "div").expect("div 存在");
            let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
            let mut div_style = ComputedStyle::default();
            let pairs = QuotesComputedValue::Pairs(vec![
                ("«".to_string(), "»".to_string()),
                ("‘".to_string(), "’".to_string()),
            ]);
            div_style.before_pseudo = Some(Box::new(ComputedStyle {
                content: ContentComputedValue::List(vec![
                    ContentListItem::OpenQuote,
                    ContentListItem::Str("b".to_string()),
                ]),
                quotes: pairs.clone(),
                ..ComputedStyle::default()
            }));
            div_style.after_pseudo = Some(Box::new(ComputedStyle {
                content: ContentComputedValue::List(vec![
                    ContentListItem::Str("a".to_string()),
                    ContentListItem::CloseQuote,
                ]),
                quotes: pairs,
                ..ComputedStyle::default()
            }));
            styles.insert(div, div_style);

            inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

            let children = &doc.get(div).unwrap().children;
            // before 文本 "«b"（depth0 开引号取首对）；after 文本 "a»"（depth1→0 闭引号
            // 钳制取首对闭引号，非第二对）。
            match &doc.get(children[0]).unwrap().kind {
                zero_dom::NodeKind::Text(t) => assert_eq!(t.content, "«b"),
                other => panic!("R5237 相④: before 应为引号文本，实际 {other:?}"),
            }
            match &doc.get(*children.last().unwrap()).unwrap().kind {
                zero_dom::NodeKind::Text(t) => assert_eq!(t.content, "a»"),
                other => panic!("R5237 相④: after 应为闭引号文本，实际 {other:?}"),
            }
        }
        // ---- 相⑤：kill-switch=0 回退旧 defer（不注入）----
        {
            let html = r#"<html><body><div>X</div></body></html>"#;
            let mut doc = zero_dom::parse_html(html);
            let div = find_element(&doc, doc.root(), "div").expect("div 存在");
            let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
            let mut div_style = ComputedStyle::default();
            div_style.before_pseudo = Some(Box::new(ComputedStyle {
                content: ContentComputedValue::List(vec![
                    ContentListItem::Str("A".to_string()),
                    ContentListItem::Url("i.png".to_string()),
                ]),
                ..ComputedStyle::default()
            }));
            styles.insert(div, div_style);

            unsafe {
                std::env::set_var("ZW_PSEUDO_COMPOUND_CONTENT", "0");
            }
            inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);
            unsafe {
                std::env::remove_var("ZW_PSEUDO_COMPOUND_CONTENT");
            }

            let children = &doc.get(div).unwrap().children;
            assert_eq!(children.len(), 1, "关断后不注入（宿主仅存原文本子 X）");
            assert!(matches!(
                doc.get(children[0]).unwrap().kind,
                zero_dom::NodeKind::Text(_)
            ));
        }
    }

    /// `inject_pseudo_text_nodes`：::after 追加为末子节点；content:none 不注入。
    #[test]
    fn inject_after_pseudo_and_skip_none() {
        let html = r#"<html><body><div>X</div></body></html>"#;
        let mut doc = zero_dom::parse_html(html);
        let div = find_element(&doc, doc.root(), "div").unwrap();
        let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
        let mut div_style = ComputedStyle::default();
        // after = String("Z"); before = None（content:none 不应触发——这里直接测 after）
        div_style.after_pseudo = Some(Box::new(ComputedStyle {
            content: ContentComputedValue::String("Z".to_string()),
            ..ComputedStyle::default()
        }));
        styles.insert(div, div_style);

        inject_pseudo_text_nodes(&mut doc, &mut styles, &[]);

        let children = &doc.get(div).unwrap().children;
        // 末子节点应为 "Z"
        let last = *children.last().unwrap();
        match &doc.get(last).unwrap().kind {
            zero_dom::NodeKind::Text(t) => assert_eq!(t.content, "Z"),
            other => panic!("末子节点应为文本节点，实际 {other:?}"),
        }
        // 首子节点仍是原 "X"
        let first = *children.first().unwrap();
        match &doc.get(first).unwrap().kind {
            zero_dom::NodeKind::Text(t) => assert_eq!(t.content, "X"),
            _ => panic!("首子节点应仍是原文本 X"),
        }
    }

    #[test]
    fn inject_before_counter_extending_disclosure_uses_pseudo_direction() {
        let html = r#"<html><body><span></span></body></html>"#;
        let mut doc = zero_dom::parse_html(html);
        let span = find_element(&doc, doc.root(), "span").expect("span exists");
        let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
        let mut span_style = ComputedStyle::default();
        span_style.before_pseudo = Some(Box::new(ComputedStyle {
            content: ContentComputedValue::List(vec![
                ContentListItem::Counter {
                    name: "x".to_string(),
                    style: Some("closed-ext".to_string()),
                },
                ContentListItem::Str(" ".to_string()),
            ]),
            direction: DirectionValue::Rtl,
            ..ComputedStyle::default()
        }));
        styles.insert(span, span_style);
        let stylesheets = vec![zero_css_parser::Parser::parse_stylesheet(
            "@counter-style closed-ext { system: extends disclosure-closed; }",
        )];

        inject_pseudo_text_nodes(&mut doc, &mut styles, &stylesheets);

        let first_child = doc
            .get(span)
            .and_then(|n| n.children.first().copied())
            .expect("pseudo text inserted");
        match &doc.get(first_child).unwrap().kind {
            zero_dom::NodeKind::Text(t) => assert_eq!(t.content, "◂ "),
            other => panic!("首个子节点应为 disclosure 文本，实际 {other:?}"),
        }
    }

    #[test]
    fn render_before_counter_disclosure_inherits_font_size() {
        let html =
            r#"<html><body><div class="cell"><span class="m" style="direction: rtl"></span></div></body></html>"#;
        let css = r#"
            @counter-style closed-ext { system: extends disclosure-closed; }
            .cell { font: 100px/1 Ahem; }
            .m::before { content: counter(x, closed-ext); }
        "#;
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        let result = pipeline.render_html(html, css);
        let glyph = result
            .primitives()
            .glyphs
            .iter()
            .find(|glyph| glyph.glyph_id == '◂' as u32)
            .expect("disclosure glyph should be painted");
        assert_eq!(glyph.font_size, 100.0);
    }

    #[test]
    fn render_before_counter_disclosure_inherits_font_size_with_linked_css() {
        let html = r#"<!DOCTYPE html>
<meta charset="utf-8">
<link rel="stylesheet" href="/fonts/ahem.css">
<style>
  @counter-style closed-ext { system: extends disclosure-closed; }
  .cell {
    width: 160px; height: 160px;
    display: flex; align-items: center; justify-content: center;
    font: 100px/1 Ahem;
  }
  .m::before { content: counter(x, closed-ext); }
</style>
<div class="cell"><span class="m" style="writing-mode: horizontal-tb; direction: rtl"></span></div>"#;
        let css = r#"
@font-face {
  font-family: Ahem;
  src: url("../../fonts/Ahem.ttf");
}
"#;
        let doc = zero_dom::parse_html(html);
        let stylesheets = collect_stylesheets(&doc, css, (800.0, 600.0));
        let mut sys = StyleSystem::new();
        let styles = sys.compute_styles(&doc, &stylesheets);
        let cell = doc.query_selector(doc.root(), ".cell").expect(".cell exists");
        let marker = doc.query_selector(doc.root(), ".m").expect(".m exists");
        assert_eq!(
            styles.get(&cell).expect(".cell style").font_size,
            zero_css_parser::values::LengthValue::Px(100.0)
        );
        assert_eq!(
            styles
                .get(&marker)
                .and_then(|style| style.before_pseudo.as_ref())
                .expect(".m::before style")
                .font_size,
            zero_css_parser::values::LengthValue::Px(100.0)
        );
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        let result = pipeline.render_html(html, css);
        let glyph = result
            .primitives()
            .glyphs
            .iter()
            .find(|glyph| glyph.glyph_id == '◂' as u32)
            .expect("disclosure glyph should be painted");
        assert_eq!(glyph.font_size, 100.0);
    }

    #[test]
    fn extract_page_scripts_collects_inline_and_external() {
        let html = r#"<html><body>
            <script>var a = 1;</script>
            <script src="app.js"></script>
            <script type="text/plain">skip</script>
        </body></html>"#;
        let scripts = extract_page_scripts(html);
        assert_eq!(scripts.len(), 2);
        assert!(matches!(&scripts[0], PageScript::Inline(s) if s.contains("var a")));
        assert!(matches!(&scripts[1], PageScript::External(s) if s == "app.js"));
    }

    #[test]
    fn extract_page_scripts_collects_es_modules() {
        let html = r#"<html><body>
            <script type="module">export const x = 1;</script>
            <script type="module" src="main.mjs"></script>
        </body></html>"#;
        let scripts = extract_page_scripts(html);
        assert_eq!(scripts.len(), 2);
        assert!(matches!(&scripts[0], PageScript::InlineModule(s) if s.contains("export")));
        assert!(matches!(&scripts[1], PageScript::ExternalModule { src, .. } if src == "main.mjs"));
    }

    /// XHTML 脚本常以 `<![CDATA[ ... ]]>` 包裹（CSS21 测试套件 .xht 大量使用）。
    /// html5ever 按 HTML 模式解析会把 CDATA 标记作为文本保留；若不剥离，传给 JS 引擎
    /// 会触发 `SyntaxError: Unexpected token '<'` 致整个脚本失效。回归守护剥离行为。
    #[test]
    fn extract_page_scripts_strips_xhtml_cdata_wrapper() {
        let html = r#"<html><body>
            <script type="text/javascript">//<![CDATA[
                function f() { return 1; }
            //]]></script>
        </body></html>"#;
        let scripts = extract_page_scripts(html);
        assert_eq!(scripts.len(), 1);
        match &scripts[0] {
            PageScript::Inline(s) => {
                assert!(!s.contains("<![CDATA["), "CDATA 起始标记应被剥离，得到: {s}");
                assert!(!s.contains("]]>"), "CDATA 结束标记应被剥离，得到: {s}");
                assert!(s.contains("function f()"), "脚本体应保留: {s}");
            }
            other => panic!("应为 Inline，得到 {other:?}"),
        }
    }
}

#[cfg(test)]
mod dirty_region_tests {
    use super::*;

    #[test]
    fn render_outputs_full_viewport_dirty_rect() {
        // S3 dirty region 契约：全量渲染 → 脏区域覆盖整个视口
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        let result = pipeline.render_html("<html><body><p>hi</p></body></html>", "");
        assert!(!result.stats.dirty_rects.is_empty(), "应有脏区域输出");
        let (x, y, w, h) = result.stats.dirty_rects[0];
        assert_eq!((x, y), (0.0, 0.0));
        assert_eq!(w, 800.0);
        assert_eq!(h, 600.0);
    }
}

#[cfg(test)]
mod canvas_display_tests {
    use super::*;

    /// R3268 canvas 显示链路：canvas 元素（带 data-zw-canvas-ctx 属性）+ registry
    /// 预填 ctx → painter 产出 ImagePrimitive + canvas_images（像素快照）。
    #[test]
    fn canvas_element_bridges_to_image_primitive() {
        let registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
            std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        // 预填 ctx（模拟 JS getContext 后的状态）：2×2 画布，红像素
        {
            let mut reg = registry.lock().unwrap();
            reg.contexts.insert(1, zero_canvas::CanvasContext::new(2, 2));
            let ctx = reg.contexts.get_mut(&1).unwrap();
            // fillRect 便捷法不写 pixel_buffer——按 shim 路径：beginPath+rect+fill
            ctx.set_fill_color(zero_render_foundation::color::Color::rgba(255, 0, 0, 255));
            ctx.begin_path();
            ctx.move_to(0.0, 0.0);
            ctx.line_to(2.0, 0.0);
            ctx.line_to(2.0, 2.0);
            ctx.line_to(0.0, 2.0);
            ctx.close_path();
            ctx.fill(); // path-based 写 pixel_buffer
        }
        let mut pipeline = RenderPipeline::new(100.0, 100.0);
        pipeline.set_canvas_registry(Some(registry));
        let html = r#"<html><body><canvas data-zw-canvas-ctx="1" width="2" height="2"></canvas></body></html>"#;
        let result = pipeline.render_html(html, "");
        // ImagePrimitive：image_key = ctx_id = 1
        let has_canvas_image = result
            .display_list
            .primitives
            .images
            .iter()
            .any(|img| img.image_key.0 == 1);
        assert!(has_canvas_image, "应产出 canvas ImagePrimitive（key=1）");
        // canvas_images：像素快照
        assert_eq!(result.canvas_images.len(), 1, "应产出 canvas 像素快照");
        let (ctx_id, w, h, rgba) = &result.canvas_images[0];
        assert_eq!((*ctx_id, *w, *h), (1, 2, 2));
        assert_eq!(&rgba[..4], &[255, 0, 0, 255], "快照应含红像素");
    }

    /// 无内容画布（全透明）→ 不产出图元（snapshot_rgba None）。
    #[test]
    fn empty_canvas_produces_no_primitive() {
        let registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
            std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        registry
            .lock()
            .unwrap()
            .contexts
            .insert(1, zero_canvas::CanvasContext::new(2, 2));
        let mut pipeline = RenderPipeline::new(100.0, 100.0);
        pipeline.set_canvas_registry(Some(registry));
        let html = r#"<html><body><canvas data-zw-canvas-ctx="1" width="2" height="2"></canvas></body></html>"#;
        let result = pipeline.render_html(html, "");
        assert!(result.canvas_images.is_empty(), "空白画布不应产出图元（无内容快照）");
    }
}

#[cfg(test)]
mod video_frame_display_tests {
    use super::*;

    /// media-playback M1b：`<video src>`（解码尺寸已注入）→ ImagePrimitive
    ///（key = image_resource_key(src)）——canvas/img 同款两段式上屏通路。
    #[test]
    fn video_with_src_bridges_to_image_primitive() {
        let mut pipeline = RenderPipeline::new(400.0, 300.0);
        let src = "sample.webm";
        let key = crate::paint::image_resource_key(src, None);
        pipeline.set_image_sizes(std::iter::once((key, (320.0f32, 240.0f32))).collect());
        let html = format!(r#"<html><body><video src="{src}" style="width:320px;height:240px"></video></body></html>"#);
        let result = pipeline.render_html(&html, "");
        let img = result
            .display_list
            .primitives
            .images
            .iter()
            .find(|img| img.image_key.0 == key)
            .expect("video 应产出 ImagePrimitive");
        // 固有尺寸注入后按 1:1 绘制（320x240 内容区）。
        assert!(
            (img.rect.right() - img.rect.left() - 320.0).abs() < 0.5
                && (img.rect.bottom() - img.rect.top() - 240.0).abs() < 0.5,
            "video 帧应按固有尺寸绘制，got {:?}",
            img.rect
        );
    }

    /// 无解码像素（image_sizes 无该 key）→ 无图元——占位行为不变（零回归面）。
    #[test]
    fn video_without_decoded_pixels_produces_no_primitive() {
        let mut pipeline = RenderPipeline::new(400.0, 300.0);
        let html = r#"<html><body><video src="sample.webm" style="width:320px;height:240px"></video></body></html>"#;
        let result = pipeline.render_html(html, "");
        assert!(
            result.display_list.primitives.images.is_empty(),
            "无解码像素时不应产出 video ImagePrimitive"
        );
    }

    /// 无 src → 无图元（video 元素无资源可绘）。
    #[test]
    fn video_without_src_produces_no_primitive() {
        let mut pipeline = RenderPipeline::new(400.0, 300.0);
        let html = r#"<html><body><video style="width:320px;height:240px"></video></body></html>"#;
        let result = pipeline.render_html(html, "");
        assert!(result.display_list.primitives.images.is_empty(), "无 src 不应产出图元");
    }

    /// M1b 布局面：解码尺寸注入后 video 进 intrinsic sizes（build_img_intrinsic_all
    /// video 段）——auto 尺寸 video 的布局盒应取得固有尺寸而非占位 300x150。
    #[test]
    fn video_intrinsic_size_feeds_layout() {
        let mut pipeline = RenderPipeline::new(400.0, 300.0);
        let src = "sample.webm";
        let key = crate::paint::image_resource_key(src, None);
        pipeline.set_image_sizes(std::iter::once((key, (320.0f32, 240.0f32))).collect());
        let html = format!(r#"<html><body><video src="{src}"></video></body></html>"#);
        let result = pipeline.render_html(&html, "");
        // 布局树中存在尺寸 320x240 的盒（video 元素盒，replaced sizing）。
        fn walk(b: &zero_layout_engine::types::LayoutBox, out: &mut Vec<(f32, f32)>) {
            out.push((b.content_width, b.content_height));
            for c in &b.children {
                walk(c, out);
            }
        }
        let mut dims = Vec::new();
        walk(&result.layout.root, &mut dims);
        assert!(
            dims.iter()
                .any(|&(w, h)| (w - 320.0).abs() < 0.5 && (h - 240.0).abs() < 0.5),
            "video 盒应取得解码固有尺寸 320x240，got {dims:?}"
        );
    }
}

#[cfg(test)]
mod css_image_url_tests {
    use super::*;

    #[test]
    fn extract_css_image_urls_collects_background_and_list() {
        let css = r#"
            .hero { background-image: url("/img/bg.png"); }
            ul { list-style-image: url('bullet.png'); }
        "#;
        let urls = extract_css_image_urls(css);
        assert_eq!(urls, vec!["/img/bg.png", "bullet.png"]);
    }

    #[test]
    fn extract_css_image_urls_skips_font_face_and_data() {
        let css = r#"
            @font-face { font-family: x; src: url(font.woff2) format('woff2'); }
            .a { background-image: url(real.png); }
            .b { background-image: url(data:image/png;base64,iVBOR=); }
        "#;
        let urls = extract_css_image_urls(css);
        // 字体 url 排除（字体路径单独抓取）；data: 自 R5357 起纳入（fetch 层
        // decode_data_uri + key 与 painter 查找一致）——此前 R1794 过滤在调用方
        // R1987 补齐 data: 解码后成为陈旧缺口，CSS data: 图片整图静默不绘。
        assert_eq!(urls, vec!["real.png", "data:image/png;base64,iVBOR="]);
    }

    /// R2411：@import 的 url() 是样式表引用，不当图片抓取（否则被当 background 重复 fetch+解码失败）。
    #[test]
    fn extract_css_image_urls_skips_import() {
        let css = r#"
            @import url(theme.css);
            @import "reset.css";
            .a { background-image: url(bg.png); }
        "#;
        let urls = extract_css_image_urls(css);
        // @import url() 与 bare string 均排除（bare string 非 url() token 本就不被收集），
        // 仅保留真实图片 bg.png。
        assert_eq!(urls, vec!["bg.png"]);
    }

    #[test]
    fn extract_css_image_urls_dedupes() {
        let css = "a{background-image:url(a.png)}b{background-image:url(a.png)}";
        let urls = extract_css_image_urls(css);
        assert_eq!(urls, vec!["a.png"]);
    }

    #[test]
    fn extract_css_image_urls_empty_when_no_url() {
        assert!(extract_css_image_urls(".a { color: red }").is_empty());
        assert!(extract_css_image_urls("").is_empty());
    }

    /// R2133：转义函数名 `url()`（`U\r\4c (`）与大小写变体经 tokenizer 识别——原 raw
    /// `find("url(")` 漏此形式。driving：uri-015 `background: red U\r\4c ("...")`。
    /// 内容转义（`support/\'green\ block.png`）经 tokenizer 解码，与 painter key 对齐。
    #[test]
    fn extract_css_image_urls_handles_escaped_function_name() {
        let css = r#"
            .a { background: red U\r\4c ("support/swatch-green.png"); }
            .b { background: URL(img.png); }
            .c { background: url(support/\'green\ block.png); }
        "#;
        let urls = extract_css_image_urls(css);
        assert!(
            urls.iter().any(|u| u == "support/swatch-green.png"),
            "escaped function name U\\r\\4c ( should be detected: {urls:?}"
        );
        assert!(urls.iter().any(|u| u == "img.png"), "URL( case: {urls:?}");
        // 内容转义经解码 → "support/'green block.png"（与 painter 一致）。
        assert!(
            urls.iter().any(|u| u == "support/'green block.png"),
            "escaped content decoded: {urls:?}"
        );
    }

    #[test]
    fn extract_html_style_text_collects_inline_blocks() {
        let html = r#"<html><head>
            <style>.a { background-image: url(a.png) }</style>
            </head><body>
            <style>.b { background-image: url(b.png) }</style>
            <p>not css</p>
            </body></html>"#;
        let text = extract_html_style_text(html);
        assert!(text.contains("a.png"), "应含首个 style 块: {text}");
        assert!(text.contains("b.png"), "应含第二个 style 块: {text}");
    }

    /// R1796：inline `style=` 属性内的 CSS（含 `url()`）亦被收集。
    #[test]
    fn extract_html_style_text_collects_inline_style_attrs() {
        let html = r#"<html><body>
            <div style="background-image: url('hero.png')"></div>
            <span style="color: red">no image</span>
            </body></html>"#;
        let text = extract_html_style_text(html);
        assert!(text.contains("hero.png"), "应含 inline style= 属性内 url(): {text}");
    }

    #[test]
    fn extract_html_style_text_empty_when_no_style() {
        let html = "<html><body><p>no styles</p></body></html>";
        assert!(extract_html_style_text(html).is_empty());
    }

    /// R1796：端到端——inline `style=` 中的 `url()` 经 extract_css_image_urls 提取。
    #[test]
    fn extract_css_image_urls_from_inline_style_attr() {
        let html = r#"<html><body>
            <div style="background-image: url(bg.png)"></div>
            </body></html>"#;
        let css = extract_html_style_text(html);
        let urls = extract_css_image_urls(&css);
        assert_eq!(urls, vec!["bg.png"]);
    }

    /// R2134：extract_html_css_image_urls 逐块 EOF 边界——块尾未终止 url() 由 EOF 闭合
    /// 恢复为干净 url 且不吞第二块。回归锚：923f91cda 把块间分隔符括进注释（parser 侧
    /// 字体门禁防错误恢复吞噬）后，拼接扫描下 tokenizer 的 consume_url 要求块界换行后
    /// 下一非空白字符恰为 `)`，注释分隔符不可见即把块尾 url 判 bad-url 丢弃。
    #[test]
    fn extract_html_css_image_urls_recovers_unterminated_url_at_block_end() {
        // 未终止带引号 url（块末 EOF 闭合）+ 第二块不受牵连
        let html = concat!(
            r#"<style>.one { background: url("support/swatch-green.png</style>"#,
            r#"<style>.two { background: url(support/swatch-red.png) }</style>"#,
        );
        let urls = extract_html_css_image_urls(html);
        assert_eq!(urls, vec!["support/swatch-green.png", "support/swatch-red.png"]);

        // 未终止无引号 url 同样 EOF 闭合
        let html2 = r#"<style>.three { background: url(support/swatch-green.png</style>"#;
        assert_eq!(extract_html_css_image_urls(html2), vec!["support/swatch-green.png"]);
    }

    /// extract_html_css_image_urls 跨块去重保首次出现序（与拼接扫描的全局去重等价）。
    #[test]
    fn extract_html_css_image_urls_dedupes_across_blocks() {
        let html = r#"<html><body><style>.a { background: url(x.png) }</style>
            <div style="background: url(y.png); border-image-source: url(x.png)"></div>
            </body></html>"#;
        let urls = extract_html_css_image_urls(html);
        assert_eq!(urls, vec!["x.png", "y.png"]);
    }

    /// R2419：srcset 首 URL 提取（逗号分隔候选，每候选首 token = URL）。
    #[test]
    fn srcset_first_url_parses_first_candidate() {
        assert_eq!(srcset_first_url("a.jpg 1x, b.jpg 2x").as_deref(), Some("a.jpg"));
        assert_eq!(srcset_first_url("a.jpg").as_deref(), Some("a.jpg"));
        assert_eq!(srcset_first_url("  c.png 480w, d.png 800w  ").as_deref(), Some("c.png"));
        assert!(srcset_first_url("").is_none());
        assert!(srcset_first_url("  ").is_none());
        // s246：spec URL 收集口径——URL 内逗号合法（data: URL header 分隔逗号
        // `svg+xml,` 不切组；旧 split(',') 曾把首候选错切为截断 URL）。组尾
        // 逗号仍剥（`a.png,` 形态）。
        // https://html.spec.whatwg.org/multipage/images.html#parse-a-srcset-attribute
        assert_eq!(
            srcset_first_url("data:image/svg+xml,<svg%20xmlns='http://www.w3.org/2000/svg'%20width='20'></svg> 2x")
                .as_deref(),
            Some("data:image/svg+xml,<svg%20xmlns='http://www.w3.org/2000/svg'%20width='20'></svg>"),
            "data: URL header 逗号不切组（URL 到空白停）"
        );
        assert_eq!(
            srcset_first_url("data:,a").as_deref(),
            Some("data:,a"),
            "空 header data: 整串单候选"
        );
    }

    /// R2419：srcset-only `<img>`（无 src）经 extract_img_resources 回退到 srcset 首 URL。
    #[test]
    fn extract_img_resources_falls_back_to_srcset() {
        let html = r#"<html><body>
            <img srcset="hi.jpg 1x, hi2.jpg 2x">
            <img src="real.jpg">
            <img srcset="narrow.jpg 480w, wide.jpg 800w" loading="lazy">
            </body></html>"#;
        let imgs = extract_img_resources(html);
        assert_eq!(imgs.len(), 3, "{imgs:?}");
        assert_eq!(imgs[0].src, "hi.jpg", "srcset-only 用首 URL");
        assert!(!imgs[0].lazy, "无 loading=lazy");
        assert_eq!(imgs[1].src, "real.jpg", "src 优先于 srcset");
        assert_eq!(imgs[1].fetchpriority, None);
        assert_eq!(imgs[2].src, "narrow.jpg", "srcset-only 用首 URL + lazy 保留");
        assert!(imgs[2].lazy, "loading=lazy 保留");
    }

    #[test]
    fn extract_img_resources_keeps_fetchpriority() {
        let imgs = extract_img_resources(r#"<img src="hero.jpg" fetchpriority="high">"#);
        assert_eq!(imgs.len(), 1);
        assert_eq!(imgs[0].fetchpriority.as_deref(), Some("high"));
    }
}

#[cfg(test)]
mod font_face_extract_tests {
    use super::*;

    /// FR-001：多 @font-face 提取 (family, sources)，family 去引号、sources 按序、format() 忽略。
    #[test]
    fn extract_font_faces_family_and_sources() {
        let css = r#"
            @font-face {
                font-family: "JetBrains Mono";
                src: url(jb.woff2) format("woff2"), url(jb.ttf);
            }
            @font-face { font-family: 'Title'; src: url(t.woff); }
            p { color: red; }
        "#;
        let faces = extract_font_faces(css);
        assert_eq!(
            faces,
            vec![
                (
                    "JetBrains Mono".to_string(),
                    vec!["jb.woff2".to_string(), "jb.ttf".to_string()],
                    None,
                    false,
                    None,
                    None,
                    zero_css_parser::values::FontFeatureSettingsValue::Normal,
                    zero_css_parser::values::FontVariationSettingsValue::Normal,
                    Vec::new(),
                ),
                (
                    "Title".to_string(),
                    vec!["t.woff".to_string()],
                    None,
                    false,
                    None,
                    None,
                    zero_css_parser::values::FontFeatureSettingsValue::Normal,
                    zero_css_parser::values::FontVariationSettingsValue::Normal,
                    Vec::new(),
                ),
            ],
            "family dequoted; sources ordered; format() ignored; non-font-face rules skipped"
        );
    }

    /// extract_font_faces 返回 weight、style 与 stretch 描述符。
    #[test]
    fn extract_font_faces_returns_weight_and_style() {
        let css = r#"
            @font-face { font-family: "Bold"; src: url(b.woff); font-weight: bold; }
            @font-face {
                font-family: "Reg";
                src: url(r.woff);
                font-stretch: condensed;
                size-adjust: 150%;
            }
            @font-face { font-family: "Italic"; src: url(i.woff); font-style: italic; }
            @font-face { font-family: "Oblique"; src: url(o.woff); font-style: oblique; }
        "#;
        let faces = extract_font_faces(css);
        assert_eq!(
            faces,
            vec![
                (
                    "Bold".to_string(),
                    vec!["b.woff".to_string()],
                    Some(700),
                    false,
                    None,
                    None,
                    zero_css_parser::values::FontFeatureSettingsValue::Normal,
                    zero_css_parser::values::FontVariationSettingsValue::Normal,
                    Vec::new(),
                ),
                (
                    "Reg".to_string(),
                    vec!["r.woff".to_string()],
                    None,
                    false,
                    Some(75.0),
                    Some(1.5),
                    zero_css_parser::values::FontFeatureSettingsValue::Normal,
                    zero_css_parser::values::FontVariationSettingsValue::Normal,
                    Vec::new(),
                ),
                (
                    "Italic".to_string(),
                    vec!["i.woff".to_string()],
                    None,
                    true,
                    None,
                    None,
                    zero_css_parser::values::FontFeatureSettingsValue::Normal,
                    zero_css_parser::values::FontVariationSettingsValue::Normal,
                    Vec::new(),
                ),
                (
                    "Oblique".to_string(),
                    vec!["o.woff".to_string()],
                    None,
                    true,
                    None,
                    None,
                    zero_css_parser::values::FontFeatureSettingsValue::Normal,
                    zero_css_parser::values::FontVariationSettingsValue::Normal,
                    Vec::new(),
                ),
            ]
        );
    }

    /// FR-001：无 @font-face 返回空 Vec（解析失败/无规则同样为空）。
    #[test]
    fn extract_font_faces_empty() {
        assert!(extract_font_faces("p { color: red; }").is_empty());
        assert!(extract_font_faces("").is_empty());
    }

    /// R3881：条件块（@media/@supports）内条件成立的 @font-face 须提取，
    /// 条件不成立的须排除（CSS Conditional 3 §contents-of）。
    /// driving: at-supports-content-002、at-media-content-002。
    #[test]
    fn extract_font_faces_in_conditional_blocks() {
        let css = r#"
            @supports (color: blue) {
                @font-face { font-family: 'CondYes'; src: url(yes.woff); }
            }
            @supports not (color: blue) {
                @font-face { font-family: 'CondNo'; src: url(no.woff); }
            }
            @media all {
                @font-face { font-family: 'MediaYes'; src: url(media.woff); }
            }
            @media not all {
                @font-face { font-family: 'MediaNo'; src: url(media-no.woff); }
            }
        "#;
        let faces = extract_font_faces(css);
        let families: Vec<&str> = faces.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(
            families,
            vec!["CondYes", "MediaYes"],
            "仅条件成立的块内 @font-face 生效"
        );
    }

    /// FR-001：纯投影——extract_font_faces 输出与直接解析 FontFaceRule 一致（不额外过滤）。
    /// data:/local() 的过滤由抓取层负责，本函数只透传 css-parser 结果。
    #[test]
    fn extract_font_faces_matches_direct_parse() {
        use zero_css_parser::ast::Rule as CssRule;
        use zero_css_parser::values::types::FontStyleValue;
        let css = r#"@font-face { font-family: X; src: url(a.woff) format("woff"), url(b.ttf); }"#;
        let direct = zero_css_parser::Parser::parse_stylesheet(css)
            .rules
            .iter()
            .filter_map(|r| match r {
                CssRule::FontFace(ff) => {
                    let is_italic = matches!(
                        ff.style,
                        Some(FontStyleValue::Italic) | Some(FontStyleValue::Oblique(_))
                    );
                    Some((
                        ff.family.clone(),
                        ff.sources.clone(),
                        ff.weight,
                        is_italic,
                        ff.stretch,
                        ff.size_adjust,
                        ff.feature_settings.clone(),
                        ff.variation_settings.clone(),
                        ff.unicode_ranges.clone(),
                    ))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(extract_font_faces(css), direct);
    }

    /// extract_used_font_families：font-family 声明 + `font` 简写展开 + 引号/大小写归一；
    /// `@font-face` 自身的 font-family 是声明名，不计入使用。
    #[test]
    fn extract_used_font_families_collects_longhand_and_shorthand() {
        let css = r#"
            @font-face { font-family: DeclaredNotUsed; src: url(d.woff); }
            body { font-family: Inter, "JetBrains Mono", sans-serif; }
            code { FONT-FAMILY: 'MonoSC'; }
            h1 { font: italic 700 16px/1.5 Zillaslab, serif; }
            @media (min-width: 600px) { .r { font-family: MediaFont; } }
        "#;
        let used = extract_used_font_families(css);
        for family in ["inter", "jetbrains mono", "monosc", "zillaslab", "mediafont"] {
            assert!(used.may_reference(family), "应含 {family}: {used:?}");
        }
        assert!(
            !used.may_reference("declarednotused"),
            "@font-face 声明名不是使用: {used:?}"
        );
    }

    /// extract_used_font_families_in_context：非匹配 @media 不计入；同选择器后声明
    /// （同重要性或更高 !important）覆盖先前 font-family 声明。
    #[test]
    fn extract_used_font_families_media_and_cascade_override() {
        let css = r#"
            html,body { font-family: PingFang SC, HarmonyOS_Regular, sans-serif !important; }
            @media (max-resolution: 1dppx) {
                html,body { font-family: -apple-system, Microsoft YaHei, sans-serif !important; }
            }
            @media (max-width: 100px) { .narrow { font-family: NarrowFont; } }
            .keep { font-family: KeepFont; }
        "#;
        let ctx = zero_css_parser::media_query::MediaContext::new(1280.0, 800.0);
        let used = extract_used_font_families_in_context(css, &ctx);
        assert!(used.may_reference("microsoft yahei"), "{used:?}");
        assert!(
            !used.may_reference("harmonyos_regular"),
            "被同级 !important 覆盖的族不应计入: {used:?}"
        );
        assert!(
            !used.may_reference("narrowfont"),
            "未匹配 @media 的声明不应计入: {used:?}"
        );
        assert!(used.may_reference("keepfont"));
    }

    /// extract_used_font_families：条件块（@supports/@layer/@container）保守展开。
    #[test]
    fn extract_used_font_families_walks_conditional_blocks_unconditionally() {
        let css = r#"
            @supports not (display: grid) { .a { font-family: LegacyFont; } }
            @layer ui { .b { font-family: LayerFont; } }
            @container (width > 100px) { .c { font-family: ContainerFont; } }
            @keyframes spin { from { font-family: KeyframeFont; } }
        "#;
        let used = extract_used_font_families(css);
        for family in ["legacyfont", "layerfont", "containerfont", "keyframefont"] {
            assert!(used.may_reference(family), "条件块内声明应计入: {used:?}");
        }
    }

    /// D1/TV-01：含 var() 的声明（font-family 与 font 简写）静态不可解析——
    /// parse_font_family 对含 `(` 的值整声明拒绝，连逗号列表中合法兄弟族名也会丢，
    /// 故必须在解析前检测并标记「可能引用任何已声明族」：var() 间接引用的 face 与
    /// 同页其他已声明 face 均不得按族名跳过；无 var() 时集合保持精确（不污染）。
    #[test]
    fn extract_used_font_families_var_reference_marks_unresolvable() {
        let css = r#"
            @font-face { font-family: VarFace; src: url(v.woff); }
            @font-face { font-family: SiblingFace; src: url(s.woff); }
            :root { --sans: VarFace; }
            p { font-family: var(--sans); }
            q { font-family: SiblingFace, var(--mixed); }
            h1 { font: 16px var(--shorthand-face); }
        "#;
        let used = extract_used_font_families(css);
        for family in ["varface", "siblingface", "shorthand-face"] {
            assert!(
                used.may_reference(family),
                "var() 污染下已声明族应视为可能使用: {used:?}"
            );
        }
        // 精确性对照：无 var() 的声明不触发保守标记。
        let precise =
            extract_used_font_families("@font-face { font-family: Other; src: url(o.woff); } p { font-family: Only; }");
        assert!(precise.may_reference("only"));
        assert!(!precise.may_reference("other"), "无 var() 时保持精确: {precise:?}");
    }

    /// TV-02：unicode-range 描述符边界语义（CSS Fonts 4 §4.5，
    /// https://drafts.csswg.org/css-fonts-4/#unicode-range-desc）——端点为闭区间
    /// （inclusive start and end codepoints）、`?` 通配展开为 0/F 端点、单个非法值
    /// 使**整条声明被忽略**（face 视为无范围限制）。
    #[test]
    fn extract_font_faces_unicode_range_boundary_semantics() {
        let ranges_of = |value: &str| {
            extract_font_faces(&format!(
                "@font-face {{ font-family: F; src: url(f.woff); unicode-range: {value}; }}"
            ))
            .first()
            .and_then(|(_, _, _, _, _, _, _, _, ranges)| (!ranges.is_empty()).then(|| ranges.clone()))
            .unwrap_or_default()
        };
        // 闭区间端点：单码点与 start-end 均含端点。
        assert_eq!(ranges_of("U+416"), vec![(0x416, 0x416)]);
        assert_eq!(ranges_of("U+40-41"), vec![(0x40, 0x41)]);
        // `?` 通配：尾缀与首缀均合法（U+??? = U+0000-0FFF），展开 0/F。
        assert_eq!(ranges_of("U+4??"), vec![(0x400, 0x4FF)]);
        assert_eq!(ranges_of("U+???"), vec![(0x0, 0xFFF)]);
        // 十六进制数字大小写不敏感。
        assert_eq!(ranges_of("U+4fF"), vec![(0x4FF, 0x4FF)]);
        // 非法值整条声明被忽略 → 空列表（face 无范围限制）：
        for invalid in ["U+GG", "U+500-400", "U+110000", "U+??????", "U+400-4FF, U+GG"] {
            assert!(ranges_of(invalid).is_empty(), "非法 range 应整条忽略: {invalid}");
        }
    }

    /// extract_html_text：只收渲染可见文本，跳过脚本/样式/注释/隐藏子树。
    #[test]
    fn extract_html_text_collects_visible_text_only() {
        let html = r#"<html><head><title>head title</title><style>.x{content:"css-only-text"}</style></head>
            <body>
                <p>latin only</p>
                <script>var s="Привет";</script>
                <!-- comment text -->
                <template><span>template text</span></template>
                <noscript><p>noscript text</p></noscript>
                <div hidden>hidden attr text</div>
                <div style="color: red; display: none !important">hidden style text</div>
                <div style="display:inline">visible style text</div>
            </body></html>"#;
        let text = extract_html_text(html);
        for expected in ["latin only", "visible style text"] {
            assert!(text.contains(expected), "可见文本应纳入 {expected:?}: {text:?}");
        }
        for skipped in [
            "head title",
            "css-only-text",
            "Привет",
            "comment text",
            "template text",
            "noscript text",
            "hidden attr text",
            "hidden style text",
        ] {
            assert!(!text.contains(skipped), "非渲染文本不应纳入 {skipped:?}: {text:?}");
        }
    }

    /// html_has_dynamic_font_sources：只有脚本实际触达字体 API 才算动态来源；
    /// 静态 style 属性与不含字体 API 的普通脚本不构成动态来源。
    #[test]
    fn html_has_dynamic_font_sources_requires_font_api_in_script() {
        assert!(!html_has_dynamic_font_sources(
            r#"<html><body><p style="font-family: InlineFont">hi</p></body></html>"#
        ));
        assert!(!html_has_dynamic_font_sources(
            r#"<html><body><p>hi</p><script>window.data = { count: 1 };</script></body></html>"#
        ));
        assert!(html_has_dynamic_font_sources(
            r#"<html><body><script>document.body.style.fontFamily = "X";</script></body></html>"#
        ));
        assert!(html_has_dynamic_font_sources(
            r#"<html><body><script>const f = new FontFace("X", "url(x.woff2)"); document.fonts.add(f);</script></body></html>"#
        ));
    }

    /// @import URL 提取（`url()` 与 bare string 两种形式，按序，媒体查询忽略）。
    #[test]
    fn extract_import_urls_collects_urls() {
        let css = r#"
            @import url(theme.css);
            @import "reset.css" screen, print;
            p { color: red; }
        "#;
        assert_eq!(
            extract_import_urls(css),
            vec!["theme.css".to_string(), "reset.css".to_string()],
            "url() 与 bare string 均提取，媒体查询忽略"
        );
    }

    #[test]
    fn extract_import_urls_empty_when_none() {
        assert!(extract_import_urls("p { color: red; }").is_empty());
        assert!(extract_import_urls("").is_empty());
    }
}

#[cfg(test)]
mod print_page_divider_tests {
    use super::*;
    use zero_css_parser::media_query::MediaType;
    use zero_layout_engine::LayoutBox;

    /// 构造 layout 根，高度 = `height`（其余 default）。
    fn root_with_height(height: f32) -> LayoutBox {
        LayoutBox {
            height,
            ..Default::default()
        }
    }

    /// R2001 P1.5：Print 模式 + 分页启用 → extent 跨多页时每页边界加 1 条分隔线 fill。
    /// extent=2500px，A4 页高 1122.5 → ceil(2500/1122.5)=3 页 → 边界 1122.5 + 2245.0 = 2 条。
    #[test]
    fn r2001_inject_print_page_dividers_one_line_per_boundary() {
        let mut primitives = RenderPrimitives::new();
        let root = root_with_height(2500.0);
        // Print + 分页启用（env default-on；显式设 1 避并行噪声）。
        unsafe {
            std::env::set_var("ZW_PRINT_PAGINATE", "1");
        }
        inject_print_page_dividers(&mut primitives, MediaType::Print, 800.0, &root, 1122.5);
        unsafe {
            std::env::remove_var("ZW_PRINT_PAGINATE");
        }
        assert_eq!(primitives.fills.len(), 2, "3 页 → 2 条内部页边界分隔线");
        // 第 1 条分隔线 y ≈ A4 页高 1122.5，full-width 800，厚 2。
        let first = &primitives.fills[0];
        assert!(
            (first.rect.origin.y - 1122.5).abs() < 0.1,
            "首条 y≈1122.5, got {}",
            first.rect.origin.y
        );
        assert!((first.rect.size.width - 800.0).abs() < 0.1, "full-width 800");
        assert!((first.rect.size.height - 2.0).abs() < 0.1, "厚度 2px");
    }

    /// R2001 P1.5：Screen 模式 → 零分隔线（零回归核心不变量）。
    #[test]
    fn r2001_inject_print_page_dividers_screen_zero_dividers() {
        let mut primitives = RenderPrimitives::new();
        let root = root_with_height(2500.0);
        inject_print_page_dividers(&mut primitives, MediaType::Screen, 800.0, &root, 1122.5);
        assert_eq!(primitives.fills.len(), 0, "Screen 模式不得加分隔线");
    }

    /// R2001 P1.5：单页（extent ≤ 页高）→ 无内部页边界 → 零分隔线。
    #[test]
    fn r2001_inject_print_page_dividers_single_page_none() {
        let mut primitives = RenderPrimitives::new();
        let root = root_with_height(800.0); // < 1122.5 → 单页
        unsafe {
            std::env::set_var("ZW_PRINT_PAGINATE", "1");
        }
        inject_print_page_dividers(&mut primitives, MediaType::Print, 800.0, &root, 1122.5);
        unsafe {
            std::env::remove_var("ZW_PRINT_PAGINATE");
        }
        assert_eq!(primitives.fills.len(), 0, "单页无内部页边界");
    }
}

#[cfg(test)]
mod print_page_size_tests {
    use super::*;
    use zero_css_parser::Parser;

    /// R2010 P4：`@page { size }` 解析后的页高经 `extract_print_page_geometry` 提取，
    /// 覆盖默认 A4。letter (11in) = 1056px。
    #[test]
    fn r2010_extract_print_page_height_letter_overrides_a4_default() {
        let ws = vec![Parser::parse_stylesheet("@page { size: letter; }")];
        let (_w, h, _mt, _mr, _mb, _ml) = extract_print_page_geometry(&ws, None);
        assert!((h - 1056.0).abs() < 0.1, "letter height 1056, got {h}");
    }

    /// T61：用户打印设置（横向 + mm 边距）在无 `@page` 时生效——横向 = A4 宽高互换，
    /// mm 边距按 96dpi 换算且四边同值。
    #[test]
    fn t61_user_setup_applies_without_at_page() {
        let ws: Vec<zero_css_parser::Stylesheet> = vec![];
        let user = PrintPageSetup {
            orientation: PrintOrientation::Landscape,
            margin_mm: 10.0,
        };
        let (w, h, mt, mr, mb, ml) = extract_print_page_geometry(&ws, Some(&user));
        let a4_w = zero_layout_engine::print_pagination::PRINT_PAGE_WIDTH_A4;
        let a4_h = zero_layout_engine::print_pagination::PRINT_PAGE_HEIGHT_A4;
        assert!((w - a4_h).abs() < 0.1, "landscape width = A4 height, got {w}");
        assert!((h - a4_w).abs() < 0.1, "landscape height = A4 width, got {h}");
        let ten_mm = 10.0 / 25.4 * 96.0;
        assert!(
            (mt - ten_mm).abs() < 0.1 && (mr - ten_mm).abs() < 0.1,
            "uniform 10mm margin, got ({mt},{mr})"
        );
        assert!(
            (mb - ten_mm).abs() < 0.1 && (ml - ten_mm).abs() < 0.1,
            "uniform 10mm margin, got ({mb},{ml})"
        );
    }

    /// T61：`@page { size; margin }` 显式声明优先于用户设置（CSS Paged Media：作者声明
    /// 覆盖宿主 UI 默认）。
    #[test]
    fn t61_at_page_explicit_wins_over_user_setup() {
        let ws = vec![Parser::parse_stylesheet("@page { size: letter; margin: 2cm; }")];
        let user = PrintPageSetup {
            orientation: PrintOrientation::Landscape,
            margin_mm: 10.0,
        };
        let (w, h, mt, _mr, mb, _ml) = extract_print_page_geometry(&ws, Some(&user));
        assert!((w - 816.0).abs() < 0.1, "@page letter width 816 wins, got {w}");
        assert!((h - 1056.0).abs() < 0.1, "@page letter height 1056 wins, got {h}");
        let two_cm = 2.0 * 96.0 / 2.54;
        assert!(
            (mt - two_cm).abs() < 0.1 && (mb - two_cm).abs() < 0.1,
            "@page margin wins, got ({mt},{mb})"
        );
    }

    /// T61：`@page` 只声明 size 时用户 margin 仍补缺（分量级优先，非整规则互斥）。
    #[test]
    fn t61_user_margin_fills_when_page_size_only() {
        let ws = vec![Parser::parse_stylesheet("@page { size: A4; }")];
        let user = PrintPageSetup {
            orientation: PrintOrientation::Portrait,
            margin_mm: 5.0,
        };
        let (w, _h, mt, _mr, _mb, _ml) = extract_print_page_geometry(&ws, Some(&user));
        let a4_w = zero_layout_engine::print_pagination::PRINT_PAGE_WIDTH_A4;
        assert!((w - a4_w).abs() < 0.1, "@page size wins");
        let five_mm = 5.0 / 25.4 * 96.0;
        assert!((mt - five_mm).abs() < 0.1, "user margin fills unset margin, got {mt}");
    }

    /// T61：负边距按 0 处理（外部可控值封顶，guidelines #21）。
    #[test]
    fn t61_user_negative_margin_clamped_to_zero() {
        let ws: Vec<zero_css_parser::Stylesheet> = vec![];
        let user = PrintPageSetup {
            orientation: PrintOrientation::Portrait,
            margin_mm: -3.0,
        };
        let (_w, _h, mt, mr, mb, ml) = extract_print_page_geometry(&ws, Some(&user));
        assert_eq!((mt, mr, mb, ml), (0.0, 0.0, 0.0, 0.0), "negative margin clamps to 0");
    }

    /// 无 @page 或 size 无效 → 回退默认 A4 高（PRINT_PAGE_HEIGHT_A4 = 1122.5）。
    #[test]
    fn r2010_extract_print_page_height_defaults_to_a4() {
        let ws = vec![Parser::parse_stylesheet("@page { margin: 2cm; } div { color: red; }")];
        let (_w, h, _mt, _mr, _mb, _ml) = extract_print_page_geometry(&ws, None);
        assert!((h - 1122.5).abs() < 0.1, "no size → A4 default 1122.5, got {h}");
        let empty: Vec<zero_css_parser::Stylesheet> = vec![];
        let (_w0, h0, _, _, _, _) = extract_print_page_geometry(&empty, None);
        assert!((h0 - 1122.5).abs() < 0.1, "empty → A4 default, got {h0}");
    }

    /// R2011：`@page { margin }` 解析为垂直边距注入分页内容区（top/bottom）。1 值简写 = 四边同。
    #[test]
    fn r2011_extract_print_page_margin_vertical() {
        let ws = vec![Parser::parse_stylesheet("@page { size: A4; margin: 2cm; }")];
        let (_w, h, mt, _mr, mb, _ml) = extract_print_page_geometry(&ws, None);
        assert!((h - 1122.5).abs() < 1.0, "A4 height");
        let two_cm = 2.0 * 96.0 / 2.54;
        assert!((mt - two_cm).abs() < 0.1, "margin-top 2cm, got {mt}");
        assert!((mb - two_cm).abs() < 0.1, "margin-bottom 2cm, got {mb}");
    }

    /// R2011：2 值 margin 简写 `(top bottom, right left)` → top/bottom = 第 1 值。
    #[test]
    fn r2011_extract_print_page_margin_two_value() {
        let ws = vec![Parser::parse_stylesheet("@page { margin: 100px 50px; }")];
        let (_w, _h, mt, _mr, mb, _ml) = extract_print_page_geometry(&ws, None);
        assert!((mt - 100.0).abs() < 0.1, "margin-top = 100px (1st value), got {mt}");
        assert!((mb - 100.0).abs() < 0.1, "margin-bottom = 100px (1st value), got {mb}");
    }

    /// R2011：无 margin → 边距默认 0（旧行为，零行为变更）。
    #[test]
    fn r2011_extract_print_page_margin_defaults_zero() {
        let ws = vec![Parser::parse_stylesheet("@page { size: A4; }")];
        let (_w, _h, mt, _mr, mb, _ml) = extract_print_page_geometry(&ws, None);
        assert_eq!((mt, mb), (0.0, 0.0), "no margin → (0, 0)");
    }

    /// R2013 layout-width-for-print：`@page { size }` 解析页宽注入。A4 默认宽 ≈793.7；
    /// `size: letter` 宽 = 8.5in × 96 = 816px。
    #[test]
    fn r2013_extract_print_page_width_letter() {
        let ws = vec![Parser::parse_stylesheet("@page { size: letter; }")];
        let (w, _h, _mt, _mr, _mb, _ml) = extract_print_page_geometry(&ws, None);
        assert!((w - 816.0).abs() < 0.1, "letter width 816, got {w}");
    }

    /// R2013：无 size → 页宽回退默认 A4（≈793.7）。A4 = 210mm @96dpi。
    #[test]
    fn r2013_extract_print_page_width_defaults_to_a4() {
        let a4_w = 210.0 / 25.4 * 96.0;
        let ws = vec![Parser::parse_stylesheet("@page { margin: 1in; }")];
        let (w, _h, _mt, _mr, _mb, _ml) = extract_print_page_geometry(&ws, None);
        assert!((w - a4_w).abs() < 0.1, "no size → A4 default width {a4_w}, got {w}");
    }

    /// R2013：`@page { margin }` 水平边距（left/right）解析注入。3 值简写 = top, right/left, bottom。
    #[test]
    fn r2013_extract_print_page_margin_horizontal() {
        let ws = vec![Parser::parse_stylesheet("@page { size: A4; margin: 1in 2in 3in; }")];
        let (_w, _h, mt, mr, mb, ml) = extract_print_page_geometry(&ws, None);
        let inch = 96.0;
        assert!((mt - 1.0 * inch).abs() < 0.1, "margin-top 1in");
        assert!((mr - 2.0 * inch).abs() < 0.1, "margin-right 2in, got {mr}");
        assert!((mb - 3.0 * inch).abs() < 0.1, "margin-bottom 3in");
        assert!(
            (ml - 2.0 * inch).abs() < 0.1,
            "margin-left 2in (3-value = r/l), got {ml}"
        );
    }

    /// R2013：4 值 margin 简写 `(top right bottom left)` → 完整四边。
    #[test]
    fn r2013_extract_print_page_margin_four_value() {
        let ws = vec![Parser::parse_stylesheet("@page { margin: 10px 20px 30px 40px; }")];
        let (_w, _h, mt, mr, mb, ml) = extract_print_page_geometry(&ws, None);
        assert_eq!((mt, mr, mb, ml), (10.0, 20.0, 30.0, 40.0), "4-value margin TRBL");
    }

    /// R2010 P4：inject_print_page_dividers 接受自定义页高——letter=1056，extent=2500
    /// → ceil(2500/1056)=3 页 → 边界 1056 + 2112 = 2 条（非 A4 的 1122.5 + 2245）。
    #[test]
    fn r2010_dividers_use_custom_page_height() {
        use zero_css_parser::media_query::MediaType;
        use zero_layout_engine::LayoutBox;
        let mut primitives = RenderPrimitives::new();
        let root = LayoutBox {
            height: 2500.0,
            ..Default::default()
        };
        unsafe {
            std::env::set_var("ZW_PRINT_PAGINATE", "1");
        }
        inject_print_page_dividers(&mut primitives, MediaType::Print, 800.0, &root, 1056.0);
        unsafe {
            std::env::remove_var("ZW_PRINT_PAGINATE");
        }
        let ys: Vec<f32> = primitives.fills.iter().map(|f| f.rect.origin.y).collect();
        assert_eq!(primitives.fills.len(), 2, "letter: 3 pages → 2 dividers");
        assert!(
            (ys[0] - 1056.0).abs() < 0.1,
            "first boundary at letter height 1056, got {}",
            ys[0]
        );
        assert!(
            (ys[1] - 2112.0).abs() < 0.1,
            "second boundary at 2×1056=2112, got {}",
            ys[1]
        );
    }
}

#[cfg(test)]
impl RenderPipeline {
    /// R342 测试辅助：测试内无 pending 事件的断言面。
    pub(crate) fn transition_clock_pending_empty_for_test(&self) -> bool {
        self.pending_transition_events.is_empty() && self.pending_animation_events.is_empty()
    }

    /// R342 测试辅助：按给定 html/css 刷新 cached_stylesheets（模拟 `render_html` 的
    /// stylesheets 缓存步骤——测试里不经全量 render 直接同步缓存，避免 render 覆盖
    /// 手工改过的 cached_doc）。
    pub(crate) fn sync_stylesheets_for_test(&mut self, _html: &str, css: &str) {
        let doc = self.cached_doc.as_ref().expect("cached doc").borrow();
        self.cached_stylesheets =
            collect_stylesheets(&doc, css, (self.viewport_width as f64, self.viewport_height as f64));
    }
}

#[cfg(test)]
mod r4044_content_url_dim_attr_tests {
    use super::*;

    /// R4044（css-content-3 #2831 on-replaced-element）：带 HTML width/height 维度属性的
    /// replaced 元素，`content:url()` 只替换内容不改定尺寸——R2439 sizing pass 须跳过，
    /// 维度属性（presentational hint）定盒 100×100 而非图固有 100×50。
    /// driving: element-replacement-on-replaced-element（ref 页 video 100×50 → 100×100）。
    #[test]
    fn r4044_dim_attr_replaced_skips_content_url_sizing() {
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        let key = crate::paint::image_resource_key("/images/yellow.png", None);
        // yellow.png 真实固有 100×50——旧实现写入 Auto 侧把 attr 100×100 压成 100×50。
        pipeline.set_image_sizes(std::iter::once((key, (100.0f32, 50.0f32))).collect());
        let html = r#"<html><body style="margin:0">
<video poster="/images/blue.png" style="object-fit: cover; content: url(/images/yellow.png)" width=100 height=100></video>
</body></html>"#;
        let result = pipeline.render_html(html, "");
        fn walk_video(b: &zero_layout_engine::types::LayoutBox, doc: &zero_dom::Document) -> Option<(f32, f32)> {
            if let Some(id) = b.node_id
                && let Some(n) = doc.get(id)
                && let zero_dom::NodeKind::Element(e) = &n.kind
                && e.local_name() == "video"
            {
                return Some((b.width, b.height));
            }
            for c in &b.children {
                if let Some(found) = walk_video(c, doc) {
                    return Some(found);
                }
            }
            None
        }
        let (w, h) = walk_video(&result.layout.root, &zero_dom::parse_html(html)).expect("video box");
        assert!(
            (w - 100.0).abs() < 0.5 && (h - 100.0).abs() < 0.5,
            "R4044: 维度属性定的 100×100 不得被 content:url 固有 100×50 覆盖，实际 {w}×{h}"
        );
    }

    /// 对照锚：无维度属性的普通元素 content:url() 仍按图固有尺寸 sizing（R2439 既有面）。
    #[test]
    fn r4044_plain_element_content_url_keeps_intrinsic_sizing() {
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        let key = crate::paint::image_resource_key("/images/yellow.png", None);
        pipeline.set_image_sizes(std::iter::once((key, (100.0f32, 50.0f32))).collect());
        let html = r#"<html><body style="margin:0">
<span style="display: inline-block; content: url(/images/yellow.png)"></span>
</body></html>"#;
        let result = pipeline.render_html(html, "");
        fn walk_span(b: &zero_layout_engine::types::LayoutBox, doc: &zero_dom::Document) -> Option<(f32, f32)> {
            if let Some(id) = b.node_id
                && let Some(n) = doc.get(id)
                && let zero_dom::NodeKind::Element(e) = &n.kind
                && e.local_name() == "span"
            {
                return Some((b.width, b.height));
            }
            for c in &b.children {
                if let Some(found) = walk_span(c, doc) {
                    return Some(found);
                }
            }
            None
        }
        let (w, h) = walk_span(&result.layout.root, &zero_dom::parse_html(html)).expect("span box");
        assert!(
            (w - 100.0).abs() < 0.5 && (h - 50.0).abs() < 0.5,
            "R4043 既有面：无维度属性 content:url 元素按图固有尺寸（100×50），实际 {w}×{h}"
        );
    }
}

#[cfg(test)]
mod r4045_content_gradient_tests {
    use super::*;

    /// R4045（CSS Content 3 §content-property：content 接受 \<image\>）：元素
    /// content:linear-gradient → paint 发 GradientPrimitive（element-becomes-replaced-with-
    /// gradient）。driving: element-replacement-gradient（ref 页 = 同尺寸背景渐变）。
    #[test]
    fn r4045_gradient_content_emits_gradient_primitive() {
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        let html = r#"<html><head><style>
div { width: 100px; height: 100px; content: linear-gradient(purple, yellow); }
</style></head><body><div></div></body></html>"#;
        let result = pipeline.render_html(html, "");
        assert!(
            !result.display_list.primitives.gradients.is_empty(),
            "R4045: content:linear-gradient 应产出 GradientPrimitive"
        );
    }
}

#[cfg(test)]
mod r4047_abspos_margin_tests {
    use super::*;

    /// R4047（CSS2 §10.3.7/§10.6.4 abspos 定位方程）：视口-CB（顶层）absolute 的 margin
    /// 须计入定位——`top:0; left:0; margin:50px` 的盒缘 = (50,50)。taffy 0.7 对顶层
    /// absolute item 的 location 不含 margin（nested-CB 含），旧渲染丢 margin。
    /// driving: containing-block-008/010（div1 margin:50px + top:0 应落 y=50）。
    #[test]
    fn r4047_viewport_cb_abspos_margin_applied() {
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        let html = r#"<html><body style="margin:0"><div style="position:absolute; top:0; left:0; margin:50px; width:96px; height:96px; background:red"></div></body></html>"#;
        let result = pipeline.render_html(html, "");
        let bg = result
            .display_list
            .primitives
            .fills
            .iter()
            .find(|f| f.rect.right() - f.rect.left() > 50.0 && f.rect.bottom() - f.rect.top() > 50.0)
            .expect("红块 fill 图元应存在");
        assert!(
            (bg.rect.left() - 50.0).abs() < 0.5 && (bg.rect.top() - 50.0).abs() < 0.5,
            "R4047: 视口-CB abspos margin 应计入定位（盒缘 50,50），实际 {:?}",
            (bg.rect.left(), bg.rect.top())
        );
    }
}

#[cfg(test)]
mod r4159_object_intrinsic_tests {
    use super::*;

    /// R4159（HTML §4.8 embedded content）：`<object data=png>` 无 width/height 属性时，
    /// 解码位图的固有尺寸须落到布局（build_img_intrinsic_all 的 object 臂）——旧实现
    /// img_intrinsic_sizes 无 entry，tree.rs attr-only 早退 → 内容盒塌 0×0。
    /// driving: css/CSS2/margin-padding-clear/margin-border-padding-003.xht
    ///（object 固有 48×16 + border/padding 16 → div3 应 112×80）。
    #[test]
    fn r4159_object_data_intrinsic_sizes_layout() {
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        // 直接注入解码尺寸（等价 harness extract_replaced_resource_srcs 解码 48×16 PNG）。
        let key = crate::paint::image_resource_key("support/red.png", None);
        pipeline.set_image_sizes(std::iter::once((key, (48.0f32, 16.0f32))).collect());
        let html = r#"<html><head><style>
object { display: block; border: 16px solid black; padding: 16px; }
</style></head><body>
<object data="support/red.png" type="image/png"></object>
</body></html>"#;
        let result = pipeline.render_html(html, "");
        // object 内容盒应 48×16（border-box 112×80 = frame 64 + 48×16）——非塌 0×0
        let layout = result.layout;
        fn find_box(l: &zero_layout_engine::LayoutBox, w: f32, h: f32) -> bool {
            ((l.width - w).abs() < 0.5 && (l.height - h).abs() < 0.5) || l.children.iter().any(|c| find_box(c, w, h))
        }
        assert!(
            find_box(&layout.root, 112.0, 80.0),
            "R4159: object 解码固有 48×16 + border/padding 64 应 border-box 112×80（塌 0 为回归）"
        );
    }

    /// R4159 反向锚：无 width/height 属性 + 无 viewBox + 双维全缺失的 SVG data
    ///（replaced-intrinsic-002 语义：隐式 100%×100% 不可解析）不得注入 default-size
    /// bogus pixmap——object 保持塌 0 基线（红 rect 不可见）。
    #[test]
    fn r4159_object_svg_no_intrinsic_stays_collapsed() {
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        // no-ratio SVG（无 w/h、无 viewBox）：extract_image_metrics 会把它放进
        // image_sizes（pixmap 尺寸）+ image_no_ratio（(None,None)）。模拟该注入。
        let key = crate::paint::image_resource_key("support/no-dims.svg", None);
        pipeline.set_image_sizes(std::iter::once((key, (100.0f32, 100.0f32))).collect());
        pipeline.set_image_no_ratio(std::iter::once((key, (None, None))).collect());
        let html = r#"<html><head><style>
object { display: block; }
</style></head><body>
<object data="support/no-dims.svg" type="image/svg+xml"></object>
</body></html>"#;
        let result = pipeline.render_html(html, "");
        fn max_obj_box(l: &zero_layout_engine::LayoutBox) -> (f32, f32) {
            let mut best = (l.width, l.height);
            for c in &l.children {
                let b = max_obj_box(c);
                if b.0 * b.1 > best.0 * best.1 {
                    best = b;
                }
            }
            best
        }
        // 找 object 盒（唯一元素盒）：双维全缺失 → 不注入 → 塌 0×0
        fn find_obj(l: &zero_layout_engine::LayoutBox) -> Option<(f32, f32)> {
            if l.children.is_empty() {
                return Some((l.width, l.height));
            }
            l.children.iter().find_map(find_obj)
        }
        let (w, h) = find_obj(&result.layout.root).expect("object 盒应存在");
        assert!(
            w < 0.5 && h < 0.5,
            "R4159: 无固有维 SVG object 应保持塌 0（实际 {w}×{h}，max={:?}）",
            max_obj_box(&result.layout.root)
        );
    }
    /// R4160（css-sizing-4 §aspect-ratio）：`aspect-ratio: auto <ratio>` 的 `auto` 优先
    /// replaced 元素自然宽高比——ratio-only SVG（viewBox 比，无确定固有维）也算自然比。
    /// replaced-element-020：object data=SVG viewBox 1:1 + `auto 5/1` + width:100px
    /// 应 100×100（固有 1:1 胜显式 5/1），旧按显式 5/1 渲 100×20。
    #[test]
    fn r4160_object_ratio_only_svg_auto_ratio_prefers_intrinsic() {
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        // data URI SVG viewBox 1:1（ratio-only）：注入 ratios map（等价 harness 解码分类）。
        let svg = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'%3E%3C/svg%3E";
        let key = crate::paint::image_resource_key(svg, None);
        pipeline.set_image_ratios(std::iter::once((key, 1.0f32)).collect());
        let html = format!(
            r#"<html><head><style>
object {{ display: block; width: 100px; aspect-ratio: auto 5/1; }}
</style></head><body>
<object type="image/svg+xml" data="{svg}"></object>
</body></html>"#
        );
        let result = pipeline.render_html(&html, "");
        fn find_box(l: &zero_layout_engine::LayoutBox, w: f32, h: f32) -> bool {
            ((l.width - w).abs() < 0.5 && (l.height - h).abs() < 0.5) || l.children.iter().any(|c| find_box(c, w, h))
        }
        assert!(
            find_box(&result.layout.root, 100.0, 100.0),
            "R4160: ratio-only SVG 的自然比 1:1 应胜显式 5/1（应存在 100×100 盒）"
        );
        assert!(
            !find_box(&result.layout.root, 100.0, 20.0),
            "R4160: 不得存在 100×20 盒（显式 5/1 未被固有比覆盖）"
        );
    }
    /// R4161（css-sizing-4 §aspect-ratio）：`aspect-ratio: auto <ratio>` 的 auto 优先
    /// inline `<svg>` 的自然比（viewBox）——R4160 replaced 路径的同语义扩展。
    /// replaced-element-015：viewBox 1:1 + auto 5/1 + width:100px 应 100×100。
    #[test]
    fn r4161_inline_svg_auto_ratio_prefers_viewbox() {
        let html = r#"<html><head><style>
svg { display: block; width: 100px; aspect-ratio: auto 5/1; background: green; }
</style></head><body>
<svg viewBox="0 0 1 1"></svg>
</body></html>"#;
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        let result = pipeline.render_html(html, "");
        fn find_box(l: &zero_layout_engine::LayoutBox, w: f32, h: f32) -> bool {
            ((l.width - w).abs() < 0.5 && (l.height - h).abs() < 0.5) || l.children.iter().any(|c| find_box(c, w, h))
        }
        assert!(
            find_box(&result.layout.root, 100.0, 100.0),
            "R4161: inline svg 自然比 1:1 应胜显式 5/1（应存在 100×100 盒）"
        );
        assert!(
            !find_box(&result.layout.root, 100.0, 20.0),
            "R4161: 不得存在 100×20 盒（声明比未让位自然比）"
        );
    }
}

#[cfg(test)]
mod r4163_ratio_pair_tests {
    use super::*;

    /// R4163（css-sizing-4 §aspect-ratio × §box-sizing）：width 显式 + height auto 的
    /// replaced 元素 ratio 配对维度——auto（自然比）恒按 content box；显式 ratio 按
    /// box-sizing 指定盒。031 三变体（border 10/15/15 左侧）：
    ///   1st border-box 50 + auto 1/1 + 固有 20×50 → content 40 × (50/20=2.5) = 100
    ///   2nd content-box 10 + 1/10 → content 10 × 10 = 100
    ///   3rd border-box 25 + 1/4 → border 25 × 4 = 100
    #[test]
    fn r4163_ratio_pairing_by_box_sizing() {
        let cases: [(&str, &str, f32); 3] = [
            (
                "width:50px; aspect-ratio:auto 1/1; box-sizing:border-box; border-left:10px solid green",
                "support/20x50-green.png",
                100.0,
            ),
            (
                "width:10px; aspect-ratio:1/10; box-sizing:content-box; border-left:15px solid green",
                "support/20x50-green.png",
                100.0,
            ),
            (
                "width:25px; aspect-ratio:1/4; box-sizing:border-box; border-left:15px solid green",
                "support/20x50-green.png",
                100.0,
            ),
        ];
        for (i, (style, src, want_h)) in cases.into_iter().enumerate() {
            let html = format!(
                r#"<html><body style="margin:0"><img src="{src}" style="display:block;{style}"></body></html>"#
            );
            let mut pipeline = RenderPipeline::new(800.0, 600.0);
            let key = crate::paint::image_resource_key(src, None);
            pipeline.set_image_sizes(std::iter::once((key, (20.0f32, 50.0f32))).collect());
            let result = pipeline.render_html(&html, "");
            let mut found = None;
            let mut stack: Vec<&zero_layout_engine::LayoutBox> = vec![&result.layout.root];
            while let Some(b) = stack.pop() {
                if b.height > 1.0 && b.width > 1.0 && b.node_id.is_some() && b.children.is_empty() {
                    found = Some((b.width, b.height));
                }
                stack.extend(b.children.iter());
            }
            let (w, h) = found.unwrap_or_else(|| panic!("case {i}: img 盒应存在"));
            assert!(
                (h - want_h).abs() < 1.0,
                "case {i}: 高度应 {want_h}（css-sizing-4 ratio 配对维度），实际 {w}×{h}"
            );
        }
    }
}

#[cfg(test)]
mod r4165_attr_natural_tests {
    use super::*;

    /// R4165（css-sizing-4 §5.3.1 + HTML dimension attributes）：属性尺寸 = natural
    ///（content）尺寸，box-sizing:border-box 不改写自然尺寸。replaced-element-037：
    /// attr 200×100 + border-box + padding-top 50 → content 200×100 / border-box 总高
    /// 150（旧按 border-box 100 → content 50 压扁）。
    #[test]
    fn r4165_attr_natural_size_with_border_box_padding() {
        let html = r#"<html><head><style>
img { height: auto; box-sizing: border-box; padding-top: 50px; display: block; }
</style></head><body style="margin:0">
<img width="200" height="100" src="support/20x50-green.png" style="background:red">
</body></html>"#;
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        let key = crate::paint::image_resource_key("support/20x50-green.png", None);
        pipeline.set_image_sizes(std::iter::once((key, (20.0f32, 50.0f32))).collect());
        let result = pipeline.render_html(html, "");
        let mut stack: Vec<&zero_layout_engine::LayoutBox> = vec![&result.layout.root];
        let mut found = None;
        while let Some(b) = stack.pop() {
            if b.width > 1.0 && b.node_id.is_some() && b.children.is_empty() {
                found = Some((b.width, b.height));
            }
            stack.extend(b.children.iter());
        }
        let (w, h) = found.expect("img 盒应存在");
        assert!(
            (w - 200.0).abs() < 1.0 && (h - 150.0).abs() < 1.0,
            "R4165: 属性自然尺寸 200×100 + padding 50 应 border-box 200×150，实际 {w}×{h}"
        );
    }
}

#[cfg(test)]
mod k116_mixin_cross_sheet_tests {
    use super::*;

    /// k116 跨表 `@apply` 展开（blob 路径两轮式聚合）：两 `<style>` 块 apply/
    /// define 分离（mixin-cross-stylesheet 形）——聚合后表 A @apply 命中表 B
    /// 定义展开。此前的 per-parse 注册表下表 A registry 空、red 保持（F 形）。
    #[test]
    fn collect_cross_sheet_mixin_apply_expands() {
        let html = r#"<html><head>
            <style>div { color: red; @apply --m1; }</style>
            <style>@mixin --m1() { @result { color: green; } }</style>
            </head><body><div id="t">x</div></body></html>"#;
        let doc = zero_dom::parse_html(html);
        let sheets = collect_stylesheets(&doc, "", (800.0, 600.0));
        assert_eq!(sheets.len(), 2, "两 <style> 各产一表");
        // 表 A（order 0）parse 携聚合：@result 直声明形提升为独立同选择器规则
        //（div color green，源序后到——级联后者胜 red）。
        let expanded = sheets[0].rules.iter().any(|r| match r {
            zero_css_parser::Rule::Style(sr) => sr
                .declarations
                .iter()
                .any(|d| d.property == "color" && d.value == "green"),
            _ => false,
        });
        assert!(expanded, "表 A 应含跨表展开产物（div color: green）");
    }

    /// k116 导入域形（interleaved 路径）：@import 取回文本（entries 锚定 style
    /// 条目，`imported-sheet-with-mixin.css` 形）参与文档级聚合——base 表 @apply
    /// 展开（mixin-from-import 机制等价；runner 域 fetch 落表后走本路径）。
    #[test]
    fn collect_interleaved_imported_mixin_text_aggregates() {
        let html = r#"<html><head>
            <style id="s1">@import 'imported.css';
            div { color: red; @apply --m1; }</style>
            </head><body><div id="t">x</div></body></html>"#;
        let doc = zero_dom::parse_html(html);
        let entries = vec![(
            "#s1".to_string(),
            "@mixin --m1() {\n  @result {\n    color: green;\n  }\n}".to_string(),
        )];
        let sheets = parse_sheets_with_doc_mixins(
            collect_interleaved_texts(&doc, &entries, &doc.get_elements_by_tag_name("style"), (800.0, 600.0)),
            None,
        );
        assert_eq!(sheets.len(), 2, "import 条目表 + base 表");
        // base 表（sheets[1]）携聚合展开：div 规则含 green 提升产物。
        let base = &sheets[1];
        let expanded = base.rules.iter().any(|r| match r {
            zero_css_parser::Rule::Style(sr) => sr
                .declarations
                .iter()
                .any(|d| d.property == "color" && d.value == "green"),
            _ => false,
        });
        assert!(expanded, "base 表应含导入域展开产物（div color: green）");
    }

    #[test]
    fn parsed_stylesheet_cache_hits_and_isolates_clones() {
        PARSED_SHEET_TEXT_CACHE.with(|cell| cell.borrow_mut().clear());
        let css = ".a { color: red; }";
        let mut first = parse_stylesheet_cached(css);
        assert_eq!(first.rules.len(), 1);
        first.rules.clear();
        let second = parse_stylesheet_cached(css);
        assert_eq!(second.rules.len(), 1, "缓存命中须返回克隆，调用方清空不影响缓存");
        let other = parse_stylesheet_cached(".b { color: blue; }");
        assert_eq!(other.rules.len(), 1, "不同文本不得误用上一表");
    }
}
