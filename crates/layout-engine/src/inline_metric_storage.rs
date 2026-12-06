//! Stores IFC fragment metrics required by the paint fallback path.

use std::collections::HashMap;
use std::sync::OnceLock;

use zero_dom::{Document, NodeId, NodeKind};
use zero_style_system::ComputedStyle;

use crate::inline::{InlineFormattingContext, TextFragment};
use crate::types::LayoutBox;

fn resolve_word_spacing_for_paint(value: &zero_style_system::property::types::LengthValue, font_size: f32) -> f32 {
    match value {
        zero_style_system::property::types::LengthValue::Px(v) => *v as f32,
        zero_style_system::property::types::LengthValue::Percentage(p) => font_size * (*p as f32 / 100.0),
        other => zero_style_system::computed::resolve_length(other, font_size as f64, None, None) as f32,
    }
}

fn metric_dedup_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_IFC_METRIC_DEDUP").as_deref() != Ok("0"))
}

/// Stores per-node metrics from the final IFC fragments.
pub(crate) fn store_font_sizes_from_ifc(
    inline_ctx: &InlineFormattingContext,
    box_node: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    // R5235：R1576 递归臂触发集落盒——paint Path B（空 styles）重跑 IFC 时
    // `inline_elem_has_nested_inline_block` 恒 false，须读本集逐位镜像同一分叉
    //（见 `LayoutBox.inline_nested_atomic_nodes` 字段文档）。
    if crate::inline::nested_atomic_signal_enabled() {
        box_node.inline_nested_atomic_nodes = inline_ctx.nested_atomic_walk_nodes.borrow().clone();
    }
    store_font_sizes_from_ifc_mode(inline_ctx, box_node, doc, styles, metric_dedup_enabled());
}

fn store_font_sizes_from_ifc_mode(
    inline_ctx: &InlineFormattingContext,
    box_node: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    dedup: bool,
) {
    let mut store = |frag: &TextFragment| {
        box_node.text_node_font_sizes.insert(frag.node_id, frag.font_size);
        // R1464: paint Path B has no style map, so retain the fragment owner's
        // family and font-size-adjust values under the fragment NodeId.
        let font_owner = if styles.contains_key(&frag.node_id)
            || doc
                .get(frag.node_id)
                .is_some_and(|node| matches!(node.kind, NodeKind::Element(_)))
        {
            Some(frag.node_id)
        } else {
            doc.parent_node(frag.node_id)
        };
        let font_style = font_owner.and_then(|owner| styles.get(&owner));
        box_node.text_node_font_families.insert(
            frag.node_id,
            font_style.map(|style| style.font_family.clone()).unwrap_or_default(),
        );
        if let Some(style) = font_style {
            box_node
                .text_node_font_size_adjust
                .insert(frag.node_id, style.font_size_adjust.clone());
            // R3840/R5337：plaintext 恢复 + isolate（含 `<bdi>`）回退门，按 owner
            // 元素 id 存 `path_bidi_nodes`（Path B 空 styles 恢复通道）。
            if matches!(
                style.unicode_bidi,
                zero_style_system::UnicodeBidiValue::Plaintext
                    | zero_style_system::UnicodeBidiValue::Isolate
                    | zero_style_system::UnicodeBidiValue::IsolateOverride
            ) && let Some(owner) = font_owner
            {
                let nodes = box_node.path_bidi_nodes.get_or_insert_with(Default::default);
                if matches!(style.unicode_bidi, zero_style_system::UnicodeBidiValue::Plaintext) {
                    nodes.plaintext.insert(owner);
                } else {
                    nodes.isolated.insert(owner);
                }
            }
            // R3840：元素级 bidi-override——按文本节点 id 存方向，paint Path B 恢复
            // per-run 字符反转（collect 的 text-node 分支按 owner 键读取）。
            if matches!(style.unicode_bidi, zero_style_system::UnicodeBidiValue::BidiOverride) {
                box_node.text_node_bidi_overrides.insert(
                    frag.node_id,
                    matches!(style.direction, zero_style_system::DirectionValue::Rtl),
                );
            }
        }
        box_node.text_node_is_ahem.insert(frag.node_id, frag.is_ahem);
        // R3778：run 级有效 white-space 存储供 paint Path B 重跑 IFC 恢复行断。
        // 双键：文本节点 id + 其 owner 元素 id（paint Path B 的 element 分支按元素 id
        // 收集整段 text_content，查 owner 键）。
        if let Some(ws) = frag.ws_override {
            box_node.text_node_ws_overrides.insert(frag.node_id, ws);
            if let Some(owner) = font_owner {
                box_node.text_node_ws_overrides.insert(owner, ws);
            }
        }
        // R4374：回退链垂直度量存储（layout 趟最终行盒贡献）供 paint Path B 复用。
        // 双键同 white-space（文本节点 id + owner 元素 id——Path B 的扁平化分支按
        // 元素 id 查）。
        if frag.glyph_ascent != 0.0 || frag.glyph_descent != 0.0 {
            box_node
                .text_node_glyph_verticals
                .insert(frag.node_id, (frag.glyph_ascent, frag.glyph_descent));
            if let Some(owner) = font_owner {
                box_node
                    .text_node_glyph_verticals
                    .insert(owner, (frag.glyph_ascent, frag.glyph_descent));
            }
        }
        box_node
            .text_node_letter_spacing
            .insert(frag.node_id, frag.letter_spacing);
        if let Some(style) = font_style {
            box_node.text_node_word_spacing.insert(
                frag.node_id,
                resolve_word_spacing_for_paint(&style.word_spacing, frag.font_size),
            );
            // R4310：竖排 writing-mode 元素信号（FLAT_CHILD_WALK 竖排子门）。竖排子
            // 经 layout 侧同一判定门必然走 flatten 持有 run（owner = 元素自身），
            // 故按 run owner 填充覆盖完备；paint Path B（空 styles）据此复现 layout
            // 侧「不展开竖排子」的判定，两段形状恒等。
            if matches!(
                style.writing_mode,
                zero_style_system::WritingModeValue::VerticalRl | zero_style_system::WritingModeValue::VerticalLr
            ) && let Some(owner) = font_owner
            {
                box_node.inline_vertical_nodes.insert(owner);
            }
        }
        // R4312：块级元素子信号（FLAT_CHILD_WALK 块子门）——含块级子的 inline 走
        // R109 block-in-inline 机制，walk 展开会改变盒树/intrinsic 测量。按 run
        // owner 填充（经 layout 同一判定门该元素必走 flatten 持有 run，覆盖完备）。
        if let Some(owner) = font_owner
            && doc.child_nodes(owner).iter().any(|&gc| {
                doc.get(gc).is_some_and(|n| matches!(n.kind, NodeKind::Element(_)))
                    && styles.get(&gc).is_some_and(|st| {
                        // R5446（CSS2 §9.3.1）：float 离流盒排除——与 layout 侧
                        // `has_block_level_child` 同款（storage 信号必须镜像 layout 判定，
                        // 否则 paint Path B 分段分歧）。kill-switch `ZW_NESTED_INLINE_FLOAT=0`。
                        !(crate::inline::nested_float::nested_inline_float_enabled()
                            && !matches!(st.float, zero_css_parser::values::FloatValue::None))
                            && !matches!(
                                st.display,
                                zero_css_parser::values::DisplayValue::Inline
                                    | zero_css_parser::values::DisplayValue::InlineBlock
                                    | zero_css_parser::values::DisplayValue::InlineFlex
                                    | zero_css_parser::values::DisplayValue::InlineGrid
                                    | zero_css_parser::values::DisplayValue::InlineTable
                            )
                    })
            })
        {
            box_node.inline_block_child_nodes.insert(owner);
        }
        // t-trending（CSS2 §9.2.1.1）：在流块级元素子信号——flatten 泄漏门（块子文本
        // 不扁平进宿主 IFC）的 Path B 判定，谓词比 R4312 块子门窄：离流
        //（position:absolute/fixed）块子不入块流、不触发匿名块拆分
        //（position-relative-003/004/005 实证），故不计入。经 layout 同一判定门该
        // 元素必走 flatten 持有 run（owner = 元素自身），覆盖完备同上。
        if let Some(owner) = font_owner
            && doc.child_nodes(owner).iter().any(|&gc| {
                doc.get(gc).is_some_and(|n| matches!(n.kind, NodeKind::Element(_)))
                    && styles.get(&gc).is_some_and(|st| {
                        !matches!(
                            st.position,
                            zero_css_parser::values::PositionValue::Absolute
                                | zero_css_parser::values::PositionValue::Fixed
                        ) && !(crate::inline::nested_float::nested_inline_float_enabled()
                            && !matches!(st.float, zero_css_parser::values::FloatValue::None))
                            && !matches!(
                                st.display,
                                zero_css_parser::values::DisplayValue::None
                                    | zero_css_parser::values::DisplayValue::Inline
                                    | zero_css_parser::values::DisplayValue::InlineBlock
                                    | zero_css_parser::values::DisplayValue::InlineFlex
                                    | zero_css_parser::values::DisplayValue::InlineGrid
                                    | zero_css_parser::values::DisplayValue::InlineTable
                            )
                    })
            })
        {
            box_node
                .inline_flow_block_child_nodes
                .get_or_insert_with(Box::default)
                .insert(owner);
        }
        // R5177：color 差异元素信号（FLAT_CHILD_WALK 折回门）——computed color 与父
        // 元素不同的 inline 子被 layout 侧同一判定门拆为独立 run（owner = 元素自身），
        // 故按 owner 复算同一对比较（owner.color vs 父元素 color ≡ 折回臂直判的
        // gc.color vs walk 层 color）填充覆盖完备；paint Path B（空 styles）据此
        // 复现「不折回归因外层」，两段归因恒等。
        if let Some(owner) = font_owner
            && let Some(owner_style) = styles.get(&owner)
            && let Some(parent_color) = doc
                .parent_node(owner)
                .and_then(|pid| styles.get(&pid))
                .map(|s| &s.color)
            && parent_color != &owner_style.color
        {
            box_node.inline_color_divergent_nodes.insert(owner);
        }
        // R4440：vertical 帧的 fragment 宽高转置（width=列宽=line-height、height=行内
        // advance）——存 line_height 槽须取 frag.width，否则 paint Path B 的
        // line_height_overrides 读到 advance（80/140）→ vrl 列高=advance → 列 x =
        // block_extent−advance 负值出盒（block-flow-direction-vrl-009 残差 0.78pp 实证）。
        let line_height_metric = if box_node.writing_mode.is_vertical_block_flow() {
            frag.width
        } else {
            frag.height
        };
        box_node.text_node_line_heights.insert(frag.node_id, line_height_metric);
        if let Some(ratio) = inline_ctx.ascent_ratio_overrides.get(&frag.node_id) {
            box_node.text_node_ascent_ratios.insert(frag.node_id, *ratio);
        } else {
            box_node.text_node_ascent_ratios.remove(&frag.node_id);
        }
        // R1012: text-transform belongs to the text node's parent style but is
        // restored by fragment NodeId when paint reruns IFC with empty styles.
        if doc
            .get(frag.node_id)
            .is_some_and(|node| matches!(node.kind, NodeKind::Text(_)))
            && let Some(parent) = doc.parent_node(frag.node_id)
        {
            let transform = styles
                .get(&parent)
                .map(|style| style.text_transform)
                .unwrap_or(zero_style_system::TextTransformValue::None);
            box_node.text_node_text_transform.insert(frag.node_id, transform);
        } else if let Some(style) = styles.get(&frag.node_id) {
            // R4382：扁平化 run（node_id = inline 元素自身，span 文本 / walk flush）——
            // transform 存元素 id；paint Path B re-key 时元素键直通（不再映射到父）。
            box_node
                .text_node_text_transform
                .insert(frag.node_id, style.text_transform);
        }
        // R5247：行高槽同 R4440 转置——vertical 下 frag.height = 行内 advance（非行高），
        // 扁平化 run 的 Path B/measure 重建（build_flatten_run_for_element / walk flush
        // 的 inline_element_metrics 三级回退）读到 advance 当行高（h1 32px 下 span run
        // lh=32 vs 直系文本 37），vertical_text_runs_are_compatible 判 false 拆列推进
        //（text-transform-fullwidth-004/005：span 与兄弟文本同位叠画实证）。
        box_node
            .inline_element_metrics
            .insert(frag.node_id, (frag.font_size, line_height_metric));
        box_node
            .inline_element_margins
            .insert(frag.node_id, (frag.margin_left, frag.margin_right));
        if frag.padding_left != 0.0 || frag.padding_right != 0.0 {
            box_node
                .inline_element_paddings
                .get_or_insert_with(crate::NodeIdMap::default)
                .insert(frag.node_id, (frag.padding_left, frag.padding_right));
        }
    };

    if dedup {
        // OPTIMIZATION: split words and wrapped lines commonly form adjacent
        // runs for one text node. Delaying one fragment keeps the last value
        // in each run without adding another NodeId hash table.
        let mut pending: Option<&TextFragment> = None;
        for line in &inline_ctx.lines {
            for frag in &line.runs {
                if pending.is_some_and(|previous| previous.node_id != frag.node_id) {
                    store(pending.take().expect("pending fragment"));
                }
                pending = Some(frag);
            }
        }
        if let Some(frag) = pending {
            store(frag);
        }
    } else {
        for line in &inline_ctx.lines {
            for frag in &line.runs {
                store(frag);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::{LineBox, TextFragment};
    use zero_css_parser::values::VerticalAlignValue;

    fn fragment(node_id: NodeId, font_size: f32, height: f32) -> TextFragment {
        TextFragment {
            ws_override: None,
            ruby_rt_ascent: 0.0,
            glyph_ascent: 0.0,
            glyph_descent: 0.0,
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height,
            text: "word".to_string(),
            source: None,
            node_id,
            font_size,
            vertical_align: VerticalAlignValue::Baseline,
            is_ahem: font_size > 10.0,
            letter_spacing: font_size / 10.0,
            margin_left: font_size,
            margin_right: height,
            padding_left: font_size,
            padding_right: height,
            margin_top: 0.0,
            margin_bottom: 0.0,
            baseline: font_size,
            anchored_baseline_y: 0.0,
        }
    }

    #[test]
    fn dedup_preserves_last_fragment_values() {
        let mut doc = Document::new();
        let root = doc.root();
        let owner = doc.create_element("div");
        doc.append_child(root, owner).unwrap();
        let text = doc.create_text_node("first second");
        doc.append_child(owner, text).unwrap();
        let other_text = doc.create_text_node("middle");
        doc.append_child(owner, other_text).unwrap();

        let mut style = ComputedStyle::default();
        style.font_family = vec!["Ahem".to_string()];
        style.unicode_bidi = zero_style_system::UnicodeBidiValue::Plaintext;
        let styles = HashMap::from([(owner, style)]);

        let mut inline_ctx = InlineFormattingContext::new(20.0);
        inline_ctx.lines = vec![
            LineBox {
                y: 0.0,
                height: 12.0,
                runs: vec![fragment(text, 10.0, 12.0)],
                baseline_y: 10.0,
                ascent: 10.0,
                descent: 2.0,
            },
            LineBox {
                y: 12.0,
                height: 16.0,
                runs: vec![fragment(other_text, 14.0, 16.0)],
                baseline_y: 14.0,
                ascent: 14.0,
                descent: 2.0,
            },
            LineBox {
                y: 28.0,
                height: 24.0,
                runs: vec![fragment(text, 20.0, 24.0)],
                baseline_y: 20.0,
                ascent: 20.0,
                descent: 4.0,
            },
        ];

        let mut legacy = LayoutBox::default();
        let mut optimized = LayoutBox::default();
        store_font_sizes_from_ifc_mode(&inline_ctx, &mut legacy, &doc, &styles, false);
        store_font_sizes_from_ifc_mode(&inline_ctx, &mut optimized, &doc, &styles, true);

        assert_eq!(optimized.text_node_font_sizes, legacy.text_node_font_sizes);
        assert_eq!(optimized.text_node_is_ahem, legacy.text_node_is_ahem);
        assert_eq!(optimized.text_node_letter_spacing, legacy.text_node_letter_spacing);
        assert_eq!(optimized.text_node_word_spacing, legacy.text_node_word_spacing);
        assert_eq!(optimized.text_node_line_heights, legacy.text_node_line_heights);
        assert_eq!(optimized.text_node_text_transform, legacy.text_node_text_transform);
        assert_eq!(optimized.path_bidi_nodes, legacy.path_bidi_nodes);
        assert_eq!(optimized.text_node_font_families, legacy.text_node_font_families);
        assert_eq!(optimized.text_node_font_size_adjust, legacy.text_node_font_size_adjust);
        assert_eq!(optimized.inline_element_metrics, legacy.inline_element_metrics);
        assert_eq!(optimized.inline_element_margins, legacy.inline_element_margins);
    }
}
