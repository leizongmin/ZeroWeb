//! 行内格式化上下文实现。
//!
//! 处理行内级内容的布局：文本节点、inline 元素、行换行。
//! Taffy 仅支持 Block/Flex/Grid，行内布局需要自行实现。
//! 支持文本对齐方式：left、center、right、justify。

// R342：文本度量与估计辅助抽出，glob 再导出保持 API。
mod text_metrics;
pub use text_metrics::*;

mod runtime_flags;

pub(crate) fn shaped_fallback_enabled() -> bool {
    runtime_flags::shaped_fallback()
}

pub(crate) fn content_visibility_enabled() -> bool {
    runtime_flags::content_visibility()
}

/// R5235：R1576 递归臂触发集信号（paint Path B 空 styles 镜像分叉）——转发
/// runtime_flags 供 inline 模块外（inline_metric_storage 落盒点）消费。
pub(crate) fn nested_atomic_signal_enabled() -> bool {
    runtime_flags::nested_atomic_signal()
}

/// R5475：单行 float 容器自身行盒落盘放行（行盒归属主案）——转发 runtime_flags
/// 供 inline 模块外（inline_finalization store 门）消费。
pub(crate) fn float_own_line_store_enabled() -> bool {
    runtime_flags::float_own_line_store()
}

/// R5483：多行 float 容器行盒落盘放行（R5475 行数推广）——转发 runtime_flags
/// 供 inline_finalization store 门消费。
pub(crate) fn float_multiline_store_enabled() -> bool {
    runtime_flags::float_multiline_store()
}

/// R5492：零行盒 strut/0 二分开关——转发 runtime_flags 供 inline 模块外
///（inline_finalization auto 高度臂）消费。
pub(crate) fn inline_zerobox_strut_enabled() -> bool {
    runtime_flags::inline_zerobox_strut()
}

/// s426：声明 inline display 的 abspos 块化后补发 OOF 静态位锚（ZW_OOF_ANCHOR_DECLARED_INLINE）——
/// 转发 runtime_flags 供 inline 模块外（engine/abspos R5227 排除臂同步门）消费。
pub(crate) fn oof_anchor_declared_inline_enabled() -> bool {
    runtime_flags::oof_anchor_declared_inline()
}

// R830：行内布局核心数据类型抽出，glob 再导出保持公开路径。
mod inline_types;
pub use inline_types::*;

// R5121（css-writing-modes-3 §2.4 bidi box model slice·phase 1）：段落级 UBA
// 裂解 + 行级 L2 组序重排。R5337 起默认开（`ZW_PARA_BIDI=0` 回退）——见模块头。
mod para_bidi;

// Phase A §12.6 step-1：font-metric 桥接，默认 dormant。
mod font_metrics;
pub use font_metrics::*;

// Phase 2a step-1：multicol 列碎片化上下文，默认 dormant。
mod column_fragmentation;
pub use column_fragmentation::*;

// Phase 2a step-2：multicol 列碎片化算法，layout 接线后才有生产调用方。
mod column_fragmentation_flow;
pub use column_fragmentation_flow::*;

// R5446：嵌套 inline float 收集器（R5448 自 inline_finalization.rs 抽出，2000 行规则）。
pub(crate) mod nested_float;

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;

use zero_css_parser::values::{DisplayValue, LengthValue, OverflowValue, PositionValue, VerticalAlignValue};

use zero_dom::{Document, NodeId, NodeKind};
use zero_style_system::{ComputedStyle, TextAutospaceValue, TextTransformValue};

use crate::{NodeIdMap, NodeIdSet};

/// 行内格式化上下文 — 负责将行内内容排列成行盒。
#[derive(Debug, Clone)]
pub struct InlineFormattingContext {
    /// 包含块的可用宽度。
    pub container_width: f32,
    /// R5166：容器节点 id——`layout()` 写入，OOF 行内静态位记录时随锚存容器 id，
    /// 消费侧核对盒树父 == 记录容器（不符回退 taffy 静态位，防错坐标系）。
    pub container_node_id: Option<zero_dom::NodeId>,
    /// 文本对齐方式。
    pub text_align: TextAlign,
    /// R4213（CSS Text 4 #text-group-align-property）：行组对齐——将块内行盒整体
    /// （组宽 = 行组 min-content 宽 ≈ 最宽行）作为单元在容器行内轴对齐。
    pub text_group_align: TextGroupAlign,
    /// `unicode-bidi: plaintext` + `text-align:start` 时按段落基方向解析 start 边。
    pub plaintext_auto_align: bool,
    /// 容器级 `unicode-bidi: bidi-override` 的指定方向。
    pub bidi_override_direction: Option<bool>,
    /// paint IFC 无 style map 时使用的容器级 `unicode-bidi: plaintext` 覆盖。
    pub plaintext_bidi_override: bool,
    /// paint IFC 无 style map 时按 inline owner 恢复 plaintext。
    pub plaintext_bidi_overrides: NodeIdSet,
    /// paint IFC 无 style map 时按 inline owner 恢复 `is_isolated_bidi`（R5337，
    /// `<bdi>`/isolate——段落级 UBA 回退门信号）。见 `LayoutBox.isolated_bidi_nodes`。
    pub isolated_bidi_overrides: NodeIdSet,
    /// R4310：竖排 writing-mode inline 元素集合——FLAT_CHILD_WALK 竖排子门在
    /// paint Path B（空 styles）下的判定信号。layout IFC 有 styles 直判不消费。
    /// 见 `LayoutBox.inline_vertical_nodes`。
    pub vertical_walk_nodes: NodeIdSet,
    /// R4312：含块级元素子的 inline 元素集合——FLAT_CHILD_WALK 块子门在 paint
    /// Path B（空 styles）下的判定信号。见 `LayoutBox.inline_block_child_nodes`。
    pub block_child_walk_nodes: NodeIdSet,
    /// t-trending：含在流块级元素子（display 非 inline 级且 position 非 absolute/
    /// fixed）的 inline 元素集合——flatten 泄漏门（§9.2.1.1 块子文本不扁平进宿主
    /// IFC）在 paint Path B（空 styles）下的判定信号。见
    /// `LayoutBox.inline_flow_block_child_nodes`。
    pub flow_block_child_walk_nodes: NodeIdSet,
    /// display:none 元素集合——FLAT_CHILD_WALK 隐藏子门在 paint Path B（空 styles）
    /// 下的判定信号（layout IFC 有 styles 直判不消费）。CSS2 §9.3 / CSS Display 3
    /// §2.1：display:none 子树不生成任何盒，其文本不得泄入父 IFC。
    pub display_none_walk_nodes: NodeIdSet,
    /// CSS2 §9.7：布局期分类的 out-of-flow（position:absolute/fixed）**后代** dom id 集
    ///（painter 从真实 computed styles 注入，容器子树 ∪ run-in 元素子树）——扁平化
    /// walk / text 收集在空 styles（paint Path B）下无法识别 OOF 后代，其文本被吸收
    /// 进 run 推进行宽（run-in-contains-inline-006：孙代 abspos 的 "header" 幽灵推进
    /// 47px）。判定双通道同 display_none_walk_nodes：layout 趟 styles 直判；Path B 由
    /// 本集判定。
    pub oof_walk_nodes: NodeIdSet,
    /// R5177（CSS 2.1 §16.1）：computed color 与父元素不同的元素集合——FLAT_CHILD_WALK
    /// 折回门的 paint Path B（空 styles）判定信号（layout IFC 有 styles 直判不消费）。
    /// color 不一致的纯文本 inline 子折回外层会把子树文本归因外层，paint 侧 R358
    /// per-fragment color 按外层色渲染（outline-027：span>div{display:inline;
    /// color:lime} 的 XX 折回 span 画成容器黑）。painter 从真实 computed styles
    /// 扫描注入，两臂同语义同值。
    pub color_divergent_walk_nodes: NodeIdSet,
    /// R5250（CSS2 §9.3.2）：relative inset 视觉位移非零的归因节点 → `(dx, dy)`——
    /// FLAT_CHILD_WALK 折回门分裂信号 + fragment 位移消费表。同样式 relative inline
    /// 子折回外层会把其文本并入外层合并 run（归因外层），inset 位移无法按节点施加
    ///（position-relative-032 案形）——命中即子自身构造独立 run（归因子自身，R5177
    /// 同形状），fragment 查表平移。layout IFC 与 paint Path B（空 styles）注入
    /// 同一张表（compute_final 以真实 styles 构建、存 `LayoutBox.inline_relpos_shifts`），
    /// 两臂分段恒等。
    pub relpos_shifts: NodeIdMap<(f32, f32)>,
    /// R5235：R1576 递归臂触发元素集——`collect_inline_items` 的
    /// `inline_elem_has_nested_inline_block` 分叉在 paint Path B（空 styles）下 BFS
    /// 逐节点 `styles.get` 失败即 continue、恒 false，inline 元素含原子后代时落
    /// FLAT_CHILD_WALK，原子后代（img）在 walk leaf 分支被丢弃 → items 无
    /// InlineBlock 项 → img 后文本少推进一个原子宽。layout IFC 触发即记录（含嵌套
    /// 递归层），经 `LayoutBox.inline_nested_atomic_nodes` 存储；paint Path B 注入
    /// 后逐位镜像同一分叉。layout IFC 有 styles 直判不消费本集。RefCell：记录点在
    /// `collect_inline_items(&self)` 内，注入（builder）/记录（触发点）/合并（嵌套
    /// 回传）共享同一集合。
    pub nested_atomic_walk_nodes: std::cell::RefCell<NodeIdSet>,
    /// R3840：paint Path B 恢复元素级 `unicode-bidi: bidi-override`（key = inline
    /// owner 元素 NodeId，value = 方向 rtl?）。layout 期经
    /// `LayoutBox.text_node_bidi_overrides` 存储。
    pub text_node_bidi_overrides: NodeIdMap<bool>,
    /// 末行对齐方式（CSS text-align-last）。None 表示跟随 text-align。
    pub text_align_last: Option<TextAlign>,
    /// 是否允许在单词内断行（overflow-wrap: break-word / anywhere）。
    pub break_word: bool,
    /// 是否禁止换行（white-space: nowrap / pre 时为 true）。
    pub no_wrap: bool,
    /// 是否保留空白字符序列（white-space: pre / pre-wrap 时为 true）。
    pub preserve_whitespace: bool,
    /// 是否在换行符 `\n` 处强制断行（white-space: pre-line；CSS Text 3 §4.2）。
    pub break_at_newline: bool,
    /// R5325：`text-wrap: balance`（css-text-4 §text-wrap-balance）——断行前按
    /// 「贪心行数 + 最小行宽参差」重排软换行点（balance_breaks 规划器消费）。
    /// 规划仅作用于 scope 门内的纯文本段，其余维持贪心。
    pub balance: bool,
    /// CSS word-break 行为。
    pub word_break: WordBreakMode,
    /// k38363：容器级 line-break 档位（css-text-3 §5.3）——styles 填值块注入，
    /// CJK 子分词臂消费做行首禁断粘合（strict 档小假名起始符/破折号系、
    /// normal 档 IN/iteration 系）。Auto/loose＝无禁断（旧行为）。
    /// FIXME(k38363-B)：run 级 line-break（inline 元素自带档位）另刀。
    pub line_break: zero_style_system::property::types::LineBreakValue,
    /// k38363-B：容器内容语言是否 CJ（ja/zh 主子标签，HTML lang 继承链解析）——
    /// line-break PO/CPM/PR/破折号禁断的语言门（css-text-3 §5.3：PO/CPM 非 loose
    /// 或非 CJ 禁、PR 仅 CJ 非 loose 禁、破折号非 CJ 任意档禁；lang 空串＝未知
    /// 语言＝非 CJ）。Path B 空 styles 回落 false；禁断总门在 line_break 档位
    ///（Auto/anywhere 全放＝Path B 旧行为零扰动）。
    pub lang_cj: bool,
    /// CSS text-autospace 行为（CSS Text 4 §8，表意文字与字母/数字间 0.125em 间距）。
    /// IFC 级（容器样式），默认 `NoAutospace`（零回归）。
    pub text_autospace: TextAutospaceValue,
    /// 首行文本缩进（CSS text-indent，px）。仅影响第一行的起始 x 坐标。
    pub text_indent: f32,
    /// CSS tab-size 数值。
    ///
    /// 默认表示空格倍数（`tab-size:<number>`）；当 `tab_size_is_length` 为 true 时
    /// 表示已解析的 px 长度（`tab-size:<length>`）。
    pub tab_size: f32,
    /// `tab_size` 是否为已解析 px 长度。
    pub tab_size_is_length: bool,
    /// 浮动排除区域 — 浮动元素占据的空间，文本需环绕排列。
    pub float_exclusions: Vec<FloatExclusion>,
    /// 生成的行盒列表。
    pub lines: Vec<LineBox>,
    /// R2431 line-clamp（CSS Overflow 4）：夹到 N 行（容器 `line-clamp: Count(n)` → `Some(n)`）。
    /// `layout()` 读容器样式设此字段，`break_items_into_lines` 后 truncate `self.lines` 到 N
    /// 并置 `clamped`。box 高度由下游从 lines 推 → 自然 = N 行。kill-switch `ZW_LINE_CLAMP=0`。
    pub line_clamp: Option<usize>,
    /// line-clamp 是否截断了行（第 N 行后有更多内容 → 第 N 行末须渲 ellipsis，slice 2 消费）。
    pub clamped: bool,
    /// R5432（css-overflow-4 §block-ellipsis）：末保留行内容被 ellipsis **整行置换**
    /// （R5342 strut 改写臂命中）。paint stored 路径据此清零该行全部被置换 glyph 并把
    /// ellipsis 落行首（block-ellipsis-016 ref：置换行只有 `…` 独占行首；018 判例：
    /// 被置换 span.red 大字照绘 = 红泄漏主体）。随 `clamped` 同站点镜像到 LayoutBox。
    pub clamp_strut_applied: bool,
    /// R5454（css-overflow-4 §block-ellipsis）：justify 容器 clamp 末保留行再对齐把
    /// ellipsis 计入 justify 分配项（gap_count = kept_count，末 gap 落 ellipsis 槽位
    /// 前）。paint ellipsis 定位须同步落线尾 `[line_limit − ell, line_limit)`，而非
    /// 默认的紧贴末 glyph（032 box3：ref `text-align-last:justify` 行 '…' 为独立
    /// 分配项，紧贴落位与 ref 差 1 个 gap）。随 `clamp_strut_applied` 同站点镜像到
    /// LayoutBox（stored 路径行快照无 IFC 字段，盒旗标为 stored/Path B 共用信号）。
    pub clamp_ellipsis_justify_flush: bool,
    /// 垂直书写模式（vertical-rl 或 vertical-lr）。
    ///
    /// 当为 true 时，字符沿 y 轴向下推进，"行"变为垂直列，
    /// 列沿 x 轴排列。fragment 的坐标系统不变（x=水平，y=垂直），
    /// 但"换行"的触发条件和推进方向交换。
    pub vertical: bool,
    /// 垂直模式下列排列方向：vertical-rl 时列从右到左排列。
    ///
    /// 仅当 vertical=true 时有效。当为 true 时，第一列在右侧，
    /// 后续列向左推进。fragment 的 x 坐标会相应镜像。
    pub vertical_rtl: bool,
    /// 垂直模式下容器的 **block 轴 extent**（= content_width，x 方向跨度）。
    ///
    /// R1122：`break_items_into_columns` 的 vrl 列 x 定位须用 block 轴 extent（列沿 x 排列
    /// 的可用宽度），**非 `container_width`**（vertical 下 = content_height，是 inline 深度/y 轴，
    /// 量纲错）。旧实现误用 container_width 致单列 caption col.y=784-50=734 → paint off-screen
    /// → caption-side-vrl 文本完全不绘制（R1120）。本字段由 compute_final/paint 在 vertical 时
    /// 设为 content_width；默认 = container_width（horizontal / 未设 caller 零回归）。
    pub block_extent: f32,
    /// inline-block 元素的预计算尺寸（来自 LayoutBox / taffy 布局结果）。
    ///
    /// 当 CSS 属性 width/height 为 Auto 时，inline-block 的尺寸由其内容决定，
    /// IFC 无法自行测量，需要外部布局结果提供。
    pub inline_block_sizes: HashMap<NodeId, (f32, f32)>,
    /// R4469：vertical 原子 inline-level 子的 central baseline 偏移表（key = 子 NodeId，
    /// value = 自子盒 **block-start border 边**沿块轴到其中央基线的距离）。
    ///
    /// css-writing-modes-3 §4.2/§4.3：vertical-mixed 以 central baseline 为行内主导基线，
    /// 行盒块轴装配 = 水平行盒基线装配的轴转置（行 ascent = max(子 ascent)，各子块轴位
    /// = 行基线 ± 自身 ascent）。原子子的 central baseline 规则：inline-table = 首行
    /// （CSS2 §17.5.2.2 表基线取首行）、inline-block = 末行盒（CSS2 §10.8.1）、其余
    /// （replaced/flex/grid）= 盒中心。由 caller 从 LayoutBox 子树几何预算（IFC 内无子
    /// 树信息），仅 vertical 路径注入；默认空 map = 全部按盒中心（旧行为 = 全员贴列起，
    /// R4468 残差主源）。
    pub vertical_central_baselines: HashMap<NodeId, f32>,
    /// `<img>` 替换元素的解码固有尺寸（intrinsic w/h，px），按 img NodeId 索引。
    ///
    /// **R1578 inline>inline-IMG 固有尺寸打通**：`collect_inline_items` img 分支在
    /// HTML attr / CSS computed / 百分比 / `inline_block_sizes` 全部无法给出两侧
    /// 维度时，若 img 恰有一侧已知（显式 width 或 height），用本 map 的固有宽高比
    /// 推导缺失侧（解「inline 元素包裹 auto-width img 致父容器塌缩 h=0」，如
    /// wintertc footer `<p><a><img class="h-6 inline-block"></a></p>`）。
    /// 默认空 map = 不推导（零回归）；由 measure path `measure_text_content` 经
    /// `with_img_intrinsic_sizes` 注入（`img_intrinsic_sizes` 来自 engine 输入）。
    /// env-gated `ZW_IFC_IMG_INTRINSIC=0` 关闭（default-on R1578 slice 2）。
    pub img_intrinsic_sizes: HashMap<NodeId, (f32, f32)>,
    /// R3778：逐文本节点的有效 white-space 覆盖（paint Path B 空 styles 重跑 IFC 时，
    /// 从 LayoutBox.text_node_ws_overrides 注入；layout IFC 有真实 styles 不消费）。
    /// 缺省空 map = 沿用容器级标志（旧行为）。
    pub ws_overrides: NodeIdMap<RunWhiteSpace>,
    /// R4374：逐文本节点的回退链垂直度量覆盖 `(glyph_ascent, glyph_descent)`
    /// （paint Path B 空 styles 重跑 IFC 时，从 LayoutBox.text_node_glyph_verticals
    /// 注入——layout 趟已按 line-height normal/explicit 归一为最终行盒贡献，Path B
    /// 直接复用，无需再判 normal 语义）。缺省空 map = 回退即时计算（gate 关恒 0）。
    pub glyph_verticals_overrides: NodeIdMap<(f32, f32)>,
    /// R3784：float 子的行内流锚 y（key = float 元素 NodeId，value = 该 float 在源序中
    /// 出现处的行盒累计 y）。`break_items_into_lines` 消费 `FloatAnchor` 条目时写入。
    /// remeasure 用它把 float 子从 taffy block 堆叠位搬到行内流锚位（CSS §9.5.1：
    /// float outer top 不得高于源序前文的行盒顶）。
    pub float_anchor_ys: NodeIdMap<f32>,
    /// R3784：float 子的锚行号（float 源序出现处将落入的行盒 0-based index）。clamp 点
    /// 后的 float 隐藏判据用（css-overflow-4 with-floats-003：clamp 点后的 float 恒隐藏）。
    pub float_anchor_line_idxs: NodeIdMap<usize>,
    /// R5166：行内流 OOF 元素的静态位（css-position-3 §static-position；key = 元素
    /// NodeId，value = (记录容器 NodeId, 消费点行内光标 x, 当前行盒顶 y)，容器内容盒
    /// 坐标系）。`break_items_into_lines` 消费 `OofAnchor` 条目时写入；abspos 后处理
    /// （`fix_abspos_inline_static_position`）消费，覆盖 taffy 的 block-flow cursor
    /// 静态位（line-breaking-019：锚在错误行/行首）。容器 id 供消费侧核对盒树父
    /// == 记录容器（不符回退 taffy 静态位，防错坐标系）。
    pub oof_static_positions: NodeIdMap<(zero_dom::NodeId, f32, f32)>,
    /// 默认字体度量 — 当 styles HashMap 中找不到元素样式时使用。
    ///
    /// 这主要用于 paint 系统的 IFC，因为 paint 系统传入空的 styles HashMap。
    /// 设置此值后，文本节点在找不到父元素样式时会使用此默认值
    /// 而非硬编码的 16px/19.2px。
    pub default_font_metrics: Option<(f32, f32)>,
    /// 包含块（行内格式化上下文的宿主块容器）自身的 font-size（px）。
    ///
    /// CSS 2.1 §10.8.1：行盒的 strut（隐式行内盒）由块容器自身的
    /// font-size/line-height 决定，与行内内容无关。strut 的 ascent 用于
    /// 行盒基线计算的下限。`apply_vertical_alignment` 用此值推导 strut ascent，
    /// 而非用行盒实测高度（行盒高度会被高大的原子行内盒撑高，导致 strut
    /// 被错误放大，进而把基线偏低的原子盒压到行盒下方）。
    /// 默认 16px；`layout()` 从容器样式中读取真实值。
    pub container_font_size: f32,
    /// R5298（CSS2 §10.8.1 strut）：容器自身 used line-height（px）。
    ///
    /// strut 是块容器字体的假想零宽盒、**参与每一行盒**——ascent/descent 由容器
    /// 自身 font/line-height 决定，与本行行内 run 无关。旧实现以「行内 run 的
    /// line-height max」近似 strut，纯小行高 run 行（c42-ibx-ht-000 的 em-only 行，
    /// run lh 10 < 容器 12）strut 蒸发：行盒缩至 run 行高、基线随之下移。
    /// `layout()` 有容器 styles 时捕获；paint Path B（空 styles）与旧调用保持
    /// 0 = 旧行为（run 侧近似）。
    pub container_strut_line_height: f32,
    /// R5298：容器字体 is_ahem 判定（strut ascent ratio 查询用，与
    /// `container_strut_line_height` 同点捕获）。
    pub container_strut_is_ahem: bool,
    /// R5453（css-overflow-4 §block-ellipsis）：容器 font-family 解析出的 face id
    ///（`font_id_for_style`，weight-aware，与 paint `resolve_style_font_id` 同语义）。
    ///
    /// clamp 末保留行再对齐的 ellipsis advance 度量源（`apply_line_clamp_cap`
    /// 无 style 参数，capture 于 `layout()` 容器 styles 在手处）。paint 侧 ellipsis
    /// 定位/截断门按容器 face 真面 advance 测宽（text.rs `measure_char_cached(
    /// default_font_id, '…')`）——layout 预留同源真面度量，否则 estimate 与真面
    /// 的 advance 差把末保留字符挤进 paint cut-back 臂被清零（block-ellipsis-032
    /// box1/2：estimate '…' 半宽 8px vs mono 真面全角 16px，'d' 被截实证）。
    /// `None` = Path B 空 styles / 无法解析（回退 estimate，旧语义）。
    pub container_font_id: Option<u32>,
    /// R5453②（css-overflow-4 §block-ellipsis）：clamp 末保留行再对齐的 ellipsis
    /// advance 直注入值（paint Path B 专供）。
    ///
    /// Path B 空 styles 下 `layout()` 捕获臂空转（`container_font_id` 恒 None），
    /// realign 预留回 estimate 半宽——paint ellipsis 截断门按容器 face 真面测宽
    ///（text.rs ellipsis 臂），预留差把末保留字符挤进 cut-back 臂被清零（032 探针
    /// 实证：layout 期预留 16 落 [8,216)，paint Path B 重跑预留 8 落 [16,224)，
    /// 'd' 落 cut_x 右侧照旧截失，像素零变化）。注入由 paint 侧在
    /// `apply_line_clamp_cap` 前完成（text.rs：`resolve_style_font_id` +
    /// `measure_char_cached` 与 ellipsis 臂**同表达式**，字号/Ahem 判定同源），
    /// `Some` 时 realign 直取。`None` = layout 期 IFC（走 `container_font_id`
    /// 捕获度量，R5453①）与既有调用（回退 estimate 旧语义）。独立字段而非复用
    /// `container_font_size`/`container_strut_is_ahem`：二者为 strut/vertical-align
    /// 基线路径共享输入，Path B 改写会扰动无关行定位。
    pub clamp_ellipsis_advance: Option<f32>,
    /// R5303（CSS2 §10.8.1 strut）：容器 line-height 显式为 0 的捕获标记。
    ///
    /// `container_strut_line_height == 0` 有两义——「未捕获」（paint Path B 空
    /// styles，须走 legacy）与「容器显式 line-height:0」（strut 盒 0 高悬于字体
    /// 中线、A = −fs/2 + 0.8fs = 0.3fs 仍围合行盒，line-height-127）。本标记仅在
    /// `layout()` 有容器 styles 且解析行高恰为 0 时置位，把两义分开：Path B 恒
    /// false = 旧行为，布局/绘制两侧口径一致。
    pub container_strut_lh_zero: bool,
    /// `layout()` 是否已用容器 styles 捕获 `container_font_size` /
    /// `container_strut_line_height` / `container_strut_is_ahem`。
    ///
    /// 直接调用 `collect_inline_items`（未走 `layout()` setup）时保持 false，
    /// 文本 run 不得复用默认/陈旧容器度量。
    pub container_metrics_captured: bool,
    /// R5492（CSS2 §9.4.2 零高行盒）：行内流「非零水平 mpb 行内部分」信号——普通块
    /// auto 高零行盒 strut/0 二分的判别载荷。§9.4.2：行盒含非零 mpb 行内部分则非
    /// 零高，容器 strut（§10.8.1，R5298 捕获）计入块高；全零 mpb 且无文本 ＝零高
    /// 行盒，块高记 0（float 不计，§10.6.3）。由 `collect_inline_items` 对流内
    /// inline 元素触发即记录（collect 期 styles 依赖判定）；paint Path B（空
    /// styles）恒 false = legacy。`Rc<Cell<bool>>` 使嵌套 inline 递归（R1576
    /// clone 臂）跨层共享同源行盒的置位——深层非零 mpb 部分与本层信号同行盒。
    pub has_nonzero_mpb_inline_part: std::rc::Rc<std::cell::Cell<bool>>,
    /// 逐文本节点的字体大小覆盖（key = 文本节点的父元素 NodeId）。
    ///
    /// paint IFC 传入空的 styles HashMap，导致所有文本使用 16px 默认字体度量，
    /// 行断计算与 layout IFC 不一致。此字段存储 layout IFC 为每个文本节点
    /// 计算的实际 font_size，以父元素 ID 为键（因为 collect_inline_items
    /// 查找的是文本节点的父元素样式）。
    /// 当 styles 中找不到父元素样式且此映射有对应条目时，使用映射中的
    /// font_size 而非 16px 默认值，使字符宽度计算更准确。
    pub font_size_overrides: NodeIdMap<f32>,
    /// paint IFC 的父元素/inline 元素到已解析字体 ID 映射。
    pub font_id_overrides: std::rc::Rc<HashMap<NodeId, u32>>,
    /// 文本/inline owner 到有序 CSS face ID 列表的映射。
    pub font_ids_overrides: std::rc::Rc<HashMap<NodeId, Vec<u32>>>,
    /// T2 丢字形修复（2026-10-13）：run 字体解析专用的有序 CSS face 列表——
    /// **不参与** `configure_paint_ifc_advance` 的 author-only generic 过滤。
    ///
    /// 背景：Path B（paint 重跑 IFC、styles 缺席）下 author-only 策略把 generic
    /// 字体条目从 `font_ids_overrides` 滤掉（"generic 走 estimate 路径"），而
    /// `shaping_font_id_for_style` 的兜底链在无覆盖时落 `initial_font_id()`
    /// （R4365 serif 优先）→ run 按 serif 度量、字形按真实 sans 发射，advance
    /// 差 ~8%，词间空格被墨宽吞掉（welcome tagline 实证）。本 map 携带
    /// paint 侧按盒/owner style 解析的字体（含 generic），仅供 run 字体解析
    /// 消费；shaping 链语义不变。
    pub run_font_id_overrides: std::rc::Rc<HashMap<NodeId, Vec<u32>>>,
    /// 文本/inline run 的 `font-size-adjust` 计算值。
    pub font_size_adjust_overrides: std::rc::Rc<HashMap<NodeId, zero_style_system::FontSizeAdjustValue>>,
    /// 文本/inline run 的 `font-variation-settings` 计算值。
    pub font_variation_overrides: std::rc::Rc<HashMap<NodeId, zero_style_system::FontVariationSettingsValue>>,
    /// 逐文本节点的 Ahem 字体标志覆盖（key = 文本节点的父元素 NodeId）。
    ///
    /// paint IFC 传入空的 styles HashMap，无法检测 Ahem 字体，
    /// 导致所有文本使用 0.55×font_size 的 ASCII 字符宽度估算。
    /// 当文本实际使用 Ahem 字体时，字符宽度应为 1.0×font_size，
    /// 此覆盖确保 paint IFC 使用正确的字符宽度。
    pub is_ahem_overrides: NodeIdMap<bool>,
    /// 逐文本节点的 letter-spacing 覆盖（key = 文本节点的父元素 NodeId）。
    ///
    /// paint IFC 传入空的 styles HashMap，无法获取 letter-spacing，
    /// 导致所有字符使用 0 的默认间距。此覆盖确保 paint IFC 使用正确的
    /// letter-spacing 值进行字符宽度和行断计算。
    pub letter_spacing_overrides: NodeIdMap<f32>,
    /// 逐文本节点的 word-spacing 覆盖（key = 文本节点的父元素 NodeId）。
    ///
    /// paint IFC 传入空的 styles HashMap，无法获取 word-spacing，
    /// 导致词间距回退为 0。此覆盖确保 paint IFC 使用正确的词间距。
    pub word_spacing_overrides: NodeIdMap<f32>,
    /// 逐文本节点的 line-height 覆盖（key = 文本节点的父元素 NodeId）。
    ///
    /// paint IFC 传入空的 styles HashMap，无法获取 line-height，
    /// 回退为 font_size * 1.2 近似值。对于使用自定义 line-height 的元素，
    /// 近似值导致行盒高度与 layout IFC 不一致，进而影响垂直定位。
    /// line-height 仅影响垂直定位（行盒高度），不影响行断（水平宽度），
    /// 因此传递此覆盖不会改变行断行为。
    pub line_height_overrides: NodeIdMap<f32>,
    /// R5404：逐**文本节点**的 line-height 覆盖（key = 文本节点自身 NodeId）。
    ///
    /// `line_height_overrides` 以文本节点的父元素为键（R2189 父键约定）——同父多文本
    /// 节点行高异值时 `build_text_parent_override_map` 后写覆盖塌缩（::first-line
    /// 首行域 run lh=0 + 次行 run lh=40 同父 div，003 案 paint Path B 以 40 渲染两行，
    /// 首行字形下坠 10px）。本映射从 `LayoutBox.text_node_line_heights` 原样（节点键）
    /// 注入，查询优先于父键通道；空表时逐字节回退既有父键行为（未注入路径零扰动）。
    /// 数据仍由 `frag.height → store_font_sizes_from_ifc` 既有链路产出（U1b 谱系）。
    pub text_node_line_height_overrides: NodeIdMap<f32>,
    /// 内联元素的 (font_size, line_height) 覆盖（key = 元素自身的 NodeId）。
    ///
    /// 与 font_size_overrides/line_height_overrides 不同（以文本节点的父元素为键），
    /// 此映射以内联元素自身的 NodeId 为键。供 collect_inline_items 中
    /// 处理内联元素（非文本节点）时使用。
    /// 这些属性仅影响垂直定位（行盒高度），不影响行断（水平宽度）。
    pub inline_element_metrics: NodeIdMap<(f32, f32)>,
    /// 行内级盒的基线覆盖（key = 元素 NodeId）。
    ///
    /// 用于 inline-flex/inline-grid 等元素，其基线应从第一个子元素的布局位置
    /// 合成，而非使用简单的 height/2 回退。由 adjust_inline_block_positions
    /// 从 LayoutBox 子元素位置计算后传入。
    pub baseline_overrides: HashMap<NodeId, f32>,
    /// 内联元素的 (margin_left, margin_right) 覆盖（key = 元素自身的 NodeId）。
    ///
    /// paint IFC 传入空的 styles HashMap，无法获取 inline 元素的水平 margin，
    /// 导致所有 margin 回退为 0。此覆盖确保 paint IFC 使用正确的 margin 值。
    /// margin 不影响行断（仅影响水平偏移），因此传递此覆盖不会改变行断行为。
    pub margin_overrides: NodeIdMap<(f32, f32)>,
    /// R3837：inline 元素的 (padding_left, padding_right) 覆盖（paint IFC 使用）。
    ///
    /// key 为文本节点/inline 元素 NodeId，value 为 (padding_left, padding_right)。
    /// 水平 padding 参与 inline 轴推进（CSS2.1 §8.4），须与 margin 同通道恢复。
    pub padding_overrides: NodeIdMap<(f32, f32)>,
    /// R109 §9.2.1.1 匿名块盒的片段文本节点覆盖。
    ///
    /// 当此 IFC 为匿名块盒（inline 元素被 block 子元素拆分后的一个片段）服务时，
    /// 设置此字段使 `collect_inline_items` 只收集这些节点（该片段的 inline 内容），
    /// 而非遍历 container 的全部 DOM 子节点。`None` = 正常遍历 container 子节点。
    /// 为 tree.rs 匿名块生成接线奠基（当前无调用方设值，默认 None 零回归）。
    pub fragment_node_ids: Option<Vec<NodeId>>,
    /// R3991（CSS Display 3 §2.3）：run-in 元素并入本容器首行——收集时把该元素的
    /// **inline 子内容**前置到条目序列开头（run-in 自身 inline 语义透传：文本/子
    /// inline 均按其自身样式渲染）。None = 无 run-in 并入。
    pub run_in_prepended: Option<NodeId>,
    /// R4339：run-in 前缀模式下布局期已分类的块级子 dom id 集（painter 从
    /// LayoutBox.children 的 is_block_level 子注入）——paint Path B 空 styles
    /// 无法重判块级性（页样式可把 div 转 inline），由布局侧供真值。
    pub block_child_nodes: Option<std::collections::HashSet<zero_dom::NodeId>>,
    /// slice10：布局期已分类的 float 子 dom id 集（painter 从真实 computed styles
    /// 注入——LayoutBox.float 会被 float/margin 后处理清零，样式才是权威源）——
    /// paint Path B 空 styles 无法识别 float 子（collect_inline_items 的 float 臂
    /// 需真实 styles），缺失时 float 子树 inline 内容被误吸收进容器 IFC
    ///（CSS2 §9.5 float 脱离常规流，其内容在 float 自身 BFC 内排版，不得参与
    /// 容器行内流）。注入集镜像 layout 期 OOF skip 臂前置条件排除 position
    /// abs/fixed 交集（§9.7 abs 时 float 计算为 none，归 abspos pass；vertical
    /// 例外同镜像）。注入后与 R3784 有 styles 臂同发 FloatAnchor。
    pub float_child_nodes: Option<std::collections::HashSet<zero_dom::NodeId>>,
    /// CSS2 §9.7：布局期已分类的 out-of-flow（position:absolute/fixed）直接子 dom id 集
    ///（painter 从真实 computed styles 注入）——paint Path B 空 styles 无法识别 OOF 子，
    /// collect_inline_items 的 OOF skip 臂（有 styles）不可达，abspos 子被当 inline
    /// 盒收入容器行内流推进行宽（run-in-contains-abspos-001：abspos header 推进 ~47px，
    /// 后继文本右移一行宽）。注入集与 float_child_nodes 同源消费（OOF 归 abspos pass）。
    pub oof_child_nodes: Option<std::collections::HashSet<zero_dom::NodeId>>,
    /// R4330：并入 run-in 的分裂边框载荷（collect 后处理折入前/末 run 水平 margin
    /// 完成推进 + paint 侧绘条几何）。
    pub run_in_border: Option<crate::types::RunInBorder>,
    /// Phase A font-metric 提供者（可选）。
    ///
    /// `None`（默认）= `apply_vertical_alignment` 回退 `0.8·fs` 启发式（当前行为，零回归）。
    /// `Some` = 注入 `FontLoader`-backed 真实度量，供 Phase A step-2 在 strut baseline /
    /// half-leading 计算中消费（替换 `0.8`）。step-1 仅持有该字段、不读取 → 行为不变。
    pub font_metric_provider: Option<FontMetricProviderHandle>,
    /// 字符 advance 宽度源（C3 advance plumbing，R2 dormant）。
    ///
    /// `None`（默认）= 4 个 in-IFC 度量点回退 `EstimateAdvance`（= `estimate_char_width`
    /// 启发式，字节等价，零回归）。`Some` = 注入 `FontLoader`-backed 真实 advance（R3），
    /// 度量点改读 hmtx 真实 advance，与 paint 同源（解 advance-wall / R1264 layout 残余）。
    pub advance_source: Option<AdvanceSourceHandle>,
    /// CSS font-family 到字体 ID 的独立解析表。
    ///
    /// 与 `font_metric_provider` 分离，使 shaped-text 可在不启用 per-font line-height
    /// 的情况下填充 `TextRun.font_id`。
    pub font_resolver: Option<Rc<HashMap<String, u32>>>,
    /// 逐文本节点的真实 ascent ratio 覆盖（key = 文本片段 NodeId）。
    ///
    /// **Phase A §12.6 step-2 bypass 基础设施（dormant，零回归）**：R890 实证
    /// `apply_vertical_alignment` 在 paint Path B 被空 styles 重跑，provider 无法
    /// 解析 family → 单点 wiring no-op。bypass = 在 layout IFC（有 styles + provider）
    /// 算出每文本节点真实 ascent ratio（ascent / font_size），经
    /// `store_font_sizes_from_ifc` 存入 LayoutBox，paint Path B 经此 map 读取，
    /// 绕过空 styles。R990 已落地 is_ahem-gated 常数（Ahem 0.8 / 非-Ahem 0.928），
    /// 本字段是 per-font 真实值的承载——空 map（默认）回退 R990 常数（零回归），
    /// 由 `ascent_ratio_for` 消费。
    pub ascent_ratio_overrides: HashMap<NodeId, f32>,
    /// 逐父元素的 text-transform 覆盖（key = 文本节点的父元素 NodeId）。
    ///
    /// **R1012 Phase A IFC 统一首切**：text-transform 须在行断前应用（layout 用
    /// 转换后文本宽度行断），但 paint Path B 重跑 IFC 时 styles 为空 →
    /// `collect_inline_items` 读不到父元素 text-transform。paint 从
    /// `LayoutBox.text_node_text_transform`（key = 文本节点）re-key 到父元素后
    /// 填充本 map，`collect_inline_items` 据此在空 styles 下应用 transform。
    /// 空 map（默认）= None = 原文，零回归。
    pub text_transform_overrides: NodeIdMap<TextTransformValue>,
    ///
    /// `None`（默认）= IFC 行盒不碎片化（当前行为，零回归）。
    /// `Some` = step-2 在 `break_items_into_lines` 后按本上下文把行盒分配到列
    /// （respected 列高 budget，整行不裁断）。step-1 仅持有字段、不读取 → 行为不变。
    pub column_fragmentation: Option<ColumnFragmentationContext>,
    /// R5121：段落级 UBA 计划（R5337 起默认启用；`ZW_PARA_BIDI=0` 时 `None` =
    /// 既有 per-run bidi 路径）。`layout()` 期 `para_bidi::resolve` 产物（与 items 逐位平行的
    /// 逐字符 level）；`break_items_into_lines` 开头 `take()` 消费（Text run 改走
    /// `BidiFragmentCursor::with_levels`），`has_rtl` 供行级 L2 组序重排门。
    pub(crate) para_bidi_plan: Option<para_bidi::ParaBidiPlan>,
    /// R5501（CSS2 §9.4.2 RTL 行内盒序）：段落基方向 RTL 且 `ZW_PARA_BIDI_BOX_LEVEL`
    /// 门开（仅水平 IFC——竖排行装配另臂）时置位；行级 L2 序列重排据此把无 level
    /// 数据片段（原子 inline 盒）按基 level（=1）参与序列。计划在
    /// `break_items_into_lines` 开头被 `take()`，故在消费前快照于此。
    pub(crate) para_base_rtl: bool,
}

/// 默认 tab-size 值（8 个空格宽度，对应浏览器默认值）。
const DEFAULT_TAB_SIZE: f32 = 8.0;

impl InlineFormattingContext {
    /// 创建新的行内格式化上下文。
    pub fn new(container_width: f32) -> Self {
        Self {
            container_width,
            text_align: TextAlign::default(),
            text_group_align: TextGroupAlign::None,
            plaintext_auto_align: false,
            bidi_override_direction: None,
            plaintext_bidi_override: false,
            plaintext_bidi_overrides: NodeIdSet::default(),
            isolated_bidi_overrides: NodeIdSet::default(),
            vertical_walk_nodes: NodeIdSet::default(),
            block_child_walk_nodes: NodeIdSet::default(),
            flow_block_child_walk_nodes: NodeIdSet::default(),
            display_none_walk_nodes: NodeIdSet::default(),
            oof_walk_nodes: NodeIdSet::default(),
            color_divergent_walk_nodes: NodeIdSet::default(),
            relpos_shifts: NodeIdMap::default(),
            nested_atomic_walk_nodes: std::cell::RefCell::new(NodeIdSet::default()),
            text_node_bidi_overrides: NodeIdMap::default(),
            text_align_last: None,
            break_word: false,
            no_wrap: false,
            preserve_whitespace: false,
            break_at_newline: false,
            balance: false,
            word_break: WordBreakMode::default(),
            line_break: zero_style_system::property::types::LineBreakValue::Auto,
            lang_cj: false,
            // IFC 内部保守缺省 no-autospace（生产链由 ComputedStyle 填充——
            // inline_finalization with_text_autospace；初值翻转 normal 在
            // default_impl/registry 单点，此处 Path B 空 styles 回落保持
            // 历史零间距行为）。
            text_autospace: TextAutospaceValue::no_autospace(),
            text_indent: 0.0,
            tab_size: DEFAULT_TAB_SIZE,
            tab_size_is_length: false,
            float_exclusions: Vec::new(),
            lines: Vec::new(),
            line_clamp: None,
            clamped: false,
            clamp_strut_applied: false,
            clamp_ellipsis_justify_flush: false,
            vertical: false,
            vertical_rtl: false,
            block_extent: container_width,
            inline_block_sizes: HashMap::new(),
            vertical_central_baselines: HashMap::new(),
            img_intrinsic_sizes: HashMap::new(),
            ws_overrides: NodeIdMap::default(),
            glyph_verticals_overrides: NodeIdMap::default(),
            float_anchor_ys: NodeIdMap::default(),
            float_anchor_line_idxs: NodeIdMap::default(),
            oof_static_positions: NodeIdMap::default(),
            container_node_id: None,
            default_font_metrics: None,
            container_font_size: DEFAULT_FONT_SIZE,
            container_strut_line_height: 0.0,
            container_strut_is_ahem: false,
            container_metrics_captured: false,
            container_font_id: None,
            clamp_ellipsis_advance: None,
            container_strut_lh_zero: false,
            has_nonzero_mpb_inline_part: std::rc::Rc::new(std::cell::Cell::new(false)),
            font_size_overrides: NodeIdMap::default(),
            font_id_overrides: std::rc::Rc::new(HashMap::new()),
            font_ids_overrides: std::rc::Rc::new(HashMap::new()),
            run_font_id_overrides: std::rc::Rc::new(HashMap::new()),
            font_size_adjust_overrides: std::rc::Rc::new(HashMap::new()),
            font_variation_overrides: std::rc::Rc::new(HashMap::new()),
            is_ahem_overrides: NodeIdMap::default(),
            letter_spacing_overrides: NodeIdMap::default(),
            word_spacing_overrides: NodeIdMap::default(),
            line_height_overrides: NodeIdMap::default(),
            text_node_line_height_overrides: NodeIdMap::default(),
            inline_element_metrics: NodeIdMap::default(),
            baseline_overrides: HashMap::new(),
            margin_overrides: NodeIdMap::default(),
            padding_overrides: NodeIdMap::default(),
            fragment_node_ids: None,
            run_in_prepended: None,
            block_child_nodes: None,
            float_child_nodes: None,
            oof_child_nodes: None,
            run_in_border: None,
            font_metric_provider: None,
            advance_source: None,
            font_resolver: None,
            ascent_ratio_overrides: HashMap::new(),
            text_transform_overrides: NodeIdMap::default(),
            column_fragmentation: None,
            para_bidi_plan: None,
            para_base_rtl: false,
        }
    }

    /// 设置匿名块盒片段的文本节点覆盖（R109 §9.2.1.1）。
    ///
    /// 使本 IFC 只收集 `node_ids`（拆分后某片段的 inline 内容），而非遍历 container
    /// 的全部 DOM 子节点。供匿名块盒（inline 被 block 子元素拆分）的 IFC 使用。
    pub fn set_fragment_node_ids(&mut self, node_ids: Vec<NodeId>) {
        self.fragment_node_ids = Some(node_ids);
    }

    /// R3991（CSS Display 3 §2.3）：设置并入本容器首行的 run-in 元素。
    ///
    /// collect 时把该 run-in 元素的 inline 子内容前置到条目序列开头（run-in 自身
    /// inline 语义透传：文本/子 inline 均按其自身样式渲染）。
    /// R4330：设置并入 run-in 的分裂边框载荷（Path B 自 LayoutBox.run_in_border）。
    pub fn set_run_in_border(&mut self, border: Option<crate::types::RunInBorder>) {
        self.run_in_border = border;
    }

    /// R3991：注册并入本容器首行的 run-in 元素（collect 前置收集其 inline 内容）。
    pub fn set_run_in_prepended(&mut self, run_in_id: NodeId) {
        self.run_in_prepended = Some(run_in_id);
    }

    /// R4339：注入布局期分类的块级子集（paint Path B 块级判定真值源）。
    pub fn set_block_child_nodes(&mut self, ids: std::collections::HashSet<zero_dom::NodeId>) {
        self.block_child_nodes = Some(ids);
    }

    /// slice10：注入布局期分类的 float 子集（paint Path B float 子判定真值源，
    /// CSS2 §9.5 out-of-flow；见 `float_child_nodes` 字段注释）。
    pub fn set_float_child_nodes(&mut self, ids: std::collections::HashSet<zero_dom::NodeId>) {
        self.float_child_nodes = Some(ids);
    }

    /// 注入布局期分类的 out-of-flow 子集（paint Path B OOF skip 真值源，
    /// CSS2 §9.7；见 `oof_child_nodes` 字段注释）。
    pub fn set_oof_child_nodes(&mut self, ids: std::collections::HashSet<zero_dom::NodeId>) {
        self.oof_child_nodes = Some(ids);
    }

    /// 设置文本对齐方式。
    pub fn with_text_align(mut self, align: TextAlign) -> Self {
        self.text_align = align;
        self
    }

    /// R4213：设置行组对齐（CSS Text 4）。
    pub fn with_text_group_align(mut self, align: TextGroupAlign) -> Self {
        self.text_group_align = align;
        self
    }

    /// 设置 paint IFC 的 plaintext 语义与默认 start 对齐。
    pub fn with_plaintext_bidi(mut self, enabled: bool, auto_align: bool) -> Self {
        self.plaintext_bidi_override = enabled;
        self.plaintext_auto_align = enabled && auto_align;
        self
    }

    /// 注入 paint Path B 的容器级 BiDi override 方向。
    pub fn with_bidi_override_direction(mut self, direction: Option<bool>) -> Self {
        self.bidi_override_direction = direction;
        self
    }

    /// 注入 paint Path B 的 per-inline plaintext owner。
    pub fn with_plaintext_bidi_overrides(mut self, overrides: NodeIdSet) -> Self {
        self.plaintext_bidi_overrides = overrides;
        self
    }

    /// 注入 paint Path B 的 per-inline isolate owner（R5337）。
    pub fn with_isolated_bidi_overrides(mut self, overrides: NodeIdSet) -> Self {
        self.isolated_bidi_overrides = overrides;
        self
    }

    /// R4310：注入 paint Path B 的竖排 writing-mode 元素集合（walk 竖排子门信号）。
    pub fn with_vertical_walk_nodes(mut self, nodes: NodeIdSet) -> Self {
        self.vertical_walk_nodes = nodes;
        self
    }

    /// R4312：注入 paint Path B 的块级元素子集合（walk 块子门信号）。
    pub fn with_block_child_walk_nodes(mut self, nodes: NodeIdSet) -> Self {
        self.block_child_walk_nodes = nodes;
        self
    }

    /// t-trending：注入 paint Path B 的在流块级元素子集合（flatten 泄漏门信号）。
    pub fn with_flow_block_child_walk_nodes(mut self, nodes: NodeIdSet) -> Self {
        self.flow_block_child_walk_nodes = nodes;
        self
    }

    /// 设置垂直书写模式。
    ///
    /// 启用后，字符沿 y 轴向下推进，"行"变为垂直列。
    pub fn with_vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    /// 设置垂直模式下列排列方向（vertical-rl 时列从右到左）。
    ///
    /// 仅当 vertical=true 时有效。
    pub fn with_vertical_rtl(mut self, rtl: bool) -> Self {
        self.vertical_rtl = rtl;
        self
    }

    /// 设置垂直模式容器的 block 轴 extent（content_width）。仅 vertical 时消费
    ///（break_items_into_columns vrl 列 x）。见 `block_extent` 字段文档（R1122）。
    pub fn with_block_extent(mut self, extent: f32) -> Self {
        self.block_extent = extent;
        self
    }

    /// 设置 inline-block 元素的预计算尺寸（来自 LayoutBox / taffy 布局结果）。
    pub fn with_inline_block_sizes(mut self, sizes: HashMap<NodeId, (f32, f32)>) -> Self {
        self.inline_block_sizes = sizes;
        self
    }

    /// 设置 display:none 元素集（见字段文档）。
    pub fn with_display_none_walk_nodes(mut self, nodes: NodeIdSet) -> Self {
        self.display_none_walk_nodes = nodes;
        self
    }

    /// 设置 out-of-flow 后代元素集（见 `oof_walk_nodes` 字段文档）。
    pub fn with_oof_walk_nodes(mut self, nodes: NodeIdSet) -> Self {
        self.oof_walk_nodes = nodes;
        self
    }

    /// R5177：设置 color 差异元素集（walk 折回门 paint Path B 信号，见字段文档）。
    pub fn with_color_divergent_walk_nodes(mut self, nodes: NodeIdSet) -> Self {
        self.color_divergent_walk_nodes = nodes;
        self
    }

    /// R5250：设置 relative inset 位移表（walk 折回门分裂信号 + fragment 平移消费表，
    /// 见字段文档）。
    pub fn with_relpos_shifts(mut self, shifts: NodeIdMap<(f32, f32)>) -> Self {
        self.relpos_shifts = shifts;
        self
    }

    /// R5235：设置 R1576 递归臂触发元素集（paint Path B 空 styles 镜像分叉信号，
    /// 见字段文档）。
    pub fn with_nested_atomic_walk_nodes(mut self, nodes: NodeIdSet) -> Self {
        self.nested_atomic_walk_nodes = std::cell::RefCell::new(nodes);
        self
    }

    /// R4469：设置 vertical 原子子 central baseline 偏移表（见字段文档）。
    pub fn with_vertical_central_baselines(mut self, baselines: HashMap<NodeId, f32>) -> Self {
        self.vertical_central_baselines = baselines;
        self
    }

    /// 设置 `<img>` 替换元素的解码固有尺寸（R1578，见 `img_intrinsic_sizes` 字段文档）。
    pub fn with_img_intrinsic_sizes(mut self, sizes: HashMap<NodeId, (f32, f32)>) -> Self {
        self.img_intrinsic_sizes = sizes;
        self
    }

    /// R3778：设置逐文本节点的有效 white-space 覆盖（paint Path B 恢复行断用）。
    pub fn with_ws_overrides(mut self, overrides: NodeIdMap<RunWhiteSpace>) -> Self {
        self.ws_overrides = overrides;
        self
    }

    /// R4374：设置逐文本节点的回退链垂直度量覆盖（paint Path B 恢复行盒基线用）。
    pub fn with_glyph_verticals_overrides(mut self, overrides: NodeIdMap<(f32, f32)>) -> Self {
        self.glyph_verticals_overrides = overrides;
        self
    }

    /// 设置默认字体度量（font_size, line_height）。
    ///
    /// 当 styles HashMap 中找不到元素样式时，使用此默认值替代
    /// 硬编码的 16px/19.2px。主要用于 paint 系统的 IFC。
    pub fn with_default_font_metrics(mut self, font_size: f32, line_height: f32) -> Self {
        self.default_font_metrics = Some((font_size, line_height));
        self
    }

    /// 注入 paint IFC 的逐元素字体 ID。
    pub fn with_font_id_overrides(mut self, overrides: std::rc::Rc<HashMap<NodeId, u32>>) -> Self {
        self.font_id_overrides = overrides;
        self
    }

    /// 注入逐元素有序 CSS face ID 列表。
    pub fn with_font_ids_overrides(mut self, overrides: std::rc::Rc<HashMap<NodeId, Vec<u32>>>) -> Self {
        self.font_ids_overrides = overrides;
        self
    }

    /// 注入 run 字体解析专用映射（不经 author-only generic 过滤；见字段文档）。
    pub fn with_run_font_id_overrides(mut self, overrides: std::rc::Rc<HashMap<NodeId, Vec<u32>>>) -> Self {
        self.run_font_id_overrides = overrides;
        self
    }

    /// 注入逐 run 的 `font-size-adjust` 计算值。
    pub fn with_font_size_adjust_overrides(
        mut self,
        overrides: std::rc::Rc<HashMap<NodeId, zero_style_system::FontSizeAdjustValue>>,
    ) -> Self {
        self.font_size_adjust_overrides = overrides;
        self
    }

    /// 注入逐 run 的 `font-variation-settings` 计算值。
    pub fn with_font_variation_overrides(
        mut self,
        overrides: std::rc::Rc<HashMap<NodeId, zero_style_system::FontVariationSettingsValue>>,
    ) -> Self {
        self.font_variation_overrides = overrides;
        self
    }

    /// 注入 Phase A font-metric 提供者（`FontLoader`-backed 真实行度量）。
    ///
    /// **Phase A §12.6 step-1（零回归）**：本方法仅设置字段，`apply_vertical_alignment`
    /// 尚未读取该字段（仍走 `0.8·fs` 启发式）。step-2（三方协调）才在此消费真实
    /// ascent/descent/line_gap。调用方（`zero-engine` 构造 IFC 时）传入
    /// `Rc::new(font_loader)` 共享同一 `FontLoader`。
    pub fn with_font_metric_provider(mut self, provider: Rc<dyn FontMetricProvider>) -> Self {
        self.font_metric_provider = Some(FontMetricProviderHandle(provider));
        self
    }

    /// 注入字符 advance 宽度源（`FontLoader`-backed 真实 hmtx advance）。
    ///
    /// **C3 advance plumbing（R2 dormant）**：本方法仅设置字段。默认（未调用）=
    /// `advance_source = None`，4 个 in-IFC 度量点（`inline/mod.rs` 空格/字符定位）
    /// 回退 `EstimateAdvance` = `estimate_char_width` 启发式，行为不变（零回归）。
    /// `zero-engine` 注入 `FontLoader`-backed 实现后，度量点经
    /// `AdvanceSourceHandle::measure` 读真实 advance。
    pub fn with_advance_source(mut self, source: Rc<dyn AdvanceSource>) -> Self {
        self.advance_source = Some(AdvanceSourceHandle(source));
        self
    }

    /// 注入 CSS font-family 到字体 ID 的解析表。
    pub fn with_font_resolver(mut self, resolver: Rc<HashMap<String, u32>>) -> Self {
        self.font_resolver = Some(resolver);
        self
    }

    /// 测量单字符 advance 宽度（C3 advance plumbing，R2 dormant）。
    ///
    /// 注入源时经 `AdvanceSourceHandle`（真实 hmtx），否则回退 `estimate_char_width`
    /// 启发式（字节等价，零回归）。in-IFC 度量点（`break_items_into_lines` /
    /// `break_items_into_columns` 的空格与字符定位）统一经本方法，使 advance 源
    /// 可在不改度量点的前提下切换。
    fn advance_of(&self, ch: char, font_id: Option<u32>, font_size: f32, is_ahem: bool) -> f32 {
        match &self.advance_source {
            Some(src) => src.measure(ch, font_id, font_size, is_ahem),
            None => estimate_char_width(ch, font_size, is_ahem),
        }
    }

    /// C3 advance（R223 font_id gap）：解析 ComputedStyle 的 font-family → font_id。
    ///
    /// TextRun 构造处调用以 populate `run.font_id`。**R4368：weight-aware**——旧实现
    /// 忽略 font-weight（`<strong>` run 恒解析 regular face），致
    /// `advance_run_width` 的 `font_ids_overrides.first() == run.font_id` 守卫失配
    ///（overrides 侧 weight-aware=bold，font_id 侧=regular）→ 粗体文本按 regular
    /// 度量排版而 paint 绘 bold 字形（词位逐词漂移 + 词间空格被 bold 墨宽吞掉）。
    /// 改经 `resolve_font_face` 携 want_bold/want_italic（与 font_resolution /
    /// paint text_shaping 同语义）；@font-face 自定义族仍走 provider 兜底。
    fn font_id_for_style(&self, style: Option<&zero_style_system::ComputedStyle>) -> Option<u32> {
        use zero_css_parser::values::FontWeightValue;
        let s = style?;
        let want_bold = matches!(s.font_weight, FontWeightValue::Bold | FontWeightValue::Bolder)
            || matches!(s.font_weight, FontWeightValue::Absolute(weight) if weight >= 600);
        let want_italic = matches!(
            s.font_style,
            zero_css_parser::values::types::FontStyleValue::Italic
                | zero_css_parser::values::types::FontStyleValue::Oblique(_)
        );
        // 具名族（R3249：quoted generic 是自定义字体名不在此匹配）→ weight-aware face。
        for family in &s.font_family {
            let is_quoted = family.starts_with('"') || family.starts_with('\'');
            let bare = family.trim_matches('"').trim_matches('\'');
            if is_quoted
                && ["serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui"]
                    .iter()
                    .any(|g| g.eq_ignore_ascii_case(bare))
            {
                continue;
            }
            if let Some(resolver) = self.font_resolver.as_ref() {
                if let Some((id, _)) = zero_render_foundation::font::resolve_font_face(
                    resolver,
                    bare,
                    want_bold,
                    want_italic,
                    s.font_stretch,
                ) {
                    return Some(id);
                }
            }
        }
        // @font-face 自定义族：resolver 无键时经 provider 真实解析。
        if !s.font_family.is_empty() {
            return self
                .font_metric_provider
                .as_ref()
                .and_then(|provider| provider.font_id_of(&s.font_family));
        }
        // 空 family = UA initial：weight-aware serif 优先（chromium initial = Times
        // New Roman → fontconfig Liberation Serif；R4365 语义 + R4368 补 weight）。
        match self.font_resolver.as_ref() {
            Some(resolver) => Some(
                zero_render_foundation::font::resolve_font_face(
                    resolver,
                    "serif",
                    want_bold,
                    want_italic,
                    s.font_stretch,
                )
                .map(|(id, _)| id)
                .or_else(|| resolver.get("sans-serif").copied())
                .unwrap_or(0),
            ),
            None => Some(0),
        }
    }

    /// 返回允许受限 shaping 的 run 字体 ID；不满足边界时保留旧 estimate 路径。
    ///
    /// T2（2026-10-13）：letter-spacing / word-spacing 不再强制回落 estimate——
    /// ls/ws 由断行侧在测量值之上按 `ls×count` 追加（break_lines word_width 公式），
    /// 测量基座与 paint 字形推进同源（真实 hmtx / shaping），否则 ls 段落布局宽度
    /// 按 0.55em 估计、paint 按 real advance 发射，墨宽覆盖后续片段（welcome
    /// eyebrow "WELCOME · 欢迎" 的 "·" 被覆盖实证）。
    fn shaping_font_id_for_style(
        &self,
        override_node: Option<NodeId>,
        style: Option<&zero_style_system::ComputedStyle>,
        is_ahem: bool,
        _letter_spacing: f32,
        _word_spacing: f32,
        is_ruby: bool,
    ) -> Option<u32> {
        if is_ahem
            || is_ruby
            || !style.map_or_else(
                // ZRG-2026-08-15 修复 A：paint Path B（空 styles）run 允许继续——
                // 无覆盖时经默认回退解析 font_id 走 hmtx（而非 estimate）。
                || true,
                |style| matches!(style.direction, zero_style_system::DirectionValue::Ltr),
            )
        {
            return None;
        }
        // `collect_font_overrides` 已按相同 resolver 为每个 node 解析字体。优先复用
        // 该结果，避免每个 TextRun 再次 clone/hash font-family 字符串。
        let resolved = override_node
            .and_then(|node| {
                self.font_ids_overrides
                    .get(&node)
                    .and_then(|font_ids| font_ids.first())
                    .copied()
            })
            // T2：run 字体解析专用映射（不经 author-only 过滤；见字段文档）——
            // author_only 清掉 generic 条目后 run 仍能按 layout 同源字体度量。
            .or_else(|| {
                override_node.and_then(|node| {
                    self.run_font_id_overrides
                        .get(&node)
                        .and_then(|font_ids| font_ids.first())
                        .copied()
                })
            })
            .or_else(|| style.and_then(|style| self.font_id_for_style(Some(style))))
            .or_else(|| override_node.and_then(|node| self.font_id_overrides.get(&node).copied()))
            // ZRG-2026-08-15 修复 A：paint Path B（空 styles + 无覆盖）的 run 回退
            // generic / id 0——与 paint 的 resolve_font_id 空 family 语义一致，使这些
            // run 走 hmtx 布局而非 estimate。R4365：initial 语义 serif 优先。
            .or_else(|| self.initial_font_id());
        // T2 实验（2026-10-13）：run 字体解析观测（ZW_SHAPED_ADVANCE_TRACE=1）。
        if runtime_flags::shaped_advance_trace() {
            eprintln!(
                "[zw-runfont] node={:?} style={} overrides={} font_id_overrides={} resolved={:?}",
                override_node,
                style.is_some(),
                override_node.and_then(|n| self.font_ids_overrides.get(&n)).is_some(),
                override_node.and_then(|n| self.font_id_overrides.get(&n)).is_some(),
                resolved
            );
        }
        resolved
    }

    /// R4365：空 font-family（UA initial）的字体解析——serif 优先（chromium initial
    /// = Times New Roman → fontconfig Liberation Serif），与 layout font_resolution /
    /// paint text_shaping 两处空 family 臂同语义。serif 缺 face 回落 sans-serif，再
    /// 无 resolver 时 id 0。
    fn initial_font_id(&self) -> Option<u32> {
        self.font_resolver
            .as_ref()
            .and_then(|resolver| {
                resolver
                    .get("serif")
                    .copied()
                    .or_else(|| resolver.get("sans-serif").copied())
            })
            .or(Some(0))
    }

    /// 测量整段文本的 advance 宽度（C3 advance plumbing，R2 dormant）。
    ///
    /// 注入源时逐字符经 `advance_of`（真实 hmtx）；否则直接委托 `estimate_string_width`
    /// （字节等价，零回归，且保持该函数生产活跃）。换行决策的 word_width
    /// （`break_items_into_lines`）/ word_height（列模式）经本方法，使 advance 源真正
    /// 驱动换行点（advance-wall / R1264 layout 残余的 root）。
    fn advance_string_width(&self, text: &str, font_id: Option<u32>, font_size: f32, is_ahem: bool) -> f32 {
        match &self.advance_source {
            Some(src) => src.measure_text(text, font_id, font_size, is_ahem),
            None => estimate_string_width(text, font_size, is_ahem),
        }
    }

    fn advance_run_width(&self, text: &str, run: &TextRun) -> f32 {
        let font_ids = self
            .font_ids_overrides
            .get(&run.node_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        // R4133：word-separator（U+00A0 nbsp）在词内不产词界（R1085 nbsp 不折叠/不分割），
        // 但 word-spacing 应作用于它（CSS Text 3 §8.1）——paint 侧 per-char advance 已对
        // nbsp 计 word_spacing，layout 测量同步计入以保持断行/置位一致。U+0020 不在此计：
        // normal 模式空格是词界（R1086 lead_gap 承载词间距），preserve 模式空格独立片段。
        let nbsp_ws = text
            .chars()
            .filter(|c| zero_style_system::is_word_separator(*c) && *c != ' ')
            .count() as f32
            * run.word_spacing;
        match &self.advance_source {
            Some(source) if !font_ids.is_empty() && font_ids.first().copied() == run.font_id => {
                let size_adjust = self
                    .font_size_adjust_overrides
                    .get(&run.node_id)
                    .unwrap_or(&zero_style_system::FontSizeAdjustValue::None);
                let variations = self
                    .font_variation_overrides
                    .get(&run.node_id)
                    .unwrap_or(&zero_style_system::FontVariationSettingsValue::Normal);
                let width = source.measure_text_with_font_context(
                    text,
                    font_ids,
                    run.font_size,
                    run.is_ahem_font,
                    size_adjust,
                    variations,
                );
                if runtime_flags::shaped_advance_trace() {
                    tracing::info!(
                        target: "zero_layout_engine::shaped_advance",
                        node_id = ?run.node_id,
                        font_id = ?run.font_id,
                        ?font_ids,
                        ?size_adjust,
                        width,
                        text,
                        "ZW_LAYOUT_SHAPED_ADVANCE_TRACE"
                    );
                }
                width + nbsp_ws
            }
            _ => {
                // T2 实验（2026-10-13）：guard 失配时 run 落哪个字体度量——丢空格
                // 排查的关键观测点（ZW_SHAPED_ADVANCE_TRACE=1 时输出）。
                let width = self.advance_string_width(text, run.font_id, run.font_size, run.is_ahem_font) + nbsp_ws;
                if runtime_flags::shaped_advance_trace() {
                    eprintln!(
                        "[zw-advance-fallback] text={:?} run_font_id={:?} width={:.3}",
                        text, run.font_id, width
                    );
                }
                width
            }
        }
    }

    /// 注入逐文本节点真实 ascent ratio 覆盖（Phase A §12.6 step-2 bypass，dormant）。
    ///
    /// 空调用方（默认）= R990 is_ahem-gated 常数行为（零回归）。当 paint Path B
    /// 从 LayoutBox.text_node_ascent_ratios 填充本 map 后，`apply_vertical_alignment`
    /// 按 `ascent_ratio_for` 优先取本 map 真实值，实现 per-font ascent 而**不**经
    /// provider family 解析（绕过 R890 空 styles 墙）。
    pub fn with_ascent_ratio_overrides(mut self, overrides: HashMap<NodeId, f32>) -> Self {
        self.ascent_ratio_overrides = overrides;
        self
    }

    /// 注入逐父元素 text-transform 覆盖（R1012 Phase A IFC 统一首切）。
    ///
    /// 空 map（默认）= None = 原文，零回归。paint Path B 从
    /// `LayoutBox.text_node_text_transform` re-key 到父元素后填充本 map，
    /// `collect_inline_items` 据此在空 styles 下应用 transform，使行断用
    /// 转换后文本宽度（与 layout IFC 一致）。
    pub fn with_text_transform_overrides(mut self, overrides: NodeIdMap<TextTransformValue>) -> Self {
        self.text_transform_overrides = overrides;
        self
    }

    /// 查文本片段的真实 ascent ratio（Phase A §12.6 step-2 bypass 消费点）。
    ///
    /// 优先取 `ascent_ratio_overrides[node_id]`（>0 有效，由 layout IFC 经 provider
    /// 算出并存入）；否则回退 R990 is_ahem-gated 常数（Ahem 0.8 / 非-Ahem 0.928）。
    /// 空 map（默认）= 全回退 = R990 行为（零回归）。
    pub fn ascent_ratio_for(&self, node_id: NodeId, is_ahem: bool) -> f32 {
        ascent_ratio_lookup(&self.ascent_ratio_overrides, node_id, is_ahem)
    }

    /// 注入 Phase 2a multicol 列碎片化上下文（dormant）。
    ///
    /// step-1 仅持有字段、不读取 → 行为不变（零回归）。step-2 在产宽度换行行盒后
    /// 按本上下文把行盒分配到列。调用方（layout 侧，step-2 接线）对目标结构
    /// （单层 multicol + `column-fill:auto` + 明确高度 + 单一 block 子元素）构造。
    pub fn with_column_fragmentation(mut self, ctx: ColumnFragmentationContext) -> Self {
        self.column_fragmentation = Some(ctx);
        self
    }

    /// 设置逐文本节点的字体大小覆盖。
    ///
    /// key 为文本节点的父元素 NodeId，value 为 layout IFC 计算的 font_size。
    /// 当 styles HashMap 中找不到父元素样式时，使用此映射中的 font_size
    /// 替代 16px 默认值，使字符宽度计算更准确。
    pub fn with_font_size_overrides(mut self, overrides: NodeIdMap<f32>) -> Self {
        self.font_size_overrides = overrides;
        self
    }

    /// 设置 Ahem 字体标志覆盖（paint IFC 使用）。
    pub fn with_is_ahem_overrides(mut self, overrides: NodeIdMap<bool>) -> Self {
        self.is_ahem_overrides = overrides;
        self
    }

    /// 设置 letter-spacing 覆盖（paint IFC 使用）。
    pub fn with_letter_spacing_overrides(mut self, overrides: NodeIdMap<f32>) -> Self {
        self.letter_spacing_overrides = overrides;
        self
    }

    /// 设置 word-spacing 覆盖（paint IFC 使用）。
    pub fn with_word_spacing_overrides(mut self, overrides: NodeIdMap<f32>) -> Self {
        self.word_spacing_overrides = overrides;
        self
    }

    /// 设置逐文本节点的 line-height 覆盖（paint IFC 使用）。
    ///
    /// key 为文本节点的父元素 NodeId，value 为 layout IFC 计算的 line-height。
    /// line-height 仅影响行盒高度（垂直定位），不影响行断（水平宽度），
    /// 因此传递此覆盖是安全的。
    pub fn with_line_height_overrides(mut self, overrides: NodeIdMap<f32>) -> Self {
        self.line_height_overrides = overrides;
        self
    }

    /// R5404：设置逐文本节点的 line-height 覆盖（paint Path B 使用）。
    ///
    /// key 为文本节点自身 NodeId（`LayoutBox.text_node_line_heights` 原样注入，
    /// 不经 `build_text_parent_override_map` 父键塌缩）。查询优先于父键通道，
    /// 供 ::first-line 首行域同父文本节点行高异值场景精确恢复；空表 = 既有
    /// 父键行为逐字节不变。line-height 仅影响行盒高度（垂直定位），不影响行断。
    pub fn with_text_node_line_height_overrides(mut self, overrides: NodeIdMap<f32>) -> Self {
        self.text_node_line_height_overrides = overrides;
        self
    }

    /// 设置内联元素的 (font_size, line_height) 覆盖（paint IFC 使用）。
    ///
    /// key 为内联元素自身的 NodeId，value 为 (font_size, line_height)。
    /// 这些属性仅影响垂直定位（行盒高度），不影响行断。
    pub fn with_inline_element_metrics(mut self, metrics: NodeIdMap<(f32, f32)>) -> Self {
        self.inline_element_metrics = metrics;
        self
    }
    /// 设置内联元素的 (margin_left, margin_right) 覆盖（paint IFC 使用）。
    ///
    /// key 为内联元素自身的 NodeId，value 为 (margin_left, margin_right)。
    /// margin 不影响行断（仅影响水平偏移），因此传递此覆盖是安全的。
    pub fn with_margin_overrides(mut self, margins: NodeIdMap<(f32, f32)>) -> Self {
        self.margin_overrides = margins;
        self
    }
    /// R3837：设置 inline 元素的 (padding_left, padding_right) 覆盖（paint IFC 使用）。
    pub fn with_padding_overrides(mut self, paddings: NodeIdMap<(f32, f32)>) -> Self {
        self.padding_overrides = paddings;
        self
    }
    /// R3840：设置元素级 bidi-override 覆盖（paint IFC 使用，key = inline owner）。
    pub fn with_text_node_bidi_overrides(mut self, overrides: NodeIdMap<bool>) -> Self {
        self.text_node_bidi_overrides = overrides;
        self
    }
    /// 设置末行对齐方式（CSS text-align-last）。
    ///
    /// None 表示末行跟随 text_align 设置（默认行为）。
    pub fn with_text_align_last(mut self, align: Option<TextAlign>) -> Self {
        self.text_align_last = align;
        self
    }

    /// 设置首行文本缩进（CSS text-indent）。
    pub fn with_text_indent(mut self, indent: f32) -> Self {
        self.text_indent = indent;
        self
    }

    /// 设置是否允许单词内断行（overflow-wrap: break-word / anywhere）。
    pub fn with_break_word(mut self, break_word: bool) -> Self {
        self.break_word = break_word;
        self
    }

    /// 设置是否禁止换行（white-space: nowrap / pre）。
    pub fn with_no_wrap(mut self, no_wrap: bool) -> Self {
        self.no_wrap = no_wrap;
        self
    }

    /// 设置是否保留空白字符（white-space: pre / pre-wrap）。
    pub fn with_preserve_whitespace(mut self, preserve: bool) -> Self {
        self.preserve_whitespace = preserve;
        self
    }

    /// 设置是否在换行符 `\n` 处强制断行（white-space: pre-line）。
    pub fn with_break_at_newline(mut self, break_at_newline: bool) -> Self {
        self.break_at_newline = break_at_newline;
        self
    }

    /// 设置 `text-wrap: balance`（R5325，css-text-4 §text-wrap-balance）。
    pub fn with_balance(mut self, balance: bool) -> Self {
        self.balance = balance;
        self
    }

    /// 设置 word-break 行为。
    pub fn with_word_break(mut self, mode: WordBreakMode) -> Self {
        self.word_break = mode;
        self
    }

    /// 设置 text-autospace 行为（CSS Text 4 §8）。
    pub fn with_text_autospace(mut self, value: TextAutospaceValue) -> Self {
        self.text_autospace = value;
        self
    }

    /// 设置浮动排除区域 — 浮动元素占据的空间。
    ///
    /// 文本在排列时会自动避开这些区域，实现文本环绕浮动元素的效果。
    pub fn with_float_exclusions(mut self, exclusions: Vec<FloatExclusion>) -> Self {
        self.float_exclusions = exclusions;
        self
    }

    /// 设置 CSS tab-size 数字值（空格倍数）。
    ///
    /// 制表符 `\t` 在 pre/pre-wrap 模式下推进到此空格倍数的下一个 tab stop。
    pub fn with_tab_size(mut self, tab_size: f32) -> Self {
        self.tab_size = tab_size;
        self.tab_size_is_length = false;
        self
    }

    /// 设置 CSS tab-size 长度值（px）。
    ///
    /// CSS `tab-size:<length>` 的 tab stop 是实际长度，不再乘以空格 advance。
    pub fn with_tab_size_length_px(mut self, tab_size_px: f32) -> Self {
        self.tab_size = tab_size_px;
        self.tab_size_is_length = true;
        self
    }

    /// 设置 `tab_size` 的单位语义。
    pub fn with_tab_size_is_length(mut self, is_length: bool) -> Self {
        self.tab_size_is_length = is_length;
        self
    }

    /// 设置行内级盒的基线覆盖。
    ///
    /// 用于 inline-flex/inline-grid 等元素，其基线从第一个子元素的布局位置合成，
    /// 而非使用简单的 height/2 回退。
    pub fn with_baseline_overrides(mut self, overrides: HashMap<NodeId, f32>) -> Self {
        self.baseline_overrides = overrides;
        self
    }

    /// 计算指定 y 范围内的有效内容区域。
    ///
    /// 返回 `(left_offset, available_width)`：
    /// - `left_offset` — 左侧浮动占据的宽度（文本起始 x 坐标）
    /// - `available_width` — 扣除左右浮动后的剩余可用宽度
    fn effective_content_area(&self, line_y: f32, line_height: f32) -> (f32, f32) {
        // R5028：float band 模型（CSS 2.1 §9.5）——行盒可用带 = 行盒 y 范围内重叠
        // float 的 [max-left-edge, min-right-edge]。左 float 锚左缘（edge = x+width 取
        // max，并排/堆叠皆正确），右 float 锚右缘（edge = x 取 min）。旧模型按方向
        // **累加**宽度——clear 堆叠的右 float（50+100）被双计（band 250 应 300，
        // floats-wrap-top-below-inline-001r line2 右对齐位 x=50 应 100）。
        let mut left_edge = 0.0_f32;
        let mut right_edge = self.container_width;

        for excl in &self.float_exclusions {
            // 检查排除区域是否与当前行的 y 范围重叠
            let excl_bottom = excl.y + excl.height;
            let line_bottom = line_y + line_height;
            if excl.y < line_bottom && excl_bottom > line_y {
                if excl.is_left {
                    left_edge = left_edge.max(excl.x + excl.width);
                } else {
                    right_edge = right_edge.min(excl.x);
                }
            }
        }

        let available = (right_edge - left_edge).max(0.0);
        (left_edge, available)
    }

    /// 从 ComputedStyle 提取 inline 元素的垂直 padding 和 border。
    ///
    /// 返回 (padding_top, padding_bottom, border_top, border_bottom)。
    fn extract_inline_box_metrics(style: Option<&zero_style_system::ComputedStyle>) -> (f32, f32, f32, f32) {
        use zero_css_parser::values::LengthValue;
        let extract = |val: &LengthValue| -> f32 {
            match val {
                LengthValue::Px(v) => *v as f32,
                _ => 0.0,
            }
        };
        match style {
            Some(s) => (
                extract(&s.padding_top),
                extract(&s.padding_bottom),
                extract(&s.border_top_width),
                extract(&s.border_bottom_width),
            ),
            None => (0.0, 0.0, 0.0, 0.0),
        }
    }

    /// R4332（CSS2.1 §8.5.3）：inline 元素**水平边框**的行内空间推进量 (左, 右)。
    ///
    /// inline 盒首片段的 border-left / 末片段的 border-right 占据行内轴空间
    ///（chromium 同——边框把文本向内推）；此前只有 margin/padding 参与推进，
    /// 边框悬在片段外缘画进邻接空间（多行 span 左竖边画进父 padding 实证）。
    /// border-style none/hidden → 0（同 converter 边框口径）；非 Px 计算值 → 0
    ///（与 paint px_of 同口径）。
    fn inline_horizontal_border_advance_has_bidi_controls(text: &str) -> bool {
        text.chars()
            .any(|c| ('\u{202A}'..='\u{202E}').contains(&c) || ('\u{2066}'..='\u{2069}').contains(&c))
    }

    fn inline_horizontal_border_advance(style: Option<&zero_style_system::ComputedStyle>) -> (f32, f32) {
        use zero_css_parser::values::LengthValue;
        use zero_style_system::property::types::BorderStyleValue;
        let advance = |w: &LengthValue, st: &BorderStyleValue| -> f32 {
            match st {
                BorderStyleValue::None | BorderStyleValue::Hidden => 0.0,
                _ => match w {
                    LengthValue::Px(v) => *v as f32,
                    _ => 0.0,
                },
            }
        };
        match style {
            Some(s) => (
                advance(&s.border_left_width, &s.border_left_style),
                advance(&s.border_right_width, &s.border_right_style),
            ),
            None => (0.0, 0.0),
        }
    }

    /// 对文档中指定节点的行内子内容执行布局。
    ///
    /// 收集文本节点和 inline 元素，从 ComputedStyle 读取 font-size 和 line-height，
    /// 将它们排列成行盒。
    ///
    /// # 参数
    ///
    /// - `doc` — DOM 文档
    /// - `container` — 行内格式化上下文的容器节点
    /// - `styles` — 元素 NodeId → ComputedStyle 映射
    pub fn layout(&mut self, doc: &Document, container: NodeId, styles: &HashMap<NodeId, ComputedStyle>) {
        // R5166：OOF 行内静态位随锚存容器 id（消费侧核对盒树父）。
        self.container_node_id = Some(container);
        // 从容器自身样式读取 font-size，供 apply_vertical_alignment 计算 strut ascent。
        // CSS 2.1 §10.8.1：strut 由块容器自身的字体度量决定。paint IFC 传入空 styles
        // 时保持默认 16（仅影响行内文本片段的垂直定位，文本 font_size 通常主导 ascent）。
        // R5298：strut 捕获先复位——IFC 实例可能跨容器复用（final_ifc_reuse / anon 容器
        // 无样式项），残留值会把外层容器 strut 泄漏给 line-height:0 的内嵌行
        //（ruby-align-001 判例：body 16px/3 的 48 泄入 ruby 内部行抬升 20→48）。
        // Path B 空 styles → 恒 0 = legacy，零扰动。
        self.container_strut_line_height = 0.0;
        self.container_strut_lh_zero = false;
        self.container_font_id = None;
        self.container_metrics_captured = false;
        if let Some(style) = styles.get(&container) {
            self.container_metrics_captured = true;
            self.container_font_size = resolve_inline_font_size_px(style);
            // R5298（CSS2 §10.8.1 strut）：捕获容器自身 used line-height + 字体 Ahem
            // 判定——strut 参与每一行盒，不再随行内 run 的 line-height max 近似。
            // 走 run 侧同源解析器 resolve_font_metrics_with_provider（normal 整数化 /
            // Number / Length 同口径），保证容器 strut ≤ 本行继承容器样式 run 的行高，
            // 非 c42 域零扰动。**恒覆写**（line-height:0 解析为 0 同样写入——0 = 本容器
            // 显式压制 strut，须覆盖复用残留而非被守卫跳过）。
            let (_, r5298_strut_lh) =
                resolve_font_metrics_with_provider(Some(style), self.font_metric_provider.as_ref());
            self.container_strut_line_height = r5298_strut_lh;
            // R5303：显式 line-height:0 单独置位（区别于 Path B 未捕获的 0）。
            self.container_strut_lh_zero = r5298_strut_lh == 0.0;
            self.container_strut_is_ahem = style
                .font_family
                .iter()
                .any(|f| f.trim_matches('"').eq_ignore_ascii_case("Ahem"));
            // R5453：容器 face id 仅在 line-clamp 实际生效时求值（下方 clamp 臂），
            // 普通容器免逐块 font-family 逐族解析。
            self.container_font_id = None;
            // k38363：容器级 line-break 档位注入（strict/normal 驱动 CJK 子分词
            // 禁断粘合；Auto/loose 无禁断）。styles 空的 Path B 重建回落 Auto。
            self.line_break = style.line_break.clone();
            // k38363-B：容器有效内容语言 → CJ 门（PO/CPM/PR/破折号禁断语言限
            // 定）。style-system effective_lang（R2856 通道）：xml:lang/lang 祖先
            // 链解析，空 lang 显式终止继承＝未知语言＝非 CJ（HTML spec）。Path B
            // 空 styles 走不到此处＝回落 false；其 line_break 同回落 Auto＝禁断
            // 总门关，语言门值无关。
            self.lang_cj = lang_is_cj(zero_style_system::effective_lang(doc, container).as_deref());
            self.plaintext_auto_align = matches!(style.unicode_bidi, zero_style_system::UnicodeBidiValue::Plaintext)
                && matches!(
                    style.text_align,
                    zero_style_system::property::types::TextAlignValue::Start
                );
            self.bidi_override_direction = bidi_override_direction(style);
        }
        let items = self.collect_inline_items(doc, container, styles);
        self.capture_downloaded_font_metrics(&items, doc, styles);
        // R5121（css-writing-modes-3 §2.4 bidi box model slice·phase 1）：段落级 UBA
        //（R5337 起默认开）。门：容器级 bidi-override 关闭（R3319/R3836
        // 校准路径不混排）+ resolve 内部门（无元素级 override/plaintext run + 存在
        // bidi 信号（R5501 起段落基方向 RTL 同为信号）+ 任一 run level 非 0）。
        // 不拆分 items（拆分会新增词间折行机会），计划经 `para_bidi_plan` 字段交
        // `break_items_into_lines` 消费（with_levels 光标）。详见 inline/para_bidi.rs
        // 模块头。R5501：容器 direction 传入 resolve（纯原子盒行的基方向回落源，HL1）。
        // R5501（CSS2 §9.4.2）：环境旗标在 IFC 边界读一次（guidelines #9），传入
        // resolve。R5503（css-writing-modes-3 §2）：激活门放开到竖排 IFC——竖排 rtl
        // 行内轴推进（行内起点=底 + 整行 item 序反转）由 `break_items_into_columns`
        // 按 `para_base_rtl` 镜像消费；水平臂 L2 行级 pass 保持水平门（下方 gate）。
        let box_level_ext = runtime_flags::para_bidi_box_level();
        self.para_bidi_plan = if self.bidi_override_direction.is_none() && runtime_flags::para_bidi() {
            let container_is_rtl = styles
                .get(&container)
                .is_some_and(|s| matches!(s.direction, zero_style_system::property::DirectionValue::Rtl));
            para_bidi::resolve(&items, Some(container_is_rtl), box_level_ext)
        } else {
            None
        };
        // 行级组序重排门先读（break 开头 take() 消费计划）。
        let para_has_rtl = self.para_bidi_plan.as_ref().is_some_and(|plan| plan.has_rtl);
        // R5501（CSS2 §9.4.2）：基方向 RTL 的行级序列重排把无 level 片段（原子盒）
        // 按基 level 参与（ext 已含水平门）。计划在 break 开头 take()，消费前快照。
        self.para_base_rtl = box_level_ext && self.para_bidi_plan.as_ref().is_some_and(|plan| plan.base_rtl);
        self.break_items_into_lines(items);
        // R5502 插桩实证（evidence/r5502-…md §三）：竖排列真实装配片段 source levels
        // 恒空 → 本 pass 从未触发；且其 ② x 镜像在竖排是块轴物理位（错轴）、① 字符级
        // L2 对已烘焙视觉序的竖排文本是二次重排——显式保持水平门，竖排 rtl 另走
        // break_items_into_columns 的行内轴镜像。
        if para_has_rtl && !self.vertical {
            self.reorder_lines_l2_for_para_bidi();
        }
        // R3836：容器级 RTL bidi-override 的行级 run 序反转（UAX #9 L2——重排按行
        // 反转整个显示序，非仅 run 内字符）。旧实现逐 run 反转字符但 run 序保持逻辑序，
        // 多 run 行（如 bidi-box-model-013 的 [span:dnoceS][␣tsriF]）视觉序错误
        //（chromium 真值：tsriF 在左）。LTR override / 非 override 路径不受影响。
        // 对齐之前反转：center/right 按**反转后**的行内容定位（chromium 同序）。
        if self.bidi_override_direction == Some(true) {
            self.reverse_lines_for_rtl_override();
            self.apply_text_alignment();
        }
        // R2431 line-clamp（CSS Overflow 4）：容器声明 `line-clamp: Count(n)` 时，把行夹到 N。
        // R3766：`line-clamp: auto` 按块尺寸约束截断（css-overflow-4）——约束 =
        // max(min-height, max-height)，height definite 时再封顶（auto-005）；行数 =
        // floor(约束 / used line-height)（auto-001 `4lh`→4 行、auto-004 `4.5lh`→floor 4 行）。
        // R3776：line-clamp 仅作用于 **block 容器**——inline 盒上的声明不适用
        //（css-overflow-4，line-clamp-014 assert「only affects block containers, not
        // inline boxes」：inline span.clamp 上的 line-clamp:4 被旧实现照裁 → 5 行裁成
        // 4 行）。display:Inline 的容器跳过。
        if !self.vertical
            && runtime_flags::line_clamp()
            && let Some(style) = styles.get(&container)
            && !matches!(style.display, zero_css_parser::values::DisplayValue::Inline)
        {
            let n = match &style.line_clamp {
                zero_style_system::property::types::LineClampComputedValue::Count(n) => Some(*n as usize),
                zero_style_system::property::types::LineClampComputedValue::Auto => self.auto_clamp_keep_count(style),
                _ => None,
            };
            if let Some(n) = n {
                // R3784：镜像 cap 到字段（remeasure 的 clamp 点后 float 隐藏判据读
                // `line_clamp` 作 cap；旧行为只置 clamped 不记 cap 值）。
                self.line_clamp = Some(n);
                // R5453：clamp realign ellipsis advance 的容器 face id 延迟到此求值。
                self.container_font_id = self.font_id_for_style(Some(style));
                self.apply_line_clamp_cap(n);
                // R5342（css-overflow-4 §block-ellipsis）：ellipsis 插入自行末逐
                // min-content 单元置换内容；**整行内容被置换**的行盒视为仅含 strut
                //——高度取容器 used line-height（R5298 捕获），不依赖被置换内容。
                // 判据 = 保留首单元仍放不下 ellipsis（first.width + ellipsis 宽 >
                // 可用宽）；ZW 词内不可断（overflow-wrap normal，break_lines
                // need_char_break 仅 break-word/break-all 臂），溢出长词即单单元行
                //（block-ellipsis-018：span 1.5em 独占 9 字溢出词被整体置换，行盒
                // 37.5→25）。判据用片段**宽度**而非 x（center/right 对齐的保留内容
                // 重对齐后 fit 条件同为宽度比较）。被置换片段照旧存储/绘制（可见性
                // 处理属 paint 侧 ellipsis 域，FIXME: 置换内容不绘 + ellipsis 落位）；
                // float 推压行（with-floats 系列）与 line-height:0 容器不入判据
                //（可用宽含 float 间隙语义、strut 高 0 两义，均 FIXME）。
                if self.clamped
                    && runtime_flags::clamp_strut_displaced()
                    && self.container_strut_line_height > 0.0
                    && let Some(first) = self.lines.last().and_then(|l| l.runs.first())
                {
                    let ellipsis_w = self.advance_of(
                        '\u{2026}',
                        self.font_id_for_style(Some(style)),
                        self.container_font_size,
                        self.container_strut_is_ahem,
                    );
                    let first_w = first.width;
                    if first_w + ellipsis_w > self.container_width + 0.5
                        && let Some(line) = self.lines.last_mut()
                    {
                        // R5432：整行置换旗标——paint stored 路径据此清零该行被置换
                        // glyph + ellipsis 落行首（见字段文档）。
                        self.clamp_strut_applied = true;
                        let strut_fs = self.container_font_size;
                        let strut_ratio = ascent_ratio_lookup(
                            &self.ascent_ratio_overrides,
                            self.container_node_id.unwrap_or_default(),
                            self.container_strut_is_ahem,
                        );
                        let strut_half_leading = if runtime_flags::strut_neg_leading() {
                            (self.container_strut_line_height - strut_fs) / 2.0
                        } else {
                            ((self.container_strut_line_height - strut_fs) / 2.0).max(0.0)
                        };
                        let strut_ascent = strut_half_leading + strut_fs * strut_ratio;
                        line.height = self.container_strut_line_height;
                        line.ascent = strut_ascent;
                        line.descent = self.container_strut_line_height - strut_ascent;
                        line.baseline_y = strut_ascent;
                    }
                }
            }
        }
    }

    /// R3766/R3768：`line-clamp: auto` 截断行数（独立 fn，供 postprocess 跨块 clamp 共用）。
    /// R4414：auto clamp 的**累计行高计数**——逐行累计 line.height ≤ 约束 px 的行数。
    /// 旧 `floor(约束 / 均匀 lh)` 在非均匀行高（ruby 行 rt 膨胀，OVERHANG gate）下计数
    /// 失准（auto-with-ruby-001/004：注音行使 uniform-lh 边界错切）。与
    /// apply_line_clamp_cap 的 prefix 边界同口径（累计底 ≤ 约束的行保留）。
    fn auto_clamp_keep_count(&self, style: &ComputedStyle) -> Option<usize> {
        let constraint = line_clamp_auto_constraint_px(style)? as f32;
        // R4417：注音可溢入的安放空间 = 盒的 padding-bottom（css-overflow-4 auto +
        // css-ruby under 对立对：005 padding .75lh=24 ≥ 扩展 9.3 → 行按 strut 计入、
        // 注音溢入 padding；004 无 padding → 扩展无处安放 → clamp 在该行之前）。
        let padding_bottom = Self::resolve_inline_padding(&style.padding_bottom, style);
        let mut acc = 0.0_f32;
        let mut count = 0_usize;
        for l in &self.lines {
            // under rt 的行堆叠扩展量（R4413 生长）从约束累计中扣除——行高本身保留
            // 扩展（027/028 sizing 域与后续行真实堆叠位不回归）。扩展量从 runs 现场
            // 推导（负 ruby_rt_ascent 的最大幅值）。
            let under_ext = l
                .runs
                .iter()
                .map(|r| -r.ruby_rt_ascent.min(0.0))
                .fold(0.0_f32, f32::max);
            let strut_h = (l.height - under_ext).max(0.0);
            let h = if l.y.is_nan() { 0.0 } else { strut_h };
            if acc + h > constraint + 0.5 {
                break;
            }
            // strut 入约束后，under 扩展须能溢入「约束余量 + padding-bottom」，
            // 否则该行不 fit（css-overflow-4：clamp point set before that line）。
            if under_ext > 0.0 {
                let slack = (constraint - acc - h).max(0.0);
                if under_ext > slack + padding_bottom + 0.5 {
                    break;
                }
            }
            acc += if l.y.is_nan() { 0.0 } else { l.height };
            count += 1;
        }
        Some(count)
    }

    /// R2431 line-clamp：把 `self.lines` 夹到 `n` 行并置 `clamped`（n>0 且行数>n 时截断）。
    /// 从 `layout()` 抽出供单测直接驱动（break_into_lines + apply_line_clamp_cap）。
    /// 截断保留前 N 行完整几何（float exclusion / inline-box 对齐不变）；下游 height 从 lines 推。
    /// R3785：**px-extent 判据**——无 float 时行位顺序累计（第 i 行底 = (i+1)·lh），
    /// 截断等价计数；有 float 时行位含推压空隙（R3785 vertical push），以行盒真实底
    /// `y+height ≤ n·lh` 判（clamp 边界 = n 行高，auto-015：被 float 推过边界的行为
    /// 隐藏）。边界处的行（底 == n·lh）保留（css-overflow-4 auto-016 语义对立面——
    /// 015 的推压行走 px 判据，普通行不影响）。
    /// R4417：paint Path B（zero-engine）按盒存 cap 补行级 clamp（空 styles 重跑无
    /// 行数语义）——跨 crate 消费公开。
    pub fn apply_line_clamp_cap(&mut self, n: usize) {
        // R4414：gap 检测与边界改**累计行高前缀和**——旧 `y == i·首行高` 隐含行高均匀
        // 假设，ruby 行（OVERHANG gate 下 rt ascent 膨胀）的非均匀高被误判为 float 推压
        // gap，px-extent 边界切在 ruby 行中间（line-clamp-027/028 kept=2 实证）。前缀和
        // gap_i = y_i − Σ_{j<i} h_j 保留 float 推压检测（真实推压 = y 超出前缀累计），
        // 边界 = 前 n 行累计底（css-overflow-4：sizing as if no content after clamp——
        // 第 n 行自身高度计入）。float 域 auto-015 语义不变（推压过边界的行仍隐藏）。
        let mut prefix: Vec<f32> = Vec::with_capacity(self.lines.len());
        let mut total = 0.0_f32;
        for l in &self.lines {
            prefix.push(total);
            total += if l.y.is_nan() { 0.0 } else { l.height };
        }
        let boundary = prefix.get(n).copied().unwrap_or(total);
        let has_gaps = self
            .lines
            .iter()
            .enumerate()
            .any(|(i, l)| !l.y.is_nan() && (l.y - prefix[i]).abs() > 0.5);
        if has_gaps {
            // px-extent：保留底 ≤ 边界的行
            let kept = self
                .lines
                .iter()
                .take_while(|l| !l.y.is_nan() && l.y + l.height <= boundary + 0.5)
                .count();
            if kept < self.lines.len() {
                self.lines.truncate(kept);
                self.clamped = true;
            }
        } else if self.lines.len() > n {
            self.lines.truncate(n);
            self.clamped = true;
        }
        // R5449（css-overflow-4 §block-ellipsis / css-text-3 §3.1.4 hangable
        // whitespace）：截断生效后，末保留行的 hangable 尾随空格不进 ellipsis 前内容
        // ——纯空白 run 清零（无字形零推进）、混合 run 剪尾随空格并收缩 width。保留
        // 内容 x 不动（R1338 对齐口径已排除 hang 宽，位置中性）；被剪除 run 的 x
        // 折叠见下方 R5450 块。predicate 与 trailing_hang_width 同源（仅 ' '，tab
        // 不剪）。
        if self.clamped && runtime_flags::clamp_hang_trim() {
            let (pure_count, mixed_index) = match self.lines.last() {
                Some(l) => Self::scan_hangable_tail(&l.runs),
                None => (0, None),
            };
            if pure_count > 0 || mixed_index.is_some() {
                // 混合 run 的空格 advance 经 advance_of 读字体度量（&self 借），先于
                // run 变更借用取值（借用分离，两段不可合并）。
                let mixed_advance = mixed_index.map(|i| {
                    let frag = &self.lines.last().unwrap().runs[i];
                    self.advance_of(' ', None, frag.font_size, frag.is_ahem)
                });
                // R5451（css-overflow-4 §block-ellipsis：ellipsis 计入末保留行参与
                // 对齐）再对齐预计算（&self 借，与下方 run 变更借用分离）。对齐 pass
                // 先于 clamp cap 执行且 content_width 含被剪 hang 宽（R1338 豁免是
                // IFC 级 preserve_whitespace，032 容器 normal 的 run 级悬挂不入门），
                // 而 kept-last 截断前恒非末行（truncate 前缀不变量）→ 对齐值取
                // text_align。ellipsis advance 按容器 face 度量（R5453：旧
                // `advance_of('…', None)` 回 estimate——runner 环境 mono 真面
                // 全角 16px vs estimate 半宽 8px，预留差把末保留字符挤进 paint
                // cut-back 臂被清零〔032 box1/2 'd' 截失实证〕；paint 侧按容器
                // face/字号/Ahem 判定测宽，layout 预留须同源——度量源二臂：
                // paint Path B 注入值 `clamp_ellipsis_advance` 直取（R5453②，
                // 与 paint ellipsis 臂同表达式）；layout 期容器 face id 捕获见
                // `container_font_id` 字段文档（R5453①）；estimate/Path B 环境
                // font_id None 或 advance_source 缺失仍回 estimate 零回归）；
                // R4213 行组参照系未镜像（FIXME 另案）；
                // 整行皆 hangable（kept 0）不位移。
                let realign = if self.text_group_align == TextGroupAlign::None {
                    let l = self.lines.last().unwrap();
                    let kept_count = l.runs.len() - pure_count;
                    if kept_count > 0 {
                        let (left, avail) = self.effective_content_area(l.y, l.height);
                        // R5453②：paint Path B 注入值直取（与 paint ellipsis 截断门
                        // 同表达式）；None（layout 期）走容器 face 捕获度量（R5453①），
                        // estimate 环境仍回 estimate 零回归。
                        Some((
                            self.clamp_ellipsis_advance.unwrap_or_else(|| {
                                self.advance_of(
                                    '…',
                                    self.container_font_id,
                                    self.container_font_size,
                                    self.container_strut_is_ahem,
                                )
                            }),
                            left,
                            left + avail,
                        ))
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(line) = self.lines.last_mut() {
                    if let Some(i) = mixed_index {
                        let frag = &mut line.runs[i];
                        let trailing = frag.text.chars().rev().take_while(|&c| c == ' ').count();
                        frag.width -= trailing as f32 * mixed_advance.unwrap_or(0.0);
                        frag.text.truncate(frag.text.len() - trailing);
                    }
                    for frag in line.runs.iter_mut().rev().take(pure_count) {
                        frag.text.clear();
                        frag.width = 0.0;
                    }
                    // R5450：被剪除 run 的 x 折叠到剪除点（混合 run 新末端或首个纯
                    // 空白 run 起点）。清零 run 若保留递进 x，R5297
                    // `owner_line_band_extent_map`（(owner, line_top) → 祖先累计
                    // (min_x, max_end)）仍 union 其 (x, x+0)，paint 侧 R639 fragment
                    // bg 臂（whole_box）按 band 域涂背景 → block-ellipsis-032 hangable
                    // span 红底幻影带。折叠后 band 退化为零宽点，不产生延伸。
                    if pure_count > 0 {
                        let tail_start = line.runs.len() - pure_count;
                        let trim_x = match mixed_index {
                            Some(i) => line.runs[i].x + line.runs[i].width,
                            None => line.runs[tail_start].x,
                        };
                        for frag in line.runs.iter_mut().skip(tail_start) {
                            frag.x = trim_x;
                        }
                    }
                }
                // R5451：trim 生效后末保留行再对齐。right/center：整行附加位移使
                // kept + ellipsis 合宽按对齐值落位（032 right 盒：offset −40，
                // "This" 左裁；Δ 附加后行起点 = line_limit − kept_w − ell_w ＝ ref
                // 把 ellipsis 计入行内容右对齐的行起点）。justify：kept run 重均布
                // 至 [left, line_limit − ell_w]，**ellipsis 作末项参与分配**
                //（R5454：gap_count = kept_count——ref `text-align-last:justify`
                // 行 '…' 为独立分配项，末 gap 落 ellipsis 槽位前；032 box3 数值
                // 定谳：kept_w 173.9、D = 232−173.9−16 = 42.1，ref 正常 justify
                // pass（runs 含 ellipsis）remaining = 42.1、gap_count = 4，与
                // D/k 逐位同值；旧 kept_count−1 口径差 1/gap_count 级已销），
                // cleared tail 与末 kept run 同步位移不占 gap；溢出行 extra 为负
                // ＝压缩 gap，与原 justify 口径一致。paint ellipsis 定位须同步落
                // 线尾槽位（`clamp_ellipsis_justify_flush` 盒旗标镜像，非紧贴末
                // glyph）。
                if let Some((ell_advance, left, line_limit)) = realign {
                    match self.text_align {
                        TextAlign::Left => {}
                        align @ (TextAlign::Center | TextAlign::Right) => {
                            if let Some(line) = self.lines.last_mut() {
                                let kept_count = line.runs.len() - pure_count;
                                let first_x = line.runs[0].x;
                                let last_kept = &line.runs[kept_count - 1];
                                let kept_w = last_kept.x + last_kept.width - first_x;
                                let desired_first = if align == TextAlign::Right {
                                    line_limit - kept_w - ell_advance
                                } else {
                                    left + (line_limit - left - kept_w - ell_advance) / 2.0
                                };
                                let delta = desired_first - first_x;
                                for frag in &mut line.runs {
                                    frag.x += delta;
                                }
                            }
                        }
                        TextAlign::Justify => {
                            // R5454：旗标先于行变更借用取值（disjoint 字段经 self
                            // 不可分离借用）。kept ≥ 2 才有均布语义，与下方 realign
                            // 门同源——flag = 真实触发了 ellipsis 末项分配。
                            let kept_count = self.lines.last().map_or(0, |l| l.runs.len() - pure_count);
                            if kept_count >= 2 {
                                self.clamp_ellipsis_justify_flush = true;
                            }
                            if let Some(line) = self.lines.last_mut() {
                                if kept_count >= 2 {
                                    let first_x = line.runs[0].x;
                                    let last_kept = &line.runs[kept_count - 1];
                                    let kept_w = last_kept.x + last_kept.width - first_x;
                                    // R5454：ellipsis 计入分配项（含末 gap），见上方
                                    // R5451 注释块数值定谳。
                                    let gap_count = kept_count as f32;
                                    let extra = (line_limit - left - kept_w - ell_advance) / gap_count;
                                    for (j, frag) in line.runs.iter_mut().enumerate() {
                                        if j < kept_count {
                                            frag.x += extra * j as f32;
                                        }
                                    }
                                }
                                // cleared tail 重折叠到末 kept run 新末端：原 justify
                                // 分 gap 时把 hang run 也当内容，折叠位（trim point）
                                // 与 kept 端之间隔着旧 gap，uniform 位移不复 glued
                                //（R5297 band 域零延伸口径不变）。
                                if kept_count >= 1 {
                                    let new_kept_end = line.runs[kept_count - 1].x + line.runs[kept_count - 1].width;
                                    for frag in line.runs.iter_mut().skip(kept_count) {
                                        frag.x = new_kept_end;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        // R4414 临时诊断：clamp cap 后行高序列（ZW_CLAMP_PROBE=1）。
        if std::env::var("ZW_CLAMP_PROBE").as_deref() == Ok("1") {
            let hs: Vec<f32> = self.lines.iter().map(|l| l.height).collect();
            eprintln!(
                "[clamp-cap] n={n} kept={} heights={:?} total={total:.3}",
                self.lines.len(),
                hs
            );
        }
    }

    /// R5449：扫描行尾 hangable 空格后缀——返回 (纯空白 run 数，首个混合 run 绝对
    /// 下标)。predicate 与 `trailing_hang_width` 同源：仅计 ' '（tab 不剪），空文本
    /// run 无尾随空格即停（保守：不越空 run 回溯）。
    fn scan_hangable_tail(runs: &[TextFragment]) -> (usize, Option<usize>) {
        let mut pure = 0;
        for (index, frag) in runs.iter().enumerate().rev() {
            let trailing = frag.text.chars().rev().take_while(|&c| c == ' ').count();
            if trailing == 0 {
                break;
            }
            if trailing == frag.text.chars().count() {
                pure += 1;
            } else {
                return (pure, Some(index));
            }
        }
        (pure, None)
    }

    /// 递归收集 `id` 子树的所有文本，跳过 `local_name` 在 `exclude` 中的元素子树，
    /// 并跳过 display:none 元素子树（CSS2 §9.3 / CSS Display 3 §2.1：none 不生成
    /// 任何盒，其文本不得经扁平化吸收泄入 run——嵌套在可见 inline 内的隐藏子经
    /// `build_flatten_run_for_element` 吸收路径的泄漏，PR #39 审查发现 #1）。判定
    /// 双通道同 collect 主路径：layout 趟 `styles` 直判；paint Path B（空 styles）
    /// 由 `none_nodes` 注入集判定。
    ///
    /// R5102：同款双通道剪枝 out-of-flow 子树（CSS2 §9.7：position:absolute/fixed
    /// 脱离常规流，其文本不得经扁平化吸收推进行宽——contains-inline-006 孙代
    /// abspos 的 "header" 幽灵推进 47px）。layout 趟 `styles` 直判；Path B 由
    /// `oof_nodes` 注入集判定。
    ///
    /// R1022：用于 `<ruby>` —— 收集 rb 文本作 inline 文本，排除 `<rt>`/`<rp>`
    /// （rt 文本在 paint 期作 zero-width annotation 上移到 rb 之上，不参与 inline 流）。
    fn collect_text_excluding(
        doc: &Document,
        id: NodeId,
        exclude: &[&str],
        styles: &HashMap<NodeId, ComputedStyle>,
        none_nodes: &NodeIdSet,
        oof_nodes: &NodeIdSet,
    ) -> String {
        let mut out = String::new();
        Self::collect_text_excluding_inner(doc, id, exclude, styles, none_nodes, oof_nodes, &mut out);
        out
    }

    fn collect_text_excluding_inner(
        doc: &Document,
        id: NodeId,
        exclude: &[&str],
        styles: &HashMap<NodeId, ComputedStyle>,
        none_nodes: &NodeIdSet,
        oof_nodes: &NodeIdSet,
        out: &mut String,
    ) {
        for child_id in doc.child_nodes(id) {
            if let Some(node) = doc.get(child_id) {
                match &node.kind {
                    NodeKind::Text(data) => out.push_str(&data.content),
                    NodeKind::Element(elem) => {
                        if exclude.iter().any(|e| elem.local_name().eq_ignore_ascii_case(e)) {
                            continue;
                        }
                        // display:none 子树整棵剪枝（hidden 后代的文本同样不得吸收）。
                        if styles
                            .get(&child_id)
                            .is_some_and(|s| matches!(s.display, DisplayValue::None))
                            || none_nodes.contains(&child_id)
                        {
                            continue;
                        }
                        // out-of-flow 子树整棵剪枝（文本不得吸收泄入 run，同上双通道）。
                        if styles
                            .get(&child_id)
                            .is_some_and(|s| matches!(s.position, PositionValue::Absolute | PositionValue::Fixed))
                            || oof_nodes.contains(&child_id)
                        {
                            continue;
                        }
                        Self::collect_text_excluding_inner(doc, child_id, exclude, styles, none_nodes, oof_nodes, out);
                    }
                    _ => {}
                }
            }
        }
    }

    /// R1576 inline-box-model 递归开关：inline 元素含嵌套 inline-block 后代时递归收集。
    /// default-on（`ZW_INLINE_BOX_RECURSE=0` 关闭）。
    fn inline_box_model_recurse() -> bool {
        runtime_flags::inline_box_recurse()
    }

    /// R1578 img 固有宽高比推导开关：img 分支在恰一侧维度已知时按固有比推导缺失侧。
    /// default-on（`ZW_IFC_IMG_INTRINSIC=0` 关闭）——slice 2 全量 13 dir A/B 守 net +3
    /// 零真回归（normal-flow +2 / CSS2 +2 / writing-modes −1 经证为 logical-props-004
    /// 跨运行噪声 0.96↔1.33）+ 解 wintertc footer 塌缩产品 bug。kill-switch 保留可回退。
    fn ifc_img_intrinsic_enabled() -> bool {
        !matches!(std::env::var("ZW_IFC_IMG_INTRINSIC").as_deref(), Ok("0"))
    }

    /// R2156 Phase A：检测 inline 元素的**整个子树**是否含 out-of-flow 后代
    /// （position:absolute/fixed）。tree.rs 的 `ZW_INLINE_BOX_MODEL_COHERENCE` 切片在跳过 inline
    /// 的 taffy 节点前调此函数——若子树含 ooflow 后代，必须保留 taffy 子树，否则 ooflow 后代
    /// 失去 containing block（nested-inline-abspos-child 簇：`<span>...<span class=parent>
    /// <div class=inline-content>` 中 inline-content 同时是 inline-block + absolute，跳过外层
    /// `<span>` 会把整棵子树丢出 taffy 树 → abspos 丢 CB）。与 R1492 同源约束。
    pub(crate) fn inline_subtree_has_ooflow_descendant(
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        inline_id: NodeId,
    ) -> bool {
        let mut stack = doc.child_nodes(inline_id);
        while let Some(cid) = stack.pop() {
            let Some(node) = doc.get(cid) else {
                continue;
            };
            if let NodeKind::Element(_) = &node.kind
                && let Some(s) = styles.get(&cid)
                && matches!(
                    s.position,
                    zero_style_system::property::types::PositionValue::Absolute
                        | zero_style_system::property::types::PositionValue::Fixed
                )
            {
                return true;
            }
            // 继续下探全部后代（不限 inline-level——abspos 可嵌在 block-in-inline 子树里）。
            stack.extend(doc.child_nodes(cid));
        }
        false
    }

    /// R1576：检测 inline 元素是否含**嵌套 atomic inline 后代**（任意深度，限 inline 路径）。
    /// atomic = inline-block/inline-flex/inline-grid/inline-table **或 `<img>`**（IFC 把 img 作
    /// 原子行内级盒，local_name=="img" 分支）。仅沿 inline-level 后代下探（block-level 停止 =
    /// R109 block-in-inline 另路径）。驱动 `collect_inline_items` 递归收集，修复
    /// `<p><a><img></a></p>` / `<p><a><span class=inline-block></span></a></p>` 容器塌缩。
    //
    // R2156 Phase A：暴露为 pub(crate) 供 tree.rs 子循环复用同一判定（避免逻辑漂移）。
    pub(crate) fn inline_elem_has_nested_inline_block(
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        inline_id: NodeId,
    ) -> bool {
        use zero_style_system::property::types::DisplayValue;
        let is_atomic_inline = |d: &DisplayValue| {
            matches!(
                d,
                DisplayValue::InlineBlock
                    | DisplayValue::InlineFlex
                    | DisplayValue::InlineGrid
                    | DisplayValue::InlineTable
            )
        };
        let is_inline_level = |d: &DisplayValue| {
            matches!(
                d,
                DisplayValue::Inline
                    | DisplayValue::InlineBlock
                    | DisplayValue::InlineFlex
                    | DisplayValue::InlineGrid
                    | DisplayValue::InlineTable
            )
        };
        // BFS 沿 inline-level 后代下探，找 atomic inline 盒（inline-block 或 img）。
        let mut stack = doc.child_nodes(inline_id);
        while let Some(cid) = stack.pop() {
            let Some(node) = doc.get(cid) else {
                continue;
            };
            let Some(elem_data) = (match &node.kind {
                NodeKind::Element(e) => Some(e),
                _ => None,
            }) else {
                continue;
            };
            let Some(s) = styles.get(&cid) else {
                continue;
            };
            // img 是 atomic inline（IFC img 分支）**仅当 display 为 inline-level**（默认 inline）。
            // R2236：旧实现 `local_name()=="img"` 无视 display，把 `display:block` 的 img（如
            // `<span><img class="block">` block-in-inline）误判为原子行内后代 → 触发
            // collect_inline_items 无限递归（栈溢出 DoS）。block-level img 由 R109 split 处理，
            // 非 IFC 原子行内。driving: WPT css-overflow/line-clamp/line-clamp-033。
            let img_inline_atomic = elem_data.local_name() == "img" && is_inline_level(&s.display);
            // R3987 镜像（CSS Display 3 §2.4 / CSS2 §9.2.1.1）：replaced 类元素 display:inline
            // 是 atomic inline，检测集须与 collect_inline_items 的 is_replaced_inline 同集。
            // 缺失时 `<a><svg></a>` 类容器在此判 false → 不递归 → 走扁平化 walk，svg 落
            // 零宽 run，行盒高度不含原子盒（无文本行高 0，github 登出页 header/footer
            // 全 svg-only 行整体塌零；与 R1576 原初 `<p><a><img></a></p>` 塌缩同形）。
            // inline-level 门同 R2236 img 教训：block-level 子由 R109 split 处理。
            let replaced_inline_atomic = matches!(
                elem_data.local_name(),
                "svg" | "canvas" | "video" | "iframe" | "embed" | "object" | "applet"
            ) && is_inline_level(&s.display);
            if img_inline_atomic || is_atomic_inline(&s.display) || replaced_inline_atomic {
                return true;
            }
            if is_inline_level(&s.display) {
                // 继续沿 inline 后代下探（block-level 后代停止 = R109 另路径）
                stack.extend(doc.child_nodes(cid));
            }
        }
        false
    }

    /// R4043：元素自身及其子树中是否含 ruby 语义元素（ruby/rbc/rtc/rb/rt/rp）。
    ///
    /// ruby 布局（RT 注音定位、R1022 rt/rp 特化收集）不走普通 inline 扁平化语义；
    /// PHASEA_STORE_EXT 守卫收窄后 ruby 子树若被 stored IFC 扁平化会破坏注音结构
    ///（ruby-whitespace-001 ref 页 0.4→1.1% 实证），维持旧排除走旧路径。
    /// **含自身**：调用点传 inline 子元素，`<rb><span>…</span></rb>` 的 rb 自身即 ruby
    /// 元素而其后代无——只查后代漏检该形态。
    pub fn subtree_has_ruby_elements(doc: &Document, node_id: NodeId) -> bool {
        const RUBY_ELEMS: [&str; 6] = ["ruby", "rbc", "rtc", "rb", "rt", "rp"];
        let Some(node) = doc.get(node_id) else {
            return false;
        };
        if let NodeKind::Element(e) = &node.kind
            && RUBY_ELEMS.iter().any(|tag| e.local_name() == *tag)
        {
            return true;
        }
        let mut stack = doc.child_nodes(node_id);
        while let Some(cid) = stack.pop() {
            let Some(node) = doc.get(cid) else {
                continue;
            };
            if let NodeKind::Element(e) = &node.kind {
                if RUBY_ELEMS.iter().any(|tag| e.local_name() == *tag) {
                    return true;
                }
                stack.extend(doc.child_nodes(cid));
            }
        }
        false
    }

    /// R4043：inline 元素的 inline-level 后代树中是否含 `<br>`（强制换行）。
    ///
    /// collect_inline_items 的默认扁平化路径（`text_content`）只取文本，嵌套 inline 内的
    /// `<br>` 会被吞掉（换行丢失）。PHASEA_STORE_EXT 守卫收窄（R4043：inline 子含纯 inline
    /// 后代的容器也走 stored IFC）后该路径被更多页面触达（outline-004 `<div><span>xx<br>xx</span>`
    /// 回归实证），故含 `<br>` 的 inline 子须改走递归收集（递归内 `<br>` 直接子正常发
    /// `InlineItem::Br`），与 `inline_elem_has_nested_inline_block` 同门。
    pub fn inline_elem_has_nested_br(doc: &Document, inline_id: NodeId) -> bool {
        let mut stack = doc.child_nodes(inline_id);
        while let Some(cid) = stack.pop() {
            let Some(node) = doc.get(cid) else {
                continue;
            };
            match &node.kind {
                NodeKind::Element(e) if e.local_name() == "br" => return true,
                NodeKind::Element(_) => {
                    // 沿元素后代下探（block-level 后代由 R109 split 处理，此处仅诊断）
                    stack.extend(doc.child_nodes(cid));
                }
                _ => {}
            }
        }
        false
    }
}

// 行内条目收集方法（collect_inline_items）— 拆分到独立文件控制 mod.rs 体积
// （include! 模式 ≡ apps/browser/src/app.rs；零行为/可见性变更，同模块访问私有字段）
include!("collect_items.rs");

// 行盒分割方法（break_into_lines / break_items_into_lines）— 拆分到独立文件控制 mod.rs 体积
include!("break_lines.rs");

// text-wrap: balance 断点规划器（R5325）— 纯函数规划面，同 include! 模式并入本模块
include!("balance_breaks.rs");

impl InlineFormattingContext {
    /// 计算行尾「悬挂」空白的总宽度（CSS Text §3.1.4 phase II）。
    ///
    /// pre-wrap 下，行尾的保留空格应 *hang*——它仍被绘制，但在计算 text-align
    /// 对齐偏移时不计入行宽（这样 Right/Center/Justify 按可见内容对齐，空白
    /// 自然挂到行内容区右缘之外）。从末片段向前累加：
    /// - 纯空格片段（split_into_words preserve 模式下的独立 " "）→ 贡献整宽；
    /// - 混合片段以空格结尾 → 贡献尾部连续空格的 advance（近似），停止；
    /// - 片段不以空格结尾 → 停止。
    fn trailing_hang_width(&self, runs: &[TextFragment]) -> f32 {
        let mut total = 0.0;
        for frag in runs.iter().rev() {
            let chars: Vec<char> = frag.text.chars().collect();
            if chars.is_empty() {
                continue;
            }
            let trailing = chars.iter().rev().take_while(|&&c| c == ' ').count();
            if trailing == chars.len() {
                total += frag.width;
            } else if trailing > 0 {
                total += trailing as f32 * self.advance_of(' ', None, frag.font_size, frag.is_ahem);
                break;
            } else {
                break;
            }
        }
        total
    }

    /// R3836：容器级 RTL bidi-override 的行级 run 序反转（UAX #9 L2）。
    ///
    /// `break_items_into_lines` 已逐 run 反转字符（`BidiFragmentCursor::with_override`），
    /// 单个源 run 的词片段因此**已处视觉序**——不可再反转片段序（会二次反转，
    /// bidi-glyph-mirroring-001 paint 回归即此）。需要修复的是**源 run 之间**：
    /// 相邻 inline 元素（013 的 `<span>dnoceS</span> tsriF`）各自的片段组以逻辑序进入
    /// 行盒，整行须按源 run 组反转显示序。
    ///
    /// 算法（按 `node_id` 连续段分组）：
    /// 1. 每组记录 `gap_before`（组首片段 x − 前组末尾 x）与组占宽；
    /// 2. 反转**组序**（组内片段保持字符反转后的视觉序不动）；
    /// 3. 从行内容左缘重排 x。**间隙归属（R3838 修订）**：物理 margin 不换边
    ///    （CSS2.1 §8.3）——margin_left 留在组自身视觉左侧、margin_right 留在组自身
    ///    视觉右侧，跨组**镜像的是「组对间隙」**（折叠空格 advance + 前组 margin_right
    ///    与后组 margin_left 的剥离重组）。break 阶段把前组 margin_right 并入后组
    ///    lead_gap、后组 margin_left 留在自身 lead_gap，故镜像对的间隙 =
    ///    `lead_gap(R[j+1]) − margin_right(R[j]) + margin_left(R[j+1])`；末组（x 序
    ///    最后 = 逻辑首组）的 margin_right 保留为行尾（apply_text_alignment 的
    ///    tail_box 消费），中间组的 margin_right 在镜像对间隙中已剥离并显式重加。
    fn reverse_lines_for_rtl_override(&mut self) {
        // 预计算每行内容区左缘（float 排除后），作为反转重排的 cursor 起点。
        let line_areas: Vec<(f32, f32)> = self
            .lines
            .iter()
            .map(|line| self.effective_content_area(line.y, line.height))
            .collect();
        for (line, (area_left, _)) in self.lines.iter_mut().zip(line_areas) {
            if line.runs.len() < 2 {
                continue;
            }
            // 按连续相同 node_id 切组（源 run 边界 = inline 元素/文本节点边界）。
            let mut groups: Vec<(usize, usize)> = Vec::new();
            for (i, run) in line.runs.iter().enumerate() {
                let same_as_last = groups
                    .last()
                    .is_some_and(|&(start, _)| line.runs[start].node_id == run.node_id);
                if same_as_last {
                    groups.last_mut().unwrap().1 = i + 1;
                } else {
                    groups.push((i, i + 1));
                }
            }
            if groups.len() < 2 {
                continue;
            }
            // 组元数据：前导间隙 + 组内片段偏移（相对组首 x）。
            struct GroupLayout {
                gap_before: f32,
                offsets: Vec<f32>,
                margin_left: f32,
                margin_right: f32,
            }
            let mut metas: Vec<GroupLayout> = Vec::with_capacity(groups.len());
            let mut prev_end = area_left;
            for &(start, end) in &groups {
                let group_x = line.runs[start].x;
                metas.push(GroupLayout {
                    gap_before: group_x - prev_end,
                    offsets: line.runs[start..end].iter().map(|r| r.x - group_x).collect(),
                    // 组级 margin：取组内任一片段的字段（同组同源 inline 元素；文本组恒 0）。
                    margin_left: line.runs[start].margin_left,
                    margin_right: line.runs[start].margin_right,
                });
                prev_end = line.runs[end - 1].x + line.runs[end - 1].width;
            }
            // 反转组序（组内片段序不动），从行内容左缘重排 x。
            let n = groups.len();
            let mut reordered: Vec<TextFragment> = Vec::with_capacity(line.runs.len());
            let mut cursor = area_left;
            for j in 0..n {
                let gi = n - 1 - j; // 原组索引（反转序）
                let meta = &metas[gi];
                if j == 0 {
                    // 新行首组：前导间隙 = 0（原行首间隙 g0 镜像到行尾，随行尾组
                    // margin_right/tail 语义由对齐宽度自然吸收）。
                } else {
                    // 镜像对间隙：break 阶段 gap_before(G_i) = ws 折叠 advance +
                    // ml(G_i) + mr(G_{i-1}) 三者混合（margin_right 并入后组 lead_gap）。
                    // 镜像后物理边不换边（CSS2.1 §8.3）：ml(G_{i-1}) 留在其组视觉左
                    // 侧、ws 随组对镜像 ——
                    //   between(G_i→G_{i-1}) = gap_before(G_i) − ml(G_i) − mr(G_{i-1})
                    //                        + ml(G_{i-1})。
                    // 022 实证：60 − 0 − 40 + 0 = 20 ✓；013：20 − 0 − 0 + 40 = 60 ✓
                    // （ref 条带 First 与 dnoceS 间 60px）；三组 ml 案：10−10−0+0=0 ✓。
                    let prev_meta = &metas[gi + 1];
                    cursor += prev_meta.gap_before - prev_meta.margin_left - meta.margin_right + meta.margin_left;
                }
                for (run, offset) in line.runs[groups[gi].0..groups[gi].1].iter().zip(meta.offsets.iter()) {
                    let mut frag = run.clone();
                    frag.x = cursor + offset;
                    reordered.push(frag);
                }
                let last = &reordered[reordered.len() - 1];
                cursor = last.x + last.width;
                // 中间组的 margin_right 显式重加（break 阶段它曾并入后组 lead_gap，
                // 镜像对间隙中已剥离）；x 序末组（= 逻辑首组）的 margin_right 保留为
                // 片段字段，由 tail_box 计入对齐宽，不在此推进（防双计）。
                if j < n - 1 && meta.margin_right > 0.0 {
                    cursor += meta.margin_right;
                }
            }
            line.runs = reordered;
        }
    }

    /// R4213（CSS Text 4 #text-group-align-property）：行组盒测量。
    ///
    /// 组盒 = 全部行盒内容的包围盒 `(group_left, group_width)`（组宽 ≈ 行组
    /// min-content 宽 = 最宽行）。供 text-align 的组内对齐与行组定位共用——
    /// 对齐在未位移行上测量（text-align 前），定位在对齐后测量，二者稳定一致
    ///（组内对齐不改变组盒边界：最宽行 remaining=0 不动）。
    fn group_box(&self) -> (f32, f32) {
        let mut min_x = f32::MAX;
        let mut max_right = f32::MIN;
        for line in &self.lines {
            if line.runs.is_empty() {
                continue;
            }
            min_x = min_x.min(line.runs.iter().map(|r| r.x).fold(f32::MAX, f32::min));
            max_right = max_right.max(line.runs.iter().map(|r| r.x + r.width).fold(f32::MIN, f32::max));
        }
        if min_x > max_right {
            return (0.0, 0.0);
        }
        (min_x, max_right - min_x)
    }

    /// 根据当前 text_align 设置，调整每行中片段的 x 坐标。
    ///
    /// - Left: 不做调整（默认行为）。
    /// - Center: 整行居中于 container_width。
    /// - Right: 整行右对齐。
    /// - Justify: 非最后一行在单词间均匀分配剩余空间。
    ///
    /// R4213（CSS Text 4 #text-group-align-property）：`text-group-align` 非 none 时，
    /// 对齐参照系从容器行内轴改为**行组盒**（组宽 = 最宽行）——text-align 完成
    /// 组内对齐，组在容器中的整体位置由 [`Self::apply_text_group_alignment`] 随后处理。
    fn apply_text_alignment(&mut self) {
        if (self.text_align == TextAlign::Left && self.text_align_last.is_none()) || self.lines.is_empty() {
            return;
        }

        // R1338：pre-wrap 行尾保留空格 hang（default-on，kill-switch ZW_PREWRAP_HANG=0 关闭）。
        let hang_prewrap = self.preserve_whitespace && runtime_flags::prewrap_hang();

        // 预计算每行的有效内容区域（避免在 iter_mut 中借用 self）
        let line_areas: Vec<(f32, f32)> = self
            .lines
            .iter()
            .map(|line| self.effective_content_area(line.y, line.height))
            .collect();

        // R1338：预计算每行行尾悬挂空白宽度（pre-wrap），避免在 iter_mut 中借用 self。
        let hang_widths: Vec<f32> = if hang_prewrap {
            self.lines
                .iter()
                .map(|line| self.trailing_hang_width(&line.runs))
                .collect()
        } else {
            Vec::new()
        };

        // R4213：行组对齐时对齐参照 = 组盒（在未位移行上测量）。
        let group = (self.text_group_align != TextGroupAlign::None).then(|| self.group_box());

        let last_idx = self.lines.len() - 1;
        for (i, line) in self.lines.iter_mut().enumerate() {
            if line.runs.is_empty() {
                continue;
            }

            // 计算行内内容的总宽度（最后一个片段的右边界）
            // R1338：pre-wrap 扣除行尾悬挂空白，使对齐按可见内容计算。
            let raw_right = line.runs.last().map(|r| r.x + r.width).unwrap_or(0.0);
            // R3837：行尾 inline 盒的尾随 margin/padding 计入对齐宽度（CSS2.1 §8.3/§8.4
            // —— inline 布局按 margin box 推进，center/right 对齐对齐的是行的完整内容宽，
            // bidi-box-model-019/021/022/023/024：`text-align:right` + span margin-right:2em
            // 旧行为漏掉 40px → 行右移过头）。只在行尾片段上消费（中间片段的 margin/padding
            // 已含在后续片段 x 中）。
            let tail_box = line
                .runs
                .last()
                .map(|r| r.margin_right + r.padding_right)
                .unwrap_or(0.0);
            let hang = if hang_prewrap { hang_widths[i] } else { 0.0 };
            let content_width = (raw_right + tail_box - hang).max(0.0);

            // 使用预计算的有效可用宽度
            // R4213：行组对齐时以组盒为参照（组内对齐——每行 remaining 基于组宽）。
            let (left_offset, avail_width) = if let Some((group_left, group_width)) = group {
                (group_left, group_width)
            } else {
                line_areas[i]
            };
            let line_limit = left_offset + avail_width;
            let remaining = line_limit - content_width;

            // 确定本行使用的对齐方式
            // 最后一行：使用 text_align_last（如果设置了），否则 text-align: justify 回退到 Left
            let align = if i == last_idx {
                if let Some(tal) = self.text_align_last {
                    tal
                } else if self.text_align == TextAlign::Justify {
                    // justify 的最后一行默认回退到左对齐（标准行为）
                    TextAlign::Left
                } else {
                    self.text_align
                }
            } else {
                self.text_align
            };

            match align {
                TextAlign::Left => { /* 默认，无需调整 */ }
                TextAlign::Center => {
                    let offset = remaining / 2.0;
                    for run in &mut line.runs {
                        run.x += offset;
                    }
                }
                TextAlign::Right => {
                    let offset = remaining;
                    for run in &mut line.runs {
                        run.x += offset;
                    }
                }
                TextAlign::Justify => {
                    // 只在有 2 个及以上片段时才能分配空间
                    if line.runs.len() < 2 {
                        continue;
                    }
                    // 在片段之间均匀分配剩余空间
                    let gap_count = line.runs.len() - 1;
                    let extra_per_gap = remaining / gap_count as f32;
                    let mut accumulated = 0.0;
                    for j in 0..line.runs.len() {
                        line.runs[j].x += accumulated;
                        if j < gap_count {
                            accumulated += extra_per_gap;
                        }
                    }
                }
            }
        }
    }

    /// R4213（CSS Text 4 #text-group-align-property）：行组对齐。
    ///
    /// 将块内全部行盒视为一个「组」（组宽 = 最宽行的内容宽 ≈ 行组 min-content 宽），
    /// 在容器行内轴上按组对齐值整体位移。`text-align` 先行完成**组内**对齐
    ///（各行的行内分布），本 pass 只动组的整体位置。
    ///
    /// 组宽测量用位移后的行内容宽（left/right 对齐不改行宽；center 平移不改宽），
    /// 行的左边界取该行 runs 最小 x（bidi 反转后行首可能在右）。
    fn apply_text_group_alignment(&mut self) {
        if self.text_group_align == TextGroupAlign::None || self.lines.is_empty() {
            return;
        }
        // 组盒（对齐后测量——组内对齐不动组盒边界，与对齐前测量一致）。
        let (group_left, group_width) = self.group_box();
        if group_width <= 0.0 {
            return;
        }
        // 可用宽度 = 容器 content 宽（行区域基线；float 排斥下的精确 per-line 区域
        // 不参与组对齐——组对齐的参照是容器）。
        let avail = self.container_width;
        let offset = match self.text_group_align {
            TextGroupAlign::None => 0.0,
            TextGroupAlign::Left => 0.0 - group_left,
            TextGroupAlign::Right => (avail - group_width) - group_left,
            TextGroupAlign::Center => ((avail - group_width) / 2.0) - group_left,
            // Start/End 在 inline_finalization 装配期已按 direction 解析为 Left/Right。
            TextGroupAlign::Start | TextGroupAlign::End => 0.0,
        };
        if offset == 0.0 {
            return;
        }
        for line in &mut self.lines {
            for run in &mut line.runs {
                run.x += offset;
            }
        }
    }

    /// 对 plaintext 最终行应用段落方向，并按需解析默认 start 对齐。
    fn apply_plaintext_direction(&mut self, directions: &HashMap<NodeId, bool>) {
        // https://drafts.csswg.org/css-writing-modes-3/#valdef-unicode-bidi-plaintext
        let line_areas: Vec<(f32, f32)> = self
            .lines
            .iter()
            .map(|line| self.effective_content_area(line.y, line.height))
            .collect();
        for (line, (left, width)) in self.lines.iter_mut().zip(line_areas) {
            let mut index = 0;
            while index < line.runs.len() {
                let node_id = line.runs[index].node_id;
                let Some(&rtl) = directions.get(&node_id) else {
                    index += 1;
                    continue;
                };
                let mut end = index + 1;
                while end < line.runs.len() && line.runs[end].node_id == node_id {
                    end += 1;
                }
                let logical_text = plaintext_logical_text(&line.runs[index..end]);
                let mut cursor = BidiFragmentCursor::with_direction(&logical_text, rtl, true);
                let visual = cursor.visual_text().to_string();
                let mut merged = line.runs[index].clone();
                merged.width = line.runs[end - 1].x + line.runs[end - 1].width - line.runs[index].x;
                merged.margin_right = line.runs[end - 1].margin_right;
                merged.source = cursor.take_source(&visual);
                merged.text = visual;
                line.runs.splice(index..end, [merged]);
                index += 1;
            }

            if !self.plaintext_auto_align
                || !line
                    .runs
                    .first()
                    .and_then(|run| directions.get(&run.node_id))
                    .copied()
                    .unwrap_or(false)
            {
                continue;
            }
            let right = line.runs.last().map_or(left, |run| run.x + run.width);
            let offset = left + width - right;
            for run in &mut line.runs {
                run.x += offset;
            }
            // FIXME: reorder plaintext spanning multiple differently styled inline owners as one UBA line.
        }
    }

    /// 垂直书写模式的行内布局 — 字符沿 y 轴向下推进，"列"沿 x 轴排列。
    ///
    /// 与水平模式的对应关系：
    /// - 水平模式的 `x` 推进 → 垂直模式的 `y` 推进（字符向下排列）
    /// - 水平模式的换行增加 `y` → 垂直模式的换列增加 `x`（新列向右）
    /// - 水平模式的 `container_width` 限制行宽 → 垂直模式的 `container_width` 限制列高
    /// - 片段的 `width`（水平跨度）→ 片段的 `height`（垂直跨度）
    /// - 片段的 `height`（line-height，行高）→ 片段的 `width`（列宽）
    fn break_items_into_columns(&mut self, items: Vec<InlineItem>) {
        // 垂直模式下 container_width 表示内容可向下推进的最大高度
        let max_depth = self.container_width;
        let _default_line_height = 20.0_f32;

        // 当前列的状态
        let mut current_column = LineBox {
            y: 0.0,
            height: 0.0,
            runs: Vec::new(),
            baseline_y: 0.0,
            ascent: 0.0,
            descent: 0.0,
        };
        // 当前深度（字符沿 y 向下推进的位置）
        let mut current_depth = self.text_indent;

        let mut item_index = 0;
        while item_index < items.len() {
            match &items[item_index] {
                InlineItem::Text(_) => {
                    let group_end = vertical_text_group_end(&items, item_index);
                    let runs = items[item_index..group_end]
                        .iter()
                        .map(|item| match item {
                            InlineItem::Text(run) => run,
                            _ => unreachable!("vertical text group contains only text runs"),
                        })
                        .collect::<Vec<_>>();
                    self.emit_vertical_text_runs(&runs, max_depth, &mut current_column, &mut current_depth);
                    item_index = group_end;
                    continue;
                }
                InlineItem::InlineBlock(box_info) => {
                    // 垂直模式下 inline-block 的 height 变为向下推进量，width 变为列宽
                    let box_depth = box_info.height;
                    let box_col_width = box_info.width;

                    if !self.no_wrap && current_depth + box_depth > max_depth && !current_column.runs.is_empty() {
                        self.lines.push(current_column);
                        current_column = LineBox {
                            y: 0.0,
                            height: 0.0,
                            runs: Vec::new(),
                            baseline_y: 0.0,
                            ascent: 0.0,
                            descent: 0.0,
                        };
                        current_depth = 0.0;
                    }

                    // R5467 缺陷 2¹¹：行内轴（物理 Y）margin 接通——leading
                    // margin_top 计入 fragment y、margin 字段随项值落盘（extent
                    // 读 y+h+margin_bottom 消费 trailing）；旧径 fragment y=游标、
                    // 字段硬编码 0.0（挂账原话），深度游标 advance 早已计 margin。
                    // 断列 fit 门（box_depth vs max_depth）margin-box 口径 FIXME。
                    let frag_leading_margin = if runtime_flags::orthog_frag_margin() {
                        box_info.margin_top
                    } else {
                        0.0
                    };
                    let frag_trailing_margin = if runtime_flags::orthog_frag_margin() {
                        box_info.margin_bottom
                    } else {
                        0.0
                    };
                    current_column.runs.push(TextFragment {
                        ws_override: None,
                        ruby_rt_ascent: 0.0,
                        glyph_ascent: 0.0,
                        glyph_descent: 0.0,
                        x: 0.0,
                        y: current_depth + frag_leading_margin,
                        width: box_col_width,
                        height: box_depth,
                        text: String::new(),
                        source: None,
                        node_id: box_info.node_id,
                        font_size: 0.0,
                        vertical_align: box_info.vertical_align.clone(),
                        is_ahem: false,
                        letter_spacing: 0.0,
                        margin_left: 0.0,
                        margin_right: 0.0,
                        padding_left: 0.0,
                        padding_right: 0.0,
                        margin_top: frag_leading_margin,
                        margin_bottom: frag_trailing_margin,
                        baseline: box_info.baseline,
                        anchored_baseline_y: 0.0,
                    });

                    // 垂直模式：margin_top/bottom 沿 inline（depth）方向推进，
                    // margin_left/right 沿 block（列宽）方向计入列宽。
                    current_depth += box_depth + box_info.margin_top + box_info.margin_bottom;
                    current_column.height = current_column
                        .height
                        .max(box_col_width + box_info.margin_left + box_info.margin_right);
                }
                InlineItem::Br | InlineItem::BlockBreak | InlineItem::FloatAnchor(_) => {
                    self.lines.push(current_column);
                    current_column = LineBox {
                        y: 0.0,
                        height: 0.0,
                        runs: Vec::new(),
                        baseline_y: 0.0,
                        ascent: 0.0,
                        descent: 0.0,
                    };
                    current_depth = 0.0;
                }
                // R5166：vertical 模式 collect 期不发 OofAnchor（OOF 跳过仅 horizontal，
                // collect_items 镜像臂），此臂为穷尽性兜底。
                InlineItem::OofAnchor(_) => {}
            }
            item_index += 1;
        }

        // 添加最后一列（非空时）
        if !current_column.runs.is_empty() {
            self.lines.push(current_column);
        }

        // R4469：行盒块轴基线装配（central baseline 主导，css-writing-modes-3 §4.2）——
        // 水平行盒基线算法的轴转置：每 run 的 (ascent, descent) 在块轴上计，行 ascent =
        // max(子 ascent)，行 extent = max(ascent) + max(descent)，各 run 块轴位 = 行基线
        // ± 自身 ascent。run 基线：文本 run = 盒中心（width/2）；原子 run 查
        // vertical_central_baselines（inline-table 首行 / inline-block 末行盒规则），miss
        // 回退盒中心。旧行为 = 全员贴列起（列 x），为 R4468 后 alignment 带残差主源。
        // 单一 extent 列（纯文本/单原子）数值等价旧列宽（零回归面）。
        for col in &mut self.lines {
            let mut max_ascent = 0.0_f32;
            let mut max_descent = 0.0_f32;
            for run in &col.runs {
                let a = run_ascent_on_block_axis(run, &self.vertical_central_baselines);
                max_ascent = max_ascent.max(a);
                max_descent = max_descent.max(run.width - a);
            }
            if max_ascent + max_descent > col.height {
                col.height = max_ascent + max_descent;
            }
            col.ascent = max_ascent;
            col.descent = max_descent;
        }

        // R5503（css-writing-modes-3 §2 direction + css-logical 语义）：竖排 rtl 行内轴
        // 推进——基方向 rtl 时行内起点 = 行内终点缘（列底），整行 item 序反转（原子盒
        // 与文本 run 同为反转单元；run/segment 内字形序不变，even run visual=logical，
        // R5502 chromium oracle P1-P8 实证）。装配后逐列做行内轴镜像
        // `y' = c − y − h`：vec 保持 DOM 序，反转隐含在镜像里（与水平臂
        // `mirror_reverse_fragment_xs` 轴转置同构）；gap/margin 几何随镜像翻转，item
        // 自身 inline-end 侧保持不变。镜像常数 c = max(container_width + s, depth_end)
        // （container_width 竖排 = 行内可用深度 content_height，R1099）：definite 深度
        // 富余 → 内容锚定行内终点缘（每列独立底锚，P8 多列实证）；溢出 clamp 到
        // depth_end → 纯列内反转恒无负 y。s = 列末 fragment 尾空格 advance——R4433
        // 行尾空格悬挂语义：锚定缘 = 可见字形缘，空格悬到缘外（P8 字形贴底缘实测）。
        // auto 竖排 sizing 为 R1099/R1052 同族既有债务域，本臂不外溢（镜像无负 y）。
        // 旗标链：para_base_rtl 已含 ZW_PARA_BIDI_BOX_LEVEL（=0 双臂回退旧世界，R3858）。
        if self.para_base_rtl {
            // 尾空格 advance 需 `&self` 度量（advance_of），先于 `&mut` 镜像遍历逐列
            // 取出，避 E0502。
            let hangs: Vec<f32> = self
                .lines
                .iter()
                .map(|col| {
                    col.runs
                        .last()
                        .filter(|r| r.text.ends_with(' '))
                        .map_or(0.0, |r| self.advance_of(' ', None, r.font_size, r.is_ahem))
                })
                .collect();
            for (col, hang_space) in self.lines.iter_mut().zip(hangs) {
                let depth_end = col.runs.iter().map(|r| r.y + r.height).fold(0.0_f32, f32::max);
                // rk503c5 刀⑤（css-writing-modes-3 §7.1 + R5503 镜像 INFINITY 域收口）：
                // 无约束测量 pass（shrink-to-fit/intrinsic，R5994 豁免注释同源——float
                // 域 R4459/R5467 remeasure 链无 rtl 豁免）container_width = INFINITY，
                // 镜像 y' = c − y − h 产 inf 片段 → 盒高 inf−inf = NaN（float 竖排
                // rtl 任意非空文本高 NaN 实证；vrl/vlr rtl 双变体同染）。非有限深度
                // 钳 c = depth_end（纯列内反转、extent 保真零漂移）；有限域公式不变。
                let c = if self.container_width.is_finite() {
                    (self.container_width + hang_space).max(depth_end)
                } else {
                    depth_end
                };
                for run in &mut col.runs {
                    run.y = c - run.y - run.height;
                }
            }
        }

        // 计算每列的 x 坐标（沿 x 轴排列）
        // 垂直模式中 LineBox.y 表示 x 坐标，LineBox.height 表示列宽
        if self.vertical_rtl {
            // vertical-rl：第一列在右侧，后续列向左排列。
            // ★ R1122：从 block 轴 extent（content_width）开始递减，**非 container_width**。
            // container_width 在 vertical = content_height（inline 深度/y 轴），用它当 block 右端
            // 致单列 col 落到 x=container_width-col_w（caption 784-50=734），paint off-screen，
            // caption-side-vrl 文本完全不绘制（R1120）。block_extent 是真实 block 轴（x）跨度，
            // caption content_width=50 → col 0 → paint content_x+0 正确。
            let mut x = self.block_extent; // 从 block 轴右端开始
            // R4440 临时探针（ZW_DEBUG_GLYPHS=1）：vrl 堆叠输入。
            if glyph_probe_enabled() {
                eprintln!(
                    "[vstack] block_extent={:.1} lines={} heights={:?}",
                    self.block_extent,
                    self.lines.len(),
                    self.lines.iter().map(|l| l.height).collect::<Vec<_>>()
                );
            }
            for col in &mut self.lines {
                x -= col.height; // col.height 在垂直模式表示列宽
                col.y = x;

                // R4469：块轴基线装配——行基线 = 列 block-start 边（右缘）− 行 ascent；
                // run 块轴位（物理 x）= 行基线 + 自身 ascent − 自身 extent。
                let line_baseline = col.y + col.height - col.ascent;
                for run in &mut col.runs {
                    let ascent = run_ascent_on_block_axis(run, &self.vertical_central_baselines);
                    run.x = line_baseline + ascent - run.width;
                }
            }
        } else {
            // vertical-lr 或默认：列从左到右排列
            let mut x = 0.0;
            for col in &mut self.lines {
                col.y = x;
                x += col.height; // col.height 在垂直模式表示列宽

                // R4469：块轴基线装配（vlr 镜像）——行基线 = 列 block-start 边（左缘）+
                // 行 ascent；run 物理 x = 行基线 − 自身 ascent。
                let line_baseline = col.y + col.ascent;
                for run in &mut col.runs {
                    let ascent = run_ascent_on_block_axis(run, &self.vertical_central_baselines);
                    run.x = line_baseline - ascent;
                }
            }
        }

        // 垂直模式下不应用水平文本对齐和 vertical-align
    }

    /// Refreshes ordinary inline-block heights after their nested layout finalization.
    ///
    /// This is intentionally fail-closed: it only accepts horizontal baseline-aligned
    /// lines whose widths and line heights remain unchanged, so line breaking and float
    /// exclusion geometry stay valid.
    pub(crate) fn refresh_reused_inline_block_metrics(
        &mut self,
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        sizes: &HashMap<NodeId, (f32, f32)>,
    ) -> bool {
        if self.vertical || sizes.is_empty() {
            return false;
        }

        let mut matched = 0usize;
        for line in &self.lines {
            if !line
                .runs
                .iter()
                .all(|run| matches!(run.vertical_align, VerticalAlignValue::Baseline))
            {
                return false;
            }
            for run in &line.runs {
                // 只校验宽（尺寸一致性）；高度允许更新（子盒自身 remeasure 后 refinements
                // 在下方 update 段回写，R4380 起不再因 final 高小于 run 高而拒绝）。
                let Some(&(width, _)) = sizes.get(&run.node_id) else {
                    continue;
                };
                let Some(style) = styles.get(&run.node_id) else {
                    return false;
                };
                if run.font_size != 0.0
                    || !matches!(style.display, DisplayValue::InlineBlock)
                    || (run.width - width).abs() > 0.01
                {
                    return false;
                }
                matched += 1;
            }
        }
        if matched != sizes.len() {
            return false;
        }

        for line in &mut self.lines {
            for run in &mut line.runs {
                let Some(&(_, height)) = sizes.get(&run.node_id) else {
                    continue;
                };
                let style = &styles[&run.node_id];
                let no_line_boxes = doc.first_child(run.node_id).is_none();
                let clips = !matches!(style.overflow_x, OverflowValue::Visible)
                    || !matches!(style.overflow_y, OverflowValue::Visible);
                run.height = height;
                run.baseline = if no_line_boxes || clips {
                    height + Self::resolve_inline_margin(&style.margin_bottom, style)
                } else if let Some(&b) = self.baseline_overrides.get(&run.node_id) {
                    // R4380（CSS2 §10.8.1）：探针写入的 inline-block 最后行盒基线
                    // 优先于底边回退——刷新高度不得把基线对齐打回底边对齐。
                    b
                } else {
                    height
                };
                line.height = line.height.max(
                    height
                        + Self::resolve_inline_margin(&style.margin_top, style)
                        + Self::resolve_inline_margin(&style.margin_bottom, style),
                );
            }
        }
        let mut line_y = 0.0;
        for line in &mut self.lines {
            line.y = line_y;
            line_y += line.height;
        }
        self.apply_vertical_alignment();
        true
    }

    /// R5261：定位复用的**免刷新**校验（[`Self::refresh_reused_inline_block_metrics`]
    /// 的只读臂）——全 baseline 门会把 va≠baseline 的原子 run（img-swatch 条带表
    /// `img{vertical-align:bottom}`，css/CSS2/tables border-conflict-element-001d/001e）
    /// 整体拒之门外，定位同步缺席，原子子盒滞留 taffy 块堆叠位（竖条）。
    /// 本校验不改任何几何：逐 run 复核 IFC 存储位形与最终盒**宽高一致**（原子 run
    /// font_size==0、宽高差 ≤0.01、逐子 matched 对账）。一致时几何即终态——IFC 布局期
    /// `apply_vertical_alignment` 已施加 va 偏移（CSS2 §10.8.1 行内对齐），定位同步
    /// 直接消费存储行位，无需刷新重算。宽或高任一变化即 bail（刷新臂允许高更新后
    /// 重对齐，本只读臂无该补偿，不得消费过期行位——css-sizing aspect-ratio
    /// replaced-element-010 假回归实证）。
    pub(crate) fn reuse_positions_valid_without_refresh(&self, sizes: &HashMap<NodeId, (f32, f32)>) -> bool {
        if self.vertical || sizes.is_empty() {
            return false;
        }
        let mut matched = 0usize;
        for line in &self.lines {
            for run in &line.runs {
                // 宽高双轴一致（宽口径与刷新臂逐字节同源，高轴收紧为相等）；非 sizes
                // 键 run（文本）跳过——其几何不依赖本复用面。
                let Some(&(width, height)) = sizes.get(&run.node_id) else {
                    continue;
                };
                if run.font_size != 0.0 || (run.width - width).abs() > 0.01 || (run.height - height).abs() > 0.01 {
                    return false;
                }
                matched += 1;
            }
        }
        matched == sizes.len()
    }

    /// g50：`<length-percentage>` 抬升量解析（CSS 2.1 visudet propdef
    /// <https://www.w3.org/TR/CSS2/visudet.html#propdef-vertical-align>）——
    /// percentage 相对本元素 line-height；其余交 `resolve_length`（em/ch 按本
    /// run font-size；vw/vh 与本文件 line-height 既有 None-None 口径一致，
    /// FIXME(viewport)：inline 布局无视口上下文）。
    fn va_length_shift(lv: &LengthValue, font_size: f32, line_height: f32) -> f32 {
        match lv {
            LengthValue::Percentage(p) => (p / 100.0) as f32 * line_height,
            _ => zero_style_system::computed::resolve_length(lv, font_size as f64, None, None) as f32,
        }
    }

    /// 根据每个片段的 vertical-align 值，计算其在行盒内的 y 偏移量。
    ///
    /// 对齐规则（基于行盒高度 line_height 和片段高度 fragment_height）：
    ///
    /// - **baseline** — 片段底部对齐行盒基线。基线位置 = line_height × 0.8（近似）。
    ///   y = baseline_y - fragment_height
    /// - **top** — 片段顶部紧贴行盒顶部。y = 0.0
    /// - **middle** — 片段垂直居中于行盒。y = (line_height - fragment_height) / 2
    /// - **bottom** — 片段底部紧贴行盒底部。y = line_height - fragment_height
    /// - **text-top** — 与 top 行为一致（简化：按字体度量等同于 top）。
    /// - **text-bottom** — 与 bottom 行为一致（简化）。
    /// - **sub** — 基线向下偏移 font_size × 0.3。
    /// - **super** — 基线向上偏移 font_size × 0.3。
    fn apply_vertical_alignment(&mut self) {
        // R5298：逐行记录容器 strut descent 侧对行盒高度的**归因抬升**（仅本修复自身
        // 贡献的增量），循环结束后按累计增量下移后续行顶。legacy 高度变化（under_need /
        // R822 extend）从不传播到行顶 y——corpus 按此校准（c44-ln-box-003 / ruby-align-001
        // 判例），平移若混入会整体错位。
        let mut r5298_lifts: Vec<f32> = Vec::with_capacity(self.lines.len());
        // R5317：va:text-* 行盒扩展净抬升（顶+底扩展和）——供行顶平移重堆（r5298 同款）。
        let mut va_lifts: Vec<f32> = Vec::with_capacity(self.lines.len());
        for line in &mut self.lines {
            let line_height = line.height;

            // CSS 2.1 §10.8.1: 行盒基线由所有 baseline 对齐的 inline 级盒的 ascent 最大值决定。
            // - 文本运行：ascent ≈ font_size（字体 ascent 的近似）
            // - inline-block：baseline 在底部边缘，ascent = height
            // - strut 由块容器自身的 font-size 决定（而非行盒实测高度）
            //
            // strut ascent 的来源按行内是否有文本区分：
            // - 文本行：沿用 line_height*0.8（line_height 来自文本 line-height，含 leading，
            //   近似 leading 对半分布的基线位置）。
            // - 仅原子行内盒的行（如 inline-flex 容器被块级化后独占一行）：strut 基于容器
            //   font-size。否则 line_height 被高大的原子盒撑高，strut ascent 被错误放大，
            //   把合成 baseline 偏低的原子盒压到行盒下方，与同容器其它盒错位。
            let strut_ascent = if line.runs.iter().any(|r| r.font_size > 0.0) {
                // R800/R990：strut baseline = half-leading + ascent（CSS §10.8.1）。原 line_height*0.8
                // 随 line-height 线性增长过快（line-height 1.5→1.2em baseline，chromium ~1.05em），
                // 致文本基线偏低累积（welcome ~17% 主因之一）。正确：half-leading=(line_height-em)/2，
                // baseline = half-leading + ascent（em≈font_size）。
                //
                // R990：ascent ratio 按 is_ahem 区分——Ahem=0.8（精确，upem 1000/ascent 800）；
                // 非-Ahem 真实字体（system-ui/DejaVuSans）ascent≈0.928（R885 FontMetricProvider
                // 实测）。旧 0.8 对非-Ahem 偏低致行盒偏矮、基线偏低。is_ahem_font 在 layout
                // 由 style.font_family 定、在 paint 由 is_ahem_overrides 定，两侧一致（不受
                // paint Path B 空 styles 影响，区别于 R889/R890 provider 单点 no-op）。
                let dominant_run = line.runs.iter().filter(|r| r.font_size > 0.0).max_by(|a, b| {
                    a.font_size
                        .partial_cmp(&b.font_size)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                let (dominant_fs, dominant_is_ahem, dominant_node) = dominant_run
                    .map(|r| (r.font_size, r.is_ahem, r.node_id))
                    .unwrap_or((0.0, false, NodeId::default()));
                let strut_glyph_ascent = line
                    .runs
                    .iter()
                    .filter(|r| r.font_size > 0.0 && r.glyph_ascent > 0.0 && (r.font_size - dominant_fs).abs() <= 0.01)
                    .map(|r| r.glyph_ascent)
                    .fold(0.0_f32, f32::max);
                // R1004：优先取 ascent_ratio_overrides 真实 per-font ratio（dormant，
                // 空 map 回退 R990 常数）。用自由函数 + 字段访问绕开 &mut self.lines 借用冲突。
                let dominant_ratio = ascent_ratio_lookup(&self.ascent_ratio_overrides, dominant_node, dominant_is_ahem);
                // R4380（CSS2 §10.8.1 strut）：strut 的 half-leading 用 **strut 字体自身
                // 的行高**（行内文本 run 的 line-height max），而非已终算的行盒高。
                // R4374 glyph verticals / 原子盒高度会把 line.height 撑到大于 strut 字体
                // 行高，旧式 `(line_height − fs)/2 + ascent` 把 strut ascent 随之放大、
                // 基线下移（content-height-004：同 strut 字体的四个 inline-block 内部行
                // 基线 53.6/62.1/63.7 发散，chromium 全部 = strut ascent 52.4）。无文本
                // run（height 全 0）回退旧行高——原子盒行行为不变。
                let strut_lh = line
                    .runs
                    .iter()
                    .filter(|r| r.font_size > 0.0)
                    .map(|r| r.height)
                    .fold(0.0f32, f32::max);
                let strut_lh = if strut_lh > 0.0 { strut_lh } else { line_height };
                // R5087（CSS2 §10.8.1 leading）：half-leading 允许为负——line-height <
                // 字体 content 高（A+D ≈ fs 近似）时 half-leading = (strut_lh − fs)/2 < 0，
                // strut 基线越出行盒顶（字形上溢 = bleed，chromium 同）。旧 `.max(0.0)`
                // 钳制把基线钉在字形 ascent 处，紧 line-height（headings 常态）与
                // line-height:0 案（driving: line-height-bleed-001/002）字形整体下坠
                // |half-leading|。kill-switch ZW_STRUT_NEG_LEADING=0 恢复钳制。
                let strut_half_leading = if runtime_flags::strut_neg_leading() {
                    (strut_lh - dominant_fs) / 2.0
                } else {
                    ((strut_lh - dominant_fs) / 2.0).max(0.0)
                };
                if let Some(ga) = dominant_run
                    .filter(|r| (r.height - strut_lh).abs() <= 0.5)
                    .and_then(|_| (strut_glyph_ascent > 0.0).then_some(strut_glyph_ascent))
                {
                    ga
                } else {
                    strut_half_leading + dominant_fs * dominant_ratio
                }
            } else {
                self.container_font_size * 0.8
            };
            // R5298（CSS2 §10.8.1 strut）：容器 strut 参与行盒——strut 是块容器字体的
            // 假想零宽盒，ascent 由容器自身 font/line-height 决定，与本行 run 无关。
            // 纯小行高 run 行（c42-ibx-ht-000 的 em `font:1em/1` 独占行，run lh 10 <
            // 容器 12）旧近似（本行 run 的 line-height/fs max）令 strut 蒸发：行盒缩至
            // 10、基线 8，行距 11 vs chromium 12。**胜出才接管**：仅当容器 strut ascent
            // 严格大于 legacy 近似时替换；否则（含相等）完全走旧行为（返回 None）。legacy
            // 近似会「骑」本行最高 run（含 va-shifted 等不入 ascent 环的 run），corpus 已
            // 按其校准（c44-ln-box-003 / text-overflow-026 判例），容器
            // strut 只托底、绝不贬基/混搭抬升。未捕获（paint Path B 空 styles）、已塌
            // 0 高的行（裸空 inline / 纯可折叠空白行，§10.8.1 行盒移除语义，WPT
            // empty-inline-001 判例），或**全部 text run line-height 为 0** 的行不接管
            // ——行内内容显式压制行盒，legacy 兜底（strut_lh=0 → 行高）已按 corpus 校准
            //（ruby-align-001：ruby 结构自建格式化上下文，anon 容器样式继承自 body 而非
            // ruby，捕获的 48 不属于该内部行的 strut 语义，接管反而偏离 REF）。
            // R5394（CSS2 §10.8.1 strut）：**纯原子行内盒行**（img/inline-block 独占行，
            // 无文本 run）同样有 strut——strut 是块容器每行必参与的假想盒（§10.8.1），
            // chromium line-height:140px 容器内 100px va:bottom 原子盒行盒 = 140（margin-collapse-clear-014
            // ref 判例），旧 gate 仅文本行走 R5298 接管、原子行缩至原子盒高。门扩到
            // 纯原子行：container_strut_line_height > 0（line-height:0 容器仍归 R5303
            // 负 leading 臂）、行盒未塌 0、且容器 strut ascent 严格胜出 legacy seed
            //（同 R5298「胜出才接管」纪律）；行盒下限由既有 strut descent 围合臂
            //（下方 R5298 floor）生长，va:bottom 原子盒随扩展后行底落位。
            let line_has_text_run = line.runs.iter().any(|r| r.font_size > 0.0 && r.height > 0.0);
            let line_is_atomic_only = !line.runs.iter().any(|r| r.font_size > 0.0);
            let (strut_ascent, r5298_strut_descent) = if (line_has_text_run || line_is_atomic_only)
                && self.container_strut_line_height > 0.0
                && line.height > 0.0
            {
                let strut_fs = self.container_font_size;
                let strut_ratio = ascent_ratio_lookup(
                    &self.ascent_ratio_overrides,
                    self.container_node_id.unwrap_or_default(),
                    self.container_strut_is_ahem,
                );
                let strut_half_leading = if runtime_flags::strut_neg_leading() {
                    (self.container_strut_line_height - strut_fs) / 2.0
                } else {
                    ((self.container_strut_line_height - strut_fs) / 2.0).max(0.0)
                };
                let container_strut_ascent = strut_half_leading + strut_fs * strut_ratio;
                if container_strut_ascent > strut_ascent {
                    (
                        container_strut_ascent,
                        Some(self.container_strut_line_height - container_strut_ascent),
                    )
                } else {
                    (strut_ascent, None)
                }
            } else if self.container_strut_lh_zero
                && runtime_flags::strut_neg_leading()
                && !line.runs.iter().any(|r| r.font_size > 0.0)
                && line.height > 0.0
            {
                // R5303（CSS2 §10.8.1 strut）：line-height:0 容器的**仅原子行内盒行**
                // ——strut 盒 0 高、悬于字体中线：A = −fs/2 + ratio·fs（Ahem 0.3fs，
                // line-height-127：10em/1 表内 .test{line-height:0} 独嵌 1px img，
                // 行盒 48 而非 1）。旧 legacy 兜底（container_fs*0.8）按正 leading
                // 校准、此处系统性偏大（128 vs 48），且行盒高度从不生长（h 恒 =
                // run 高和）——红 td 整片露出。文本行不受此臂影响（R5087 负
                // half-leading 已按 bleed 判例校准、行高不生长属既有口径）；塌 0 高
                // 行（§10.8.1 行盒移除）仍跳过。**替换**而非托底——legacy 0.8fs 在
                // 本域不是「保守下界」而是错值。Path B 空 styles 未捕获
                //（container_strut_lh_zero=false）恒不触发，布局/绘制同口径。
                let strut_fs = self.container_font_size;
                let strut_ratio = ascent_ratio_lookup(
                    &self.ascent_ratio_overrides,
                    self.container_node_id.unwrap_or_default(),
                    self.container_strut_is_ahem,
                );
                let strut_half_leading = (self.container_strut_line_height - strut_fs) / 2.0;
                let container_strut_ascent = strut_half_leading + strut_fs * strut_ratio;
                (
                    container_strut_ascent,
                    Some(self.container_strut_line_height - container_strut_ascent),
                )
            } else {
                (strut_ascent, None)
            };
            // R4362 临时诊断同款：ZW_DEBUG_IFC=1 逐行 dump strut/行盒度量（line-height:0
            // 原子行取证，line-height-127）。
            if std::env::var("ZW_DEBUG_IFC").as_deref() == Ok("1") {
                eprintln!(
                    "[ifc-va] h={} runs={} fs={:?} strut_lh={} strut_ascent={} r5298_d={:?}",
                    line_height,
                    line.runs.len(),
                    line.runs
                        .iter()
                        .map(|r| (r.font_size, r.height, r.baseline))
                        .collect::<Vec<_>>(),
                    self.container_strut_line_height,
                    strut_ascent,
                    r5298_strut_descent,
                );
            }
            let mut max_ascent = strut_ascent;
            // R4374：回退链垂直度量 max descent——行内任一 run 的实际使用字体
            // descent 大于行盒 descent 时行盒向下扩（chromium CSS2 §10.8.1 各 inline
            // box 度量 max 语义；gate 关闭恒 0 = 旧行为）。
            let mut max_glyph_descent = 0.0_f32;
            // R4413：under rt（ruby-position:under，符号负值）要求的基线下方堆叠量。
            let mut under_need = 0.0_f32;
            for run in &line.runs {
                if matches!(
                    run.vertical_align,
                    VerticalAlignValue::Baseline | VerticalAlignValue::Sub | VerticalAlignValue::Super
                ) {
                    if run.font_size > 0.0 {
                        // 文本运行：ascent = font_size × 字体真实 ascent ratio（R990：Ahem 0.8 / 非-Ahem 0.928；
                        // R1004：优先取 ascent_ratio_overrides 真实 per-font ratio，空 map 回退 R990 常数）。
                        let run_ratio = ascent_ratio_lookup(&self.ascent_ratio_overrides, run.node_id, run.is_ahem);
                        // R4359（css-ruby-1）：ruby 注音行高叠加——rt（0.5em）行盒位于 base
                        // 行盒上方，行盒 ascent = base ascent + rt 行高（行距 35 = 23.3 + 11.7
                        // chromium 实证）；base 基线随行顶下移，rt overlay（base 基线 − 1em）
                        // 落位自动正确。
                        // R4362 临时诊断：ruby rt ascent 行定位追踪（ZW_DEBUG_IFC=1）。
                        if run.ruby_rt_ascent > 0.0 && std::env::var("ZW_DEBUG_IFC").as_deref() == Ok("1") {
                            eprintln!(
                                "[ifc-ruby-ascent] node={:?} fs={} ratio={} rt_ascent={} max_ascent={}",
                                run.node_id, run.font_size, run_ratio, run.ruby_rt_ascent, max_ascent
                            );
                        }
                        // R4412：符号语义分向——正（over）叠 ascent（行顶上扩），负
                        //（under）扩 descent 侧（基线下方）；base ascent 恒参与。
                        // R5087（CSS2 §10.8.1）：每个 inline box 的 ascent 参与 = **含自身
                        // half-leading**——(run 行高 − fs)/2 + ascent 度量（A+D≈fs 近似同
                        // strut 口径）。line-height < content 高时 half-leading 为负、字形
                        // 越出行盒顶（bleed-001/002 driving）；旧行为只对 tallest run 经
                        // strut 施加 leading、其余 run 裸 ascent 参与 → 紧 line-height 行
                        // 基线被裸 ascent 托底、字形整体下坠。kill-switch 同 strut 臂。
                        let run_half_leading = if runtime_flags::strut_neg_leading() {
                            (run.height - run.font_size) / 2.0
                        } else {
                            0.0
                        };
                        // 回退链真实字形度量（CSS2 §10.8.1）：glyph_ascent 已含
                        // 该 run 的 half-leading + 字体真实 ascent（A+D 参与，非 em
                        // 近似），有真值时优先于通用比例回退；空 run 复用同字号同
                        // 行高非空 run 的度量，避免纯空 TextRun 把基线按旧比例抬高。
                        // <https://www.w3.org/TR/CSS22/visudet.html#line-height>
                        let real_ascent = if run.glyph_ascent > 0.0 {
                            Some(run.glyph_ascent)
                        } else if run.text.is_empty() {
                            let peer = line
                                .runs
                                .iter()
                                .filter(|other| {
                                    !other.text.is_empty()
                                        && other.glyph_ascent > 0.0
                                        && (other.font_size - run.font_size).abs() <= 0.01
                                        && (other.height - run.height).abs() <= 0.5
                                })
                                .map(|other| other.glyph_ascent)
                                .fold(0.0_f32, f32::max);
                            (peer > 0.0).then_some(peer)
                        } else {
                            None
                        };
                        let run_leaded_ascent = real_ascent.unwrap_or(run_half_leading + run.font_size * run_ratio);
                        max_ascent = max_ascent
                            .max(run_leaded_ascent + run.ruby_rt_ascent.max(0.0))
                            .max(run_leaded_ascent);
                        if run.ruby_rt_ascent < 0.0 {
                            max_glyph_descent = max_glyph_descent.max(-run.ruby_rt_ascent);
                            // R4413：under rt 要求行堆叠高度容纳「基线下方 = base descent
                            // + rt 行盒」——line.height 的 strut 基线不生长会令后续行/元素
                            // 高度吞掉注音区（line-clamp-027/028 的 sizing 缺口）。
                            under_need = under_need.max(-run.ruby_rt_ascent);
                        }
                        // R4374：run 回退链实际使用字体的 ascent/descent max 参与
                        // 行盒基线/底部（CJK 回退字体 NotoSansCJK hhea ascent 1.16em
                        // 高于 strut 比例 0.928em → 基线下移、行盒下扩）。
                        max_ascent = max_ascent.max(run.glyph_ascent);
                        max_glyph_descent = max_glyph_descent.max(run.glyph_descent);
                    } else {
                        // 原子行内级盒（font_size==0 标识）：
                        // 使用 baseline 字段决定 ascent（inline-block: baseline = height 底边；
                        // inline-flex/inline-grid: 从首个 item 合成）。
                        // R3904：margin box 参与对齐（CSS §10.8.1，同 R3809 top/bottom 语境）——
                        // margin_top 把盒下推，baseline 距 margin-box 顶 = margin_top + baseline。
                        // 漏计则 baseline 对齐的 atomic margin-top 丢失（flexbox_flex REF 页 span
                        // y=17 vs flex test 页 y=33，3.87pp 族）。
                        max_ascent = max_ascent.max(run.margin_top + run.baseline);
                    }
                }
            }
            let baseline_y = max_ascent;
            // R816 Phase 1：存储行盒度量供后续 Phase paint 复用。baseline_y=行顶到基线，
            // ascent=同，descent=行高-ascent（含 half-leading）。Phase 1 仅存储，不改变 run.y 计算。
            line.baseline_y = baseline_y;
            line.ascent = max_ascent;
            line.descent = (line_height - max_ascent).max(max_glyph_descent);
            // R4413：under rt 行（under_need>0）的堆叠高度须容纳「基线 + descent 侧注音」
            // ——普通行 under_need=0 恒不生长（strut 语义不变）。
            if under_need > 0.0 {
                line.height = line.height.max(baseline_y + line.descent);
            }
            // R5298（CSS2 §10.8.1 strut）：strut 的 descent 侧同样参与行盒——行盒高度
            // 下限 = 基线 + strut descent（c42 em-only 行 10 → 12；基线被高 run 下移时
            // strut 盒随基线悬挂，同 CSS2 §10.8.1 行盒围合语义）。None（未接管/未捕获/
            // 原子行/空行）不参与，旧行为不变。归因抬升 = 此下限带来的净增量。
            let mut r5298_lift = 0.0_f32;
            // R5394 精化：纯原子行中**盒驱动基线**（baseline_y > strut ascent，如
            // 基线对齐 inline-block 独占行）时抑制 strut descent floor——ZW 近似
            // 「inline-block 基线 = 底边」使盒在基线下 descent = 0，floor 会把行盒
            // 下扩 D_strut（text-group-align 族每行 +2.75px，chromium 因真实
            // inline-block 基线 = 内部末行基线、盒自身 descent ≥ D_strut 而 floor
            // 不咬）。strut 驱动基线（va:top/bottom 独占行、小原子盒行）时 floor
            // 照常（margin-collapse-clear-014 ref 行盒 140 依赖）。
            let r5394_box_driven_baseline = line_is_atomic_only && baseline_y > strut_ascent + 0.001;
            if let Some(strut_descent) = r5298_strut_descent {
                if r5394_box_driven_baseline {
                    // 盒驱动基线：行盒维持盒底 = 基线（旧原子行行为，零扰动）。
                } else {
                    let r5298_h_pre = line.height;
                    // R5303：strut descent 为负（line-height:0 → D = −A，或紧 line-height）
                    // 时行盒围合语义 = 各盒区间并集——底边取 max(D_strut, 其余盒 descent)，
                    // 负 D_strut 不把底边拖到基线之上（line-height-127：max(−48, img 0) =
                    // 0 → 高 = 48 + 0）。正 D 维持旧下限（c42 域已校准，零扰动）。
                    let floor_descent = if strut_descent < 0.0 {
                        strut_descent.max(max_glyph_descent)
                    } else {
                        strut_descent
                    };
                    line.height = line.height.max(baseline_y + floor_descent);
                    line.descent = line.descent.max(line.height - baseline_y);
                    r5298_lift = line.height - r5298_h_pre;
                }
            }
            if std::env::var("ZW_DEBUG_IFC").as_deref() == Ok("1") {
                eprintln!(
                    "[ifc-va] => baseline_y={} h={} descent={} lift={}",
                    baseline_y, line.height, line.descent, r5298_lift
                );
            }

            for run in &mut line.runs {
                run.y = match &run.vertical_align {
                    VerticalAlignValue::Baseline => {
                        if run.font_size > 0.0 {
                            // 文本运行：保持原有计算方式（片段底部对齐到基线）
                            baseline_y - run.height
                        } else {
                            // 原子行内级盒：使用 baseline 字段定位（baseline = 顶部到基线距离）。
                            // R3904：margin box 参与对齐——baseline_y（行顶→基线）已含
                            // max_ascent 的 margin_top 抬升（见上方 ascent 循环），border y =
                            // baseline_y − baseline 即行顶 + margin_top + (baseline_offset)，
                            // 与 Top/Bottom 分支 R3809 的 margin-box 语义一致。
                            baseline_y - run.baseline
                        }
                    }
                    // R3809：原子行内级盒（font_size==0 标识）带垂直 margin 时，top/bottom
                    // 对齐边是 margin box（CSS §10.8.1：top/bottom 把盒的顶/底对齐行盒顶/底，
                    // 原子盒参与行内布局的即 margin box——行盒高度已含 mt+mb，break_lines.rs:430）。
                    // chromium 实证（margin-applies-to-012：inline-block 200×200 margin 50
                    // va:bottom 于 abspos shrink-wrap）：border box 顶 = margin_top（bottom 对齐
                    // 把 margin-box 底贴行底 → border y = line_height − height − margin_bottom）。
                    // 旧实现按 border box 对齐 → border y 多下移一个 margin_bottom（012/014 族
                    // +50px）。文本运行（margin_top=0）与 Middle 不受影响（对称 margin 下
                    // Middle 公式等价，R1720 既有实证）。
                    VerticalAlignValue::Top | VerticalAlignValue::TextTop => {
                        if run.font_size == 0.0 {
                            run.margin_top
                        } else {
                            0.0
                        }
                    }
                    VerticalAlignValue::Middle => (line_height - run.height) / 2.0,
                    VerticalAlignValue::Bottom | VerticalAlignValue::TextBottom => {
                        if run.font_size == 0.0 {
                            // R5394：读**扩展后**行盒高（R5298/R5394 strut descent 围合
                            // 已在上方生效）——va:bottom 原子盒对齐最终行底（margin-collapse-clear-014
                            // ref：img 底 = strut 行盒底 140，旧 stale 行高贴顶 y=0）。
                            // 无 strut 接管的行两值相等，零扰动。
                            line.height - run.height - run.margin_bottom
                        } else {
                            line_height - run.height
                        }
                    }
                    VerticalAlignValue::Sub => {
                        // 下标：基线下移 font_size × 0.3
                        let offset = run.font_size * 0.3;
                        baseline_y - run.height + offset
                    }
                    VerticalAlignValue::Super => {
                        // 上标：基线上移 font_size × 0.3
                        let offset = run.font_size * 0.3;
                        baseline_y - run.height - offset
                    }
                    // g50：`<length-percentage>` 抬升臂（CSS 2.1 visudet propdef
                    // <https://www.w3.org/TR/CSS2/visudet.html#propdef-vertical-align>：
                    // 盒基线相对父基线上移该距离，解析见 [`Self::va_length_shift`]）。
                    // 原子盒（font_size==0 哨兵）anchor 取 baseline 字段，与 Baseline
                    // 臂对齐。
                    VerticalAlignValue::Length(lv) => {
                        let d = Self::va_length_shift(lv, run.font_size, line_height);
                        let anchor = if run.font_size > 0.0 { run.height } else { run.baseline };
                        baseline_y - anchor - d
                    }
                };
                // R1720：inline-block 垂直 margin 不下移 border box（chromium 行为：margin 扩
                // line-box 高度，border box 仍按 valign 定位）。旧 `run.y += run.margin_top`（R536）
                // 把 border box 下移 margin_top，致 valign:middle + margin over-shift（R1719 vspace
                // 根因）。A/B 实证该 shift **inert**：css-flexbox 309/497 + css-multicol 179/452
                // with/without 全等（R536 的 +52 oracle 全来自 flex-basis em 修，非此 shift）。
                // 文本运行 margin_top=0 无影响；行盒高度已含 margin box（break_lines.rs:430）。
            }

            // R822：line-box 高度 = strut ∪ valign 偏移 inline box（CSS §10.8.1）。text-top/bottom/
            // sub/super 把 inline box 移出 strut 范围，line-box 须扩展容纳（block 高度随之增长）。
            // 旧 line.height = strut only（break_into_lines 在 valign 前算 max run.box_height），
            // 致 va-117a ZW line-box 130 而 REF/chromium 175（text-bottom span box 越过 strut 顶 45px）。
            // 扩展方向：text-bottom/super 向上扩（strut 下移），text-top/sub 向下扩。baseline_y/ascent
            // 随 top_extend 下移（strut 在更高 line-box 内位置下移），line.y/run.y 不动（绝对字形位
            // 置由 paint baseline_y_abs 决定，见 Phase 3 storage）。
            let strut_fs_hl = if line.runs.iter().any(|r| r.font_size > 0.0) {
                line.runs
                    .iter()
                    .filter(|r| r.font_size > 0.0)
                    .map(|r| r.font_size)
                    .fold(0.0f32, f32::max)
            } else {
                self.container_font_size
            };
            let half_leading_hl = ((line_height - strut_fs_hl) / 2.0).max(0.0);
            // R5316（CSS2 §10.8.1 va:text-* × 负 leading）：text-top/text-bottom 的对齐
            // 参照是**父 content area**（容器字体度量、基线相对：顶 = baseline − A_parent、
            // 底 = baseline + D_parent），盒参与行盒围合。负 leading（line-height < A+D）
            // 时参照位越出行盒、旧 half_leading 扩展被 .max(0.0) 钳零 → 行盒不生长
            //（vertical-align-negative-leading-001：chromium 行高 30/20/20，ZW 恒 10）。
            // 需求与既有 half_leading 校准值取 **max**：正 leading 域需求 ≤ 0 ≤ half
            //（fs16/lh20 单 text-top/text-bottom 逐字节同旧行为，va-117a 判例零扰动），
            // 负 leading 域需求生效。top 先行（盒顶越出线顶的量），bot 按**扩展后基线**
            // 合围（线底达 baseline_new + D_parent / 盒底）。参照取 IFC strut 字体
            //（A+D≈fs 近似同 R990 口径；嵌套异体 inline 父参照为近似，corpus 判例均为
            // 容器字体）。kill-switch `ZW_VA_TEXT_BASELINE_PIN=0` 回退纯 half_leading。
            let (va_a_parent, va_d_parent) = if runtime_flags::va_text_baseline_pin() {
                let va_ratio = ascent_ratio_lookup(
                    &self.ascent_ratio_overrides,
                    self.container_node_id.unwrap_or_default(),
                    self.container_strut_is_ahem,
                );
                (
                    self.container_font_size * va_ratio,
                    self.container_font_size * (1.0 - va_ratio),
                )
            } else {
                (0.0, 0.0)
            };
            let va_baseline_pre = baseline_y;
            // R5317：原子 text-* 围合/定位臂旗标（与文本 run 同一 kill-switch 域——
            // CSS2 §10.8.1 va:text-* 参照口径，`ZW_VA_TEXT_BASELINE_PIN=0` 整域回退）。
            let va_pin_atoms = runtime_flags::va_text_baseline_pin();
            let mut top_extend = 0.0f32;
            let mut bot_extend = 0.0f32;
            for run in &line.runs {
                // R5316：基线锚定需求仅对**文本 run**生效——原子盒（font_size=0，img 等）
                // 的 text-* 行盒贡献保持 R822 half_leading 臂（c44-ln-box-000：4em img 於
                // 10px 容器，锚定需求 = 40−D−B ≈ 25 会把已校准行高 25 拉到 45，chromium
                // 判例不开——原子 text-* 的行盒围合域另案）。
                // R5317（CSS2 §10.8.1 va:text-* 原子盒围合）：原子盒 margin box 以
                // **父 content area** 基线锚定参与围合——text-bottom 盒 mb 底 =
                // baseline + D_parent、text-top 盒 mb 顶 = baseline − A_parent（CSS2
                // §10.8.1 各 va 定义；chromium c44-ln-box-000/001 探针判例：img 行盒 =
                // union(strut 盒, 各原子 mb 区间)，行高 = 并集域非 ±half_leading 对）。up
                // = mb 顶越出行顶量；向下需求由下方 R5317 bot 合围精确计（mb 底 − 预置
                // 行高），旧 half_leading 下限弃用（原子域非逐字节校准面，R5316 首轮
                // c44-000 +1 红即旧臂非并集口径实证）。旗标关回退旧 half_leading 臂。
                let (up, down) = match run.vertical_align {
                    VerticalAlignValue::TextBottom if run.font_size > 0.0 => (
                        half_leading_hl.max(if va_a_parent + va_d_parent > 0.0 {
                            run.height - va_d_parent - va_baseline_pre
                        } else {
                            0.0
                        }),
                        0.0,
                    ),
                    VerticalAlignValue::TextBottom => {
                        if va_pin_atoms {
                            let mb_h = run.margin_top + run.height + run.margin_bottom;
                            let mb_top = va_baseline_pre + va_d_parent - mb_h;
                            ((-mb_top).max(0.0), 0.0)
                        } else {
                            (half_leading_hl, 0.0)
                        }
                    }
                    VerticalAlignValue::TextTop if run.font_size > 0.0 => {
                        ((va_a_parent - va_baseline_pre).max(0.0), half_leading_hl)
                    }
                    VerticalAlignValue::TextTop => {
                        if va_pin_atoms {
                            ((va_a_parent - va_baseline_pre).max(0.0), 0.0)
                        } else {
                            (0.0, half_leading_hl)
                        }
                    }
                    VerticalAlignValue::Super => (0.3 * run.font_size, 0.0),
                    VerticalAlignValue::Sub => (0.0, 0.3 * run.font_size),
                    // g50：Length 抬升的行盒围合——正 d 向上扩、负 d 向下扩，与
                    // Super/Sub 同加性近似口径（CSS 2.1 §10.8.1 行盒须容纳偏移盒）。
                    VerticalAlignValue::Length(ref lv) => {
                        let d = Self::va_length_shift(lv, run.font_size, line_height);
                        if d > 0.0 { (d, 0.0) } else { (0.0, -d) }
                    }
                    _ => (0.0, 0.0),
                };
                if up > top_extend {
                    top_extend = up;
                }
                if down > bot_extend {
                    bot_extend = down;
                }
            }
            // R5316 bot 合围：text-top 盒底（baseline_new − A_parent + h）与 text-bottom
            // 盒底钉位（baseline_new + D_parent）须在最终线高内——需求 bot 总量 =
            // va_bot_need − line_height − top_extend，与既有 loop bot 取 max。
            // R5317：原子 text-* 盒 mb 底同场合围——text-bottom mb 底钉 baseline +
            // D_parent、text-top mb 底 = baseline − A_parent + mb_h。原子需求按**扩展前**
            // 坐标计（mb 相对预置行顶），合围式 = mb 底 − 预置行高（top_extend 相消，
            // 与文本 run 新坐标式同界）；预置行高取 line.height（break_lines 已含原子
            // margin box，非 strut line_height）。
            if va_a_parent + va_d_parent > 0.0 {
                let va_baseline_new = va_baseline_pre + top_extend;
                let mut va_bot_need = line
                    .runs
                    .iter()
                    .filter(|r| {
                        r.font_size > 0.0
                            && matches!(
                                r.vertical_align,
                                VerticalAlignValue::TextTop | VerticalAlignValue::TextBottom
                            )
                    })
                    .map(|r| match r.vertical_align {
                        VerticalAlignValue::TextTop => va_baseline_new - va_a_parent + r.height,
                        _ => va_baseline_new + va_d_parent,
                    })
                    .fold(0.0f32, f32::max);
                let va_bot_total = va_bot_need - line_height - top_extend;
                if va_bot_total > bot_extend {
                    bot_extend = va_bot_total;
                }
                if va_pin_atoms {
                    va_bot_need = line
                        .runs
                        .iter()
                        .filter(|r| {
                            r.font_size == 0.0
                                && matches!(
                                    r.vertical_align,
                                    VerticalAlignValue::TextTop | VerticalAlignValue::TextBottom
                                )
                        })
                        .map(|r| match r.vertical_align {
                            VerticalAlignValue::TextTop => {
                                va_baseline_pre - va_a_parent + r.margin_top + r.height + r.margin_bottom
                            }
                            _ => va_baseline_pre + va_d_parent,
                        })
                        .fold(0.0f32, f32::max);
                    let va_atom_bot_total = va_bot_need - line.height;
                    if va_atom_bot_total > bot_extend {
                        bot_extend = va_atom_bot_total;
                    }
                }
            }
            if top_extend > 0.0 || bot_extend > 0.0 {
                line.height += top_extend + bot_extend;
                line.baseline_y += top_extend;
                line.ascent += top_extend;
                line.descent += bot_extend;
            }
            // R5316 Phase 3（CSS2 §10.8.1 va:text-*）：文本 run 的字形基线按**父
            // content area**精确锚定——text-top 盒顶（leaded box 顶 = (lh−fs)/2 + A_span）
            // 钉 baseline − A_parent、text-bottom 盒底钉 baseline + D_parent：
            //   Δ(top) = (line_height − fs)/2 + A_span − A_parent
            //   Δ(bot) = −((line_height − fs)/2 + D_span − D_parent)
            // 同字体正 leading 域退化为 ±half_leading（inline_finalization R822 Phase 3
            // 重建式，零扰动）；负 leading 域该式被 .max(0.0) 钳零、字形滞留 strut 基线
            //（vertical-align-negative-leading-001：chromium −10/+10，ZW 0）。存
            // run.baseline_y（恒 0 = 未设哨兵）供存储臂优先消费；旗标关时不写 → 旧重建式。
            if runtime_flags::va_text_baseline_pin() && va_a_parent + va_d_parent > 0.0 {
                for run in &mut line.runs {
                    if run.font_size <= 0.0 {
                        continue;
                    }
                    let va_half_span = (line_height - run.font_size) / 2.0;
                    let va_ratio_run = ascent_ratio_lookup(&self.ascent_ratio_overrides, run.node_id, run.is_ahem);
                    match run.vertical_align {
                        VerticalAlignValue::TextTop => {
                            run.anchored_baseline_y =
                                line.baseline_y + va_half_span + run.font_size * va_ratio_run - va_a_parent;
                        }
                        VerticalAlignValue::TextBottom => {
                            run.anchored_baseline_y =
                                line.baseline_y - (va_half_span + run.font_size * (1.0 - va_ratio_run) - va_d_parent);
                        }
                        _ => {}
                    }
                }
                // R5317（CSS2 §10.8.1 va:text-* 原子盒定位）：原子盒 border box 按扩展后
                // 行基线（父 content area 参照）重定位——text-bottom mb 底钉 baseline +
                // D_parent、text-top mb 顶钉 baseline − A_parent（与围合同一锚，跨 build
                // 尺寸口径差异下定位不变量）。旧定位臂（2661 循环，扩展前 line_height
                // 行盒边参照）在行盒被锚定需求扩展后失准：text-top 原子贴行顶（chromium
                // c44-001 img2 应距行顶 80px）。坐标 = 行顶起算（run.y 语义），
                // border y = mb 顶 + margin_top。
                if va_pin_atoms {
                    for run in &mut line.runs {
                        if run.font_size != 0.0 {
                            continue;
                        }
                        let mb_h = run.margin_top + run.height + run.margin_bottom;
                        match run.vertical_align {
                            VerticalAlignValue::TextBottom => {
                                run.y = line.baseline_y + va_d_parent - mb_h + run.margin_top;
                            }
                            VerticalAlignValue::TextTop => {
                                run.y = line.baseline_y - va_a_parent + run.margin_top;
                            }
                            _ => {}
                        }
                    }
                }
            }
            r5298_lifts.push(r5298_lift);
            va_lifts.push(if va_pin_atoms { top_extend + bot_extend } else { 0.0 });
        }
        // R5298：行顶平移——后续各行顶 += 之前各行的 strut descent 净抬升之和。无接管
        // 行（lifts 全 0）时 y 逐字节不动，非 strut 域零扰动（含 paint Path B 重跑）。
        // R5317：va:text-* 行盒扩展（含原子围合/R5316 文本臂）同须平移**后续行**——扩展
        // 只改本行 height，后续行 line.y 由断行期预置行高堆叠（break_lines），扩展后
        // 不重堆则后续行叠进扩展域（c44-001：img 行 90→170 后 L2 滞留 y=80，glyph 画进
        // img 行内、div 底 110px 空白）。旗标关 lifts 全 0，逐字节旧行为。
        let mut r5298_y_shift = 0.0_f32;
        let mut va_y_shift = 0.0_f32;
        for ((line, lift), va_lift) in self.lines.iter_mut().zip(&r5298_lifts).zip(&va_lifts) {
            line.y += r5298_y_shift + va_y_shift;
            r5298_y_shift += lift;
            va_y_shift += va_lift;
        }
    }

    /// 将文本按空白字符分割成单词。
    ///
    /// - `preserve_whitespace` 模式：保留空白字符序列和换行符。
    /// - `keep-all` 模式：CJK 文本不按字符拆分，而是保持为连续的"单词"。
    /// - 默认模式：按空白字符分割，每个单词追加尾部空格。
    ///   CJK 字符每个单独作为一个"单词"（CSS 规范要求 normal 模式下 CJK 允许任意断行）。
    fn split_into_words(&self, text: &str, is_ahem: bool) -> Vec<String> {
        self.split_into_words_with_ws(text, is_ahem, self.preserve_whitespace, self.break_at_newline, false)
    }

    /// R3778：run 级 white-space 版本——inline 子元素声明的 pre/nowrap 等不再丢失
    ///（容器级标志近似使 span 包裹的 pre 代码块折叠成一行，line-clamp-014 类）。
    ///
    /// k38413：`glue_space_after` = 本 run 依 **pre/break-spaces 语义**贴空格（调用
    /// 点由 run 显式 `ws_override` 判定：preserve＋非悬挂；r5449 形 None-override
    /// run——直接构造 IFC/回退路径——不贴，维持独立词形旧词形）。
    fn split_into_words_with_ws(
        &self,
        text: &str,
        is_ahem: bool,
        preserve_whitespace: bool,
        break_at_newline: bool,
        glue_space_after: bool,
    ) -> Vec<String> {
        // R4206（CSS Text 3 §4.1 + CSS2 §9.2.1.1）：空文本运行产出零词条——
        // 空 inline 元素（如 `<span></span>`）在 preserve/pre-line 模式下不得经
        // 各分支末尾的 `result.is_empty()` 兜底变幻影空格词（+1 字宽推进，后继
        // 文本右移）。空 run 由 break_lines 的「空 inline 元素」零宽 fragment 分支
        // 承载几何（padding/border/line-height），不推进水平位置。
        if text.is_empty() {
            return Vec::new();
        }
        // word-break: keep-all — CJK 字符不被视为断行点，
        // 将连续的 CJK 文本保持为一个单词（类似拉丁文本的行为）
        if self.word_break == WordBreakMode::KeepAll {
            let mut result = Vec::new();
            let mut current = String::new();
            for ch in text.chars() {
                if ch.is_ascii_whitespace() {
                    // 空白字符处可以断行
                    if !current.is_empty() {
                        result.push(format!("{current} "));
                        current.clear();
                    }
                } else {
                    current.push(ch);
                }
            }
            if !current.is_empty() {
                result.push(format!("{current} "));
            }
            return result;
        }

        // 默认模式（normal）：CJK 字符每个单独作为"单词"以允许任意断行点。
        // 非 CJK 字符按空白分割保持原有行为。
        // FIXME(R5246)：normal 模式的 U+2028/U+2029 属 segment break transformation
        // 域（css-text-3 §4.1.3 折叠/空格语义），本刀不触。
        let forced_breaks = if crate::inline::runtime_flags::forced_break_ls_ps_enabled() {
            text.split(['\n', '\u{2028}', '\u{2029}']).collect::<Vec<_>>()
        } else {
            text.split('\n').collect::<Vec<_>>()
        };
        if preserve_whitespace {
            // 保留空白字符序列：不折叠空格，保留换行符作为强制换行点
            // k38413（css-text-4 break-spaces）：break-spaces 语义 run 空格贴前单元——
            // 断点在空格**后**（chromium："X␣" 不可再拆，"X␣␣É"→["X␣","␣","É"]）。
            // 旧独立 " " 词形让 MinContent 贪心在空格前落界（"X␣" 被拆）→ min-content
            // 虚低（ws021 narrow break-spaces 'X É' got 10 应 20）。判定走调用点显式
            // `ws_override`（None-override 回退路径/直接构造 IFC 钉测维持独立词形；
            // r5449/r1338 形 pre-wrap 家族悬挂空格不受影响）。pre-wrap 悬挂空格维持
            // 独立词形（悬挂剔除面归测量臂）；pre no_wrap 不断行不贴。
            // kill-switch `ZW_WS_BREAKSPACES_SPACE_GLUE=0`（default-on）回退独立词形。
            let glue_space_after_unit = runtime_flags::ws_breakspaces_space_glue() && glue_space_after;
            let mut result = Vec::new();
            for (i, segment) in forced_breaks.iter().enumerate() {
                if i > 0 {
                    // 换行符处产生强制换行标记（空字符串表示换行）
                    result.push(String::new());
                }
                if segment.is_empty() {
                    continue;
                }
                // 在保留空白模式下，按连续空格切分，保留空格作为独立"单词"
                // 制表符展开为 tab_size 个空格。
                // R1338：词本身**不带尾部空格**——词间间距完全由独立的 " " 片段承载
                //（这样多空格序列 "a  b" 才能正确保留为两个空格）。旧实现给每个词追加
                // `format!("{current_word} ")` 尾随空格 + 又 push 独立 " " → 词间双空格，
                // 致 pre-wrap 换行点偏早 + 行宽虚高（pre-wrap-align-* 失败根因）。
                let mut current_word = String::new();
                let mut segment_chars = segment.chars().peekable();
                while let Some(ch) = segment_chars.next() {
                    if ch == '\t' {
                        // R1447：保留制表符为独立 "\t" 片段（不展开为固定 tab_size 空格），
                        // 由 break_items_into_lines 按 tab stop（CSS Text 3 §4.1.3）推进到
                        // 下一个 tab_size 倍数。旧实现展开为 tab_size 空格 → 固定宽度，
                        // 仅在光标恰处于 tab stop 边界时正确，否则过度推进（如 "a b c\t"
                        // 在 6 字符处应进到 8，旧实现进到 14）→ text-align-justify-tabs /
                        // pre-wrap-tab / tab-position 簇失败。
                        if !current_word.is_empty() {
                            result.push(current_word.clone());
                            current_word.clear();
                        }
                        result.push("\t".to_string());
                    } else if ch == ' ' {
                        if glue_space_after_unit && !current_word.is_empty() {
                            // 空格贴前单元成词（词内含空格 advance，断点在其后）
                            current_word.push(ch);
                            result.push(std::mem::take(&mut current_word));
                        } else {
                            if !current_word.is_empty() {
                                result.push(current_word.clone());
                                current_word.clear();
                            }
                            // 空格也作为独立片段以保留空白（承载词间间距与多空格序列）
                            result.push(" ".to_string());
                        }
                    } else if runtime_flags::uax14_ba_break()
                        && is_uax14_break_after(ch)
                        && !segment_chars.peek().is_some_and(|&next| is_uax14_lb13_ex(next))
                    {
                        // R646：BA 后断机会（UAX#14 BA 类，css-text-3 §5.2）——BA 附着
                        // 前文词尾 flush（断点在 BA 与后继词元之间，不产生「断在其前」），
                        // 零注空格（BA 非空白，advance 保留；R1449 ZWSP 同款零注空格形）。
                        // pre-wrap/break-spaces 保留臂与 normal 臂同需此机会
                        //（baspglwj-016..118 族四臂断言同形）。LB13 页驱动最小禁断：
                        // BA 后继 EX「!」无机会（line-breaking-028，完整禁则 slice2）。
                        // https://www.unicode.org/reports/tr14/#BA
                        current_word.push(ch);
                        result.push(std::mem::take(&mut current_word));
                    } else if is_per_char_break_script(ch) {
                        // CJK / R645 SEA 词典分词文字单独作为一个单词
                        if !current_word.is_empty() {
                            result.push(current_word.clone());
                            current_word.clear();
                        }
                        result.push(ch.to_string());
                    } else if ch == '\u{200B}' {
                        // R1449：ZWSP U+200B 是零宽断行机会（CSS Text 3 §5.4）——在此断词
                        //（产生换行机会），但不插入可见空格（零宽、不可见）。U+200B 本身丢弃。
                        // 与空格不同：空格作独立 " " 片段承载词间间距；ZWSP 零宽无间距。
                        // 例 "xx\u{200B}x" → ["xx","x"]，break_items_into_lines 可在两者间断行。
                        if !current_word.is_empty() {
                            result.push(current_word.clone());
                            current_word.clear();
                        }
                    } else {
                        current_word.push(ch);
                    }
                }
                if !current_word.is_empty() {
                    // 段末词不带尾部空格：源行以换行符（强制断行）或文本结尾收尾，
                    // 行尾空白由 phase II 的 hanging 处理，无需在此追加。
                    result.push(current_word.clone());
                }
            }
            if result.is_empty() {
                result.push(format!("{text} "));
            }
            result
        } else if break_at_newline {
            // pre-line 模式（CSS Text 3 §4.2）：空白序列折叠为单空格（同 normal），但换行符
            // `\n` 触发强制断行（同 pre-wrap 的强制断行语义）。按 `\n` 切段，每段走 normal
            // 折叠分割（collapse_split_words），段间插入空串强制断行标记——break_items_into_lines
            // 消费空串为强制断行（gate 已扩到 break_at_newline，见 break_lines.rs）。
            // 旧实现 PreLine 派生 preserve_whitespace=false → 走 normal 分支 text.split(is_collapsible_ws)
            // 把 `\n` 当普通词界折叠，丢断行 identity（content-white-space-001 簇）。
            let mut result = Vec::new();
            for (i, segment) in forced_breaks.iter().enumerate() {
                if i > 0 {
                    // 段间强制断行标记（空串，语义同 preserve_whitespace 分支）
                    result.push(String::new());
                }
                if segment.is_empty() {
                    continue;
                }
                result.extend(self.collapse_split_words(segment, is_ahem));
            }
            if result.is_empty() {
                result.push(format!("{text} "));
            }
            result
        } else {
            self.collapse_split_words(text, is_ahem)
        }
    }

    /// normal 模式折叠分割：按可折叠白空格分割 + CJK per-char 断词。
    ///
    /// split_into_words 的 normal 分支与 pre-line 分支（每个 `\n` 段）共用此逻辑。
    fn collapse_split_words(&self, text: &str, is_ahem: bool) -> Vec<String> {
        let cjk_contiguous = is_ahem || runtime_flags::cjk_contiguous();
        self.collapse_split_words_with_mode(text, cjk_contiguous)
    }

    /// k38363-B：line-break 行首禁断总判——按容器 line-break 档位与内容语言
    ///（[`Self::lang_cj`]）取禁断集；禁断字符与任何前邻并入同一词元＝对内无
    /// 断点机会（css-text-3 §5.3 [#line-break-property]）。总门
    /// `ZW_LB_GRADE_FORBID`（runtime_flags::lb_grade_forbid，=0 全回退）。
    ///
    /// 矩阵（语料页 css-text-line-break-{ja,zh,de,unknown}-* P/F 全矩阵反推）：
    /// - strict：cj 集 51＋破折号 2（[`is_lb_start_forbidden_strict`]）＋
    ///   PO/CPM 20 全语言＋PR 8 仅 CJ；
    /// - normal：IN/iteration 11＋PO/CPM 全语言＋PR 仅 CJ＋破折号仅非 CJ；
    /// - loose：仅非 CJ 的 PO/CPM/破折号（ja/zh loose 页全绿＝CJ 放行）；
    /// - auto/anywhere：全放（UA 自主；语料矩阵无 auto 档位页，保持旧行为）。
    ///
    /// https://drafts.csswg.org/css-text-3/#line-break-property
    fn is_lb_start_forbidden(&self, ch: char) -> bool {
        if !runtime_flags::lb_grade_forbid() {
            return false;
        }
        use zero_style_system::property::types::LineBreakValue as Lbv;
        let cj = self.lang_cj;
        match self.line_break {
            Lbv::Strict => {
                // strict ⊃ normal 集（刀 A 单调性：in/iteration strict 档同禁断）
                is_lb_start_forbidden_strict(ch)
                    || is_lb_start_forbidden_normal(ch)
                    || is_lb_po_cpm_char(ch)
                    || (cj && is_lb_pr_char(ch))
            }
            Lbv::Normal => {
                is_lb_start_forbidden_normal(ch)
                    || is_lb_po_cpm_char(ch)
                    || (cj && is_lb_pr_char(ch))
                    || (!cj && is_lb_hyphens_char(ch))
            }
            Lbv::Loose => !cj && (is_lb_po_cpm_char(ch) || is_lb_hyphens_char(ch)),
            Lbv::Auto | Lbv::Anywhere => false,
        }
    }

    fn collapse_split_words_with_mode(&self, text: &str, cjk_contiguous: bool) -> Vec<String> {
        // 标准 normal 模式：按可折叠白空格分割（R1085：is_collapsible_ws 排除 U+00A0 nbsp，
        // 保 non-breaking；split_whitespace 含 nbsp 致 nbsp-only 元素 0 行盒）。
        // CJK/SEA per-char 拆分只建立断行机会。普通字体的无空格模式仍需等 layout/paint
        // advance 同源；全局启用会让 welcome Chromium diff 回归约 6.7pp。
        // https://drafts.csswg.org/css-text-3/#line-break-transform
        let mut result = Vec::new();
        let words: Vec<&str> = text.split(is_collapsible_ws).filter(|s| !s.is_empty()).collect();
        for (word_idx, word) in words.iter().enumerate() {
            let is_last_step1 = word_idx + 1 == words.len();
            // 检查单词中是否包含 CJK / R645 SEA 词典分词文字
            let has_cjk = word.chars().any(is_per_char_break_script);
            // R646：BA 后断类（U+2010/2013/danda/词分隔符系）词内子分词——BA 附着
            // 前文词尾（断后不断前），零注空格。仅 cjk_contiguous（无尾空格语义）
            // 且 runtime flag 开时启用；独立于 word_break!=KeepAll 门（css-text-3
            // keep-all 只压 CJK 字间机会，非 CJK 的 BA 机会保持 normal 语义）。
            // https://drafts.csswg.org/css-text-3/#line-breaking
            // https://www.unicode.org/reports/tr14/#BA
            let has_ba = runtime_flags::uax14_ba_break() && cjk_contiguous && word.chars().any(is_uax14_break_after);
            // BASPGLWJ：词内 U+200B（ZW 类）入子分词器建立零宽后断机会
            //（baspglwj-002 normal/pre-line 臂）。门控镜像 has_ba 精确形——
            // 子分词器内 BA 臂不再复查 flag，has_zw 独立入口若不挂同款门，
            // `ZW_UAX14_BA_BREAK=0` 回退态会经此入口泄漏 BA 臂行为。
            let has_zw = runtime_flags::uax14_ba_break() && cjk_contiguous && word.chars().any(|ch| ch == '\u{200B}');
            if (has_cjk && self.word_break != WordBreakMode::KeepAll) || has_ba || has_zw {
                // 将单词拆分为：连续非 CJK + 单个 CJK/SEA 交替（BA 前缀词元 flush）
                let mut current_latin = String::new();
                let mut word_chars = word.chars().peekable();
                while let Some(ch) = word_chars.next() {
                    if is_uax14_break_after(ch) && !word_chars.peek().is_some_and(|&next| is_uax14_lb13_ex(next)) {
                        // R646：BA 收尾 flush——断点在 BA 与后继之间，不注空格；
                        // LB13 页驱动最小禁断：BA 后继 EX「!」无机会
                        //（line-breaking-028，完整禁则 slice2）。
                        current_latin.push(ch);
                        result.push(std::mem::take(&mut current_latin));
                    } else if ch == '\u{200B}' {
                        // BASPGLWJ：词内 U+200B（ZW 类）零宽断行机会——flush 词头，
                        // 字符本身弃置（R1449 preserved 臂同款零宽语义）。UAX14 LB8
                        //「ZW ÷」后断；LB8 的 ZW SP* ÷ 后继空白已由 step-1
                        // split(is_collapsible_ws) 天然承载（ZW 后随空白时词界即
                        // 断点）。零宽不注空格，advance 无注入。
                        // https://drafts.csswg.org/css-text-3/#line-break-details
                        // https://www.unicode.org/reports/tr14/#LB8
                        if !current_latin.is_empty() {
                            result.push(std::mem::take(&mut current_latin));
                        }
                    } else if is_per_char_break_script(ch) {
                        // k38363：line-break 档位行首禁断（css-text-3 §5.3）——
                        // 禁断对两端并入同一词元＝对内无断点机会。三态：
                        // ①后继命中禁断表→本字符挂起粘入累积（与后继同词元）；
                        // ②本字符命中禁断表且前导累积在挂（行首禁断＝表内字符
                        //   与任何前邻禁断）→继续粘入；③否则先 flush 累积再独立
                        // 成词元。advance 无注入（同词元整体测量＝逐字测量和）。
                        // k38363-B：禁断集按档位与内容语言分派（lang_is_cj 门）——
                        // strict＝cj 集＋破折号全语言＋PO/CPM 全语言＋PR 仅 CJ；
                        // normal＝IN/iteration＋PO/CPM＋PR 仅 CJ＋破折号仅非 CJ；
                        // loose＝仅非 CJ 的 PO/CPM/破折号；Auto/anywhere 全放。
                        // 非 per-char 臂字符（°‰±€ 等 Common script）走 else 臂
                        // 累积，由前驱 peek（①）或后继 flush 前导挂起（②）承载。
                        // FIXME(k38363-B)：step-1 词界（空格段）后的表内词首字
                        // 仍可落行首（跨词粘合）；run 级 line-break 另刀。
                        let next_forbidden = word_chars.peek().is_some_and(|&next| self.is_lb_start_forbidden(next));
                        let ch_glues_prev = !current_latin.is_empty() && self.is_lb_start_forbidden(ch);
                        if next_forbidden || ch_glues_prev {
                            current_latin.push(ch);
                        } else {
                            // 先推入累积的拉丁字符（cjk_contiguous 时不加尾部空格——连续）
                            if !current_latin.is_empty() {
                                if cjk_contiguous {
                                    result.push(current_latin.clone());
                                } else {
                                    result.push(format!("{current_latin} "));
                                }
                                current_latin.clear();
                            }
                            // CJK / R645 SEA 字符单独作为"单词"（不带尾部空格，不需要词间距）
                            result.push(ch.to_string());
                        }
                    } else {
                        current_latin.push(ch);
                    }
                }
                if !current_latin.is_empty() {
                    result.push(current_latin);
                }
            } else {
                result.push(word.to_string());
            }
            // cjk_contiguous：仅 step-1 词之间（原文本真实空格处）加尾部空格作 word-spacing
            if cjk_contiguous && !is_last_step1 {
                let needs_space = result.last().is_some_and(|last| !last.ends_with(' '));
                if needs_space {
                    if let Some(last) = result.last_mut() {
                        last.push(' ');
                    }
                }
            }
        }
        if text.chars().last().is_some_and(is_collapsible_ws)
            && let Some(last) = result.last_mut()
            && !last.ends_with(' ')
        {
            last.push(' ');
        }
        // 非-cjk_contiguous：保留旧 post-loop（给所有非末尾 result 词加尾部空格）
        if !cjk_contiguous {
            let len = result.len();
            for (i, item) in result.iter_mut().enumerate() {
                if i < len - 1 && !item.ends_with(' ') {
                    item.push(' ');
                }
            }
        }
        result
    }

    /// 获取所有行盒的总高度。
    pub fn total_height(&self) -> f32 {
        self.lines.iter().map(|line| line.height).sum()
    }

    /// 获取所有文本片段（扁平化所有行盒）。
    pub fn all_fragments(&self) -> Vec<&TextFragment> {
        self.lines.iter().flat_map(|line| line.runs.iter()).collect()
    }

    /// 获取所有文本片段，将行的 y 坐标加到每个片段的 y 上。
    ///
    /// 与 `all_fragments()` 不同，此方法返回的片段的 y 坐标是相对于容器的，
    /// 包含了行盒的累积 y 偏移量。
    pub fn all_fragments_with_line_y(&self) -> Vec<TextFragment> {
        self.lines
            .iter()
            .flat_map(|line| {
                let line_y = line.y;
                // R1456：垂直模式下 line.y 是**列 x 坐标**（break_items_into_columns
                // vertical_rtl 轴交换把列 x 存进 col.y/line.y），已在 run.x（= 列 x）中体现，
                // 不可再加到片段 y（深度 = run.y）。与 painter/text.rs:1015 stored 路径同修。
                // horizontal 仍 run.y + line_y（line.y 是行盒 y 偏移）。WM gate 零回归。
                let vert_y = self.vertical;
                line.runs.iter().map(move |run| TextFragment {
                    ws_override: run.ws_override,
                    ruby_rt_ascent: run.ruby_rt_ascent,
                    glyph_ascent: run.glyph_ascent,
                    glyph_descent: run.glyph_descent,
                    x: run.x,
                    y: if vert_y { run.y } else { run.y + line_y },
                    width: run.width,
                    height: run.height,
                    text: run.text.clone(),
                    source: run.source.clone(),
                    node_id: run.node_id,
                    font_size: run.font_size,
                    vertical_align: run.vertical_align.clone(),
                    is_ahem: run.is_ahem,
                    letter_spacing: run.letter_spacing,
                    margin_left: run.margin_left,
                    margin_right: run.margin_right,
                    padding_left: run.padding_left,
                    padding_right: run.padding_right,
                    margin_top: run.margin_top,
                    margin_bottom: run.margin_bottom,
                    baseline: run.baseline,
                    anchored_baseline_y: 0.0,
                })
            })
            .collect()
    }
}

/// R4469：run 在块轴上的 ascent（自 run 的 block-start 边到其 central baseline）。
/// 文本 run = 盒中心（width/2，含半 leading 对称分布）；原子 run（font_size=0 标记）查
/// `vertical_central_baselines`（inline-table 首行 / inline-block 末行盒规则），miss 回退
/// 盒中心。descent = width − ascent（调用侧推导）。
fn run_ascent_on_block_axis(run: &TextFragment, baselines: &HashMap<NodeId, f32>) -> f32 {
    if run.font_size == 0.0
        && run.width > 0.0
        && let Some(&b) = baselines.get(&run.node_id)
    {
        return b.clamp(0.0, run.width);
    }
    run.width / 2.0
}

fn plaintext_logical_text(runs: &[TextFragment]) -> String {
    // https://drafts.csswg.org/css-text-3/#white-space-phase-1
    let from_source = (|| {
        let first_source = runs.first()?.source.as_ref()?;
        let mut previous_end = None;
        let mut text = String::new();
        for run in runs {
            let source = run.source.as_ref()?;
            if !std::sync::Arc::ptr_eq(&first_source.text, &source.text) {
                return None;
            }
            let range = source.logical_range()?;
            if let Some(end) = previous_end {
                if range.start < end {
                    return None;
                }
                if source.text[end..range.start].chars().any(is_collapsible_ws) {
                    text.push(' ');
                }
            }
            text.push_str(source.text.get(range.clone())?);
            previous_end = Some(range.end);
        }
        Some(text)
    })();
    from_source.unwrap_or_else(|| runs.iter().map(|run| run.text.as_str()).collect())
}

/// 返回容器级 CSS BiDi override 的指定方向；`ZW_BIDI_OVERRIDE=0` 回退旧行为。
pub fn bidi_override_direction(style: &zero_style_system::ComputedStyle) -> Option<bool> {
    // https://drafts.csswg.org/css-writing-modes-3/#valdef-unicode-bidi-bidi-override
    if !runtime_flags::bidi_override()
        || !matches!(style.unicode_bidi, zero_style_system::UnicodeBidiValue::BidiOverride)
    {
        return None;
    }
    Some(matches!(style.direction, zero_style_system::DirectionValue::Rtl))
}

/// `ascent_ratio_for` 的自由函数内核（供 `apply_vertical_alignment` 在 `&mut self.lines`
/// 循环内调用，绕开方法调用对整个 `self` 的不可变借用——Rust 允许不相交字段借用：
/// `&self.ascent_ratio_overrides` 与 `&mut self.lines` 不冲突）。
///
/// 优先取 `overrides[node_id]`（>0 有效，由 layout IFC 经 provider 算出并存入）；
/// 否则回退 R990 is_ahem-gated 常数（Ahem 0.8 / 非-Ahem 0.928）。空 map = 全回退 = 零回归。
fn ascent_ratio_lookup(overrides: &HashMap<NodeId, f32>, node_id: NodeId, is_ahem: bool) -> f32 {
    if let Some(ratio) = overrides.get(&node_id) {
        if *ratio > 0.0 {
            return *ratio;
        }
    }
    if is_ahem { 0.8 } else { 0.928 }
}

#[cfg(test)]
mod tests;

/// R3766：`line-clamp: auto` 的块尺寸约束（px，css-overflow-4）。
///
/// 约束 = max(min-height, max-height)（auto-013/014：min>max 取 max、min<max 不变），
/// height definite 时也构成约束（auto-005）取 min。约束不可测（auto/%）→ None。
/// R3780：从 `line_clamp_auto_max_lines` 抽出——跨块 clamp postprocess 的容器高度
/// 收缩需要约束 px 本身（auto-032：max-height calc(4lh+2*5px) = 138px 是容器收缩下限，
/// 行数 n=floor(约束/lh) 丢失了边界 margin 信息）。
pub(crate) fn line_clamp_auto_constraint_px(style: &ComputedStyle) -> Option<f64> {
    use zero_css_parser::values::LengthValue;
    let font_size = resolve_inline_font_size_px(style) as f64;
    let lh_px = container_used_line_height_px(style, font_size)?;
    let resolve_definite = |v: &LengthValue| -> Option<f64> {
        match v {
            LengthValue::Auto
            | LengthValue::Percentage(_)
            | LengthValue::MinContent
            | LengthValue::MaxContent
            | LengthValue::FitContent(_) => None,
            LengthValue::Px(p) if *p == f64::INFINITY => None,
            // R3774：calc() 内含 lh（如 auto-030 的 `calc(4lh + 2*4px)`）——通用
            // resolve_length 无 line-height 上下文 → Lh 臂 fail-closed → 整式求值 None
            // → 0（R3767 n=0 全裁 → 整页空白）。此处以本函数已解析的 used line-height
            // 构建完整 CalcContext 精确求值（css-values-4：lh = 元素 used line-height）。
            LengthValue::Calc(expr) => {
                let ctx = zero_css_parser::values::CalcContext {
                    font_size: Some(font_size),
                    line_height: Some(lh_px),
                    ..Default::default()
                };
                zero_css_parser::values::eval_calc_with_context(expr, &ctx)
            }
            other => {
                let px = zero_style_system::computed::resolve_length(other, font_size, None, None);
                px.is_finite().then_some(px)
            }
        }
    };
    // lh 单位按容器自身 used line-height 精确解析（css-values-4：lh = 元素 used
    // line-height；通用 resolve_length 无此上下文，此处覆盖 Lh 臂）。
    let resolve_with_lh = |v: &LengthValue| -> Option<f64> {
        match v {
            LengthValue::Lh(n) => Some(*n * lh_px),
            other => resolve_definite(other),
        }
    };
    let max_h = resolve_with_lh(&style.max_height);
    let min_h = resolve_with_lh(&style.min_height);
    let height = resolve_with_lh(&style.height);
    // R4146（css-overflow-4 #line-clamp）：**min-height 单独不构成截断约束**——
    // min-height 只设定盒体下限，不产生块尺寸上限；line-clamp:auto 的截断仅由
    // max-height / height 触发（line-clamp-auto-012 assert：min-height:3lh 的 5 行
    // 盒不得截断）。旧实现把 min_h 当独立约束源（c = max(min_h)）→ 单 min-height
    // 盒错误截断。min-height 在 max-height/height 存在时仍参与下限合成。
    if max_h.is_none() && height.is_none() {
        return None;
    }
    let constraint = match (max_h, min_h, height) {
        (None, None, None) => return None,
        (max_h, min_h, height) => {
            let mut c = max_h.unwrap_or(0.0).max(min_h.unwrap_or(0.0));
            if let Some(h) = height {
                c = if max_h.is_none() && min_h.is_none() {
                    h
                } else {
                    c.min(h)
                };
            }
            c
        }
    };
    (constraint >= 0.0).then_some(constraint)
}

/// R3766：`line-clamp: auto` 的截断行数（css-overflow-4）。
///
/// 行数 = floor(块尺寸约束 / used line-height)；约束不可测 → None（不截断）；
/// n=0 合法（max-height:0 / <1lh，auto-011/037）。
/// R3768：供 IFC layout 与跨块盒 clamp postprocess 双方共用（同一数学保证一致性）。
pub(crate) fn line_clamp_auto_max_lines(style: &ComputedStyle) -> Option<usize> {
    let constraint = line_clamp_auto_constraint_px(style)?;
    let font_size = resolve_inline_font_size_px(style) as f64;
    let lh_px = container_used_line_height_px(style, font_size)?;
    let n = (constraint / lh_px).floor();
    // n=0 合法（max-height:0 / <1lh → 0 行可见，auto-011/037）。
    (n >= 0.0).then_some(n as usize)
}

/// 容器自身的 used line-height（px）。`line-height` 计算值解析：Length 直接解析
///（Px 精确；Lh 单位自引用 → 按近似 font_size×1.2）、Number 系数 × font-size、
/// Normal 按非 Ahem 常数比（与 text_metrics NORMAL_LINE_HEIGHT_RATIO 同源近似）。
/// 注意 R5147 A/B 判例：此处**不**整数化——clamp 行数估记走分数 18.624 与 ref
/// 自洽（line-clamp-auto-039/040/043/044 实证，整数化 +4 红），与行盒整数化分域。
pub(crate) fn container_used_line_height_px(style: &ComputedStyle, font_size: f64) -> Option<f64> {
    use zero_style_system::property::types::LineHeightValue;
    let px = match &style.line_height {
        LineHeightValue::Number(n) => font_size * *n,
        LineHeightValue::Length(l) => zero_style_system::computed::resolve_length(l, font_size, None, None),
        LineHeightValue::Normal => font_size * 1.164,
    };
    (px.is_finite() && px > 0.0).then_some(px)
}

#[cfg(test)]
mod r4146_tests {
    use super::*;

    /// R4146（css-overflow-4）：line-clamp:auto 的 min-height 单独不构成截断约束。
    /// line-clamp-auto-012：min-height:3lh 的 5 行盒不得截断（应为 None）。
    #[test]
    fn test_min_height_alone_does_not_constrain() {
        use zero_css_parser::values::LengthValue;
        let mut style = ComputedStyle::default();
        style.line_clamp = zero_style_system::property::types::LineClampComputedValue::Auto;
        style.min_height = LengthValue::Lh(3.0);
        assert_eq!(
            line_clamp_auto_max_lines(&style),
            None,
            "min-height 单独不得触发 line-clamp:auto 截断"
        );
    }

    /// 对照：max-height 仍是截断约束（max-height:2lh → 2 行）。
    #[test]
    fn test_max_height_still_constrains() {
        use zero_css_parser::values::LengthValue;
        let mut style = ComputedStyle::default();
        style.line_clamp = zero_style_system::property::types::LineClampComputedValue::Auto;
        style.max_height = LengthValue::Lh(2.0);
        style.font_size = LengthValue::Px(16.0);
        style.line_height = zero_style_system::property::types::LineHeightValue::Number(2.0);
        assert_eq!(
            line_clamp_auto_max_lines(&style),
            Some(2),
            "max-height 仍应构成截断约束"
        );
    }
}
