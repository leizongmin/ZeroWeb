//! flex/grid 容器 gap rule（row-rule / column-rule 族）绘制 — css-gaps-1 §gap-rules。
//!
//! [`Self::paint_gap_rules`] 在容器装饰相位调用（painter/mod.rs 2c''——
//! 背景/边框后、全部内容前，multicol 2c 列分隔线同层），从已布局子盒的
//! 实际位置聚类行/列几何，不依赖布局算法内部状态。z 序＝规则条垫 item
//! 背景之下（033 ref z-index:-1 混色定谳——alpha 0.2 item 背景透显条带）。
//! 样式消费：grid 规范路径（[`Self::paint_grid_gap_rules_spec`]）与 flex 聚类
//! 路径均逐 gap 列表消费（css-gaps-1 §4.5-4.6，R5601/R5603）。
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

/// 行/列聚类后的单线内容：线内 item 矩形（content-origin 系）与线范围
///（横排＝y 顶底／竖排＝x 左右，R5603 轴向泛化）。
struct FlexLine {
    items: Vec<(f32, f32, f32, f32)>, // (x, y, w, h)
    lo: f32,
    hi: f32,
}

/// css-gaps-1 列表声明检测（§4.5）：多段或含 repeat 的 pattern。碎片化重绘
/// 语境（[`Painter::mc_frag_repaint`]）下列表声明整组不画——§4.6 跨片段抑制
/// gap 计数消费未支持，逐片段从 0 重启 pattern 只会错轮换（frag-023 实证）。
fn rule_list_declared(style: &ComputedStyle) -> bool {
    let list_declared = |style_segs: &[values::RuleStyleSegment],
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
    list_declared(&style.row_rule_style, &style.row_rule_width, &style.row_rule_color)
        || list_declared(
            &style.column_rule_style,
            &style.column_rule_width,
            &style.column_rule_color,
        )
}

/// 单个 rule 宽度值解析（§4.5 列表逐 gap 消费共用；关键字 thin/medium/thick =
/// 1/3/5px 与 border-width 关键字一致；长度经 resolve_length，% 按容器 content
/// 尺寸）。
pub(crate) fn rule_width_px(width: &values::ColumnRuleWidthValue, box_node: &LayoutBox, style: &ComputedStyle) -> f32 {
    match width {
        values::ColumnRuleWidthValue::Thin => 1.0,
        values::ColumnRuleWidthValue::Thick => 5.0,
        values::ColumnRuleWidthValue::Length(length) => {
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
        values::ColumnRuleWidthValue::Medium => 3.0,
    }
}

/// 单个 rule 颜色值按元素 color 解析（§4.5 列表逐 gap 消费共用）。
pub(crate) fn rule_color_resolved(
    color: &values::ColorValue,
    style: &ComputedStyle,
) -> zero_render_foundation::color::Color {
    resolve_color_current(color, &style.color)
}

/// css-gaps-1 §4.5 列表展开模式：整数 repeat 已展开为平值序列，auto repeat
/// 保留循环体待逐 gap 赋值期展开（§4.6：leading 定值、auto 区间循环体轮换、
/// trailing 定值）。
pub(crate) struct RuleListPattern<T> {
    /// auto 前的平值序列（无 auto 时即全列表）。
    leading: Vec<T>,
    /// auto repeat 循环体（Some = 列表含 auto）。
    auto: Option<Vec<T>>,
    /// auto 后的平值序列。
    trailing: Vec<T>,
}

/// repeat 计数（文法 integer [1,∞]）：`N` 直取；calc 折叠取整（round，<1 归
/// 1）；`Auto` 由调用侧按 auto 语义处理（此处返 None）。
fn repeat_fixed_count(count: &values::RuleRepeatCount) -> Option<u32> {
    match count {
        values::RuleRepeatCount::N(n) => Some(*n),
        values::RuleRepeatCount::Calc(expr) => {
            let v = values::types::parse_calc(expr)?;
            let n = values::types::eval_calc(&v, None)?.round();
            Some(n.max(1.0) as u32)
        }
        values::RuleRepeatCount::Auto => None,
    }
}

/// rule-width 列表展开（§4.5；三族段型同构，逐族 builder）。计数折叠失败
/// 返 None（调用方整组不画，同 [`rule_lists_unsupported`] 保守口径）。
pub(crate) fn rule_width_pattern(
    segments: &[values::RuleWidthSegment],
) -> Option<RuleListPattern<values::ColumnRuleWidthValue>> {
    let mut leading = Vec::new();
    let mut auto = None;
    let mut trailing = Vec::new();
    for seg in segments {
        match seg {
            values::RuleWidthSegment::Plain(w) => {
                let slot = if auto.is_some() { &mut trailing } else { &mut leading };
                slot.push(w.clone());
            }
            values::RuleWidthSegment::Repeat { count, widths } => match count {
                values::RuleRepeatCount::Auto => {
                    if auto.replace(widths.clone()).is_some() {
                        // 文法门已拒双 auto（invalid 页钉）；防御整组不画。
                        return None;
                    }
                }
                c => {
                    let n = repeat_fixed_count(c)?;
                    let slot = if auto.is_some() { &mut trailing } else { &mut leading };
                    for _ in 0..n {
                        slot.extend(widths.iter().cloned());
                    }
                }
            },
        }
    }
    Some(RuleListPattern {
        leading,
        auto,
        trailing,
    })
}

/// rule-color 列表展开（同 [`rule_width_pattern`] 口径）。
pub(crate) fn rule_color_pattern(segments: &[values::RuleColorSegment]) -> Option<RuleListPattern<values::ColorValue>> {
    let mut leading = Vec::new();
    let mut auto = None;
    let mut trailing = Vec::new();
    for seg in segments {
        match seg {
            values::RuleColorSegment::Plain(c) => {
                let slot = if auto.is_some() { &mut trailing } else { &mut leading };
                slot.push(c.clone());
            }
            values::RuleColorSegment::Repeat { count, colors } => match count {
                values::RuleRepeatCount::Auto => {
                    if auto.replace(colors.clone()).is_some() {
                        return None;
                    }
                }
                c => {
                    let n = repeat_fixed_count(c)?;
                    let slot = if auto.is_some() { &mut trailing } else { &mut leading };
                    for _ in 0..n {
                        slot.extend(colors.iter().cloned());
                    }
                }
            },
        }
    }
    Some(RuleListPattern {
        leading,
        auto,
        trailing,
    })
}

/// rule-style 列表展开（同 [`rule_width_pattern`] 口径）。
pub(crate) fn rule_style_pattern(
    segments: &[values::RuleStyleSegment],
) -> Option<RuleListPattern<values::ColumnRuleStyleValue>> {
    let mut leading = Vec::new();
    let mut auto = None;
    let mut trailing = Vec::new();
    for seg in segments {
        match seg {
            values::RuleStyleSegment::Plain(s) => {
                let slot = if auto.is_some() { &mut trailing } else { &mut leading };
                slot.push(s.clone());
            }
            values::RuleStyleSegment::Repeat { count, styles } => match count {
                values::RuleRepeatCount::Auto => {
                    if auto.replace(styles.clone()).is_some() {
                        return None;
                    }
                }
                c => {
                    let n = repeat_fixed_count(c)?;
                    let slot = if auto.is_some() { &mut trailing } else { &mut leading };
                    for _ in 0..n {
                        slot.extend(styles.iter().cloned());
                    }
                }
            },
        }
    }
    Some(RuleListPattern {
        leading,
        auto,
        trailing,
    })
}

/// §4.6 赋值算法：placement 序逐 gap 取值。无 auto＝平列表轮换（不足从头
/// 再轮）；有 auto＝leading 定值、auto 区间循环体轮换、trailing 定值
///（trailing 窗口末对齐 gap 末尾，与 leading 重叠时排除已占 gap，值按序
/// 消费）。
pub(crate) fn assign_rule_list<T: Clone>(pattern: &RuleListPattern<T>, gap_count: usize) -> Option<Vec<T>> {
    if gap_count == 0 {
        return Some(Vec::new());
    }
    match &pattern.auto {
        None => {
            if pattern.leading.is_empty() {
                return None;
            }
            let cycle = &pattern.leading;
            Some((0..gap_count).map(|i| cycle[i % cycle.len()].clone()).collect())
        }
        Some(body) => {
            if body.is_empty() {
                return None;
            }
            let lead = pattern.leading.len().min(gap_count);
            let trail_start = gap_count.saturating_sub(pattern.trailing.len()).max(lead);
            let mut out = Vec::with_capacity(gap_count);
            out.extend(pattern.leading[..lead].iter().cloned());
            for i in lead..trail_start {
                out.push(body[(i - lead) % body.len()].clone());
            }
            out.extend(pattern.trailing[..gap_count - trail_start].iter().cloned());
            debug_assert_eq!(out.len(), gap_count);
            Some(out)
        }
    }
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
        // 碎片化重绘语境（multicol 列 flush 清窗路径，mod.rs 置位）：列表声明保守
        // 整组不画（§4.6 跨片段抑制 gap 计数消费未支持，逐片段从 0 重启只错轮换，
        // frag-023 实证）；单值规则经列窗 clip 兜底不受影响（frag-006 R5597 实证）。
        if self.mc_frag_repaint && rule_list_declared(style) {
            return;
        }
        // css-gaps-1 列表模式构建（§4.5 展开，R5601 grid 路径同 helper；构建失败
        // ＝invalid 声明防御整组不画——calc 折叠失败/双 auto）。可见性＝模式含
        // 任一可见样式（任一可见值终将落在某 gap；首段 none 不再压制后续可见段）。
        let style_vis = |s: &values::ColumnRuleStyleValue| {
            !matches!(
                s,
                values::ColumnRuleStyleValue::None | values::ColumnRuleStyleValue::Hidden
            )
        };
        let pat_vis = |p: &Option<RuleListPattern<values::ColumnRuleStyleValue>>| {
            p.as_ref().is_some_and(|p| {
                p.leading.iter().any(&style_vis)
                    || p.auto.as_ref().is_some_and(|b| b.iter().any(&style_vis))
                    || p.trailing.iter().any(&style_vis)
            })
        };
        let row_style_pat = rule_style_pattern(&style.row_rule_style);
        let col_style_pat = rule_style_pattern(&style.column_rule_style);
        let row_width_pat = rule_width_pattern(&style.row_rule_width);
        let col_width_pat = rule_width_pattern(&style.column_rule_width);
        let row_color_pat = rule_color_pattern(&style.row_rule_color);
        let col_color_pat = rule_color_pattern(&style.column_rule_color);
        if row_style_pat.is_none()
            || col_style_pat.is_none()
            || row_width_pat.is_none()
            || col_width_pat.is_none()
            || row_color_pat.is_none()
            || col_color_pat.is_none()
        {
            return;
        }
        let row_visible = pat_vis(&row_style_pat);
        let col_visible = pat_vis(&col_style_pat);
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

        // R5600：grid 容器且布局层 track 几何已出 → 规范算法路径
        //（css-gaps-1 §3.1-§3.5 全语义：break/inset/visibility/overlap；几何单源
        // LayoutResult::grid_gap_geometry——taffy DetailedGridInfo）。写向/方向
        // 语境物理映射在发射边界（R5602 AxisPhys），缺键（未建盒/增量路径）回落
        // 下方 item 聚类近似。
        if matches!(style.display, DisplayValue::Grid | DisplayValue::InlineGrid)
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
        // 轴向泛化（R5603）：横排 line＝y 行（主轴 x）、竖排 line＝x 列（主轴
        // y；css-writing-modes-3，vertical-* 块流沿水平、行内沿垂直）。聚类轴
        // 排序＋线内按主轴坐标升序（几何序）。
        let vertical = style.writing_mode.is_vertical_block_flow();
        if vertical {
            rects.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        } else {
            rects.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
        }

        // 线聚类：line 内 item 聚类轴起点一致（±0.5 容差；align-items: baseline
        // 的行内错位 FIXME 挂账——首版按轴相近归线，线界取该线 item 并集范围）。
        let mut lines: Vec<FlexLine> = Vec::new();
        for &(x, y, w, h) in &rects {
            let (lo, hi) = if vertical { (x, x + w) } else { (y, y + h) };
            match lines.last_mut() {
                Some(line) if (line.lo - lo).abs() <= 0.5 => {
                    line.items.push((x, y, w, h));
                    line.hi = line.hi.max(hi);
                }
                _ => lines.push(FlexLine {
                    items: vec![(x, y, w, h)],
                    lo,
                    hi,
                }),
            }
        }
        for line in &mut lines {
            if vertical {
                line.items.sort_by(|a, b| a.1.total_cmp(&b.1));
            } else {
                line.items.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
        }
        if lines.len() < 2 && !col_visible {
            return;
        }

        // multicol 语境已在函数首 gate（mc_flow_clip 存在即整组不画）——此处
        // row/column rule 发射只服务普通 flex 语境。

        // §4.6 赋值序＝placement 方向：cross 轴（line 序）随块流方向（vertical-rl
        // 线右→左＝物理序反转；横排恒上→下）；主轴（line 内 item 对序）随行内
        // 方向（rtl 反转；竖排行内 ltr 恒上→下，vertical×rtl 组合语料未覆盖 FIXME
        // 同 grid R5602 挂账）。主轴 item 对横越 line 连续编号不重置（§4.6 flexbox
        // 多 line 顺序赋值）。
        let cross_reverse = matches!(style.writing_mode, zero_style_system::WritingModeValue::VerticalRl);
        let main_reverse = matches!(style.direction, zero_style_system::DirectionValue::Rtl);

        // 三族 per-gap 数组（§4.6 赋值；gap 计数聚类后方知）。任一 family 缺值
        //（空列表无 auto）整组不画，同 grid 规范路径保守口径。
        let cross_gaps = lines.len().saturating_sub(1);
        let main_gaps: usize = lines.iter().map(|l| l.items.len().saturating_sub(1)).sum();
        let (Some(row_styles), Some(col_styles)) = (
            row_style_pat.as_ref().and_then(|p| assign_rule_list(p, cross_gaps)),
            col_style_pat.as_ref().and_then(|p| assign_rule_list(p, main_gaps)),
        ) else {
            return;
        };
        let (Some(row_widths), Some(col_widths)) = (
            row_width_pat.as_ref().and_then(|p| assign_rule_list(p, cross_gaps)),
            col_width_pat.as_ref().and_then(|p| assign_rule_list(p, main_gaps)),
        ) else {
            return;
        };
        let (Some(row_colors), Some(col_colors)) = (
            row_color_pat.as_ref().and_then(|p| assign_rule_list(p, cross_gaps)),
            col_color_pat.as_ref().and_then(|p| assign_rule_list(p, main_gaps)),
        ) else {
            return;
        };

        // ── row rules（cross 轴 gap 中线条）── 先发射（column rule 后绘覆盖交叉
        // 区，006 ref 实证列 rule 居上）。横排＝水平条；竖排＝竖条（emit stroke
        // 方向＝条带所在物理轴）。段限「两侧都有内容」＝相邻线 item 主轴范围交集
        //（交集空＝单侧悬空不画，§4.6 抑制 gap 仍消费赋值序位）。
        if row_visible {
            // placement 序相邻线对（cross_reverse 时物理序反转）。
            let pairs: Vec<(usize, usize)> = if cross_reverse {
                (0..cross_gaps).map(|i| (cross_gaps - i, cross_gaps - i - 1)).collect()
            } else {
                (0..cross_gaps).map(|i| (i, i + 1)).collect()
            };
            for (ord, (i, j)) in pairs.iter().enumerate() {
                let (a, b) = (&lines[*i], &lines[*j]);
                let (s_start, s_end) = if vertical {
                    let a_min = a.items.iter().map(|r| r.1).fold(f32::MAX, f32::min);
                    let a_max = a.items.iter().map(|r| r.1 + r.3).fold(f32::MIN, f32::max);
                    let b_min = b.items.iter().map(|r| r.1).fold(f32::MAX, f32::min);
                    let b_max = b.items.iter().map(|r| r.1 + r.3).fold(f32::MIN, f32::max);
                    (a_min.max(b_min), a_max.min(b_max))
                } else {
                    let a_min = a.items.iter().map(|r| r.0).fold(f32::MAX, f32::min);
                    let a_max = a.items.iter().map(|r| r.0 + r.2).fold(f32::MIN, f32::max);
                    let b_min = b.items.iter().map(|r| r.0).fold(f32::MAX, f32::min);
                    let b_max = b.items.iter().map(|r| r.0 + r.2).fold(f32::MIN, f32::max);
                    (a_min.max(b_min), a_max.min(b_max))
                };
                if s_end - s_start <= 0.5 {
                    continue;
                }
                let mid = (a.hi + b.lo) / 2.0;
                let width = rule_width_px(&row_widths[ord], box_node, style);
                let color = rule_color_resolved(&row_colors[ord], style);
                let rect = if vertical {
                    Rect::new(
                        content_x + mid - width / 2.0,
                        content_y + s_start,
                        width,
                        s_end - s_start,
                    )
                } else {
                    Rect::new(
                        content_x + s_start,
                        content_y + mid - width / 2.0,
                        s_end - s_start,
                        width,
                    )
                };
                emit_rule(self, rect, color, Some(&row_styles[ord]), vertical);
            }
        }

        // ── column rules（main 轴 gap 中线条，逐 line 分段）── 段沿 cross 轴范围
        // ＝ line 范围向相邻线 gap 半程延伸（flex-gap-decorations-003 ref 定谳：段
        // 端点落在交叉 row rule 中线上；首/末线不外侧延伸；竖排镜像）。同一间隙
        // 中线跨 line 连续时段自然衔接（006 ref 蓝条贯穿）。gap 为 0（贴边）仍
        // 绘——rule 段中心落在相邻 item 边界线上（033 贴边语义）；真正重叠（负
        // gap）跳过绘制但仍消费赋值序位。
        if col_visible {
            let mut g = 0usize;
            // line 遍历序＝cross placement 序（vertical-rl 反转）；段延伸取物理
            // 相邻线，与遍历序无关。
            let line_seq: Vec<usize> = if cross_reverse {
                (0..lines.len()).rev().collect()
            } else {
                (0..lines.len()).collect()
            };
            for &j in &line_seq {
                let line = &lines[j];
                let half_lo = if j > 0 { (line.lo - lines[j - 1].hi) / 2.0 } else { 0.0 };
                let half_hi = if j + 1 < lines.len() {
                    (lines[j + 1].lo - line.hi) / 2.0
                } else {
                    0.0
                };
                let seg_lo = line.lo - half_lo;
                let seg_hi = line.hi + half_hi;
                if seg_hi - seg_lo <= 0.5 {
                    continue;
                }
                let n = line.items.len();
                for k in 0..n.saturating_sub(1) {
                    // item 对 placement 序（main_reverse 时物理序反转；items 已按
                    // 主轴升序，物理相邻）。
                    let (pi, pj) = if main_reverse {
                        (n - 2 - k, n - 1 - k)
                    } else {
                        (k, k + 1)
                    };
                    let (a, b) = (&line.items[pi], &line.items[pj]);
                    let gap = if vertical { b.1 - (a.1 + a.3) } else { b.0 - (a.0 + a.2) };
                    let mid = if vertical {
                        a.1 + a.3 + gap.max(0.0) / 2.0
                    } else {
                        a.0 + a.2 + gap.max(0.0) / 2.0
                    };
                    let idx = g;
                    g += 1;
                    if gap < -0.5 {
                        continue;
                    }
                    let width = rule_width_px(&col_widths[idx], box_node, style);
                    let color = rule_color_resolved(&col_colors[idx], style);
                    let rect = if vertical {
                        Rect::new(
                            content_x + seg_lo,
                            content_y + mid - width / 2.0,
                            seg_hi - seg_lo,
                            width,
                        )
                    } else {
                        Rect::new(
                            content_x + mid - width / 2.0,
                            content_y + seg_lo,
                            width,
                            seg_hi - seg_lo,
                        )
                    };
                    emit_rule(self, rect, color, Some(&col_styles[idx]), !vertical);
                }
            }
        }
    }
}
