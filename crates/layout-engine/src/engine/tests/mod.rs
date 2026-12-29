use super::*;
use crate::types::LayoutBox;
use zero_css_parser::values::DisplayValue;
use zero_css_parser::values::LengthValue;
use zero_dom::Document;
use zero_dom::NodeId;
use zero_style_system::{ComputedStyle, StyleSystem};

fn layout_wpt_floats_page(src: &str) -> (std::sync::Arc<LayoutBox>, HashMap<NodeId, ComputedStyle>) {
    let doc = zero_dom::parse_html(src);
    let css = src
        .split_once("<style type=\"text/css\">")
        .and_then(|(_, style)| style.split_once("</style>"))
        .map(|(css, _)| css)
        .expect("float fixture must contain a stylesheet");
    let sheets = [zero_css_parser::Parser::parse_stylesheet(css)];
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &sheets);
    let mut engine = crate::engine::LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    (result.root, styles)
}

pub(super) fn make_style_with_display(display: DisplayValue, width: f64, height: f64) -> ComputedStyle {
    let mut style = ComputedStyle::default();
    style.display = display;
    if width > 0.0 {
        style.width = LengthValue::Px(width);
    }
    if height > 0.0 {
        style.height = LengthValue::Px(height);
    }
    style
}

/// 创建 html > body 容器，返回 (doc, body_id)。
pub(super) fn make_doc_with_body() -> (Document, NodeId) {
    let mut doc = Document::new();
    let root = doc.root();
    let html = doc.create_element("html");
    doc.append_child(root, html).unwrap();
    let body = doc.create_element("body");
    doc.append_child(html, body).unwrap();
    (doc, body)
}

pub(super) fn find_child_by_node_id(root: &LayoutBox, target_id: NodeId) -> Option<&LayoutBox> {
    for child in &root.children {
        if child.node_id == Some(target_id) {
            return Some(child);
        }
        if let Some(found) = find_child_by_node_id(child, target_id) {
            return Some(found);
        }
    }
    None
}

pub(super) fn find_absolute_position_by_node_id(root: &LayoutBox, target_id: NodeId) -> Option<(f32, f32)> {
    find_absolute_position_by_node_id_inner(root, target_id, 0.0, 0.0)
}

fn find_absolute_position_by_node_id_inner(
    root: &LayoutBox,
    target_id: NodeId,
    parent_abs_x: f32,
    parent_abs_y: f32,
) -> Option<(f32, f32)> {
    for child in &root.children {
        // parent_abs_x/y 是 root 的内容区域绝对原点。
        // child.x/y 是相对于 root border-box 原点的偏移，
        // content_x/y 也是相对于自身 border-box 原点的偏移。
        // 因此 child 的绝对位置 = parent_abs + child.x，
        // child 的内容区域绝对原点 = parent_abs + child.x + child.content_x。
        let abs_x = parent_abs_x + child.x;
        let abs_y = parent_abs_y + child.y;
        if child.node_id == Some(target_id) {
            return Some((abs_x, abs_y));
        }
        // 递归时传递 child 的内容区域绝对原点
        let child_content_abs_x = abs_x + child.content_x;
        let child_content_abs_y = abs_y + child.content_y;
        if let Some(found) =
            find_absolute_position_by_node_id_inner(child, target_id, child_content_abs_x, child_content_abs_y)
        {
            return Some(found);
        }
    }
    None
}

mod anonymous_flex_item_tests;
mod broken_img_alt_tests;
mod clearfix_after_nested_float_height_tests;
mod clearfix_nested_float_clearance_tests;
mod coverage;
mod downloaded_font_metrics;
mod incremental_parity_experiment;
mod intrinsic_two_pass_tests;
mod layout_incremental_oracle;
mod r1001_table_cell_direct_text_tests;
mod r109_backfill_tests;
mod r1153_table_cell_nested_explicit_width_tests;
mod r1242_pure_text_float_tests;
mod r1277_float_lift_height_guard_tests;
mod r1280_float_inline_paint_tests;
mod r1285_br_between_blocks_tests;
mod r1311_br_inline_no_node_tests;
mod r1316_clearance_sibling_order_tests;
#[cfg(test)]
mod r1371_abspos_flex_stretch_tests;
#[cfg(test)]
mod r1382_float_anon_table_tests;
#[cfg(test)]
mod r1389_clear_no_float_context_tests;
#[cfg(test)]
mod r1390_table_cell_bfc_float_tests;
#[cfg(test)]
mod r1393_adjoining_float_clearance_tests;
#[cfg(test)]
mod r1398_abspos_cb_border_tests;
#[cfg(test)]
mod r1404_aspect_ratio_flex_stretch_tests;
#[cfg(test)]
mod r1411_column_flex_aspect_main_tests;
#[cfg(test)]
mod r1412_align_content_flex_end_tests;
mod r1423_multicol_balance_text_node_is_ahem_tests;
#[cfg(test)]
mod r1518_table_among_floats_tests;
#[cfg(test)]
mod r1616_definite_height_float_overflow_tests;
#[cfg(test)]
mod r1619_nested_bfc_float_avoid_tests;
#[cfg(test)]
mod r1620_table_cell_float_aware_height_tests;
#[cfg(test)]
mod r1623_bfc_shrink_content_width_tests;
#[cfg(test)]
mod r1626_border_conflict_tie_color_tests;
#[cfg(test)]
mod r1637_u1b_font_metric_provider_wiring_tests;
#[cfg(test)]
mod r1721_right_float_table_avoid_tests;
#[cfg(test)]
mod r1722_right_bfc_pushbelow_tests;
#[cfg(test)]
mod r1723_table_beside_float_defwidth_tests;
#[cfg(test)]
mod r1728_left_fit_pushbelow_tests;
#[cfg(test)]
mod r1730_multifloat_coord_tests;
#[cfg(test)]
mod r1733_inline_block_float_avoid_tests;
#[cfg(test)]
mod r1743_body_height_repro;
mod r1752_anon_table_margin_diag;
#[cfg(test)]
mod r1771_clear_empty_containment_tests;
#[cfg(test)]
mod r1781_semi_replaced_stretch_probe;
#[cfg(test)]
mod r1782_table_cell_overflow_probe;
mod r1964_vertical_float_inf_diag;
mod r1976_vertical_ahem_p_extent_diag;
#[allow(dead_code)]
mod r1982_anon_block_pct_height_probe;
mod r1982_overflow_scroll_container_diag;
#[allow(dead_code)]
mod r1982c_mixed_children_dump;
#[allow(dead_code)]
mod r1984_neg_margin_width_probe;
#[allow(dead_code)]
mod r1986_inline_svg_width_probe;
mod r2013_print_layout_width_tests;
mod r2091_grid_replaced_pct_indefinite_tests;
mod r2101_quirks_pct_height_table_cell_tests;
mod r2108_table_internal_margin_suppressed_tests;
mod r2170_quirks_pct_height_flex_grid_tests;
mod r2171_ar_container_cross_size_tests;
mod r2173_svg_attr_aspect_ratio_tests;
mod r2234_logical_float_clear_tests;
mod r2248_margin_trim_tests;
mod r2302_isolation_stacking_context_tests;
mod r2309_sc_trigger_tests;
mod r2428_img_aspect_ratio_padding_tests;
mod r2429_contain_size_replaced_tests;
mod r2431_line_clamp_cap_tests;
mod r2854_clear_display_gate_tests;
mod r3755_bfc_margin_collapse_tests;
mod r3765_block_ar_tests;
mod r3769_cross_block_cap_zero_tests;
mod r3770_pre_text_with_oof_child_tests;
mod r3779_float_no_ghost_line_tests;
mod r3780_cross_block_extent_inflow_tests;
mod r3792_aspect_ratio_intrinsic_tests;
mod r3793_fieldset_clamp_skip_tests;
mod r3794_replaced_intrinsic_keyword_tests;
mod r3807_bfc_zero_shift_float_plain_flow_tests;
mod r3808_clear_mt_leak_revert_tests;
mod r3809_va_margin_box_align_tests;
mod r3817_anon_cell_center_tests;
/// R3858 abspos 非根 positioned 祖先 CB 重解析测试。
mod r3858_abspos_nested_cb_tests;
/// R3859 flex item min-cross→min-main transferred size 测试。
mod r3859_flex_ar_transferred_min_tests;
/// R3860 grid item stretch 轴钳制 + ratio 传递测试。
mod r3860_grid_ar_stretch_transfer_tests;
mod r3893_block_mixed_flag_tests;
#[allow(dead_code)]
mod r3893_mixed_body_probe;
mod r3929_abspos_shrink_to_fit_tests;
mod r3992_run_in_merge_tests;
mod r4023_inline_block_block_child_sync_tests;
mod r4029_cell_intrinsic_destretch_tests;
mod r4033_empty_ib_frame_shrink_tests;
mod r4034b_contain_size_content_tests;
mod r4037_abspos_fitcontent_subtree_tests;
mod r4043_nested_inline_store_tests;
#[allow(dead_code)]
mod r4043_nested_q_stack_probe;
mod r4108_mixed_replaced_inline_last_tests;
mod r4112_anon_fragment_percent_cb_tests;
mod r4134_empty_inline_frame_intrinsic_tests;
mod r4140_inline_first_mt_unhoist_tests;
mod r4149_width_keyword_clamp_tests;
mod r4176_negative_margin_float_tests;
#[allow(dead_code)]
mod r4499_spanner_region_diag;
/// R5261 cell intrinsic inline 级显式宽子相邻 run 求和（CSS2 §17.5.2 + css-sizing-3）。
mod r5261_cell_inline_run_intrinsic_tests;
mod r5432_clamp_displaced_tests;
mod r717_flex_ratio_img_tests;
mod table_layout_tests;
mod tests_1;
mod tests_10;
mod tests_10b;
mod tests_11;
mod tests_2;
mod tests_3;
mod tests_4;
mod tests_5;
mod tests_6;
mod tests_7;
mod tests_8;
mod tests_9;
mod writing_mode_tests;

/// R57（M3）：canvas-grid 结构全管线复现——span > div + canvas 的最终 canvas 盒位置
///（oracle A/B 22px 偏移：IFC run.y=0 正确但最终盒 y=20，定位移动来源）。
#[test]
fn r57_canvas_grid_wrapper_position() {
    let html = r#"<html><body style="margin:0"><div id="grid">
<span><div>label</div><canvas width="100" height="50"><p>fallback</p></canvas></span>
</div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let canvas_id = doc
        .get_elements_by_tag_name("canvas")
        .into_iter()
        .next()
        .expect("canvas");
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn find(b: &LayoutBox, id: NodeId, off_y: f32) -> Option<(f32, f32)> {
        let abs_y = off_y + b.y;
        if b.node_id == Some(id) {
            return Some((abs_y, b.y));
        }
        for c in &b.children {
            if let Some(v) = find(c, id, abs_y) {
                return Some(v);
            }
        }
        None
    }
    if let Some((abs_y, _rel_y)) = find(&result.root, canvas_id, 0.0) {
        // oracle 期望：grid 顶 0（body margin 0）+ label div 底 + ~0 → canvas abs_y ≈ 18-20
        //（R57 修复前 = 39——R1286 空行 strut 给 block 代理断行前的空白行 20px 高度）
        assert!(
            abs_y < 40.0,
            "canvas 应紧跟 label（<40px），got {abs_y}（22px 偏移回归）"
        );
    } else {
        panic!("canvas box 不存在");
    }
}

/// R57（M3）：canvas display:block 时 fallback 子（<p>）不建盒——HTML §4.8.10
/// fallback 仅在元素不支持时显示。is_replaced_with_fallback 的 display 匹配
/// Block | InlineBlock（canvas-grid reftest 的 .grid-cell-content { display:block }
/// 使旧 InlineBlock 条件失效——fallback p 撑高 span → grid 行高错，canvas-grid
/// oracle 对角线布局 12.86% 之一）。
#[test]
fn r57_canvas_block_display_fallback_excluded() {
    let html = r#"<html><body style="margin:0"><div style="display:grid">
<span><canvas width="80" height="60" style="display:block"><p>fallback</p></canvas></span>
</div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let canvas_id = doc
        .get_elements_by_tag_name("canvas")
        .into_iter()
        .next()
        .expect("canvas");
    let p_id = doc.get_elements_by_tag_name("p").into_iter().next().expect("p");
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn find(b: &LayoutBox, id: NodeId) -> bool {
        if b.node_id == Some(id) {
            return true;
        }
        b.children.iter().any(|c| find(c, id))
    }
    assert!(find(&result.root, canvas_id), "canvas 应有盒");
    assert!(
        !find(&result.root, p_id),
        "canvas display:block 的 fallback 子（p）不应建盒"
    );
}

/// R57（M3）：grid item（span > div + canvas）的 max-content 宽——canvas-grid
/// reftest 的列宽差（test span 128 vs Chromium ~80——canvas0 左缘 32 vs 8，
/// margin 0 auto 居中偏移 24）。span 宽应 = max(div 文本, canvas 固有 80)，
/// 非求和（div 文本宽 48 + canvas 80 = 128 是求和语义——IFC 水平排列错）。
#[test]
fn r57_grid_span_max_content_width() {
    let html = r#"<html><body style="margin:0"><div style="display:grid;grid-template-columns:repeat(2,max-content)">
<span><div>source-over</div><canvas width="80" height="60"></canvas></span>
<span><div>source-in</div><canvas width="80" height="60"></canvas></span>
</div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn find_spans(b: &LayoutBox, doc: &zero_dom::Document, out: &mut Vec<f32>) {
        if b.content_width > 0.0
            && b.node_id.is_some_and(|id| {
                doc.get(id)
                    .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name() == "span"))
            })
        {
            out.push(b.content_width);
        }
        for c in &b.children {
            find_spans(c, doc, out);
        }
    }
    let mut spans = Vec::new();
    find_spans(&result.root, &doc, &mut spans);
    assert!(!spans.is_empty(), "grid span 盒应存在");
    // R4408 开门注：交错 walk default-on 下 span 被 R109 block-in-inline 分裂为
    // [div fragment][canvas fragment]，各 fragment 分别量自身内容（div 文本 ≈76.8 /
    // canvas 80）——per-fragment 宽即正确语义；span 的 max-content = 跨 fragment 取 max。
    // 旧断言逐 fragment ≥80 对分裂结构过严（canvas 不在 div fragment 内）。
    let max_span_w = spans.iter().cloned().fold(0.0f32, f32::max);
    assert!(
        (80.0..160.0).contains(&max_span_w),
        "span max-content 宽 = max(div 文本, canvas 80)（跨 fragment max 实测 {max_span_w} ∈ [80,160)）——求和语义回归"
    );
}

// ── R3912：taffy aspect_ratio border-box 语义 × content-box 盒修正 ──

/// R3912（css-sizing-4 §4.1）：box-sizing:content-box（默认）的非替换块盒 + 裸
/// <ratio> + 一侧显式时，taffy 0.12 把 ratio 施于 border-box → auto 侧推导错误
///（block-aspect-ratio-005：width:50 + pl:50 → bb 宽 100 → 高 100，应 content
/// 50/1 = 50）。build_layout_tree 后 taffy size.height 应为 transferred content 高。
#[test]
fn r3912_content_box_ratio_transfers_content_height() {
    use zero_css_parser::values::LengthValue;

    let mut doc = zero_dom::Document::new();
    let root = doc.root();
    let html = doc.create_element("html");
    let body = doc.create_element("body");
    let div = doc.create_element("div");
    let _ = doc.append_child(root, html);
    let _ = doc.append_child(html, body);
    let _ = doc.append_child(body, div);

    let mut styles = std::collections::HashMap::new();
    styles.insert(html, zero_style_system::ComputedStyle::default());
    styles.insert(body, zero_style_system::ComputedStyle::default());
    let mut s = zero_style_system::ComputedStyle::default();
    s.display = zero_css_parser::values::DisplayValue::Block;
    s.width = LengthValue::Px(50.0);
    s.aspect_ratio = Some(1.0);
    s.padding_left = LengthValue::Px(50.0);
    styles.insert(div, s);

    let result = crate::LayoutEngine::new(800.0, 600.0).compute(&doc, &styles);
    let layout = find_box(&result.root, div).expect("div LayoutBox");
    // content 50/1 = 50 高（border-box 高 = 50，无垂直 pb）。
    assert!(
        (layout.height - 50.0).abs() < 0.5,
        "content-box ratio must transfer content height 50, got {}",
        layout.height
    );
    assert!((layout.width - 100.0).abs() < 0.5, "border width = 50 + pl 50");
}

/// R3912（css-sizing-4 §4.2）：transferred 用 **min/max 钳后**显式侧——
/// width:300 + max-width:100 + ratio 2/1 → 高 = 100/2 = 50（033 div1），
/// 旧按 300 传 150 溢出。
#[test]
fn r3912_ratio_transfer_uses_clamped_width() {
    use zero_css_parser::values::LengthValue;

    let mut doc = zero_dom::Document::new();
    let root = doc.root();
    let html = doc.create_element("html");
    let body = doc.create_element("body");
    let div = doc.create_element("div");
    let _ = doc.append_child(root, html);
    let _ = doc.append_child(html, body);
    let _ = doc.append_child(body, div);

    let mut styles = std::collections::HashMap::new();
    styles.insert(html, zero_style_system::ComputedStyle::default());
    styles.insert(body, zero_style_system::ComputedStyle::default());
    let mut s = zero_style_system::ComputedStyle::default();
    s.display = zero_css_parser::values::DisplayValue::Block;
    s.width = LengthValue::Px(300.0);
    s.max_width = LengthValue::Px(100.0);
    s.aspect_ratio = Some(2.0);
    styles.insert(div, s);

    let result = crate::LayoutEngine::new(800.0, 600.0).compute(&doc, &styles);
    let layout = find_box(&result.root, div).expect("div LayoutBox");
    assert!(
        (layout.height - 50.0).abs() < 0.5,
        "transferred height must use max-width-clamped width (100/2=50), got {}",
        layout.height
    );
}

/// R3912 对称面：height 显式 + width:auto + ratio → width = height × ratio，
/// 且显式 height 不被钳后宽度反推（047：height:50 + min-h:100 + ratio 1/2 +
/// min-w:100 → 100×100，旧 200 高）。
#[test]
fn r3912_explicit_height_not_rederived_from_clamped_width() {
    use zero_css_parser::values::LengthValue;

    let mut doc = zero_dom::Document::new();
    let root = doc.root();
    let html = doc.create_element("html");
    let body = doc.create_element("body");
    let div = doc.create_element("div");
    let _ = doc.append_child(root, html);
    let _ = doc.append_child(html, body);
    let _ = doc.append_child(body, div);

    let mut styles = std::collections::HashMap::new();
    styles.insert(html, zero_style_system::ComputedStyle::default());
    styles.insert(body, zero_style_system::ComputedStyle::default());
    let mut s = zero_style_system::ComputedStyle::default();
    s.display = zero_css_parser::values::DisplayValue::Block;
    s.height = LengthValue::Px(50.0);
    s.min_height = LengthValue::Px(100.0);
    s.min_width = LengthValue::Px(100.0);
    s.aspect_ratio = Some(0.5);
    styles.insert(div, s);

    let result = crate::LayoutEngine::new(800.0, 600.0).compute(&doc, &styles);
    let layout = find_box(&result.root, div).expect("div LayoutBox");
    assert!(
        (layout.height - 100.0).abs() < 0.5 && (layout.width - 100.0).abs() < 0.5,
        "expected 100x100 (min-h lift + transferred width), got {}x{}",
        layout.width,
        layout.height
    );
}

/// R3994（css-sizing-4 §4.1/§4.2）：带 element 子盒的 width 侧——transferred 宽
/// **不钳** content-based minimum（043 assert）。子 definite Px 宽 100 > transferred 50
/// → 宽 100（R3912 首版的 skip gate 已被语义实现取代；旧锚定 50 的测试随 043 翻绿废止）。
#[test]
fn r3994_width_side_transferred_does_not_clamp_content_minimum() {
    use zero_css_parser::values::LengthValue;

    let mut doc = zero_dom::Document::new();
    let root = doc.root();
    let html = doc.create_element("html");
    let body = doc.create_element("body");
    let div = doc.create_element("div");
    let child = doc.create_element("div");
    let _ = doc.append_child(root, html);
    let _ = doc.append_child(html, body);
    let _ = doc.append_child(body, div);
    let _ = doc.append_child(div, child);

    let mut styles = std::collections::HashMap::new();
    styles.insert(html, zero_style_system::ComputedStyle::default());
    styles.insert(body, zero_style_system::ComputedStyle::default());
    let mut s = zero_style_system::ComputedStyle::default();
    s.display = zero_css_parser::values::DisplayValue::Block;
    s.height = LengthValue::Px(200.0);
    s.max_height = LengthValue::Px(100.0);
    s.aspect_ratio = Some(0.5);
    // default ComputedStyle 的 border_width = medium Px(3)——清零使 border-box = content-box。
    s.border_top_width = LengthValue::Px(0.0);
    s.border_right_width = LengthValue::Px(0.0);
    s.border_bottom_width = LengthValue::Px(0.0);
    s.border_left_width = LengthValue::Px(0.0);
    styles.insert(div, s);
    let mut cs = zero_style_system::ComputedStyle::default();
    cs.display = zero_css_parser::values::DisplayValue::Block;
    cs.width = LengthValue::Px(100.0);
    cs.border_top_width = LengthValue::Px(0.0);
    cs.border_right_width = LengthValue::Px(0.0);
    cs.border_bottom_width = LengthValue::Px(0.0);
    cs.border_left_width = LengthValue::Px(0.0);
    styles.insert(child, cs);

    let result = crate::LayoutEngine::new(800.0, 600.0).compute(&doc, &styles);
    let layout = find_box(&result.root, div).expect("div LayoutBox");
    // 子 min-content 贡献 100（content 100 + 清零 frame）> transferred 50 → 宽 100。
    assert!(
        (layout.width - 100.0).abs() < 0.5,
        "transferred width must not clamp content-based minimum (expect 100), got {}",
        layout.width
    );
}

/// 递归按 NodeId 查找 LayoutBox。
fn find_box(root: &crate::types::LayoutBox, id: zero_dom::NodeId) -> Option<&crate::types::LayoutBox> {
    if root.node_id == Some(id) {
        return Some(root);
    }
    root.children.iter().find_map(|c| find_box(c, id))
}

// ── R3913：row flex 容器 cross 从 item flexed main × ratio 传递 ──

/// flex-aspect-ratio-011 语义（csswg #line-sizing）：容器 width:100 + item
/// width:50 + aspect 1/1 + flex:1 → item flexed 到 100 → transferred cross 100
/// → 容器高 100（旧按指定宽 50 传 → 高 50）。
#[test]
fn r3913_flex_container_cross_from_flexed_main() {
    use zero_css_parser::values::{DisplayValue, LengthValue};

    let mut doc = zero_dom::Document::new();
    let root = doc.root();
    let html = doc.create_element("html");
    let body = doc.create_element("body");
    let container = doc.create_element("div");
    let item = doc.create_element("div");
    let _ = doc.append_child(root, html);
    let _ = doc.append_child(html, body);
    let _ = doc.append_child(body, container);
    let _ = doc.append_child(container, item);

    let mut styles = std::collections::HashMap::new();
    for id in [html, body] {
        styles.insert(id, zero_style_system::ComputedStyle::default());
    }
    let mut c = zero_style_system::ComputedStyle::default();
    c.display = DisplayValue::Flex;
    c.width = LengthValue::Px(100.0);
    styles.insert(container, c);
    let mut it = zero_style_system::ComputedStyle::default();
    it.display = DisplayValue::Block;
    it.width = LengthValue::Px(50.0);
    it.aspect_ratio = Some(1.0);
    it.flex_grow = 1.0;
    styles.insert(item, it);

    let result = crate::LayoutEngine::new(800.0, 600.0).compute(&doc, &styles);
    let container_box = find_box(&result.root, container).expect("container LayoutBox");
    let item_box = find_box(&result.root, item).expect("item LayoutBox");
    // flexed main = 100（flex:1 grow）→ transferred cross = 100。
    assert!(
        (item_box.height - 100.0).abs() < 0.5,
        "item cross must transfer from flexed main 100, got {}",
        item_box.height
    );
    assert!(
        (container_box.height - 100.0).abs() < 0.5,
        "container cross must come from item transferred cross, got {}",
        container_box.height
    );
}

/// 非 flexed 场景守卫：item 无 ratio 时容器 cross 不被本 pass 触碰。
#[test]
fn r3913_no_ratio_item_untouched() {
    use zero_css_parser::values::{DisplayValue, LengthValue};

    let mut doc = zero_dom::Document::new();
    let root = doc.root();
    let html = doc.create_element("html");
    let body = doc.create_element("body");
    let container = doc.create_element("div");
    let item = doc.create_element("div");
    let _ = doc.append_child(root, html);
    let _ = doc.append_child(html, body);
    let _ = doc.append_child(body, container);
    let _ = doc.append_child(container, item);

    let mut styles = std::collections::HashMap::new();
    for id in [html, body] {
        styles.insert(id, zero_style_system::ComputedStyle::default());
    }
    let mut c = zero_style_system::ComputedStyle::default();
    c.display = DisplayValue::Flex;
    c.width = LengthValue::Px(100.0);
    styles.insert(container, c);
    let mut it = zero_style_system::ComputedStyle::default();
    it.display = DisplayValue::Block;
    it.width = LengthValue::Px(50.0);
    it.height = LengthValue::Px(30.0);
    styles.insert(item, it);

    let result = crate::LayoutEngine::new(800.0, 600.0).compute(&doc, &styles);
    let container_box = find_box(&result.root, container).expect("container LayoutBox");
    // 无 ratio：cross = item 高 30（taffy 既有）。
    assert!(
        (container_box.height - 30.0).abs() < 0.5,
        "no-ratio item must keep taffy baseline cross 30, got {}",
        container_box.height
    );
}

// ── R3918：单 IFC 容器的原子内线 clamp 隐藏 ──

/// line-clamp-032 语义（css-overflow-4）：容器 line-clamp:4 全由原子内线（inline-block
/// span）组成、无直接文本时，clamp 点后的原子内线须隐藏。跨块 clamp pass 的原子内线
/// 行计数（round(高/容器 lh)）消耗预算，耗尽后隐藏后续。
#[test]
fn r3918_atomic_inline_after_clamp_point_hidden() {
    use zero_css_parser::values::{DisplayValue, LengthValue};

    let mut doc = zero_dom::Document::new();
    let root = doc.root();
    let html = doc.create_element("html");
    let body = doc.create_element("body");
    let container = doc.create_element("div");
    let mut spans = Vec::new();
    let _ = doc.append_child(root, html);
    let _ = doc.append_child(html, body);
    let _ = doc.append_child(body, container);
    for _ in 0..8 {
        let s = doc.create_element("span");
        let _ = doc.append_child(container, s);
        spans.push(s);
    }

    let mut styles = std::collections::HashMap::new();
    for id in [html, body] {
        styles.insert(id, zero_style_system::ComputedStyle::default());
    }
    let mut c = zero_style_system::ComputedStyle::default();
    c.display = DisplayValue::Block;
    c.height = LengthValue::Px(200.0);
    c.line_clamp = zero_style_system::property::types::LineClampComputedValue::Count(4);
    styles.insert(container, c);
    for (i, &id) in spans.iter().enumerate() {
        let mut s = zero_style_system::ComputedStyle::default();
        s.display = DisplayValue::InlineBlock;
        s.width = LengthValue::Px(150.0);
        s.height = LengthValue::Px(25.0);
        styles.insert(id, s);
        let _ = i;
    }

    let result = crate::LayoutEngine::new(800.0, 600.0).compute(&doc, &styles);
    // 前 4 个 span（clamp 预算内）保持可见几何；后 4 个（clamp 点后）隐藏清零。
    for (i, &id) in spans.iter().enumerate() {
        let b = find_box(&result.root, id).expect("span LayoutBox");
        if i < 4 {
            assert!(
                b.height > 0.5,
                "span {i} before clamp point must stay visible, got h={}",
                b.height
            );
        } else {
            assert!(b.line_clamp_hidden, "span {i} after clamp point must be hidden");
        }
    }
}
mod r4181_clamp_descendant_bmp_tests;
mod r4185_flex_line_clamp_tests;
mod r4193_inline_size_containment_tests;
mod r4195_legend_inline_size_tests;
mod r4331_br_in_inline_walk_tests;
mod r4398_preline_forced_break_tests;
mod r4941_hoisted_atomic_probe;
mod r4986_vertical_ar_tests;
mod r4987_abspos_ar_tests;
mod r4988_flex_ar_min_tests;
mod r5024_flex_subtree_inline_leaf_tests;
mod s10_hotlist_geometry_tests;
mod s19_inline_atomic_geometry_tests;

mod r5047_flex_ar_flexed_main_tests;

/// t-fup-trending-filter-flex：块容器 inline-block 族子 frame-only 塌陷的回归
///（pre-heal 修复面；kill-switch OFF 反证走独立进程轮，见文件头注）。
mod filterflex_crush_preheal_tests;
mod r5048_replaced_kw_border_box_tests;
/// R5073 abspos float 子 shrink-to-fit（taffy Definite 臂 float 贡献）测试。
mod r5073_abspos_float_shrink_tests;
/// R5074 abspos auto margin inset 门（§10.3.7 rule 3/4）测试。
mod r5074_abspos_auto_margin_inset_tests;
/// R5077 float 底边距边缘 floor（§9.5.1 + §8.3.1）测试。
mod r5077_float_prev_mb_floor_tests;
/// R5078 iframe default object size（§10.3.2 + §10.6.2）测试。
mod r5078_iframe_default_size_tests;
/// R5080 colgroup/column min-max-height 不适用（§17.3）测试。
mod r5080_column_vsize_tests;
/// R5081 伪元素文本节点 white-space 自身条目优先测试。
mod r5081_pseudo_ws_tests;
/// R5095 原子行内级盒行盒组装（inline-table va 对齐豁免重叠下推）测试。
mod r5095_inline_table_line_box_tests;
/// R5097 display:table 直接散文本子匿名 cell 收缩适应（CSS Tables §17.2.1）测试。
mod r5097_table_raw_text_anon_cell_tests;
/// R5099 行指定高 floor（css-tables-3 §3.10.1 / CSS2 §17.5.3）测试。
mod r5099_row_spec_floor_tests;
/// R5100 collapse 边框胜出宽度入 cell border-box（CSS2 §17.6.1）测试。
mod r5100_collapse_border_box_growth_tests;
/// R5104 auto 宽 abspos 单行测量宽度上取整（CSS2 §10.3.7 shrink-to-fit）测试。
mod r5104_abspos_shrink_to_fit_ceil_tests;
/// R5108 块盒 px max-height 钳制 + 塌穿泄漏 margin 的容器 margin-box 计入测试。
mod r5108_max_height_margin_box_tests;
/// R5109 诊断探针（临时）：margin-collapse-157/142 形态 margin 泄漏路径。
/// R5109 clearance 修正 extent 缩减祖先传播 + 空块末链自折叠剔除测试。
mod r5109_clearance_extent_propagation_tests;
/// R5110 替换元素 max 侧 min-content/max-content 关键字钳制测试。
mod r5110_replaced_mincontent_tests;
mod r5117_calc_cb_base_tests;
/// R5148 fieldset 自身 multicol 容器时渲染 legend 不入列流（chromium fieldset/legend
/// 特殊布局 × css-multicol；multicol-span-all-fieldset-001/002/003 驱动）。
mod r5148_fieldset_legend_multicol_tests;
/// R5152 contain:size 的 multicol 按「无内容」尺寸化、列几何仍参与（css-contain-1 §3.1
/// × css-multicol-1；contain-size-multicol-001/002/003 驱动）。
mod r5152_contain_size_multicol_sizing_tests;
/// R5153 container-type 蕴含 containment 布局接入 + containment 下 aspect-ratio
/// 高转移（css-contain-5 §3.1 × css-sizing-4 §4.1；contain-size-014 /
/// canvas-contain-size 驱动）。
mod r5153_container_type_containment_tests;
mod r5154_last_baseline_fallback_tests;
/// R5156 multicol 空盒（无流内内容 → 无断点机会）不可断——超高单片段原地溢出
///（css-break-3 §5.1 × css-multicol-1；contain-size-breaks-001-ref 驱动）。
mod r5156_multicol_empty_unbreakable_tests;
/// R5157 contain:size 的 grid track 几何尺寸化 + grid-gap legacy 别名
///（css-contain-1 §3.1 × css-align-3；contain-size-grid-002 驱动）。
mod r5157_contain_size_grid_tests;
/// R5158 body→viewport overflow 传播的 taffy 半边——body{overflow:hidden} 父子
/// margin 塌缩归位（css-overflow-3 §3.3；contain-size-grid-002 残差驱动）。
mod r5158_body_overflow_prop_taffy_tests;
mod r5160_bfc_float_order_tests;
/// R5161 跨 run 词中拼接边界无软换行机会（css-text-3 §5.2 / UAX#14；
/// contain-paint-047 驱动）。
mod r5161_cross_run_glue_tests;
/// R5162 table-layout:fixed 列宽分布 §17.5.2.1（specified 列保持 + auto 列均分；
/// 真 col CSS 宽 DOM 拾取；contain-paint-cell-001/002 驱动）。
mod r5162_table_fixed_dist_tests;
/// R5163 caption auto 宽在 size containment 下维持 fill 表宽（§17.4.1；
/// contain-paint-size-001/contain-strict-001 驱动）。
mod r5163_caption_contain_fill_tests;
/// R5164 auto 高 inline-block strut 估计 + table 行位 claim 门（csswg#8358；
/// css-tables/whitespace-001 驱动）。
mod r5164_inline_block_auto_height_tests;
/// R5166 域核探针：inline 流 abs-pos 静态位（css-position-3 §static-position）。
mod r5166_oof_inline_static_pos_probe;
mod r5167_table_anon_font_probe;
mod r5168_anon_cell_wrap;
mod r5169_anon_cell_run_paint;
mod r5170_table_rtl_col_order;
mod r5172_caption_shrink_to_fit;
/// R5178 替换元素 min/max-width/height content 关键字 transferred size（csswg #3973）。
mod r5178_replaced_content_kw_tests;
/// R5205 clamp 收缩兄弟级联 + 末子 margin 吸收（line-clamp-023/025 锚点）。
mod r5205_clamp_shrink_cascade_tests;
/// R5206 clamp 内层 extent 末子 declared margin 吸收（line-clamp-022/024 锚点）。
mod r5206_clamp_inner_margin_tests;
/// R5207 匿名表根 §9.5 float 推开 + 保 shrink 宽（clear-applies-to-005/006 锚点）。
mod r5207_anon_table_float_tests;
/// R5208 blocks-divide-tables：分隔符后孤立 row 停分隔符下 + 虚高塌缩收缩传播
///（table-anonymous-objects-081~084 锚点）。
mod r5208_blocks_divide_tables_tests;
/// R5209 行组裸文本 → 匿名 cell + 孤立 retrofit 匿名行 cell 自携行 y
///（table-anonymous-objects-161~166 锚点）。
mod r5209_row_group_stray_text_tests;
/// R5210 float 重定位链值 mt 归位（clear-on-child-with-margins-2 锚点）。
mod r5210_clear_chain_mt_refold_tests;
/// R5211 float 子不阻断父盒 collapse-through + 塌穿链分离点断链门
///（margin-collapse-114 / adjoining-float-before-clearance /
/// no-clearance-due-to-large-margin 锚点）。
mod r5211_float_child_collapse_through_tests;
/// R5212 direct-float forced clearance 邻接吸收（§9.5.2 × §8.3.1，
/// adjoining-float-nested-forced-clearance / adjoining-float-new-fc 锚点）。
mod r5212_forced_clear_absorb_tests;
/// R5213 table-among-floats 区间化 fit（左右 float 夹缝 beside）+ D 步扩高上传基线
/// root.height + 浮动 caption x 豁免（floats-wrap-bfc-002/004/006、
/// float-applies-to-015 锚点）。
mod r5213_table_among_floats_interval_tests;
/// R5214 float 摆放 earliest-fit（§9.5.1 规则 5 as high as possible，带步进替代行推进）
/// + R5070 table 内部盒载体豁免（floats-wrap-bfc-004 双 right float 锚点）。
mod r5214_float_earliest_fit_tests;
/// R5215（CSS2 §9.2.1.1）原子 inline-level 子流参与者——002l 正反页几何锚点。
mod r5215_atomic_flow_tests;
/// R5216（CSS2 §9.5 rule 8）行盒避 float 下绕——inline-002l/r 断行新行几何锚点。
mod r5216_line_float_fit_tests;

/// R5217（CSS2 §9.5 规则 2 × §10.3.3）BFC 旁置 float margin-aware 钉位解几何锚点。
mod r5217_bfc_margin_pin_beside_tests;
/// R5218（CSS2 §9.2.1 × §10.6.3）含 inline-flex/inline-grid 子的块容器行盒高合成锚点。
mod r5218_atomic_inline_container_height_tests;
/// R5219（css-sizing-3 #max-content）fit-content/max-content 真空子树塌 0 + 盲区回退
/// 保持锚点。
mod r5219_vacuum_fitcontent_collapse_tests;
/// R5220（CSS2 §8.4 × css-sizing-3 #fit-content-size）% padding 解析基准——塌 0 真实
/// CB 传真值 0 锚点。
mod r5220_pct_padding_collapse_tests;
/// R5221（CSS2 §9.5 × §10.3.3）多 float 纵向堆叠下绕流游标修正锚点。
mod r5221_wrap_floor_multi_float_tests;
/// R5223（CSS2 §10.3.7 × §10.8）静态位 abspos 容器 IFC 存储 + 根级 run 不继承容器 va 锚点。
mod r5223_static_abspos_ifc_store_tests;
/// R5224（CSS2 §10.3.7 × css-position-3 §4.1）rtl 行首 inline abspos 静态位镜像锚点。
mod r5224_rtl_inline_abspos_static_tests;
/// R5225（css-position-3 §relative-positioning）display:inline 非替换盒 relative inset 单次施加锚点。
mod r5225_rel_inline_offset_tests;
/// R5226（CSS2 §9.2.1.1 + CSS Text §3）nbsp-only inline 内容推进块流锚点。
mod r5226_nbsp_flow_anon_block_tests;
/// R5227（CSS2 §9.2.1.1 × §9.5.1 × §10.3.7）OOF 静态位/float 行顶锚参与 preserved 行锚点。
mod r5227_oof_static_below_preserved_line_tests;
/// R5228（CSS2 §8.3.1 × §9.5.1）float 前置容器首流内子重放不重放已折叠 margin。
mod r5228_float_first_margin_replay_tests;
/// R5235 D1：rel span 包裹原子 img 后文本 run advance 丢失复现（R2156 提升路径）。
mod r5235_rel_span_atomic_advance_tests;
/// R5236 D2（CSS2 §10.3.8）：含 replaced 原子后代的 auto 宽 abspos shrink-to-fit 诊断锚。
mod r5236_abspos_stf_replaced_child_tests;
/// R5242（CSS2 §9.2.2 × §10.3.5）float 收缩对 definite 宽 inline-table 子按行内级
/// Σ 求和锚点。
mod r5242_inline_table_float_anchor;
/// R5243（CSS2 §10.3.5 × §17.2.1 × §17.5.1）auto 宽 inline-table 入 float Σ、
/// table-row 裸文本匿名 cell 与纯 inline 容器锚定判据锚点。
mod r5243_inline_table_auto_measure_anchor;
/// R5244（UAX #9 HL1）CSS direction 定段落基方向锚点——LTR 块 R-first run 视觉序
/// = 逻辑序、plaintext HL4 例外与 rtl 臂回归守。
mod r5244_bidi_ltr_para_base_anchor;
/// R5245（CSS2 §9.2.1.1 × §9.5）float 宿主 R109 匿名块流内化（不继承宿主 float 旗标）
/// 与匿名块片段 intrinsic 片段级测量锚点——set 4 形态宿主收缩宽、匿名块堆叠与非
/// float 宿主回归守。
mod r5245_anon_float_anchor;
/// R5246（css-writing-modes-3 §2.2 × css-text-3 §5.2）U+2028/U+2029 强制断行类 +
/// LS 段落连续行级 L2 锚点——pre 容器 LS/PS 折行行数与 RTL 混排跨 LS 两行守。
mod r5246_forced_break_ls_ps_anchor;
mod r5247_vertical_inline_metric_transpose;
/// R5248（CSS2 §10.3.x × R4332 折入语义）inline 树盒 x 双扣 border 修正锚点——
/// 盒 x = 流内内容首缘 − 流内落账 frame（折入落流按首 run ml−raw 检测），
/// box-level 边框/背景归位守。
mod r5248_inline_border_x_double_count;
/// R5249（CSS2 §10.2/§8.4 × R4332 折入语义）element-first 首槽 spacer 锚点——
/// 首内容为元素子时外层自身 ml+pl 以零宽 spacer 落首槽、fold 仍落自名 run，
/// 流内推进与内层盒守。
mod r5249_element_first_fold_spacer_anchor;
/// R5277：frame-only 空 caption 在 auto 表的收缩 + 表宽下界。
mod r5277_caption_frame_only_auto_table_tests;
/// R5278：collapse cell 胜出缘外半带与表自身 border 带同条不双计。
mod r5278_collapse_outer_band_size_tests;
/// R5279：collapse 表 border-spacing 整体无效。
mod r5279_collapse_ignores_border_spacing_tests;
/// R5280：separated 表层背景 cell 分段（列条目定位区/分段 + 行组层 bg_cell_segments）。
mod r5280_table_layer_bg_cell_segments_tests;
/// R5293（CSS2 §10.5 × §10.6.4 × §8.3.1）auto 高 abs 盒内容派生高不回灌为子代
/// 百分比高解析基 + table box 仅 bottom 侧 margin 隔离
///（child-bottom-margin-in-unresolvable-percentage-height、
/// margin-applies-to-015 锚点）。
mod r5293_abs_auto_height_pct_base_tests;
/// R5294 结构锚：动态构建 DOM 与静态同形标记布局逐盒一致（dir-style-04 排查
/// 中排除布局面路径分歧——实际根因在 engine innerHTML fragment 解析 trim）。
mod r5294_dyn_trailing_space_tests;
/// R5295（CSS2 §8.4）：换行 padded 行内盒 border-box 左缘写回——逐片段盒缘
/// 收敛（run 首片段扣自身 pl、续行/空片段不扣），负偏回归守护。
mod r5295_wrapped_padding_box_x_tests;
/// R5470 float 重测后兄弟重锚（步 6 传播臂）+ §10.6.3 高度门测试。
mod r5470_float_remeasure_sibling_reanchor_tests;
/// R5471 own_floats 排除带 margin-box 判弃/裁顶口径测试。
mod r5471_float_band_marginbox_tests;
/// R6912/R6913 域核探针：flex 容器 abspos 子静态位置（css-flexbox-1 §4.1）。
mod r6912_absflex_static_pos_probe;
mod r6915_vertical_flex_abspos_pin;
mod trending_band_strut_tests;

mod r5250_inline_relpos_shift_map;

/// t-p113（CSS Flexbox §9.1 item main size 由内容解析）taffy round_layout 累计整数
/// 取整把文本固有宽削到内容宽以下 → Phase A IFC 假断行；IFC 约束宽改取未取整层。
mod p113_flex_fractional_content_width_tests;
mod p116_advance_probe_tests;
mod p116_text_atomic_inline_line_tests;
/// R5251（CSS2 §9.2.1.1 block-in-inline）容器层升格拆分锚——含块 span 提升块子
/// 垂直堆叠 + margin collapse，inline 文本片段并入容器匿名块序。
mod r5251_block_in_inline_deep_split;
/// R5252（CSS2 §8.3.1 + §9.2.1.1）块→匿名行盒边界锚定 collapse gap 锚——原子
/// inline 的 margin-top 不与前驱块级兄弟 margin-bottom 块级 collapse。
mod r5252_anchor_collapse_gap;
/// R5275（CSS Text 3 §3 + CSS2 §10.3.5）preserve 纯空白 float 收缩锚——measure 空叶
/// 早退对 pre 纯 tab div 判「无 inline 内容」曾致 float 0 宽整缺（active-selection-063）。
mod r5275_preserved_ws_float_measure_tests;
/// R5300（CSS2 §10.3.7 shrink-to-fit 链）嵌套 abs-pos 链 CB 宽传播锚——单趟 walk
/// 写定宽度即时回写子代栈槽 cb_width，嵌套 branch 内层不再被过期 CB（父代塌缩宽）
/// 钳死（text-decoration-subelements-002 ref 侧 overflow:hidden 裁空内容根因）。
mod r5300_abspos_stf_cb_prop_tests;
/// R5315（css-position-3 §static-position）inline-block OOF 行内流静态位锚——
/// R5166 锚发射门扩 InlineBlock（UA replaced 组），abspos img 不再落块游标位盖住
/// 前驱 atomic inline-block（vertical-align-baseline-004a/005a）。
mod r5315_inline_block_oof_static_pos_tests;
/// R5316（CSS2 §10.8.1 va:text-* × 负 leading）text-top/text-bottom 基线锚定围合——
/// 行盒按父 content area 需求生长（负 leading 域），正 leading 域 max 合成零扰动
///（vertical-align-negative-leading-001）。
mod r5316_va_text_neg_leading_tests;
/// R5329（css-sizing-3 + css-flexbox-1 §4.5）替换内容叶 intrinsic 测量锚——img 叶
/// MinContent/MaxContent 回固有尺寸（非 0），flex item automatic min 的 specified/
/// content size suggestion 生效（flex-minimum-width-flex-items-005/006）。
mod r5329_replaced_leaf_intrinsic_min_tests;
/// R5330（css-flexbox-1 §4.1）column flex item 主轴高回填豁免锚——指定 min-height 非
/// auto 的 item 保持 flex 定尺不被 R1743 max-bottom 回填（flex-minimum-height-flex-items-027）。
mod r5330_col_flex_item_no_backfill_tests;
/// R5331（css-flexbox-1 §9.9.1）column flex 容器内在主轴定尺 item 内容贡献探针锚——
/// specified main size 只能经 automatic minimum 进入容器内在尺寸
///（flex-minimum-height-flex-items-029/030）。
mod r5331_flex_intrinsic_main_probe_tests;
/// R5332（css-flexbox-1 §4.5/§9.4）border-box flex 容器 transferred/stretch 目标按
/// content box cross 锚——img stretch 到容器 content cross 而非 outer cross
///（flex-cross-size-border-box-001）。
mod r5332_border_box_flex_cross_tests;
/// R5333（css-values-4 math × css-flexbox-1 §resolve-flexible-lengths）无穷 flex
/// 因子锚——`flex-grow: calc(infinity)` 吸收全部 free space、普通 math 长手求值、
/// shrink ∞ 拒收守卫（flex-grow-009）。
mod r5333_flex_infinite_grow_tests;
/// R5334（css-flexbox-1 §4.5 + css-overflow-3 §3.1）scroll container flex item
/// 自动最小 = 0 锚——overflow 非 visible 的 column item 不被 R1743 回填撑回内容高、
/// overflow visible 自动最小保留、row 轴 cross 域既有行为守卫
///（fieldset-as-item-overflow）。
mod r5334_flex_scroll_item_min_tests;
/// R5517（CSS2 §10.4）纯文本 float 收缩值 min/max-width 交叉约束钳锚——驱动案
/// css-sizing/box-sizing-content-box-003 ref 腿（float min-width:250px 被词宽收缩
/// 覆盖回 ~10px，双 float 应并排填满 500px 容器）。
mod r5517_float_minmax_clamp_tests;
/// t-zchip（css-flexbox-1 §9.2.E）flex 容器内 block 子项 flex base size 探测量得
/// min-content（chips 竖排）而非 max-content——GitHub trending nav.subnav 塌缩回归。
mod t_zchip_flex_block_nav_tests;

/// R5338（css-flexbox-1 §8.5 baseline alignment）：flex 叶首行基线通道锚——
/// baseline 对齐三项异高同顶（margin 参与基线偏移）、flex-start 守卫不变。
mod r5338_flex_leaf_baseline_tests;

/// R5346（quirks.spec #the-percentage-height-calculation-quirk）：quirks % 高的
/// flex/grid item 链语义——item 入链落账、非 item 后代 definite 链放行、item 自身
/// CB 不明确时 quirk 不适用。
mod r5346_quirks_pct_height_flex_item_chain_tests;

/// R5348（CSS2 §10.3.9 shrink-to-fit）：inline-block width:auto 收缩 pass 的 grow
/// 补腿——definite/transferred 流内子已布局宽喂 grow（014 主驱）、contain:size
/// 不参与、可换行文本停在可用宽。
mod r5348_inline_block_shrink_grow_tests;

/// R5369 探针：zero-width floats + clear 几何（WPT zero-width-floats 驱动）。
mod r5369_zero_width_floats_clear_tests;

/// R5370 探针：table/inline-table 内 OOF 子不生成匿名 cell（WPT transform-abspos-
/// 006/007 驱动）。
mod r5370_table_oof_child_tests;

/// R5372 回归测试：嵌套 CB 重解析（static 中间层）长度 inset 定位方程计入对应
/// margin（CSS2 §10.3.7/§10.6.4；WPT abspos-non-replaced-width-margin-000 驱动）。
mod r5372_abspos_nested_cb_margin_tests;

/// R5376 回归测试：abspos 约束方程 margin 侧——left/width/right 全 definite 时
/// auto margin-left 解方程（CSS2 §10.3.7；WPT abspos-non-replaced-width-margin-000
/// 「only ml auto」组驱动）。
mod r5376_abspos_auto_margin_tests;

/// R5377 回归测试：abspos 约束方程过约束臂按 CB direction 选边——rtl CB 忽略 left、
/// 按 right 边锚定（CSS2 §10.3.7；WPT abspos-non-replaced-width-margin-000 adir 组驱动）。
mod r5377_abspos_rtl_overconstrained_tests;

/// R5378 回归测试：abspos/fixed 静态位臂父 frame 剥离统一（taffy location border-box
/// 相对 → 与 in-flow 同剥 content frame；WPT all-auto 组 +29 = 中间层 border-left 驱动）。
mod r5378_abspos_static_arm_frame_strip_tests;

/// R5378 回归测试：abspos 约束方程 replaced width:auto（§10.3.8 内在宽）覆盖——
/// R5376 方程解 margin 臂与 R5377 rtl 过约束选边臂对 replaced 的 intrinsic used width
/// 生效（WPT abspos-replaced-width-margin-000 adir/ml 组驱动）。
mod r5378_abspos_replaced_intrinsic_equation_tests;

/// R5379 探针：块级隔断 display:none 后 inline 流 abspos 静态位——锚 y 缺前驱块流
/// 偏移（IFC 局部系当容器系）+ 锚 x 含行尾空白（未塌缩）（WPT
/// remove-block-between-inline-and-abspos 驱动）。
mod r5379_remove_block_inline_abspos_tests;

/// R5373 回归测试：R1743 父高度回填 extent 计入塌缩屏障（CSS2 §10.6.3/§8.3.1；
/// WPT background-root-017 驱动）。
mod r5373_backfill_barrier_margin_tests;

/// t-fup-s24-flip-red 返修回归：UA display 翻转（li=list-item/canvas=inline）暴露的
/// 布局缺口二则——inline canvas fallback 子抑制（HTML §4.8.10）与 vertical 容器
/// block-level 判据的 ListItem 列。
mod s24_flip_layout_gap_tests;

/// R5381 回归测试：inline 级替换子（canvas）对 inline-block shrink-to-fit max-content
/// 的贡献臂——R1298 空盒判定排除 replaced，固有/transferred 宽照常入账
///（intrinsic-percent-replaced-014）。
mod r5381_inline_replaced_measure_tests;

/// R5380 回归测试：svg default 尺寸臂 content 派生高在行向 flex item 保交叉轴 auto
///（css-flexbox-1 §8.3/§9.6 + SVG2 §7.2 UA overflow:hidden，WPT
/// display-flex-svg-overflow-default 驱动）。
mod r5380_svg_flex_cross_stretch_tests;
/// R5395 纯 inline-table 行容器高按 IFC 行盒合成 + auto 宽空 cell 定宽表 cell 臂
///（CSS2 §9.2.2/§9.7 × §10.6.3，R5096 行内级判例）。
mod r5395_inline_table_container_line_height_tests;
/// R5396 正 clearance × 自塌缩空块塌穿组差量落位 + 祖先高度传播（CSS 2.1 §8.3.1，
/// WPT margin-collapse-125 驱动）。
mod r5396_clear_empty_chain_absorb_tests;
/// R5398 table-among-floats beside 填 gap 臂 declared-width 分流（CSS2 §9.5/§10.3.5，
/// WPT clear-applies-to-014 驱动）。
mod r5398_table_beside_declared_width_tests;

/// R5399 BFC root auto 高终末 float 包含补扩 + R4140 unhoist 兄弟间距保留（CSS2
/// §10.6.7/§8.3.1，WPT floats-145 驱动）。
mod r5399_bfc_float_containment_tests;

/// t-trending 伪影 1 回归：float 星数（inline replaced svg + 文本）单行收缩——Σ 臂
/// replaced 早退放行 + replaced_w 入账 + [`float_text_max_width_adv`] advance 源
/// 文本测量（kill-switch `ZW_FLOAT_INLINE_SUM`/`ZW_FLOAT_STF_ADV` OFF 敏感性见
/// 返修证据 r1-sensitivity 日志）。
mod trending_float_star_tests;

/// R5408：替换盒 min/max-height 钳后宽度回传（intrinsic-percent-replaced-017 锚）。
mod r5408_replaced_clamp_transfer_tests;

/// R5409：visibility:collapse 多线 strut 迁移（css-flexbox §4，002 Row2/Row3 锚 +
/// 单线守卫）。
mod r5409_flex_collapse_strut_tests;

/// R5434：col 元素指定宽 = 列 used width（auto cell 可断行贡献钳到 col 宽，min-content
/// floor 存活；vertical-align-baseline-003 ref 侧锚）。
mod r5434_table_col_used_width_tests;

/// R5435：col 指定宽钳臂缩列后行高随动（钳臂并入 R4298 remeasure 链；valign:bottom
/// 沉底恢复）。
mod r5435_cell_valign_extent_tests;

/// R5436：float 旁 auto-width 表 beside 目标宽收口（definite-exact grid 缩到
/// §10.3.5 shrink-to-fit 上限，欠度量形态维持填 gap）。
mod r5436_beside_shrink_tests;

/// R5444：cell 固有宽不计 OOF 子（absolute/fixed）——三臂泄漏封堵（显式宽/R4028
/// max-content/95% 启发式/char 回退），driving s-11-1-1b-005。
mod r5444_cell_intrinsic_oof_skip_tests;

/// R5445：abs-auto 盒 spec CB ≠ 直接父（无 positioned 祖先 → ICB / positioned 祖先）
/// 双向重测（CSS2 §10.1），driving s-11-1-1b-005 残差 0.46%→0.00%。
mod r5445_abspos_icb_cb_tests;

/// R5446：嵌套 inline float（wrapper span 子树内 float）锚位/极值缘/容纳高 +
/// 直挂堆叠回归卫 + float-only wrapper 欠计高补测，driving floats-placement-vertical-001b。
mod r5446_nested_inline_float_tests;

/// R5475：单行 float 容器自身行盒落盘（行盒归属主案 floats-149 形切片）——文本
/// float 自持行盒 + 中间层无第二 owner 卫，driving floats-clear/floats-149。
mod r5475_float_own_line_store_tests;

/// R5447：cell 指定绝对宽度 content-box 语义——列贡献 = width+padding+border
///（separated 显式臂 + fixed 分支 col_cell_spec），driving c5525-fltmult-000。
mod r5447_cell_spec_frame_tests;

/// R5452：own-IFC-capped 容器跨块 walk 尾 extent 下限 = 保留行底（clamp_kept_line_bottom
/// 镜像），driving block-ellipsis-032。
mod r5452_clamp_kept_bottom_tests;

/// R5477：块级 BFC 根 float 位移终末校正——driving 形 (#contain → (0, 200)、
/// 容器涨高 370) + 不触碰不变式（旁置非重叠 BFC 根原样），kill-switch 锚见
/// tests/r5477_bfc_root_displace_kill_switch.rs。
mod r5477_bfc_root_displace_tests;

/// s372：[popover] UA position:fixed 几何契约（closedby-complex light-dismiss 命中前提）。
mod s372_popover_ua_fixed_tests;

/// wptfyi-css 组F 布局刀2：position-area 区域定位 pass 端到端
///（css-anchor-position-1 §position-area，3×3 网格格满填语义）。
mod g1f_anchor_pos_tests;
/// R5506（CSS2 §10.3.9/§10.4）：inline-block shrink grow 腿自身 max-width 钳——
/// 原子/块级定宽子越钳回写修复五锚。
mod r5506_ib_grow_maxwidth_cap_tests;
/// R5507（css-sizing-3 §5.2/§5.3）：min-width content 关键字 × definite width
/// 交叉域内容基地板——测量守卫压制修复 + 写入不再清 size.width 四锚。
mod r5507_min_kw_content_floor_tests;
/// R5508（css-sizing-3 §5.2）：裸 fit-content（min/max-width）fit-content 公式
/// 语义——stretch-fit 地板 + 写入臂保留 size.width 六锚。
mod r5508_fit_content_avail_floor_tests;

/// R5509（CSS2 §17.5.3 × §9.2.1.1）：block-in-inline 双格表 valign 载体流范围回归锚。
mod r5509_bii_valign_carrier_tests;

/// R5510（CSS2 §17.5.3 行高 × R109 backfill delta-add 不变式）：表内盒（行/行组）
/// 高度作者补写 content_height——单格态行高吃拆分载体陈旧值时 tr/行组/表全链
/// 复利膨胀消除。
mod r5510_table_row_backfill_invariant_tests;

/// R5513（css-sizing-3 #intrinsic-sizes + csswg #823066）：flex item calc(P%±Npx)
/// margin 固有测量取 px 分量锚——row/column 容器 min-content 不因 % 分量无基准塌 0
///（calc-margins-flex），普通 px margin 口径不变。
mod r5513_flex_calc_margin_intrinsic_tests;

/// k210：替换元素 height:stretch 迁移真值（margin 扣减/frame 剥离/关键字迁移目标/indefinite 回退自然宽）。
mod k210_replaced_stretch_tests;
/// k214：abspos 块轴 content 关键字文本权威臂（height 覆写/min floor/max cap/域门跳过/measure 契约）。
mod k214_abspos_keyword_tests;
/// k218：替换元素关键字尺寸解析（stretch 交叉轴传递/definite 高宽关键字 transferred/indefinite 钳交叉）。
mod k218_replaced_kw_sizes_tests;
/// k225：stretch 块轴 per-edge margin 视零（按端装饰判/flow-root BFC/视零域 frame 扣除/竖排物理轴臂）。
mod k225_stretch_per_edge_tests;
/// k227：替换元素约束零消解真值（零 preferred/cap 窄臂 min 胜 max＋绿守卫）。
mod k227_replaced_zero_constraint_tests;
/// k228：替换叶循环 % 宽固有贡献（css-sizing-3 §5.1 循环百分比 attr 固有宽＋min/auto 绿守卫）。
mod k228_replaced_cyclic_pct_tests;
/// k231：intrinsic 语境关键字贡献真值（stretch 非 real length／max-content 定尺寸
/// 双 walk／bare fit-content walk 基分域＋min-content 关键字绿守卫＋36 案矩阵）。
mod k231_kw_contrib_tests;
/// k232：abspos 替换叶裸 % 尺寸终解（css-sizing-3 §5.1 修形后重解＋§4.2 比传递＋恒等绿守卫）。
mod k232_abspos_replaced_pct_tests;
/// k235：kw-abspos H4 直子权威臂（css-sizing-3 §5.1 max/min_height 关键字
/// content-origin 口径重测＋塌 0／content_top=0 恒等绿守卫）。
mod k235_kw_abspos_cap_tests;
/// k236：abspos AR 传递宽 frame 双计修真值钉（R5951 content-scale 契约＋臂①/③ floor 口径）。
mod k236_ar_transfer_frame_tests;
/// k267：直挂 abspos 含 % calc inset 定位重解析（css-values-4 §8.1.2 px±% 四形定位
/// ＋CB padding 项扣减＋右/下缘锚＋域门零漂移）。
mod k267_direct_calc_inset_tests;
/// k383⑲：hoisted atomic item 定宽原子声明贡献钉（定宽空 inline-block 折行＋em
/// 解析＋border-box 换算＋无声明宽 measure 回退绿守卫）。
mod k38319_definite_atomic_contrib_tests;
/// R5514（CSS2 §9.2.1.1 + §10.1）：inline 壳 CB 透明锚——R695 % 高 walk 不在
/// display:inline 中间层 reset definite，链经壳时代写 px（004 案形 canvas 100×100）；
/// plain 无壳形与 inline-block 块容器语义回归守卫。
mod r5514_inline_cb_transparent_tests;
mod r5515_grid_replaced_specified_pct_contribution_tests;
mod r5518_inherit_fold_probe_tests;
mod r5991_keyword_inline_block_kw_sizing_tests;
/// k202：min/max-width 内容关键字钳制全域真值与 frame 口径（float/flex/block/abspos）。
mod r5992_kw_min_max_width_domain_wide_tests;
/// k203：width 槽裸 fit-content 公式真值（R5508 全域化到主槽，avail cap＋W_min 地板＋stf 父 gate）。
mod r5993_width_slot_bare_fit_content_tests;
/// R6916：012 形（grid 包裹竖排 flex 容器）abspos 子静态位——flex 父非 CB 时
/// 静态位仍按「唯一 flex item」justify/align 物理合成（css-flexbox-1 §4.1）。
mod r6916_grid_cb_vwm_abspos_pin;
mod r6917_vertwm_static_pos_pin;
/// R6918 水平域 align-self/justify-content 族 abspos 静态位勘形钉测。
mod r6918_htb_abspos_align_pin;
/// R6919 flex 容器混合子（in-flow 兄弟在场）abspos 静态位＋auto margin 勘形钉测。
mod r6919_flex_abspos_mixed_children_pin;
/// R6921 align-content flex-start/flex-end flex-relative 语义（wrap-reverse 翻边）钉测。
mod r6921_wrap_reverse_align_content_pin;
/// R6922 正交 flex 根方向翻译（LR/RL 主轴映射＋RL 行序镜像门＋单行 align-content
/// 无效果＋块流 restack flex 容器排除）钉测。
mod r6922_orthogonal_flex_translation_pin;
/// R6922G12KV4 竖排 flex 基线组嵌套容器合成链钉测（行内叶链不钳／合成链钳位
/// [0,w−ml−mr]／块级前进量只取 x）。
mod r6922g12_nested_baseline_chain_pin;
mod r6922g13_vrl_mirror_chain_pin;
/// R6922G14 竖排多行 flex 基线组单行门钉测（多行跳过 G5／单行 nowrap 与
/// de-facto 单行照常参与）。
mod r6922g14_multiline_baseline_gate_pin;
/// R6922G15 竖排多行 wrap-reverse 跳过臂钉测（gen15 multi 分支 wrap-only
/// 门守护：taffy 反向堆叠位 = chrome 位不被捕获）。
mod r6922g15_wrap_reverse_multiline_skip_pin;
/// R6922G16 竖排嵌套 wrap 容器基线链行界锚定钉测（first/last 基线按 taffy
/// 几何行界选行选项：flex-002 八变体 t9-t22 联立锚）。
mod r6922g16_wrap_line_baseline_chain_pin;
mod r6923_strut_baseline_chain_pin;
/// R6924 列域 x 基线通道钉测（k383㉔）：htb 容器 column flex 竖排项交叉轴
/// 基线共享——flex-align-baseline-001/004 全 12 项 x 期望。
mod r6924_column_baseline_face_pin;
/// R6925 last 基线链钉测（k383㉕）：叶末行导出＋块容器 last 链＋交换帧落位
/// 换算＋htb flex 域竖排空叶底缘合成——flex-align-baseline-005 三项 20/0/50、
/// overflow-001 t2 plain−inner Δ=35。
mod r6925_strut_last_baseline_pin;
/// R6926 table flex 基线真深度重对齐钉测（k383㉝）：table-001 判例 4 组全量
/// 锚——div y 45/95/20/70（重对齐后恰中 chrome 判例）＋table y 恒 0 守卫
///（flex-align-baseline-table-001 逐字同源；预修复 got 6/206/210/210）。
mod r6926_table_flex_baseline_pin;
/// R6927 zone last baseline flavor 钉测（k383㉗）：R6922 zone 根
/// `align-items: last baseline` 归一 BASELINE 后容器 flavor 旗保真——行向基线
/// 消费/组拆分按旗取 last 通道——flex-align-baseline-006/007 三项 20/0/55。
mod r6927_zone_baseline_flavor_pin;
/// R6928 line-clamp last 基线预算切片钉测（k383㉘）：line-clamp Count(n) 叶测
/// 量末基线取预算内末可见行盒——flex-align-baseline-line-clamp-001 三判例
/// 30/110/70（110 判别域 vs 未裁 190 形）。
mod r6928_line_clamp_last_baseline_pin;
/// R6929 line-clamp 嵌套块逐行预算下传钉测（k383㉙）：块链经 inputs 下传剩余
/// 预算、子容器经 lines_consumed 回报——嵌套三形（wrapping div/span+div/
/// block-in-inline）110（100 树内系；descent 缺失 190 形）＋first/≤cap 守卫。
mod r6929_line_clamp_nested_budget_pin;
/// R6931 v-rl 转置 clamp 切片驻留钉测（k383㉛）：预算耗尽流内子 end 对齐边界
/// 驻留、extent 收缩 220→140——002 判例 first 95（175 形）＋last/≤cap/恰 cap
/// 守卫（002 页 flex-align-baseline-line-clamp-002 逐字同源）。
mod r6931_vertical_clamp_shrink_pin;
/// R6932 vm 表 flex 基线真深度重对齐钉测（k383㉞）：table-002/003 转置孪生
/// 判例 4 组全量锚——div x 115/65（v-rl）/45/95（v-lr）＋table x 恒 0 守卫
///（逐字同源；预修复 got 16/2/2/16）。
mod r6932_vm_table_flex_baseline_pin;
/// R6933 v-lr 转置 clamp 切片链钉测（k383㉜）：前进量 = 帧 y + kid
/// margin-block-start、park/extent/预算切片链门放行 v-lr——003 判例 12 组
/// 全量锚（first 15／last 95／2 行 last 55 守卫；003 页
/// flex-align-baseline-line-clamp-003 逐字同源）。
mod r6933_vertical_clamp_vlr_pin;
/// R6935 grid 容器基线导出钉测（k383㉟）：last-baseline 行 flush-end 线 +
/// 无参与 last 侧行尾项合成（taffy-local 臂；逐字同源；预修复
/// 35/100/35/100/25/115 形）。
mod r6935_grid_container_baseline_pin;
/// R6936 grid 容器基线 vm 域消费钉测（k383㊱）：G5 链 grid 分支读 taffy
/// 导出（vrl 镜像/vlr 直读）+ 无参与行合成按容器写向分支（htb 底缘/vm
/// 中央；002/003 逐字同源；预修复 vrl 110/48/110/48/115/53 复制形）。
mod r6936_grid_baseline_vm_pin;

/// R6940 out-of-flow CB used-height descendant inset % 钉测（k383㊲）：
/// abspos 盒 descendant top:50% 对 used height 解析（css-position-3
/// §relpos-insets；A/B/C/D 四锚，B＝k383⑭ 翻面页逐字形）。
mod r6940_abspos_cb_used_height_pin;

/// R6941 fixed 块级 OOF static position 钉测（k383㊳）：⑭ 块化后 fixed 与 abs
/// 同域但三通道 abs-only 门留白——R4017/R5227 门扩展＋10.5 垂直块流臂收编；
/// 双文档等值契约五形状（static-position-through-absolute-in-inline-
/// containing-block.html 逐字形）。
mod r6941_abspos_fixed_static_position_pin;

/// R6942 R109 匿名片段内嵌套块级化 OOF 锚＋盒回填钉测（k383㊴）：⑭ 块化后
/// 行内 wrapper 内嵌套 abs img 无盒（R109 block_mixed 匿名叶无子树）＋
/// multicol 宿主片段盒 compute_final 早退吞锚 merge；双文档等值契约
/// （abspos-in-inline-containing-block-after-spanner.html 无 insets 形）。
mod r6942_fragment_oof_backfill_pin;

/// R6943 multicol 域行内 CB absolute 盒落位＋内容块级行跨列碎片化钉测
///（k383㊵）：全 auto 静态位＝末行底（90）、top:0 inset＝锚行 content area
/// 顶（65）、内容行越列贪心断到列 2 顶（x＋pitch、y 列顶推进）；
/// abspos-in-inline-containing-block-fragmentation.html 双形逐值。
mod r6943_multicol_abs_content_fragment_pin;

/// R6944 fieldset flex 基线真深度重对齐钉测（k383㊶）：fieldset-001/002/003
/// 判例 2 组全量 × 3 页锚——div y 20/40（htb）/ x 35/15（v-rl 镜式）/ 25/45
///（v-lr 直式）＋fieldset offset 恒 0 守卫（逐字同源；预修复 got 001 y
/// 10/50、002 x 29/5、003 x 15/49）。
mod r6944_fieldset_flex_baseline_pin;

/// rk503c3 grid 容器 abspos 静态位 content-edge 臂钉测（css-grid-2 §10.2）。
mod rk503c3_grid_abspos_static_pin;

/// rk503c4 sizing-001 grid abspos definite-placement 双臂自洽钉测（css-grid-1
/// §9.2 + css-grid-2 §10.2，htb 两变体）。
mod rk503c4_sizing001_probe;

/// rk503c5 竖排 rtl 文本测量 NaN 收口钉测（R5503 镜像 INFINITY 域）。
mod rk503c5_vert_rtl_nan_pin;

/// rk503c6 竖排纯文本 float 盒高 = 行内 extent 钉测（R4428 viv 臂扩面，§7.1 交换帧）。
mod rk503c6_vert_float_extent_pin;

/// rk503c7 竖排 synth 路径 abspos shrink/over-constrained 钉测（R4430 刀⑦扩面）。
mod rk503c7_vert_abspos_synth_pin;
mod rk510_pct_padding_axis_pin;

/// rk520 刀⑨ 正交子行内轴自约束钉测（css-writing-modes-3 §7.3.1/§7.3.2，
/// available-size-021/022 缩形矩阵）。
mod rk520_ortho_inline_clamp_pin;

/// rk520b 刀⑨b 正交正向面镜像钉测。
mod rk520b_ortho_mirror_inline_pin;

/// rk520c 刀⑩ abspos calc-% 宽高视口 CB 求值钉测。
mod rk520c_ortho_abspos_calc_pct_pin;
/// rk520d 刀⑪a vertical 容器 float/正交子 % 物理高钉测。
mod rk520d_vert_float_pct_height_pin;

/// rk520g 刀⑪d 表 % 高 definite 链 + §17.5.3 行展开钉测。
mod rk520g_table_pct_height_pin;

/// rk520h 刀⑫ stretch() 函数 margin box 拟合钉测（css-sizing-4
/// §funcdef-width-stretch）。
mod rk520h_stretch_func_pin;

/// rk514 刀⑭ stretch() height 槽定值链向下传播＋竖排 % margin 基钉测
///（css-sizing-4 §funcdef-width-stretch + css-writing-modes-3 §5.2）。
mod rk514_stretch_block_size_chain_pin;

/// rk515 刀⑮ stretch() abspos 槽父子代定值链＋min-height 槽 aspect-ratio 传递钉测
///（css-sizing-4 §funcdef-width-stretch + §aspect-ratio-size-transfers）。
mod rk515_stretch_abspos_slot_pin;

/// rk516 刀⑯ stretch() replaced 槽探针——inline-size 槽遮蔽面＋max-content 容器
/// 固有贡献面＋min 槽 aspect-ratio 传导入贡献（css-sizing-4 §funcdef-width-stretch
/// + css-sizing-3 §intrinsic-contribution）。
mod rk516_stretch_replaced_pin;

/// rk517 刀⑰ stretch() 非 replaced 槽固有贡献探针——width 槽 margin-box arg
/// 全额入账（min/max-content 同值）＋min/max 槽 clamp＋frame 地板＋% margin →0
///（css-sizing-4 §intrinsic-contribution + css-sizing-3 §5.1/§5.2）。
mod rk517_stretch_contribution_pin;

/// rk518 刀⑱ stretch() flex/grid item 槽消费探针——grid item width/max-width
/// 槽对 grid area 解算＋height 槽 margin-box 折算＋flex 容器交叉轴 height 槽
/// → item 交叉拉伸/% 高/ar 传递 main 尺寸（css-sizing-4 + css-grid-1
/// §grid-item-sizing + css-flexbox-1 §algo-main-item）。
mod rk518_stretch_flex_grid_item_pin;

/// rk519 刀⑲ flex 容器主轴 intrinsic 测量探针——§9.9.1.1 Ideal Algorithm（desired
/// flex fraction 线内取最大）＋§9.9.3 item 贡献＋§4.5 automatic minimum 地板＋min_mode
/// 线程化分离（css-flexbox-1 §9.9）。
mod rk519_flex_container_intrinsic_pin;

mod morning_footer_flex_tests;
/// rk521 刀㉑ flex-basis:content 主轴槽探针——content 基 item 声明主轴 size 视为
/// auto（§7.2.2 + §9.2.2.B），tree build 清 taffy 主轴 size 槽落 §9.2.2.E
/// max-content base（row/column 双向；WPT flexbox-flex-basis-content-001a/b 锚形）。
mod rk521_flex_basis_content_pin;

/// morning article：pre 内块级 code 长高后，后续兄弟须保留折叠 margin。
mod morning_pre_grow_margin_tests;

/// CSS Grid 1 §11.1 / CSS Box Alignment 3 §8.3：混合 calc gap 与多行定宽 inline-grid 钉测。
mod grid_gutters_calc_tests;

/// css-sizing-4 §5 块轴 min 侧固有 keyword（min-content/max-content）taffy 槽映射钉测。
mod k38450_flex_min_keyword_height_tests;

/// k38458 刀：竖排 flex 根 item 豁免 viv 叶 quirk 域——orthog_mixed_block_extent
/// 域 A/B 的 flex/grid item 门（css-flexbox-1 §9.4 交叉尺寸容器解析 +
/// css-writing-modes-3 §7.1 viv 叶域边界）。
mod k38458_flex_item_viv_leaf_exempt_tests;

/// k38460 刀：块轴 min/max-height content 关键字钳制的内容高测量坐标口径——
/// in-flow 子 extent 去双重 content_top 扣除（css-flexbox §9.9.2 × css-sizing §5.2）。
mod k38460_kw_height_content_top_tests;
mod k38461_flex_item_stretch_cross_cb_tests;
mod k38462_flex_column_stretch_cross_basis_tests;
mod k38463_flex_kw_mincontent_tests;
