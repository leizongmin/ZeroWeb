//! morning.work 布局/解析诊断（刀㊼ 2026-12-27）：宽度相关布局截断复现 +
//! 逐条目高度与计算样式（引擎 vs Chrome 高度差定位）。
//!
//! Android 真机（361 CSS 宽）paint 只覆盖前 2440px（≈17 篇文章），真实页面
//! ~5000px（32 篇）。本测试在双视口宽度下加载同一 HTML，对比 document_height
//! 与可见末篇文章——复现宽度相关截断；并输出逐条目高度与首条目计算样式。
//!
//! 运行：先把页面存到 C:\Temp\zw\mw.html，然后
//! `cargo test -p zero-webview --test morning_work_diag -- --ignored --nocapture`

use zero_webview::WebView;

const MW_HTML_PATH: &str = r"C:\Temp\zw\mw.html";

fn diag_at(width: u32, height: u32) -> (f32, String, String) {
    let html = std::fs::read_to_string(MW_HTML_PATH).expect("read mw.html");
    let cfg = zero_webview::webview::WebViewConfig {
        width,
        height,
        ..Default::default()
    };
    let mut wv = WebView::new(cfg);
    wv.load_html(&html, None);

    let doc_h = wv.document_height().unwrap_or(-1.0);
    let articles = wv
        .execute_script("document.querySelectorAll('li.item').length")
        .unwrap_or_default();
    let last_title = wv
        .execute_script(
            "(() => { const t = document.querySelectorAll('li.item h2, li.item a'); \
             const els = Array.from(t).filter(e => e.textContent.trim()); \
             return els.length + ': ' + (els[els.length - 1] ? els[els.length - 1].textContent.trim().slice(0, 30) : ''); })()",
        )
        .unwrap_or_default();
    (doc_h, articles, last_title)
}

#[test]
#[ignore]
fn morning_work_width_dependent_truncation() {
    let (h393, a393, t393) = diag_at(393, 914);
    println!("[393 宽] document_height={h393} articles={a393} last={t393}");
    let (h800, a800, t800) = diag_at(800, 914);
    println!("[800 宽] document_height={h800} articles={a800} last={t800}");

    // 刀㊼：逐条目高度 + 首条目计算样式——定位引擎 vs Chrome 的高度差来源
    let html = std::fs::read_to_string(MW_HTML_PATH).expect("read mw.html");
    let mut wv = zero_webview::webview::WebView::new(zero_webview::webview::WebViewConfig::default());
    wv.load_html(&html, Some(""));
    println!(
        "item_heights = {:?}",
        wv.execute_script(
            "Array.from(document.querySelectorAll('li.item')).map(li => Math.round(li.getBoundingClientRect().height)).join(',')"
        )
    );
    println!(
        "li0_style = {:?}",
        wv.execute_script(
            "(() => { const li = document.querySelector('li.item'); const s = getComputedStyle(li); \
             return 'display=' + s.display + ' lineHeight=' + s.lineHeight + ' fontSize=' + s.fontSize + \
             ' marginTop=' + s.marginTop + ' marginBottom=' + s.marginBottom + ' paddingTop=' + s.paddingTop + \
             ' paddingBottom=' + s.paddingBottom; })()"
        )
    );
    println!(
        "h_style = {:?}",
        wv.execute_script(
            "(() => { const h = document.body.querySelector('h1,h2,h3,a'); const s = getComputedStyle(h); \
             return 'tag=' + h.tagName + ' fontSize=' + s.fontSize + ' lineHeight=' + s.lineHeight + \
             ' marginTop=' + s.marginTop + ' marginBottom=' + s.marginBottom; })()"
        )
    );
    println!(
        "body_style = {:?}",
        wv.execute_script(
            "(() => { const s = getComputedStyle(document.body); return 'fontSize=' + s.fontSize + \
             ' lineHeight=' + s.lineHeight + ' fontFamily=' + s.fontFamily.slice(0, 40); })()"
        )
    );
}
