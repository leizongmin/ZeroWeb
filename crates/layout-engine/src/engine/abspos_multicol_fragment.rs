//! R6943（css-multicol-1 §abspos-position × css-break-3 §fragmentation ×
//! css-position-3 §def-cb）：multicol 域行内 CB（block-in-inline 拆分宿主）内
//! absolute 盒的静态位/inset 落位＋内容块级行跨列碎片化。
//!
//! 缺口链（css-multicol abspos-in-inline-containing-block-fragmentation 勘形，
//! `.acceptance/wptfyi-css/k38344/` JS 探针真值）：abs 盒（CB＝行内相对 span）
//! 恒落 taffy 原点 (0,0)——R5166 锚 walk 消费的是 span 嵌套 IFC 局部锚
//!（container=span、帧在借宿主块片段处归零），y=0 非流位；R5139 列流映射对
//! CB 在容器内的盒明确跳过（`remap_skips_absolute_inside_positioned_ancestor`）；
//! 内容行对列边界无感知（列分配只走 multicol 直接子）。页期望：withInsets
//! （top:0 left:0）abs 盒落 CB 首片段 content-area 顶（行顶＋half-leading，
//! 65）；withoutInsets（全 auto）落行内流末行底（块级静态位＝行底，90）；
//! 两种形的内容行都按起点所在列余量贪心断列（break 后行 x 相对平移＋pitch，
//! 保留 abs 盒自身偏移——chromium frag 断言语义）。
//!
//! 本 pass 在 R109_BACKFILL（行内片段盒高度回填＝行盒和）之后运行，全部
//! 几何树内推导。行几何：multicol 盒自身 inline_layout 不落存储（R900
//! inline-only 门被块片段子排除、compute_final multicol 早退，勘形 DEBUG
//! 实证 R109 Inline 片段盒不入树）——按 R900/remeasure_multicol_text_blocks
//! 同式以列宽重测 IFC 取行盒（纯测量无存储）：
//! ①**静态位臂**（top/bottom 全 auto）：y = 末行盒底（块级静态位＝行底）。
//! ②**inset 臂**（top Px、bottom auto、CB 无框、CB display:inline）：y =
//!   锚行（末行）y＋half-leading＋top；half-leading＝(行盒高−CB 继承字号)/2
//!   （css-position-3 行内 CB padding box＝首片段 content area；引擎 strut
//!   模型 content 高＝fs）。真字体 metrics/非末行 CB 形态 FIXME 挂账。
//! ③**内容分片臂**：abs 盒无框且内容为纯块级静态子序列时，按盒最终 y 所在
//!   列余量贪心分片——越界行 y 改写到列顶（下一列）、x 相对平移＋pitch；
//!   未越界行不动。主位直写：rect/hit-test 链与 positioned flush 绘制
//!   （R5151）均按主位消费，无需 cso/painter 介入。
//!
//! 域边界（挂账）：balance 模式／起点越首列／单列／行内混合内容断裂／abs 本体
//! 装饰跨列延续／bottom Px 方程／列 3+ 溢出／断列顶 margin 截断／CB 有框／
//! abs 盒子树嵌套 OOF（不再下降，R6942 同款）。静态位臂/inset 臂均要求 CB
//! 在容器子树内（列碎片化前提）；块容器直级 abs（R5139/R3930/R4017 域）由
//! CB display:inline 门排除。
//!
//! kill-switch `ZW_R6943_ABS_FRAG=0` 回退。

use std::collections::HashMap;

use zero_css_parser::values::{DisplayValue, LengthValue, PositionValue};
use zero_dom::{Document, NodeId};
use zero_style_system::ComputedStyle;

use crate::inline_finalization::{
    InlineFontContext, configure_inline_fonts, resolve_balance_for_ifc, resolve_break_at_newline_for_ifc_measure,
    resolve_no_wrap_for_ifc_measure, resolve_preserve_for_ifc_measure,
};
use crate::types::LayoutBox;

/// R6943 入口：扫描全树 multicol 容器（非片段借旗盒），对域内行内 CB absolute
/// 盒执行落位与内容分片。两阶段（不可变勘形建 plan → 可变写回）。
pub(super) fn fragment_multicol_abs_content(
    root: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: InlineFontContext<'_>,
) {
    if std::env::var("ZW_R6943_ABS_FRAG").as_deref() == Ok("0") {
        return;
    }
    let mut plans: Vec<FragPlan> = Vec::new();
    plan_walk(root, doc, styles, inline_fonts, &mut plans);
    if plans.is_empty() {
        return;
    }
    let child_writes: crate::NodeIdMap<Vec<(NodeId, f32, f32)>> =
        plans.iter().map(|p| (p.target, p.children.clone())).collect();
    let target_dy: crate::NodeIdMap<f32> = plans.iter().map(|p| (p.target, p.dy)).collect();
    apply_walk(root, &target_dy, &child_writes);
}

/// 单个 absolute 目标的写回 plan。
struct FragPlan {
    /// abs 盒 node_id。
    target: NodeId,
    /// abs 盒 y 位移（父系 delta）。
    dy: f32,
    /// (内容子 node_id, x 增量, y 绝对新值)——仅断列移动的子。
    children: Vec<(NodeId, f32, f32)>,
}

fn plan_walk(
    box_node: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: InlineFontContext<'_>,
    plans: &mut Vec<FragPlan>,
) {
    let is_container = box_node.is_multicol && box_node.fragment_node_ids.is_none() && box_node.node_id.is_some();
    if is_container {
        plan_container(box_node, doc, styles, inline_fonts, plans);
    }
    for child in &box_node.children {
        plan_walk(child, doc, styles, inline_fonts, plans);
    }
}

fn plan_container(
    container: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: InlineFontContext<'_>,
    plans: &mut Vec<FragPlan>,
) {
    let Some(cid) = container.node_id else { return };
    let Some(style) = styles.get(&cid) else { return };
    // 列几何复用 multicol 解析（column-count/width/gap 同源）。
    let Some(info) = crate::multicol::compute_column_info(style, container.content_width) else {
        return;
    };
    // Slice 1 域：2+ 列、column-fill:auto（sequential fill 列高＝容器显式高）。
    if info.count < 2 || !info.sequential_fill || container.content_height <= 0.0 {
        return;
    }
    let col_h = container.content_height;
    let pitch = info.column_width + info.gap;
    if pitch <= 0.0 {
        return;
    }

    // 容器子树帧普查：frames = 盒 border-box 位（容器 content 帧系）。下行累计
    // 加父 content 原点到子 border-box 的间距（child.x/y 为父 content 相对）。
    let mut frames: crate::NodeIdMap<(f32, f32)> = crate::NodeIdMap::default();
    let mut borderless: crate::NodeIdMap<bool> = crate::NodeIdMap::default();
    {
        let mut stack: Vec<(&LayoutBox, f32, f32)> = vec![(container, 0.0, 0.0)];
        while let Some((b, ax, ay)) = stack.pop() {
            let bx = ax + b.border_left + b.padding_left;
            let by = ay + b.border_top + b.padding_top;
            if let Some(id) = b.node_id {
                frames.entry(id).or_insert((ax, ay));
                let boxless = b.border_top.abs() < 0.5
                    && b.border_bottom.abs() < 0.5
                    && b.border_left.abs() < 0.5
                    && b.border_right.abs() < 0.5
                    && b.padding_top.abs() < 0.5
                    && b.padding_bottom.abs() < 0.5
                    && b.padding_left.abs() < 0.5
                    && b.padding_right.abs() < 0.5;
                borderless.entry(id).or_insert(boxless);
            }
            for c in b.children.iter().rev() {
                stack.push((c, bx, by));
            }
        }
    }

    // 域内 OOF 目标（absolute 非 fixed；嵌套 multicol 子树不下降——由其自身
    // container 轮处理；OOF 子树不再下降）。
    let mut targets: Vec<NodeId> = Vec::new();
    {
        let mut stack: Vec<&LayoutBox> = vec![container];
        while let Some(b) = stack.pop() {
            if b.is_absolute && !b.is_fixed {
                if let Some(id) = b.node_id {
                    targets.push(id);
                }
                continue;
            }
            for c in &b.children {
                // 嵌套真 multicol 容器（非片段借旗盒）由自身 container 轮处理。
                if c.is_multicol && c.fragment_node_ids.is_none() && c.node_id != Some(cid) {
                    continue;
                }
                stack.push(c);
            }
        }
    }

    if targets.is_empty() {
        return;
    }

    // 行几何：列宽重测 IFC（R900 store_inline_multicol_columns /
    // remeasure_multicol_text_blocks 同式——multicol 盒自身 inline_layout 无
    // 存储，纯测量不落盘）。末行＝锚行近似（uniform-line 页形；非末行 CB
    // FIXME 挂账）。
    let mut inline_ctx = crate::inline::InlineFormattingContext::new(info.column_width)
        .with_no_wrap(resolve_no_wrap_for_ifc_measure(Some(style)))
        .with_preserve_whitespace(resolve_preserve_for_ifc_measure(Some(style)))
        .with_break_at_newline(resolve_break_at_newline_for_ifc_measure(Some(style)))
        .with_balance(resolve_balance_for_ifc(Some(style)));
    inline_ctx = configure_inline_fonts(inline_ctx, inline_fonts, false);
    inline_ctx.layout(doc, cid, styles);
    let anchor_line = inline_ctx.lines.last();
    let ifc_bottom = anchor_line.map(|l| l.y + l.height);

    for tid in targets {
        let Some(ts) = styles.get(&tid) else { continue };
        let Some(&(_, t_ay)) = frames.get(&tid) else {
            continue;
        };
        // CB：DOM 父链最近非 Static 祖先（fixed CB 域不入本 pass）。帧查找兼作
        // CB 在容器子树内的门（列碎片化前提）。
        let Some(cb_id) = containing_block_of(doc, tid, styles) else {
            continue;
        };
        let Some(&(_, _cb_ay)) = frames.get(&cb_id) else {
            continue;
        };
        let Some(cb_boxless) = borderless.get(&cb_id).copied() else {
            continue;
        };
        let cb_style = styles.get(&cb_id);
        let cb_inline = cb_style.is_some_and(|s| matches!(s.display, DisplayValue::Inline));
        let top_auto = matches!(ts.top, LengthValue::Auto);
        let bottom_auto = matches!(ts.bottom, LengthValue::Auto);

        // CB 继承字号（inset 臂 content-area 折算；引擎 strut 模型 content 高
        // ＝fs，见模块注释）。行高取锚行行盒高（multicol 语境 strut）——abs 盒
        // 自身 line-height 是其内容行高，非锚行 strut，不入推导。
        let cb_fs = cb_style.and_then(|s| match &s.font_size {
            LengthValue::Px(v) => Some(*v as f32),
            _ => None,
        });

        // ①②落位臂（仅 y；x 保持——页断言列判定吃 x+pitch 相对平移，abs 盒
        // x 偏移两形都不敏感）。
        let mut final_y = t_ay;
        let mut dy = 0.0_f32;
        if top_auto && bottom_auto {
            // 静态位臂：块级静态位＝行内流末行底（css-position-3 §static-position
            // block-in-inline）。仅行内 CB 形（块容器直级域 R5139/R3930/R4017）。
            if cb_inline && let Some(bottom) = ifc_bottom {
                dy = bottom - t_ay;
                final_y = bottom;
            }
        } else if let LengthValue::Px(top_px) = ts.top
            && bottom_auto
            && cb_inline
            && cb_boxless
            && let (Some(line), Some(cb_fs)) = (anchor_line, cb_fs)
        {
            // inset 臂：行内 CB padding box＝锚行 content area（行顶＝锚行 y，
            // half-leading＝(行盒高−CB 字号)/2）。
            let half_leading = ((line.height - cb_fs) / 2.0).max(0.0);
            let cb_pad_top = line.y + half_leading;
            dy = cb_pad_top + top_px as f32 - t_ay;
            final_y = cb_pad_top + top_px as f32;
        }

        // ③内容分片臂 gate：abs 盒无框（content 帧＝border 帧）、内容纯块级
        // 静态子序列（整行粒度；子树无嵌套 OOF——不再下降边界）。
        let Some(t_box) = find_box(container, tid) else {
            continue;
        };
        let t_boxless = borderless.get(&tid).copied().unwrap_or(false);
        if !t_boxless || t_box.children.is_empty() {
            continue;
        }
        if !t_box
            .children
            .iter()
            .all(|c| c.is_block_level && !c.is_absolute && !c.is_fixed && subtree_oof_free(c))
        {
            continue;
        }
        // 起点须在首列内（越列起点挂账）。
        if final_y < -0.5 || final_y >= col_h {
            continue;
        }
        // 贪心断列：r = 当前列内推进位（容器帧）；首个越界行挪列 2 顶。
        let mut child_writes: Vec<(NodeId, f32, f32)> = Vec::new();
        let mut r = final_y + t_box.children[0].y;
        let mut broke = false;
        for (i, c) in t_box.children.iter().enumerate() {
            let h = c.height;
            if !broke && r + h > col_h + 0.5 && info.count > 1 {
                broke = true;
                r = 0.0;
            }
            if broke && let Some(nid) = c.node_id {
                // 移动行：y 绝对改写（列顶推进位），x 相对平移＋pitch（保留
                // abs 盒自身 inline 偏移——chromium frag 断言语义）。
                child_writes.push((nid, pitch, r - final_y));
            }
            // 后续行推进位：原行距（下一子 y − 当前子 y，含 margin 间隔）保留。
            if let Some(next) = t_box.children.get(i + 1) {
                r += next.y - c.y;
            }
        }
        if child_writes.is_empty() && dy == 0.0 {
            continue;
        }
        plans.push(FragPlan {
            target: tid,
            dy,
            children: child_writes,
        });
    }
}

/// DFS 找 node_id 对应盒（容器子树内）。
fn find_box(box_node: &LayoutBox, id: NodeId) -> Option<&LayoutBox> {
    if box_node.node_id == Some(id) {
        return Some(box_node);
    }
    box_node.children.iter().find_map(|c| find_box(c, id))
}

/// 子树无 OOF（absolute/fixed）——分片整行粒度前提。
fn subtree_oof_free(box_node: &LayoutBox) -> bool {
    if (box_node.is_absolute || box_node.is_fixed) && box_node.node_id.is_some() {
        return false;
    }
    box_node.children.iter().all(subtree_oof_free)
}

/// DOM 父链最近非 Static 祖先（css-position-3 containing block）。
fn containing_block_of(doc: &Document, id: NodeId, styles: &HashMap<NodeId, ComputedStyle>) -> Option<NodeId> {
    let mut cur = doc.parent_node(id);
    while let Some(p) = cur {
        if styles.get(&p).is_some_and(|s| s.position != PositionValue::Static) {
            return Some(p);
        }
        cur = doc.parent_node(p);
    }
    None
}

/// 写回：目标盒 y 位移（父系 delta）＋移动内容子 x/y。
fn apply_walk(
    box_node: &mut LayoutBox,
    target_dy: &crate::NodeIdMap<f32>,
    child_writes: &crate::NodeIdMap<Vec<(NodeId, f32, f32)>>,
) {
    if let Some(id) = box_node.node_id {
        if let Some(dy) = target_dy.get(&id) {
            box_node.y += dy;
        }
        if let Some(writes) = child_writes.get(&id) {
            for (cid, dx, new_y) in writes {
                for c in box_node.children.iter_mut() {
                    if c.node_id == Some(*cid) {
                        c.x += dx;
                        c.y = *new_y;
                        break;
                    }
                }
            }
        }
    }
    for c in box_node.children.iter_mut() {
        apply_walk(c, target_dy, child_writes);
    }
}
