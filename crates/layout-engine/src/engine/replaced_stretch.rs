//! 刀 k210：替换元素 `height: stretch` 迁移真值（css-sizing-4 §stretch-fit-sizing
//! ＋§aspect-ratio transferred size）。
//!
//! 既有链缺口（aspect-ratio-2 15F 勘形）：converter 把 Stretch 高映射
//! `percent(1.0)`（converter/mod.rs convert_max_length_to_dimension R4224 同链），
//! taffy % 解析①不扣自身 margin（stretch-fit＝CB content − 盒 margin，px/pct
//! margin 双形态 canvas 8×16 期望实证）、②不剥自身 frame（border/padding 占用后
//! 比迁移应作用于 content 维，canvas 15×20＝(20−6)×0.5+8 实证，现渲染 18×20）；
//! min/max-width content 关键字在 R5178 臂退 attr 固有宽（`resolve height Stretch
//! → None`），30×60 canvas 关键字钳到 30 应 10。容器 block-size indefinite 时
//! stretch 退化 auto（canvas 自然 30×60），现 auto 宽沿块填充渲染 20。
//!
//! 本 pass 与 R4149/R5178 宽关键字 pass 同一 re-run 组、**排列其后**（last-write-
//! wins：R5178 对 Stretch 高节点写 attr 回退目标，本 pass 用真值覆写）。
//! flex/grid item、abspos/float、非水平书写、非替换全部排除（域切分同 R5178；
//! flex 主/交叉轴 stretch 归 k204/k205/k207 walker 臂，postprocess 域）。
//!
//! kill-switch `ZW_REPLACED_STRETCH_TRANSFER=0`（pass 内单读）。

use super::*;

/// 刀 k210：min/max-width content 关键字判定（与 sizing.rs content_kw 同表；
/// 裸 fit-content 经 apply 层映射 FitContent(100%) 同捕）。
fn content_kw(v: &LengthValue) -> bool {
    matches!(
        v,
        LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
    )
}

impl LayoutEngine {
    /// 刀 k210：替换元素 stretch 高迁移修正——两趟布局第一趟后调用（与
    /// `apply_intrinsic_content_sizing` 同组）。逐盒携带父 content box（宽/高/高
    /// definite 旗）DFS；命中盒写 taffy 显式尺寸后 `mark_dirty`，调用方统一重跑。
    ///
    /// definite 父高臂：stretch 边框盒高 = CB content 高 − 垂直 margin（margin %
    /// 相对 CB inline size，CSS §8.3）；content 盒高再剥 frame。写显式长绕开 taffy
    /// % 语义（% 不扣 margin/frame），宽度侧 taffy aspect_ratio 迁移自 definite
    /// content 高自然承接（canvas 1 既有绿链零扰动：写值等于现值时跳过不 dirty）。
    /// min/max-width content 关键字目标 = 迁移 content 宽（box-sizing 语义维，
    /// R5178 同写法 min 优先）。
    ///
    /// indefinite 父高臂：stretch 退化 auto（css-sizing-4 §5.2）——R695 %/stretch
    /// 高退 auto 链已承接高侧；宽 auto 时替换元素取自然宽（HTML dimension
    /// attributes），非块填充（canvas 4：现渲染 CB 宽 20 应固有 30）。
    pub(super) fn apply_replaced_stretch_transfer(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        replaced_intrinsic: &HashMap<NodeId, (f32, f32)>,
    ) -> bool {
        if std::env::var("ZW_REPLACED_STRETCH_TRANSFER").as_deref() == Ok("0") {
            return false;
        }
        let mut changed = false;
        // 栈携父 content box：(盒, cb_w, cb_h, 父高 definite)。根 CB = viewport。
        let mut stack: Vec<(&LayoutBox, f32, f32, bool)> =
            vec![(root, root.width.max(0.0), root.height.max(0.0), true)];
        while let Some((b, cb_w, cb_h, parent_h_definite)) = stack.pop() {
            // 子 CB：content box = border-box − 自身 frame；父高 definite 按父声明
            // 解析（Px 系定长；% definite 链未展开——FIXME 随 % definite 链刀扩）。
            let parent_definite_for_children = b
                .node_id
                .and_then(|pid| styles.get(&pid))
                .is_some_and(|ps| super::sizing::resolve_sizing_definite_real_length(&ps.height, ps).is_some());
            let child_cb_w = (b.width - b.padding_left - b.padding_right - b.border_left - b.border_right).max(0.0);
            let child_cb_h = (b.height - b.padding_top - b.padding_bottom - b.border_top - b.border_bottom).max(0.0);
            stack.extend(
                b.children
                    .iter()
                    .map(|c| (c, child_cb_w, child_cb_h, parent_definite_for_children)),
            );
            let Some(id) = b.node_id else { continue };
            let Some(s) = styles.get(&id) else { continue };
            // 域门：替换元素本体 + 水平书写 + 非浮动/定位/flex-grid item（R5178 同切）。
            if !b.is_replaced
                || b.is_flex_grid_item
                || b.is_absolute
                || b.is_fixed
                || !matches!(s.writing_mode, WritingModeValue::HorizontalTb)
                || !matches!(s.float, FloatValue::None)
                || !matches!(s.height, LengthValue::Stretch)
            {
                continue;
            }
            let Some(&taffy_id) = dom_to_taffy.get(&id) else {
                continue;
            };
            let Ok(mut style) = taffy_tree.style(taffy_id).cloned() else {
                continue;
            };
            // 比源：CSS aspect-ratio 显式优先（R5048 序），退 attr 固有比。
            let ratio = s.aspect_ratio.filter(|&r| r.is_finite() && r > 0.0).or_else(|| {
                replaced_intrinsic
                    .get(&id)
                    .and_then(|&(iw, ih)| (iw > 0.0 && ih > 0.0).then_some(iw / ih))
            });
            // 垂直 margin（样式解析，% 相对 CB inline size——CSS §8.3；LayoutBox
            // margin 字段的 tree 侧 % 语境未经 CB 内容宽归一，此处直取声明真值）。
            let resolve_margin_v = |v: &LengthValue| -> f32 {
                match v {
                    LengthValue::Percentage(p) => (*p as f32 / 100.0 * cb_w).max(0.0),
                    LengthValue::Auto => 0.0,
                    other => {
                        let font_px = zero_style_system::computed::resolve_length(&s.font_size, 16.0, None, None);
                        let px = zero_style_system::computed::resolve_length(other, font_px, None, None);
                        if px.is_finite() { px.max(0.0) as f32 } else { 0.0 }
                    }
                }
            };
            let margin_v = resolve_margin_v(&s.margin_top) + resolve_margin_v(&s.margin_bottom);
            // 垂直 frame：border/padding 取 LayoutBox 第一趟已解析值（% padding 由
            // resolve_percentage_padding pass 归一；此处直读即真值）。
            let frame_v = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
            if parent_h_definite {
                // definite 臂：stretch 边框盒 = CB content − v-margin；content 盒再剥
                // frame（box-sizing 语义维——taffy 约束槽按 style.box_sizing 解释，
                // k201 同口径）。
                let stretched_border_h = (cb_h - margin_v).max(0.0);
                let border_box_slot = matches!(style.box_sizing, taffy::style::BoxSizing::BorderBox);
                let target_h = if border_box_slot {
                    stretched_border_h
                } else {
                    (stretched_border_h - frame_v).max(0.0)
                };
                // 写值等于现值（第一趟 content 高）时跳过——canvas 1 既有绿链零 dirty。
                let current_content_h = b.height - frame_v;
                if (target_h - current_content_h).abs() > 0.5 {
                    style.size.height = taffy::style::Dimension::length(target_h);
                    let _ = taffy_tree.set_style(taffy_id, style.clone());
                    let _ = taffy_tree.mark_dirty(taffy_id);
                    changed = true;
                }
                // min/max-width content 关键字目标 = 迁移宽（同语义维）。R5178 臂对
                // Stretch 高退 attr 目标，本写按 last-write-wins 覆真（wiring 排列其后）。
                if let Some(target_w) = ratio.map(|r| {
                    if border_box_slot {
                        stretched_border_h * r
                    } else {
                        target_h * r
                    }
                }) && (content_kw(&s.min_width) || content_kw(&s.max_width))
                {
                    // 比较口径同 slot 语义维：b.width 是 border-box，content 盒槽先剥
                    // frame_h（k210 solo canvas 8 判例：border 8 使 min 臂 9<6 假，
                    // R5178 attr 目标存活致 38）。
                    let frame_h = b.padding_left + b.padding_right + b.border_left + b.border_right;
                    let now_w = if border_box_slot {
                        b.width
                    } else {
                        (b.width - frame_h).max(0.0)
                    };
                    // min 优先于 max（css-sizing-3 §5.2，R5178 同注）。
                    if content_kw(&s.min_width) {
                        if now_w < target_w - 1.0 {
                            style.min_size.width = taffy::style::Dimension::length(target_w);
                            let _ = taffy_tree.set_style(taffy_id, style);
                            let _ = taffy_tree.mark_dirty(taffy_id);
                            changed = true;
                        }
                    } else if now_w > target_w + 1.0 {
                        style.max_size.width = taffy::style::Dimension::length(target_w);
                        let _ = taffy_tree.set_style(taffy_id, style);
                        let _ = taffy_tree.mark_dirty(taffy_id);
                        changed = true;
                    }
                }
            } else if matches!(s.width, LengthValue::Auto)
                && let Some(attr_w) = replaced_intrinsic
                    .get(&id)
                    .and_then(|&(iw, _)| (iw > 0.5).then_some(iw))
                && ratio.is_some()
            {
                // indefinite 臂：stretch 退 auto（高侧 R695 已承接）；宽 auto 取自然宽，
                // 非块填充（css2 §10.3.2 replaced auto = 固有宽）。
                style.size.width = taffy::style::Dimension::length(attr_w);
                let _ = taffy_tree.set_style(taffy_id, style);
                let _ = taffy_tree.mark_dirty(taffy_id);
                changed = true;
            }
        }
        changed
    }
}
