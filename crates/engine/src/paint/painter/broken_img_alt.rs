//! 失败 `<img>` 的裂图图标与 alt 文本绘制。
//!
//! HTML 渲染：加载失败且带 `alt` 时，按非替换 phrasing 显示 alt，并附带 UA 图标。
//! https://html.spec.whatwg.org/multipage/rendering.html#images-3

use zero_css_parser::values::LengthValue;
use zero_dom::{Document, NodeId};
use zero_layout_engine::LayoutBox;
use zero_render_foundation::geometry::Rect;
use zero_render_foundation::primitive::GlyphPrimitive;
use zero_style_system::ComputedStyle;

use super::Painter;
use crate::paint::color::color_value_to_render;

/// Chrome 裂图图标边长（与 layout-engine `BROKEN_IMG_ICON_PX` 同值）。
const ICON_PX: f32 = 16.0;

impl Painter {
    /// 缓存未命中、失败已定谳且带 `alt` 时绘制图标和 alt，不再发空 ImagePrimitive。
    pub(crate) fn paint_broken_img_alt(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
        doc: &Document,
        node_id: NodeId,
    ) -> bool {
        if std::env::var("ZW_BROKEN_IMG_ALT").as_deref() == Ok("0") {
            return false;
        }
        let Some(alt) = doc.get_attribute(node_id, "alt") else {
            return false;
        };
        if !img_markup_src_broken(doc, node_id) {
            return false;
        }
        let content_x = abs_x + box_node.border_left + box_node.padding_left;
        let content_y = abs_y + box_node.border_top + box_node.padding_top;
        let content_h = box_node.content_height;
        if box_node.content_width <= 0.0 || content_h <= 0.0 {
            return false;
        }

        let icon = ICON_PX.min(content_h).min(box_node.content_width);
        let icon_y = content_y + ((content_h - icon) * 0.5).max(0.0);
        self.paint_broken_img_icon(content_x, icon_y, icon);

        if alt.is_empty() {
            return true;
        }
        let font_size = match style.font_size {
            LengthValue::Px(s) => s as f32,
            ref other => zero_style_system::computed::resolve_length(other, 16.0, None, None) as f32,
        };
        if font_size <= 0.0 {
            return true;
        }
        let color = color_value_to_render(&style.color);
        let (font_id, synthetic_italic) = self.resolve_style_font_id(&style.font_family, style);
        let variations = crate::text_metrics::paint_font_variations(&style.font_variation_settings);
        let font_variation_id = self.primitives.intern_font_variations(&variations);
        // 基线落在行盒内：图标垂直居中时，CJK 字面大致落在 content 底边上方。
        let baseline = content_y + ((content_h + font_size) * 0.5).min(content_h);
        let mut char_x = content_x + icon;
        for ch in alt.chars() {
            self.primitives.add_glyph(GlyphPrimitive {
                x: char_x,
                y: baseline,
                font_size,
                color,
                glyph_id: ch as u32,
                font_glyph_index: None,
                source: None,
                font_id,
                font_variation_id,
                bitmap_width: None,
                bitmap_height: None,
                rotation: 0.0,
                synthetic_italic,
            });
            char_x += self.measure_char_cached(font_id.0, ch, font_size, false);
        }
        true
    }

    fn paint_broken_img_icon(&mut self, x: f32, y: f32, size: f32) {
        if size <= 1.0 {
            return;
        }
        let frame = zero_render_foundation::color::Color::rgba(160, 160, 160, 255);
        let sky = zero_render_foundation::color::Color::rgba(232, 240, 248, 255);
        let hill = zero_render_foundation::color::Color::rgba(70, 150, 90, 255);
        self.primitives.add_fill(Rect::new(x, y, size, size), frame);
        let inset = (size * 0.12).max(1.0);
        self.primitives.add_fill(
            Rect::new(x + inset, y + inset, size - inset * 2.0, size - inset * 2.0),
            sky,
        );
        let hill_h = (size * 0.38).max(2.0);
        self.primitives.add_fill(
            Rect::new(x + inset, y + size - inset - hill_h, size - inset * 2.0, hill_h),
            hill,
        );
    }
}

fn img_markup_src_broken(doc: &Document, node_id: NodeId) -> bool {
    if let Some(src) = doc.get_attribute(node_id, "src")
        && zero_layout_engine::image_state::broken_image_src_contains(&src)
    {
        return true;
    }
    if let Some(srcset) = doc.get_attribute(node_id, "srcset") {
        for candidate in srcset.split(',') {
            let url = candidate.split_whitespace().next().unwrap_or("");
            if !url.is_empty() && zero_layout_engine::image_state::broken_image_src_contains(url) {
                return true;
            }
        }
    }
    false
}
