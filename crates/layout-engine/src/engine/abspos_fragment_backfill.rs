//! R6942（css-position-3 §static-position × CSS2 §9.2.1.1）：R109 匿名片段内
//! 嵌套 OOF 后代的盒回填。
//!
//! 缺口链（css-multicol abspos-in-inline-containing-block-after-spanner 勘形，
//! `.acceptance/wptfyi-css/k38343/` 六探针矩阵）：①块级直接子触发 R109
//! block_mixed 拆分 → ②Inline 片段建成 taffy 匿名叶（无子树，成员表仅供 IFC
//! 测量）→ ③嵌套 OOF（relative span > img）不经
//! [`crate::tree::collect_atomic_inline_descendants`]（⑭ display 块化后 img
//! display 落 Block，提升谓词只收 inline-level 原子）→ 无 taffy 盒无 LayoutBox
//! → ④IFC 收集层锚门只认 inline-level，块化 OOF 不发锚 → 无锚无盒，getClientRects
//! 返回 0 rects、elementFromPoint 不命中。⑭ 之前锚虽有但盒仍无——三臂同挂的
//! 预存缺口，非 ⑭ 回归。
//!
//! 本 pass 在 compute_final 之后、R5166 行内锚消费之前扫描全树带
//! `fragment_node_ids` 的片段盒：对成员表内**嵌套**（经 inline 容器 DOM 子树
//! 下降）且全树无盒的 abspos/fixed 后代，按计算样式显式 px 尺寸回填
//! [`LayoutBox`] 挂片段盒（参考 table_anon_cell 合成 cell 形态）。位置 x/y=0
//! 初值，随后由 R5166 行内锚 walk（collect_items 剪枝点锚门扩后嵌套块级化
//! OOF 亦发锚）覆盖；无锚形态留 0 值兜底（有盒可查可绘可命中，优于缺席）。
//!
//! 域边界：
//! - float 不入（`is_out_of_flow` 含 float，但 float 有独立定位通道，误挂会
//!   打掉既有 float 语义）——仅 absolute/fixed。
//! - 显式 px 尺寸才建；auto/百分比/em 及 replaced 无显式尺寸形态
//!   FIXME(shrink-to-fit)：挂账 shrink-to-fit 求解，不在本 pass。
//! - 幂等：全树盒 node_id 普查（已有盒＝既有通道已处理，跳过）＋本轮
//!   已回填集合（同节点跨片段去重）。
//! - OOF 节点子树不再下降：其内嵌 OOF 的 CB 已是外层 OOF 盒（本回填盒为
//!   无子树叶），挂片段盒会落错误父坐标系；该形态今日同样无盒，维持现状。
//!
//! kill-switch `ZW_R6942_FRAGMENT_OOF_BACKFILL=0` 回退。

use std::collections::{HashMap, HashSet};

use zero_css_parser::values::{DisplayValue, LengthValue, PositionValue};
use zero_dom::{Document, NodeId, NodeKind};
use zero_style_system::{ComputedStyle, WritingModeValue};

use crate::types::LayoutBox;

/// 扫描全树片段盒，回填嵌套 OOF 后代盒。
pub(super) fn backfill_inline_fragment_oof_boxes(
    root: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    if std::env::var("ZW_R6942_FRAGMENT_OOF_BACKFILL").as_deref() == Ok("0") {
        return;
    }
    // 全树盒 node_id 普查：已有盒＝既有通道（taffy build_subtree / R4944 提升 /
    // R5227 提升片段）已处理，跳过。
    let mut boxed: HashSet<NodeId> = HashSet::new();
    collect_boxed_ids(root, &mut boxed);
    let mut backfilled: HashSet<NodeId> = HashSet::new();
    backfill_walk(root, doc, styles, &mut boxed, &mut backfilled);
}

fn collect_boxed_ids(box_node: &LayoutBox, out: &mut HashSet<NodeId>) {
    if let Some(id) = box_node.node_id {
        out.insert(id);
    }
    for child in &box_node.children {
        collect_boxed_ids(child, out);
    }
}

fn backfill_walk(
    box_node: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    boxed: &mut HashSet<NodeId>,
    backfilled: &mut HashSet<NodeId>,
) {
    if let Some(frags) = box_node.fragment_node_ids.clone() {
        // 两阶段：先收集（不可变借用 doc/styles），再挂 children（可变借用 box_node）。
        let mut plans: Vec<LayoutBox> = Vec::new();
        for member in frags {
            collect_oof_plans(
                member,
                doc,
                styles,
                boxed,
                backfilled,
                box_node.writing_mode.clone(),
                &mut plans,
            );
        }
        for plan in plans {
            if let Some(id) = plan.node_id {
                boxed.insert(id);
                backfilled.insert(id);
            }
            box_node.children.push(plan);
        }
    }
    for child in box_node.children.iter_mut() {
        backfill_walk(child, doc, styles, boxed, backfilled);
    }
}

/// 从片段成员（含自身）沿 DOM 子树下降收集无盒 abspos/fixed 后代的建盒计划。
/// OOF 节点子树不下降（见模块文档域边界）。
fn collect_oof_plans(
    node: NodeId,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    boxed: &HashSet<NodeId>,
    backfilled: &HashSet<NodeId>,
    writing_mode: WritingModeValue,
    out: &mut Vec<LayoutBox>,
) {
    let Some(node_data) = doc.get(node) else { return };
    let is_element = matches!(node_data.kind, NodeKind::Element(_));
    if is_element {
        let Some(style) = styles.get(&node) else { return };
        if matches!(style.display, DisplayValue::None) {
            return;
        }
        if matches!(style.position, PositionValue::Absolute | PositionValue::Fixed)
            && !boxed.contains(&node)
            && !backfilled.contains(&node)
        {
            if let Some(plan) = build_backfill_box(node, style, doc, writing_mode.clone()) {
                out.push(plan);
            }
            // 已回填的 OOF 节点子树不下降。
            return;
        }
        // 非 OOF 且已有盒的节点仍下降：其盒可能是不含子树的 inline wrapper，
        // 嵌套 OOF 后代的救援由本 pass 负责。
    }
    for child in doc.child_nodes(node) {
        collect_oof_plans(child, doc, styles, boxed, backfilled, writing_mode.clone(), out);
    }
}

/// 按计算样式构建回填盒。显式 px width/height 缺一即 None（挂账 shrink-to-fit）。
fn build_backfill_box(
    node: NodeId,
    style: &ComputedStyle,
    doc: &Document,
    writing_mode: WritingModeValue,
) -> Option<LayoutBox> {
    let (width, height) = match (&style.width, &style.height) {
        (LengthValue::Px(w), LengthValue::Px(h)) => (*w as f32, *h as f32),
        _ => return None,
    };
    let margin_px = |v: &LengthValue| -> f32 {
        match v {
            LengthValue::Px(m) => *m as f32,
            _ => 0.0,
        }
    };
    let is_absolute = matches!(style.position, PositionValue::Absolute);
    let is_fixed = matches!(style.position, PositionValue::Fixed);
    let is_replaced = crate::inline_block_split::is_replaced_element(&node, doc);
    // width/height 为 border-box 语义（LayoutBox.width 文档）；无 border/padding
    // 解析（探测形态 bare box），declared_width_px 同值。
    Some(LayoutBox {
        node_id: Some(node),
        x: 0.0,
        y: 0.0,
        width,
        height,
        content_width: width,
        content_height: height,
        margin_top: margin_px(&style.margin_top),
        margin_right: margin_px(&style.margin_right),
        margin_bottom: margin_px(&style.margin_bottom),
        margin_left: margin_px(&style.margin_left),
        declared_margin_top: margin_px(&style.margin_top),
        declared_margin_bottom: margin_px(&style.margin_bottom),
        declared_width_px: Some(width),
        declared_width_auto: false,
        declared_height_auto: false,
        // ⑭ display 块化语义：OOF 后代计算 display 已落块级。
        is_block_level: true,
        is_absolute,
        is_fixed,
        is_replaced,
        writing_mode,
        ..Default::default()
    })
}
