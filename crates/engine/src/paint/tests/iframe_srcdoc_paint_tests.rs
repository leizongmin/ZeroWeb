//! iframe `srcdoc` 子文档须画进父页面内容盒。

use crate::pipeline::RenderPipeline;

/// 静态 srcdoc 红底须进入 canvas_images，旧路径只留空白 iframe 盒。
/// https://html.spec.whatwg.org/multipage/iframe-embed-object.html#attr-iframe-srcdoc
#[test]
fn srcdoc_iframe_paints_child_document_pixels() {
    crate::clear_iframe_paint_documents();
    let html = "<!DOCTYPE html><html><body style=\"margin:0\">\
<iframe style=\"display:block;width:80px;height:40px;border:0\" \
srcdoc=\"<!DOCTYPE html><html><body style='margin:0;background:#ff0000'></body></html>\">\
</iframe></body></html>";
    let mut pipeline = RenderPipeline::new(200.0, 120.0);
    let result = pipeline.render_html(html, "");
    let red = result.canvas_images.iter().any(|(_, _, _, rgba)| {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[0] > 200 && px[1] < 40 && px[2] < 40 && px[3] > 200)
    });
    assert!(
        red,
        "srcdoc iframe should rasterize a red child document, canvas_images={}",
        result.canvas_images.len()
    );
}

/// 脚本后收集的 live 子文档按 iframe id 对齐后须画进父页面。
/// https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
#[test]
fn live_iframe_document_paints_by_element_id() {
    crate::clear_iframe_paint_documents();
    crate::set_iframe_paint_documents_json(
        r##"[{"id":"comments","src":"https://example.test/embed","html":"<!DOCTYPE html><html><body style='margin:0;background:#ff0000'></body></html>","base":"https://example.test/embed","children":[]}]"##,
    );
    let html = "<!DOCTYPE html><html><body style=\"margin:0\">\
<iframe id=\"comments\" src=\"https://example.test/embed\" \
style=\"display:block;width:80px;height:40px;border:0\"></iframe></body></html>";
    let mut pipeline = RenderPipeline::new(200.0, 120.0);
    let result = pipeline.render_html(html, "");
    crate::clear_iframe_paint_documents();
    let red = result.canvas_images.iter().any(|(_, _, _, rgba)| {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[0] > 200 && px[1] < 40 && px[2] < 40 && px[3] > 200)
    });
    assert!(
        red,
        "live iframe document should rasterize by id, canvas_images={}",
        result.canvas_images.len()
    );
}

fn has_red(result: &crate::pipeline::RenderResult) -> bool {
    result.canvas_images.iter().any(|(_, _, _, rgba)| {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[0] > 200 && px[1] < 40 && px[2] < 40 && px[3] > 200)
    })
}

/// 子文档落定后的缓存视口重绘也须保留 iframe 栅格，不能只在全量 `render_html` 里画。
/// https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
#[test]
fn cached_viewport_repaint_keeps_live_iframe_pixels() {
    crate::clear_iframe_paint_documents();
    let html = "<!DOCTYPE html><html><body style=\"margin:0\">\
<iframe id=\"comments\" src=\"https://example.test/embed\" \
style=\"display:block;width:80px;height:40px;border:0\"></iframe></body></html>";
    let mut pipeline = RenderPipeline::new(200.0, 120.0);
    let first = pipeline.render_html(html, "");
    assert!(!has_red(&first), "iframe without live html or srcdoc should stay blank");
    crate::set_iframe_paint_documents_json(
        r##"[{"id":"comments","src":"https://example.test/embed","html":"<!DOCTYPE html><html><body style='margin:0;background:#ff0000'></body></html>","base":"https://example.test/embed","children":[]}]"##,
    );
    let repainted = pipeline
        .repaint_cached_viewport("")
        .expect("cached viewport repaint after iframe document settle");
    crate::clear_iframe_paint_documents();
    assert!(
        has_red(&repainted),
        "cached viewport repaint should keep live iframe pixels, canvas_images={}",
        repainted.canvas_images.len()
    );
}
