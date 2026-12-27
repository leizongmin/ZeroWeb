//! 布局引擎协调器。
//!
//! [`LayoutEngine`] 接收 DOM 和计算样式，通过 taffy 计算布局，
//! 输出 [`LayoutResult`]（布局盒树）。
//!
//! 支持两种计算模式：
//! - **全量计算** (`compute`): 每次从 DOM 重新构建 taffy 树并完整计算。
//! - **增量计算** (`compute_incremental`): 复用缓存的 taffy 树，仅重算脏节点。

use std::collections::{HashMap, HashSet};

use taffy::geometry::Point;
use taffy::prelude::*;

use zero_css_parser::values::{
    BoxSizingValue, ClearValue, DisplayValue, FlexDirectionValue, FlexWrapValue, FloatValue, LengthValue,
    OverflowClipMarginBox, OverflowValue, PositionValue, VisibilityValue,
};
// ComputedStyle.direction 是 style-system 自有的 DirectionValue（与 css-parser 的不同枚举）。
use zero_style_system::DirectionValue;

use zero_dom::{Document, NodeId, NodeKind};

use zero_style_system::{
    ClipPathComputedValue, ComputedStyle, ContainComputedValue, IsolationValue, MixBlendModeComputedValue, ZIndexValue,
};

/// 将逻辑 `float` 值（`inline-start`/`inline-end`）按方向解析为物理 `left`/`right`
/// （CSS Logical §float-clear）。物理值（Left/Right/None）原样返回。
///
/// `direction` = 包含块（最近块容器祖先）direction（见 `containing_block_direction`）。
/// driving: WPT css-logical logical-values-float-clear-1/3。
fn resolve_float_physical(float: &FloatValue, direction: &DirectionValue) -> FloatValue {
    let is_rtl = matches!(direction, DirectionValue::Rtl);
    match float {
        FloatValue::InlineStart => {
            if is_rtl {
                FloatValue::Right
            } else {
                FloatValue::Left
            }
        }
        FloatValue::InlineEnd => {
            if is_rtl {
                FloatValue::Left
            } else {
                FloatValue::Right
            }
        }
        other => other.clone(),
    }
}

/// 将逻辑 `clear` 值（`inline-start`/`inline-end`）按方向解析为物理 `left`/`right`。
fn resolve_clear_physical(clear: &ClearValue, direction: &DirectionValue) -> ClearValue {
    let is_rtl = matches!(direction, DirectionValue::Rtl);
    match clear {
        ClearValue::InlineStart => {
            if is_rtl {
                ClearValue::Right
            } else {
                ClearValue::Left
            }
        }
        ClearValue::InlineEnd => {
            if is_rtl {
                ClearValue::Left
            } else {
                ClearValue::Right
            }
        }
        other => other.clone(),
    }
}

/// float/clear 逻辑值解析用的**包含块** direction（CSS Logical §float-clear：物理映射
/// 取包含块的 direction，与浮动/清除元素自身 direction 无关；CSS2 §10.1：float 的
/// 包含块 = 最近**块容器**祖先——`display:inline` / `display:contents` 祖先不建包含块，
/// 跳过上溯）。driving: WPT css-logical logical-values-float-clear-reftest（ref 以
/// containerDirection 定物理值，float 自身 direction 与 inline wrapper direction 均
/// 为扰动项）。链上无带样式块容器祖先（None）→ 调用方回退元素自身 direction。
fn containing_block_direction(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    id: NodeId,
) -> Option<DirectionValue> {
    let mut cur = doc.parent_node(id);
    while let Some(pid) = cur {
        if let Some(s) = styles.get(&pid) {
            if !matches!(s.display, DisplayValue::Inline | DisplayValue::Contents) {
                return Some(s.direction.clone());
            }
        }
        cur = doc.parent_node(pid);
    }
    None
}

pub(crate) fn resolve_definite_width_border_box(style: &ComputedStyle, padding_border_w: f32) -> Option<f32> {
    let content_width = match &style.width {
        LengthValue::Auto
        | LengthValue::Percentage(_)
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::FitContent(_) => return None,
        LengthValue::Px(v) if *v == f64::INFINITY => return None,
        other => {
            let font_size_px = zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None);
            zero_style_system::computed::resolve_length(other, font_size_px, None, None) as f32
        }
    };
    if !content_width.is_finite() {
        return None;
    }
    Some(match style.box_sizing {
        BoxSizingValue::BorderBox => content_width.max(0.0),
        BoxSizingValue::ContentBox => (content_width + padding_border_w).max(0.0),
    })
}

/// 刀 k383⑨（css-grid-1 §7.2.5 轨道 % 基行轴）：definite height 声明的
/// border-box 尺寸（[`resolve_definite_width_border_box`] 垂直轴镜像；em 按
/// 元素字号、min/max 高钳与 %/auto/内容关键字形同 width 口径拒面）。
pub(crate) fn resolve_definite_height_border_box(style: &ComputedStyle, padding_border_h: f32) -> Option<f32> {
    let content_height = match &style.height {
        LengthValue::Auto
        | LengthValue::Percentage(_)
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::FitContent(_) => return None,
        LengthValue::Px(v) if *v == f64::INFINITY => return None,
        other => {
            let font_size_px = zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None);
            zero_style_system::computed::resolve_length(other, font_size_px, None, None) as f32
        }
    };
    if !content_height.is_finite() {
        return None;
    }
    Some(match style.box_sizing {
        BoxSizingValue::BorderBox => content_height.max(0.0),
        BoxSizingValue::ContentBox => (content_height + padding_border_h).max(0.0),
    })
}

/// 刀 A'（CSS Grid §7.2.6 resolved value）：遍历 taffy 树收集 grid 容器两轴
/// used 轨道串。门 = taffy Display::Grid/InlineGrid 且 detailed info 非 None。
/// 名集取容器 Style `grid_template_*_names`（converter 侧固定 repeat 已展开；
/// auto-repeat 名集按布局 resolved 显式轨数经 [`expand_grid_template_names`]
/// 展开，不适用时透传平铺集）。
/// https://drafts.csswg.org/css-grid-1/#resolved-track-list
fn collect_grid_resolved_tracks(
    tree: &TaffyTree<NodeId>,
    taffy_to_dom: &HashMap<taffy::NodeId, NodeId>,
) -> HashMap<NodeId, GridResolvedTracks> {
    let mut map = HashMap::new();
    for (t_id, &d_id) in taffy_to_dom {
        let Ok(style) = tree.style(*t_id) else {
            continue;
        };
        // taffy-local Display 无 inline 变体（inline-grid 经 converter 折叠为 Grid）
        // ——engine 侧 inline-grid 门在 ComputedStyle 上（grid_resolved_for_selector）。
        if style.display != taffy::style::Display::Grid {
            continue;
        }
        let taffy::DetailedLayoutInfo::Grid(info) = tree.detailed_layout_info(*t_id) else {
            continue;
        };
        // k383③：auto-repeat 模板平铺名集按布局 resolved 显式轨数展开（Repeat
        // 内名集插位＋边界合并）；展开不适用（None）时透传平铺集＝纯尺寸串回退。
        let column_names = crate::converter::expand_grid_template_names(
            style.grid_template_columns.as_slice(),
            style.grid_template_column_names.as_slice(),
            info.columns.explicit_tracks,
        );
        let columns = crate::converter::serialize_grid_resolved_axis(
            info.columns.sizes.as_slice(),
            info.columns.negative_implicit_tracks,
            info.columns.explicit_tracks,
            column_names
                .as_deref()
                .unwrap_or(style.grid_template_column_names.as_slice()),
        );
        let row_names = crate::converter::expand_grid_template_names(
            style.grid_template_rows.as_slice(),
            style.grid_template_row_names.as_slice(),
            info.rows.explicit_tracks,
        );
        let rows = crate::converter::serialize_grid_resolved_axis(
            info.rows.sizes.as_slice(),
            info.rows.negative_implicit_tracks,
            info.rows.explicit_tracks,
            row_names.as_deref().unwrap_or(style.grid_template_row_names.as_slice()),
        );
        map.insert(d_id, GridResolvedTracks { columns, rows });
    }
    map
}

/// R5600（css-gaps-1 §gap-rules）：grid 容器 paint 期 track 几何收集——taffy
/// DetailedGridInfo 的 used sizes/gutters 累加物理坐标（content origin 系；
/// align/justify-content 分配的额外空间 taffy 已折入 used sizes/gutters）＋
/// items 线索引 span 直投（occupancy 判定单源）。与
/// [`collect_grid_resolved_tracks`] 同遍历同门（Display::Grid 且 detailed info
/// 非 None）。
/// https://drafts.csswg.org/css-gaps-1/#gap-rules
fn collect_grid_gap_geometry(
    tree: &TaffyTree<NodeId>,
    taffy_to_dom: &HashMap<taffy::NodeId, NodeId>,
) -> HashMap<NodeId, crate::types::GridGapGeometry> {
    use crate::types::{GridGapGeometry, GridItemSpan};
    let mut map = HashMap::new();
    for (t_id, &d_id) in taffy_to_dom {
        let Ok(style) = tree.style(*t_id) else {
            continue;
        };
        if style.display != taffy::style::Display::Grid {
            continue;
        }
        let taffy::DetailedLayoutInfo::Grid(info) = tree.detailed_layout_info(*t_id) else {
            continue;
        };
        // track 起点累加：pos = Σ_{j<i}(size_j + gutter_{j+1})；gutters 为**线间隙**
        // 语义（n+1 项：gutters[k] = 线 k 与线 k+1 间的空间，首尾为容器缘 0——032
        // 实证 [0,10,10,0] 对 3 轨 gap 10），轨 i 与 i+1 之间 = gutters[i+1]。
        let axis_coords = |sizes: &[f32], gutters: &[f32]| -> (Vec<f32>, Vec<f32>) {
            let mut starts = Vec::with_capacity(sizes.len());
            let mut ends = Vec::with_capacity(sizes.len());
            let mut pos = 0.0f32;
            for (i, s) in sizes.iter().enumerate() {
                starts.push(pos);
                pos += s;
                ends.push(pos);
                if i + 1 < sizes.len() {
                    pos += gutters.get(i + 1).copied().unwrap_or(0.0);
                }
            }
            (starts, ends)
        };
        let (column_starts, column_ends) = axis_coords(&info.columns.sizes, &info.columns.gutters);
        let (row_starts, row_ends) = axis_coords(&info.rows.sizes, &info.rows.gutters);
        let items = info
            .items
            .iter()
            .map(|it| GridItemSpan {
                col_start: it.column_start,
                col_end: it.column_end,
                row_start: it.row_start,
                row_end: it.row_end,
            })
            .collect();
        map.insert(
            d_id,
            GridGapGeometry {
                column_starts,
                column_ends,
                row_starts,
                row_ends,
                items,
            },
        );
    }
    map
}

fn resolve_definite_real_length_for_style(value: &LengthValue, style: &ComputedStyle) -> Option<f32> {
    match value {
        LengthValue::Auto
        | LengthValue::Percentage(_)
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::FitContent(_) => None,
        LengthValue::Px(v) if *v == f64::INFINITY => None,
        other => {
            let font_size_px = zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None);
            let px = zero_style_system::computed::resolve_length(other, font_size_px, None, None);
            px.is_finite().then_some(px.max(0.0) as f32)
        }
    }
}

/// R4226（css22 §17.5.2.2 + §9.5）：float 定位前对「float 自身是 Table/InlineTable」的
/// 子树提前跑全量表布局——float 定位（step 5）早于全量表布局（step 8），float:table
/// 的表盒此时仍是 specified 宽，§17.5.2.2 used width = max(specified, min-content) 的
/// 扩宽未发生，§9.5 放置判定以未扩宽尺寸误判「放得下」。后序遍历：内层 float 表先扩，
/// 外层 float 表的列宽按扩宽后子内容度量。step 8 对同子树重跑同结果（列宽 DOM 度量，
/// 无盒宽反馈回路）。
fn pre_size_float_tables(
    b: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) {
    for child in b.children.iter_mut() {
        pre_size_float_tables(child, doc, styles, inline_fonts);
    }
    if !matches!(b.float, FloatValue::None)
        && b.node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.display, DisplayValue::Table | DisplayValue::InlineTable))
    {
        crate::table::adjust_table_layout_with_fonts(b, doc, styles, inline_fonts, None, None);
    }
}

use crate::converter::{computed_style_to_taffy, parse_grid_template_areas};
use crate::dirty::LayoutDirtyTracker;

use crate::layout_probe;
use crate::tree::{R109Wiring, build_layout_tree_with_r109};

/// b5b6cd2e9 memo 前置的 measure 内容缓存状态类型——type 别名收口 clippy
/// type_complexity（thread_local! 宏体仅接受 static 条目，别名置于块外）。
type MeasureContentCacheState = Option<(
    u64,
    std::collections::HashMap<(u64, u64, u64, u64, u64, u64), (taffy::geometry::Size<f32>, MeasureBaselines)>,
)>;

/// 9aeeebbcd 刀 9j 级联 diff 快照槽状态类型——type 别名收口 clippy
/// type_complexity（thread_local! 宏体仅接受 static 条目，别名置于块外）。
type SubtreeStateSlots = std::collections::VecDeque<(
    u64,
    crate::subtree_hash::SubtreeHashCache,
    std::collections::HashMap<zero_dom::NodeId, zero_style_system::property::ComputedStyle>,
)>;

thread_local! {
    /// 刀 L1-measure：文本测量内容缓存——键 = (text_fp, css_epoch, style_fp,
    /// kd_fp, av_fp, dom_id)，值 = (Size, MeasureBaselines)（leaf_first_
    /// baseline 前的原始基线）。css_epoch 变更（css 文本变更）或容量超限
    /// （16384）即整表重置。style_fp = ComputedStyle Debug 全量指纹（覆盖
    /// 字体/继承/全部样式字段——r1855 教训：text_fp 单独不覆盖字体变更）。
    /// 背景：taffy 内置 measure 缓存因每代树重建（NodeId 全新）失效，而文
    /// 本跨级联 eq_rate ~100%——内容键控层补救（measure 段占 compute1 的
    /// 40-70%）。
    static MEASURE_CONTENT_CACHE: std::cell::RefCell<MeasureContentCacheState> =
        const { std::cell::RefCell::new(None) };
}

use crate::types::{GridResolvedTracks, LayoutBox, LayoutResult, OverflowClip};

use zero_style_system::WritingModeValue;

// R342：float 定位/收缩与 IFC 终化逻辑抽到独立模块（2000 行规则 + Phase A 准备）。
// 通过 glob 引入保持 engine.rs 内调用点不变。
use crate::float_positioning::*;
use crate::inline_finalization::*;

// R831：abspos 后处理（adjust_fixed/absolute_to_* / stretch_fixed / resolve_abspos_against_root_cb）
// 抽出到 engine/abspos.rs（2000 行规则）。5 个自包含函数，零私有 helper 依赖；
// 经 glob 引入保持 engine.rs 内 18 处调用点不变（纯移动，零行为变化）。
// R4988：abspos.rs 超 2000 行规则续拆——尺寸/居中修正域（height 内容关键字/
// aspect-ratio 三臂/垂直 margin:auto 居中 + 既有单测）分出 abspos_sizing.rs。
pub(crate) mod abspos;
use abspos::*;
mod abspos_fragment_backfill;
mod abspos_multicol_fragment;
mod abspos_sizing;
mod anchor_pos;
pub(crate) mod inline_wrapper_box;
use abspos_sizing::*;
// R965：taffy 后处理步骤（adjust_inline_block_positions / sort_children_by_css_order /
// fix_vertical_mode_abs_pos / apply_relative_offsets* / apply_calc_size_adjustments /
// exclude_floats_from_non_bfc_auto_height / backfill_r109_anon_block_heights /
// prevent_collapse_through_min_height / clamp_percentage_max_height / resolve_relative_inset /
// apply_block_relative_percent_insets / convert_overflow_to_clip 等 15 个函数）抽出到
// engine/postprocess.rs（2000 行规则）。纯移动，零行为变化；经 glob 引入保持调用点不变。
pub(crate) mod postprocess;
use postprocess::*;
// R2513：sizing-helpers 关联函数组（apply_intrinsic_content_sizing /
// apply_flex_aspect_ratio_item_size / apply_aspect_ratio_container_cross_size /
// apply_indefinite_percent_height_to_auto / gather_replaced_html_attr_intrinsic /
// resolve_percentage_padding / is_zeroish_len）抽出到 engine/sizing.rs（2000 行规则）。
// 关联函数（无 &self），经 `Self::method(...)` 调用，impl 块随 `mod sizing;` 激活，
// 无需 glob import。纯移动，零行为变化。
mod sizing;

// R5409：visibility:collapse 多线 strut 迁移 pass（css-flexbox §4 Collapsed Items，
// flexbox-collapsed-item-horiz-002）抽出到 engine/flex_collapse.rs（2000 行规则，
// sizing.rs 已 3400+ 行）。自由函数，直接调用。
mod flex_collapse;
use flex_collapse::apply_flex_collapsed_strut_migration;

// css-values-5 §8 S2b：calc-size 非 definite 值承载槽布局期解析 pass
//（intrinsic/stretch/%/auto basis 表＋`size` 词元代换＋数学求值）。impl 块
// 随 mod 激活，Self::apply_calc_size_basis_resolution 调用。
pub(crate) mod calc_size;
// 刀⑫：stretch() 函数尺寸承载槽布局期解析 pass（css-sizing-4
// §funcdef-width-stretch：margin box 公式＋CB 定值链＋不定 % auto 回退）。
// impl 块随 mod 激活，Self::apply_stretch_func_resolution 调用。
/// 刀 k210：替换元素 height:stretch 迁移真值（margin 扣减＋frame 剥离＋min/max
/// 关键字迁移目标＋indefinite 父高退 auto 自然宽；css-sizing-4 §stretch-fit-sizing）。
mod replaced_stretch;
// 刀⑬：pub(crate)——表列宽/行高臂（table.rs）复用槽解析 helper（同 kill-switch）。
pub(crate) mod stretch_func;

/// R5245 kill-switch 读取：`ZW_R109_ANON_NOFLOAT=0` 回退 R109 匿名块片段的 float 旗标
/// 清除（pre-R5245：匿名块按映射宿主样式继承 float）。
fn r109_anon_nofloat_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_R109_ANON_NOFLOAT").as_deref() != Ok("0"))
}

/// t-p113 kill-switch 读取：`ZW_IFC_UNROUNDED_CONTENT_WIDTH=0` 回退 IFC 约束宽/高的
/// 取整层来源（pre-fix：taffy `round_layout` 累计整数取整可把文本固有宽削到内容宽
/// 以下，Phase A IFC 据此假断行）。
fn ifc_unrounded_content_width_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_IFC_UNROUNDED_CONTENT_WIDTH").as_deref() != Ok("0"))
}

/// 缓存的 taffy 布局状态 — 用于增量重算。
///
/// 保存 taffy 树、根节点和映射关系，避免每次全量重建。
pub struct CachedLayoutState {
    /// taffy 布局树。
    taffy: TaffyTree<NodeId>,
    /// taffy 根节点 ID。
    root_id: taffy::NodeId,
    /// DOM NodeId → taffy NodeId 映射。
    dom_to_taffy: HashMap<NodeId, taffy::NodeId>,
    /// taffy NodeId → DOM NodeId 反向映射。
    taffy_to_dom: HashMap<taffy::NodeId, NodeId>,
    /// R109 接线产物（仅 R109_WIRE=1 时非空），供增量 extract 复用。
    r109: R109Wiring,
}

/// 增量布局结果 — 包含布局输出和增量计算统计。
#[derive(Debug, Clone)]
pub struct IncrementalLayoutStats {
    /// 标记为脏的节点数量。
    pub dirty_node_count: usize,
    /// 是否退化为全量重算。
    pub was_full_recalc: bool,
    /// 布局计算耗时（毫秒）。
    pub layout_ms: f64,
}

/// 布局引擎 — 接收 DOM + 计算样式，输出布局盒树。
///
/// 使用 taffy 作为底层布局算法实现，支持 Block、Flexbox 和 Grid 布局。
/// 支持全量计算和增量计算两种模式。
pub struct LayoutEngine {
    /// 视口宽度。
    pub viewport_width: f32,
    /// 视口高度。
    pub viewport_height: f32,
    /// 渲染媒体类型（R1999：`Print` 时触发分页 post-process；default `Screen` = 零行为变更）。
    /// 镜像 `viewport_width/height` 接线模式：`RenderPipeline::set_media_type` 同设
    /// style_system + layout_engine，使 layout 层可判 Print 模式（cascade 已用 style_system
    /// 的 media_type，layout 此前无 media 感知——R1998 确认的缺口）。
    media_type: zero_css_parser::MediaType,
    /// Print 分页页高（px）。由 `RenderPipeline` 从 `@page { size }` 解析后注入
    /// （`set_print_page_height`），default = A4 高（`PRINT_PAGE_HEIGHT_A4`）。
    /// 仅 `media_type==Print` 时 `paginate_for_print` 消费；Screen 路径零影响。
    /// R2010：P4 @page `size` 描述符支持——页尺寸不再硬编码 A4。
    print_page_height: f32,
    /// Print 页宽（px）。R2013 layout-width-for-print：由 `@page { size }` 解析注入
    /// （`set_print_page_width`），default = A4 宽（`PRINT_PAGE_WIDTH_A4`）。Print 模式根布局
    /// containing block 宽 = `print_content_width(page_width, margin_left, margin_right)`，
    /// 使 @page size 宽度 + 水平 margin 完整生效。Screen 路径零影响（`effective_root_layout_width` 返 viewport_width）。
    print_page_width: f32,
    /// Print 分页页内容盒垂直边距（px）。R2011 P4-followup：由 `@page { margin }` 解析注入
    /// （`set_print_page_margins`），驱动分页内容区（页内容顶 = margin_top + k×page_height，
    /// 内容区高 = page_height − margin_top − margin_bottom）。default 0 = 旧行为。
    print_margin_top: f32,
    print_margin_bottom: f32,
    /// Print 页内容盒水平边距（px）。R2013 layout-width-for-print：由 `@page { margin }` 解析注入
    /// （`set_print_horizontal_margins`），与 `print_page_width` 共同决定根布局 containing block 宽。
    /// default 0 = 旧行为（页内容宽 = 页宽）。
    print_margin_left: f32,
    print_margin_right: f32,
    /// 缓存的 taffy 布局状态（可选，用于增量计算）。
    cached_state: Option<CachedLayoutState>,
    /// U1b-wiring（unified font stack）：可选 per-font 行度量提供者。
    ///
    /// `None`（默认）= 生产未注入，IFC `font_metric_provider` 字段为 None，
    /// `resolve_font_metrics_with_provider` 回退常数度量 = 零回归。`Some` 时经
    /// `compute_final_inline_layouts` 注入到 stored IFC，使 line-height:normal 走
    /// per-font 真实度量。详见 `docs/goal/rendering-compat/unified-font-stack-design.md`。
    font_metric_provider: Option<crate::inline::FontMetricProviderHandle>,
    /// 可选文本 advance 提供者；默认 `None` 保持启发式测量。
    advance_source: Option<crate::inline::AdvanceSourceHandle>,
    /// CSS font-family 到字体 ID 的独立解析表。
    font_resolver: Option<std::rc::Rc<HashMap<String, u32>>>,
}

/// R5338（css-flexbox-1 §4.2）：叶基线对换算 border 系——taffy `first_baselines.y`
/// 自 border-box 顶起算，`measure_text_content_with_baseline` 的 y 产出为内容系，
/// 补 border/padding 顶距（x 通道见 k383㉔：导出侧已 border 系，透传）。Px 顶距
/// 直取；Em/Percent/其他保守 0（基线略偏，不劣于既有合成基线；测试族用 Px/无框
/// 盒，主面无影响）。任一基线资格门未过（contain/multicol/kill-switch）→ 全轴
/// NONE（列域 x 参与同门，css-align-3 §3.1 layout containment 无基线）。
fn leaf_first_baseline_border_relative(
    styles: &HashMap<NodeId, ComputedStyle>,
    dom_id: NodeId,
    baselines: MeasureBaselines,
) -> MeasureBaselines {
    // kill-switch `ZW_FLEX_LEAF_BASELINE`（R5338，default-on）：=0 回退 taffy
    // 合成基线（border-box 底边），基线通道整体旁路（双向可判）。
    if std::env::var("ZW_FLEX_LEAF_BASELINE").as_deref() == Ok("0") {
        return MeasureBaselines::NONE;
    }
    use zero_css_parser::values::LengthValue;
    let px = |v: &LengthValue| match v {
        LengthValue::Px(p) if p.is_finite() => *p as f32,
        _ => 0.0,
    };
    let Some(style) = styles.get(&dom_id) else {
        return MeasureBaselines::NONE;
    };
    // R6923：border 宽按 tree.rs border_px 同口径闸 style——border-style none/hidden
    // 时 used 宽 = 0（CSS2 §8.5.4），computed 宽保持名义 medium。未闸则 outline:3px
    // 页（flex-align-baseline-overflow-001 span 族：outline 置宽、style 仍 none）
    // 基线被幽灵 +3 抬错（对齐恒差 3px 全族不翻）。
    use zero_style_system::property::types::BorderStyleValue;
    let border_px = |w: &LengthValue, st: &BorderStyleValue| -> f32 {
        if matches!(st, BorderStyleValue::None | BorderStyleValue::Hidden) {
            0.0
        } else {
            px(w)
        }
    };
    // css-contain-1 §3.1：layout containment（layout/content/strict）元素视作
    // 无基线，flex 对齐走 border-box 合成（contain-layout-baseline-002 族）。
    use zero_style_system::property::types::ContainComputedValue;
    if matches!(
        style.contain,
        ContainComputedValue::Strict | ContainComputedValue::Content | ContainComputedValue::Layout
    ) {
        return MeasureBaselines::NONE;
    }
    // css-align-3 baseline-export：multicol 容器基线 = 首列首行基线；ZW 列片断
    // 感知基线未实现，保守回退合成（multicol/baseline-001 族，main 隐式现状）。
    // FIXME: try_measure_fragment_segment 出列感知基线后接入。
    use zero_style_system::property::types::{ColumnCountComputedValue, ColumnWidthComputedValue};
    if !matches!(style.column_count, ColumnCountComputedValue::Auto)
        || !matches!(style.column_width, ColumnWidthComputedValue::Auto)
    {
        return MeasureBaselines::NONE;
    }
    // y 通道：内容系 → border 系（叠加 padding/border 顶距）。x 通道（刀 k383㉔
    // 列域竖排叶）导出侧已 border 系，原样透传。
    let offset = px(&style.padding_top) + border_px(&style.border_top_width, &style.border_top_style);
    MeasureBaselines {
        first: Point {
            x: baselines.first.x,
            y: baselines.first.y.map(|b| b + offset),
        },
        last: Point {
            x: baselines.last.x,
            y: baselines.last.y.map(|b| b + offset),
        },
        column_cross_size: baselines.column_cross_size,
    }
}
/// 刀 9p：sizing pass 预扫描目标位标（原 compute() 内联——全量/增量双消费提取）。
struct SizingTargets {
    intrinsic_kw_or_auto_float: bool,
    pct_height: bool,
    pct_box_side: bool,
    ar_source: bool,
    abspos: bool,
    vertical_wm: bool,
    block_kw: bool,
    caption: bool,
    flex_collapse_wrap: bool,
    calc_size: bool,
    replaced_stretch: bool,
    stretch_func: bool,
}

impl LayoutEngine {
    /// 刀 9p：sizing pass 预扫描（原 compute() 内联体——全量/增量双消费提取）。
    /// 位标 = 任一 style 命中即置位（提前收敛 break 保留原语义）。
    fn compute_sizing_targets(
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        has_img_ratio_input: bool,
    ) -> SizingTargets {
        let mut t = SizingTargets {
            intrinsic_kw_or_auto_float: false,
            pct_height: false,
            pct_box_side: false,
            ar_source: has_img_ratio_input,
            abspos: false,
            vertical_wm: false,
            block_kw: false,
            caption: false,
            flex_collapse_wrap: false,
            calc_size: false,
            replaced_stretch: false,
            stretch_func: false,
        };
        let mut any_collapse = false;
        let mut any_wrap_flex = false;
        for s in styles.values() {
            let intrinsic_kw = matches!(
                s.width,
                LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
            ) || matches!(
                s.min_width,
                LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
            ) || matches!(
                s.max_width,
                LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
            );
            let auto_float = matches!(s.width, LengthValue::Auto) && !matches!(s.float, FloatValue::None);
            if intrinsic_kw || auto_float {
                t.intrinsic_kw_or_auto_float = true;
            }
            // R695 pass 高度域 = Percentage + Stretch（sizing.rs Stretch 臂 R4086：
            // stretch 按 Percentage(100) 同链解析——block-height-006 回归实证）。
            if matches!(s.height, LengthValue::Percentage(_) | LengthValue::Stretch) {
                t.pct_height = true;
            }
            if matches!(s.margin_left, LengthValue::Percentage(_))
                || matches!(s.margin_right, LengthValue::Percentage(_))
                || matches!(s.margin_top, LengthValue::Percentage(_))
                || matches!(s.margin_bottom, LengthValue::Percentage(_))
                || matches!(s.padding_left, LengthValue::Percentage(_))
                || matches!(s.padding_right, LengthValue::Percentage(_))
                || matches!(s.padding_top, LengthValue::Percentage(_))
                || matches!(s.padding_bottom, LengthValue::Percentage(_))
            {
                t.pct_box_side = true;
            }
            if s.aspect_ratio.is_some() || s.aspect_ratio_auto {
                t.ar_source = true;
            }
            if matches!(s.position, PositionValue::Absolute | PositionValue::Fixed) {
                t.abspos = true;
            }
            if s.writing_mode != WritingModeValue::HorizontalTb {
                t.vertical_wm = true;
            }
            // R4557：块轴 content 关键字（height/min/max-height）——styles 扫描无
            // LayoutBox 书写模式上下文，保守按 height 族关键字置位；pass 内按
            // b.writing_mode 精筛。R4560 垂直臂：垂直盒的 CSS width 族（块轴本位）
            // 同样置位（height 族检查 mode 无关，垂直 block-size 别名已覆盖）。
            if matches!(s.height, LengthValue::MinContent | LengthValue::MaxContent)
                || matches!(
                    s.min_height,
                    LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
                )
                || matches!(
                    s.max_height,
                    LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
                )
                || (s.writing_mode.is_vertical_block_flow()
                    && (matches!(s.width, LengthValue::MinContent | LengthValue::MaxContent)
                        || matches!(s.min_width, LengthValue::MinContent | LengthValue::MaxContent)
                        || matches!(s.max_width, LengthValue::MinContent | LengthValue::MaxContent)))
            {
                t.block_kw = true;
            }
            // R5172：table-caption 在场（caption 宽 shrink-to-fit pass，§17.4.1）。
            if matches!(s.display, DisplayValue::TableCaption) {
                t.caption = true;
            }
            // R5409：多线 strut 迁移信号（css-flexbox §4）——collapsed item 与
            // wrap flex 容器（任一 style 命中即可，pass 内按容器精筛）。
            if matches!(s.visibility, VisibilityValue::Collapse) {
                any_collapse = true;
            }
            if matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                && !matches!(s.flex_wrap, FlexWrapValue::Nowrap)
            {
                any_wrap_flex = true;
            }
            // css-values-5 §8 S2b：calc-size 非 definite 值承载槽在场。
            if s.calc_size_slots.is_some() {
                t.calc_size = true;
            }
            // 刀⑫：stretch() 尺寸承载槽在场（css-sizing-4 §funcdef-width-stretch）。
            if s.stretch_size_slots.is_some() {
                t.stretch_func = true;
            }
            // k210：替换元素 stretch 高迁移 pass（pass 内按 is_replaced 精筛）。
            if matches!(s.height, LengthValue::Stretch) {
                t.replaced_stretch = true;
            }
            if t.intrinsic_kw_or_auto_float
                && t.pct_height
                && t.pct_box_side
                && t.ar_source
                && t.abspos
                && t.vertical_wm
                && t.block_kw
                && t.caption
                && t.calc_size
                && t.replaced_stretch
                && t.stretch_func
                && any_collapse
                && any_wrap_flex
            {
                break;
            }
        }
        t.flex_collapse_wrap = any_collapse && any_wrap_flex;
        // R4216 修正（corpus 当轮抓获）：AR 的第三源 = 替换元素 HTML width/height
        // 属性（tree.rs attr-match 设 taffy aspect_ratio，flex-aspect-ratio-img-row-006 /
        // flex-aspect-ratio-028 实证）——styles 扫描无此信号，CSS 源缺席时以一次
        // DOM 多 tag DFS 兜底（is_replaced_element_tag 同表）。
        if !t.ar_source {
            t.ar_source = !doc
                .get_elements_by_tag_names(&["img", "video", "iframe", "embed", "object", "svg", "canvas", "applet"])
                .is_empty();
        }
        t
    }

    /// 刀 9r：ensure-and-repair——递归确保 doc 子树在 taffy 中的表示完整。
    ///
    /// - 未映射节点 → converter new_leaf（父 grid areas 按需现算）+ 映射注册；
    /// - 悬挂映射（taffy 侧已销毁）→ 同路径重建；
    /// - children 序校验：doc child 序 vs taffy child 序（经 taffy_to_dom 映射）
    ///   不一致 → 孤儿 taffy 子移除（级联，Err 忽略）+ set_children 原子重排
    ///   （taffy-local 原子 API——append/mid-insert/remove 统一正确处理）。
    ///
    /// 返回该节点的 taffy NodeId；结构性修复不可行（new_leaf Err）→ None
    ///（调用方 full_recalc 全量兜底——compute() 自 doc 全量重建，干净恢复）。
    fn ensure_taffy_subtree(
        cached: &mut CachedLayoutState,
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        dom_id: NodeId,
        viewport: (f32, f32),
    ) -> Option<taffy::NodeId> {
        // 1. 本节点：已映射且存活 → 复用；悬挂/缺失 → 重建 leaf
        let t = match cached.dom_to_taffy.get(&dom_id) {
            Some(&t) if cached.taffy.style(t).is_ok() => t,
            _ => {
                let parent_areas = doc
                    .parent_node(dom_id)
                    .and_then(|p| styles.get(&p))
                    .and_then(|pcs| pcs.grid_template_areas.as_ref())
                    .map(|s| parse_grid_template_areas(s));
                let taffy_style = match styles.get(&dom_id) {
                    Some(cs) => computed_style_to_taffy(cs, parent_areas.as_ref(), viewport.0, viewport.1),
                    None => taffy::Style::default(),
                };
                let t = cached.taffy.new_leaf(taffy_style).ok()?;
                cached.dom_to_taffy.insert(dom_id, t);
                cached.taffy_to_dom.insert(t, dom_id);
                t
            }
        };
        // 2. children 序校验（doc child id 序 vs taffy child 映射 dom 序）
        let doc_children = doc.child_nodes(dom_id);
        let taffy_children = cached.taffy.children(t).unwrap_or_default();
        let taffy_child_doms: Vec<Option<NodeId>> = taffy_children
            .iter()
            .map(|tc| cached.taffy_to_dom.get(tc).copied())
            .collect();
        let children_mismatch = doc_children.len() != taffy_child_doms.len()
            || doc_children
                .iter()
                .zip(taffy_child_doms.iter())
                .any(|(d, t)| Some(*d) != *t);
        if children_mismatch {
            // 3a. 孤儿移除：taffy 子中不在 doc children 的（含已移除子树）。
            // 刀 9x-c：remove 使整棵子树的 taffy 键失效——映射（含被移除子树的
            // 后代键项）必须先行 purge，否则后续 liveness 探针（style() 索引）
            // 对失效键 panic、dom_to_taffy 亦残留幻影映射。
            let doc_set: std::collections::HashSet<NodeId> = doc_children.iter().copied().collect();
            for tc in &taffy_children {
                let keep = cached.taffy_to_dom.get(tc).is_some_and(|d| doc_set.contains(d));
                if !keep {
                    Self::purge_taffy_subtree_maps(cached, *tc);
                    let _ = cached.taffy.remove(*tc);
                }
            }
        }
        // 3b. 原子重排/增删：递归 ensure 每个 doc child（缺失者建 leaf）。
        // 刀 9x-c：**无条件递归**——本层 children 序匹配不代表更深层无结构差
        //（s421：合成伪盒生灭在 div 层，html/body 层序恒匹配，旧实现浅层
        // 早退 → 差异永不被发现，k229 钉③ append 通过系新子盒几何未被断言
        // 的假象）。mismatch 时 set_children 一次性设置完整 children 列表。
        let mut child_taffy: Vec<taffy::NodeId> = Vec::with_capacity(doc_children.len());
        for c in &doc_children {
            let ct = match Self::ensure_taffy_subtree(cached, doc, styles, *c, viewport) {
                Some(t) => t,
                None => {
                    let t = match cached.taffy.new_leaf(taffy::Style::default()) {
                        Ok(t) => t,
                        // new_leaf 失败 → ensure 失败（调用方 full_recalc 兜底）
                        Err(_) => return None,
                    };
                    cached.dom_to_taffy.insert(*c, t);
                    cached.taffy_to_dom.insert(t, *c);
                    t
                }
            };
            child_taffy.push(ct);
        }
        if children_mismatch {
            let _ = cached.taffy.set_children(t, &child_taffy);
            // 刀 9x-c：结构变异后标脏本节点——set_children/remove 不更新 taffy
            // 布局缓存，dirty=0 重排会复用陈旧几何（s421 r 读 50-vs-0：伪合成
            // 盒剥离/重注入后 d 的尺寸仍按旧子树缓存）。mark_dirty 向上传播
            // 祖先链（taffy-local 语义）→ 受影响子树 + 祖先路径重解析。
            let _ = cached.taffy.mark_dirty(t);
        }
        Some(t)
    }
    /// 刀 9x-c：purge 一棵待移除 taffy 子树的 dom↔taffy 映射（后序清键——
    /// 子节点映射随 taffy remove 整树失效，必须先于 remove 递归摘除）。
    fn purge_taffy_subtree_maps(cached: &mut CachedLayoutState, t: taffy::NodeId) {
        if let Ok(children) = cached.taffy.children(t) {
            for c in children {
                Self::purge_taffy_subtree_maps(cached, c);
            }
        }
        if let Some(d) = cached.taffy_to_dom.get(&t) {
            cached.dom_to_taffy.remove(d);
        }
        cached.taffy_to_dom.remove(&t);
        // R109 注册表同面清理（fragment/inline 锚键随节点失效）
        cached.r109.fragment_registry.retain(|k, _| *k != t);
        cached.r109.first_inline_fragments.retain(|k| *k != t);
        cached.r109.last_inline_fragments.retain(|k| *k != t);
    }

    /// 创建新的布局引擎实例。
    ///
    /// # 参数
    ///
    /// - `viewport_width` — 视口宽度（像素）
    /// - `viewport_height` — 视口高度（像素）
    pub fn new(viewport_width: f32, viewport_height: f32) -> Self {
        Self {
            viewport_width,
            viewport_height,
            media_type: zero_css_parser::MediaType::Screen,
            print_page_height: crate::print_pagination::PRINT_PAGE_HEIGHT_A4,
            print_page_width: crate::print_pagination::PRINT_PAGE_WIDTH_A4,
            print_margin_top: 0.0,
            print_margin_bottom: 0.0,
            print_margin_left: 0.0,
            print_margin_right: 0.0,
            cached_state: None,
            font_metric_provider: None,
            advance_source: None,
            font_resolver: None,
        }
    }

    /// 设置渲染媒体类型（R1999：`Print` 触发分页 post-process；镜像 `set_viewport`）。
    /// 由 `RenderPipeline::set_media_type` 调用（同设 style_system + layout_engine）。
    pub fn set_media_type(&mut self, media_type: zero_css_parser::MediaType) {
        self.media_type = media_type;
    }

    /// 设置 Print 分页页高（R2010 P4：由 `@page { size }` 解析注入；≤0 忽略保默认）。
    /// 由 `RenderPipeline` 在收集样式表后调用（页尺寸为文档级，随文档 CSS 变化）。
    pub fn set_print_page_height(&mut self, page_height: f32) {
        if page_height > 0.0 {
            self.print_page_height = page_height;
        }
    }

    /// 设置 Print 分页页内容盒垂直边距（R2011 P4-followup：由 `@page { margin }` 解析注入）。
    /// 由 `RenderPipeline` 在收集样式表后调用（与页高同源）。负值忽略保默认 0。
    pub fn set_print_page_margins(&mut self, margin_top: f32, margin_bottom: f32) {
        if margin_top >= 0.0 {
            self.print_margin_top = margin_top;
        }
        if margin_bottom >= 0.0 {
            self.print_margin_bottom = margin_bottom;
        }
    }

    /// 设置 Print 页宽（R2013 layout-width-for-print：由 `@page { size }` 解析注入）。≤0 忽略保默认 A4。
    /// 由 `RenderPipeline` 在收集样式表后调用（与页高同源）。
    pub fn set_print_page_width(&mut self, page_width: f32) {
        if page_width > 0.0 {
            self.print_page_width = page_width;
        }
    }

    /// 设置 Print 页内容盒水平边距（R2013 layout-width-for-print：由 `@page { margin }` 解析注入）。
    /// 负值忽略保默认 0。由 `RenderPipeline` 在收集样式表后调用（与垂直边距同源）。
    pub fn set_print_horizontal_margins(&mut self, margin_left: f32, margin_right: f32) {
        if margin_left >= 0.0 {
            self.print_margin_left = margin_left;
        }
        if margin_right >= 0.0 {
            self.print_margin_right = margin_right;
        }
    }

    /// 根布局 containing block 宽（R2013 layout-width-for-print）。
    ///
    /// - `Screen` 模式：`viewport_width`（旧行为，零变更）。
    /// - `Print` 模式：`print_content_width(page_width, margin_left, margin_right)` = 页内容盒宽
    ///   （default A4 宽 − 水平 margin）。使 Print 文档按页宽而非视口宽 reflow——
    ///   @page `size` 宽度 + 水平 `margin` 完整生效。退化守卫见 [`crate::print_pagination::print_content_width`]。
    pub fn effective_root_layout_width(&self) -> f32 {
        if matches!(self.media_type, zero_css_parser::MediaType::Print) {
            crate::print_pagination::print_content_width(
                self.print_page_width,
                self.print_margin_left,
                self.print_margin_right,
            )
        } else {
            self.viewport_width
        }
    }

    /// taffy 增量布局状态常驻字节估算（T79 账外域仪拍：env 门测量读数，非行为
    /// 路径）。`cached_state` 为 `None` 时 0。
    ///
    /// 口径：taffy 节点表槽位（[`TaffyTree::estimated_resident_bytes`]）+
    /// 双向映射槽位 + R109 接线表槽位（fragment registry 内嵌 Vec 槽位含）。
    pub fn estimated_state_bytes(&self) -> u64 {
        let Some(state) = &self.cached_state else {
            return 0;
        };
        fn map_cap<K, V>(m: &HashMap<K, V>) -> u64 {
            (std::mem::size_of::<K>()
                .saturating_add(std::mem::size_of::<V>())
                .saturating_mul(m.capacity())) as u64
        }
        let mut total = state.taffy.estimated_resident_bytes();
        total = total
            .saturating_add(map_cap(&state.dom_to_taffy))
            .saturating_add(map_cap(&state.taffy_to_dom));
        // R109 接线：registry 槽位 + 内嵌 Vec 槽位 + 两个集合槽位。
        total = total.saturating_add(map_cap(&state.r109.fragment_registry));
        for frags in state.r109.fragment_registry.values() {
            total = total.saturating_add((std::mem::size_of::<NodeId>().saturating_mul(frags.capacity())) as u64);
        }
        total = total
            .saturating_add((std::mem::size_of::<NodeId>().saturating_mul(state.r109.split_parents.capacity())) as u64);
        total = total.saturating_add(
            (std::mem::size_of::<NodeId>().saturating_mul(state.r109.block_mixed_parents.capacity())) as u64,
        );
        total
    }

    /// U1b-wiring（unified font stack）：注入 per-font 行度量提供者。
    ///
    /// 注入后 `compute_final_inline_layouts`（stored IFC 路径）把 provider 传给所构造的
    /// IFC，使 line-height:normal 走 per-font 真实度量（`ascent − descent + line_gap`）。
    /// **dormant 默认**：生产不调用本方法 → `None` → IFC 回退常数度量 = 零回归。
    /// 须配合 measure 路径（`measure_text_content`）同源注入以保证双路径一致（切片 B）。
    pub fn set_font_metric_provider(&mut self, provider: std::rc::Rc<dyn crate::inline::FontMetricProvider>) {
        self.font_metric_provider = Some(crate::inline::FontMetricProviderHandle(provider));
    }

    /// 注入文本 advance 提供者。
    ///
    /// 提供者沿 measure 与 stored IFC 双路径下传；未调用时继续使用启发式宽度。
    /// R4367：同步发布到 intrinsic 测量的线程本地（`publish_intrinsic_font_context`），
    /// 使 shrink-to-fit / flex / 表格 intrinsic 文本宽与 IFC measure 同源（真实 hmtx）。
    pub fn set_advance_source(&mut self, source: std::rc::Rc<dyn crate::inline::AdvanceSource>) {
        let handle = crate::inline::AdvanceSourceHandle(source);
        if let Some(resolver) = self.font_resolver.clone() {
            crate::intrinsic_sizing::publish_intrinsic_font_context(handle.clone(), resolver);
        }
        self.advance_source = Some(handle);
    }

    /// 注入 CSS font-family 到字体 ID 的解析表。
    pub fn set_font_resolver(&mut self, resolver: HashMap<String, u32>) {
        let rc = std::rc::Rc::new(resolver);
        // pipeline 先调 set_font_resolver 后调 set_advance_source；此处先发布 resolver，
        // advance 侧到齐后一并生效（publish 幂等）。
        if let Some(handle) = self.advance_source.as_ref() {
            crate::intrinsic_sizing::publish_intrinsic_font_context(handle.clone(), rc.clone());
        }
        self.font_resolver = Some(rc);
    }

    /// pass 级一次收集全文档 font overrides（所有 IFC 共享）。
    ///
    /// OPTIMIZATION: R3424-F 默认开启 advance source 后，`configure_inline_fonts`
    /// 曾每 IFC 全子树 collect overrides——morning fixture（446 个 IFC）实测
    /// layout_ms 10x 回归（6.8→72ms，collect 占 ~44ms）。提升为 pass 级一次
    /// 收集（Rc 持有，调用点生命周期内有效）。collect 条件与旧 configure 分支
    /// 一致：advance source 注入 + 非 ZW_SHAPED_FALLBACK=1 时才需要 overrides。
    fn collect_font_overrides_for_pass(
        &self,
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
    ) -> Option<std::rc::Rc<crate::font_resolution::FontOverrides>> {
        self.font_resolver.as_ref().and_then(|resolver| {
            (self.advance_source.is_some() && std::env::var("ZW_SHAPED_FALLBACK").as_deref() != Ok("1"))
                .then(|| crate::font_resolution::collect_font_overrides(doc, styles, doc.root(), resolver))
                .map(std::rc::Rc::new)
        })
    }

    fn inline_font_context<'a>(
        &'a self,
        font_overrides: &'a Option<std::rc::Rc<crate::font_resolution::FontOverrides>>,
    ) -> crate::inline_finalization::InlineFontContext<'a> {
        crate::inline_finalization::InlineFontContext {
            metric_provider: self.font_metric_provider.as_ref(),
            advance_source: self.advance_source.as_ref(),
            resolver: self.font_resolver.as_ref(),
            font_overrides: font_overrides.as_ref(),
        }
    }

    /// 计算整个文档的布局（全量）。
    ///
    /// # 流程
    ///
    /// 1. 从 DOM + 计算样式构建 taffy 树
    /// 2. 使用 taffy 计算布局
    /// 3. 从 taffy 结果中提取 LayoutBox 树
    ///
    /// # 参数
    ///
    /// - `doc` — DOM 文档
    /// - `styles` — 元素 NodeId → ComputedStyle 映射
    pub fn compute(&mut self, doc: &Document, styles: &HashMap<NodeId, ComputedStyle>) -> LayoutResult {
        self.compute_with_img_sizes(doc, styles, HashMap::new(), HashMap::new())
    }

    /// 与 `compute` 相同，但额外注入 `<img>` 的解码固有尺寸（按 DOM NodeId 索引），
    /// 供无 width/height 属性的替换元素回退到固有尺寸（DC-11）。`img_intrinsic_ratios`
    /// 为仅含宽高比、无确定固有尺寸的 SVG 信号（CSS §10.3.2），布局仅设 aspect_ratio。
    pub fn compute_with_img_sizes(
        &mut self,
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        img_intrinsic_sizes: HashMap<NodeId, (f32, f32)>,
        img_intrinsic_ratios: HashMap<NodeId, f32>,
    ) -> LayoutResult {
        self.compute_with_img_intrinsic(doc, styles, img_intrinsic_sizes, img_intrinsic_ratios, HashMap::new())
    }

    /// 与 `compute_with_img_sizes` 相同，但额外注入 no-ratio `<img>` 信号（CSS §10.3.2）。
    ///
    /// `img_intrinsic_no_ratio` 为既无确定固有尺寸也无固有宽高比的 SVG（width/height
    /// 非双绝对且无 viewBox）的真实固有维（各 Option，缺失维 None）。布局对这类 `<img>`
    /// 不设 aspect_ratio，缺失维按 default object size（宽 300 / 高 150）回退。
    pub fn compute_with_img_intrinsic(
        &mut self,
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        mut img_intrinsic_sizes: HashMap<NodeId, (f32, f32)>,
        img_intrinsic_ratios: HashMap<NodeId, f32>,
        mut img_intrinsic_no_ratio: HashMap<NodeId, (Option<f32>, Option<f32>)>,
    ) -> LayoutResult {
        // CSS Viewport 1 §4.2 (https://drafts.csswg.org/css-viewport/#zoom-property):
        // 若调用方传入未应用有效缩放的样式（如 getBoundingClientRect / 单测），按需生成缩放副本；
        // RenderPipeline 已应用 zoom_applied=true 时零分配借用。同时按节点 effective_zoom 缩放替换图固有尺寸。
        let styles_cow = zero_style_system::zoom::with_effective_zoom(styles);
        let styles: &HashMap<NodeId, ComputedStyle> = styles_cow.as_ref();
        for (nid, (w, h)) in &mut img_intrinsic_sizes {
            if let Some(st) = styles.get(nid)
                && zero_style_system::zoom::is_zoomed(st.effective_zoom)
            {
                let z = st.effective_zoom;
                *w *= z;
                *h *= z;
            }
        }
        for (nid, (w_opt, h_opt)) in &mut img_intrinsic_no_ratio {
            if let Some(st) = styles.get(nid)
                && zero_style_system::zoom::is_zoomed(st.effective_zoom)
            {
                let z = st.effective_zoom;
                if let Some(w) = w_opt {
                    *w *= z;
                }
                if let Some(h) = h_opt {
                    *h *= z;
                }
            }
        }
        let _measure_memo_guard = crate::inline_finalization::measure_memo_guard();
        // HTML 渲染 §images-3：失败且带 alt 的 img 按图标+alt 文本给固有尺寸。
        crate::broken_img_alt::fill_broken_img_alt_intrinsic_sizes(
            doc,
            styles,
            &mut img_intrinsic_sizes,
            &img_intrinsic_ratios,
            &img_intrinsic_no_ratio,
            crate::broken_img_alt::BrokenImgFontCtx {
                advance: self.advance_source.as_ref(),
                resolver: self.font_resolver.as_deref(),
                metrics: self.font_metric_provider.as_ref(),
            },
        );
        // R695 复用副本：build_layout_tree_with_r109 按值取走 img_intrinsic_sizes，
        // 此处保留一份供 apply_indefinite_percent_height_to_auto 为替换元素补设固有尺寸。
        let mut intrinsic_for_r695 = img_intrinsic_sizes.clone();
        // R4113 副本：img_intrinsic_sizes 按值传入 tree build，此处已有 intrinsic_for_r695
        // 副本供 clamp_percentage_max_height 的匿名片段替换子 auto 宽重写（§10.3.2 固有比）。
        // R4216：ratio-only img/svg 输入信号在 move 前捕获（converter 据此设 taffy
        // aspect_ratio，是 AR 子 pass 的非 CSS 源）。
        let has_img_ratio_input = !img_intrinsic_ratios.is_empty() || !img_intrinsic_no_ratio.is_empty();
        // R5408：比例信号键集（move 前捕获）。img 路径 build_img_intrinsic_all 不做
        // ratios/no_ratio 互斥（object 路径的 continue 纪律 img 缺席，pipeline/mod.rs
        // 761-769 三 map 并行 insert），no-ratio/ratio-only SVG 的 bogus 解码尺寸会同时
        // 落 sizes——clamp-transfer 臂把任何 sizes entry 当可传比会错传（visudet
        // replaced-elements-min/max-* 六案 ON/OFF A/B 定谳：no-ratio SVG 300×150 被
        // 传成 150×150）。无固有比者 CSS2 §10.4 本就不得传。
        let ratio_signal_ids: std::collections::HashSet<NodeId> = img_intrinsic_ratios
            .keys()
            .chain(img_intrinsic_no_ratio.keys())
            .copied()
            .collect();
        // 1. 构建 taffy 树（含 R109 接线产物，仅 R109_WIRE=1 时非空）
        // T112 探针量测面③：树构建计时（禁用时 None 零开销，下同）。
        // 刀 L-a 前置探针：递归子树哈希增量维护实测（ZW_SUBTREE_HASH_PROBE=文件
        // 路径时逐 compute 追加一行）。消费级联 changed set（style-system Mutex
        // 通道）→ 双层缓存增量维护（改节点 own 层 + 祖先链 sub 层）——管线 memo
        // 键的子树哈希分量成本定谳。
        //
        // 刀 9j：全量级联臂 diff-based——样式快照（每文档实例一次性克隆）+
        // PartialEq oracle（快照 vs 新 map 逐节点比较）产生真实变更集，替代
        // build_full 全页重哈希（40-160ms → diff+维护 ~6-11ms）。快照仅在变更
        // 节点写新值（克隆 ~改节点数 ≈ 0.3ms）——self-maintaining。
        thread_local! {
            // 刀 9j：per-instance LRU——gcs/rect 双通道各持不同 Document 实例，
            // 单槽缓存会在交替计算时互相踢出（instance 守卫抖动 → 每次 compute
            // bootstrap ~70-110ms 实测）。按实例保留暖缓存（容量 4，FIFO 淘汰）。
            static SUBTREE_STATE: std::cell::RefCell<SubtreeStateSlots> =
                const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
        }
        const SUBTREE_STATE_CAP: usize = 4;
        if let Ok(probe_path) = std::env::var("ZW_SUBTREE_HASH_PROBE") {
            let (ids, full) = zero_style_system::take_cascade_changed();
            let instance = doc.instance_id();
            let t0 = std::time::Instant::now();
            let (nodes_n, mode) = SUBTREE_STATE.with(|cell| {
                let mut slots = cell.borrow_mut();
                // 命中实例槽（否则新建并 LUI 淘汰最老）
                let pos = slots.iter().position(|(i, ..)| *i == instance);
                let entry = match pos {
                    Some(p) => {
                        let e = slots.remove(p).expect("position implies entry");
                        slots.push_back(e);
                        let idx = slots.len() - 1;
                        Some(idx)
                    }
                    None => {
                        slots.push_back((
                            instance,
                            crate::subtree_hash::SubtreeHashCache::empty(),
                            Default::default(),
                        ));
                        while slots.len() > SUBTREE_STATE_CAP {
                            slots.pop_front();
                        }
                        let idx = slots.len() - 1;
                        Some(idx)
                    }
                };
                let (_, cache, snap) = slots.get_mut(entry.expect("just pushed")).expect("index in range");
                let invalid = cache.instance() != instance;
                if invalid {
                    // bootstrap：每文档实例一次性（build_full 全页 own/sub + 快照克隆）
                    *cache = crate::subtree_hash::build_full(doc, styles);
                    *snap = styles.clone();
                    return (doc.node_count(), "bootstrap");
                }
                let mut changed: Vec<zero_dom::NodeId> = if full {
                    // 全量级联臂：PartialEq oracle——快照 vs 新 map 的真实变更集
                    //（full cascade 重算全量但有效差异通常仅少数节点）。
                    let mut ch: Vec<zero_dom::NodeId> = styles
                        .iter()
                        .filter(|(nid, cs)| snap.get(nid) != Some(*cs))
                        .map(|(nid, _)| *nid)
                        .collect();
                    let seen: std::collections::HashSet<zero_dom::NodeId> = ch.iter().copied().collect();
                    for v in ids {
                        let nid = zero_dom::NodeId::from_ffi(v);
                        if !seen.contains(&nid) {
                            ch.push(nid);
                        }
                    }
                    ch
                } else {
                    ids.into_iter().map(zero_dom::NodeId::from_ffi).collect()
                };
                // 快照移除面：孤儿快照项清理（doc 已不含的节点）
                if full {
                    let removed: Vec<zero_dom::NodeId> =
                        snap.keys().filter(|k| !styles.contains_key(k)).copied().collect();
                    for nid in &removed {
                        snap.remove(nid);
                    }
                }
                changed.retain(|nid| doc.get(*nid).is_some());
                let n = changed.len();
                cache.update_changed(doc, styles, &changed);
                // 快照维护：变更节点写新值（仅改节点克隆——self-maintaining）
                for nid in &changed {
                    if let Some(cs) = styles.get(nid) {
                        snap.insert(*nid, cs.clone());
                    }
                }
                (n, if full { "diff" } else { "incr" })
            });
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&probe_path) {
                use std::io::Write as _;
                let _ = writeln!(f, "[subtree-hash] mode={mode} nodes={nodes_n} ms={ms:.2}");
            }
        }
        let __probe_tree = layout_probe::stage_start();
        let (mut taffy_tree, root_id, taffy_to_dom, r109) = build_layout_tree_with_r109(
            doc,
            styles,
            self.viewport_width,
            self.viewport_height,
            img_intrinsic_sizes,
            img_intrinsic_ratios,
            img_intrinsic_no_ratio,
        );
        layout_probe::stage_end(layout_probe::StageId::Tree, __probe_tree);

        // 构建 dom→taffy 反向映射
        let dom_to_taffy: HashMap<NodeId, taffy::NodeId> =
            taffy_to_dom.iter().map(|(&t_id, &d_id)| (d_id, t_id)).collect();

        // R5498 根帧转置：根元素 vertical 时其 CB（ICB）书写模式随根传播为 vertical
        //（见 tree.rs root_cb_writing_mode）——根 available space 转置（taffy 宽=ICB
        // 物理高 / 高=ICB 物理宽，只被根节点消费，子树空间经 taffy 逐层解析不受影响），
        // 根 extract 与后处理 walk 的根父书写模式同源取 root_cb_wm。
        let root_cb_wm = crate::tree::root_cb_writing_mode(doc, styles);
        let root_frame_transposed = root_cb_wm.is_vertical_block_flow();
        let root_available_space = taffy::geometry::Size {
            width: if root_frame_transposed {
                AvailableSpace::Definite(self.viewport_height)
            } else {
                AvailableSpace::Definite(self.effective_root_layout_width())
            },
            height: if root_frame_transposed {
                AvailableSpace::Definite(self.effective_root_layout_width())
            } else {
                AvailableSpace::Definite(self.viewport_height)
            },
        };

        // 2. 计算布局
        let available_space = root_available_space;
        let font_overrides = self.collect_font_overrides_for_pass(doc, styles);
        let inline_fonts = self.inline_font_context(&font_overrides);

        // T112 探针量测面①②：首趟 compute 计时 + measure 归桶（First）。
        // 刀 L1-measure 先验：css epoch（每 compute 一次），measure 闭包内
        // 缓存判定复用。kd/av 指纹在闭包内按调用计算（约束/空间为闭包参数）。
        let mcache_epoch = zero_style_system::current_cascade_css_epoch();
        let __probe_c1 = layout_probe::stage_start();
        layout_probe::set_measure_pass(Some(layout_probe::Pass::First));
        let _ = taffy_tree.compute_layout_with_measure(
            root_id,
            available_space,
            |known_dimensions, available_space, node_id, context, _style| {
                let dom_id = match context {
                    Some(id) => *id,
                    None => return (Size::ZERO, MeasureBaselines::NONE),
                };
                // R4489：R109 匿名块片段叶按**片段级 IFC**测量（与 compute_final R3770
                // 重测/paint 同源，消除 Text-arm line_height 常数比与真实行盒的亚像素
                // 分歧）。宿主 = context 上行最近的拆分/块混排容器；intrinsic 查询与
                // kill-switch 由 try_measure_fragment_segment 内部回落 None 走旧路径。
                if let Some(item_node_ids) = r109.fragment_registry.get(&node_id) {
                    let mut host_id: Option<NodeId> = None;
                    let mut cur = Some(dom_id);
                    while let Some(id) = cur {
                        if r109.split_parents.contains(&id) || r109.block_mixed_parents.contains(&id) {
                            host_id = Some(id);
                            break;
                        }
                        cur = doc.parent_node(id);
                    }
                    if let Some(host_id) = host_id
                        && let Some((size, baseline)) = crate::inline_finalization::try_measure_fragment_segment(
                            doc,
                            styles,
                            host_id,
                            item_node_ids,
                            known_dimensions,
                            available_space,
                            inline_fonts,
                        )
                    {
                        // R6922G10c：段首行基线接入（原 FIXME「片段级测量基线未
                        // 映射」销案，inline_finalization 段测量点同款过滤器）。
                        // 段叶盒无自身 padding/border，基线原值即 taffy border 系
                        // 约定，不叠加宿主 inset（宿主层级已计）。kill-switch 与
                        // 叶通道同源（ZW_FLEX_LEAF_BASELINE，default-on）。
                        let baseline = if std::env::var("ZW_FLEX_LEAF_BASELINE").as_deref() != Ok("0") {
                            baseline
                        } else {
                            None
                        };
                        return (
                            size,
                            MeasureBaselines {
                                first: Point { x: None, y: baseline },
                                last: Point::NONE,
                                column_cross_size: None,
                            },
                        );
                    }
                }
                // 刀 L1-measure：内容键控测量缓存——键覆盖全部测量输入（文本内容+run-in
                // 前缀→text_fp；ComputedStyle Debug 全量指纹→style_fp 覆盖字体/继承/全部
                // 样式字段（r1855 教训）；css_epoch 覆盖 css 变更；约束/空间/dom_id 逐项），
                // 命中免字体度量（measure 段占 compute1 40-70%；taffy 内置缓存因每代树
                // 重建 NodeId 全新而失效——内容键控补救）。
                let text_fp = {
                    let mut h: u64 = 0xcbf29ce484222325;
                    if let Some(node) = doc.get(dom_id) {
                        match &node.kind {
                            zero_dom::NodeKind::Text(tx) => {
                                for byte in tx.content.as_bytes() {
                                    h = (h ^ *byte as u64).wrapping_mul(0x100000001b3);
                                }
                            }
                            zero_dom::NodeKind::Element(el) => {
                                for byte in el.local_name().as_bytes() {
                                    h = (h ^ *byte as u64).wrapping_mul(0x100000001b3);
                                }
                                // 刀 9p：子树文本内容纳入键——元素文本测量的实际输入是
                                // 其 inline 文本（含后代 inline 元素文本），仅 local_name
                                // 会使文本变更后 L1 命中陈旧测量（18px 旧值实测——生产
                                // 布局陈旧 bug，r1855 同类键缺失）。text_content O(subtree)
                                // 每测量调用 ~20-50µs（body ~20KB 文本），可接受。
                                let text = doc.text_content(dom_id).unwrap_or_default();
                                for byte in text.as_bytes() {
                                    h = (h ^ *byte as u64).wrapping_mul(0x100000001b3);
                                }
                            }
                            _ => {}
                        }
                    }
                    if let Some(pfx) = r109.run_in_prepended.get(&dom_id) {
                        let pfx_bits = pfx.as_ffi().to_le_bytes();
                        for byte in pfx_bits {
                            h = (h ^ u64::from(byte)).wrapping_mul(0x100000001b3);
                        }
                    }
                    h
                };
                let style_fp = {
                    let mut h: u64 = 0xcbf29ce484222325;
                    if let Some(cs) = styles.get(&dom_id) {
                        for byte in format!("{cs:?}").as_bytes() {
                            h = (h ^ *byte as u64).wrapping_mul(0x100000001b3);
                        }
                    }
                    h
                };
                let mcache_kdh = {
                    let mut h: u64 = 0xcbf29ce484222325;
                    for byte in format!("{known_dimensions:?}").as_bytes() {
                        h = (h ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
                    }
                    h
                };
                let mcache_avh = {
                    let mut h: u64 = 0xcbf29ce484222325;
                    for byte in format!("{available_space:?}").as_bytes() {
                        h = (h ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
                    }
                    h
                };
                let mcache_key = (text_fp, style_fp, mcache_epoch, mcache_kdh, mcache_avh, dom_id.as_ffi());
                let mcache_hit: Option<(taffy::geometry::Size<f32>, MeasureBaselines)> = MEASURE_CONTENT_CACHE
                    .with_borrow(|cache| {
                        cache.as_ref().and_then(|(ep0, map)| {
                            if *ep0 == mcache_epoch {
                                map.get(&mcache_key).cloned()
                            } else {
                                None
                            }
                        })
                    });
                if let Some((size, baselines_raw)) = mcache_hit {
                    let leaf_base = leaf_first_baseline_border_relative(styles, dom_id, baselines_raw);
                    return (size, leaf_base);
                }
                let (size, baselines) = measure_text_content_with_baseline(
                    doc,
                    styles,
                    dom_id,
                    known_dimensions,
                    available_space,
                    &intrinsic_for_r695,
                    inline_fonts,
                    // R4332：并入 run-in 前缀参与测量（后继块内容高含前缀首行）。
                    r109.run_in_prepended.get(&dom_id).copied(),
                    // 刀k531：taffy 侧生效固有比（img 叶 content 高传送）。
                    _style.aspect_ratio,
                );
                // 刀 L1-measure：测量结果入内容缓存（css_epoch 变更换代重置，容量
                // 16384 上限防积累）
                MEASURE_CONTENT_CACHE.with_borrow_mut(|slot| match slot.as_mut() {
                    Some((ep0, map)) if *ep0 == mcache_epoch => {
                        map.insert(mcache_key, (size, baselines));
                        if map.len() > 16384 {
                            map.clear();
                        }
                    }
                    _ => {
                        *slot = Some((
                            mcache_epoch,
                            std::collections::HashMap::from([(mcache_key, (size, baselines))]),
                        ));
                    }
                });
                let leaf_base = leaf_first_baseline_border_relative(styles, dom_id, baselines);
                (size, leaf_base)
            },
        );
        layout_probe::stage_end(layout_probe::StageId::ComputeFirst, __probe_c1);
        // sizing pass 等带内其他测量面落 measure_other（pass 标记复位）。
        layout_probe::set_measure_pass(None);

        // R5011：env-gated taffy 树 dump（transform-input 带 root-cause 工具——
        // ZW_TAFFY_TREE_DUMP=1 时输出每 taffy 节点的 position/location/size/dom 链，
        // 供 A/B 两态结构 diff 定位装配分叉）。
        if std::env::var("ZW_TAFFY_TREE_DUMP").as_deref() == Ok("1") {
            fn dump_taffy_tree<N>(
                tree: &taffy::TaffyTree<N>,
                taffy_to_dom: &HashMap<taffy::NodeId, NodeId>,
                node: taffy::NodeId,
                depth: usize,
            ) {
                let Ok(style) = tree.style(node) else { return };
                let Ok(layout) = tree.layout(node) else { return };
                let dom = taffy_to_dom
                    .get(&node)
                    .map(|d| format!("{d:?}"))
                    .unwrap_or_else(|| "-".into());
                eprintln!(
                    "TAFFY{} node={node:?} dom={dom} pos={:?} loc=({:.1},{:.1}) size=({:.1}x{:.1})",
                    "-".repeat(depth),
                    style.position,
                    layout.location.x,
                    layout.location.y,
                    layout.size.width,
                    layout.size.height,
                );
                if let Ok(kids) = tree.children(node) {
                    for kid in kids {
                        dump_taffy_tree(tree, taffy_to_dom, kid, depth + 1);
                    }
                }
            }
            dump_taffy_tree(&taffy_tree, &taffy_to_dom, root_id, 0);
        }

        // 3. 提取 LayoutBox 树（根父书写模式 = R5498 根帧转置后的有效 ICB 帧见 root_cb_wm；
        //    根 horizontal 时仍 HorizontalTb 旧行为）
        // T112 探针量测面③：首次 LayoutBox 提取计时。
        let __probe_e1 = layout_probe::stage_start();
        let mut root_box = Self::extract_layout(
            &taffy_tree,
            root_id,
            &taffy_to_dom,
            styles,
            &root_cb_wm,
            doc,
            &r109,
            false,
            false,
        );
        layout_probe::stage_end(layout_probe::StageId::ExtractFirst, __probe_e1);

        // 3.1 两趟固有宽度布局：width:max-content/min-content 的 flex/grid 容器
        // 在第一趟已塌缩为 ~0（converter MaxContent→length(0)）。此处测量其 intrinsic
        // 宽度，对可测且大于当前宽度的容器，把对应 taffy 节点宽度设为 intrinsic 并
        // mark_dirty 后重跑布局，再重新提取（其子元素按新宽度重新布局）。
        // 仅水平书写模式起步；intrinsic 不可测（如纯文本 item）的容器保持塌缩（中性）。
        // 3.2 R695（CSS §10.5）：百分比 height 在不明确包含块上 compute-to-auto。
        //     taffy 0.7 对此回退到 CB 宽度解析（非规范）。此 pass 改写 taffy style，
        //     与 3.1 共用一次重算（两者都 set_style + mark_dirty）。
        // R2091：补充 canvas/embed/object/applet 的 HTML width/height 属性固有尺寸到
        // intrinsic_for_r695。caller 的 img_intrinsic_sizes 只含 decoded img（canvas 等无解码
        // 像素），而 R2016 else 分支依赖该 map 为替换元素补设 intrinsic（解 grid/flex item
        // 中 replaced + Percentage height + indefinite CB 的 double-resolve）。本步在 tree
        // build 之后注入，tree.rs 不受影响（canvas-with-attrs 在 tree.rs:358 attr-match 分支
        // 早返，不达 line 428 img_intrinsic_sizes 查询）。
        //
        // gathered_html_attr_ids：收集这些「HTML-attr-only intrinsic」节点的 id，供 R2016
        // gate 精确锁定（仅 canvas/embed/object/applet，排除 img——img 有 decoded intrinsic，
        // 其 definite-track grid 百分比案 grid-in-table-cell-with-img 须保持 taffy 原生解析，
        // 误纳会回归）。
        // R4215（perf pullback slice 1）：sizing 子 pass 共享预扫描。三个纯样式驱动的
        // 全树 walk 子 pass（intrinsic sizing / %height→auto / %margin-padding）在无目标
        // 形态的页面上各自空转整棵 LayoutBox 树（block_layout_1000 探针实测三 walk 合计
        // ~0.15ms）。此处一次 contiguous `styles.values()` 扫描（同 R3858 预扫描量级
        // ~20µs）派生「页面是否存在目标形态」位标——判定域与各 pass 的 per-node gate
        // 同源（宽放为超集），无目标即整 pass 跳过（changed 恒 false，语义不变）：
        // - intrinsic：width/min-width/max-width content 关键字（R4149/R1018/R3925 域），
        //   或 width:auto + float（R1015 shrink-to-fit 容器臂）；
        // - %height：height:Percentage（R695 域；img intrinsic 在场时保守不跳过）；
        // - %margin/padding：任意侧 Percentage。
        // R4216 扩展（切片 2）：- AR 家族四 pass：styles aspect_ratio/aspect_ratio_auto
        //   （CSS 源）∪ ratio-only img/svg 输入（converter 的非 CSS 源）；
        //  - abspos shrink：position Absolute|Fixed（R4018/R3929 臂均在 abspos 盒上）；
        //  - vertical sizing：任一非 HorizontalTb 书写模式。
        let sizing_targets = Self::compute_sizing_targets(doc, styles, has_img_ratio_input);
        let gathered_html_attr: HashMap<zero_dom::NodeId, (f32, f32)> =
            Self::gather_replaced_html_attr_intrinsic(doc, &root_box);
        let gathered_html_attr_ids: HashSet<zero_dom::NodeId> = gathered_html_attr.keys().copied().collect();
        for (nid, size) in gathered_html_attr {
            intrinsic_for_r695.entry(nid).or_insert(size);
        }
        // R5408：clamp-transfer 臂专用清洗 map——剔除 ratio/no-ratio 信号键（bogus SVG
        // sizes entry），attr 对（R3801 content 固有）与 canvas 默认/属性固有保留。R695
        // % 高 pass 输入保持原样不受清洗影响。
        let mut intrinsic_for_clamp = intrinsic_for_r695.clone();
        for id in &ratio_signal_ids {
            intrinsic_for_clamp.remove(id);
        }
        if std::env::var("ZW_SUBTREE_HASH_TRACE").is_ok() {
            eprintln!(
                "[9q-mirror] r695-gate: pct_height={} intr_nonempty={} styles_n={}",
                sizing_targets.pct_height,
                !intrinsic_for_r695.is_empty(),
                styles.len()
            );
        }

        let changed_r695 = if sizing_targets.pct_height || !intrinsic_for_r695.is_empty() {
            Self::apply_indefinite_percent_height_to_auto(
                &mut taffy_tree,
                &root_box,
                &dom_to_taffy,
                styles,
                &intrinsic_for_r695,
                self.viewport_width,
                self.viewport_height,
                matches!(doc.quirks_mode(), zero_dom::QuirksMode::Quirks),
                &gathered_html_attr_ids,
            )
        } else {
            false
        };
        if std::env::var("ZW_SUBTREE_HASH_TRACE").is_ok() {
            eprintln!("[9q-mirror] r695-changed={}", changed_r695);
        }

        let changed_pct_padding = if sizing_targets.pct_box_side {
            Self::resolve_percentage_padding(&mut taffy_tree, &root_box, &dom_to_taffy, styles, self.viewport_width)
        } else {
            false
        };
        // R717：aspect-ratio flex item（ratio-only SVG `<img>` 或 CSS aspect-ratio 的 leaf 块）
        // 在 flex 容器内——第一趟 taffy 对 leaf 项无法从 aspect_ratio + Auto-cross 推导 main
        // 尺寸（ collapses）。此处按解析出的 cross 尺寸 + ratio 推导 main（CSS §10.3.2 + Flexbox §4.5）。
        // R4216：无 AR 源（styles aspect_ratio/aspect_ratio_auto + ratio-only img 输入）时跳过。
        let changed_ratio_img = if sizing_targets.ar_source {
            Self::apply_flex_aspect_ratio_item_size(
                &mut taffy_tree,
                &root_box,
                &dom_to_taffy,
                styles,
                doc,
                &intrinsic_for_clamp,
            ) || Self::apply_grid_aspect_ratio_item_size(&mut taffy_tree, &root_box, &dom_to_taffy, styles)
        } else {
            false
        };
        // R5409：visibility:collapse 多线 strut 迁移（css-flexbox §4 Collapsed Items，
        // flexbox-collapsed-item-horiz-002）。首趟布局即 converter strut-basis 形态
        // （=规范首趟），按 y 分组断线取 strut，patch basis→0 + height→strut 后与
        // 既有 pass 同一 re-run 组重跑。无 wrap×collapsed 页面整 pass 跳过（预扫描
        // 位标同源）；kill-switch `ZW_FLEX_COLLAPSE_STRUT_MIGRATE=0`（pass 内单读）。
        let changed_flex_collapse_strut = if sizing_targets.flex_collapse_wrap {
            apply_flex_collapsed_strut_migration(&mut taffy_tree, &root_box, &dom_to_taffy, styles)
        } else {
            false
        };
        // R1018：四趟后处理 pass 共用同一 first-pass root_box，各自独立 set taffy style。
        // 原先 `||` 短路求值会在前三趟任一 fire 时跳过 apply_intrinsic_content_sizing，
        // 致 flex 容器 shrink-to-fit / block max-content 在含 aspect-ratio/百分比 padding/不明确
        // 百分比 height 的页面失效。改为先求值再合并，确保四趟都执行。
        // R4215：无 content 关键字 / auto+float 目标形态时整 pass 跳过（预扫描位标同源）。
        let changed_intrinsic = if sizing_targets.intrinsic_kw_or_auto_float {
            Self::apply_intrinsic_content_sizing(
                &mut taffy_tree,
                &root_box,
                &dom_to_taffy,
                styles,
                doc,
                &intrinsic_for_r695,
            )
        } else {
            false
        };
        // k210：替换元素 stretch 高迁移（margin 扣减/frame 剥离/关键字迁移目标）——
        // 与 intrinsic pass 同一 re-run 组，排列其后 last-write-wins（R5178 对 Stretch
        // 高节点写 attr 回退目标，本 pass 真值覆写）。无 stretch 高页面整 pass 跳过。
        let changed_replaced_stretch = if sizing_targets.replaced_stretch {
            Self::apply_replaced_stretch_transfer(
                &mut taffy_tree,
                &root_box,
                &dom_to_taffy,
                styles,
                &intrinsic_for_r695,
            )
        } else {
            false
        };
        // R3929：全 auto 水平 inset 的 abspos 收缩适配宽度（taffy 给 0，§10.3.7 应为内容
        // shrink-to-fit）。与 intrinsic pass 同一 re-run 组（set_style+mark_dirty 后重跑 taffy）。
        // R4216：无 abspos 元素时跳过（R4018/R3929 臂均在 abspos 盒上）。
        let changed_abspos_shrink = if sizing_targets.abspos {
            Self::apply_abspos_shrink_to_fit_width(&mut taffy_tree, &root_box, &dom_to_taffy, styles, doc)
        } else {
            false
        };
        // R5172：table-caption 宽 shrink-to-fit（CSS2 §17.4.1，converter TableCaption→
        // Block 的 fill 满宽修正）。与 abspos shrink 同一 re-run 组（set_style+mark_dirty
        // 后共用重跑）。无 caption 页面整 pass 跳过（预扫描位标同源）。
        let changed_caption_shrink = if sizing_targets.caption {
            Self::apply_caption_shrink_to_fit_width(&mut taffy_tree, &root_box, &dom_to_taffy, styles, doc)
        } else {
            false
        };
        // R1544 Phase 2 layout-time（两阶段 content-size 传播）：vertical 容器把 Auto 维度
        // 的正确 content-size（Σ 子宽 / max 子高）喂回 taffy + mark_dirty，让父级 re-layout
        // 时按正确 container width 传播——解 R1545 postprocess width-set 不传播的缺口（经 taffy
        // 重跑解 vertical-in-vertical）。A/B 实测 css-writing-modes net +2（width-only，
        // 排除 float 容器；height-set 独立 env default-off 因回归）。
        // env ZW_VERTICAL_BLOCK_FLOW_LAYOUT default-on（`=0` kill-switch）；子位置仍由
        // step 12.7 postprocess（apply_vertical_block_flow）重定位。
        // R4216：无垂直书写模式时跳过。
        let changed_vertical = if sizing_targets.vertical_wm {
            crate::vertical_block_flow::apply_vertical_block_flow_sizing(
                &mut taffy_tree,
                &root_box,
                &dom_to_taffy,
                styles,
            )
        } else {
            false
        };
        // R2171：flex/grid 容器自身 cross 从 aspect-ratio + Auto-main 推导（taffy 0.12.1 gap，
        // cross 塌缩到 0 案）。driving flex-aspect-ratio-cross-size-002。kill-switch
        // ZW_AR_CONTAINER_CROSS（default-on）。
        let changed_ar_container = if sizing_targets.ar_source {
            Self::apply_aspect_ratio_container_cross_size(&mut taffy_tree, &root_box, &dom_to_taffy, styles)
        } else {
            false
        };
        // R3913：row flex 容器 cross 从 item flexed main × ratio 传递（csswg #line-sizing）。
        let changed_ar_flex_cross = if sizing_targets.ar_source {
            Self::apply_flex_cross_from_flexed_main(&mut taffy_tree, &root_box, &dom_to_taffy, styles)
                || Self::apply_flex_auto_ratio_content_transfer(&mut taffy_tree, &root_box, &dom_to_taffy, styles)
        } else {
            false
        };
        // R4557：块轴 content 关键字（height/min/max-height）内容高求解 pass——与宽轴
        // intrinsic pass 同一 re-run 组（set_style+mark_dirty 后共用重跑）。measure 闭包
        // 与重跑 measure 同源（同 fonts/intrinsics/run-in 注册表，测得值与 auto 高盒逐位
        // 一致）。
        let changed_block_kw = if sizing_targets.block_kw {
            Self::apply_block_axis_content_sizing(
                &mut taffy_tree,
                &root_box,
                &dom_to_taffy,
                styles,
                doc,
                &intrinsic_for_r695,
                |dom_id, known, available| {
                    measure_text_content(
                        doc,
                        styles,
                        dom_id,
                        known,
                        available,
                        &intrinsic_for_r695,
                        inline_fonts,
                        r109.run_in_prepended.get(&dom_id).copied(),
                    )
                },
            )
        } else {
            false
        };
        // t-p114：R4941 提升原子行内级盒（taffy abspos 表示）不计入横向 flex item 的
        // content-based main size——item 塌 0 宽（github 页脚 cookie-consent-link>button）。
        // 与上方 sizing pass 同一 re-run 组（set_style+mark_dirty 后统一重跑一次）。
        let changed_hoisted_item = Self::apply_hoisted_atomic_item_main_size(
            &mut taffy_tree,
            &root_box,
            &dom_to_taffy,
            styles,
            doc,
            |dom_id, known, available| {
                measure_text_content(
                    doc,
                    styles,
                    dom_id,
                    known,
                    available,
                    &intrinsic_for_r695,
                    inline_fonts,
                    r109.run_in_prepended.get(&dom_id).copied(),
                )
            },
        );
        // R54xx：row flex auto 条目 flex base 权威修正（apply_flex_item_base_authority，
        // 与 intrinsic/abspos shrink 等 pass 同一 re-run 组的独立前置小循环）。嵌套 flex
        // 链（.hdr→.rgt→items）外层修正后内层 laid 才残缺暴露——每轮 fire 后重跑 taffy
        // 并重提 box 树，≤3 轮收敛（trending 头部 2 层嵌套）。无缺陷形态页面首轮扫描即
        // 返回 false，零重跑。kill-switch `ZW_FLEX_BASE_AUTHORITY=0`（pass 内单读）。
        for _ in 0..3 {
            if !Self::apply_flex_item_base_authority(&mut taffy_tree, &root_box, &dom_to_taffy, styles, doc) {
                break;
            }
            // R5498 根帧转置：重跑与首趟同根 available space（转置见 root_available_space）。
            let available_space = root_available_space;
            let inline_fonts = self.inline_font_context(&font_overrides);
            // T112 探针量测面①②：authority 轮 compute 计时 + measure 归桶（Authority）。
            let __probe_ca = layout_probe::stage_start();
            layout_probe::set_measure_pass(Some(layout_probe::Pass::Authority));
            let _ = taffy_tree.compute_layout_with_measure(
                root_id,
                available_space,
                |known_dimensions, available_space, _node_id, context, _style| {
                    let dom_id = match context {
                        Some(id) => *id,
                        None => return (Size::ZERO, MeasureBaselines::NONE),
                    };
                    let (size, baselines) = measure_text_content_with_baseline(
                        doc,
                        styles,
                        dom_id,
                        known_dimensions,
                        available_space,
                        &intrinsic_for_r695,
                        inline_fonts,
                        r109.run_in_prepended.get(&dom_id).copied(),
                        // 刀k531：taffy 侧生效固有比（img 叶 content 高传送）。
                        _style.aspect_ratio,
                    );
                    (size, leaf_first_baseline_border_relative(styles, dom_id, baselines))
                },
            );
            layout_probe::stage_end(layout_probe::StageId::ComputeAuthority, __probe_ca);
            let __probe_ea = layout_probe::stage_start();
            root_box = Self::extract_layout(
                &taffy_tree,
                root_id,
                &taffy_to_dom,
                styles,
                &root_cb_wm,
                doc,
                &r109,
                false,
                false,
            );
            layout_probe::stage_end(layout_probe::StageId::ExtractAuthority, __probe_ea);
            layout_probe::set_measure_pass(None);
        }
        // css-values-5 §8 S2b：calc-size 非 definite 值承载槽布局期解析
        //（engine/calc_size.rs：basis 表 intrinsic/stretch/%/auto＋`size` 代换）。
        // 后于 base authority 循环（其门读 CSS FlexBasisValue::Auto，先行会以
        // content 基准覆写本 pass 的解析 basis；后行则 slot 解析胜出）。
        // kill-switch `ZW_CALC_SIZE_BASIS=0`（pass 内单读）。
        let changed_calc_size = if sizing_targets.calc_size {
            Self::apply_calc_size_basis_resolution(
                &mut taffy_tree,
                &root_box,
                &dom_to_taffy,
                styles,
                doc,
                self.font_metric_provider.as_ref(),
                self.viewport_width,
                self.viewport_height,
            )
        } else {
            false
        };
        // 刀⑫：stretch() 尺寸承载槽解析（engine/stretch_func.rs：margin box 公式
        // ＋CB 定值链＋不定 % auto 回退）。与 calc_size 同一 re-run 组（set_style+
        // mark_dirty 后统一重跑）。kill-switch `ZW_STRETCH_FUNC=0`（pass 内单读）。
        let changed_stretch_func = if sizing_targets.stretch_func {
            Self::apply_stretch_func_resolution(
                &mut taffy_tree,
                &root_box,
                &dom_to_taffy,
                styles,
                self.viewport_width,
                self.viewport_height,
            )
        } else {
            false
        };
        if changed_r695
            || changed_pct_padding
            || changed_ratio_img
            || changed_flex_collapse_strut
            || changed_intrinsic
            || changed_abspos_shrink
            || changed_caption_shrink
            || changed_vertical
            || changed_ar_container
            || changed_ar_flex_cross
            || changed_block_kw
            || changed_replaced_stretch
            || changed_hoisted_item
            || changed_calc_size
            || changed_stretch_func
        {
            // 重跑 taffy 布局：set_style+mark_dirty 后需重新计算受影响子树。
            // R5498 根帧转置：重跑与首趟同根 available space（转置见 root_available_space）。
            let available_space = root_available_space;
            let inline_fonts = self.inline_font_context(&font_overrides);
            // T112 探针量测面①②：合并重跑 compute 计时 + measure 归桶（Merge）。
            let __probe_cm = layout_probe::stage_start();
            layout_probe::set_measure_pass(Some(layout_probe::Pass::Merge));
            let _ = taffy_tree.compute_layout_with_measure(
                root_id,
                available_space,
                |known_dimensions, available_space, _node_id, context, _style| {
                    let dom_id = match context {
                        Some(id) => *id,
                        None => return (Size::ZERO, MeasureBaselines::NONE),
                    };
                    let (size, baselines) = measure_text_content_with_baseline(
                        doc,
                        styles,
                        dom_id,
                        known_dimensions,
                        available_space,
                        &intrinsic_for_r695,
                        inline_fonts,
                        // R4332：并入 run-in 前缀参与测量（后继块内容高含前缀首行）。
                        r109.run_in_prepended.get(&dom_id).copied(),
                        // 刀k531：taffy 侧生效固有比（img 叶 content 高传送）。
                        _style.aspect_ratio,
                    );
                    (size, leaf_first_baseline_border_relative(styles, dom_id, baselines))
                },
            );
            layout_probe::stage_end(layout_probe::StageId::ComputeMerge, __probe_cm);
            let __probe_em = layout_probe::stage_start();
            root_box = Self::extract_layout(
                &taffy_tree,
                root_id,
                &taffy_to_dom,
                styles,
                &root_cb_wm,
                doc,
                &r109,
                false,
                false,
            );
            layout_probe::stage_end(layout_probe::StageId::ExtractMerge, __probe_em);
            layout_probe::set_measure_pass(None);
        }
        // CSS 2.1 §9.4.3：position:relative 的根元素（如 <html style="position:relative">）
        // 需应用 top/left inset 偏移。非根 block-level 元素的 relative inset 由 taffy
        // 应用到 layout.location，但 taffy 0.7 对**根节点**不应用（根总在 0,0）。
        // 此处手动补上根的 relative 偏移，使根及其 abspos 后代（CB=根 padding box）
        // 整体偏移到正确视觉位置。
        if root_box.is_relative {
            let (dx, dy) = resolve_relative_inset(&root_box, styles);
            if dx != 0.0 || dy != 0.0 {
                root_box.x += dx;
                root_box.y += dy;
            }
        }

        // CSS §10.1/§9.3.2：根元素 position:absolute/fixed（无 positioned 祖先）的包含块是
        // 初始包含块（视口），其 left/top Length inset 应定位根 border-box。taffy 把根节点
        // 固定在 (0,0) 且不解析根的 position:absolute（根无父级提供 abspos CB 上下文），故
        // `<html style="position:absolute;left:50px;top:50px">` 落在 (0,0) 而非 (50,50)
        // （abspos-containing-block-initial-009b/e/f + 004a-d 簇）。仅 Px；Em/Percent 保守跳过。
        if (root_box.is_absolute || root_box.is_fixed)
            && matches!(root_box.writing_mode, WritingModeValue::HorizontalTb)
        {
            use zero_css_parser::values::LengthValue;
            if let Some(style) = root_box.node_id.and_then(|id| styles.get(&id)) {
                if let LengthValue::Px(v) = &style.left {
                    root_box.x = *v as f32;
                }
                if let LengthValue::Px(v) = &style.top {
                    root_box.y = *v as f32;
                }
            }
        }

        // R711：block-level position:relative 的**百分比** top/bottom inset 被 taffy 0.7 丢弃
        //（R715 实证：Length 与 left/right % relative inset 应用，仅 top/bottom % 不应用）。
        // 此 pass 后处理补上 top/bottom % delta（Px + 水平 % 已由 taffy 处理，无 double-count）。
        apply_block_relative_percent_insets(&mut root_box, styles, self.viewport_height);
        // CSS §10.3.3：根元素（如 <html>）margin-left/right 均为 auto 且边框盒宽度小于
        // 视口时应水平居中。taffy 对**嵌套** block 正确处理 auto margin 居中，但对**根
        // 节点**不应用（根无父级提供居中上下文，taffy 把根左对齐到 0）。此处补上根居中。
        //（display:table 的根由 shrink_table_to_block_content 在收缩后单独居中，此处跳过
        //   避免双重居中；仅水平书写模式，垂直模式块轴为 Y 不在此处理。）
        if matches!(root_box.writing_mode, WritingModeValue::HorizontalTb) {
            let root_style = root_box.node_id.and_then(|id| styles.get(&id));
            let is_table_root = root_style.is_some_and(|s| {
                matches!(
                    s.display,
                    zero_css_parser::values::DisplayValue::Table | zero_css_parser::values::DisplayValue::InlineTable
                )
            });
            let both_auto = root_style.is_some_and(|s| {
                matches!(s.margin_left, zero_css_parser::values::LengthValue::Auto)
                    && matches!(s.margin_right, zero_css_parser::values::LengthValue::Auto)
            });
            if both_auto && !is_table_root && root_box.width + 0.5 < self.viewport_width {
                let margin = (self.viewport_width - root_box.width) / 2.0;
                root_box.x = margin;
                root_box.margin_left = margin;
                root_box.margin_right = margin;
            }
        }

        // CSS §10.3.3/§10.6.3：根元素（如 <html>）的固定 margin 相对初始包含块（视口）
        // 定位 border-box。taffy 把根节点固定在 (0,0)（根无父级提供定位上下文），根的
        // 声明 margin-top/left 不被应用，致 `<html style="margin:50px">` 的边框盒落在
        // 视口原点而非 (50,50)（abspos-containing-block-initial-009a 簇）。此处补上根
        // 固定 margin 的位置偏移（auto 已由上方居中逻辑处理）。R3821：百分比 margin 亦
        // 应用——CSS §8.3 margin % 相对包含块 inline size（根 = 视口宽），WPT
        // background-root-013a（`* {margin: 1em 5%}` 含 html）实证 chromium x=40 vs 旧 ZW x=0。
        if matches!(root_box.writing_mode, WritingModeValue::HorizontalTb) {
            use zero_css_parser::values::LengthValue;
            let root_style = root_box.node_id.and_then(|id| styles.get(&id));
            if let Some(s) = root_style {
                let resolve_root_margin = |value: &LengthValue| -> Option<f32> {
                    match value {
                        LengthValue::Percentage(pct) => Some(self.viewport_width * (*pct as f32 / 100.0)),
                        _ => resolve_definite_real_length_for_style(value, s),
                    }
                };
                if let Some(px) = resolve_root_margin(&s.margin_left) {
                    root_box.x += px;
                }
                if let Some(px) = resolve_root_margin(&s.margin_top) {
                    root_box.y += px;
                }
            }
        }

        // 3.5 从 taffy 缓存中提取 flex/grid 容器的基线信息
        // taffy 内部计算了 first_baselines 但未通过公开 API 暴露，
        // 通过 cached_baselines() 补丁访问。
        LayoutEngine::extract_baselines_recursive(&taffy_tree, root_id, &taffy_to_dom, styles, &mut root_box, 0);

        // 4. 后处理：将 fixed 元素的坐标调整为视口相对
        // R4122：kill-switch `ZW_CONTAIN_FIXED_CB=0` 回退 containment-CB 门控（csswg #10544）。
        let contain_fixed_cb = std::env::var("ZW_CONTAIN_FIXED_CB").as_deref() != Ok("0");
        let root_under_containment = contain_fixed_cb
            && root_box
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(is_fixed_cb_containment);
        adjust_fixed_to_viewport(&mut root_box, 0.0, 0.0, styles, root_under_containment);

        // 5. 后处理：调整 float 元素位置
        // 5a. 先标记孤立 table-internal 元素为匿名 table 根（建立 BFC），供 adjust_float_positions 识别
        mark_anonymous_table_roots(&mut root_box, styles, false);
        // 5a.1 纯文本 float shrink-to-fit（须在 adjust_float_positions 之前，使定位用收缩后宽度）
        shrink_pure_text_floats(
            &mut root_box,
            doc,
            styles,
            self.advance_source.as_ref(),
            self.font_resolver.as_ref(),
        );
        // R4217（perf pullback slice 3）：float 在场预扫描（contiguous styles 扫描
        // ~20µs，同 R3858/R4215 量级）——无 float 页走快速路径（仅保留 R4140 unhoist +
        // BFC auto-height 重算两个无 float 亦生效的臂），跳过 Phase 1/2 float 机制逐节点
        // 空转。float 在场页走全 walk，行为零变化。
        // 5a.1.5（R5117，css-values-4 §8.5）：calc(P% ± Npx) 宽高按包含块 content
        // 尺寸消解 px 偏移——须先于 float 定位（box-sizing-content-box-002：float
        // 对 calc(50%-10px) 宽度后置修正晚于 float 摆位 → 纵叠）。abspos/fixed 子
        // 保持旧基（包含块为 positioned 祖先，本 walk 不可见）。
        apply_calc_size_adjustments(&mut root_box, styles);

        // 5a.1.5b（刀⑩，CSS 2.1 §10.1 + css-values-4 §8.5）：无 positioned 祖先的
        // absolute/fixed 子 `width/height: calc(<含 %>)` 视口-CB（ICB）全式求值——
        // converter 对嵌套 calc 塌 Dimension 0，5a.1.5 对 abspos 子无 CB 基回退自宽
        // （junk %×0+px）；扁平形 taffy 父基在父≠CB 时同错。须先于表布局（step 8）
        // 消费 table content_width。详见 abspos::resolve_abspos_calc_pct_size_against_viewport。
        // OPTIMIZATION：预扫描（R3858 同款 contiguous styles 扫描）——无 abspos/fixed
        // 元素持含 % calc 尺寸则跳过整树 walk。
        let has_abs_calc_pct_size = styles.values().any(|s| {
            matches!(s.position, PositionValue::Absolute | PositionValue::Fixed)
                && [&s.width, &s.height]
                    .iter()
                    .any(|v| matches!(v, LengthValue::Calc(e) if crate::converter::calc_expr_contains_percentage(e)))
        });
        if has_abs_calc_pct_size {
            abspos::resolve_abspos_calc_pct_size_against_viewport(
                &mut root_box,
                styles,
                self.viewport_width,
                self.viewport_height,
                false,
                root_under_containment,
            );
        }

        // 5a.1.6（R4224/R4237 返修，css-sizing-4 §7 stretch-fit）：min/max 槽与 float
        // `stretch` 的 clamp/fill 值按 CB content − 自身 margin 补差——须先于 float
        // 定位（float 摆位按修正后宽度；与上方 calc 修正同序理由）。k218：携带
        // 替换元素固有表——末段关键字尺寸终值权威臂的比源回退/attr 兜底。
        apply_stretch_fit_adjustments_with_intrinsic(&mut root_box, styles, &intrinsic_for_r695);

        // 5.2c 后处理（R4155b，css-sizing-4 §6.2 stretch）：直挂 abspos（CB=parent）的
        // `width/height: stretch`——converter Stretch→auto，taffy 走 replaced attr 回退
        //（positioned-replaced-2 canvas 0×0 应 100×100）。inset definite 侧扣除。
        // kill-switch `ZW_ABSPOS_STRETCH=0`（default-on）。
        // R-k192 序定：本 pass 先于 5a.1.7——独占双 definite inset（taffy 已解域）/
        // % inset / fixed 子域；px 可判定共享域（单 definite/双 auto）的写值随后被
        // 5a.1.7 声明解覆写终裁。旧序（本 pass 后跑）会以 taffy child.x 伪迹静态基
        // 公式与 max(0.0) 无 frame 下限覆写 5a.1.7 精确解（stretch-inline-size-001
        // got 58/63/0 形，期望 50/55/10）。
        stretch_abspos_direct_cb(&mut root_box, styles);

        // 5a.1.7（R-k191，css-sizing-4 #sizing-values abspos 域）：abspos width/height
        // 槽 stretch 按 CB padding-box − insets − margin 声明补差（taffy auto 回落
        // 塌缩；首段 walk 对 abspos 断链）。abspos 脱流，与 float 定位无序依赖；
        // 后于 5.2c（R4155b）跑，共享 px 域声明解终裁（k192 序定，见上注）。
        apply_abspos_stretch_fit_adjustments(&mut root_box, styles);

        // T112 探针量测面④：float 家族 walk 分组计时（预扫描 → exclude_floats）。
        let __probe_wf = layout_probe::stage_start();
        let page_has_float = styles.values().any(|s| !matches!(s.float, FloatValue::None));
        if page_has_float {
            // 刀⑪a/c（css-writing-modes-3 §5/§8.4 + CSS2 §10.5 转置）：vertical 容器内 float/正交
            // 子的 % 物理高（容器行内轴）解析——taffy 各臂排除 float 子树，行内基
            // indefinite → height:75% 塌 0。**definite 链两形**：① style height 非 Auto
            //（ref 页 html height:100% + body calc 模式）；② fill 链（刀⑪c）：vrl 块级
            // 盒 height = 行内轴，Auto = fill → html 600/body 584 used 值 definite
            //（006 Chromium ref 带 25%×584=146 同构）。§8.4 shrink-to-fit 容器
            //（float/abspos/inline-block）与 htb 父下正交盒不入 fill 臂。
            // **default-on**；kill-switch `ZW_VERT_CHILD_PCT_HEIGHT=0`。
            // 预扫描：页内无 % 高样式整臂跳过。先于 extent heal（heal 病域门消费
            // 解析后的 float 高）。
            if styles.values().any(|s| matches!(s.height, LengthValue::Percentage(_))) {
                crate::vertical_block_flow::resolve_vertical_child_pct_heights(&mut root_box, styles);
            }
            // 刀⑪b（CSS2 §10.3.3 块轴转置）：float 页 vertical 链块轴 extent 修复——
            // taffy max-content 排除 float 子树（R4428），vrl 混合树页根 extent 垃圾
            // （006 html 440/body 416），float 列模型与 paint 对位失真。bottom-up Σ
            // 子 margin-box（float/正交并入）+ top-down min(max-content, available)
            // 重建。病域门：混合树 + float 高已解析（见 heal_target）；须先于 float
            // 定位（列游标消费修复后的 p/体 extent）。
            // kill-switch `ZW_VERT_EXTENT_HEAL=0`。
            crate::vertical_block_flow::heal_vertical_float_page_extent(&mut root_box, styles, self.viewport_width);
            // 5a.2（R4226，css22 §17.5.2.2 + §9.5）：float 表格 sizing 预 pass——float 定位
            // （本步）早于全量表布局（step 8），float:table 的表盒此时仍是 specified 宽
            //（taffy 按 CSS width 分配），§17.5.2.2 used width = max(specified, min-content)
            // 的扩宽未发生 → float 定位以未扩宽尺寸判「放得下」贴排前序 float 旁
            //（floated-table-wider-than-specified：50px 表含 200px 子，定位用 50 贴排，
            // 应 200 放不下换到 float 下方）。本 pass 对「float 自身是 Table/InlineTable」
            // 的子树提前跑全量表布局（后序：内层 float 表先扩，外表列宽按扩宽后子度量）；
            // step 8 对同子树重跑同结果（列宽 DOM 度量，无盒宽反馈）。kill-switch
            // `ZW_FLOAT_TABLE_SIZING=0`（default-on）。
            if std::env::var("ZW_FLOAT_TABLE_SIZING").as_deref() != Ok("0") {
                let inline_fonts = self.inline_font_context(&font_overrides);
                pre_size_float_tables(&mut root_box, doc, styles, inline_fonts);
            }
            adjust_float_positions(&mut root_box, doc, styles);
        } else {
            adjust_no_float_page(&mut root_box);
        }

        // 5.2 后处理（R699 CSS §10.5.1）：非 BFC 块级元素 height:auto 时高度只计 in-flow
        // 子元素，浮动子元素显式忽略。taffy 把 float 当 in-flow block 计入父 content
        // height，致 overflow:visible 父被 float 子撑高（应塌缩）。须在 adjust_float_positions
        // 之后（float 位置已定）自底向上重算。
        exclude_floats_from_non_bfc_auto_height(&mut root_box, styles);
        layout_probe::stage_end(layout_probe::StageId::WalkFloat, __probe_wf);

        // 5.2b 后处理（R3994，css-sizing-4 §4.2 transferred size）：plain block 的
        // aspect-ratio 双 auto 传递——taffy block 布局无 auto→auto 比传递（019 塌 0），
        // 布局期 pass 又无最终宽度（floats-aspect-ratio-001 的 BFC 避让收缩在 step 5a）。
        // 本 pass 在 float 定位/收缩后按**最终 content 宽**传高（传递值与内容高取大）。
        // kill-switch `ZW_AR_TRANSFER=0`（default-on）。
        crate::aspect_ratio_transfer::transfer_aspect_ratio_height(&mut root_box, styles);

        // 5.2a-0 后处理（R5109 §8.3.1/§10.6.3）：唯一 in-flow 空块子 + block-end 框边的
        // auto 高容器，末链自折叠 margin 不计入容器高（先于 5.1 containment 收缩与
        // 5.2a 传播，使缩减量单点记录一次）。
        // T112 探针量测面④：折叠族 walk 分组计时（5.2a-0 → 5.3）。
        let __probe_wc = layout_probe::stage_start();
        strip_empty_only_child_self_collapse(&mut root_box, styles);

        // 5.2a 后处理（R1319 §8.3.1 containment 兄弟位移）：clearance containment 已把
        // cleared 元素的 trailing collapse-through 链含入其 content_height，但 taffy 此前已
        // 按「泄漏的 mb」定位后续兄弟（偏低）。位移后续兄弟 + 祖先缩高（delta 传播）。
        // 修复 margin-collapse-clear-012/013 的 #next-yellow 定位。
        shift_siblings_after_clearance_containment(&mut root_box);
        // containment 撑高只写在 clearance 容器自身。祖先 auto 高和后续兄弟仍是
        // taffy 旧值，须在缩高传播之后把增量补回去。
        grow_ancestors_after_clearance_expansion(&mut root_box);

        // 5.3 后处理（CSS §8.3.1）：min-height 溢出型块阻止末子 margin collapse-through
        // 穿透父底部。taffy 0.7 CollapsibleMarginSet 未实现此 min-height 细节，须后处理
        // 剥离穿透 margin 并上移后续兄弟（margin-collapse-min-height-001/002 簇）。
        prevent_collapse_through_min_height(&mut root_box, styles);
        layout_probe::stage_end(layout_probe::StageId::WalkCollapse, __probe_wc);

        // 5.4b 后处理（R4468）：vertical 容器 inline-level 子行内 extent 拉伸清除——
        // taffy 交换帧把 inline-level 子的物理高（行内 extent 槽）stretch 到容器 pre-restack
        // 物理宽。须先于 5.5（泄漏参照 = 5.5 收缩前的容器 content_width）与全部 IFC
        // 消费者（5.6/6.x/6.5/12）运行，从源头切断「IFC 以拉伸 LayoutBox 为测源」污染。
        crate::float_positioning::shrink_vertical_stretched_inline_extents(
            &mut root_box,
            doc,
            styles,
            self.inline_font_context(&font_overrides),
        );

        // 5.5 后处理：垂直书写模式下 width:auto 块级元素收缩到内容块轴跨度
        //（R5498 根帧转置：根父帧取 root_cb_wm——根 vertical 时根 taffy 交换帧
        // 原生 content sizing，本臂对根不再以 htb 父帧误触发）
        shrink_vertical_blocks_to_content(
            &mut root_box,
            styles,
            &root_cb_wm,
            false,
            zero_style_system::property::types::JustifyItemsValue::Normal,
        );

        // 5.6 后处理：width:auto 的 inline-block 收缩到内容宽度（shrink-to-fit，§10.3.9）
        shrink_inline_blocks_to_content(
            &mut root_box,
            doc,
            styles,
            self.inline_font_context(&font_overrides),
            &root_cb_wm,
            // R5467 缺陷 2⁹：根的 CB = ICB（css-writing-modes-3 §7.3 orthogonal
            // indefinite 链约束 = ICB 行内尺寸）——链上 auto 高层继承此值。
            Some(self.viewport_height),
        );

        // 5.7 后处理（R109 §9.2.1.1）：split inline 的匿名块片段收缩到文本宽 +
        // fragment border 边选择（首片段开放右、末片段开放左），使 inline 的
        // border/background 落在文本宽而非全宽（inline-box-001 等用例）。
        // R109 默认启用；未生成匿名块片段时 fragment_node_ids 恒 None，此步为 no-op。
        crate::r109::shrink_r109_anon_blocks(&mut root_box, doc, styles);
        // R5335：壳 frame 推进剥离（切片内容块层化，紧随片段收缩之后）。
        crate::r109::unshift_r109_slice_content_frames(&mut root_box, 0.0);

        // 6. 后处理：为包含 float 元素的容器重新测量文本，使文本环绕 float 排列
        let inline_fonts = self.inline_font_context(&font_overrides);
        remeasure_text_with_float_exclusions(&mut root_box, doc, styles, &intrinsic_for_r695, inline_fonts);

        // 6.5 后处理：为仅包含 inline 子元素的容器重新测量内容高度
        // 空 inline 元素的 line-height 贡献需要通过 IFC 正确计算
        //（R5498 根帧转置：根父帧取 root_cb_wm——根 vertical 时 viv 臂
        // R4428 对根容器按行内可用深度取 IFC max_depth，与交换帧一致）
        let mut positioned_inline_blocks = crate::NodeIdSet::default();
        remeasure_inline_only_containers(
            &mut root_box,
            doc,
            styles,
            &intrinsic_for_r695,
            &mut positioned_inline_blocks,
            inline_fonts,
            &root_cb_wm,
            false,
        );

        // 7. 后处理：CSS margin 折叠 — taffy 0.7 已内置块级 margin 折叠（CollapsibleMarginSet）
        // 不需要额外后处理

        // 8. 后处理：对 display:table 容器执行 table grid 布局
        // T112 探针量测面④：表家族 walk 分组计时（步 8 + 8.5）。
        let __probe_wt = layout_probe::stage_start();
        let inline_fonts = self.inline_font_context(&font_overrides);
        // 刀⑪d：页根 CB = ICB content 高（视口，恒 definite）——%/calc 根链门种子。
        // 刀⑬：ICB content 宽同种子（表 stretch() width 槽 % 解析门，同 §10.1）。
        crate::table::adjust_table_layout_with_fonts(
            &mut root_box,
            doc,
            styles,
            inline_fonts,
            Some(self.viewport_height),
            Some(self.viewport_width),
        );
        // R6926（k383㉝）：flex 基线组内 table 根项真基线重对齐——taffy 布局期
        // 基线消费用的伪深度（垃圾高度）在此按已调整表几何修正。
        crate::flex_table_baseline::adjust_flex_table_baseline_groups(&mut root_box, doc, styles);
        // R6944（k383㊶）：flex 基线组内 fieldset 项真基线重对齐——fieldset
        // taffy 伪基线（提取垃圾）按 HTML §15.3.12 chrome 渲染模型修正。
        crate::flex_table_baseline::adjust_flex_fieldset_baseline_groups(&mut root_box, doc, styles);

        // 8.5 后处理（R1518d V2）：table-among-floats scoped iterative fix。
        // step5 float 定位早于 step8 table layout，table shrink-to-fit 后不重跑 §9.5，
        // 致窄 table 堆在 float 下方扩容器。本 pass scoped（仅 float+table 同容器）：
        // A re-wrap 内层 float + B 重算 table 高 + C 手动 §9.5 push + D 重算容器高度。
        // env ZW_TABLE_FLOAT_ITER_V2=0 关闭（default-on）；ZW_TABLE_FLOAT_DBG 诊断。
        let inline_fonts = self.inline_font_context(&font_overrides);
        crate::table_float_fix::fix_table_among_floats(&mut root_box, doc, styles, inline_fonts);
        layout_probe::stage_end(layout_probe::StageId::WalkTable, __probe_wt);

        // 9. 后处理：对 column-count/column-width 容器执行多列布局
        // R4499：先重写 spanner 区域 inline 片段的平衡列高（ceil(行数/列数) × 平均行高
        // + is_multicol_region_fragment 旗标），multicol 定位、spanner y 与容器高写回
        // 都消费平衡后的区域高。
        let _region_balanced =
            crate::inline_finalization::balance_multicol_spanner_regions(&mut root_box, doc, styles, inline_fonts);
        crate::multicol::adjust_multicol_layout(&mut root_box, styles, doc, inline_fonts);
        // R4511：multicol 收缩后的兄弟重排（taffy 兄弟位按旧堆叠高滞留，004a-ref
        // spanner 208 应 108）——须在 resync 前跑（祖先高回收以重排后的子底为准）。
        crate::multicol::restack_siblings_after_multicol_shrink(&mut root_box, styles);
        // R5576：spanner 前置 float 视觉避让（spanner 及后继 in-flow 兄弟下移到
        // float 底之下）——float 脱流不占自然堆叠，step5 流位不知 spanner 语义。
        crate::multicol::avoid_floats_before_spanner(&mut root_box, styles, false);
        // R4502：multicol 容器高重写（spanner 平衡 y_base 写回）后，其 auto-height
        // 祖先链按 max in-flow 子底回收 taffy 旧高（div 平衡前 240 → 平衡后 180，
        // body 幻影 60px；multicol-span-all-003 底部黑带 60px 实证）。
        crate::multicol::resync_multicol_ancestor_heights(&mut root_box, styles);

        // 10. 后处理：对包含 inline-block 子元素的容器，重新定位 inline-block 元素
        // t-p116：注入字体上下文——该 pass 自建 IFC 的行断/行位须与 intrinsic 测量同源
        //（真实 advance），否则 exact-fit 容器内原子盒被启发式 advance 误折行。
        let inline_fonts = self.inline_font_context(&font_overrides);
        adjust_inline_block_positions(&mut root_box, doc, styles, &positioned_inline_blocks, inline_fonts);

        // R57 DEBUG: canvas y@step

        // 10.5 后处理：修正垂直书写模式下绝对定位元素的静态位置
        // T112 探针量测面④：abspos 族 walk 分组计时（10.5 → 11.12）。
        let __probe_wa = layout_probe::stage_start();
        fix_vertical_mode_abs_pos(&mut root_box, doc, styles);

        // R5223：水平书写模式静态位 abspos 子盒绘制度量存储（垂直臂同构，
        // abspos 盒此阶段已挂入 children）。
        fix_horizontal_static_abspos_metrics(&mut root_box, doc, styles);

        // 10.6 后处理：对 flex/grid 容器的子元素按 CSS order 排序
        // taffy 0.7 不支持 CSS order 属性，因此需要在后处理中排序。
        sort_children_by_css_order(&mut root_box, styles);

        // 11. 后处理：taffy 已对 block-level position:relative 元素应用 inset 偏移到 layout.location。
        // 但 inline-level 元素（如 <img>）由 inline layout 定位，taffy 不会处理其 relative offset。
        // 仅对 inline-level relative 元素应用偏移，避免 block-level 元素双重偏移。
        apply_relative_offsets_inline(&mut root_box, styles);

        // R1398：修正 abspos CB-border 偏移（taffy 把 positioned 祖先 border 计入 abspos loc；
        // rk503c4b 刀④ 竖排 grid 容器例外——taffy grid abspos 分支交换帧 border 已转置）。
        fix_abspos_cb_border(&mut root_box, styles);
        // R3905（CSS2 §10.3.7）：rtl CB 中全-auto inset abspos 静态位置镜像（左缘贴 CB 右缘）。
        fix_rtl_abspos_static_position(&mut root_box, styles);

        // 11.4b R5461（CSS2 §10.3.7 × Writing Modes §7.1 交换帧）：正交 htb abs 叶
        // auto 物理宽按真 CB（视口 ICB）shrink-to-fit 重解——taffy 交换帧 R5293 回灌臂
        // 把 pass1 测得的物理块轴 extent（盒高）经 known.width 反馈成水平 IFC 约束，
        // 行内 extent 塌最宽词（002 ref 臂 abs 89 vs chromium 211.48，R5455 家族）。
        // 须在 11.5 视口重解析前（右锚方程消费修正后 width）与 Final Inline Layout 前。
        abspos_sizing::resolve_orthog_abspos_shrink_to_fit(
            &mut root_box,
            doc,
            styles,
            self.inline_font_context(&font_overrides),
            self.viewport_width,
        );

        // 11.5 后处理：修正没有 positioned ancestor 的 absolute 元素的**百分比**
        // inset 与尺寸。
        // CSS 2.1 §10.1：absolute 元素无 positioned ancestor 时，containing block 是
        // 初始包含块（视口）。taffy 用静态父作为 containing block，导致 width:50% 等百分比
        // 按父宽度解析。本步骤仅重解析百分比（Length/Auto 不动），避免旧版
        // adjust_absolute_to_initial_containing_block 同时调整 x/y 与 auto 宽高导致的回归。
        // R5345：遍历起点传根盒 **border-box 原点**（含此前步骤烤入的根 margin/居中偏移）
        // ——函数约定 current_content_origin = 当前盒 border-box 原点（递归式
        // `current + border + padding + child.x`），旧传 (0,0) 时根 margin≠0 的页面
        // （blocks-025：html margin-left 1em）整条链 content origin 少算根偏移，Px
        // left/top 视口重解析臂把 fixed/abspos 子写偏 +根偏移（136 vs chromium 120），
        // 且覆盖 pass 4 adjust_fixed_to_viewport 已扣对的值。根无偏移时传值不变
        //（(0,0)），存量页面零扰动。
        let root_origin_x = root_box.x;
        let root_origin_y = root_box.y;
        adjust_absolute_pct_to_viewport(
            &mut root_box,
            root_origin_x,
            root_origin_y,
            self.viewport_width,
            self.viewport_height,
            styles,
            false,
            root_under_containment,
        );

        // 11.6 后处理：position:fixed 全-inset stretch 尺寸（CSS §10.3.18 / §10.6.4）。
        // fixed 元素 CB=视口；taffy 按 positioned 祖先 stretch 致尺寸不足。仅修 fixed
        // （位置已由 4. adjust_fixed_to_viewport 修正），不动 absolute 避旧回归。
        // R4122：containment-CB 门控下按该 CB padding-box 解析（csswg #10544）。
        stretch_fixed_to_viewport_size(
            &mut root_box,
            self.viewport_width,
            self.viewport_height,
            styles,
            root_under_containment,
            None,
        );
        // 11.6a R1139：root 元素**自身** abspos/fixed + 全 inset + auto 尺寸 → stretch to
        // viewport。stretch_fixed_to_viewport_size 只递归 children 不触 root 自身；root abspos
        // CB=视口（同 fixed 语义）stretch 安全。position-{absolute,fixed}-root-element-{flex,grid}
        // 4 案（html 全 inset，旧 height 塌缩到内容 ~65px ≠ 应 530px）。
        stretch_root_abspos_to_viewport(&mut root_box, self.viewport_width, self.viewport_height, styles);

        // 11.7 后处理：containing block = 根（positioned root）的 abspos 按根 padding-box
        // 重解析（CSS §10.1.2/§10.3.18/§10.6.4）。taffy 0.7 root quirk：根作 positioned
        // 祖先时不作 CB，误用静态父（abspos-containing-block-005/006）；R123 同谱系。
        // 仅根 positioned 时介入；非根 positioned 祖先 taffy 已正确（递归置 false 不触）。
        let root_is_positioned =
            root_box.is_absolute || root_box.is_fixed || root_box.is_relative || root_box.is_sticky;
        // R-k500（css-grid-1 §9.1）：positioned grid 容器 CB 的 absolute 后代按
        // grid-placement 求 grid area CB——轨道几何取 taffy DetailedGridInfo（R5600
        // 收集器；taffy 树于函数尾才 move 进 cached_state，此处可用）。OPTIMIZATION：
        // 仅根非 positioned 且页含 positioned 元素时收集（同 11.7a 预扫描动机）；
        // paint 侧 resolved-track 收集点复用同一 map 免二次遍历。
        let grid_gap_geometry_pre = if root_is_positioned {
            None
        } else {
            let has_positioned = styles
                .values()
                .any(|s| !matches!(s.position, zero_css_parser::values::PositionValue::Static));
            has_positioned.then(|| collect_grid_gap_geometry(&taffy_tree, &taffy_to_dom))
        };
        if root_is_positioned {
            // 先拷贝根几何到局部（避免与下方 &mut root_box 借用冲突）
            let (root_x, root_y) = (root_box.x, root_box.y);
            let (cb_origin_x, cb_origin_y) = (root_x + root_box.border_left, root_y + root_box.border_top);
            let cb_width = root_box.width - root_box.border_left - root_box.border_right;
            let cb_height = root_box.height - root_box.border_top - root_box.border_bottom;
            // R5377（CSS2 §10.3.7 过约束）：CB = 根 padding-box，方向取根元素 direction
            //（rtl 过约束忽略 left、按 right 边锚定；ltr 既有左锚口径）。
            let cb_is_rtl = root_box
                .node_id
                .and_then(|nid| styles.get(&nid))
                .is_some_and(|s| matches!(s.direction, zero_style_system::property::types::DirectionValue::Rtl));
            resolve_abspos_against_root_cb(
                &mut root_box,
                root_x,
                root_y,
                cb_origin_x,
                cb_origin_y,
                cb_width,
                cb_height,
                styles,
                true,
                cb_is_rtl,
            );
        } else {
            // 11.7a R3858：根非 positioned 时，最近 positioned 祖先为非根元素的 abspos
            // inset 重解析（CSS §10.1.2）——taffy 按静态父解析，static 中间层场景错位
            //（inline-replaced-width-015）。根 positioned 场景已由上方 root-CB pass 处理，
            // 此处不触防双应用；视口 CB（无 positioned 祖先）由 11.5 处理（cb=None 不触）。
            // OPTIMIZATION：预扫描 styles 是否含 positioned 元素——无则整棵树 CB 恒 None，
            // 走空转，直接跳过（bench-gate block_layout_1000_elements 实测无 positioned
            // 页面全树 LayoutBox 指针追踪 ~0.7ms 超预算；contiguous HashMap 扫描 ~20µs）。
            // 预扫描与 R-k500 轨道几何收集同点（外层 grid_gap_geometry_pre 声明）。
            if grid_gap_geometry_pre.is_some() {
                resolve_abspos_against_nested_cb(&mut root_box, 0.0, 0.0, None, styles, grid_gap_geometry_pre.as_ref());
            }
        }

        // 11.7a-2（k267，css-values-4 §8.1.2 calc 混合单位 + CSS2 §10.3.7/§10.6.4 定位
        // 方程）：直挂 abspos（parent 即 CB）的含 % calc inset 定位重解析——converter
        // LPA Calc 臂只保 % 项（taffy LengthPercentageAuto 无混合表示），直挂域 taffy
        // 直解丢 px 偏移（zzz-k267 探针实证：calc(50% - 25px) 渲染为纯 50%）。视口/根/
        // 隔层 nested 三域已有全式求值 pass，本 pass 补直挂缺口（R4155b 同域先例）。
        // kill-switch `ZW_ABSPOS_DIRECT_CALC_INSET=0`（default-on）。
        // OPTIMIZATION：预扫描（R3858 同款，contiguous styles 扫描 ~20µs）——无 absolute
        // 元素持含 % calc inset 则跳过整树 walk。
        let has_direct_calc_pct_inset = styles.values().any(|s| {
            matches!(s.position, PositionValue::Absolute)
                && [&s.left, &s.top, &s.right, &s.bottom]
                    .iter()
                    .any(|v| matches!(v, LengthValue::Calc(e) if crate::converter::calc_expr_contains_percentage(e)))
        });
        if has_direct_calc_pct_inset {
            abspos::reposition_abspos_direct_cb_calc_insets(
                &mut root_box,
                styles,
                self.viewport_width,
                self.viewport_height,
            );
        }

        // 11.7b R4017（CSS2 §10.3.7 static position）：block-level abspos top/bottom 均
        // auto 的垂直静态位——taffy static_position 对「前驱 in-flow 兄弟高度后续增长」
        // 用过期值（absolute-replaced-width-037 族：两行 p 兄弟按单行算，abspos 静态位
        // 偏上 18px）。本 pass 按兄弟 margin-box 底重算（幂等，等价场景零变化）。
        if !abspos::subtree_has_float(&root_box) {
            fix_abspos_static_position(&mut root_box, styles);
        }

        // 11.7c wptfyi-css 组F 布局刀2+3：position-area 区域定位（css-anchor-
        // position-1 §position-area）——锚注册收集（anchor-name → 视口几何）+
        // anchored 元素 3×3 网格区域定位（htb 第一刀）；刀3 anchor() inset 函数
        // 求值（物理边/center/百分比/fallback）。（ZW_ANCHOR_AREA=0 kill-switch）
        anchor_pos::apply_anchor_position_area(&mut root_box, styles);

        // 11.8 后处理（R1371）：abspos flex 容器（top+bottom 拉出 definite height）内替换
        // flex item 的 cross-stretch + transferred-size。taffy 在 content layout 后才解析
        // abspos 容器高度，item 布局时容器 cross 仍 indefinite → 不 stretch。env
        // ZW_ABSPOS_FLEX_RESTRETCH=0 可关闭（kill-switch，default-on）。
        let abspos_flex_restretch = std::env::var("ZW_ABSPOS_FLEX_RESTRETCH").as_deref() != Ok("0");
        if abspos_flex_restretch {
            restretch_abspos_flex_replaced_items(&mut root_box, styles, &intrinsic_for_r695);
        }
        // R4224：flex 替换 item 显式 cross:stretch 的 main 传递（LayoutBox 层）。原 R1411
        // 非 stretch 臂移除——main 解析归 sizing.rs k38448 重跑臂（`ZW_FLEX_CROSS_TRANSFER`）。
        transfer_flex_replaced_cross_stretch_main(&mut root_box, styles, &intrinsic_for_r695);

        // 11.9 R2062：abspos 垂直 margin:auto 居中（§10.6.4）。taffy 不对 positioned-ancestor-CB
        // 的 definite-height abspos（top+bottom Px + margin:auto）做垂直居中。初始 CB：
        // root positioned → root padding-box；否则 ICB（viewport）。kill-switch ZW_ABSPOS_VCENTER=0。
        // R3910：先行 fix_abspos_height_content_keyword——height 内容关键字（fit-content/
        // max-content/min-content）的 abspos 盒在 converter 被映射 length(0) 塌缩，
        // 居中方程依赖修复后的 height，故本 pass 必须在 recenter 之前执行。
        // k214：注入与 taffy auto 高同源的 measure 闭包——text-only 盒 inline 终化前
        // 无 line-box 子，subtree/R2057 直子测量皆垃圾（keyword-sizes-on-abspos 32-44），
        // 文本权威臂据此在 definite 内联尺寸下测块轴 extent。
        fix_abspos_height_content_keyword(
            &mut root_box,
            styles,
            &|dom_id, known, available| {
                measure_text_content(
                    doc,
                    styles,
                    dom_id,
                    known,
                    available,
                    &intrinsic_for_r695,
                    inline_fonts,
                    r109.run_in_prepended.get(&dom_id).copied(),
                )
            },
            (self.viewport_width, self.viewport_height),
        );
        // R4987（css-sizing-4 §5.2 transferred size·abspos 臂）：abspos + aspect-ratio
        // 三臂（definite 高→宽 / definite 宽→高 / 双 auto shrink-to-fit + max 钳回传）。
        // 须在 CB 解析（11.5/11.7）后、recenter 居中（11.9）前执行——居中方程依赖修复
        // 后尺寸。kill-switch `ZW_ABSPOS_AR=0`（default-on）。
        fix_abspos_aspect_ratio_auto_sizes(
            &mut root_box,
            doc,
            styles,
            None,
            (self.viewport_width, self.viewport_height),
        );
        let initial_cb_height = if root_is_positioned {
            (root_box.height - root_box.border_top - root_box.border_bottom).max(0.0)
        } else {
            self.viewport_height
        };
        recenter_abspos_margin_auto_vertically(
            &mut root_box,
            initial_cb_height,
            self.viewport_width,
            self.viewport_height,
            styles,
        );

        // 11.10 R5459 viv 域 float 子树容器行内轴 fill：CSS §7.1 块级盒 auto 行内尺寸 fill
        // 包含块，float 子不阻断；taffy 交换帧对此类容器不 stretch（R4428 float 子树排除域）。
        // 在 Final Inline Layout Pass 前修，使存 IFC 直接见正确 max_depth（免 paint Path B 重跑）。
        crate::vertical_block_flow::fill_viv_float_subtree_inline_axis(&mut root_box, styles);

        // 11.11 R5460 viv 域混合内容容器块轴 extent：auto block-size = fit-content，
        // 自身 IFC Σ 列宽为 viv float 排除域的 extent 下限（taffy frame-only 塌宽）。
        // 须在 11.10 fill 后（列断深度 = content_height 已可信）、R5457 float 右缘重锚
        //（apply step 12.7）前落定——float 子几何随最终 content_width 自动跟随。
        crate::vertical_block_flow::viv_mixed_content_block_extent(
            &mut root_box,
            doc,
            styles,
            self.inline_font_context(&font_overrides),
        );

        // 11.12 R5462（CSS Writing Modes §7.1 orthogonal-auto）：vertical 父下的块级
        // 正交 htb 子 auto 物理宽按 §7.1 约束（CB indefinite → ICB）shrink-to-fit 重解
        // ——taffy 交换帧测量闭包以父当前收缩宽当子行内约束，100 数塌 130（chromium
        // 780）、块轴 extent 塌 ICB fill（784 vs Σ 行高 130）。须在 Final Inline Layout
        // 前落定：存储 IFC（步 12）以新 content_width 重排，paint use_stored 直接成立。
        crate::vertical_block_flow::orthog_block_inline_axis_stf(
            &mut root_box,
            doc,
            styles,
            self.inline_font_context(&font_overrides),
            self.viewport_width,
        );
        layout_probe::stage_end(layout_probe::StageId::WalkAbspos, __probe_wa);

        // 12. 后处理：Final Inline Layout Pass（Phase A）。
        // 为含有直接文本子节点的容器计算最终行内布局并存储结果。
        // paint 系统消费存储的 IFC 结果，不再重跑 IFC。
        // T112 探针量测面④：Phase A 行内终局分组计时。
        let __probe_wp = layout_probe::stage_start();
        let mut paint_skip_set: HashSet<NodeId> = HashSet::new();
        let inline_fonts = self.inline_font_context(&font_overrides);
        let page_has_text_box_trim = styles.values().any(|s| {
            s.text_box_trim != zero_style_system::TextBoxTrimValue::None
                && !matches!(s.display, zero_style_system::DisplayValue::Inline)
        });
        let mut final_inline_context = crate::inline_finalization::FinalInlineContext::new(
            &mut paint_skip_set,
            inline_fonts,
            &positioned_inline_blocks,
        )
        .with_text_box_trim(page_has_text_box_trim);
        compute_final_inline_layouts(
            &mut root_box,
            doc,
            styles,
            &[],
            &intrinsic_for_r695,
            &mut final_inline_context,
        );
        layout_probe::stage_end(layout_probe::StageId::WalkPhaseA, __probe_wp);
        // 百分比 max-width 钳宽后的替换盒高度回传。须在 IFC 回写宽高之后，否则
        // fragment 会把固有高盖回去。kill-switch 见 replaced_pct_max。
        crate::replaced_pct_max::apply_replaced_percent_max_width_boxes(
            &mut root_box,
            doc,
            styles,
            &intrinsic_for_r695,
        );

        // 12.0a R5467 缺陷 2¹⁶（css-writing-modes-3 §7.1 viv）：vertical-in-vertical
        // 容器行内轴 extent 塌 ICB（vrl→vrl→单叶 30×20 → inner 高 800 直通）——
        // bottom-up 递归先矫内层，外层 reverse 臂（下 12.0b）读已矫值。须在
        // orthog_reverse_block_extent 之前。kill-switch `ZW_VIV_EXTENT=0`。
        crate::vertical_block_flow::orthog_viv_block_extent(
            &mut root_box,
            doc,
            styles,
            self.inline_font_context(&font_overrides),
            &root_cb_wm,
        );

        // 12.0a2 R5467 缺陷 2¹⁷/2¹⁸（css-writing-modes-3 §7.1）：viv 叶容器行内轴
        // extent 塌 ICB（writing-mode 继承→纯文本 auto 叶 chrome 塌 0，ZW 800 直
        // 通；2¹⁸ 补 span 元素子 IFC 深度域 m8 20×29.33＋definite height 单列宽域
        // m7 20×20）＋reverse 域容器行内轴 extent fold——bottom-up 递归，须在
        // orthog_viv_block_extent 之后（域 2 fold 读内层 viv 已矫高）、
        // orthog_reverse_block_extent 之前（reverse 只写块轴宽不相交）。
        // kill-switch `ZW_MIXED_EXTENT=0`。
        let mut viv_leaf_ifc_set = HashSet::new();
        crate::vertical_block_flow::orthog_mixed_block_extent(
            &mut root_box,
            doc,
            styles,
            self.inline_font_context(&font_overrides),
            &mut viv_leaf_ifc_set,
            &root_cb_wm,
        );

        // 12.0b R5467 缺陷 2（CSS Writing Modes §7.1 反向正交 vrl-in-htb）：水平父下
        // 块级竖排子 auto 物理宽 = 自身 IFC Σ 列宽（行数 × 行高，oracle 单行 20/三行
        // 60）——正交交换帧对该边无测量臂，竖排 p 物理宽塌 taffy 值 0。须在
        // compute_final 之后（列断深度 = content_height 终局可信）。kill-switch
        // `ZW_ORTHO_REVERSE_EXTENT=0`。刀⑨（css-writing-modes-3 §7.3.1/§7.3.2
        // orthogonal-auto，available-size-021/022）：行内轴自约束（CB definite 无
        // ICB 钳 / fallback 三取最小，kill-switch `ZW_ORTHO_INLINE_CLAMP=0`）——
        // `icb_inline` = 视口高（竖排子行内轴），标记集复用 2¹⁹ paint 无约束通道。
        crate::vertical_block_flow::orthog_reverse_block_extent(
            &mut root_box,
            doc,
            styles,
            self.inline_font_context(&font_overrides),
            self.viewport_height,
            &mut viv_leaf_ifc_set,
        );

        // CSS Inline Layout 3 §4.1-4.2：text-box-trim / text-box-edge 首末行裁剪。
        // 须在 compute_final 之后（存储行已落盒）、sync_clamped_abspos_geometry 之前
        // 执行，使 clamped 容器与 OOF 静态位锚定自动读取裁剪后行高。
        if page_has_text_box_trim {
            crate::text_box_trim::apply_text_box_trim(&mut root_box, doc, styles, self.font_metric_provider.as_ref());
        }

        // R5432（css-overflow-4 §block-ellipsis × CSS2 §10.3.8）：clamp 容器几何同步
        // ——taffy branch abspos 盒（无 measure 函数）的高/锚不感知 clamp cap，本
        // pass 读 compute_final 存储行盒收口（block-ellipsis-018：存储行 strut 25 vs
        // 盒高 43.65/锚 y=26 三源不一致）。须在 compute_final 之后（存储行才落盒）、
        // 其余 abspos 后处理之前（静态位域 auto/auto 与本 pass definite-bottom 域不相
        // 交，序无感）。kill-switch `ZW_CLAMP_GEOMETRY_SYNC=0`。
        abspos::sync_clamped_abspos_geometry(&mut root_box, styles);

        // R6942（css-position-3 §static-position × CSS2 §9.2.1.1）：R109 匿名片段内
        // 嵌套 OOF 后代盒回填——⑭ display 块化使嵌套 OOF（relative span > img）既无
        // taffy 盒也无 LayoutBox（R4944 提升谓词只收 inline-level 原子），getClientRects
        // 0 rects。须在 compute_final 之后（片段盒/成员表已落树）、R5166 锚消费之前
        //（回填盒在场才被锚 walk 覆盖静态位）。kill-switch
        // `ZW_R6942_FRAGMENT_OOF_BACKFILL=0` 回退。
        abspos_fragment_backfill::backfill_inline_fragment_oof_boxes(&mut root_box, doc, styles);

        // R5166（css-position-3 §static-position）：行内流 OOF 静态位锚定——须在
        // compute_final 之后（锚位由 stored IFC 断行记录）、其余 abspos 后处理链之外
        // 覆盖 taffy block-flow cursor 静态位（11.7b 的块级公式只管 block-level 前驱
        // 兄弟域，行内域由本 pass 收口）。kill-switch `ZW_OOF_INLINE_ANCHOR=0` 时锚表
        // 为空（collect 期未发条目），本 pass 空转。
        abspos::fix_abspos_inline_static_position(&mut root_box, styles, &final_inline_context.oof_static_positions);

        // R5227（CSS2 §10.3.7 × §9.2.1.1）：块容器行内内容之后的块级 abspos 垂直
        // 静态位——OOF 不触发匿名块拆分（行盒宿主几何/绘制层序维持容器 IFC），
        // 行内前驱域的静态位在此收口（须在 compute_final 之后读 stored 行盒；
        // 无前 in-flow block 兄弟盒域，R4017 块级臂之外）。
        abspos::fix_abspos_static_after_inline_content(&mut root_box, doc, styles);

        // 最终 IFC 会确定多列内文本的实际行数；在它之前回写高度会被覆盖，令父块背景
        // 过早结束。故在最终行盒确定后重测并重分列，随后由下方的祖先回填/兄弟位移统一传播。
        // https://drafts.csswg.org/css-multicol/#column-height
        let inline_fonts = self.inline_font_context(&font_overrides);
        if remeasure_multicol_text_blocks(&mut root_box, doc, styles, &intrinsic_for_r695, inline_fonts) {
            crate::multicol::adjust_multicol_layout(&mut root_box, styles, doc, inline_fonts);
            crate::multicol::restack_siblings_after_multicol_shrink(&mut root_box, styles);
        }

        // 12.1 后处理（R109 §9.2.1.1 匿名块盒高度回填，env R109_BACKFILL 默认开）：
        // compute_final 存了 inline_layout 但不回填 box height；taffy 经 ctx_node（片段
        // 首个文本节点）测匿名块盒高度，多节点/多行 run 欠计 → 容器矮 + bg 露白
        // （R935 症状 b，R938 验证）。此 pass 后序回填匿名块盒 content_height（从 IFC 行盒），
        // 并把增长 delta 加回 auto-height 祖先容器（delta 法保 margin 折叠，非重算）。
        // 详见 docs/goal/rendering-compat/r109-anonymous-block-spec.md FR-001。
        if std::env::var("R109_BACKFILL").as_deref() != Ok("0") {
            backfill_r109_anon_block_heights(&mut root_box, styles);
        }

        // R6943（css-multicol-1 §abspos-position × css-break-3）：multicol 域行内 CB
        // absolute 盒静态位/inset 落位＋内容块级行跨列碎片化——须在 R109_BACKFILL
        // 之后（行内片段盒高度＝行盒和，落位/分片的推导基）且在 adjust_multicol_
        // layout 之后（列几何终局；ZW_IFC_GROW_SHIFT 对 multicol 子树禁用，后序
        // 无重排）。主位直写：rect/hit-test 与 positioned flush（R5151）按主位消费。
        // kill-switch `ZW_R6943_ABS_FRAG=0` 回退。
        abspos_multicol_fragment::fragment_multicol_abs_content(&mut root_box, doc, styles, inline_fonts);

        // R1492/R1495：plain block + inline 子 → compute_final/remeasure 长高 box height 后，
        // 后续 in-flow 兄弟仍定位在旧 taffy 高处致重叠（wintertc `<p>` vs `<div>`）。须在
        // compute_final + backfill（高修正完成）之后跑。default-on（A/B NET 0 borders/normal-flow/
        // tables/flexbox/multicol + welcome 稳定 + wintertc/morning 重叠解 + make test 绿）；
        // multicol 子树全程禁用位移（inside_multicol 祖先上下文，避 column side-by-side 误判）。
        // kill-switch =0 关闭。
        if std::env::var("ZW_IFC_GROW_SHIFT").as_deref() != Ok("0") {
            shift_siblings_after_ifc_grow(&mut root_box, styles, false);

            // R57 DEBUG: canvas y@step
        }
        // R4210：taffy 0.7 对 block-level relative 的**正** top/bottom 实长 inset 把位移计入
        // 父 content size（后续兄弟下推、父高膨胀）——§9.4.3 修复。须在全部以「子盒 extent」
        // 为据的增高/兄弟位移 pass（R109 backfill / ZW_IFC_GROW_SHIFT 等）之后跑，否则膨胀被
        // 下游 pass 重新计入。
        compensate_block_relpos_flow_inflation(&mut root_box, styles);
        // R4995（css-flexbox §4.5 + css-sizing-4·026）：column AR 条目 transferred max
        // 钳制 + auto-ratio content-box base——后置于全部增高 pass（回填/位移）读终值。
        // kill-switch `ZW_AR_COL_CLAMP=0`（default-on）。
        crate::aspect_ratio_transfer::clamp_flex_ar_column_transferred_max(&mut root_box, None, styles);
        crate::form_layout::shrink_mixed_control_forms(&mut root_box, doc, styles);

        // R4195（css-contain-3 §containment-inline-size）：fieldset 直挂（无 form 父）
        // 页面的 legend inline-size 抑制——R4062 臂 form-gated 不可达（fieldset-only
        // 分派 gate），独立递归 pass 补齐（legend 宽 = 纯边框）。
        crate::form_layout::shrink_inline_size_legends(&mut root_box, doc, styles);

        // 12.5 后处理：修正 calc(P% ± Npx) 尺寸。
        // taffy 不支持 calc 表达式，convert 层将 calc(100% - 6px) 近似为 Percent(1.0)。
        // 此步骤根据实际百分比计算值和 px 偏移量修正最终尺寸。

        // 12.5b 后处理（R4136，css-values-4 §calc）：calc(P% ± Npx) margin 的 px 部分补齐。
        // convert 层对 margin 的 calc 只保留百分比部分（convert_length_to_lpa），px 偏移
        // 静默丢失（calc-margins-block：margin-left:calc(10%+100px) 渲染为 10%，应 10%+100px）。
        // 块流语义：margin-left px 部分推移子盒 x；margin-top px 部分推移子盒 y 及全部
        // 后续 in-flow 兄弟（margin-bottom px 部分只影响后续兄弟间距，此处随 top 对称补齐
        // 后续兄弟位移、bottom 不改自身）。
        apply_calc_margin_adjustments(&mut root_box, styles);

        // 12.6 后处理：百分比 max-height 收紧。
        // taffy 0.7 对 height:auto 的块盒不会按百分比 max-height 收紧最终高度
        // （convert 层已传 Percent，但 block 布局未在内容高度计算后再次 clamp）。
        // CSS §10.7：百分比 max-height 相对包含块高度解析；当包含块高度明确时收紧。
        // 此步骤自上而下传递「明确高度」，对百分比 max-height 的盒做收紧。
        // R588：根元素的百分比 height/min-height/max-height 相对 ICB（视口）解析。
        // 旧 cb=None 使根（如 <html>）的 height:100% 不解析 → html/body/p 百分比高度
        // 链断裂（min-height-percentage-003）。CSS §10：根元素百分比高度相对 ICB。
        // 仅根传视口高度作包含块；后代经 my_definite_content_height 链传播。
        clamp_percentage_max_height(&mut root_box, Some(self.viewport_height), styles, &intrinsic_for_r695);

        // k214：min/max_height 关键字 abspos 盒重修——上两处 clamp_percentage_max_height
        //（R2057 臂）的直子测量对 text-only 盒恒 0（inline 终化前无 line-box 子），会把
        // k214 在 11.9 前写好的正确值错帽回 frame-only（keyword-sizes-on-abspos 42-44
        // got 10 实证）。本幂等重入同源重测覆写（clamp 后唯一终权；height 关键字盒
        // R2057 不触、recenter 已消费正确值，重入仅 min/max 域生效）。
        fix_abspos_height_content_keyword(
            &mut root_box,
            styles,
            &|dom_id, known, available| {
                measure_text_content(
                    doc,
                    styles,
                    dom_id,
                    known,
                    available,
                    &intrinsic_for_r695,
                    inline_fonts,
                    r109.run_in_prepended.get(&dom_id).copied(),
                )
            },
            (self.viewport_width, self.viewport_height),
        );

        // 12.xa R5561：abspos 盒 in-flow 替换叶裸 % 尺寸终解——abspos 尺寸修形链
        //（5.2c/5a.1.7 stretch、11.9 R3910/k214 height 关键字、R4987 AR、上处 k214
        // min/max 重入唯一终权）已全部定稿，in-flow 子 % 的 taffy 首趟值是修形前
        // 基线伪影（kw-abspos canvas：stretch 族读 .cb 100、max 族读 declared 500、
        // height 关键字族读塌 0），此处按最终 CB content 重解＋autoish 对轴比传递。
        // 挂载实证：早于本点的挂法（recenter 后）会以 k214 首趟 border-box 未加
        // frame 的瞬态高为基线（pin 高轴 min-content 形 canvas 半值 5×10 实录）。
        // kill-switch `ZW_K5561=0`（default-on）。
        resolve_abspos_replaced_pct_against_final_cb(&mut root_box, styles, doc);

        // R4075（css-sizing-4 §4.2）：aspect-ratio transferred min-width 不覆盖显式
        // max-width——taffy min>max 约束表给出 200 压过 max-width:100
        //（block-aspect-ratio-022）。收回到 max。
        clamp_transferred_min_width_to_max(&mut root_box, styles);

        // 12.6.1 后处理（R5110，css-sizing-3 §5.2 + csswg #3973）：替换元素 max 侧
        // min-content/max-content 关键字钳制（converter 映射 auto 不钳制；转递/内在
        // 双臂，详见函数头）。
        clamp_replaced_min_content_keywords(&mut root_box, doc, styles);

        // 12.x R3768：跨块盒 line-clamp（css-overflow-4）。clamp 容器含 block 子时累计
        // 各子 IFC 行数定位 clamp 点、超预算子内截断、后续 in-flow 子盒跳过（几何清零 +
        // line_clamp_hidden，paint 据此跳过整子树）。须在各子 IFC 终化（compute_final_inline_
        // layouts）与 R109 回填之后（inline_layout 行几何已终态）。
        apply_cross_block_line_clamp(&mut root_box, styles, doc);

        // R5205：clamp 收缩的兄弟位移 + 祖先缩高传播——apply_cross_block_line_clamp
        // 只收缩容器自身，布局期定位的后续兄弟/祖先高需按净差修正（line-clamp-023）。
        // 须在 12.7 vertical-rl 重定位之前（HorizontalTb 兄弟位移 pass 的既定次序）。
        shift_siblings_after_clamp_shrink(&mut root_box);

        // 12.7 后处理（R1544 Phase 2）：vertical-rl/lr 容器的 block-level in-flow 子用
        // native block-flow 重定位（rl 右到左 / lr 左到右，同 y），并修正容器 block-size
        //（物理 width = Σ 子宽）。**须在所有 HorizontalTb 语义的兄弟位移/高度调整之后**
        //（shift_siblings_after_ifc_grow 会把 vertical 容器内并排子误当垂直堆叠兄弟下移，
        // 实测 V2 把 B2 下移 150px）；本 pass 收尾重定位，确保子位置最终正确。
        // 仅改物理 width（HorizontalTb 块父中不传播）+ 子位置，不动物理 height
        //（避 R1542 高度传播 net-negative 墙；height 传播由 step 3.x layout-time
        // apply_vertical_block_flow_sizing 经 taffy 重跑解，env ZW_VERTICAL_BLOCK_FLOW_LAYOUT）。
        // env ZW_VERTICAL_BLOCK_FLOW default-on（`=0` kill-switch）。
        // R4450（css-writing-modes-3 §8 #principal-flow）：根盒 writing_mode 字段
        // 对齐 principal writing mode——body 传播臂（root_cb_wm vertical、html 自身
        // computed 仍 htb）下根盒已按转置帧 extract（R5498），字段须记录实际布局帧；
        // normalize_vertical_root_extent / anchor_vrl·vlr·slr_root_* 链与根 htb 补丁
        // pass（abspos inset / auto margin 居中 / 固定 margin）皆以本字段为 gate——
        // 显式 vertical 根字段本为自身值（各 vertical 臂生效），传播页对齐显式页
        // 行为即本刀目标。root_cb_wm 经 is_vertical_block_flow gate 只会是
        // VerticalRl/Lr；writing_mode_sideways_lr 保持自身值（传播域不含 sideways）。
        if root_frame_transposed && !root_box.writing_mode.is_vertical_block_flow() {
            root_box.writing_mode = root_cb_wm.clone();
        }
        crate::vertical_block_flow::apply_vertical_block_flow(
            &mut root_box,
            styles,
            self.viewport_height,
            self.viewport_width,
            // R5498 根帧转置：根父帧同源取 root_cb_wm（根 vertical 时根亦 viv 容器，
            // 单子 viv 链 block-size Σ 收口随转置放开）。
            &root_cb_wm,
        );

        // 12.7b R5474 vertical table-cell 行内轴双计修正（chrome 口径重写 +
        // 容器链收缩）。须在 12.7 restack 后（x 链已定，只修 h/ch 链）。
        crate::table::fix_vertical_table_cell_inline_stretch(&mut root_box, styles);

        // 12.7c R5475 orthogonal forward 行内轴 stretch 伪影修正（nested-orthogonal
        // 域）。同位约束：restack 后只修 h/ch 链。
        crate::vertical_block_flow::fix_orthogonal_forward_stretch(&mut root_box, styles);

        // 12.7d R5480 orthogonal 嵌套宽度轴 fill junk 修正（宽度向姊妹刀）。
        // 同位约束：只修 w/cw 链不动 h/y。
        crate::vertical_block_flow::fix_orthogonal_cross_width_stretch(&mut root_box, styles);

        // 12.8 R1972 vertical child inline-fill（experimental，env ZW_VERTICAL_CHILD_FILL=1 开启，
        // default-off）：vertical 容器（definite inline-size）的 inf 子物理 height→填满容器
        // inline-size。区别 R1965/R1968/R1970（改容器 height 耦合 horizontal 父兄弟）：本 pass
        // 改子 height（contained 在 vertical 子树，容器 outer size 不变）。须在 apply_vertical
        // _block_flow（设容器 width + 子位置）之后。
        crate::vertical_block_flow::apply_vertical_child_inline_fill(&mut root_box, styles);

        // 12.8a VRL-STACK（anchor-position-writing-modes-001 刀）：12.7 restack
        // 重定位锚盒几何后，11.7c 锚 pass 的快照（taffy htb 堆叠几何，锚盒
        // restack 前坐标）已过期——anchor() inset/position-area 取旧缘（如
        // anchor(--a1 right) 解析到 restack 前左缘）。终末重跑锚 pass：raw
        // 声明全量重解析、pass1 锚几何重收集，幂等（css-anchor-position-1
        // §anchor-pos 锚定几何取终局值）。gate = 树内 vertical 写作模式存在
        // （htb 页 restack 不动几何，重跑冗余；prescan ~20µs 同 11.7a 口径）。
        // kill-switch ZW_VRL_ANCHOR_RERESOLVE=0（ZW_ANCHOR_AREA 门在 pass 内）。
        if std::env::var("ZW_VRL_ANCHOR_RERESOLVE").as_deref() != Ok("0")
            && styles.values().any(|s| {
                !matches!(
                    s.writing_mode,
                    zero_style_system::property::types::WritingModeValue::HorizontalTb
                )
            })
        {
            anchor_pos::apply_anchor_position_area(&mut root_box, styles);
        }

        // R4185（css-flexbox-1 §algo-cross-line step 4）：单行 flex line cross 钳制到容器
        // max cross——收尾运行（5.2b 处面板已被后续内容高 pass 重展，clamp 须在全部高度
        // 变更 pass 之后；R4185 勘察实证 5.2b 时位被重置）。
        crate::aspect_ratio_transfer::clamp_single_line_flex_cross(&mut root_box, styles);

        // 诊断（不改变布局）：对 shrink-to-fit 候选容器（inline-flex/inline-grid/float:flex/
        // float:grid 的 width:auto，或任意 flex/grid 的 width:max-content/min-content）打印
        // 测得的固有宽度 vs 当前宽度，供 flex-grid 两趟布局（见 intrinsic_sizing / 设计草图）
        // 验证测量正确性。Round A：仅测量+打印，零布局副作用。
        if std::env::var("INTRINSIC_DBG").is_ok() {
            crate::intrinsic_sizing::debug_dump_shrink_candidates(&root_box, doc, styles);
        }
        // R109（CSS2 §9.2.1.1）诊断：对 inline 含 block 子元素的元素打印其匿名块拆分片段。
        // 仅 eprintln，零布局副作用。env R109_DBG=1 启用，为后续匿名块生成接线验证结构。
        if std::env::var("R109_DBG").is_ok() {
            crate::inline_block_split::debug_dump_inline_block_splits(&root_box, doc, styles);
        }

        // R1733：终末 inline-block float 排斥（在所有重定位 pass 之后，避免被重置；R1732 教训）。
        // kill-switch ZW_BFC_INLINEBLOCK_AVOID=0。默认 on。
        if std::env::var("ZW_BFC_INLINEBLOCK_AVOID").as_deref() != Ok("0") {
            crate::float_positioning::apply_inline_block_float_avoidance(&mut root_box, styles);
        }

        // R5477：终末块级 BFC 根 float 位移校正（CSS2 §9.5 chromium FloatAvoider 语义；
        // 只校正仍与 float 重叠者，不触碰既有旁置/收缩绿域）。R5478 escaped-float 臂
        // 默认开（非 BFC 根块内 float 逃逸并入候选域，V1–V4 oracle 定谳）。kill-switch
        // ZW_BFC_ROOT_FLOAT_DISPLACE=0、ZW_BFC_ROOT_FLOAT_DISPLACE_ESCAPED=0。
        crate::bfc_root_displace::apply_bfc_root_float_displace(&mut root_box, styles);

        // R5070：终末 inline 载体右浮 CB 修正（CSS §9.5/§10.3.5 包含块 = 最近块级祖先；
        // 载体 x 终值确定后重定）。kill-switch ZW_FLOAT_CB_BLOCK=0。
        crate::float_positioning::fix_inline_carrier_right_float_abs(&mut root_box, 0.0, None, styles);

        // CSS Position 3 §staticpos-rect：top-layer 盒使用初始包含块（ICB）作为静态位置矩形。
        // 须在 apply_vertical_block_flow 等全部重定位 pass 之后运行，确保父链绝对坐标已终态。
        abspos::adjust_top_layer_icb_static_position(
            &mut root_box,
            doc,
            styles,
            self.viewport_width,
            self.viewport_height,
        );

        // R1999/R2000 Phase P1a：Print 媒体分页（独立 post-process，在所有重定位之后）。
        // gate = media_type==Print + env ZW_PRINT_PAGINATE（default-on；=0 紧急关闭）。
        // Screen 路径（默认）双重 gate 跳过 → LayoutResult 逐字段不变（零回归）。
        // R2001 P1.5：页边界分隔线由 render 路径（pipeline）从 layout extent 重算绘制，
        // 无需 LayoutResult 字段（避测试构造点 churn）。
        // 详见 docs/goal/rendering-compat/print-layout-phase-p1-spec.md。
        if matches!(self.media_type, zero_css_parser::MediaType::Print)
            && crate::print_pagination::print_paginate_enabled()
        {
            crate::print_pagination::paginate_for_print(
                &mut root_box,
                self.print_page_height,
                self.print_margin_top,
                self.print_margin_bottom,
                styles,
            );
        }

        // 刀 A'（CSS Grid §7.2.6）：grid 容器轨道 resolved used 值收集——taffy 树
        // move 进 cached_state 前逐容器读 detailed_layout_info（导出点在双轴 track
        // sizing 之后）+ Style 名集串化。display:none/未建盒容器无 detailed info →
        // 不入表，engine gCS 通道回落 computed 串化＝spec「不生成 grid 容器盒 →
        // resolved = computed」。
        // https://drafts.csswg.org/css-grid-1/#resolved-track-list
        let grid_resolved_tracks = collect_grid_resolved_tracks(&taffy_tree, &taffy_to_dom);
        // R-k500：positioned 页已在 11.7a 预收集，此处复用（taffy 树中间未被改动，
        // detailed info 同源）。
        let grid_gap_geometry =
            grid_gap_geometry_pre.unwrap_or_else(|| collect_grid_gap_geometry(&taffy_tree, &taffy_to_dom));

        // 缓存 taffy 状态用于后续增量计算
        self.cached_state = Some(CachedLayoutState {
            taffy: taffy_tree,
            root_id,
            dom_to_taffy,
            taffy_to_dom,
            r109,
        });

        // R5061：definite-width plain block + ar 传递高 max-height 终值钳（须在全部
        // auto 块高改写 pass 之后；fieldset 除外——form 域内容高语义；kill-switch 同
        // ZW_AR_TRANSFER）。
        crate::aspect_ratio_transfer::clamp_ar_definite_width_max_height(&mut root_box, doc, styles);

        // R5300：R2156 虚拟 inline 包装合成盒终末回填——须在全部盒几何/行位同步
        // pass 之后（中途插入会破坏按「原子盒为容器直子」约定的同步钩子，
        // R4234/R4941），见 engine/inline_wrapper_box.rs 模块文档。
        inline_wrapper_box::synthesize_inline_wrapper_boxes_final(&mut root_box, doc, styles);

        // R5399（CSS 2.1 §10.6.7）：BFC root auto 高终末 float 包含补扩——float 子内容高
        // 在 inline 终化（step 6+）物化，晚于 step 5 的 recompute_bfc_auto_height；此后
        // grow-only max 补扩（floats-145 蓝条整体缺失）。须在全部 float 高/行位定谳后，
        // LayoutResult 前。
        postprocess::bfc_float_containment_late(&mut root_box);

        // k227（css-sizing-4 §4.1 约束零消解）：替换元素零 preferred/cap 槽终值窄臂
        // ——inline atomic replaced 几何由 inline finalization 回填，主 walk（5a.1.6）
        // 被绕过；R5061 同位终末 pass（LayoutResult 前）。kill-switch 同 fn。
        crate::aspect_ratio_transfer::resolve_replaced_zero_constraints(&mut root_box, styles, &intrinsic_for_r695);

        // R4443（CSS2.1 附录 D / WHATWG 渲染 §the-page）：quirks html/body auto 高
        // fills ICB——chrome oracle 三案定谳（裸页 482=ICB、超高页 600=max、standards
        // 40=ZW 现状已对不进臂）；终值改写 pass（LayoutResult 前，probe flush 前使
        // 探针记录 fill 后值）。
        crate::quirks_body_fill::apply_quirks_body_fill(&mut root_box, doc, styles, self.viewport_height);

        // `text-align: -webkit-center` 块级后代水平居中：须在全部宽度/表布局/定位
        // 后处理落定后进行，避免几何被后续 pass 覆写。
        crate::block_webkit_center::apply_webkit_center_block_alignment(&mut root_box, styles);

        // T112 探针 flush：一行 layoutprobe 记录（含量测面⑤跨带样式差分），
        // 禁用短路零开销；t 与 frame 行同钟域供分析器配对。
        layout_probe::flush(doc, styles);

        LayoutResult {
            root: std::sync::Arc::new(root_box),
            viewport_width: self.viewport_width,
            viewport_height: self.viewport_height,
            paint_skip_node_ids: paint_skip_set,
            // 2¹⁹：mixed walk 标记的 viv 叶（paint IFC 列断深度不约束）。
            viv_leaf_ifc_unconstrained_node_ids: viv_leaf_ifc_set,
            grid_resolved_tracks,
            grid_gap_geometry,
        }
    }

    /// 刀 9r（structural taffy 增量树变异 v1）：doc-vs-cache 差分树变异。
    ///
    /// doc 为后置地面真相（structural mutation 已由 apply_dom_mutations_view
    /// 应用到视图 doc）。策略：
    /// 1. doc 可达节点集（Element+Text 全节点 DFS）；
    ///
    /// 刀 9s 边界收口：mid-insert 子序由 `set_children` 原子处理（taffy-local
    /// 原生 API——append/mid-insert/remove 统一正确）✓；移除面 R109 清理
    /// （fragment/inline 锚 taffy 键项按存活 retain——陈旧键项剔除）✓。
    pub fn apply_structural_tree_mutation(
        &mut self,
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        viewport: (f32, f32),
    ) -> bool {
        // 刀 9z-A4：变异失败原因探针——真页 [incr-layout] reason=mutation-failed
        // 2 次/窗（~197ms 全量回退）定位用。ZW_INNERTEXT_STAGE_FILE 惯例文件面。
        if self.viewport_width != viewport.0 || self.viewport_height != viewport.1 {
            if let Ok(path) = std::env::var("ZW_INNERTEXT_STAGE_FILE") {
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                    use std::io::Write as _;
                    let _ = writeln!(
                        f,
                        "[9x-mutfail] viewport {}x{} vs {}x{}",
                        self.viewport_width, self.viewport_height, viewport.0, viewport.1
                    );
                }
            }
            return false;
        }
        let Some(cached) = self.cached_state.as_mut() else {
            if let Ok(path) = std::env::var("ZW_INNERTEXT_STAGE_FILE") {
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                    use std::io::Write as _;
                    let _ = writeln!(f, "[9x-mutfail] cached_state-none");
                }
            }
            return false;
        };
        // 1. doc 可达节点集（Element+Text 全节点 DFS——comment/doctype 不进
        // taffy 树，与树构建一致）
        let mut doc_set: std::collections::HashSet<NodeId> = std::collections::HashSet::new();
        let mut stack = vec![doc.root()];
        while let Some(n) = stack.pop() {
            if !doc_set.insert(n) {
                continue;
            }
            for c in doc.child_nodes(n) {
                stack.push(c);
            }
        }

        // 2. 移除/悬挂面：映射清理（taffy 侧已被级联销毁的悬挂映射剔除——
        // 移动语义节点由下方 ensure 重建；doc_set 外的孤儿壳由 repair 移除）。
        // 存活探针 = taffy style(node)（Err = 节点不存在/已级联销毁）。
        cached.dom_to_taffy.retain(|k, t| {
            let alive = cached.taffy.style(*t).is_ok();
            alive && doc_set.contains(k)
        });
        cached.taffy_to_dom.retain(|t, _| cached.taffy.style(*t).is_ok());
        // 刀 9s：R109 注册表清理（taffy 键项按存活 retain——fragment/inline 锚的
        // 陈旧键项剔除；DOM 键项（split/mixed 宿主、run-in）宿主通常存活且
        // stale 命中为 no-op，保留）。
        cached
            .r109
            .fragment_registry
            .retain(|t, _| cached.taffy.style(*t).is_ok());
        cached
            .r109
            .first_inline_fragments
            .retain(|t| cached.taffy.style(*t).is_ok());
        cached
            .r109
            .last_inline_fragments
            .retain(|t| cached.taffy.style(*t).is_ok());

        // 3. ensure-and-repair：递归确保 doc 树在 taffy 中的表示完整
        //（缺建 leaf / children 序校验 + set_children 原子修复 / 孤儿移除）
        // 刀 9r-fix2：ensure 入口 = taffy 树实际根（dom_to_taffy 已映射的最浅
        // 节点——树构建的 root 为根元素而非 doc.root() 容器节点；Document 节点
        // 无 taffy 表示，误当根会建空 leaf 并 remove 掉整棵真树）。
        let root_entry = if cached.dom_to_taffy.contains_key(&doc.root()) {
            doc.root()
        } else {
            let mut found = doc.root();
            let mut stack2 = vec![doc.root()];
            while let Some(n) = stack2.pop() {
                if cached.dom_to_taffy.contains_key(&n) {
                    found = n;
                    break;
                }
                for c in doc.child_nodes(n) {
                    stack2.push(c);
                }
            }
            found
        };
        let Some(root_t) = Self::ensure_taffy_subtree(cached, doc, styles, root_entry, viewport) else {
            if let Ok(path) = std::env::var("ZW_INNERTEXT_STAGE_FILE") {
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                    use std::io::Write as _;
                    let _ = writeln!(
                        f,
                        "[9x-mutfail] ensure-none root_entry_mapped={}",
                        cached.dom_to_taffy.contains_key(&root_entry)
                    );
                }
            }
            return false;
        };
        if std::env::var("ZW_SUBTREE_HASH_TRACE").is_ok() {
            let mut desc = String::new();
            let mut st = vec![doc.root()];
            while let Some(n) = st.pop() {
                if let Some(node) = doc.get(n) {
                    if node.synthetic {
                        desc.push_str(&format!(" SYN({})", doc.child_nodes(n).len()));
                        continue;
                    }
                    if let zero_dom::NodeKind::Element(e) = &node.kind {
                        desc.push_str(&format!(" {}[{}ch]", e.local_name(), doc.child_nodes(n).len()));
                    }
                }
                for c in doc.child_nodes(n) {
                    st.push(c);
                }
            }
            eprintln!(
                "[9x-mut] doc_set={} map={} tree:{} doc:{}",
                doc_set.len(),
                cached.dom_to_taffy.len(),
                cached.taffy_to_dom.len(),
                desc
            );
        }
        // 根 id 同步（doc 重建后根为新 NodeId——ensure 已建/已映射，此处仅同步）
        cached.root_id = root_t;
        true
    }

    /// 增量布局计算 — 只重算脏节点及其祖先路径。
    ///
    /// 复用缓存的 taffy 树，通过 taffy 的 `mark_dirty` 机制
    /// 仅重算受影响子树的布局。刀 9r：structural 批先经
    /// [`Self::apply_structural_tree_mutation`] 差分树变异，再走本路径。
    ///
    /// # 参数
    ///
    /// - `doc` — DOM 文档
    /// - `styles` — 元素 NodeId → ComputedStyle 映射
    /// - `dirty_tracker` — 脏节点追踪器（消耗性，调用后清空）
    ///
    /// # 返回值
    ///
    /// 返回 (LayoutResult, IncrementalLayoutStats)。
    /// 如果无缓存状态或需要全量重算，退化为 `compute()`。
    pub fn compute_incremental(
        &mut self,
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        dirty_tracker: &mut LayoutDirtyTracker,
        img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    ) -> (LayoutResult, IncrementalLayoutStats) {
        let use_start = std::time::Instant::now();
        // 如果需要全量重算或无缓存，退化为全量计算
        if dirty_tracker.is_full_recalc() || self.cached_state.is_none() {
            let was_full = dirty_tracker.is_full_recalc() || self.cached_state.is_none();
            let dirty_count = dirty_tracker.dirty_count();
            dirty_tracker.clear();
            let result = self.compute(doc, styles);
            let layout_ms = use_start.elapsed().as_secs_f64() * 1000.0;
            return (
                result,
                IncrementalLayoutStats {
                    dirty_node_count: dirty_count,
                    was_full_recalc: was_full,
                    layout_ms,
                },
            );
        }

        // R2013：先取根布局宽（借用 &self），再可变借用 cached_state（避免借用冲突）。
        let root_layout_width = self.effective_root_layout_width();
        let viewport_height = self.viewport_height;
        let metric_provider = self.font_metric_provider.clone();
        let advance_source = self.advance_source.clone();
        let font_resolver = self.font_resolver.clone();
        let font_overrides = self.collect_font_overrides_for_pass(doc, styles);
        let inline_fonts = crate::inline_finalization::InlineFontContext {
            metric_provider: metric_provider.as_ref(),
            advance_source: advance_source.as_ref(),
            resolver: font_resolver.as_ref(),
            font_overrides: font_overrides.as_ref(),
        };
        let cached = self.cached_state.as_mut().expect("cached_state checked above");

        // 标记脏节点的 taffy 节点为脏
        let mut marked_count = 0usize;
        let dirty_nodes = dirty_tracker.drain_dirty();
        for dom_id in &dirty_nodes {
            if let Some(&taffy_id) = cached.dom_to_taffy.get(dom_id) {
                // 刀 9o：taffy style 快照更新（M3-S9 后续专项落地）——mark_dirty 只重
                // 排不更新 taffy style（树构建时快照），样式变更增量会保留旧值。此处
                // 经 converter 重跑 taffy style + set_style（parent_grid_areas 按需从
                // styles map 现算：父节点 grid_template_areas 解析——纯函数零缓存）。
                // 无样式条目（匿名 text item）只 mark_dirty。
                if let Some(cs) = styles.get(dom_id) {
                    let parent_areas = doc
                        .parent_node(*dom_id)
                        .and_then(|p| styles.get(&p))
                        .and_then(|pcs| pcs.grid_template_areas.as_ref())
                        .map(|s| parse_grid_template_areas(s));
                    let new_style =
                        computed_style_to_taffy(cs, parent_areas.as_ref(), self.viewport_width, self.viewport_height);
                    let _ = cached.taffy.set_style(taffy_id, new_style);
                }
                let _ = cached.taffy.mark_dirty(taffy_id);
                marked_count += 1;
                // 刀 9t-fix（k229 机制分析 48a73debe 候选①）：CB 尺寸/盒面可能变化
                // 的脏节点 → 子树整体标脏（保守正确）。缺口机制：未变更样式子树
                // （如 height:stretch + margin 的后代）在脏祖先重排时不重查询
                // measure（taffy 0.12 size 缓存粒度）→ stretch/pct 重解析缺失
                //（k229 100vs50、k185 100vs40、s421 三签名同根）。代价 = 脏节点
                // 子树重排（局部，bilibili 改节点 50-200 个可接受）。
                let mut sub_stack = vec![taffy_id];
                while let Some(tid) = sub_stack.pop() {
                    if let Ok(children) = cached.taffy.children(tid) {
                        for c in children {
                            let _ = cached.taffy.mark_dirty(c);
                            marked_count += 1;
                            sub_stack.push(c);
                        }
                    }
                }
            }
        }

        // 重新计算布局（taffy 只重算脏节点）
        // R5498 根帧转置：与全量路径同源——根 vertical 时根 available space 转置
        //（taffy 宽=ICB 物理高 / 高=ICB 物理宽），根 extract 根父帧取 root_cb_wm。
        let root_cb_wm = crate::tree::root_cb_writing_mode(doc, styles);
        let root_frame_transposed = root_cb_wm.is_vertical_block_flow();
        let available_space = taffy::geometry::Size {
            width: if root_frame_transposed {
                AvailableSpace::Definite(viewport_height)
            } else {
                AvailableSpace::Definite(root_layout_width)
            },
            height: if root_frame_transposed {
                AvailableSpace::Definite(root_layout_width)
            } else {
                AvailableSpace::Definite(viewport_height)
            },
        };
        let _ = cached.taffy.compute_layout_with_measure(
            cached.root_id,
            available_space,
            |known_dimensions, available_space, _node_id, context, _style| {
                let dom_id = match context {
                    Some(id) => *id,
                    None => return (Size::ZERO, MeasureBaselines::NONE),
                };
                let (size, baselines) = measure_text_content_with_baseline(
                    doc,
                    styles,
                    dom_id,
                    known_dimensions,
                    available_space,
                    img_intrinsic_sizes,
                    inline_fonts,
                    // R4332：并入 run-in 前缀参与测量（后继块内容高含前缀首行）。
                    cached.r109.run_in_prepended.get(&dom_id).copied(),
                    // 刀k531：taffy 侧生效固有比（img 叶 content 高传送）。
                    _style.aspect_ratio,
                );
                (size, leaf_first_baseline_border_relative(styles, dom_id, baselines))
            },
        );

        // 刀 9n parity：grid resolved tracks/gap geometry 收集——移至 sizing 重跑后
        //（刀 9p：sizing pass 改写 taffy style + 重跑会改变轨道解，收集须在后）。
        // 提取布局结果
        let mut root_box = Self::extract_layout(
            &cached.taffy,
            cached.root_id,
            &cached.taffy_to_dom,
            styles,
            &root_cb_wm,
            doc,
            &cached.r109,
            false,
            false,
        );

        // 刀 9p parity：R695/R2091 sizing pass 套件镜像（全量路径二趟——style→taffy
        // 重写族 + authority 收敛循环 + merge 重跑 + 重新 extract）。与全量实现为
        // 复制（合并留待实验臂转正后）。ratio_signal_ids 缺席（img_intrinsic_ratios
        // 未传增量臂）→ R5408 清洗 no-op（intrinsic_for_clamp = intrinsic_for_r695）。
        let sizing_targets = Self::compute_sizing_targets(doc, styles, false);
        let mut intrinsic_for_r695 = img_intrinsic_sizes.clone();
        let gathered_html_attr: HashMap<zero_dom::NodeId, (f32, f32)> =
            Self::gather_replaced_html_attr_intrinsic(doc, &root_box);
        let gathered_html_attr_ids: HashSet<NodeId> = gathered_html_attr.keys().copied().collect();
        for (nid, size) in gathered_html_attr {
            intrinsic_for_r695.entry(nid).or_insert(size);
        }
        let intrinsic_for_clamp = intrinsic_for_r695.clone();
        let changed_r695 = if sizing_targets.pct_height || !intrinsic_for_r695.is_empty() {
            Self::apply_indefinite_percent_height_to_auto(
                &mut cached.taffy,
                &root_box,
                &cached.dom_to_taffy,
                styles,
                &intrinsic_for_r695,
                self.viewport_width,
                self.viewport_height,
                matches!(doc.quirks_mode(), zero_dom::QuirksMode::Quirks),
                &gathered_html_attr_ids,
            )
        } else {
            false
        };
        let changed_pct_padding = if sizing_targets.pct_box_side {
            Self::resolve_percentage_padding(
                &mut cached.taffy,
                &root_box,
                &cached.dom_to_taffy,
                styles,
                self.viewport_width,
            )
        } else {
            false
        };
        let changed_ratio_img = if sizing_targets.ar_source {
            Self::apply_flex_aspect_ratio_item_size(
                &mut cached.taffy,
                &root_box,
                &cached.dom_to_taffy,
                styles,
                doc,
                &intrinsic_for_clamp,
            ) || Self::apply_grid_aspect_ratio_item_size(&mut cached.taffy, &root_box, &cached.dom_to_taffy, styles)
        } else {
            false
        };
        let changed_flex_collapse_strut = if sizing_targets.flex_collapse_wrap {
            apply_flex_collapsed_strut_migration(&mut cached.taffy, &root_box, &cached.dom_to_taffy, styles)
        } else {
            false
        };
        let changed_intrinsic = if sizing_targets.intrinsic_kw_or_auto_float {
            Self::apply_intrinsic_content_sizing(
                &mut cached.taffy,
                &root_box,
                &cached.dom_to_taffy,
                styles,
                doc,
                &intrinsic_for_r695,
            )
        } else {
            false
        };
        let changed_replaced_stretch = if sizing_targets.replaced_stretch {
            Self::apply_replaced_stretch_transfer(
                &mut cached.taffy,
                &root_box,
                &cached.dom_to_taffy,
                styles,
                &intrinsic_for_r695,
            )
        } else {
            false
        };
        let changed_abspos_shrink = if sizing_targets.abspos {
            Self::apply_abspos_shrink_to_fit_width(&mut cached.taffy, &root_box, &cached.dom_to_taffy, styles, doc)
        } else {
            false
        };
        let changed_caption_shrink = if sizing_targets.caption {
            Self::apply_caption_shrink_to_fit_width(&mut cached.taffy, &root_box, &cached.dom_to_taffy, styles, doc)
        } else {
            false
        };
        let changed_vertical = if sizing_targets.vertical_wm {
            crate::vertical_block_flow::apply_vertical_block_flow_sizing(
                &mut cached.taffy,
                &root_box,
                &cached.dom_to_taffy,
                styles,
            )
        } else {
            false
        };
        let changed_ar_container = if sizing_targets.ar_source {
            Self::apply_aspect_ratio_container_cross_size(&mut cached.taffy, &root_box, &cached.dom_to_taffy, styles)
        } else {
            false
        };
        let changed_ar_flex_cross = if sizing_targets.ar_source {
            Self::apply_flex_cross_from_flexed_main(&mut cached.taffy, &root_box, &cached.dom_to_taffy, styles)
                || Self::apply_flex_auto_ratio_content_transfer(
                    &mut cached.taffy,
                    &root_box,
                    &cached.dom_to_taffy,
                    styles,
                )
        } else {
            false
        };
        let changed_block_kw = if sizing_targets.block_kw {
            Self::apply_block_axis_content_sizing(
                &mut cached.taffy,
                &root_box,
                &cached.dom_to_taffy,
                styles,
                doc,
                &intrinsic_for_r695,
                |dom_id, known, available| {
                    measure_text_content(
                        doc,
                        styles,
                        dom_id,
                        known,
                        available,
                        &intrinsic_for_r695,
                        inline_fonts,
                        cached.r109.run_in_prepended.get(&dom_id).copied(),
                    )
                },
            )
        } else {
            false
        };
        let changed_hoisted_item = Self::apply_hoisted_atomic_item_main_size(
            &mut cached.taffy,
            &root_box,
            &cached.dom_to_taffy,
            styles,
            doc,
            |dom_id, known, available| {
                measure_text_content(
                    doc,
                    styles,
                    dom_id,
                    known,
                    available,
                    &intrinsic_for_r695,
                    inline_fonts,
                    cached.r109.run_in_prepended.get(&dom_id).copied(),
                )
            },
        );
        let changed_calc_size = if sizing_targets.calc_size {
            Self::apply_calc_size_basis_resolution(
                &mut cached.taffy,
                &root_box,
                &cached.dom_to_taffy,
                styles,
                doc,
                self.font_metric_provider.as_ref(),
                self.viewport_width,
                self.viewport_height,
            )
        } else {
            false
        };
        let changed_stretch_func = if sizing_targets.stretch_func {
            Self::apply_stretch_func_resolution(
                &mut cached.taffy,
                &root_box,
                &cached.dom_to_taffy,
                styles,
                self.viewport_width,
                self.viewport_height,
            )
        } else {
            false
        };
        // R54xx authority 收敛循环（≤3 轮）。
        for _ in 0..3 {
            if !Self::apply_flex_item_base_authority(&mut cached.taffy, &root_box, &cached.dom_to_taffy, styles, doc) {
                break;
            }
            let _ = cached.taffy.compute_layout_with_measure(
                cached.root_id,
                available_space,
                |known_dimensions, available_space, _node_id, context, _style| {
                    let dom_id = match context {
                        Some(id) => *id,
                        None => return (Size::ZERO, MeasureBaselines::NONE),
                    };
                    let (size, baselines) = measure_text_content_with_baseline(
                        doc,
                        styles,
                        dom_id,
                        known_dimensions,
                        available_space,
                        img_intrinsic_sizes,
                        inline_fonts,
                        cached.r109.run_in_prepended.get(&dom_id).copied(),
                        _style.aspect_ratio,
                    );
                    (size, leaf_first_baseline_border_relative(styles, dom_id, baselines))
                },
            );
            root_box = Self::extract_layout(
                &cached.taffy,
                cached.root_id,
                &cached.taffy_to_dom,
                styles,
                &root_cb_wm,
                doc,
                &cached.r109,
                false,
                false,
            );
        }
        // merge 重跑：任一 pass fire → taffy 重算（set_style+mark_dirty 后统一重跑）。
        if changed_r695
            || changed_pct_padding
            || changed_ratio_img
            || changed_flex_collapse_strut
            || changed_intrinsic
            || changed_abspos_shrink
            || changed_caption_shrink
            || changed_vertical
            || changed_ar_container
            || changed_ar_flex_cross
            || changed_block_kw
            || changed_replaced_stretch
            || changed_hoisted_item
            || changed_calc_size
            || changed_stretch_func
        {
            let _ = cached.taffy.compute_layout_with_measure(
                cached.root_id,
                available_space,
                |known_dimensions, available_space, _node_id, context, _style| {
                    let dom_id = match context {
                        Some(id) => *id,
                        None => return (Size::ZERO, MeasureBaselines::NONE),
                    };
                    let (size, baselines) = measure_text_content_with_baseline(
                        doc,
                        styles,
                        dom_id,
                        known_dimensions,
                        available_space,
                        img_intrinsic_sizes,
                        inline_fonts,
                        cached.r109.run_in_prepended.get(&dom_id).copied(),
                        _style.aspect_ratio,
                    );
                    (size, leaf_first_baseline_border_relative(styles, dom_id, baselines))
                },
            );
            root_box = Self::extract_layout(
                &cached.taffy,
                cached.root_id,
                &cached.taffy_to_dom,
                styles,
                &root_cb_wm,
                doc,
                &cached.r109,
                false,
                false,
            );
        }

        // 刀 9n parity：grid resolved tracks/gap geometry 收集——sizing 重跑后收集
        //（轨道解随 sizing pass 改写变化，收集须在后）。
        let grid_resolved_tracks = collect_grid_resolved_tracks(&cached.taffy, &cached.taffy_to_dom);
        let grid_gap_geometry = collect_grid_gap_geometry(&cached.taffy, &cached.taffy_to_dom);
        // R4122：增量路径同 containment-CB 门控（与全量路径 step 4 一致）。
        let root_under_containment = std::env::var("ZW_CONTAIN_FIXED_CB").as_deref() != Ok("0")
            && root_box
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(is_fixed_cb_containment);
        adjust_fixed_to_viewport(&mut root_box, 0.0, 0.0, styles, root_under_containment);
        // 刀 9w parity：5a.1.6（R4224/R4237 返修，css-sizing-4 §7 stretch-fit）盒级
        // 补差镜像——`stretch`/clamp/fill 值按 CB content − 自身 margin 修正（k229
        // 钉③ 100-vs-50 定谳根因：taffy 侧 R695 把 quirks stretch 改写为 CB 高
        // 100px（语义中间态），全量路径靠本 pass 盒级减 margin 得 50；9q sizing
        // mirror 只复制了 taffy 侧 pass、漏掉本盒级 stage → 增量结果恒 100）。
        // 序同全量：先于 table/float 族。intrinsic_for_r695 为上方 sizing 段同源
        // 表（末段关键字尺寸终值权威臂的比源回退/attr 兜底）。
        apply_stretch_fit_adjustments_with_intrinsic(&mut root_box, styles, &intrinsic_for_r695);
        // margin 折叠由 taffy 0.7 内置处理
        crate::table::adjust_table_layout_with_fonts(
            &mut root_box,
            doc,
            styles,
            inline_fonts,
            Some(self.viewport_height),
            Some(self.viewport_width),
        );
        // R6926（k383㉝）：同全量路径——增量布局后的 flex 基线组重对齐。
        crate::flex_table_baseline::adjust_flex_table_baseline_groups(&mut root_box, doc, styles);
        // R6944（k383㊶）：同全量路径——增量布局后的 flex fieldset 基线组重对齐。
        crate::flex_table_baseline::adjust_flex_fieldset_baseline_groups(&mut root_box, doc, styles);
        crate::multicol::adjust_multicol_layout(&mut root_box, styles, doc, inline_fonts);
        crate::multicol::restack_siblings_after_multicol_shrink(&mut root_box, styles);
        sort_children_by_css_order(&mut root_box, styles);
        abspos::adjust_top_layer_icb_static_position(
            &mut root_box,
            doc,
            styles,
            self.viewport_width,
            self.viewport_height,
        );
        // taffy 已在 layout.location 中包含 position:relative 的 inset 偏移，无需额外后处理

        // R1999/R2000 Phase P1a：Print 媒体分页（与全量路径同 gate）。
        if matches!(self.media_type, zero_css_parser::MediaType::Print)
            && crate::print_pagination::print_paginate_enabled()
        {
            crate::print_pagination::paginate_for_print(
                &mut root_box,
                self.print_page_height,
                self.print_margin_top,
                self.print_margin_bottom,
                styles,
            );
        }

        let layout_ms = use_start.elapsed().as_secs_f64() * 1000.0;

        // 刀 9n parity：R5061 AR 终值钳镜像（全量路径序：clamp_ar → inline_wrapper
        // → bfc → replaced_zero → quirks——增量臂此前全部缺位，R5061/R5399/k227/
        // R4443 四面在增量结果上无效应）。
        // R5061：definite-width plain block + ar 传递高 max-height 终值钳（须在全部
        // auto 块高改写 pass 之后；fieldset 除外——form 域内容高语义；kill-switch 同
        // ZW_AR_TRANSFER）。
        crate::aspect_ratio_transfer::clamp_ar_definite_width_max_height(&mut root_box, doc, styles);

        // R5300：R2156 虚拟 inline 包装合成盒终末回填——须在全部盒几何/行位同步
        // pass 之后（中途插入会破坏按「原子盒为容器直子」约定的同步钩子，
        // R4234/R4941），见 engine/inline_wrapper_box.rs 模块文档。
        inline_wrapper_box::synthesize_inline_wrapper_boxes_final(&mut root_box, doc, styles);

        // 刀 9n parity：R5399 BFC root auto 高终末 float 包含补扩镜像。
        postprocess::bfc_float_containment_late(&mut root_box);

        // 刀 9n parity：k227 替换元素零 preferred/cap 槽终值窄臂镜像（inline atomic
        // replaced 几何由 inline finalization 回填，主 walk 被绕过；终末 pass）。
        let mut intrinsic_for_r695 = img_intrinsic_sizes.clone();
        let gathered_html_attr: HashMap<zero_dom::NodeId, (f32, f32)> =
            Self::gather_replaced_html_attr_intrinsic(doc, &root_box);
        for (nid, size) in gathered_html_attr {
            intrinsic_for_r695.entry(nid).or_insert(size);
        }
        crate::aspect_ratio_transfer::resolve_replaced_zero_constraints(&mut root_box, styles, &intrinsic_for_r695);

        // 刀 9n parity：R4443（CSS 2.1 §10.6.7）quirks html/body auto 高 fills ICB
        // 镜像（standards mode no-op——bilibili standards，零成本护栏）。
        crate::quirks_body_fill::apply_quirks_body_fill(&mut root_box, doc, styles, self.viewport_height);

        // 同全量路径：`text-align: -webkit-center` 块级后代水平居中。
        crate::block_webkit_center::apply_webkit_center_block_alignment(&mut root_box, styles);

        let result = LayoutResult {
            root: std::sync::Arc::new(root_box),
            viewport_width: self.viewport_width,
            viewport_height: self.viewport_height,
            // 增量路径不重跑 compute_final（无 Phase A orphan 回填），paint_skip 恒空。
            paint_skip_node_ids: HashSet::new(),
            // 增量路径不重跑 mixed walk，2¹⁹ viv 叶标记集恒空（同 paint_skip 口径）。
            viv_leaf_ifc_unconstrained_node_ids: HashSet::new(),
            // 刀 9n parity：grid 表同全量路径收集（此前恒空——gCS grid echo 走
            // 静态重建臂；now 同源增量收集）。
            grid_resolved_tracks,
            grid_gap_geometry,
        };

        (
            result,
            IncrementalLayoutStats {
                dirty_node_count: marked_count,
                was_full_recalc: false,
                layout_ms,
            },
        )
    }

    /// 使缓存的布局状态失效。
    ///
    /// 在视口大小变化等需要全局重算的场景调用。
    pub fn invalidate_cache(&mut self) {
        self.cached_state = None;
    }

    /// 检查是否有缓存状态可用于增量计算。
    pub fn has_cached_state(&self) -> bool {
        self.cached_state.is_some()
    }

    /// 更新视口大小并使缓存失效。
    pub fn set_viewport(&mut self, width: f32, height: f32) {
        self.viewport_width = width;
        self.viewport_height = height;
        self.invalidate_cache();
    }

    /// 从 taffy 布局结果中提取 LayoutBox 树。
    ///
    /// 从 taffy 布局缓存中提取 flex/grid 容器的 first_baseline。
    ///
    /// taffy 在布局计算时为 flex 和 grid 容器计算 `first_baselines`，
    /// 但该值在 `LayoutOutput → Layout` 转换中被丢弃。
    /// 通过 taffy 补丁的 `cached_baselines()` 方法访问缓存中的基线值，
    /// 存储到 LayoutBox.taffy_baseline 供 `adjust_inline_block_positions` 使用。
    #[allow(clippy::only_used_in_recursion)]
    fn extract_baselines_recursive(
        taffy: &TaffyTree<NodeId>,
        taffy_id: taffy::NodeId,
        taffy_to_dom: &HashMap<taffy::NodeId, NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        box_node: &mut LayoutBox,
        depth: usize,
    ) {
        // 尝试从 taffy 缓存提取基线
        // 刀 k383㊱：缓存写入口修复（TaffyView 转发，taffy_tree.rs）后本读数在生产
        // 路径首次产出值。inline-flex/inline-grid 消费臂（postprocess 基线覆盖，
        // 0 < bl < content_height 门）自迁移起缓存恒 None、一直走「子元素布局位置
        // 近似」回退通道；突然激活会广域翻面。此处维持该通道现状——inline 容器
        // 跳过写入，taffy_baseline 保持 None（FIXME(taffy-migration): 导出值本应
        // 为此臂优先源（css-flexbox-1 §8.5），激活需独立刀全量 recon 定谳）。
        let skip_inline_channel = box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|cs| {
            matches!(
                cs.display,
                zero_css_parser::values::DisplayValue::InlineFlex | zero_css_parser::values::DisplayValue::InlineGrid
            )
        });
        if !skip_inline_channel {
            if let Some(baselines) = taffy.cached_baselines(taffy_id) {
                if let Some(y_baseline) = baselines.y {
                    box_node.taffy_baseline = Some(y_baseline);
                }
            }
        }

        // 递归处理子元素
        let child_taffy_ids = taffy.children(taffy_id).unwrap_or_default();
        for (i, child_taffy) in child_taffy_ids.iter().enumerate() {
            if i < box_node.children.len() {
                Self::extract_baselines_recursive(
                    taffy,
                    *child_taffy,
                    taffy_to_dom,
                    styles,
                    &mut box_node.children[i],
                    depth + 1,
                );
            }
        }
    }

    /// R6922G12/G13（css-flexbox-1 §8.5 + css-writing-modes-3 §5.2 + css-align-3
    /// §9.1）：竖排基线组中嵌套容器项的基线链合成——无文本竖排项（嵌套
    /// flex/grid/multicol 容器、纯行内叶）自身无文本行盒，其基线 = 首/尾
    /// flex item 的基线链（css-flexbox-1 §8.5 flex line 基线取 line 内
    /// first/last flex item = 距主轴起点最近/最远参与项）。沿 taffy 树下降，
    /// 累计位置前进；链终点为无流内子的叶：border-box 中央合成（css-align-3
    /// §9.1——竖排 atomic inline 基线 = margin-box central，空 margin 时即
    /// border-box 中央，与 G5 外层空叶臂同口径）。返回基线距该节点 border-box
    /// 左缘的 x；链断（文本载体/子项全 OOF/超深）返回 None，调用侧维持 taffy
    /// start 回退位不参与组。
    /// `vrl`：false = vlr 嵌套转置帧（X=inline/Y=block）直读块轴物理水平
    /// （帧 y 单轴，刀 k383㉜ R6933 dump 勘形修正；旧 `location.x` 读为上代
    /// x=0/x==y 巧合校准）；true = vrl 嵌套未翻译帧 X=inline/Y=block，前进
    /// 量 = 块轴镜像位（含 margin-block-start 样式回加），选子按 flex-direction
    /// 翻转（reverse 容器主轴起点在序尾）。FIXME(vlr): 链上 margin 非 0 的
    /// 前进量未计（G5 外层 margin 域 FIXME(R6922) 同账）；多行盒容器的 last
    /// 链取尾流内子近似。
    fn r6922_nested_baseline_x(
        taffy: &TaffyTree<NodeId>,
        taffy_to_dom: &HashMap<taffy::NodeId, NodeId>,
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        node: taffy::NodeId,
        pref_last: bool,
        vrl: bool,
    ) -> Option<(f32, bool)> {
        Self::r6922_nested_baseline_descend(taffy, taffy_to_dom, doc, styles, node, pref_last, vrl, 0)
    }

    // R6922G13：vrl 通道使参数表增至 8（同 R6916 helper 先例，allow 整形）。
    #[allow(clippy::too_many_arguments)]
    fn r6922_nested_baseline_descend(
        taffy: &TaffyTree<NodeId>,
        taffy_to_dom: &HashMap<taffy::NodeId, NodeId>,
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        node: taffy::NodeId,
        pref_last: bool,
        vrl: bool,
        depth: u32,
    ) -> Option<(f32, bool)> {
        // 病态深嵌套防栈爆：基线链超 8 层放弃合成（回退 taffy start 位）。
        if depth > 8 {
            return None;
        }
        let dom_nid = taffy_to_dom.get(&node).copied()?;
        // 文本载体（匿名文本项）无元素级基线语义（外层同短路）——链断回退。
        if doc.get(dom_nid).is_some_and(|n| matches!(&n.kind, NodeKind::Text(_))) {
            return None;
        }
        let layout = taffy.layout(node).ok()?;
        // 刀 k383㊱（R6936，css-grid-1 §9.2 + css-align-3 §9.1）：嵌套 grid 容器
        // 叶直接读 taffy 导出臂（k383㋕/㉟ grid/mod.rs chrome 行线模型）的容器
        // 行线，不走 flex §8.5 DOM 极值选子——grid-002 targets 3/4 根因：极值项
        // （align-self:start）风味免疫 → descend 值与容器内部对齐风味无关 →
        // t3 got 复制 t1、t4 got 复制 t2。first 容器取首行参与项行线、last 取
        // 尾行（容器内部 align-items 风味已编码在行线位置里，css-align-3 §9.1
        // 基线集 = 相应行参与项共享线）。缓存断链（旧 bin/导出臂未覆盖）回退
        // 旧链臂不参与。
        let r6936_is_grid = taffy
            .style(node)
            .map(|s| matches!(s.display, taffy::style::Display::Grid))
            .unwrap_or(false);
        if r6936_is_grid {
            let r6936_by = if pref_last {
                taffy.cached_last_baselines(node).and_then(|p| p.y)
            } else {
                taffy.cached_baselines(node).and_then(|p| p.y)
            };
            if let Some(by) = r6936_by {
                // 帧约定（k38338 探针六目标算术闭合实证）：grid 节点 taffy 帧
                // X = 列（行内轴）、Y = 行（块轴）；竖排下 Y = 物理水平。导出
                // 值 by 以节点 border-box 帧顶为参考。vrl 帧顶 = 块流起点 =
                // 物理右缘 → 物理 x（距 border-box 左缘）= frame_h − by（与
                // vrl flex 镜像臂同构）；vlr 帧顶 = 物理左缘 → 直读。002/003
                // 六目标 110/47.5/90/32.5/105→115/40→53 逐值闭合（无补偿项，
                // 0.5 容差内）。
                let bx = if vrl { layout.size.height - by } else { by };
                return Some((bx, true));
            }
        }
        let kids: Vec<taffy::NodeId> = taffy
            .children(node)
            .unwrap_or_default()
            .into_iter()
            .filter(|k| match taffy.style(*k).map(|s| (s.display, s.position)) {
                Ok((taffy::style::Display::None, _)) => false,
                Ok((_, taffy::style::Position::Absolute)) => false,
                Ok(_) => true,
                Err(_) => false,
            })
            .collect();
        // css-flexbox-1 §8.5：first 基线链取 line 内 first flex item（主轴起点
        // 侧 = order 序首）、last 取尾。grid/block 容器同序近似（auto-flow/
        // 块流序 = DOM 序）。R6922G13：reverse 方向容器（RowReverse/
        // ColumnReverse）主轴起点落在 taffy 序尾——first 取尾、last 取首
        // （css-flexbox-1 §8.5 主轴起点最近项；chrome flex-002 T3/T4 row-reverse、
        // T7/T8 col-reverse 联立实证，正向四方向 kids.first/last 不变）。
        let g13_reversed = vrl
            && taffy
                .style(node)
                .map(|s| {
                    matches!(
                        s.flex_direction,
                        taffy::style::FlexDirection::RowReverse | taffy::style::FlexDirection::ColumnReverse
                    )
                })
                .unwrap_or(false);
        // R6922G16（css-flexbox-1 §8.5 首/末 flex 行）：wrap 容器 ≥2 行时按
        // taffy 几何行界选行选项；单行/非 wrap 容器维持既有 DOM 序 + G13 选子
        //（单行语义已 r6922g13/r6922g16_nowrap 守护）。
        let kid = match Self::r6922_wrap_line_pick(taffy, taffy_to_dom, styles, node, &kids, pref_last) {
            Some(k) => Some(k),
            None if pref_last != g13_reversed => kids.last().copied(),
            None => kids.first().copied(),
        };
        let Some(kid) = kid else {
            // 无流内子：空叶/原子叶 → border-box 中央合成（css-align-3 §9.1）。
            // R6922G13：vrl 物理水平中央 = 块幅（taffy h）中央——嵌套 vrl 帧
            // X=inline/Y=block，物理水平 = 块轴。刀 k383㉜ R6933：vlr 同读
            // h/2（转置帧块幅 = 帧 h = 物理宽，dump 实证；旧 vlr w/2 = 物理
            // 高半＝方形 1em 叶巧合掩盖）。
            return Some((layout.size.height / 2.0, false));
        };
        let advance = taffy.layout(kid).ok()?;
        // R6922G12KV3：前进量取物理水平分量。刀 k383㉜ R6933 勘形修正：嵌套
        // 竖排节点 taffy 转置帧（X=行内轴、Y=块轴=物理水平，ZW_TAFFY_TREE_DUMP
        // line-clamp-003 lc spans (10,10/50/90) 实证——行块位在 y、行内位在
        // x）。vlr 前进量 = 帧 y + kid margin-block-start（父非 flex）：taffy
        // 块布局把 kid mbs（taffy margin.left）落帧 X 起点侧（overflow-003
        // ±200 dump kid loc (−185,15)/(215,15) 实证），帧 y 为 margin 前块流
        // 位，y+mbs 复原真块位——对称盒下 ≡ 旧块级子 x 读（overflow 三页
        // 校准恒等）；行内叶同式去 x 行内位/上边框伪影（lc 带 border 行内叶
        // x=10 多计 +10，line-clamp-003 first 组 got 35 形 8 键；校准页 span
        // x=0·mbs=0 恒等）。判别用引擎 computed display（taffy 包装后 span
        // 的 style.display 恒 Block，不可用）；FIXME(vlr): 正交 htb 子帧未
        // 转置（X=物理水平）时 y 读失准、非对称盒 x≡y+mbs 恒等未独立验证，
        // battery recon 未现此形红，见 k38332 NOTES。
        let kid_inline = taffy_to_dom.get(&kid).and_then(|d| styles.get(d)).is_some_and(|cs| {
            matches!(
                cs.display,
                zero_css_parser::values::DisplayValue::Inline | zero_css_parser::values::DisplayValue::InlineBlock
            )
        });
        let advance_h = if vrl {
            // R6922G13：vrl 前进量 = 块轴镜像位——嵌套竖排节点 taffy 转置帧
            // X=main(行内)/Y=cross(块轴)（tree.rs G16B 嵌套 flex margin 槽位映
            // 射同约定），物理水平 = 块轴逆向：kid 物理左缘 = 父块幅 −(kid
            // block 位 + kid block 幅)。kid 为嵌套 flex 容器的 item 时
            // margin-block 已落 taffy 交叉槽，位移体现在 kid y（cross 位）内，
            // 不再回减（flex-004 wrap 分区实证：减项与交叉 margin 双计）；块
            // 容器子保持物理槽位（taffy block 布局不落 X 向 margin 位移——
            // overflow-002 ±200 dump kid loc 恒 (15,15)），链按样式回减
            // margin-block-start（vrl = CSS margin-right）。负 margin 合法
            //（css-flexbox-1 §8.4 链上观测 csswg#7660 ±200）：resolve_definite_
            // real_length 会 max(0.0) 吞负值，此处直读 Px 保留符号；非 Px
            //（em/%/auto）回 0（同 vlr FIXME 链上 margin 未计账）。flex-002
            // 8 方向 + overflow-002 6 变体 14 目标联立实证（与 KV3 上界钳位
            // 110/下界 0 闭合）。
            let node_is_flex = taffy
                .style(node)
                .map(|s| matches!(s.display, taffy::style::Display::Flex))
                .unwrap_or(false);
            let kid_mbs = if node_is_flex {
                0.0
            } else {
                taffy_to_dom
                    .get(&kid)
                    .and_then(|d| styles.get(d))
                    .map(|cs2| match &cs2.margin_right {
                        zero_css_parser::values::LengthValue::Px(v) => *v as f32,
                        _ => 0.0,
                    })
                    .unwrap_or(0.0)
            };
            layout.size.height - (advance.location.y + advance.size.height) - kid_mbs
        } else {
            // 刀 k383㉜ R6933：vlr 前进量 = 帧 y + kid margin-block-start
            //（CSS margin-left，父非 flex）。taffy 块布局把 kid mbs 落帧 X
            // 起点侧（overflow-003 ±200 dump kid loc (−185,15)/(215,15)），
            // 帧 y 为 margin 前块流位，y+mbs 复原真块位（对称盒下 ≡ 旧块级
            // 子 x 读，overflow 三页校准恒等）；行内叶同式去 x 行内位伪影
            //（校准页 span x=0·mbs=0 恒等）。父 flex 时 mbs 已落 y（cross
            // 槽），不再加——vrl 臂 cross 槽对称约定。
            let node_is_flex_vlr = taffy
                .style(node)
                .map(|s| matches!(s.display, taffy::style::Display::Flex))
                .unwrap_or(false);
            let kid_mbs_vlr = if node_is_flex_vlr {
                0.0
            } else {
                taffy_to_dom
                    .get(&kid)
                    .and_then(|d| styles.get(d))
                    .map(|cs2| match &cs2.margin_left {
                        zero_css_parser::values::LengthValue::Px(v) => *v as f32,
                        _ => 0.0,
                    })
                    .unwrap_or(0.0)
            };
            advance.location.y + kid_mbs_vlr
        };
        let (bx, entered_block) =
            Self::r6922_nested_baseline_descend(taffy, taffy_to_dom, doc, styles, kid, pref_last, vrl, depth + 1)?;
        // entered_block = 链上出现过块级子（嵌套容器合成链）；纯行内叶链
        // （span 基线）为 false。调用侧据此分流钳位。
        Some((advance_h + bx, entered_block || !kid_inline))
    }

    /// R6922G16（css-flexbox-1 §8.5 首/末 flex 行锚定）：嵌套 wrap 容器 ≥2 行
    /// 时按 taffy 未翻译帧几何行界选行选项。嵌套竖排容器不进 R6922 翻译臂
    ///（is_r6922_flex_root 要求父 htb），taffy 帧 X=inline/Y=block（extract
    /// swap 输入侧约定）——taffy 自身语义在此帧直映 CSS：Row 族主轴 = X、
    /// Column 族主轴 = Y；taffy 交叉轴原点 = CSS cross-start（wrap 首行贴
    /// cross-start、wrap-reverse 首行落 cross-end、vrl 块流镜像全部编码在坐
    /// 标里，选行无需 WM/方向分支）。行 = 交叉轴区间重叠分组（baseline 对齐
    /// 项挂同一基线列，区间必交；0.5 容差同 G15 行划分口径）；first 基线链取
    /// cross-start 侧行（min 交叉位）、last 取 cross-end 侧行；行内选项按
    /// §8.5 基线参与项优先（R6922G16B：first 集取行内 align-self first
    /// baseline 参与项、无则 last baseline 参与项；last 集反转；参与判定同
    /// G5 口径——显式 Baseline/LastBaseline，Auto 继承容器 baseline 族，其余
    /// 非参与），无参与项回退 min/max 主轴位项（≈ §8.5 步骤 3/4 合成路径，
    /// reverse 容器坐标序 = DOM 反序，min 主轴位 ≡ G13 的 DOM 尾子语义，
    /// r6922g13 T3 同一锚）。返回 None = 非 flex/非 wrap/不足两行 →
    /// 调用侧走既有 DOM 序选子。
    /// FIXME(vlr): vlr 列向 wrap 容器的链前进量读 location.x（行带位）而非
    /// 行内主轴位——既有 G12 vlr 直读口径在多行列向容器下不精确（现无失败
    /// 键驱动，vrl 列向走 Y 镜像臂不受此账）。
    fn r6922_wrap_line_pick(
        taffy: &TaffyTree<NodeId>,
        taffy_to_dom: &HashMap<taffy::NodeId, NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        node: taffy::NodeId,
        kids: &[taffy::NodeId],
        pref_last: bool,
    ) -> Option<taffy::NodeId> {
        let st = taffy.style(node).ok()?;
        if !matches!(st.display, taffy::style::Display::Flex)
            || !matches!(
                st.flex_wrap,
                taffy::style::FlexWrap::Wrap | taffy::style::FlexWrap::WrapReverse
            )
        {
            return None;
        }
        let row_family = matches!(
            st.flex_direction,
            taffy::style::FlexDirection::Row | taffy::style::FlexDirection::RowReverse
        );
        let mut items: Vec<(taffy::NodeId, f32, f32, f32)> = kids
            .iter()
            .filter_map(|k| {
                let l = taffy.layout(*k).ok()?;
                let (cross_pos, cross_ext, main_pos) = if row_family {
                    (l.location.y, l.size.height, l.location.x)
                } else {
                    (l.location.x, l.size.width, l.location.y)
                };
                Some((*k, cross_pos, cross_ext, main_pos))
            })
            .collect();
        items.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.3.total_cmp(&b.3)));
        // 行分组：按交叉位排序扫荡，项与当前行累计区间重叠（起点先行末 −0.5
        // 容差）才并行，否则开新行。
        let mut lines: Vec<(f32, Vec<(taffy::NodeId, f32)>)> = Vec::new();
        for (k, cpos, cext, mpos) in items {
            let hi = cpos + cext;
            match lines.last_mut() {
                Some((line_hi, members)) if cpos < *line_hi - 0.5 => {
                    *line_hi = (*line_hi).max(hi);
                    members.push((k, mpos));
                }
                _ => lines.push((hi, vec![(k, mpos)])),
            }
        }
        if lines.len() < 2 {
            return None;
        }
        // §8.5：first 基线 = 首 flex 行（cross-start 侧）链、last = 末行；行内
        // 选取 = 基线参与项优先（§8.5 步骤 1/2，R6922G16B）→ 主轴极值项回退
        //（步骤 3/4 合成路径）。
        let li = if pref_last { lines.len() - 1 } else { 0 };
        let mut members = std::mem::take(&mut lines[li].1);
        members.sort_by(|a, b| a.1.total_cmp(&b.1));
        // 基线参与判定（css-align-3 §5.2，G5 同口径）：显式 first/last
        // baseline；Auto 继承容器 align-items 的 baseline 族；其余（normal/
        // stretch 等）非参与。返回 Some(true) = last baseline 参与。
        let baseline_pref = |k: &taffy::NodeId| -> Option<bool> {
            let d = taffy_to_dom.get(k)?;
            let cs = styles.get(d)?;
            match &cs.align_self {
                zero_css_parser::values::AlignmentValue::Baseline => Some(false),
                zero_css_parser::values::AlignmentValue::LastBaseline => Some(true),
                zero_css_parser::values::AlignmentValue::Auto => {
                    let cd = taffy_to_dom.get(&node)?;
                    let ccs = styles.get(cd)?;
                    match &ccs.align_items {
                        zero_css_parser::values::AlignmentValue::Baseline => Some(false),
                        zero_css_parser::values::AlignmentValue::LastBaseline => Some(true),
                        _ => None,
                    }
                }
                _ => None,
            }
        };
        // 同风味参与项共享同一对齐基线（css-flexbox-1 §8.5），行内取主轴极值
        // 项维持 G13 reverse 语义（first 取 min 主轴、last 取 max 主轴）。
        let pick_flavor = |flavor_last: bool| -> Option<taffy::NodeId> {
            let cands: Vec<_> = members
                .iter()
                .filter(|(k, _)| baseline_pref(k) == Some(flavor_last))
                .collect();
            let m = if pref_last {
                cands.iter().max_by(|a, b| a.1.total_cmp(&b.1))
            } else {
                cands.iter().min_by(|a, b| a.1.total_cmp(&b.1))
            };
            m.map(|c| c.0)
        };
        let member = pick_flavor(pref_last)
            .or_else(|| pick_flavor(!pref_last))
            .or_else(|| if pref_last { members.last() } else { members.first() }.map(|m| m.0))?;
        Some(member)
    }

    /// 当父元素具有垂直书写模式时，taffy 的布局结果是轴交换后的，
    /// 需要在提取时交换回来以获得正确的视觉坐标。
    #[allow(clippy::too_many_arguments)]
    fn extract_layout(
        taffy: &TaffyTree<NodeId>,
        taffy_id: taffy::NodeId,
        taffy_to_dom: &HashMap<taffy::NodeId, NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        parent_writing_mode: &WritingModeValue,
        doc: &Document,
        r109: &R109Wiring,
        parent_is_flex_grid: bool,
        parent_is_r6922_flex_root: bool,
    ) -> LayoutBox {
        let layout = taffy.layout(taffy_id).cloned().unwrap_or_default();
        // t-p113：未取整层副本，供 IFC 约束宽/高使用（kill-switch 关闭时退化为取整层）。
        let mut unrounded = if ifc_unrounded_content_width_enabled() {
            *taffy.unrounded_layout(taffy_id)
        } else {
            layout
        };
        let dom_id = taffy_to_dom.get(&taffy_id).copied();
        // R109：匿名块片段（在 fragment_registry 中的 taffy 节点）→ 写片段节点覆盖；
        // 其 node_id=inline（tree.rs 已映射），故 is_block_level 由下面强制为 true。
        let fragment_node_ids = r109.fragment_registry.get(&taffy_id).cloned();
        let is_anon_fragment = fragment_node_ids.is_some();
        let is_r109_split = dom_id.is_some_and(|id| r109.split_parents.contains(&id));
        // R3893：block 容器混合内容拆分宿主（其直接文本由 Inline 匿名块片段渲染）。
        let is_r109_block_mixed = dom_id.is_some_and(|id| r109.block_mixed_parents.contains(&id));
        let r109_first_fragment = r109.first_inline_fragments.contains(&taffy_id);
        let r109_last_fragment = r109.last_inline_fragments.contains(&taffy_id);

        // 检测匿名文本项：node_id 指向文本节点（flex/grid 容器中的匿名项）
        // 文本节点没有 ComputedStyle，使用父元素的样式
        let is_anonymous_text_item =
            dom_id.is_some_and(|id| doc.get(id).is_some_and(|n| matches!(&n.kind, NodeKind::Text(_))));

        // 性能门禁优化 S12（2026-08-08）：文本/匿名项短路——只构建基础盒。
        // 文本节点不消费 position/float/clear/overflow/margin 等元素级字段
        //（painter 经 node_id 查 DOM + 父元素 ComputedStyle 渲染，见 painter/mod.rs
        // paint_anonymous_text_item；text_node_* 度量由 inline_finalization 后填充）。
        // medium 9000+ 文本节点占 extract 节点大头，跳过 ~80% 字段逻辑。
        if is_anonymous_text_item {
            return LayoutBox {
                node_id: dom_id,
                x: layout.location.x,
                y: layout.location.y,
                width: layout.size.width,
                height: layout.size.height,
                border_top: layout.border.top,
                border_right: layout.border.right,
                border_bottom: layout.border.bottom,
                border_left: layout.border.left,
                padding_top: layout.padding.top,
                padding_right: layout.padding.right,
                padding_bottom: layout.padding.bottom,
                padding_left: layout.padding.left,
                margin_top: layout.margin.top,
                margin_right: layout.margin.right,
                margin_bottom: layout.margin.bottom,
                margin_left: layout.margin.left,
                content_x: layout.border.left + layout.padding.left,
                content_y: layout.border.top + layout.padding.top,
                content_width: (layout.size.width
                    - layout.border.left
                    - layout.border.right
                    - layout.padding.left
                    - layout.padding.right)
                    .max(0.0),
                content_height: (layout.size.height
                    - layout.border.top
                    - layout.border.bottom
                    - layout.padding.top
                    - layout.padding.bottom)
                    .max(0.0),
                is_anonymous_text_item: true,
                // R6922：zone 成员（域内文本项无独立 taffy 帧，随父域免交换）。
                in_r6922_zone: parent_is_r6922_flex_root,
                ..Default::default()
            };
        }

        // 获取 ComputedStyle 用于提取定位和溢出信息
        // 对于匿名文本项，使用父元素的样式（文本节点继承父元素样式）
        let computed = if is_anonymous_text_item {
            dom_id
                .and_then(|id| doc.parent_node(id))
                .and_then(|pid| styles.get(&pid))
        } else {
            dom_id.and_then(|id| styles.get(&id))
        };

        // 获取此元素自身的 writing mode
        let own_writing_mode = computed.map_or(WritingModeValue::HorizontalTb, |s| s.writing_mode.clone());

        let is_absolute = computed.is_some_and(|s| matches!(s.position, PositionValue::Absolute));
        // R4257（CSS Overflow 5）：`::scroll-marker-group` 生成组盒标记（paint 以属主
        // 伪样式绘制）。
        let is_scroll_marker_group = false;
        let is_fixed = computed.is_some_and(|s| matches!(s.position, PositionValue::Fixed));
        // R2084 dim-aware：fixed 某 inset 维（x=left/right, y=top/bottom）全 auto 时，该维
        // 位置 = 静态位置（§10.3.7/§10.6.4），adjust_fixed_to_viewport 据此跳过该维「扣除祖先
        // 偏移」（扣除仅对该维有 explicit inset 正确）。旧单一 fixed_insets_all_auto（全 4 auto）
        // 过粗——partial-auto（一维全 auto + 另维 explicit）的 auto 维被误扣致静态位置零化。
        let fixed_x_insets_all_auto = is_fixed
            && computed.is_some_and(|s| {
                use zero_css_parser::values::types::LengthValue;
                matches!(s.left, LengthValue::Auto) && matches!(s.right, LengthValue::Auto)
            });
        let fixed_y_insets_all_auto = is_fixed
            && computed.is_some_and(|s| {
                use zero_css_parser::values::types::LengthValue;
                matches!(s.top, LengthValue::Auto) && matches!(s.bottom, LengthValue::Auto)
            });
        // 替换元素（有固有尺寸）：img/video/iframe/embed/object/svg/canvas/applet。
        // CSS §10.3.8/§10.6.6 对其 auto 尺寸按固有尺寸解析，不走 §10.3.18/§10.6.4
        // 全-inset stretch。标记供 abspos stretch 后处理跳过（避免覆写固有尺寸）。
        // applet 与 embed/object 同族（R2091 固有尺寸语义），补入以免 float_positioning
        // 的 BFC auto-height 重算把其属性固有高度压成 0（tests_10 断言 60px 实测 0）。
        // R5001：+ audio——同病：`<audio style="aspect-ratio:1/1">` 的 sizing 已由
        // tree.rs replaced 臂落定（default object size 300×150 经 ratio 调整），缺旗标时
        // adjust_no_float_page 的 BFC auto-height 重算按无子重算压成 0
        //（replaced-element-035：300×300/100×100 → ×0，chromium 全 100×100 系）。
        let is_replaced = dom_id.is_some_and(|id| {
            doc.get(id).is_some_and(|n| match &n.kind {
                zero_dom::NodeKind::Element(elem) => matches!(
                    elem.local_name(),
                    "img" | "video" | "iframe" | "embed" | "object" | "svg" | "canvas" | "applet" | "audio"
                ),
                _ => false,
            })
        });
        let is_sticky = computed.is_some_and(|s| matches!(s.position, PositionValue::Sticky));
        // R4295（filter-effects-1 §3 根元素例外）：「文档根元素」的 filter 不建 CB
        //（root 的 CB 本就是 ICB）。根元素 = 父节点为 Document。
        let is_root_element = dom_id.is_some_and(|id| {
            doc.parent_node(id).is_some_and(|pid| {
                !doc.get(pid)
                    .is_some_and(|n| matches!(n.kind, zero_dom::NodeKind::Document(_)))
            })
        });
        // R3902（CSS Containment §3.1/§4.1）：contain:layout/paint（content/strict 含之）
        // 使元素成为 absolute/fixed 后代的包含块，与 positioned 祖先同等进入 abspos CB 链。
        // R4295（filter-effects-1 §3 / filter-effects-2 #BackdropFilterProperty / CSS
        // Transforms §3）：非 none 的 filter/backdrop-filter/transform/perspective（含
        // will-change 提示）同建 CB，根元素例外。driving: backdrop-filter-containing-block。
        let is_abspos_cb = computed.is_some_and(|s| {
            !matches!(s.position, PositionValue::Static)
                || (is_root_element && creates_cb_for_abspos_descendants(s))
                || ((s.contain.has_layout() || s.contain.has_paint())
                    && !matches!(
                        s.display,
                        // CSS Contain §3.1：containment 不适用于 table **内部非原子**盒
                        //（row/row-group/header/footer-group/column/column-group）。
                        // 原子例外 table-cell/table-caption **适用**（chromium 同此，
                        // contain-layout-013/014）。driving: contain-layout-009（row-group
                        // + contain:layout，abspos 仍相对外层 positioned 祖先）。
                        DisplayValue::TableRow
                            | DisplayValue::TableColumn
                            | DisplayValue::TableColumnGroup
                            | DisplayValue::TableRowGroup
                            | DisplayValue::TableHeaderGroup
                            | DisplayValue::TableFooterGroup
                    )
                    // CSS Contain §4.1：paint/layout containment 不适用于非原子 inline
                    //（span 等 display:inline 不建 CB）。driving: contain-paint-011/024。
                    && !matches!(
                        s.display,
                        DisplayValue::Inline | DisplayValue::Contents | DisplayValue::None
                    ))
        });
        // float/clear 逻辑值（inline-start/end）的物理映射方向 = 包含块（最近块容器
        // 祖先）的 direction，非元素自身（reftest 以 float-direction ≠ container-direction
        // 组钉此语义）；无块容器祖先时回退元素自身 direction（旧行为）。
        let cb_direction = dom_id.and_then(|id| containing_block_direction(doc, styles, id));
        let float = computed.map_or(FloatValue::None, |s| {
            // R4019（CSS2 §9.7 + CSS Tables §2）：float 不适用于 **table-internal boxes**
            //（row/cell/column/group——table 结构化盒，float/clear 声明被结构忽略；
            // clear-applies-to-004/005/006/014 族：display:table-row + float:left 被误当
            // float 盒参与 §9.5 定位 → 行错位）。外层 table/inline-table/caption 盒
            // float 仍适用（不在此列）。
            if matches!(
                s.display,
                DisplayValue::TableRowGroup
                    | DisplayValue::TableHeaderGroup
                    | DisplayValue::TableFooterGroup
                    | DisplayValue::TableRow
                    | DisplayValue::TableCell
                    | DisplayValue::TableColumn
                    | DisplayValue::TableColumnGroup
            ) {
                FloatValue::None
            } else {
                // CSS Logical §float-clear：`inline-start`/`inline-end` 按**包含块**
                // direction 解析为物理 left/right（LTR: start=left,end=right；RTL 反之），
                // 与元素自身 direction 无关（见上方 cb_direction 注）。
                // float_positioning 仅识别 Left/Right，未解析的 InlineStart/InlineEnd 会被当 None
                // 忽略。driving: WPT css-logical logical-values-float-clear-*。
                let direction = cb_direction.as_ref().unwrap_or(&s.direction);
                resolve_float_physical(&s.float, direction)
            }
        });
        // R5245（CSS2 §9.2.1.1）：R109 匿名块片段是 block 容器混排时生成的**流内**匿名盒，
        // 自身不浮动。其 taffy→dom 映射指向宿主（tree.rs `taffy_to_dom.insert(anon, host)`），
        // 上面按宿主样式解析出 float——float 宿主（bidi-breaking-001 set 4）的匿名块误带
        // float=Left → adjust_float_positions 把匿名块当真 float 并排放置并按 Σ 收缩宿主宽、
        // remeasure_text_with_float_exclusions 误建伪排除带重测宿主文本 → float 盒
        // 133×55 塌陷为 250×15、文本逸出盒外。匿名块 float 强制 None（宿主盒自身旗标不动）。
        // kill-switch `ZW_R109_ANON_NOFLOAT=0` 回退。
        let float = if is_anon_fragment && r109_anon_nofloat_enabled() {
            FloatValue::None
        } else {
            float
        };
        let clear = computed.map_or(ClearValue::None, |s| {
            // CSS 2.1 §9.10：`clear` 仅适用于 block-level 元素。internal table 元素（row/cell/column/
            // column-group/row-group/header/footer/caption）与 inline-level（inline-table）非 block-level，
            // clear 须忽略（= None）。driving: WPT css/CSS2/floats-clear/clear-applies-to-004..015。
            if matches!(
                s.display,
                DisplayValue::TableRowGroup
                    | DisplayValue::TableHeaderGroup
                    | DisplayValue::TableFooterGroup
                    | DisplayValue::TableRow
                    | DisplayValue::TableCell
                    | DisplayValue::TableColumn
                    | DisplayValue::TableColumnGroup
                    | DisplayValue::TableCaption
                    | DisplayValue::InlineTable
            ) {
                ClearValue::None
            } else {
                let direction = cb_direction.as_ref().unwrap_or(&s.direction);
                resolve_clear_physical(&s.clear, direction)
            }
        });
        // 现代 CSS Overflow 行为（Mozilla bug 1880550 / csswg-drafts）：table cell 的
        // `overflow: hidden/clip/auto/scroll` 与普通块盒一致产生裁剪/滚动效果。
        // 旧 CSS 2.1 §17.5「cell 即使 overflow:hidden 也增长含内容、不裁剪」已被现代规范
        // 取代（chromium/IE 现行行为 = 裁剪）。此处 table cell 与非 cell 用同一 overflow 映射。
        let mut overflow_x = computed.map_or(OverflowClip::Visible, |s| convert_overflow_to_clip(&s.overflow_x));
        let mut overflow_y = computed.map_or(OverflowClip::Visible, |s| convert_overflow_to_clip(&s.overflow_y));
        // R3923（CSS Overflow 3 §3.3 / CSS2.1 §11.1.1 overflow propagation）：html 的 overflow
        // 为 visible 时，body（html 的 body 子元素）的非 visible overflow 传播到视口，body
        // 自身 used value = visible（不再按自身 padding-box 裁剪）。ZW 无视口滚动，传播值
        // 无消费方（静态画布 = 视口裁剪近似 no-op），只需落实「body 不自裁」半边。
        // driving：background-origin/*-box_with_size ref 页（body overflow-y:hidden 拉行元素
        // 此前被裁掉底 border，chromium 全可见）+ CSS2/visufx overflow-propagation-*。
        // CSS Containment 1/2：body 或 html 任一含非 none containment（layout/size/style/paint
        // 任一，strict/content/Custom 含之）→ 传播被抑制（driving: css-contain
        // contain-body-overflow-001/003/004 + contain-html-overflow-001..004）。
        // 逐轴判定（html 两轴均 visible 才触发传播；body 非可见轴清为 Visible）。
        if computed.is_some_and(|s| s.overflow_x != OverflowValue::Visible || s.overflow_y != OverflowValue::Visible)
            && let Some(zero_dom::NodeKind::Element(body_elem)) = dom_id.and_then(|id| doc.get(id)).map(|n| &n.kind)
            && body_elem.local_name() == "body"
            && let Some(html_id) = dom_id.and_then(|id| doc.get(id)).and_then(|n| n.parent)
            && doc
                .get(html_id)
                .is_some_and(|p| matches!(&p.kind, zero_dom::NodeKind::Element(pe) if pe.local_name() == "html"))
            && let Some(html_style) = styles.get(&html_id)
            && html_style.overflow_x == OverflowValue::Visible
            && html_style.overflow_y == OverflowValue::Visible
            && matches!(html_style.contain, ContainComputedValue::None)
            && computed.is_some_and(|s| matches!(s.contain, ContainComputedValue::None))
        {
            overflow_x = OverflowClip::Visible;
            overflow_y = OverflowClip::Visible;
        }
        // CSS Overflow 3 §3：overflow-clip-margin 仅对 overflow:clip 生效（paint 期消费）。
        // length 在此 resolve 为 px（em 按本元素 font-size；%/auto/vmin 等无意义 → 0 = 裁到基准盒边）。
        // box_kind 初值 PaddingBox、length 初值 0 → 与既有 overflow 裁剪到 padding-box 一致（零行为变更）。
        let font_size_px = computed.map_or(16.0, |s| match s.font_size {
            LengthValue::Px(v) => v,
            _ => 16.0,
        });
        let overflow_clip_margin = computed
            .map(|s| {
                let m = &s.overflow_clip_margin;
                let len = match &m.length {
                    LengthValue::Px(v) => *v,
                    LengthValue::Em(v) => v * font_size_px,
                    LengthValue::Rem(v) => v * 16.0,
                    _ => 0.0,
                };
                (m.box_kind, len as f32)
            })
            .unwrap_or((OverflowClipMarginBox::PaddingBox, 0.0));
        // CSS 2.1 §9.4.1: display:flow-root 和 display:inline-block 都建立 BFC。
        // CSS Containment §3/§4：contain:layout / contain:paint 也建立独立格式化上下文
        //（BFC）——隔离浮动（祖先 float 不侵入、内部 float 不溢出）+ 阻止与后代的 margin 折叠。
        // 仅对生成块容器盒的元素生效（排除 inline 非-原子 / contents / none）：避免 display:inline
        // + contain 元素被 apply_inline_block_float_avoidance（float_positioning.rs，按
        // `is_flow_root && !is_block_level` 识别 inline-block）误判为 inline-block 走 float 排斥。
        // driving: WPT css-contain contain-layout/paint-formatting-context-float/margin-*。
        let is_flow_root = computed.is_some_and(|s| {
            matches!(s.display, DisplayValue::FlowRoot | DisplayValue::InlineBlock)
                || ((s.contain.has_layout() || s.contain.has_paint())
                    && !matches!(
                        s.display,
                        DisplayValue::Inline | DisplayValue::Contents | DisplayValue::None
                    ))
        });
        let is_multicol = computed.is_some_and(|s| {
            use zero_style_system::property::types::{ColumnCountComputedValue, ColumnWidthComputedValue};
            !matches!(s.column_count, ColumnCountComputedValue::Auto)
                || !matches!(s.column_width, ColumnWidthComputedValue::Auto)
        });
        // R3814：table-caption 盒标记（establishes_bfc 用——caption 内子 margin 不外塌）。
        let is_table_caption = computed.is_some_and(|s| matches!(s.display, DisplayValue::TableCaption));
        let is_layout_container = computed.is_some_and(|s| {
            matches!(
                s.display,
                DisplayValue::Flex
                    | DisplayValue::InlineFlex
                    | DisplayValue::Grid
                    | DisplayValue::InlineGrid
                    | DisplayValue::Table
                    | DisplayValue::InlineTable
            )
        });
        let is_block_level = computed.is_some_and(|s| {
            matches!(
                s.display,
                DisplayValue::Block
                    | DisplayValue::Flex
                    | DisplayValue::InlineFlex
                    | DisplayValue::Grid
                    | DisplayValue::InlineGrid
                    | DisplayValue::ListItem
                    | DisplayValue::FlowRoot
                    | DisplayValue::Table
                    | DisplayValue::InlineTable
                    | DisplayValue::TableCaption
                    // R3991：run-in 主盒为块级（并入态自身无独立盒；fallback 态按 spec 块化）。
                    | DisplayValue::RunIn
            ) || !matches!(s.float, FloatValue::None)
                && matches!(s.display, DisplayValue::Inline | DisplayValue::InlineBlock)
        }) || is_anon_fragment;
        let is_relative =
            computed.is_some_and(|s| matches!(s.position, PositionValue::Relative | PositionValue::Sticky));
        let is_positioned = is_absolute || is_fixed || is_relative;
        let z_index = computed.map_or(0, |s| match s.z_index {
            ZIndexValue::Auto => 0,
            ZIndexValue::Integer(z) => z,
        });
        // CSS 堆叠上下文触发器：
        // (1) CSS 2.1：positioned 元素 + z-index 显式整数（z-index: auto 不建 SC，
        //     其 positioned 后代参与父级 SC）。
        // (2) opacity < 1（CSS3）：opacity<1 建立堆叠上下文。R504 的全局 positioned-
        //     descendant 延迟会把 positioned 后代上提到最近 scope 祖先；若 opacity 元素
        //     非 scope，其 positioned 后代被上提到祖先的图元范围之外，paint_node 末尾
        //     对 [counts_before, now] 应用的 opacity（painter/mod.rs）会漏掉它们——
        //     opacity:0 不隐藏内容的回归（R505）。故 opacity<1 元素必须为 scope。
        // (3) isolation: isolate（CSS Compositing §3）：显式建立堆叠上下文，隔离后代
        //     与祖先背景的混合（mix-blend-mode 不应穿透到 isolate 元素之外）。R2302 补——
        //     旧 impl 仅 parse/store isolation 字段不触发 SC（spec 缺口，类 contain R2299）。
        // CSS Flexbox 1 §5.4 (https://www.w3.org/TR/css-flexbox-1/#painting) &
        // CSS Grid 1 §4.4 (https://www.w3.org/TR/css-grid-1/#z-order):
        // flex / grid item 显式声明整数 z-index（非 auto）时，即使 position: static 也建立堆叠上下文。
        let is_flex_or_grid_item = !is_absolute
            && !is_fixed
            && dom_id
                .and_then(|id| {
                    let mut p = doc.get(id)?.parent;
                    while let Some(pid) = p {
                        if let Some(ps) = styles.get(&pid) {
                            if matches!(ps.display, DisplayValue::Contents) {
                                p = doc.get(pid)?.parent;
                                continue;
                            }
                            return Some(matches!(
                                ps.display,
                                DisplayValue::Flex
                                    | DisplayValue::InlineFlex
                                    | DisplayValue::Grid
                                    | DisplayValue::InlineGrid
                            ));
                        }
                        p = doc.get(pid)?.parent;
                    }
                    None
                })
                .unwrap_or(false);
        let creates_stacking_context =
            computed.is_some_and(|s| Self::style_creates_stacking_context(is_positioned || is_flex_or_grid_item, s));

        // 从 taffy 提取原始值
        let mut x = layout.location.x;
        let mut y = layout.location.y;
        let mut width = layout.size.width;
        let mut height = layout.size.height;
        let mut border_top = layout.border.top;
        let mut border_right = layout.border.right;
        let mut border_bottom = layout.border.bottom;
        let mut border_left = layout.border.left;
        let mut padding_top = layout.padding.top;
        let mut padding_right = layout.padding.right;
        let mut padding_bottom = layout.padding.bottom;
        let mut padding_left = layout.padding.left;
        let mut margin_top = layout.margin.top;
        let mut margin_right = layout.margin.right;
        let mut margin_bottom = layout.margin.bottom;
        let mut margin_left = layout.margin.left;

        // 未取整层在 unbounded 上下文（如 float 内 auto 尺寸）可含 NaN/inf（taffy inf
        // 算术；取整层经 round_layout 保序为 inf）——非有限时整体回退取整层，保 R1964
        // 竖排 float 的 inf 语义，仅有限分数场景走未取整约束（t-p113）。判定与回退
        // 须在竖排轴交换之前：有限性与轴无关，回退副本随后随下方交换块一同变换，
        // 竖排语义与 kill-switch off 的取整层表达式逐项一致（DEF-1，t-p113 返修）。
        if !unrounded.size.width.is_finite() || !unrounded.size.height.is_finite() {
            unrounded = layout;
        }
        // 当父元素具有垂直书写模式时，taffy 的布局结果是轴交换后的，
        // 需要交换回正确的视觉坐标。
        // 与 tree.rs 中的 apply_vertical_writing_mode 轴交换配合使用：
        // 输入时将 CSS 垂直属性交换到 taffy 水平模型，输出时交换回视觉坐标。
        // R6922：正交 flex 根的 item 豁免——根按物理帧翻译方向进 taffy（tree.rs
        // R6922 臂），item 样式未交换、taffy 帧即物理帧，交换会把它转置成 junk。
        // 谓词由递归侧（下方 is_r6922_flex_root）随帧传递，与 tree.rs 免交换臂
        // 同构，两处须同步修改。
        if matches!(
            parent_writing_mode,
            WritingModeValue::VerticalRl | WritingModeValue::VerticalLr
        ) && !parent_is_r6922_flex_root
        {
            // 交换位置
            std::mem::swap(&mut x, &mut y);
            // 交换尺寸
            std::mem::swap(&mut width, &mut height);
            // 交换边框
            std::mem::swap(&mut border_top, &mut border_left);
            std::mem::swap(&mut border_bottom, &mut border_right);
            // 交换内边距
            std::mem::swap(&mut padding_top, &mut padding_left);
            std::mem::swap(&mut padding_bottom, &mut padding_right);
            // 交换外边距
            std::mem::swap(&mut margin_top, &mut margin_left);
            std::mem::swap(&mut margin_bottom, &mut margin_right);
            // 未取整层同变换（t-p113：与下方 content_width/height 同源）
            std::mem::swap(&mut unrounded.size.width, &mut unrounded.size.height);
            std::mem::swap(&mut unrounded.border.top, &mut unrounded.border.left);
            std::mem::swap(&mut unrounded.border.bottom, &mut unrounded.border.right);
            std::mem::swap(&mut unrounded.padding.top, &mut unrounded.padding.left);
            std::mem::swap(&mut unrounded.padding.bottom, &mut unrounded.padding.right);
        }

        // declared_margin_top: 计算样式声明的 margin-top（仅水平书写模式 + Px 长度时有效）。
        // 用于检测 taffy 把 float 当作普通 block 导致容器 margin-top 与首个 float
        // 子元素的 margin 错误折叠（CSS §8.3.1：float 的 margin 不折叠）。
        // 非 Px 长度（Percent/Auto）或垂直书写模式下回退为布局值，不触发修正。
        let declared_margin_top = if matches!(parent_writing_mode, WritingModeValue::HorizontalTb) {
            computed
                .and_then(|c| match &c.margin_top {
                    zero_css_parser::values::LengthValue::Px(v) => Some(*v as f32),
                    _ => None,
                })
                .unwrap_or(margin_top)
        } else {
            margin_top
        };
        // R1321：declared_margin_bottom 镜像 declared_margin_top，供 §8.3.1 sibling-shift
        // 区分泄漏 trailing 链 vs 容器自身 declared margin-bottom（margin-collapse-027 #div2）。
        let declared_margin_bottom = if matches!(parent_writing_mode, WritingModeValue::HorizontalTb) {
            computed
                .and_then(|c| match &c.margin_bottom {
                    zero_css_parser::values::LengthValue::Px(v) => Some(*v as f32),
                    _ => None,
                })
                .unwrap_or(margin_bottom)
        } else {
            margin_bottom
        };
        // CSS §10.3.5：width:auto 的浮动元素应 shrink-to-fit。记录 width:auto 标记
        //（仅水平书写模式）供 float 后处理收缩宽度。
        // R4086：width:stretch 同样标记——converter 已把 Stretch 映射 auto（fill CB），
        // BFC/float-avoidance 收缩（css-sizing-4 §7.2：stretch 须回避 float）依赖本标记。
        // R4237（css-sizing-4 §6.1）：float 自身的 width:stretch **不入** auto 标记——
        // float 的 stretch 是 fill CB（converter percent(1.0)），非 shrink-to-fit；标记为
        // auto 会触发 R1015 shrink-to-fit 臂/收缩 pass 把 200 宽 stretch float 缩回内容宽
        //（stretch-float：empty float 塌 0 红底外露）。非 float 的 stretch 维持 R4086 行为
        //（BFC/float-avoidance 收缩依赖本标记）。
        let declared_width_stretch = matches!(parent_writing_mode, WritingModeValue::HorizontalTb)
            && computed.is_some_and(|c| {
                matches!(c.width, zero_css_parser::values::LengthValue::Stretch)
                    && !matches!(float, FloatValue::Left | FloatValue::Right)
            });
        let declared_width_auto = matches!(parent_writing_mode, WritingModeValue::HorizontalTb)
            && computed.is_some_and(|c| {
                let auto_or_stretch = matches!(
                    c.width,
                    zero_css_parser::values::LengthValue::Auto | zero_css_parser::values::LengthValue::Stretch
                );
                let is_stretch_float = matches!(c.width, zero_css_parser::values::LengthValue::Stretch)
                    && matches!(float, FloatValue::Left | FloatValue::Right);
                auto_or_stretch && !is_stretch_float
            });
        let declared_width_px = if matches!(parent_writing_mode, WritingModeValue::HorizontalTb) {
            computed.and_then(|c| {
                resolve_definite_width_border_box(c, padding_left + padding_right + border_left + border_right)
            })
        } else {
            None
        };
        // R1277 ④：记录 height:auto 供 float 后处理收缩守卫（显式高度容器不被收缩）。
        // R4060：contain:size（含 strict）标志——converter 已写 CIS-or-0 definite 高，
        // 后处理 auto-height 重算 pass 据此跳过（见 types has_size_containment）。
        // R5153：container-type:size 蕴含 size containment（css-contain-5 §3.1）——
        // effective 口径与 converter ct_size_containment 一致（kill-switch 同源）。
        let has_size_containment = computed.is_some_and(|c| {
            c.contain.has_size()
                || (crate::converter::container_type_contain_enabled()
                    && c.container_type == zero_style_system::property::types::ContainerType::Size)
        });
        let declared_height_auto =
            computed.is_some_and(|c| matches!(c.height, zero_css_parser::values::LengthValue::Auto));
        // k180（css-values-5 §8）：height 槽 calc-size 承载且 taffy style 高已被
        // 布局期解析写定（definite Length——槽 capture 留 Auto，唯 S2b pass 写
        // definite）→ 盒高即解析值。供 BFC auto-height 内容回填守卫排除。
        let calc_size_slot_height = computed
            .is_some_and(|c| c.calc_size_slots.as_ref().is_some_and(|sl| sl.height.is_some()))
            && taffy
                .style(taffy_id)
                .ok()
                .is_some_and(|ts| ts.size.height.tag() == taffy::style::Dimension::length(0.0).tag());
        // R1730 Slice 5 续：记录 margin-left/right:auto（仅水平书写模式）供多-float BFC 协调
        // 「margin-auto 右对齐到最左 obstructing float 左缘」特化（floats-wrap-top-below-bfc-001r）。
        // 垂直书写模式下物理 left/right 对应逻辑 top/bottom，协调路径水平 only，故 vertical 默认 false。
        let margin_left_auto = matches!(parent_writing_mode, WritingModeValue::HorizontalTb)
            && computed.is_some_and(|c| matches!(c.margin_left, zero_css_parser::values::LengthValue::Auto));
        let margin_right_auto = matches!(parent_writing_mode, WritingModeValue::HorizontalTb)
            && computed.is_some_and(|c| matches!(c.margin_right, zero_css_parser::values::LengthValue::Auto));

        // 计算内容区域
        let content_x = border_left + padding_left;
        let content_y = border_top + padding_top;
        // t-p113：IFC 约束宽/高取未取整层——`round_layout` 累计整数取整可把文本固有宽
        // 削到内容宽以下（127.40625→127），Phase A IFC 以该值断行产生假折行；Chrome 保
        // LayoutUnit 1/64 精度无此问题（CSS Flexbox §9.1
        // https://drafts.csswg.org/css-flexbox-1/#algo-main item main size 由内容解析）。
        // 盒几何（location/size/border/padding，绘制与 gBCR）维持取整层不变；
        // 整数输入下两层恒等，仅分数宽场景生效。
        let content_width = if ifc_unrounded_content_width_enabled() {
            (unrounded.size.width
                - unrounded.border.left
                - unrounded.border.right
                - unrounded.padding.left
                - unrounded.padding.right)
                .max(0.0)
        } else {
            (width - border_left - border_right - padding_left - padding_right).max(0.0)
        };
        let mut content_height = if ifc_unrounded_content_width_enabled() {
            (unrounded.size.height
                - unrounded.border.top
                - unrounded.border.bottom
                - unrounded.padding.top
                - unrounded.padding.bottom)
                .max(0.0)
        } else {
            (height - border_top - border_bottom - padding_top - padding_bottom).max(0.0)
        };

        // 递归提取子节点（使用此元素自身的 writing mode；R4452：根元素例外——
        // taffy 树唯无父节点即根，其子代帧取传播后 effective wm（extract 根调用
        // 传入的 root_cb_wm）。principal 传播（R4450）使根帧转置时根 computed 仍
        // 可为 htb，按 computed 传会使 body 与根异帧（建树端 build_subtree 同构
        // 特判，tree.rs root_effective_wm 字段注），taffy 把首子列 gap margin 错
        // 折进物理 y（探针 zz_probe4452 Q1 body y=16/chrome 8，Q4 html 显式
        // vertical 全转置帧则正确）。
        // R6922：本节点是否为正交 flex 根（父 htb + 自身 vertical 写向 + flex 容器）
        // ——为真时子代免 un-transpose（taffy 帧即物理帧，tree.rs 翻译臂的输出侧
        // 接力），并改走物理帧 content-box rebasing + RL 行序镜像（下方臂）。
        let is_r6922_flex_root = own_writing_mode.is_vertical_block_flow()
            && matches!(parent_writing_mode, WritingModeValue::HorizontalTb)
            && matches!(
                computed.map(|s| &s.display),
                Some(DisplayValue::Flex | DisplayValue::InlineFlex)
            );
        let child_frame_wm = if taffy.parent(taffy_id).is_none() {
            parent_writing_mode.clone()
        } else {
            own_writing_mode.clone()
        };
        let children_taffy = taffy.children(taffy_id).unwrap_or_default();
        let mut children_boxes = Vec::with_capacity(children_taffy.len());
        for child_taffy in &children_taffy {
            children_boxes.push(Self::extract_layout(
                taffy,
                *child_taffy,
                taffy_to_dom,
                styles,
                &child_frame_wm,
                doc,
                r109,
                matches!(
                    computed.map(|s| &s.display),
                    Some(DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid)
                ),
                // R6922 帧域随子树传播（对应 tree.rs `r6922_zone_for_children`）：
                // 根的整棵 item 子树保持物理帧——孙代免 un-transpose，否则交换帧
                // 尺寸污染 item 的 taffy 内容尺寸（b auto 宽 intrinsic 30→10）。
                parent_is_r6922_flex_root || is_r6922_flex_root,
            ));
        }

        // taffy 的 `Layout::location` 是子节点 border box 相对**父 border box** 的偏移，
        // 已包含父 padding+border（见 taffy `Layout::content_box_y = location.y + border +
        // padding`）。但本引擎的绘制层与后处理（inline IFC 子节点、abspos 线程）一致采用
        // 「子节点坐标相对父**内容盒**」的约定（painter 在 child_offset 上叠加 padding+border）。
        // 因此对 taffy 定位的块级/inline-block 子节点，需把其 border-box 相对坐标换算为
        // 内容盒相对坐标（减去自身 content_x/y），否则父级每有 padding/border 就把子树整体
        // 下移/右移一份（重复计入），如 welcome.html 顶部 36px 垂直偏移。
        // 仅水平书写模式应用（垂直模式轴交换路径另算，避免回归）。
        // 注意：float 后处理会覆写浮动子节点的位置，此处换算对它们无害；
        // abspos/fixed 子节点由 adjust_absolute_* 线程按 border-box 相对约定单独处理
        //（其坐标语义与绘制层双计补偿自洽），此处跳过以保持其既有行为。
        if matches!(own_writing_mode, WritingModeValue::HorizontalTb) {
            for child in &mut children_boxes {
                if child.is_absolute || child.is_fixed {
                    // R787 实验：CSS §10.1 abspos/fixed 的 CB = 最近 positioned 祖先
                    // **padding-box**。taffy 给 abspos 的 location 是 content-box origin
                    //（border+padding），减去 padding 得 padding-box origin（border），
                    // 仍保持 abspos border-box 相对约定。viewport-CB abspos 由
                    // adjust_absolute_pct_to_viewport 覆写 x/y，此处调整被覆盖，无冲突。
                    // R5378：残留的父 border 由 fix_abspos_cb_border 统一剥（含 static
                    // 中间层——R1398 时仅 positioned 父，static 父臂残差②）。
                    child.x -= padding_left;
                    child.y -= padding_top;
                } else {
                    child.x -= content_x;
                    child.y -= content_y;
                }
            }
        } else if own_writing_mode.is_vertical_block_flow()
            // R4473 收窄：float 容器（float 流定位/子位 rebake 自有约定）与 flex 容器
            //（taffy flex 项定位走主/交叉轴解析，frame 归一口径未证）不在本臂——
            // flexbox-overflow-padding-002（vertical flex +25px 帧误减 1.05% 翻红）与
            // block-flow-direction-vlr-008（float 容器 5.17% 翻红）归因后排除。
            // R6922 放开：正交 flex 根已按物理帧翻译（tree.rs R6922 臂），taffy 帧即
            // 物理帧，与 htb 容器同口径吃 border+padding rebasing（R4473 时代的 +25px
            // 帧误减病根是交换帧 junk，翻译帧不再存在）。
            && computed.is_some_and(|s| matches!(s.float, FloatValue::None))
            && (!matches!(
                computed.map(|s| &s.display),
                Some(DisplayValue::Flex | DisplayValue::InlineFlex)
            ) || is_r6922_flex_root)
        {
            // R4473：vertical 容器同一换算（轴交换版）——taffy location 同样 border-box
            // 相对，vertical 父的子盒经 extract 轴交换（x=taffy.y / y=taffy.x）后仍携带
            // 父 frame（taffy 轴 = 物理 y/x），paint/dump 累计再加父 frame → 帧双重计入
            //（vrl-021：ul padding-top 1em 令 li rel y=+20 应 0，文本随盒 +20px，旧
            // −0.8em 字形上移部分抵消掩盖，R4472 深度位修正后诚实暴露 5 案翻红）。
            // 父 taffy frame 已随本盒 extract 交换为物理值：taffy border.left/padding.left
            // = 物理 border_top/padding_top（换算 Y 分量），taffy border.top/padding.top
            // = 物理 border_left/padding_left（换算 X 分量）。abspos/fixed 同水平臂跳过。
            for child in &mut children_boxes {
                if child.is_absolute || child.is_fixed {
                    continue;
                }
                child.x -= border_left + padding_left;
                child.y -= border_top + padding_top;
            }
            // R6922：RL 根行序镜像——taffy 物理帧的 flex 行沿 cross 轴左→右堆叠
            //（LR 语义），vertical-rl 块流右→左：流内 item x 镜像到内容盒对称位
            //（x' = content_w − x − w；taffy flexbox RTL 臂同形，flexbox.rs
            // contribution_location）。容器尺寸物理未交换，content_w 直接可减；
            // margin 槽位不镜像（R5468 同律：位置通道自洽优先；vertical-RL flex
            // item margin 域 FIXME 无 corpus 驱动），abspos/fixed 由
            // fix_vertical_mode_abs_pos 通道接管不在此翻。
            // 门：仅翻译后 row 族（taffy Column/ColumnReverse——cross = taffy x）。
            // 翻译后 column 族（CSS column/row-reverse 主轴镜像，taffy Row/RowReverse
            // ——x = 主轴，taffy RTL 臂已吸收右→左/反向）镜像会把主轴位序打回左锚。
            if is_r6922_flex_root
                && own_writing_mode == WritingModeValue::VerticalRl
                && matches!(
                    taffy.style(taffy_id).map(|s| s.flex_direction),
                    Ok(taffy::style::FlexDirection::Column | taffy::style::FlexDirection::ColumnReverse)
                )
            {
                let content_w = (width - border_left - border_right - padding_left - padding_right).max(0.0);
                for child in &mut children_boxes {
                    if child.is_absolute || child.is_fixed || !matches!(child.float, FloatValue::None) {
                        continue;
                    }
                    child.x = content_w - child.x - child.width;
                }
            }
            // 刀 k38446（css-writing-modes-3 §2/§5 + css-flexbox-1 §5.1/§9.3）：行内轴
            // 镜像——竖排根内翻译后 CSS column 族（taffy Row 族，cross = 物理竖直 =
            // CSS 行内轴）的 cross 几何随行内基向：rtl（vrl/vlr）或 sideways-lr+ltr
            // 行内基向自底向上，taffy 中性 Ltr 的 cross-start 恒物理顶，行内项对齐
            // ＋wrap 线堆叠全落错侧（negative-overflow oracle：vrl/vlr rtl column 族
            // 溢出顶侧真实可达、slr ltr 同向；原口径项锚顶/线向下堆 → 溢出落
            // scroll origin 不可达侧）。镜像 y 到内容盒对称位（y' = content_h − y − h；
            // 上方 RL 行序镜像同构，纯几何：线序镜像＝堆叠翻边、行内项位镜像＝对齐
            // 侧翻边，wrap-reverse 语义随几何自洽）。margin 槽位不镜像（R5468 同律，
            // 同上 RL 臂口径）；abspos/fixed 由 fix_vertical_mode_abs_pos 通道接管。
            // 门：inline_up = rtl != sideways_lr（tree.rs R4443 同式谓词——slr 行内
            // 基向反转，ltr 行内自底向上）；slr+rtl 行内自顶向下不翻（oracle slr-rtl
            // column 臂）。上方 x 镜像（RL 行序，块轴）与本臂（行内轴）轴位正交，
            // 双臂可同时作用。
            if is_r6922_flex_root
                && computed.is_some_and(|s| {
                    matches!(s.direction, zero_style_system::DirectionValue::Rtl) != s.writing_mode_sideways_lr
                })
                && matches!(
                    taffy.style(taffy_id).map(|s| s.flex_direction),
                    Ok(taffy::style::FlexDirection::Row | taffy::style::FlexDirection::RowReverse)
                )
            {
                let content_h = (height - border_top - border_bottom - padding_top - padding_bottom).max(0.0);
                for child in &mut children_boxes {
                    if child.is_absolute || child.is_fixed || !matches!(child.float, FloatValue::None) {
                        continue;
                    }
                    child.y = content_h - child.y - child.height;
                }
            }
            // 刀 k38394（css-writing-modes-3 §7.1 + css-align-3 #content-distribution）：
            // own-vertical-rl grid 行序镜像——k38391 转置域（父 htb＋自身竖排＋grid
            // 容器＋非 R6922 zone）内 taffy 行轴（转置帧 Y 槽＝物理 X）按 LR 语义分
            // 布，而 vertical-rl 块流右→左：流内 item x 镜像到内容盒对称位（margin
            // box 镜像式见循环内注释；上方 R6922 flex 根镜像臂同构，taffy flexbox
            // RTL 臂 contribution_location 同形）。镜像纯几何（track 指派/尺寸/gap/
            // 分布值集均轴对称），abspos/fixed 由 fix_vertical_mode_abs_pos 通道接管
            // 不在此翻。域较 tree.rs grid_space_transpose 窄：仅 definite width 容器
            //＋逐项 track-fill 门（下方两处门内注释），tree.rs 无需同步该窄化（转
            // 置输入域不变，本臂纯输出几何）。
            // 子面：direction:rtl 行内轴（物理 Y）镜像由 converter direction 直进
            // taffy（converter/mod.rs DirectionValue 映射）＋taffy grid rtl 臂在转置
            // 帧内吸收，不在此臂。
            if own_writing_mode == WritingModeValue::VerticalRl
                && matches!(parent_writing_mode, WritingModeValue::HorizontalTb)
                && !parent_is_r6922_flex_root
                && matches!(
                    computed.map(|s| &s.display),
                    Some(DisplayValue::Grid | DisplayValue::InlineGrid)
                )
                // definite width 门（k38394 solo-c 归因）：auto/fit-content 宽容器
                // 的 taffy 宽本身 junk（margin-auto-rl-001 extract w=0，harness 读数
                // 由下游 extent 消费者重建），镜像 x 会翻转其重建结果
                //（grid-item-margin-auto-columns-rows-vertical-rl-001 4P→4F 实证）；
                // 全部 F2P 案容器均 Px 声明宽（400/300/200px），窄门保赢家面。
                && declared_width_px.is_some()
                // kill-switch（惯例同族）：=0 逐字节还原无镜像行为。短路链末位，
                // 仅竖排 grid 节点触达，不逐节点常读（bench-gate 同律）。
                && std::env::var("ZW_K38394_MIRROR").as_deref() != Ok("0")
            {
                let content_w = (width - border_left - border_right - padding_left - padding_right).max(0.0);
                // 逐项 align 门（census 归因 k38394）：显式块轴对齐（start/end/
                // self-*/baseline 族）的 item x 由 css-align-3 §5.2 子自身轴语义解
                // 析——LR 转置帧＋tree.rs 子样式翻译已与 WPT 期望一致（
                // grid-self-alignment vrl 段 24 案、grid-align-baseline 族、
                // grid-align-baseline-flex-002 align-items: first baseline 基线全绿
                // 实证），全项镜像把它们翻到错误侧（census P2F=62 主因）。镜像仅
                // 作用于 align-content 轨道分布决定的 track-fill 项（auto/normal/
                // stretch/center——center 镜像不变式，与轨道镜像保持一致）。Auto 项
                // 按容器 align-items 解析（显式非 normal 随显式对齐跳过）。
                let container_align = computed.map(|c| &c.align_items);
                for child in &mut children_boxes {
                    if child.is_absolute || child.is_fixed || !matches!(child.float, FloatValue::None) {
                        continue;
                    }
                    let aligned = child
                        .node_id
                        .and_then(|id| styles.get(&id))
                        .map(|s| match (&s.align_self, container_align) {
                            (zero_css_parser::values::AlignmentValue::Auto, Some(ca))
                                if !matches!(
                                    ca,
                                    zero_css_parser::values::AlignmentValue::Auto
                                        | zero_css_parser::values::AlignmentValue::Normal
                                ) =>
                            {
                                !matches!(
                                    ca,
                                    zero_css_parser::values::AlignmentValue::Stretch
                                        | zero_css_parser::values::AlignmentValue::Center
                                )
                            }
                            (a, _) => !matches!(
                                a,
                                zero_css_parser::values::AlignmentValue::Auto
                                    | zero_css_parser::values::AlignmentValue::Normal
                                    | zero_css_parser::values::AlignmentValue::Stretch
                                    | zero_css_parser::values::AlignmentValue::Center
                            ),
                        })
                        .unwrap_or(true);
                    if aligned {
                        continue;
                    }
                    // margin box 镜像（margin 槽物理语义）：镜像 margin box 边缘后按
                    // 物理 margin 重取 border box——x' = cw − (x + w + mr) + ml。零
                    // margin 退化纯几何式；非对称 margin 项（如
                    // grid-items-minimum-width-vertical-rl-002 width60+marginRight10）
                    // 若按纯几何式位移会越出内容盒右缘（margin 槽仍挂物理右侧），
                    // 下游 R5474 族 extent 消费者（ortho_wfix_content_extent
                    // max(x+w+mr)）据此把容器宽重写成 90（taffy 真值 80）——本式保证
                    // 镜像后 margin box 仍在 [0, cw] 内，extent 消费者值不变。
                    child.x = content_w - child.x - child.width - child.margin_right + child.margin_left;
                }
            }
            // R6922G5（css-align-3 §9.2 + css-flexbox-1 §8.3/§9.4）：zone row 族根的
            // 基线共享组定位——GEN5 模型（chrome 四探针勘形 2026-12-12，
            // .acceptance/wptfyi-css/k341/gen5/）：① 参与项按兼容性分组，兼容类 ≡
            // 基线同一物理侧（同 block flow + 同 preference / 反之，faces_right =
            // (wm==rl) == (pref==last) 的取反）；② 组向基线面朝侧 flush：左向组
            // B = content_left + max(ml + baseline_x)、右向组
            // B = content_right − max(mr + w − baseline_x)——距离量到 margin edge，
            // 最远项 margin box 贴容器边；③ 组内其余项按共享基线挂线：
            // border_x = B − baseline_x。flex-align-baseline-003 期望
            // 120/105/126/20/35/42（组A B=150 flush 右 / 组B B=50 flush 左）。
            // §9.4 参与条件：item 行内轴平行容器主轴（row 根主轴竖直 → item 自身
            // 竖排 WM）、有效 preference baseline 族（§5.2 self 覆盖容器）、交叉
            // margin 非 auto。基线值（item border-box 左缘起）：空叶 = border box
            // 中央合成（css-align-3 §9.1，与测量侧空叶 explicit_h/2 臂同语义）；
            // 竖排文本叶 = 行盒半高（列宽 = line-height，vlr 列左→右堆叠首列在左 /
            // vrl 右→左首列在右，first/last 各取对应列半高侧，加 border+padding 到
            // border-box 口径）。深层容器项基线 FIXME（维持 taffy start 回退位）；
            // wrap 多行分组 FIXME（基线 wrap 页现行为 Fail，无回退风险）。跑在 RL
            // 镜像之后：参与项 x 全量重写，非参与项维持镜像位。
            if is_r6922_flex_root
                && matches!(
                    taffy.style(taffy_id).map(|s| s.flex_direction),
                    Ok(taffy::style::FlexDirection::Column | taffy::style::FlexDirection::ColumnReverse)
                )
            {
                let content_w = (width - border_left - border_right - padding_left - padding_right).max(0.0);
                // 单行门：wrap 容器基线组按 flex 行划分（css-flexbox-1 §8.3 行内
                // 共享），extract 侧无 taffy 行界可依——多行容器整臂跳过（维持
                // taffy 逐行 start 位）。R6922G14 单行判据 = 流内 item 主轴外尺寸
                // 总和 ≤ 内容盒（css-flexbox-1 §7.2 行拟合口径，主轴 margin 计入，
                // styles 缺席按 0）；总和超出 ⟺ 真多行——grow 每行至多填满内容盒，
                // 两行起总和必超。gen6 原判用事后盒位（c.y+h ≤ 内容盒）：taffy 已
                // 换行的容器逐行都装得下，判恒单行 → G5 跨行并组把行 B 基线子摆
                // 回首行位（multiline-align-self 34/36/42/44 gen5 回归实证）。
                // 溢出单行（nowrap 高 item 超容器）不误判：nowrap 直接放行。
                let g5_content_main = height - border_top - border_bottom - padding_top - padding_bottom;
                let g5_multi_line = matches!(
                    taffy.style(taffy_id).map(|s| s.flex_wrap),
                    Ok(taffy::style::FlexWrap::Wrap | taffy::style::FlexWrap::WrapReverse)
                ) && children_boxes
                    .iter()
                    .filter(|c| !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None))
                    .map(|c| {
                        c.height
                            + c.node_id
                                .and_then(|nid| styles.get(&nid))
                                .map(|cs| {
                                    crate::inline_finalization::resolve_definite_real_length(&cs.margin_top, cs)
                                        .unwrap_or(0.0)
                                        + crate::inline_finalization::resolve_definite_real_length(
                                            &cs.margin_bottom,
                                            cs,
                                        )
                                        .unwrap_or(0.0)
                                })
                                .unwrap_or(0.0)
                    })
                    .sum::<f32>()
                    > g5_content_main + 0.5;
                struct G5BaselinePart {
                    idx: usize,
                    faces_right: bool,
                    baseline_x: f32,
                    ml: f32,
                    mr: f32,
                    width: f32,
                    /// 项内是否含真实文本（可折叠空白不算）——KV3 合成组翻边判定。
                    has_text: bool,
                }
                // R6922G15：wrap 正向多行容器进每行基线组臂（下方 multi 分支）；
                // wrap-reverse 多行维持整臂跳过——taffy 逐行反向堆叠位与 chrome
                // 贴行 start 位重合（multiline-align-self 34/36/42/44 gen14 实证
                // 50/20 全过），无组位移需求。
                let g5_wrap_forward = !g5_multi_line
                    || matches!(
                        taffy.style(taffy_id).map(|s| s.flex_wrap),
                        Ok(taffy::style::FlexWrap::Wrap)
                    );
                if g5_wrap_forward {
                    let mut g5_parts: Vec<G5BaselinePart> = Vec::new();
                    for (idx, child) in children_boxes.iter().enumerate() {
                        if child.is_absolute || child.is_fixed || !matches!(child.float, FloatValue::None) {
                            continue;
                        }
                        let Some(nid) = child.node_id else { continue };
                        let Some(cs) = styles.get(&nid) else { continue };
                        if !cs.writing_mode.is_vertical_block_flow() {
                            continue;
                        }
                        let g5_pref_last = match &cs.align_self {
                            // §5.2 auto 继承容器：容器非 baseline 族（normal/stretch 等）
                            // → 非参与——wm 继承使 align-content 页 item 全竖排，误参与
                            // 会把整页 item 拉成基线组（gen6 电池 wmvert-001 34 键回退
                            // 实证）；显式 normal ≠ baseline 族，一并排除。
                            zero_css_parser::values::AlignmentValue::Auto => match computed.map(|s| &s.align_items) {
                                Some(zero_css_parser::values::AlignmentValue::Baseline) => false,
                                Some(zero_css_parser::values::AlignmentValue::LastBaseline) => true,
                                _ => continue,
                            },
                            zero_css_parser::values::AlignmentValue::Baseline => false,
                            zero_css_parser::values::AlignmentValue::LastBaseline => true,
                            _ => continue,
                        };
                        let g5_ml = crate::inline_finalization::resolve_definite_real_length(&cs.margin_left, cs);
                        let g5_mr = crate::inline_finalization::resolve_definite_real_length(&cs.margin_right, cs);
                        let (Some(g5_ml), Some(g5_mr)) = (g5_ml, g5_mr) else {
                            continue;
                        };
                        let g5_is_empty = doc.first_child(nid).is_none();
                        // R6922G12KV3：真实文本判定（可折叠空白不算，nbsp 保留）。
                        let g5_has_text = crate::inline_content::has_any_text(doc, nid);
                        let g5_baseline_x = if g5_is_empty {
                            child.width / 2.0
                        } else if matches!(
                            own_writing_mode,
                            WritingModeValue::VerticalLr | WritingModeValue::VerticalRl
                        ) && !g5_has_text
                            && (!doc.get(nid).is_some_and(
                                |n| matches!(&n.kind, NodeKind::Element(ed) if ed.local_name() == "fieldset"),
                            ) || matches!(own_writing_mode, WritingModeValue::VerticalLr))
                        {
                            // R6922G12KV3 + G13：竖排容器无文本项（空 inline-block
                            // 行列 / 纯行内叶 / 嵌套容器）基线链合成——css-flexbox-1
                            // §8.5 容器基线 = 首/尾 flex item 基线链；链结果钳位
                            // [0, w−ml−mr]（csswg-drafts#7660 overflow 页 ±200
                            // margin 观测：合成基线不出 margin box）。vlr 语义 =
                            // 转置帧块轴 y 单轴直读（刀 k383㉜ R6933 dump 勘形
                            // 修正，gen12 x 读为巧合校准）；vrl 由 G13 镜像几何
                            // 入链（flex-002 8 方向 + overflow-002 6 变体
                            // 联立实证）。fieldset 排除（限 vrl）：G13 电池
                            // fieldset-002 key2 P2F 实证——legend 特形渲染与链参与
                            // 交互致渲染 offset 漂移（x=0 仍 got 15，探针 bisect：
                            // 去 plain 归零、去 legend 余 5），vrl fieldset 维持
                            // b27 taffy start 跳过；vlr fieldset 维持 gen12 链臂。
                            // 链断维持 taffy start 回退位。
                            let Some((g5_nested, g5_entered_block)) = Self::r6922_nested_baseline_x(
                                taffy,
                                taffy_to_dom,
                                doc,
                                styles,
                                children_taffy[idx],
                                g5_pref_last,
                                matches!(own_writing_mode, WritingModeValue::VerticalRl),
                            ) else {
                                continue;
                            };
                            // R6922G12KV3：合成链（链上出现过块级子）钳位
                            // [0, w−ml−mr]——csswg-drafts#7660 overflow 页 ±200
                            // margin 观测：合成基线不出 margin box（V5/V6 +200
                            // 联立实证上界 = 130−10−10 = 110；V3/V4 −200 下界 0）。
                            // 纯行内叶链（span 基线）不钳——chrome V4/V6 plain
                            // bx=30 > w=20 照用（行盒基线可出 border box）。
                            if g5_entered_block {
                                // 刀 k383㉛ R6931：上界块轴 extent 取 taffy 交换帧高
                                //（本分支仅竖排项进入，帧转置 frame h = 物理宽，css-
                                // writing-modes-3 §2）——仅限 clamp 容器：R6931 taffy
                                // 侧 park 收缩后 extent 层分叉（002 target7 实证 LB 宽
                                // 60＝帧 w 泄漏形、taffy 帧 h=140＝边框+cap 行物理宽，
                                // 合成链基线 110 被旧值 60 钳断 got 55 形）。非 clamp
                                // 项维持 child.width（overflow-002 校准上界
                                // 130−10−10=110 形 12/0 实证；帧 h 与 LB 宽 −20 分叉
                                // 不换源）。
                                let g5_bound_w = if taffy
                                    .style(children_taffy[idx])
                                    .map(|s| taffy::style::BlockContainerStyle::line_clamp_max_lines(s).is_some())
                                    .unwrap_or(false)
                                {
                                    taffy
                                        .layout(children_taffy[idx])
                                        .map(|l| l.size.height)
                                        .unwrap_or(child.width)
                                } else {
                                    child.width
                                };
                                g5_nested.clamp(0.0, (g5_bound_w - g5_ml - g5_mr).max(0.0))
                            } else {
                                g5_nested
                            }
                        } else {
                            // 行盒半高 = CSS used line-height/2（列宽 = 行高）：显式
                            // length/number 按 CSS 值解析，normal 回退字体自然行高
                            //（resolve_font_metrics——CSS 行高非 font metrics，
                            // flex-align-baseline-003 div2 lh30 探针 36 自然高实证）。
                            let g5_half = match &cs.line_height {
                                zero_style_system::property::types::LineHeightValue::Length(lv) => {
                                    crate::inline_finalization::resolve_definite_real_length(lv, cs).unwrap_or_else(
                                        || {
                                            let (_, nat) = crate::inline::resolve_font_metrics(Some(cs));
                                            nat
                                        },
                                    )
                                }
                                zero_style_system::property::types::LineHeightValue::Number(n) => {
                                    let fs = crate::inline::resolve_font_metrics(Some(cs)).0;
                                    (*n * fs as f64) as f32
                                }
                                zero_style_system::property::types::LineHeightValue::Normal => {
                                    crate::inline::resolve_font_metrics(Some(cs)).1
                                }
                            };
                            let g5_half = g5_half / 2.0;
                            let g5_px = |v: &zero_css_parser::values::LengthValue| {
                                crate::inline_finalization::resolve_definite_real_length(v, cs).unwrap_or(0.0)
                            };
                            let g5_pl = g5_px(&cs.padding_left);
                            let g5_pr = g5_px(&cs.padding_right);
                            let g5_bl = g5_px(&cs.border_left_width);
                            let g5_br = g5_px(&cs.border_right_width);
                            if matches!(cs.writing_mode, WritingModeValue::VerticalRl) {
                                if g5_pref_last {
                                    g5_bl + g5_pl + g5_half
                                } else {
                                    child.width - g5_br - g5_pr - g5_half
                                }
                            } else if g5_pref_last {
                                child.width - g5_br - g5_pr - g5_half
                            } else {
                                g5_bl + g5_pl + g5_half
                            }
                        };
                        // R6922G5G（css-flexbox-1 §8.3 冲齐侧，Chrome 实证校准）：组冲齐
                        // 侧按「基线面朝物理侧」划分——faces_right = (wm==rl) !=
                        // (pref==last)：vrl-first/vlr-last 右冲、vrl-last/vlr-first 左冲
                        //（flex-align-baseline-002/003 vlr-last 右冲组 want 105/126 全绿
                        // 实证）。gen8 曾改 lr-last 恒左冲（overflow-003 target4 意图），
                        // 但 G5 臂在 overflow 页零参与（空 span 无 inline content 探针
                        // 实证），该页由 block.rs R6922G9 clamp 基线承接——翻边只余
                        // 002/003 lr-last 右冲组被打回（div2/3 打回左冲位），R6922G9
                        // 回退本式。
                        // R6922G12KV3：本式仅约束**含真实文本成员**的组（文本基线面
                        // 朝物理侧，flex-002 联立实证）；含合成基线成员的组由下方
                        // KV3 臂统一翻左冲（gen12 曾对 vlr 容器全组恒左冲——flex-002
                        // 文本组被误翻 3 键 P2F，回退本式 + 合成组单独翻边）。
                        let g5_faces_right = matches!(cs.writing_mode, WritingModeValue::VerticalRl) != g5_pref_last;
                        g5_parts.push(G5BaselinePart {
                            idx,
                            faces_right: g5_faces_right,
                            baseline_x: g5_baseline_x,
                            ml: g5_ml,
                            mr: g5_mr,
                            width: child.width,
                            has_text: g5_has_text,
                        });
                    }
                    // R6922G12KV3 + G13（css-flexbox-1 §8.3：无必要轴基线 → border
                    // box 合成；组冲边 = cross-start）：竖排容器内含合成基线成员
                    // （空 inline-block 行列/纯行内叶/嵌套容器，无文本）的组恒贴
                    // cross-start（左缘）——chrome overflow-002/003 六变体 +
                    // line-clamp-003（vlr）+ flex-002/overflow-002（vrl，G13 内层
                    // 全合成、x_i 恒 0 锚）联立实证（合成组右冲模型全部算术否决；
                    // 含文本组不受此臂影响，仍走上方面朝式）。
                    if matches!(
                        own_writing_mode,
                        WritingModeValue::VerticalLr | WritingModeValue::VerticalRl
                    ) && g5_parts.iter().any(|p| !p.has_text)
                    {
                        for p in &mut g5_parts {
                            p.faces_right = false;
                        }
                    }
                    if g5_multi_line {
                        // R6922G15（css-flexbox-1 §8.3 行内基线共享组）：wrap 正向
                        // 多行——每行独立基线组。行划分 = 流序累计主轴外尺寸（gen14
                        // 判据同口径 +0.5 容差，主轴 margin 计入）；行 cross-start =
                        // 前行累计 cross 外幅（ml+w+mr 逐项 max，vlr/vrl 行沿物理 x
                        // 堆叠；align-content 非 start 的行框重排挂账）。组公式与单
                        // 行臂同款左冲式：B_row = max(ml+bx)、x = row_start +
                        // B_row − bx。chrome 拟合（multiline-align-self 33/35/41/43
                        // 期望 5/35：行 A start 0、行 B start 30，B=10 → a1=0+10−5、
                        // b1=30+10−5）。含文本右冲组维持 taffy 位挂账（多行右冲模
                        // 型无拟合数据）；wrap-reverse 不进本臂（上方门）。
                        let mut g15_rows: Vec<(f32, Vec<usize>)> = Vec::new();
                        let mut g15_row_start = 0.0f32;
                        let mut g15_row_main = 0.0f32;
                        let mut g15_row_cross = 0.0f32;
                        let mut g15_row: Vec<usize> = Vec::new();
                        // 行界按整流累计（非基线项同样占主轴幅）——只按基线参与项
                        // 划分会把跨行基线项误并进前行（V1 首跑实证：行 A 划成
                        // [a1,a2,b1]，b1 落 5 非 35）。
                        for (g15_ci, g15_c) in children_boxes.iter().enumerate() {
                            if g15_c.is_absolute || g15_c.is_fixed || !matches!(g15_c.float, FloatValue::None) {
                                continue;
                            }
                            let g15_cs = g15_c.node_id.and_then(|nid| styles.get(&nid));
                            let g15_margins = |top: bool| -> f32 {
                                g15_cs
                                    .map(|cs| {
                                        let (a, b) = if top {
                                            (&cs.margin_top, &cs.margin_bottom)
                                        } else {
                                            (&cs.margin_left, &cs.margin_right)
                                        };
                                        crate::inline_finalization::resolve_definite_real_length(a, cs).unwrap_or(0.0)
                                            + crate::inline_finalization::resolve_definite_real_length(b, cs)
                                                .unwrap_or(0.0)
                                    })
                                    .unwrap_or(0.0)
                            };
                            let g15_main = g15_c.height + g15_margins(true);
                            if g15_row_main > 0.0 && g15_row_main + g15_main > g5_content_main + 0.5 {
                                g15_rows.push((g15_row_start, std::mem::take(&mut g15_row)));
                                g15_row_start += g15_row_cross;
                                g15_row_main = 0.0;
                                g15_row_cross = 0.0;
                            }
                            g15_row_main += g15_main;
                            g15_row_cross = g15_row_cross.max(g15_c.width + g15_margins(false));
                            if let Some(g15_pi) = g5_parts.iter().position(|p| p.idx == g15_ci) {
                                g15_row.push(g15_pi);
                            }
                        }
                        if !g15_row.is_empty() {
                            g15_rows.push((g15_row_start, g15_row));
                        }
                        for (g15_row_start, g15_idxs) in &g15_rows {
                            let g15_left: Vec<&G5BaselinePart> = g15_idxs
                                .iter()
                                .map(|&pi| &g5_parts[pi])
                                .filter(|p| !p.faces_right)
                                .collect();
                            // 刀 k38455（css-writing-modes-3 §2）：v-rl 镜像帧不重写——
                            // 合成基线组位置已由 taffy 侧合成臂（COLUMN_HBASELINE_SYNTH
                            // vrl 分支）经树级 RL 行序镜像给出贴逻辑 cross-start 正确值
                            //（multiline-align-self 17 期望 45/15），本臂行堆叠按 vlr
                            // 左→右累计、左冲式与 v-rl 右锚语义两反（45/15 实测被打回
                            // 0/30）。v-lr 直帧维持本臂（33/35/41/43 期望 5/35 现绿）。
                            // FIXME(css-flexbox-1 §8.3)：v-rl 含文本/链基线组（taffy
                            // 合成臂不辖）多行右冲模型无拟合数据，维持 taffy 位挂账。
                            if matches!(own_writing_mode, WritingModeValue::VerticalRl) {
                                continue;
                            }
                            if g15_left.is_empty() {
                                continue;
                            }
                            let g15_b = g15_left.iter().map(|p| p.ml + p.baseline_x).fold(f32::MIN, f32::max);
                            for p in &g15_left {
                                children_boxes[p.idx].x = g15_row_start + g15_b - p.baseline_x;
                            }
                        }
                    } else {
                        for g5_faces_right in [false, true] {
                            let g5_group: Vec<_> =
                                g5_parts.iter().filter(|p| p.faces_right == g5_faces_right).collect();
                            if g5_group.is_empty() {
                                continue;
                            }
                            // ZW R6922G11（css-align-3 §9.5 基线共享组）：右冲单参与
                            // 者组无对齐约束——右冲 B = content_w − max(mr+w−bx) 会把
                            // 唯一参与者推到容器右缘（flex-align-baseline-overflow-003
                            // target4 A x=280 → offset 290/want 10 实证），跳过冲齐保
                            // 自然流位。左冲单例 B = max(ml+bx) = 自身距离，落位恒自
                            // 身 margin+基线 ≡ taffy 基线 offset 0 的 start 锚语义
                            //（css-flexbox-1 §8.5），保留（flex-align-baseline-overflow-
                            // 002 target6 A 恃此锚 290→10 翻绿实证）。
                            if g5_group.len() == 1 && g5_faces_right {
                                continue;
                            }
                            let g5_baseline = if g5_faces_right {
                                content_w
                                    - g5_group
                                        .iter()
                                        .map(|p| p.mr + p.width - p.baseline_x)
                                        .fold(f32::MIN, f32::max)
                            } else {
                                g5_group.iter().map(|p| p.ml + p.baseline_x).fold(f32::MIN, f32::max)
                            };
                            for p in &g5_group {
                                children_boxes[p.idx].x = g5_baseline - p.baseline_x;
                            }
                        }
                    }
                }
            }
        }

        // R4263/R4264（CSS Overflow 5 §scroll-buttons + §scroll-marker-group）：合成伪盒
        // **兄弟流位**父级 pass——spec §3.1.4 组盒为源元素「紧邻前置（before）/后置（after）
        // 兄弟」、§3.2 按钮为源元素兄弟盒（chromium reftest 实证为**后置**：reattachment-
        // position 的 fixed 源流位槽被按钮顶替、layout-parent 的负 margin 把源右缘流位拉回
        // 覆盖源）。组盒/按钮都是**父容器**流内盒（源内子位被 overflow 裁剪，该几何不可达）：
        // block-flow 父主轴 = 纵向（组盒 before 置于源上方并整体下移源及后续、after 置于源
        // 底缘之后）、flex row 父主轴 = 横向。后续同容器流内兄弟按插入盒主轴外延整体平移；
        // block-flow 父按 extent 扩高。fixed/absolute 源 OOF：按钮覆其盒原点（静态流位）、
        // 仍平移后续（顶替流位槽）。尺寸/边距须 Px（非 Px 跳过）。
        // R1502 同型守卫：合成盒坐标烘焙，shift_siblings_after_ifc_grow 对合成盒跳过
        //（postprocess 同步落点）。
        let self_display_flex = matches!(
            computed.map(|s| &s.display),
            Some(DisplayValue::Flex | DisplayValue::InlineFlex)
        );
        // R4264：文档无 scroll 伪样式时整体跳过（逐子 styles 查表是 wide-tree 布局
        // 的大头——bench-gate wide_tree_500_children 实证）；标志单调置真，正确性不受影响。
        if zero_style_system::SCROLL_PSEUDO_PRESENT.load(std::sync::atomic::Ordering::Relaxed)
            && (self_display_flex
                || matches!(
                    computed.map(|s| &s.display),
                    Some(DisplayValue::Block | DisplayValue::Flow | DisplayValue::FlowRoot | DisplayValue::ListItem)
                ))
        {
            let flex_row = self_display_flex
                && matches!(
                    computed.map(|s| &s.flex_direction),
                    Some(FlexDirectionValue::Row | FlexDirectionValue::RowReverse)
                );
            let px_len = |l: &LengthValue| match l {
                LengthValue::Px(n) if n.is_finite() => Some(*n as f32),
                _ => None,
            };
            let px_margin = |l: &LengthValue| match l {
                LengthValue::Px(n) if n.is_finite() => *n as f32,
                _ => 0.0,
            };
            // 边框有效宽（style none/hidden → 0，同 converter 口径；初始 medium 已解析为 Px(3)）。
            let border_w = |w: &LengthValue, s: &zero_style_system::property::types::BorderStyleValue| match s {
                zero_style_system::property::types::BorderStyleValue::None
                | zero_style_system::property::types::BorderStyleValue::Hidden => 0.0,
                _ => px_margin(w),
            };
            // 计划相位：逐子收集插入盒（坐标**相对源盒原点**，应用相位再按源盒现位平移——
            // 前序插入的主轴平移对本子锚点即时生效）。
            struct PlannedBox {
                before_child: bool,
                rel_x: f32,
                rel_y: f32,
                outer_main: f32, // 主轴外延（block: border-box 高；flex row: border-box 宽）
                box_: LayoutBox,
            }
            struct ChildSynth {
                child_idx: usize,
                boxes: Vec<PlannedBox>,
            }
            let mut collected: Vec<ChildSynth> = Vec::new();
            for (idx, child) in children_boxes.iter().enumerate() {
                if child.is_r109_split {
                    continue;
                }
                let child_style = child.node_id.and_then(|id| styles.get(&id));
                let mut planned: Vec<PlannedBox> = Vec::new();

                // ── ::scroll-marker-group 组盒（R4257 切片 1 + R4264 兄弟位迁移）──
                // gate = 属性非 none + 源为 scroll 容器（group-010 反例；auto 高度 gate 移除
                // ——spec 兄弟位模型下 definite 高度源的组盒自然外置，scroll-marker-001）
                // + 源非 multicol 容器（::column::scroll-marker per-column 伪盒无基建，部分
                // 组盒带比不带更偏离 ref——column-scroll-marker-001/002 实证，待 ::column
                // 切片）。
                if let Some(gp) = child_style.and_then(|s| s.scroll_marker_group.as_deref()).filter(|_| {
                    child_style.is_some_and(|s| {
                        (!matches!(s.overflow_x, OverflowValue::Visible)
                            || !matches!(s.overflow_y, OverflowValue::Visible))
                            && matches!(
                                s.column_count,
                                zero_style_system::property::types::ColumnCountComputedValue::Auto
                            )
                            && matches!(
                                s.column_width,
                                zero_style_system::property::types::ColumnWidthComputedValue::Auto
                            )
                    })
                }) {
                    let gs = &gp.style;
                    let bt = border_w(&gs.border_top_width, &gs.border_top_style);
                    let br_ = border_w(&gs.border_right_width, &gs.border_right_style);
                    let bb = border_w(&gs.border_bottom_width, &gs.border_bottom_style);
                    let bl = border_w(&gs.border_left_width, &gs.border_left_style);
                    let pt = px_margin(&gs.padding_top);
                    let pr = px_margin(&gs.padding_right);
                    let pb = px_margin(&gs.padding_bottom);
                    let pl = px_margin(&gs.padding_left);
                    // 组盒宽：Px 优先，回退父内容宽（块级组盒横贯父内容）。
                    let gw = px_len(&gs.width).unwrap_or(content_width);
                    // per-item ::scroll-marker 伪盒装箱（R4261）：float:left 逐行贪心，边距 Px。
                    let mut markers: Vec<LayoutBox> = Vec::new();
                    let (mut pack_x, mut pack_y, mut row_h) = (0.0f32, 0.0f32, 0.0f32);
                    for sub in &child.children {
                        let Some(mp) = sub
                            .node_id
                            .and_then(|id| styles.get(&id))
                            .and_then(|s| s.scroll_marker_pseudo.as_deref())
                        else {
                            continue;
                        };
                        let (Some(mw), Some(mh)) = (px_len(&mp.width), px_len(&mp.height)) else {
                            continue;
                        };
                        let (mml, mmr) = (px_margin(&mp.margin_left), px_margin(&mp.margin_right));
                        if pack_x > 0.0 && pack_x + mml + mw > gw {
                            pack_x = 0.0;
                            pack_y += row_h;
                            row_h = 0.0;
                        }
                        pack_x += mml;
                        markers.push(LayoutBox {
                            node_id: sub.node_id,
                            x: pack_x,
                            y: pack_y,
                            width: mw,
                            height: mh,
                            content_x: 0.0,
                            content_y: 0.0,
                            content_width: mw,
                            content_height: mh,
                            declared_width_px: Some(mw),
                            is_scroll_marker: true,
                            is_block_level: true,
                            ..Default::default()
                        });
                        pack_x += mw + mmr;
                        row_h = row_h.max(mh);
                    }
                    // 组盒高：Px 优先，回退装箱 extent（由 marker 生长）。
                    let gh = px_len(&gs.height).unwrap_or(pack_y + row_h);
                    let outer_w = gw + pl + pr + bl + br_;
                    let outer_h = gh + pt + pb + bt + bb;
                    let before = matches!(
                        gp.side,
                        zero_style_system::property::types::ScrollMarkerGroupComputedValue::Before
                    );
                    let group_outer_main = if flex_row { outer_w } else { outer_h };
                    let group_z_index = match gs.z_index {
                        zero_style_system::property::types::ZIndexValue::Integer(z) => z,
                        zero_style_system::property::types::ZIndexValue::Auto => 0,
                    };
                    let group_is_positioned = matches!(
                        gs.position,
                        PositionValue::Relative
                            | PositionValue::Absolute
                            | PositionValue::Fixed
                            | PositionValue::Sticky
                    );
                    let group_creates_sc =
                        Self::style_creates_stacking_context(group_is_positioned || self_display_flex, gs);
                    planned.push(PlannedBox {
                        before_child: before,
                        rel_x: 0.0,
                        rel_y: if before { 0.0 } else { child.height },
                        outer_main: group_outer_main,
                        box_: LayoutBox {
                            node_id: child.node_id,
                            x: 0.0,
                            y: 0.0,
                            width: outer_w,
                            height: outer_h,
                            content_x: 0.0,
                            content_y: 0.0,
                            content_width: gw,
                            content_height: gh,
                            border_top: bt,
                            border_right: br_,
                            border_bottom: bb,
                            border_left: bl,
                            padding_top: pt,
                            padding_right: pr,
                            padding_bottom: pb,
                            padding_left: pl,
                            declared_width_px: Some(outer_w),
                            declared_height_auto: false,
                            z_index: group_z_index,
                            creates_stacking_context: group_creates_sc,
                            children: markers,
                            is_scroll_marker_group: true,
                            is_block_level: true,
                            ..Default::default()
                        },
                    });
                }

                // ── ::scroll-button 按钮盒（R4263 后置兄弟流位）──
                if let Some(entry) = child_style.and_then(|s| s.scroll_buttons.as_deref()) {
                    let mut cursor = if flex_row { child.width } else { child.height };
                    for (slot, style) in &entry.buttons {
                        let (Some(w), Some(h)) = (px_len(&style.width), px_len(&style.height)) else {
                            continue;
                        };
                        let (ml, mr) = (px_margin(&style.margin_left), px_margin(&style.margin_right));
                        let (mt, mb) = (px_margin(&style.margin_top), px_margin(&style.margin_bottom));
                        let (rel_x, rel_y) = if child.is_absolute || child.is_fixed {
                            // OOF 源：按钮覆其静态流位（源盒原点 + 边距）。
                            (ml, mt)
                        } else if flex_row {
                            (cursor + ml, mt)
                        } else {
                            (ml, cursor + mt)
                        };
                        let outer = if flex_row { ml + w + mr } else { mt + h + mb };
                        cursor += outer;
                        let btn_z_index = match style.z_index {
                            zero_style_system::property::types::ZIndexValue::Integer(z) => z,
                            zero_style_system::property::types::ZIndexValue::Auto => 0,
                        };
                        let btn_is_positioned = matches!(
                            style.position,
                            PositionValue::Relative
                                | PositionValue::Absolute
                                | PositionValue::Fixed
                                | PositionValue::Sticky
                        );
                        let btn_creates_sc =
                            Self::style_creates_stacking_context(btn_is_positioned || self_display_flex, style);
                        planned.push(PlannedBox {
                            before_child: false,
                            rel_x,
                            rel_y,
                            outer_main: outer,
                            box_: LayoutBox {
                                node_id: child.node_id,
                                x: 0.0,
                                y: 0.0,
                                width: w,
                                height: h,
                                content_x: 0.0,
                                content_y: 0.0,
                                content_width: w,
                                content_height: h,
                                declared_width_px: Some(w),
                                declared_height_auto: false,
                                z_index: btn_z_index,
                                creates_stacking_context: btn_creates_sc,
                                // 作者 position 参与（reattachment-position：按钮 position:fixed
                                // 后与 fixed 源同层叠段绘序）。坐标已烘焙 = 静态流位（无 inset）。
                                is_absolute: matches!(style.position, PositionValue::Absolute),
                                is_fixed: matches!(style.position, PositionValue::Fixed),
                                scroll_button_dir: *slot,
                                is_block_level: true,
                                ..Default::default()
                            },
                        });
                    }
                }

                if !planned.is_empty() {
                    collected.push(ChildSynth {
                        child_idx: idx,
                        boxes: planned,
                    });
                }
            }
            // 应用相位：顺序插入 + 后续兄弟平移。同子多盒时插入位随计数推进（before 盒
            // 置于源当前位并把源推后；after 盒依序排在源/前盒之后），否则前盒被后盒的
            // 插入平移连环推移（buttons-001 双按钮同点实证）。
            let mut inserted = 0usize;
            let mut max_extra_bottom = 0.0f32;
            for synth in collected {
                let base = synth.child_idx + inserted;
                let mut child_at = base; // 源盒当前索引（before 插入使其后移）
                let mut after_count = 0usize; // 本子已插 after 盒数
                for pb in synth.boxes {
                    let at = if pb.before_child {
                        child_at
                    } else {
                        child_at + 1 + after_count
                    };
                    let (cx, cy) = {
                        let c = &children_boxes[child_at];
                        (c.x, c.y)
                    };
                    let mut b = pb.box_;
                    b.x += cx + pb.rel_x;
                    b.y += cy + pb.rel_y;
                    let bottom = b.y + b.height;
                    if bottom > max_extra_bottom {
                        max_extra_bottom = bottom;
                    }
                    children_boxes.insert(at, b);
                    inserted += 1;
                    if pb.before_child {
                        child_at += 1;
                    } else {
                        after_count += 1;
                    }
                    // 平移插入点之后的真实兄弟（不含刚插入的盒）。
                    for s in children_boxes[at + 1..].iter_mut() {
                        if s.is_absolute || s.is_fixed {
                            continue;
                        }
                        if flex_row {
                            s.x += pb.outer_main;
                        } else {
                            s.y += pb.outer_main;
                        }
                    }
                }
            }
            // block-flow 父扩高（flex 行高由 taffy item 驱动，不在此扩）。
            if !flex_row && max_extra_bottom > content_height {
                content_height = max_extra_bottom;
                let frame = border_top + border_bottom + padding_top + padding_bottom;
                if content_height + frame > height {
                    height = content_height + frame;
                }
            }
        }

        LayoutBox {
            inline_reported_rect: None,
            inline_overflow_extent: None,
            // R4945：taffy Position::Absolute + computed static 的组合 = R2156 skip
            // 提升原子（tree.rs 置 taffy 绝对定位持位，computed 无 inset 语义）。
            hoisted_atomic: taffy.style(taffy_id).map(|st| {
                st.position == taffy::style::Position::Absolute
                    && dom_id.and_then(|id| styles.get(&id)).is_some_and(|st2| {
                        !matches!(
                            st2.position,
                            zero_css_parser::values::PositionValue::Absolute
                                | zero_css_parser::values::PositionValue::Fixed
                        )
                    })
            }) == Ok(true),
            node_id: dom_id,
            x,
            y,
            width,
            height,
            content_x,
            content_y,
            content_width,
            content_height,
            border_top,
            border_right,
            border_bottom,
            border_left,
            padding_top,
            padding_right,
            padding_bottom,
            padding_left,
            margin_top,
            margin_right,
            margin_bottom,
            margin_left,
            declared_margin_top,
            declared_margin_bottom,
            declared_width_auto,
            declared_width_stretch,
            declared_width_px,
            declared_height_auto,
            calc_size_slot_height,
            has_size_containment,
            margin_left_auto,
            margin_right_auto,
            children: children_boxes,
            inline_block_baseline: None,
            is_absolute,
            is_scroll_marker_group,
            is_scroll_marker: false,
            scroll_button_dir: 255,
            is_replaced,
            is_fixed,
            fixed_x_insets_all_auto,
            fixed_y_insets_all_auto,
            is_sticky,
            is_flex_grid_item: parent_is_flex_grid,
            // R6922：物理帧域成员戳（根自身 is_r6922_flex_root 或父已在域内）——
            // 块流 restack/sizing 后处理域退出消费（vertical_block_child_indices_ex）。
            in_r6922_zone: parent_is_r6922_flex_root || is_r6922_flex_root,
            is_abspos_cb,
            float,
            clear,
            overflow_x,
            overflow_y,
            overflow_clip_margin_box: overflow_clip_margin.0,
            overflow_clip_margin_length: overflow_clip_margin.1,
            z_index,
            creates_stacking_context,
            scroll_x: 0.0,
            scroll_y: 0.0,
            is_flow_root,
            is_multicol,
            nested_row_limit: 0.0,
            is_table_caption,
            multicol_extent_hints: None,
            is_nested_spanner_wrapper: false,
            is_multicol_region_fragment: false,
            nested_spanner_col_bg: Vec::new(),
            nested_spanner_box_segs: Vec::new(),
            is_nested_spanner_deco_segmented: false,
            nested_spanner_child_frags: Vec::new(),
            is_layout_container,
            had_clearance: false,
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
            is_block_level,
            is_relative,
            collapsed_border_color_overrides: None,
            collapsed_border_style_overrides: [const { None }; 4],
            collapsed_border_outer_edge: [false; 4],
            collapsed_border_outer_half: None,
            writing_mode: own_writing_mode.clone(),
            writing_mode_sideways_lr: computed.is_some_and(|s| s.writing_mode_sideways_lr),
            is_anonymous_text_item,
            css_order: computed.as_ref().map(|s| s.order).unwrap_or(0),
            column_span_offsets: Vec::new(),
            oof_static_mapped: false,
            oof_static_line_bottom: None,
            clamp_kept_line_bottom: None,
            inline_layout: None,
            inline_layout_width: 0.0,
            line_clamp_clamped: false,
            line_clamp_strut_displaced: false,
            line_clamp_ellipsis_justify_flush: false,
            line_clamp_cap: None,
            line_clamp_hidden: false,
            line_clamp_clip: false,
            text_node_font_sizes: Default::default(),
            text_node_is_ahem: Default::default(),
            text_node_ws_overrides: Default::default(),
            text_node_glyph_verticals: Default::default(),
            text_node_letter_spacing: Default::default(),
            text_node_word_spacing: Default::default(),
            text_node_line_heights: Default::default(),
            text_node_ascent_ratios: Default::default(),
            text_node_text_transform: Default::default(),
            path_bidi_nodes: None,
            inline_vertical_nodes: Default::default(),
            inline_block_child_nodes: Default::default(),
            inline_flow_block_child_nodes: None,
            inline_color_divergent_nodes: Default::default(),
            inline_nested_atomic_nodes: Default::default(),
            virtual_wrapper_frag_bboxes: Default::default(),
            inline_relpos_shifts: Default::default(),
            text_node_bidi_overrides: Default::default(),
            text_node_font_families: Default::default(),
            text_node_font_size_adjust: Default::default(),
            inline_element_metrics: Default::default(),
            inline_element_margins: Default::default(),
            inline_element_paddings: Default::default(),
            taffy_baseline: None,
            fragment_node_ids,
            is_r109_split,
            is_r109_block_mixed,
            r109_first_fragment,
            r109_last_fragment,
            // R3991：并入本容器首行的 run-in 元素（后继块视角，build_subtree 注册）。
            run_in_prepended: dom_id.and_then(|id| r109.run_in_prepended.get(&id).copied()),
            // R4328：run-in 视角——本元素是某后继块的 run_in_prepended 源（已并入）。
            is_run_in_merged: dom_id.is_some_and(|id| r109.run_in_prepended.values().any(|&v| v == id)),
            // R4330：后继块视角——并入 run-in 的分裂边框载荷（供 paint 对前置内容
            // 首末片段绘边条）。边宽/样式/颜色取 run-in 元素 computed style。
            run_in_border: dom_id.and_then(|id| {
                let src = r109.run_in_prepended.get(&id).copied()?;
                let rs = styles.get(&src)?;
                let px = |lv: &zero_css_parser::values::LengthValue| match lv {
                    zero_css_parser::values::LengthValue::Px(v) => *v as f32,
                    _ => 0.0,
                };
                let solid = |st: &zero_style_system::property::types::BorderStyleValue| {
                    !matches!(
                        st,
                        zero_style_system::property::types::BorderStyleValue::None
                            | zero_style_system::property::types::BorderStyleValue::Hidden
                    )
                };
                let bl = px(&rs.border_left_width);
                let br = px(&rs.border_right_width);
                let bt = px(&rs.border_top_width);
                let bb = px(&rs.border_bottom_width);
                let any = (solid(&rs.border_left_style) && bl > 0.0)
                    || (solid(&rs.border_right_style) && br > 0.0)
                    || (solid(&rs.border_top_style) && bt > 0.0)
                    || (solid(&rs.border_bottom_style) && bb > 0.0);
                if !any {
                    return None;
                }
                let pack = |c: &zero_css_parser::values::ColorValue| match c {
                    zero_css_parser::values::ColorValue::Rgba(r, g, b, a) => {
                        (*r as u32) << 24 | (*g as u32) << 16 | (*b as u32) << 8 | *a as u32
                    }
                    _ => 0x000000ff,
                };
                let color = match &rs.border_left_color {
                    zero_css_parser::values::ColorValue::CurrentColor => pack(&rs.color),
                    other => pack(other),
                };
                Some(super::types::RunInBorder {
                    left: if solid(&rs.border_left_style) { bl } else { 0.0 },
                    right: if solid(&rs.border_right_style) { br } else { 0.0 },
                    top: if solid(&rs.border_top_style) { bt } else { 0.0 },
                    bottom: if solid(&rs.border_bottom_style) { bb } else { 0.0 },
                    color,
                })
            }),
            table_col_backgrounds: Vec::new(),
            bg_cell_segments: Vec::new(),
            valign_offset: 0.0,
            collapse_half_shift: (0.0, 0.0),
        }
    }
}

#[cfg(test)]
mod tests;
