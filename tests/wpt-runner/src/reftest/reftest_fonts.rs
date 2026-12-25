//! Reftest 字体加载 —— 构造加载了系统字体、CJK 回退与 `@font-face` 自定义字体的 FontLoader。
//!
//! reftest 截图的可信度依赖字体栈与真实浏览器一致：系统 sans（DejaVu/Liberation）+
//! CJK 回退（Noto Sans CJK）+ WPT 标准 Ahem 字体 + 文档声明的 `@font-face`。

use std::path::{Path, PathBuf};

use zero_render_foundation::font::loader::FontLoader;

/// 创建加载了系统字体和 Ahem 测试字体的 FontLoader。
///
/// 加载顺序：
/// 1. 系统字体（DejaVu/Liberation 系列）
/// 2. Ahem 测试字体（WPT 标准测试字体，每个字符渲染为实心方块）
///
/// base 字体集解析昂贵（19MB CJK ttc `from_bytes` ~0.5s/次）；reftest 单测
/// 每测试调用一次，测试进程内用 OnceLock 只解析一次，之后 `duplicate()` 复用
/// （字体数据 Arc 共享，见 FontLoader::duplicate 注释）。
pub(crate) fn create_font_loader() -> FontLoader {
    static CACHED: std::sync::OnceLock<FontLoader> = std::sync::OnceLock::new();
    CACHED.get_or_init(build_base_font_loader).duplicate()
}

/// 构建 base 字体集（系统 + CJK 回退 + Ahem）。
fn build_base_font_loader() -> FontLoader {
    let mut loader = FontLoader::new();
    let mut fallback_ids: Vec<u32> = Vec::new();
    let windows_fonts = std::env::var_os("WINDIR").map(|root| PathBuf::from(root).join("Fonts"));

    // R1259：先加载 Liberation Serif 作为 FontId(0)（initial font-family 的解析目标）。
    // 原因：chromium 的 initial font-family 为 "Times New Roman"，经 fontconfig 在本环境
    // 解析为 Liberation Serif（fc-match "Times New Roman" → LiberationSerif-Regular.ttf，
    // Times-metric-compatible serif，细字干）。ZeroWeb 旧版 FontId(0)=DejaVuSans（sans 宽字干），
    // 致无显式 font-family 的描述性文本（WPT reftest 的 <p> 指示文本）用 DejaVuSans 渲染，
    // 而 chromium 用 Liberation Serif，产生纯字体匹配差异（R1257 证 float-width cluster 的
    // 4.85% diff 全在此 <p> 文本，非布局 bug）。R1257 试 NotoSansCJK（sans，错方向）net -1pp；
    // Liberation Serif（serif，CHR 真实默认）是正确匹配。Ahem 测试元素显式 font-family:Ahem
    // 不受影响；sans-serif/serif 显式声明经 build_font_resolver 仍各自映射，不受影响。
    let mut primary_serif_paths = vec![
        PathBuf::from("/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf"),
        PathBuf::from("/System/Library/Fonts/Supplemental/Times New Roman.ttf"),
    ];
    if let Some(fonts) = windows_fonts.as_ref() {
        primary_serif_paths.push(fonts.join("times.ttf"));
    }
    for path in &primary_serif_paths {
        if let Ok(data) = std::fs::read(path) {
            let _ = loader.load_font(&data);
            break;
        }
    }

    // 系统字体路径（Linux / macOS）作回退
    let mut system_font_paths = vec![
        PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"),
        PathBuf::from("/usr/share/fonts/TTF/DejaVuSans.ttf"),
        PathBuf::from("/usr/share/fonts/dejavu/DejaVuSans.ttf"),
        PathBuf::from("/System/Library/Fonts/Supplemental/Arial.ttf"),
        PathBuf::from("/System/Library/Fonts/Supplemental/Arial Bold.ttf"),
    ];
    if let Some(fonts) = windows_fonts.as_ref() {
        system_font_paths.push(fonts.join("arial.ttf"));
        system_font_paths.push(fonts.join("arialbd.ttf"));
        system_font_paths.push(fonts.join("consola.ttf"));
    }

    for path in &system_font_paths {
        if let Ok(data) = std::fs::read(path)
            && let Ok(id) = loader.load_font(&data)
            && fallback_ids.is_empty()
        {
            // 第一个成功加载的系统字体（DejaVuSans）加入回退链，供主字体缺字形时回退
            fallback_ids.push(id);
        }
    }

    // R3993：加载系统 Bold face（与 Regular 同 nameID1 族名注册）——family_map 同族第二
    // face 使 build_font_resolver 推导 "sans-serif:700" / "serif:700"（CSS font-weight:bold
    // 的 face 选择）。此前 loader 只载 Regular：bold 请求全部落到 regular face（`<b>` /
    // font-weight:bold / .run-in{font-weight:bold} 均不渲染，R3992 run-in 残簇同幅度 fail
    // 的字重差即此）。仅 Linux 路径（macOS/Windows 的 bold 已在各自清单/测试覆盖）。
    for path in [
        PathBuf::from("/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/liberation/LiberationSerif-Bold.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"),
    ] {
        if let Ok(data) = std::fs::read(&path) {
            let _ = loader.load_font(&data);
        }
    }

    // Chrome/Linux 把 morning 首页栈首族 "Segoe UI" 替换成 Noto Sans。harness 原先不载
    // 该 face，first available font 会落到 Helvetica/Arial → Liberation Sans，行盒偏矮。
    for path in [
        PathBuf::from("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf"),
        PathBuf::from("/usr/share/fonts/opentype/noto/NotoSans-Regular.ttf"),
    ] {
        if let Ok(data) = std::fs::read(&path) {
            let _ = loader.load_font(&data);
            break;
        }
    }
    for path in [
        PathBuf::from("/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf"),
        PathBuf::from("/usr/share/fonts/opentype/noto/NotoSans-Bold.ttf"),
    ] {
        if let Ok(data) = std::fs::read(&path) {
            let _ = loader.load_font(&data);
            break;
        }
    }
    loader.register_unavailable_family_substitutes();

    // 加载 CJK 字体（Noto Sans CJK）并加入回退链——主字体缺 CJK 字形时回退到此，
    // 使中文/日文/韩文字符可渲染（DC-13 welcome.html 等含 CJK 文本的真实页面）。
    let cjk_font_dir = std::env::var_os("ZW_CJK_FONT_DIR").map(PathBuf::from);
    let mut cjk_font_paths = std::env::var_os("ZW_CJK_FONT_PATH")
        .map(PathBuf::from)
        .into_iter()
        .collect::<Vec<_>>();
    if let Some(directory) = cjk_font_dir.as_ref() {
        cjk_font_paths.insert(0, directory.join("NotoSansCJK-Regular.ttc"));
    }
    cjk_font_paths.extend([
        PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
        PathBuf::from("/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc"),
        PathBuf::from("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc"),
        // 与 render-foundation `platform_fallback_font_paths` 对齐：本机常见只有
        // NotoSansSC / 文泉驿，没有 NotoSansCJK 时 harness 不能把中文画成缺字。
        PathBuf::from("/usr/share/fonts/truetype/noto/NotoSansSC-Regular.otf"),
        PathBuf::from("/usr/share/fonts/truetype/wqy/wqy-microhei.ttc"),
        PathBuf::from("/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"),
        PathBuf::from("/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf"),
        PathBuf::from("/System/Library/Fonts/Hiragino Sans GB.ttc"),
    ]);
    let cjk_face_index = std::env::var("ZW_CJK_FACE_INDEX")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    if let Some(fonts) = windows_fonts.as_ref() {
        cjk_font_paths.push(fonts.join("msyh.ttc"));
        cjk_font_paths.push(fonts.join("simhei.ttf"));
    }
    for path in &cjk_font_paths {
        if let Ok(data) = std::fs::read(path) {
            // NotoSansCJK 集合的 SC face 由 ZW_CJK_FACE_INDEX 选择（生产默认 2）。
            // 文泉驿 / 冬青 / Droid 不是同一集合，固定 face 0，避免 face index 2 加载失败。
            let face_index = if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name == "NotoSansCJK-Regular.ttc")
                || std::env::var_os("ZW_CJK_FONT_PATH").as_deref() == Some(path.as_os_str())
            {
                cjk_face_index
            } else {
                0
            };
            if let Ok(id) = loader.load_font_at_index(&data, face_index) {
                fallback_ids.push(id);
            }
            // R4373：monospace 通用族 face——NotoSansCJK-Regular.ttc face 7 =
            // "Noto Sans Mono CJK SC"（fc-match monospace 别名真身，ch = 0.5em；
            // chromium fixed 字体 = fontconfig monospace）。旧 mono 解析落 DejaVu
            // Sans Mono（0.602em）致 monospace 文本比 chromium 宽 ~20%
            //（ws-break-spaces-applies-to-001 实测 4ch 盒 76px vs chromium 63px）。
            // face 7 存在性随字体配置而异：失败静默跳过，mono_names 兜底照旧。
            if path.extension().and_then(|e| e.to_str()) == Some("ttc") {
                let _ = loader.load_font_at_index(&data, 7);
            }
            if let Some(directory) = cjk_font_dir.as_ref() {
                let bold = directory.join("NotoSansCJK-Bold.ttc");
                if let Ok(data) = std::fs::read(bold) {
                    let _ = loader.load_font_at_index(&data, cjk_face_index);
                }
            }
            break;
        }
    }

    // 加载 Ahem 测试字体（WPT reftest 标准字体）
    let ahem_path = "tests/wpt-runner/fonts/Ahem.ttf";
    if let Ok(data) = std::fs::read(ahem_path) {
        let _ = loader.load_font(&data);
    }

    if !fallback_ids.is_empty() {
        loader.set_fallback_chain(fallback_ids);
    }

    loader
}

/// 判断已加载字体链能否为 `ch` 提供非 `.notdef` 字形。
///
/// product-smoke 用它拦住「结构检查通过、中文却整页缺字」的假绿。
pub(crate) fn loader_covers_char(loader: &FontLoader, ch: char) -> bool {
    let chain = loader.fallback_chain();
    if chain.is_empty() {
        return false;
    }
    loader
        .shape_text_cached_with_font_ids(
            chain,
            &ch.to_string(),
            16.0,
            zero_render_foundation::font::TextDirection::LeftToRight,
            &[],
        )
        .is_some_and(|glyphs| glyphs.iter().any(|glyph| glyph.glyph_id != 0))
}

/// 页面文本里第一个需要 CJK 字体的字符。没有这类字符时返回 `None`。
pub(crate) fn first_cjk_char(text: &str) -> Option<char> {
    text.chars().find(|ch| {
        matches!(
            *ch,
            '\u{2E80}'..='\u{2EFF}'
                | '\u{2F00}'..='\u{2FDF}'
                | '\u{3040}'..='\u{30FF}'
                | '\u{3100}'..='\u{312F}'
                | '\u{31A0}'..='\u{31BF}'
                | '\u{3400}'..='\u{4DBF}'
                | '\u{4E00}'..='\u{9FFF}'
                | '\u{AC00}'..='\u{D7AF}'
                | '\u{F900}'..='\u{FAFF}'
                | '\u{FF66}'..='\u{FF9D}'
        )
    })
}

/// CHMETRIC：从同源 FontLoader 派生 style-system 进程级度量映射
///（`set_process_font_metric_map` 消费形）——字段换算与 pipeline
/// `set_font_metric_map` 的 FontFamilyMetrics→FontRelativeMetrics 换算一致
///（f32 比率 → f64，五字段全量）。style 与 layout 同 loader 派生
///（metrics 单一 owner，zeroweb-guidelines #3）。
pub(crate) fn build_style_metric_map() -> std::collections::HashMap<String, zero_style_system::FontRelativeMetrics> {
    create_font_loader()
        .build_line_metric_map()
        .into_iter()
        .map(|(family, m)| {
            (
                family,
                zero_style_system::FontRelativeMetrics {
                    ex_height: f64::from(m.ex_height),
                    cap_height: f64::from(m.cap_height),
                    ch_width: f64::from(m.ch_width),
                    ic_width: f64::from(m.ic_width),
                    ic_height: f64::from(m.ic_height),
                    size_adjust: f64::from(m.size_adjust),
                },
            )
        })
        .collect()
}

#[cfg(all(test, target_os = "windows"))]
mod windows_tests {
    use super::*;

    #[test]
    fn default_loader_includes_windows_regular_and_bold_sans_faces() {
        let loader = create_font_loader();
        let resolver = loader.build_font_resolver();

        let regular = resolver.get("sans-serif").copied().expect("sans-serif face");
        let bold = resolver.get("sans-serif:700").copied().expect("bold sans-serif face");
        assert_ne!(regular, bold, "Windows product pages need the real Arial bold face");
        assert_eq!(resolver.get("Arial"), Some(&regular));
    }
}

#[cfg(all(test, target_os = "macos"))]
mod macos_tests {
    use super::*;

    #[test]
    fn default_loader_includes_macos_system_fonts() {
        let loader = create_font_loader();
        let resolver = loader.build_font_resolver();

        assert!(loader.len() >= 4);
        assert!(resolver.contains_key("Arial"));
        assert!(resolver.contains_key("sans-serif"));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod linux_tests {
    use super::*;

    /// CHMETRIC 钉测：base 字体栈 monospace 通用族必须发布度量映射 ch_width
    ///（'0' advance 比率，css-values-4 §5.1.2）且与 resolver 解析同 face——
    /// testharness set_font_resolver/set_font_metric_map 接线（css-values
    /// line-break-ch-unit 97F 修复面）与 reftest 同源依赖此映射。
    #[test]
    fn base_loader_publishes_monospace_ch_metric() {
        let loader = create_font_loader();
        let resolver = loader.build_font_resolver();
        let map = loader.build_line_metric_map();
        let Some(&mono_id) = resolver.get("monospace") else {
            eprintln!("monospace face missing in resolver, skip");
            return;
        };
        let Some(metrics) = map.get("monospace") else {
            panic!("metric map must publish the resolver's monospace key");
        };
        assert_eq!(
            metrics.font_id, mono_id,
            "metric map and resolver disagree on monospace face"
        );
        assert!(
            metrics.ch_width > 0.3 && metrics.ch_width < 0.8,
            "monospace ch_width should be a real '0' advance ratio, got {}",
            metrics.ch_width
        );
    }
}

type FontFaceSpec = (
    String,
    Vec<String>,
    Option<u16>,
    bool,
    Option<f32>,
    Option<f32>,
    zero_css_parser::values::FontFeatureSettingsValue,
    zero_css_parser::values::FontVariationSettingsValue,
    Vec<(u32, u32)>,
);

/// 从 CSS 文本中提取所有 `@font-face` 规则的 face 列表。
///
/// R3881：委托 [`zero_engine::extract_font_faces`]（单源实现——含条件块展开：
/// @media/@supports 内条件成立的 @font-face 一并提取，与 engine 渲染路径同语义）。
/// 解析失败或无规则时返回空。
pub(super) fn extract_font_faces(css: &str) -> Vec<FontFaceSpec> {
    zero_engine::extract_font_faces(css)
}

/// 提取 HTML 中所有 `<style>` 元素的文本内容（与 engine `collect_stylesheets` 同源）。
///
/// `@font-face` 常声明在文档内联 `<style>`（非外链 CSS），须一并扫描才能加载。
pub(super) fn extract_inline_style_css(html: &str) -> String {
    let doc = zero_dom::parse_html(html);
    let mut css = String::new();
    for style_id in doc.get_elements_by_tag_name("style") {
        if let Some(text) = doc.text_content(style_id) {
            let text = text.trim();
            // 去 CDATA 包裹（XHTML 惯例 `<![CDATA[ ... ]]>`）
            let text = text
                .strip_prefix("<![CDATA[")
                .and_then(|t| t.strip_suffix("]]>"))
                .map(|t| t.trim())
                .unwrap_or(text);
            if !text.is_empty() {
                if !css.is_empty() {
                    css.push('\n');
                }
                css.push_str(text);
            }
        }
    }
    css
}

/// 解析 `@font-face` 的 src URL 到本地文件路径（与 `load_linked_stylesheets` 同约定）。
///
/// - `/abs` → `<effective_wpt_root>/<abs>`
/// - 相对路径 → `base_dir.join(rel)`
/// - `data:`/`http(s):` → None（本地不可读）
pub(super) fn resolve_font_src(href: &str, base_dir: Option<&Path>) -> Option<std::path::PathBuf> {
    if href.starts_with("data:") || href.starts_with("http://") || href.starts_with("https://") {
        return None;
    }
    let path = if href.starts_with('/') {
        crate::reftest::effective_wpt_root().join(href.trim_start_matches('/'))
    } else {
        base_dir?.join(href)
    };
    Some(path)
}

/// 将被 `@import` / `<link>` 展平进父样式表的 CSS 中的相对 `url(...)` 按源表目录前缀改写。
///
/// 规范：https://drafts.csswg.org/css-values-4/#relative-urls
/// 相对 URL 必须相对其声明所在的样式表解析，而不是宿主 HTML 文档；将子目录样式表
/// （如 `support/test-fonts.css`）文本内联到文档 `<style>` 后，必须把其中的相对
/// `url("foo.ttf")` 改写为 `url("support/foo.ttf")`。跳过注释、普通字符串以及以
/// `/`、`#`、协议头开头的非相对 URL。
pub(super) fn rebase_css_urls(css: &str, dir_prefix: &str) -> String {
    if dir_prefix.is_empty() {
        return css.to_string();
    }
    let bytes = css.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(css.len() + 32);
    let mut i = 0;
    while i < n {
        let c = bytes[i];
        // 跳过块注释
        if c == b'/' && i + 1 < n && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < n && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(n);
            out.push_str(&css[start..i]);
            continue;
        }
        // 跳过普通字符串字面量（避免改写 content: "url(foo)"）
        if c == b'"' || c == b'\'' {
            let q = c;
            let start = i;
            i += 1;
            while i < n {
                if bytes[i] == b'\\' && i + 1 < n {
                    i += 2;
                } else if bytes[i] == q {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            out.push_str(&css[start..i]);
            continue;
        }
        // 匹配独立的 `url(`（大小写不敏感）
        if (c == b'u' || c == b'U')
            && i + 4 <= n
            && css[i..i + 4].eq_ignore_ascii_case("url(")
            && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'-' || bytes[i - 1] == b'_'))
        {
            let url_fn_start = i;
            let mut j = i + 4;
            while j < n && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            let (val_start, val_end, after_close) = if j < n && (bytes[j] == b'"' || bytes[j] == b'\'') {
                let q = bytes[j];
                let vs = j + 1;
                let mut k = vs;
                while k < n {
                    if bytes[k] == b'\\' && k + 1 < n {
                        k += 2;
                    } else if bytes[k] == q {
                        break;
                    } else {
                        k += 1;
                    }
                }
                let ve = k;
                if k < n && bytes[k] == q {
                    k += 1;
                }
                while k < n && bytes[k].is_ascii_whitespace() {
                    k += 1;
                }
                if k < n && bytes[k] == b')' {
                    (vs, ve, k + 1)
                } else {
                    (vs, ve, k)
                }
            } else {
                let vs = j;
                let mut k = vs;
                while k < n && bytes[k] != b')' {
                    if bytes[k] == b'\\' && k + 1 < n {
                        k += 2;
                    } else {
                        k += 1;
                    }
                }
                let mut ve = k;
                while ve > vs && bytes[ve - 1].is_ascii_whitespace() {
                    ve -= 1;
                }
                let ac = if k < n && bytes[k] == b')' { k + 1 } else { k };
                (vs, ve, ac)
            };
            let val = &css[val_start..val_end];
            let lower = val.to_ascii_lowercase();
            let is_relative = !val.is_empty()
                && !val.starts_with('/')
                && !val.starts_with('#')
                && !lower.starts_with("http://")
                && !lower.starts_with("https://")
                && !lower.starts_with("data:")
                && !lower.starts_with("blob:")
                && !lower.starts_with("about:");
            if is_relative {
                out.push_str(&css[url_fn_start..val_start]);
                out.push_str(dir_prefix);
                out.push_str(&css[val_start..after_close]);
            } else {
                out.push_str(&css[url_fn_start..after_close]);
            }
            i = after_close;
            continue;
        }
        let ch = css[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn read_font_src(href: &str, base_dir: Option<&Path>) -> Option<Vec<u8>> {
    if href.get(..5).is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:")) {
        if std::env::var("ZW_DATA_FONT").as_deref() == Ok("0") {
            return None;
        }
        return zero_render_foundation::image_cache::decode_data_uri_bytes(href).ok();
    }
    std::fs::read(resolve_font_src(href, base_dir)?).ok()
}

/// 把 CSS 中 `@font-face` 声明的自定义字体加载进 FontLoader。
///
/// 对每个 face，按 src 顺序读取本地文件或解码 `data:` URI 并 `load_font`；
/// 首个成功加载的源即注册。加载后 `build_font_resolver` 即可按 family 匹配到该字体。
pub(super) fn load_font_faces_into(loader: &mut FontLoader, base_dir: Option<&Path>, css: &str) {
    for (
        family,
        sources,
        weight,
        is_italic,
        stretch,
        size_adjust,
        feature_settings,
        variation_settings,
        unicode_ranges,
    ) in extract_font_faces(css)
    {
        // Ahem 由 FontLoader 特殊处理（按 family 名合成方块），无需加载文件
        if family.eq_ignore_ascii_case("Ahem") {
            continue;
        }
        for src in &sources {
            let Some(data) = read_font_src(src, base_dir) else {
                continue;
            };
            if let Ok(id) = loader.load_font(&data) {
                loader.register_font_features(id, zero_engine::font_feature_settings_to_opentype(&feature_settings));
                if zero_engine::font_variations_enabled() {
                    loader.register_font_variations(
                        id,
                        zero_engine::font_variation_settings_to_opentype(&variation_settings),
                    );
                }
                loader.register_unicode_ranges(id, unicode_ranges.clone());
                if let Some(scale) = size_adjust {
                    loader.register_font_size_adjust(id, scale);
                }
                for alias in zero_render_foundation::font::font_face_aliases(&family, weight, is_italic, stretch) {
                    loader.register_family_alias(&alias, id);
                }
                break;
            }
        }
    }
}

#[cfg(test)]
mod feature_tests {
    use super::*;
    use zero_render_foundation::font::{FontSizeAdjustMetric, FontSizeAdjustment, TextDirection};

    #[test]
    fn rebase_css_urls_rewrites_relative_and_preserves_abs_and_strings() {
        let css = r#"/* url("ignored.ttf") */
@font-face { src: url("SFNT-TTF-Reference.ttf") format("truetype"), url('/fonts/Ahem.ttf'), url(data:font/ttf;base64,AA==); }
.a { background: url(img.png); content: "url(not-a-url.png)"; }"#;
        let out = rebase_css_urls(css, "support/");
        assert!(out.contains(r#"url("support/SFNT-TTF-Reference.ttf")"#), "{out}");
        assert!(out.contains("url('/fonts/Ahem.ttf')"), "{out}");
        assert!(out.contains("url(data:font/ttf;base64,AA==)"), "{out}");
        assert!(out.contains("url(support/img.png)"), "{out}");
        assert!(out.contains(r#"content: "url(not-a-url.png)""#), "{out}");
        assert!(out.contains(r#"/* url("ignored.ttf") */"#), "{out}");
    }

    #[test]
    fn expand_style_imports_handles_xhtml_cdata_leading_comment_and_url_rebase() {
        let tmp = std::env::temp_dir().join(format!("zw-r3-cdata-import-{}", std::process::id()));
        let sub = tmp.join("support");
        let _ = std::fs::create_dir_all(&sub);
        std::fs::write(
            sub.join("test-fonts.css"),
            r#"@font-face { font-family: "Ref"; src: url("ref.ttf") format("truetype"); }"#,
        )
        .unwrap();
        let html = r#"<html><head><style type="text/css"><![CDATA[
            /* leading comment before import */
            @import url("support/test-fonts.css");
            .test { font-family: "Ref"; }
        ]]></style></head><body></body></html>"#;
        let media = zero_css_parser::media_query::MediaContext::new(800.0, 600.0);
        let expanded = crate::reftest::resources::expand_style_imports(html, &tmp, &media);
        let _ = std::fs::remove_dir_all(&tmp);
        assert!(expanded.contains(r#"url("support/ref.ttf")"#), "{expanded}");
        assert!(!expanded.contains("@import"), "{expanded}");
    }

    #[test]
    fn font_face_feature_settings_register_on_loaded_face() {
        let fonts_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/fonts");
        let css = r#"@font-face {
            font-family: FeatureLato;
            src: url(Lato-Medium-Liga.ttf);
            font-feature-settings: "liga" off;
        }"#;
        let faces = extract_font_faces(css);
        assert_eq!(faces.len(), 1, "descriptor must remain in parsed font face");
        assert!(
            resolve_font_src(&faces[0].1[0], Some(&fonts_dir))
                .as_deref()
                .is_some_and(Path::exists),
            "font source must resolve"
        );
        let mut loader = FontLoader::new();
        load_font_faces_into(&mut loader, Some(&fonts_dir), css);
        let resolver = loader.build_font_resolver();
        let font_id = *resolver.get("FeatureLato").expect("feature face alias");

        let glyphs = loader
            .shape_text_cached_with_features(font_id, "fi", 16.0, TextDirection::LeftToRight, &[])
            .expect("shape with face defaults");
        assert_eq!(glyphs.len(), 2, "face-level liga=off must suppress fi ligature");
    }

    #[test]
    fn font_face_size_adjust_registers_on_loaded_face() {
        let fonts_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/fonts");
        let css = r#"@font-face {
            font-family: LargeLato;
            src: url(Lato-Medium.ttf);
            size-adjust: 150%;
        }"#;
        let mut loader = FontLoader::new();
        load_font_faces_into(&mut loader, Some(&fonts_dir), css);
        let font_id = *loader
            .build_font_resolver()
            .get("LargeLato")
            .expect("size-adjust face alias");

        assert_eq!(
            loader.adjusted_font_size(font_id, font_id, 16.0, FontSizeAdjustment::None),
            24.0
        );
    }

    #[test]
    fn font_face_stretch_registers_and_matches_distinct_faces() {
        let fonts_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/fonts");
        let css = r#"
            @font-face {
                font-family: StretchLato;
                src: url(Lato-Medium-Liga.ttf);
                font-stretch: normal;
            }
            @font-face {
                font-family: StretchLato;
                src: url(Lato-Medium-Liga.ttf);
                font-stretch: condensed;
            }
        "#;
        let mut loader = FontLoader::new();
        load_font_faces_into(&mut loader, Some(&fonts_dir), css);
        let resolver = loader.build_font_resolver();

        let normal = zero_render_foundation::font::resolve_font_face(&resolver, "StretchLato", false, false, 100.0)
            .expect("normal face")
            .0;
        let condensed = zero_render_foundation::font::resolve_font_face(&resolver, "StretchLato", false, false, 75.0)
            .expect("condensed face")
            .0;

        assert_ne!(normal, condensed);
        assert_eq!(resolver.get("StretchLato"), Some(&normal));
        assert_eq!(resolver.get("StretchLato:stretch=750"), Some(&condensed));
    }

    #[test]
    fn harness_cjk_fallback_covers_han_when_a_cjk_font_is_installed() {
        let installed = [
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansSC-Regular.otf",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
            "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
        ]
        .iter()
        .any(|path| Path::new(path).is_file());
        if !installed && std::env::var_os("ZW_CJK_FONT_PATH").is_none() {
            return;
        }
        let loader = create_font_loader();
        assert!(
            loader_covers_char(&loader, '中'),
            "harness CJK fallback must cover U+4E2D when a CJK font is installed"
        );
        assert_eq!(first_cjk_char("Fedora 三指"), Some('三'));
        assert_eq!(first_cjk_char("Fedora"), None);
    }

    #[test]
    fn ordered_font_ids_shape_missing_glyph_with_secondary_face() {
        let fonts_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-fonts/resources");
        let css = r#"
            @font-face { font-family: PrimaryAhem; src: url(ahem-ex-500.otf); }
            @font-face { font-family: SecondaryAhem; src: url(ahem-ex-250.otf); }
        "#;
        let mut loader = FontLoader::new();
        load_font_faces_into(&mut loader, Some(&fonts_dir), css);
        let resolver = loader.build_font_resolver();
        let primary = *resolver.get("PrimaryAhem").expect("primary alias");
        let secondary = *resolver.get("SecondaryAhem").expect("secondary alias");
        assert!((loader.x_height_aspect(primary).expect("primary x-height") - 0.5).abs() < 0.001);
        assert!((loader.x_height_aspect(secondary).expect("secondary x-height") - 0.25).abs() < 0.001);

        let glyphs = loader
            .shape_text_cached_with_font_ids(&[primary, secondary], "xA", 100.0, TextDirection::LeftToRight, &[])
            .expect("shape ordered fallback");

        assert_eq!(glyphs.len(), 2);
        assert_eq!(glyphs[0].font_id.0, primary);
        assert_eq!(glyphs[1].font_id.0, secondary);
        assert_eq!(
            glyphs.iter().map(|glyph| glyph.font_size).collect::<Vec<_>>(),
            vec![100.0, 100.0]
        );
        assert_eq!(glyphs.iter().map(|glyph| glyph.cluster).collect::<Vec<_>>(), vec![0, 1]);

        let adjusted = loader
            .shape_text_cached_with_font_ids_and_adjustment(
                &[primary, secondary],
                "xA",
                100.0,
                TextDirection::LeftToRight,
                &[],
                FontSizeAdjustment::Adjust {
                    metric: FontSizeAdjustMetric::ExHeight,
                    target: Some(0.5),
                },
            )
            .expect("shape adjusted fallback");
        assert_eq!(
            adjusted.iter().map(|glyph| glyph.font_size).collect::<Vec<_>>(),
            vec![100.0, 200.0],
            "each resolved face must preserve the requested 0.5 ex-height"
        );

        let from_font = loader
            .shape_text_cached_with_font_ids_and_adjustment(
                &[primary, secondary],
                "xA",
                100.0,
                TextDirection::LeftToRight,
                &[],
                FontSizeAdjustment::Adjust {
                    metric: FontSizeAdjustMetric::ExHeight,
                    target: None,
                },
            )
            .expect("shape from-font fallback");
        assert_eq!(
            from_font.iter().map(|glyph| glyph.font_size).collect::<Vec<_>>(),
            vec![100.0, 200.0]
        );

        let reversed = loader
            .shape_text_cached_with_font_ids(&[secondary, primary], "xA", 100.0, TextDirection::LeftToRight, &[])
            .expect("shape reversed fallback");
        assert_eq!(reversed[0].font_id.0, secondary, "ordered cache keys must not collide");
    }

    #[test]
    fn noto_font_size_adjust_metrics_match_wpt_contract() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/fonts/noto/noto-sans-v8-latin-regular.woff");
        let woff = std::fs::read(path).expect("read Noto WOFF");
        let sfnt = zero_render_foundation::font::decode_woff(&woff).expect("decode Noto WOFF");
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(&sfnt).expect("load Noto font");

        let cases = [
            (FontSizeAdjustMetric::CapHeight, 1462.0 / 2048.0),
            (FontSizeAdjustMetric::ChWidth, 1128.0 / 2048.0),
            (FontSizeAdjustMetric::IcWidth, 1.0),
            (FontSizeAdjustMetric::IcHeight, 1.0),
        ];
        for (metric, aspect) in cases {
            let actual = loader.font_metric_aspect(font_id, metric).expect("font metric");
            assert!((actual - aspect).abs() < 0.001, "{metric:?}: {actual} != {aspect}");
            let adjusted = loader.adjusted_font_size(
                font_id,
                font_id,
                56.0,
                FontSizeAdjustment::Adjust {
                    metric,
                    target: Some(actual * 1.5),
                },
            );
            assert!(
                (adjusted - 84.0).abs() < 0.001,
                "{metric:?}: adjusted size was {adjusted}"
            );
            let from_font = loader.adjusted_font_size(
                font_id,
                font_id,
                56.0,
                FontSizeAdjustment::Adjust { metric, target: None },
            );
            assert!(
                (from_font - 56.0).abs() < 0.001,
                "{metric:?}: from-font size was {from_font}"
            );
        }
    }
}
