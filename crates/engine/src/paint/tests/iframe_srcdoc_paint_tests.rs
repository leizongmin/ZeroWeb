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

/// srcdoc 子文档里的 `<img>` 须在 iframe 栅格时解码并画进内容盒。
/// https://html.spec.whatwg.org/multipage/embedded-content.html#the-img-element
#[test]
fn srcdoc_iframe_paints_child_document_image() {
    crate::clear_iframe_paint_documents();
    let html = "<!DOCTYPE html><html><body style=\"margin:0\">\
<iframe style=\"display:block;width:40px;height:40px;border:0\" \
srcdoc=\"<!DOCTYPE html><html><body style='margin:0'><img src='data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==' width='40' height='40'></body></html>\">\
</iframe></body></html>";
    let mut pipeline = RenderPipeline::new(80.0, 80.0);
    let result = pipeline.render_html(html, "");
    let red = result.canvas_images.iter().any(|(_, _, _, rgba)| {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[0] > 200 && px[1] < 40 && px[2] < 40 && px[3] > 200)
    });
    assert!(
        red,
        "iframe child img should rasterize red pixels, canvas_images={}",
        result.canvas_images.len()
    );
}

fn b64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let a = chunk[0] as u32;
        let b = chunk.get(1).copied().unwrap_or(0) as u32;
        let c = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (a << 16) | (b << 8) | c;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            T[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn dark_pixels(result: &crate::pipeline::RenderResult) -> usize {
    result
        .canvas_images
        .iter()
        .map(|(_, _, _, rgba)| {
            rgba.as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[0] < 40 && px[1] < 40 && px[2] < 40 && px[3] > 200)
                .count()
        })
        .sum()
}

/// srcdoc 子文档 CSS `background:url()` 须在 iframe 栅格前抓取，不能只画空白盒。
/// https://drafts.csswg.org/css-backgrounds-3/#the-background-image
#[test]
fn srcdoc_iframe_paints_child_document_css_background_image() {
    crate::clear_iframe_paint_documents();
    let html = "<!DOCTYPE html><html><body style=\"margin:0\">\
<iframe style=\"display:block;width:40px;height:40px;border:0\" \
srcdoc=\"<!DOCTYPE html><html><body style='margin:0'><div style='width:40px;height:40px;background:url(data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==)'></div></body></html>\">\
</iframe></body></html>";
    let mut pipeline = RenderPipeline::new(80.0, 80.0);
    let result = pipeline.render_html(html, "");
    let red = result.canvas_images.iter().any(|(_, _, _, rgba)| {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[0] > 200 && px[1] < 40 && px[2] < 40 && px[3] > 200)
    });
    assert!(
        red,
        "iframe child CSS background should rasterize red pixels, canvas_images={}",
        result.canvas_images.len()
    );
}

/// srcdoc 子文档 `@font-face` 须在 iframe 栅格时装入，Ahem 方块不能回落成缺字。
/// https://drafts.csswg.org/css-fonts-4/#font-face-rule
#[test]
fn srcdoc_iframe_paints_child_document_font_face() {
    crate::clear_iframe_paint_documents();
    let font = include_bytes!("../../../../../tests/wpt-runner/fonts/Ahem.ttf");
    let srcdoc = format!(
        "<!DOCTYPE html><html><head><style>\
@font-face{{font-family:ZwIframeAhem;src:url(data:font/ttf;base64,{})}}\
html,body{{margin:0;background:#fff}}\
p{{margin:0;font:40px ZwIframeAhem;color:#000;line-height:40px}}\
</style></head><body><p>X</p></body></html>",
        b64(font)
    );
    let html = format!(
        "<!DOCTYPE html><html><body style=\"margin:0\">\
<iframe style=\"display:block;width:48px;height:48px;border:0\" srcdoc=\"{}\"></iframe>\
</body></html>",
        srcdoc.replace('"', "&quot;")
    );
    let mut pipeline = RenderPipeline::new(80.0, 80.0);
    let result = pipeline.render_html(&html, "");
    let dark = dark_pixels(&result);
    assert!(
        dark > 800,
        "iframe @font-face Ahem should paint a filled square, dark_pixels={dark}, canvas_images={}",
        result.canvas_images.len()
    );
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
