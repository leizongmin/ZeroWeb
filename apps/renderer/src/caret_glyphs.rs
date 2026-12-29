use std::sync::{Arc, Mutex};

use zero_render_foundation::primitive::GlyphPrimitive;

#[derive(Clone, Default)]
pub(crate) struct CaretGlyphs(Arc<Mutex<Vec<GlyphPrimitive>>>);

impl CaretGlyphs {
    pub(crate) fn replace(&self, glyphs: Vec<GlyphPrimitive>) {
        *self.0.lock().unwrap_or_else(|error| error.into_inner()) = glyphs;
    }

    pub(crate) fn lookup(&self, args: &[String]) -> String {
        let [text, rest @ ..] = args else { return String::new() };
        if rest.len() != 6 {
            return String::new();
        }
        let values: Option<Vec<f32>> = rest.iter().map(|value| value.parse().ok()).collect();
        let Some(values) = values else { return String::new() };
        let [x, y, left, top, right, bottom] = values.as_slice() else {
            return String::new();
        };
        if !values.iter().all(|value| value.is_finite()) {
            return String::new();
        }
        let glyphs = self.0.lock().unwrap_or_else(|error| error.into_inner());
        single_line_caret(text, *x, *y, [*left, *top, *right, *bottom], &glyphs)
            .map_or_else(String::new, |(offset, caret_x)| format!("{offset},{caret_x}"))
    }
}

fn single_line_caret(
    text: &str,
    x: f32,
    y: f32,
    [left, top, right, bottom]: [f32; 4],
    glyphs: &[GlyphPrimitive],
) -> Option<(usize, f32)> {
    // A run must map one-to-one to the DOM text. Leave shaped, collapsed and
    // bidirectional text to the existing caret path rather than guessing offsets.
    if !text.is_ascii()
        || text.starts_with(' ')
        || text.ends_with(' ')
        || text.contains("  ")
        || text.bytes().any(|byte| byte.is_ascii_control())
        || y < top
        || y > bottom
        || x < left - 1.0
        || x > right
    {
        return None;
    }
    let mut positions: Vec<(usize, f32, f32)> = Vec::new();
    let mut visible = text.char_indices().filter(|(_, ch)| *ch != ' ');
    for glyph in glyphs {
        if glyph.x < left - 0.5 || glyph.x >= right || glyph.y <= top || glyph.y > bottom || glyph.font_size <= 0.0 {
            continue;
        }
        let Some(ch) = glyph.code_point().filter(|ch| *ch != ' ') else {
            continue;
        };
        let (offset, expected) = visible.next()?;
        if ch != expected || glyph.rotation != 0.0 {
            return None;
        }
        if let Some(&(_, previous_x, previous_y)) = positions.last()
            && (glyph.x <= previous_x || (glyph.y - previous_y).abs() > 0.5)
        {
            return None;
        }
        positions.push((offset, glyph.x, glyph.y));
    }
    if visible.next().is_some() || positions.len() < 2 {
        return None;
    }

    let &(last_offset, last_x, _) = positions.last()?;
    let &(previous_offset, previous_x, _) = positions.get(positions.len() - 2)?;
    let last_width = (last_x - previous_x) / (last_offset - previous_offset) as f32;
    let end = (last_x + last_width).min(right);
    for pair in positions.windows(2) {
        let (start, start_x, _) = pair[0];
        let (stop, stop_x, _) = pair[1];
        let step = (stop_x - start_x) / (stop - start) as f32;
        // Interpolate the caret positions in a single collapsed word space.
        for offset in start..stop {
            let origin = start_x + (offset - start) as f32 * step;
            if x <= origin + step * 0.5 {
                return Some((offset, origin));
            }
        }
    }
    if x <= (last_x + end) * 0.5 {
        Some((last_offset, last_x))
    } else {
        Some((text.len(), end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zero_render_foundation::{color::Color, primitive::FontId};

    #[test]
    fn caret_uses_painted_advances_and_keeps_the_word_space() {
        let glyphs: Vec<_> = [('a', 10.0), ('b', 20.0), ('c', 50.0), ('d', 60.0)]
            .into_iter()
            .map(|(ch, x)| GlyphPrimitive {
                x,
                y: 18.0,
                font_size: 12.0,
                color: Color::rgba(0, 0, 0, 255),
                glyph_id: ch as u32,
                font_glyph_index: None,
                source: None,
                font_id: FontId(0),
                font_variation_id: None,
                bitmap_width: None,
                bitmap_height: None,
                rotation: 0.0,
                synthetic_italic: false,
            })
            .collect();
        let rect = [10.0, 0.0, 600.0, 25.0];
        assert_eq!(single_line_caret("ab cd", 10.0, 12.0, rect, &glyphs), Some((0, 10.0)));
        assert_eq!(single_line_caret("ab cd", 34.0, 12.0, rect, &glyphs), Some((2, 35.0)));
        assert_eq!(single_line_caret("ab cd", 49.0, 12.0, rect, &glyphs), Some((3, 50.0)));
        assert_eq!(single_line_caret("ab cd", 69.0, 12.0, rect, &glyphs), Some((5, 70.0)));
        assert_eq!(single_line_caret("ab ce", 49.0, 12.0, rect, &glyphs), None);
    }
}
