//! 多列（multicol）布局 paint helper — 列参数计算 + balance 列高 + column-rule 绘制。
//!
//! R1694 从 painter/text.rs 抽离（text.rs 减负，单文件超 2000 行 guideline）。
//! 独立纯函数 + paint_column_rules Painter 方法 + 专属单测。

use zero_css_parser::values::LengthValue;
use zero_layout_engine::LayoutBox;
use zero_render_foundation::color::Color;
use zero_render_foundation::geometry::Rect;
use zero_render_foundation::primitive::{LineCap, StrokePrimitive};
use zero_style_system::{ColumnCountComputedValue, ColumnWidthComputedValue, ComputedStyle, WritingModeValue};

use crate::paint::color::resolve_color_current;

/// 多列布局的列信息（用于 inline 内容的列分布）。
pub(super) struct MulticolInfo {
    /// 列数
    pub(super) col_count: usize,
    /// 单列宽度
    pub(super) col_width: f32,
    /// 列间距
    pub(super) gap: f32,
}

/// 从 ComputedStyle 计算多列参数（paint 侧）。
///
/// 返回 `None` 表示不需要多列布局（column-count: auto 且 column-width: auto）。
/// R2193：经 layout 共享 `compute_column_info`（multicol.rs）解析列几何，消除 paint 此前内联
/// 重复 + 4 处分歧（gap 默认值 / col_width Percentage / min_width.max(1) / count≤1 guard）。
/// `compute_column_info` 内部从 `style.font_size` 推 font_size_px（与旧 paint 形参同源），故移除
/// `font_size_px` 形参。
pub(super) fn compute_multicol_info_for_paint(style: &ComputedStyle, container_width: f32) -> Option<MulticolInfo> {
    zero_layout_engine::multicol::compute_column_info(style, container_width).map(|ci| MulticolInfo {
        col_count: ci.count,
        col_width: ci.column_width,
        gap: ci.gap,
    })
}

/// R1424：multicol balance 列高 target_h（ceil(行数/列数) × 平均行高）。
///
/// 使各列填到 `ceil(N/C)` 行（front-loaded，末列收尾），匹配 chromium LayoutNG balancing
/// （如 44 行/6 列 → ceil=8 行/列 → 8,8,8,8,8,4）。旧 `total_height/col_count`（=7.33 行）
/// 给 8,7,8,7,7,7（更均匀但非 chromium）。仅当行数不能整除列数时二者不同（整除时 ceil=N/C
/// 等价）。非均匀行高用平均行高近似。
pub(super) fn multicol_balance_target_height(num_lines: usize, col_count: usize, total_height: f32) -> f32 {
    if num_lines > 0 && col_count > 0 {
        let lines_per_col = num_lines.div_ceil(col_count) as f32;
        lines_per_col * (total_height / num_lines as f32)
    } else if col_count > 0 {
        total_height / col_count as f32
    } else {
        total_height
    }
}

/// R1862：判定 inline-content multicol 的哪些列实际有内容。
///
/// `store_inline_multicol_columns`（inline_finalization.rs）把每行 fragment.x 加上
/// `col_idx×(col_w+gap)` 列偏移后存入 `inline_layout`，故某列是否有内容 = 是否存在
/// fragment.x 落在该列范围 `[col_idx×stride, col_idx×stride+col_w]`（stride = col_w+gap）。
///
/// 供 `paint_column_rules` 实现 CSS Multicol §5.2「列分隔线仅在相邻两列都有内容时绘制」：
/// `column-fill:auto` 容器内容只填满部分列时（如 columnfill-auto-max-height-001 内容仅
/// 在 col1），空列侧的 rule 不应绘制（旧实现因无 block 子而跳过检查 → 误画 red rule）。
pub(super) fn inline_multicol_used_columns(
    inline_layout: &[zero_layout_engine::types::InlineLayoutLine],
    col_w: f32,
    gap: f32,
    count: usize,
) -> Vec<bool> {
    let stride = col_w + gap;
    let mut used = vec![false; count];
    if stride <= 0.0 || col_w <= 0.0 || count == 0 {
        return used;
    }
    for line in inline_layout {
        for frag in &line.fragments {
            let col_idx = (frag.x / stride).floor();
            if col_idx < 0.0 {
                continue;
            }
            let col_idx = col_idx as usize;
            if col_idx >= count {
                continue;
            }
            let start = col_idx as f32 * stride;
            if frag.x >= start - 0.5 && frag.x < start + col_w + 0.5 {
                used[col_idx] = true;
            }
        }
    }
    used
}

/// 解析通用 LengthValue 为 px，与 layout（`multicol.rs` length_to_px）一致。
fn resolve_length_px(l: &LengthValue, content_width: f32, font_size_px: f32) -> f32 {
    match l {
        LengthValue::Px(v) => *v as f32,
        LengthValue::Em(v) => *v as f32 * font_size_px,
        LengthValue::Ex(v) => *v as f32 * font_size_px * 0.8,
        LengthValue::Rex(v) => *v as f32 * 16.0 * 0.8,
        LengthValue::Cap(v) => *v as f32 * font_size_px * 0.8,
        LengthValue::Rcap(v) => *v as f32 * 16.0 * 0.8,
        LengthValue::Percentage(p) => *p as f32 / 100.0 * content_width,
        LengthValue::Rem(v) => *v as f32 * 16.0,
        LengthValue::Vw(v) => *v as f32 * 8.0,
        LengthValue::Vh(v) => *v as f32 * 6.0,
        LengthValue::Vmin(v) => *v as f32 * 6.0,
        LengthValue::Vmax(v) => *v as f32 * 8.0,
        LengthValue::Ch(v) => *v as f32 * 8.0,
        LengthValue::Rch(v) => *v as f32 * 8.0,
        LengthValue::Ic(v) => *v as f32 * font_size_px,
        LengthValue::Ric(v) => *v as f32 * 16.0,
        LengthValue::FitContent(inner) => resolve_length_px(inner, content_width, font_size_px),
        _ => 0.0,
    }
}

/// 解析 column-gap 为 px，与 layout（`multicol.rs:161-165`）保持一致：
/// CSS Multi-column §4.1：column-gap 初始 = normal，对 multicol = 1em（default_impl 用
/// `LengthValue::Auto` 作 normal sentinel，gap 不接受 auto 故无冲突）。显式长度（Px/em/%/rem）
/// 经 `resolve_length_px` 解析。修复前 paint 把 Auto/em/% 当 0 → 与 layout 不一致 → 多列的
/// column-rule X 坐标偏离实际列位置（3+ 列可见）。
fn column_gap_px(style: &ComputedStyle, content_width: f32) -> f32 {
    let font_size_px = match style.font_size {
        LengthValue::Px(s) => s as f32,
        _ => 16.0,
    };
    match style.column_gap {
        // CSS Multicol §4.1：normal（Auto sentinel）→ 1em。
        LengthValue::Auto => font_size_px,
        _ => resolve_length_px(&style.column_gap, content_width, font_size_px),
    }
}

impl super::super::Painter {
    /// 绘制多列布局的 column-rule（列之间的分隔线）。
    pub(crate) fn paint_column_rules(&mut self, box_node: &LayoutBox, abs_x: f32, abs_y: f32, style: &ComputedStyle) {
        // R5604（css-multicol-2 #cwr + css-gaps-1 §gap-rules）：wrap 行模型容器改走
        // wrap 规则路径——列条按 wrap 行分段（行隙断开）、行规则绘于行隙带中央、
        // cap-start/end inset 作用于逻辑线两端。legacy 连续列条与 ref 分段形不符
        //（multicol-gap-decorations-037/038：行隙白隙 + 行规则 + 负 inset 越缘 ink
        // overflow）。单 wrap 行（rows<2）返回 false 回落 legacy（连续列条不变）。
        if box_node.column_wrap_rows
            && self.paint_multicol_wrap_gap_rules(box_node, abs_x, abs_y, style)
        {
            return;
        }
        // 计算 column-count（count_derived = 列数由宽度推导而非显式 column-count，
        // 供下方 spanner 分段平衡占用口径判定）。
        let (count, count_derived) = match &style.column_count {
            ColumnCountComputedValue::Auto => match &style.column_width {
                ColumnWidthComputedValue::Auto => return,
                ColumnWidthComputedValue::Length(w) => {
                    let content_w = box_node.content_width;
                    if content_w <= 0.0 {
                        return;
                    }
                    let font_size_px = match style.font_size {
                        LengthValue::Px(s) => s as f32,
                        _ => 16.0,
                    };
                    // 与 layout（multicol.rs compute_column_info）一致：解析 column-width
                    //（em/%/rem 经 resolve_length_px），负值非法 → 无多列，0 < w < 1 clamp ≥1px
                    //（CSS Multicol §3.1，zero-column-width-layout）。
                    let w = resolve_length_px(w, content_w, font_size_px);
                    if w < 0.0 {
                        return;
                    }
                    let w = w.max(1.0);
                    let gap: f32 = column_gap_px(style, content_w);
                    (((content_w + gap) / (w + gap)).max(1.0).floor() as u32, true)
                }
            },
            ColumnCountComputedValue::Number(n) => (*n, false),
        };

        if count < 2 {
            return;
        }

        // css-gaps-1 列表模型：paint 取首段首样式（列表虚线渲染后置，FIXME 挂账）。
        if matches!(
            zero_css_parser::values::rule_style_list_first_style(&style.column_rule_style),
            Some(zero_css_parser::values::ColumnRuleStyleValue::None)
                | Some(zero_css_parser::values::ColumnRuleStyleValue::Hidden)
        ) {
            return;
        }

        let content_x = abs_x + box_node.border_left + box_node.padding_left;
        let content_y = abs_y + box_node.border_top + box_node.padding_top;
        let content_w = box_node.content_width;
        let content_h_raw = box_node.content_height;
        // R5572：嵌套行填充分布的内容范围钳 rule 高——definite 高度容器 content_height
        // 为样式值（＞实际内容范围，multicol-breaking-001 inner 高 300 内容止于 200），
        // 空窗无 rule（ref 实证第 3 片窗口仅背景延续）。auto 高容器 layout 侧已把
        // content_height 修正为范围值，钳取 min 后不变。
        let content_h = box_node
            .multicol_extent_hints
            .as_ref()
            .and_then(|h| h.inline_rule_extent)
            .map_or(content_h_raw, |e| e.min(content_h_raw));

        if content_w <= 0.0 || content_h <= 0.0 {
            return;
        }

        let gap: f32 = column_gap_px(style, content_w);

        // column-rule-width 关键字与 border-width 同值（CSS Multi-column：thin=1/medium=3/thick=5px，
        // 与 parse_basic.rs border-width 关键字 + Chromium 一致）。修复前 Medium=2/Thick=3 偏离。
        // css-gaps-1 列表模型：paint 取首段首宽（列表分段宽度渲染后置，FIXME 挂账）。
        let rule_w: f32 = match zero_css_parser::values::rule_width_list_first_width(&style.column_rule_width) {
            Some(zero_css_parser::values::ColumnRuleWidthValue::Medium) => 3.0,
            Some(zero_css_parser::values::ColumnRuleWidthValue::Thin) => 1.0,
            Some(zero_css_parser::values::ColumnRuleWidthValue::Thick) => 5.0,
            Some(zero_css_parser::values::ColumnRuleWidthValue::Length(length)) => {
                let font_size_px = match style.font_size {
                    LengthValue::Px(s) => s as f32,
                    _ => 16.0,
                };
                zero_style_system::computed::resolve_length(
                    length,
                    font_size_px as f64,
                    Some(content_w as f64),
                    Some(content_h as f64),
                ) as f32
            }
            None => 3.0,
        };

        // CSS Multi-column §4.3：column-rule-color 初始 = currentColor，须按元素自身 color 解析
        //（color_value_to_render 无元素上下文会把 currentColor 回落黑色）。与 background-color 同模式。
        // css-gaps-1 列表模型：paint 取首段首色（列表装饰色渲染后置，FIXME 挂账）。
        let rule_color = resolve_color_current(
            zero_css_parser::values::rule_color_list_first_color(&style.column_rule_color)
                .unwrap_or(&zero_css_parser::values::ColorValue::CurrentColor),
            &style.color,
        );
        let col_w = (content_w - (count as f32 - 1.0) * gap) / count as f32;
        if col_w <= 0.0 {
            return;
        }
        // R1429：column-fill:auto + 明确高度 + inline 内容溢出时，layout 侧（store_inline_multicol_columns）
        // 创建了溢出列（实际列数 > style column-count，存于 multicol_overflow_column_count）。column-rule
        // 须在每个间隙（含溢出间隙）绘制——CSS Multicol §8.2：溢出列在容器内容边外水平延伸。
        // col_w 仍按 style count 计算（溢出列保持原列宽），仅循环范围扩到 actual_count。
        let actual_count = box_node
            .multicol_extent_hints
            .as_ref()
            .and_then(|h| h.overflow_column_count)
            .unwrap_or(count);
        // R1029：column-span:all spanner 使 column-rule 在 spanner 处中断（CSS Multicol §6.1）。
        // 检测直接子元素中的 spanner（in-flow + column_span_offsets 被清空 + 全宽——非 spanner
        // 的列子元素被 position_multicol_children narrow 到 col_w 且 column_span_offsets 非空），
        // 把 rule 的 [0, content_h] Y 范围按 spanner Y 区间分段，每段独立绘制。
        // 非 spanner 容器 → spanner_ranges 空 → segments = [(0, content_h)] → 行为不变（零回归）。
        // R4521：nested-spanner wrapper（is_nested_spanner_wrapper，R1341 synth 整体绘制）
        // 不是 spanner——它恰好满宽，但其内部列把内容分布到容器各列，rule 不应在它处中断
        //（children-height-007：外层 rule 被「满宽子 = spanner」误判整段切除）。
        let spanner_ranges: Vec<(f32, f32)> = box_node
            .children
            .iter()
            .filter(|c| {
                !c.is_absolute
                    && !c.is_fixed
                    && !c.is_nested_spanner_wrapper
                    && c.column_span_offsets.is_empty()
                    && c.width >= content_w - 1.0
            })
            .map(|c| (c.y, c.y + c.height))
            .collect();
        let mut segments: Vec<(f32, f32)> = vec![(0.0, content_h)];
        // css-gaps-1 §3.2 rule-break:none（https://drafts.csswg.org/css-gaps-1/#column-rule-break）：
        // gap decoration 不在可见交点起止，「a single continuous decoration is painted from one
        // end of the gap to the other」——跳过 spanner 分段，rule 全高连续贯穿 spanner 带
        //（multicol-gap-decorations-026 ref 金条 [2,102]；020 ref 蓝条全高，修复前断口 ~0.42%
        // 潜伏于 1% 差分阈下）。normal/intersection 维持 §6.1 spanner 断段（CSS Multicol
        // §6.1 既有行为；multicol 容器 column-rule-break:normal 视同 intersection）。
        if !matches!(
            style.column_rule_break,
            zero_css_parser::values::RuleBreakValue::None
        ) {
            for &(s_start, s_end) in &spanner_ranges {
                let mut next = Vec::new();
                for (seg_start, seg_end) in segments {
                    if s_end <= seg_start || s_start >= seg_end {
                        // spanner 与 segment 无重叠，保留整段。
                        next.push((seg_start, seg_end));
                    } else {
                        // 重叠：保留 spanner 之前/之后的剩余部分。
                        if s_start > seg_start {
                            next.push((seg_start, s_start));
                        }
                        if s_end < seg_end {
                            next.push((s_end, seg_end));
                        }
                    }
                }
                segments = next;
            }
        }
        // R5573：box-decoration-break:clone 逐片段分段（css-break-3 §4.1 break-decoration）
        // ——每片段 rule 覆盖该行内容预算 [k×slice, k×slice+budget]（ref 004：两片段
        // fuchsia rule 各 0..100，片段 2 内容仅 80 但 rule 达预算；非 clone 或非嵌套
        // 行填充路径 hints_slice/hints_budget 为 0 → 走既有分段）。与 spanner 分段
        // 叠加未定义（FIXME：clone×spanner 组合挂账，此处以行分段为准）。
        let hints_slice = box_node
            .multicol_extent_hints
            .as_ref()
            .map_or(0.0, |h| h.fragment_slice);
        let hints_budget = box_node.multicol_extent_hints.as_ref().map_or(0.0, |h| h.row_budget);
        if matches!(
            style.box_decoration_break,
            zero_style_system::BoxDecorationBreakValue::Clone
        ) && hints_slice > 0.5
            && hints_budget > 0.5
        {
            let rows_extent = box_node
                .multicol_extent_hints
                .as_ref()
                .and_then(|h| h.inline_rule_extent)
                .unwrap_or(content_h_raw);
            let rows = ((rows_extent + 0.5) / hints_slice).ceil().max(1.0) as usize;
            segments = (0..rows)
                .map(|k| {
                    let start = k as f32 * hints_slice;
                    (start, (start + hints_budget).min(content_h_raw))
                })
                .filter(|&(s, e)| e > s + 0.5)
                .collect();
        }

        // R5605（css-gaps-1 §3.4 visibility-items + css-multicol-1 §7 平衡，multicol-gap-decorations-026）：
        // 推导列数 + balance + spanner 容器的 gap 活性改按 spanner 分段平衡的列占用判定——
        // spanner 把列流分成前后 region（css-multicol §6.1），各 region 按列高上限做最小列数
        // 平衡（ceil(region 流高 / 列高) 列），spanner 后 region 从下一列接续；gap i 仅当相邻
        // 两列均被某 region 占用时绘制。026：region0 36px→1 列 + region1 108px→2 列 = 占用列
        // {0,1,2} → gap0/1 两条。既有切片片段口径把 region 平衡切片产生的每列片段都算「有
        // 内容」，误给 13 条（REF 金条仅 2 条，11 条多余金规则 ~1.12% 为 026 红的大头）。
        // 显式 column-count（020：3 列顺序填充全占用）与 column-fill:auto 容器不适用此口径，
        // 走既有逐列内容判定（FIXME：分段平衡口径与显式列数/顺序填充的组合挂账）。
        let spanner_balance_occupied: Option<usize> = if count_derived
            && !spanner_ranges.is_empty()
            && matches!(style.column_fill, zero_style_system::ColumnFillComputedValue::Balance)
        {
            let mut region_heights = vec![0.0f32; spanner_ranges.len() + 1];
            for c in &box_node.children {
                if c.is_absolute
                    || c.is_fixed
                    || c.is_nested_spanner_wrapper
                    || c.column_span_offsets.is_empty()
                {
                    continue;
                }
                // 子盒 region 归属按其片段列顶（cso[4] col_top）：落在某 spanner 底之后 →
                // 该 spanner 之后的 region，否则属首个 spanner 之前的 region0。026：
                // region0 子盒 col_top=0、region1 子盒 col_top=22.57（spanner 底）。
                // 子盒 height 为未切片流高（切片只影响渲染位置），region 内求和即 region 流高。
                let col_top = c.column_span_offsets[0].4;
                let region_idx = spanner_ranges
                    .iter()
                    .position(|&(_, s_end)| col_top >= s_end - 0.5)
                    .map_or(0, |i| i + 1);
                region_heights[region_idx] += c.height;
            }
            Some(
                region_heights
                    .iter()
                    .map(|&h| if h > 0.5 { ((h / content_h).ceil() as usize).max(1) } else { 0 })
                    .sum(),
            )
        } else {
            None
        };

        for i in 1..actual_count {
            // CSS Multi-column §5.2：列分隔线仅在两列都有内容时绘制。
            // 检查第 i-1 列（left）和第 i 列（right）是否有内容：
            // - block 子：按子元素 x（position_multicol_children 已设为列内坐标）判定列归属；
            // - inline 内容（column-fill:auto + 纯文本，无 block 子）：按 store_inline_multicol_columns
            //   存的 inline_layout fragment.x 判定（每个 fragment.x 已加 col_idx×(col_w+gap) 列偏移）。
            //   修 columnfill-auto-max-height-001：内容仅填满 col1 时不应在 col1/col2 间隙画 rule。
            // - 无子元素信息（单元测试场景）：默认绘制。
            let col_left_start = (i - 1) as f32 * (col_w + gap);
            let col_right_start = i as f32 * (col_w + gap);
            let in_col = |x: f32, start: f32| x >= start - 0.5 && x < start + col_w + 0.5;
            // R5573：stored 行布局（嵌套行填充路径）优先 inline 臂——子盒（如 <br>）
            // 主 x 恒 0（col 0）会毒化 children 臂列归属判定（004 inner fuchsia rule
            // 全缺根因），stored fragments x 已含列偏移为权威内容位图。
            let (has_left_content, has_right_content) =
                if let Some(occupied) = spanner_balance_occupied {
                    // R5605 分段平衡占用：gap i 连接列 i-1|列 i（i 从 1 起），两列均被占用
                    // ⇔ i < occupied（026 occupied=3 → i∈{1,2} 画、i≥3 跳过；i = occupied
                    // 时左列虽被占用但右列越界，两臂同条件等价跳过）。
                    (i < occupied as u32, i < occupied as u32)
                } else if !box_node.children.is_empty() && box_node.inline_layout.is_none() {
                    // R4521：跨列 breaking 子（cso 多片段，如嵌套 multicol wrapper——其自身
                    // 布局把内容分布到容器各列）按其 cso 片段的 col_x 判定列位；主 x 只代表
                    // 首列。children-height-007：wrapper 单盒主 x=0 使 col1 侧误判空列跳线。
                    // nested-spanner wrapper（synth 整体绘制）同理视为每列有内容。
                    let col_has_content = |start: f32, c: &LayoutBox| {
                        // R5572：碎片化片段须实际承载内容——仅限行填充范围已存（extent
                        // hints 有值）的盒子：片段 k 显示子盒局部窗 [k×slice,
                        // k×slice+col_h)（shift+clip 取窗），fragment_y_offset = c.y −
                        // frag_y ≥ 盒边界者为过切片空片段（006 auto 高修正后外层 4 片中
                        // 2 片越界），不算列内容、相邻间隙不画 rule（CSS Multi-column
                        // §5.2 两列都有内容语义延续到片段粒度）。R5573：判据用盒边界
                        // （border-box 高）而非行内容范围——盒（背景/border）延伸到的
                        // 片段即列内容（css-break-3 碎片化盒占位；004 窗 3 盒占 75px，
                        // ref 蓝 rule 达 gap2）。
                        // 无 hints 盒走既有口径（不按 content_height 判空——line-height:0
                        // 等零高内容盒仍算列内容，balance-orphans-widows-000 先例）。
                        let extent = c.multicol_extent_hints.as_ref().and_then(|h| h.inline_rule_extent);
                        if let Some(extent) = extent {
                            if extent <= 0.5 {
                                return false;
                            }
                            let frag_contentful = |&(_, frag_y, _, _, _, _): &(f32, f32, f32, f32, f32, f32)| {
                                (c.y - frag_y).max(0.0) < c.height - 0.5
                            };
                            in_col(c.x, start)
                                || c.is_nested_spanner_wrapper
                                || c.column_span_offsets.iter().filter(|&t| frag_contentful(t)).any(
                                    |&(_, _, col_x, cw, _, _)| in_col(col_x, start) || in_col(col_x + cw - 1.0, start),
                                )
                        } else {
                            in_col(c.x, start)
                                || c.is_nested_spanner_wrapper
                                || c.column_span_offsets.iter().any(|&(_, _, col_x, cw, _, _)| {
                                    in_col(col_x, start) || in_col(col_x + cw - 1.0, start)
                                })
                        }
                    };
                    let l = box_node
                        .children
                        .iter()
                        .any(|c| !c.is_absolute && !c.is_fixed && col_has_content(col_left_start, c));
                    let r = box_node
                        .children
                        .iter()
                        .any(|c| !c.is_absolute && !c.is_fixed && col_has_content(col_right_start, c));
                    (l, r)
                } else if let Some(inline_layout) = &box_node.inline_layout {
                    let used = inline_multicol_used_columns(inline_layout, col_w, gap, actual_count as usize);
                    let l = used.get((i - 1) as usize).copied().unwrap_or(false);
                    let r = used.get(i as usize).copied().unwrap_or(false);
                    (l, r)
                } else {
                    (true, true)
                };
            if !has_left_content || !has_right_content {
                continue; // 跳过空列的分隔线
            }

            let rule_x = content_x + i as f32 * col_w + (i as f32 - 0.5) * gap - rule_w / 2.0;
            let rule_x = rule_x.max(content_x);
            // R1029：按 spanner 分段绘制 column-rule（非 spanner 容器 segments 只有一段 [0, content_h]，
            // 与原行为一致）。
            for &(seg_start, seg_end) in &segments {
                let seg_h = seg_end - seg_start;
                if seg_h <= 0.5 {
                    continue;
                }
                let seg_y = content_y + seg_start;
                // css-gaps-1 列表模型：首段首样式分派（列表逐段样式渲染后置，
                // FIXME 挂账）。
                match zero_css_parser::values::rule_style_list_first_style(&style.column_rule_style) {
                    Some(zero_css_parser::values::ColumnRuleStyleValue::Solid) => {
                        self.primitives
                            .add_fill(Rect::new(rule_x, seg_y, rule_w, seg_h), rule_color);
                    }
                    Some(zero_css_parser::values::ColumnRuleStyleValue::Dotted) => {
                        self.primitives.add_stroke(StrokePrimitive {
                            x1: rule_x + rule_w / 2.0,
                            y1: seg_y,
                            x2: rule_x + rule_w / 2.0,
                            y2: seg_y + seg_h,
                            width: rule_w,
                            color: rule_color,
                            style: zero_render_foundation::primitive::LineStyle::Dotted,
                            cap: LineCap::Round,
                        });
                    }
                    Some(zero_css_parser::values::ColumnRuleStyleValue::Dashed) => {
                        self.primitives.add_stroke(StrokePrimitive {
                            x1: rule_x + rule_w / 2.0,
                            y1: seg_y,
                            x2: rule_x + rule_w / 2.0,
                            y2: seg_y + seg_h,
                            width: rule_w,
                            color: rule_color,
                            style: zero_render_foundation::primitive::LineStyle::Dashed,
                            cap: LineCap::Square,
                        });
                    }
                    _ => {
                        self.primitives
                            .add_fill(Rect::new(rule_x, seg_y, rule_w, seg_h), rule_color);
                    }
                }
            }
        }
    }

    /// R5573：嵌套 multicol 碎片化盒 `box-decoration-break: clone` 的 border-bottom
    /// 逐行克隆（css-break-3 §4.1 break-decoration：每个片段重复盒装饰）。片段 k 的
    /// 克隆带位于内容坐标 [(k+1)×slice−bw, (k+1)×slice)——行推进按 slice、内容止于
    /// row_budget（004 形：slice=125、budget=100、bw=25 → 绿带 100..125/225..250；
    /// 片段 2 内容仅 80 但带仍在片段底缘，ref 定谳）。带数按盒边界切整（含无内容
    /// 尾窗）；整盒 bottom border 已在 paint_borders 压制（border.rs clone_fragmented
    /// 门——它在末片段窗内错位泄漏）。末尾部分片窗的背景延展到克隆带顶（patch）。
    /// border-top / 左右边框克隆未实现（FIXME 挂账，004 形宽度为 0 不需要）。
    pub(crate) fn paint_multicol_clone_border_bottom(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
    ) {
        if !matches!(
            style.box_decoration_break,
            zero_style_system::BoxDecorationBreakValue::Clone
        ) {
            return;
        }
        let Some(hints) = box_node.multicol_extent_hints.as_ref() else {
            return;
        };
        if hints.fragment_slice <= 0.5 || hints.row_budget <= 0.5 {
            return;
        }
        let bw = match style.border_bottom_style {
            zero_style_system::property::types::BorderStyleValue::None
            | zero_style_system::property::types::BorderStyleValue::Hidden => 0.0,
            _ => zero_style_system::computed::resolve_length(
                &style.border_bottom_width,
                16.0,
                Some(box_node.content_width as f64),
                Some(box_node.content_height as f64),
            ) as f32,
        };
        if bw <= 0.5 {
            return;
        }
        let color = resolve_color_current(&style.border_bottom_color, &style.color);
        let content_x = abs_x + box_node.border_left + box_node.padding_left;
        let content_y = abs_y + box_node.border_top + box_node.padding_top;
        // R5573：带数按盒边界（border-box 高）切整——行内容范围（extent）止于末行
        // 文本（004：205），盒自身延伸到 height+border（325）跨 3 片；末片段窗的克隆
        // 带（k=2）由第 3 pass 绘制。rows 按盒高才能覆盖无内容尾窗（ref 窗 3 绿带）。
        let rows = ((box_node.height + 0.5) / hints.fragment_slice).ceil().max(1.0) as usize;
        for k in 0..rows {
            let budget_end = (k + 1) as f32 * hints.fragment_slice - bw;
            let band_y = content_y + budget_end;
            self.primitives
                .add_fill(Rect::new(content_x, band_y, box_node.content_width, bw), color);
            // R5573：末尾部分片窗的背景延展——盒 bg 在 pass 中画 border-box（可见到
            // 盒底 = box_h 局部），clone 语义下背景延到克隆带顶（预算端）。窗内容纳
            // 完整盒时 patch 区间为负自然跳过；末部分窗（004 窗 3：盒占 0..75、带
            // 100..125）补 [box_h, budget_end)（ref 实证 innerbg 到 100）。
            // 仅纯色背景（背景图像层未建模，FIXME 挂账）。
            let patch_start = content_y + box_node.height;
            let patch_end = content_y + budget_end;
            if patch_end > patch_start + 0.5 && style.background_color != zero_style_system::ColorValue::Transparent {
                let bg = resolve_color_current(&style.background_color, &style.color);
                self.primitives.add_fill(
                    Rect::new(content_x, patch_start, box_node.content_width, patch_end - patch_start),
                    bg,
                );
            }
        }
    }

    /// R5604（css-multicol-2 #cwr + css-gaps-1 §gap-rules）：wrap 行模型容器的 gap
    /// 装饰绘制。几何单源 = 子 `column_span_offsets` 片段表（col_x/col_w/col_top/
    /// col_h 内容相对坐标，与列 flush 循环 clip 窗同源）：
    /// - 行 = col_top 聚类（±0.5px），行范围 [top, max(top+col_h)]；
    /// - 列规则：行内相邻在场列间隙中央、按行分段（行隙断开——037 ref 白隙实证，
    ///   css-multicol-2 #cwr 列行模型 + css-gaps-1 §rule-break 默认 gap）；
    /// - 行规则：相邻行行隙带中央、横贯内容宽（css-gaps-1 §row-rule）；
    /// - 端点 inset 按 §3.3 端点分类（css-gaps-1 §3.3 cap/junction 端点定义）：
    ///   容器缘=cap；行隙/列隙端点在交叉装饰段在场时为 junction（junction
    ///   inset，039 负值越缘 ink overflow），否则同为 cap。037/038 语义不变——
    ///   行条在场时中段端点走 junction 槽（缺省 0），cap 槽仍只触逻辑线两端；
    /// - 行规则 break=intersection 在列隙 junction 拆段（§3.1.2；multicol row
    ///   默认 none→连续段，§3.2）；
    /// - z 序先 column 后 row（037 ref crossing 采样行条红居上）。
    /// 返回 false（单行 wrap / 无 cso 几何）时调用方回落 legacy 连续列条。
    /// FIXME: % inset 按交叉 gap 宽解析、overlap-join、§4.6 auto repeater 分区
    /// 未实现（inset_px fail-closed 0）；double/groove/ridge 近似实心
    ///（grid 016/017 同域挂账）。
    fn paint_multicol_wrap_gap_rules(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
    ) -> bool {
        use zero_css_parser::values::{
            ColorValue, ColumnRuleStyleValue, ColumnRuleWidthValue, RuleBreakValue, RuleWidthSegment,
            rule_color_list_assign, rule_color_list_first_color, rule_style_list_first_style,
            rule_width_list_first_width,
        };

        // 行几何收集：cso 在场片段即内容证据（空列无片段 → 无规则，§5.2 两列有
        // 内容语义由「间隙两侧列位在行内同现」承载）。
        // R5604B：spanner wrap 路径容器级行带优先——cso col_top 聚类被填满切片边界
        // 碎裂、R4499 又清 region 子 cso，layout 记录的 column_wrap_row_bands 是唯一
        // 可靠源；行规则带直接消费 column_wrap_gap_bands（排除 spanner 叠带伪行隙）。
        let mut gap_bands: Option<Vec<(f32, f32)>> = None;
        let mut rows: Vec<(f32, f32, Vec<(f32, f32)>)> = Vec::new(); // (top, bottom, [(x, w)])
        if !box_node.column_wrap_row_bands.is_empty() {
            let mut cols: Vec<(f32, f32)> = Vec::new();
            for child in &box_node.children {
                if child.is_absolute || child.is_fixed {
                    continue;
                }
                for &(_, _, col_x, col_w, _, _) in &child.column_span_offsets {
                    if !cols
                        .iter()
                        .any(|&(x, w)| (x - col_x).abs() <= 0.5 && (w - col_w).abs() <= 0.5)
                    {
                        cols.push((col_x, col_w));
                    }
                }
            }
            cols.sort_by(|a, b| a.0.total_cmp(&b.0));
            for &(top, bottom) in &box_node.column_wrap_row_bands {
                rows.push((top, bottom, cols.clone()));
            }
            let mut gb = box_node.column_wrap_gap_bands.clone();
            gb.sort_by(|a, b| a.0.total_cmp(&b.0));
            gap_bands = Some(gb);
        } else {
            for child in &box_node.children {
                if child.is_absolute || child.is_fixed {
                    continue;
                }
                for &(_, _, col_x, col_w, col_top, col_h) in &child.column_span_offsets {
                    if let Some(r) = rows.iter_mut().find(|r| (r.0 - col_top).abs() <= 0.5) {
                        r.1 = r.1.max(col_top + col_h);
                        if !r.2.iter().any(|&(x, _)| (x - col_x).abs() <= 0.5) {
                            r.2.push((col_x, col_w));
                        }
                    } else {
                        rows.push((col_top, col_top + col_h, vec![(col_x, col_w)]));
                    }
                }
            }
        }
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        for r in &mut rows {
            r.2.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        if rows.len() < 2 {
            return false;
        }

        let content_x = abs_x + box_node.border_left + box_node.padding_left;
        let content_y = abs_y + box_node.border_top + box_node.padding_top;
        let content_w = box_node.content_width;
        // 竖排 writing mode（css-writing-modes-3）：列沿 inline 轴（y 向）排列、
        // 行沿块轴（x 向）——wrap 规则几何轴互换（writing-mode 语料 4 容器实证：
        // REF col rule=横条@列带邻隙、row rule=竖条@行带邻隙）。
        let vertical_text = !matches!(style.writing_mode, WritingModeValue::HorizontalTb);
        let font_size_px = match style.font_size {
            LengthValue::Px(s) => s as f32,
            _ => 16.0,
        };

        let inset_px = |c: &zero_css_parser::values::RuleInsetComponent| -> f32 {
            match c {
                zero_css_parser::values::RuleInsetComponent::Length(len) => {
                    resolve_length_px(len, content_w, font_size_px)
                }
                // FIXME: % 应按交叉轴 gap 宽解析（css-gaps-1 §3.3），语料无此形
                // fail-closed 0；overlap-join 为 cap 槽非法定义同 0。
                _ => 0.0,
            }
        };

        let width_px = |segments: &[RuleWidthSegment]| -> f32 {
            match rule_width_list_first_width(segments) {
                Some(ColumnRuleWidthValue::Medium) => 3.0,
                Some(ColumnRuleWidthValue::Thin) => 1.0,
                Some(ColumnRuleWidthValue::Thick) => 5.0,
                Some(ColumnRuleWidthValue::Length(l)) => zero_style_system::computed::resolve_length(
                    l,
                    font_size_px as f64,
                    Some(content_w as f64),
                    None,
                ) as f32,
                None => 3.0,
            }
        };
        let color_of = |segments: &[zero_css_parser::values::RuleColorSegment]| -> Color {
            resolve_color_current(
                rule_color_list_first_color(segments).unwrap_or(&ColorValue::CurrentColor),
                &style.color,
            )
        };

        let col_style_v = rule_style_list_first_style(&style.column_rule_style);
        let row_style_v = rule_style_list_first_style(&style.row_rule_style);
        let col_hidden =
            matches!(col_style_v, Some(ColumnRuleStyleValue::None) | Some(ColumnRuleStyleValue::Hidden));
        let row_hidden =
            matches!(row_style_v, Some(ColumnRuleStyleValue::None) | Some(ColumnRuleStyleValue::Hidden));
        if col_hidden && row_hidden {
            return true;
        }

        let col_rule_w = width_px(&style.column_rule_width);
        let row_rule_w = width_px(&style.row_rule_width);
        // css-gaps-1 §4.6 列表赋值（multi-value-direction）：逐 gap 颜色——无 auto
        // repeater 列表展开后循环取模；单值列表 assign 恒等首色（回落共用）。
        // 列 gap 序号沿 placement 方向（§4.6：values assigned starting at the side
        // where placement begins）——rtl 列序镜像；行 gap 沿块轴不受 direction 影响。
        // 跨行连续赋值沿用 flex 前例（§4.6 flex line 不重启；multicol wrap 行规范
        // 未明说，FIXME 挂账）。
        // FIXME: 列表形 rule-width/rule-style 的逐 gap 赋值同面挂账（本案单值不触发）。
        let col_color_at = |k: usize| -> Color {
            match rule_color_list_assign(&style.column_rule_color, k) {
                Some(c) => resolve_color_current(c, &style.color),
                None => color_of(&style.column_rule_color),
            }
        };
        let row_color_at = |k: usize| -> Color {
            match rule_color_list_assign(&style.row_rule_color, k) {
                Some(c) => resolve_color_current(c, &style.color),
                None => color_of(&style.row_rule_color),
            }
        };
        let is_rtl = matches!(style.direction, zero_style_system::DirectionValue::Rtl);
        let col_cap_start = inset_px(&style.column_rule_inset_cap_start);
        let col_cap_end = inset_px(&style.column_rule_inset_cap_end);
        let row_cap_start = inset_px(&style.row_rule_inset_cap_start);
        let row_cap_end = inset_px(&style.row_rule_inset_cap_end);
        let col_junction_start = inset_px(&style.column_rule_inset_junction_start);
        let col_junction_end = inset_px(&style.column_rule_inset_junction_end);
        let row_junction_start = inset_px(&style.row_rule_inset_junction_start);
        let row_junction_end = inset_px(&style.row_rule_inset_junction_end);
        // 行隙带 g（rows[g] 与 rows[g+1] 之间）行条在场与否：§3.3 junction 端点
        // 定义要求交叉装饰段在场；§3.4 multicol row 侧 normal→all——带区间>0.5
        // 即有段（039 带宽 10 触发、相邻带 0 不触发）。
        let row_rule_paints_between = |g: usize| -> bool {
            !row_hidden && row_rule_w > 0.5 && g + 1 < rows.len() && rows[g + 1].0 - rows[g].1 > 0.5
        };

        // 列规则：行内相邻在场列间隙；端点 inset 按上方 §3.3 分类（容器缘=cap、
        // 行隙 junction 交叉行条在场）。
        // 竖排轴互换：列条=横条@列带（rows）邻隙中线、沿 x 连续段（§3.2 multicol
        // column break 默认连续；与行隙竖条的交叉在条中部非端点，§3.3 junction
        // 端点分类不适用——端点恒容器缘 cap）。
        if !col_hidden && col_rule_w > 0.5 && vertical_text {
            for g in 0..rows.len().saturating_sub(1) {
                let (lo, hi) = (rows[g].1, rows[g + 1].0);
                if hi - lo <= 0.5 {
                    continue;
                }
                let x0 = col_cap_start;
                let x1 = content_w - col_cap_end;
                if x1 - x0 <= 0.5 {
                    continue;
                }
                let rule_y = content_y + (lo + hi) / 2.0 - col_rule_w / 2.0;
                // FIXME: sideways-lr inline B→T 颜色序号反转未实现（单色语料不触发）。
                self.emit_wrap_rule_segment(
                    content_x + x0,
                    rule_y,
                    x1 - x0,
                    col_rule_w,
                    false,
                    col_style_v,
                    col_color_at(g),
                );
            }
        } else if !col_hidden && col_rule_w > 0.5 {
            let last = rows.len() - 1;
            let gaps_per_row = rows.first().map_or(0, |r| r.2.len().saturating_sub(1));
            let total_col_gaps = gaps_per_row * rows.len();
            for (ri, (_, _, cols)) in rows.iter().enumerate() {
                if cols.len() < 2 {
                    continue;
                }
                for j in 1..cols.len() {
                    let (px, pw) = cols[j - 1];
                    let (qx, _) = cols[j];
                    let gap_lo = px + pw;
                    let gap_hi = qx;
                    if gap_hi - gap_lo <= 0.5 {
                        continue;
                    }
                    let (mut seg_start, mut seg_end) = (rows[ri].0, rows[ri].1);
                    // §3.3 端点分类：容器缘=cap；行隙带端点在交叉行条在场时为
                    // junction（junction inset 沿规则轴偏移——039 junction-start
                    // −210 外扩），否则回落 cap（cap 定义含无装饰 junction）。
                    if ri == 0 || !row_rule_paints_between(ri - 1) {
                        seg_start += col_cap_start;
                    } else {
                        seg_start += col_junction_start;
                    }
                    if ri == last || !row_rule_paints_between(ri) {
                        seg_end -= col_cap_end;
                    } else {
                        seg_end -= col_junction_end;
                    }
                    let seg_h = seg_end - seg_start;
                    if seg_h <= 0.5 {
                        continue;
                    }
                    let rule_x = content_x + (gap_lo + gap_hi) / 2.0 - col_rule_w / 2.0;
                    // §4.6 序号：跨行连续 placement 序（行 0 自左），rtl 镜像反转。
                    let col_idx = ri * gaps_per_row + (j - 1);
                    let col_idx = if is_rtl { total_col_gaps - 1 - col_idx } else { col_idx };
                    self.emit_wrap_rule_segment(
                        rule_x,
                        content_y + seg_start,
                        col_rule_w,
                        seg_h,
                        true,
                        col_style_v,
                        col_color_at(col_idx),
                    );
                }
            }
        }

        // 行规则：相邻行行隙带中央（R5604B：spanner wrap 路径消费 layout 记录的
        // 行距带——spanner 叠带不产生行规则）；§3.1.2 break=intersection 在列隙
        // junction 拆段（multicol row 默认 none→连续段），端点 inset 按 §3.3
        // 分类（交叉列条在场=junction 槽，容器缘/无交叉条=cap 槽）。
        // 竖排轴互换：行条=竖条@行带（cols 去重全集）邻隙中线、沿 y 连续段。
        if !row_hidden && row_rule_w > 0.5 && vertical_text {
            // 行带区间=(col_x, col_x+col_w)——元组第二位是宽非 x 端点（mvwm 12
            // items 3 行带实证：首带 x=0 时 col_w==x_end 巧合掩盖错位）。
            let mut bands: Vec<(f32, f32)> = rows.iter().flat_map(|r| r.2.iter().map(|&(x, w)| (x, x + w))).collect();
            bands.sort_by(|a, b| a.0.total_cmp(&b.0));
            bands.dedup_by(|a, b| (a.0 - b.0).abs() <= 0.5 && (a.1 - b.1).abs() <= 0.5);
            let content_h = box_node.content_height;
            let n_gaps = bands.len().saturating_sub(1);
            for g in 0..n_gaps {
                let (lo, hi) = (bands[g].1, bands[g + 1].0);
                if hi - lo <= 0.5 {
                    continue;
                }
                let y0 = row_cap_start;
                let y1 = content_h - row_cap_end;
                if y1 - y0 <= 0.5 {
                    continue;
                }
                let rule_x = content_x + (lo + hi) / 2.0 - row_rule_w / 2.0;
                // §4.6 placement 起赋侧：*rl 块轴 R→L 隙序 0=右隙、*lr L→R 序 0=左隙
                //（mvwm REF 实证 vertical-rl purple@左隙/orange@右隙、vertical-lr 反之）。
                let gi = if style.writing_mode.is_block_flow_rl() {
                    n_gaps - 1 - g
                } else {
                    g
                };
                // FIXME: break=intersection 竖排拆段未实现（语料 row break 默认 none）。
                self.emit_wrap_rule_segment(
                    rule_x,
                    content_y + y0,
                    row_rule_w,
                    y1 - y0,
                    true,
                    row_style_v,
                    row_color_at(gi),
                );
            }
        } else if !row_hidden && row_rule_w > 0.5 {
            let rule_bands: Vec<(f32, f32)> = match &gap_bands {
                Some(gb) => gb.clone(),
                None => (0..rows.len() - 1).map(|g| (rows[g].1, rows[g + 1].0)).collect(),
            };
            let row_break_intersection = matches!(style.row_rule_break, RuleBreakValue::Intersection);
            // 列条在场与否决定行条 junction 端点分类（§3.3：junction 端点要求
            // 交叉装饰段在场，否则 cap 槽）。
            let col_rule_paints = !col_hidden && col_rule_w > 0.5;
            for (gi, (band_lo, band_hi)) in rule_bands.into_iter().enumerate() {
                if band_hi - band_lo <= 0.5 {
                    continue;
                }
                // junction 区间 = 带两侧相邻行在场列隙并集（§3.1.1 跨 gap 相接；
                // 空中列并入相邻在场列间隙跨度）。仅 intersection 收集。
                let mut junctions: Vec<(f32, f32)> = Vec::new();
                if row_break_intersection {
                    for r in rows
                        .iter()
                        .filter(|r| (r.1 - band_lo).abs() <= 0.5 || (r.0 - band_hi).abs() <= 0.5)
                    {
                        for w in r.2.windows(2) {
                            let lo = w[0].0 + w[0].1;
                            let hi = w[1].0;
                            if hi - lo > 0.5
                                && !junctions
                                    .iter()
                                    .any(|&(a, b)| (a - lo).abs() <= 0.5 && (b - hi).abs() <= 0.5)
                            {
                                junctions.push((lo, hi));
                            }
                        }
                    }
                    junctions.sort_by(|a, b| a.0.total_cmp(&b.0));
                }
                let rule_y = content_y + (band_lo + band_hi) / 2.0 - row_rule_w / 2.0;
                if junctions.is_empty() {
                    let x0 = row_cap_start;
                    let x1 = content_w - row_cap_end;
                    if x1 - x0 <= 0.5 {
                        continue;
                    }
                    self.emit_wrap_rule_segment(
                        content_x + x0,
                        rule_y,
                        x1 - x0,
                        row_rule_w,
                        false,
                        row_style_v,
                        row_color_at(gi),
                    );
                } else {
                    // §3.1.2 段序列：容器缘→首 junction、junction 对之间、末
                    // junction→容器缘；首段 start/末段 end 恒 cap。位序
                    // (x0, x1, start_junc, end_junc)：cursor>0.5=非容器缘
                    // junction、col_rule_paints=交叉列条在场 junction。
                    let mut cells: Vec<(f32, f32, bool, bool)> = Vec::new();
                    let mut cursor = 0.0f32;
                    for &(jlo, jhi) in &junctions {
                        if jlo - cursor > 0.5 {
                            cells.push((cursor, jlo, cursor > 0.5, col_rule_paints));
                        }
                        cursor = jhi;
                    }
                    if content_w - cursor > 0.5 {
                        cells.push((cursor, content_w, col_rule_paints, false));
                    }
                    for (x0, x1, start_junc, end_junc) in cells {
                        let sx = x0 + if start_junc { row_junction_start } else { row_cap_start };
                        let ex = x1 - if end_junc { row_junction_end } else { row_cap_end };
                        if ex - sx <= 0.5 {
                            continue;
                        }
                        self.emit_wrap_rule_segment(
                            content_x + sx,
                            rule_y,
                            ex - sx,
                            row_rule_w,
                            false,
                            row_style_v,
                            row_color_at(gi),
                        );
                    }
                }
            }
        }
        true
    }

    /// wrap 规则条发射：solid 类实心；dotted/dashed 沿条轴 stroke（与 legacy
    /// column-rule 分派同款 Round/Square cap）。`vertical`=条沿块轴（列条）。
    fn emit_wrap_rule_segment(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        vertical: bool,
        style_v: Option<&zero_css_parser::values::ColumnRuleStyleValue>,
        color: Color,
    ) {
        use zero_css_parser::values::ColumnRuleStyleValue;
        match style_v {
            Some(ColumnRuleStyleValue::Dotted) => {
                let (x1, y1, x2, y2) = if vertical {
                    (x + w / 2.0, y, x + w / 2.0, y + h)
                } else {
                    (x, y + h / 2.0, x + w, y + h / 2.0)
                };
                self.primitives.add_stroke(StrokePrimitive {
                    x1,
                    y1,
                    x2,
                    y2,
                    width: if vertical { w } else { h },
                    color,
                    style: zero_render_foundation::primitive::LineStyle::Dotted,
                    cap: LineCap::Round,
                });
            }
            Some(ColumnRuleStyleValue::Dashed) => {
                let (x1, y1, x2, y2) = if vertical {
                    (x + w / 2.0, y, x + w / 2.0, y + h)
                } else {
                    (x, y + h / 2.0, x + w, y + h / 2.0)
                };
                self.primitives.add_stroke(StrokePrimitive {
                    x1,
                    y1,
                    x2,
                    y2,
                    width: if vertical { w } else { h },
                    color,
                    style: zero_render_foundation::primitive::LineStyle::Dashed,
                    cap: LineCap::Square,
                });
            }
            // solid / double / groove / ridge（后三者近似实心，FIXME 同注释头）与
            // 无样式声明（color 缺省 currentColor）走实心条。
            _ => {
                self.primitives.add_fill(Rect::new(x, y, w, h), color);
            }
        }
    }
}

#[cfg(test)]
mod r1424_tests {
    use super::{inline_multicol_used_columns, multicol_balance_target_height};
    use zero_layout_engine::types::{InlineLayoutFragment, InlineLayoutLine};

    /// R1424：ceil(行数/列数) × 平均行高 → front-loaded 分布（匹配 chromium）。
    /// 驱动案 multicol-columns-001（44 行/6 列，Ahem 20px/行，total 880）：旧 total/col_count
    /// =146.67（7.33 行）→ 8,7,8,7,7,7；新 ceil(44/6)*20=160（8 行）→ 8,8,8,8,8,4（chromium）。
    #[test]
    fn r1424_target_height_ceil_front_loads() {
        // 44 行/6 列/total 880 → ceil(44/6)=8 行 × 20px = 160（非 880/6=146.67）。
        assert!(
            (multicol_balance_target_height(44, 6, 880.0) - 160.0).abs() < 0.01,
            "44 行/6 列应 front-load 到 8 行/列（target_h=160），匹配 chromium"
        );
        // 44 行/4 列 → ceil(44/4)=11 × 20 = 220。
        assert!(
            (multicol_balance_target_height(44, 4, 880.0) - 220.0).abs() < 0.01,
            "44 行/4 列应 11 行/列（target_h=220）"
        );
    }

    /// 整除时 ceil(N/C)=N/C，target_h 与旧 total/col_count 等价（无变化，零回归基线）。
    #[test]
    fn r1424_target_height_exact_division_unchanged() {
        // 48 行/6 列/total 960 → ceil(48/6)=8 × 20 = 160 == 960/6=160。
        assert!(
            (multicol_balance_target_height(48, 6, 960.0) - 160.0).abs() < 0.01,
            "整除时 target_h 应与 total/col_count 等价（160）"
        );
        // 100 行/4 列/total 400 → ceil(100/4)=25 × 4 = 100 == 400/4=100。
        assert!(
            (multicol_balance_target_height(100, 4, 400.0) - 100.0).abs() < 0.01,
            "整除时无 ceil 差异"
        );
    }

    /// 边界：0 行回退 total/col_count；col_count=0 回退 total（防 div-by-zero）。
    #[test]
    fn r1424_target_height_edge_cases() {
        assert!(
            (multicol_balance_target_height(0, 6, 880.0) - (880.0 / 6.0)).abs() < 0.01,
            "0 行回退 total/col_count"
        );
        assert!(
            (multicol_balance_target_height(44, 0, 880.0) - 880.0).abs() < 0.01,
            "col_count=0 回退 total（防 panic）"
        );
    }

    /// 构造一个仅含给定列偏移处文本片段的 inline_layout（模拟 store_inline_multicol_columns
    /// 的存储：fragment.x = in-column x + col_idx×stride）。
    fn layout_with_fragments(col_w: f32, gap: f32, col_indices: &[usize]) -> Vec<InlineLayoutLine> {
        let stride = col_w + gap;
        col_indices
            .iter()
            .map(|&c| InlineLayoutLine {
                y: 0.0,
                height: 25.0,
                baseline_y: 20.0,
                ascent: 20.0,
                descent: 5.0,
                fragments: vec![InlineLayoutFragment {
                    x: c as f32 * stride, // 列起始处（in-column x=0）
                    y: 0.0,
                    width: col_w,
                    height: 25.0,
                    font_size: 25.0,
                    is_ahem: true,
                    is_ahem_font: true,
                    text: "Abcd".into(),
                    source: None,
                    letter_spacing: 0.0,
                    node_id: None,
                    baseline_y: 20.0,
                }],
            })
            .collect()
    }

    /// R1862：columnfill-auto-max-height-001 —— 内容仅填满 col1（declared col_count=2），
    /// col2 为空。used = [true, false]，故 col1/col2 间隙不应画 rule。
    #[test]
    fn r1862_inline_used_columns_single_column_filled() {
        // col_w=100, gap=100（4em@25px），declared count=2，4 行全在 col1。
        let layout = layout_with_fragments(100.0, 100.0, &[0, 0, 0, 0]);
        let used = inline_multicol_used_columns(&layout, 100.0, 100.0, 2);
        assert_eq!(used, vec![true, false], "仅 col1 有内容，col2 应为空");
    }

    /// R1862：内容跨所有声明列 → 全部 true（rule 正常绘制，零回归基线）。
    #[test]
    fn r1862_inline_used_columns_all_columns_filled() {
        let layout = layout_with_fragments(100.0, 100.0, &[0, 1]);
        let used = inline_multicol_used_columns(&layout, 100.0, 100.0, 2);
        assert_eq!(used, vec![true, true], "两列均有内容");
    }

    /// R1862：空 inline_layout → 全 false（无任何 rule）。
    #[test]
    fn r1862_inline_used_columns_empty_layout() {
        let used = inline_multicol_used_columns(&[], 100.0, 10.0, 3);
        assert_eq!(used, vec![false, false, false], "空 layout 无列有内容");
    }

    /// R1862：退化几何（col_w=0 / stride=0）不 panic，返回全 false。
    #[test]
    fn r1862_inline_used_columns_degenerate_geometry() {
        let layout = layout_with_fragments(100.0, 10.0, &[0]);
        assert_eq!(
            inline_multicol_used_columns(&layout, 0.0, 10.0, 2),
            vec![false, false],
            "col_w=0 不 panic"
        );
        assert_eq!(
            inline_multicol_used_columns(&layout, 0.0, 0.0, 2),
            vec![false, false],
            "stride=0 不 panic"
        );
    }
}
