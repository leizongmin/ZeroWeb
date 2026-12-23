//! 几何列表标记须对齐首行行盒中线。
//!
//! morning.work 文章 `ul` 使用 `line-height: 1.75`、字号 16px，行盒高 28px。
//! Chrome 的 disc 中心落在行盒中点。旧绘制把圆点放在内容顶下方 `0.3em`，
//! 不计半行距，圆点悬在文字上方。
//!
//! CSS Lists 3 §marker-position.
//! https://drafts.csswg.org/css-lists-3/#marker-position
//! CSS 2.2 §10.8 line-height.
//! https://www.w3.org/TR/CSS22/visudet.html#line-height

use crate::pipeline::RenderPipeline;
use zero_layout_engine::LayoutBox;
use zero_render_foundation::primitive::RoundedRectPrimitive;

fn render(html: &str) -> crate::pipeline::RenderResult {
    let mut pipeline = RenderPipeline::new(800.0, 400.0);
    pipeline.render_html(html, "")
}

fn disc_markers(prims: &[RoundedRectPrimitive]) -> Vec<&RoundedRectPrimitive> {
    prims
        .iter()
        .filter(|rr| {
            let w = rr.rect.size.width;
            let h = rr.rect.size.height;
            (w - h).abs() < 0.05 && (w - 6.4).abs() < 0.2 && (rr.top_left_radius - w / 2.0).abs() < 0.05
        })
        .collect()
}

fn collect_boxes(node: &LayoutBox, abs_y: f32, out: &mut Vec<(f32, f32)>) {
    out.push((abs_y + node.y, node.height));
    for child in &node.children {
        collect_boxes(child, abs_y + node.y, out);
    }
}

fn nearest_line_box(boxes: &[(f32, f32)], marker_cy: f32) -> (f32, f32) {
    boxes
        .iter()
        .copied()
        .filter(|(_, h)| (*h - 28.0).abs() < 0.6 || (*h - 56.0).abs() < 0.6)
        .min_by(|a, b| {
            let da = (marker_cy - (a.0 + 14.0)).abs();
            let db = (marker_cy - (b.0 + 14.0)).abs();
            da.partial_cmp(&db).unwrap()
        })
        .expect("应找到行高约 28px 的列表盒")
}

/// `line-height: 1.75` 的 disc 中心须靠近首行中点，不能停在旧的 `0.3em`。
#[test]
fn disc_marker_centers_on_first_line_when_line_height_is_1_75() {
    let result = render(
        r#"<!DOCTYPE html><html><body style="margin:0;font-size:16px;line-height:1.75">
<ul style="margin:0;padding:0 2em;list-style-position:outside">
<li>系统 Fedora</li>
</ul>
</body></html>"#,
    );
    let discs = disc_markers(&result.primitives().rounded_rects);
    assert_eq!(discs.len(), 1, "应恰好绘制一个 disc，got {}", discs.len());
    let disc = discs[0];
    let cy = disc.rect.origin.y + disc.rect.size.height / 2.0;
    let mut boxes = Vec::new();
    collect_boxes(&result.layout.root, 0.0, &mut boxes);
    let (li_top, li_h) = nearest_line_box(&boxes, cy);
    assert!((li_h - 28.0).abs() < 0.6, "单行 li 高度应为 28，got {li_h}");
    let rel = cy - li_top;
    // 旧公式：content top + 0.3*16 = 4.8。首行中点是 14。
    assert!(rel > 10.0, "disc 仍靠近行顶（旧 0.3em），相对 li 顶 {rel}");
    assert!(
        (rel - 14.0).abs() < 1.5,
        "disc 中心应接近首行中点 14px，相对 li 顶 {rel}（li_top={li_top}, cy={cy}）"
    );
}

/// 多行 li 的 disc 仍跟首行，不能被整盒高度拉到两行中间。
#[test]
fn disc_marker_stays_on_first_line_when_item_wraps() {
    let result = render(
        r#"<!DOCTYPE html><html><body style="margin:0;font-size:16px;line-height:1.75">
<ul style="margin:0;padding:0 2em;width:120px;list-style-position:outside">
<li>系统 Fedora 桌面环境需要换成足够长的句子以便折成两行</li>
</ul>
</body></html>"#,
    );
    let discs = disc_markers(&result.primitives().rounded_rects);
    assert_eq!(discs.len(), 1, "折行后仍应只有一个 disc，got {}", discs.len());
    let cy = discs[0].rect.origin.y + discs[0].rect.size.height / 2.0;
    let mut boxes = Vec::new();
    collect_boxes(&result.layout.root, 0.0, &mut boxes);
    let wrapped = boxes.iter().any(|(_, h)| *h > 40.0);
    assert!(wrapped, "夹具应折成多行，实际盒高 {:?}", boxes);
    let (li_top, _) = boxes
        .iter()
        .copied()
        .filter(|(_, h)| *h > 40.0)
        .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
        .expect("多行 li");
    let rel = cy - li_top;
    assert!(
        (rel - 14.0).abs() < 2.0,
        "多行 li 的 disc 仍应落在首行中点，相对 li 顶 {rel}"
    );
}

/// circle 与 square 与 disc 共用首行中线。
#[test]
fn circle_and_square_markers_share_first_line_center() {
    let circle = render(
        r#"<!DOCTYPE html><html><body style="margin:0;font-size:16px;line-height:1.75">
<ul style="margin:0;padding:0 2em;list-style-type:circle"><li>circle item</li></ul>
</body></html>"#,
    );
    let stroke = circle
        .primitives()
        .path_strokes
        .iter()
        .find(|s| s.vertices.len() == 48)
        .expect("circle marker");
    let cy = stroke.vertices.iter().skip(1).step_by(2).copied().sum::<f32>() / 24.0;
    let mut boxes = Vec::new();
    collect_boxes(&circle.layout.root, 0.0, &mut boxes);
    let (li_top, _) = nearest_line_box(&boxes, cy);
    assert!(
        (cy - li_top - 14.0).abs() < 1.5,
        "circle 中心应接近首行中点，got {}",
        cy - li_top
    );

    let square = render(
        r#"<!DOCTYPE html><html><body style="margin:0;font-size:16px;line-height:1.75">
<ul style="margin:0;padding:0 2em;list-style-type:square"><li>square item</li></ul>
</body></html>"#,
    );
    let sq = square
        .primitives()
        .fills
        .iter()
        .find(|f| (f.rect.size.width - 6.4).abs() < 0.2 && (f.rect.size.height - 6.4).abs() < 0.2)
        .expect("square marker");
    let sq_cy = sq.rect.origin.y + sq.rect.size.height / 2.0;
    let mut boxes = Vec::new();
    collect_boxes(&square.layout.root, 0.0, &mut boxes);
    let (li_top, _) = nearest_line_box(&boxes, sq_cy);
    assert!(
        (sq_cy - li_top - 14.0).abs() < 1.5,
        "square 中心应接近首行中点，got {}",
        sq_cy - li_top
    );
}
