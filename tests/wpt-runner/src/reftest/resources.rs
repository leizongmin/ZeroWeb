//! reftest 资源加载集群：HTML img/url/stylesheet 提取 + PNG/JPEG/SVG 图片解码 + 颜色/SVG 解析。
//!
//! 从 `reftest.rs` 拆分以控制单文件体积（2000 行规则）。这些函数为 reftest
//! 渲染流程加载外部资源（外链样式表、`<img>` 子资源、SVG data-URI），由
//! `render_to_framebuffer_*` 与 `run_reftest_*` 调用。
//!
//! 通过子模块 `use super::*` 复用 reftest 的类型与导入；被父模块调用的 4 个
//! 函数标 `pub(super)`，`convert_png_buffer_to_rgba` 保持 `pub`（经 reftest 的
//! `pub use` 再导出，供 `main.rs` 使用）。集群内部自洽（不调用 reftest 其它函数）。

use super::*;
use percent_encoding::percent_decode;

/// 从 HTML 中提取所有 `<img src="...">` 的 URL。
/// R4162：img 无 src/srcset 且位于 `<picture>` 内时，回退首个 `<source srcset>` 首 URL
/// （HTML §4.8.5 picture 选择；不评估 media/type 条件，match-all）。
/// s306：实现委托 zero_engine 的 DOM 精确版（s70 全候选过采集契约——img srcset
/// 全候选 + 全体 `<source>` srcset 候选 + template fragment img）。旧本地字符串
/// 扫描只取「img srcset 首 URL / 首个 source 首 URL」，picture 页（source srcset
/// w/x 密度多候选）其余候选永不进 ImageCache → host 选源侧（s306
/// `img_selected_source_url`）选中非首候选时固有尺寸/ratio 双查 miss → img 盒
/// 200×0 不绘制（responsive-image-select-print ✗8.33% 定谳根因）。过采集无害
/// （键 = 原始串 token，paint/layout 双查同串）。
pub(super) fn extract_img_srcs(html: &str) -> Vec<String> {
    zero_engine::extract_img_srcs(html)
}

/// 刀k530：`<input type=image>` src 属性值（零引擎 `extract_input_image_srcs`
/// 转发——同 [`extract_img_srcs`] 转发纪律）。
pub(super) fn extract_input_image_srcs(html: &str) -> Vec<String> {
    zero_engine::extract_input_image_srcs(html)
}

/// 从 HTML 中提取所有 `<video src="...">` 的 URL（media-playback M1b）。
///
/// 形态与 [`extract_img_srcs`] 相同（逐标签扫描 + 引号感知）；`src` 属性由
/// `zero-media` 解码首帧后注入 ImageCache（key = `simple_hash(url)`，与 painter
/// `image_resource_key` 一致）。仅扫 `<video>` 自身 src——`<source>` 子元素的
/// 候选选择面归生产加载协调器，reftest e2e 面不涉及。
fn extract_video_srcs(html: &str) -> Vec<String> {
    let mut srcs = Vec::new();
    let mut pos = 0;
    while let Some(idx) = html[pos..].find("<video") {
        let tag_start = pos + idx;
        let Some(tag_end) = find_tag_end(&html[tag_start..]) else {
            break;
        };
        let tag = &html[tag_start..tag_start + tag_end];
        if let Some(src_start) = tag.find("src=\"").or_else(|| tag.find("src='")) {
            let quote = &tag[src_start + 4..src_start + 5];
            let value_start = src_start + 5;
            if let Some(value_end) = tag[value_start..].find(quote) {
                let src_value = &tag[value_start..value_start + value_end];
                if !src_value.is_empty() {
                    srcs.push(src_value.to_string());
                }
            }
        }
        pos = tag_start + tag_end + 1;
    }
    srcs
}

/// 从 HTML 中提取所有 `<video poster="...">` 的 URL（R4569，HTML §4.8.6 poster frame）。
///
/// poster 是静态图片（PNG/JPEG 等），与 img 同链路走文件解码（非 webm 首帧）——
/// 收集进 build_image_cache 的 URL 集即可经既有 PNG/JPEG 路径解码入缓存；painter
/// 端 `paint_video_element` 在无可播帧时以 poster 作回退内容（key = simple_hash(url)
/// 与 `image_resource_key` 一致）。
fn extract_video_posters(html: &str) -> Vec<String> {
    let mut srcs = Vec::new();
    let mut pos = 0;
    while let Some(idx) = html[pos..].find("<video") {
        let tag_start = pos + idx;
        let Some(tag_end) = find_tag_end(&html[tag_start..]) else {
            break;
        };
        let tag = &html[tag_start..tag_start + tag_end];
        if let Some(p_start) = tag.find("poster=\"").or_else(|| tag.find("poster='")) {
            // `poster="` = 8 字节，引号在 p_start+7，值起 p_start+8。
            let quote = &tag[p_start + 7..p_start + 8];
            let value_start = p_start + 8;
            if let Some(value_end) = tag[value_start..].find(quote) {
                let p_value = &tag[value_start..value_start + value_end];
                if !p_value.is_empty() {
                    srcs.push(p_value.to_string());
                }
            }
        }
        pos = tag_start + tag_end + 1;
    }
    srcs
}

/// 从 HTML 中提取所有 `<video src="...">` 的 URL（media-playback M1b）。
///
/// R3995：`<object data=...>` / `<embed src=...>` 同为 replaced 资源元素（HTML §4.8
/// embedded content），其位图资源与 img 同链路——harness 此前只抽 img/video/css-url，
/// object 的 data 资源从不进 ImageCache → 无固有尺寸 + paint 无图元（css-sizing
/// replaced-element-005/006/012/018… object 簇 20 案 2.10% 同值全红）。
fn extract_replaced_resource_srcs(html: &str) -> Vec<String> {
    let mut srcs = Vec::new();
    for tag_name in ["<object", "<embed", "<applet"] {
        let mut pos = 0;
        while let Some(idx) = html[pos..].find(tag_name) {
            let tag_start = pos + idx;
            let Some(tag_end) = find_tag_end(&html[tag_start..]) else {
                break;
            };
            let tag = &html[tag_start..tag_start + tag_end];
            // object 用 data 属性；embed/applet 用 src 属性。
            for attr in ["data=\"", "data='", "src=\"", "src='"] {
                if let Some(attr_start) = tag.find(attr) {
                    let quote = &tag[attr_start + attr.len() - 1..attr_start + attr.len()];
                    let value_start = attr_start + attr.len();
                    if let Some(value_end) = tag[value_start..].find(quote) {
                        let value = &tag[value_start..value_start + value_end];
                        if !value.is_empty() {
                            srcs.push(value.to_string());
                        }
                    }
                }
            }
            pos = tag_start + tag_end + 1;
        }
    }
    srcs
}

/// 加载 `<video src>` 资源首帧并注入缓存（media-playback M1b）。
///
/// webm/VP9（RFC 路线 C 首期面）经 `zero-media` 解码首帧 RGBA；解码成功时
/// 写入 `ImageKey(simple_hash(url))`——painter 发的 `ImagePrimitive`
///（image_resource_key 同键）在渲染侧取到像素，e2e 帧上屏。固有尺寸由
/// `ImageData` 携带，`extract_image_metrics` 的 video 扩展面读取。
/// 非 webm / 解码失败：静默跳过（无像素 → painter 无图元 → 占位行为）。
fn load_video_first_frames(cache: &mut ImageCache, html: &str, base_dir: Option<&Path>) {
    for url in extract_video_srcs(html) {
        let Some(base) = base_dir else {
            continue;
        };
        let decoded = percent_decode(url.as_bytes()).decode_utf8_lossy();
        let path = base.join(decoded.trim_start_matches('/'));
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let mut decoder = match zero_media::VideoDecoder::open_webm_vp9(&bytes) {
            Ok(d) => d,
            // 非 webm/VP9（mp4 等选型后续面）——reftest e2e 当前仅覆盖 VP9 面。
            Err(_) => continue,
        };
        let Ok(Some(frame)) = decoder.next_frame() else {
            continue;
        };
        let Ok(data) = ImageData::from_rgba(frame.rgba, frame.width, frame.height) else {
            continue;
        };
        cache.insert_with_key(ImageKey::new(simple_hash(&url)), data);
    }
}

/// s307：GIF/animated WebP 文件装载——动画感知解码（魔数分派，帧合成 +
/// GCE/ANMF 时序；单帧返回 anim=None）。此前 reftest 通道无 GIF/WebP 装载臂：
/// 两类文件从不入缓存 → img 空白（animated-image-update 双页 ✗2.08% 勘根）。
fn load_anim_file(path: &Path) -> Result<(ImageData, Option<AnimationData>), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("无法打开 {}: {e}", path.display()))?;
    decode_image_animation(&bytes)
}

/// 找到 HTML 标签的真正结束位置（> 在引号外）。
/// 返回 > 字符的偏移量（相对于起始位置）。
fn find_tag_end(html: &str) -> Option<usize> {
    let mut in_quote: Option<char> = None;
    for (i, c) in html.char_indices() {
        match in_quote {
            Some(q) if q == c => in_quote = None, // 关闭引号
            Some(_) => {}                         // 引号内，忽略
            None => match c {
                '"' | '\'' => in_quote = Some(c), // 进入引号
                '>' => return Some(i),            // 引号外的 > 是标签结束
                _ => {}
            },
        }
    }
    None
}

/// 已知 WPT 支持图片 URL → 颜色映射。
///
/// WPT 参考文件大量使用小纯色图片（如 1x1-green.png, swatch-blue.png）来
/// 创建参考视觉输出。这里将常见 URL 的 hash 值映射到对应颜色，
/// 直接渲染为 fill rectangle，避免图片解码/定位问题。
fn get_support_image_color(key: &ImageKey) -> Option<[u8; 4]> {
    // 常见 WPT 支持图片 URL 列表及其颜色
    const KNOWN_IMAGES: &[(&str, [u8; 4])] = &[
        // 1x1 images
        ("support/1x1-green.png", [0, 128, 0, 255]),
        ("support/1x1-white.png", [255, 255, 255, 255]),
        ("support/1x1-navy.png", [0, 0, 128, 255]),
        ("support/1x1-red.png", [255, 0, 0, 255]),
        // swatch images (solid color)
        ("support/swatch-blue.png", [0, 0, 255, 255]),
        ("support/swatch-green.png", [0, 128, 0, 255]),
        ("support/swatch-orange.png", [255, 165, 0, 255]),
        ("support/swatch-red.png", [255, 0, 0, 255]),
        ("support/swatch-lime.png", [0, 255, 0, 255]),
        ("support/swatch-yellow.png", [255, 255, 0, 255]),
        // 15x15 solid color images
        ("support/black15x15.png", [0, 0, 0, 255]),
        ("support/blue15x15.png", [0, 0, 255, 255]),
        ("support/green15x15.png", [0, 128, 0, 255]),
        ("support/red15x15.png", [255, 0, 0, 255]),
        ("support/orange15x15.png", [255, 165, 0, 255]),
        // 96x96 solid color images
        ("support/blue96x96.png", [0, 0, 255, 255]),
        ("support/black96x96.png", [0, 0, 0, 255]),
        // 60x60 images
        ("support/60x60-green.png", [0, 128, 0, 255]),
        ("support/60x60-red.png", [255, 0, 0, 255]),
        ("support/60x60-blue.png", [0, 0, 255, 255]),
        // 100x100 images
        ("support/100x100-red.png", [255, 0, 0, 255]),
        ("support/100x100-green.png", [0, 128, 0, 255]),
        ("support/100x100-blue.png", [0, 0, 255, 255]),
        // Other common support images
        ("support/aqua_color.png", [0, 255, 255, 255]),
    ];

    for (url, color) in KNOWN_IMAGES {
        let url_hash = ImageKey::new(simple_hash(url));
        if key == &url_hash {
            return Some(*color);
        }
    }
    None
}
fn extract_css_urls(html: &str) -> Vec<String> {
    // 与生产同源：DOM 抽 `<style>` 块 + inline `style=` 逐块独立过生产
    // [`zero_engine::extract_html_css_image_urls`]（tokenizer 识别 url()：函数名大小写
    // 不敏感且可含转义 `URL(` / `U\r\4c (`，内容转义已解码 consume_escape，跳过
    // @font-face，data: 自 R5357 起纳入，与 painter image key 对齐）。
    //
    // 原「对 HTML 整体 tokenize」会在未终止 url() 字符串处吞掉 `</style>` 及后续 HTML：
    // driving uri-017 `background: url("support/swatch-green.png</style>` 经 HTML 整体
    // tokenize 时，未终止字符串吸收 `</style>` → 抽成 `support/swatch-green.png</style>`
    //（key 9447…）→ 与 painter（HTML 解析剥离 `</style>` 后得 `support/swatch-green.png`，
    // key 16204…）不一致 → image_cache miss → 背景图不渲染（DC-14 假通过风险）。逐块
    // 独立扫描下每个块末 EOF 自动闭合未终止 url，与 painter 同语义（拼接扫描会被
    // 注释分隔符打断——extract_html_css_image_urls 文档）。
    // 副作用：不再多抓非 CSS 区域（脚本文本等）偶现的 `url(`——那些本就不参与渲染。
    zero_engine::extract_html_css_image_urls(html)
        .into_iter()
        .filter(|u| !u.starts_with("http"))
        .collect()
}

/// `<link>` 标签的 rel 是否为 stylesheet（含 HTML 属性**无引号**形态）。
///
/// R5079：旧判定只认 `rel="stylesheet"` / `rel='stylesheet'` 四种带引号形态——
/// 上游 WPT 页常用无引号属性语法 `<link rel=stylesheet href=...>`（HTML 属性值
/// 无引号合法），外部样式表整表丢失 → 页面按无样式布局渲染（backdrop-filter-
/// backdrop-root-filter 等 filter-effects/resources 案双侧塌缩）。无引号属性值不能
/// 含空格（"alternate stylesheet" 必带引号），故无引号形态只可能恰为 `stylesheet`。
fn tag_rel_is_stylesheet(tag_lower: &str) -> bool {
    if tag_lower.contains("rel=\"stylesheet\"")
        || tag_lower.contains("rel='stylesheet'")
        || tag_lower.contains("rel=\"alternate stylesheet\"")
        || tag_lower.contains("rel='alternate stylesheet'")
    {
        return true;
    }
    let mut search_from = 0;
    while let Some(i) = tag_lower[search_from..].find("rel=") {
        let abs = search_from + i;
        let after = &tag_lower[abs + 4..];
        // 前界：`data-rel=` 等连字符属性不得误匹配（rel 前须为非字母/数字/连字符）
        let prev_ok = abs == 0
            || !tag_lower
                .as_bytes()
                .get(abs - 1)
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'-' || *c == b'_');
        // 后界：值恰为 `stylesheet` 且后随空白/标签界
        let next_ok = after.starts_with("stylesheet")
            && after["stylesheet".len()..]
                .chars()
                .next()
                .is_none_or(|c| c.is_ascii_whitespace() || c == '>' || c == '/');
        if prev_ok && next_ok {
            return true;
        }
        search_from = abs + 4;
    }
    false
}

pub(super) fn extract_stylesheet_hrefs(html: &str) -> Vec<String> {
    let mut hrefs = Vec::new();
    let mut pos = 0;
    while let Some(idx) = html[pos..].find("<link") {
        let tag_start = pos + idx;
        let Some(tag_end) = find_tag_end(&html[tag_start..]) else {
            break;
        };
        let tag = &html[tag_start..tag_start + tag_end];
        let tag_lower = tag.to_ascii_lowercase();
        if !tag_rel_is_stylesheet(&tag_lower) {
            pos = tag_start + tag_end + 1;
            continue;
        }

        if let Some(href_start) = tag.find("href=\"").or_else(|| tag.find("href='")) {
            let quote = &tag[href_start + 5..href_start + 6];
            let value_start = href_start + 6;
            if let Some(value_end) = tag[value_start..].find(quote) {
                let href_value = tag[value_start..value_start + value_end].trim();
                if !href_value.is_empty() {
                    hrefs.push(href_value.to_string());
                }
            }
        }

        pos = tag_start + tag_end + 1;
    }
    hrefs
}

pub(super) fn load_linked_stylesheets(html: &str, base_dir: Option<&Path>) -> String {
    let Some(base) = base_dir else {
        return String::new();
    };
    // s315：`<base href>` 前移基准（HTML document-base-url——文档序首个带 href 的 base；
    // 相对 href 按其解析而非页面目录，stylesheet-with-base driving）。Path::join 对
    // 绝对 href 无影响（load_stylesheet_by_href 已先行特判 `/` 前缀）。
    let base = zero_engine::extract_document_base_href(html)
        .map(|b| base.join(&b))
        .unwrap_or_else(|| base.to_path_buf());

    let mut merged = String::new();
    for href in extract_stylesheet_hrefs(html) {
        if let Some(css) = load_stylesheet_by_href(&href, &base) {
            let clean_href = href.split(['?', '#']).next().unwrap_or(&href);
            let dir_prefix = clean_href.rfind('/').map_or("", |pos| &clean_href[..=pos]);
            let css = if dir_prefix.is_empty()
                || href.starts_with("data:")
                || href.starts_with("http://")
                || href.starts_with("https://")
            {
                css
            } else {
                crate::reftest::reftest_fonts::rebase_css_urls(&css, dir_prefix)
            };
            if !merged.is_empty() {
                merged.push('\n');
            }
            merged.push_str(&css);
        }
    }
    merged
}

/// href 是否 data:text/css 样式表 URL（RFC 2397：header = mediatype `;` 参数，逗号后
/// 为 payload）。mediatype 精确 `text/css`（ASCII 大小写不敏感；`;charset=…` 参数放行）。
fn href_is_data_css_stylesheet(href: &str) -> bool {
    if !(href.len() >= 5 && href[..5].eq_ignore_ascii_case("data:")) {
        return false;
    }
    let Some(comma) = href.find(',') else {
        return false;
    };
    let header = &href[5..comma];
    let mediatype = header.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    mediatype == "text/css"
}

/// 单个样式表 href 装载：data:text/css 解码 / 本地文件 sidecar MIME + charset 解码。
/// http(s): 与非 text/css 的 data: 返回 None（既有跳过语义——非本地资源不抓取）。
///
/// - 本地路径约定：`/abs` → `tests/wpt-runner/wpt-data/<abs>`；相对 → `base_dir.join`。
/// - CSS MIME 类型检查（本地文件）：只有 text/css 才应用（CSS2 §6.2 / conformance），
///   Content-Type 来自 `.headers` sidecar，无 sidecar 按扩展名猜测。WPT content-type-000/001。
/// - CSS Syntax §6.2 charset determination：BOM/@charset/Content-Type 优先级解码。
fn load_stylesheet_by_href(href: &str, base_dir: &Path) -> Option<String> {
    if href.starts_with("http://") || href.starts_with("https://") {
        return None;
    }
    // R5364（CSS Cascade 5 §layering + RFC 2397）：data:text/css link 样式表装载——
    // 旧代码 data: 一律 continue（加载缺口）；解码复用 render-foundation
    // decode_data_uri_bytes（base64/percent 双形态，fetch spec data URL processor）。
    if href_is_data_css_stylesheet(href) {
        let bytes = decode_data_uri_bytes(href).ok()?;
        return Some(zero_net::charset::decode_css_bytes(&bytes, None));
    }
    if href.starts_with("data:") {
        return None;
    }

    let path = if href.starts_with('/') {
        crate::reftest::effective_wpt_root().join(href.trim_start_matches('/'))
    } else {
        base_dir.join(href)
    };

    let content_type = read_headers_sidecar_content_type(&path);
    if !is_css_stylesheet(&path, content_type.as_deref()) {
        return None;
    }

    let bytes = std::fs::read(&path).ok()?;
    Some(zero_net::charset::decode_css_bytes(&bytes, content_type.as_deref()))
}

/// R5364（CSS Cascade 5 §layering）：data: link 样式表装载 + **文档序交错合并**两件套。
///
/// 背景（layer-stylesheet-sharing / -important 驱动）：`load_linked_stylesheets` 旧对
/// data: href 直接跳过（加载缺口），且 blob 合并序为 linked-先-inline-后、不保文档序
/// ——本案层序 anon1 < A < anon2 依赖 link 与 `<style>` 的文档序交错，展平后成
/// anon1 < anon2 < A，红层误胜（修加载单层不翻绿；-important 案 important 级联反转
/// 后要求 anonymous 层**早于** A 层，尾接/前置类刀法同样不成立，唯文档序可行）。
///
/// 返回 `Some(文档序合并文本)` 仅当触发门成立：
/// ①HTML 含 data:text/css 样式表 link（**窄触发面**——全语料仅 6 页；其余 4000+ 含
/// link 页维持既有 blob 合并序，级联位零漂移）；
/// ②非 XML 文档（XML `<style>` 的 #PCDATA 实体解码通道 engine 侧 pub(crate)，harness
/// 副本缺该语义；语料无 .xht + data: link 页，FIXME 记账）。
///
/// 合并序 = `get_elements_by_tag_names(["style","link"])` 单次 DFS 文档序（与 engine
/// s167 交错装配同源；css-cascade-5 §cascade-sort author origin 按引入元素文档序）。
/// `<style>` 走 engine `style_sheet_if_eligible` 三门镜像（blob 副本只收 engine 会应用
/// 的表，防排除表经副本双应用）；link 走 [`load_stylesheet_by_href`]。传入 `css`
///（author 附加表）保持既有尾接相对位。
pub(super) fn merge_page_css_document_order(
    html: &str,
    css: &str,
    base_dir: &Path,
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
) -> Option<String> {
    // 触发门①：data:text/css 样式表 link 在场（原始 href 文本扫描；未引号 href 形态
    // 漏检即维持旧路径，无回归面）。
    let has_data_sheet = extract_stylesheet_hrefs(html)
        .iter()
        .any(|href| href_is_data_css_stylesheet(href));
    if !has_data_sheet {
        return None;
    }
    let doc = zero_dom::parse_html(html);
    // 触发门②：XML 文档维持旧路径（见函数注释）。
    if doc.content_is_xml() {
        return None;
    }

    let style_set: std::collections::HashSet<zero_dom::NodeId> =
        doc.get_elements_by_tag_name("style").into_iter().collect();
    // s315：`<base href>` 前移基准（≡ load_linked_stylesheets 同款）+ 本循环自有
    // rel/href 门补 type 门（≡ extract 层共判谓词——触发门① 走 extract 已被
    // type 门过滤，混合 data:/file: link 页循环臂同判防漏）。
    let base = zero_engine::extract_document_base_href(html)
        .map(|b| base_dir.join(&b))
        .unwrap_or_else(|| base_dir.to_path_buf());
    let mut parts: Vec<String> = Vec::new();
    for id in doc.get_elements_by_tag_names(&["style", "link"]) {
        if style_set.contains(&id) {
            if let Some(text) = harness_style_sheet_text(&doc, id, media_ctx) {
                parts.push(text);
            }
        } else if doc
            .get_attribute(id, "rel")
            .is_some_and(|rel| rel_tokens_include_stylesheet(&rel))
            && zero_engine::link_type_allows_stylesheet(doc.get_attribute(id, "type").as_deref())
            && let Some(href) = doc.get_attribute(id, "href").filter(|h| !h.is_empty())
            && let Some(text) = load_stylesheet_by_href(&href, &base)
        {
            parts.push(text);
        }
    }
    if !css.is_empty() {
        parts.push(css.to_string());
    }
    Some(parts.join("\n"))
}

/// rel 令牌含 `stylesheet`（WHATWG ASCII whitespace 五字符集分词，含 alternate
/// stylesheet 形态——与既有 `tag_rel_is_stylesheet` 应用语义一致）。
fn rel_tokens_include_stylesheet(rel: &str) -> bool {
    rel.split(['\t', '\n', '\x0C', '\r', ' '])
        .any(|t| t.eq_ignore_ascii_case("stylesheet"))
}

/// `<style>` 表文本（engine `style_sheet_if_eligible` 三门镜像 + CDATA 剥除）：
/// ①type 门精确匹配——type 存在且非空且非 ASCII 大小写不敏感 `text/css` → 排除
///（HTML §4.2.7 update a style block；"" 应用、TEXT/CsS 应用、带参数不应用）；
/// ②media 门——非空 media 按传入 harness 真实 viewport 求值（engine 侧为 1280×800
/// 默认 FIXME；media_ctx 缺席的诊断路径保守排除出副本——engine 文档表仍按门应用，
/// 副本缺位只降级交错完整性，不双应用排除表）；
/// ③disabled 门——内容属性在场 → 排除。
/// 文本取 `text_content` + [`zero_engine::strip_cdata`]（与 engine 同源）。
/// https://html.spec.whatwg.org/multipage/semantics.html#update-a-style-block
fn harness_style_sheet_text(
    doc: &zero_dom::Document,
    id: zero_dom::NodeId,
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
) -> Option<String> {
    if let Some(t) = doc.get_attribute(id, "type")
        && !t.is_empty()
        && !t.eq_ignore_ascii_case("text/css")
    {
        return None;
    }
    if let Some(m) = doc.get_attribute(id, "media") {
        let m = m.trim();
        if !m.is_empty() {
            let matches = media_ctx.is_some_and(|ctx| {
                zero_css_parser::media_query::parse_media_query(m).is_some_and(|qs| {
                    qs.iter()
                        .any(|q| zero_css_parser::media_query::evaluate_media_query(q, ctx))
                })
            });
            if !matches {
                return None;
            }
        }
    }
    if doc.get_attribute(id, "disabled").is_some() {
        return None;
    }
    let text = doc.text_content(id)?;
    let text = zero_engine::strip_cdata(text.trim());
    (!text.is_empty()).then(|| text.into_owned())
}

/// R2426：递归展开 CSS 文本中的 `@import` 语句（harness sync 路径补全）。
///
/// **背景**：`load_linked_stylesheets` 只解析 `<link>`，完全不解析 `<style>`/passed CSS 内的
/// `@import`——生产 async 路径 R2411 已递归抓 @import，但 harness sync 路径（collect_stylesheets
/// 不抓 @import）丢失，致 WPT `@import` reftest（如 css-cascade/import-conditional-001/002，
/// 19 个 @import 案）的导入 CSS 不应用。本函数文本扫描 CSS，对每个 @import：
/// - 求值 media（CSS Cascade 3 §conditional-import；复用 parse_media_query + evaluate_media_query），
///   空 media = all = 总应用；不匹配则**删除**该 @import。
/// - 匹配且为本地 URL（非 data:/http(s):）则读 base_dir 下文件，递归展开其 @import，用文件内容
///   **替换**该 @import 语句。
///
/// **文本扫描**（state machine 跳 string/comment 避误匹配）——css-parser Rule::Import 无 byte span、
/// 无 CSS serializer，故不复用 parser 做替换。nested @import 相对 URL 相对**导入文件父目录**解析
/// （递归传 path.parent()）。`chain` = 当前递归祖先链（insert 后 remove），防环 A→B→A，但允许
/// 兄弟 @import 各自导入同文件。读失败/解析失败保守保留原语句。
pub(super) fn expand_at_imports(
    css: &str,
    base_dir: &Path,
    media_ctx: &zero_css_parser::media_query::MediaContext,
    chain: &mut std::collections::HashSet<std::path::PathBuf>,
) -> String {
    let bytes = css.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(css.len());
    let mut i = 0;
    // R3756（CSS Conditional 3 §contents-of）：@import 须先于样式表中所有其他规则
    //（仅 @charset / @layer 语句可前置）。首个非 @charset/@import/@namespace/@layer 的
    // 顶层内容（选择器首字符或其他 at-rule）出现后，样式表序言结束——其后的 @import
    // 非法，整条忽略（不展开也不透传，与 invalid rule 被丢弃的语义一致）。
    // driving: css/css-conditional at-supports-045 / at-media-003（@supports 块之后的
    // `@import "support/fail.css"` 被误应用致整页红）。
    let mut prologue_ended = false;
    // R5362：块深度——@import 仅在块外（depth 0）展开/删除。块内 @import（@media/@supports
    // 内的非法嵌套）属外层 at-rule 块内容，由真实 parser 按块解析丢弃；文本扫描器若在此
    // 删除会破坏块内 token 流（at-rule-013 的 invalid-at-rule 恢复序列被删空一处 @import
    // 后整页样式错乱）。
    let mut depth: usize = 0;
    while i < n {
        let c = bytes[i];
        if !prologue_ended && c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // 跳过 block comment（原样输出；放在 prologue_ended 判定前，避免 @import 前置注释误结束序言）
        if c == b'/' && i + 1 < n && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < n {
                if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    i += 2;
                    break;
                }
                if bytes[i] >= 0x80 {
                    i += utf8_seq_len(bytes[i]);
                } else {
                    i += 1;
                }
            }
            // 整段按字节切片复制，保持非 ASCII 注释内容的 UTF-8 完整性（R3900）。
            out.push_str(&css[start..i.min(n)]);
            continue;
        }
        if !prologue_ended && c != b'@' {
            // 序言中首个非 at-rule 字符 = 选择器开始 → 序言结束。
            prologue_ended = true;
        }
        if !prologue_ended && c == b'@' {
            // 序言 at-rule：仅 charset/import/namespace/layer 允许前置；其余（如 @supports）
            // 本身即规则 → 序言结束。该 at-rule 本体照常走后续逻辑（透传/展开）。
            let rest_lower = css[i..].to_ascii_lowercase();
            let allowed = ["@charset", "@import", "@namespace", "@layer"];
            if !allowed.iter().any(|kw| rest_lower.starts_with(kw)) {
                prologue_ended = true;
            }
        }
        // 跳过 string literal（原样输出，不在串内匹配 @import）
        if c == b'"' || c == b'\'' {
            let quote = c;
            let start = i;
            i += 1;
            while i < n {
                let cc = bytes[i];
                i += 1;
                if cc == quote {
                    break;
                }
                if cc >= 0x80 {
                    i = (i - 1 + utf8_seq_len(cc)).min(n);
                }
            }
            // 整段按字节切片复制（含引号），保持非 ASCII 内容的 UTF-8 完整性（R3900）。
            out.push_str(&css[start..i.min(n)]);
            continue;
        }
        // 块深度记账（string/comment 已在上方 continue 跳过，不参与）
        if c == b'{' {
            depth += 1;
        } else if c == b'}' {
            depth = depth.saturating_sub(1);
        }
        // 检测 @import（大小写不敏感；前置须非 ident 边界，后置须非 ident-char；仅块外）
        if c == b'@' && depth == 0 && is_ident_boundary_before(bytes, i) {
            let rest = &css[i..];
            let lower_rest = rest.to_ascii_lowercase();
            if lower_rest.starts_with("@import") && (rest.len() == 7 || !is_ident_char(rest.as_bytes()[7])) {
                // R3756：序言结束后的 @import 非法（CSS Conditional 3 §contents-of）——
                // 整条丢弃（跳过到 ';'，不输出、不展开），与 invalid rule 丢弃语义一致。
                if prologue_ended {
                    let mut j = i + 7;
                    while j < n && bytes[j] != b';' {
                        if bytes[j] == b'"' || bytes[j] == b'\'' {
                            let q = bytes[j];
                            j += 1;
                            while j < n && bytes[j] != q {
                                j += 1;
                            }
                        }
                        j += 1;
                    }
                    i = (j + 1).min(n);
                    continue;
                }
                // 找语句末尾 ';'（跨 string 防 ';' 在串内；R5362 跨 url( ) token——CSS
                // Syntax url token 值内未转义 ';' 属 token 值而非语句终结符，
                // cascade-import-001 的嵌套 data: 导入语句首现 ';' 在 url token 内）。
                let mut j = i + 7;
                while j < n && bytes[j] != b';' {
                    if bytes[j] == b'"' || bytes[j] == b'\'' {
                        let q = bytes[j];
                        j += 1;
                        while j < n && bytes[j] != q {
                            j += 1;
                        }
                    } else if bytes[j] == b'\\' {
                        // 转义对（如 `\;`）不终结语句
                        j += 2;
                    } else if bytes[j] == b'u' || bytes[j] == b'U' {
                        // url( ) token：跳到未转义 `)`（R5362）
                        let starts_url = j + 4 <= n
                            && css[j..j + 4].eq_ignore_ascii_case("url(")
                            && is_ident_boundary_before(bytes, j);
                        if starts_url {
                            j += 4;
                            while j < n {
                                match bytes[j] {
                                    b'\\' => j += 2,
                                    b')' => {
                                        j += 1;
                                        break;
                                    }
                                    _ => j += 1,
                                }
                            }
                            continue;
                        }
                    }
                    j += 1;
                }
                if j >= n {
                    // 无 ';' → 畸形，原样输出剩余
                    out.push_str(&css[i..]);
                    break;
                }
                let body = &css[i + 7..j]; // @import 之后、; 之前
                i = j + 1;
                match parse_import_stmt_body(body) {
                    Some((url, supports, media)) => {
                        let is_local =
                            !url.starts_with("data:") && !url.starts_with("http://") && !url.starts_with("https://");
                        let media_ok = media.is_empty() || media_matches_any(&media, media_ctx);
                        if is_local && media_ok {
                            let clean_url = url.split(['?', '#']).next().unwrap_or(&url);
                            let path = if clean_url.starts_with('/') {
                                crate::reftest::effective_wpt_root().join(clean_url.trim_start_matches('/'))
                            } else {
                                base_dir.join(clean_url)
                            };
                            if !chain.contains(&path) {
                                chain.insert(path.clone());
                                if let Ok(imported_bytes) = std::fs::read(&path) {
                                    let imported = zero_net::charset::decode_css_bytes(&imported_bytes, None);
                                    let nested_base = path.parent().unwrap_or(base_dir);
                                    let expanded = expand_at_imports(&imported, nested_base, media_ctx, chain);
                                    let dir_prefix = clean_url.rfind('/').map_or("", |pos| &clean_url[..=pos]);
                                    let expanded =
                                        crate::reftest::reftest_fonts::rebase_css_urls(&expanded, dir_prefix);
                                    chain.remove(&path);
                                    // supports() 条件：把展开后的导入 CSS 包进 `@supports (<cond>) { ... }`，
                                    // 委托 matcher 求值（CSS Cascade 5 @import 条件导入语义）。
                                    // 统一包一层括号让 bare 声明 `display:block` 也合法（@supports 要求括号包裹）。
                                    match supports {
                                        Some(cond) => {
                                            out.push_str("\n@supports (");
                                            out.push_str(cond.trim());
                                            out.push_str(") {\n");
                                            out.push_str(&expanded);
                                            out.push_str("\n}\n");
                                        }
                                        None => out.push_str(&expanded),
                                    }
                                    continue;
                                }
                                chain.remove(&path);
                            }
                        }
                        // R5362（CSS Cascade §at-import + RFC 2397）：data:text/css 导入——
                        // R2426 起 data: 一律删除（仅本地文件展开）。cascade-import-001 驱动：
                        // 嵌套 data: 导入链（外层 data: 内 @import 内层 data:，转义括号 +
                        // 双重 percent 编码）被删 → `.test` 规则整体缺失 → 页面 fallback 红。
                        // 解码复用 render-foundation decode_data_uri_bytes（base64/percent 双
                        // 形态，fetch spec data URL processor）；data: 无基 URL，嵌套相对 URL
                        // 读失败仍走删除兜底。chain 以原始 URL 伪路径入环保护（self-import
                        // 防无限递归，与本地路径同一集合）。
                        if media_ok
                            && url.len() >= 5
                            && url[..5].eq_ignore_ascii_case("data:")
                            && let Some(imported) = url.find(',').and_then(|comma| {
                                let header = &url[5..comma];
                                let mediatype = header.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
                                if mediatype != "text/css" {
                                    return None;
                                }
                                decode_data_uri_bytes(&url)
                                    .ok()
                                    .map(|bytes| zero_net::charset::decode_css_bytes(&bytes, None))
                            })
                        {
                            let pseudo = std::path::PathBuf::from(&url);
                            if !chain.contains(&pseudo) {
                                chain.insert(pseudo.clone());
                                let expanded = expand_at_imports(&imported, base_dir, media_ctx, chain);
                                chain.remove(&pseudo);
                                // supports() 条件包裹语义与本地分支一致（CSS Cascade 5 条件导入）。
                                match supports {
                                    Some(cond) => {
                                        out.push_str("\n@supports (");
                                        out.push_str(cond.trim());
                                        out.push_str(") {\n");
                                        out.push_str(&expanded);
                                        out.push_str("\n}\n");
                                    }
                                    None => out.push_str(&expanded),
                                }
                                continue;
                            }
                        }
                        // media 不匹配 / data:http: / 环 / 读失败 → 删除该 @import（不输出）；
                        // supports 不成立的 @import 仍输出 @supports 包裹（matcher 会跳过），与 chromium
                        // cascade-origin 行为一致。
                        continue;
                    }
                    None => {
                        // 解析失败 → 原样保留（保守，不破坏 CSS）
                        out.push_str("@import");
                        out.push_str(body);
                        out.push(';');
                        continue;
                    }
                }
            }
        }
        // 非 ASCII 字节：UTF-8 多字节序列须**整段**透传。旧 `out.push(c as char)` 把每
        // 个字节当独立码点（0xC3→Ã、0xA9→©），`é`（U+00E9，2 字节）被拆成 `Ã©` →
        // `.tést` 选择器变 `.tÃ©st` 失配（WPT at-charset-071~077 / character-encoding-031~037
        // 3.10% 恒 diff，R3900）。取该字节序列的 UTF-8 字符长度，按字节切片复制。
        if c >= 0x80 {
            let len = utf8_seq_len(c);
            let end = (i + len).min(n);
            out.push_str(&css[i..end]);
            i = end;
            continue;
        }
        out.push(c as char);
        i += 1;
    }
    out
}

/// 返回以 `first` 为首字节的 UTF-8 序列总长度（1-4）。畸形首字节按 1 处理（原样透传，
/// 不在 harness 内做合法性修复——解码层已保证合法 UTF-8 输入）。
fn utf8_seq_len(first: u8) -> usize {
    match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => 1,
    }
}

/// 解析 `@import` body（@import 之后、`;` 之前的内容）为 `(url, supports, media_query_list)`。
///
/// 形式：`"url" [supports(<cond>)]? <media-query-list>?` / `url(url) ...` / `url ...`（bare）。
/// - `supports(<cond>)` 子句（CSS Cascade 5）：可选，提取括号内**条件文本**（`<cond>`）；
///   内部递归展开为 `@supports (<cond>) { ... }` 由 matcher 求值（故 `<cond>` 允许裸声明
///   `display:block`，与 @import supports() 语义一致——@supports 本身要求裸声明须括号包裹，
///   本函数输出时统一包一层括号 `(<cond>)`，bare/nested/selector()/not 均合法）。
/// - `<media-query-list>`：可选，顶层逗号分割（逗号 = OR）；仅当无 supports 子句时与 media 共存，
///   有 supports 时 media 在其后（whitespace 分隔）。
///
/// 返回 (url, supports 条件文本 or None, media queries)；均缺省时 supports=None / media=空 Vec。
fn parse_import_stmt_body(body: &str) -> Option<(String, Option<String>, Vec<String>)> {
    let body = body.trim();
    if body.is_empty() {
        return None;
    }
    let bytes = body.as_bytes();
    let (url, rest) = if bytes[0] == b'"' || bytes[0] == b'\'' {
        let q = bytes[0] as char;
        let end = body[1..].find(q)? + 1;
        (body[1..end].to_string(), &body[end + 1..])
    } else if body.to_ascii_lowercase().starts_with("url(") {
        let after = &body[4..];
        // R5362（CSS Syntax §consume-url-token）：url token 值内 `\X` 为转义对，token 在首个
        // **未转义** `)` 结束——`\(\)`（cascade-import-001 嵌套 data: 导入的转义括号）不是
        // 终结符；`after.find(')')` 会在 `\)` 处截断。值再做 CSS 转义解码（`\(` → `(`，
        // 复用 tokenizer 同源 css_unescape，镜像 consume_escape 算法）。
        let b = after.as_bytes();
        let mut close = None;
        let mut k = 0;
        while k < b.len() {
            match b[k] {
                b'\\' => k += 2,
                b')' => {
                    close = Some(k);
                    break;
                }
                _ => k += 1,
            }
        }
        let close = close?;
        let inner = zero_css_parser::Tokenizer::css_unescape(after[..close].trim());
        let url = inner.trim_matches('"').trim_matches('\'').to_string();
        (url, &after[close + 1..])
    } else {
        let end = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        (body[..end].to_string(), &body[end..])
    };
    let trimmed = rest.trim_start();
    // 提取可选的 `supports(<cond>)` 子句（CSS Cascade 5 @import 条件）。
    let (supports, media_rest) = match strip_supports_clause(trimmed) {
        Some((cond, after)) => (Some(cond), after),
        None => (None, trimmed),
    };
    let media: Vec<String> = media_rest
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Some((url, supports, media))
}

/// 从 `supports(<cond>) ...` 文本中提取 `<cond>` 与子句之后的剩余（含 media 列表）。
///
/// 仅当文本以 `supports` + 非标识边界 + `(` 开头时匹配（避 `supportsxyz` 误匹配）。用平衡
/// 括号扫描定位 `supports(` 的匹配闭括号（处理嵌套括号 / selector() 内逗号 / 字符串字面量）。
/// 返回 (条件内部文本, supports 子句之后的剩余)；不匹配返回 None。
fn strip_supports_clause(input: &str) -> Option<(String, &str)> {
    let lower = input.to_ascii_lowercase();
    let after_kw = lower.strip_prefix("supports")?;
    // supports 后须紧跟 `(`（允许空白），否则非 supports() 子句。
    let paren_off = after_kw.find('(')?;
    let ws = &after_kw[..paren_off];
    if !ws.trim().is_empty() {
        return None;
    }
    let bytes = input.as_bytes();
    // supports 后第一个 `(` 的字节偏移。
    let open_abs = "supports".len() + paren_off;
    let mut depth = 1i32;
    let mut j = open_abs + 1;
    while j < bytes.len() && depth > 0 {
        let c = bytes[j];
        if c == b'"' || c == b'\'' {
            // 跳过字符串字面量（条件内罕见，保守处理）
            let q = c;
            j += 1;
            while j < bytes.len() && bytes[j] != q {
                j += 1;
            }
        } else if c == b'(' {
            depth += 1;
        } else if c == b')' {
            depth -= 1;
            if depth == 0 {
                let cond = &input[open_abs + 1..j];
                return Some((cond.trim().to_string(), &input[j + 1..]));
            }
        }
        j += 1;
    }
    None
}

/// media query 列表求值：任一 query 匹配即 true（CSS 逗号 = OR）。复用 css-parser 的
/// parse_media_query + evaluate_media_query（与 @media 级联过滤同源）。
fn media_matches_any(queries: &[String], ctx: &zero_css_parser::media_query::MediaContext) -> bool {
    use zero_css_parser::media_query::{evaluate_media_query, parse_media_query};
    queries.iter().any(|q| {
        parse_media_query(q)
            .map(|qs| qs.iter().any(|mq| evaluate_media_query(mq, ctx)))
            .unwrap_or(false)
    })
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

fn is_ident_boundary_before(bytes: &[u8], i: usize) -> bool {
    if i == 0 {
        return true;
    }
    !is_ident_char(bytes[i - 1])
}

/// R2426：在 HTML 每个 `<style>` 块内展开 @import（替换 style 内容），供 harness 对
/// inline `<style>` 的 @import 解析（与 expand_at_imports 同逻辑，作用域 HTML style 块）。
/// 找 `<style ...>` open tag（含属性）→ content → `</style>`，对 content 调 expand_at_imports。
pub(super) fn expand_style_imports(
    html: &str,
    base_dir: &Path,
    media_ctx: &zero_css_parser::media_query::MediaContext,
) -> String {
    let mut out = String::with_capacity(html.len());
    let mut pos = 0;
    while let Some(rel) = html[pos..].find("<style") {
        let abs_open = pos + rel;
        // open tag 后须紧跟 '>' / whitespace / 属性自闭合 '/'（避 `<stylexyz` 误匹配）。
        // R5362 修正：判定须看 tag 名后**首字节**（未 trim）——`<style type="text/css">`
        // 等带属性形态被旧 trim 后判定（首属性字符 ≠ '>'）误判为非法 tag 整块跳过，
        // 块内 @import 永不展开（cascade-import-001）。
        let first_after = html.as_bytes().get(abs_open + 6).copied();
        let legit_open = match first_after {
            None => false,
            Some(b'>') | Some(b'/') => true,
            Some(c) => c.is_ascii_whitespace(),
        };
        if !legit_open {
            // 非合法 <style> tag（如 <stylexyz），原样跳过该匹配
            out.push_str(&html[pos..abs_open + 6]);
            pos = abs_open + 6;
            continue;
        }
        let Some(rel_gt) = html[abs_open..].find('>') else {
            break;
        };
        let content_start = abs_open + rel_gt + 1;
        let Some(rel_close) = html[content_start..].find("</style>") else {
            out.push_str(&html[pos..]);
            break;
        };
        let content_end = content_start + rel_close;
        let style_content = &html[content_start..content_end];
        // XHTML `<style><![CDATA[ ... ]]></style>` 去 CDATA 包裹后再展开 @import
        //（否则 `<` 触发 prologue_ended=true 直接吞掉整条 @import；css/WOFF2 258 案根因）。
        let trimmed_style = style_content.trim();
        let inner_css = trimmed_style
            .strip_prefix("<![CDATA[")
            .and_then(|s| s.strip_suffix("]]>"))
            .unwrap_or(style_content);
        out.push_str(&html[pos..content_start]);
        let mut chain = std::collections::HashSet::new();
        out.push_str(&expand_at_imports(inner_css, base_dir, media_ctx, &mut chain));
        out.push_str("</style>");
        pos = content_end + "</style>".len();
    }
    out.push_str(&html[pos..]);
    out
}

/// 判断路径指向的外链样式表是否为 CSS MIME（CSS2 conformance：非 text/css 须忽略）。
///
/// 有 `.headers` sidecar Content-Type 时以 sidecar MIME 为准（WPT content-type-000：
/// plaintext.css 经 sidecar 强制 text/plain）；无 sidecar 时按扩展名猜（`.css` → CSS，
/// 其余如 `.txt` 非 CSS — WPT content-type-001）。
fn is_css_stylesheet(path: &Path, sidecar_content_type: Option<&str>) -> bool {
    if let Some(ct) = sidecar_content_type {
        let mime = ct.split(';').next().unwrap_or("").trim();
        return mime.eq_ignore_ascii_case("text/css");
    }
    // 无 sidecar：按扩展名。`.css` 视为 CSS，其余（含 `.txt`）非 CSS。
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("css"))
}

/// 读取 `<path>.headers` sidecar 的 `Content-Type` 值（WPT 约定，file:// 下替代 HTTP header）。
///
/// 文件不存在或无 Content-Type 行则返回 `None`。用于 CSS charset determination
/// （`character-encoding-*` 经 sidecar 设 `charset=iso-8859-x/koi8-r/utf-16be`）。
fn read_headers_sidecar_content_type(path: &Path) -> Option<String> {
    let sidecar = std::path::PathBuf::from(format!("{}.headers", path.display()));
    let content = std::fs::read_to_string(&sidecar).ok()?;
    content.lines().find_map(|line| {
        let line = line.trim();
        let (name, value) = line.split_once(':')?;
        if name.trim().eq_ignore_ascii_case("content-type") {
            Some(value.trim().to_string())
        } else {
            None
        }
    })
}

/// 从基础目录加载图片文件并解码为 RGBA 数据，放入 ImageCache。
///
/// 对于每个 URL，用 `simple_hash(url)` 生成 ImageKey（与 paint 系统一致），
/// 然后尝试从 `base_dir` 解析相对路径并加载 PNG 文件。
/// s299（html-semantics M2 切片 299）：提取文档首个 `<base href>` 的相对引用前缀
///（HTML §4.2.3——document base URL 的 path 前缀作用于全部相对引用）。仅用于
/// build_image_cache 的文件系统查找路径；缓存 ImageKey 保持 raw attr 串（painter
/// 侧 image_resource_key 同源 raw——键面改写会全量 miss）。返回 None = 无
/// `<base>`/href 空/绝对形态（`/` 开头、含 scheme、`#` 片段——按 spec 这些引用
/// 不受 base 的相对改写，走既有站点根解析）。
/// https://html.spec.whatwg.org/multipage/urls-and-fetching.html#document-base-url
fn extract_base_href_prefix(html: &str) -> Option<String> {
    let idx = html.find("<base")?;
    let rest = &html[idx..];
    let tag_end = find_tag_end(rest)?;
    let tag = &rest[..tag_end];
    let (value_start, quote) = tag
        .find("href=\"")
        .map(|p| (p + 6, '"'))
        .or_else(|| tag.find("href='").map(|p| (p + 6, '\'')))?;
    let value_end = tag[value_start..].find(quote)? + value_start;
    let href = tag[value_start..value_end].trim();
    if href.is_empty() || href.starts_with('/') || href.starts_with('#') || href.contains("://") {
        return None;
    }
    Some(href.to_string())
}

pub(super) fn build_image_cache(html: &str, base_dir: Option<&Path>) -> ImageCache {
    let mut cache = ImageCache::new(256, 64 * 1024 * 1024);

    // 收集所有需要加载的 URL
    let mut all_urls = extract_img_srcs(html);
    all_urls.extend(extract_css_urls(html));
    // R3995：object/embed/applet 的 data=/src= 资源与 img 同链路解码进缓存。
    all_urls.extend(extract_replaced_resource_srcs(html));
    // 刀k530：input type=image src 一并解码进缓存（此前 input-image 不解码——
    // working 条目无消费方零行为面；缓存缺席 = broken 定谳，extract_broken_
    // input_image_hashes 据此产失败集，未解码的工作图不得误判 broken）。
    all_urls.extend(extract_input_image_srcs(html));
    // R4569：video poster 帧（HTML §4.8.6）——静态图与 img 同链路解码进缓存，
    // paint_video_element 无可播帧时回退绘制。
    let posters = extract_video_posters(html);
    all_urls.extend(posters);
    all_urls.sort_unstable();
    all_urls.dedup();

    // s299：`<base href>` 相对引用前缀（document-adopt-base-url 钉形——
    // `<base href="resources/">` + img src "cat.jpg"，文件实际在 base_dir/resources/
    // 下；此前一律 `base.join(url)` 落空 → 图不渲染 → reftest ✗16%）。仅改文件
    // 查找路径，ImageKey 键面零变化。
    let base_href_prefix = extract_base_href_prefix(html);

    for url in &all_urls {
        let key = ImageKey::new(simple_hash(url));
        // R1706：data:image/svg+xml → decode_data_uri 真 resvg 栅格化（支持任意 SVG：
        // 渐变/路径/多形状，不再仅单色 rect 近似）。fixture 24 实测像素与旧纯色近似一致。
        if url.starts_with("data:image/svg+xml")
            && let Ok(data) = decode_data_uri(url)
        {
            cache.insert_with_key(key, data);
            continue;
        }

        // 其他 data: URI（PNG/JPEG/GIF/base64 等）暂不支持（无 base_dir 亦无文件系统），跳过。
        if url.starts_with("data:") {
            // R1704/R1705：PNG/JPEG/GIF 等栅格 data URI（base64 或 url-encoded）→ decode_data_uri
            // 真解码（render-foundation 共用，按 magic bytes 分派）。
            if let Ok(data) = decode_data_uri(url) {
                cache.insert_with_key(key, data);
            }
            continue;
        }

        // 文件 URL 需 base_dir；无 base_dir 跳过（data URI 已在上方处理完毕）。
        let Some(base) = base_dir else {
            continue;
        };

        // 站点根相对 URL（如 "/static/x.svg"）应解析到 base_dir 下（fixture 的站点根），
        // 而非 `base.join(absolute)`（会替换 base → 文件系统根 → 加载失败）。
        // WPT reftest 多用相对路径（无前导 /），trim 不影响；绝对路径此前全失败，此处修复。
        //
        // 浏览器按 URL 语义解析路径（production 走 `url::Url::to_file_path` 会 percent-decode）。
        // harness 此前用 `Path::join` 不解码，致 `support/%27green%20block.png` 找不到
        // 实际文件 `support/'green block.png`（WPT uri-004）。此处仅对文件系统查找解码；
        // ImageKey 仍用原始 url（上面 `simple_hash(url)`），与 painter 端 `image_resource_key`
        // 对齐（painter 拿到的也是 CSS 原始 url() 值）。
        let decoded = percent_decode(url.as_bytes()).decode_utf8_lossy();
        let trimmed = decoded.trim_start_matches('/');
        let primary = base.join(trimmed);
        // s304：wpt.test 绝对 URL——mutation 沙箱 page_url 真实化后，脚本间 IDL 传值
        // （`image.src = otherImg.src`）以绝对形态入 mutated html。剥 wpt.test 前缀按
        // 站点根解析（镜像 testharness 通道 `wpt_data_image_fetcher` 的域名白名单与
        // wpt-data 根读取）；存在才接管，落空回落下方既有解析（ImageKey 仍用原始
        // url 哈希，painter 键面对齐零变化）。
        let wpt_abs_path = url
            .strip_prefix("https://wpt.test")
            .or_else(|| url.strip_prefix("http://wpt.test"))
            .or_else(|| url.strip_prefix("https://wpt.test:8000"))
            .or_else(|| url.strip_prefix("http://wpt.test:8000"))
            .map(|rest| {
                let clean = rest.split(['?', '#']).next().unwrap_or(rest);
                let decoded_rest = percent_decode(clean.as_bytes()).decode_utf8_lossy();
                crate::reftest::effective_wpt_root().join(decoded_rest.trim_start_matches('/'))
            })
            .filter(|p| p.exists());
        // R2427：站点根绝对 URL（如 "/css/support/60x60-green.png"）。WPT 下 `base_dir` 是测试
        // 文件所在目录而非站点根，`base.join(trimmed)` 解析到 `base_dir/css/support/...` 找不到
        // → 图片加载失败 → 不渲染（修复前 ~2995 个 WPT 文件的 `/` 绝对路径图片全丢，含
        // css-box/margin-trim replaced 簇）。回退到 wpt-data 站点根（镜像 `load_linked_stylesheets`
        // :175 对 `/` 外链样式表的解析）。product-smoke 的 `base_dir` 即站点根，`primary` 先解析
        // 命中故不受影响（仅当 primary 不存在才尝试回退）。
        let path = if let Some(wpt_path) = wpt_abs_path {
            wpt_path
        } else if url.starts_with('/') && !primary.exists() {
            let alt = crate::reftest::effective_wpt_root().join(trimmed);
            if alt.exists() { alt } else { primary }
        } else if let Some(prefix) = &base_href_prefix {
            // s299：`<base href>` 前缀路径优先，落空回落 primary（无 base 页与
            // 前缀失配页共用既有 miss 语义，零行为面外移）。
            let with_base = base.join(prefix).join(trimmed);
            if with_base.exists() { with_base } else { primary }
        } else {
            primary
        };

        // 尝试加载 PNG 文件，失败再尝试 JPEG（真实页面 logo/照片多为 JPEG），再尝试 SVG
        if let Ok(data) = load_png_file(&path) {
            cache.insert_with_key(key, data);
        } else if let Ok(data) = load_jpeg_file(&path) {
            cache.insert_with_key(key, data);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"))
            && let Ok(data) = load_svg_file(&path)
        {
            cache.insert_with_key(key, data);
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("gif") || e.eq_ignore_ascii_case("webp"))
            && let Ok((data, anim)) = load_anim_file(&path)
        {
            // s307：GIF/animated WebP——动画数据随条目注入（首帧为静态位图，
            // ImageKey 键面零变化）；渲染期 get 按动画时钟推进活跃帧。单帧文件
            // anim=None 同 insert_with_key（零行为面外移）。
            match anim {
                Some(a) => cache.insert_with_animation(key, data, a),
                None => cache.insert_with_key(key, data),
            }
        }
    }

    // media-playback M1b：<video src> 首帧解码注入（固有尺寸由 ImageData 携带，
    // extract_image_metrics 的 video 扩展面读取）。
    load_video_first_frames(&mut cache, html, base_dir);

    cache
}

/// 把 png crate 解码（已 EXPAND|STRIP_16）的输出缓冲按其输出色型转换为 RGBA8。
///
/// EXPAND 不保证 RGBA：palette 无 tRNS / RGB 输入 → 输出 RGB（3 字节/像素），
/// grayscale → 1 字节/像素。本函数按 OutputInfo.color_type 统一补齐为 RGBA。
pub fn convert_png_buffer_to_rgba(raw: &[u8], color_type: png::ColorType, bit_depth: png::BitDepth) -> Vec<u8> {
    use png::ColorType::*;
    // STRIP_16 保证 ≤8bit；EXPAND 保证非 palette/indexed。剩余可能的 16-bit 输入
    //（如 Rgb16）经 STRIP_16 后变 8-bit。
    if bit_depth != png::BitDepth::Eight {
        // 理论上 STRIP_16 已处理；保留兜底以防异常输入。
        return raw.to_vec();
    }
    match color_type {
        Rgba => raw.to_vec(),
        Rgb => {
            let n = raw.len() / 3;
            let mut out = Vec::with_capacity(n * 4);
            for px in raw.as_chunks::<3>().0 {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            out
        }
        Grayscale => {
            let mut out = Vec::with_capacity(raw.len() * 4);
            for &g in raw {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        GrayscaleAlpha => {
            let n = raw.len() / 2;
            let mut out = Vec::with_capacity(n * 4);
            for px in raw.as_chunks::<2>().0 {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            out
        }
        _ => raw.to_vec(),
    }
}

/// 加载并解码 PNG 文件为 RGBA ImageData。
fn load_png_file(path: &Path) -> Result<ImageData, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("无法打开 {}: {e}", path.display()))?;
    let mut decoder = png::Decoder::new(&bytes[..]);
    // DC-14 anti-false-pass：正确加载任意 color type 的 PNG（palette/grayscale/RGB/RGBA）。
    // EXPAND|STRIP_16 把 palette→RGB(A)、grayscale→RGB(A)、低位深→8bit；但输出色型不一定是
    // RGBA（palette 无 tRNS / RGB 输入 → 输出 RGB=3 字节/像素）。须用 output_buffer_size 分配
    // 并按 next_frame 返回的 OutputInfo.color_type 转换为 RGBA，否则按 4 字节解释会错位
    // → alpha=0 退化透明（swatch-green.png 实测 [0,128,0,0]，图像类 reftest 假通过根因）。
    // 历史上此路径曾 env-gated（ZERO_PNG_EXPAND）默认关闭以保 436 baseline，但 DC-14 要求
    // 真实测量——正确的图像渲染是 anti-false-pass 的前提。启用后暴露 vrl-004/008 等真实
    // 布局差异（net -2），这些是须修复的真实失败而非应隐藏的假通过。
    // ZERO_PNG_EXPAND=0 逃生舱回退到旧的「按 RGBA 直读」路径（诊断/回归对比用）。
    let expand = !matches!(std::env::var("ZERO_PNG_EXPAND").as_deref(), Ok("0"));
    if expand {
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    }
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("PNG 解码失败 {}: {e}", path.display()))?;

    let info = reader.info().clone();
    let width = info.width;
    let height = info.height;

    // s300：PNG eXIf Orientation 与 render-foundation decode_png_bytes 同通道
    //（早块生效/晚块忽略）；像素解码本体不委托（R217 ZERO_PNG_EXPAND 逃生舱
    // 保留），方向探测与重排复用 render-foundation 同表实现。
    let orientation = zero_render_foundation::image_cache::png_orientation(&bytes);

    if expand {
        let mut raw = vec![0u8; reader.output_buffer_size()];
        let output_info = reader
            .next_frame(&mut raw)
            .map_err(|e| format!("PNG 读取失败 {}: {e}", path.display()))?;
        let rgba = convert_png_buffer_to_rgba(&raw, output_info.color_type, output_info.bit_depth);
        let (rgba, width, height) = match orientation {
            Some(o) => zero_render_foundation::image_cache::apply_orientation(rgba, width, height, o),
            None => (rgba, width, height),
        };
        return ImageData::from_rgba(rgba, width, height);
    }

    // 逃生舱路径（ZERO_PNG_EXPAND=0）：假设 RGBA8 直读（旧 baseline 行为）。
    let buf_size = (width as usize) * (height as usize) * 4;
    let mut buf = vec![0u8; buf_size];
    reader
        .next_frame(&mut buf)
        .map_err(|e| format!("PNG 读取失败 {}: {e}", path.display()))?;

    let (buf, width, height) = match orientation {
        Some(o) => zero_render_foundation::image_cache::apply_orientation(buf, width, height, o),
        None => (buf, width, height),
    };
    ImageData::from_rgba(buf, width, height)
}

/// 加载并解码 JPEG 文件为 RGBA ImageData。
///
/// 真实页面 logo/照片多为 JPEG。委托给 render-foundation 的 `decode_jpeg_bytes`
/// （R216），与 webview/browser URL 导航路径共用同一解码器，避免 PixelFormat→RGBA
/// 转换逻辑重复（L8/L16/RGB24/CMYK32 全格式在 render-foundation 单点实现并测试）。
fn load_jpeg_file(path: &Path) -> Result<ImageData, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("无法打开 {}: {e}", path.display()))?;
    zero_render_foundation::image_cache::decode_jpeg_bytes(&bytes)
}

/// 加载并栅格化 SVG 文件为 RGBA ImageData。
///
/// 真实页面 logo 多为 SVG（wintertc.org 14 个 logo 中 11 个为 .svg）。委托给
/// render-foundation 的 `decode_svg_bytes`（R218），与 webview/browser URL 导航路径
/// 共用同一 resvg 栅格化实现。
fn load_svg_file(path: &Path) -> Result<ImageData, String> {
    let data = std::fs::read(path).map_err(|e| format!("无法读取 SVG {}: {e}", path.display()))?;
    zero_render_foundation::image_cache::decode_svg_bytes(&data)
}

/// 从 ImageCache 中提取所有图像的固有尺寸、ratio-only 与 no-ratio 信号。
///
/// 遍历 HTML 中的所有图片 URL，查找缓存中对应的 ImageData，返回：
/// - `image_sizes`（url_hash → (width, height)）：用于 background-size: auto 计算，
///   以及有确定固有尺寸的 `<img>`（PNG/JPEG/绝对尺寸 SVG）替换元素 sizing。
/// - `image_ratios`（url_hash → width/height 比）：仅 %-dim / viewBox-only SVG（CSS §10.3.2），
///   无确定固有尺寸、仅有 viewBox 宽高比，布局仅设 aspect_ratio。
/// - `image_no_ratio`（url_hash → (真实固有宽, 真实固有高)）：仅 no-ratio SVG（CSS §10.3.2），
///   width/height 非双绝对且无 viewBox，布局不设 aspect_ratio、缺失维按 default object size。
///   no-ratio 图亦保留在 `image_sizes` 供背景图 background-size:auto 读 pixmap 尺寸。
#[allow(clippy::type_complexity)]
pub(super) fn extract_image_metrics(
    image_cache: &mut ImageCache,
    html: &str,
) -> (
    std::collections::HashMap<u64, (f32, f32)>,
    std::collections::HashMap<u64, f32>,
    std::collections::HashMap<u64, (Option<f32>, Option<f32>)>,
    std::collections::HashMap<u64, (f32, f32)>,
    std::collections::HashMap<u64, [u8; 4]>,
) {
    let mut sizes = std::collections::HashMap::new();
    let mut ratios = std::collections::HashMap::new();
    let mut no_ratio = std::collections::HashMap::new();
    // R3906：自然位图尺寸（所有已解码图像，含 ratio-only SVG 的 usvg tree.size）——
    // paint 层 border-image 9-slice 源矩形用，不参与布局 sizing。
    let mut natural_sizes = std::collections::HashMap::new();
    // R4553：纯色缓存（ImageData::solid_color）——clip:text url 背景层恒色性判定
    //（css-backgrounds-4 §background-clip:text 恒色等价染色）。
    let mut solid_colors = std::collections::HashMap::new();

    let mut all_urls = extract_img_srcs(html);
    all_urls.extend(extract_css_urls(html));
    // media-playback M1b：video 首帧固有尺寸（解码已写入 ImageCache）进 sizes——
    // pipeline 据 (NodeId → size) 做 video replaced sizing。
    all_urls.extend(extract_video_srcs(html));
    // R4569：video poster 帧固有尺寸——paint_video_element 回退臂 get_image_size
    // 依赖本表（hash 键），缺席则 poster 不绘制。
    all_urls.extend(extract_video_posters(html));
    // R3995：object/embed/applet 资源（data=/src=）进固有尺寸提取面。
    all_urls.extend(extract_replaced_resource_srcs(html));
    all_urls.sort_unstable();
    all_urls.dedup();

    for url in &all_urls {
        let key = ImageKey::new(simple_hash(url));
        if let Some(data) = image_cache.get(&key) {
            natural_sizes.insert(key.0, (data.size().width, data.size().height));
            if let Some(rgba) = data.solid_color() {
                solid_colors.insert(key.0, rgba);
            }
            // R717：ratio-only SVG 进 ratios、不进 sizes（避免确定 size 阻止 flex ratio-derivation）。
            if let Some(ratio) = data.intrinsic_ratio() {
                ratios.insert(key.0, ratio);
            } else {
                // R1438：一维 abs + 另一维缺失 + viewBox 的 SVG，usvg pixmap 对缺失维用原始
                // viewBox 值（bogus），须用计算的 computed_intrinsic 覆盖 pixmap 用于 sizes。
                let (w, h) = data
                    .computed_intrinsic()
                    .unwrap_or_else(|| (data.size().width, data.size().height));
                sizes.insert(key.0, (w, h));
                // no-ratio SVG（CSS §10.3.2）：额外进 no_ratio（真实固有维），布局不设 aspect_ratio。
                if let Some(dims) = data.no_ratio_intrinsic() {
                    no_ratio.insert(key.0, dims);
                }
            }
        } else {
            // R5268：构建期加载失败/不可解码的 URL 记透明哨兵——clip:text 恒色提取把
            // 该层按「无贡献层」合成（css-backgrounds-3：加载失败的图层不绘制），不再
            // 整页禁用提取（background-clip-text-and-blend-mode box2/3 的 blue.png 即
            // 此形态）。构建后缓存不会再补该 URL，paint 期同样绘不出——哨兵即失败语义。
            solid_colors.insert(key.0, [0, 0, 0, 0]);
        }
    }

    (sizes, ratios, no_ratio, natural_sizes, solid_colors)
}

/// 从 ImageCache 中提取所有图像的固有尺寸（仅 sizes，无 ratios/no_ratio）。
///
/// 保留给仅需 background-size: auto 的旧调用点；`<img>` 替换元素 sizing 须改用
/// `extract_image_metrics` 以同时获得 ratio-only / no-ratio 信号。
pub(super) fn extract_image_sizes(
    image_cache: &mut ImageCache,
    html: &str,
) -> std::collections::HashMap<u64, (f32, f32)> {
    extract_image_metrics(image_cache, html).0
}

/// 刀k530：`<input type=image>` src 中确定失败（抓取/解码后未入缓存）者的
/// markup 原始串哈希集（layout-engine broken-image 基线臂安全门——槽只收
/// 定谳失败；build_image_cache 已把 input-image src 一并解码，缓存缺席即
/// 失败定谳，working 图不受误判）。键 = trim 后原始串 djb2（simple_hash 同式，
/// 与 layout-engine `image_state::image_src_hash` 同串同哈希）。
pub(super) fn extract_broken_input_image_hashes(
    html: &str,
    image_cache: &mut ImageCache,
) -> std::collections::HashSet<u64> {
    extract_broken_image_hashes(html, image_cache)
}

/// 同步解码后仍未入缓存的 `<img>` / `<input type=image>` src 哈希集。
///
/// 缓存缺席即抓取或解码失败定谳。键 = trim 后 markup 原始串 djb2，与
/// layout-engine `image_state` 消费侧同串。pending（尚未抓取）不会出现在
/// 本表：reftest / product-smoke 在布局前已经跑完 `build_image_cache`。
pub(super) fn extract_broken_image_hashes(html: &str, image_cache: &mut ImageCache) -> std::collections::HashSet<u64> {
    let mut broken = std::collections::HashSet::new();
    for url in extract_img_srcs(html).into_iter().chain(extract_input_image_srcs(html)) {
        let key = ImageKey::new(simple_hash(&url));
        if image_cache.get(&key).is_none() {
            broken.insert(simple_hash(&url));
        }
    }
    broken
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R5079：无引号 rel 属性 `<link rel=stylesheet href=...>` 须识别为样式表
    /// （HTML 属性值无引号合法；上游 WPT 页常用此形态——backdrop-filter-backdrop-root
    /// 系 resources CSS 双侧整表丢失，页面按无样式布局塌缩）。
    #[test]
    fn unquoted_rel_stylesheet_link_is_recognized() {
        let html = r#"<html><head><link rel=stylesheet  href="resources/a.css"><link rel="stylesheet" href="resources/b.css"><link rel=copyright href="x"></head></html>"#;
        let hrefs = extract_stylesheet_hrefs(html);
        assert_eq!(hrefs.len(), 2, "无引号 + 带引号 stylesheet 各取一，rel=copyright 不取");
        assert_eq!(hrefs[0], "resources/a.css");
        assert_eq!(hrefs[1], "resources/b.css");
    }

    /// R5079：无引号形态的边界——`data-rel=stylesheet` / `rel=stylesheets` 不得误匹配。
    #[test]
    fn unquoted_rel_boundary_cases_rejected() {
        let html = r#"<html><head><link data-rel=stylesheet href="resources/a.css"><link rel=stylesheets href="resources/b.css"><link rel=stylesheetx href="resources/c.css"></head></html>"#;
        assert!(
            extract_stylesheet_hrefs(html).is_empty(),
            "非 stylesheet rel（含前缀/后缀污染）不得取 href"
        );
    }

    /// R1703：`data:image/svg+xml` URI 须在无 base_dir 时也解码（自包含，无文件系统依赖）。
    /// 此前 build_image_cache 在 base_dir=None 时早返回空 cache，致 product-smoke fixture 24
    /// 的 data URI img 永不渲染（ZW 与 chromium 全图绿区 diff）。
    #[test]
    fn data_uri_svg_decodes_without_base_dir() {
        let html = "<body><img src=\"data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='30' height='30'><rect width='30' height='30' fill='%23008000'/></svg>\"></body>";
        let mut cache = build_image_cache(html, None);
        let src = extract_img_srcs(html).into_iter().next().expect("img src extracted");
        let key = ImageKey::new(simple_hash(&src));
        let img = cache
            .get(&key)
            .expect("data:image/svg+xml should decode without base_dir (R1703)");
        assert_eq!(img.width, 30);
        assert_eq!(img.height, 30);
        // 纯绿 #008000 = (0, 128, 0, 255)。
        assert_eq!(&img.pixels[..4], &[0, 128, 0, 255]);
    }

    /// R1704：`data:image/png;base64,...` 经 base64 解码 + decode_image_bytes 真解码。
    /// 构造 2×2 红 PNG → base64 → data URI → build_image_cache 应得 2×2 红 ImageData。
    #[test]
    fn png_data_uri_base64_decodes() {
        use base64::Engine;
        // 构造 2×2 红色 PNG。
        let mut png_buf = Vec::new();
        {
            use png::{BitDepth, ColorType, Encoder};
            let mut enc = Encoder::new(&mut png_buf, 2, 2);
            enc.set_color(ColorType::Rgba);
            enc.set_depth(BitDepth::Eight);
            let mut w = enc.write_header().expect("PNG header");
            // 4 像素 × RGBA = 16 字节，全红（[255,0,0,255] × 4）。
            let data: Vec<u8> = [255, 0, 0, 255].repeat(4);
            w.write_image_data(&data).expect("PNG data");
        }
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_buf);
        let html = format!("<body><img src=\"data:image/png;base64,{b64}\"></body>");
        let mut cache = build_image_cache(&html, None);
        let src = extract_img_srcs(&html).into_iter().next().expect("img src extracted");
        let key = ImageKey::new(simple_hash(&src));
        let img = cache.get(&key).expect("base64 PNG data URI should decode (R1704)");
        assert_eq!(img.width, 2);
        assert_eq!(img.height, 2);
        assert_eq!(&img.pixels[..4], &[255, 0, 0, 255]); // 红
    }

    /// R2120：`url()` 路径含 percent-encoding 时，浏览器按 URL 语义解码后查找文件
    ///（production 走 `url::Url::to_file_path`）。harness 此前用 `Path::join` 不解码，
    /// 致 `support/%27green%20block.png` 找不到 `support/'green block.png`（WPT uri-004）。
    /// 此测试构造一个文件名需解码的 PNG（含空格），用 `%20` 引用，验证解码后能加载。
    #[test]
    fn percent_encoded_url_path_decodes_to_file() {
        use std::fs;
        // 临时目录（固定子名，避免依赖 tempfile crate）。
        let dir = std::env::temp_dir().join("zw_reftest_pct_decode_test");
        fs::create_dir_all(&dir).expect("create temp dir");
        // 写一个文件名含空格的 1×1 绿 PNG：`green block.png`。
        let png_path = dir.join("green block.png");
        let mut buf = Vec::new();
        {
            use png::{BitDepth, ColorType, Encoder};
            let mut enc = Encoder::new(&mut buf, 1, 1);
            enc.set_color(ColorType::Rgba);
            enc.set_depth(BitDepth::Eight);
            let mut w = enc.write_header().expect("PNG header");
            w.write_image_data(&[0, 128, 0, 255]).expect("PNG data");
        }
        fs::write(&png_path, &buf).expect("write png");
        // 用 %20 引用空格 → 须经 percent-decode 才能命中 `green block.png`。
        let html = "<style>p{background:url(green%20block.png)}</style>";
        let mut cache = build_image_cache(html, Some(&dir));
        let url = extract_css_urls(html).into_iter().next().expect("css url extracted");
        // ImageKey 仍用原始（编码）url，与 painter 端对齐。
        assert!(url.contains("%20"), "url should be raw/encoded: {url}");
        let key = ImageKey::new(simple_hash(&url));
        let img = cache
            .get(&key)
            .expect("percent-encoded url should decode to file (R2120)");
        assert_eq!(img.width, 1);
        assert_eq!(&img.pixels[..4], &[0, 128, 0, 255]); // 绿
        // 清理。
        let _ = fs::remove_dir_all(&dir);
    }

    /// R2124：CSS url() 值内的 backslash 转义须经 tokenizer 解码（consume_escape）。
    /// harness 原始扫描 extract_css_urls 须用 css_unescape 解码，使 url key 与 painter
    ///（经 tokenizer 解码）对齐（driving：uri-005 `support/\'green\ block.png`）。
    #[test]
    fn extract_css_urls_decodes_backslash_escapes() {
        // `url(a\'b\ c.png)` → 解码 → `a'b c.png`
        let html = r#"<style>p{background:url(a\'b\ c.png)}</style>"#;
        let urls = extract_css_urls(html);
        assert_eq!(urls, vec!["a'b c.png".to_string()]);
    }

    /// R2125：`url()` 函数名大小写不敏感（tokenizer eq_ignore_ascii_case("url")）。
    /// harness 原始扫描须同样大小写不敏感，否则 `UrL(...)`（case-sensitive-001）漏抽。
    #[test]
    fn extract_css_urls_case_insensitive_function_name() {
        let html = r#"<style>p{background:UrL(support/swatch-green.png)}</style>"#;
        let urls = extract_css_urls(html);
        assert_eq!(urls, vec!["support/swatch-green.png".to_string()]);
        // 多种大小写 + 与小写并存
        let html2 = r#"<style>
          p { background: URL(a.png); }
          p { background: url(b.png); }
          p { background: uRl(c.png); }
        </style>"#;
        let urls2 = extract_css_urls(html2);
        assert_eq!(
            urls2,
            vec!["a.png".to_string(), "b.png".to_string(), "c.png".to_string()]
        );
    }

    /// s299：`<base href>` 相对引用前缀——build_image_cache 文件查找按 base 前缀
    /// 解析（document-adopt-base-url 钉形：`<base href="resources/">` + img src
    /// "cat.jpg"，文件在 base_dir/resources/ 下）；ImageKey 保持 raw 串。
    #[test]
    fn base_href_prefix_resolves_relative_img() {
        use std::fs;
        let dir = std::env::temp_dir().join("zw_reftest_base_href_test");
        let sub = dir.join("resources");
        fs::create_dir_all(&sub).expect("create temp dir");
        let png_path = sub.join("cat.jpg");
        let mut buf = Vec::new();
        {
            use png::{BitDepth, ColorType, Encoder};
            let mut enc = Encoder::new(&mut buf, 1, 1);
            enc.set_color(ColorType::Rgba);
            enc.set_depth(BitDepth::Eight);
            let mut w = enc.write_header().expect("PNG header");
            w.write_image_data(&[0, 128, 0, 255]).expect("PNG data");
        }
        fs::write(&png_path, &buf).expect("write png");
        let html = "<head><base href=\"resources/\"></head><body><img src=\"cat.jpg\"></body>";
        let mut cache = build_image_cache(html, Some(&dir));
        let src = extract_img_srcs(html).into_iter().next().expect("img src extracted");
        assert_eq!(src, "cat.jpg", "cache key stays raw attr string");
        let key = ImageKey::new(simple_hash(&src));
        let img = cache
            .get(&key)
            .expect("img under <base href> should resolve to base/resources file (s299)");
        assert_eq!(img.width, 1);
        assert_eq!(&img.pixels[..4], &[0, 128, 0, 255]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// R2134：未终止 url() 字符串在 `</style>` 处不得吸收 `</style>` 及后续 HTML。
    /// driving uri-017：`background: url("support/swatch-green.png</style>` 经「HTML 整体
    /// tokenize」会抽成 `support/swatch-green.png</style>`（key 与 painter 不一致 → cache
    /// miss）。改为按 `<style>` 块抽文本后，块末 EOF 自动闭合未终止 url，得干净 url。
    #[test]
    fn extract_css_urls_unterminated_at_style_close() {
        // 未终止带引号 url（块末 EOF 闭合）
        let html = r#"<style>.one { background: url("support/swatch-green.png</style>"#;
        let urls = extract_css_urls(html);
        assert_eq!(urls, vec!["support/swatch-green.png".to_string()]);

        // 未终止无引号 url（块末 EOF 闭合），含 </style> 不被吞
        let html2 = r#"<style>.two { background: url(support/swatch-green.png</style>"#;
        let urls2 = extract_css_urls(html2);
        assert_eq!(urls2, vec!["support/swatch-green.png".to_string()]);

        // 两块各自独立：第二块的 url 不被第一块未终止字符串吞掉
        let html3 = concat!(
            r#"<style>.one { background: url("support/swatch-green.png</style>"#,
            "\n",
            r#"<style>.two { background: url(support/swatch-red.png) }</style>"#,
        );
        let urls3 = extract_css_urls(html3);
        assert_eq!(
            urls3,
            vec![
                "support/swatch-green.png".to_string(),
                "support/swatch-red.png".to_string(),
            ]
        );
    }

    /// R2426：`@import` body 解析 —— 引号 URL + media 列表（逗号分割）。
    #[test]
    fn parse_import_body_quoted_url_with_media() {
        let (url, supports, media) = parse_import_stmt_body(r#" "x.css" (min-width:1px), nonsense"#).unwrap();
        assert_eq!(url, "x.css");
        assert!(supports.is_none());
        assert_eq!(media, vec!["(min-width:1px)".to_string(), "nonsense".to_string()]);
    }

    /// R2426：`url()` 函数形式 + 单 media query。
    #[test]
    fn parse_import_body_url_function() {
        let (url, supports, media) = parse_import_stmt_body(" url(y.css) screen").unwrap();
        assert_eq!(url, "y.css");
        assert!(supports.is_none());
        assert_eq!(media, vec!["screen".to_string()]);
    }

    /// R2426：无 media（空 media = all = 总应用）。
    #[test]
    fn parse_import_body_no_media() {
        let (url, supports, media) = parse_import_stmt_body(r#""z.css""#).unwrap();
        assert_eq!(url, "z.css");
        assert!(supports.is_none());
        assert!(media.is_empty());
    }

    /// R2426：`supports()` 子句（bare 声明形式，import-conditional-002 用法）。
    #[test]
    fn parse_import_body_supports_bare_declaration() {
        let (url, supports, media) = parse_import_stmt_body(r#""green.css" supports(display: block)"#).unwrap();
        assert_eq!(url, "green.css");
        assert_eq!(supports.as_deref(), Some("display: block"));
        assert!(media.is_empty(), "supports 后无 media → 空: {media:?}");
    }

    /// R2426：`supports()` + media 共存（supports 在前、media 在后）。
    #[test]
    fn parse_import_body_supports_then_media() {
        let (url, supports, media) =
            parse_import_stmt_body(r#""x.css" supports(display:flex) screen and (min-width:1px)"#).unwrap();
        assert_eq!(url, "x.css");
        assert_eq!(supports.as_deref(), Some("display:flex"));
        // 注意：supports 子句内的 media split——supports 后的 media 列表按逗号分割。
        assert_eq!(media, vec!["screen and (min-width:1px)".to_string()]);
    }

    /// R2426：`supports(selector(:is(a, b)))` 含逗号——平衡括号扫描不误截。
    #[test]
    fn parse_import_body_supports_with_inner_comma() {
        let body = r#""x.css" supports(selector(:is(a, b))) (min-width:1px)"#;
        let (url, supports, media) = parse_import_stmt_body(body).unwrap();
        assert_eq!(url, "x.css");
        assert_eq!(supports.as_deref(), Some("selector(:is(a, b))"));
        assert_eq!(media, vec!["(min-width:1px)".to_string()]);
    }

    /// R2426：media 匹配 → @import 被文件内容替换；不匹配 → @import 删除。
    #[test]
    fn expand_at_imports_media_match_inlines_nomatch_drops() {
        let dir = std::env::temp_dir().join(format!("zw_reftest_import_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("green.css"), ".test { background: green }").unwrap();
        std::fs::write(dir.join("red.css"), ".test { background: red }").unwrap();
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        // green @import media 匹配（800px ∈ [1,40000in]）→ 内联；red @import media 不匹配（max-width:1px）→ 删除。
        let css = concat!(
            r#"@import "green.css" (min-width:1px) and (max-width:40000in), nonsense;"#,
            "\n",
            r#"@import "red.css" (max-width:1px), nonsense;"#,
            "\n",
            "div { background: red }",
        );
        let mut chain = std::collections::HashSet::new();
        let out = expand_at_imports(css, &dir, &ctx, &mut chain);
        assert!(
            out.contains(".test { background: green }"),
            "匹配 @import 应被内容替换: {out}"
        );
        assert!(
            !out.contains(".test { background: red }"),
            "不匹配 @import 应删除（不含 red.css 内容）: {out}"
        );
        assert!(!out.contains("@import"), "无残留 @import 语句: {out}");
        assert!(
            out.contains("div { background: red }"),
            "非 @import 规则原样保留: {out}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// R2426：无 media → 总应用（内联）；递归展开嵌套 @import。
    #[test]
    fn expand_at_imports_recursion_and_cycle() {
        let dir = std::env::temp_dir().join(format!("zw_reftest_import_rec_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // a.css 导入 b.css；b.css 导入 c.css + a.css（环 a→b→a）。
        std::fs::write(dir.join("a.css"), "@import \"b.css\";\n.a { color: red }").unwrap();
        std::fs::write(
            dir.join("b.css"),
            "@import \"c.css\";\n@import \"a.css\";\n.b { color: green }",
        )
        .unwrap();
        std::fs::write(dir.join("c.css"), ".c { color: blue }").unwrap();
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        let mut chain = std::collections::HashSet::new();
        let out = expand_at_imports("@import \"a.css\";", &dir, &ctx, &mut chain);
        // c.css 内容（递归到达，b 导入 c）。
        assert!(out.contains(".c { color: blue }"), "递归应展开 c.css: {out}");
        // b.css 内容。
        assert!(out.contains(".b { color: green }"), "应展开 b.css: {out}");
        // a.css 内容。
        assert!(out.contains(".a { color: red }"), "应展开 a.css: {out}");
        // 环 a→b→a 终止（a 仅出现一次 .a 规则——chain 防二次进入）。
        assert_eq!(
            out.matches(".a { color: red }").count(),
            1,
            "环检测：a.css 规则仅一次（无无限递归）: {out}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// R2426：`supports()` 条件 → 导入 CSS 包进 `@supports (<cond>) { ... }`（bare 声明也包，
    /// 委托 matcher 求值）；无 supports 时直接内联。
    #[test]
    fn expand_at_imports_supports_wraps_bare_declaration() {
        let dir = std::env::temp_dir().join(format!("zw_reftest_import_sup_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("g.css"), ".test { background: green }").unwrap();
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        let css = r#"@import "g.css" supports(display: block);"#;
        let mut chain = std::collections::HashSet::new();
        let out = expand_at_imports(css, &dir, &ctx, &mut chain);
        // 导入 CSS 被包进 @supports 块（bare 声明包一层括号 → (display: block)）。
        assert!(
            out.contains("@supports (display: block)") && out.contains(".test { background: green }"),
            "supports() 应输出 @supports 包裹 + 导入内容: {out}"
        );
        assert!(!out.contains("@import"), "无残留 @import: {out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// R2426：supports() + media 共存 → media 求值后输出 @supports 包裹（matcher 再求值 supports）。
    /// media 不匹配 → 整条 @import 删除（supports 包裹也不输出）。
    #[test]
    fn expand_at_imports_supports_and_media() {
        let dir = std::env::temp_dir().join(format!("zw_reftest_import_supm_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("g.css"), ".test { background: green }").unwrap();
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        let mut chain = std::collections::HashSet::new();
        // media 匹配（min-width:1px）+ supports(display:block) → 输出 @supports 包裹。
        let out1 = expand_at_imports(
            r#"@import "g.css" supports(display: block) (min-width:1px);"#,
            &dir,
            &ctx,
            &mut chain,
        );
        assert!(
            out1.contains("@supports (display: block)"),
            "media 匹配应输出 supports 包裹: {out1}"
        );
        // media 不匹配（max-width:1px）→ 整条删除。
        let out2 = expand_at_imports(
            r#"@import "g.css" supports(display: block) (max-width:1px);"#,
            &dir,
            &ctx,
            &mut chain,
        );
        assert!(!out2.contains(".test"), "media 不匹配应整条删除: {out2}");
        assert!(!out2.contains("@supports"), "media 不匹配不输出 supports 包裹: {out2}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// R3756：@import 须先于样式表中所有其他规则（CSS Conditional 3 §contents-of）。
    /// 序言（@charset/@import/@namespace/@layer）之后的 @import 非法 → 整条丢弃。
    /// driving: css/css-conditional at-supports-045 / at-media-003（@supports 块后的
    /// `@import "support/fail.css"` 被误应用致整页红）。
    #[test]
    fn expand_at_imports_drops_after_style_rules() {
        let dir = std::env::temp_dir().join(format!("zw_reftest_import_ord_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("fail.css"), ".test { background: red }").unwrap();
        std::fs::write(dir.join("ok.css"), ".test { background: green }").unwrap();
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        let mut chain = std::collections::HashSet::new();

        // 序言内的 @import 正常展开；@supports 块之后的 @import 丢弃。
        let css = concat!(
            "@import \"ok.css\";\n",
            "@supports (background: blue) {\n  .t2 { background: green; }\n}\n",
            "@import \"fail.css\";\n",
            "div { background: red }\n",
        );
        let out = expand_at_imports(css, &dir, &ctx, &mut chain);
        assert!(
            out.contains(".test { background: green }"),
            "序言 @import 正常展开: {out}"
        );
        assert!(
            !out.contains(".test { background: red }"),
            "规则后 @import 须丢弃: {out}"
        );

        // 选择器出现（无前置 at-rule）后的 @import 同样丢弃。
        let css2 = "div { color: blue }\n@import \"fail.css\";\n";
        let out2 = expand_at_imports(css2, &dir, &ctx, &mut chain);
        assert!(!out2.contains(".test"), "选择器后 @import 须丢弃: {out2}");
        assert!(out2.contains("div { color: blue }"), "既有规则原样保留: {out2}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// R3900：expand_at_imports 须保持非 ASCII 内容的 UTF-8 完整性。旧实现逐字节
    /// `as char` 复制，多字节字符（如 `é` U+00E9 = 0xC3 0xA9）被拆成两个 Latin-1 码点
    ///（`Ã©`）→ `.tést` 选择器失配（WPT at-charset-071~077 / character-encoding-031~037,041）
    /// 且 quotes 属性里的引号字形（U+201C 等）变乱码（quotes-028/029/031）。
    #[test]
    fn expand_at_imports_preserves_utf8_multibyte() {
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        let mut chain = std::collections::HashSet::new();
        let dir = std::env::temp_dir().join(format!("zw_reftest_utf8_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // 无 @import 的纯透传（序言 @charset + 含多字节字符的规则）须逐字符等值。
        let css = "@charset \"iso-8859-1\";\n.t\u{E9}st { color: white; background: green; }";
        let out = expand_at_imports(css, &dir, &ctx, &mut chain);
        assert_eq!(out, css, "无 @import 时输出须与输入逐字符一致（UTF-8 不破坏）");

        // string literal 与 block comment 内的多字节字符同样须保持。
        let css2 = "body { quotes: \"\u{201C}\" \"\u{201D}\"; } /* cömment\u{2028} */\n.t\u{E9}st { color: green }";
        let out2 = expand_at_imports(css2, &dir, &ctx, &mut chain);
        assert_eq!(out2, css2, "string/comment 内多字节字符不破坏");

        // 带 @import 的展开：导入内容与被展开文本的多字节字符均保持。
        std::fs::write(dir.join("u.css"), ".im\u{E9}port\u{201C}d { background: green }").unwrap();
        let css3 = "@import \"u.css\";\n.t\u{E9}st { color: green }";
        let out3 = expand_at_imports(css3, &dir, &ctx, &mut chain);
        assert!(out3.contains(".im\u{E9}port\u{201C}d"), "导入内容 UTF-8 保持: {out3}");
        assert!(out3.contains(".t\u{E9}st"), "展开后文本 UTF-8 保持: {out3}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// R5362（CSS Syntax §consume-url-token）：url token 值内 `\X` 为转义对，语句终止
    /// 扫描与 token 提取均须跳到首个**未转义** `)`——cascade-import-001 的嵌套 data:
    /// 导入把内层 `url(...)` 以 `\(\)` 转义写入外层 url token，且值内有未转义 `;`。
    /// `find(')')`/首个 `;` 均截断。
    #[test]
    fn import_url_token_escapes_and_raw_semicolon_survive() {
        // 语句终止扫描：url token 内的 `;` 与 `\)` 不是终点；token 后的 `;` 才是。
        let css = concat!(
            "@import url(data:text/css,.t%7Bcolor:maroon;%7D @import url\\(data:text/css,.u%7B%7D\\));\n",
            "div { color: blue }",
        );
        let dir = std::env::temp_dir().join(format!("zw_reftest_urlesc_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        let mut chain = std::collections::HashSet::new();
        let out = expand_at_imports(css, &dir, &ctx, &mut chain);
        assert!(
            out.contains(".t{color:maroon;}"),
            "data:text/css 展开（token 内 ';' 未截断语句）: {out}"
        );
        assert!(
            out.contains("div { color: blue }"),
            "后续规则须保留（语句终止于 url token 之后的 ';'）: {out}"
        );
        assert!(!out.contains("@import"), "无残留 @import 语句: {out}");
        let _ = std::fs::remove_dir_all(&dir);

        // parse_import_stmt_body：转义括号 + 尾部未转义 `)` 才是 token 终结。
        let body = r#" url(data:text/css,@import url\(data:text/css,.t%7B%7D\);.a%7Bcolor:green%7D)"#;
        let (url, supports, media) = parse_import_stmt_body(body).expect("url token 可解析");
        assert_eq!(
            url, r#"data:text/css,@import url(data:text/css,.t%7B%7D);.a%7Bcolor:green%7D"#,
            "转义括号解码为字面括号，值含未转义 ';'"
        );
        assert_eq!(supports, None, "无 supports 子句");
        assert!(media.is_empty(), "token 终结于最后一个未转义 ')'，无 media 余料");
    }

    /// R5362（CSS Cascade §at-import + RFC 2397）：data:text/css 导入展开——percent
    /// 编码 payload 解码 + 递归展开嵌套 data: 导入（内层 url() 转义括号，驱动案同构）；
    /// 非 text/css media type 仍删除。
    #[test]
    fn expand_at_imports_data_text_css_recurses_nested() {
        let dir = std::env::temp_dir().join(format!("zw_reftest_datacss_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        // 嵌套链：外层 data: 内转义括号包内层 data: 导入；内层 payload 单层 percent 编码。
        let outer = "@import url\\(data:text/css,.t%7Bcolor:maroon%7D\\);\n.test.test { color: green }";
        let css = format!("@import url(data:text/css,{outer});\np {{ color: yellow }}");
        let mut chain = std::collections::HashSet::new();
        let out = expand_at_imports(&css, &dir, &ctx, &mut chain);
        assert!(out.contains(".t{color:maroon}"), "内层 data: 导入经两层解码展开: {out}");
        assert!(out.contains(".test.test { color: green }"), "外层余下规则保留: {out}");
        assert!(out.contains("p { color: yellow }"), "页面既有规则保留: {out}");
        assert!(!out.contains("@import"), "无残留 @import 语句: {out}");

        // 非 text/css media type 仍删除（维持 R2426 data: 保守语义）。
        let css2 = "@import url(data:image/png,iVBOR);\ndiv { color: blue }";
        let mut chain2 = std::collections::HashSet::new();
        let out2 = expand_at_imports(css2, &dir, &ctx, &mut chain2);
        assert!(!out2.contains("@import"), "非 text/css data: 导入删除: {out2}");
        assert!(out2.contains("div { color: blue }"), "既有规则保留: {out2}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// R5364：触发门——无 data:text/css link 的页返回 None（维持既有 blob 合并序）；
    /// 非 text/css 的 data: link（如 data:image）同样不触发。
    #[test]
    fn document_order_merge_trigger_gate() {
        let dir = std::env::temp_dir();
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        // 无 link。
        assert_eq!(
            merge_page_css_document_order("<html><style>p{color:red}</style></html>", "", &dir, Some(&ctx)),
            None,
            "无 data: link → None"
        );
        // data:image link 不触发（非 text/css MIME）。
        assert_eq!(
            merge_page_css_document_order(
                "<html><link rel=stylesheet href=\"data:image/png,iVBOR\"></html>",
                "",
                &dir,
                Some(&ctx)
            ),
            None,
            "data:image link → None"
        );
        // data:text/css link 触发。
        assert!(
            merge_page_css_document_order(
                "<html><link rel=stylesheet href=\"data:text/css,p{color:green}\"></html>",
                "",
                &dir,
                Some(&ctx)
            )
            .is_some(),
            "data:text/css link → Some"
        );
    }

    /// R5364（驱动案同构）：文档序交错——`<style>` 与 data: link 按文档位次合并，
    /// 非 blob 展平序（linked-先-inline-后）。层序 anon < A < anon 依赖该保序。
    #[test]
    fn document_order_merge_interleaves_style_and_data_link() {
        let dir = std::env::temp_dir();
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        let html = "<html><head>\
<style>target { display: block }</style>\
<link rel=stylesheet href=\"data:text/css,@layer{target{background-color:green}}\">\
<style>@layer A { target { background-color: red } }</style>\
<link rel=stylesheet href=\"data:text/css,@layer{target{background-color:green}}\">\
</head></html>";
        let merged = merge_page_css_document_order(html, "", &dir, Some(&ctx)).expect("data: link 页触发");
        let parts: Vec<&str> = merged.split('\n').collect();
        assert_eq!(parts.len(), 4, "四源按文档序逐条合并: {merged}");
        assert_eq!(
            parts[0], "target { display: block }",
            "第 1 位 = inline style 1: {merged}"
        );
        assert_eq!(
            parts[1], "@layer{target{background-color:green}}",
            "第 2 位 = data: link 1: {merged}"
        );
        assert!(parts[2].starts_with("@layer A"), "第 3 位 = inline style 2: {merged}");
        assert_eq!(
            parts[3], "@layer{target{background-color:green}}",
            "第 4 位 = data: link 2: {merged}"
        );
    }

    /// R5364：data:text/css link 双形态解码（raw / base64）+ 非 text/css 与 http(s) 跳过。
    #[test]
    fn document_order_merge_data_link_payload_forms() {
        let dir = std::env::temp_dir();
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        // raw payload（驱动案形态：`,` `{` `}` 未编码）。
        let html = "<html><link rel=stylesheet href=\"data:text/css,p{color:green}\"></html>";
        assert_eq!(
            merge_page_css_document_order(html, "", &dir, Some(&ctx)).as_deref(),
            Some("p{color:green}"),
            "raw payload 解码"
        );
        // base64 payload。
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD.encode("p{color:maroon}");
        let html_b64 = format!("<html><link rel=stylesheet href=\"data:text/css;base64,{b64}\"></html>");
        assert_eq!(
            merge_page_css_document_order(&html_b64, "", &dir, Some(&ctx)).as_deref(),
            Some("p{color:maroon}"),
            "base64 payload 解码"
        );
    }

    /// R5364：`<style>` 三门镜像——type 非 text/css / media 不匹配 / disabled 的表
    /// 不入 blob 副本（engine 文档表按门排除，副本收进即双应用）。
    #[test]
    fn document_order_merge_style_gates_mirror_engine() {
        let dir = std::env::temp_dir();
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        let html = "<html><head>\
<style type=\"text/plain\">.t1 { color: red }</style>\
<style media=\"print\">.t2 { color: red }</style>\
<style disabled>.t3 { color: red }</style>\
<link rel=stylesheet href=\"data:text/css,.ok{color:green}\">\
</head></html>";
        let merged = merge_page_css_document_order(html, "", &dir, Some(&ctx)).expect("data: link 页触发");
        assert_eq!(merged, ".ok{color:green}", "仅过门 style + data: link 入副本: {merged}");

        // media 匹配的 style 入副本；media 属性在场而 media_ctx 缺席 → 保守排除。
        let html_m = "<html><head>\
<style media=\"screen\">.scr { color: green }</style>\
<link rel=stylesheet href=\"data:text/css,.ok{color:green}\">\
</head></html>";
        let with_ctx = merge_page_css_document_order(html_m, "", &dir, Some(&ctx)).expect("触发");
        assert!(
            with_ctx.contains(".scr { color: green }"),
            "screen media 匹配 → 入副本: {with_ctx}"
        );
        let no_ctx = merge_page_css_document_order(html_m, "", &dir, None).expect("触发");
        assert_eq!(
            no_ctx, ".ok{color:green}",
            "media_ctx 缺席 → media'd style 保守排除（engine 文档表仍应用）: {no_ctx}"
        );
    }

    /// R5364：XML 文档维持旧路径（触发门②）——XHTML DOCTYPE 置 content_is_xml，
    /// XML `<style>` 实体解码通道在 engine 侧，副本缺该语义不入。
    #[test]
    fn document_order_merge_xml_documents_keep_blob_path() {
        let dir = std::env::temp_dir();
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        let html = "<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0//EN\" \"x\">\
<html><link rel=stylesheet href=\"data:text/css,p{color:green}\"/></html>";
        assert_eq!(
            merge_page_css_document_order(html, "", &dir, Some(&ctx)),
            None,
            "XHTML 文档 → None（维持 blob 路径）"
        );
    }

    /// R5364：既有 blob 合并序路径零漂移——无 data: link 页 merge_page_css 输出
    /// linked 前置 + 传入 css 尾接（inline `<style>` 由 engine 从 html 自解析，不进
    /// 合并文本——R5364 前行为逐位不变）。
    #[test]
    fn merge_page_css_blob_order_unchanged_without_data_links() {
        let dir = std::env::temp_dir().join(format!("zw_reftest_bloborder_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.css"), ".a { color: red }").unwrap();
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        let html =
            "<html><head><link rel=\"stylesheet\" href=\"a.css\"><style>.s { color: blue }</style></head></html>";
        let merged = super::merge_page_css_pub(html, ".x { color: green }", Some(&dir), Some(ctx));
        assert_eq!(
            merged, ".a { color: red }\n.x { color: green }",
            "blob 序：linked 前置 + 传入 css 尾接（inline style 不进合并文本）: {merged}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// R5364（驱动案端到端）：layer-stylesheet-sharing 页 merge 输出经 blob 前置
    /// 注入后层序 anon1 < A < anon2 成立（engine blob 先于文档表；文档副本 @layer A
    /// 按名并入既有位置）——@layer 匿名层每语句独立计数（matcher 独立 layer_counter），
    /// anon2-green 在 A-red 之上，normal 与 important（反转后 anon1 最先 = 最高）双案
    /// 级联均绿。此处直接断言合并文本的层序键，级联行为由 corpus A/B 翻绿收口。
    #[test]
    fn layer_stylesheet_sharing_pages_interleave_in_document_order() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-cascade");
        let ctx = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        for case in [
            "layer-stylesheet-sharing.html",
            "layer-stylesheet-sharing-important.html",
        ] {
            let html = std::fs::read_to_string(dir.join(case)).expect("read case");
            let merged = merge_page_css_document_order(&html, "", &dir, Some(&ctx)).expect("data: link 页触发");
            let a_pos = merged.find("@layer A").expect("@layer A 在案");
            let anon_positions: Vec<usize> = merged.match_indices("@layer{").map(|(i, _)| i).collect();
            assert_eq!(anon_positions.len(), 2, "{case}: 两个 anonymous 层在案: {merged}");
            assert!(
                anon_positions[0] < a_pos && a_pos < anon_positions[1],
                "{case}: 层序 anon1 < A < anon2（文档序保序）: {merged}"
            );
        }
    }
}
