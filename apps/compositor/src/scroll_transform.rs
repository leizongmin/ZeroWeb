//! RFC 4.2-S2：compositor 侧滚动变换。
//!
//! 滚动必须在图元坐标系中完成：front buffer 只包含一个视口，直接平移它会使
//! 滚动后新露出的区域越界为空。合成器保留最近的绘制快照，并以滚动后的坐标
//! 重光栅化当前视口。

use zero_protocol::paint_snapshot::{IpcGradientKind, IpcRect, PaintSnapshotParams};

fn translate_rect(rect: &mut IpcRect, x: f32, y: f32) {
    rect.x += x;
    rect.y += y;
}

/// 返回适用于当前视口的绘制快照。
///
/// `scroll_x`/`scroll_y` 是 CSS 像素；文档坐标向反方向平移，使滚动后的文档
/// 内容落入固定的 viewport backing store。
// https://drafts.csswg.org/cssom-view/#scrolling
pub fn paint_for_viewport(paint: &PaintSnapshotParams, scroll_x: f32, scroll_y: f32) -> PaintSnapshotParams {
    let mut out = paint.clone();
    let x = -scroll_x;
    let y = -scroll_y;

    for fill in &mut out.fills {
        translate_rect(&mut fill.rect, x, y);
    }
    for rect in &mut out.rounded_rects {
        translate_rect(&mut rect.rect, x, y);
    }
    for gradient in &mut out.gradients {
        translate_rect(&mut gradient.rect, x, y);
        match &mut gradient.kind {
            IpcGradientKind::Linear { x0, y0, x1, y1 } => {
                *x0 += x;
                *y0 += y;
                *x1 += x;
                *y1 += y;
            }
            IpcGradientKind::Radial { cx, cy, .. } | IpcGradientKind::Conic { cx, cy, .. } => {
                *cx += x;
                *cy += y;
            }
        }
    }
    for shadow in &mut out.shadows {
        translate_rect(&mut shadow.rect, x, y);
        if let Some(clip) = &mut shadow.clip {
            translate_rect(clip, x, y);
        }
        if let Some(clip_out) = &mut shadow.clip_out {
            translate_rect(clip_out, x, y);
        }
    }
    for image in &mut out.images {
        translate_rect(&mut image.rect, x, y);
        if let Some(clip) = &mut image.clip {
            translate_rect(clip, x, y);
        }
    }
    for stroke in &mut out.strokes {
        stroke.x1 += x;
        stroke.y1 += y;
        stroke.x2 += x;
        stroke.y2 += y;
    }
    for path in &mut out.path_fills {
        for point in path.vertices.as_chunks_mut::<2>().0 {
            point[0] += x;
            point[1] += y;
        }
    }
    for path in &mut out.path_strokes {
        for point in path.vertices.as_chunks_mut::<2>().0 {
            point[0] += x;
            point[1] += y;
        }
    }
    for clip in &mut out.clips {
        translate_rect(&mut clip.rect, x, y);
    }
    for transform in &mut out.transforms {
        translate_rect(&mut transform.rect, x, y);
        transform.origin_x += x;
        transform.origin_y += y;
    }
    for filter in &mut out.filters {
        translate_rect(&mut filter.rect, x, y);
    }
    for blend in &mut out.blend_modes {
        translate_rect(&mut blend.rect, x, y);
    }
    for glyph in &mut out.glyphs {
        glyph.x += x;
        glyph.y += y;
    }

    // 滚动会让任意文档区域进入视口，不能复用文档原坐标下的局部 dirty rect。
    out.dirty_rects = vec![IpcRect {
        x: 0.0,
        y: 0.0,
        width: out.viewport_width.max(1) as f32,
        height: out.viewport_height.max(1) as f32,
    }];
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use zero_protocol::paint_snapshot::{IpcColor, IpcShadow};

    #[test]
    fn scroll_translates_shadow_clip_out_punch_region() {
        let paint = PaintSnapshotParams {
            shadows: vec![IpcShadow {
                rect: IpcRect {
                    x: 10.0,
                    y: 40.0,
                    width: 100.0,
                    height: 60.0,
                },
                color: IpcColor {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 13,
                },
                offset_x: 0.0,
                offset_y: 1.0,
                blur_radius: 3.0,
                spread_radius: 0.0,
                inset: false,
                clip: Some(IpcRect {
                    x: 0.0,
                    y: 0.0,
                    width: 200.0,
                    height: 300.0,
                }),
                clip_out: Some(IpcRect {
                    x: 10.0,
                    y: 40.0,
                    width: 100.0,
                    height: 60.0,
                }),
            }],
            ..Default::default()
        };
        let out = paint_for_viewport(&paint, 0.0, 25.0);
        let shadow = &out.shadows[0];
        assert_eq!(shadow.rect.y, 15.0);
        let clip = shadow.clip.expect("shadow clip");
        assert_eq!((clip.x, clip.y), (0.0, -25.0));
        let clip_out = shadow.clip_out.expect("shadow punch-out");
        assert_eq!((clip_out.x, clip_out.y), (10.0, 15.0));
        assert_eq!((clip_out.width, clip_out.height), (100.0, 60.0));
    }
}
