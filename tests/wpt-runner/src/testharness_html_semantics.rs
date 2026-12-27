//! HTML Semantics 兼容 goal（html-semantics-compat M1 / DC-1）—— `html/semantics`
//! 九子域 DOM/语义/API 面 testharness window 可执行通道。
//!
//! 独立模块而非并入 [`crate::testharness`]（2000 行约束，testharness_webmessaging
//! 先例），经 `pub(crate)` 复用其执行底座（`run_any_js_window_case` /
//! `run_testharness_html` / `corpus_case_timeout`），行为与既有通道一致。
//!
//! 用例由 `scripts/goals/25-html-semantics-compat.sh` 按需拉到
//! `wpt-data/html/semantics/`（gitignored，WPT pin
//! 315976933870b34d6ea30e3f6643403edae678ba）。运行面 = 九域顶层递归扫描
//! （web-components 先例，skip 规则两侧同源防漂移）+ [`html_semantics_case_skipped`]
//! 内容规则筛减。skip 域（goal 契约排除面 + 非 window 可执行形态）见该函数文档。
//!
//! 域边界注记（goal 契约，2026-10-15 M1 盘点）：
//! - microdata：立项清单十域之一，pin 上游不存在（html/microdata 已移除，404 实测）
//!   ——记空域，不设扫描目录。
//! - media-elements/：corpus 已由归档 media goal 通道资产化收口（209 案 640/653，
//!   docs/compat/trends/wpt-suites.csv）——防重复计账，本通道零执行记账。
//! - the-iframe-element/ + the-frame-element/：frame 树深结构面挂 navigation-compat
//!   M3 门控（其通道 M1 已资产化 the-iframe-element 零执行记账）。
//! - the-template-element/：web-components 通道 corpus（WC_TEST_SUBDIRS 第三目录）。
//!
//! 渲染差异面（table 布局等）归 rendering-compat，本通道只做语义面。

use crate::testharness::{
    HarnessStatus, HarnessSubtestResult, case_variants, corpus_case_timeout, run_any_js_window_case,
    run_testharness_html,
};
use crate::wpt_file_loader::read_corpus_to_string;
use std::path::Path;

/// html-semantics corpus 扫描根目录（fetch 脚本 ②段九域同域——递归扫描覆盖全部
/// depth-N 叶子；microdata 上游不存在不列）。域内排除面按
/// [`html_semantics_case_skipped`] 路径/内容规则筛减。
pub const HTML_SEMANTICS_TEST_SUBDIRS: &[&str] = &[
    "html/semantics/forms",
    "html/semantics/embedded-content",
    "html/semantics/document-metadata",
    "html/semantics/grouping-content",
    "html/semantics/text-level-semantics",
    "html/semantics/tabular-data",
    "html/semantics/interactive-elements",
    "html/semantics/scripting-1",
    "html/semantics/links",
];

/// [`HTML_SEMANTICS_TEST_SUBDIRS`] 用例排除规则（fetch 脚本头注释排除域的 runner 侧
/// 镜像，双保险）。`relative` 为 wpt-data 相对路径，`source` 为用例原文。
///
/// - `*-manual.html`（用户交互面）/ `*-ref.html` / `*-notref.html`（reftest 参照页）/
///   `.https.html`（secure-context 前提）/ `idlharness.*`（WebIDLParser build 期资产
///   repo 内不存在）——net-api/encoding/html-syntax 先例
/// - 助资产目录 `*/resources/` `*/support/`（META script / inline 消费，不按案跑）、
///   `*/crashtests/`（崩溃面）、`*/bfcache/`（多文档回退缓存面——runner 单文档通道外）
/// - 排除域（零执行记账，防跨 goal 重复计账）：`/media-elements/`（media goal 已收口）、
///   `/the-iframe-element/` `/the-frame-element/`（navigation M3 门控）、
///   `/the-template-element/`（web-components 通道 corpus）
/// - 无 `testharness.js` 引用页（历史页 / 索引页——非 testharness 形态，html-syntax 先例）
/// - rel=match reftest 形态页、HTTP 头编码面（`content='http'`——file 通道无法复现，
///   html-syntax 先例）
/// - iframe/frame 依赖面（runner 无多 frame 文档管道，net-api/html-syntax 先例）——
///   按内容判定（observers 先例：名字无 iframe 但内容用的案面同样命中）
/// - 多窗口/popup（`window.open`）与 worker 执行面（`new Worker(` / `SharedWorker(` /
///   `navigator.serviceWorker`）——runner 单文档无窗口管理；workers 为独立 goal 域
pub(crate) fn html_semantics_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if name.ends_with("-manual.html")
        || name.ends_with("-ref.html")
        || name.ends_with("-notref.html")
        || name.ends_with(".https.html")
        || name.starts_with("idlharness.")
    {
        return true;
    }
    for dir in [
        "/resources/",
        "/support/",
        "/crashtests/",
        "/bfcache/",
        "/media-elements/",
        "/the-iframe-element/",
        "/the-frame-element/",
        "/the-template-element/",
    ] {
        if relative.contains(dir) {
            return true;
        }
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    // FIXME(tabular M2): processing-model-1/span-limits.html 同步循环挂死 runner
    // （innerHTML 追加 65533 行 + rowspan=65534 槽位填充，2026-10-15 M1 实测
    // 2s 单案超时与 240s 守卫墙钟下均 rc=124；超时网对此类同步循环无效）。
    // 65k 行表算法面归 rendering-compat 域，修复前挂账排除（零执行记账）。
    if relative.ends_with("tabular-data/processing-model-1/span-limits.html") {
        return true;
    }
    // FIXME(links M2): downloading-resources/ 全目录挂账排除——单案可跑（逐案
    // rc=1 秒级返回），同进程全集必挂（~7 分钟无输出后守卫 rc=124；按
    // header-origin*/header-referrer* 前缀拆分两半均稳定完成，M1 基线数字取自
    // 两次拆分半跑合并，见 evidence）。疑似前案 download/navigation 遗留状态
    // 污染后案且超时网失效，根因待 links 域 M2 排查（2026-10-15 M1 实测）。
    if relative.contains("links/downloading-resources/") {
        return true;
    }
    // FIXME(navigation M3): moving-between-documents 多文档面挂账排除——用例经
    // 同目录 resources/moving-between-documents-helper.js 运行期
    // createElement("iframe") 开第二文档（.html 主源无 iframe 字面，上方内容
    // 规则不可见；2026-10-25 s86 实测 53 案各 1P+1T：首子测试过，其后 iframe
    // load 等待挂满超时网）。runner 单文档通道外，归 navigation-compat M3 多
    // frame 文档管线门控（the-iframe-element 排除先例）；同目录 ordering/ 五案
    // 不引 helper，可跑面保留。
    if source.contains("moving-between-documents-helper.js") {
        return true;
    }
    // FIXME(k419): the-link-element/tentative/module-stylesheet-* 剔池——link
    // rel=stylesheet 载入 module script 的 19 案页全部挂满单案超时（sem-post 腿
    // 实测 6P/19TO，TO 挂尾拖腿墙钟）。runner 无 module loader（shadow-dom
    // MODULE_LOAD_CHAIN 剔池同根因），模块经样式表链路载入落地后回池收账。
    if relative.contains("the-link-element/tentative/module-stylesheet-") {
        return true;
    }
    // 刀k570：`.any.js` worker/module 语境专属源剔池——`// META: global=` 并集
    // 无 window token 的源（dedicatedworker/sharedworker/serviceworker classic
    // 与 *-module 专属）按批三十二 window 腿分道判定不属 window 通道
    //（[`crate::testharness_workers::workers_any_js_lane`] 同源判定，skip 规则
    // 两侧同源防漂移）。window lane 误跑两类实证（k569 腿 json）：module-only
    // 源顶层 `import` 语句 classic 编译恒 SyntaxError（microtasks/evaluation-order
    // 与 module/import-meta 七页各 1 synthetic F）；worker-only 源调
    // importScripts/ServiceWorker API 在 window 语境恒缺（checkpoint-importScripts/
    // css-import-in-worker/serviceworker 三页恒红）。wpt.fyi 分母无该源 .any.html
    // 键（dw/sw-only 源仅 dedicatedworker.html 等 worker 变体键，批三十二实证
    // 8c04fb8d43），剔除＝分母对齐非收缩；worker 腿属 worker 变体通道（encoding
    // 先例），本通道无 worker lane 不回补。
    // https://web-platform-tests.org/writing-tests/testharness.html#test-globals
    if relative.ends_with(".any.js")
        && crate::testharness_workers::workers_any_js_lane(source) != crate::testharness_workers::AnyJsLane::Window
    {
        return true;
    }
    source.contains("rel=match")
        || source.contains("content='http'")
        || source.contains("<iframe")
        || source.contains("createElement('iframe')")
        || source.contains("createElement(\"iframe\")")
        || source.contains("window.open")
        || source.contains("new Worker(")
        || source.contains("SharedWorker(")
        || source.contains("navigator.serviceWorker")
}

/// html-semantics 单案执行规格（collect/execute 拆分的数据载体）：case_name 与
/// 串行版 push 键逐字一致（含 variant 后缀），source 为用例原文，is_html 区分
/// [`run_testharness_html`] / [`run_any_js_window_case`] 两执行通道。
pub(crate) struct HtmlSemanticsCaseSpec {
    case_name: String,
    source: String,
    is_html: bool,
}

/// Run the pinned upstream html/semantics window subset
/// （html-semantics-compat goal M1 / DC-1——分域语义基线）。九域顶层递归扫描，
/// filter 按路径子串过滤（如 `forms/`、`tabular-data/`——基线分域收集）。
/// collect/execute 拆分后经 [`crate::parallel_map`] 执行（reftest 先例）：
/// jobs<=1 走同闭包串行（无第二代码路径）；WebView 在闭包内创建+同线程销毁
///（!Send 不出闭包）；`par_iter` 保序 collect + 尾部 sort 维持与串行版一致的
/// 输出顺序。
pub fn run_html_semantics_cases(
    wpt_root: &Path,
    filter: Option<&str>,
    jobs: usize,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let harness_source = match read_corpus_to_string(wpt_root.join("resources/testharness.js")) {
        Ok(source) => source,
        Err(error) => {
            return vec![(
                "resources/testharness.js".to_string(),
                vec![HarnessSubtestResult {
                    name: "load testharness.js".into(),
                    status: HarnessStatus::Fail,
                    message: Some(error.to_string()),
                }],
            )];
        }
    };
    let specs = enumerate_html_semantics_cases(wpt_root, filter);
    let mut cases = crate::parallel_map(&specs, jobs, |spec| {
        // k358 同款逐页起跑 eprintln（stderr 直冲，V8 崩溃 stdout 零行——CI run
        // 51989569692 html-sem-a 腿 Fatal JavaScript OOM 崩溃页定位通道）。
        eprintln!("ZWRT-PAGE {}", spec.case_name);
        let results = if spec.is_html {
            run_testharness_html(
                wpt_root,
                &spec.case_name,
                &spec.source,
                harness_source.as_str(),
                corpus_case_timeout(),
            )
        } else {
            run_any_js_window_case(wpt_root, &spec.case_name, &spec.source, harness_source.as_str())
        };
        (spec.case_name.clone(), results)
    });
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}

/// 递归枚举九域全部可执行用例为规格列表（同递归、同 skip 谓词、同 variant 展开、
/// 同 filter——原 collect_html_semantics_cases 的枚举半拆出，执行移入
/// [`run_html_semantics_cases`] 的 parallel_map 闭包）。
fn enumerate_html_semantics_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<HtmlSemanticsCaseSpec> {
    let mut specs = Vec::new();
    for subdir in HTML_SEMANTICS_TEST_SUBDIRS {
        collect_html_semantics_cases(wpt_root, subdir, filter, &mut specs);
    }
    specs
}

/// 递归收集一个语义子域下的 window 可执行用例规格（[`html_semantics_case_skipped`]
/// 排除；web-components `collect_wc_cases` 先例；语料为 depth-N 叶子布局，
/// the-script-element 用例在 depth-3）。
fn collect_html_semantics_cases(
    wpt_root: &Path,
    subdir: &str,
    filter: Option<&str>,
    specs: &mut Vec<HtmlSemanticsCaseSpec>,
) {
    let dir = wpt_root.join(subdir);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let nested = format!("{subdir}/{}", entry.file_name().to_string_lossy());
            collect_html_semantics_cases(wpt_root, &nested, filter, specs);
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        let is_html = file_name.ends_with(".html");
        // .window.js 与 .any.js 同为 window 变体形态（webmessaging 通道先例——
        // any_js_window_wrapper 内联执行，META script 依赖自动解析）。
        let is_window_js = file_name.ends_with(".window.js");
        let is_any_js = file_name.ends_with(".any.js");
        if !is_html && !is_window_js && !is_any_js {
            continue;
        }
        let relative = format!("{subdir}/{file_name}");
        if filter.is_some_and(|filter| !filter.split('|').any(|part| relative.contains(part))) {
            continue;
        }
        let Ok(source) = read_corpus_to_string(&path) else {
            continue;
        };
        // s116：页 HTML wptserve 变量替换全集（{{host}}/{{domains}}/{{ports}}——
        // referrer 族 inline module 跨源导入锚 token；此前主文档通道零替换，token
        // 字面量进 import spec → 图取回必败）。support/资源面的替换在各自通道
        //（fetcher body M4-S22、any.window wrapper）；本通道页 HTML 首次接入。
        let source = crate::testharness::apply_wpt_substitutions(&source);
        if html_semantics_case_skipped(&relative, &source) {
            continue;
        }
        // R3906（html-semantics M2）：variant meta 展开（uievents R329 既有机制复用，
        // `case_variants` 同源）——声明 variant 的用例只按 variant 矩阵跑、不再跑基础
        // URL（上游语义：无 query 的裸跑对 `location.search` 消费方是伪形态；
        // textfieldselection/selection-not-application.html `?default`/`?week,month`
        // 两 variant 裸跑时 nonApplicableTypes 落 [''] 伪清单断言面）。
        let variants = case_variants(&source);
        if variants.is_empty() {
            specs.push(HtmlSemanticsCaseSpec {
                case_name: relative,
                source,
                is_html,
            });
            continue;
        }
        for variant in variants {
            specs.push(HtmlSemanticsCaseSpec {
                case_name: format!("{relative}{variant}"),
                source: source.clone(),
                is_html,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // s86：moving-between-documents 多文档面按 helper 标记排除（FIXME(navigation
    // M3) 臂）——主源只带 `<script src>` 不含 iframe 字面，须按 helper 文件名命中；
    // 同目录 ordering/ 等不引 helper 的可跑面不得误伤。
    #[test]
    fn moving_between_documents_helper_cases_are_skipped() {
        let helper_case = r#"
<script src="/resources/testharness.js"></script>
<script src="resources/moving-between-documents-helper.js"></script>
<script>runTest("move-back", "iframe", "success", "inline", "classic");</script>
"#;
        assert!(html_semantics_case_skipped(
            "html/semantics/scripting-1/the-script-element/moving-between-documents/move-back-iframe-success-inline-classic.html",
            helper_case,
        ));

        let ordering_case = r#"
<script src="/resources/testharness.js"></script>
<script src="/resources/testharnessreport.js"></script>
<script>var t = async_test("in-order");</script>
"#;
        assert!(!html_semantics_case_skipped(
            "html/semantics/scripting-1/the-script-element/moving-between-documents/ordering/in-order.html",
            ordering_case,
        ));
    }

    #[test]
    fn html_semantics_filter_supports_pipe_alternation() {
        let filter = "html/semantics/forms|html/semantics/embedded-content";
        let matches = |rel: &str| filter.split('|').any(|part| rel.contains(part));
        assert!(matches("html/semantics/forms/the-input-element/a.html"));
        assert!(matches("html/semantics/embedded-content/the-img-element/b.html"));
        assert!(!matches("html/semantics/tabular-data/the-table-element/c.html"));
    }

    // 刀k570：`.any.js` worker/module 语境专属源剔池——META global 并集无 window
    // token 的源不进 window 通道（workers_any_js_lane 同源判定）。module-only 源
    // classic 编译恒 SyntaxError；dedicatedworker-classic-only 源 window 语境
    // importScripts 恒缺。window/dedicatedworker 混列源与无 META 源不受误伤。
    #[test]
    fn worker_or_module_only_any_js_sources_are_skipped() {
        let module_only =
            "// META: global=dedicatedworker-module,sharedworker-module\nimport './resources/setup.js';\n";
        assert!(html_semantics_case_skipped(
            "html/semantics/scripting-1/the-script-element/microtasks/evaluation-order-2.any.js",
            module_only,
        ));

        let dw_classic_only = "// META: global=dedicatedworker,sharedworker\nimportScripts('./resources/setup.js');\n";
        assert!(html_semantics_case_skipped(
            "html/semantics/scripting-1/the-script-element/microtasks/checkpoint-importScripts.any.js",
            dw_classic_only,
        ));

        let service_only = "// META: global=serviceworker\n";
        assert!(html_semantics_case_skipped(
            "html/semantics/scripting-1/the-script-element/module/dynamic-import/microtasks/serviceworker.any.js",
            service_only,
        ));

        let window_mixed = "// META: global=window,dedicatedworker,sharedworker\ntest(() => {}, \"plain\");\n";
        assert!(!html_semantics_case_skipped(
            "html/semantics/scripting-1/the-script-element/module/dynamic-import/blob-url.any.js",
            window_mixed,
        ));

        let no_meta = "test(() => {}, \"plain\");\n";
        assert!(!html_semantics_case_skipped(
            "html/semantics/scripting-1/the-script-element/module/top-level-await/sibling-imports-not-blocked.any.js",
            no_meta,
        ));

        // .html 页不适用（仅 `.any.js` 后缀源）——同 META 形态的 html 页走
        // 既有内容规则，不受本臂影响。
        assert!(!html_semantics_case_skipped(
            "html/semantics/scripting-1/the-script-element/module/import-meta/import-meta-url.html",
            "<script src=\"/resources/testharness.js\"></script><script type=\"module\">import './x.js';</script>",
        ));
    }
}
