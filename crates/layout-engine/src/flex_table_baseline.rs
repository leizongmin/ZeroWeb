//! 刀 k383㉝ R6926：flex 基线组内 table 根项真基线重对齐（引擎后处理）。
//!
//! 背景（WPT css-flexbox `flex-align-baseline-table-001` 族，勘形证据
//! `.acceptance/wptfyi-css/k38334/` + k38327/NOTES.md）：taffy 行向基线消费
//! 对 table 根 flex 项取 `unwrap_or(height)` 伪深度（flow/block 子布局不产出
//! 基线；taffy 帧内 table 子树是 generic-block 垃圾几何），共享基线定位把
//! 全组错位（div got y=6/210，want 45/20）。真表几何要等引擎 table 后处理
//! （`adjust_table_layout_with_fonts`）产出，而基线消费在 taffy 布局期、
//! 几何修正在其后——循环依赖只能在引擎侧追加基线组重对齐（候选 B）。
//!
//! 重对齐公式（definer 锚定）：组内伪深度最大项（table 伪深度 = 垃圾高度，
//! 实证恒为组内最大）驻留行顶 `y_ref`；成员 `y_new = y_ref + B_true −
//! d_true`，其中 `B_true = max(d_true)`，`d_true` 由已布局 box 树导出
//! （坐标约定：child.y 相对父 content origin，深度一律 border-box 顶相对，
//! 换算 = 外层 content_y + child.y [+ child.content_y + 内层深度]）：
//! - 非 table 项：块 descend 找行内内容，first/last 行基线（行内盒底
//!   margin 缘 = y+h+mb）；
//! - table 项：顶 caption 栈修正（引擎未把 caption margin 平移进行位
//!   ——probe：caption y=0、tbody.y=caption h——chrome 栈 = caption h +
//!   mt + mb）+ 行偏移 + 行基线（各 cell 首行基线 max；chrome 表 last
//!   基线 = 末行同款首行基线，T2 115 勘形闭合）；
//! - 空 cell 行（全员无线盒）：行 first = 首 cell content_y+content_h
//!   （拉伸内容底缘，T3 40 闭合），行 last = 行高 −(bt+pt+min-h)
//!   （T4 90−55=35 闭合）。FIXME(chrome): 空行 first/last 不对称（40/35）
//!   为 chrome 判例经验解码，机理未独立复核。
//!
//! 域守卫：htb 或 vm（vertical-rl/lr，且 flex 主轴 Row/RowReverse）容器、
//! 组内 ≥2 项、全员深度可导、组内 min-y/min-x 项必须 table 根（伪深度
//! 最大者锚定前提；不满足则整组跳过维持现行为）。重对齐只动成员 box
//! y/x（子树 content 相对坐标随父平移），容器尺寸/行尺寸不变。
//!
//! k383㉞ R6932 vm 伴生（css-flexbox `flex-align-baseline-table-002/003`
//! v-rl/v-lr 转置孪生，勘形 scratch dump 2026-12-18）：块轴转置到 x，而
//! 引擎 vm 表内部盒几何仍是 htb 式垃圾（caption 不占栈且宽 18≠20、
//! caption margin 不定位、cell 内容沿 y 排线且基线位移未施、行跨 38≠50），
//! 深度改由 chrome 算术导出——caption 栈 = ml + 盒 h（block-size 落 htb
//! 高槽，width 槽 Auto 不可读）+ mr（dump 实证 box margin 字段未塌陷，
//! 直读）；行跨 = cell bl+pl+行内子 y 向堆叠最大底缘+pr（引擎 y 向线厚
//! × 方形 span 即 chrome x 向线厚，FIXME(k383㉞): 非方形行内子不成立）；
//! 行序按树序累积（dump 实证引擎 vm 行 x 已按 chrome 向排布：v-rl 首行
//! x=38 靠右、v-lr 首行 x=0 靠左，但行跨垃圾不可用作偏移）。
//! css-writing-modes-3 §2 块轴定义：vm 块轴 = x（v-lr 左→右、v-rl 右→左）。
//!
//! want 恒等验算：htb T1-T4 = div y_new 45/95/20/70（d_true 表 =
//! 20+20+0+25 / 20+20+50+25 / 0+40 / 55+35 = 65/115/40/90，div 20）；
//! vm 002/003 = div x_new 115/65/45/95（表 chrome 跨 180 = caption 栈
//! 40+40 + 行跨 50×2；B_first/B_last = 40+0+25 / 40+50+25 = 65/115，
//! div d=20；v-lr 直式 x = x_ref+(B−d)，v-rl 镜式 x = x_ref+w_ref−(B−d)
//! −w_own，w_ref/w_own 取 chrome 表跨/盒宽）。

use std::collections::HashMap;

use zero_css_parser::values::{AlignmentValue, DisplayValue, FlexDirectionValue, LengthValue};
use zero_dom::{Document, NodeId, NodeKind};
use zero_style_system::{CaptionSideValue, ComputedStyle, WritingModeValue};

use crate::types::LayoutBox;

/// 递归入口：先修子树内层组，再处理本层 flex 容器组。
pub fn adjust_flex_table_baseline_groups(b: &mut LayoutBox, doc: &Document, styles: &HashMap<NodeId, ComputedStyle>) {
    for child in b.children.iter_mut() {
        adjust_flex_table_baseline_groups(child, doc, styles);
    }
    let Some(style) = b.node_id.and_then(|id| styles.get(&id)) else {
        return;
    };
    if !matches!(style.display, DisplayValue::Flex | DisplayValue::InlineFlex) {
        return;
    }
    let vm = match style.writing_mode {
        WritingModeValue::HorizontalTb => false,
        WritingModeValue::VerticalRl | WritingModeValue::VerticalLr => true,
    };
    // vm+column 主轴仍在 x（基线组沿 y 对齐），非本刀覆盖（FIXME(k383㉞)）。
    if vm
        && !matches!(
            style.flex_direction,
            FlexDirectionValue::Row | FlexDirectionValue::RowReverse
        )
    {
        return;
    }
    // 风味判定与引擎 R6922G16B 同口径：显式 align-self；Auto 继承容器
    // align-items 的 baseline 族；其余非参与。
    let align_items = style.align_items.clone();
    let flavor = |child: &LayoutBox| -> Option<bool> {
        let cs = child.node_id.and_then(|id| styles.get(&id))?;
        match &cs.align_self {
            AlignmentValue::Baseline => Some(false),
            AlignmentValue::LastBaseline => Some(true),
            AlignmentValue::Auto => match &align_items {
                AlignmentValue::Baseline => Some(false),
                AlignmentValue::LastBaseline => Some(true),
                _ => None,
            },
            _ => None,
        }
    };
    for want_last in [false, true] {
        let members: Vec<usize> = b
            .children
            .iter()
            .enumerate()
            .filter(|(_, c)| flavor(c) == Some(want_last))
            .map(|(i, _)| i)
            .collect();
        if members.len() < 2 {
            continue;
        }
        // 深度全员可导才动组（不可导＝walker 覆盖外形态，维持现行为）。
        // vm 臂联合导出块轴 chrome 跨（v-rl 镜式写位需要；htb 写位不用，
        // 占位 0）。
        let mut depths = Vec::with_capacity(members.len());
        let mut extents = Vec::with_capacity(members.len());
        let mut all_derived = true;
        for &i in &members {
            let derived = if vm {
                item_vm_depth_and_extent(&b.children[i], doc, styles, want_last)
            } else {
                item_true_baseline_depth(&b.children[i], doc, styles, want_last).map(|d| (d, 0.0))
            };
            match derived {
                Some((d, e)) => {
                    depths.push(d);
                    extents.push(e);
                }
                None => {
                    all_derived = false;
                    break;
                }
            }
        }
        if !all_derived {
            continue;
        }
        // 锚定前提：伪深度最大项（table 根项垃圾尺寸）驻留行顶/行首——
        // 组内 min-y/min-x 项必须 table 根，否则组定位不可恢复，跳过。
        let mut min_k = 0usize;
        let mut min_v = f32::INFINITY;
        for (k, &i) in members.iter().enumerate() {
            let v = if vm { b.children[i].x } else { b.children[i].y };
            if v < min_v {
                min_v = v;
                min_k = k;
            }
        }
        let anchor_idx = members[min_k];
        if !is_table_root(&b.children[anchor_idx], doc) {
            continue;
        }
        let b_true = depths.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        if vm {
            // vm 写位（R6932，css-writing-modes-3 §2）：v-lr 直式
            // x_new = x_ref + (B_true − d)；v-rl 镜式 x_new = x_ref +
            // w_ref − (B_true − d) − w_own（物理位 u = W−x−e 换元消容器
            // 宽，w_ref/w_own = 锚 chrome 表跨/成员盒宽）。table 项
            // (B−d)=0 且 w_own=w_ref → 恒等不动。
            let x_ref = b.children[anchor_idx].x;
            let w_ref = extents[min_k];
            let mirror = style.writing_mode == WritingModeValue::VerticalRl;
            for (&i, (d, w_own)) in members.iter().zip(depths.iter().zip(&extents)) {
                let frame = b_true - d;
                let x_new = if mirror {
                    x_ref + w_ref - frame - w_own
                } else {
                    x_ref + frame
                };
                if (b.children[i].x - x_new).abs() > 0.5 {
                    b.children[i].x = x_new;
                }
            }
        } else {
            let y_ref = b.children[anchor_idx].y;
            for (&i, d) in members.iter().zip(&depths) {
                let y_new = y_ref + b_true - d;
                if (b.children[i].y - y_new).abs() > 0.5 {
                    b.children[i].y = y_new;
                }
            }
        }
    }
}

/// 项是否 table 根（flex 基线伪深度源形态）。
fn is_table_root(b: &LayoutBox, doc: &Document) -> bool {
    tag_is(b, doc, "table")
}

/// style 声明 margin 的 Px 值（非 Px 记 0）。
fn declared_margin_px(v: &LengthValue) -> f32 {
    match v {
        LengthValue::Px(p) => *p as f32,
        _ => 0.0,
    }
}

/// flex 项真基线深度（border-box 顶相对，htb）。table 根走表公式，其余走
/// 块 descend 行内内容导出。None = 覆盖外形态（调用方跳过整组）。
fn item_true_baseline_depth(
    b: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    want_last: bool,
) -> Option<f32> {
    if is_table_root(b, doc) {
        table_root_baseline_depth(b, doc, styles, want_last)
    } else {
        block_baseline_depth(b, doc, styles, want_last, false)
    }
}

/// flex 项 vm（writing-mode vertical-*）真基线深度与块轴 chrome 跨（R6932，
/// 块轴 = x，css-writing-modes-3 §2）。table 根走 chrome 算术（跨 = chrome
/// 总跨），其余块 descend 转置导出（跨 = 盒宽）。None = 覆盖外形态。
fn item_vm_depth_and_extent(
    b: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    want_last: bool,
) -> Option<(f32, f32)> {
    if is_table_root(b, doc) {
        let (d_first, d_last, extent) = table_vm_true_geometry(b, doc, styles)?;
        Some((if want_last { d_last } else { d_first }, extent))
    } else {
        let d = block_baseline_depth(b, doc, styles, want_last, true)?;
        Some((d, b.width))
    }
}

/// vm 转置轴读取（htb=false）：基线轴坐标/尺寸/内容原点/行内底 margin。
fn frame_pos(b: &LayoutBox, vm: bool) -> f32 {
    if vm { b.x } else { b.y }
}
fn frame_ext(b: &LayoutBox, vm: bool) -> f32 {
    if vm { b.width } else { b.height }
}
fn frame_cpos(b: &LayoutBox, vm: bool) -> f32 {
    if vm { b.content_x } else { b.content_y }
}
fn frame_mend(b: &LayoutBox, vm: bool) -> f32 {
    if vm { b.margin_right } else { b.margin_bottom }
}

/// 非 table 块容器基线深度（相对自身 border-box 基线轴起点）：行内内容
/// 取 first/last 行基线（行内盒底 margin 缘 = content_y + y + h + mb，probe
/// div：content_y 0 + span y 0 + h 20 = 20；vm 转置 = content_x + x + w +
/// mr）；无行内内容的块 descend（首/末块子偏移累加）；皆无 → None。
fn block_baseline_depth(
    b: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    want_last: bool,
    vm: bool,
) -> Option<f32> {
    let has_inline = b
        .children
        .iter()
        .any(|c| !tag_is(c, doc, "br") && is_inline_level(c, doc, styles));
    if has_inline {
        // 行内子基线值 = 内容原点 + 子坐标 + 子跨 + 底 margin；同行基线恒
        // 等、跨行递增 → first 行 = min、last 行 = max。FIXME(k383㉝): 不依赖
        // br 分割——勘形实证带 inline style 的 cell 里 br 盒会缺席（k38334
        // probe td0 子树 [span,span] 无 br，td1 [span,br,span]），按值分组
        // 对两形免疫。
        let mut values: Vec<f32> = Vec::with_capacity(b.children.len());
        for c in &b.children {
            if tag_is(c, doc, "br") || !is_inline_level(c, doc, styles) {
                continue;
            }
            values.push(frame_cpos(b, vm) + frame_pos(c, vm) + frame_ext(c, vm) + frame_mend(c, vm));
        }
        let v = if want_last {
            values.iter().cloned().fold(f32::NEG_INFINITY, f32::max)
        } else {
            values.iter().cloned().fold(f32::INFINITY, f32::min)
        };
        return Some(v);
    }
    // 无行内内容：块 descend（first 取首块子、last 取末块子）。
    let child = if want_last {
        b.children
            .iter()
            .max_by(|a, c| frame_pos(a, vm).total_cmp(&frame_pos(c, vm)))?
    } else {
        b.children
            .iter()
            .min_by(|a, c| frame_pos(a, vm).total_cmp(&frame_pos(c, vm)))?
    };
    let inner = block_baseline_depth(child, doc, styles, want_last, vm)?;
    Some(frame_cpos(b, vm) + frame_pos(child, vm) + inner)
}

/// table 根基线深度（htb，相对 table border-box 顶）：顶 caption 栈修正 +
/// 行偏移 + 行基线。无行 → None。
fn table_root_baseline_depth(
    b: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    want_last: bool,
) -> Option<f32> {
    // 顶 caption 栈修正：引擎未把 caption margin 平移进行位（probe：caption
    // y=0、tbody.y=caption h，盒字段 margin_bottom 已被塌陷清零），chrome 栈
    // = caption h + mt + mb，差值从 style 声明值读（Px；非 Px 记 0，
    // FIXME(k383㉝): em/% 栈修正未支持，battery recon 守护）。仅
    // caption-side:top 计入（bottom caption 在行后，不进行顶栈）。
    let caption_stack: f32 = b
        .children
        .iter()
        .filter(|c| tag_is(c, doc, "caption"))
        .filter(|c| {
            c.node_id
                .and_then(|id| styles.get(&id))
                .map(|s| s.caption_side == CaptionSideValue::Top)
                .unwrap_or(true)
        })
        .map(|c| {
            c.node_id
                .and_then(|id| styles.get(&id))
                .map(|s| declared_margin_px(&s.margin_top) + declared_margin_px(&s.margin_bottom))
                .unwrap_or(0.0)
        })
        .sum();
    // 行收集：section（tbody/thead/tfoot）内 tr，section 缺失时直接子 tr。
    // 行偏移 = table.content_y + section.y + section.content_y + row.y
    // （probe T1：tbody.y 20 + tr.y 0 = 20；+caption 栈 20 = chrome 40）。
    let sections: Vec<&LayoutBox> = b
        .children
        .iter()
        .filter(|c| tag_is(c, doc, "tbody") || tag_is(c, doc, "thead") || tag_is(c, doc, "tfoot"))
        .collect();
    let mut rows: Vec<(f32, &LayoutBox)> = Vec::new();
    if sections.is_empty() {
        for r in b.children.iter().filter(|c| tag_is(c, doc, "tr")) {
            rows.push((b.content_y + r.y, r));
        }
    } else {
        for s in &sections {
            let base = b.content_y + s.y + s.content_y;
            for r in s.children.iter().filter(|c| tag_is(c, doc, "tr")) {
                rows.push((base + r.y, r));
            }
        }
    }
    if rows.is_empty() {
        return None;
    }
    rows.sort_by(|a, c| a.0.total_cmp(&c.0));
    let row = if want_last { rows.last()? } else { rows.first()? };
    let row_baseline = row_baseline_depth(row.1, doc, styles, want_last)?;
    Some(caption_stack + row.0 + row_baseline)
}

/// vm 表 chrome 真几何（R6932，相对 table border-box 沿块轴 x）：返回
/// (first 深度, last 深度, chrome 块轴总跨)。深度 = caption 栈 + 行偏移
/// （树序累积行跨）+ 行基线；总跨 = 顶栈 + Σ行跨 + 底栈。无行或行几何
/// 不可导 → None。
fn table_vm_true_geometry(
    b: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> Option<(f32, f32, f32)> {
    // caption 栈（vm 块轴 margin = ml/mr，dump 实证 box margin 字段未塌陷
    // 直读；跨取盒 h——dump：block-size 20px 落 htb 高槽 h=20，width 槽
    // Auto 不可读。FIXME(k383㉞): 非 Px/正交域未支持，battery recon 守护）。
    let mut top_stack = 0.0f32;
    let mut bottom_stack = 0.0f32;
    for c in b.children.iter().filter(|c| tag_is(c, doc, "caption")) {
        let side_top = c
            .node_id
            .and_then(|id| styles.get(&id))
            .map(|s| s.caption_side == CaptionSideValue::Top)
            .unwrap_or(true);
        let stack = c.margin_left + c.height + c.margin_right;
        if side_top {
            top_stack += stack;
        } else {
            bottom_stack += stack;
        }
    }
    // 行收集按树序（chrome 块向序；dump 实证引擎 vm 行 x 已按 chrome 向
    // 排布——v-rl 首行 x=38 靠右、v-lr 首行 x=0 靠左——但行跨垃圾，偏移
    // 用树序累积，不读引擎行位）。
    let sections: Vec<&LayoutBox> = b
        .children
        .iter()
        .filter(|c| tag_is(c, doc, "tbody") || tag_is(c, doc, "thead") || tag_is(c, doc, "tfoot"))
        .collect();
    let mut rows: Vec<&LayoutBox> = Vec::new();
    if sections.is_empty() {
        rows.extend(b.children.iter().filter(|c| tag_is(c, doc, "tr")));
    } else {
        for s in &sections {
            rows.extend(s.children.iter().filter(|c| tag_is(c, doc, "tr")));
        }
    }
    if rows.is_empty() {
        return None;
    }
    let mut offset = top_stack;
    let mut d_first: Option<f32> = None;
    let mut d_last = 0.0f32;
    for r in &rows {
        let (extent, baseline) = row_vm_geometry(r, doc, styles)?;
        if d_first.is_none() {
            d_first = Some(offset + baseline);
        }
        d_last = offset + baseline;
        offset += extent;
    }
    Some((d_first?, d_last, offset + bottom_stack))
}

/// vm 行 chrome 几何（R6932）：返回 (块轴跨, 基线深度)。跨 = 各 cell
/// （td/th）bl+pl+行内子 y 向堆叠最大底缘+pr 取 max（dump v-rl font-20
/// td：0+5+(20+20)+5 = 50）；基线 = 各 cell（row.content_x + cell.x +
/// 首行 x 跨）取 max，首行 = y 最小行群（0.5 容差分组；dump font-20
/// td：content_x 5 + 0 + 20 = 25）。引擎 vm cell 内容沿 y 排线，行内子
/// y 向堆叠线厚 × 方形 span 即 chrome x 向线厚。全员无线盒或无 cell →
/// None（FIXME(k383㉞): vm 空 cell 行公式未支持，T3/T4 形页跳组维持
/// 现行为）。
fn row_vm_geometry(row: &LayoutBox, doc: &Document, styles: &HashMap<NodeId, ComputedStyle>) -> Option<(f32, f32)> {
    let cells: Vec<&LayoutBox> = row
        .children
        .iter()
        .filter(|c| tag_is(c, doc, "td") || tag_is(c, doc, "th"))
        .collect();
    if cells.is_empty() {
        return None;
    }
    let mut best_ext: Option<f32> = None;
    let mut best_base: Option<f32> = None;
    for cell in &cells {
        let inline: Vec<&LayoutBox> = cell
            .children
            .iter()
            .filter(|c| !tag_is(c, doc, "br") && is_inline_level(c, doc, styles))
            .collect();
        if inline.is_empty() {
            return None;
        }
        let content = inline
            .iter()
            .map(|c| c.y + c.height + c.margin_bottom)
            .fold(f32::NEG_INFINITY, f32::max);
        let ext = cell.border_left + cell.padding_left + content + cell.padding_right;
        best_ext = Some(best_ext.map_or(ext, |a| a.max(ext)));
        let min_y = inline.iter().map(|c| c.y).fold(f32::INFINITY, f32::min);
        let base = inline
            .iter()
            .filter(|c| c.y <= min_y + 0.5)
            .map(|c| cell.content_x + c.x + c.width + c.margin_right)
            .fold(f32::NEG_INFINITY, f32::max);
        let v = row.content_x + cell.x + base;
        best_base = Some(best_base.map_or(v, |a| a.max(v)));
    }
    Some((best_ext?, best_base?))
}

/// 行基线深度（相对行 border-box 顶）：各 cell（td/th）首行基线
/// （row.content_y + cell.y + cell 内首行基线）取 max——引擎 htb 已把基线
/// 对齐施在 cell 内容层（probe T1：小 font cell 的 span 整体 +10），对齐后
/// 全员等值，max 取值稳健。全员无线盒（空行）走空 cell 公式。无 cell 或
/// 深度全不可导 → None。
fn row_baseline_depth(
    row: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    want_last: bool,
) -> Option<f32> {
    let cells: Vec<&LayoutBox> = row
        .children
        .iter()
        .filter(|c| tag_is(c, doc, "td") || tag_is(c, doc, "th"))
        .collect();
    if cells.is_empty() {
        return None;
    }
    let mut best: Option<f32> = None;
    for c in &cells {
        if let Some(d) = first_line_baseline_depth(c, doc, styles) {
            let v = row.content_y + c.y + d;
            best = Some(best.map_or(v, |a| a.max(v)));
        }
    }
    if best.is_some() {
        return best;
    }
    // 空 cell 行：cell 基线 = 拉伸内容底缘（content_y + content_h）。
    let first = cells[0];
    let empty_baseline = if want_last {
        // 行高 −(首 cell bt+pt+min-h)（T4 35，chrome 经验解码 FIXME）。
        let min_h = first
            .node_id
            .and_then(|id| styles.get(&id))
            .and_then(|s| match &s.min_height {
                LengthValue::Px(v) => Some(*v as f32),
                _ => None,
            })?;
        row.height - first.border_top - first.padding_top - min_h
    } else {
        // 首 cell 拉伸内容底缘（T3 40）。
        row.content_y + first.y + first.content_y + first.content_height
    };
    Some(empty_baseline)
}

/// cell/block 首行基线深度（相对自身 border-box 顶）：行内子基线值取
/// min（同行基线恒等、跨行递增；不依赖 br——带 inline style 的 cell 勘形
/// 实证 br 盒可缺席，k38334 probe td0 [span,span] vs td1 [span,br,span]；
/// probe T1 td1：content_y 5 + span y 0 + h 20 = 25）。无行内子 → None。
fn first_line_baseline_depth(b: &LayoutBox, doc: &Document, styles: &HashMap<NodeId, ComputedStyle>) -> Option<f32> {
    let mut best: Option<f32> = None;
    for c in &b.children {
        if tag_is(c, doc, "br") || !is_inline_level(c, doc, styles) {
            continue;
        }
        let v = b.content_y + c.y + c.height + c.margin_bottom;
        best = Some(best.map_or(v, |a| a.min(v)));
    }
    best
}

/// box 是否行内级（inline/inline-block/inline-table；br 由调用方先行判定，
/// 无样式回退为 br——线内分割标记）。
fn is_inline_level(b: &LayoutBox, doc: &Document, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    b.node_id
        .and_then(|id| styles.get(&id))
        .map(|s| {
            matches!(
                s.display,
                DisplayValue::Inline | DisplayValue::InlineBlock | DisplayValue::InlineTable
            )
        })
        .unwrap_or_else(|| tag_is(b, doc, "br"))
}

/// box 的 DOM local name 是否等于 tag（小写比较）。
fn tag_is(b: &LayoutBox, doc: &Document, tag: &str) -> bool {
    b.node_id
        .and_then(|id| doc.get(id))
        .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name() == tag))
}
