//! grid 容器 gap rule 规范算法路径 — css-gaps-1 §3.1-§3.5（R5600）。
//!
//! 输入 = 布局层 `GridGapGeometry`（taffy DetailedGridInfo used sizes/gutters
//! 累加的 track 物理坐标 + item 1-indexed 线索引 span）。算法逐字实现规范：
//!
//! 1. §3.1.1 segment endpoints：每条 gap 中心线上，bounds 端点（两端）+ 每个
//!    交叉 gap junction 的端点对（进入 = end 型、离开 = start 型，end-start 序）。
//! 2. §3.1.2 分段：`none` 单段；`normal`（grid = T 交断/十字续行，由
//!    discontiguous 测试自然涌现）；`intersection` 需 junction 被 spanning
//!    item 对侧夹持（flanked）才续段。discontiguous = 段矩形（gap 带宽 × 段
//!    跨度）与任一 item 区严格相交（边界接触豁免）。
//! 3. §3.3 insets：cap/junction 分类（junction 端点 = 交叉轴段覆盖该 junction；
//!    否则 cap——含悬空 junction）。正值缩进/负值外扩/`overlap-join` junction
//!    处外扩半 crossing gap + 半 crossing rule width；百分比按 crossing gap
//!    width 解析（bounds 端点 crossing = 0）。
//! 4. §3.4 visibility-items：`all`（grid `normal` 同义）全绘；`around` 邻域
//!    至少一侧有 item；`between` 两侧均有。
//! 5. §3.5 rule-overlap：初值 `row-over-column` = 行条绘制在列条之上（发射
//!    序列条先行、行条后行——与旧聚类路径的先 row 后 column 相反）。
//!
//! flex 路径不走此模块（DetailedGridInfo 仅 Grid display 进表）；写向/方向
//! 语境全支持（R5602 物理映射：逻辑轴序坐标 → emit 边界按 AxisPhys 变换，
//! 竖排下列/行条横竖互换、rtl/rl 轴序翻转）。
//! 样式消费逐 gap 列表轮换（css-gaps-1 §4.5-4.6，R5601：整数 repeat 展开、
//! auto 区间循环体轮换、placement 序赋值）；double/groove 等立体样式仍按
//! solid fill 近似（emit_rule FIXME）。
//! 分类单源非对称 FIXME（规范未定序）：行轴 junction 分类读列轴 raw 覆盖、
//! 列轴读行轴 FINAL 覆盖；偏差仅在双轴 inset 互指场景出现，语料无此形。
//!
//! <https://drafts.csswg.org/css-gaps-1/#gap-rules>

use zero_css_parser::values::{self};
use zero_layout_engine::{GridGapGeometry, GridItemSpan, LayoutBox};
use zero_render_foundation::geometry::Rect;
use zero_style_system::ComputedStyle;

use super::Painter;
use super::gap_rules::{
    assign_rule_list, emit_rule, rule_color_pattern, rule_color_resolved, rule_style_pattern, rule_width_pattern,
    rule_width_px,
};

/// 几何容差（px）：严格相交判定的边界接触豁免（相邻 item 贴边不算穿过）。
const EPS: f32 = 0.5;

/// item 区（content origin 系物理矩形 x0, x1, y0, y1）。1-indexed 线号 [cs, ce)：
/// 占据 track cs-1 ..= ce-2（0-based 含）——末线 ce 是末占据轨的**终点线**，
/// track 索引 = ce-2（与 [`covers_track`] 同式）。
fn item_rect(geo: &GridGapGeometry, it: &GridItemSpan) -> (f32, f32, f32, f32) {
    let cs = (it.col_start.max(1) as usize).saturating_sub(1);
    let ce = (it.col_end.max(2) as usize).saturating_sub(2); // 末占据 track（含）
    let rs = (it.row_start.max(1) as usize).saturating_sub(1);
    let re = (it.row_end.max(2) as usize).saturating_sub(2);
    let x0 = geo.column_starts.get(cs).copied().unwrap_or(0.0);
    let x1 = geo.column_ends.get(ce).copied().unwrap_or(x0);
    let y0 = geo.row_starts.get(rs).copied().unwrap_or(0.0);
    let y1 = geo.row_ends.get(re).copied().unwrap_or(y0);
    (x0, x1, y0, y1)
}

/// item 是否占据 track t（0-based；axis=false 列 / true 行）。
fn covers_track(it: &GridItemSpan, t: usize, row: bool) -> bool {
    let (s, e) = if row {
        (it.row_start.max(1) as usize, it.row_end.max(1) as usize)
    } else {
        (it.col_start.max(1) as usize, it.col_end.max(1) as usize)
    };
    s - 1 <= t && t <= e - 2
}

/// item 是否跨过 gap g（0-based，同轴）：占据 track g 与 g+1 两邻轨。
fn spans_gap(it: &GridItemSpan, g: usize, row: bool) -> bool {
    covers_track(it, g, row) && covers_track(it, g + 1, row)
}

/// 单轴 track 物理坐标（content origin 系）。
struct AxisTracks {
    starts: Vec<f32>,
    ends: Vec<f32>,
}

impl AxisTracks {
    fn new(starts: &[f32], ends: &[f32]) -> Self {
        Self {
            starts: starts.to_vec(),
            ends: ends.to_vec(),
        }
    }
    /// gap 数（相邻 track 对；gap:0 退化带保留——贴边仍绘语义）。
    fn gaps(&self) -> usize {
        self.starts.len().saturating_sub(1)
    }
    /// gap g 物理带（track g 终点 → track g+1 起点）。
    fn gap_band(&self, g: usize) -> (f32, f32) {
        (self.ends[g], self.starts[g + 1])
    }
    /// track 集物理端点（首轨起点 0、末轨终点）＝段轴 bounds。
    fn extent(&self) -> f32 {
        self.ends.last().copied().unwrap_or(0.0)
    }
}

/// 分段端点（§3.1.1）。`cross_gap` = Some(cross 轴 gap 索引) 表示位于 gap
/// junction（crossing gap width = 该带尺寸）；None = bounds（crossing = 0）。
struct GapEndpoint {
    pos: f32,
    cross_gap: Option<usize>,
}

/// 段后处理产物：FINAL [lo, hi]（已 inset/visibility）。
type FinalSeg = (f32, f32);

/// 物理轴（content origin 系）：X 横向 / Y 纵向。
#[derive(Clone, Copy, PartialEq)]
enum PhysAxis {
    X,
    Y,
}

/// 逻辑轴物理映射（css-writing-modes-3 轴走向；css-gaps-1 §4.6 placement 序
/// ＝逻辑序）。R5602 探针定谳：taffy DetailedGridInfo 坐标 = 逻辑轴序（逻辑
/// 0 号轨在轴起点），物理位置由盒布局按 writing-mode/direction 兑现——变换
/// 收在 emit 边界，逻辑空间全链（分段/inset/visibility/逐 gap 赋值序）不动。
#[derive(Clone, Copy)]
struct AxisPhys {
    /// 该逻辑轴轨坐标所在物理轴。
    axis: PhysAxis,
    /// 逻辑升序与物理正方向相反（rtl 列轴 / vertical-rl 行轴）。
    flip: bool,
    /// flip 换算基准（轨集总长）。
    extent: f32,
}

impl AxisPhys {
    fn point_to_phys(&self, v: f32) -> f32 {
        if self.flip { self.extent - v } else { v }
    }
    /// 逻辑带 [lo, hi] → 物理带（flip 时换序）。
    fn band(&self, lo: f32, hi: f32) -> (f32, f32) {
        if self.flip {
            (self.extent - hi, self.extent - lo)
        } else {
            (lo, hi)
        }
    }
}

/// 写向/方向 →（列轴, 行轴）物理映射。sideways-* 已在 parse 归一化
///（`WritingModeValue` R1785）；vertical＋rtl 组合语料未覆盖，按同规则合成
///（列轴竖向、行轴 flip 与否随 rl/lr）。
fn axis_phys_maps(style: &ComputedStyle, col_extent: f32, row_extent: f32) -> (AxisPhys, AxisPhys) {
    use zero_style_system::DirectionValue;
    match style.writing_mode {
        zero_style_system::WritingModeValue::VerticalLr => (
            AxisPhys {
                axis: PhysAxis::Y,
                flip: false,
                extent: col_extent,
            },
            AxisPhys {
                axis: PhysAxis::X,
                flip: false,
                extent: row_extent,
            },
        ),
        zero_style_system::WritingModeValue::VerticalRl => (
            AxisPhys {
                axis: PhysAxis::Y,
                flip: false,
                extent: col_extent,
            },
            AxisPhys {
                axis: PhysAxis::X,
                flip: true,
                extent: row_extent,
            },
        ),
        zero_style_system::WritingModeValue::HorizontalTb => match style.direction {
            DirectionValue::Rtl => (
                AxisPhys {
                    axis: PhysAxis::X,
                    flip: true,
                    extent: col_extent,
                },
                AxisPhys {
                    axis: PhysAxis::Y,
                    flip: false,
                    extent: row_extent,
                },
            ),
            DirectionValue::Ltr => (
                AxisPhys {
                    axis: PhysAxis::X,
                    flip: false,
                    extent: col_extent,
                },
                AxisPhys {
                    axis: PhysAxis::Y,
                    flip: false,
                    extent: row_extent,
                },
            ),
        },
    }
}

impl Painter {
    /// grid gap rule 规范算法路径（css-gaps-1 §3.1-§3.5 全语义）。
    ///
    /// 调用点 = [`super::paint_gap_rules`] 容器装饰相位（2c''，滚动位移已折入
    /// `content_x/content_y`）；几何/样式/writing-mode 门在调用侧完成。
    pub(crate) fn paint_grid_gap_rules_spec(
        &mut self,
        box_node: &LayoutBox,
        style: &ComputedStyle,
        geo: &GridGapGeometry,
        content_x: f32,
        content_y: f32,
    ) {
        let cols = AxisTracks::new(&geo.column_starts, &geo.column_ends);
        let rows = AxisTracks::new(&geo.row_starts, &geo.row_ends);
        if cols.gaps() == 0 && rows.gaps() == 0 {
            return;
        }

        // 样式消费（css-gaps-1 §4.5-4.6 列表模型，R5601）：三族 per-gap 展开
        //（§4.5 整数 repeat 展开、auto 循环体保留；§4.6 placement 序逐 gap 赋
        // 值——逻辑 gap0 = placement 起点，各写向/方向语境下与 track 索引同
        // 序，物理朝向由发射映射兑现）。
        // 展开非法（计数折叠失败/双 auto——解析门已拒）整组不画，同旧门口径。
        let (Some(row_styles), Some(col_styles)) = (
            rule_style_pattern(&style.row_rule_style).and_then(|p| assign_rule_list(&p, rows.gaps())),
            rule_style_pattern(&style.column_rule_style).and_then(|p| assign_rule_list(&p, cols.gaps())),
        ) else {
            return;
        };
        let (Some(row_widths), Some(col_widths)) = (
            rule_width_pattern(&style.row_rule_width).and_then(|p| assign_rule_list(&p, rows.gaps())),
            rule_width_pattern(&style.column_rule_width).and_then(|p| assign_rule_list(&p, cols.gaps())),
        ) else {
            return;
        };
        let (Some(row_colors), Some(col_colors)) = (
            rule_color_pattern(&style.row_rule_color).and_then(|p| assign_rule_list(&p, rows.gaps())),
            rule_color_pattern(&style.column_rule_color).and_then(|p| assign_rule_list(&p, cols.gaps())),
        ) else {
            return;
        };
        // 可见性按逐 gap 样式裁决（任一 gap 可见即进；隐藏 gap 发射期跳过）。
        let gap_style_visible = |s: &values::ColumnRuleStyleValue| {
            !matches!(
                s,
                values::ColumnRuleStyleValue::None | values::ColumnRuleStyleValue::Hidden
            )
        };
        let row_visible = row_styles.iter().any(&gap_style_visible);
        let col_visible = col_styles.iter().any(&gap_style_visible);
        if !row_visible && !col_visible {
            return;
        }
        let row_width_px: Vec<f32> = row_widths.iter().map(|w| rule_width_px(w, box_node, style)).collect();
        let col_width_px: Vec<f32> = col_widths.iter().map(|w| rule_width_px(w, box_node, style)).collect();
        let row_colors: Vec<_> = row_colors.iter().map(|c| rule_color_resolved(c, style)).collect();
        let col_colors: Vec<_> = col_colors.iter().map(|c| rule_color_resolved(c, style)).collect();

        // §3.1.2 raw 分段（行轴先行供列轴 junction 分类；列 raw 覆盖亦供行轴）。
        let col_raw = assemble_axis(&cols, &rows, geo, style.column_rule_break, false);
        let row_raw = assemble_axis(&rows, &cols, geo, style.row_rule_break, true);

        // §3.3/§3.4 后处理：行 FINAL（分类读列 raw）→ 列 FINAL（分类读行 FINAL）。
        // overlap-join 外扩取交叉 gap 自身 rule 宽（per-gap，R5601）。
        let row_final = finalize_axis(
            &rows,
            &cols,
            geo,
            &row_raw,
            OtherCoverage::Raw(&col_raw),
            style.row_rule_visibility_items,
            style,
            true,
            &col_width_px,
        );
        let col_final = finalize_axis(
            &cols,
            &rows,
            geo,
            &col_raw,
            OtherCoverage::Final(&row_final),
            style.column_rule_visibility_items,
            style,
            false,
            &row_width_px,
        );

        // 发射（§3.5 rule-overlap：初值 row-over-column = 列先发、行后发居上）。
        // rule 宽度带居中 gap 带中线；宽于带宽侵入两侧 item（§3 decorations 不
        // 占空间语义）；gap:0 退化带中心线落边界（033 贴边语义）。
        // 逐 gap 样式（§4.5-4.6 R5601）：宽度/颜色/样式按 gap 序查表，隐藏样式
        // 的 gap 不画（visible 判定同首段口径逐 gap 施行）。
        // 物理映射（R5602）：逻辑带/段范围经 [`AxisPhys`] 变换，横竖条按带所
        // 在物理轴泛化（竖排下列条=横条、行条=竖条）；emit_rule 的 stroke 方
        // 向 = 段方向 = cross 轴物理轴。
        let (col_phys, row_phys) = axis_phys_maps(style, cols.extent(), rows.extent());
        let emit_segs = |painter: &mut Self,
                         final_segs: &[(usize, Vec<FinalSeg>)],
                         col_axis: bool,
                         own: AxisPhys,
                         cross: AxisPhys,
                         widths: &[f32],
                         colors: &[zero_render_foundation::color::Color],
                         styles: &[values::ColumnRuleStyleValue]| {
            let vertical = matches!(cross.axis, PhysAxis::Y);
            for (g, segs) in final_segs {
                let Some(style_val) = styles.get(*g) else {
                    continue;
                };
                if matches!(
                    style_val,
                    values::ColumnRuleStyleValue::None | values::ColumnRuleStyleValue::Hidden
                ) {
                    continue;
                }
                let width = widths.get(*g).copied().unwrap_or(3.0);
                let Some(color) = colors.get(*g).copied() else {
                    continue;
                };
                let (band_lo, band_hi) = if col_axis { cols.gap_band(*g) } else { rows.gap_band(*g) };
                let (pb_lo, pb_hi) = own.band(band_lo, band_hi);
                let mid_p = (pb_lo + pb_hi) / 2.0;
                for &(lo, hi) in segs {
                    let sa = cross.point_to_phys(lo);
                    let sb = cross.point_to_phys(hi);
                    let (s0, s1) = (sa.min(sb), sa.max(sb));
                    let rect = match own.axis {
                        PhysAxis::X => Rect::new(content_x + mid_p - width / 2.0, content_y + s0, width, s1 - s0),
                        PhysAxis::Y => Rect::new(content_x + s0, content_y + mid_p - width / 2.0, s1 - s0, width),
                    };
                    emit_rule(painter, rect, color, Some(style_val), vertical);
                }
            }
        };
        let (first, second) = if matches!(style.rule_overlap, values::RuleOverlapValue::RowOverColumn) {
            (false, true) // 列先、行后（行居上）
        } else {
            (true, false)
        };
        for which in [first, second] {
            if which {
                if col_visible {
                    emit_segs(
                        self,
                        &col_final,
                        true,
                        col_phys,
                        row_phys,
                        &col_width_px,
                        &col_colors,
                        &col_styles,
                    );
                }
            } else if row_visible {
                emit_segs(
                    self,
                    &row_final,
                    false,
                    row_phys,
                    col_phys,
                    &row_width_px,
                    &row_colors,
                    &row_styles,
                );
            }
        }
    }
}

/// §3.1.2：单轴全 gap 端点表构建 + 装配。`row_axis` = 段轴为行（水平行条）。
/// 返回（gap 索引 → raw 段 [lo, hi] 列表，段轴坐标）。
fn assemble_axis(
    axis: &AxisTracks,
    cross: &AxisTracks,
    geo: &GridGapGeometry,
    break_mode: values::RuleBreakValue,
    row_axis: bool,
) -> Vec<(usize, Vec<FinalSeg>)> {
    // 端点表只依赖 cross 轴结构（全 gap 共享）；discontiguous/flanked 逐 gap。
    let mut endpoints = vec![GapEndpoint {
        pos: 0.0,
        cross_gap: None,
    }];
    for r in 0..cross.gaps() {
        endpoints.push(GapEndpoint {
            pos: cross.gap_band(r).0,
            cross_gap: Some(r),
        });
        endpoints.push(GapEndpoint {
            pos: cross.gap_band(r).1,
            cross_gap: Some(r),
        });
    }
    endpoints.push(GapEndpoint {
        pos: cross.extent(),
        cross_gap: None,
    });

    let mut out = Vec::new();
    for g in 0..axis.gaps() {
        let discontiguous = |lo: f32, hi: f32| span_hits_item(geo, g, lo, hi, row_axis);
        let flanked = |r: usize| junction_flanked(geo, g, r, row_axis);
        let segs = assemble(&endpoints, break_mode, &discontiguous, &flanked);
        if !segs.is_empty() {
            out.push((g, segs));
        }
    }
    out
}

/// discontiguous 谓词：段矩形（gap g 带 × 段轴 [lo, hi]）与 item 区严格相交。
fn span_hits_item(geo: &GridGapGeometry, g: usize, lo: f32, hi: f32, row_axis: bool) -> bool {
    // row_axis=true：行条（段沿 x，带 = 行 gap y 带）；false：列条（段沿 y，
    // 带 = 列 gap x 带）。
    // gap g 带 =（track g 终线，track g+1 起线），与 AxisTracks::gap_band 同式。
    let (band_lo, band_hi) = if row_axis {
        (
            geo.row_ends.get(g).copied().unwrap_or(0.0),
            geo.row_starts.get(g + 1).copied().unwrap_or(0.0),
        )
    } else {
        (
            geo.column_ends.get(g).copied().unwrap_or(0.0),
            geo.column_starts.get(g + 1).copied().unwrap_or(0.0),
        )
    };
    geo.items.iter().any(|it| {
        let (x0, x1, y0, y1) = item_rect(geo, it);
        if row_axis {
            // 段矩形 = x[lo,hi] × y[band_lo,band_hi]。
            x0 < hi - EPS && x1 > lo + EPS && y0 < band_hi - EPS && y1 > band_lo + EPS
        } else {
            // 段矩形 = x[band_lo,band_hi] × y[lo,hi]。
            y0 < hi - EPS && y1 > lo + EPS && x0 < band_hi - EPS && x1 > band_lo + EPS
        }
    })
}

/// flanked（§3.1.2）：行 gap r（列条）/ 列 gap r（行条）junction 被对侧
/// spanning item 夹持——axis 向 gap 两侧轨各存在跨 cross gap r 的 item。
fn junction_flanked(geo: &GridGapGeometry, g: usize, r: usize, row_axis: bool) -> bool {
    if row_axis {
        // 行条 gap g（行对），junction 在列 gap r：上/下 item（行 r / r+1 轨）
        // 各跨列 gap r。
        let above = geo
            .items
            .iter()
            .any(|it| covers_track(it, g, true) && spans_gap(it, r, false));
        let below = geo
            .items
            .iter()
            .any(|it| covers_track(it, g + 1, true) && spans_gap(it, r, false));
        above && below
    } else {
        // 列条 gap g（列对），junction 在行 gap r：左/右 item（列 g / g+1 轨）
        // 各跨行 gap r。
        let left = geo
            .items
            .iter()
            .any(|it| covers_track(it, g, false) && spans_gap(it, r, true));
        let right = geo
            .items
            .iter()
            .any(|it| covers_track(it, g + 1, false) && spans_gap(it, r, true));
        left && right
    }
}

/// §3.1.2 装配：`none` 单段；否则逐对扩展（discontiguous 截段、intersection
/// 需 flanked 续段）。端点表严格 start/end 交替（build 时保证）。
fn assemble(
    endpoints: &[GapEndpoint],
    break_mode: values::RuleBreakValue,
    discontiguous: &dyn Fn(f32, f32) -> bool,
    flanked: &dyn Fn(usize) -> bool,
) -> Vec<FinalSeg> {
    if endpoints.len() < 2 {
        return vec![];
    }
    if matches!(break_mode, values::RuleBreakValue::None) {
        return vec![(endpoints[0].pos, endpoints[endpoints.len() - 1].pos)];
    }
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 1 < endpoints.len() {
        // Empty Check：新段 = 首个未消费端点对。
        let s = endpoints[i].pos;
        if discontiguous(s, endpoints[i + 1].pos) {
            i += 2;
            continue;
        }
        // 扩展：peek 下一对（不消费）；candidate 不连续 /（intersection 时）
        // 该 junction 未夹持则止。
        let mut j = i + 2;
        while j + 1 < endpoints.len() {
            if discontiguous(s, endpoints[j + 1].pos) {
                break;
            }
            if matches!(break_mode, values::RuleBreakValue::Intersection)
                && !flanked(endpoints[j].cross_gap.expect("interior endpoint carries cross gap"))
            {
                break;
            }
            j += 2;
        }
        out.push((s, endpoints[j - 1].pos));
        i = j;
    }
    out
}

/// 交叉轴段覆盖（junction cap/junction 分类单源）。
enum OtherCoverage<'a> {
    /// 交叉轴 raw 段（行轴分类输入）。
    Raw(&'a [(usize, Vec<FinalSeg>)]),
    /// 交叉轴 FINAL 段（列轴分类输入）。
    Final(&'a [(usize, Vec<FinalSeg>)]),
}

impl OtherCoverage<'_> {
    /// 交叉轴 gap `cg` 上是否存在段覆盖（覆盖 current gap 带在该轴上的区间
    /// [band_lo, band_hi]——即有交叉轴装饰段横穿本 junction）。
    fn covers(&self, cg: usize, band_lo: f32, band_hi: f32) -> bool {
        let list = match self {
            OtherCoverage::Raw(l) | OtherCoverage::Final(l) => l,
        };
        list.iter()
            .find(|(g, _)| g == &cg)
            .is_some_and(|(_, segs)| segs.iter().any(|&(s0, s1)| s0 < band_hi - EPS && s1 > band_lo + EPS))
    }
}

/// §3.3/§3.4 后处理：端点分类 → inset/overlap-join 偏移 → visibility 裁剪。
/// `row_axis` = 行条（段沿 x、带 y）；`cross_widths` = 交叉轴逐 gap rule 宽
///（overlap-join junction 端点外扩取交叉 gap 自身宽度，R5601 per-gap）。
#[allow(clippy::too_many_arguments)]
fn finalize_axis(
    axis: &AxisTracks,
    cross: &AxisTracks,
    geo: &GridGapGeometry,
    raw: &[(usize, Vec<FinalSeg>)],
    other: OtherCoverage<'_>,
    visibility: values::RuleVisibilityItemsValue,
    style: &ComputedStyle,
    row_axis: bool,
    cross_widths: &[f32],
) -> Vec<(usize, Vec<FinalSeg>)> {
    let font_size_px = match style.font_size {
        values::LengthValue::Px(s) => s as f32,
        _ => 16.0,
    };
    // 四槽 inset 值解析（% = crossing gap width；overlap-join junction 端点 =
    // 外扩半 crossing gap + 半 crossing rule width——外扩即负 inset 方向，
    // cap 端点处规范定义按 0 处理）。
    let resolve_slot =
        |slot: &values::RuleInsetComponent, crossing: f32, join_extend: bool, cross_rule_w: f32| -> f32 {
            match slot {
                values::RuleInsetComponent::OverlapJoin => {
                    if join_extend {
                        -(crossing / 2.0 + cross_rule_w / 2.0)
                    } else {
                        0.0
                    }
                }
                values::RuleInsetComponent::Length(l) => match l {
                    values::LengthValue::Px(v) => *v as f32,
                    values::LengthValue::Percentage(p) => ((*p / 100.0) * f64::from(crossing)) as f32,
                    other => zero_style_system::computed::resolve_length(
                        other,
                        font_size_px as f64,
                        Some(crossing as f64),
                        Some(crossing as f64),
                    ) as f32,
                },
            }
        };

    let cross_endpoints = endpoints_of(cross);
    let mut out = Vec::new();
    for (g, segs) in raw {
        let (band_lo, band_hi) = axis.gap_band(*g);
        let mut fin = Vec::new();
        for &(lo, hi) in segs {
            // §3.4 visibility（§visibility-items）：段按两侧邻域 item 的段轴
            // 投影**细分**（非整段粗判——079 实证：donut 空腔侧 row4 单 item
            // 邻域须逐子段裁决），逐子段按 Between=a&&b / Around=a||b 保留。
            let pieces: Vec<(f32, f32)> = if matches!(
                visibility,
                values::RuleVisibilityItemsValue::Around | values::RuleVisibilityItemsValue::Between
            ) {
                let (proj_a, proj_b) = side_projections(geo, *g, row_axis);
                subdivide_by_visibility(lo, hi, &proj_a, &proj_b, visibility)
            } else {
                vec![(lo, hi)]
            };
            for &(plo, phi) in &pieces {
                // 端点定位回端点表（assembly 保序：raw 段端点即端点表项坐标；
                // visibility 子段端点在 item 贴轨排布时与轨缘/gap 带端点重合，
                // 错位投影（margin）不在表上 → None → 无 inset）。
                let start_at = endpoints_find(&cross_endpoints, plo);
                let end_at = endpoints_find(&cross_endpoints, phi);
                let mut nlo = plo;
                let mut nhi = phi;
                for (ep, is_start) in [(start_at, true), (end_at, false)] {
                    let Some(ep) = ep else { continue };
                    // bounds 端点 = cap（crossing gap width 0）；junction 端点 =
                    // crossing gap width 带尺寸，junction/cap 分类 = 交叉轴段横穿
                    // 本 gap 带（§3.3 分类按「其他 gap decoration 段在场」）。
                    let (crossing, is_junction) = match ep.cross_gap {
                        Some(r) => {
                            let (clo, chi) = cross.gap_band(r);
                            (chi - clo, other.covers(r, band_lo, band_hi))
                        }
                        None => (0.0, false),
                    };
                    let slot_val = inline_slot(style, row_axis, is_junction, is_start);
                    let cross_rule_w = match ep.cross_gap {
                        Some(r) => cross_widths.get(r).copied().unwrap_or(0.0),
                        None => 0.0,
                    };
                    let v = resolve_slot(slot_val, crossing, is_junction, cross_rule_w);
                    if is_start {
                        nlo += v;
                    } else {
                        nhi -= v;
                    }
                }
                if nhi - nlo <= EPS {
                    continue;
                }
                fin.push((nlo, nhi));
            }
        }
        if !fin.is_empty() {
            out.push((*g, fin));
        }
    }
    out
}

/// 端点表快照（finalize 分类用——与 assemble 同构构建）。
fn endpoints_of(cross: &AxisTracks) -> Vec<GapEndpoint> {
    let mut endpoints = vec![GapEndpoint {
        pos: 0.0,
        cross_gap: None,
    }];
    for r in 0..cross.gaps() {
        endpoints.push(GapEndpoint {
            pos: cross.gap_band(r).0,
            cross_gap: Some(r),
        });
        endpoints.push(GapEndpoint {
            pos: cross.gap_band(r).1,
            cross_gap: Some(r),
        });
    }
    endpoints.push(GapEndpoint {
        pos: cross.extent(),
        cross_gap: None,
    });
    endpoints
}

/// 坐标 → 端点表项（bounds 端点 None cross_gap 时返回 None 之外恒有解；
/// raw 段端点坐标即表项坐标）。
fn endpoints_find(endpoints: &[GapEndpoint], pos: f32) -> Option<&GapEndpoint> {
    endpoints.iter().find(|ep| (ep.pos - pos).abs() <= EPS)
}

/// inline 四槽读取（`row_axis` 选行/列族；`junction` 选 junction/cap；
/// `start` 选 start/end）。
fn inline_slot(style: &ComputedStyle, row_axis: bool, junction: bool, start: bool) -> &values::RuleInsetComponent {
    match (row_axis, junction, start) {
        (false, false, true) => &style.column_rule_inset_cap_start,
        (false, false, false) => &style.column_rule_inset_cap_end,
        (false, true, true) => &style.column_rule_inset_junction_start,
        (false, true, false) => &style.column_rule_inset_junction_end,
        (true, false, true) => &style.row_rule_inset_cap_start,
        (true, false, false) => &style.row_rule_inset_cap_end,
        (true, true, true) => &style.row_rule_inset_junction_start,
        (true, true, false) => &style.row_rule_inset_junction_end,
    }
}

/// §3.4 邻域投影：gap g 两侧轨（t=g / g+1）item 的段轴投影区间（raw 几何）。
/// `row_axis`=行条（段沿 x、两侧=行轨）。
fn side_projections(geo: &GridGapGeometry, g: usize, row_axis: bool) -> (Vec<(f32, f32)>, Vec<(f32, f32)>) {
    let mut proj_a = Vec::new();
    let mut proj_b = Vec::new();
    for it in &geo.items {
        let (x0, x1, y0, y1) = item_rect(geo, it);
        if covers_track(it, g, row_axis) {
            proj_a.push(if row_axis { (x0, x1) } else { (y0, y1) });
        }
        if covers_track(it, g + 1, row_axis) {
            proj_b.push(if row_axis { (x0, x1) } else { (y0, y1) });
        }
    }
    (proj_a, proj_b)
}

/// §3.4 细分：段 [lo, hi] 按两侧投影切换点切子段，逐子段邻域裁决
///（Between=a&&b / Around=a||b）。子段端点 = item 边缘（贴轨排布时与轨缘/
/// gap 带端点重合，finalize 的端点表分类可命中）。
fn subdivide_by_visibility(
    lo: f32,
    hi: f32,
    proj_a: &[(f32, f32)],
    proj_b: &[(f32, f32)],
    visibility: values::RuleVisibilityItemsValue,
) -> Vec<(f32, f32)> {
    let mut cuts = vec![lo, hi];
    for &(p0, p1) in proj_a.iter().chain(proj_b.iter()) {
        if p0 > lo + EPS && p0 < hi - EPS {
            cuts.push(p0);
        }
        if p1 > lo + EPS && p1 < hi - EPS {
            cuts.push(p1);
        }
    }
    cuts.sort_by(f32::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() <= EPS);
    let mut out = Vec::new();
    for pair in cuts.windows(2) {
        let (s0, s1) = (pair[0], pair[1]);
        if s1 - s0 <= EPS {
            continue;
        }
        let occ = |projs: &[(f32, f32)]| projs.iter().any(|&(p0, p1)| p0 < s1 - EPS && p1 > s0 + EPS);
        let (a, b) = (occ(proj_a), occ(proj_b));
        let keep = match visibility {
            values::RuleVisibilityItemsValue::Between => a && b,
            _ => a || b,
        };
        if keep {
            out.push((s0, s1));
        }
    }
    out
}
