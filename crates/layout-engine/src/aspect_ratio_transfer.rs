//! R3994（css-sizing-4 §4.2 transferred size suggestion）：plain block 的
//! aspect-ratio 传递后处理。
//!
//! taffy 0.12 block 布局对「CSS aspect-ratio + width/height 双 Auto」不做 auto→auto
//! 比传递（仅 replaced/flex 路径有语义），普通 block 盒高塌 0 或停留在内容高。本 pass
//! 在 float 定位/BFC 收缩**之后**运行——此时 inline 轴宽度已是最终值（含 float 避让、
//! shrink-to-fit），对双 auto + 有 ratio 的非替换水平块按 `height = width / ratio`
//! 传递（双向钳制：内容高与传递值取大者，min/max 由既有钳制路径处理）。
//!
//! 布局期（engine/sizing.rs `apply_aspect_ratio_container_cross_size`）只覆盖 flex/grid
//! 容器：first-pass 的宽度未含 float 避让（floats-aspect-ratio-001 会传 200 而非避让
//! 后 40），plain block 必须在 postprocess 最终宽度上做。
//!
//! kill-switch `ZW_AR_TRANSFER=0`。

use crate::LayoutBox;
use zero_css_parser::values::{
    AlignmentValue, DisplayValue, FlexDirectionValue, FlexWrapValue, FloatValue, LengthValue, OverflowValue,
};
use zero_dom::NodeId;
use zero_style_system::ComputedStyle;
use zero_style_system::WritingModeValue;

use std::collections::HashMap;

pub(crate) fn transfer_aspect_ratio_height(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    if std::env::var("ZW_AR_TRANSFER").as_deref() == Ok("0") {
        return;
    }
    walk(root, styles, None);
}

/// `parent_cw`：父盒内容宽（k213 (c) 形 raw 源——taffy 对无 max-width 的纯 stretch
/// 双 auto 块已被自身 ratio 线缩坏（b.width=floor），真 stretch 宽须溯父链取）。
fn walk(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, parent_cw: Option<f32>) {
    // R4076（css-sizing-4 §4.2 "specified but indefinite"）：float 盒 height:100% 在
    // indefinite CB 下不可解析——高由 min-height 地板撑起（b.height>0），但 shrink-to-fit
    // 宽塌 0；transferred min-width = main×ratio 需要传递到宽（block-aspect-ratio-025：
    // `float:left; aspect-ratio:1/1; height:100%; min-height:100px` 应 100×100，ZW 0×100）。
    // 仅 float（width 真 indefinite）：height 百分比在 definite-CB 块上已解析，不得反推宽。
    if let Some(id) = b.node_id
        && let Some(style) = styles.get(&id)
        && matches!(b.writing_mode, WritingModeValue::HorizontalTb)
        && let Some(ratio) = style.aspect_ratio.filter(|&r| r > 0.0)
        && matches!(style.display, DisplayValue::Block | DisplayValue::FlowRoot)
        && !b.is_replaced
        && !b.is_flex_grid_item
        && !b.is_absolute
        && !b.is_fixed
        && matches!(style.width, LengthValue::Auto)
        && matches!(style.height, LengthValue::Percentage(_))
        && !matches!(style.float, FloatValue::None)
    {
        let main = b.height - b.padding_top - b.padding_bottom - b.border_top - b.border_bottom;
        let transferred_w = main * ratio;
        if main > 0.5 && transferred_w > b.width + 0.5 {
            let frame = b.padding_left + b.padding_right + b.border_left + b.border_right;
            b.width = transferred_w + frame;
            b.content_width = transferred_w;
        }
    }
    // k213（css-sizing-4 §4.1/§4.2/§4.4）：border-box 非替换块 + CSS 声明比 + frame——
    // ratio-dependent 轴自动尺寸 = determined 轴 used border-box 传递（裸 <ratio> 随
    // box-sizing = border 单位；auto <ratio> 恒 content 单位），结果 floor content≥0。
    // 三形：(a) width definite：h = used_w（taffy 钳 max-width + floor 后终值）传递钳
    // max-height；(b) height definite：w = used_h 传递钳 max-width（taffy width=stretch
    // 需收缩）；(c) 双 auto：taffy 终宽传递钳 max-height，max 实际裁剪时宽按钳后高回传
    // （#12 h 400→钳 20→floor 40→w 40×2=80）。Chrome headless oracle 钉死
    // （box-sizing-squashed 5 div：#10 40×2=80、#11 25→floor 40、#12 80、#14 40/0.5=80、
    // #16 40/0.5=80）。R3994 content 口径不达 frame（#11 got 45 根因），本臂先行接管
    // 并跳过其双 auto 臂；float 域留 R4076。kill-switch 同 `ZW_AR_TRANSFER=0`。
    // https://drafts.csswg.org/css-sizing-4/#aspect-ratio
    let mut k213_c_handled = false;
    if let Some(id) = b.node_id
        && let Some(style) = styles.get(&id)
        && matches!(b.writing_mode, WritingModeValue::HorizontalTb)
        && let Some(ratio) = style.aspect_ratio.filter(|&r| r > 0.0)
        && matches!(style.display, DisplayValue::Block | DisplayValue::FlowRoot)
        && !b.is_replaced
        && !b.is_flex_grid_item
        && !b.is_absolute
        && !b.is_fixed
        && matches!(style.float, FloatValue::None)
        && matches!(
            style.box_sizing,
            zero_style_system::property::types::BoxSizingValue::BorderBox
        )
    {
        let fx = b.padding_left + b.padding_right + b.border_left + b.border_right;
        let fy = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
        if fx > 0.5 || fy > 0.5 {
            let content_scope = style.aspect_ratio_auto;
            let w_def = resolve_definite(&style.width);
            let h_def = resolve_definite(&style.height);
            let max_w = resolve_definite(&style.max_width);
            let max_h = resolve_definite(&style.max_height);
            let to_h = |w_border: f32| -> f32 {
                if content_scope {
                    ((w_border - fx).max(0.0) / ratio) + fy
                } else {
                    w_border / ratio
                }
            };
            let to_w = |h_border: f32| -> f32 {
                if content_scope {
                    ((h_border - fy).max(0.0) * ratio) + fx
                } else {
                    h_border * ratio
                }
            };
            match (w_def, h_def) {
                // (a)：宽轴 determined（taffy 已终），高传递钳 max-height（内容最小
                // 高保留，R3994 同语义）。
                (Some(_), None) => {
                    let target = to_h(b.width)
                        .min(max_h.unwrap_or(f32::INFINITY))
                        .max(fy)
                        .max(b.content_height + fy);
                    if (b.height - target).abs() > 0.5 {
                        b.content_height = (target - fy).max(0.0);
                        b.height = target;
                    }
                }
                // (b)：高轴 determined，宽传递钳 max-width（stretch 收缩）。
                (None, Some(_)) => {
                    let target = to_w(b.height).min(max_w.unwrap_or(f32::INFINITY)).max(fx);
                    if (b.width - target).abs() > 0.5 {
                        b.content_width = (target - fx).max(0.0);
                        b.width = target;
                    }
                }
                // (c)：双 auto——有 max-width 时 taffy 终宽即真 used（钳 + floor 已
                // 就）；无 max-width 时 taffy 已被自身 ratio 线缩坏，真 stretch 宽溯父
                // 内容宽。高传递钳 max-height；max 实际裁剪（target < raw）时宽按钳
                // 后高回传。
                (None, None) => {
                    let w_src = match parent_cw {
                        Some(cw) if max_w.is_none() => cw - b.margin_left - b.margin_right,
                        _ => b.width,
                    };
                    let raw_h = to_h(w_src);
                    let target = raw_h
                        .min(max_h.unwrap_or(f32::INFINITY))
                        .max(fy)
                        .max(b.content_height + fy);
                    if (b.height - target).abs() > 0.5 {
                        b.content_height = (target - fy).max(0.0);
                        b.height = target;
                    }
                    if max_h.is_some() && target < raw_h - 0.5 {
                        let w2 = to_w(target).min(max_w.unwrap_or(f32::INFINITY)).max(fx);
                        if (b.width - w2).abs() > 0.5 {
                            b.content_width = (w2 - fx).max(0.0);
                            b.width = w2;
                        }
                    }
                    k213_c_handled = true;
                }
                _ => {}
            }
        }
    }
    if !k213_c_handled
        && let Some(id) = b.node_id
        && let Some(style) = styles.get(&id)
        && matches!(b.writing_mode, WritingModeValue::HorizontalTb)
        && let Some(ratio) = style.aspect_ratio.filter(|&r| r > 0.0)
        && matches!(style.display, DisplayValue::Block | DisplayValue::FlowRoot)
        && !b.is_replaced
        && !b.is_flex_grid_item
        && !b.is_absolute
        && !b.is_fixed
        && matches!(style.width, LengthValue::Auto)
        && matches!(style.height, LengthValue::Auto)
    {
        let frame = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
        let content_w = (b.width - b.padding_left - b.padding_right - b.border_left - b.border_right).max(0.0);
        // 传递高 = content 宽 / ratio（css-sizing-4：ratio 作用在 box-sizing 指定盒，
        // content-box 默认下按 content 宽传 content 高）。传递值与现有高取大者——
        // 内容（子块流）高于传递值时以内容为准（§4.1 automatic minimum 的近似，
        // 精确 min-content 测量为 RFC 域）；taffy 塌 0 时传递值生效。
        let transferred = content_w / ratio;
        let target = transferred.max(b.content_height);
        if (b.height - (target + frame)).abs() > 0.5 && content_w > 0.5 {
            b.content_height = target;
            b.height = target + frame;
        }
    }

    // R4986（css-sizing-4 §4.2 transferred size suggestion·vertical 写入模式臂）：
    // vertical 容器 plain block + definite 块轴（vertical 下块轴 = 物理宽）+ Auto 内联轴
    // （物理高）+ AR——taffy 已按 ratio 传递高（block-aspect-ratio-017：w:100 + AR 2/1
    // → h=50），但不与内容内联尺寸取大：子 h:100 的 inline extent（child bottom 100）
    // 未参与 max → 应 100×100（内容胜出，§4.1 automatic minimum 近似同上方水平臂）。
    // 块轴沿物理 x：内联轴（y）生长不推挤沿块轴排列的兄弟，无需位移。滚动容器
    // （overflow 非 visible）无 content-based minimum（R3765 同语义），保持 taffy 传递值。
    // https://drafts.csswg.org/css-sizing-4/#aspect-ratio-auto-sizes
    if let Some(id) = b.node_id
        && let Some(style) = styles.get(&id)
        && b.writing_mode.is_vertical_block_flow()
        && let Some(ratio) = style.aspect_ratio.filter(|&r| r > 0.0)
        && matches!(style.display, DisplayValue::Block | DisplayValue::FlowRoot)
        && !b.is_replaced
        && !b.is_flex_grid_item
        && !b.is_absolute
        && !b.is_fixed
        && resolve_definite(&style.width).is_some()
        && matches!(style.height, LengthValue::Auto)
        && matches!(style.overflow_x, OverflowValue::Visible)
        && matches!(style.overflow_y, OverflowValue::Visible)
    {
        let frame_h = b.padding_left + b.padding_right + b.border_left + b.border_right;
        let frame_v = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
        let content_w = (b.width - frame_h).max(0.0);
        let transferred = content_w / ratio;
        // child.y 相对父内容盒；仅 in-flow 子参与内容底边（float/abspos 不撑内联轴）。
        let child_bottom = b
            .children
            .iter()
            .filter(|c| !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None))
            .map(|c| c.y + c.height)
            .fold(0.0_f32, f32::max);
        let target = transferred.max(child_bottom).max(b.content_height);
        if target + frame_v > b.height + 0.5 {
            b.content_height = target;
            b.height = target + frame_v;
        }
    }
    // R4152（css-sizing-4 §4.1 automatic content-based minimum）：flex/grid 容器
    // definite inline size + AR + Auto block size——R3912 tree build 期按 transferred
    // 写死 taffy size.height（040：w:100 + AR 2/1 → 50），内容高于传递值时（item
    // h:100 in-flow）§4.1 内容最小尺寸不被 transferred 钳——chromium 容器高 = 内容
    // 100。本臂对齐既有块级臂语义：target = max(transferred, content_height)。
    if let Some(id) = b.node_id
        && let Some(style) = styles.get(&id)
        && matches!(b.writing_mode, WritingModeValue::HorizontalTb)
        && let Some(ratio) = style.aspect_ratio.filter(|&r| r > 0.0)
        && matches!(
            style.display,
            DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
        )
        && !b.is_replaced
        && !b.is_absolute
        && !b.is_fixed
        && resolve_definite(&style.width).is_some()
        && matches!(style.height, LengthValue::Auto)
    {
        let main = resolve_definite(&style.width).unwrap_or(0.0);
        let frame_v = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
        // content_height 以容器内容盒顶为原点；无子内容时 R3912 的 transferred 保持。
        let transferred = main / ratio;
        let content = b.children.iter().map(|c| c.y + c.height).fold(0.0_f32, f32::max);
        // R4152b：max-height 上限参与——CSS2 §10.4 max 胜过内容/transferred
        //（flex-aspect-ratio-043/044：max-block-size:100px 钳内容 200 → 容器 100）。
        let target = transferred
            .max(content)
            .min(resolve_definite(&style.max_height).unwrap_or(f32::INFINITY));
        if content > transferred + 0.5 && (b.height - (target + frame_v)).abs() > 0.5 {
            b.content_height = target;
            b.height = target + frame_v;
        }
    }
    for child in &mut b.children {
        let cw = b.width
            - b.padding_left
            - b.padding_right
            - b.border_left
            - b.border_right
            - child.margin_left
            - child.margin_right;
        walk(child, styles, Some(cw));
    }
}

/// 定值 real length 解析（Px/Em/Rem/Ch；Auto/百分比/关键字 → None）。
fn resolve_definite(value: &LengthValue) -> Option<f32> {
    match value {
        LengthValue::Auto | LengthValue::Percentage(_) | LengthValue::MinContent | LengthValue::MaxContent => None,
        LengthValue::Px(v) if *v == f64::INFINITY => None,
        other => {
            let px = zero_style_system::computed::resolve_length(other, 16.0, None, None);
            px.is_finite().then_some(px.max(0.0) as f32)
        }
    }
}

/// R4185（css-flexbox-1 §algo-cross-line step 4）：单行 flex 容器的 line cross 钳制——
/// 「If the flex container is single-line, then clamp the line's cross-size to be within
/// the container's computed min and max cross sizes」。
///
/// taffy 0.12.1 对 row 方向单行 flex 不做该钳制：容器 max-height:200 被遵守（容器盒
/// 200），但 stretch 对齐的 item（cross Auto）保持内容高 402 溢出容器（flexbox-single-line-
/// clamp-1 ref：panel 应 200，tall-child 400 定高溢出）。本 pass 在布局后对最终
/// LayoutBox 收缩 stretch 对齐 item 的 border-box 高到钳制 line cross（= 容器 content-box
/// max-height 减 item 自身 margin）——定高 item（tall-child height:400）不动（spec：
/// 钳制的是 line，非 item 的 definite cross）。
///
/// 范围限定：row/row-reverse（column 的 cross=inline 轴，taffy 已正确，-2/-3 现绿）；
/// flex_wrap: Nowrap（wrap 按 line 各自钳制，未建线模型）；水平书写模式；
/// max-height definite（Px/可解析长度）；仅收缩（item 高 ≤ 钳制值不动）。
///
/// kill-switch `ZW_FLEX_LINE_CLAMP=0`。
pub(crate) fn clamp_single_line_flex_cross(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    if std::env::var("ZW_FLEX_LINE_CLAMP").as_deref() == Ok("0") {
        return;
    }
    walk_flex_cross(root, styles);
}

fn walk_flex_cross(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    if let Some(id) = b.node_id
        && let Some(style) = styles.get(&id)
        && matches!(b.writing_mode, WritingModeValue::HorizontalTb)
        && matches!(style.display, DisplayValue::Flex | DisplayValue::InlineFlex)
        && matches!(
            style.flex_direction,
            FlexDirectionValue::Row | FlexDirectionValue::RowReverse
        )
        && matches!(style.flex_wrap, FlexWrapValue::Nowrap)
        && matches!(
            style.align_items,
            AlignmentValue::Auto | AlignmentValue::Normal | AlignmentValue::Stretch
        )
    {
        let max_cross = match &style.max_height {
            LengthValue::Auto
            | LengthValue::Percentage(_)
            | LengthValue::MinContent
            | LengthValue::MaxContent
            | LengthValue::FitContent(_) => None,
            LengthValue::Px(p) if *p == f64::INFINITY => None,
            other => {
                let fs = zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None);
                let px = zero_style_system::computed::resolve_length(other, fs, None, None);
                (px.is_finite() && px > 0.0).then_some(px as f32)
            }
        };
        if let Some(max_cross) = max_cross {
            if std::env::var("ZW_DBG4185").is_ok() {
                eprintln!(
                    "DBG4185 container={:?} max_cross={} children={}",
                    b.node_id,
                    max_cross,
                    b.children.len()
                );
            }
            for c in b.children.iter_mut() {
                let in_flow = !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None);
                if !in_flow || c.is_replaced {
                    continue;
                }
                let self_stretch = c.node_id.and_then(|cid| styles.get(&cid)).is_some_and(|s| {
                    matches!(
                        s.align_self,
                        AlignmentValue::Auto | AlignmentValue::Normal | AlignmentValue::Stretch
                    )
                }) || {
                    // LayoutBox 无 align_self 快照时的保守回退：item 样式缺失按 stretch。
                    c.node_id.and_then(|cid| styles.get(&cid)).is_none()
                };
                let definite_cross = c
                    .node_id
                    .and_then(|cid| styles.get(&cid))
                    .is_some_and(|s| !matches!(s.height, LengthValue::Auto));
                if self_stretch && !definite_cross && c.height > max_cross + 0.5 {
                    let target = (max_cross - c.margin_top - c.margin_bottom).max(0.0);
                    if target > 0.5 {
                        let frame_v = c.padding_top + c.padding_bottom + c.border_top + c.border_bottom;
                        c.height = target;
                        c.content_height = (target - frame_v).max(0.0);
                    }
                }
            }
        }
    }
    for c in b.children.iter_mut() {
        walk_flex_cross(c, styles);
    }
}

/// R4995（css-flexbox §4.5 + css-sizing-4 §4.1/§4.2·026 Blink 实证矩阵）：column AR
/// 条目 transferred max 钳制 + auto-ratio content-box base——后置于全部增高类 pass
/// （R1743 回填/R1492 位移），读回填终值收口。
///
/// final = min( max(floor, base), max )：
/// - floor = 回填后 laid 高（min-height:auto 时 = 内容驱动值；min-*:0 时 = 0）；
/// - base：plain <ratio> = border-box cross / ratio（25×8=200）；auto <ratio> =
///   content-box cross / ratio + pad_v（(25-15)/19+10 = 200，Blink base quirk
///   ——auto 关键字使 ratio 仅入 content sizing，与 R4992 矩阵同源）；
/// - max：definite max-width → plain = max_w / ratio；auto = (max_w-pad_h)/ratio + pad_v。
///
/// 026 八案全过验算（510/475→200 等）。仅 column 父 + 非替换 + height auto + 水平域；
/// cross 走 CSS 链（definite width + min/max 钳）。kill-switch `ZW_AR_COL_CLAMP=0`。
pub(crate) fn clamp_flex_ar_column_transferred_max(
    root: &mut LayoutBox,
    parent_style: Option<&ComputedStyle>,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    use zero_css_parser::values::{DisplayValue, FlexDirectionValue, LengthValue};
    if std::env::var("ZW_AR_COL_CLAMP").as_deref() == Ok("0") {
        return;
    }
    for child in root.children.iter_mut() {
        let my_style = child.node_id.and_then(|id| styles.get(&id));
        if let Some(ps) = parent_style
            && matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex)
            && matches!(
                ps.flex_direction,
                FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
            )
            && let Some(style) = my_style
            && let Some(ratio) = style.aspect_ratio.filter(|&r| r > 0.0)
            && matches!(style.height, LengthValue::Auto)
            && !child.is_replaced
            && !child.is_absolute
            && !child.is_fixed
            && matches!(child.writing_mode, WritingModeValue::HorizontalTb)
        {
            let css_pref = resolve_definite(&style.width);
            let css_min = resolve_definite(&style.min_width);
            let css_max = resolve_definite(&style.max_width);
            let mut cross_border = css_pref.unwrap_or(0.0);
            if let Some(mn) = css_min {
                cross_border = cross_border.max(mn);
            }
            if let Some(mx) = css_max {
                cross_border = cross_border.min(mx);
            }
            let pad_v = child.padding_top + child.padding_bottom;
            let pad_h = child.padding_left + child.padding_right;
            let base_main = if style.aspect_ratio_auto {
                ((cross_border - pad_h).max(0.0)) / ratio + pad_v
            } else {
                cross_border / ratio
            };
            let max_main = css_max.map(|mw| {
                if style.aspect_ratio_auto {
                    ((mw - pad_h).max(0.0)) / ratio + pad_v
                } else {
                    mw / ratio
                }
            });
            // floor：min-*:auto 时 laid 高即内容驱动 floor；显式零（min-height:0）不设
            // floor（但 auto-ratio 的 base 仍生效——Blink 实证 026 case 5 min-height:0 → 200）。
            let min_h_auto = matches!(style.min_height, LengthValue::Auto);
            let floor_main = if min_h_auto { child.height } else { 0.0 };
            let mut target = floor_main.max(base_main);
            if let Some(mm) = max_main {
                target = target.min(mm);
            }
            if target > 0.5 && (child.height - target).abs() > 0.5 {
                child.height = target;
                child.content_height = (target - pad_v).max(0.0);
            }
        }
        let child_style = child.node_id.and_then(|id| styles.get(&id));
        let child_is_column_flex = child_style.is_some_and(|s| {
            matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                && matches!(
                    s.flex_direction,
                    FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
                )
        });
        clamp_flex_ar_column_transferred_max(child, if child_is_column_flex { child_style } else { None }, styles);
    }
}

/// R5061（css-sizing-4 §aspect-ratio-minimum + CSS2 §10.4）：**definite-width** plain
/// block + ar 的传递高 max-height 终值钳——taffy 0.12 对定宽 + ar 的块高传递不经
/// max_size 钳（aspect-ratio-block-039：w:100 + ar 1/2 + max-height:100 + 内容 200 →
/// 100×200 溢出；应 100×100——definite max-height 胜过 automatic content-based
/// minimum）。须在全部可能改写 auto 块高的后处理（auto-height 重算/内容收缩等）
/// **之后**运行（transfer 内联时会被后续 pass 复写回 200）。box-sizing 口径与
/// converter/taffy 同源：content-box（默认）cap 钳 content 盒（总高 cap + frame）；
/// border-box cap 钳边盒。fieldset 排除：其块高由 form 域 machinery 管理（内容高
/// 语义，无 ar 的配对 ref 页同值），钳制会破坏页面对称性（fieldset-element-002）。
/// kill-switch 同 `ZW_AR_TRANSFER=0`。
pub(crate) fn clamp_ar_definite_width_max_height(
    root: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    if std::env::var("ZW_AR_TRANSFER").as_deref() == Ok("0") {
        return;
    }
    walk_clamp(root, doc, styles);
}

fn is_fieldset_element(node_id: Option<NodeId>, doc: &zero_dom::Document) -> bool {
    node_id.is_some_and(|id| {
        doc.get(id)
            .is_some_and(|node| matches!(&node.kind, zero_dom::NodeKind::Element(e) if e.local_name() == "fieldset"))
    })
}

fn walk_clamp(b: &mut LayoutBox, doc: &zero_dom::Document, styles: &HashMap<NodeId, ComputedStyle>) {
    if let Some(id) = b.node_id
        && let Some(style) = styles.get(&id)
        && matches!(b.writing_mode, WritingModeValue::HorizontalTb)
        && style.aspect_ratio.is_some()
        && matches!(style.display, DisplayValue::Block | DisplayValue::FlowRoot)
        && !b.is_replaced
        && !b.is_flex_grid_item
        && !b.is_absolute
        && !b.is_fixed
        && !is_fieldset_element(b.node_id, doc)
        && resolve_definite(&style.width).is_some()
        && matches!(style.height, LengthValue::Auto)
        && let Some(cap) = resolve_definite(&style.max_height)
    {
        let frame = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
        let cap_full = if matches!(
            style.box_sizing,
            zero_style_system::property::types::BoxSizingValue::BorderBox
        ) {
            cap
        } else {
            cap + frame
        };
        if b.height > cap_full + 0.5 {
            b.height = cap_full;
            b.content_height = (cap_full - frame).max(0.0);
        }
    }
    for child in &mut b.children {
        walk_clamp(child, doc, styles);
    }
}

/// k227（css-sizing-4 §4.1 约束零消解 + CSS2 §10.4 min 胜 max）：替换元素零
/// preferred/cap 槽（width/height/max-* 任一声明 Px(0)）终值窄臂。inline atomic
/// replaced 的几何由 inline finalization 从 taffy/attr 层回填，step 5a.1.6 的
/// stretch-fit walk 早于该回填被绕过（replaced-element-043 27 红勘形实证）——
/// 本 pass 与 R5061 同位，在全部几何 pass 之后、LayoutResult 前运行。
/// 解式＝「轴解析＋钳＋两步单向消解＋每步重钳」（w→h→w 链，R3800 表同构；每步
/// 重钳对轴 floor/cap＝min 胜 max：min-width:N × max-height:0 → w=clamp(0,N,∞)=N）。
/// 覆写门＝解含零轴（043 页 48 案谱锚：27 红全有零轴、21 绿全无——绿域静默零
/// P2F）。min 槽零不触发（min-width:0＝初始值无约束，floor 链解 0 会打回
/// min-0 独案 exp 15×8 绿源）。kill-switch `ZW_K227_ZERO_CONSTRAINT=0`。
pub(crate) fn resolve_replaced_zero_constraints(
    root: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    replaced_intrinsic: &HashMap<NodeId, (f32, f32)>,
) {
    if std::env::var("ZW_K227_ZERO_CONSTRAINT").as_deref() == Ok("0") {
        return;
    }
    walk_zero(root, styles, replaced_intrinsic);
}

const K227_EPS: f32 = 0.01;

fn walk_zero(
    b: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    replaced_intrinsic: &HashMap<NodeId, (f32, f32)>,
) {
    if let Some(id) = b.node_id
        && let Some(style) = styles.get(&id)
        && b.is_replaced
        && matches!(b.float, zero_css_parser::values::FloatValue::None)
        && !b.is_absolute
        && !b.is_fixed
        && !b.is_flex_grid_item
        && matches!(b.writing_mode, WritingModeValue::HorizontalTb)
        && style.aspect_ratio.is_some_and(|r| r.is_finite() && r > 0.0)
    {
        let zero_slot =
            |v: &zero_css_parser::values::LengthValue| matches!(v, LengthValue::Px(p) if p.is_finite() && *p == 0.0);
        // 内容关键字槽（min/max 尺寸）域让位：kw 的 floor/cap 语义（css-sizing-3 §5.2
        // transferred＋csswg #12333）须按固有宽/声明比传送，本 pass 的 px-only 口径把
        // kw floor 解 0（R5048：canvas 100×50 + w:max-content + h:0 + min-h:max-content
        // ＋ar 1 → 0×0 踩掉 k218 权威臂已解 100×100）。带 kw 槽的形 k218（gate 含
        // replaced＋任一槽 kw，先于本 pass 终化）已终权，此处跳过不重解。
        let has_kw_slot = |v: &zero_css_parser::values::LengthValue| {
            matches!(
                v,
                LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
            )
        };
        if (zero_slot(&style.width)
            || zero_slot(&style.height)
            || zero_slot(&style.max_width)
            || zero_slot(&style.max_height))
            && !has_kw_slot(&style.min_width)
            && !has_kw_slot(&style.min_height)
            && !has_kw_slot(&style.max_width)
            && !has_kw_slot(&style.max_height)
        {
            let frame_w = (b.width - b.content_width).max(0.0);
            let frame_h = (b.height - b.content_height).max(0.0);
            let border_sizing = matches!(
                style.box_sizing,
                zero_style_system::property::types::BoxSizingValue::BorderBox
            );
            // 声明 px → content 口径（border-box 折叠；非有限 px＝无约束哨兵返 None）。
            let px_content = |v: &LengthValue, frame: f32| -> Option<f32> {
                match v {
                    LengthValue::Px(p) if p.is_finite() => {
                        let c = if border_sizing { *p as f32 - frame } else { *p as f32 };
                        Some(c.max(0.0))
                    }
                    _ => None,
                }
            };
            let clamp_axis = |v: f32, f: f32, c: Option<f32>| {
                let v = v.max(f);
                match c {
                    Some(c) => v.min(c.max(f)),
                    None => v,
                }
            };
            let fw = px_content(&style.min_width, frame_w).unwrap_or(0.0);
            let fh = px_content(&style.min_height, frame_h).unwrap_or(0.0);
            let cw = px_content(&style.max_width, frame_w);
            let ch = px_content(&style.max_height, frame_h);
            let ratio = style.aspect_ratio.unwrap_or(1.0);
            // 轴基础值：preferred 声明 → 单向 transfer → attr 固有兜底（CSS 声明比
            // 优先 attr 比——ratio 即声明比，兜底 h=iw/ratio）。
            let mut w0 = px_content(&style.width, frame_w);
            let mut h0 = px_content(&style.height, frame_h);
            if w0.is_none() && h0.is_none() {
                if let Some(&(iw, ih)) = replaced_intrinsic.get(&id) {
                    if iw > 0.0 && ih > 0.0 {
                        w0 = Some(iw);
                        h0 = Some(iw / ratio);
                    }
                }
            } else if w0.is_none() {
                w0 = Some(ratio * h0.unwrap_or(0.0));
            } else if h0.is_none() {
                h0 = Some(w0.unwrap_or(0.0) / ratio);
            }
            let w1 = clamp_axis(w0.unwrap_or(0.0), fw, cw);
            let h1 = clamp_axis(h0.unwrap_or(0.0), fh, ch);
            // 两步单向消解（声明 px definite 轴不接收传值）：w 钳后传 h，h 再钳后
            // 传 w，每步重钳对轴 floor/cap（min 胜 max）。
            let w_autoish = !matches!(style.width, LengthValue::Px(_));
            let h_autoish = !matches!(style.height, LengthValue::Px(_));
            let h2 = if h_autoish { clamp_axis(w1 / ratio, fh, ch) } else { h1 };
            let w2 = if w_autoish { clamp_axis(h2 * ratio, fw, cw) } else { w1 };
            if w2 <= K227_EPS || h2 <= K227_EPS {
                let new_w = w2 + frame_w;
                let new_h = h2 + frame_h;
                if (b.width - new_w).abs() > K227_EPS || (b.height - new_h).abs() > K227_EPS {
                    b.width = new_w;
                    b.content_width = w2.max(0.0);
                    b.height = new_h;
                    b.content_height = h2.max(0.0);
                }
            }
        }
    }
    for child in &mut b.children {
        walk_zero(child, styles, replaced_intrinsic);
    }
}

#[cfg(test)]
mod r5061_tests {
    use super::*;
    use zero_dom::NodeKind;

    /// block-aspect-ratio-039 同构：定宽 + ar + definite max-height 胜过内容最小高。
    #[test]
    fn r5061_ar_definite_max_height_clamps_block_height() {
        let html = r#"<body>
            <div id="t" style="background: green; width: 100px; aspect-ratio: 1 / 2; max-height: 100px;">
                <div style="height:200px;"></div>
            </div>
        </body>"#;
        let b = layout_target(html, "t");
        // 无钳时 = max(传递 200, 内容 200)；钳后 100×100。
        assert!(
            (b.height - 100.0).abs() < 0.5,
            "definite max-height 应钳传递高至 100，实际 {}",
            b.height
        );
    }

    /// content-box（默认）带 frame：cap 钳 content 盒，总高 = cap + frame（taffy 同款
    /// 口径，fieldset-element-002 形态——既有绿不因本 pass 误钳变小）。
    #[test]
    fn r5061_content_box_cap_adds_frame() {
        let html = r#"<body>
            <div id="t" style="width: 100px; aspect-ratio: 1 / 2; max-height: 100px; padding: 10px; border: 5px solid;">
                <div style="height:300px;"></div>
            </div>
        </body>"#;
        let b = layout_target(html, "t");
        assert!(
            (b.height - 130.0).abs() < 0.5,
            "content-box cap 应钳 content 100 + frame 30 = 130，实际 {}",
            b.height
        );
    }

    /// border-box 带 frame：cap 钳边盒总高（css-ui-3 box-sizing 语义反侧）。
    #[test]
    fn r5061_border_box_cap_is_total() {
        let html = r#"<body>
            <div id="t" style="box-sizing: border-box; width: 100px; aspect-ratio: 1 / 2; max-height: 100px; padding: 10px; border: 5px solid;">
                <div style="height:300px;"></div>
            </div>
        </body>"#;
        let b = layout_target(html, "t");
        assert!(
            (b.height - 100.0).abs() < 0.5,
            "border-box cap 应钳总高至 100，实际 {}",
            b.height
        );
    }

    /// fieldset 排除（fieldset-element-002 页面对称性）：fieldset 块高由 form 域
    /// machinery 管理（内容高语义，ref 侧无 ar 页面同值），max-height 钳不参与——
    /// 否则仅 ar 侧被钳、ref 侧保持内容高 → 配对页失衡（82.87 vs 24 失配 1.15%）。
    #[test]
    fn r5061_fieldset_keeps_content_height() {
        let html = r#"<body><form><fieldset id="t" style="inline-size: 200px; aspect-ratio: 20 / 1; max-block-size: 20px; background: yellow;">
            <legend style="background: black; color: white; padding: 3px 6px;">Choose one item:</legend>
            <input type="radio" id="item1" name="item"><label for="item1">item 1</label><br/>
            <input type="radio" id="item2" name="item"><label for="item2">item 2</label><br/>
            <input type="radio" id="item3" name="item"><label for="item3">item 3</label>
        </fieldset></form></body>"#;
        let b = layout_target(html, "t");
        // R5147 行高整数化：legend + 3 行 radio 从 18.624/行（≈81.9）变 18/行（=80 恰达界）。
        assert!(
            b.height >= 79.0,
            "fieldset 内容高语义应保持（不被 max-height 钳），实际 {}",
            b.height
        );
    }

    fn layout_target(html: &str, id: &str) -> LayoutBox {
        let doc = zero_dom::parse_html(html);
        let mut sys = zero_style_system::StyleSystem::new();
        sys.set_viewport(800.0, 600.0);
        let styles = sys.compute_styles(&doc, &[]);
        let mut engine = crate::engine::LayoutEngine::new(800.0, 600.0);
        let result = engine.compute(&doc, &styles);
        fn find<'a>(id: &str, doc: &zero_dom::Document, b: &'a LayoutBox) -> Option<&'a LayoutBox> {
            if let Some(nid) = b.node_id
                && let Some(n) = doc.get(nid)
                && let NodeKind::Element(e) = &n.kind
                && e.get_attribute("id").as_deref() == Some(id)
            {
                return Some(b);
            }
            b.children.iter().find_map(|c| find(id, doc, c))
        }
        find(id, &doc, &result.root).expect("target found").clone()
    }
}

/// k213（css-sizing-4 §4.1/§4.2/§4.4 + css-sizing-3 §5.3 content floor）：box-sizing
/// ×aspect-ratio 传递钉测。操作数/结果均按 box-sizing 指定盒 + content floor；
/// 期望值 = Chrome headless 16/16 oracle（box-sizing-squashed/dimensions WPT 逐案
/// 算术还原）。
#[cfg(test)]
mod k213_tests {
    use super::*;
    use zero_dom::NodeKind;

    fn layout_target(html: &str, id: &str) -> LayoutBox {
        let doc = zero_dom::parse_html(html);
        let mut sys = zero_style_system::StyleSystem::new();
        sys.set_viewport(800.0, 600.0);
        let styles = sys.compute_styles(&doc, &[]);
        let mut engine = crate::engine::LayoutEngine::new(800.0, 600.0);
        let result = engine.compute(&doc, &styles);
        fn find<'a>(id: &str, doc: &zero_dom::Document, b: &'a LayoutBox) -> Option<&'a LayoutBox> {
            if let Some(nid) = b.node_id
                && let Some(n) = doc.get(nid)
                && let NodeKind::Element(e) = &n.kind
                && e.get_attribute("id").as_deref() == Some(id)
            {
                return Some(b);
            }
            b.children.iter().find_map(|c| find(id, doc, c))
        }
        find(id, &doc, &result.root).expect("target found").clone()
    }

    const SQUASHED: &str = "box-sizing: border-box; border: 20px solid blue; display: block;";

    fn assert_size(html: &str, w: f32, h: f32) {
        let b = layout_target(html, "t");
        assert!(
            (b.width - w).abs() < 0.5 && (b.height - h).abs() < 0.5,
            "应 {w}x{h}，实际 {}x{}",
            b.width,
            b.height
        );
    }

    /// squashed #1：w 50px（border-box）→ h = 50/2 = 25 → floor content 0 → 40。
    #[test]
    fn k213_img_w_def_floors_transferred_h() {
        let html = format!(
            r#"<body><img id="t" src="x.png" width="20" height="50" style="{} aspect-ratio: 2 / 1; width: 50px; height: auto"></body>"#,
            SQUASHED
        );
        assert_size(&html, 50.0, 40.0);
    }

    /// squashed #2：h 20px → content floor → used 40 → w = 40×2 = 80（操作数 =
    /// floor 后 used 尺寸，非指定值 20）。
    #[test]
    fn k213_img_h_def_transfers_from_used() {
        let html = format!(
            r#"<body><img id="t" src="x.png" width="20" height="50" style="{} aspect-ratio: 2 / 1; width: auto; height: 20px"></body>"#,
            SQUASHED
        );
        assert_size(&html, 80.0, 40.0);
    }

    /// squashed #3：width = hint 20 钳 max 50 → floor 40；h = 40/2 = 20 → floor 40。
    #[test]
    fn k213_img_attr_max_w_driver() {
        let html = format!(
            r#"<body><img id="t" src="x.png" width="20" height="50" style="{} aspect-ratio: 2 / 1; max-width: 50px; height: auto"></body>"#,
            SQUASHED
        );
        assert_size(&html, 40.0, 40.0);
    }

    /// squashed #6：w 20px（1/2 竖比）→ floor 40；h = 40×2 = 80。
    #[test]
    fn k213_img_w_def_vertical_ratio() {
        let html = format!(
            r#"<body><img id="t" src="x.png" width="20" height="50" style="{} aspect-ratio: 1 / 2; height: auto; width: 20px"></body>"#,
            SQUASHED
        );
        assert_size(&html, 40.0, 80.0);
    }

    /// replaced-element-037 回归守卫：无 CSS aspect-ratio（auto 自然比域）不走本刀，
    /// R4165 attr+frame 语义保持——attr 200×100 + border-box + padding-top 50 →
    /// 总 200×150。
    #[test]
    fn k213_no_css_ratio_keeps_r4165_attr_frame() {
        let html = r#"<body><img id="t" src="x.svg" width="200" height="100" style="box-sizing: border-box; padding-top: 50px; height: auto; display: block;"></body>"#;
        assert_size(html, 200.0, 150.0);
    }

    /// squashed #10 div：h 20px → floor 40；w = 40×2 = 80（stretch 收缩）。
    #[test]
    fn k213_div_h_def_transfers_w() {
        let html = format!(
            r#"<body><div id="t" style="{} aspect-ratio: 2 / 1; width: auto; height: 20px"></div></body>"#,
            SQUASHED
        );
        assert_size(&html, 80.0, 40.0);
    }

    /// squashed #11 div：w auto → taffy 终宽 50（stretch 钳 max-width）；h = 50/2 =
    /// 25 → floor 40（R3994 content 口径 got 45 的根因修正）。
    #[test]
    fn k213_div_dual_auto_maxw_border_scope() {
        let html = format!(
            r#"<body><div id="t" style="{} aspect-ratio: 2 / 1; max-width: 50px; height: auto"></div></body>"#,
            SQUASHED
        );
        assert_size(&html, 50.0, 40.0);
    }

    /// squashed #12 div：w auto（stretch 800）→ h = 400 钳 max-height 20 → floor 40
    /// → 宽回传 40×2 = 80。
    #[test]
    fn k213_div_maxh_clip_retransfers_w() {
        let html = format!(
            r#"<body><div id="t" style="{} aspect-ratio: 2 / 1; width: auto; max-height: 20px"></div></body>"#,
            SQUASHED
        );
        assert_size(&html, 80.0, 40.0);
    }

    /// squashed #14 div（1/2 竖比）：w 20px → floor 40；h = 40/0.5 = 80。
    #[test]
    fn k213_div_w_def_vertical_ratio() {
        let html = format!(
            r#"<body><div id="t" style="{} aspect-ratio: 1 / 2; height: auto; width: 20px"></div></body>"#,
            SQUASHED
        );
        assert_size(&html, 40.0, 80.0);
    }

    /// squashed #16 div（1/2 竖比）：w auto 钳 max-width 20 → floor 40；h = 40/0.5 = 80。
    #[test]
    fn k213_div_maxw_clipped_w_vertical_ratio() {
        let html = format!(
            r#"<body><div id="t" style="{} aspect-ratio: 1 / 2; height: auto; max-width: 20px"></div></body>"#,
            SQUASHED
        );
        assert_size(&html, 40.0, 80.0);
    }
}
