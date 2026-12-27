//! `<td style="width:18px;padding-right:4px"><a><img width=18 height=18
//! style="border:1px solid;display:block"></a></td>`（HN header logo 形态）：
//! 表格单元格显式宽下限须计入 R109 纯块载体 split inline 内 img 的 border box，
//! 行高/内容对齐不得被空 inline 行盒覆盖（Chrome：td 24×20，img y=0）。
//!
//! https://www.w3.org/TR/CSS22/tables.html#width-layout
//! https://www.w3.org/TR/CSS21/visuren.html#anonymous-block-level

use zero_engine::RenderPipeline;
use zero_layout_engine::LayoutBox;

fn find_box(b: &LayoutBox, id: zero_dom::NodeId, ox: f32, oy: f32) -> Option<(&LayoutBox, f32, f32)> {
    let ax = ox + b.x;
    let ay = oy + b.y;
    if b.node_id == Some(id) {
        return Some((b, ax, ay));
    }
    let cox = ax + b.padding_left + b.border_left;
    let coy = ay + b.padding_top + b.border_top;
    b.children.iter().find_map(|c| find_box(c, id, cox, coy))
}

#[test]
fn table_cell_explicit_width_floor_counts_block_img_inside_inline_anchor() {
    let html = r#"<body style="margin:0"><table cellspacing="0" cellpadding="0"><tr>
<td id="logo" style="width:18px;padding-right:4px"><a><img id="img" width="18" height="18" style="border:1px solid;display:block"></a></td>
<td>x</td></tr></table></body>"#;
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let result = pipeline.render_html(html, "");
    let doc = pipeline.cached_doc_shared().expect("cached doc");
    let doc = doc.borrow();
    let logo_id = doc.get_element_by_id("logo").expect("logo td");
    let img_id = doc.get_element_by_id("img").expect("img");
    let (logo, _, _) = find_box(&result.layout.root, logo_id, 0.0, 0.0).expect("logo box");
    assert!(
        (logo.width - 24.0).abs() < 0.01,
        "cell width should be max(18px, img border box 20) + padding-right 4 = 24, got {}",
        logo.width
    );
    assert!(
        (logo.height - 20.0).abs() < 0.01,
        "cell height should follow block img border box 20, got {}",
        logo.height
    );
    let (img, _, img_y) = find_box(&result.layout.root, img_id, 0.0, 0.0).expect("img box");
    assert!(
        (img.height - 20.0).abs() < 0.01 && img_y.abs() < 0.01,
        "img should start at cell content top (y=0) with border-box height 20, got y={img_y} h={}",
        img.height
    );
}
