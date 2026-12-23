//! 失败 `<img>` 的 alt 回退盒尺寸（HTML 渲染 §images-3）。
//!
//! 图像加载失败且元素带 `alt` 时，浏览器用「裂图图标 + alt 文本」代替替换盒。
//! Chrome 实测：图标宽 16px，盒高取行高，宽 = 16 + alt advance。无 `alt` 的失败
//! 图表示空，保持 0×0。未入失败定谳槽的 pending 图不走本臂。
//!
//! https://html.spec.whatwg.org/multipage/rendering.html#images-3

use std::collections::HashMap;

use zero_css_parser::values::LengthValue;
use zero_dom::{Document, NodeId, NodeKind};
use zero_style_system::ComputedStyle;

use crate::image_state;
use crate::inline::{
    AdvanceSourceHandle, FontMetricProviderHandle, estimate_string_width, resolve_font_metrics_with_provider,
};

/// Chrome 裂图图标的 used 宽（CSS px）。morning.work 页脚缺图盒 128 = 16 + alt 112。
pub(crate) const BROKEN_IMG_ICON_PX: f32 = 16.0;

/// 布局期字体度量入口，供 alt 文本 advance 与行高计算。
pub(crate) struct BrokenImgFontCtx<'a> {
    /// 真实字体 advance；缺省时回退估计宽。
    pub advance: Option<&'a AdvanceSourceHandle>,
    /// CSS font-family → font id。
    pub resolver: Option<&'a HashMap<String, u32>>,
    /// 行高度量。
    pub metrics: Option<&'a FontMetricProviderHandle>,
}

/// 把确定失败且带 `alt`、两侧尺寸仍为 auto 的 `<img>` 写入固有尺寸表。
///
/// 已有解码尺寸、ratio / no-ratio 信号、或作者指定了 width/height 的图不改写。
pub(crate) fn fill_broken_img_alt_intrinsic_sizes(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    sizes: &mut HashMap<NodeId, (f32, f32)>,
    ratios: &HashMap<NodeId, f32>,
    no_ratio: &HashMap<NodeId, (Option<f32>, Option<f32>)>,
    fonts: BrokenImgFontCtx<'_>,
) {
    if std::env::var("ZW_BROKEN_IMG_ALT").as_deref() == Ok("0") {
        return;
    }
    for img_id in doc.get_elements_by_tag_name("img") {
        if sizes.contains_key(&img_id) || ratios.contains_key(&img_id) || no_ratio.contains_key(&img_id) {
            continue;
        }
        let Some(style) = styles.get(&img_id) else {
            continue;
        };
        if img_has_specified_size(doc, img_id, style) {
            continue;
        }
        let Some(alt) = doc.get_attribute(img_id, "alt") else {
            continue;
        };
        if !img_src_is_broken(doc, img_id) {
            continue;
        }
        let (font_size, line_height) = resolve_font_metrics_with_provider(Some(style), fonts.metrics);
        let alt_w = measure_alt_advance(&alt, style, font_size, fonts.advance, fonts.resolver);
        let width = (BROKEN_IMG_ICON_PX + alt_w).max(BROKEN_IMG_ICON_PX);
        let height = line_height.max(BROKEN_IMG_ICON_PX);
        if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
            sizes.insert(img_id, (width, height));
        }
    }
}

fn img_has_specified_size(doc: &Document, img_id: NodeId, style: &ComputedStyle) -> bool {
    if html_dimension_specified(doc.get_attribute(img_id, "width"))
        || html_dimension_specified(doc.get_attribute(img_id, "height"))
    {
        return true;
    }
    !matches!(style.width, LengthValue::Auto) || !matches!(style.height, LengthValue::Auto)
}

fn html_dimension_specified(value: Option<String>) -> bool {
    value
        .and_then(|v| v.parse::<f32>().ok())
        .is_some_and(|n| n.is_finite() && n > 0.0)
}

fn img_src_is_broken(doc: &Document, img_id: NodeId) -> bool {
    if let Some(src) = doc.get_attribute(img_id, "src")
        && image_state::broken_image_src_contains(&src)
    {
        return true;
    }
    if let Some(srcset) = doc.get_attribute(img_id, "srcset") {
        for candidate in srcset.split(',') {
            let url = candidate.split_whitespace().next().unwrap_or("");
            if !url.is_empty() && image_state::broken_image_src_contains(url) {
                return true;
            }
        }
    }
    // picture/source：失败候选由宿主按 markup 原始串发布，img 自身可能没有 src。
    if doc.get_attribute(img_id, "src").is_none_or(|s| s.trim().is_empty())
        && let Some(parent) = doc.parent_node(img_id)
        && doc
            .get(parent)
            .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name() == "picture"))
    {
        for child in doc.child_nodes(parent) {
            if let Some(srcset) = doc.get_attribute(child, "srcset") {
                for candidate in srcset.split(',') {
                    let url = candidate.split_whitespace().next().unwrap_or("");
                    if !url.is_empty() && image_state::broken_image_src_contains(url) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn measure_alt_advance(
    alt: &str,
    style: &ComputedStyle,
    font_size: f32,
    advance: Option<&AdvanceSourceHandle>,
    resolver: Option<&HashMap<String, u32>>,
) -> f32 {
    if alt.is_empty() {
        return 0.0;
    }
    let is_ahem = style
        .font_family
        .iter()
        .any(|family| family.trim_matches('"').eq_ignore_ascii_case("Ahem"));
    if let (Some(advance), Some(resolver)) = (advance, resolver) {
        let ids = crate::font_resolution::resolve_font_ids_for_style(
            resolver,
            &style.font_family,
            &style.font_weight,
            &style.font_style,
            style.font_stretch,
        );
        let width = advance.measure_text_with_font_context(
            alt,
            &ids,
            font_size,
            is_ahem,
            &style.font_size_adjust,
            &style.font_variation_settings,
        );
        if width.is_finite() && width > 0.0 {
            return width;
        }
    }
    estimate_string_width(alt, font_size, is_ahem)
}
