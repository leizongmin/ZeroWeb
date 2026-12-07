//! flex/grid 容器 gap rule（row-rule / column-rule 族）绘制 — css-gaps-1 §gap-rules。
//!
//! [`Self::paint_gap_rules`] 在容器装饰相位调用（painter/mod.rs 2c''——
//! 背景/边框后、全部内容前，multicol 2c 列分隔线同层），从已布局子盒的
//! 实际位置聚类行/列几何，不依赖布局算法内部状态。z 序＝规则条垫 item
//! 背景之下（033 ref z-index:-1 混色定谳——alpha 0.2 item 背景透显条带）。
//! 样式消费取首段首值（css-gaps-1 `<line-style-list>` 列表模型的 paint 近似，
//! 与 multicol `paint_column_rules` 同口径；列表逐段循环渲染 FIXME 挂账）。
//! <https://drafts.csswg.org/css-gaps-1/#gap-rules>

use std::collections::HashMap;
use zero_css_parser::values::{self, DisplayValue};
use zero_dom::NodeId;
use zero_layout_engine::LayoutBox;
use zero_render_foundation::geometry::Rect;
use zero_render_foundation::primitive::{LineCap, StrokePrimitive};
use zero_style_system::ComputedStyle;

use super::super::color::resolve_color_current;
use super::Painter;

/// 行聚类后的单行内容：行内 item 矩形（content-origin 系，按 x 升序）与行 y 范围。
struct ItemRow {
    items: Vec<(f32, f32, f32, f32)>, // (x, y, w, h)
    top: f32,
    bottom: f32,
}

/// css-gaps-1 列表模型门（§4.5）：paint 取首段首样式的近似下，多段/Repeat
/// pattern 声明整组不画（半支持的错误轮换比无 rule 偏离更远——flex-gap-
/// decorations-fragmentation-023 实证）。规范算法路径（gap_rules_grid）共用。
pub(crate) fn rule_lists_unsupported(style: &ComputedStyle) -> bool {
    let list_unsupported = |style_segs: &[values::RuleStyleSegment],
                            width_segs: &[values::RuleWidthSegment],
                            color_segs: &[values::RuleColorSegment]| {
        style_segs.len() > 1
            || width_segs.len() > 1
            || color_segs.len() > 1
            || style_segs
                .iter()
                .any(|s| matches!(s, values::RuleStyleSegment::Repeat { .. }))
            || width_segs
                .iter()
                .any(|s| matches!(s, values::RuleWidthSegment::Repeat { .. }))
            || color_segs
                .iter()
                .any(|s| matches!(s, values::RuleColorSegment::Repeat { .. }))
    };
    list_unsupported(&style.row_rule_style, &style.row_rule_width, &style.row_rule_color)
        || list_unsupported(
            &style.column_rule_style,
            &style.column_rule_width,
            &style.column_rule_color,
        )
}

/// css-gaps-1 首段首宽（§4.3 与 multicol 同口径：关键字 thin/medium/thick =
/// 1/3/5px 与 border-width 关键字一致；长度经 resolve_length，% 按容器 content
/// 尺寸）。
pub(crate) fn rule_first_width(
    segments: &[zero_css_parser::values::RuleWidthSegment],
    box_node: &LayoutBox,
    style: &ComputedStyle,
) -> f32 {
    match values::rule_width_list_first_width(segments) {
        Some(values::ColumnRuleWidthValue::Thin) => 1.0,
        Some(values::ColumnRuleWidthValue::Thick) => 5.0,
        Some(values::ColumnRuleWidthValue::Length(length)) => {
            let content_w = box_node.content_width;
            let content_h = box_node.content_height;
            let font_size_px = match style.font_size {
                values::LengthValue::Px(s) => s as f32,
                _ => 16.0,
            };
            zero_style_system::computed::resolve_length(
                length,
                font_size_px as f64,
                Some(content_w as f64),
                Some(content_h as f64),
            ) as f32
        }
        // Medium 与缺省一致（CSS Multi-column §4.2 初值 medium）。
        _ => 3.0,
    }
}

/// column-rule-color 初值 currentColor（CSS Multi-column §4.3），按元素自身
/// color 解析（同 background-color 模式，无元素上下文的黑色回落防护）。
pub(crate) fn rule_first_color(
    segments: &[zero_css_parser::values::RuleColorSegment],
    style: &ComputedStyle,
) -> zero_render_foundation::color::Color {
    resolve_color_current(
        values::rule_color_list_first_color(segments).unwrap_or(&values::ColorValue::CurrentColor),
        &style.color,
    )
}

/// Solid/其余实心样式走 fill；Dotted/Dashed 走 stroke（multicol 先例同款；
/// double 三等分双线 FIXME 挂账同旧路径）。
pub(crate) fn emit_rule(
    painter: &mut Painter,
    rect: Rect,
    color: zero_render_foundation::color::Color,
    style_opt: Option<&values::ColumnRuleStyleValue>,
    vertical: bool,
) {
    let thickness = if vertical {
        rect.right() - rect.left()
    } else {
        rect.bottom() - rect.top()
    };
    match style_opt {
        Some(values::ColumnRuleStyleValue::Dotted) => {
            let (x1, y1, x2, y2) = if vertical {
                (
                    (rect.left() + rect.right()) / 2.0,
                    rect.top(),
                    (rect.left() + rect.right()) / 2.0,
                    rect.bottom(),
                )
            } else {
                (
                    rect.left(),
                    (rect.top() + rect.bottom()) / 2.0,
                    rect.right(),
                    (rect.top() + rect.bottom()) / 2.0,
                )
            };
            painter.primitives.add_stroke(StrokePrimitive {
                x1,
                y1,
                x2,
                y2,
                width: thickness,
                color,
                style: zero_render_foundation::primitive::LineStyle::Dotted,
                cap: LineCap::Round,
            });
        }
        Some(values::ColumnRuleStyleValue::Dashed) => {
            let (x1, y1, x2, y2) = if vertical {
                (
                    (rect.left() + rect.right()) / 2.0,
                    rect.top(),
                    (rect.left() + rect.right()) / 2.0,
                    rect.bottom(),
                )
            } else {
                (
                    rect.left(),
                    (rect.top() + rect.bottom()) / 2.0,
                    rect.right(),
                    (rect.top() + rect.bottom()) / 2.0,
                )
            };
            painter.primitives.add_stroke(StrokePrimitive {
                x1,
                y1,
                x2,
                y2,
                width: thickness,
                color,
                style: zero_render_foundation::primitive::LineStyle::Dashed,
                cap: LineCap::Square,
            });
        }
        _ => painter.primitives.add_fill(rect, color),
    }
}

impl Painter {
    /// flex/grid 容器的 row-rule / column-rule 绘制（css-gaps-1 §gap-rules）。
    ///
    /// 调用时序：容器装饰相位（painter/mod.rs 2c''——背景/边框/border-image 后、
    /// outline 前的装饰层尾），规则条垫全部内容（含 item 半透明背景、float、
    /// positioned 后代）之下；规则间相对序保持先 row 后 column（列条居上，
    /// 006 ref 交叉区定谳，与发射相位无关）。几何从子盒实测位置聚类
    ///（`child.x/y` 为 content origin 系，与 [`Painter::paint_node_inner`] 的
    /// `child_offset` 同基）。滚动容器的规则条随 `Painter::scroll_offsets`
    /// 平移（与子树内容同一位移链 [`super::scroll_paint_delta`]），并由调用点
    /// 裁剪到 padding box（css-overflow-3 §11.1.1）。
    pub(crate) fn paint_gap_rules(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
        styles: &HashMap<NodeId, ComputedStyle>,
    ) {
        // css-gaps-1：row/column-rule 族仅 gap 容器（flex/grid）生效；本刀接 flex＋
        // grid（R5599——非 frag 网格 43 案零 spanning 实证，行/列聚类几何与 flex
        // wrap 行同构）。grid 的 rule-break/inset（006-015/023 域 ~12 案）与
        // spanning/subgrid 打断语义独立 FIXME 挂账。
        if !matches!(
            style.display,
            DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
        ) {
            return;
        }
        // multicol 分片上下文排除：`is_multicol_region_fragment` = multicol 列流的
        // 分片段盒（inline_finalization 置位）。分片段的 rule 绘制须配合列窗切/逐片段
        // pattern 消费（css-gaps-1 §fragmentation＋csswg PR 13850），未支持域保守不画
        //（fragmentation-026 实证：无门时 1.44%→2.08%）。
        if box_node.is_multicol_region_fragment {
            return;
        }
        // multicol 未碎片化子域：布局无碎片化能力的 flex 子（空 cso，整盒落列 1）
        // 的规则条按未分片几何延伸，而 ref 语义规则条随内容碎片化分列——绘制只会
        // 增错（026 实证 1.44%→2.08%）。mc_flow_clip 由 multicol 容器施绘帧携带
        //（painter/mod.rs paint_node_with_backface_ctx 帧级置位），存在即保守不画
        //（css-gaps-1 §fragmentation FIXME 挂账）。
        if self.mc_flow_clip.is_some() {
            return;
        }
        // css-gaps-1 列表模型：paint 取首段首样式（列表逐段渲染后置，FIXME 挂账）。
        // 多段/Repeat pattern（`rule-color: red, green, ...` 逐 gap 消费轮换）未支持
        // ——保守整组不画（半支持的错误轮换比无 rule 偏离更远：flex-gap-decorations-
        // fragmentation-023 实证 1.12% 边缘红；fragmentation×pattern 域一并挂账）。
        if rule_lists_unsupported(style) {
            return;
        }
        let row_style = values::rule_style_list_first_style(&style.row_rule_style);
        let col_style = values::rule_style_list_first_style(&style.column_rule_style);
        let row_visible = !matches!(
            row_style,
            None | Some(values::ColumnRuleStyleValue::None | values::ColumnRuleStyleValue::Hidden)
        );
        let col_visible = !matches!(
            col_style,
            None | Some(values::ColumnRuleStyleValue::None | values::ColumnRuleStyleValue::Hidden)
        );
        if !row_visible && !col_visible {
            return;
        }

        // R5599：滚动容器规则条随内容平移——与子树 child_offset 同一位移链
        //（R4353 程序化滚动 + R5365 反向轴钳制，painter/mod.rs 主链共用
        // [`super::scroll_paint_delta`]；css-overflow-3 §2.2，034/035 实证）。
        // root-scroller 语境未接（根元素 gap rule 随视口滚动 FIXME 挂账）。
        let scroll_entry = box_node.node_id.and_then(|id| self.scroll_offsets.get(&id)).copied();
        let (scroll_x, scroll_y) = super::scroll_paint_delta(box_node, styles, scroll_entry, false, 0.0, 0.0);
        let content_x = abs_x + box_node.border_left + box_node.padding_left - scroll_x;
        let content_y = abs_y + box_node.border_top + box_node.padding_top - scroll_y;

        // R5600：grid 容器且布局层 track 几何已出、LTR 水平语境 → 规范算法路径
        //（css-gaps-1 §3.1-§3.5 全语义：break/inset/visibility/overlap；几何单源
        // LayoutResult::grid_gap_geometry——taffy DetailedGridInfo）。竖排/rtl
        // 容器 track 轴序物理映射未做（FIXME），缺键（未建盒/增量路径）回落
        // 下方 item 聚类近似。
        if matches!(style.display, DisplayValue::Grid | DisplayValue::InlineGrid)
            && !style.writing_mode.is_vertical_block_flow()
            && matches!(style.direction, zero_style_system::DirectionValue::Ltr)
            && let Some(id) = box_node.node_id
            // clone 脱借用：&mut self 发射方法与几何表借用冲突（几何表小，
            // 拷贝成本可忽略）。
            && let Some(geo) = self.grid_gap_geometry.get(&id).cloned()
        {
            return self.paint_grid_gap_rules_spec(box_node, style, &geo, content_x, content_y);
        }

        // in-flow 子盒矩形（content-origin 系）。零尺寸盒不参与行/列聚类。
        let mut rects: Vec<(f32, f32, f32, f32)> = box_node
            .children
            .iter()
            .filter(|c| !c.is_absolute && !c.is_fixed && c.width > 0.5 && c.height > 0.5)
            .map(|c| (c.x, c.y, c.width, c.height))
            .collect();
        if rects.is_empty() {
            return;
        }
        rects.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));

        // 行聚类：flex wrap 行内 item 主轴 y 一致（align-items: baseline 的行内
        // 错位 FIXME 挂账——首版按 y 相近归行，行界取该行 item 并集范围）。
        let mut rows: Vec<ItemRow> = Vec::new();
        for &(x, y, w, h) in &rects {
            match rows.last_mut() {
                Some(row) if (row.top - y).abs() <= 0.5 => {
                    row.items.push((x, y, w, h));
                    row.bottom = row.bottom.max(y + h);
                }
                _ => rows.push(ItemRow {
                    items: vec![(x, y, w, h)],
                    top: y,
                    bottom: y + h,
                }),
            }
        }
        for row in &mut rows {
            row.items.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        if rows.len() < 2 && !col_visible {
            return;
        }

        // 首段首宽/首色与样式发射走模块级 helper（R5600 提取共享——规范算法
        // 路径 gap_rules_grid 同口径消费）。
        let first_width = |segments: &Vec<zero_css_parser::values::RuleWidthSegment>| -> f32 {
            rule_first_width(segments, box_node, style)
        };
        let first_color =
            |segments: &Vec<zero_css_parser::values::RuleColorSegment>| -> zero_render_foundation::color::Color {
                rule_first_color(segments, style)
            };

        // multicol 语境已在函数首 gate（mc_flow_clip 存在即整组不画）——此处
        // row/column rule 发射只服务普通 flex 语境。

        // ── row rules（行 gap 中线的水平条）── 先发射（column rule 后绘覆盖
        // 交叉区，006 ref 实证列 rule 居上）。
        if row_visible {
            let rw = first_width(&style.row_rule_width);
            let color = first_color(&style.row_rule_color);
            for pair in rows.windows(2) {
                let (upper, lower) = (&pair[0], &pair[1]);
                // css-gaps-1 §gap-rules：rule 段限「两侧都有内容」——x 段取相邻两行
                // 内容范围的交集（交集空 = 单侧悬空，不画）。
                let upper_min = upper.items.iter().map(|r| r.0).fold(f32::MAX, f32::min);
                let upper_max = upper.items.iter().map(|r| r.0 + r.2).fold(f32::MIN, f32::max);
                let lower_min = lower.items.iter().map(|r| r.0).fold(f32::MAX, f32::min);
                let lower_max = lower.items.iter().map(|r| r.0 + r.2).fold(f32::MIN, f32::max);
                let x_start = upper_min.max(lower_min);
                let x_end = upper_max.min(lower_max);
                if x_end - x_start <= 0.5 {
                    continue;
                }
                let mid_y = (upper.bottom + lower.top) / 2.0;
                let rect = Rect::new(content_x + x_start, content_y + mid_y - rw / 2.0, x_end - x_start, rw);
                emit_rule(self, rect, color, row_style, false);
            }
        }

        // ── column rules（行内相邻 item 间隙中线的竖条，逐行分段）── 段 y 范围 =
        // 行范围向相邻行 gap 半程延伸（flex-gap-decorations-003 ref 定谳：段端点
        // 落在交叉 row rule 中线上——行 1 段底 = 行底 + row_gap/2；首行顶/末行底
        // 不延伸）。同一间隙 x 中线跨行连续时段自然衔接（006 ref 蓝条贯穿）。
        if col_visible {
            let cw = first_width(&style.column_rule_width);
            let color = first_color(&style.column_rule_color);
            for (idx, row) in rows.iter().enumerate() {
                let half_gap_above = if idx > 0 {
                    (row.top - rows[idx - 1].bottom) / 2.0
                } else {
                    0.0
                };
                let half_gap_below = if idx + 1 < rows.len() {
                    (rows[idx + 1].top - row.bottom) / 2.0
                } else {
                    0.0
                };
                let seg_top = row.top - half_gap_above;
                let seg_bottom = row.bottom + half_gap_below;
                let seg_h = seg_bottom - seg_top;
                if seg_h <= 0.5 {
                    continue;
                }
                for pair in row.items.windows(2) {
                    let gap = pair[1].0 - (pair[0].0 + pair[0].2);
                    // css-gaps-1 §gap-rules：gap 为 0（贴边）仍绘——rule 段中心落在
                    // 相邻 item 边界线上，宽度侵入两侧 item（033 实证 ref x=45/95
                    // 全高条，贴边边界逐行分段缺席与在席同语义）；仅真正重叠
                    //（负 gap）跳过。
                    if gap < -0.5 {
                        continue;
                    }
                    let mid_x = pair[0].0 + pair[0].2 + gap.max(0.0) / 2.0;
                    let rect = Rect::new(content_x + mid_x - cw / 2.0, content_y + seg_top, cw, seg_h);
                    emit_rule(self, rect, color, col_style, true);
                }
            }
        }
    }
}
