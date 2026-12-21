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

/// 刀⑱ grid item area 基 gate 用（engine.rs 顶清单缺这两值——本文件局部引入）。
use zero_css_parser::values::AlignmentValue;
use zero_style_system::JustifySelfValue;

/// 刀⑫ FACE-MARKER（b0 剥 face 后 binary 0 命中/b1 命中；ASCII 代码字面——
/// FACE-MARKER 必须代码字面 ASCII 教训）。
#[used]
static STRETCH_FUNC_12_MARKER: &str = "STRETCHFN-12 margin-box";

/// 栈帧：盒 + 父级 content 轴定值（inline/block；None = 不定）+ 父级 content
/// 轴 used 长（% margin 求值基，横排口径；刀⑭ 补块轴 used 长供竖排节点换基）
/// + 父级书写模式（刀⑭：taffy 交换帧 gate——树构建 converter 对竖排父的子
///   交换尺寸/边距槽位，槽写必须同帧换位）。
type Frame<'a> = (&'a LayoutBox, Option<f32>, Option<f32>, f32, f32, WritingModeValue);

/// 刀⑱（css-grid-1 §grid-item-sizing：grid item 尺寸/%/margin 对 **grid
/// area** 解算，非容器 content box——rk518 g2 探针 75%×784−50=538 实证容器
/// 基伪影）。item 的 area 基从首趟 stretch 落位几何回推：auto 尺寸 + stretch
/// 族对齐落位 border box ＝ area − margin，area ＝ laid + margin。gate：
/// % /calc margin（回推循环语境）与非 stretch 族对齐（laid≠area）不回推——
/// None 落调用方父 content 基（旧行为）。
fn grid_item_area_basis(c: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> (Option<f32>, Option<f32>) {
    let Some(id) = c.node_id else {
        return (None, None);
    };
    let Some(cs) = styles.get(&id) else {
        return (None, None);
    };
    let inline_stretch = matches!(
        cs.justify_self,
        JustifySelfValue::Auto | JustifySelfValue::Normal | JustifySelfValue::Stretch
    );
    let block_stretch = matches!(
        cs.align_self,
        AlignmentValue::Auto | AlignmentValue::Normal | AlignmentValue::Stretch
    );
    // % /calc margin 在落位几何里已按 area 解（回推基自身），此处无法还原——
    // 缺席（旧行为）比错值安全。
    let margin_px = |v: &LengthValue| !matches!(v, LengthValue::Percentage(_) | LengthValue::Calc(_));
    if !margin_px(&cs.margin_left)
        || !margin_px(&cs.margin_right)
        || !margin_px(&cs.margin_top)
        || !margin_px(&cs.margin_bottom)
    {
        return (None, None);
    }
    let ml = resolve_stretch_margin(&cs.margin_left, 0.0);
    let mr = resolve_stretch_margin(&cs.margin_right, 0.0);
    let mt = resolve_stretch_margin(&cs.margin_top, 0.0);
    let mb = resolve_stretch_margin(&cs.margin_bottom, 0.0);
    (
        inline_stretch.then(|| (c.width + ml + mr).max(0.0)),
        block_stretch.then(|| (c.height + mt + mb).max(0.0)),
    )
}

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
        // 根父帧 wm＝R5498 根传播口径的近似（根自身 vertical → ICB 帧随之转置；
        // body-principal 竖排页根 html 槽边角 FIXME 接受近似——根携带 stretch 槽
        // 无在册案）。
        let root_frame_wm = if root.writing_mode.is_vertical_block_flow() {
            root.writing_mode.clone()
        } else {
            WritingModeValue::HorizontalTb
        };
        let mut stack: Vec<Frame> = vec![(root, Some(vw), Some(vh), vw, vh, root_frame_wm)];
        while let Some((b, w_def, h_def, cb_w, cb_h, parent_wm)) = stack.pop() {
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
            // 刀⑱：grid 容器的 item 子，槽 % 内参/margin 基＝grid area（回推
            // 见 grid_item_area_basis；gate 外落父 content 基旧行为）。
            let grid_container =
                my_style.is_some_and(|s| matches!(s.display, DisplayValue::Grid | DisplayValue::InlineGrid));
            // area 值同时顶替 % 解算基 w_def/h_def（CSS2 §10.5 定值链的 item
            // 臂——grid area 定值即 item 的 CB 对应轴尺寸）。
            stack.extend(b.children.iter().map(|c| {
                let (ccb_w, ccb_h, cw_def, ch_def) = if grid_container {
                    let (area_w, area_h) = grid_item_area_basis(c, styles);
                    (
                        area_w.unwrap_or(child_cb_w),
                        area_h.unwrap_or(child_cb_h),
                        area_w.or(my_w_def),
                        area_h.or(my_h_def),
                    )
                } else {
                    (child_cb_w, child_cb_h, my_w_def, my_h_def)
                };
                (c, cw_def, ch_def, ccb_w, ccb_h, b.writing_mode.clone())
            }));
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
            // 刀⑭（css-writing-modes-3 §5.2；WPT stretch-function-block-size-
            // vertical-001 与 inline-size-orthogonal-001 双 assert 交叉）：% margin
            // 依 CB **行内尺寸**（CB 自身书写模式定向）——CB 竖排 → 行内尺寸＝CB
            // 高；CB 横排（含正交流 htb 父）→ 行内尺寸＝CB 宽（CSS2 §8.3 同值口径）。
            // 首版按**自身** wm 定向被 inline-size-orthogonal-001 证伪。
            let margin_base = if parent_wm.is_vertical_block_flow() { cb_h } else { cb_w };
            let m_left = if margins_apply {
                resolve_stretch_margin(&s.margin_left, margin_base)
            } else {
                0.0
            };
            let m_right = if margins_apply {
                resolve_stretch_margin(&s.margin_right, margin_base)
            } else {
                0.0
            };
            let m_top = if margins_apply {
                resolve_stretch_margin(&s.margin_top, margin_base)
            } else {
                0.0
            };
            let m_bottom = if margins_apply {
                resolve_stretch_margin(&s.margin_bottom, margin_base)
            } else {
                0.0
            };
            let mut touched = false;
            // 刀⑯：size 槽写定值旗（SizeW/SizeH 命中 Some(arg) 臂置位；下方
            // aspect_ratio 清除门消费）。
            let mut size_w_written = false;
            let mut size_h_written = false;
            // 刀⑭：taffy 交换帧 gate（tree.rs build 同口径——父 wm vertical 时
            // converter::apply_vertical_writing_mode 把子尺寸/边距槽位轴交换，
            // CSS 块轴（宽）落 taffy height、行内轴（高）落 taffy width；提取层
            // 反交换还原）。槽写必须同帧换位，否则值落错轴（探针 w=0/h=arg 实
            // 证）。R6922 正交 flex 物理帧域不区分（FIXME: 随该域另刀）。
            let swapped = parent_wm.is_vertical_block_flow();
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
                        assign_stretch_slot(&mut st, slot, swapped, dim);
                        touched = true;
                        match slot {
                            StretchSlot::SizeW => size_w_written = true,
                            StretchSlot::SizeH => size_h_written = true,
                            _ => {}
                        }
                    }
                    None => {
                        // 内参不定（% 遇 indefinite CB）：size 槽写 auto（css-sizing-4
                        // 「与裸 % 同 auto 行」——级联早声明 fallback 不复活）；
                        // min/max 槽忽略（CSS2 §10.5 不定百分比 min/max 忽略，
                        // converter 缺省值已是 auto/none 等价）。
                        match (slot, swapped) {
                            (StretchSlot::SizeW, false) => {
                                st.size.width = taffy::style::Dimension::auto();
                                touched = true;
                            }
                            (StretchSlot::SizeW, true) => {
                                st.size.height = taffy::style::Dimension::auto();
                                touched = true;
                            }
                            (StretchSlot::SizeH, false) => {
                                st.size.height = taffy::style::Dimension::auto();
                                touched = true;
                            }
                            (StretchSlot::SizeH, true) => {
                                st.size.width = taffy::style::Dimension::auto();
                                touched = true;
                            }
                            _ => {}
                        }
                    }
                }
            }
            // 刀⑯（css-sizing-4 §aspect-ratio：transferred 只作用于 auto 尺寸）：
            // size 槽写定值后对轴 CSS 声明亦 Px（specified）→ 比再无 auto 传入面，
            // 而 taffy 叶 sizing height=max(clamped, width/ratio)（compute/leaf.rs）
            // 会把声明高强制拉到 width×ratio（inline-size-001 四列 canvas 100×100
            // 应 100×25 实证）。此形态清 taffy aspect_ratio；对轴 CSS auto（attr
            // 固有写入面）保比——宽槽定值 → 高=width/ratio 传递语义仍在。
            // % 声明定值对轴 FIXME（无在册案不扩）。
            if st.aspect_ratio.is_some()
                && ((size_w_written && matches!(s.height, LengthValue::Px(_)))
                    || (size_h_written && matches!(s.width, LengthValue::Px(_))))
            {
                st.aspect_ratio = None;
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

/// 槽写 taffy 字段（刀⑭：竖排父交换帧换位——converter::apply_vertical_writing_mode
/// 同口径，taffy width＝CSS 行内轴、height＝CSS 块轴；横排物理直写）。
fn assign_stretch_slot(st: &mut taffy::Style, slot: StretchSlot, swapped: bool, dim: taffy::style::Dimension) {
    match (slot, swapped) {
        (StretchSlot::SizeW, false) => st.size.width = dim,
        (StretchSlot::SizeW, true) => st.size.height = dim,
        (StretchSlot::SizeH, false) => st.size.height = dim,
        (StretchSlot::SizeH, true) => st.size.width = dim,
        (StretchSlot::MinW, false) => st.min_size.width = dim,
        (StretchSlot::MinW, true) => st.min_size.height = dim,
        (StretchSlot::MinH, false) => st.min_size.height = dim,
        (StretchSlot::MinH, true) => st.min_size.width = dim,
        (StretchSlot::MaxW, false) => st.max_size.width = dim,
        (StretchSlot::MaxW, true) => st.max_size.height = dim,
        (StretchSlot::MaxH, false) => st.max_size.height = dim,
        (StretchSlot::MaxH, true) => st.max_size.width = dim,
    }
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

/// stretch() height 槽 → margin-box border box px（css-sizing-4
/// §funcdef-width-stretch；刀⑬ 表高臂与刀⑭ R695 子 % 定值链共享公式）。
/// cb_h：CB content 定值；frame_h：垂直 frame 地板；margin_base：margin %
/// 求值基＝CB 行内尺寸（css-writing-modes-3 §5.2：竖排节点＝CB 高；横排＝
/// CB 宽，CSS2 §8.3 同值口径）——调用方按节点书写模式给基。
pub(crate) fn resolve_stretch_height_border_box(
    s: &ComputedStyle,
    cb_h: Option<f32>,
    frame_h: f32,
    margin_base: f32,
) -> Option<f32> {
    let raw = s.stretch_size_slots.as_ref()?.height.as_deref()?;
    let arg = resolve_stretch_arg_px(raw, cb_h)?;
    let m = resolve_stretch_margin(&s.margin_top, margin_base) + resolve_stretch_margin(&s.margin_bottom, margin_base);
    Some((arg - m).max(frame_h))
}

/// 表自身 stretch() height 槽 → margin-box border box px（同上，块轴；横排表
/// 语境 margin % 依 CB 行内宽 cb_inline_w——CSS2 §8.3）。
pub(crate) fn resolve_table_stretch_height(
    s: &ComputedStyle,
    cb_h: Option<f32>,
    frame_h: f32,
    cb_inline_w: f32,
) -> Option<f32> {
    resolve_stretch_height_border_box(s, cb_h, frame_h, cb_inline_w)
}

/// stretch() height 槽 → 子元素百分比定值链的内容高 px（刀⑭：R695 walk 消费，
/// CSS2 §10.5 包含块高度）。content ＝ border box − 垂直 frame（padding+border），
/// box_sizing 两侧同值。
pub(crate) fn resolve_stretch_slot_height_content(
    s: &ComputedStyle,
    cb_h: Option<f32>,
    frame_h: f32,
    margin_base: f32,
) -> Option<f32> {
    resolve_stretch_height_border_box(s, cb_h, frame_h, margin_base).map(|bb| (bb - frame_h).max(0.0))
}

/// stretch() min-height 槽 → margin-box border box px（css-sizing-4
/// §funcdef-width-stretch margin-box 语义，公式与 height 槽同源；刀⑮ abspos
/// ar 臂③ min 地板消费——写面捕获后 computed min_height 保留 fallback Auto，
/// 布局侧须走槽解析取值）。None = 槽缺席/未启用/内参不定。
pub(crate) fn resolve_stretch_slot_min_height_border_box(
    s: &ComputedStyle,
    cb_h: Option<f32>,
    frame_h: f32,
    margin_base: f32,
) -> Option<f32> {
    let raw = s.stretch_size_slots.as_ref()?.min_height.as_deref()?;
    let arg = resolve_stretch_arg_px(raw, cb_h)?;
    let m = resolve_stretch_margin(&s.margin_top, margin_base) + resolve_stretch_margin(&s.margin_bottom, margin_base);
    Some((arg - m).max(frame_h))
}

/// cell stretch() width 槽 → border box px（css-tables-3 §computing-cell-measures：
/// cell 不适用 margin → arg 直取）。% 内参本刀不接（cell CB = 列宽，循环定值无
/// 在册案）；px/calc-px 内参恒定值。
pub(crate) fn resolve_cell_stretch_px(raw: &str) -> Option<f32> {
    resolve_stretch_arg_px(raw, None)
}

/// stretch() min-width 槽 → margin-box border box px（css-sizing-4
/// §funcdef-width-stretch margin-box 语义，公式与 min-height 槽镜像；刀⑰
/// intrinsic 贡献 floor 消费——写面捕获后 computed min_width 保留 fallback
/// Auto，布局侧须走槽解析取值）。None = 槽缺席/内参不定。
pub(crate) fn resolve_stretch_slot_min_width_border_box(
    s: &ComputedStyle,
    cb_w: Option<f32>,
    frame_w: f32,
) -> Option<f32> {
    let raw = s.stretch_size_slots.as_ref()?.min_width.as_deref()?;
    let arg = resolve_stretch_arg_px(raw, cb_w)?;
    let m = resolve_stretch_margin(&s.margin_left, cb_w.unwrap_or(0.0))
        + resolve_stretch_margin(&s.margin_right, cb_w.unwrap_or(0.0));
    Some((arg - m).max(frame_w))
}

/// stretch() max-width 槽 → margin-box border box px（同 min-width 槽公式；
/// 刀⑰ intrinsic 贡献 cap 消费——frame 地板即「border box 不缩到 padding
/// 以下」）。None = 槽缺席/内参不定。
pub(crate) fn resolve_stretch_slot_max_width_border_box(
    s: &ComputedStyle,
    cb_w: Option<f32>,
    frame_w: f32,
) -> Option<f32> {
    let raw = s.stretch_size_slots.as_ref()?.max_width.as_deref()?;
    let arg = resolve_stretch_arg_px(raw, cb_w)?;
    let m = resolve_stretch_margin(&s.margin_left, cb_w.unwrap_or(0.0))
        + resolve_stretch_margin(&s.margin_right, cb_w.unwrap_or(0.0));
    Some((arg - m).max(frame_w))
}
