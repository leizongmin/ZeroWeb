//! CSS Inline Layout 3 `initial-letter` 首字下沉/上浮盒合成。
//!
//! 在 `inject_pseudo_text_nodes` 之后、布局之前，为声明了非 `normal`
//! `::first-letter { initial-letter: <size> [drop | raise | <sink>]? }` 的块容器
//! 剥离首个行内文本节点的首字母簇并合成浮动 `zw-pseudo` 首字盒。
//!
//! https://drafts.csswg.org/css-inline-3/#initial-letter-styling

use std::collections::HashMap;

use zero_css_parser::values::{
    BoxSizingValue, ClearValue, ColorValue, DisplayValue, FloatValue, LengthValue, OverflowValue, PositionValue,
};
use zero_dom::{Document, NodeId, NodeKind};
use zero_render_foundation::font::loader::{FontLoader, InitialLetterGlyphMetrics};
use zero_style_system::property::keyword_extras::parse_initial_letter_value;
use zero_style_system::property::types::{LineHeightValue, TabSizeValue, TextIndentValue, WhiteSpaceValue};
use zero_style_system::{ComputedStyle, DirectionValue, WritingModeValue};

use crate::paint::painter::text::text_shaping::first_letter_cluster_len_digraph;

/// 为文档中所有声明了有效 `initial-letter` 的块容器合成首字浮动盒。
///
/// 无 `initial-letter` 声明时 O(styles) 单遍早退，对常规页面零开销。
/// https://drafts.csswg.org/css-inline-3/#initial-letter-styling
pub(crate) fn inject_initial_letter_boxes(
    doc: &mut Document,
    styles: &mut HashMap<NodeId, ComputedStyle>,
    font_loader: Option<&FontLoader>,
    font_resolver: &HashMap<String, u32>,
) {
    let has_any = styles.values().any(|st| {
        !st.initial_letter_synthesized
            && st.first_letter_pseudo.as_deref().is_some_and(|fl| {
                fl.keyword_extras
                    .get("initial-letter")
                    .and_then(|v| parse_initial_letter_value(v))
                    .is_some()
            })
    });
    if !has_any {
        return;
    }

    let mut ordered_blocks: Vec<(NodeId, f32, f32)> = Vec::new();
    collect_initial_letter_blocks(doc, doc.root(), styles, &mut ordered_blocks);

    for (block_id, size, sink) in ordered_blocks {
        let Some(parent_st) = styles.get(&block_id).cloned() else {
            continue;
        };
        let Some(fl_st) = parent_st.first_letter_pseudo.as_deref().cloned() else {
            continue;
        };
        if !is_initial_letter_eligible_block(&parent_st) {
            continue;
        }

        let is_dutch = element_lang_is_dutch(doc, block_id);
        let Some(found) = find_first_letter_text(doc, block_id, styles, &parent_st, is_dutch) else {
            continue;
        };

        let metrics = resolve_metrics(font_loader, font_resolver, &parent_st, &fl_st, &found.cluster);
        let fs_p = resolve_px(&parent_st.font_size, 16.0, 16.0).max(1.0);
        let line_height = resolve_line_height(&parent_st, &metrics.parent, fs_p);
        let wm = parent_st.writing_mode.clone();
        let is_upright_vertical = matches!(wm, WritingModeValue::VerticalLr | WritingModeValue::VerticalRl)
            && !parent_st.writing_mode_sideways_lr
            && !parent_st.writing_mode_sideways_rl;
        let is_rtl = matches!(parent_st.direction, DirectionValue::Rtl);

        // https://drafts.csswg.org/css-inline-3/#initial-letter-box-size
        let cap_p = metrics.parent.cap_ratio * fs_p;
        let h_cap = (size - 1.0) * line_height + cap_p;
        let cap_ratio_il = metrics.initial.cap_ratio.max(0.1);
        let fs_il = (h_cap / cap_ratio_il).max(1.0);

        let (box_block_size, box_inline_size, auto_block_start_offset, glyph_inner_offset) = if is_upright_vertical {
            // 直排垂直书写模式采用中央对齐：首字盒以 size * line_height 居中。
            let block_sz = fs_il;
            let inline_sz = metrics.initial.advance_ratio * fs_il;
            let offset = (size * line_height - block_sz) * 0.5;
            (block_sz, inline_sz, offset, 0.0)
        } else {
            // 水平与 sideways 书写模式采用字母基线/大写字母顶对齐（css-inline-3 §initial-letter-block-position）。
            let ascent_p = metrics.parent.ascent_ratio * fs_p;
            let descent_p = metrics.parent.descent_ratio * fs_p;
            let half_leading_p = (line_height - (ascent_p + descent_p)) * 0.5;
            let cap_top_first_line = half_leading_p + (ascent_p - cap_p);

            let ascent_il = metrics.initial.ascent_ratio * fs_il;
            let cap_il = cap_ratio_il * fs_il;
            let ink_ascent = metrics.initial.ink_ascent_ratio * fs_il;
            let ink_descent = metrics.initial.ink_descent_ratio * fs_il;
            let block_sz = (ink_ascent + ink_descent).max(1.0);
            let inline_sz = metrics.initial.advance_ratio * fs_il;
            let offset = cap_top_first_line + (cap_il - ink_ascent);
            let inner_dy = -(ascent_il - ink_ascent);
            (block_sz, inline_sz, offset, inner_dy)
        };

        // 超深下沉（sink > size）：盒块尾排斥边界需延伸至第 sink 行行尾。
        let extra_block_end = if sink > size {
            (sink * line_height - (auto_block_start_offset + box_block_size)).max(0.0)
        } else {
            0.0
        };
        // 上浮/半下沉（size > sink）：后续正文整体向块尾下推 (size - sink) * line_height。
        let protrusion = ((size - sink) * line_height).max(0.0);

        // 保留式白空间前导制表符（如 `white-space: pre` 下的 `\tAbc`）：按父字号 tab_size
        // 位宽作为首字盒的 inline-start padding，使 `::first-letter` 背景铺满前导制表符区域。
        let tab_padding_inline_start = if found.leading_tabs > 0 {
            let one_tab_px = match &parent_st.tab_size {
                TabSizeValue::Number(n) => {
                    let space_adv = resolve_space_advance(font_loader, font_resolver, &parent_st, fs_p);
                    (*n as f32).max(0.0) * space_adv
                }
                TabSizeValue::Length(len) => resolve_px(len, fs_p, fs_p).max(0.0),
            };
            (found.leading_tabs as f32) * one_tab_px
        } else {
            0.0
        };

        let float_side = if is_rtl { FloatValue::Right } else { FloatValue::Left };

        let mut author_mt = resolve_px(&fl_st.margin_top, fs_il, fs_p);
        let mut author_mb = resolve_px(&fl_st.margin_bottom, fs_il, fs_p);
        let mut author_ml = resolve_px(&fl_st.margin_left, fs_il, fs_p);
        let mut author_mr = resolve_px(&fl_st.margin_right, fs_il, fs_p);

        // CSS Inline 3 §indentation：首行 `text-indent` 沿行内起始方向缩进首字盒。
        // https://drafts.csswg.org/css-inline-3/#indentation
        let indent_px = if !parent_st.text_indent.hanging {
            resolve_px(&parent_st.text_indent.length, fs_p, fs_p)
        } else {
            0.0
        };

        match wm {
            WritingModeValue::HorizontalTb => {
                author_mt += auto_block_start_offset;
                author_mb += extra_block_end;
                if is_rtl {
                    author_mr += indent_px;
                } else {
                    author_ml += indent_px;
                }
            }
            WritingModeValue::VerticalLr => {
                author_ml += auto_block_start_offset;
                author_mr += extra_block_end;
            }
            WritingModeValue::VerticalRl => {
                author_mr += auto_block_start_offset;
                author_ml += extra_block_end;
            }
        }

        // 从原文本节点剥离已提取的前导空白与首字母簇。
        doc.set_text_content(found.text_node, &found.remainder);

        // 构造首字浮动盒样式。
        let mut box_style = fl_st.clone();
        box_style.display = DisplayValue::Block;
        box_style.float = float_side.clone();
        box_style.position = PositionValue::Static;
        box_style.box_sizing = BoxSizingValue::ContentBox;
        box_style.font_size = LengthValue::Px(f64::from(fs_il));
        box_style.line_height = LineHeightValue::Length(LengthValue::Px(f64::from(fs_il)));
        box_style.margin_top = LengthValue::Px(f64::from(author_mt));
        box_style.margin_bottom = LengthValue::Px(f64::from(author_mb));
        box_style.margin_left = LengthValue::Px(f64::from(author_ml));
        box_style.margin_right = LengthValue::Px(f64::from(author_mr));
        box_style.text_indent = TextIndentValue::default();
        box_style.overflow_x = OverflowValue::Visible;
        box_style.overflow_y = OverflowValue::Visible;
        box_style.first_letter_pseudo = None;
        box_style.first_line_pseudo = None;
        box_style.before_pseudo = None;
        box_style.after_pseudo = None;
        box_style.initial_letter_synthesized = false;

        match wm {
            WritingModeValue::HorizontalTb => {
                box_style.width = LengthValue::Px(f64::from(box_inline_size));
                box_style.height = LengthValue::Px(f64::from(box_block_size));
                if tab_padding_inline_start > 0.0 {
                    if is_rtl {
                        let base = resolve_px(&box_style.padding_right, fs_il, fs_p);
                        box_style.padding_right = LengthValue::Px(f64::from(base + tab_padding_inline_start));
                    } else {
                        let base = resolve_px(&box_style.padding_left, fs_il, fs_p);
                        box_style.padding_left = LengthValue::Px(f64::from(base + tab_padding_inline_start));
                    }
                }
            }
            WritingModeValue::VerticalLr | WritingModeValue::VerticalRl => {
                box_style.width = LengthValue::Px(f64::from(box_block_size));
                box_style.height = LengthValue::Px(f64::from(box_inline_size));
            }
        }

        // 创建合成首字盒节点，插入到首个文本节点（或其行内祖先）之前。
        let il_el = doc.create_element("zw-pseudo");
        if let Some(node) = doc.get_mut(il_el) {
            node.synthetic = true;
        }
        doc.set_attribute(il_el, "data-zw-pseudo", "::first-letter");

        if glyph_inner_offset.abs() > 0.01 && matches!(wm, WritingModeValue::HorizontalTb) {
            let inner_el = doc.create_element("zw-pseudo");
            if let Some(node) = doc.get_mut(inner_el) {
                node.synthetic = true;
            }
            let text_id = doc.create_text_node(&found.cluster);
            if let Some(node) = doc.get_mut(text_id) {
                node.synthetic = true;
            }
            let _ = doc.append_child(inner_el, text_id);
            let _ = doc.append_child(il_el, inner_el);

            let mut inner_style = box_style.clone();
            inner_style.float = FloatValue::None;
            inner_style.clear = ClearValue::None;
            inner_style.background_color = ColorValue::Transparent;
            inner_style.background_image.clear();
            inner_style.padding_top = LengthValue::Px(0.0);
            inner_style.padding_bottom = LengthValue::Px(0.0);
            inner_style.padding_left = LengthValue::Px(0.0);
            inner_style.padding_right = LengthValue::Px(0.0);
            inner_style.margin_top = LengthValue::Px(f64::from(glyph_inner_offset));
            inner_style.margin_bottom = LengthValue::Px(0.0);
            inner_style.margin_left = LengthValue::Px(0.0);
            inner_style.margin_right = LengthValue::Px(0.0);
            inner_style.width = LengthValue::Px(f64::from(box_inline_size));
            inner_style.height = LengthValue::Px(f64::from(fs_il));
            styles.insert(inner_el, inner_style);
        } else {
            let text_id = doc.create_text_node(&found.cluster);
            if let Some(node) = doc.get_mut(text_id) {
                node.synthetic = true;
            }
            let _ = doc.append_child(il_el, text_id);
        }

        let _ = doc.insert_before(block_id, il_el, found.insert_anchor);
        styles.insert(il_el, box_style);

        // CSS Inline 3 §initial-letter-floats：同块内首字之后的同侧浮动须清除该首字盒。
        let siblings_after: Vec<NodeId> = doc
            .get(block_id)
            .map(|n| n.children.iter().copied().skip_while(|&c| c != il_el).skip(1).collect())
            .unwrap_or_default();
        for &sib in &siblings_after {
            if let Some(sib_st) = styles.get_mut(&sib)
                && sib_st.float == float_side
            {
                sib_st.clear = match (&sib_st.clear, &float_side) {
                    (ClearValue::Both, _) => ClearValue::Both,
                    (ClearValue::Right, FloatValue::Left) | (ClearValue::Left, FloatValue::Right) => ClearValue::Both,
                    (_, FloatValue::Right) => ClearValue::Right,
                    _ => ClearValue::Left,
                };
            }
        }

        // 上浮/半下沉（size > sink）：将首字盒之后的剩余子节点包入合成块容器并设
        // padding-block-start = protrusion，使正文整体下推同时继续绕排首字浮动盒。
        if protrusion > 0.01 && !siblings_after.is_empty() {
            let wrapper = doc.create_element("zw-pseudo");
            if let Some(node) = doc.get_mut(wrapper) {
                node.synthetic = true;
            }
            let _ = doc.append_child(block_id, wrapper);
            for sib in siblings_after {
                let _ = doc.append_child(wrapper, sib);
            }
            let mut wrapper_style = ComputedStyle::default();
            wrapper_style.display = DisplayValue::Block;
            wrapper_style.font_family = parent_st.font_family.clone();
            wrapper_style.font_size = parent_st.font_size.clone();
            wrapper_style.font_weight = parent_st.font_weight;
            wrapper_style.font_style = parent_st.font_style;
            wrapper_style.line_height = parent_st.line_height.clone();
            wrapper_style.color = parent_st.color;
            wrapper_style.direction = parent_st.direction;
            wrapper_style.writing_mode = wm.clone();
            wrapper_style.writing_mode_sideways_lr = parent_st.writing_mode_sideways_lr;
            wrapper_style.writing_mode_sideways_rl = parent_st.writing_mode_sideways_rl;
            wrapper_style.white_space = parent_st.white_space.clone();
            wrapper_style.text_align = parent_st.text_align;
            wrapper_style.tab_size = parent_st.tab_size.clone();
            wrapper_style.first_line_pseudo = parent_st.first_line_pseudo.clone();
            match wm {
                WritingModeValue::HorizontalTb => {
                    wrapper_style.padding_top = LengthValue::Px(f64::from(protrusion));
                }
                WritingModeValue::VerticalLr => {
                    wrapper_style.padding_left = LengthValue::Px(f64::from(protrusion));
                }
                WritingModeValue::VerticalRl => {
                    wrapper_style.padding_right = LengthValue::Px(f64::from(protrusion));
                }
            }
            styles.insert(wrapper, wrapper_style);
        }

        // 标记宿主块已合成首字盒，防止 paint 侧对剩余正文首个字符二次施加 ::first-letter 着色。
        if let Some(st) = styles.get_mut(&block_id) {
            st.initial_letter_synthesized = true;
        }
    }
}

fn collect_initial_letter_blocks(
    doc: &Document,
    node_id: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    out: &mut Vec<(NodeId, f32, f32)>,
) {
    if let Some(st) = styles.get(&node_id)
        && !st.initial_letter_synthesized
        && let Some((size, sink)) = st
            .first_letter_pseudo
            .as_deref()
            .and_then(|fl| fl.keyword_extras.get("initial-letter"))
            .and_then(|v| parse_initial_letter_value(v))
    {
        out.push((node_id, size, sink));
    }
    let Some(node) = doc.get(node_id) else {
        return;
    };
    for &child in &node.children {
        collect_initial_letter_blocks(doc, child, styles, out);
    }
}

fn is_initial_letter_eligible_block(st: &ComputedStyle) -> bool {
    matches!(
        st.display,
        DisplayValue::Block | DisplayValue::ListItem | DisplayValue::InlineBlock | DisplayValue::FlowRoot
    )
}

struct FoundFirstLetter {
    text_node: NodeId,
    insert_anchor: NodeId,
    cluster: String,
    remainder: String,
    leading_tabs: usize,
}

fn find_first_letter_text(
    doc: &Document,
    block_id: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    block_style: &ComputedStyle,
    is_dutch: bool,
) -> Option<FoundFirstLetter> {
    let block = doc.get(block_id)?;
    for &child in &block.children {
        if let Some(found) = find_in_subtree(doc, child, child, styles, &block_style.white_space, is_dutch) {
            return Some(found);
        }
    }
    None
}

fn find_in_subtree(
    doc: &Document,
    node_id: NodeId,
    top_anchor: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    inherited_ws: &WhiteSpaceValue,
    is_dutch: bool,
) -> Option<FoundFirstLetter> {
    let node = doc.get(node_id)?;
    match &node.kind {
        NodeKind::Text(text) => {
            split_first_letter_from_text(node_id, top_anchor, &text.content, inherited_ws, is_dutch)
        }
        NodeKind::Element(el) => {
            let tag = el.local_name().to_ascii_lowercase();
            if matches!(
                tag.as_str(),
                "br" | "img"
                    | "svg"
                    | "canvas"
                    | "input"
                    | "button"
                    | "select"
                    | "textarea"
                    | "hr"
                    | "script"
                    | "style"
            ) {
                return None;
            }
            let st = styles.get(&node_id);
            if let Some(s) = st
                && (s.display == DisplayValue::None
                    || s.float != FloatValue::None
                    || matches!(s.position, PositionValue::Absolute | PositionValue::Fixed))
            {
                return None;
            }
            let ws = st.map_or(inherited_ws, |s| &s.white_space);
            // 穿透行内后代寻找首个文本节点。
            if st.is_none_or(|s| matches!(s.display, DisplayValue::Inline | DisplayValue::Contents)) {
                for &child in &node.children {
                    if let Some(found) = find_in_subtree(doc, child, top_anchor, styles, ws, is_dutch) {
                        return Some(found);
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn split_first_letter_from_text(
    text_node: NodeId,
    insert_anchor: NodeId,
    text: &str,
    ws: &WhiteSpaceValue,
    is_dutch: bool,
) -> Option<FoundFirstLetter> {
    let preserves_ws = matches!(
        ws,
        WhiteSpaceValue::Pre | WhiteSpaceValue::PreWrap | WhiteSpaceValue::BreakSpaces
    );
    let mut byte_idx = 0usize;
    let mut leading_tabs = 0usize;
    if preserves_ws {
        for (i, ch) in text.char_indices() {
            if ch == '\t' {
                leading_tabs += 1;
                byte_idx = i + ch.len_utf8();
            } else {
                break;
            }
        }
    } else {
        for (i, ch) in text.char_indices() {
            if matches!(ch, ' ' | '\t' | '\n' | '\r' | '\x0C') {
                byte_idx = i + ch.len_utf8();
            } else {
                break;
            }
        }
    }
    let rest = &text[byte_idx..];
    if rest.is_empty() {
        return None;
    }
    let cluster_chars = first_letter_cluster_len_digraph(rest, is_dutch);
    if cluster_chars == 0 {
        return None;
    }
    let split_byte = rest.char_indices().nth(cluster_chars).map_or(rest.len(), |(i, _)| i);
    Some(FoundFirstLetter {
        text_node,
        insert_anchor,
        cluster: rest[..split_byte].to_string(),
        remainder: rest[split_byte..].to_string(),
        leading_tabs,
    })
}

struct ResolvedPairMetrics {
    parent: InitialLetterGlyphMetrics,
    initial: InitialLetterGlyphMetrics,
}

fn default_metrics(cluster: &str) -> InitialLetterGlyphMetrics {
    InitialLetterGlyphMetrics {
        ascent_ratio: 0.8,
        descent_ratio: 0.2,
        cap_ratio: 0.8,
        ink_ascent_ratio: 0.8,
        ink_descent_ratio: 0.2,
        advance_ratio: cluster.chars().count().max(1) as f32,
    }
}

fn lookup_font_id(families: &[String], font_resolver: &HashMap<String, u32>) -> Option<u32> {
    for fam in families {
        let key = fam.trim().trim_matches(|c| c == '"' || c == '\'').to_ascii_lowercase();
        if let Some(&id) = font_resolver.get(&key) {
            return Some(id);
        }
    }
    None
}

fn resolve_metrics(
    font_loader: Option<&FontLoader>,
    font_resolver: &HashMap<String, u32>,
    parent_st: &ComputedStyle,
    fl_st: &ComputedStyle,
    cluster: &str,
) -> ResolvedPairMetrics {
    let fallback = default_metrics(cluster);
    let Some(loader) = font_loader else {
        return ResolvedPairMetrics {
            parent: fallback,
            initial: fallback,
        };
    };
    let parent_m = lookup_font_id(&parent_st.font_family, font_resolver)
        .and_then(|id| loader.initial_letter_glyph_metrics(id, "A"))
        .unwrap_or(fallback);
    let fl_families = if fl_st.font_family.is_empty() {
        &parent_st.font_family
    } else {
        &fl_st.font_family
    };
    let initial_m = lookup_font_id(fl_families, font_resolver)
        .and_then(|id| loader.initial_letter_glyph_metrics(id, cluster))
        .unwrap_or(fallback);
    ResolvedPairMetrics {
        parent: parent_m,
        initial: initial_m,
    }
}

fn resolve_space_advance(
    font_loader: Option<&FontLoader>,
    font_resolver: &HashMap<String, u32>,
    parent_st: &ComputedStyle,
    fs_p: f32,
) -> f32 {
    if let Some(loader) = font_loader
        && let Some(id) = lookup_font_id(&parent_st.font_family, font_resolver)
        && let Some(m) = loader.initial_letter_glyph_metrics(id, " ")
        && m.advance_ratio > 0.0
    {
        return m.advance_ratio * fs_p;
    }
    fs_p
}

fn resolve_line_height(st: &ComputedStyle, m: &InitialLetterGlyphMetrics, fs_p: f32) -> f32 {
    match &st.line_height {
        LineHeightValue::Normal => {
            let natural = (m.ascent_ratio + m.descent_ratio) * fs_p;
            if natural > 0.0 { natural } else { fs_p * 1.2 }
        }
        LineHeightValue::Number(n) => (*n as f32 * fs_p).max(1.0),
        LineHeightValue::Length(len) => resolve_px(len, fs_p, fs_p).max(1.0),
    }
}

fn resolve_px(len: &LengthValue, em_px: f32, parent_px: f32) -> f32 {
    match len {
        LengthValue::Px(v) => *v as f32,
        LengthValue::Em(v) => (*v as f32) * em_px,
        LengthValue::Rem(v) => (*v as f32) * 16.0,
        LengthValue::Percentage(v) => (*v as f32) * 0.01 * parent_px,
        _ => 0.0,
    }
}

fn element_lang_is_dutch(doc: &Document, mut nid: NodeId) -> bool {
    while let Some(node) = doc.get(nid) {
        if let NodeKind::Element(el) = &node.kind
            && let Some(lang) = el.get_attribute("lang")
        {
            let lower = lang.trim().to_ascii_lowercase();
            return lower == "nl" || lower.starts_with("nl-");
        }
        let Some(p) = node.parent else {
            break;
        };
        nid = p;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_initial_synthesizes_float_box_and_strips_first_letter() {
        let mut doc = Document::new();
        let div = doc.create_element("div");
        let text = doc.create_text_node("\nAbc");
        doc.append_child(doc.root(), div).unwrap();
        doc.append_child(div, text).unwrap();

        let mut fl = ComputedStyle::default();
        fl.color = ColorValue::Rgba(0, 255, 0, 255);
        // keyword_extras 为 Arc<HashMap>（default 臂共享空表）——owned map 整体替换
        //（Arc 经 DerefMut 突变非法，且会毒化共享静态空表）。
        fl.keyword_extras = std::sync::Arc::new(HashMap::from([("initial-letter".to_string(), "3 drop".to_string())]));

        let mut div_st = ComputedStyle::default();
        div_st.display = DisplayValue::Block;
        div_st.font_size = LengthValue::Px(20.0);
        div_st.line_height = LineHeightValue::Length(LengthValue::Px(24.0));
        div_st.first_letter_pseudo = Some(Box::new(fl));

        let mut styles = HashMap::new();
        styles.insert(div, div_st);

        inject_initial_letter_boxes(&mut doc, &mut styles, None, &HashMap::new());

        assert!(styles[&div].initial_letter_synthesized);
        assert_eq!(doc.text_content(text).as_deref(), Some("bc"));
        let il_id = doc.get(div).unwrap().children[0];
        let il_st = &styles[&il_id];
        assert_eq!(il_st.float, FloatValue::Left);
        assert_eq!(il_st.font_size, LengthValue::Px(80.0));
        assert_eq!(il_st.width, LengthValue::Px(80.0));
        assert_eq!(il_st.height, LengthValue::Px(80.0));
        assert_eq!(il_st.margin_top, LengthValue::Px(2.0));
        assert_eq!(doc.text_content(il_id).as_deref(), Some("A"));
    }

    #[test]
    fn raise_initial_wraps_remainder_with_protrusion_padding() {
        let mut doc = Document::new();
        let div = doc.create_element("div");
        let text = doc.create_text_node("Abc");
        doc.append_child(doc.root(), div).unwrap();
        doc.append_child(div, text).unwrap();

        let mut fl = ComputedStyle::default();
        // 同上：owned map 整体替换（Arc 经 DerefMut 突变非法）。
        fl.keyword_extras = std::sync::Arc::new(HashMap::from([("initial-letter".to_string(), "3 raise".to_string())]));

        let mut div_st = ComputedStyle::default();
        div_st.display = DisplayValue::Block;
        div_st.font_size = LengthValue::Px(20.0);
        div_st.line_height = LineHeightValue::Length(LengthValue::Px(24.0));
        div_st.first_letter_pseudo = Some(Box::new(fl));

        let mut styles = HashMap::new();
        styles.insert(div, div_st);

        inject_initial_letter_boxes(&mut doc, &mut styles, None, &HashMap::new());

        let children = &doc.get(div).unwrap().children;
        assert_eq!(children.len(), 2);
        let wrapper_st = &styles[&children[1]];
        assert_eq!(wrapper_st.padding_top, LengthValue::Px(48.0));
    }
}
