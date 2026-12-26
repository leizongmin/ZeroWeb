//! 基于文件的上游 WPT reftest 加载器。
//!
//! 从 wpt-data/ 目录读取真实上游 WPT HTML 文件，
//! 解析 <link rel="match/mismatch"> 标签找到参考文件，
//! 生成可运行的 ReftestCase 列表。

use std::path::{Path, PathBuf};

use crate::manifest::{FuzzyMeta, extract_reftest_links};
use crate::reftest::{ReftestCase, ReftestCategory, ReftestConfig};
use zero_css_parser::media_query::MediaType;

/// 上游 print-reftest 分类（wpt `tools/manifest/sourcefile.py` `name_is_print_reftest`
/// 同规则）：文件名末段 `-` 后 type_flag == "print"（`foo-print.html` /
/// `x-for-print.sub.html` 的 rsplit("-",1)[1] 首段）或路径含 `print` 目录分量。
/// print reftest 须以 print 媒体仿真渲染（`@media print` 生效 / `@media not print`
/// 失效），按 screen 跑则 `@media not print` 隐藏臂结构性恒红（driving：the-object-element
/// object-image/svg-only-for-print 两案 ✗1.04%）。语料 70 案实测仅 object 对带
/// `@media` 分支——其余案 test/ref 双侧媒体无关，分类翻转对其零实效。
/// https://github.com/web-platform-tests/wpt/blob/master/tools/manifest/sourcefile.py
pub fn is_print_reftest(relative_id: &str) -> bool {
    if relative_id.split('/').any(|component| component == "print") {
        return true;
    }
    let filename = relative_id.rsplit('/').next().unwrap_or(relative_id);
    let stem = filename.rsplit_once('.').map_or(filename, |(s, _)| s);
    stem.rsplit_once('-')
        .is_some_and(|(_, tail)| tail.split('.').next().is_some_and(|flag| flag == "print"))
}

/// 套件语料统一读取入口（encoding-legacy-mb DC-1）：字节级读 + 按语料形态解码。
///
/// `read_to_string` 对非 UTF-8 语料恒 `Err`，testharness 各通道在读取点整案 skip
/// ——legacy-mb `*_chars-<label>.html` 文档族全灭的机制（不是解码错误，是根本读
/// 不进来）。UTF-8 无声明语料两条分支均等价 `read_to_string`（零行为变化）。
/// 按扩展名分派：
/// - 文档形态（`.html`/`.htm`/`.xht`）→ [`zero_dom::decode_document_bytes`]（R5003
///   spec「encoding sniffing」file:// 近似：BOM > `<meta charset>` 预扫描 > UTF-8
///   lossy）。
/// - 其余（脚本 / `.headers` 等非文档语料）→ BOM 解码，缺省 UTF-8 lossy——JS 语料
///   常把 `<meta charset=...>` 作字符串字面量内嵌（`FileAPI/url/url-charset.window.js`
///   的 ISO-8859-1 案），文档 prescan 对脚本形态会误触发按声明编码整文件解码；
///   spec module script 恒 UTF-8（fetch a single module script），classic 外链的
///   解码序（BOM > CT charset > charset 属性）在 script fetcher 侧处理。
///   https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
pub fn read_corpus_to_string(path: impl AsRef<Path>) -> std::io::Result<String> {
    let bytes = std::fs::read(path.as_ref())?;
    let is_document = path
        .as_ref()
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "html" | "htm" | "xht"));
    if is_document {
        return Ok(zero_dom::decode_document_bytes(&bytes));
    }
    Ok(match encoding_rs::Encoding::for_bom(&bytes) {
        Some((enc, _)) => enc.decode(&bytes).0.into_owned(),
        None => String::from_utf8_lossy(&bytes).into_owned(),
    })
}

/// 页面路径是否 XML 文档形态（刀k448）：`.xht`/`.xhtml` 语料页按 MIME `*/*+xml`
/// 等价面载入，渲染时置 [`reftest::ReftestConfig::xml_form`]——语言解析按文档
/// 形态分流（XML 形态 `xml:lang` 全 ns 生效，lang-pseudoclass-002.xht 钉面；
/// HTML 形态 per-node ns 规则，the-lang-attribute-002 钉面）。`.html`/`.htm` false。
pub fn is_xml_form_path(path: &impl AsRef<std::path::Path>) -> bool {
    path.as_ref()
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "xht" | "xhtml"))
}

/// 从指定目录加载所有上游 WPT reftest。
///
/// 目录结构应为 wpt-data/css/...，其中每个 .html/.xht 文件
/// 包含 <link rel="match" href="ref.html"> 或 <link rel="mismatch"> 标签。
///
/// 跳过不在 skip list 中的文件，跳过没有 <link rel=match/mismatch> 的文件。
pub fn load_file_reftests(wpt_data_dir: &Path) -> Vec<FileReftestCase> {
    let mut cases = Vec::new();
    let mut errors = Vec::new();

    // 加载 skip list
    let skip_list = load_skip_list(wpt_data_dir);

    // 递归查找所有 .html 和 .xht 文件
    if let Ok(entries) = walk_dir(wpt_data_dir) {
        for test_path in entries {
            let ext = test_path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if ext != "html" && ext != "xht" && ext != "htm" {
                continue;
            }

            // 检查 skip list
            let relative = test_path.strip_prefix(wpt_data_dir).unwrap_or(&test_path);
            // WPT ids are URL-like stable identifiers, not host filesystem paths. Keep
            // smoke lists and reports identical on Windows and Unix.
            let relative_str = stable_case_id(relative);
            if should_skip(&relative_str, &skip_list) {
                continue;
            }

            // 跳过参考文件：以 -ref.html/-ref.xht 结尾的文件是参考页面，不应作为测试用例运行
            let file_stem = relative.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if file_stem.ends_with("-ref") || file_stem.ends_with("-reference") || file_stem.contains("-notref") {
                continue;
            }

            // 读取测试 HTML（R5003：字节级读 + encoding sniffing 解码——read_to_string
            // 对非 UTF-8 文件恒 Err，html/syntax/charset/ 等编码案被整案剔除出通道；
            // spec「encoding sniffing」file:// 近似，UTF-8/BOM 案行为不变。DC-1 起走
            // 统一入口 read_corpus_to_string）
            let test_html = match read_corpus_to_string(&test_path) {
                Ok(html) => html,
                Err(e) => {
                    errors.push(format!("{}: {}", relative_str, e));
                    continue;
                }
            };

            // 解析 <link rel="match/mismatch"> 标签
            let references = extract_reftest_links(&test_html);
            if references.is_empty() {
                continue; // 非 reftest 文件，跳过
            }

            // 每个测试文件一个 case，携带全部参考（WPT「Multiple References」：
            // match 至少一个匹配 + mismatch 全部不匹配，由 combine_multi_ref 聚合）。
            let test_base = test_path.parent().map(|p| p.to_path_buf());
            let mut refs = Vec::with_capacity(references.len());
            for reference in &references {
                let raw_ref = reference.ref_path.trim();

                // about:blank 是 WPT reftest 的特殊参考（空白文档，常用于 match「应渲染为空白」
                // 的用例）。它不是文件路径，不读磁盘——直接当空 HTML。否则 read_to_string 会
                // 报 No such file 并把测试误排除出分母（DC-14 分母真实性，R551/R552 谱系）。
                let (ref_html, ref_base_dir, ref_xml_form) = if raw_ref == "about:blank" {
                    (
                        String::from("<!DOCTYPE html><html><head></head><body></body></html>"),
                        test_base.clone(),
                        false,
                    )
                } else {
                    let ref_path = resolve_ref_path(wpt_data_dir, &test_path, raw_ref);
                    let ref_base = ref_path.parent().map(|p| p.to_path_buf());
                    let form = is_xml_form_path(&ref_path);
                    match read_corpus_to_string(&ref_path) {
                        Ok(html) => (html, ref_base, form),
                        Err(e) => {
                            errors.push(format!("{} ref {}: {}", relative_str, reference.ref_path, e));
                            continue;
                        }
                    }
                };
                refs.push(FileRef {
                    ref_html,
                    ref_base_dir,
                    xml_form: ref_xml_form,
                    is_match: reference.is_match(),
                });
            }
            if refs.is_empty() {
                continue; // 参考文件全部读取失败（错误已在上方记录）
            }

            cases.push(FileReftestCase {
                id: relative_str.clone(),
                test_html: test_html.clone(),
                refs,
                category: ReftestCategory::from_path(&relative_str),
                base_dir: test_base,
                fuzzy: parse_fuzzy_meta(&test_html),
                is_print: is_print_reftest(&relative_str),
                test_xml_form: is_xml_form_path(&test_path),
            });
        }
    }

    if !errors.is_empty() {
        eprintln!("Warnings during file reftest loading:");
        for err in &errors {
            eprintln!("  {}", err);
        }
    }

    cases.sort_by(|a, b| a.id.cmp(&b.id));
    cases
}

fn stable_case_id(relative: &Path) -> String {
    relative.to_string_lossy().replace('\\', "/")
}

/// 多参考测试的单条参考（WPT「Multiple References」：一个测试文件可声明多条
/// `<link rel="match">` / `<link rel="mismatch">`）。
pub struct FileRef {
    /// 参考 HTML 内容。
    pub ref_html: String,
    /// 参考文件所在目录（用于解析参考页相对图片路径）。
    ///
    /// 参考文件常位于 `reference/` 子目录，其相对图片 URL（如 `../support/x.png`）
    /// 必须相对参考文件自身目录解析。about:blank 参考无文件，回落到测试目录。
    pub ref_base_dir: Option<PathBuf>,
    /// 参考页 XML 文档形态（刀k448，`.xht`/`.xhtml` true）：渲染时置
    /// [`reftest::ReftestConfig::xml_form`]，语言解析按形态分流。
    pub xml_form: bool,
    /// 比较模式：true=match，false=mismatch。
    pub is_match: bool,
}

/// 文件加载的上游 reftest case。
/// R5001b（WPT reftests.org fuzzy 注解）：解析 `<meta name="fuzzy"
/// content="maxDifference=A-B;totalPixels=C-D">`——区间取**上界**（上游语义：容差上限）。
/// name/content 引号单双皆收；无 fuzzy meta 返回 None。文件发现路径（非 MANIFEST）的
/// 容差来源；消费方 `FileReftestCase::to_config` → `ReftestConfig::with_fuzzy_override`。
fn parse_fuzzy_meta(html: &str) -> Option<FuzzyMeta> {
    let lower = html.to_ascii_lowercase();
    let name_pos = lower.find("name=\"fuzzy\"").or_else(|| lower.find("name=fuzzy"))?;
    let tag_start = lower[..name_pos].rfind("<meta")?;
    let tag_end = tag_start + lower[tag_start..].find('>')?;
    let tag = &html[tag_start..tag_end];
    let content_pos = tag.to_ascii_lowercase().find("content=")?;
    let rest = &tag[content_pos + "content=".len()..];
    let quote = rest.chars().next()?;
    let content = if quote == '"' || quote == '\'' {
        &rest[1..rest[1..].find(quote)? + 1]
    } else {
        rest.split_whitespace().next()?
    };
    let mut max_diff = None;
    let mut total_pixels = None;
    // WPT fuzzy-matching (https://web-platform-tests.org/writing-tests/reftests.html#fuzzy-matching):
    // 兼容 `maxDifference=A-B;totalPixels=C-D` 长写与 `A-B;C-D`（含可选 `ref.html:` 前缀）短写。
    let normalized = if !content.contains('=') {
        content.rsplit_once(':').map_or(content, |(_, rhs)| rhs)
    } else {
        content
    };
    let parse_upper = |s: &str| s.rsplit('-').next().and_then(|v| v.trim().parse::<u32>().ok());
    for (idx, raw_pair) in normalized.split(';').enumerate() {
        let pair = raw_pair.trim();
        if let Some(v) = pair.strip_prefix("maxDifference=") {
            max_diff = parse_upper(v);
        } else if let Some(v) = pair.strip_prefix("totalPixels=") {
            total_pixels = parse_upper(v);
        } else if !pair.contains('=') && !pair.is_empty() {
            match idx {
                0 => max_diff = parse_upper(pair),
                1 => total_pixels = parse_upper(pair),
                _ => {}
            }
        }
    }
    if max_diff.is_none() && total_pixels.is_none() {
        return None;
    }
    Some(FuzzyMeta { max_diff, total_pixels })
}

pub struct FileReftestCase {
    /// 测试标识符（相对于 wpt-data 的路径；多参考测试不再展开 `#N` 变体后缀）。
    pub id: String,
    /// 测试 HTML 内容。
    pub test_html: String,
    /// 全部参考（≥1），按 `<link>` 声明序排列。
    pub refs: Vec<FileRef>,
    /// 分类。
    pub category: ReftestCategory,
    /// 测试文件所在目录（用于解析相对图片路径）。
    pub base_dir: Option<PathBuf>,
    /// WPT fuzzy 注解（`<meta name="fuzzy" content="maxDifference=A-B;totalPixels=C-D">`，
    /// 取区间上界）。R5001b：文件发现路径此前不解析 fuzzy——transform-background-005
    /// 类声明容差（镜像 1px 边缘 22923px 超差）被按严格阈值误判（上游语义：maxDiff 内
    /// 像素不计、总数 ≤ totalPixels 即 pass）。
    pub fuzzy: Option<FuzzyMeta>,
    /// 上游 print-reftest 分类（[`is_print_reftest`]）——print 媒体仿真渲染。
    pub is_print: bool,
    /// 测试页 XML 文档形态（刀k448，`.xht`/`.xhtml` true）：渲染时置
    /// [`reftest::ReftestConfig::xml_form`]，语言解析按形态分流。
    pub test_xml_form: bool,
}

impl FileReftestCase {
    /// 首个参考（单参考测试的唯一参考；多参考测试的 diagnostics 用首页）。
    pub fn first_ref(&self) -> &FileRef {
        &self.refs[0]
    }

    /// 转换为第 `ref_idx` 条参考的 ReftestCase（运行器使用的类型）。
    pub fn to_reftest_case(&self, ref_idx: usize) -> ReftestCase {
        let r = &self.refs[ref_idx];
        ReftestCase {
            id: self.id.clone(),
            test_html: self.test_html.clone(),
            ref_html: r.ref_html.clone(),
            css: String::new(),
            is_match: r.is_match,
            ref_base_dir: r.ref_base_dir.clone(),
            test_xml_form: self.test_xml_form,
            ref_xml_form: r.xml_form,
        }
    }

    /// 生成 ReftestConfig。
    pub fn to_config(&self, viewport_width: u32, viewport_height: u32) -> ReftestConfig {
        let mut config = ReftestConfig::for_category(self.category).with_viewport(viewport_width, viewport_height);
        if let Some(fuzzy) = &self.fuzzy {
            config.with_fuzzy_override(fuzzy);
        }
        // s317：上游 print-reftest 以 print 媒体仿真渲染（按 case 分类，非全局
        // CLI 开关——CLI `--media-type` 显式指定时仍覆盖，见 main.rs 各 reftest 命令）。
        if self.is_print {
            config.media_type = MediaType::Print;
        }
        config
    }
}

/// WPT 多参考聚合判定（web-platform-tests.org/writing-tests/reftests.html
/// 「Multiple References」）：「If there are any match references, at least one must
/// match, and if there are any mismatch references, all must mismatch.」
///
/// 旧模型把每条参考展开成独立 case（每条都须 pass）——多 match 参考的测试被按 AND
/// 记账，任一条配对不上即永红（如 table-anonymous-objects-115#0 配对的
/// no_red_3x3_monospace_table-ref 与该测试内容无关，永远不可能匹配）。上游语义为
/// match 取 any、mismatch 取 all，本函数按此聚合逐参考比较结果。
///
/// `per_ref`: (is_match, 该参考的比较结果)，顺序与 `refs` 一致。
/// `representative` 为报告用的代表性比较下标（mismatch 失配优先，其次 diff 最小的
/// 匹配成功项，再其次 diff 最小的任一 match 比较）。
pub struct MultiRefVerdict {
    pub passed: bool,
    pub representative: usize,
}

pub fn combine_multi_ref(per_ref: &[(bool, crate::reftest::ReftestResult)]) -> MultiRefVerdict {
    let mut mismatch_ok = true;
    let mut first_mismatch_fail: Option<usize> = None;
    for (i, (is_match, result)) in per_ref.iter().enumerate() {
        if !is_match && !result.passed {
            mismatch_ok = false;
            first_mismatch_fail.get_or_insert(i);
        }
    }
    let match_idxs: Vec<usize> = per_ref
        .iter()
        .enumerate()
        .filter(|(_, (is_match, _))| *is_match)
        .map(|(i, _)| i)
        .collect();
    let match_ok = match_idxs.is_empty() || match_idxs.iter().any(|&i| per_ref[i].1.passed);

    // 代表性比较：mismatch 失配 > pass 的 match 中 diff 最小 > match 中 diff 最小 >
    // 兜底 0（纯 mismatch 全过）。
    let by_diff = |&a: &usize, &b: &usize| {
        per_ref[a]
            .1
            .diff_ratio
            .partial_cmp(&per_ref[b].1.diff_ratio)
            .unwrap_or(std::cmp::Ordering::Equal)
    };
    let representative = if let Some(i) = first_mismatch_fail {
        i
    } else {
        match_idxs
            .iter()
            .copied()
            .filter(|&i| per_ref[i].1.passed)
            .min_by(by_diff)
            .or_else(|| match_idxs.iter().copied().min_by(by_diff))
            .unwrap_or_default()
    };

    MultiRefVerdict {
        passed: match_ok && mismatch_ok,
        representative,
    }
}

/// 解析 reftest 参考文件路径。
///
/// - 绝对 WPT 路径（以 `/` 开头，如 `/css/reference/foo.xht`）：相对 wpt-data 根解析。
///   注意不能用 `Path::join`：当 join 的参数是绝对路径时，Rust 会丢弃 base、从文件系统
///   根查找，导致已存在的 `/css/reference/...` ref 报「No such file」并把测试误排除出
///   分母（DC-14 分母真实性缺口，R546 / R551 谱系）。
/// - 相对路径（如 `ref.html`、`../reference/foo.xht`）：相对测试文件父目录解析。
///
/// 先对 ref_path 做 `trim()`：上游 WPT 偶有 href 值带尾随空白（如
/// `border-collapse-005-ref.html `），浏览器按 URL 解析语义会 strip 掉，ZeroWeb 加载器
/// 须一致处理，否则 `Path::join` 拼出带空格的文件名报「No such file」并把测试误排除出
/// 分母（R552，R551 谱系）。
pub(super) fn resolve_ref_path(wpt_data_dir: &Path, test_path: &Path, ref_path: &str) -> PathBuf {
    // 剥离 query（如 `transform-interpolation-ref.html?matrix`——WPT 参数化 ref，
    // runner 不支持参数化渲染，剥离后加载同一文件；2026-08-07）
    let ref_path = ref_path.split('?').next().unwrap_or(ref_path).trim();
    if ref_path.starts_with('/') {
        wpt_data_dir.join(ref_path.trim_start_matches('/'))
    } else {
        test_path.parent().unwrap_or(Path::new(".")).join(ref_path)
    }
}

/// 递归遍历目录，收集所有文件路径。
fn walk_dir(dir: &Path) -> Result<Vec<PathBuf>, std::io::Error> {
    let mut files = Vec::new();
    if !dir.is_dir() {
        return Ok(files);
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        if let Ok(entries) = std::fs::read_dir(&current) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    files.push(path);
                }
            }
        }
    }
    Ok(files)
}

/// 加载 skip list 文件。
fn load_skip_list(_wpt_data_dir: &Path) -> Vec<String> {
    // 从 wpt-data 旁边的 reftest-skip-list.txt 加载
    let skip_path = PathBuf::from("tests/wpt-runner/reftest-skip-list.txt");
    let content = match std::fs::read_to_string(&skip_path) {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };

    content
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .map(|l| l.trim().to_string())
        .collect()
}

/// 检查路径是否匹配 skip list。
fn should_skip(relative_path: &str, skip_list: &[String]) -> bool {
    // R34xx（canvas-2d goal M3）：REFTEST_INCLUDE_CANVAS=1 忽略 canvas 相关 skip 模式。
    let include_canvas = std::env::var("REFTEST_INCLUDE_CANVAS").as_deref() == Ok("1");
    // Direction 4（wptfyi-coverage-reftest）：REFTEST_INCLUDE_RENDER_DOMAINS=1 仅在全量对账
    // 通道解锁 SVG / CSS Masking / CSS Shapes / HTML Canvas 渲染面，不改动 reftest-trend
    // 的 v1.10 历史分母。
    let include_render_domains = std::env::var("REFTEST_INCLUDE_RENDER_DOMAINS").as_deref() == Ok("1");
    should_skip_with_flags(relative_path, skip_list, include_canvas, include_render_domains)
}

fn should_skip_with_flags(
    relative_path: &str,
    skip_list: &[String],
    include_canvas: bool,
    include_render_domains: bool,
) -> bool {
    let path_lower = relative_path.to_lowercase();
    for pattern in skip_list {
        // 跳过注释行和空行
        if pattern.starts_with('#') || pattern.is_empty() {
            continue;
        }
        let pat_lower = pattern.to_lowercase();
        if include_canvas && (pat_lower == "canvas/" || pat_lower == "html/canvas/" || pat_lower == "offscreencanvas/")
        {
            continue;
        }
        if include_render_domains
            && matches!(
                pat_lower.as_str(),
                "css/css-svg/"
                    | "css/css-masking/"
                    | "css/css-shapes/"
                    | "css/css-transforms/svg/"
                    | "svg/"
                    | "html/canvas/"
                    | "canvas/"
            )
        {
            continue;
        }
        // 支持简单的路径前缀匹配
        if path_lower.contains(&pat_lower) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{
        MultiRefVerdict, combine_multi_ref, parse_fuzzy_meta, read_corpus_to_string, should_skip_with_flags,
        stable_case_id,
    };
    use crate::reftest::ReftestResult;
    use std::path::Path;

    #[test]
    fn parse_fuzzy_meta_supports_shorthand_and_longhand() {
        let short = parse_fuzzy_meta(r#"<meta name="fuzzy" content="0-1;0-10">"#).expect("shorthand");
        assert_eq!(short.max_diff, Some(1));
        assert_eq!(short.total_pixels, Some(10));

        let prefixed = parse_fuzzy_meta(r#"<meta name="fuzzy" content="ref.html:0-3;0-20">"#).expect("prefixed");
        assert_eq!(prefixed.max_diff, Some(3));
        assert_eq!(prefixed.total_pixels, Some(20));

        let long =
            parse_fuzzy_meta(r#"<meta name="fuzzy" content="maxDifference=0-2;totalPixels=0-50">"#).expect("longhand");
        assert_eq!(long.max_diff, Some(2));
        assert_eq!(long.total_pixels, Some(50));
    }

    #[test]
    fn should_skip_with_flags_unlocks_render_domains_without_affecting_default() {
        let skip: Vec<String> = vec![
            "css/css-masking/".into(),
            "css/css-shapes/".into(),
            "svg/".into(),
            "html/canvas/".into(),
            "webgl/".into(),
        ];
        assert!(should_skip_with_flags("css/css-masking/clip.html", &skip, false, false));
        assert!(!should_skip_with_flags("css/css-masking/clip.html", &skip, false, true));
        assert!(!should_skip_with_flags("css/css-shapes/shape.html", &skip, false, true));
        assert!(!should_skip_with_flags("svg/render/rect.html", &skip, false, true));
        assert!(!should_skip_with_flags("html/canvas/2d.html", &skip, false, true));
        // WebGL 等非渲染面仍保持跳过
        assert!(should_skip_with_flags("webgl/basic.html", &skip, false, true));
    }

    #[test]
    fn case_ids_use_url_separators_on_every_platform() {
        assert_eq!(
            stable_case_id(Path::new(r"css\CSS2\abspos\case.xht")),
            "css/CSS2/abspos/case.xht"
        );
    }

    /// 构造聚合测试用的比较结果。
    fn result(id: &str, is_match: bool, passed: bool, diff_ratio: f64) -> (bool, ReftestResult) {
        (
            is_match,
            ReftestResult {
                id: id.to_string(),
                passed,
                diff_pixels: 0,
                total_pixels: 480000,
                diff_ratio,
                max_channel_diff: 0,
                subpixel_diff_pixels: 0,
                message: String::new(),
                test_near_solid: false,
            },
        )
    }

    // WPT「Multiple References」：match 至少一个匹配 + mismatch 全部不匹配。

    #[test]
    fn multi_ref_match_any_passes() {
        // table-anonymous-objects-115 谱系：两条 match 参考，一条配对不上（永红）
        // 一条匹配 → 上游语义应 pass。
        let per = vec![result("t", true, false, 0.0174), result("t", true, true, 0.0006)];
        let MultiRefVerdict { passed, .. } = combine_multi_ref(&per);
        assert!(passed, "任一 match 匹配即应通过");
    }

    #[test]
    fn multi_ref_match_all_fail_stays_red() {
        let per = vec![result("t", true, false, 0.02), result("t", true, false, 0.03)];
        let MultiRefVerdict { passed, .. } = combine_multi_ref(&per);
        assert!(!passed, "全部 match 失配应保持红");
    }

    #[test]
    fn multi_ref_mismatch_must_all_mismatch() {
        // match 匹配但 mismatch 参考与 test 渲染相同（min_mismatch_ratio 不达标）→ fail。
        let per = vec![result("t", true, true, 0.0), result("t", false, false, 0.0)];
        let MultiRefVerdict { passed, representative } = combine_multi_ref(&per);
        assert!(!passed, "mismatch 参考未失配应不通过");
        assert_eq!(representative, 1, "报告应指向失配的 mismatch 比较");
    }

    #[test]
    fn multi_ref_mismatch_all_mismatch_passes() {
        let per = vec![result("t", true, true, 0.001), result("t", false, true, 0.2)];
        let MultiRefVerdict { passed, .. } = combine_multi_ref(&per);
        assert!(passed, "match 匹配 + mismatch 全失配应通过");
    }

    #[test]
    fn multi_ref_representative_prefers_passing_min_diff() {
        let per = vec![result("t", true, true, 0.05), result("t", true, true, 0.001)];
        let MultiRefVerdict { representative, .. } = combine_multi_ref(&per);
        assert_eq!(representative, 1, "报告应取匹配成功中 diff 最小的比较");
    }

    /// DC-1 最小验证集（encoding-legacy-mb M0）：legacy-mb chars 案经统一读取入口
    /// 解码后，各 span 文本与参照解码器对 `data-bytes` 的解码一致——euc-jp 覆盖多
    /// 字节索引表，iso-2022-jp 覆盖转义序列状态机。断言语义镜像上游 decode-common.js
    /// （`assert_equals(textContent, decoder(data-bytes))`）；参照解码器用 encoding_rs
    /// （与文档解码管道、30 号 JS API 面同库同表——30 号已证同族解码表 ~100%，此处
    /// 验证的是 prescan 按声明选中该编码而非 UTF-8 兜底：UTF-8 lossy 下 100% span
    /// 乱码，必炸）。语料 gitignored（goals/31 脚本按需拉取），缺失时跳过不视为失败；
    /// 用例机器生成、格式刚性，span 文本以字面扫描提取（验证目标是解码而非解析——
    /// 解析面由 engine html5ever 管道承担）。
    #[test]
    fn legacy_mb_chars_decode_semantics_euc_jp_and_iso_2022_jp() {
        let cases = [
            (
                "encoding/legacy-mb-japanese/euc-jp/eucjp_chars-cseucpkdfmtjapanese.html",
                encoding_rs::EUC_JP,
            ),
            (
                "encoding/legacy-mb-japanese/iso-2022-jp/iso2022jp_chars.html",
                encoding_rs::ISO_2022_JP,
            ),
        ];
        // cargo test 的 CWD 可能是包目录（tests/wpt-runner）或 workspace 根，两处探测。
        let wpt_data = ["wpt-data", "tests/wpt-runner/wpt-data"]
            .iter()
            .map(Path::new)
            .find(|p| p.is_dir())
            .expect("wpt-data 目录定位失败");
        for (rel, enc) in cases {
            let path = wpt_data.join(rel);
            let Ok(source) = read_corpus_to_string(&path) else {
                continue; // 语料未拉取，跳过该案
            };
            let spans = extract_chars_spans(&source);
            assert!(spans.len() > 100, "{rel}: span 提取异常（{} 个）", spans.len());
            for (bytes_hex, text) in &spans {
                let raw: Vec<u8> = bytes_hex
                    .split(' ')
                    .map(|b| u8::from_str_radix(b, 16).expect("data-bytes 为十六进制"))
                    .collect();
                let expected = enc.decode(&raw).0;
                assert_eq!(*text, expected, "{rel}: bytes={bytes_hex} 解码不符");
            }
        }
        // 语料缺失（CI fetch-wpt-data 快照不含 legacy-mb chars 族）时循环体不执行
        // 即自然跳过，不视为失败（契约见上方 doc 注释）——语料在位时的全量解码
        // 验证由本断言循环承担，CI 外的通道版在 testharness-encoding-legacy-mb
        //（goals/31 拉语料）。
    }

    /// 提取 chars 案的 (data-bytes, span 文本) 序列。机器生成格式：
    /// `<span data-cp="HEX" data-bytes="A1 F8 ..">C</span>`（iso2022jp 变体跨行同理；
    /// data-cp 为生成器附注的 JIS 侧码点，断言不消费）。
    fn extract_chars_spans(source: &str) -> Vec<(&str, &str)> {
        let mut spans = Vec::new();
        let mut rest = source;
        while let Some(bytes_pos) = rest.find("data-bytes=\"") {
            rest = &rest[bytes_pos + "data-bytes=\"".len()..];
            let Some(bytes_end) = rest.find('"') else {
                break;
            };
            let bytes_hex = &rest[..bytes_end];
            let Some(body_start) = rest[bytes_end..].find('>') else {
                break;
            };
            let body = &rest[bytes_end + body_start + 1..];
            let Some(body_end) = body.find("</span>") else {
                break;
            };
            spans.push((bytes_hex, &body[..body_end]));
            rest = &body[body_end..];
        }
        spans
    }

    #[test]
    fn chars_span_extraction_handles_multiline_iso2022jp_shape() {
        let source = "<!doctype html><html><head><meta charset=\"iso-2022-jp\"></head><body>\n<span data-cp=\"A5\" data-bytes=\"1B 28 4A 5C 1B 28 42\">\u{a5}</span>\n<span data-cp=\"A7\" data-bytes=\"1B 24 42 21 78 1B 28 42\">\u{a7}</span>\n</body></html>";
        let spans = extract_chars_spans(source);
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0], ("1B 28 4A 5C 1B 28 42", "\u{a5}"));
        assert_eq!(spans[1], ("1B 24 42 21 78 1B 28 42", "\u{a7}"));
    }
    // s317：上游 print-reftest 分类矩阵（sourcefile.py name_is_print_reftest 同规则）。
    #[test]
    fn is_print_reftest_matrix_s317() {
        // flag 臂：末 `-` 段 == print（含点分 meta_flags 形态）。
        assert!(super::is_print_reftest(
            "html/semantics/embedded-content/the-object-element/object-image-only-for-print.html"
        ));
        assert!(super::is_print_reftest("css/css-position/x-print.sub.html"));
        assert!(super::is_print_reftest("css/css-grid/y-print.tentative.html"));
        assert!(super::is_print_reftest("css/CSS2/pagination/z-print.xht"));
        // print 目录分量臂。
        assert!(super::is_print_reftest("css/print/page.html"));
        // 非 print：无尾 flag / flag 非 print / 仅文件名含 print 子串。
        assert!(!super::is_print_reftest("css/print-color-adjust/plain.html"));
        assert!(!super::is_print_reftest("html/some-printing.html"));
        assert!(!super::is_print_reftest("a/x-printer.html"));
    }
}
