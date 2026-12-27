//! CSS Table 布局算法。
//!
//! 由于 taffy 没有原生 table 支持，所有 table display types 在 taffy 中
//! 映射为 `Display::Block`。本模块作为后处理步骤，在 taffy 布局完成后
//! 对 `display: table` 容器内的子元素重新定位，实现 table grid 布局。
//!
//! ## 支持的功能
//!
//! - 基本 table grid 构建（row × column）
//! - Auto table layout（列宽自动分配）
//! - colspan 属性支持（通过 DOM 属性读取）
//! - border-spacing 支持
//! - table-row-group / table-header-group / table-footer-group 支持
//! - 匿名 table box 生成（简化版：直接子 table-cell 包装为匿名行）

// R342c：collapsed-border 解析抽出（2000 行规则），经具体 import 调用。
use crate::table_borders::resolve_collapsed_borders;
// R964：grid 构建（build_grid + 列计数/折叠 helper）抽出到 table_grid.rs（2000 行规则）。
use crate::table_grid::build_grid;

// R832：表数据类型 + 叶 helper 抽出到 table_types.rs（2000 行规则）。本模块的大布局
// 函数（build_grid/compute_column_widths/position_cells 等）调用这些叶 helper；
// `pub(crate) use` 既供本模块调用，又再导出为 `crate::table::*` 供外部模块
//（table_borders/engine 等）访问，保持原 API 路径不变（纯移动，零行为变化）。
pub(crate) use crate::table_types::*;

use std::collections::HashMap;

use zero_css_parser::values::{DisplayValue, FlexDirectionValue, FloatValue};

use zero_dom::NodeId;

use zero_style_system::{ComputedStyle, WritingModeValue};

use crate::types::LayoutBox;
use crate::types::TableColBgEntry;

use crate::types::OverflowClip;

// R1696：vertical writing-mode 表格 cell 定位（vertical-rl/lr 转置路径）抽到子模块
//（table.rs 减负，2086→1718，CLAUDE.md §5）。纯重定位，函数体字节一致。
mod table_vertical;

use table_vertical::position_cells_vertical;

/// rtl 表列序镜像开关（default-on；`ZW_TABLE_RTL_COL_ORDER=0` 回退 ltr 列序）。
/// LazyLock 构造期单读（R3858 教训：进程级快照，进程内 set_var 不可靠，kill-switch
/// 判别经外部 env corpus OFF 轮验证）。
static TABLE_RTL_COL_ORDER_ON: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_RTL_COL_ORDER").as_deref() != Ok("0"));

fn table_rtl_col_order_enabled() -> bool {
    *TABLE_RTL_COL_ORDER_ON
}

/// R5374：abspos 表 available-size 钳 CB 开关（default-on；`ZW_ABSPOS_TABLE_AVAIL_CLAMP=0`
/// 回退 taffy 口径）。LazyLock 单读同 [`TABLE_RTL_COL_ORDER_ON`]。
static ABSPOS_TABLE_AVAIL_CLAMP_ON: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_ABSPOS_TABLE_AVAIL_CLAMP").as_deref() != Ok("0"));

/// 刀 k215（css-sizing-4 §stretch-fit-sizing + CSS2 §17.5.3 跨行 cell）：
/// ① table `height:stretch` 按 CB content 高解析（resolve_table_used_length 旧把
/// Stretch 落非定长回退臂＝0 化，行分配 target 塌 0 不展开）；② 跨行 cell used 高
/// = Σ 跨越行终高 + 行间 spacing（旧滞留 taffy 内容高，rowspan=2 cell 应 20 got 10）。
/// kill-switch `ZW_TABLE_K215=0` 整刀回退（电池 A/B 归因）。
static TABLE_K215_ON: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_K215").as_deref() != Ok("0"));

fn table_k215_enabled() -> bool {
    *TABLE_K215_ON
}

/// 刀⑪d（CSS2 §17.5.3）：表 percentage height 对 definite CB content 高解析——
/// 「表高大于 Σ 行高时余量分配到行」（§17.5.3：percentage 表高基于 CB 高解出
/// used 高，R585 行分配 target 的 % 臂）。依赖 k215 的 CB content 高切片
///（cb_content_h）+ 刀⑪d %/calc definiteness 门；kill-switch `ZW_TABLE_PCT_HEIGHT=0`
/// 整刀回退（电池 A/B 归因）。
static TABLE_PCT_HEIGHT_ON: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_PCT_HEIGHT").as_deref() != Ok("0"));

fn table_pct_height_enabled() -> bool {
    *TABLE_PCT_HEIGHT_ON
}

/// CSS Tables §4.1：塌缩行视同不存在——行段内 border-spacing 只计入相邻两非
/// 塌缩行之间，gap 数 = 段内非塌缩行数 − 1（下限 0）。[可见,塌缩] 跨行段 0 gap
///（visibility-collapse-border-spacing-002：spanning cell 不虚增 spacing 高）；
/// [可见,塌缩,可见] 仍 1 gap（塌缩行移除后两端可见行相邻），全可见 n 行 n−1 gap
/// 与旧逐行累加恒等。
fn visible_gaps_in_span(grid: &TableGrid, start: usize, end: usize) -> f32 {
    let visible = (start..end)
        .filter(|&i| !grid.collapsed_rows.get(i).copied().unwrap_or(false))
        .count();
    visible.saturating_sub(1) as f32
}

/// R5241（CSS2 §17.5.2.1/§17.6.2.1 边框中心间距模型补全）：collapse 模式行高贡献
/// = cell border-box − ½(bt+bb)（与列宽 R4027/R4028 半 border 分摊同构；外缘 cell
/// 边框胜出时表 border-box 加 ½ 外缘 border）。border-conflict-element-001a 族：
/// 20px 全边框空 cell 行高 40→20、表 80×160→100×100（chromium 一致）。
/// default-on；`ZW_TABLE_COLLAPSE_HALF_EXTENT=0` 回退整 border 行高 + 无外缘尺寸。
static TABLE_COLLAPSE_HALF_EXTENT_ON: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_COLLAPSE_HALF_EXTENT").as_deref() != Ok("0"));

fn collapse_half_extent_enabled() -> bool {
    *TABLE_COLLAPSE_HALF_EXTENT_ON
}

/// R5282（CSS2 §17.6.2 折叠边框 winner-center 尺寸模型）：collapse 列槽/行槽 =
/// content+padding 基 + 相邻格线「胜出边框宽」各半（dbaron/chromium 模型）；
/// 表 border-box = extent + 周界胜者外半。probe 像素取证（chromium headless）：
/// td bt2/bb4 表 bt4 → 行距 19 = 21 − 4/2（胜者半宽，非自身半带和 R5241 口径）、
/// 内容顶 = 格线 + 胜者/2 + padding；bc-rowgroup-001 五列 57 槽 + extra 1+1 =
/// extent 287、box 291×103 与 ref 注释算术吻合。旧 border-center（自身半带和）在
/// 非对称/异质边框下与 chromium 分叉（bc-* 五案 2.60~8.02%）。
/// R5282 现状：模型/单测/paint 居中带已落地，但自源 ref 对（ref 页同含 collapse
/// 表：border-conflict-element-001d/001e、vlr-005、vrl-004、multicol-basic-001..004、
/// border-collapse-006）在 winner-center 下出现 ±3px 级内容位移致精确匹配破裂，
/// bc-table-001 +5.08 恶化——默认回退 border-center（15719 保持），挂账修复后翻正：
/// `ZW_TABLE_COLLAPSE_WINNER_CENTER=1` 启用（进程级快照，R3858 教训）。
/// R5285 翻正默认 ON：自源位移根因①③已修（R5283 LoadComplete 调度 + fixed 快照）+
/// 列槽行局部格线胜者（bc-row-001 ✓0.00，chromium 探针双形态定谳）——corpus
/// 15720P/870F，与 border-center 唯一状态翻转 = bc-row-001 ✗→✓。
/// 回退 kill-switch：`ZW_TABLE_COLLAPSE_WINNER_CENTER=0`（显式 0 才回 border-center）。
static TABLE_COLLAPSE_WINNER_CENTER_ON: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_COLLAPSE_WINNER_CENTER").as_deref() != Ok("0"));

/// R5282 测试缝：默认回退后锚点单测经此启用 winner-center 几何（doc(hidden)，
/// 非公开 API 承诺；单测套件已验证两态均绿，跨测并发无回退面）。
static WINNER_CENTER_TEST_OVERRIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[doc(hidden)]
pub fn set_winner_center_test(on: bool) {
    WINNER_CENTER_TEST_OVERRIDE.store(on, std::sync::atomic::Ordering::SeqCst);
}

pub(crate) fn collapse_winner_center_enabled() -> bool {
    if !collapse_half_extent_enabled() {
        return false;
    }
    if WINNER_CENTER_TEST_OVERRIDE.load(std::sync::atomic::Ordering::SeqCst) {
        return true;
    }
    *TABLE_COLLAPSE_WINNER_CENTER_ON
}

/// R5288（CSS2 §17.6.2 × 行间空行）：无 cell 的空 table-row 不入 grid（build_grid
/// 跳过），其指定高度并入相邻格线的折叠胜者带——带跨 = 上 cell 内容底到下 cell
/// 内容顶（胜者 + 空行高），空行槽不占位也不外溢格线（mozilla bug 1819266
/// border-collapse-empty-row：ref 以 border-bottom 10+空行高 补偿，逐线几何吻合
/// ——2px 空行表总高 130 = ref 21+4×22+21）。消费端两处同门：
/// `collapse_boundary_winners` 的 wh（行槽/表周界几何）与 `resolve_collapsed_borders`
/// 内边胜者宽（paint 带宽）。首/末周界线不并入（表前/后空行占位 FIXME）。
/// default-on；`ZW_TABLE_EMPTY_ROW_MERGE=0` 回退跳过空行原行为（R3858 教训：
/// LazyLock 进程级快照，进程内并行测试不可 set_var 翻转）。
static TABLE_EMPTY_ROW_MERGE_ON: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_EMPTY_ROW_MERGE").as_deref() != Ok("0"));

pub(crate) fn empty_row_merge_enabled() -> bool {
    *TABLE_EMPTY_ROW_MERGE_ON
}

/// winner-center 尺寸模型的表级门：只迁移了 horizontal 真表容器——vertical 表
///（writing-mode vertical-lr/rl，含经继承进入竖排排布的表）格线模型未接
///（R5282 挂账⑤），部分臂生效会成混合态（vlr-005/vrl-004 ✗2.17/3.02→5.29/5.62
/// 回归实证）。竖排表整体回退 border-center 旧路径，竖排迁移落地时统一放开。
/// paint 端 border.rs 以 cell 盒 writing_mode（继承自表）镜像同门。
pub(crate) fn collapse_winner_center_table(box_node: &LayoutBox) -> bool {
    collapse_winner_center_enabled()
        && !matches!(
            box_node.writing_mode,
            WritingModeValue::VerticalRl | WritingModeValue::VerticalLr
        )
}

/// 对 LayoutBox 树执行 table 布局后处理。
///
/// 遍历所有 `display: table` 或 `display: inline-table` 的容器，
/// 将其子元素按 table grid 规则重新定位。
///
/// 同时处理孤立的 table 内部元素（如 `display: table-row-group`、
/// `display: table-row`、`display: table-cell`），这些元素缺少
/// 父级 table 容器，CSS 匿名盒修复会为它们生成匿名 table 包装。
pub fn adjust_table_layout(root: &mut LayoutBox, doc: &zero_dom::Document, styles: &HashMap<NodeId, ComputedStyle>) {
    adjust_table_layout_with_fonts(root, doc, styles, Default::default(), None, None);
}

pub(crate) fn adjust_table_layout_with_fonts(
    root: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    // 刀⑪d（CSS2 §10.1）：root（页根）自身 CB = ICB 的 content 高（视口高，恒
    // definite）——%/calc 根链（html height:100% → body calc(100%−16px)）的
    // definiteness 门种子（k215 门见 adjust_table_layout_inner）。None = 非页根
    // 语境（float 表预布局等），保守维持旧行为（链不定）。
    root_cb_content_h: Option<f32>,
    // 刀⑬（CSS2 §10.1）：ICB content 宽同种子——表自身 stretch() width 槽 % 内参
    // 的 definiteness 门（engine/stretch_func.rs 同语义链）。
    root_cb_content_w: Option<f32>,
) {
    // R5168（CSS2 §17.2.1）：行内连续 inline 子合并包裹为匿名 cell——须先于一切
    // layout_table/build_grid（build_row 无 display 过滤，未包裹的 inline 子会被
    // 误当独立 cell 各占一列，088/091/092）。见 table_anon_cell 模块文档。
    if crate::table_anon_cell::anon_cell_wrap_enabled() {
        crate::table_anon_cell::synthesize_anon_table_cells(
            root,
            doc,
            styles,
            inline_fonts.metric_provider,
            inline_fonts.resolver,
        );
    }
    adjust_table_layout_inner(
        root,
        doc,
        styles,
        false,
        inline_fonts,
        root_cb_content_h,
        root_cb_content_w,
    );
}

fn adjust_table_layout_inner(
    root: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inside_table: bool,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    // 刀 k215：root 盒自身 CB 的 content 高（父帧递归时传入）——供 table
    // `height:stretch` 解析（css-sizing-4 §stretch-fit-sizing）。None = 顶层/匿名
    // 包装等无定 CB 语境（stretch 保持不解析）。
    cb_content_h: Option<f32>,
    // 刀⑬：root 盒自身 CB 的 content 宽——表自身 stretch() width 槽 % 内参解析
    // 门（css-sizing-4 §funcdef-width-stretch；值侧由刀⑫ pass 写 taffy 承载，
    // 本链只供 definiteness 判定）。
    cb_content_w: Option<f32>,
) {
    // 子盒的 CB content 高 = root 自身 content 高（root 已完成布局，height 为
    // 终值；垂直 frame 从 border-box 中扣除）。R5374 宽向 CB 标量同法先读。
    // k215 definiteness 门：仅 root 自身 height 为定长（Px）才作 definite CB
    //（css-sizing-4：stretch 只对 definite CB 尺寸解析，auto CB 回落 content
    // 尺寸——stretch-table-001 case1：body auto 高下 stretch 表应保持内容高 10，
    // 若把 body 后验内容高当 CB 会污染为 margin 残留等伪定值）。
    let child_cb_content_h = table_k215_enabled()
        .then(|| {
            // 刀⑪d（CSS2 §10.5 + css-values-4 §calc）：Px 之外，%/calc 高在父 CB
            // 明确（cb_content_h.is_some()）时同样 definite——ref 页链形 html
            // height:100%（ICB 恒 definite）→ body calc(100%−16px) → 表 height:25%
            //（ortho-htb-alongside-vrl-floats-006-ref 146px 带）。auto 仍不定
            //（后验内容高不得当 CB，k215 原门语义不变）。
            let definite = root
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| match s.height {
                    zero_css_parser::values::LengthValue::Px(_) => true,
                    zero_css_parser::values::LengthValue::Percentage(_)
                    | zero_css_parser::values::LengthValue::Calc(_) => cb_content_h.is_some(),
                    _ => false,
                });
            definite.then(|| {
                (root.height - root.padding_top - root.padding_bottom - root.border_top - root.border_bottom).max(0.0)
            })
        })
        .flatten()
        .filter(|h| h.is_finite() && *h > 0.0);
    // 刀⑬：子盒的 CB content 宽（宽轴 auto 规则与高轴不同——CSS2 §10.5 block
    // auto 宽 fill 承父定值；float/inline 级 shrink-to-fit 不定。与
    // engine/stretch_func.rs pass 的 CB 链同规则）。
    let child_cb_content_w = crate::engine::stretch_func::stretch_func_enabled().then(|| {
        let definite = root
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| match s.width {
                zero_css_parser::values::LengthValue::Px(_) => true,
                zero_css_parser::values::LengthValue::Percentage(_)
                | zero_css_parser::values::LengthValue::Stretch
                | zero_css_parser::values::LengthValue::Calc(_) => cb_content_w.is_some(),
                _ => {
                    let shrink = !matches!(s.float, FloatValue::None)
                        || matches!(s.display, DisplayValue::Inline | DisplayValue::InlineBlock);
                    if shrink { false } else { cb_content_w.is_some() }
                }
            });
        definite.then(|| {
            (root.width - root.padding_left - root.padding_right - root.border_left - root.border_right).max(0.0)
        })
    });
    let child_cb_content_w = child_cb_content_w.flatten().filter(|w| w.is_finite() && *w > 0.0);
    let display = get_display(root, styles);

    if display == Some(DisplayValue::Table) || display == Some(DisplayValue::InlineTable) {
        layout_table(root, doc, styles, inline_fonts, cb_content_h, cb_content_w);
        // 递归处理子节点（标记为在 table 内部）
        for child in &mut root.children {
            adjust_table_layout_inner(
                child,
                doc,
                styles,
                true,
                inline_fonts,
                child_cb_content_h,
                child_cb_content_w,
            );
        }
    } else if !inside_table && display.as_ref().is_some_and(is_table_internal) {
        // 孤立的 table 内部元素（无父级 table）：
        // CSS 匿名盒修复应生成匿名 table 包装，这里直接对其执行 table 布局。
        layout_table(root, doc, styles, inline_fonts, cb_content_h, cb_content_w);
        for child in &mut root.children {
            adjust_table_layout_inner(
                child,
                doc,
                styles,
                true,
                inline_fonts,
                child_cb_content_h,
                child_cb_content_w,
            );
        }
    } else {
        // R1382：子元素是否「在 table 结构内」取决于父元素（root）本身是否构成
        // table 结构——root 为 Table/InlineTable/table-internal 时维持，否则（如块化的
        // Block、普通 block）打断。修正 float-applies-to-001~004：#test 由 table-row-group
        // 经 §9.7 块化为 Block+float，其 .row 子若沿用从 #table 继承的 inside_table=true，
        // 会被误判「在表内」而不触发 §17.2.1.1 匿名 table 包装，致 cell 垂直堆叠、表宽塌缩。
        let root_is_table_structure = matches!(display, Some(DisplayValue::Table | DisplayValue::InlineTable))
            || display.as_ref().is_some_and(is_table_internal);
        let child_in_table = inside_table && root_is_table_structure;

        let mut idx = 0usize;
        while idx < root.children.len() {
            let child_display = get_display(&root.children[idx], styles);
            let child_is_orphan_internal = !child_in_table && child_display.as_ref().is_some_and(is_table_internal);
            let child_is_real_table =
                child_display == Some(DisplayValue::Table) || child_display == Some(DisplayValue::InlineTable);

            if child_is_orphan_internal {
                // CSS2 §17.2.1.1：连续孤立 table-internal 兄弟应合并到一个匿名 table
                // 包装盒，而非各自独立成表（否则会重叠/不堆叠）。先测 run 长度。
                let run_start = idx;
                while idx < root.children.len() {
                    let d = get_display(&root.children[idx], styles);
                    if !child_in_table && d.as_ref().is_some_and(is_table_internal) {
                        idx += 1;
                    } else {
                        break;
                    }
                }
                let run_len = idx - run_start;
                // R4432：单孤儿 **table-cell** 亦走匿名 table 包装——build_grid 对
                // cell-as-table 的 retrofit 路径 rows=0（cell 直接子是文本，orphan
                // 收集无 Element 子可收）→ shrink_table_to_block_content 早退，cell
                // 塌边框壳（line-box-direction-vrl-015：40×40/ch=0 实证）。包装后
                // anon root 进入 build_grid 的 **direct_cells 累加器**（真表容器
                // 语境，R3817 gate 放行）→ 1×1 grid → 列宽经 cell_used_width →
                // compute_cell_intrinsic_width viv 臂接通。row/row-group 单孤儿
                // retrofit 路径正常，维持旧分支（A/B 隔离回归面）。
                // R4432 收窄：仅 **vertical** 单孤儿 cell 包装（writing-modes 域）——
                // horizontal 单 cell 的 legacy block-shrink 路径承载着 corpus 现状
                // （首版全放开 A/B 净 −8：clear/dynamic-cell/percent-cell/ui-outline
                // 等 11 案翻红），隔离回归面。
                let single_is_cell = run_len == 1
                    && get_display(&root.children[run_start], styles)
                        .as_ref()
                        .is_some_and(is_table_cell)
                    && root.children[run_start].writing_mode.is_vertical_block_flow();
                if run_len >= 2 || single_is_cell {
                    let merged_idx = merge_orphan_table_run(root, run_start, run_len, doc, styles, inline_fonts);
                    for child in &mut root.children[merged_idx].children {
                        // 匿名包装盒布局前几何未定——不提供 CB（stretch 不解析）。
                        adjust_table_layout_inner(child, doc, styles, true, inline_fonts, None, None);
                    }
                } else {
                    let old_height = root.children[run_start].height;
                    layout_table(
                        &mut root.children[run_start],
                        doc,
                        styles,
                        inline_fonts,
                        child_cb_content_h,
                        child_cb_content_w,
                    );
                    let parent_height_definite = root
                        .node_id
                        .and_then(|id| styles.get(&id))
                        .is_some_and(|s| matches!(s.height, zero_css_parser::values::LengthValue::Px(_)));
                    reflow_siblings_after_table_height_change(
                        root,
                        run_start,
                        old_height,
                        !parent_height_definite,
                        styles,
                    );
                    for child in &mut root.children[run_start].children {
                        adjust_table_layout_inner(
                            child,
                            doc,
                            styles,
                            true,
                            inline_fonts,
                            child_cb_content_h,
                            child_cb_content_w,
                        );
                    }
                }
            } else if child_is_real_table {
                let old_height = root.children[idx].height;
                layout_table(
                    &mut root.children[idx],
                    doc,
                    styles,
                    inline_fonts,
                    child_cb_content_h,
                    child_cb_content_w,
                );
                // R5374：abspos 表 available-size 钳 CB（css-tables-3 §abspos）。须在
                // recenter 之前——钳宽可能连带表高变化，recenter 以最新高度对 taffy
                // stretch 高求 leftover。CB 标量先读后借（&mut + & 同根借用冲突）。
                let cb_pb_width = root.content_width + root.padding_left + root.padding_right;
                let cb_pb_right_in_content = root.content_width + root.padding_right;
                clamp_abspos_table_available_width(
                    &mut root.children[idx],
                    root.is_abspos_cb,
                    cb_pb_width,
                    cb_pb_right_in_content,
                    doc,
                    styles,
                    inline_fonts,
                );
                // R5208：父高 definite Px（如固定高滚动容器内的直接 <table>）不得被内表收缩
                // delta 击穿为负高/零高（与下方递归臂同口径）。
                let parent_height_definite = root
                    .node_id
                    .and_then(|id| styles.get(&id))
                    .is_some_and(|s| matches!(s.height, zero_css_parser::values::LengthValue::Px(_)));
                reflow_siblings_after_table_height_change(root, idx, old_height, !parent_height_definite, styles);
                // R2061：abspos table 内容高确定后按 §10.3.7 重算垂直 auto-margin 居中
                //（old_height = taffy stretch 高 = CB 可用）。在调用方调用覆盖 build_grid
                // 空表早返路径与正常路径；非 abspos table 经 recenter 内部 gate no-op。
                recenter_abspos_table_vertically(&mut root.children[idx], old_height, styles);
                for child in &mut root.children[idx].children {
                    adjust_table_layout_inner(
                        child,
                        doc,
                        styles,
                        true,
                        inline_fonts,
                        child_cb_content_h,
                        child_cb_content_w,
                    );
                }
                idx += 1;
            } else {
                // R5208（CSS2 §17.2.1.1）：普通块子的递归可能在其内部完成匿名 table
                // 包装（block 分隔符裹住连续 cell run），taffy 按「内部盒各自成块竖排」
                // 给出的虚高塌缩为真实表高——后续兄弟仍停在按**旧**虚高排出的位置，
                // 须按收缩差重排（083：block 分隔符 h 54→18，后继孤立 row 停在 72 应
                // 36，再叠加 position_cells 的 y 覆写即与前表重叠）。
                // 门控（A/B 实证）：只传播**收缩**——增长侧（blocks-017 的
                // `div>*{display:block}` 表内 tbody 单孤儿 reflow 回填 parent.height
                // 等）是 ZW 盒模型归一的既有中间态，corpus 依赖其不外溢；父高 definite
                // Px（line-clamp-021 的 scroll height:3lh / blocks-017 的 div
                // height:180px）不回填，防固定高容器被内表变化击穿。
                let old_height = root.children[idx].height;
                adjust_table_layout_inner(
                    &mut root.children[idx],
                    doc,
                    styles,
                    child_in_table,
                    inline_fonts,
                    child_cb_content_h,
                    child_cb_content_w,
                );
                let shrank = root.children[idx].height < old_height - 0.01;
                if shrank {
                    // R5208：父高 definite Px（line-clamp-021 的 scroll height:3lh）不回填，
                    // 防固定高容器被内表虚高塌缩击穿；仅位移兄弟。
                    let parent_height_definite = root
                        .node_id
                        .and_then(|id| styles.get(&id))
                        .is_some_and(|s| matches!(s.height, zero_css_parser::values::LengthValue::Px(_)));
                    reflow_siblings_after_table_height_change(root, idx, old_height, !parent_height_definite, styles);
                }
                idx += 1;
            }
        }
    }
}

/// CSS2 §17.2.1.1：把连续孤立 table-internal 兄弟合并到一个匿名 table 包装盒。
///
/// `root.children[run_start..run_start+run_len]` 是连续的孤立 table-internal 兄弟
/// （如两个 `display:table-row-group`）。本函数把它们 drain 到一个新的匿名 table
/// `LayoutBox`（无 node_id，`is_anon_table_root=true`），插入到 `run_start` 处，
/// 对其执行 `layout_table`（build_grid 正常路径收集多个 row-group → 多行堆叠），
/// 并按 run 原始垂直 footprint 调整后续兄弟位置 + 父高度。
///
/// 返回插入的包装盒在 `root.children` 中的索引。
fn merge_orphan_table_run(
    root: &mut LayoutBox,
    run_start: usize,
    run_len: usize,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) -> usize {
    let run_end = run_start + run_len;
    // 1. run 原始垂直 footprint（max bottom − min top，正确反映重叠/堆叠）。
    let (min_top, max_bottom) = root.children[run_start..run_end]
        .iter()
        .fold((f32::MAX, f32::MIN), |(mn, mx), c| {
            (mn.min(c.y), mx.max(c.y + c.height))
        });
    let old_footprint = (max_bottom - min_top).max(0.0);
    // 2. 继承首位 child 的位置/宽 + 父 writing_mode。
    let (x, y, width) = {
        let first = &root.children[run_start];
        (first.x, first.y, first.width)
    };
    let wm = root.writing_mode.clone();
    // 3. drain run → 匿名 table 包装盒。
    let run_children: Vec<LayoutBox> = root.children.drain(run_start..run_end).collect();
    let mut wrapper = LayoutBox::default();
    wrapper.is_anon_table_root = true;
    wrapper.is_block_level = true;
    wrapper.writing_mode = wm;
    wrapper.x = x;
    wrapper.y = y;
    wrapper.width = width;
    // R4141（CSS2 §17.2.1.1）：匿名 table 包装盒的 content_width 须反映 run 子的
    // footprint——此前仅设 width，content_width 留默认 0，position_cells 的
    // table_content_width = min(content_width, col_sum) = 0 → 行盒宽全为 0（行组内行
    // 不可见/裁剪）。取 run 子 x..x+width 的覆盖区间宽（包装盒无 padding/border）。
    let min_x = run_children.iter().map(|c| c.x).fold(f32::MAX, f32::min);
    let max_right = run_children.iter().map(|c| c.x + c.width).fold(f32::MIN, f32::max);
    if max_right > min_x {
        wrapper.content_width = max_right - min_x;
    }
    wrapper.children = run_children;
    root.children.insert(run_start, wrapper);
    // 4. layout_table 包装盒（build_grid 正常路径：多 row-group → 多行堆叠）。
    let widx = run_start;
    // 刀 k215：包装盒自身 CB = root content 高（root 已布局；R5374 宽向标量同法）。
    let wrapper_cb_content_h = table_k215_enabled()
        .then(|| {
            Some((root.height - root.padding_top - root.padding_bottom - root.border_top - root.border_bottom).max(0.0))
        })
        .flatten()
        .filter(|h| h.is_finite());
    // 刀⑬：CB 宽同法（stretch() width 槽 % 门；definiteness 由 root 自身宽样式
    // 决定，包装盒语境维持 root 的定值直读）。
    let wrapper_cb_content_w = crate::engine::stretch_func::stretch_func_enabled().then(|| {
        Some((root.width - root.padding_left - root.padding_right - root.border_left - root.border_right).max(0.0))
    });
    let wrapper_cb_content_w = wrapper_cb_content_w.flatten().filter(|w| w.is_finite() && *w > 0.0);
    layout_table(
        &mut root.children[widx],
        doc,
        styles,
        inline_fonts,
        wrapper_cb_content_h,
        wrapper_cb_content_w,
    );
    // 5. 按 footprint 差异调整后续兄弟 + 父高度。
    let new_height = root.children[widx].height;
    let delta = new_height - old_footprint;
    if delta.abs() > 0.01 {
        for sibling in root.children.iter_mut().skip(widx + 1) {
            if sibling.is_absolute || sibling.is_fixed || !matches!(sibling.float, FloatValue::None) {
                continue;
            }
            sibling.y += delta;
        }
        root.height += delta;
        let pb = root.padding_top + root.padding_bottom + root.border_top + root.border_bottom;
        root.content_height = (root.height - pb).max(0.0);
    }
    // 6. R1382：浮动父块（如 §9.7 块化后的 table-row-group+float #test）的
    //    shrink-to-fit 宽/高须反映匿名 table 真实尺寸。adjust_table_layout 在
    //    adjust_float_positions 之后运行，浮动定位用的是 taffy 对堆叠 cell 的偏窄
    //    测量，此处把匿名 table 尺寸回填父块并重定位（右浮动保持右缘，左浮动保持
    //    左缘）。仅 horizontal-tb；vertical 模式轴交换另议。注意：adjust_float_positions
    //    会把布局容器直接子的 box.float 清零，故 float 取自样式（权威源）。
    let root_style_float = root
        .node_id
        .and_then(|id| styles.get(&id))
        .map(|s| s.float.clone())
        .unwrap_or(FloatValue::None);
    if matches!(root.writing_mode, WritingModeValue::HorizontalTb) && !matches!(root_style_float, FloatValue::None) {
        let anon_cw = root.children[widx].content_width;
        let anon_h = root.children[widx].height;
        let pb_w = root.padding_left + root.padding_right + root.border_left + root.border_right;
        let pb_h = root.padding_top + root.padding_bottom + root.border_top + root.border_bottom;
        let new_content_w = root.content_width.max(anon_cw);
        let new_content_h = root.content_height.max(anon_h);
        if new_content_w > root.content_width + 0.01 {
            if matches!(root_style_float, FloatValue::Right) {
                // 右浮动保持右缘不变。
                let right_edge = root.x + root.width;
                root.width = new_content_w + pb_w;
                root.x = right_edge - root.width;
            } else {
                root.width = new_content_w + pb_w;
            }
            root.content_width = new_content_w;
        }
        if new_content_h > root.content_height + 0.01 {
            root.height = new_content_h + pb_h;
            root.content_height = new_content_h;
        }
    }
    widx
}

/// taffy 将 table 映射为 block，高度常大于 table 后处理算出的真实高度。
/// 收缩 table 后需把后续普通流兄弟上移（与 inline_finalization 的 shrink 重排同谱系）。
///
/// `update_parent_height`：父容器高度是否随 delta 回填——definite Px 高的容器
///（fixed/外定高）不回填（R5208：内表高度变化不得击穿外定高，scroll 容器
/// height:3lh 实证），仅位移兄弟。
fn reflow_siblings_after_table_height_change(
    parent: &mut LayoutBox,
    table_idx: usize,
    old_table_height: f32,
    update_parent_height: bool,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    if !matches!(parent.writing_mode, WritingModeValue::HorizontalTb) {
        return;
    }
    // R2061：abspos/fixed table 完全脱离正常流（CSS §9.8），其高度变化既不位移后续
    // in-flow 兄弟，也不改父容器高度。center-007：`<div position:relative height:200px>`
    // 的唯一正常流外子是 abspos table（top:0 bottom:0 margin:auto），taffy 先把它按
    // abspos stretch 拉到 CB 高度，layout_table 再收到 table 内容高（100），旧实现把
    // delta（100−200=−100）加到父高度 → 父 200→100 塌缩 → abspos CB 跟着塌缩 →
    // margin:auto 垂直居中失效（表格贴顶）。abspos/fixed table 须早返，不触父/兄弟。
    if parent.children[table_idx].is_absolute || parent.children[table_idx].is_fixed {
        return;
    }
    // CSS2 §9.4.1/§9.5（https://www.w3.org/TR/CSS22/visuren.html#block-formatting）：
    // 浮动盒 out of flow——不参与块流兄弟堆叠，其高度变化不得按 delta 位移后续
    // in-flow 兄弟，也不得按 delta 回填父高（浮动对容器高的贡献由 BFC float
    // containment pass 重算，非此处的运行游标记账）。github trending：article 首子
    // div.float-right（星标按钮容器，float:right）随内层 BtnGroup 空伪元素表收缩
    // 44→28，旧实现把 h2/p/footer 整体上移 16 并回填 article 高 286→270，
    // 16 卡级联 −256（列表容器 4219→3963 实证）。
    if !matches!(parent.children[table_idx].float, FloatValue::None) {
        return;
    }
    // css-flexbox-1 §4（https://www.w3.org/TR/css-flexbox-1/#flex-items）：flex item
    // 不参与块流——row 方向 flex 容器中 table item 的高度收缩（空 display:table 子由
    // taffy stretch 高塌回内容高 0）不位移任何兄弟（主轴水平、兄弟沿 main axis 排布），
    // auto 交叉尺寸 = max(in-flow item bottom) 而非「运行游标 + delta」。此前块流语义
    // 把后继 item 兄弟 y 上移 delta、容器高同步塌缩（github trending BtnGroup
    // `::before/::after` 空表 ×34：宿主 flex 高 18→0、兄弟文本 y −18 实证）。column
    // 方向 main 轴即垂直，块流式位移近似成立，维持既有路径。
    let parent_is_row_flex = parent.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
        matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex)
            && matches!(
                s.flex_direction,
                FlexDirectionValue::Row | FlexDirectionValue::RowReverse
            )
    });
    if parent_is_row_flex {
        if update_parent_height {
            let parent_height_definite = parent
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.height, zero_css_parser::values::LengthValue::Px(_)));
            if !parent_height_definite {
                let mut max_bottom = 0.0_f32;
                for c in &parent.children {
                    if c.is_absolute || c.is_fixed || !matches!(c.float, FloatValue::None) {
                        continue;
                    }
                    max_bottom = max_bottom.max(c.y + c.height);
                }
                let padding_border =
                    parent.padding_top + parent.padding_bottom + parent.border_top + parent.border_bottom;
                parent.height = max_bottom + padding_border;
                parent.content_height = max_bottom;
            }
        }
        return;
    }
    let height_delta = parent.children[table_idx].height - old_table_height;
    if height_delta.abs() <= 0.01 {
        return;
    }
    for sibling in parent.children.iter_mut().skip(table_idx + 1) {
        if sibling.is_absolute || sibling.is_fixed || !matches!(sibling.float, FloatValue::None) {
            continue;
        }
        sibling.y += height_delta;
    }
    if update_parent_height {
        parent.height += height_delta;
        let padding_border = parent.padding_top + parent.padding_bottom + parent.border_top + parent.border_bottom;
        parent.content_height = (parent.height - padding_border).max(0.0);
    }
}

/// 对单个 table 容器执行布局。
///
/// 算法步骤：
/// 1. 扫描子元素，识别 table-row / table-row-group / table-cell
/// 2. 构建 row × column 网格
/// 3. 计算每列的宽度（auto table layout）
/// 4. 定位每个 cell
pub(crate) fn layout_table(
    table_box: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    cb_content_h: Option<f32>,
    // 刀⑬：表自身 CB content 宽（stretch() width 槽 % 门；见 layout_table_inner）。
    cb_content_w: Option<f32>,
) {
    layout_table_inner(table_box, doc, styles, inline_fonts, None, cb_content_h, cb_content_w);
}

/// 带宽度约束的表布局（R4227，CSS2 §9.5「may even shrink」）——`constraint` = BFC 避让
/// 语境下表可用的最大宽（如右 float 左侧可用空间）。列宽总和超出约束时按比例收缩
/// （§17.5.2.2 分配后统一缩放；显式 width 列同样让步，chromium 同语义）。仅
/// fix_table_among_floats 的 auto-width 表 shrink 臂使用；其余调用方 None（零行为变化）。
pub(crate) fn layout_table_with_width_constraint(
    table_box: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    width_constraint: Option<f32>,
) {
    // 刀 k215：float 避让臂无 CB 高语境（stretch 表不在其射程），None 维持。
    // 刀⑬：CB 宽同理 None（float 表 stretch() 槽无在册案）。
    layout_table_inner(table_box, doc, styles, inline_fonts, width_constraint, None, None);
}

/// R4436：vertical orphan-caption 固有尺寸臂（空 grid 收缩路径前置）。
///
/// 竖排 `display:table-caption` 无父表时经 caption-as-table retrofit 进入
/// [`layout_table_inner`]，`build_grid` 无 cell（caption 直接子是文本）→
/// `shrink_empty_table_to_padding_border` 塌成边框壳（内容 0×0）。本臂按
/// CSS Writing Modes §7.1 交换帧语义重定尺寸：
/// - 行内 extent（物理高）= definite CSS `height`（Px）；auto 回落 border-box 减 frame。
/// - 块轴 extent（物理宽）= 列流 IFC 的 Σ 列宽（`total_height()`，R4432 cell viv 臂
///   同模型；空内容回落 strut 行高）。
///
/// 返回 true 表示已接管尺寸（调用方跳过空表收缩）。gate 收窄：仅 vertical WM +
/// TableCaption + 无子盒（纯 inline 内容）+ ZW_VIV_SIZING 未关。
fn size_vertical_orphan_caption(
    table_box: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) -> bool {
    if !table_box.writing_mode.is_vertical_block_flow()
        || std::env::var("ZW_VIV_SIZING").as_deref() == Ok("0")
        || !table_box.children.is_empty()
    {
        return false;
    }
    let Some(id) = table_box.node_id else {
        return false;
    };
    let Some(cs) = styles.get(&id) else {
        return false;
    };
    if !matches!(cs.display, DisplayValue::TableCaption) {
        return false;
    }
    use zero_css_parser::values::LengthValue;
    let frame_h = table_box.border_top + table_box.border_bottom + table_box.padding_top + table_box.padding_bottom;
    let Some(depth) = (match &cs.height {
        LengthValue::Px(v) if v.is_finite() && *v > 0.0 => Some(*v as f32),
        _ => {
            let fallback = table_box.height - frame_h;
            (fallback > 0.5).then_some(fallback)
        }
    })
    .filter(|d| *d > 0.5) else {
        return false;
    };
    let frame_w = table_box.border_left + table_box.border_right + table_box.padding_left + table_box.padding_right;
    let mut inline_ctx = crate::inline::InlineFormattingContext::new(depth)
        .with_vertical(true)
        .with_vertical_rtl(matches!(table_box.writing_mode, WritingModeValue::VerticalRl));
    inline_ctx = crate::inline_finalization::configure_inline_fonts(inline_ctx, inline_fonts, false);
    inline_ctx.layout(doc, id, styles);
    // 物理宽（块轴）= Σ 列宽；空内容 caption 列宽取 strut 行高。
    let block_extent = if inline_ctx.lines.is_empty() {
        let (fs, lh) = crate::inline::resolve_font_metrics(Some(cs));
        lh.max(fs)
    } else {
        inline_ctx.total_height()
    };
    table_box.content_width = block_extent;
    table_box.width = block_extent + frame_w;
    table_box.content_height = depth;
    table_box.height = depth + frame_h;
    true
}

/// R5473：vertical caption 带块级子臂（块轴 restack + extent + 行内轴）。
///
/// 病理（block-flow-direction-vrl-019/srl-059 + chrome oracle /tmp/zw-p4443/e5473/
/// p1-p4 探针实证）：vertical `display:table-caption` 含块级 div 子时，caption-as-table
/// retrofit（R4436）gate 无子盒不接 → 空网格 shrink_table_to_block_content 按 htb
/// 语义收缩（cap w=单列）→ 子几何留 taffy 交换帧 junk：vrl 子列左起向右堆（方向反，
/// chrome 右起向左，css-writing-modes-3 §3.1 块流右到左）、cap 块轴 extent 塌单列
///（p2 3 子 w=20 应 60）、显式 height 丢（p1 height:180px 实 h=100）、子块轴 junk
/// 传染（p3 显式 20px 实 40）。
///
/// 修（css-writing-modes-3 §7.1 块级子行内尺寸 fill + §7.3 块流方向 + CSS2 §17.4.1
/// caption 语义）：
/// - cap 行内轴（物理高）= definite CSS height + 纵向 frame；auto = max 块子行内
///   outer；
/// - cap 块轴（物理宽）= Σ 块子块轴 outer；
/// - 子 restack：vrl 首子贴物理右缘向左堆、vlr 左起向右（outer 口径含 margin）；
///   y = cap 纵向 frame 后起点 + mt；
/// - 子块轴尺寸：style width Px 直算 + frame + margin；Auto → taffy c.width
///   （已是 border-box，真案 border 子 40=列宽 20+border 20；再附加会双计）+ margin；
/// - 子行内轴：style height Px 直算 + frame；Auto → fill cap 行内 content（§7.1），
///   R1978 inline_layout_width 同步保 paint Path A。
///
/// gate：vertical wm + TableCaption/TableCell + ≥1 块级（Block/ListItem）子；脱流
/// 子（float/abs/fixed）在场整臂 bail（float 流定位依赖 taffy 原始几何，R4428 同
/// 律）；% margin bail（案体域无 %）。kill-switch `ZW_CAPTION_VBLOCK=0`。
fn layout_vertical_caption_with_block_children(
    table_box: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> bool {
    if std::env::var("ZW_CAPTION_VBLOCK").as_deref() == Ok("0") {
        return false;
    }
    use zero_css_parser::values::LengthValue;
    if !table_box.writing_mode.is_vertical_block_flow() {
        return false;
    }
    let Some(cap_id) = table_box.node_id else {
        return false;
    };
    let Some(cs) = styles.get(&cap_id) else {
        return false;
    };
    // R5474：gate 扩 TableCell——vertical table-cell（block-flow-direction-vlr-018/
    // vrl-017/srl-057/slr-058）与 caption 同构（definite height + 块级 Auto 子 +
    // 纵向 frame），旧径 taffy 交换帧 stretch 把子行内轴 content 拉到 cell 行内
    // content 后 border-box 再加 frame（子 h=220=180+40 vs chrome 180 双计病理，
    // vlr-018 dump 实证同款）。臂接管后子 h=cell 行内 content（chrome 口径）。
    if !matches!(cs.display, DisplayValue::TableCaption | DisplayValue::TableCell) {
        return false;
    }
    if !table_box.children.is_empty()
        && table_box
            .children
            .iter()
            .any(|c| c.is_absolute || c.is_fixed || !matches!(c.float, FloatValue::None))
    {
        return false;
    }
    // 块级子谓词（Block/ListItem）。% margin 子 bail 整臂（未探域）。
    // (子索引, mt, mb, ml, mr)
    type ChildMetrics = Vec<(usize, f32, f32, f32, f32)>;
    let child_metrics: Option<ChildMetrics> = table_box
        .children
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let s = c.node_id.and_then(|nid| styles.get(&nid))?;
            if !matches!(s.display, DisplayValue::Block | DisplayValue::ListItem) {
                return None;
            }
            let px = |v: &LengthValue| -> Option<f32> {
                match v {
                    LengthValue::Px(v) if v.is_finite() && *v >= 0.0 => Some(*v as f32),
                    LengthValue::Auto => Some(0.0),
                    _ => None,
                }
            };
            let mt = px(&s.margin_top)?;
            let mb = px(&s.margin_bottom)?;
            let ml = px(&s.margin_left)?;
            let mr = px(&s.margin_right)?;
            Some((i, mt, mb, ml, mr))
        })
        .collect();
    let Some(child_metrics) = child_metrics else {
        return false;
    };
    if child_metrics.is_empty() {
        return false;
    }
    // 子行内轴显式 outer（style height Px 直算）；auto 子 fill cap 行内 content。
    let frame_v_of = |c: &LayoutBox| {
        let raw = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
        if raw.is_finite() { raw } else { 0.0 }
    };
    let frame_h_of = |c: &LayoutBox| {
        let raw = c.border_left + c.border_right + c.padding_left + c.padding_right;
        if raw.is_finite() { raw } else { 0.0 }
    };
    // 阶段 1：解析子行内 box 高（border-box）＋块轴 margin-box outer（游标口径）。
    // 块轴 outer：Px→px+frame_h+margin；Auto→taffy c.width（border-box 含 border）+margin。
    let mut inline_box_h = vec![0.0_f32; table_box.children.len()];
    let mut auto_inline = vec![false; table_box.children.len()];
    let mut block_outer = vec![0.0_f32; table_box.children.len()];
    for (i, _mt, _mb, ml, mr) in &child_metrics {
        let c = &table_box.children[*i];
        let Some(s) = c.node_id.and_then(|nid| styles.get(&nid)) else {
            return false;
        };
        let frame_v = frame_v_of(c);
        let frame_h = frame_h_of(c);
        let margins_h = ml + mr;
        match &s.width {
            LengthValue::Px(v) if v.is_finite() && *v >= 0.0 => block_outer[*i] = *v as f32 + frame_h + margins_h,
            LengthValue::Auto => {
                // taffy c.width 已是 border-box（含水平 border/padding）——真案
                // vrl-019 border 子 taffy 40=列宽 20+border 20，直接用；再附加
                // bl/br 会双计（40+20=60 vs chrome oracle 40 实证）。
                let cw = if c.width.is_finite() { c.width } else { 0.0 };
                block_outer[*i] = cw + margins_h;
            }
            _ => return false,
        }
        match &s.height {
            LengthValue::Px(v) if v.is_finite() && *v >= 0.0 => inline_box_h[*i] = *v as f32 + frame_v,
            LengthValue::Auto => auto_inline[*i] = true,
            _ => return false,
        }
    }
    // 阶段 2：cap 行内轴 = definite height or max 块子显式 outer；auto 子 fill
    //（§7.1：box 高 = cap 行内 content − mt − mb）。
    let cap_frame_v = frame_v_of(table_box);
    let cap_frame_h = frame_h_of(table_box);
    let cap_content_inline = match &cs.height {
        LengthValue::Px(v) if v.is_finite() && *v > 0.0 => *v as f32,
        LengthValue::Auto => {
            let explicit_max = inline_box_h.iter().cloned().fold(0.0_f32, f32::max);
            if auto_inline.iter().any(|a| *a) {
                return false; // auto cap × auto 子嵌套域未探，bail（安全向回旧径）
            }
            explicit_max
        }
        _ => return false,
    };
    if cap_content_inline <= 0.0 {
        return false;
    }
    for (i, mt, mb, _ml, _mr) in &child_metrics {
        if auto_inline[*i] {
            inline_box_h[*i] = (cap_content_inline - mt - mb).max(0.0);
        }
    }
    // 阶段 3：写 cap 盒几何。
    let total_block: f32 = block_outer.iter().sum();
    table_box.content_width = total_block;
    table_box.width = total_block + cap_frame_h;
    table_box.content_height = cap_content_inline;
    table_box.height = cap_content_inline + cap_frame_v;
    // 阶段 4：子 restack＋尺寸重写。vrl 首子贴物理右缘向左堆、vlr 左起向右；
    // y = cap 纵向 frame 后起点 + mt（顶对齐，行内轴无累计游标）。
    let is_rl = matches!(table_box.writing_mode, WritingModeValue::VerticalRl);
    let mut cursor = if is_rl { total_block } else { 0.0 };
    for (i, mt, _mb, ml, mr) in &child_metrics {
        let c = &mut table_box.children[*i];
        let frame_v = frame_v_of(c);
        let frame_h = frame_h_of(c);
        let outer = block_outer[*i];
        let x = if is_rl {
            let bx = cursor - outer + ml;
            cursor -= outer;
            bx
        } else {
            let bx = cursor + ml;
            cursor += outer;
            bx
        };
        c.x = x;
        c.y = cap_frame_v + mt;
        c.width = outer - ml - mr;
        c.height = inline_box_h[*i];
        c.content_width = (c.width - frame_h).max(0.0);
        c.content_height = (c.height - frame_v).max(0.0);
        // R1978 惯例：行内轴重写后同步 inline_layout_width 保 paint Path A。
        c.inline_layout_width = c.content_height;
    }
    true
}

/// R5097（CSS Tables §17.2.1 匿名 cell）：display:table/inline-table 根的**直接散文本子**
///（无 cell/row 元素包装）——build_grid 零行落入空表臂时，按匿名 cell 语义把表收缩适应到
/// 文本的 max-content 宽 + IFC 高。旧路径落 shrink_table_to_block_content 无块子可收
///（文本子从未入 LayoutBox children——表容器非 IFC 消费语境且不走 flex 文本 leaf 臂）→
/// shrink_empty_table_to_padding_border 清零塌 0×0、文本绘于表 y 处与后继块重叠
///（run-in-table-between-001/002 / run-in-inline-table-between-001/002 族 3.17% +
/// `<table>raw text</table>` 形态）。单行 max-content 语义（多行长文本折行不在本切片，
/// 无 driving 案）。kill-switch `ZW_TABLE_RAW_TEXT_ANON_CELL=0`。
fn size_table_with_raw_text_content(
    table_box: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) -> bool {
    if std::env::var("ZW_TABLE_RAW_TEXT_ANON_CELL").as_deref() == Ok("0") {
        return false;
    }
    let Some(dom_id) = table_box.node_id else {
        return false;
    };
    // 仅 width/height 均 auto（definite 宽表文本折行 / definite 高（如 R4436 孤儿
    // caption 的行内 extent）语义归后续切片；显式尺寸不走本臂，维持既有收缩路径）
    let is_auto_size = styles.get(&dom_id).is_some_and(|s| {
        matches!(s.width, zero_css_parser::values::LengthValue::Auto)
            && matches!(s.height, zero_css_parser::values::LengthValue::Auto)
    });
    if !is_auto_size {
        return false;
    }
    // 仅**纯文本表**（DOM 子全为文本节点）：混合行内容表（text+inline 元素子，如
    // bidi-008a 的 `p{display:table}` 带边框 span——全 inline 子使表 taffy leaf 化、
    // LayoutBox children 恒空，children 判定不可分）旧路径经 shrink_table_to_block_
    // content 的 no-op 臂保留 taffy IFC 几何而通过——本测量只覆盖直属文本，不混测
    // 元素子，扩门会把那类表缩错（实测 bidi-008a/008b、size-adjust-03 新红）。混合
    // 内容的匿名 cell 收缩适应归后续切片。
    let children = doc.child_nodes(dom_id);
    let mut has_direct_text = false;
    for &c in children.iter() {
        let Some(n) = doc.get(c) else {
            continue;
        };
        match &n.kind {
            zero_dom::NodeKind::Text(t) if !t.content.trim().is_empty() => has_direct_text = true,
            zero_dom::NodeKind::Element(_) => {
                return false;
            }
            _ => {}
        }
    }
    if !has_direct_text {
        return false;
    }
    let size = crate::inline_finalization::measure_text_content(
        doc,
        styles,
        dom_id,
        taffy::geometry::Size {
            width: None,
            height: None,
        },
        taffy::geometry::Size {
            width: taffy::style::AvailableSpace::MaxContent,
            height: taffy::style::AvailableSpace::MaxContent,
        },
        &HashMap::new(),
        inline_fonts,
        None,
    );
    if !(size.width > 0.0 && size.height > 0.0) {
        return false;
    }
    // shrink-to-fit（CSS2 §17.5.2：表不可宽于包含块，used width = shrink-to-fit 公式）：
    // max-content 测量宽超出 taffy 分配宽（= 包含块 content 宽约束；block 表 leaf 被
    // stretch 到包含块、探针实证）时按 available 折行重测高度，而非固化单行溢出
    //（inline-table-width-001-ref：10em 容器内裸文本表 491 单行 → 160 宽 4 行）。
    // available ≤ 1 为 taffy sizing 退化（contain:inline-size，同 R4298 `col_available
    // >= 1.0` 口径），回落单行旧行为。// FIXME: min-content 下限（最长词宽于
    // available 时表取词宽、词溢出由 overflow 呈现）未建模，案驱动另切片。
    let available_w = table_box.content_width;
    let (content_w, content_h) = if available_w > 1.0 && size.width > available_w + 0.5 {
        let wrapped = crate::inline_finalization::measure_text_content(
            doc,
            styles,
            dom_id,
            taffy::geometry::Size {
                width: None,
                height: None,
            },
            taffy::geometry::Size {
                width: taffy::style::AvailableSpace::Definite(available_w),
                height: taffy::style::AvailableSpace::MaxContent,
            },
            &HashMap::new(),
            inline_fonts,
            None,
        );
        (available_w, wrapped.height.floor())
    } else {
        (size.width.floor(), size.height.floor())
    };
    let frame_w = table_box.border_left + table_box.border_right + table_box.padding_left + table_box.padding_right;
    let frame_h = table_box.border_top + table_box.border_bottom + table_box.padding_top + table_box.padding_bottom;
    // 测量值取整到整数相位——表盒自定尺寸路径绕过 taffy round_layout，未取整的
    // 小数高会把错相位固化进后继兄弟流（R4333 判例：run-in-clear-001 45.62 无 AA
    // 边框画 3 行 vs ref 2 行）。行盒高向下取整对齐块容器终末行盒高语义
    //（ref 探针 probe-r5097-r：普通 div 直排文本行高 18.0，测量 IFC 18.624——
    // round 会取 19 反而错相位 1px，run-in-table-between-001 A/B 实证）。
    table_box.content_width = content_w;
    table_box.content_height = content_h;
    table_box.width = content_w + frame_w;
    table_box.height = content_h + frame_h;
    true
}

/// R4495：嵌套表高度预 pass——后序递归，对子树内 Table/InlineTable 节点触发
/// layout_table（自含子树：自身 grid/行高/格位仅依赖自身子树），使节点高度在其
/// 父级（cell → 外层表行高）消费前已是修正值。见 layout_table_inner 调用点注释。
fn fix_nested_table_heights(
    box_node: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) {
    // 只作用**后代**——box_node 自身是调用方 layout_table_inner 正在布局的表，
    // 对其再入 layout_table 即无限自递归（首版 stack overflow 实证）。
    for child in &mut box_node.children {
        fix_nested_table_heights(child, doc, styles, inline_fonts);
        let display = get_display(child, styles);
        if matches!(display, Some(DisplayValue::Table) | Some(DisplayValue::InlineTable)) {
            // 嵌套表 CB = 宿 cell content 高/宽（本刀不接：嵌套 stretch 形态无在册案，
            // 传 None 维持旧行为）。
            layout_table(child, doc, styles, inline_fonts, None, None);
        }
    }
}

fn layout_table_inner(
    table_box: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    width_constraint: Option<f32>,
    // 刀 k215：表自身 CB content 高（css-sizing-4 §stretch-fit-sizing）。
    cb_content_h: Option<f32>,
    // 刀⑬：表自身 CB content 宽（css-sizing-4 §funcdef-width-stretch）——
    // width 槽 % 内参 definiteness 门 + 行高 target 的 % margin 基。
    cb_content_w: Option<f32>,
) {
    // 读取 border-spacing（CSS2 §17.6.1：collapse 模式 border-spacing 整体无效——
    // 源头清零统一覆盖下游列间/行间 gap 与列背景推进；下游只余周界各自的
    // separated 门控。collapsing-border-model-010a：collapse 表声明
    // border-spacing:50px 必须被忽略，旧实现 50px gap 露表底红色）
    let spacing_ignored = table_box
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.border_collapse, zero_style_system::BorderCollapseValue::Collapse));
    let (spacing_x, spacing_y) = if spacing_ignored {
        (0.0, 0.0)
    } else {
        table_box
            .node_id
            .and_then(|id| styles.get(&id))
            .map(get_border_spacing)
            .unwrap_or((0.0, 0.0))
    };

    // 1. 收集行和单元格
    let grid = build_grid(table_box, doc, styles);

    if grid.rows.is_empty() || grid.col_count == 0 {
        // R4436：vertical orphan-caption 臂——caption-as-table retrofit（adjust_table_layout
        // 的孤立 table-internal 分支对无父表的 caption 直接跑 layout_table）在空 grid 下
        // 落入 shrink_empty_table_to_padding_border，塌成边框壳（w=40/ch=0，
        // line-box-direction-vrl-017/srl-057 15.72% 双红实证）。竖排 caption 的块轴
        // extent（物理宽）= 列流 IFC 的 Σ 列宽、行内 extent = definite CSS height
        //（R4432 cell 固有宽 viv 臂同谱系，ZW_VIV_SIZING kill-switch 同族）。
        // 仅纯 inline 内容（无子盒）触达；含 block 子的 caption 维持既有 shrink 路径。
        if size_vertical_orphan_caption(table_box, doc, styles, inline_fonts) {
            return;
        }
        // R5473/R5474：含块级子的 vertical caption/table-cell——chrome oracle 同构
        // restack 臂（方向/extent/显式高三病理，css-writing-modes-3 §3.1/§7.1/§7.3；
        // R5474 扩 TableCell 修 taffy stretch 行内轴 frame 双计）。gate 收窄，不触达
        // 则维持既有 htb 语义 shrink。
        if layout_vertical_caption_with_block_children(table_box, styles) {
            return;
        }
        // R5097：直接散文本子 → 匿名 cell 收缩适应（CSS Tables §17.2.1）。
        if size_table_with_raw_text_content(table_box, doc, styles, inline_fonts) {
            return;
        }
        // 没有正规表格子元素（无 row/cell/row-group），但可能存在 block 级子元素。
        // CSS Tables §2.4：display:table 容器的 block 子元素应生成匿名 row+cell，
        // 使 table 收缩适应到 block 内容宽度（而非填满容器）。
        // 例如 `<html style="display:table">` 应收缩到 body 内容宽度。
        crate::table_shrink::shrink_table_to_block_content(table_box, styles);
        return;
    }

    // 2. 计算列宽
    let (col_widths, cols_auto_shrunk, col_spec_clamped) = compute_column_widths_inner(
        table_box,
        &grid,
        styles,
        doc,
        inline_fonts,
        width_constraint,
        cb_content_w,
    );

    // R4495：嵌套表高度预 pass——cell 子树内的 table-display 后代先完成自身
    // layout_table（子树自含：自身 grid/行高/格位仅依赖自身子树），随后首趟
    // position_cells 的行高计算（cell_float_aware_content_height 消费 cell 子盒高）
    // 读到的是已修正的嵌套表高，而非 taffy 帧行/格堆叠伪高（margin-collapse-121
    // control cell 内嵌表 taffy 高 192 = Σ 全部格子 64×3 vs 真值 128 → td 行高 198
    // 双 cell 抬满、红底外露 64px）。R4494-B 教训吸收：**不做**全量先内后外（外层
    // 表内部元素先走 adjust 递归被污染 −330）；本 pass 只沿子树递归、只对
    // Table/InlineTable 节点触发 layout_table，外层表自身的行/格盒保持 taffy 原始
    // 几何供本趟 layout 消费。嵌套表按当前盒宽布局（列压缩重测臂在其后另行处理）。
    fix_nested_table_heights(table_box, doc, styles, inline_fonts);

    // 3. 定位单元格
    // α-4b-1：vertical-rl/lr 表走转置路径（行沿 x、cell 沿 y），
    // horizontal-tb 走原路径（WM gate，字节一致零回归）。
    if matches!(
        table_box.writing_mode,
        WritingModeValue::VerticalRl | WritingModeValue::VerticalLr
    ) {
        position_cells_vertical(table_box, &grid, &col_widths, spacing_x, spacing_y, styles, doc);
    } else {
        position_cells(
            table_box,
            doc,
            &grid,
            &col_widths,
            spacing_x,
            spacing_y,
            styles,
            cb_content_h,
            cb_content_w,
        );
    }

    // R4298：列压缩（R4298 收缩臂 / R4227 约束臂）后，cell content 仍是压缩前宽度的
    // taffy 布局——包裹性内容（文本）须按最终列宽重排：clamp 子树宽 + 重测内容高
    // （§17.5.2 列压缩语义的组成步骤，否则文字按旧宽换行溢出窄列，multicol-basic
    // ref 页 280 宽文本挤 120 列实证）。须在**首趟 position_cells 之后**（cell 宽已被
    // 置为列宽）并**再跑一趟 position_cells**（行高取自增高后的 cell/子树内容底，
    // 后继行 y、表高随之修正）。
    // R5435 slice 1（CSS2 §17.5.2.1/§17.5.3 行高随动）：R5434 col 指定宽钳臂缩列后
    // 同形——cell content 仍是钳前宽度的单行度量，行高不随钳后列宽换行增高
    //（vertical-align-baseline-003 ref 侧：列 80 内容 12 行、行高塌 20）。钳臂实际
    // 减宽（col_spec_clamped）并入同一重测链。矮 cell 沉底由 slice 2 在 compute_final
    // 的 IFC 存储臂按真文本高收口（inline_finalization.rs）。
    // img_intrinsic_sizes 以空表传入（engine 侧 intrinsic 表不穿 table 调用链；仅影响
    // 压缩表内 img 的固有比解析，R4149-R4151 域的属性/CSS 尺寸路径不受影响）。
    if cols_auto_shrunk || col_spec_clamped {
        crate::table_cell_content::remeasure_cells_at_compressed_widths(table_box, doc, styles, inline_fonts);
        if matches!(
            table_box.writing_mode,
            WritingModeValue::VerticalRl | WritingModeValue::VerticalLr
        ) {
            position_cells_vertical(table_box, &grid, &col_widths, spacing_x, spacing_y, styles, doc);
        } else {
            position_cells(
                table_box,
                doc,
                &grid,
                &col_widths,
                spacing_x,
                spacing_y,
                styles,
                cb_content_h,
                cb_content_w,
            );
        }
    }

    // R767: 列定尺寸后，cell content（width:auto block 子树）仍为 taffy 初始（body 宽）
    // 布局宽度，约束到 cell content width（仅 max-content 装得下的非 wrapping 内容安全；
    // wrapping 内容须 re-layout，跳过避 clip）。修 margin-collapse-101 等的 div w=778 溢出。
    crate::table_cell_content::constrain_table_cell_content_widths(table_box, doc, styles);

    // 3.5 收集 <col>/<colgroup> 列背景（CSS Tables §17.5.3）
    //     列背景在单元格之下绘制，须在 paint 前把列元素几何写入 table_col_backgrounds。
    collect_table_col_backgrounds(table_box, &grid, &col_widths, spacing_x, spacing_y, styles, doc);
    // §17.5.1：行组/行背景 cell 区域分段（separated spacing gap 不覆盖）
    collect_table_row_bg_segments(table_box, &grid, spacing_x, spacing_y, styles);

    // 4. border-collapse: collapse 时解析边框冲突
    //    必须在 suppress 之前，因为 resolve 从 ComputedStyle 读取边框
    resolve_collapsed_borders(table_box, &grid, styles, doc);

    // 4.5 R5264：格线模型 cell 内容原点半框修正（须在 resolve 之后——border_* 已
    //     是胜出宽；suppress 之前与既有 pass 序一致）。
    apply_collapse_content_half_shift(table_box, &grid, styles);

    // 5. 抑制行组和行的 border/padding/margin
    //    CSS 2.1 规范：在 separated border model 中，
    //    table-row-group / table-row 的 border、padding、margin 无视觉效果
    suppress_row_group_row_box_model(table_box, styles);
}

/// 抑制行组（tbody/thead/tfoot）和行（tr）的 border/padding/margin。
///
/// CSS 2.1 Section 17.5.3 和 17.5.4：
/// - 在 separated border model 中，table-row-group 和 table-row 的
///   border、padding 和 margin 无视觉效果。
/// - 在 collapsed border model 中，border 参与冲突解决（已由
///   resolve_collapsed_borders 从 ComputedStyle 读取），但渲染由
///   单元格边框绘制覆盖，因此 LayoutBox 上的 border 仍归零。
fn suppress_row_group_row_box_model(table_box: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    for child in &mut table_box.children {
        let display = get_display(child, styles);
        match display {
            Some(DisplayValue::TableRowGroup)
            | Some(DisplayValue::TableHeaderGroup)
            | Some(DisplayValue::TableFooterGroup) => {
                // 行组：border/padding/margin 全部归零
                zero_box_model(child);
                // 递归处理行组内的行
                for row in &mut child.children {
                    let row_display = get_display(row, styles);
                    if row_display == Some(DisplayValue::TableRow) {
                        zero_box_model(row);
                    }
                }
            }
            Some(DisplayValue::TableRow) => {
                // 直接子行：border/padding/margin 归零
                zero_box_model(child);
            }
            _ => {}
        }
    }
}

/// 将 LayoutBox 的 border/padding/margin 全部设为 0。
///
/// CSS 2.1 §17.5.3/17.5.4：行组和行的盒模型属性无视觉效果。
/// converter 层已在 taffy 布局前将这些属性归零，
/// 此函数确保 extract_layout 后的 LayoutBox 也保持一致。
fn zero_box_model(box_node: &mut LayoutBox) {
    box_node.border_top = 0.0;
    box_node.border_right = 0.0;
    box_node.border_bottom = 0.0;
    box_node.border_left = 0.0;
    box_node.padding_top = 0.0;
    box_node.padding_right = 0.0;
    box_node.padding_bottom = 0.0;
    box_node.padding_left = 0.0;
    box_node.margin_top = 0.0;
    box_node.margin_right = 0.0;
    box_node.margin_bottom = 0.0;
    box_node.margin_left = 0.0;
}

/// 获取行 box 的可变引用。
pub(crate) fn get_row_box_mut<'a>(table_box: &'a mut LayoutBox, row: &TableRow) -> Option<&'a mut LayoutBox> {
    match row.row_group_index {
        Some(rg_idx) => {
            let rg = table_box.children.get_mut(rg_idx)?;
            if row.is_anonymous {
                // 匿名行：row-group 即为行盒
                Some(rg)
            } else {
                rg.children.get_mut(row.child_index)
            }
        }
        None => {
            if row.is_anonymous {
                // 孤立匿名行：table_box 本身是行组，行盒就是 table_box
                Some(table_box)
            } else {
                table_box.children.get_mut(row.child_index)
            }
        }
    }
}

/// 收集 `<col>`/`<colgroup>` 的列背景几何，写入 `table_box.table_col_backgrounds`。
///
/// CSS Tables §17.5.3：`<col>`/`<colgroup>` 不生成常规流盒，其 `background-color`
/// 须由表格绘制算法在单元格背景**之下**、按列跨满表格高度绘制。本函数在 position_cells
/// 后运行（col_widths + col→column 映射已知），为每个有非透明背景、非全折叠的列元素
/// 记录 `(node_id, x_offset, width)`（相对表格 content box）。
///
/// 列几何（含 border-spacing）与 position_cells 的单元格定位保持一致：相邻非折叠列
/// 之间加 spacing_x，折叠列宽度 0 且不引入 spacing。colgroup 在前（下层）、col 在后
/// （上层），匹配 CSS 列背景堆叠顺序。
fn collect_table_col_backgrounds(
    table_box: &mut LayoutBox,
    grid: &TableGrid,
    col_widths: &[f32],
    spacing_x: f32,
    spacing_y: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
) {
    use zero_style_system::ColorValue;

    // 预计算每列 (left, width) —— 镜像 position_cells 的 spacing 累积
    let col_count = grid.col_count;
    // §17.6.1 周界 spacing：separated 模式下首列与 table 内容边缘之间也有一个
    // border-spacing（position_cells 的 cell_x 起点 perimeter_x 同源），漏加致
    // col/colgroup 背景整体左移一个 spacing（fixed-table-layout-022/023）。
    let perimeter_x = if table_box
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.border_collapse, zero_style_system::BorderCollapseValue::Separate))
    {
        spacing_x
    } else {
        0.0
    };
    // R5282：winner-center 格线原点平移（position_cells grid_dx 同源同门）——
    // collapse 下 cell 盒落位带 dx（首格线 = box + 周界胜者/2），列背景带若仍从
    // perimeter_x 起算会整体左移 dx（表有周界 border 时非零），与 cell 网格、
    // 边框带错位。separated 下恒 0，不影响 fixed-table-layout-022/023 既有 ✓。
    let separated = table_box
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.border_collapse, zero_style_system::BorderCollapseValue::Separate));
    let collapse_winner = !separated
        && collapse_half_extent_enabled()
        && collapse_winner_center_table(table_box)
        && table_box
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.display, DisplayValue::Table | DisplayValue::InlineTable));
    let winner_dx = if collapse_winner {
        collapse_boundary_winners(table_box, grid, styles, doc)
            .0
            .first()
            .copied()
            .unwrap_or(0.0)
            / 2.0
            - table_box.border_left
    } else {
        0.0
    };
    let mut col_geo: Vec<(f32, f32)> = vec![(0.0, 0.0); col_count];
    {
        let mut x = perimeter_x + winner_dx;
        let mut nc_count = 0usize; // 已放置的非折叠列数
        for (i, geo) in col_geo.iter_mut().enumerate() {
            let collapsed = grid.collapsed_cols.get(i).copied().unwrap_or(false);
            let w = col_widths.get(i).copied().unwrap_or(0.0);
            if collapsed {
                *geo = (x, 0.0);
            } else {
                if nc_count > 0 {
                    x += spacing_x;
                }
                *geo = (x, w);
                x += w;
                nc_count += 1;
            }
        }
    }

    /// 计算列元素 [col_start, col_end) 跨度的 (left, width)；全折叠返回 None。
    fn span_rect(col_geo: &[(f32, f32)], grid: &TableGrid, col_start: usize, col_end: usize) -> Option<(f32, f32)> {
        let end = col_end.min(col_geo.len());
        if col_start >= end {
            return None;
        }
        let left = col_geo[col_start].0;
        let last = end - 1;
        let right = col_geo[last].0 + col_geo[last].1;
        if right <= left {
            return None;
        }
        // 全折叠（宽度 0）跳过
        let any_visible = (col_start..end).any(|i| !grid.collapsed_cols.get(i).copied().unwrap_or(false));
        if !any_visible {
            return None;
        }
        Some((left, right - left))
    }

    // §17.5.1 cell 区域分段：有 spacing 时（spacing 参数已经 R5279 collapse 门控为
    // 0）列背景实际填充裁剪到覆盖该列跨的各 cell border-box（spacing gap 露表
    // 底层，table-backgrounds-bs-colgroup-001/bs-column-001）；定位区仍为列全跨
    // （image 平铺相位跨 cell 连续）。无 spacing 单段全高哨兵（h=-1）。
    let split_cells = spacing_x > 0.0 || spacing_y > 0.0;
    // 每行 cell 矩形 (x, y, w, h) 相对表格 content box：行盒（行组行经行组盒）
    // + cell 盒几何，跳过 collapsed 行与无盒 cell。
    let row_cell_rects: Vec<Vec<(f32, f32, f32, f32)>> = if split_cells {
        let mut rows_rects = Vec::with_capacity(grid.rows.len());
        for (row_idx, row) in grid.rows.iter().enumerate() {
            let mut rects: Vec<(f32, f32, f32, f32)> = Vec::new();
            let collapsed_row = grid.collapsed_rows.get(row_idx).copied().unwrap_or(false);
            if !collapsed_row {
                if let Some(rb) = get_row_box(table_box, row) {
                    // 行盒 x/y 相对 content：行组行经行组盒（update_row_group_positions
                    // 已落位），直接行 = row.y（position_cells 落 content 帧）。
                    let (row_x, row_y) = match row.row_group_index {
                        Some(rg_idx) => table_box
                            .children
                            .get(rg_idx)
                            .map(|rg| (rg.x + rb.x, rg.y + rb.y))
                            .unwrap_or((rb.x, rb.y)),
                        None => (rb.x, rb.y),
                    };
                    for cell in &row.cells {
                        if cell.child_index == usize::MAX {
                            continue;
                        }
                        let Some(cb) = get_cell_box(rb, cell) else { continue };
                        rects.push((row_x + cb.x, row_y + cb.y, cb.width, cb.height));
                    }
                }
            }
            rows_rects.push(rects);
        }
        rows_rects
    } else {
        Vec::new()
    };
    // 分段展开：每 cell 矩形与列跨 [l, l+w) 求 x 交；无纵向 spacing 时 y 取全高
    // 哨兵（paint 期取 content_height，镜像旧行为，content_height 以 paint 时为准）。
    // 定位区 = cell 并集包围盒（§17.5.1 列层区域；image 相位锚定于此——dbaron ref
    // bs-colgroup-001 的 tile tick 顶 = 首行 cell 顶 = content 顶 + 纵向 perimeter）；
    // 无 spacing 时哨兵 (0, -1) 镜像旧全高行为。
    let push_col_entry = |entries: &mut Vec<TableColBgEntry>, nid: NodeId, l: f32, w: f32| {
        let mut segments: Vec<(f32, f32, f32, f32)> = Vec::new();
        let mut origin_y = 0.0f32;
        let mut origin_h = -1.0f32;
        if split_cells {
            let mut y_min = f32::INFINITY;
            let mut y_max = f32::NEG_INFINITY;
            for rects in &row_cell_rects {
                for (rx, ry, rw, rh) in rects {
                    let x0 = (*rx).max(l);
                    let x1 = ((*rx) + (*rw)).min(l + w);
                    if x1 <= x0 {
                        continue;
                    }
                    if *ry < y_min {
                        y_min = *ry;
                    }
                    if *ry + *rh > y_max {
                        y_max = *ry + *rh;
                    }
                    let (y, h) = if spacing_y > 0.0 { (*ry, *rh) } else { (0.0, -1.0) };
                    segments.push((x0, y, x1 - x0, h));
                }
            }
            if segments.is_empty() {
                // 无行/cell 不涉该列跨（退化 grid）：回退旧单段全高哨兵（零回归面）。
                segments.push((l, 0.0, w, -1.0));
            }
            if spacing_y > 0.0 && y_min.is_finite() {
                origin_y = y_min;
                origin_h = y_max - y_min;
            }
        } else {
            segments.push((l, 0.0, w, -1.0));
        }
        entries.push(TableColBgEntry {
            node_id: nid,
            origin_x: l,
            origin_w: w,
            origin_y,
            origin_h,
            segments,
        });
    };
    let mut entries: Vec<TableColBgEntry> = Vec::new();

    let mut col_cursor = 0usize;

    // Pass 1：colgroup（下层先入）
    for child in &table_box.children {
        let child_display = get_display(child, styles);
        if child_display != Some(DisplayValue::TableColumnGroup) {
            continue;
        }
        // R2047：colgroup 的有效 span——含内部 col 时按内部 col span 之和（每个内部 col 占一列），
        // 否则按 colgroup 自身 span 属性。bg entry 与 col_cursor 推进须用同一 span，否则
        // bg 覆盖列数 ≠ 实际占位列数（background-repeat-applies-to-005：colgroup 2 内部 col
        // 但 get_span=1 → bg 仅覆盖 col0，col1 漏白）。
        let has_inner_cols = child
            .children
            .iter()
            .any(|c| get_display(c, styles) == Some(DisplayValue::TableColumn));
        let rg_span = if has_inner_cols {
            child
                .children
                .iter()
                .filter(|c| get_display(c, styles) == Some(DisplayValue::TableColumn))
                .map(|c| get_span(c, doc))
                .sum::<usize>()
        } else {
            get_span(child, doc)
        };
        let col_start = col_cursor.min(col_count);
        let col_end = (col_cursor + rg_span).min(col_count);
        let rg_collapsed = child
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.visibility, zero_css_parser::values::VisibilityValue::Collapse));
        let rg_has_bg = child
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| !matches!(s.background_color, ColorValue::Transparent) || !s.background_image.is_empty());
        if !rg_collapsed && rg_has_bg {
            if let Some((l, w)) = span_rect(&col_geo, grid, col_start, col_end) {
                if let Some(nid) = child.node_id {
                    push_col_entry(&mut entries, nid, l, w);
                }
            }
        }
        // col_cursor 推进——与 bg entry 同 span（R2047 统一）。
        col_cursor += rg_span;
    }

    // Pass 2：col（上层后入）—— 顶层 col + colgroup 内部 col
    let mut col_cursor = 0usize;
    for child in &table_box.children {
        let child_display = get_display(child, styles);
        match child_display {
            Some(DisplayValue::TableColumnGroup) => {
                let rg_span = get_span(child, doc);
                let rg_collapsed = child
                    .node_id
                    .and_then(|id| styles.get(&id))
                    .is_some_and(|s| matches!(s.visibility, zero_css_parser::values::VisibilityValue::Collapse));
                if rg_collapsed {
                    col_cursor += rg_span;
                    continue;
                }
                let has_inner_cols = child
                    .children
                    .iter()
                    .any(|c| get_display(c, styles) == Some(DisplayValue::TableColumn));
                if has_inner_cols {
                    for col_child in &child.children {
                        if get_display(col_child, styles) == Some(DisplayValue::TableColumn) {
                            let col_span = get_span(col_child, doc);
                            let col_start = col_cursor.min(col_count);
                            let col_end = (col_cursor + col_span).min(col_count);
                            let col_collapsed = col_child.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                                matches!(s.visibility, zero_css_parser::values::VisibilityValue::Collapse)
                            });
                            let col_has_bg = col_child.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                                !matches!(s.background_color, ColorValue::Transparent) || !s.background_image.is_empty()
                            });
                            if !col_collapsed && col_has_bg {
                                if let Some((l, w)) = span_rect(&col_geo, grid, col_start, col_end) {
                                    if let Some(nid) = col_child.node_id {
                                        push_col_entry(&mut entries, nid, l, w);
                                    }
                                }
                            }
                            col_cursor += col_span;
                        }
                    }
                } else {
                    col_cursor += rg_span;
                }
            }
            Some(DisplayValue::TableColumn) => {
                let col_span = get_span(child, doc);
                let col_start = col_cursor.min(col_count);
                let col_end = (col_cursor + col_span).min(col_count);
                let col_collapsed = child
                    .node_id
                    .and_then(|id| styles.get(&id))
                    .is_some_and(|s| matches!(s.visibility, zero_css_parser::values::VisibilityValue::Collapse));
                let col_has_bg = child.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                    !matches!(s.background_color, ColorValue::Transparent) || !s.background_image.is_empty()
                });
                if !col_collapsed && col_has_bg {
                    if let Some((l, w)) = span_rect(&col_geo, grid, col_start, col_end) {
                        if let Some(nid) = child.node_id {
                            push_col_entry(&mut entries, nid, l, w);
                        }
                    }
                }
                col_cursor += col_span;
            }
            _ => {}
        }
    }

    table_box.table_col_backgrounds = entries;
}

/// 收集行组/行背景的 cell 区域分段，写入各盒 `bg_cell_segments`。
///
/// CSS2 §17.5.1 表格层叠：separated 模式下 row-group/row 层背景**不覆盖
/// border-spacing gap**（gap 露表底层），绘制须裁剪到该层各 cell border-box
/// 区域的并集；定位区仍为层盒全矩形（background-position 锚定整组——
/// table-backgrounds-bs-rowgroup-001：top-left/bottom-right 锚点 tick 位置实证）。
/// 旧实现整盒连续绘制 → gap 露底色、行组盒高含内部 spacing 使 image 相位漂移。
/// 仅 separated 且 spacing > 0 时收集（无 gap 时 cell 区域并 = 整盒，paint 走
/// 原路径零变化）；collapse / 匿名行 retrofit 形态不收集（FIXME 深形态）。
fn collect_table_row_bg_segments(
    table_box: &mut LayoutBox,
    grid: &TableGrid,
    spacing_x: f32,
    spacing_y: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    use zero_style_system::ColorValue;

    if spacing_x <= 0.0 && spacing_y <= 0.0 {
        return;
    }
    let separated = table_box
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.border_collapse, zero_style_system::BorderCollapseValue::Separate));
    if !separated {
        return;
    }
    let has_bg = |nid: Option<NodeId>| -> bool {
        nid.and_then(|id| styles.get(&id))
            .is_some_and(|s| !matches!(s.background_color, ColorValue::Transparent) || !s.background_image.is_empty())
    };

    // 阶段一（不可变）：逐非匿名行收集 cell rects——相对行盒，及相对行组盒
    //（行盒局部坐标 + 行盒在行组内偏移；cell 在行帧内已由 position_cells 落位）。
    /// cell 区域矩形 `(x, y, w, h)`——层背景分段共用形态（相对各盒自身帧）。
    type CellSegRect = (f32, f32, f32, f32);
    let mut rg_segs: HashMap<usize, Vec<CellSegRect>> = HashMap::new();
    let mut row_segs: Vec<(usize, usize, Vec<CellSegRect>)> = Vec::new();
    for (row_idx, row) in grid.rows.iter().enumerate() {
        if row.is_anonymous || row.row_group_index.is_none() {
            continue;
        }
        if grid.collapsed_rows.get(row_idx).copied().unwrap_or(false) {
            continue;
        }
        let Some(rg_idx) = row.row_group_index else { continue };
        let Some(rb) = get_row_box(table_box, row) else {
            continue;
        };
        let mut row_rects: Vec<(f32, f32, f32, f32)> = Vec::new();
        for cell in &row.cells {
            // R5168：匿名占位 entry 无盒（child_index = usize::MAX）
            if cell.child_index == usize::MAX {
                continue;
            }
            let Some(cb) = get_cell_box(rb, cell) else { continue };
            row_rects.push((cb.x, cb.y, cb.width, cb.height));
        }
        if row_rects.is_empty() {
            continue;
        }
        if has_bg(rb.node_id) {
            row_segs.push((rg_idx, row.child_index, row_rects.clone()));
        }
        let rg_has_bg = has_bg(table_box.children.get(rg_idx).and_then(|rg| rg.node_id));
        if rg_has_bg {
            rg_segs
                .entry(rg_idx)
                .or_default()
                .extend(row_rects.iter().map(|&(x, y, w, h)| (rb.x + x, rb.y + y, w, h)));
        }
    }

    // 阶段二（可变）：按盒写回
    for (rg_idx, segs) in rg_segs {
        if let Some(rg) = table_box.children.get_mut(rg_idx) {
            rg.bg_cell_segments = segs;
        }
    }
    for (rg_idx, row_child_idx, segs) in row_segs {
        if let Some(rg) = table_box.children.get_mut(rg_idx) {
            if let Some(rb) = rg.children.get_mut(row_child_idx) {
                rb.bg_cell_segments = segs;
            }
        }
    }
}

/// Auto table layout：根据单元格内容计算每列的宽度。
///
/// 算法：
/// 1. 扫描所有单元格，记录每列的最大内容宽度
/// 2. 如果所有列宽之和小于容器宽度，按比例分配剩余空间
/// 3. 如果所有列宽之和大于容器宽度，保持内容宽度不变
///
/// R4227：带 §9.5 宽度约束的列宽计算——约束在 §17.5.2.2 全部分配（含 R584 min-width
/// 放大）之后统一应用：列宽总和超约束时按比例收缩（显式 width 列同样让步）。
fn compute_column_widths_inner(
    table_box: &LayoutBox,
    grid: &TableGrid,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    width_constraint: Option<f32>,
    // 刀⑬：表自身 CB content 宽（stretch() width 槽 % 内参 definiteness 门）。
    cb_content_w: Option<f32>,
) -> (Vec<f32>, bool, bool) {
    let available_width = table_box.content_width;
    let col_count = grid.col_count;

    if col_count == 0 {
        return (Vec::new(), false, false);
    }

    // border-collapse 模式标志（cell-width-as-content 与 fixed 空列裁剪共用）。
    let is_collapsed_border = table_box
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.border_collapse, zero_style_system::BorderCollapseValue::Collapse));
    // R5285：winner-center 列槽门（行局部格线胜者模型；三臂 + Pass 1/2 配对 +
    // 无 cell 槽位兜底共用，避免重复 env 直读）。
    let winner_center_col = is_collapsed_border && collapse_winner_center_table(table_box);
    // R4243（CSS2 §17.5.2 + §17.6.1）：列可用宽 = 表盒 content 宽 − border-spacing。
    // separated 模式下水平 spacing 出现在相邻列之间 + 表四缘（n+1 个间隙）；
    // collapse 模式 spacing 无效。separated-border-model-003b：table width:500px
    // （§17.5.2 border-edge，converter 已扣 pb → content 400）− 2×50 spacing = 列轨 300，
    // td content 200。spacing 0（collapse / 未声明）时与旧值一致（零回归面）。
    let table_style = table_box.node_id.and_then(|id| styles.get(&id));
    let spacing_x = table_style.map(get_border_spacing).map(|(sx, _)| sx).unwrap_or(0.0);
    let separated_spacing =
        table_style.is_some_and(|s| matches!(s.border_collapse, zero_style_system::BorderCollapseValue::Separate));
    let col_available = if separated_spacing {
        (available_width - spacing_x * (col_count + 1) as f32).max(0.0)
    } else {
        available_width
    };
    // R4479：vertical 表列宽测量深度 thread——cell intrinsic 的 IFC wrap 深度 = 列宽
    // 槽位（target_inline/列数），helper 与口径见 table_types::vertical_table_slot_depth。
    let viv_slot_depth: Option<f32> =
        vertical_table_slot_depth(table_box, styles, col_count, spacing_x, separated_spacing);
    // 收集每列的最大宽度（两遍算法）
    // CSS Tables §17.5.2.2：列宽首先由非跨列单元格决定（含显式 width），
    // 跨列单元格只把宽度分配给尚未被非跨列单元格约束的列，
    // 这样显式列宽不会被跨列单元格的长内容撑开。
    let mut col_max_widths = vec![0.0f32; col_count];
    // R364：记录哪些列含「显式 width 属性」单元格（值非 auto，含 0/2px 等小于 min-content 的值）。
    // 扩展填满容器时这些列冻结（不吸收剩余空间），仅 auto 列吸收——chromium auto 表行为
    //（table-cell-width-0：width:0/2px/20px 列保持其宽，width:auto 的 .normal 列填满剩余）。
    let mut col_explicit = vec![false; col_count];
    // R5466 片 2：列冻结下限快照——显式贡献进入 col_max_widths 后，同列其他 auto cell
    // 仍可能把列撑到更高（R364b 片 1 口径 w = max(specified, min-content floor)）；
    // R4298 超宽压缩按此下限冻结显式列（chrome：列下限 = max(specified, min-content)，
    // 赤字由 slack 列吸收；vrl-007 ref 臂探针 57.75/388.5/57.75 实证）。
    let mut col_frozen_floor = vec![0.0f32; col_count];

    // R1718：`<col>`/`<colgroup>` width 属性 → 列宽 floor + col_explicit（≡ 显式 cell width
    // 语义，CSS Tables §4：col width 行为同该列每格显式 width）。col 无 box，须在 grid 直接读
    // DOM 属性（compute_column_widths 此前仅读 cell width，col width 被忽略）。auto 扩展期
    // 这些列冻结（同 R364 cell-explicit），仅 auto 列吸收剩余空间。
    // R5434：col 元素指定宽快照（Pass 1 cell 贡献钳臂用；Pass 0 各分支同步记录）。
    let mut col_elem_spec = vec![None; col_count];
    for (i, w) in crate::table_grid::collect_col_widths(table_box, col_count, styles, doc, col_available)
        .iter()
        .enumerate()
    {
        if let Some(px) = w {
            col_max_widths[i] = col_max_widths[i].max(*px);
            col_explicit[i] = true;
            col_elem_spec[i] = Some(*px);
            col_frozen_floor[i] = col_frozen_floor[i].max(*px);
        }
    }

    // 辅助闭包：计算单元格对其所在列的宽度贡献
    let cell_used_width = |cell_box: &LayoutBox| -> (f32, bool, Option<f32>) {
        let cell_style = cell_box.node_id.and_then(|id| styles.get(&id));
        let cell_style_width = cell_style.map(|s| s.width.clone());
        // 刀⑬（css-sizing-4 §funcdef-width-stretch + css-tables-3 §computing-cell-measures）：
        // cell 无 margin 适用 → border box = arg 直取；折算 R5447 content 口径 spec
        //（frame 由下方显式宽臂加回）。% 内参本刀不接（resolve_cell_stretch_px None 门）；
        // typed width 槽不动（刀⑫ 级联早声明 fallback 不复活口径）。
        let cell_stretch_spec = if crate::engine::stretch_func::stretch_func_enabled() {
            cell_style
                .as_ref()
                .and_then(|s| s.stretch_size_slots.as_ref())
                .and_then(|slots| slots.width.as_deref())
                .and_then(crate::engine::stretch_func::resolve_cell_stretch_px)
        } else {
            None
        }
        .map(|bb| {
            let frame = cell_box.padding_left + cell_box.padding_right + cell_box.border_left + cell_box.border_right;
            (bb - frame).max(0.0)
        });
        let cell_width_px =
            cell_stretch_spec.or_else(|| cell_style.as_ref().and_then(|s| resolve_table_used_length(&s.width, s)));
        let css_width_auto = if cell_stretch_spec.is_some() {
            false
        } else {
            match (&cell_style_width, cell_width_px) {
                (Some(zero_css_parser::values::LengthValue::Auto), _) | (None, _) => true,
                (Some(zero_css_parser::values::LengthValue::Px(v)), _) => (*v as f32) < 2.0,
                (_, Some(px)) => px < 2.0,
                (Some(_), None) => false,
            }
        };
        let intrinsic = compute_cell_intrinsic_width(cell_box, styles, doc, inline_fonts, viv_slot_depth);
        // R5162：原始 specified px（无 R364b floor、无 collapse 半宽加成）——fixed 分支
        // 步骤 2 消费（内容不参与 fixed 列宽）。
        let spec_px = cell_width_px;
        // auto 宽度的单元格：列宽只取内容固有宽度（intrinsic）。
        // taffy 把单元格当 block，cell_box.width = 行/表全宽，不能作为列宽下限
        //（否则每列都撑到全宽，列总和溢出表宽）。无论 table 本身 width 是否 auto，
        // auto 单元格都不应用 cell_box.width 作为下限。
        let w = if css_width_auto || cell_box.width < 2.0 {
            // 刀k529 slice2（css-sizing-3 §5 min-content + css-tables-3 §3.4.3 列下限）：
            // taffy 退化（width:0 abspos 表把 cell 塌到 <2px）且 cell 自身指定**非 auto**
            // 宽（% 宽 spec_px None → css_width_auto false）时，列贡献取 R364b floor 趟
            //（min-content：软换行机会全取、空白间隔断链）——表 used width 不得低于
            // min-content（absolute-tables-015：td width:100% + 两 100px inline-block
            // 空白间隔，normal 趟求和 200 撑表致 span 并排假红；v1 空白恒断链在本路径
            // 与 floor 趟等价）。css_width_auto cell（width:0px 按 <2 判 auto）维持
            // normal 趟——v1 退化 auto cell 非显宽子落 95% 臂弃权后走整盒 max-content
            // 度量，与 normal 趟同域。
            // kill-switch `ZW_CELL_DEGEN_MINC=0` 回退 normal 趟。
            let contribution = if css_width_auto || std::env::var("ZW_CELL_DEGEN_MINC").as_deref() == Ok("0") {
                intrinsic
            } else {
                compute_cell_intrinsic_width_impl(cell_box, styles, doc, inline_fonts, true, viv_slot_depth)
            };
            // R4027/R4028（CSS2 §17.6.2）：collapse 模式列宽是「边框中心间距」语义——
            // auto cell 贡献 = border-box − ½(bl+br)。与 de-stretch 同一 kill-switch
            // （paint 端边框定位未跟进前，半宽列宽单独启用会错位边框带——
            // bc-visibility-001 1.10% 实证；RFC 件④落地后一起放开）。
            // R5283：winner-center 曾沿用逐 cell 自身半带（border-collapse-006 注释
            // max(75,50)=75）。
            // R5285：winner-center 改走**行局部格线胜者**模型（chromium headless 探针
            // 双形态定谳：bc-row-001 槽 [59,57,57,57,57]/表 extent 291；bc-006 槽 75、
            // div 0/25——格线胜者半宽只进「本行邻接 cell」的槽需求，非邻接行的源不进，
            // 与行侧 wh 只聚合邻接行源同构；全局 wv max 是偏差源）。cell 贡献 =
            // border-box − 整 (bl+br)（content+padding 域），半宽在 Pass 1/2 内与
            // row_local_lines 配对注入（见 R5285 row_local_lines 块）。
            if winner_center_col {
                (contribution - (cell_box.border_left + cell_box.border_right)).max(0.0)
            } else if is_collapsed_border && std::env::var("ZW_CELL_INTRINSIC_DESTRETCH").as_deref() != Ok("0") {
                (contribution - (cell_box.border_left + cell_box.border_right) / 2.0).max(0.0)
            } else {
                contribution
            }
        } else {
            // 显式 width 单元格。border-collapse 模式下 td 的 width 是 content-box，
            // 而列宽是 border 中心间距语义 → 列宽 = content + 水平 borders 的一半
            // （CSS2 §17.6.2：列宽从左 border 中心到右 border 中心）。
            // 这样 `<col width:50px>` 与 `<td style="width:40px>`（border 10px）产生
            // 相同的列宽 50，使 colspan 类用例 test/ref 一致。
            // R5285：winner-center 显式宽是 content-box，基即 explicit（半宽经
            // row_local_lines 配对注入，同 auto 臂）；非 winner-center 维持
            // + ½(bl+br)（CSS2 §17.6.2 边框中心距，`<col width:50px>` 与
            // `<td width:40px; border:10px>` 同列宽的 colspan 用例）。
            let explicit = spec_px.unwrap_or(cell_box.width);
            let base = if winner_center_col {
                explicit
            } else if is_collapsed_border {
                explicit + (cell_box.border_left + cell_box.border_right) / 2.0
            } else if spec_px.is_some() && cell_spec_frame_enabled() {
                // R5447（CSS2 §17.5.2 cell 是普通盒模型 content-box；chrome oracle
                // A/B/C/F/G 形定谳：width:100 + border:20×2 → td 外宽 140、width:60 +
                // padding:20×2 → 100，auto/fixed 同口径）：cell 指定绝对宽度是 content
                // 语义，separated 列宽（border-box 间距口径，auto 臂 intrinsic 同源
                // R2050）= width + padding + border。`ZW_CELL_SPEC_FRAME=0` 回退
                // specified 直接当列宽的旧行为。
                explicit + cell_box.padding_left + cell_box.padding_right + cell_box.border_left + cell_box.border_right
            } else {
                // % 宽等 spec_px 为 None 的回落：cell_box.width 已是 taffy 布局后的
                // border-box 口径，不再加 frame（防双重计入）。
                explicit
            };
            // R364b：显式 width 不小于单元格 min-content（CSS 表格：列宽下限 = 内容
            // min-content；width:2px 但内容 "1" 需 9.6px → 列宽 9.6，内容不溢出列）。
            // R4028：floor 用旧 95% 启发式 intrinsic（for_explicit_floor）——DOM 度量
            // 计入溢出内容 max-content 会把指定宽列撑破（c5501 族 103→147 实证）。
            let floor_intrinsic = if std::env::var("ZW_CELL_INTRINSIC_DESTRETCH").as_deref() != Ok("0") {
                compute_cell_intrinsic_width_impl(cell_box, styles, doc, inline_fonts, true, viv_slot_depth)
            } else {
                intrinsic
            };
            // R5241：floor 是 border-box 口径（含整边框）——collapse 下与 R4027/R4028
            // 的半 border 列宽（边框中心距）同源化需扣 ½(bl+br)，否则 border 大的
            // 显式宽 cell floor 反超 base，列宽回到整 border 形态，与外缘半 border
            // 加法双重计入（collapsing-border-model-007/008：td width 110 + border-left
            // 110 → 列 220+外半 55=275，chromium 165+55=220）。
            // R5285：winner-center 同 auto 臂全额扣除（content 域），半宽在注入侧配对。
            let floor_intrinsic = if winner_center_col {
                (floor_intrinsic - (cell_box.border_left + cell_box.border_right)).max(0.0)
            } else if is_collapsed_border && collapse_half_extent_enabled() {
                (floor_intrinsic - (cell_box.border_left + cell_box.border_right) / 2.0).max(0.0)
            } else {
                floor_intrinsic
            };
            base.max(floor_intrinsic)
        };
        // R583：cell min-width/max-width 约束其对列的宽度贡献（CSS Tables §17.5.3：
        // 单元格 min-width 贡献列 min-content 下限；§10 max-width 上限，min 优先于 max）。
        // empty cell + min-width:1in → 96px 列（min-width-applies-to-007）。
        // gated on Px（同 resolve_col_min/max）→ 仅影响显式声明 min/max-width 的单元格。
        // 刀⑬：cell max-width stretch 槽 cap（css-sizing-4 §funcdef-width-stretch：
        // margin 不适用 → border box = arg 直取，与列贡献 border-box 口径同域）。
        let cell_stretch_max = if crate::engine::stretch_func::stretch_func_enabled() {
            cell_style
                .as_ref()
                .and_then(|s| s.stretch_size_slots.as_ref())
                .and_then(|slots| slots.max_width.as_deref())
                .and_then(crate::engine::stretch_func::resolve_cell_stretch_px)
        } else {
            None
        };
        let cell_max = cell_stretch_max.or_else(|| {
            cell_style
                .as_ref()
                .and_then(|s| resolve_table_used_length(&s.max_width, s))
        });
        let cell_min = cell_style.and_then(|s| resolve_table_used_length(&s.min_width, s));
        let w = match cell_max {
            Some(mx) => w.min(mx),
            None => w,
        };
        let w = w.max(cell_min.unwrap_or(0.0));
        (w, css_width_auto, spec_px)
    };

    // Pass 0：`<col>`/`<colgroup>` 的显式 width 设置列宽（CSS Tables §17.5.2.1/§17.5.2.2）。
    // 对 separated 和 collapsed border model 均生效。colgroup width 作用于其覆盖
    // 的全部列（无内部 col 时）。
    let resolve_col_width = |s: &ComputedStyle| -> Option<f32> {
        // 百分比在 width:auto（shrink-to-fit）表上解析语义不明确（参照盒不定），
        // 继续跳过；真实 length 按 col/colgroup 自身 font-size 折算。
        resolve_table_used_length(&s.width, s)
    };
    // col/colgroup 的 min-width/max-width 约束列宽下限/上限（CSS Tables §17.5 + CSS §10）。
    // 仅读 Px（同 width），gated on 属性设置 → 仅影响显式声明 min/max-width 的列。
    let resolve_col_min = |s: &ComputedStyle| -> Option<f32> { resolve_table_used_length(&s.min_width, s) };
    let resolve_col_max = |s: &ComputedStyle| -> Option<f32> { resolve_table_used_length(&s.max_width, s) };
    let mut col_cursor = 0usize;
    for child in &table_box.children {
        let child_display = get_display(child, styles);
        match child_display {
            Some(DisplayValue::TableColumnGroup) => {
                let inner_cols: Vec<&LayoutBox> = child
                    .children
                    .iter()
                    .filter(|c| get_display(c, styles) == Some(DisplayValue::TableColumn))
                    .collect();
                if inner_cols.is_empty() {
                    // colgroup span 覆盖的列共用 colgroup width/min-width/max-width
                    let span = get_span(child, doc);
                    let gs = child.node_id.and_then(|id| styles.get(&id));
                    let gw = gs.and_then(resolve_col_width);
                    let gmin = gs.and_then(resolve_col_min);
                    let gmax = gs.and_then(resolve_col_max);
                    for i in 0..span {
                        let idx = col_cursor + i;
                        if idx < col_count {
                            if let Some(w) = gw {
                                col_max_widths[idx] = col_max_widths[idx].max(w);
                                col_elem_spec[idx] = Some(w);
                            }
                            if let Some(mn) = gmin {
                                col_max_widths[idx] = col_max_widths[idx].max(mn);
                            }
                            // R3830：min-width 优先于 max-width（CSS §10.4）——
                            // clamp 顺序先 max 后 min。col max-width:0 + min-width:100
                            // → col = 100（col-definite-max-size-001 表 2，chromium
                            // 451px 宽表；旧 min(mx) 后置致 0）。
                            if let Some(mx) = gmax {
                                col_max_widths[idx] = col_max_widths[idx].min(mx).max(gmin.unwrap_or(0.0));
                            }
                        }
                    }
                    col_cursor += span;
                } else {
                    for col_child in inner_cols {
                        let span = get_span(col_child, doc);
                        let cs = col_child.node_id.and_then(|id| styles.get(&id));
                        let cw = cs.and_then(resolve_col_width);
                        let cmin = cs.and_then(resolve_col_min);
                        let cmax = cs.and_then(resolve_col_max);
                        for i in 0..span {
                            let idx = col_cursor + i;
                            if idx < col_count {
                                if let Some(w) = cw {
                                    col_max_widths[idx] = col_max_widths[idx].max(w);
                                    col_elem_spec[idx] = Some(w);
                                }
                                if let Some(mn) = cmin {
                                    col_max_widths[idx] = col_max_widths[idx].max(mn);
                                }
                                // R3830：min-width 优先于 max-width（CSS §10.4，同上）。
                                if let Some(mx) = cmax {
                                    col_max_widths[idx] = col_max_widths[idx].min(mx).max(cmin.unwrap_or(0.0));
                                }
                            }
                        }
                        col_cursor += span;
                    }
                }
            }
            Some(DisplayValue::TableColumn) => {
                let span = get_span(child, doc);
                let cs = child.node_id.and_then(|id| styles.get(&id));
                let cw = cs.and_then(resolve_col_width);
                let cmin = cs.and_then(resolve_col_min);
                let cmax = cs.and_then(resolve_col_max);
                for i in 0..span {
                    let idx = col_cursor + i;
                    if idx < col_count {
                        if let Some(w) = cw {
                            col_max_widths[idx] = col_max_widths[idx].max(w);
                            col_elem_spec[idx] = Some(w);
                        }
                        if let Some(mn) = cmin {
                            col_max_widths[idx] = col_max_widths[idx].max(mn);
                        }
                        // R3830：min-width 优先于 max-width（CSS §10.4，同上）。
                        if let Some(mx) = cmax {
                            col_max_widths[idx] = col_max_widths[idx].min(mx).max(cmin.unwrap_or(0.0));
                        }
                    }
                }
                col_cursor += span;
            }
            _ => {}
        }
    }

    // R3810：collapse 模式下列左右缘 col/colgroup 边框半宽计入列宽（CSS2 §17.5.2.1
    // 列宽从左 border 中心到右 border 中心；§17.6.2.1 col 边框参与列缘冲突）。
    // border-*-width-applies-to-005/006：空 cell（auto 宽 0）+ colgroup border-left
    // 1in → 列 0 宽 = 右半 48，表宽 = 外半 48 + 48 = 96（chromium CDP 实证）。
    let col_border_halves = crate::table_borders::col_border_width_halves(table_box, grid, styles, doc);
    // R5282：winner-center 下 col 边框改经 collapse_boundary_winners 进格线胜者
    // （半宽随相邻槽注入），不再直接 max 进列槽。
    if let Some(ref halves) = col_border_halves {
        if !winner_center_col {
            for (i, (lh, rh)) in halves.iter().enumerate() {
                if i < col_count {
                    col_max_widths[i] = col_max_widths[i].max(lh + rh);
                }
            }
        }
    }

    // R5285：winner-center 行局部格线胜者（chromium 列宽模型，headless 探针双形态
    // 定谳：bc-row-001 形态槽 [59,57,57,57,57]/extent 291；bc-006 形态槽 75/div
    // 0/25）。`row_local_lines[r][k]` = 行 r 视角下垂直格线 k 的胜者宽：非 cell 源
    // （表周界、col/colgroup 线——全行共享）打底，行/行组左右缘只进本行（首末行，
    // 镜像 collapse_boundary_winners 周界臂），cell 自身 L/R 逐行 max。与行侧 wh
    // 只聚合邻接行源同构——全局 wv 的跨行 max（006 行 1 左 150 吃进行 2 右 100 的
    // 需求 → 125）是该口径的偏差源；行局部后 006 = max(75+0+0, 0+0+50) = 75 与
    // bc-row-001 内线胜者（邻行同源）两形态同时成立。
    let winner_center_base_line = if winner_center_col {
        let mut base = vec![0.0f32; col_count + 1];
        base[0] = table_box.border_left;
        base[col_count] = table_box.border_right;
        if let Some(lines) = crate::table_borders::col_border_line_widths(table_box, grid, styles, doc) {
            for (k, w) in lines.into_iter().enumerate().take(col_count + 1) {
                base[k] = base[k].max(w);
            }
        }
        Some(base)
    } else {
        None
    };
    let row_local_lines: Vec<Vec<f32>> = match winner_center_base_line.as_ref() {
        None => Vec::new(),
        Some(base) => {
            let rows = grid.rows.len();
            let rg_side = |row_idx: usize, side: u8| -> f32 {
                crate::table_borders::get_row_group_border_info(table_box, grid, row_idx, styles, side)
                    .map(|(w, _s, _c)| w)
                    .unwrap_or(0.0)
            };
            grid.rows
                .iter()
                .enumerate()
                .map(|(row_idx, row)| {
                    let mut local = base.clone();
                    if row_idx == 0 {
                        local[0] = local[0]
                            .max(collapse_row_side_used_width(table_box, grid, styles, 0, 3))
                            .max(rg_side(0, 3));
                        local[col_count] = local[col_count]
                            .max(collapse_row_side_used_width(table_box, grid, styles, 0, 1))
                            .max(rg_side(0, 1));
                    }
                    if row_idx + 1 == rows {
                        local[0] = local[0]
                            .max(collapse_row_side_used_width(table_box, grid, styles, row_idx, 3))
                            .max(rg_side(row_idx, 3));
                        local[col_count] = local[col_count]
                            .max(collapse_row_side_used_width(table_box, grid, styles, row_idx, 1))
                            .max(rg_side(row_idx, 1));
                    }
                    if let Some(row_box) = get_row_box(table_box, row) {
                        for cell in &row.cells {
                            if cell.child_index == usize::MAX {
                                continue;
                            }
                            let Some(cb) = get_cell_box(row_box, cell) else {
                                continue;
                            };
                            if cell.col_start < col_count {
                                local[cell.col_start] = local[cell.col_start].max(cb.border_left);
                            }
                            let end = cell.col_end.min(col_count);
                            if end > cell.col_start {
                                local[end] = local[end].max(cb.border_right);
                            }
                        }
                    }
                    local
                })
                .collect()
        }
    };

    // Pass 1：非跨列单元格设置列宽
    let is_fixed_layout = table_style
        .as_ref()
        .is_some_and(|s| matches!(s.table_layout, zero_style_system::TableLayoutValue::Fixed));
    // R5162：fixed 布局 specified 宽快照——下方 Pass 1/2 会把内容固有宽 `.max()` 进
    // col_max_widths，fixed 分支（CSS 2.2 §17.5.2.1 内容不参与列宽）需要未污染的
    // col 元素/colgroup specified 宽。快照含 R3810 col 边框半宽（collapse 语义保留）。
    let fixed_spec_cols: Vec<f32> = if is_fixed_layout {
        col_max_widths.clone()
    } else {
        Vec::new()
    };
    // R5162：显式 width 单元格的原始 specified px（无 R364b 内容 floor）——fixed 分支
    // 步骤 2 用（fixed 布局内容不 dilate 列宽，floor 的 min-content 属内容域）。
    // R5447：存入时加水平 frame（content-box specified → 列 border-box 口径，chrome
    // oracle H 形实证：fixed + 表宽 400 + td width:100 + border:20×2 → 列 140、auto 列
    // 均分 260）；`ZW_CELL_SPEC_FRAME=0` 回退原始 px。
    let mut col_cell_spec = vec![None; col_count];
    // R5285：winner-center 配对写入过的槽位（content 与本行 local 半宽已配对）——
    // 无 cell 槽位（纯 col 宽/空列）在 Pass 2 后做全局线源半宽加法兜底。
    let mut paired_slots = vec![false; col_count];
    // R5434（CSS2 §17.5.2.1 auto layout 列宽；chrome oracle 三探针定谳）：col 元素指定宽
    // 是列的 **used width**——auto cell 可断行内容贡献不越过 col 宽（col width:80 +
    // max-content 430 → 列 80 内容换行；chrome p2 实证），min-content floor 仍由内容
    // 撑起（col 2px + "xx" → 列 = 词宽；col 80 + 不可断长词 → 列 = 全词宽）。floor 用
    // R5036 `block_min_content_width` 真 min-content（词级软换行全用）。仅 cell 自身
    // width:auto 入臂——cell 显式宽与 col 宽同为作者 floor，大者
    // 胜（chrome p3 形）；winner-center（R5285 格线胜者配对域）与 anon cell（anon_max_
    // width 无盒测量）不入臂。旧径 cell max-content 直接 max 进槽（col 宽仅 floor）→
    // 列被内容撑破（vertical-align-baseline-003 ref 侧：col 80 → 430 单行）。
    // kill-switch `ZW_TABLE_COL_USED_WIDTH=0`。
    static COL_USED_WIDTH_ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_COL_USED_WIDTH").as_deref() != Ok("0"));
    // R5435 slice 1（§17.5.2.1 列宽随动行高的组成步骤）：R5434 钳臂把 col 指定宽列的
    // 贡献收到 used width 后，cell content 仍是钳前宽度的 taffy 布局（行高＝单行度量）
    // ——须触发 R4298 remeasure 链按列宽重排增高（vertical-align-baseline-003 ref 侧：
    // 列 80 内容 12 行而行高塌 20）。kill-switch `ZW_TABLE_COL_SPEC_REMEASURE=0`
    // （回退 R5434 提交态：列宽钳、行高不随动）。
    static COL_SPEC_REMEASURE_ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_COL_SPEC_REMEASURE").as_deref() != Ok("0"));
    let mut col_spec_clamped = false;
    for (row_idx, row) in grid.rows.iter().enumerate() {
        let Some(row_box) = get_row_box(table_box, row) else {
            continue;
        };
        for cell in &row.cells {
            if cell.colspan != 1 {
                continue;
            }
            // R5168：匿名 cell 占位 entry（无盒）——列宽取 run 文本 max-content 宽
            //（build_row 经 fragment_inline_max_width 预量，§17.2.1 匿名 cell 内容
            // 参与列尺寸）。
            if cell.child_index == usize::MAX {
                if cell.col_start < col_count && !grid.collapsed_cols.get(cell.col_start).copied().unwrap_or(false) {
                    if winner_center_col {
                        let local = &row_local_lines[row_idx];
                        let k = cell.col_start;
                        col_max_widths[k] =
                            col_max_widths[k].max(local[k] / 2.0 + cell.anon_max_width + local[k + 1] / 2.0);
                        paired_slots[k] = true;
                    } else {
                        col_max_widths[cell.col_start] = col_max_widths[cell.col_start].max(cell.anon_max_width);
                    }
                }
                continue;
            }
            let Some(cell_box) = get_cell_box(row_box, cell) else {
                continue;
            };
            if cell.col_start >= col_count || grid.collapsed_cols.get(cell.col_start).copied().unwrap_or(false) {
                continue;
            }
            // R5169：合成匿名 cell **空盒**（shape A：裸 inline 经 R2160 跳过无子盒，
            // node_id 借宿主行）——cell_used_width 测空盒 ≈0，列宽照走 run 文本
            // max-content（anon_max_width，与 usize::MAX 占位 entry 同源）；含子盒的
            // 合成 cell（shape B）维持盒测量不变。
            if cell_box.is_anon_table_cell && cell_box.children.is_empty() {
                if winner_center_col {
                    let local = &row_local_lines[row_idx];
                    let k = cell.col_start;
                    col_max_widths[k] =
                        col_max_widths[k].max(local[k] / 2.0 + cell.anon_max_width + local[k + 1] / 2.0);
                    paired_slots[k] = true;
                } else {
                    col_max_widths[cell.col_start] = col_max_widths[cell.col_start].max(cell.anon_max_width);
                }
                continue;
            }
            let (w, css_width_auto, cell_spec_px) = cell_used_width(cell_box);
            // R5434：col 元素指定宽列的 auto cell 贡献钳到 used width（floor = R364b
            // for_explicit_floor 启发式；详见上方 kill-switch 注）。collapse 非
            // winner-center 的 floor 同 R5241 扣半边框（边框中心距口径）。
            let w = if *COL_USED_WIDTH_ON
                && css_width_auto
                && !winner_center_col
                && let Some(Some(spec)) = col_elem_spec.get(cell.col_start).copied()
                && w > spec
            {
                // floor = R5036 真 min-content（词级软换行全用；for_explicit_floor 的
                // 95% 启发式是 max-content 域度量，非 min-content，钳臂不可用）。
                let mut floor = crate::intrinsic_sizing::block_min_content_width(cell_box, doc, styles);
                if is_collapsed_border && collapse_half_extent_enabled() {
                    floor = (floor - (cell_box.border_left + cell_box.border_right) / 2.0).max(0.0);
                }
                // cell min-width 已折进 w（cell_used_width 出口），钳臂不得倒扣——
                // 按 R364 显式宽同口径转列贡献（collapse 边框中心距 + ½(bl+br)；
                // CSS Tables §17.5.3：cell min-width 是列 min-content 下限）。
                if let Some(mn) = cell_box
                    .node_id
                    .and_then(|id| styles.get(&id))
                    .and_then(|s| resolve_table_used_length(&s.min_width, s))
                {
                    let mn_col = if is_collapsed_border && collapse_half_extent_enabled() {
                        mn + (cell_box.border_left + cell_box.border_right) / 2.0
                    } else {
                        mn
                    };
                    floor = floor.max(mn_col);
                }
                let clamped = w.min(spec.max(floor));
                if *COL_SPEC_REMEASURE_ON && clamped < w {
                    col_spec_clamped = true;
                }
                clamped
            } else {
                w
            };
            // R5285：winner-center 槽需求 = local[k]/2 + content + local[k+1]/2
            //（行局部格线胜者与 content 同行配对后 max，chromium 探针定谳模型）。
            if winner_center_col {
                let local = &row_local_lines[row_idx];
                let k = cell.col_start;
                col_max_widths[k] = col_max_widths[k].max(local[k] / 2.0 + w + local[k + 1] / 2.0);
                paired_slots[k] = true;
            } else {
                col_max_widths[cell.col_start] = col_max_widths[cell.col_start].max(w);
            }
            if let Some(px) = cell_spec_px {
                // R5447：fixed 分支列宽是 border-box 口径——content-box specified 加
                // 水平 frame（chrome oracle H 形；`ZW_CELL_SPEC_FRAME=0` 回退原始 px）。
                col_cell_spec[cell.col_start] = if cell_spec_frame_enabled() {
                    Some(
                        px + cell_box.padding_left
                            + cell_box.padding_right
                            + cell_box.border_left
                            + cell_box.border_right,
                    )
                } else {
                    Some(px)
                };
            }
            // R364：记录该列是否有显式 width 属性（用于扩展填满时冻结）。
            if cell_box
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| !matches!(s.width, zero_css_parser::values::LengthValue::Auto))
            {
                col_explicit[cell.col_start] = true;
                // R5466 片 2：冻结下限 = 显式 cell 的 used 贡献 w（含 R364b 片 1 floor、
                // R5447 frame 口径），同列后续显式贡献取 max。
                col_frozen_floor[cell.col_start] = col_frozen_floor[cell.col_start].max(w);
            }
        }
    }

    // Pass 2：跨列单元格把宽度分配给 span 内**未被 Pass 1 约束**的非折叠列
    for (row_idx, row) in grid.rows.iter().enumerate() {
        let Some(row_box) = get_row_box(table_box, row) else {
            continue;
        };
        for cell in &row.cells {
            if cell.colspan <= 1 {
                continue;
            }
            let Some(cell_box) = get_cell_box(row_box, cell) else {
                continue;
            };
            let (w, _, _) = cell_used_width(cell_box);
            // R5285：winner-center 跨列单元横跨内部格线（整宽归 span）+ 两端线半宽
            //（各入跨的两端槽）——content 域 w 折入后按既有 per_col 逻辑分摊。
            let w = if winner_center_col && cell.col_start < col_count {
                let local = &row_local_lines[row_idx];
                let s = cell.col_start;
                let e = cell.col_end.min(col_count);
                w + local[s] / 2.0 + local[e] / 2.0 + local[s + 1..e].iter().sum::<f32>()
            } else {
                w
            };
            // span 内被 Pass 1 约束的列数（这些列已有显式/固有宽度，不被撑开）
            let constrained_in_span = (cell.col_start..cell.col_end.min(col_count))
                .filter(|&c| grid.collapsed_cols.get(c).copied().unwrap_or(false) || col_max_widths[c] > 0.0)
                .count();
            let unconstrained_in_span =
                (cell.col_end.min(col_count).saturating_sub(cell.col_start)).saturating_sub(constrained_in_span);
            if unconstrained_in_span == 0 {
                continue;
            }
            let per_col = w / unconstrained_in_span as f32;
            for (i, col_w) in col_max_widths
                .iter_mut()
                .enumerate()
                .take(cell.col_end.min(col_count))
                .skip(cell.col_start)
            {
                if !grid.collapsed_cols.get(i).copied().unwrap_or(false) && *col_w <= 0.0 {
                    *col_w = (*col_w).max(per_col);
                }
            }
        }
    }

    // R5285：winner-center 配对注入在 Pass 1/2 内完成（替换 R5283 的 col 线源全局
    // 注入 + 逐 cell 自身半带口径，见 row_local_lines 块注）。此处仅兜底**无 cell
    // 槽位**（纯 col 显式宽/空列/折叠列）的全局线源半宽——R3810（col 边框半宽计入
    // 列缘）与 R5283 加法语义在该槽位类的等价承载；有 cell 槽位已含 local ≥ base
    // 的配对值，不再加（防双重计入）。
    if winner_center_col {
        let base = winner_center_base_line
            .as_ref()
            .expect("winner-center base line with row_local_lines");
        for (k, paired) in paired_slots.iter().enumerate() {
            if !paired && k < col_count {
                col_max_widths[k] += base[k] / 2.0 + base[k + 1] / 2.0;
            }
        }
    }

    // 刀⑬（css-sizing-4 §funcdef-width-stretch）：表自身 stretch() width 槽内参
    // 定值时视同明确宽——拟合 content 宽已由刀⑫ pass 写进 taffy（col_available 即
    // 拟合值），扩展/压缩臂按既有机制消费。% 内参须 CB 定值（helper None 门）；
    // typed 槽不动（级联早声明 fallback 不复活）。
    let table_stretch_bb_w = table_style.as_ref().and_then(|s| {
        if crate::engine::stretch_func::stretch_func_enabled() {
            let frame_w =
                table_box.padding_left + table_box.padding_right + table_box.border_left + table_box.border_right;
            crate::engine::stretch_func::resolve_table_stretch_width(s, cb_content_w, frame_w)
        } else {
            None
        }
    });
    let has_explicit_width = table_stretch_bb_w.is_some()
        || table_style.as_ref().is_some_and(|s| {
            use zero_css_parser::values::LengthValue;
            !matches!(s.width, LengthValue::Auto)
        });
    // CSS Tables §17.5.2.1：table-layout:fixed 时表格宽度由 width 属性决定，列宽来自
    // <col>/首行而非内容。若内容列宽和 > 显式 width，应收缩列到 width（内容溢出 cell，
    // 由 cell 的 overflow 裁剪），而非让内容撑宽表格（当前 bug：fixed 表渲染成内容宽）。
    // R4243：约束基准 = col_available（§17.5.2 表 width 为 border-edge 语义 + §17.6.1
    // spacing 扣除后的列可用宽）。Px 表经 converter（border-edge → content）后
    // available_width 已扣 pb；三臂统一 − spacing。spacing 0 时与旧值一致（R4238/R4239
    // driving 用例无 spacing，零变化）。
    let fixed_explicit_px = if is_fixed_layout {
        table_style.as_ref().and_then(|s| {
            use zero_css_parser::values::LengthValue;
            match &s.width {
                LengthValue::Px(_) | LengthValue::Percentage(_) | LengthValue::Stretch => Some(col_available),
                _ => None,
            }
        })
    } else {
        None
    };

    // CSS Tables §17.5.2.1 fixed 布局空列裁剪：table-layout:fixed 时，无任何单元格
    // 跨越的列不参与渲染（chromium 行为：colspan 用例收缩到 cell extent）。
    // auto 布局保留空列（col-definite-size 等用例保留 `<col>` 定义的空列宽度）。
    // 仅 fixed 布局裁剪 → 爆炸半径限于 colspan 类用例（auto 用例不受影响）。
    if is_fixed_layout {
        let mut cols_with_cells = vec![false; col_count];
        for row in &grid.rows {
            for cell in &row.cells {
                for slot in cols_with_cells
                    .iter_mut()
                    .take(cell.col_end.min(col_count))
                    .skip(cell.col_start)
                {
                    *slot = true;
                }
            }
        }
        for (i, w) in col_max_widths.iter_mut().enumerate() {
            if !cols_with_cells[i] {
                *w = 0.0;
            }
        }
    }

    // R5162（CSS 2.2 §17.5.2.1）：table-layout:fixed + 显式表宽——列宽只来自 col 元素/
    // 显式宽单元格的 specified width（步骤 1-2），剩余表宽由 auto 列**均分**（步骤 3
    // 「equally divide」），单元格内容不参与列宽（内容溢出由 cell overflow 呈现）。
    // 旧路径把内容固有宽混进列宽后再按 fixed_capped 比例收缩：空 cell 的 strut 残留
    // min-content 与内容宽一起把 specified 列摊薄（contain-paint-cell-001：col 4ch=200
    // 的三列表 [0,200,0] 变 [21.43,157.14,21.43]——[60,440,60] 按比例压到 200）。
    // specified 列和超表宽时保持 specified（css-tables-3 §3.4.3 CAP：表用宽 = max(W, 列和)，
    // 表盒随后按列和加宽）。仅覆盖显式表宽；auto 宽 fixed 表维持旧路径（css-tables-3
    // 的 CAP/MIN 交互未案驱动）。
    // col_available > 0 门：converter 把 CSS display:table 的 specified width 按
    // border-edge 语义扣 pb（R4243 口径，对 HTML `<table>` 正确），而 CSS 表盒
    // width 为 content-edge（padding-applies-to-013a：width:50 + padding:25 chromium
    // content=50）→ ZW 侧 col_available 退化为 0，均分无意义且 0 宽列比旧 strut 路径
    // 更差（013a 0.625%→1.04% 实证）——该角回落 legacy，根因在 converter 表宽语义
    // （FIXME：display:table 与 `<table>` 双语义分叉，案驱动另案）。
    // kill-switch `ZW_TABLE_FIXED_DIST=0`。
    static FIXED_DIST_ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_FIXED_DIST").as_deref() != Ok("0"));
    if is_fixed_layout && fixed_explicit_px.is_some() && col_available > 0.0 && *FIXED_DIST_ON {
        // ① specified 列取未污染宽（col 元素快照优先，显式宽单元格取原始 specified）；
        // auto 列内容贡献清零（fixed 不看内容）
        for (i, w) in col_max_widths.iter_mut().enumerate() {
            if !col_explicit[i] {
                *w = 0.0;
                continue;
            }
            *w = if fixed_spec_cols.get(i).is_some_and(|&v| v > 0.0) {
                fixed_spec_cols[i]
            } else {
                col_cell_spec[i].unwrap_or(*w)
            };
        }
        let is_live = |i: usize| !grid.collapsed_cols.get(i).copied().unwrap_or(false);
        let sum_specified: f32 = (0..col_count)
            .filter(|&i| col_explicit[i] && is_live(i))
            .map(|i| col_max_widths[i])
            .sum();
        let auto_cols: Vec<usize> = (0..col_count).filter(|&i| !col_explicit[i] && is_live(i)).collect();
        let remaining = col_available - sum_specified;
        if !auto_cols.is_empty() {
            if remaining > 0.0 {
                let per = remaining / auto_cols.len() as f32;
                for &i in &auto_cols {
                    col_max_widths[i] = per;
                }
            }
        } else if remaining > 0.0 {
            // 无 auto 列：剩余表宽均分给 specified 列（CSS 2.2 §17.5.2.1「the extra
            // width should be distributed over the columns」——separated-border-model-003b：
            // 单 td 100 的 500 表 spacing 50 → td 300，chromium 实证；旧路径经
            // expansion 比例放大偶然达标）。
            let per = remaining / (0..col_count).filter(|&i| col_explicit[i] && is_live(i)).count() as f32;
            for i in 0..col_count {
                if col_explicit[i] && is_live(i) {
                    col_max_widths[i] += per;
                }
            }
        }
        // ② 折叠列宽度为 0（与下方 auto 路径 §4.1 同口径）
        for (i, w) in col_max_widths.iter_mut().enumerate() {
            if !is_live(i) {
                *w = 0.0;
            }
        }
        // R5282：fixed 分布不补注胜者半宽——specified 分布值本身就是格线距（_extent
        // 口径），周界胜者外半在盒装配（apply_table_size_constraints）时加在 extent
        // 之外（chromium 实证：fixed;width:96 + colgroup border-right:20 → 盒 106 =
        // 96 + 10，格线 0/48/96，格线距仍 48/48；空 cell 探针盒 144 = 96 + 48 同构）。
        return (col_max_widths, false, col_spec_clamped);
    }

    // 计算总宽度
    let total_width: f32 = col_max_widths.iter().sum();

    // table-layout:fixed + 显式 width：内容列宽和超出 width 时按比例收缩到 width
    //（CSS Tables §17.5.2.1：fixed 布局列宽不由内容决定；内容溢出由 cell overflow 处理）。
    let mut fixed_capped = false;
    if let Some(ew) = fixed_explicit_px
        && ew > 0.0
        && total_width > ew
    {
        let ratio = ew / total_width;
        for w in &mut col_max_widths {
            *w *= ratio;
        }
        fixed_capped = true;
    }

    // CSS 表格收缩适应（shrink-to-fit）：
    // 表格仅在 width 为明确值（Px/% 等）时扩展填满容器。
    // width:auto 的表格（无论 table-layout 是否 fixed）都应收缩到列宽之和，
    // 而非填满容器——CSS Tables §17.5.2.1：fixed 布局下表格宽度 = max(width 属性, 列宽之和)，
    // width:auto 即取列宽之和。table-layout:fixed 仅决定列宽来源（<col>/首行），
    // 不意味着填满容器。（e）扩展条件已从 `has_explicit_width || is_fixed_layout`
    // 收紧为 `has_explicit_width`——fixed 空列裁剪保证 colspan 等用例 test==ref。
    // 仅当 fixed 布局被上面收缩到 width（fixed_capped）时跳过填满扩展——否则会把
    // 收缩后的列再撑回内容宽；未收缩的 fixed 表（内容 fits width）仍正常扩展填满。

    // R4298（CSS2 §17.5.2）：列宽总和超出列可用宽时**按比例压缩**——表格指定宽/包含块
    // 约束优先于内容 max-content（§17.5.2「the table may not be wider than its containing
    // block」收缩语义；fixed 布局已有上方 fixed_capped 收缩臂，auto 布局此前缺失 →
    // 表格溢出包含块：multicol-basic ref 页 width:360 表实测 840（3×280）实证）。
    // 比例压缩、无 per-column min-content floor——列宽本身已是测量端换行后的内容宽，
    // 不可断行内容（长词）由 cell overflow 呈现（与 fixed_capped 臂同口径）。
    // kill-switch `ZW_TABLE_AUTO_SHRINK=0`（LazyLock 构造期单读，R3858 教训）。
    // R4227 的 BFC 避让约束臂（width_constraint）语义相同，保持其独立（约束值不同源）。
    static AUTO_SHRINK_ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_AUTO_SHRINK").as_deref() != Ok("0"));
    // R4298 收窄：仅**显式 width 且非浮动**表参与压缩——①auto/匿名表（taffy shrink-to-fit
    // 已定宽）的列总和超 available 常伴随 cell content 未完整重排的残差
    // （table-anonymous-objects 簇 1.6% ×70 实证），待 cell 重排机制完备后再放开；
    // ②float 表按 §10.3.5 shrink-to-fit 可宽于指定宽（floated-table-wider-than-specified
    // 0→5.22 实证），不压缩。
    let table_is_floated = table_style.is_some_and(|s| !matches!(s.float, FloatValue::None));
    let shrink_eligible = has_explicit_width && !table_is_floated;
    // R5466 片 2：压缩冻结臂——赤字按各列 slack（当前 − 冻结下限）比例分摊，显式列
    // （col 元素/显式 cell）不摊薄到下限之下（css-tables-3 §3.4.3：列下限 = max(
    // specified, min-content)；与下方 R364 扩展臂对称——扩展填满时显式列冻结，超宽
    // 压缩同样不该被摊薄；vrl-007 ref 臂 67.92/1931/67.92 → 侧列冻 67.92、data 列
    // 吸收赤字，chrome 探针 57.75/388.5/57.75 同构实证）。floor 和已超 available 或
    // 赤字 ≥ 总 slack（无 slack 可摊）时回退整行比例压缩旧径（CAP 溢出域）。
    // kill-switch `ZW_TABLE_SHRINK_FREEZE=0` 回退纯比例压缩。
    static SHRINK_FREEZE_ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_SHRINK_FREEZE").as_deref() != Ok("0"));
    let mut auto_shrunk = false;
    if !fixed_capped && shrink_eligible && *AUTO_SHRINK_ON {
        let total: f32 = col_max_widths.iter().sum();
        // col_available < 1 为上游 sizing 退化（contain:inline-size + width:fit-content 表
        // taffy content_width=0，contain-inline-size-table 实证）——压缩到 ~0 违背 CSS 意图
        // （该表经「列和 = 表宽」shrink-to-sum 路径取 100 正常渲染），跳过。
        if total > col_available + 0.5 && total > 0.0 && col_available >= 1.0 {
            let deficit = total - col_available;
            let total_floor: f32 = col_frozen_floor.iter().sum();
            let total_slack = total - total_floor;
            if *SHRINK_FREEZE_ON && total_floor > 0.0 && total_floor <= col_available + 0.5 && deficit < total_slack {
                let slack_ratio = deficit / total_slack;
                for (i, w) in col_max_widths.iter_mut().enumerate() {
                    let slack = (*w - col_frozen_floor[i]).max(0.0);
                    if slack > 0.0 {
                        *w -= slack * slack_ratio;
                    }
                }
            } else {
                let ratio = col_available / total;
                for w in &mut col_max_widths {
                    *w *= ratio;
                }
            }
            auto_shrunk = true;
        }
    }

    // R4243：填满扩展基准 = col_available（§17.5.2 列可用宽 = 表 content − border-spacing）。
    // spacing 0（collapse/未声明）时 col_available == available_width，零行为变化。
    if has_explicit_width && !fixed_capped && !auto_shrunk && total_width < col_available && total_width > 0.0 {
        // R364：显式 width 列冻结（保持其宽），仅 auto 列吸收剩余空间。CSS Tables auto 布局：
        // 显式 width 单元格的列不增长，剩余空间分给 auto 列（按其当前宽度比例）。全部列均显式
        // width 时回退按比例扩展（避免剩余空间留白）。
        let extra = col_available - total_width;
        let auto_idx: Vec<usize> = (0..col_count)
            .filter(|&i| {
                col_max_widths[i] > 0.0 && !col_explicit[i] && !grid.collapsed_cols.get(i).copied().unwrap_or(false)
            })
            .collect();
        if auto_idx.is_empty() {
            let ratio = col_available / total_width;
            for w in &mut col_max_widths {
                *w *= ratio;
            }
        } else {
            let auto_total: f32 = auto_idx.iter().map(|&i| col_max_widths[i]).sum();
            if auto_total > 0.0 {
                for &i in &auto_idx {
                    col_max_widths[i] += extra * (col_max_widths[i] / auto_total);
                }
            } else {
                let per = extra / auto_idx.len() as f32;
                for &i in &auto_idx {
                    col_max_widths[i] = per;
                }
            }
        }
    }

    // visibility:collapse 的列宽度为 0
    // CSS Tables §4.1：折叠列不参与布局，其宽度视为 0
    for (i, w) in col_max_widths.iter_mut().enumerate() {
        if grid.collapsed_cols.get(i).copied().unwrap_or(false) {
            *w = 0.0;
        }
    }

    // R584：table 元素 min-width 下限（CSS Tables §17.5.2 + §10 min-width）。
    // apply_table_size_conditions 已把 table box 宽度 floor 到 min-width，但列宽未同步
    // → 单元格仍按原列宽渲染。min-width-applies-to-013（empty cell + table min-width:1in）
    // 无 96px 黑方。此处当列宽总和 < min-width 时把列按比例放大到 min-width
    // （box-sizing 一致于 apply_table_size_conditions）。仅当所有非折叠列均为 auto（无显式
    // width）时整体放大，避免触碰有显式 width 列的 auto-column 分布语义（须单独按 auto 列分配）。
    let table_min_content = table_style.as_ref().and_then(|s| {
        if let Some(mw) = resolve_table_used_length(&s.min_width, s) {
            if matches!(s.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox) {
                let pb =
                    table_box.padding_left + table_box.padding_right + table_box.border_left + table_box.border_right;
                Some((mw - pb).max(0.0))
            } else {
                Some(mw)
            }
        } else {
            None
        }
    });
    if let Some(min_cw) = table_min_content {
        let live: Vec<usize> = (0..col_count)
            .filter(|&i| !grid.collapsed_cols.get(i).copied().unwrap_or(false))
            .collect();
        let cur_total: f32 = live.iter().map(|&i| col_max_widths[i]).sum();
        // 仅当所有非折叠列均为 auto（无显式 width）时整体按比例放大到 min-width，
        // 避免触碰有显式 width 列的 auto-column 分布语义（那须单独按 auto 列分配）。
        let all_auto = live.iter().all(|&i| !col_explicit[i]);
        if min_cw > cur_total && cur_total > 0.0 && all_auto && !live.is_empty() {
            let ratio = min_cw / cur_total;
            for &i in &live {
                col_max_widths[i] *= ratio;
            }
        }
    }

    // R4227（CSS2 §9.5「may even shrink」）：BFC 避让宽度约束——总和超约束时全列
    // 按比例收缩（放在 R584 min-width 放大之后；CSS min-width 硬下限仍不越——
    // 约束缩放后不低于 min-width 放大结果会破坏 §9.5 收缩语义，此处以约束为准，
    // table 自身 CSS min-width 域由调用方在避让决策中权衡）。
    if let Some(av) = width_constraint {
        let total: f32 = col_max_widths.iter().sum();
        if total > av && total > 0.0 {
            let ratio = (av / total).max(0.0);
            for w in col_max_widths.iter_mut() {
                *w *= ratio;
            }
        }
    }

    (col_max_widths, auto_shrunk, col_spec_clamped)
}

/// R1390：table-cell 建立 BFC（CSS §9.4.1），其高度须包含浮动子（§10.6.7：
/// 高度 ≥ 浮动子外底边）。浮动子经 adjust_float_positions 重定位后与 in-flow
/// 内容并排（非垂直堆叠），故不能把浮动子高度计入 sum（会双计，如
/// floats-wrap-bfc-001：float 100 + BFC 50 = 150，应 max(100,50)=100）。
/// 此处把 in-flow 子（sum，垂直堆叠）与浮动子（max 外底边，BFC 包含）分离，
/// 取两者 max。返回该单元格「BFC 包含浮动后」的内容高度下限。
fn cell_float_aware_content_height(cell_box: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> f32 {
    // 内容高度 = in-flow 子元素底边最大值（c.y 已含定位 + margin_top，
    // adjust_float_positions 可能把 BFC/table 子推到 float 下方使 c.y>0，此时 sum(heights)
    // 低估——须用 max(c.y + height + mb)）。c.y 相对 cell border-box。
    // R4297：display:inline 子取**内容域**底（c.content_height）——CSS2 §10.8.1 inline 的
    // 垂直 padding/border 不入行盒、不参与容器高度；R4297 行位同步把 inline 子盒重写为 CSS
    // border-box（h 含垂直 padding，padding-applies-to-017 的 span.test h=16+160）后，
    // border-box 底会把 td/行高撑到 padding 底（红底外露）。按 computed display 判 inline
    //（LayoutBox.is_block_level 对 Default 盒不可靠——table/tests BFC 夹具实证）；无样式
    // 的子仍用完整 border-box 底。
    let in_flow_bottom = |c: &LayoutBox| {
        let inline_display = c
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.display, DisplayValue::Inline));
        if inline_display {
            c.y + c.content_height + c.margin_bottom
        } else {
            c.y + c.height + c.margin_bottom
        }
    };
    let in_flow_height: f32 = cell_box
        .children
        .iter()
        .filter(|c| !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None))
        .fold(0.0f32, |max_y, c| max_y.max(in_flow_bottom(c)));
    let float_bottom: f32 = cell_box
        .children
        .iter()
        .filter(|c| !matches!(c.float, FloatValue::None))
        .fold(0.0f32, |max_y, c| {
            // c.y 相对 cell border-box（adjust_float_positions 已重定位）。
            max_y.max(c.y + c.height + c.margin_bottom)
        });
    in_flow_height.max(float_bottom)
}

/// R1653：caption-side:top（默认）的 caption 占据 table 顶部的总高度。
///
/// CSS tables §17.1.1：caption 在 table box 外的 top/bottom；top 时 table 内容（行组/行/单元格）
/// 须在 caption 之下。旧实现 caption 与首行组同 y → overlap（legacy fixture 30-table-sections
/// struct-check FAIL：caption & thead 11913px²）。caption-side:bottom 由调用方 post-processing
/// 移到表底，此处只累计非-bottom caption 高度。供 [`position_cells`]（cell + 表高）与
/// [`update_row_group_positions`]（行组盒 y）一致偏移共用。
/// R3813：caption 的垂直 margin 计入表内 extents（CSS Tables §17.1.1：caption margin
/// 随 caption 占位）。margin-applies-to-015：abspos wrapper 内 caption margin 50 →
/// wrapper 高差 50（ZW 290 vs chromium 340）——caption margin-bottom 未计入表高。
/// 返回 (top_caption_mb, bottom_caption_mt)。
fn caption_vertical_margins(table_box: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> (f32, f32) {
    use zero_style_system::property::CaptionSideValue;
    let mut top_mb = 0.0f32;
    let mut bottom_mt = 0.0f32;
    for c in &table_box.children {
        if let Some(id) = c.node_id
            && let Some(s) = styles.get(&id)
            && s.display == DisplayValue::TableCaption
        {
            let mt = resolve_table_used_length(&s.margin_top, s).unwrap_or(0.0);
            let mb = resolve_table_used_length(&s.margin_bottom, s).unwrap_or(0.0);
            if matches!(s.caption_side, CaptionSideValue::Bottom) {
                bottom_mt += mt;
            } else {
                top_mb += mb;
            }
        }
    }
    (top_mb, bottom_mt)
}

fn top_caption_extent(table_box: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> f32 {
    use zero_style_system::property::CaptionSideValue;
    table_box
        .children
        .iter()
        .filter(|c| {
            c.node_id.is_some_and(|id| {
                styles.get(&id).is_some_and(|s| {
                    s.display == DisplayValue::TableCaption && !matches!(s.caption_side, CaptionSideValue::Bottom)
                })
            })
        })
        .map(|c| c.height)
        .sum::<f32>()
}

/// R5262（CSS2 §17.6.2 collapse 边框几何）：格线原点偏移 (dx, dy)。
///
/// collapse 边框带以格线为中心，cell border-box 跨度 = 相邻格线间距（行高
/// R5241、列宽 R4027/R4028 同构）。最外格线的外半带落在表 border 区，因此
/// cell/行/行组盒的原点须从 table content box 平移到「表盒 + ½外缘胜出边框」：
/// dx = max(表边框, 外缘 cell 边框最大值)/2 − 表边框（四缘独立取 max，与
/// apply_table_size_constraints 的覆盖口径一致；covered ≤ 表框已计入）。
/// chromium 001e 实证：表盒 180×140 边框 20，td border-box 40×40 起排于表盒
/// +10（content 帧 −10），网格 [表盒+10, 表盒+170] 恰以表 border-box 中面收边。
/// 返回 (0,0) 当表无边框且外缘 cell 无边框（恒等，无行为变化）。
fn collapse_grid_origin_shift(table_box: &LayoutBox, grid: &TableGrid) -> (f32, f32) {
    let last_col = grid.col_count;
    let last_row_idx = grid.rows.len().saturating_sub(1);
    let mut win_l = table_box.border_left;
    let mut win_r = table_box.border_right;
    let mut win_t = table_box.border_top;
    let mut win_b = table_box.border_bottom;
    for (row_idx, row) in grid.rows.iter().enumerate() {
        let Some(rb) = get_row_box(table_box, row) else {
            continue;
        };
        for cell in &row.cells {
            // R5168：匿名占位 entry 无盒（child_index = usize::MAX），无几何贡献
            if cell.child_index == usize::MAX {
                continue;
            }
            let cb = if let Some(rg_idx) = cell.parent_rg_idx {
                rb.children.get(rg_idx).and_then(|rg| rg.children.get(cell.child_index))
            } else {
                rb.children.get(cell.child_index)
            };
            let Some(cb) = cb else {
                continue;
            };
            // col_end 为排他端点：触及末列 ⇔ col_end == col_count
            if cell.col_start == 0 {
                win_l = win_l.max(cb.border_left);
            }
            if cell.col_end >= last_col {
                win_r = win_r.max(cb.border_right);
            }
            if row_idx == 0 {
                win_t = win_t.max(cb.border_top);
            }
            if row_idx == last_row_idx {
                win_b = win_b.max(cb.border_bottom);
            }
        }
    }
    (win_l / 2.0 - table_box.border_left, win_t / 2.0 - table_box.border_top)
}

/// R5285：collapse 行 own 侧边 used 宽（none/hidden→0，镜像 resolve 侧过滤）。
/// collapse_boundary_winners 与 winner-center 列槽行局部胜者（row_local_lines）
/// 共用；side 0/1/2/3 = top/right/bottom/left。
fn collapse_row_side_used_width(
    table_box: &LayoutBox,
    grid: &TableGrid,
    styles: &HashMap<NodeId, ComputedStyle>,
    row_idx: usize,
    side: usize,
) -> f32 {
    use zero_style_system::property::types::BorderStyleValue;
    let row = &grid.rows[row_idx];
    get_row_box(table_box, row)
        .and_then(|rb| rb.node_id)
        .and_then(|id| styles.get(&id))
        .map(|rs| {
            let (w, s) = match side {
                0 => (
                    crate::table_borders::length_to_px(&rs.border_top_width, rs),
                    &rs.border_top_style,
                ),
                1 => (
                    crate::table_borders::length_to_px(&rs.border_right_width, rs),
                    &rs.border_right_style,
                ),
                2 => (
                    crate::table_borders::length_to_px(&rs.border_bottom_width, rs),
                    &rs.border_bottom_style,
                ),
                _ => (
                    crate::table_borders::length_to_px(&rs.border_left_width, rs),
                    &rs.border_left_style,
                ),
            };
            if matches!(s, BorderStyleValue::None | BorderStyleValue::Hidden) {
                0.0
            } else {
                w
            }
        })
        .unwrap_or(0.0)
}

/// R5282：collapse 格线「胜出边框宽」（winner-center 尺寸模型的输入）。
///
/// `wv[k]`：垂直格线 k（k=0 左周界 … col_count 右周界）——两侧 cell 相邻侧边框、
/// col/colgroup 边框（col_border_line_widths 线归属：组/列边落首/末列界线）、
/// 周界处表/行/行组 border，全部取 max。
/// `wh[r]`：水平格线 r（r=0 顶周界 … rows 底周界）——上下相邻 cell 边框、该线上的
/// 行 border-top/bottom、行组界线（相邻行 row_group_index 不同）上的行组
/// border-bottom/top、周界处表/行/行组 border。同格线边框带几何共线（R5262），
/// 整线单一胜者（宽度口径取 max；style/色优先级由 resolve_collapsed_borders
/// 全源解析负责，paint 消费其覆盖）。
fn collapse_boundary_winners(
    table_box: &LayoutBox,
    grid: &TableGrid,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
) -> (Vec<f32>, Vec<f32>) {
    use zero_style_system::property::types::BorderStyleValue;
    let cols = grid.col_count;
    let rows = grid.rows.len();
    let mut wv = vec![0.0f32; cols + 1];
    let mut wh = vec![0.0f32; rows + 1];
    if cols == 0 {
        return (wv, wh);
    }
    // R5288：行间空行指定高度并入格线胜者——须在**全部源 max 聚合之后**叠加
    //（空行高度不是与 cell 边框竞争的候选，而是吸收进胜者带：带 = max(源) + 空行高，
    // 跨上 cell 内容底到下 cell 内容顶），见函数尾部注入点。
    // 表 border 周界源
    wv[0] = table_box.border_left;
    wv[cols] = table_box.border_right;
    if rows > 0 {
        wh[0] = table_box.border_top;
        wh[rows] = table_box.border_bottom;
    }
    // col/colgroup 边框源（§17.6.2.1 线归属：组/列边只落首/末列界线，整宽入账）
    if let Some(lines) = crate::table_borders::col_border_line_widths(table_box, grid, styles, doc) {
        for (k, w) in lines.into_iter().enumerate().take(cols + 1) {
            wv[k] = wv[k].max(w);
        }
    }
    // 行/行组边框源（none/hidden 不参与——镜像 resolve 侧过滤；行组边只落在
    // 行组界线，行边落各行上下；左右周界逐行扫行/行组边）。R5285：行侧读取
    // 提取为 collapse_row_side_used_width（与列槽行局部胜者共用）。
    let rg_side_w = |row_idx: usize, side: u8| -> f32 {
        crate::table_borders::get_row_group_border_info(table_box, grid, row_idx, styles, side)
            .map(|(w, _s, _c)| w)
            .unwrap_or(0.0)
    };
    for row_idx in 0..rows {
        // 行边框参与每条行界线；行组边只落组周界线（首/末行或相邻行异组——
        // 同组内界线不吃组边，§17.6.2.1 组边候选仅在组界）。
        let g_cur = grid.rows[row_idx].row_group_index;
        let at_group_top = row_idx == 0 || grid.rows[row_idx - 1].row_group_index != g_cur;
        wh[row_idx] = wh[row_idx].max(collapse_row_side_used_width(table_box, grid, styles, row_idx, 0));
        if at_group_top {
            wh[row_idx] = wh[row_idx].max(rg_side_w(row_idx, 0));
        }
        let g_next = grid.rows.get(row_idx + 1).and_then(|r| r.row_group_index);
        wh[row_idx + 1] = wh[row_idx + 1].max(collapse_row_side_used_width(table_box, grid, styles, row_idx, 2));
        if g_next != g_cur {
            wh[row_idx + 1] = wh[row_idx + 1].max(rg_side_w(row_idx, 2));
        }
        if row_idx == 0 {
            wv[0] = wv[0]
                .max(collapse_row_side_used_width(table_box, grid, styles, 0, 3))
                .max(rg_side_w(0, 3));
            wv[cols] = wv[cols]
                .max(collapse_row_side_used_width(table_box, grid, styles, 0, 1))
                .max(rg_side_w(0, 1));
        }
        if row_idx + 1 == rows {
            wv[0] = wv[0]
                .max(collapse_row_side_used_width(table_box, grid, styles, row_idx, 3))
                .max(rg_side_w(row_idx, 3));
            wv[cols] = wv[cols]
                .max(collapse_row_side_used_width(table_box, grid, styles, row_idx, 1))
                .max(rg_side_w(row_idx, 1));
        }
    }
    // cell 边框源（自身 border，resolve 之前读——布局 sizing 均在 resolve 前跑）
    for (row_idx, row) in grid.rows.iter().enumerate() {
        let Some(rb) = get_row_box(table_box, row) else {
            continue;
        };
        for cell in &row.cells {
            // R5168：匿名占位 entry 无盒（child_index = usize::MAX）
            if cell.child_index == usize::MAX {
                continue;
            }
            let Some(cb) = get_cell_box(rb, cell) else {
                continue;
            };
            if cell.col_start < cols {
                wv[cell.col_start] = wv[cell.col_start].max(cb.border_left);
            }
            let end = cell.col_end.min(cols);
            if end > cell.col_start {
                wv[end] = wv[end].max(cb.border_right);
            }
            wh[row_idx] = wh[row_idx].max(cb.border_top);
            let r_bot = (row_idx + cell.rowspan.max(1)).min(rows);
            if r_bot > row_idx {
                wh[r_bot] = wh[r_bot].max(cb.border_bottom);
            }
        }
    }
    // R5284：表 own 边 style hidden → 该缘周界线零账（CSS2 §17.6.2.1 hidden 最高
    // 优先压掉他源；此处是 max 聚合无显式消解，表 used border 已为 0
    //（tree.rs border_px 口径）压不住 row/rowgroup/col 源——rules=groups 表
    // hidden 提示 + 行组组边的周界冲突：组边 1px 入账使 test 页行槽/位移多
    // +½px/缘。内格线 hidden cell 源同理未压（used 0 不占账），挂账 R5284①。
    let table_style = |side: usize| -> Option<&zero_style_system::property::types::BorderStyleValue> {
        table_box.node_id.and_then(|id| styles.get(&id)).map(|s| match side {
            0 => &s.border_top_style,
            1 => &s.border_right_style,
            2 => &s.border_bottom_style,
            _ => &s.border_left_style,
        })
    };
    if rows > 0 {
        if matches!(table_style(0), Some(BorderStyleValue::Hidden)) {
            wh[0] = 0.0;
        }
        if matches!(table_style(2), Some(BorderStyleValue::Hidden)) {
            wh[rows] = 0.0;
        }
    }
    if matches!(table_style(3), Some(BorderStyleValue::Hidden)) {
        wv[0] = 0.0;
    }
    if matches!(table_style(1), Some(BorderStyleValue::Hidden)) {
        wv[cols] = 0.0;
    }
    // R5288：行间空行指定高度并入格线胜者（`ZW_TABLE_EMPTY_ROW_MERGE`，与
    // resolve_collapsed_borders 内边胜者宽同源）——空行槽不占位，其高度由相邻
    // 内容行的折叠带吸收（带 = 聚合胜者 + 空行高），行槽经
    // winner_center_row_slot_height 自动含 ½extra；周界线恒 0（build_grid 已清）。
    for (k, e) in grid.empty_row_extra.iter().enumerate() {
        if k < wh.len() {
            wh[k] += e;
        }
    }
    (wv, wh)
}

/// R5282：winner-center 行槽高 = content+padding 基（border-box − 整上下框）+
/// 上下格线胜者半宽。
fn winner_center_row_slot_height(cell_box: &LayoutBox, w_top: f32, w_bottom: f32) -> f32 {
    (cell_box.height - cell_box.border_top - cell_box.border_bottom + w_top / 2.0 + w_bottom / 2.0).max(0.0)
}

/// R5264（CSS2 §17.6.2 格线模型内容原点）：collapse cell 内容盒按半框内缩。
///
/// 格线模型（R5262 格线原点平移、R5241 半框行高/列宽）下，chromium 的 cell 内容
/// 盒 = 盒跨（格线到格线）内缩**胜出边框宽的一半**/缘——共享带以格线为中心跨画
/// 双邻，内容按整框内缩会在带侧留 ½框护城河且字形/子块整体错位 +½框（001d 白
/// 字母 +10 咬带 1.00% 残差、ref 马赛克槽位算术 + p001/p002 chromium 位图取证）。
/// 须在 resolve_collapsed_borders 之后：border_* 已是胜出宽（含行/行组/表源胜出
/// 写入）。子树平移 −½上/左框、content_width/height 改半框口径，位移记入
/// collapse_half_shift 供 paint 文本原点（text-only cell 的 IFC 经 border+padding
/// 推导，无子盒可平移）同源消费。仅 horizontal 真表容器（与 grid_shift_ok 同门；
/// vertical 表未接格线模型，见挂账⑤）。
fn apply_collapse_content_half_shift(
    table_box: &mut LayoutBox,
    grid: &TableGrid,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    let shift_ok = !matches!(
        table_box.writing_mode,
        WritingModeValue::VerticalRl | WritingModeValue::VerticalLr
    ) && table_box.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
        matches!(s.display, DisplayValue::Table | DisplayValue::InlineTable)
            && matches!(s.border_collapse, zero_style_system::BorderCollapseValue::Collapse)
    });
    if !shift_ok {
        return;
    }
    // R5283：表级 winner-center 门（shift_ok 已含 vertical 排除）——行循环内
    // row_box 可变借用下不可再读 table_box，先于循环求值。
    let winner_center_shift = collapse_winner_center_enabled();
    for row in &grid.rows {
        let Some(row_box) = get_row_box_mut(table_box, row) else {
            continue;
        };
        for cell in &row.cells {
            // R5168：匿名占位 entry 无盒（child_index = usize::MAX）
            if cell.child_index == usize::MAX {
                continue;
            }
            let cell_box = if let Some(rg_idx) = cell.parent_rg_idx {
                row_box
                    .children
                    .get_mut(rg_idx)
                    .and_then(|rg| rg.children.get_mut(cell.child_index))
            } else {
                row_box.children.get_mut(cell.child_index)
            };
            let Some(cell_box) = cell_box else {
                continue;
            };
            // R5282：winner-center 内容原点 = 格线 + 胜者/2 + 自身 padding（probe
            // 取证：内容顶 = 格线 + 胜者半宽 + padding-top）。子代自然位 = 自身
            // border + padding（resolve 前布局），位移 dx = 胜者/2 − 自身框（cell
            // 边框已被 resolve 覆写为胜者宽，自身框从 ComputedStyle 重读）。cell 胜
            // 出缘（own = winner）退化为 −own/2，与 border-center 恒等。
            let (dx, dy) = if winner_center_shift {
                use zero_style_system::property::types::BorderStyleValue;
                let own = cell_box.node_id.and_then(|id| styles.get(&id));
                // R5283：自身框取 used border——style none/hidden 的 used 宽为 0
                //（CSS2 §8.5.4；tree.rs border_px 同口径）。ComputedStyle 的
                // border-width 初值 medium=3px 在无声明时仍在，直接读会把 taffy
                // 自然布局不存在的 3px 框计入位移——无框 collapse 表（multicol
                // ref 族）内容整体 −3px 位移实证。
                let own_bl = own
                    .map(|s| {
                        if matches!(s.border_left_style, BorderStyleValue::None | BorderStyleValue::Hidden) {
                            0.0
                        } else {
                            crate::table_borders::length_to_px(&s.border_left_width, s)
                        }
                    })
                    .unwrap_or(0.0);
                let own_bt = own
                    .map(|s| {
                        if matches!(s.border_top_style, BorderStyleValue::None | BorderStyleValue::Hidden) {
                            0.0
                        } else {
                            crate::table_borders::length_to_px(&s.border_top_width, s)
                        }
                    })
                    .unwrap_or(0.0);
                (cell_box.border_left / 2.0 - own_bl, cell_box.border_top / 2.0 - own_bt)
            } else {
                (-cell_box.border_left / 2.0, -cell_box.border_top / 2.0)
            };
            for child in &mut cell_box.children {
                child.x += dx;
                child.y += dy;
            }
            cell_box.content_width = (cell_box.width
                - cell_box.border_left / 2.0
                - cell_box.border_right / 2.0
                - cell_box.padding_left
                - cell_box.padding_right)
                .max(0.0);
            cell_box.content_height = (cell_box.height
                - cell_box.border_top / 2.0
                - cell_box.border_bottom / 2.0
                - cell_box.padding_top
                - cell_box.padding_bottom)
                .max(0.0);
            cell_box.collapse_half_shift = (dx, dy);
        }
    }
}

/// 行/行组子树是否含 r109 拆分载体（R5510 content_height 补写门控：
/// 唯一已证驱动案见 position_cells 行盒写点注释）。
fn subtree_has_r109_split(b: &LayoutBox) -> bool {
    b.is_r109_split || b.children.iter().any(subtree_has_r109_split)
}

/// 根据 grid 结构和列宽定位每个单元格。
#[allow(clippy::too_many_arguments)] // k215 cb_content_h 为可选语义注入，不宜并包（R4332 同法）
fn position_cells(
    table_box: &mut LayoutBox,
    doc: &zero_dom::Document,
    grid: &TableGrid,
    col_widths: &[f32],
    spacing_x: f32,
    spacing_y: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
    // 刀 k215：表自身 CB content 高——`height:stretch` 行展开 target 源。
    cb_content_h: Option<f32>,
    // 刀⑬：表自身 CB content 宽——stretch() height 槽 % margin 的行内宽基（CSS2 §8.3）。
    cb_content_w: Option<f32>,
) {
    // k173（r5467 回归修复面）：块化结构成员（作者 `display:block` 的 td/th，
    // CSS2 §17.2.1 表格内 cell 身份不变）不随行高拉伸——chrome 匿名 cell wrapper
    // 模型：外层匿名 cell 拉伸到行高，内层 block 盒保持自身边框盒高（r5467 fixture
    // chrome oracle 实证：竖排 p 驱动行 138.6，block td 盒 126 不拉伸、content 120
    // 即按最终列宽重排真值）。旧径整盒拉伸并把 content_height 按盒缘差改写：行被
    // 更高的兄弟 cell（正交竖排内容等）驱动增高时，块化 cell 的 content_height 被
    // 行高污染（k172 正交轨道臂让竖排 extent 进行高基后暴露）。kill-switch
    // `ZW_TABLE_BLOCK_CELL_STRETCH=1` 回退整盒拉伸（LazyLock 进程级单读，R5152 先例）。
    static BLOCK_CELL_STRETCH: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_BLOCK_CELL_STRETCH").as_deref() == Ok("1"));
    // 表格内容宽度：auto-width（shrink-to-fit）表须用列宽之和 + spacing，而非
    // table_box.content_width（taffy 对 auto 表拉伸到容器宽，如 784）。apply_table_size_constraints
    // 后表盒会收缩到该值，但行/单元格在此处（收缩前）定位，须用同一收缩值，否则行（背景）
    // 保持拉伸宽而表盒收缩（anonymous-table-cell-margin-collapsing 的绿行 784 vs 表 ~110）。
    // explicit-width 表：compute_column_widths 已把 col 扩展到 explicit，col 和 ≈ content_width，
    // min 取 content_width，无变化。
    let col_sum: f32 = col_widths.iter().sum();
    let spacing_total_x = if col_widths.len() > 1 {
        (col_widths.len() - 1) as f32 * spacing_x
    } else {
        0.0
    };
    // CSS 2.1 §17.6.1（separated borders model）：border-spacing 不仅分隔相邻单元格，
    // 还构成表格四边的「周界 spacing」（外缘 cell 与 table 边缘之间）。旧实现只计列间
    // spacing（spacing_total_x），漏掉了左右周界（各 spacing_x）和上下周界（各 spacing_y），
    // 致使带 border-spacing 的表尺寸偏小、cell 紧贴 table 边缘（visibility-collapse-
    // border-spacing-002：1 列 100px + spacing 50 → 应 200px，旧实现 100px）。仅
    // separated 模式生效（collapse 模式忽略 border-spacing）。
    let separated = table_box
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.border_collapse, zero_style_system::BorderCollapseValue::Separate));
    let (perimeter_x, perimeter_y) = if separated { (spacing_x, spacing_y) } else { (0.0, 0.0) };
    // R5170（css-writing-modes-3 §7.1：direction 决定表列序，rtl 首列在右）：
    // direction:rtl 的表把首列排到网格右侧（direction-applies-to-013/014）。仅水平
    // 表（vertical 域 rtl 列序 FIXME 挂账）；cell_x 仍按 ltr 推进（占位/折叠/跨列
    // 逻辑不变），仅 cell 落位处在网格内镜像。kill-switch
    // `ZW_TABLE_RTL_COL_ORDER=0` 回退 ltr 列序（OnceLock 进程级快照，R3858 教训）。
    let table_rtl = table_rtl_col_order_enabled()
        && !table_box.writing_mode.is_vertical_block_flow()
        && table_box
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.direction, zero_style_system::DirectionValue::Rtl));
    // 网格总宽（非折叠列宽和 + 列间 spacing，不含周界）——rtl 镜像基准，与 cell_x
    // 的逐 cell 推进口径（宽 + 一个 spacing）一致。
    let grid_width = {
        let mut w = 0.0f32;
        let mut non_collapsed = 0usize;
        for (i, cw) in col_widths.iter().enumerate() {
            if !grid.collapsed_cols.get(i).copied().unwrap_or(false) {
                w += cw;
                non_collapsed += 1;
            }
        }
        if non_collapsed > 1 {
            w + (non_collapsed - 1) as f32 * spacing_x
        } else {
            w
        }
    };
    let table_content_width = table_box
        .content_width
        .min(col_sum + spacing_total_x + 2.0 * perimeter_x);

    // R5282：winner-center 与格线原点平移同门（真表容器）——槽高/格线原点共用
    // collapse_boundary_winners 的胜者口径。须在 content_row_heights（R89 分配
    // 基）之前算好，行槽高镜像同一口径。
    let collapse_winner = !separated
        && collapse_half_extent_enabled()
        && collapse_winner_center_table(table_box)
        && table_box
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.display, DisplayValue::Table | DisplayValue::InlineTable));
    let (winner_v, winner_h) = if collapse_winner {
        collapse_boundary_winners(table_box, grid, styles, doc)
    } else {
        (Vec::new(), Vec::new())
    };

    // R89：表格行高分配（CSS 2.1 §17.5.3 — table 的 height 作为最小高度，
    // 额外高度分配到各行，使单元格增长、vertical-align 把内容压到分配后位置）。
    // R5095（css-tables-3 §3.10.5 Distribution algorithm）：存在 **auto-height 行**
    //（行元素与该行独占 cell 均无 definite height，percent 按 0 不算指定）时，
    // 非 auto 行收足参考高（max(内容高, 指定高)）、余量**均分给 auto 行**；
    // 无 auto 行时回退 R89 旧行为（全行均分）。旧实现一律均分，把指定行抬高、
    // auto 行欠分（border-image-repeat-round-003 ref 页 64/auto/64 行被分成
    // 96/32/96，chromium 64/96/64；中行 32px 高使模拟渐变带 8px ≠ round 平铺
    // 期望 24px）。
    // 预计算每行内容高度，再根据 table 指定 height 计算每行的额外分配量。
    let content_row_heights: Vec<f32> = grid
        .rows
        .iter()
        .enumerate()
        .map(|(row_idx, row)| {
            // visibility:collapse 的行高度为 0（CSS Tables §4.1），不取默认最小行高。
            if grid.collapsed_rows.get(row_idx).copied().unwrap_or(false) {
                return 0.0;
            }
            let mut h = 0.0f32;
            if let Some(rb) = get_row_box(table_box, row) {
                for cell in &row.cells {
                    let cell_box = if let Some(rg_idx) = cell.parent_rg_idx {
                        rb.children.get(rg_idx).and_then(|rg| rg.children.get(cell.child_index))
                    } else {
                        rb.children.get(cell.child_index)
                    };
                    if let Some(cb) = cell_box {
                        // R5583（CSS Tables §4.3 行塌缩×跨行 cell）：cell 跨越含
                        // collapse 行时，有效 span 裁剪到非塌缩段——全段仅剩起始行
                        // 时 cell 退化普通 cell，内容溢出**不抬升行高**（行保持
                        // 指定高；cell 盒由 k215 装配 Σ 终高自然裁到塌缩段）。
                        // driving: WPT align-content-table-cell-002..005
                        //（td rowspan=2 内容 600px + 塌缩行，tr height 300 应保持）。
                        // <https://www.w3.org/TR/css-tables-3/#collapsed-rows-or-columns>
                        let spans_collapsed_row = cell.rowspan > 1
                            && grid
                                .collapsed_rows
                                .get(row_idx..(row_idx + cell.rowspan))
                                .is_some_and(|slice| slice[1..].iter().any(|&c| c));
                        if spans_collapsed_row {
                            continue;
                        }
                        // R5282：winner-center 行槽口径（content+padding 基 + 上下格线
                        // 胜者半宽），与 position_cells 装配循环同源。
                        // R5516：分配输入须与装配行高度量同源——taffy 隔离盒高漏计
                        // 末子 margin-bottom（§8.3.1 BFC 内子 margin 留盒内，
                        // anonymous-table-cell-margin-collapsing：td taffy 50 vs 真值
                        // 100），分配按 taffy 摊 extras、装配再按 R1390 aware 兜底，
                        // 差额双计（rows 125/25 表 150，应 100/0 表 100）。
                        h = h
                            .max(if collapse_winner {
                                let wt = winner_h.get(row_idx).copied().unwrap_or(0.0);
                                let wb = winner_h.get(row_idx + 1).copied().unwrap_or(0.0);
                                winner_center_row_slot_height(cb, wt, wb)
                            } else {
                                cb.height
                            })
                            .max(cell_float_aware_content_height(cb, styles));
                    }
                }
            }
            // 空 cell 行高度 0（无 strut，见 position_cells 同步注释）
            h
        })
        .collect();
    // R5095：每行指定高（css-tables-3 §3.10.1 行最小高来源——行元素 computed
    // height + **独占该行**（rowspan==1）cell 的 computed height；definite 才算，
    // percent 按规格视 0 → None）。Some = 非 auto-height 行。
    // R5099：提升到 row_extras 块外——行指定高同时作行高 floor（见装配循环），
    // 与 table target 分配共享一份解析。
    let row_specified: Vec<Option<f32>> = grid
        .rows
        .iter()
        .enumerate()
        .map(|(row_idx, row)| {
            if grid.collapsed_rows.get(row_idx).copied().unwrap_or(false) {
                return None;
            }
            let mut spec: Option<f32> = None;
            if let Some(rb) = get_row_box(table_box, row) {
                if let Some(row_id) = rb.node_id {
                    if let Some(rs) = styles.get(&row_id) {
                        spec = resolve_table_used_length(&rs.height, rs);
                    }
                }
                for cell in &row.cells {
                    if cell.rowspan != 1 {
                        continue;
                    }
                    let cell_box = if let Some(rg_idx) = cell.parent_rg_idx {
                        rb.children.get(rg_idx).and_then(|rg| rg.children.get(cell.child_index))
                    } else {
                        rb.children.get(cell.child_index)
                    };
                    if let Some(cb) = cell_box {
                        if let Some(cid) = cb.node_id {
                            if let Some(cs) = styles.get(&cid) {
                                if let Some(h) = resolve_table_used_length(&cs.height, cs) {
                                    spec = Some(spec.map_or(h, |s| s.max(h)));
                                }
                            }
                        }
                    }
                }
            }
            spec
        })
        .collect();
    let row_extras: Vec<f32> = {
        let num_rows = content_row_heights.len();
        // R5095 kill-switch：`ZW_TABLE_AUTO_ROW_EXCESS=0` 恢复全行均分（R89 口径）。
        let auto_row_excess = std::env::var("ZW_TABLE_AUTO_ROW_EXCESS").as_deref() != Ok("0");
        // R585/R586：行高分配目标 = table 的 used content height（CSS §10.4 clamp）。
        // 显式 height 受 min/max 约束（max cap、min floor，min 优先于 max）；
        // height:auto 时仅 min-height 作下限分配（max-height 只 cap box 不展开行）。
        // R585：min-height 展开（min-height-applies-to-013）；R586：max-height cap
        //（max-height-applies-to-013：height:3in + max-height:1in → 行展开到 96 而非 288，
        // 避免溢出被 apply_table_size_conditions cap 到 96 的 table box）。
        let target_content_h = table_box.node_id.and_then(|id| styles.get(&id)).and_then(|s| {
            // 刀 k215（css-sizing-4 §stretch-fit-sizing）：`height:stretch` 按 CB
            // content 高解析——旧路径 Stretch 落 resolve_table_used_length 非定长
            // 回退臂（resolve_length(Stretch)=0）＝target 塌 0 行不展开
            //（stretch-table-002：定高 30px div 内表应 30 got 10）。margin 不减
            // （浏览器对表 stretch 高不扣 margin，WPT 期望 30 实证）；仅水平表
            // （vertical 表 stretch 属宽轴，不走本臂）。
            // 刀⑬（css-sizing-4 §funcdef-width-stretch）：表自身 stretch() height
            // 槽先行——margin box 拟合 border box（arg − 垂直 margin，地板垂直
            // frame）作行展开 target；% margin 依 CB 行内宽（§8.3）。
            let stretch_h = if crate::engine::stretch_func::stretch_func_enabled() {
                crate::engine::stretch_func::resolve_table_stretch_height(
                    s,
                    cb_content_h,
                    table_box.padding_top + table_box.padding_bottom + table_box.border_top + table_box.border_bottom,
                    cb_content_w.unwrap_or(0.0),
                )
            } else {
                None
            };
            let h_px = if let Some(bb) = stretch_h {
                Some(bb)
            } else if table_k215_enabled() && matches!(s.height, zero_css_parser::values::LengthValue::Stretch) {
                cb_content_h.filter(|h| *h > 0.0)
            } else if table_pct_height_enabled() && cb_content_h.is_some() {
                match &s.height {
                    // 刀⑪d（CSS2 §17.5.3）：% 表高 × CB content 高（box-sizing 折算
                    // 由下方 pb 扣减统一处理，与 Px 臂同口径）。
                    zero_css_parser::values::LengthValue::Percentage(p) => {
                        cb_content_h.map(|cb| (*p / 100.0 * cb as f64) as f32)
                    }
                    // calc 混合式 % 以 CB content 高为百分比基（css-values-4 §calc）。
                    zero_css_parser::values::LengthValue::Calc(expr) => cb_content_h.and_then(|cb| {
                        zero_css_parser::values::eval_calc(expr, Some(cb as f64)).map(|v| v.max(0.0) as f32)
                    }),
                    other => resolve_table_used_length(other, s),
                }
            } else {
                resolve_table_used_length(&s.height, s)
            };
            let mn_px = resolve_table_used_length(&s.min_height, s);
            let mx_px = resolve_table_used_length(&s.max_height, s);
            let target = match h_px {
                Some(h) => {
                    let mut t = h;
                    if let Some(mx) = mx_px {
                        t = t.min(mx);
                    }
                    if let Some(mn) = mn_px {
                        t = t.max(mn);
                    }
                    Some(t)
                }
                None => mn_px,
            };
            let pb = table_box.padding_top + table_box.padding_bottom + table_box.border_top + table_box.border_bottom;
            target.map(|t| (t - pb).max(0.0))
        });
        match (target_content_h, num_rows > 0) {
            (Some(target), true) => {
                // R5095：auto-height 行优先吸收余量（§3.10.5）。collapsed 行不参与
                //（高度恒 0，消费端跳过 extras）；全部行均指定时回退旧行为。
                let is_active_auto = |idx: usize| -> bool {
                    row_specified.get(idx).copied().flatten().is_none()
                        && !grid.collapsed_rows.get(idx).copied().unwrap_or(false)
                };
                let has_auto_row = auto_row_excess && (0..num_rows).any(is_active_auto);
                if has_auto_row {
                    let spacing_total = (num_rows - 1) as f32 * spacing_y;
                    let mut spec_ref_total = 0.0f32;
                    let mut auto_content_total = 0.0f32;
                    let mut auto_count = 0usize;
                    for idx in 0..num_rows {
                        if grid.collapsed_rows.get(idx).copied().unwrap_or(false) {
                            continue;
                        }
                        let content = content_row_heights[idx];
                        match row_specified[idx] {
                            Some(s) => spec_ref_total += s.max(content),
                            None => {
                                auto_content_total += content;
                                auto_count += 1;
                            }
                        }
                    }
                    let extra = (target - spec_ref_total - auto_content_total - spacing_total).max(0.0);
                    let per_auto = if auto_count > 0 { extra / auto_count as f32 } else { 0.0 };
                    row_specified
                        .iter()
                        .zip(content_row_heights.iter())
                        .map(|(spec, content)| match spec {
                            Some(s) => (s - content).max(0.0),
                            None => per_auto,
                        })
                        .collect()
                } else {
                    let content_total: f32 =
                        content_row_heights.iter().sum::<f32>() + (num_rows - 1) as f32 * spacing_y;
                    let extra = (target - content_total).max(0.0);
                    vec![extra / num_rows as f32; num_rows]
                }
            }
            _ => vec![0.0; num_rows],
        }
    };

    let mut row_y = perimeter_y;
    // R1653：caption-side:top caption 占据顶部，rows/cell 须下移 caption 高度（见 top_caption_extent）。
    row_y += top_caption_extent(table_box, styles);
    // 判断 table_box 本身是否为 display:table/inline-table（区分「直接 table-cell
    // 子元素的匿名行」与「孤立行组的匿名行」：前者 row_box=table_box 不应覆盖
    // table 几何，后者 row_box=table_box（行组）需要设置行组几何）。
    let table_is_display_table = table_box
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.display, DisplayValue::Table | DisplayValue::InlineTable))
        // R5202（CSS2 §17.2.1.1）：merge_orphan_table_run 合成的匿名 table 包装盒
        //（node_id=None）也是表容器——直连 cell 匿名行的 cell 须自携行 y（下行
        // is_direct_cell_row / cell_carries_row_y 门），否则 caption-side:top 的
        // caption 占位下移丢失（caption-position-001 ①：cell 压 caption 位实证）。
        // 门语义与 build_grid 的 container_is_true_table（table_grid.rs）一致。
        || (table_box.is_anon_table_root && table_box.node_id.is_none());
    // 跟踪每个行组的起始 row_y，用于计算行在行组内的相对位置
    // 避免 paint 链中行组位置 + 行位置导致的双重计数
    // 跟踪每个行组的起始 row_y，用于计算行在行组内的相对位置
    // 避免 paint 链中行组位置 + 行位置导致的双重计数
    // 使用 (row_group_index, start_y) 元组
    let mut rg_start_y: Option<(usize, f32)> = None;
    // R5167 行为集总开关（存储臂 + 匿名行 cell y，0 = 完整回退 pre-R5167），
    // 与 inline_finalization 同名 env 对齐，供 corpus ON/OFF 归因。
    let r5167_enabled = std::env::var("ZW_CELL_IFC_STORE").as_deref() != Ok("0");

    // R5241（CSS2 §17.5.2.1 行高 = 边框中心间距）：collapse 模式行高贡献 =
    // cell border-box − ½(bt+bb)，与列宽半 border 分摊（R4027/R4028）同构。
    // cell 盒自身保持整 border-box 高不回写：相邻行 cell 带 ±½ 重叠，paint 端
    // 内绘边框带恰落边框中心（只有行推进与表高消费分摊值）。
    let collapse_half = !separated && collapse_half_extent_enabled();
    // R5262：格线原点平移（见 collapse_grid_origin_shift）仅适用于**真表容器**
    // （display:table/inline-table 的实际节点）：其盒几何经 apply_table_size_constraints
    // 的外缘半带膨胀（R5241 outer_*）/Fix 1 edge 修正，与带中心模型配套。匿名
    // table 包装/孤立 retrofit 根（node_id None 或非表 display，R5202/R5208/R5209
    // 形态）的盒位由正常流决定、无法承载外缘半带（line-box-direction-srl-055：
    // 裸 table-cell + 1em 边框外展后内容 +10 错位 7.96% 实证），保持 legacy 几何。
    // 只在落位点注入，row_y 游标本身不平移：它同时是表高累计口径
    //（apply_table_size_constraints 的高度入参 = 游标终值），平移会让表高混入
    // −½外缘带。
    let grid_shift_ok = collapse_half
        && table_box
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.display, DisplayValue::Table | DisplayValue::InlineTable));
    // R5282：winner-center 格线原点 = 周界胜者/2（含 col/colgroup 边框源——
    // collapse_grid_origin_shift 只取表 border + 边缘 cell）。
    let (grid_dx, grid_dy) = if collapse_winner {
        (
            winner_v.first().copied().unwrap_or(0.0) / 2.0 - table_box.border_left,
            winner_h.first().copied().unwrap_or(0.0) / 2.0 - table_box.border_top,
        )
    } else if grid_shift_ok {
        collapse_grid_origin_shift(table_box, grid)
    } else {
        (0.0, 0.0)
    };
    // 刀 k215（CSS2 §17.5.3 跨行 cell used 高）：行循环内收集每行终值高（extras
    // 与指定行 floor 之后）——循环后的跨行装配臂按 Σ 终值 + spacing 重算
    // rowspan>1 的 cell 高。预分配 0 填充：折叠行/无盒行保持 0（不贡献）。
    let mut final_row_heights = vec![0.0f32; grid.rows.len()];
    // position_cells 重入幂等（CSS2 §17.5.3）：嵌套表/自动压缩表会先经
    // fix_nested_table_heights 预排、再由递归终排重跑 layout_table。重跑前先撤销
    // 上趟写入子盒的 top_gap + vertical-align 位移，再重新量行高/对齐，避免
    // middle/bottom 对齐的单元格内容被累计位移两次（HN header 行被下移 8px 根因）。
    // <https://www.w3.org/TR/CSS22/tables.html#height-layout>
    for row in &grid.rows {
        let Some(row_box) = get_row_box_mut(table_box, row) else {
            continue;
        };
        for cell in &row.cells {
            let cell_box = if let Some(rg_idx) = cell.parent_rg_idx {
                row_box
                    .children
                    .get_mut(rg_idx)
                    .and_then(|rg| rg.children.get_mut(cell.child_index))
            } else {
                row_box.children.get_mut(cell.child_index)
            };
            let Some(cell_box) = cell_box else {
                continue;
            };
            if cell_box.children.is_empty() {
                continue;
            }
            let prev_shift = cell_box.valign_offset;
            if prev_shift == 0.0 {
                continue;
            }
            let prev_top_gap = cell_box.margin_top;
            let prev_dy = prev_shift - prev_top_gap;
            for child in &mut cell_box.children {
                child.y -= prev_top_gap;
                if prev_dy != 0.0 {
                    let eligible = !child.is_fixed
                        && (!child.is_absolute
                            || child.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                                matches!(s.top, zero_css_parser::values::LengthValue::Auto)
                                    && matches!(s.bottom, zero_css_parser::values::LengthValue::Auto)
                            }));
                    if eligible {
                        child.y -= prev_dy;
                    }
                }
            }
            cell_box.valign_offset = 0.0;
        }
    }
    for (row_idx, row) in grid.rows.iter().enumerate() {
        // 检测行组切换，记录新行组的起始 row_y
        let rg_key = row.row_group_index;
        if rg_key != rg_start_y.as_ref().map(|(idx, _)| *idx) {
            if let Some(key) = rg_key {
                rg_start_y = Some((key, row_y));
            } else {
                rg_start_y = None;
            }
        }

        // 根据行是否在 row-group 内，定位到正确的行盒
        let row_box = get_row_box_mut(table_box, row);
        let Some(row_box) = row_box else {
            continue;
        };

        // visibility:collapse 的行高度为 0（CSS Tables §4.1），不参与布局，
        // 也不分配 table height 的额外高度。
        let row_collapsed = grid.collapsed_rows.get(row_idx).copied().unwrap_or(false);
        let mut row_height = 0.0f32;
        if !row_collapsed {
            // 行的高度 = 其所有单元格的最大高度
            for cell in &row.cells {
                let cell_box = if let Some(rg_idx) = cell.parent_rg_idx {
                    row_box
                        .children
                        .get(rg_idx)
                        .and_then(|rg| rg.children.get(cell.child_index))
                } else {
                    row_box.children.get(cell.child_index)
                };
                if let Some(cell_box) = cell_box {
                    // R5583（CSS Tables §4.3 行塌缩×跨行 cell）：cell 跨越含 collapse
                    // 行时有效 span 裁剪到非塌缩段——内容高不抬升起始行（行保持指定
                    // 高，内容溢出；与 content_row_heights pass 同门，行盒装配高为
                    // 主源）。cell 盒由 k215 装配臂按 Σ 终高自然裁剪。
                    // driving: WPT align-content-table-cell-002..005。
                    let spans_collapsed_row = cell.rowspan > 1
                        && grid
                            .collapsed_rows
                            .get(row_idx..(row_idx + cell.rowspan))
                            .is_some_and(|slice| slice[1..].iter().any(|&c| c));
                    if spans_collapsed_row {
                        continue;
                    }
                    // R1390：须取 max(taffy 高, BFC 包含浮动后的内容高度)，否则
                    // 含浮动子的单元格（如 floats-wrap-bfc-001）行高不反映浮动，
                    // 导致 table 高度 < 单元格 BFC 高度（td 溢出不可见）。
                    // R4495：**嵌套表 cell 例外**——cell 子树含 table-display 后代时
                    // taffy cell 高 = taffy 帧行/格堆叠伪高（Σ 全部格子高：
                    // margin-collapse-121 td.control 198 vs 真值 134，红底外露 64px），
                    // 不可信；改用 float-aware 内容底 + 底框（border/padding bottom，
                    // c.y 已含顶框）作 border-box 高。非嵌套表 cell 维持 taffy 主导
                    //（R4494 教训：全局改 aware+底框尺度 −330 亚阈翻转）。
                    let has_nested_table = {
                        fn walk(b: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
                            for c in &b.children {
                                let is_table = c.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                                    matches!(s.display, DisplayValue::Table | DisplayValue::InlineTable)
                                });
                                if is_table || walk(c, styles) {
                                    return true;
                                }
                            }
                            false
                        }
                        walk(cell_box, styles)
                    };
                    let aware = cell_float_aware_content_height(cell_box, styles);
                    row_height = if has_nested_table {
                        row_height.max(aware + cell_box.border_bottom + cell_box.padding_bottom)
                    } else if collapse_winner {
                        // R5282：winner-center 行槽 = content+padding 基 + 上下格线
                        // 胜者半宽（probe 取证：td bt2/bb4 表 bt4 → 行距 21−4/2）。
                        let wt = winner_h.get(row_idx).copied().unwrap_or(0.0);
                        let wb = winner_h.get(row_idx + 1).copied().unwrap_or(0.0);
                        row_height
                            .max(winner_center_row_slot_height(cell_box, wt, wb))
                            .max(aware)
                    } else if collapse_half {
                        // R5241：见循环前注释。R4495 嵌套表例外臂不参与（嵌套表
                        // cell 高度口径独立，collapse+嵌套+边框形态无实证案）。
                        row_height
                            .max(cell_box.height - (cell_box.border_top + cell_box.border_bottom) / 2.0)
                            .max(aware)
                    } else {
                        row_height.max(cell_box.height).max(aware)
                    };
                }
            }
            // 空行（单元格无内容）高度为 0——chromium 对空 cell 渲染 0px
            // （visibility-collapse-border-spacing-002 chromium-Oracle 实证），旧 20px
            // 最小行高 strut 致带 border-spacing 的空表/折叠行表尺寸偏大。
            // R89：应用表格指定 height 的行高分配（额外高度均分到行）
            row_height += row_extras.get(row_idx).copied().unwrap_or(0.0);
            // R5099（css-tables-3 §3.10.1 行最小高 / CSS2 §17.5.3）：行指定高与
            // table target 无关地 floored——auto 高表的指定行不可塌 0
            //（height-applies-to-004：row height:1in 空 cell → 行 0 高黑方块整缺
            // 1.92%）。target 存在路径的 spec 行 extras 已含 (s−content)+ 分量，
            // floor 取 max 不双计；全 spec 回退臂（R89 均分）下 floor 保证
            // 「行高 ≥ 指定高」的 §17.5.3 语义（表随行和增长）。
            if let Some(Some(spec)) = row_specified.get(row_idx) {
                row_height = row_height.max(*spec);
            }
            // 刀 k215：收集行终值高（extras + 指定行 floor 后）——跨行 cell 高
            // 装配臂（行循环后）按 Σ 终值 + spacing 重算 rowspan>1 cell 高。
            final_row_heights[row_idx] = row_height;
        }

        // 设置行盒的位置和尺寸
        // 注意：行组的 position:relative 偏移由 update_row_group_positions 处理，
        // 此处仅应用行自身的 relative 偏移，避免 paint 链双重计数
        let mut row_rel_dx = 0.0f32;
        let mut row_rel_dy = 0.0f32;

        // 行自身的 relative 偏移（不包括行组的；position:sticky 在 paint 期按滚动视口计算，不预偏移）
        if row_box.is_relative && !row_box.is_sticky {
            row_rel_dx = resolve_length_inset(row_box, styles, true);
            row_rel_dy = resolve_length_inset(row_box, styles, false);
        }

        // 计算行在行组内的相对位置（避免 paint 链双重计数）
        // 有 row_group_index 的行：y 相对于行组起始位置
        // 无 row_group_index 的行（直接 table 子元素）：y 相对于 table content
        let local_y = if let Some((_, start_y)) = rg_start_y {
            row_y - start_y
        } else {
            row_y
        };

        // 直接 table-cell 子元素的匿名行：row_box 即 table_box 本身（display:table），
        // 不覆盖 table 的 x/y（table 由正常流定位）和 width/height（由
        // apply_table_size_constraints 设置）。孤立行组的匿名行（table_box 是行组）
        // 仍需设置行组几何。
        // R5202：行组（tbody）内提取的匿名行 cells 带 parent_rg_idx——y 由行组帧
        // 承载（update_row_group_positions 接管），不算直连 cell 行，维持行组盒
        // 几何写入（remove-caption-from-anon-table 绿面）。
        let is_direct_cell_row = row.is_anonymous
            && row.row_group_index.is_none()
            && table_is_display_table
            && row.cells.iter().all(|c| c.parent_rg_idx.is_none());
        // R5167：行组内直接 cell 匿名行（133：table-row-group > 裸 table-cell span）。
        // 行组盒几何由 update_row_group_positions 统一接管（本循环写入的 rg y/height
        // 会被其 first_row_y/total_h 覆盖），此处跳过写避免多匿名行时 last-write-wins
        // 的瞬态垃圾；行 y 由 cell 自携（下方案件 y 赋值处）。
        let is_anon_rg_row = row.is_anonymous && row.row_group_index.is_some();
        if !is_direct_cell_row && !is_anon_rg_row {
            // R2050：行背景应覆盖 cell grid（单元格 + 列间 border-spacing），不含左右
            // 周界 border-spacing（§17.5.2.1 separated 模型：周界 spacing 在 table content
            // 边缘与首/末单元格之间，属 table 而非 row）。旧行盒宽 = table_content_width
            //（含 2×perimeter_x）致行背景两侧各多覆盖一段周界 spacing（table-backgrounds-
            // bs-row-001：aqua 行 bg [28,334] w=307 vs ref [30,332] w=303）。
            // 行组内的行：行组已偏移 perimeter_x（update_row_group_positions），行相对
            // 行组 x 不再叠加（否则双重计数）。直接 table 子行（无行组）：相对 table
            // content 偏移 perimeter_x。collapse 模式 perimeter_x=0，无变化。
            let in_row_group = row.row_group_index.is_some();
            // R5262：非行组行落在 table content 帧，x 随格线原点平移；行组行的
            // 平移由行组盒承载（update_row_group_positions，行帧 x 恒 0）。y 向
            // 无需注入——row_y 游标已平移，行组行取行组内相对差（局部量）。
            let row_x_offset = if in_row_group { 0.0 } else { perimeter_x + grid_dx };
            // R5208（CSS2 §17.2.1.1 孤儿 table-internal retrofit）：匿名行 + 无行组 ⇒
            // get_row_box 返回 table_box 自身（孤立 row 经匿名表根包装的盒子），其 x/y
            // 是父级正常流/float 定位的落点，不是表内网格偏移——只更新宽高、保留流位置
            //（旧实现把 local_y=0 写进位置槽，块分隔符之后的孤立 row 被拉回 y=0 与
            // 前表重叠：table-anonymous-objects-083/084 Row 333 压 Row 1）。
            if row.is_anonymous && row.row_group_index.is_none() {
                row_box.x += row_rel_dx;
                row_box.y += row_rel_dy;
            } else {
                row_box.x = row_rel_dx + row_x_offset;
                // R5262：非行组行的 y 落 table content 帧，随格线原点平移；行组行
                // 取行组内相对差（局部量），平移由行组盒承载。
                row_box.y = local_y + row_rel_dy + if in_row_group { 0.0 } else { grid_dy };
            }
            row_box.width = table_content_width - 2.0 * perimeter_x;
            row_box.height = row_height;
            // R5510（CSS2 §17.5.3 行高 × R109 backfill delta-add 不变式）：行盒高由本
            // pass 直接写入而 content_height 留 taffy 旧值，破坏 backfill_r109_
            // anon_block_heights arm② 依赖的 height = content_height + frame 不变式
            // （行无自身框，ZW 网格模型 collapse 边框在 paint 侧半带、separate 边框在
            // cell 上）。行高吃 r109 拆分载体 taffy 陈旧值时（唯一 cell 内容为载体，
            // 真范围要等 engine 步骤 12/12.1 回填），backfill delta = max_bottom −
            // content_height 叠加在已含陈旧行高的 height 上：tr 18+60=78、行组/表/
            // body 复利。补写后 delta 恰为陈旧槽 vs 真范围的欠计，h_new = max_bottom
            // 精确落真值。
            // 门控＝taffy content_height 与网格行高不一致 ∧ 行子树含 r109 拆分载体：
            // 唯一已证驱动案（R5509 单格态）。无条件补写会改变 arm② 的 delta 叠加
            // 与其兄弟位移臂——tao-087/088（畸形表生成 unwrapped Inline 子行，
            // arm② 兄弟位移恰为其与参照对齐的承担者）corpus solo×3 双二进制
            // 确定性回归，故收窄到已证域；|ch−R|≤0.5 时补写为亚像素 no-op，
            // 省去载体子树遍历。
            if (row_box.content_height - row_height).abs() > 0.5 && subtree_has_r109_split(row_box) {
                row_box.content_height = row_height;
            }
        }

        // 定位每个单元格（§17.6.1）
        // R4219：单元格起始 x 的坐标系与行级 row_x_offset 镜像——行组内的行（以及
        // 显式 tr 直接子行，row_x_offset=perimeter_x）行帧已含左侧周界 spacing，
        // 单元格相对行帧不再叠加（否则 +2×perimeter：margin-006-ref 96px spacing
        // 下 td 偏右 96px 实证；默认 2px spacing 时隐藏为 ±2px 亚阈差）；仅
        // 直接 table-cell 匿名行（row_box = table 本身，table-content 帧、无行偏移）
        // 起始 x 含左侧周界 spacing。
        let mut cell_x = if is_direct_cell_row { perimeter_x } else { 0.0 };
        // R5170：rtl 镜像基准（本行 cell_x 起点，随 is_direct_cell_row 变）。
        let cell_x_start = cell_x;
        for cell in &row.cells {
            // R5168：匿名 cell 占位 entry 无盒（child_index = usize::MAX）——仅按其
            // 列宽推进 cell_x（列宽已含 run 文本 max-content），后续显式 cell 从匿名
            // 列右缘起排（088：显式 cell 落 col1 而非叠在 col0）。
            if cell.child_index == usize::MAX {
                let marker_w = col_widths.get(cell.col_start).copied().unwrap_or(0.0);
                let marker_collapsed =
                    cell.col_start < grid.collapsed_cols.len() && grid.collapsed_cols[cell.col_start];
                if !marker_collapsed {
                    cell_x += marker_w + spacing_x;
                }
                continue;
            }
            // 根据 parent_rg_idx 查找单元格盒
            // 孤立模式下 row_box = table_box，嵌套行组的单元格通过
            // row_box.children[parent_rg_idx].children[child_index] 访问
            let cell_box = if let Some(rg_idx) = cell.parent_rg_idx {
                row_box
                    .children
                    .get_mut(rg_idx)
                    .and_then(|rg| rg.children.get_mut(cell.child_index))
            } else {
                row_box.children.get_mut(cell.child_index)
            };
            let Some(cell_box) = cell_box else {
                continue;
            };

            // 计算单元格宽度（跨的所有列宽 + spacing）
            // visibility:collapse 的列宽度为 0，不计入单元格宽度
            let mut cell_width = 0.0f32;
            let mut spans_collapsed = false;
            let mut non_collapsed_count = 0usize;
            for col in cell.col_start..cell.col_end {
                if col < col_widths.len() {
                    cell_width += col_widths[col];
                    if grid.collapsed_cols.get(col).copied().unwrap_or(false) {
                        spans_collapsed = true;
                    } else {
                        non_collapsed_count += 1;
                    }
                }
            }
            // 加上 spacing：仅对相邻的非折叠列之间加 spacing
            // 折叠列不占空间，其两侧的 spacing 也不计入
            if non_collapsed_count > 1 {
                cell_width += (non_collapsed_count - 1) as f32 * spacing_x;
            }

            // 设置单元格位置和尺寸
            // CSS-position-3：table-cell (td) 可 position:relative，其 inset 偏移自身。
            // table-cell 由 table.rs 定位，不经 taffy 正常流的 relative-inset 应用
            // （taffy 的 layout.location 仅对正常流 block 生效），故此处须显式应用
            // 单元格自身的 relative inset（镜像行/行组的 row_rel_dx/dy 处理）。
            let (cell_rel_dx, cell_rel_dy) = if cell_box.is_relative && !cell_box.is_sticky {
                (
                    resolve_length_inset(cell_box, styles, true),
                    resolve_length_inset(cell_box, styles, false),
                )
            } else {
                (0.0, 0.0)
            };
            // R5170（css-writing-modes-3 §7.1）：rtl 表列序镜像——cell_x 仍按 ltr
            // 推进，落位处把 [cell_x, cell_x+cell_width] 在 [cell_x_start,
            // cell_x_start+grid_width] 内左右翻转（首列落右；013/014 实证：cell "X"
            // 应在 100px 网格右半）。ltr 路径恒等，非 rtl 零开销。
            let x_final = if table_rtl {
                cell_x_start + grid_width - (cell_x + cell_width)
            } else {
                cell_x
            };
            // R5262：直连 cell 匿名行（row_box = table 本身）的 cell 落 table
            // content 帧，x 随格线原点平移；行组/显式行帧的 cell 由行组盒平移承载
            // （与 cell_x 起点的 perimeter_x 门同帧判定）。
            let cell_grid_dx = if is_direct_cell_row { grid_dx } else { 0.0 };
            cell_box.x = x_final + cell_rel_dx + cell_grid_dx;
            // R5167（CSS2.1 §17.2.1 匿名行盒）：匿名行的 cell 无行盒帧承载行 y——
            // 直接 table-cell 匿名行的容器是 table 本身（行几何不落盘），行组内直接
            // cell 匿名行的容器是行组（定位在首行，update_row_group_positions 接管），
            // 行 y 须由 cell 自携 local_y，否则非首行裸 cell 与首行同 y 重叠
            //（table-anonymous-objects-063/133 "Row 22" 与 "Row 1" 同 y 实证；
            // 16px 字号下差异亚阈潜伏，32px 下外露 >1%）。正常行 cell 相对行帧
            // 定位，y 保持 0。
            // R5209：孤立 retrofit（table_box 是 row-group/row 等表内盒，非
            // display:table）的匿名行同样无行盒帧——非首匿名行的 cell 须自携
            // local_y（161：row-group 内 [row][匿名行][row] 的中行 cell 压回
            // y=0 与首行重叠实证）。单匿名行形态 local_y=0 恒等，零变化。
            let cell_carries_row_y = r5167_enabled
                && row.is_anonymous
                && (is_direct_cell_row || row.row_group_index.is_some() || !table_is_display_table);
            // R5262：直连 cell 匿名行自携的 local_y 落 table content 帧，随格线
            // 原点平移；行组/孤立 retrofit 帧不注入（行组盒或流落点承载）。
            let cell_grid_dy = if is_direct_cell_row && cell_carries_row_y {
                grid_dy
            } else {
                0.0
            };
            cell_box.y = (if cell_carries_row_y { local_y } else { 0.0 }) + cell_rel_dy + cell_grid_dy;
            cell_box.width = cell_width;

            // CSS Tables §visibility-collapse-cell-rendering：
            // 跨越折叠列的单元格必须裁剪溢出内容。
            // 普通表格单元格不裁剪（CSS 2.1 规定即使 overflow:hidden 也要增长以包含内容），
            // 但跨越折叠列的单元格是例外——它们的内容必须被限制在可见列的宽度内。
            if spans_collapsed {
                cell_box.overflow_x = OverflowClip::Hidden;
            }

            // 同步更新 content_width：paint 系统使用 content_width 来确定
            // 文本渲染容器宽度、背景裁剪等。如果不更新，width:0 单元格的
            // content_width 仍为 taffy 计算的 0，导致文本无法正确渲染。
            let cell_content_w = (cell_width
                - cell_box.border_left
                - cell_box.border_right
                - cell_box.padding_left
                - cell_box.padding_right)
                .max(0.0);
            cell_box.content_width = cell_content_w;

            // R5169（CSS2 §17.2.1：table-row 的非 cell 子生成匿名 cell 包裹）：嵌套
            // table-row 盒被 build_row 当 cell 收进网格（infer-cells-3 形态，列位正确），
            // 但其内部是行盒语义——行内 run 的合成匿名 cell 不在本网格（本函数只定位
            // 网格级 cell），宽度滞留 0 → 其 IFC（compute_final 阶段才跑）按 0 宽换行、
            // 撑高宿主行（090 行 1 h=184 vs ref 46 实证）。此处把网格解析出的 cell 宽
            // 传播给行盒 cell 的合成 cell 子，使其 IFC 按列宽排版。
            if matches!(
                cell_box.node_id.and_then(|id| styles.get(&id)).map(|s| &s.display),
                Some(DisplayValue::TableRow)
            ) {
                for child in &mut cell_box.children {
                    if child.is_anon_table_cell {
                        child.x = 0.0;
                        child.y = 0.0;
                        child.width = cell_width;
                        child.content_width = cell_content_w;
                    }
                }
            }

            // 单元格高度：CSS 2.1 规范中，table cell 的 height 属性被视为最小高度。
            // 单元格必须增长以包含其内容，不能裁剪到明确高度。
            // CSS 2.1 规定即使设置了 overflow:hidden，表格单元格仍然必须增长以包含内容。
            // 取 max(行高, 单元格内容的累积高度)。
            // 注意：正常流子元素是垂直堆叠的，应使用 sum 而非 max。
            // R1390：BFC 包含浮动后的内容高度（见 cell_float_aware_content_height）。
            let cell_content_height: f32 = cell_float_aware_content_height(cell_box, styles);
            // R5262：真表容器（grid_shift_ok）下 cell 盒高 = 边框中心跨度（= 行高
            // 口径，R5241），不再强制 ≥ 自身整 border-box 高（撤销 R5241 的
            // `.max(cell_box.height)` guard）。盒缘已随格线原点平移落在格线上，
            // 共享格线由双邻半带合成居中带（paint 端），盒高若保留整边框会把底缘
            // 压进下一行半带（001e：td h=60 → 40，chromium 实证 cell 40×40）。
            // 内容仍只增不裁（CSS 2.1 §17.5.3）：row_height ≥ max(cell border-box −
            // ½上下框, float-aware 内容高)，最高 cell 的 content+padding+½底框恰满
            // 行高；content_height 同步式按盒缘差计算，自动得整内容高。其余形态
            // （非真表容器 / separate 表 / 嵌套表例外臂无此保证）保持 R5241 guard。
            // k173：块化结构成员不拉伸（判定同 R5467 remeasure 结构臂 block 族）；
            // 匿名 cell（无 node_id）与 TableCell/TableRow 等真 cell 语义维持拉伸。
            let blockified_member = !*BLOCK_CELL_STRETCH
                && cell_box.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                    matches!(
                        s.display,
                        DisplayValue::Block | DisplayValue::ListItem | DisplayValue::FlowRoot | DisplayValue::Flow
                    )
                });
            let cell_height = if blockified_member {
                // 自身边框盒高（float-aware 内容高 + taffy/remeasure 现值兜底）——
                // 无行高项：行被更高兄弟 cell 驱动增高时本盒保持自身高，content_height
                // 仍按盒缘差得自身重排真值（r5467：126 盒/120 内容 vs 拉伸 169/163）。
                cell_content_height.max(cell_box.height)
            } else if grid_shift_ok {
                row_height.max(cell_content_height)
            } else if collapse_half {
                row_height.max(cell_content_height).max(cell_box.height)
            } else {
                row_height.max(cell_content_height)
            };
            cell_box.height = cell_height;
            // 同步更新 content_height，确保 overflow 裁剪使用增长后的高度
            let cell_content_h = (cell_height
                - cell_box.border_top
                - cell_box.border_bottom
                - cell_box.padding_top
                - cell_box.padding_bottom)
                .max(0.0);
            cell_box.content_height = cell_content_h;

            // table-cell 建立新的 BFC（CSS §9.4.1），其首个 in-flow 子元素的
            // margin-top 不应向上穿透单元格（§8.3.1：BFC 的 margin 不与子折叠），
            // 应作为单元格内的顶部留白保留。但 taffy 把单元格按普通 Block 布局，
            // 把首子 margin-top 折叠上提到 cell.margin_top；自定义表格布局忽略
            // 单元格 margin → margin 丢失，内容从 content-box 顶（y=0）开始，
            // 而把等量空白留在了单元格底部（cell_content_height 已计入该 margin）。
            // 将内容子树整体下移 cell.margin_top，把顶部留白从底部移到顶部，
            // 对齐 Chromium。底部 margin（cell.margin_bottom）仍自然留作底部空白。
            let top_gap = cell_box.margin_top;
            if top_gap > 0.0 {
                for child in &mut cell_box.children {
                    child.y += top_gap;
                }
            }

            // 应用 vertical-align 到单元格内的子元素
            // CSS 2.1 表格单元格内的 vertical-align 控制内容垂直对齐
            if let Some(cell_node_id) = cell_box.node_id
                && let Some(cell_style) = styles.get(&cell_node_id)
            {
                // R5017（css-tables §17.5.3 + css-position-3 §static-position）：valign
                // 对齐的是 **in-flow 内容**——OOF 子（absolute/fixed）不计入 content_height。
                // 旧实现把 OOF 计入求和：空内容 cell 里唯一 abspos 子把 available 压成 0，
                // valign 失效；且 abspos 静态位 = valign 后的内容流原点（chromium 空内容
                // cell middle 居中 +50 → 绿块恰盖红；position-absolute-dynamic-static-
                // position-table-cell 实证：ZW 旧静态位滞留 cell 顶，translate 后露红）。
                // R5509（CSS2 §17.5.3 valign × §9.2.1.1 匿名块拆分）：r109 拆分载体
                // （inline 含 block 子）的自身盒高在表格 pass 时点仍是 taffy 片段叶的
                // 陈旧值（首片段行高）；全范围要等 engine 步骤 12/12.1（compute_final
                // + R109 backfill）才回填。valign 按盒高求和会漏计后续片段
                //（block-in-inline-001：载体 18 vs 真范围 54 → 假 available=36 →
                // middle dy=18 内容下移露 td 底色，参照格随后被增长 delta 推下 18）。
                // 片段子盒相对几何在 taffy 转换时已正确，流范围 max(y+h) 即真值。
                let kid_flow_height = |c: &LayoutBox| -> f32 {
                    let extent = if c.is_r109_split {
                        c.children
                            .iter()
                            .fold(c.height, |acc, g| acc.max(g.y + g.height + g.margin_bottom))
                    } else {
                        c.height
                    };
                    extent + c.margin_top + c.margin_bottom
                };
                let content_height: f32 = cell_box
                    .children
                    .iter()
                    .filter(|c| !c.is_absolute && !c.is_fixed)
                    .map(kid_flow_height)
                    .sum();
                // 子元素 y 是相对单元格 content box 度量的，故可用对齐空间应基于
                // content_height（content 区高）而非 height（border-box 高）。
                // 旧实现用 cell_box.height 会多算 border+padding，把 valign:bottom/middle
                // 内容压到 content 区之外（如 background-043 的 img 偏低约 border 之和）。
                // R5583：塌缩跨行 cell 的对齐基高取裁剪后 span 终值和（k215 装配在
                // 行循环后，此刻 content_height 仍为 taffy 溢出前值 600）——unsafe
                // center/end 的负 dy（内容上移露出带内段）由此成立。
                let align_base_h = if cell.rowspan > 1
                    && grid
                        .collapsed_rows
                        .get(row_idx..(row_idx + cell.rowspan))
                        .is_some_and(|slice| slice[1..].iter().any(|&c| c))
                {
                    let r_end = (row_idx + cell.rowspan).min(grid.rows.len());
                    // 与 k215 装配写入的 content_height 同口径：Σ 行终值 + span 内
                    // 可见 gap spacing（漏 gap 项会使 unsafe center/end 错位）。
                    final_row_heights[row_idx..r_end].iter().sum::<f32>()
                        + visible_gaps_in_span(grid, row_idx, r_end) * spacing_y
                        - cell_box.border_top
                        - cell_box.border_bottom
                        - cell_box.padding_top
                        - cell_box.padding_bottom
                } else {
                    cell_box.content_height
                };
                let available = align_base_h - content_height;
                // R5583（css-align-3 §5 table cell 对齐）：显式 align-content 优先于
                // vertical-align 映射（align-content:normal 才回落 v-a，见
                // align-content-table-cell-002 assert）。unsafe 系允许内容溢出双向
                // 越界（dy 可负——内容 600 在 cell 300 内 center/end 上移露出带外段，
                // 表 overflow:hidden 裁剪）；safe 系溢出时回退 start（§5.3
                // overflow-values）。`unsafe <self-position>` 解析层即裸值（R5401）。
                // driving: WPT align-content-table-cell-004。
                // <https://drafts.csswg.org/css-align-3/#propdef-align-content>
                let dy = match cell_style.align_content {
                    // 裸 start/end/center ＝ safe by default（css-align-3
                    // §overflow-values；WPT align-content-table-cell-005 assert），
                    // 溢出回退 start；bare start 与 safe start 恒 dy=0。
                    // R6921：flex-start/flex-end 在表 cell（非 flex 上下文）按
                    // css-align-3 legacy 与 start/end 等价。
                    zero_style_system::property::types::AlignContentValue::Start
                    // 刀 k366：unsafe flow-start ≡ flex-start（表 cell 非 flex 语境）。
                    | zero_style_system::property::types::AlignContentValue::FlexStart
                    | zero_style_system::property::types::AlignContentValue::UnsafeFlexStart => 0.0,
                    zero_style_system::property::types::AlignContentValue::Center => {
                        if available < 0.0 {
                            0.0
                        } else {
                            available / 2.0
                        }
                    }
                    zero_style_system::property::types::AlignContentValue::End
                    | zero_style_system::property::types::AlignContentValue::FlexEnd => {
                        if available < 0.0 {
                            0.0
                        } else {
                            available
                        }
                    }
                    // unsafe 系：溢出保持居中/末边（dy 可负，内容上移露出带内段，
                    // 表 overflow:hidden 裁剪带外段；WPT 004）。刀 k366：unsafe
                    // flow-end ≡ unsafe flex-end（表 cell 非 flex 语境）。
                    zero_style_system::property::types::AlignContentValue::UnsafeCenter => available / 2.0,
                    zero_style_system::property::types::AlignContentValue::UnsafeEnd
                    | zero_style_system::property::types::AlignContentValue::UnsafeFlexEnd => available,
                    zero_style_system::property::types::AlignContentValue::SafeCenter => {
                        if available < 0.0 {
                            0.0
                        } else {
                            available / 2.0
                        }
                    }
                    zero_style_system::property::types::AlignContentValue::SafeEnd => {
                        if available < 0.0 {
                            0.0
                        } else {
                            available
                        }
                    }
                    zero_style_system::property::types::AlignContentValue::SafeStart
                    | zero_style_system::property::types::AlignContentValue::SafeFlexStart => 0.0,
                    // normal/auto 等：回落既有 vertical-align 映射（维持旧正空间
                    // 语义——available ≤ 0 不位移，valign 存量绿面零行为变化）
                    _ => {
                        if available > 0.0 {
                            match cell_style.vertical_align {
                                zero_css_parser::values::VerticalAlignValue::Middle => available / 2.0,
                                zero_css_parser::values::VerticalAlignValue::Bottom
                                | zero_css_parser::values::VerticalAlignValue::TextBottom => available,
                                _ => 0.0, // top, baseline, etc.
                            }
                        } else {
                            0.0
                        }
                    }
                };
                if dy != 0.0 {
                    for child in &mut cell_box.children {
                        // fixed 子为视口定位域（adjust_fixed_to_viewport），不参与 cell
                        // 内容流对齐；abspos 子仅在 static-position 域（top/bottom 均
                        // auto）随内容流位移——definite inset 的 abspos 相对 CB 定位，
                        // 与 valign 无关（css-position-3 §static-position）。
                        if child.is_fixed {
                            continue;
                        }
                        if child.is_absolute {
                            let static_pos = child.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                                matches!(s.top, zero_css_parser::values::LengthValue::Auto)
                                    && matches!(s.bottom, zero_css_parser::values::LengthValue::Auto)
                            });
                            if !static_pos {
                                continue;
                            }
                        }
                        child.y += dy;
                    }
                }
                // child-box cell 的 valign 位移同步记录在 valign_offset：paint_text 对
                // 纯同字体 inline 子树（如 header 右格 login）在 cell 盒自绘 IFC，须以
                // 同一 dy 偏移文本原点；同时供 position_cells 重入时撤销（含 top_gap）。
                if !cell_box.children.is_empty() {
                    // Store total applied child shift (collapsed top gap + vertical-align
                    // dy) so repeated position_cells passes can undo it exactly.
                    cell_box.valign_offset = top_gap + dy;
                }

                // R1717：text-only cell valign — 单元格直接文本经 IFC 在 paint 期渲染（非 child
                // box），上面的 child-box 位移对空 children 无效。据单元格预-extra 高度（post-extra
                // height 减去本行 row_extra = natural 文本块高度）算 dy 写入 valign_offset，paint_text
                // 据此偏移文本起点。仅对 middle/bottom/text-bottom 非 top 单元格；block-child cell 无
                // 直接文本（paint_text 早退）故 valign_offset 不被读，与上面 child-box 位移互补不冲突。
                // kill-switch ZW_TABLE_CELL_VALIGN_IFC=0 关闭（default-on）。
                if std::env::var("ZW_TABLE_CELL_VALIGN_IFC").as_deref() != Ok("0")
                    && cell_box.children.is_empty()
                    && matches!(
                        cell_style.vertical_align,
                        zero_css_parser::values::VerticalAlignValue::Middle
                            | zero_css_parser::values::VerticalAlignValue::Bottom
                            | zero_css_parser::values::VerticalAlignValue::TextBottom
                    )
                {
                    let extra = row_extras.get(row_idx).copied().unwrap_or(0.0);
                    let natural_h = (cell_box.height - extra).max(0.0);
                    let bp =
                        cell_box.border_top + cell_box.border_bottom + cell_box.padding_top + cell_box.padding_bottom;
                    let text_content_h = (natural_h - bp).max(0.0);
                    let avail = (cell_box.content_height - text_content_h).max(0.0);
                    cell_box.valign_offset = match cell_style.vertical_align {
                        zero_css_parser::values::VerticalAlignValue::Middle => avail / 2.0,
                        zero_css_parser::values::VerticalAlignValue::Bottom
                        | zero_css_parser::values::VerticalAlignValue::TextBottom => avail,
                        _ => 0.0,
                    };
                }
            }

            // 折叠列的单元格不推进 cell_x（宽度为 0，也不加 spacing）
            // 非折叠列的单元格正常推进
            let is_in_collapsed_col = cell.col_start < grid.collapsed_cols.len() && grid.collapsed_cols[cell.col_start];
            if !is_in_collapsed_col {
                cell_x += cell_width + spacing_x;
            }
        }

        // 折叠行不贡献与相邻行之间的 border-spacing（CSS Tables §4.1）。
        // row_height 对折叠行为 0，故仅折叠行跳过 spacing_y。
        row_y += row_height + if row_collapsed { 0.0 } else { spacing_y };
    }

    // 刀 k215（CSS2 §17.5.3 跨行 cell）：rowspan>1 的 used 高 = Σ 跨越行终高 +
    // 行间 spacing——行循环内的单行装配臂只赋起始行行高，跨行 cell 滞留单行高
    //（stretch-table-001 case6：rowspan=2 td.stretch 应 20 got 10）。spacing 按
    // §4.1 计 span 内相邻两非塌缩行之间（visible_gaps_in_span，row_y 游标的
    // 末非塌缩行 +spacing 兼作表底周界，两处口径不冲突）。
    // grow-only（span 和 > 旧高才写）：spanning cell 自身高已计入起始行行高
    // （行高 max 语义），span 和恒 ≥ 起始行高 ⇒ 绿页 rowspan=1 邻域幂等；
    // 折叠行终值 0 不贡献。content_height 同步镜像单行装配臂的盒缘差式。
    if table_k215_enabled() {
        let r_len = grid.rows.len();
        for (row_idx, row) in grid.rows.iter().enumerate() {
            let Some(row_box) = get_row_box_mut(table_box, row) else {
                continue;
            };
            for cell in &row.cells {
                if cell.rowspan <= 1 || cell.child_index == usize::MAX {
                    continue;
                }
                let r_end = (row_idx + cell.rowspan).min(r_len);
                let mut span_h: f32 = final_row_heights[row_idx..r_end].iter().sum();
                // §4.1：spacing 只计 span 内相邻两非塌缩行之间（旧逐行累加把塌缩
                // 行前的 spacing 也计入，visibility-collapse-border-spacing-002 实证
                // spanning cell 虚增 100px 红）。
                span_h += visible_gaps_in_span(grid, row_idx, r_end) * spacing_y;
                let cell_box = if let Some(rg_idx) = cell.parent_rg_idx {
                    row_box
                        .children
                        .get_mut(rg_idx)
                        .and_then(|rg| rg.children.get_mut(cell.child_index))
                } else {
                    row_box.children.get_mut(cell.child_index)
                };
                let Some(cell_box) = cell_box else {
                    continue;
                };
                // R5583：塌缩跨行 cell 收缩装配——clip 语义下 span 终值和（含 0 高
                // 塌缩行）可小于 cell taffy 旧高（内容 600 溢出于 300 cell），grow-only
                // 会滞留 600 使 align-content 基高失真。
                let clipped_span = grid
                    .collapsed_rows
                    .get(row_idx..(row_idx + cell.rowspan))
                    .is_some_and(|slice| slice[1..].iter().any(|&c| c));
                if clipped_span || span_h > cell_box.height + 0.5 {
                    cell_box.height = span_h;
                    cell_box.content_height = (span_h
                        - cell_box.border_top
                        - cell_box.border_bottom
                        - cell_box.padding_top
                        - cell_box.padding_bottom)
                        .max(0.0);
                }
            }
        }
    }

    // R3813：top-caption 的 margin-bottom 计入表内总高（CSS Tables §17.1.1 caption
    // margin 随 caption 占位；margin-applies-to-015：caption mb 50 未计入 → abspos
    // wrapper shrink-wrap 矮 50）。bottom-caption 的 margin-top 由其后处理补。
    let (top_caption_mb, _bottom_caption_mt) = caption_vertical_margins(table_box, styles);
    // R5202（CSS2 §17.4.1）：匿名 table 包装盒（node_id=None）的高度须含
    // caption-side:bottom caption 的占位——包装盒是外层流父（div 边框盒）的收缩
    // 适应子，漏计致 caption 内容溢出容器（caption-position-001 ②：cat 图溢出
    // div 边框实证）。
    // R5213：真表同样计入（CSS2 §17.4.1 caption 附于 table box 上下、占 wrapper
    // 流内空间）。此前真表高不含 bottom caption（caption 悬于表盒外），下游流父
    // extent 漏计致后继块上漂覆盖 caption 区（bfc-006 B3/B4：外层表高 30 vs 期望
    // 76，块起点累计上漂 70px）。painter 侧 R1672 按高含 caption 口径裁 bg，两处
    // 口径必须一致（高含 caption + 裁双行；高不含 + 只裁 top 行）。
    let bottom_caption_extent = table_box
        .children
        .iter()
        .filter(|c| {
            c.node_id.is_some_and(|id| {
                styles.get(&id).is_some_and(|s| {
                    s.display == DisplayValue::TableCaption
                        && s.caption_side == zero_style_system::property::CaptionSideValue::Bottom
                })
            })
        })
        .map(|c| c.height)
        .sum::<f32>();
    // 后处理：应用 min-height/max-height/min-width/max-width 约束
    apply_table_size_constraints(
        table_box,
        doc,
        grid,
        row_y + top_caption_mb + bottom_caption_extent,
        col_widths,
        spacing_y,
        styles,
    );

    // 后处理：更新行组（tbody/thead/tfoot）的位置以包含其所有行
    // 对于 position:relative 的行组，还需应用 inset 偏移
    update_row_group_positions(table_box, grid, styles, grid_dx, grid_dy);

    // 后处理：caption-side 定位（CSS2 §17.4.1）。
    // 当前 caption 由 taffy 作为 table 子元素按 DOM 序布局——top caption 产于行
    // 内容之后时滞留表底。R5202：top caption 累计置顶（行偏移 top_caption_extent
    // 已按 Σ top caption 高预留，见 position_cells 的 row_y 初始化）；bottom
    // caption 移到 row_y（表格内容总高）之后（既有行为）。
    // 匿名 table 包装盒（node_id=None）非 taffy 子（merge_orphan_table_run 后处理
    // 合成），真表由 taffy 把首 caption 的 margin-top 逃逸到表盒 y（probe 实测：
    // caption mt 16 → table.y += 16、caption.y = 0），包装盒无此机制——自补首
    // top caption 的 margin-top 到盒 y，与真表路径同语义（caption-position-001
    // ①：UA p margin 1em 缺失致内容整体高 16px 实证）。
    let mut top_caption_y = 0.0f32;
    let mut first_top_caption_mt: Option<f32> = None;
    // k223（CSS2 §17.4.1）：width:auto 的 caption 盒宽 = 表 wrapper content 宽——
    // caption 视同块盒 fill 其 CB（表 wrapper）。R5172 的 max-content 收缩是 taffy
    // 期近似（彼时表终宽未知），apply_table_size_constraints 已落定表宽，此处以
    // 终值修正（stretch-table-001 case7：caption 20 vs 表 40）。R5172 保留域不触
    // 臂：frame-only 空 caption（壳宽收缩，R5277/R5172 收缩例外）、float caption
    //（§9.5 shrink-to-fit）、竖排（inline 轴不在横向，FIXME 竖排 fill 语义）；
    // |Δ|≤0.5 no-op 门防 specified-width 表 caption（taffy 已 fill 恰等）churn。
    let table_width_auto_k223 = table_box
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.width, zero_css_parser::values::LengthValue::Auto));
    for child in &mut table_box.children {
        let Some(child_id) = child.node_id else {
            continue;
        };
        let Some(child_style) = styles.get(&child_id) else {
            continue;
        };
        if child_style.display != DisplayValue::TableCaption {
            continue;
        }
        if matches!(child_style.width, zero_css_parser::values::LengthValue::Auto)
            && matches!(child_style.writing_mode, WritingModeValue::HorizontalTb)
            && matches!(child_style.float, zero_css_parser::values::FloatValue::None)
            && !(child.children.is_empty()
                && table_width_auto_k223
                && child.node_id.is_some_and(|id| caption_is_frame_only(doc, id)))
        {
            let fill_w = (table_box.content_width - child.margin_left - child.margin_right).max(0.0);
            if (child.width - fill_w).abs() > 0.5 {
                child.width = fill_w;
                child.content_width =
                    (fill_w - child.padding_left - child.padding_right - child.border_left - child.border_right)
                        .max(0.0);
            }
        }
        if child_style.caption_side == zero_style_system::property::CaptionSideValue::Bottom {
            // R5213（CSS2 §17.4.1）：caption 盒水平位 = table content 缘 + 自身 margin-left。
            // caption 是 wrapper 的 taffy 子，可能被 wrapper 浮动上下文推开（taffy 把
            // caption 当块子避让 float——floats-wrap-bfc-006 B1/B3：caption rel x 被推到
            // 150），与表盒最终 §9.5 落位无关，随 y 归位一并校正。
            // **仅非浮动 caption**：float:right 的浮动 caption（float-applies-to-015）其 x
            // 是合法 float 落位，归位臂会把它从右缘拉回左缘（0.00→3.84% 实证）。
            if matches!(child_style.float, zero_css_parser::values::FloatValue::None) {
                child.x = child.margin_left;
            }
            child.y = row_y;
        } else {
            // R5213：x 归位同 bottom 臂（CSS2 §17.4.1 content 缘 + margin-left）；浮动
            // caption 同样豁免（见 bottom 臂注释，float-applies-to-015 族）。
            if matches!(child_style.float, zero_css_parser::values::FloatValue::None) {
                child.x = child.margin_left;
            }
            child.y = top_caption_y;
            if first_top_caption_mt.is_none() {
                first_top_caption_mt = resolve_table_used_length(&child_style.margin_top, child_style);
            }
            top_caption_y += child.height;
        }
    }
    if table_box.node_id.is_none()
        && let Some(mt) = first_top_caption_mt
    {
        table_box.y += mt;
    }
}

/// R2061：abspos table 经 [`layout_table`] 收到内容高后，按 CSS §10.3.7 重算垂直
/// auto-margin 居中。在 [`adjust_table_layout_inner`] 中于 `layout_table` 之后调用，
/// `entry_height` = table 进入 layout_table 前的高度（= taffy §10.5.7 stretch 高 =
/// CB 可用高 = CB_content − top − bottom；auto margin 在 stretch 期视作 0）。
///
/// 仅当满足居中条件（否则 no-op）：
/// - `is_absolute`（CB = 最近 positioned 祖先；fixed 走独立 viewport 路径不在此处理）
/// - `top` 与 `bottom` 均为 Px（双向 inset 明确才会触发 stretch + 居中方程）
/// - `height: Auto`（明确高度时 taffy 已正确居中，无须补；auto 才被 stretch）
/// - `margin-top` 或 `margin-bottom` 至少一个 Auto（否则无 auto-margin 可分配 leftover）
///
/// `leftover = entry_height − table_box.height`（≥0）按 §10.3.7 分配：
/// - mt、mb 均 auto：各取 leftover/2，table 下移 leftover/2
/// - 仅 mt auto：mt = leftover，table 下移 leftover
/// - 仅 mb auto：mb = leftover，table 留在顶（不下移）
///
/// table.y 下移量 = margin_top（坐标系无关——entry y 已是 top inset 位置，仅加 margin）。
/// 在调用方（非 layout_table 内部）调用，覆盖 build_grid 空表的早返路径与正常路径。
/// env `ZW_ABSPOS_TABLE_VCENTER=0` 关闭（kill-switch，default-on）。
fn recenter_abspos_table_vertically(
    table_box: &mut LayoutBox,
    entry_height: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    if std::env::var("ZW_ABSPOS_TABLE_VCENTER").as_deref() == Ok("0") {
        return;
    }
    if !table_box.is_absolute {
        return;
    }
    let s = match table_box.node_id.and_then(|id| styles.get(&id)) {
        Some(s) => s,
        None => return,
    };
    let both_v_inset =
        resolve_table_used_length(&s.top, s).is_some() && resolve_table_used_length(&s.bottom, s).is_some();
    let height_auto = matches!(s.height, zero_css_parser::values::LengthValue::Auto);
    let mt_auto = matches!(s.margin_top, zero_css_parser::values::LengthValue::Auto);
    let mb_auto = matches!(s.margin_bottom, zero_css_parser::values::LengthValue::Auto);
    if !(both_v_inset && height_auto && (mt_auto || mb_auto)) {
        return;
    }
    let leftover = (entry_height - table_box.height).max(0.0);
    let shift = if mt_auto && mb_auto {
        let half = leftover / 2.0;
        table_box.margin_top = half;
        table_box.margin_bottom = half;
        half
    } else if mt_auto {
        table_box.margin_top = leftover;
        leftover
    } else {
        // 仅 mb_auto：mb 吸收 leftover，table 留顶不下移。
        table_box.margin_bottom = leftover;
        0.0
    };
    table_box.y += shift;
}

/// R5374（css-tables-3 §abspos × CSS2 §10.3.7）：abspos 表的 given available-size
/// 不得超过 CB 的 available-size（crbug 1122428；absolute-tables-011 driving：CB
/// padding-box 100 + `right:-100px` + width auto → taffy shrink-to-fit available 按
/// 「CB 宽 − right」口径 = 200，表收在 max-content 136 而非 CB 宽内，应 100）。
///
/// 门（全部满足才动）：
/// - `is_absolute` 且非 `is_fixed`（fixed CB = viewport，由根级路径承载，镜像 R2061）；
/// - 父盒即 CB（`is_abspos_cb`）——static 中间层隔开时坐标换算不成立于保守跳过；
/// - CSS `width: Auto`（显式宽由 taffy 按其解析）；
/// - 现宽 > CB padding-box 宽（§abspos 钳 available 只缩不涨；shrink-to-fit 结果
///   ≤ CB 宽时维持既有值）。
///
/// 收缩走 [`layout_table_with_width_constraint`]（R4227 §17.5.2.2 列宽统一缩放）以
/// CB padding-box 宽重排；随后 §10.3.7 定位方程重定 x：left auto + right definite
/// 时盒右缘 = CB padding-box 右 − right − margin-right（x 为 CB 内容盒相对坐标，
/// right 仍定位故钳宽不改右缘）。其余 inset 组合维持 taffy x（本切片只收 driving
/// 案域）。kill-switch `ZW_ABSPOS_TABLE_AVAIL_CLAMP=0`（LazyLock 单读，R3858 教训）。
fn clamp_abspos_table_available_width(
    table_box: &mut LayoutBox,
    cb_is_abspos_cb: bool,
    cb_pb_width: f32,
    cb_pb_right_in_content: f32,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) {
    if !*ABSPOS_TABLE_AVAIL_CLAMP_ON {
        return;
    }
    if !table_box.is_absolute || table_box.is_fixed || !cb_is_abspos_cb {
        return;
    }
    let Some(style) = table_box.node_id.and_then(|id| styles.get(&id)) else {
        return;
    };
    if !matches!(style.width, zero_css_parser::values::LengthValue::Auto) {
        return;
    }
    if table_box.width <= cb_pb_width + 0.5 {
        return;
    }
    layout_table_with_width_constraint(table_box, doc, styles, inline_fonts, Some(cb_pb_width));
    // §10.3.7 定位方程：left auto + right definite → 右缘定位。padding-box 在内容盒
    // 坐标系张 [-padding_left, content_width + padding_right]，右缘即后者。
    if matches!(style.left, zero_css_parser::values::LengthValue::Auto)
        && let Some(right_px) = resolve_table_used_length(&style.right, style)
    {
        let margin_right_px = resolve_table_used_length(&style.margin_right, style).unwrap_or(0.0);
        let right_edge = cb_pb_right_in_content - right_px - margin_right_px;
        table_box.x = right_edge - table_box.width;
    }
}

/// table-sizing 架构切片 R1570：max-width/max-height 不应压缩 table 的固有内容
/// （行/列不因 max 而收缩——chromium 行为，css-tables §computing-the-table-height）。
/// 显式 width/height 的 max 约束已在行分布（target_content_h / 列宽）中处理，
/// 故此处仅影响「无显式尺寸、内容超过 max」的情况（如 min-max-size-table-content-box
/// v4 max-height:50 + 75px div → 内容 77 不被压到 34）。env-gated 做 A/B，default-on。
fn table_maxsize_no_shrink() -> bool {
    !matches!(std::env::var("ZW_TABLE_MAXSIZE_NO_SHRINK").as_deref(), Ok("0"))
}

pub(crate) fn resolve_table_used_length(
    value: &zero_css_parser::values::LengthValue,
    style: &ComputedStyle,
) -> Option<f32> {
    use zero_css_parser::values::LengthValue;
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
            px.is_finite().then_some(px as f32)
        }
    }
}

/// 应用 min-height/max-height/min-width/max-width 约束到 table 容器。
///
/// 在 position_cells 之后调用，根据 CSS 尺寸约束调整表格的实际尺寸。
fn apply_table_size_constraints(
    table_box: &mut LayoutBox,
    doc: &zero_dom::Document,
    grid: &TableGrid,
    total_row_height: f32,
    col_widths: &[f32],
    _spacing_y: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    // R1382：匿名 table 包装盒（merge_orphan_table_run 生成，无 node_id）无样式，
    // 旧实现在此 early-return，致其尺寸永不更新为 intrinsic（cell 已按 grid 定位到
    // col_sum 跨度，但表盒 width/height 留 inherited 值）。float-applies-to-001~004
    // 的 #test（块化 row-group+float）内匿名表因此报 48×0 而非 96×96。匿名表无
    // border/padding/spacing/min-max，直接按 intrinsic 落尺寸。
    let style = table_box.node_id.and_then(|id| styles.get(&id));

    let total_col_width: f32 = col_widths.iter().sum();
    let intrinsic_height = total_row_height;
    // R5213（CSS2 §17.4.1）：表盒宽 = max(表自身宽, 各 caption 边框盒宽)——caption 不被
    // build_grid 消费（R5159），宽由 caption 驱动的表（floats-wrap-bfc-006 B2/B4：
    // caption 190/192 > cell 100）此前收缩到 grid 宽，下游 table-among-floats C 步以
    // 窄宽 beside-fit 误判可行落错位（150,0）。仅取显式 Px 宽 caption 作下界——auto
    // caption 的 taffy 拉伸宽是陈旧分配值，作下界会钉死 shrink-to-fit 收缩不采。
    let caption_definite_width = table_box
        .children
        .iter()
        .filter(|c| {
            c.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                s.display == DisplayValue::TableCaption
                    && matches!(s.width, zero_css_parser::values::LengthValue::Px(v) if v.is_finite())
            })
        })
        .map(|c| c.width)
        .fold(0.0_f32, f32::max);

    // R5277（CSS2 §17.4.1/§17.5.2）：width:auto 表的 frame-only 空 caption（width:auto、
    // 无子盒、无文本）边框壳计入表 shrink-to-fit 下界。R5172 同轮把该 caption 收缩到
    // 壳宽；表若仍按 cell 残宽（空 cell min-content 9.6px floor）落宽，壳悬在窄表上，
    // 下游消费表宽的口径（float beside-fit、bg 裁剪）与 caption 实宽不一致
    //（border-right-width-applies-to-015：表 9.6 / caption 96）。definite Px 臂维持
    // R5213；auto caption 的盒宽是 taffy 陈旧分配值不可用（同 R5213 注），此处取壳和。
    // R5570：内容 caption（有子盒或文本，非 frame-only）取 max-content 边框盒宽
    //（R5172 收缩臂同源 block_max_content_width 测量）——caption 有内容时 auto 表
    // shrink-to-fit 同样以它为内容界：表 < caption 残宽（空 cell 9.6 strut）时 k223
    // fill 会把 R5172 收缩碾回表残宽（r5172 双案实证：表 9.6 / caption 270 测量恒
    // 正确，覆写在表侧）。仅 auto 表启用——指定宽表 caption 维持 fill、壳不参与
    //（margin-applies-to-015 实证）；匿名包装盒（style None）维持原收缩口径。
    let table_width_auto = style
        .as_ref()
        .is_some_and(|s| matches!(s.width, zero_css_parser::values::LengthValue::Auto));
    let caption_frame_floor = if table_width_auto {
        table_box
            .children
            .iter()
            .filter(|c| {
                c.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                    s.display == DisplayValue::TableCaption
                        && matches!(s.width, zero_css_parser::values::LengthValue::Auto)
                })
            })
            .map(|c| {
                if c.node_id.is_some_and(|id| caption_is_frame_only(doc, id)) {
                    c.padding_left + c.padding_right + c.border_left + c.border_right
                } else {
                    crate::intrinsic_sizing::block_max_content_width(c, doc, styles)
                }
            })
            .fold(0.0_f32, f32::max)
    } else {
        0.0
    };

    let (intrinsic_width, is_border_box, padding_border_w, padding_border_h, border_collapse) = match style {
        Some(style) => {
            // 计算表格内容的固有宽度（所有列宽 + spacing）。§17.6.1：collapse 模式
            // border-spacing 整体无效，列间与周界同为 0（collapsing-border-model-010a
            // 旧缺陷 spacing_total_x 未门控 → collapse 表 100 被撑到 208）。
            let spacing_x = if matches!(style.border_collapse, zero_style_system::BorderCollapseValue::Separate) {
                style.border_spacing.horizontal
            } else {
                0.0
            };
            let spacing_total_x = if col_widths.len() > 1 {
                (col_widths.len() - 1) as f32 * spacing_x
            } else {
                0.0
            };
            // §17.6.1 周界 spacing：左右各 spacing_x，仅 separated 模式。intrinsic_height 已含
            // 上下周界（position_cells 的 row_y 起始 = perimeter_y，循环每行 +spacing_y 自然
            // 产生顶部+底部周界，collapsed 行跳过 spacing 故不破坏周界语义）。
            let perimeter_x = spacing_x;
            let intrinsic_width = (total_col_width + spacing_total_x + 2.0 * perimeter_x)
                .max(caption_definite_width)
                .max(caption_frame_floor);
            // R5436（CSS2 §10.3.5 shrink-to-fit）：纯 grid extent 信号（列轨 + spacing
            // 周界，不含 caption 下界——caption 溢出表盒语义见消费点）。intrinsic_width
            // 自 R5213 起 max 了 caption definite 宽，作 beside 宽上限会把表盒撑到
            // caption 宽（chromium 表盒 = grid 宽，caption 溢出）。
            table_box.table_grid_max_width = total_col_width + spacing_total_x + 2.0 * perimeter_x;
            let is_border_box = matches!(style.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox);
            let padding_border_w =
                table_box.padding_left + table_box.padding_right + table_box.border_left + table_box.border_right;
            let padding_border_h =
                table_box.padding_top + table_box.padding_bottom + table_box.border_top + table_box.border_bottom;
            (
                intrinsic_width,
                is_border_box,
                padding_border_w,
                padding_border_h,
                style.border_collapse.clone(),
            )
        }
        None => (
            total_col_width.max(caption_definite_width),
            false,
            0.0,
            0.0,
            zero_style_system::BorderCollapseValue::Separate,
        ),
    };

    // CSS 表格的 min/max 约束应用：
    // - min-height/max-height 始终作用于 border-box（CSS Tables §table-wrapper-box）
    // - min-width/max-width 根据 box-sizing 决定参照盒

    // 应用 min-width / max-width（根据 box-sizing）
    let mut final_width = intrinsic_width;
    if let Some(style) = style {
        if let Some(min_w) = resolve_table_used_length(&style.min_width, style) {
            let min_content = if is_border_box {
                (min_w - padding_border_w).max(0.0)
            } else {
                min_w
            };
            final_width = final_width.max(min_content);
        }
        if let Some(max_w) = resolve_table_used_length(&style.max_width, style)
            && !table_maxsize_no_shrink()
        {
            let max_content = if is_border_box {
                (max_w - padding_border_w).max(0.0)
            } else {
                max_w
            };
            final_width = final_width.min(max_content);
        }
    }
    // R4020 负结果：available 上限钳不可用 taffy 分配宽近似——r1382 匿名表（taffy
    // 给 48 = 单列宽）、r1609（float 推下前 taffy 给 100）证明 taffy 对表分配非
    // available 语义，钳制净负（+7 翻绿但 3 案真回归 + 3 单测红）已回退。
    // inline-table-width-001a 族待真正的 CB 可用宽信号（独立切片）。

    // 应用 min-height / max-height（始终 border-box，与 min-height-table 测试一致）
    // CSS Tables §table-wrapper-box：min/max-height 应用到 table wrapper box（border-box 语义）。
    // 注意：即使 box-sizing: content-box，min/max-height 对表格仍按 border-box 解释，
    // 因为 min-height-table WPT 测试验证了这一行为。
    let mut final_height = intrinsic_height;
    if let Some(style) = style {
        if let Some(min_h) = resolve_table_used_length(&style.min_height, style) {
            let min_content = (min_h - padding_border_h).max(0.0);
            final_height = final_height.max(min_content);
        }
        if let Some(max_h) = resolve_table_used_length(&style.max_height, style)
            && !table_maxsize_no_shrink()
        {
            let max_content = (max_h - padding_border_h).max(0.0);
            final_height = final_height.min(max_content);
        }
    }

    // 更新 table 容器尺寸
    // CSS 表格 shrink-to-fit：当 width:auto 时，content_width 应反映
    // 实际内容宽度（所有列宽之和），而非 taffy 分配的容器宽度
    //
    // border-collapse 修正（R291/R292）：collapse 模式下，compute_column_widths
    // 用「border-center 到 border-center」列宽（含半 cell border），position_cells
    // 的行高含整 cell border；而表四边缘的 cell border 与 table border 折叠——
    // table border 胜出（更宽）时覆盖 cell border，后者不应再叠加进表尺寸。
    // 旧实现两者都计入 → 表尺寸偏大（subpixel-collapsed-borders-001 偏 5px）。
    // 扣除外边缘被覆盖的 cell border：宽扣 (左 cell.bl + 右 cell.br)/2，
    // 高扣 (顶 cell.bt + 底 cell.bb)——分别匹配列宽半 border / 行高整 border 的算法。
    // R5262：覆盖分支同样**每缘独立取最大值**——同缘各行的边缘 cell 边框带是
    // 同一条平行带的分段（几何上共线，画时同缘互叠），被表 border 覆盖的量 =
    // 该缘最大边框而非逐行求和（border-conflict-element-001e：3 行 td border
    // 1em，旧 edge_w = Σ3×20×2 = 120 → 表 140×80；chromium 表 180×140）。
    let mut edge_w = 0.0_f32;
    let mut edge_h = 0.0_f32;
    // R5282：winner-center 装配——表 border-box = extent + 周界胜者外半（covered/
    // outer 扫描与 R5241/R5278 修正臂全部让位；extent 已在槽内含各格线胜者内半）。
    let collapse_winner_wc = collapse_winner_center_table(table_box)
        && matches!(border_collapse, zero_style_system::BorderCollapseValue::Collapse)
        && !grid.rows.is_empty();
    // R5286：周界胜者半宽随装配写入表盒（paint 背景定位区内缩口径，见
    // collapsed_border_outer_half 字段注释）；非 winner-center 保持 None。
    let mut outer_half_sides = [0.0_f32; 4];
    let (outer_half_wc_w, outer_half_wc_h) = if collapse_winner_wc {
        let (wv, wh) = collapse_boundary_winners(table_box, grid, styles, doc);
        let rows = grid.rows.len();
        let half_first_w = wv.first().copied().unwrap_or(0.0) / 2.0;
        let half_last_w = wv.last().copied().unwrap_or(0.0) / 2.0;
        let half_first_h = wh.first().copied().unwrap_or(0.0) / 2.0;
        let half_last_h = wh.last().copied().unwrap_or(0.0) / 2.0;
        outer_half_sides = [half_first_h, half_last_w, half_last_h, half_first_w];
        let half_w = (wv.first().copied().unwrap_or(0.0) + wv.last().copied().unwrap_or(0.0)) / 2.0;
        let half_h = if rows > 0 {
            (wh.first().copied().unwrap_or(0.0) + wh.last().copied().unwrap_or(0.0)) / 2.0
        } else {
            0.0
        };
        (half_w.max(0.0), half_h.max(0.0))
    } else {
        (0.0, 0.0)
    };
    // R5287 收口：堆侧化字段按非零门置 Some——winner-center 但周界胜者全零
    //（hidden 周界）时回声明 border 原语义，与旧「全零门」逐值等价。
    table_box.collapsed_border_outer_half = if outer_half_sides.iter().any(|v| *v != 0.0) {
        Some(Box::new(outer_half_sides))
    } else {
        None
    };
    // R5241：cell 边框胜出（> table 自身边框）的边缘，胜出边框的外半伸出到
    // 边框中心距（content box）之外，计入表 border-box（CSS2 §17.6.2.1 折叠
    // 语义：表外缘 = 胜出边框外缘）。**每缘独立**取最大值（四缘是四条平行带：
    // 同缘各行的边缘 cell 边框带平行铺开不叠加——border-collapse-dynamic-row-001
    // 三行 ×10px 左缘外半仍是 5 不是 15；1×1 表同一 cell 同胜四缘、各缘各计半），
    // 整值入账，落尺寸时各缘取半相加。
    let mut outer_l = 0.0_f32;
    let mut outer_r = 0.0_f32;
    let mut outer_t = 0.0_f32;
    let mut outer_b = 0.0_f32;
    let mut covered_l = 0.0_f32;
    let mut covered_r = 0.0_f32;
    let mut covered_t = 0.0_f32;
    let mut covered_b = 0.0_f32;
    if matches!(border_collapse, zero_style_system::BorderCollapseValue::Collapse)
        && !grid.rows.is_empty()
        && !collapse_winner_wc
    {
        let last_col = grid.col_count;
        // 左/右边缘 cell（col_start==0 / col_end==col_count）的 border_left/right
        for row in &grid.rows {
            let Some(rb) = get_row_box(table_box, row) else {
                continue;
            };
            for cell in &row.cells {
                let is_left = cell.col_start == 0;
                let is_right = cell.col_end >= last_col;
                if !is_left && !is_right {
                    continue;
                }
                let Some(cb) = get_cell_box(rb, cell) else { continue };
                // table border 胜出（>=）时 cell border 被覆盖，才扣；否则 cell 胜出
                // 保留，其外半作表外缘（R5241）
                if is_left {
                    if table_box.border_left >= cb.border_left {
                        covered_l = covered_l.max(cb.border_left);
                    } else {
                        outer_l = outer_l.max(cb.border_left);
                    }
                }
                if is_right {
                    if table_box.border_right >= cb.border_right {
                        covered_r = covered_r.max(cb.border_right);
                    } else {
                        outer_r = outer_r.max(cb.border_right);
                    }
                }
            }
        }
        edge_w = covered_l + covered_r;
        // 顶/底边缘行（首/末行）的 border_top/bottom
        for (row_idx, row) in grid.rows.iter().enumerate() {
            let is_top = row_idx == 0;
            let is_bottom = row_idx + 1 == grid.rows.len();
            if !is_top && !is_bottom {
                continue;
            }
            let Some(rb) = get_row_box(table_box, row) else {
                continue;
            };
            for cell in &row.cells {
                let Some(cb) = get_cell_box(rb, cell) else { continue };
                if is_top {
                    if table_box.border_top >= cb.border_top {
                        covered_t = covered_t.max(cb.border_top);
                    } else {
                        outer_t = outer_t.max(cb.border_top);
                    }
                }
                if is_bottom {
                    if table_box.border_bottom >= cb.border_bottom {
                        covered_b = covered_b.max(cb.border_bottom);
                    } else {
                        outer_b = outer_b.max(cb.border_bottom);
                    }
                }
            }
        }
        edge_h = covered_t + covered_b;
    }
    // R5282：winner-center 不再扣 covered（槽内已含格线胜者内半），外半直接取
    // 周界胜者/2。
    let width_correct = if collapse_winner_wc {
        0.0
    } else {
        (edge_w / 2.0).min(final_width.max(0.0))
    };
    // R5241：行高改边框中心间距（position_cells 半分摊）后，行和内嵌的是 ½
    // edge border——扣除口径镜像宽侧取半。代数上与旧模型等价：Σ(整扣, 整
    // border 行高) ≡ Σ(半扣, 半 border 行高)；kill-switch off 时保留整扣
    //（对应未分摊行高）。
    let height_correct = if collapse_winner_wc {
        0.0
    } else if collapse_half_extent_enabled() {
        (edge_h / 2.0).min(final_height.max(0.0))
    } else {
        edge_h.min(final_height.max(0.0))
    };
    // R5278：cell 胜出缘的外半带与表自身 border 带同落 content 缘外侧同一窄条
    //（折叠边框中心 = content 缘，胜出带外半展进 [盒缘, content 缘] 窄条），故每缘
    // 只补「外半 − 自身边框」的缺口：表 border 0（R5241 原锚）补整外半；表有自身
    // border 且 cell 更宽时补 0，不再双计（collapsing-border-model-001：25 表框
    // + 50 cell 框，旧 270 → 220 = chromium 实证）。
    let (outer_half_w, outer_half_h) = if collapse_winner_wc {
        (outer_half_wc_w, outer_half_wc_h)
    } else if collapse_half_extent_enabled() {
        (
            (outer_l / 2.0 - table_box.border_left).max(0.0) + (outer_r / 2.0 - table_box.border_right).max(0.0),
            (outer_t / 2.0 - table_box.border_top).max(0.0) + (outer_b / 2.0 - table_box.border_bottom).max(0.0),
        )
    } else {
        (0.0, 0.0)
    };

    let old_border_width = table_box.width;
    // R5282：winner-center 的首/末格线 = 盒缘 + 周界胜者/2，落在自身 border 带内
    //（胜者/2 < border 时甚至越过 content 缘），cell 帧 [0, extent] 相对 content 缘
    // 偏 −(border − 胜者/2)。外半带由 content 盒吸收（content = extent + 外半 −
    // padding_border），border-box = extent + 周界外半；width = content + pb 恒等式
    // 保持。legacy 臂不动（content = extent − covered/2，外半叠在盒外）。
    if collapse_winner_wc {
        table_box.content_width = (final_width + outer_half_wc_w - padding_border_w).max(0.0);
        table_box.width = table_box.content_width + padding_border_w;
        table_box.content_height = (final_height + outer_half_wc_h - padding_border_h).max(0.0);
        table_box.height = table_box.content_height + padding_border_h;
    } else {
        table_box.content_width = (final_width - width_correct).max(0.0);
        table_box.width = table_box.content_width + padding_border_w + outer_half_w;
        table_box.content_height = (final_height - height_correct).max(0.0);
        table_box.height = table_box.content_height + padding_border_h + outer_half_h;
    }

    // R3817：CSS §10.3.7 / §17.5.2——width:auto 的 abspos display:table（left+right
    // 确定 + margin-left/right auto）收缩到列宽和后，over-constrained 方程的 leftover
    // 应由两侧 auto margin 均分水平居中。taffy 在收缩前（表仍填满 CB）已把 auto margin
    // 解析为 0，收缩后未重新居中（position-absolute-center-006：表收 100 后 x 留
    // left=0，应居中于 200px CB 的 x=50）。镜像 shrink_table_to_block_content 尾部的
    // 同款居中臂（该臂只覆盖 grid 为空的早返路径）；仅 abspos 直接子需要——非 abspos
    // 表的 auto margin 居中由 taffy 处理，且仅水平（垂直居中见
    // recenter_abspos_table_vertically）。
    let both_margins_auto = style.is_some_and(|s| {
        matches!(s.margin_left, zero_css_parser::values::LengthValue::Auto)
            && matches!(s.margin_right, zero_css_parser::values::LengthValue::Auto)
    });
    let new_border_width = table_box.width;
    if table_box.is_absolute && both_margins_auto && new_border_width + 0.5 < old_border_width {
        let margin = (old_border_width - new_border_width) / 2.0;
        table_box.x += margin;
        table_box.margin_left = margin;
        table_box.margin_right = margin;
    }
}

/// 更新行组的位置，使其包含所有子行。
///
/// 在 position_cells 之后调用，根据行组的视觉位置更新其 LayoutBox。
/// 这确保行组的背景色、边框等绘制在正确的位置。
fn update_row_group_positions(
    table_box: &mut LayoutBox,
    grid: &TableGrid,
    styles: &HashMap<NodeId, ComputedStyle>,
    grid_dx: f32,
    grid_dy: f32,
) {
    // 收集每个行组的视觉行索引
    let mut rg_rows: HashMap<usize, Vec<usize>> = HashMap::new();
    for (visual_idx, row) in grid.rows.iter().enumerate() {
        if let Some(rg_idx) = row.row_group_index {
            rg_rows.entry(rg_idx).or_default().push(visual_idx);
        }
    }

    if rg_rows.is_empty() {
        return;
    }

    // 读取 border-spacing（§17.6.1 collapse 模式整体无效——行间推进/行组高度累计
    // 与周界同受门控，与 position_cells 源头清零口径一致；
    // collapsing-border-model-010a：collapse 表行组盒按 50px spacing 下坠与 cell 错位、
    // tbody 行带露表底红色）
    let separated = table_box
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.border_collapse, zero_style_system::BorderCollapseValue::Separate));
    let (spacing_x, spacing_y) = if separated {
        table_box
            .node_id
            .and_then(|id| styles.get(&id))
            .map(get_border_spacing)
            .unwrap_or((0.0, 0.0))
    } else {
        (0.0, 0.0)
    };
    // §17.6.1 周界 spacing（顶部），仅 separated 模式——与 position_cells 的 row_y 起始一致，
    // 否则行组位置会与行位置错位。
    let perimeter_y = spacing_y;
    // R2050：水平周界 spacing（行组背景覆盖 cell grid，不含左右周界，与行盒一致）。
    let perimeter_x = spacing_x;
    // R5262：collapse 格线原点平移由 position_cells 传入（同源同门——真表容器
    // 判定在调用侧；行组盒落在 table content 帧，x/y 随格线移动；first_row_y 由
    // 本函数游标重导出而非读实际行盒，须镜像同一平移，否则行组盒与行/cell 错位
    // ½外缘带）。

    // 预计算所有行的 y 位置和高度（不可变借用阶段）
    let mut row_positions: Vec<(f32, f32)> = Vec::with_capacity(grid.rows.len());
    // R1653：caption-side:top caption 占据顶部，行组盒 y 须与 position_cells 的 cell 一致下移
    // caption 高度（否则行组盒与 cell 错位 + 与 caption overlap）。
    let mut row_y = perimeter_y + grid_dy + top_caption_extent(table_box, styles);
    for (row_idx, row) in grid.rows.iter().enumerate() {
        // visibility:collapse 的行高度为 0（CSS Tables §4.1），与 position_cells 对齐。
        let row_collapsed = grid.collapsed_rows.get(row_idx).copied().unwrap_or(false);
        let row_height = if row_collapsed {
            0.0
        } else if let Some(rb) = get_row_box(table_box, row) {
            let mut h = 0.0f32;
            for cell in &row.cells {
                let cell_box = if let Some(rg_idx) = cell.parent_rg_idx {
                    rb.children.get(rg_idx).and_then(|rg| rg.children.get(cell.child_index))
                } else {
                    rb.children.get(cell.child_index)
                };
                if let Some(cell_box) = cell_box {
                    // R5282：winner-center 下 cell 盒高已被 position_cells 落为行槽
                    // （grid_shift_ok 臂，槽 = 胜者口径），直接取即与装配循环同源；
                    // 不可再减框重推（盒高已非 border-box，减框会双扣半带）。
                    h = h.max(cell_box.height);
                }
            }
            // 空 cell 行高度 0（无 strut，见 position_cells 同步注释）；separated
            // 空行（无 cell、指定高，已入 grid）取 position_cells 落定的行盒高。
            h.max(if row.cells.is_empty() { rb.height } else { 0.0 })
        } else {
            0.0
        };
        row_positions.push((row_y, row_height));
        // 折叠行不贡献与相邻行之间的 border-spacing（CSS Tables §4.1）。
        row_y += row_height + if row_collapsed { 0.0 } else { spacing_y };
    }

    // 计算需要更新的行组位置
    let mut updates: Vec<(usize, f32, f32, f32, f32)> = Vec::new();

    for (rg_idx, visual_indices) in &rg_rows {
        let Some(row_group) = table_box.children.get(*rg_idx) else {
            continue;
        };

        // 计算行组的视觉起始 y 和总高度（含 spacing）
        let mut first_row_y = 0.0f32;
        let mut total_h = 0.0f32;
        let mut found_first = false;

        // R3825：collapsed 行的邻接 border-spacing 一并剔除（CSS Tables §4.1——折叠
        // track 视同不存在，spacing 仅存在于相邻可见 track 之间）。行位循环已跳过折叠行
        // spacing（上段 row_y 累计），本处行组盒高度此前仍按「每行 +spacing」累计 →
        // 折叠行残留一段 spacing 高（visibility-collapse-border-spacing-001：tbody 盒
        // 多 10px，outline/背景错位，chromium 无此带）。
        let mut last_row_collapsed = false;
        for &visual_idx in visual_indices {
            let row_collapsed = grid.collapsed_rows.get(visual_idx).copied().unwrap_or(false);
            if let Some(&(ry, rh)) = row_positions.get(visual_idx) {
                if !found_first {
                    first_row_y = ry;
                    found_first = true;
                }
                total_h += rh + if row_collapsed { 0.0 } else { spacing_y };
                last_row_collapsed = row_collapsed;
            }
        }
        // 最后一行之后不需要额外的 spacing（仅当末个贡献行是可见行——折叠行未加 spacing）
        if total_h > 0.0 && spacing_y > 0.0 && !last_row_collapsed {
            total_h -= spacing_y;
        }

        // 行组的 relative 偏移（position:sticky 在 paint 期按滚动视口计算，不预偏移）
        let mut rel_dx = 0.0f32;
        let mut rel_dy = 0.0f32;
        if row_group.is_relative && !row_group.is_sticky {
            rel_dx = resolve_length_inset(row_group, styles, true);
            rel_dy = resolve_length_inset(row_group, styles, false);
        }

        // R5287：winner-center collapse 表——行组盒跨 = 行网格区（外延 − 周界
        // 胜者半宽，与 col 背景网格区同口径；bc-rowgroup-001 aqua ref 287 宽 vs
        // 旧 content_width 283 = extent − 整周界 border，R5282 装配把 content
        // 盒扣成 final + 外半 − padding_border 已含整 border）。字段 None
        // （separated/border-center）回原语义（2×perimeter_x 周界 spacing 扣除）。
        let rg_width = if let Some(outer_half) = &table_box.collapsed_border_outer_half {
            (table_box.width - outer_half[3] - outer_half[1]).max(0.0)
        } else {
            table_box.content_width - 2.0 * perimeter_x
        };

        updates.push((
            *rg_idx,
            rel_dx + perimeter_x + grid_dx,
            first_row_y + rel_dy,
            rg_width,
            total_h,
        ));
    }

    // 应用更新（可变借用阶段）
    for (rg_idx, new_x, new_y, new_w, new_h) in updates {
        if let Some(row_group) = table_box.children.get_mut(rg_idx) {
            row_group.x = new_x;
            row_group.y = new_y;
            row_group.width = new_w;
            row_group.height = new_h;
            // R5510：行组盒同位不变式补写（同 position_cells 行盒注释——total_h 由
            // 本 pass 写入，content_height 留旧值会同型叠加 backfill 欠计 delta）。
            // 同款门控：仅 r109 载体域（无条件补写改变 arm② delta 叠加，tao-087/
            // 088 确定性回归）。
            if (row_group.content_height - new_h).abs() > 0.5 && subtree_has_r109_split(row_group) {
                row_group.content_height = new_h;
            }
        }
    }
}

/// 刀 k215 table `height:stretch` CB 解析 + rowspan 跨行 cell 高装配。
#[cfg(test)]
mod k215_table_stretch_tests;
/// 刀 k223 caption width:auto fill 表 wrapper content 宽（CSS2 §17.4.1）。
#[cfg(test)]
mod k223_caption_fill_tests;
/// R5318 替换叶盒 cell intrinsic 固有宽（css-sizing-3 §5.1 + CSS2 §10.3.2，c42-ibx-pad-000）。
#[cfg(test)]
mod r5318_replaced_leaf_cell_tests;
/// R5516 匿名 cell margin 抑制 + 行高分配输入 aware floor（CSS2 §17.4/§17.5.3）。
#[cfg(test)]
mod r5516_implicit_cell_margin_tests;
#[cfg(test)]
mod tests;

/// R5474：vertical table-cell 行内轴 stretch 双计修正（postprocess 修正型）。
///
/// 病理（block-flow-direction-slr-058/vlr-018/vrl-017/srl-057 chrome oracle
/// /tmp/zw-p4443/e5474 定谳）：vertical `display:table-cell`（R4432 单孤儿 cell
/// 匿名表包装 → 1×1 grid）下，cell 的块级子经 R109 匿名块包装层，taffy 帧 vs
/// cell htb 帧错配行内轴 stretch 出 junk——extract 后子 h = CB 行内 content +
/// 自身纵向 frame 双计（slr-058 子 h=220=180+40 vs chrome 180；ch=180 vs 140）。
/// chrome 口径（css-writing-modes-3 §7.1 行内轴 fill＋CSS2 §10.3.5）：块级子
/// border-box = CB 行内 content、content-box 扣自身纵向 frame；cell 自身 height
///（CSS content-box 语义）= 显式值。
///
/// gate：vertical wm + TableCell + 显式 height Px>0 + ≥1 块级（Block/ListItem）
/// 子 + 直系无脱流（float/abs/fixed）子。修正只触 height Auto 的后代块级盒
///（definite 子不动）；修正层向上收缩容器高（body 残撑 40 出像素 diff），根盒
///（html）不入——竖排根 normalize 域（R5498）自有口径。kill-switch
/// `ZW_CELL_VFIX=0`。
pub fn fix_vertical_table_cell_inline_stretch(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    if std::env::var("ZW_CELL_VFIX").as_deref() == Ok("0") {
        return;
    }
    fix_cell_vfix_walk(root, styles, true);
}

/// [`fix_vertical_table_cell_inline_stretch`] 递归体。返回本子树内是否有修正
/// 发生（self 或下方）；调用层据此收缩自身容器高（is_root 层不收缩）。
fn fix_cell_vfix_walk(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, is_root: bool) -> bool {
    use zero_css_parser::values::DisplayValue;
    use zero_css_parser::values::LengthValue;

    fn fix_descendants(b: &mut LayoutBox, v: f32, styles: &HashMap<NodeId, ComputedStyle>) {
        for c in &mut b.children {
            if c.is_absolute || c.is_fixed || !matches!(c.float, FloatValue::None) {
                continue;
            }
            let is_block = c
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.display, DisplayValue::Block | DisplayValue::ListItem))
                || c.is_block_level;
            if !is_block {
                continue;
            }
            let h_auto = c
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.height, LengthValue::Auto));
            if h_auto {
                let frame_v = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
                c.height = v;
                c.content_height = (v - frame_v).max(0.0);
                // R1978 同步：paint width_matches 比较 inline_layout_width 与 IFC 宽
                //（= content_height），改 height 后同步保 Path A。
                c.inline_layout_width = c.content_height;
            }
            fix_descendants(c, v, styles);
        }
    }

    let mut fixed_below = false;
    for child in &mut b.children {
        fixed_below |= fix_cell_vfix_walk(child, styles, false);
    }

    let fixed_self = 'gate: {
        let Some(id) = b.node_id else {
            break 'gate false;
        };
        let Some(s) = styles.get(&id) else {
            break 'gate false;
        };
        if !matches!(s.display, DisplayValue::TableCell) || !s.writing_mode.is_vertical_block_flow() {
            break 'gate false;
        }
        let LengthValue::Px(v) = s.height else {
            break 'gate false;
        };
        let v = v as f32;
        if !v.is_finite() || v <= 0.0 {
            break 'gate false;
        }
        if b.children
            .iter()
            .any(|c| c.is_absolute || c.is_fixed || !matches!(c.float, FloatValue::None))
        {
            break 'gate false;
        }
        let has_block_child = b.children.iter().any(|c| {
            c.node_id
                .and_then(|nid| styles.get(&nid))
                .is_some_and(|s| matches!(s.display, DisplayValue::Block | DisplayValue::ListItem))
                || c.is_block_level
        });
        if !has_block_child {
            break 'gate false;
        }
        // cell 自身：CSS height 为 content-box 语义（chrome cell h=180=显式值+frame 0）。
        let cell_frame_v = b.border_top + b.border_bottom + b.padding_top + b.padding_bottom;
        b.height = v + cell_frame_v;
        b.content_height = v;
        fix_descendants(b, v, styles);
        true
    };

    if !fixed_self && !fixed_below {
        return false;
    }
    if is_root {
        return true;
    }
    if fixed_self {
        // fixed_self：本层高度刚由 CSS 显式 height 权威设定（content-box 语义 +
        // frame）。definite 子 bottom 小于 cell 是常态（内容不足不缩 cell），子
        // 内容收缩步不得回写覆盖（test 3 definite 子 cell 180→120 翻车教训）。
        return true;
    }
    // 收缩本层容器高：修正子树内 cell 高变化后，容器残撑旧值（slr-058 body
    // h=220 应 180——差 40 的底部空白入像素 diff）。h = max(在流子 bottom) +
    // frame、ch = h − frame。
    let max_bottom = b
        .children
        .iter()
        .filter(|c| !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None))
        .map(|c| c.y + c.height + c.margin_bottom)
        .fold(0.0_f32, f32::max);
    if max_bottom > 0.0 {
        let frame = b.border_top + b.border_bottom + b.padding_top + b.padding_bottom;
        let new_h = max_bottom + frame;
        if (new_h - b.height).abs() > 0.5 {
            b.height = new_h;
            b.content_height = (new_h - frame).max(0.0);
        }
    }
    true
}
