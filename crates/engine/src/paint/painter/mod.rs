//! 绘制命令生成器 — 模块拆分入口。
//!
//! Painter 结构体定义和核心绘制方法（递归遍历 + 背景绘制）。
//! 边框、效果、文本等子模块通过 `impl Painter` 扩展。

mod border;
mod broken_img_alt;
mod collapse_phase;
mod controls;
mod effects;
mod effects_indicators;
mod gap_rules;
mod gap_rules_grid;
pub(crate) mod sticky;
pub(crate) mod text;
mod text_image;

use std::collections::{HashMap, HashSet};

use slotmap::Key;
use zero_css_parser::values::{
    ColorValue, FloatValue, LengthValue, PositionValue, TransformFunction, TransformValue, VisibilityValue,
};
use zero_dom::{Document, NodeId, NodeKind};
use zero_layout_engine::LayoutBox;
use zero_layout_engine::types::{NestedSpannerSegKind, OverflowClip};
use zero_render_foundation::color::Color;
use zero_render_foundation::geometry::Rect;
use zero_render_foundation::primitive::{
    DrawOp, PaintAnimationProperty, PaintAnimationScope, RenderPrimitives, RoundedRectPrimitive, TransformPrimitive,
};
use zero_style_system::property::types::{DirectionValue, DisplayValue, FlexDirectionValue};
use zero_style_system::{
    AccentColorComputedValue, AppearanceComputedValue, BackgroundAttachmentComputedValue, BackgroundClipComputedValue,
    BorderCollapseValue, BorderImageSourceComputedValue, CaretColorComputedValue, ClipPathComputedValue, ComputedStyle,
    ContainComputedValue, FilterComputedValue, HyphensComputedValue, ImageRenderingValue, IsolationValue,
    LineHeightValue, MixBlendModeComputedValue, OverscrollBehaviorValue, PointerEventsValue, ResizeValue,
    ScrollbarGutterComputedValue, ScrollbarWidthComputedValue, TouchActionValue, UserSelectValue,
};

use self::effects::ShadowPhase;
// R4529：slice-2 逐层 painting area 载荷与 border-style 墨迹环带构造器——tests 模块
// 直测条带几何用（effects 模块对 tests 私有；仅测试构建存在，避免未用 re-export）。
#[cfg(test)]
pub(crate) use self::effects::{LayerPaintAreas, border_area_ring_strips, clip_rect_for_layer};
use super::color::resolve_color_current;
use super::helpers::{PrimitiveCounts, apply_opacity_to_new_primitives, circle_to_polygon, ellipse_to_polygon};
use super::transform::transform_origin_point;
use crate::animation::compositor_export::{ExportedChannel, ExportedProperty};

/// R5174：`perspective` 属性祖先上下文（paint_node 栈帧，css-transforms-2 §18-21）。
#[derive(Clone, Copy)]
pub(crate) struct ParentPerspective {
    /// perspective 盒的 DOM 节点（直子匹配门）。
    pub(crate) node: NodeId,
    /// perspective-origin 绝对坐标 X（相对自身 border-box 解析，§21）。
    pub(crate) origin_x: f32,
    /// perspective-origin 绝对坐标 Y。
    pub(crate) origin_y: f32,
    /// 透视距离 d（px，> 0；§19 投影缩放 s = d/(d−τ) 的分母基）。
    pub(crate) d: f32,
}

/// 绘制命令生成器 — 将布局盒树转换为渲染图元。
pub struct Painter {
    /// 生成的渲染图元列表。
    pub(crate) primitives: RenderPrimitives,
    /// 性能门禁优化 S7（2026-08-08）：paint 内逐字符测量缓存——同一
    /// (char, font_size, is_ahem) 只测量一次。measure 回调含 HashMap probe +
    /// 可能的位图光栅化，逐字符调用是 paint 占 83%（4400 元素页 1399ms）的主因之一。
    /// RefCell：热循环中常处于 `&mut self.primitives` 借用区，缓存须经 &self 访问。
    pub(crate) measure_cache: std::cell::RefCell<std::collections::HashMap<(u32, u32, u32, bool), f32>>,
    /// 已由父级行内格式化上下文绘制过文本的节点。
    pub(crate) painted_inline_nodes: HashSet<NodeId>,
    /// R5086（css2.1 附录 E 绘制次序）：行内元素 box-level 背景 z 序修正位点——
    /// render_fragment 发射 owner 首个字形前记录 draw_order 位点，paint_node 递归到
    /// 该行内盒发射 box-level 背景（几何 = R4297 border-box 口径不变）后，把背景
    /// draw_order 段移动到位点（字形之前）。背景父 IFC 字形之后发射会覆盖自身文字
    ///（driving: active-selection-027 ref 页 `<span>` 黄底页字形消失）。多行/orphan
    /// 行内走 R639 fragment 路径（box-level 背景被 skip）不消费位点，残留无害。
    pub(crate) pending_inline_bg_pos: HashMap<NodeId, usize>,
    /// R5086：行内背景 z 序修正开关（构造期单次读取，热路径零 env 查询）。
    /// `ZW_INLINE_BG_Z_ORDER=0` 关闭（恢复背景后置旧序）。
    pub(crate) inline_bg_z_order_enabled: bool,
    /// R5098：flat/并入 IFC 片段 visibility 过滤开关（构造期单次读取）。
    /// `ZW_INLINE_FRAG_VISIBILITY=0` 关闭（恢复 hidden 片段照绘旧行为）。
    pub(crate) inline_frag_visibility_enabled: bool,
    /// R5410（css-flexbox-1 #painting）：static flex item 负 z-index 下沉绘制开关
    ///（构造期单次读取，热路径零 env 查询）。`ZW_FLEX_ITEM_NEG_Z=0` 关闭（恢复
    /// 非 positioned 子 z-index 不参与堆叠的 legacy 相位）。
    pub(crate) flex_item_neg_z_enabled: bool,
    /// R5383（css-ui-4 §5.2.2/§5.2.3）：contenteditable 宿主插入 caret 绘制开关
    ///（构造期单次读取）。`ZW_CE_CARET=0` 关闭（恢复 CE 宿主不绘 caret 旧行为）。
    pub(crate) ce_caret_enabled: bool,
    /// R5384：Selection 插入点 caret 定位开关（构造期单次读取）。`ZW_CE_CARET_SEL=0`
    /// 关闭（管线回流面忽略插入点，恢复 R5383「插入点恒 0/焦点默认位」行为）。
    pub(crate) ce_caret_sel_enabled: bool,
    /// R5384：Selection 插入点目标——(文本容器, 归因替身, 字符偏移)（管线
    /// `inject_ce_caret_target` 解析注入；css-ui-4 caret-shape/caret-color 插入点）。
    /// 替身 = 文本节点父元素（inline 包裹文本的片段归因 id，探针实证）。
    /// None 时回落 R5383 焦点默认位（首片段偏移 0）。
    pub(crate) ce_caret_sel_target: Option<(NodeId, Option<NodeId>, usize)>,
    /// R5384：行尾插入 caret 暂存——偏移落在片段文本末尾（无覆盖字符）时 fill 不入
    /// 主图元流（会随 [`super::clip_overflow_children`] 被宿主 padding-box 裁掉，
    /// css-ui-4 §5.2.3 行尾 caret 溢出可见语义），延后到盒级 overflow 裁剪之后发射。
    /// (矩形, 颜色)，每盒至多一条（paint_text 内写入，paint_node_inner 消费即清）。
    pub(crate) pending_ce_caret_eol: Option<(Rect, Color)>,
    /// R5088：wrapper inline 背景门修正开关（构造期单次读取）。`ZW_INLINE_WRAPPER_BG=0`
    /// 关闭（skip 门回旧 has_direct_paintable_text 判据 + 链补录停用）。
    pub(crate) inline_wrapper_bg_enabled: bool,
    /// R4296：inline 非原子盒垂直 border-box 外延（背景/backdrop-filter 区域按
    /// ComputedStyle 的 CSS padding/border 外延，CSS2 §10.8.1）——**default-off**
    /// （`ZW_INLINE_BLEED=1` 启用）。外延依赖 inline 盒行位准确，ZW 现锚定单行 inline
    /// 盒于容器首行原点（层②缺陷），盒位错误时外延放大错位墨水（bleed-001/002 翻红
    /// 实证），待行位锚定切片落地后 default-on。构造期单次读取，热路径零 env 查询。
    pub(crate) inline_bleed_enabled: bool,
    /// R5171：单行 inline box-level 背景/边框/背景图按内容区锚定 border-box 绘制
    /// （CSS2 §10.6.2/§10.8.1，消费 `inline_reported_rect`，见
    /// `inline_ca_paint_override`）。`ZW_INLINE_CA_PAINT=0` 关闭（恢复行盒域绘制）。
    /// 构造期单次读取，热路径零 env 查询。
    pub(crate) inline_ca_paint_enabled: bool,
    /// R5349：内容区锚定绘制的**扩张轴**（显式 line-height < 主字体 A+D，报告盒高于
    /// 树盒——负半 leading 下背景/边框按 content area 外溢行盒；CSS2 §10.6.2/§10.8.1，
    /// driving: line-height-125：lh 10/fs 50，span bg 应按内容区高盖住前序 span）。
    /// R5171 只做收缩轴并挂账扩张轴。R5350 解锁三件落地后**默认开**
    ///（kill-switch `ZW_INLINE_CA_EXPAND=0` 回退 R5349 只收缩口径）：解锁 =
    /// 选区站 content-area 校准（行组真基线锚，≡ R5120 内容区带）+ fragment
    /// 施画路径接入（border-free 单行 owner，有边框盒不入轴——insert-009
    /// nosplit-ref 嵌套边框栈 3px 平移实证）+ box-level 同款边框守卫。
    /// 全量 corpus A/B（782F vs 783F 基线）零回归 +1F。构造期单次读取。
    pub(crate) inline_ca_expand_enabled: bool,
    /// R5296：inline box-level 背景/边框与 R639 per-fragment 臂的多行判据升级
    /// （`content_height > max(fs, 自身 line-height 解析值, run 行高最大值)×1.5`，
    /// R4332 border 门同式扩展）开关。旧 `1.5×fs` 高度代理把「单行大 line-height
    /// span」（content_height=lh 随行盒膨胀，content-height-001：lh 200/fs 50）误判
    /// 多行——box-level bg 被抑制落 R639 fragment 路径旧 `frag.y` 位（= baseline−lh，
    /// 本例 −28.6 上溢覆盖邻块 `<p>` 文本）。两门（painter/mod.rs skip 门、text.rs
    /// fragment 门）输入同源（owner content_height + 自身 line-height + run 行高
    /// 最大值），必须同开同关。
    /// `ZW_INLINE_BG_ML_GATE=0` 回退 `1.5×fs` 高度代理。构造期单次读取。
    pub(crate) inline_bg_ml_gate_enabled: bool,
    /// R5296：NodeId → owner 文本行高最大值索引（与 [`Self::inline_heights`]
    /// 同趟预扫描填充，键空间一致）。text.rs `render_fragment!` 宏内 box_node 是
    /// IFC owner 非 inline 本身，inline 自身的 `text_node_line_heights` 须经此索引查。
    pub(crate) inline_owner_max_lh: HashMap<NodeId, f32>,
    /// R5135：multicol 嵌套绘制深度——外层 cso 循环绘制嵌套 multicol 子树时 +1，
    /// paint_node 返回后 −1。深度 ≥1 的 cso 循环对列内容横向不裁剪（chromium 实测
    /// 2026-10-15 probeI/011：嵌套列内容溢出可见至最外层容器内容右缘——内层列
    /// 裁剪会切掉溢出几何），纵向溢出已由非 breaking 路径豁免；外边界由发起嵌套
    /// 绘制的外层片段 clip 兜底。
    pub(crate) mc_paint_nesting: usize,
    /// css-gaps-1 §gap-rules：multicol 容器（`is_multicol`，布局无碎片化能力的
    /// flex/grid 子空 cso 整盒落列 1）施绘帧进行中的容器 content-box 窗口——
    /// paint_node_with_backface_ctx 帧级置位（覆盖该帧全部子施绘位点）。其子树
    /// flex 的 gap rule 图元按窗存在性保守跳过（布局未碎片化 → 规则条按未分片
    /// 几何延伸，ref 语义规则条随内容分列；R5597 frag-026）。
    pub(crate) mc_flow_clip: Option<Rect>,
    /// css-gaps-1 §gap-rules（R5603）：multicol 列 flush 片段重绘语境（清
    /// mc_flow_clip 的非 grid 子）——flex 列表 pattern 声明保守整组不画（§4.6
    /// 跨片段抑制 gap 计数消费未支持，逐片段从 0 重启只错轮换，frag-023 实证；
    /// 单值规则列窗兜底不受影响，frag-006 R5597 实证）。
    pub(crate) mc_frag_repaint: bool,
    /// R2197 Phase A slice 3：paint 期须跳过递归绘制的 orphan inline 元素 NodeId 集合。
    ///
    /// 这些元素经 `ZW_PHASEA_MULTI_INLINE` gate 跳过 taffy 节点，layout 期已回填 LayoutBox
    ///（加入树，供 hit-test / struct-check 见之），但其文本/背景由父 IFC 片段绘制（R639 part2），
    /// 故 paint 递归遍历到其 LayoutBox 时须跳过，避免双绘。来自 `LayoutResult::paint_skip_node_ids`。
    /// 默认空集（无 multi-inline block 容器的页面）。
    pub paint_skip_nodes: HashSet<NodeId>,
    /// R5467 缺陷 2¹⁹（css-writing-modes-3 §7.1 viv 叶）：IFC 列断深度不约束
    ///（INFINITY 单列）的 viv 叶 NodeId 集合。来自
    /// `LayoutResult::viv_leaf_ifc_unconstrained_node_ids`（mixed 竖排 walk 在
    /// extent heal 门全过点标记，2¹⁷/2¹⁸ 同臂 gate）。`paint_text` 的 R1099
    /// 深度 pick 命中集时切 INFINITY——叶面经 2¹⁷/2¹⁸ 矫正后 `content_height`
    /// 不再等于内容自然列深（域 A 塌 0、域 C 显式 height 单列宽），以其作深度
    /// 逐字断列多列横排（chrome 单列纵溢）。默认空集。
    pub viv_leaf_ifc_unconstrained: HashSet<NodeId>,
    /// R5600（css-gaps-1 §gap-rules）：grid 容器 track 几何表——来自
    /// `LayoutResult::grid_gap_geometry`（taffy DetailedGridInfo used
    /// sizes/gutters 累加坐标＋item 线索引 span）。grid gap rule 规范算法路径
    /// （break/inset/visibility/overlap 全语义）的单源输入；空表/缺键回落既有
    /// item 聚类近似路径。默认空表。
    pub grid_gap_geometry: HashMap<NodeId, zero_layout_engine::GridGapGeometry>,
    /// CSS 计数器作用域栈（计数器名 → 各祖先作用域值，末元素为当前最内层作用域）。
    /// CSS2 §12.4.1：`counter-reset` 在元素上开启新作用域（push），子树结束后弹出（pop）；
    /// `counter(name)` 取最内层（末元素），`counters(name, sep)` 取全部作用域按 sep 拼接。
    pub(crate) counters: HashMap<String, Vec<i64>>,
    /// R4525（css-backgrounds-4 §background-clip:text）：clip:text + 实底 bg 的「彩字」
    /// v1 上下文栈——实底背景色下探为子树文本字形色（bg fill 抑制；canonical
    /// `color: transparent` 模式与 chromium 逐像素等价；bg image 非空不触发）。
    pub(crate) bg_clip_text_color: Vec<Color>,
    /// R4553：图像纯色缓存（url_hash → RGBA）。宿主从 ImageCache 预填（同 image_sizes
    /// 模式，ImageData::solid_color）；clip:text url 背景层恒色性判定消费（css-backgrounds-4
    /// §background-clip:text）。未填/未命中 → url 层恒色性不可判 → v1.5 禁用（现状）。
    pub image_solid_colors: HashMap<u64, [u8; 4]>,
    /// 是否跳过属性指示器（默认跳过）。
    ///
    /// 指示器是绘制在元素边角的调试标记（如 border-collapse 橙色双线），
    /// 不属于网页内容，生产渲染必须默认关闭；仅调试可视化或指示器专项测试
    /// 显式设为 false 时才绘制。设为 true 时跳过所有指示器。
    pub skip_indicators: bool,
    /// 图像固有尺寸缓存（image_key hash → (width, height)）。
    ///
    /// 用于 background-image 的 background-size: auto 计算。
    /// 在绘制开始前由调用方从 ImageCache 填充。
    pub image_sizes: HashMap<u64, (f32, f32)>,
    /// R3759：no-ratio SVG 背景（CSS §10.3.2：width/height 非双绝对且无 viewBox 的 SVG
    /// 无确定固有尺寸、无固有宽高比——其 pixmap 尺寸是 usvg 默认值，非真实固有尺寸）。
    /// R3760：值 = 真实固有维 `(Option<w>, Option<h>)`（仅 abs 属性存在的维），供
    /// css-backgrounds-3 §3.9 逐维解析：有固有维的维度 auto 取固有维，无固有维的维度
    /// auto 取 positioning area 对应维。
    pub image_no_ratio_keys: std::collections::HashMap<u64, (Option<f32>, Option<f32>)>,
    /// R3759：ratio-only SVG 背景（仅有 viewBox 宽高比、无确定固有尺寸；key → ratio）。
    /// css-backgrounds-3 §3.9：`auto` 双 auto 时按固有宽高比在 positioning area 内
    /// contain-fit（宽 = min(定位区宽, 定位区高 × ratio)）；contain/cover 用同 ratio。
    pub image_ratio_keys: std::collections::HashMap<u64, f32>,
    /// R3906：图像**自然位图尺寸**（image_key hash → (width, height)）——所有已解码图像
    /// 的 pixmap 尺寸（含 ratio-only SVG 的 usvg tree.size = viewBox 尺寸），不参与布局
    /// sizing 语义（与 image_sizes 分离），仅供 paint 层需要源图像素几何的路径消费
    ///（border-image 9-slice 源矩形归一化）。
    pub image_natural_sizes: HashMap<u64, (f32, f32)>,
    /// 文本表单控件的 retained 当前值；内容属性仍保留默认值语义。
    pub(crate) form_control_values: HashMap<NodeId, String>,
    /// 文本控件的临时 IME preedit 与其替换选区。
    pub(crate) form_control_compositions: HashMap<NodeId, (String, usize, usize)>,
    /// 当前页面焦点所有者，用于原生控件状态外观。
    pub(crate) focused_node: Option<NodeId>,
    /// 当前焦点是否来自键盘导航（Tab/Shift+Tab）——UA 默认键盘焦点环绘制条件。
    pub(crate) focused_from_keyboard: bool,
    /// 键盘焦点环待绘制带（render_fragment 行内片段累积；paint() 末尾合并冲刷）。
    pub(crate) focus_ring_bands: Vec<(f32, f32, f32, f32)>,
    /// CSS font-family 查找表（字体族名 → FontId）。
    ///
    /// 由调用方从 FontLoader.build_font_resolver() 构建并传入。
    /// 用于将 CSS font-family 列表解析为具体的 FontId。
    font_resolver: HashMap<String, u32>,
    /// 小写 key 索引，供大小写不敏感的 face matching 使用。
    font_resolver_lower: HashMap<String, u32>,
    /// OPTIMIZATION（2026-08-19）：resolve_font_id 结果 memoize——解析是纯函数
    ///（family 列表 × weight × style × stretch → FontId），但含逐 family 的
    /// `format!("{family}{suffix}")` 键构造 + HashMap probe。7a8ec1278 起非 bold
    /// 文本也走真实解析链（此前直接返回哨兵 FontId(0)），paint 循环每元素一次，
    /// paint_simple_page_100 基线 74µs → 113µs（1.4x）。同页样式大量重复
    ///（同 font-family/weight/style），memoize 后每独特组合只解析一次。
    /// RefCell：热循环常处于 `&mut self.primitives` 借用区，缓存须经 &self 访问。
    pub(crate) font_id_cache:
        std::cell::RefCell<std::collections::HashMap<(Vec<String>, u8, u8, (u32, u64)), (u32, bool)>>,
    /// OPTIMIZATION（2026-10-27）：resolve_font_ids（face **列表**版）结果 memoize——
    /// 镜像 font_id_cache。paint 每文本片段经 fragment_shaping_font_ids 调用一次；
    /// 不可解析 family 触发 available_widths 全表扫描，cnblogs styled 帧 2913 次
    /// ≈38ms/帧（T17 emit 分解探针实测）。键含完整解析输入（family 列表 + bool×2
    /// + stretch/oblique 位串），不做语义归并；值返回克隆（调用方会改写返回值）。
    pub(crate) font_ids_cache:
        std::cell::RefCell<std::collections::HashMap<(Vec<String>, u8, u8, (u32, u64)), Vec<u32>>>,
    /// generic family（含粗体/斜体变体）解析到的字体 ID 集。
    generic_font_ids: HashSet<u32>,
    /// 视口宽度（像素）。用于 CSS §14.2 画布背景传播——根元素（html）的背景
    /// 覆盖整个画布；若根背景透明且 body 有背景，则 body 背景传播到画布。
    /// 由调用方（pipeline）在 paint 前设置；测试默认 0.0（不绘制画布背景）。
    pub viewport_w: f32,
    /// 视口高度（像素）。语义同 `viewport_w`。
    pub viewport_h: f32,
    /// CSS §14.2 画布背景传播：背景传播到画布的元素 NodeId（html 或 body）。
    /// R4248：corner-shape 装饰裁剪窗（形角多边形 + 图元计数快照）。
    /// 存字段而非 paint() 栈局部——paint 按盒树逐元素递归，深嵌套页栈余量以字节计。
    corner_shape_clip: Option<(Vec<(f32, f32)>, PrimitiveCounts)>,
    /// 该元素的背景（color + image）由 `paint()` 在画布上统一绘制；`paint_background_image`
    /// 跳过该元素自身的图像绘制，避免其 padding-box 起始的图像与画布 (0,0) 起始的图像
    /// 相位错位 double-paint（R507：扩展 R491 的 color-only 传播到含 image）。
    pub(crate) canvas_propagated_node: Option<NodeId>,
    /// R3268 canvas 显示链路：CanvasRegistry（JS 侧 getContext 写入的元素属性
    /// data-zw-canvas-ctx 关联 ctx id）——painter 据此把 canvas 像素桥接为 ImagePrimitive。
    pub(crate) canvas_registry: Option<std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>>>,
    /// R3268 canvas 显示链路：本帧产生的 canvas 像素快照（ctx_id, w, h, rgba），
    /// paint 后由调用方注入渲染侧 ImageCache（ImagePrimitive.image_key = ctx_id）。
    pub canvas_images: Vec<(u64, u32, u32, Vec<u8>)>,
    /// R4276：filter url() 非常量链 isolate（主遍已抑制元素、旁路绘制子树图元），
    /// paint 后由 pipeline 离屏栅格化 + resvg 链应用（svg_filter_chain 模块）。
    pub(crate) filter_isolates: Vec<crate::paint::svg_filter_chain::FilterIsolate>,
    /// R5125（filter-effects-1 §filter region）：本帧 filter 输出画布扩展生效的
    /// inline svg 节点——输出以 filter region 为裁剪边界（chromium 实测：filter
    /// 输出不被自身 overflow:hidden 裁剪），其自盒 overflow 回溯裁剪跳过
    ///（shadow-clipped-by-own-box 实证：扩展画布被 clip_all_primitives_to_rect
    /// 裁回 padding box）。contain:paint 不入集（containment 裁剪不可豁免）。
    pub(crate) svg_filter_canvas_nodes: HashSet<NodeId>,
    /// R4276：pipeline 侧信号——渲染侧 FontLoader 可用（isolate 离屏栅格化前提）；
    /// 不可用时 isolate 机制整体旁路（行为回 R4273 态）。
    pub(crate) font_loader_ready: bool,
    /// R4276：isolate 结果图 key 分配游标（FILTER_KEY_BASE 命名空间内递增）。
    pub(crate) filter_key_cursor: u64,
    /// R4277：主遍前的 isolate 规格（收集期部分填充，paint_node_inner 定稿）。
    pub(crate) isolate_specs: Vec<IsolateSpec>,
    /// R4283 slice 3：isolate 子树旁路绘制期间被抑制 filter 发射的根节点——
    /// 根的链步骤由 pipeline 按声明序统一应用，旁路绘制不得再发射其
    /// FilterPrimitive（否则离屏 render 双应用）。
    pub(crate) isolate_root_suppressed: Option<NodeId>,
    /// R639：NodeId → LayoutBox.height 索引（paint() 开头预扫描布局树填充）。
    /// render_fragment 宏处理某 inline 片段时，box_node 是 **IFC owner**（其文本所在
    /// 容器）而非 inline 本身；为使 per-fragment bg 门控与 paint_node 抑制（在 inline 自身
    /// box 上）一致，宏须用 inline 元素自身 height（经此索引查 owner_id），而非 IFC owner
    /// 的 box_node.height（R638 锁定的 inline-ownership split 修复）。
    pub(crate) inline_heights: HashMap<NodeId, f32>,
    /// 当前文档 URL（解析相对 `<img src>`）。
    pub(crate) document_url: Option<String>,
    /// `@counter-style` 自定义计数器样式注册表（name → 定义）。driving: R2392。
    /// 由管线从 stylesheets 收集（镜像 @keyframes 注册）；空 = 无自定义样式（builtin 行为不变）。
    pub(crate) counter_styles: HashMap<String, zero_css_parser::ast::CounterStyleRule>,
    /// R3834：当前绘制节点受 transform 影响的深度（自身或任一祖先 transform ≠ none 时 > 0）。
    /// CSS Transforms 1 §2（Transform Rendering Model）：受 transform 影响的元素（自身或
    /// 任一祖先有 transform）且背景未传播到画布时，`background-attachment: fixed` 按
    /// `scroll` 对待（transform 建立包含块，fixed 定位区被拉进变换坐标系）。driving:
    /// background-attachment-fixed-inside-transform-1（transform 祖先内 fixed 须同 scroll）。
    pub(crate) transform_depth: u32,
    /// R5174：祖先 `perspective` 属性上下文栈（css-transforms-2 §18-21）。paint_node
    /// 每盒维护：盒自身 perspective 解析 > 0 时以其 perspective-origin（绝对坐标，
    /// 相对自身 border-box 解析）+ 透视距离入栈，子树绘毕出栈。消费门 = 自元素沿
    /// DOM 祖先链走查至栈内 perspective 节点（直子直接承接；preserve-3d 中间代
    /// τ 累加透传，flat 中间代截断，见变换站点注释）。脏矩形路径
    /// paint_node_in_rect 自递归不经 paint_node 不入栈——该路径维持无透视合成
    ///（FIXME：如需覆盖改走 paint_node 或同款入栈）。
    pub(crate) perspective_ctx: Vec<ParentPerspective>,
    /// R5422：3D 渲染上下文累积线性矩阵栈（CSS Transforms-2
    /// §3d-transform-rendering）——`paint_node` 入栈/出栈，`Some(m)` = 当前元素
    /// 处于 preserve-3d 祖先链建立的 3D 渲染上下文中，`m` 为上下文累积 3×3 线性
    /// 矩阵（含 preserve-3d 祖先全部变换）；`None`/空栈 = 不在 3D 上下文（flat
    /// 边界截断，子树回退自身链判定）。backface-visibility:hidden 的背面判定按
    /// 累积矩阵 zz 分量（transform.rs `transform_chain_3d_matrix`），驱动
    /// transform3d-backface-visibility-004/006、backface-visibility-hidden-004、
    /// backface-visibility-with-sibling-001（R4035 旧实现只判自身链）。
    /// 限制（FIXME）：脏矩形路径 paint_node_in_rect 自递归不入栈（同
    /// perspective_ctx 口径）；scope 延迟 positioned 后代若与 preserve-3d 祖先
    /// 之间隔着非 walk 路径元素，累积链缺失中间代（现存六案形均 scope=自身/
    /// 直系，未触达）。
    pub(crate) backface_ctx: Vec<Option<[f32; 9]>>,
    /// R5422：3D 渲染上下文累积背面判定开关（构造期单次读取，热路径零 env 查询，
    /// 同 [`Self::parent_perspective_enabled`] 口径）。`ZW_BACKFACE_3D_CTX=0` 关闭
    /// → 精确回退 R4035 原语义（自身链 cos 连乘 + preserve-3d 一律不隐，无累积栈），
    /// 供 corpus 归因 bisect。已知 ON/OFF 差异：OFF 下 backface-visibility-hidden-
    /// animated-001/002 维持 R4035 双侧同隐自洽伪绿（t=0 冻结动画语义 × ref 页静
    /// 态 180°，guidelines #33 案形）；ON 下暴露为真不一致（挂账 animation 推进
    /// 依赖族）。
    pub(crate) backface_3d_ctx_enabled: bool,
    /// R5174：父 perspective 投影合成开关（构造期单次读取，热路径零 env 查询）。
    /// `ZW_PARENT_PERSPECTIVE=0` 关闭（回退透视折叠合成；解析层 translateZ 归一与
    /// translateZ 混合列表失效不受开关控制，OFF 相对基线 corpus 差异集见
    /// docs/goal/rendering-compat R5174 evidence）。
    pub(crate) parent_perspective_enabled: bool,
    /// R5176：变换元素绘制相位开关（构造期单次读取，热路径零 env 查询）。
    /// `ZW_TRANSFORM_PAINT_PHASE=0` 关闭（回退变换元素 in-flow 相位绘制；变换仍生效，
    /// 只回退 step 8 相位重排——css-transforms-1 App E step 8：transformed 与 positioned
    /// 同层按 tree order）。OFF 反证由 corpus OFF 轮承担（R3858 教训）。
    pub(crate) transform_paint_phase_enabled: bool,
    /// R5083（css-backgrounds-3 §4.4 corner transitions）：相邻 Solid 边框角部对角线
    /// 分色开关。`ZW_BORDER_DIAGONAL_JOIN=0` 回退整幅矩形（旧行为）。T61 起构造期
    /// 单次读取，热路径零 env 查询（此前逐次 paint 读，r5296 同族进程 env 竞态面）。
    pub(crate) border_diagonal_join_enabled: bool,
    /// R5084（css-backgrounds-3 §5.2/§5.6）：border-image 绘制过程语义开关（切片
    /// 重叠 + middle 缩放因子）。`ZW_BORDER_IMAGE_DRAW_PROCESS=0` 回退旧近似。
    /// T61 起构造期单次读取，热路径零 env 查询。
    pub(crate) border_image_draw_process_enabled: bool,
    /// R5085：变换叶实心盒直绘开关（跳过 TP 后处理重采样，transform-origin-01
    /// 驱动）。`ZW_TRANSFORM_SOLID_FILL_DIRECT=0` 回退 TransformPrimitive 路径。
    /// T61 起构造期单次读取，热路径零 env 查询。
    pub(crate) transform_solid_fill_direct_enabled: bool,
    /// R5176：multicol 片段领地深度——cso 片段循环 / nested-spanner 片段循环期间 >0。
    /// 领地内变换子**不**重排到 step 8（无 scope 收集器可达 cso 子树——scope collect
    /// 对 multicol 的 cso 子整支跳过；主循环若排除则盒永久丢失），保持 in-flow 片段
    /// 绘制。collect 与主循环以同一快照判定（构造期传参），保证收集集 ≡ 排除集。
    pub(crate) multicol_fragment_depth: u32,
    /// R5139：multicol 片段循环 k>0 迭代 / R5137 续片重绘期间为真——列流映射 OOF
    ///（`oof_static_mapped`，CB 在 multicol 之外）不参与本容器碎片复制，其子树在此
    /// 类重绘中整体抑制；映射位的一次绘制由 k=0 迭代照常完成。paint_node 入口判定。
    pub(crate) suppress_mapped_oof: bool,
    /// R5420：floats 全局树序延迟领地——某 scope 根已收集其子树 floats（App E step 4
    /// flush 承担施绘）且当前处于其主循环递归领地内。领地内各层 in_flow 滤除收集器
    /// 同判 floats（collect ≡ 排除镜像），由最近收集 scope 统一施绘；flush 项施绘与
    /// multicol 片段领地（无收集器可达）临时复位/门控。主循环递归前置位、返回前恢复。
    pub(crate) floats_defer_active: bool,
    /// R5472（CSS2 App E step4 < step5）：floats flush 段逐容器 splice 目标位表。
    /// float_insert_active＝scope 收集了非空 floats 且处于其下降内——每个盒的行内
    /// 墨相位（paint_inline_content_phase 入口，见 collapse_phase）以 draw_order
    /// 当前长度记录宿主块 pre-ink 位；flush 施绘后各 float 段 splice 到其宿主位
    /// ——float 绘于宿主装饰之上（App E step4 > step3，c5525-fltmrgn test4 旧
    /// p4-band 同面）且宿主墨盖过 float（step5 > step4，test6 img mr−30 红格
    /// z 序缺陷）；float 间与跨块树序不变（R5420 驱动案 overhanging-float-paint-
    /// order 语义保留）。单点 splice 已证不可行（earliest-ink 实验把 float 插到
    /// 后继块 bg 之前——pattern bg 盖 img，c5525 族 ✗1.92% 回归）；跨块「float >
    /// 全部块装饰 ∧ < 全部墨」的精确序需三桶分离（FIXME 在册），本表取逐容器
    /// 近似。表按 NodeId 键控，激活边沿清空（prev=false→true）；无 NodeId 宿主/
    /// 重复访（multicol 片段）取末次记录，缺记录项留在 flush 原位（旧行为）。
    ///
    /// R5472b：目标位不取宿主 pre-ink 原值，取窗 (宿主位, flush) 内首个墨位
    ///（Glyph op）——纯结构宿主（div 无墨，fltblck）须越过：后继兄弟块 bg 属
    /// step3 应在 float 之下，宿主 pre-ink 位在其之前会把 float 压到该 bg 之下
    ///（fltblck ✗1.42% 实证）；窗内首个墨位之后仍有块级装饰 op（Fill/…/Shadow）
    /// 时 DFS 序不可单点插入（stack-floats-001 型：inline 墨后随 inline 内块 bg），
    /// 放弃 splice 留 flush 原位（基线旧序）。
    pub(crate) float_pre_ink_pos: HashMap<NodeId, usize>,
    /// R5472：float_pre_ink_pos 记录门（激活边沿判定见上）。float 项施绘期间与
    /// flush 后复位——项内墨不得记位。
    pub(crate) float_insert_active: bool,
    /// R5265：collapse cell 带相位间插 sweep 栈帧（CSS2.1 App E / Blink
    /// kCollapsedTableBorders——「后代块背景 < 带 < inline 内容」）。None = 常规
    /// 路径；Some(DecoSweep)/Some(ContentSweep) = 带前/带后 sweep 访间，由
    /// collapse_phase 模块驱动置位并在子 paint_node 返回后恢复。
    pub(crate) collapse_cell_phase: Option<collapse_phase::CollapseCellPhase>,
    /// R3835：`list-style-position: inside` 文本型 marker 的步进宽度（li NodeId → advance）。
    /// CSS Lists 3 §list-style-position：inside marker 是首行行盒的第一个 inline，内容排
    /// 其后——paint 侧 marker 独立绘字，首片段须右移 marker 宽度避免重叠
    ///（css-counter-styles css3-counter-styles-024 等：`1AAA` 重叠）。由
    /// `paint_list_marker` 填充，`paint_text` 首片段消费（remove = 只首行缩进一次）。
    pub(crate) list_inside_marker_advance: HashMap<NodeId, f32>,
    /// R4353：脚本化滚动偏移（selector 字符串未解析态 + paint 期解析后的 NodeId 态）。
    pub(crate) pending_scroll_offsets: Vec<(String, f32, f32)>,
    pub(crate) scroll_offsets: HashMap<NodeId, (f32, f32)>,
    /// R5428：视口滚动（'html' 记录 = 根元素滚动，cssom-view-1 §11.2 根元素可滚溢出
    /// 传播至 viewport；shim 侧 documentElement.scrollTop 与 window.scrollTo 同镜像
    /// `_winScroll` 槽、dump 以 'html' 回流）。canvas 即视口窗：消费为文档内容整体
    /// 平移（root-scroller 应用点见子盒递归 R4353 块），画布背景保持视口锚定
    ///（CSS §14.2）。仅 reftest harness 注入；产品路径不回流（同 pending 面）。
    pub(crate) viewport_scroll: Option<(f32, f32)>,
    /// R5428：视口滚动根元素 NodeId（'html' 记录解析；root-scroller 门按节点比对）。
    pub(crate) viewport_scroll_node: Option<NodeId>,
    /// R5052：脚本化文本选区（reftest harness 回流，照 R4241/R4353 模式）——selector
    /// 未解析态 + paint 期解析后的 NodeId 态。值 = UTF-16 码元区间 [start, end)（shim
    /// `_textSelection` 同语义）。
    pub(crate) pending_text_selections: Vec<(String, usize, usize)>,
    pub(crate) text_selections: HashMap<NodeId, (usize, usize)>,
    /// R5389：部分行选区分段染（css-pseudo-4 §highlight-painting——选中部分字形
    /// 与 originating decoration 以 ::selection color 重绘）。构造期单读开关
    ///（`ZW_SEL_PARTIAL_LINE=0` 回退整行口径），照 R5350 inline_ca_expand 口径。
    pub(crate) sel_partial_line_enabled: bool,
    /// M2-S1b（compositor-animation-continuity）：元素 → 已导出动画通道（flag 开启时
    /// 由 pipeline 注入；paint 期查表决定 opacity 中性化 / transform 恒等 TP 发射）。
    /// flag 关闭时恒空表，paint 路径仅多一次空表查询。
    pub(crate) compositor_channels: HashMap<u64, Vec<ExportedChannel>>,
    /// M2-S1b：本帧收集的 paint 动画作用域（draw 区间为 paint 期原值；`cull_invisible`
    /// 视口剔除的区间/槽位修复由调用方经 `cull_invisible_with_scopes` 完成）。
    pub(crate) animation_scopes: Vec<PaintAnimationScope>,
}

fn is_positioned_child(box_node: &LayoutBox) -> bool {
    box_node.is_absolute || box_node.is_fixed || box_node.is_relative || box_node.is_sticky
}

/// :focus-visible 文本输入控件启发式（节点级，盒级入口 [`is_text_entry_control`]
/// 与行内片段环路径共用）。
fn is_text_entry_node(node_id: NodeId, doc: Option<&Document>) -> bool {
    let Some(node) = doc.and_then(|d| d.get(node_id)) else {
        return false;
    };
    let zero_dom::NodeKind::Element(elem) = &node.kind else {
        return false;
    };
    let name = elem.local_name();
    if matches!(name, "textarea" | "select") {
        return true;
    }
    if name == "input" {
        // 未知 type 按规范缺省 text（文本类恒适用）；button/hidden/开关类不适用。
        let itype = elem.get_attribute("type").unwrap_or_default().to_ascii_lowercase();
        return !matches!(
            itype.as_str(),
            "button" | "submit" | "reset" | "hidden" | "image" | "checkbox" | "radio" | "file" | "range" | "color"
        );
    }
    // 仅元素自身的 contenteditable 属性（祖先继承不在此判定，最小切片）。
    elem.get_attribute("contenteditable")
        .is_some_and(|v| !v.eq_ignore_ascii_case("false"))
}

/// R5383：仅 contenteditable 宿主判定（盒级空内容 caret 臂门）——控件
///（input/textarea/select）归控件 caret 路径，此处不认。语义 =
/// `is_text_entry_node` 的 CE 分支单取。
fn is_contenteditable_host(node_id: NodeId, doc: Option<&Document>) -> bool {
    doc.and_then(|d| d.get(node_id)).is_some_and(|node| match &node.kind {
        zero_dom::NodeKind::Element(elem) => elem
            .get_attribute("contenteditable")
            .is_some_and(|v| !v.eq_ignore_ascii_case("false")),
        _ => false,
    })
}

/// :focus-visible 文本输入控件启发式：input（文本类 type）/textarea/select/
/// contenteditable 元素无论焦点来源（键盘/点击/JS）恒匹配 :focus-visible，
/// 显示 UA 焦点反馈。按钮类/隐藏/开关类 input type 不适用。
/// https://html.spec.whatwg.org/multipage/interaction.html#focus-visible-heuristic
/// https://drafts.csswg.org/selectors-4/#the-focus-visible-pseudo
fn is_text_entry_control(box_node: &LayoutBox, doc: Option<&Document>) -> bool {
    let Some(node_id) = box_node.node_id else {
        return false;
    };
    is_text_entry_node(node_id, doc)
}

/// R5176（css-transforms-1 §4 + CSS 2.1 Appendix E step 8）&
/// CSS Compositing-1 §3.1 (https://drafts.fxtf.org/compositing-1/#mix-blend-mode)：
/// 变换元素（transform ≠ none）与非 normal `mix-blend-mode` 元素均建立堆叠上下文，
/// 与 positioned 后代同属 step 6/8 绘制组，须按 tree order 混排，而非 steps 3/4/5
/// in-flow 相位（mix-blend-mode-blending-with-sibling：普通流兄弟先绘，再由
/// mix-blend-mode 堆叠上下文叠绘混合）。
/// collect_positioned_descendants 与主循环排除必须同判（收集集 ≡ 排除集，否则双绘/漏绘）。
/// 门：非 positioned；z_index == 0（非 positioned 元素的 z-index 不参与堆叠，v1 保守
/// 留 legacy 相位）；有样式且 transform ≠ none 或 mix-blend-mode ≠ normal。multicol 片段
/// 领地由调用方 `multicol_fragment_depth == 0` 快照另门（cso 子树无收集器可达）。
fn box_paints_in_transform_phase(box_node: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    if is_positioned_child(box_node) || box_node.z_index != 0 {
        return false;
    }
    box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
        !matches!(s.transform, TransformValue::None) || !matches!(s.mix_blend_mode, MixBlendModeComputedValue::Normal)
    })
}

/// R5139：子树内是否存在列流映射 OOF（含自身）。multicol 片段循环用其分流迟延
/// positioned 项——含映射后代的项须在片段窗口裁剪之后 flush（映射落点在源列窗口
/// 之外，窗口裁剪会整体截掉；CB 在 multicol 之外本就不参与碎片复制）。
fn subtree_has_mapped_oof(box_node: &LayoutBox) -> bool {
    box_node.oof_static_mapped || box_node.children.iter().any(subtree_has_mapped_oof)
}

/// 画布背景传播判定：background-image 图层列表是否含至少一个**可绘制**图层
///（Url 或 Gradient）。`background-image: none` 解析为 `vec![None]`（非空但无实际
/// 图层），不应触发画布传播（CSS §14.2，R879）。
fn has_paintable_bg_image(layers: &[zero_style_system::property::types::BackgroundImageComputedValue]) -> bool {
    layers.iter().any(|l| {
        !matches!(
            l,
            zero_style_system::property::types::BackgroundImageComputedValue::None
        )
    })
}

fn layout_canvas_extent(box_node: &LayoutBox, offset_x: f32, offset_y: f32) -> (f32, f32) {
    let abs_x = offset_x + box_node.x;
    let abs_y = offset_y + box_node.y;
    let mut max_x = abs_x + box_node.width;
    let mut max_y = abs_y + box_node.height;
    for child in &box_node.children {
        let (child_max_x, child_max_y) = layout_canvas_extent(child, abs_x, abs_y);
        if box_node.overflow_x == OverflowClip::Visible {
            max_x = max_x.max(child_max_x);
        }
        if box_node.overflow_y == OverflowClip::Visible {
            max_y = max_y.max(child_max_y);
        }
    }
    (max_x, max_y)
}

/// CSS Flexbox 1 §5.4 (https://www.w3.org/TR/css-flexbox-1/#painting) &
/// CSS Grid 1 §4.4 (https://www.w3.org/TR/css-grid-1/#z-order):
/// 父为 flex/grid 容器且子为带显式整数 `z-index` 的非 positioned item 时，
/// 该 item 即使 `position: static` 也建立堆叠上下文并按 z-index 参与所属
/// scope 的 step 2/6/7 绘制分层。
pub(super) fn is_z_indexed_flex_or_grid_item(
    parent: &LayoutBox,
    child: &LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> bool {
    if is_positioned_child(child) {
        return false;
    }
    let parent_is_flex_or_grid = parent.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
        matches!(
            s.display,
            DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
        )
    });
    if !parent_is_flex_or_grid {
        return false;
    }
    // `::scroll-button` / `::scroll-marker-group` 合成盒复用属主 `node_id`，其 `z-index`
    // 存于对应伪样式而非属主 `ComputedStyle`（scroll-buttons-layout-parent）。
    let effective_style: Option<&ComputedStyle> = child.node_id.and_then(|id| styles.get(&id)).and_then(|s| {
        if child.scroll_button_dir != 255 {
            s.scroll_buttons
                .as_deref()
                .and_then(|v| v.buttons.iter().find(|(d, _)| *d == child.scroll_button_dir))
                .map(|(_, ps)| ps.as_ref())
        } else if child.is_scroll_marker_group {
            s.scroll_marker_group.as_deref().map(|gp| gp.style.as_ref())
        } else {
            Some(s)
        }
    });
    effective_style.is_some_and(|s| matches!(s.z_index, zero_style_system::property::types::ZIndexValue::Integer(_)))
}

fn child_paint_sort_key(box_node: &LayoutBox, parent_is_flex_or_grid_container: bool) -> (u8, i32) {
    // CSS Flexbox 1 §5.4 / CSS Grid 1 §4.4：flex / grid item 的显式 z-index 在
    // position:static 下仍生效。
    if parent_is_flex_or_grid_container && !is_positioned_child(box_node) {
        if box_node.z_index < 0 {
            return (0, box_node.z_index);
        }
        if box_node.z_index > 0 {
            return (4, box_node.z_index);
        }
    }
    if is_positioned_child(box_node) {
        if box_node.z_index < 0 {
            // CSS 2.1 Appendix E step 2: negative z-index painted first
            (0, box_node.z_index)
        } else if box_node.creates_stacking_context {
            // CSS 2.1 Appendix E step 6/7: stacking context painted last
            (4, box_node.z_index)
        } else {
            // z-index: auto positioned (abspos/relative/fixed/sticky, 不建 SC)。
            // CSS 2.1 Appendix E step 6：主循环（paint_node 步 3/4/5）经 is_positioned_child
            // 过滤**排除**此类子元素，改由其所属 scope（positioned 祖先或根）的
            // collect_positioned_descendants 按 tree order 收集，于 normal flow 之后、正 z-index
            // SC 之前统一 flush（详见 paint_node 步 2/6/7）。此 (3,0) 不再驱动主循环排序，
            // 但仍参与 defer_abspos 等子循环的排序（auto-positioned 排在 real-SC (4,z) 之前）。
            (3, 0)
        }
    } else if matches!(box_node.float, FloatValue::None) {
        (1, 0)
    } else {
        (2, 0)
    }
}

/// 一个被延迟到所属 scope 的 step 6（normal flow 之后）绘制的 positioned descendant。
///
/// 收集时记录**已累积的绝对坐标**，flush 时以 `offset = abs - node.xy` 调用 paint，
/// 使 paint_node 内部 `offset + node.xy = abs` 还原到正确位置。
///
/// R3922：另携带收集路径上**最近 overflow 裁剪祖先**的裁剪矩形（CSS §11.1.1——
/// overflow 裁剪适用于 CB 为该元素或其后代的 positioned 后代；relative/sticky 子的
/// CB 即该 overflow 元素，须被裁）。flush 时对该项新增图元应用裁剪（R1080 multicol
/// 同款模式）——scope flush 在中间层 overflow 元素的 clip 步骤之后执行，不在收集处
/// 裁剪则 relative 后代永久逃逸裁剪（overflow-clip-margin-001 等 ×11 根因）。
/// abspos/fixed 的 CB 在上方（defer_abspos 语义）不受此约束，但其裁剪祖先若存在于
/// 收集路径中（中间 positioned 层），同样正确适用。
struct DeferredPositioned<'a> {
    node: &'a LayoutBox,
    abs_x: f32,
    abs_y: f32,
    clip_rect: Option<Rect>,
    /// R5255：随 clip_rect 同源携带的 shaped clip edge 半径（R5201）。
    /// 迟延 positioned/变换子此前只承接矩形补裁，圆角裁剪边漏成方角。
    clip_radii: Option<[f32; 4]>,
    /// R5472（仅 floats 收集项）：宿主块 NodeId（直接父盒）——flush 后 splice 目标
    /// 位查 float_pre_ink_pos 用；positioned/变换收集项恒 None（step 6/7/8 原位）。
    container: Option<NodeId>,
}

/// 子节点的 content-box origin（父 abs + padding + border，扣除 scroll 偏移）。
///
/// paint_node 与 collect_positioned_auto_descendants 共用此函数，确保两者
/// 的偏移累积**完全一致**（避免独立维护两套 offset 逻辑导致发散）。
fn child_content_origin(box_node: &LayoutBox, abs_x: f32, abs_y: f32) -> (f32, f32) {
    let mut cx = abs_x + box_node.padding_left + box_node.border_left;
    let mut cy = abs_y + box_node.padding_top + box_node.border_top;
    if matches!(box_node.overflow_x, OverflowClip::Scroll) {
        cx -= box_node.scroll_x;
    }
    if matches!(box_node.overflow_y, OverflowClip::Scroll) {
        cy -= box_node.scroll_y;
    }
    (cx, cy)
}

/// 滚动容器子树绘制的平移增量（nsx, nsy）——R4353 程序化滚动（scrollTop/
/// scrollLeft，hidden 容器同为程序化可滚动容器，css-overflow-3 §2.2：hidden =
/// clip + programmatic scroll）+ R5365 轴约定归一（cssom-view-1 §11.2：反向容器
/// script 值域 [-range, 0]，可滚范围两侧量取）+ scrollTop 钳到可滚动溢出范围
///（脚本超设不得过冲）。
///
/// `paint_node_inner` 子树内容 origin 主链与 gap rule 发射（gap_rules.rs）共用
/// 此函数，保证装饰与内容同步滚动、位移值不分叉；`is_root_scroller` 时 client
/// 面 = 视口（R5428，根盒 auto 高 = 文档高，按盒面钳会归零）。
pub(crate) fn scroll_paint_delta(
    box_node: &LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    scroll: Option<(f32, f32)>,
    is_root_scroller: bool,
    viewport_w: f32,
    viewport_h: f32,
) -> (f32, f32) {
    let Some((sx, sy)) = scroll else {
        return (0.0, 0.0);
    };
    // 仅滚动容器应用（css-overflow-3 §2.2：hidden/scroll/auto = scroll
    // container；visible/clip 非滚动容器——scrollTop 恒 0 不平移，
    // overflow-clip-cant-scroll 锚定）。根元素例外（视口滚动容器）。
    if !(matches!(box_node.overflow_x, OverflowClip::Hidden | OverflowClip::Scroll)
        || matches!(box_node.overflow_y, OverflowClip::Hidden | OverflowClip::Scroll)
        || is_root_scroller)
    {
        return (0.0, 0.0);
    }
    let (rev_x, rev_y) = box_node
        .node_id
        .and_then(|id| styles.get(&id))
        .map(reversed_scroll_axes)
        .unwrap_or((false, false));
    let (min_ox, min_oy, ex_w, ex_h) = scrollable_overflow_extent(box_node, Some(styles));
    // R5428：root-scroller 的 client 面 = 视口（cssom-view-1 §11.2——视口滚动
    // 值域按视口尺寸量取；根盒自身 auto 高 = 文档高，按盒面钳会归零）。
    let (client_w, client_h) = if is_root_scroller {
        (viewport_w, viewport_h)
    } else {
        (
            (box_node.width - box_node.border_left - box_node.border_right).max(0.0),
            (box_node.height - box_node.border_top - box_node.border_bottom).max(0.0),
        )
    };
    let nsx = if rev_x {
        let range = ((ex_w - min_ox) - client_w).max(0.0);
        sx.clamp(-range, 0.0)
    } else {
        let max_sx = (ex_w - client_w).max(0.0);
        sx.clamp(0.0, max_sx)
    };
    let nsy = if rev_y {
        let range = ((ex_h - min_oy) - client_h).max(0.0);
        sy.clamp(-range, 0.0)
    } else {
        let max_sy = (ex_h - client_h).max(0.0);
        sy.clamp(0.0, max_sy)
    };
    (nsx, nsy)
}

fn find_legend_layout(
    box_node: &LayoutBox,
    doc: &zero_dom::Document,
    content_x: f32,
    content_y: f32,
) -> Option<(f32, f32, f32)> {
    for child in &box_node.children {
        let child_x = content_x + child.x;
        let child_y = content_y + child.y;
        if child.node_id.is_some_and(|id| {
            doc.get(id).is_some_and(|node| {
                matches!(
                    &node.kind,
                    zero_dom::NodeKind::Element(element) if element.local_name() == "legend"
                )
            })
        }) {
            return Some((child_x, child.width, child.height));
        }
        let (nested_x, nested_y) = child_content_origin(child, child_x, child_y);
        if let Some(legend) = find_legend_layout(child, doc, nested_x, nested_y) {
            return Some(legend);
        }
    }
    None
}

/// CSS Containment §4：paint containment 是否对该元素触发 paint 层裁剪。
///
/// 须同时满足：(a) 启用 paint containment（`has_paint()`：Paint/Strict/Content/Custom 含
/// FLAG_PAINT）；(b) containment 对该 display 生效——排除 display:inline 非原子 /
/// contents / none（这些不生成可 contain 的容器盒，containment 无效，driving: WPT
/// paint-012：`contain:paint` 在 `<span>` 上不裁剪、不建 fixed containing block）。
///
/// **修复**：旧 `compute_needs_clip` 匹配 `ContainComputedValue::Custom(_)` 过宽——任何
/// Custom 值（如 `contain: size` / `contain: layout style`，**不含 paint**）都被裁剪。
/// 改用 `has_paint()` 精确判定 + 与 R2240 `is_flow_root` gate 同族的 inline 排除。
fn paint_containment_clips(contain: ContainComputedValue, display: DisplayValue) -> bool {
    contain.has_paint()
        && !matches!(
            display,
            DisplayValue::Inline | DisplayValue::Contents | DisplayValue::None
        )
}

/// 本盒是否因 paint containment 触发子内容裁剪（`overflow_clip_rect` containment
/// 臂输入；无 node 或无 style → false，与 compute_needs_clip 的 containment 臂同谓词）。
fn node_containment_clips(box_node: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    box_node
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| paint_containment_clips(s.contain.clone(), s.display.clone()))
}

/// R5155（css-contain-1 §3.1 paint containment 圆角裁剪）：contain:paint 的裁剪
/// 区域 = padding box 的圆角形状——四角半径取 border-box 百分比解析 + 相邻收缩
/// （css-backgrounds-3 §5.5）后扣减对应边 border 宽 clamp 0（与 border.rs 背景内
/// 圈公式一致）。返回 None = 无圆角（矩形裁剪，既有行为）。
/// R5201：overflow + border-radius 的 fill 圆角裁剪已由 overflow_clip_radii
/// 接通；图片/glyph/渐变/阴影仍案驱动。
/// FIXME: 椭圆双轴（border-radius 斜杠垂直半径）未消费，单 r 模型与绘制端
/// fill_rounded_rect 一致。
fn paint_containment_clip_radii(box_node: &LayoutBox, style: &ComputedStyle) -> Option<[f32; 4]> {
    if !paint_containment_clips(style.contain.clone(), style.display.clone()) {
        return None;
    }
    let border_box_w = box_node.border_left
        + box_node.padding_left
        + box_node.content_width
        + box_node.padding_right
        + box_node.border_right;
    let border_box_h = box_node.border_top
        + box_node.padding_top
        + box_node.content_height
        + box_node.padding_bottom
        + box_node.border_bottom;
    if border_box_w <= 0.0 || border_box_h <= 0.0 {
        return None;
    }
    let spec = super::helpers::BorderRadiusSpec::from_style_with_box(style, border_box_w, border_box_h);
    let clamp0 = |v: f32| v.max(0.0);
    let radii = [
        clamp0(spec.top_left - box_node.border_left.max(box_node.border_top)),
        clamp0(spec.top_right - box_node.border_top.max(box_node.border_right)),
        clamp0(spec.bottom_right - box_node.border_right.max(box_node.border_bottom)),
        clamp0(spec.bottom_left - box_node.border_bottom.max(box_node.border_left)),
    ];
    (radii[0] > 0.0 || radii[1] > 0.0 || radii[2] > 0.0 || radii[3] > 0.0).then_some(radii)
}

fn resolve_paint_font_size(font_size: &LengthValue) -> f32 {
    zero_style_system::computed::resolve_length(font_size, 16.0, None, None) as f32
}

/// R3924：rect() 单侧长度解析；`auto` 取 `auto_edge`（top/left = 0、
/// right/bottom = 边框盒对应边，CSS2 §11.1.2）。
fn resolve_clip_rect_side(value: &LengthValue, font_size_px: f32, auto_edge: f32) -> f32 {
    match value {
        LengthValue::Auto => auto_edge,
        LengthValue::Percentage(_) | LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_) => {
            0.0
        }
        other => zero_style_system::computed::resolve_length(other, font_size_px as f64, None, None) as f32,
    }
}

/// 判断节点是否需要对子内容裁剪（overflow 或 contain:paint/strict/content 触发）。
///
/// 从 paint_node 抽出，供 collect_positioned_auto_descendants 镜像 defer_abspos 条件，
/// 避免 scan 与 paint 对「该节点是否 defer_abspos」判定发散（致 double-paint 或漏绘）。
/// R5304（CSS UI 4 §appearance-switching）：绘制侧 used appearance。css-ui-4 的
/// 开关只有两态——`none`（关原生外观）与「一切其余值」（auto 与全部 legacy widget
/// 值都是兼容别名，used = 元素自身原生外观；非适配元素亦走原生，chromium 同：
/// webkit-appearance-radio/checkbox/button-001 断言与 auto ref 像素一致）。表单类
/// 元素按 tag/type 解析原生值，非表单元素回 Auto（无 widget chrome）。**仅绘制侧
/// 消费**：computed value（JS getComputedStyle 序列化）不经过本解析。
/// kill-switch `ZW_APPEARANCE_NATIVE_USED=0` 回退声明值逐字语义（R5304 前）。
/// R5365（cssom-view-1 §11.2）：滚动容器轴约定——内联轴反向 = RTL（direction）XOR
/// row-reverse（flex-direction，仅 flex 容器生效）：双反转（rtl + row-reverse）=
/// 正向约定（scrollLeft ∈ [0, max]，rtl-and-flex-row-reverse 案实证）。column-reverse
/// 反转块轴（仅 flex 容器）。反向容器 script 值域 [-scrollAmount, 0]（0 = 流 origin
/// 初始位）。FIXME: 竖排 writing-mode 下块/内联轴与物理轴交换未建模
///（css-writing-modes-3 §2 域挂账）。
pub(crate) fn reversed_scroll_axes(style: &ComputedStyle) -> (bool, bool) {
    let is_flex = matches!(style.display, DisplayValue::Flex | DisplayValue::InlineFlex);
    let row_reverse = is_flex && matches!(style.flex_direction, FlexDirectionValue::RowReverse);
    let rev_x = matches!(style.direction, DirectionValue::Rtl) ^ row_reverse;
    let rev_y = is_flex && matches!(style.flex_direction, FlexDirectionValue::ColumnReverse);
    (rev_x, rev_y)
}

/// R5365：传递性 scrollable overflow 跨度（box_node content-box 系）——直接子项
/// 不足以表达滚动溢出（table-cell-background-local：td 直子 100×100，孙代
/// 3000×3000 才是可滚内容）。递归下钻；遇溢出裁剪子树（hidden/scroll/auto/clip、
/// line-clamp）则以该子 border-box 为界（内部不外溢）；contain:layout 子树同界
///（css-contain-1 §3.1：超界溢出为 ink overflow 不达滚动机制，
/// contain-layout-ink-overflow-019 实证）；abspos/fixed 子盒只计自身矩形不递归
///（其 CB/transform 归属需专项分析，position-absolute-scrollable-overflow-zero
/// 实证挂账）。反向烘排的负向位置经 min 侧表达。
pub(crate) fn scrollable_overflow_extent(
    box_node: &LayoutBox,
    styles: Option<&HashMap<NodeId, ComputedStyle>>,
) -> (f32, f32, f32, f32) {
    /// CB 边界自持：该子盒自身为其 abspos 后代（含直接 abspos 子）的 CB，子树
    /// overflow 不逃逸到外层滚动容器。
    fn cb_boundary_for_abspos(child: &LayoutBox, styles: Option<&HashMap<NodeId, ComputedStyle>>) -> bool {
        child.is_absolute
            || child.is_fixed
            || child.hoisted_atomic
            || styles
                .and_then(|m| child.node_id.and_then(|id| m.get(&id)))
                .is_some_and(|s| {
                    s.contain.has_layout()
                        || !matches!(s.transform, TransformValue::None)
                        || s.position != PositionValue::Static
                })
    }
    fn walk(
        node: &LayoutBox,
        base_x: f32,
        base_y: f32,
        styles: Option<&HashMap<NodeId, ComputedStyle>>,
        acc: &mut (f32, f32, f32, f32),
        positioned_only: bool,
    ) {
        for child in &node.children {
            let cx = base_x + child.x;
            let cy = base_y + child.y;
            if positioned_only {
                // R5365：裁剪子树内的 positioned-only 收集。static 盒的 overflow 裁剪
                // 只作用于「CB 链穿过它」的后代（CSS2 §11.1.1）；abspos 后代的 CB 是
                // 最近 positioned 祖先、跳过 static 裁剪盒，仍计入外层滚动容器的
                // scrollable overflow（css-overflow-3 §2.2。驱动：
                // position-absolute-under-non-containing-stacking-context——ref 侧
                // in-flow green extent 350 / test 侧 abspos green 被剪枝 → 250，
                // 双侧 scroll 钳制非对称失配致误报）。
                if child.is_absolute {
                    acc.0 = acc.0.min(cx);
                    acc.1 = acc.1.min(cy);
                    acc.2 = acc.2.max(cx + child.width);
                    acc.3 = acc.3.max(cy + child.height);
                    // abspos 盒自身为其 positioned 后代的 CB：子树不逃逸，不继续下探。
                    continue;
                }
                if child.is_fixed || child.hoisted_atomic {
                    // fixed 的 CB = 视口，不入任何滚动容器 overflow
                    //（FIXME：transform 祖先内 fixed 按 abspos 语义归挂未建）。
                    continue;
                }
                // contain:layout/transform/positioned 中间盒为 abspos 后代的 CB 边界，
                // 其子树 overflow 是否向外传播归 css-contain-1 域（019/020 挂账），
                // 保守不穿过（FIXME: filter/will-change 建 CB 同未判）。
                if cb_boundary_for_abspos(child, styles) {
                    continue;
                }
                walk(child, cx + child.content_x, cy + child.content_y, styles, acc, true);
                continue;
            }
            acc.0 = acc.0.min(cx);
            acc.1 = acc.1.min(cy);
            acc.2 = acc.2.max(cx + child.width);
            acc.3 = acc.3.max(cy + child.height);
            let clips = child.overflow_x != OverflowClip::Visible
                || child.overflow_y != OverflowClip::Visible
                || child.line_clamp_clip
                || child.is_absolute
                || child.is_fixed
                || child.hoisted_atomic
                || styles
                    .and_then(|m| child.node_id.and_then(|id| m.get(&id)))
                    .is_some_and(|s| s.contain.has_layout());
            if !clips {
                walk(child, cx + child.content_x, cy + child.content_y, styles, acc, false);
            } else if styles.is_some() && !cb_boundary_for_abspos(child, styles) {
                // R5365：static 裁剪盒（overflow ≠ visible / line-clamp）不裁其 abspos
                // 后代（CB 链不过它），这些后代仍计入本滚动容器 scrollable overflow
                // ——positioned-only 模式继续下探收集。styles 缺失（effects 局部背景
                // 路径传 None）时无 CB 边界信息，保守维持剪枝（FIXME）。
                walk(child, cx + child.content_x, cy + child.content_y, styles, acc, true);
            }
        }
    }
    let mut acc = (f32::INFINITY, f32::INFINITY, 0.0f32, 0.0f32);
    // R5427：本盒直系行内内容（文本行盒）的溢出——行内内容不是子 LayoutBox，上方
    // walk 不可见；纯文本滚动容器（nbsp 长行 / 超行数文本，驱动：WPT
    // background-attachment-353 的 200×200 行溢出）此前 extent 恒缩回 content 盒
    // → local 定位区回退 padding 盒、脚本滚动钳 0。行盒计入 scrollable overflow
    //（css-overflow-3 §2.2）。门与消费方同口径：滚动容器（Hidden|Scroll，与 paint
    // 子内容平移门一致；Clip 不建滚动容器）＋ stored IFC 有效（宽度匹配，与
    // text.rs use_stored 同校验）＋非 multicol（列流存储行坐标已重映射）。
    // FIXME: 后代盒自身的行内行溢出传递未建模（无驱动案；R5365 子盒遍历仅覆盖
    // child-box 几何）。
    if inline_overflow_extent_enabled()
        && (matches!(box_node.overflow_x, OverflowClip::Hidden | OverflowClip::Scroll)
            || matches!(box_node.overflow_y, OverflowClip::Hidden | OverflowClip::Scroll))
        && !box_node.is_multicol
    {
        // 行 span 来源二选一：stored 行有效（宽度匹配，text.rs use_stored 同校验）取
        // 全 span（含 min 侧）；非 stored 容器（非 pure-Ahem，350 默认字体案）回退消费
        // layout 期聚合的标量 span `inline_overflow_extent`（min 侧恒原点，负向未建模）。
        let stored_valid =
            box_node.inline_layout.is_some() && (box_node.inline_layout_width - box_node.content_width).abs() < 1.0;
        let inline_span = if stored_valid {
            box_node.inline_layout.as_ref().map(|lines| {
                let mut span = (f32::INFINITY, f32::INFINITY, 0.0f32, 0.0f32);
                for line in lines {
                    span.1 = span.1.min(line.y);
                    span.3 = span.3.max(line.y + line.height);
                    for frag in &line.fragments {
                        span.0 = span.0.min(frag.x);
                        span.2 = span.2.max(frag.x + frag.width);
                    }
                }
                span
            })
        } else {
            box_node
                .inline_overflow_extent
                .map(|(right, bottom)| (0.0f32, 0.0f32, right, bottom))
        };
        if let Some((min_x, min_y, max_x, max_y)) = inline_span {
            acc.0 = acc.0.min(min_x);
            acc.1 = acc.1.min(min_y);
            acc.2 = acc.2.max(max_x);
            acc.3 = acc.3.max(max_y);
        }
    }
    walk(box_node, 0.0, 0.0, styles, &mut acc, false);
    acc
}

/// R5427 kill-switch（`ZW_INLINE_OVERFLOW_EXTENT=0` 回退纯子盒遍历——行内行溢出
/// 不入 extent，local 定位区/脚本滚动钳维持旧行为）。
// OPTIMIZATION：进程内只读一次（R5184 口径，同 nested_clip_intersect_enabled）。
fn inline_overflow_extent_enabled() -> bool {
    static KILL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *KILL.get_or_init(|| std::env::var("ZW_INLINE_OVERFLOW_EXTENT").as_deref() != Ok("0"))
}

/// R5428 kill-switch（`ZW_ROOT_VIEWPORT_SCROLL=0` 回退——'html' 滚动记录整体弃置，
/// 视口滚动不应用，同 R4353 期「canvas 渲染无视口滚动概念」旧行为）。
// OPTIMIZATION：进程内只读一次（R5184 口径）。
fn root_viewport_scroll_enabled() -> bool {
    static KILL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *KILL.get_or_init(|| std::env::var("ZW_ROOT_VIEWPORT_SCROLL").as_deref() != Ok("0"))
}

pub(super) fn effective_appearance(
    style: &ComputedStyle,
    box_node: &LayoutBox,
    doc: Option<&Document>,
) -> AppearanceComputedValue {
    use AppearanceComputedValue as A;
    static NATIVE_USED: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_APPEARANCE_NATIVE_USED").as_deref() != Ok("0"));
    if !*NATIVE_USED {
        return style.appearance.clone();
    }
    if matches!(style.appearance, A::None) {
        return A::None;
    }
    native_appearance_for_element(box_node, doc)
}

/// 元素的原生 widget appearance（css-ui-4 §appearance-switching auto 语义）。
fn native_appearance_for_element(box_node: &LayoutBox, doc: Option<&Document>) -> AppearanceComputedValue {
    use AppearanceComputedValue as A;
    let (Some(id), Some(doc)) = (box_node.node_id, doc) else {
        return A::Auto;
    };
    let Some(node) = doc.get(id) else {
        return A::Auto;
    };
    let zero_dom::NodeKind::Element(elem) = &node.kind else {
        return A::Auto;
    };
    let tag = elem.local_name().to_ascii_lowercase();
    let ty = elem.get_attribute("type").unwrap_or_default().to_ascii_lowercase();
    // 仅映射 ZW 有真实原生 chrome 的元素（checkbox/radio 填充臂 + button 族 2px 边框/
    // 文本基线）；其余 input 类型（text/search/range 等）与 textarea ZW 无独立 widget
    // chrome，回 Auto（paint_appearance 早退 = 素盒，≡ R5304 前 UA 样式渲染）。若映射到
    // 无臂值会落入 catchall 原灰色指示器，corpus 全域裸 input 扰动（R5304 取证）。
    match (tag.as_str(), ty.as_str()) {
        ("input", "checkbox") => A::Checkbox,
        ("input", "radio") => A::Radio,
        ("button", _) => A::Button,
        ("input", "button" | "submit" | "reset") => A::Button,
        _ => A::Auto,
    }
}

/// meter/progress 的 UA track chrome（R1670 UA 表 bg/border）在作者 `appearance: none`
/// 下不施画。
///
/// css-ui-4 §appearance-switching：meter/progress 的原生外观 = track 盒（UA bg/border
/// 与 value 填充条）整体；`none` = 素盒。appearance 初值 auto（cascade 无声明即 auto），
/// 故这两个 tag 的 computed `None` 即作者关闭意图。value 填充条的对应门在
/// `paint_progress_meter_value`（controls.rs）。driving：R1670
/// meter-appearance-none-rendering 族 mismatch 四页。
fn widget_track_chrome_suppressed(style: &ComputedStyle, box_node: &LayoutBox, doc: Option<&Document>) -> bool {
    if !matches!(style.appearance, AppearanceComputedValue::None) {
        return false;
    }
    let Some(id) = box_node.node_id else {
        return false;
    };
    let Some(node) = doc.and_then(|d| d.get(id)) else {
        return false;
    };
    matches!(&node.kind, zero_dom::NodeKind::Element(e)
        if e.local_name().eq_ignore_ascii_case("meter")
            || e.local_name().eq_ignore_ascii_case("progress"))
}

/// HTML §4.8.6 the-embed-element：embed 非 potentially active → represents nothing，
/// 不渲染盒（Chrome 无 layout object；ZW 布局盒保留、paint 整盒抑制——布局空间差异
/// 无语料驱动，像素契约同 Chrome）。potentially active 判据取渲染可见两腿：src set
/// 或 type set，且 src 缺席或值非空串（src="" 即便带 type 仍 nothing）。media 祖先 /
/// object 回退态两腿由布局层 fallback 子抑制结构满足（embed 为 void 本无子）。
/// driving：embed-represent-nothing-01/02（01 无 src+type、02 script 移除后重绘同门）。
/// https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-embed-element
pub(crate) fn embed_represents_nothing(doc: &Document, node_id: NodeId) -> bool {
    doc.get(node_id).is_some_and(|n| match &n.kind {
        zero_dom::NodeKind::Element(e) if e.local_name() == "embed" => {
            let src = e.get_attribute("src");
            let ty = e.get_attribute("type");
            !((src.is_some() || ty.is_some()) && src.is_none_or(|s| !s.is_empty()))
        }
        _ => false,
    })
}

fn compute_needs_clip(box_node: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, doc: Option<&Document>) -> bool {
    // R4066（CSS Overflow §3.3 overflow propagation）：根元素（html）的 overflow 传播到
    // 视口——自身不作内容裁剪盒；视口裁剪由画布边界自然完成。body 的 overflow 在 html
    // 无 overflow 声明时同样传播（html/body used overflow 归 style-system 面待接），paint
    // 侧先豁免 html（overflow-body-propagation-007/008/009：body/html clip 被误当盒裁剪，
    // 10000px 子裁成 sliver）。
    if let Some(node_id) = box_node.node_id
        && let Some(d) = doc
        && let Some(n) = d.get(node_id)
        && let zero_dom::NodeKind::Element(e) = &n.kind
        && e.local_name().eq_ignore_ascii_case("html")
    {
        return false;
    }
    // R3790：跨块 clamp 容器——内容（含 clamp 点前 float 溢出部分）裁剪到容器 padding-box
    //（css-overflow-4 with-floats-006 assert「clipped to the line-clamp container's content
    // edge」；容器自身 overflow 仍 visible，由 line_clamp_clip 标志触发隐式 clip）。
    if box_node.line_clamp_clip {
        return true;
    }
    if let Some(node_id) = box_node.node_id
        && let Some(style) = styles.get(&node_id)
    {
        box_node.overflow_x != OverflowClip::Visible
            || box_node.overflow_y != OverflowClip::Visible
            || paint_containment_clips(style.contain.clone(), style.display.clone())
    } else {
        box_node.overflow_x != OverflowClip::Visible || box_node.overflow_y != OverflowClip::Visible
    }
}

/// 计算 overflow 裁剪矩形（CSS §11.1.1 padding-box + Overflow 3 §3 overflow-clip-margin）。
///
/// 非 clip 轴（hidden/scroll/auto）按 padding-box 裁剪（既有行为）；clip 轴按
/// overflow-clip-margin 的基准盒（content-box/padding-box/border-box）± length 扩展。
/// 默认（PaddingBox + length 0）或全非 clip → padding-box，与旧实现字节一致（零行为变更）。
/// 仅调整 clip 轴，hidden/scroll/visible 轴保持 padding-box（零回归）。
fn overflow_clip_rect(box_node: &LayoutBox, abs_x: f32, abs_y: f32, containment_clips: bool) -> Rect {
    use zero_css_parser::values::OverflowClipMarginBox;
    // padding-box 边（既有 overflow 裁剪基线，CSS §11.1.1 裁到 padding-box）。
    let pad_x = abs_x + box_node.border_left;
    let pad_y = abs_y + box_node.border_top;
    let pad_w = box_node.padding_left + box_node.content_width + box_node.padding_right;
    let pad_h = box_node.padding_top + box_node.content_height + box_node.padding_bottom;
    let (mut x, mut y, mut w, mut h) = (pad_x, pad_y, pad_w, pad_h);
    // 仅当某轴为 clip 时按 overflow-clip-margin 调整该轴（hidden/scroll 始终忽略 margin）。
    // css-contain-1 §3.1：paint containment 使 used overflow=visible 的轴视同 clip，
    // 裁剪边 = overflow clip edge（含 clip-margin；driving: overflow-clip-margin-004）。
    // scroll 保持滚动语义不强转、hidden 轴维持 §11.1.1 padding-box 基线；margin=0
    //（默认）矩形与旧实现逐字节一致（零行为变更）。
    let clips_x = box_node.overflow_x == OverflowClip::Clip
        || (containment_clips && box_node.overflow_x == OverflowClip::Visible);
    let clips_y = box_node.overflow_y == OverflowClip::Clip
        || (containment_clips && box_node.overflow_y == OverflowClip::Visible);
    if clips_x {
        let (base_x, base_w) = match box_node.overflow_clip_margin_box {
            OverflowClipMarginBox::ContentBox => (pad_x + box_node.padding_left, box_node.content_width),
            OverflowClipMarginBox::PaddingBox => (pad_x, pad_w),
            OverflowClipMarginBox::BorderBox => (abs_x, pad_w + box_node.border_left + box_node.border_right),
        };
        let m = box_node.overflow_clip_margin_length;
        x = base_x - m;
        w = base_w + 2.0 * m;
    }
    if clips_y {
        let (base_y, base_h) = match box_node.overflow_clip_margin_box {
            OverflowClipMarginBox::ContentBox => (pad_y + box_node.padding_top, box_node.content_height),
            OverflowClipMarginBox::PaddingBox => (pad_y, pad_h),
            OverflowClipMarginBox::BorderBox => (abs_y, pad_h + box_node.border_top + box_node.border_bottom),
        };
        let m = box_node.overflow_clip_margin_length;
        y = base_y - m;
        h = base_h + 2.0 * m;
    }
    // R4036（CSS Overflow 3 §3）：`clip` 不像 hidden 那样把另一轴的 visible 强制改为
    // auto——单轴 clip 时另一轴（visible）**不裁剪**。裁剪矩形在该轴扩到界外值
    //（clip_all_primitives_to_rect 按矩形求交，±1e5 即等效不裁）。
    // hidden/scroll 轴维持 padding-box 既有基线（legacy：visible+hidden 组合按 §11.1.1
    // 折叠语义，既有绿面不动）。
    const CLIP_UNBOUNDED: f32 = 1.0e5;
    // containment 下双轴都视同 clip（§3.1 used overflow 强转），无可见轴放行臂。
    if !containment_clips && box_node.overflow_x == OverflowClip::Clip && box_node.overflow_y == OverflowClip::Visible {
        y = abs_y - CLIP_UNBOUNDED;
        h = 2.0 * CLIP_UNBOUNDED;
    }
    if !containment_clips && box_node.overflow_y == OverflowClip::Clip && box_node.overflow_x == OverflowClip::Visible {
        x = abs_x - CLIP_UNBOUNDED;
        w = 2.0 * CLIP_UNBOUNDED;
    }
    Rect::new(x, y, w, h)
}

/// R5201（CSS Overflow 3 §3）：overflow 裁剪区域的圆角——裁剪边形如外 box-shadow
/// spread（csswg #7103 消费记录）：相对 border-box 每侧取有符号内缩 dx（内缩为正、
/// 外扩为负），角半径 = clamp0(规格半径 − max(dx_x, dx_y))（R5155 邻边收缩同族；
/// clip 轴裁剪边 = 基准盒 ± margin，等价于 padding-box 半径 + spread）。单轴 clip
/// 时另一轴 ±1e5 无界，dx 取 max 自然落到有界轴。
/// gate = 任一轴非 `visible`（hidden/scroll/auto/clip 都会裁后代）。Chromium 对
/// `overflow: hidden` 同样按 border-radius 圆整裁剪边；morning.work 文章表
/// `border-radius: 8px; overflow: hidden` 走这条共享路径。无规格半径或四角全零 → None。
/// FIXME: 椭圆双轴（border-radius 斜杠垂直半径）未消费，单 r 模型与绘制端
/// fill_rounded_rect 一致。
fn overflow_clip_radii(
    box_node: &LayoutBox,
    style: &ComputedStyle,
    clip_rect: &Rect,
    abs_x: f32,
    abs_y: f32,
) -> Option<[f32; 4]> {
    // CSS Overflow 3 §3：裁剪轴的 overflow clip edge 随 border-radius 圆整。
    // hidden/scroll 与 clip 在 Chromium 上同样圆整；仅 visible 不裁后代。
    let clips = |o: OverflowClip| o != OverflowClip::Visible;
    if !clips(box_node.overflow_x) && !clips(box_node.overflow_y) {
        return None;
    }
    let bw = box_node.border_left
        + box_node.padding_left
        + box_node.content_width
        + box_node.padding_right
        + box_node.border_right;
    let bh = box_node.border_top
        + box_node.padding_top
        + box_node.content_height
        + box_node.padding_bottom
        + box_node.border_bottom;
    if bw <= 0.0 || bh <= 0.0 {
        return None;
    }
    let spec = super::helpers::BorderRadiusSpec::from_style_with_box(style, bw, bh);
    let dl = clip_rect.left() - abs_x;
    let dr = abs_x + bw - clip_rect.right();
    let dt = clip_rect.top() - abs_y;
    let db = abs_y + bh - clip_rect.bottom();
    let clamp0 = |v: f32| v.max(0.0);
    // 外扩（d<0）只放大非零规格角——方角保持方角（外阴影 spread 语义；R3922
    // 方形容器 + clip-margin 外扩曾被 `0−(−10)` 发明出圆角，迟延子被改写圆角，
    // R5255 实证）；内缩（d≥0）路径 clamp0 行为不变（R5201 判例）。
    let shape = |spec_r: f32, d: f32| if spec_r <= 0.0 { 0.0 } else { clamp0(spec_r - d) };
    let radii = [
        shape(spec.top_left, dl.max(dt)),
        shape(spec.top_right, dr.max(dt)),
        shape(spec.bottom_right, dr.max(db)),
        shape(spec.bottom_left, dl.max(db)),
    ];
    (radii[0] > 0.0 || radii[1] > 0.0 || radii[2] > 0.0 || radii[3] > 0.0).then_some(radii)
}

/// 收集 scope 根子树中所有 positioned descendants（z-index:auto pseudo-SC + real-SC，含嵌套），
/// 按 **tree order**（pre-order DFS）。
///
/// 遇任何 positioned 元素（自成 scope，不论 z-index）**不下钻**，直接收集；遇 in-flow/float
/// 下钻以找嵌套 positioned。镜像 paint_node 的 defer_abspos 排除（非 positioned overflow 的
/// 直接 abspos/fixed 子元素由 defer_abspos 循环绘制，不纳入 flush）与 multicol column-span
/// 跳过（由 multicol 循环处理）。flush 时按 z_index 分 step 2(<0)/6(==0)/7(>0) 绘制。
///
/// R3922：下钻时携带路径上最近 overflow 裁剪祖先的裁剪矩形（`clip_rect`），收集项原样
/// 记录、flush 时应用（CSS §11.1.1——relative/sticky 后代的 CB 是该 overflow 元素，
/// scope flush 晚于中间层 clip 步骤，不在 flush 处补裁则逃逸；R1080 multicol 同款）。
/// 收集路径上所有中间层均非 positioned → 任意收集项的 CB 恒为 scope 根：
/// - 裁剪祖先 = scope 根自身 → CB 在裁剪元素内，abspos/relative/sticky 全部适用；
/// - 裁剪祖先 = 路径中间层（scope 根的 in-flow 后代）→ abspos/fixed 的 CB 在其上方，
///   维持既有「abspos 逃逸非 positioned overflow 裁剪」语义，收集时清除矩形
///   （CSS §11.1.1 + paint_node defer_abspos 注释；relative/sticky 的 CB = overflow
///   中间层本身 = static 父，适用裁剪、保留矩形）。
///
/// R5391：携带矩形沿途取**交集**（css-overflow-3 可视域 = 裁剪矩形组合）——
/// 「最近者优先覆盖」使外层裁剪对迟延 positioned 后代丢失
/// （clipped-scroller-add-content 1.25% 实证）。kill-switch
/// `ZW_NESTED_CLIP_INTERSECT=0` 回退最近者优先。
#[allow(clippy::too_many_arguments)]
fn collect_positioned_descendants<'a>(
    box_node: &'a LayoutBox,
    abs_x: f32,
    abs_y: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
    out: &mut Vec<DeferredPositioned<'a>>,
    doc: Option<&zero_dom::Document>,
    transform_phase: bool,
    flex_grid_z_defer: bool,
    scroll_offsets: &HashMap<NodeId, (f32, f32)>,
    viewport_w: f32,
    viewport_h: f32,
) {
    collect_positioned_descendants_inner(
        box_node,
        abs_x,
        abs_y,
        styles,
        None,
        None,
        false,
        out,
        doc,
        transform_phase,
        flex_grid_z_defer,
        scroll_offsets,
        viewport_w,
        viewport_h,
        (0.0, 0.0),
        (0.0, 0.0),
    );
}

/// R5391 kill-switch（`ZW_NESTED_CLIP_INTERSECT=0` 回退 R3922 最近者优先覆盖）。
// OPTIMIZATION：进程内只读一次（R5184 口径）——collect 在 paint 逐子树热路径，
// `env::var` 每次上锁扫描 environ（R5108 热点教训）。kill-switch 约定进程启动前
// 设定，读一次与逐次读语义等价。
fn nested_clip_intersect_enabled() -> bool {
    static KILL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *KILL.get_or_init(|| std::env::var("ZW_NESTED_CLIP_INTERSECT").as_deref() != Ok("0"))
}

/// R5420 kill-switch（`ZW_FLOAT_GLOBAL_TREE_ORDER=0` 回退 per-container float 后置
/// 旧序——floats 回主循环绘制、scope 收集/flush 全跳过）。
// OPTIMIZATION：进程内只读一次（R5184 口径，同 nested_clip_intersect_enabled）。
fn float_global_tree_order_enabled() -> bool {
    static KILL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *KILL.get_or_init(|| std::env::var("ZW_FLOAT_GLOBAL_TREE_ORDER").as_deref() != Ok("0"))
}

/// R5472 kill-switch（`ZW_FLOAT_APP_E_INSERT=0` 跳过 floats flush 段 splice——flush
/// 段留在下降末（floats 绘在行内墨上，R5420 原位）。 OnceLock 单读，OFF 反证走
/// 独立测试进程（R3858 教训）。
fn floats_app_e_insert_enabled() -> bool {
    static KILL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *KILL.get_or_init(|| std::env::var("ZW_FLOAT_APP_E_INSERT").as_deref() != Ok("0"))
}

/// R5472 splice 守卫：[from..to) 内含状态性/位置性破坏 op（BlendMode 标记之后入
/// src 缓冲、Transform/Clip 对已绘内容做位置性后处理、Filter 作用于已绘区域）或
/// 存在 animation scope（draw_order 半开区间按 paint 期索引绑定，splice 移位失效）
/// 时放弃本 scope 的 splice，保持 flush 段原位。
fn splice_range_state_safe(ops: &[DrawOp], from: usize, to: usize, has_animation_scopes: bool) -> bool {
    !has_animation_scopes
        && !ops[from..to].iter().any(|op| {
            matches!(
                op,
                DrawOp::BlendMode(_)
                    | DrawOp::BlendModeEnd
                    | DrawOp::Transform(_)
                    | DrawOp::Clip(_)
                    | DrawOp::Filter(_)
            )
        })
}

/// R5420：float 延迟谓词——collect_floats_descendants 的收集判 ≡ 领地内 in_flow
/// 滤除判（collect ≡ 排除镜像，R5176 同纪律：两处异判必然漏绘/双绘）。positioned /
/// transform 相位 / SC 创建者在收集器里先行排除（自成 scope，域内 floats 归其自身
/// 域）；in_flow 表（collapse_sweep_in_flow）本身恒排除 positioned 与 transform 相位
/// 子——此处重复列出的分支为镜像文档，保证任一侧扩门时另一侧同改。
fn r5420_float_deferred(child: &LayoutBox, transform_phase: bool, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    !matches!(child.float, FloatValue::None)
        && !is_positioned_child(child)
        && !child.creates_stacking_context
        && !(transform_phase && box_paints_in_transform_phase(child, styles))
}

/// R5420（CSS 2.2 Appendix E step 4）：收集 scope 根子树中所有**非 positioned float
/// 后代**（跨普通块边界、tree order pre-order），flush 按 step 4 全局树序绘制
/// （见 paint_node floats flush 段）。遇 float 收集即停——其子树（含嵌套 floats）
/// 随其递归 paint_node 内既有 per-node float 后置序绘制，DFS 前序即全局树序
///（chromium PaintLayer 平面化同型：普通块不建 layer，其内 floats 挂最近 layer
/// 祖先按全局树序；per-container 局部后置排序无法实现跨块全局树序，R503 同型教训）。
/// 下钻排除与 collect_positioned_descendants 同型镜像：positioned / transform 相位
///（R5176）/ SC 创建者不下钻（其域内 floats 归其自身域）；multicol cso 子跳过。
/// clip 链（R3922/R5391 交集同款）**恒保留**——floats 是 in-flow 系内容，
/// CSS §11.1.1 overflow 裁剪对其后代恒适用（无 positioned CB 语义的清除分支）。
#[allow(clippy::too_many_arguments)]
fn collect_floats_descendants<'a>(
    box_node: &'a LayoutBox,
    abs_x: f32,
    abs_y: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
    out: &mut Vec<DeferredPositioned<'a>>,
    doc: Option<&zero_dom::Document>,
    transform_phase: bool,
    scroll_offsets: &HashMap<NodeId, (f32, f32)>,
    viewport_w: f32,
    viewport_h: f32,
) {
    collect_floats_descendants_inner(
        box_node,
        abs_x,
        abs_y,
        styles,
        None,
        None,
        out,
        doc,
        transform_phase,
        scroll_offsets,
        viewport_w,
        viewport_h,
    );
}

#[allow(clippy::too_many_arguments)]
fn collect_floats_descendants_inner<'a>(
    box_node: &'a LayoutBox,
    abs_x: f32,
    abs_y: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
    clip_rect: Option<Rect>,
    clip_radii: Option<[f32; 4]>,
    out: &mut Vec<DeferredPositioned<'a>>,
    doc: Option<&zero_dom::Document>,
    transform_phase: bool,
    scroll_offsets: &HashMap<NodeId, (f32, f32)>,
    viewport_w: f32,
    viewport_h: f32,
) {
    let (raw_cx, raw_cy) = child_content_origin(box_node, abs_x, abs_y);
    let scroll_entry = box_node.node_id.and_then(|id| scroll_offsets.get(&id)).copied();
    let (sdx, sdy) = scroll_paint_delta(box_node, styles, scroll_entry, false, viewport_w, viewport_h);
    let (cx, cy) = (raw_cx - sdx, raw_cy - sdy);
    let needs_clip = compute_needs_clip(box_node, styles, doc);
    // R3922：本节点自身即 overflow 裁剪祖先 → 更新携带矩形（沿途交集，R5391）。
    // **与 positioned 收集器的差异点**：line_clamp_clip（R3790 隐式裁剪）**入携带**
    // ——floats 是 in-flow 系内容，css-overflow-4 with-floats-006「clamp 点前 BFC 内
    // float 不隐藏但裁剪到 clamp 容器 content edge」明文适用；flush 施绘晚于中间层
    // 既有 clip 步骤，不携带则 clamp 点后 float 段永久逃逸（006 A/B 实证 ✗1.19%
    // 3/3）。positioned 收集器的 line_clamp 豁免（R3922：CB 链在 clamp 容器之外，
    // line-clamp-with-abspos-023）是 positioned CB 语义特例，floats 不适用。
    let css_overflow_clips = needs_clip;
    let (clip_rect, clip_radii) = if css_overflow_clips {
        // R5429：containment 臂传入（floats 携带矩形与主裁剪同源，css-contain-1 §3.1）。
        let rect = overflow_clip_rect(box_node, abs_x, abs_y, node_containment_clips(box_node, styles));
        let radii = box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .and_then(|s| overflow_clip_radii(box_node, s, &rect, abs_x, abs_y));
        let rect = if nested_clip_intersect_enabled() {
            match clip_rect {
                Some(outer) => outer
                    .intersection(&rect)
                    .unwrap_or_else(|| Rect::new(outer.left(), outer.top(), 0.0, 0.0)),
                None => rect,
            }
        } else {
            rect
        };
        (Some(rect), radii)
    } else {
        (clip_rect, clip_radii)
    };
    let is_multicol = box_node.is_multicol;
    for child in &box_node.children {
        // 多列 column-span 子元素由 multicol 循环处理
        if is_multicol && !child.column_span_offsets.is_empty() {
            continue;
        }
        let child_abs_x = cx + child.x;
        let child_abs_y = cy + child.y;
        if is_positioned_child(child) {
            // positioned 自成 scope（defer_abspos 的直接 abspos/fixed 子由其 overflow
            // defer 循环绘制）——其域内 floats 均归其自身域，不收集不下钻。
            continue;
        }
        if transform_phase && box_paints_in_transform_phase(child, styles) {
            // R5176：变换 float 与 positioned 同属 step 8 组——scope step 6 flush
            // 施绘，不入 floats 收集。
            continue;
        }
        if child.creates_stacking_context {
            // SC 创建者（float+SC 同理）自成 scope，其域内 floats 由它自己的
            // collect/flush 收集。不下钻避免 double-collect（R505 同理）。
            continue;
        }
        if r5420_float_deferred(child, transform_phase, styles) {
            // float（非 positioned 非 SC 非 transform 相位）：收集即停（子树随其
            // 递归 paint 绘制，嵌套 float 维持 DFS 旧序）。
            out.push(DeferredPositioned {
                node: child,
                abs_x: child_abs_x,
                abs_y: child_abs_y,
                clip_rect,
                clip_radii,
                container: box_node.node_id,
            });
            continue;
        }
        // in-flow 非 scope：下钻找嵌套 floats。
        collect_floats_descendants_inner(
            child,
            child_abs_x,
            child_abs_y,
            styles,
            clip_rect,
            clip_radii,
            out,
            doc,
            transform_phase,
            scroll_offsets,
            viewport_w,
            viewport_h,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_positioned_descendants_inner<'a>(
    box_node: &'a LayoutBox,
    abs_x: f32,
    abs_y: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
    clip_rect: Option<Rect>,
    clip_radii: Option<[f32; 4]>,
    clip_is_scope_root: bool,
    out: &mut Vec<DeferredPositioned<'a>>,
    doc: Option<&zero_dom::Document>,
    transform_phase: bool,
    flex_grid_z_defer: bool,
    scroll_offsets: &HashMap<NodeId, (f32, f32)>,
    viewport_w: f32,
    viewport_h: f32,
    scope_scroll: (f32, f32),
    non_cb_scroll: (f32, f32),
) {
    let (raw_cx, raw_cy) = child_content_origin(box_node, abs_x, abs_y);
    let scroll_entry = box_node.node_id.and_then(|id| scroll_offsets.get(&id)).copied();
    let (sdx, sdy) = scroll_paint_delta(box_node, styles, scroll_entry, false, viewport_w, viewport_h);
    let (cx, cy) = (raw_cx - sdx, raw_cy - sdy);
    let self_positioned = is_positioned_child(box_node);
    // 区分两类滚动容器：scope 根自身（positioned）为其 abspos 后代的 CB，其滚动同步作用于
    // abspos（仅 fixed 例外）；中间层非定位滚动容器不是 abspos CB，其滚动仅作用于
    // in-flow/relative/sticky/transform 后代，abspos/fixed 收集时加回 non_cb_scroll 抵消。
    let next_scope_scroll = (scope_scroll.0 + sdx, scope_scroll.1 + sdy);
    let next_non_cb_scroll = if !self_positioned {
        (non_cb_scroll.0 + sdx, non_cb_scroll.1 + sdy)
    } else {
        non_cb_scroll
    };
    let needs_clip = compute_needs_clip(box_node, styles, doc);
    // R3922：本节点自身即 overflow 裁剪祖先 → 更新携带矩形（最近者优先覆盖外层）。
    // line_clamp_clip（R3790 隐式裁剪）**不**进入携带矩形——其 clamp 语义由布局期
    // hide 与既有主循环 clip 承担；迟延 positioned 子树（CB 链在 clamp 容器之外，如
    // line-clamp-with-abspos-023 的 abspos 在 clamp 点后容器外可见）不适用容器
    // padding-box 裁剪，携带会误裁（A/B 实证）。
    let css_overflow_clips = needs_clip && !box_node.line_clamp_clip;
    // R5255：矩形与 shaped edge 半径（R5201）同源计算、同源覆盖——迟延子补裁时
    // 二者成对生效，避免只带矩形漏方角。
    let (clip_rect, clip_radii) = if css_overflow_clips {
        // R5429：containment 臂传入（迟延 positioned 携带矩形与主裁剪同源）。
        let rect = overflow_clip_rect(box_node, abs_x, abs_y, node_containment_clips(box_node, styles));
        let radii = box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .and_then(|s| overflow_clip_radii(box_node, s, &rect, abs_x, abs_y));
        // R5391：嵌套裁剪器矩形取**交集**（css-overflow-3：可视域 = 沿途裁剪
        // 矩形组合）——R3922「最近者优先覆盖外层」单矩形使外层裁剪丢失
        //（clipped-scroller-add-content：外层 hidden 对滚动后 relative 内容
        // 漏裁 20px 带 1.25% 实证；normal flow 路径逐层 clip 双裁都生效，
        // 携带矩形须同语义）。交集空 = 完全不可见，以零面积矩形承载（None
        // 在消费端义为「不裁」）。kill-switch `ZW_NESTED_CLIP_INTERSECT=0`
        // 回退最近者优先。圆角 shaped edge 仍取最近层（多圆角裁剪器交集合成
        // 未做 FIXME）。
        let rect = if nested_clip_intersect_enabled() {
            match clip_rect {
                Some(outer) => outer
                    .intersection(&rect)
                    .unwrap_or_else(|| Rect::new(outer.left(), outer.top(), 0.0, 0.0)),
                None => rect,
            }
        } else {
            rect
        };
        (Some(rect), radii)
    } else {
        (clip_rect, clip_radii)
    };
    let clip_is_scope_root = if css_overflow_clips { clip_is_scope_root } else { false };
    let is_multicol = box_node.is_multicol;
    let defer_abspos = needs_clip && !self_positioned && !is_multicol;
    for child in &box_node.children {
        // 多列 column-span 子元素由 multicol 循环处理
        if is_multicol && !child.column_span_offsets.is_empty() {
            continue;
        }
        let child_abs_x = cx + child.x;
        let child_abs_y = cy + child.y;
        if is_positioned_child(child) {
            // defer_abspos 处理的直接 abspos/fixed 子元素由其循环绘制，跳过避免 double-paint
            if defer_abspos && (child.is_absolute || child.is_fixed) {
                continue;
            }
            // CB 恒为 scope 根：矩形来自 scope 根自身 → 保留；来自中间层且本项是
            // abspos/fixed（CB 在中间层上方）→ 清除。
            let (child_clip, child_radii) = if (child.is_absolute || child.is_fixed) && !clip_is_scope_root {
                (None, None)
            } else {
                (clip_rect, clip_radii)
            };
            // fixed 不随任何容器滚动；CB 在非定位滚动容器之上的 abspos 不随中间层非定位容器滚动。
            let (adj_x, adj_y) = if child.is_fixed {
                (child_abs_x + next_scope_scroll.0, child_abs_y + next_scope_scroll.1)
            } else if child.is_absolute {
                (child_abs_x + next_non_cb_scroll.0, child_abs_y + next_non_cb_scroll.1)
            } else {
                (child_abs_x, child_abs_y)
            };
            // 所有 positioned（z-index:auto pseudo-SC + real-SC）收集到所属 scope，
            // 不下钻（positioned 自成 scope），flush 时按 z_index 分 step 2/6/7。
            out.push(DeferredPositioned {
                node: child,
                abs_x: adj_x,
                abs_y: adj_y,
                clip_rect: child_clip,
                clip_radii: child_radii,
                container: None,
            });
        } else if flex_grid_z_defer && is_z_indexed_flex_or_grid_item(box_node, child, styles) {
            // CSS Flexbox 1 §5.4 / CSS Grid 1 §4.4：带显式整数 z-index 的静态 flex/grid
            // item 建立堆叠上下文，收集到所属 scope 按 z_index 分 step 2/6/7 绘制（不下钻，
            // 其自身 creates_stacking_context 负责收集自身后代；裁剪矩形照 relative 保留）。
            out.push(DeferredPositioned {
                node: child,
                abs_x: child_abs_x,
                abs_y: child_abs_y,
                clip_rect,
                clip_radii,
                container: None,
            });
        } else if transform_phase && box_paints_in_transform_phase(child, styles) {
            // R5176（css-transforms-1 §4 + App E step 8）：in-flow/float 变换元素与
            // positioned 同属 step 8 组——收集到所属 scope（z_index==0 桶，tree order
            // 与 positioned 项混排），step 6 flush 施绘；不下钻（transform 自成 SC
            // scope，其 positioned/变换后代由它自己的 collect/flush 在其效果窗口内
            // 收集，R505 同理）。裁剪矩形照 relative/sticky 口径整保留——变换元素的
            // CB 仍是 static 父链（transform 只改变其后代 CB），恒在裁剪祖先子树内。
            // multicol 片段领地不入（调用方以 depth==0 快照传参，见
            // multicol_fragment_depth）。
            out.push(DeferredPositioned {
                node: child,
                abs_x: child_abs_x,
                abs_y: child_abs_y,
                clip_rect,
                clip_radii,
                container: None,
            });
        } else if child.creates_stacking_context {
            // in-flow 但建立堆叠上下文（opacity<1/transform/filter 等 CSS3 SC 触发器）：
            // 自成 scope，其 positioned 后代由它自己的 collect/flush 收集。不下钻避免
            // double-collect（否则本 scope 会把其后代也收进来，与子 scope 重复绘制）。
            // 子元素本身仍在主循环 in-flow 绘制（SC 不改变自身 paint 位置，只隔离后代堆叠）。
            continue;
        } else {
            // in-flow/float 非 scope：下钻找嵌套 positioned
            collect_positioned_descendants_inner(
                child,
                child_abs_x,
                child_abs_y,
                styles,
                clip_rect,
                clip_radii,
                true,
                out,
                doc,
                transform_phase,
                flex_grid_z_defer,
                scroll_offsets,
                viewport_w,
                viewport_h,
                next_scope_scroll,
                next_non_cb_scroll,
            );
        }
    }
}

/// R5139：采 multicol 容器片段循环领地内含列流映射 OOF（`oof_static_mapped`）的
/// positioned 项，供容器级 flush 统一施绘（paint_as_multicol 片段循环后唯一施绘位）。
/// 常规 `collect_positioned_descendants` 对 multicol 的 cso 子元素 skip（交其自身片段
/// 循环），映射项因此常规路径不可达；嵌套 multicol 时内层（自身亦 cso 子）整层可能被
/// 溢出行跳过、其片段循环永不运行——只能自最外层容器深采。只走片段循环领地（cso 非空
/// 子）：无 cso 子由主 collect 覆盖，避免双采（FIXME：嵌套内层的非 cso 直接 positioned
/// 映射子两项均不入，corpus 未涉，挂账）；positioned 自成 scope 不下钻；SC 子树由其
/// 自身 scope 收集绘制，不重复。项坐标按**未位移**主片段位（child.x/y，position_multi
/// col_children 保真）组合——布局期列流映射把映射项坐标改写为容器相对最终位，未位移链
/// 即落映射位。携带裁剪置 None：映射 OOF 的 CB 在 multicol 之外，容器链上的中间
/// overflow 裁剪祖先对其不适用（css-overflow-3：裁剪不作用于 CB 在其外的 positioned
/// 后代）。
fn collect_mapped_oof_in_multicol<'a>(
    box_node: &'a LayoutBox,
    content_x: f32,
    content_y: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
    out: &mut Vec<DeferredPositioned<'a>>,
    doc: Option<&zero_dom::Document>,
) {
    for child in &box_node.children {
        // 无 cso 子不经片段循环，主 collect 已覆盖。
        if child.column_span_offsets.is_empty() {
            continue;
        }
        let child_abs_x = content_x + child.x;
        let child_abs_y = content_y + child.y;
        if is_positioned_child(child) {
            if subtree_has_mapped_oof(child) {
                out.push(DeferredPositioned {
                    node: child,
                    abs_x: child_abs_x,
                    abs_y: child_abs_y,
                    clip_rect: None,
                    clip_radii: None,
                    container: None,
                });
            }
        } else if child.creates_stacking_context {
            continue;
        } else if child.is_multicol {
            // 内层 multicol：以其内容原点递归（border/padding 补回，镜像 content_x 定义）。
            collect_mapped_oof_in_multicol(
                child,
                child_abs_x + child.border_left + child.padding_left,
                child_abs_y + child.border_top + child.padding_top,
                styles,
                out,
                doc,
            );
        } else {
            let mut sub: Vec<DeferredPositioned> = Vec::new();
            // R5176：multicol 片段领地内变换子不入相位重排（领地主循环不排除，收集会
            // 双绘）——transform_phase 恒 false；变换子树内的映射 OOF 留 legacy 域。
            let empty_scroll = HashMap::new();
            collect_positioned_descendants_inner(
                child,
                child_abs_x,
                child_abs_y,
                styles,
                None,
                None,
                false,
                &mut sub,
                doc,
                false,
                false,
                &empty_scroll,
                0.0,
                0.0,
                (0.0, 0.0),
                (0.0, 0.0),
            );
            out.extend(sub.into_iter().filter(|i| subtree_has_mapped_oof(i.node)));
        }
    }
}

/// R5410：负 z-index flex item 下沉门的父面判定（kill-switch 折叠进返回值；
/// 主子循环与 collapse sweep 两循环共用，保证排序序一致）。
impl Painter {
    pub(crate) fn flex_neg_z_parent_gate(&self, box_node: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
        self.flex_item_neg_z_enabled
            && box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                matches!(
                    s.display,
                    DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
                )
            })
    }
}

fn ordered_child_indices<F>(children: &[LayoutBox], parent_is_flex_container: bool, mut include: F) -> Vec<usize>
where
    F: FnMut(&LayoutBox) -> bool,
{
    let mut ordered: Vec<usize> = children
        .iter()
        .enumerate()
        .filter_map(|(idx, child)| include(child).then_some(idx))
        .collect();
    ordered.sort_by(|&left, &right| {
        child_paint_sort_key(&children[left], parent_is_flex_container)
            .cmp(&child_paint_sort_key(&children[right], parent_is_flex_container))
            .then(left.cmp(&right))
    });
    ordered
}

impl Painter {
    /// 创建新的绘制命令生成器。
    /// 性能门禁优化 S7（2026-08-08）：paint 内逐字符测量缓存。
    ///
    /// 键 = (font_id, char, font_size bits, is_ahem)；同一组合在 paint 阶段只
    /// 测量一次（measure 回调含 HashMap probe + 可能的光栅化，逐字符调用是
    /// paint 占 83% 的主因之一）。font_id 进键（ZRG-2026-08-15）：同帧多字体
    /// 同字号同字符不再跨字体污染。
    pub(crate) fn measure_char_cached(&self, font_id: u32, ch: char, font_size: f32, is_ahem: bool) -> f32 {
        let key = (font_id, ch as u32, font_size.to_bits(), is_ahem);
        if let Some(&w) = self.measure_cache.borrow().get(&key) {
            return w;
        }
        let w = crate::measure_char_for_font(font_id, ch, font_size, is_ahem);
        self.measure_cache.borrow_mut().insert(key, w);
        w
    }

    /// 创建新的 painter。
    pub fn new() -> Self {
        Self {
            primitives: RenderPrimitives::new(),
            corner_shape_clip: None,
            measure_cache: std::cell::RefCell::new(std::collections::HashMap::new()),
            painted_inline_nodes: HashSet::new(),
            pending_inline_bg_pos: HashMap::new(),
            inline_bg_z_order_enabled: std::env::var("ZW_INLINE_BG_Z_ORDER").as_deref() != Ok("0"),
            inline_frag_visibility_enabled: std::env::var("ZW_INLINE_FRAG_VISIBILITY").as_deref() != Ok("0"),
            flex_item_neg_z_enabled: std::env::var("ZW_FLEX_ITEM_NEG_Z").as_deref() != Ok("0"),
            ce_caret_enabled: std::env::var("ZW_CE_CARET").as_deref() != Ok("0"),
            ce_caret_sel_enabled: std::env::var("ZW_CE_CARET_SEL").as_deref() != Ok("0"),
            ce_caret_sel_target: None,
            pending_ce_caret_eol: None,
            inline_wrapper_bg_enabled: std::env::var("ZW_INLINE_WRAPPER_BG").as_deref() != Ok("0"),
            inline_bleed_enabled: std::env::var("ZW_INLINE_BLEED").as_deref() == Ok("1"),
            inline_ca_paint_enabled: std::env::var("ZW_INLINE_CA_PAINT").as_deref() != Ok("0"),
            inline_ca_expand_enabled: std::env::var("ZW_INLINE_CA_EXPAND").as_deref() != Ok("0"),
            inline_bg_ml_gate_enabled: std::env::var("ZW_INLINE_BG_ML_GATE").as_deref() != Ok("0"),
            inline_owner_max_lh: HashMap::new(),
            mc_paint_nesting: 0,
            mc_flow_clip: None,
            mc_frag_repaint: false,
            perspective_ctx: Vec::new(),
            backface_ctx: Vec::new(),
            backface_3d_ctx_enabled: std::env::var("ZW_BACKFACE_3D_CTX").as_deref() != Ok("0"),
            parent_perspective_enabled: std::env::var("ZW_PARENT_PERSPECTIVE").as_deref() != Ok("0"),
            transform_paint_phase_enabled: std::env::var("ZW_TRANSFORM_PAINT_PHASE").as_deref() != Ok("0"),
            border_diagonal_join_enabled: std::env::var("ZW_BORDER_DIAGONAL_JOIN").as_deref() != Ok("0"),
            border_image_draw_process_enabled: std::env::var("ZW_BORDER_IMAGE_DRAW_PROCESS").as_deref() != Ok("0"),
            transform_solid_fill_direct_enabled: std::env::var("ZW_TRANSFORM_SOLID_FILL_DIRECT").as_deref() != Ok("0"),
            multicol_fragment_depth: 0,
            collapse_cell_phase: None,
            paint_skip_nodes: HashSet::new(),
            viv_leaf_ifc_unconstrained: HashSet::new(),
            grid_gap_geometry: HashMap::new(),
            counters: HashMap::new(),
            bg_clip_text_color: Vec::new(),
            image_solid_colors: HashMap::new(),
            skip_indicators: true,
            image_sizes: HashMap::new(),
            image_no_ratio_keys: std::collections::HashMap::new(),
            image_ratio_keys: std::collections::HashMap::new(),
            image_natural_sizes: HashMap::new(),
            form_control_values: HashMap::new(),
            form_control_compositions: HashMap::new(),
            focused_node: None,
            focused_from_keyboard: false,
            focus_ring_bands: Vec::new(),
            font_resolver: HashMap::new(),
            font_resolver_lower: HashMap::new(),
            font_id_cache: std::cell::RefCell::new(std::collections::HashMap::new()),
            font_ids_cache: std::cell::RefCell::new(std::collections::HashMap::new()),
            generic_font_ids: HashSet::new(),
            viewport_w: 0.0,
            viewport_h: 0.0,
            canvas_propagated_node: None,
            canvas_registry: None,
            canvas_images: Vec::new(),
            filter_isolates: Vec::new(),
            svg_filter_canvas_nodes: HashSet::new(),
            font_loader_ready: false,
            filter_key_cursor: 0,
            isolate_specs: Vec::new(),
            isolate_root_suppressed: None,
            inline_heights: HashMap::new(),
            document_url: None,
            counter_styles: HashMap::new(),
            transform_depth: 0,
            suppress_mapped_oof: false,
            floats_defer_active: false,
            float_pre_ink_pos: HashMap::new(),
            float_insert_active: false,
            list_inside_marker_advance: HashMap::new(),
            pending_scroll_offsets: Vec::new(),
            scroll_offsets: HashMap::new(),
            viewport_scroll: None,
            viewport_scroll_node: None,
            pending_text_selections: Vec::new(),
            text_selections: HashMap::new(),
            sel_partial_line_enabled: std::env::var("ZW_SEL_PARTIAL_LINE").as_deref() != Ok("0"),
            compositor_channels: HashMap::new(),
            animation_scopes: Vec::new(),
        }
    }

    /// M2-S1b：注入已导出动画通道表（空表 = flag 关闭，paint 路径行为不变）。
    pub fn set_compositor_animation_channels(&mut self, channels: HashMap<u64, Vec<ExportedChannel>>) {
        self.compositor_channels = channels;
    }

    /// R5422：单实例覆盖 3D 上下文累积背面判定开关（仅测试注入；生产路径以
    /// `ZW_BACKFACE_3D_CTX` 构造期快照为准）——避免测试改进程级 env 与并行用例
    /// 互踩（guidelines #19）。
    #[doc(hidden)]
    pub fn set_backface_3d_ctx_enabled_for_test(&mut self, enabled: bool) {
        self.backface_3d_ctx_enabled = enabled;
    }

    /// T60：测试内直改 R5296/R5350 门态（`inline_ca_expand_enabled` +
    /// `inline_bg_ml_gate_enabled`，仅 `cfg(test)` 编译，生产路径不可达）。
    ///
    /// 背景：两门在 [`Self::new`] 构造期单次快照 `ZW_INLINE_CA_EXPAND` /
    /// `ZW_INLINE_BG_ML_GATE`（进程级全局）。lib 单测若在进程内 set_var/remove_var
    /// 翻转窗与并行用例的 `Painter::new()` 构造窗重叠，即错读门态——r5296 钉案
    /// 集成轮时红时不红（T44/T47/T55/T56/T58 五轮归因一致）。构造后经本 setter
    /// 直改字段绕开进程级 env，竞态根除（guidelines #19：进程级全局资源跨模块
    /// 串行化——此处直接不触全局资源）。
    #[cfg(test)]
    pub(crate) fn set_inline_gates_for_test(&mut self, ca_expand: bool, ml_gate: bool) {
        self.inline_ca_expand_enabled = ca_expand;
        self.inline_bg_ml_gate_enabled = ml_gate;
    }

    /// T61：测试内直改 R5083 门态（`border_diagonal_join_enabled`，仅 `cfg(test)`
    /// 编译，生产路径不可达）。≡ kill-switch `ZW_BORDER_DIAGONAL_JOIN=0` 传 `false`。
    ///
    /// 背景：本门原为逐次 paint 读 `ZW_BORDER_DIAGONAL_JOIN`（进程级全局），lib
    /// 单测 set_var/remove_var 翻转窗与并行用例 paint 读窗重叠即错读（r5296 同族
    /// 竞态面）。构造后经本 setter 直改字段绕开进程级 env，竞态根除（guidelines
    /// #19：不触进程级全局资源）。
    #[cfg(test)]
    pub(crate) fn set_border_diagonal_join_for_test(&mut self, enabled: bool) {
        self.border_diagonal_join_enabled = enabled;
    }

    /// T61：测试内直改 R5084 门态（`border_image_draw_process_enabled`，仅
    /// `cfg(test)` 编译，生产路径不可达）。≡ kill-switch
    /// `ZW_BORDER_IMAGE_DRAW_PROCESS=0` 传 `false`。竞态背景同
    /// [`Self::set_border_diagonal_join_for_test`]。
    #[cfg(test)]
    pub(crate) fn set_border_image_draw_process_for_test(&mut self, enabled: bool) {
        self.border_image_draw_process_enabled = enabled;
    }

    /// T61：测试内直改 R5085 门态（`transform_solid_fill_direct_enabled`，仅
    /// `cfg(test)` 编译，生产路径不可达）。≡ kill-switch
    /// `ZW_TRANSFORM_SOLID_FILL_DIRECT=0` 传 `false`。竞态背景同
    /// [`Self::set_border_diagonal_join_for_test`]。
    #[cfg(test)]
    pub(crate) fn set_transform_solid_fill_direct_for_test(&mut self, enabled: bool) {
        self.transform_solid_fill_direct_enabled = enabled;
    }

    /// M2-S1b：取走本帧收集的动画作用域（调用方在视口剔除时做区间修复）。
    pub fn take_animation_scopes(&mut self) -> Vec<PaintAnimationScope> {
        std::mem::take(&mut self.animation_scopes)
    }

    /// 设置当前文档 URL。
    /// R3268 canvas 显示链路：<canvas> 元素内容桥接为 ImagePrimitive。
    ///
    /// shim 的 getContext 已把 ctx id 写入元素属性 data-zw-canvas-ctx；painter 从
    /// CanvasRegistry 取该 ctx 的像素快照，生成 image_key=ctx_id 的图片图元，并把
    /// 像素收集到 `canvas_images`——调用方（渲染线程/reftest）在渲染前注入 ImageCache。
    pub(crate) fn paint_canvas_element(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        styles: &HashMap<NodeId, ComputedStyle>,
        doc: &Document,
    ) {
        let Some(node_id) = box_node.node_id else {
            return;
        };
        let Some(node) = doc.get(node_id) else {
            return;
        };
        let NodeKind::Element(elem) = &node.kind else {
            return;
        };
        if elem.local_name() != "canvas" {
            return;
        }
        let Some(ctx_id) = elem
            .get_attribute("data-zw-canvas-ctx")
            .and_then(|v| v.trim().parse::<u64>().ok())
        else {
            return; // 未 getContext 或未绘制内容
        };
        let Some(reg) = &self.canvas_registry else {
            return;
        };
        let Some((cw, ch, rgba)) = reg
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contexts
            .get(&ctx_id)
            .and_then(|c| c.snapshot_rgba())
        else {
            return;
        };
        let container_w = box_node.content_width;
        let container_h = box_node.content_height;
        if container_w <= 0.0 || container_h <= 0.0 {
            return;
        }
        // R57（M3）：canvas 内容显示对齐整数像素网格——布局浮点 y（IFC 行高
        // 近似累积）使内容绘制跨像素边界 → 线带边缘半色调 vs Chromium 整数
        // 布局的硬边（2d.reset.render.miter_limit 1.40% 的亚像素相位差根因，
        // ±2px 平移对齐消不了亚像素）。round 到最近整数——对齐 Chromium 整数
        // 布局语义（oracle A/B 的 ±2 平移容忍残余整数差）。
        let content_x = (abs_x + box_node.border_left + box_node.padding_left).round();
        let content_y = (abs_y + box_node.border_top + box_node.padding_top).round();
        // R4079（CSS Images 3 §5.5 object-fit / §5.6 object-position）：canvas 位图
        // 按 replaced 元素语义适配元素盒——位图固有尺寸 = context 快照 (cw, ch)，
        // 不再把位图无条件拉伸到容器（replaced-element-022：canvas 100×300 盒 +
        // 位图 200×200 + object-fit:contain 应内容 100×100 于左上，旧拉伸满盒）。
        // img 路径同款（text.rs :510）：clip 回容器，绘制矩形由 fit 结果决定。
        let (draw_x, draw_y, draw_w, draw_h) = if let Some(style) = box_node.node_id.and_then(|id| styles.get(&id)) {
            text_image::compute_object_fit_rect(
                &style.object_fit,
                &style.object_position,
                container_w,
                container_h,
                cw as f32,
                ch as f32,
                content_x,
                content_y,
            )
        } else {
            (content_x, content_y, container_w, container_h)
        };
        self.primitives
            .add_image(zero_render_foundation::primitive::ImagePrimitive {
                rect: zero_render_foundation::geometry::Rect::new(draw_x, draw_y, draw_w, draw_h),
                image_key: zero_render_foundation::image_cache::ImageKey::new(ctx_id),
                clip: Some(zero_render_foundation::geometry::Rect::new(
                    content_x,
                    content_y,
                    container_w,
                    container_h,
                )),
                source: None,
                clip_radius: None,
            });
        self.canvas_images.push((ctx_id, cw, ch, rgba));
    }

    /// R5125：本盒是否跳过自 overflow 回溯裁剪（filter 输出画布扩展节点——输出以
    /// filter region 为裁剪边界，见 [`Self::svg_filter_canvas_nodes`] 字段注释）。
    fn svg_filter_canvas_skip(&self, box_node: &LayoutBox) -> bool {
        box_node
            .node_id
            .is_some_and(|id| self.svg_filter_canvas_nodes.contains(&id))
    }

    /// R3933（CSS2 replaced elements + SVG2）：inline `<svg>` 元素内容栅格化绘制。
    ///
    /// inline `<svg>` 无外部 URL——序列化其 DOM 子树为 SVG 文本（zero-dom serializer，
    /// 根无 xmlns 时补默认命名空间供 usvg 解析），按盒尺寸矢量栅格化产 rgba，经
    /// `canvas_images` 通路注入 ImageCache（key = 序列化字节哈希，与 canvas ctx_id 同槽）。
    /// 样式/尺寸已由 CSS 处理（R3932 前缀拆分后选择器命中），此处只取盒几何。
    /// 背景色：SVG 根默认透明，元素的 CSS background 已由盒装饰路径绘制，不在此处理。
    pub(crate) fn paint_svg_element(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
    ) {
        // R3990：R3933 kill-switch 默认放开。依据——真语义域已全绿（transform-origin
        // 81 案 + bg 豁免 18 + stylesheet 级联 4 等），残红全部归档深域（filter-effects
        // 为 usvg upstream 语义差、渐变×transform 缺 chromium oracle、css-transforms-2
        // 独立属性），net≥0 门槛在当前归档态不可达；维持关闭 = 双白假绿假基线长期
        // 掩盖 inline `<svg>` 真实渲染。放开后净 corpus 14246/16815（-13 已定价归档）。
        let Some(node_id) = box_node.node_id else {
            return;
        };
        let Some(node) = doc.get(node_id) else {
            return;
        };
        let NodeKind::Element(elem) = &node.kind else {
            return;
        };
        if elem.local_name() != "svg" {
            return;
        }
        let container_w = box_node.content_width;
        let container_h = box_node.content_height;
        if container_w <= 1.0 || container_h <= 1.0 {
            return;
        }
        // R3938：收集子树内所有 CSS transform（≠None）的元素 → NodeId → SVG 语法串。
        // CSS 级联序 author stylesheet > presentation attr；usvg 忽略 style attr 的
        // transform（R3937 实证）——序列化后把 computed transform 翻译改写/插入
        // transform attr（仅覆盖**有 CSS transform 声明**的元素，无声明勿动 attr）。
        let mut css_transforms: Vec<(NodeId, String)> = Vec::new();
        // R5196：根 svg 布局尺寸作 viewport 语义源（transform-box:view-box 无 viewBox
        // attr 时 % 变换的参考框——SVG2 §transform-box 参考框 = 最近 SVG viewport）。
        collect_css_transforms(
            doc,
            node_id,
            styles,
            Some((container_w, container_h)),
            &mut css_transforms,
        );
        // 序列化子树为 SVG 源文本；usvg 要求根有 SVG 命名空间——序列化保留属性但
        // XHTML 文档的默认 xmlns 在根 html 上、svg 元素可能只有 xmlns:svg 前缀声明，
        // 检测根 open tag 无 `xmlns=` 时补默认命名空间（替换/插入一次）。
        let mut source = doc.outer_html(node_id);
        // R5200（filter-effects-1 + SVG2 文档级 id 语义）：跨 svg 引用的 `<filter>`
        // 注入序列化源（mini-doc 自洽化）。置于 xmlns 补丁前——注入内容同获命名
        // 空间声明（含携带 xlink: 的场景）；置于 taint/R5123 等源级 pass 前——
        // 注入内容同受其约束。kill-switch ZW_SVG_CROSS_FILTER_REFS=0。
        source = crate::paint::svg_cross_filter_refs::inject_cross_svg_filter_defs(&source, doc);
        if !source.contains("xmlns=")
            && let Some(idx) = source.find('>')
        {
            source.insert_str(idx, " xmlns=\"http://www.w3.org/2000/svg\"");
        }
        // R4291：HTML 解析对未声明前缀宽容（`xlink:href` 直接进属性名），序列化为
        // standalone SVG 源后 `xlink:` 前缀未声明 = 非法 XML → usvg 解析失败 → 整个
        // svg 渲染为空（svg-feimage-001/002 @19.35% 实证：含 feImage xlink:href 的
        // svg 全缺，连无 filter 的普通 rect 都不渲染）。检测到 xlink: 前缀使用而根
        // 标签未声明时补 xmlns:xlink（与 build_wrapper_svg 的 R4279 注入同款）。
        if source.contains("xlink:")
            && !source.contains("xmlns:xlink=")
            && let Some(idx) = source.find('>')
        {
            source.insert_str(idx, " xmlns:xlink=\"http://www.w3.org/1999/xlink\"");
        }
        // R3938：把 CSS transform 合成进序列化文本（逐元素按 attr 文本定位改写）。
        if !css_transforms.is_empty() {
            source = apply_css_transforms_to_source(&source, &css_transforms, doc, node_id);
        }
        // R5190（css-transforms-1 #transform-attribute-specificity）：style 属性中
        // 无效 transform 声明源级剔除——usvg 逐声明盲替换同名 presentation attribute
        // 且解析失败回退 identity，致 svg-inline-styles-005/006/010/013 属性变换
        // 整体丢失。**置于 R3938 之后**：CSS 合法声明（deg/px 单位）由 R3938 以同名
        // 替换先行改写为计算值（此处若先剔除会拆掉 R3938 的同名替换锚点——001 案
        // 翻红实证）；此处只处理 R3938 覆盖不到的残留 invalid 声明。
        // kill-switch ZW_SVG_STYLE_SANITIZE=0（default-on）。
        source = crate::paint::svg_style_sanitize::sanitize_svg_style_attrs(&source);
        // R4270（filter-effects-1 §15 Privacy Considerations）：SVG filter tainting 规则——
        // 受限原语 feDisplacementMap 的位移映射（in2）为 tainted 输入（标准输入恒 tainted；
        // feFlood/feDropShadow currentcolor 系；feImage）时按 spec 作 pass through（输出 =
        // in，位移不生效）。resvg 不实现 taint，对位移一律执行——源级静态分析把命中原语
        // 改写为恒等 feOffset。kill-switch ZW_SVG_TAINT=0。
        source = crate::paint::svg_filter_taint::apply_svg_filter_taint_rules(&source);
        // R5123（filter-effects-1 feDisplacementMap）：resvg 0.47 位移 scale 平方
        // 缺陷序列化补偿（scale="N" → scale="√N"，有效位移还原 spec 的 ×N）。
        // 置于 taint 之后——被 taint 改写为 feOffset 的原语不再含标签，天然跳过。
        source = crate::paint::svg_displacement_scale::compensate_displacement_scale(&source);
        // R4274（SVG2 shapes/paths）：零尺寸/空几何形状元素禁用渲染（含 filter 输出）
        // ——序列化源级移除，resvg 无从渲染。kill-switch ZW_SVG_SHAPE_DISABLE=0。
        source = crate::paint::svg_shape_disable::disable_empty_shapes(&source);
        // R5125（filter-effects-1 §7.1）：CSS filter 声明计算值注入序列化——样式
        // 规则形式不进 DOM attr、inline style 形式绕过下方 R5124 attr 改写
        //（color-mix 等 usvg 不可解析，invalidation-css-dropshadow-002 无阴影
        // 实证）。计算值（currentcolor/color-mix 按元素 color 解析）注入为
        // filter presentation attr 并剥离 style 形式声明；函数形式随后由 R5124
        // 改写。共用 kill-switch ZW_SVG_FILTER_FN=0。
        source = apply_css_computed_filters_to_source(&source, doc, node_id, styles);
        // R5124（filter-effects-1 §7.1/§7.2）：resvg 0.47 CSS filter 函数形式两缺陷
        //（region bbox×(-50%..200%) 硬编码 + feDropShadow sRGB 终点二次转换）——
        // 序列化改写为等价 <filter> 元素（大 region + 手工展开原语链）。置于
        // taint/shape_disable 之后——内联 url 项取到的是 taint 改写后的原语。
        // kill-switch ZW_SVG_FILTER_FN=0。
        source = crate::paint::svg_filter_functions::rewrite_css_function_filters(&source);
        // R4280（SVG2 presentation）：CSS `fill`/`stroke`/`stroke-width`/`width`/
        // `height` 声明注入序列化 style/geometry attr——css-parser 尚无完整 SVG
        // presentation 属性管道（R4280 V1），CSS 声明经 style attr 让 usvg 采纳
        //（style > presentation attr，与 CSS 优先级语义一致）；width/height 为
        // SVG2 几何属性（resvg 按 attr 取形）。
        {
            let mut presentations: Vec<(NodeId, Vec<String>)> = Vec::new();
            let mut geometry: Vec<(NodeId, String, String)> = Vec::new();
            collect_css_svg_presentation(doc, node_id, styles, &mut presentations, &mut geometry);
            source = apply_css_svg_presentation_to_source(&source, &presentations, &geometry, doc);
        }
        // ZW_DEBUG_SVG_SOURCE=1：dump 合成后序列化源（svg transform 域调试设施）。
        if std::env::var("ZW_DEBUG_SVG_SOURCE").as_deref() == Ok("1") {
            eprintln!("R3938-SOURCE: {source}");
        }
        let key_hash = crate::paint::simple_hash(&source);
        let target_w = container_w.round().max(1.0) as u32;
        let target_h = container_h.round().max(1.0) as u32;
        // R4174（CSS Overflow 3 §3.1）：svg 根 UA overflow:hidden（R4174 style-system 注入），
        // 作者轴级声明（如 `overflow-x: clip; overflow-y: visible`）覆盖后，可见轴内容
        // 溢出视口可见、裁剪轴按视口裁剪（overflow-clip-x-visible-y-svg / -y-visible-x-svg）。
        // usvg 恒按视口裁剪 → 走扩展画布 1:1 栅格化：可见轴画布 = 内容包围盒边（内容真实
        // 外溢），裁剪轴画布 = 视口尺寸（越界部分被画布裁掉）。仅「可见轴 + 内容确实越界」
        // 时走此路径，默认 hidden 语义走原 fit 缩放路径（零行为变更）。
        let style = styles.get(&node_id);
        let axis_visible =
            |v: &zero_css_parser::values::OverflowValue| matches!(v, zero_css_parser::values::OverflowValue::Visible);
        // CSS Containment §4.1：contain:paint 的 used overflow = clip（无视 computed visible，
        // 裁剪到 padding-box + overflow-clip-margin；paint-containment-svg 实证——UA hidden
        // 注入后作者 `overflow: visible` 覆盖两轴为 Visible，若无此守卫 svg 内容外溢 150×150，
        // 应 100×100/clip-margin 110）。scroll/auto 轴语义（滚动容器）svg 根不适用，保守同 clip。
        let contained = style.is_some_and(|s| s.contain.has_paint());
        let overflow_x_visible = !contained && style.is_some_and(|s| axis_visible(&s.overflow_x));
        let overflow_y_visible = !contained && style.is_some_and(|s| axis_visible(&s.overflow_y));
        // R5125（filter-effects-1 §filter region）：filter 输出画布扩展——resvg 实证
        // usvg viewport 不裁 filter 输出，裁剪发生在栅格画布（= 元素盒）→ 阴影等输出
        // 在盒外被切（drop-shadow-currentcolor-dynamic-002 1.04% = 阴影带缺失实证；
        // chromium 把 filter 输出合成在根 overflow 裁剪之外，headless 实测锚定）。
        // 源含 <filter>（R5124 改写产物或 authored）时按 filter region 并集右/下边
        // 扩展画布；负方向位移不覆盖（FIXME：需画布原点平移，与 R4174 扩展同限）。
        let filter_edge = if source.contains("<filter") {
            zero_render_foundation::image_cache::svg_filter_extents(source.as_bytes(), target_w, target_h)
        } else {
            None
        };
        let filter_w = filter_edge.map_or(0.0, |e| e.0.ceil());
        let filter_h = filter_edge.map_or(0.0, |e| e.1.ceil());
        let filter_overflow = !contained && (filter_w > container_w || filter_h > container_h);
        if filter_overflow && let Some(id) = box_node.node_id {
            // filter region 裁剪语义生效：本盒自 overflow 回溯裁剪须跳过（字段注释）。
            self.svg_filter_canvas_nodes.insert(id);
        }
        let rasterize_result = if overflow_x_visible || overflow_y_visible || filter_overflow {
            // 内容包围盒（canvas 坐标，树尺寸 = 注入视口），可见轴画布外扩到内容边。
            let content_edge = if overflow_x_visible || overflow_y_visible {
                zero_render_foundation::image_cache::svg_content_extents(source.as_bytes(), target_w, target_h)
                    .unwrap_or((container_w, container_h))
            } else {
                (container_w, container_h)
            };
            let x_extent = if overflow_x_visible {
                (content_edge.0.ceil().max(container_w) as u32).max(target_w)
            } else {
                target_w
            }
            .max(filter_w as u32);
            let y_extent = if overflow_y_visible {
                (content_edge.1.ceil().max(container_h) as u32).max(target_h)
            } else {
                target_h
            }
            .max(filter_h as u32);
            zero_render_foundation::image_cache::rasterize_svg_with_overflow(
                source.as_bytes(),
                target_w,
                target_h,
                x_extent,
                y_extent,
            )
        } else {
            zero_render_foundation::image_cache::rasterize_svg_at(source.as_bytes(), target_w, target_h)
        };
        let Ok(data) = rasterize_result else {
            return; // 解析失败（畸形 SVG）→ 无图元，与 img 404 行为一致
        };
        let content_x = abs_x + box_node.border_left + box_node.padding_left;
        let content_y = abs_y + box_node.border_top + box_node.padding_top;
        let (draw_w, draw_h) = if overflow_x_visible || overflow_y_visible || filter_overflow {
            // 扩展画布路径：绘制矩形 = 画布尺寸（可见轴外溢 / 裁剪轴 = 视口 / filter 输出）。
            (data.width as f32, data.height as f32)
        } else {
            (container_w, container_h)
        };
        self.primitives
            .add_image(zero_render_foundation::primitive::ImagePrimitive {
                rect: zero_render_foundation::geometry::Rect::new(content_x, content_y, draw_w, draw_h),
                image_key: zero_render_foundation::image_cache::ImageKey::new(key_hash),
                clip: None,
                source: None,
                clip_radius: None,
            });
        self.canvas_images
            .push((key_hash, data.width, data.height, data.pixels));
    }

    /// R3268 canvas 显示链路：设置 CanvasRegistry（JS getContext 侧与 painter 共享）。
    pub fn set_canvas_registry(
        &mut self,
        registry: Option<std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>>>,
    ) {
        self.canvas_registry = registry;
    }

    /// 设置文档 URL（用于解析相对 URL 的资源键）。
    pub fn set_document_url(&mut self, url: Option<&str>) {
        self.document_url = url.map(str::to_string);
    }

    /// 设置本帧文本表单控件的 retained 当前值。
    pub fn set_form_control_values(&mut self, values: HashMap<NodeId, String>) {
        self.form_control_values = values;
    }

    /// 设置本帧文本控件的临时 IME preedit。
    pub fn set_form_control_compositions(&mut self, values: HashMap<NodeId, (String, usize, usize)>) {
        self.form_control_compositions = values;
    }

    /// 设置本帧的页面焦点所有者。
    /// R4353：脚本化滚动偏移（selector 未解析态——paint 期经 doc 解析为 NodeId）。
    pub fn set_scroll_offsets(&mut self, offsets: Vec<(String, f32, f32)>) {
        self.pending_scroll_offsets = offsets;
    }

    /// R5052：脚本化文本选区（selector 未解析态——paint 期经 doc 解析为 NodeId，
    /// ≡ set_scroll_offsets 模式）。仅 reftest harness 注入；产品路径不回流（生产选区
    /// 高亮属后续切片）。
    pub fn set_text_selections(&mut self, selections: Vec<(String, usize, usize)>) {
        self.pending_text_selections = selections;
    }

    /// R4241 谱系：宿主焦点 NodeId 注入（:focus/:focus-within 样式判定消费）。
    pub fn set_focused_node(&mut self, node: Option<NodeId>) {
        self.focused_node = node;
    }

    /// 设置当前焦点是否来自键盘导航（UA 默认键盘焦点环绘制条件；pipeline 透传）。
    pub fn set_focused_from_keyboard(&mut self, from_keyboard: bool) {
        self.focused_from_keyboard = from_keyboard;
    }

    /// R5384：Selection 插入点目标注入——(文本容器, 归因替身, 字符偏移)。kill-switch
    /// `ZW_CE_CARET_SEL=0`（构造期旗标）关闭时忽略（保持 R5383 默认位行为）。
    pub fn set_ce_caret_target(&mut self, container: NodeId, container_alt: Option<NodeId>, offset: usize) {
        if self.ce_caret_sel_enabled {
            self.ce_caret_sel_target = Some((container, container_alt, offset));
        }
    }

    /// R2392：从 stylesheets 收集 `@counter-style` 定义注册到 painter。
    /// R3881：接受条件展开后的规则序列（调用方经 `flatten_conditional_rules` 求值
    /// @media/@supports 后传入），使条件块内的 @counter-style 生效。
    pub fn register_counter_styles(&mut self, rules: &[zero_css_parser::ast::Rule]) {
        self.counter_styles = text::text_list::build_counter_style_registry(rules);
    }

    /// 设置 CSS font-family 查找表。
    ///
    /// 由调用方从 `FontLoader::build_font_resolver()` 构建并传入。
    /// 同时使旧字体表的主 face 与 fallback 列表解析缓存失效。
    pub fn set_font_resolver(&mut self, resolver: HashMap<String, u32>) {
        // 缓存依赖字体表；复用 Painter 时不能沿用旧 ID 或缺失字体的回退结果。
        self.font_id_cache.get_mut().clear();
        self.font_ids_cache.get_mut().clear();
        const GENERIC_FAMILIES: [&str; 6] = ["sans-serif", "serif", "monospace", "cursive", "fantasy", "system-ui"];
        self.generic_font_ids = resolver
            .iter()
            .filter(|(name, _)| {
                let family = name.split(':').next().unwrap_or(name);
                GENERIC_FAMILIES
                    .iter()
                    .any(|generic| family.eq_ignore_ascii_case(generic))
            })
            .map(|(_, &id)| id)
            .collect();
        self.font_resolver_lower = resolver
            .iter()
            .map(|(key, &id)| (key.to_ascii_lowercase(), id))
            .collect();
        self.font_resolver = resolver;
    }

    /// 绘制整个布局树。
    ///
    /// 遍历 LayoutBox 树，为每个有样式的节点生成背景和边框填充图元。
    /// 传入 `doc` 以启用行内格式化上下文的文本换行布局。
    pub fn paint(&mut self, layout: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, doc: Option<&Document>) {
        // R4353：滚动偏移 selector → NodeId 解析（paint 期一次；doc 缺失则保持空 map）。
        // R5428：'html' 记录 = 视口滚动——抽出 viewport_scroll 供 root-scroller 应用
        //（子盒递归 R4353 块），不入 per-element map（根盒重复消费会双计）。shim 侧
        // documentElement.scrollTop 经 M2-S7 委托 window.scrollTo、与 scrollX/scrollY
        // 同镜像 `_winScroll` 槽，dump 以 'html' 回流（cssom-view-1 §11.2：根元素可滚
        // 溢出传播至 viewport，滚动根元素 = 滚动视口）。body 记录维持跳过（shim 未
        // 镜像 body.scrollTop；无驱动案不扩面）。kill-switch `ZW_ROOT_VIEWPORT_SCROLL=0`
        // 回退（html/body 记录整体弃置，旧行为）。
        self.viewport_scroll = None;
        self.viewport_scroll_node = None;
        if root_viewport_scroll_enabled()
            && let Some(doc) = doc
        {
            for (sel, x, y) in &self.pending_scroll_offsets {
                if sel.eq_ignore_ascii_case("html")
                    && self.viewport_scroll.is_none()
                    && let Some(id) = doc.query_selector(doc.root(), zero_dom::trim_ascii_ws(sel))
                {
                    self.viewport_scroll = Some((*x, *y));
                    self.viewport_scroll_node = Some(id);
                }
            }
        }
        self.scroll_offsets = self
            .pending_scroll_offsets
            .iter()
            .filter(|(sel, _, _)| {
                // 根元素滚动（documentElement/body.scrollTop）= 视口滚动（R5428 上方
                // 已抽出应用）；body 记录维持跳过。
                let lower = sel.to_ascii_lowercase();
                lower != "html" && lower != "body"
            })
            .filter_map(|(sel, x, y)| {
                doc.and_then(|d| d.query_selector(d.root(), zero_dom::trim_ascii_ws(sel)))
                    .map(|id| (id, (*x, *y)))
            })
            .collect();
        // R5052：文本选区 selector → NodeId 解析（≡ 滚动偏移；折叠选区上游已过滤）。
        self.text_selections = self
            .pending_text_selections
            .iter()
            .filter_map(|(sel, s, e)| {
                doc.and_then(|d| d.query_selector(d.root(), zero_dom::trim_ascii_ws(sel)))
                    .map(|id| (id, (*s, *e)))
            })
            .collect();
        let (layout_width, layout_height) = layout_canvas_extent(layout, 0.0, 0.0);
        let canvas_width = self.viewport_w.max(layout_width);
        let canvas_height = self.viewport_h.max(layout_height);
        // CSS §14.2 画布背景传播：根元素 html 的背景（color 或 image）覆盖整个画布；
        // 若 html 背景透明（color 透明 + image none）且 body 有背景，则 body 背景传播
        // 到画布。传播包含 color + image（R491 仅 color；R507 扩展 image 平铺整个画布）。
        // 传播元素的背景由画布统一绘制，paint_background_image 跳过该元素自身图像绘制
        //（避免 padding-box 起始图像与画布 (0,0) 起始图像相位错位 double-paint）。
        // https://drafts.csswg.org/css-backgrounds-3/#special-backgrounds
        if self.viewport_w > 0.0
            && self.viewport_h > 0.0
            && let Some(doc) = doc
        {
            use zero_style_system::property::types::{ColorValue, ContentComputedValue};
            // 单次 DFS 收集 html+body（旧实现 2 次全树遍历，取首个）
            let (html_ids, body_ids): (Vec<_>, Vec<_>) = doc
                .get_elements_by_tag_names(&["html", "body"])
                .into_iter()
                .partition(|id| {
                    doc.get(*id)
                        .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("html")))
                });
            let html_id = html_ids.first().copied();
            let body_id = body_ids.first().copied();
            let html_style = html_id.and_then(|id| styles.get(&id));
            let body_style = body_id.and_then(|id| styles.get(&id));
            // CSS §9.2.4/§14.2：根元素 display:none 不生成盒、整个文档树不参与渲染，
            // 故根元素（及作为其后代的 body）背景均不传播到画布（canvas 保持默认白）。
            // 实测 chromium：html{display:none} 渲染为纯白 canvas（root-box-003）。
            let html_is_display_none = html_style.is_some_and(|hs| hs.display == DisplayValue::None);
            // html 有任意背景（color 非透明 或 至少一个非 None 图层）→ html 传播；否则 body。
            // 注意：`background-image: none` 解析为 `vec![None]`（非空但无实际图层），
            // 不应算作「有图片」——否则 html{background:transparent} 会因 [None] 图层误判
            // 为有背景，使 body 的背景无法传播到画布（background-root-005 等，R879）。
            let html_has_bg = !html_is_display_none
                && html_style.is_some_and(|hs| {
                    hs.background_color != ColorValue::Transparent || has_paintable_bg_image(&hs.background_image)
                });
            // CSS Containment 1：任意 contain（layout/paint/size/style/strict/content）在 html（根）
            // 或 body 上抑制其背景到画布的特殊传播（CSS2 §14.2）。html 被 contain → 整个根传播机制
            // 禁用（含 body fallback，driving: contain-html-bg-001）；body 被 contain → 仅 body fallback
            // 禁用（driving: contain-body-bg-001..004：layout/paint/size/style 全抑制）。
            let contain_blocks =
                |s: Option<&ComputedStyle>| s.is_some_and(|st| !matches!(st.contain, ContainComputedValue::None));
            // CSS §9.2.4/§14.2：display:none（不生成盒）或 display:contents（无 principal box）
            // 的元素不产生主盒，其背景不传播到画布。R2469：body fallback 须排除这两种情况
            //（driving: background-color-body-propagation-004 `body{display:none}` /
            // -007 `body{display:contents}` → ref=blank，旧实现仍画 body 红 bg 致 100% diff）。
            let no_principal_box = |s: Option<&ComputedStyle>| {
                s.is_some_and(|st| matches!(st.display, DisplayValue::None | DisplayValue::Contents))
            };
            // R4208（css-content-3 #content-property + css-backgrounds-3 #body-background）：
            // 根元素被 content 替换（`content: url()/<gradient>`）→ 根常规内容（body 子树）
            // 不生成盒 → **body fallback** 背景无法传播到画布；html 自身背景不受影响
            //（css-backgrounds-3 #root-background：replaced root 的背景仍是根背景，照常上画布
            //——driving: element-replacement-root-canvas-bg chromium 全绿断言）。
            let html_content_replaced = html_style.is_some_and(|hs| {
                matches!(
                    hs.content.inner(),
                    ContentComputedValue::Url(_) | ContentComputedValue::Gradient(_)
                )
            });
            let (prop_node, prop_style) = if html_is_display_none {
                // html display:none → body 作为其后代亦不渲染，不传播。
                (None, None)
            } else if contain_blocks(html_style) {
                // 根（html）被 contain → 整个传播机制禁用（html 自身 + body fallback）。
                (None, None)
            } else if html_has_bg {
                (html_id, html_style)
            } else if !html_content_replaced && !contain_blocks(body_style) && !no_principal_box(body_style) {
                // html 无背景 → body fallback 传播；body 被 contain 抑制，body 无 principal box
                //（display:none/contents），或根被 content 替换（body 不渲染）则不传播。
                // driving: element-replacement-root-canvas-bg-from-body（chromium ref = 白底 +
                // 替换图，body bg 不上画布）。
                (body_id, body_style)
            } else {
                (None, None)
            };
            self.canvas_propagated_node = prop_node;
            // R3818：anchor = 根元素（html）**padding-box** 原点（CSS2 §14.2：canvas 背景
            // 的 background positioning area 是根元素 padding box——无论背景实际来自 html
            // 传播还是 body fallback，positioning area 都取根元素）。chromium CDP 实测
            // （007：test 页 html padding-box (19,19)+pos(0,0) 与 ref 页 html padding-box
            // (0,0)+pos(2,2) 两页 tile 网格相位一致 (2,2)）：
            // 007 test(2,2)==ref(2,2)、008 test(19,19)→(2,2)==ref(19,2)→(2,2)、
            // 002 html 无 border → padding-box==border-box，R1428 语义不变。
            // R1428：anchor 随根 margin 偏移定位（修 background-root-002 绿条 y=96 非 y=0）。
            let mut anchor_x = layout.x + layout.border_left;
            let anchor_y = layout.y + layout.border_top;
            if let Some(ps) = prop_style
                && (ps.background_color != ColorValue::Transparent || has_paintable_bg_image(&ps.background_image))
            {
                // R4083：画布背景图像 positioning area = 根元素 **padding-box**（含尺寸——
                // CSS Backgrounds §3.6 / css-backgrounds-3 special backgrounds：background-size /
                // background-position 相对根 padding box 解析，而非画布）。chromium oracle 实测
                // （background-margin-root：html 300px 高 + margin 50px → 渐变 tile 700×300，
                // 锚定 (50,50)，repeat 平铺整个画布，diff 0.00%；旧实现 origin=画布 800×600 →
                // 单幅拉伸错相位）。
                // scrollbar-gutter:stable 在根元素内侧预留滚动条槽（css-overflow-4 §5.2），padding
                // box 相应收缩：stable 右侧缩 gutter_w，stable both-edges 两侧各缩
                //（scrollbar-gutter-with-background-gradient oracle：渐变跨 x=[15,785] = 770px；
                // 原点偏移由下方 anchor 参数承载——positioned = origin + offset + anchor）。
                // painting area = 画布（传播语义，背景铺满画布）；gutter 激活时减去 gutter 条带
                //（条带是滚动容器 UI 领土，根传播背景不绘制——oracle 实测条带为白）。
                let mut origin_w = layout.width - layout.border_left - layout.border_right;
                let origin_h = layout.height - layout.border_top - layout.border_bottom;
                // gutter 激活时 painting area = 画布减去 gutter 条带（条带是滚动容器 UI 领土，
                // 根传播背景不绘制——oracle 实测条带为白）。背景色 fill 同样按此裁剪。
                let mut paint_x = 0.0;
                let mut paint_w = canvas_width;
                if let Some(hs) = html_style {
                    let gutter_w = match hs.scrollbar_width {
                        ScrollbarWidthComputedValue::None => 0.0,
                        ScrollbarWidthComputedValue::Auto => 15.0,
                        ScrollbarWidthComputedValue::Thin => 6.0,
                    };
                    if gutter_w > 0.0 {
                        match hs.scrollbar_gutter {
                            ScrollbarGutterComputedValue::Stable => {
                                anchor_x += gutter_w;
                                origin_w -= gutter_w;
                                paint_x = 0.0;
                                paint_w -= gutter_w;
                            }
                            ScrollbarGutterComputedValue::StableBothEdges => {
                                anchor_x += gutter_w;
                                origin_w -= gutter_w * 2.0;
                                paint_x = gutter_w;
                                paint_w -= gutter_w * 2.0;
                            }
                            ScrollbarGutterComputedValue::Auto => {}
                        }
                    }
                }
                if ps.background_color != ColorValue::Transparent {
                    // R4526（css-backgrounds-4 §background-clip:border-area 传播绘制）：
                    // body 传播的 clip:border-area 背景绘制在 **body 的 border 环带**
                    //（chromium oracle：004-ref 20px 绿环绘于 body border 位置，环外白；
                    // 无 border 时 border-area ≡ 全盒 → 全画布照绘，即 propagated-to-root
                    // 谱系）。环几何取 body 盒 border-box + 已解析 border 宽。
                    let body_border_sum = prop_node
                        .and_then(|pid| layout.children.iter().find(|c| c.node_id == Some(pid)))
                        .map(|b| b.border_left + b.border_right + b.border_top + b.border_bottom)
                        .unwrap_or(0.0);
                    if ps
                        .background_clip
                        .iter()
                        .any(|c| matches!(c, BackgroundClipComputedValue::BorderArea))
                        && body_border_sum > 0.5
                        && let Some(prop_box) =
                            prop_node.and_then(|pid| layout.children.iter().find(|c| c.node_id == Some(pid)))
                    {
                        let (bx, by) = (prop_box.x, prop_box.y);
                        let (bw, bh) = (prop_box.width, prop_box.height);
                        let (bt, br_, bb, bl) = (
                            prop_box.border_top,
                            prop_box.border_right,
                            prop_box.border_bottom,
                            prop_box.border_left,
                        );
                        let color = resolve_color_current(&ps.background_color, &ps.color);
                        if bt > 0.0 {
                            self.primitives.add_fill(Rect::new(bx, by, bw, bt), color);
                        }
                        if bb > 0.0 {
                            self.primitives.add_fill(Rect::new(bx, by + bh - bb, bw, bb), color);
                        }
                        if bl > 0.0 && bh - bt - bb > 0.0 {
                            self.primitives
                                .add_fill(Rect::new(bx, by + bt, bl, bh - bt - bb), color);
                        }
                        if br_ > 0.0 && bh - bt - bb > 0.0 {
                            self.primitives
                                .add_fill(Rect::new(bx + bw - br_, by + bt, br_, bh - bt - bb), color);
                        }
                    } else {
                        self.primitives.add_fill(
                            Rect::new(paint_x, 0.0, paint_w.max(0.0), canvas_height),
                            resolve_color_current(&ps.background_color, &ps.color),
                        );
                    }
                }
                // R4351（slice 3）：逐层 attachment——fixed 层定位区 = 视口（origin_*，
                // anchor 归零 → 视口锚定相位 0 不随根 margin 漂移）；scroll/local 层定位区
                // = 根 padding 盒（element_origin，相位 = 根相对——与旧 origin(0,0,根盒)
                // +anchor 数学等价：positioned = 50+0+0 ≡ 0+0+50，extent 同为根盒）。
                // R4350 实验的 5 案回归系当时 shadow 语义反转（scroll 层误取 origin_*=
                // 视口 800×600）所致，非本模型缺陷——shadow 修正后重推。
                self.paint_bg_image_in_origin(
                    0.0,
                    0.0,
                    self.viewport_w,
                    self.viewport_h,
                    paint_x,
                    0.0,
                    paint_w.max(0.0),
                    canvas_height,
                    ps,
                    0.0,
                    0.0,
                    None,
                    true,
                    Some((anchor_x, anchor_y, origin_w.max(0.0), origin_h.max(0.0))),
                    None,
                    None,
                    None,
                    None,
                );
            }
        }
        // R639：预扫描布局树填充 NodeId→height 索引，供 render_fragment 宏查 owner inline
        // 自身 height（box_node 是 IFC owner 非 inline 本身）。
        self.inline_heights.clear();
        self.inline_owner_max_lh.clear();
        Self::collect_box_heights(layout, &mut self.inline_heights, &mut self.inline_owner_max_lh);
        // R4276（filter url() 非常量链）：主遍前收集 isolate 并抑制元素自身绘制；
        // 主遍后旁路重绘子树图元，pipeline 离屏栅格化 + resvg 链应用。
        // 旁路条件：kill-switch 关、或渲染侧 FontLoader 不可用 → 整体旁路（行为回
        // R4273 态：常量链填充路径仍生效，非常量链 = 无 filter 现状）。
        if crate::paint::svg_filter_chain::url_chain_enabled()
            && self.font_loader_ready
            && let Some(doc) = doc
        {
            // R4278：收集期**不再预抑制**——region 门禁（⑤⑦）需主遍真实 abs，
            // 在 paint_node_inner 定稿位点裁定：过门禁 → 当场抑制+占位；不过 →
            // 继续常规绘制（legacy）。预抑制会让被拒元素永久不可见（本轮
            // filter-region-transformed-child-001 回归实证）。
            self.collect_filter_isolates(layout, styles, doc, 0.0, 0.0, false, true);
            if std::env::var("ZW_URL_CHAIN_DEBUG").as_deref() == Ok("1") {
                eprintln!(
                    "[url-chain] collect done: specs={} skip_contains_first={}",
                    self.isolate_specs.len(),
                    self.isolate_specs
                        .first()
                        .is_some_and(|s| self.paint_skip_nodes.contains(&s.node_id))
                );
            }
        }
        // CSS Position 3 §3.3 (https://www.w3.org/TR/css-position-3/#sticky-pos):
        // 仅当布局树含 position:sticky 节点时克隆并计算粘性偏移；无 sticky 节点零开销直通。
        if sticky::has_sticky_box(layout) {
            let mut sticky_layout = layout.clone();
            sticky::apply_sticky_offsets(
                &mut sticky_layout,
                styles,
                &self.scroll_offsets,
                self.viewport_scroll,
                self.viewport_scroll_node,
                self.viewport_w,
                self.viewport_h,
            );
            self.paint_node(&sticky_layout, styles, 0.0, 0.0, doc, true);
        } else {
            self.paint_node(layout, styles, 0.0, 0.0, doc, true);
        }
        // CSS Compositing-1 §3.1 (https://drafts.fxtf.org/compositing-1/#rootgroup):
        // 文档内存在 mix-blend-mode 时，根元素组（含传播到画布的 html/body 背景）以透明
        // backdrop 隔离合成，结束后再 src-over 回默认白色画布（mix-blend-mode-root-element-group）。
        if !self.primitives.blend_modes.is_empty() {
            let root_rect = Rect::new(0.0, 0.0, self.viewport_w, self.viewport_h);
            self.primitives.wrap_blend_mode(
                zero_render_foundation::primitive::BlendModePrimitive {
                    rect: root_rect,
                    mode: zero_render_foundation::primitive::BlendMode::Normal,
                },
                0,
            );
            for scope in &mut self.animation_scopes {
                scope.draw_begin += 1;
                scope.draw_end += 1;
            }
        }
        // 只旁路绘制已定稿（region 就绪）的 isolate——门禁⑤⑦拦截的丢弃 = legacy。
        let specs: Vec<IsolateSpec> = std::mem::take(&mut self.isolate_specs);
        for spec in &specs {
            if spec.region.is_some() {
                self.paint_isolate_subtree(spec, layout, styles, doc);
            }
        }
        // 键盘焦点环（UA 默认）冲刷：render_fragment 把行内聚焦元素的片段行盒
        // 累积为带状矩形，此处按同行相邻合并后统一绘制——逐词片段各画一圈会碎成
        // 竖线分隔的点线观感（Chrome 按行盒整体描边）。
        let mut bands = std::mem::take(&mut self.focus_ring_bands);
        bands.sort_by(|a, b| {
            a.1.partial_cmp(&b.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
        });
        let mut merged: Vec<(f32, f32, f32, f32)> = Vec::new();
        for (x, y, w, h) in bands {
            match merged.last_mut() {
                // 同一行（y/h 一致）且水平间隙不超过环宽 → 合并为一条带。
                Some(last)
                    if (last.1 - y).abs() < 0.5
                        && (last.3 - h).abs() < 0.5
                        && x - (last.0 + last.2) <= Self::FOCUS_RING_WIDTH * 2.0 =>
                {
                    last.2 = last.2.max(x + w - last.0);
                }
                _ => merged.push((x, y, w, h)),
            }
        }
        for (x, y, w, h) in merged {
            self.paint_inline_focus_ring(x, y, w, h);
        }
    }

    /// R4276：filter isolate 结果图 key（FILTER_KEY_BASE 命名空间内递增）。
    fn next_filter_key(&mut self) -> u64 {
        self.filter_key_cursor += 1;
        crate::paint::svg_filter_chain::FILTER_KEY_BASE + self.filter_key_cursor
    }

    /// R4276：布局树走查收集 filter isolate（url 非常量链 + R4283 slice 3 起
    /// function/混合列表）。
    ///
    /// 偏移算术镜像 paint_node 主流（child_offset = abs + padding + border）——
    /// multicol/abspos 等异构偏移链首版不覆盖。门禁（A/B 实证收敛）：
    /// ①（R4283 slice 3 放行）url 引用或 function 项任一即候选（声明序步骤交
    ///   错应用）；
    /// ②空 `<filter>`（无原语子元素）= 恒等链 → 跳过该步骤（filter-chained-url-url
    ///   回归实证：resvg 空链输出透明）；
    /// ③常量链 → R4273 填充快速路径；与 function 并存时整体旁路（声明序不可保
    ///   真，保守）；
    /// ④子树含 CSS transform / will-change 后代 → 旁路（region 逃逸语义首版
    ///   不做，filter-region-transformed-composited-child-001 回归实证）；
    /// ⑤region 像素对齐（floor/ceil 外扩）——小盒 obb region 分数原点致占位
    ///   image 亚像素重采样（filter-scale-001 回归实证；Chromium 同样对 filter
    ///   bounds 做设备像素对齐）；
    /// ⑥transformed 祖先 → 旁路（filter-scale-001）；
    /// ⑦region 须覆盖元素盒（filter-region-transformed-child-001）；
    /// ⑧（R4284）布局根（html）旁路——根 filter 与 canvas 背景传播/fixed 语义
    ///   交互（hidpi-invert-filter-background 回归实证）；
    /// ⑨（R4284）含 DropShadow 的列表旁路——ShadowPrimitive 近似在 isolate 直
    ///   alpha 语境退化（filters-drop-shadow-002 / tainting-css-dropshadow-
    ///   currentcolor 回归实证）；
    /// ⑩（R4284）元素自身含 backdrop-filter → 旁路（backdrop-filter-plus-filter
    ///   回归实证：isolate 抑制后 backdrop 图元丢失）。
    /// function 列表的 region = 元素盒+blur/offset 外扩 与 **子树布局边界**（
    /// filtered-block/inline-is-container 实证：region 须随源内容界扩展）取并。
    fn collect_filter_isolates(
        &mut self,
        box_node: &LayoutBox,
        styles: &HashMap<NodeId, ComputedStyle>,
        doc: &Document,
        abs_x: f32,
        abs_y: f32,
        ancestor_has_transform: bool,
        is_layout_root: bool,
    ) {
        let Some(node_id) = box_node.node_id else {
            // 无 DOM 身份盒：仅递归子树（偏移同主流）。
            let child_offset_x = abs_x + box_node.padding_left + box_node.border_left;
            let child_offset_y = abs_y + box_node.padding_top + box_node.border_top;
            for child in &box_node.children {
                self.collect_filter_isolates(
                    child,
                    styles,
                    doc,
                    child_offset_x,
                    child_offset_y,
                    ancestor_has_transform,
                    false,
                );
            }
            return;
        };
        if std::env::var("ZW_URL_CHAIN_DEBUG").as_deref() == Ok("1") {
            eprintln!("[url-chain] visit node={node_id:?}");
        }
        if self.paint_skip_nodes.contains(&node_id) {
            return; // 已抑制（嵌套 isolate 由外层承载）
        }
        let Some(style) = styles.get(&node_id) else {
            return;
        };
        let url_refs: Vec<String> = style
            .filter
            .iter()
            .filter_map(|f| match f {
                FilterComputedValue::Url(r) => Some(r.trim().trim_start_matches('#').to_string()),
                _ => None,
            })
            .collect();
        // R4277 修复：门禁只裁定**本节点**是否 isolate，不得短路子树递归（首版
        // gate1/4 提前 return 使无 filter 祖先的后代永不走查——empty-element-with-
        // filter 的 .turbulent div 因 html/body 先落 gate1 而永不可达）。
        // 门禁①（R4283 slice 3 放行）：url 引用**或** function 项任一即候选——纯
        // function / 混合列表也走 isolate（CPU 直 alpha 应用，opacity() 真透明）。
        let has_functions = style.filter.iter().any(|f| !matches!(f, FilterComputedValue::Url(_)));
        // 门禁⑧（R4284）：布局根（html）旁路——根 filter 与 canvas 背景传播 /
        // background-attachment:fixed 语义交互（hidpi-invert-filter-background
        // 0→100% 回归实证），isolate 机制不覆盖根元素。
        // 门禁⑨（R4284）：含 DropShadow 的列表旁路——ShadowPrimitive border-box
        // 轮廓近似在 isolate 直 alpha 语境退化（filters-drop-shadow-002 0.89→2.34、
        // tainting-css-dropshadow-currentcolor 0→2.08 回归实证；R4282 试退同教训）。
        // 真 alpha 轮廓 drop-shadow 留后续切片。
        let has_drop_shadow = style
            .filter
            .iter()
            .any(|f| matches!(f, FilterComputedValue::DropShadow(..)));
        // 门禁⑩（R4284）：元素自身含 backdrop-filter → 旁路——isolate 抑制元素后
        // backdrop-filter 图元随之丢失（skip 位点早于 backdrop 发射；
        // backdrop-filter-plus-filter 回归实证）。
        let has_backdrop_filter = !style.backdrop_filter.is_empty();
        // 门禁⑥：transformed 祖先 → 旁路（离屏 SourceGraphic 不含祖先变换坐标系，
        // 占位 image 虽随祖先 TransformPrimitive 缩放但源像素坐标系错位——
        // filter-scale-001 回归实证）。元素自身 transform 不触发（主遍合成 ✓）。
        let self_transform = !matches!(style.transform, zero_css_parser::values::TransformValue::None);
        let eligible = (!url_refs.is_empty() || has_functions)
            && !ancestor_has_transform
            && !is_layout_root
            && !has_drop_shadow
            && !has_backdrop_filter;
        if !eligible && (!url_refs.is_empty() || has_functions) {
            if is_layout_root {
                url_chain_debug(node_id, "gate8-layout-root");
            }
            if has_drop_shadow {
                url_chain_debug(node_id, "gate9-drop-shadow");
            }
            if has_backdrop_filter {
                url_chain_debug(node_id, "gate10-backdrop-filter");
            }
        }
        if eligible {
            // 门禁④：子树含 transform / will-change 后代 → 旁路（region 逃逸）。
            if crate::paint::svg_filter_chain::subtree_has_transform(doc, styles, node_id) {
                url_chain_debug(node_id, "gate4-subtree-transform");
            } else {
                // 构建**声明序**步骤（filter-effects-1 §7.1 <filter-value-list> 顺序
                // 合成语义——url 与 function 交错时序必须保真）。
                let mut steps = Vec::new();
                let mut blocked = false;
                for value in &style.filter {
                    match value {
                        FilterComputedValue::Url(r) => {
                            let id = r.trim().trim_start_matches('#');
                            let Some(filter_node_id) = doc.get_element_by_id(id) else {
                                // 引用不可解析 = 该项无 filter（filter-invalid 语义）
                                // → 丢步骤继续（isolate 内等价直通）。
                                continue;
                            };
                            // 门禁②：空 filter = 恒等链 → 该步骤跳过（等价无操作）。
                            if crate::paint::svg_filter_chain::chain_is_empty(doc, filter_node_id) {
                                continue;
                            }
                            // 门禁③：常量链走 R4273 主遍填充路径——与 function 同列时
                            // 声明序不可保真 → 整体旁路保 legacy（保守）。
                            if effects::constant_filter_chain_color(doc, filter_node_id).is_some() {
                                if has_functions {
                                    url_chain_debug(node_id, "gate3-constant-with-functions");
                                    blocked = true;
                                    break;
                                }
                                continue;
                            }
                            steps.push(crate::paint::svg_filter_chain::FilterStep::Url(filter_node_id));
                        }
                        FilterComputedValue::None => {}
                        other => {
                            if let Some(kind) = effects::filter_computed_to_kind(other) {
                                steps.push(crate::paint::svg_filter_chain::FilterStep::Function(kind));
                            }
                        }
                    }
                }
                if blocked {
                    // 整体旁路：主遍 legacy 路径处理（不推 spec）。
                } else if steps.is_empty() {
                    url_chain_debug(node_id, "gate2/3-all-refs-skipped");
                } else {
                    // 收集期只记（node_id, steps）；region/占位在主遍真实 abs 处定稿
                    //（paint_node_inner skip 位点——walk 偏移算术对 inline-block/IFC
                    // 片段盒不可达真实位置，R4277 lighting-no-light 双占位 (0,0) 实证）。
                    let key = self.next_filter_key();
                    if std::env::var("ZW_URL_CHAIN_DEBUG").as_deref() == Ok("1") {
                        eprintln!("[url-chain] pushed node={node_id:?} key={key}");
                    }
                    self.isolate_specs.push(IsolateSpec {
                        node_id,
                        steps,
                        abs: None,
                        region: None,
                        key,
                    });
                }
            }
        }
        // 子树递归不受本节点门禁结果影响（R4277 修复）；变换状态沿链传播（门禁⑥）。
        let child_offset_x = abs_x + box_node.padding_left + box_node.border_left;
        let child_offset_y = abs_y + box_node.padding_top + box_node.border_top;
        for child in &box_node.children {
            self.collect_filter_isolates(
                child,
                styles,
                doc,
                child_offset_x,
                child_offset_y,
                ancestor_has_transform || self_transform,
                false,
            );
        }
    }
    /// R4277：isolate 定稿——在主遍真实 abs（paint_node_inner skip 位点调用）处
    /// 裁定门禁⑤（region 像素对齐 + 尺寸上限）与⑦（region 覆盖元素盒），发射占位
    /// ImagePrimitive；未过门禁的 spec 保持 region=None（paint 后被丢弃 = legacy）。
    fn finalize_isolate_spec(
        &mut self,
        box_node: &LayoutBox,
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        abs_x: f32,
        abs_y: f32,
        spec_index: usize,
    ) {
        let Some(spec) = self.isolate_specs.get_mut(spec_index) else {
            return;
        };
        if spec.abs.is_some() {
            return; // 已定稿
        }
        spec.abs = Some((abs_x, abs_y));
        let steps = spec.steps.clone();
        let node_id = spec.node_id;
        // 门禁⑤：region 像素对齐（外扩）。门禁⑦：region 须完整覆盖元素盒——部分
        // region 会裁掉盒外溢内容（spec：region 外不渲染），旁路保 legacy
        //（filter-region-transformed-child-001 x=25% w=50% 回归实证）。
        const REGION_EPSILON: f32 = 1.0;
        let mut region = None;
        for step in &steps {
            let crate::paint::svg_filter_chain::FilterStep::Url(fid) = step else {
                continue;
            };
            if let Some(r) = effects::svg_filter_region(doc, *fid, box_node, abs_x, abs_y, styles) {
                let covers_box = r.origin.x <= abs_x + REGION_EPSILON
                    && r.origin.y <= abs_y + REGION_EPSILON
                    && r.origin.x + r.size.width >= abs_x + box_node.width - REGION_EPSILON
                    && r.origin.y + r.size.height >= abs_y + box_node.height - REGION_EPSILON;
                if !covers_box {
                    url_chain_debug(node_id, "gate7-partial-region");
                    return;
                }
                let x = r.origin.x.floor();
                let y = r.origin.y.floor();
                let w = (r.origin.x + r.size.width).ceil() - x;
                let h = (r.origin.y + r.size.height).ceil() - y;
                region = Some(zero_render_foundation::geometry::Rect::new(x, y, w, h));
                break;
            }
        }
        // R4283 slice 3：function 项的 region 外扩——blur / drop-shadow 的输出溢出
        // 元素盒（css-filters §6：filter region 需容纳 blur 半径与阴影偏移；symmetric
        // margin = blur + |offset|，过宽无害只多透明余量）。无 url region 时以元素盒
        // 打底（纯 function 列表无 SVG region 语义）。
        // R4284：region 还须覆盖**子树内容边界**（chromium 的 CSS filter region 随
        // 源内容界扩展——filtered-block/inline-is-container 实证：100×100 positioned
        // 后代于 100×50 元素，region = 元素盒时后代被裁）。布局边界为保守上界；
        // overflow:hidden 等裁剪由子树内的 ClipPrimitive 在离屏绘制时照常生效。
        let has_functions = steps
            .iter()
            .any(|s| matches!(s, crate::paint::svg_filter_chain::FilterStep::Function(_)));
        if has_functions {
            let mut margin_x = 0.0f32;
            let mut margin_y = 0.0f32;
            for step in &steps {
                if let crate::paint::svg_filter_chain::FilterStep::Function(kind) = step {
                    match kind {
                        zero_render_foundation::primitive::FilterKind::Blur(r) => {
                            margin_x = margin_x.max(*r);
                            margin_y = margin_y.max(*r);
                        }
                        zero_render_foundation::primitive::FilterKind::DropShadow(dx, dy, blur, _) => {
                            margin_x = margin_x.max(blur + dx.abs());
                            margin_y = margin_y.max(blur + dy.abs());
                        }
                        _ => {}
                    }
                }
            }
            // 元素盒外扩
            let box_rect = zero_render_foundation::geometry::Rect::new(abs_x, abs_y, box_node.width, box_node.height);
            let inflated = zero_render_foundation::geometry::Rect::new(
                box_rect.origin.x - margin_x,
                box_rect.origin.y - margin_y,
                box_rect.size.width + 2.0 * margin_x,
                box_rect.size.height + 2.0 * margin_y,
            );
            region = Some(match region {
                Some(r) => union_rects(r, inflated),
                None => inflated,
            });
            // 子树内容边界 + 同款外扩
            let (min_x, min_y, max_x, max_y) = subtree_layout_bounds(box_node);
            let ink = zero_render_foundation::geometry::Rect::new(
                abs_x + min_x - margin_x,
                abs_y + min_y - margin_y,
                (max_x - min_x) + 2.0 * margin_x,
                (max_y - min_y) + 2.0 * margin_y,
            );
            region = Some(union_rects(region.unwrap_or(ink), ink));
        }
        let Some(region) = region else {
            url_chain_debug(node_id, "gate-region-unresolvable");
            return;
        };
        let w = region.size.width.max(1.0) as u32;
        let h = region.size.height.max(1.0) as u32;
        if w > 8192 || h > 8192 {
            url_chain_debug(node_id, "gate-region-oversize");
            return; // region 异常巨大（设计 §5 数据面上限）→ 旁路
        }
        url_chain_debug(node_id, "isolated");
        let spec = &mut self.isolate_specs[spec_index];
        spec.region = Some(region);
        let key = spec.key;
        // 占位 ImagePrimitive：主遍发射（元素自身被抑制），pipeline 回填
        // canvas_images 同 key 像素。
        self.primitives
            .add_image(zero_render_foundation::primitive::ImagePrimitive {
                rect: region,
                image_key: zero_render_foundation::image_cache::ImageKey::new(key),
                clip: None,
                source: None,
                clip_radius: None,
            });
    }

    /// R4276：isolate 子树旁路绘制——临时换仓 self.primitives，paint_node 以
    /// 「region 原点对齐」偏移重绘（paint_node 根入口 abs = offset + box.x/y），
    /// 子树自身临时移出 paint_skip_nodes（抑制只作用于主遍）。
    fn paint_isolate_subtree(
        &mut self,
        spec: &IsolateSpec,
        layout: &LayoutBox,
        styles: &HashMap<NodeId, ComputedStyle>,
        doc: Option<&Document>,
    ) {
        let Some(doc) = doc else {
            return;
        };
        // 重找盒（paint 主遍后不可持有借用）。
        let Some(box_root) = find_layout_box_by_node(layout, spec.node_id) else {
            return;
        };
        let was_skipped = self.paint_skip_nodes.remove(&spec.node_id);
        let main_primitives = std::mem::take(&mut self.primitives);
        // R4283 slice 3：抑制 isolate 根自身的 CSS filter 发射——链步骤由 pipeline
        // 按**声明序**统一应用（function→CPU、url→resvg）；旁路绘制若再发射根的
        // FilterPrimitive，离屏 render 会在链应用前先跑一次旧主帧语义（双应用）。
        // 后代的独立 filter 不受影响（子树内正常发射，随离屏一起被链处理）。
        self.isolate_root_suppressed = Some(spec.node_id);
        // 离屏平移：元素须落在 region 内的主遍相对位置（offscreen_abs = main_abs −
        // region.origin；paint_node 根入口 abs = offset + box.x/y → 抵消 box.x/y）。
        // 首版 `offset = region.origin − box.x/y` 丢掉 main_abs，致 body margin 等
        // 偏移的元素整体错位 8px（filter-chained-url-url-001 取证实证）。
        let (Some((abs_x, abs_y)), Some(region)) = (spec.abs, spec.region) else {
            self.isolate_root_suppressed = None;
            return;
        };
        let off_x = abs_x - region.origin.x - box_root.x;
        let off_y = abs_y - region.origin.y - box_root.y;
        self.paint_node(box_root, styles, off_x, off_y, Some(doc), false);
        self.isolate_root_suppressed = None;
        let side = std::mem::replace(&mut self.primitives, main_primitives);
        if was_skipped {
            self.paint_skip_nodes.insert(spec.node_id);
        }
        self.filter_isolates
            .push(crate::paint::svg_filter_chain::FilterIsolate {
                primitives: side,
                region,
                steps: spec.steps.clone(),
                key: spec.key,
            });
    }

    /// R4276：pipeline 在 paint 后取走 isolate（一次性）。
    pub(crate) fn take_filter_isolates(&mut self) -> Vec<crate::paint::svg_filter_chain::FilterIsolate> {
        std::mem::take(&mut self.filter_isolates)
    }

    /// R4276：pipeline 信号渲染侧 FontLoader 可用（paint 前调用）。
    pub(crate) fn set_font_loader_ready(&mut self, ready: bool) {
        self.font_loader_ready = ready;
    }

    /// R639：递归遍历布局树，收集每个有 node_id 的盒的 height 到索引。
    /// 用于 render_fragment 宏按 owner_id（inline 元素）查其自身 box height，
    /// 而非 IFC owner 的 box_node.height（消除 inline-ownership split 致抑制/per-fragment 分歧）。
    /// R4297：改存**内容域** content_height（多行判据与 box-level 抑制门控 mod.rs 同口径，
    /// 防 padded 单行 span 双路齐发/齐熄；height 含垂直 padding/border 的 border-box 语义后
    /// 不再是行数代理）。
    fn collect_box_heights(box_node: &LayoutBox, map: &mut HashMap<NodeId, f32>, max_lh: &mut HashMap<NodeId, f32>) {
        if let Some(node_id) = box_node.node_id {
            map.insert(node_id, box_node.content_height);
            // R5296：owner 文本行高最大值（多行判据第二输入，R4332 border 门同式）。
            // text_node_line_heights 键为文本节点、值为其 run 行高；空表（orphan/
            // wrapper 无直接文本 run）不插入——消费端 unwrap_or(0) 回退旧行为。
            let mut lhs = box_node.text_node_line_heights.values().copied();
            if let Some(first) = lhs.next() {
                max_lh.insert(node_id, lhs.fold(first, f32::max));
            }
        }
        for child in &box_node.children {
            Self::collect_box_heights(child, map, max_lh);
        }
    }

    /// 元素特化绘制（自身文本之前的部分）——替换内容 / 表单控件值 / CSS content。
    /// 主走查（[`Self::paint_node_inner`]）与脏矩形走查（[`Self::paint_node_in_rect`]）共用；
    /// progress-meter 在文本之后，见 [`Self::paint_element_specials_after_text`]。
    ///
    /// T35 根因修复：脏矩形走查此前缺这一族绘制——窗口打开时 renderer 初始视口
    /// （800x600）先出首帧，真实窗口尺寸 SetViewport 到达后经 `repaint_cached_viewport`
    /// → `incremental_paint` → `paint_in_rect` 重发布，`<input>` 的 value/placeholder
    /// 文本被静默丢弃（LoadHtml welcome 页搜索框占位文字不显示的根因；HTTP 导航因
    /// 首帧晚于 resize 未触发该路径）。图片/视频/select 标签同族绘制一并补齐对齐。
    /// 调用方须已判定 `!hidden`。
    fn paint_element_specials_before_text(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
        styles: &HashMap<NodeId, ComputedStyle>,
        doc: Option<&Document>,
        content_hidden: bool,
    ) {
        if let Some(doc) = doc {
            // R4058（css-contain-2 §content-visibility）：hidden 元素的**替换内容**
            //（img 位图 / canvas 位图 / svg 栅格 / video 帧）不绘制——元素自身盒
            //（背景/边框）照常（cv-021/022/canvas：hidden img/svg/canvas 露出图内容，
            // ref 为纯 background+border 盒）。R2251 只挡了直属文本（paint_text），
            // 替换内容漏挡。
            if !content_hidden {
                // 4b. <img> 元素绘制（含 object-fit）
                self.paint_img_element(box_node, abs_x, abs_y, style, doc);

                // 4b0. <canvas> 元素绘制（R3268 canvas 显示链路——canvas 像素 →
                // ImagePrimitive → 渲染侧 ImageCache）
                self.paint_canvas_element(box_node, abs_x, abs_y, styles, doc);

                // 4b0c. inline <svg> 元素绘制（R3933——DOM 子树序列化 → 栅格化 →
                // ImagePrimitive，canvas 同款两段式通路）
                self.paint_svg_element(box_node, abs_x, abs_y, doc, styles);

                // iframe 子文档：live HTML / srcdoc → 栅格 → canvas_images。
                // https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
                self.paint_iframe_element(box_node, abs_x, abs_y, doc);

                // 4b0b. <video> 当前帧绘制（media-playback M1b——解码像素 →
                // ImagePrimitive → 渲染侧 ImageCache，canvas/img 同款通路）
                self.paint_video_element(box_node, abs_x, abs_y, style, doc);
            }

            // 4b2. <input> value 文本绘制（submit/reset/button 标签 + text/password
            // 预填值；R1660 form-control slice-2）。input 是 void 无文本子节点，value
            // 属性须显式 paint（R1659 已给正确几何宽）。
            self.paint_input_value(box_node, abs_x, abs_y, style, doc);

            // 4b4. <select> selected option 标签绘制（R1679 form-control slice-3，
            // ≡ R1660 paint_input_value 谱系）。option/optgroup 经 UA display:none 抑制
            // 不生成盒，select 按钮内无文本，须显式绘 selected option 标签。
            self.paint_select_value(box_node, abs_x, abs_y, style, doc);

            // 4b5. <input type=range> datalist tick 刻度（R1687，≡ R1671 progress/meter
            // value 条谱系）。list→datalist 逐 paint 解析，见 controls.rs。
            self.paint_range_ticks(box_node, abs_x, abs_y, style, doc);
        }

        // 4c. CSS `content` 属性生成的文本（在普通文本之前）
        self.paint_content(box_node, abs_x, abs_y, style);
    }

    /// 元素特化绘制（自身文本之后的部分）——progress/meter 填充条（须盖住
    /// fallback 文本，见 [`Self::paint_element_specials_before_text`]）。
    fn paint_element_specials_after_text(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
        doc: Option<&Document>,
    ) {
        if let Some(doc) = doc {
            self.paint_progress_meter_value(box_node, abs_x, abs_y, style, doc);
        }
    }

    /// R5171：单行 inline box-level 装饰（背景/边框/背景图）的内容区锚定绘制面。
    ///
    /// CSS2 §10.6.2/§10.8.1：inline 非替换盒的 content area = 元素主字体 A+D，
    /// **与 line-height 无关**，半 leading 属行盒。布局侧树几何保持行盒域（流
    /// bookkeeping，r3773 判例），但 `inline_reported_rect`（R4379/R4383 记录臂，
    /// 只记录不上树）已持有内容区锚定的 border-box（含 padding/border）。显式
    /// line-height 页两者差半 leading 量——box-level 装饰按树几何绘制即多涂
    /// 行盒带（driving: inline-non-replaced-height-002/003：span h=250 应 200）。
    ///
    /// 返回 `Some((覆写盒, 调整后 abs_y))`：clone 树盒仅覆写 y/height，其余字段
    /// 原样保留——padding/border 域已是声明值（inline_finalization），R4297 缺失量
    /// 口径的 `inline_box_vertical_bleed` 输入不变（缺失量恒 0，不双计）。报告值
    /// 与树值差 ≤0.25px（normal line-height：引擎常数行高 ≡ A+D，hl=0；provider
    /// 入树臂两者本就同值）不 clone，零行为差。
    ///
    /// 作用域 = **收缩轴**（报告盒矮于树盒，即显式 line-height > 主字体 A+D 的半
    /// leading 多涂）；扩张轴（line-height < A+D）不动，见函数体内挂账注释。
    ///
    /// kill-switch：`ZW_INLINE_CA_PAINT=0` 回退行盒域绘制。
    /// https://www.w3.org/TR/CSS22/visudet.html#inline-non-replaced
    fn inline_ca_paint_override(
        &self,
        box_node: &LayoutBox,
        style: &ComputedStyle,
        abs_y: f32,
    ) -> Option<(LayoutBox, f32)> {
        if !self.inline_ca_paint_enabled
            || !matches!(style.display, DisplayValue::Inline)
            || box_node.is_absolute
            || box_node.is_fixed
        {
            return None;
        }
        let (reported_y, reported_h) = box_node.inline_reported_rect?;
        // 收缩轴：显式 line-height > 主字体 A+D 的半 leading 多涂带（R5171，
        // inline-non-replaced-height-002/003：报告盒矮于树盒）。
        // 扩张轴（line-height < A+D，报告盒高于树盒）：R5349 探针轴，R5350
        // 解锁三件（选区站 content-area 校准 + fragment 路径接入 + insert-009
        // 边框归因）落地后默认开，kill-switch `ZW_INLINE_CA_EXPAND=0` 回退
        // 只收缩口径。
        if reported_h > box_node.height - 0.25 {
            if !self.inline_ca_expand_enabled {
                return None;
            }
            // R5350 扩张轴边框守卫：报告盒高于树盒时重写 y/h 会平移盒框带
            //（border 横条锚树盒 y——insert-009 nosplit-ref 蓝青嵌套边框栈
            // 3px 下移实证，dy=+1 两级叠加）。有边框盒不入轴，≡ fragment
            // A 门 border-free 口径；收缩轴维持 R5171 原口径（其驱动案语义在
            // 报告盒本身，含边框案 corpus 既有绿灯不动）。
            if box_node.border_top > 0.0
                || box_node.border_bottom > 0.0
                || box_node.border_left > 0.0
                || box_node.border_right > 0.0
            {
                return None;
            }
        }
        if (reported_y - box_node.y).abs() <= 0.25 && (reported_h - box_node.height).abs() <= 0.25 {
            return None;
        }
        let mut b = box_node.clone();
        b.y = reported_y;
        b.height = reported_h;
        Some((b, abs_y + (reported_y - box_node.y)))
    }

    /// 仅绘制与脏区域相交的节点（增量绘制）。
    ///
    /// 遍历布局树时跳过与脏区域完全不相交的子树，
    /// 只生成落在脏区域内的图元。
    pub fn paint_in_rect(
        &mut self,
        layout: &LayoutBox,
        styles: &HashMap<NodeId, ComputedStyle>,
        dirty_rect: &Rect,
        doc: Option<&Document>,
    ) {
        self.paint_node_in_rect(layout, styles, 0.0, 0.0, dirty_rect, doc);
    }

    /// 绘制与脏区域相交的节点（递归）。
    fn paint_node_in_rect(
        &mut self,
        box_node: &LayoutBox,
        styles: &HashMap<NodeId, ComputedStyle>,
        offset_x: f32,
        offset_y: f32,
        dirty_rect: &Rect,
        doc: Option<&Document>,
    ) {
        // R2197 Phase A slice 3：orphan inline LayoutBox 跳过（同 paint_node，见其文档）。
        if box_node.node_id.is_some_and(|id| self.paint_skip_nodes.contains(&id)) {
            return;
        }

        // R3831：奇异 transform（CSS Transforms：矩阵不可逆）→ 元素及其子树整体不渲染
        //（同 paint_node，transform3d-scale-004）。快速路径：transform: none 直接跳过
        //（多数元素无 transform，避免逐节点函数调用开销——R3831 bench-gate 教训）。
        if let Some(style) = box_node.node_id.and_then(|id| styles.get(&id))
            && !matches!(style.transform, TransformValue::None)
            && super::helpers::is_singular_transform(style)
        {
            return;
        }

        // CSS2 §9.3 / CSS Display 3 §2.1：display:none 不生成任何盒——与主路径
        // paint_node_inner 同款守卫（R3768/R3769 教训：跳过链两路径须同步加）。
        if let Some(style) = box_node.node_id.and_then(|id| styles.get(&id))
            && matches!(style.display, DisplayValue::None)
        {
            return;
        }

        // s316（HTML §4.8.6）：embed represents nothing → 整盒不渲染（同 paint_node_inner
        // 守卫——R3768/R3769 教训：跳过链两路径须同步加）。
        if let Some(doc) = doc
            && let Some(node_id) = box_node.node_id
            && embed_represents_nothing(doc, node_id)
        {
            return;
        }

        // R3768：跨块盒 line-clamp 中被「跳过」的 in-flow 子盒（clamp point 之后）——
        // 布局期几何已清零并标记，paint 整子树跳过（否则其背景/边框/文本照绘，如
        // line-clamp-008 的 `.red` 盒与 table）。
        if box_node.line_clamp_hidden {
            return;
        }
        let abs_x = offset_x + box_node.x;
        let abs_y = offset_y + box_node.y;

        // 快速剔除：如果节点包围盒完全不在脏区域内，跳过整个子树
        let node_right = abs_x + box_node.width;
        let node_bottom = abs_y + box_node.height;
        if node_right <= dirty_rect.left()
            || node_bottom <= dirty_rect.top()
            || abs_x >= dirty_rect.right()
            || abs_y >= dirty_rect.bottom()
        {
            return;
        }

        // 节点与脏区域相交，执行正常绘制
        // R3790：line_clamp_clip（跨块 clamp 容器）同样触发隐式裁剪（与主路径 compute_needs_clip
        // 同判据——本路径为脏矩形增量绘制变体，无 styles/contain 判定）。
        let needs_clip = box_node.overflow_x != OverflowClip::Visible
            || box_node.overflow_y != OverflowClip::Visible
            || box_node.line_clamp_clip;

        // R4262（CSS Overflow 5 §scroll-buttons）：按钮盒（无 DOM 身份，node_id = 属主
        // 元素）按方向槽位查属主 `scroll_buttons` 载荷伪样式绘制背景/边框——叶盒无子，
        // 文本 content 绘制留后续切片（content 非 normal 已在样式相位 gate）。
        if box_node.scroll_button_dir != 255
            && let Some(btn_style) = box_node
                .node_id
                .and_then(|id| styles.get(&id))
                .and_then(|s| s.scroll_buttons.as_deref())
                .and_then(|v| v.buttons.iter().find(|(d, _)| *d == box_node.scroll_button_dir))
                .map(|(_, st)| &**st)
        {
            if btn_style.background_color != ColorValue::Transparent || !btn_style.background_image.is_empty() {
                self.paint_background(box_node, abs_x, abs_y, btn_style, styles);
            }
            self.paint_borders(box_node, abs_x, abs_y, btn_style, doc);
            return;
        }

        // R4261（CSS Overflow 5 §scroll-marker）：组盒内 per-item 伪盒（无 DOM 身份，
        // node_id = 属主子元素）按其 `scroll_marker_pseudo` 伪样式绘制背景/边框——叶盒
        // 无子无文本（content 非 normal 已在样式相位 gate；装箱坐标由 layout 合成）。
        if box_node.is_scroll_marker
            && let Some(marker_style) = box_node
                .node_id
                .and_then(|id| styles.get(&id))
                .and_then(|s| s.scroll_marker_pseudo.as_deref())
        {
            if marker_style.background_color != ColorValue::Transparent || !marker_style.background_image.is_empty() {
                self.paint_background(box_node, abs_x, abs_y, marker_style, styles);
            }
            self.paint_borders(box_node, abs_x, abs_y, marker_style, doc);
            return;
        }

        // R4257：`::scroll-marker-group` 生成组盒——脏矩形路径同主路径按伪样式绘制
        //（见 paint_node_inner 同名分支）。R4261：组盒含 per-item marker 子盒（切片 1
        // 组盒为叶），绘制子盒（坐标相对组盒内容盒）。
        if box_node.is_scroll_marker_group
            && let Some(group_style) = box_node
                .node_id
                .and_then(|id| styles.get(&id))
                .and_then(|s| s.scroll_marker_group.as_deref())
                .map(|g| &g.style)
        {
            if group_style.background_color != ColorValue::Transparent || !group_style.background_image.is_empty() {
                self.paint_background(box_node, abs_x, abs_y, group_style, styles);
            }
            self.paint_borders(box_node, abs_x, abs_y, group_style, doc);
            let group_child_x = abs_x + box_node.padding_left + box_node.border_left;
            let group_child_y = abs_y + box_node.padding_top + box_node.border_top;
            for child in &box_node.children {
                self.paint_node_in_rect(child, styles, group_child_x, group_child_y, dirty_rect, doc);
            }
            return;
        }

        // R792：overflow 裁剪基线快照。paint_text 绘制盒子**自身**直属文本（在子节点之前），
        // 原快照取于 paint_text 之后，致裁剪范围 [snapshot..end] 只含子节点、漏掉自身文本——
        // overflow!=visible 的盒子（如 max-width-106 的 float+overflow:scroll）直属溢出文本
        // 不被裁到 content-box 而外溢可见。此处先取默认快照（匿名文本项/无样式分支用），
        // 有样式分支在 bg/border/outline 之后、paint_text 之前重赋值，使裁剪范围 = 自身文本 +
        // list marker + 列背景 + 子节点，而 background/border/outline/shadow 保持不裁（CSS：
        // overflow 只裁内容到 padding-box，盒子自身装饰不裁）。
        let mut counts_before_children = PrimitiveCounts::snapshot(&self.primitives);

        let is_hidden = if box_node.is_anonymous_text_item {
            // 匿名文本项（flex/grid 容器中的文本节点）
            if let Some(doc) = doc
                && let Some(node_id) = box_node.node_id
            {
                let parent_style = doc
                    .parent_node(node_id)
                    .and_then(|pid| styles.get(&pid).cloned())
                    .unwrap_or_default();
                if !matches!(
                    parent_style.visibility,
                    VisibilityValue::Hidden | VisibilityValue::Collapse
                ) {
                    self.paint_anonymous_text_item(box_node, abs_x, abs_y, &parent_style, doc, node_id, Some(styles));
                }
            }
            false
        } else if let Some(node_id) = box_node.node_id
            && let Some(style) = styles.get(&node_id)
        {
            let hidden = matches!(style.visibility, VisibilityValue::Hidden | VisibilityValue::Collapse);
            // R2251 content-visibility:hidden → 直属文本跳过绘制（元素自身盒装饰仍绘）。
            // kill-switch `ZW_CONTENT_VISIBILITY`，default-on。
            let content_hidden = std::env::var("ZW_CONTENT_VISIBILITY").as_deref() != Ok("0")
                && style.content_visibility_hidden_effective();

            let skip_empty_cell = matches!(style.empty_cells, zero_style_system::EmptyCellsComputedValue::Hide)
                && box_node.children.is_empty()
                && matches!(style.border_collapse, zero_style_system::BorderCollapseValue::Separate);

            // CSS 2.1 §17.5.3/17.5.4：行组和行无 border/padding/margin，但 background 仍应用
            let is_table_internal = matches!(
                style.display,
                DisplayValue::TableRowGroup
                    | DisplayValue::TableHeaderGroup
                    | DisplayValue::TableFooterGroup
                    | DisplayValue::TableRow
            );

            if !hidden && !skip_empty_cell {
                // R4143：table-internal（row/rowgroup）也绘 box-shadow——CSS Backgrounds
                // §7.1 box-shadow applies to all elements；行阴影是 WPT
                // box-shadow-table-row-display 的直接语义（chromium 绘制）。旧门控
                //（681d101e1 保守延续）只保留 outline/backdrop-filter 跳过。
                self.paint_box_shadow(box_node, abs_x, abs_y, style, ShadowPhase::BeforeBackground);
                // R639：仅跨多行 inline 的 background 改由 paint_text 按行片段绘制，box-level 抑制
                //（与 paint_node 同步；单行/空/定位 inline 保留 box-level）。
                // R3937：replaced 类元素（svg 等）豁免——其子元素会被 PHASEA 分支误计为
                // inline 内容使 has_direct_paintable_text 返回 true，但 svg 无文本行片段，
                // 抑制后 box-level 背景凭空消失（scale-001 等簇 30000px 白区实证）。
                let inline_fs_px = match style.font_size {
                    LengthValue::Px(s) => s as f32,
                    _ => 16.0,
                };
                let is_replaced_elem = doc.is_some_and(|d| {
                    d.get(node_id).is_some_and(|n| {
                        matches!(
                            &n.kind,
                            NodeKind::Element(e)
                                if matches!(
                                    e.local_name(),
                                    "img" | "canvas" | "video" | "embed" | "object" | "applet"
                                        | "iframe" | "svg"
                                )
                        )
                    })
                });
                // R5296：多行判据升级——第二输入取 inline 自身 computed line-height
                // 解析值（继承链含大 line-height 时 span 盒 content_height 随行盒膨胀，
                // 旧 `1.5×fs` 高度代理误判多行：content-height-001 lh 200/fs 50 单行
                // span bg 被抑制落 R639 fragment 路径旧 frag.y 位 = baseline−lh，上溢
                // 覆盖邻块）。真跨行（content_height ≈ Σ行高 > 1.5×行高）仍判多行。
                // R4332 border 门的 run 行高最大值（box 自身 text_node_line_heights，
                // 流内 span 此表空）一并取 max 保留。kill-switch 关断 = 回退 1.5×fs。
                // 与 text.rs R639 fragment 门共用 ZW_INLINE_BG_ML_GATE（两门输入同源，
                // box-level 抑制 ⇔ fragment 生效的成对不变量必须同开同关）。
                let ml_gate_lh = if self.inline_bg_ml_gate_enabled {
                    let own_lh = match &style.line_height {
                        LineHeightValue::Normal => inline_fs_px * 1.2,
                        LineHeightValue::Number(n) => inline_fs_px * (*n as f32),
                        LineHeightValue::Length(l) => {
                            zero_style_system::computed::resolve_length(l, inline_fs_px as f64, None, None) as f32
                        }
                    };
                    inline_fs_px.max(own_lh).max(
                        box_node
                            .text_node_line_heights
                            .values()
                            .copied()
                            .fold(0.0_f32, f32::max),
                    )
                } else {
                    inline_fs_px
                };
                let skip_inline_box_bg = !is_replaced_elem
                    && matches!(style.display, DisplayValue::Inline)
                    && style.background_color != ColorValue::Transparent
                    && !box_node.is_absolute
                    && !box_node.is_fixed
                    // R4297：多行判据用**内容域**（content_height）——R4297 行位同步把
                    // inline 盒重写为 CSS border-box（h 含垂直 padding/border），单行 padded
                    // span 的 h 可 > 1.5×fs 而实际单行；h 判据会误抑制 box-level bg（其矩形
                    // 已是正确 border-box）并漏给 fragment 路径（line_top 位错 ~descent）。
                    // content_height 与 fragment 门控（inline_heights，同轮改存 content 域）
                    // 同口径，两路恰一者生效。
                    && box_node.content_height > ml_gate_lh * 1.5
                    && doc.is_some_and(|d| {
                        // R5088：bg 抑制门改判**直接文本子**——wrapper inline（无直接文本）
                        // 非 fragment owner，per-fragment 臂不为其发背景，box-level bg 是
                        // 唯一施画者，不抑制（配合 text.rs wrapper 链补录 + R5086 splice
                        // 前移，背景与后代字形次序正确）。kill-switch 同 inline_wrapper_bg。
                        if self.inline_wrapper_bg_enabled
                            && !in_ruby_subtree(d, node_id)
                        {
                            // ruby 豁免：ZW ruby 专属多行片段模型下 box-level bg 抑制旧判据
                            // 自洽（rb-display-001 族 A/B 实证），维持旧路径。
                            text::has_direct_text_child(d, node_id)
                        } else {
                            text::has_direct_paintable_text(d, node_id, Some(styles))
                        }
                    });
                // R4332：多行 inline 的 box-level **边框**抑制（union 矩形跨行整框 →
                // paint_text R1442 块逐片段描绘）。门 = bg 门去 bg 色条件，与 paint_node 同款。
                let skip_inline_box_border = !is_replaced_elem
                    && matches!(style.display, DisplayValue::Inline)
                    && matches!(
                        style.box_decoration_break,
                        zero_style_system::property::types::BoxDecorationBreakValue::Slice
                    )
                    && !box_node.is_absolute
                    && !box_node.is_fixed
                    // R4332/R5296：多行判据与背景门、fragment 边框门共用 ml_gate_lh。
                    // 流内 span 的 text_node_line_heights 为空；只比 1.5×fs 会把
                    // line-height>1.5 的单行 inline（morning strong/a 为 1.75）误判多行，
                    // box-level 边框被抑制，而 fragment 门仍按自身 line-height 不触发，
                    // 虚线/实线底边整段消失。
                    // https://www.w3.org/TR/CSS22/visuren.html#inline-boxes
                    && box_node.content_height > ml_gate_lh * 1.5
                    && doc.is_some_and(|d| text::has_direct_paintable_text(d, node_id, Some(styles)));
                // R5171：单行 inline box-level 装饰改按内容区锚定 border-box（未抑制时
                // box-level 是唯一施画者；多行无记录值、定位盒不参与，保持树几何）。
                let inline_ca = self.inline_ca_paint_override(box_node, style, abs_y);
                let (deco_box, deco_abs_y) = inline_ca.as_ref().map_or((box_node, abs_y), |(b, y)| (b, *y));
                // R4248（CSS Borders 4 §corner-shaping）：corner-shape 装饰裁剪窗——
                // 背景/边框/outline 图元绘制后统一裁到形角多边形。窗口准备走
                // #[inline(never)] 助手（paint 递归帧敏感，深嵌套页栈溢出史）。
                self.prepare_corner_shape_clip(style, box_node, abs_x, abs_y);
                // meter/progress appearance:none → UA track chrome 抑制（同主路径门）。
                let track_chrome_off = widget_track_chrome_suppressed(style, box_node, doc);
                if style.background_color != ColorValue::Transparent && !skip_inline_box_bg && !track_chrome_off {
                    // R5086：同 paint_node 主路径——行内盒背景移动到父 IFC 已发字形之前。
                    let r5086_bg_pos =
                        if self.inline_bg_z_order_enabled && matches!(style.display, DisplayValue::Inline) {
                            box_node.node_id.and_then(|id| self.pending_inline_bg_pos.remove(&id))
                        } else {
                            None
                        };
                    match r5086_bg_pos {
                        Some(pos) => {
                            let draw_before = self.primitives.draw_order.len();
                            self.paint_background(deco_box, abs_x, deco_abs_y, style, styles);
                            let end = self.primitives.draw_order.len();
                            if pos < draw_before && end > draw_before {
                                // rotate_right 把 [draw_before..end) 段移到 [pos..end) 前端。
                                self.primitives.draw_order[pos..].rotate_right(end - draw_before);
                            }
                        }
                        None => self.paint_background(deco_box, abs_x, deco_abs_y, style, styles),
                    }
                }
                // 0b. box-shadow inset 相位（R4137，CSS Backgrounds 附录 E：背景之上、内容之下）。
                // R4143：table-internal 同样两相位绘制（见上方 BeforeBackground 注）。
                self.paint_box_shadow(box_node, abs_x, abs_y, style, ShadowPhase::AfterBackground);
                // R2063：attachment:fixed → 视口锚定平铺、裁剪到元素盒；否则元素盒锚定。
                // R5184（css-borders-4 §7.5.3）：border-shape 活跃时背景图像层裁剪到
                // 形状背景多边形（stroke = 路径、fill = 内形状，≡ R4534 背景色语义）
                // ——collapsed/负尺寸形状（inset(100px)、circle(0%)）须把渐变等图像
                // 层一并裁没（border-shape-collapsed-shape-clips-background）。等价域
                // （stroke inset(0 round R)）按 border-radius 元素行为不加形状窗。
                // R5185：border-area 层裁到带环（§2.1 环带 = 描边带）而非填充多边形。
                let shape_bg_poly =
                    if crate::paint::helpers::border_shape_round_inset_equivalent_radii(style, box_node).is_none() {
                        super::helpers::border_shape_bg_image_clip_polygon(style, box_node, abs_x, abs_y)
                    } else {
                        None
                    };
                let bg_image_counts = PrimitiveCounts::snapshot(&self.primitives);
                if style
                    .background_attachment
                    .iter()
                    .any(|a| matches!(a, BackgroundAttachmentComputedValue::Fixed))
                {
                    self.paint_background_image_fixed(box_node, abs_x, abs_y, style);
                } else {
                    self.paint_background_image(box_node, abs_x, abs_y, style);
                }
                if let Some(polygon) = shape_bg_poly {
                    super::helpers::clip_all_primitives_to_polygon(&mut self.primitives, &bg_image_counts, &polygon);
                }
                // border-collapse: collapse 时，表格外边框由边缘单元格绘制，
                // 表格元素本身不绘制边框（避免与单元格边框重叠）
                let is_collapsed_table = matches!(style.display, DisplayValue::Table | DisplayValue::InlineTable)
                    && matches!(style.border_collapse, BorderCollapseValue::Collapse);
                if (box_node.border_top > 0.0
                    || box_node.border_right > 0.0
                    || box_node.border_bottom > 0.0
                    || box_node.border_left > 0.0
                    // R5186：border-shape 活跃即进入（fill mode 环带宽与 border 宽解耦，
                    // border-style none 判例 inner-outer；stroke mode 零宽由 plan 压空）。
                    || super::helpers::border_shape_border_path_active(style))
                    && !is_collapsed_table
                    // R4332：多行 inline（skip_inline_box_border）改由 paint_text
                    // per-fragment 描绘（union 矩形跨行整框与 chromium per-fragment 语义相悖）。
                    && !skip_inline_box_border
                    && !track_chrome_off
                {
                    let fieldset_legend = doc.and_then(|doc| {
                        let node = doc.get(node_id)?;
                        let zero_dom::NodeKind::Element(element) = &node.kind else {
                            return None;
                        };
                        if element.local_name() != "fieldset" {
                            return None;
                        }
                        let (content_x, content_y) = child_content_origin(box_node, abs_x, abs_y);
                        find_legend_layout(box_node, doc, content_x, content_y)
                    });
                    if let Some((legend_x, legend_width, legend_height)) = fieldset_legend {
                        self.paint_fieldset_borders(
                            box_node,
                            abs_x,
                            abs_y,
                            style,
                            doc,
                            legend_x,
                            legend_width,
                            legend_height,
                        );
                    } else if matches!(style.border_image_source, BorderImageSourceComputedValue::None) {
                        // R3909：border-image-source 非 none 时按 css-backgrounds-3 §6.1
                        // 「applied instead of the border-style」替换常规边框绘制——
                        // border-style 边框不再画出（此前 border 从图像条带下方露出，
                        // driving: border-image-outset-003 黑框 + border-image-006 红框）。
                        // R5171：inline 单行内容区锚定面（deco_box/deco_abs_y）。
                        self.paint_borders(deco_box, abs_x, deco_abs_y, style, doc);
                    }
                }
                if !is_table_internal {
                    self.paint_outline(box_node, abs_x, abs_y, style);
                }

                // R4248：形角多边形裁剪（背景 + 边框 + outline 一起裁）。
                if let Some((polygon, counts)) = self.corner_shape_clip.take().as_ref() {
                    super::helpers::clip_all_primitives_to_polygon(&mut self.primitives, counts, polygon);
                }
            }

            // R792：background/border/outline 已绘制完毕；此后（list marker + 自身文本 +
            // 列背景 + 子节点）纳入 overflow 裁剪范围。
            counts_before_children = PrimitiveCounts::snapshot(&self.primitives);

            if !hidden {
                if let Some(doc) = doc {
                    self.paint_list_marker(box_node, abs_x, abs_y, style, doc);
                    // R1686：<summary> disclosure 标记（▶/▼），≡ list marker 同位。
                    self.paint_summary_marker(box_node, abs_x, abs_y, style, doc);
                }
                // T35：替换内容 + 表单控件值 + CSS content（与主走查 paint_node_inner
                // 共用）——此前本路径缺这一族绘制，resize 重发布后 <input> value/
                // placeholder 与图片等被静默丢弃（welcome 页搜索框占位消失根因）。
                self.paint_element_specials_before_text(box_node, abs_x, abs_y, style, styles, doc, content_hidden);
                if !content_hidden {
                    self.paint_text(box_node, abs_x, abs_y, style, doc, Some(styles));
                }
                // progress/meter 填充条须在 paint_text 之后（盖 fallback 文本）。
                self.paint_element_specials_after_text(box_node, abs_x, abs_y, style, doc);
            } else if self.inline_frag_visibility_enabled && !content_hidden {
                // R5358（CSS2 §visufx #visibility）：visibility:hidden 容器**自身**盒装饰
                // 与自有文本隐藏，但后代可用 visibility:visible 重置继承、仍须绘制。
                // 扁平 inline 后代（无独立盒）的片段由 paint_text 发射、经 R5098 owner
                // 过滤器逐片段裁决（owner hidden → 片段灭；owner visible → 片段绘）。
                // 旧实现把 paint_text 并入 !hidden 门整体跳过，hidden 容器的可见重置
                // 后代一并灭绘（driving: CSS2/visufx/visibility-005——div[hidden] 内
                // span[visible] 绿 X 全白，与已绘的原子 inline 路径不自洽）。kill-switch
                // `ZW_INLINE_FRAG_VISIBILITY=0` 时回退旧整体跳过（过滤器同灭，防泄漏）。
                // content-visibility:hidden（R2251）按包含语义整树跳过，不在此列。
                self.paint_text(box_node, abs_x, abs_y, style, doc, Some(styles));
            }

            hidden
        } else {
            false
        };

        // CSS Tables §17.5.3 列背景：<col>/<colgroup> 的 background-color 在单元格之下、
        // 按列跨满表格高度绘制（几何由 layout 层 collect_table_col_backgrounds 写入）。
        if !is_hidden {
            self.paint_table_col_backgrounds(box_node, abs_x, abs_y, styles);
        }

        let child_offset_x = abs_x + box_node.padding_left + box_node.border_left;
        let child_offset_y = abs_y + box_node.padding_top + box_node.border_top;

        // CSS 2.1 Appendix E:
        // 负 z-index 的 positioned 后代在常规流内容之后方，
        // 非 positioned float 在常规流后代之上，
        // 非负 z-index 的 positioned 后代位于最上层。
        // R5410：父为 flex 容器时负 z-index static flex item 亦下沉（css-flexbox-1
        // #painting），kill-switch `ZW_FLEX_ITEM_NEG_Z=0` 回退 legacy 相位。
        let parent_is_flex_container = self.flex_neg_z_parent_gate(box_node, styles);
        for child_idx in ordered_child_indices(&box_node.children, parent_is_flex_container, |_| true) {
            let child = &box_node.children[child_idx];
            self.paint_node_in_rect(child, styles, child_offset_x, child_offset_y, dirty_rect, doc);
        }

        if needs_clip && !self.svg_filter_canvas_skip(box_node) {
            // R793：CSS §11.1.1 — overflow 裁剪到 **padding box**（内容 + padding，border 之内），
            // 非 content box。原实现按 content box 裁剪（起点加 padding、尺寸=content），致溢出内容
            // 落在 content 边与 padding 边之间的条带时被多裁（chromium 保留到 padding 边）。
            // R2500：overflow:clip 轴额外按 overflow-clip-margin 扩展（CSS Overflow 3 §3）。
            // R5429：containment 臂传入（css-contain-1 §3.1，overflow-clip-margin-004）。
            let clip_rect = overflow_clip_rect(box_node, abs_x, abs_y, node_containment_clips(box_node, styles));
            super::helpers::clip_all_primitives_to_rect(&mut self.primitives, &counts_before_children, &clip_rect);
            // R5155：contain:paint 圆角裁剪——图片内容窗口追加四角圆角剔除
            //（矩形交集后逐像素测试角部）。
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && let Some(radii) = paint_containment_clip_radii(box_node, style)
            {
                super::helpers::clip_images_to_rounded_rect(
                    &mut self.primitives,
                    &counts_before_children,
                    &clip_rect,
                    radii,
                );
            }
            // R5201：overflow 裁剪圆角——触及裁剪角的 fill 改写圆角矩形，装不下
            // 半径或只切入角区的 fill 与圆角多边形求交（CSS Overflow 3 §3）。
            // 仅 fill：图片面（attachment local 背景图 post-snapshot 发射与
            // border_shape 圆角双裁冲突，attachment-local-clipping-image-6 实证
            // 10.62% 整块差）/glyph/渐变仍案驱动。阴影由 clip_shadows_to_rounded_rect
            // 承接零模糊外扩环。
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && let Some(radii) = overflow_clip_radii(box_node, style, &clip_rect, abs_x, abs_y)
            {
                super::helpers::clip_fills_to_rounded_rect(
                    &mut self.primitives,
                    &counts_before_children,
                    &clip_rect,
                    radii,
                );
                // R5430：零模糊 outset 阴影同判据承接 clip 圆角（CSS Overflow 3 §3
                // shaped clip edge；driving overflow-clip-margin-border-radius）。
                // corner-shape 非初始（R5188 同判据）时跳过——裁剪边随形角，spec
                // 半径 shadow 改写越出形角弧（corner-shape-overflow-clip-margin）。
                if style.corner_shape.is_all_round() {
                    super::helpers::clip_shadows_to_rounded_rect(
                        &mut self.primitives,
                        &counts_before_children,
                        &clip_rect,
                        radii,
                    );
                }
            }
        }

        let _ = is_hidden;
    }

    /// R1080/R5151：flush multicol 列子元素的 positioned 后代（本地项）。
    ///
    /// `collect_positioned_descendants` 对 multicol 列子元素 skip（交本调用方处理），
    /// 其 positioned 后代由此统一施绘：逐项补裁自带 overflow 裁剪矩形（R3922），
    /// 列子元素自身为裁剪祖先且收集项均无矩形时按其 padding box 兜底（R1080 原语义）。
    /// R5139：列流映射 OOF 项（CB 在 multicol 之外）不入片段施绘（循环期恒抑制），
    /// 延至片段循环后的容器级 flush 统一施绘。`local_positioned` 由调用方收集
    ///（R5137 续片段同列表）。
    fn flush_fragment_local_positioned(
        &mut self,
        local_positioned: &[DeferredPositioned],
        child: &LayoutBox,
        frag_abs_x: f32,
        frag_abs_y: f32,
        styles: &HashMap<NodeId, ComputedStyle>,
        doc: Option<&Document>,
    ) {
        // R5139：列流映射 OOF 项与常规项分流——映射项（CB 在 multicol 之外）
        // 不入片段施绘（恒抑制，见循环头），延至循环后的容器级 flush 统一施绘。
        let (_mapped_items, plain_items): (Vec<&DeferredPositioned>, Vec<&DeferredPositioned>) =
            local_positioned.iter().partition(|i| subtree_has_mapped_oof(i.node));
        if local_positioned.is_empty() {
            return;
        }
        let counts_before_local = PrimitiveCounts::snapshot(&self.primitives);
        for item in &plain_items {
            let off_x = item.abs_x - item.node.x;
            let off_y = item.abs_y - item.node.y;
            // R3922：逐项补裁收集项自带的最近 overflow 裁剪矩形（collect
            // 时经 overflow_clip_rect 计算，含 overflow-clip-margin，语义
            // 覆盖原整批 child_clip padding-box 裁剪——列子元素自身为
            // 裁剪祖先时其矩形已进 item.clip_rect）。
            let counts_before_item = PrimitiveCounts::snapshot(&self.primitives);
            self.paint_node(item.node, styles, off_x, off_y, doc, false);
            if let Some(clip) = item.clip_rect {
                super::helpers::clip_all_primitives_to_rect(&mut self.primitives, &counts_before_item, &clip);
                if let Some(radii) = item.clip_radii {
                    super::helpers::clip_fills_to_rounded_rect(&mut self.primitives, &counts_before_item, &clip, radii);
                }
            }
        }
        // 列子元素自身为裁剪祖先但个别收集项不带矩形（理论不可达，防御
        // R1080 原语义：整批 child_clip 兜底）。
        if compute_needs_clip(child, styles, doc) && local_positioned.iter().all(|i| i.clip_rect.is_none()) {
            let child_clip = Rect::new(
                frag_abs_x + child.border_left,
                frag_abs_y + child.border_top,
                child.padding_left + child.content_width + child.padding_right,
                child.padding_top + child.content_height + child.padding_bottom,
            );
            super::helpers::clip_all_primitives_to_rect(&mut self.primitives, &counts_before_local, &child_clip);
        }
    }

    /// 绘制单个节点（递归）。
    ///
    /// 根据节点的计算样式生成背景色填充和边框填充图元，
    /// 然后递归绘制子节点。当 overflow 不为 Visible 时，
    /// 子节点产生的图元会被裁剪到内容盒范围内。
    /// 当传入 `doc` 时，使用行内格式化上下文处理文本换行。
    fn paint_node(
        &mut self,
        box_node: &LayoutBox,
        styles: &HashMap<NodeId, ComputedStyle>,
        offset_x: f32,
        offset_y: f32,
        doc: Option<&Document>,
        is_root_scope: bool,
    ) {
        // R5422（CSS Transforms 2 §backface-visibility + §3d-transform-rendering）：
        // 背面判定用累积矩阵——3D 渲染上下文（preserve-3d 祖先链）内元素叠加祖先
        // 变换后 zz < 0 即背面；R4035 旧实现只判自身链，3D 上下文内的 hidden 子盒
        // （transform3d-backface-visibility-004/006、hidden-004）与 preserve-3d
        // 叶（with-sibling-001，自身无翻转但父 rotateX(120deg) 翻 z）漏隐。
        // hidden + 背面：flat 盒整子树不渲染（子树同一投影平面，R4035 口径）；
        // preserve-3d 盒自身维持 R4035 豁免（composited-preserve-3d 校准案：hidden
        // 父背面但子盒为 3D 上下文独立平面照绘），仅叶盒（无子）整弃——叶无子平面，
        // 整弃 ≡ 仅弃自身平面（spec 语义）。
        if self.backface_3d_ctx_enabled {
            let backface_own = box_node.node_id.and_then(|id| styles.get(&id)).map(|style| {
                let own = super::helpers::transform_chain_3d_matrix(style);
                let accumulated = match self.backface_ctx.last() {
                    Some(Some(parent)) => super::helpers::compose_linear3(parent, &own),
                    _ => own,
                };
                (
                    style,
                    accumulated,
                    matches!(
                        style.transform_style,
                        zero_style_system::property::types::TransformStyleValue::Preserve3d
                    ),
                )
            });
            if let Some((style, accumulated, preserve3d)) = &backface_own
                && matches!(
                    style.backface_visibility,
                    zero_style_system::property::types::BackfaceVisibilityValue::Hidden
                )
                && accumulated[8] < 0.0
                && (!*preserve3d || box_node.children.is_empty())
            {
                return;
            }
            // 子盒 3D 上下文：本盒 preserve-3d → 累积矩阵透传（上下文延伸）；flat →
            // 截断（子树压入本投影平面，回退自身链判定）。
            let backface_ctx_pushed = backface_own
                .as_ref()
                .and_then(|(_, accumulated, preserve3d)| preserve3d.then_some(*accumulated));
            self.backface_ctx.push(backface_ctx_pushed);
            self.paint_node_with_backface_ctx(box_node, styles, offset_x, offset_y, doc, is_root_scope);
            self.backface_ctx.pop();
            return;
        }
        // R4035 回退（ZW_BACKFACE_3D_CTX=0）：自身链 cos 连乘 + preserve-3d 一律不隐
        //（原 paint_node_inner 检查原样上移包装器，flat 下子树同平面整隐口径不变）。
        if let Some(style) = box_node.node_id.and_then(|id| styles.get(&id))
            && matches!(
                style.backface_visibility,
                zero_style_system::property::types::BackfaceVisibilityValue::Hidden
            )
            && !matches!(
                style.transform_style,
                zero_style_system::property::types::TransformStyleValue::Preserve3d
            )
            && super::helpers::transform_shows_backface(style)
        {
            return;
        }
        self.paint_node_with_backface_ctx(box_node, styles, offset_x, offset_y, doc, is_root_scope);
    }

    /// `paint_node` 背面目判定后的公共主体（transform_depth / perspective_ctx
    /// 入栈 + [`Self::paint_node_inner`] + 出栈）——R5422 双路径共用，避免复制
    /// R3834/R5174 包装逻辑。
    fn paint_node_with_backface_ctx(
        &mut self,
        box_node: &LayoutBox,
        styles: &HashMap<NodeId, ComputedStyle>,
        offset_x: f32,
        offset_y: f32,
        doc: Option<&Document>,
        is_root_scope: bool,
    ) {
        // R3834：非奇异 transform ≠ none → 递增 transform_depth（本节点及其子树的
        // background-attachment: fixed 降级为 scroll，见 transform_depth 字段文档）；
        // 函数返回时恢复。子树绘制全部经由本包装器递归，深度贯穿所有收集/flush 路径。
        let self_transformed = box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|style| {
            !matches!(style.transform, TransformValue::None) && !super::helpers::is_singular_transform(style)
        });
        self.transform_depth += u32::from(self_transformed);
        // R5174：perspective 属性入栈（css-transforms-2 §18：perspective ≠ none 为
        // 直子建立 3D 透视上下文）——透视距离按元素字号解析长度，perspective-origin
        // 相对自身 border-box（§21）解析为绝对坐标；子树绘毕出栈。R5176：applies to
        // transformable elements——非原子 inline/contents/none 无 principal box 不适用
        //（与 layout 侧 perspective-SC 门同口径，perspective-untransformable-no-stacking-
        // context 案形；两侧同判保证 ctx 窗口 ≡ scope 窗口）。
        let persp_pushed = if self.parent_perspective_enabled {
            box_node
                .node_id
                .and_then(|id| styles.get(&id).map(|style| (id, style)))
                .and_then(|(id, style)| {
                    let font_size_px = resolve_paint_font_size(&style.font_size) as f64;
                    let d = zero_style_system::computed::resolve_length(&style.perspective, font_size_px, None, None);
                    let transformable_display = !matches!(
                        style.display,
                        DisplayValue::Inline | DisplayValue::Contents | DisplayValue::None
                    );
                    (d > 0.0 && transformable_display).then(|| {
                        let origin_comp = |lv: &LengthValue, box_size: f32| match lv {
                            LengthValue::Percentage(p) => box_size * (*p as f32 / 100.0),
                            other => {
                                zero_style_system::computed::resolve_length(other, font_size_px, None, None) as f32
                            }
                        };
                        ParentPerspective {
                            node: id,
                            origin_x: offset_x + box_node.x + origin_comp(&style.perspective_origin_x, box_node.width),
                            origin_y: offset_y + box_node.y + origin_comp(&style.perspective_origin_y, box_node.height),
                            d: d as f32,
                        }
                    })
                })
        } else {
            None
        };
        if let Some(ctx) = persp_pushed {
            self.perspective_ctx.push(ctx);
        }
        // css-gaps-1 §gap-rules（R5597）：multicol 容器子树整帧携带 content-box 窗
        //（mc_flow_clip）——空 cso 子（无碎片化能力的 flex/grid）经容器帧任意子施绘
        // 位点（in-flow 走查 / 容器级 flush / frag 表）整盒施绘，其 gap rule 图元按
        // 窗存在性保守跳过（026 实证部分条 1.44%→2.08% 增错；css-gaps-1
        // §fragmentation FIXME 挂账）。body 段线性无早退，prev 协议恢复无泄漏。
        let prev_mc_flow_clip = self.mc_flow_clip;
        if box_node.is_multicol {
            self.mc_flow_clip = Some(Rect::new(
                offset_x + box_node.x + box_node.border_left + box_node.padding_left,
                offset_y + box_node.y + box_node.border_top + box_node.padding_top,
                box_node.content_width,
                box_node.content_height,
            ));
        }
        self.paint_node_inner(box_node, styles, offset_x, offset_y, doc, is_root_scope);
        self.mc_flow_clip = prev_mc_flow_clip;
        if persp_pushed.is_some() {
            self.perspective_ctx.pop();
        }
        self.transform_depth -= u32::from(self_transformed);
    }

    fn paint_node_inner(
        &mut self,
        box_node: &LayoutBox,
        styles: &HashMap<NodeId, ComputedStyle>,
        offset_x: f32,
        offset_y: f32,
        doc: Option<&Document>,
        is_root_scope: bool,
    ) {
        // CSS2 §9.3 / CSS Display 3 §2.1：display:none 不生成任何盒——布局趟折为
        // 0×0 Display::None 叶（tree.rs build_subtree），绘制趟整子树跳过（文本/
        // 背景均不渲染），否则 0×0 盒的文本画在盒位置与后随兄弟叠字。styles 缺失
        // 时无从判定，保持旧路径。脏矩形路径 paint_node_in_rect 同款守卫。
        if let Some(style) = box_node.node_id.and_then(|id| styles.get(&id))
            && matches!(style.display, DisplayValue::None)
        {
            return;
        }
        // s316（HTML §4.8.6）：embed represents nothing → 整盒不渲染（与 display:none
        // 守卫同位；embed void 无子树，主路径/脏矩形路径双走查同款守卫）。
        if let Some(doc) = doc
            && let Some(node_id) = box_node.node_id
            && embed_represents_nothing(doc, node_id)
        {
            return;
        }
        // R5139：列流映射 OOF（CB 在 multicol 之外）不参与 multicol 碎片复制——
        // 片段循环 k>0 迭代与 R5137 续片重绘期间整子树抑制；映射位一次绘制由
        // k=0 迭代照常完成（入口单点判定覆盖全部递归/迟延路径）。
        if self.suppress_mapped_oof && box_node.oof_static_mapped {
            return;
        }
        // R2197 Phase A slice 3：orphan inline LayoutBox（paint_skip_nodes）跳过递归绘制。
        // 其文本/背景已由父 IFC 片段绘制（R639 part2），此处跳过避免双绘 + 避免 approximate
        // 几何盒被当独立盒误绘。default 空集 → 不触发，零行为变更。
        // R4277/R4278：skip 位点即 isolate 定稿位点（须在 skip return 之前）——
        // 此处 abs = offset + box.x/y 为真实主遍位置。门禁全过 → 抑制本节点 +
        // 发射占位（链输出稍后替换）；任一 region 门禁未过 → 落到常规绘制
        // （legacy 无 filter），不抑制。
        if let Some(node_id) = box_node.node_id
            && !self.isolate_specs.is_empty()
            && let Some(spec_index) = self
                .isolate_specs
                .iter()
                .position(|spec| spec.node_id == node_id && spec.region.is_none())
        {
            if let Some(doc) = doc {
                self.finalize_isolate_spec(
                    box_node,
                    doc,
                    styles,
                    offset_x + box_node.x,
                    offset_y + box_node.y,
                    spec_index,
                );
                if self.isolate_specs[spec_index].region.is_some() {
                    self.paint_skip_nodes.insert(node_id);
                    return;
                }
            }
            // region=None（门禁⑤⑦拒绝）→ 从规格表移除，本节点照常绘制。
            self.isolate_specs.remove(spec_index);
        }
        if box_node.node_id.is_some_and(|id| self.paint_skip_nodes.contains(&id)) {
            return;
        }

        // R3769：跨块盒 line-clamp「跳过」子盒（clamp point 之后）在此主绘制路径同样
        // 须整子树跳过——R3768 只加了 paint_node_in_rect（脏矩形路径），本路径（常规
        // paint 递归）漏检，容器无 overflow:hidden 时隐藏子盒文本/背景照绘。
        if box_node.line_clamp_hidden {
            return;
        }

        // R3831：奇异 transform（CSS Transforms：变换矩阵不可逆）→ 元素及其子树整体
        // 不渲染（chrome 同此，transform3d-scale-004：scale3d(2,2,0) 全不可见）。
        // 快速路径同上（transform: none 直接跳过）。R5013：individual `scale: 0`
        // （transform: none + individual_scale 奇异）同判——旧门控把它挡在门外
        //（individual-transform-3：scale: 0 系 11 个红条照绘，ref 纯绿方块）；
        // is_singular_transform 对 None+无 individual 恒 false，无条件调用即等价快速路径。
        if let Some(style) = box_node.node_id.and_then(|id| styles.get(&id))
            && super::helpers::is_singular_transform(style)
        {
            return;
        }

        // R4035/R5422（CSS Transforms 2 §backface-visibility）：hidden + 累积背面
        // 判定已上移至 paint_node 包装器（3D 渲染上下文矩阵栈 backface_ctx——
        // backface-visibility-with-sibling-001 等六案形需要祖先链累积）。

        let abs_x = offset_x + box_node.x;
        let abs_y = offset_y + box_node.y;

        // R4277：skip 位点即 isolate 定稿位点——此处 abs 为真实主遍位置（含
        // body margin / IFC 片段偏移），region 与占位 ImagePrimitive 在此落定。
        if box_node.node_id.is_some_and(|id| self.paint_skip_nodes.contains(&id)) {
            return;
        }

        // R4262（CSS Overflow 5 §scroll-buttons）：按钮盒（无 DOM 身份，node_id = 属主
        // 元素）按方向槽位查属主 `scroll_buttons` 载荷伪样式绘制背景/边框——叶盒无子，
        // 文本 content 绘制留后续切片（content 非 normal 已在样式相位 gate）。
        if box_node.scroll_button_dir != 255
            && let Some(btn_style) = box_node
                .node_id
                .and_then(|id| styles.get(&id))
                .and_then(|s| s.scroll_buttons.as_deref())
                .and_then(|v| v.buttons.iter().find(|(d, _)| *d == box_node.scroll_button_dir))
                .map(|(_, st)| &**st)
        {
            if btn_style.background_color != ColorValue::Transparent || !btn_style.background_image.is_empty() {
                self.paint_background(box_node, abs_x, abs_y, btn_style, styles);
            }
            self.paint_borders(box_node, abs_x, abs_y, btn_style, doc);
            return;
        }

        // R4261（CSS Overflow 5 §scroll-marker）：组盒内 per-item 伪盒（无 DOM 身份，
        // node_id = 属主子元素）按其 `scroll_marker_pseudo` 伪样式绘制背景/边框——叶盒
        // 无子无文本（content 非 normal 已在样式相位 gate；装箱坐标由 layout 合成）。
        if box_node.is_scroll_marker
            && let Some(marker_style) = box_node
                .node_id
                .and_then(|id| styles.get(&id))
                .and_then(|s| s.scroll_marker_pseudo.as_deref())
        {
            if marker_style.background_color != ColorValue::Transparent || !marker_style.background_image.is_empty() {
                self.paint_background(box_node, abs_x, abs_y, marker_style, styles);
            }
            self.paint_borders(box_node, abs_x, abs_y, marker_style, doc);
            return;
        }

        // R4257（CSS Overflow 5 §scroll-marker-group）：`::scroll-marker-group` 生成组盒
        // 专用绘制——组盒无 DOM 身份（node_id = 属主），按属主 `scroll_marker_group_pseudo`
        // 伪样式绘制背景/边框。不走常规路径：属主样式（背景/边框/文本）会污染组盒。
        // R4261：组盒含 per-item marker 子盒（切片 1 组盒为叶），绘制子盒（坐标相对组盒
        // 内容盒；组盒 border/padding 当前恒 0）。
        if box_node.is_scroll_marker_group
            && let Some(group_style) = box_node
                .node_id
                .and_then(|id| styles.get(&id))
                .and_then(|s| s.scroll_marker_group.as_deref())
                .map(|g| &g.style)
        {
            if group_style.background_color != ColorValue::Transparent || !group_style.background_image.is_empty() {
                self.paint_background(box_node, abs_x, abs_y, group_style, styles);
            }
            self.paint_borders(box_node, abs_x, abs_y, group_style, doc);
            let group_child_x = abs_x + box_node.padding_left + box_node.border_left;
            let group_child_y = abs_y + box_node.padding_top + box_node.border_top;
            for child in &box_node.children {
                self.paint_node(child, styles, group_child_x, group_child_y, doc, false);
            }
            return;
        }

        // 判断是否需要裁剪子内容（overflow 或 contain:paint 触发）
        let needs_clip = compute_needs_clip(box_node, styles, doc);

        // 获取该节点对应的计算样式
        // 记录绘制前的图元数量，用于 opacity 应用
        let counts_before = PrimitiveCounts::snapshot(&self.primitives);
        // M2-S1b：动画作用域的 draw_order 区间起点（与 counts_before 同语义的
        // draw_order 域基准；导出通道元素的子树绘制都落在此基准之后）。
        let draw_before = self.primitives.draw_order.len() as u32;
        // R5006：filters/blend_modes 不在 PrimitiveCounts 内（backdrop-filter 等区域
        // 效果图元），CSS transform 发射点的「子树零可见图元」判定需一并快照。
        let filters_before = self.primitives.filters.len();
        let blend_modes_before = self.primitives.blend_modes.len();

        // R792：overflow 裁剪基线快照（默认覆盖匿名文本项/无样式分支）；有样式分支在装饰
        // 绘制后、paint_text 前重赋值，使裁剪范围含 list marker/img/content/自身文本/列背景/
        // 子节点，而排除 background/border/outline/shadow/clip-path 指示（CSS：overflow 只裁
        // 内容到 padding-box，盒子自身装饰不裁）。原快照取于 paint_text 之后致直属文本漏裁。
        let mut counts_before_children = PrimitiveCounts::snapshot(&self.primitives);

        // R4525/R4549（css-backgrounds-4 §background-clip:text）：clip:text + 恒色 bg 的
        // 「彩字」等价染色——背景层（color+image）合成恒色 C 时字形以 `text OVER C`
        // 预混合色承载（mask 管线逐像素等价，R4549 证据文档推导）；非恒色 bg（多色
        // 渐变 / url 图片）→ 不激活，归真 mask 管线域。push/pop 跨子树绘制，单一出口
        // 弹出。kill-switch `ZW_BG_CLIP_TEXT=0`。
        let bg_clip_text_active = std::env::var("ZW_BG_CLIP_TEXT").as_deref() != Ok("0")
            && box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|st| {
                text::bg_clip_text_solid_color(st, &self.image_solid_colors, self.document_url.as_deref()).is_some()
            });

        let self_positioned = box_node.is_absolute || box_node.is_fixed || box_node.is_relative || box_node.is_sticky;

        // CSS §11.1.1：overflow 仅裁剪 CB 为本元素或其后代的 positioned 后代。
        // 当 overflow 元素自身**非 positioned** 时，其 abspos 后代的 CB 必为祖先
        //（或中间有 positioned 后代）。常见情形（overflow 元素非 positioned、
        // abspos 与 overflow 之间无 positioned 元素）下，abspos 的 CB 在 overflow 之上，
        // 不应被本 overflow 裁剪。ZeroWeb 原先把 abspos 当普通子元素绘制被误裁。
        // 此处对「非 positioned 的 overflow 元素」把 abspos/fixed 子元素移到 overflow
        // 裁剪之后绘制（positioned overflow 元素保持原行为，避免 z-order 回归）。
        // R5265：自子循环前置提到此处——DecoSweep 早返（见下）需要同款谓词构建
        // in-flow 子集。
        let is_multicol = box_node.is_multicol;
        // R1352 R1343：nested-spanner wrapper（R1341 标 is_nested_spanner_wrapper）须按
        // multicol 方式绘其子（breaking 子按 column_span_offsets 逐片段绘）。精确 flag gate
        //（仅 R1341 wrapper），区别于 R1351 any_child_has_cso（误触 deep-nesting regression）。
        let paint_as_multicol = is_multicol || box_node.is_nested_spanner_wrapper;
        let defer_abspos = needs_clip && !self_positioned && !is_multicol;
        // R5265（CSS2.1 App E / Blink kCollapsedTableBorders）：collapse cell 带相位间插。
        // 驱动序：sweep A（plain-block 链装饰，带之前）→ R793 裁剪 → 带补发射（deco
        // 相位已置位）→ 自身 inline/替换内容 → R792 基线重置 → sweep B（plain-block
        // 补文本/子树，其余整体常规）。positioned 后代仍走步 2/6/7，不入 sweep。
        // ContentSweep 访间：plain-block 子继续拆分递归，其余整体常规。
        // R5420：判定自 in_flow 构建段前置到 collects 段之前——floats 收集 gate 需要
        // band_cell/ContentSweep 形态互斥（带/sweep 访间本节点不收集，域内 floats 交
        // 最近收集 scope 的 flush）。
        let band_cell = self.collapse_cell_phase.is_none()
            && box_node
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|st| collapse_phase::is_collapse_band_cell(box_node, st));

        // CSS 2.1 Appendix E 全局 positioned-descendant 延迟（step 2/6/7）：
        // scope 根（positioned 元素、根 html、或任何建立堆叠上下文的元素）收集其子树中
        // **所有** positioned 后代（z-index:auto pseudo-SC + real-SC，含嵌套，经
        // collect_positioned_descendants 按 tree order），按 z_index 分三段绘制：step 2
        //（z<0，normal flow 之前，最负优先）→ steps 3-5（in-flow/float）→ step 6
        //（z==0，即 z-index:auto/0，tree order）→ step 7（z>0，最正优先）。非 scope 节点
        // 不收集/flush，但其主循环只绘制 in-flow/float（positioned 子元素一律由最近 scope
        // 祖先收集）。per-node 排序无法实现全局 tree-order（R503 (3,0) 在 abspos-016 与
        // static-inside-inline/z-index-abspos-004 间不可兼得），故显式收集。
        // ★ creates_stacking_context 含 opacity<1 等 CSS3 SC 触发器（见 engine.rs）：
        // 这些元素的 per-node 效果（opacity/filter/transform/...，paint_node 末尾对
        // [counts_before, now] 应用）必须覆盖其 positioned 后代；若它们非 scope，后代会被
        // 上提到祖先而漏掉效果（opacity:0 不隐藏内容的 R505 回归）。详见 R505。
        let is_scope = self_positioned || box_node.creates_stacking_context || is_root_scope;
        // R5428：root-scroller 钳制值前置计算——定位/float 收集（下方）早于子盒递归
        // R4353 块，scope 根收藏原点须随视口平移，否则被根 scope 认领的 positioned
        // 后代全部绘在未滚位（css-overflow-3 §2.2/§2.3：根元素可滚溢出传播至
        // viewport，滚动根元素 = 文档整体平移；cssom-view-1 §11.2 client 面按视口
        // 量取）。钳制数学与 R4353 块同式（此处结果供收藏原点，块内重钳幂等）。
        // FIXME：position:fixed 的 CB 分析未建模（css-contain-1 §3.1 contain:layout/
        // transform 祖先使 fixed CB 转移随文档滚、viewport CB 真锚定应不随滚）——
        // 本实现一律随文档平移，驱动案 contain-layout-021（fixed CB = contain:layout
        // html）语义正确；真 viewport-fixed × 视口滚（fixed-z-index-blend 的
        // .blend/.background 无背景面，像素无差）待有像素可辨驱动案再分域。
        let is_root_scroller = self.viewport_scroll.is_some()
            && box_node.node_id.is_some()
            && box_node.node_id == self.viewport_scroll_node;
        let root_scroll_clamped = if is_root_scroller {
            let (rev_x, rev_y) = box_node
                .node_id
                .and_then(|id| styles.get(&id))
                .map(reversed_scroll_axes)
                .unwrap_or((false, false));
            let (min_ox, min_oy, ex_w, ex_h) = scrollable_overflow_extent(box_node, Some(styles));
            let (sx_raw, sy_raw) = self.viewport_scroll.unwrap_or((0.0, 0.0));
            let nsx = if rev_x {
                let range = ((ex_w - min_ox) - self.viewport_w).max(0.0);
                sx_raw.clamp(-range, 0.0)
            } else {
                let max_sx = (ex_w - self.viewport_w).max(0.0);
                sx_raw.clamp(0.0, max_sx)
            };
            let nsy = if rev_y {
                let range = ((ex_h - min_oy) - self.viewport_h).max(0.0);
                sy_raw.clamp(-range, 0.0)
            } else {
                let max_sy = (ex_h - self.viewport_h).max(0.0);
                sy_raw.clamp(0.0, max_sy)
            };
            Some((nsx, nsy))
        } else {
            None
        };
        let (collect_abs_x, collect_abs_y) =
            root_scroll_clamped.map_or((abs_x, abs_y), |(dx, dy)| (abs_x - dx, abs_y - dy));
        let mut collected_positioned: Vec<DeferredPositioned> = Vec::new();
        // R5176：变换子相位重排旗标——与主循环排除同快照（multicol 片段领地不入，
        // 见 multicol_fragment_depth）；collect 与排除集同判保证收集 ≡ 排除。
        let transform_phase_defer = self.transform_paint_phase_enabled && self.multicol_fragment_depth == 0;
        let flex_grid_z_defer = self.flex_item_neg_z_enabled && self.multicol_fragment_depth == 0;
        if is_scope {
            // R5428：收藏原点经视口平移（collect_abs_*）——被根 scope 认领的
            // positioned/float 后代随文档滚动定位。
            collect_positioned_descendants(
                box_node,
                collect_abs_x,
                collect_abs_y,
                styles,
                &mut collected_positioned,
                doc,
                transform_phase_defer,
                flex_grid_z_defer,
                &self.scroll_offsets,
                self.viewport_w,
                self.viewport_h,
            );
        }

        // R5420（CSS 2.2 Appendix E step 4）：scope 根收集子树中所有非 positioned float
        // 后代（跨普通块边界、tree order）——floats 属 SC 根的 step 4 统一平面化绘制层，
        // 不嵌套于后代块的递归序（chromium PaintLayer 平面化同型：普通块不建 layer，
        // 其内 floats 挂最近 layer 祖先按全局树序绘制）。per-container 局部后置排序无法
        // 实现跨块全局树序（R503 同型教训）。驱动案 overhanging-float-paint-order：
        // body: red float（树 1）→ container 内 blue（树 2）/green（树 3），ZW 旧序
        // container 子树先画完、red 后画 → red 盖 green（chromium: green 盖 red＝ref 页
        // 语义，oracle 实测 green [0,80] blue [40,100] red [0,60] 文档系）。
        // band_cell/ContentSweep 形态本节点不入收集（sweep 语义由 collapse 带驱动）；
        // 其域内 floats 仍由最近收集 scope 的收集器收走（收集器下钻不识 band_cell，
        // in_flow 滤除在 sweep 循环同表生效）——collect ≡ 排除镜像维持，无 double-paint。
        let mut collected_floats: Vec<DeferredPositioned> = Vec::new();
        let floats_scope_collect = is_scope
            && float_global_tree_order_enabled()
            && !paint_as_multicol
            && !band_cell
            && self.collapse_cell_phase != Some(collapse_phase::CollapseCellPhase::ContentSweep);
        if floats_scope_collect {
            // R5428：收藏原点经视口平移（同上方 positioned 收藏）。
            collect_floats_descendants(
                box_node,
                collect_abs_x,
                collect_abs_y,
                styles,
                &mut collected_floats,
                doc,
                transform_phase_defer,
                &self.scroll_offsets,
                self.viewport_w,
                self.viewport_h,
            );
        }

        // R5024：z-index:auto positioned 元素（pseudo-SC，不建堆叠上下文）的负 z-index
        // positioned 后代按 CSS 2.1 Appendix E 属**祖先真实 SC**的 step 2——先于本元素
        // 自身装饰（背景/边框/border-image）绘制（chromium 行为：负 z 子在父背景之后）。
        // 真实 SC 元素（creates_stacking_context，App E step 1 自身装饰 → step 2 负 z
        // 后代）与根 scope 保持既有序。flush 仍在本元素 per-node 效果窗口内（paint_node
        // 包裹 paint_node_inner，R505 opacity/filter 覆盖不回退）；steps 6/7 的
        // z:auto/z>0 后代序不变。
        // driving: filter-function-002/006（.red z-index:-1 于 position:relative 父，
        // border-image 绿必须盖过红）。
        let neg_z_early_flushed = if is_scope && self_positioned && !box_node.creates_stacking_context && !is_root_scope
        {
            let mut neg_z: Vec<&DeferredPositioned> =
                collected_positioned.iter().filter(|i| i.node.z_index < 0).collect();
            neg_z.sort_by_key(|i| i.node.z_index);
            for item in &neg_z {
                let off_x = item.abs_x - item.node.x;
                let off_y = item.abs_y - item.node.y;
                let counts_before_item = PrimitiveCounts::snapshot(&self.primitives);
                self.paint_node(item.node, styles, off_x, off_y, doc, false);
                if let Some(clip) = item.clip_rect {
                    super::helpers::clip_all_primitives_to_rect(&mut self.primitives, &counts_before_item, &clip);
                    if let Some(radii) = item.clip_radii {
                        super::helpers::clip_fills_to_rounded_rect(
                            &mut self.primitives,
                            &counts_before_item,
                            &clip,
                            radii,
                        );
                    }
                }
            }
            true
        } else {
            false
        };

        let is_hidden = if box_node.is_anonymous_text_item {
            // 匿名文本项（flex/grid 容器中的文本节点）
            if let Some(doc) = doc
                && let Some(node_id) = box_node.node_id
            {
                let parent_style = doc
                    .parent_node(node_id)
                    .and_then(|pid| styles.get(&pid).cloned())
                    .unwrap_or_default();
                if !matches!(
                    parent_style.visibility,
                    VisibilityValue::Hidden | VisibilityValue::Collapse
                ) {
                    self.paint_anonymous_text_item(box_node, abs_x, abs_y, &parent_style, doc, node_id, Some(styles));
                }
            }
            false
        } else if let Some(node_id) = box_node.node_id
            && let Some(style) = styles.get(&node_id)
        {
            let hidden = matches!(style.visibility, VisibilityValue::Hidden | VisibilityValue::Collapse);
            // R2251/R4058 content-visibility:hidden 直属文本/替换内容跳过——R5265 起
            // 随内容相位（4/4b/5/5b3）一并移入 paint_inline_content_phase。

            // empty-cells:hide — 空表格单元格不绘制背景和边框
            let skip_empty_cell = matches!(style.empty_cells, zero_style_system::EmptyCellsComputedValue::Hide)
                && box_node.children.is_empty()
                && matches!(style.border_collapse, zero_style_system::BorderCollapseValue::Separate);
            // 的 border/padding/margin 无视觉效果，但 background 仍然应用。
            // Layout 层 zero_box_model() 已归零 border/padding/margin（阻止边框绘制），
            // paint 层需跳过 box-shadow 和 outline 等依赖盒模型的装饰效果。
            let is_table_internal = matches!(
                style.display,
                DisplayValue::TableRowGroup
                    | DisplayValue::TableHeaderGroup
                    | DisplayValue::TableFooterGroup
                    | DisplayValue::TableRow
            );

            // R5265：collapse cell 带相位间插（CSS2.1 App E / Blink kCollapsedTableBorders）。
            // band_driver：本节点是驱动 cell——deco 相位的带置位（子树分派处 sweep A →
            // 带补发射 → 内容相位 → sweep B）；content_sweep/deco_sweep：本节点处于
            // sweep 访间（B 抑制装饰、A 不绘内容）。
            let band_driver =
                self.collapse_cell_phase.is_none() && collapse_phase::is_collapse_band_cell(box_node, style);
            let content_sweep = self.collapse_cell_phase == Some(collapse_phase::CollapseCellPhase::ContentSweep);
            let deco_sweep = self.collapse_cell_phase == Some(collapse_phase::CollapseCellPhase::DecoSweep);

            if !hidden && !skip_empty_cell && !content_sweep {
                // R109 §9.2.1.1：被拆分的 inline 父盒自身不绘制盒装饰（背景/边框/阴影）——
                // 其 border/background 已下放到匿名块片段（带 fragment_node_ids），由片段
                // 收缩到文本宽后绘制。父盒只作为结构包裹，绘制装饰会画全宽（错）。
                let skip_split_inline_deco = box_node.is_r109_split && box_node.fragment_node_ids.is_none();
                // R3848：`display: contents` 元素无 principal box（CSS Display 3 §2.3）——
                // 其背景/边框/阴影永不绘制。命中场景：R3848 虚拟匿名块（tree 侧 text-only
                // contents 的承接盒，装饰已在 taffy 样式清零，但 paint 走 ComputedStyle——
                // 如 first-letter-002 的 span{display:contents;background-color:red} 旧把
                // 红底画满虚拟盒宽）。树中(contents 装饰盒)已由 R3846/R3845 展开消除，此为
                // 虚拟盒 + 未来路径的统一规范守卫。
                let skip_contents_deco = matches!(style.display, DisplayValue::Contents);

                // -1. backdrop-filter（对元素背后内容应用滤镜，在自身绘制之前）
                if !is_table_internal {
                    self.apply_backdrop_filter(box_node, abs_x, abs_y, style);
                }

                // R3851：`filter: drop-shadow()` 投影（Filter Effects §5.3）——drop-shadow 语义 =
                // 源 alpha 轮廓经 offset 平移、blur 模糊、flood-color 着色后合成在源**之下**。
                // CPU 滤镜管线（FilterPrimitive 帧缓冲后处理）无法把阴影插到已绘制元素之下，
                // 故在元素绘制前发射 ShadowPrimitive（轮廓近似 = border-box 矩形；复用 box-shadow
                // 的三遍 box-blur 高斯近似渲染器 cpu/shadow.rs render_shadow）。solid-box 家族
                //（filters-drop-shadow-* 等 WPT 断言阴影覆盖偏移区）此近似与 spec 一致；文本/
                // 图片轮廓的 alpha 级精确建模为后续深化。filter 列表中的 DropShadow 项仍保留
                //（CPU apply_filter 对其 no-op，无双绘）。多个 drop-shadow 按列表序逐个发射。
                if !is_table_internal && !skip_split_inline_deco && !skip_contents_deco {
                    self.paint_drop_shadow(box_node, abs_x, abs_y, style);
                }

                // 0. box-shadow（位于背景之下）。R4143：table-internal（row/rowgroup）
                // 同样绘制——CSS Backgrounds §7.1 box-shadow applies to all elements，
                // box-shadow-table-row-display 直接语义（chromium 绘制行阴影）。
                if !skip_split_inline_deco && !skip_contents_deco {
                    self.paint_box_shadow(box_node, abs_x, abs_y, style, ShadowPhase::BeforeBackground);
                }

                // 1. 背景色填充（行组/行仍可渲染背景）
                // R639：仅跨多行 inline（height>1.5×fs）+ 有文本 + 非定位 的 background 改由
                // paint_text 按行片段绘制，box-level 抑制。单行/空/定位 inline 保留 box-level。
                let inline_fs_px = match style.font_size {
                    LengthValue::Px(s) => s as f32,
                    _ => 16.0,
                };
                // R3937：replaced 元素豁免 R639 抑制（同 paint_node_in_rect 处注释——
                // svg/canvas 等无行片段语义，抑制即背景丢失）。
                let is_replaced_elem2 = doc.is_some_and(|d| {
                    d.get(node_id).is_some_and(|n| {
                        matches!(
                            &n.kind,
                            NodeKind::Element(e)
                                if matches!(
                                    e.local_name(),
                                    "img" | "canvas" | "video" | "embed" | "object" | "applet"
                                        | "iframe" | "svg"
                                )
                        )
                    })
                });
                let skip_inline_box_bg = !is_replaced_elem2
                    && matches!(style.display, DisplayValue::Inline)
                    && style.background_color != ColorValue::Transparent
                    && !box_node.is_absolute
                    && !box_node.is_fixed
                    // R4297：多行判据用**内容域**（与 paint_node_in_rect 同口径——R4297 行位
                    // 同步把 inline 盒重写为 border-box（h 含垂直 padding/border），h 不再是
                    // 行数代理；单行 padded span 误抑制会丢 box-level bg）。与 inline_heights
                    // （同轮改存 content 域）联动，两路恰一者生效。
                    // R5296：多行判据升级同 paint_node 臂（自身 line-height 入阈，见彼注释）。
                    && box_node.content_height
                        > inline_fs_px.max(if self.inline_bg_ml_gate_enabled {
                            let own_lh = match &style.line_height {
                                LineHeightValue::Normal => inline_fs_px * 1.2,
                                LineHeightValue::Number(n) => inline_fs_px * (*n as f32),
                                LineHeightValue::Length(l) => {
                                    zero_style_system::computed::resolve_length(
                                        l,
                                        inline_fs_px as f64,
                                        None,
                                        None,
                                    ) as f32
                                }
                            };
                            own_lh.max(
                                box_node
                                    .text_node_line_heights
                                    .values()
                                    .copied()
                                    .fold(0.0_f32, f32::max),
                            )
                        } else {
                            0.0
                        }) * 1.5
                    && doc.is_some_and(|d| {
                        // R5088：bg 抑制门改判**直接文本子**——wrapper inline（无直接文本）
                        // 非 fragment owner，per-fragment 臂不为其发背景，box-level bg 是
                        // 唯一施画者，不抑制（配合 text.rs wrapper 链补录 + R5086 splice
                        // 前移，背景与后代字形次序正确）。kill-switch 同 inline_wrapper_bg。
                        if self.inline_wrapper_bg_enabled
                            && !in_ruby_subtree(d, node_id)
                        {
                            // ruby 豁免：ZW ruby 专属多行片段模型下 box-level bg 抑制旧判据
                            // 自洽（rb-display-001 族 A/B 实证），维持旧路径。
                            text::has_direct_text_child(d, node_id)
                        } else {
                            text::has_direct_paintable_text(d, node_id, Some(styles))
                        }
                    });
                // R4332：多行 inline 的 box-level **边框**抑制——union 矩形（跨行片段的
                // 陈旧单矩形）画出一个环绕所有行的整框（左/右竖边贯穿全部行），与
                // chromium per-fragment 语义（左竖边仅首片段、右竖边仅末片段）相悖；
                // 改由 paint_text R1442 块逐片段描绘。门 = bg 门去 bg 色条件（有边框即抑制）。
                let skip_inline_box_border = !is_replaced_elem2
                    && matches!(style.display, DisplayValue::Inline)
                    && matches!(
                        style.box_decoration_break,
                        zero_style_system::property::types::BoxDecorationBreakValue::Slice
                    )
                    && !box_node.is_absolute
                    && !box_node.is_fixed
                    // R4332/R5296：与背景门同一 line-height 阈值。流内 inline 的
                    // text_node_line_heights 为空时，1.5×fs 会把 line-height>1.5 的单行
                    // 盒误判多行，底边框既不走 box-level 也不走 fragment。
                    // https://www.w3.org/TR/CSS22/visuren.html#inline-boxes
                    && box_node.content_height
                        > inline_fs_px.max(if self.inline_bg_ml_gate_enabled {
                            let own_lh = match &style.line_height {
                                LineHeightValue::Normal => inline_fs_px * 1.2,
                                LineHeightValue::Number(n) => inline_fs_px * (*n as f32),
                                LineHeightValue::Length(l) => {
                                    zero_style_system::computed::resolve_length(
                                        l,
                                        inline_fs_px as f64,
                                        None,
                                        None,
                                    ) as f32
                                }
                            };
                            own_lh.max(
                                box_node
                                    .text_node_line_heights
                                    .values()
                                    .copied()
                                    .fold(0.0_f32, f32::max),
                            )
                        } else {
                            0.0
                        }) * 1.5
                    && doc.is_some_and(|d| text::has_direct_paintable_text(d, node_id, Some(styles)));
                // R5171：单行 inline box-level 装饰改按内容区锚定 border-box（同
                // paint_node_in_rect——box-level 未抑制时是唯一施画者；多行无记录值、
                // 定位盒不参与，保持树几何）。
                let inline_ca = self.inline_ca_paint_override(box_node, style, abs_y);
                let (deco_box, deco_abs_y) = inline_ca.as_ref().map_or((box_node, abs_y), |(b, y)| (b, *y));
                // R4519（R1473 step-2 slice ①）：bordered nested-spanner wrapper 的区域×列
                // fragment 分段装饰（layout 侧 apply_bordered_region_fragments 预计算）。
                // 非空时取代整盒 bg/box-shadow/bg-image/border 绘制——按 spanner 区域
                // 分片：首区域 top+left+right、末区域 left+right+bottom（spanner 相邻边
                // skip，CSS Multicol §6.1 + css-break §4），段间透容器 bg。
                // R5575：segs 空表不等于未接管——count==1 区域分段路径（R4520）在
                // spanner 前后区域内容全零时 segs 为空（零可见装饰），但整盒 bg/border
                // 仍须抑制（multicol-span-float-004 红条实证）。layout 侧以
                // `is_nested_spanner_deco_segmented` 标记模型接管，与 segs 数量解耦。
                let spanner_segs_active =
                    !box_node.nested_spanner_box_segs.is_empty() || box_node.is_nested_spanner_deco_segmented;
                if spanner_segs_active {
                    self.paint_nested_spanner_segments(box_node, abs_x, abs_y, style);
                }
                // R4525/R4549：clip:text + 恒色 bg → bg fill 抑制（bg 色改由子树字形
                // 承载，见 bg_clip_text_color push）。
                let bg_clip_text_solid =
                    text::bg_clip_text_solid_color(style, &self.image_solid_colors, self.document_url.as_deref())
                        .is_some();
                // R5268（css-backgrounds-4 §background-clip:text 逐层 clip）：混合 clip
                // 页（如 text,border-box）的 bg **色**按末层 clip 绘制（R4528）——末层非
                // Text 时色矩形照常铺盒并作为字形混合 backdrop；末层 Text（含单层页）
                // 与整盒抑制等价。kill-switch `ZW_BG_CLIP_TEXT_PER_LAYER=0` 回退整盒抑制。
                // env::var 仅在恒色激活页读取（R5267 口径：kill-switch 读在激活门后）。
                let (bg_clip_text_suppress_color, bg_clip_text_suppress_image) = if bg_clip_text_solid {
                    let per_layer = std::env::var("ZW_BG_CLIP_TEXT_PER_LAYER").as_deref() != Ok("0");
                    let color_clip_is_text =
                        matches!(style.background_clip.last(), Some(BackgroundClipComputedValue::Text));
                    (
                        bg_clip_text_solid && (!per_layer || color_clip_is_text),
                        bg_clip_text_solid && !per_layer,
                    )
                } else {
                    (false, false)
                };
                // meter/progress appearance:none → UA track chrome（bg/border/value 条）
                // 整体不施画（css-ui-4 native look；driving R1670 appearance-none 族）。
                let track_chrome_off = widget_track_chrome_suppressed(style, box_node, doc);
                if style.background_color != ColorValue::Transparent
                    && !skip_split_inline_deco
                    && !skip_inline_box_bg
                    && !skip_contents_deco
                    && !spanner_segs_active
                    && !bg_clip_text_suppress_color
                    && !track_chrome_off
                {
                    // R5086：行内盒且 render_fragment 已记录字形前位点 → 背景发射后把
                    // draw_order 段移动到字形之前（css2.1 附录 E：行内背景先于文本）。
                    // 几何保持 box-level border-box 口径（R4297），仅调 z 序。
                    let r5086_bg_pos =
                        if self.inline_bg_z_order_enabled && matches!(style.display, DisplayValue::Inline) {
                            box_node.node_id.and_then(|id| self.pending_inline_bg_pos.remove(&id))
                        } else {
                            None
                        };
                    match r5086_bg_pos {
                        Some(pos) => {
                            let draw_before = self.primitives.draw_order.len();
                            self.paint_background(deco_box, abs_x, deco_abs_y, style, styles);
                            let end = self.primitives.draw_order.len();
                            if pos < draw_before && end > draw_before {
                                // rotate_right 把 [draw_before..end) 段移到 [pos..end) 前端。
                                self.primitives.draw_order[pos..].rotate_right(end - draw_before);
                            }
                        }
                        None => self.paint_background(deco_box, abs_x, deco_abs_y, style, styles),
                    }
                }

                // 1a-2. box-shadow inset 相位（R4137，CSS Backgrounds 附录 E：inset 阴影
                // 绘于背景之上、内容之下——旧实现与 outset 同绘于背景前，不透明背景下
                // inset 恒不可见，box-shadow-invalid-001 的 green inset 被红背景盖死）。
                if !skip_split_inline_deco && !skip_contents_deco && !spanner_segs_active {
                    self.paint_box_shadow(box_node, abs_x, abs_y, style, ShadowPhase::AfterBackground);
                }

                // 1b. 背景图片（行组/行仍可渲染背景图片）
                // R4549：clip:text 恒色激活时同步抑制（v1 激活必无 image 层故无需此门；
                // 恒色 image 层的色已由字形承载，全盒 image 绘制会盖掉字形裁剪语义）。
                // R5268：逐层模式放行到 paint_background_image 内按层抑制（Text 层跳过、
                // 非 Text 层照常）；整盒抑制模式（kill-switch）保持调用方拦截。
                if !skip_split_inline_deco
                    && !skip_contents_deco
                    && !spanner_segs_active
                    && !bg_clip_text_suppress_image
                {
                    // R5184（css-borders-4 §7.5.3）：border-shape 活跃时背景图像层裁剪到
                    // 形状背景多边形（stroke = 路径、fill = 内形状，≡ R4534 背景色语义）
                    // ——collapsed/负尺寸形状（inset(100px)、circle(0%)）须把渐变等图像
                    // 层一并裁没（border-shape-collapsed-shape-clips-background）。等价域
                    // （stroke inset(0 round R)）按 border-radius 元素行为不加形状窗。
                    //（paint_node_in_rect 脏矩形路径同窗。）
                    // R5185：border-area 层裁到带环（§2.1 环带 = 描边带）而非填充多边形。
                    let shape_bg_poly = if crate::paint::helpers::border_shape_round_inset_equivalent_radii(
                        style, box_node,
                    )
                    .is_none()
                    {
                        super::helpers::border_shape_bg_image_clip_polygon(style, box_node, abs_x, abs_y)
                    } else {
                        None
                    };
                    let bg_image_counts = PrimitiveCounts::snapshot(&self.primitives);
                    // R2063：attachment:fixed → 视口锚定平铺、裁剪到元素盒；否则元素盒锚定。
                    if style
                        .background_attachment
                        .iter()
                        .any(|a| matches!(a, BackgroundAttachmentComputedValue::Fixed))
                    {
                        self.paint_background_image_fixed(box_node, abs_x, abs_y, style);
                    } else {
                        self.paint_background_image(box_node, abs_x, abs_y, style);
                    }
                    if let Some(polygon) = shape_bg_poly {
                        super::helpers::clip_all_primitives_to_polygon(
                            &mut self.primitives,
                            &bg_image_counts,
                            &polygon,
                        );
                    }
                }

                // 2. 边框填充（zero_box_model 已归零，但保留防护检查）
                // R4332：多行 inline（skip_inline_box_border）改由 paint_text per-fragment 描绘。
                // R5265：collapse 驱动 cell 的带在此置位，由子树分派处 sweep A 之后补发射
                //（带 = 「后代块背景 < 带 < inline 内容」相位间插，CSS2 App E）。
                // R5335（CSS2 §9.2.1.1）：block-in-inline 切片域——inline 盒子树含
                // 匿名块片段盒（自身非 R109 split 宿主，即间接含块级后代的 inline，
                // 如 insert-009/010 的 outer span）时，box-level 全边 border 会画成
                // 贯穿全部块的连续竖带；抑制盒级绘制，改按 slice 描绘（left 仅首
                // slice / right 仅末 slice / 上下带每 slice，见 border.rs 绘制函数）。
                // R5353：R5336 域（kill-switch 开）放行 is_r109_split 壳走 slice 带——
                // 壳盒级 border 被 skip_split_inline_deco 抑制（R5335 防贯穿竖带），
                // 但 nosplit-ref 对应段壳的带 = 盒级 border 外锚（insert-010 REF 顶带
                // 5–7 实证），TEST 壳带改经 slice 机制逐段外锚补齐（带位 = 段区间外
                // 侧，与 REF 各段盒级带同位）。collect 对无片段盒子树返 None——老
                // R109 多行壳（无片段盒）保持抑制语义不变。kill-switch off 时壳维持
                // 旧抑制（彼时片段盒盒级 border bt=3 照画，无双画）。
                static R5336_SLICE_BAND_ON: std::sync::LazyLock<bool> =
                    std::sync::LazyLock::new(|| std::env::var("ZW_R109_SLICE_VFRAME_OVERFLOW").as_deref() != Ok("0"));
                let r5335_block_slices = if matches!(style.display, DisplayValue::Inline)
                    && (*R5336_SLICE_BAND_ON || !box_node.is_r109_split)
                    && !box_node.is_absolute
                    && !box_node.is_fixed
                    && !box_node.is_replaced
                {
                    // R5353：宿主层 cy 基座 = box fields + ComputedStyle 缺口（R5336
                    // 竖框清零后补齐原始头部偏移，R4297 同源口径）。
                    let (bleed_top, _) = super::helpers::inline_box_vertical_bleed(style, box_node);
                    border::collect_block_in_inline_slices(
                        box_node,
                        box_node.padding_top + box_node.border_top + bleed_top,
                    )
                } else {
                    None
                };
                if let Some(slices) = r5335_block_slices.as_ref() {
                    self.paint_block_in_inline_slice_borders(box_node, abs_x, abs_y, style, slices);
                }
                if r5335_block_slices.is_none()
                    && !skip_split_inline_deco
                    && !skip_inline_box_border
                    && !spanner_segs_active
                    && !band_driver
                    && !track_chrome_off
                    && (box_node.border_top > 0.0
                        || box_node.border_right > 0.0
                        || box_node.border_bottom > 0.0
                        || box_node.border_left > 0.0
                        // R5186：border-shape 活跃即进入（同 paint_node_in_rect 门）。
                        || super::helpers::border_shape_border_path_active(style))
                {
                    let fieldset_legend = doc.and_then(|doc| {
                        let node = doc.get(node_id)?;
                        let zero_dom::NodeKind::Element(element) = &node.kind else {
                            return None;
                        };
                        if element.local_name() != "fieldset" {
                            return None;
                        }
                        let (content_x, content_y) = child_content_origin(box_node, abs_x, abs_y);
                        find_legend_layout(box_node, doc, content_x, content_y)
                    });
                    if let Some((legend_x, legend_width, legend_height)) = fieldset_legend {
                        self.paint_fieldset_borders(
                            box_node,
                            abs_x,
                            abs_y,
                            style,
                            doc,
                            legend_x,
                            legend_width,
                            legend_height,
                        );
                    } else if matches!(style.border_image_source, BorderImageSourceComputedValue::None) {
                        // R3909：border-image-source 非 none 时按 css-backgrounds-3 §6.1
                        // 「applied instead of the border-style」替换常规边框绘制——
                        // border-style 边框不再画出（此前 border 从图像条带下方露出，
                        // driving: border-image-outset-003 黑框 + border-image-006 红框）。
                        // R5171：inline 单行内容区锚定面（deco_box/deco_abs_y）。
                        self.paint_borders(deco_box, abs_x, deco_abs_y, style, doc);
                    }
                }

                // 2b. Border-image 绘制（替换或覆盖常规边框）
                if !skip_split_inline_deco {
                    self.paint_border_image(box_node, abs_x, abs_y, style);
                }

                // 2c. Column-rule 绘制（多列之间的分隔线）
                self.paint_column_rules(box_node, abs_x, abs_y, style);

                // 2c'. R5573：嵌套 multicol 碎片化盒 clone 装饰（border-bottom 逐行克隆）
                self.paint_multicol_clone_border_bottom(box_node, abs_x, abs_y, style);

                // 2c''. flex/grid gap decorations（css-gaps-1 §gap-rules，R5598 位点修正）
                // ——容器装饰层（背景/边框后、全部内容前）：规则条垫 item 半透明
                // 背景之下（033 ref z-index:-1 混色定谳——此前 6b 子树后位点把条
                // 画在纯色顶层，1.08% 全为 alpha 0.2 blend 差）；multicol 2c 列分
                // 隔线同层口径。规则间相对序不变（先 row 后 column，列条仍居上）。
                // R5599：规则条属内容域——滚动容器随 scroll_offsets 平移（与子树
                // 同链，gap_rules.rs 内消费）并按 R793 裁到 padding box
                //（css-overflow-3 §11.1.1；034/035 实证 130px 窗装 320px 内容）。
                let gap_rule_counts = PrimitiveCounts::snapshot(&self.primitives);
                self.paint_gap_rules(box_node, abs_x, abs_y, style, styles);
                self.clip_overflow_children(box_node, styles, abs_x, abs_y, doc, &gap_rule_counts);

                // 3. Outline 绘制（位于 border 外侧）
                self.paint_outline(box_node, abs_x, abs_y, style);

                // 3b. clip-path 视觉指示器（仅用于未实现的非矩形形状）
                // 注意：inset() 已在下方应用实际裁剪，此处仅绘制其他形状的指示线
                if !matches!(
                    style.clip_path,
                    ClipPathComputedValue::None | ClipPathComputedValue::Inset { .. }
                ) {
                    self.paint_clip_path(box_node, abs_x, abs_y, style);
                }
            }

            // R792：装饰（bg/border/outline/clip-path 指示/backdrop-filter/shadow）已绘制完毕；
            // 此后（list marker/img/content/自身文本/列背景/子节点）纳入 overflow 裁剪范围。
            counts_before_children = PrimitiveCounts::snapshot(&self.primitives);

            // R5265：sweep A 访间——装饰已在此前 deco 段发射，此处沿 plain-block
            // in-flow 链下探后即返回（文本/内容/计数器/positioned flush 全部留给
            // sweep B）。置于 update_counters 之前，维持「早返无作用域压栈」单一
            // 出口不变量；sweep A 无文本发射，bg-clip:text 染色栈不触（push 在
            // 返回点之后）。swept 盒 overflow 恒 Visible（sweep 分类门）→ 子偏移
            // 无 scroll 平移项。
            if deco_sweep {
                let in_flow = collapse_phase::collapse_sweep_in_flow(
                    box_node,
                    styles,
                    paint_as_multicol,
                    defer_abspos,
                    transform_phase_defer,
                    flex_grid_z_defer,
                    self.flex_neg_z_parent_gate(box_node, styles),
                );
                let (offset_x, offset_y) = child_content_origin(box_node, abs_x, abs_y);
                self.paint_collapse_deco_sweep_children(box_node, styles, offset_x, offset_y, doc, &in_flow);
                return;
            }

            if bg_clip_text_active {
                // R4549：push 恒色合成值（color + image 层叠）而非裸 bg color——
                // gradient(green,green) 层在 red bg 上时字形应承载 green（顶层覆盖语义）。
                if let Some(c) =
                    text::bg_clip_text_solid_color(style, &self.image_solid_colors, self.document_url.as_deref())
                {
                    self.bg_clip_text_color.push(c);
                }
            }
            // 列表标记和文本始终绘制（不受 empty-cells 影响）。
            // R5265：collapse 驱动 cell 的内容相位重定位到带补发射之后（band_driver）；
            // sweep A 访间已在上方早返。本体移入 paint_inline_content_phase
            //（驱动补发射与原位两处共用）。
            if !band_driver {
                self.paint_inline_content_phase(box_node, abs_x, abs_y, style, styles, doc);
            }

            hidden
        } else {
            false
        };

        // 6. 递归绘制子节点（子节点偏移 = 父 padding + border，扣除 scroll）
        // visibility: hidden 不阻止子节点绘制，子节点可以覆盖为 visible
        let (child_offset_x, child_offset_y) = child_content_origin(box_node, abs_x, abs_y);
        // R5428：root-scroller 面（is_root_scroller/root_scroll_clamped 前置于收藏点，
        // 见上方）——根元素即 viewport 滚动容器（css-overflow-3 §2.2/§2.3 根元素可滚
        // 溢出传播至 viewport，根盒自身 overflow 门不适用）；canvas 即视口窗，子树整
        // 体平移 = 文档在视口窗内滚动，画布背景（传播面）保持视口锚定。
        let root_scroll = if is_root_scroller { self.viewport_scroll } else { None };
        // R4353：脚本化滚动（scrollTop/scrollLeft）平移链抽为 [`scroll_paint_delta`]
        //（R5599：gap rule 发射同链消费，装饰与内容位移不分叉；R5365 反向轴钳制
        // 与 scrollTop 过冲钳制同在 helper 内）。
        let scroll_entry = box_node
            .node_id
            .and_then(|id| self.scroll_offsets.get(&id))
            .copied()
            .or(root_scroll);
        let (scroll_dx, scroll_dy) = scroll_paint_delta(
            box_node,
            styles,
            scroll_entry,
            is_root_scroller,
            self.viewport_w,
            self.viewport_h,
        );
        let (child_offset_x, child_offset_y) = (child_offset_x - scroll_dx, child_offset_y - scroll_dy);

        // 5b. CSS 计数器处理（在子节点绘制前，按 reset → set → increment 顺序）。
        // 记录本元素 reset 的计数器名 → 子树绘制结束后弹出其作用域（CSS2 §12.4.1），
        // 使嵌套同名计数器（含 counters()）作用域正确隔离。
        let counter_reset_names: Vec<String> = if let Some(node_id) = box_node.node_id
            && let Some(style) = styles.get(&node_id)
        {
            let names = style.counter_reset.iter().map(|a| a.name.clone()).collect();
            self.update_counters(style);
            names
        } else {
            Vec::new()
        };

        // CSS Tables §17.5.3 列背景：<col>/<colgroup> 的 background-color 在单元格之下、
        // 按列跨满表格高度绘制（几何由 layout 层 collect_table_col_backgrounds 写入）。
        if !is_hidden {
            self.paint_table_col_backgrounds(box_node, abs_x, abs_y, styles);
        }

        // CSS §11.1.1：overflow 仅裁剪 CB 为本元素或其后代的 positioned 后代。
        // 当 overflow 元素自身**非 positioned** 时，其 abspos 后代的 CB 必为祖先
        //（或中间有 positioned 后代）。常见情形（overflow 元素非 positioned、
        // abspos 与 overflow 之间无 positioned 元素）下，abspos 的 CB 在 overflow 之上，
        // 不应被本 overflow 裁剪。ZeroWeb 原先把 abspos 当普通子元素绘制被误裁。
        // 此处对「非 positioned 的 overflow 元素」把 abspos/fixed 子元素移到 overflow
        // 裁剪之后绘制（positioned overflow 元素保持原行为，避免 z-order 回归）。
        // R5024：pseudo-SC（z-index:auto positioned）的负 z 后代已在装饰绘制前 flush
        //（见上方 neg_z_early_flushed）；真实 SC 与根 scope 此处按 App E step 2 保持原序。
        // R3922：flush 晚于中间层 overflow 裁剪步骤，收集项携带的裁剪矩形在此补裁
        //（CSS §11.1.1 relative/sticky 后代 CB = overflow 元素；R1080 multicol 同款模式）。
        if is_scope && !neg_z_early_flushed {
            let mut neg_z: Vec<&DeferredPositioned> =
                collected_positioned.iter().filter(|i| i.node.z_index < 0).collect();
            neg_z.sort_by_key(|i| i.node.z_index);
            for item in &neg_z {
                let off_x = item.abs_x - item.node.x;
                let off_y = item.abs_y - item.node.y;
                let counts_before_item = PrimitiveCounts::snapshot(&self.primitives);
                self.paint_node(item.node, styles, off_x, off_y, doc, false);
                if let Some(clip) = item.clip_rect {
                    super::helpers::clip_all_primitives_to_rect(&mut self.primitives, &counts_before_item, &clip);
                    if let Some(radii) = item.clip_radii {
                        super::helpers::clip_fills_to_rounded_rect(
                            &mut self.primitives,
                            &counts_before_item,
                            &clip,
                            radii,
                        );
                    }
                }
            }
        }

        // steps 3/4/5：in-flow / float（仅非 positioned 子元素；positioned 由 scope flush 处理）
        // R57（M3）：canvas 元素受支持时 fallback 内容不渲染（HTML §4.8.10——canvas 内容
        // 仅在不支持 canvas 的 UA 显示；Chromium 不绘 fallback，oracle A/B 实证）。跳过
        // canvas 子盒绘制（fallback 文本曾叠绘在画布位图上）。
        let is_canvas_box = box_node
            .node_id
            .and_then(|id| doc.and_then(|d| d.get(id)))
            .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name() == "canvas"));
        let in_flow = collapse_phase::collapse_sweep_in_flow(
            box_node,
            styles,
            paint_as_multicol,
            defer_abspos,
            transform_phase_defer,
            flex_grid_z_defer,
            self.flex_neg_z_parent_gate(box_node, styles),
        );
        // R5420：floats 延迟领地＝本 scope 收集生效（floats_scope_collect）或处于外层
        // scope 的主循环递归领地（floats_defer_active）。领地内 in_flow 滤除收集器同判
        // floats（collect ≡ 排除镜像）——主循环与两条 collapse sweep 循环共用此表，
        // sweep 内 floats 同样交 scope flush，旧径不再就地施绘（防 double-paint）。
        // multicol 片段领地不入（multicol_fragment_depth > 0：cso 片段内容无收集器
        // 可达——scope collect 对 multicol cso 子整支跳过，排除即盒永久丢失，R5176
        // 同型）。
        let floats_defer_on = (floats_scope_collect || self.floats_defer_active) && self.multicol_fragment_depth == 0;
        let in_flow = if floats_defer_on {
            in_flow
                .into_iter()
                .filter(|&idx| !r5420_float_deferred(&box_node.children[idx], transform_phase_defer, styles))
                .collect::<Vec<_>>()
        } else {
            in_flow
        };
        // R5265（CSS2.1 App E / Blink kCollapsedTableBorders）：collapse cell 带相位间插
        //（band_cell 判定已前置到 collects 段，见上）。
        if band_cell {
            let sweep_a_counts = PrimitiveCounts::snapshot(&self.primitives);
            self.paint_collapse_deco_sweep_children(box_node, styles, child_offset_x, child_offset_y, doc, &in_flow);
            // sweep A 属 R792 内容域（后代装饰），按 R793 同款裁到 padding box。
            self.clip_overflow_children(box_node, styles, abs_x, abs_y, doc, &sweep_a_counts);
            if let Some(band_style) = box_node.node_id.and_then(|id| styles.get(&id)) {
                // TableCell 非 inline：deco 锚 = 树盒（R5171 inline_ca 恒 None）。
                self.paint_borders(box_node, abs_x, abs_y, band_style, doc);
                self.paint_inline_content_phase(box_node, abs_x, abs_y, band_style, styles, doc);
            }
            // R792 基线重置：带（格外展）不属 padding-box 裁剪域，sweep B 单独入窗；
            // 此后 clip_path/effects 窗口与既有 deco 相位覆盖面一致。
            counts_before_children = PrimitiveCounts::snapshot(&self.primitives);
            self.paint_collapse_content_sweep_children(box_node, styles, child_offset_x, child_offset_y, doc, &in_flow);
        } else if self.collapse_cell_phase == Some(collapse_phase::CollapseCellPhase::ContentSweep) {
            self.paint_collapse_content_sweep_children(box_node, styles, child_offset_x, child_offset_y, doc, &in_flow);
        } else {
            // R5420：floats 延迟领地内 float 子已从 in_flow 滤除（见上），由本 scope
            // 或最近收集 scope 的 flush 按 App E step 4 全局树序统一施绘。本 scope
            // 收集生效时主循环递归领地置位（子层 in_flow 滤除同判展开），返回前恢复
            //——后续 flush（positioned/neg-z/transform 项均为 scope，自管其域内
            // floats）与祖先领地语义不受污染。
            let prev_floats_defer = self.floats_defer_active;
            let prev_float_insert = self.float_insert_active;
            let has_deferred_floats = floats_scope_collect && !collected_floats.is_empty();
            if floats_scope_collect {
                self.floats_defer_active = true;
                if has_deferred_floats {
                    // R5472：激活边沿（prev=false→true）清空目标位表——内层 scope
                    // （prev 已 true）不清，外层记录保留至外层 flush。
                    if !prev_float_insert {
                        self.float_pre_ink_pos.clear();
                    }
                    self.float_insert_active = true;
                }
            }
            for child_idx in &in_flow {
                if is_canvas_box {
                    continue;
                }
                let child = &box_node.children[*child_idx];
                self.paint_node(child, styles, child_offset_x, child_offset_y, doc, false);
            }
            self.floats_defer_active = prev_floats_defer;

            // R5420：floats flush（App E step 4，全局树序；位置＝in-flow 块之后、
            // step 6 positioned 之前）。clip 链随收集项补裁（R3922/R5391 同款，
            // floats 为 in-flow 系内容恒受路径 overflow 裁剪）。收集项为普通 float
            //（非 scope）——施绘期间复位领地旗，其子树（含嵌套 float）随递归
            // paint_node 既有 DFS 旧序自绘，不被误滤到本 flush 之外。
            if floats_scope_collect {
                let flush_start = self.primitives.draw_order.len();
                // R5472：各 float 段的 draw_order 起止（施绘前快照，tree order 升序）。
                let mut item_ranges: Vec<(usize, usize)> = Vec::with_capacity(collected_floats.len());
                for item in &collected_floats {
                    let off_x = item.abs_x - item.node.x;
                    let off_y = item.abs_y - item.node.y;
                    let counts_before_item = PrimitiveCounts::snapshot(&self.primitives);
                    let range_start = self.primitives.draw_order.len();
                    let prev_item_floats_defer = self.floats_defer_active;
                    let prev_item_insert = self.float_insert_active;
                    self.floats_defer_active = false;
                    self.float_insert_active = false;
                    self.paint_node(item.node, styles, off_x, off_y, doc, false);
                    self.float_insert_active = prev_item_insert;
                    self.floats_defer_active = prev_item_floats_defer;
                    item_ranges.push((range_start, self.primitives.draw_order.len()));
                    if let Some(clip) = item.clip_rect {
                        super::helpers::clip_all_primitives_to_rect(&mut self.primitives, &counts_before_item, &clip);
                        if let Some(radii) = item.clip_radii {
                            super::helpers::clip_fills_to_rounded_rect(
                                &mut self.primitives,
                                &counts_before_item,
                                &clip,
                                radii,
                            );
                        }
                    }
                }
                self.float_insert_active = prev_float_insert;
                // R5472（CSS2 App E step4 < step5）：各 float 段重排到窗 (宿主 pre-ink
                // 位, flush) 内首个墨位——float 绘于窗内块装饰之上（step4 > step3）、
                // 首墨之下（step5 > step4）；无记录宿主（匿名盒/非下降路径）留 flush
                // 原位（旧行为）。R5472b 语义门：首墨位之后到 flush 仍有块级装饰
                // op（Fill/…/Shadow＝step3 bg 在墨后 DFS 发射，stack-floats-001
                // inline 墨后随 inline 内块 bg 型）时窗序不可单点插入，该 float 放弃
                // splice 留 flush 原位。不可移动项的段在重建时按 tree order 回填
                // flush 位（v1 曾丢弃——漏绘）。单遍重建：原 op 按序输出、扫到目标位
                // 插入该宿主名下 float 段（tree order），flush 位回填不可移动段
                // ——float 间与跨块树序不变（R5420 驱动案 overhanging-float-paint-
                // order 语义保留）。guard：影响域 [min_target..end) 含状态性/位置性
                // 破坏 op（BlendMode 标记之后入 blend 源缓冲、Transform/Clip 对已绘
                // 内容位置性后处理、Filter 作用于已绘区域）或存在 animation scope
                //（draw_order 半开区间按 paint 期索引绑定）时整体放弃保持旧序。op
                // 身份（桶+索引）不变，typed Vec 与既有 clip 重写按身份寻址
                //（clip.rs position+pop-tail）不受重排影响。
                let targets: Vec<Option<usize>> = collected_floats
                    .iter()
                    .map(|item| {
                        item.container
                            .and_then(|id| self.float_pre_ink_pos.get(&id).copied())
                            .filter(|&host_pos| host_pos <= flush_start)
                            .and_then(|host_pos| {
                                let window = &self.primitives.draw_order[host_pos..flush_start];
                                let glyph = window
                                    .iter()
                                    .position(|op| matches!(op, DrawOp::Glyph(_)))
                                    .map(|g| host_pos + g)
                                    .unwrap_or(host_pos);
                                // 语义门：首墨位之后不得再有块级装饰 op——有则放弃。
                                let deco_after_ink = self.primitives.draw_order[glyph..flush_start].iter().any(|op| {
                                    matches!(
                                        op,
                                        DrawOp::Fill(_)
                                            | DrawOp::RoundedRect(_)
                                            | DrawOp::PathFill(_)
                                            | DrawOp::PathStroke(_)
                                            | DrawOp::Stroke(_)
                                            | DrawOp::Gradient(_)
                                            | DrawOp::Image(_)
                                            | DrawOp::Shadow(_)
                                    )
                                });
                                (!deco_after_ink).then_some(glyph)
                            })
                    })
                    .collect();
                let movable: Vec<usize> = targets
                    .iter()
                    .enumerate()
                    .filter_map(|(i, t)| t.filter(|&p| p <= flush_start).map(|_| i))
                    .collect();
                if has_deferred_floats && floats_app_e_insert_enabled() && !movable.is_empty() {
                    let end = self.primitives.draw_order.len();
                    let min_target = movable.iter().map(|&i| targets[i].unwrap()).min().unwrap();
                    if flush_start < end
                        && splice_range_state_safe(
                            &self.primitives.draw_order,
                            min_target,
                            end,
                            !self.animation_scopes.is_empty(),
                        )
                    {
                        // 目标位 → float 段索引组（tree order；同宿主多 float 保序）。
                        let mut by_target: Vec<(usize, Vec<usize>)> = Vec::new();
                        for &i in &movable {
                            let t = targets[i].unwrap();
                            match by_target.last_mut() {
                                Some((lt, idxs)) if *lt == t => idxs.push(i),
                                _ => by_target.push((t, vec![i])),
                            }
                        }
                        let old = &self.primitives.draw_order[..end];
                        let mut rebuilt: Vec<DrawOp> = Vec::with_capacity(end);
                        let mut seg_iter = by_target.iter().peekable();
                        for (pos, op) in old.iter().enumerate() {
                            while let Some((t, idxs)) = seg_iter.peek()
                                && *t == pos
                            {
                                for &i in idxs {
                                    let (s, e) = item_ranges[i];
                                    rebuilt.extend_from_slice(&old[s..e]);
                                }
                                seg_iter.next();
                            }
                            if pos < flush_start {
                                rebuilt.push(*op);
                            }
                        }
                        // R5472b：放弃 splice 的项按 tree order 回填 flush 位——
                        // flush 段已被跳过，不回填即漏绘。
                        let mut is_movable = vec![false; collected_floats.len()];
                        for &i in &movable {
                            is_movable[i] = true;
                        }
                        for (i, (s, e)) in item_ranges.iter().enumerate() {
                            if !is_movable[i] {
                                rebuilt.extend_from_slice(&old[*s..*e]);
                            }
                        }
                        self.primitives.draw_order = rebuilt;
                    }
                }
            }
        }

        // step 6：z-index:auto/0（positioned-auto + z:0 SC），tree order（z_index==0，无需排序）
        if is_scope {
            for item in collected_positioned.iter().filter(|i| i.node.z_index == 0) {
                let off_x = item.abs_x - item.node.x;
                let off_y = item.abs_y - item.node.y;
                // R3922：收集项携带的 overflow 裁剪矩形在此补裁（CSS §11.1.1）
                let counts_before_item = PrimitiveCounts::snapshot(&self.primitives);
                self.paint_node(item.node, styles, off_x, off_y, doc, false);
                if let Some(clip) = item.clip_rect {
                    super::helpers::clip_all_primitives_to_rect(&mut self.primitives, &counts_before_item, &clip);
                    if let Some(radii) = item.clip_radii {
                        super::helpers::clip_fills_to_rounded_rect(
                            &mut self.primitives,
                            &counts_before_item,
                            &clip,
                            radii,
                        );
                    }
                }
            }
        }

        // step 7：正 z-index SC（z_index 升序：低 z 先绘、高 z 后绘居上；等 z 保 tree order）。
        // 与 R503 per-node `(key, z_index)` 升序一致；CSS Appendix E step 7 高 z 居上 = 后绘。
        if is_scope {
            let mut pos_z: Vec<&DeferredPositioned> =
                collected_positioned.iter().filter(|i| i.node.z_index > 0).collect();
            pos_z.sort_by_key(|i| i.node.z_index);
            for item in &pos_z {
                let off_x = item.abs_x - item.node.x;
                let off_y = item.abs_y - item.node.y;
                // R3922：收集项携带的 overflow 裁剪矩形在此补裁（CSS §11.1.1）
                let counts_before_item = PrimitiveCounts::snapshot(&self.primitives);
                self.paint_node(item.node, styles, off_x, off_y, doc, false);
                if let Some(clip) = item.clip_rect {
                    super::helpers::clip_all_primitives_to_rect(&mut self.primitives, &counts_before_item, &clip);
                    if let Some(radii) = item.clip_radii {
                        super::helpers::clip_fills_to_rounded_rect(
                            &mut self.primitives,
                            &counts_before_item,
                            &clip,
                            radii,
                        );
                    }
                }
            }
        }

        // 多列子元素按列区域渲染。
        // 每个子元素在分配到的列位置渲染，裁剪到「列宽度 + 右半间隙」范围，
        // 允许内容延伸到列间隙但不进入相邻列。
        // 对于 column breaking 的子元素（多个片段），每个片段额外裁剪到列高。
        // R1352：paint_as_multicol 覆盖 nested-spanner wrapper（is_nested_spanner_wrapper）。
        // R4519（R1473 step-2 slice ①）：bordered nested-spanner wrapper 的子元素改由
        // layout 预计算的 fragment 表驱动（区域×列 cell 语义：逐条目 paint 位置 + cell
        // 裁剪）——通用 cso 循环的 content-band 裁剪语义与区域 cell 模型不兼容
        //（006：cell 含 margin/border 带，col 顶可在盒顶上方）。表空走原路径。
        // R5176：multicol 片段领地——cso 片段循环 / nested-spanner 片段循环期间变换子
        // 保持 in-flow 片段绘制：scope collect 对 multicol 的 cso 子整支跳过（片段内容
        // 无收集器可达），主循环若排除则盒永久丢失。领地内 transform_phase_defer 已在
        // collect/主循环构造时按 depth==0 判定为 false，此处深度仅保证嵌套 paint_node
        // 递归（R4506 wrapper 整体绘制等）同口径。
        let prev_multicol_fragment_depth = self.multicol_fragment_depth;
        self.multicol_fragment_depth += 1;
        if !box_node.nested_spanner_child_frags.is_empty() {
            for frag in &box_node.nested_spanner_child_frags {
                let Some(child) = box_node.children.get(frag.child_idx) else {
                    continue;
                };
                let counts_before_frag = PrimitiveCounts::snapshot(&self.primitives);
                self.paint_node(
                    child,
                    styles,
                    abs_x + frag.paint_x - child.x,
                    abs_y + frag.paint_y - child.y,
                    doc,
                    false,
                );
                let clip_rect = Rect::new(abs_x + frag.clip_x, abs_y + frag.clip_y, frag.clip_w, frag.clip_h);
                super::helpers::clip_all_primitives_to_rect(&mut self.primitives, &counts_before_frag, &clip_rect);
            }
        } else if paint_as_multicol {
            let content_x = abs_x + box_node.border_left + box_node.padding_left;
            let content_y = abs_y + box_node.border_top + box_node.padding_top;

            // 获取列间距用于扩展裁剪区域
            // 优先使用 layout 层存储的 column_gap，回退到从 column_span_offsets 推算
            let gap = if box_node.column_gap > 0.0 {
                box_node.column_gap
            } else {
                box_node
                    .children
                    .iter()
                    .find_map(|c| {
                        if c.column_span_offsets.len() >= 2 {
                            let (first_x, _, _, first_w, _, _) = c.column_span_offsets[0];
                            let (second_x, _, _, _, _, _) = c.column_span_offsets[1];
                            Some(second_x - first_x - first_w)
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0.0)
            };

            // R5139：整个列循环期间恒抑制列流映射 OOF 施绘——片段重绘位（k>0 带片段
            // 位移、溢出行/溢出列被跳过）均非映射项归属；其唯一施绘位是循环后的容器级
            // flush（nesting==0 时），见循环尾注释。
            let prev_mapped_oof_suppress = self.suppress_mapped_oof;
            self.suppress_mapped_oof = true;
            for child in &box_node.children {
                if child.column_span_offsets.is_empty() {
                    continue;
                }

                // R4506：nested-spanner wrapper（R1341/R4504）自管内部列布局——其子树
                // 横跨容器全宽（内部 spanner 全宽插入、块级子按列分片）。容器层若按自身
                // cso 列分片窗口逐片段重绘整棵 wrapper 子树（004a：article cso=2 → 双绘
                // + 列窗口切掉跨列内容），与 wrapper 内部 R1352 绘制叠加冲突。改单次
                // 整体绘制（clip = 容器内容盒，由上层 overflow/容器裁剪兜底）。
                if child.is_nested_spanner_wrapper {
                    let counts_before_wrapper = PrimitiveCounts::snapshot(&self.primitives);
                    self.paint_node(child, styles, content_x + child.x, content_y + child.y, doc, false);
                    let full_clip = Rect::new(
                        content_x,
                        content_y,
                        box_node.content_width,
                        box_node.content_height.max(0.0) + 1000.0,
                    );
                    super::helpers::clip_all_primitives_to_rect(
                        &mut self.primitives,
                        &counts_before_wrapper,
                        &full_clip,
                    );
                    continue;
                }

                let is_breaking = child.column_span_offsets.len() > 1;

                for &(frag_x, frag_y, col_x, col_w, col_top, col_h) in child.column_span_offsets.iter() {
                    let frag_abs_x = content_x + frag_x;
                    let frag_abs_y = content_y + frag_y;

                    // 裁剪区域：列宽 + 右半间隙，允许内容延伸到间隙
                    // R1039：breaking 子元素裁剪到 fragment slice 垂直范围 [col_top, col_top+col_h]，
                    // 而非容器全高——修 balance-breaking/multi-row 片段全高覆盖 spanner/邻区
                    //（span-all-children-height-002 block1 全 200px 覆盖 spanner）。
                    // col_top 是片段在列内的起始 y（容器内容相对），col_h 是 slice 高。
                    // R5135：嵌套 multicol 子（自身碎片化上下文，非 breaking = 单片段整放）
                    // 横向裁剪放宽——chromium headless 实测（2026-10-15，probeI/011）：列内容
                    // 溢出可见至最外层容器内容右缘，列宽裁剪会截断溢出几何（011 绿方残半）。
                    // breaking 嵌套子（multirow cap 路径，R4522/R4523 校准）维持原裁剪。
                    // R5144：非 breaking 平铺子自身宽超列宽（显式/百分比宽溢出）同样右溢
                    // 可见至容器内容右缘（css-multicol-1 列盒不裁剪、overflow:visible；
                    // columnfill-auto-max-height-003 width:200% 子应覆盖 col1——列宽裁剪
                    // 使 col1 残红）。breaking 子维持原裁剪（片段横向越列会重复覆盖邻列
                    // 内容，002 系 corpus 校准）。嵌套语境分支优先级保持最高（R5144 首版
                    // 曾置于其后，011 的 400% 子在嵌套绘制内被钳容器右缘残红）。
                    let nested_mc_child = child.is_multicol && !is_breaking;
                    let overflow_wide_child = !is_breaking && child.width > col_w + 0.5;
                    // R5579：spanner 容器判定（text_multicol.rs spanner 识别谓词同款）——
                    // 仅含 spanner 的容器，其非 breaking 单片段子的子树横向放到容器内容
                    // 右缘（css-multicol-1 列盒不裁剪、overflow:visible）：窄子宽后代
                    //（span-all-014：C 被 position narrow 到列宽、内 G width:100px 右溢
                    // 半列）不再被列宽钳断。无 spanner 容器维持列宽裁剪——balance-grid-
                    // container 实证该裁剪 load-bearing（无碎片化能力的网格子整宽画进
                    // 列 1，靠列宽截断仅现 track1 才与 ref 对齐），不可无差别解钳。
                    let container_has_spanner = !is_breaking
                        && box_node.children.iter().any(|c| {
                            if c.is_absolute
                                || c.is_fixed
                                || c.is_nested_spanner_wrapper
                                || !c.column_span_offsets.is_empty()
                            {
                                return false;
                            }
                            // R5579：直接 spanner 全宽。
                            if c.width >= box_node.content_width - 1.0 {
                                return true;
                            }
                            // R5580：扁平化 padded wrapper——wrapper 本身收窄到列宽
                            //（pre-fragment，span-all-013：B w50），其内 spanner 子
                            // 仍全宽（S w100）：次级全宽子同样开启解钳。无全宽后代
                            // 的窄子维持列宽裁剪（balance-grid-container 裁剪
                            // load-bearing 语义不变）。
                            c.children.iter().any(|g| {
                                !g.is_absolute
                                    && !g.is_fixed
                                    && g.column_span_offsets.is_empty()
                                    && g.width >= box_node.content_width - 1.0
                            })
                        });
                    let clip_w = if self.mc_paint_nesting > 0 {
                        // 嵌套语境（外层嵌套 mc 子树内部）：横向不裁剪，外边界由发起
                        // 嵌套绘制的外层片段 clip 兜底。
                        box_node.content_width + 100_000.0
                    } else if nested_mc_child || overflow_wide_child || container_has_spanner {
                        (box_node.content_width - col_x).max(col_w + gap / 2.0)
                    } else {
                        col_w + gap / 2.0
                    };
                    // R4515：零空间 fragmentainer（容器 content_height≈0，如 004b-ref
                    // article3：container h:0 唯一子 → 全区域零预算）——子树不可见。
                    // 仅容器整体零空间时跳过；有空间的 fragmentainer 里 0 高盒（如 012 的
                    // h:0 div + 绿块）的 overflow 子树照常绘（chromium overflow:visible）。
                    // R5150（CSS Containment 1 §3.1）：contain:size 子豁免——其内容仍照常
                    // 排版与绘制（monolithic 整体溢出零高 fragmentainer 可见），仅尺寸按
                    // 无内容计（contain-size-monolithic-001：chromium test 页 0 高容器下方
                    // overflow 绘 4 行文本；ref 页同位同形）。普通子（无内容溢出语义）维持
                    // R4515 跳过。
                    // R5151（css-multicol-1 §abspos-position / css-position-3）：跳过仅豁免
                    // in-flow 子树——positioned 后代不参与碎片化，照常 flush
                    //（contain-size-monolithic-002：0 高 #container 内 abs 绿块 chromium
                    // 全绘制、无列裁剪；probe 实证无 contain 同样丢块，域为 R4515×R1080
                    // 交互非 containment）。kill-switch ZW_MC_ZEROH_OOF_FLUSH=0 回旧行为。
                    // 0 高盒 in-flow 内容本无预算可绘，R4515 意图不受影响。
                    if !is_breaking && col_h < 0.5 && box_node.content_height < 0.5 && !child.has_size_containment {
                        if std::env::var("ZW_MC_ZEROH_OOF_FLUSH").as_deref() != Ok("0") {
                            let mut local_positioned: Vec<DeferredPositioned> = Vec::new();
                            // R5176：multicol 片段领地内 transform_phase=false（同上——
                            // 领地主循环不排除变换子，收集即双绘）。
                            collect_positioned_descendants(
                                child,
                                frag_abs_x,
                                frag_abs_y,
                                styles,
                                &mut local_positioned,
                                doc,
                                false,
                                false,
                                &self.scroll_offsets,
                                self.viewport_w,
                                self.viewport_h,
                            );
                            self.flush_fragment_local_positioned(
                                &local_positioned,
                                child,
                                frag_abs_x,
                                frag_abs_y,
                                styles,
                                doc,
                            );
                        }
                        continue;
                    }
                    let (clip_y, clip_h) = if is_breaking {
                        // R5573（css-break-3 §4.1 break-decoration）：clone 盒每个片段的
                        // 装饰延伸到 fragmentainer 满高（背景到克隆带顶、带在片段底缘），
                        // 末尾部分片的 visual_height（盒剩余高，004：75）会裁掉带与背景
                        // 延展（ref 窗 3 bg 至 100＋带 100..125）——clone 碎片子的片段窗
                        // 加宽到 slice（fragmentainer 高）∩ 容器余高。
                        let child_clone_slice = child
                            .multicol_extent_hints
                            .as_ref()
                            .filter(|h| h.fragment_slice > 0.5)
                            .filter(|_| {
                                child.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                                    matches!(
                                        s.box_decoration_break,
                                        zero_style_system::BoxDecorationBreakValue::Clone
                                    )
                                })
                            })
                            .map(|h| h.fragment_slice);
                        let container_h = box_node.content_height;
                        if box_node.column_wrap_rows {
                            // R5584（css-multicol-2 #cwr）：wrap 行模型——行溢出容器盒
                            // 可见（overflow:visible 默认；column-height-003/004 行 2/3
                            // 绘于容器下方，chromium 不裁不跳），不得按 inline 溢出模型
                            // 跳行/交容器余高；仍裁片到自身 slice [col_top, col_top+col_h]
                            //（R1039 的 spanner 覆盖防护语义保留），clone 装饰延展取
                            // slice 满高。
                            let effective_h = match child_clone_slice {
                                Some(slice) => col_h.max(slice).max(1.0),
                                None => col_h.max(1.0),
                            };
                            (content_y + col_top, effective_h)
                        } else {
                            // R1039：breaking 片段裁到 slice [col_top, col_top+col_h] ∩ 容器
                            // [0, content_height]。col_top >= 容器高 = overflow row（multi-row 溢出
                            // 容器），chromium 裁剪 multicol 列溢出（002 block2 row1 y[220-260]
                            // CHR white 不显示），跳过该片段。
                            if col_top >= container_h {
                                continue;
                            }
                            let effective_h = match child_clone_slice {
                                Some(slice) => col_h.max(slice).min(container_h - col_top).max(1.0),
                                None => col_h.min(container_h - col_top).max(1.0),
                            };
                            (content_y + col_top, effective_h)
                        }
                    } else {
                        // 非 breaking 子元素不裁剪高度（保留原行为）
                        (content_y, box_node.content_height + 1000.0)
                    };
                    let clip_rect = Rect::new(content_x + col_x, clip_y, clip_w, clip_h);

                    let counts_before_frag = PrimitiveCounts::snapshot(&self.primitives);

                    let frag_offset_x = frag_abs_x - child.x;
                    let frag_offset_y = frag_abs_y - child.y;
                    // R5135：嵌套 multicol 子树绘制期间抬升嵌套深度——子树内部 cso 循环
                    // 由此识别嵌套语境（横向不裁剪）。仅非 breaking 嵌套子（multirow
                    // cap 切片子维持原语境，见上）。
                    if nested_mc_child {
                        self.mc_paint_nesting += 1;
                    }
                    // R5597（css-gaps-1 §gap-rules）：碎片化子的片段重绘照常发射 flex
                    // gap rule——几何由本循环列窗 clip_rect 兜底（条随片段分列，与 ref
                    // 一致，frag-006 实证）；mc_flow_clip 窗在此清空，窗仅保留给未碎片
                    // 化整盒语境（026 的空 cso flex——容器级 flush 位施绘，窗仍在）。
                    // R5599：清窗仅 flex 子维持——grid 子的 rule 几何须按片段重聚类
                    //（片段首行 gap 抑制/subgrid 打断语义，css-gaps-1 §fragmentation
                    // 未支持域），全盒聚类经列窗 clip 只会画错（subgrid-frag-006/
                    // 007/011/021 实证 1.2-1.4%）；grid 子保留列窗即走 gap_rules.rs
                    // 既有 mc_flow_clip 门整组不画，回落基线。嵌套 flex 子不受影响
                    //（窗门只在自己 display 为 flex/grid 时消费，flex 孙随 grid 子
                    // 一并保守不画，css-gaps-1 §fragmentation FIXME 挂账）。
                    let child_is_grid = child
                        .node_id
                        .and_then(|id| styles.get(&id))
                        .is_some_and(|s| matches!(s.display, DisplayValue::Grid | DisplayValue::InlineGrid));
                    let prev_frag_mc_clip = self.mc_flow_clip;
                    let prev_frag_repaint = self.mc_frag_repaint;
                    if !child_is_grid {
                        self.mc_flow_clip = None;
                        // R5603：片段重绘语境标定——flex 列表 pattern 保守门（frag-023）。
                        self.mc_frag_repaint = true;
                    }
                    self.paint_node(child, styles, frag_offset_x, frag_offset_y, doc, false);
                    self.mc_flow_clip = prev_frag_mc_clip;
                    self.mc_frag_repaint = prev_frag_repaint;
                    if nested_mc_child {
                        self.mc_paint_nesting -= 1;
                    }

                    // R1080：flush 列子元素的 positioned 后代（本地，带 clip context）——
                    // collect_positioned_descendants 对 multicol 列子元素 skip 交本循环，
                    // 逻辑见 flush_fragment_local_positioned（R5151 提取共用，含 R3922
                    // 逐项裁剪与 R1080 child_clip 兜底、R5139 映射项分流）。
                    let mut local_positioned: Vec<DeferredPositioned> = Vec::new();
                    // R5176：multicol 片段领地内 transform_phase=false（同上）。
                    collect_positioned_descendants(
                        child,
                        frag_abs_x,
                        frag_abs_y,
                        styles,
                        &mut local_positioned,
                        doc,
                        false,
                        false,
                        &self.scroll_offsets,
                        self.viewport_w,
                        self.viewport_h,
                    );
                    self.flush_fragment_local_positioned(&local_positioned, child, frag_abs_x, frag_abs_y, styles, doc);

                    super::helpers::clip_all_primitives_to_rect(&mut self.primitives, &counts_before_frag, &clip_rect);

                    // R5137：嵌套 multicol 语境中 absolute 后代超出 fragmentainer 底部时
                    // 向后续列续切（css-position-3 §abspos-breaking + css-break 碎片续耗；
                    // chromium nested-032 headless 实测 2026-10-15：abspos 400 高按
                    // 「外层片段 × 内层列」切 4 片 25×100——每外层片段内内层 col0/col1
                    // 各一片，纵向续耗 abspos 后续段，铺满 100×100；ZW 基线仅绘内层
                    // col0 位 2/4 片，col1 位红底泄漏）。续片 = 同一 flush 几何右移
                    // k×列距、纵向 −k×fragmentainer 高取后续 slice（top:0 起点下与 spec
                    // 逐段一致；非零起点近似，FIXME），先按项自身携带裁剪（随位移平移）
                    // 再裁到目标列窗口。gate：①本容器自身是外层 multicol 的片段子
                    //（column_span_offsets 非空）——顶层 multicol 容器不入，顶层 OOF×
                    // multicol 为域③独立挂账，不扩面；②仅 absolute（relative/sticky 属
                    // 常规流不碎片化，fixed 包含块为 viewport 不碎片化）；③项起点在本
                    // fragmentainer 内且底部越界（未溢出不复制）；④目标列不越容器内容
                    // 右缘（溢出列不入）。置于 fragment clip（上行）之后：续片 x 落在源
                    // 列窗口之外，须自带目标窗口裁剪，仍受外层片段 clip 兜底（纵向）。
                    // R5139：续片重绘均为「附加列」位，恒抑制列流映射 OOF（其不碎片化）。
                    self.suppress_mapped_oof = true;
                    if !box_node.column_span_offsets.is_empty() && col_w > 0.0 {
                        let pitch = col_w + gap;
                        let n_cols = ((box_node.content_width + gap) / pitch).round().max(1.0) as usize;
                        for item in &local_positioned {
                            // R5139：映射 OOF（CB 在 multicol 之外）不碎片化，不参与续切。
                            if subtree_has_mapped_oof(item.node) {
                                continue;
                            }
                            if !item.node.is_absolute {
                                continue;
                            }
                            let item_top_rel = item.abs_y - frag_abs_y;
                            if item_top_rel >= box_node.content_height
                                || item_top_rel + item.node.height <= box_node.content_height
                            {
                                continue;
                            }
                            for k in 1..n_cols {
                                let dest_col_x = col_x + k as f32 * pitch;
                                if dest_col_x + col_w > box_node.content_width + 0.5 {
                                    break;
                                }
                                let dy = -(k as f32 * box_node.content_height);
                                if item_top_rel + dy >= box_node.content_height {
                                    break;
                                }
                                let dx = k as f32 * pitch;
                                let counts_before_copy = PrimitiveCounts::snapshot(&self.primitives);
                                self.paint_node(
                                    item.node,
                                    styles,
                                    item.abs_x - item.node.x + dx,
                                    item.abs_y - item.node.y + dy,
                                    doc,
                                    false,
                                );
                                if let Some(clip) = item.clip_rect {
                                    let translated = Rect::new(
                                        clip.origin.x + dx,
                                        clip.origin.y + dy,
                                        clip.size.width,
                                        clip.size.height,
                                    );
                                    super::helpers::clip_all_primitives_to_rect(
                                        &mut self.primitives,
                                        &counts_before_copy,
                                        &translated,
                                    );
                                    // 半径平移不变（R5255）。
                                    if let Some(radii) = item.clip_radii {
                                        super::helpers::clip_fills_to_rounded_rect(
                                            &mut self.primitives,
                                            &counts_before_copy,
                                            &translated,
                                            radii,
                                        );
                                    }
                                }
                                let dest_window = Rect::new(content_x + dest_col_x, clip_y, col_w + gap / 2.0, clip_h);
                                super::helpers::clip_all_primitives_to_rect(
                                    &mut self.primitives,
                                    &counts_before_copy,
                                    &dest_window,
                                );
                            }
                        }
                    }
                }
            }

            // R5139：容器级映射 OOF 唯一施绘位。片段循环期间恒抑制（映射项 CB 在容器
            // 外，不参与碎片复制；片段重绘位 k>0 带位移、溢出行/列整段跳过——fixed-in-
            // nested-multicol-with-transform-container 实证：内层 multicol 4 片段全落
            // 溢出行被 R1039 跳过，片段内 flush 永不触发）。此处按**未位移**主片段位
            // （child.x/y）统一施绘一次：布局期列流映射已把坐标改写为容器相对最终位，
            // 未位移链组合即落映射位。nesting>0（R5135 嵌套语境）不施绘——内层产物
            // 会被外层片段窗口/裁剪截掉，统一由最外层容器在本处施绘。
            // 置于片段循环后、容器 overflow 裁剪（R793）之前，与既有片段 flush 同语境
            // （映射项 CB 在容器外，overflow 裁剪语义上不适用；corpus 容器均无 overflow）。
            self.suppress_mapped_oof = prev_mapped_oof_suppress;
            if self.mc_paint_nesting == 0 {
                let mut mapped_items: Vec<DeferredPositioned> = Vec::new();
                collect_mapped_oof_in_multicol(box_node, content_x, content_y, styles, &mut mapped_items, doc);
                for item in &mapped_items {
                    let off_x = item.abs_x - item.node.x;
                    let off_y = item.abs_y - item.node.y;
                    let counts_before_item = PrimitiveCounts::snapshot(&self.primitives);
                    self.paint_node(item.node, styles, off_x, off_y, doc, false);
                    if let Some(clip) = item.clip_rect {
                        super::helpers::clip_all_primitives_to_rect(&mut self.primitives, &counts_before_item, &clip);
                    }
                }
            }
        }

        self.multicol_fragment_depth = prev_multicol_fragment_depth;

        // 如果需要裁剪，将子节点产生的图元裁剪到 padding box 范围内（CSS §11.1.1，见 R793）
        // R4501：multicol spanner 区域平衡片段**不建立自身裁剪**——片段盒宽 = 列宽（40px），
        // 其 paint_text 多列分支把行绘制到容器各列 x（横跨容器全宽）；片段若继承宿主
        // overflow:hidden 并按自身 40px 盒裁剪，列 1..N 全被切掉（multicol-span-all-002：
        // 容器 overflow:hidden 时区域内容只剩 col 0）。语义：overflow 属主是宿主容器
        // （其 padding-box 裁剪在上层 paint_node 已应用，仍覆盖区域全部列位）。
        // R5265：裁剪本体抽为 clip_overflow_children（collapse 驱动 cell 的 sweep A
        // 段同属 R792 内容域，需同款 padding-box 裁剪），本处调用语义不变。
        self.clip_overflow_children(box_node, styles, abs_x, abs_y, doc, &counts_before_children);

        // R5384（css-ui-4 §5.2.3 行尾 caret 溢出可见）：偏移落在片段文本末尾的插入
        // caret 在 paint_text 内暂存（见 pending_ce_caret_eol 注释），此处——本盒
        // overflow 裁剪之后、子元素绘制之前——发射（逃逸宿主自身裁剪，仍受外层
        // 祖先裁剪；caret-eol-001..004 依赖）。消费即清。
        if let Some((rect, color)) = self.pending_ce_caret_eol.take() {
            self.primitives.add_fill(rect, color);
        }

        // 非 positioned overflow 元素：abspos/fixed 子元素移到裁剪之后绘制，
        // 使其 CB 为祖先时不被本 overflow 误裁（CSS §11.1.1）。
        if defer_abspos {
            for child_idx in
                ordered_child_indices(&box_node.children, false, |child| child.is_absolute || child.is_fixed)
            {
                let child = &box_node.children[child_idx];
                self.paint_node(child, styles, child_offset_x, child_offset_y, doc, false);
            }
        }

        // clip-path: inset() — 实际裁剪（对元素及其所有子元素的图元应用矩形裁剪）
        if let Some(node_id) = box_node.node_id
            && let Some(style) = styles.get(&node_id)
        {
            match &style.clip_path {
                ClipPathComputedValue::Inset {
                    top,
                    right,
                    bottom,
                    left,
                    ..
                } => {
                    let w = box_node.width;
                    let h = box_node.height;
                    // R2365：em/rem/百分比按 border-box 解析（top/bottom→height、left/right→width）。
                    let fs = resolve_paint_font_size(&style.font_size);
                    let t = super::helpers::resolve_inset_length(top, h, fs);
                    let r = super::helpers::resolve_inset_length(right, w, fs);
                    let b = super::helpers::resolve_inset_length(bottom, h, fs);
                    let l = super::helpers::resolve_inset_length(left, w, fs);
                    let clip_rect = Rect::new(abs_x + l, abs_y + t, w - l - r, h - t - b);
                    super::helpers::clip_all_primitives_to_rect(&mut self.primitives, &counts_before, &clip_rect);
                }
                ClipPathComputedValue::Circle { radius, position } => {
                    let w = box_node.width;
                    let h = box_node.height;
                    // R2366：em/rem/百分比按 border-box 解析。
                    // 圆心 position：x%→width、y%→height（CSS basic-shape <position>）。
                    let fs = resolve_paint_font_size(&style.font_size);
                    let cx = position
                        .as_ref()
                        .map(|(x, _)| super::helpers::resolve_inset_length(x, w, fs))
                        .unwrap_or(w / 2.0);
                    let cy = position
                        .as_ref()
                        .map(|(_, y)| super::helpers::resolve_inset_length(y, h, fs))
                        .unwrap_or(h / 2.0);
                    // 圆半径 %：相对 sqrt(w²+h²)/√2（CSS basic-shape circle）。
                    let diag = (w * w + h * h).sqrt() / std::f32::consts::SQRT_2;
                    let r = match radius {
                        zero_style_system::ClipPathRadius::Length(l) => {
                            super::helpers::resolve_inset_length(l, diag, fs)
                        }
                        zero_style_system::ClipPathRadius::ClosestSide => cx.min(w - cx).min(cy.min(h - cy)),
                        zero_style_system::ClipPathRadius::FarthestSide => cx.max(w - cx).max(cy.max(h - cy)),
                        zero_style_system::ClipPathRadius::ClosestCorner => ((w - cx).hypot(h - cy))
                            .max(cx.hypot(cy))
                            .max(cx.hypot(h - cy))
                            .max((w - cx).hypot(cy)),
                        zero_style_system::ClipPathRadius::FarthestCorner => ((w - cx).hypot(h - cy))
                            .max(cx.hypot(cy))
                            .max(cx.hypot(h - cy))
                            .max((w - cx).hypot(cy)),
                    };
                    let polygon = circle_to_polygon(abs_x + cx, abs_y + cy, r, 24);
                    super::helpers::clip_all_primitives_to_polygon(&mut self.primitives, &counts_before, &polygon);
                }
                ClipPathComputedValue::Ellipse { rx, ry, position } => {
                    let w = box_node.width;
                    let h = box_node.height;
                    // R2366：rx%→width、ry%→height；position x%→width、y%→height。
                    let fs = resolve_paint_font_size(&style.font_size);
                    let rx_v = match rx {
                        zero_style_system::ClipPathRadius::Length(l) => super::helpers::resolve_inset_length(l, w, fs),
                        _ => w / 2.0,
                    };
                    let ry_v = match ry {
                        zero_style_system::ClipPathRadius::Length(l) => super::helpers::resolve_inset_length(l, h, fs),
                        _ => h / 2.0,
                    };
                    let cx = position
                        .as_ref()
                        .map(|(x, _)| super::helpers::resolve_inset_length(x, w, fs))
                        .unwrap_or(w / 2.0);
                    let cy = position
                        .as_ref()
                        .map(|(_, y)| super::helpers::resolve_inset_length(y, h, fs))
                        .unwrap_or(h / 2.0);
                    let polygon = ellipse_to_polygon(abs_x + cx, abs_y + cy, rx_v, ry_v, 24);
                    super::helpers::clip_all_primitives_to_polygon(&mut self.primitives, &counts_before, &polygon);
                }
                ClipPathComputedValue::Polygon { points, .. } => {
                    // R2366：顶点 x%→width、y%→height（CSS basic-shape polygon）。
                    let w = box_node.width;
                    let h = box_node.height;
                    let fs = resolve_paint_font_size(&style.font_size);
                    let polygon: Vec<(f32, f32)> = points
                        .iter()
                        .map(|(x, y)| {
                            (
                                abs_x + super::helpers::resolve_inset_length(x, w, fs),
                                abs_y + super::helpers::resolve_inset_length(y, h, fs),
                            )
                        })
                        .collect();
                    // R4248/R4541：覆盖填充改写 + v2 条带裁剪统一入口（与 border-shape
                    // overflow 裁剪共用，逻辑在 helpers::clip_with_polygon_rewrite）。
                    super::helpers::clip_with_polygon_rewrite(&mut self.primitives, &counts_before, &polygon);
                }
                _ => {}
            }
        }

        // CSS clip: rect() — 仅对绝对定位元素生效的矩形裁剪
        if box_node.is_absolute
            && let Some(node_id) = box_node.node_id
            && let Some(style) = styles.get(&node_id)
            && let zero_css_parser::values::ClipRectValue::Rect(top, right, bottom, left) = &style.clip
        {
            let fs = resolve_paint_font_size(&style.font_size);
            // R3924：rect() 的 `auto` 因侧而异（CSS2 §11.1.2）——top/left = 0，
            // right/bottom = 边框盒对应边（LayoutBox width/height 即 border-box 尺寸）。
            // 旧解析期把 auto 折叠成 0，rect(15px, auto, auto, 15px) 得负宽高裁剪区，
            // 元素图元全灭（background-origin with_position ref 页 img 消失根因）。
            let t = resolve_clip_rect_side(top, fs, 0.0);
            let r = resolve_clip_rect_side(right, fs, box_node.width);
            let b = resolve_clip_rect_side(bottom, fs, box_node.height);
            let l = resolve_clip_rect_side(left, fs, 0.0);
            // clip: rect() 坐标相对于元素的边框盒
            let clip_rect = Rect::new(abs_x + l, abs_y + t, r - l, b - t);
            super::helpers::clip_all_primitives_to_rect(&mut self.primitives, &counts_before, &clip_rect);
        }

        // CSS filter — 对元素及其子元素产生的图元应用滤镜效果
        if let Some(node_id) = box_node.node_id
            && let Some(style) = styles.get(&node_id)
        {
            // R4283 slice 3：isolate 子树旁路绘制期间，根节点自身的 FilterPrimitive
            // 不发射（链步骤由 pipeline 按声明序统一应用，防离屏双应用）。
            if self.isolate_root_suppressed != Some(node_id) {
                self.apply_filter(box_node, abs_x, abs_y, style);
            }
            // R4273：filter: url(#id) 引用 SVG <filter> 的常量输出链（feFlood /
            // 常量 feColorMatrix）——引用元素可为 hidden/空盒（filter 输出替换元素
            // 渲染，visibility-hidden/empty-element-with-filter 族语义）。
            if style.filter.iter().any(|f| matches!(f, FilterComputedValue::Url(_)))
                && let Some(doc) = doc
            {
                self.apply_svg_reference_filter(doc, box_node, abs_x, abs_y, style, styles, &counts_before);
            }
        }

        // `appearance` 是元素真实渲染，不是调试指示器；reftest/product-smoke 也必须绘制。
        // R5259：须在 per-node 效果窗口（下方 transform/opacity/mask/blend 按
        // [counts_before, now] 差集应用）**之内**发射——旧位置在窗口之后，transform
        // translate 路径（R3901 图元级平移）只平移窗口内图元，widget 的边框环/accent
        // glyph 留在原位而 UA 背景随移（transform-input-017：input widget 半移半留）。
        // 置于 children/positioned flush 之后保持既有盖序；焦点环（同窗口后发射）
        // 待 focus+transform 判例再评估（FIXME）。
        if let Some(node_id) = box_node.node_id
            && let Some(style) = styles.get(&node_id)
            && !matches!(
                style.appearance,
                AppearanceComputedValue::None
                    | AppearanceComputedValue::Meter
                    | AppearanceComputedValue::ProgressBar
                    | AppearanceComputedValue::Listbox
                    | AppearanceComputedValue::Menulist
            )
        {
            // R5304：Auto 不再在 dispatch 层跳过——auto 须按元素解析为原生 widget
            //（appearance-auto-ref：作者 auto 覆盖 UA sheet 后 radio/checkbox/button
            // 仍原生绘制）；非 widget 元素在 paint_appearance 内解析回 auto 早退。
            self.paint_appearance(box_node, abs_x, abs_y, style, doc);
        }

        // CSS transform — 为含 rotate/scale/skew 的元素生成 TransformPrimitive
        if let Some(node_id) = box_node.node_id
            && let Some(style) = styles.get(&node_id)
        {
            // R4104（CSS Transforms 1 §transform-box svg 豁免）：inline `<svg>` 子树内的
            // 元素跳过 html transform 通路——R3938 位图路径（collect_css_transforms →
            // apply_css_transforms_to_source）已在序列化源内按 SVG 语义（transform-box
            // 参考框、viewBox 用户单位坐标系）消费同一 CSS transform 声明；此处再生成
            // TransformPrimitive / 图元级平移即双重消费（svgbox-initial：path 的
            // rotate(90deg) 位图内已生效，外层 TransformPrimitive ty=-100 再把整张位图
            // 后处理平移 → 黑块 y 偏 -100）。svg 子树 transform 语义由位图路径全权处理
            //（与 R3937 style-attr 覆盖语义一致）。doc=None（bench 等无文档路径）不豁免，
            // 保持既有行为。
            let in_svg = doc.is_some_and(|d| in_svg_subtree(d, node_id));
            if !in_svg {
                // R5006（CSS Transforms 1 §transform-rendering + css-backgrounds-3 #root-background
                // 传播语义）：子树零可见图元（自身背景/边框/内容均空）时跳过 TransformPrimitive
                // 发射。raster 侧 apply_transform_post 是「rect 内清白 + 反向采样」的全场景像素
                // 后处理——空内容变换的本征渲染结果 = 无可见变化（isolating renderer 语义），
                // 但清白步骤会把 rect 内已绘制的画布背景（css-backgrounds 传播背景，绘制于主
                // 遍之前）连同祖先/兄弟内容一并抹除，再把画布背景像素当变换源重排
                //（transform-background-006/007/008：root/body transform × 画布传播背景 →
                // 50.58%/28.47% 红；空子树跳过后画布背景原样保留 = chromium 行为）。
                // 例外：backdrop-filter 空盒——从「背后内容」取样的滤镜本身是可见输出
                //（filter-effects-2 §BackdropFilterProperty），变换必须照常发射
                //（backdrop-filter-transform 族：rotate(30deg) 盒的反演区域须随盒旋转）。
                // FilterPrimitive/BlendModePrimitive 不在 PrimitiveCounts 快照内，另以
                // filters/blend_modes 计数覆盖子树内的 backdrop-filter 后代
                //（backdrop-filter-scale-transform：父 scale(1.1) × 子 backdrop-filter 盒）。
                // 纯 translate 的图元级平移在空差集上本就是 no-op，一并跳过；后续
                // opacity/mask/指示器绘制照常走（不提前 return）。
                let subtree_visually_empty = style.backdrop_filter.is_empty()
                    && counts_before.fills == self.primitives.fills.len()
                    && counts_before.rounded_rects == self.primitives.rounded_rects.len()
                    && counts_before.gradients == self.primitives.gradients.len()
                    && counts_before.shadows == self.primitives.shadows.len()
                    && counts_before.images == self.primitives.images.len()
                    && counts_before.glyphs == self.primitives.glyphs.len()
                    && counts_before.strokes == self.primitives.strokes.len()
                    && filters_before == self.primitives.filters.len()
                    && blend_modes_before == self.primitives.blend_modes.len();
                if !subtree_visually_empty {
                    let rect = Rect::new(abs_x, abs_y, box_node.width, box_node.height);
                    // R4107（CSS Transforms 1 §transform-box）：html 元素声明
                    // content-box/fill-box（fill-box 在 CSS 布局盒上 = content-box 别名，
                    // cssbox-fill-box 案注释实证）时参考框 = 内容盒——transform-origin 与
                    // 百分比 translate 相对内容盒解析；联合 bbox 仍以 border-box rect 为基。
                    let ref_box = match style.transform_box {
                        zero_style_system::TransformBoxValue::ContentBox
                        | zero_style_system::TransformBoxValue::FillBox => {
                            let ox = box_node.border_left + box_node.padding_left;
                            let oy = box_node.border_top + box_node.padding_top;
                            Some(Rect::new(
                                abs_x + ox,
                                abs_y + oy,
                                box_node.content_width,
                                box_node.content_height,
                            ))
                        }
                        _ => None,
                    };
                    // R5174（CSS Transforms 2 §18-21 `perspective` 属性）：祖先元素
                    // perspective > 0 且自身变换保持恒定 z 平面（τ = z 平移累计，
                    // flat_plane_translate_z）时，透视投影 = 绕 perspective-origin 的
                    // 等比缩放 s = d/(d−τ)，外层复合于自身仿射矩阵（M' = S∘M）。直子
                    // 直接承接；中间代须 transform-style:preserve-3d（spec 默认 flat
                    // 先拍扁、透视不透传，§3d-rendering-contexts）且自身恒定 z 平面
                    //（τ 逐代累加），沿 DOM 祖先链走查至 perspective 元素止；逐点
                    // z 变函数（rotateX/Y/3d、perspective()、scale3d）断链。链长 > 1
                    // 时限定叶实心群体（差集恰为单一边框盒 fill，判据同 R5085 去变换
                    // 形态/祖先条件）——TP 是区域型全场景后处理、无子树隔离概念，非叶
                    // 盒的合成重放会清白区域内先绘内容（3d-scene-with-iframe-001
                    // transform2 形态取证：已缩放绿块被其 union rect 清白凿洞）。
                    // kill-switch `ZW_PARENT_PERSPECTIVE=0` 关闭（回退透视折叠合成；
                    // 解析层语义不变，OFF 差异集归因见 R5174 evidence）。
                    let parent_perspective = if self.parent_perspective_enabled {
                        doc.and_then(|d| {
                            let leaf_solid_own = style.backdrop_filter.is_empty()
                                && box_node.border_top == 0.0
                                && box_node.border_right == 0.0
                                && box_node.border_bottom == 0.0
                                && box_node.border_left == 0.0
                                && style.opacity >= 1.0
                                && matches!(
                                    style.mix_blend_mode,
                                    zero_style_system::MixBlendModeComputedValue::Normal
                                )
                                && self.primitives.fills.len() == counts_before.fills + 1
                                && self.primitives.rounded_rects.len() == counts_before.rounded_rects
                                && self.primitives.gradients.len() == counts_before.gradients
                                && self.primitives.shadows.len() == counts_before.shadows
                                && self.primitives.images.len() == counts_before.images
                                && self.primitives.glyphs.len() == counts_before.glyphs
                                && self.primitives.strokes.len() == counts_before.strokes
                                && filters_before == self.primitives.filters.len()
                                && blend_modes_before == self.primitives.blend_modes.len()
                                && self.primitives.fills[counts_before.fills].rect == rect;
                            let mut tau = super::helpers::flat_plane_translate_z(style)?;
                            let mut cur = node_id;
                            let mut depth = 0_u32;
                            loop {
                                let pid = d.parent_node(cur)?;
                                depth += 1;
                                if let Some(c) = self.perspective_ctx.iter().rev().find(|c| c.node == pid) {
                                    if depth > 1 && !leaf_solid_own {
                                        return None;
                                    }
                                    let den = c.d - tau;
                                    if den.abs() < 1e-6 {
                                        return None;
                                    }
                                    let s = c.d / den;
                                    // w = 1−τ/d ≤ 0（τ ≥ d，子平面触达/越过视点）投影非
                                    // 仿射，超出等比近似域（#413 clamp 后 d=1px 使该域可达）。
                                    return (s > 0.0 && (s - 1.0).abs() > 1e-6).then_some((c.origin_x, c.origin_y, s));
                                }
                                let pstyle = styles.get(&pid)?;
                                if pstyle.transform_style != zero_style_system::TransformStyleValue::Preserve3d {
                                    return None;
                                }
                                tau += super::helpers::flat_plane_translate_z(pstyle)?;
                                cur = pid;
                            }
                        })
                    } else {
                        None
                    };
                    // R5085：子树恰为单个实色背景填充（叶实心盒）时，变换以「四角矩阵
                    // 映射 path_fill」直接承载，不发射 TransformPrimitive——CPU raster
                    // apply_transform_post 是「union rect 清白 + 反向采样」的全场景像素
                    // 后处理，会把 union 内**先绘兄弟内容**一并重排（transform-origin-01：
                    // #blue 先绘于 #red 变换 union rect 内 → 旋转 shuffle 出 50×50 蓝块；
                    // transforms-rotate-degree-90 / rotateY-degree-60 / rotate3d-X 族
                    // 1.04-1.11% 同谱）。直绘路径与 GPU 顶点逐角变换同构，兄弟内容零扰动。
                    // 门：恰 +1 fill 且 rect = border-box、其余图元类（圆角/渐变/阴影/图/
                    // 字形/描边/filter/blend）差集全零、四边边框为 0（边框/圆角须另行映射，
                    // 不在本域）、opacity = 1、blend = normal（两者走后置处理，替换图元
                    // 类会绕过）。kill-switch ZW_TRANSFORM_SOLID_FILL_DIRECT=0 恢复
                    // TransformPrimitive 后处理路径。
                    // 嵌套变换豁免：祖先带非 translate 变换时走旧路径——直绘 quad 会
                    // 被祖先的 apply_transform_post 再次重采样（preserve3d-006..013
                    // 双 rotX 组合：child quad AA 边缘 + 祖先 bilinear 逆采样 →
                    // 几何/容差双破）。DOM 祖先链走查（transformed 盒稀少，代价可忽）。
                    // OPTIMIZATION: 走查仅服务「直绘 vs 重采样」分路，自身无变换的盒两条
                    // 路都是 no-op（compute_transform_matrix 返 None）——先短路再走查，
                    // 无变换页（常态）零走查成本（paint_*_page bench 500 盒实测可辨）。
                    let box_has_transform = !matches!(&style.transform, TransformValue::None)
                        || style.individual_translate.is_some()
                        || style.individual_rotate.is_some()
                        || style.individual_scale.is_some();
                    let inside_transformed_ancestor = box_has_transform
                        && doc.is_some_and(|d| {
                            let has_tf = |id: zero_dom::NodeId| {
                                styles.get(&id).is_some_and(|st| {
                                    matches!(&st.transform, TransformValue::List(fs) if !fs.is_empty())
                                        || st.individual_rotate.is_some()
                                        || st.individual_scale.is_some()
                                })
                            };
                            let mut cur = d.parent_node(node_id);
                            while let Some(id) = cur {
                                if has_tf(id) {
                                    return true;
                                }
                                cur = d.parent_node(id);
                            }
                            false
                        });
                    // 纯 2D 限定：3D 函数（rotateX/Y/3d、scale3d、translate3d、perspective）
                    // 直绘 quad 与 TP 重采样在 AA/边缘相位有系统性差——
                    // backdrop-filter-3d-transform-perspective 的 test/ref 配对（test 卡走
                    // R5006 backdrop 豁免 = 旧路径，ref 卡走直绘）即因单侧改路 0.62% 拆对。
                    // 2D 集合（rotate/scale/skew/translate）直绘 = 精确几何，无此互斥面。
                    // individual rotate/scale 同属 3D 载体（rotate: x 45deg 分解 rotateX），
                    // 一并排除。
                    let pure_2d_transform = match &style.transform {
                        TransformValue::None => false,
                        TransformValue::List(fs) => fs.iter().all(|f| {
                            matches!(
                                f,
                                TransformFunction::Rotate(_)
                                    | TransformFunction::Scale(_, _)
                                    | TransformFunction::ScaleX(_)
                                    | TransformFunction::ScaleY(_)
                                    | TransformFunction::Skew(_, _)
                                    | TransformFunction::Translate(_, _)
                                    | TransformFunction::TranslateX(_)
                                    | TransformFunction::TranslateY(_)
                                    | TransformFunction::TranslateMixed(_, _, _, _)
                                    | TransformFunction::TranslateXMixed(_, _)
                                    | TransformFunction::TranslateYMixed(_, _)
                            )
                        }),
                    };
                    // R5173（CSS Transforms 2 §3D 变换函数 2D 投影）：rotateX 的矩阵构建
                    // 产出精确轴对齐 scale (1,0,0,cos)，X 轴 rotate3d 经 rotate3d_unit_axis
                    // 归一到同集合——四角映射 = 精确几何，与 2D 集合同构（非恒等近似）。
                    // 收缩投影（|cos|<1）下 TP 重采样路径的「rect 清白」会把元素布局矩形
                    // 内先绘下层内容一并清白弃置，且露出区域无下层像素可恢复（下层在元素
                    // 绘制时已被覆盖）——css-transform-3d-rotateX-positive 族：绿块投影几何
                    // 正确、红块 border 上下横带被清白，1.11%×4。
                    // rotateY 不入直绘（corpus 实证配对拆对面）：backdrop-filter-3d-
                    // transform-perspective 配对 test 侧 .card 被 backdrop-filter 门锁死
                    // TP、ref 侧同几何实心盒改直绘后 AA/边缘相位单侧分化（45° 非整数
                    // texel 相位，双线性插值 vs 直绘 AA）——首轮翻红 2 案，rotateY 退回
                    // 双侧 TP 同相（rotateY 域 reveal 缺陷案驱动再探）。无子盒限定：
                    // 带子盒元素维持 TP 与 2D 直绘门风险面隔离。
                    // kill-switch `ZW_TRANSFORM_3D_AXIS_DIRECT=0` 回退 TP 路径（LazyLock
                    // 进程级快照，OFF 判别经 corpus OFF 轮承担——R3858 教训）。
                    static TRANSFORM_3D_AXIS_DIRECT: std::sync::LazyLock<bool> =
                        std::sync::LazyLock::new(|| std::env::var("ZW_TRANSFORM_3D_AXIS_DIRECT").as_deref() != Ok("0"));
                    let axis_exact_3d = *TRANSFORM_3D_AXIS_DIRECT
                        && box_node.children.is_empty()
                        && match &style.transform {
                            TransformValue::List(fs) => fs.iter().all(|f| match f {
                                TransformFunction::RotateX(_) => true,
                                // X 单位轴 rotate3d = 精确 rotateX 投影（rotate3d_unit_axis
                                // 归一）；其他轴/混合轴不入（Y 轴配对拆对面，混合轴恒等
                                // 近似 compute 侧 is_identity 早退零发射）。
                                TransformFunction::Rotate3d(x, y, z, _) => *x != 0.0 && *y == 0.0 && *z == 0.0,
                                _ => false,
                            }),
                            TransformValue::None => false,
                        };
                    let solid_leaf_fill = self.transform_solid_fill_direct_enabled
                        && !inside_transformed_ancestor
                        && style.backdrop_filter.is_empty()
                        && style.individual_rotate.is_none()
                        && style.individual_scale.is_none()
                        && (pure_2d_transform || axis_exact_3d)
                        && box_node.border_top == 0.0
                        && box_node.border_right == 0.0
                        && box_node.border_bottom == 0.0
                        && box_node.border_left == 0.0
                        && style.opacity >= 1.0
                        && matches!(
                            style.mix_blend_mode,
                            zero_style_system::MixBlendModeComputedValue::Normal
                        )
                        && self.primitives.fills.len() == counts_before.fills + 1
                        && self.primitives.rounded_rects.len() == counts_before.rounded_rects
                        && self.primitives.gradients.len() == counts_before.gradients
                        && self.primitives.shadows.len() == counts_before.shadows
                        && self.primitives.images.len() == counts_before.images
                        && self.primitives.glyphs.len() == counts_before.glyphs
                        && self.primitives.strokes.len() == counts_before.strokes
                        && filters_before == self.primitives.filters.len()
                        && blend_modes_before == self.primitives.blend_modes.len()
                        && self.primitives.fills[counts_before.fills].rect == rect;
                    // M2-S1b（compositor-animation-continuity）：导出 transform 通道分支——
                    // 元素已导出 transform 动画时，paint 在干净 underlying 基线（无变换
                    // 声明）上恒发一个恒等 TP 并记录作用域，compositor 采样后就地改写矩阵
                    //（RFC §2.3-2）。既有分路（R5085 直绘 / R3901 平移）在干净基线下均为
                    // no-op，不需旁路；透视祖先（R5174）的折叠缩放不可被采样矩阵表达，
                    // 不在 S1 采样域——保持既有路径（动画冻结，基线静态差 RFC 记档）。
                    let compositor_transform = match (box_node.node_id, parent_perspective) {
                        (Some(node_id), None) => self
                            .compositor_channels
                            .get(&node_id.data().as_ffi())
                            .and_then(|cs| cs.iter().find(|c| c.property == ExportedProperty::Transform))
                            .map(|c| c.animation_id),
                        _ => None,
                    };
                    let mut direct_filled = false;
                    if solid_leaf_fill
                        && let Some(mut tp) =
                            super::helpers::compute_transform_matrix_with_ref_box(style, &rect, ref_box.as_ref())
                    {
                        // R5174：父 perspective 缩放折叠进直绘矩阵（四角映射同步生效）。
                        if let Some((ox, oy, s)) = parent_perspective {
                            super::transform::compose_perspective_scale(&mut tp, ox, oy, s, &rect);
                        }
                        // 仿射映射四角（x' = a·x + c·y + tx，y' = b·x + d·y + ty），
                        // 以变换后四边形 path_fill 替换原 fill（swap_remove 恰在末位）。
                        let fill = self.primitives.fills.swap_remove(counts_before.fills);
                        let map = |x: f32, y: f32| (tp.a * x + tp.c * y + tp.tx, tp.b * x + tp.d * y + tp.ty);
                        let (x0, y0) = (rect.left(), rect.top());
                        let (x1, y1) = (rect.right(), rect.bottom());
                        let pts: Vec<f32> = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
                            .iter()
                            .flat_map(|&(x, y)| {
                                let (mx, my) = map(x, y);
                                [mx, my]
                            })
                            .collect();
                        self.primitives.add_path_fill(pts, fill.color);
                        direct_filled = true;
                    }
                    if !direct_filled {
                        if let Some(anim_id) = compositor_transform {
                            // 恒等基线 TP：origin 与既有矩阵路径同源（R4107 参考框感知），
                            // compositor 以 fold(采样函数列表) 改写矩阵，TP 语义
                            //（origin 附近的区域逆映射重采样）不变。
                            let font_size_px = resolve_paint_font_size(&style.font_size) as f64;
                            let (origin_x, origin_y) =
                                transform_origin_point(style, ref_box.as_ref().unwrap_or(&rect), font_size_px);
                            let transform_index = self.primitives.transforms.len() as u32;
                            self.primitives.add_transform(TransformPrimitive {
                                rect,
                                origin_x,
                                origin_y,
                                a: 1.0,
                                b: 0.0,
                                c: 0.0,
                                d: 1.0,
                                tx: 0.0,
                                ty: 0.0,
                            });
                            self.animation_scopes.push(PaintAnimationScope {
                                animation_id: anim_id,
                                property: PaintAnimationProperty::Transform,
                                draw_begin: draw_before,
                                draw_end: self.primitives.draw_order.len() as u32,
                                rect,
                                transform_index: Some(transform_index),
                            });
                        } else {
                            // R5174：TP 路径同折叠（与直绘共用 compose，改路不拆对）；
                            // 自身矩阵 None（transform:none / 纯 translateZ 列表 identity
                            // 早退）但透视缩放 ≠ 1 时合成「绕 origin 缩放」TP——
                            // perspective-origin 族：子元素仅 translateZ(±z)，投影缩放是
                            // 唯一视觉载体（s = d/(d−z)，translateZ(t) ≡ translate3d(0,0,t)）。
                            match super::helpers::compute_transform_matrix_with_ref_box(style, &rect, ref_box.as_ref())
                            {
                                Some(mut tp) => {
                                    if let Some((ox, oy, s)) = parent_perspective {
                                        super::transform::compose_perspective_scale(&mut tp, ox, oy, s, &rect);
                                    }
                                    // R5305：均匀轴对齐 scale + 子树图元仅 {fill, gradient} →
                                    // 图元级直映，跳过 TP 场景重采样（scale-up 时 TP 把 rect 内
                                    // backdrop 像素复制到元素框外——透明边框元素叠加彩色祖先
                                    // 即现红环；语义见 map_uniform_scale_primitives_since 文档）。
                                    // parent_perspective 折叠矩阵的缩放随深度变化（非纯均匀
                                    // 语义）与导出动画通道（须 TP 载体）均回落；祖先带变换
                                    // 同 R5085 豁免（避免二次重采样相位分化）。
                                    static UNIFORM_RECT_DIRECT: std::sync::LazyLock<bool> =
                                        std::sync::LazyLock::new(|| {
                                            std::env::var("ZW_TRANSFORM_UNIFORM_RECT_DIRECT").as_deref() != Ok("0")
                                        });
                                    let rect_direct = *UNIFORM_RECT_DIRECT
                                        && parent_perspective.is_none()
                                        && compositor_transform.is_none()
                                        && !inside_transformed_ancestor
                                        // R5174/R5175 perspective 折叠域保持既有 TP 路径
                                        //（corpus 校准面；折叠矩阵形同均匀 scale 但语义为
                                        // 透视投影，不入直映）。
                                        && !matches!(&style.transform, TransformValue::List(fs) if
                                            fs.iter().any(|f| matches!(f, TransformFunction::Perspective(_))))
                                        && super::transform::map_uniform_scale_primitives_since(
                                            &mut self.primitives,
                                            &tp,
                                            &counts_before,
                                            filters_before,
                                            blend_modes_before,
                                        );
                                    if !rect_direct {
                                        self.primitives.add_transform(tp);
                                    }
                                }
                                None => {
                                    if let Some((ox, oy, s)) = parent_perspective {
                                        self.primitives
                                            .add_transform(super::transform::perspective_scale_tp(&rect, ox, oy, s));
                                    }
                                }
                            }
                        }
                    }
                    // R3901：纯 translate 列表走图元级平移（CSS Transforms §transform-rendering：
                    // transform 作用于元素及其整个子树）。counts_before = paint_node 起点快照，
                    // 差集即自子树全部图元。不用 TransformPrimitive（raster 全场景像素后处理会
                    // 清白与元素框相交的祖先/兄弟内容，transform-descendant-001 回归实证）。
                    // R5085 直绘分支吞掉 translate 混合列表（矩阵已含平移），translate_offset
                    // 此时返 None，不重放。
                    if let Some((tx, ty)) = super::helpers::translate_offset(style) {
                        super::helpers::translate_primitives_since(&mut self.primitives, &counts_before, tx, ty);
                    }
                }
            }
        }

        // 应用 opacity（对当前节点及其子节点产生的所有图元进行 alpha 衰减）
        if let Some(node_id) = box_node.node_id
            && let Some(style) = styles.get(&node_id)
        {
            // M2-S1b（compositor-animation-continuity）：导出 opacity 通道——中性化：
            // 不烘焙动画 alpha（导出门保证 underlying ≥ 1），记录作用域区间交
            // compositor 按采样值缩放（RFC §2.3-3）。作用域与 t=0 采样值无关恒发
            //（动画扫全值域，不能以当前值省略）。
            let compositor_opacity = self
                .compositor_channels
                .get(&node_id.data().as_ffi())
                .and_then(|cs| cs.iter().find(|c| c.property == ExportedProperty::Opacity))
                .map(|c| c.animation_id);
            if let Some(anim_id) = compositor_opacity {
                self.animation_scopes.push(PaintAnimationScope {
                    animation_id: anim_id,
                    property: PaintAnimationProperty::Opacity,
                    draw_begin: draw_before,
                    draw_end: self.primitives.draw_order.len() as u32,
                    rect: Rect::new(abs_x, abs_y, box_node.width, box_node.height),
                    transform_index: None,
                });
            } else if style.opacity < 1.0 {
                let opacity = style.opacity as f32;
                // R4550（css-backgrounds-4 §background-clip:text + csswg-drafts#9563）：
                // clip:text 恒色上下文中的后代 SC（opacity 即建 SC）字形仍贡献字形 mask，
                // 但 opacity 不得 dim 露出的背景——已染色 glyph 跳过 alpha 衰减（alpha 原值
                // 备份回写）。opacity:0 的全透明 SC 仍正常衰减 = 不贡献 mask（spec 同款边
                // 界）；非 glyph 图元（元素自身 bg/边框等）照常衰减。
                let clip_text_glyph_exempt = !self.bg_clip_text_color.is_empty() && opacity > 0.0;
                let glyph_alphas = clip_text_glyph_exempt.then(|| {
                    self.primitives.glyphs[counts_before.glyphs..]
                        .iter()
                        .map(|g| g.color.a)
                        .collect::<Vec<u8>>()
                });
                apply_opacity_to_new_primitives(&mut self.primitives, &counts_before, opacity);
                if let Some(alphas) = glyph_alphas {
                    for (glyph, a) in self.primitives.glyphs[counts_before.glyphs..].iter_mut().zip(alphas) {
                        glyph.color.a = a;
                    }
                }
            }
        }

        // CSS mask-image — 对元素及其子元素应用蒙版裁剪
        if let Some(node_id) = box_node.node_id
            && let Some(style) = styles.get(&node_id)
            && !style.mask_image.is_empty()
        {
            self.apply_mask_image(box_node, abs_x, abs_y, style, &counts_before);
        }

        // CSS mix-blend-mode & isolated stacking contexts
        // (CSS Compositing-1 §3.1: https://drafts.fxtf.org/compositing-1/#isolation)
        // - 自身声明非 normal mix-blend-mode：以作用域方式包裹 [draw_before..]，将本元素与
        //   子树绘制到透明离屏层后再与背景混合；
        // - 非根堆叠上下文且子树内出现过 mix-blend-mode：包裹一层 BlendMode::Normal 隔离
        //   图层，阻止后代混合穿透该堆叠上下文（isolation:isolate / z-index / opacity / transform）。
        if let Some(node_id) = box_node.node_id
            && let Some(style) = styles.get(&node_id)
        {
            if !matches!(style.mix_blend_mode, MixBlendModeComputedValue::Normal) {
                self.apply_blend_mode(box_node, abs_x, abs_y, style, draw_before as usize);
            } else if box_node.creates_stacking_context && self.primitives.blend_modes.len() > blend_modes_before {
                let is_html_root = doc.and_then(|d| d.get(node_id)).is_some_and(
                    |n| matches!(&n.kind, NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("html")),
                );
                if !is_html_root {
                    let rect = Rect::new(abs_x, abs_y, box_node.width, box_node.height);
                    self.primitives.wrap_blend_mode(
                        zero_render_foundation::primitive::BlendModePrimitive {
                            rect,
                            mode: zero_render_foundation::primitive::BlendMode::Normal,
                        },
                        draw_before as usize,
                    );
                    let pos = draw_before;
                    for scope in &mut self.animation_scopes {
                        if scope.draw_begin >= pos {
                            scope.draw_begin += 1;
                            scope.draw_end += 1;
                        }
                    }
                }
            }
        }

        // CSS resize — 绘制调整大小手柄指示器
        if let Some(node_id) = box_node.node_id
            && let Some(style) = styles.get(&node_id)
            && !matches!(style.resize, ResizeValue::None)
        {
            self.paint_resize_handle(box_node, abs_x, abs_y, style);
        }

        // ── 焦点环（UA 默认 focus ring）──
        // Tab/Shift+Tab 导航聚焦且作者未声明 outline 时画 2px 焦点环（UA 焦点反馈，
        // 非调试指示器——生产 skip_indicators=true，故不放入下方 skip 块）。
        // 文本输入控件（input/textarea/select/contenteditable）恒画：:focus-visible
        // 启发式对文本输入控件无论焦点来源（键盘/点击/JS）恒匹配——P38/T33：
        // 此前点击聚焦不画（focused_from_keyboard 仅键盘路径置位），站点无作者
        // :focus 样式时输入框零可见反馈。
        // https://html.spec.whatwg.org/multipage/interaction.html#focus-visible-heuristic
        // https://drafts.csswg.org/selectors-4/#the-focus-visible-pseudo
        if let Some(node_id) = box_node.node_id
            && self.focused_node == Some(node_id)
            && let Some(style) = styles.get(&node_id)
            && (self.focused_from_keyboard || is_text_entry_control(box_node, doc))
        {
            self.paint_focus_ring_indicator(box_node, abs_x, abs_y, style);
        }

        // ── contenteditable 宿主空内容插入 caret（R5383，css-ui-4 §5.2.3 caret-shape）──
        // 焦点在 CE 宿主且子树无文本时无文本片段 → 宏片段路径不触发，caret 在盒级补绘：
        // block = 1ch 宽 × 行高矩形（「无下一可见字符回退 1ch」，ref 页 ref-filled-green-
        // 100px-square 依赖此覆盖）；bar/underscore 同片段路径几何。有文本宿主由片段
        // 路径绘制（子树非空即跳过，防双绘）。仅 CE 宿主——input/textarea/select 的
        // caret 是控件路径（paint_input_value）地盘（含 readonly 门），不在此越界
        //（ui_indicators readonly-input pin 实证：空 value input 双臂重叠翻红）。
        if let Some(node_id) = box_node.node_id
            && self.ce_caret_enabled
            && self.focused_node == Some(node_id)
            && let Some(style) = styles.get(&node_id)
            && is_contenteditable_host(node_id, doc)
            && doc.is_none_or(|d| d.text_content(node_id).is_none_or(|t| t.is_empty()))
        {
            self.paint_empty_editable_caret(box_node, abs_x, abs_y, style);
        }

        // ── 属性指示器（reftest 模式下跳过，避免干扰像素对比）──
        if !self.skip_indicators {
            // CSS accent-color — 绘制强调色指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && !matches!(style.accent_color, AccentColorComputedValue::Auto)
                && !matches!(
                    style.appearance,
                    AppearanceComputedValue::Checkbox | AppearanceComputedValue::Radio
                )
            {
                self.paint_accent_color_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS caret-color — 绘制光标颜色指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && !matches!(style.caret_color, CaretColorComputedValue::Auto)
            {
                self.paint_caret_color_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS scrollbar-width — 绘制滚动条指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_scrollbar_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS scrollbar-gutter — 预留滚动条空间
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && !matches!(style.scrollbar_gutter, ScrollbarGutterComputedValue::Auto)
            {
                self.paint_scrollbar_gutter(box_node, abs_x, abs_y, style);
            }

            // CSS background-attachment: fixed — 固定背景指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && style
                    .background_attachment
                    .iter()
                    .any(|a| matches!(a, BackgroundAttachmentComputedValue::Fixed))
            {
                self.paint_background_attachment_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS hyphens: auto — 连字符指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && matches!(style.hyphens, HyphensComputedValue::Auto)
            {
                self.paint_hyphens_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS quotes — 不做盒级绘制：quotes 是纯求值属性（CSS Content 3 §2.2），
            // 仅向 open-quote/close-quote 提供值；<q> 标记由 inline 侧 resolve_q_quotes
            // 注入文本流（R2246），盒级绘制只会产生多余引号 glyph（R3895 quotes-028/029/031）。

            // CSS cursor — 光标类型指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_cursor_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS image-rendering — 图片质量指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && !matches!(style.image_rendering, ImageRenderingValue::Auto)
            {
                self.paint_image_rendering_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS isolation: isolate — 堆叠上下文指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && matches!(style.isolation, IsolationValue::Isolate)
            {
                self.paint_isolation_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS will-change — 性能提示指示器（R2308：多 ident 列表，空 Vec = auto）
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && !style.will_change.is_empty()
            {
                self.paint_will_change_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS pointer-events: none — 点击穿透指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && matches!(style.pointer_events, PointerEventsValue::None)
            {
                self.paint_pointer_events_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS user-select: none — 文本不可选择指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && matches!(style.user_select, UserSelectValue::None)
            {
                self.paint_user_select_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS overscroll-behavior — 滚动边界限制指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && !matches!(style.overscroll_behavior_x, OverscrollBehaviorValue::Auto)
            {
                self.paint_overscroll_behavior_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS touch-action — 触摸行为指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && !matches!(
                    style.touch_action,
                    TouchActionValue::Auto | TouchActionValue::Manipulation
                )
            {
                self.paint_touch_action_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS scroll-snap — 吸附轴和对齐点指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                use zero_style_system::property::types::ScrollSnapStrictness;
                if !matches!(style.scroll_snap_type.strictness, ScrollSnapStrictness::None) {
                    self.paint_scroll_snap_indicator(box_node, abs_x, abs_y, style);
                }
            }

            // CSS perspective — 3D 透视上下文指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_perspective_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS backface-visibility: hidden — 背面不可见指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                use zero_style_system::property::types::BackfaceVisibilityValue;
                if matches!(style.backface_visibility, BackfaceVisibilityValue::Hidden) {
                    self.paint_backface_visibility_indicator(box_node, abs_x, abs_y, style);
                }
            }

            // CSS transform-style: preserve-3d — 3D 渲染上下文指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                use zero_style_system::property::types::TransformStyleValue;
                if matches!(style.transform_style, TransformStyleValue::Preserve3d) {
                    self.paint_transform_style_indicator(box_node, abs_x, abs_y, style);
                }
            }

            // CSS border-spacing — 表格单元格间距指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
                && (style.border_spacing.horizontal > 0.0 || style.border_spacing.vertical > 0.0)
            {
                self.paint_border_spacing_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS caption-side — 表格标题位置指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                use zero_style_system::property::types::CaptionSideValue;
                if matches!(style.caption_side, CaptionSideValue::Bottom) {
                    self.paint_caption_side_indicator(box_node, abs_x, abs_y, style);
                }
            }

            // CSS direction — 文本方向指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_direction_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS tab-size — 制表符宽度指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_tab_size_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS border-collapse — 边框合并指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_border_collapse_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS table-layout — 表格布局模式指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_table_layout_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS font-variant-numeric — 数字变体指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_font_variant_numeric_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS contain — 包含指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                use zero_style_system::ContainComputedValue;
                if !matches!(style.contain, ContainComputedValue::None) {
                    self.paint_contain_indicator(box_node, abs_x, abs_y, style);
                }
            }

            // CSS unicode-bidi — 双向文本覆盖指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                use zero_style_system::UnicodeBidiValue;
                if !matches!(style.unicode_bidi, UnicodeBidiValue::Normal) {
                    self.paint_unicode_bidi_indicator(box_node, abs_x, abs_y, style);
                }
            }

            // CSS box-decoration-break — 装饰断行指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_box_decoration_break_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS overflow-wrap — 断词模式指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_overflow_wrap_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS text-align-last — 末行对齐指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_text_align_last_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS break-before/after/inside + page-break-* — 断点指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_break_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS scroll-margin/padding — 滚动吸附区域指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_scroll_area_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS scroll-snap-stop:always — 强制停止标记
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_scroll_snap_stop_indicator(box_node, abs_x, abs_y, style);
            }

            // CSS container-type — 容器查询上下文指示器
            if let Some(node_id) = box_node.node_id
                && let Some(style) = styles.get(&node_id)
            {
                self.paint_container_type_indicator(box_node, abs_x, abs_y, style);
            }
        } // end skip_indicators guard

        // 弹出本元素 counter-reset 创建的作用域（CSS2 §12.4.1：作用域在元素子树结束后关闭）。
        // 仅本元素 reset 的计数器名；paint_node 单一出口（除 line 695 orphan-skip 早返，
        // 该早返在 update_counters 之前故无作用域压栈）→ 所有压栈路径必经此处。
        if !counter_reset_names.is_empty() {
            self.pop_counter_scopes(&counter_reset_names);
        }

        // R4525：clip:text 彩字上下文随子树弹出（单一出口，同 counter 作用域）。
        if bg_clip_text_active {
            self.bg_clip_text_color.pop();
        }

        let _ = is_hidden; // visibility 在 if let 块内处理
    }

    /// 更新 CSS 计数器状态（reset → set → increment 顺序）。
    ///
    /// `counter-reset` 开启新作用域（push 到栈顶）；`counter-set`/`counter-increment`
    /// 修改当前最内层作用域（栈顶）；作用域弹出由 paint_node 在子树绘制结束后按本元素
    /// reset 的计数器名执行（见 paint_node 末尾）。
    pub(crate) fn update_counters(&mut self, style: &ComputedStyle) {
        use zero_css_parser::values::CounterActionValue;

        // 1. counter-reset — 开启新作用域，压栈指定值（默认 0）。
        for CounterActionValue { name, value, .. } in &style.counter_reset {
            let v = value.unwrap_or(0);
            self.counters.entry(name.clone()).or_default().push(v);
        }

        // 2. counter-set — 设置当前最内层作用域值（不创建新作用域；无作用域则建立）。
        for CounterActionValue { name, value, .. } in &style.counter_set {
            let v = value.unwrap_or(0);
            if let Some(stack) = self.counters.get_mut(name) {
                if let Some(top) = stack.last_mut() {
                    *top = v;
                } else {
                    stack.push(v);
                }
            } else {
                self.counters.insert(name.clone(), vec![v]);
            }
        }

        // 3. counter-increment — 递增当前最内层作用域（默认 +1；无作用域则建立）。
        for CounterActionValue { name, value, .. } in &style.counter_increment {
            let v = value.unwrap_or(1);
            let stack = self.counters.entry(name.clone()).or_default();
            if let Some(top) = stack.last_mut() {
                *top += v;
            } else {
                stack.push(v);
            }
        }
    }

    /// 获取指定计数器当前最内层作用域的值（`counter(name)`）。
    pub fn get_counter(&self, name: &str) -> Option<i64> {
        self.counters.get(name).and_then(|stack| stack.last()).copied()
    }

    /// 获取指定计数器全部祖先作用域值（由外到内），用于 `counters(name, sep)`。
    pub fn get_counter_scopes(&self, name: &str) -> Option<&[i64]> {
        self.counters.get(name).map(Vec::as_slice)
    }

    /// 弹出本元素通过 `counter-reset` 创建的作用域（子树绘制结束后调用）。
    /// 仅弹本元素 reset 的计数器名；`counter-set`/`counter-increment` 不创建作用域不弹。
    pub(crate) fn pop_counter_scopes(&mut self, reset_names: &[String]) {
        for name in reset_names {
            if let Some(stack) = self.counters.get_mut(name) {
                stack.pop();
                if stack.is_empty() {
                    self.counters.remove(name);
                }
            }
        }
    }

    /// 绘制表格列背景（CSS Tables §17.5.3）。
    ///
    /// `<col>`/`<colgroup>` 不生成常规流盒，其 `background-color` 须按列跨满表格
    /// content 高度绘制，位于单元格背景之下。几何由 layout 层
    /// `collect_table_col_backgrounds` 写入：origin = 列全跨（相对表格 content
    /// box），segments = cell 区域分段（§17.5.1 层背景不覆盖 spacing gap）。
    /// 绘制 background-color + background-image（R2046：col 经列 rect 平铺 image）。
    fn paint_table_col_backgrounds(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        styles: &HashMap<NodeId, ComputedStyle>,
    ) {
        if box_node.table_col_backgrounds.is_empty() {
            return;
        }
        let content_x = abs_x + box_node.padding_left + box_node.border_left;
        let content_y = abs_y + box_node.padding_top + box_node.border_top;
        let h = box_node.content_height;
        if h <= 0.0 {
            return;
        }
        // R5287：winner-center collapse 表——行网格区以周界格线为中心（盒 = 外延），
        // 全高哨兵（collapse 下 spacing 恒 0，列背景恒走哨兵臂）纵向基 = content
        // 顶 + (周界胜者半宽 − border_top)、跨 = 外延 − 两侧半宽（bc-colgroup-001
        // aqua ref 171×97@(81,17) vs 旧 content 盒 171×91@(81,19) 像素实证；水平
        // 基由 layout 端 col_geo winner_dx 平移，已对）。字段 None（separated/
        // border-center）回 content 盒原语义；显式段仅 separated（spacing>0）
        // 产生，不与 winner-center 并存。
        let (full_y, full_h) = if let Some(outer_half) = &box_node.collapsed_border_outer_half {
            (
                content_y + outer_half[0] - box_node.border_top,
                (box_node.height - outer_half[0] - outer_half[2]).max(0.0),
            )
        } else {
            (content_y, h)
        };
        for entry in &box_node.table_col_backgrounds {
            let Some(style) = styles.get(&entry.node_id) else {
                continue;
            };
            if entry.origin_w <= 0.0 || entry.segments.is_empty() {
                continue;
            }
            let origin_x = content_x + entry.origin_x;
            // R5280（§17.5.1）：origin = cell 并集包围盒（image 相位锚定，含纵向
            // perimeter spacing——bs-colgroup-001 tile tick 对齐首行 cell 顶），
            // clip = 逐 cell 段（spacing gap 不在段内，露表底层）。h = -1 哨兵 =
            // 全高（镜像旧行为，content_height 以 paint 时为准）；段高夹到 content
            // 底防布局后段溢出。
            let (origin_y, origin_h) = if entry.origin_h < 0.0 {
                (full_y, full_h)
            } else {
                (content_y + entry.origin_y, entry.origin_h.min(h - entry.origin_y))
            };
            for (sx, sy, sw, sh) in &entry.segments {
                let seg_x = content_x + *sx;
                let (seg_y, seg_h) = if *sh < 0.0 {
                    (full_y, full_h)
                } else {
                    (content_y + *sy, (*sh).min(h - *sy))
                };
                if seg_h <= 0.0 || *sw <= 0.0 {
                    continue;
                }
                // bg-color（§17.5.1 col 层；透明跳过）。
                if !matches!(style.background_color, ColorValue::Transparent) {
                    self.primitives.add_fill(
                        Rect::new(seg_x, seg_y, *sw, seg_h),
                        resolve_color_current(&style.background_color, &style.color),
                    );
                }
                // R2046：col/colgroup background-image（§17.5.1 col 层；col 无 box，经列 rect 平铺）。
                // attachment:fixed 须 viewport-anchored（col rect 锚定 = scroll 语义会错位）→ 跳过
                // （col fixed-image 极罕见；跳过回到无 col-image 行为，零回归）。
                // R5280：origin = cell 并集包围盒（相位跨 cell 连续），clip = cell 段。
                if !style.background_image.is_empty()
                    && !style
                        .background_attachment
                        .iter()
                        .any(|a| matches!(a, zero_style_system::BackgroundAttachmentComputedValue::Fixed))
                {
                    self.paint_bg_image_in_origin(
                        origin_x,
                        origin_y,
                        entry.origin_w,
                        origin_h,
                        seg_x,
                        seg_y,
                        *sw,
                        seg_h,
                        style,
                        0.0,
                        0.0,
                        None,
                        false,
                        None,
                        None,
                        None,
                        None,
                        None,
                    );
                }
            }
        }
    }

    /// 绘制背景（考虑 border-radius）。
    ///
    /// 当 border-radius 为零时退化为普通矩形填充。
    pub(crate) fn paint_background(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
        styles: &HashMap<NodeId, ComputedStyle>,
    ) {
        // CSS §14.2：背景已传播到画布的元素（html/body）不在自身盒上绘制背景色——
        // 画布已以视口 (0,0) 为 origin 统一绘制其 color+image。若此处再绘 color，body（传播
        // 到画布时，html 透明）的 bg color 会覆盖画布 image（background-root-007：body red
        // 覆盖画布 tiled white-square image，ZW 显红而 chromium 全白）。镜像 paint_background_image
        // 的 canvas_propagated_node 跳过（effects.rs:100）。
        if box_node
            .node_id
            .is_some_and(|id| self.canvas_propagated_node == Some(id))
        {
            return;
        }
        // R5280（CSS2 §17.5.1 表格层叠）：separated 表行组/行层背景裁剪到 cell 区域并
        //（bg_cell_segments 由 layout collect_table_row_bg_segments 写入，空 = 无裁剪
        // 走整盒常规路径）。定位区 = 层盒全 border-box（background-position 锚定整组，
        // bs-rowgroup-001 top-left/bottom-right tick 实证），色/图逐段发射。层盒 border
        // 已被 suppress（行组/行盒模型归零），段坐标即 border-box 帧。
        if !box_node.bg_cell_segments.is_empty() {
            let color = resolve_color_current(&style.background_color, &style.color);
            let has_color = !matches!(style.background_color, ColorValue::Transparent);
            let img_fixed = style
                .background_attachment
                .iter()
                .any(|a| matches!(a, zero_style_system::BackgroundAttachmentComputedValue::Fixed));
            let has_img = !style.background_image.is_empty() && !img_fixed;
            for (sx, sy, sw, sh) in &box_node.bg_cell_segments {
                if *sw <= 0.0 || *sh <= 0.0 {
                    continue;
                }
                if has_color {
                    self.primitives
                        .add_fill(Rect::new(abs_x + *sx, abs_y + *sy, *sw, *sh), color.clone());
                }
                if has_img {
                    self.paint_bg_image_in_origin(
                        abs_x,
                        abs_y,
                        box_node.width,
                        box_node.height,
                        abs_x + *sx,
                        abs_y + *sy,
                        *sw,
                        *sh,
                        style,
                        0.0,
                        0.0,
                        None,
                        false,
                        None,
                        None,
                        None,
                        None,
                        None,
                    );
                }
            }
            return;
        }
        // R4534（css-borders-4 §7.5.3）：border-shape 活跃时背景色裁剪至内形状
        //（stroke mode = 路径多边形——超出内缘的带由居中描边覆盖，与 oracle 语义
        // 一致；fill mode = 内形状多边形）。bg image 的形状裁剪挂账 slice 3
        //（ImagePrimitive.clip 仅矩形），此时 image 照常规矩形发射。
        // R5184：等价域（stroke inset(0 round R) + half-border-box）不裁 path_fill，
        // 落入常规圆角路径（下方 radii 注入等价半径）——与 border-radius 渲染同图元。
        let shape_equiv_radii = super::helpers::border_shape_round_inset_equivalent_radii(style, box_node);
        if shape_equiv_radii.is_none()
            && let Some(plan) = super::helpers::border_shape_plan(style, box_node, abs_x, abs_y)
            && !matches!(style.background_color, ColorValue::Transparent)
        {
            let bg = resolve_color_current(&style.background_color, &style.color);
            // R5185（css-backgrounds-4 §2.1）：border-area 底色 = 带环填充（环外
            // padding/content 区不涂）；带不可得回退填充多边形（R4534 语义）。
            let verts = if matches!(
                style.background_clip.last(),
                Some(BackgroundClipComputedValue::BorderArea)
            ) {
                super::helpers::border_shape_border_area_band(style, box_node, abs_x, abs_y)
                    .unwrap_or_else(|| plan.background_vertices().to_vec())
            } else {
                plan.background_vertices().to_vec()
            };
            self.primitives
                .add_path_fill(verts.into_iter().flat_map(|(x, y)| [x, y]).collect(), bg);
            return;
        }
        // border-radius 百分比/含百分比 calc 需 border-box 尺寸解析（R2314）；
        // box_node.width/height 即 border-box 尺寸。
        // R5184：border-shape 等价半径优先（border-radius 对 border-shape 元素视为 0）。
        let radii = shape_equiv_radii.unwrap_or_else(|| {
            super::helpers::BorderRadiusSpec::from_style_with_box(style, box_node.width, box_node.height)
        });

        // 根据 background-clip 决定背景绘制区域
        // R4296：inline 非原子盒垂直外延（padding/border 渲染于行盒之外，CSS2 §10.8.1；
        // taffy 布局已归零故 box_node.height 是行盒高）——border-box 背景区域按外延绘制。
        // R4297：外延量改缺失量口径（box 字段差值，防 taffy 已含 border 双计）。
        // default-off（见 inline_bleed_enabled 字段文档）。
        let (bleed_top, bleed_bottom) = if self.inline_bleed_enabled {
            super::helpers::inline_box_vertical_bleed(style, box_node)
        } else {
            (0.0, 0.0)
        };
        // R4528：背景**色**按最后一层 clip 绘制（css-backgrounds-3；单层页等价 vec[0]）。
        let color_clip = style.background_clip.last();
        let (mut clip_x, mut clip_y, mut clip_w, mut clip_h) = match color_clip {
            // R3908：border-area 的背景**色**按 border-box 绘制（环带裁剪只作用于背景
            // 图像——chromium bg-color 仍铺满 painting area，border 绘其上遮盖 padding 区）。
            Some(BackgroundClipComputedValue::BorderBox | BackgroundClipComputedValue::BorderArea) => (
                abs_x,
                abs_y - bleed_top,
                box_node.width,
                box_node.height + bleed_top + bleed_bottom,
            ),
            Some(BackgroundClipComputedValue::PaddingBox) => (
                abs_x + box_node.border_left,
                abs_y + box_node.border_top,
                box_node.width - box_node.border_left - box_node.border_right,
                box_node.height - box_node.border_top - box_node.border_bottom,
            ),
            Some(BackgroundClipComputedValue::ContentBox) => (
                abs_x + box_node.border_left + box_node.padding_left,
                abs_y + box_node.border_top + box_node.padding_top,
                box_node.content_width,
                box_node.content_height,
            ),
            Some(BackgroundClipComputedValue::Text) | None => {
                // background-clip: text — 暂按 content-box 处理
                (
                    abs_x + box_node.border_left + box_node.padding_left,
                    abs_y + box_node.border_top + box_node.padding_top,
                    box_node.content_width,
                    box_node.content_height,
                )
            }
        };

        // R1672：CSS 表模型 §17.1.1 — caption 在 table box **外部**（独立盒附在 table 上下），
        // table 背景只覆盖 table box（即 row group 网格），不覆盖 caption 行。ZW 此前把 table
        // LayoutBox.height 当含 caption（layout 给 table h = caption + body），bg 涂满含 caption 行，
        // 致窄 caption 右侧的 caption 行错显 table bg（应显祖先 bg）。诊断源 = floats-wrap-bfc-006
        //（BFC float-avoid 正常——table 正确避 float 至 x=78；52% diff 主因 = 本 table-bg-over-caption
        // 副作用 + 残余 caption 细节）。此处按 caption-side 排除 top/bottom caption 行的 bg rect。
        if matches!(style.display, DisplayValue::Table | DisplayValue::InlineTable) {
            use zero_style_system::property::CaptionSideValue;
            let (mut cap_top, mut cap_bottom) = (0.0_f32, 0.0_f32);
            for c in &box_node.children {
                let Some(id) = c.node_id else { continue };
                let Some(s) = styles.get(&id) else { continue };
                if s.display == DisplayValue::TableCaption {
                    if matches!(s.caption_side, CaptionSideValue::Bottom) {
                        cap_bottom += c.height;
                    } else {
                        cap_top += c.height;
                    }
                }
            }
            if cap_top > 0.0 || cap_bottom > 0.0 {
                clip_y += cap_top;
                clip_h = (clip_h - cap_top - cap_bottom).max(0.0);
            }
        }

        // R4354（css-backgrounds-3 §3.1 attachment:local；chromium probe/oracle 像素实证）：
        // local 背景（color 与 image 同规）属滚动容器的 scrolled contents——绘制区域被
        // contents clip（padding 盒；rounded 盒取内圆角曲线）裁剪，且滚动外露区须有背景
        //（扩展段 union）。probe/oracle 实证三形态：
        // ① image-1 oracle 虚线 border 缝隙全白——clip=border-box 亦被裁到 padding 盒；
        // ② color-4 oracle 圆 d=280 = rounded padding box（内半径 = outer − border）——
        //    clip=border-box 的 local 背景圆收进 padding 曲线；
        // ③ color-6/chromium = content 圆 d=200（content-edge 半径 = outer − border − padding），
        //    滚动扩展段不出 rounded 曲线（circle ⊆ 静态盒，扩展部分全被曲线裁掉）。
        // 门 = 任意图层 local + 滚动容器 + 实际可滚动溢出（helper）；scroll attachment 的
        // 背景恒静态盒（probe2 v1 vs v2 对照）。无圆角时 = union(clip, 扩展段) ∩ padding 盒。
        let mut radii_override: Option<super::helpers::BorderRadiusSpec> = None;
        if style
            .background_attachment
            .iter()
            .any(|a| matches!(a, BackgroundAttachmentComputedValue::Local))
            && let Some((lx, ly, lw, lh)) =
                self.local_scrolled_paint_extension(box_node, style, abs_x, abs_y, clip_x, clip_y, clip_w, clip_h)
        {
            if radii.is_zero() {
                // 无圆角：union(静态 clip, 扩展段) 再整体裁进 padding 盒窗口。
                let ux = clip_x.min(lx);
                let uy = clip_y.min(ly);
                let ur = (clip_x + clip_w).max(lx + lw);
                let ub = (clip_y + clip_h).max(ly + lh);
                let (px0, py0) = (abs_x + box_node.border_left, abs_y + box_node.border_top);
                let px1 = px0 + (box_node.width - box_node.border_left - box_node.border_right).max(0.0);
                let py1 = py0 + (box_node.height - box_node.border_top - box_node.border_bottom).max(0.0);
                clip_x = ux.max(px0);
                clip_y = uy.max(py0);
                clip_w = (ur.min(px1) - clip_x).max(0.0);
                clip_h = (ub.min(py1) - clip_y).max(0.0);
            } else {
                // 有圆角：rounded contents-clip 曲线内的绘制——扩展段不出曲线，矩形取
                // padding/content 盒，半径按越过的边宽递减（css-backgrounds-3 §5.5）。
                let inner = |r: f32, cut: f32| (r - cut).max(0.0);
                let clamp_half = |r: f32, w: f32, h: f32| r.min((w.min(h) / 2.0).max(0.0));
                match color_clip {
                    Some(BackgroundClipComputedValue::ContentBox | BackgroundClipComputedValue::Text) => {
                        let w = box_node.content_width;
                        let h = box_node.content_height;
                        let cut = box_node.border_left.max(box_node.border_top)
                            + box_node.padding_left.max(box_node.padding_top);
                        radii_override = Some(super::helpers::BorderRadiusSpec {
                            top_left: clamp_half(inner(radii.top_left, cut), w, h),
                            top_right: clamp_half(inner(radii.top_right, cut), w, h),
                            bottom_right: clamp_half(inner(radii.bottom_right, cut), w, h),
                            bottom_left: clamp_half(inner(radii.bottom_left, cut), w, h),
                            // R5341：滚动扩展段内圆角垂直轴同式递减（FIXME：content 盒
                            // 椭圆角越界裁剪的逐轴钳制细化，无 corpus 驱动案）。
                            ry: radii.ry.map(|r| clamp_half(inner(r, cut), w, h)),
                        });
                    }
                    _ => {
                        let w = (box_node.width - box_node.border_left - box_node.border_right).max(0.0);
                        let h = (box_node.height - box_node.border_top - box_node.border_bottom).max(0.0);
                        let cut = box_node.border_left.max(box_node.border_top);
                        radii_override = Some(super::helpers::BorderRadiusSpec {
                            top_left: clamp_half(inner(radii.top_left, cut), w, h),
                            top_right: clamp_half(inner(radii.top_right, cut), w, h),
                            bottom_right: clamp_half(inner(radii.bottom_right, cut), w, h),
                            bottom_left: clamp_half(inner(radii.bottom_left, cut), w, h),
                            ry: radii.ry.map(|r| clamp_half(inner(r, cut), w, h)),
                        });
                        clip_x = abs_x + box_node.border_left;
                        clip_y = abs_y + box_node.border_top;
                        clip_w = w;
                        clip_h = h;
                    }
                }
            }
        }

        // R1359：nested-spanner wrapper 按列区域涂 bg（排除列间隙 + 末列末段 section）。
        // PIL 实证（004a）：wrapper bg 整宽涂覆盖 16px gap（应露 article green）+ 末列 section c
        // （block3 overflow 应露 article green）。改为逐列 fill：col0..col_{n-2} 全高，末列 capped_h−c。
        // 仅无圆角（radii.is_zero）走分段；有圆角回落正常单 rounded_rect（此类 wrapper 经 no_box
        // gate 无 border，圆角罕见）。wrapper 经 no_box gate 无 border/padding，region offset 直接从
        // abs_x（box origin = content origin）起。
        if box_node.is_nested_spanner_wrapper && !box_node.nested_spanner_col_bg.is_empty() && radii.is_zero() {
            let bg = resolve_color_current(&style.background_color, &style.color);
            for &(offset, rw, rh) in &box_node.nested_spanner_col_bg {
                self.primitives.add_fill(Rect::new(abs_x + offset, abs_y, rw, rh), bg);
            }
            return;
        }

        // R4248（CSS Borders 4 §corner-shaping）：非全 round 时背景按形角多边形填充
        //（形状替代圆角语义；path_fill 光栅化支持任意凸/凹多边形）。
        if let Some(verts) = super::helpers::shaped_corner_polygon(style, box_node.width, box_node.height, abs_x, abs_y)
        {
            self.primitives.add_path_fill(
                verts.into_iter().flat_map(|(x, y)| [x, y]).collect(),
                resolve_color_current(&style.background_color, &style.color),
            );
        } else if matches!(color_clip, Some(BackgroundClipComputedValue::BorderArea))
            && box_node.border_left + box_node.border_right + box_node.border_top + box_node.border_bottom > 0.5
        {
            // R4526（css-backgrounds-4 §2.1 border-area 实底色）：环带 = border-box 减
            // padding-box（4 条带，与 R3908 图像路径同几何；环外（padding/content 区）
            // 不涂背景色——clip-border-area-on-body-not-propagated：body 绿环 + 白底）。
            // 无 border：border-area ≡ 全盒（propagated-to-root 谱系：无 border 传播页
            // ref 全绿——走下方全盒臂同效，此条件仅为可读性）。
            let bg = resolve_color_current(&style.background_color, &style.color);
            let px = clip_x + box_node.border_left;
            let py = clip_y + box_node.border_top;
            let pw = clip_w - box_node.border_left - box_node.border_right;
            let ph = clip_h - box_node.border_top - box_node.border_bottom;
            if clip_w > 0.0 && py - clip_y > 0.5 {
                self.primitives
                    .add_fill(Rect::new(clip_x, clip_y, clip_w, py - clip_y), bg);
            }
            if clip_w > 0.0 && clip_y + clip_h - (py + ph) > 0.5 {
                self.primitives
                    .add_fill(Rect::new(clip_x, py + ph, clip_w, clip_y + clip_h - py - ph), bg);
            }
            if px - clip_x > 0.5 && ph > 0.0 {
                self.primitives.add_fill(Rect::new(clip_x, py, px - clip_x, ph), bg);
            }
            if clip_x + clip_w - (px + pw) > 0.5 && ph > 0.0 {
                self.primitives
                    .add_fill(Rect::new(px + pw, py, clip_x + clip_w - px - pw, ph), bg);
            }
        } else if radii.is_zero() {
            // 无圆角：简单矩形填充
            self.primitives.add_fill(
                Rect::new(clip_x, clip_y, clip_w, clip_h),
                resolve_color_current(&style.background_color, &style.color),
            );
        } else {
            // 圆角矩形：通过 add_rounded_rect 记录 DrawOp（draw_order 是默认渲染路径，
            // 直接 push 到 rounded_rects 会绕过 DrawOp 记录导致圆角背景被丢弃）。
            // R4354：local + 滚动容器时取 contents-clip 内半径（radii_override）。
            // R5203（css-backgrounds-3 #corner-shaping）：clip 内盒（padding/content）的
            // 背景**色**圆角 = 外圈半径按越过的边宽同心内缩（内曲线同 §5.5 模型；
            // cut 取轴 max 与 R4354 local 臂同式，均等边框驱动案下精确）——此前直接用
            // border-box 半径配内盒 rect，与边框带内缘（R5180 max(0, r−bw)）不同形，
            // 同一元素 default-clip 与 content-box-clip 背景不自洽
            //（background-clip-{content,padding}-box-with-border-radius-* 实证）。
            let r = radii_override.unwrap_or_else(|| {
                let cut = match color_clip {
                    Some(BackgroundClipComputedValue::PaddingBox) => box_node.border_left.max(box_node.border_top),
                    Some(BackgroundClipComputedValue::ContentBox | BackgroundClipComputedValue::Text) => {
                        box_node.border_left.max(box_node.border_top) + box_node.padding_left.max(box_node.padding_top)
                    }
                    _ => 0.0,
                };
                if cut <= 0.0 {
                    radii
                } else {
                    // R5341：padding/content 盒裁剪内半径垂直轴同式（§5.5 max(0, r−cut)）。
                    super::helpers::BorderRadiusSpec {
                        top_left: (radii.top_left - cut).max(0.0),
                        top_right: (radii.top_right - cut).max(0.0),
                        bottom_right: (radii.bottom_right - cut).max(0.0),
                        bottom_left: (radii.bottom_left - cut).max(0.0),
                        ry: radii.ry.map(|r| (r - cut).max(0.0)),
                    }
                }
            });
            // R5341（css-backgrounds-3 §5.5 椭圆角）：ry ≠ rx 时 RoundedRectPrimitive
            // 单轴圆角不足以表达（原语半径无垂直分量）——降级路径填充多边形
            //（rounded_corner_polygon_in_box 椭圆弧采样，与 R5180 边框弧带同光栅化
            // 路径）；ry == rx（常态 + kill-switch）维持圆角矩形原语逐位不变。
            let rx4 = [r.top_left, r.top_right, r.bottom_right, r.bottom_left];
            if r.ry != rx4 {
                let poly =
                    crate::paint::helpers::rounded_corner_polygon_in_box(clip_x, clip_y, clip_w, clip_h, rx4, r.ry);
                let flat: Vec<f32> = poly.into_iter().flat_map(|(x, y)| [x, y]).collect();
                self.primitives
                    .add_path_fill(flat, resolve_color_current(&style.background_color, &style.color));
            } else {
                self.primitives.add_rounded_rect(RoundedRectPrimitive {
                    rect: Rect::new(clip_x, clip_y, clip_w, clip_h),
                    color: resolve_color_current(&style.background_color, &style.color),
                    top_left_radius: r.top_left,
                    top_right_radius: r.top_right,
                    bottom_right_radius: r.bottom_right,
                    bottom_left_radius: r.bottom_left,
                });
            }
        }
    }

    /// R4519（R1473 step-2 slice ①，CSS Multicol §6.1 + css-break §4）：bordered
    /// nested-spanner wrapper 的区域×列 fragment 分段装饰。layout 侧
    /// `apply_bordered_region_fragments` 已按 cell 裁剪好每段可见矩形（wrapper
    /// border-box 相对坐标），此处仅逐段解析对应侧颜色并发射 fill——首区域
    /// top+left+right、末区域 left+right+bottom（spanner 相邻边 skip），段间透容器 bg。
    fn paint_nested_spanner_segments(&mut self, box_node: &LayoutBox, abs_x: f32, abs_y: f32, style: &ComputedStyle) {
        for seg in &box_node.nested_spanner_box_segs {
            let color = match seg.kind {
                NestedSpannerSegKind::Background => resolve_color_current(&style.background_color, &style.color),
                NestedSpannerSegKind::BorderTop => resolve_color_current(&style.border_top_color, &style.color),
                NestedSpannerSegKind::BorderRight => resolve_color_current(&style.border_right_color, &style.color),
                NestedSpannerSegKind::BorderBottom => resolve_color_current(&style.border_bottom_color, &style.color),
                NestedSpannerSegKind::BorderLeft => resolve_color_current(&style.border_left_color, &style.color),
            };
            self.primitives
                .add_fill(Rect::new(abs_x + seg.x, abs_y + seg.y, seg.w, seg.h), color);
        }
    }

    /// R4248：corner-shape 装饰裁剪窗准备（形角多边形 + 图元计数快照）。
    ///
    /// `#[inline(never)]`：多边形构造与快照的栈帧不并入 paint() 递归帧——
    /// paint 按盒树逐元素递归，深嵌套页（test_pipeline_deeply_nested_html）的
    /// 栈余量以字节计，本函数帧随装饰段返回即释放，不随元素深度嵌套。
    #[inline(never)]
    fn prepare_corner_shape_clip(&mut self, style: &ComputedStyle, box_node: &LayoutBox, abs_x: f32, abs_y: f32) {
        if style.corner_shape.is_all_round() {
            return;
        }
        let Some(polygon) = super::helpers::shaped_corner_polygon(style, box_node.width, box_node.height, abs_x, abs_y)
        else {
            return;
        };
        let counts = PrimitiveCounts::snapshot(&self.primitives);
        // 存 self 字段而非 paint() 栈局部——paint 按盒树逐元素递归，深嵌套页
        // （test_pipeline_deeply_nested_html）栈余量以字节计。
        self.corner_shape_clip = Some((polygon, counts));
    }

    /// 获取生成的渲染图元（消费 painter）。
    pub fn into_primitives(self) -> RenderPrimitives {
        self.primitives
    }

    /// 获取渲染图元引用。
    pub fn primitives(&self) -> &RenderPrimitives {
        &self.primitives
    }

    /// 查找图像固有尺寸。
    ///
    /// 通过 URL 的 hash 值查找图像的 (width, height)。
    /// 如果未找到，返回 None。
    pub(crate) fn get_image_size(&self, url_hash: u64) -> Option<(f32, f32)> {
        self.image_sizes.get(&url_hash).copied()
    }
}

/// R4104（CSS Transforms 1 §transform-box svg 豁免）：元素是否处于 inline `<svg>`
/// 子树内（沿 parent 链向上找最近 svg 元素祖先；`<svg>` 自身不算——svg 根元素的
/// CSS transform 作用于盒本身，仍走 html 通路）。
/// R5088：node 是否处于 ruby 元素子树（含 ruby 自身）。ZW ruby 用专属多行片段
/// 模型（rt/base 双行同 IFC + per-fragment bg/border 链），wrapper 背景门修正与
/// 链补录 splice 在该模型下扰动次序（rb-display-001 族 A/B 实证翻红），豁免维持
/// ruby 旧路径。
pub(crate) fn in_ruby_subtree(doc: &Document, node_id: NodeId) -> bool {
    let mut cur = Some(node_id);
    while let Some(id) = cur {
        let is_ruby = doc.get(id).is_some_and(|n| {
            matches!(&n.kind, NodeKind::Element(e)
                    if matches!(e.local_name(), "ruby" | "rt" | "rb" | "rbc" | "rtc"))
        });
        if is_ruby {
            return true;
        }
        cur = doc.parent_node(id);
    }
    false
}

pub(crate) fn in_svg_subtree(doc: &Document, node_id: NodeId) -> bool {
    let mut cur = doc.parent_node(node_id);
    while let Some(id) = cur {
        let is_svg = doc
            .get(id)
            .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name() == "svg"));
        if is_svg {
            return true;
        }
        cur = doc.parent_node(id);
    }
    false
}

/// R4277：isolate 收集决策插桩（env `ZW_URL_CHAIN_DEBUG=1` 时 dump 每元素走查
/// 结论——门禁编号/isolated；供逐案排障与 oracle 交叉验证定位）。
fn url_chain_debug(node_id: NodeId, decision: &str) {
    if std::env::var("ZW_URL_CHAIN_DEBUG").as_deref() == Ok("1") {
        eprintln!("[url-chain] node={node_id:?} -> {decision}");
    }
}

/// R4283 slice 3：两矩形的包围盒（filter region 与 function 外扩区取并）。
fn union_rects(
    a: zero_render_foundation::geometry::Rect,
    b: zero_render_foundation::geometry::Rect,
) -> zero_render_foundation::geometry::Rect {
    let x = a.origin.x.min(b.origin.x);
    let y = a.origin.y.min(b.origin.y);
    zero_render_foundation::geometry::Rect::new(
        x,
        y,
        (a.origin.x + a.size.width).max(b.origin.x + b.size.width) - x,
        (a.origin.y + a.size.height).max(b.origin.y + b.size.height) - y,
    )
}

/// R4284：isolate 元素的**子树布局边界**（相对元素 border-box 原点的
/// min_x/min_y/max_x/max_y，保守上界——含全部后代替换盒，不含文本 ink 精确界）。
///
/// 偏移算术镜像 collect/paint 走查：child 原点 = 父 padding+border + child.x/y
///（paint_node 同款），abspos/fixed 后代盒在树内同款处理。
fn subtree_layout_bounds(root: &LayoutBox) -> (f32, f32, f32, f32) {
    let mut min_x = 0.0f32;
    let mut min_y = 0.0f32;
    let mut max_x = root.width;
    let mut max_y = root.height;
    fn walk(
        box_node: &LayoutBox,
        ox: f32,
        oy: f32,
        min_x: &mut f32,
        min_y: &mut f32,
        max_x: &mut f32,
        max_y: &mut f32,
    ) {
        let x = ox + box_node.x;
        let y = oy + box_node.y;
        *min_x = min_x.min(x);
        *min_y = min_y.min(y);
        *max_x = max_x.max(x + box_node.width);
        *max_y = max_y.max(y + box_node.height);
        let cx = x + box_node.padding_left + box_node.border_left;
        let cy = y + box_node.padding_top + box_node.border_top;
        for child in &box_node.children {
            walk(child, cx, cy, min_x, min_y, max_x, max_y);
        }
    }
    let child_ox = root.padding_left + root.border_left;
    let child_oy = root.padding_top + root.border_top;
    for child in &root.children {
        walk(
            child, child_ox, child_oy, &mut min_x, &mut min_y, &mut max_x, &mut max_y,
        );
    }
    (min_x, min_y, max_x, max_y)
}

/// R4276：filter isolate 收集规格（paint 主遍前收集、主遍后旁路绘制用）。
pub(crate) struct IsolateSpec {
    /// isolate 元素节点（主遍抑制 + 子树重找）。
    node_id: NodeId,
    /// filter 链步骤（R4283 slice 3：function/url 混合按声明序，pipeline 交错应用）。
    steps: Vec<crate::paint::svg_filter_chain::FilterStep>,
    /// 主遍绝对位置（paint_node_inner 定稿——walk 算术对 inline-block/IFC 片段
    /// 盒不可达真实位置，R4277 lighting-no-light 双占位 (0,0) 实证）。
    abs: Option<(f32, f32)>,
    /// filter region（绝对坐标；None = 门禁⑤⑦未过 → 丢弃）。
    region: Option<zero_render_foundation::geometry::Rect>,
    /// 占位 ImagePrimitive / canvas_images 共享 key。
    key: u64,
}

/// R4276：布局树按 node_id 深搜找盒（paint 主遍后重找 isolate 子树根）。
fn find_layout_box_by_node(box_node: &LayoutBox, node_id: NodeId) -> Option<&LayoutBox> {
    if box_node.node_id == Some(node_id) {
        return Some(box_node);
    }
    for child in &box_node.children {
        if let Some(found) = find_layout_box_by_node(child, node_id) {
            return Some(found);
        }
    }
    None
}

/// R3938（CSS Transforms 1 §transform-attribute-specificity + SVG2 presentation
/// attributes）：收集 svg 子树内所有 CSS transform（≠None）的元素。
/// CSS 级联序 author 声明 > presentation attr；style-system 已把非法值丢弃为
/// None（`scale(invalid)` 不入 List），故此处 List 形态 = 合法覆盖值。
///
/// R4098（CSS Transforms 1 §transform-box）：每个 target 按其 `transform-box`
/// 计算参考框 (x, y, w, h)（SVG 用户单位）并把百分比 translate/origin 换算为数值：
/// - ViewBox → 最近 svg 祖先的 viewBox（无 viewBox → viewport 尺寸 attr，miss 降级）。
/// - FillBox / ContentBox → 元素自身 object bounding box（SVG content box 无 padding
///   与 fill-box 同框）。
/// - StrokeBox / BorderBox → bbox 外扩 stroke（暂近似 fill-box：ZW 无 stroke bbox
///   API；stroke 案残差归后续切片）。
///
/// R4280：收集 svg 子树内 CSS presentation 声明 → 序列化串。
/// - fill/stroke/stroke-width：V1 色值子集（R5187 起 stroke 色值 + stroke-width
///   Px≠初始 1；无声明级追踪，显式 `stroke-width: 1px` 覆盖 authored attr 不注入，
///   FIXME(decl-tracking)）。
/// - width/height：SVG2 几何属性非 auto 值。
pub(crate) fn collect_css_svg_presentation(
    doc: &Document,
    subtree_root: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    presentations: &mut Vec<(NodeId, Vec<String>)>,
    geometry: &mut Vec<(NodeId, String, String)>,
) {
    if let Some(style) = styles.get(&subtree_root) {
        let mut decls: Vec<String> = Vec::new();
        if let Some(fill) = &style.fill {
            let css_fill = fill_color_to_css(fill);
            {
                use std::io::Write as _;
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open("/tmp/t5-svg-fill.log")
                {
                    let _ = writeln!(f, "SVG-FILL node={:?} fill={}", subtree_root, css_fill);
                }
            }
            decls.push(format!("fill: {css_fill}"));
        }
        // R5187：stroke 色值（`none` 已在 apply 臂折叠为 Transparent）。
        if let Some(stroke) = &style.stroke {
            decls.push(format!("stroke: {}", fill_color_to_css(stroke)));
        }
        // R5187：stroke-width——仅 Px 且 ≠ SVG 初始 1（registry 初始值）；百分比/
        // em 等按字体/视口上下文解析留后续。
        if let zero_css_parser::values::LengthValue::Px(n) = style.stroke_width
            && n != 1.0
        {
            decls.push(format!("stroke-width: {n}px"));
        }
        if !decls.is_empty() {
            presentations.push((subtree_root, decls));
        }
        let geo =
            |geometry: &mut Vec<(NodeId, String, String)>, attr: &str, v: &zero_css_parser::values::LengthValue| {
                match v {
                    zero_css_parser::values::LengthValue::Px(px) => {
                        geometry.push((subtree_root, attr.to_string(), format!("{px}")))
                    }
                    zero_css_parser::values::LengthValue::Percentage(p) => {
                        geometry.push((subtree_root, attr.to_string(), format!("{p}%")))
                    }
                    _ => {} // em/ex 等按字体上下文解析留后续；auto 不注入
                }
            };
        let mut geo_push = |attr: &str, v: &zero_css_parser::values::LengthValue| {
            geo(geometry, attr, v);
        };
        // R4278 门禁：仅当元素**无 authored attr** 时注入——计算 width 是布局解析值
        //（svg 根可能 ≠ authored attr，view-box-nested 外层 svg 400 vs attr 200 实证），
        // 注入会覆盖 authored 几何致整块错位。authored attr 优先（CSS 覆盖 authored
        // 需声明级追踪，留后续切片）。
        let elem_has_attr = |attr: &str| -> bool {
            doc.get(subtree_root).is_some_and(|n| match &n.kind {
                NodeKind::Element(e) => e.get_attribute(attr).is_some(),
                _ => false,
            })
        };
        if !elem_has_attr("width") && !matches!(style.width, zero_css_parser::values::LengthValue::Auto) {
            geo_push("width", &style.width);
        }
        if !elem_has_attr("height") && !matches!(style.height, zero_css_parser::values::LengthValue::Auto) {
            geo_push("height", &style.height);
        }
    }
    for child in doc.child_nodes(subtree_root) {
        collect_css_svg_presentation(doc, child, styles, presentations, geometry);
    }
}

/// R4280：ColorValue → svg presentation 色串（currentColor 落 black——元素 color
/// 继承解析留后续；alpha<255 → rgba）。
fn fill_color_to_css(fill: &zero_css_parser::values::ColorValue) -> String {
    let c = crate::paint::color::color_value_to_render(fill);
    if c.a == 255 {
        format!("rgb({}, {}, {})", c.r, c.g, c.b)
    } else {
        format!("rgba({}, {}, {}, {:.3})", c.r, c.g, c.b, c.a as f32 / 255.0)
    }
}

/// R4280：把 CSS presentation 声明注入序列化源（R5187 起 fill/stroke/stroke-width
/// 逐元素聚合为声明组一次合并）。定位见 [`locate_element_open_tag`]。
pub(crate) fn apply_css_svg_presentation_to_source(
    source: &str,
    presentations: &[(NodeId, Vec<String>)],
    geometry: &[(NodeId, String, String)],
    doc: &Document,
) -> String {
    let mut out = source.to_string();
    for (node_id, decls) in presentations {
        if let Some(new_source) = rewrite_presentation_for_node(&out, *node_id, decls, doc) {
            out = new_source;
        }
    }
    for (node_id, attr, value) in geometry {
        if std::env::var("ZW_URL_CHAIN_DEBUG").as_deref() == Ok("1") {
            eprintln!("[url-chain] geo-inject node={node_id:?} {attr}={value}");
        }
        if let Some(new_source) = rewrite_geometry_attr_for_node(&out, *node_id, attr, value, doc) {
            out = new_source;
        }
    }
    out
}

/// R4280：注入/改写 svg 元素开标签的几何 attr（width/height——authored attr 被
/// CSS 声明覆盖，SVG2 geometry properties 语义）。
fn rewrite_geometry_attr_for_node(
    source: &str,
    node_id: NodeId,
    attr: &str,
    value: &str,
    doc: &Document,
) -> Option<String> {
    let node = doc.get(node_id)?;
    let NodeKind::Element(elem) = &node.kind else {
        return None;
    };
    let tag = elem.local_name().to_string();
    // R5187：定位去属性序依赖（见 locate_element_open_tag 注）。
    let (lt, tag_end) = locate_element_open_tag(
        source,
        &tag,
        elem.get_attribute("id").as_deref(),
        elem.get_attribute("class").as_deref(),
        true,
    )?;
    let tag_text = &source[lt..=tag_end];
    let attr_pattern = format!("{attr}=\"");
    let new_tag = if let Some(apos) = tag_text.find(&attr_pattern) {
        let vstart = apos + attr_pattern.len();
        let vend_rel = tag_text[vstart..].find('"')?;
        let vend = vstart + vend_rel;
        format!("{}{}{}", &tag_text[..vstart], value, &tag_text[vend..])
    } else if let Some(stripped) = tag_text.strip_suffix("/>") {
        format!("{stripped} {attr}=\"{value}\"/>")
    } else {
        format!("{} {attr}=\"{value}\">", &tag_text[..tag_text.len() - 1])
    };
    Some(format!("{}{}{}", &source[..lt], new_tag, &source[tag_end + 1..]))
}

/// R5187：在序列化文本中定位元素开标签 span（含 '>'）。指纹 = id/class **属性
/// 全文**（`id="v"` / `class="v"`，v 为 authored attr 原文），在候选开标签内任意
/// 位置匹配——去 R4280 V1 的「class 紧跟标签名」属性序依赖（`<rect x=.. class="s">`
/// 实证失配 → fill/geometry/transform 注入集体静默丢失，border-shape-shadow 判例
/// ref 侧全黑根因）。id 优先于 class；有指纹而无候选匹配 → None（静默跳过，与
/// V1 一致）；无指纹时 fallback_first = 取首个同标签开标签（根/无标识元素），
/// false = None（transform 域「无声明勿动」语义）。候选 `<tag` 后一字符须非字母
/// 数字及 `-_:`（防 `<rect` 误配 `<rectX`）；属性值含 '>' 时按首个 '>' 截断为
/// V1 既有局限，不变更。
pub(crate) fn locate_element_open_tag(
    source: &str,
    tag: &str,
    id: Option<&str>,
    class: Option<&str>,
    fallback_first: bool,
) -> Option<(usize, usize)> {
    let fingerprint = id
        .map(|v| format!(r#"id="{v}""#))
        .or_else(|| class.map(|v| format!(r#"class="{v}""#)));
    let prefix = format!("<{tag}");
    let mut scan = 0;
    while let Some(rel) = source[scan..].find(&prefix) {
        let lt = scan + rel;
        scan = lt + prefix.len();
        if source[scan..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ':')
        {
            continue;
        }
        let Some(gt_rel) = source[lt..].find('>') else {
            continue;
        };
        let tag_end = lt + gt_rel;
        if let Some(fp) = &fingerprint {
            if source[lt..=tag_end].contains(fp) {
                return Some((lt, tag_end));
            }
        } else if fallback_first {
            return Some((lt, tag_end));
        }
    }
    None
}

/// R4280/R5187：把该元素 CSS presentation 声明（fill/stroke/stroke-width）合并进
/// 序列化源中其开标签的 style attr（usvg 采纳 style presentation > attr，与 CSS
/// 优先级语义一致）。定位经 [`locate_element_open_tag`]。
fn rewrite_presentation_for_node(source: &str, node_id: NodeId, decls: &[String], doc: &Document) -> Option<String> {
    let node = doc.get(node_id)?;
    let NodeKind::Element(elem) = &node.kind else {
        return None;
    };
    let tag = elem.local_name().to_string();
    let (lt, tag_end) = locate_element_open_tag(
        source,
        &tag,
        elem.get_attribute("id").as_deref(),
        elem.get_attribute("class").as_deref(),
        true,
    )?;
    let tag_text = &source[lt..=tag_end];
    let new_tag = merge_style_decls_in_tag(tag_text, decls);
    Some(format!("{}{}{}", &source[..lt], new_tag, &source[tag_end + 1..]))
}

/// R4280：开标签文本内逐条合并声明进 style attr（无 style attr 则新增；同名
/// 属性声明替换、其余保留——与 CSS「后者覆盖」级联语义一致）。同名判定带属性名
/// 边界（`stroke` 不得误配 `stroke-width`，`fill` 不得误配 `transform: fill-box`）。
pub(crate) fn merge_style_decls_in_tag(tag_text: &str, decls: &[String]) -> String {
    let mut current = tag_text.to_string();
    for decl in decls {
        let Some(colon) = decl.find(':') else {
            continue;
        };
        let prop = decl[..colon].trim().to_ascii_lowercase();
        if prop.is_empty() {
            continue;
        }
        let decl_text = format!("{prop}: {}", decl[colon + 1..].trim());
        // 属性名边界：声明名 = prop 且随後即 ':'（允许冒号前空白）。
        let is_same_prop = |dt: &str| {
            let lower = dt.to_ascii_lowercase();
            lower.starts_with(&prop) && lower[prop.len()..].trim_start().starts_with(':')
        };
        let mut merged_tag = current.clone();
        if let Some(spos) = merged_tag.find("style=\"") {
            let vstart = spos + "style=\"".len();
            let Some(vend_rel) = merged_tag[vstart..].find('"') else {
                continue;
            };
            let vend = vstart + vend_rel;
            let style_val = &merged_tag[vstart..vend];
            // 已有同名声明 → 替换；否则前插。
            let merged = if style_val.split(';').any(|d| is_same_prop(d.trim())) {
                let mut repl = String::new();
                for d in style_val.split(';') {
                    let dt = d.trim();
                    if is_same_prop(dt) {
                        repl.push_str(&decl_text);
                    } else if !dt.is_empty() {
                        repl.push_str(dt);
                    }
                    repl.push_str("; ");
                }
                repl.trim_end_matches("; ").to_string()
            } else {
                format!("{decl_text}; {style_val}")
            };
            merged_tag = format!("{}style=\"{}\"{}", &merged_tag[..spos], merged, &merged_tag[vend + 1..]);
        } else if let Some(stripped) = merged_tag.strip_suffix("/>") {
            merged_tag = format!("{stripped} style=\"{decl_text}\"/>");
        } else {
            merged_tag = format!("{} style=\"{decl_text}\">", &merged_tag[..merged_tag.len() - 1]);
        }
        current = merged_tag;
    }
    current
}

/// R5125（filter-effects-1 §7.1）：CSS `filter` 声明的计算值注入 SVG 序列化源。
/// 样式规则形式的 filter 不进 DOM attr（序列化文本无从携带，drop-shadow-
/// currentcolor-dynamic-002 阴影整体缺失实证）；inline style 的 authored 声明
/// 又绕过 R5124 attr 改写且 color-mix 等 usvg 不可解析（invalidation-css-
/// dropshadow-002 无阴影实证）。注入 = 计算值序列化为 filter presentation attr
///（drop-shadow 颜色按元素计算 color 经 `resolve_color_current` 解析
/// currentcolor/color-mix，css-color-4 §resolving）+ 剥离 style attr 中的 filter
/// 声明（usvg style attr 优先级高于 presentation attr）。kill-switch 共用
/// ZW_SVG_FILTER_FN=0（只注入不改写会走 usvg 函数形式缺陷路径，等价旧行为）。
pub(crate) fn apply_css_computed_filters_to_source(
    source: &str,
    doc: &Document,
    subtree_root: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> String {
    if std::env::var("ZW_SVG_FILTER_FN").as_deref() == Ok("0") {
        return source.to_string();
    }
    let mut filters: Vec<(NodeId, String)> = Vec::new();
    collect_css_svg_filters(doc, subtree_root, styles, &mut filters);
    let mut out = source.to_string();
    for (node_id, value) in filters {
        if let Some(next) = apply_css_svg_filter_for_node(&out, node_id, &value, doc, subtree_root) {
            out = next;
        }
    }
    out
}

/// 子树遍历收集带 CSS filter 声明的元素（全 None 视为无声明）。
fn collect_css_svg_filters(
    doc: &Document,
    node_id: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    out: &mut Vec<(NodeId, String)>,
) {
    if let Some(st) = styles.get(&node_id)
        && !st.filter.is_empty()
        && !st.filter.iter().all(|v| matches!(v, FilterComputedValue::None))
        && let Some(s) = serialize_computed_filter_list(&st.filter, &st.color)
    {
        out.push((node_id, s));
    }
    for child in doc.child_nodes(node_id) {
        collect_css_svg_filters(doc, child, styles, out);
    }
}

/// FilterComputedValue 列表 → filter 函数列表文本（attr 形式）。无可序列化项
/// → `None`（不注入）。数值单位：blur/offsets px、hue-rotate deg、其余为 number
///（filter-effects-1 §7.1 函数参数语法）。
fn serialize_computed_filter_list(
    list: &[FilterComputedValue],
    element_color: &zero_css_parser::values::ColorValue,
) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for v in list {
        match v {
            FilterComputedValue::None => {}
            FilterComputedValue::Blur(n) => {
                parts.push(format!("blur({}px)", crate::paint::svg_filter_functions::fmt_num(*n)))
            }
            FilterComputedValue::Brightness(n) => parts.push(format!(
                "brightness({})",
                crate::paint::svg_filter_functions::fmt_num(*n)
            )),
            FilterComputedValue::Contrast(n) => {
                parts.push(format!("contrast({})", crate::paint::svg_filter_functions::fmt_num(*n)))
            }
            FilterComputedValue::Grayscale(n) => parts.push(format!(
                "grayscale({})",
                crate::paint::svg_filter_functions::fmt_num(*n)
            )),
            FilterComputedValue::HueRotate(n) => parts.push(format!(
                "hue-rotate({}deg)",
                crate::paint::svg_filter_functions::fmt_num(*n)
            )),
            FilterComputedValue::Invert(n) => {
                parts.push(format!("invert({})", crate::paint::svg_filter_functions::fmt_num(*n)))
            }
            FilterComputedValue::Opacity(n) => {
                parts.push(format!("opacity({})", crate::paint::svg_filter_functions::fmt_num(*n)))
            }
            FilterComputedValue::Saturate(n) => {
                parts.push(format!("saturate({})", crate::paint::svg_filter_functions::fmt_num(*n)))
            }
            FilterComputedValue::Sepia(n) => {
                parts.push(format!("sepia({})", crate::paint::svg_filter_functions::fmt_num(*n)))
            }
            FilterComputedValue::DropShadow(x, y, b, c) => {
                let col = resolve_color_current(c, element_color);
                let f = crate::paint::svg_filter_functions::fmt_num;
                parts.push(format!(
                    "drop-shadow({}px {}px {}px {})",
                    f(*x),
                    f(*y),
                    f(*b),
                    render_color_to_css(col)
                ));
            }
            // HTML isolate 路径存储去 `#` 的 fragment，此处还原引用形式。
            FilterComputedValue::Url(r) => parts.push(format!("url(#{})", r.trim().trim_start_matches('#'))),
        }
    }
    if parts.is_empty() { None } else { Some(parts.join(" ")) }
}

/// Color → css 色串（alpha=255 → rgb()，否则 rgba()；与 fill 注入同款格式，
/// usvg/R5124 flood_color_attrs 均可回解析）。
fn render_color_to_css(c: Color) -> String {
    if c.a == 255 {
        format!("rgb({}, {}, {})", c.r, c.g, c.b)
    } else {
        format!("rgba({}, {}, {}, {:.3})", c.r, c.g, c.b, c.a as f32 / 255.0)
    }
}

/// R5125：单节点注入——剥离 style attr 中 filter 声明后设 filter presentation
/// attr（CSS 声明覆盖 authored attr 的级联语义；attr 设置复用 R4280 几何 attr
/// 注入的定位 + set/replace 机制）。
fn apply_css_svg_filter_for_node(
    source: &str,
    node_id: NodeId,
    value: &str,
    doc: &Document,
    subtree_root: NodeId,
) -> Option<String> {
    let stripped = strip_style_filter_decl(source, node_id, doc, subtree_root);
    // 无效 url 引用 → 整个 filter 属性忽略：只剥离 CSS 声明，不注入 attr
    //（注入悬垂引用会触发 usvg 的 SVG 1.1「元素不渲染」语义，filter-invalid 实证）。
    if !filter_url_refs_resolve(source, value) {
        return Some(stripped);
    }
    rewrite_geometry_attr_for_node(&stripped, node_id, "filter", value, doc)
}

/// R5125（filter-effects-1 §7.1 #typedef-filter-url）：url 项引用有效性——引用
/// 不存在或指向非 `<filter>` 元素 → 整个 filter 属性忽略（元素按无 filter 绘制）。
/// 只认 `url(#frag)` 形式（serialize_computed_filter_list 的唯一产物形态），
/// 任一项无效即整体无效。
fn filter_url_refs_resolve(source: &str, value: &str) -> bool {
    let mut rest = value;
    while let Some(pos) = rest.find("url(#") {
        let after = &rest[pos + 5..];
        let Some(close) = after.find(')') else {
            return false;
        };
        if !svg_source_has_filter_id(source, after[..close].trim()) {
            return false;
        }
        rest = &after[close + 1..];
    }
    true
}

/// source 中是否存在 `id="{frag}"` 的 `<filter>` 开标签（单/双引号均可）。
/// `<filter` 须后随空白、`>` 或 `/`（排除 `<filters` 等标签名前缀）。
fn svg_source_has_filter_id(source: &str, frag: &str) -> bool {
    let needle_d = format!("id=\"{frag}\"");
    let needle_s = format!("id='{frag}'");
    let mut from = 0usize;
    while let Some(rel) = source[from..].find("<filter") {
        let start = from + rel;
        let after = &source[start + "<filter".len()..];
        if !after.starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/') {
            from = start + 1;
            continue;
        }
        let tag_end = source[start..].find('>').map_or(source.len(), |e| start + e);
        let tag = &source[start..tag_end];
        if tag.contains(&needle_d) || tag.contains(&needle_s) {
            return true;
        }
        from = tag_end;
    }
    false
}

/// 剥离元素开标签 style attr 中的 `filter: ...` 声明（精确匹配 `filter:` 前缀，
/// `backdrop-filter:` 不受影响）；声明清空则整体移除 style attr。无 style attr
/// 或无 filter 声明 → 原文返回。
fn strip_style_filter_decl(source: &str, node_id: NodeId, doc: &Document, subtree_root: NodeId) -> String {
    let Some((lt, tag_end)) = locate_svg_open_tag(source, node_id, doc, subtree_root) else {
        return source.to_string();
    };
    let tag_text = &source[lt..=tag_end];
    let Some(new_tag) = strip_style_filter_decl_in_tag(tag_text) else {
        return source.to_string();
    };
    format!("{}{}{}", &source[..lt], new_tag, &source[tag_end + 1..])
}

/// 开标签文本内剥离 style attr 的 filter 声明。无变化 → `None`。
fn strip_style_filter_decl_in_tag(tag_text: &str) -> Option<String> {
    let spos = tag_text.find("style=\"")?;
    let vstart = spos + "style=\"".len();
    let vend_rel = tag_text[vstart..].find('"')?;
    let vend = vstart + vend_rel;
    let style_val = &tag_text[vstart..vend];
    let mut kept: Vec<&str> = Vec::new();
    let mut dropped = false;
    for d in style_val.split(';') {
        let dt = d.trim();
        if dt.to_ascii_lowercase().starts_with("filter:") {
            dropped = true;
        } else if !dt.is_empty() {
            kept.push(dt);
        }
    }
    if !dropped {
        return None;
    }
    let new_tag = if kept.is_empty() {
        // style 声明清空 → 整个 attr 移除（含前置空白）。
        let mut start = spos;
        while start > 0 && tag_text[..start].ends_with(|c: char| c.is_ascii_whitespace()) {
            start -= 1;
        }
        format!("{}{}", &tag_text[..start], &tag_text[vend + 1..])
    } else {
        format!(
            "{}style=\"{}\"{}",
            &tag_text[..spos],
            kept.join("; "),
            &tag_text[vend + 1..]
        )
    };
    Some(new_tag)
}

/// 定位元素开标签文本 span（`[lt, tag_end]` 含两端；id/class 指纹，子树根退化
/// 为首个同标签——与 R4280 fill/geometry 注入同一指纹近似）。
fn locate_svg_open_tag(source: &str, node_id: NodeId, doc: &Document, subtree_root: NodeId) -> Option<(usize, usize)> {
    let node = doc.get(node_id)?;
    let NodeKind::Element(elem) = &node.kind else {
        return None;
    };
    let tag = elem.local_name().to_string();
    let needle = if node_id == subtree_root {
        format!("<{tag}")
    } else if let Some(id) = elem.get_attribute("id") {
        format!(r#"<{tag} id="{id}""#)
    } else if let Some(cls) = elem.get_attribute("class") {
        let first = cls.split_whitespace().next().unwrap_or("");
        format!(r#"<{tag} class="{first}"#)
    } else {
        format!("<{tag}")
    };
    let pos = source.find(&needle)?;
    let gt_rel = source[pos..].find('>')?;
    let tag_end = pos + gt_rel;
    let lt = source[pos..=tag_end].rfind('<').map(|r| pos + r).unwrap_or(pos);
    Some((lt, tag_end))
}

#[cfg(test)]
mod r5125_computed_filter_inject_tests {
    use super::*;

    #[test]
    fn drop_shadow_currentcolor_resolves_to_element_color() {
        let list = vec![FilterComputedValue::DropShadow(
            50.0,
            0.0,
            0.0,
            zero_css_parser::values::ColorValue::CurrentColor,
        )];
        let out = serialize_computed_filter_list(&list, &zero_css_parser::values::ColorValue::Rgba(0, 128, 0, 255))
            .expect("serialized");
        assert_eq!(out, "drop-shadow(50px 0px 0px rgb(0, 128, 0))");
    }

    #[test]
    fn drop_shadow_color_mix_resolves_via_element_color() {
        // color-mix(in srgb, currentcolor 100%, black) @ color=lime → lime。
        let mix =
            zero_css_parser::values::parse_color("color-mix(in srgb, currentcolor 100%, black)").expect("mix parsed");
        let list = vec![FilterComputedValue::DropShadow(50.0, 0.0, 0.0, mix)];
        let out = serialize_computed_filter_list(&list, &zero_css_parser::values::ColorValue::Rgba(0, 255, 0, 255))
            .expect("serialized");
        assert_eq!(out, "drop-shadow(50px 0px 0px rgb(0, 255, 0))");
    }

    #[test]
    fn mixed_list_with_url_and_none() {
        let list = vec![
            FilterComputedValue::Url("f".to_string()),
            FilterComputedValue::None,
            FilterComputedValue::Blur(2.5),
        ];
        let out = serialize_computed_filter_list(&list, &zero_css_parser::values::ColorValue::Rgba(0, 0, 0, 255))
            .expect("serialized");
        assert_eq!(out, "url(#f) blur(2.5px)");
    }

    #[test]
    fn all_none_yields_no_injection() {
        let list = vec![FilterComputedValue::None];
        assert_eq!(
            serialize_computed_filter_list(&list, &zero_css_parser::values::ColorValue::Rgba(0, 0, 0, 255)),
            None
        );
    }

    #[test]
    fn strip_style_filter_decl_preserves_other_decls() {
        let tag = r#"<rect width="50" style="filter: drop-shadow(1px 2px 0px red); color: rgb(0, 255, 0)"></rect>"#;
        let out = strip_style_filter_decl_in_tag(tag).expect("stripped");
        assert!(out.contains(r#"style="color: rgb(0, 255, 0)""#), "{out}");
        assert!(!out.contains("drop-shadow"), "{out}");
        // backdrop-filter 声明不受影响。
        let tag2 = r#"<div style="backdrop-filter: blur(2px); filter: none"></div>"#;
        let out2 = strip_style_filter_decl_in_tag(tag2).expect("stripped");
        assert!(out2.contains("backdrop-filter: blur(2px)"), "{out2}");
        assert!(!out2.contains("filter: none"), "{out2}");
    }

    #[test]
    fn strip_removes_empty_style_attr() {
        let tag = r#"<rect style="filter: blur(1px)"/>"#;
        let out = strip_style_filter_decl_in_tag(tag).expect("stripped");
        assert_eq!(out, r#"<rect/>"#);
    }

    #[test]
    fn strip_noop_without_filter_decl() {
        let tag = r#"<rect style="fill: red"></rect>"#;
        assert_eq!(strip_style_filter_decl_in_tag(tag), None);
        let tag2 = r#"<rect fill="red"></rect>"#;
        assert_eq!(strip_style_filter_decl_in_tag(tag2), None);
    }

    #[test]
    fn url_ref_resolves_against_source_filters() {
        let src = r#"<svg xmlns="http://www.w3.org/2000/svg"><defs><filter id="f"><feGaussianBlur stdDeviation="1"/></filter></defs><rect width="10" height="10"/></svg>"#;
        assert!(filter_url_refs_resolve(src, "url(#f)"));
        // 引用不存在 → 整个 filter 属性忽略（filter-effects-1 §7.1）。
        assert!(!filter_url_refs_resolve(src, "url(#not-found)"));
        // 指向非 filter 元素 → 同样无效。
        let grad = r#"<svg xmlns="http://www.w3.org/2000/svg"><linearGradient id="g"/></svg>"#;
        assert!(!filter_url_refs_resolve(grad, "url(#g)"));
        // 混合列表任一 url 项无效 → 整体无效。
        assert!(!filter_url_refs_resolve(src, "blur(2px) url(#not-found)"));
        // 无 url 项（纯函数列表）不受影响。
        assert!(filter_url_refs_resolve(src, "blur(2px) drop-shadow(1px 1px 0px red)"));
        // 单引号 id 形式。
        let single = "<svg><filter id='q'/></svg>";
        assert!(filter_url_refs_resolve(single, "url(#q)"));
    }
}

pub(crate) fn collect_css_transforms(
    doc: &Document,
    subtree_root: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    viewport: Option<(f32, f32)>,
    out: &mut Vec<(NodeId, String)>,
) {
    if let Some(st) = styles.get(&subtree_root)
        && (st.transform != zero_css_parser::values::TransformValue::None
            || st.individual_translate.is_some()
            || st.individual_rotate.is_some()
            || st.individual_scale.is_some())
    {
        // 参考框 + origin 换算（CSS Transforms 1 §transform-box / §transform-origin）。
        let font_size_px = zero_style_system::computed::resolve_length(&st.font_size, 16.0, None, None) as f32;
        let ref_box = match st.transform_box {
            zero_style_system::TransformBoxValue::ViewBox => svg_viewbox_of(doc, subtree_root, viewport),
            // FillBox/ContentBox：SVG 元素无 padding，content-box = fill-box。
            zero_style_system::TransformBoxValue::FillBox | zero_style_system::TransformBoxValue::ContentBox => {
                svg_element_bbox(doc, subtree_root)
            }
            // R4099：StrokeBox/BorderBox = object bbox 外扩 stroke-width/2（SVG2
            // §TermStrokeBoundingBox；dash array 不影响 stroke bbox）。
            // R5187：宽取**子树最大计算 stroke-width**（容器 g/a 的 stroke bbox 由子
            // 形状描边并集决定，SVG2 同名定义；旧取 target 自身宽——g 无声明落初始
            // 1px，stroke-box-mutation-003/004 中心 (119.5,99.5) 实证错 9.5px；描边
            // 经 R5187 注入真实渲染后错位显形超模糊阈）。stroke:none 仍计入（V1 近
            // 似，FIXME(stroke-none-bbox)）。
            zero_style_system::TransformBoxValue::StrokeBox | zero_style_system::TransformBoxValue::BorderBox => {
                svg_element_bbox(doc, subtree_root).map(|(x, y, w, h)| {
                    let half = subtree_max_stroke_width(doc, subtree_root, styles, font_size_px) / 2.0;
                    (x - half, y - half, w + half * 2.0, h + half * 2.0)
                })
            }
        };
        // transform-origin：百分比按参考框换算，px 按用户单位直读。
        let resolve_origin = |v: &zero_css_parser::values::LengthValue, base: f32| -> f32 {
            match v {
                zero_css_parser::values::LengthValue::Percentage(p) => {
                    ref_box.map_or(0.0, |_| (*p / 100.0 * base as f64) as f32)
                }
                other => {
                    // view-box 模式下 origin 相对参考框原点：chromium 语义 = 参考框原点 +
                    // origin（viewBox min-x/min-y 偏移）。其余模式偏移为零（origin 相对框自身）。
                    zero_style_system::computed::resolve_length(other, font_size_px as f64, None, None) as f32
                }
            }
        };
        // R4109（CSS Transforms 1 §transform-origin）：SVG 元素（无关联 CSS 布局盒）的
        // transform-origin **初始 used value = 0 0**（参考框左上角），非 50% 50%。style-system
        // 无声明位，以 Percentage(50)/Percentage(50) 初始签名为判据（svg 子树内 author 显式
        // 声明 50% 50% 的形态在 corpus 未出现；显式 px/百分比值不受影响）。
        // driving: fill-box-001 target1（无显式 origin + transform-box:fill-box + rotate(90deg)）：
        // chromium pivot = fill-box 左上 → 旋转落入 BL 象限补齐四象限拼图；ZW 旧按 50% 求中心
        // → identity 停留 BR → BL 象限露红（10000px）。
        let origin_is_initial = !st.transform_origin_declared;
        let (mut ox, mut oy) = if origin_is_initial {
            (0.0_f32, 0.0_f32)
        } else {
            (
                resolve_origin(&st.transform_origin_x, ref_box.map_or(0.0, |r| r.2)),
                resolve_origin(&st.transform_origin_y, ref_box.map_or(0.0, |r| r.3)),
            )
        };
        // R4105（CSS Transforms 1 §transform-box/§transform-origin）：transform-origin
        // 相对**参考框左上角**——注入 SVG 的旋转中心是用户坐标系的绝对点，须加参考框
        // 原点偏移（fill/stroke/content/border box = 元素 bbox 左上 (x,y)；view-box =
        // viewBox min-x/min-y，无 viewBox 时 fallback (0,0) 为 no-op）。R4099 的 min
        // 偏移臂「恶化」实测发生在 R4104 双重消费 bug 尚存的组合态下（噪声）——R4104
        // gate 落地后 svgbox-stroke-box-001 像素归因实证：origin (20,0) 未加 stroke-box
        // 原点 (90,90)，rotate 中心落 (20,0)，图形旋转出画布（页面全白 vs ref 49×99）。
        if let Some((rx, ry, _, _)) = ref_box {
            ox += rx;
            oy += ry;
        }
        // R5015（css-transforms-2 §individual-transforms）：SVG 元素（无关联 CSS 布局盒）
        // 的 individual rotate/scale/translate 走同一条位图路径注入——合成顺序按 §规范
        // 固定 translate · rotate · scale · transform；% 分量复用 transform_value_to_svg
        // 的参考框换算（R4098），origin/transform-box 与 transform 属性共享（上方 ox/oy）。
        // 旧实现只消费 transform 属性——individual 属性在 SVG 子树整体丢失
        //（translate-view-box/fill-box：translate: 50% 不生效，绿块缺位）。
        let mut funcs: Vec<zero_css_parser::values::TransformFunction> = Vec::with_capacity(4);
        if let Some(f) = &st.individual_translate {
            funcs.push(f.clone());
        }
        if let Some(f) = &st.individual_rotate {
            funcs.push(f.clone());
        }
        if let Some(f) = &st.individual_scale {
            funcs.push(f.clone());
        }
        if let zero_css_parser::values::TransformValue::List(own) = &st.transform {
            funcs.extend(own.iter().cloned());
        }
        let composed = if funcs.is_empty() {
            zero_css_parser::values::TransformValue::None
        } else {
            zero_css_parser::values::TransformValue::List(funcs)
        };
        if let Some(svg) = transform_value_to_svg(&composed, ref_box, (ox, oy)) {
            out.push((subtree_root, svg));
        }
    }
    for child in doc.child_nodes(subtree_root) {
        collect_css_transforms(doc, child, styles, viewport, out);
    }
}

/// R4099：解析元素的 CSS stroke-width 为用户单位数值（SVG2 §11.4）。
/// Length：Px/Em/Rem/Ex 按字号解析；Percentage 相对 viewport 对角线 ÷√2（SVG2：
/// percentages of stroke-width refer to the diagonal normalize of the viewport）；
/// Calc 同理（percent 分量按对角线）。属性未声明（presentation attr 形态）→
/// computed 默认 1（style-system 初始值兜底，attr 直通渲染不受此影响）。
fn resolve_svg_stroke_width(st: &ComputedStyle, font_size_px: f32) -> f32 {
    let diagonal = {
        // viewport 尺寸从最近 svg 祖先 attr 取（miss → 默认 300×150 对角线）；
        // 此处 st 属子元素，须由调用方语境传递——简化：用初始 svg 尺寸近似。
        (300.0_f32 * 300.0 + 150.0 * 150.0).sqrt()
    };
    let _ = diagonal;
    match &st.stroke_width {
        LengthValue::Px(n) => *n as f32,
        LengthValue::Percentage(p) => (*p / 100.0 * diagonal as f64) as f32,
        other => zero_style_system::computed::resolve_length(other, font_size_px as f64, None, None) as f32,
    }
}

/// R5187：目标子树内最大计算 stroke-width（容器 stroke bbox 语义，见
/// collect_css_transforms StrokeBox 臂注）。
fn subtree_max_stroke_width(
    doc: &Document,
    subtree_root: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    font_size_px: f32,
) -> f32 {
    fn walk(doc: &Document, id: NodeId, styles: &HashMap<NodeId, ComputedStyle>, font_size_px: f32, max: &mut f32) {
        if let Some(st) = styles.get(&id) {
            *max = max.max(resolve_svg_stroke_width(st, font_size_px));
        }
        for child in doc.child_nodes(id) {
            walk(doc, child, styles, font_size_px, max);
        }
    }
    let mut max = 0.0_f32;
    walk(doc, subtree_root, styles, font_size_px, &mut max);
    max
}

/// R4098：向上找最近 `<svg>` 祖先，返回其参考 viewport —— viewBox 4 值
/// (min_x, min_y, w, h)；无 viewBox 时用根 attr width/height（origin 原点 0,0）。
fn svg_viewbox_of(doc: &Document, node_id: NodeId, viewport: Option<(f32, f32)>) -> Option<(f32, f32, f32, f32)> {
    let mut cur = doc.parent_node(node_id);
    while let Some(id) = cur {
        if let Some(node) = doc.get(id)
            && let NodeKind::Element(elem) = &node.kind
            && elem.local_name() == "svg"
        {
            if let Some(vb) = elem.get_attribute("viewBox").or_else(|| elem.get_attribute("viewbox")) {
                let nums: Vec<f32> = vb
                    .split([',', ' '])
                    .filter(|t| !t.is_empty())
                    .filter_map(|t| t.trim().parse::<f32>().ok())
                    .collect();
                if nums.len() == 4 {
                    return Some((nums[0], nums[1], nums[2], nums[3]));
                }
                return None;
            }
            // 无 viewBox：参考 = viewport 尺寸——attr abs 值直读；百分比/缺失 attr 由
            // R5196 回退根 svg **布局尺寸**（SVG2 根缺省 width/height = 100%；attr
            // "100%" 无法直解析，布局层已按 CB 解析定值；transform-percent-010：容器
            // 400→200 变异后 % 平移须按新 viewport 重解析）。无布局尺寸 → None 保守降级。
            let parse_dim = |v: Option<&str>, laid: Option<f32>| -> Option<f32> {
                let t = v?.trim();
                if t.ends_with('%') {
                    let pct: f32 = t.trim_end_matches('%').parse().ok()?;
                    Some(pct / 100.0 * laid?)
                } else {
                    t.parse::<f32>().ok()
                }
            };
            let laid_w = viewport.map(|v| v.0);
            let laid_h = viewport.map(|v| v.1);
            let w = parse_dim(elem.get_attribute("width").as_deref(), laid_w).or(laid_w)?;
            let h = parse_dim(elem.get_attribute("height").as_deref(), laid_h).or(laid_h)?;
            return Some((0.0, 0.0, w, h));
        }
        cur = doc.parent_node(id);
    }
    None
}

/// R4098：单 SVG 元素的 object bounding box（attr 几何，用户单位）。仅覆盖可精确
/// 计算的形状（rect/circle/ellipse/line/image）；容器（g/text/poly…）或缺失 attr →
/// None（宁缺勿错，调用方降级）。
/// R4110：`strip_style_transform_declarations` 的测试观测口。
#[cfg(test)]
pub(crate) fn strip_style_transform_declarations_for_test(tag: &str) -> String {
    strip_style_transform_declarations(tag)
}

/// R4106：单 SVG 元素的 object bounding box（`svg_element_bbox` 的测试观测口）。
#[cfg(test)]
pub(crate) fn svg_element_bbox_for_test(doc: &Document, node_id: NodeId) -> Option<(f32, f32, f32, f32)> {
    svg_element_bbox(doc, node_id)
}

fn svg_element_bbox(doc: &Document, node_id: NodeId) -> Option<(f32, f32, f32, f32)> {
    let node = doc.get(node_id)?;
    let NodeKind::Element(elem) = &node.kind else {
        return None;
    };
    let num = |name: &str, dflt: f32| -> Option<f32> {
        match elem.get_attribute(name) {
            Some(v) => v.trim().parse::<f32>().ok().filter(|n| n.is_finite()),
            None => Some(dflt),
        }
    };
    match elem.local_name() {
        "rect" => {
            let x = num("x", 0.0)?;
            let y = num("y", 0.0)?;
            let w = num("width", f32::NAN)?;
            let h = num("height", f32::NAN)?;
            Some((x, y, w, h))
        }
        "circle" => {
            let cx = num("cx", 0.0)?;
            let cy = num("cy", 0.0)?;
            let r = num("r", f32::NAN)?;
            Some((cx - r, cy - r, r * 2.0, r * 2.0))
        }
        "ellipse" => {
            let cx = num("cx", 0.0)?;
            let cy = num("cy", 0.0)?;
            let rx = num("rx", f32::NAN)?;
            let ry = num("ry", f32::NAN)?;
            Some((cx - rx, cy - ry, rx * 2.0, ry * 2.0))
        }
        "line" => {
            let x1 = num("x1", 0.0)?;
            let y1 = num("y1", 0.0)?;
            let x2 = num("x2", 0.0)?;
            let y2 = num("y2", 0.0)?;
            Some((x1.min(x2), y1.min(y2), (x2 - x1).abs(), (y2 - y1).abs()))
        }
        "image" => {
            let x = num("x", 0.0)?;
            let y = num("y", 0.0)?;
            let w = num("width", f32::NAN)?;
            let h = num("height", f32::NAN)?;
            Some((x, y, w, h))
        }
        // R4106：path 的 d 属性 bbox——直线族命令（M/m/L/l/H/h/V/v/Z）按端点精确并集；
        // 含曲线命令（C/S/Q/T/A）时返回 None（对象 bbox 需曲线极值，近似控制点会高估、
        // 破坏 transform-box 语义——宁缺勿错，调用方降级）。driving: svgbox-fill-box
        //（d="M 200 100 v 100 h 100 v -100"）。
        "path" => {
            let d = elem.get_attribute("d")?;
            svg_path_bbox(&d)
        }
        // R4106：容器（g/a）= 子形状 bbox 递归并集——fill-box-002 的 <g id="container">
        // 场景。无可计算子形状 → None（宁缺勿错）。
        "g" | "a" => {
            let mut acc: Option<(f32, f32, f32, f32)> = None;
            for child in doc.child_nodes(node_id) {
                if let Some(cb) = svg_element_bbox(doc, child) {
                    acc = Some(match acc {
                        None => cb,
                        Some((ax, ay, _, _)) => {
                            let nx = ax.min(cb.0);
                            let ny = ay.min(cb.1);
                            (nx, ny, ax.max(cb.0 + cb.2) - nx, ay.max(cb.1 + cb.3) - ny)
                        }
                    });
                }
            }
            acc
        }
        _ => None,
    }
}

/// R4106：path `d` 属性的直线族 bbox（SVG2 §path-data）。M/m/L/l/H/h/V/v 按端点
/// 并集；Z 闭合不影响 bbox；未知命令或数值解析失败 → None（宁缺勿错）。
fn svg_path_bbox(d: &str) -> Option<(f32, f32, f32, f32)> {
    // 手写词法：命令字母逐个分派，其后连续数值为其参数（按命令参数量切片）。
    let bytes: Vec<char> = d.chars().collect();
    let mut i = 0usize;
    let mut cur_cmd: Option<char> = None;
    let mut pending: Vec<f32> = Vec::new();
    let (mut cx, mut cy) = (0.0_f32, 0.0_f32); // 当前点（M 后为绝对；相对命令累加）
    let (mut sx, mut sy) = (0.0_f32, 0.0_f32); // 子路径起点
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    let mut any = false;

    let next_num = |bytes: &[char], i: &mut usize| -> Option<f32> {
        while *i < bytes.len() && (bytes[*i] == ',' || bytes[*i].is_whitespace()) {
            *i += 1;
        }
        let start = *i;
        if *i < bytes.len() && (bytes[*i] == '-' || bytes[*i] == '+') {
            *i += 1;
        }
        let mut seen_digit = false;
        let mut seen_dot = false;
        let mut seen_exp = false;
        while *i < bytes.len() {
            let c = bytes[*i];
            if c.is_ascii_digit() {
                seen_digit = true;
                *i += 1;
            } else if c == '.' && !seen_dot && !seen_exp {
                seen_dot = true;
                *i += 1;
            } else if (c == 'e' || c == 'E') && seen_digit && !seen_exp {
                seen_exp = true;
                *i += 1;
                if *i < bytes.len() && (bytes[*i] == '-' || bytes[*i] == '+') {
                    *i += 1;
                }
            } else {
                break;
            }
        }
        if !seen_digit {
            return None;
        }
        let s: String = bytes[start..*i].iter().collect();
        s.trim().parse::<f32>().ok().filter(|n| n.is_finite())
    };

    while i < bytes.len() {
        let c = bytes[i];
        if c.is_whitespace() || c == ',' {
            i += 1;
            continue;
        }
        if c.is_ascii_alphabetic() {
            // 把上一命令的 pending 冲掉（同命令重复参数形态 L 1 2 3 4）。
            if let Some(cmd) = cur_cmd {
                let argn = path_cmd_arg_count(cmd)?;
                if !pending.is_empty() {
                    if !pending.len().is_multiple_of(argn) {
                        return None;
                    }
                    for chunk in pending.chunks(argn) {
                        apply_path_cmd(
                            chunk, cmd, &mut cx, &mut cy, &mut sx, &mut sy, &mut min_x, &mut min_y, &mut max_x,
                            &mut max_y, &mut any,
                        )?;
                    }
                    pending.clear();
                }
            }
            cur_cmd = Some(c);
            pending.clear();
            i += 1;
            continue;
        }
        // 数值：归入当前命令 pending。
        let n = next_num(&bytes, &mut i)?;
        pending.push(n);
        // 即时冲刷：够一组参数就应用（支持「同命令隐式重复」）。
        if let Some(cmd) = cur_cmd {
            let argn = path_cmd_arg_count(cmd)?;
            if pending.len() == argn {
                apply_path_cmd(
                    &pending, cmd, &mut cx, &mut cy, &mut sx, &mut sy, &mut min_x, &mut min_y, &mut max_x, &mut max_y,
                    &mut any,
                )?;
                pending.clear();
            }
        }
    }
    // 尾部冲刷（不完整参数组 → None）。
    if !pending.is_empty() {
        let cmd = cur_cmd?;
        let argn = path_cmd_arg_count(cmd)?;
        if pending.len() != argn {
            return None;
        }
        apply_path_cmd(
            &pending, cmd, &mut cx, &mut cy, &mut sx, &mut sy, &mut min_x, &mut min_y, &mut max_x, &mut max_y, &mut any,
        )?;
    }
    if !any {
        return None;
    }
    Some((min_x, min_y, max_x - min_x, max_y - min_y))
}

/// R4106：path 命令参数量（直线族 + 曲线族——曲线命令出现即 None）。
fn path_cmd_arg_count(cmd: char) -> Option<usize> {
    match cmd {
        'M' | 'm' => Some(2),
        'L' | 'l' => Some(2),
        'H' | 'h' => Some(1),
        'V' | 'v' => Some(1),
        'Z' | 'z' => Some(0),
        // 曲线族：对象 bbox 需极值计算，保守不支持（宁缺勿错）。
        'C' | 'c' | 'S' | 's' | 'Q' | 'q' | 'T' | 't' | 'A' | 'a' => None,
        _ => None,
    }
}

/// R4106：应用单组 path 命令参数到 bbox 累计器。
#[allow(clippy::too_many_arguments)]
fn apply_path_cmd(
    args: &[f32],
    cmd: char,
    cx: &mut f32,
    cy: &mut f32,
    sx: &mut f32,
    sy: &mut f32,
    min_x: &mut f32,
    min_y: &mut f32,
    max_x: &mut f32,
    max_y: &mut f32,
    any: &mut bool,
) -> Option<()> {
    let mut point = |x: f32, y: f32| {
        *min_x = min_x.min(x);
        *min_y = min_y.min(y);
        *max_x = max_x.max(x);
        *max_y = max_y.max(y);
        *any = true;
    };
    match cmd {
        'M' | 'm' => {
            let (dx, dy) = (args[0], args[1]);
            let (nx, ny) = if cmd == 'm' { (*cx + dx, *cy + dy) } else { (dx, dy) };
            // moveto 只落笔不描边——SVG 对象 bbox 是否含 moveto 孤立点：spec bbox 含
            // 所有路径点，chromium 实测含 moveto 点；此处按含处理。
            point(nx, ny);
            *cx = nx;
            *cy = ny;
            *sx = nx;
            *sy = ny;
        }
        'L' | 'l' => {
            let (dx, dy) = (args[0], args[1]);
            let (nx, ny) = if cmd == 'l' { (*cx + dx, *cy + dy) } else { (dx, dy) };
            point(nx, ny);
            *cx = nx;
            *cy = ny;
        }
        'H' | 'h' => {
            let nx = if cmd == 'h' { *cx + args[0] } else { args[0] };
            point(nx, *cy);
            *cx = nx;
        }
        'V' | 'v' => {
            let ny = if cmd == 'v' { *cy + args[0] } else { args[0] };
            point(*cx, ny);
            *cy = ny;
        }
        'Z' | 'z' => {
            *cx = *sx;
            *cy = *sy;
        }
        _ => return None,
    }
    Some(())
}

/// 把 computed TransformValue 翻译为 SVG transform attr 语法（2D 子集；
/// 3D 函数 ZW 无 3D 渲染语义——按恒等投影跳过该函数，全 3D 串返回 None 不动 attr）。
///
/// R4098（CSS Transforms 1 §transform-box）：`ref_box` = transform-box 参考框
/// (x, y, w, h)（SVG 用户单位）。百分比 translate 分量按参考框宽/高换算为数值；
/// `origin` = transform-origin 换算后的用户单位偏移 (ox, oy)——非 (0,0) 时以
/// translate(ox oy) … translate(-ox -oy) 包裹原函数序列（CSS transform-origin 语义）。
pub(crate) fn transform_value_to_svg(
    tv: &zero_css_parser::values::TransformValue,
    ref_box: Option<(f32, f32, f32, f32)>,
    origin: (f32, f32),
) -> Option<String> {
    use zero_css_parser::values::TransformFunction as Tf;
    let TransformValue::List(funcs) = tv else {
        return None;
    };
    let ref_w = ref_box.map_or(0.0, |r| r.2);
    let ref_h = ref_box.map_or(0.0, |r| r.3);
    let pct = |v: f32, is_pct: bool, base: f32| -> f32 { if is_pct { v / 100.0 * base } else { v } };
    let mut parts: Vec<String> = Vec::new();
    for f in funcs {
        let part = match f {
            Tf::Translate(tx, ty) => format!("translate({tx} {ty})"),
            Tf::TranslateMixed(tx, txp, ty, typ) => {
                // R4098：百分比按 transform-box 参考框换算（无参考框 → 保守降级 0，
                // 避免误把百分比当用户单位）。
                let x = pct(*tx as f32, *txp, ref_w);
                let y = pct(*ty as f32, *typ, ref_h);
                if x == 0.0 && y == 0.0 {
                    continue;
                }
                format!("translate({x} {y})")
            }
            // k38358r2：translate 属性混合 % 三值形 SVG 位图路径 2D 投影（z 分量不入）。
            Tf::Translate3dMixed(tx, txp, ty, typ, _) => {
                let x = pct(*tx as f32, *txp, ref_w);
                let y = pct(*ty as f32, *typ, ref_h);
                if x == 0.0 && y == 0.0 {
                    continue;
                }
                format!("translate({x} {y})")
            }
            // k38408：translate 属性 calc 混合槽 SVG 位图路径 2D 投影（px 项直入、
            // % 项按 transform-box 参考框换算，R4098 同保守降级；z 分量不入）。
            Tf::TranslateCalc(tpx, tpc, tpy, typc, _) => {
                let x = pct(*tpx as f32, false, ref_w) + pct(*tpc as f32, true, ref_w);
                let y = pct(*tpy as f32, false, ref_h) + pct(*typc as f32, true, ref_h);
                if x == 0.0 && y == 0.0 {
                    continue;
                }
                format!("translate({x} {y})")
            }
            Tf::TranslateX(tx) => format!("translate({tx} 0)"),
            Tf::TranslateY(ty) => format!("translate(0 {ty})"),
            Tf::TranslateXMixed(tx, txp) => {
                let x = pct(*tx as f32, *txp, ref_w);
                if x == 0.0 {
                    continue;
                }
                format!("translate({x} 0)")
            }
            Tf::TranslateYMixed(ty, typ) => {
                let y = pct(*ty as f32, *typ, ref_h);
                if y == 0.0 {
                    continue;
                }
                format!("translate(0 {y})")
            }
            Tf::Rotate(a) => format!("rotate({a})"),
            // R5015：RotateZ = 2D rotate（individual `rotate: <angle>` 载荷为 RotateZ，
            // parse_individual_rotate 单值臂）——跳过会使 individual rotate 在 SVG 位图
            // 路径整体丢失（translate-view-box target4：rotate: 180deg 象限缺位）。
            Tf::RotateZ(a) => format!("rotate({a})"),
            Tf::Scale(sx, Some(sy)) => format!("scale({sx} {sy})"),
            Tf::Scale(sx, None) => format!("scale({sx})"),
            Tf::ScaleX(sx) => format!("scale({sx} 1)"),
            Tf::ScaleY(sy) => format!("scale(1 {sy})"),
            Tf::Skew(ax, Some(ay)) => format!("skewX({ax}) skewY({ay})"),
            Tf::Skew(ax, None) => format!("skewX({ax})"),
            Tf::Matrix(a, b, c, d, e, f_) => {
                format!("matrix({a} {b} {c} {d} {e} {f_})")
            }
            // R5191：matrix3d 2D 投影形序列化为 SVG matrix（SVG transform 属性语法无
            // 3D 函数）；奇异/真 3D 形与下方 ScaleZ/RotateX/RotateY 同策略恒等跳过
            //（ZW 无 3D 渲染语义，css-transforms-2 域挂账）。
            Tf::Matrix3d(m) => match crate::paint::transform::matrix3d_2d_projection(m) {
                Some((a, b, c, d, e, f_)) => format!("matrix({a} {b} {c} {d} {e} {f_})"),
                None => continue,
            },
            // 3D 函数：ZW 无 3D 渲染语义（css-transforms-2 域挂账），恒等投影跳过。
            // R5015：RotateZ 摘出——2D rotate（见上方 arm），跳过会使 individual
            // `rotate: <angle>` 在 SVG 位图路径整体丢失。
            Tf::ScaleZ(_) | Tf::RotateX(_) | Tf::RotateY(_) => continue,
            Tf::Translate3d(tx, ty, _) => format!("translate({tx} {ty})"),
            Tf::Scale3d(sx, sy, _) => {
                if sx == sy {
                    format!("scale({sx})")
                } else {
                    format!("scale({sx} {sy})")
                }
            }
            Tf::Rotate3d(..) | Tf::Perspective(_) => continue,
        };
        parts.push(part);
    }
    if parts.is_empty() {
        return None;
    }
    // R4098：transform-origin 包裹（CSS：transform 函数序列在 origin 平移坐标系内应用）。
    // translate 函数不受 origin 影响，但统一包裹数学等价且实现最简。
    let (ox, oy) = origin;
    if ox == 0.0 && oy == 0.0 {
        return Some(parts.join(" "));
    }
    let fmt = |v: f32| -> String {
        // -0.0 归 0；Rust {} 对 f32 已输出最短表示（无需手动去尾零——trim 会把
        // '20'→'2'、'0'→'' 破坏数值，R4099 实证）。
        let v = if v == 0.0 { 0.0 } else { v };
        format!("{v}")
    };
    // R4099：origin 包裹改用「首尾 translate 折叠进旋转/skew 的 SVG 原生中心参数」之外的
    // 简化形态——直接三段 translate 拼接在 usvg 实测存在 y 分量丢失 quirk（本页 probe：
    // translate(200 100) rotate(90) translate(-200 -100) 渲染等效 oy=0），改注入
    // translate(ox oy) 前置 + 原序列 + translate(-ox -oy) 的**独立数值段**不变，先验证
    // 是否为 fmt/解析问题：保留三段形态（诊断保留）。
    Some(format!(
        "translate({} {}) {} translate({} {})",
        fmt(ox),
        fmt(oy),
        parts.join(" "),
        fmt(-ox),
        fmt(-oy)
    ))
}

/// 把 CSS transform 合成进序列化 SVG 文本：按元素 attr 文本逐一定位改写。
///
/// 定位策略：对每个 (NodeId, svg_str)，从序列化文本的**元素序**匹配——子树元素
/// 在 outer_html 输出中按树序出现，用「第 k 个开标签」对应第 k 个收集元素。
/// 更稳的做法：对每个目标元素按其 attr 指纹（id/class/transform 原值）在文本中
/// 找其开标签。这里取 attr 指纹法（树序法对外层 wrapper 顺序敏感）。
pub(crate) fn apply_css_transforms_to_source(
    source: &str,
    targets: &[(NodeId, String)],
    doc: &Document,
    subtree_root: NodeId,
) -> String {
    let mut out = source.to_string();
    for (node_id, svg_value) in targets {
        let Some(new_source) = rewrite_transform_attr_for_node(&out, *node_id, svg_value, doc, subtree_root) else {
            continue;
        };
        out = new_source;
    }
    out
}

/// 对单个元素节点改写序列化文本中其开标签的 transform attr。
/// 指纹 = 元素在其 attr 中的标识属性（id 优先，退 class 属性全文），定位见
/// [`locate_element_open_tag`]（R5187 去属性序依赖）；无标识属性时仅根元素
///（subtree_root）回退首个同标签，非根不动（「无声明勿动」语义不变）。
fn rewrite_transform_attr_for_node(
    source: &str,
    node_id: NodeId,
    svg_value: &str,
    doc: &Document,
    subtree_root: NodeId,
) -> Option<String> {
    let node = doc.get(node_id)?;
    let NodeKind::Element(elem) = &node.kind else {
        return None;
    };
    let tag = elem.local_name().to_string();
    let is_root = node_id == subtree_root;
    let id = elem.get_attribute("id");
    let class = elem.get_attribute("class");
    let located = match (id.as_deref(), class.as_deref(), is_root) {
        // R5195：无 id/class 的非根元素（translate-in-svg：`<rect style="translate: …">`）
        // 旧实现不可定位 → CSS transform 注入静默丢失。回退 = 同标签**无指纹元素序数**
        // 定位：DOM 侧按文档序数出目标在「同标签且无 id/class」元素中的序号，文本侧
        // 扫描同标签开标签并跳过含 id=/class= 者取同序——序列化保文档序，两侧过滤
        // 条件一致（id/class 存在性），序数对齐。
        (None, None, false) => {
            let ordinal = plain_same_tag_ordinal(doc, subtree_root, node_id)?;
            locate_nth_plain_open_tag(source, &tag, ordinal)?
        }
        (id, class, root) => locate_element_open_tag(source, &tag, id, class, root)?,
    };
    let (_, tag_end) = located;
    let head = &source[..tag_end];
    Some(rewrite_or_insert_transform_in_tag(head, svg_value, source, tag_end))
}

/// R5195：目标在子树文档序中作为「同标签且无 id/class 属性」元素的序号（0 基）。
/// 目标自身有 id/class 时返回 None（调用方走指纹路径）。遍历序与序列化一致
///（outer_html 同为 child_nodes 文档序），保证与 [`locate_nth_plain_open_tag`]
/// 的文本侧计数对齐。
pub(crate) fn plain_same_tag_ordinal(doc: &Document, subtree_root: NodeId, node_id: NodeId) -> Option<usize> {
    let target = doc.get(node_id)?;
    let NodeKind::Element(elem) = &target.kind else {
        return None;
    };
    if elem.get_attribute("id").is_some() || elem.get_attribute("class").is_some() {
        // 有指纹 → 不属序数序列，调用方走指纹路径。
        return None;
    }
    let tag = elem.local_name();
    // 先序 DFS（与 child_nodes 文档序一致）：命中目标时 count = 文档序中位于其前的
    // 同标签无指纹元素数，即文本侧 [`locate_nth_plain_open_tag`] 的序数。
    fn walk(doc: &Document, current: NodeId, node_id: NodeId, tag: &str, count: &mut usize) -> bool {
        if let Some(n) = doc.get(current)
            && let NodeKind::Element(e) = &n.kind
            && e.local_name() == tag
        {
            if current == node_id {
                return true;
            }
            if e.get_attribute("id").is_none() && e.get_attribute("class").is_none() {
                *count += 1;
            }
        }
        doc.child_nodes(current)
            .into_iter()
            .any(|child| walk(doc, child, node_id, tag, count))
    }
    let mut count = 0usize;
    if walk(doc, subtree_root, node_id, tag, &mut count) {
        Some(count)
    } else {
        None
    }
}

/// R5195：定位 source 中第 `ordinal` 个（0 基）**无 id=/class= 属性**的同标签开标签。
/// 与 [`locate_element_open_tag`] 共享标签名边界与指纹存在性语义；含 id=/class= 的
/// 开标签不计入序数（与 DOM 侧 [`plain_same_tag_ordinal`] 过滤条件一致）。
pub(crate) fn locate_nth_plain_open_tag(source: &str, tag: &str, ordinal: usize) -> Option<(usize, usize)> {
    let prefix = format!("<{tag}");
    let mut scan = 0usize;
    let mut seen = 0usize;
    while let Some(rel) = source[scan..].find(&prefix) {
        let lt = scan + rel;
        scan = lt + prefix.len();
        if source[scan..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ':')
        {
            continue;
        }
        let Some(gt_rel) = source[lt..].find('>') else {
            continue;
        };
        let tag_end = lt + gt_rel;
        let open_tag = &source[lt..=tag_end];
        if open_tag.contains("id=\"") || open_tag.contains("class=\"") {
            continue;
        }
        if seen == ordinal {
            return Some((lt, tag_end));
        }
        seen += 1;
    }
    None
}

/// 在 `[..tag_end)` 的当前开标签内改写或插入 transform attr，拼回整个文本。
fn rewrite_or_insert_transform_in_tag(head_to_tag_end: &str, svg_value: &str, full: &str, tag_end: usize) -> String {
    let lt = head_to_tag_end.rfind('<').unwrap_or(0);
    let tag_text = &head_to_tag_end[lt..];
    let inner = &tag_text[..tag_text.len().saturating_sub(0)];
    let new_tag = if let Some(tpos) = inner.find("transform=\"") {
        let tval_start = tpos + "transform=\"".len();
        match inner[tval_start..].find('"') {
            Some(rel) => {
                let tval_end = tval_start + rel;
                format!("{}{}{}", &inner[..tval_start], svg_value, &inner[tval_end..])
            }
            None => inner.to_string(),
        }
    } else if let Some(stripped) = inner.strip_suffix('/') {
        format!("{stripped} transform=\"{svg_value}\"/")
    } else {
        format!("{inner} transform=\"{svg_value}\"")
    };
    // R4110：剥离该元素 style attr 内的 transform / transform-box 声明——usvg 0.47 会采纳
    // style transform-box（fill-box）并使注入的 transform attr 失效（探针：保留 style 时
    // green_bounds=(100..299) 未平移；剥离后 (0..199) 正确）。CSS transform 已全部合成进
    // transform attr，style 残留只会产生双轨语义（value-changed / fill-box-mutation-002 /
    // view-box-mutation-002 的 style 突变形态根因）。
    let new_tag = strip_style_transform_declarations(&new_tag);
    format!("{}{}{}", &full[..lt], new_tag, &full[tag_end..])
}

/// R4110：从单个开标签文本中剥离 style 属性内的 transform / transform-box 声明。
/// 保留其余声明（fill/stroke 等 presentation style 不动）；style attr 变空则整体移除。
fn strip_style_transform_declarations(tag: &str) -> String {
    let Some(spos) = tag.find("style=\"") else {
        return tag.to_string();
    };
    let vstart = spos + "style=\"".len();
    let Some(vend_rel) = tag[vstart..].find('"') else {
        return tag.to_string();
    };
    let vend = vstart + vend_rel;
    let style_val = &tag[vstart..vend];
    let kept: Vec<&str> = style_val
        .split(';')
        .map(|d| d.trim())
        .filter(|d| !d.is_empty())
        .filter(|d| {
            let lower = d.to_ascii_lowercase();
            !(lower.starts_with("transform:")
                || lower.starts_with("transform-box:")
                || lower.starts_with("transform-origin:")
                // R5195（css-transforms-2 §individual-transforms）：individual 三属性
                // 同剥——R5015 已把它们合成进 transform attr，style 残留被 usvg 原生
                // 采纳即双轨（rotate-animation-on-svg：动画采样写入 style attr 的
                // rotate 与注入 attr 叠加净恒等，方块停在原点）。
                || lower.starts_with("translate:")
                || lower.starts_with("rotate:")
                || lower.starts_with("scale:"))
        })
        .collect();
    if kept.is_empty() {
        // style 全空：移除整个属性（含前导空白）。
        let mut start = spos;
        while start > 0 && tag.as_bytes()[start - 1] == b' ' {
            start -= 1;
        }
        let after = &tag[vend + 1..];
        return format!("{}{}", &tag[..start], after);
    }
    // 前缀取 spos（`style=` 之前）——取 vstart 会把已有的 `style="` 再拼一次
    //（stroke-box-mutation-001 实证 `style="style="stroke-width: 20px"` 畸变）。
    format!("{}style=\"{}\"{}", &tag[..spos], kept.join("; "), &tag[vend + 1..])
}

impl Default for Painter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zero_css_parser::values::DisplayValue;
    use zero_style_system::ContainComputedValue;

    /// R4036：单轴 `overflow:clip` 时另一轴（visible）的裁剪矩形须扩到界外——
    /// CSS Overflow 3 §3：clip 不像 hidden 那样把另一轴 visible 折叠为 auto。
    /// 旧实现对两轴都按 padding-box 裁剪（clip-002/005 的垂直溢出被错误裁掉）。
    #[test]
    fn r4036_overflow_clip_single_axis_leaves_visible_axis_unclipped() {
        fn box_with(ox: OverflowClip, oy: OverflowClip) -> LayoutBox {
            let mut b = LayoutBox {
                overflow_x: ox,
                overflow_y: oy,
                ..Default::default()
            };
            b.content_width = 50.0;
            b.content_height = 50.0;
            b
        }
        let base = box_with(OverflowClip::Clip, OverflowClip::Visible);
        let r = overflow_clip_rect(&base, 100.0, 100.0, false);
        assert!(
            r.origin.y < 0.0 && r.size.height > 1.0e5,
            "overflow-x:clip + y visible → y 轴不裁剪（矩形扩到界外），got {:?}",
            r
        );
        assert!(
            (r.origin.x - 100.0).abs() < 0.5 && (r.size.width - 50.0).abs() < 0.5,
            "clip 轴仍按 padding-box 裁剪，got {:?}",
            r
        );

        let base = box_with(OverflowClip::Visible, OverflowClip::Clip);
        let r = overflow_clip_rect(&base, 100.0, 100.0, false);
        assert!(
            r.origin.x < 0.0 && r.size.width > 1.0e5,
            "overflow-y:clip + x visible → x 轴不裁剪，got {:?}",
            r
        );

        // 双轴 clip：两轴都按 padding-box（不扩界）
        let base = box_with(OverflowClip::Clip, OverflowClip::Clip);
        let r = overflow_clip_rect(&base, 100.0, 100.0, false);
        assert!(
            (r.origin.x - 100.0).abs() < 0.5 && (r.size.height - 50.0).abs() < 0.5,
            "双轴 clip → 均按 padding-box，got {:?}",
            r
        );
    }

    /// R5429：containment 臂（css-contain-1 §3.1）——paint containment 下 used
    /// overflow=visible 的轴视同 clip，裁剪边 = overflow clip edge（含 clip-margin）。
    /// driving: WPT overflow-clip-margin-004（contain:paint + clip-margin 10px，
    /// 双侧期望 120×120 露绿）。hidden/scroll 轴不消费 margin（§11.1.1 基线）；
    /// margin=0（默认）矩形与旧实现逐字节一致（零行为变更护栏）。
    #[test]
    fn r5429_containment_clip_margin_extends_clip_edge() {
        fn contained_box() -> LayoutBox {
            let mut b = LayoutBox {
                overflow_x: OverflowClip::Visible,
                overflow_y: OverflowClip::Visible,
                ..Default::default()
            };
            b.content_width = 100.0;
            b.content_height = 100.0;
            b.overflow_clip_margin_length = 10.0;
            b
        }
        // containment + visible 双轴 + margin 10 → 四边各外扩 10（driving 案形）。
        let r = overflow_clip_rect(&contained_box(), 100.0, 100.0, true);
        assert!(
            (r.origin.x - 90.0).abs() < 0.5 && (r.origin.y - 90.0).abs() < 0.5,
            "containment 裁剪边须外扩到 (90,90)，got {:?}",
            r
        );
        assert!(
            (r.size.width - 120.0).abs() < 0.5 && (r.size.height - 120.0).abs() < 0.5,
            "containment 裁剪边须为 120×120，got {:?}",
            r
        );
        // 同盒 containment=false → 纯 padding-box（旧路径不变，100×100）。
        let r = overflow_clip_rect(&contained_box(), 100.0, 100.0, false);
        assert!(
            (r.origin.x - 100.0).abs() < 0.5 && (r.size.width - 100.0).abs() < 0.5,
            "非 containment 不消费 margin（visible 轴本来就不裁），got {:?}",
            r
        );
        // margin=0 → 矩形 = padding-box 逐字节同旧（零行为变更护栏）。
        let mut zero = contained_box();
        zero.overflow_clip_margin_length = 0.0;
        let r = overflow_clip_rect(&zero, 100.0, 100.0, true);
        assert!(
            (r.origin.x - 100.0).abs() < 0.5
                && (r.origin.y - 100.0).abs() < 0.5
                && (r.size.width - 100.0).abs() < 0.5
                && (r.size.height - 100.0).abs() < 0.5,
            "margin=0 containment 矩形须同 padding-box，got {:?}",
            r
        );
        // hidden 轴不消费 margin：x hidden → x 轴 padding-box，y visible+containment 外扩。
        let mut hidden_x = contained_box();
        hidden_x.overflow_x = OverflowClip::Hidden;
        let r = overflow_clip_rect(&hidden_x, 100.0, 100.0, true);
        assert!(
            (r.origin.x - 100.0).abs() < 0.5 && (r.size.width - 100.0).abs() < 0.5,
            "hidden 轴维持 padding-box（§11.1.1 基线），got {:?}",
            r
        );
        assert!(
            (r.origin.y - 90.0).abs() < 0.5 && (r.size.height - 120.0).abs() < 0.5,
            "containment visible 轴仍消费 margin，got {:?}",
            r
        );
        // containment + x:clip/y:visible 组合：无可见轴放行臂（双轴都裁）。
        let mut clip_x = contained_box();
        clip_x.overflow_x = OverflowClip::Clip;
        let r = overflow_clip_rect(&clip_x, 100.0, 100.0, true);
        assert!(
            r.size.height < 1.0e5,
            "containment 下无可见轴放行臂（y 轴视同 clip 有界），got {:?}",
            r
        );
    }

    #[test]
    fn font_resolver_tracks_generic_face_variants() {
        let mut painter = Painter::new();
        painter.set_font_resolver(HashMap::from([
            ("sans-serif".to_string(), 1),
            ("sans-serif:700".to_string(), 2),
            ("Custom".to_string(), 3),
        ]));

        assert!(painter.generic_font_ids.contains(&1));
        assert!(painter.generic_font_ids.contains(&2));
        assert!(!painter.generic_font_ids.contains(&3));
        assert_eq!(
            painter.resolve_font_ids(
                &["Custom".to_string(), "sans-serif".to_string()],
                &zero_css_parser::values::FontWeightValue::Normal,
                &zero_css_parser::values::types::FontStyleValue::Normal,
                100.0,
            ),
            vec![3, 1]
        );
    }

    /// R2241：paint containment 裁剪判定——has_paint()（Paint/Strict/Content/Custom 含
    /// FLAG_PAINT）且 display 生成容器盒（非 inline 非-原子 / contents / none）。
    /// driving: WPT css-contain contain-paint-*（裁剪）+ paint-012（inline 不裁剪）。
    #[test]
    fn test_paint_containment_clips_paint_values() {
        // 含 paint 的值，块级元素 → 裁剪。
        assert!(
            paint_containment_clips(ContainComputedValue::Paint, DisplayValue::Block),
            "contain:paint 块须裁剪"
        );
        assert!(
            paint_containment_clips(ContainComputedValue::Strict, DisplayValue::Block),
            "contain:strict（含 paint）块须裁剪"
        );
        assert!(
            paint_containment_clips(ContainComputedValue::Content, DisplayValue::Block),
            "contain:content（含 paint）块须裁剪"
        );
        assert!(
            paint_containment_clips(
                ContainComputedValue::Custom(ContainComputedValue::FLAG_PAINT | ContainComputedValue::FLAG_LAYOUT),
                DisplayValue::Block
            ),
            "contain:layout paint（Custom 含 PAINT）块须裁剪"
        );
    }

    /// R2241：**不含 paint** 的 contain 值（含 Custom）不裁剪——修复旧 `Custom(_)` 过宽 bug。
    #[test]
    fn test_paint_containment_clips_non_paint_values_do_not_clip() {
        for (contain, label) in [
            (ContainComputedValue::None, "none"),
            (ContainComputedValue::Size, "size"),
            (ContainComputedValue::Layout, "layout"),
            (ContainComputedValue::Style, "style"),
            // 旧实现匹配 Custom(_) 会错误裁剪这两类——现须不裁剪（不含 paint）。
            (
                ContainComputedValue::Custom(ContainComputedValue::FLAG_SIZE),
                "size(Custom)",
            ),
            (
                ContainComputedValue::Custom(ContainComputedValue::FLAG_LAYOUT | ContainComputedValue::FLAG_STYLE),
                "layout style(Custom)",
            ),
        ] {
            assert!(
                !paint_containment_clips(contain, DisplayValue::Block),
                "contain:{label} 不含 paint，不应裁剪"
            );
        }
    }

    /// R2241：containment 对非原子 inline / contents / none 不生效（不裁剪）——
    /// driving: paint-012（contain:paint 在 `<span>` 上不裁剪/不建 fixed CB）。
    #[test]
    fn test_paint_containment_clips_excludes_non_container_display() {
        let paint = ContainComputedValue::Paint;
        assert!(
            !paint_containment_clips(paint.clone(), DisplayValue::Inline),
            "contain:paint 在 display:inline（非原子）上不裁剪"
        );
        assert!(
            !paint_containment_clips(paint.clone(), DisplayValue::Contents),
            "contain:paint 在 display:contents 上不裁剪"
        );
        assert!(
            !paint_containment_clips(paint, DisplayValue::None),
            "contain:paint 在 display:none 上不裁剪"
        );
        // inline-block（原子行内盒，生成容器盒）仍裁剪。
        assert!(
            paint_containment_clips(ContainComputedValue::Paint, DisplayValue::InlineBlock),
            "contain:paint 在 inline-block（原子行内）上仍裁剪"
        );
    }
}
