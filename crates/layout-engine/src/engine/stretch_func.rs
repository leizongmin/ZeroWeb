//! stretch() 函数尺寸槽布局期解析 pass（css-sizing-4 §funcdef-width-stretch，
//! 刀⑫）。
//!
//! style-system 写面把 `stretch(<length-percentage>)` 内参原文承载进
//! [`ComputedStyle::stretch_size_slots`]（写面 stretch_func_inner_capture），本
//! pass 在首趟布局后的 sizing pass 组消费（模型同 calc_size.rs：LayoutBox 树
//! 遍历＋taffy 尺寸回写＋统一重跑）：
//!
//! - §funcdef-width-stretch 语义：**margin box** 拟合内参——border box ＝ arg −
//!   自身 margin（轴上；「各盒自扣自身 margin，无视折叠」），地板 ＝ frame
//!   （padding+border，「border box 不缩到 frame 以下」）；box-sizing 无关
//!   （taffy 值按节点自身 box_sizing 换算：BorderBox 写 border box，
//!   ContentBox 写 content）；% 依 CB 对应轴 content 定值解，% margin 依 CB
//!   **行内轴**宽解（CSS2 §8.3）。
//! - 内参不定（% 遇 indefinite CB）：size 槽写 auto（css-sizing-4：与裸 % 同
//!   auto 行——注意级联早声明 fallback 不复活）；min/max 槽跳过（CSS2 §10.5
//!   不定百分比 min/max 忽略）。
//! - CB 定值链（css2 §10.5）：显式 px 定；%/stretch/calc 链承父；auto 高＝
//!   内容 → 高不定；auto 宽 block ＝ fill 承父定值，float/inline-block/
//!   inline shrink-to-fit → 不定。根帧 CB ＝ ICB（视口，恒 definite，刀⑪d
//!   同种子）。
//!
//! abspos 盒参与（stretch() 尺寸语义与流内一致；taffy abspos 尺寸槽同径），
//! 与 calc_size pass 的 abspos 跳过不同——abspos 尺寸链无 §10.5 auto-CB 修正
//! pass 覆盖，此处槽写即最终真值。
//!
//! kill-switch：`ZW_STRETCH_FUNC=0` 整 pass 跳过（回退现行为）。

use super::*;

/// 刀⑫ FACE-MARKER（b0 剥 face 后 binary 0 命中/b1 命中；ASCII 代码字面——
/// FACE-MARKER 必须代码字面 ASCII 教训）。
#[used]
static STRETCH_FUNC_12_MARKER: &str = "STRETCHFN-12 margin-box";

/// 栈帧：盒 + 父级 content 轴定值（inline/block；None = 不定）+ 父级 content
/// 轴 used 长（% margin 求值基）。
type Frame<'a> = (&'a LayoutBox, Option<f32>, Option<f32>, f32);

impl LayoutEngine {
    /// stretch() 承载槽布局期解析（css-sizing-4 §funcdef-width-stretch）。
    ///
    /// 首趟布局后走 LayoutBox 树：节点样式带 stretch_size_slots 时逐槽解析
    /// 内参→px、按 margin-box 公式写 taffy 对应尺寸字段（后声明胜出已由写面
    /// 清位口径保证槽新鲜）。返回是否有节点被修改（调用方并入 sizing pass 组
    /// 统一重跑）。
    pub(super) fn apply_stretch_func_resolution(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        if !stretch_func_enabled() {
            return false;
        }
        let mut changed = false;
        let vw = viewport_width.max(0.0);
        let vh = viewport_height.max(0.0);
        // 根帧 CB = ICB（CSS2 §10.1：恒 definite；%/calc % 根链门种子，刀⑪d 同构）。
        let mut stack: Vec<Frame> = vec![(root, Some(vw), Some(vh), vw)];
        while let Some((b, w_def, h_def, cb_w)) = stack.pop() {
            let inline_frame = b.padding_left + b.padding_right + b.border_left + b.border_right;
            let block_frame = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
            let child_cb_w = (b.width - inline_frame).max(0.0);
            let child_cb_h = (b.height - block_frame).max(0.0);
            let my_style = b.node_id.and_then(|id| styles.get(&id));
            // 子代 CB 定值链（CSS2 §10.5）：见模块注释。匿名盒（无样式节点）透传。
            let (my_w_def, my_h_def) = match my_style {
                Some(s) => {
                    let w = match s.width {
                        LengthValue::Px(_) => Some(child_cb_w),
                        LengthValue::Percentage(_) | LengthValue::Stretch | LengthValue::Calc(_) => {
                            w_def.map(|_| child_cb_w)
                        }
                        // auto 宽：block fill 承父定值；float/行内级 shrink-to-fit → 不定。
                        _ => {
                            let shrink = !matches!(s.float, FloatValue::None)
                                || matches!(s.display, DisplayValue::Inline | DisplayValue::InlineBlock);
                            if shrink { None } else { w_def.map(|_| child_cb_w) }
                        }
                    };
                    let h = match s.height {
                        LengthValue::Px(_) => Some(child_cb_h),
                        LengthValue::Percentage(_) | LengthValue::Stretch | LengthValue::Calc(_) => {
                            h_def.map(|_| child_cb_h)
                        }
                        // auto/关键字高＝内容 → 对后代不定（块流）。
                        _ => None,
                    };
                    (w, h)
                }
                None => (w_def, h_def),
            };
            stack.extend(b.children.iter().map(|c| (c, my_w_def, my_h_def, child_cb_w)));
            let Some(id) = b.node_id else { continue };
            let Some(s) = styles.get(&id) else { continue };
            let Some(slots) = s.stretch_size_slots.as_ref() else {
                continue;
            };
            let Some(&tid) = dom_to_taffy.get(&id) else { continue };
            let Ok(mut st) = taffy_tree.style(tid).cloned() else {
                continue;
            };
            let border_box_sizing = matches!(st.box_sizing, taffy::style::BoxSizing::BorderBox);
            // 自身 margin（CSS2 §8.3：% 依 CB 行内轴宽；auto 记 0）。「各盒自扣
            // 自身 margin，无视折叠」（stretch-function-block-size-margins-001
            // assert 原文）——用声明值非折叠后 used 值。刀⑬：table-cell 不适用
            // margin（css-tables-3 §computing-cell-measures；WPT
            // stretch-function-table-cell-001 arm2 assert「whatever the box-sizing」
            // 实证）——cell 槽 border box = arg 直取。
            let margins_apply = !matches!(s.display, DisplayValue::TableCell);
            let m_left = if margins_apply {
                resolve_stretch_margin(&s.margin_left, cb_w)
            } else {
                0.0
            };
            let m_right = if margins_apply {
                resolve_stretch_margin(&s.margin_right, cb_w)
            } else {
                0.0
            };
            let m_top = if margins_apply {
                resolve_stretch_margin(&s.margin_top, cb_w)
            } else {
                0.0
            };
            let m_bottom = if margins_apply {
                resolve_stretch_margin(&s.margin_bottom, cb_w)
            } else {
                0.0
            };
            let mut touched = false;
            // 槽序 width/height → min/max（size 槽先行，min/max 钳制在 taffy 内生效）。
            for (raw, slot) in [
                (slots.width.as_deref(), StretchSlot::SizeW),
                (slots.height.as_deref(), StretchSlot::SizeH),
                (slots.min_width.as_deref(), StretchSlot::MinW),
                (slots.min_height.as_deref(), StretchSlot::MinH),
                (slots.max_width.as_deref(), StretchSlot::MaxW),
                (slots.max_height.as_deref(), StretchSlot::MaxH),
            ] {
                let Some(raw) = raw else { continue };
                let horizontal = matches!(slot, StretchSlot::SizeW | StretchSlot::MinW | StretchSlot::MaxW);
                let cb_def = if horizontal { w_def } else { h_def };
                let margins = if horizontal { m_left + m_right } else { m_top + m_bottom };
                let frame = if horizontal { inline_frame } else { block_frame };
                match resolve_stretch_arg_px(raw, cb_def) {
                    // §funcdef-width-stretch：margin box = arg → border box =
                    // arg − margin，地板 frame；taffy 值按节点 box_sizing 换算
                    //（box-sizing 无关——换算后语义恒等）。
                    Some(arg) => {
                        let bb = (arg - margins).max(frame);
                        let v = if border_box_sizing { bb } else { (bb - frame).max(0.0) };
                        let dim = taffy::style::Dimension::length(v);
                        match slot {
                            StretchSlot::SizeW => st.size.width = dim,
                            StretchSlot::SizeH => st.size.height = dim,
                            StretchSlot::MinW => st.min_size.width = dim,
                            StretchSlot::MinH => st.min_size.height = dim,
                            StretchSlot::MaxW => st.max_size.width = dim,
                            StretchSlot::MaxH => st.max_size.height = dim,
                        }
                        touched = true;
                    }
                    None => {
                        // 内参不定（% 遇 indefinite CB）：size 槽写 auto（css-sizing-4
                        // 「与裸 % 同 auto 行」——级联早声明 fallback 不复活）；
                        // min/max 槽忽略（CSS2 §10.5 不定百分比 min/max 忽略，
                        // converter 缺省值已是 auto/none 等价）。
                        match slot {
                            StretchSlot::SizeW => {
                                st.size.width = taffy::style::Dimension::auto();
                                touched = true;
                            }
                            StretchSlot::SizeH => {
                                st.size.height = taffy::style::Dimension::auto();
                                touched = true;
                            }
                            _ => {}
                        }
                    }
                }
            }
            if touched {
                let _ = taffy_tree.set_style(tid, st);
                let _ = taffy_tree.mark_dirty(tid);
                changed = true;
            }
        }
        changed
    }
}

/// stretch() 槽位（物理六槽）。
#[derive(Clone, Copy, PartialEq, Debug)]
enum StretchSlot {
    SizeW,
    SizeH,
    MinW,
    MinH,
    MaxW,
    MaxH,
}

/// 内参 → px（css-sizing-4 `<length-percentage [0,∞]>`）：px 直取；% 依 CB
/// 对应轴 content 定值解（indefinite → None）；calc 纯 px 形无基求值，含 %
/// 形必须 CB 定值（`eval_calc` % 无基回退 0 的潜伏缺陷靠 cb_definite None
/// 前置门规避——刀⑪d 同教训）。负值面 clamp 0（文法 [0,∞]）。
pub(crate) fn resolve_stretch_arg_px(inner: &str, cb_def: Option<f32>) -> Option<f32> {
    if let Some(lv) = zero_css_parser::values::parse_length(inner) {
        return match lv {
            LengthValue::Px(v) => Some((v.max(0.0)) as f32),
            LengthValue::Percentage(p) => cb_def.map(|c| (p / 100.0 * c as f64) as f32),
            LengthValue::Calc(expr) => resolve_stretch_calc(&expr, inner, cb_def),
            _ => None,
        };
    }
    zero_css_parser::values::parse_math_function(inner).and_then(|expr| resolve_stretch_calc(&expr, inner, cb_def))
}

fn resolve_stretch_calc(expr: &zero_css_parser::values::CalcExpr, inner: &str, cb_def: Option<f32>) -> Option<f32> {
    let v = if inner.contains('%') {
        cb_def.and_then(|c| zero_css_parser::values::eval_calc(expr, Some(c as f64)))?
    } else {
        zero_css_parser::values::eval_calc(expr, None)?
    };
    Some(v.max(0.0) as f32)
}

/// 自身 margin 轴向 px（CSS2 §8.3：% 依 CB 行内轴宽；auto 记 0；其余长度经
/// resolve_length 字号链）。
pub(crate) fn resolve_stretch_margin(m: &LengthValue, cb_w: f32) -> f32 {
    match m {
        LengthValue::Auto => 0.0,
        LengthValue::Percentage(p) => (p / 100.0 * cb_w as f64) as f32,
        LengthValue::Calc(_) => 0.0, // margin 槽 calc % 面罕见；保守 0（地板公式侧安全）
        other => zero_style_system::computed::resolve_length(other, 16.0, None, None) as f32,
    }
}

/// 刀⑫/⑬ kill-switch：`ZW_STRETCH_FUNC=0` 关 stretch() 槽布局期解析（pass 与
/// 表侧臂同源单读；LazyLock 进程级一次，测试环境变量须进程启动前就位）。
pub(crate) fn stretch_func_enabled() -> bool {
    static ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_STRETCH_FUNC").as_deref() != Ok("0"));
    *ON
}

/// 表自身 stretch() width 槽 → margin-box border box px（css-sizing-4
/// §funcdef-width-stretch；刀⑬：表列宽臂复用刀⑫语义）。None = 槽缺席/未启用/
/// 内参不定（% 遇 indefinite CB）——表侧维持旧行为。cb_w：CB content 定值；
/// frame_w：表水平 frame（地板，「border box 不缩到 frame 以下」）；% margin
/// 依 cb_w（CSS2 §8.3，CB 不定按 0）。
pub(crate) fn resolve_table_stretch_width(s: &ComputedStyle, cb_w: Option<f32>, frame_w: f32) -> Option<f32> {
    let raw = s.stretch_size_slots.as_ref()?.width.as_deref()?;
    let arg = resolve_stretch_arg_px(raw, cb_w)?;
    let m = resolve_stretch_margin(&s.margin_left, cb_w.unwrap_or(0.0))
        + resolve_stretch_margin(&s.margin_right, cb_w.unwrap_or(0.0));
    Some((arg - m).max(frame_w))
}

/// 表自身 stretch() height 槽 → margin-box border box px（同上，块轴）。cb_h：
/// CB content 定值；frame_h：垂直 frame 地板；% margin 依 CB 行内宽 cb_inline_w
///（CSS2 §8.3）。
pub(crate) fn resolve_table_stretch_height(
    s: &ComputedStyle,
    cb_h: Option<f32>,
    frame_h: f32,
    cb_inline_w: f32,
) -> Option<f32> {
    let raw = s.stretch_size_slots.as_ref()?.height.as_deref()?;
    let arg = resolve_stretch_arg_px(raw, cb_h)?;
    let m = resolve_stretch_margin(&s.margin_top, cb_inline_w) + resolve_stretch_margin(&s.margin_bottom, cb_inline_w);
    Some((arg - m).max(frame_h))
}

/// cell stretch() width 槽 → border box px（css-tables-3 §computing-cell-measures：
/// cell 不适用 margin → arg 直取）。% 内参本刀不接（cell CB = 列宽，循环定值无
/// 在册案）；px/calc-px 内参恒定值。
pub(crate) fn resolve_cell_stretch_px(raw: &str) -> Option<f32> {
    resolve_stretch_arg_px(raw, None)
}
