//! 布局输出类型定义。
//!
//! 定义 [`LayoutBox`] 和 [`LayoutResult`] 作为布局引擎的输出格式，
//! 描述元素在页面上的几何位置和大小。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
pub use zero_css_parser::values::ClearValue;
use zero_css_parser::values::{FloatValue, OverflowClipMarginBox};
use zero_dom::NodeId;
use zero_style_system::WritingModeValue;

use crate::{NodeIdMap, NodeIdSet};

/// 溢出处理方式。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OverflowClip {
    /// 内容可见，超出部分正常显示。
    Visible,
    /// 内容被裁剪，超出部分不可见。
    Hidden,
    /// 内容被裁剪，与 Hidden 类似但不建立滚动容器。
    Clip,
    /// 内容可滚动查看。
    Scroll,
}

/// R4330：run-in 分裂边框载荷（display 值已 resolve 为 px；color 打包 0xRRGGBBAA）。
#[derive(Debug, Clone, Copy)]
pub struct RunInBorder {
    /// 左竖边宽（px，样式非 none/hidden 时取值）。
    pub left: f32,
    /// 右竖边宽（px）。
    pub right: f32,
    /// 顶横边宽（px）。
    pub top: f32,
    /// 底横边宽（px）。
    pub bottom: f32,
    /// 边框颜色（0xRRGGBBAA，CurrentColor 已按元素 color 解析）。
    pub color: u32,
}

/// R4519（R1473 step-2 slice ①）：bordered nested-spanner wrapper 分段装饰矩形的段类型。
/// 对应 CSS 边框四侧之一或元素背景；painter 按类型从 ComputedStyle 解析填充色。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NestedSpannerSegKind {
    /// 盒顶边框段（仅拥有盒顶边的首区域 fragment 发射）。
    BorderTop,
    /// 右侧竖边框段（每个列 fragment 都有）。
    BorderRight,
    /// 盒底边框段（仅拥有盒底边的末区域 fragment 发射）。
    BorderBottom,
    /// 左侧竖边框段（每个列 fragment 都有）。
    BorderLeft,
    /// 背景填充段（段盒 content 区 ∩ cell）。
    Background,
}

/// R4519：一段已裁剪到所属 cell 的可见装饰矩形（边框段或背景段）。
/// 坐标为 wrapper border-box 相对（painter 以 `abs + (x, y)` 直接发射 fill）。
#[derive(Debug, Clone)]
pub struct NestedSpannerSegRect {
    /// 矩形左缘（wrapper border-box 相对 x）。
    pub x: f32,
    /// 矩形顶缘（wrapper border-box 相对 y）。
    pub y: f32,
    /// 矩形宽。
    pub w: f32,
    /// 矩形高。
    pub h: f32,
    /// 段类型（决定取哪一侧的 border 颜色或背景色）。
    pub kind: NestedSpannerSegKind,
}

/// R4519：bordered nested-spanner wrapper 的子元素 fragment 绘制条目。
/// `paint_x/paint_y` = 该 fragment 中子盒应处的绝对位置（wrapper border-box 相对）；
/// `clip_*` = 子子树图元的裁剪矩形（同坐标系）。painter 逐条目 paint + clip，
/// 取代按 cso 的通用列片段循环（cell 语义与通用 content-band 裁剪不同）。
#[derive(Debug, Clone)]
pub struct NestedSpannerChildFrag {
    /// wrapper.children 中被绘制子盒的下标。
    pub child_idx: usize,
    /// 子盒绘制位置 x（wrapper border-box 相对）。
    pub paint_x: f32,
    /// 子盒绘制位置 y（wrapper border-box 相对）。
    pub paint_y: f32,
    /// 裁剪矩形左缘 x（wrapper border-box 相对）。
    pub clip_x: f32,
    /// 裁剪矩形顶缘 y（wrapper border-box 相对）。
    pub clip_y: f32,
    /// 裁剪矩形宽。
    pub clip_w: f32,
    /// 裁剪矩形高。
    pub clip_h: f32,
}

/// R5280：表格列背景条目（CSS2 §17.5.3 列/列组背景 + §17.5.1 层背景不覆盖 spacing gap）。
///
/// 定位区与绘制区分开：image 平铺相位锚定在**该列 cell 区域并集的包围盒**
/// （§17.5.1 列层区域 = cell 并集；跨 cell 连续、含 spacing，dbaron ref 以整幅
/// div + 白条构造即此语义），实际填充按 `segments` 逐 cell 矩形（spacing gap
/// 不在段内，露出表格背景层）。
#[derive(Debug, Clone)]
pub struct TableColBgEntry {
    /// `<col>` 或 `<colgroup>` 元素节点（painter 据此取背景样式）。
    pub node_id: NodeId,
    /// 定位区 x（相对表格 content box）——列全跨。
    pub origin_x: f32,
    /// 定位区宽——列全跨。
    pub origin_w: f32,
    /// 定位区 y（相对表格 content box）——cell 并集包围盒顶（含纵向 perimeter
    /// spacing）；`h = -1` 哨兵时取 0（paint 期锚 content_y，镜像旧全高行为）。
    pub origin_y: f32,
    /// 定位区高——cell 并集包围盒高；`-1` 哨兵 = 全高（paint 期取 content_height，
    /// 无 spacing 单段形态，镜像旧行为）。
    pub origin_h: f32,
    /// cell 区域分段 `(x, y, w, h)` 相对表格 content box。`h = -1` 哨兵 = 全高
    /// （paint 期取 content_height，无纵向 spacing 的单段形态）；空段不发射。
    pub segments: Vec<(f32, f32, f32, f32)>,
}

/// paint Path B 空 styles IFC 的 bidi 旗标恢复集合（R3840 plaintext + R5337 isolate，
/// 按 inline owner 元素 id 存储；消费见 `collect_items` 的 `unwrap_or_else` 回退臂）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PathBidiNodes {
    /// `unicode-bidi: plaintext` owner（HL4 内容 auto-detect）。
    pub plaintext: NodeIdSet,
    /// `unicode-bidi: isolate/isolate-override`（含 `<bdi>` UA 规则）owner——段落级
    /// UBA（`ZW_PARA_BIDI`）回退门。
    pub isolated: NodeIdSet,
}

/// multicol 布局侧提示（R5572 堆侧化：per-box 标量打包进单一 `Option<Box>`，防
/// LayoutBox 字段膨胀——`layout_box_size_pin` 1360 B 钉，ZRG-2026-08-18-01/R5250
/// 先例）。常规容器恒 `None`（不分配，零开销）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MulticolExtentHints {
    /// R1429：column-fill:auto + 明确高度 + **inline 内容溢出** column-count 时实际
    /// 创建的列数（含溢出列）。仅当内容溢出（实际列数 > style column-count）时由
    /// layout 侧 `store_inline_multicol_columns` 置值。paint `paint_column_rules`
    /// 据此在每个间隙（含溢出间隙）绘制 column-rule（CSS Multicol §8.2：溢出列在
    /// 容器内容边外水平延伸），col_w 仍按 style count 计算。`None` = 无溢出。
    pub overflow_column_count: Option<u32>,
    /// R5572：嵌套 multicol 子被外层碎片化（column_span_offsets 非空）后，行填充分布
    /// （row-wrap sequential）的内容范围（Σ 行填充高度）。definite 高度容器
    /// content_height 仍为样式指定值（外层切片/背景依赖它），但列内**实际内容**止于
    /// 此范围——paint `paint_column_rules` 据此钳 column-rule 高（ref 实证：
    /// multicol-breaking-001 inner 高 300 内容止于 200，第 3 片窗口无 fuchsia rule）、
    /// 并判 breaking 片段是否含内容（过切片空片段不画外层 rule，006 形）。
    /// `None` = 未存（用 content_height，零回归）。
    pub inline_rule_extent: Option<f32>,
    /// R5573：外层碎片化切片高（行推进步长，行 y=k×slice）。0 = 非嵌套行填充路径
    /// （R1429 溢出列路径不入）。
    pub fragment_slice: f32,
    /// R5573：每行内容预算＝slice − `box-decoration-break: clone` 克隆的垂直 border
    /// （css-break-3 §4.1 break-decoration；非 clone = slice）。0 = 未存。
    pub row_budget: f32,
}

/// 布局盒 — 一个元素在页面上的几何位置与绘制信息（含 R4330 run-in 分裂边框载荷）。
#[derive(Debug, Clone)]
pub struct LayoutBox {
    /// slice13：getBoundingClientRect 上报语义（CSS2 §10.6.2）——inline 非替换盒
    /// content area = 主字体 A+D（与 line-height 无关），Some((y, h)) 为**上报用**
    /// border-box 矩形（含 padding/border）。布局树 y/h 保持行盒几何（流 bookkeeping
    /// 与 paint 不变），仅 rect 桥（gBCR 面消费；命中面读树几何，slice13 返修）。
    /// https://www.w3.org/TR/CSS22/visudet.html#inline-non-replaced
    pub inline_reported_rect: Option<(f32, f32)>,
    /// R4945：R2156 skip 提升的原子行内级盒旗（taffy Position::Absolute + computed
    /// static 的组合态——extract 期推导）。语义 = 该盒由容器 IFC 占位行「代持」空间、
    /// 自身绘制/几何独立于流。struct-check 的 block_children 判定排除之（37-form
    /// fixture：p 的提升 input 盒曾被计为 block children 触发 concat 误报）。
    pub hoisted_atomic: bool,
    /// R6922（css-flexbox-1 §5.1 + css-writing-modes-3 §7.1）：正交 flex 根物理帧域
    /// 成员戳（extract 期推导）——根（htb 父 + vertical 写向 flex 容器）及其整棵 item
    /// 子树保持物理帧进 taffy（tree.rs 翻译臂 + extract 免 un-transpose），taffy 结果
    /// 即物理终局。块流 restack/sizing 后处理（vertical_block_flow）据此整体退出：
    /// 其 viv 前提「taffy 交换帧 junk 须按内容重算」在域内不成立，重算会把 taffy
    /// stretch 行宽打回内容宽（探针实证 item auto cross 110→30）。
    pub in_r6922_zone: bool,
    /// 对应的 DOM 节点 ID。
    pub node_id: Option<NodeId>,
    /// 盒子的位置（相对于父元素的内容区域）。
    pub x: f32,
    /// 盒子的位置（相对于父元素的内容区域）。
    pub y: f32,
    /// 盒子的尺寸（包含 border）。
    pub width: f32,
    /// 盒子的尺寸（包含 border）。
    pub height: f32,
    /// 内容区域偏移（相对于自身边框盒原点的 border + padding）。
    pub content_x: f32,
    /// 内容区域偏移（相对于自身边框盒原点的 border + padding）。
    pub content_y: f32,
    /// 内容区域尺寸。
    pub content_width: f32,
    /// 内容区域尺寸。
    pub content_height: f32,
    /// 边框宽度。
    pub border_top: f32,
    /// 边框宽度。
    pub border_right: f32,
    /// 边框宽度。
    pub border_bottom: f32,
    /// 边框宽度。
    pub border_left: f32,
    /// 内边距。
    pub padding_top: f32,
    /// 内边距。
    pub padding_right: f32,
    /// 内边距。
    pub padding_bottom: f32,
    /// 内边距。
    pub padding_left: f32,
    /// 外边距。
    pub margin_top: f32,
    /// 外边距。
    pub margin_right: f32,
    /// 外边距。
    pub margin_bottom: f32,
    /// 外边距。
    pub margin_left: f32,
    /// 计算样式声明的 margin-top（已解析为 px）。
    ///
    /// 与 `margin_top` 的区别：`margin_top` 来自 taffy 布局结果，在 margin 折叠后
    /// 可能被放大（例如容器与首个 float 子元素错误折叠）；`declared_margin_top`
    /// 保留计算样式原始值，用于检测并修正 taffy 把 float 当作 block 导致的
    /// 容器 margin 误折叠（CSS §8.3.1：float 的 margin 不折叠）。
    /// 非 Px 长度（Percent/Auto）或垂直书写模式下回退为 `margin_top`（不触发修正）。
    pub declared_margin_top: f32,
    /// 计算样式声明的 margin-bottom（已解析为 px）。R1321：供 §8.3.1 containment
    /// sibling-shift 区分「泄漏的 trailing 折叠链」（应移除）vs「容器自身 declared
    /// margin-bottom」（合法，应保留）——如 margin-collapse-027 的 #div2{margin-bottom:2em}
    /// 不应被 sibling-shift 当泄漏移除。非 Px / 垂直模式回退为 `margin_bottom`。
    pub declared_margin_bottom: f32,
    /// 计算样式的 width 是否为 auto（用于 float shrink-to-fit 修正）。
    ///
    /// taffy 把 float 当作普通 block，width:auto 的 float 会被填满可用宽度，
    /// 但 CSS §10.3.5 规定浮动非替换元素 width:auto 应 shrink-to-fit 到内容。
    /// 此标记让 float 后处理识别 width:auto 的 float 并收缩到内容宽度。
    pub declared_width_auto: bool,
    /// R4240（css-sizing-4 §6.1 + csswg #4028）：声明 width:stretch（非 float）——
    /// stretch 尺寸 respect float 避让：float walk 据此把 box 放 float 右缘、宽取剩余
    /// 可用（replaced-next-to-float-1：canvas width:stretch 应 100 宽避让而非 200 压 float）。
    pub declared_width_stretch: bool,
    /// 计算样式声明的 definite width，折算为 border-box px。
    ///
    /// `None` 表示 width 为 auto、百分比或 intrinsic sizing。float/BFC 后处理用它区分
    /// 声明宽与 taffy fallback 宽，避免 residual real length 被误当成 auto/shrink 宽。
    pub declared_width_px: Option<f32>,
    /// `height:auto` 标记（R1277 ④）：是否 computed height 为 Auto。
    ///
    /// float 后处理中「非 BFC 容器内容高度收缩」须仅对 auto-height 容器生效——
    /// 显式高度（definite height）容器不应被 float 重定位后的 content_bottom 重算
    /// 收缩（CSS §10.5：显式高度的 used height 即显式值，内容溢出/不足不改变高度）。
    /// 旧实现对显式高度容器也收缩，致 floats-006 `#div1{height:200px}` 在 float
    /// 上提后 content_bottom 降到 100 而被错误塌缩到 100（R1273 实证）。此标记让
    /// 收缩守卫跳过 definite-height 容器。
    pub declared_height_auto: bool,
    /// height 槽为 calc-size 承载槽且布局期解析（S2b）已把 used 高写定（taffy
    /// style 高 definite Length）——css-values-5 §8：calc-size() 声明的 used 高
    /// 即解析值，BFC auto-height 内容回填不得覆写（k180 勘形：calc-size(min-content,
    /// 0*size) 解析 0px 被 ::before 内容高 100px 回填覆盖，端点钳臂读回 100）。
    /// 同 [`Self::has_size_containment`] R4060「definite used size 胜内容回填」口径。
    pub calc_size_slot_height: bool,
    /// `margin-left:auto` 标记（R1730 Slice 5，仅水平书写模式）。
    ///
    /// 多-float BFC 协调路径用此判「margin-auto 右对齐」——margin-left:auto 的 BFC 旁 float 时
    /// 应右对齐到最左 obstructing float 左缘（取可行 x 区间右端 x_hi），而非默认左对齐 x_lo
    ///（floats-wrap-top-below-bfc-001r span2）。垂直书写模式下物理 left 对应逻辑 top，默认 false。
    pub margin_left_auto: bool,
    /// `margin-right:auto` 标记（R1730 Slice 5，仅水平书写模式，对称 margin_left_auto）。
    pub margin_right_auto: bool,
    /// 子布局盒。
    pub children: Vec<LayoutBox>,
    /// 是否为绝对定位。
    pub is_absolute: bool,
    /// R4257（CSS Overflow 5）：`::scroll-marker-group` 生成组盒（无 DOM 身份）——
    /// paint 以属主元素 `scroll_marker_group_pseudo` 伪样式绘制背景/边框。
    pub is_scroll_marker_group: bool,
    /// R4261（CSS Overflow 5 §scroll-marker）：组盒内 per-item `::scroll-marker` 伪盒
    /// （无 DOM 身份，node_id = 属主子元素）——paint 以属主子元素 `scroll_marker_pseudo`
    /// 伪样式绘制；坐标为合成期装箱终值，后处理对合成子树跳过坐标改写。
    pub is_scroll_marker: bool,
    /// R4262（CSS Overflow 5 §scroll-buttons）：`::scroll-button` 按钮盒方向槽位
    /// （255 = 非按钮盒）。0=block-start 1=block-end 2=inline-start 3=inline-end；
    /// paint 据此查属主 `scroll_buttons` 载荷伪样式；坐标为合成期流位终值。
    pub scroll_button_dir: u8,
    /// 是否为替换元素（img/video/iframe/embed/object/svg/canvas 等有固有尺寸）。
    ///
    /// CSS §10.3.8/§10.6.6：替换元素的 auto 尺寸按固有尺寸 + 宽高比解析，**不**按
    /// §10.3.18/§10.6.4（非替换）的全-inset stretch。abspos 全-inset stretch 后处理
    /// 须据此跳过替换元素，避免把 img 固有尺寸覆写为视口 stretch（abspos-025/026）。
    pub is_replaced: bool,
    /// 是否为 fixed 定位（需宿主层处理）。
    pub is_fixed: bool,
    /// `position: fixed` 且**水平**两 inset（left/right）全为 auto。
    ///
    /// R2084：dim-aware 拆分（旧单一 `fixed_insets_all_auto` = x&&y 过粗，致 partial-auto
    /// fixed 的 auto 维被误扣偏移）。CSS §10.3.7/§10.6.4：fixed 某维 inset 全 auto 时，该维
    /// 位置 = 静态位置（非视口原点）。taffy 把 fixed 当 absolute（CB=最近 positioned 祖先），
    /// `adjust_fixed_to_viewport` 扣祖先偏移使其视口相对——仅对「该维有 explicit inset」正确；
    /// 该维全 auto 的 fixed 静态位置已是正确视口坐标，扣除会误移到 0（R1874 all-auto 已修，
    /// R2084 扩到 per-dim：partial-auto 如 top:auto+left:10px 的 top 维不再误扣）。
    pub fixed_x_insets_all_auto: bool,
    /// `position: fixed` 且**垂直**两 inset（top/bottom）全 auto。见 [`fixed_x_insets_all_auto`]。
    pub fixed_y_insets_all_auto: bool,
    /// R5139：碎片化 multicol 中全-auto inset OOF 后代的静态位置已经列流映射改写
    ///（multicol/oof_static.rs）。paint 侧据此在 multicol 片段循环 k>0 迭代中抑制重绘
    ///（CB 在 multicol 之外 → 不参与本容器碎片复制，只在映射位绘制一次；
    /// css-position-3 §static position + css-break 碎片映射）。
    pub oof_static_mapped: bool,
    /// 是否为 sticky 定位（需宿主层在滚动时动态调整偏移）。
    pub is_sticky: bool,
    /// 是否为 flex/grid 容器的布局项（R3903）。
    ///
    /// CSS Flexbox §4 / Grid §4：布局项的 float/clear 计算为 none，尺寸由 flex/grid
    /// 算法决定——其 BFC auto-height「包含浮动后代」重算不适用（taffy stretch 定高被
    /// 重算清零：inline-block item 无子 → content_bottom=0 → h=0，flexbox_flex-1-*
    /// 24 案 10.41% 簇）。tree 构建时按父 display 判定，extract 提取。
    pub is_flex_grid_item: bool,
    /// 是否为 abspos/fixed 后代的 containing block（R3902）。
    ///
    /// CSS Containment §3.1：`contain: layout` 使元素成为 absolute/fixed 后代的包含块；
    /// §4.1：`contain: paint` 同（`content`/`strict` 含之）。engine.rs 提取时 =
    /// positioned（absolute/fixed/relative/sticky）|| contain.has_layout()。
    /// abspos 重定位线程（abspos.rs）按本旗标更新 CB 链——此前仅 positioned 祖先算 CB，
    /// contain:layout 中间的 static 盒被跳过（contain-layout-006 绿块逃逸到视口 CB）。
    pub is_abspos_cb: bool,
    /// Float 方向（None 表示非浮动元素）。
    pub float: FloatValue,
    /// Clear 方向（清除哪一侧的浮动元素）。
    pub clear: ClearValue,
    /// 溢出处理。
    pub overflow_x: OverflowClip,
    /// 溢出处理。
    pub overflow_y: OverflowClip,
    /// overflow-clip-margin 视觉盒基准（CSS Overflow 3 §3）。仅 overflow:clip 生效。
    pub overflow_clip_margin_box: OverflowClipMarginBox,
    /// overflow-clip-margin 扩展长度（px，已 resolve em/%）。仅 overflow:clip 生效；
    /// 正值向外扩展、负值向内收缩。0 = 裁剪到基准盒边（零行为变更）。
    pub overflow_clip_margin_length: f32,
    /// z-index 值（用于堆叠上下文排序）。
    /// 仅对 positioned 元素（absolute/relative/fixed/sticky）生效。
    /// 默认为 0，对应 z-index: auto。
    pub z_index: i32,
    /// 是否创建堆叠上下文（stacking context）。
    /// CSS 2.1：positioned 元素 + z-index 为整数时创建堆叠上下文。
    /// z-index: auto 不创建堆叠上下文——其 positioned 后代参与父级堆叠上下文。
    /// 非 positioned 元素始终为 false。
    pub creates_stacking_context: bool,
    /// 滚动容器水平滚动偏移（像素，0 表示未滚动）。
    /// 仅当 overflow_x 为 Scroll 时有意义。
    pub scroll_x: f32,
    /// 滚动容器垂直滚动偏移（像素，0 表示未滚动）。
    /// 仅当 overflow_y 为 Scroll 时有意义。
    pub scroll_y: f32,
    /// 是否为 display: flow-root 元素（建立 BFC）。
    pub is_flow_root: bool,
    /// 是否为多列容器（column-count 或 column-width 非 auto）。
    /// 多列容器建立 BFC，阻止与子元素的 margin 折叠（CSS §2）。
    pub is_multicol: bool,
    /// R5140：外层 sequential 分配对本嵌套 multicol 子注入的**行 1 限高**（碎片化
    /// 语境下 auto 高 sequential mc 盒高 = min(堆叠高, fragmentainer 余量)，Chrome
    /// probe 定谳）。子自身 adjust pass 以此为列高上限重分布内层列；0 = 无注入。
    /// 由 `layout_multicol` avoid-stay 分支写入，每 pass 先行清零。
    pub nested_row_limit: f32,
    /// multicol 布局侧提示（R1429 溢出列数＋R5572 嵌套行填充范围，堆侧打包）。
    /// `None` = 无提示（零回归）。
    pub multicol_extent_hints: Option<Box<MulticolExtentHints>>,
    /// R1352 R1343：本盒是否为 **nested-spanner wrapper**——非 multicol 容器，但 R1341
    /// `try_layout_nested_spanner` 已把其 in-flow 子作为 multicol 列片段重定位（设了
    /// `column_span_offsets`）。painter 据此对该 wrapper 跑列循环（按 `column_span_offsets`
    /// 逐片段绘其子），使 depth-2 breaking 子（跨列拆分的 block）能分布于各列而非只绘 col0。
    /// 精确 gate（仅 R1341 wrapper），排除普通 multicol breaking 子路径（避 deep-nesting
    /// regression，R1351 remove-transform-descendant 用 any_child_has_cso 误触）。
    pub is_nested_spanner_wrapper: bool,
    /// R4499：本盒是否为 **multicol spanner 区域 inline 片段**——spanner 分段后某区域的
    /// 纯 inline 匿名块片段（fragment_node_ids），其内容已由 layout 侧按容器列数平衡重写
    /// 高度（ceil(行数/列数) × 平均行高）。paint paint_text 据此以「盒宽即列宽」构造
    /// MulticolInfo（col_count/gap 取自宿主 style），把行分配到容器各列（box 宽已是列宽，
    /// 直接 compute_column_info(style, content_width) 会得到退化的 0 列宽）。
    pub is_multicol_region_fragment: bool,
    /// R1359：nested-spanner wrapper 的**按列背景区域**（非空时 paint_background 按此分段涂 bg
    /// 而非整宽单 rect）。每元组 `(x_offset, width, height)`——box-content 系内该列的 bg 区域。
    /// 关键：末列 height = effective − last_section_squeeze（block3 overflow 致末列容器只覆盖到
    /// 其内容止点，非全高；col1 section c 应露 article bg），其余列 height = effective（全高）。
    /// PIL 实证（004a）：chromium col0 pink 到 358（全高 350）+ col1 pink 到 308（300，缺 c），
    /// col1 section c + 16px gap = article green。ZW 原 bg 整宽 [8,408] 全涂致 gap + col1-c over-render。
    /// 空串 = 走普通整宽 bg（非 nested-spanner wrapper 或 1 列）。
    pub nested_spanner_col_bg: Vec<(f32, f32, f32)>,
    /// R4519（R1473 step-2 slice ①，CSS Multicol §6.1 + css-break §4）：bordered
    /// nested-spanner wrapper 的**区域×列 fragment 分段装饰**（非空时 painter 据此分段绘
    /// 边框/背景并跳过该盒的普通 bg/border 绘制）。每条目为一段已裁剪到所属 cell 的
    /// 可见矩形（wrapper border-box 相对坐标 + 段类型）。由 multicol 侧
    /// `apply_bordered_region_fragments` 填充；无框 wrapper（004a/b strip 模型）恒为空。
    pub nested_spanner_box_segs: Vec<NestedSpannerSegRect>,
    /// R5575：spanner **区域分段装饰模型已接管本盒**（layout 侧
    /// `apply_count1_region_segments` 置位）。与 `nested_spanner_box_segs` 非空判据
    /// 互补：spanner 前后区域内容全零时 segs 为空表，但整盒 bg/border 仍须抑制
    ///（空区域 = 零可见装饰，回落整盒绘制会把 wrapper 背景画满全高——
    /// multicol-span-float-004 红条实证）。painter 的 `spanner_segs_active` 须
    /// 同时消费本标志。count≥2 synth 路径（`is_nested_spanner_wrapper`）不经此。
    pub is_nested_spanner_deco_segmented: bool,
    /// R4519：bordered nested-spanner wrapper 的**子元素 fragment 绘制条目**（非空时
    /// painter 逐条目在 `paint_x/paint_y` 绘子子树并裁剪到 clip 矩形，取代按 cso 的
    /// 通用列片段循环）。坐标同为 wrapper border-box 相对。
    pub nested_spanner_child_frags: Vec<NestedSpannerChildFrag>,
    /// 是否为布局容器（flex/grid/table）。
    /// 布局容器建立 BFC（CSS Flexbox §3, CSS Grid §3），
    /// 其子元素由各自的布局算法定位，不走 IFC。
    pub is_layout_container: bool,
    /// R1318 §8.3.1 containment 标志：本容器的 in-flow 子中是否有**空块**（collapse-through）
    /// 被应用了正 clearance。由 `adjust_float_positions` 设置（仅空块 cleared）；
    /// `exclude_floats_from_non_bfc_auto_height` 据此跳过收缩——clearance 破坏 collapse-through，
    /// trailing 折叠链留父内（contained），容器高度已由 containment 计算确定，不应被
    /// 「float 不计高度」路径覆盖。
    pub had_clearance: bool,
    /// R4060：自身 `contain: size`（含 strict）标志——converter 已把 content-based auto
    /// 高折 CIS-or-0 **definite** 值（css-contain-1 §containment-size + css-sizing-4
    /// §intrinsic-size-override）。后处理各「auto-height 容器按子底边重算/回填」pass
    ///（float_positioning BFC 重算、R1743 backfill 等）据此跳过：definite used size 胜
    /// 内容底边回填（contain-size-block-001/button-002：contained 容器被撑回内容高）。
    pub has_size_containment: bool,
    /// R1321/R1322 §8.3.1 containment-applies 标志：本容器是否进入 containment 分支
    ///（auto-height 非 BFC + empty cleared block），**无论是否扩张高度**。区别于
    /// `had_clearance`（仅扩张时置 true，供 exclude_floats 跳过）；`clearance_active`
    /// 供 sibling-shift 位移后续兄弟——即使未扩张（如 margin-collapse-clear-014：
    /// parent 已 200，containment 算出亦 200），cleared trailing 链仍不应泄漏到父
    /// margin_bottom → sibling-shift 仍须火。配合 declared_margin_bottom 区分泄漏 vs
    /// declared mb（避 margin-collapse-027 #div2{margin-bottom:2em} 回归）。
    pub clearance_active: bool,
    /// R5109 §8.3.1/§9.5.2 clearance 修正后的 extent 缩减量：本盒在 taffy 布局之后被
    /// clearance 相关修正（R3808 collapsed-mt 泄漏撤销、containment 收缩臂）缩小的
    /// margin-box extent 总量。祖先盒的 taffy 高度按修正前的子 extent 计算（taffy 不
    /// 建模 clearance），若不向上传播则祖先残留泄漏 margin 高（margin-collapse-157/142：
    /// test/td 内容高多出 16/64px 露红底）。`shift_siblings_after_clearance_containment`
    /// 消费本值（后序上浮：后续兄弟上移 + 祖先缩高），消费后清零防重入双计。
    pub clearance_extent_reduction: f32,
    /// 空 cleared 子触发的 containment 把本盒 auto 高度撑高的 border-box 增量。
    /// taffy 祖先高度仍按撑高前的子 extent 计算；`grow_ancestors_after_clearance_expansion`
    /// 消费本值，把后续 in-flow 兄弟下移并把祖先 auto 高同步加大。消费后清零。
    pub clearance_extent_growth: f32,
    /// R5212 §9.5.2 forced clearance：本盒（clear 盒）的邻接 top-margin 链被
    /// clearance 吸收（direct-float 或 R1393 nested 变体，盒顶贴 float 底）。
    /// 折入该链的首流内子（R5210 链值折叠语义）其字段 mt 已随整链上折吸收，
    /// 本级重放须抑制——供 float 重定位 walk 的 `ClearValue::None` 臂门控。
    pub clearance_chain_absorbed: bool,
    /// R5205：跨块 clamp 容器的净收缩量（位置差口径，含末子 bottom margin 吸收差额）
    /// ——`apply_cross_block_line_clamp` walk 尾收缩容器高后，布局期定位的后续兄弟 y
    /// 与祖先高仍是收缩前值（line-clamp-023 的 Following content 下移 = 2 隐藏行高）。
    /// `shift_siblings_after_clamp_shrink` 消费（后续 in-flow 兄弟上移 + 祖先 auto 高
    /// 收缩并继续上抛），消费后清零防重入双计。
    pub clamp_shrink_delta: f32,
    /// R5436（CSS2 §10.3.5 shrink-to-fit）：本表最近一次 `apply_table_size_constraints`
    /// 记录的纯 grid extent（列轨 + border-spacing 周界，**不含** caption 下界——caption
    /// 可溢出表盒（§17.4.1），fit 判定仍消费 caption-inclusive intrinsic）。仅
    /// fix_table_among_floats C 步 beside 臂消费：auto-width 表 beside 目标宽 =
    /// min(grid extent, gap)，替代无条件填 gap。0 = 无信号（非表盒 / 表布局未跑，
    /// 回退旧填 gap 语义）。
    pub table_grid_max_width: f32,
    /// 是否为「孤立 table-internal 元素」（display:table-row-group/table-row/table-cell 等，
    /// 且父元素非 table/table-internal）——CSS Tables §2.4 应为其生成匿名 table 包装盒。
    /// 此标记让该元素在 establishes_bfc 中被视为匿名 table（建立 BFC，隔离 margin 折叠
    /// + 包含浮动），由 mark_anonymous_table_roots 预处理在 adjust_float_positions 之前设置。
    pub is_anon_table_root: bool,
    /// R5168（CSS2 §17.2.1 匿名 table-cell）：本盒是 table-row 内连续 inline 子合并
    /// 包裹出的匿名 cell。盒无独立 DOM 身份——`node_id` 借宿主行的（R109 block-mixed
    /// 片段盒同款先例），实际内容范围由 `fragment_node_ids`（被吞并子的 DOM id）圈定，
    /// IFC 收集/paint Path B 均按 fragments 走。语义只认盒旗标，不信 node_id 的样式。
    pub is_anon_table_cell: bool,
    /// R3814：table-caption 盒（CSS2 §17.4.1：caption 建立独立格式化上下文——子元素
    /// margin 不与 caption 自身 margin 折叠，内部 margin 链 contained）。
    pub is_table_caption: bool,
    /// 多列容器的列间距（column-gap），由 layout 层设置，paint 层用于裁剪。
    /// 非 multicol 容器为 0.0。
    pub column_gap: f32,
    /// R5584：本 multicol 容器处于 **wrap 行模型**（css-multicol-2 #cwr：固定列高
    /// 或显式 wrap 的分配臂行距生效）。paint 层据此放行 R1039 的溢出行——wrap 行
    /// 溢出容器盒可见（overflow:visible 默认），不得按 inline 溢出模型跳行/交容器
    /// 余高裁剪。非 multicol 或无行距路径为 false。
    pub column_wrap_rows: bool,
    /// R5604B（css-gaps §row/col rules + css-multicol-2 #cwr）：spanner 路径 wrap
    /// 行模型的**名义行带**（内容相对 (top, bottom)）。spanner 容器的 region/spanner
    /// 按文档序流过固定行网格（row k = k×pitch..k×pitch+col_h），region 0 均衡缩行、
    /// spanner 叠于带内、后续区域从残容起填满切片——cso col_top 聚类会被填满边界
    /// 碎裂且 R4499 清 region 子 cso，paint 端行带唯一可靠源即本字段。空 =
    /// 非 spanner wrap 路径（paint 回落 cso 聚类）。
    pub column_wrap_row_bands: Vec<(f32, f32)>,
    /// R5604B：wrap 行模型相邻行之间的行距带（(top, bottom)，内容相对）——行规则
    /// 绘制位置。spanner 叠带（region 0 末与 sliver 之间等）不在其中，paint 端据
    /// 此排除伪行规则带。空 = 无行距带（单行或非 wrap）。
    pub column_wrap_gap_bands: Vec<(f32, f32)>,
    /// 是否为块级元素（用于 float/clear 后处理判断）。
    ///
    /// CSS 规范中 clear 属性仅适用于块级元素。
    /// 此标志在构建布局树时根据 computed display 值设置。
    pub is_block_level: bool,
    /// 是否为 position: relative（后处理步骤需保留 relative 偏移）。
    pub is_relative: bool,
    /// border-collapse: collapse 时各边的边框颜色覆盖（RGBA u32）。
    /// 侧边索引：0=top, 1=right, 2=bottom, 3=left。
    /// None 表示无覆盖（使用 ComputedStyle 中的颜色）。
    /// Option<Box> 堆侧化（layout_box_size_pin 钉值）：仅 collapse 表的
    /// 带颜色覆盖盒分配，其余每盒 8 B 指针。
    pub collapsed_border_color_overrides: Option<Box<[Option<u32>; 4]>>,
    /// border-collapse: collapse 时各边的边框样式覆盖。
    /// 侧边索引：0=top, 1=right, 2=bottom, 3=left。
    /// 当边框冲突解决后获胜方的样式与单元格原始样式不同时设置。
    pub collapsed_border_style_overrides: [Option<zero_style_system::BorderStyleValue>; 4],
    /// border-collapse: collapse 时标记哪些边是表格外边缘。
    /// 侧边索引：0=top, 1=right, 2=bottom, 3=left。
    /// 外边缘的边框不进行厚度减半（因为没有邻居共享），
    /// 内边缘的边框减半以避免与邻居重叠。
    pub collapsed_border_outer_edge: [bool; 4],
    /// R5286：winner-center collapse 表的周界胜者格线半宽。
    /// 侧边索引：0=top, 1=right, 2=bottom, 3=left。layout 端
    /// apply_table_size_constraints 装配时写入（非 winner-center/非 collapse
    /// 表保持 None）。paint 端背景 positioning area 按此内缩——collapsed 表
    /// 周界格线以盒缘为中心（盒 = 外延），chromium 的定位区 = 外延 − 周界
    /// 胜者半宽（bc-table-001 k=144 像素实证）；按声明 border 全宽内缩会
    /// 多缩半格线，对角渐变平铺相位错 (3,2) 整块失配。
    /// Option<Box> 堆侧化（layout_box_size_pin 钉值，仿 inline_relpos_shifts）：
    /// 仅 winner-center collapse 表盒分配，其余每盒 8 B 指针。
    pub collapsed_border_outer_half: Option<Box<[f32; 4]>>,
    /// 元素的 writing-mode（用于 paint 阶段旋转文字和后处理轴交换）。
    pub writing_mode: WritingModeValue,
    /// R4443：声明值为 `sideways-lr` 的旁路标记（paint 字形 −90° CCW + 列内自下而上）。
    pub writing_mode_sideways_lr: bool,
    /// 是否为匿名文本项（flex/grid 容器中的文本节点包装）。
    ///
    /// CSS Flexbox §4 规定，flex 容器中的连续文本内容生成匿名 flex item。
    /// 此标志告诉 paint 系统 node_id 指向的是文本节点本身（而非元素节点），
    /// paint 应直接渲染该文本节点的内容，而非查找子文本节点。
    pub is_anonymous_text_item: bool,
    /// CSS `order` 属性值（默认 0）。
    ///
    /// CSS Flexbox §5.4: flex item 的视觉顺序由 order 属性决定。
    /// taffy 0.7 不支持 order，因此需要在后处理中对 flex 容器的子元素按 order 排序。
    pub css_order: i32,
    /// 多列布局额外列片段信息。
    ///
    /// 当一个子元素高度超过列高时（column breaking），它需要视觉上
    /// "跨列"显示 — 同一个子元素在多个列中出现，每列显示其不同高度切片。
    ///
    /// 子元素的主位置（第一个片段）存储在 `x/y` 中。
    /// 此字段存储额外的片段信息，每条格式为：
    /// `(x_in_container, y_in_container, column_x, column_width, col_top, col_h)`
    ///
    /// - `x_in_container`: 片段在容器内容区域中的 x 坐标
    /// - `y_in_container`: 片段在容器内容区域中的 y 坐标
    ///   （含负偏移，使子元素内容不同垂直范围可见）
    /// - `column_x`: 该列在容器内容区域中的起始 x 坐标（用于 paint 层裁剪）
    /// - `column_width`: 列宽度（用于 paint 层水平裁剪）
    /// - `col_top`: 该片段列顶 y（片段在列内的起始 y，用于 R1039 paint 垂直裁剪）
    /// - `col_h`: 该片段视觉高度（slice 高度，用于 R1039 paint 裁到 fragment slice）
    ///
    /// paint 系统对每个额外片段重新绘制子元素，并裁剪到对应列的区域。
    pub column_span_offsets: Vec<(f32, f32, f32, f32, f32, f32)>,
    /// 行内布局结果（来自 layout engine 的 IFC 运行）。
    ///
    /// 当设置时，paint 系统直接复用这些结果渲染文字，不再重新运行 IFC。
    /// 这消除了 paint IFC 字体度量不一致的系统性问题。
    pub inline_layout: Option<Vec<InlineLayoutLine>>,
    /// 存储行内布局结果时的容器宽度。
    ///
    /// paint 使用前会验证当前 content_width 是否匹配此值。
    /// 若不匹配（如 table/multicol 后处理改变了宽度），
    /// paint 回退到重新运行 IFC。
    pub inline_layout_width: f32,
    /// R5427：本盒直系行内内容的溢出 span（content-box 系 (max_right, max_bottom)）。
    ///
    /// 由 `compute_final_inline_layouts` 在 IFC 运行后聚合（store-gate return 之前，
    /// **所有**文本容器都写，含非 stored 容器——`inline_layout` 只对 pure-Ahem 容器存储，
    /// paint 的 `scrollable_overflow_extent` 行内臂在 `inline_layout` 为 None 时回退消费
    /// 此 span（滚动容器门同口径）。只存标量、不落 `inline_layout`：后者翻转 use_stored
    /// 路径会引入非 Ahem 字体度量失真（R5227 oof_static_line_bottom 同款理由）。
    /// 空行集 / 垂直书写模式 = `None`。
    pub inline_overflow_extent: Option<(f32, f32)>,
    /// R2467 line-clamp slice 2：layout 期 IFC `apply_line_clamp_cap` 是否真的截断了行
    ///（容器 `line-clamp: Count(n)` 且原始行数 > n）。
    ///
    /// **为何需要独立标志**：stored 路径（pure-Ahem 容器）下 `inline_layout` 已被 cap 到
    /// n 行，paint 看到的行数 ≤ n → 旧 `line_ys.len() > max` 判定永不成立 → ellipsis 漏渲。
    /// 此标志由 layout 期 IFC `clamped` 镜像（`inline_finalization.rs compute_final_*`），
    /// paint 据此在 stored 路径补 ellipsis（text.rs line-clamp 后处理）。non-stored 路径
    ///（非 Ahem）paint IFC 用空 styles 重跑不 cap → 全量行 → `line_ys.len() > max` 仍可独立触发。
    pub line_clamp_clamped: bool,
    /// R5432（css-overflow-4 §block-ellipsis）：本容器末保留行内容被 ellipsis **整行
    /// 置换**（IFC R5342 strut 改写臂命中，`clamp_strut_applied` 镜像，与
    /// `line_clamp_clamped` 同站点）。paint stored 路径据此清零该行全部 glyph 并把
    /// ellipsis 落行首（block-ellipsis-018：被置换 span.red 1.5em 大字照绘 = 红泄漏）。
    pub line_clamp_strut_displaced: bool,
    /// R5454（css-overflow-4 §block-ellipsis）：justify 容器 clamp 末保留行再对齐把
    /// ellipsis 计入 justify 分配项（IFC `clamp_ellipsis_justify_flush` 镜像，与
    /// `line_clamp_strut_displaced` 同站点）。paint ellipsis 定位据此落线尾
    /// `[line_limit − ell, line_limit)`（realign 的 ellipsis 槽位，末 gap 与 kept
    /// 间隔同宽 expansion），而非默认紧贴末 glyph——ref `text-align-last:justify`
    /// 行（block-ellipsis-032 box3）'…' 为独立分配项，紧贴落位差 1 个 gap。
    pub line_clamp_ellipsis_justify_flush: bool,
    /// R3768 line-clamp slice 3：跨块盒 clamp 中，预算在该子用尽时该子可见行数上限
    ///（container 预算余量）。paint 期该子自身样式无 line-clamp（max_lines=None），
    /// 从此字段取 cap：非 stored 路径 paint IFC 全量行 → 按此 cap 截 glyph + 补 ellipsis。
    /// stored 路径（inline_layout 已截）不需要（行数已 ≤ cap，line_clamp_clamped 触发）。
    pub line_clamp_cap: Option<usize>,
    /// R3768 line-clamp slice 3：跨块盒 clamp 中，位于 clamp point 之后的 in-flow 子盒
    /// 被整体「跳过」（css-overflow-4：后续盒子不渲染不占位）。几何已清零（height 0 +
    /// inline_layout 清空），此标志供 paint 跳过整棵子树（防红/背景照绘）。
    pub line_clamp_hidden: bool,
    /// R3790：跨块 clamp 容器标志——容器经 `apply_cross_block_line_clamp` 收缩后，其
    /// 内容（含 clamp 点前的 float 溢出部分）裁剪到容器 padding-box（css-overflow-4
    /// with-floats-006 assert「clipped to the line-clamp container's content edge」；
    /// 容器自身 overflow 仍 visible，paint 据此加隐式 clip）。由 postprocess walk 尾置位。
    pub line_clamp_clip: bool,
    /// 文本节点的 font_size 映射（来自 layout engine 的 IFC 运行）。
    ///
    /// paint 系统在运行空 styles IFC 后，使用这些正确的 font_size 值
    /// 计算基线偏移，避免 16px 默认值导致的字形定位错误。
    pub text_node_font_sizes: NodeIdMap<f32>,
    /// 文本节点是否使用 Ahem 字体的映射（来自 layout engine 的 IFC 运行）。
    ///
    /// paint 系统在运行空 styles IFC 时无法检测 Ahem 字体（无 style 信息），
    /// 使用此映射正确设置 is_ahem 标志，使字符宽度计算使用 1.0×font_size
    /// 而非默认的 0.55×font_size。
    pub text_node_is_ahem: NodeIdMap<bool>,
    /// R3778：文本节点的有效 white-space 三标志映射（来自 layout IFC 的 run 解析）。
    ///
    /// paint 系统重跑 IFC（空 styles）时无法感知 inline 包裹层声明的 white-space
    ///（容器级标志近似使其丢失），使用此映射恢复 run 级标志（line-clamp-014 类）。
    pub text_node_ws_overrides: NodeIdMap<crate::inline::RunWhiteSpace>,
    /// R4374：文本节点的回退链垂直度量映射 `(glyph_ascent, glyph_descent)`
    /// （来自 layout IFC 最终行盒贡献，已按 line-height normal/explicit 归一）。
    /// paint 系统重跑 IFC（空 styles）时经 `glyph_verticals_overrides` 复用，
    /// 无需再判 line-height 语义。
    pub text_node_glyph_verticals: NodeIdMap<(f32, f32)>,
    /// R5250（CSS2 §9.3.2 relative positioning）：本容器 IFC 内各 run 归因节点的
    /// relative inset 视觉位移 `(dx, dy)` 映射（compute_final 以真实 styles 构建，
    /// 容器自身 inset 不入表——taffy 已随盒施加）。纯 inline 非替换盒无 taffy 节点
    /// 无人施加 inset（R5225 判例对其不成立），stored IFC 映射与 paint Path B
    /// （空 styles 重跑，无 styles 可判）据表平移 fragment。`ZW_RELPOS_INLINE_SHIFT=0`
    /// 回退静态位行为。
    ///
    /// R3441/ZRG-2026-08-18-01：LayoutBox 每盒放大直接放大树构造/遍历成本
    ///（per-box 常驻 `NodeIdMap` 曾致 +80 B ≈ 遍历 -25%），故盒侧仅存
    /// `Option<Box<_>>`（8 B，多数盒无 relative inline 子 = None 零分配），
    /// 表本体按需堆分配。
    pub inline_relpos_shifts: Option<Box<NodeIdMap<(f32, f32)>>>,
    /// 文本节点的 letter-spacing 映射（来自 layout engine 的 IFC 运行）。
    ///
    /// paint 系统在运行空 styles IFC 时无法获取 letter-spacing（无 style 信息），
    /// 使用此映射正确设置字符间间距。
    pub text_node_letter_spacing: NodeIdMap<f32>,
    /// 文本节点的 word-spacing 映射（来自 layout engine 的 IFC 运行）。
    ///
    /// paint 系统在运行空 styles IFC 时无法获取 word-spacing（无 style 信息），
    /// 使用此映射正确设置词间间距。
    pub text_node_word_spacing: NodeIdMap<f32>,
    /// 文本节点的 line-height 映射（来自 layout engine 的 IFC 运行）。
    ///
    /// paint 系统在运行空 styles IFC 时无法获取 line-height（无 style 信息），
    /// 回退为 font_size * 1.2 近似值。对于使用自定义 line-height（如 line-height: 2）
    /// 的元素，近似值会导致行盒高度与 layout IFC 不一致。
    /// 使用此映射确保 paint IFC 的行盒高度与 layout IFC 一致。
    pub text_node_line_heights: NodeIdMap<f32>,
    /// 文档字体的真实 ascent / em，供空 styles 的 paint IFC 恢复基线。
    pub text_node_ascent_ratios: HashMap<NodeId, f32>,
    /// 文本节点的 text-transform 映射（来自 layout engine 的 IFC 运行）。
    ///
    /// **R1012 Phase A IFC 统一首切**：text-transform 须在行断前应用，使 layout
    /// 用转换后文本宽度行断。但 paint Path B 重跑 IFC 时 styles 为空，无法读取
    /// 父元素的 text-transform → 行断用原文 → 与 layout 不一致。此映射（key = 文本
    /// 节点 NodeId）由 `store_font_sizes_from_ifc` 在 layout 期填充，paint Path B
    /// 据此构造 `text_transform_overrides`（re-key 到父元素），让 `collect_inline_items`
    /// 在空 styles 下也能应用 transform。空 map（默认）= None = 原文，零回归。
    pub text_node_text_transform: NodeIdMap<zero_style_system::TextTransformValue>,
    /// Path B bidi 恢复集合（按 inline owner 元素 id）：`plaintext` = 需要恢复
    /// `unicode-bidi: plaintext`（R3840）；`isolated` = `unicode-bidi:
    /// isolate/isolate-override`（含 `<bdi>`，R5337）——paint Path B 空 styles 下恢复
    /// `is_isolated_bidi` run 旗标（段落级 UBA 回退门）。
    /// `Option<Box<_>>`（8 B，多数盒无 bidi 特例子 = None 零分配，同
    /// `inline_relpos_shifts` 先例——layout_box_size_pin 堆侧化纪律）。
    pub path_bidi_nodes: Option<Box<PathBidiNodes>>,
    /// R4310：声明竖排 writing-mode（vertical-rl/lr）的 inline 元素集合（key = 元素
    /// NodeId）。FLAT_CHILD_WALK 的竖排子门信号——walk 不得展开竖排子（其内容有
    /// 自身盒几何/列偏移，扁平化进水平 IFC 会丢失原点，ruby-overhang-spaces-
    /// vertical-004/006 实证）。layout IFC 有 styles 直判；paint Path B 空 styles
    /// 读此集合（`store_font_sizes_from_ifc` 按 run owner 填充——竖排子经 layout 侧
    /// 同一判定门必然走 flatten 持有 run，故覆盖完备）。
    pub inline_vertical_nodes: NodeIdSet,
    /// R4312：含**块级元素子**（display 非 inline 级）的 inline 元素集合（key = 元素
    /// NodeId）。FLAT_CHILD_WALK 的块子门信号——块子经 R109 block-in-inline 机制
    /// 处理，walk 展开会改变盒树/intrinsic 测量（td>span>div{width:500} cell 被过测
    /// 到 500px，r1153_table_cell_inline_child_not_over_measured 实证）。填充方式同
    /// `inline_vertical_nodes`。
    pub inline_block_child_nodes: NodeIdSet,
    /// t-trending（CSS2 §9.2.1.1）：含**在流**块级元素子（display 非 inline 级且
    /// position 非 absolute/fixed——离流块子不入块流、不触发匿名块拆分）的 inline
    /// 元素集合（key = 元素 NodeId）。flatten 泄漏门（块子文本不扁平进宿主 IFC）的
    /// paint Path B（空 styles）判定信号——R4312 集合（`inline_block_child_nodes`）
    /// 语义更宽（含离流块子），不复用。填充方式同 `inline_vertical_nodes`。
    /// Option<Box> 堆侧化（layout_box_size_pin：per-box 常驻仅极少数盒持有）。
    pub inline_flow_block_child_nodes: Option<Box<NodeIdSet>>,
    /// R5177（CSS 2.1 §16.1）：computed color 与父元素不同的 inline 元素集合（key =
    /// 元素 NodeId）。FLAT_CHILD_WALK 折回门的 paint Path B（空 styles）判定信号——
    /// color 不一致的纯文本 inline 子折回外层会把子树文本归因外层，paint 侧 R358
    /// per-fragment color 按外层色渲染（outline-027：span>div{display:inline;
    /// color:lime} 的 XX 折回 span 画成容器黑）。layout IFC 有 styles 直判；paint
    /// 读此集合（`store_font_sizes_from_ifc` 按 run owner 填充——divergent 子经
    /// layout 同一判定门被拆分为独立 run 持有者，覆盖完备）。
    pub inline_color_divergent_nodes: NodeIdSet,
    /// R5235（R1576/R2156 配套）：layout IFC 中 **R1576 递归臂实际触发**的 inline
    /// 元素集合（key = 元素 NodeId；`inline_elem_has_nested_inline_block` 判真即记录，
    /// 含嵌套递归层触发者）。paint Path B（空 styles）重跑 IFC 时该 BFS 判定逐节点
    /// `styles.get` 失败即 continue、恒 false → inline 元素含原子后代（img 等）时落
    /// FLAT_CHILD_WALK，原子后代在 walk leaf 分支（无文本无 frame）被 `continue`
    /// 丢弃 → items 无 InlineBlock 项 → img 后文本少推进一个原子宽
    /// （before-after-positioned-001 盒3/4 叠盖形态根因）。layout 趟触发即记录；
    /// paint 读此集合逐位镜像同一分叉（`collect_inline_items` R1576 臂）。kill-switch
    /// `ZW_NESTED_ATOMIC_SIGNAL=0`（记录与消费同关，回退旧行为）。
    pub inline_nested_atomic_nodes: NodeIdSet,
    /// R3840：元素级 `unicode-bidi: bidi-override` 映射（key = inline owner 元素
    /// NodeId，value = 方向 rtl?）。paint Path B 空 styles 恢复 per-run 字符反转。
    pub text_node_bidi_overrides: NodeIdMap<bool>,
    /// R1464：文本节点的 font-family 映射（key = 文本节点 NodeId，value = 父元素的
    /// font_family 列表）。paint Path B 空 styles 下无法读 per-fragment font-family，
    /// 导致非-Ahem webfont/跨字体 inline 全回落容器字体（R1464 root cause）。layout 期
    /// 存父元素 font_family，paint 据此解析 per-fragment FontId。
    pub text_node_font_families: NodeIdMap<Vec<String>>,
    /// 文本/inline run 的 `font-size-adjust` 计算值，供 paint Path B 恢复。
    pub text_node_font_size_adjust: NodeIdMap<zero_style_system::FontSizeAdjustValue>,
    /// 内联元素的 (font_size, line_height) 映射（来自 layout engine 的 IFC 运行）。
    ///
    /// 与 text_node_font_sizes/line_heights 不同，此映射以元素自身的 NodeId 为键，
    /// 供 paint IFC 在处理内联元素（非文本节点）时使用。
    /// 内联元素在 paint IFC 中无法获取自己的样式（styles 为空），
    /// 导致 font_size 和 line_height 回退到默认值。
    /// 此映射确保 paint IFC 的内联元素使用正确的字体度量和行高。
    pub inline_element_metrics: NodeIdMap<(f32, f32)>,
    /// 内联元素的 (margin_left, margin_right) 映射（来自 layout engine 的 IFC 运行）。
    ///
    /// paint IFC 传入空的 styles HashMap，无法获取 inline 元素的水平 margin，
    /// 导致所有 margin 回退为 0。此映射以元素自身的 NodeId 为键，
    /// 供 paint IFC 在处理内联元素时使用正确的 margin 值。
    /// margin 不影响行断（仅影响水平偏移），因此传递到 paint IFC 是安全的。
    pub inline_element_margins: NodeIdMap<(f32, f32)>,
    /// R3837：内联元素的 (padding_left, padding_right) 映射（来自 layout IFC 的片段）。
    ///
    /// paint IFC 传入空的 styles HashMap，无法获取 inline 元素的水平 padding。
    /// 水平 padding 参与 inline 轴推进（CSS2.1 §8.4），与 margin 同通道恢复。
    pub inline_element_paddings: Option<NodeIdMap<(f32, f32)>>,
    /// 从 taffy 布局缓存中提取的 first_baseline（y 分量）。
    ///
    /// 仅对 flex/inline-flex/grid/inline-grid 容器有值。
    /// 用于 `adjust_inline_block_positions` 中计算 inline-flex/inline-grid
    /// 容器在父 IFC 中的基线位置，替代 font_size 近似。
    pub taffy_baseline: Option<f32>,
    /// R4380（CSS2 §10.8.1 inline-block 基线）：本盒（display:inline-block）内部
    /// **最后行盒基线**（相对自身 border-box 顶），由 `remeasure_inline_only_containers`
    /// 探针写入。父容器 IFC（含 `adjust_inline_block_positions` 的定位 IFC）据此把
    /// `InlineBlockBox.baseline` 从「盒高（底边）」修正为最后行盒基线——原子 inline
    /// 盒按基线对齐而非底边对齐。
    /// overflow 非 visible / 无行盒 / 垂直书写模式 = `None`（基线 = 底 margin edge，
    /// collect 既有 fallback 语义不变）。
    pub inline_block_baseline: Option<f32>,
    /// R109 §9.2.1.1 匿名块盒的片段文本节点覆盖。
    ///
    /// 当此 LayoutBox 是 inline 元素被 block 子元素拆分后的一个匿名块盒时，
    /// 设为其片段包含的 DOM 子节点（文本 + inline 元素）。paint/layout IFC
    /// 据此只收集该片段的 inline 内容（IFC.fragment_node_ids），而非 inline
    /// 元素的全部子节点。`None` = 正常盒（非匿名块片段）。
    pub fragment_node_ids: Option<Vec<NodeId>>,
    /// R5227（CSS2 §10.3.7 × §9.2.1.1）：容器 IFC 末行底（容器内容坐标）。
    ///
    /// compute_final 期为「宿 block-level absolute 子（top/bottom 全 auto 域）」的
    /// 文本容器记录，供 `abspos.rs fix_abspos_static_after_inline_content` 行底
    /// 静态位锚消费。**不落 `inline_layout`**——那会翻转 paint use_stored 路径
    ///（line-breaking-018/019 stored/Path B 分歧实证），本字段是布局侧标量，
    /// paint 零扰动。`None` = 不适用（无 abspos 静态位 pending 或无行盒）。
    pub oof_static_line_bottom: Option<f32>,
    /// R5452（css-overflow-4 §line-clamp）：本容器 IFC 被 line-clamp cap 后
    /// **保留行底**（容器内容坐标，`max(line.y + line.height)`）。
    ///
    /// compute_final 期为 `inline_ctx.clamped` 的容器镜像。用途：own-IFC-capped
    /// 容器（R2431 已在 IFC 内裁至 n 行）不落 `inline_layout` 时（非 pure-Ahem，
    /// store-gate 跳过），`apply_cross_block_line_clamp` 的 walk 尾部只能按子盒
    /// 底边重算高度——inline 子盒底边是 strut 常数盒（其行高 ≤ 行盒高），把容器
    /// 高度缩到保留行底之下（block-ellipsis-032 盒高失配实证：24 → 19.624）。
    /// 该场点容器高度语义 = clamp 边界 = 保留行底，walk 尾部以此作 extent 下限。
    /// **不落 `inline_layout`**（同 R5227 理由）。`None` = 未被 cap 或无行盒。
    pub clamp_kept_line_bottom: Option<f32>,
    /// R109 §9.2.1.1：此 inline 盒被 in-flow block-level 子元素拆分（生产端接线标记）。
    ///
    /// 当为 true 时，此盒自身的 paint IFC 应跳过——其直接文本已由其匿名块片段
    /// 子盒（带 fragment_node_ids）渲染。仅 env `R109_WIRE=1` 时由 build_subtree
    /// 标记的 inline 父盒为 true。
    pub is_r109_split: bool,
    /// R3893 §9.2.1.1 ②：此 block 容器做了混合内容拆分（inline 内容被匿名块盒包裹）。
    ///
    /// 当为 true 时，此盒自身的 paint IFC 应跳过——其直接文本已由 Inline 匿名块
    /// 片段子盒（带 fragment_node_ids）渲染；自身重跑 IFC 会以空 styles 丢失 block
    /// 子分类、把 block 子树文本吸收进容器流（text concatenation）。与
    /// [`Self::is_r109_split`]（inline 拆分宿主，同时抑制盒装饰）分立：block-mixed
    /// 宿主的片段是 plain Block 不继承盒模型，宿主的 bg/border 仍由自身绘制。
    pub is_r109_block_mixed: bool,
    /// R109 §9.2.1.1：此匿名块片段是其 split inline 片段序列的**首** Inline 片段。
    /// fragment border 边选择：首片段开放右分裂边（shrink 步骤置 border_right=0）。
    pub r109_first_fragment: bool,
    /// R109 §9.2.1.1：此匿名块片段是其 split inline 片段序列的**末** Inline 片段。
    /// fragment border 边选择：末片段开放左分裂边（shrink 步骤置 border_left=0）。
    pub r109_last_fragment: bool,
    /// R3991（CSS Display 3 §2.3）：并入本容器首行的 run-in 元素 DOM NodeId。
    /// build_subtree 判定通过时写入（后继块视角）；layout finalization 与 paint
    /// Path B 重跑 IFC 时经 `IFC::set_run_in_prepended` 前置收集 run-in 的 inline
    /// 内容。`None` = 无 run-in 并入。
    pub run_in_prepended: Option<NodeId>,
    /// R4328：本元素是**已并入后继块**的 run-in 盒（run-in 视角）——其 inline 内容
    /// 由后继块的 IFC 前置渲染，自盒须抑制 DOM 文本绘制（R3992 零尺寸测量只压了
    /// 测量面；paint 侧自盒 Path B 仍按 DOM 文本绘出内容于块外——run-in-breaking-001
    /// 「Run-in header」块外重影实证）。
    pub is_run_in_merged: bool,
    /// R4330：并入本容器首行的 run-in 元素的**分裂边框载荷**（后继块视角）——
    /// (border_left, border_right, border_top, border_bottom, color_u32)。
    /// run-in 内容以无盒 run 形式前置进本容器 IFC（无独立 LayoutBox 可挂边框），
    /// paint 侧据此对前缀首/末片段绘条（首片段左竖+顶横，末片段右竖+底横）。
    pub run_in_border: Option<RunInBorder>,
    /// 表格列背景绘制信息（CSS Tables §17.5.3 列背景）。
    ///
    /// `<col>`/`<colgroup>` 元素不生成常规流盒，其背景须由表格绘制算法特殊处理：
    /// 在单元格背景**之下**、按列绘制。仅含背景非透明或带 background-image 且
    /// 宽度 > 0 的列元素；顺序为 colgroup 在前、col 在后（colgroup 背景在下层）。
    /// 由 `collect_table_col_backgrounds` 在 position_cells 后填充。
    pub table_col_backgrounds: Vec<TableColBgEntry>,
    /// 行组/行背景的 cell 区域分段（CSS2 §17.5.1 表格层叠：separated 模式下
    /// row-group/row 层背景不覆盖 border-spacing gap，绘制须裁剪到 cell 区域并；
    /// 定位区仍为层盒全矩形——background-position 锚定整组）。
    /// 每项 = `(x, y, w, h)` 相对**该盒自身** border-box 原点；为空 = 无裁剪
    /// （paint 走整盒路径）。由 `collect_table_row_bg_segments` 在 post-process
    /// 填充，仅 separated 且 spacing > 0 且盒带非透明背景时非空
    ///（table-backgrounds-bs-rowgroup-001：连续块画法 gap 露表底、图相位漂移）。
    pub bg_cell_segments: Vec<(f32, f32, f32, f32)>,
    /// R1717：表格单元格文本的 vertical-align 内容偏移（px，正=向下）。
    ///
    /// CSS 2.1 表格单元格的 `vertical-align` 控制单元格**内容**在单元格内的垂直对齐
    ///（top/middle/bottom），与 IFC 内 inline 盒的 vertical-align（baseline 对齐）是不同
    /// 语义。ZW 单元格文本经 IFC 在 paint 期渲染（非 child box），故 table.rs 的 child-box
    /// 位移对 text-only cell 无效；改由 table.rs `position_cells` 据单元格预-extra 文本高度
    /// 算出 dy 写入此字段，paint_text 据此偏移文本起点。仅 middle/bottom 非 0；top/baseline=0。
    /// kill-switch `ZW_TABLE_CELL_VALIGN_IFC=0` 关闭（default-on）。
    pub valign_offset: f32,
    /// R5264（CSS2 §17.6.2 格线模型内容原点）：collapse cell 内容原点半框修正
    /// (dx, dy)，负值（= −½胜出上/左边框宽）。
    ///
    /// 格线模型（R5262 格线原点平移 + R5241 半框行高/列宽）下，chromium 的 cell
    /// 内容盒 = 盒跨（格线到格线）内缩**胜出边框宽的一半**/缘——共享带以格线为
    /// 中心跨画双邻，内容按整框内缩会留 ½框护城河并错位 +½框（001d 白字母 +10
    /// 咬带 1.00% 残差全解实证；ref 马赛克槽位算术 + p001/p002 chromium 位图取证）。
    /// table.rs `apply_collapse_content_half_shift` 在 resolve 之后设置：子树平移与
    /// content 口径当场生效，此字段供 paint 文本原点（text-only cell 的 IFC 走
    /// border+padding 推导，无子盒可平移）同源消费，语义同 `valign_offset`。
    pub collapse_half_shift: (f32, f32),
    /// R-s1027a：R2156 虚拟 inline 包装**自身名下**文本 fragment 的容器坐标 bbox
    /// 并集（key = 包装元素 NodeId，value = (min_x, min_y, max_x, max_y)；盒缘
    /// 口径同 [`LayoutBox`] R5295 = 首片段 x − 自身 padding_left，y = fragment
    /// y + line.y 绝对位）。sync 期记账（[`crate::inline_finalization`]）、终末
    /// 合成回填消费（[`crate::engine::inline_wrapper_box`]）——含文本虚拟包装的
    /// 合成盒 = 提升原子子盒并集 ∪ 自身文本 fragment 带（模块文档 p109 挂账
    /// 展开：此前仅合成子树无文本包装，含文本包装 gBCR 恒 0×0）。vertical /
    /// R5215 混排跳过面不记账 = 回填端维持无盒豁免。堆侧化（`Option<Box>` 8 B，
    /// 多数盒无虚拟包装 = None 零分配，`layout_box_size_pin` 钉约束）。
    #[allow(clippy::type_complexity)] // R-s1027a：NodeId→四元 bbox 堆侧化映射形态
    pub virtual_wrapper_frag_bboxes: Option<Box<NodeIdMap<(f32, f32, f32, f32)>>>,
}

impl LayoutBox {
    /// 获取绝对位置（从根节点开始累加）。
    ///
    /// 递归累加自身和所有祖先节点的 x/y 偏移。
    pub fn absolute_position(&self) -> (f32, f32) {
        // 当前盒子的位置已经是相对于父元素的，
        // 需要递归累加。但 LayoutBox 树中每个节点的 x/y
        // 是相对于父元素内容区域的偏移。
        // 对于根节点，x/y 就是绝对位置。
        // 对于子节点，需要累加。
        // 注意：此方法只能计算从自身开始的坐标，
        // 完整的绝对位置需要在递归时传入父节点的绝对位置。
        (self.x, self.y)
    }

    /// 递归计算绝对位置（传入父级绝对位置）。
    pub fn absolute_position_with_parent(&self, parent_abs_x: f32, parent_abs_y: f32) -> (f32, f32) {
        (parent_abs_x + self.x, parent_abs_y + self.y)
    }

    /// 获取盒子总面积（含 margin）。
    pub fn outer_area(&self) -> f32 {
        let total_width = self.margin_left + self.width + self.margin_right;
        let total_height = self.margin_top + self.height + self.margin_bottom;
        total_width * total_height
    }
}

impl Default for LayoutBox {
    fn default() -> Self {
        Self {
            inline_reported_rect: None,
            hoisted_atomic: false,
            in_r6922_zone: false,
            node_id: None,
            writing_mode_sideways_lr: false,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            content_x: 0.0,
            content_y: 0.0,
            content_width: 0.0,
            content_height: 0.0,
            border_top: 0.0,
            border_right: 0.0,
            border_bottom: 0.0,
            border_left: 0.0,
            padding_top: 0.0,
            padding_right: 0.0,
            padding_bottom: 0.0,
            padding_left: 0.0,
            margin_top: 0.0,
            margin_right: 0.0,
            margin_bottom: 0.0,
            margin_left: 0.0,
            declared_margin_top: 0.0,
            declared_margin_bottom: 0.0,
            declared_width_auto: false,
            declared_width_stretch: false,
            declared_width_px: None,
            declared_height_auto: false,
            calc_size_slot_height: false,
            margin_left_auto: false,
            margin_right_auto: false,
            children: Vec::new(),
            is_absolute: false,
            is_scroll_marker_group: false,
            is_scroll_marker: false,
            scroll_button_dir: 255,
            is_replaced: false,
            is_fixed: false,
            fixed_x_insets_all_auto: false,
            fixed_y_insets_all_auto: false,
            oof_static_mapped: false,
            is_sticky: false,
            is_flex_grid_item: false,
            is_abspos_cb: false,
            float: FloatValue::None,
            clear: ClearValue::None,
            overflow_x: OverflowClip::Visible,
            overflow_y: OverflowClip::Visible,
            overflow_clip_margin_box: OverflowClipMarginBox::PaddingBox,
            overflow_clip_margin_length: 0.0,
            z_index: 0,
            creates_stacking_context: false,
            scroll_x: 0.0,
            scroll_y: 0.0,
            is_flow_root: false,
            is_multicol: false,
            nested_row_limit: 0.0,
            is_table_caption: false,
            multicol_extent_hints: None,
            is_nested_spanner_wrapper: false,
            nested_spanner_col_bg: Vec::new(),
            nested_spanner_box_segs: Vec::new(),
            is_nested_spanner_deco_segmented: false,
            nested_spanner_child_frags: Vec::new(),
            is_layout_container: false,
            had_clearance: false,
            has_size_containment: false,
            clearance_active: false,
            clearance_extent_reduction: 0.0,
            clearance_extent_growth: 0.0,
            clearance_chain_absorbed: false,
            clamp_shrink_delta: 0.0,
            table_grid_max_width: 0.0,
            is_anon_table_root: false,
            is_anon_table_cell: false,
            column_gap: 0.0,
            column_wrap_rows: false,
            column_wrap_row_bands: Vec::new(),
            column_wrap_gap_bands: Vec::new(),
            is_block_level: false,
            is_relative: false,
            collapsed_border_color_overrides: None,
            collapsed_border_style_overrides: [const { None }; 4],
            collapsed_border_outer_edge: [false; 4],
            collapsed_border_outer_half: None,
            writing_mode: WritingModeValue::HorizontalTb,
            is_anonymous_text_item: false,
            css_order: 0,
            column_span_offsets: Vec::new(),
            inline_layout: None,
            inline_layout_width: 0.0,
            inline_overflow_extent: None,
            line_clamp_clamped: false,
            line_clamp_strut_displaced: false,
            line_clamp_ellipsis_justify_flush: false,
            line_clamp_cap: None,
            line_clamp_hidden: false,
            line_clamp_clip: false,
            text_node_font_sizes: NodeIdMap::default(),
            text_node_is_ahem: NodeIdMap::default(),
            text_node_ws_overrides: NodeIdMap::default(),
            text_node_glyph_verticals: NodeIdMap::default(),
            inline_relpos_shifts: None,
            virtual_wrapper_frag_bboxes: None,
            text_node_letter_spacing: NodeIdMap::default(),
            text_node_word_spacing: NodeIdMap::default(),
            text_node_line_heights: NodeIdMap::default(),
            text_node_ascent_ratios: HashMap::new(),
            text_node_text_transform: NodeIdMap::default(),
            path_bidi_nodes: None,
            inline_vertical_nodes: NodeIdSet::default(),
            inline_color_divergent_nodes: NodeIdSet::default(),
            inline_nested_atomic_nodes: NodeIdSet::default(),
            inline_block_child_nodes: NodeIdSet::default(),
            inline_flow_block_child_nodes: None,
            text_node_bidi_overrides: NodeIdMap::default(),
            text_node_font_families: NodeIdMap::default(),
            text_node_font_size_adjust: NodeIdMap::default(),
            inline_element_metrics: NodeIdMap::default(),
            inline_element_margins: NodeIdMap::default(),
            inline_element_paddings: None,
            taffy_baseline: None,
            inline_block_baseline: None,
            fragment_node_ids: None,
            oof_static_line_bottom: None,
            clamp_kept_line_bottom: None,
            is_r109_split: false,
            is_r109_block_mixed: false,
            is_multicol_region_fragment: false,
            r109_first_fragment: false,
            r109_last_fragment: false,
            run_in_prepended: None,
            is_run_in_merged: false,
            run_in_border: None,
            table_col_backgrounds: Vec::new(),
            bg_cell_segments: Vec::new(),
            valign_offset: 0.0,
            collapse_half_shift: (0.0, 0.0),
        }
    }
}

/// 行内布局行盒 — paint 系统复用的 IFC 结果。
///
/// 存储在 `LayoutBox.inline_layout` 中，避免 paint 系统重新运行 IFC。
/// 仅包含 paint 系统渲染文字所需的最小数据。
#[derive(Debug, Clone)]
pub struct InlineLayoutLine {
    /// 行盒 y 坐标（相对于容器内容区域）。
    pub y: f32,
    /// 行盒高度。
    pub height: f32,
    /// 行盒中的片段列表。
    pub fragments: Vec<InlineLayoutFragment>,
    /// 行盒基线相对行顶的 y（= ascent，CSS §10.8.1）。R816 linebox 度量统一 Phase 1：
    /// 由 compute_final 从 IFC LineBox 存储供 paint 复用。Phase 1 仅存储，paint 尚未读取。
    pub baseline_y: f32,
    /// 行盒 ascent（baseline 到行顶，含 half-leading 上半）。Phase 1 存储。
    pub ascent: f32,
    /// 行盒 descent（baseline 到行底，含 half-leading 下半）。Phase 1 存储。
    pub descent: f32,
}

/// 行内布局片段 — paint 系统使用的文本定位信息。
#[derive(Debug, Clone)]
pub struct InlineLayoutFragment {
    /// 片段 x 坐标（在行盒内）。
    pub x: f32,
    /// 片段 y 坐标（在行盒内，经过 vertical-align 后）。
    /// 对于 baseline 对齐：frag.y = baseline_y - height。
    /// 基线位置 = frag.y + height（不是 frag.y + font_size）。
    pub y: f32,
    /// 片段宽度。
    pub width: f32,
    /// 片段高度（line-height 盒高度，用于计算基线位置）。
    pub height: f32,
    /// 字体大小（用于字形渲染大小）。
    pub font_size: f32,
    /// 是否使用 Ahem 字体（影响字形宽度计算）。
    pub is_ahem: bool,
    /// R817 linebox 度量统一 Phase 2：片段**实际**字体是否 Ahem（来自 IFC run.is_ahem_font，
    /// 区别于容器级 `is_ahem`）。用于 paint is_ahem glyph 基线定位——仅对真正 Ahem 方块字形
    /// （ascent=font_size）应用 `baseline_y - font_size` 公式；容器为 Ahem 但片段实为其它字体
    /// （如 font-051 的 serif span）时为 false，保留旧 v_offset 行为避免回归。
    pub is_ahem_font: bool,
    /// 文本内容。
    pub text: String,
    /// BiDi 重排后的视觉字符到逻辑源码映射。
    pub source: Option<crate::inline::TextFragmentSource>,
    /// R4233：片段 run 的 letter-spacing（px）——paint glyph advance 须按片段值而非
    /// 容器盒值（span 声明 ls 与容器不同时两者错位，c542-letter-sp-001 行 3/4）。
    pub letter_spacing: f32,
    /// 对应 DOM 节点 ID（用于去重）。
    pub node_id: Option<NodeId>,
    /// 片段基线相对行顶的 y（baseline 对齐时 = line.baseline_y + vertical_align_offset）。
    /// R816 Phase 1 存储，paint 尚未读取（行为不变）。
    pub baseline_y: f32,
}

/// 布局结果 — 整个文档的布局树。
///
/// Clone（S1 帧指纹缓存）：root 为 `Arc` 共享，clone O(1)。
#[derive(Clone)]
pub struct LayoutResult {
    /// 根布局盒。
    ///
    /// `Arc` 共享：渲染管线每帧把同一布局树同时缓存（`cached_layout`）并返回给
    /// 调用方（hit-test / snapshot / 绘制），owned 深拷贝整树 2 次（4400 元素页面
    /// 数万节点分配）。`Arc` 化后 clone 为 O(1)；消费点经 deref coercion 免改。
    pub root: Arc<LayoutBox>,
    /// 视口宽度。
    pub viewport_width: f32,
    /// 视口高度。
    pub viewport_height: f32,
    /// Phase A slice 3（R2197）：paint 期须跳过的 orphan inline 元素 NodeId 集合。
    ///
    /// 这些元素经 `ZW_PHASEA_MULTI_INLINE` gate 跳过 taffy 节点（orphan，无原生
    /// LayoutBox），但 `compute_final` 已按父 IFC 行盒片段几何回填了 LayoutBox（加入
    /// 树），使 hit-test / struct-check（遍历 LayoutBox 树）能见到它们（修复 R2163
    /// 链接 hit-test 失效 + struct 计数）。paint 期它们的文本/背景已由父 IFC 片段
    /// 绘制（R639 part2），故须跳过 orphan LayoutBox 自身的递归绘制，避免双绘。
    /// 默认空集（无 multi-inline block 容器的页面）。
    pub paint_skip_node_ids: HashSet<NodeId>,
    /// R5467 缺陷 2¹⁹（css-writing-modes-3 §7.1 viv 叶）：paint 期 IFC 列断深度
    /// 须不约束（INFINITY 单列）的 viv 叶 NodeId 集合。
    ///
    /// mixed 竖排 walk（`orthog_mixed_block_extent`，2¹⁷/2¹⁸ extent 同臂）在 viv
    /// 叶（parent vertical + 自身 style vertical + 无流内块子）extent heal 的门全
    /// 过点标记。这些叶的盒面经矫正后，`content_height` 不再等于内容自然列深
    ///（域 A 塌 0、域 C 显式 height 单列宽），stored IFC 与 paint 重跑 IFC 以其
    /// 作列断深度 → 逐字断列多列横排溢出（探针 /tmp/zw-p219/：m7/m2 18 列
    /// x 步进 -20，chrome 单列纵溢）。painter 命中集切 INFINITY 深度。默认空集；
    /// 仅全量 compute 填充（增量路径不重跑 mixed walk）。
    pub viv_leaf_ifc_unconstrained_node_ids: HashSet<NodeId>,
    /// 刀 A'（CSS Grid §7.2.6）：grid 容器的 grid-template-columns/rows resolved
    /// used 值串表——键 = grid 容器 DOM NodeId，值 = (columns, rows) 全轨道 used
    /// px 串（隐式+显式原序，见 [`GridResolvedTracks`]）。仅全量 compute 路径填表
    ///（incremental 不刷新——gCS 消费面为静态桥重建臂，恒走全量重建布局）；非
    /// grid 容器节点不入表（engine 侧回落 computed 串化＝spec resolved=computed）。
    pub grid_resolved_tracks: HashMap<NodeId, GridResolvedTracks>,
    /// R5600（css-gaps-1 §gap-rules）：grid 容器 paint 期 gap rule 几何表——键 =
    /// grid 容器 DOM NodeId。两轴 track 物理坐标（content origin 系：起点累加
    /// used sizes/gutters，终点 = 起点 + used size）＋ item 线索引 span（occupancy
    /// /discontiguous/flanked 判定单源，taffy DetailedGridItemsInfo 直投）。仅全量
    /// compute 路径填表（同 [`LayoutResult::grid_resolved_tracks`] 语义；增量路径
    /// 空表——reftest 全量重建不受影响）。taffy 详细信息未出的容器（display:none
    /// /未建盒）不入表，paint 侧回落既有 item 聚类近似路径。
    pub grid_gap_geometry: HashMap<NodeId, GridGapGeometry>,
}

/// R5600：单 grid 容器两轴 track 物理坐标（content origin 系）＋ item 线索引 span。
#[derive(Clone, Debug, PartialEq)]
pub struct GridGapGeometry {
    /// 列轴 track 起点 x（每轨一个，track 0 起点 = 0）。
    pub column_starts: Vec<f32>,
    /// 列轴 track 终点 x（起点 + used size）。
    pub column_ends: Vec<f32>,
    /// 行轴 track 起点 y。
    pub row_starts: Vec<f32>,
    /// 行轴 track 终点 y。
    pub row_ends: Vec<f32>,
    /// item 占据区（1-indexed 网格线索引，taffy placement 原序）。
    pub items: Vec<GridItemSpan>,
}

/// R5600：单 item 占据区——1-indexed 网格线索引（line n = 第 n 条线）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridItemSpan {
    /// column-start 线（1-indexed，含）。
    pub col_start: u16,
    /// column-end 线（1-indexed，含——占据到 col_end-1 号 track）。
    pub col_end: u16,
    /// row-start 线。
    pub row_start: u16,
    /// row-end 线。
    pub row_end: u16,
}

/// 刀 A'：单 grid 容器两轴 resolved used 值串（CSS Grid §7.2.6）。
///
/// `Some("none")` 合法（grid 容器零轨道——空 explicit + 无 item 隐式轨）；
/// `None` ＝该轴容器未布局出轨道信息（engine 侧回落 computed 串化）。
#[derive(Clone, Debug, PartialEq)]
pub struct GridResolvedTracks {
    /// grid-template-columns resolved used 串。
    pub columns: Option<String>,
    /// grid-template-rows resolved used 串。
    pub rows: Option<String>,
}

impl LayoutResult {
    /// 生成稳定的文本快照，用于测试对比。
    ///
    /// 输出格式为每行一个节点的缩进树形结构，包含位置和尺寸信息。
    /// 坐标精度固定为 2 位小数，确保快照的稳定性。
    pub fn snapshot(&self) -> String {
        let mut buf = String::new();
        buf.push_str(&format!(
            "viewport: {:.2}x{:.2}\n",
            self.viewport_width, self.viewport_height
        ));
        self.root.snapshot_into(0, &mut buf);
        buf
    }
}

impl LayoutBox {
    /// 递归生成快照文本到 `buf`。
    fn snapshot_into(&self, depth: usize, buf: &mut String) {
        let indent = "  ".repeat(depth);
        let nid = self.node_id.map_or("-".to_string(), |id| format!("{:?}", id));
        buf.push_str(&format!(
            "{}[{}] pos=({:.2},{:.2}) size=({:.2},{:.2}) content=({:.2},{:.2} {:.2}x{:.2})",
            indent,
            nid,
            self.x,
            self.y,
            self.width,
            self.height,
            self.content_x,
            self.content_y,
            self.content_width,
            self.content_height,
        ));
        // 仅在非零值时输出 border/padding/margin
        if self.border_top > 0.0 || self.border_right > 0.0 || self.border_bottom > 0.0 || self.border_left > 0.0 {
            buf.push_str(&format!(
                " border=({:.2},{:.2},{:.2},{:.2})",
                self.border_top, self.border_right, self.border_bottom, self.border_left,
            ));
        }
        if self.padding_top > 0.0 || self.padding_right > 0.0 || self.padding_bottom > 0.0 || self.padding_left > 0.0 {
            buf.push_str(&format!(
                " padding=({:.2},{:.2},{:.2},{:.2})",
                self.padding_top, self.padding_right, self.padding_bottom, self.padding_left,
            ));
        }
        if self.margin_top > 0.0 || self.margin_right > 0.0 || self.margin_bottom > 0.0 || self.margin_left > 0.0 {
            buf.push_str(&format!(
                " margin=({:.2},{:.2},{:.2},{:.2})",
                self.margin_top, self.margin_right, self.margin_bottom, self.margin_left,
            ));
        }
        if self.is_absolute {
            buf.push_str(" abs");
        }
        if self.is_fixed {
            buf.push_str(" fixed");
        }
        if self.is_sticky {
            buf.push_str(" sticky");
        }
        if self.z_index != 0 {
            buf.push_str(&format!(" z={}", self.z_index));
        }
        buf.push('\n');
        for child in &self.children {
            child.snapshot_into(depth + 1, buf);
        }
    }

    /// 在布局树中按深度优先顺序查找第 N 个（0-indexed）节点。
    ///
    /// 返回 `(绝对 X, 绝对 Y, width, height)` 或 `None`。
    pub fn nth_box(&self, index: usize) -> Option<(f32, f32, f32, f32)> {
        let mut counter = 0usize;
        self.nth_box_inner(0.0, 0.0, index, &mut counter)
    }

    fn nth_box_inner(
        &self,
        parent_x: f32,
        parent_y: f32,
        target: usize,
        counter: &mut usize,
    ) -> Option<(f32, f32, f32, f32)> {
        let abs_x = parent_x + self.x;
        let abs_y = parent_y + self.y;
        if *counter == target {
            return Some((abs_x, abs_y, self.width, self.height));
        }
        *counter += 1;
        for child in &self.children {
            let cx = abs_x + self.content_x;
            let cy = abs_y + self.content_y;
            if let Some(result) = child.nth_box_inner(cx, cy, target, counter) {
                return Some(result);
            }
        }
        None
    }

    /// 统计布局树中的节点总数（含自身）。
    pub fn count_boxes(&self) -> usize {
        1 + self.children.iter().map(|c| c.count_boxes()).sum::<usize>()
    }

    /// 布局盒子树常驻字节估算（T79 账外域仪拍：env 门测量读数，非行为路径）。
    ///
    /// 口径：每盒 inline 面（`size_of::<LayoutBox>()`）+ children 向量容量 +
    /// 堆侧化字段槽位（spanner 列表、`inline_layout` 行/片段槽位与片段文本串、
    /// `text_node_font_families` 串面、Box 侧化集合表槽位）+ O(boxes) 递归。
    /// 片段 `TextFragmentSource`/Bidi 内嵌 Vec 等二级堆面按槽位近似（不入深
    /// 走查）——估算服务域级归因（MB 量级排序），非 allocator 级精确核算。
    pub fn estimated_resident_bytes(&self) -> u64 {
        fn vec_cap<T>(v: &Vec<T>) -> u64 {
            (std::mem::size_of::<T>().saturating_mul(v.capacity())) as u64
        }
        let mut total: u64 = std::mem::size_of::<LayoutBox>() as u64;
        total = total.saturating_add(vec_cap(&self.children));
        total = total
            .saturating_add(vec_cap(&self.nested_spanner_col_bg))
            .saturating_add(vec_cap(&self.nested_spanner_box_segs))
            .saturating_add(vec_cap(&self.nested_spanner_child_frags))
            .saturating_add(vec_cap(&self.column_span_offsets));
        if self.collapsed_border_color_overrides.is_some() {
            total = total.saturating_add(std::mem::size_of::<[Option<u32>; 4]>() as u64);
        }
        if self.collapsed_border_outer_half.is_some() {
            total = total.saturating_add(std::mem::size_of::<[f32; 4]>() as u64);
        }
        if let Some(lines) = &self.inline_layout {
            total = total.saturating_add(vec_cap(lines));
            for line in lines {
                total = total.saturating_add(vec_cap(&line.fragments));
                for frag in &line.fragments {
                    total = total.saturating_add(frag.text.len() as u64).saturating_add(
                        frag.source
                            .as_ref()
                            .map_or(0, |_| std::mem::size_of::<crate::inline::TextFragmentSource>() as u64),
                    );
                }
            }
        }
        if let Some(b) = &self.inline_relpos_shifts {
            total = total.saturating_add(
                (std::mem::size_of::<NodeId>() + std::mem::size_of::<(f32, f32)>()).saturating_mul(b.capacity()) as u64,
            );
        }
        total = total.saturating_add(
            (std::mem::size_of::<NodeId>() + std::mem::size_of::<f32>())
                .saturating_mul(self.text_node_ascent_ratios.capacity()) as u64,
        );
        if let Some(b) = &self.path_bidi_nodes {
            let set_slots = std::mem::size_of::<NodeId>()
                .saturating_mul(b.plaintext.capacity().saturating_add(b.isolated.capacity()))
                as u64;
            total = total
                .saturating_add(std::mem::size_of::<PathBidiNodes>() as u64)
                .saturating_add(set_slots);
        }
        if let Some(b) = &self.inline_flow_block_child_nodes {
            total = total.saturating_add(std::mem::size_of::<NodeId>().saturating_mul(b.capacity()) as u64);
        }
        {
            let slots = (std::mem::size_of::<NodeId>() + std::mem::size_of::<Vec<String>>())
                .saturating_mul(self.text_node_font_families.capacity()) as u64;
            let strings: u64 = self
                .text_node_font_families
                .values()
                .map(|v| {
                    (std::mem::size_of::<String>().saturating_mul(v.capacity()) as u64)
                        .saturating_add(v.iter().map(|s| s.len() as u64).sum::<u64>())
                })
                .sum();
            total = total.saturating_add(slots).saturating_add(strings);
        }
        if let Some(b) = &self.inline_element_paddings {
            total = total.saturating_add(
                (std::mem::size_of::<NodeId>() + std::mem::size_of::<(f32, f32)>()).saturating_mul(b.capacity()) as u64,
            );
        }
        if let Some(v) = &self.fragment_node_ids {
            total = total.saturating_add(vec_cap(v));
        }
        for child in &self.children {
            total = total.saturating_add(child.estimated_resident_bytes());
        }
        total
    }
}

/// T79 账外域仪拍：布局结果常驻字节估算（env 门测量读数，非行为路径）。
impl LayoutResult {
    /// 布局树常驻字节估算：`Arc` 根树走查（[`LayoutBox::estimated_resident_bytes`]）
    /// 与 paint skip 集合槽位之和。调用方对同一 `Arc` 树多份持有（cached_layout/
    /// 指纹缓存/返回值共享）只读数一次（Arc 去重在聚合侧按指针处理）。
    pub fn estimated_resident_bytes(&self) -> u64 {
        let mut total = self.root.estimated_resident_bytes();
        total = total
            .saturating_add((std::mem::size_of::<NodeId>().saturating_mul(self.paint_skip_node_ids.capacity())) as u64);
        total
    }
}

#[cfg(test)]
mod tests;
