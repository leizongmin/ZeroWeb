//! CSS Inline Layout 3 `text-box-trim` / `text-box-edge` 布局后处理 pass。
//!
//! 在 `compute_final_inline_layouts` 之后执行，对声明了 `text-box-trim` 的块容器及其
//! 符合规范传播条件的后代行盒执行首行块起始侧（`trim-start`）与末行块结束侧（`trim-end`）
//! 裁剪，并把实际高度缩减沿自动高度祖先块容器向上回传、上移后续同级兄弟盒。
//!
//! https://drafts.csswg.org/css-inline-3/#text-box-trim
//! https://drafts.csswg.org/css-inline-3/#text-box-edge

use std::collections::HashMap;

use zero_css_parser::values::{ClearValue, FloatValue, LengthValue};
use zero_dom::{Document, NodeId};
use zero_style_system::{
    ComputedStyle, DisplayValue, FontSizeAdjustMetric, TextBoxEdgeValue, TextBoxTrimValue, TextEdgeOver, TextEdgeUnder,
    WritingModeValue,
};

use crate::inline::{FontMetricProviderHandle, resolve_font_metrics};
use crate::types::{InlineLayoutLine, LayoutBox};

/// 块容器自上而下传播的 `text-box-trim` 状态。
#[derive(Debug, Clone, Copy, Default)]
struct TrimContext {
    /// 祖先要求裁剪块起始侧（首行）。
    trim_start: bool,
    /// 祖先要求裁剪块结束侧（末行）。
    trim_end: bool,
    /// 当前继承生效的 `text-box-edge`（用于无自身样式的匿名分裂盒）。
    inherited_edge: TextBoxEdgeValue,
}

/// 对布局树应用 CSS Inline Layout 3 `text-box-trim` / `text-box-edge` 裁剪。
///
/// 无任何非行内元素声明非 `none` 的 `text-box-trim` 时立即早退（零开销、零回归）。
pub(crate) fn apply_text_box_trim(
    root: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    metric_provider: Option<&FontMetricProviderHandle>,
) {
    // OPTIMIZATION: 绝大多数页面未声明 text-box-trim，O(N) 预扫描早退，零额外开销。
    if !styles
        .values()
        .any(|s| s.text_box_trim != TextBoxTrimValue::None && !matches!(s.display, DisplayValue::Inline))
    {
        return;
    }
    let _ = walk_box(root, TrimContext::default(), doc, styles, metric_provider, false, 0.0);
}

/// 判断子盒是否处于正常文档流内（排除 absolute/fixed/float 及被 line-clamp 隐藏的盒）。
#[inline]
fn is_in_flow_child(child: &LayoutBox) -> bool {
    !child.is_absolute && !child.is_fixed && child.float == FloatValue::None && !child.line_clamp_hidden
}

/// 判断一行行盒是否为“可见格式化行”（非空 / 非不可见行盒）。
///
/// https://drafts.csswg.org/css-inline-3/#invisible-line-boxes
fn is_visible_line(line: &InlineLayoutLine) -> bool {
    if line.fragments.is_empty() {
        return false;
    }
    line.fragments
        .iter()
        .any(|f| f.width > 0.0 || f.text.chars().any(|c| !c.is_whitespace()))
}

/// 判断容器在 DOM 直系子节点中是否包含带 `clear` 的 `<br>`（如 `text-box-trim-float-clear-br-002`）。
fn has_clearing_br_child(node_id: Option<NodeId>, doc: &Document, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    let Some(id) = node_id else {
        return false;
    };
    doc.children_slice(id).iter().any(|&cid| {
        matches!(
            doc.get(cid).map(|n| &n.kind),
            Some(zero_dom::NodeKind::Element(el)) if el.tag_name().eq_ignore_ascii_case("br")
        ) && styles.get(&cid).is_some_and(|s| s.clear != ClearValue::None)
    })
}

/// 判断容器是否拥有至少一行可见格式化行。
fn has_visible_lines(box_node: &LayoutBox) -> bool {
    box_node
        .inline_layout
        .as_ref()
        .is_some_and(|lines| lines.iter().any(is_visible_line))
}

/// 判断子盒是否为空的匿名 R109 行内分裂占位盒（空白文本产生的不可见行盒包装器）。
///
/// 规范要求不可见行盒不阻断 `text-box-trim` 传播，而显式空元素（如 `<div></div>`）
/// 则会阻断传播。
fn is_empty_anon_split(box_node: &LayoutBox) -> bool {
    box_node.is_r109_split && box_node.children.is_empty() && !has_visible_lines(box_node)
}

/// 解析容器用于 `text-box-trim` 的 `(over_above_baseline, under_below_baseline)` 距离（px）。
///
/// https://drafts.csswg.org/css-inline-3/#typedef-text-edge
fn compute_edge_distances(
    style: Option<&ComputedStyle>,
    edge: TextBoxEdgeValue,
    fallback_font_size: f32,
    fallback_is_ahem: bool,
    metric_provider: Option<&FontMetricProviderHandle>,
) -> (f32, f32) {
    let (font_size, is_ahem, font_family) = if let Some(s) = style {
        let (fs, _) = resolve_font_metrics(Some(s));
        let ahem = s
            .font_family
            .iter()
            .any(|f| f.trim_matches(['"', '\'']).eq_ignore_ascii_case("ahem"));
        (fs, ahem, s.font_family.as_slice())
    } else {
        (fallback_font_size, fallback_is_ahem, &[][..])
    };

    // 优先使用 FontMetricProvider 提供的真实字体度量（覆盖 @font-face webfont 与显式平台字体）。
    let (font_ascent, font_descent) = if let Some(lm) = metric_provider.and_then(|p| {
        p.downloaded_line_metrics(font_family, font_size)
            .or_else(|| p.line_metrics(font_family, font_size))
    }) {
        if lm.ascent > 0.0 {
            (lm.ascent, lm.descent.abs())
        } else if is_ahem {
            (font_size * 0.8, font_size * 0.2)
        } else {
            (font_size * 0.928, font_size * 0.236)
        }
    } else if is_ahem {
        (font_size * 0.8, font_size * 0.2)
    } else {
        (font_size * 0.928, font_size * 0.236)
    };

    let cap_height = metric_provider
        .and_then(|p| p.font_metric_aspect(font_family, FontSizeAdjustMetric::CapHeight))
        .filter(|&r| r > 0.0)
        .map(|r| r * font_size)
        .unwrap_or(if is_ahem { font_size * 0.8 } else { font_size * 0.7 });

    let ex_height = metric_provider
        .and_then(|p| p.font_metric_aspect(font_family, FontSizeAdjustMetric::ExHeight))
        .filter(|&r| r > 0.0)
        .map(|r| r * font_size)
        .unwrap_or(if is_ahem { font_size * 0.8 } else { font_size * 0.5 });

    let (over, under) = edge.effective_edges();
    let over_dist = match over {
        TextEdgeOver::Text | TextEdgeOver::Ideographic | TextEdgeOver::IdeographicInk => font_ascent,
        TextEdgeOver::Cap => cap_height,
        TextEdgeOver::Ex => ex_height,
    };
    let under_dist = match under {
        TextEdgeUnder::Text | TextEdgeUnder::Ideographic | TextEdgeUnder::IdeographicInk => font_descent,
        TextEdgeUnder::Alphabetic => 0.0,
    };
    (over_dist, under_dist)
}

/// 解析块容器的 `min-height` / `max-height` 像素约束（仅确定 `Px` 值；非 `Px` 返回 `None`）。
fn resolve_height_bounds(style: Option<&ComputedStyle>) -> (Option<f32>, Option<f32>) {
    let Some(s) = style else {
        return (None, None);
    };
    let min_h = match s.min_height {
        LengthValue::Px(v) if v.is_finite() && v > 0.0 => Some(v as f32),
        _ => None,
    };
    let max_h = match s.max_height {
        LengthValue::Px(v) if v.is_finite() && v >= 0.0 => Some(v as f32),
        _ => None,
    };
    (min_h, max_h)
}

/// 根据盒的 `height` / `min-height` / `max-height` 规则，应用内部高度缩减并返还实际高度变化。
///
/// https://drafts.csswg.org/css-inline-3/#text-box-trim
/// 确定高度（`height: 120px`）不被裁剪改变，但内部行盒仍被裁剪；
/// `auto` 高度遵循 `min-height` / `max-height` 钳位。
fn apply_box_height_reduction(
    box_node: &mut LayoutBox,
    style: Option<&ComputedStyle>,
    inner_delta: f32,
    natural_trimmed_content_height: Option<f32>,
    min_clearance_content_height: f32,
) -> f32 {
    let is_auto_height = box_node.declared_height_auto || box_node.fragment_node_ids.is_some();
    if !is_auto_height || box_node.calc_size_slot_height || box_node.has_size_containment {
        return 0.0;
    }
    let old_content_h = box_node.content_height;
    let (min_h, max_h) = resolve_height_bounds(style);

    let mut target_h = match natural_trimmed_content_height {
        Some(nat) => nat.max(0.0),
        None => (old_content_h - inner_delta).max(0.0),
    };
    if min_clearance_content_height > 0.0 {
        target_h = target_h.max(min_clearance_content_height);
    }
    if let Some(mh) = min_h {
        target_h = target_h.max(mh);
    }
    if let Some(mh) = max_h {
        target_h = target_h.min(mh);
    }

    let actual_delta = old_content_h - target_h;
    if actual_delta.abs() < 1e-4 {
        return 0.0;
    }
    box_node.content_height = target_h;
    box_node.height = (box_node.height - actual_delta).max(0.0);
    actual_delta
}

/// 递归遍历布局盒，执行 `text-box-trim` 传播与裁剪，返回该盒对外展示的高度缩减量（正值表示变矮）。
///
/// `check_intervening_bp` 区分父盒是否已在本节点之上：非根节点若有非零上/下 border 或 padding，
/// 则阻断祖先传来的对应侧裁剪（`border-padding-002..004`），但不阻断节点自身的 `text-box-trim`
/// （`border-padding-001`）。
fn walk_box(
    box_node: &mut LayoutBox,
    incoming: TrimContext,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    metric_provider: Option<&FontMetricProviderHandle>,
    check_intervening_bp: bool,
    preceding_float_bottom: f32,
) -> f32 {
    let style = box_node.node_id.and_then(|id| styles.get(&id));

    // 中间节点自身的非零 border/padding 阻断祖先传来的对应侧裁剪（CSS Inline 3 §4.1）。
    let mut prop_start = incoming.trim_start;
    let mut prop_end = incoming.trim_end;
    if check_intervening_bp {
        if box_node.border_top > 0.0 || box_node.padding_top > 0.0 {
            prop_start = false;
        }
        if box_node.border_bottom > 0.0 || box_node.padding_bottom > 0.0 {
            prop_end = false;
        }
    }

    // 匿名 R109 分裂行内片段借用父元素 node_id，不重复读取父元素自身 text-box-trim
    //（否则非首/末分裂片段会被重复裁剪，如 not-at-page-edges-002-print）。
    let is_anon_fragment = box_node.fragment_node_ids.is_some();
    let own_trim = if is_anon_fragment {
        TextBoxTrimValue::None
    } else {
        style.map(|s| s.text_box_trim).unwrap_or(TextBoxTrimValue::None)
    };
    let active_start = prop_start || own_trim.trims_start();
    let active_end = prop_end || own_trim.trims_end();

    // multicol 容器的 stored inline_layout 按多列交错打包，暂跳过以免破坏列内 y 偏移
    //（FIXME: 按列首/末行独立处理 multicol text-box-trim）。
    if box_node.is_multicol {
        return 0.0;
    }

    let effective_edge = style.map(|s| s.text_box_edge).unwrap_or(incoming.inherited_edge);

    // 独立处理所有 out-of-flow 子盒（absolute/fixed/float）：它们不接收也不阻断祖先裁剪，
    // 但自身仍可声明 text-box-trim。
    for child in &mut box_node.children {
        if !is_in_flow_child(child) && !child.line_clamp_hidden {
            let oof_ctx = TrimContext {
                trim_start: false,
                trim_end: false,
                inherited_edge: effective_edge,
            };
            let _ = walk_box(child, oof_ctx, doc, styles, metric_provider, false, 0.0);
        }
    }

    // 情况 1：当前盒拥有存储的 IFC 行盒且不含块级流内子盒（纯叶块容器或匿名行内分裂片段）。
    // 若容器同时是 R109 分裂壳或包含块级流内子盒（如 block-in-inline / 嵌套列表 <li>X<ul>...），
    // 必须走下方块级子盒递归，避免把分裂子盒误当作行内子盒平移或遗漏末尾分裂片段。
    let has_in_flow_block_children = box_node
        .children
        .iter()
        .any(|c| is_in_flow_child(c) && (c.is_block_level || c.fragment_node_ids.is_some()));
    let is_r109_shell = box_node.is_r109_split && !is_anon_fragment;
    let has_lines = has_visible_lines(box_node);
    if has_lines && !has_in_flow_block_children && !is_r109_shell {
        if !active_start && !active_end {
            return 0.0;
        }
        // 目前裁剪实现覆盖水平书写模式；垂直书写模式暂保持原样（FIXME: vertical-lr/rl 列轴裁剪）。
        if box_node.writing_mode != WritingModeValue::HorizontalTb {
            return 0.0;
        }
        let min_clearance_h = if preceding_float_bottom > 0.0
            && (box_node.had_clearance || has_clearing_br_child(box_node.node_id, doc, styles))
        {
            (preceding_float_bottom - box_node.y - box_node.border_top - box_node.padding_top).max(0.0)
        } else {
            0.0
        };
        return trim_ifc_box(
            box_node,
            style,
            effective_edge,
            active_start,
            active_end,
            metric_provider,
            min_clearance_h,
        );
    }

    // 情况 2：无可见行盒的容器 —— 递归处理正常流内子盒。
    if box_node.children.is_empty() {
        return 0.0;
    }

    // flex / grid 容器不把祖先的 text-box-trim 跨容器边界下传（CSS Inline 3 §4.1：
    // 仅在块容器与其块级流内子盒之间传播；flex/grid 项由自身决定）。
    let is_block_propagation_container = style.is_none_or(|s| {
        !matches!(
            s.display,
            DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
        )
    });

    // 收集流内且非空匿名分裂的子盒索引。
    let flow_indices: Vec<usize> = box_node
        .children
        .iter()
        .enumerate()
        .filter(|(_, c)| is_in_flow_child(c) && !is_empty_anon_split(c))
        .map(|(i, _)| i)
        .collect();

    if flow_indices.is_empty() {
        return 0.0;
    }

    let first_flow = flow_indices[0];
    let last_flow = *flow_indices.last().unwrap();

    let mut total_delta = 0.0_f32;
    let mut max_float_bottom = 0.0_f32;
    for (idx, child) in box_node.children.iter_mut().enumerate() {
        if child.float != FloatValue::None {
            max_float_bottom = max_float_bottom.max(child.y + child.height + child.margin_bottom);
            continue;
        }
        if !is_in_flow_child(child) {
            continue;
        }
        // 上移位于已裁剪兄弟之后的流内兄弟盒。
        if total_delta.abs() > 1e-4 {
            child.y -= total_delta;
        }
        if is_empty_anon_split(child) {
            continue;
        }

        let child_ctx = if is_block_propagation_container {
            TrimContext {
                trim_start: active_start && idx == first_flow,
                trim_end: active_end && idx == last_flow,
                inherited_edge: effective_edge,
            }
        } else {
            TrimContext {
                trim_start: false,
                trim_end: false,
                inherited_edge: effective_edge,
            }
        };

        let child_delta = walk_box(child, child_ctx, doc, styles, metric_provider, true, max_float_bottom);
        total_delta += child_delta;
    }

    if total_delta.abs() < 1e-4 {
        return 0.0;
    }

    apply_box_height_reduction(box_node, style, total_delta, None, 0.0)
}

/// 对持有存储 IFC `inline_layout` 的水平书写容器执行首/末行裁剪并同步内部 inline 子盒坐标。
fn trim_ifc_box(
    box_node: &mut LayoutBox,
    style: Option<&ComputedStyle>,
    edge: TextBoxEdgeValue,
    trim_start: bool,
    trim_end: bool,
    metric_provider: Option<&FontMetricProviderHandle>,
    min_clearance_h: f32,
) -> f32 {
    let Some(lines) = box_node.inline_layout.as_mut() else {
        return 0.0;
    };

    let Some(first_idx) = lines.iter().position(is_visible_line) else {
        return 0.0;
    };
    let Some(last_idx) = lines.iter().rposition(is_visible_line) else {
        return 0.0;
    };

    let sample_frag = lines[first_idx].fragments.first();
    let fallback_fs = sample_frag.map(|f| f.font_size).unwrap_or(16.0);
    let fallback_ahem = sample_frag.is_some_and(|f| f.is_ahem);

    let (over_dist, under_dist) = compute_edge_distances(style, edge, fallback_fs, fallback_ahem, metric_provider);

    let delta_start = if trim_start {
        let first = &lines[first_idx];
        let raw = first.baseline_y - over_dist;
        // 允许裁剪多余 leading，同时防止首行高度翻负。
        raw.min(first.height)
    } else {
        0.0
    };

    let delta_end = if trim_end {
        let last = &lines[last_idx];
        let below_baseline = last.height - last.baseline_y;
        let raw = below_baseline - under_dist;
        let max_trim = if first_idx == last_idx {
            (last.height - delta_start).max(0.0)
        } else {
            last.height
        };
        raw.min(max_trim)
    } else {
        0.0
    };

    if delta_start.abs() < 1e-4 && delta_end.abs() < 1e-4 {
        return 0.0;
    }

    // 1. 裁剪首行块起始侧，并上移后续所有行盒。
    if delta_start.abs() >= 1e-4 {
        let first = &mut lines[first_idx];
        first.height = (first.height - delta_start).max(0.0);
        first.baseline_y -= delta_start;
        first.ascent -= delta_start;
        for frag in &mut first.fragments {
            frag.y -= delta_start;
            frag.baseline_y -= delta_start;
        }
        for line in &mut lines[first_idx + 1..] {
            line.y -= delta_start;
        }
    }

    // 2. 裁剪末行块结束侧，并上移其后不可见占位行。
    if delta_end.abs() >= 1e-4 {
        let last = &mut lines[last_idx];
        last.height = (last.height - delta_end).max(0.0);
        last.descent -= delta_end;
        for line in &mut lines[last_idx + 1..] {
            line.y -= delta_end;
        }
    }

    // 自然裁剪后内容高度：取最后一个可见行的底边（避免末尾不可见空行撑大容器高度）。
    let natural_content_h = lines[last_idx].y + lines[last_idx].height;

    // 3. 同步容器内流内行内子盒（如 span 背景/canvas/inline-block）与虚拟片段包围盒的 y 偏移。
    if delta_start.abs() >= 1e-4 {
        for child in &mut box_node.children {
            if is_in_flow_child(child) {
                child.y -= delta_start;
                if let Some((ry, rh)) = child.inline_reported_rect {
                    child.inline_reported_rect = Some((ry - delta_start, rh));
                }
            }
        }
        if let Some(bboxes) = box_node.virtual_wrapper_frag_bboxes.as_mut() {
            for bbox in bboxes.values_mut() {
                bbox.1 -= delta_start;
            }
        }
    }

    let delta_total = delta_start + delta_end;
    apply_box_height_reduction(box_node, style, delta_total, Some(natural_content_h), min_clearance_h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::InlineLayoutFragment;
    use zero_style_system::TextBoxEdgeValue;

    fn make_ahem_line(y: f32, line_height: f32, font_size: f32) -> InlineLayoutLine {
        let half_leading = (line_height - font_size) / 2.0;
        let ascent = half_leading + font_size * 0.8;
        let descent = half_leading + font_size * 0.2;
        InlineLayoutLine {
            y,
            height: line_height,
            baseline_y: ascent,
            ascent,
            descent,
            fragments: vec![InlineLayoutFragment {
                x: 0.0,
                y: 0.0,
                width: font_size * 4.0,
                height: line_height,
                font_size,
                is_ahem: true,
                is_ahem_font: true,
                text: "xxxx".to_string(),
                source: None,
                letter_spacing: 0.0,
                node_id: None,
                baseline_y: ascent,
            }],
        }
    }

    fn make_ahem_style(font_size: f64, trim: TextBoxTrimValue, edge: TextBoxEdgeValue) -> ComputedStyle {
        let mut s = ComputedStyle::default();
        s.display = DisplayValue::Block;
        s.font_family = vec!["Ahem".to_string()];
        s.font_size = LengthValue::Px(font_size);
        s.text_box_trim = trim;
        s.text_box_edge = edge;
        s
    }

    fn make_box(node_id: Option<NodeId>, width: f32, height: f32) -> LayoutBox {
        let mut b = LayoutBox::default();
        b.node_id = node_id;
        b.width = width;
        b.height = height;
        b.content_width = width;
        b.content_height = height;
        b
    }

    #[test]
    fn test_trim_both_ahem_two_lines_with_own_border() {
        // border-padding-001 语义：20px/60px Ahem 两行 + 自身 10px border →
        // 内容从 120px 裁掉上下各 20px half-leading 变为 80px，总高 100px。
        let mut doc = zero_dom::Document::new();
        let nid = doc.create_element("div");
        let mut styles = HashMap::new();
        styles.insert(
            nid,
            make_ahem_style(20.0, TextBoxTrimValue::TrimBoth, TextBoxEdgeValue::Auto),
        );

        let mut root = make_box(Some(nid), 100.0, 140.0);
        root.border_top = 10.0;
        root.border_bottom = 10.0;
        root.content_height = 120.0;
        root.declared_height_auto = true;
        root.inline_layout = Some(vec![make_ahem_line(0.0, 60.0, 20.0), make_ahem_line(60.0, 60.0, 20.0)]);

        apply_text_box_trim(&mut root, &doc, &styles, None);

        assert!((root.content_height - 80.0).abs() < 0.01);
        assert!((root.height - 100.0).abs() < 0.01);
        let lines = root.inline_layout.as_ref().unwrap();
        assert!((lines[0].height - 40.0).abs() < 0.01);
        assert!((lines[0].baseline_y - 16.0).abs() < 0.01);
        assert!((lines[1].y - 40.0).abs() < 0.01);
        assert!((lines[1].height - 40.0).abs() < 0.01);
    }

    #[test]
    fn test_intervening_padding_blocks_ancestor_trim_only() {
        let mut doc = zero_dom::Document::new();
        let outer_id = doc.create_element("div");
        let inner_id = doc.create_element("div");
        let mut styles = HashMap::new();
        styles.insert(
            outer_id,
            make_ahem_style(20.0, TextBoxTrimValue::TrimBoth, TextBoxEdgeValue::Auto),
        );
        styles.insert(
            inner_id,
            make_ahem_style(20.0, TextBoxTrimValue::None, TextBoxEdgeValue::Auto),
        );

        let mut inner = make_box(Some(inner_id), 100.0, 70.0);
        inner.padding_top = 10.0;
        inner.content_height = 60.0;
        inner.declared_height_auto = true;
        inner.inline_layout = Some(vec![make_ahem_line(0.0, 60.0, 20.0)]);

        let mut outer = make_box(Some(outer_id), 100.0, 70.0);
        outer.content_height = 70.0;
        outer.declared_height_auto = true;
        outer.children.push(inner);

        apply_text_box_trim(&mut outer, &doc, &styles, None);

        // inner.padding_top 阻断了祖先的 trim-start，但未阻断 trim-end（裁掉底部 20px）。
        let inner = &outer.children[0];
        assert!((inner.content_height - 40.0).abs() < 0.01);
        assert!((outer.content_height - 50.0).abs() < 0.01);
        let line = &inner.inline_layout.as_ref().unwrap()[0];
        assert!((line.baseline_y - 36.0).abs() < 0.01); // 未裁顶部
        assert!((line.height - 40.0).abs() < 0.01); // 裁掉底部 20px
    }

    #[test]
    fn test_empty_block_blocks_trim_start_and_oof_does_not() {
        let mut doc = zero_dom::Document::new();
        let outer_id = doc.create_element("div");
        let oof_id = doc.create_element("div");
        let empty_id = doc.create_element("div");
        let text_id = doc.create_element("div");
        let mut styles = HashMap::new();
        styles.insert(
            outer_id,
            make_ahem_style(20.0, TextBoxTrimValue::TrimStart, TextBoxEdgeValue::Auto),
        );
        styles.insert(
            oof_id,
            make_ahem_style(20.0, TextBoxTrimValue::None, TextBoxEdgeValue::Auto),
        );
        styles.insert(
            empty_id,
            make_ahem_style(20.0, TextBoxTrimValue::None, TextBoxEdgeValue::Auto),
        );
        styles.insert(
            text_id,
            make_ahem_style(20.0, TextBoxTrimValue::None, TextBoxEdgeValue::Auto),
        );

        let mut oof = make_box(Some(oof_id), 10.0, 10.0);
        oof.is_absolute = true;
        let empty = make_box(Some(empty_id), 100.0, 0.0);
        let mut text = make_box(Some(text_id), 100.0, 60.0);
        text.content_height = 60.0;
        text.declared_height_auto = true;
        text.inline_layout = Some(vec![make_ahem_line(0.0, 60.0, 20.0)]);

        let mut outer = make_box(Some(outer_id), 100.0, 60.0);
        outer.content_height = 60.0;
        outer.declared_height_auto = true;
        outer.children = vec![oof, empty, text];

        apply_text_box_trim(&mut outer, &doc, &styles, None);
        // 显式空块阻断了 trim-start，text 保持 60px 不变。
        assert!((outer.children[2].content_height - 60.0).abs() < 0.01);

        // 移除空块后，仅剩 abspos 在前 —— abspos 不阻断 trim-start，text 裁剪为 40px！
        outer.children.remove(1);
        apply_text_box_trim(&mut outer, &doc, &styles, None);
        assert!((outer.children[1].content_height - 40.0).abs() < 0.01);
        assert!((outer.content_height - 40.0).abs() < 0.01);
    }

    #[test]
    fn test_definite_height_and_min_max_height() {
        let mut doc = zero_dom::Document::new();
        let nid = doc.create_element("div");
        let mut styles = HashMap::new();
        let mut s = make_ahem_style(100.0, TextBoxTrimValue::TrimBoth, TextBoxEdgeValue::Auto);
        s.height = LengthValue::Px(120.0);
        styles.insert(nid, s);

        let mut box_node = make_box(Some(nid), 200.0, 120.0);
        box_node.content_height = 120.0;
        box_node.declared_height_auto = false;
        box_node.inline_layout = Some(vec![make_ahem_line(0.0, 200.0, 100.0)]);

        apply_text_box_trim(&mut box_node, &doc, &styles, None);
        // 确定高度保持 120px，但内部首行基线已上移 50px（130 → 80）。
        assert!((box_node.height - 120.0).abs() < 0.01);
        let line = &box_node.inline_layout.as_ref().unwrap()[0];
        assert!((line.baseline_y - 80.0).abs() < 0.01);
        assert!((line.height - 100.0).abs() < 0.01);
    }
}
