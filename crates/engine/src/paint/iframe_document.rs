//! iframe 嵌套文档绘制。
//!
//! 父文档把 `<iframe>` 当替换盒，旧路径只画边框和空白内容区。子文档 HTML 来自
//! 脚本后的 live `contentDocument` 序列化，或静态 `srcdoc`。栅格化结果走
//! `canvas_images` / `ImagePrimitive`，与 canvas、inline SVG 同一条 CPU/GPU 像素通道。
//!
//! https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
//! https://html.spec.whatwg.org/multipage/iframe-embed-object.html#attr-iframe-srcdoc

use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use zero_dom::{Document, NodeId, NodeKind};
use zero_layout_engine::LayoutBox;
use zero_render_foundation::font::cache::GlyphCache;
use zero_render_foundation::font::loader::FontLoader;
use zero_render_foundation::image_cache::{ImageCache, ImageData, ImageKey};

use super::painter::Painter;

const MAX_HTML_BYTES: usize = 4_000_000;
const MAX_EDGE: u32 = 2048;
const MAX_DEPTH: u32 = 3;
const MAX_IMAGES: usize = 32;
const MAX_IMAGE_BYTES: usize = 2_000_000;
const MAX_FONTS: usize = 8;
const MAX_FONT_BYTES: usize = 2_000_000;
const IFRAME_KEY_BASE: u64 = 0x1F2A_4D0C_0000_0000;

/// 一帧里按文档序排列的 iframe 子文档。
#[derive(Debug, Clone, Default)]
pub struct IframePaintDocument {
    /// 父文档里该 iframe 的 `id`，用来和绘制节点对齐。
    pub id: String,
    /// 父文档里该 iframe 的 `src`。
    pub src: String,
    /// 子文档 HTML。空串表示尚未物化。
    pub html: String,
    /// 子文档 URL，用来取外链样式表。
    pub base: String,
    /// 该子文档里的嵌套 iframe，同样按文档序。
    pub children: Vec<IframePaintDocument>,
}

fn parse_iframe_paint_documents(json: &str) -> Vec<IframePaintDocument> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    parse_iframe_paint_list(&value)
}

fn parse_iframe_paint_list(value: &serde_json::Value) -> Vec<IframePaintDocument> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    items.iter().map(parse_iframe_paint_item).collect()
}

fn parse_iframe_paint_item(value: &serde_json::Value) -> IframePaintDocument {
    IframePaintDocument {
        id: value.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        src: value.get("src").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        html: value.get("html").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        base: value.get("base").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        children: value.get("children").map(parse_iframe_paint_list).unwrap_or_default(),
    }
}

fn docs_have_html(docs: &[IframePaintDocument]) -> bool {
    docs.iter()
        .any(|doc| !doc.html.is_empty() || docs_have_html(&doc.children))
}

thread_local! {
    static LIVE_DOCS: RefCell<Vec<IframePaintDocument>> = const { RefCell::new(Vec::new()) };
    static DOC_STACK: RefCell<Vec<Vec<IframePaintDocument>>> = const { RefCell::new(Vec::new()) };
    static DEPTH: RefCell<u32> = const { RefCell::new(0) };
    static FONT_LOADER: RefCell<Option<FontLoader>> = const { RefCell::new(None) };
    static IMAGE_BYTES: RefCell<HashMap<String, Option<Vec<u8>>>> = RefCell::new(HashMap::new());
    static FONT_BYTES: RefCell<HashMap<String, Option<Vec<u8>>>> = RefCell::new(HashMap::new());
}

/// 宿主在脚本执行后收集 live iframe 文档的脚本。返回 JSON 数组。
pub fn iframe_paint_collect_script() -> &'static str {
    "(function(){try{if(typeof globalThis.__zwCollectIframePaintDocs!=='function')return '[]';globalThis.__zwIframePaintCollectArm=1;var json=globalThis.__zwCollectIframePaintDocs();globalThis.__zwIframePaintCollectArm=0;return json;}catch(_e){try{globalThis.__zwIframePaintCollectArm=0;}catch(_e2){}return '[]';}})()"
}

fn unwrap_collect_json(json: &str) -> String {
    let trimmed = json.trim();
    if trimmed.starts_with('"')
        && let Ok(inner) = serde_json::from_str::<String>(trimmed)
    {
        return inner;
    }
    trimmed.to_string()
}

/// 用宿主收集到的 JSON 替换本线程的 live iframe 文档表。
///
/// JSON 非法或为空数组时清空。绘制期只读这张表，不再进 JS。
/// `execute_json` 可能把已经是 JSON 文本的返回值再编码一层字符串，这里剥掉。
pub fn set_iframe_paint_documents_json(json: &str) {
    let parsed = parse_iframe_paint_documents(&unwrap_collect_json(json));
    LIVE_DOCS.with(|slot| {
        let mut slot = slot.borrow_mut();
        // 脚本尚未物化子文档时，收集结果是空 HTML。不要用它盖掉上一轮已收集的 live 文档。
        if docs_have_html(&parsed) || !docs_have_html(&slot) {
            *slot = parsed;
        }
    });
}

/// 清掉本线程的 live iframe 文档表。导航换页时调用，避免上一页子文档漏进下一页。
pub fn clear_iframe_paint_documents() {
    LIVE_DOCS.with(|slot| slot.borrow_mut().clear());
    DOC_STACK.with(|slot| slot.borrow_mut().clear());
}

/// 当前线程 live iframe 文档表的指纹。宿主用它判断子文档是否在父 DOM 未变时落定。
pub fn iframe_paint_documents_fingerprint() -> u64 {
    LIVE_DOCS.with(|slot| {
        let mut hasher = DefaultHasher::new();
        fingerprint_docs(&slot.borrow(), &mut hasher);
        hasher.finish()
    })
}

fn fingerprint_docs(docs: &[IframePaintDocument], hasher: &mut DefaultHasher) {
    docs.len().hash(hasher);
    for doc in docs {
        doc.id.hash(hasher);
        doc.src.hash(hasher);
        doc.html.hash(hasher);
        doc.base.hash(hasher);
        fingerprint_docs(&doc.children, hasher);
    }
}

fn current_docs() -> Vec<IframePaintDocument> {
    let nested = DOC_STACK.with(|slot| slot.borrow().last().cloned());
    nested.unwrap_or_else(|| LIVE_DOCS.with(|slot| slot.borrow().clone()))
}

fn iframe_attr(doc: &Document, node_id: NodeId, name: &str) -> String {
    let Some(node) = doc.get(node_id) else {
        return String::new();
    };
    let NodeKind::Element(elem) = &node.kind else {
        return String::new();
    };
    elem.get_attribute(name).unwrap_or_default()
}

fn iframe_index(doc: &Document, node_id: NodeId) -> Option<usize> {
    doc.query_selector_all(doc.root(), "iframe")
        .iter()
        .position(|id| *id == node_id)
}

fn find_live_iframe_doc(doc: &Document, node_id: NodeId) -> Option<IframePaintDocument> {
    let docs = current_docs();
    let id = iframe_attr(doc, node_id, "id");
    if !id.is_empty()
        && let Some(found) = docs.iter().find(|item| item.id == id)
    {
        return Some(found.clone());
    }
    let src = iframe_attr(doc, node_id, "src");
    if !src.is_empty()
        && let Some(found) = docs.iter().find(|item| item.src == src || item.base == src)
    {
        return Some(found.clone());
    }
    iframe_index(doc, node_id).and_then(|index| docs.get(index).cloned())
}

fn srcdoc_html(doc: &Document, node_id: NodeId) -> Option<String> {
    let node = doc.get(node_id)?;
    let NodeKind::Element(elem) = &node.kind else {
        return None;
    };
    if elem.local_name() != "iframe" {
        return None;
    }
    let srcdoc = elem.get_attribute("srcdoc")?;
    if srcdoc.is_empty() || srcdoc.len() > MAX_HTML_BYTES {
        return None;
    }
    Some(srcdoc.to_string())
}

fn raster_key(html: &str, base: &str, width: u32, height: u32) -> u64 {
    let mut hasher = DefaultHasher::new();
    html.hash(&mut hasher);
    base.hash(&mut hasher);
    width.hash(&mut hasher);
    height.hash(&mut hasher);
    IFRAME_KEY_BASE | (hasher.finish() & 0x0000_FFFF_FFFF_FFFF)
}

fn linked_css(html: &str, base: &str) -> String {
    #[cfg(feature = "script-runtime")]
    {
        crate::js_dom_bridge::iframe_document_linked_css(html, base)
    }
    #[cfg(not(feature = "script-runtime"))]
    {
        let _ = (html, base);
        String::new()
    }
}

fn inline_style_css(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut css = String::new();
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find("<style") {
        let start = search_from + rel;
        let Some(tag_end_rel) = lower[start..].find('>') else {
            break;
        };
        let content_start = start + tag_end_rel + 1;
        let Some(close_rel) = lower[content_start..].find("</style") else {
            break;
        };
        css.push_str(&html[content_start..content_start + close_rel]);
        css.push('\n');
        search_from = content_start + close_rel + 7;
    }
    css
}

fn resolve_image_url(base: &str, src: &str) -> Option<String> {
    let src = src.trim();
    if src.is_empty() {
        return None;
    }
    if src.starts_with("data:") {
        return Some(src.to_string());
    }
    let joined = if let Ok(absolute) = url::Url::parse(src) {
        absolute
    } else if base.is_empty() {
        return None;
    } else {
        url::Url::parse(base).ok()?.join(src).ok()?
    };
    match joined.scheme() {
        "http" | "https" => Some(joined.to_string()),
        _ => None,
    }
}

fn fetch_cached_bytes(
    cache: &'static std::thread::LocalKey<RefCell<HashMap<String, Option<Vec<u8>>>>>,
    url: &str,
    max_bytes: usize,
) -> Option<Vec<u8>> {
    if let Some(cached) = cache.with(|slot| slot.borrow().get(url).cloned()) {
        return cached;
    }
    let fetched = (|| {
        let client = zero_net::HttpClient::new();
        let response = client.get(url).ok()?;
        if !response.is_success() || response.body.len() > max_bytes {
            return None;
        }
        Some(response.body)
    })();
    cache.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.len() > 64 {
            slot.clear();
        }
        slot.insert(url.to_string(), fetched.clone());
    });
    fetched
}

fn fetch_image_bytes(url: &str) -> Option<Vec<u8>> {
    fetch_cached_bytes(&IMAGE_BYTES, url, MAX_IMAGE_BYTES)
}

fn resource_bytes(url: &str, max_bytes: usize, font: bool) -> Option<Vec<u8>> {
    if url.starts_with("data:") {
        let bytes = zero_render_foundation::image_cache::decode_data_uri_bytes(url).ok()?;
        if bytes.len() > max_bytes {
            return None;
        }
        return Some(bytes);
    }
    if font {
        fetch_cached_bytes(&FONT_BYTES, url, max_bytes)
    } else {
        fetch_image_bytes(url)
    }
}

fn pick_font_source(sources: &[String]) -> Option<&String> {
    sources
        .iter()
        .find(|src| {
            src.to_ascii_lowercase()
                .split('?')
                .next()
                .is_some_and(|url| url.ends_with(".ttf") || url.ends_with(".otf"))
        })
        .or_else(|| {
            sources.iter().find(|src| {
                src.to_ascii_lowercase()
                    .split('?')
                    .next()
                    .is_some_and(|url| url.ends_with(".woff"))
            })
        })
        .or_else(|| sources.first())
}

/// 把子文档 `@font-face` 装进本次栅格用的 FontLoader。
///
/// 父页只装自己的 face。iframe 里 Disqus 图标是 `font-family: icons` 的
/// `:before` 字形，不装子文档字体会画成缺字方块。
/// https://drafts.csswg.org/css-fonts-4/#font-face-rule
fn load_iframe_fonts(loader: &mut FontLoader, css: &str, base: &str) {
    let faces = crate::pipeline::extract_font_faces(css);
    for (family, sources, weight, is_italic, stretch, size_adjust, features, variations, unicode_ranges) in
        faces.into_iter().take(MAX_FONTS)
    {
        let Some(src) = pick_font_source(&sources) else {
            continue;
        };
        let Some(url) = resolve_image_url(base, src) else {
            continue;
        };
        let Some(bytes) = resource_bytes(&url, MAX_FONT_BYTES, true) else {
            continue;
        };
        let Ok(id) = loader.load_font(&bytes) else {
            continue;
        };
        loader.register_font_features(id, crate::pipeline::font_feature_settings_to_opentype(&features));
        if crate::font_variations_enabled() {
            loader.register_font_variations(id, crate::pipeline::font_variation_settings_to_opentype(&variations));
        }
        loader.register_unicode_ranges(id, unicode_ranges);
        if let Some(scale) = size_adjust {
            loader.register_font_size_adjust(id, scale);
        }
        let alias_family = if zero_render_foundation::font::is_generic_family_keyword(&family) {
            format!("\"{family}\"")
        } else {
            family
        };
        for alias in zero_render_foundation::font::font_face_aliases(&alias_family, weight, is_italic, stretch) {
            loader.register_family_alias(&alias, id);
        }
    }
}

/// 抓取子文档 `<img>` 与 CSS `url()` 图片，键与 painter 的 `image_resource_key` 一致。
///
/// 父页图片由宿主抓取；iframe 栅格发生在父页 paint 内，宿主缓存不会自动带上子文档图。
/// https://html.spec.whatwg.org/multipage/embedded-content.html#the-img-element
fn load_iframe_images(html: &str, css: &str, base: &str) -> (HashMap<u64, (f32, f32)>, Vec<(u64, ImageData)>) {
    let mut srcs = crate::pipeline::extract_img_srcs(html);
    srcs.extend(crate::pipeline::extract_css_image_urls(css));
    srcs.extend(crate::pipeline::extract_html_css_image_urls(html));
    srcs.sort();
    srcs.dedup();
    let doc_url = if base.is_empty() { None } else { Some(base) };
    let mut sizes = HashMap::new();
    let mut decoded = Vec::new();
    for src in srcs.into_iter().take(MAX_IMAGES) {
        let Some(url) = resolve_image_url(base, &src) else {
            continue;
        };
        let image = if url.starts_with("data:") {
            zero_render_foundation::image_cache::decode_data_uri(&url).ok()
        } else {
            fetch_image_bytes(&url)
                .and_then(|bytes| zero_render_foundation::image_cache::decode_image_bytes(&bytes).ok())
        };
        let Some(image) = image else {
            continue;
        };
        let key = crate::paint::image_resource_key(&src, doc_url);
        sizes.insert(key, (image.width as f32, image.height as f32));
        decoded.push((key, image));
    }
    (sizes, decoded)
}

fn raster_iframe_html(html: &str, base: &str, width: u32, height: u32) -> Option<(u32, u32, Vec<u8>)> {
    if html.is_empty() || html.len() > MAX_HTML_BYTES || width == 0 || height == 0 {
        return None;
    }
    let width = width.min(MAX_EDGE);
    let height = height.min(MAX_EDGE);
    let mut loader = FONT_LOADER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = Some(zero_render_foundation::font::system::load_platform_fonts().loader);
        }
        slot.as_ref().map(FontLoader::duplicate)
    })?;
    let mut css = linked_css(html, base);
    css.push_str(&inline_style_css(html));
    load_iframe_fonts(&mut loader, &css, base);
    let (image_sizes, decoded_images) = load_iframe_images(html, &css, base);
    let mut pipeline = crate::pipeline::RenderPipeline::new(width as f32, height as f32);
    pipeline.set_font_resolver(loader.build_font_resolver());
    pipeline.set_font_metric_map(loader.build_line_metric_map());
    pipeline.set_font_loader(Some(std::sync::Arc::new(loader.duplicate())));
    if !base.is_empty() {
        pipeline.set_document_url(Some(base));
    }
    pipeline.set_image_sizes(image_sizes);
    let result = pipeline.render_html(html, &css);
    let mut image_cache = ImageCache::new(64, 32 * 1024 * 1024);
    for (key, image) in decoded_images {
        image_cache.insert_with_key(ImageKey::new(key), image);
    }
    for (key, img_w, img_h, rgba) in &result.canvas_images {
        if let Ok(data) = ImageData::from_rgba(rgba.clone(), *img_w, *img_h) {
            image_cache.insert_with_key(ImageKey::new(*key), data);
        }
    }
    let mut glyph_cache = GlyphCache::new(1024);
    let fb = zero_render_foundation::cpu::render_full_scene(
        width,
        height,
        1.0,
        &result.display_list.primitives,
        &loader,
        &mut glyph_cache,
        Some(&mut image_cache),
        &[],
        &[],
        &[],
        &[],
    );
    Some((fb.width, fb.height, fb.data))
}

impl Painter {
    /// 把 iframe 子文档栅格化后画进内容盒。
    ///
    /// HTML 优先用脚本后收集的 live 文档；没有 live 文档时用 `srcdoc`。
    /// 子文档 `<img>`、CSS 图片和 `@font-face` 在栅格前抓取。嵌套 iframe 最多画 [`MAX_DEPTH`] 层。
    pub(crate) fn paint_iframe_element(&mut self, box_node: &LayoutBox, abs_x: f32, abs_y: f32, doc: &Document) {
        let Some(node_id) = box_node.node_id else {
            return;
        };
        let Some(node) = doc.get(node_id) else {
            return;
        };
        let NodeKind::Element(elem) = &node.kind else {
            return;
        };
        if elem.local_name() != "iframe" {
            return;
        }
        let content_w = box_node.content_width;
        let content_h = box_node.content_height;
        if content_w < 1.0 || content_h < 1.0 {
            return;
        }
        let depth = DEPTH.with(|slot| *slot.borrow());
        if depth >= MAX_DEPTH {
            return;
        }

        let live = find_live_iframe_doc(doc, node_id);
        let (html, base, children) = if let Some(live) = live.filter(|item| !item.html.is_empty()) {
            (live.html, live.base, live.children)
        } else if let Some(srcdoc) = srcdoc_html(doc, node_id) {
            (srcdoc, String::new(), Vec::new())
        } else {
            return;
        };

        let width = content_w.round().max(1.0) as u32;
        let height = content_h.round().max(1.0) as u32;
        DOC_STACK.with(|slot| slot.borrow_mut().push(children));
        DEPTH.with(|slot| *slot.borrow_mut() += 1);
        let raster = raster_iframe_html(&html, &base, width, height);
        DEPTH.with(|slot| {
            let mut slot = slot.borrow_mut();
            *slot = slot.saturating_sub(1);
        });
        DOC_STACK.with(|slot| {
            slot.borrow_mut().pop();
        });
        let Some((rw, rh, rgba)) = raster else {
            return;
        };

        let key = raster_key(&html, &base, rw, rh);
        let content_x = abs_x + box_node.border_left + box_node.padding_left;
        let content_y = abs_y + box_node.border_top + box_node.padding_top;
        self.primitives
            .add_image(zero_render_foundation::primitive::ImagePrimitive {
                rect: zero_render_foundation::geometry::Rect::new(content_x, content_y, content_w, content_h),
                image_key: ImageKey::new(key),
                clip: Some(zero_render_foundation::geometry::Rect::new(
                    content_x, content_y, content_w, content_h,
                )),
                source: None,
                clip_radius: None,
            });
        self.canvas_images.push((key, rw, rh, rgba));
    }
}
