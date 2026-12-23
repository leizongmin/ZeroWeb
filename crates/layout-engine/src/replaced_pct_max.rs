//! 替换元素百分比 `max-width`：min-content 贡献与钳宽后的高度回传。
//!
//! CSS2 §10.4 / css-sizing-3：百分比 max-width 相对包含块解析。包含块不定宽时
//! 该百分比是循环的，带 `width:auto` 的替换元素可以把 used 宽收到 0，因此
//! min-content 贡献为 0（Chrome：`width:min-content` 包 `img { max-width:100% }`
//! 得到 0×0）。定宽后再按 max-width 钳宽，高度仍为 auto 时按固有比回传。
//!
//! 文章页 `#footer` 是 flex：右栏二维码 `max-width:100%` 若仍按固有宽 258 计入
//! min-content，右栏撑到约 284，左栏只剩约 468，二维码也不缩小。
//!
//! kill-switch：`ZW_REPLACED_PCT_MAX_WIDTH=0` 回退旧行为。

use std::collections::HashMap;
use std::sync::LazyLock;

use zero_css_parser::values::{AlignmentValue, DisplayValue, FlexDirectionValue, FloatValue, LengthValue};
use zero_dom::{Document, NodeId};
use zero_style_system::ComputedStyle;

use crate::types::LayoutBox;

static ENABLED: LazyLock<bool> = LazyLock::new(|| std::env::var("ZW_REPLACED_PCT_MAX_WIDTH").as_deref() != Ok("0"));

/// 百分比 max-width 替换元素收缩臂是否启用。
pub(crate) fn replaced_pct_max_width_enabled() -> bool {
    *ENABLED
}

/// `width:auto` 且 `max-width` 为百分比。
pub(crate) fn cyclic_percent_max_width(style: &ComputedStyle) -> bool {
    matches!(style.width, LengthValue::Auto) && matches!(style.max_width, LengthValue::Percentage(_))
}

/// IFC 收集到的替换元素 used 尺寸：按容器宽解析百分比 max-width。
///
/// `container_width <= 0` 是 min-content 测量（IFC 用 0 宽强制原子独占一行）。
/// 此时循环百分比把 auto 宽贡献收成 0。容器宽有限且为正时钳 used 宽；高度为
/// auto 且有正比例时按钳后宽回传高度。无穷宽（max-content）不解析百分比。
pub(crate) fn clamp_ifc_replaced_percent_max_width(
    w: &mut f32,
    h: &mut f32,
    style: &ComputedStyle,
    container_width: f32,
    ratio: Option<f32>,
) {
    if !replaced_pct_max_width_enabled() {
        return;
    }
    let LengthValue::Percentage(pct) = style.max_width else {
        return;
    };
    if !pct.is_finite() || pct < 0.0 {
        return;
    }
    let height_auto = matches!(style.height, LengthValue::Auto);
    if container_width <= 0.0 {
        if matches!(style.width, LengthValue::Auto) {
            *w = 0.0;
        }
        return;
    }
    if !container_width.is_finite() {
        return;
    }
    let cap = container_width * (pct as f32) / 100.0;
    if *w > cap + 0.01 {
        *w = cap.max(0.0);
        if height_auto && let Some(r) = ratio.filter(|r| r.is_finite() && *r > 0.0) {
            *h = (*w / r).max(0.0);
        }
    }
}

/// 最终盒几何：定宽包含块上把仍大于百分比 max-width 的替换盒钳下来，并在
/// 高度 auto 时按固有比回传。只在被钳盒的祖先链上把后续兄弟上移、把 auto 高
/// 收到内容底。不按子盒底回缩普通段落：行内文本不在子盒里。
///
/// 必须在 inline finalization 之后跑：IFC 会按 fragment 回写替换盒宽高，只改
/// taffy 会被盖回固有高。
pub(crate) fn apply_replaced_percent_max_width_boxes(
    root: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    intrinsic: &HashMap<NodeId, (f32, f32)>,
) {
    if !replaced_pct_max_width_enabled() {
        return;
    }
    walk_clamp(root, doc, styles, intrinsic, None);
}

/// 返回本盒或后代是否因百分比 max-width 变矮。
fn walk_clamp(
    b: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    intrinsic: &HashMap<NodeId, (f32, f32)>,
    parent_content_width: Option<f32>,
) -> bool {
    let content_w = b.content_width;
    let row_flex = is_row_flex(b, styles);
    let mut descendant_shrunk = false;
    let child_count = b.children.len();
    for i in 0..child_count {
        let old_h = b.children[i].height;
        let old_bottom = b.children[i].y + old_h;
        if walk_clamp(&mut b.children[i], doc, styles, intrinsic, Some(content_w)) {
            descendant_shrunk = true;
            let new_h = b.children[i].height;
            // row flex 的 item 并排，不按块流把后续兄弟上移。
            if !row_flex && new_h + 0.5 < old_h {
                let delta = old_h - new_h;
                for later in b.children.iter_mut().skip(i + 1) {
                    if in_flow(later) && later.y + 0.5 >= old_bottom {
                        later.y -= delta;
                    }
                }
            }
        }
    }
    let self_shrunk = clamp_replaced_box(b, doc, styles, intrinsic, parent_content_width);
    if descendant_shrunk {
        shrink_clamped_ancestors(b, styles, row_flex);
    }
    descendant_shrunk || self_shrunk
}

fn clamp_replaced_box(
    b: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    intrinsic: &HashMap<NodeId, (f32, f32)>,
    parent_content_width: Option<f32>,
) -> bool {
    let Some(id) = b.node_id else {
        return false;
    };
    let Some(style) = styles.get(&id) else {
        return false;
    };
    if !b.is_replaced {
        return false;
    }
    let LengthValue::Percentage(pct) = style.max_width else {
        return false;
    };
    if !pct.is_finite() || pct < 0.0 {
        return false;
    }
    let Some(cb) = parent_content_width.filter(|w| w.is_finite() && *w > 0.0) else {
        return false;
    };
    let frame_w = b.border_left + b.border_right + b.padding_left + b.padding_right;
    let frame_h = b.border_top + b.border_bottom + b.padding_top + b.padding_bottom;
    let used_content_w = (b.width - frame_w).max(0.0);
    let cap = cb * (pct as f32) / 100.0;
    let old_h = b.height;
    if used_content_w > cap + 0.5 {
        let new_w = cap + frame_w;
        b.width = new_w;
        b.content_width = cap.max(0.0);
        if matches!(style.height, LengthValue::Auto)
            && let Some(ratio) = ratio_of(id, style, doc, intrinsic)
        {
            let new_h = (cap / ratio).max(0.0) + frame_h;
            b.height = new_h;
            b.content_height = (cap / ratio).max(0.0);
        }
    } else if matches!(style.height, LengthValue::Auto)
        && let Some(&(iw, ih)) = intrinsic.get(&id)
        && iw > 0.5
        && ih > 0.5
        && used_content_w + 0.5 < iw
        && ((b.height - frame_h) - ih).abs() < 1.0
        && let Some(ratio) = ratio_of(id, style, doc, intrinsic)
    {
        // 宽已被 taffy/IFC 钳住，高仍停在固有高。
        let content_h = (used_content_w / ratio).max(0.0);
        b.height = content_h + frame_h;
        b.content_height = content_h;
    }
    b.height + 0.5 < old_h
}

fn shrink_clamped_ancestors(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, row_flex: bool) {
    if row_flex {
        shrink_row_flex_after_clamp(b, styles);
        return;
    }
    if is_grid_container(b, styles) || !b.declared_height_auto || b.is_replaced {
        return;
    }
    // flex item 的交叉尺寸可能是 stretch；有块级子时收到内容高，交给 flex 容器再取 max。
    if b.is_flex_grid_item && !has_in_flow_block_child(b) {
        return;
    }
    shrink_to_in_flow_children(b);
}

fn shrink_row_flex_after_clamp(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    // css-flexbox-1 §9.4：auto 交叉尺寸取各 line 上 item 的最大外尺寸。
    // 先把 stretch 过的 auto 高 item 收到内容，再按 align-items 拉回 line。
    // https://www.w3.org/TR/css-flexbox-1/#algo-cross-line
    for item in &mut b.children {
        if !in_flow(item) || !item.declared_height_auto || !has_in_flow_block_child(item) {
            continue;
        }
        shrink_to_in_flow_children(item);
    }
    if !b.declared_height_auto {
        return;
    }
    let mut line = 0.0f32;
    for item in &b.children {
        if in_flow(item) {
            line = line.max(item.y + item.height + item.margin_bottom);
        }
    }
    if line <= 0.0 {
        return;
    }
    let stretch = b.node_id.and_then(|id| styles.get(&id)).is_none_or(|s| {
        matches!(
            s.align_items,
            AlignmentValue::Stretch | AlignmentValue::Normal | AlignmentValue::Auto
        )
    });
    if stretch {
        for item in &mut b.children {
            if in_flow(item) && item.declared_height_auto && item.height + 0.5 < line - item.y {
                let new_h = (line - item.y).max(item.height);
                let frame = item.height - item.content_height;
                item.height = new_h;
                item.content_height = (new_h - frame).max(0.0);
            }
        }
    }
    let new_h = b.content_y + line + b.padding_bottom + b.border_bottom;
    if new_h + 0.5 < b.height {
        b.content_height = line;
        b.height = new_h;
    }
}

fn shrink_to_in_flow_children(b: &mut LayoutBox) {
    let Some(bottom) = in_flow_children_bottom(b) else {
        return;
    };
    if bottom + 0.5 < b.content_height {
        b.content_height = bottom;
        b.height = b.content_y + b.content_height + b.padding_bottom + b.border_bottom;
    }
}

fn in_flow_children_bottom(b: &LayoutBox) -> Option<f32> {
    let mut bottom = 0.0f32;
    let mut any = false;
    for child in &b.children {
        if !in_flow(child) {
            continue;
        }
        any = true;
        bottom = bottom.max(child.y + child.height + child.margin_bottom);
    }
    any.then_some(bottom)
}

fn has_in_flow_block_child(b: &LayoutBox) -> bool {
    b.children
        .iter()
        .any(|c| in_flow(c) && (c.is_block_level || c.is_replaced))
}

fn in_flow(b: &LayoutBox) -> bool {
    !b.is_absolute && !b.is_fixed && matches!(b.float, FloatValue::None)
}

fn is_row_flex(b: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    b.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
        matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex)
            && matches!(
                s.flex_direction,
                FlexDirectionValue::Row | FlexDirectionValue::RowReverse
            )
    })
}

fn is_grid_container(b: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    b.node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.display, DisplayValue::Grid | DisplayValue::InlineGrid))
}

fn ratio_of(id: NodeId, style: &ComputedStyle, doc: &Document, intrinsic: &HashMap<NodeId, (f32, f32)>) -> Option<f32> {
    if let Some(r) = style.aspect_ratio.filter(|r| r.is_finite() && *r > 0.0) {
        return Some(r);
    }
    if let Some(&(w, h)) = intrinsic.get(&id)
        && w > 0.0
        && h > 0.0
    {
        return Some(w / h);
    }
    let elem = doc.get(id).and_then(|n| match &n.kind {
        zero_dom::NodeKind::Element(e) => Some(e),
        _ => None,
    })?;
    let aw = elem
        .get_attribute("width")
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| *v > 0.0)?;
    let ah = elem
        .get_attribute("height")
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| *v > 0.0)?;
    Some(aw / ah)
}
