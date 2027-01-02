//! iframe 文档滚动尺寸。
//!
//! mutation sandbox 不布局、不绘制嵌套 iframe 文档。页面脚本若读取
//! `documentElement.scrollHeight`，旧实现得到 `undefined`，评论框高度停在 0。
//! 本模块把 shim 序列化的 iframe HTML 单独排版，返回滚动宽高。
//!
//! 外链样式表由本模块按文档 URL 取回后交给渲染管线；管线本身只消费传入 CSS
//! 和文档内 `<style>`。
//! https://drafts.csswg.org/cssom-view/#dom-element-scrollheight
//! https://drafts.csswg.org/cssom-view/#dom-element-scrollwidth

use std::cell::RefCell;
use std::collections::HashMap;

use zero_render_foundation::font::loader::FontLoader;

const MAX_HTML_BYTES: usize = 4_000_000;
const MAX_CSS_BYTES: usize = 2_000_000;
const MAX_STYLESHEETS: usize = 16;
const MAX_VIEWPORT: f32 = 10_000.0;

thread_local! {
    static FONT_LOADER: RefCell<Option<FontLoader>> = const { RefCell::new(None) };
    static CSS_CACHE: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    static SIZE_CACHE: RefCell<HashMap<String, (f32, f32)>> = RefCell::new(HashMap::new());
    static RECT_CACHE: RefCell<HashMap<String, (f32, f32, f32, f32)>> = RefCell::new(HashMap::new());
}

/// 布局序列化后的 iframe 文档，返回 `(scrollWidth, scrollHeight)`。
///
/// `html` 为空、超长或视口非法时返回 `None`。
pub(crate) fn iframe_document_scroll_size(
    html: &str,
    base_url: &str,
    viewport_width: f32,
    viewport_height: f32,
) -> Option<(f32, f32)> {
    if html.is_empty() || html.len() > MAX_HTML_BYTES {
        return None;
    }
    if !viewport_width.is_finite() || !viewport_height.is_finite() {
        return None;
    }
    let width = viewport_width.clamp(1.0, MAX_VIEWPORT);
    let height = viewport_height.clamp(1.0, MAX_VIEWPORT);
    let cache_key = format!("{width:.2}\n{height:.2}\n{base_url}\n{html}");
    if let Some(hit) = SIZE_CACHE.with(|cache| cache.borrow().get(&cache_key).copied()) {
        return Some(hit);
    }

    let css = collect_linked_stylesheets(html, base_url);
    let size = layout_scroll_size(html, &css, width, height)?;
    SIZE_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() > 32 {
            cache.clear();
        }
        cache.insert(cache_key, size);
    });
    Some(size)
}

/// 布局 iframe 序列化文档并返回 selector 命中元素的文档坐标矩形 `(x, y, width, height)`。
/// 结果按 `(html, base_url, selector, width, height)` 短期缓存；无命中/非法参数返回 `None`。
pub(crate) fn iframe_document_element_rect(
    html: &str,
    base_url: &str,
    selector: &str,
    viewport_width: f32,
    viewport_height: f32,
) -> Option<(f32, f32, f32, f32)> {
    if html.is_empty() || selector.trim().is_empty() || html.len() > MAX_HTML_BYTES {
        return None;
    }
    if !viewport_width.is_finite() || !viewport_height.is_finite() {
        return None;
    }
    let width = viewport_width.clamp(1.0, MAX_VIEWPORT);
    let height = viewport_height.clamp(1.0, MAX_VIEWPORT);
    let cache_key = format!("{width:.2}\n{height:.2}\n{base_url}\n{selector}\n{html}");
    if let Some(hit) = RECT_CACHE.with(|cache| cache.borrow().get(&cache_key).copied()) {
        return Some(hit);
    }
    let css = collect_linked_stylesheets(html, base_url);
    let rect = layout_element_rect(html, &css, selector, width, height)?;
    RECT_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() > 64 {
            cache.clear();
        }
        cache.insert(cache_key, rect);
    });
    Some(rect)
}

fn layout_element_rect(html: &str, css: &str, selector: &str, width: f32, height: f32) -> Option<(f32, f32, f32, f32)> {
    FONT_LOADER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = Some(zero_render_foundation::font::system::load_platform_fonts().loader);
        }
        let loader = slot.as_ref()?;
        let mut pipeline = crate::pipeline::RenderPipeline::new(width, height);
        pipeline.set_font_resolver(loader.build_font_resolver());
        pipeline.set_font_metric_map(loader.build_line_metric_map());
        pipeline.set_font_loader(Some(std::sync::Arc::new(loader.duplicate())));
        pipeline.render_html(html, css);
        pipeline.layout_rect_for_selector(selector)
    })
}

fn layout_scroll_size(html: &str, css: &str, width: f32, height: f32) -> Option<(f32, f32)> {
    FONT_LOADER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = Some(zero_render_foundation::font::system::load_platform_fonts().loader);
        }
        let loader = slot.as_ref()?;
        let mut pipeline = crate::pipeline::RenderPipeline::new(width, height);
        pipeline.set_font_resolver(loader.build_font_resolver());
        pipeline.set_font_metric_map(loader.build_line_metric_map());
        pipeline.set_font_loader(Some(std::sync::Arc::new(loader.duplicate())));
        pipeline.render_html(html, css);
        let scroll_height = pipeline.document_height()?;
        let scroll_width = pipeline
            .layout()
            .map(|layout| layout_extent_x(&layout.root, 0.0))
            .unwrap_or(width);
        Some((scroll_width.max(0.0), scroll_height.max(0.0)))
    })
}

fn layout_extent_x(layout_box: &zero_layout_engine::LayoutBox, offset_x: f32) -> f32 {
    let mut max_x = offset_x + layout_box.x + layout_box.width;
    for child in &layout_box.children {
        if child.is_fixed {
            continue;
        }
        max_x = max_x.max(layout_extent_x(child, offset_x + layout_box.x));
    }
    max_x
}

/// 按子文档 URL 取回 `<link rel=stylesheet>`，供 iframe 滚动尺寸和绘制共用。
pub(crate) fn iframe_document_linked_css(html: &str, base_url: &str) -> String {
    collect_linked_stylesheets(html, base_url)
}

fn collect_linked_stylesheets(html: &str, base_url: &str) -> String {
    let mut css = String::new();
    let mut fetched = 0usize;
    for href in stylesheet_hrefs(html) {
        if fetched >= MAX_STYLESHEETS {
            break;
        }
        let Some(url) = resolve_http_url(base_url, &href) else {
            continue;
        };
        let text = CSS_CACHE.with(|cache| cache.borrow().get(&url).cloned());
        let text = match text {
            Some(cached) => cached,
            None => {
                let Some(fetched_text) = fetch_stylesheet(&url) else {
                    continue;
                };
                CSS_CACHE.with(|cache| {
                    cache.borrow_mut().insert(url.clone(), fetched_text.clone());
                });
                fetched_text
            }
        };
        fetched += 1;
        css.push_str(&text);
        css.push('\n');
    }
    css
}

fn fetch_stylesheet(url: &str) -> Option<String> {
    let client = zero_net::HttpClient::new();
    let response = client.get(url).ok()?;
    if !response.is_success() || response.body.len() > MAX_CSS_BYTES {
        return None;
    }
    Some(String::from_utf8_lossy(&response.body).into_owned())
}

fn resolve_http_url(base_url: &str, href: &str) -> Option<String> {
    let href = href.trim();
    if href.is_empty() {
        return None;
    }
    let joined = if let Ok(absolute) = url::Url::parse(href) {
        absolute
    } else {
        url::Url::parse(base_url).ok()?.join(href).ok()?
    };
    match joined.scheme() {
        "http" | "https" => Some(joined.to_string()),
        _ => None,
    }
}

fn stylesheet_hrefs(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut hrefs = Vec::new();
    let mut search_from = 0usize;
    while let Some(rel_at) = lower[search_from..].find("<link") {
        let start = search_from + rel_at;
        let Some(end_rel) = lower[start..].find('>') else {
            break;
        };
        let end = start + end_rel;
        let tag = &html[start..=end];
        let tag_lower = &lower[start..=end];
        search_from = end + 1;
        if !link_rel_is_stylesheet(tag_lower) {
            continue;
        }
        if let Some(href) = attr_value(tag, tag_lower, "href") {
            hrefs.push(href);
        }
    }
    hrefs
}

fn link_rel_is_stylesheet(tag_lower: &str) -> bool {
    let Some(rel) = attr_value(tag_lower, tag_lower, "rel") else {
        return false;
    };
    rel.split_ascii_whitespace().any(|token| token == "stylesheet")
}

fn attr_value(tag: &str, tag_lower: &str, name: &str) -> Option<String> {
    let mut from = 0usize;
    while let Some(found) = tag_lower[from..].find(name) {
        let at = from + found;
        let before_ok = at == 0 || !tag_lower.as_bytes()[at - 1].is_ascii_alphanumeric();
        let after = at + name.len();
        let after_ok = tag_lower[after..].starts_with('=')
            || tag_lower[after..]
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_whitespace());
        if before_ok && after_ok {
            let rest = tag[after..].trim_start();
            let rest = rest.strip_prefix('=')?.trim_start();
            return Some(unquote_attr(rest));
        }
        from = at + name.len();
    }
    None
}

fn unquote_attr(raw: &str) -> String {
    let raw = raw.trim_start();
    let bytes = raw.as_bytes();
    if bytes.first() == Some(&b'"') || bytes.first() == Some(&b'\'') {
        let quote = bytes[0];
        let end = raw[1..].find(quote as char).unwrap_or(raw.len() - 1);
        return raw[1..1 + end].to_string();
    }
    raw.split(|ch: char| ch.is_ascii_whitespace() || ch == '>' || ch == '/')
        .next()
        .unwrap_or("")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::iframe_document_scroll_size;

    #[test]
    fn explicit_block_height_sets_iframe_scroll_height() {
        let html = "<!DOCTYPE html><html><body style=\"margin:0\"><div style=\"height:80px\"></div></body></html>";
        let (width, height) =
            iframe_document_scroll_size(html, "https://example.test/frame.html", 752.0, 1.0).expect("scroll size");
        assert!(
            (height - 80.0).abs() < 1.0,
            "80px block should set scroll height near 80, got {height}"
        );
        assert!(width >= 752.0, "scroll width should cover the viewport, got {width}");
    }

    #[test]
    fn stylesheet_link_requires_rel_token() {
        let html = "<html><head><link rel=\"stylesheet\" href=\"https://example.test/a.css\"><link href=\"https://example.test/b.css\"></head></html>";
        let hrefs = super::stylesheet_hrefs(html);
        assert_eq!(hrefs, vec!["https://example.test/a.css".to_string()]);
    }
}
