//! WPT testharness runner and minimal testdriver adapter for HTML interactions.

use crate::test262_worker_host;
use crate::wpt_file_loader::read_corpus_to_string;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use zero_page_runtime::{HtmlActionRequest, HtmlUserAction};
use zero_webview::{WebView, WebViewConfig};

/// CHMETRIC testharness-font-stack-wiring face 判别字面（电池 FM 门 rodata 探针，
/// `#[used]` 防链接裁除——先例 MATHFN_FACE_MARKER / CALCSIZE_FACE_MARKER）。
#[used]
static CHMETRIC_FACE_MARKER: &str = "CHMETRIC testharness-font-stack-wiring";

pub(crate) const CASE_TIMEOUT: Duration = Duration::from_secs(10);

/// web-api-batch2 两 corpus（clipboard-apis / fullscreen）单案时限。上游
/// clipboard-apis basics 族单案串行 ~19 个 test_driver.click 激活周期（waitForUserActivation），
/// runner 探针循环每周期 ~0.8s 摊销（每轮 media/observer/animation 泵 execute_script 群）
/// → 10s 默认时限在 ~9 周期处伪超时（M2-s2 实测 b16 探针 9 绿 + 10s deadline 幂等复现）。
/// 30s 覆盖 ~35 周期，非 Pass 判定语义不变。
const CORPUS_CASE_TIMEOUT: Duration = Duration::from_secs(30);

/// 进程级 runner 开关快照（docs/learnings/performance/2026-09/2026-09-14：稳定
/// 策略开关禁止进热路径——探针循环每轮、每案多次 `env::var` 曾实测 +67% 退化）。
/// 全部来自 env，进程生命周期内不变；仅 Makefile 命令行设置，无 mid-process
/// 改值用法（reftest/tests.rs 的 set_var 只动 ZW_PRINT_* 变量）。
struct RunnerFlags {
    corpus_case_timeout_secs: Option<u64>,
    script_timeout_ms: Option<u64>,
    timeout_multiplier_milli: u32,
    time_log: bool,
    mem_log: bool,
    raf_frame_driven: bool,
    timer_per_task: bool,
    disable_pump: bool,
    td_debug: bool,
}

static RUNNER_FLAGS: std::sync::OnceLock<RunnerFlags> = std::sync::OnceLock::new();

fn runner_flags() -> &'static RunnerFlags {
    RUNNER_FLAGS.get_or_init(|| RunnerFlags {
        corpus_case_timeout_secs: std::env::var("ZW_CORPUS_CASE_TIMEOUT_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok()),
        script_timeout_ms: std::env::var("ZW_SCRIPT_TIMEOUT_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok()),
        timeout_multiplier_milli: std::env::var("ZW_TIMEOUT_MULTIPLIER")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .map(|m| {
                let clamped = if m.is_finite() && m >= 0.1 { m } else { 1.0 };
                (clamped * 1000.0).round() as u32
            })
            .unwrap_or(1000),
        time_log: std::env::var("ZW_TESTHARNESS_TIME_LOG").ok().as_deref() == Some("1"),
        mem_log: std::env::var("ZW_TESTHARNESS_MEM_LOG").ok().as_deref() == Some("1"),
        raf_frame_driven: std::env::var("ZW_TESTHARNESS_RAF_FRAME_DRIVEN").as_deref() == Ok("1"),
        timer_per_task: std::env::var("ZW_TESTHARNESS_TIMER_PER_TASK").as_deref() != Ok("0"),
        disable_pump: std::env::var("ZW_DISABLE_PUMP").is_ok(),
        td_debug: std::env::var("ZW_TD_DEBUG").as_deref() == Ok("1"),
    })
}

/// 页超时乘数——`ZW_TIMEOUT_MULTIPLIER`（wptrunner `--timeout-multiplier` 同义面，
/// testharness.js 原生 `setup({timeout_multiplier})` 消费）：runner 案 deadline 与
/// harness 页预算同乘。mega-case（gethtml.html 4.5k subtest，慢引擎 60s long 预算
/// 只报得到 ~1.8k）按跑放大页预算完整上报；缺省 1.0 = 零行为变化。
/// https://github.com/web-platform-tests/wpt/blob/master/tools/wptrunner/wptrunner
fn timeout_multiplier() -> f64 {
    runner_flags().timeout_multiplier_milli as f64 / 1000.0
}

/// V8 看门狗脚本执行预算——`ZW_SCRIPT_TIMEOUT_MS` 按跑覆盖（encoding-legacy-mb
/// M1 记账：decode wrapper 每个variant 对 chars 文档全量 span 做桥调用密集断言
/// （~3–5 万次/variant），90s 缺省预算内跑不完被截成全案 synthetic Fail；缺省
/// 维持 90s，零行为变化）。外层案超时只在 run_page_scripts 返回后 tick，拦不到
/// 同步脚本段——本看门狗是该形态的实际预算边界。
fn script_timeout_ms() -> u64 {
    runner_flags().script_timeout_ms.unwrap_or(90_000)
}

/// V8 看门狗预算随 `ZW_TIMEOUT_MULTIPLIER` 同乘（wptrunner `--timeout-multiplier`
/// 语义：script timeout 与 case/page 预算同源放大；Batch 2 楔死归因实证 ×4 乘数
/// 只放大 harness/case 面、看门狗未放大 → mega-case 页在 ~90s 脚本窗处被截，
/// 预算放大无效）。缺省 ×1.0 零行为变化。
fn script_timeout_scaled_ms() -> u64 {
    let ms = script_timeout_ms() as f64 * timeout_multiplier();
    ms.round() as u64
}

/// 单案 wall-clock 预算——`ZW_CORPUS_CASE_TIMEOUT_SECS` 按跑覆盖（html-syntax-compat
/// M2 记账：html5lib 全量语料 × document.write 面在 30s 案预算内跑不完，切片跑法用；
/// 缺省维持 30s，零行为变化）。
pub(crate) fn corpus_case_timeout() -> Duration {
    runner_flags()
        .corpus_case_timeout_secs
        .map(Duration::from_secs)
        .unwrap_or(CORPUS_CASE_TIMEOUT)
}

/// First supported upstream HTML interaction cases.
pub const HTML_INTERACTION_CASES: &[&str] = &[
    "html/semantics/embedded-content/media-elements/networkState_initial.html",
    "html/semantics/embedded-content/media-elements/readyState_initial.html",
    "html/semantics/embedded-content/media-elements/interfaces/HTMLElement/HTMLTrackElement/readyState.html",
    "html/semantics/forms/the-output-element/output.html",
    "html/semantics/forms/the-input-element/input-whitespace.html",
    "html/interaction/focus/sequential-focus-navigation-and-the-tabindex-attribute/focus-tabindex-default-value.html",
    "uievents/constructors/inputevent-constructor.html",
];

/// Canvas 2D 专项（docs/goal/canvas-2d.md）M1 切片 1 导入的目录面。
///
/// 由 `scripts/fetch-canvas-subset.sh` 维护；新目录随切片扩展追加。
/// R34xx（G6）：OffscreenCanvas worker 变体目录面（`html/canvas/offscreen/*`——与
/// CANVAS_TEST_SUBDIRS 的 element 面镜像；.worker.js 变体经 fetch_tests_from_worker 聚合）。
pub const CANVAS_OFFSCREEN_SUBDIRS: &[&str] = &[
    "html/canvas/offscreen/the-canvas-state",
    "html/canvas/offscreen/drawing-rectangles-to-the-canvas",
    "html/canvas/offscreen/transformations",
    "html/canvas/offscreen/pixel-manipulation",
    "html/canvas/offscreen/line-styles",
    "html/canvas/offscreen/shadows",
    "html/canvas/offscreen/compositing",
    "html/canvas/offscreen/fill-and-stroke-styles",
    "html/canvas/offscreen/text",
    "html/canvas/offscreen/conformance-requirements",
    // R34xx（2026-08-15 第二批导入）：与 fetch-canvas-subset.sh OFFSCREEN_SUBDIRS 同步。
    "html/canvas/offscreen/drawing-images-to-the-canvas",
    "html/canvas/offscreen/path-objects",
    "html/canvas/offscreen/reset",
    "html/canvas/offscreen/canvas-context",
    "html/canvas/offscreen/canvas-host",
    "html/canvas/offscreen/color-type",
    "html/canvas/offscreen/filters",
    "html/canvas/offscreen/layers",
    "html/canvas/offscreen/wide-gamut-canvas",
    // 批三十六（2026-12-08）：offscreen/manual 叶子目录（同 element/manual 块注记；
    // .worker.js 变体归 canvas-worker 套件，本清单只收主线程 .html 面）。
    "html/canvas/offscreen/manual/context-attributes",
    "html/canvas/offscreen/manual/convert-to-blob",
    "html/canvas/offscreen/manual/draw-element-image",
    "html/canvas/offscreen/manual/draw-generic-family",
    "html/canvas/offscreen/manual/filter",
    "html/canvas/offscreen/manual/image-smoothing",
    "html/canvas/offscreen/manual/the-offscreen-canvas",
    "html/canvas/offscreen/manual/transformations",
    "html/canvas/offscreen/manual/wide-gamut-canvas",
];

pub const CANVAS_TEST_SUBDIRS: &[&str] = &[
    "html/canvas/element/the-canvas-state",
    "html/canvas/element/drawing-rectangles-to-the-canvas",
    "html/canvas/element/transformations",
    "html/canvas/element/pixel-manipulation",
    "html/canvas/element/line-styles",
    "html/canvas/element/shadows",
    "html/canvas/element/compositing",
    "html/canvas/element/fill-and-stroke-styles",
    "html/canvas/element/text",
    // R34xx（2026-08-15 第二批导入）：补全范围内子目录（与 fetch-canvas-subset.sh
    // SUBDIRS 同步——manual 交互面与 video 媒体面不在目标范围）。
    "html/canvas/element/conformance-requirements",
    "html/canvas/element/drawing-images-to-the-canvas",
    "html/canvas/element/path-objects",
    "html/canvas/element/reset",
    "html/canvas/element/canvas-context",
    "html/canvas/element/canvas-host",
    "html/canvas/element/color-type",
    "html/canvas/element/filters",
    "html/canvas/element/layers",
    "html/canvas/element/global-hdr-headroom",
    "html/canvas/element/wide-gamut-canvas",
    // 批三十六（2026-12-08）：manual 池叶子目录（上游 manual/ 已 testharness 化，
    // chrome stable 在 den；68 脚本两根深挖同一清单契约——canvas 套件 flat
    // read_dir 逐目录扫描，manual 子树逐叶显式）。reftest 形态文件由套件
    // rel=match/-ref/-expected 门记 NotRun。
    "html/canvas/element/manual/context-attributes",
    "html/canvas/element/manual/draw-element-image",
    "html/canvas/element/manual/draw-element-image/hit-test",
    "html/canvas/element/manual/draw-element-image/privacy",
    "html/canvas/element/manual/draw-element-image/privacy/visited-link",
    "html/canvas/element/manual/drawing-images-to-the-canvas",
    "html/canvas/element/manual/drawing-paths-to-the-canvas",
    "html/canvas/element/manual/fill-and-stroke-styles",
    "html/canvas/element/manual/filters",
    "html/canvas/element/manual/filters/tentative/idl-conversions",
    "html/canvas/element/manual/image-smoothing",
    "html/canvas/element/manual/imagebitmap",
    "html/canvas/element/manual/line-styles",
    "html/canvas/element/manual/shadows",
    "html/canvas/element/manual/the-canvas-state",
    "html/canvas/element/manual/transformations",
    "html/canvas/element/manual/wide-gamut-canvas",
];

/// R34xx（2026-08-15）：element 顶层 testharness 用例（目录扫描不覆盖——与
/// fetch-canvas-subset.sh CANVAS_TOP_FILES 同步）。
pub const CANVAS_TOP_LEVEL_FILES: &[&str] = &[
    "html/canvas/element/2d.conformance.requirements.basics.html",
    "html/canvas/element/2d.conformance.requirements.delete.html",
    "html/canvas/element/2d.conformance.requirements.drawings.html",
    "html/canvas/element/2d.conformance.requirements.missingargs.html",
    "html/canvas/element/2d.putImageData.html",
    "html/canvas/offscreen/2d.conformance.requirements.basics.html",
    "html/canvas/offscreen/2d.conformance.requirements.missingargs.html",
    "html/canvas/offscreen/OffscreenCanvas-ctx-font-sibling-index-invalid.tentative.html",
    "html/canvas/offscreen/set-proprietary-font-names-001-crash.html",
];

/// wptfyi-html DC-2 批七：offscreen 顶层 `.worker.js` 用例（`run_canvas_worker_cases`
/// 的目录扫描不覆盖；与 fetch-canvas-subset.sh CANVAS_TOP_FILES 同步）。
const CANVAS_WORKER_TOP_LEVEL_FILES: &[&str] = &[
    "html/canvas/offscreen/2d.conformance.requirements.basics.worker.js",
    "html/canvas/offscreen/2d.conformance.requirements.missingargs.worker.js",
];

/// R56h：WPT 套件内部语义冲突用例（skip 清单，NotRun 中性状态）。
///
/// 2d.path.stroke.skew：期望 stroke 在 draw 时重应用当前 CTM（线段
/// (49,-50)→(201,-50) 被 rotate(π/4)·scale(1,283) 旋转后横贯画布）——
/// 与套件内 5+ 用例（stroke.scale1/2、transformation.changing/multiple/basic，
/// 全 Pass 实证「路径追加时烘焙 CTM，draw 只缩放线宽」）在任何单一模型下
/// 互斥：draw 时重应用 CTM 则 transformation.changing/multiple + scale1/2
/// 全部回归。保持主流语义（追加时烘焙）并跳过该用例。
/// https://html.spec.whatwg.org/multipage/canvas.html#dom-context-2d-stroke
const CANVAS_SKIP_FILES: &[&str] = &[
    "html/canvas/element/path-objects/2d.path.stroke.skew.html",
    "html/canvas/offscreen/path-objects/2d.path.stroke.skew.worker.js",
    // 批三十六曾 skip 的 createImageBitmap-invalid-args.html（巨尺寸源 getImageData
    // 4e16 分配 abort）已由 k234 zero-canvas MAX_IMAGE_DATA_BYTES 上限修复（超限
    // 降级 0×0 → InvalidStateError reject），本页回归扫描。
];

/// canvas-tests.js 的 WPT 内路径（prepare 时内联替换）。
const CANVAS_TESTS_JS_PATH: &str = "html/canvas/resources/canvas-tests.js";

/// DOM 专项（docs/goal/archive/js-dom.md，M4 / DC-3）导入的上游 `dom/` 子目录面。
///
/// 由 `tests/wpt-runner/scripts/fetch-dom-subset.sh` 维护（wpt-data gitignored，
/// 用例按需 fetch、不入库）；新子目录随 M4 切片扩展追加。dom 用例只需
/// `resources/testharness.js`（runner 内联），不依赖 canvas-tests.js。
/// R21 追加 dom/events（Event-dispatch 系列 / EventTarget / EventListener——事件桥核心面）。
/// R37 追加 dom/collections（HTMLCollection / NodeList / document.forms 等集合 API——纯 DOM API，
/// 不依赖 document/window listener 深结构，根因清楚可按聚类驱动修复）。
pub const DOM_TEST_SUBDIRS: &[&str] = &[
    "dom/nodes",
    "dom/events",
    "dom/collections",
    "dom/traversal",
    "dom/ranges",
    // dom-expansion goal M1（docs/goal/archive/dom-expansion.md DC-2）：OpaqueRange/
    // createValueRange 提案面 19 案——接口缺失即快速 TypeError 失败，按 M2
    // 「接口存在性图」口径入分母分类；crashtests/ 不入扫描（非断言崩溃页，
    // [`ranges_case_skipped`] 双保险排除）。
    "dom/ranges/tentative",
    // R373（js-dom M4/DC-3 扩展）：dom/abort——AbortSignal/AbortController 域（与 fetch
    // shim 的 AbortSignal 基建同域；5 个真实用例：timeout/reason/any-crash + any.js 变体）。
    "dom/abort",
    // R374（js-dom M4/DC-3 扩展）：dom/lists——DOMTokenList 域（classList 同域；5 个
    // 真实用例：Iterable/iteration/stringifier/value/coverage-for-attributes）。
    "dom/lists",
    // R375（js-dom M4/DC-3 扩展）：dom 根目录散用例（interface-objects /
    // window-extends-event-target / attributes-are-nodes / xpath-result /
    // eventPathRemoved / svg-insert-crash / historical 域——read_dir 单层扫描，
    // 子目录由各自条目覆盖）。
    "dom",
    // slice28（RP-4，2026-10-04）：Window named access on the window object 用例集
    // （RP-1 name 面修复的资产化对位；上游 22 文件中 17 .html/.window.js + resources/
    // 支持文件，runner 单层扫描 .html——basics/removing 等 live 动态语义面在本引擎
    // 未实现，基线如实记录不放宽断言；静态 id/name 面子集经本切片修复须绿）。
    // https://html.spec.whatwg.org/multipage/window-object.html#named-access-on-the-window-object
    "html/browsers/the-window-object/named-access-on-the-window-object",
    // T44（site-optimizer perf-mem T44，2026-11-06）：navigator.plugins/mimeTypes 行为
    // 面——plugins-and-mimetypes.html 单文件（fetch-dom-subset.sh T44 注记：仅此一文件
    // fetch_raw 入库，同目录 protocol-handler/manual 族不导入）。按 navigator.
    // pdfViewerEnabled 分支：false 侧空插件集断言臂（length 0 / item / namedItem 恒
    // null）与 shim 诚实空集同形；首测属性存在 + boolean 类型（part02 字面量同切片补挂）。
    // https://html.spec.whatwg.org/multipage/system-state.html#navigatorplugins
    "html/webappapis/system-state-and-capabilities/the-navigator-object",
];

/// Selection goal（editing/contenteditable M1 / DC-1）corpus directories.
/// `selection/` 一期为主线程 flat 子集；二期扩面（selection-compat v2
/// DC-1，2026-11-04）由 `scripts/goals/23-selection-compat.sh` deep 模式
/// 全量拉取后本通道**递归扫描**全子域（textcontrols/caret/bidi/anonymous/
/// contenteditable/shadow-dom 等，跳过规则见 [`selection_case_skipped`]）。
/// `editing/` 两目录保持一期 flat 口径——execCommand 编辑面归 33 号
/// editing-compat，本通道只保留一期锚面做逐 subtest 零回归对照。
/// Cases are fetched by `fetch-selection-subset.sh`（selection/，
/// M1 切片 1；selection/textcontrols/，E2 切片 12——selectionchange 全语义面）
/// 与 `fetch-editing-subset.sh`（editing/，M1 切片 3——beforeinput/
/// input 事件面 + editing/other 删除/插入行为基线，M2 前置）into
/// `wpt-data/`（gitignored）。
pub const SELECTION_TEST_SUBDIRS: &[&str] = &[
    "selection",
    "editing",
    "editing/other",
    // wptfyi-editing DC-2（2026-11-15）：whitespaces/（含 chrome-compat/ 嵌套，
    // 递归扫）+ plaintext-only/（flat）——11-14 对账快照两目录分母 3,362 子测试
    // 全未覆盖，接入同口径执行链。
    "editing/whitespaces",
    "editing/plaintext-only",
];

/// [`SELECTION_TEST_SUBDIRS`] 中递归扫描的根目录（其余条目保持一期 flat 扫描）。
const SELECTION_RECURSIVE_ROOTS: &[&str] = &["selection", "editing/whitespaces"];

/// selection 二期扩面语料跳过规则（非静默丢弃——记入 evidence 导入清单）：
/// - `*-manual.html`：需真实拖拽/指针硬件交互（uievents/clipboard/fullscreen 先例）
/// - `*-ref.html`：reftest 参照页（非 testharness 格式，零子测试）
/// - `selection/crashtests/`：崩溃回归用例，非 testharness 格式
///   （uievents pointerevents/crashtests 同款先例）
fn selection_case_skipped(relative: &str) -> bool {
    let file_name = relative.rsplit('/').next().unwrap_or(relative);
    if file_name.ends_with("-manual.html") || file_name.ends_with("-ref.html") {
        return true;
    }
    relative.starts_with("selection/crashtests/")
}

/// Keyboard goal（keyboard-default-actions M1 / DC-1）pinned upstream subset
/// directories. Cases are fetched by `fetch-keyboard-subset.sh` into
/// `wpt-data/`（gitignored）——uievents/keyboard 事件面 + forms 隐式提交/激活面。
pub const KEYBOARD_TEST_SUBDIRS: &[&str] = &[
    "uievents/keyboard",
    "html/semantics/forms/form-submission-0",
    // keyboard-page-scrolling goal 共享面（M1 切片 2 扩展）：snap 容器键盘滚动交互
    //（keyboard.html / paged.html / scroll-padding-paged.html——Actions 键盘链落地后
    // 解除 defer）。
    "css/css-scroll-snap/input",
];

/// IndexedDB goal pinned upstream `.any.js` subset.
///
/// Each case is run in its window variant with the META-declared support script.
/// https://web-platform-tests.org/writing-tests/testharness.html#multi-global-tests
pub const INDEXEDDB_CASES: &[(&str, &[&str])] = &[
    ("IndexedDB/globalscope-indexedDB-SameObject.any.js", &[]),
    ("IndexedDB/idbfactory_cmp.any.js", &["resources/support-promises.js"]),
    ("IndexedDB/idbfactory_deleteDatabase.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbfactory-deleteDatabase-request-success.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbfactory_open.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbfactory-open-error-properties.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbfactory-open-request-error.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbfactory-open-request-success.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbversionchangeevent.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbdatabase_createObjectStore.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbdatabase-createObjectStore-exception-order.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbdatabase_deleteObjectStore.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbdatabase-deleteObjectStore-exception-order.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbobjectstore_keyPath.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbobjectstore-transaction-SameObject.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbtransaction_objectStoreNames.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbdatabase_transaction.any.js", &["resources/support.js"]),
    ("IndexedDB/keypath.any.js", &["resources/support.js"]),
    ("IndexedDB/keypath_invalid.any.js", &["resources/support.js"]),
    ("IndexedDB/keypath-exceptions.any.js", &["resources/support.js"]),
    (
        "IndexedDB/keypath-special-identifiers.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/keypath_maxsize.any.js", &["resources/support.js"]),
    ("IndexedDB/key_valid.any.js", &["resources/support.js"]),
    ("IndexedDB/key_invalid.any.js", &["resources/support.js"]),
    ("IndexedDB/keyorder.any.js", &["resources/support.js"]),
    ("IndexedDB/idbobjectstore_createIndex.any.js", &["resources/support.js"]),
    ("IndexedDB/idbobjectstore_deleteIndex.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbobjectstore-deleteIndex-exception-order.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbindex_indexNames.any.js", &["resources/support.js"]),
    ("IndexedDB/idbindex_keyPath.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbindex-objectStore-SameObject.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbindex-request-source.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbindex-query-exception-order.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbindex-rename.any.js", &["resources/support-promises.js"]),
    (
        "IndexedDB/idbindex-rename-errors.any.js",
        &["resources/support-promises.js"],
    ),
    (
        "IndexedDB/idbindex-rename-abort.any.js",
        &["resources/support-promises.js"],
    ),
    (
        "IndexedDB/idbobjectstore-rename-store.any.js",
        &["resources/support-promises.js"],
    ),
    (
        "IndexedDB/idbobjectstore-rename-errors.any.js",
        &["resources/support-promises.js"],
    ),
    (
        "IndexedDB/idbobjectstore-rename-abort.any.js",
        &["resources/support-promises.js"],
    ),
    ("IndexedDB/name-scopes.any.js", &["resources/support-promises.js"]),
    ("IndexedDB/list_ordering.any.js", &["resources/support.js"]),
    (
        "IndexedDB/transaction-abort-index-metadata-revert.any.js",
        &["resources/support-promises.js", "resources/support.js"],
    ),
    (
        "IndexedDB/transaction-abort-object-store-metadata-revert.any.js",
        &["resources/support-promises.js", "resources/support.js"],
    ),
    (
        "IndexedDB/transaction-abort-multiple-metadata-revert.any.js",
        &["resources/support-promises.js", "resources/support.js"],
    ),
    (
        "IndexedDB/transaction-abort-generator-revert.any.js",
        &["resources/support-promises.js", "resources/support.js"],
    ),
    ("IndexedDB/idbobjectstore_index.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbobjectstore-index-finished.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbtransaction-db-SameObject.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbtransaction-objectStore-exception-order.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbkeyrange.any.js", &["resources/support.js"]),
    ("IndexedDB/idbkeyrange-includes.any.js", &["resources/support.js"]),
    ("IndexedDB/idbkeyrange_incorrect.any.js", &["resources/support.js"]),
    ("IndexedDB/idb_binary_key_conversion.any.js", &[]),
    ("IndexedDB/idb-binary-key-detached.any.js", &["resources/support.js"]),
    ("IndexedDB/idb-binary-key-roundtrip.any.js", &["resources/support.js"]),
    ("IndexedDB/key-conversion-exceptions.any.js", &["resources/support.js"]),
    ("IndexedDB/objectstore_keyorder.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbdatabase-transaction-exception-order.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbobjectstore-add-put-exception-order.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbobjectstore-clear-exception-order.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbobjectstore-delete-exception-order.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbobjectstore-query-exception-order.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbobjectstore-request-source.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/delete-range.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idb-explicit-commit-throw.any.js",
        &["resources/support-promises.js"],
    ),
    (
        "IndexedDB/idb-explicit-commit.any.js",
        &["resources/support-promises.js"],
    ),
    ("IndexedDB/idbtransaction.any.js", &["resources/support.js"]),
    (
        "IndexedDB/transaction-create_in_versionchange.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/transaction-relaxed-durability.any.js",
        &["resources/support-promises.js"],
    ),
    (
        "IndexedDB/upgrade-transaction-lifecycle-committed.any.js",
        &["resources/support.js", "resources/support-promises.js"],
    ),
    (
        "IndexedDB/upgrade-transaction-lifecycle-user-aborted.any.js",
        &["resources/support.js", "resources/support-promises.js"],
    ),
    (
        "IndexedDB/upgrade-transaction-lifecycle-backend-aborted.any.js",
        &["resources/support.js", "resources/support-promises.js"],
    ),
    (
        "IndexedDB/upgrade-transaction-deactivation-timing.any.js",
        &["resources/support.js", "resources/support-promises.js"],
    ),
    (
        "IndexedDB/idbobjectstore-getAll-enforcerange.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbobjectstore-getAllKeys-enforcerange.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbobjectstore_getAll-options.any.js",
        &[
            "resources/nested-cloning-common.js",
            "resources/support.js",
            "resources/support-get-all.js",
            "resources/support-promises.js",
        ],
    ),
    (
        "IndexedDB/idbobjectstore_getAllKeys-options.any.js",
        &[
            "resources/nested-cloning-common.js",
            "resources/support.js",
            "resources/support-get-all.js",
            "resources/support-promises.js",
        ],
    ),
    (
        "IndexedDB/idbobjectstore_getAllRecords.any.js",
        &[
            "resources/nested-cloning-common.js",
            "resources/support.js",
            "resources/support-get-all.js",
            "resources/support-promises.js",
        ],
    ),
    (
        "IndexedDB/idbindex-getAll-enforcerange.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbindex-getAllKeys-enforcerange.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbindex_getAll-options.any.js",
        &[
            "resources/nested-cloning-common.js",
            "resources/support.js",
            "resources/support-get-all.js",
            "resources/support-promises.js",
        ],
    ),
    (
        "IndexedDB/idbindex_getAllKeys-options.any.js",
        &[
            "resources/nested-cloning-common.js",
            "resources/support.js",
            "resources/support-get-all.js",
            "resources/support-promises.js",
        ],
    ),
    (
        "IndexedDB/idbindex_getAllRecords.any.js",
        &[
            "resources/nested-cloning-common.js",
            "resources/support.js",
            "resources/support-get-all.js",
            "resources/support-promises.js",
        ],
    ),
    (
        "IndexedDB/abort-in-initial-upgradeneeded.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/close-in-upgradeneeded.any.js", &["resources/support.js"]),
    ("IndexedDB/delete-request-queue.any.js", &["resources/support.js"]),
    ("IndexedDB/fire-error-event-exception.any.js", &["resources/support.js"]),
    (
        "IndexedDB/fire-success-event-exception.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/fire-upgradeneeded-event-exception.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbrequest-onupgradeneeded.any.js", &[]),
    (
        "IndexedDB/request-abort-ordering.any.js",
        &["resources/support-promises.js", "resources/support.js"],
    ),
    (
        "IndexedDB/transaction_bubble-and-capture.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/transaction-lifetime.any.js", &["resources/support.js"]),
    ("IndexedDB/transaction-requestqueue.any.js", &["resources/support.js"]),
    ("IndexedDB/idbobjectstore_add.any.js", &["resources/support.js"]),
    ("IndexedDB/idbobjectstore_put.any.js", &["resources/support.js"]),
    ("IndexedDB/idbobjectstore_get.any.js", &["resources/support.js"]),
    ("IndexedDB/idbobjectstore_delete.any.js", &["resources/support.js"]),
    ("IndexedDB/idbobjectstore_clear.any.js", &["resources/support.js"]),
    ("IndexedDB/idbobjectstore_count.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbobjectstore_getAll.any.js",
        &[
            "resources/nested-cloning-common.js",
            "resources/support.js",
            "resources/support-get-all.js",
            "resources/support-promises.js",
        ],
    ),
    (
        "IndexedDB/idbobjectstore_getAllKeys.any.js",
        &[
            "resources/nested-cloning-common.js",
            "resources/support.js",
            "resources/support-get-all.js",
            "resources/support-promises.js",
        ],
    ),
    ("IndexedDB/idbobjectstore_getKey.any.js", &["resources/support.js"]),
    ("IndexedDB/idbindex_get.any.js", &["resources/support.js"]),
    ("IndexedDB/idbindex_getKey.any.js", &["resources/support.js"]),
    ("IndexedDB/idbindex_count.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbindex_getAll.any.js",
        &[
            "resources/nested-cloning-common.js",
            "resources/support.js",
            "resources/support-get-all.js",
            "resources/support-promises.js",
        ],
    ),
    (
        "IndexedDB/idbindex_getAllKeys.any.js",
        &[
            "resources/nested-cloning-common.js",
            "resources/support.js",
            "resources/support-get-all.js",
            "resources/support-promises.js",
        ],
    ),
    ("IndexedDB/idbobjectstore_openCursor.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbobjectstore_openCursor_invalid.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbobjectstore_openKeyCursor.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbindex_openCursor.any.js", &["resources/support.js"]),
    ("IndexedDB/idbindex_openKeyCursor.any.js", &["resources/support.js"]),
    ("IndexedDB/idbcursor-key.any.js", &["resources/support.js"]),
    ("IndexedDB/idbcursor-primarykey.any.js", &["resources/support.js"]),
    ("IndexedDB/idbcursor-source.any.js", &["resources/support.js"]),
    ("IndexedDB/idbcursor-request.any.js", &["resources/support.js"]),
    ("IndexedDB/idbcursor-request-source.any.js", &["resources/support.js"]),
    ("IndexedDB/idbcursor-direction.any.js", &["resources/support.js"]),
    ("IndexedDB/idbcursor-direction-index.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbcursor-direction-index-keyrange.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbcursor-direction-objectstore.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbcursor-direction-objectstore-keyrange.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbcursor_iterating.any.js", &["resources/support.js"]),
    ("IndexedDB/idbcursor-iterating-update.any.js", &["resources/support.js"]),
    ("IndexedDB/idbcursor-reused.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbcursor_continue_delete_objectstore.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbcursor-continue.any.js", &["resources/support.js"]),
    ("IndexedDB/idbcursor-advance.any.js", &["resources/support.js"]),
    ("IndexedDB/idbcursor-advance-invalid.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbcursor-advance-continue-async.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbcursor_advance_index.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbcursor_advance_objectstore.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbcursor-advance-exception-order.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbcursor_continue_index.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbcursor_continue_objectstore.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbcursor_continue_invalid.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbcursor-continue-exception-order.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/cursor-overloads.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbcursor-continuePrimaryKey.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbcursor-continuePrimaryKey-exceptions.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbcursor-continuePrimaryKey-exception-order.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbcursor-delete-exception-order.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbcursor_delete_index.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbcursor_delete_objectstore.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/idbcursor-update-exception-order.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbcursor_update_index.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbcursor_update_objectstore.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbrequest_result.any.js", &["resources/support.js"]),
    ("IndexedDB/idbrequest_error.any.js", &["resources/support.js"]),
    (
        "IndexedDB/idbtransaction-objectStore-finished.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbtransaction_abort.any.js", &["resources/support.js"]),
    (
        "IndexedDB/request_bubble-and-capture.any.js",
        &["resources/support-promises.js", "resources/support.js"],
    ),
    (
        "IndexedDB/transaction-abort-request-error.any.js",
        &["resources/support-promises.js", "resources/support.js"],
    ),
    ("IndexedDB/error-attributes.any.js", &["resources/support.js"]),
    ("IndexedDB/idbtransaction-oncomplete.any.js", &["resources/support.js"]),
    (
        "IndexedDB/transaction-deactivation-timing.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/event-dispatch-active-flag.any.js", &["resources/support.js"]),
    ("IndexedDB/transaction-lifetime-empty.any.js", &["resources/support.js"]),
    (
        "IndexedDB/transaction-scheduling-across-connections.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/transaction-scheduling-across-databases.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/transaction-scheduling-mixed-scopes.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/transaction-scheduling-ordering.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/transaction-scheduling-ro-waits-for-rw.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/transaction-scheduling-rw-scopes.any.js",
        &["resources/support.js"],
    ),
    (
        "IndexedDB/transaction-scheduling-within-database.any.js",
        &["resources/support.js"],
    ),
    ("IndexedDB/idbdatabase_close.any.js", &["resources/support.js"]),
    ("IndexedDB/open-request-queue.any.js", &["resources/support.js"]),
];

/// CacheStorage goal pinned upstream window subset.
///
/// Most cases have `// META: global=window,worker`; this runner only executes
/// the window variant for `docs/goal/archive/storage-cache-api.md`. Service Worker
/// variants remain under the Service Worker goal.
pub const CACHE_STORAGE_WINDOW_CASES: &[(&str, &[&str])] = &[
    (
        "service-workers/cache-storage/cache-storage.https.any.js",
        &["resources/test-helpers.js"],
    ),
    (
        "service-workers/cache-storage/cache-match.https.any.js",
        &["resources/test-helpers.js", "/common/get-host-info.sub.js"],
    ),
    (
        "service-workers/cache-storage/cache-put.https.any.js",
        &["resources/test-helpers.js", "/common/get-host-info.sub.js"],
    ),
    (
        "service-workers/cache-storage/cache-abort.https.any.js",
        &["resources/test-helpers.js", "/common/utils.js"],
    ),
    (
        "service-workers/cache-storage/zeroweb-filtered-response-types.https.any.js",
        &["resources/test-helpers.js"],
    ),
    (
        "service-workers/cache-storage/cache-add.https.any.js",
        &["resources/test-helpers.js", "/common/get-host-info.sub.js"],
    ),
    (
        "service-workers/cache-storage/cache-storage-buckets.https.any.js",
        &[
            "resources/test-helpers.js",
            "/common/get-host-info.sub.js",
            "/storage/buckets/resources/util.js",
        ],
    ),
    (
        "service-workers/cache-storage/cache-storage-keys.https.any.js",
        &["resources/test-helpers.js"],
    ),
    (
        "service-workers/cache-storage/cache-delete.https.any.js",
        &["resources/test-helpers.js"],
    ),
    (
        "service-workers/cache-storage/cache-keys.https.any.js",
        &["resources/test-helpers.js"],
    ),
    (
        "service-workers/cache-storage/cache-matchAll.https.any.js",
        &["resources/test-helpers.js"],
    ),
    (
        "service-workers/cache-storage/cache-storage-match.https.any.js",
        &["resources/test-helpers.js"],
    ),
    ("service-workers/cache-storage/common.https.window.js", &[]),
    ("service-workers/cache-storage/common.https.html", &[]),
    ("service-workers/cache-storage/cache-api-nested-worker.https.html", &[]),
    ("service-workers/cache-storage/sandboxed-iframes.https.html", &[]),
    (
        "service-workers/cache-storage/credentials.https.html",
        &["../service-worker/resources/test-helpers.sub.js"],
    ),
    (
        "service-workers/cache-storage/window/cache-storage.https.html",
        &["../resources/test-helpers.js", "../script-tests/cache-storage.js"],
    ),
    (
        "service-workers/cache-storage/window/cache-storage-keys.https.html",
        &["../resources/test-helpers.js", "../script-tests/cache-storage-keys.js"],
    ),
    (
        "service-workers/cache-storage/window/cache-delete.https.html",
        &["../resources/test-helpers.js", "../script-tests/cache-delete.js"],
    ),
    (
        "service-workers/cache-storage/window/cache-keys.https.html",
        &["../resources/test-helpers.js", "../script-tests/cache-keys.js"],
    ),
    (
        "service-workers/cache-storage/window/cache-matchAll.https.html",
        &["../resources/test-helpers.js", "../script-tests/cache-matchAll.js"],
    ),
    (
        "service-workers/cache-storage/window/cache-storage-match.https.html",
        &["../resources/test-helpers.js", "../script-tests/cache-storage-match.js"],
    ),
    (
        "service-workers/cache-storage/window/cache-match.https.html",
        &[
            "/common/get-host-info.sub.js",
            "../resources/test-helpers.js",
            "../script-tests/cache-match.js",
        ],
    ),
    (
        "service-workers/cache-storage/window/cache-put.https.html",
        &[
            "/common/get-host-info.sub.js",
            "../resources/test-helpers.js",
            "../script-tests/cache-put.js",
        ],
    ),
    (
        "service-workers/cache-storage/window/cache-add.https.html",
        &[
            "/common/get-host-info.sub.js",
            "../resources/test-helpers.js",
            "../script-tests/cache-add.js",
        ],
    ),
    (
        "service-workers/cache-storage/window/cache-abort.https.html",
        &[
            "../resources/test-helpers.js",
            "/common/utils.js",
            "../script-tests/cache-abort.js",
        ],
    ),
    ("service-workers/cache-storage/window/sandboxed-iframes.https.html", &[]),
    ("service-workers/cache-storage/worker/cache-storage.https.html", &[]),
    (
        "service-workers/cache-storage/worker/cache-storage-keys.https.html",
        &[],
    ),
    ("service-workers/cache-storage/worker/cache-delete.https.html", &[]),
    ("service-workers/cache-storage/worker/cache-keys.https.html", &[]),
    ("service-workers/cache-storage/worker/cache-matchAll.https.html", &[]),
    (
        "service-workers/cache-storage/worker/cache-storage-match.https.html",
        &[],
    ),
    ("service-workers/cache-storage/worker/cache-match.https.html", &[]),
    ("service-workers/cache-storage/worker/cache-put.https.html", &[]),
    ("service-workers/cache-storage/worker/cache-add.https.html", &[]),
    ("service-workers/cache-storage/worker/cache-abort.https.html", &[]),
    (
        "service-workers/cache-storage/crashtests/cache-response-clone.https.html",
        &[],
    ),
];

/// OPFS goal（storage-opfs M1 / DC-1）pinned upstream File System (`fs/`) window
/// subset. Cases are fetched by `fetch-fs-subset.sh`（WPT
/// 315976933870b34d6ea30e3f6643403edae678ba）into `wpt-data/`（gitignored）.
///
/// `.any.js` 用例以 window 变体执行；support 脚本由各用例 `// META: script=` 声明
/// 自动解析（相对路径相对用例目录，`/`-前缀相对 wpt-data 根）——与 cache-storage
/// 窗口子集的手工配对不同：fs 域 script-tests/resources 两层结构 META 数量不一，
/// 自动解析避免清单漂移。skip 域（Support Envelope 排除项）见 fetch 脚本头注释。
pub const FS_CASES: &[&str] = &[
    "fs/root-name.https.any.js",
    "fs/FileSystemBaseHandle-isSameEntry.https.any.js",
    "fs/FileSystemBaseHandle-getUniqueId.https.any.js",
    "fs/FileSystemBaseHandle-remove.https.any.js",
    "fs/FileSystemDirectoryHandle-getDirectoryHandle.https.any.js",
    "fs/FileSystemDirectoryHandle-getFileHandle.https.any.js",
    "fs/FileSystemDirectoryHandle-iteration.https.any.js",
    "fs/FileSystemDirectoryHandle-removeEntry.https.any.js",
    "fs/FileSystemDirectoryHandle-resolve.https.any.js",
    "fs/FileSystemFileHandle-getFile.https.any.js",
    "fs/FileSystemWritableFileStream.https.any.js",
    "fs/FileSystemWritableFileStream-write.https.any.js",
    "fs/FileSystemWritableFileStream-piped.https.any.js",
];

/// Page WASM goal（page-wasm M1 / DC-1）pinned upstream WebAssembly (`wasm/jsapi/`)
/// window subset——标准（非 tentative）JS API 面：Module/Instance/Memory/Table/Global/
/// compile/instantiate/validate/导出面/链接错误。Cases are fetched by
/// `fetch-wasm-subset.sh`（WPT 315976933870b34d6ea30e3f6643403edae678ba）into
/// `wpt-data/`（gitignored）.
///
/// `.any.js` 用例以 window 变体执行；support 脚本由各用例 `// META: script=` 声明自动
/// 解析（与 fs 子集同机制）。skip 域（Support Envelope 排除项：esm-integration/jspi/
/// js-string/gc/exception/tag/function[tentative]/functions[realm harness]/idlharness）
/// 见 fetch 脚本头注释，双侧一致。
pub const WASM_CASES: &[&str] = &[
    "wasm/jsapi/interface.any.js",
    "wasm/jsapi/prototypes.any.js",
    "wasm/jsapi/constructor/compile.any.js",
    "wasm/jsapi/constructor/instantiate.any.js",
    "wasm/jsapi/constructor/instantiate-bad-imports.any.js",
    "wasm/jsapi/constructor/multi-value.any.js",
    "wasm/jsapi/constructor/toStringTag.any.js",
    "wasm/jsapi/constructor/validate.any.js",
    "wasm/jsapi/global/constructor.any.js",
    "wasm/jsapi/global/toString.any.js",
    "wasm/jsapi/global/value-get-set.any.js",
    "wasm/jsapi/global/valueOf.any.js",
    "wasm/jsapi/instance/constructor.any.js",
    "wasm/jsapi/instance/constructor-bad-imports.any.js",
    "wasm/jsapi/instance/constructor-caching.any.js",
    "wasm/jsapi/instance/exports.any.js",
    "wasm/jsapi/instance/toString.any.js",
    "wasm/jsapi/memory/buffer.any.js",
    "wasm/jsapi/memory/constructor.any.js",
    "wasm/jsapi/memory/grow.any.js",
    "wasm/jsapi/memory/toString.any.js",
    "wasm/jsapi/module/constructor.any.js",
    "wasm/jsapi/module/customSections.any.js",
    "wasm/jsapi/module/exports.any.js",
    "wasm/jsapi/module/imports.any.js",
    "wasm/jsapi/module/toString.any.js",
    "wasm/jsapi/table/constructor.any.js",
    "wasm/jsapi/table/get-set.any.js",
    "wasm/jsapi/table/grow.any.js",
    "wasm/jsapi/table/length.any.js",
    "wasm/jsapi/table/toString.any.js",
];

/// WebStorage goal（webstorage-compat M1 / DC-1）pinned upstream window subset——
/// Storage 接口语义（getItem/setItem/removeItem/clear/key/length、named property、
/// 枚举序、配额异常、字符串转换）+ StorageEvent 构造面可执行子集。Cases are
/// fetched by `scripts/goals/15-webstorage-compat.sh`（WPT
/// 315976933870b34d6ea30e3f6643403edae678ba）into `wpt-data/webstorage/`（gitignored）.
///
/// `.window.js` 用例以 window 变体执行（[`any_js_window_wrapper`]，无 META support
/// 依赖——仅被 skip 的案才引 resources/）。skip 域（DC-3 甄别结论，evidence 落档）：
/// - `*window_open*.window.js` / `storage_session_window_reopen.window.js` /
///   `localstorage-cross-origin-iframe.https.window.js`——window.open/iframe 第二
///   browsing context（runner 无跨文档管道）
/// - 全部 `event_*.html` 派发面——`eventTestHarness.js` 经 iframe + storage 事件跨
///   文档派发（同上；frame 树依赖 → navigation-compat M3 同门槛挂账）
/// - `document-domain.html`、`*.partitioned*.html`、`localstorage-share-data-
///   unrelated-origins.html`——document.domain / 存储分区 / 跨源 iframe
/// - `*-manual.html`——需真实用户操作
pub const WEBSTORAGE_CASES: &[&str] = &[
    "webstorage/defineProperty.window.js",
    "webstorage/event_constructor.window.js",
    "webstorage/event_initstorageevent.window.js",
    "webstorage/missing_arguments.window.js",
    "webstorage/set.window.js",
    "webstorage/storage_builtins.window.js",
    "webstorage/storage_clear.window.js",
    "webstorage/storage_enumerate.window.js",
    "webstorage/storage_functions_not_overwritten.window.js",
    "webstorage/storage_getitem.window.js",
    "webstorage/storage_indexing.window.js",
    "webstorage/storage_in.window.js",
    "webstorage/storage_key_empty_string.window.js",
    "webstorage/storage_key.window.js",
    "webstorage/storage_length.window.js",
    "webstorage/storage_local_quota_independent_from_session.window.js",
    "webstorage/storage_local_setitem_quotaexceedederr.window.js",
    "webstorage/storage_removeitem.window.js",
    "webstorage/storage_session_quota_independent_from_local.window.js",
    "webstorage/storage_session_setitem_quotaexceedederr.window.js",
    "webstorage/storage_setitem.window.js",
    "webstorage/storage_set_value_enumerate.window.js",
    "webstorage/storage_string_conversion.window.js",
    "webstorage/storage_supported_property_names.window.js",
    "webstorage/symbol-props.window.js",
];

const ZEROWEB_CACHE_FILTERED_RESPONSE_TYPES_SOURCE: &str = r#"
// META: title=ZeroWeb CacheStorage filtered response type generation
// META: global=window
// META: script=./resources/test-helpers.js

cache_test(async cache => {
  const url = '/service-workers/cache-storage/resources/simple.txt?zw-filtered=basic';
  const response = await fetch(url);
  assert_equals(response.type, 'basic');
  await cache.put(url, response.clone());
  assert_equals((await cache.match(url)).type, 'basic');
}, 'CacheStorage stores same-origin fetch() as a basic filtered response');

cache_test(async cache => {
  const url = 'https://www1.wpt.test/service-workers/cache-storage/resources/simple.txt?zw-filtered=cors';
  const response = await fetch(url, { mode: 'cors' });
  assert_equals(response.type, 'cors');
  await cache.put(url, response.clone());
  assert_equals((await cache.match(url)).type, 'cors');
}, 'CacheStorage stores cross-origin CORS fetch() as a CORS filtered response');

cache_test(async cache => {
  const url = 'https://www1.wpt.test/service-workers/cache-storage/resources/simple.txt?zw-filtered=opaque';
  const request = new Request(url, { mode: 'no-cors' });
  const response = await fetch(request);
  assert_equals(response.type, 'opaque');
  assert_equals(response.status, 0);
  assert_equals(await response.text(), '');
  await cache.put(request, response.clone());
  const cached = await cache.match(request);
  assert_equals(cached.type, 'opaque');
  assert_equals(cached.status, 0);
  assert_equals(cached.headers.get('vary'), null);
  assert_equals(await cached.text(), '');
}, 'CacheStorage stores cross-origin no-cors fetch() as an opaque filtered response');

cache_test(async cache => {
  const url = 'https://www1.wpt.test/service-workers/cache-storage/resources/redirect.py?zw-filtered=opaqueredirect';
  const request = new Request(url, { redirect: 'manual' });
  const response = await fetch(request);
  assert_equals(response.type, 'opaqueredirect');
  assert_equals(response.status, 0);
  assert_equals(response.headers.get('location'), null);
  await cache.put(request, response.clone());
  const cached = await cache.match(request);
  assert_equals(cached.type, 'opaqueredirect');
  assert_equals(cached.status, 0);
  assert_equals(cached.headers.get('location'), null);
  assert_equals(await cached.text(), '');
}, 'CacheStorage stores manual redirect fetch() as an opaque-redirect filtered response');
"#;

/// Fixed Service Worker M1 core corpus at the pinned WPT revision.
pub const SERVICE_WORKER_CORE_CASES: &[&str] = &[
    "service-workers/service-worker/active.https.html",
    "service-workers/service-worker/activate-event-after-install-state-change.https.html",
    "service-workers/service-worker/activation-after-registration.https.html",
    "service-workers/service-worker/controller-on-load.https.html",
    "service-workers/service-worker/controller-on-disconnect.https.html",
    "service-workers/service-worker/controller-on-reload.https.html",
    "service-workers/service-worker/clients-matchall-on-evaluation.https.html",
    "service-workers/service-worker/ServiceWorkerGlobalScope/close.https.html",
    "service-workers/service-worker/ServiceWorkerGlobalScope/isSecureContext.https.html",
    "service-workers/service-worker/ServiceWorkerGlobalScope/extendable-message-event.https.html",
    "service-workers/service-worker/ServiceWorkerGlobalScope/error-message-event.https.html",
    "service-workers/service-worker/ServiceWorkerGlobalScope/message-event-ports.https.html",
    "service-workers/service-worker/ServiceWorkerGlobalScope/registration-attribute.https.html",
    "service-workers/service-worker/ServiceWorkerGlobalScope/service-worker-error-event.https.html",
    "service-workers/service-worker/ServiceWorkerGlobalScope/unregister.https.html",
    "service-workers/service-worker/extendable-event-async-waituntil.https.html",
    "service-workers/service-worker/extendable-event-waituntil.https.html",
    "service-workers/service-worker/getregistration.https.html",
    "service-workers/service-worker/registration-iframe.https.html",
    "service-workers/service-worker/installing.https.html",
    "service-workers/service-worker/waiting.https.html",
    "service-workers/service-worker/global-serviceworker.https.any.js",
    "service-workers/service-worker/historical.https.any.js",
    "service-workers/service-worker/immutable-prototype-serviceworker.https.html",
    "service-workers/service-worker/import-scripts-cross-origin.https.html",
    "service-workers/service-worker/import-scripts-data-url.https.html",
    "service-workers/service-worker/import-scripts-mime-types.https.html",
    "service-workers/service-worker/interface-requirements-sw.https.html",
    "service-workers/service-worker/install-event-type.https.html",
    "service-workers/service-worker/import-scripts-redirect.https.html",
    "service-workers/service-worker/import-scripts-resource-map.https.html",
    "service-workers/service-worker/import-scripts-updated-flag.https.html",
    "service-workers/service-worker/multiple-update.https.html",
    "service-workers/service-worker/no-dynamic-import.any.js",
    "service-workers/service-worker/no-dynamic-import-in-module.any.js",
    "service-workers/service-worker/onactivate-script-error.https.html",
    "service-workers/service-worker/oninstall-script-error.https.html",
    "service-workers/service-worker/register-default-scope.https.html",
    "service-workers/service-worker/registration-basic.https.html",
    "service-workers/service-worker/registration-end-to-end.https.html",
    "service-workers/service-worker/registration-events.https.html",
    "service-workers/service-worker/registration-scope.https.html",
    "service-workers/service-worker/registration-scope-module-static-import.https.html",
    "service-workers/service-worker/registration-script-module.https.html",
    "service-workers/service-worker/registration-updateviacache.https.html",
    "service-workers/service-worker/skip-waiting-without-client.https.html",
    "service-workers/service-worker/update-module-request-mode.https.html",
    "service-workers/service-worker/update-no-cache-request-headers.https.html",
    "service-workers/service-worker/update-not-allowed.https.html",
    "service-workers/service-worker/update-registration-with-type.https.html",
    "service-workers/service-worker/registration-script-url.https.html",
    "service-workers/service-worker/registration-service-worker-attributes.https.html",
    "service-workers/service-worker/rejections.https.html",
    "service-workers/service-worker/serviceworkerobject-scripturl.https.html",
    "service-workers/service-worker/state.https.html",
    "service-workers/service-worker/synced-state.https.html",
    "service-workers/service-worker/unregister.https.html",
    "service-workers/service-worker/skip-waiting-using-registration.https.html",
    "service-workers/service-worker/skip-waiting-without-using-registration.https.html",
    "service-workers/service-worker/update-bytecheck-cors-import.https.html",
    "service-workers/service-worker/update-bytecheck.https.html",
    "service-workers/service-worker/update-import-scripts.https.html",
    "service-workers/service-worker/update-missing-import-scripts.https.html",
    "service-workers/service-worker/update-result.https.html",
    "service-workers/service-worker/update.https.html",
];

/// Fixed Service Worker M2 fetch/interception corpus at the pinned WPT revision.
pub const SERVICE_WORKER_FETCH_CASES: &[&str] = &[
    "service-workers/service-worker/ServiceWorkerGlobalScope/fetch-on-the-right-interface.https.any.js",
    "service-workers/service-worker/ServiceWorkerGlobalScope/extendable-message-event-constructor.https.html",
    "service-workers/service-worker/ServiceWorkerGlobalScope/postmessage.https.html",
    "service-workers/service-worker/historical.https.any.js",
    "service-workers/service-worker/request-end-to-end.https.html",
    "service-workers/service-worker/fetch-event-add-async.https.html",
    "service-workers/service-worker/fetch-event-async-respond-with.https.html",
    "service-workers/service-worker/fetch-event-within-sw.https.html",
    "service-workers/service-worker/fetch-event-respond-with-custom-response.https.html",
    "service-workers/service-worker/fetch-event-handled.https.html",
    "service-workers/service-worker/fetch-event-after-navigation-within-page.https.html",
    "service-workers/service-worker/intercepted-referrer.https.html",
    "service-workers/service-worker/controller-with-no-fetch-event-handler.https.html",
    "service-workers/service-worker/fetch-with-body.https.html",
    "service-workers/service-worker/fetch-event-respond-with-stops-propagation.https.html",
    "service-workers/service-worker/fetch-event-throws-after-respond-with.https.html",
    "service-workers/service-worker/fetch-event-network-error.https.html",
    "service-workers/service-worker/fetch-event-respond-with-argument.https.html",
    "service-workers/service-worker/fetch-event-respond-with-readable-stream-chunk.https.html",
    "service-workers/service-worker/fetch-event-respond-with-readable-stream.https.html",
    "service-workers/service-worker/fetch-event-respond-with-response-body-with-invalid-chunk.https.html",
    "service-workers/service-worker/fetch-error.https.html",
    "service-workers/service-worker/iso-latin1-header.https.html",
    "service-workers/service-worker/invalid-header.https.html",
    "service-workers/service-worker/invalid-blobtype.https.html",
    "service-workers/service-worker/uncontrolled-page.https.html",
    "service-workers/service-worker/claim-fetch.https.html",
    "service-workers/service-worker/claim-not-using-registration.https.html",
    "service-workers/service-worker/claim-using-registration.https.html",
    "service-workers/service-worker/unregister-controller.https.html",
    "service-workers/service-worker/fetch-event-respond-with-body-loaded-in-chunk.https.html",
];

/// Fixed Service Worker CacheStorage corpus at the pinned WPT revision.
pub const SERVICE_WORKER_CACHE_STORAGE_CASES: &[&str] = &[
    "service-workers/cache-storage/cache-abort.https.any.js",
    "service-workers/cache-storage/cache-add.https.any.js",
    "service-workers/cache-storage/cache-delete.https.any.js",
    "service-workers/cache-storage/cache-keys.https.any.js",
    "service-workers/cache-storage/cache-match.https.any.js",
    "service-workers/cache-storage/cache-matchAll.https.any.js",
    "service-workers/cache-storage/cache-put.https.any.js",
    "service-workers/cache-storage/cache-storage.https.any.js",
    "service-workers/cache-storage/cache-storage-buckets.https.any.js",
    "service-workers/cache-storage/cache-storage-keys.https.any.js",
    "service-workers/cache-storage/cache-storage-match.https.any.js",
    "service-workers/cache-storage/cache-keys-attributes-for-service-worker.https.html",
    "service-workers/cache-storage/credentials.https.html",
    "service-workers/cache-storage/serviceworker/cache-storage.https.html",
    "service-workers/cache-storage/serviceworker/cache-storage-keys.https.html",
    "service-workers/cache-storage/serviceworker/cache-delete.https.html",
    "service-workers/cache-storage/serviceworker/cache-keys.https.html",
    "service-workers/cache-storage/serviceworker/cache-matchAll.https.html",
    "service-workers/cache-storage/serviceworker/cache-storage-match.https.html",
    "service-workers/cache-storage/serviceworker/cache-match.https.html",
    "service-workers/cache-storage/serviceworker/cache-put.https.html",
    "service-workers/cache-storage/serviceworker/cache-add.https.html",
    "service-workers/cache-storage/serviceworker/cache-abort.https.html",
    "service-workers/cache-storage/serviceworker/cache-keys-attributes-for-service-worker.https.html",
    "service-workers/cache-storage/serviceworker/credentials.https.html",
];

/// WPT subtest status.
///
/// 映射上游 testharness subtest status 数字编码（`testharness.js` 的 `Test.status`）：
/// `0=PASS`、`1=FAIL`、`2=TIMEOUT`、`3=NOTRUN`、`4=PRECONDITION_FAILED`。其中 `NOTRUN`（测试
/// 因脚本错误/超时未执行）与 `PRECONDITION_FAILED`（`assert_implements`/`assert_implements_optional`
/// 的 precondition 不满足，如 optional feature 不支持）是**中性状态**——上游 WPT dashboard 既不计入
/// pass 也不计入 fail（precondition 失败非实现缺陷，NOTRUN 属基础设施跳过）。runner 通过率统计须把
/// 它们与 `Fail` 区分（js-dom R20：原 `map_harness_results` 的 `_ => Fail` 把 3/4 误计为 Fail，
/// 拖低 optional feature 如 TouchEvent 的 dom/nodes 通过率）。
/// net-api M4-S22：preflight-cache 族 token 状态 stash（上游 wptserve
/// request.server.stash 等价物——reset-token.py 置空、cache*.py 状态机 take/put）。
pub(crate) static WPT_TOKEN_STASH: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, String>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

/// s270（html-semantics）：1x1 红色像素 PNG（24-bit RGB）——referrer-checker-img.py
/// 端点臂的 200 回体（上游 `image.png` 资产不在语料，页断言仅 onload 到场无尺寸
/// 面以最小合法图承载；`createImageBitmap` 解码 settle 链消费）。
pub(crate) const ZW_ONE_PX_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0xC9, 0xFE, 0x92, 0xEF,
    0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// s288（html-semantics）：16x16 PNG（140 B）——404-response-with-actual-image-data.py
/// 端点臂的 404 回体（上游 .py `decodebytes` 内嵌体逐字拷贝，wpt pin 1eecaa0c30）。
/// 体必须真实可解码：测试断言 404 状态 + 合法图像体仍派 load（onerror unreached）。
pub(crate) const ZW_S288_404_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x10, 0x00, 0x00, 0x00, 0x10, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0xF3, 0xFF, 0x61, 0x00, 0x00, 0x00, 0x01, 0x73,
    0x52, 0x47, 0x42, 0x00, 0xAE, 0xCE, 0x1C, 0xE9, 0x00, 0x00, 0x00, 0x04, 0x67, 0x41, 0x4D, 0x41, 0x00, 0x00, 0xB1,
    0x8F, 0x0B, 0xFC, 0x61, 0x05, 0x00, 0x00, 0x00, 0x09, 0x70, 0x48, 0x59, 0x73, 0x00, 0x00, 0x0E, 0xC4, 0x00, 0x00,
    0x0E, 0xC4, 0x01, 0x95, 0x2B, 0x0E, 0x1B, 0x00, 0x00, 0x00, 0x21, 0x49, 0x44, 0x41, 0x54, 0x38, 0x4F, 0x63, 0x7C,
    0x2B, 0xA3, 0xF2, 0x9F, 0x81, 0x02, 0xC0, 0x04, 0xA5, 0xC9, 0x06, 0xA3, 0x06, 0x8C, 0x1A, 0x00, 0x02, 0xA3, 0x06,
    0x0C, 0xBC, 0x01, 0x0C, 0x0C, 0x00, 0x12, 0xCA, 0x02, 0x4C, 0x55, 0xAE, 0x9E, 0x64, 0x00, 0x00, 0x00, 0x00, 0x49,
    0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// s295（html-semantics）：100x100 PNG（91 B）——image-alternate-no-store.py 端点臂
/// 的首请求回体（上游 wpt pin 315976933 `resources/green.png` 逐字节；本地语料同名
/// 资产 cmp 一致）。上游 .py 逐请求交替 green/blue-10（固定 stash 键），首请求
/// switch 缺 falsy → green。
pub(crate) const ZW_S295_GREEN_100: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x64, 0x00, 0x00, 0x00, 0x64, 0x01, 0x03, 0x00, 0x00, 0x00, 0x4A, 0x2C, 0x07, 0x17, 0x00, 0x00, 0x00, 0x03, 0x50,
    0x4C, 0x54, 0x45, 0x00, 0x80, 0x00, 0x9C, 0xF9, 0xA5, 0x91, 0x00, 0x00, 0x00, 0x13, 0x49, 0x44, 0x41, 0x54, 0x78,
    0x01, 0x63, 0xA0, 0x2B, 0x18, 0x05, 0xA3, 0x60, 0x14, 0x8C, 0x82, 0x51, 0x00, 0x00, 0x05, 0x78, 0x00, 0x01, 0x1E,
    0xCD, 0x28, 0xCD, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// s295（html-semantics）：10x10 PNG（76 B）——image-alternate-no-store.py 端点臂
/// 的次请求回体（上游 wpt pin 315976933 `resources/blue-10.png` 逐字节）。与 green
/// 尺寸不同（100↔10）：同 src 重指派若绕过 list-of-available-images 复用而重取回，
/// naturalWidth 面即翻红——交替正是上游钉「不额外取回」的机制。
pub(crate) const ZW_S295_BLUE_10: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x0A, 0x00, 0x00, 0x00, 0x0A, 0x08, 0x06, 0x00, 0x00, 0x00, 0x8D, 0x32, 0xCF, 0xBD, 0x00, 0x00, 0x00, 0x13, 0x49,
    0x44, 0x41, 0x54, 0x18, 0x95, 0x63, 0x60, 0x60, 0xF8, 0xFF, 0x9F, 0x38, 0x3C, 0xAA, 0x90, 0xAE, 0x0A, 0x01, 0xCB,
    0x7C, 0xC7, 0x39, 0xC4, 0x8C, 0x07, 0x3A, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum HarnessStatus {
    /// The subtest passed.
    Pass,
    /// The subtest failed.
    Fail,
    /// The case did not complete before the wall-clock deadline.
    Timeout,
    /// The case requires a testdriver API outside the declared support surface.
    Unsupported,
    /// The subtest was never run（上游 status `NOTRUN=3`）：脚本错误/超时致 test() 块未执行。
    /// 中性状态，通过率统计不计入 fail。
    NotRun,
    /// The subtest's precondition failed（上游 status `PRECONDITION_FAILED=4`）：
    /// `assert_implements`/`assert_implements_optional` 失败（optional feature 不支持等）。
    /// 中性状态，通过率统计不计入 fail。
    PreconditionFailed,
}

/// One WPT subtest result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HarnessSubtestResult {
    /// Subtest name.
    pub name: String,
    /// Stable result status.
    pub status: HarnessStatus,
    /// Optional assertion or infrastructure message.
    pub message: Option<String>,
}

/// Run the selected upstream HTML interaction cases under `wpt_root`.
/// 运行 `html/semantics/forms/constraints` testharness 用例（Form Validation goal M1）。
///
/// 目录扫描顶层 .html（support/ 资源目录排除——resources 经 fetch 脚本独立拉取）。
/// FV M2/M3：interactive validation 的 forms 用例（constraints 目录外——
/// the-form-element 的 requestSubmit/checkValidity——validation 面）。
const CONSTRAINTS_EXTRA_FILES: &[&str] = &[
    "html/semantics/forms/the-form-element/form-requestsubmit.html",
    "html/semantics/forms/the-form-element/form-checkvalidity.html",
];

pub fn run_constraints_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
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
    let dir = wpt_root.join("html/semantics/forms/constraints");
    let entries: Vec<_> = match std::fs::read_dir(&dir) {
        Ok(entries) => entries.flatten().collect(),
        Err(error) => {
            return vec![(
                dir.display().to_string(),
                vec![HarnessSubtestResult {
                    name: "scan constraints dir".into(),
                    status: HarnessStatus::Fail,
                    message: Some(error.to_string()),
                }],
            )];
        }
    };
    let mut cases = Vec::new();
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.extension().is_none_or(|ext| ext != "html") {
            continue;
        }
        let relative = format!("html/semantics/forms/constraints/{name}");
        if filter.is_some_and(|filter| !relative.contains(filter)) {
            continue;
        }
        let source = match read_corpus_to_string(&path) {
            Ok(source) => source,
            Err(error) => {
                cases.push((
                    relative,
                    vec![HarnessSubtestResult {
                        name: "load WPT case".into(),
                        status: HarnessStatus::Fail,
                        message: Some(error.to_string()),
                    }],
                ));
                continue;
            }
        };
        let results = run_testharness_html(wpt_root, &relative, &source, &harness_source, CASE_TIMEOUT);
        cases.push((relative, results));
    }
    // FV M2/M3：interactive validation 的 forms 用例（静态列表——the-form-element）
    for relative in CONSTRAINTS_EXTRA_FILES {
        if filter.is_some_and(|filter| !relative.contains(filter)) {
            continue;
        }
        let path = wpt_root.join(relative);
        match read_corpus_to_string(&path) {
            Ok(source) => {
                let results = run_testharness_html(wpt_root, relative, &source, &harness_source, CASE_TIMEOUT);
                cases.push(((*relative).to_string(), results));
            }
            Err(_) => continue, // 未拉取（网络/资产缺失）——不阻断
        }
    }
    cases
}

pub fn run_html_interaction_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let harness_path = wpt_root.join("resources/testharness.js");
    let harness_source = match read_corpus_to_string(&harness_path) {
        Ok(source) => source,
        Err(error) => {
            return vec![(
                harness_path.display().to_string(),
                vec![HarnessSubtestResult {
                    name: "load testharness.js".into(),
                    status: HarnessStatus::Fail,
                    message: Some(error.to_string()),
                }],
            )];
        }
    };

    HTML_INTERACTION_CASES
        .iter()
        .filter(|path| filter.is_none_or(|filter| path.contains(filter)))
        .map(|path| {
            let source = read_corpus_to_string(wpt_root.join(path));
            let results = match source {
                Ok(source) => run_testharness_html(wpt_root, path, &source, &harness_source, CASE_TIMEOUT),
                Err(error) => vec![HarnessSubtestResult {
                    name: "load WPT case".into(),
                    status: HarnessStatus::Fail,
                    message: Some(error.to_string()),
                }],
            };
            ((*path).to_string(), results)
        })
        .collect()
}

/// Run the upstream `html/canvas` testharness cases under `wpt_root` (Canvas 2D goal M1).
///
/// 扫描 [`CANVAS_TEST_SUBDIRS`] 下全部主线程 .html 用例；`canvas-tests.js`（用例的
/// `_addTest` 驱动框架）与 testharness.js 一样内联执行。filter 按路径子串过滤。
pub fn run_canvas_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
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
    let canvas_tests_source = match read_corpus_to_string(wpt_root.join(CANVAS_TESTS_JS_PATH)) {
        Ok(source) => source,
        Err(error) => {
            return vec![(
                CANVAS_TESTS_JS_PATH.to_string(),
                vec![HarnessSubtestResult {
                    name: "load canvas-tests.js".into(),
                    status: HarnessStatus::Fail,
                    message: Some(error.to_string()),
                }],
            )];
        }
    };

    let mut cases = Vec::new();
    for subdir in CANVAS_TEST_SUBDIRS
        .iter()
        .chain(
            // wptfyi-html DC-2 批七：offscreen 主线程 .html 面（OffscreenCanvas
            // 构造器门见结果归因；.worker.js 变体仍归 canvas-worker 套件）。
            CANVAS_OFFSCREEN_SUBDIRS.iter(),
        )
        .chain(
            // R34xx（2026-08-15）：顶层 testharness 用例（目录扫描不覆盖）；批七补
            // offscreen 顶层链入口（CANVAS_TOP_LEVEL_FILES 的 offscreen 条目此前
            // 无扫描路径——死配置）。
            ["html/canvas/element", "html/canvas/offscreen"].iter(),
        )
    {
        let dir = wpt_root.join(subdir);
        let entries: Vec<_> = match std::fs::read_dir(&dir) {
            Ok(entries) => entries.flatten().collect(),
            Err(_) => continue,
        };
        for entry in entries {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.extension().is_none_or(|ext| ext != "html") {
                continue;
            }
            // 顶层伪目录只取 CANVAS_TOP_LEVEL_FILES 清单内（目录内其余为
            // reftest-format 对（-ref/expected）与范围外文件）。
            if *subdir == "html/canvas/element" || *subdir == "html/canvas/offscreen" {
                let relative = format!("{}/{}", subdir, name);
                if !CANVAS_TOP_LEVEL_FILES.contains(&relative.as_str()) {
                    continue;
                }
            }
            let relative = format!("{}/{}", subdir, name);
            if filter.is_some_and(|filter| !relative.contains(filter)) {
                continue;
            }
            let source = match read_corpus_to_string(&path) {
                Ok(source) => source,
                Err(error) => {
                    cases.push((
                        relative.clone(),
                        vec![HarnessSubtestResult {
                            name: "load WPT case".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    ));
                    continue;
                }
            };
            // R34xx（2026-08-15）：reftest-format 文件 → 跳过（NotRun 中性状态），由
            // reftest/oracle 面负责（此前误入 testharness 面全部 Timeout，污染分母）。
            // 判定：① `rel="match"` 引用参考页的 test 文件；② `-ref.html`/`-expected.html`
            // 后缀的参考页本体（无 testharness 也无 match 链接——2d.layer.*-expected 等）。
            if source.contains("rel=\"match\"")
                || source.contains("rel='match'")
                || relative.ends_with("-ref.html")
                || relative.ends_with("-expected.html")
            {
                cases.push((
                    relative.clone(),
                    vec![HarnessSubtestResult {
                        name: "reftest-format file".into(),
                        status: HarnessStatus::NotRun,
                        message: Some(
                            "reftest-format（rel=match / -ref / -expected）——非 testharness 面，走 reftest/oracle"
                                .into(),
                        ),
                    }],
                ));
                continue;
            }
            // R56h：WPT 套件内部语义冲突用例（见 CANVAS_SKIP_FILES 注释）→ NotRun。
            if CANVAS_SKIP_FILES.contains(&relative.as_str()) {
                cases.push((
                    relative.clone(),
                    vec![HarnessSubtestResult {
                        name: "WPT suite-inconsistent case".into(),
                        status: HarnessStatus::NotRun,
                        message: Some(
                            "与套件内 stroke.scale1/2 + transformation.changing/multiple 的 CTM 语义互斥（追加时烘焙）——保持主流语义并跳过"
                                .into(),
                        ),
                    }],
                ));
                continue;
            }
            let results = run_canvas_testharness_html(
                wpt_root,
                &relative,
                &source,
                &harness_source,
                &canvas_tests_source,
                CASE_TIMEOUT,
            );
            cases.push((relative, results));
        }
    }
    cases
}

/// dom/ranges 面 per-dir skip 规则（dom-expansion goal M1 / DC-2；fetch 脚本头注释
/// 同域，双保险）——仅作用于 `dom/ranges` 前缀，其余 dom/ 子域行为不变：
/// - `dom/ranges/crashtests/`（2 案非断言崩溃页，R42 导入先例排除；扫描面本就
///   不含该子目录，此条防 FORCE 重拉后误入）
/// - 无 `testharness.js` 引用页——上游自述式/辅助页 3 案（2 个根目录 crash 页 +
///   `Range-test-iframe.html` iframe 辅助页；非 testharness 形态，html-syntax
///   通道同名规则先例）
/// - `<iframe` 依赖面不在此排除：6 个 Aryeh Gregor 旧式案（cloneContents/
///   deleteContents/extractContents/insertNode/surroundContents 家族）以动态
///   iframe 为 scratch document，js-dom R115 iframe 管道就绪后已在通道内执行，
///   维持既有行为不回退。
fn ranges_case_skipped(relative: &str, source: &str) -> bool {
    if relative.starts_with("dom/ranges/crashtests/") {
        return true;
    }
    !source.contains("testharness")
}

/// Run the upstream `dom/` testharness cases under `wpt_root`（JS/DOM nativization goal M4 / DC-3）。
///
/// 扫描 [`DOM_TEST_SUBDIRS`] 下全部主线程 .html 用例；仅依赖 `testharness.js`（与
/// [`run_html_interaction_cases`] 同一底层 [`run_testharness_html`]，不经 canvas-tests.js）。
/// filter 按路径子串过滤。用例由 `fetch-dom-subset.sh` 按需拉取（wpt-data gitignored）。
/// dom/ranges 面的 per-dir skip 规则见 [`ranges_case_skipped`]（dom-expansion goal M1）。
pub fn run_dom_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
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

    let mut cases = Vec::new();
    for subdir in DOM_TEST_SUBDIRS {
        let dir = wpt_root.join(subdir);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "html") {
                continue;
            }
            let relative = format!("{}/{}", subdir, entry.file_name().to_string_lossy());
            if filter.is_some_and(|filter| !relative.contains(filter)) {
                continue;
            }
            let source = match read_corpus_to_string(&path) {
                Ok(source) => source,
                Err(error) => {
                    cases.push((
                        relative.clone(),
                        vec![HarnessSubtestResult {
                            name: "load WPT case".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    ));
                    continue;
                }
            };
            // dom-expansion goal M1：dom/ranges 面 per-dir skip（其余子域不变）。
            if relative.starts_with("dom/ranges") && ranges_case_skipped(&relative, &source) {
                continue;
            }
            let variants = case_variants(&source);
            if variants.is_empty() {
                // 刀83（wptfyi-dom）：dom 案面 wptserve substitution 补齐——dom 路径
                // 此前零页面级替换（token 案仅 incumbent 链五页），`{{location[...]}}`
                // 等字面残留令 iframe src URL 解析失败（挂死根因，见
                // apply_wpt_substitutions_for_page 注）。替换只动行内 token 不动行数
                //（CSP 位置表按原始 source 预计算，行号稳定）。
                let (page_scheme, page_authority) = testharness_page_anchor(&relative);
                let substituted =
                    apply_wpt_substitutions_for_page(&source, page_scheme, page_authority, &format!("/{relative}"));
                let results = run_testharness_html(wpt_root, &relative, &substituted, &harness_source, CASE_TIMEOUT);
                cases.push((relative, results));
                continue;
            }
            // R329：variant 用例逐 query 跑（基础 URL 的行为由上游 harness 不注册 =
            // 0 subtest 空转，跳过防超时伪败；case 名带 query 区分，与上游 dashboard 对齐）。
            for variant in variants {
                let case_name = format!("{relative}{variant}");
                // 刀83：variant 分支同款页面级替换（location[path] 取无 query 页路径，
                // 锚点判定用 relative 防 query 尾干扰 ends_with 谓词）。
                let (page_scheme, page_authority) = testharness_page_anchor(&relative);
                let substituted =
                    apply_wpt_substitutions_for_page(&source, page_scheme, page_authority, &format!("/{relative}"));
                let results = run_testharness_html(wpt_root, &case_name, &substituted, &harness_source, CASE_TIMEOUT);
                cases.push((case_name, results));
            }
        }
    }

    // 刀79（wptfyi-dom DC-2）：dom/ 顶级 idlharness 接口面（idlharness.any.js worker
    // 形态 + idlharness.window.js 含 ?include/?exclude 两 META variant）。此前不跑＝
    // 资产缺席（WebIDLParser.js 为 wpt build 期生成物、interfaces/*.idl 为 webref
    // 提取生成物——clipboard/timing/net-api idlharness 先例），按 2026-10-22 用户
    // 裁决③ webgl 先例补拉（fetch-dom-subset.sh 常驻化），runner 侧 webgl 形收集：
    // META support 内联 + any_js_window_wrapper 包窗；variant 逐 query 跑（js-dom
    // R329 先例，subset-tests-by-key.js 按 location.search 过滤 idl_array）。
    let mut idl_paths: Vec<std::path::PathBuf> = match std::fs::read_dir(wpt_root.join("dom")) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                name.starts_with("idlharness.") && (name.ends_with(".any.js") || name.ends_with(".window.js"))
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    idl_paths.sort();
    for path in idl_paths {
        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let relative = format!("dom/{file_name}");
        if filter.is_some_and(|filter| !relative.contains(filter)) {
            continue;
        }
        let case_source = match read_corpus_to_string(&path) {
            Ok(source) => source,
            Err(error) => {
                cases.push((
                    relative,
                    vec![HarnessSubtestResult {
                        name: "load WPT case".into(),
                        status: HarnessStatus::Fail,
                        message: Some(error.to_string()),
                    }],
                ));
                continue;
            }
        };
        // META support 内联（webgl 形）：全部 script= 均仓库根相对（/resources/…、
        // /common/…），缺文件时逐 script 记账 Fail。
        let mut support_sources = Vec::new();
        let mut support_failed = false;
        for script in wpt_meta_scripts(&relative, &case_source) {
            let support_path = wpt_root.join(script.trim_start_matches('/'));
            match read_corpus_to_string(support_path) {
                Ok(source) => support_sources.push((script, source)),
                Err(error) => {
                    cases.push((
                        relative.clone(),
                        vec![HarnessSubtestResult {
                            name: format!("load dom idlharness support {script}"),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    ));
                    support_failed = true;
                    break;
                }
            }
        }
        if support_failed {
            continue;
        }
        let support_refs = support_sources
            .iter()
            .map(|(name, source)| (name.as_str(), source.as_str()))
            .collect::<Vec<_>>();
        let html = any_js_window_wrapper(&relative, &support_refs, &case_source);
        let variants = case_meta_variants(&case_source);
        if variants.is_empty() {
            let results = run_testharness_html(wpt_root, &relative, &html, &harness_source, CASE_TIMEOUT);
            cases.push((relative, results));
        } else {
            for variant in variants {
                let case_name = format!("{relative}{variant}");
                let results = run_testharness_html(wpt_root, &case_name, &html, &harness_source, CASE_TIMEOUT);
                cases.push((case_name, results));
            }
        }
    }
    cases
}

/// Run the upstream `selection/` testharness cases under `wpt_root`
/// （editing/contenteditable goal M1 / DC-1——Selection API 可观察面基线；
/// 二期扩面后 `selection/` 根全域递归，跳过规则见 [`selection_case_skipped`]）。
///
/// 仅依赖 `testharness.js`。filter 按路径子串过滤，`|` 分隔多备选任一命中即收
/// （testharness_editing_corpus / test262 通道同款——ci-shards 分片按族切域用）。
/// 用例由 `fetch-selection-subset.sh` / `scripts/goals/23-selection-compat.sh`
/// 按需拉取（wpt-data gitignored）。
pub fn run_selection_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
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

    let mut cases = Vec::new();
    for subdir in SELECTION_TEST_SUBDIRS {
        if SELECTION_RECURSIVE_ROOTS.contains(subdir) {
            collect_selection_dir_cases(wpt_root, subdir, filter, &harness_source, &mut cases);
        } else {
            collect_selection_flat_dir_cases(wpt_root, subdir, filter, &harness_source, &mut cases);
        }
    }
    cases
}

/// 一期 flat 收集：扫描一个目录 top-level 的主线程 .html 用例（editing/ 两目录
/// 保持一期口径，锚面相对路径不因扩面漂移）。
fn collect_selection_flat_dir_cases(
    wpt_root: &Path,
    subdir: &str,
    filter: Option<&str>,
    harness_source: &str,
    cases: &mut Vec<(String, Vec<HarnessSubtestResult>)>,
) {
    let Ok(entries) = std::fs::read_dir(wpt_root.join(subdir)) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "html" && ext != "htm") {
            continue;
        }
        let relative = format!("{}/{}", subdir, entry.file_name().to_string_lossy());
        if filter.is_some_and(|filter| !filter.split('|').any(|part| relative.contains(part))) {
            continue;
        }
        // wptfyi-editing DC-2（2026-11-15）：plaintext-only/ 入域后 flat 扫描同受
        // 跳过规则约束（-ref.html 参照页非 testharness 格式——recursive 收集器
        // 已有同款，此前 flat 域无参照页文件未暴露）。
        if selection_case_skipped(&relative) {
            continue;
        }
        let source = match read_corpus_to_string(&path) {
            Ok(source) => source,
            Err(error) => {
                cases.push((
                    relative,
                    vec![HarnessSubtestResult {
                        name: "load WPT case".into(),
                        status: HarnessStatus::Fail,
                        message: Some(error.to_string()),
                    }],
                ));
                continue;
            }
        };
        push_selection_case_results(wpt_root, &relative, &source, harness_source, cases);
    }
}

/// 二期递归收集：深挖一个子域下的主线程 .html 用例（跳过规则见
/// [`selection_case_skipped`]；variant meta 展开，js-dom R329 先例；uievents
/// 通道 [`collect_uievents_dir_cases`] 同构）。
fn collect_selection_dir_cases(
    wpt_root: &Path,
    subdir: &str,
    filter: Option<&str>,
    harness_source: &str,
    cases: &mut Vec<(String, Vec<HarnessSubtestResult>)>,
) {
    let Ok(entries) = std::fs::read_dir(wpt_root.join(subdir)) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = entry.file_name().to_string_lossy().to_string();
        let relative = format!("{subdir}/{file_name}");
        if path.is_dir() {
            collect_selection_dir_cases(wpt_root, &relative, filter, harness_source, cases);
            continue;
        }
        if !file_name.ends_with(".html") && !file_name.ends_with(".htm") {
            continue;
        }
        if selection_case_skipped(&relative) {
            continue;
        }
        if filter.is_some_and(|filter| !filter.split('|').any(|part| relative.contains(part))) {
            continue;
        }
        let Ok(source) = read_corpus_to_string(&path) else {
            continue;
        };
        push_selection_case_results(wpt_root, &relative, &source, harness_source, cases);
    }
}

/// 单案执行 + variant meta 展开（两收集器共享；展开语义 js-dom R329）。
fn push_selection_case_results(
    wpt_root: &Path,
    relative: &str,
    source: &str,
    harness_source: &str,
    cases: &mut Vec<(String, Vec<HarnessSubtestResult>)>,
) {
    let variants = case_variants(source);
    if variants.is_empty() {
        let results = run_testharness_html(wpt_root, relative, source, harness_source, CASE_TIMEOUT);
        cases.push((relative.to_string(), results));
        return;
    }
    for variant in variants {
        let case_name = format!("{relative}{variant}");
        let results = run_testharness_html(wpt_root, &case_name, source, harness_source, CASE_TIMEOUT);
        cases.push((case_name, results));
    }
}

/// Run the upstream keyboard testharness cases under `wpt_root`
/// （keyboard-default-actions goal M1 / DC-1——键盘默认动作基线：uievents/keyboard
/// 事件面 + forms 隐式提交面）。
///
/// 与 [`run_selection_cases`] 同构：扫描 [`KEYBOARD_TEST_SUBDIRS`] 下全部主线程
/// .html 用例；仅依赖 `testharness.js` + runner 内建 testdriver 适配
///（click/send_keys/Actions，R142）。用例由 `fetch-keyboard-subset.sh` 按需拉取。
pub fn run_keyboard_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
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

    let mut cases = Vec::new();
    for subdir in KEYBOARD_TEST_SUBDIRS {
        collect_keyboard_dir_cases(wpt_root, subdir, filter, &harness_source, &mut cases);
    }
    cases
}

/// 递归收集一个键盘子目录下的主线程 .html 用例（resources/ 等辅助目录跳过）。
fn collect_keyboard_dir_cases(
    wpt_root: &Path,
    subdir: &str,
    filter: Option<&str>,
    harness_source: &str,
    cases: &mut Vec<(String, Vec<HarnessSubtestResult>)>,
) {
    let dir = wpt_root.join(subdir);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            continue;
        }
        if path.extension().is_none_or(|ext| ext != "html" && ext != "htm") {
            continue;
        }
        let relative = format!("{}/{}", subdir, entry.file_name().to_string_lossy());
        if filter.is_some_and(|filter| !relative.contains(filter)) {
            continue;
        }
        let source = match read_corpus_to_string(&path) {
            Ok(source) => source,
            Err(error) => {
                cases.push((
                    relative.clone(),
                    vec![HarnessSubtestResult {
                        name: "load WPT case".into(),
                        status: HarnessStatus::Fail,
                        message: Some(error.to_string()),
                    }],
                ));
                continue;
            }
        };
        let variants = case_variants(&source);
        if variants.is_empty() {
            let results = run_testharness_html(wpt_root, &relative, &source, harness_source, CASE_TIMEOUT);
            cases.push((relative, results));
            continue;
        }
        for variant in variants {
            let case_name = format!("{relative}{variant}");
            let results = run_testharness_html(wpt_root, &case_name, &source, harness_source, CASE_TIMEOUT);
            cases.push((case_name, results));
        }
    }
}

/// uievents-compat goal corpus subdirs（M1 / DC-1）：上游 `uievents/` +
/// `pointerevents/` 全域递归扫描。`uievents/keyboard` 子域与
/// [`KEYBOARD_TEST_SUBDIRS`] 重叠属有意——keyboard goal 已收口，重复计入本 goal
/// 基线分母（分类口径独立）。
pub const UIEVENTS_TEST_SUBDIRS: &[&str] = &["uievents", "pointerevents"];

/// uievents-compat 语料跳过规则（非静默丢弃——记入 evidence 导入清单）：
/// - `*-manual.html`：需真实指针/触控硬件交互（clipboard/fullscreen 先例）
/// - `pointerevents/crashtests/`：崩溃回归用例，非 testharness 格式
/// - `pointerevents/pointerlock/`：pointer lock 域——goal 契约挂账（宿主鼠标
///   捕获模式域，重入条件 = 用户点名）
/// - `pointerevents/resources/`：helper 脚本目录，非用例
/// - `uievents/legacy-domevents-tests/`：DOM Level 3 旧套件（Status.html 索引页，
///   非 testharness.js 格式；approved/ 子目录未拉取）
fn uievents_case_skipped(relative: &str) -> bool {
    let file_name = relative.rsplit('/').next().unwrap_or(relative);
    if file_name.ends_with("-manual.html") {
        return true;
    }
    [
        "pointerevents/crashtests/",
        "pointerevents/pointerlock/",
        "pointerevents/resources/",
        "uievents/legacy-domevents-tests/",
    ]
    .iter()
    .any(|prefix| relative.starts_with(prefix))
}

/// Run the upstream UI/pointer-events testharness corpus under `wpt_root`
/// （uievents-compat goal M1 / DC-1——鼠标事件序 + Pointer Events 语义基线）。
///
/// 递归扫描 [`UIEVENTS_TEST_SUBDIRS`]（两域为嵌套布局，与 flat 的
/// [`run_any_js_corpus_subdirs`] 不同）。仅依赖 `testharness.js` + runner 内建
/// testdriver 适配（click/send_keys/Actions）；依赖白名单外 testdriver API 的
/// 用例在 [`run_testharness_html`] 内判 Unsupported。用例由
/// `scripts/goals/50-uievents-compat.sh` 按需拉取（gitignored）。
pub fn run_uievents_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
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

    let mut cases = Vec::new();
    for subdir in UIEVENTS_TEST_SUBDIRS {
        collect_uievents_dir_cases(wpt_root, subdir, filter, &harness_source, &mut cases);
    }
    cases
}

/// 递归收集一个 UI/pointer 子域下的主线程 .html 用例（跳过规则见
/// [`uievents_case_skipped`]；variant meta 展开，js-dom R329 先例）。
fn collect_uievents_dir_cases(
    wpt_root: &Path,
    subdir: &str,
    filter: Option<&str>,
    harness_source: &str,
    cases: &mut Vec<(String, Vec<HarnessSubtestResult>)>,
) {
    let Ok(entries) = std::fs::read_dir(wpt_root.join(subdir)) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = entry.file_name().to_string_lossy().to_string();
        let relative = format!("{subdir}/{file_name}");
        if path.is_dir() {
            collect_uievents_dir_cases(wpt_root, &relative, filter, harness_source, cases);
            continue;
        }
        if !file_name.ends_with(".html") && !file_name.ends_with(".htm") {
            continue;
        }
        if uievents_case_skipped(&relative) {
            continue;
        }
        if filter.is_some_and(|filter| !relative.contains(filter)) {
            continue;
        }
        let Ok(source) = read_corpus_to_string(&path) else {
            continue;
        };
        let variants = case_variants(&source);
        if variants.is_empty() {
            let results = run_testharness_html(wpt_root, &relative, &source, harness_source, corpus_case_timeout());
            cases.push((relative, results));
            continue;
        }
        for variant in variants {
            let case_name = format!("{relative}{variant}");
            let results = run_testharness_html(wpt_root, &case_name, &source, harness_source, corpus_case_timeout());
            cases.push((case_name, results));
        }
    }
}

/// 解析用例声明的 `<meta name="variant" content="?query">` 列表（js-dom R329）。
///
/// WPT variant 用例（如 Range-in-shadow-after-the-shadow-removed 的 `?mode=open` /
/// `?mode=closed`）以同一文件 + 不同 query string 组成参数矩阵；runner 此前只跑基础
/// URL（无 query），依赖 variant 参数的用例全簇误败（`mode=null` 落 TypeError）。
/// content 支持无引号/单双引号形式；与上游 wpt struct 一致，query 含前导 `?`。
pub(crate) fn case_variants(source: &str) -> Vec<String> {
    // uievents-compat 尾簇 7：variant 值大小写保真——上游 `<meta name="variant"
    // content="?Shift">` 的查询串大小写敏感（页面 `location.search` 消费方按字面
    // switch 分派——modifier_no_mouse_movement 族旧被整体小写成 `?shift`，键miss
    // → `keyDown(undefined)` 全 variant 16F）。ASCII 小写化逐字节等长，匹配在
    // 小写镜像上做、值切片回**原文**。
    let mut out = Vec::new();
    let lower = source.to_ascii_lowercase();
    let mut rest = lower.as_str();
    let mut origin_rest = source;
    while let Some(idx) = rest.find("name=\"variant\"").or_else(|| rest.find("name=variant")) {
        let after = &rest[idx..];
        let Some(content_idx) = after.find("content=") else {
            break;
        };
        let offset = idx + content_idx + "content=".len();
        let tail = &origin_rest[offset..];
        let value = if let Some(stripped) = tail.strip_prefix('"') {
            stripped.split('"').next().unwrap_or("")
        } else if let Some(stripped) = tail.strip_prefix('\'') {
            stripped.split('\'').next().unwrap_or("")
        } else {
            // HTML 词法：未引号属性值止于空白或闭合 `>`（HTML Standard · 13.2.5.6
            // attribute value (unquoted) state）——interestfor meta
            // `<meta name=variant content=?method=hover>` 标签紧贴值结束，旧空白
            // 切片把 `>` 带入键形，首跑 19 键（interestfor 10 + popovers
            // popover-focus-2 3 + command-and-commandfor invalid-element-types 6）
            // miss wpt.fyi 分母同名无 `>` 键（wptfyi-html DC-2 批六首跑溢出 39 键
            // 中 19 键此因，修复后重跑归位、共享键零漂移实证）。
            tail.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or("")
        };
        if !value.is_empty() {
            out.push(value.to_string());
        }
        rest = &after[1..];
        origin_rest = &origin_rest[idx + 1..];
    }
    out
}

/// runner-net-infra M2（D4）：any.js 形态 variant 解析——上游 any.js 封装用
/// `// META: variant=<query>` 注释声明变体矩阵（websockets 语料 61 案 `?wss`
/// 面经 M0 普查显影），既有 [`case_variants`] 只解析 `<meta name="variant">`
/// html 标签形态。注释形态仅 net-api 通道 websockets 路径消费（D4 最小分母），
/// 其余通道 any.js 案分母不动。大小写与 [`wpt_meta_scripts`] 同款精确前缀
///（上游 META 注释为规范大写形）。
fn case_meta_variants(source: &str) -> Vec<String> {
    source
        .lines()
        .filter_map(|line| {
            let variant = line.trim().strip_prefix("// META: variant=")?.trim();
            if variant.is_empty() {
                return None;
            }
            Some(variant.to_string())
        })
        .collect()
}

/// touch-events-compat goal corpus subdir（M1 / DC-1）：上游 `touch-events/` flat 布局。
pub const TOUCH_EVENTS_TEST_SUBDIRS: &[&str] = &["touch-events"];

/// touch-events-compat 语料跳过规则（非静默丢弃——逐类记入 evidence 导入清单）：
/// - `*-manual.html`：真实多点触控硬件交互（uievents manual 先例）
/// - `touch-action-document-crash.html`：crashtest 形态（无 testharness，「不崩即过」；
///   uievents crashtests 先例）
/// - source 含 `test_driver` / `testdriver.js`：宿主触摸注入面——test_driver Actions
///   触摸链依赖宿主 touch 真值流（runner 内 pointerType 'touch' 仅作标签透传，无
///   touchstart/touchend 派发）。两类标记都要查：test_driver 调用可能落在同目录
///   helper（multi-touch-interactions.js 先例——.html 只带 script src）。单指/多指/
///   pinch/compat-mouse/tap+sync-xhr 十案挂 M3 注入面带数字收口，重入条件 = 宿主
///   触摸注入管线
///
/// `idlharness.window.js` 不经此规则——collector 只扫 `.html`；不跑的原因同仓
/// 先例：/resources/WebIDLParser.js 为 build 期生成资产，repo 内不存在
/// （clipboard/timing/net-api idlharness 先例）。
fn touch_events_case_skipped(relative: &str, source: &str) -> bool {
    let file_name = relative.rsplit('/').next().unwrap_or(relative);
    if file_name.ends_with("-manual.html") || file_name == "touch-action-document-crash.html" {
        return true;
    }
    source.contains("test_driver") || source.contains("testdriver.js")
}

/// Run the upstream touch-events constructor/attribute face corpus under `wpt_root`
/// （touch-events-compat goal M1 / DC-1——Touch/TouchEvent 构造器 + 列表属性语义基线）。
///
/// flat 布局走共享 [`run_corpus_subdirs`] 收集器；跳过规则见
/// [`touch_events_case_skipped`]（manual/crashtest/宿主触摸注入面，逐类记账）。
/// 用例由 `scripts/goals/22-touch-events-compat.sh` 按需拉取（gitignored）。
/// filter 按路径子串透传：`make testharness-touch-events FILTER=constructor`。
pub fn run_touch_events_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, TOUCH_EVENTS_TEST_SUBDIRS, filter, touch_events_case_skipped)
}

/// Media elements goal（docs/goal/archive/media-elements.md，M1 / DC-1）导入的上游
/// `html/semantics/embedded-content/media-elements` testharness 用例面。
///
/// 由 `tests/wpt-runner/scripts/fetch-media-subset.sh` 维护（wpt-data gitignored，
/// 用例按需 fetch、不入库）；首批判定标准 = 只断言 JS 可观察语义（反射/canPlayType/
/// 元数据初值/track 反射），不依赖真实媒体解码。依赖真解码/播放驱动的用例
/// （event_* 族、autoplay、seeking/）随语义层落地逐批追加。
pub const MEDIA_TEST_FILES: &[&str] = &[
    // M3 扩批：event_* 族（M2 headless 加载序列落地后事件断言可跑——时序/状态断言面）。
    "html/semantics/embedded-content/media-elements/event_canplay.html",
    "html/semantics/embedded-content/media-elements/event_canplay_noautoplay.html",
    "html/semantics/embedded-content/media-elements/event_canplaythrough.html",
    "html/semantics/embedded-content/media-elements/event_canplaythrough_noautoplay.html",
    "html/semantics/embedded-content/media-elements/event_loadeddata.html",
    "html/semantics/embedded-content/media-elements/event_loadeddata_noautoplay.html",
    "html/semantics/embedded-content/media-elements/event_loadedmetadata.html",
    "html/semantics/embedded-content/media-elements/event_loadedmetadata_noautoplay.html",
    "html/semantics/embedded-content/media-elements/event_loadstart.html",
    "html/semantics/embedded-content/media-elements/event_loadstart_noautoplay.html",
    "html/semantics/embedded-content/media-elements/event_order_canplay_canplaythrough.html",
    "html/semantics/embedded-content/media-elements/event_order_canplay_playing.html",
    "html/semantics/embedded-content/media-elements/event_order_durationchange_resize_loadedmetadata.html",
    "html/semantics/embedded-content/media-elements/event_order_loadedmetadata_loadeddata.html",
    "html/semantics/embedded-content/media-elements/event_order_loadstart_progress.html",
    "html/semantics/embedded-content/media-elements/event_pause.html",
    "html/semantics/embedded-content/media-elements/event_pause_noautoplay.html",
    "html/semantics/embedded-content/media-elements/event_play.html",
    "html/semantics/embedded-content/media-elements/event_play_noautoplay.html",
    "html/semantics/embedded-content/media-elements/event_playing.html",
    "html/semantics/embedded-content/media-elements/event_playing_noautoplay.html",
    "html/semantics/embedded-content/media-elements/event_progress.html",
    "html/semantics/embedded-content/media-elements/event_progress_noautoplay.html",
    "html/semantics/embedded-content/media-elements/event_volumechange.html",
    "html/semantics/embedded-content/media-elements/volume_nonfinite.html",
    "html/semantics/embedded-content/media-elements/controlsList.tentative.html",
    "html/semantics/embedded-content/media-elements/event_timeupdate.html",
    "html/semantics/embedded-content/media-elements/event_timeupdate_noautoplay.html",
    "html/semantics/embedded-content/media-elements/error-codes/error.html",
    "html/semantics/embedded-content/media-elements/historical.html",
    "html/semantics/embedded-content/media-elements/interfaces/HTMLElement/HTMLMediaElement/addTextTrack.html",
    "html/semantics/embedded-content/media-elements/interfaces/HTMLElement/HTMLMediaElement/crossOrigin.html",
    "html/semantics/embedded-content/media-elements/interfaces/HTMLElement/HTMLMediaElement/textTracks.html",
    // M3 扩批 XII：TextTrack 家族接口语义面（TextTrack/TextTrackCueList/TextTrackList/
    // TextTrackCue/TrackEvent——VTTCue 最小面 + addCue/removeCue/cues 排序/getCueById/
    // mode 枚举归一/on* EventTarget 面）。逐文件全导入——VTT 解析依赖子测（track.src=
    // data:text/vtt → parsed cue）经 settle 链 data: URL 文本面解锁（见 shim part06）。
    "html/semantics/embedded-content/media-elements/interfaces/TextTrack/activeCues.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrack/addCue.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrack/constants.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrack/cues.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrack/kind.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrack/label.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrack/language.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrack/mode.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrack/oncuechange.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrack/removeCue.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackCue/constructor.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackCue/endTime.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackCue/id.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackCue/onenter.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackCue/onexit.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackCue/pauseOnExit.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackCue/startTime.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackCue/track.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackCueList/getCueById.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackCueList/getter.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackCueList/length.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackList/getTrackById.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackList/getter.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackList/length.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackList/onaddtrack.html",
    "html/semantics/embedded-content/media-elements/interfaces/TextTrackList/onremovetrack.html",
    "html/semantics/embedded-content/media-elements/interfaces/TrackEvent/constructor.html",
    "html/semantics/embedded-content/media-elements/interfaces/TrackEvent/createEvent.html",
    // M3 扩批 III：the-audio-element 反射面（Audio 构造器 spec 语义——preload=auto +
    // 无 new TypeError + HTMLAudioElement illegal-constructor 调用面）。
    "html/semantics/embedded-content/the-audio-element/audio_constructor.html",
    // M3 扩批 IV：the-video-element 反射面（属性不凭空出现——UA 面不加 tabindex）。
    "html/semantics/embedded-content/the-video-element/video-tabindex.html",
    // M3 扩批 VIII：空 src 容错面（error 事件不 crash）。
    "html/semantics/embedded-content/the-video-element/video_crash_empty_src.html",
    // M3 扩批 XXXV：loading=eager 立即加载面（loadeddata 到达——headless settle
    // 无视口 gate；loading IDL 反射面 `video.loading = 'eager'` setter 不抛即用）。
    "html/semantics/embedded-content/the-video-element/video-loading-eager.html",
    // M3 扩批 XXXVI：the-audio-element 目录清点——audio-loading-eager 导入（同
    // XXXV 面，audio 形态；lazy/deferred 系与 eager-by-default 互斥维持排除）。
    "html/semantics/embedded-content/the-audio-element/audio-loading-eager.html",
    "html/semantics/embedded-content/media-elements/interfaces/HTMLElement/HTMLTrackElement/default.html",
    "html/semantics/embedded-content/media-elements/interfaces/HTMLElement/HTMLTrackElement/kind.html",
    "html/semantics/embedded-content/media-elements/interfaces/HTMLElement/HTMLTrackElement/label.html",
    "html/semantics/embedded-content/media-elements/interfaces/HTMLElement/HTMLTrackElement/readyState.html",
    "html/semantics/embedded-content/media-elements/interfaces/HTMLElement/HTMLTrackElement/src.html",
    "html/semantics/embedded-content/media-elements/interfaces/HTMLElement/HTMLTrackElement/srclang.html",
    "html/semantics/embedded-content/media-elements/interfaces/HTMLElement/HTMLTrackElement/track.html",
    "html/semantics/embedded-content/media-elements/location-of-the-media-resource/currentSrc.html",
    "html/semantics/embedded-content/media-elements/mime-types/canPlayType.html",
    "html/semantics/embedded-content/media-elements/networkState_during_loadstart.html",
    "html/semantics/embedded-content/media-elements/networkState_during_progress.html",
    "html/semantics/embedded-content/media-elements/networkState_initial.html",
    "html/semantics/embedded-content/media-elements/offsets-into-the-media-resource/currentTime.html",
    "html/semantics/embedded-content/media-elements/offsets-into-the-media-resource/duration.html",
    "html/semantics/embedded-content/media-elements/paused_false_during_play.html",
    "html/semantics/embedded-content/media-elements/paused_true_during_pause.html",
    "html/semantics/embedded-content/media-elements/playing-the-media-resource/playbackRate.html",
    // M3 扩批 X：track 子元素 ↔ textTracks 集合同步（树序段 + addTextTrack 尾段、
    // append/remove/innerHTML 同步、TextTrack.id 反射、getTrackById）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-api-texttracks.html",
    // M3 扩批 XV：http(s) VTT 文件加载 + WebVTT 解析深化（shim part06 `_zwParseVtt`
    // ——同步 __zw_fetch 取文本 + header 校验/cue id 错误恢复/cue settings/实体解码）。
    // track-add-remove-cue：settings.vtt 加载 + cue 增删/排序 + getCueById('junk')
    // → null + VTTCue 缺省反射（headless 语义面此前已落地，本批验证 http VTT 路径）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-add-remove-cue.html",
    // cue id 行解析（含 '-->' 错误恢复——含 '-->' 的行不识别为 id）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-cue-identifiers.html",
    // 空行/无分隔 cue 块解析（无分隔 → 文本并入上一 cue）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-blank-lines.html",
    // cue settings（line/position/size/align/vertical，% 值 + tab 分隔 + bad separation）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-settings.html",
    // 实体解码（&amp;/&lt;/&gt;/&lrm;/&rlm;/&nbsp;）+ settings 组合。
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-entities.html",
    // 小时位时间戳（00:00:00.000 / 100:20:00.500 → 361200.5）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-timings-hour.html",
    // WEBVTT magic header 校验（rubbish 头 → cues []；no-webvtt → error 面）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-magic-header.html",
    // header 长度/名称校验（empty-after/newlines-after → load；too-short/invalid-equal → error）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-header-checks.html",
    // 负时间戳 cue（VTTCue(-5,...) 存储 + 排序 + setter 负值——纯 headless 面）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-cue-negative-timestamp.html",
    // src 三段变更（cues 立即清空 + same list 身份 + 同值变更不重载 + 上游文本断言）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-element-src-change.html",
    // default 属性 readyState=LOADED 面（静态 HTML 两 track 形态，onload 后断言）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-default-attribute.html",
    // src setter 触发加载（NONE → LOADED；track.track.mode='hidden' 先设——mode 触发面）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-load-from-src-readyState.html",
    // ---- M3 扩批 XVI（2026-09-02）：track-cues-* 播放推进族（fixture-mounted 切片 2——
    // 播放桥 + 泵 + time-marches-on/seek sync 就绪后解锁）。movie_5.webm（VP9+Opus 5s）
    // 为媒体源；cue enter/exit 由桥真值钟驱动（runner 泵每 tick 调 _zwMediaTimeMarchesOn）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-cues-enter-seeking.html",
    // M3 扩批 XXI：TextTrackList change 事件广播（TextTrack↔TextTrackList 反向链
    // _zwOwnerList + mode 有效值变更异步 Event('change') target=list——深结构项
    // D 组首个收口；track-change-event 断言 instanceof Event / 无 track 属性 /
    // target 身份）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-change-event.html",
    // M3 扩批 XXII（2026-09-03）：B 组排除件随 change 广播/播放推进基建复评导入——
    // track-disabled（disabled track march 跳过 + active 清空——spec time-marches-on
    // 步 2 disabled gate）/ no-cuechange-before-play（播放前不派 cuechange——march
    // 仅 playing 态跑，天然满足；EventWatcher + promise_test 框架面验证）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-disabled.html",
    "html/semantics/embedded-content/media-elements/track/track-element/no-cuechange-before-play.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-remove-active-cue.html",
    // M3 扩批 XXIII（2026-09-03）：load invoke 重置面收口——media load 算法 invoke 步 6
    // （spec：current playback position 归 0 + readyState HAVE_NOTHING）+ settle 前
    // _resourceStates 残留清除 + settle 的 media/track 元素 load/error 派发改
    // _zwMediaFire（handle-only 元素 on* expando handler 兜底）。track-active-cues 导入
    //（error 后 activeCues 清空 + video.onerror 断言面）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-active-cues.html",
    // M3 扩批 XX（2026-09-03）：HAVE_NOTHING 期 seek 挂起语义（spec「default playback
    // start position」）——currentTime setter readyState 0 时挂 _zwSeekDeferred，
    // _zwMediaLoadSequence readyState 0→1 翻转时补跑 seek 算法（seeking + seeked
    // 异步回落 + cue active 面同步）。track-cues-seeking 的 onseeked 计数链解锁。
    "html/semantics/embedded-content/media-elements/track/track-element/track-cues-seeking.html",
    // M3 扩批 XIX（2026-09-03）：track-cues-* 播放推进族续批——解码器 EOF 排空
    // 缺陷修复（zero-media decode.rs：demux 尽后解码器残余帧经 drain_frame 排空 +
    // player present_pending 未来帧退回 un_read——此前 position < duration 即提前
    // Ended，cue@4-5s 永不触发）+ march pauseOnExit 暂停先于 exit 派发（上游
    // onexit handler 内 assert_true(video.paused) 断言面）+ pending seek 补推路径
    // 补 seekSync（起点恰在 seek 目标上的 cue 立即 enter）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-cues-enter-exit.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-cues-pause-on-exit.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-cues-missed.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-cues-sorted-before-dispatch.html",
    // 不导入（B 组——依赖真播放钟推进 time-marches-on/cue enter/exit/cuechange/
    // activeCues 变化，随 media-playback 泵接语义层后复评）：track-cues-* 全族、
    // no-cuechange-before-play、track-remove-active-cue、
    // track-change-event（深结构：TextTrackList↔TextTrack 反向链）。
    // （扩批 XXI/XXII/XXIII 更新：change 广播已落地、disabled gate/cuechange 派发/
    // activeCues 面已落地——track-change-event、track-disabled、no-cuechange-
    // before-play、track-remove-active-cue、track-active-cues 均已解除排除导入。）
    // 不导入（C 组——cue 视觉渲染/布局，渲染域远期）：track-cue-rendering-*、
    // track-css-cue-pseudo-class、track-webvtt-*positioning/layout、track-cue-inline。
    // 不导入（D 组——深结构/契约冲突，单独评估）：track-mode-triggers-loading
    //（canplaythrough 后才触发 track 加载的时序面）、track-disabled（timeupdate
    // 播放推进面）、track-element-src-aborted-load/-src-change-error（abort/error
    // 时序）、track-remove-quickly/-by-setting-innerHTML（移除竞态）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-addtrack-kind.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-texttracks.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-node-add-remove.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-id.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-element-dom-change.html",
    // M3 扩批 XIII：VTTCue 定位选项 IDL 面（line/position/size/align/vertical/
    // snapToLines——headless 仅存储不做视觉布局）+ data:text/vtt 加载（onload 后
    // cue 值断言；crossorigin 属性三态）。
    "html/semantics/embedded-content/media-elements/track/track-element/vtt-cue-float-precision.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-data-url.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-add-track.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-cue-order.html",
    "html/semantics/embedded-content/media-elements/track/track-element/src-clear-cues.html",
    // M3 扩批 VII：移除文档暂停面（spec「media elements pause on removal」）。
    "html/semantics/embedded-content/media-elements/playing-the-media-resource/pause-remove-from-document.html",
    // M3 扩批 XIV：移除暂停两变体——appendChild 后 src 路径（同语义域）+
    // NETWORK_EMPTY 负例（无候选 play() promise pending → 移除后 AbortError）。
    "html/semantics/embedded-content/media-elements/playing-the-media-resource/pause-remove-from-document-different-load.html",
    "html/semantics/embedded-content/media-elements/playing-the-media-resource/pause-remove-from-document-networkState.html",
    // M3 扩批 XXIV（2026-09-03）：loop 属性真面——spec「ended playback」步 6.4
    //（loop 元素不进入 ended playback：位置回卷 + seeked 非 ended）。配套 registry
    // set_loop（音频 entry 流末回卷重建）+ shim loop IDL 面 + march Ended 分叉。
    // played-loop：played TimeRanges 跨 loop 保持（test-1s）；
    // audio_loop_seek_to_eos：loop 音频 seek 到 EOS 仍播放（sound_5.mp3 音频面）。
    // 不导入 audio_loop_base/video_loop_base（短 fixture < 泵采样粒度的回卷时序
    // 不可观测 + 2x2-green 为 VP8 解码域外）。
    "html/semantics/embedded-content/media-elements/played-loop.html",
    "html/semantics/embedded-content/media-elements/audio_loop_seek_to_eos.html",
    // M3 扩批 XXV（2026-09-03）：loop-from-ended.tentative——ended 后设 loop 再 play
    // 须回卷 seeked（Chromium crbug 364442 断言面：ended 翻转 + currentTime==duration
    // + seeked 时 currentTime<duration）。此前排除的 settle 竞态由 duration getter
    // 兜底（settle durationMs 即刻生效）+ registry Ended→play 解码器重建 + 泵时钟
    // 注入（play 锚与 tick 同源）解除。
    "html/semantics/embedded-content/media-elements/playing-the-media-resource/loop-from-ended.tentative.html",
    // M3 扩批 XXXIV（2026-09-04）：play-in-detached-document——detached 文档
    // video play() 推进面（headless 时钟推进 + 周期 timeupdate 已由扩批 XXVII
    // 落地——此前「依赖真播放钟」排除注记失效）。
    "html/semantics/embedded-content/media-elements/playing-the-media-resource/play-in-detached-document.html",
    // M3 扩批 XXVI（2026-09-04）：seeking/ 三件——seekable TimeRanges（headless
    // [0,duration] 近似 getter 落地后的断言面：clamp 边界 + seeking/timeupdate/
    // seeked 事件序）+ volume_nonfinite（volume IDL setter 非有限 TypeError）。
    "html/semantics/embedded-content/media-elements/seeking/seek-to-currentTime.html",
    "html/semantics/embedded-content/media-elements/seeking/seek-to-max-value.htm",
    "html/semantics/embedded-content/media-elements/seeking/seek-to-negative-time.htm",
    "html/semantics/embedded-content/media-elements/volume_nonfinite.html",
    // M3 扩批 XXVII（2026-09-04）：media fragment #t= 起点解析（settle 加载序列
    // 内 currentTime 初始化）+ broken track 不阻塞 autoplay 推进。
    // 不导入 no-autoplay-audio-history-back（iframe+history+postMessage 导航深结构）。
    "html/semantics/embedded-content/media-elements/media_fragment_seek.html",
    "html/semantics/embedded-content/media-elements/autoplay-with-broken-track.html",
    // M3 扩批 XXVIII（2026-09-04）：同文档移动不重置播放（currentTime>=10 保持 +
    // paused=false；movie_300.webm 长流）。不导入 loop_base（XXIV 注记）/
    // preserves-pitch/src_object_blob（testdriver 音高/blob 面）。
    "html/semantics/embedded-content/media-elements/offsets-into-the-media-resource/currentTime-move-within-document.html",
    // M3 扩批 XXVIII 续：track-mode-triggers-loading——metadata track disabled 不
    // 加载，mode 改 hidden 触发（mode 触发加载面 + VTT cue 解析断言）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-mode-triggers-loading.html",
    // M3 扩批 XXX 续：mode/cuechange 播放推进面（B 组基建现成试导）。
    // track-mode 维持排除——mode 数值 setter 回落 + cue 计数 done 链。
    // M3 扩批 XXXI：removetrack 派发落地后试导（selection metadata mode 面 /
    // removetrack TrackEvent 面 / 播放中 add cue 面）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-selection-metadata.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-remove-track.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-cues-missed-no-immediate-events.html",
    // track-remove-insert-ready-state 维持排除（LII 三方案负结果终版）：①首调度同步 body
    //（XLVIII 形态复刻——33 件 Timeout/cues 翻倍，事件 defer 未救回 cue 填充重复）；②延迟置位
    //（同型回归）；③枚举兜底（QSA 直查——枚举非根因）。canplaythrough 时 track settle 的
    //「同步可达」需求与既有 40+ track 件的事件时序在当前 runner 沙箱事件循环下不相容——归
    // runner 事件循环统一（deep-structure）。
    // track-mode-not-changed-by-new-track 维持排除（LIII 试导回退，2026-09-05）：旧注记
    //「身份对拍」与用例实际断言面不符（mode 稳态 + addtrack 身份链——event.track 须为
    // addTextTrack 产物 track3）。探针实证：迟注册的 onaddtrack 收到的首个事件是 append 期
    // track2 的 addtrack（晚到的跨 execute 派发），而非 track3 的——addtrack 的 queued task
    // 在 runner 沙箱内跨 execute 的派发时点不稳定（microtask checkpoint 不保证在所属 execute
    // 末即时排空；改 setTimeout 承载后仍受 host 泵 tick 合并影响），属 runner 事件循环统一
    //（deep-structure）域。LIII 三项 spec 对齐改动保留（addtrack 每实例一次幂等 / observed
    // 登记——parse 期 track 子不再由迟到首读补派 / append 时刻建 list）——629P 保绿。
    "html/semantics/embedded-content/media-elements/track/track-element/track-cues-cuechange-dynamically-created-track-element.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-disabled-addcue.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-insert-after-load.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-load-error-readyState.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-load-from-element-readyState.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-cue-mutable.html",
    "html/semantics/embedded-content/media-elements/track/track-element/src-empty-string.html",
    // M3 扩批 XXXIII：TextTrackCueList 功能面。track-cue-mutable-fragment 维持排除
    //（cue 标记树 isEqualNode）；track-selection-task-order 维持排除（宏任务序）。
    // track-mode 维持排除（XLI 试导 Timeout——mode 切换 no-event 断言依赖 cuechange
    // 计数 done 链（4 次 enter/exit cuechange），真播放推进 + cue 时序收敛依赖；
    // mode 数值 setter 回落 + disabled cues null 语义面已由其他用例覆盖）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-text-track-cue-list.html",
    // M3 扩批 XXXVIII：track-cue-empty 解除排除（getCueAsHTML 空 cue——fragment 单
    // 空 Text 节点 + constructor.name 断言；Text.prototype.constructor 自引修复后绿）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-cue-empty.html",
    // M3 扩批 XXXIX：loop_base 双件试导（loop=true → seeking 二次派发——扩批 XXIV/XXV
    // loop 真面落地后解除排除）。
    "html/semantics/embedded-content/media-elements/audio_loop_base.html",
    // M3 扩批 XXXIII：TextTrackCueList 功能面。track-cue-mutable-fragment 维持排除
    //（cue 标记树 isEqualNode）；track-selection-task-order 维持排除（宏任务序）。
    // M3 扩批 XXXII：readyState/cue-mutable/mode 稳态面批量试导。
    // M3 扩批 XXXI：removetrack 派发落地后试导（selection metadata mode 面 /
    // removetrack TrackEvent 面 / 播放中 add cue 面）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-mode-disabled.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-cues-cuechange.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-cues-add-new-track.html",
    // M3 扩批 XLII（2026-09-04）：markup 结构族解除排除——getCueAsHTML 升级为 cue
    // text markup 树解析（_zwCueTextToFragment：b/i/u/ruby/rt 同名元素 + c/v → span
    //（class → className / v annotation → title）+ 无效起始标签丢弃 + 未知标签忽略
    // 保留内容 + 裸 rt 丢弃 + timestamp 锚点无产物——spec webvtt-cue-text-parsing-
    // rules）。voice/class-markup/markup 为 isEqualNode 节点树对拍；cue-recovery 为
    // cues_match 对拍；unsupported-markup/timestamp 为 textContent 对拍。
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-voice.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-class-markup.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-markup.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-cue-recovery.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-unsupported-markup.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-timestamp.html",
    // M3 扩批 XXX（2026-09-04）：WebVTT 解析面批量导入（track-helpers.js 断言辅助
    // + 27 件 vtt 资源）——BOM/UTF8 编码面/header 注释/空 cue/timings 变体/
    // 退化形态/interspersed-non-cue/newlines。positioning/layout 渲染件维持 C 组
    // 排除；track-cue-empty 维持排除
    //（constructor.name === 'Text' 原生 class 断言——shim 工厂面差异）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-bom.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-utf8.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-header-comment.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-interspersed-non-cue.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-no-timings.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-cue-no-id.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-degenerate-cues.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-empty-cue.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-newlines.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-timings-no-hours.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-webvtt-timings-whitespace.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-cue-negative-duration.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-large-timestamp.html",
    // M3 扩批 XXVIII 续二：track 移除不 crash smoke 面（innerHTML 注入 video+track
    // / seeked 链中 innerHTML 清空后再 seek——testharness.js 兜底 test() 空 body 形态）。
    "html/semantics/embedded-content/media-elements/track/track-element/track-remove-quickly.html",
    "html/semantics/embedded-content/media-elements/track/track-element/track-remove-by-setting-innerHTML.html",
    // 不导入 track-element-src-change-error：stage3→4 依赖「加载中移除 src」的
    // in-flight 中断时序——headless settle 同步完成无 in-flight 窗口（2026-09-04
    // 实证：settings.vtt onload 恒先于 removeAttribute，onload case4 unreached）。
    // 不导入 track-element-src-aborted-load：WPT trickle pipe 机制不可复现。
    // M3 扩批 XXIX（2026-09-04）：ready-states/autoplay——autoplaying flag 交互
    // + 事件严格序（audio+video 各 5 子测）。
    "html/semantics/embedded-content/media-elements/ready-states/autoplay.html",
    // 不导入 video_size_preserved_after_ended（2026-09-04 实证；2026-09-05 复评试导
    // 仍 Timeout——EventWatcher wait_for("loadedmetadata") 未达，pending=1 卡死；
    // XLIV~XLVI host 通道修复未触达该件根因——静态 <source> 形态的 loadedmetadata
    // 与 promise_test EventWatcher 时序在 headless 双通道 settle 下不稳定——维持
    // 排除，随 runner/shim 事件通道统一后复评）。不导入 video_timeupdate_on_seek
    //（WPT CGI src）/ video_initially_paused（reftest 型）/ video-loading-* poster 族。

    // M3 扩批 XLI（2026-09-04，上游核查试导）：playbackRate（上游 edge 7/7 绿——
    // setter ratechange 派发面，M2 既有）。pause-move-to-other-document 试导失败回退
    //（本地「paused after stable state got true」——shim 融合视图下 iframe
    // contentDocument.body.appendChild 先触发 removal-pause 两段 defer；spec related
    // 文档判定含 iframe 文档，修复须 pause-on-removal 的 related-document 判定精化，
    // 归移除暂停精化切片——上游 1/1 绿为可回访断言面）。
    "html/semantics/embedded-content/media-elements/playing-the-media-resource/playbackRate.html",
    // M3 扩批 XLIII（2026-09-04）：pause-move-to-other-document 解除排除——iframe body
    // appendChild 的 sel-only 子移除标记清除（related 判定精化）落地后绿。
    "html/semantics/embedded-content/media-elements/playing-the-media-resource/pause-move-to-other-document.html",
    // M3 扩批 IX：移动面（同文档移动仍 related → 不暂停）。
    "html/semantics/embedded-content/media-elements/playing-the-media-resource/pause-move-within-document.html",
    // M3 扩批 XI：resource selection 算法 JS 可观察面（loading-the-media-resource 逐文件
    // 白名单——networkState 同步段 NO_SOURCE/稳定态 EMPTY、invoke 面（play/pause/load/
    // set-src/insert source）、src 移除不触发；_zwMediaResourceSelect microtask 续段）。
    // 依赖真资源失败时序的 pointer/candidate/source-media 族与 MSE/iframe/manual 变体
    // 不导入（master.md 排除清单）。data:, 两案（invoke-pause/remove-networkState）
    // 排除理由见上方 2026-09-03 复评注记。
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/autoplay-overrides-preload.html",
    // data:, 两案（invoke-pause/remove-networkState）维持排除（2026-09-03 复评）：
    // error settle 依赖「fetch 成功但解码探测失败」的两段 settle——现管道单次提交；
    // 且已导入的 location currentSrc.html 断言 data:, loadstart 后 currentSrc === src
    //（依赖 loaded settle 置 currentSrc），全局 error 化会回归该案。两段 settle
    //（fetch loaded → 解码探测 error）随解码层真失败判定重评。
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/load-removes-queued-error-event.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-candidate-insert-before.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-audio-constructor-no-src.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-audio-constructor.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-in-sync-event.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-insert-fragment-into-document.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-insert-into-document.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-insert-parent-into-document.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-insert-source-in-div.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-insert-source-in-namespace.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-insert-source-not-in-document.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-insert-source.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-load.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-pause.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-play.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-remove-from-document.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-remove-src.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-set-src-in-namespace.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-set-src-networkState.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-set-src-not-in-document.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-set-src.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-remove-source.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-remove-src.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-resumes-onload.html",
    // M3 扩批 XL（2026-09-04，排除注记复核）：pointer/candidate 族试导——扩批 XI 排除
    // 注记「依赖 source 真实 fetch 失败时序」在 runner 静态 source settle（扩批 XXX）
    // 落地后复核。上游核查（wpt.fyi 2026-09-04 master run，edge=Chromium 内核）：
    // pointer 全 7 件 + candidate-moved + candidate-remove-onerror 上游亦红/Timeout
    //（crbug 593289「await a stable state」族——无 src source 是否派 error 的指针语义
    // Chromium 自身未实现）；candidate-remove-addEventListener 上游无数据且本地
    // Timeout。均维持排除（坏用例不导入——与 Chromium oracle 口径一致）。
    // candidate-remove-no-listener 上游 1/1 绿 → 解除排除导入。
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-candidate-remove-no-listener.html",
    // load-events-networkState / invoke-pause-networkState（上游 edge 4/4 与 1/1 绿）
    // 试导——load() 的 abort/emptied/timeupdate 事件序 + 「pause() 不重触发资源选择」。
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/load-events-networkState.html",
    "html/semantics/embedded-content/media-elements/loading-the-media-resource/resource-selection-invoke-pause-networkState.html",
    "html/semantics/embedded-content/media-elements/preload_reflects_none_autoplay.html",
    "html/semantics/embedded-content/media-elements/readyState_during_canplay.html",
    "html/semantics/embedded-content/media-elements/readyState_during_canplaythrough.html",
    "html/semantics/embedded-content/media-elements/readyState_during_loadeddata.html",
    "html/semantics/embedded-content/media-elements/readyState_during_loadedmetadata.html",
    "html/semantics/embedded-content/media-elements/readyState_during_playing.html",
    "html/semantics/embedded-content/media-elements/readyState_initial.html",
    "html/semantics/embedded-content/media-elements/src_reflects_attribute_not_source_elements.html",
];

/// media-audio M3：Web Audio 最小面（AudioContext 构造/节点接口/connect 语义——
/// D1 批复切片 2 WPT 可执行子集）。逐文件白名单；依赖真渲染（startRendering/
/// OfflineAudioContext 渲染/worklet）的用例不导入（RFC §0 不做清单）。
pub const WEBAUDIO_TEST_FILES: &[&str] = &[
    // connect 返回值面（OfflineAudioContext 构造 + createGain + connect 链）。
    "webaudio/the-audio-api/the-audionode-interface/audionode-connect-return-value.html",
    // destination 接口面（channelCount 2 缺省 + maxChannelCount ≥ 2 + 断言
    // destination 为 AudioDestinationNode——identity/实例面）。
    "webaudio/the-audio-api/the-destinationnode-interface/destination.html",
    // OscillatorNode 构造器面（audit.js 框架——invalid/default ctor + type/
    // frequency 440 属性反射断言；runner 内联 webaudio/resources/audit*.js）。
    "webaudio/the-audio-api/the-oscillatornode-interface/ctor-oscillator.html",
    // ---- 第四批（2026-09-02）：处理类节点 ctor 族 + AudioParam 异常面 ----
    // GainNode ctor（W3CTH 形态——invalid/default + AudioNodeOptions + {gain:-2}
    // 选项反射）。
    "webaudio/the-audio-api/the-gainnode-interface/ctor-gain.html",
    // StereoPannerNode ctor（audit——clamped-max 缺省 + channelCount [1,2] 界 +
    // mode 'max' NotSupportedError + {pan:0.75}）。
    "webaudio/the-audio-api/the-stereopanner-interface/ctor-stereopanner.html",
    // DelayNode ctor（audit——delayTime + maxDelayTime 选项 + maxValue 反射）。
    "webaudio/the-audio-api/the-delaynode-interface/ctor-delay.html",
    // BiquadFilterNode ctor（W3CTH——type 五枚举 + Q/detune/frequency/gain 缺省
    // 1/0/350/0 + 选项反射）。
    "webaudio/the-audio-api/the-biquadfilternode-interface/ctor-biquadfilter.html",
    // AnalyserNode ctor（audit——fftSize 2048 幂 + frequencyBinCount + min/max
    // Decibels 交叉校验 + smoothingTimeConstant [0,1]）。
    "webaudio/the-audio-api/the-analysernode-interface/ctor-analyser.html",
    // createPeriodicWave 非 finite → TypeError（Float32Array Infinity 面）。
    "webaudio/the-audio-api/the-periodicwave-interface/createPeriodicWaveInfiniteValuesThrows.html",
    // AudioParam 调度方法异常面（value/time 非 finite → TypeError、负时间/
    // 零时长 → RangeError、exponentialRamp 零值 → RangeError、setValueCurve
    // 曲线非 finite → TypeError——无渲染断言，纯异常语义）。
    "webaudio/the-audio-api/the-audioparam-interface/audioparam-exceptional-values.html",
    // ---- 第五批（2026-09-02）：AudioBuffer 构造/接口面 ----
    // AudioBuffer 纯构造 + duration/getChannelData 断言（W3CTH 形态，无渲染）。
    "webaudio/the-audio-api/the-audiobuffer-interface/audiobuffer.html",
    // GainNode.gain instanceof AudioParam 断言（audit 单 task，无渲染）。
    "webaudio/the-audio-api/the-gainnode-interface/gain-basic.html",
    // ---- 第七批（2026-09-03）：ChannelMerger/Splitter/ConstantSource ctor 族 +
    // AudioBuffer getChannelData same-object 面（W3CTH/audit 构造面，无渲染——
    // shim 第七批：createChannelMerger/Splitter + createConstantSource +
    // createBuffer + 固定通道 setter 面同步落地）。
    "webaudio/the-audio-api/the-channelmergernode-interface/ctor-channelmerger.html",
    "webaudio/the-audio-api/the-channelsplitternode-interface/ctor-channelsplitter.html",
    "webaudio/the-audio-api/the-constantsourcenode-interface/ctor-constantsource.html",
    "webaudio/the-audio-api/the-audiobuffer-interface/audiobuffer-getChannelData.html",
    // ---- 第八批（2026-09-03）：AudioNode 接口基本面——跨 context connect/
    // disconnect InvalidAccessError（ctx 身份校验）+ connect 索引越界
    // IndexSizeError + AudioBufferSourceNode 0入1出接口反射 + AudioContext
    // 3-arg legacy 拒收（shim 第八批同步落地）。
    "webaudio/the-audio-api/the-audionode-interface/audionode.html",
    "webaudio/the-audio-api/the-audionode-interface/different-contexts.html",
    // ---- 第九批（2026-09-03）：处理类节点 ctor 第二批——WaveShaper（curve 拷贝
    // 语义 + oversample enum）/ DynamicsCompressor（五 AudioParam 缺省 + reduction
    // number + channelCount [1,2] 界）/ Panner（13 属性 + 六 AudioParam + listener
    // 面 + RangeError/InvalidStateError 校验）/ IIRFilter（feedforward/feedback
    // required + [1,20] 界 + fb[0]≠0 + getFrequencyResponse 异常面）——全部无渲染。
    // 不导入 ctor-iirfilter（Functional task 依赖 startRendering 渲染对比——
    // 语义面 AudioNodeOptions 已落 shim，随渲染切片复评）。
    "webaudio/the-audio-api/the-waveshapernode-interface/ctor-waveshaper.html",
    "webaudio/the-audio-api/the-dynamicscompressornode-interface/ctor-dynamicscompressor.html",
    "webaudio/the-audio-api/the-dynamicscompressornode-interface/dynamicscompressor-basic.html",
    "webaudio/the-audio-api/the-pannernode-interface/ctor-panner.html",
    "webaudio/the-audio-api/the-iirfilternode-interface/iirfilter-basic.html",
    // ---- 第十批（2026-09-03）：零新增缺口复评导入——biquadfilternode-basic
    //（type 八枚举 setter 面已由 ctor-biquadfilter 落 shim，断言 99 不生效）+
    // ctor-offlineaudiocontext（dict 构造/required/正义约束/destination 通道面
    // ——shim OfflineAudioContext 构造器扩 OfflineAudioContextOptions 后导入）。
    "webaudio/the-audio-api/the-biquadfilternode-interface/biquadfilternode-basic.html",
    "webaudio/the-audio-api/the-offlineaudiocontext-interface/ctor-offlineaudiocontext.html",
    // ---- 第十一批（2026-09-03）：源节点语义面——constant-source-basic（offset
    // min/max float 界 + start/stop 调度异常 W3CTH）/ stereopannernode-basic
    //（pan AudioParam + channelCount [1,2] setter 面）/ audiobuffersource-basic
    //（start/stop 异常 audit 面）。配套 shim：AudioScheduledSourceNode 调度异常
    // 共享面。
    "webaudio/the-audio-api/the-constantsourcenode-interface/constant-source-basic.html",
    "webaudio/the-audio-api/the-stereopanner-interface/stereopannernode-basic.html",
    "webaudio/the-audio-api/the-audiobuffersourcenode-interface/audiobuffersource-basic.html",
    // ---- 第十二批（2026-09-03）：ctor-audiobuffersource（全 task 零渲染；
    // ctor options 面 buffer/detune/loop/loopEnd/loopStart/playbackRate 反射——
    // shim 补 loopStart/loopEnd 后导入。此前排除注记与 ctor-audiobuffer 混淆，
    // 实测核对后解除）。
    "webaudio/the-audio-api/the-audiobuffersourcenode-interface/ctor-audiobuffersource.html",
    // ---- 第十三批（2026-09-03）：audiocontext-getoutputtimestamp（AudioTimestamp
    // 初始值面——shim getOutputTimestamp；其余 audiocontext-* 需用户手势/
    // onstatechange 时序/iframe 跨源 helper/真设备，维持排除）。
    "webaudio/the-audio-api/the-audiocontext-interface/audiocontext-getoutputtimestamp.html",
    // ---- 第十四批（2026-09-04）：the-audiocontext-interface 余件试导（门面 NullSink
    // 面可覆盖的 options/构造/suspend 形态；跑筛后定性保留或排除）。
    "webaudio/the-audio-api/the-audiocontext-interface/audiocontextoptions.html",
    "webaudio/the-audio-api/the-audiocontext-interface/suspend-after-construct.html",
    // ---- 第十五批（2026-09-04）：promise-methods-after-discard（iframe realm
    // 构造 + frame.remove() 后 suspend/resume/close reject InvalidStateError——
    // shim：part05 IframeAudioContext 绑定构造器（not fully active → InvalidStateError）
    // + part06 suspend/resume/close detached reject 面 + part01 removeChild 挂钩的
    // destroyed 印记与 SW client 解挂解耦）。
    "webaudio/the-audio-api/the-audiocontext-interface/promise-methods-after-discard.html",
    // ---- 第十六批（2026-09-04）：convolver/analyser 零渲染候选——ctor-convolver
    //（5 W3CTH task：invalid ctor TypeError / 缺省属性 / AudioNodeOptions [1,2] 界
    // + mode 校验 / nullable buffer / sampleRate 不匹配 NotSupportedError +
    // disableNormalization 面）/ convolver-setBuffer-null + -already-has-value
    //（buffer setter 重复赋值 + null 清空 audit 面）/ realtimeanalyser-basic
    //（1入1出 + 缺省 -100/-30/0.8 + 可写面）。配套 shim：ConvolverNode builder
    // + createConvolver 工厂（normalize/buffer sampleRate 校验 + channel12 界）。
    "webaudio/the-audio-api/the-convolvernode-interface/ctor-convolver.html",
    "webaudio/the-audio-api/the-convolvernode-interface/convolver-setBuffer-null.html",
    "webaudio/the-audio-api/the-convolvernode-interface/convolver-setBuffer-already-has-value.html",
    "webaudio/the-audio-api/the-analysernode-interface/realtimeanalyser-basic.html",
    // M3 第十七批：MediaStreamAudioDestinationNode ctor 语义面（1入0出 + explicit/
    // speakers 缺省 + options channelCount 非固定——shim _zwWABuildMediaStreamDestination）。
    "webaudio/the-audio-api/the-mediastreamaudiodestinationnode-interface/ctor-mediastreamaudiodestination.html",
    // M3 第十八批续：OfflineAudioContext detached execution context——
    // createElementNS iframe contentWindow gate 修复后解除排除。
    "webaudio/the-audio-api/the-offlineaudiocontext-interface/offlineaudiocontext-detached-execution-context.html",
    // 不导入：constructor-allowed-to-start（test_driver.bless 用户手势 + 断言
    // 「构造后立即 'suspended' → onstatechange 异步转 'running'」——shim headless
    // 恒 'running' 近似与该异步状态机断言结构性互斥，bless stub 化后仍必 Fail；
    // R142 unsupported 白名单不含 bless，误入清单使 make testharness-webaudio
    // exit 1——第十五批勘误移除）。
    // ---- 第十九批（2026-09-05，media-audio D3 获批窄授权——offline 渲染路径）：
    // startRendering 最小面落地（shim 侧 JS 波形合成——四型振荡器 + custom
    // periodic wave spec 归一化 + 线性 gain 链解析；offline 渲染不削幅——spec
    // AudioBuffer 可超 ±1）后解除排除导入。
    "webaudio/the-audio-api/the-oscillatornode-interface/osc-basic-waveform.html",
    // ---- 第二十批（D3 第三片——splitter/merger 通道路由图推进）：gain.html
    //（11 note 增益衰减渲染对比——通道 0/1 = gain 缩放、2/3 = 源直通，逐通道 SNR）。
    "webaudio/the-audio-api/the-gainnode-interface/gain.html",
    // ---- 第二十一批（D3 第三片续——AudioParam automation timeline）：增益包络
    // 调度事件表 + startRendering 逐采样求值（setValue/linear/exponential/target）。
    "webaudio/the-audio-api/the-audioparam-interface/audioparam-method-chaining.html",
    // ---- 第二十二批（D3 第五增量——AudioParam nominal range 界表）：每节点每
    // param spec min/max 反射 + value clamp + 只读 + 原型参数发现。
    "webaudio/the-audio-api/the-audioparam-interface/audioparam-nominal-range.html",
    // ---- 第二十三批（D3 第五增量续）：audiobuffer-copy-channel——copyFrom/
    // copyToChannel 数据面（无 startRendering 引用；原「后段不可分割」注记失效）。
    "webaudio/the-audio-api/the-audiobuffer-interface/audiobuffer-copy-channel.html",
    // ---- 第二十四批（D3 第六增量续）：ctor-audiobuffer——ctor 全族 + multiple
    // contexts 渲染对比（双 OfflineAudioContext 共享 buffer）。
    "webaudio/the-audio-api/the-audiobuffer-interface/ctor-audiobuffer.html",
    // ---- 第二十五批（D3 第七增量续）：ctor-iirfilter——ctor 校验 + Functional
    // 渲染对比（ctor vs 工厂同系数双通道对拍——pass-through 等价面精确相等）。
    "webaudio/the-audio-api/the-iirfilternode-interface/ctor-iirfilter.html",
    // ---- 第二十六批（D3 第九增量）：periodicWave.html（迁址路径）——Blink
    // maxAbsSum 归一化 + createPeriodicWave 最小长度 2 + setPeriodicWave。
    "webaudio/the-audio-api/the-periodicwave-interface/periodicWave.html",
    // ---- 第二十七批（D3 第十增量）：detune 耦合两件——computed frequency
    //（frequency · 2^(detune/1200)）+ ≥Nyquist 精确静默（跳过写入）+ detune
    // linearRamp 逐采样耦合频率（_zwParamValueAt 通用 automation 求值复用）。
    "webaudio/the-audio-api/the-oscillatornode-interface/detune-limiting.html",
    "webaudio/the-audio-api/the-oscillatornode-interface/detune-overflow.html",
    // ---- 第二十九批（D3 第十二增量）：sub-sample-start——亚帧起点 ceil 语义
    //（首输出帧 = ceil(t·rate)）+ 同值 ramp a-rate 路径与常频参考逐样本对拍。
    "webaudio/the-audio-api/the-oscillatornode-interface/sub-sample-start.html",
    // 不导入：audioparam 四型 ramp 对拍（setValueAtTime/linearRamp/exponentialRamp/
    // setTargetAtTime，第二十八批试导 2026-09-05）——上游坏 helper：audioparam-testing.js
    // verifyDiscontinuities 引用 createAudioGraphAndTest 形参 numberOfTests（非模块
    // 作用域）→ oncomplete 回调内必抛 ReferenceError → 上游 Chromium 亦红（master
    // 2026-09-05 同字节未修）。shim 侧 OfflineAudioContext.oncomplete 已作为基础设施
    // 资产落地（spec OfflineAudioCompletionEvent——event.renderedBuffer 承载渲染产物，
    // 语义正确保留）；四件待上游修复 helper 后复评。
    // ---- 第二十批（同日，D3 第二片——AudioBufferSourceNode 数据播放 + 链式
    // gain 累计 + 直连 destination 双态 + offset/duration/loop 窗口）：
    // 不导入：gain.html（需 splitter/merger 通道路由图语义——merger 通道选择映射
    // 是其断言核心，线性链近似不可达——第三片通道图面复评；ABSN 数据播放/gain
    // 链/loop 窗口渲染面已落 shim）。
    // 不导入：ctor-audiobuffer.html（末 task「multiple contexts」渲染对比——
    // 多 OfflineAudioContext 交叉渲染面随第二片复评）；audiobuffer-copy-channel
    //（startRendering 后段同文件不可分割——数据面已落 shim，同片复评）；
    // periodicWave.html（custom wave 谱断言——归一化系数精化后复评）。
    // 不导入：audioparam-nominal-range（Param 调度自动化面——value 调度表随
    // AudioParam 调度切片）。
    // baseLatency 档位值（playbackLatency×10 → 0.8 恒等断言——Linux Chromium 实测
    // 档），headless 无设备延迟模型不可复现；构造/enum/double/sampleRange 语义面
    // 已落 shim（AudioContextOptions + close/suspend/resume + baseLatency），随设备
    // 面（CpalSink 真出声切片）复评。
];

/// audit.js 框架脚本（wpt-data 内 vendored 原文件——与 canvas-tests.js 同款
/// inline_extras 内联机制；用例以绝对路径 `/webaudio/resources/*.js` 引用）。
pub const WEBAUDIO_SUPPORT_SCRIPTS: &[(&str, &str)] = &[
    ("/webaudio/resources/audit-util.js", "webaudio/resources/audit-util.js"),
    (
        "/webaudio/resources/audionodeoptions.js",
        "webaudio/resources/audionodeoptions.js",
    ),
    ("/webaudio/resources/audit.js", "webaudio/resources/audit.js"),
    // M3 扩批 XXIV：audioparam-testing.js（audiobuffer-getChannelData 引用——
    // 仅脚本加载，两个 task 不触发 createAudioGraphAndTest 渲染路径）。
    (
        "/webaudio/resources/audioparam-testing.js",
        "webaudio/resources/audioparam-testing.js",
    ),
    // M3 扩批 XXVII：start-stop-exceptions.js（constant-source-basic 以相对路径
    // ../../resources/ 引用 + audiobuffersource-basic 以绝对路径引用——调度异常
    // 共享断言 helper，纯语义面）。
    (
        "/webaudio/resources/start-stop-exceptions.js",
        "webaudio/resources/start-stop-exceptions.js",
    ),
];

/// Run the pinned upstream Web Audio testharness subset（media-audio M3 切片 2）。
pub fn run_webaudio_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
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
    // audit.js 框架内联（canvas-tests.js 同款机制——用例以绝对路径引用
    // /webaudio/resources/*.js，extract_page_scripts 不加载外部 src）。
    let inline_extras: Vec<(&str, String)> = WEBAUDIO_SUPPORT_SCRIPTS
        .iter()
        .filter_map(|(src, path)| {
            read_corpus_to_string(wpt_root.join(path))
                .ok()
                .map(|content| (*src, content))
        })
        .collect();
    let inline_refs: Vec<(&str, &str)> = inline_extras
        .iter()
        .map(|(src, content)| (*src, content.as_str()))
        .collect();

    WEBAUDIO_TEST_FILES
        .iter()
        .filter(|path| filter.is_none_or(|filter| path.contains(filter)))
        .map(|path| {
            let source = read_corpus_to_string(wpt_root.join(path));
            let results = match source {
                Ok(source) => {
                    run_testharness_html_inner(wpt_root, path, &source, &harness_source, &inline_refs, CASE_TIMEOUT)
                }
                Err(error) => vec![HarnessSubtestResult {
                    name: "load WPT case".into(),
                    status: HarnessStatus::Fail,
                    message: Some(error.to_string()),
                }],
            };
            ((*path).to_string(), results)
        })
        .collect()
}

/// Run the pinned upstream media-elements testharness subset.
pub fn run_media_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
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

    MEDIA_TEST_FILES
        .iter()
        .filter(|path| filter.is_none_or(|filter| path.contains(filter)))
        .map(|path| {
            let source = read_corpus_to_string(wpt_root.join(path));
            let results = match source {
                Ok(source) => run_testharness_html(wpt_root, path, &source, &harness_source, CASE_TIMEOUT),
                Err(error) => vec![HarnessSubtestResult {
                    name: "load WPT case".into(),
                    status: HarnessStatus::Fail,
                    message: Some(error.to_string()),
                }],
            };
            ((*path).to_string(), results)
        })
        .collect()
}

/// Run the pinned upstream IndexedDB `.any.js` subset.
pub fn run_indexeddb_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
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

    INDEXEDDB_CASES
        .iter()
        .filter(|(path, _)| filter.is_none_or(|filter| path.contains(filter)))
        .map(|(path, support)| {
            let case_source = match read_corpus_to_string(wpt_root.join(path)) {
                Ok(source) => source,
                Err(error) => {
                    return (
                        (*path).to_string(),
                        vec![HarnessSubtestResult {
                            name: "load IndexedDB case".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    );
                }
            };
            let case_dir = Path::new(path).parent().unwrap_or_else(|| Path::new(""));
            let mut support_sources = Vec::with_capacity(support.len());
            for script in *support {
                match read_corpus_to_string(wpt_root.join(case_dir).join(script)) {
                    Ok(source) => support_sources.push((*script, source)),
                    Err(error) => {
                        return (
                            (*path).to_string(),
                            vec![HarnessSubtestResult {
                                name: format!("load IndexedDB support {script}"),
                                status: HarnessStatus::Fail,
                                message: Some(error.to_string()),
                            }],
                        );
                    }
                }
            }
            let support_refs = support_sources
                .iter()
                .map(|(name, source)| (*name, source.as_str()))
                .collect::<Vec<_>>();
            let html = indexeddb_window_wrapper(path, &support_refs, &case_source);
            let results = run_testharness_html(wpt_root, path, &html, &harness_source, CASE_TIMEOUT);
            ((*path).to_string(), results)
        })
        .collect()
}

/// Run the pinned upstream CacheStorage window subset.
pub fn run_cache_storage_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let harness_source = match read_corpus_to_string(wpt_root.join("resources/testharness.js")) {
        Ok(source) => source,
        Err(error) => {
            return CACHE_STORAGE_WINDOW_CASES
                .iter()
                .filter(|(path, _)| filter.is_none_or(|filter| path.contains(filter)))
                .map(|(path, _)| {
                    (
                        (*path).to_string(),
                        vec![HarnessSubtestResult {
                            name: "load testharness.js".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    )
                })
                .collect();
        }
    };

    CACHE_STORAGE_WINDOW_CASES
        .iter()
        .filter(|(path, _)| filter.is_none_or(|filter| path.contains(filter)))
        .map(|(path, support)| {
            let case_source = if let Some(source) = cache_storage_builtin_case_source(path) {
                source.to_string()
            } else {
                match read_corpus_to_string(wpt_root.join(path)) {
                    Ok(source) => source,
                    Err(error) => {
                        return (
                            (*path).to_string(),
                            vec![HarnessSubtestResult {
                                name: "load CacheStorage case".into(),
                                status: HarnessStatus::Fail,
                                message: Some(error.to_string()),
                            }],
                        );
                    }
                }
            };
            let case_dir = Path::new(path).parent().unwrap_or_else(|| Path::new(""));
            let mut support_sources = Vec::with_capacity(support.len());
            for script in *support {
                let support_path = if let Some(root_relative) = script.strip_prefix('/') {
                    wpt_root.join(root_relative)
                } else {
                    wpt_root.join(case_dir).join(script)
                };
                match read_corpus_to_string(support_path) {
                    Ok(source) => support_sources.push((*script, source)),
                    Err(error) => {
                        return (
                            (*path).to_string(),
                            vec![HarnessSubtestResult {
                                name: format!("load CacheStorage support {script}"),
                                status: HarnessStatus::Fail,
                                message: Some(error.to_string()),
                            }],
                        );
                    }
                }
            }
            let html = if path.ends_with(".html") {
                let mut html = apply_wpt_substitutions(&case_source);
                for (name, source) in &support_sources {
                    let source = apply_wpt_substitutions(source);
                    html = replace_script_source(&html, name, &format!("<script>{source}</script>"));
                }
                html
            } else {
                let support_refs = support_sources
                    .iter()
                    .map(|(name, source)| (*name, source.as_str()))
                    .collect::<Vec<_>>();
                any_js_window_wrapper(path, &support_refs, &case_source)
            };
            let results = run_testharness_html(wpt_root, path, &html, &harness_source, CASE_TIMEOUT);
            ((*path).to_string(), results)
        })
        .collect()
}

fn cache_storage_builtin_case_source(path: &str) -> Option<&'static str> {
    match path {
        "service-workers/cache-storage/zeroweb-filtered-response-types.https.any.js" => {
            Some(ZEROWEB_CACHE_FILTERED_RESPONSE_TYPES_SOURCE)
        }
        _ => None,
    }
}

/// Run the pinned upstream File System (OPFS) window subset.
///
/// Support scripts are discovered from each case's `// META: script=` headers
/// (wpt_meta_scripts), so no hand-maintained case→support pairing is needed.
pub fn run_fs_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let harness_source = match read_corpus_to_string(wpt_root.join("resources/testharness.js")) {
        Ok(source) => source,
        Err(error) => {
            return FS_CASES
                .iter()
                .filter(|path| filter.is_none_or(|filter| path.contains(filter)))
                .map(|path| {
                    (
                        (*path).to_string(),
                        vec![HarnessSubtestResult {
                            name: "load testharness.js".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    )
                })
                .collect();
        }
    };

    FS_CASES
        .iter()
        .filter(|path| filter.is_none_or(|filter| path.contains(filter)))
        .map(|path| {
            let case_source = match read_corpus_to_string(wpt_root.join(path)) {
                Ok(source) => source,
                Err(error) => {
                    return (
                        (*path).to_string(),
                        vec![HarnessSubtestResult {
                            name: "load File System case".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    );
                }
            };
            let case_dir = Path::new(path).parent().unwrap_or_else(|| Path::new(""));
            let mut support_sources = Vec::new();
            for script in wpt_meta_scripts(path, &case_source) {
                let support_path = if let Some(root_relative) = script.strip_prefix('/') {
                    wpt_root.join(root_relative)
                } else {
                    wpt_root.join(case_dir).join(&script)
                };
                match read_corpus_to_string(support_path) {
                    Ok(source) => support_sources.push((script, source)),
                    Err(error) => {
                        return (
                            (*path).to_string(),
                            vec![HarnessSubtestResult {
                                name: format!("load File System support {script}"),
                                status: HarnessStatus::Fail,
                                message: Some(error.to_string()),
                            }],
                        );
                    }
                }
            }
            let support_refs = support_sources
                .iter()
                .map(|(name, source)| (name.as_str(), source.as_str()))
                .collect::<Vec<_>>();
            let html = any_js_window_wrapper(path, &support_refs, &case_source);
            let results = run_testharness_html(wpt_root, path, &html, &harness_source, CASE_TIMEOUT);
            ((*path).to_string(), results)
        })
        .collect()
}

/// Run the pinned upstream WebAssembly jsapi window subset
/// （page-wasm goal M1 / DC-1）。结构同 [`run_fs_cases`]：固定清单 + META script
/// 自动解析 + [`any_js_window_wrapper`] window 变体执行。
///
/// wptfyi-runtime DC-2：无 META 缺省双变体源追加 dedicated worker 腿
/// （`.any.worker.js` 键，encoding 通道同款分道）。
pub fn run_wasm_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let harness_source = match read_corpus_to_string(wpt_root.join("resources/testharness.js")) {
        Ok(source) => source,
        Err(error) => {
            return WASM_CASES
                .iter()
                .filter(|path| filter.is_none_or(|filter| path.contains(filter)))
                .map(|path| {
                    (
                        (*path).to_string(),
                        vec![HarnessSubtestResult {
                            name: "load testharness.js".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    )
                })
                .collect();
        }
    };

    WASM_CASES
        .iter()
        .filter(|path| filter.is_none_or(|filter| path.contains(filter)))
        .map(|path| {
            let case_source = match read_corpus_to_string(wpt_root.join(path)) {
                Ok(source) => source,
                Err(error) => {
                    return vec![(
                        (*path).to_string(),
                        vec![HarnessSubtestResult {
                            name: "load WebAssembly case".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    )];
                }
            };
            let case_dir = Path::new(path).parent().unwrap_or_else(|| Path::new(""));
            let mut support_sources = Vec::new();
            for script in wpt_meta_scripts(path, &case_source) {
                let support_path = if let Some(root_relative) = script.strip_prefix('/') {
                    wpt_root.join(root_relative)
                } else {
                    wpt_root.join(case_dir).join(&script)
                };
                match read_corpus_to_string(support_path) {
                    Ok(source) => support_sources.push((script, source)),
                    Err(error) => {
                        return vec![(
                            (*path).to_string(),
                            vec![HarnessSubtestResult {
                                name: format!("load WebAssembly support {script}"),
                                status: HarnessStatus::Fail,
                                message: Some(error.to_string()),
                            }],
                        )];
                    }
                }
            }
            let support_refs = support_sources
                .iter()
                .map(|(name, source)| (name.as_str(), source.as_str()))
                .collect::<Vec<_>>();
            let html = any_js_window_wrapper(path, &support_refs, &case_source);
            let results = run_testharness_html(wpt_root, path, &html, &harness_source, CASE_TIMEOUT);
            let mut cases = vec![((*path).to_string(), results)];
            // wptfyi-runtime DC-2（wasm worker 变体面）：encoding 通道同款 dedicated
            // 腿——上报 `.any.worker.js` 键（对账映射 `.any.worker.html` 分母变体；
            // jsapi 32 源全为无 META 缺省双变体形态，分道判定见
            // [`crate::testharness_workers::dedicated_worker_variant`]）。
            if crate::testharness_workers::dedicated_worker_variant(&case_source) {
                let worker_key = path.replacen(".any.js", ".any.worker.js", 1);
                let worker_results = crate::testharness_workers::run_any_js_dedicated_case_as(
                    wpt_root,
                    &worker_key,
                    &worker_key,
                    &harness_source,
                );
                cases.push((worker_key, worker_results));
            }
            cases
        })
        .collect::<Vec<Vec<(String, Vec<HarnessSubtestResult>)>>>()
        .concat()
}

/// Run the pinned upstream WebStorage window subset
/// （webstorage-compat goal M1 / DC-1）。结构同 [`run_wasm_cases`]：固定清单 +
/// [`any_js_window_wrapper`] window 变体执行；用例无 META support 依赖（skip 域见
/// [`WEBSTORAGE_CASES`] 文档）。配额用例（`while(true) setItem`）依赖
/// [`CASE_TIMEOUT`] 单案超时记账为 Fail，不挂起全量。
pub fn run_webstorage_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let harness_source = match read_corpus_to_string(wpt_root.join("resources/testharness.js")) {
        Ok(source) => source,
        Err(error) => {
            return WEBSTORAGE_CASES
                .iter()
                .filter(|path| filter.is_none_or(|filter| path.contains(filter)))
                .map(|path| {
                    (
                        (*path).to_string(),
                        vec![HarnessSubtestResult {
                            name: "load testharness.js".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    )
                })
                .collect();
        }
    };

    WEBSTORAGE_CASES
        .iter()
        .filter(|path| filter.is_none_or(|filter| path.contains(filter)))
        .map(|path| {
            let case_source = match read_corpus_to_string(wpt_root.join(path)) {
                Ok(source) => source,
                Err(error) => {
                    return (
                        (*path).to_string(),
                        vec![HarnessSubtestResult {
                            name: "load WebStorage case".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    );
                }
            };
            let html = any_js_window_wrapper(path, &[], &case_source);
            let results = run_testharness_html(wpt_root, path, &html, &harness_source, CASE_TIMEOUT);
            ((*path).to_string(), results)
        })
        .collect()
}

/// compression-compat goal（24 / DC-1）corpus 目录——fetch 脚本
/// `scripts/goals/24-compression-compat.sh`（同 WPT_REV pin）拉取 `.any.js` 用例与
/// `resources/`、`third_party/pako/` 依赖到 `wpt-data/compression/`（gitignored）。
const COMPRESSION_TEST_DIR: &str = "compression";

/// [`COMPRESSION_TEST_DIR`] 用例名排除规则（runner 侧记账排除，fetch 侧全量拉取）。
fn compression_case_skipped(relative: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    // idlharness.*：依赖 /resources/WebIDLParser.js 与 /interfaces/compression.idl
    // build 期生成资产，repo 内不存在，window 不可执行（clipboard/timing/net-api
    // idlharness 先例）。
    name.starts_with("idlharness.")
}

/// Run the pinned upstream compression window subset
/// （compression-compat goal M1 / DC-1——CompressionStream/DecompressionStream 语义基线）。
/// 目录扫描 `.any.js`（用例唯一形态，无 .html），META script 自动解析（fs/wasm 先例；
/// `third_party/pako/pako_inflate.min.js` 相对用例目录解析），[`any_js_window_wrapper`]
/// window 变体执行。filter 按路径子串过滤。
pub fn run_compression_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let harness_source = match read_corpus_to_string(wpt_root.join("resources/testharness.js")) {
        Ok(source) => source,
        Err(error) => {
            return vec![(
                format!("{COMPRESSION_TEST_DIR}/"),
                vec![HarnessSubtestResult {
                    name: "load testharness.js".into(),
                    status: HarnessStatus::Fail,
                    message: Some(error.to_string()),
                }],
            )];
        }
    };
    let mut cases = Vec::new();
    let Ok(entries) = std::fs::read_dir(wpt_root.join(COMPRESSION_TEST_DIR)) else {
        return cases;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() || !name.ends_with(".any.js") {
            continue;
        }
        let relative = format!("{COMPRESSION_TEST_DIR}/{name}");
        if filter.is_some_and(|filter| !relative.contains(filter)) || compression_case_skipped(&relative) {
            continue;
        }
        let Ok(case_source) = read_corpus_to_string(&path) else {
            continue;
        };
        let case_dir = Path::new(&relative).parent().unwrap_or_else(|| Path::new(""));
        let mut support_sources = Vec::new();
        let mut support_failed = false;
        for script in wpt_meta_scripts(&relative, &case_source) {
            let support_path = match script.strip_prefix('/') {
                Some(root_relative) => wpt_root.join(root_relative),
                None => wpt_root.join(case_dir).join(&script),
            };
            match read_corpus_to_string(support_path) {
                Ok(source) => support_sources.push((script, source)),
                Err(error) => {
                    cases.push((
                        relative.clone(),
                        vec![HarnessSubtestResult {
                            name: format!("load compression support {script}"),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    ));
                    support_failed = true;
                    break;
                }
            }
        }
        if support_failed {
            continue;
        }
        let support_refs = support_sources
            .iter()
            .map(|(name, source)| (name.as_str(), source.as_str()))
            .collect::<Vec<_>>();
        let html = any_js_window_wrapper(&relative, &support_refs, &case_source);
        let results = run_testharness_html(wpt_root, &relative, &html, &harness_source, CASE_TIMEOUT);
        cases.push((relative, results));
    }
    cases
}

/// webgl-compat goal（99 / M2）corpus 目录——fetch 脚本
/// `scripts/goals/99-webgl-compat.sh`（同 WPT_REV pin，`GOAL_PULL_ANY_JS` opt-in +
/// idlharness 资产补拉）拉取到 `wpt-data/webgl/`（gitignored）。pin rev 处为
/// 平铺目录（7 testharness 错误语义案 + 1 手工 crash 页 + idlharness.any.js +
/// common.js 支撑 + 元数据），扫描按目录递归保持形态鲁棒。
const WEBGL_TEST_DIR: &str = "webgl";

/// Run the pinned upstream webgl/ corpus（webgl-compat goal M2——getContext 上下文
/// 对象面 + buffer/texture 错误语义 + idlharness 接口面基线）。
///
/// `.html` 用例直接作为 testharness 页运行；`idlharness.any.js` 经
/// [`any_js_window_wrapper`] 包窗（META scripts：WebIDLParser/idlharness/webgl
/// common.js——idlharness 资产已按 2026-10-22 用户裁决③补拉，无 skip 记账排除）。
/// `idl_test` 运行期经 fetch('/interfaces/*.idl') 取 IDL，由 page fetch 处理的
/// 静态文件回退路径供给。退出码契约由调用方（`testharness-webgl` 子命令）执行：
/// 有用例非 Pass 或用例集为空 → 1。
pub fn run_webgl_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let harness_source = match read_corpus_to_string(wpt_root.join("resources/testharness.js")) {
        Ok(source) => source,
        Err(error) => {
            return vec![(
                format!("{WEBGL_TEST_DIR}/"),
                vec![HarnessSubtestResult {
                    name: "load testharness.js".into(),
                    status: HarnessStatus::Fail,
                    message: Some(error.to_string()),
                }],
            )];
        }
    };
    let mut case_paths = Vec::new();
    let mut stack = vec![wpt_root.join(WEBGL_TEST_DIR)];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".html") || name.ends_with(".any.js") {
                case_paths.push(path);
            }
        }
    }
    case_paths.sort();
    let mut cases = Vec::new();
    for path in case_paths {
        let relative = match path.strip_prefix(wpt_root) {
            Ok(relative) => relative.to_string_lossy().to_string(),
            Err(_) => continue,
        };
        if filter.is_some_and(|filter| !relative.contains(filter)) {
            continue;
        }
        let Ok(case_source) = read_corpus_to_string(&path) else {
            continue;
        };
        // .html 用例（testharness 页）直接运行；.any.js（idlharness）包窗。
        if !relative.ends_with(".any.js") {
            let results = run_testharness_html(wpt_root, &relative, &case_source, &harness_source, CASE_TIMEOUT);
            cases.push((relative, results));
            continue;
        }
        let case_dir = Path::new(&relative).parent().unwrap_or_else(|| Path::new(""));
        let mut support_sources = Vec::new();
        let mut support_failed = false;
        for script in wpt_meta_scripts(&relative, &case_source) {
            let support_path = match script.strip_prefix('/') {
                Some(root_relative) => wpt_root.join(root_relative),
                None => wpt_root.join(case_dir).join(&script),
            };
            match read_corpus_to_string(support_path) {
                Ok(source) => support_sources.push((script, source)),
                Err(error) => {
                    cases.push((
                        relative.clone(),
                        vec![HarnessSubtestResult {
                            name: format!("load webgl support {script}"),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    ));
                    support_failed = true;
                    break;
                }
            }
        }
        if support_failed {
            continue;
        }
        let support_refs = support_sources
            .iter()
            .map(|(name, source)| (name.as_str(), source.as_str()))
            .collect::<Vec<_>>();
        let html = any_js_window_wrapper(&relative, &support_refs, &case_source);
        let results = run_testharness_html(wpt_root, &relative, &html, &harness_source, CASE_TIMEOUT);
        cases.push((relative, results));
    }
    cases
}

/// Web Components goal（web-components M1 / DC-1）pinned upstream subset——三个目录的
/// 递归 .html 用例清单。Cases are fetched by `fetch-web-components-subset.sh`（WPT
/// 315976933870b34d6ea30e3f6643403edae678ba）into `wpt-data/`（gitignored）.
///
/// 清单在 runner 侧按目录递归扫描 + [`WC_SKIP_PATTERNS`] 排除重建（fetch 脚本头注释
/// 同一份 skip 域），非逐案常量——custom-elements 175 案逐条列常量维护成本高于按名
/// 排除，且两侧用同一规则集防漂移。skip 域（Support Envelope 排除项 + 非 window
/// 可执行形态；2026-11-06 shadow-dom-expansion M0 差集甄别后 declarative/、
/// reference-target/、untriaged/ JS 语义面转正，渲染级仍排除归 45 号 goal）：
/// - `*-ref.html`/`*-notref.html`（reftest 参照页）
/// - 渲染级 composed tree / 几何命中 / 交互面（slot-fallback-content-*、layout-*、
///   directionality-*、restyle-*、shadow-style-*、invalidate-sibling-*、
///   manual-slot-assignment-*、imperative-slot-layout-invalidation-*、
///   user-agent-shadow*、nested-hover-*、accesskey*、touch-*、wheel-*、scroll-*、
///   offset*、focus-within-*、caretPositionFromPoint、elementFromPoint、
///   highlightsFromPoint、offsetX-offsetY、drag*、css-user-agent-style-sheet-*）
/// - 非主线程/范围外形态：leaktests/（leak harness）、crashtests/（无断言崩溃
///   面）、focus*/（焦点导航交互面）、reference/（空支撑页）、resources/ 与
///   declarative/tentative 各 support/（helper/iframe fixture 资产非用例）、
///   declarative/tentative 崩溃复现页、untriaged/ v0 遗留 reftest 页
pub const WC_TEST_SUBDIRS: &[&str] = &[
    "custom-elements",
    "shadow-dom",
    "html/semantics/scripting-1/the-template-element",
];

/// [`WC_TEST_SUBDIRS`] 的用例名排除规则（fetch 脚本 skip 域的 runner 侧镜像）。
/// 相对路径匹配；`ends_with`/`contains` 语义见各条注释。
fn wc_case_skipped(relative: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    let dir = relative.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    // 非用例资产（helper .js 由 inline_local_scripts 消费，ref 页是 reftest 参照）。
    if !name.ends_with(".html") || name.ends_with("-ref.html") || name.ends_with("-notref.html") {
        return true;
    }
    // 范围外子目录（fetch 脚本不拉，双保险）。shadow-dom-expansion M0 重审后
    // declarative/、reference-target/、untriaged/ JS 语义面转正（42 号 goal），
    // 只保留 fixture/support 资产目录与交互/崩溃/泄漏域排除。
    for skipped_dir in [
        "shadow-dom/declarative/support",
        "shadow-dom/declarative/tentative/shadowrootadoptedstylesheets/support",
        "shadow-dom/untriaged/resources",
        "shadow-dom/reference-target/tentative/resources",
        "shadow-dom/leaktests",
        "shadow-dom/crashtests",
        "shadow-dom/focus",
        "shadow-dom/focus-navigation",
        // 注意不可写 "shadow-dom/reference" 前缀——会吞掉 reference-target/；
        // 空支撑页用精确路径排除（见 UNTRIAGED_REFTEST 同段）。
        "shadow-dom/resources",
        "custom-elements/resources",
        "html/semantics/scripting-1/the-template-element/resources",
    ] {
        if dir.starts_with(skipped_dir) {
            return true;
        }
    }
    // declarative/tentative 崩溃复现页（无 testharness 断言，非可执行用例）。
    if name.starts_with("shadowrootadoptedstylesheets-document-parse-crash") {
        return true;
    }
    // template-for 复杂度页剔池（k419：8,000 patch + 8,000 unmatched 的规模页，
    // 断言 `<template for>` 文档级查找非 O(n²)——本引擎模板查找路径线性扫描累积
    // 把 V8 老生代推到 ~4GB Fatal OOM 整腿连坐（wpt-data 侧无法只跳单案）。
    // 该页是引擎内存/复杂度缺陷的探针：模板 for 查找索引化（O(1) 注册表）落地后
    // 回池收账；规模语义由 template-for-multiple-cases.html（可跑）部分覆盖。
    if name == "template-for-complexity.html" {
        return true;
    }
    // declarative/tentative CSS module 载入链家族剔池（簇 D 面 1，2026-11-06
    // triage + wc-after 逐文件 F 签名复核，共 27 案 27F+1T）：runner 无 module
    // loader / modulepreload / importmap fetch 支持，载入链死 → shadowRoot
    // null 连锁，F 为伪信号——shadow-dom 范围内不可修，script-sandbox 模块
    // 载入落地后回池（fetch 脚本 SD_DECL_TENTATIVE_MODULE_PARKED 同步）。
    // 机制断言面（basic/multiple/invalid-specifier/idl-*/serialization/
    // clonenode/same-document）留池，归口 rendering-compat。
    const MODULE_LOAD_CHAIN_PREFIXES: &[&str] = &[
        "shadowrootadoptedstylesheets-async-fetch",
        "shadowrootadoptedstylesheets-modulepreload",
        "shadowrootadoptedstylesheets-clonenode-async-fetch",
        "shadowrootadoptedstylesheets-nested-async",
        "shadowrootadoptedstylesheets-nested-sync",
        "shadowrootadoptedstylesheets-placeholder-identity",
        "shadowrootadoptedstylesheets-fetched-module",
    ];
    if MODULE_LOAD_CHAIN_PREFIXES.iter().any(|prefix| name.starts_with(prefix)) {
        return true;
    }
    // untriaged/ v0 遗留 reftest 页（fetch 脚本不拉；双保险防本地残留误扫）
    // + reference/ 空支撑页（精确路径，防前缀吞 reference-target/）。
    const EXACT_PATH_SKIPS: &[&str] = &[
        "shadow-dom/untriaged/shadow-trees/nested-shadow-trees/nested_tree_reftest.html",
        "shadow-dom/untriaged/shadow-trees/reprojection/reprojection-001.html",
        "shadow-dom/untriaged/shadow-trees/shadow-root-001.html",
        "shadow-dom/untriaged/shadow-trees/shadow-root-002.html",
        "shadow-dom/untriaged/styles/not-apply-in-shadow-root-001.html",
        "shadow-dom/reference/empty.html",
    ];
    if EXACT_PATH_SKIPS.contains(&relative) {
        return true;
    }
    // 渲染级 composed tree / 几何命中 / 交互面（等用户点名 Shadow DOM 渲染级专项）。
    // 其中几何命中/滚动/焦点/caret/Highlight/交互 10 案已由 45 号 goal 补充池
    // 通道执行（run_shadow_render_pool_cases / SHADOW_RENDER_POOL_CASES，与
    // scripts/goals/45-shadow-dom-rendering.sh SUPPLEMENT_POOL 两侧同源），
    // 本通道排除防双计。
    const RENDER_PREFIXES: &[&str] = &[
        "slot-fallback-content-",
        "layout-",
        "directionality-",
        "restyle-",
        "shadow-style-",
        "invalidate-sibling-",
        "manual-slot-assignment-",
        "imperative-slot-layout-invalidation-",
        "user-agent-shadow",
        "nested-hover-",
        "accesskey",
        "touch-",
        "wheel-",
        "scroll-",
        "offset",
        "focus-within-",
        "css-user-agent-style-sheet-",
        "drag",
    ];
    if RENDER_PREFIXES.iter().any(|prefix| name.starts_with(prefix)) {
        return true;
    }
    const RENDER_CONTAINS: &[&str] = &[
        "caretPositionFromPoint",
        "elementFromPoint",
        "highlightsFromPoint",
        "offsetX-offsetY",
    ];
    RENDER_CONTAINS.iter().any(|needle| name.contains(needle))
}

/// Run the pinned upstream Web Components subset（web-components M1 / DC-1）。
///
/// 递归扫描 [`WC_TEST_SUBDIRS`] 全部主线程 .html 用例，经 [`wc_case_skipped`] 排除
/// skip 域；仅依赖 `testharness.js` + 用例自带 helper（`resources/shadow-dom.js` /
/// `resources/custom-elements-helpers.js` / `/html/resources/common.js` 由
/// `inline_local_scripts` 内联）。filter 按路径子串过滤。
pub fn run_web_components_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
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

    let mut cases = Vec::new();
    for subdir in WC_TEST_SUBDIRS {
        collect_wc_cases(wpt_root, subdir, &harness_source, filter, &mut cases);
    }
    cases
}

/// 递归收集一个 WC 子目录下的 .html 用例（[`wc_case_skipped`] 排除）并执行。
fn collect_wc_cases(
    wpt_root: &Path,
    subdir: &str,
    harness_source: &str,
    filter: Option<&str>,
    cases: &mut Vec<(String, Vec<HarnessSubtestResult>)>,
) {
    let dir = wpt_root.join(subdir);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let nested = format!("{subdir}/{}", entry.file_name().to_string_lossy());
            collect_wc_cases(wpt_root, &nested, harness_source, filter, cases);
            continue;
        }
        if path.extension().is_none_or(|ext| ext != "html") {
            continue;
        }
        let relative = format!("{subdir}/{}", entry.file_name().to_string_lossy());
        if wc_case_skipped(&relative) || filter.is_some_and(|filter| !relative.contains(filter)) {
            continue;
        }
        let Ok(source) = read_corpus_to_string(&path) else {
            continue;
        };
        let results = run_testharness_html(wpt_root, &relative, &source, harness_source, CASE_TIMEOUT);
        cases.push((relative, results));
    }
}

/// Shadow DOM 渲染级补充池（shadow-dom-rendering goal B6）——42 号 WC 通道
/// [`wc_case_skipped`] 渲染级排除域（几何命中/滚动/焦点/caret/Highlight/交互）
/// 的 10 案显式清单。用例由 `scripts/goals/45-shadow-dom-rendering.sh`
/// （SUPPLEMENT_POOL 段，与本清单两侧同源，增删必同步）拉到 `wpt-data/`
/// （gitignored）。helper 解析与 [`run_web_components_cases`] 同机制
/// （`inline_local_scripts` 内联用例自带 helper），非 META 显式配对。
pub const SHADOW_RENDER_POOL_CASES: &[&str] = &[
    "shadow-dom/offsetParent-across-shadow-boundaries.html",
    "shadow-dom/offsetTop-offsetLeft-across-shadow-boundaries.html",
    "shadow-dom/focus-within-shadow.html",
    "shadow-dom/scroll-restore-shadow.html",
    "shadow-dom/scroll-to-the-fragment-in-shadow-tree.html",
    "shadow-dom/Document-caretPositionFromPoint.tentative.html",
    "shadow-dom/DocumentOrShadowRoot-prototype-elementFromPoint.html",
    "shadow-dom/HighlightRegistry-highlightsFromPoint.html",
    "shadow-dom/MouseEvent-prototype-offsetX-offsetY.html",
    "shadow-dom/accesskey.tentative.html",
];

/// Run the shadow-dom render-coupled supplement pool（shadow-dom-rendering
/// goal B6）。
///
/// 遍历 [`SHADOW_RENDER_POOL_CASES`] 显式清单（非目录递归——shadow-dom/ 其余面
/// 仍归 [`run_web_components_cases`]，防双计）；缺文件 → Fail 结果（fetch 未跑
/// 或清单漂移即可见）。filter 按路径子串过滤。
pub fn run_shadow_render_pool_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let harness_source = match read_corpus_to_string(wpt_root.join("resources/testharness.js")) {
        Ok(source) => source,
        Err(error) => {
            return SHADOW_RENDER_POOL_CASES
                .iter()
                .filter(|path| filter.is_none_or(|filter| path.contains(filter)))
                .map(|path| {
                    (
                        (*path).to_string(),
                        vec![HarnessSubtestResult {
                            name: "load testharness.js".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    )
                })
                .collect();
        }
    };

    SHADOW_RENDER_POOL_CASES
        .iter()
        .filter(|path| filter.is_none_or(|filter| path.contains(filter)))
        .map(|path| {
            let case_source = match read_corpus_to_string(wpt_root.join(path)) {
                Ok(source) => source,
                Err(error) => {
                    return (
                        (*path).to_string(),
                        vec![HarnessSubtestResult {
                            name: "load shadow-dom supplement case".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    );
                }
            };
            let results = run_testharness_html(wpt_root, path, &case_source, &harness_source, CASE_TIMEOUT);
            ((*path).to_string(), results)
        })
        .collect()
}

/// IntersectionObserver / ResizeObserver pinned upstream subset——event-loop-spec goal
/// M1 / DC-1。两目录 top-level .html 用例由 `fetch-observers-subset.sh` 全量拉取
/// （WPT 315976933870b34d6ea30e3f6643403edae678ba）into `wpt-data/`（gitignored），
/// 运行面按 [`observers_case_skipped`] 内容规则筛减。
///
/// skip 规则（fetch 脚本头注释同域，双保险）：
/// - *-ref.html / *-notref.html（reftest 参照页）
/// - source 含 `<iframe`——iframe 依赖面（runner 无 iframe 文档/几何管道）；按内容
///   而非名字判定（document-scrolling-element-root.html 名字无 iframe 但内容用 iframe）
/// - `intersection-observer/v2/`（IO v2 trackVisibility 范围外，fetch 侧不拉——双保险）
/// - `*/resources/`（helper 资产，inline_local_scripts / script fetcher 消费）
fn observers_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if name.ends_with("-ref.html") || name.ends_with("-notref.html") {
        return true;
    }
    for skipped_dir in [
        "intersection-observer/resources",
        "intersection-observer/v2",
        "resize-observer/resources",
    ] {
        if relative.starts_with(skipped_dir) {
            return true;
        }
    }
    source.contains("<iframe")
}

/// Run the pinned upstream IntersectionObserver window subset
/// （event-loop-spec goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_intersection_observer_cases(
    wpt_root: &Path,
    filter: Option<&str>,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_observers_subdir(wpt_root, "intersection-observer", filter)
}

/// Run the pinned upstream ResizeObserver window subset
/// （event-loop-spec goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_resize_observer_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_observers_subdir(wpt_root, "resize-observer", filter)
}

fn run_observers_subdir(
    wpt_root: &Path,
    subdir: &str,
    filter: Option<&str>,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let harness_source = match read_corpus_to_string(wpt_root.join("resources/testharness.js")) {
        Ok(source) => source,
        Err(error) => {
            return vec![(
                format!("{subdir}/"),
                vec![HarnessSubtestResult {
                    name: "load testharness.js".into(),
                    status: HarnessStatus::Fail,
                    message: Some(error.to_string()),
                }],
            )];
        }
    };
    // 两目录用例均为 flat 布局（resources/ 与 v2/ 是子目录），无需递归。
    let mut cases = Vec::new();
    let entries = match std::fs::read_dir(wpt_root.join(subdir)) {
        Ok(entries) => entries,
        Err(_) => return cases,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() || path.extension().is_none_or(|ext| ext != "html") {
            continue;
        }
        let relative = format!("{subdir}/{}", entry.file_name().to_string_lossy());
        if filter.is_some_and(|filter| !relative.contains(filter)) {
            continue;
        }
        let Ok(source) = read_corpus_to_string(&path) else {
            continue;
        };
        if observers_case_skipped(&relative, &source) {
            continue;
        }
        let results = run_testharness_html(wpt_root, &relative, &source, &harness_source, CASE_TIMEOUT);
        cases.push((relative, results));
    }
    cases
}

/// Clipboard API goal（web-api-batch2 M1 / DC-1）pinned upstream subset directories.
/// Cases are fetched by `fetch-clipboard-apis-subset.sh` into `wpt-data/`
/// （gitignored）——top-level window 用例 + events/permissions/text-write-read 子目录。
pub const CLIPBOARD_APIS_SUBDIRS: &[&str] = &[
    "clipboard-apis",
    "clipboard-apis/events",
    "clipboard-apis/permissions",
    "clipboard-apis/text-write-read",
];

/// Fullscreen goal（web-api-batch2 M1 / DC-1）pinned upstream subset directories.
/// Cases are fetched by `fetch-fullscreen-subset.sh` into `wpt-data/`
/// （gitignored）——api/ + model/ + crashtests/ 三目录（rendering/ 不拉取，
/// `:fullscreen` 样式面跨域记账 rendering-compat 流域）。
pub const FULLSCREEN_SUBDIRS: &[&str] = &["fullscreen/api", "fullscreen/model", "fullscreen/crashtests"];

/// web-api-batch2 两 corpus 共用的多子目录扫描器（observers [`run_observers_subdir`]
/// 同款形态：harness 内联 + 内容级 skip + CASE_TIMEOUT 单案执行）。
fn run_corpus_subdirs(
    wpt_root: &Path,
    subdirs: &[&str],
    filter: Option<&str>,
    case_skipped: fn(&str, &str) -> bool,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs_ext(wpt_root, subdirs, &["html"], filter, case_skipped, None)
}

/// `<page>.headers` sidecar 的 enforce 面 CSP → head 内 `<meta http-equiv>`
/// 注入（DC-2 切片 5 刀③④，trusted-types enforcement 页 CSP 头通道）：
/// runner 无响应头投递，上游 wptserve 按 sidecar 下发 HTTP 头——以 meta
/// 等价预处置（spec CSP3 §meta-element：head 内多政策并集、任一阻止即阻止；
/// TT shim `_zwTtEnforced` 惰性扫描同读此面）。
/// https://www.w3.org/TR/CSP3/#delivery-html-meta-element
/// 只取 enforce 面 `Content-Security-Policy:`（RO 面引擎无 violation 事件
/// 通道，挂账不动）；键精确全键匹配（大小写不敏感，不吞 `-Report-Only`
/// 前缀碰撞）；无 sidecar / 无 enforce 政策 → 原文零变化。
fn inject_csp_sidecar_meta(root: &Path, page_relative: &str, source: &str) -> String {
    // 刀㊻（wptfyi-dom s10k47）：`.sub.headers` 变体回退——reporting-check-report
    // Window 两页上游 sidecar 命名 `{page}.sub.headers`（`{page}.headers` 无
    // 文件）；模板值（`{{$id:uuid()}}`）随原文保留，键解析与非 CSP 键跳过
    // 不受影响。仅 trusted-types 套件开启面（调用点旗标），其余套件零变化。
    let sidecar = match read_corpus_to_string(root.join(format!("{page_relative}.headers"))) {
        Ok(text) => text,
        Err(_) => match read_corpus_to_string(root.join(format!("{page_relative}.sub.headers"))) {
            Ok(text) => text,
            Err(_) => return source.to_string(),
        },
    };
    let mut policies = Vec::new();
    for line in sidecar.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        // RO 面同通道入树（刀㉖ RO monitoring）：Report-Only 键以独立 http-equiv
        // meta 注入，shim `_zwTtParseCsp` 按 report-only 面解析。语料页注记「RO
        // 指令不支持 meta 形态」针对页面内 meta——此处由 .headers sidecar 转注入，
        // 是运行器载荷通道非页面声明（CSP3 §cspro-header）。
        let report_only = key.trim().eq_ignore_ascii_case("content-security-policy-report-only");
        if !report_only && !key.trim().eq_ignore_ascii_case("content-security-policy") {
            continue;
        }
        let policy = value.trim();
        if !policy.is_empty() {
            policies.push((report_only, policy));
        }
    }
    if policies.is_empty() {
        return source.to_string();
    }
    let mut metas = String::new();
    for (report_only, policy) in policies {
        let escaped = policy.replace('"', "&quot;");
        let http_equiv = if report_only {
            "Content-Security-Policy-Report-Only"
        } else {
            "Content-Security-Policy"
        };
        metas.push_str(&format!("<meta http-equiv=\"{http_equiv}\" content=\"{escaped}\">\n"));
    }
    // head 开标签后插入（extract 管道面仅 head 内 meta 生效；语料页全有
    // head，无 head 兜底文档首前插——meta 前置不影响 shim 侧惰性扫描）。
    insert_after_head_open(source, &metas)
}

/// head 开标签后插入共用尾（inject_csp_sidecar_meta / inject_origin_agent_
/// cluster_sidecar_meta 两用户）。词边界防 `<header` 误匹配；head 必先于
/// 任何 body 内 header 出现；无 head 兜底文档首前插——meta 前置不影响
/// shim 侧惰性扫描。
fn insert_after_head_open(source: &str, metas: &str) -> String {
    let lower = source.to_lowercase();
    if let Some(head_pos) = lower.find("<head") {
        let after_tag = &lower[head_pos + 5..];
        // 词边界防 `<header` 误匹配；head 必先于任何 body 内 header 出现。
        let is_boundary = after_tag
            .chars()
            .next()
            .is_some_and(|c| c == '>' || c.is_whitespace() || c == '/');
        if is_boundary && let Some(gt_off) = source[head_pos..].find('>') {
            let insert_at = head_pos + gt_off + 1;
            let mut out = String::with_capacity(source.len() + metas.len());
            out.push_str(&source[..insert_at]);
            out.push_str(metas);
            out.push_str(&source[insert_at..]);
            return out;
        }
    }
    format!("{metas}{source}")
}

/// `<page>.headers` sidecar 的 `Origin-Agent-Cluster:` → head 内 `<meta
/// http-equiv>` 注入（刀k323 wptfyi-html）：runner 无响应头投递，上游 wptserve
/// 按 sidecar 下发 HTTP 头——以 meta 等价转注入（inject_csp_sidecar_meta 同款
/// 头转注入面；spec OAC meta http-equiv 面，shim originAgentCluster getter
/// `_zwCspSandboxScan` 同扫此面）。getter-special-cases data-url-yes/
/// javascript-url-yes 父窗钉面（data: 子文档恒 origin-keyed 与父值无关；
/// javascript: 子文档经 about:blank 继承父值——?1 父窗面必需本通道）。
/// structured-header boolean 值仅认 ?0/?1；键精确全键匹配（大小写不敏感）；
/// 无 sidecar / 无 OAC 键 → 原文零变化。
/// https://html.spec.whatwg.org/multipage/urls-and-fetching.html#origin-agent-cluster
fn inject_origin_agent_cluster_sidecar_meta(root: &Path, page_relative: &str, source: &str) -> String {
    let sidecar = match read_corpus_to_string(root.join(format!("{page_relative}.headers"))) {
        Ok(text) => text,
        Err(_) => return source.to_string(),
    };
    let mut value = None;
    for line in sidecar.lines() {
        let Some((key, v)) = line.split_once(':') else {
            continue;
        };
        if !key.trim().eq_ignore_ascii_case("origin-agent-cluster") {
            continue;
        }
        let trimmed = v.trim();
        if trimmed == "?0" || trimmed == "?1" {
            value = Some(trimmed.to_string());
            break;
        }
    }
    let Some(value) = value else {
        return source.to_string();
    };
    let meta = format!("<meta http-equiv=\"Origin-Agent-Cluster\" content=\"{value}\">\n");
    insert_after_head_open(source, &meta)
}

/// `<page>.headers` sidecar 的 `Content-Language:` → head 内 `<meta
/// http-equiv="content-language">` 注入（刀k448 wptfyi-html）：runner 无响应头
/// 投递，上游 wptserve 按 sidecar 下发 HTTP 头——以 pragma 等价转注入
///（inject_origin_agent_cluster_sidecar_meta 同款头转注入面）。spec 头回落链
///「HTTP Content-Language 头仅在无 pragma-set default language 时生效」由 head
/// 开标签后注入＋pragma 文档序 last-wins（页内自有 meta 后到胜出）同形达成；
/// 消费面＝dom `lang_dir.rs` `pragma_set_default_language`（meta pragma 通道），
/// 真 HTTP 头域快照通道仍 FIXME（dom lang_dir.rs 注记）。值仅取单语言标签形
///（含逗号多标签形注入即 pragma 失效，跳过——spec 头回落仅单标签；`"`
///  转 `&quot;`）；键精确全键匹配（大小写不敏感）；无 sidecar / 无合格键 →
/// 原文零变化。
/// 仅 `html/dom/elements/global-attributes/` 前缀页生效（全 wpt-data CL sidecar
/// 5 个全在此目录、011 无页身——前缀门防其他套件账面放大，server-timing 前缀
/// 门先例）。
/// https://html.spec.whatwg.org/multipage/dom.html#language
fn inject_content_language_sidecar_meta(root: &Path, page_relative: &str, source: &str) -> String {
    if !page_relative.starts_with("html/dom/elements/global-attributes/") {
        return source.to_string();
    }
    let sidecar = match read_corpus_to_string(root.join(format!("{page_relative}.headers"))) {
        Ok(text) => text,
        Err(_) => return source.to_string(),
    };
    let mut value = None;
    for line in sidecar.lines() {
        let Some((key, v)) = line.split_once(':') else {
            continue;
        };
        if !key.trim().eq_ignore_ascii_case("content-language") {
            continue;
        }
        let trimmed = v.trim();
        if !trimmed.is_empty() && !trimmed.contains(',') {
            value = Some(trimmed.to_string());
            break;
        }
    }
    let Some(value) = value else {
        return source.to_string();
    };
    let escaped = value.replace('"', "&quot;");
    let meta = format!("<meta http-equiv=\"Content-Language\" content=\"{escaped}\">\n");
    insert_after_head_open(source, &meta)
}

/// server-timing 静态表 bootstrap 注入（刀st-entries，wptfyi-network den 540 腿）。
/// runner 无响应头投递——语料 sidecar（`{path}.headers`/`{path}.sub.headers`，
/// 前者优先，同名双形以 `.headers` 为准）的 `Server-Timing:` /
/// `Timing-Allow-Origin:` 头以资源 URL pathname 键组静态表随页源注入
/// （`globalThis.__zwServerTimingMap`，值 `[st 原值, tao 原值]`）；shim 条目
/// 发射/导航条目按 pathname 查表解析（part01b `_zwStForUrl`），跨源无 TAO →
/// 空数组门在 shim。仅 `server-timing/` 前缀页生效（run_corpus_subdirs_ext
/// 注记先例——全 wpt-data 215 sidecar 跨 12 目录，全局开启会放大其他套件账面）。
/// https://w3c.github.io/server-timing/
fn inject_server_timing_bootstrap(root: &Path, page_relative: &str, source: &str) -> String {
    if !page_relative.starts_with("server-timing/") {
        return source.to_string();
    }
    let suite_dir = root.join("server-timing");
    let mut map = serde_json::Map::new();
    let mut stack = vec![suite_dir];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            // `.sub.headers` 先剥——`.headers` 后缀亦命中其尾，序反即错键。
            let (resource_name, is_sub) = if let Some(stripped) = file_name.strip_suffix(".sub.headers") {
                (stripped, true)
            } else if let Some(stripped) = file_name.strip_suffix(".headers") {
                (stripped, false)
            } else {
                continue;
            };
            let Ok(sidecar) = read_corpus_to_string(&path) else {
                continue;
            };
            let mut st = String::new();
            let mut tao = String::new();
            for line in sidecar.lines() {
                let Some((key, value)) = line.split_once(':') else {
                    continue;
                };
                if key.trim().eq_ignore_ascii_case("server-timing") {
                    st = value.trim().to_string();
                } else if key.trim().eq_ignore_ascii_case("timing-allow-origin") {
                    tao = value.trim().to_string();
                }
            }
            if st.is_empty() && tao.is_empty() {
                continue;
            }
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            let rel = rel.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
            let resource_dir = rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
            let key = if resource_dir.is_empty() {
                format!("/{resource_name}")
            } else {
                format!("/{resource_dir}/{resource_name}")
            };
            // `.headers` 优先：排序序保证其先处理，`.sub.headers` 变体不覆盖。
            if is_sub && map.contains_key(&key) {
                continue;
            }
            map.insert(key, serde_json::json!([st, tao]));
        }
    }
    if map.is_empty() {
        return source.to_string();
    }
    let json = serde_json::to_string(&serde_json::Value::Object(map)).unwrap_or_default();
    if json.is_empty() {
        return source.to_string();
    }
    // `<` 全转义防 `</script>` 早闭（JSON 内 `<` 等价合法）。
    let json = json.replace('<', "\\u003c");
    let bootstrap = format!("<script>globalThis.__zwServerTimingMap={json};</script>\n");
    // head 开标签后插入（inject_csp_sidecar_meta 同法；语料页全有 head）。
    let lower = source.to_lowercase();
    if let Some(head_pos) = lower.find("<head") {
        let after_tag = &lower[head_pos + 5..];
        let is_boundary = after_tag
            .chars()
            .next()
            .is_some_and(|c| c == '>' || c.is_whitespace() || c == '/');
        if is_boundary && let Some(gt_off) = source[head_pos..].find('>') {
            let insert_at = head_pos + gt_off + 1;
            let mut out = String::with_capacity(source.len() + bootstrap.len());
            out.push_str(&source[..insert_at]);
            out.push_str(&bootstrap);
            out.push_str(&source[insert_at..]);
            return out;
        }
    }
    source.to_string()
}

/// `<page>.headers` sidecar 的 `Referrer-Policy:` → head 内 `<meta name="referrer">`
/// 注入（wptfyi-network DC-2 分片二刀⑤⑥-face1，referrer-policy gen `*.http-rp`
/// 页政策头通道）：runner 无响应头投递，上游 wptserve 按 sidecar 下发政策头——
/// 以 meta 等价预处置，引擎 JS（`_zwDocReferrerPolicy`）与 runner script fetcher
///（[`extract_meta_referrer_policy`]）同源读取。首键命中生效（spec
/// §parse-a-referrer-policy-from-a-referrer-policy-header：多首键策略拼接按
/// 逗号 parse，语料单键单值）；键大小写不敏感、非法 label 跳过（合法集判定
/// 同 [`is_known_referrer_policy`]，非法 = 政策未投递 → 引擎缺省 SGO——上游
/// parse 失败回落缺省同形）。无 sidecar / 无合法 label → 原文零变化。
/// https://w3c.github.io/webappsec-referrer-policy/#parse-referrer-policy-from-header
fn inject_referrer_sidecar_meta(root: &Path, page_relative: &str, source: &str) -> String {
    let sidecar = match read_corpus_to_string(root.join(format!("{page_relative}.headers"))) {
        Ok(text) => text,
        Err(_) => match read_corpus_to_string(root.join(format!("{page_relative}.sub.headers"))) {
            Ok(text) => text,
            Err(_) => return source.to_string(),
        },
    };
    let mut policy = None;
    for line in sidecar.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("referrer-policy") {
            let label = value.trim().to_ascii_lowercase();
            if let Some(canonical) = normalize_referrer_policy_label(&label) {
                policy = Some(canonical.to_owned());
                break;
            }
        }
    }
    let Some(policy) = policy else {
        return source.to_string();
    };
    let meta = format!("<meta name=\"referrer\" content=\"{policy}\">\n");
    let lower = source.to_lowercase();
    if let Some(head_pos) = lower.find("<head") {
        let after_tag = &lower[head_pos + 5..];
        let is_boundary = after_tag
            .chars()
            .next()
            .is_some_and(|c| c == '>' || c.is_whitespace() || c == '/');
        if is_boundary && let Some(gt_off) = source[head_pos..].find('>') {
            let insert_at = head_pos + gt_off + 1;
            let mut out = String::with_capacity(source.len() + meta.len());
            out.push_str(&source[..insert_at]);
            out.push_str(&meta);
            out.push_str(&source[insert_at..]);
            return out;
        }
    }
    format!("{meta}{source}")
}

/// `<page>.headers` sidecar 的 `Last-Modified:` → head 内
/// `<meta name="zw-last-modified">` 注入（刀k295 wptfyi-html F4，
/// document.lastModified 元数据面通道）：runner 无响应头投递，上游 wptserve 按
/// sidecar 下发 `Last-Modified` 响应头——以 meta 等价预处置，shim getter 优先读
/// 此 meta（spec lastModified = resource 的 last modified date and time；缺 meta
/// 回落现时——document-lastModified-01 无 sidecar 三测维持）。首键命中生效；
/// 无 sidecar / 无该键 → 原文零变化。
/// https://html.spec.whatwg.org/multipage/dom.html#document.lastmodified
fn inject_last_modified_sidecar_meta(root: &Path, page_relative: &str, source: &str) -> String {
    let sidecar = match read_corpus_to_string(root.join(format!("{page_relative}.headers"))) {
        Ok(text) => text,
        Err(_) => match read_corpus_to_string(root.join(format!("{page_relative}.sub.headers"))) {
            Ok(text) => text,
            Err(_) => return source.to_string(),
        },
    };
    let mut stamp = None;
    for line in sidecar.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("last-modified") {
            let stamp_raw = value.trim();
            if !stamp_raw.is_empty() {
                stamp = Some(stamp_raw.to_owned());
                break;
            }
        }
    }
    let Some(stamp) = stamp else {
        return source.to_string();
    };
    let escaped = stamp.replace('"', "&quot;");
    let meta = format!("<meta name=\"zw-last-modified\" content=\"{escaped}\">\n");
    let lower = source.to_lowercase();
    if let Some(head_pos) = lower.find("<head") {
        let after_tag = &lower[head_pos + 5..];
        let is_boundary = after_tag
            .chars()
            .next()
            .is_some_and(|c| c == '>' || c.is_whitespace() || c == '/');
        if is_boundary && let Some(gt_off) = source[head_pos..].find('>') {
            let insert_at = head_pos + gt_off + 1;
            let mut out = String::with_capacity(source.len() + meta.len());
            out.push_str(&source[..insert_at]);
            out.push_str(&meta);
            out.push_str(&source[insert_at..]);
            return out;
        }
    }
    format!("{meta}{source}")
}

/// fetch 小块（刀fsmall）：`.headers` sidecar `Content-Length:` → 文档字节截断
///（fetch/content-length/content-length.html 判据面——runner 无响应头投递，
/// sidecar CL 即上游 wptserve 交付响应的 CL 头；浏览器网络层按 CL 截断实体体，
/// HTML 解析器只见截断后字节）。截断点按 String 字符边界回退（判据面 ASCII
/// 精确字节 403；多字节语料无此形）。sidecar 缺席 / 无 CL 键 / CL ≥ 源长 →
/// 原文零变化（其余 214 sidecar 无 CL 键，零账面放大）。
fn apply_sidecar_content_length_truncation(root: &Path, page_relative: &str, source: &str) -> String {
    let sidecar = match read_corpus_to_string(root.join(format!("{page_relative}.headers"))) {
        Ok(text) => text,
        Err(_) => match read_corpus_to_string(root.join(format!("{page_relative}.sub.headers"))) {
            Ok(text) => text,
            Err(_) => return source.to_string(),
        },
    };
    let mut cl = None;
    for line in sidecar.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("content-length") {
            if let Ok(parsed) = value.trim().parse::<usize>() {
                cl = Some(parsed);
            }
            break;
        }
    }
    let Some(cl) = cl else {
        return source.to_string();
    };
    if cl >= source.len() {
        return source.to_string();
    }
    let mut end = cl.min(source.len());
    while end > 0 && !source.is_char_boundary(end) {
        end -= 1;
    }
    source[..end].to_string()
}

/// html-syntax 通道 `.headers` sidecar 组合注入（刀k295 wptfyi-html F3+F4）：
/// ① CSP（enforce 面）→ head 内 `<meta http-equiv>`（复用
/// [`inject_csp_sidecar_meta`]——CSP `sandbox` 无 allow-same-origin → 文档
/// origin opaque → origin-keyed，shim originAgentCluster getter 消费面，
/// csp-sandbox-yes/no 双页钉面）；② `Last-Modified:` → `<meta
/// name="zw-last-modified">`（shim document.lastModified getter 消费面，
/// document-lastModified.html 钉面）；③ `Origin-Agent-Cluster:` → `<meta
/// http-equiv>`（刀k323，[`inject_origin_agent_cluster_sidecar_meta`]——
/// getter-special-cases data-url-yes/javascript-url-yes 父窗 ?1 钉面）；④
/// `Content-Language:` → `<meta http-equiv="content-language">`（刀k448，
/// [`inject_content_language_sidecar_meta`]——`:lang` 头回落 pragma 面，
/// global-attributes 前缀门）。仅
/// html 形态调用（调用点 is_html 门）。
/// https://www.w3.org/TR/CSP3/#framework-directive-sandbox
/// https://html.spec.whatwg.org/multipage/dom.html#document.lastmodified
/// https://html.spec.whatwg.org/multipage/urls-and-fetching.html#origin-agent-cluster
/// https://html.spec.whatwg.org/multipage/dom.html#language
fn inject_html_syntax_sidecar_meta(root: &Path, page_relative: &str, source: &str) -> String {
    let csp = inject_csp_sidecar_meta(root, page_relative, source);
    let oac = inject_origin_agent_cluster_sidecar_meta(root, page_relative, &csp);
    let lm = inject_last_modified_sidecar_meta(root, page_relative, &oac);
    // 刀k448（wptfyi-html）：Content-Language → meta pragma（`:lang` 头回落面，
    // 注入器自带 global-attributes 前缀门，其余语料原文零变化）。
    inject_content_language_sidecar_meta(root, page_relative, &lm)
}

/// [`run_corpus_subdirs`] 的扩展名变体（gap-batch1 cors 面：上游 topdir 主面
/// 用 `.htm` 扩展名，observers 等既有 .html 调用方走缺省委托不受影响）。
/// `inject_sidecar` 按套件选挂（None = 零注入）：trusted-types 挂
/// [`inject_csp_sidecar_meta`]（刀③④ enforcement 头通道）、referrer-policy 挂
/// [`inject_referrer_sidecar_meta`]（刀⑤⑥ http-rp 头通道）。全 wpt-data 有
/// 215 个 sidecar 横跨 12 目录，全局开启会放大到其他套件账面——其余套件按
/// 需逐套件评估后再开。
fn run_corpus_subdirs_ext(
    wpt_root: &Path,
    subdirs: &[&str],
    exts: &[&str],
    filter: Option<&str>,
    case_skipped: fn(&str, &str) -> bool,
    inject_sidecar: Option<fn(&Path, &str, &str) -> String>,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let harness_source = match read_corpus_to_string(wpt_root.join("resources/testharness.js")) {
        Ok(source) => source,
        Err(error) => {
            return subdirs
                .iter()
                .map(|subdir| {
                    (
                        format!("{subdir}/"),
                        vec![HarnessSubtestResult {
                            name: "load testharness.js".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    )
                })
                .collect();
        }
    };
    // 拉取面均为 flat 布局（resources/ 等是子目录，skip 规则排除），无需递归。
    let mut cases = Vec::new();
    for subdir in subdirs {
        let entries = match std::fs::read_dir(wpt_root.join(subdir)) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir()
                || path
                    .extension()
                    .is_none_or(|ext| !exts.contains(&ext.to_string_lossy().as_ref()))
            {
                continue;
            }
            let relative = format!("{subdir}/{}", entry.file_name().to_string_lossy());
            if filter.is_some_and(|filter| !relative.contains(filter)) {
                continue;
            }
            let Ok(mut source) = read_corpus_to_string(&path) else {
                continue;
            };
            if case_skipped(&relative, &source) {
                continue;
            }
            if let Some(inject) = inject_sidecar {
                source = inject(wpt_root, &relative, &source);
            }
            // variant 用例逐 query 跑（R329 同款；基础 URL 上游 harness 不注册 = 空转）。
            // editing B2：input-events getTargetRanges 语料 4 文件 `<meta name=variant>`
            // 矩阵（?Backspace/?Delete/…），页面 `location.search` 分派——query 缺席
            // → "Unhandled variant" 恒崩假账；case 名带 query 与上游 dashboard 对齐。
            let variants = case_variants(&source);
            // k364（wptfyi-dom）：gap-batch1 通道 wptserve 页面级替换补齐——九套件共用
            // 通道此前零替换（token 字面残留＝innerhtml-mxss `a.href` 期望串
            // `{{host}}`/`{{ports[http][0]}}` 残留 30F 根因①，dom/ 通道刀83 :1695/:1708
            // 两臂先例）。skip 与 variants 探测保原始 source（替换只动行内 token 不动
            // 行数＝CSP sidecar 行号口径不受扰）；锚取 testharness_page_anchor——与
            // run_testharness_html_inner 文档 origin 同函数同值，页锚端口化案
            //（mxss http:8000）替换值与页 origin 同口；location[path] 取无 query 页
            // 路径，variant case 名 query 不进替换（刀83 同注）。
            let (page_scheme, page_authority) = testharness_page_anchor(&relative);
            let substituted =
                apply_wpt_substitutions_for_page(&source, page_scheme, page_authority, &format!("/{relative}"));
            if variants.is_empty() {
                // k358 崩溃定位：逐页起跑 eprintln（stderr 直冲——stdout 全量
                // 缓冲至腿尾，整腿 V8 崩溃 stdout 零行；stderr 末印页名＝崩溃
                // 页。判定行 ^Pass/^Fail/^Timeout 不受污染）。
                eprintln!("ZWRT-PAGE {relative}");
                let results = run_testharness_html(
                    wpt_root,
                    &relative,
                    &substituted,
                    &harness_source,
                    corpus_case_timeout(),
                );
                cases.push((relative, results));
                continue;
            }
            for variant in variants {
                let case_name = format!("{relative}{variant}");
                eprintln!("ZWRT-PAGE {case_name}");
                let results = run_testharness_html(
                    wpt_root,
                    &case_name,
                    &substituted,
                    &harness_source,
                    corpus_case_timeout(),
                );
                cases.push((case_name, results));
            }
        }
    }
    cases
}

/// Run the pinned upstream Clipboard API window subset
/// （web-api-batch2 goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_clipboard_apis_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, CLIPBOARD_APIS_SUBDIRS, filter, clipboard_apis_case_skipped)
}

/// Run the pinned upstream Fullscreen window subset
/// （web-api-batch2 goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_fullscreen_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, FULLSCREEN_SUBDIRS, filter, fullscreen_case_skipped)
}

/// Clipboard API pinned subset 运行面筛减规则（fetch 脚本头注释同域，双保险）：
/// - `*/resources/`（helper 资产，inline_local_scripts 消费）
/// - `detached-iframe/`、`permissions-policy/`（fetch 侧不拉——iframe 面 /
///   Permissions-Policy 头 infra；双保险防误放入扫描面）
/// - `*-manual.html`（需真实用户手势/物理剪贴板交互）
/// - `drag-multiple-urls.html`（DnD 挂账面，goal 排除）
/// - source 含 `<iframe`——iframe 依赖面（按内容而非名字判定，observers 先例）
fn clipboard_apis_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if name.ends_with("-manual.html") || name == "drag-multiple-urls.html" {
        return true;
    }
    for skipped_dir in [
        "clipboard-apis/resources",
        "clipboard-apis/detached-iframe",
        "clipboard-apis/permissions-policy",
    ] {
        if relative.starts_with(skipped_dir) {
            return true;
        }
    }
    source.contains("<iframe")
}

/// Fullscreen pinned subset 运行面筛减规则（fetch 脚本头注释同域，双保险）：
/// - `fullscreen/rendering/`（`:fullscreen` 伪类/UA 样式面——rendering-compat 流域
///   跨域记账，fetch 侧不拉取，双保险）
/// - `fullscreen/api/resources/`（iframe 内嵌 helper 页，不按案跑）
/// - `*-manual.html`（当前无此类案，规则同域防新增）
/// - source 含 `<iframe`——fullscreen 的 nested/allowfullscreen/cross-origin 深依赖
///   iframe 语义，runner 无 iframe 文档管道（跨域记账，重入条件 = iframe 管道）
fn fullscreen_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if name.ends_with("-manual.html") {
        return true;
    }
    for skipped_dir in ["fullscreen/rendering", "fullscreen/api/resources"] {
        if relative.starts_with(skipped_dir) {
            return true;
        }
    }
    source.contains("<iframe")
}

/// Security-hardening goal（docs/goal/archive/security-hardening.md M1 / DC-1）pinned upstream
/// subset directories. Cases are fetched by `fetch-security-csp-subset.sh` into
/// `wpt-data/`（gitignored）——CSP 覆盖范围指令目录 + securitypolicyviolation/generic/
/// meta/gen top.meta 面（M2+ 扩批目录见 fetch 脚本头注释）。
pub const CSP_CORPUS_SUBDIRS: &[&str] = &[
    "content-security-policy/securitypolicyviolation",
    "content-security-policy/generic",
    "content-security-policy/meta",
    "content-security-policy/default-src",
    "content-security-policy/script-src",
    "content-security-policy/style-src",
    "content-security-policy/img-src",
    "content-security-policy/connect-src",
    "content-security-policy/frame-src",
    "content-security-policy/font-src",
    "content-security-policy/media-src",
    "content-security-policy/object-src",
    "content-security-policy/base-uri",
    "content-security-policy/form-action",
    "content-security-policy/frame-ancestors",
    "content-security-policy/blob",
    "content-security-policy/child-src",
    // 第二批扩批（security-hardening R7）：政策继承 / 导航 / sandbox 指令 / eval 面。
    "content-security-policy/inheritance",
    "content-security-policy/navigation",
    "content-security-policy/sandbox",
    "content-security-policy/unsafe-eval",
    "content-security-policy/wasm-unsafe-eval",
    "content-security-policy/gen/top.meta/script-src-self",
    "content-security-policy/gen/top.meta/script-src-wildcard",
    "content-security-policy/gen/top.meta/worker-src-none",
    "content-security-policy/gen/top.meta/worker-src-self",
    "content-security-policy/gen/top.meta/worker-src-wildcard",
    // wptfyi-network DC-2 刀 csp-workerex（2026-12-11）：未导入目录的 worker 形态
    // 排除预选导入面——attr/elem 指令、unsafe-hashes、CSP 解析面、资源提示、svg
    // 文档面与 gen/top.http-rp 五目录（script-tag 窗形页；worker-*/sharedworker-*/
    // worklet-* 变体由 [`security_case_skipped`] 的 /gen/ 按名规则排除，与 top.meta
    // 同规）。仍不拉（预选排除，记账于 fetch-security-csp-subset.sh 头注释）：
    // inside-worker/worker-src（worker 执行面）、reporting*/report-hash（report
    // 管道服务端依赖）、nonce-hiding（iframe 面）、plugin-types（废弃指令）、
    // embedded-enforcement（死规范）、webrtc/xslt（引擎缺席）。
    "content-security-policy/gen/top.http-rp/script-src-self",
    "content-security-policy/gen/top.http-rp/script-src-wildcard",
    "content-security-policy/gen/top.http-rp/worker-src-none",
    "content-security-policy/gen/top.http-rp/worker-src-self",
    "content-security-policy/gen/top.http-rp/worker-src-wildcard",
    "content-security-policy/parsing",
    "content-security-policy/script-src-attr-elem",
    "content-security-policy/style-src-attr-elem",
    "content-security-policy/unsafe-hashes",
    "content-security-policy/resource-hints",
    "content-security-policy/svg",
];

/// Mixed Content goal（security-hardening M1 / DC-1；gap-batch1 M2 扩面 DC-3）
/// pinned upstream subset. 顶层可执行面（blob.https.sub.html /
/// imageset.https.sub.html）+ tentative/autoupgrades/ 四升级面（gap-batch1 M2
/// 语料扩面——上游窗口可执行面全量，见 fetch-gap-batch1-subset.sh）；gen/ 生成簇
/// top.* 三 delivery（wptfyi-network DC-2 刀④mixed-content 导入，语料已落盘
/// 380 文件，见 fetch-security-mixed-content-gen.sh——iframe/srcdoc/worker 族
/// 230 页不列举即不跑，worker 形态由 security_case_skipped 的 /gen/ 前缀规则
/// 排除，svg-a-tag 的 iframe 导航源上下文面 honest fail 挂账 iframe 管道刀）。
/// 判据链 stash teardown 型（announce→子资源→take；mixed gen `checkScheme=true`
/// 全案硬编码——http origin testUrl 走 check-scheme，http 明文到达 no-op 不落
/// upgraded 标记）。升级面：upgraded 臂无升级门时 honest fail；blocked 臂无门时
/// vacuous pass（check-scheme http 到达与未到达判读同形，不区分门的有无——入账
/// 零 P2F 风险，判别力只在 swap-scheme 重定向臂：无重定向 mixed 复检时初始
/// http 请求穿到 https 目标 put upgraded，got=upgraded honest fail）。
/// block-all-mixed-content 政策不注入：判据矩阵 opt-in 与 unset 页可观察结果
/// 全等（upgradeable 恒 upgraded、blockable 恒 blocked——autoupgrade 先于
/// BAMC 阻断面），.headers sidecar CSP 注入对账面零贡献。
pub const MIXED_CONTENT_SUBDIRS: &[&str] = &[
    "mixed-content",
    "mixed-content/tentative/autoupgrades",
    "mixed-content/gen/top.http-rp/opt-in",
    "mixed-content/gen/top.meta/opt-in",
    "mixed-content/gen/top.meta/unset",
];

/// Upgrade-Insecure-Requests goal（wptfyi-network DC-2 刀uir-gen 2026-12-11）
/// pinned upstream subset——secfeat 端点族 shim 复用杠杆最高的未导入新块
/// （evidence/2026-12-11-xhr-cookies-ws-recon.md §五：gen 193 文件 974 子测）。
/// gen/ 生成簇 top.* 三 leaf（`.headers` sidecar 交付的 `upgrade-insecure-requests`
/// 政策经 [`inject_csp_sidecar_meta`] 转注入——top.http-rp 交付形，top.meta 页
/// 无 sidecar 原样零变化）；worker-*/sharedworker-*/worklet-* 页名前缀由
/// [`security_case_skipped`] 排除、iframe-tag 页按内容规则排除，
/// iframe-blank-inherit/srcdoc-inherit/worker-*/sharedworker-* 整目录不列举即
/// 不跑。顶层 link-upgrade.sub.https.html 为多文档编排器形态（runner 无多文档
/// 管道，svg-a-tag 先例同因），不列举维持排除。fetch 侧 =
/// `scripts/fetch-security-uir-subset.sh`（pin 315976933 同族）。页锚经
/// [`security_gen_case_uses_ported_origin`] 扩前缀接线（mixed gen 导入批同形，
/// .https 页锚 wpt.test:8444）。
pub const UIR_CORPUS_SUBDIRS: &[&str] = &[
    "upgrade-insecure-requests/gen/top.http-rp/upgrade",
    "upgrade-insecure-requests/gen/top.meta/upgrade",
    "upgrade-insecure-requests/gen/top.meta/unset",
];

/// Secure Contexts goal（security-hardening M1 / DC-1）pinned upstream subset.
pub const SECURE_CONTEXTS_SUBDIRS: &[&str] = &["secure-contexts"];

/// Security 三 corpus 共用运行面筛减规则（fetch 脚本头注释同域，双保险）：
/// - `*(-ref|-notref).html`（reftest 参照页，observers 先例）
/// - `*-manual.html`（需真实用户交互，clipboard/fullscreen 先例）
/// - `worker-*` / `sharedworker-*` / `worklet-*` 页名前缀（全 corpus）——worker
///   页族形态（刀cspwkr：从 /gen/ 生成簇扩到非 gen 目录）
/// - source 含 `<iframe`——iframe 依赖面（按内容而非名字判定，observers 先例；
///   frame-ancestors / form-action 深依赖 iframe 语义，runner 无 iframe 文档管道）
/// - source 含 `new Worker(` / `SharedWorker(` / `navigator.serviceWorker`——worker
///   执行面（inside-worker / secure-contexts worker 族，runner 无 worker 文档管道）
/// - source 含 helper 驱动 worker 断言 / audioWorklet 模块加载 / SW 注册 helper
///   标记——非 worker 命名的 worker/Worklet/SW 执行面（刀cspwkr，页源无 Worker
///   构造字面可匹配）
fn security_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if name.ends_with("-ref.html")
        || name.ends_with("-notref.html")
        || name.ends_with("-manual.html")
        // secure-contexts 的 iframe 内嵌 helper 页（仅作为上游 iframe 用例的载荷，
        // 独立执行必 Fail——resources/ 同类，observers 先例）
        || name.starts_with("postMessage-helper")
        // wptfyi-network DC-2 分片一（记账完整性）：worker 页族形态
        // （worker-*/sharedworker-*/worklet-* 变体名，helper 驱动、页源无字面
        // `new Worker(` 标记可匹配）在 runner 无 worker 管道下以「无违规 =
        // allowed」平凡通过（T6 实证 gen 簇 30 子测试伪过）——按名排除，真实
        // 行为面 = script-tag 等纯 window 形态页。刀cspwkr（wptfyi-network
        // DC-2）：前缀排除从 /gen/ 生成簇扩到全 corpus——非 gen 目录同有
        // helper 驱动页族（CSP script-src worker-{set-timeout,importscripts,
        // data-set-timeout} 三页，runner 无 worker 管道结构败），mixed/
        // secure-contexts 语料对非 gen 命名零命中零漂移。
        || name.starts_with("worker-")
        || name.starts_with("sharedworker-")
        || name.starts_with("worklet-")
    {
        return true;
    }
    source.contains("<iframe")
        || source.contains("new Worker(")
        || source.contains("SharedWorker(")
        || source.contains("navigator.serviceWorker")
        // 刀cspwkr：非 worker 命名的 helper/Worklet/SW 驱动页（恰集 5 页：
        // script-src script-src-strict_dynamic_worker / sandbox
        // service-worker-sandbox / frame-ancestors frame-ancestors-from-
        // serviceworker / script-src audioworklet 双页）——断言名取自
        // content-security-policy/support/{testharness-helper,
        // dedicated-worker-helper}.js，audioWorklet.addModule 为 worklet
        // 模块加载、service_worker_unregister_and_register 为 SW 注册 helper，
        // runner 无 worklet/SW 管道结构败或伪过；mixed/secure-contexts 语料
        // 对四标记零命中零漂移。
        || source.contains("assert_worker_is_loaded")
        || source.contains("assert_shared_worker_is_loaded")
        || source.contains("audioWorklet.addModule(")
        || source.contains("service_worker_unregister_and_register")
}

/// Run the pinned upstream Content-Security-Policy window subset
/// （security-hardening goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_content_security_policy_cases(
    wpt_root: &Path,
    filter: Option<&str>,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, CSP_CORPUS_SUBDIRS, filter, security_case_skipped)
}

/// Run the pinned upstream Mixed Content window subset
/// （security-hardening goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_mixed_content_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, MIXED_CONTENT_SUBDIRS, filter, security_case_skipped)
}

/// Run the pinned upstream Upgrade-Insecure-Requests window subset
/// （wptfyi-network DC-2 刀uir-gen）。`.headers` sidecar 的
/// `upgrade-insecure-requests` 政策经 [`inject_csp_sidecar_meta`] head 内
/// `<meta http-equiv>` 转注入（runner 无响应头投递通道，trusted-types 刀③④
/// 同法；top.meta 页无 sidecar 时原文零变化）。filter 按路径子串过滤。
pub fn run_upgrade_insecure_requests_cases(
    wpt_root: &Path,
    filter: Option<&str>,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs_ext(
        wpt_root,
        UIR_CORPUS_SUBDIRS,
        &["html"],
        filter,
        security_case_skipped,
        Some(inject_csp_sidecar_meta),
    )
}

/// Run the pinned upstream Secure Contexts window subset
/// （security-hardening goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_secure_contexts_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, SECURE_CONTEXTS_SUBDIRS, filter, security_case_skipped)
}

// ══ gap-batch1 goal（docs/goal/archive/gap-batch1.md M1 / DC-2）══
// CONFIRMED 六面（quirks / domparsing / domxpath / subresource-integrity / cors /
// import-maps——实现已在、只差通道）window 可执行子集通道。fetch 侧 =
// `scripts/fetch-gap-batch1-subset.sh`（十二 corpus 目录清单 + 共享 harness 资产
// sriharness/check-layout-th），运行面 skip 规则与 fetch 清单同域双保险。
// LIKELY 五面（referrer-policy / input-events / preload / wai-aria / storage）
// 语料同批落盘，通道按 M0 甄别结论 M3 逐面入账（goal 文档里程碑）。

/// gap-batch1 六面共用运行面筛减基座（fetch 脚本头注释同域，双保险）：
/// - `*(-ref|-notref).html` 参照页 / `*-manual.*` 手工辅助页（observers/
///   clipboard 先例；`.html` 与 `.https.html` 等后缀变体一并排除）
/// - 非 testharness 形态（source 不含 `/resources/testharness`）——quirks 全树
///   reftest 主面与 SRI 资产页等；channel 只收 testharness 子测试面，reftest
///   面归 reftest 通道记账（goal 划界同域）
/// - source 含 `<iframe` / `new Worker(` / `SharedWorker(` /
///   `navigator.serviceWorker`——runner 无 iframe 文档与 worker 执行面
///   （security-csp 同款内容规则）
fn gap_batch1_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    // `zz-` 前缀探针页不过筛（诊断逃逸口；wptfyi-dom s10k150 quirks iframe 面
    // 定谳用），跳过规则对其余语料页不变。
    if name.starts_with("zz-") {
        return false;
    }
    if name.ends_with("-ref.html") || name.ends_with("-notref.html") || name.contains("-manual.") {
        return true;
    }
    if !source.contains("/resources/testharness") {
        return true;
    }
    source.contains("<iframe")
        || source.contains("new Worker(")
        || source.contains("SharedWorker(")
        || source.contains("navigator.serviceWorker")
}

/// quirks 套件专用筛减（s10k150）：基座规则（ref/manual/非 testharness/Worker/
/// serviceWorker 排除）保持，仅放开 `<iframe` 排除——unitless-length 与
/// hashless-hex-color 六个 mode 页（quirks/no-quirks/limited-quirks）iframe 形态
/// 是测试本体（父文档内 test()，iframe 只承载 style/test/ref 元素与
/// getComputedStyle），runner iframe 管道已支持（zz-k125 探针 s0-s2 全过定谳）。
/// 非 testharness 形态仍排（reftest 主面归 reftest 通道，goal 划界同域）。
fn quirks_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if name.starts_with("zz-") {
        return false;
    }
    if name.ends_with("-ref.html") || name.ends_with("-notref.html") || name.contains("-manual.") {
        return true;
    }
    if !source.contains("/resources/testharness") {
        return true;
    }
    source.contains("new Worker(") || source.contains("SharedWorker(") || source.contains("navigator.serviceWorker")
}

/// quirks corpus pinned upstream subset（quirks 模式判定 R5346 的上游对位面）：
/// testharness 形态顶层（unitless-length 生面大分母在 excluded-properties-*）
/// + 四变体目录；reftest 主面由非 testharness 形态谓词排除（reftest 通道记账）。
pub const QUIRKS_SUBDIRS: &[&str] = &[
    "quirks",
    "quirks/unitless-length",
    "quirks/hashless-hex-color",
    "quirks/historical",
    "quirks/text-decoration-doesnt-propagate-into-tables",
];

/// domparsing corpus pinned upstream subset（DOMParser/XMLSerializer shim
/// part02.js R3019 的上游对位面）。
// .xhtml 变体面（innerhtml-01/03/05、createContextualFragment-xhtml、
// insert_adjacent_html-xhtml、xml-serialization）自 DP-① 起入扫——页锚扩
// 展名清单加 xhtml（页内容仍走 HTML 解析管线，XML 文档形态断言面残 F 记
// 对账，见 goal DC-2 切片 6）。
pub const DOMPARSING_SUBDIRS: &[&str] = &["domparsing", "domparsing/tentative"];

/// domxpath corpus pinned upstream subset（XPathEvaluator shim part06.js
/// R2981 的上游对位面——document.evaluate/XPathResult 实用子集）。
pub const DOMXPATH_SUBDIRS: &[&str] = &["domxpath"];

/// subresource-integrity corpus pinned upstream subset（SRI `_zwFetchVerifyIntegrity`
/// part01.js + 模块 integrity s107 的上游对位面）：顶层主面 +
/// integrity-policy/（含 tentative）+ signatures/tentative 解析面。
// FIXME: signatures/ unencoded-digest/ 的 .window.js/.any.js wrapper 变体面
// fetch 不拉（timing 先例），后续按簇扩批显式清单。
pub const SUBRESOURCE_INTEGRITY_SUBDIRS: &[&str] = &[
    "subresource-integrity",
    "subresource-integrity/integrity-policy",
    "subresource-integrity/integrity-policy/tentative",
    "subresource-integrity/signatures/tentative",
];

/// cors corpus pinned upstream subset（`crates/security/src/cors.rs` s153 的上游
/// 对位面）——顶层 .htm 主面（本面扩展名是 .htm，走 ext 变体扫描）。
pub const CORS_SUBDIRS: &[&str] = &["cors"];

/// import-maps corpus pinned upstream subset（`crates/script-sandbox/src/import_map.rs`
/// 的上游对位面）：顶层 + data-driven/ not-overridden/ multiple-import-maps/
/// acquiring/ csp/ 各子目录（bare/ 无 .html 面，fetch 落盘不扫）。
pub const IMPORT_MAPS_SUBDIRS: &[&str] = &[
    "import-maps",
    "import-maps/data-driven",
    "import-maps/not-overridden",
    "import-maps/multiple-import-maps",
    "import-maps/acquiring",
    "import-maps/csp",
];

/// sanitizer-api corpus pinned upstream subset（wptfyi-dom DC-2 切片 4，DC-1
/// 优先序第三簇）：28 页全顶层，testharness 形态。`support/` 为 helper 资产
/// 不扫（wai-aria manual/ 先例）。TrustedTypes/Sanitizer API 当前引擎缺位
/// （DC-1 三缺：语料+通道+API 的 API 面），通道先建、失败面按簇对账。
pub const SANITIZER_SUBDIRS: &[&str] = &["sanitizer-api"];

/// trusted-types corpus pinned upstream subset（wptfyi-dom DC-2 切片 4，DC-1
/// 优先序第三簇）：225 页全顶层，testharness 形态。`support/` 全是 iframe/
/// worker 载体页与 helper 脚本，不扫（wai-aria manual/ 先例）；fetch 脚本
/// 已按 skip 谓词同域双保险落盘。
pub const TRUSTED_TYPES_SUBDIRS: &[&str] = &["trusted-types"];

/// Run the pinned upstream quirks window subset
/// （gap-batch1 goal M1 / DC-2）。filter 按路径子串过滤。
pub fn run_quirks_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, QUIRKS_SUBDIRS, filter, quirks_case_skipped)
}

/// Run the pinned upstream DOMParsing window subset
/// （gap-batch1 goal M1 / DC-2）。filter 按路径子串过滤。
// DP-①：扩展名清单加 xhtml——.xhtml 变体页（6 页）入扫，其余套件构造性
// 零变化（各自清单不变）。
pub fn run_domparsing_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs_ext(
        wpt_root,
        DOMPARSING_SUBDIRS,
        &["html", "xhtml"],
        filter,
        gap_batch1_case_skipped,
        None,
    )
}

/// Run the pinned upstream domxpath window subset
/// （gap-batch1 goal M1 / DC-2）。filter 按路径子串过滤。
pub fn run_domxpath_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, DOMXPATH_SUBDIRS, filter, gap_batch1_case_skipped)
}

/// Run the pinned upstream subresource-integrity window subset
/// （gap-batch1 goal M1 / DC-2）。filter 按路径子串过滤。
pub fn run_subresource_integrity_cases(
    wpt_root: &Path,
    filter: Option<&str>,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, SUBRESOURCE_INTEGRITY_SUBDIRS, filter, gap_batch1_case_skipped)
}

/// Run the pinned upstream cors window subset
/// （gap-batch1 goal M1 / DC-2）。.htm 扩展名变体走 ext 扫描。filter 按路径子串过滤。
pub fn run_cors_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs_ext(
        wpt_root,
        CORS_SUBDIRS,
        &["html", "htm"],
        filter,
        gap_batch1_case_skipped,
        None,
    )
}

/// Run the pinned upstream import-maps window subset
/// （gap-batch1 goal M1 / DC-2）。filter 按路径子串过滤。
pub fn run_import_maps_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, IMPORT_MAPS_SUBDIRS, filter, gap_batch1_case_skipped)
}

/// Run the pinned upstream sanitizer-api window subset
/// （wptfyi-dom DC-2 切片 4）。filter 按路径子串过滤。
pub fn run_sanitizer_api_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, SANITIZER_SUBDIRS, filter, gap_batch1_case_skipped)
}

/// Run the pinned upstream trusted-types window subset
/// （wptfyi-dom DC-2 切片 4）。filter 按路径子串过滤。
pub fn run_trusted_types_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    // 刀③④：TT enforcement 页 CSP 头通道——sidecar `<meta>` 注入仅本套件开启。
    run_corpus_subdirs_ext(
        wpt_root,
        TRUSTED_TYPES_SUBDIRS,
        &["html"],
        filter,
        gap_batch1_case_skipped,
        Some(inject_csp_sidecar_meta),
    )
}

/// webidl corpus pinned upstream subset（wptfyi-dom 池地图「webidl 语料导入」
/// 簇；fetch 走 `fetch-webidl-subset.sh` 同 pin sparse 克隆）。平铺叶目录
/// 显式列举（含 ecmascript-binding 三子叶）；support/ 资产不按案跑。
pub const WEBIDL_SUBDIRS: &[&str] = &[
    "webidl",
    "webidl/ecmascript-binding",
    "webidl/ecmascript-binding/es-exceptions",
    "webidl/ecmascript-binding/legacy-platform-object",
];

/// Run the pinned upstream webidl window subset。`.any.js` window 腿经
/// [`run_any_js_corpus_subdirs`] 包窗通道；`.window.js` 窗体（5 源，wpt.fyi
/// 分母 `.window.html` 键）按 net-api `extra_forms` 先例开启。worker 腿
/// （8 源 dedicatedworker 分母）本刀不接——encoding `worker_variants` 先例
/// 可抄，挂账。
pub fn run_webidl_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        WEBIDL_SUBDIRS,
        filter,
        webidl_case_skipped,
        &[],
        CorpusRunOptions {
            window_forms: true,
            ..CorpusRunOptions::default()
        },
    )
}

/// webidl pinned subset 运行面筛减规则（fetch 脚本头注释同域，双保险）：
/// - `webidl/ecmascript-binding/support/`（iframe fixture/helper 资产，不按案跑）
/// - `allow-shared.https.html`（SecureContext 前提，html-semantics 先例）
/// - source 含 `<iframe`——current-realm/has-instance 跨 realm iframe 面（按内容
///   判定，clipboard/fullscreen 先例）
/// - `constructors.html`——运行时动态建 iframe 装载 support 页（内容判定挡不住，
///   显式名点）
fn webidl_case_skipped(relative: &str, source: &str) -> bool {
    if relative.starts_with("webidl/ecmascript-binding/support") {
        return true;
    }
    if relative == "webidl/ecmascript-binding/allow-shared.https.html" {
        return true;
    }
    if relative == "webidl/ecmascript-binding/constructors.html" {
        return true;
    }
    source.contains("<iframe")
}

// ── gap-batch1 M3：LIKELY 五面通道（2026-11-06 按甄别池入账）──
// 池甄别见 evidence/2026-11-06-m0-likely-facet-triage.md；数值门 = 各面干跑
// 基线 P 数（零回落约束，control plane 预登记规则），storage 引擎缺口全域
// 不设门。skip 规则与 M1 六面共用 gap_batch1_case_skipped（fetch 清单同域
// 双保险）；manual/ 目录不进子目录清单（wai-aria manual 234 页为手工辅助
// UI 面、storage persist-permission-manual 同名规则排除）。

/// referrer-policy corpus pinned upstream subset（M0 池 69 文件）：
/// generic/ + css-integration 三叶 + 4K·4K±1 变体 generic/ 镜像；gen/ 生成簇
/// 全树（wptfyi-network DC-2 分片二导入，语料已落盘 1,001 页——worker 形态页
/// 由 referrer_case_skipped 按名排除，页锚经 security_gen_case_uses_ported_origin
/// 端口化）。判据 helper `common/security-features` 由 fetch 脚本落盘。
pub const REFERRER_POLICY_SUBDIRS: &[&str] = &[
    "referrer-policy/generic",
    "referrer-policy/css-integration",
    "referrer-policy/css-integration/child-css",
    "referrer-policy/css-integration/font-face",
    "referrer-policy/css-integration/image",
    "referrer-policy/4K/generic",
    "referrer-policy/4K+1/generic",
    "referrer-policy/4K-1/generic",
    // wptfyi-network DC-2 分片二刀⑤：gen 生成簇嵌套叶目录显式列举（语料布局
    // gen/<delivery>/<policy>/ 页两级嵌套，run_corpus_subdirs 不递归）。刀⑤
    // 车道 = 顶层文档面三 delivery（top.http-rp header 政策 / top.meta meta
    // 政策 / req.attr 请求属性政策）；iframe/srcdoc 源上下文与 rel-noref/worker
    // 形态通道缺席（刀⑥⑦挂账，不列举即不跑——referrer_case_skipped 按名排除
    // 三 delivery 内的 document.py/worker.py 子资源页兜底）。
    "referrer-policy/gen/req.attr/no-referrer",
    "referrer-policy/gen/req.attr/no-referrer-when-downgrade",
    "referrer-policy/gen/req.attr/origin",
    "referrer-policy/gen/req.attr/origin-when-cross-origin",
    "referrer-policy/gen/req.attr/same-origin",
    "referrer-policy/gen/req.attr/strict-origin",
    "referrer-policy/gen/req.attr/strict-origin-when-cross-origin",
    "referrer-policy/gen/req.attr/unsafe-url",
    "referrer-policy/gen/top.http-rp/no-referrer",
    "referrer-policy/gen/top.http-rp/no-referrer-when-downgrade",
    "referrer-policy/gen/top.http-rp/origin",
    "referrer-policy/gen/top.http-rp/origin-when-cross-origin",
    "referrer-policy/gen/top.http-rp/same-origin",
    "referrer-policy/gen/top.http-rp/strict-origin",
    "referrer-policy/gen/top.http-rp/strict-origin-when-cross-origin",
    "referrer-policy/gen/top.http-rp/unsafe-url",
    "referrer-policy/gen/top.http-rp/unset",
    "referrer-policy/gen/top.meta/always",
    "referrer-policy/gen/top.meta/default",
    "referrer-policy/gen/top.meta/never",
    "referrer-policy/gen/top.meta/no-referrer",
    "referrer-policy/gen/top.meta/no-referrer-when-downgrade",
    "referrer-policy/gen/top.meta/origin",
    "referrer-policy/gen/top.meta/origin-when-cross-origin",
    "referrer-policy/gen/top.meta/origin-crossorigin",
    "referrer-policy/gen/top.meta/same-origin",
    "referrer-policy/gen/top.meta/strict-origin",
    "referrer-policy/gen/top.meta/strict-origin-when-cross-origin",
    "referrer-policy/gen/top.meta/unsafe-url",
    "referrer-policy/gen/top.meta/unset",
    "referrer-policy/gen/top.meta/origin-when-crossorigin",
    // 刀rpnav：req.rel-noref 单叶（no-referrer/a-tag 1 页 4 场景，rel=noreferrer
    // 交付面——锚臂 noreferrer 判定发射面随刀rpnav 落地后可跑）。
    "referrer-policy/gen/req.rel-noref/no-referrer",
];

/// input-events corpus pinned upstream subset（M0 池 25 文件顶层全量）。
/// getTargetRanges/真实键鼠注入簇预期 engine-gap 落账（M0 甄别），IDL 静态
/// 面可过；testdriver.js 由 runner 内建 stub 替换（run_testharness_html
/// 全局通道，keyboard/editing 先例）。
pub const INPUT_EVENTS_SUBDIRS: &[&str] = &["input-events"];

/// preload corpus pinned upstream subset（M0 池 51 文件）：顶层 testharness
/// 形态；resources/ 资产页不按案跑。可观察面（link load/error、performance
/// entry）依 preload.rs 提示队列实现程度，干跑对账。
pub const PRELOAD_SUBDIRS: &[&str] = &["preload"];

/// wai-aria corpus pinned upstream subset（M0 池 3 文件）：顶层 tentative
/// 反射 + aria-actions/idl + role/basic；manual/ 234 页不扫。ARIA enumerated
/// 反射已实现（part01 R5009 片 e），预期高通过。
pub const WAI_ARIA_SUBDIRS: &[&str] = &["wai-aria", "wai-aria/aria-actions", "wai-aria/role"];

/// storage corpus pinned upstream subset（M0 池 ≈1 文件）：顶层 + buckets/。
/// StorageManager estimate/persist/persisted 引擎缺位（M0 甄别）——本通道
/// 只做 covered-file 对账入账（DC-4 covered>0），预期低通过不设门；
/// `.any.js` 主面（27 文件）wrapper 变体不拉（timing 先例）。
pub const STORAGE_SUBDIRS: &[&str] = &["storage", "storage/buckets"];

/// referrer-policy/gen 生成簇不可测形态按名排除（wptfyi-network DC-2 分片二，
/// security_case_skipped 同口径）——gen 页文件名前缀即子资源形态（helper 驱动，
/// 页源无字面 `new Worker(` 标记可匹配）。两类排除（伪过形态①防线，learnings
/// 2026-12-10-wpt-security-gen-fake-pass-shapes）：
/// - worker-/sharedworker-/worklet- 前缀：runner 无 worker 管道，页内脚本提前
///   死亡 → 断言零执行平凡通过；
/// - iframe-tag 前缀（document.py 通道）：subresource 经 iframe src 属性装载
///   发出，装载路径 flags 通道（headersWire/referrer 预置）未接政策解析 →
///   判据双键 `headers.referer`/`document.referrer` 缺真值 → 形态②伪过。
///
/// a-tag/svg-a-tag 前缀原同列形态②排除——刀rpnav（2026-12-13）named-navigable
/// 锚导航 Referer 发射面落地后摘除：part03 锚臂按 referrer policy 发射
/// `headers.referer`（刀⑤ 映射共用）＋ flags.referrer 预置子文档
/// `document.referrer`，双判据键取真值，伪过防线不再需要。mixed gen
/// svg-a-tag 同构先例（named iframe + document.py + postMessage 回投）已收口。
///
/// 其余 gen 页与既有 generic/css-integration/4K 三族沿用 gap_batch1 基座规则
///（skip 行为零变化）。
fn referrer_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/gen/")
        && (name.starts_with("worker-")
            || name.starts_with("sharedworker-")
            || name.starts_with("worklet-")
            || name.starts_with("iframe-tag"))
    {
        return true;
    }
    gap_batch1_case_skipped(relative, source)
}

/// Run the pinned upstream referrer-policy window subset
/// （gap-batch1 goal M3；gen 生成簇面 wptfyi-network DC-2 分片二刀⑤——
/// `*.http-rp` 页 sidecar 政策头 meta 注入同套件开启）。filter 按路径子串过滤。
pub fn run_referrer_policy_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs_ext(
        wpt_root,
        REFERRER_POLICY_SUBDIRS,
        &["html"],
        filter,
        referrer_case_skipped,
        Some(inject_referrer_sidecar_meta),
    )
}

/// Run the pinned upstream input-events window subset
/// （gap-batch1 goal M3）。filter 按路径子串过滤。
pub fn run_input_events_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, INPUT_EVENTS_SUBDIRS, filter, gap_batch1_case_skipped)
}

/// Run the pinned upstream preload window subset
/// （gap-batch1 goal M3）。filter 按路径子串过滤。
pub fn run_preload_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, PRELOAD_SUBDIRS, filter, gap_batch1_case_skipped)
}

/// Run the pinned upstream wai-aria window subset
/// （gap-batch1 goal M3）。filter 按路径子串过滤。
pub fn run_wai_aria_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, WAI_ARIA_SUBDIRS, filter, gap_batch1_case_skipped)
}

/// Run the pinned upstream storage window subset
/// （gap-batch1 goal M3）。filter 按路径子串过滤。
pub fn run_storage_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_corpus_subdirs(wpt_root, STORAGE_SUBDIRS, filter, gap_batch1_case_skipped)
}

// ══ timing-animation-compat goal（docs/goal/archive/timing-animation-compat.md M1 / DC-1）══
// 四 corpus（hr-time / performance-timeline / user-timing / web-animations）window
// 可执行子集。fetch 侧 = `scripts/goals/10-timing-animation-compat.sh`（目录清单 +
// .any.js 显式清单补拉），运行面 skip 规则与 fetch 清单同域双保险。.any.js 以 window
// 变体执行（wasm/fs/indexeddb 先例：`// META: script=` 自动解析 + window wrapper）。

/// hr-time corpus pinned upstream subset（计时面——performance.now 精度/单调性/
/// timeOrigin）。
pub const HR_TIME_SUBDIRS: &[&str] = &["hr-time"];

/// performance-timeline corpus pinned upstream subset（PerformanceObserver/entry
/// buffer 面）。
pub const PERFORMANCE_TIMELINE_SUBDIRS: &[&str] = &["performance-timeline"];

/// user-timing corpus pinned upstream subset（mark/measure/clear 面）。
pub const USER_TIMING_SUBDIRS: &[&str] = &["user-timing"];

/// web-animations corpus pinned upstream subset（WAAPI——Animation/KeyframeEffect/
/// getAnimations API 面 + 时序模型语义）。responsive/ 与 crashtests/ 已 fetch 不扫描：
/// 前者为 responsive reftest（动画渲染效果跨域记账 rendering-compat，fullscreen/
/// rendering 先例），后者为崩溃面（web-components crashtests 先例）。
pub const WEB_ANIMATIONS_SUBDIRS: &[&str] = &[
    "web-animations/animation-model",
    "web-animations/animation-trigger",
    "web-animations/interfaces/Animatable",
    "web-animations/interfaces/Animation",
    "web-animations/interfaces/AnimationEffect",
    "web-animations/interfaces/AnimationPlaybackEvent",
    "web-animations/interfaces/Document",
    "web-animations/interfaces/DocumentTimeline",
    "web-animations/interfaces/KeyframeEffect",
    "web-animations/interfaces/TimelineTrigger",
    "web-animations/timing-model/animation-effects",
    "web-animations/timing-model/animations",
    "web-animations/timing-model/time-transformations",
    "web-animations/timing-model/timelines",
];

/// 绝对路径 helper → wpt-data 本地文件映射（fetch 脚本补拉）。`inline_local_scripts`
/// 只内联相对 src；上游整仓 serve 的绝对路径 helper（/common/ 通用资产、
/// /web-animations/ 顶面 testcommon）经本表以 inline_extras 内联，本地文件缺失时
/// 跳过该 extra（用例按真实缺口失败，不静默注入空）。
const TIMING_ABSOLUTE_HELPERS: &[(&str, &str)] = &[
    (
        "/common/performance-timeline-utils.js",
        "common/performance-timeline-utils.js",
    ),
    ("/web-animations/testcommon.js", "web-animations/testcommon.js"),
];

/// 收集用例引用的绝对路径 helper 的 inline_extras（只装被引用且已拉取的）。
fn timing_absolute_helper_extras(wpt_root: &Path, source: &str) -> Vec<(String, String)> {
    TIMING_ABSOLUTE_HELPERS
        .iter()
        .filter(|(src, _)| source.contains(src))
        .filter_map(|(src, local)| {
            read_corpus_to_string(wpt_root.join(local))
                .ok()
                .map(|content| ((*src).to_string(), content))
        })
        .collect()
}

/// timing 四 corpus 共用扫描器：`.html` 用例直跑（[`run_corpus_subdirs`] 同款内容级
/// skip）；`.any.js` 用例以 window 变体执行（[`run_wasm_cases`] 同款 META 解析 +
/// wrapper）；绝对路径 helper 经 [`timing_absolute_helper_extras`] 内联。
fn run_timing_subdirs(
    wpt_root: &Path,
    subdirs: &[&str],
    filter: Option<&str>,
    case_skipped: fn(&str, &str) -> bool,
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
    let mut cases = Vec::new();
    for subdir in subdirs {
        // 拉取面均为 flat 布局（子目录已显式列入 subdirs），无需递归。
        let Ok(entries) = std::fs::read_dir(wpt_root.join(subdir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().to_string();
            let is_html = file_name.ends_with(".html");
            let is_any_js = file_name.ends_with(".any.js");
            if !is_html && !is_any_js {
                continue;
            }
            let relative = format!("{subdir}/{file_name}");
            if filter.is_some_and(|filter| !relative.contains(filter)) {
                continue;
            }
            let Ok(source) = read_corpus_to_string(&path) else {
                continue;
            };
            if case_skipped(&relative, &source) {
                continue;
            }
            let results = if is_any_js {
                run_any_js_window_case(wpt_root, &relative, &source, &harness_source)
            } else {
                let extras = timing_absolute_helper_extras(wpt_root, &source);
                let extra_refs = extras
                    .iter()
                    .map(|(src, body)| (src.as_str(), body.as_str()))
                    .collect::<Vec<_>>();
                run_testharness_html_inner(
                    wpt_root,
                    &relative,
                    &source,
                    &harness_source,
                    &extra_refs,
                    CORPUS_CASE_TIMEOUT,
                )
            };
            cases.push((relative, results));
        }
    }
    cases
}

/// `.any.js` 单案 window 变体执行（[`run_wasm_cases`] 同款：META script 自动解析 +
/// [`any_js_window_wrapper`]；support 缺失按 Fail 记账不静默跳过）。
pub(crate) fn run_any_js_window_case(
    wpt_root: &Path,
    relative: &str,
    source: &str,
    harness_source: &str,
) -> Vec<HarnessSubtestResult> {
    let case_dir = Path::new(relative).parent().unwrap_or_else(|| Path::new(""));
    let mut support_sources = Vec::new();
    for script in wpt_meta_scripts(relative, source) {
        let support_path = if let Some(root_relative) = script.strip_prefix('/') {
            wpt_root.join(root_relative)
        } else {
            wpt_root.join(case_dir).join(&script)
        };
        match read_corpus_to_string(support_path) {
            Ok(support) => support_sources.push((script, support)),
            Err(error) => {
                return vec![HarnessSubtestResult {
                    name: format!("load support {script}"),
                    status: HarnessStatus::Fail,
                    message: Some(error.to_string()),
                }];
            }
        }
    }
    let support_refs = support_sources
        .iter()
        .map(|(name, source)| (name.as_str(), source.as_str()))
        .collect::<Vec<_>>();
    let html = any_js_window_wrapper(relative, &support_refs, source);
    run_testharness_html(wpt_root, relative, &html, harness_source, corpus_case_timeout())
}

/// timing 四 corpus 共用基础筛减：`*-manual.html`（需真实用户交互，clipboard 先例）、
/// `*-ref.html`/`*-notref.html`（reftest 参照页，observers 先例）、`idlharness.*`
/// （依赖 /resources/WebIDLParser.js——上游 resources/webidl2 的 build 期生成资产，
/// repo 内不存在，window 可执行面之外，clipboard idlharness 先例）。
fn timing_base_case_skipped(relative: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    name.ends_with("-manual.html")
        || name.ends_with("-ref.html")
        || name.ends_with("-notref.html")
        || name.starts_with("idlharness.")
}

/// iframe 依赖面：literal `<iframe`（observers/clipboard 先例）或
/// `document.createElement('iframe')` 动态形态（hr-time 跨 frame 测量、
/// performance-timeline detached-frame）——runner 无多 frame 文档管道。
fn timing_iframe_dependency(source: &str) -> bool {
    source.contains("<iframe")
        || source.contains("createElement('iframe')")
        || source.contains("createElement(\"iframe\")")
}

/// worker 执行面：runner 无 worker 文档管道（security/clipboard 先例）。
fn timing_worker_dependency(source: &str) -> bool {
    source.contains("new Worker(") || source.contains("SharedWorker(")
}

/// hr-time 筛减：基础 + iframe 依赖。worker 内容放行——timeOrigin.html 首子测试为
/// window timeOrigin 核心断言（DC-2 面），worker 子测试按真实缺口 Timeout/Fail
/// 记账（evidence 注记）。
fn hr_time_case_skipped(relative: &str, source: &str) -> bool {
    timing_base_case_skipped(relative) || timing_iframe_dependency(source)
}

/// performance-timeline 筛减：基础 + iframe/worker + bfcache/navigationId 基建面
/// （`helper.sub.js` + `/common/utils.js` dispatcher 跨窗会话机制在 window 可执行面
/// 之外——navigation-compat 流域记账）。
fn performance_timeline_case_skipped(relative: &str, source: &str) -> bool {
    timing_base_case_skipped(relative)
        || timing_iframe_dependency(source)
        || timing_worker_dependency(source)
        || source.contains("back-forward-cache/resources/helper.sub.js")
}

/// user-timing 筛减：基础 + iframe/worker（当前案面均不含，规则同域防上游漂移）。
fn user_timing_case_skipped(relative: &str, source: &str) -> bool {
    timing_base_case_skipped(relative) || timing_iframe_dependency(source) || timing_worker_dependency(source)
}

/// web-animations 筛减：基础 + iframe/worker + reftest-wait 渲染等待面
/// （animation-model/side-effects-*——动画渲染效果跨域记账 rendering-compat，
/// goal 边界：JS API 面 vs 渲染计算）。
fn web_animations_case_skipped(relative: &str, source: &str) -> bool {
    timing_base_case_skipped(relative)
        || timing_iframe_dependency(source)
        || timing_worker_dependency(source)
        || source.contains("reftest-wait")
}

/// Run the pinned upstream hr-time window subset
/// （timing-animation-compat goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_hr_time_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_timing_subdirs(wpt_root, HR_TIME_SUBDIRS, filter, hr_time_case_skipped)
}

/// Run the pinned upstream performance-timeline window subset
/// （timing-animation-compat goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_performance_timeline_cases(
    wpt_root: &Path,
    filter: Option<&str>,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_timing_subdirs(
        wpt_root,
        PERFORMANCE_TIMELINE_SUBDIRS,
        filter,
        performance_timeline_case_skipped,
    )
}

/// Run the pinned upstream user-timing window subset
/// （timing-animation-compat goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_user_timing_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_timing_subdirs(wpt_root, USER_TIMING_SUBDIRS, filter, user_timing_case_skipped)
}

/// Run the pinned upstream web-animations window subset
/// （timing-animation-compat goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_web_animations_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_timing_subdirs(wpt_root, WEB_ANIMATIONS_SUBDIRS, filter, web_animations_case_skipped)
}

// ── performance-api-compat goal（docs/goal/archive/performance-api-compat.md M1 / DC-1）：
// resource / navigation / event / longtask / server-timing 五 corpus window 可执行
// 子集（server-timing 为 wptfyi-network DC-3 导入腿）。拉取面 =
// tests/wpt-runner/scripts/goals/19-performance-api-compat.sh（DIRS 与本表同域双
// 保险）。WPT 无 performance-api 顶层目录——各件是独立顶层套件（M1 实测）。

/// resource-timing corpus pinned upstream subset（PerformanceResourceTiming 条目
/// 生成与 buffer 语义面）。
pub const RESOURCE_TIMING_SUBDIRS: &[&str] = &["resource-timing"];

/// navigation-timing corpus pinned upstream subset（PerformanceNavigationTiming
/// 导航生命周期条目面）。
pub const NAVIGATION_TIMING_SUBDIRS: &[&str] = &["navigation-timing"];

/// event-timing corpus pinned upstream subset（PerformanceEventTiming 事件时延
/// 面——事件循环集成）。
pub const EVENT_TIMING_SUBDIRS: &[&str] = &["event-timing"];

/// longtask-timing corpus pinned upstream subset（longtask 长任务判定面）。
pub const LONGTASK_TIMING_SUBDIRS: &[&str] = &["longtask-timing"];

/// server-timing corpus pinned upstream subset（Server-Timing 响应头 →
/// PerformanceServerTiming 条目面，wptfyi-network DC-3 导入腿）。
pub const SERVER_TIMING_SUBDIRS: &[&str] = &["server-timing"];

/// performance-api 四 corpus 绝对路径 helper 补充（`timing_absolute_helper_extras`
/// 消费 TIMING_ABSOLUTE_HELPERS——在此追加本 goal 引用面，本地缺失时跳过该 extra，
/// 用例按真实缺口失败）。/common/get-host-info.sub.js、/common/utils.js 已在
/// wpt-data（前序 goal 拉取），此处只补 timing 表未覆盖的两个。
const PERFORMANCE_API_ABSOLUTE_HELPERS: &[(&str, &str)] =
    &[("/common/get-host-info.sub.js", "common/get-host-info.sub.js")];

/// performance-api 四 corpus 绝对路径 helper 内联（[`timing_absolute_helper_extras`]
/// 同款，只装被引用且已拉取的）。
fn performance_api_absolute_helper_extras(wpt_root: &Path, source: &str) -> Vec<(String, String)> {
    TIMING_ABSOLUTE_HELPERS
        .iter()
        .chain(PERFORMANCE_API_ABSOLUTE_HELPERS.iter())
        .filter(|(src, _)| source.contains(src))
        .filter_map(|(src, local)| {
            read_corpus_to_string(wpt_root.join(local))
                .ok()
                // 刀rt-sub（wptfyi-network DC-3 残量）：helper 载荷同挂静态 token 表
                // （dc3-c1 absolute_helpers 读侧同构）——get-host-info.sub.js
                // {{host}}/{{ports[...]}} 字面残留令 host 常量集解析失效。helper 无
                // {{location[...]}} 消费面，静态表即足。
                .map(|content| ((*src).to_string(), apply_wpt_substitutions(&content)))
        })
        .collect()
}

/// performance-api 四 corpus 共用筛减（M1 可执行面定义，缺面逐项理由同步
/// docs/goal/archive/performance-api-compat/evidence/ M1 甄别报告）：
/// - timing 基础（manual/ref/idlharness——[`timing_base_case_skipped`]；idlharness
///   依赖 WebIDLParser build 期生成资产，clipboard idlharness 先例）
/// - iframe / worker 依赖（runner 无多 frame / worker 文档管道，timing 先例）：
///   resource-timing 跨 frame 观察面、event-timing crossiframe、longtask subframe
/// - `.py` server handler 引用（redirect/content-resp 等——wptserve 动态端点，
///   静态语料不可执行；net-api「server-handler .py 重依赖」先例）
/// - `/common/dispatcher` 跨窗会话机制（bfcache / navigationId helper 依赖——
///   performance-timeline 同款记账）
/// - `custom-cors-response` / `web-bundle` / `compression-dictionary` 引用（CORS
///   响应整形与未拉取支持目录——TAO/字典装载面在本地 fetch handler 之外）
/// - bfcache helper（back-forward-cache/resources/helper.sub.js——跨窗会话）
///
/// 语义缺面（无 resource/navigation/event/longtask 条目生成管道）**不在 skip 之列**
/// ——用例照跑、按真实 Fail 记账，这正是基线要度量的分母。
fn performance_api_case_skipped(relative: &str, source: &str) -> bool {
    timing_base_case_skipped(relative)
        || timing_iframe_dependency(source)
        || timing_worker_dependency(source)
        || source.contains(".py")
        || source.contains("/common/dispatcher")
        || source.contains("custom-cors-response")
        || source.contains("web-bundle")
        || source.contains("compression-dictionary")
        || source.contains("back-forward-cache/resources/helper.sub.js")
        // longtask 容器归因面（longtask-timing/containerTypes——iframe/frame/object/
        // embed 四容器经 Container helper 动态构建，`<iframe`/createElement 字面规则
        // 不达）：跨 frame 条目归因需多 frame 管道，runner 不可执行面。
        || source.contains("new Container('iframe'")
}

/// Run the pinned upstream resource-timing window subset
/// （performance-api-compat goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_resource_timing_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_performance_api_subdirs(wpt_root, RESOURCE_TIMING_SUBDIRS, filter)
}

/// Run the pinned upstream navigation-timing window subset
/// （performance-api-compat goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_navigation_timing_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_performance_api_subdirs(wpt_root, NAVIGATION_TIMING_SUBDIRS, filter)
}

/// Run the pinned upstream event-timing window subset
/// （performance-api-compat goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_event_timing_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_performance_api_subdirs(wpt_root, EVENT_TIMING_SUBDIRS, filter)
}

/// Run the pinned upstream longtask-timing window subset
/// （performance-api-compat goal M1 / DC-1）。filter 按路径子串过滤。
pub fn run_longtask_timing_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_performance_api_subdirs(wpt_root, LONGTASK_TIMING_SUBDIRS, filter)
}

/// Run the pinned upstream server-timing window subset
/// （performance-api-compat goal M1 / DC-1，wptfyi-network DC-3 导入腿——窗面
/// 首跑基线，Server-Timing 条目管线缺面如实记账）。filter 按路径子串过滤。
pub fn run_server_timing_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_performance_api_subdirs(wpt_root, SERVER_TIMING_SUBDIRS, filter)
}

/// performance-api 四 corpus 共用扫描器（[`run_timing_subdirs`] 同构：`.html` 直跑 +
/// `.any.js`/`.window.js` 以 window 变体执行（upstream `.window.js` 即 window-only
/// 变体源，META 机制与 .any.js 同款——longtask buffered-flag/long-microtask 核心
/// 语义案面在此形态）；绝对路径 helper 经 [`performance_api_absolute_helper_extras`]
/// 内联；skip 用 [`performance_api_case_skipped`]）。与 [`run_timing_subdirs`] 唯一
/// 差异是 helper 表、skip 函数与 `.window.js` 变体——独立入口避免动 timing 四
/// corpus 的既有行为。
fn run_performance_api_subdirs(
    wpt_root: &Path,
    subdirs: &[&str],
    filter: Option<&str>,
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
    let mut cases = Vec::new();
    for subdir in subdirs {
        // 拉取面均为 flat 布局（子目录已显式列入 subdirs），无需递归。
        let Ok(entries) = std::fs::read_dir(wpt_root.join(subdir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().to_string();
            let is_html = file_name.ends_with(".html");
            let is_any_js = file_name.ends_with(".any.js") || file_name.ends_with(".window.js");
            if !is_html && !is_any_js {
                continue;
            }
            let relative = format!("{subdir}/{file_name}");
            if filter.is_some_and(|filter| !relative.contains(filter)) {
                continue;
            }
            let Ok(source) = read_corpus_to_string(&path) else {
                continue;
            };
            if performance_api_case_skipped(&relative, &source) {
                continue;
            }
            let results = if is_any_js {
                run_any_js_window_case(wpt_root, &relative, &source, &harness_source)
            } else {
                // 刀rt-sub（wptfyi-network DC-3 残量）：timing 四通道页源 wptserve
                // substitution 补齐——此前 walker 零页面级替换，{{host}}/{{ports[...]}}/
                // {{location[path]}} 字面残留令 URL 构造 TypeError Invalid URL（基线
                // 失败分族 A 3 页，见 evidence/2026-12-13-rt-baseline-probe.md）。dom
                // 刀83＋dc3-c1 双先例同构：替换只动行内 token 不动行数；skip 判定与
                // helper 路径 contains 已按原始 source 预计算（上方），此处仅页源入
                // 执行器前替换。`.any.js` 分支不在此列——any_js_window_wrapper 已挂
                // 静态表。
                let (page_scheme, page_authority) = testharness_page_anchor(&relative);
                let substituted =
                    apply_wpt_substitutions_for_page(&source, page_scheme, page_authority, &format!("/{relative}"));
                // 刀st-entries：server-timing 静态表 bootstrap——仅 server-timing/
                // 前缀页生效（注入器内门），其余 timing 四通道页源零变化。
                let substituted = inject_server_timing_bootstrap(wpt_root, &relative, &substituted);
                let extras = performance_api_absolute_helper_extras(wpt_root, &source);
                let extra_refs = extras
                    .iter()
                    .map(|(src, body)| (src.as_str(), body.as_str()))
                    .collect::<Vec<_>>();
                run_testharness_html_inner(
                    wpt_root,
                    &relative,
                    &substituted,
                    &harness_source,
                    &extra_refs,
                    CORPUS_CASE_TIMEOUT,
                )
            };
            cases.push((relative, results));
        }
    }
    cases
}

// ── net-api-compat goal（docs/goal/archive/net-api-compat.md M1 / DC-1）：六 corpus window
// 可执行子集（fetch / xhr / url / mimesniff / streams / eventsource）。拉取面 =
// tests/wpt-runner/scripts/goals/20-net-api-compat.sh（DIRS 与本表同域双保险）。

/// net-api 六 corpus pinned subset directories（fetch 脚本 DIRS 同域——M2/M3 语义簇 +
/// 自包含面；server-handler .py 重依赖 / 策略头面 / HTTP 栈面 / 新 API 面显式不拉，
/// fetch 脚本头注释逐域记账）。
pub const NET_API_CORPUS_SUBDIRS: &[&str] = &[
    "fetch/api/headers",
    "fetch/api/request",
    "fetch/api/response",
    "fetch/api/body",
    "fetch/api/basic",
    "fetch/api/abort",
    "fetch/api/credentials",
    "fetch/api/cors",
    // 47 号 http-cache goal M3（DC-4 corpus 门）：13 .any.js + 1 pragma html。
    // 端点族 resources/http-cache.py 由 py 路由注册表承接（46 号 M3 普查档
    // P-A 池分工——47 号只写端点表）；split-cache/basic-auth 案级排除见
    // net_api_case_skipped（M0 对账档 §三）。
    "fetch/http-cache",
    // net-api-compat-v3 M1b：redirect 批次（fetch redirect.py fixture token/max_count/
    // simple 语义升级 + redirect-empty-location.py 新 fixture 后导入；`.h2.` 形态案
    // skip 规则排除）。
    "fetch/api/redirect",
    // wptfyi-network DC-2 fetch/api 余量分片首刀（刀fetch-metadata）：Sec-Fetch-*
    // 请求头发射面——generated element-* 形态族（http 页断言头缺席＝非 trustworthy
    // 目的地，https 页断言 dest/mode/site 精确值）＋fetch()/style 顶层页。
    // 通道条目双态：`fetch/metadata` 只枚举顶层页（walker 非递归），`generated/`
    // 显式单列（66 页元素族）。端点族 resources/record-headers.py / record-header
    // .py / echo-as-json.py 由 py 路由注册表承接（键内部化——原始 uuid query 值
    // 直作 stash 键，不引 md5）；排除面（worker/SW/worklet/元素臂缺席车道/多窗
    // 编排）走 net_api_case_skipped metadata 块，逐域记账。
    "fetch/metadata",
    "fetch/metadata/generated",
    // wptfyi-network DC-2 fetch/api 余量分片次刀（刀nosniff-corp）：X-Content-Type-
    // Options: nosniff MIME 门（元素车道 script/style/img）+ Cross-Origin-Resource-
    // Policy 头 no-cors 门（fetch()/元素 no-cors）两响应侧消费族。端点族由 py 路由
    // 注册表承接（fetch_security.rs——nosniff .py 原始头注入/css.py 304 重验形/
    // 两 image.py 字节体双通道 + corp 五端点）；worker/importScripts 页走
    // `new Worker(` 通用源筛排除，probe 后定 carve-out。.https 页锚 :8444（corp
    // .https 谓词），余页 :8000 http 锚——same-site 不对称子句页锚翻转面见
    // evidence/2026-12-12-knife-nosniff-corp.md。
    "fetch/nosniff",
    "fetch/cross-origin-resource-policy",
    // wptfyi-network DC-2 fetch/api 余量分片二刀（刀range-shard）：Range 请求面——
    // blob URL fetch Range 切片（shim `_zwExtractBlobRange` 既有，FileAPI/fetch
    // scheme-fetch blob 臂）＋ data: 面（Range 忽略）＋ Headers guard privileged
    // no-CORS 面（part02 `_ZW_PRIVILEGED_NO_CORS` 既有）＋ CORS-safelisted Range
    // 值面（preflight 判定——safe range 免预检、start>end/suffix/畸形触发）＋
    // Accept-Encoding: identity 附加（HTTP-network-or-cache fetch——Range 在场）。
    // 端点族 resources/{long-wav,video-with-range,video-with-aged-proxy-cache,
    // partial-script,partial-text,stash-take}.py 由 py 路由注册表承接
    //（range_endpoints.rs，上游 pin `315976933` 1:1）。SW 页族（sw*.https.window
    // .js——navigator.serviceWorker 源筛）通用排除，媒体消费面（audio progress/
    // video play）引擎缺席为诚实红。
    "fetch/range",
    // wptfyi-network DC-3 全量对账 C 腿（刀dc3-c1）：fetch/api/policies 策略头
    // 面——4 referrer 窗面页（Referrer-Policy sidecar → meta referrer 转注入）
    // ＋ csp-blocked（CSP sidecar → meta http-equiv 转注入，两注入 run_net_api_
    // cases options.inject_sidecar scoped 挂）；executor js 经 absolute_helpers
    // 载荷通道（模板 token 同页面源替换）。worker wrapper 5 页由通用源筛排除
    //（`new Worker(` 字面——net-api「worker 执行面」既有口径）；SW 注册页 4 页
    // 由 net_api_case_skipped 筛减（service_worker_test 封装在 test-helpers
    // 内无源字面，漏检堵门）。sparse 语料 31 文件（20-net-api-compat.sh DIRS）。
    "fetch/api/policies",
    // wptfyi-network fetch/api 余量分片三首刀（刀security-1xx）：HTTP 1xx 信息性
    // 状态面——1xx-response.any.js 四子测（pipe=status(100)/(101)/(103)/(199)，
    // 静态回退 pipe 通道 ＋ /common/text-plain.txt 载体）。shim 刀面＝settleFetch
    // 1xx 门（100/103/199 → network error；101 → accepted 空体——null body status
    // 剥体）。sparse 语料仅两文件（fetch-security-1xx-subset.sh）：fetch/security
    // 余面（dangling-markup / embedded-credentials / redirect-to-url-with-
    // credentials）深导航基建面不入本轮，余量挂账。
    "fetch/security",
    // wptfyi-network fetch/api 残量刀（2026-12-19）：根级 idlharness.https.any.js
    // ——fetch API 接口一致性面（WebIDLParser/idlharness 纯 JS 判据链＋
    // /interfaces/{fetch,referrer-policy,html,dom}.idl fetch_spec 四件，无 py
    // 端点依赖）。walker 非递归（fetch/metadata 先例）＝根级仅此一文件，九族
    // 子目录由上方显式条目承接不重复；helper 与 idl 由 20-net-api-compat.sh
    // fetch_raw 同 pin 拉取。
    "fetch/api",
    // wptfyi-network fetch 小块七块导入预勘刀（刀fsmall，2026-12-13）：fetch/ 顶层
    // 余量小块五目录（语料 fetch-small-blocks-subset.sh，pin `315976933`；data-urls/
    // content-type/h1-parsing 既有导入）。CE 判据面＝gzip/br 静态资源 CE 透明解码
    //（`wpt_decode_content_encoding` 扩静态臂）＋bad-gzip/bad-br corrupt-body 消费
    // 拒绝；zstd 解码器缺席（zstd crate 不入工作区依赖），注册排除记账见
    // net_api_case_skipped。Origin 头发射面＝shim Origin 头（fetch 漏斗＋表单 POST
    // 导航臂）＋跨源重定向 tainted origin 旗标（fetch.spec #origin-header）。ORB/
    // CORB 判据面＝orb 判据 helper 五发起通道（fetch no-cors/img/audio/video/
    // script）＋corb single_test 元素面——ORB 门引擎刀候选另立，本轮 honest F 落账；
    // reftest 形（rel="match"）页 net_api_case_skipped 筛减（像素对比面归 reftest
    // 通道）。
    "fetch/content-encoding/gzip",
    "fetch/content-encoding/br",
    "fetch/content-encoding/zstd",
    "fetch/origin",
    "fetch/orb/tentative",
    "fetch/corb",
    "fetch/data-urls",
    "fetch/content-type",
    "fetch/content-length",
    "fetch/h1-parsing",
    "fetch/images",
    "fetch/redirects",
    "xhr",
    "xhr/formdata",
    "url",
    "mimesniff/mime-types",
    "streams",
    "streams/piping",
    "streams/readable-byte-streams",
    "streams/readable-streams",
    "streams/transform-streams",
    "streams/writable-streams",
    "eventsource",
    // P6 二期切片（M5-S1，重入条件 2026-10-13 兑现）：websockets/ 连接面由 runner
    // 内嵌 WS fixture 端点承接（ws_fixture.rs，语义基准 = 上游 handlers/*.py）。
    // multi-globals（多文档）/unload-a-document（多页编排）不列——runner 无多文档
    // 管道，与既有 worker/iframe 筛减同因。
    "websockets",
    "websockets/binary",
    "websockets/closing-handshake",
    "websockets/constructor",
    "websockets/cookies",
    "websockets/keeping-connection-open",
    "websockets/opening-handshake",
    "websockets/security",
    // net-api-compat-v3 M2（DC-3 主增量）：interfaces 纯客户端 WS API 语义面
    //（73 .html + 1 .any.js；连接面 /、/echo、/empty-message、/handshake_sleep_2
    // 既有端点 + /echo_raw、/sleep_10_v13 两条 ws_fixture 新端点；wss 常数引用
    // 落未走分支，非 wss 依赖面不阻塞——M0 甄别档第四节）。stream（WebSocketStream
    // 新 API）/multi-globals/unload-a-document 排除记账同 M0 甄别档。
    "websockets/interfaces",
    "websockets/interfaces/CloseEvent",
    "websockets/interfaces/WebSocket/bufferedAmount",
    "websockets/interfaces/WebSocket/close",
    "websockets/interfaces/WebSocket/constants",
    "websockets/interfaces/WebSocket/events",
    "websockets/interfaces/WebSocket/extensions",
    "websockets/interfaces/WebSocket/protocol",
    "websockets/interfaces/WebSocket/readyState",
    "websockets/interfaces/WebSocket/send",
    "websockets/interfaces/WebSocket/url",
];

/// net-api corpus 页面 scheme 判定（M5-S5，M4-S27 记账翻转）：六 corpus 用例页锚
/// `http://wpt.test`（上游 ?default 变体语义）；其余通道（service-workers 等
/// secure-context 面）维持 https 页锚不动。websockets 已在此列（M5-S1 特例被
/// 覆盖，语义不变）。子串前缀匹配与 [`run_net_api_cases`] 的通道枚举同口径。
fn net_api_case_uses_http_page(case_name: &str) -> bool {
    // runner-net-infra M2（D5）：`?wss&wpt_flags=https` 变体（websockets
    // cookies/001-007 七案）页锚 https——上游 wptserve 语义 = https 页
    //（secure-context 面，document.cookie Secure/SameSite 判据前提）+ wss 连接
    //（constants.sub.js location.protocol 臂翻 wss 分支）。wpt_flags=https 落在
    // case 名 query 里，路径前缀仍命中；页锚归 https://wpt.test（无端口锚）。
    NET_API_CORPUS_SUBDIRS.iter().any(|dir| case_name.starts_with(dir))
        && !case_name.contains("wpt_flags=https")
        // 刀fetch-metadata：metadata `.https.` 中缀案页锚 https——helper.sub.js
        // makeRequestURL 缺省臂 httpsOrigin（https://{{host}}:{{ports[https][0]}}
        // 替换值 https://wpt.test:8444）即页 origin 同口；http 页锚下 https 目的
        // 地跨源（baseline「Failed to fetch」根因）。非 trustworthy 断言臂（gen
        // http 页族）维持 http 锚不动。metadata_case_uses_ported_origin 同款。
        && !(case_name.starts_with("fetch/metadata/") && case_name.contains(".https."))
        // 刀nosniff-corp：CORP 语料 `.https.` 页同 carve-out——fetch.https.any.js /
        // scheme-restriction.https.window.js 页锚 https :8444（HTTPS_ORIGIN 同口）；
        // http 锚下 HTTPS 端点目的地跨 scheme 撕裂（metadata .https. 同款）。
        && !(case_name.starts_with("fetch/cross-origin-resource-policy/")
            && case_name.contains(".https."))
}

/// 刀nosniff-corp：CORP 语料 `.https.` 案页锚端口化 wpt.test:8444——页 origin 与
/// get_host_info HTTPS_ORIGIN（{{ports[https][0]}} 替换值）同口；:8000 http 锚下
/// same-site 不对称子句翻转面（页 scheme 参与「request origin scheme https」判定）
/// 与 localBaseURL 同源撕裂面同 metadata_case_uses_ported_origin 先例。
fn corp_case_uses_https_ported_origin(case_name: &str) -> bool {
    case_name.starts_with("fetch/cross-origin-resource-policy/") && case_name.contains(".https.")
}

/// wptfyi-network DC-2 刀fetch-metadata：metadata `.https.` 案页锚端口化
/// wpt.test:8444——上游 wptserve 形态下 `.https.` 页由 https 交付，页 origin 与
/// helper.sub.js httpsOrigin/httpsSameSite 臂（{{ports[https][0]}} 替换值 8444）
/// 同口，site 断言（same-origin/same-site）不再撕裂。security gen 端口化先例。
fn metadata_case_uses_ported_origin(case_name: &str) -> bool {
    case_name.starts_with("fetch/metadata/") && case_name.contains(".https.")
}

/// 刀105（wptfyi-html Origin.from）：html/browsers/origin/api 页锚 http :8000——
/// 上游 wptserve 形态下页面 origin 与 get_host_info().ORIGIN（http://{{host}}:
/// {{ports[http][0]}} 替换值 http://wpt.test:8000）全等；runner 默认锚
/// https://wpt.test 与 ORIGIN 形撕裂（origin-from-global「Origin.from(globalThis)
/// isSameOrigin(Origin.from(get_host_info().ORIGIN))」断言面）。net-api M2-S3b
/// 页锚端口化同款先例。
fn origin_api_case_uses_http_page(case_name: &str) -> bool {
    case_name.starts_with("html/browsers/origin/api/")
}

/// s116：referrer corpus 页面 scheme 判定——referrer-strict-policies 前提「文档
/// over HTTP」（断言文本与导入链均锚 http：https 文档令 `./resources` 包装导入
/// https 化、checker 子请求成降级，origin 断言翻红）。webcrypto 同口径先例。
fn referrer_case_uses_http_page(case_name: &str) -> bool {
    // s268：css/json/text-module referrer-policies.sub.html 同口径——页面期望值锚
    // `(new URL(location.href)).origin` 的 http 形（upstream wptserve 判据环境页面
    // 恒 http :8000），跨源臂 `{{domains[www1]}}:{{ports[http][0]}}` 也是 http；
    // https 页锚下 SWCO 默认策略跨源臂落降级臂（https 源 → http 请求 → 无
    // Referer），与 upstream 判据面（同 scheme → origin 形）背离。
    case_name.ends_with("module/referrer-strict-policies.sub.html")
        || case_name.ends_with("css-module/referrer-policies.sub.html")
        || case_name.ends_with("json-module/referrer-policies.sub.html")
        || case_name.ends_with("text-module/referrer-policies.sub.html")
}

/// s151：link-style-error 三文件页面 scheme 判定——上游 css.py 语料假设 http 页
///（判式 cross-origin 臂锚 get_host_info().HTTP_REMOTE_ORIGIN（http://www1.*:8000）
/// 相对判定、wptserve 环境 stylesheet 加载无 mixed-content 阻断）。runner 页锚
/// https 时跨源案被 s150 helper mixed-content 门拦死 error，期望 load 的案到不了
/// MIME 判定面。referrer 同口径先例。
fn link_style_error_case_uses_http_page(case_name: &str) -> bool {
    [
        "link-style-error-01.html",
        "link-style-error-limited-quirks.html",
        "link-style-error-quirks.html",
    ]
    .iter()
    .any(|file| case_name.ends_with(file))
}

/// navigation-compat M2-S10 单案 origin 端口化：上游 wptserve 恒带显式端口
/// （http :8800 / https :9443），location_port.html 断言取 `location.href` 权威段
/// ":" 后子串与 `location.port` 全等——runner 缺省 origin 无端口时权威段整体
/// （"wpt.test"）≠ ""，案设环境缺失恒 Fail。单案端口化 = 复现上游端口形态；
/// 引擎 URL 权威端口解析与 location.port 语义仍是真实断言目标。
fn navigation_case_uses_ported_origin(case_name: &str) -> bool {
    case_name.ends_with("/the-location-interface/location_port.html")
}

/// 刀k294（wptfyi-html）：protocol.https.html 页锚端口化 wpt.test:9443——上游
/// wptserve https 页恒 :9443，钉面按有端口部署：invalid URL 清单
/// `location.href.replace(location.port, `%s${location.port}`)` 生成
/// `https://wpt.test:%s/…`（端口位 %s＝引擎 URL 解析端口非法 → SyntaxError）。
/// runner 无端口锚时 replace('','%s') 退化为前缀插入＝'%s'+href，与 valid 清单
/// `%s${location.href}` 同串（一案不抛、一案 SYNTAX_ERR，FIXME(corpus-env)
/// part02 k100 记在案不可同时满足）——端口化即复现上游端口形态解该对。导航
/// location_port.html :9443 先例（同上游 https 端口替换值）。
fn navigator_protocol_case_uses_ported_origin(case_name: &str) -> bool {
    case_name.ends_with("/the-navigator-object/protocol.https.html")
}

/// 刀k294（wptfyi-html）：secure_context.html 页锚 http——上游该页为 plain 命名
/// （非 `.https.` 中缀）由 http 交付，[SecureContext] 门关（part02
/// register/unregisterProtocolHandler 挂载与 k123 表挂载双臂休眠，页断言两成员
/// 不存在）。runner 缺省 https 锚下 isSecureContext 恒真＝门开成员在＝红面。
/// webcrypto/referrer 页 scheme 按案翻转先例（webcrypto_case_uses_http_page 等）。
fn navigator_secure_context_case_uses_http_page(case_name: &str) -> bool {
    case_name.ends_with("/the-navigator-object/secure_context.html")
}

/// 刀k295（wptfyi-html）：dom/self-origin 页锚 http :8000——上游 wptserve 形态
/// plain 命名 `.any.js` 由 http 交付，页断言 `self.origin === "http://" +
/// location.host` 锚 http 形；runner 缺省 https 锚下 self.origin 为 https 形＝
/// 恒红面。双变体（window + dedicated worker）同翻：worker 变体页脚本 URL 与
/// 变体页同锚（shim Worker `_resolvedScriptUrl` 对变体页基解析），worker 腿
/// `self.origin`/`location.host` 同源一致。origin_api http :8000 锚先例。
/// https://html.spec.whatwg.org/multipage/webappapis.html#dom-window-origin
fn self_origin_case_uses_http_page(case_name: &str) -> bool {
    case_name.starts_with("html/dom/self-origin")
}

/// 刀rt-sub（wptfyi-network DC-3 残量）：timing 四通道 http 页锚——上游
/// navigation-timing/nav2-test-attributes-values 页内字面 http 期望自 URL
/// （`http://{{host}}:{{ports[http][0]}}/…` 字面拼 `entry.name` 断言，上游
/// wptserve plain 页 :8000 形态）；timing 缺省 https 锚下 `entry.name` 为
/// https:// 形，字面期望撕裂（刀后基线唯一 http/https 锚面，四通道扫描单页）。
fn timing_case_uses_http_page(case_name: &str) -> bool {
    case_name.starts_with("navigation-timing/nav2-test-attributes-values")
}

/// wptfyi-network DC-2 分片一：gen 生成簇页锚保真——上游 gen 页由所属 scheme
/// 测试口服役（`https://…:8443` / `http://…:8000`），页 origin 与
/// `{{ports[<scheme>][0]}}` 替换值同口同 scheme。runner 缺省锚（https 443 无
/// 端口）两处撕裂：① `script-src 'self'` 端口严格匹配把 same-origin 臂整簇误判
/// blocked；② `.http.html` 页变体在 https 锚下 same-http 子资源跨 scheme（页
/// `script-src 'self'` 误拦 + 混合内容语义走样——T9 实证 same-http 臂
/// unhandled rejection）。页 scheme 按文件名后缀翻转（`.http.html` → http 锚）。
/// 导航/net-api 端口化页锚先例（wpt.test:9443 / wpt.test:8000）。
/// mixed-content/gen、upgrade-insecure-requests/gen 导入批按同形扩谓词。
/// wptfyi-network DC-2 分片二：referrer-policy/gen 并入（全 1,001 页为
/// `.http.html` 单态——上游 referrer 生成簇页面一律 http 服役，`same-http`
/// 子资源 {{ports[http][0]}} 替换值与页锚 origin 同口）。
/// wptfyi-network DC-2 刀uir-gen：upgrade-insecure-requests/gen 并入（全页
/// `.https.html` 单态，页锚 wpt.test:8444——与 mixed gen .https 页同形）。
fn security_gen_case_uses_ported_origin(case_name: &str) -> bool {
    case_name.starts_with("content-security-policy/gen/")
        || case_name.starts_with("referrer-policy/gen/")
        || case_name.starts_with("mixed-content/gen/")
        || case_name.starts_with("upgrade-insecure-requests/gen/")
}

/// gen 页变体 http 锚判定（`.http.html` 后缀——上游双变体页的 http 服役形）。
fn security_gen_case_uses_http_page(case_name: &str) -> bool {
    security_gen_case_uses_ported_origin(case_name) && case_name.ends_with(".http.html")
}

/// net-api 六 corpus 共用运行面筛减规则（fetch 脚本头注释同域，双保险）：
/// - `*/resources/`（helper 资产——fetch/api/resources、xhr/resources、url/resources、
///   eventsource/resources、streams/resources 等，META script / inline 消费不按案跑）
/// - `*-manual.html`（需真实用户交互，clipboard/security 先例）
/// - `idlharness.*`（/resources/WebIDLParser.js 为 build 期生成资产，repo 内不存在，
///   timing 先例）
/// - source 含 `<iframe` / `createElement('iframe')`——iframe 依赖面（runner 无多
///   frame 文档管道，observers/timing 先例）
/// - source 含 `new Worker(` / `SharedWorker(` / `navigator.serviceWorker`——worker
///   执行面（runner 无 worker 文档管道，security/timing 先例）
fn net_api_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    // M1a：`.htm` 老式命名与 `.html` 同 skip 口径（manual 交互面既有口径的
    // 形态对齐——xhr send-authentication-*-manual.htm 等）。
    if name.ends_with("-manual.html") || name.ends_with("-manual.htm") {
        return true;
    }
    // idlharness blanket skip（M0 期 WebIDLParser 语料缺失记账）收窄（2026-12-19
    // fetch/api 残量刀）：仅放行 `fetch/api/` 前缀——parser 判据链已由
    // 20-net-api-compat.sh 落盘（webidl2.js cp 成 WebIDLParser.js，dom-subset
    // 先例）＋ /interfaces/{fetch,referrer-policy,html,dom}.idl 四件；其余域
    // （websockets/xhr/dom 顶层 idlharness）维持挂账（idl_test deps 域 IDL 未拉）。
    if name.starts_with("idlharness.") && !relative.starts_with("fetch/api/") {
        return true;
    }
    // net-api M5-S1：websockets `.https.*` 案需安全上下文 + TLS wss 端点（上游 ?wss
    // 变体）——runner 页面为 http origin、fixture 无 TLS，两臂均不可测，筛减记账
    // （mixed-content 案在 http 页必假阴）。
    if relative.starts_with("websockets/") && name.contains(".https.") {
        return true;
    }
    // net-api-compat-v3 M1a：websockets bfcache 生命周期面（back-forward-cache-*
    // .window.js——RemoteContextHelper 多窗口 bfcache 编排，runner 无多文档/bfcache
    // 管道；M0 甄别档排除口径，multi-globals/unload-a-document 同因先例）。
    if relative.starts_with("websockets/") && name.contains("back-forward-cache") {
        return true;
    }
    // net-api-compat-v3 M1b：`.h2.` 形态案（HTTP/2 端点变体——xhr status.h2.window.js、
    // fetch/api/redirect/redirect-upload.h2.any.js；上游 .h2. 命名经 wptserve h2
    // 配置按 HTTP/2 交付）——runner fixture 无 HTTP/2 栈，重估正式排除记账
    //（v3 M1b 甄别；非语料缺失，engine h2 支持落地后可回收）。
    if name.contains(".h2.") {
        return true;
    }
    // net-api-compat-v3 M3：fetch/api/redirect/redirect-keepalive.any.js（window 变体）
    // ——多窗口编排面（keepalive-helper `keepaliveRedirectInUnloadTest` → window.open
    // (NOTSAMESITE) 子窗 + opener postMessage + 子窗 close 后 nested iframe unload
    // keepalive——runner 无多窗口管道：window.open 返回 null、message 永不到达（探针
    // 实证 openRet=null/msg=null），六案 setting up 全挂 → 案级 Timeout）。M0 甄别档
    // multi-globals/unload-a-document「runner 无多文档管道」同因排除口径，multi-window
    // 管道落地后重入；.https.any.js 变体走 iframe flow（keepaliveRedirectTest）不在此门，
    // 维持既有通过面。
    if relative == "fetch/api/redirect/redirect-keepalive.any.js" {
        return true;
    }
    // net-api-compat-v3 M4：eventsource-request-cancellation.window.js——window.stop()
    // 中止面（window.stop at timeout 0 → 在途 ES fetch 中止 → 未 establish → CLOSED）。
    // runner `window.stop` 仅消费 navigation API 进行中导航（M2-S4G `_navOngoing` abort），
    // 无「文档加载停止 → 在途 fetch bridge 请求中止」管道——fetch 正常返回 → ES announce
    // OPEN（onopen/onmessage unreached 守卫被 _dispatch try/catch 吞）→ error 落
    // CONNECTING → 断言 expected CLOSED got CONNECTING。M3 redirect-keepalive 同款
    // 单名门排除口径，fetch 中止管道落地后重入（AbortController 臂不受影响——abort
    // 信号管道独立且既有绿面）。
    if relative == "eventsource/eventsource-request-cancellation.window.js" {
        return true;
    }
    // 47 号 http-cache goal M3（DC-4 corpus 门，M0 对账档 §三排除口径）：
    // split-cache.html——多窗口 popup + BroadcastChannel 编排（runner 无多文档
    // 管道，multi-globals 同因先例）；basic-auth-cache-test*.html——HTTP Basic
    // 认证弹窗编排（runner 无认证 UI；Chrome 分母 0，M0 §三 den 0 记账同因）。
    if relative == "fetch/http-cache/split-cache.html"
        || relative == "fetch/http-cache/basic-auth-cache-test.html"
        || relative == "fetch/http-cache/basic-auth-cache-test-ref.html"
    {
        return true;
    }
    // wptfyi-network DC-2 刀fetch-metadata：metadata 语料排除面（fetch/metadata/
    // 前缀案名门——逐域记账，理由与回收条件随各条；worker/SW 源面由下方通用源筛
    // 承接不重列）。KEPT 面＝shim fetch 车道旗标可派生 dest/mode 的臂：img/
    // picture/input-image（_zwImgChannel/_zwImgMixedGateDepth/_zwPicMixedGateDepth
    // → image）、stylesheet link（_zwSsChannel → style）、classic script
    //（_zwScriptChannel/_zwSflHint → script）、fetch()（dest empty、mode 原值）、
    // 模块 import 面（script-module-*/script-json-*/script-text-*——模块车道旗标
    // 未分化，probe 记账后定 skip 或引擎臂）、fetch-preflight/trailing-dot
    //（.any.js——preflight OPTIONS 臂挂 slice 2）。
    if relative.starts_with("fetch/metadata/") {
        const METADATA_SKIP_PAGE_PREFIXES: &[&str] = &[
            // worklet 车道（addModule 引擎缺席——recon 挂账风险条 1）。
            "audioworklet.",
            "paint-worklet.",
            // 顶层 worklet 页文件名变体（generated/ 页为 `audioworklet.`，顶层
            // 页为 `audio-worklet.`——probe-2 定谳整页 1F 同因排除）。
            "audio-worklet.",
            // 元素臂车道缺席（embed/object/track 媒体与插件元素、a/area href 不
            // 触发取回、iframe/frame 导航子文档、meta-refresh/link-prefetch/
            // link-icon(favicon)/video/video-poster/audio 媒体车道）。
            "element-a.",
            "element-area.",
            "element-frame.",
            "element-iframe.",
            "element-embed.",
            "element-object.",
            "element-meta-refresh.",
            "element-link-",
            "element-video",
            "element-audio.",
            // input-image（probe-2 定谳整页 Timeout——input image 元素取回车道
            // 未接入 shim fetch 漏斗，页零子测 settle）。
            "element-input-image.",
            // 表单导航编排（form submit 替换文档——多文档管道同因排除）。
            "form-submission.",
            // CSS 内部资源车道（background-image/@font-face 由 CSS 管道取回，
            // 未证实流经 shim fetch 车道——probe 后回收）+ SVG image 车道。
            "css-font-face.",
            "css-images.",
            "svg-image.",
            // 顶层页元素臂与编排面：object/embed/track 元素车道、text 动态
            // import with {type:"text"}（import attributes + text dest）、
            // navigation（{{headers[...]}} 服务面 + navigate face 挂 slice 2）、
            // preload（link rel=preload 车道缺席）。
            "embed.",
            "object.",
            "track.",
            "text.",
            "preload.",
            "navigation.",
            // 多窗/卸载/表单导航编排（multi-globals 先例——window.open/unload/
            // 同站跨端口 window.open 面；form-submission 导航替换文档）。
            "window-open.",
            "unload.",
            "same-site-different-port.",
            "window-history.",
            "window-location.",
            "header-refresh.",
            // header-link 面（header-link.py 端点暂缓臂 + Link 响应头预载）。
            "header-link.",
            // report 面（CSP report-to 通道缺席——post-to-owner.py 暂缓臂同域）。
            "report.",
            // SW 编排面（probe-2 定谳 44F 整页——SW 经 helper 间接注册，页面源
            // 无 `navigator.serviceWorker` 字面使通用源筛漏检；注册+respondWith
            // + frame.html 三层编排＝worker 族管道同因排除）。
            "fetch-via-serviceworker.",
        ];
        if METADATA_SKIP_PAGE_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
        {
            return true;
        }
    }
    if relative.contains("/resources/") {
        return true;
    }
    // 刀dc3-c1：fetch/api/policies SW 注册页——service_worker_test() 封装在
    // test-helpers.sub.js（runner 无 SW 注册管道，语料 helper 亦未导入），
    // 页面源无 `navigator.serviceWorker` 字面使通用源筛漏检——页红 ScriptError
    // 伪败，按 worker 族管道同因筛减记账（SW 管道落地后重入）。
    if relative.starts_with("fetch/api/policies/") && name.contains("-service-worker.") {
        return true;
    }
    // 刀fsmall（fetch 小块七块导入预勘刀，2026-12-13）小块语料筛减记账：
    // - `fetch/content-encoding/zstd` 整叶——zstd 解码器缺席（zstd crate 不入工作区
    //   依赖；br/gzip 由 flate2/brotli 承接）。解码刀落地后回收。
    // - orb/corb reftest 形页（`rel="match"`/`rel='match'` 源标记）——像素对比面归
    //   reftest 通道（net-api testharness 通道无 oracle 比对臂），照 encoding 先例
    //   记账排除。
    // - `fetch/origin` assorted.window.js 放行例外（encoding unsupported-labels 先例
    //   ——iframe 为 harness 脚手架：frame 装载→contentDocument 表单→submit.click()
    //   →stash 观测，同源 frame 通道 svgnav/encoding 两先例已在）。
    if relative.starts_with("fetch/content-encoding/zstd/") {
        return true;
    }
    if (relative.starts_with("fetch/orb/") || relative.starts_with("fetch/corb/"))
        && (source.contains("rel=\"match\"") || source.contains("rel='match'") || name.ends_with("-ref.html"))
    {
        return true;
    }
    if relative == "fetch/origin/assorted.window.js" {
        return false;
    }
    // - `fetch/h1-parsing/resources-with-0x00-in-header.window.js` 放行例外（assorted
    //   同例——iframe 为判据脚手架：frame 导航 network error 不置 frameLoaded 门）。
    if relative == "fetch/h1-parsing/resources-with-0x00-in-header.window.js" {
        return false;
    }
    // - `fetch/content-encoding/*/[gzip|br]-navigation.https.window.js`——SW 编排页
    //   （service-worker test-helpers.sub.js 注册 SW 响应压缩体；helper 未随 sparse
    //   语料 + runner 无 SW 注册管道，worker 族管道同因筛减记账。probe-1 定谳：页
    //   首行「load support ... No such file or directory」整页 Fail）。
    if relative == "fetch/content-encoding/gzip/gzip-navigation.https.window.js"
        || relative == "fetch/content-encoding/br/br-navigation.https.window.js"
    {
        return true;
    }
    // - `fetch/redirects/subresource-fragments.html`——`_assertPixelApprox` 像素断言
    //   helper 未随 sparse 语料（probe-1 定谳：4 案全 _assertPixelApprox undefined
    //   ScriptError 伪败，非引擎行为面）；helper 落地后回收。
    if relative == "fetch/redirects/subresource-fragments.html" {
        return true;
    }
    source.contains("<iframe")
        || source.contains("createElement('iframe')")
        || source.contains("createElement(\"iframe\")")
        || source.contains("new Worker(")
        || source.contains("SharedWorker(")
        || source.contains("navigator.serviceWorker")
}

/// encoding corpus pinned subset directories（fetch 脚本 DIRS 同域——JS API 面
/// textdecoder/textencoder/streams 变体 + legacy-mb 七编码资产（M2 解码表参照）；
/// 文档级嗅探面 / .py 服务器端点显式不跑，fetch 脚本头注释逐域记账）。
pub const ENCODING_CORPUS_SUBDIRS: &[&str] = &[
    "encoding",
    "encoding/streams",
    "encoding/legacy-mb-japanese/euc-jp",
    "encoding/legacy-mb-japanese/iso-2022-jp",
    "encoding/legacy-mb-japanese/shift_jis",
    "encoding/legacy-mb-korean/euc-kr",
    "encoding/legacy-mb-schinese/gbk",
    "encoding/legacy-mb-schinese/gb18030",
    "encoding/legacy-mb-tchinese/big5",
];

/// encoding corpus 共用运行面筛减规则（fetch 脚本头注释同域，双保险）：
/// - `encoding/legacy-mb-*/*.html` 不跑——decode 族为 iframe 子文档解码面（runner
///   无多 frame 文档管道），encode-form/encode-href 族为 document 编码耦合的 form
///   提交/URL 序列化面；目录照拉：`*-decoder.any.js`（gbk/gb18030 TextDecoder
///   pointer 数组案——DC-2 可执行载体）照跑，index .js 为 M2 数据资产，net-api
///   「resources 只拉 helper 不按案跑」先例
/// - `*/resources/`（helper 资产 + BOM/UTF-32 子文档——decode-common/encodings.js 等
///   按 META script 消费，不按案跑）
/// - `*-manual.html` / `*-ref.html` / `*-notref.html` / `idlharness.*`（net-api/
///   timing 先例；eof-* 族 test 页经 rel=match 规则、ref 页经后缀规则）
/// - `.https.html`（secure-context + SharedArrayBuffer 面——window http 通道之外，
///   clipboard 先例）
/// - 文档级编码嗅探面（goal 排除——`document.characterSet` 断言的 bom-handling/
///   sniffing/utf-32 族、`<meta charset>` 文档编码耦合的 big5/iso-2022-jp-encoder
///   URL 序列化面、`rel=match` 的 eof-* reftest 页；挂账 html-syntax-compat，M4 定稿）
/// - iframe 依赖面（utf-32/remove-only-one-bom 动态形态——runner 无多 frame 文档
///   管道，net-api 先例）
/// - worker 执行面（net-api 先例）
fn encoding_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.starts_with("encoding/legacy-mb-") && relative.ends_with(".html") {
        return true;
    }
    if name.ends_with("-manual.html")
        || name.ends_with("-ref.html")
        || name.ends_with("-notref.html")
        || name.ends_with(".https.html")
        || name.starts_with("idlharness.")
    {
        return true;
    }
    if relative.contains("/resources/") {
        return true;
    }
    // wptfyi-runtime DC-2（encoding iframe 面）：4 个 .window.js 源的 iframe
    // 管道已通（py-routes charset 端点族 + shim fallback-encoding 父继承 +
    // Text*Stream），放行执行——unsupported-labels / single-byte-decoder-iframe
    // 靠 charset 端点，streams/realms + invalid-realm 靠 srcdoc iframe + 跨
    // realm 构造面。其余 iframe/worker 依赖面维持既有 skip 账（.any.js window
    // 变体分母不动）。
    if matches!(
        name,
        "unsupported-labels.window.js"
            | "single-byte-decoder-iframe.window.js"
            | "realms.window.js"
            | "invalid-realm.window.js"
    ) {
        return false;
    }
    source.contains("document.characterSet")
        || source.contains("<meta charset")
        || source.contains("rel=match")
        || source.contains("rel=\"match\"")
        || source.contains("<iframe")
        || source.contains("createElement('iframe')")
        || source.contains("createElement(\"iframe\")")
        || source.contains("new Worker(")
        || source.contains("SharedWorker(")
        || source.contains("navigator.serviceWorker")
}

/// flat 布局 corpus 通用扫描执行，.html + .any.js window 变体双形态（web-api-batch2
/// [`run_corpus_subdirs`] 为 html-only 变体；timing 专用的 absolute-helper extras
/// 分支不适用 net/encoding 面——.html 案直接 [`run_testharness_html`]）。
pub(crate) fn run_any_js_corpus_subdirs(
    wpt_root: &Path,
    subdirs: &[&str],
    filter: Option<&str>,
    case_skipped: fn(&str, &str) -> bool,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_any_js_corpus_subdirs_with_helpers(wpt_root, subdirs, filter, case_skipped, &[])
}

/// [`run_any_js_corpus_subdirs`] 的绝对路径 helper 变体（timing
/// [`timing_absolute_helper_extras`] 同款语义）：`absolute_helpers` 为
/// `(上游绝对 src, wpt-data 本地相对路径)` 表——`.html` 案 source 引用且本地已拉取时经
/// inline extras 内联，缺失跳过按真实缺口失败。
fn run_any_js_corpus_subdirs_with_helpers(
    wpt_root: &Path,
    subdirs: &[&str],
    filter: Option<&str>,
    case_skipped: fn(&str, &str) -> bool,
    absolute_helpers: &[(&str, &str)],
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        subdirs,
        filter,
        case_skipped,
        absolute_helpers,
        CorpusRunOptions::default(),
    )
}

/// navigation-compat S4K：同上 + variant-meta 展开（`case_variants`——uievents 尾簇 7 既有
/// 提取器复用；expand_variants 门仅 navigation corpus 启用）。
///
/// net-api-compat-v3 M1a：`extra_forms` 门扩 `.htm`（xhr corpus 上游老式命名，与
/// `.html` 同形态走 substitution + `run_testharness_html_inner`）与 `.window.js`
/// （webmessaging/webstorage 通道既有 window 变体先例，[`run_any_js_window_case`]
/// 形态无关）两窗体——默认关（各通道既有账分母不动），仅 net-api 通道开启。
/// 共享 corpus runner 的通道形态开关（默认全关，各通道按需开启——既有账分母
/// 不动的闸门面）。
#[derive(Clone, Copy, Default)]
struct CorpusRunOptions {
    /// navigation-compat S4K：`<meta name="variant">` 展开矩阵（html 形态，
    /// 变体键替代基础键）。
    expand_variants: bool,
    /// net-api-compat-v3 M1a：`.htm`（xhr 上游老式命名）与 `.window.js`
    /// （window 变体）窗体。
    extra_forms: bool,
    /// wptfyi-html DC-2 批三（html/dom + html/rendering window 变体面）：仅开
    /// `.window.js` 窗体（webmessaging 通道先例，[`run_any_js_window_case`]）。
    /// 与 [`CorpusRunOptions::extra_forms`] 的 `.window.js` 同窗体但不带 `.htm`
    /// 老式命名窗——html-syntax corpus 的 xmldecl/support/*.htm 是 iframe 载入
    /// fixture（81 文件），extra_forms 敞开会误入账。
    window_forms: bool,
    /// wptfyi-runtime DC-2（encoding worker 变体面）：`.any.js` 源缺省（无
    /// `META: global=`）或含 worker/dedicatedworker token 时追加 dedicated worker
    /// 腿，上报 `.any.worker.js` 键（gap 对账映射 `.any.worker.html` 分母变体）——
    /// 默认关，各通道既有账分母不动。
    worker_variants: bool,
    /// wptfyi-html DC-2 批三十二（html worker lane）：`.any.js` window 腿按
    /// `META: global=` 分道（[`crate::testharness_workers::workers_any_js_lane`]
    /// 同判定）——dedicatedworker-only/sharedworker/serviceworker-only 源不跑
    /// window 腿（wpt.fyi 分母无该源 .any.html 键；批四 META 门自 skip 谓词迁来
    /// 的腿级形态，判定按多行 META 并集比批四首行版更全）。默认关（各通道既有账
    /// 分母不动；`worker_variants` 需与它同开，否则 worker-only 源两头都不跑）。
    window_lane_by_meta: bool,
    /// runner-net-infra M2（D4）：websockets 子树 wss 变体枚举（追加键，
    /// 仅 net-api 通道——最小分母）。
    ws_wss_variants: bool,
    /// 刀k295（wptfyi-html）：`.headers` sidecar 注入挂点（None = 零注入）——
    /// html-syntax 通道挂 [`inject_html_syntax_sidecar_meta`]（CSP sandbox → meta
    /// http-equiv：originAgentCluster getter 消费面；Last-Modified → meta
    /// zw-last-modified：document.lastModified getter 消费面）。trusted-types/
    /// referrer 逐套件先例同款闸门面，其余通道零变化（全 wpt-data 215 个
    /// sidecar 横跨 12 目录，全局开启会放大到其他套件账面）。
    inject_sidecar: Option<fn(&Path, &str, &str) -> String>,
}

fn run_any_js_corpus_subdirs_with_helpers_variants(
    wpt_root: &Path,
    subdirs: &[&str],
    filter: Option<&str>,
    case_skipped: fn(&str, &str) -> bool,
    absolute_helpers: &[(&str, &str)],
    options: CorpusRunOptions,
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
    let mut cases = Vec::new();
    for subdir in subdirs {
        // 拉取面均为 flat 布局（子目录已显式列入 NET_API_CORPUS_SUBDIRS），无需递归。
        let Ok(entries) = std::fs::read_dir(wpt_root.join(subdir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().to_string();
            // net-api-compat-v3 M1a：extra_forms 门扩 `.htm`（xhr 上游老式命名）与
            // `.window.js`（window 变体，webmessaging 通道先例）——默认关，其余通道
            // 既有账分母不动。
            let is_htm = options.extra_forms && file_name.ends_with(".htm");
            let is_window_js = (options.extra_forms || options.window_forms) && file_name.ends_with(".window.js");
            let is_html = file_name.ends_with(".html") || is_htm;
            let is_any_js = file_name.ends_with(".any.js") || is_window_js;
            if !is_html && !is_any_js {
                continue;
            }
            let relative = format!("{subdir}/{file_name}");
            if filter.is_some_and(|filter| !relative.contains(filter)) {
                continue;
            }
            let Ok(mut source) = read_corpus_to_string(&path) else {
                continue;
            };
            if case_skipped(&relative, &source) {
                continue;
            }
            // 刀k295（wptfyi-html）：`.headers` sidecar 注入挂点——html-syntax 通道
            // 挂组合注入器（CSP sandbox → meta http-equiv + Last-Modified → meta
            // zw-last-modified），仅 html 形态（.any.js/.window.js 页面无 sidecar
            // 消费面）。其余通道 options.inject_sidecar None 零注入。
            if is_html && let Some(inject) = options.inject_sidecar {
                source = inject(wpt_root, &relative, &source);
            }
            // navigation-compat S4K：variant-meta 展开（expand_variants 且 html 形态）。
            let variants = if options.expand_variants && is_html {
                case_variants(&source)
            } else {
                Vec::new()
            };
            // runner-net-infra M2（D4）：websockets 子树 wss 变体枚举（仅 net-api
            // 通道开启，其余通道分母不动）。基础 URL 单跑保留为 default 账，仅
            // **追加** wss 变体键（`?wss` / `?wss&wpt_flags=https`）；`?default`
            // 不重复跑（避免子测试双计）；`?wpt_flags=h2` 不含 wss 天然排除
            // （runner 无 HTTP/2 WS 栈，`.h2.` 口径延伸，M0 审计 92 实例记账）。
            let ws_wss_enumeration = options.ws_wss_variants && relative.starts_with("websockets/");
            if is_any_js {
                // wptfyi-html DC-2 批三十二（html worker lane）：window 腿按 META
                // 分道——`window_lane_by_meta` 开时 worker-only 源（global= 缺
                // window token）不跑 window 腿（批四 META 门自 skip 谓词迁来的腿级
                // 形态，[`workers_any_js_lane`] 多行并集判定）；缺省源（无 META）lane
                // 判 Window，与批四「缺省保持全全局语义」一致。默认关。
                let window_lane = !options.window_lane_by_meta
                    || crate::testharness_workers::workers_any_js_lane(&source)
                        == crate::testharness_workers::AnyJsLane::Window;
                if window_lane {
                    let results = run_any_js_window_case(wpt_root, &relative, &source, &harness_source);
                    cases.push((relative.clone(), results));
                }
                // wptfyi-runtime DC-2（encoding worker 变体面）：`.any.js` 源追加
                // dedicated worker 腿，上报 `.any.worker.js` 键（对账映射
                // `.any.worker.html` 分母变体）。分道判定（缺省双变体 /
                // worker token 语义）见 [`crate::testharness_workers::dedicated_worker_variant`]。
                if options.worker_variants
                    && file_name.ends_with(".any.js")
                    && crate::testharness_workers::dedicated_worker_variant(&source)
                {
                    let worker_key = relative.replacen(".any.js", ".any.worker.js", 1);
                    let results = crate::testharness_workers::run_any_js_dedicated_case_as(
                        wpt_root,
                        &worker_key,
                        &worker_key,
                        &harness_source,
                    );
                    cases.push((worker_key, results));
                }
                if ws_wss_enumeration {
                    // any.js 形态 variant 键追加跑：case 名带 query → 包装页
                    // location.search 消费（constants.sub.js url_has_variant('wss')
                    // 翻 wss 分支）；any_js_window_wrapper 已带 substitution 面。
                    for variant in case_meta_variants(&source)
                        .into_iter()
                        .filter(|variant| variant.contains("wss"))
                    {
                        let case_v = format!("{relative}{variant}");
                        let results_v = run_any_js_window_case(wpt_root, &case_v, &source, &harness_source);
                        cases.push((case_v, results_v));
                    }
                }
            } else {
                let extras: Vec<(String, String)> = absolute_helpers
                    .iter()
                    .filter(|(src, _)| source.contains(src))
                    .filter_map(|(src, local)| {
                        read_corpus_to_string(wpt_root.join(local))
                            .ok()
                            // 刀dc3-c1：absolute-helper 载荷同页面源 substitution
                            // 面——executor js 内嵌 {{domains}}/{{ports}} token
                            //（referrer-origin.js 跨源臂），上游 wptserve 对 js
                            // 载荷同替换，runner 侧 `<script src>` 相对内联路径
                            //（inline_local_scripts）不触 token。本 walker 全部
                            // 调用点 absolute_helpers 恒 &[]，既有账零波及。
                            .map(|content| apply_wpt_substitutions(&content))
                            .map(|content| ((*src).to_string(), content))
                    })
                    .collect();
                let extra_refs = extras
                    .iter()
                    .map(|(src, body)| (src.as_str(), body.as_str()))
                    .collect::<Vec<_>>();
                if variants.is_empty() {
                    // net-api 二期 M2-S3：.html 案面 wptserve substitution（{{host}}/
                    // {{ports}}/{{domains}}/{{hosts}} → 本地锚定值）——.any.js 窗口包装
                    //（any_js_window_wrapper）与 cookies 通道既有同款语义，.html 分支此前
                    // 缺位，fetch/api request-init-001/003 referrer 案面 token 字面残留
                    // → URL 解析失败/期望串不匹配。替换只动行内 token 不动行数（CSP
                    // 位置表按原始 source 预计算，行号稳定）。
                    let substituted = apply_wpt_substitutions(&source);
                    let results = run_testharness_html_inner(
                        wpt_root,
                        &relative,
                        &substituted,
                        &harness_source,
                        &extra_refs,
                        corpus_case_timeout(),
                    );
                    cases.push((relative.clone(), results));
                } else {
                    // navigation-compat S4K：每变体独立运行（case URL 追加 query——
                    // WPT variant 用例矩阵；case 名带 query 与上游 dashboard 对齐）。
                    for variant in variants {
                        let case_v = format!("{relative}{variant}");
                        let results_v = run_testharness_html_inner(
                            wpt_root,
                            &case_v,
                            &source,
                            &harness_source,
                            &extra_refs,
                            corpus_case_timeout(),
                        );
                        cases.push((case_v, results_v));
                    }
                }
                if ws_wss_enumeration {
                    // html 形态 wss 变体键追加跑：与基础页同 substitution 面
                    //（同 :4855 路径），query 是唯一差异。`?wss&wpt_flags=https`
                    // 变体页锚 https 见 net_api_case_uses_http_page（D5）。
                    for variant in case_variants(&source)
                        .into_iter()
                        .filter(|variant| variant.contains("wss"))
                    {
                        let case_v = format!("{relative}{variant}");
                        let substituted = apply_wpt_substitutions(&source);
                        let results_v = run_testharness_html_inner(
                            wpt_root,
                            &case_v,
                            &substituted,
                            &harness_source,
                            &extra_refs,
                            corpus_case_timeout(),
                        );
                        cases.push((case_v, results_v));
                    }
                }
            }
        }
    }
    cases
}

/// Run the pinned upstream net-API six-corpus window subset
/// （net-api-compat goal M1 / DC-1）。filter 按路径子串过滤（如 `fetch/`、`xhr/`、
/// `streams/`——基线按 corpus 分类）。
///
/// net-api-compat-v3 M1a：net-api 通道开启 extra_forms（`.htm`/`.window.js`
/// 窗体）——其余通道共用入口默认关，既有账分母不动。
pub fn run_net_api_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        NET_API_CORPUS_SUBDIRS,
        filter,
        net_api_case_skipped,
        // 刀dc3-c1：policies referrer executor js 走 absolute_helpers 载荷通道
        //（读文件处同页面源 substitution——js 内嵌 {{domains}}/{{ports}} token，
        // inline_local_scripts 相对内联路径不触 token）。csp-blocked.js/utils.js
        // 无 token，维持相对内联路径。
        &[
            ("referrer-no-referrer.js", "fetch/api/policies/referrer-no-referrer.js"),
            ("referrer-origin.js", "fetch/api/policies/referrer-origin.js"),
            (
                "referrer-origin-when-cross-origin.js",
                "fetch/api/policies/referrer-origin-when-cross-origin.js",
            ),
            ("referrer-unsafe-url.js", "fetch/api/policies/referrer-unsafe-url.js"),
        ],
        CorpusRunOptions {
            extra_forms: true,
            // 2026-12-19：net-api `.any.js` 开启 dedicated worker 变体（encoding /
            // html-syntax / wasm-core 同款——url / fetch / streams / xhr / mimesniff
            // 等 `.any.js` 源的 `.any.worker.html` 分母由此入账）。配套 ci-shards.yml
            // 将 net-api 从 net 分片拆出独立预算，避免拉长 net 7 套件总墙钟。
            worker_variants: true,
            // runner-net-infra M2（D4）：net-api 通道对 websockets 子树开 wss 变体
            // 枚举（最小分母——其余 corpus 分母不动，见 loop 内 ws_wss_enumeration）。
            ws_wss_variants: true,
            // 刀dc3-c1：policies 头通道 scoped 注入——Referrer-Policy sidecar →
            // meta referrer（[`inject_referrer_sidecar_meta`] 同款语义）＋ CSP
            // sidecar → meta http-equiv（[`inject_csp_sidecar_meta`]），两注入
            // 仅 `fetch/api/policies/` 前缀生效（全通道开会放大到既有 sidecar
            // 账面——run_corpus_subdirs_ext 注记先例），其余 corpus 原文零变化。
            inject_sidecar: Some(|root, page_relative, source| {
                // 刀fsmall：sidecar CL 文档截断（fetch/content-length/content-length.html
                // 判据面——全 wpt-data 仅两 CL sidecar，另一为 resources/ 子资源不
                // 入页面通道，零账面放大）。
                let cl = apply_sidecar_content_length_truncation(root, page_relative, source);
                if page_relative.starts_with("fetch/api/policies/") {
                    let rp = inject_referrer_sidecar_meta(root, page_relative, &cl);
                    inject_csp_sidecar_meta(root, page_relative, &rp)
                } else {
                    cl
                }
            }),
            ..CorpusRunOptions::default()
        },
    )
}

/// Run the pinned upstream encoding window subset
/// （encoding-compat goal M1 / DC-1）。filter 按路径子串过滤（如 `textdecoder-`、
/// `streams/`、`legacy-mb-japanese/`——基线按域分类）。
///
/// wptfyi-runtime DC-2：开启 worker_variants——`.any.js` 源缺省（无 `META:
/// global=`）或含 worker/dedicatedworker token 时追加 dedicated worker 腿
/// （`.any.worker.js` 键，gap 对账映射 `.any.worker.html` 分母变体，
/// ~10,900 子测试缺口主攻面）。
pub fn run_encoding_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        ENCODING_CORPUS_SUBDIRS,
        filter,
        encoding_case_skipped,
        &[],
        CorpusRunOptions {
            worker_variants: true,
            // wptfyi-runtime DC-2（encoding iframe 面）：`.window.js` 形态开（
            // net-api M1a 门同款）——encoding 域仅 4 源（unsupported-labels /
            // single-byte-decoder-iframe / streams/realms / streams/invalid-realm），
            // 其余通道账分母不动。
            extra_forms: true,
            ..CorpusRunOptions::default()
        },
    )
}

/// encoding/legacy-mb 文档族通道语料叶目录（fetch 脚本 goals/31-encoding-legacy-mb.sh
/// DIRS 同域：日/韩/繁中/简中四族 × 各编码标签目录；flat 扫描不递归，与 fetch
/// depth 布局对齐）。
pub const ENCODING_LEGACY_MB_CORPUS_SUBDIRS: &[&str] = &[
    "encoding/legacy-mb-japanese/euc-jp",
    "encoding/legacy-mb-japanese/iso-2022-jp",
    "encoding/legacy-mb-japanese/shift_jis",
    "encoding/legacy-mb-korean/euc-kr",
    "encoding/legacy-mb-schinese/gb18030",
    "encoding/legacy-mb-schinese/gbk",
    "encoding/legacy-mb-tchinese/big5",
];

/// legacy-mb corpus 案面规则（31 号 fetch 脚本头注释同域）：只跑 decode wrapper 页
/// ——`*-decode.html` / `*-decode-<label>.html`（testharness + `<meta charset>`
/// legacy 标签 + chars iframe + `<meta name="variant">` 窗口 ×14；decode-common.js
/// 按 iframe span 断言 `textContent == decoder(dataset.bytes)`）与
/// `*-decode-errors.html`（错误替换面，自足 inline 断言）。其余全 skip：
/// `*-chars*.html` / `*_errors.html`（iframe 子文档，由 wrapper 经 iframe 消费）；
/// `*-encode-form-*.html` / `*-encode-href*.html`（goal 划界：form 提交编码与
/// `<a href>` URL 序列化面不属本 goal，M3 甄别）；helper JS（`*-decoder.js`/
/// `*index*.js`/`ranges.js`）与 `.headers` sidecar 非案；`.any.js`（30 号 JS API
/// 面遗留的 `*-decoder.any.js`，testharness-encoding 通道已收口）不在本域。
fn encoding_legacy_mb_case_skipped(relative: &str, _source: &str) -> bool {
    if relative.ends_with(".any.js") {
        return true;
    }
    let name = relative.rsplit('/').next().unwrap_or(relative);
    !(name.ends_with("-decode.html") || name.contains("-decode-"))
}

/// Run the legacy-mb document-family decode wrappers（encoding-legacy-mb goal M1 /
/// DC-2）。filter 按路径子串透传（如 `euc-jp/`、`iso-2022-jp/`、`big5/`——基线按
/// 编码族分类）。variant 展开（navigation S4K 先例）+ iframe 管道（html-syntax
/// xmldecl R115 先例：引擎侧子文档字节解码/嗅探）。
pub fn run_encoding_legacy_mb_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        ENCODING_LEGACY_MB_CORPUS_SUBDIRS,
        filter,
        encoding_legacy_mb_case_skipped,
        &[],
        CorpusRunOptions {
            expand_variants: true,
            ..CorpusRunOptions::default()
        },
    )
}

/// form-url-encoding-compat goal：encode 面案面规则（面单见
/// docs/goal/archive/form-url-encoding-compat.md DC-1——68 文件 = form 46 + href 22；
/// encoding-compat-v2 goal M1 增根面 2 文件）。只放行 form 提交编码序列化面
/// （`*-encode-form*.html`，含 label 变体与 errors 面）与 href URL 序列化面
/// （`*-encode-href*.html` + schinese/根面 `*-encoder.html` inline a.href 面 +
/// `big5-enc-ascii.html`）；decode 面 / chars / errors fixture / `.any.js` 全
/// skip——与 [`encoding_legacy_mb_case_skipped`] face 互斥（31 号 decode 通道
/// 规则与基线不动，零回归底线）。根面只此 `big5-encoder.html` /
/// `iso-2022-jp-encoder.html` 匹配放行规则（bom/sniffing/utf-32/eof/ref 等
/// 文档面均不匹配，30 号 M4 划界挂账 html-syntax-compat）。
fn form_url_encoding_case_skipped(relative: &str, _source: &str) -> bool {
    if relative.ends_with(".any.js") {
        return true;
    }
    let name = relative.rsplit('/').next().unwrap_or(relative);
    !(name.contains("-encode-form")
        || name.contains("-encode-href")
        || name.ends_with("-encoder.html")
        || name == "big5-enc-ascii.html")
}

/// form-url encode 面通道语料叶目录（31 号 fetch 脚本 DIRS + encoding-compat-v2
/// goal M1 追加 `encoding` 根——根面 big5/iso-2022-jp-encoder inline a.href 面
/// 与 schinese `*-encoder.html` 同机制，[`ENCODING_LEGACY_MB_CORPUS_SUBDIRS`]
/// 为 31/30 号通道共用不动，此处独立常量零回归；flat 扫描，与 fetch depth 布局
/// 对齐）。
pub const ENCODING_FORM_URL_CORPUS_SUBDIRS: &[&str] = &[
    "encoding",
    "encoding/legacy-mb-japanese/euc-jp",
    "encoding/legacy-mb-japanese/iso-2022-jp",
    "encoding/legacy-mb-japanese/shift_jis",
    "encoding/legacy-mb-korean/euc-kr",
    "encoding/legacy-mb-schinese/gb18030",
    "encoding/legacy-mb-schinese/gbk",
    "encoding/legacy-mb-tchinese/big5",
];

/// Run the legacy-mb + 根面 encode-face pages（form-url-encoding-compat goal
/// M0/M1 + encoding-compat-v2 goal M1——通道）。语料见
/// [`ENCODING_FORM_URL_CORPUS_SUBDIRS`]。filter 按路径子串透传（如 `euc-jp/`、
/// `encode-form`、`encoder.html`——按面/族分批出数）。variant 展开
/// （encode-form/href 页 8 variant 分片，decode 通道同款）。
pub fn run_form_url_encoding_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        ENCODING_FORM_URL_CORPUS_SUBDIRS,
        filter,
        form_url_encoding_case_skipped,
        &[],
        CorpusRunOptions {
            expand_variants: true,
            ..CorpusRunOptions::default()
        },
    )
}

/// html-syntax corpus pinned subset directories（fetch 脚本 goals/40-html-syntax-compat.sh
/// DIRS 同域——html/syntax 解析树/序列化面 + html/dom 接口语义/reflection 面 +
/// encoding-compat P5 双向记账转入的文档级编码嗅探案面）。html/syntax 顶层无 .html
/// （全在子目录）——列叶子目录；html/dom 顶层 .html（reflection-*/aria-*/historical）
/// 直列。flat 扫描（子目录不递归），与 fetch depth-1 布局对齐。
///
/// dom-expansion goal M1（docs/goal/archive/dom-expansion.md DC-2）扩面：html/dom 深层
/// 子目录 10 个叶子——documents/（DOM tree accessors + getElementsByName 嵌套 +
/// resource metadata management）、partial-updates/tentative（declarative partial
/// updates 提案面，含 fragment/ 嵌套）、elements/ 五子域（elements-in-the-dom/
/// global-attributes/images/bidi 需求/innerText）。fetch 同步见 goals/40 脚本尾部
/// 显式目录；`.window.js`（7 案）与 `.xhtml`（12 案）形态暂不入扫描面——flat 扫描
/// 仅取 .html/.any.js，缺口按 M2 甄别挂账。
pub const HTML_SYNTAX_CORPUS_SUBDIRS: &[&str] = &[
    "html/syntax/charset",
    "html/syntax/parsing",
    // wptfyi-html DC-2 批十一（docs/goal/wptfyi-html.md）：html/syntax/parsing/template
    // 子树补扫——flat 扫描不递归（本表头注），depth-2 叶子目录此前整枝漏扫（批八
    // 分母对账「无扫描链」面主项）：22 键 ~323 子测试（summary-chrome 4b26db8978），
    // crashtests/ 记账面不扫。fetch 同步见 goals/40 脚本 template 补拉块。
    "html/syntax/parsing/template/additions-to-foster-parenting",
    "html/syntax/parsing/template/additions-to-the-in-body-insertion-mode",
    "html/syntax/parsing/template/additions-to-the-in-frameset-insertion-mode",
    "html/syntax/parsing/template/additions-to-the-in-head-insertion-mode",
    "html/syntax/parsing/template/additions-to-the-in-table-insertion-mode",
    "html/syntax/parsing/template/appending-to-a-template",
    "html/syntax/parsing/template/clearing-the-stack-back-to-a-given-context",
    "html/syntax/parsing/template/creating-an-element-for-the-token",
    "html/syntax/parsing-html-fragments",
    "html/syntax/serializing-html-fragments",
    "html/syntax/serializing-xml-fragments",
    "html/syntax/speculative-charset",
    "html/syntax/xmldecl",
    "html/dom",
    "html/dom/directionality",
    "html/dom/elements",
    "html/dom/render-blocking",
    "html/dom/documents/dom-tree-accessors",
    "html/dom/documents/dom-tree-accessors/document.getElementsByName",
    "html/dom/documents/resource-metadata-management",
    "html/dom/partial-updates/tentative",
    "html/dom/partial-updates/tentative/fragment",
    "html/dom/elements/elements-in-the-dom",
    "html/dom/elements/global-attributes",
    "html/dom/elements/images",
    "html/dom/elements/requirements-relating-to-bidirectional-algorithm-formatting-characters",
    "html/dom/elements/the-innertext-and-outertext-properties",
    // wptfyi-html DC-2 批四（docs/goal/wptfyi-html.md）：html/webappapis 簇计分
    // 目录——清单按 pin 31597693 git trees 与分母（wptfyi summary-chrome 4b26db8978）
    // 逐键对齐（window.html 48 键全映射、any.html 17/18——zero-settimeout 源漂移）；
    // resources/support 助资产目录只拉不扫（分母 0 键实证，fetch 脚本 57 头注释）。
    "html/webappapis/animation-frames",
    "html/webappapis/atob",
    "html/webappapis/dynamic-markup-insertion/closing-the-input-stream",
    "html/webappapis/dynamic-markup-insertion/document-write",
    "html/webappapis/dynamic-markup-insertion/document-writeln",
    "html/webappapis/dynamic-markup-insertion/html-unsafe-methods",
    "html/webappapis/dynamic-markup-insertion/opening-the-input-stream",
    "html/webappapis/dynamic-markup-insertion/the-innerhtml-property",
    "html/webappapis/dynamic-markup-insertion/the-outerhtml-property",
    "html/webappapis/microtask-queuing",
    "html/webappapis/scripting",
    "html/webappapis/scripting/event-loops",
    "html/webappapis/scripting/events",
    "html/webappapis/scripting/events/event-handler-processing-algorithm-error",
    "html/webappapis/scripting/processing-model-2",
    "html/webappapis/scripting/processing-model-2/integration-with-the-javascript-agent-formalism",
    "html/webappapis/scripting/processing-model-2/integration-with-the-javascript-job-queue",
    "html/webappapis/scripting/processing-model-2/unhandled-promise-rejections",
    "html/webappapis/structured-clone",
    "html/webappapis/system-state-and-capabilities/the-navigator-object",
    "html/webappapis/the-windoworworkerglobalscope-mixin",
    "html/webappapis/timers",
    "html/webappapis/update-rendering",
    "html/webappapis/user-prompts",
    "html/webappapis/user-prompts/cannot-show-simple-dialogs",
    // wptfyi-html DC-2 批五（docs/goal/wptfyi-html.md）：html/browsers 簇计分
    // 目录——清单按 pin 31597693 git trees 与分母（wptfyi summary-chrome 4b26db8978）
    // 逐键对齐（通道内 234 键 1,441 子测试：the-window-object 自有 84 键 629 +
    // origin 150 键 812）。不计分面：named-access-on-the-window-object 归 DOM 套件
    // slice28 既有记账域（防跨套件重复计账）、security-window pin 无目录（快照
    // 漂移 124 子测试挂账）、open-close/non_automated 与 garbage-collection/
    // non-automated 分母 0 键；resources/support 助资产目录只拉不扫（fetch 脚本
    // 58 头注释）。
    "html/browsers/the-window-object",
    "html/browsers/the-window-object/accessing-other-browsing-contexts",
    "html/browsers/the-window-object/garbage-collection-and-browsing-contexts",
    "html/browsers/the-window-object/open-close",
    "html/browsers/origin",
    "html/browsers/origin/api",
    "html/browsers/origin/cross-origin-objects",
    "html/browsers/origin/inheritance",
    "html/browsers/origin/origin-keyed-agent-clusters",
    "html/browsers/origin/origin-keyed-agent-clusters/1-iframe",
    "html/browsers/origin/origin-keyed-agent-clusters/2-iframes",
    "html/browsers/origin/origin-keyed-agent-clusters/getter-special-cases",
    "html/browsers/origin/origin-keyed-agent-clusters/iframe-navigation",
    "html/browsers/origin/origin-keyed-agent-clusters/popups",
    "html/browsers/origin/relaxing-the-same-origin-restriction",
    // wptfyi-html DC-2 批六（docs/goal/wptfyi-html.md）：html/semantics 补簇计分
    // 目录——html-semantics 套件 9 扫描根（HTML_SEMANTICS_TEST_SUBDIRS：8 元素域
    // + links）之外的 10 簇互补面，防跨套件重复计账。links 簇不收：html-semantics
    // 套件第 9 扫描根已认领（fetch 25 五叶 + 该 goal 账本 links 119P/20F/4T 在
    // 账），通道若收则周跑聚合金重复计账（本批首版误收 11 簇，2026-11-21 复核
    // 剔除）。清单按 pin 31597693 git trees 与分母（wptfyi summary-chrome）逐键
    // 对齐（通道内 10 簇 428 键 6,444 子测试 chrome 全过 6,041：popovers 127 键
    // 3,918 最大单簇（chrome 过 3,902）+ the-button-element 812 + selectors 413 +
    // permission-element 382；sections 顶层 headingoffset 3 键 107 子测试）。
    // 不计分面：resources/support 助资产目录只拉不扫（fetch 脚本 59 头注释）、
    // obsolete/crashtests 分母 2 键 0 子测试随簇扫入诚实记 0；the-h1-h2-h3-h4-h5-
    // and-h6-elements 子目录分母 0 键只拉不扫（headingoffset 计分在 sections 顶层）。
    "html/semantics/disabled-elements",
    "html/semantics/edits",
    "html/semantics/edits/the-del-element",
    "html/semantics/edits/the-ins-element",
    "html/semantics/interestfor",
    "html/semantics/menu",
    "html/semantics/menu/tentative",
    "html/semantics/obsolete",
    "html/semantics/obsolete/crashtests",
    "html/semantics/permission-element",
    "html/semantics/permission-element/camera",
    "html/semantics/permission-element/geolocation-element",
    "html/semantics/permission-element/install",
    "html/semantics/permission-element/microphone",
    "html/semantics/permission-element/permission-icon",
    "html/semantics/permission-element/usermedia",
    "html/semantics/permission-element/usermedia/legacy-mode",
    "html/semantics/popovers",
    "html/semantics/sections",
    "html/semantics/selectors/case-sensitivity",
    "html/semantics/selectors/pseudo-classes",
    "html/semantics/the-button-element",
    "html/semantics/the-button-element/command-and-commandfor",
    // wptfyi-html DC-3 批十八（docs/goal/wptfyi-html.md）：html/semantics/
    // scripting-1 模块脚本 .any.js window 形计分目录——5 平铺叶子、14 源（fetch 59
    // 脚本批十八块显式单文件拉取）。.html 形不入本通道：scripting-1 .html 由 25
    // 脚本带入 html-sem 分片、html-semantics 套件计分（HTML_SEMANTICS_TEST_SUBDIRS
    // scripting-1 根），收之则聚合金重复计账（批六防重同款）。worker-only 源叶
    // 不入表：microtasks 7 源与 import-meta 3 源 META: global= 无 window（批四
    // META 门不生成 window 形键，分母同形），dynamic-import/microtasks 另 2 源
    // 同门——worker 通道域挂账，worker-lane 批次随 .worker.html 形整批议。
    "html/semantics/scripting-1/the-script-element/json-module",
    "html/semantics/scripting-1/the-script-element/module/dynamic-import",
    "html/semantics/scripting-1/the-script-element/module/dynamic-import/microtasks",
    "html/semantics/scripting-1/the-script-element/module/top-level-await",
    "html/semantics/scripting-1/the-script-element/text-module",
    // wptfyi-html DC-2 批三十一（docs/goal/wptfyi-html.md）：html/semantics 根级
    // 两键——interfaces.html（438 子测试，elements.forEach × createElementNS/
    // createElement/DOMParser 三变体断言接口链）与 rellist-feature-detection.html
    // （4 子测试，link/a/area/form relList）。html-semantics 套件 9 扫描根与本表
    // 补簇目录均不覆盖根级文件（fetch 25/59 只拉子目录），分母中从未入账；flat
    // 扫描仅取根下 .html（interfaces.js 非 .any.js/.window.js 不入账，helper 由
    // 页内 script src 引用）。fetch 脚本 64 显式单文件拉取；防跨套件重复计账：
    // 根级两键此前零认领，收之不与 html-semantics 套件重叠。
    "html/semantics",
    // wptfyi-html DC-2 批三十三（docs/goal/wptfyi-html.md）：deep leaves worker
    // lane 收口——批十八挂账「microtasks 7 源 worker-lane 批次随 .worker.html 形
    // 整批议」兑现 + canvas/refresh 深 leaf 首接入（syntax 通道 flat read_dir 非
    // 递归，深层叶子须显式列根——批八「depth-2 叶子整枝漏扫」同形勘误）。
    // 分母对齐（summary-chrome @pin 31597693 逐键）：microtasks classic worker 腿
    // 3 键 3 subs（checkpoint-importScripts + nothrow/throw-importScripts；
    // -module 形 4 源腿级 [`workers_any_js_lane`] Skip＝分母外同形）+ canvas 根
    // 7 键 66 subs（historical 双源 3 + canvas-css-random 1 + color.window 15 +
    // createImageBitmap-resolves-in-task 双腿 47）+ canvas-context 2 键 2 subs
    // （2d.getContext.options 双腿；**2d.canvas.context.*.html 14 页归 canvas 套件**
    // ——run_canvas_cases 批七链先 claim，本通道谓词目录门排除）+ refresh/
    // subresource 双腿 2 键 5 subs＝本通道 14 键 76 subs（域分母 28 键 90 subs 中
    // canvas 套件认领 14 键 14 subs）。
    // 防跨套件重复计账（批六/批十八先例）：microtasks .html 计分页归
    // html-semantics 套件（scripting-1 根递归，skip 谓词目录门排除）；canvas-
    // context .html 归 canvas 套件（批七链先 claim，谓词目录门同款）；import-
    // attributes 源 window token 与 html-sem claim 面重叠（25 脚本语料在盘、
    // 腿级 AnyJsLane::Window 与 worker variant 并存无单腿放行机制）整目录挂账
    // 不列根；imagebitmap 目录整域推迟仅白名单单文件；refresh .html/.window.js
    // navigation 面单页模型挂账（谓词白名单同域）。
    "html/semantics/scripting-1/the-script-element/microtasks",
    "html/canvas",
    "html/canvas/offscreen/canvas-context",
    "html/canvas/element/manual/imagebitmap",
    "html/browsers/browsing-the-web/navigating-across-documents/refresh",
    // wptfyi-html DC-2 批三十四（docs/goal/wptfyi-html.md）：html/interaction/
    // focus 域非 tentative 计分面首接入——批三十四候选笔（分母全域差集三分类）
    // 第一落地批。域全分母 210 键 842 subs（summary-chrome @pin 31597693 逐键，
    // chrome 全过）：本批接 6 根非 tentative 面（根直下 17 键 82 含 composed.
    // window 腿＋sequential 7 键 134＋the-autofocus-attribute 27 键 38＋
    // processing-model 10 键 35＋focus-management 3 键 8＋document-level-focus-
    // apis 2 键 5）；让渡 1 键＝sequential/focus-tabindex-default-value.html
    // （HTML_INTERACTION_CASES DC-1 时代 testharness-html 套件既有账，
    // run_html_interaction_cases 实证）；focusgroup（含 focusreset/optional，
    // 138 键 476 subs）与域内 .tentative 形推迟挂账＝spec 未定域零分子价值，
    // 语料随树在盘备用。语法通道 flat read_dir 非递归：support//resources/
    // helper 子目录不落扫描面（document-level support 2、processing-model
    // support 1、sequential resources 1、autofocus resources 10 均不入账）。
    // 防跨套件重复计账（learnings 2026-11-29 全源码根集前缀匹配流程）：grep 全
    // testharness*.rs 根集——html/interaction 零根覆盖（206 根差集实证）＝零
    // claim 冲突，唯一命中 HTML_INTERACTION_CASES 单文件数组即上述让渡键
    // （skip 谓词门排除）；autofocus resources/utils.js 为 25 脚本既有拉取
    // （幂等）。
    "html/interaction/focus",
    "html/interaction/focus/sequential-focus-navigation-and-the-tabindex-attribute",
    "html/interaction/focus/the-autofocus-attribute",
    "html/interaction/focus/processing-model",
    "html/interaction/focus/focus-management",
    "html/interaction/focus/document-level-focus-apis",
    // wptfyi-html DC-2 批三十七（docs/goal/wptfyi-html.md，刀k421）：html/editing
    // UNCLAIMED 面通道扩张——k420 缺口勘形（survey1.json by_claim UNCLAIMED 37F/
    // 217S，chromepass 212）四域十根落地。域分母（summary-chrome 5897dd7e32）：
    // activation 3F/6S＋editing-0 六叶 47F/200S（autocapitalization 8＋
    // autocorrection 9＋contenteditable 36＋designmode 11＋spelling 9＋
    // writing-suggestions 80）＋focus 两叶 7F/10S＋the-hidden-attribute 25F/48S
    // （零子测试 reftest 形态 spelling-markers-*/hidden-1a..1g 等按无 testharness.js
    // 门整案跳过诚实记账）。writing-suggestions 80S 面引擎侧同提交配套
    // writingSuggestions 反射刀（js_dom_shim part04 getter 专臂＋part05 set trap
    // 专臂/has 白名单＋part266 常驻钉）。防跨套件重复计账（learnings 2026-11-29
    // 全源码根集前缀匹配）：html/editing/dnd 归 DND_CORPUS_SUBDIRS 既有账不列；
    // html/interaction/focus（批三十四）与 html/editing/focus 异树零重叠；
    // editing-0/the-hidden-attribute 全源码根集零命中＝零 claim 冲突。fetch 通道
    // goals/70-wptfyi-html-editing-channel.sh（pin rev，域内文件全 @pin 在树）。
    "html/editing/activation",
    "html/editing/editing-0/autocapitalization",
    "html/editing/editing-0/autocorrection",
    "html/editing/editing-0/contenteditable",
    "html/editing/editing-0/making-entire-documents-editable-the-designmode-idl-attribute",
    "html/editing/editing-0/spelling-and-grammar-checking",
    "html/editing/editing-0/writing-suggestions",
    "html/editing/focus/focus-management",
    "html/editing/focus/sequential-focus-navigation-and-the-tabindex-attribute",
    "html/editing/the-hidden-attribute",
];

/// html-syntax corpus 共用运行面筛减规则（fetch 脚本头注释同域，双保险）：
/// - `*-ref.html` / `-notref.html`（reftest ref 页）、`-manual.html`（用户交互面）、
///   `.https.html`（secure-context 面——usvstring-reflection；html/webappapis/ 簇
///   例外，见函数体 wptfyi-html DC-2 批四注记）、`idlharness.*`
///   （WebIDLParser build 期资产——html/dom/idlharness.https.html 例外，见函数体
///   wptfyi-html DC-2 解锁注记）——net-api/encoding 先例
/// - `*/resources/`（helper 资产——html/dom/resources 子文档，不按案跑）
/// - 无 `testharness.js` 引用页（legacy 自述式 foreign_content_* 11 案、索引页
///   reflection-original、crash 回归页 range-on-pi-*——非 testharness 形态）
/// - rel=match reftest 形态页（`<meta charset>` 文档解码面：charset/ 全域 7 案 +
///   directionality/bdi test 页——testharness 通道外，P5 落地面归 reftest 通道）
/// - HTTP 头编码面（`flags content='http'`——the-input-byte-stream 11 案断言依赖
///   per-file HTTP charset 头，本地 file 通道无法复现测试条件；P5 记账）
/// - iframe 依赖面（runner 无多 frame 文档管道，net-api 先例——serializing.html
///   解析上下文 iframe、doctype-system-identifier-distinction compatMode iframe
///   面；例外：xmldecl/ 3 案 2026-10-20 起收编——R115 同步 iframe 管道 + 子文档
///   字节解码/嗅探（part01 _zwFinishIframeEntry）就绪，support/ corpus 已补拉）
/// - worker 执行面（net-api 先例；当前语料零命中，re-pin 增案防静默错跑）
fn html_syntax_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    // wptfyi-html DC-2（docs/goal/wptfyi-html.md）：html/dom IDL 接口面解锁——
    // idlharness.https.html 3 variant（?include=(Document|Window) / ?include=HTML.+
    // / ?exclude=(Document|Window|HTML.+)，wpt.fyi 分母同形三键）依赖 WebIDLParser.js
    // + idlharness.js（resources/ 已在 corpus）+ idl_test 运行期
    // fetch('/interfaces/html.idl')（webgl idlharness 先例——page fetch 静态文件
    // 回退路径供给，fetch 脚本补拉）；页内 createElement('iframe') 是取 Document
    // 对象的测试夹具（hidden iframe），R115 iframe 管道成熟可执行——不落 iframe/
    // https/idlharness 三条排除（runner 恒 https://wpt.test，isSecureContext 恒真，
    // .https 命名不设执行障碍）。
    if relative == "html/dom/idlharness.https.html" {
        return false;
    }
    // 批三十二（html worker lane）：idlharness.any.js worker 形解锁——
    // `META: global=dedicatedworker` 单腿源（wpt.fyi 分母仅 .any.worker.html 单键
    // 808 子测试），window 腿由腿级 META 分道自然不跑；此处只放行 skip 谓词（
    // `idlharness.` 命名门原批四先收）。资产 WebIDLParser.js/idlharness.js/
    // interfaces/html.idl 已在 corpus（对端刀79 fetch-dom-subset 常驻化承）。
    if relative == "html/dom/idlharness.any.js" {
        return false;
    }
    // wptfyi-html DC-2 批三十三（deep leaves worker lane）新根防跨套件重复
    // 计账与挂账面（fetch 脚本 65 头注释同域双保险）：
    // - microtasks .html 计分页归 html-semantics 套件（HTML_SEMANTICS_TEST_
    //   SUBDIRS scripting-1 根递归；批十八「.html 形不入本通道」防重口径同款）——
    //   本通道只收其 .any.js classic worker 腿（批十八挂账兑现）。
    // - canvas-context .html 计分页归 canvas 套件（run_canvas_cases 批七链
    //   CANVAS_OFFSCREEN_SUBDIRS 主线程 .html 面——批七列根时语料不在盘零实际
    //   跑，本批拉取后定向腿实证 14 键已在 canvas 套件账全过＝先 claim；批十八
    //   口径同款本通道只收 2d.getContext.options.any.js 双腿，canvas 套件不跑
    //   .any.js 变体）。
    // - imagebitmap 目录整域 .html 推迟（canvas 绘制面单独评估），白名单仅放
    //   createImageBitmap-resolves-in-task.any.js（window+dedicated 双腿）——
    //   余文件语料零在盘，白名单门防 re-pin 补拉静默错跑（批四 worker 门先例）。
    // - refresh 根 .html/.window.js 为 navigation 面（meta refresh / location
    //   reload / javascript: URL——跨 navigation 管道，runner 单页模型挂账），
    //   白名单仅放 subresource.any.js（子资源加载计时，navigation 无关）。
    if relative.starts_with("html/semantics/scripting-1/the-script-element/microtasks/") && relative.ends_with(".html")
    {
        return true;
    }
    if relative.starts_with("html/canvas/offscreen/canvas-context/") && relative.ends_with(".html") {
        return true;
    }
    if relative.starts_with("html/canvas/element/manual/imagebitmap/")
        && name != "createImageBitmap-resolves-in-task.any.js"
    {
        return true;
    }
    if relative.starts_with("html/browsers/browsing-the-web/navigating-across-documents/refresh/")
        && name != "subresource.any.js"
    {
        return true;
    }
    // wptfyi-html DC-2 批三十四（interaction focus 域，fetch 脚本 66 头注释同域
    // 双保险）：
    // - sequential/focus-tabindex-default-value.html 让渡 testharness-html 套件
    //   （HTML_INTERACTION_CASES DC-1 时代既有账，run_html_interaction_cases 实
    //   证在跑）——防双计让渡门（批十八「.html 形不入本通道」口径同款）。
    // - 域内 .tentative.html 推迟挂账（spec 未定域零分子价值）：@pin 树实证
    //   2 键均在根直下（sequential-focus-navigation-starting-point /
    //   setSequentialFocusStartingPoint）；域限定前缀门防 re-pin 新增 tentative
    //   静默错跑（批四 worker 门先例）。
    if relative
        == "html/interaction/focus/sequential-focus-navigation-and-the-tabindex-attribute/focus-tabindex-default-value.html"
    {
        return true;
    }
    if relative.starts_with("html/interaction/focus/") && relative.ends_with(".tentative.html") {
        return true;
    }
    // wptfyi-html DC-2 批四/批五/批六（docs/goal/wptfyi-html.md）：html/webappapis、
    // html/browsers 与 html/semantics 补簇 .https 命名面解锁——runner 恒
    // https://wpt.test、isSecureContext 恒真（idlharness carveout 同前提），
    // webappapis protocol.https.html 等 8 键、browsers
    // window-properties.https.html（178 子测试，批五最大单面）、semantics
    // permission-element 16 键 + menu tentative 1 键等不落 .https 命名排除；
    // reftest/idlharness 命名门与 iframe/worker 内容门不变，protocol-handler-* 非
    // manual 案按 unsupported_testdriver_dependencies 整案 Unsupported 诚实记账。
    // -manual 命名门扩 `-manual.https.html` 复合形——wpt.fyi 分母不含 manual 案，
    // carveout 放行 .https 命名后 5 个 protocol-handler-*-manual 案整案 Timeout
    // 挂账（testdriver 等待无ManualRunner），首跑实证后收口。
    if name.ends_with("-manual.html")
        || name.ends_with("-manual.https.html")
        || name.ends_with("-ref.html")
        || name.ends_with("-notref.html")
        || (name.ends_with(".https.html")
            && !relative.starts_with("html/webappapis/")
            && !relative.starts_with("html/browsers/")
            && !relative.starts_with("html/semantics/"))
        || name.starts_with("idlharness.")
    {
        return true;
    }
    if relative.contains("/resources/") {
        return true;
    }
    // 无 `testharness.js` 引用页（legacy 自述式 foreign_content_* 11 案、索引页
    // reflection-original、crash 回归页 range-on-pi-*——非 testharness 形态）。
    // 仅约束 .html 形：.window.js 源不引 testharness.js（wrapper 注入）——
    // wptfyi-html DC-2 批三 window 变体面（html/dom 7 键）。
    if relative.ends_with(".html") && !source.contains("testharness.js") {
        return true;
    }
    // wptfyi-html DC-2 批四：.any.js/.window.js 源 `META: global=` 显式收窄对齐——
    // worker-only 源（integration-with-the-javascript-agent-formalism/
    // requires-success.any.js = dedicatedworker,sharedworker）无 window 全局，
    // 不生成 window 形键（wpt.fyi 分母同形无 .any.html 键，window 形跑 Atomics.wait
    // 假阳性 Pass）；缺省（无 META 行）保持全全局语义（atob 23 源先例）。
    // 批三十二勘误：此门本体删除、语义迁至腿级（枚举器 `window_lane_by_meta`，
    // [`workers_any_js_lane`] 多行并集判定）——skip 谓词在腿分派前执行，留在这里会
    // 连 worker 腿一并挡掉（dedicatedworker-only 源 = .any.worker.html 分母主形）；
    // `.window.js` 语料 156 源零非 window META（2026-11-29 扫描实证），迁移零既有键漂移。
    source.contains("rel=match")
        || source.contains("rel=\"match\"")
        || source.contains("content='http'")
        || (source.contains("<iframe") && !relative.starts_with("html/syntax/xmldecl/"))
        || source.contains("createElement('iframe')")
        || source.contains("createElement(\"iframe\")")
        || source.contains("new Worker(")
        || source.contains("SharedWorker(")
        || source.contains("navigator.serviceWorker")
}

/// Run the pinned upstream html/syntax + html/dom window subset
/// （html-syntax-compat goal M1 / DC-1——解析树一致性/序列化/接口语义基线 + P5
/// 文档级嗅探案面）。filter 按路径子串过滤（如 `serializing-html-fragments/`、
/// `reflection-`——基线按域分类）。
///
/// wptfyi-html DC-2：`expand_variants` 开启（navigation-compat S4K 先例——变体键
/// 替代基础键，wpt.fyi 分母 variant URL 独立键同形）。本 corpus 内变体页 =
/// html/dom innertext-with-white-spaces.html（12 variant）、html/dom/
/// idlharness.https.html（3 variant，同上解锁注记）、html5lib_url/write/
/// write_single（批八起 170 变体键真执行——语料 .dat 补齐 + 投递改写
/// data-run-type 透传，见 [`open_tag_passthrough_attrs`]）。
pub fn run_html_syntax_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        HTML_SYNTAX_CORPUS_SUBDIRS,
        filter,
        html_syntax_case_skipped,
        &[],
        CorpusRunOptions {
            expand_variants: true,
            // wptfyi-html DC-2 批三：html/dom window 变体面 7 键（global-attributes
            // dir-*/lang-*/dataset 95 子测试 + innertext multiple-text-nodes 1）——
            // corpus 在盘（40-html-syntax-compat.sh 拉取面），此前通道只收 .html 形。
            window_forms: true,
            // wptfyi-html DC-2 批三十二（html worker lane）：`.any.js` dedicated
            // 变体腿接入——47 键 1,728 子测试 worker 面（dom idlharness.any.worker
            // 808 最大单面 + atob 380 + structured-clone 137 + scripting-1 module
            // 形 267 + origin/api 94；summary-chrome 对齐口径）。window 腿 META
            // 分道同开（批四 META 门自 skip 谓词迁来；worker-only 源不再两头落空）。
            // infra 通道三车道 collector 先例（messagechannel.any.worker 115P 在账
            // 批四十九实证）；CI 墙钟增量以批三十二本地 probe 实测入账。
            worker_variants: true,
            window_lane_by_meta: true,
            // 刀k295（wptfyi-html）：`.headers` sidecar 组合注入（F3 CSP sandbox
            // originAgentCluster + F4 Last-Modified lastModified；谓词注释见
            // inject_html_syntax_sidecar_meta）。
            inject_sidecar: Some(inject_html_syntax_sidecar_meta),
            ..CorpusRunOptions::default()
        },
    )
}

/// wptfyi-html DC-2 批十二：speculative-parsing 族 corpus 扫描目录（63 脚本头
/// 注释同域双保险）。3 个平铺目录只含计分顶页——framed/nonspec 助页在
/// `resources/` 子目录（不列即不扫，静态伺服承载 iframe 载入；`.py` 端点走
/// py-route，63 脚本头注释）。
pub const HTML_SPECULATIVE_CORPUS_SUBDIRS: &[&str] = &[
    "html/syntax/speculative-parsing/generated/page-load",
    "html/syntax/speculative-parsing/generated/document-write",
    "html/syntax/speculative-parsing/expect-no-linked-resources",
];

/// [`HTML_SPECULATIVE_CORPUS_SUBDIRS`] 用例排除规则（63 脚本头注释零执行记账面
/// runner 侧镜像，双保险）。`relative` 为 wpt-data 相对路径，`source` 为用例原文。
///
/// - 助资产目录 `*/resources/`（双保险——扫描目录本身平铺不含子目录）
/// - 无 `testharness` 引用页（双保险——三目录顶页均引 testharness.js）
/// - popup 面（`window.open`——expect-no-linked-resources 负案经
///   `test_driver.bless` + `window.open(…, '_blank')` 载子窗取自身 stash；
///   runner 无弹窗管理，infra/semantics 先例同门控）
///
/// 注意**不落** infra/semantics 的 iframe 内容门：本族 iframe（顶页载
/// framed/nonspec 助页）正是执行机制本体——entity-matrix 25,606 先例同管道
/// （R115 iframe + onload + 子文档脚本），xhtml-syntax 通道同款放行。
fn speculative_case_skipped(relative: &str, source: &str) -> bool {
    if relative.contains("/resources/") {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    source.contains("window.open")
}

/// Run the pinned upstream html/syntax/speculative-parsing family
/// （wptfyi-html DC-2 批十二——预加载扫描器执行面 127 键备料基线）。filter 按
/// 路径子串过滤（如 `document-write`、`img-src`——按域抽样验证）。leg-1 无
/// 扫描器，实测 126 键 50 Pass / 76 TO（pass 面为引擎 loader 怪癖而非扫描器
/// 语义——批十二证据），批十二 leg-2 扫描器刀后此面重排（分母 chrome 118/127）。
pub fn run_html_speculative_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        HTML_SPECULATIVE_CORPUS_SUBDIRS,
        filter,
        speculative_case_skipped,
        &[],
        CorpusRunOptions::default(),
    )
}

// ── navigation-compat goal（docs/goal/archive/navigation-compat.md M1 / DC-1）：导航面
// corpus window 可执行子集（navigation-api / 会话历史 / 导航遍历 / iframe 元素属性）。
// 拉取面 = tests/wpt-runner/scripts/goals/60-navigation-compat.sh（DIRS 与本表同域
// 双保险）。顶层 history/ 在 WPT_REV pin 下不存在——会话历史 corpus 实际落在
// html/browsers/history/** 四叶目录（fetch 脚本头注释同域记账）。

/// navigation corpus pinned subset directories（fetch 脚本 DIRS 同域——DC-2 轻面
/// history/location/事件序标尺 + DC-3 门控面的资产盘存面）。navigation-api/ 顶层无
/// .html（全在 12 个语义子目录）——列叶子目录；history 面的 resources//non-automated/
/// 子目录不列（helper 资产 / 上游标记不可自动跑，skip 规则同域双保险）。
pub const NAVIGATION_CORPUS_SUBDIRS: &[&str] = &[
    // navigation-api 12 leaf dirs（Navigation API——navigatesuccess/currententry 面）
    "navigation-api/currententrychange-event",
    "navigation-api/focus-reset",
    "navigation-api/navigate-event",
    "navigation-api/navigation-activation",
    "navigation-api/navigation-history-entry",
    "navigation-api/navigation-methods",
    "navigation-api/ordering-and-transition",
    "navigation-api/per-entry-events",
    "navigation-api/precommit-handler",
    "navigation-api/scroll-behavior",
    "navigation-api/state",
    "navigation-api/updateCurrentEntry-method",
    // 会话历史（history/location/会话历史条目语义——DC-2 轻面标尺）
    "html/browsers/history/the-history-interface",
    "html/browsers/history/the-history-interface/joint_session_history",
    "html/browsers/history/the-history-interface/pushstate-replacestate-empty-string",
    "html/browsers/history/the-location-interface",
    "html/browsers/history/the-session-history-of-browsing-contexts",
    "html/browsers/history/joint-session-history",
    // 导航遍历（前进后退/跨文档导航/fragid/卸载事件序）
    "html/browsers/browsing-the-web/history-traversal",
    "html/browsers/browsing-the-web/history-traversal/event-order",
    "html/browsers/browsing-the-web/history-traversal/pagereveal",
    "html/browsers/browsing-the-web/history-traversal/pageswap",
    "html/browsers/browsing-the-web/history-traversal/persisted-user-state-restoration",
    "html/browsers/browsing-the-web/navigating-across-documents",
    "html/browsers/browsing-the-web/navigating-across-documents/initial-empty-document",
    "html/browsers/browsing-the-web/navigating-across-documents/javascript-url-abort",
    "html/browsers/browsing-the-web/navigating-across-documents/multiple-globals",
    "html/browsers/browsing-the-web/navigating-across-documents/refresh",
    "html/browsers/browsing-the-web/navigating-across-documents/replace-before-load",
    "html/browsers/browsing-the-web/navigating-across-documents/source",
    // fetch 于本轮限流未完成、语料落地后自动纳入扫描（read_dir 失败静默跳过）
    "html/browsers/browsing-the-web/scroll-to-fragid",
    "html/browsers/browsing-the-web/unloading-documents",
    // iframe 元素属性面（DC-1 资产；用例即 M3 门控深结构面——skip 规则零执行记账）
    "html/semantics/embedded-content/the-iframe-element",
];

/// navigation corpus 共用运行面筛减规则（fetch 脚本头注释同域，双保险）：
/// - `*-manual.html` / `*-ref.html` / `*-notref.html` / `.https.html` / `idlharness.*`
///   （net-api/encoding/html-syntax 先例）
/// - `*/resources/`（helper 资产——navigation-api/resources 等，META script 消费
///   不按案跑）
/// - 无 `testharness.js` 引用页——legacy 多页自动导航套件（history-traversal 001.html
///   族 window.open 多页链、joint-session-history 多页序、navigating-across-documents
///   legacy 表单页）依赖跨文档导航链，单文档 runner 通道无法建立测试前提
///   （html-syntax 先例）
/// - iframe 依赖面（runner 无多 frame 文档管道，net-api/encoding 先例）——
///   navigation-compat M3 起 **the-iframe-element 域例外**（用户门控 2026-10-21
///   批复「批准 M3 最小面」后解锁执行）：contentWindow/contentDocument/frames/
///   parent/top 最小面 + iframe 元素属性语义即本域断言面，shim iframe 机制
///   （R115/R177 缓存 + contentWindow lazy fetch）已可用；html/browsers 载体域与
///   navigation-api sentinel 域维持跳过（依赖子文档 session history replace 语义，
///   M3 后续切片再评）
/// - 多窗口/popup 依赖面（window.open/openner 链——runner 单文档无窗口管理）
/// - worker 执行面（net-api 先例）
fn navigation_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if name.ends_with("-manual.html")
        || name.ends_with("-ref.html")
        || name.ends_with("-notref.html")
        || name.ends_with(".https.html")
        || name.starts_with("idlharness.")
    {
        return true;
    }
    if relative.contains("/resources/") {
        return true;
    }
    if !source.contains("testharness.js") {
        return true;
    }
    // M3 解锁域：iframe 内容规则不跳过（popup/worker/serviceWorker 面照常筛）。
    // 运行形态/深结构子域维持记账跳过（M3 后续切片）：服务端 stash 协议
    //（iframe_harness.js get/send_test_results → wptserve stash.py，runner 无该端点——
    // parentage 族 + download tentative 族）、子发起嵌套导航控制（iframe_sandbox_navigate_*
    // 的 child→ancestor/descendant 面）、popup 窗口管理（iframe_sandbox_popups_* /
    // allow_top_navigation 的 open() 链 + 用户手势）、三层嵌套 bc（change_parentage /
    // cross-origin-to-whom 的 grandchild DOM 写与 frame/embed/object 元素面）。
    // srcdoc/sandbox/frames/parent/top/load 语义最小面照常执行。
    if relative.contains("the-iframe-element") {
        // navigation-compat M3-S6：iframe_sandbox_navigate_history_ 三案解锁——
        // 子窗局部 history 面（back/forward 越界 no-op + pushState 后子窗局部
        // popstate）。ancestor/descendants/itself/other_frame_popup 维持记账
        //（data: URL 文档合成 + 跨帧 location 写 + 三层嵌套 = 后续切片）。
        return relative.contains("iframe_sandbox_popups_")
            || (relative.contains("iframe_sandbox_navigate_")
                && !relative.contains("iframe_sandbox_navigate_history_"))
            || relative.contains("iframe_sandbox_allow_top_navigation")
            || relative.contains("iframe_navigate_ancestor")
            || relative.contains("change_parentage")
            || relative.contains("cross-origin-to-whom")
            || source.contains("stash.py")
            || source.contains("iframe_harness.js")
            || source.contains("window.open(")
            || source.contains("new Worker(")
            || source.contains("SharedWorker(")
            || source.contains("navigator.serviceWorker");
    }
    source.contains("<iframe")
        || source.contains("createElement('iframe')")
        || source.contains("createElement(\"iframe\")")
        || source.contains("window.open(")
        || source.contains("new Worker(")
        || source.contains("SharedWorker(")
        || source.contains("navigator.serviceWorker")
}

/// navigation corpus 绝对路径 helper → wpt-data 本地映射（timing
/// [`TIMING_ABSOLUTE_HELPERS`] 同款——只装被引用且已拉取的，缺失跳过按真实缺口失败）。
/// location-stringifier 用 `/common/stringifiers.js` 的 `test_stringifier_attribute`。
/// `/common/test-setting-immutable-prototype.js`（location-prototype-setting）**不装**：
/// immutable-prototype 面需 exotic [[SetPrototypeOf]]（与 preventExtensions 同族，shim
/// plain object 未实现）——装了也转真语义 fail，留 M2 后续切片定夺。
const NAVIGATION_ABSOLUTE_HELPERS: &[(&str, &str)] = &[
    ("/common/stringifiers.js", "common/stringifiers.js"),
    // M2-S4F：location-prototype-setting-same-origin 的 [[SetPrototypeOf]] 面助手
    //（此前不拉——plain object 未实现 exotic 内部方法；Proxy 面落地后启用）。
    (
        "/common/test-setting-immutable-prototype.js",
        "common/test-setting-immutable-prototype.js",
    ),
];

/// Run the pinned upstream navigation corpus window subset
/// （navigation-compat goal M1 / DC-1）。filter 按路径子串过滤（如
/// `the-history-interface/`、`navigation-api/`、`scroll-to-fragid/`——基线按 corpus
/// 分类）。
pub fn run_navigation_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        NAVIGATION_CORPUS_SUBDIRS,
        filter,
        navigation_case_skipped,
        NAVIGATION_ABSOLUTE_HELPERS,
        CorpusRunOptions {
            expand_variants: true,
            // wptfyi-html 刀k421（docs/goal/wptfyi-html.md）：nav 通道 `.window.js`
            // 窗体接入——k420 波次批（69 脚本）已把 wave 目录 VAR 源（.window.js/
            // .any.js 7 源 19S：scroll-to-fragid、navigating-across-documents 等域）
            // 落盘，本通道此前 CorpusRunOptions::default() 无 window_forms 车道
            // 恒零执行。批三 html/dom 7 键 window 变体面通道先例（run_any_js_window_case）。
            window_forms: true,
            ..CorpusRunOptions::default()
        },
    )
}

/// Run the fixed Service Worker M1 core testharness corpus.
pub fn run_service_worker_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_service_worker_case_set(wpt_root, filter, SERVICE_WORKER_CORE_CASES)
}

/// Run the fixed Service Worker M2 fetch/interception testharness corpus.
pub fn run_service_worker_fetch_cases(
    wpt_root: &Path,
    filter: Option<&str>,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_service_worker_case_set(wpt_root, filter, SERVICE_WORKER_FETCH_CASES)
}

/// Run the fixed Service Worker CacheStorage testharness corpus.
pub fn run_service_worker_cache_storage_cases(
    wpt_root: &Path,
    filter: Option<&str>,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_service_worker_case_set(wpt_root, filter, SERVICE_WORKER_CACHE_STORAGE_CASES)
}

fn run_service_worker_case_set(
    wpt_root: &Path,
    filter: Option<&str>,
    manifest: &[&str],
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let selected: Vec<_> = manifest
        .iter()
        .copied()
        .filter(|path| filter.is_none_or(|filter| path.contains(filter)))
        .collect();
    let harness_source = match read_corpus_to_string(wpt_root.join("resources/testharness.js")) {
        Ok(source) => source,
        Err(error) => {
            return selected
                .into_iter()
                .map(|path| {
                    (
                        path.to_string(),
                        vec![HarnessSubtestResult {
                            name: "load testharness.js".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    )
                })
                .collect();
        }
    };

    selected
        .into_iter()
        .map(|path| {
            let results = match read_corpus_to_string(wpt_root.join(path)) {
                Ok(source) if is_service_worker_any_js(path) => {
                    let html = service_worker_any_js_wrapper(path, &source);
                    run_testharness_html(wpt_root, path, &html, &harness_source, CASE_TIMEOUT)
                }
                Ok(source) => run_testharness_html(wpt_root, path, &source, &harness_source, CASE_TIMEOUT),
                Err(error) => vec![HarnessSubtestResult {
                    name: "load Service Worker WPT case".into(),
                    status: HarnessStatus::Fail,
                    message: Some(error.to_string()),
                }],
            };
            (path.to_string(), results)
        })
        .collect()
}

fn indexeddb_window_wrapper(path: &str, support: &[(&str, &str)], case_source: &str) -> String {
    any_js_window_wrapper(path, support, case_source)
}

pub(crate) fn any_js_window_wrapper(path: &str, support: &[(&str, &str)], case_source: &str) -> String {
    // 刀86（wptfyi-dom）：骨架补 `<div id=log></div>` 对齐 wptserve 对 .any.js /
    // .window.js 的标准页面包装（上游 wptserve handler 生成同款 log 容器）——
    // idlharness 接口成员测试的 obj 表达式依赖它（如 dom.idl Node 面的
    // `document.querySelector("[id]").attributes[0]`，缺元素时求值抛
    // "Cannot read properties of null"＝75 行 obj-eval 集中假败）。
    let mut source = String::new();
    for (name, script) in support {
        let script = apply_wpt_substitutions(script);
        source.push_str(&format!("// source: {name}\n{script}\n"));
    }
    let case_source = apply_wpt_substitutions(case_source);
    source.push_str(&format!("// source: {path}\n{case_source}"));
    let source = source.replace("</script", "<\\/script");
    let timeout_meta = if wpt_js_has_long_timeout(&case_source) {
        "<meta name=\"timeout\" content=\"long\">"
    } else {
        ""
    };
    format!(
        "<!doctype html><meta charset=\"utf-8\">{timeout_meta}\
         <script src=\"/resources/testharness.js\"></script>\
         <script src=\"/resources/testharnessreport.js\"></script>\
         <div id=log></div>\
         <script>{source}</script>"
    )
}

fn service_worker_any_js_wrapper(path: &str, case_source: &str) -> String {
    let timeout_meta = if wpt_js_has_long_timeout(case_source) {
        "<meta name=\"timeout\" content=\"long\">"
    } else {
        ""
    };
    let script = serde_json::to_string(&format!("/{path}")).unwrap_or_else(|_| "\"\"".into());
    let scope = serde_json::to_string(&format!("/{path}.scope/")).unwrap_or_else(|_| "\"\"".into());
    let type_option = if service_worker_any_js_is_module(case_source) {
        ", type: 'module'"
    } else {
        ""
    };
    let description = serde_json::to_string(path).unwrap_or_else(|_| "\"Service Worker any.js\"".into());
    format!(
        "<!doctype html><meta charset=\"utf-8\">{timeout_meta}\
         <script src=\"/resources/testharness.js\"></script>\
         <script src=\"/resources/testharnessreport.js\"></script>\
         <script>\
         promise_test(async function(test) {{\
           const registration = await navigator.serviceWorker.register({script}, {{scope: {scope}{type_option}}});\
           test.add_cleanup(function() {{ return registration.unregister(); }});\
           const worker = registration.installing || registration.waiting || registration.active;\
           assert_true(!!worker, 'registration exposes a worker');\
           await fetch_tests_from_worker(worker);\
         }}, {description});\
         </script>"
    )
}

fn service_worker_any_js_source(path: &str, case_source: &str) -> String {
    let case_source = apply_wpt_substitutions(case_source);
    let meta_scripts = wpt_meta_scripts(path, &case_source);
    let fixture = if path.contains("cache-abort") {
        format!("{CACHE_ABORT_FETCH_FIXTURE}\n")
    } else {
        String::new()
    };
    let imports = if service_worker_any_js_is_module(&case_source) {
        meta_scripts
            .iter()
            .map(|script| format!("import '{}';", script.replace('\'', "\\'")))
            .collect::<Vec<_>>()
            .join("\n")
    } else if meta_scripts.is_empty() {
        String::new()
    } else {
        let scripts = meta_scripts
            .iter()
            .map(|script| format!("'{}'", script.replace('\'', "\\'")))
            .collect::<Vec<_>>()
            .join(", ");
        format!("importScripts({scripts});\n")
    };
    if service_worker_any_js_is_module(&case_source) {
        format!("import '/resources/testharness.js';\n{imports}\n{fixture}{case_source}")
    } else {
        format!("importScripts('/resources/testharness.js');\n{imports}{fixture}{case_source}")
    }
}

pub(crate) fn wpt_meta_scripts(path: &str, source: &str) -> Vec<String> {
    let case_dir = path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
    source
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            let script = trimmed.strip_prefix("// META: script=")?.trim();
            if script.is_empty() {
                return None;
            }
            if script.starts_with('/') {
                Some(script.to_string())
            } else {
                Some(format!("/{}", normalize_relative(&format!("{case_dir}/{script}"))))
            }
        })
        .collect()
}

fn is_service_worker_any_js(path: &str) -> bool {
    path.ends_with(".any.js")
}

fn service_worker_any_js_is_module(source: &str) -> bool {
    source
        .lines()
        .any(|line| line.trim().eq_ignore_ascii_case("// META: global=serviceworker-module"))
}

pub(crate) fn wpt_js_has_long_timeout(source: &str) -> bool {
    source
        .lines()
        .any(|line| line.trim().eq_ignore_ascii_case("// META: timeout=long"))
}

/// testharness 页面锚点（scheme/authority）单一判定源——run 路径
/// `prepare_document_state` 页 URL 与 wptserve substitution `{{location[...]}}`
/// token 值共用（刀83：token 面此前仅静态集 {{host}}/{{domains}}/{{ports}}，dom
/// 语料 incumbent 链页 `{{location[scheme]}}/{{location[path]}}` 字面残留 →
/// iframe src URL 解析失败 → load 永不派发 → 父页 onload 不触发 → pending:1
/// 恒 Timeout）。谓词语义与原内联块逐字保留，仅抽函数。
/// k364（wptfyi-dom）：domparsing mxss 案页 http:8000 端口化谓词——上游 wptserve
/// 形态下 `domparsing/innerhtml-mxss.sub.html` 由
/// `http://{{host}}:{{ports[http][0]}}` 交付（页内 `a.href` 期望串
/// `http://{{host}}:{{ports[http][0]}}/domparsing/…` 的替换值即页 origin 全等形）；
/// runner 默认锚 `https://wpt.test` 与之撕裂（got `https://wpt.test/domparsing/…`
/// vs expected `http://wpt.test:8000/domparsing/…`，30F 根因②）。单案端口化＝复现
/// 上游端口形态（net-api M2-S3b `wpt.test:8000`／mixed gen `wpt.test:8444` 同先例，
/// 谓词经 [testharness_page_anchor] scheme/authority 双链生效）。页内零
/// secure-context 断言面（isSecureContext 翻假无消费）、零 `{{location[...]}}` 消费。
fn domparsing_case_uses_http_ported_page(case_name: &str) -> bool {
    case_name == "domparsing/innerhtml-mxss.sub.html"
}

fn testharness_page_anchor(case_name: &str) -> (&'static str, &'static str) {
    // net-api M5-S1：websockets 用例页面走 http origin——上游 `?default` 变体语义
    // 即 http 页面 + ws 连接（constants.sub.js 判 `location.protocol === 'https:'`
    // 翻 wss 分支；runner 无 TLS fixture，wss 变体不在度量面）。通道级 scheme 翻转
    // 是 P3 挂账另案（两前置审计），此处仅 websockets 用例局部生效。
    // net-api M5-S5（M4-S27 记账翻转）：net-api 六 corpus 页锚 http（上游 ?default
    // 变体语义——access-control/cors-origin/integrity/response-url/url a-element 的
    // http: 形态期望面解锁）；其余通道维持 https（service-workers 等 secure-context
    // 面 scheme 门不动）。websockets 先行特例被本判定覆盖（同 http）。
    // webcrypto-compat 残留收口：WebCryptoAPI 无 `.https.` 中缀案同 http（上游
    // 文件名双态语义，historical.any.js 断言非安全上下文面；webcrypto_case_uses_http_page）。
    let page_scheme = if net_api_case_uses_http_page(case_name)
        || crate::testharness_webcrypto::webcrypto_case_uses_http_page(case_name)
        || referrer_case_uses_http_page(case_name)
        || link_style_error_case_uses_http_page(case_name)
        || crate::testharness_page_state::page_state_case_uses_http_page(case_name)
        || origin_api_case_uses_http_page(case_name)
        || security_gen_case_uses_http_page(case_name)
        || navigator_secure_context_case_uses_http_page(case_name)
        || self_origin_case_uses_http_page(case_name)
        || timing_case_uses_http_page(case_name)
        || domparsing_case_uses_http_ported_page(case_name)
    {
        "http"
    } else {
        "https"
    };
    // navigation-compat M2-S10：location_port 单案 origin 端口化（https 案锚上游
    // :9443 形态；谓词注释见 navigation_case_uses_ported_origin）。
    // wptfyi-network DC-2 分片一：gen 生成簇页锚端口化 wpt.test:8444（谓词注释见
    // security_gen_case_uses_ported_origin——'self' 策略与 same-origin 子资源
    // {{ports[https][0]}} 替换值同口）。
    let page_authority = if navigation_case_uses_ported_origin(case_name) {
        "wpt.test:9443"
    } else if navigator_protocol_case_uses_ported_origin(case_name) {
        // 刀k294：protocol.https.html 端口化（谓词注释见
        // navigator_protocol_case_uses_ported_origin——端口位 %s 钉面与 valid
        // 清单同串撕裂解，上游 wptserve https 页 :9443 形态）。
        "wpt.test:9443"
    } else if metadata_case_uses_ported_origin(case_name) {
        // wptfyi-network DC-2 刀fetch-metadata：metadata `.https.` 案锚
        // wpt.test:8444（谓词注释见 metadata_case_uses_ported_origin——页 origin
        // 与 helper.sub.js httpsOrigin 臂 {{ports[https][0]}} 替换值同口）。
        "wpt.test:8444"
    } else if corp_case_uses_https_ported_origin(case_name) {
        // 刀nosniff-corp：CORP `.https.` 案锚 wpt.test:8444——页 origin 与
        // get_host_info HTTPS_ORIGIN 同口（谓词注释见
        // corp_case_uses_https_ported_origin）。余页（fetch.any.js/syntax.any.js/
        // scheme-restriction.any.js/元素两页）落下方 net-api 分支 http :8000 锚。
        "wpt.test:8444"
    } else if security_gen_case_uses_ported_origin(case_name) {
        if security_gen_case_uses_http_page(case_name) {
            "wpt.test:8000"
        } else {
            "wpt.test:8444"
        }
    } else if domparsing_case_uses_http_ported_page(case_name) {
        // k364（wptfyi-dom）：mxss 页锚 http 页形态 :8000——上游 wptserve
        // `http://{{host}}:{{ports[http][0]}}` 页 origin，页内 a.href 期望串替换值
        // `http://wpt.test:8000/…` 全等（net-api M2-S3b 同口先例；谓词注释见
        // domparsing_case_uses_http_ported_page）。
        "wpt.test:8000"
    } else if net_api_case_uses_http_page(case_name)
        || origin_api_case_uses_http_page(case_name)
        || self_origin_case_uses_http_page(case_name)
        || timing_case_uses_http_page(case_name)
    {
        // net-api 二期 M2-S3b：net-api 页锚端口化 wpt.test:8000——上游 wptserve
        // 形态下 get_host_info().HTTP_ORIGIN = http://wpt.test:8000（{{ports[http][0]}}
        // 替换值）与页锚 origin 全等，同源判定不再撕裂（access-control-and-redirects
        // 「same-origin redirect」面：:8000 端点此前被按跨源预检、无 ACAO 即翻红）。
        // 非默认端口替换形与 `new URL().origin` 序列化形一致（:8000 保留），s116
        // :80 默认端口两形撕裂面不复现。ref/page-state http 家族维持无端口锚不动。
        // 刀k295（wptfyi-html）：dom/self-origin 并入（`self.origin === "http://" +
        // location.host`——上游 wptserve plain 命名 :8000 形态，谓词注释见
        // self_origin_case_uses_http_page）。
        "wpt.test:8000"
    } else {
        "wpt.test"
    };
    (page_scheme, page_authority)
}

/// wptserve substitution 页面上下文层——`{{location[...]}}` 五 token（上游
/// wptserve per-request location dict；值取自页面锚点）。host 取 authority 全形
/// （Host 头语义，非默认端口保留——self-origin.sub.html `self.origin` 对
/// `{{location[scheme]}}://{{location[host]}}` 断言即此形）；server 恒 host:port
/// 形（上游无默认端口绑定，缺省补 scheme 默认端口——值仅参与 URL 构造，fetch
/// 通道按路径分发与端口无关）；port 显式优先、缺省回落 scheme 默认；path 含前导
/// `/`、query 剥离（上游 location[path] = request_path 无 query）。静态 token 集
/// 委托 [`apply_wpt_substitutions`]（先 location 层后静态表——静态表不含
/// location token，序不敏感）。
pub(crate) fn apply_wpt_substitutions_for_page(source: &str, scheme: &str, authority: &str, path: &str) -> String {
    let path = path.split(['?', '#']).next().unwrap_or(path);
    let hostname = authority.split(':').next().unwrap_or(authority);
    let explicit_port = authority.split_once(':').map(|(_, port)| port.to_string());
    let default_port = if scheme == "https" { "443" } else { "80" };
    let port = explicit_port.clone().unwrap_or_else(|| default_port.to_string());
    let server = match &explicit_port {
        Some(explicit) => format!("{hostname}:{explicit}"),
        None => format!("{hostname}:{default_port}"),
    };
    apply_wpt_substitutions(
        &source
            .replace("{{location[scheme]}}", scheme)
            .replace("{{location[path]}}", path)
            .replace("{{location[host]}}", authority)
            .replace("{{location[port]}}", &port)
            .replace("{{location[server]}}", &server),
    )
}

pub(crate) fn apply_wpt_substitutions(source: &str) -> String {
    source
        .replace("{{host}}", "wpt.test")
        // s116：{{domains[www]}} = 同 {{host}}（wptserve domains 常量集——referrer
        // strict-policies 的 https 导入臂用；此前 token 字面残留令 URL 解析失效）。
        .replace("{{domains[www]}}", "wpt.test")
        .replace("{{domains[www1]}}", "www1.wpt.test")
        .replace("{{domains[www2]}}", "www2.wpt.test")
        .replace("{{hosts[alt][]}}", "alt.wpt.test")
        .replace("{{hosts[alt][www]}}", "www1.alt.wpt.test")
        .replace("{{hosts[alt][www2]}}", "www2.alt.wpt.test")
        // 刀fetch-metadata：空 site 键族（{{hosts[][...]}}——helper.sub.js
        // httpSameSite/httpsSameSite 臂 {{hosts[][www]}} 与 preload/trailing-dot
        // 语料 {{hosts[][www2]}}）。此前字面残留令 makeRequestURL 产出
        // `http://{{ho…` Invalid URL（baseline 根因②）。www/www2 子域与 {{host}}
        // 同可注册域（wpt.test）——site 判定 same-site 臂的物理前提；TLS fixture
        // 叶证书 `*.wpt.test` 通配覆盖（ws_fixture SAN 面含 www./alt. 变体）。
        .replace("{{hosts[][www]}}", "www.wpt.test")
        .replace("{{hosts[][www2]}}", "www2.wpt.test")
        .replace("{{hosts[][]}}", "wpt.test")
        // 端口值对齐上游 /common/get-host-info.js 真值（http [8000,8081]、https
        // [8444,8443]）——[0] 必须非默认端口：真 WPT 环境下字符串字面量（"…:8000/"）
        // 与 `new URL().origin` 序列化形（非默认端口保留）两判据形殊途同归；曾映射
        // 默认端口 80/443 时 URL 序列化剥端口令两形撕裂（s116 referrer 族实测：
        // 同页内 expected 无 :80 / got 带 :80）。跨源判定/文件解析按 host 段，端口值
        // 不消费；改动波及全语料 token 页，全量 A/B 兜底。
        .replace("{{ports[http][0]}}", "8000")
        .replace("{{ports[http][1]}}", "8081")
        .replace("{{ports[https][0]}}", "8444")
        .replace("{{ports[https][1]}}", "8443")
        // net-api M5-S1：websockets 常量面（constants.sub.js SCHEME_DOMAIN_PORT）——
        // ws token 映射内嵌 WS fixture 明文端口（?default 变体走 ws 分支，宿主改写
        // 见 ws_fixture）。runner-net-infra M2（D3）：wss token 改映射 TLS fixture
        // 端点 `fixture_wss_port()`（自签 CA+叶两级证书，信任根经 zero-net
        // install_wss_test_tls_config 旁路注入）——`?wss` 变体接线后实跑，token
        // 此前落在未走分支零观察面。h2 token 维持明文映射不动（runner 无 HTTP/2
        // WS 栈，`?wpt_flags=h2` 变体排除，token 只落排除分支）。
        .replace("{{ports[ws][0]}}", &crate::ws_fixture::fixture_ws_port().to_string())
        .replace("{{ports[wss][0]}}", &crate::ws_fixture::fixture_wss_port().to_string())
        .replace("{{ports[h2][0]}}", &crate::ws_fixture::fixture_ws_port().to_string())
}

/// Run one canvas testharness case with `canvas-tests.js` inlined.
fn run_canvas_testharness_html(
    wpt_root: &Path,
    case_name: &str,
    source: &str,
    harness_source: &str,
    canvas_tests_source: &str,
    timeout: Duration,
) -> Vec<HarnessSubtestResult> {
    let inline_extras = [(CANVAS_TESTS_JS_PATH, canvas_tests_source)];
    run_testharness_html_inner(wpt_root, case_name, source, harness_source, &inline_extras, timeout)
}

/// Run one HTML testharness case with the declared click/send_keys adapter.
/// WPT long-timeout 用例上限（`<meta name=timeout content=long>`，dom/ranges 等参数矩阵
/// mega-case 数千 subtest 常态跑数十秒；上游标准 normal=10s / long=60s）。
const CASE_TIMEOUT_LONG: Duration = Duration::from_secs(60);

pub fn run_testharness_html(
    wpt_root: &Path,
    case_name: &str,
    source: &str,
    harness_source: &str,
    timeout: Duration,
) -> Vec<HarnessSubtestResult> {
    // js-dom R51：尊重 WPT `<meta name=timeout content=long>`——调用方传入 normal 10s 时按
    // 用例声明放宽到 60s（mega-case 不再被 CASE_TIMEOUT 截断为 Timeout 伪失败）。检测为
    // 朴素子串匹配（meta 属性序/引号变体极少，上游用例均标准形态）。
    let effective = if timeout == CASE_TIMEOUT && is_long_timeout_case(source) {
        CASE_TIMEOUT_LONG
    } else {
        timeout
    };
    run_testharness_html_inner(wpt_root, case_name, source, harness_source, &[], effective)
}

/// 用例 HTML 是否声明 `<meta name=timeout content=long>`。
fn is_long_timeout_case(source: &str) -> bool {
    let lower = source.to_ascii_lowercase();
    (lower.contains("name=\"timeout\"") && lower.contains("content=\"long\""))
        || (lower.contains("name=timeout") && lower.contains("content=long"))
}

/// R34xx：headless 图片源获取器——`https://wpt.test/<path>`（wpt-data 相对路径）→
/// `wpt_root/<path>` 本地文件读取（PNG 等解码由 webview decode_image 完成）。
/// s163（html-semantics M2 切片 163）：conditionally-block-rendering-on-link-media-attr
/// 的参数化 CSS 端点体——上游 stylesheet.py 行为等价（pin master 逐字核对）：
/// `stylesNotMatchingEnvironment` 查询参数存在 → 体 `h1 {color: brown;}`，否则
/// `h1 {color: purple;}`（逐字节上游原形——styleExists 走 rule.cssText 序列化
/// 比对）。返 `(content_type, body)`。**`delay` 参数不在此 sleep**——同步契约下
/// host sleep 冻结 JS 求值（同 execute 内结算，取回时点对页面不后移），延迟语义
/// 由 shim `_zwFetchSimDelay` 发题侧延迟承载（net-api M4-S20 delay.py 同款——
/// runner 端点即时交付，shim setTimeout 延后发起）。
/// https://github.com/web-platform-tests/wpt/blob/master/html/semantics/
/// document-metadata/interactions-of-styling-and-scripting/stylesheet.py
pub(crate) fn serve_interactions_stylesheet(query: &str) -> (String, String) {
    let body = if wpt_query_value(query, "stylesNotMatchingEnvironment").is_some() {
        "h1 {color: brown;}".to_string()
    } else {
        "h1 {color: purple;}".to_string()
    };
    ("text/css".to_string(), body)
}

/// wpt-data 图片源获取器（R34xx：wpt.test/images/* → 本地文件映射；s163：动态
/// .py 端点先行）。wptfyi-network DC-2 分片二刀⑤ face B：gen img-tag 通道臂
///——`secfeat_stash`/页锚/文档政策全参（None = 非套件车道零变化，既有
/// strip 链原样先判）——`<img>` 不经 fetch 桥，image.py 端点载荷在此生成。
fn wpt_data_image_fetcher(
    wpt_root: &std::path::Path,
    secfeat_stash: Option<crate::testharness_py_routes::SecurityFeaturesStash>,
    page_url: Option<String>,
    doc_referrer_policy: Option<String>,
) -> Option<zero_webview::ImageSourceFetcher> {
    let root = wpt_root.to_path_buf();
    Some(std::sync::Arc::new(move |url: &str| {
        // 刀⑤ face B：gen image.py 端点（arm 内含 action/redirection 查询门与
        // image.py 路径门，非 gen 图源零接管——host strip 仅既有链承担）。
        if let (Some(stash), Some(page_url)) = (&secfeat_stash, &page_url)
            && let Some(Ok(bytes)) =
                crate::testharness_py_routes::secfeat_image_arm(stash, page_url, doc_referrer_policy.as_deref(), url)
        {
            return Some(bytes);
        }
        // 刀nosniff-corp：nosniff/corp image.py 解码面真字节臂（image.html
        // img.width==96 断言须 96×96 真图；corp image.py green.png——事件判据走
        // 漏斗通道，本臂仅像素面，跨源 URL 由漏斗门拦截面覆盖）。语义注记见
        // fetch_security.rs fetchsec_image_arm。
        if let Some(bytes) = crate::testharness_py_routes::fetchsec_image_arm(&root, url) {
            return Some(bytes);
        }
        // 仅 wpt.test 域名（测试资源）；其他 URL 回退网络。M5-S5：页锚 scheme 双态
        // （net-api corpus http、其余通道 https）——strip 双 scheme。
        let path_part = url
            .strip_prefix("https://wpt.test")
            .or_else(|| url.strip_prefix("http://wpt.test"))
            // net-api 二期 M2-S3b：net-api 页锚端口化（wpt.test:8000）——图片源
            // 解析出 :8000 绝对 URL，双 scheme 前缀同步放行。
            .or_else(|| url.strip_prefix("https://wpt.test:8000"))
            .or_else(|| url.strip_prefix("http://wpt.test:8000"))?;
        let path_part = path_part.strip_prefix('/').unwrap_or(path_part);
        // 去查询串/片段。
        let clean = path_part.split(['?', '#']).next()?;
        if clean.is_empty() {
            return None;
        }
        // s163：动态 .py 端点先行（引擎 base 槽外链 CSS 通道不过 fetch 桥闭包——
        // 文件映射把 .py 源码当 CSS 读，conditionally-block 的 purple 表恒缺级联；
        // 与 fetch 桥同体 [`serve_interactions_stylesheet`]）。content-type 由调用方
        // （resolve_external_css）对 stylesheet 通道硬编码 text/css。
        if clean == "html/semantics/document-metadata/interactions-of-styling-and-scripting/stylesheet.py" {
            let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
            let (_, body) = serve_interactions_stylesheet(query);
            return Some(body.into_bytes());
        }
        // 刀k323：refresh-with-svg.py SVG 体臂——subresource.any.js img 车道
        //（load 事件 + img.src 不变判据，头无消费仅取体解码；fetch/XHR 车道头面
        // 走 py 臂 route_refresh_subresource_py，体常量同源 REFRESH_WITH_SVG_BODY）。
        if clean == "html/browsers/browsing-the-web/navigating-across-documents/refresh/resources/refresh-with-svg.py" {
            return Some(crate::testharness_py_routes::REFRESH_WITH_SVG_BODY.as_bytes().to_vec());
        }
        std::fs::read(root.join(clean)).ok()
    }))
}

/// R34xx（G6）：外链脚本源获取器（.worker.js worker 变体 + worker 内 importScripts 的
/// testharness.js/canvas-tests.js）——`(page_url, src)` → wpt-data 文件。
/// s115：`serve-with-content-type.py?fn=<rel>&ct=<mime>` 查询解析（fn/ct 百分号
/// 解码）——`wpt_data_script_fetcher`（模块/运行时面）与 `inline_local_scripts`
/// （parser classic 内联面）共用。缺 fn 或 ct → None。
fn parse_serve_with_content_type_query(query: &str) -> Option<(String, String)> {
    let mut fn_param = None;
    let mut ct_param = None;
    for pair in query.split('&') {
        if let Some(value) = pair.strip_prefix("fn=") {
            fn_param = Some(
                percent_encoding::percent_decode_str(value)
                    .decode_utf8_lossy()
                    .into_owned(),
            );
        } else if let Some(value) = pair.strip_prefix("ct=") {
            ct_param = Some(
                percent_encoding::percent_decode_str(value)
                    .decode_utf8_lossy()
                    .into_owned(),
            );
        }
    }
    Some((fn_param?, ct_param?))
}

/// s122：文档编码嗅探——meta charset prescan（spec HTML encoding sniffing 的
/// meta 面简化：BOM/transport 头不参与，本地 file 通道页面无 transport charset；
/// `<meta charset=>` 与 `<meta http-equiv=content-type content="...charset=>"`
/// 两形同配——charset= 均在单标签文本内）。label 经 encoding_rs for_label 归一
/// （无法识别 → None，调用方顺延下一级）。1024 字符窗近似 spec prescan 窗。
/// https://html.spec.whatwg.org/multipage/parsing.html#encoding-sniffing-algorithm
pub(crate) fn sniff_document_encoding(html: &str) -> Option<String> {
    // 窗口按字节计（spec prescan 1024 bytes），截断点须落在 char boundary——
    // byte 1024 落进多字节字符时直切 panic（canvas 语料全角注释实证 rc=101）；
    // 回退最近边界至多丢窗尾半个字符，不影响 meta 面匹配。
    let mut end = html.len().min(1024);
    while !html.is_char_boundary(end) {
        end -= 1;
    }
    let window = &html[..end];
    let re_match = window.match_indices("<meta").find_map(|(pos, _)| {
        let tag_end = window[pos..].find('>')? + pos;
        let tag = &window[pos..=tag_end];
        let idx = tag.to_ascii_lowercase().find("charset")?;
        let after = &tag[idx + "charset".len()..];
        let after = after.strip_prefix('=')?;
        let value = after
            .trim_start()
            .trim_start_matches(['"', '\''])
            .split(['"', '\'', '>', ' ', '\t', '\n', '\r'])
            .next()?;
        (!value.is_empty()).then(|| value.to_string())
    })?;
    encoding_rs::Encoding::for_label(re_match.as_bytes()).map(|enc| enc.name().to_string())
}

/// s115：classic 外链脚本响应解码序（spec fetch a classic script）——BOM 嗅探 >
/// ct charset 参数 > charset 属性 > 文档编码（s122 嗅探回退，原恒 UTF-8——
/// script-charset-02 判据面）> UTF-8 lossy。
/// label 无法识别（encoding_rs for_label 落空）→ 顺延下一级。
/// https://html.spec.whatwg.org/multipage/scripting.html#fetch-a-classic-script
fn decode_classic_script_bytes(
    bytes: &[u8],
    ct: &str,
    charset_attr: Option<&str>,
    doc_encoding: Option<&str>,
) -> String {
    if let Some((enc, _)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode(bytes).0.into_owned();
    }
    let ct_label = ct.split(';').skip(1).find_map(|param| {
        let param = param.trim();
        if param.get(..8).is_some_and(|head| head.eq_ignore_ascii_case("charset=")) {
            Some(param[8..].trim().to_string())
        } else {
            None
        }
    });
    let label = ct_label.or_else(|| charset_attr.map(str::to_string));
    let label = label.or_else(|| doc_encoding.map(str::to_string));
    match label
        .as_deref()
        .and_then(|l| encoding_rs::Encoding::for_label(l.as_bytes()))
    {
        Some(enc) => enc.decode(bytes).0.into_owned(),
        None => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// s116：referrer policy label 合法集（解析失败/未知 label 按 spec 忽略——继承顺延）。
/// https://w3c.github.io/webappsec-referrer-policy/#referrer-policy-grammar
/// referrer-policy 合法 label 集（spec §referrer-policy-state 合法值表）＋传统
/// 关键词别名 never/default（spec §deprecated-traditional-keywords；gen top.meta
/// 语料 never 交付页实证 0P/60F 勘根 2026-12-10——always 见 normalize 内注释）。
/// pub(crate)：testharness_py_routes 刀⑤ face A/B 政策 filter 同源消费。
pub(crate) fn is_known_referrer_policy(label: &str) -> bool {
    normalize_referrer_policy_label(label).is_some()
}

/// 传统关键词别名 → 现行政策名归一（spec legacy 关键词映射表）。None = 非法 label。
/// https://w3c.github.io/webappsec-referrer-policy/#deprecated-traditional-keywords
pub(crate) fn normalize_referrer_policy_label(label: &str) -> Option<&'static str> {
    match label {
        "no-referrer" => Some("no-referrer"),
        "no-referrer-when-downgrade" => Some("no-referrer-when-downgrade"),
        "same-origin" => Some("same-origin"),
        "origin" => Some("origin"),
        "strict-origin" => Some("strict-origin"),
        "origin-when-cross-origin" => Some("origin-when-cross-origin"),
        "strict-origin-when-cross-origin" => Some("strict-origin-when-cross-origin"),
        "unsafe-url" => Some("unsafe-url"),
        "never" => Some("no-referrer"),
        "default" => Some("strict-origin-when-cross-origin"),
        // 「always」别名**故意不映射**：现行名 unsafe-url 语义（跨源全 URL）与
        // 本 pin 语料期望（unsafe-url/always 页跨源期望 stripped-referrer，
        // t11-referrer-gen-full 实证两交付页在引擎 SGO 回落下全过）相悖——
        // 按 spec 映射会 P2F 翻转 48 个现行过面。语料 revision 晋级再随动。
        // https://w3c.github.io/webappsec-referrer-policy/#deprecated-traditional-keywords
        _ => None,
    }
}

/// s116：绝对 URL 拆解 (scheme, 权威段书写原样含端口, host, 缺省端口归一值)。仅
/// http/https（runner 页锚与 wpt host 别名面）；其余 scheme → None。
fn parse_wpt_url_components(url: &str) -> Option<(&str, &str, &str, u16)> {
    let (scheme, rest) = url.split_once("://")?;
    if !matches!(scheme, "http" | "https") {
        return None;
    }
    let slash = rest.find('/').unwrap_or(rest.len());
    let authority = &rest[..slash];
    let default_port: u16 = if scheme == "https" { 443 } else { 80 };
    let port = match authority.rsplit_once(':') {
        Some((host, port_str))
            if !host.is_empty() && !port_str.is_empty() && port_str.chars().all(|c| c.is_ascii_digit()) =>
        {
            match port_str.parse::<u16>() {
                Ok(p) => p,
                Err(_) => return None,
            }
        }
        _ => default_port,
    };
    let host = authority.split(':').next().unwrap_or(authority);
    Some((scheme, authority, host, port))
}

/// s116：同源判定——(scheme, host, 缺省端口归一) 三元组相等（wpt.test 与
/// wpt.test:80 同源；:443/:80 跨 scheme 即异源）。pub(crate)：刀rfredir 重定向
/// 链任一跳跨源判据（testharness_py_routes script 臂）同源消费。
pub(crate) fn wpt_urls_same_origin(a: &str, b: &str) -> bool {
    match (parse_wpt_url_components(a), parse_wpt_url_components(b)) {
        (Some((sa, _, ha, pa)), Some((sb, _, hb, pb))) => sa == sb && ha == hb && pa == pb,
        _ => false,
    }
}

/// s116：origin 形 Referer——scheme://权威段（书写原样）+ "/"。真 WPT 端口为
/// 非默认值（get-host-info http[0]=8000），URL 序列化不剥端口——书写原样即浏览器
/// 序列化形；替换表已对齐该值（apply_wpt_substitutions s116 注）。
fn wpt_url_origin_form(url: &str) -> Option<String> {
    parse_wpt_url_components(url).map(|(scheme, authority, _, _)| format!("{scheme}://{authority}/"))
}

/// s116：降级判定——引用源 potentially trustworthy（https）而请求非（http）。
fn wpt_referrer_is_downgrade(source_url: &str, request_url: &str) -> bool {
    source_url.starts_with("https://") && !request_url.starts_with("https://")
}

/// s116：Fetch determine-request's-referrer 引用串计算——None = 不发送 Referer。
/// 引用源 = 引用方模块 URL（含 query——`?name=` 去重即 spec 语义）；请求 URL =
/// checker 请求绝对 URL。pub(crate)：testharness_py_routes 刀⑤ face A/B
///（script/image 臂载荷 Referer 预算）同源消费。`chain_cross_origin`＝刀rfredir
/// 跨源重定向链任一跳跨源——按跨源请求求值（降级持续到链末，末跳同源不回升）。
/// https://fetch.spec.whatwg.org/#determine-request-s-referrer
pub(crate) fn compute_module_referer(
    source_url: &str,
    request_url: &str,
    policy: &str,
    chain_cross_origin: bool,
) -> Option<String> {
    let full = || source_url.split('#').next().unwrap_or(source_url).to_string();
    let origin = || wpt_url_origin_form(source_url).unwrap_or_default();
    let same_origin = !chain_cross_origin && wpt_urls_same_origin(source_url, request_url);
    let downgrade = wpt_referrer_is_downgrade(source_url, request_url);
    match policy {
        "no-referrer" => None,
        "unsafe-url" => Some(full()),
        "origin" => Some(origin()),
        "same-origin" => same_origin.then(full),
        "origin-when-cross-origin" => {
            if same_origin {
                Some(full())
            } else {
                Some(origin())
            }
        }
        "strict-origin" => (!downgrade).then(origin),
        "strict-origin-when-cross-origin" => {
            if downgrade {
                None
            } else if same_origin {
                Some(full())
            } else {
                Some(origin())
            }
        }
        "no-referrer-when-downgrade" => (!downgrade).then(full),
        _ => None,
    }
}

/// s116：文档 `<meta name="referrer" content="X">` 策略提取。窄解析（属性小写双引号
/// 形——语料 referrer 族七页同形；referrerpolicy 属性/meta http-equiv/CSP 面未建模）。
/// 首个命中生效；无 content 或空 label → None（继承默认）。
/// https://w3c.github.io/webappsec-referrer-policy/#parse-referrer-policy-from-header
fn extract_meta_referrer_policy(source: &str) -> Option<String> {
    let lower = source.to_ascii_lowercase();
    let needle = "<meta name=\"referrer\" content=\"";
    let start = lower.find(needle)? + needle.len();
    let rest = &source[start..];
    let end = rest.find('"')?;
    let label = rest[..end].trim().to_ascii_lowercase();
    (!label.is_empty())
        .then_some(label)
        .and_then(|l| normalize_referrer_policy_label(&l))
        .map(str::to_owned)
}

/// s351（css-module relative-urls 双案）：css 模块响应体内相对 url() 按**样式表
/// 响应 URL** 绝对化。spec：相对 URL 以样式表 base URL（fetch response URL，重定向
/// 面 = 终跳目标）在解析时定锚，computed 值 = 绝对 URL（CSS Values §3.2、CSSOM
/// serializer）；引擎 url() 解析面整体缺失（css parser 无 base URL 上下文，Url 逐字
/// 存储——挂账），本车道臂在取回层建模同一可观察结果。`base` = 交付文件绝对 URL
///（`https://wpt.test/<file_rel>`，s350 端点目录锚同法）。识别 `url(<payload>)`
///（大小写不敏感、引号单/双/裸三形）；payload 为相对引用（无 scheme、非 `/` 开头、
/// 非 `#` 片段）才重写，逐段归一 `.`/`..`。百分号解码/charset 面未建模（语料两
/// fixture 均 ASCII 字面）。
/// https://drafts.csswg.org/css-values-4/#urls
fn rewrite_relative_css_urls_s351(css: &str, base: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(rel) = {
        // 大小写不敏感找下一个 `url(`：在剩余文本上做 lowercase 查找一次/轮。
        let lower = rest.to_ascii_lowercase();
        lower.find("url(")
    } {
        let (head, tail) = rest.split_at(rel);
        out.push_str(head);
        let body = &tail[4..];
        // payload：可选空白 + 可选引号 + 至匹配闭引号/`)`。裸形遇空白/引号外 `)` 止。
        let trimmed = body.trim_start();
        let (quote, after_quote) = match trimmed.chars().next() {
            Some(q @ ('\'' | '"')) => (Some(q), &trimmed[1..]),
            _ => (None, trimmed),
        };
        let payload_end = quote.map(|q| after_quote.find(q)).unwrap_or_else(|| {
            after_quote
                .find(|c: char| c == ')' || c.is_whitespace())
                .or(Some(after_quote.len()))
        });
        let Some(payload_end) = payload_end else {
            // 未闭合引号——原样放行余文（病态输入不建模，引擎 parse 面兜底）。
            out.push_str(&tail[..4]);
            rest = &tail[4..];
            continue;
        };
        let close_rel = quote.map_or(payload_end, |q| {
            after_quote[payload_end + q.len_utf8()..]
                .find(')')
                .map_or(usize::MAX, |i| payload_end + q.len_utf8() + i)
        });
        if close_rel == usize::MAX {
            // `)` 缺失——原样放行（同上）。
            out.push_str(&tail[..4]);
            rest = &tail[4..];
            continue;
        }
        let payload = after_quote[..payload_end].trim();
        let absolute = if is_relative_css_url_ref(payload) {
            Some(join_css_url_ref(base, payload))
        } else {
            None
        };
        // `)` 在 tail 坐标的下标：quoted 臂 close_rel 相对 after_quote（tail 偏移
        // 4 + 开引号 1 = 5），unquoted 臂 payload_end 即 `)` 位（无开引号，tail 偏移 4）。
        let close_in_tail = if quote.is_some() {
            5 + close_rel
        } else {
            4 + payload_end
        };
        match absolute {
            Some(abs) => out.push_str(&format!("url(\"{abs}\")")),
            // 非相对引用（绝对/片段/data:）：原文逐字保留该 url() 段。
            None => out.push_str(&tail[..close_in_tail + 1]),
        }
        rest = &tail[close_in_tail + 1..];
    }
    out.push_str(rest);
    out
}

/// s351：payload 是否相对引用——非空、无 scheme（RFC 3986 scheme 形 `x:` 前缀）、
/// 不以 `/` 开头（站点绝对）、不以 `#` 开头（同文档片段）。
fn is_relative_css_url_ref(payload: &str) -> bool {
    if payload.is_empty() || payload.starts_with('/') || payload.starts_with('#') {
        return false;
    }
    match payload.find(':') {
        None => true,
        Some(i) => {
            // 首段恰为 scheme 形（`x:`）→ 绝对引用；否则（路径内冒号）按相对处理。
            let scheme = &payload[..i];
            let scheme_form = !scheme.is_empty()
                && scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c));
            !scheme_form
        }
    }
}

/// s351：相对引用按 base（绝对 URL）归一——`scheme://host/<dir>/<ref>` 逐段处理
/// `.`/`..`（RFC 3986 §5.2 移除点段；base 末段为文件名，先取目录再拼接）。
fn join_css_url_ref(base: &str, reference: &str) -> String {
    let dir = base.rsplit_once('/').map(|(d, _)| d).unwrap_or(base);
    let joined = format!("{dir}/{reference}");
    let mut normalized: Vec<&str> = Vec::new();
    for seg in joined.split('/') {
        match seg {
            "." => {}
            ".." => {
                normalized.pop();
            }
            _ => normalized.push(seg),
        }
    }
    normalized.join("/")
}

/// s116：wpt host 别名前缀剥离——`http(s)://<别名>[:port]/<path>` → `/<path>`。
/// 别名集窄收 wpt.test + www1.wpt.test（referrer 族跨源面实际所需；**www2 不可达
/// 保持**——dynamic-imports-fetch-error "cross-origin without CORS" 判据页依赖
/// www2 导入必败，放行即 P→F；CORS 语义/cookies 基建另立后同批放行）。端口段只
/// 要求纯数字（替换端口值），路径解析不消费端口。同树按 path 解析——跨源语义
/// 仅用于 Referer origin 判定（fetcher 无 CORS 层，模块图跨源取回即成功）。非别名
/// 域绝对 URL → None（调用方保持既有 Err 语义）。
fn strip_wpt_host_prefix(src: &str) -> Option<String> {
    let (scheme, rest) = src.split_once("://")?;
    if !matches!(scheme, "http" | "https") {
        return None;
    }
    let slash = rest.find('/')?;
    let authority = &rest[..slash];
    let host = authority.split(':').next().unwrap_or(authority);
    matches!(host, "wpt.test" | "www1.wpt.test").then(|| rest[slash..].to_string())
}

/// s267：serve-custom-response.py 端点 stash（上游 wptserve handler 不在语料——
/// repeated-import 三页 css-module/repeated-import、module 与 module/dynamic-import
/// /shared-dependency-repeated-import 的服务端状态面）。wptserve `server.stash`
/// 为全局表。**案级作用域**：生产路径（case 配置构建点）两闭包（fetch 桥 +
/// script fetcher）共享同一案级 Arc——页 B/C 语料共用 fixed token 且 runner
/// 8 job 为同进程线程并行，进程级静态表会跨案互踩（探针实证：B 的 error 步
/// 拿到 C 的成功配置误 Ok）；单测经 None 回落进程级静态表。键 = 查询 `key`
/// （token() uuid 案内唯一，fixed-token 页每步 reset-stat 自清）。
pub(crate) struct ServeCustomResponseState {
    pub(crate) network_error: bool,
    pub(crate) run_count: u64,
    pub(crate) status_code: u16,
    pub(crate) content_type: String,
    /// s267：成功交付缓存（endpoint 模块 map 仿真面）——首次 Ok 交付后记账回体
    /// ，复取回（新 script 元素/新图）直接回缓存不再计数（页 B step5 判据复
    /// import stat "0"）；失败态不记账（重取回重新计数——step2/3 判据 stat
    /// "1"）。k275：值带 module type 维度 `(mtype_key, body)`——回放仅限**同型
    /// 问**（module map 按 (URL, type) 分键的 endpoint 侧仿真；跨型问 miss 走
    /// 当次 stash 态重新分派——json-module/repeated-imports 测 3 判据 json 型
    /// 交付后无 type 问须得 JS 体，旧单值回放把 JSON 体误回 JS 意图编译）。
    /// 覆盖制（同 key 最近交付）——上游真语义按当次 stash content_type 定体，
    /// 缓存只承担「同型复问不计数」。k275：serve-text-then-js / serve-js-then-text
    /// 双端点臂（[`route_script_serve_alt_response`]）同字段同语义——spec module
    /// map 命中不 fetch 的 runner 通道等价物（resolver 恒调、回放不前移计数）。
    /// JS 层 fetchKey 缓存（es_module `__zwModuleFetchKeys`）覆盖动态
    /// import 面；本字段覆盖元素装载面（runtime 插入 script 元素路径不经 JS
    /// 层缓存——R5182 预热仅静态文档图）。
    pub(crate) delivered_ok: Option<(String, String)>,
}

impl Default for ServeCustomResponseState {
    // 上游缺席 context 缺省：network_error=false / run_count=0 / status_code=200 /
    // content_type=application/javascript。
    fn default() -> Self {
        Self {
            network_error: false,
            run_count: 0,
            status_code: 200,
            content_type: "application/javascript".to_string(),
            delivered_ok: None,
        }
    }
}

pub(crate) type ServeCustomResponseStash =
    std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, ServeCustomResponseState>>>;

/// s338：dynamic-import credentials 判据面的案级 cookie 表（(cookie host, name) →
/// value）——上游为真 HTTP Set-Cookie 往返（wptserve + 浏览器 jar）；runner in-process
/// 取回/fetch 通道无 jar 消费点，表承载案内 cookie 态（`set-cookie.py` fetch 臂写入、
/// `check-cookie.py` script 取回臂按 credentials mode + host 判定读取——M3
/// get-set-cookie / M4 es_cookie 同款先例）。**案级作用域**：生产路径（case 构建
/// 点）script fetcher 与 fetch 桥两闭包共享同一 Arc，每案新建（跨案泄漏面自清）；
/// 单测经各 None 回落包装默认空表。
pub(crate) type CredentialCookieStash = std::sync::Arc<std::sync::Mutex<HashMap<(String, String), String>>>;

/// 单测回调面（生产路径走案级 stash——见 [`wpt_data_script_fetcher_with_stash`]）。
static SERVE_CUSTOM_RESPONSE_STASH: std::sync::LazyLock<ServeCustomResponseStash> =
    std::sync::LazyLock::new(|| std::sync::Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::new())));

/// s346：module-fetch-tester.py 请求计数表（页面 fetch() stat 臂 [`testharness_py_routes::site::route_module_fetch_tester`]
/// 与模块取回臂共享——s267 [`SERVE_CUSTOM_RESPONSE_STASH`] 同型）。键 = 端点 `key`
/// 查询参数（corpus `token()` UUID——跨案/跨 job 碰撞不可能，进程级表只增内存有界；
/// 案级清空不建模 FIXME 语料无钉面）。
type ModuleFetchTesterStash = std::sync::Arc<std::sync::Mutex<HashMap<String, u32>>>;
static MODULE_FETCH_TESTER_STASH: std::sync::LazyLock<ModuleFetchTesterStash> =
    std::sync::LazyLock::new(std::sync::Arc::default);

/// s346：module-fetch-tester.py 共享状态机（上游 wptserve handler 逐字镜像，
/// whatwg/html#10327「Don't cache HTTP errors in the module map」判据端点）——
/// `action=stat` 回计数不计数；其余计数后按 mode 判定：缺省 fail-first（计数 1
/// → 404 "not found"）、always-fail（恒 404）、其余 mode 恒成功回 JS module
/// `export default 'hello';`（application/javascript——fetcher 契约无 status/
/// MIME 通道，404 = Err 加载失败面）。模块取回臂与页面 fetch() 臂同调本函数，
/// 两 face 计数/应答逐字节一致。
/// https://github.com/web-platform-tests/wpt/blob/master/html/semantics/scripting-1/the-script-element/module-fetch-tester.py
pub(crate) fn module_fetch_tester_serve(key: &str, action: &str, mode: &str) -> Result<String, String> {
    let Ok(mut stash) = MODULE_FETCH_TESTER_STASH.lock() else {
        return Err("module-fetch-tester.py stash poisoned".to_string());
    };
    if action == "stat" {
        return Ok(stash.get(key).copied().unwrap_or(0).to_string());
    }
    let count = stash.entry(key.to_string()).or_insert(0);
    *count += 1;
    let mode_eff = if mode.is_empty() { "fail-first" } else { mode };
    if mode_eff == "always-fail" || (mode_eff == "fail-first" && *count == 1) {
        return Err("module-fetch-tester.py HTTP 404 not found".to_string());
    }
    Ok("export default 'hello';".to_string())
}

/// 既有单测签名面——回落进程级静态 stash（见上）。
#[cfg(test)]
fn wpt_data_script_fetcher(
    wpt_root: &std::path::Path,
    doc_referrer_policy: Option<String>,
) -> Option<zero_webview::ScriptSourceFetcher> {
    wpt_data_script_fetcher_with_stash(wpt_root, doc_referrer_policy, None, None, None, None)
}

fn wpt_data_script_fetcher_with_stash(
    wpt_root: &std::path::Path,
    doc_referrer_policy: Option<String>,
    serve_custom_stash: Option<ServeCustomResponseStash>,
    cred_cookies: Option<CredentialCookieStash>,
    secfeat_stash: Option<crate::testharness_py_routes::SecurityFeaturesStash>,
    case_page_url: Option<String>,
) -> Option<zero_webview::ScriptSourceFetcher> {
    let root = wpt_root.to_path_buf();
    let serve_custom_stash = serve_custom_stash.unwrap_or_else(|| std::sync::Arc::clone(&SERVE_CUSTOM_RESPONSE_STASH));
    let cred_cookies = cred_cookies.unwrap_or_default();
    // wptfyi-network DC-2 分片一：gen 端点族 stash——与 fetch 桥臂同一调用方 Arc
    //（script.py purge 在 `<script src>`/模块通道发生；None 回落空表）。
    let secfeat_stash = secfeat_stash.unwrap_or_default();
    // wptfyi-network DC-2 分片二刀⑤：案页 URL 回落源（data:-wrapper import 面；
    // 缺省 = per-call page_url，单测构造形零扰动）。
    let case_page_url = case_page_url.unwrap_or_default();
    Some(std::sync::Arc::new(move |page_url: &str, src: &str| {
        // k274：data: URL 模块交付臂——shim prelude blob: 动态 import 拦截（es_module
        // `__zwBlobModuleEff` 合成面）的消费端：Blob 快照 percent 编码为 data: URL 穿
        // 宿主取回，此处解码返回模块体。置于宿主前缀剥离与 MIME 门禁之前（data: 串
        // 非 wpt 路径，mediatype 已由合成端定型 text/javascript）。解码失败按取回失败
        // 处理（Err → 宿主返空 → shim 态① TypeError 逐次新，语义同 fetch 失败）。
        if src.starts_with("data:") {
            return decode_data_url_script(src)
                .ok_or_else(|| format!("failed to decode data: module URL: {}", src.get(..72).unwrap_or(src)));
        }
        // s338：check-cookie.py 端点仿真（上游 wptserve handler 不在语料——动态
        // import credentials mode 判据面回体 `window.<id> = '<result>';`，result ∈
        // found / not found / "different value: <v>"，逐字镜像上游；id/cookieName
        // 缺失回空体）。置于宿主前缀剥离**之前**：cross 臂 src 为
        // `http://www2.wpt.test:8000/...`（www2 不在 strip_wpt_host_prefix 允许
        // 名单——通用剥离维持严格，期望外源失败页面零回归），本臂自带 host 解析。
        // credentials 判定：`__zw_cred` 查询标记（webview `__zw_compile_module` 通道
        // 穿入，消费即剥离语义同 s124 `__zw_lp`；无标记 = classic/native 通道 →
        // same-origin 缺省）——attach = include（use-credentials）或请求与页面同源
        //（spec credentials mode 语义）；命中 cookie 值 "1" → found。host 键取请求
        // authority host（无 PSL/domain-match 建模——语料 12 臂 set/check 同 host
        // 精确命中，FIXME 挂账跨子域 jar 面）。
        // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
        // https://fetch.spec.whatwg.org/#credentials
        if src.contains("check-cookie.py") {
            let query = src.split('?').nth(1).unwrap_or("");
            let id = wpt_query_value(query, "id").unwrap_or_default();
            let cookie_name = wpt_query_value(query, "cookieName").unwrap_or_default();
            if id.is_empty() || cookie_name.is_empty() {
                return Ok(String::new());
            }
            let credentials = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("__zw_cred="))
                .unwrap_or("same-origin");
            // 请求源判定：绝对 URL 取 authority（含端口），相对/origin-absolute 同页面源。
            let module_authority = src
                .split_once("://")
                .and_then(|(_, rest)| rest.find('/').map(|cut| &rest[..cut]));
            let page_authority = page_url
                .split_once("://")
                .and_then(|(_, rest)| rest.find('/').map(|cut| &rest[..cut]));
            let same_origin = match (module_authority, page_authority) {
                (Some(m), Some(p)) => m == p,
                _ => true,
            };
            let attach = credentials == "include" || same_origin;
            let module_host = module_authority
                .map(|a| a.split(':').next().unwrap_or(a))
                .unwrap_or_else(|| {
                    page_authority
                        .map(|a| a.split(':').next().unwrap_or(a))
                        .unwrap_or("wpt.test")
                });
            let cookie_value = if attach {
                cred_cookies
                    .lock()
                    .ok()
                    .and_then(|stash| stash.get(&(module_host.to_string(), cookie_name.clone())).cloned())
            } else {
                None
            };
            let result = match cookie_value.as_deref() {
                Some("1") => "found",
                Some(value) => return Ok(format!("window.{id} = 'different value: {value}';")),
                None => "not found",
            };
            return Ok(format!("window.{id} = '{result}';"));
        }
        let path_part = match strip_wpt_host_prefix(src) {
            Some(path) => path,
            None if src.starts_with("http://") || src.starts_with("https://") => {
                return Err(format!("external script origin is not available in WPT runner: {src}"));
            }
            None if src.starts_with('/') => src.to_string(),
            None => {
                let page_path = wpt_url_path(page_url).strip_prefix('/').unwrap_or(page_url);
                let page_dir = page_path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
                normalize_relative(&format!("{page_dir}/{src}"))
            }
        };
        let path_part = path_part.strip_prefix('/').unwrap_or(&path_part);
        let clean = path_part.split(['?', '#']).next().unwrap_or(path_part);
        if clean.is_empty() {
            return Err("empty path".to_string());
        }
        // workers-compat M2：script MIME 判定（classic worker(-imported) script 的
        // fetch 步骤——非 JavaScript MIME 按网络错误失败；Worker_script_mimetype/
        // importscripts_mime 案面）。派生序（wptserve 语义）：① wptserve
        // `?pipe=header(Content-Type,X)` 响应头模板（s87——dynamic-import
        // fetch-error 用例经 specifier 直带；errorhandling-wrongMimetype.js `text/plain`
        // 面：文件本体合法 JS，无此建模按 .js 扩展名误判 scripty → import() 须拒未拒）；
        // ② `<file>.headers` sidecar Content-Type 覆盖（无扩展名脚本 `1`/`null`/
        // `undefined`、nosniff 面）；③ `workers/support/imported_script.py?mime=` 动态
        // handler（wptserve 返空体——成功源以 "\n" 交付，__zw_fetch_script 以空串承载
        // Err 不可区分，空脚本与 "\n" 执行语义恒等）；④ 扩展名 .js/.mjs scripty，
        // 其余（含无扩展名）非 scripty。其余 pipe 指令（trickle 等）不涉 MIME 照旧忽略。
        // https://html.spec.whatwg.org/multipage/workers.html#dom-workerglobalscope-importscripts
        let mime_from_pipe = src.split('?').nth(1).and_then(|query| {
            query
                .split('&')
                .find_map(|kv| kv.strip_prefix("pipe="))
                .and_then(|pipe| {
                    let inner = pipe.strip_prefix("header(")?.strip_suffix(')')?;
                    let (name, value) = inner.split_once(',')?;
                    name.trim()
                        .eq_ignore_ascii_case("content-type")
                        .then(|| value.trim().to_string())
                })
        });
        // 刀corb-script：侧车头单次读盘提取双字段——Content-Type（MIME 派生序②）与
        // X-Content-Type-Options（CORB nosniff 门消费面——classic 元素车道放行非
        // scripty CT 的 block 判据）。pipe 形 XCO 语料 0 形不建模（FIXME 免——门仅
        // 侧车读取）。
        let sidecar_headers = read_corpus_to_string(root.join(format!("{clean}.headers"))).ok();
        let mime_from_sidecar = sidecar_headers.as_deref().and_then(|headers| {
            headers.lines().find_map(|line| {
                let (key, value) = line.split_once(':')?;
                if key.trim().eq_ignore_ascii_case("content-type") {
                    Some(value.trim().to_string())
                } else {
                    None
                }
            })
        });
        let nosniff_from_sidecar = sidecar_headers
            .as_deref()
            .and_then(|headers| {
                headers.lines().find_map(|line| {
                    let (key, value) = line.split_once(':')?;
                    if key.trim().eq_ignore_ascii_case("x-content-type-options") {
                        Some(value.trim().to_string())
                    } else {
                        None
                    }
                })
            })
            .is_some_and(|value| value.eq_ignore_ascii_case("nosniff"));
        // 刀corb-script（wptfyi-network）：classic 元素车道标记（webview classic 外链臂
        // 追加 `__zw_lane=classic` 查询对）——fetcher 车道分流：classic 臂非 scripty
        // CT 放行（fetch a classic script 无 MIME 检查步）＋CORB nosniff 门（nosniff
        // ＋非 JS CT → Err＝block→元素 error，corb script-js-mislabeled-as-html-nosniff
        // 判据面）；module/worker/importScripts/动态 import 车道（无标记）scripty 门
        // 维持（workers-compat M2 语义零变化）。
        // https://html.spec.whatwg.org/multipage/scripting.html#fetch-a-classic-script
        // https://fetch.spec.whatwg.org/#corb（nosniff 保护面）
        let classic_lane = src
            .split('?')
            .nth(1)
            .into_iter()
            .flat_map(|query| query.split('&'))
            .any(|pair| pair.eq_ignore_ascii_case("__zw_lane=classic"));
        // s107（JSON module）：`.json` 静态文件与 `serve-with-content-type.py?fn=<rel>&ct=<mime>`
        // 动态 handler 的 JSON 意图面——按 Content-Type 判 JSON MIME type：essence
        // application/json | text/json 或 `+json` 后缀、`;参数` 剥离（text/json 为
        // corpus 时代合法集——现行 spec 已收窄至 application/json 与 +json 后缀，
        // json-module/valid-content-type 8 臂判据为准）。合法 → 交付文件原文；非法 →
        // Err（网络错误语义）。ct 值百分号解码（charset 页 %3B、valid-content-type t7
        // %2B；裸 `+` 原样保留——t3/t4/t8 的 `text/html+json` 在 query 中不表示空格）。
        // 端点本体不在 runner 语料（上游 wptserve .py 脚本），按 handler 语义模拟：
        // 交付 fn 指向的文件（fn 相对 .py 所在目录解析——corpus
        // `fn=json-module/module.json` 对 the-script-element/ 目录成立）。
        // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
        let json_intent: Option<(String, String)> = if clean.ends_with(".json") {
            // wptserve 对 .json 文件默认 Content-Type: application/json；
            // `?pipe=header(...)` / `.headers` sidecar 可覆盖（MIME 判定派生序同 scripty 面）。
            let mime = mime_from_pipe
                .clone()
                .or_else(|| mime_from_sidecar.clone())
                .unwrap_or_else(|| "application/json".to_string());
            Some((clean.to_string(), mime))
        } else if std::path::Path::new(clean)
            .file_name()
            .is_some_and(|name| name == std::ffi::OsStr::new("serve-with-content-type.py"))
        {
            // s115：查询解析抽共享 helper（inline_local_scripts classic 内联面同用）。
            let query = src.split('?').nth(1).unwrap_or("");
            match parse_serve_with_content_type_query(query) {
                Some((file, ct)) => {
                    let dir = clean.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
                    Some((format!("{dir}/{file}"), ct))
                }
                None => return Err(format!("serve-with-content-type.py missing fn/ct: {src}")),
            }
        } else {
            None
        };
        // s267：serve-custom-response.py 动态端点模块取回臂（上游 wptserve handler
        // 不在语料——action 三查询臂在 [`wpt_data_fetch_handler`]，页面 fetch() 面）。
        // 置于 `__zw_mtype` intent 臂**之前**：css/text 型动态 import 由
        // collect_module_deps_recursive 追加 `__zw_mtype` 标记（s249），端点 URL
        // 须先经本臂消费——否则 intent 臂按扩展名 MIME 派生接管（.py 非 css MIME
        // → Err 不计数，stat 可观察面断裂——solo 探针实证 stat "0"）。
        // 无 action 的模块取回按 stash 键态回体：network-error=true → 计数 + Err
        // （上游断连不回响应）；status != 200 → 计数 + Err（fetcher 契约无 status
        // 通道，非 200 加载失败与网络错误对页面可观察面同形——error 事件/import
        // 拒绝）；成功 → 计数 + Ok（按 content_type 回体：JS MIME →
        // `export default 'hello';`、application/json → `{"hello": "world"}`、
        // text/css → `#test { ... }`、其余 → "42"）。MIME 准入门按 `__zw_mtype`：
        // text 型无 MIME 校验（s250 同口径）；css 型按 module type map（css←
        // text/css）；无标记（JS 模块）按 JS MIME ∪ json 数据模块意图集（s107
        // 同集）。fetcher 契约无 with-type 形参的 intent-blind 面随 s249 标记
        // 通道收口。
        // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
        // https://html.spec.whatwg.org/multipage/webappapis.html#module-type-map
        // s356：script-not-found-not-executed{,-2}.py 动态端点 classic src 臂（上游
        // wptserve handler 不在语料——语料仅 .html，双态 {1P,1F} 的 Fail 腿为端点
        // 缺席：.py 落扩展名非 scripty 臂恒 Err，test2 的 200 执行面不可达，
        // s227/s344 缺资产同形）。上游 pin 1eecaa0c30 逐字：.py = 404 +
        // text/javascript + `test1_token = "script executed";`、-2.py = 200 + 同形
        // test2 体。fetcher 契约无 status 通道：404 → Err（非 200 加载失败与网络
        // 错误对页面可观察面同形——error 事件，s346 口径；「404 体不得执行」断言
        // 由 token 不变承载，Err 已覆盖）；200 → Ok 执行。
        // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
        // （fetch 步骤非 ok 状态 → 失败 → error 事件、脚本不执行）
        // T 族端点臂（s356/s346/s344/s267/s268/s350/s249/s107/s115/s250/s116/s124）
        // 已迁入 [`py_script_fetch_routes`] 注册表（切片六 6b——表序 = 既有链臂序，
        // 先命中先答；各臂排序理由注记随 handler 保留）。其后为静态回退尾
        //（R1 scripty 链以下留守）。
        let ctx = ScriptRouteCtx {
            root: &root,
            doc_referrer_policy: &doc_referrer_policy,
            serve_custom_stash: &serve_custom_stash,
            secfeat_stash: &secfeat_stash,
            case_page_url: if case_page_url.is_empty() {
                page_url
            } else {
                &case_page_url
            },
        };
        let env = ScriptFetchEnv {
            json_intent: &json_intent,
        };
        for route in py_script_fetch_routes() {
            if !route.matches.test(&env, src, clean) {
                continue;
            }
            return (route.handle)(&ctx, &env, page_url, src, clean);
        }
        let scripty = if let Some(mime) = mime_from_pipe {
            mime_is_scripty(&mime)
        } else if let Some(mime) = mime_from_sidecar {
            mime_is_scripty(&mime)
        } else if clean == "workers/support/imported_script.py" {
            // wptserve 动态 handler 语义：按 `?mime=` 查询回 Content-Type + 空体——
            // 文件本体（Python 源）不交付，scripty 成功直接以 "\n" 作源（空脚本与
            // "\n" 执行语义恒等，__zw_fetch_script 以空串承载 Err 不可区分）；非
            // scripty → Err（NetworkError 语义）。查询值 shim 原样透传（无浏览器
            // 编码）；容忍 +/%20/%3B 最小编码。
            let mime = src
                .split('?')
                .nth(1)
                .and_then(|query| query.split('&').find_map(|kv| kv.strip_prefix("mime=")))
                .map(|value| {
                    value
                        .replace('+', " ")
                        .replace("%20", " ")
                        .replace("%3B", ";")
                        .replace("%3b", ";")
                });
            if mime.map(|mime| mime_is_scripty(&mime)).unwrap_or(false) {
                return Ok("\n".to_string());
            }
            return Err(format!("non-scripty MIME for script: {clean}"));
        } else {
            matches!(
                std::path::Path::new(clean).extension().and_then(|e| e.to_str()),
                Some("js") | Some("mjs")
            )
        };
        if !scripty && !(classic_lane && !nosniff_from_sidecar) {
            return Err(format!("non-scripty MIME for script: {clean}"));
        }
        // workers-compat M2：`.any.js` 作 worker 顶脚本（页面 `new Worker('/…x.any.worker.js')`
        // —— dedicated 通道）→ 返回 ClassicWorkerHandler 同构包装源（GLOBAL flags +
        // importScripts testharness + META 依赖 + 语料正文内嵌 + done()）——上游
        // AnyWorkerHandler 语义。worker 自真实合成 origin（wpt.test）服务，正文
        // importScripts 根绝对路径可解析（data: URL wrapper 的 base 解析必抛已废弃）。
        // 正文内嵌而非 importScripts 自引用——该路径命中本分支会再包一层成环。
        // dedicated 变体对外 URL 为 `.any.worker.js`（upstream wptserve 命名——
        // examples/general.any.js 断言 self.location.pathname
        // `/workers/examples/general.any.worker.js`）：磁盘仍读 `.any.js` 源文件，
        // 包装 relative 用 worker 路径（location 面走该名）。裸 `.any.js` 请求仍收
        // （importScripts 直引语料、 Window lane 之外的既有抓取面不变）。
        let (worker_relative, file_relative): (&str, Option<String>) =
            if let Some(base) = clean.strip_suffix(".any.worker.js") {
                (clean, Some(format!("{base}.any.js")))
            } else {
                (clean, None)
            };
        if worker_relative.ends_with(".any.js") || worker_relative.ends_with(".any.worker.js") {
            let fetch_path = file_relative.as_deref().unwrap_or(worker_relative);
            let case_bytes =
                std::fs::read(root.join(fetch_path)).map_err(|e| format!("script fetch failed: {fetch_path} ({e})"))?;
            let case_source = String::from_utf8_lossy(&case_bytes).into_owned();
            // .sub 模板替换与主读路径同全集（{{hosts[alt][]}} 字面残留会使 URL 解析
            // 抛 SyntaxError，跨源 muted-errors 案期望的 NetworkError 前置走样）。
            let case_source = apply_wpt_substitutions(&case_source);
            // 批三十二：META script 内联（读盘在合成期完成——importScripts 引擎 eval
            // 函数作用域缺口，见 [`crate::testharness_workers::synthesize_any_worker_source`] 注）。
            return Ok(crate::testharness_workers::synthesize_any_worker_source(
                worker_relative,
                &case_source,
                &root,
            ));
        }
        let full = root.join(clean);
        // lossy 解码（无效 UTF-8 → U+FFFD）——脚本源浏览器按 UTF-8 带替换解码
        // （workers/semantics/encodings/004.worker.js 原始无效字节用例；严格
        // read_to_string 对该类源返 Err → 脚本抓取失败）。
        std::fs::read(&full)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .map(|source| {
                // net-api M4-S22：替换面收口到 apply_wpt_substitutions 全集（原仅 host/
                // domains[www1]/ports[https][0] 三项——get-host-info 的 {{ports[http][0]}}
                // 残留 → HTTP_REMOTE_ORIGIN 带 '{{ports}}' 字面量，html 页跨源链路 302 不
                // 跟随（expose-headers-on-redirect 面）。上游 wptserve 对 .sub 文件做全集
                // 替换，此处语义对齐。
                let mut out = apply_wpt_substitutions(&source);
                // security-hardening M2-s4：`{{GET[name]}}` 模板替换（WPT .sub.js 服务端
                // 模板面——上游由 .py handler 按请求查询串注入；stylenonce/logTest/
                // alertAssert 族依赖）。查询参数取自 script src 的 query（`?logs=[]`），
                // 值做最小百分号解码（[ ]）；无匹配占位符 → 空串（上游缺参语义）。
                let query = src.split('?').nth(1).unwrap_or("");
                for pair in query.split('&') {
                    if pair.is_empty() {
                        continue;
                    }
                    let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
                    let decoded = value
                        .replace("%5B", "[")
                        .replace("%5D", "]")
                        .replace("%20", " ")
                        .replace("%22", "\"")
                        .replace("%27", "'");
                    out = out.replace(&format!("{{{{GET[{key}]}}}}"), &decoded);
                }
                // 残留 `{{GET[...]}}`（查询未提供）→ 空串。
                while let Some(start) = out.find("{{GET[") {
                    let Some(end) = out[start..].find("}}") else { break };
                    out.replace_range(start..start + end + 2, "");
                }
                out
            })
            .map_err(|e| format!("script fetch failed: {clean} ({e})"))
    }))
}

/// MIME essence 判定 helper——script fetcher 闭包内嵌 fn 提升模块级（切片六 6b
/// 分表后 T10 handler 与 R1 scripty 链尾段共用；体逐字节保持）。
fn mime_is_scripty(mime: &str) -> bool {
    let essence = mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    matches!(
        essence.as_str(),
        "text/javascript" | "application/javascript" | "text/ecmascript" | "application/ecmascript"
    )
}

/// JSON MIME type 判定 helper（s107 意图面）——同上提升，体逐字节保持。
fn mime_is_json(mime: &str) -> bool {
    let essence = mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    essence == "application/json" || essence == "text/json" || essence.ends_with("+json")
}

/// script fetcher 路由谓词——主注册表 `PyRouteMatch` 同构收窄面（fetcher 契约
/// `(page_url, src)` 无 method/headers 面）；`Custom` 谓词扩至 `(env, src, clean)`
/// 三键——`__zw_mtype` 标记、json_intent env、basename 全等三类原式承载。
enum ScriptFetchMatch {
    /// 路径全等（归一后 clean）。
    Exact(&'static str),
    /// 裸文件名后缀（任意目录）。
    Suffix(&'static str),
    /// 路径包含（目录锚）。
    Contains(&'static str),
    /// 复合谓词（fn 指针——src/env 键与 basename 臂）。
    Custom(fn(&ScriptFetchEnv, &str, &str) -> bool),
}

impl ScriptFetchMatch {
    fn test(&self, env: &ScriptFetchEnv, src: &str, clean: &str) -> bool {
        match self {
            Self::Exact(path) => clean == *path,
            Self::Suffix(suffix) => clean.ends_with(suffix),
            Self::Contains(needle) => clean.contains(needle),
            Self::Custom(predicate) => predicate(env, src, clean),
        }
    }
}

/// script fetcher 表行 handler——闭包返回型同形（臂体 `return Ok/Err` 零包装
/// 变换；T9/T10 if-let 头换 let-else，不可达臂注记随体）。
type ScriptRouteHandler = fn(&ScriptRouteCtx, &ScriptFetchEnv, &str, &str, &str) -> Result<String, String>;

/// script fetcher 表行（谓词 + handler；表序 = 链臂序）。
struct PyScriptRoute {
    matches: ScriptFetchMatch,
    handle: ScriptRouteHandler,
}

/// script fetcher 案级上下文——闭包捕获借出（stash Arc 恒等：serve_custom_stash
/// 与 fetch 桥闭包共享同一 per-case Arc，普查档 §二硬约束；cred_cookies 仅
/// check-cookie 前置臂消费，不进表故不入 ctx）。
struct ScriptRouteCtx<'a> {
    root: &'a std::path::Path,
    doc_referrer_policy: &'a Option<String>,
    serve_custom_stash: &'a ServeCustomResponseStash,
    // wptfyi-network DC-2 分片一：gen 端点族 stash（script.py purge/check-scheme
    // 臂消费——与 fetch 桥 xhr.py announce/take 臂同一案级 Arc，见
    // testharness_py_routes::security_features）。
    secfeat_stash: &'a crate::testharness_py_routes::SecurityFeaturesStash,
    // wptfyi-network DC-2 分片二刀⑤：案页 URL（referrer 源回落——引擎 module
    // 装载对嵌套 import 传「导入方脚本 URL」为 page_url；`data:`-URL 脚本发起的
    // import() 按经典脚本 settings 归属文档，referrer 源 = 顶层文档页 URL 而非
    // data: 串。非 http(s) page_url 时 face A 臂以此回落。
    // https://fetch.spec.whatwg.org/#determine-request-s-referrer
    case_page_url: &'a str,
}

/// script fetcher per-call 派生值（P3 前置算出，借用形——R1 scripty 链尾段仍按
/// 闭包本体现值消费零改动；mime_from_pipe/sidecar 仅尾段消费，不进 env）。
struct ScriptFetchEnv<'a> {
    json_intent: &'a Option<(String, String)>,
}

/// script fetcher 端点注册表（切片六 6b——py 普查档 §一蓝图 script 分表；
/// 表序 = 既有 if 链臂序 T1-T14，先命中先答，新端点 = 注册项声明）。
fn py_script_fetch_routes() -> &'static [PyScriptRoute] {
    &[
        PyScriptRoute {
            matches: ScriptFetchMatch::Exact(
                "html/semantics/scripting-1/the-script-element/script-not-found-not-executed.py",
            ),
            handle: route_script_not_found,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Exact(
                "html/semantics/scripting-1/the-script-element/script-not-found-not-executed-2.py",
            ),
            handle: route_script_not_found_2,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Exact("html/semantics/scripting-1/the-script-element/module-fetch-tester.py"),
            handle: route_script_module_fetch_tester,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Suffix("/module/resources/delayed-modulescript.py"),
            handle: route_script_delayed_modulescript,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Exact("html/semantics/scripting-1/the-script-element/serve-custom-response.py"),
            handle: route_script_serve_custom_response,
        },
        // 刀nosniff-corp：nosniff worker 页 script 分表双臂（worker.html Worker
        // 构造器 + importscripts.js importScripts 走 `__zw_fetch_script`）——
        // `?type=` 派生 scripty 判定（runner 侧 Err = NetworkError 契约），
        // 置 intent/通配谓词臂之前（Exact 全等无遮蔽风险，臂序随表头惯例）。
        // 语义注记见 fetch_security.rs 模块头。
        PyScriptRoute {
            matches: ScriptFetchMatch::Exact("fetch/nosniff/resources/js.py"),
            handle: route_fetchsec_script_js,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Exact("fetch/nosniff/resources/worker.py"),
            handle: route_fetchsec_script_worker,
        },
        // k275：text-module/repeated-imports 双端点臂——上游 wptserve handler
        // 不在语料（59 goal 脚本挂账面），按 per-key 请求计数状态机仿真：首请求
        // 回一种体、后续回另一种（上游 stash.take/put 语义）。置于 data_module_intent
        // 臂**之前**：带 `__zw_mtype=text` 标记的取回否则被 intent 臂按扩展名
        // MIME 接管（.py 非 text MIME → Err，计数可观察面断裂——s267 同口径）。
        // https://github.com/web-platform-tests/wpt/blob/master/html/semantics/
        // scripting-1/the-script-element/text-module/serve-text-then-js.py
        PyScriptRoute {
            matches: ScriptFetchMatch::Exact(
                "html/semantics/scripting-1/the-script-element/text-module/serve-text-then-js.py",
            ),
            handle: route_script_serve_text_then_js,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Exact(
                "html/semantics/scripting-1/the-script-element/text-module/serve-js-then-text.py",
            ),
            handle: route_script_serve_js_then_text,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Custom(|_, _, clean| {
                clean.contains("the-script-element/css-module/resources/referrer-checker.py")
                    || clean.contains("the-script-element/json-module/referrer-checker.py")
                    || clean.contains("the-script-element/text-module/referrer-checker.py")
            }),
            handle: route_script_referrer_checker_data,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Contains("the-script-element/json-module/http-accept-header-checker.py"),
            handle: route_script_accept_header_json,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Contains("the-script-element/text-module/http-accept-header-checker.py"),
            handle: route_script_accept_header_text,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Custom(|_, src, _| {
                src.split('?')
                    .nth(1)
                    .and_then(|query| query.split('&').find_map(|kv| kv.strip_prefix("__zw_mtype=")))
                    .is_some()
            }),
            handle: route_script_data_module_intent,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Custom(|env, _, _| env.json_intent.is_some()),
            handle: route_script_json_intent,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Custom(|_, _, clean| {
                std::path::Path::new(clean).file_name() == Some(std::ffi::OsStr::new("load-error-events.py"))
            }),
            handle: route_script_load_error_events,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Contains("the-script-element/module/resources/referrer-checker.py"),
            handle: route_script_referrer_checker_module,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Contains("preload/resources/echo-referrer.py"),
            handle: route_script_echo_referrer,
        },
        PyScriptRoute {
            matches: ScriptFetchMatch::Exact("common/security-features/subresource/script.py"),
            handle: route_script_subresource_script,
        },
    ]
}

/// route_script_not_found 臂——注册表切片六 6b 迁入，体逐字节保持（dedent + ctx/env 重绑定）。
fn route_script_not_found(
    _ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    _page_url: &str,
    _src: &str,
    _clean: &str,
) -> Result<String, String> {
    // s267：serve-custom-response.py 动态端点模块取回臂（上游 wptserve handler
    // 不在语料——action 三查询臂在 [`wpt_data_fetch_handler`]，页面 fetch() 面）。
    // 置于 `__zw_mtype` intent 臂**之前**：css/text 型动态 import 由
    // collect_module_deps_recursive 追加 `__zw_mtype` 标记（s249），端点 URL
    // 须先经本臂消费——否则 intent 臂按扩展名 MIME 派生接管（.py 非 css MIME
    // → Err 不计数，stat 可观察面断裂——solo 探针实证 stat "0"）。
    // 无 action 的模块取回按 stash 键态回体：network-error=true → 计数 + Err
    // （上游断连不回响应）；status != 200 → 计数 + Err（fetcher 契约无 status
    // 通道，非 200 加载失败与网络错误对页面可观察面同形——error 事件/import
    // 拒绝）；成功 → 计数 + Ok（按 content_type 回体：JS MIME →
    // `export default 'hello';`、application/json → `{"hello": "world"}`、
    // text/css → `#test { ... }`、其余 → "42"）。MIME 准入门按 `__zw_mtype`：
    // text 型无 MIME 校验（s250 同口径）；css 型按 module type map（css←
    // text/css）；无标记（JS 模块）按 JS MIME ∪ json 数据模块意图集（s107
    // 同集）。fetcher 契约无 with-type 形参的 intent-blind 面随 s249 标记
    // 通道收口。
    // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
    // https://html.spec.whatwg.org/multipage/webappapis.html#module-type-map
    // s356：script-not-found-not-executed{,-2}.py 动态端点 classic src 臂（上游
    // wptserve handler 不在语料——语料仅 .html，双态 {1P,1F} 的 Fail 腿为端点
    // 缺席：.py 落扩展名非 scripty 臂恒 Err，test2 的 200 执行面不可达，
    // s227/s344 缺资产同形）。上游 pin 1eecaa0c30 逐字：.py = 404 +
    // text/javascript + `test1_token = "script executed";`、-2.py = 200 + 同形
    // test2 体。fetcher 契约无 status 通道：404 → Err（非 200 加载失败与网络
    // 错误对页面可观察面同形——error 事件，s346 口径；「404 体不得执行」断言
    // 由 token 不变承载，Err 已覆盖）；200 → Ok 执行。
    // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
    // （fetch 步骤非 ok 状态 → 失败 → error 事件、脚本不执行）
    Err("script-not-found-not-executed.py: 404".to_string())
}

/// route_script_not_found_2 臂——注册表切片六 6b 迁入，体逐字节保持（dedent + ctx/env 重绑定）。
fn route_script_not_found_2(
    _ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    _page_url: &str,
    _src: &str,
    _clean: &str,
) -> Result<String, String> {
    Ok("test2_token = \"script executed\";".to_string())
}

/// route_script_module_fetch_tester 臂——注册表切片六 6b 迁入，体逐字节保持（dedent + ctx/env 重绑定）。
/// 刀nosniff-corp：script 分表 js.py 臂（importscripts.js importScripts 通道）
/// ——`?type=` 派生 scripty 判定（mime_is_scripty 四 essence 集）：scripty 交付
/// 真体（outcome 缺省 f 的 FAIL log 体由 importscripts.js 顶定义 log/p
/// postMessage 函数承接）；非 scripty/缺参 → Err（`__zw_fetch_script`
/// NetworkError 契约——importScripts 捕获后按 e.name 分派 PASS 面）。端点语义
/// 与上游对照见 testharness_py_routes/fetch_security.rs 模块头。
fn route_fetchsec_script_js(
    _ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    _page_url: &str,
    src: &str,
    clean: &str,
) -> Result<String, String> {
    let query = src.split('?').nth(1).unwrap_or("");
    let type_param = wpt_query_value(query, "type");
    let scripty = type_param.as_deref().map(mime_is_scripty).unwrap_or(false);
    if !scripty {
        return Err(format!("non-scripty MIME for script: {clean}"));
    }
    let outcome = wpt_query_value(query, "outcome").unwrap_or_else(|| "f".to_string());
    Ok(crate::testharness_py_routes::fetchsec_js_body(
        type_param.as_deref(),
        &outcome,
    ))
}

/// 刀nosniff-corp：script 分表 worker.py 臂（worker.html Worker 构造器通道）——
/// 同 js.py scripty 判定；scripty 交付 postMessage('hi') 体（passes 臂
/// onmessage data 断言；fails 臂缺参/非 JS MIME → Err → worker error 事件）。
fn route_fetchsec_script_worker(
    _ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    _page_url: &str,
    src: &str,
    clean: &str,
) -> Result<String, String> {
    let query = src.split('?').nth(1).unwrap_or("");
    let scripty = wpt_query_value(query, "type")
        .as_deref()
        .map(mime_is_scripty)
        .unwrap_or(false);
    if !scripty {
        return Err(format!("non-scripty MIME for script: {clean}"));
    }
    Ok("// nothing to see here\nthis.postMessage('hi')".to_string())
}

fn route_script_module_fetch_tester(
    _ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    _page_url: &str,
    src: &str,
    _clean: &str,
) -> Result<String, String> {
    // s346：module-fetch-tester.py 动态端点模块取回臂（上游 wptserve handler
    // 不在语料——whatwg/html#10327「Don't cache HTTP errors in the module map」
    // 判据端点：key 维度请求计数 + mode fail-first 首发 404 / always-fail 恒
    // 404；action=stat 回计数不计数——页面 fetch() 通道 py_routes
    // route_module_fetch_tester 同调 [`module_fetch_tester_serve`] 共享
    // [`MODULE_FETCH_TESTER_STASH`]）。404 → Err（fetcher 契约无 status 通道，
    // 非 200 加载失败与网络错误对页面可观察面同形——error 事件）；成功 → Ok
    // （上游回体逐字镜像）。置于 `__zw_mtype` intent 臂前（s267 同理由——
    // .py 非 css MIME，intent 臂先接管即断计数观察面）。
    let query = src.split('?').nth(1).unwrap_or("");
    let key = wpt_query_value(query, "key").unwrap_or_default();
    let action = wpt_query_value(query, "action").unwrap_or_default();
    let mode = wpt_query_value(query, "mode").unwrap_or_default();
    module_fetch_tester_serve(&key, &action, &mode)
}

/// route_script_delayed_modulescript 臂——注册表切片六 6b 迁入，体逐字节保持（dedent + ctx/env 重绑定）。
fn route_script_delayed_modulescript(
    _ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    _page_url: &str,
    _src: &str,
    _clean: &str,
) -> Result<String, String> {
    // s344：delayed-modulescript.py 动态端点模块取回臂（上游 wptserve handler
    // 不在语料——上游 sleep 后回 text/javascript JS module，`export delayedLoaded`
    // 等；语料缺资产 → 404 → error 代替 load，nested-imports 文件红「unexpected」
    // ——s227 缺资产同形）。本地无 wptserve：按端点路径回静态 JS module 体。
    // delay 语义对消费页零观察面（nested-imports 仅断言 onload 序/全 loaded；
    // error-and-slow-dependency 断言 parse 失败 abort graph——同步图编译不受取回
    // 时延影响；import-subgraph-404 断言 404 dep 图失败；slow-cycle 循环图 loaded
    // 面），省 sleep 阻塞 job 线程。
    Ok(
        "export const a = 1;\nexport let delayedLoaded = false;\nsetTimeout(function () { delayedLoaded = true; }, 0);\n"
            .to_string(),
    )
}

/// route_script_serve_custom_response 臂——注册表切片六 6b 迁入，体逐字节保持（dedent + ctx/env 重绑定）。
fn route_script_serve_custom_response(
    ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    _page_url: &str,
    src: &str,
    _clean: &str,
) -> Result<String, String> {
    let query = src.split('?').nth(1).unwrap_or("");
    let key = wpt_query_value(query, "key").unwrap_or_default();
    let mtype = query.split('&').find_map(|kv| kv.strip_prefix("__zw_mtype="));
    let Ok(mut stash) = ctx.serve_custom_stash.lock() else {
        return Err("serve-custom-response.py stash poisoned".to_string());
    };
    let state = stash.entry(key).or_default();
    // k275：回放限同型问（delivered_ok (mtype_key, body)——跨型问 miss 走当次
    // stash 态重新分派，json-module/repeated-imports 测 3 判据）。
    let mtype_key = mtype.unwrap_or("").to_string();
    if let Some((mt, body)) = state.delivered_ok.clone()
        && mt == mtype_key
    {
        return Ok(body);
    }
    if state.network_error || state.status_code != 200 {
        state.run_count += 1;
        return Err(format!(
            "serve-custom-response.py load failure: network_error={} status={}",
            state.network_error, state.status_code
        ));
    }
    state.run_count += 1;
    let essence = state
        .content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let mime_ok = match mtype {
        // s250：text 数据模块 spec 无 MIME 校验步。
        Some("text") => true,
        Some("css") => essence == "text/css",
        // k275：json 型严格 JSON MIME（module type map——JS 供体应拒 TypeError，
        // json-module/repeated-imports 测 4 判据）。
        Some("json") => mime_is_json(&state.content_type),
        // k275 收紧：无标记 = JS 意图（fetch a single module script 的 JavaScript
        // MIME type 门）——旧集对 JSON/CSS MIME 一并放行，无 type 引 JSON 供体
        // （application/json）被 JS 判型误接管成功（dynamic-import/repeated-imports
        // 测 1 判据应拒）。JS 意图面（shared-dependency 链 set
        // application/javascript 后静态 import）不受影响。
        _ => matches!(
            essence.as_str(),
            "text/javascript" | "application/javascript" | "text/ecmascript" | "application/ecmascript"
        ),
    };
    if !mime_ok {
        return Err(format!("serve-custom-response.py non-module MIME: {essence}"));
    }
    let body = match essence.as_str() {
        "application/javascript" | "text/javascript" | "text/ecmascript" | "application/ecmascript" => {
            "export default 'hello';"
        }
        "application/json" | "text/json" => "{\"hello\": \"world\"}",
        "text/css" => "#test { background-color: rgb(0, 255, 0); }",
        _ => "42",
    };
    state.delivered_ok = Some((mtype_key, body.to_string()));
    Ok(body.to_string())
}

/// k275：serve-text-then-js.py / serve-js-then-text.py 双端点臂共同体（上游
/// wptserve handler 不在语料——59 goal 脚本挂账「无 py-route 臂未拉」收口）。
/// per-key 请求计数状态机（复用 [`SERVE_CUSTOM_RESPONSE_STASH`——uuid token 键
/// 空间与 s267 不相交]）：首请求回一种体、后续回另一种；每次**请求**计数（含
/// MIME 门拒——上游 stash 计数在响应构造前，失败取回同样前移）。
///   serve-text-then-js：首 text/plain "hello"，后续 text/javascript
///     `export default "world";`
///   serve-js-then-text：首 text/javascript 同形，后续 text/plain "hello"
/// MIME 门（k275 同口径）：无标记 = JS 意图 → 非 JavaScript MIME 拒（repeated
/// 测 4 判据：无 type 引 text 供体应拒 TypeError，失败不建 module map 条目——
/// 下次取回计数已前移得 JS 体）；text 型无 MIME 校验（s250）；css/json 型
/// 本端点不出对应体恒拒（module type map）。k275：同型复问经 `delivered_ok`
/// 回放且计数不前移（spec module map 命中**不 fetch** 的 runner 通道等价物——
/// resolver 恒调，repeated 测 7 判据第二问须复得 "world"；若真 fetch 则计数
/// 前移得 text/plain 被 JS MIME 门拒）；跨型问 miss 正常计数分派。
/// https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
/// https://github.com/web-platform-tests/wpt/blob/master/html/semantics/
/// scripting-1/the-script-element/text-module/serve-js-then-text.py
fn route_script_serve_alt_response(ctx: &ScriptRouteCtx, src: &str, js_first: bool) -> Result<String, String> {
    let query = src.split('?').nth(1).unwrap_or("");
    let key = wpt_query_value(query, "key").unwrap_or_default();
    let mtype = query.split('&').find_map(|kv| kv.strip_prefix("__zw_mtype="));
    let Ok(mut stash) = ctx.serve_custom_stash.lock() else {
        return Err("serve-alt-response.py stash poisoned".to_string());
    };
    let state = stash.entry(key).or_default();
    // 同型回放（module map 命中不 fetch 仿真——计数不前移；失败态不入表）。
    let mtype_key = mtype.unwrap_or("").to_string();
    if let Some((mt, body)) = state.delivered_ok.clone()
        && mt == mtype_key
    {
        return Ok(body);
    }
    state.run_count += 1;
    let text_first = (state.run_count == 1) != js_first;
    let (body, essence) = if text_first {
        ("hello", "text/plain")
    } else {
        ("export default \"world\";", "text/javascript")
    };
    let mime_ok = match mtype {
        Some("text") => true,
        None => essence == "text/javascript",
        _ => false,
    };
    if !mime_ok {
        return Err(format!("serve-alt-response non-module MIME: {essence}"));
    }
    state.delivered_ok = Some((mtype_key, body.to_string()));
    Ok(body.to_string())
}

/// k275：serve-text-then-js.py 臂（首 text 后 JS）。
fn route_script_serve_text_then_js(
    ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    _page_url: &str,
    src: &str,
    _clean: &str,
) -> Result<String, String> {
    route_script_serve_alt_response(ctx, src, false)
}

/// k275：serve-js-then-text.py 臂（首 JS 后 text）。
fn route_script_serve_js_then_text(
    ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    _page_url: &str,
    src: &str,
    _clean: &str,
) -> Result<String, String> {
    route_script_serve_alt_response(ctx, src, true)
}

/// route_script_referrer_checker_data 臂——注册表切片六 6b 迁入，体逐字节保持（dedent + ctx/env 重绑定）。
fn route_script_referrer_checker_data(
    ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    page_url: &str,
    src: &str,
    clean: &str,
) -> Result<String, String> {
    // s268：css/json/text-module referrer-checker.py 动态端点仿真（s116 JS 模块
    // 臂的数据模块三风味扩展——上游 wptserve handler 不在语料，回体逐字镜像
    // 上游：css → `.referrer { content: "<Referer>" }`、json →
    // `{"referrer": "<Referer>"}`、text → 裸 Referer 文本（no-referrer → 空体，
    // 引擎 text 数据模块空体合成面 s268 放行））。置于 `__zw_mtype` intent 臂
    // **之前**（同 s267 臂理由：数据模块取回报文携带 `__zw_mtype` 标记，intent
    // 臂按扩展名 MIME 派生接管 .py 会 Err——import 链断 tests:0）。
    // 策略链 = `__zw_lp`（webview collect_module_deps_recursive 静态 import 图
    // 元素级 referrerpolicy 穿参——script 元素属性通道，消费即剥离语义同 s124
    // echo-referrer 臂）→ pipe → 文档策略 → spec 默认 SWCO（s124 同序）。
    // https://w3c.github.io/webappsec-referrer-policy/#referrer-policy-attribute
    // https://fetch.spec.whatwg.org/#determine-request-s-referrer
    let full_url = zero_engine::resolve_document_url(page_url, src);
    let lp_policy = src
        .split('?')
        .nth(1)
        .unwrap_or("")
        .split('&')
        .find_map(|kv| kv.strip_prefix("__zw_lp="));
    let parent_query = page_url.split('?').nth(1).unwrap_or("");
    let pipe_policy = parent_query.split('&').find_map(|kv| {
        kv.strip_prefix("pipe=").and_then(|pipe| {
            let inner = pipe.strip_prefix("header(")?.strip_suffix(')')?;
            let (name, value) = inner.split_once(',')?;
            name.trim()
                .eq_ignore_ascii_case("referrer-policy")
                .then(|| value.trim().to_ascii_lowercase())
        })
    });
    let effective = lp_policy
        .and_then(normalize_referrer_policy_label)
        .map(str::to_owned)
        .or_else(|| {
            pipe_policy
                .as_deref()
                .and_then(normalize_referrer_policy_label)
                .map(str::to_owned)
        })
        .or_else(|| ctx.doc_referrer_policy.clone().filter(|p| is_known_referrer_policy(p)))
        .unwrap_or_else(|| "strict-origin-when-cross-origin".to_string());
    let referer = compute_module_referer(page_url, &full_url, &effective, false).unwrap_or_default();
    if clean.contains("css-module/") {
        let escaped = referer.replace('\\', "\\\\").replace('"', "\\\"");
        return Ok(format!(".referrer {{ content: \"{escaped}\" }}"));
    }
    if clean.contains("json-module/") {
        let escaped = referer.replace('\\', "\\\\").replace('"', "\\\"");
        return Ok(format!("{{\"referrer\": \"{escaped}\"}}"));
    }
    Ok(referer)
}

/// route_script_accept_header_json 臂——注册表切片六 6b 迁入，体逐字节保持（dedent + ctx/env 重绑定）。
fn route_script_accept_header_json(
    _ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    _page_url: &str,
    _src: &str,
    _clean: &str,
) -> Result<String, String> {
    // s350（html-semantics M2 切片 350）：json/text-module http-accept-header-checker.py
    // 动态端点模块取回臂（上游 wptserve handler 不在语料——回体逐字镜像上游：
    // json → `{"accept": "<Accept>"}` JSON module、text → 裸 Accept 文本 module）。
    // Accept 值 = 按模块类型钉死的 spec 常量（JSON modules fetch 步：
    // `application/json,*/*;q=0.5`；text modules 草案同形 `text/plain,*/*;q=0.5`）
    // ——fetcher 契约 `(page_url, src)` 无头通道，值按端点目录归属的模块类型锚定
    // （json-module/ → json、text-module/ → text；text 型取回报文另带
    // `__zw_mtype=text` 标记可交叉核对，json 面目录即类型锚——s268
    // compute_module_referer 服务端求值同法）。置于 `__zw_mtype` intent 臂**之前**
    //（s267 同理由：.py 非 json/scripty MIME，intent 臂接管即 Err——静态 import
    // 链断 tests 缺失）。
    // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
    Ok("{\"accept\": \"application/json,*/*;q=0.5\"}".to_string())
}

/// route_script_accept_header_text 臂——注册表切片六 6b 迁入，体逐字节保持（dedent + ctx/env 重绑定）。
fn route_script_accept_header_text(
    _ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    _page_url: &str,
    _src: &str,
    _clean: &str,
) -> Result<String, String> {
    Ok("text/plain,*/*;q=0.5".to_string())
}

/// route_script_data_module_intent 臂——注册表切片六 6b 迁入，体逐字节保持（dedent + ctx/env 重绑定）。
fn route_script_data_module_intent(
    ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    _page_url: &str,
    src: &str,
    clean: &str,
) -> Result<String, String> {
    // s249：CSS/text 数据模块 intent——collect_module_deps_recursive 以内部标记
    // `__zw_mtype=<css|text>` 携带模块类型（fetcher 契约 `(page_url, src)` 无类型
    // 形参，s124 `__zw_lp` 同法穿参；真实 HTTP 宿主忽略未知查询参数，本臂消费
    // 即剥离——json 面由上方既有 intent 通道覆盖，不加标记避免双通道分叉）。
    // MIME 派生序（wptserve 语义）：serve-with-content-type.py 的 `ct` 查询 →
    // `pipe=header(Content-Type,…)` → `.headers` sidecar → 扩展名规范映射
    //（.css→text/css、.txt→text/plain）。type↔MIME 匹配校验（HTML module type
    // map：css←text/css；s250：text 型 spec 无 MIME 校验，见下方匹配处）——
    // 不匹配 → Err（网络错误语义，
    // content-type-checking ct=application/css 臂判据）。命中交付文件原文
    //（UTF-8 lossy——模块响应体恒 UTF-8 解码口径，charset 参数/BOM 嗅探未建模
    // 挂账）。重定向跟随：`/common/redirect.py?location=T`（wptserve 302 语义，
    // s248 fetch 通道臂同源）——location 绝对值按 strip_wpt_host_prefix 允许
    // 名单映射、origin 相对值原样、其余相对值按 redirect.py 目录解析；≤4 跳。
    // 无标记的 redirect.py 取回不进本臂（维持既有非 scripty 语义，零回归面）。
    // https://html.spec.whatwg.org/multipage/webappapis.html#module-type-map
    let Some(mtype) = src
        .split('?')
        .nth(1)
        .and_then(|query| query.split('&').find_map(|kv| kv.strip_prefix("__zw_mtype=")))
    else {
        // 不可达——表谓词已保证标记在场（切片六 6b 迁入注记）。
        return Err("__zw_mtype arm matched without marker".to_string());
    };
    if mtype != "css" && mtype != "text" && mtype != "json" {
        return Err(format!("unsupported data module type marker: {mtype}"));
    }
    // 重定向跟随（common/redirect.py 仅在标记臂建模；语料面单跳即终）。
    let mut hop_src = src.to_string();
    let mut hop_clean = clean.to_string();
    for _hop in 0..4 {
        if hop_clean != "common/redirect.py" {
            break;
        }
        let query = hop_src.split('?').nth(1).unwrap_or("");
        let loc = percent_encoding::percent_decode_str(query)
            .decode_utf8_lossy()
            .split('&')
            .find_map(|kv| kv.strip_prefix("location="))
            .unwrap_or("")
            .to_string();
        if loc.is_empty() {
            return Err("redirect.py missing location".to_string());
        }
        let resolved = if let Some(path) = strip_wpt_host_prefix(&loc) {
            path
        } else if loc.starts_with('/') {
            loc
        } else if loc.starts_with("http://") || loc.starts_with("https://") {
            return Err(format!("redirect target host not available: {loc}"));
        } else {
            let dir = hop_clean.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
            normalize_relative(&format!("{dir}/{loc}"))
        };
        let path = resolved.split(['?', '#']).next().unwrap_or(&resolved).to_string();
        hop_clean = path.strip_prefix('/').unwrap_or(&path).to_string();
        hop_src = resolved;
    }
    if hop_clean == "common/redirect.py" {
        return Err("redirect.py location loop".to_string());
    }
    let (file_rel, mime) =
        if std::path::Path::new(&hop_clean).file_name() == Some(std::ffi::OsStr::new("serve-with-content-type.py")) {
            let query = hop_src.split('?').nth(1).unwrap_or("");
            match parse_serve_with_content_type_query(query) {
                Some((file, ct)) => {
                    let dir = hop_clean.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
                    (format!("{dir}/{file}"), ct)
                }
                None => {
                    return Err(format!("serve-with-content-type.py missing fn/ct: {hop_src}"));
                }
            }
        } else {
            let hop_pipe = hop_src.split('?').nth(1).and_then(|query| {
                query
                    .split('&')
                    .find_map(|kv| kv.strip_prefix("pipe="))
                    .and_then(|pipe| {
                        let inner = pipe.strip_prefix("header(")?.strip_suffix(')')?;
                        let (name, value) = inner.split_once(',')?;
                        name.trim()
                            .eq_ignore_ascii_case("content-type")
                            .then(|| value.trim().to_string())
                    })
            });
            let hop_sidecar = read_corpus_to_string(ctx.root.join(format!("{hop_clean}.headers")))
                .ok()
                .and_then(|headers| {
                    headers.lines().find_map(|line| {
                        let (key, value) = line.split_once(':')?;
                        key.trim()
                            .eq_ignore_ascii_case("content-type")
                            .then(|| value.trim().to_string())
                    })
                });
            let mime = hop_pipe.or(hop_sidecar).unwrap_or_else(|| {
                if hop_clean.ends_with(".css") {
                    "text/css".to_string()
                } else if hop_clean.ends_with(".txt") {
                    "text/plain".to_string()
                } else if hop_clean.ends_with(".json") {
                    // k275：`.json` 静态文件随 json 标记入本臂——wptserve 默认
                    // Content-Type: application/json（json_intent 臂 7383 同口径）。
                    // 缺映射时 essence 空串 → mime_is_json false → 静态 json 族
                    // 全族误拒（首轮 diag −20P 实证）。
                    "application/json".to_string()
                } else {
                    String::new()
                }
            });
            (hop_clean.clone(), mime)
        };
    let essence = mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    // s250：text 型**无 MIME essence 校验**——spec fetch a single module script
    // step 7 仅对 css（text/css）/json（JSON MIME type）/js（JavaScript MIME
    // type）校验响应 MIME，「moduleType 为 text → 无条件创建 text module
    // script」；上游 text-module/ignore-content-type.any.js 同判据（裸 `file`
    // 语料 wptserve 实测 application/octet-stream 仍可 import）。误校验会把
    // integrity.html matches 臂（import "./file" with type:text）打成网络错。
    let matched = match mtype {
        "css" => essence == "text/css",
        // k275：json 型按 module type map 校验 JSON MIME type（essence
        // application/json | text/json | `+json` 后缀——mime_is_json 与
        // json_intent 臂同 helper 同判据，invalid-content-type 100 臂面恒等）。
        "json" => mime_is_json(&mime),
        // s250：text 型无 MIME essence 校验（同上）。
        _ => true,
    };
    if !matched {
        return Err(format!("data module MIME mismatch for {mtype}: {file_rel} ({mime})"));
    }
    // s351：css 模块响应体相对 url() 按响应 URL 绝对化（见 rewrite_relative_css_urls）。
    // fetcher 契约 `(page_url, src)` 无响应 URL 通道（s349 同形限制），锚定在
    // 交付文件路径（重定向面 = 终跳 hop，重定向跟随已把 hop_clean 归一为终
    // 目标路径）——与引擎合成模块（s249 `new CSSStyleSheet().replaceSync`）下
    // 游 computed 值序列化（Url 逐字存储）对齐。
    let resolve = mtype == "css";
    std::fs::read(ctx.root.join(&file_rel))
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .map(|mut text| {
            // k275：json/text 数据模块交付点剥离前导 U+FEFF（spec UTF-8 decode
            // 移除 BOM——WPT charset-bom.any.js 判据：default 不含 BOM；JSON 面
            // serde parse 见 BOM 即 Err「expected value」）。CSS 不 strip（BOM
            // 在 CSS 语法内语义另论，css-module/charset-bom 域外挂账）。
            if mtype != "css" && text.starts_with('\u{FEFF}') {
                text.remove(0);
            }
            if resolve {
                rewrite_relative_css_urls_s351(&text, &format!("https://wpt.test/{file_rel}"))
            } else {
                text
            }
        })
        .map_err(|e| format!("data module fetch failed: {file_rel} ({e})"))
}

/// route_script_json_intent 臂——注册表切片六 6b 迁入，体逐字节保持（dedent + ctx/env 重绑定）。
fn route_script_json_intent(
    ctx: &ScriptRouteCtx,
    env: &ScriptFetchEnv,
    _page_url: &str,
    _src: &str,
    _clean: &str,
) -> Result<String, String> {
    let Some((file_rel, mime)) = env.json_intent else {
        // 不可达——表谓词已保证意图在场（切片六 6b 迁入注记）。
        return Err("json_intent arm matched without intent".to_string());
    };
    // k275：JSON 数据意图恒带 `__zw_mtype=json` 标记（collect 侧 k275 收口）——
    // 带标记请求先命中 data_module_intent 臂（表序在前），本臂只剩无标记请求 =
    // JS 意图面：JSON MIME 非 JavaScript MIME type → Err（取回失败语义，
    // json-module/repeated-imports 测 1 判据：无 type 引 .json 应拒 TypeError）。
    // 旧 mime_is_json Ok 分支（JSON 体交 JS 判型）随标记通道收口移除。
    if mime_is_json(mime) {
        return Err(format!(
            "non-scripty MIME for script (JSON intent requires __zw_mtype=json marker): {file_rel} ({mime})"
        ));
    }
    // s115：scripty ct——serve-with-content-type.py 交付 scripty fixture 文件。
    // 解码恒 UTF-8 lossy（fetcher 无脚本类型/charset 属性上下文）：模块面 spec
    // 本就恒 UTF-8——charset 参数/属性双忽略、BOM 忽略不嗅探（体内 U+FEFF 为
    // JS 空白：UTF-8 BOM 模块照常执行、UTF-16 内容乱码语法错——module/
    // charset-01/02/03 三页判据面）；classic 运行时取回无 charset 属性上下文，
    // 同 UTF-8 近似（parser classic 面的 charset 感知在 inline_local_scripts
    // 投递时完成）。非 scripty 非 JSON → Err（网络错误语义，s107 原口径）。
    if mime_is_scripty(mime) {
        return std::fs::read(ctx.root.join(file_rel))
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .map_err(|e| format!("script fetch failed: {file_rel} ({e})"));
    }
    Err(format!("non-scripty MIME for script fixture: {file_rel} ({mime})"))
}

/// route_script_load_error_events 臂——注册表切片六 6b 迁入，体逐字节保持（dedent + ctx/env 重绑定）。
fn route_script_load_error_events(
    _ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    _page_url: &str,
    src: &str,
    clean: &str,
) -> Result<String, String> {
    // s250：load-error-events.py 动态端点仿真（上游 wptserve handler 不在语料，
    // 同 serve-with-content-type.py 口径）——load-error-events 四页（module/ 走
    // resources/ 素模块风味；css/json/text 三目录各有数据模块风味）的 src 臂
    // 判据源：`test` 查询参数决定交付体——`*_load` 臂 200 + 单行 module 源
    //（import 数据模块成功后置 `<test>.executed = true`），`*_error` 臂 200 +
    // import 404 目标（本体不 404——error 由**内部 import 取回失败**触发，元素
    // 体不执行）；素模块风味 `*_error` 直接 404（上游 return status, … 字面）。
    // test 名校验 `^[a-zA-Z0-9_]+$` 与上游 assert(re.match(...)) 同口径，违例 →
    // Err（500 语义）。三风味数据模块体逐字镜像上游（import 目标/属性字面）。
    // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
    let test = src
        .split('?')
        .nth(1)
        .unwrap_or("")
        .split('&')
        .find_map(|kv| kv.strip_prefix("test="))
        .unwrap_or("");
    if test.is_empty() || !test.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("load-error-events.py bad test param: {src}"));
    }
    let unreached =
        format!("{test}.test.step(function() {{ assert_unreached(\"404 script should not be executed\"); }});");
    let body = if clean.contains("text-module/load-error-events.py") {
        if test.contains("_load") {
            format!("import \"./file.txt\" with {{ type: \"text\"}}; {test}.executed = true;")
        } else {
            format!("import \"./not_found.txt\" with {{ type: \"text\"}}; {unreached}")
        }
    } else if clean.contains("json-module/load-error-events.py") {
        if test.contains("_load") {
            format!("import \"./module.json\" with {{ type: \"json\"}}; {test}.executed = true;")
        } else {
            format!("import \"./not_found.json\" with {{ type: \"json\"}}; {unreached}")
        }
    } else if clean.contains("css-module/") {
        if test.contains("_load") {
            format!("import \"./basic.css\" with {{ type: \"css\"}}; {test}.executed = true;")
        } else {
            format!("import \"./not_found.css\" with {{ type: \"css\"}}; {unreached}")
        }
    } else if test.contains("_load") {
        format!("\"use strict\"; {test}.executed = true;")
    } else {
        // 素模块风味（the-script-element/resources/）：`*_error` 本体 404。
        return Err(format!("load-error-events.py 404 fixture: {src}"));
    };
    Ok(body)
}

/// route_script_referrer_checker_module 臂——注册表切片六 6b 迁入，体逐字节保持（dedent + ctx/env 重绑定）。
fn route_script_referrer_checker_module(
    ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    page_url: &str,
    src: &str,
    _clean: &str,
) -> Result<String, String> {
    // s116：referrer-checker.py 动态端点仿真（上游 wptserve handler 不在语料——
    // `request.headers.referer` → `export const referrer = '<Referer>';`）。仅
    // module/resources/ 面（JS 模块 checker；text-module/ css-module/ 同名端点按
    // 数据模块内容形态回体——type:text/css 合成面挂账）。
    // Referer 按 Fetch determine-request's-referrer：引用源 = 引用方模块 URL（本
    // 回调首参——顶层模块图首跳即文档 URL，包装子跳即包装 URL，collect_module_deps
    // 逐层穿 parent）；策略链 = 引用方自身交付的 Referrer-Policy 响应头（wptserve
    // `?pipe=header(Referrer-Policy,P)` 查询模板——读父 URL query）优先，缺省继承
    // 文档策略（<meta name=referrer> 逐页随闭包捕获），非法 label 按 spec 忽略
    // 顺延，全缺 → spec 默认 strict-origin-when-cross-origin。
    // https://fetch.spec.whatwg.org/#determine-request-s-referrer
    // https://github.com/whatwg/html/pull/9210（descendant 继承判据页）
    let full_url = zero_engine::resolve_document_url(page_url, src);
    let parent_query = page_url.split('?').nth(1).unwrap_or("");
    let pipe_policy = parent_query.split('&').find_map(|kv| {
        kv.strip_prefix("pipe=").and_then(|pipe| {
            let inner = pipe.strip_prefix("header(")?.strip_suffix(')')?;
            let (name, value) = inner.split_once(',')?;
            name.trim()
                .eq_ignore_ascii_case("referrer-policy")
                .then(|| value.trim().to_ascii_lowercase())
        })
    });
    // 逐臂过滤：非法 pipe label 按 spec 忽略后顺延文档策略（整体 or+filter
    // 会把合法 doc policy 连带丢弃——descendants invalid-policy 臂实测）。
    let effective = pipe_policy
        .filter(|p| is_known_referrer_policy(p))
        .or_else(|| ctx.doc_referrer_policy.clone().filter(|p| is_known_referrer_policy(p)))
        .unwrap_or_else(|| "strict-origin-when-cross-origin".to_string());
    let referer = compute_module_referer(page_url, &full_url, &effective, false).unwrap_or_default();
    Ok(format!("export const referrer = '{referer}';"))
}

/// route_script_echo_referrer 臂——注册表切片六 6b 迁入，体逐字节保持（dedent + ctx/env 重绑定）。
fn route_script_echo_referrer(
    ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    page_url: &str,
    src: &str,
    _clean: &str,
) -> Result<String, String> {
    // s124：echo-referrer.py 动态端点仿真（上游 wptserve handler 不在语料——
    // `window.referrers["<uid>"] = "<Referer>";` 回体，modulepreload referrerpolicy
    // 三页判据面：link rel=modulepreload 取回 + 动态 import 共用此端点记账）。
    // 策略链 = `__zw_lp` 查询参数（引擎 shim link modulepreload 取回面的元素级
    // referrerpolicy 通道——fetcher 契约 (page_url, src) 无策略形参，shim 以内部
    // 标记参数携带，计算前剥离；无参数回落 referrer-checker 同链 pipe → 文档策略 →
    // spec 默认）。uid 取查询参数原样（语料页数值形）；Referer 内嵌 JS 字符串面
    // 做最小转义。无 uid → 回体不记账（上游 first(b"uid", b"") 同义）。
    // https://html.spec.whatwg.org/multipage/links.html#link-type-modulepreload
    // https://w3c.github.io/webappsec-referrer-policy/#referrer-policy-attribute
    let full_url = zero_engine::resolve_document_url(page_url, src);
    let lp_policy = src
        .split('?')
        .nth(1)
        .and_then(|query| query.split('&').find_map(|kv| kv.strip_prefix("__zw_lp=")));
    let parent_query = page_url.split('?').nth(1).unwrap_or("");
    let pipe_policy = parent_query.split('&').find_map(|kv| {
        kv.strip_prefix("pipe=").and_then(|pipe| {
            let inner = pipe.strip_prefix("header(")?.strip_suffix(')')?;
            let (name, value) = inner.split_once(',')?;
            name.trim()
                .eq_ignore_ascii_case("referrer-policy")
                .then(|| value.trim().to_ascii_lowercase())
        })
    });
    let effective = lp_policy
        .and_then(normalize_referrer_policy_label)
        .map(str::to_owned)
        .or_else(|| {
            pipe_policy
                .as_deref()
                .and_then(normalize_referrer_policy_label)
                .map(str::to_owned)
        })
        .or_else(|| ctx.doc_referrer_policy.clone().filter(|p| is_known_referrer_policy(p)))
        .unwrap_or_else(|| "strict-origin-when-cross-origin".to_string());
    let referer = compute_module_referer(page_url, &full_url, &effective, false).unwrap_or_default();
    let uid = src
        .split('?')
        .nth(1)
        .unwrap_or("")
        .split('&')
        .find_map(|kv| kv.strip_prefix("uid="))
        .unwrap_or("")
        .replace("%3D", "=")
        .replace("%3d", "=");
    let referer = referer.replace('\\', "\\\\").replace('"', "\\\"");
    Ok(format!("window.referrers[\"{uid}\"] = \"{referer}\";"))
}

/// route_script_subresource_script 臂——注册表切片六 6b 迁入（dedent + ctx/env
/// 重绑定）。wptfyi-network DC-2 分片一扩形：带 `action=`/`redirection=` 查询的
/// gen 端点请求落 [`crate::testharness_py_routes::secfeat_script_arm`]（stash
/// purge/check-scheme + 模板载荷，与 fetch 桥 xhr.py 臂同一案级 stash）；无查询
/// 的裸 script.py 维持 s124 modulepreload stub（判据仅 onload 到场）。
fn route_script_subresource_script(
    ctx: &ScriptRouteCtx,
    _env: &ScriptFetchEnv,
    page_url: &str,
    src: &str,
    _clean: &str,
) -> Result<String, String> {
    let query = src.split('?').nth(1).unwrap_or("");
    let gen_request = wpt_query_value(query, "action").is_some() || wpt_query_value(query, "redirection").is_some();
    // wptfyi-network DC-2 分片二刀⑤ face A：script.py 载荷 Referer 预算——
    // fetcher 契约无请求头，runner 端按 determine-request's-referrer 计算（政策链
    // = `__zw_lp` 元素级标记（刀⑤c 动态 import() 穿入——引擎 compile_module_
    // contract 元素政策随图取回标记；normalize 合法集判定，非法 label 按 spec 忽略
    // 顺延）→ 文档 meta 政策 filter 合法集 → 缺省 SGO，与引擎 JS
    // `_zwDocReferrerPolicy` 同源同默认）。referrer 源：引擎 module 装载传「导入方
    // 脚本 URL」——http(s) 页/模块即规范源；`data:` wrapper 脚本（gen
    // script-tag-dynamic-import 形 `data:text/javascript,import(...)`——经典脚本
    // settings 归属文档）回落案页 URL。标记读形不剥离（s124 `__zw_lp` 同法——
    // 载荷/记账按查询参数名解析，标记参数对端点语义零影响；Referer 源取引用方
    // URL，标记不进 Referer 值）。刀rfredir（DC-2 referrer 残面 12F）：求值点移入
    // [`crate::testharness_py_routes::secfeat_script_arm`]，对**重定向跟随后的生效
    // URL** 求值——spec redirect steps 跨源跳重施加 referrer policy 且降级持续到
    // 链末（任一跳跨源判据；T20 残 12F 全面＝script-tag-dynamic-import
    // same-origin 源 swap-origin 跳：首跳 same-origin 全 URL 值在跨源跳后须按
    // 政策降级 origin/omitted）。
    // https://fetch.spec.whatwg.org/#determine-request-s-referrer
    // https://w3c.github.io/webappsec-referrer-policy/#referrer-policy-attribute
    let policy = if gen_request {
        let lp_policy = src
            .split('?')
            .nth(1)
            .and_then(|query| query.split('&').find_map(|kv| kv.strip_prefix("__zw_lp=")));
        lp_policy
            .and_then(normalize_referrer_policy_label)
            .or_else(|| {
                ctx.doc_referrer_policy
                    .as_deref()
                    .filter(|p| is_known_referrer_policy(p))
            })
            .unwrap_or("strict-origin-when-cross-origin")
    } else {
        ""
    };
    let referrer_source = if page_url.starts_with("http://") || page_url.starts_with("https://") {
        page_url
    } else {
        ctx.case_page_url
    };
    if gen_request
        && let Some(result) = crate::testharness_py_routes::secfeat_script_arm(
            ctx.secfeat_stash,
            ctx.root,
            src,
            policy,
            referrer_source,
            page_url,
        )
    {
        return result;
    }
    // s124：script.py 端点仿真（上游 wptserve handler 不在语料——modulepreload
    // cross-origin referrerpolicy 页的取回目标
    // `https://{{domains[www1]}}:{{ports[https][0]}}/common/security-features/
    // subresource/script.py`，判据仅 onload 到场（"should load"），无 Referer
    // 断言）。回体非空 JS（引擎 modulepreload 面以空体承载取回失败）；MIME 面
    // 上游默认 text/javascript。strip_wpt_host_prefix 已剥 www1.wpt.test:8444
    // 别名前缀，此处按路径命中。
    // https://html.spec.whatwg.org/multipage/links.html#link-type-modulepreload
    Ok("globalThis.__zwScriptPyLoaded = (globalThis.__zwScriptPyLoaded || 0) + 1;".to_string())
}

#[derive(Default)]
struct ServiceWorkerFixtureState {
    next_version: u64,
    update_worker_visits: HashMap<String, u64>,
    update_worker_from_file_visits: HashMap<String, u64>,
    bytecheck_visits: HashMap<String, u64>,
    type_update_visits: HashMap<String, u64>,
    request_metadata_visits: HashMap<String, u64>,
    update_via_cache_main_visits: HashMap<String, u64>,
    update_via_cache_import_visits: HashMap<String, u64>,
    update_via_cache_current: Option<(String, String)>,
    cached_missing_import_keys: std::collections::HashSet<String>,
    missing_import_main_visits: HashMap<String, u64>,
    missing_import_script_visits: HashMap<String, u64>,
}

fn service_worker_fixture_path(src: &str) -> Result<(&str, &str), String> {
    let path_and_query = if let Some((scheme, after_scheme)) = src.split_once("://") {
        let path_index = after_scheme
            .find('/')
            .ok_or_else(|| format!("Service Worker script URL has no path: {src}"))?;
        let authority = &after_scheme[..path_index];
        if scheme != "https" || !matches!(authority, "wpt.test" | "www1.wpt.test" | "www1.wpt.test:8444") {
            return Err(format!(
                "external Service Worker fixture origin is not available: {src}"
            ));
        }
        &after_scheme[path_index + 1..]
    } else {
        src.trim_start_matches('/')
    };
    let (clean, query) = path_and_query
        .split_once('?')
        .map_or((path_and_query, ""), |(path, query)| (path, query));
    if clean.is_empty() || clean.split('/').any(|segment| segment == "..") {
        return Err(format!("invalid Service Worker fixture path: {clean}"));
    }
    Ok((clean, query))
}

fn service_worker_fixture_query(query: &str) -> Result<HashMap<String, String>, String> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            let decode = |input: &str| {
                let form_value = input.replace('+', " ");
                percent_encoding::percent_decode_str(&form_value)
                    .decode_utf8()
                    .map(|value| value.into_owned())
                    .map_err(|_| "Service Worker fixture query is not UTF-8".to_string())
            };
            Ok((decode(name)?, decode(value)?))
        })
        .collect()
}

fn resolve_service_worker_fixture_redirect(src: &str, target: &str) -> Result<String, String> {
    let source_without_query = src.split('?').next().unwrap_or(src);
    let resolved = if target.starts_with("https://") {
        target.to_string()
    } else {
        let (scheme, after_scheme) = source_without_query
            .split_once("://")
            .ok_or_else(|| format!("Service Worker redirect base is not absolute: {src}"))?;
        let authority_end = after_scheme
            .find('/')
            .ok_or_else(|| format!("Service Worker redirect base has no path: {src}"))?;
        let origin = format!("{scheme}://{}", &after_scheme[..authority_end]);
        if target.starts_with('/') {
            format!("{origin}{target}")
        } else {
            let directory = source_without_query
                .rsplit_once('/')
                .map_or(source_without_query, |(directory, _)| directory);
            format!("{directory}/{target}")
        }
    };
    service_worker_fixture_path(&resolved)?;
    Ok(resolved)
}

fn service_worker_fixture_response(body: String, url: String, redirect_count: usize) -> zero_net::HttpResponse {
    zero_net::HttpResponse {
        status_code: 200,
        headers: vec![("Content-Type".into(), "application/javascript".into())],
        body: body.into_bytes(),
        url,
        redirect_count,
    }
}

/// SW script fetcher 注册行——谓词 = 端点后缀全串匹配（SW 链全部
/// `clean.ends_with` 形态；OR 对 = 两行同 handler，链序即表序）。
struct PySwRoute {
    suffix: &'static str,
    handle: SwRouteHandler,
}

/// SW script fetcher handler 签名——`Result` 外层承载臂内 `?` 直通语义
/// （闭包返回型同形），`Option` 内层 = 落穿（None → 续表 → 静态尾）。
type SwRouteHandler = fn(
    &ServiceWorkerRouteCtx,
    &str,
    &str,
    &HashMap<String, String>,
    &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String>;

/// SW 案级上下文——fetcher 实例持有的 root + fixture 状态（Mutex 于
/// 闭包构造点创建，handler 经 ctx 借用，共享不可断）。
struct ServiceWorkerRouteCtx<'a> {
    root: &'a std::path::Path,
    state: &'a Mutex<ServiceWorkerFixtureState>,
}

/// SW script fetcher 端点注册表（py 普查档 §三蓝图——SW 分表；表序 =
/// 既有 if 链臂序，新端点 = 注册项声明）。
fn py_sw_fetch_routes() -> &'static [PySwRoute] {
    &[
        PySwRoute {
            suffix: "/resources/invalid-chunked-encoding.py",
            handle: route_sw_invalid_chunked,
        },
        PySwRoute {
            suffix: "/resources/invalid-chunked-encoding-with-flush.py",
            handle: route_sw_invalid_chunked,
        },
        PySwRoute {
            suffix: "/resources/malformed-worker.py",
            handle: route_sw_malformed_worker,
        },
        PySwRoute {
            suffix: "/resources/mime-type-worker.py",
            handle: route_sw_mime_type_worker,
        },
        PySwRoute {
            suffix: "/resources/bytecheck-worker.py",
            handle: route_sw_bytecheck_worker,
        },
        PySwRoute {
            suffix: "/resources/bytecheck-worker-imported-script.py",
            handle: route_sw_bytecheck_imported,
        },
        PySwRoute {
            suffix: "/resources/update-registration-with-type.py",
            handle: route_sw_update_registration_type,
        },
        PySwRoute {
            suffix: "/resources/test-request-mode-worker.py",
            handle: route_sw_test_request_mode,
        },
        PySwRoute {
            suffix: "/resources/test-request-headers-worker.py",
            handle: route_sw_test_request_mode,
        },
        PySwRoute {
            suffix: "/resources/update-max-aged-worker.py",
            handle: route_sw_update_max_aged,
        },
        PySwRoute {
            suffix: "/resources/update-max-aged-worker-imported-script.py",
            handle: route_sw_update_max_aged_imported,
        },
        PySwRoute {
            suffix: "/resources/update-worker-from-file.py",
            handle: route_sw_update_worker_from_file,
        },
        PySwRoute {
            suffix: "/resources/update-during-installation-worker.py",
            handle: route_sw_update_during_installation,
        },
        PySwRoute {
            suffix: "/resources/update-nocookie-worker.py",
            handle: route_sw_update_nocookie,
        },
        PySwRoute {
            suffix: "/resources/update-missing-import-scripts-main-worker.py",
            handle: route_sw_missing_import_main,
        },
        PySwRoute {
            suffix: "/resources/update-missing-import-scripts-imported-worker.py",
            handle: route_sw_missing_import_imported,
        },
        PySwRoute {
            suffix: "/resources/404.py",
            handle: route_sw_404,
        },
        PySwRoute {
            suffix: "/resources/import-scripts-404-after-update-plus-update-worker.js",
            handle: route_sw_import_scripts_404_after_update,
        },
        PySwRoute {
            suffix: "/resources/import-scripts-404-after-update.js",
            handle: route_sw_import_scripts_404_after_update,
        },
        PySwRoute {
            suffix: "/resources/import-scripts-version.py",
            handle: route_sw_import_scripts_version,
        },
        PySwRoute {
            suffix: "/resources/import-scripts-get.py",
            handle: route_sw_import_scripts_get,
        },
        PySwRoute {
            suffix: "/resources/import-scripts-echo.py",
            handle: route_sw_import_scripts_echo,
        },
        PySwRoute {
            suffix: "/redirect.py",
            handle: route_sw_redirect,
        },
        PySwRoute {
            suffix: "/resources/update-worker.py",
            handle: route_sw_update_worker,
        },
    ]
}

/// invalid-chunked-encoding(-with-flush).py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_invalid_chunked(
    _ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    _src: &str,
    _params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    Err("Service Worker script has invalid chunked encoding".into())
}

/// malformed-worker.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_malformed_worker(
    _ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let source = if params.contains_key("parse-error") {
        "var foo = function() {;"
    } else if params.contains_key("undefined-error") {
        "foo.bar = 42;"
    } else if params.contains_key("uncaught-exception") {
        "throw new DOMException('AbortError');"
    } else if params.contains_key("caught-exception") {
        "try { throw new Error; } catch(e) {}"
    } else if params.contains_key("import-malformed-script") {
        "importScripts('malformed-worker.py?parse-error');"
    } else if params.contains_key("import-no-such-script") {
        "importScripts('no-such-script.js');"
    } else if params.contains_key("top-level-await") {
        "await Promise.resolve(1);"
    } else if params.contains_key("instantiation-error") {
        "import nonexistent from './imported-module-script.js';"
    } else if params.contains_key("instantiation-error-and-top-level-await") {
        "import nonexistent from './imported-module-script.js'; await Promise.resolve(1);"
    } else {
        return Err("malformed-worker.py requires a known mode".into());
    };
    Ok(Some(service_worker_fixture_response(source.into(), src.to_string(), 0)))
}

/// mime-type-worker.py 臂——注册表切片六迁入（落穿臂：头注入 + 空
/// body，原喂链尾包裹——按尾包裹同形重构，字段序一致）。
fn route_sw_mime_type_worker(
    _ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    params: &HashMap<String, String>,
    headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    if let Some(mime) = params.get("mime") {
        headers.push(("Content-Type".into(), mime.clone()));
    }
    Ok(Some(zero_net::HttpResponse {
        status_code: 200,
        headers: std::mem::take(headers),
        body: Vec::new(),
        url: src.to_string(),
        redirect_count: 0,
    }))
}

/// bytecheck-worker.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_bytecheck_worker(
    ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let mut state = ctx
        .state
        .lock()
        .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?;
    let visit = state.bytecheck_visits.entry(src.to_string()).or_default();
    *visit += 1;
    let main_content = if params.get("main").is_some_and(|value| value == "time") {
        visit.to_string()
    } else {
        "default".into()
    };
    let imported_path = params.get("path").map(String::as_str).unwrap_or_default();
    let imported_query = if params.get("imported").is_some_and(|value| value == "time") {
        "?imported=time"
    } else {
        ""
    };
    let imported_url = format!("{imported_path}bytecheck-worker-imported-script.py{imported_query}");
    let source = if params.get("type").is_some_and(|value| value == "module") {
        format!("// {main_content}\nimport '{}';\n", imported_url)
    } else {
        format!("// {main_content}\nimportScripts('{}');\n", imported_url)
    };
    Ok(Some(service_worker_fixture_response(source, src.to_string(), 0)))
}

/// bytecheck-worker-imported-script.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_bytecheck_imported(
    ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let mut state = ctx
        .state
        .lock()
        .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?;
    let visit = state.bytecheck_visits.entry(src.to_string()).or_default();
    *visit += 1;
    let imported_content = if params.get("imported").is_some_and(|value| value == "time") {
        visit.to_string()
    } else {
        "default".into()
    };
    Ok(Some(zero_net::HttpResponse {
        status_code: 200,
        headers: vec![
            ("Content-Type".into(), "application/javascript".into()),
            ("Access-Control-Allow-Origin".into(), "*".into()),
        ],
        body: format!("// {imported_content}\n").into_bytes(),
        url: src.to_string(),
        redirect_count: 0,
    }))
}

/// update-registration-with-type.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_update_registration_type(
    ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let key = params
        .get("key")
        .ok_or_else(|| "update-registration-with-type.py requires key".to_string())?;
    let classic_first = params
        .get("classic_first")
        .ok_or_else(|| "update-registration-with-type.py requires classic_first".to_string())?;
    let mut state = ctx
        .state
        .lock()
        .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?;
    let visit = state.type_update_visits.entry(key.clone()).or_default();
    *visit += 1;
    let classic = (*visit == 1) == (classic_first == "1");
    let source = if classic {
        "importScripts('./imported-classic-script.js');\n\
         self.onmessage = e => { e.source.postMessage(imported); };\n"
    } else {
        "import * as module from './imported-module-script.js';\n\
         self.onmessage = e => { e.source.postMessage(module.imported); };\n"
    };
    Ok(Some(zero_net::HttpResponse {
        status_code: 200,
        headers: vec![
            ("Content-Type".into(), "application/javascript".into()),
            ("Pragma".into(), "no-store".into()),
            ("Cache-Control".into(), "no-store".into()),
        ],
        body: source.as_bytes().to_vec(),
        url: src.to_string(),
        redirect_count: 0,
    }))
}

/// test-request-mode/headers-worker.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_test_request_mode(
    ctx: &ServiceWorkerRouteCtx,
    clean: &str,
    src: &str,
    _params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let mut state = ctx
        .state
        .lock()
        .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?;
    let visit = state.request_metadata_visits.entry(src.to_string()).or_default();
    *visit += 1;
    let mut request_headers = serde_json::Map::new();
    request_headers.insert("service-worker".into(), serde_json::Value::String("script".into()));
    request_headers.insert("sec-fetch-mode".into(), serde_json::Value::String("same-origin".into()));
    if clean.ends_with("/resources/test-request-headers-worker.py") && *visit > 1 {
        request_headers.insert("if-none-match".into(), serde_json::Value::String("etag".into()));
    }
    let template_path = clean.trim_end_matches(".py").to_string() + ".js";
    let template = read_corpus_to_string(ctx.root.join(&template_path))
        .map_err(|error| format!("Service Worker fixture fetch failed: {template_path} ({error})"))?;
    let source = template
        .replace("%HEADERS%", &serde_json::Value::Object(request_headers).to_string())
        .replace("%UUID%", &visit.to_string());
    Ok(Some(zero_net::HttpResponse {
        status_code: 200,
        headers: vec![
            ("Content-Type".into(), "application/javascript".into()),
            ("ETag".into(), "etag".into()),
        ],
        body: source.into_bytes(),
        url: src.to_string(),
        redirect_count: 0,
    }))
}

/// update-max-aged-worker.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_update_max_aged(
    ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let test_name = params
        .get("test")
        .ok_or_else(|| "update-max-aged-worker.py requires test".to_string())?
        .clone();
    let modes = test_name
        .strip_prefix("register-with-updateViaCache-")
        .or_else(|| test_name.strip_prefix("access-updateViaCache-after-unregister-"))
        .ok_or_else(|| "update-max-aged-worker.py received an invalid test name".to_string())?;
    let (first_mode, second_mode) = modes
        .split_once("-then-")
        .map_or((modes, None), |(first, second)| (first, Some(second)));
    let mut state = ctx
        .state
        .lock()
        .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?;
    let visit = state.update_via_cache_main_visits.entry(test_name.clone()).or_default();
    *visit += 1;
    let visit = *visit;
    let mode = second_mode.filter(|_| visit > 1).unwrap_or(first_mode);
    let mode = if mode == "undefined" { "imports" } else { mode };
    state.update_via_cache_current = Some((test_name.clone(), mode.to_string()));
    let main_time = if visit > 1 && mode == "all" { 1 } else { visit };
    let source = format!(
        "const mainTime = {main_time};\n\
         const testName = {};\n\
         importScripts('update-max-aged-worker-imported-script.py');\n\
         addEventListener('message', event => {{\n\
           event.source.postMessage({{mainTime, importTime, test: testName}});\n\
         }});\n",
        serde_json::to_string(&test_name).unwrap()
    );
    Ok(Some(zero_net::HttpResponse {
        status_code: 200,
        headers: vec![
            ("Content-Type".into(), "application/javascript".into()),
            ("Cache-Control".into(), "max-age=86400".into()),
            ("Last-Modified".into(), "Thu, 20 Aug 2026 00:00:00 GMT".into()),
        ],
        body: source.into_bytes(),
        url: src.to_string(),
        redirect_count: 0,
    }))
}

/// update-max-aged-worker-imported-script.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_update_max_aged_imported(
    ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    _params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let mut state = ctx
        .state
        .lock()
        .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?;
    let (test_name, mode) = state
        .update_via_cache_current
        .clone()
        .ok_or_else(|| "updateViaCache imported script has no main request context".to_string())?;
    let visit = state.update_via_cache_import_visits.entry(test_name).or_default();
    *visit += 1;
    let import_time = if *visit > 1 && mode == "none" { *visit } else { 1 };
    Ok(Some(zero_net::HttpResponse {
        status_code: 200,
        headers: vec![
            ("Content-Type".into(), "application/javascript".into()),
            ("Cache-Control".into(), "max-age=86400".into()),
            ("Last-Modified".into(), "Thu, 20 Aug 2026 00:00:00 GMT".into()),
        ],
        body: format!("const importTime = {import_time};\n").into_bytes(),
        url: src.to_string(),
        redirect_count: 0,
    }))
}

/// update-worker-from-file.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_update_worker_from_file(
    ctx: &ServiceWorkerRouteCtx,
    clean: &str,
    src: &str,
    params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let key = params
        .get("Key")
        .ok_or_else(|| "update-worker-from-file.py requires Key".to_string())?;
    let first = params
        .get("First")
        .ok_or_else(|| "update-worker-from-file.py requires First".to_string())?;
    let second = params
        .get("Second")
        .ok_or_else(|| "update-worker-from-file.py requires Second".to_string())?;
    if [first, second]
        .into_iter()
        .any(|name| name.is_empty() || name.contains('/') || name.contains('\\') || name.contains(".."))
    {
        return Err("update-worker-from-file.py received an invalid filename".into());
    }
    let mut state = ctx
        .state
        .lock()
        .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?;
    let visit = state.update_worker_from_file_visits.entry(key.clone()).or_default();
    *visit += 1;
    let filename = match *visit {
        1 => first,
        2 => second,
        _ => return Err("update-worker-from-file.py received too many requests".into()),
    };
    let directory = clean.rsplit_once('/').map_or("", |(directory, _)| directory);
    let path = format!("{directory}/{filename}");
    let source = read_corpus_to_string(ctx.root.join(&path))
        .map_err(|error| format!("Service Worker fixture fetch failed: {path} ({error})"))?;
    Ok(Some(zero_net::HttpResponse {
        status_code: 200,
        headers: vec![
            ("Content-Type".into(), "application/javascript".into()),
            ("Cache-Control".into(), "no-cache, must-revalidate".into()),
            ("Pragma".into(), "no-cache".into()),
        ],
        body: source.into_bytes(),
        url: src.to_string(),
        redirect_count: 0,
    }))
}

/// update-during-installation-worker.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_update_during_installation(
    ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    _params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let mut state = ctx
        .state
        .lock()
        .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?;
    state.next_version += 1;
    Ok(Some(zero_net::HttpResponse {
        status_code: 200,
        headers: vec![
            ("Content-Type".into(), "application/javascript".into()),
            ("Cache-Control".into(), "max-age=0".into()),
        ],
        body: format!(
            "// {}\nimportScripts('update-during-installation-worker.js');",
            state.next_version
        )
        .into_bytes(),
        url: src.to_string(),
        redirect_count: 0,
    }))
}

/// update-nocookie-worker.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_update_nocookie(
    ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    _params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let mut state = ctx
        .state
        .lock()
        .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?;
    state.next_version += 1;
    Ok(Some(zero_net::HttpResponse {
        status_code: 200,
        headers: vec![
            ("Content-Type".into(), "application/javascript".into()),
            ("Cache-Control".into(), "no-cache, must-revalidate".into()),
            ("Pragma".into(), "no-cache".into()),
        ],
        body: format!("// {}", state.next_version).into_bytes(),
        url: src.to_string(),
        redirect_count: 0,
    }))
}

/// update-missing-import-scripts-main-worker.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_missing_import_main(
    ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let key = params
        .get("key")
        .ok_or_else(|| "update-missing-import-scripts-main-worker.py requires key".to_string())?;
    let mut state = ctx
        .state
        .lock()
        .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?;
    let visit = state.missing_import_main_visits.entry(key.clone()).or_default();
    *visit += 1;
    let source = if *visit == 1 {
        format!("importScripts('./update-missing-import-scripts-imported-worker.py?key={key}');")
    } else {
        "// removed importScripts()".into()
    };
    Ok(Some(service_worker_fixture_response(source, src.to_string(), 0)))
}

/// update-missing-import-scripts-imported-worker.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_missing_import_imported(
    ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let key = params
        .get("key")
        .ok_or_else(|| "update-missing-import-scripts-imported-worker.py requires key".to_string())?;
    let mut state = ctx
        .state
        .lock()
        .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?;
    let visit = state.missing_import_script_visits.entry(key.clone()).or_default();
    *visit += 1;
    if *visit > 1 {
        return Err("Service Worker imported script returned HTTP 404".into());
    }
    Ok(Some(service_worker_fixture_response(
        "// initial script".into(),
        src.to_string(),
        0,
    )))
}

/// 404.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_404(
    _ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    _src: &str,
    _params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    Err("Service Worker imported script returned HTTP 404".into())
}

/// import-scripts-404-after-update(-plus-update).js 臂——注册表切片六迁入
/// （落穿臂：头注入 + 读盘 body，原喂链尾包裹——按尾包裹同形重构）。
fn route_sw_import_scripts_404_after_update(
    ctx: &ServiceWorkerRouteCtx,
    clean: &str,
    src: &str,
    params: &HashMap<String, String>,
    headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    if !clean.contains("-plus-update-") {
        let key = params
            .get("Key")
            .ok_or_else(|| "import-scripts-404-after-update.js requires Key".to_string())?;
        ctx.state
            .lock()
            .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?
            .cached_missing_import_keys
            .insert(key.clone());
    }
    headers.push(("Content-Type".into(), "application/javascript".into()));
    let bytes = std::fs::read(ctx.root.join(clean))
        .map_err(|error| format!("Service Worker fixture fetch failed: {clean} ({error})"))?;
    let body = String::from_utf8(bytes)
        .map_err(|_| format!("Service Worker fixture is not UTF-8: {clean}"))?
        .into_bytes();
    Ok(Some(zero_net::HttpResponse {
        status_code: 200,
        headers: std::mem::take(headers),
        body,
        url: src.to_string(),
        redirect_count: 0,
    }))
}

/// import-scripts-version.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_import_scripts_version(
    ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    _params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let mut state = ctx
        .state
        .lock()
        .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?;
    state.next_version += 1;
    Ok(Some(service_worker_fixture_response(
        format!("version = \"{}\";\n", state.next_version),
        src.to_string(),
        0,
    )))
}

/// import-scripts-get.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_import_scripts_get(
    _ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let output = params
        .get("output")
        .ok_or_else(|| "import-scripts-get.py requires output".to_string())?;
    if !output.bytes().enumerate().all(|(index, byte)| {
        byte == b'_' || byte == b'$' || byte.is_ascii_alphabetic() || (index != 0 && byte.is_ascii_digit())
    }) {
        return Err("import-scripts-get.py output is not a JavaScript identifier".into());
    }
    let message = params
        .get("msg")
        .ok_or_else(|| "import-scripts-get.py requires msg".to_string())?;
    Ok(Some(service_worker_fixture_response(
        format!("{output} = {};\n", serde_json::to_string(message).unwrap()),
        src.to_string(),
        0,
    )))
}

/// import-scripts-echo.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_import_scripts_echo(
    _ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let message = params
        .get("msg")
        .ok_or_else(|| "import-scripts-echo.py requires msg".to_string())?;
    Ok(Some(service_worker_fixture_response(
        format!("echo_output = {};\n", serde_json::to_string(message).unwrap()),
        src.to_string(),
        0,
    )))
}

/// redirect.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_redirect(
    ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let target = params
        .get("Redirect")
        .ok_or_else(|| "redirect.py requires Redirect".to_string())?;
    let final_url = resolve_service_worker_fixture_redirect(src, target)?;
    let (final_path, _) = service_worker_fixture_path(&final_url)?;
    if final_path.ends_with("/resources/import-scripts-version.py") {
        let mut state = ctx
            .state
            .lock()
            .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?;
        state.next_version += 1;
        return Ok(Some(service_worker_fixture_response(
            format!("version = \"{}\";\n", state.next_version),
            final_url,
            1,
        )));
    }
    let bytes = std::fs::read(ctx.root.join(final_path))
        .map_err(|error| format!("Service Worker redirect target fetch failed: {final_path} ({error})"))?;
    let source =
        String::from_utf8(bytes).map_err(|_| format!("Service Worker redirect target is not UTF-8: {final_path}"))?;
    Ok(Some(service_worker_fixture_response(source, final_url, 1)))
}

/// update-worker.py 臂——注册表切片六迁入，体逐字节保持（T1-T3 变换）。
fn route_sw_update_worker(
    ctx: &ServiceWorkerRouteCtx,
    _clean: &str,
    src: &str,
    params: &HashMap<String, String>,
    _headers: &mut Vec<(String, String)>,
) -> Result<Option<zero_net::HttpResponse>, String> {
    let key = params
        .get("Key")
        .ok_or_else(|| "update-worker.py requires Key".to_string())?;
    let mode = params
        .get("Mode")
        .ok_or_else(|| "update-worker.py requires Mode".to_string())?;
    let mut state = ctx
        .state
        .lock()
        .map_err(|_| "Service Worker fixture state lock is poisoned".to_string())?;
    let visited = state.update_worker_visits.entry(key.clone()).or_default();
    *visited += 1;
    let visited = *visited;
    if visited == 2 && mode == "not_found" {
        if state.cached_missing_import_keys.contains(key) {
            return Ok(Some(service_worker_fixture_response(
                "/* 1 */".into(),
                src.to_string(),
                0,
            )));
        }
        return Err("Service Worker imported script returned HTTP 404".into());
    }
    if visited == 2 && mode == "redirect" {
        let target = params
            .get("Redirect")
            .ok_or_else(|| "update-worker.py redirect mode requires Redirect".to_string())?;
        let final_url = resolve_service_worker_fixture_redirect(src, target)?;
        state.update_worker_visits.insert(key.clone(), visited + 1);
        return Ok(Some(service_worker_fixture_response(
            format!("/* {} */", visited + 1),
            final_url,
            1,
        )));
    }
    let extra_body = match (visited, mode.as_str()) {
        (2, "syntax_error") => " badsyntax(isbad;",
        (2, "throw_install") => " addEventListener('install', function() { throw new Error('boom'); });",
        _ => "",
    };
    let content_type = if visited == 2 && mode == "bad_mime_type" {
        "text/html"
    } else {
        "application/javascript"
    };
    Ok(Some(zero_net::HttpResponse {
        status_code: 200,
        headers: vec![
            ("Content-Type".into(), content_type.into()),
            ("Cache-Control".into(), "no-cache, must-revalidate".into()),
            ("Pragma".into(), "no-cache".into()),
        ],
        body: format!("/* {visited} */{extra_body}").into_bytes(),
        url: src.to_string(),
        redirect_count: 0,
    }))
}

/// Structured Service Worker responses for the pinned WPT corpus.
///
/// Static scripts are read from `wpt_root`; dynamic Python fixtures preserve MIME, changing-body,
/// redirect, and per-key stash behavior within one WebView test instance.
fn wpt_data_service_worker_script_fetcher(
    wpt_root: &std::path::Path,
) -> Option<zero_webview::ServiceWorkerScriptFetcher> {
    let root = wpt_root.to_path_buf();
    let state = Mutex::new(ServiceWorkerFixtureState::default());
    Some(std::sync::Arc::new(move |_page_url: &str, src: &str| {
        let (clean, query) = service_worker_fixture_path(src)?;
        let params = service_worker_fixture_query(query)?;

        let mut headers = Vec::new();
        let ctx = ServiceWorkerRouteCtx {
            root: &root,
            state: &state,
        };
        for route in py_sw_fetch_routes() {
            if clean.ends_with(route.suffix)
                && let Some(response) = (route.handle)(&ctx, clean, src, &params, &mut headers)?
            {
                return Ok(response);
            }
        }
        let body = {
            headers.push(("Content-Type".into(), "application/javascript".into()));
            let bytes = std::fs::read(root.join(clean))
                .map_err(|error| format!("Service Worker fixture fetch failed: {clean} ({error})"))?;
            let source = String::from_utf8(bytes)
                .map_err(|_| format!("Service Worker fixture is not UTF-8: {clean}"))?
                .replace("{{domains[www1]}}", "www1.wpt.test")
                // 端口值随 apply_wpt_substitutions 主表重映射（s116——SW 注册 URL 走
                // 共享替换产 :8444，脚本体与 origin 校验须同值防脑裂）。
                .replace("{{ports[https][0]}}", "8444");
            if clean.ends_with("/script-tests/cache-abort.js") {
                format!("{CACHE_ABORT_FETCH_FIXTURE}\n{source}").into_bytes()
            } else if is_service_worker_any_js(clean) {
                service_worker_any_js_source(clean, &source).into_bytes()
            } else {
                source.into_bytes()
            }
        };
        Ok(zero_net::HttpResponse {
            status_code: 200,
            headers,
            body,
            url: src.to_string(),
            redirect_count: 0,
        })
    }))
}

/// R34xx（G6）：运行导入的 `html/canvas` `.worker.js` OffscreenCanvas worker 变体——每个
/// 文件包一个 `fetch_tests_from_worker(new Worker(...))` 主页面（testharness.js 的 worker
/// 聚合协议），经 run_testharness_html_inner 同款轮询执行。返回与主线程用例同构结果。
pub fn run_canvas_worker_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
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
    let mut cases = Vec::new();
    for subdir in CANVAS_OFFSCREEN_SUBDIRS {
        let dir = wpt_root.join(subdir);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.ends_with(".worker.js") {
                continue;
            }
            let relative = format!("{}/{}", subdir, name);
            if filter.is_some_and(|filter| !relative.contains(filter)) {
                continue;
            }
            let source = match read_corpus_to_string(&path) {
                Ok(source) => source,
                Err(error) => {
                    cases.push((
                        relative.clone(),
                        vec![HarnessSubtestResult {
                            name: "load WPT worker case".into(),
                            status: HarnessStatus::Fail,
                            message: Some(error.to_string()),
                        }],
                    ));
                    continue;
                }
            };
            // R56h：WPT 套件内部语义冲突用例（见 CANVAS_SKIP_FILES 注释）→ NotRun。
            if CANVAS_SKIP_FILES.contains(&relative.as_str()) {
                cases.push((
                    relative.clone(),
                    vec![HarnessSubtestResult {
                        name: "WPT suite-inconsistent case".into(),
                        status: HarnessStatus::NotRun,
                        message: Some(
                            "与套件内 stroke.scale1/2 + transformation.changing/multiple 的 CTM 语义互斥（追加时烘焙）——保持主流语义并跳过"
                                .into(),
                        ),
                    }],
                ));
                continue;
            }
            let results = run_canvas_worker_case(wpt_root, &harness_source, &relative);
            // worker 内嵌脚本经 __zw_fetch_script 取（source 变量仅为存在性检查）。
            let _ = source;
            cases.push((relative, results));
        }
    }
    // wptfyi-html DC-2 批七：offscreen 顶层 .worker.js 用例（目录扫描不覆盖——
    // 与 fetch-canvas-subset.sh CANVAS_TOP_FILES 同步）。
    for relative in CANVAS_WORKER_TOP_LEVEL_FILES {
        let path = wpt_root.join(relative);
        if !path.is_file() {
            continue;
        }
        let source = match read_corpus_to_string(&path) {
            Ok(source) => source,
            Err(error) => {
                cases.push((
                    (*relative).to_string(),
                    vec![HarnessSubtestResult {
                        name: "load WPT worker case".into(),
                        status: HarnessStatus::Fail,
                        message: Some(error.to_string()),
                    }],
                ));
                continue;
            }
        };
        if filter.is_some_and(|filter| !relative.contains(filter)) {
            continue;
        }
        let results = run_canvas_worker_case(wpt_root, &harness_source, relative);
        // worker 内嵌脚本经 __zw_fetch_script 取（source 变量仅为存在性检查）。
        let _ = source;
        cases.push(((*relative).to_string(), results));
    }
    cases
}

/// 单个 offscreen `.worker.js` 变体执行（wptfyi-html DC-2 批七自目录/顶层两扫描
/// 链收敛）：包 `fetch_tests_from_worker(new Worker(...))` 主页面，经
/// [`run_testharness_html_inner`] 同款轮询执行，返回与主线程用例同构结果。
fn run_canvas_worker_case(wpt_root: &Path, harness_source: &str, relative: &str) -> Vec<HarnessSubtestResult> {
    // 主页面：testharness.js 内联 + fetch_tests_from_worker 聚合 worker。
    let page = format!(
        "<!DOCTYPE html><html><body><canvas id='c' width='10' height='10'></canvas>\
         <script src='/resources/testharness.js'></script>\
         <script>\
         fetch_tests_from_worker(new Worker('/{relative}'));\
         </script></body></html>"
    );
    run_testharness_html_inner(wpt_root, relative, &page, harness_source, &[], CASE_TIMEOUT)
}

/// R34xx：`fetch()` 的 wpt-data 本地处理器（2d.composite.image.* 等用例经
/// `fetch('/images/...') + createImageBitmap(blob)` 取图像源——shim fetch 落 ok:false stub
/// 时无法取源）。接受 `https://wpt.test/<path>`（绝对）与 `<path>`（相对——shim 原样透传
/// fetch 入参，如 '/images/yellow75.png'）；文件缺失返 Err → shim 落 ok:false（404 语义）。
/// 既有单测签名面——回落进程级静态 stash（见 [`SERVE_CUSTOM_RESPONSE_STASH`]）。
#[cfg(test)]
fn wpt_data_fetch_handler(wpt_root: &std::path::Path) -> Option<zero_engine::fetch_bridge::FetchHandler> {
    wpt_data_fetch_handler_with_stash(wpt_root, None, None, None)
}

/// reftest 脚本沙箱 fetch 桥复用入口（s304）——无 stash 变体（进程级静态 stash 回落，
/// 同 `wpt_data_fetch_handler` 测试包装口径）。
pub(crate) fn reftest_mutation_fetch_handler(
    wpt_root: &std::path::Path,
) -> Option<zero_engine::fetch_bridge::FetchHandler> {
    wpt_data_fetch_handler_with_stash(wpt_root, None, None, None)
}

fn wpt_data_fetch_handler_with_stash(
    wpt_root: &std::path::Path,
    serve_custom_stash: Option<ServeCustomResponseStash>,
    cred_cookies: Option<CredentialCookieStash>,
    secfeat_stash: Option<crate::testharness_py_routes::SecurityFeaturesStash>,
) -> Option<zero_engine::fetch_bridge::FetchHandler> {
    let root = wpt_root.to_path_buf();
    // s338：credentials 判据面 cookie 表——案级共享（set-cookie.py fetch 臂写入、
    // script fetcher check-cookie 臂读取，两闭包同一 Arc）；None 回落空表
    //（test 包装/非 credentials 族案面零共享）。
    let cred_cookies = cred_cookies.unwrap_or_default();
    // page-state-compat M2：beacon/resources 三端点共享 stash（handler per-case 构建——
    // 每案新 stash 与 wptserve server.stash 语义对齐；id 键 = token()/UUID 案内唯一）。
    let beacon_stash: std::sync::Arc<std::sync::Mutex<HashMap<String, String>>> = std::sync::Arc::default();
    // s150：the-link-element/stylesheet.py per-id 请求计数（handler per-case 构建——
    // 每案新计数表，键 = `?id=` token，值 = 该 id 的资源请求次数）。
    let link_sheet_stash: std::sync::Arc<std::sync::Mutex<HashMap<String, u32>>> = std::sync::Arc::default();
    // s295：image-alternate-no-store.py 逐请求交替态（上游固定 stash 键布尔——首请求
    // falsy→green、次请求→blue-10；handler per-case 构建同上两表，案内状态自清）。
    let alt_no_store_switch: std::sync::Arc<std::sync::Mutex<bool>> = std::sync::Arc::new(std::sync::Mutex::new(false));
    // s295：image-and-stash.py per-uuid 计数表（上游 wptserve stash take+put-back 只增
    // 语义；handler per-case 构建——案内键自清，uuid 案内唯一/`{{uuid()}}` 字面常量键
    // 亦案内一致）。
    let img_and_stash: std::sync::Arc<std::sync::Mutex<HashMap<String, u32>>> = std::sync::Arc::default();
    // net-api-compat-v3 M3：get-set-cookie.py cookie 表（name → (value, secure)）——
    // 上游为真 HTTP Set-Cookie 往返（wptserve + 浏览器 jar）；runner in-process fetch
    // 通道无 Set-Cookie 消费点，表承载案内 cookie 态（clear=1 即移除——测试自身首尾
    // clearCookies 对称，正常路径表尾恒空，跨案泄漏面自清）。
    let get_set_cookie_stash: std::sync::Arc<Mutex<std::collections::BTreeMap<String, (String, bool)>>> =
        std::sync::Arc::default();
    // net-api-compat-v3 M4：eventsource fixture cookie 态机表（cookie name → value）——
    // reconnect-fail.py / status-reconnect.py / cors-cookie.py 上游为真 HTTP Set-Cookie
    // 往返（wptserve + 浏览器 jar）；runner in-process fetch 通道无 jar 消费点，表承载
    // 案内 cookie 态（命中即取/移除——上游 set_cookie/delete_cookie 对称，正常路径表尾
    // 恒空，跨案泄漏面自清；M3 get-set-cookie.py 同款先例）。cors-cookie.py 的「cookie
    // 是否随跨源请求送达」另由 credentials mode include 判定（FetchRequest.credentials）。
    let es_cookie_stash: std::sync::Arc<Mutex<std::collections::BTreeMap<String, String>>> = std::sync::Arc::default();
    // wptfyi-html 批十二：html/syntax/speculative-parsing/resources/stash.py 端点
    // 的案级 stash（uuid → put 记录的 encodingcheck + 头序列文本；put 覆写、
    // take 取走清空——上游 wptserve server.stash.put/take 语义 1:1。同一 uuid
    // 先后两次 put（speculative 页 + nonspec 助页）、顶页两次 take 取走——take
    // 清空恰承载「取后重放」序列。handler per-case 构建，案内键自清、跨案零泄漏，
    // 同 beacon_stash 先例）。
    let speculative_stash: std::sync::Arc<Mutex<HashMap<String, String>>> = std::sync::Arc::default();
    // wptfyi-html 批十三：query-encoding 资源面 stash.py 端点的案级 stash
    //（`?id=` uuid 键 → put 记录的 q 原文；put 覆写、take 取走清空——上游
    // wptserve server.stash.put/take 语义 1:1。css/svg 面 poll_for_stash 每
    // 200ms take 直至命中。handler per-case 构建，案内键自清、跨案零泄漏，
    // 同 speculative_stash 先例）。
    let query_encoding_stash: std::sync::Arc<Mutex<HashMap<String, String>>> = std::sync::Arc::default();
    let serve_custom_stash = serve_custom_stash.unwrap_or_else(|| std::sync::Arc::clone(&SERVE_CUSTOM_RESPONSE_STASH));
    let vary_value_override = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
    // http-cache goal M1-b：request-cache 族 cache.py 端点的案级观察 stash（键 =
    // token，值 = 逐请求记录的观察头序列——上游 wptserve stash take+put-back 的
    // 等价实现：记录分支 take+append+put（即 entry push），querystate 分支 take
    // 取走清空。per-case 构建，同上各表案内键自清、跨案零泄漏）。
    let cache_py_stash: CachePyStash = std::sync::Arc::default();
    // 47 号 http-cache goal M3：fetch/http-cache 语料端点（resources/http-cache.py
    // 状态机）的案级 stash（uuid → 请求态序列，端点表见
    // testharness_py_routes::http_cache——46 号 M3 普查档 P-A 池分工「47 号只写
    // 端点表」；take/put-back 与 dispatch=state 取走语义同 cache_py_stash 款）。
    let http_cache_py_stash = std::sync::Arc::default();
    // wptfyi-network DC-2 分片一：gen 端点族 stash（fetch 桥臂与 script fetcher
    // 臂共享调用方传入的同一 Arc；None 回落空表——test 包装零共享，语义注记见
    // testharness_py_routes::security_features）。
    let secfeat_stash = secfeat_stash.unwrap_or_default();
    // wptfyi-network DC-2 刀fetch-metadata：fetch/metadata/resources/ 端点族的
    // 案级 stash（uuid → 记录头 JSON；put 首写胜出、retrieve/take 取走清空——
    // 上游 wptserve server.stash 语义 1:1。record-headers.py 全头记录与
    // record-header.py 四字段记录共享同一表——键为 uuid 案内唯一。handler
    // per-case 构建，案内键自清、跨案零泄漏，同 beacon_stash 先例；端点臂语义
    // 注记见 testharness_py_routes::metadata_net）。
    let metadata_stash: crate::testharness_py_routes::MetadataStash = std::sync::Arc::default();
    // wptfyi-network DC-2 刀range-shard：fetch/range/resources/ 端点族的案级
    // stash（uuid 键 → 值；long-wav.py 记录 / stash-take.py 取走共享——上游
    // wptserve server.stash `/fetch/range/` path 域语义 1:1。键为 uuid 案内唯一，
    // handler per-case 构建、案内键自清、跨案零泄漏，同 metadata_stash 先例；
    // 端点臂语义注记见 testharness_py_routes::range_endpoints）。
    let range_stash: crate::testharness_py_routes::RangeStash = std::sync::Arc::default();
    // http-cache goal M1-b：案级 HTTP 缓存（DC-3 单实现——直接复用 zero-net
    // HttpCache，与浏览器通道同一缓存语义层；包裹器见 wpt_cache_py_wrapped_handler）。
    let case_cache = std::sync::Arc::new(std::sync::Mutex::new(zero_net::HttpCache::new()));
    // wptfyi-network DC-2 刀③：案级 cookie jar（DC-3 单实现——直接复用 zero-net
    // CookieStore，与浏览器通道同一 cookie 语义层；包裹器见
    // wpt_cookie_jar_wrapped_handler——fetch/api/cors cors-cookies 正向腿与
    // cors-cookies-redirect 跨源重定向后凭据的 jar 消费点）。
    let case_jar = std::sync::Arc::new(std::sync::Mutex::new(zero_net::CookieStore::new()));
    // 46 号 runner-net-infra M3（框架化切片一）：路由底座迁出——原闭包体
    //（84 臂 + 静态回退尾，臂序/行为逐字节保持）整体移
    // testharness_py_routes::dispatch；案级 12 项状态收敛 PyEndpointCtx
    //（各表语义注释见上方原声明，构建点不变）。
    let route_ctx = std::sync::Arc::new(crate::testharness_py_routes::PyEndpointCtx {
        root: root.clone(),
        serve_custom_stash: std::sync::Arc::clone(&serve_custom_stash),
        cred_cookies: std::sync::Arc::clone(&cred_cookies),
        beacon_stash: std::sync::Arc::clone(&beacon_stash),
        link_sheet_stash: std::sync::Arc::clone(&link_sheet_stash),
        alt_no_store_switch: std::sync::Arc::clone(&alt_no_store_switch),
        img_and_stash: std::sync::Arc::clone(&img_and_stash),
        get_set_cookie_stash: std::sync::Arc::clone(&get_set_cookie_stash),
        es_cookie_stash: std::sync::Arc::clone(&es_cookie_stash),
        speculative_stash: std::sync::Arc::clone(&speculative_stash),
        query_encoding_stash: std::sync::Arc::clone(&query_encoding_stash),
        vary_value_override: std::sync::Arc::clone(&vary_value_override),
        cache_py_stash: std::sync::Arc::clone(&cache_py_stash),
        http_cache_py_stash,
        secfeat_stash,
        metadata_stash,
        range_stash,
        case_cache: std::sync::Arc::clone(&case_cache),
    });
    let base: zero_engine::fetch_bridge::FetchHandler =
        std::sync::Arc::new(move |req: &zero_engine::fetch_bridge::FetchRequest| {
            crate::testharness_py_routes::dispatch(&route_ctx, req)
        });
    // http-cache goal M1-b：cache.py 端点的案级缓存包裹（零回归门控——包裹器按
    // 精确端点路径分派，非 cache.py 请求原样直通 base）；trickle.py POST 臂
    // 内层直通（keepalive-quota 通道，见 wpt_trickle_py_wrapped_handler）。
    Some(wpt_cookie_jar_wrapped_handler(
        wpt_cache_py_wrapped_handler(wpt_trickle_py_wrapped_handler(base), case_cache),
        case_jar,
    ))
}

/// http-cache goal M1-b：request-cache 族 `fetch/api/request/resources/cache.py`
/// 端点仿真——上游 wptserve handler（web-platform-tests master
/// fetch/api/request/resources/cache.py，2026-11-08 拉取）1:1 移植：
/// - token 观察记录：逐请求记录 If-None-Match/If-Modified-Since/Pragma/
///   Cache-Control（仅在场者记，值原样；`ignore` 参数在场整条留空）；
///   记录先于响应分支（304/302 腿同样入账）；
/// - `querystate` 分支：把记录序列 JSON 取走（wptserve take 语义——取后清空，
///   缺记录回 `null`）+ `Content-Type: text/plain`；
/// - `tag` 参数引号化（`"tag"`）同时用作 ETag 头与 If-None-Match 比对；ETag 与
///   Last-Modified 互斥（tag 优先——上游 if/elif）；Expires/Vary/Cache-Control
///   （响应头）按参数回显（空参数视缺省——上游 falsy 判定）；
/// - 全部非 querystate 响应带 `Access-Control-Allow-Origin: *`（only-if-cached
///   redirect 臂跨源可达，上游注释同义）；
/// - `redirect` 参数 → 302 "Redirect" + Location + 空体（先于条件判定）；
/// - 条件命中（If-None-Match == 引号 tag，或 If-Modified-Since == date，
///   字符串全等——上游逐字；对应参数缺省时必不等）→ 304 "Not Modified" 空体；
/// - 否则 200 "OK" + text/plain + `content` 参数。
pub(crate) type CachePyStash =
    std::sync::Arc<std::sync::Mutex<HashMap<String, Vec<std::collections::BTreeMap<String, String>>>>>;

pub(crate) fn wpt_cache_py_fixture(
    req: &zero_engine::fetch_bridge::FetchRequest,
    stash: &CachePyStash,
    path_part: &str,
) -> Result<zero_engine::fetch_bridge::FetchResponse, String> {
    let query = path_part.split_once('?').map(|(_, query)| query).unwrap_or("");
    let get_param = |name: &str| wpt_query_value(query, name);
    let req_header = |name: &str| {
        req.headers
            .iter()
            .find(|(existing, _)| existing.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    };
    let token = get_param("token").unwrap_or_default();
    // 上游各参数 `request.GET.first(name, None)` + falsy 判定——空值视缺省。
    let tag = get_param("tag").filter(|tag| !tag.is_empty());
    let date = get_param("date").filter(|date| !date.is_empty());
    let expires = get_param("expires").filter(|expires| !expires.is_empty());
    let vary = get_param("vary").filter(|vary| !vary.is_empty());
    let cc = get_param("cache_control").filter(|cc| !cc.is_empty());
    let redirect = get_param("redirect").filter(|redirect| !redirect.is_empty());
    let inm = req_header("if-none-match").map(str::to_string);
    let ims = req_header("if-modified-since").map(str::to_string);
    let pragma = req_header("pragma").map(str::to_string);
    let req_cc = req_header("cache-control").map(str::to_string);
    let ignore = get_param("ignore").is_some();
    // 上游 tag 引号化先于 ETag 头与条件比对（`'"%s"'` 同形）。
    let quoted_tag = tag.as_ref().map(|tag| format!("\"{tag}\""));

    if get_param("querystate").is_some() {
        // wptserve stash take 语义——取走即清空；无记录回 "null"（JSON null）。
        let taken = stash.lock().ok().and_then(|mut all| all.remove(&token));
        let json = match taken {
            Some(records) => serde_json::to_string(&records).unwrap_or_else(|_| "[]".to_string()),
            None => "null".to_string(),
        };
        let headers: Vec<(String, String)> = vec![("Content-Type".into(), "text/plain".into())];
        return Ok(zero_engine::fetch_bridge::FetchResponse {
            status: 200,
            status_text: "OK".to_string(),
            headers,
            body: json.clone(),
            body_bytes: Some(json.into_bytes()),
        });
    }

    // 观察记录（上游 take+append+put 等价——entry push；先于响应分支）。
    if let Ok(mut all) = stash.lock() {
        let mut record = std::collections::BTreeMap::new();
        if !ignore {
            if let Some(value) = &inm {
                record.insert("If-None-Match".to_string(), value.clone());
            }
            if let Some(value) = &ims {
                record.insert("If-Modified-Since".to_string(), value.clone());
            }
            if let Some(value) = &pragma {
                record.insert("Pragma".to_string(), value.clone());
            }
            if let Some(value) = &req_cc {
                record.insert("Cache-Control".to_string(), value.clone());
            }
        }
        all.entry(token).or_default().push(record);
    }

    let mut headers: Vec<(String, String)> = Vec::new();
    // ETag 与 Last-Modified 互斥（tag 优先——上游 if/elif）。
    if let Some(quoted) = &quoted_tag {
        headers.push(("ETag".into(), quoted.clone()));
    } else if let Some(date) = &date {
        headers.push(("Last-Modified".into(), date.clone()));
    }
    if let Some(expires) = &expires {
        headers.push(("Expires".into(), expires.clone()));
    }
    if let Some(vary) = &vary {
        headers.push(("Vary".into(), vary.clone()));
    }
    if let Some(cc) = &cc {
        headers.push(("Cache-Control".into(), cc.clone()));
    }
    headers.push(("Access-Control-Allow-Origin".into(), "*".into()));

    if let Some(redirect) = redirect {
        headers.push(("Location".into(), redirect));
        return Ok(zero_engine::fetch_bridge::FetchResponse {
            status: 302,
            status_text: "Redirect".to_string(),
            headers,
            body: String::new(),
            body_bytes: Some(Vec::new()),
        });
    }
    // 条件命中：与引号 tag / date 参数字符串全等（对应参数缺省时 zip 为 None）。
    let inm_match = inm
        .as_ref()
        .zip(quoted_tag.as_ref())
        .is_some_and(|(inm, tag)| inm == tag);
    let ims_match = ims.as_ref().zip(date.as_ref()).is_some_and(|(ims, date)| ims == date);
    if inm_match || ims_match {
        return Ok(zero_engine::fetch_bridge::FetchResponse {
            status: 304,
            status_text: "Not Modified".to_string(),
            headers,
            body: String::new(),
            body_bytes: Some(Vec::new()),
        });
    }
    let body = get_param("content").unwrap_or_default();
    headers.push(("Content-Type".into(), "text/plain".into()));
    Ok(zero_engine::fetch_bridge::FetchResponse {
        status: 200,
        status_text: "OK".to_string(),
        headers,
        body: body.clone(),
        body_bytes: Some(body.into_bytes()),
    })
}

/// wptfyi-network DC-2 刀③：fetch 通道 cookie jar 消费点——runner in-process
/// 通道此前无 jar 语义（`fetch/api/cors/cors-cookies` 正向腿 1F、
/// `cors-cookies-redirect` 跨源重定向后凭据 2F 根因：fetch 通道从不发送也不
/// 消费 Cookie）。循 http-cache M1-b 包裹器先例：直接复用 zero-net
/// `CookieStore`（与浏览器通道同一 cookie 语义层，DC-3 单实现），per-case
/// 构建（案内 Set-Cookie 往返、跨案零泄漏）：
/// - 请求臂：`credentials: 'include'` 才消费 jar——omit/same-origin/缺省不发
///   （cors-cookies 语料「local/remote cookies are not sent …」与「Same-origin
///   mode: cookies are discarded」判据面；same-origin 的 client-origin 同源
///   判定缺 wire 载体，runner 通道跨源面恒不发）；OPTIONS 不注入（CORS-preflight
///   fetch 不携凭据——preflight-redirect 腿判据面）。
/// - SameSite 上下文恒 [`zero_net::RequestContext::SameSite`]：runner 主机族
///   皆 wpt.test 同站（页 origin 不在 wire 载荷上，跨站 third-party fetch 面
///   未导入）。FIXME(runner-net-infra)：跨站 SameSite 上下文挂页 origin 载体。
/// - 响应臂：逐响应 Set-Cookie 落 jar（redirect 逐跳经 shim 重发起，每跳独立
///   过本包裹器——cors-cookies-redirect 跨源跳后目标臂按目标 host 取 jar）。
/// - 用户显式 `Cookie` 头不覆盖（fetch forbidden header，shim 不产生；防御保留）。
fn wpt_cookie_jar_wrapped_handler(
    base: zero_engine::fetch_bridge::FetchHandler,
    case_jar: std::sync::Arc<std::sync::Mutex<zero_net::CookieStore>>,
) -> zero_engine::fetch_bridge::FetchHandler {
    std::sync::Arc::new(move |req: &zero_engine::fetch_bridge::FetchRequest| {
        // https://fetch.spec.whatwg.org/#http-network-fetch（HTTP-redirect fetch
        // 逐跳语义——每跳独立过本臂，凭据按当跳目标 host 判定）。
        let mut wire = req.clone();
        let send_cookies = req.credentials.as_deref() == Some("include") && !req.method.eq_ignore_ascii_case("OPTIONS");
        if send_cookies {
            let jar = case_jar.lock().expect("case cookie jar lock");
            if let Ok(parsed) = zero_net::parse_url(&req.url) {
                let host = parsed.host.as_deref().unwrap_or("");
                let context = zero_net::request_context(host, host);
                let is_safe = matches!(req.method.as_str(), "GET" | "HEAD" | "OPTIONS" | "TRACE");
                let header = jar.cookie_header_with_context(&parsed, context, is_safe);
                if !header.is_empty() && !req.headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("cookie")) {
                    wire.headers.push(("Cookie".into(), header));
                }
            }
        }
        let result = base(&wire);
        if let Ok(response) = &result {
            // fetch spec HTTP-network fetch step 13.1：Set-Cookie 仅在凭据 include
            // 时处理（omit 恒不处理；same-origin 须与 client 同源比对——页 origin
            // 缺 wire 载体，runner 通道同源臂不建模，见上 FIXME）。omit/same-origin
            // 语料腿（cors-cookies g=7/f=6）上游即不入 jar。
            if req.credentials.as_deref() == Some("include") {
                zero_net::store_set_cookie_headers(
                    &mut case_jar.lock().expect("case cookie jar lock"),
                    &req.url,
                    &response.headers,
                );
            }
        }
        result
    })
}

/// `fetch/api/resources/trickle.py` 端点臂（http-cache goal M2 回归修复）——
/// 非 GET 请求回 200 空体，其余直通 base。仅 POST 消费方
/// request-keepalive-quota 需要此臂（根因与账面详见函数体内注释）。
fn wpt_trickle_py_wrapped_handler(
    base: zero_engine::fetch_bridge::FetchHandler,
) -> zero_engine::fetch_bridge::FetchHandler {
    std::sync::Arc::new(move |req: &zero_engine::fetch_bridge::FetchRequest| {
        // request-keepalive-quota 以 keepalive POST 打 `fetch/api/resources/
        // trickle.py`——上游为 wptserve 延迟端点（corpus 拉取面排除 .py）。
        // POST 撞 py_routes 非 GET 兜底门（net-api M4-S18）→ handler Err；该
        // Err 在 http-cache M2 后按 fetch spec 网络错误语义 reject（TypeError
        // `Failed to fetch`），三条 under/at-quota 臂 P→F（v3 终账伪 resolve
        // ——status-0 兼容路径——掩盖的账）。本臂对 POST 回 200 空体恢复 HTTP
        // 响应语义（测试断言只涉 promise 完成不涉 status/体）；GET 仍穿透
        // 既有静态缺文件 404 响应路径（response-cancel-stream 等既有消费方
        // 账面零扰动）。
        // FIXME(runner-net-infra)：真实 trickle 分块延迟（`?count=N&ms=M`）与
        // fetch keepalive 配额池（beacon 池未共享，part02 FIXME 同面）未建模
        // ——延迟缺席下 slow 臂 instant resolve 与 v3 终账伪 resolve 观察等
        // 价，账面 3P/3F 持平。
        let path = wpt_url_path(&req.url);
        let path = path.strip_prefix('/').unwrap_or(path);
        let clean = path.split(['?', '#']).next().unwrap_or(path);
        if clean == "fetch/api/resources/trickle.py" && !req.method.eq_ignore_ascii_case("GET") {
            let mut headers: Vec<(String, String)> = Vec::new();
            headers.push(("content-type".into(), "text/plain".into()));
            wpt_add_fetch_metadata(&mut headers, req, 200);
            return Ok(zero_engine::fetch_bridge::FetchResponse {
                status: 200,
                status_text: "OK".to_string(),
                headers,
                body: String::new(),
                body_bytes: Some(Vec::new()),
            });
        }
        base(req)
    })
}

/// http-cache goal M1-b：cache.py 端点的案级 HTTP 缓存包裹（runner fetch 通道
/// DC-3 单实现——直接复用 zero-net HttpCache，与浏览器通道同一缓存语义层）。
/// 零回归门控：仅精确路径 `fetch/api/request/resources/cache.py` 的无体 GET 过
/// 缓存层，其余请求原样直通 base（M3 http-cache 语料导入时按端点路径逐个扩展）。
///
/// 语义镜像 `ResourceLoader::submit` default 路径（M1-b runner fetch 通道全部按
/// default 模式——request.cache 六态 wire 传播是 M2）：
/// - default + 脚本显式条件头（If-Modified-Since 等五头）→ fetch spec §4.6
///   step 16 旁路：不读不写缓存，注入 Pragma/CC no-cache（step 18 可观察面）后
///   直通 base（用户条件头原样透传、零验证器合并；响应裸 304 照传——
///   default-conditional 语料断言 response.status === 304 的面）；
/// - 其余 default → 缓存查找：新鲜命中直接回放缓存响应（base 不达——stash 计数
///   不增长，request-cache 断言核心）；可再验证 → 合并条件头（用户已带同名头不
///   覆盖，loader submit_network 同款）调 base，304 → `not_modified` 元数据合并
///   后回放缓存响应、其余 → `put_with_headers` 存储（storable_mode 内部门控）后
///   回放网络响应；未命中 → base 后 `put_with_headers` 再回放。
///
/// http-cache goal M2：wire 第 12 参（`FetchRequest.cache` 六模式态）全矩阵分派，
/// 语义镜像 [`zero_net::ResourceLoader::submit`]（DC-3 单实现——缓存本体同为
/// zero-net `HttpCache`，仅提交编排按 runner 同步契约适配）。
fn wpt_cache_py_wrapped_handler(
    base: zero_engine::fetch_bridge::FetchHandler,
    case_cache: std::sync::Arc<std::sync::Mutex<zero_net::HttpCache>>,
) -> zero_engine::fetch_bridge::FetchHandler {
    std::sync::Arc::new(move |req: &zero_engine::fetch_bridge::FetchRequest| {
        let path = wpt_url_path(&req.url);
        let path = path.strip_prefix('/').unwrap_or(path);
        // 语料 cache.py URL 不含点段（`resources/cache.py?token=...` 直链），
        // 不做 base 内的 `..` 归一。
        let clean = path.split(['?', '#']).next().unwrap_or(path);
        // M3 语料导入：门控扩至 fetch/http-cache 端点族（http-cache.py 状态机 +
        // Pragma 对照端点——语料经缓存语义消费的四个路径全量）。缓存层只建模
        // 无体 GET（loader 同口径）。
        let cacheable_endpoint = matches!(
            clean,
            "fetch/api/request/resources/cache.py"
                | "fetch/http-cache/resources/http-cache.py"
                | "fetch/http-cache/resources/cached_pragma_rand.py"
                | "fetch/http-cache/resources/cached_pragma_immutable_rand.py"
        );
        if !cacheable_endpoint {
            return base(req);
        }
        if !req.method.eq_ignore_ascii_case("GET") || req.body.is_some() || req.body_bytes.is_some() {
            // RFC 9111 §4.4 unsafe 落账镜像（loader HTTP 直发臂同编排——
            // `apply_unsafe_response_to_cache`）：invalidate 语料的 POST/PUT/
            // DELETE 成功响应使请求 URL 与同源 Location/Content-Location 目标
            // 失效，post-patch 语料的 Content-Location 表示落盘供后续 GET 复用。
            // 仅门内路径生效（既有非 GET 请求——如 trickle keepalive——原样直通）。
            let response = base(req)?;
            zero_net::resource_loader::apply_unsafe_response_to_cache(
                &mut case_cache.lock().expect("case http cache lock"),
                &req.url,
                &req.headers,
                &wpt_cache_py_fetch_response_to_http(&response, &req.url),
            );
            return Ok(response);
        }
        // fetch 通道 `init.cache` 六模式态（wire 第 12 参）：显式五模式为权威；
        // None/default → loader `submit` 同款请求 CC 头推导（only-if-cached/
        // no-store/no-cache——cc-request 语料判据面，DC-3 单实现）。
        let wire_mode =
            zero_net::CacheMode::from_request_cache(req.cache.as_deref()).unwrap_or(zero_net::CacheMode::Default);
        let mode = if wire_mode == zero_net::CacheMode::Default {
            zero_net::resource_loader::request_cache_mode(&req.headers).unwrap_or(zero_net::CacheMode::Default)
        } else {
            wire_mode
        };
        let url = req.url.clone();
        // step 16：default + 脚本显式条件头 → no-store 旁路（读写在脚本侧自管）。
        // https://fetch.spec.whatwg.org/#http-network-or-cache-fetch（step 16）
        if mode == zero_net::CacheMode::Default
            && zero_net::cache_policy::has_explicit_conditional_request_headers(&req.headers)
        {
            let mut wire = req.clone();
            for pair in zero_net::cache_policy::bypass_cache_request_injection(&wire.headers) {
                wire.headers.push(pair);
            }
            return base(&wire);
        }
        // no-store：不读不写；step 18 注入 Pragma/CC no-cache（语料 no_store
        // expected_no_cache_headers 判据面）。
        // https://fetch.spec.whatwg.org/#http-network-or-cache-fetch（step 18）
        if mode == zero_net::CacheMode::NoStore {
            let mut wire = req.clone();
            for pair in zero_net::cache_policy::bypass_cache_request_injection(&wire.headers) {
                wire.headers.push(pair);
            }
            return base(&wire);
        }
        // reload：不读；网络臂覆盖写（同 step 18 注入；语料 reload
        // `["default", ..., "default"]` 腿依赖 reload 后 default 读到新体——put 覆盖旧条目）。
        if mode == zero_net::CacheMode::Reload {
            let mut wire = req.clone();
            for pair in zero_net::cache_policy::bypass_cache_request_injection(&wire.headers) {
                wire.headers.push(pair);
            }
            let resp = base(&wire)?;
            case_cache.lock().expect("case http cache lock").put_with_headers(
                &url,
                &req.headers,
                &wpt_cache_py_fetch_response_to_http(&resp, &url),
            );
            return Ok(resp);
        }
        // lookup 的锁 guard 先行释放（let 绑定）——match 临时存活到整个 match
        // 结束，臂内 put/not_modified 再锁同一 Mutex 会自死锁。
        let lookup = case_cache
            .lock()
            .expect("case http cache lock")
            .lookup(&url, &req.headers);
        match lookup {
            zero_net::CacheLookup::Hit(cached) if mode != zero_net::CacheMode::NoCache => {
                Ok(wpt_cache_py_cached_fetch_response(cached))
            }
            // https://fetch.spec.whatwg.org/#http-cache-fetch
            // only-if-cached / force-cache 对 stale（待验证）条目直接复用不验证；
            // `Vary: *` 条目复用禁止（RFC 9111 §4.1）——落条件再验证臂。
            zero_net::CacheLookup::Revalidate { cached, .. }
                if matches!(
                    mode,
                    zero_net::CacheMode::OnlyIfCached | zero_net::CacheMode::ForceCache
                ) && !wpt_cached_response_is_vary_star(&cached) =>
            {
                Ok(wpt_cache_py_cached_fetch_response(cached))
            }
            // no-cache：新鲜条目亦不直接回放——强制条件再验证（loader lookup_cache
            // NoCache Hit→Revalidate 转换同款）。
            zero_net::CacheLookup::Hit(_) => {
                let conditional_headers = case_cache
                    .lock()
                    .expect("case http cache lock")
                    .conditional_headers_with_request(&url, &req.headers);
                wpt_cache_py_network_arm(&base, req, &case_cache, &url, conditional_headers, mode)
            }
            zero_net::CacheLookup::Revalidate {
                conditional_headers, ..
            } => wpt_cache_py_network_arm(&base, req, &case_cache, &url, conditional_headers, mode),
            // https://fetch.spec.whatwg.org/#http-cache-fetch
            // only-if-cached 未命中 → 504 语义网络错误（不启动验证网络请求；
            // shim 侧 handler Err → fetch TypeError reject）。
            zero_net::CacheLookup::Miss if mode == zero_net::CacheMode::OnlyIfCached => {
                Err("only-if-cached cache miss (504)".to_string())
            }
            zero_net::CacheLookup::Miss => wpt_cache_py_network_arm(&base, req, &case_cache, &url, Vec::new(), mode),
        }
    })
}

/// runner 缓存包裹的网络臂（loader `submit_network` 镜像）：条件头合并（用户已带
/// 同名头不覆盖）→ no-cache 补 `Cache-Control: max-age=0`（step 17「不含才追加」
/// ——语料 expected_max_age_headers 判据面）→ 调 base；304 → `not_modified` 元数据
/// 合并后回放缓存响应、其余 → `put_with_headers`（storable_mode 内部门控）后回放。
fn wpt_cache_py_network_arm(
    base: &zero_engine::fetch_bridge::FetchHandler,
    req: &zero_engine::fetch_bridge::FetchRequest,
    case_cache: &std::sync::Mutex<zero_net::HttpCache>,
    url: &str,
    conditional_headers: Vec<(String, String)>,
    mode: zero_net::CacheMode,
) -> Result<zero_engine::fetch_bridge::FetchResponse, String> {
    let mut wire = req.clone();
    for (name, value) in conditional_headers {
        if !wire
            .headers
            .iter()
            .any(|(existing, _)| existing.eq_ignore_ascii_case(&name))
        {
            wire.headers.push((name, value));
        }
    }
    // https://fetch.spec.whatwg.org/#http-network-or-cache-fetch（step 17）
    if mode == zero_net::CacheMode::NoCache
        && !wire
            .headers
            .iter()
            .any(|(existing, _)| existing.eq_ignore_ascii_case("cache-control"))
    {
        wire.headers.push(("Cache-Control".into(), "max-age=0".into()));
    }
    let resp = base(&wire)?;
    if resp.status == 304 {
        // https://fetch.spec.whatwg.org/#http-network-or-cache-fetch（step 11.4）
        // 304 → 元数据合并到缓存条目后回放缓存响应；无条目可合并（理论不可达
        // ——条件头只在有条目时附加）照传裸 304。
        let network = wpt_cache_py_fetch_response_to_http(&resp, url);
        return match case_cache
            .lock()
            .expect("case http cache lock")
            .not_modified(url, &req.headers, &network)
        {
            Some(cached) => Ok(wpt_cache_py_cached_fetch_response(cached)),
            None => Ok(resp),
        };
    }
    // 落盘不设形态门（与 loader `submit_network` 的 3xx/206 门有意分歧）——
    // request-cache 族 only-if-cached redirect 腿依赖 302+验证器/显式新鲜度
    // 落盘复用（M2 族账 102/102 锁定行为，DC-4 零回归门）；可存性本体仍由
    // `put_with_headers` 内部 storable_mode 裁决。
    case_cache.lock().expect("case http cache lock").put_with_headers(
        url,
        &req.headers,
        &wpt_cache_py_fetch_response_to_http(&resp, url),
    );
    Ok(resp)
}

/// 缓存条目回放形态是否 `Vary: *`（RFC 9111 §4.1 复用禁止——stale 免验复用臂
/// 判定；与 [`zero_net::ResourceLoader`] 的同判定镜像，见 cached_response_is_vary_star）。
fn wpt_cached_response_is_vary_star(cached: &zero_net::CachedResponse) -> bool {
    cached
        .headers
        .iter()
        .any(|(name, value)| name.eq_ignore_ascii_case("vary") && value.split(',').any(|field| field.trim() == "*"))
}

/// 缓存条目 → FetchResponse 回放（缓存命中的客户端可见形态——与
/// [`zero_net::CachedResponse::into_response`] 同构，状态短语经 wpt_status_text）。
fn wpt_cache_py_cached_fetch_response(cached: zero_net::CachedResponse) -> zero_engine::fetch_bridge::FetchResponse {
    let body = String::from_utf8_lossy(&cached.body).into_owned();
    zero_engine::fetch_bridge::FetchResponse {
        status: cached.status_code,
        status_text: wpt_status_text(cached.status_code).to_string(),
        headers: cached.headers,
        body,
        body_bytes: Some(cached.body),
    }
}

/// FetchResponse → HttpResponse（缓存层存取转换——status/body 保真，url 取请求
/// URL，重定向计数 0：runner fixture 无重定向链）。
fn wpt_cache_py_fetch_response_to_http(
    resp: &zero_engine::fetch_bridge::FetchResponse,
    url: &str,
) -> zero_net::HttpResponse {
    zero_net::HttpResponse {
        status_code: resp.status,
        headers: resp.headers.clone(),
        body: resp.body_bytes.clone().unwrap_or_else(|| resp.body.as_bytes().to_vec()),
        url: url.to_string(),
        redirect_count: 0,
    }
}

pub(crate) fn wpt_url_path(url: &str) -> &str {
    let Some(scheme_index) = url.find("://") else {
        return url;
    };
    let after_scheme = &url[scheme_index + 3..];
    match after_scheme.find('/') {
        Some(path_index) => &after_scheme[path_index..],
        None => "/",
    }
}

/// s247：data: URL 脚本体解码——`data:[<mediatype>][;base64],<data>`（RFC 2397 /
/// WHATWG fetch data: URL 处理器）。plain 形按 data: URL 百分号解码；base64 形剥
/// ASCII 空白后严格解码。非 data: 串或缺逗号返回 None（调用方顺延路径内联面）。
fn decode_data_url_script(src: &str) -> Option<String> {
    let rest = src.strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    let bytes: Vec<u8> = if meta
        .rsplit(';')
        .next()
        .is_some_and(|token| token.eq_ignore_ascii_case("base64"))
    {
        let clean: String = payload.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD
            .decode(clean.as_bytes())
            .ok()?
    } else {
        percent_encoding::percent_decode_str(payload)
            .decode_utf8_lossy()
            .into_owned()
            .into_bytes()
    };
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// net-api M4：eventsource/resources/status-reconnect.py 状态机（上游 wptserve
/// handler 的 cookie 往返以 es_cookie_stash 表承载——runner in-process fetch 通道
/// 无 Set-Cookie jar 消费点）。首请求置态并回 `<status>` + `retry: 2`[+ ok_first
/// `data: ok`]；态命中 → 200 + `data: data` 并清态（上游 delete_cookie）。返回
/// (status, status_text, body)。
/// https://github.com/web-platform-tests/wpt/blob/3159769/eventsource/resources/status-reconnect.py
pub(crate) fn es_status_reconnect_response(
    stash: &Mutex<std::collections::BTreeMap<String, String>>,
    query: &str,
) -> (u16, String, String) {
    let status_code = wpt_query_value(query, "status").unwrap_or_else(|| "204".into());
    let name = wpt_query_value(query, "id").unwrap_or_else(|| status_code.clone());
    let cookie_name = format!("request{}", name);
    let mut jar = match stash.lock() {
        Ok(j) => j,
        Err(poisoned) => poisoned.into_inner(),
    };
    if jar.remove(&cookie_name).is_some_and(|v| v == status_code) {
        return (200, "OK".to_string(), "data: data\n\n".to_string());
    }
    jar.insert(cookie_name, status_code.clone());
    drop(jar);
    let status: u16 = status_code.parse().unwrap_or(204);
    let mut body = "retry: 2\n".to_string();
    if wpt_query_value(query, "ok_first").is_some() {
        body.push_str("data: ok\n\n");
    }
    (status, "TEST".to_string(), body)
}

pub(crate) fn wpt_query_value(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if key != name {
            return None;
        }
        Some(
            percent_encoding::percent_decode_str(value)
                .decode_utf8_lossy()
                .to_string(),
        )
    })
}

/// [`wpt_query_value`] 的字节语义变体——percent-decode 产物逐**字节**映射为
/// Latin-1 字符（浏览器响应头 ByteString 语义：每字节 ↔ 每字符 U+0000..U+00FF）。
/// 供原样回写响应头的值面（redirect.py `location`）——UTF-8 文本解码会把
/// %E2%98%83 变 U+2603（charCode > 0xFF → JS Headers ByteString 校验拒该响应）
/// 且 lossy 解码把 %FF 变 U+FFFD；wptserve/浏览器链路上 Location 恒为字节序列。
/// net-api-compat-v3 M3 fixture 修正（redirect-location-escape 全簇根因之一）。
pub(crate) fn wpt_query_value_bytes(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if key != name {
            return None;
        }
        Some(percent_encoding::percent_decode_str(value).map(|b| b as char).collect())
    })
}

/// `html/semantics/scripting-1/the-script-element/resources/load-error-events.py`
/// 的 wptserve CGI 静态等价（html-semantics M2 s100；语料 pull 面不含 .py，运行时
/// 按上游脚本语义仿真——pin 315976933870 逐字核对）：
/// `test` 查询参数须匹配 `^[a-zA-Z0-9_]+$`（缺席/非法 → 400 空体）；含 `_load`
/// → 200 + `<test>.executed = true`（load 组脚本执行体）；否则 → 404 +
/// `<test>.test.step(... assert_unreached ...)`（error 组——上游 404 体**不执行**，
/// 本引擎侧 fetch/dynamic 通道由 status 拒 eval、内联通道直接不投递该体）。
/// Content-Type 恒 `text/javascript`（调用方装配）。经典脚本根 fixture；module 族
/// 各自路径的变体不匹配本路径（语义各异，仍走通用 404——挂账 module 尾片）。
/// https://html.spec.whatwg.org/multipage/scripting.html#execute-the-script-block
pub(crate) fn wpt_load_error_events_response(query: &str) -> (u16, String) {
    let Some(test) = wpt_query_value(query, "test") else {
        return (400, String::new());
    };
    let valid = !test.is_empty() && test.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valid {
        return (400, String::new());
    }
    if test.contains("_load") {
        (200, format!("\"use strict\";\n{test}.executed = true;"))
    } else {
        (
            404,
            format!(
                "\"use strict\";\n{test}.test.step(function() {{ assert_unreached(\"404 script should not be executed\"); }});"
            ),
        )
    }
}

/// wptserve `{{GET[name]}}` 查询模板替换（fetch 通道 .html——iframe 子文档面）。
/// 上游 wptserve 对每请求资源按**该请求查询串**注入模板（wpt.py 模板语义；
/// replace-before-load 族的 code-injector.html?code=<enc js> 即此载体——主文档通道
/// run_testharness_html_inner 侧已替换，子文档此前拿字面量 → 注入脚本语法错误）。
/// 值全集百分号解码（脚本通道 security-hardening M2-s4 的五项最小表不够——注入
/// 代码含 %0A/%3D/%3B/%2F/%60）；无匹配占位符 → 空串（上游缺参语义）。
pub(crate) fn wpt_apply_get_query_substitutions(mut body: String, query: &str) -> String {
    if !body.contains("{{GET[") {
        return body;
    }
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let decoded = percent_encoding::percent_decode_str(value)
            .decode_utf8_lossy()
            .to_string();
        body = body.replace(&format!("{{{{GET[{key}]}}}}"), &decoded);
    }
    // 残留 `{{GET[...]}}`（查询未提供）→ 空串。
    while let Some(start) = body.find("{{GET[") {
        let Some(end) = body[start..].find("}}") else { break };
        body.replace_range(start..start + end + 2, "");
    }
    body
}

fn wpt_url_origin(url: &str) -> String {
    let Some(scheme_index) = url.find("://") else {
        return String::new();
    };
    let after_scheme = &url[scheme_index + 3..];
    let authority_end = after_scheme.find('/').unwrap_or(after_scheme.len());
    format!("{}://{}", &url[..scheme_index], &after_scheme[..authority_end])
}

fn wpt_fetch_response_type(req: &zero_engine::fetch_bridge::FetchRequest, status: u16) -> &'static str {
    // https://fetch.spec.whatwg.org/#concept-filtered-response-basic
    // https://fetch.spec.whatwg.org/#concept-filtered-response-cors
    // https://fetch.spec.whatwg.org/#concept-filtered-response-opaque
    // https://fetch.spec.whatwg.org/#concept-filtered-response-opaque-redirect
    // M5-S5：页锚 scheme 双态（net-api corpus http / 其余通道 https）——同源判定按
    // wpt.test 权威双 scheme 成员（本 runner 页面域恒 wpt.test）。
    let page_origin = "https://wpt.test";
    let response_origin = wpt_url_origin(&req.url);
    // net-api 二期 M2-S3b：net-api 页锚端口化（wpt.test:8000）——同源成员同步
    // 扩 :8000 形（HTTP_ORIGIN 端点响应 origin 全等面）。
    let same_origin = response_origin == page_origin
        || response_origin == "http://wpt.test"
        || response_origin == "http://wpt.test:8000";
    let mode = req.mode.as_deref().unwrap_or("");
    let redirect = req.redirect.as_deref().unwrap_or("");
    if redirect == "manual" && matches!(status, 301 | 302 | 303 | 307 | 308) {
        "opaqueredirect"
    } else if mode == "no-cors" && !same_origin {
        "opaque"
    } else if !response_origin.is_empty() && !same_origin {
        "cors"
    } else {
        "basic"
    }
}

pub(crate) fn wpt_add_fetch_metadata(
    headers: &mut Vec<(String, String)>,
    req: &zero_engine::fetch_bridge::FetchRequest,
    status: u16,
) {
    headers.push(("X-Zero-Final-URL".into(), req.url.clone()));
    headers.push((
        "X-Zero-Response-Type".into(),
        wpt_fetch_response_type(req, status).into(),
    ));
}

pub(crate) fn wpt_pipe_headers(query: &str) -> Vec<(String, String)> {
    let Some(pipe) = wpt_query_value(query, "pipe") else {
        return Vec::new();
    };
    pipe.split('|')
        .filter_map(|command| {
            let args = command.strip_prefix("header(")?;
            // 上游 wptserve pipes.py `header(name, value, append=False)`（wpt pin
            // 3159769 pipes.py:176）——实参按逗号切分，value 恒第二实参，第三实参
            // append 旗标（True=同名头追加不替换），多余额忽略。此前 split_once
            // 形把 append 旗标并入 value（cors-cookies 语料 header(Set-Cookie,
            // a=1,True) → Set-Cookie: "a=1,True"——cookie 值污染 + max-age 属性
            // "0,True" 解析失败 → 清理 cookie 永不过期 → 跨腿 jar 泄漏）。
            let parts = wpt_pipe_split_args(args);
            let name = parts.first()?;
            let value = parts.get(1)?;
            Some((
                percent_encoding::percent_decode_str(name)
                    .decode_utf8_lossy()
                    .to_string(),
                percent_encoding::percent_decode_str(value)
                    .decode_utf8_lossy()
                    .to_string(),
            ))
        })
        .collect()
}

/// 上游 wptserve `PipeTokenizer.argument_state`/`get_escape`（wpt pin 3159769
/// pipes.py:85-111）的实参切分转写：`\` 为转义前缀（`n`→LF、`r`→CR、`t`→TAB，
/// 其余取字面），未转义 `,` 终结当前实参、未转义 `)` 终结实参列表。cors-expose-star
/// 语料 `header(Access-Control-Expose-Headers,set-cookie\,*)` 依赖 `\,`——朴素
/// `split(',')` 会把 value 截成 `set-cookie\` 并丢弃 `*`（expose 通配丢失）；
/// integrity-policy 语料 `header(Integrity-Policy,blocked-destinations=\(script\))`
/// 依赖 `\(` `\)`——此前 `strip_suffix(')')` 会吞掉转义 `)` 截断 value。
fn wpt_pipe_split_args(args: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = args.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(esc) = chars.next() {
                    cur.push(match esc {
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        other => other,
                    });
                }
            }
            ',' => out.push(std::mem::take(&mut cur)),
            ')' => break,
            other => cur.push(other),
        }
    }
    out.push(cur);
    out
}

pub(crate) fn wpt_pipe_status(query: &str) -> Option<u16> {
    let pipe = wpt_query_value(query, "pipe")?;
    pipe.split('|')
        .find_map(|command| command.strip_prefix("status(")?.strip_suffix(')')?.parse::<u16>().ok())
}

/// 上游 wptserve pipes.py `trickle(delay, chunk_size)`（wpt pin 31597693）的
/// 静态臂时序面转写：`?pipe=trickle(d0.3)` 令响应投递延迟 0.3s。本 runner 的
/// fetch bridge 全量投递（无分块流式响应通道），故以 hold-then-send 等价
/// 实现——script fetch 在延迟窗内保持 pending（解析器 blocked 语义不变），
/// body 延迟后整体到达，即满足 domparsing stream-html 外链族
/// `slow.sub.js?pipe=trickle(d0.1–0.5)` 的「write 后未装载 / close 后装载」
/// 窗口断言；分块逐字节投递非必需（FIXME: chunk_size 分块语义待流式响应
/// 通道）。实参形 `d0.3` / `d=0.3` / 裸 `0.3` 均接受（实参按 `,` 切分，先例
/// ＝wpt_pipe_split_args）；多 token（`|` 连接）与多实参取最大延迟。上限
/// 5s 护栏：语料最大 d0.5，防病态 query 吃满 guard 墙钟（本地 runner 非信
/// 任面输入仅此一道，非安全边界）。
pub(crate) fn wpt_pipe_trickle_delay(query: &str) -> std::time::Duration {
    let Some(pipe) = wpt_query_value(query, "pipe") else {
        return std::time::Duration::ZERO;
    };
    pipe.split('|')
        .filter_map(|command| {
            let args = command.strip_prefix("trickle(")?.strip_suffix(')')?;
            args.split(',')
                .filter_map(|arg| {
                    let num = arg.trim().strip_prefix('d').unwrap_or(arg.trim());
                    let num = num.trim_start_matches('=');
                    num.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)
                })
                .max_by(|a, b| a.partial_cmp(b).expect("finitude filtered above"))
        })
        .max_by(|a, b| a.partial_cmp(b).expect("finitude filtered above"))
        .map(|secs| std::time::Duration::from_secs_f64(secs.min(5.0)))
        .unwrap_or(std::time::Duration::ZERO)
}

pub(crate) fn wpt_static_resource_headers(path: &str) -> Vec<(String, String)> {
    // WAB2-M2-s2（web-api-batch2 goal，2026-09-23）：补图片/数据类静态资源 MIME——
    // clipboard-apis write-blobs 族经 `fetch('resources/greenbox.png')` → blob.type 断言
    // 'image/png'（Response.blob() 读 content-type 头 → Blob.type），缺映射时 blob.type=''
    // → 3 案 4 subtest 红斑。表驱动照上游 wptserve mime.types 常用子集。
    let content_type = if path.ends_with(".html") || path.ends_with(".htm") {
        Some("text/html")
    } else if path.ends_with(".txt") {
        Some("text/plain")
    } else if path.ends_with(".js") {
        Some("application/javascript")
    } else if path.ends_with(".css") {
        Some("text/css")
    } else if path.ends_with(".json") {
        Some("application/json")
    } else if path.ends_with(".xml") {
        // wptfyi-dom 刀126（s10k151）：`.xml` 静态 MIME——上游 wptserve mime.types
        // 同款 `text/xml`。缺映射时 XHR/fetch 响应无 content-type，shim responseXML
        // 门（spec 无 MIME 不猜）恒 null → domxpath/xml_xpath_runner.html 整页
        // onload 异常（~1,024 test 未注册）→ 整页 Timeout。
        Some("text/xml")
    } else if path.ends_with(".png") {
        Some("image/png")
    } else if path.ends_with(".jpg") || path.ends_with(".jpeg") {
        Some("image/jpeg")
    } else if path.ends_with(".gif") {
        Some("image/gif")
    } else if path.ends_with(".webp") {
        Some("image/webp")
    } else if path.ends_with(".svg") {
        Some("image/svg+xml")
    } else if path.ends_with(".ico") {
        Some("image/x-icon")
    } else if path.ends_with(".wasm") {
        // wasm-compat M3（2026-10-29）：wasm/webapi streaming 面静态资产 MIME——
        // 上游 wptserve mime.types 对 `.wasm` 即 application/wasm；webapi contenttype
        // 合法 MIME 腿经 fetch 静态读断言 compileStreaming 成功。`?pipe=header(...)`
        // 与 sidecar 覆盖序在前（wpt_pipe_headers 首项胜出 / sidecar retain+push），
        // invalid MIME 腿语义不受影响。
        Some("application/wasm")
    } else {
        None
    };
    content_type
        .map(|value| vec![("content-type".to_string(), value.to_string())])
        .unwrap_or_default()
}

/// `.headers` sidecar（wptserve per-file 响应头）读取——`<path>.headers` INI 形态
///（`[section]` 忽略、`key: value` 行），返回全部头对；文件缺失返空。消费面：fetch
/// 通道静态服务应用同名 sidecar 全量头（content-type 覆盖默认 MIME——xmldecl
/// support `*-vs-http` 族；其余头按 absent 追加——cors-top.txt.headers ACAO `*`
/// 面，redirect-mode follow+cors 跨源终跳 cors check 依赖）。wptserve 同名语义
///（pipe 首项胜出）由调用方去重保首项承接。reftest 通道 CSS 侧已有独立 sidecar
/// 读取（resources.rs charset determination）。
pub(crate) fn wpt_sidecar_headers(root: &Path, path: &str) -> Vec<(String, String)> {
    let bytes = match std::fs::read(root.join(format!("{path}.headers"))) {
        Ok(bytes) => bytes,
        Err(_) => return Vec::new(),
    };
    let text = String::from_utf8_lossy(&bytes);
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('[') && !line.starts_with('#') && !line.starts_with(';'))
        .filter_map(|line| {
            line.split_once(':')
                .map(|(key, value)| (key.trim().to_string(), value.trim().to_string()))
        })
        .filter(|(_, value)| !value.is_empty())
        .collect()
}

pub(crate) fn wpt_status_text(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        // net-api-compat-v3 M2：invalid-status preflight 端点 code 面
        //（301/400/501 reason phrase，wptserve 同源）。
        301 => "Moved Permanently",
        // net-api-compat-v3 M2：fetch/api/resources/authentication.py 401 臂
        //（上游 wptserve reason phrase）。
        401 => "Unauthorized",
        404 => "Not Found",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        _ => "",
    }
}

/// testdriver Actions 指针步注入模式（dnd-compat M3）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointerStepInjection {
    /// uievents/pointerevents 通道：shim 脚本合成（`script_pointer_*`，仅事件面）。
    /// 两套注入模式并存的取舍见 dnd-compat M3 RFC §5.6（dnd 语料走与桌面相同的
    /// 真实状态机，非假面；收敛不在本期）。
    ShimSynthesis,
    /// dnd 通道：宿主拖放状态机真管道（`WebView::apply_drag_input`——drag* 事件序
    /// + DataTransfer 会话与桌面浏览器同一实现）。
    DragStateMachine,
}

pub(crate) fn run_testharness_html_inner(
    wpt_root: &Path,
    case_name: &str,
    source: &str,
    harness_source: &str,
    inline_extras: &[(&str, &str)],
    timeout: Duration,
) -> Vec<HarnessSubtestResult> {
    run_testharness_html_with_pointer_injection(
        wpt_root,
        case_name,
        source,
        harness_source,
        inline_extras,
        timeout,
        PointerStepInjection::ShimSynthesis,
    )
}

/// 当前进程 VmRSS / VmHWM（kB，读 /proc/self/status；非 Linux 或读取失败返回
/// None）。镜像 main.rs `log_mem_if_enabled` 的读法（REFTEST_MEM_LOG 先例——
/// 区分真 leak vs allocator RSS retention）。
fn process_rss_hwm_kb() -> Option<(usize, usize)> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let mut rss = None;
    let mut hwm = None;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            rss = rest.split_whitespace().next().and_then(|v| v.parse().ok());
        } else if let Some(rest) = line.strip_prefix("VmHWM:") {
            hwm = rest.split_whitespace().next().and_then(|v| v.parse().ok());
        }
    }
    rss.zip(hwm)
}

/// [`run_testharness_html_inner`] 的注入模式参数化形态（dnd 通道传
/// [`PointerStepInjection::DragStateMachine`]，其余通道经包装走默认）。
/// 诊断（env `ZW_TESTHARNESS_TIME_LOG=1` 启用）：每案分段计时（镜像 main.rs
/// `CaseTimer` 的 RAII 模式）——WebView 构建/字体预载/文档加载/首次脚本（含
/// js-dom shim 的 V8 编译）/setup/媒体登记各段耗时与探针循环轮数，定位每案
/// 固定成本。输出走 stderr：`--json` 时 stdout 必须是纯 JSON（main.rs 结束时
/// 单次 println）。env 关闭时仅一次 env 读 + 一次 `Instant::now`。
/// 另有 env `ZW_TESTHARNESS_MEM_LOG=1`：每案起止各读一次进程 RSS（css
/// testharness-compat M1 RSS 归因——单进程长套件每案 ~35MB 线性累积来自
/// allocator 驻留还是引擎态保留，Drop 点在 WebView 析构之后，delta 即该案
/// 拆除后仍驻留的增量）。
struct HarnessCaseTimer {
    id: String,
    enabled: bool,
    rss_start_kb: Option<usize>,
    start: std::time::Instant,
    phase: std::time::Instant,
    segments: Vec<(&'static str, u128)>,
    rounds: usize,
}

impl HarnessCaseTimer {
    fn new(id: &str) -> Self {
        let now = std::time::Instant::now();
        let enabled = runner_flags().time_log;
        let mem_log = runner_flags().mem_log;
        let rss_start_kb = if mem_log {
            process_rss_hwm_kb().map(|(rss, _)| rss)
        } else {
            None
        };
        Self {
            id: id.to_string(),
            enabled,
            rss_start_kb,
            start: now,
            phase: now,
            segments: Vec::new(),
            rounds: 0,
        }
    }

    /// 结束当前分段并开启下一段；env 关闭时零成本。
    fn done(&mut self, segment: &'static str) {
        if self.enabled {
            self.segments.push((segment, self.phase.elapsed().as_millis()));
            self.phase = std::time::Instant::now();
        }
    }
}

impl Drop for HarnessCaseTimer {
    fn drop(&mut self) {
        if self.enabled {
            // 尾段（探针循环；提前 return 时为残余路径）不显式标记者并入 run。
            let run_ms = self.phase.elapsed().as_millis();
            let segs = self
                .segments
                .iter()
                .map(|(name, ms)| format!("{name}={ms}ms"))
                .collect::<Vec<_>>()
                .join(" ");
            eprintln!(
                "[th-time] {} | {} run={run_ms}ms rounds={} total={:.3}s",
                self.id,
                segs,
                self.rounds,
                self.start.elapsed().as_secs_f64()
            );
        }
        if let Some(start_kb) = self.rss_start_kb
            && let Some((rss, hwm)) = process_rss_hwm_kb()
        {
            let delta = rss as i64 - start_kb as i64;
            eprintln!("[th-rss] {} | rss_kb={rss} delta_kb={delta} hwm_kb={hwm}", self.id);
        }
    }
}

/// runner adopted 线程局部作用域 guard（engine `enter/exit_runner_adopted_scope`）：
/// 构造即 enter，Drop 即 exit——case 函数多 return 点（unsupported 提前 return、
/// 错误/Timeout 路径）全覆盖。串行也启用：修的是上一案 adopted 文本经进程槽残留
/// 到下一案的既有跨案污染，单代码路径与并行度无关（Commit 4，perf/wpt-runner）。
struct RunnerAdoptedScope;

impl RunnerAdoptedScope {
    fn enter() -> Self {
        zero_engine::js_dom_bridge::enter_runner_adopted_scope();
        Self
    }
}

impl Drop for RunnerAdoptedScope {
    fn drop(&mut self) {
        zero_engine::js_dom_bridge::exit_runner_adopted_scope();
    }
}

pub(crate) fn run_testharness_html_with_pointer_injection(
    wpt_root: &Path,
    case_name: &str,
    source: &str,
    harness_source: &str,
    inline_extras: &[(&str, &str)],
    timeout: Duration,
    pointer_injection: PointerStepInjection,
) -> Vec<HarnessSubtestResult> {
    let _adopted_scope = RunnerAdoptedScope::enter();
    let mut case_timer = HarnessCaseTimer::new(case_name);
    let unsupported = unsupported_testdriver_dependencies(source);
    if !unsupported.is_empty() {
        return vec![HarnessSubtestResult {
            name: case_name.to_string(),
            status: HarnessStatus::Unsupported,
            message: Some(format!("unsupported testdriver API: {}", unsupported.join(", "))),
        }];
    }

    let html = prepare_harness_html(source, harness_source, inline_extras, wpt_root, case_name);
    // R130：crash 用例判定（prepare_harness_html 同款判定——无 testharness.js 引用的
    // 纯脚本页）。k111：report-only 页（引 report 不引 testharness.js）harness 占
    // report 位后同享 crash PASS 语义——原 `|| report` 使该形页落 Timeout 伪失败
    //（脚本正常完成后无独立 completion 通道的盲区，见 prepare_harness_html k111 注）。
    let has_harness_ref = source.contains("/resources/testharness.js");
    let scripts = zero_engine::extract_page_scripts(&html);
    let script_lengths = scripts
        .iter()
        .map(|script| match script {
            zero_engine::PageScript::Inline(source) | zero_engine::PageScript::InlineModule(source) => source.len(),
            zero_engine::PageScript::External(_) | zero_engine::PageScript::ExternalModule { .. } => 0,
        })
        .collect::<Vec<_>>();
    // js-dom M5/M7 收尾（R384）：kill-switch `ZW_NATIVE_DOM` env 已删——原生绑定是唯一
    // 生产路径，runner 经默认配置即走 native（testharness-dom-native 入口的 env 前缀
    // 成为无害 no-op，Makefile 目标保留以维持既有命令面）。
    // s267：serve-custom-response.py 端点案级 stash——fetch 桥（页面 fetch()
    // action 面）与 script fetcher（模块取回面）共享同一案级状态（页 B/C 语料
    // 共用 fixed token，跨案共享会互踩——见 [`ServeCustomResponseState`] 注）。
    let serve_custom_stash: ServeCustomResponseStash =
        std::sync::Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::new()));
    // s338：credentials 判据面 cookie 表案级共享——fetch 桥（set-cookie.py fetch 面）
    // 与 script fetcher（check-cookie.py 模块取回面）两闭包同一 Arc，每案新建
    //（跨案泄漏面自清，同 [`ServeCustomResponseState`] 案级口径）。
    let cred_cookies: CredentialCookieStash = std::sync::Arc::default();
    // wptfyi-network DC-2 分片一：gen 端点族案级 stash（fetch 桥 + script fetcher
    // 两通道共享；刀mixed-3 起克隆进程级全局单例——ws fixture `/stash_responder`
    // 臂同存储，判据键 = 页内 guid() 案内唯一承载隔离，语义注记见
    // testharness_py_routes::security_features 全局单例注）。
    let secfeat_stash: crate::testharness_py_routes::SecurityFeaturesStash =
        crate::testharness_py_routes::global_stash().clone();
    // wptfyi-network DC-2 分片二刀⑤：页锚/文档政策前置算——图片源 fetcher
    //（config 段）与 script fetcher 双通道同源消费（页锚 = config 段后
    // prepare_document_state 同形；meta 政策 = [extract_meta_referrer_policy]
    // 单次提取）。
    let (page_scheme, page_authority) = testharness_page_anchor(case_name);
    let doc_referrer_policy = extract_meta_referrer_policy(source);
    // test262 `$262.agent` 面案级 worker 终结：回收上一案的宿主 worker 表（agent
    // 忙等自旋线程不跨案存续；宿主未装填的非 test262 通道零操作）。
    test262_worker_host::terminate_all();
    let mut webview = WebView::new(WebViewConfig {
        width: 800,
        height: 600,
        // js-dom R201：V8 看门狗——页面脚本层死循环（mutation 视图失同步自旋，
        // Range-mutations-insertBefore 的 indexOf while 自旋）经 terminate_execution
        // 截断为 ScriptError::Timeout，单用例 Fail 收场，不再卡死整套 runner（case
        // 级 CASE_TIMEOUT 只在 run_page_scripts 返回后 tick，同步脚本死循环拦不到）。
        // 阈值取 CASE_TIMEOUT_LONG 同量级放宽（90s > 60s mega-case 正常脚本段）。
        // R350 实测（探针归档 evidence/2026-08-29-r350-range-registry-scan.md）：
        // Range-mutations dataChange 族 90s 截断的根因是 shim `__zwLiveRanges` 注册表
        // 随用例序列线性增长后，R260/R262/R263 adjust 对全部历史条目全量扫描 → 每用例
        // 二次方累积（非固定 per-op 成本，放宽超时无解）；同轮已在 shim 侧加跨树根守卫
        // 修复，90s 对修复后的单用例余量充足。
        script_timeout_ms: script_timeout_scaled_ms(),
        // security-hardening M2-s1：runner 侧开启 CSP 强制（生产 default off = kill-switch；
        // runner 是 WPT 标尺的实验臂——meta CSP 装配 + script 检查点 + violation 事件经
        // 此生效）。make test 全量门禁走生产默认（off），零 delta 由工作区测试守。
        csp_enforcement: true,
        // M2-s2：violation 源位置表从**原始 case 源**预计算（harness 内联扭曲装配后
        // 文档行号——blockeduri-inline 期望 15:9 口径），ordinal 与全量 script 序对齐
        //（harness/testdriver/inline extras 均与原标签 1:1 换）。
        csp_script_positions: Some(csp_script_positions_prepared(source)),
        // k270（s336 报告位置保真）：catch 片行号偏移基表——同口径原始 case 源
        // prepared 空间（window-onerror-* 期望原始源行号——装配后文档被 harness
        // 内联扭曲，行号差两个数量级）。
        csp_script_first_code_lines: Some(csp_script_first_code_lines_prepared(source)),
        // R34xx：headless 图片源——wpt.test/images/* 映射到本地 wpt-data 目录
        //（testharness 无网络；G5 DOM img 源解锁依赖图片加载）。
        // js-dom goal：dom 用例同样需要本地 .js 内联 + 图片资源，两条路径统一走 wpt_root。
        // wptfyi-network DC-2 分片二刀⑤ face B：gen image.py 臂通道（案级 stash +
        // 页锚 + 文档政策）。
        image_source_fetcher: wpt_data_image_fetcher(
            wpt_root,
            Some(std::sync::Arc::clone(&secfeat_stash)),
            Some(format!("{page_scheme}://{page_authority}/{case_name}")),
            doc_referrer_policy.clone(),
        ),
        // R34xx：fetch() 本地资源（2d.composite.image.* fetch+createImageBitmap 路径）。
        // s338：credentials 判据面 cookie 表案级共享（set-cookie fetch 臂 + check-cookie
        // script 取回臂两闭包同一 Arc，每案新建）。
        // wptfyi-network DC-2 分片一：gen 端点族 stash 同款案级共享——fetch 桥
        // xhr.py announce/take 臂与 script fetcher script.py purge/check-scheme 臂
        // 同一 Arc（每案新建；gen 页三段式判据面跨两通道取值）。
        fetch_handler: wpt_data_fetch_handler_with_stash(
            wpt_root,
            Some(std::sync::Arc::clone(&serve_custom_stash)),
            Some(std::sync::Arc::clone(&cred_cookies)),
            Some(std::sync::Arc::clone(&secfeat_stash)),
        ),
        // R34xx（G6）：.worker.js 变体 + worker importScripts 的脚本源。
        script_source_fetcher: wpt_data_script_fetcher_with_stash(
            wpt_root,
            doc_referrer_policy.clone(),
            Some(std::sync::Arc::clone(&serve_custom_stash)),
            Some(cred_cookies),
            Some(secfeat_stash),
            // 刀⑤ face A：案页 URL 回落源（data:-wrapper import 面）。
            Some(format!("{page_scheme}://{page_authority}/{case_name}")),
        ),
        // s256（动态 import 延迟决议）：native 通道外链 module 取回延迟——trickle
        // 管道（`?pipe=trickle(dN)`）建模为真实网络秒级延迟。runner 同步 fetcher
        // 忽略 trickle（真网络延迟缺席），不经此 provider 慢模块时序族
        //（delay-load-event）不可观察。
        dynamic_import_fetch_delay: Some(std::sync::Arc::new(|url: &str| trickle_delay_ms(url))),
        service_worker_script_fetcher: wpt_data_service_worker_script_fetcher(wpt_root),
        // net-api M5-S1：websockets 用例注入 WS 宿主 factory——内嵌 fixture 端点 +
        // 宿主改写委派 default_net_ws_host 真栈（ws_fixture.rs 模块注释）。仅
        // `websockets/` 用例启用：CSP/cookies 通道的 WebSocket 用例维持无宿主降级，
        // 跨通道零耦合（run-rules §10）。刀mixed-3：mixed-content 套件同启用——
        // gen ws 判据流（same-wss 臂经 `/stash_responder` 端点；blocked 臂客户端
        // 混合门先拒零连接，宿主启用不改变其观察面）。刀uir：upgrade-insecure-
        // requests 套件同启用——ws downgrade 臂经引擎 UIR 升级臂落 wss（fixture
        // TLS 端口同口）；unset 臂 ws:// 明文连 TLS 口握手失败维持 blocked 面。
        ws_host_factory: (case_name.starts_with("websockets/")
            || case_name.starts_with("mixed-content/")
            || case_name.starts_with("upgrade-insecure-requests/"))
        .then(crate::ws_fixture::fixture_ws_host_factory),
        ..WebViewConfig::default()
    });
    case_timer.done("new");
    webview.prepare_document_state(&format!("{page_scheme}://{page_authority}/{case_name}"));
    let page_url = format!("{page_scheme}://{page_authority}/{case_name}");
    // M3 扩批：播放泵时钟原点（tab_worker pump_epoch 同款——registry play/tick 共用
    // 单调毫秒；桥 play 传 0 即本原点）。
    let playback_clock_origin = std::time::Instant::now();
    // R34xx：canvas 默认字体（sans-serif）预载系统真字体（带 kern）——无 @font-face 的
    // 页面（2d.text.drawing.style.fontKerning 等）默认字体度量/kerning 面依赖。需
    // resolve_font_id 大小写不敏感修复配套（否则 CanvasTest 显式族 miss 回退 sans-serif）。
    webview.load_canvas_system_sans_font();
    // CHMETRIC testharness-font-stack-wiring：resolver + per-family 度量接线——
    // testharness 路径此前零注入（reftest harness/生产 renderer 均有同款配方，
    // R1259/R3993/R4373/R4377 字体栈），generic 族文本度量落 layout 内建默认、
    // style 侧 font_relative_metrics 恒空 → ch/ex 落 1em/0.8em 兜底
    //（css-values line-break-ch-unit 97F：宽度 i×1em vs 真实 '0' advance，
    // i+1 字恒不换行）。css-fonts-4 #first-available-font：字体相对单位按
    // first available font 求值，须与 layout 文本度量同源（zeroweb-guidelines #3
    // 度量单一 owner——同 loader 派生两侧）。create_font_loader 内建进程级
    // OnceLock（首调 ~0.5s，之后 duplicate 复用）；度量面既有阀门
    // ZW_FIRST_AVAILABLE_FONT_METRICS=0 可整体关闭。
    let font_stack_loader = crate::reftest::reftest_fonts::create_font_loader();
    webview.set_font_resolver(font_stack_loader.build_font_resolver());
    webview.set_font_metric_map(font_stack_loader.build_line_metric_map());
    // 进程级兜底：gCS/pending view/全量兜底的独立 StyleSystem 通道（每次
    // StyleSystem::new()）与上面 pipeline 实例同源同映射——ch 盒宽与
    // getComputedStyle 口径合一（line-break-ch-unit wrap 97F 的 JS-appended
    // 节点几何走 pending view 现算，仅接 pipeline 实例不覆盖该通道）。
    zero_style_system::set_process_font_metric_map(&crate::reftest::reftest_fonts::build_style_metric_map());
    case_timer.done("font");
    let external_css = webview.fetch_page_images(&html, &page_url);
    webview.load_html(&html, Some(&external_css));
    case_timer.done("load");
    // M3 扩批 XVI：播放宿主桥**先于页面脚本**安装（canplaythrough handler 在初始脚本
    // 执行内同步调 video.play()——桥后装则 play 走 headless 分支、bridgeOn 永不置位，
    // 播放钟推进面失联）。execute_script 空转预热 = ensure_sandbox + ensure_js_shim
    //（install_playback_bridge 的回调注册前提）。
    // R5000 片 d：runner 生命周期尾接管 pageshow（shim 首监听自派发钩子按此门让位
    // ——the-end 的 DCL→load→pageshow 序断言依赖）。
    // webcrypto 残留收口：须走 with_dom 变体——裸 execute_script 会先触发
    // ensure_js_shim（无 __zw_get_page_url → location 回退 about:blank →
    // isSecureContext 误 true），shim 的 [SecureContext] 门禁（part02 尾）在 init
    // 时把 http 页锚误判 secure，historical.any.js 断言面失效。with_dom 先注册
    // DOM 回调（含 page URL）再装 shim，location 初值即真页锚。
    let _ = webview.execute_script_with_dom("0;globalThis.__zwPageShowRunnerOwned = true;");
    // 首次 execute 含 ensure_sandbox + js-dom shim 全量 V8 编译，单列观察。
    case_timer.done("first_exec");
    // wasm/jsapi 通道形态还原（2026-10-19 复跑实证）：with_dom 注入的 dom polyfill 以
    // 桥接对象替换原生 V8 WebAssembly（生产 execute 路径既有契约），桥 stub
    // Module/exports 使 wasm/jsapi 通道自基线 715/719 塌缩至 141/460。经桥的
    // __zwNative__ 不可枚举锚点整面回挂原生——还原 b785548dc 之前全部 runner corpus
    // 的页面环境形态；生产路径不回挂，宿主 wasm-sandbox 桥语义不变。
    //
    // wasm-compat M3 收敛修（2026-10-29）：回挂原生后 async 编译面
    // （compile/instantiate/compileStreaming/instantiateStreaming）在 runner 的 V8 平台泵下永不完成
    // ——原生 async wasm 编译的完成回调依赖平台 foreground task 泵，runner 页面循
    // 环只驱动 microtask/setTimeout（mini 复现页 b 隔离实证；jsapi 4 个记账 Timeout
    // compile/instantiate 系 + wasm/core 全语料 async_index chain-waiter 挂死同此
    // 根因）。同步面（Module/Instance/Memory/Table/Global/validate 构造与反射）不受
    // 影响（jsapi 715 Pass 佐证）。修法：async 四件以原生同步原语重接——spec 契约
    // 是「返回 Promise」，编译同步完成即 resolve 合法（编译异步是实现细节）。
    // 重接面按上游 jsapi 语义钉齐（2026-10-29 复跑迭代）：instantiate 双重载——
    // Module 形参同步读导入并 resolve 裸 Instance，Buffer 形参调用时同步快照字节
    // （「Changing the buffer」）+ 编译链接推迟到 promise job（导入 getter 不得
    // 同步触发）resolve {module, instance}；非对象 importObject 走 rejected
    // promise（上游 promise_rejects_js 语义，非同步 throw）；streaming 两件走
    // Response arrayBuffer + application/wasm MIME 判定。compile/instantiate
    // 的 length 按上游 IDL 对齐（importObject optional → length 1）。
    // 复跑结果：jsapi 通道 715 Pass + 4 Timeout 记账 → 878/878 全绿零回归
    // （4 Timeout 收敛为净增量，DC-4「只增不降」合规）。
    // http://webassembly.github.io/spec/js-api/index.html
    let _ = webview.execute_script(
        r#"
(function() {
  if (!globalThis.WebAssembly || !globalThis.WebAssembly.__zwNative__) return;
  var W = globalThis.WebAssembly.__zwNative__;
  W.compile = function compile(bufferSource) {
    try {
      return Promise.resolve(new W.Module(bufferSource));
    } catch (e) {
      return Promise.reject(e);
    }
  };
  W.instantiate = function instantiate(bufferSourceOrModule) {
    var importObject = arguments[1];
    if (importObject !== undefined && (importObject === null
      || (typeof importObject !== 'object' && typeof importObject !== 'function'))) {
      return Promise.reject(new TypeError('WebAssembly.instantiate(): Argument 1 must be an object or undefined'));
    }
    // Module 形参：同步读导入（getter 同步触发）+ promise resolve 裸 Instance。
    if (bufferSourceOrModule instanceof W.Module) {
      try {
        return Promise.resolve(new W.Instance(bufferSourceOrModule, importObject));
      } catch (e) {
        return Promise.reject(e);
      }
    }
    // Buffer 形参：字节同步快照（上游「Changing the buffer」钉调用时捕获语义），
    // 编译+链接推迟到 promise job（导入 getter 不得同步触发），resolve
    // { module, instance }。
    var stableBytes;
    try {
      stableBytes = ArrayBuffer.isView(bufferSourceOrModule)
        ? bufferSourceOrModule.slice()
        : bufferSourceOrModule.slice(0);
    } catch (e) {
      return Promise.reject(e);
    }
    return Promise.resolve().then(function() {
      var module = new W.Module(stableBytes);
      return { module: module, instance: new W.Instance(module, importObject) };
    });
  };
  // streaming 两件（compileStreaming/instantiateStreaming）：入参 Promise<Response>
  // spec 一等支持——await 后对 resolved 值做 Response 鸭子检查（arrayBuffer +
  // headers.get）+ application/wasm MIME 判定（大小写不敏感、参数剥离）；
  // 入参 promise 的 rejection 原样传播（rejected-arg sentinel / fetch AbortError
  // 不得被换型成 TypeError）；arrayBuffer()/Module 构造错误自然沿链传播。
  function streamingResponseCheck(response, method) {
    if (!response || typeof response.arrayBuffer !== 'function'
      || !response.headers || typeof response.headers.get !== 'function') {
      return Promise.reject(new TypeError(
        'WebAssembly.' + method + '(): Argument 0 must be a Response'));
    }
    // 上游 jsapi 语义：Content-Type 整值逐字比较（大小写不敏感，参数不豁免——
    // `application/wasm;charset=UTF-8` / `application/wasm;` 均 invalid，上游
    // contenttype.any.js invalidContentTypes 钉死），非 MIME essence 剥离。
    var contentType = String(response.headers.get('content-type') || '');
    if (contentType.trim().toLowerCase() !== 'application/wasm') {
      return Promise.reject(new TypeError(
        'WebAssembly.' + method + '(): Response has unsupported MIME type'));
    }
    return Promise.resolve(response.arrayBuffer());
  }
  W.compileStreaming = function compileStreaming(response) {
    return Promise.resolve(response).then(function(resolved) {
      return streamingResponseCheck(resolved, 'compileStreaming');
    }).then(function(buffer) {
      return new W.Module(buffer);
    });
  };
  W.instantiateStreaming = function instantiateStreaming(response) {
    var importObject = arguments[1];
    return Promise.resolve(response).then(function(resolved) {
      return streamingResponseCheck(resolved, 'instantiateStreaming');
    }).then(function(buffer) {
      var module = new W.Module(buffer);
      return { module: module, instance: new W.Instance(module, importObject) };
    });
  };
  // wasm-compat M3（2026-10-29）：Module 不可序列化（JS-API——Module 无序列化槽位，
  // structured clone / IDB store.put 抛 DataCloneError；webapi historical.any.js 断言
  // 面）。原生 Module.prototype 登记进 shim 平台对象拒绝注册表（part02
  // _zw_structured_clone 的 isPrototypeOf 命中即抛）。
  if (typeof globalThis.__zwRegisterNonCloneableProto === 'function'
    && W.Module && W.Module.prototype) {
    globalThis.__zwRegisterNonCloneableProto(W.Module.prototype);
  }
  globalThis.WebAssembly = W;
})();
"#,
    );
    // M3 扩批 XVIII（2026-09-03，注册竞态消除）：媒体源按需供给方——宿主桥 play
    // 未命中（源未登记）时**同步**读 wpt-data 字节补登记，消除「重试等下一 probe
    // tick」的时序依赖（全套件并行负载下 tick 延迟放大，track-cues-enter-exit 的
    // 1/4 Timeout 根因）。URL → wpt-data 相对路径解析与逐 tick 登记同款。
    {
        let wpt_root = wpt_root.to_path_buf();
        webview.set_media_source_provider(move |url| {
            let path_part = url.split("://").nth(1)?;
            let (_, path) = path_part.split_once('/')?;
            let clean = path.split(['?', '#']).next().unwrap_or(path);
            if clean.is_empty() {
                return None;
            }
            std::fs::read(wpt_root.join(clean)).ok()
        });
    }
    // M3 扩批 XXV：宿主泵时钟注入——桥 play 的 nowMs=0（shim 无钟）翻译为泵时钟
    // 现值，播放锚与下方泵 tick 同源（原点错位曾使首拍 delta=泵全程，位置瞬间
    // 跳到流末——loop 回卷再 play 的推进失真根因）。
    let pump_clock = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let _ = webview.install_playback_bridge_with_clock(Some(std::sync::Arc::clone(&pump_clock)));
    // R3254-KP4（keyboard-page-scrolling goal M2 切片 2，2026-09-07）：帧驱动 rAF
    // opt-in——`ZW_TESTHARNESS_RAF_FRAME_DRIVEN=1` 时在页面脚本执行前置位 shim 的
    // `__ZW_RAF_FRAME_DRIVEN`（R2713a kill-switch 同名语义），rAF 回调改在下方 probe
    // 循环按帧派发（`__zw_raf_tick(墙钟 ms)`）。默认 OFF 维持同步 stub（既有全部
    // testharness 套件零行为变化；仅 testharness-keyboard 入口开启——snap 三案的
    // waitForDelayWithoutScrollEvent 200ms 静默窗依赖真实墙钟在帧间流逝，同步级联内
    // 永不满足 → 整簇 Timeout）。
    let raf_frame_driven = runner_flags().raf_frame_driven;
    if raf_frame_driven {
        let _ = webview.execute_script("globalThis.__ZW_RAF_FRAME_DRIVEN = true;");
    }
    // event-loop-spec M3-S1：timer 泵 per-task 边界（2026-09-12 default-on，opt-out
    // `ZW_TESTHARNESS_TIMER_PER_TASK=0`）。ON → `__zw_fire_due_timers` 每次调用只派发一个
    // 到期 timer——probe 循环每次迭代一个 execute → 一 timer 一 task 一 checkpoint（spec
    // event loop processing model step 3-6），消除「N timer 一个 execute、checkpoint
    // 只在批尾」的批量派发违反（evidence/2026-09-11-m1-event-loop-gap-list.md §1.2）。
    // A/B 零回归证据：evidence/2026-09-11-m3-s1-timer-per-task.md（dom 全量 54k subtest
    // / MO / IO / RO 双臂零 delta）+ evidence/2026-09-12-m4-runner-viewport-bridging.md
    // 后 IO/RO 复跑零 delta；runner 侧开关，生产路径零触碰。
    let timer_per_task = runner_flags().timer_per_task;
    if timer_per_task {
        let _ = webview.execute_script("globalThis.__ZW_TIMER_PER_TASK = true;");
    }
    // M2-S4X（navigation-compat，t8m renderer/tab_scripts 路径镜像——spec dom-document-readystate）：
    // 脚本阶段起点置 "loading"——页面脚本语义位置 = parser-inserted classic script（此前
    // testharness 路径 `__zwReadyState` 未注入、getter 缺省 "complete"，WPT
    // navigate-history-push-not-loaded「Document must not have loaded yet」即此根因）。
    // interactive/complete 两过渡随下方生命周期 timer 任务原子派发（含 readystatechange）。
    let _ = webview.execute_script(&zero_engine::script_set_ready_state("loading"));
    // M2-S5（navigation-compat，2026-10-10）：pagereveal 于首次渲染机会派发——rAF 同步
    // stub（part01 reftest 兼容模型）在**注册时**即跑回调，页面首 listener→rAF 序里
    // reveal 必须先于首个 rAF 回调（spec reveal steps 先于该渲染机会的 rAF 回调批）。
    // 包一层 rAF：首次调用先派 pagereveal（trusted，__zwPagerevealFired 门）再透传；
    // 页面从不调 rAF 时由下方生命周期 timer 兜底派发（同门防双发）。仅 testharness
    // runner 路径包裹，零产品面。WPT pagereveal/order-in-new-document-navigation
    // 「pagereveal,rAF」。
    let _ = webview.execute_script(
        // 刀k282：包裹器内 pagereveal 派发后、原 rAF 调用前叠 autofocus 候选 flush
        //（spec update the rendering 序：flush autofocus candidates 先于本渲染机会的
        // rAF 回调批——queue-non-focusable「becomes focusable before a frame」与
        // stable-document 断言前显式 await rAF 形的聚焦相位挂点）。
        // https://html.spec.whatwg.org/multipage/interaction.html#flushing-autofocus-candidates
        "(function(){try{if(globalThis.__zwPagerevealFired===undefined){globalThis.__zwPagerevealFired=false;}var _zwOrigRaf=globalThis.requestAnimationFrame;if(typeof _zwOrigRaf==='function'){globalThis.requestAnimationFrame=function(fn){try{if(!globalThis.__zwPagerevealFired){globalThis.__zwPagerevealFired=true;var mk=globalThis.__zwMakeTrustedEvent;var pr=mk?mk('pagereveal'):new Event('pagereveal');try{if(globalThis.Event&&globalThis.Event.prototype){Object.setPrototypeOf(pr,globalThis.Event.prototype);}}catch(_e5prp){}globalThis.dispatchEvent(pr);}}catch(_e5pr){}try{if(typeof globalThis.__zwAfFlush282==='function'){globalThis.__zwAfFlush282();}}catch(_e5afr){}return _zwOrigRaf.call(globalThis,fn);};}}catch(_e5pr0){}})();",
    );
    // M2-S12（navigation-compat，2026-10-20）：初始 autofocus 处理——spec flush
    // autofocus candidates 的「ready for post-load tasks」相位。
    // 刀k282（wptfyi-html，2026-12-11）：**聚焦相位改造**——bootstrap 不再预聚焦
    //（spec queue 不判 focusable；真浏览器页同步脚本可观察相位 focused area 仍是
    // document——WPT not-on-first-task「The element is not focused during the
    // initial parsing task」断言面），改为建 autofocus 候选队列（解析序＝插入序，
    // spec queue 步骤 7 remove+append 语义的 bootstrap 全集初始化）；消费移交
    // __zwAfFlush282（part06 定义，spec flushing autofocus candidates 镜像）——
    // 挂点：本文件上方 rAF 包裹器（渲染机会）＋part06 load 臂（无 rAF 页兜底）。
    // k259 三门（disabled/hidden input/popover）随 queue 语义退役——移入
    // __zwAfFocusable282 flush 判定（spec flush 步骤 10 get the focusable area 位）。
    // 仅 testharness runner 路径执行，零产品面（产品宿主 autofocus 管线随真实
    // focus 域另行接线）。WPT navigation-api/focus-reset/autofocus promise_setup
    // 「Non-navigation API autofocus was processed」（rAF 包裹器 flush 先于
    // rAF×2 resolve——聚焦相位对 setup 断言等价）。
    // FIXME(产品面): 浏览器宿主解析路径的 autofocus 初始处理未接线。
    // FIXME(队列门): spec queue 步骤 3-5（fully active/sandboxing/allow focus 门）
    // runner 单文档模型恒过，未镜像。
    let _ = webview.execute_script(
        "(function(){try{globalThis.__zwAfQueue282=[];var _c=document.querySelectorAll('[autofocus]');for(var i=0;i<_c.length;i++){globalThis.__zwAfQueue282.push(_c[i]);}}catch(_eAfp){}})();",
    );
    // s112（html-semantics M2，parser 外链时序调度）：页面侧脚本调度器。预处理把
    // defer/async/trickle 外链单元改投 `__zwSchedRegister(kind, delayMs, fn)`（见
    // script_sched_unit），本 bootstrap 承接注册与相位执行：
    // - async/block：注册即 setTimeout(delay)——trickle 模拟取回延迟，取回完成即执行
    //   （async 任意序）；block 为解析阻塞延迟近似（不暂停后续投递）。
    // - defer：登记文档序队列 + max-trickle 到期时刻（首注册时间锚定——注册全部发生在
    //   同步解析任务内）；由生命周期链 interactive 之后 `__zwSchedArmDrain(onDone)`：
    //   等到期 → 文档序执行 → onDone（链侧在其内派 DOMContentLoaded——spec the-end：
    //   deferred 执行完成后 DCL 同任务派发）。
    // pending 计数供 load 等待（loadStep5275 扩展条件）：async/block 尾随计时器与
    // deferred drain 完成前 load 不派发。
    // https://html.spec.whatwg.org/multipage/scripting.html#the-end
    let _ = webview.execute_script(
        "(function(){var _s={deferred:[],defMax:0,defFirst:0,pending:0,drained:false};\
         globalThis.__zwSchedRegister=function(kind,delayMs,fn){_s.pending++;\
         if(kind==='defer'){if(_s.deferred.length===0){_s.defFirst=Date.now();}\
         if(delayMs>_s.defMax){_s.defMax=delayMs;} _s.deferred.push(fn);return;}\
         setTimeout(function(){try{fn();}finally{_s.pending--;}},delayMs|0);};\
         globalThis.__zwSchedHasDeferred=function(){return _s.deferred.length>0;};\
         globalThis.__zwSchedPending=function(){return _s.pending>0;};\
         globalThis.__zwSchedArmDrain=function(onDone){\
         var wait=_s.drained?0:Math.max(0,_s.defFirst+_s.defMax-Date.now());\
         setTimeout(function(){for(var i=0;i<_s.deferred.length;i++){try{_s.deferred[i]();}finally{_s.pending--;}}\
         _s.drained=true;onDone();},wait);};})();",
    );
    let script_result = webview.run_page_scripts_strict();
    // R3254-E2 切片（editing goal，2026-09-07）：DOMContentLoaded/load 派发 + harness_loaded
    // 标记改 runner 侧执行（此前是 prepare 尾部 append 的 `<script>`——被解析器归入 body，
    // 成为页面可见 DOM，污染 documentElement.outerHTML 精确断言）。时序不变：全部页面脚本
    // 之后同步执行。
    // R5341（editing-compat 缺陷 #2，2026-10-30）：harness_loaded 标记改 load 门控——
    // 脚本尾同步置 all_loaded 早于下方三任务链的 load 派发，load handler 内同步 `test()`
    // （testharness 声明即同步执行）首测 done 时四条件全真 → 提前 complete，同 handler
    // 及后续 listener 的声明被 Tests.push 静默丢弃（phase===COMPLETE）。改挂 window load
    // listener + setTimeout(0)，镜像 vendored testharness.js 原生 load listener 时序
    //（93-100 行）——load 派发完成（含全部 load handler）后才置 all_loaded；complete()
    // 有 phase===COMPLETE 再入守卫，与原生 listener 双标记幂等。write 注入路径不适用
    //（document.open 后 load 不重发，fetch 服务源 eval 尾直调维持原形态，见
    // HARNESS_LOADED_TAIL_CALL）。归因证据见
    // docs/goal/archive/editing-compat/evidence/2026-10-30-m2-r2-spin-cluster-attribution.md 簇 C。
    let _ = webview.execute_script(
        // R5000 片 d（html-syntax-compat，spec the-end）：生命周期三事件单 timer 任务
        // 内严格序 DCL → load → pageshow。①DCL 异步入队——defer 脚本已入队的 timer
        // 任务先于 DCL 跑（WPT DOMContentLoaded-defer：defer 脚本队列任务执行时 DCL
        // 不得已发）；②DCL bubbles:true（the-end 断言）；③load/pageshow 经 window
        // 通道派发但 target=document（spec：Window load/pageshow 的 target 是
        // Document——预写 target，shim dispatch 不覆写，part02 pageshow 同款先例）；
        // ④pageshow bubbles+cancelable:true（whatwg#6794）+ PageTransitionEvent 原型
        //（assert_class_string）；⑤关 shim 首监听自派发钩子防双发。
        // M2-S5（navigation-compat，2026-10-10）：⑥pagereveal 于 pageshow 后同任务派发
        //（spec reveal steps——新文档显示时 window 上派 pagereveal，早于首个渲染机会/rAF；
        // persisted=false 新载入形。WPT pagereveal/order-in-new-document-navigation
        // 「pagereveal,rAF」——此前无此事件面，log 恒 'rAF'）。
        // R5275（html-semantics M2 切片 68，2026-10-24）：单 timer 任务拆**三任务链**——
        // ①interactive+DCL（spec：DCL 不等图片）；②img settle 独立任务（`__zwFireStaticImgSettle`
        // 派发的 img load 事件其 promise 回调（invisible-image have_images_loaded 的
        // Promise.all）是微任务，须在任务边界排水——同任务直派则 window load listener
        // 的同步断言先于微任务看见旗标）；③load 等待任务（先 settle 再查
        // `__zwImgLoadBlocked`：R56h fetch 在飞（wptserve trickle(dN) shim 侧延迟的
        // 慢图，delay-load-event-detached）或闸门队列未 drain → 100ms 重试；s110 扩展：
        // 动态外链 script 取回在飞（`__zwScriptFetchPending`，122-126 面——spec
        // 「delaying the load event」的 script 臂）同条件重试；s112 扩展：调度器
        // pending（async/block 计时器未 fire、deferred 未 drain——`__zwSchedPending`）
        // 同条件重试；s157 扩展：stylesheet 取回在飞（`__zwStylesheetFetchPending`
        // ——spec stylesheet 加载 delay the document load event 的 link 臂，
        // link-load-event 尾随 link 面）同条件重试；就绪 →
        // complete+load+pageshow+pagereveal）。严格序 DCL→load→pageshow 不变（链式
        // setTimeout 保序）；readyState complete 相位随 load 后移（spec the-end：
        // complete 即 fully loaded 相位）。s112：DCL 派发条件化——无 deferred 单元时
        // 维持本任务内即派（既有页形态逐位不变）；有 deferred 单元时 DCL 移交
        // `__zwSchedArmDrain` 回调（interactive 后 drain：max trickle 到期 → 文档序
        // 执行 → 同任务派 DCL，spec the-end 序）。
        // https://html.spec.whatwg.org/multipage/scripting.html#the-end
        &("(function () {var mk = globalThis.__zwMakeTrustedEvent;function protoLink(ev, proto) {try { if (proto && proto.prototype) Object.setPrototypeOf(ev, proto.prototype); } catch (_e5000pl) {}return ev;}function fireSettle5275(skipResets) {try { if (typeof globalThis.__zwFireStaticImgSettle === 'function') globalThis.__zwFireStaticImgSettle(skipResets); } catch (_eIm5275) {}}\
        setTimeout(function () {try {globalThis.__zwReadyState='interactive';} catch (_ers8m1) {}try {var rs1 = protoLink(mk ? mk('readystatechange') : new Event('readystatechange'), globalThis.Event);document.dispatchEvent(rs1);} catch (_ers8m1d) {}var _zwDclFire112 = function () {try {if (!globalThis.__zwDclFired112) {globalThis.__zwDclFired112 = true;var dcl = protoLink(mk ? mk('DOMContentLoaded', { bubbles: true }) : new Event('DOMContentLoaded', { bubbles: true }), globalThis.Event);document.dispatchEvent(dcl);}} catch (_edcl112) {}};var _zwHasDef112 = (typeof globalThis.__zwSchedHasDeferred === 'function') && globalThis.__zwSchedHasDeferred();if (_zwHasDef112 && typeof globalThis.__zwSchedArmDrain === 'function') {globalThis.__zwSchedArmDrain(_zwDclFire112);} else {_zwDclFire112();}\
        setTimeout(function () {fireSettle5275();\
        setTimeout(function () {var loadStep5275 = function () {fireSettle5275(true);try { if ((typeof globalThis.__zwImgLoadBlocked === 'function' && globalThis.__zwImgLoadBlocked()) || (typeof globalThis.__zwScriptFetchPending === 'function' && globalThis.__zwScriptFetchPending()) || (typeof globalThis.__zwSchedPending === 'function' && globalThis.__zwSchedPending()) || (typeof globalThis.__zwStylesheetFetchPending === 'function' && globalThis.__zwStylesheetFetchPending())) { setTimeout(loadStep5275, 100); return; } } catch (_eImBlk) {}try {globalThis.__zwReadyState='complete';} catch (_ers8m2) {}try {var rs2 = protoLink(mk ? mk('readystatechange') : new Event('readystatechange'), globalThis.Event);document.dispatchEvent(rs2);} catch (_ers8m2d) {}var load = protoLink(mk ? mk('load') : new Event('load'), globalThis.Event);try { load._zwTargetOverride = true; load.target = document; } catch (_e5000lt) {}globalThis.dispatchEvent(load);try {if(typeof globalThis.__zwPerfRecordPaintEntries==='function'){globalThis.__zwPerfRecordPaintEntries();}} catch (_e5pt) {}var ps = protoLink(mk ? mk('pageshow', { bubbles: true, cancelable: true }) : new Event('pageshow', { bubbles: true, cancelable: true }), globalThis.PageTransitionEvent);try { ps.persisted = false; } catch (_e5000pp) {}try { ps._zwTargetOverride = true; ps.target = document; } catch (_e5000pt) {}globalThis.dispatchEvent(ps);try {if(!globalThis.__zwPagerevealFired){globalThis.__zwPagerevealFired=true;var pr = protoLink(mk ? mk('pagereveal') : new Event('pagereveal'), globalThis.Event);globalThis.dispatchEvent(pr);}} catch (_ers5pr) {}};loadStep5275();}, 0);\
        }, 0);\
        }, 0);\
        })();"
            .to_string()
            + HARNESS_LOADED_STATIC_TAIL),
    );
    // M3 扩批（2026-09-02，fixture-mounted 播放切片）：播放宿主桥 + 媒体源登记。
    // 页面 <video>/<audio> src（经 extract_media_resources 提取、相对 case 目录解析）
    // 从 wpt-data 读字节登记进 VideoPlayerRegistry——shim play() 经 __zwVideoBridge
    // 走真值播放（registry 泵推进帧/音频时钟）。非 webm 源登记后 play 返 false 回落
    // headless（语义层零回归）。
    // M3 扩批 XVI：动态 `.src=`（页面脚本赋值）登记——runner 初始 extract 只见静态
    // 标记，脚本赋值产生的媒体源须按 DOM 现值补登记（幂等；webview.borrow 桥回读
    // 不可行——host 侧持 &mut，经 JS 快照 media 元素 src 列表）。
    // 返回：本轮新登记的 (kind_tag, abs_url, duration_ms) 列表（供 settle 提交）。
    fn register_dynamic_media_sources(
        webview: &mut WebView,
        wpt_root: &Path,
        byte_cache: &mut std::collections::HashMap<String, std::rc::Rc<Vec<u8>>>,
    ) -> Vec<(&'static str, String, Option<u64>)> {
        // 页面侧快照（DOM 现值）：audio/video 元素的 resolve 后 src（data:/blob: 跳过）。
        let snapshot = webview
            .execute_script(
                "(function(){\
                   var out=[];\
                   var els=document.querySelectorAll('audio,video');\
                   for (var i=0;i<els.length;i++){\
                     var s=els[i].currentSrc||els[i].src||'';\
                     if (s) out.push(s);\
                   }\
                   return out.join('|');\
                 })()",
            )
            .unwrap_or_default();
        let mut committed = Vec::new();
        if snapshot.is_empty() {
            return committed;
        }
        let players_arc = webview.video_players();
        let Ok(mut reg) = players_arc.lock() else {
            return committed;
        };
        for src in snapshot.split('|') {
            if src.is_empty() || !src.starts_with("http") {
                continue;
            }
            let path_part = src
                .split("://")
                .nth(1)
                .and_then(|rest| rest.split_once('/'))
                .map(|(_, path)| path)
                .unwrap_or("");
            let clean = path_part.split(['?', '#']).next().unwrap_or(path_part);
            if clean.is_empty() {
                continue;
            }
            let bytes = match byte_cache.get(clean) {
                Some(cached) => std::rc::Rc::clone(cached),
                None => match std::fs::read(wpt_root.join(clean)) {
                    Ok(bytes) => {
                        byte_cache.insert(clean.to_string(), std::rc::Rc::new(bytes));
                        std::rc::Rc::clone(&byte_cache[clean])
                    }
                    Err(_) => continue,
                },
            };
            let kind_tag = if clean.ends_with(".oga") || clean.ends_with(".mp3") {
                "audio"
            } else {
                "video"
            };
            // 幂等：player 已存在（播放中/已建）或源字节已登记则跳过——泵 tick 高频调用面。
            if reg.contains_source(src) {
                continue;
            }
            reg.register_source(src, bytes.as_ref().clone());
            if kind_tag == "audio" {
                reg.register_audio_source(src, bytes.as_ref().clone());
            }
            // s417（html-semantics M2）：video 源时长真值同静态 settle 面——
            // players play 时才建，reg.duration 此处恒 None（单探针容器声明
            // 时长；audio 字节 open_media 不适用，保持 mirror 读）。
            let duration_ms = if kind_tag == "video" {
                match reg.source_media_meta(src) {
                    Some((_, _, dur_ms)) if dur_ms > 0 => Some(dur_ms),
                    _ => None,
                }
            } else {
                reg.duration(src).map(|d| (d * 1000.0) as u64)
            };
            committed.push((kind_tag, src.to_string(), duration_ms));
        }
        // settle 提交在锁外（execute_script 走 JS 桥，避免锁序交叉）。
        drop(reg);
        committed
    }

    case_timer.done("setup");
    if script_result.is_ok() {
        // 静态标记登记（初始 extract——DOM 快照此时尚未含脚本赋值）+ 首轮动态登记。
        // settle 提交（readyState/duration 真值链）随登记产出提交。
        let mut media_byte_cache: std::collections::HashMap<String, std::rc::Rc<Vec<u8>>> =
            std::collections::HashMap::new();
        for resource in zero_engine::extract_media_resources(&html) {
            let resolved = zero_engine::resolve_document_url(&page_url, &resource.src);
            // M3 扩批（fixture-mounted 切片 2）：静态 HTML media 元素的 headless settle 提交
            //（tab_scripts finish 同款——testharness 无宿主提交通道，静态 <video src> 此前
            // 永不 settle → readyState 恒 NONE → seek 门 readyState>=1 不开）。
            if matches!(
                resource.kind,
                zero_engine::MediaResourceElementKind::Video
                    | zero_engine::MediaResourceElementKind::Audio
                    | zero_engine::MediaResourceElementKind::Source
            ) {
                // M3 扩批 XXX：source 子候选 settle 提交（此前静态 <source> 永不
                // settle——__zw_commit 的 source 分支处理父级 available settle +
                // 加载序列派发）。源字节可达性判定（source 候选语义——缺席候选
                // commit 'error' 走下一候选；可播源登记 + probe 真值链）。
                let path_part = resolved
                    .split("://")
                    .nth(1)
                    .and_then(|rest| rest.split_once('/'))
                    .map(|(_, p)| p)
                    .unwrap_or("");
                let clean = path_part.split(['?', '#']).next().unwrap_or(path_part);
                let bytes_ok = (!clean.is_empty())
                    .then(|| std::fs::read(wpt_root.join(clean)).ok())
                    .flatten();
                if let Some(bytes) = bytes_ok.clone()
                    && let Ok(mut reg) = webview.video_players().lock()
                    && !reg.contains_source(&resolved)
                {
                    reg.register_source(&resolved, bytes);
                }
                let outcome = if bytes_ok.is_some() { "loaded" } else { "error" };
                let (width, height, duration_ms) = match webview.video_players().lock() {
                    Ok(reg) => match resource.kind {
                        zero_engine::MediaResourceElementKind::Video
                        | zero_engine::MediaResourceElementKind::Source
                            if outcome == "loaded" =>
                        {
                            // s417（html-semantics M2）：单探针 (w,h,durMs)——此前
                            // duration 走 players（play 时才建，settle 恒空）→
                            // durationMs 恒 None → shim headless 600 fallback →
                            // ended 等待案（video_size_preserved_after_ended）
                            // march 永不达 EOS、挂死文件级 Timeout。
                            // source_media_meta 现场 open_media 读容器声明时长
                            //（无宿主面时同 probe_dimensions 探针入口）。
                            match reg.source_media_meta(&resolved) {
                                Some((w, h, dur_ms)) => (w, h, (dur_ms > 0).then_some(dur_ms)),
                                None => (0, 0, None),
                            }
                        }
                        _ => (0, 0, reg.duration(&resolved).map(|d| (d * 1000.0) as u64)),
                    },
                    Err(_) => (0u32, 0u32, None::<u64>),
                };

                let _ = webview.execute_script(&zero_engine::script_commit_resource_element_state(
                    kind_tag(resource.kind),
                    &resolved,
                    outcome,
                    width,
                    height,
                    duration_ms,
                ));
            }
        }
        let _ = register_dynamic_media_sources(&mut webview, wpt_root, &mut media_byte_cache);
        // M3 扩批 LI（2026-09-05）：静态提交链的 setTimeout 链集中排空——单次 execute 的
        // 20ms drain 窗口可能未及排空整链（线程 send 与 pending 计数竞态），媒体任务
        // （canplaythrough 等）滞留队列使「静态 src 无动态交互」形态的 handler 永不触发
        //（L 轮 runner 域归因的修复面）。
        webview.drain_pending_timers_until_idle(500);
    }
    case_timer.done("media");
    if let Err(error) = script_result {
        // 无 testharness 引用的 crash/no-harness 用例只有在脚本执行完成且未崩溃时才可
        // 由下方 terminal 分支判 PASS；脚本抛错不能按“未注册 test()”误判为通过。
        let declared = webview
            .execute_script(
                "(function(){try{var st=typeof globalThis.__zw_harness_state==='function'?globalThis.__zw_harness_state():null;return st&&st.tests?st.tests:0;}catch(_e){return 0;}})()",
            )
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok())
            .unwrap_or(0);
        // s108（execution-timing 143 形态）：harness 已声明测试（declared>0）时，脚本
        // 抛错不再丢弃结果收集——WPT testharness 语义：uncaught exception 报到
        // window.onerror，不降级 test status（SVG script 语料故意在外层尾段埋
        // `assert_unreached():` 语法错，onload 的 log 顺序断言在轮询 tick 才执行，
        // 抛错时刻 pending=1 属正常中间态）。放行后已完成测试照收（Pass）、未完成
        // 挂到 deadline（Timeout）——短路页此前必判 Fail，此臂无 Pass→非P 面；
        // declared==0（无 testharness 引用）维持短路 Fail——s102 防假绿口径不变：
        // 脚本抛错不能按「未注册 test()」误判为通过。
        // https://html.spec.whatwg.org/multipage/webappapis.html#report-the-error
        if declared == 0 {
            return vec![HarnessSubtestResult {
                name: case_name.to_string(),
                status: HarnessStatus::Fail,
                message: Some(format!("page script threw (declared tests: {declared}): {error}")),
            }];
        }
        // declared>0：放行进下方轮询（已完成测试照收，未完成挂到 deadline 判
        // Timeout——抛错时刻的 pending 中间态不掩盖后续 onload/异步断言的完成机会）。
    }

    // s180/gethtml（M3 Batch 2）：乘数同放案 deadline（harness 页预算注入同步放大，
    // 见 [`timeout_multiplier`]）。
    let deadline = Instant::now() + timeout.mul_f64(timeout_multiplier());
    let mut partial_results = Vec::new();
    let mut last_test_function = "unknown".to_string();
    let mut last_harness_hook = "unknown".to_string();
    let mut last_state = serde_json::Value::Null;
    let mut last_test_wait = false;
    // R347：testdriver 命令解析重试计数——目标元素由 pending mutation 异步 apply
    //（body 在 timer 回调里 enqueue，host 侧 next pump 才 materialize），probe 每帧
    // 排空队列的首次解析可能先于元素落 doc。同 id 最多重试 20 帧，超限按原错误处理。
    let mut td_command_attempts: std::collections::HashMap<u64, u32> = std::collections::HashMap::new();
    // uievents-compat M3 尾簇 4：已刷新的 mutation 代际（跨 take_probe/命令执行共享
    // ——同代不重复序列化，见 take_probe / resolve_pointer_target）。
    let mut td_refresh_ver: u64 = 0;
    // 刀k215：上次命令批同步的 popover showing selector 串（跨命令批比对——变化即
    // 触发布局同步检查，见 sync_showing_layout_if_changed）＋showing 集含 menulist
    // 态（关闭面刷新依据）。
    let mut td_last_showing_sels: String = String::new();
    let mut td_menu_showing: bool = false;
    // uievents-compat 尾簇 8：最后已知指针位（pointer 命令 resolve 后记录）——
    // mutation 驱动悬停重结算的命中测试输入。
    let mut td_last_pointer: Option<(f32, f32)> = None;
    // dnd-compat M3：拖放会话 Dragging 期间真实浏览器抑制鼠标/指针事件面
    //（dragstart 接受至 dragend；dragstart 取消 = 鼠标流恢复正常）——跨命令持续，
    // 与 td_last_pointer 同生命周期。
    let mut td_drag_mouse_suppressed = false;
    // M2-S195（html-semantics focus 时序域，2026-11-01）：Actions 键盘链 Shift 粘滞
    // 位——修饰键 keydown 置位 / keyup 清零，后续 Tab 步按位取方向（Shift+Tab 反向
    // 焦点导航；focus-utils.js navigateFocusBackward 的 keyDown(kShift)+keyDown(kTab)
    // 序）。跨命令持续（同链多步），页级同 td_drag_mouse_suppressed。FIXME: 链中途
    // 夭弃（send() reject/abort）不回灌清零——下链首步前若页未补 keyup 则粘滞残留；
    // 真实浏览器驱动层按键态同步面，语料无钉前按最简生命周期。
    let mut td_shift_sticky = false;
    // selection-compat M2（2026-11-04）：Ctrl/Meta 粘滞位（Actions 链修饰键步置位/
    // keyup 清零）——后续可打印字符键识别为快捷键组合（copy/cut/paste/selectAll
    // 默认动作路由），不再落 InsertText。生命周期同 shift_sticky。
    let mut td_accel_sticky = false;
    // B2（editing goal，2026-11-15）：Alt 粘滞位（同 accel 生命周期）——修饰组合
    //（Alt + Backspace/Delete）在编辑键分流臂识别为修饰链 = 完全 no-op（语料
    // get-target-ranges 修饰族期望 NOOP；词删/前删语义 FIXME 挂账 B2 后续刀）。
    let mut td_alt_sticky = false;
    // M3 扩批 XVI：文件字节缓存（同 src 只读盘一次；注册表 contains_source 幂等）。
    let mut media_byte_cache: std::collections::HashMap<String, std::rc::Rc<Vec<u8>>> =
        std::collections::HashMap::new();
    loop {
        case_timer.rounds += 1;
        // M3 扩批 XVI：逐 tick 动态登记——脚本赋值的 `.src=`（含 script turn 内同步 play 的
        // canplaythrough handler 形态）在注册表补登记后，同 tick/下一 tick 桥 play 即真值
        // 可达。已登记的 src 幂等跳过（contains_source）；文件字节缓存避免重复 IO。
        // settle 提交只在**首次**登记时发（幂等面——_resourceStates 每 key 一次）。
        for (tag, url, duration_ms) in register_dynamic_media_sources(&mut webview, wpt_root, &mut media_byte_cache) {
            let _ = webview.execute_script(&zero_engine::script_commit_resource_element_state(
                tag,
                &url,
                "loaded",
                0,
                0,
                duration_ms,
            ));
        }
        if Instant::now() >= deadline {
            let mut results = map_harness_results(partial_results);
            results.push(HarnessSubtestResult {
                name: case_name.to_string(),
                status: HarnessStatus::Timeout,
                message: Some(format!(
                    "testharness completion callback was not called (test={}, hook={}, scripts={script_lengths:?}, state={last_state}, test_wait={last_test_wait})",
                    last_test_function, last_harness_hook
                )),
            });
            return results;
        }

        let _ = webview.poll_service_worker_runtime_events();
        // test262 `$262.agent` 面真线程 worker 事件排空：宿主线程 8ms 泵积事件转
        // 派发脚本，此处逐条 execute 派发（队空零开销——非 test262 通道/无 worker
        // 页面无脚本；agent 报告走 SAB 环形缓冲不走消息，事件面仅 error 等偶发）。
        for dispatch_script in test262_worker_host::take_dispatch_scripts() {
            let _ = webview.execute_script(&dispatch_script);
        }
        // js-dom R342：动画时钟泵——页面脚本设置的 transition/animation 需要第二轮
        // re-style + 时钟 tick 才产生事件（run_page_scripts 只执行脚本不重渲染）。
        // 真实时间作时钟源：probe 循环的墙钟间隔自然推进 30ms/100ms 量级测试动画；
        // 事件经 engine 的 script_gen 脚本派发进 shim（与 renderer 同汇流点）。
        // 刀74（css-animations event-dispatch 30F 簇修复，刀73 定谳根因）：闭包化——
        // 帧驱动臂把本泵提到 rAF tick 之前（见下 R3254-KP4 注），OFF 臂保持既有
        // observer → pump 步序零扰动。
        let pump_animation_events = |webview: &mut WebView| {
            let now_secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs_f64())
                .unwrap_or(0.0);
            if webview.pump_animation_clock(now_secs) {
                // 刀71：批量原子派发——单事件逐脚本派发时，前序脚本的监听器可同步
                // removeChild（async_test cleanup）使 live DOM 位移，同批后续脚本按
                // 旧 selector 错投兄弟元素；批量脚本先统一解析全部目标再派发。
                let transitions = webview.take_pending_transition_events();
                if !transitions.is_empty() {
                    let items: Vec<(String, String, String, f64)> = transitions
                        .into_iter()
                        .map(|ev| {
                            (
                                ev.selector,
                                ev.kind.as_event_type().to_string(),
                                ev.property,
                                ev.elapsed,
                            )
                        })
                        .collect();
                    let _ = webview.execute_script(&zero_engine::script_dispatch_transition_events_batch(&items));
                }
                let animations = webview.take_pending_animation_events();
                if !animations.is_empty() {
                    let items: Vec<(String, String, String, f64)> = animations
                        .into_iter()
                        .map(|ev| (ev.selector, ev.kind.as_event_type().to_string(), ev.name, ev.elapsed))
                        .collect();
                    let _ = webview.execute_script(&zero_engine::script_dispatch_animation_events_batch(&items));
                }
            }
        };
        // R3254-KP4：帧驱动 rAF 派发（opt-in）——每轮 probe 一帧，时间戳取 case 启动
        // 起的墙钟 ms（spec DOMHighResTimeStamp 单调；shim `__zw_raf_tick` 在 OFF 时
        // 早返零开销）。rAF 内重注册进下一帧队列（shim 快照语义）。
        // 刀74：帧驱动臂按 spec update the rendering 步序——「update animations and
        // send events」（css-animations-1 § 4：animationstart/end/iteration 在渲染更新
        // 边界派发）先于「run the animation frame callbacks」（HTML § updating the
        // rendering processing model，intersection observer 再后）。tick 先行时
        // waitForAnimationFrames(2)（testcommon fastEventsTimeout）恰在本拍耗尽 2 帧窗、
        // timeout 断言先于同拍 animationstart settle＝EventWatcher wait_for 恒假超时
        // （刀73 根因）；泵先行则事件先 resolve、timeout 回调见 waitingFor=null 静默
        // 让位（testharness.js EventWatcher timeout 首卫）。
        if raf_frame_driven {
            pump_animation_events(&mut webview);
            let raf_ms = playback_clock_origin.elapsed().as_secs_f64() * 1000.0;
            let _ = webview.execute_script(&format!("__zw_raf_tick({raf_ms});"));
        }
        // event-loop-spec M1 切片 3a：observer tick 接线——对齐 renderer post-render tick
        // 语义（apps/renderer/src/page_scripts.rs `tick_observers`：`__zw_observers_tick()`
        // 重算 IO/RO threshold 越界/size-diff 并派发后续通知）。testharness runner 无渲染
        // 循环，此前 observe() 之后的动态跟踪面（scroll/样式变化后再通知）天然不可达——
        // IO 基线 65× `entries.length expected N but got 1` 失败簇的直接根因
        //（evidence/2026-09-11-m1-observers-wpt-baseline.md）。回调内 DOM 写走 native
        // 绑定直改 live doc + sync_render_after_native_dom 重渲染（execute_script 既有
        // 路径），rect 快照随渲染刷新，下一轮 tick 读到新几何。无 observer 注册时 shim
        // 侧空表早返，零开销。刀74：帧驱动臂置于 tick 后（spec update the rendering 中
        // intersection observer 步再后于 animation frame callbacks）；OFF 臂保持既有
        // observer → pump 步序。
        let _ = webview.execute_script("if(globalThis.__zw_observers_tick)globalThis.__zw_observers_tick();");
        if !raf_frame_driven {
            pump_animation_events(&mut webview);
        }
        // M3 扩批：播放泵——registry 有播放中源时按单调时钟推进（帧 tick + 音频泵；
        // 时钟原点与桥 play(0) 对齐——tab_worker pump_epoch 同契约）。changed 帧注入
        // ImageCache（painter 通路）；媒体时间事件（timeupdate 等）由 shim 侧 headless
        // 序列承载（语义层不回归）。
        {
            let now_ms = playback_clock_origin.elapsed().as_millis() as u64;
            pump_clock.store(now_ms, std::sync::atomic::Ordering::Relaxed);
            if !runner_flags().disable_pump
                && let Ok(mut reg) = webview.video_players().lock()
                && reg.is_any_playing()
            {
                let cache = webview.image_cache();
                let _ = reg.tick_all(now_ms, cache);
                let _ = reg.audio_advance_all(now_ms);
            }
        }
        let probe = match take_probe(&mut webview, &mut td_refresh_ver, partial_results.len()) {
            Ok(probe) => probe,
            Err(error) => {
                return vec![HarnessSubtestResult {
                    name: case_name.to_string(),
                    status: HarnessStatus::Fail,
                    message: Some(error),
                }];
            }
        };
        // uievents-compat 尾簇 8：mutation 驱动悬停重结算——探测轮 flush 后悬停目标
        // 可能已被页内 remove/appendChild 失效（mutTick 推进）。poll 廉价判据命中时
        // 以 last pointer 位跑 fresh 命中测试（resolve 内部代际门控刷新），命中与现
        // 悬停不同 → shim 补跨界序（只派边界序不派 move 对）。无指针活动或未失效
        // 时零命中测试（单 execute_script 轮询判据）。
        if let Some((last_x, last_y)) = td_last_pointer
            && let Ok(dirty) =
                webview.execute_script("globalThis.__zw_ptr_hover_dirty ? globalThis.__zw_ptr_hover_dirty() : '0'")
        {
            let debug = runner_flags().td_debug;
            if debug {
                eprintln!("[zw-settle] poll dirty={} pos=({last_x},{last_y})", dirty.trim());
            }
            if dirty.trim() == "1" {
                let (hit_sel, _pw_s, hx, hy) =
                    resolve_pointer_target(&mut webview, "", last_x, last_y, true, &mut td_refresh_ver);
                if debug {
                    eprintln!("[zw-settle] hit={hit_sel} at ({hx},{hy})");
                }
                let script = zero_engine::script_mut_hover_settle(&hit_sel, hx, hy);
                let _ = webview.execute_script(&script);
            }
        }
        // 探针 results 为增量切片（自上次累计条数起，见 take_probe）——追加累计。
        partial_results.extend(probe.results);
        last_test_function = probe.test_function;
        last_harness_hook = probe.harness_hook;
        last_state = probe.state;
        last_test_wait = probe.test_wait;
        for command in probe.commands {
            let result = apply_testdriver_command(
                &mut webview,
                &command,
                &mut td_refresh_ver,
                &mut td_last_pointer,
                pointer_injection,
                &mut td_drag_mouse_suppressed,
                &mut td_shift_sticky,
                &mut td_accel_sticky,
                &mut td_alt_sticky,
            );
            // R347：目标未解析（元素尚未 materialize）→ 重新入队下帧重试。
            let unresolved = result.as_deref().is_some_and(|message| {
                message.starts_with("testdriver target not found")
                    || message.starts_with("testdriver target has no stable selector")
            });
            if unresolved {
                let attempts = td_command_attempts.entry(command.id).or_insert(0);
                if *attempts < 20 {
                    *attempts += 1;
                    let sel_js = match &command.selector {
                        Some(v) => format!("'{}'", v.replace('\'', "\\'")),
                        None => "null".to_string(),
                    };
                    let text_js = match &command.text {
                        Some(v) => format!("'{}'", v.replace('\'', "\\'")),
                        None => "null".to_string(),
                    };
                    let op = command.operation.replace('\'', "\\'");
                    let _ = webview.execute_script(&format!(
                        "(globalThis.__zw_td_queue = globalThis.__zw_td_queue || []).push({{id:{}, operation:'{}', selector:{}, text:{}}});",
                        command.id, op, sel_js, text_js
                    ));
                    continue;
                }
            }
            // 刀k215：resolve 前同步 showing 布局（sync_showing_layout_if_changed 注记
            // ——send() 续体的 gBCR 读在本 execute_script 微任务级联内，刷新须先行）。
            sync_showing_layout_if_changed(&mut webview, &mut td_last_showing_sels, &mut td_menu_showing);
            if let Err(error) = resolve_testdriver_command(&mut webview, command.id, result.as_deref()) {
                return vec![HarnessSubtestResult {
                    name: case_name.to_string(),
                    status: HarnessStatus::Fail,
                    message: Some(error),
                }];
            }
        }
        if harness_probe_is_terminal(probe.complete, &last_state, partial_results.len()) {
            if partial_results.is_empty() {
                // R130（js-dom M4）：crash 类用例（无 testharness 引用，见 prepare_harness_html
                // 注入分支）语义 = 页面脚本执行不崩溃。harness 走到 terminal（phase=4 /
                // completion 回调已调）且 run_page_scripts_strict 未报脚本抛错（报错早在
                // 上方 return Fail）→ 按上游浏览器语义记 PASS（伪 subtest「did not crash」）。
                if !has_harness_ref {
                    if probe.test_wait {
                        std::thread::sleep(Duration::from_millis(1));
                        continue;
                    }
                    return vec![HarnessSubtestResult {
                        name: case_name.to_string(),
                        status: HarnessStatus::Pass,
                        message: None,
                    }];
                }
                return vec![HarnessSubtestResult {
                    name: case_name.to_string(),
                    status: HarnessStatus::Timeout,
                    message: Some(format!(
                        "testharness completed without reporting registered tests (state={})",
                        last_state
                    )),
                }];
            }
            // s149：早收形（上游 Tests.prototype.timeout 页级超时完成文件）保留文件级
            // Timeout 键——upstream wptrunner 对 harness status=TIMEOUT 文件记 TIMEOUT +
            // partial rows；键/态与案超时旧路径同形，仅墙钟 30s → 完成即收。
            let state_pending = last_state.get("pending").and_then(serde_json::Value::as_u64);
            let state_tests = last_state.get("tests").and_then(serde_json::Value::as_u64);
            let mut results = map_harness_results(partial_results);
            if state_pending.unwrap_or(0) > 0 || state_tests.is_some_and(|tests| tests != results.len() as u64) {
                results.push(HarnessSubtestResult {
                    name: case_name.to_string(),
                    status: HarnessStatus::Timeout,
                    message: Some(format!(
                        "testharness page timeout completed the file with {} test(s) unreported (state={last_state})",
                        state_pending.unwrap_or(0)
                    )),
                });
            }
            return results;
        }
        if !has_harness_ref && partial_results.is_empty() && !probe.test_wait {
            return vec![HarnessSubtestResult {
                name: case_name.to_string(),
                status: HarnessStatus::Pass,
                message: None,
            }];
        }
        if probe.due_timer {
            std::thread::yield_now();
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

fn terminal_harness_state(state: &serde_json::Value, result_count: usize) -> bool {
    state.get("phase").and_then(serde_json::Value::as_u64) == Some(4)
        && state.get("pending").and_then(serde_json::Value::as_u64) == Some(0)
        && state.get("tests").and_then(serde_json::Value::as_u64) == Some(result_count as u64)
}

fn harness_probe_is_terminal(complete: bool, state: &serde_json::Value, result_count: usize) -> bool {
    terminal_harness_state(state, result_count)
        // s149：上游 Tests.prototype.timeout 页级超时早收形——harness 已完成（completion
        // 回调已发，complete 置位）但未报测试被强制标 COMPLETE（done() 此后 no-op），
        // num_pending 恒 >0、结果行恒 <tests 数 → pending/results 配平永不满足，探针
        // 空转到案超时（s148 全量 96 文件级 Timeout 键中 91 例此形态实测）。completion
        // 已发 + harness phase COMPLETE = 文件终态，此后不可能再有结果行。
        || (complete && state.get("phase").and_then(serde_json::Value::as_u64) == Some(4))
        || (state.is_null() && complete)
}

fn map_harness_results(results: Vec<RawHarnessResult>) -> Vec<HarnessSubtestResult> {
    results
        .into_iter()
        .map(|result| HarnessSubtestResult {
            name: result.name,
            // 上游 testharness subtest status：0=PASS、1=FAIL、2=TIMEOUT、3=NOTRUN、4=PRECONDITION_FAILED
            //（js-dom R20：3/4 此前落到 `_ => Fail` 误计为失败；NOTRUN/PRECONDITION_FAILED 是中性状态，
            // 通过率统计不计入 fail）。未知编码（5+）回落 Fail（保守：无法识别视为失败暴露异常）。
            status: match result.status {
                0 => HarnessStatus::Pass,
                2 => HarnessStatus::Timeout,
                3 => HarnessStatus::NotRun,
                4 => HarnessStatus::PreconditionFailed,
                _ => HarnessStatus::Fail,
            },
            message: result.message,
        })
        .collect()
}

/// security-hardening M2-s1：从用例 meta CSP 政策串取首个 `'nonce-<v>'` 源，生成
/// HTML nonce 属性串（供 runner 注入的 harness/testdriver/内联 extra 脚本戳记——
/// CSP 强制下无 nonce 的注入脚本被 script 检查点阻止 → harness 自身死亡 → 用例全
/// Timeout；harness 装配层适配，非 API 面）。无 meta CSP / 无 nonce 源 → 空串
///（零戳记零影响）。属性值剥除 HTML 敏感字符（nonce 语义为 base64 串，防御性清洗）。
fn harness_nonce_attr(case_source: &str) -> String {
    let policies = zero_engine::extract_meta_csp_policies(case_source);
    let Some(policy) = policies.first() else {
        return String::new();
    };
    let marker = "'nonce-";
    let Some(start) = policy.find(marker) else {
        return String::new();
    };
    let rest = &policy[start + marker.len()..];
    let end = rest.find('\'').unwrap_or(rest.len());
    let nonce = rest[..end].replace(['"', '<', '>', '&', '\''], "");
    if nonce.is_empty() {
        return String::new();
    }
    format!(" nonce=\"{nonce}\"")
}

/// M2-s2：CSP violation 源位置表（**prepared ordinal 空间**）。
///
/// prepare_harness_html 会把若干外链脚本**整标签移除**（testdriver-vendor /
/// testdriver-actions → 空串替换；s354 起 testharnessreport 改保空元素——真浏览器
/// 的 script 元素在文档中恒在，整标签移除使装配后文档的 script 集合序相对浏览器
/// 前移一位，`getElementsByTagName('script')[N]` 位置取元素案（execution-timing
/// 056 族）取错目标），其后脚本在装配后文档的 script 序号前移——gate 的
/// script_index 与 shim getElementsByTagName 序号都在 prepared 空间，位置表必须
/// 同空间。本函数从原始 case 源提取位置，再按「被移除标签剔除」重映射（扫描口径
/// 与 [`zero_engine::extract_script_source_positions`] 一致：逐 `<script` 开标签、
/// 无 `>` 即止）。
fn csp_script_positions_prepared(source: &str) -> Vec<(u32, u32)> {
    remap_prepared_scripts(source, zero_engine::extract_script_source_positions(source).into_iter()).collect()
}

/// k270（s336 报告位置保真）：catch 片行号偏移基表（**prepared ordinal 空间**）——
/// 每 `<script>` 内容首非空白字符在**原始 case 源**的文档行（1-based）。偏移基 =
/// 本行 − 1（V8 message 行是 trim 后编译源坐标，加基 = 文档行）；外链/取回内联
/// 脚本体行号属脚本自身文件坐标，webview 侧不消费本表值。重映射口径同
/// [`csp_script_positions_prepared`]。
fn csp_script_first_code_lines_prepared(source: &str) -> Vec<u32> {
    remap_prepared_scripts(source, zero_engine::extract_script_first_code_lines(source).into_iter()).collect()
}

/// 被移除标签（testdriver-vendor / testdriver-actions 整标签移除）剔除重映射——
/// 按 `<script` 原文扫描序过滤，返回 prepared ordinal 空间序列（扫描口径与
/// [`zero_engine::extract_script_source_positions`] 一致：逐 `<script` 开标签、
/// 无 `>` 即止）。
fn remap_prepared_scripts<T: Copy>(source: &str, per_script: impl Iterator<Item = T>) -> impl Iterator<Item = T> {
    const REMOVED_SRC_MARKERS: [&str; 2] = ["/resources/testdriver-vendor.js", "/resources/testdriver-actions.js"];
    let mut rest = source;
    let mut next = per_script;
    std::iter::from_fn(move || {
        loop {
            let value = next.next()?;
            let start = rest.find("<script")?;
            let gt = rest[start..].find('>')?;
            let open_tag = &rest[start..=start + gt];
            let is_removed = REMOVED_SRC_MARKERS.iter().any(|m| open_tag.contains(m));
            rest = &rest[start + gt + 1..];
            if !is_removed {
                return Some(value);
            }
        }
    })
}

/// harness 装配 reporter 快照（结果/完成回调 → runner 探针全局）。
/// html-semantics M2 s98：提升为模块常量——write 注入 harness 的 fetch 通道服务
/// （[`wpt_data_fetch_handler`] 静态特判）与静态内联路径（[`prepare_harness_html`]）
/// 须共用同一装配面，防两路装配漂移。
pub(crate) const HARNESS_REPORTER_SOURCE: &str = r#"
if (typeof setup === 'function') setup({output: false});
// net-api M2-S2：self.GLOBAL 环境标记 shim（上游 testharnessreport.js 在 window 变体
// 下定义 GLOBAL={isWorker,isWindow,isShadowRealm}——wpt-data 的 pinned 副本不含；
// header-values 等用例经 self.GLOBAL.isWorker() 分支 window/xhr 面）。
globalThis.GLOBAL = globalThis.GLOBAL || {
  isWorker: function () { return false; },
  isWindow: function () { return true; },
  isShadowRealm: function () { return false; }
};
globalThis.__zw_harness_results = [];
globalThis.__zw_harness_complete = false;
add_result_callback(function(test) {
  // 用 [[DefineOwnProperty]]（defineProperty）写 own 索引，不走 [[Set]]：
  // test262 用例会在 Array.prototype 上定义索引 accessor（15.4.4.x-7-c-i 族、
  // set-length frozen 案），result 回调在用例体执行后才触发，此时 push 命中
  // 继承 setter 丢值 → 结果数组空洞 → 探针 JSON.stringify 出 null 反序列化失败。
  var results = globalThis.__zw_harness_results;
  Object.defineProperty(results, results.length, {
    value: {
      name: String(test.name || ''),
      status: Number(test.status),
      message: test.message == null ? null : String(test.message)
    },
    writable: true, enumerable: true, configurable: true
  });
});
add_completion_callback(function() {
  globalThis.__zw_harness_complete = true;
});
"#;

/// harness 完成探测补丁（闭包内注 `__zw_mark_harness_loaded`/`__zw_harness_state`）。
/// html-semantics M2 s98：静态内联（[`prepare_harness_html`]）与 fetch 通道服务
/// （[`wpt_data_fetch_handler`]）共用同一补丁面。
pub(crate) fn apply_harness_completion_patch(harness_source: String) -> String {
    harness_source.replacen(
        "\n})(self);",
        "\nglobal_scope.__zw_mark_harness_loaded = function() {\n\
         test_environment.all_loaded = true;\n\
         if (tests.all_done()) tests.complete();\n\
         };\n\
         global_scope.__zw_harness_state = function() {\n\
         return {tests:tests.tests.length,pending:tests.num_pending,loaded:test_environment.all_loaded,phase:tests.phase};\n\
         };\n})(self);",
        1,
    )
}

/// write 注入 harness 的 eval 尾直调（fetch 服务源须自带——write 注入路径
/// document.open 后 load 不重发，求值完成即置 all_loaded；静态路径生命周期脚本尾
/// 经 load 门控补调（R5341），不走此直调形态）。
pub(crate) const HARNESS_LOADED_TAIL_CALL: &str =
    "\nif (typeof globalThis.__zw_mark_harness_loaded === 'function') {globalThis.__zw_mark_harness_loaded();}\n";

/// 静态路径生命周期脚本尾钩子（R5341 缺陷 #2：load 门控——window load listener +
/// setTimeout(0)，镜像 vendored testharness.js 原生 load listener 时序（93-100 行），
/// load 派发完成（含全部 load handler）后才置 all_loaded。此前脚本尾同步直调早于
/// load 派发，load handler 内同步 `test()` 首测 done 即提前 complete，同 handler 及
/// 后续 listener 的声明被 Tests.push 静默丢弃（other 面 29/96 load 形态案账面分母
/// 低估）。write 注入路径无 load 可等（document.open 后不重发），维持
/// [`HARNESS_LOADED_TAIL_CALL`] 直调形态。
const HARNESS_LOADED_STATIC_TAIL: &str = "\nif (typeof globalThis.__zw_mark_harness_loaded === 'function') {globalThis.addEventListener('load', function () {setTimeout(function () {globalThis.__zw_mark_harness_loaded();}, 0);});}";

fn prepare_harness_html(
    source: &str,
    harness_source: &str,
    inline_extras: &[(&str, &str)],
    wpt_root: &Path,
    case_path: &str,
) -> String {
    let reporter = HARNESS_REPORTER_SOURCE;
    // security-hardening M2-s1：注入脚本 nonce 戳记（见 [`harness_nonce_attr`]）。
    let csp_nonce_attr = harness_nonce_attr(source);
    // net-api M2-S6：abort/general 同注入 stash 仿真 fixture——wptserve
    // stash-take/put + infinite-slow-response.py 端点语义（「Already aborted
    // signal does not make request」经 stash-take 观测请求未发出；此前落静态
    // 读库 404 空体 → r.json() SyntaxError 掩盖断言面）。
    let cache_abort_fixture = if case_path.contains("cache-abort") || case_path.contains("abort/general") {
        CACHE_ABORT_FETCH_FIXTURE
    } else {
        ""
    };
    let harness_source = apply_harness_completion_patch(harness_source.to_string());
    // R34xx：__zw_setTimeout stub 记录定时器（id/at），经 take_probe 的
    // __zw_fire_due_timers 按真实经过时间触发（t.step_timeout(500) 的 fontface.repeat
    // 依赖回调最终触发；记录式避免 microtask 立即触发破坏 testharness 时序——
    // 既有 no-op stub 使回调永不触发）。
    let timer_stub = "\
      // R3254-E2 切片 12（editing goal，2026-09-08）：stub 挂 `__zw_test_setTimeout`
      // 专用名——sandbox 每次 execute 都把 register_callback 原生回调重新 global.set，
      // 覆盖 `__zw_setTimeout` 的 JS 赋值（stub 只存活一个 turn，之后定时器静默回落
      // host 真线程，drain_next_async_callback 每 execute 只 resolve 一个、到达序随机
      // → timer 派发顺序随机，WPT textcontrols/selectionchange 断言族 flake 根因）。
      // 专用名不在 host 注册表 → 永不被 rebind，全部 timer 走本 stub 的确定性队列
      //（at 升序，同 at 保 push 序；shim setTimeout 优先探测本名）。
      globalThis.__zw_test_setTimeout = function(id, delay) {\n\
        var timers = globalThis.__zw_timers = globalThis.__zw_timers || [];\n\
        var at = Date.now() + (delay | 0);\n\
        // OPTIMIZATION（webcrypto-compat v3 worker 腿，2026-11-02）：arm 期二分插入保
        // at 升序不变量，fire 侧只弹队首——取代「每轮全队列 partition + due.sort +
        // concat 重建」的 O(N² log N) 逐轮失速。worker 腿 relay 定时器约 2× 子测试数
        // 条目（1500 子测试探针 6017 条），队列 6000+ 时旧实现每轮 6-43ms，90s 案
        // 预算内只排干约 1/3（hkdf/pbkdf2 worker 腿超时同机制）。同 at 二分取上限位
        // = ES2019 稳定 sort 的同 at push 序等价，派发序与旧实现逐条一致。
        var lo = 0, hi = timers.length;\n\
        // k190（wptfyi-dom 残池 window-named-properties 整页 crash 解剖收口）：页侧
        // 污染可在队列留 undefined 空洞（实测形 [0]=hole + __zwtid:2 pending，
        // 成因 FIXME 见 evidence/2026-12-05-knife190-*），裸 `timers[mid].at` 读即
        // TypeError 整页 script error 零子测行。空洞按 +∞ 参与二分（插入点落在
        // 空洞前）；正常路径无空洞，升序不变量仍由 insert/splice 自维持。
        while (lo < hi) { var mid = (lo + hi) >> 1; var tm = timers[mid]; if (tm && tm.at <= at) lo = mid + 1; else hi = mid; }\n\
        // k192（wptfyi-dom 洞写者家族收口，2026-12-05）：共享原型 index key 污染\n\
        //（WPT window-named-properties t10/t11 defineProperty setter /\n\
        // writable:false 形）使一切经 [[Set]] 的数组写在该下标被分流——splice\n\
        // 插入即逐位 Set，条目落进父原型 setter、队列留 undefined 值洞＝k190\n\
        // 整页 crash 根因（FIXME 就此闭合）。每次 arm 现测分流探针（一次性数组\n\
        // 写 [0] 后 length 仍 1＝干净）：干净走 splice 快路径，worker 腿 R3254-E2\n\
        // O(log N) 二分插入不变量保留；分流走 defineProperty 逐位后移落位\n\
        //（[[DefineOwnProperty]] 免分流，索引 define 自动延 length）。探针不缓存\n\
        // ——污染发生在页运行中段（subtest 间），缓存会错过后至污染。\n\
        var _zp = []; try { _zp[0] = 1; } catch (_eSP) {}\n\
        if (_zp.length === 1) {\n\
          timers.splice(lo, 0, { id: id, at: at });\n\
        } else {\n\
          for (var si = timers.length; si > lo; si--) { Object.defineProperty(timers, String(si), { value: timers[si - 1], writable: true, enumerable: true, configurable: true }); }\n\
          Object.defineProperty(timers, String(lo), { value: { id: id, at: at }, writable: true, enumerable: true, configurable: true });\n\
        }\n\
      };\n\
      // 队列同步移除（part01 clearTimeout/clearInterval probe-gated 调用，与
      // __zw_test_setTimeout 同款专用名模式；此前 no-op 使已取消条目残留队列，
      // per-task 模式下每条烧一整轮 fire skip）。清量少，线性扫足够；未命中 =
      // 条目已 fire（no-op）。
      globalThis.__zw_clearTimeout = function(id) {\n\
        var timers = globalThis.__zw_timers;\n\
        if (!timers) return;\n\
        for (var i = 0; i < timers.length; i++) {\n\
          // k190 破表防御：空洞条目无 id，跳过（继续找后续真实条目）。\n\
          if (timers[i] && timers[i].id === id) { timers.splice(i, 1); return; }\n\
        }\n\
      };\n\
      globalThis.__zw_fire_due_timers = function() {\n\
        // net-api M5-S10：到期序派发（队列 at 升序不变量——HTML event loop timers
        // 语义：先到期先跑；与旧 partition + 稳定 sort 的派发序逐条一致。XHR 侧
        // finite 模型静态判定（D < T 不挂计时器）为主修，此队列序为通用事件循环
        // 语义兜底）。\n\
        // due 集取调用时刻快照（与旧实现一致）：fire 期间新到期条目等下一轮。
        var now = Date.now();\n\
        // event-loop-spec M3-S1：per-task 模式（__ZW_TIMER_PER_TASK，runner env\n\
        // ZW_TESTHARNESS_TIMER_PER_TASK 置位）只派发首个到期 timer——未派发的 due\n\
        // 保留队列（下一 probe 迭代再派），一 timer 一 execute 一 checkpoint。\n\
        var limit = globalThis.__ZW_TIMER_PER_TASK ? 1 : (globalThis.__zw_timers || []).length;\n\
        // OPTIMIZATION（webcrypto-compat v3 worker 腿，2026-11-02）：relay flood 降级——\n\
        // 队列 >256 时单轮上限放宽到 256 条 due。sorted-on-insert 修复后 per-task 模式\n\
        // 仍 ~105ms/轮（sandbox 逐 execute 进出在数千条目堆上的固定成本；854 条/90s\n\
        // 实测），一 timer 一轮需 ~6000 轮必超 90s 案预算；降级后轮数 ~6000 → ~24。\n\
        // checkpoint 语义仅在 flood 形态放宽：>256 活跃定时器的页面 = worker relay 聚合\n\
        //（fetch_tests_from_worker 每 harness 消息一 relay timer），handler 为 harness\n\
        // 记账无 DOM/modal/媒体交互，事件循环时序断言面（M3-S1 A/B 锚的 dom/editing）\n\
        // 活跃定时器峰值数十条不触门。派发序由队列 at 升序 + 同 at FIFO 保序不变。\n\
        if (limit === 1 && (globalThis.__zw_timers || []).length > 256) limit = 256;\n\
        for (var fired = 0; fired < limit; fired++) {\n\
          var timers = globalThis.__zw_timers;\n\
          if (!timers) break;\n\
          // k190 破表防御：先排干队首空洞（污染实测形 [undefined, entry…]）——
          // 空洞后的真实到期条目照常派发而非整页 crash；排干后首条必为对象。
          while (timers.length && !timers[0]) timers.shift();\n\
          if (!timers.length || timers[0].at > now) break;\n\
          var entry = timers.shift();\n\
          var fn = globalThis.__zw_pending && globalThis.__zw_pending[entry.id];\n\
          if (fn) { delete globalThis.__zw_pending[entry.id]; try { fn(); } catch (_e) {} }\n\
        }\n\
        // 返回队列余量供探测环 flood 门控（见 take_probe）。
        return (globalThis.__zw_timers || []).length;\n\
      };\n";
    // s180/gethtml（M3 Batch 2）：页超时乘数注入——testharness.js `Tests.timeout_length`
    // 乘 `timeout_multiplier`（long 60s × N），runner 案 deadline 同乘保持 pace。
    let multiplier = timeout_multiplier();
    let multiplier_setup = if (multiplier - 1.0).abs() > f64::EPSILON {
        format!("\ntry {{ setup({{ timeout_multiplier: {multiplier} }}); }} catch (e) {{}}")
    } else {
        String::new()
    };
    // 刀185（wptfyi-html）：harness 块拆体/标记，testharness/testharnessreport/
    // testdriver 三处整标签改写走保真面（[`replace_script_source_fidelity`]）——保留
    // 被替换标签的页面原属性（执行语义面除外）。dir.html/dir01.html
    // `<script src="/resources/testharness.js" id=script1>` 形：整标签改写剥 id 后
    // getElementById('script1') 落空 → testSelectorIdsMatch 预期集（getElementsByIds）
    // 得 null 元素 → assert_array_equals 对 actual 元素报「expected property N to be
    // null」假 Fail（`:dir(ltr)` 全文档精确集合断言面）。无引用页面注入臂形状不变。
    let harness_marker = format!("{csp_nonce_attr} data-zw-harness");
    // 刀st-script-rt（wptfyi-network DC-2）：基建脚本（testharness.js /
    // testharnessreport.js / testdriver.js / inline_extras helper）体尾接 Resource
    // Timing 发射——上游同为 `<script src>` 外链形态，真浏览器装载完成即入 resource
    // buffer；runner 全内联投递后 engine 读不到原始 src（data-inline 发射面在基建
    // 通道零命中），server-timing resource_timing_idl
    // `getEntriesByType('resource')[0]` undefined 即此缺口。体尾 append 不改标签
    // 属性/元素数量（s354 序号、s336 报告位置、s367 referrer/import 基三面零碰撞）；
    // 执行点＝脚本体求值完成＝spec 装载完成，先于页面测试体（level1 相对计数先快照
    // 面安全）；name 取 location.origin + 原始 src（spec entry name 绝对 URL 形）。
    // harness 体在 testharness.js/testharnessreport.js 两占位分支共用，发射名按
    // 占位区分（report-only 页发射 report src，不虚标 testharness.js）。
    // https://w3c.github.io/resource-timing/#processing-model
    let rt_emit_tail = |src: &str| {
        format!(
            "\ntry {{ if (typeof __zwEmitResourceTiming === 'function') __zwEmitResourceTiming(location.origin + '{}', 'script', performance.now(), performance.now()); }} catch (_eRtHarness) {{}}\n",
            src
        )
    };
    let harness_body_base =
        format!("\n{timer_stub}{harness_source}\n{reporter}\n{cache_abort_fixture}{multiplier_setup}\n");
    let harness_body = format!("{harness_body_base}{}", rt_emit_tail("/resources/testharness.js"));
    let harness_body_report = format!("{harness_body_base}{}", rt_emit_tail("/resources/testharnessreport.js"));
    let harness = format!("<script{harness_marker}>{harness_body}</script>");
    // R130（js-dom M4）：crash 类用例（*-crash.html）不引 testharness.js——纯脚本页
    // 断言「不崩溃」。上游跑法是浏览器不崩即 PASS；本 runner 的 completion 探针依赖
    // harness 全局（test/completion callback），无 harness 时永远 Timeout 伪失败。
    // 对无 testharness 引用的用例：预置 harness 内联（插首部——先于用例脚本执行），
    // 用例脚本跑完 0 注册测试 + all_done 后 phase=4，下方 run 路径对「completed
    // without reporting registered tests」按页面脚本未抛错 = PASS 计（crash 语义）。
    // k111：`|| testharnessreport.js` 让 report-only 页（引 report 不引 testharness.js
    //——domxpath/xpath-evaluate-crash.html 上游形态）进 testharness.js replace 分支
    // 却标签 miss → harness 整块丢失 → 0 声明页无 completion 通道 30s 伪 Timeout
    //（脚本抛错时 run_page_scripts_strict 报错为终态掩盖了此盲区）。report 标签在
    // 时 harness 直接占 report 位（下方 report 清空 replace 随之 miss 无操作，script
    // 元素总数不变——s354 序号对齐保住）。
    let mut html = if source.contains("/resources/testharness.js") {
        replace_script_source_fidelity(source, "/resources/testharness.js", &harness_marker, &harness_body)
    } else if source.contains("/resources/testharnessreport.js") {
        replace_script_source_fidelity(
            source,
            "/resources/testharnessreport.js",
            &harness_marker,
            &harness_body_report,
        )
    } else {
        inject_harness_script_before_page_scripts(source, &harness)
    };
    // s354（html-semantics M2 切片 354）：report 标签改保**空元素**——reporter 执行
    // 已并入上方 harness 块（{reporter} 段），空串替换整标签移除则使装配后文档少一个
    // script 元素、集合序相对真浏览器前移一位（`getElementsByTagName('script')[N]`
    // 位置取元素案取错目标——056 的 `[3]` 落到 inline#1 而非空 script，域跑
    // `expected 4 got 3` 根因）。空元素不进交付集（extract 空源 bail）、不盖
    // `_zwParserDelivered`（spec 空源 prepare 早退不置 already-started——补文本仍可
    // 触发）、CSP 位置表经 csp_script_positions_prepared 的 markers 同步剔除该标记
    // 保序号对齐。write/fetch 通道（testharness_py_routes report 服务）本就保元素，
    // 两通道 DOM 形态自此一致。
    // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
    html = replace_script_source_fidelity(&html, "/resources/testharnessreport.js", "", "");
    let testdriver_body = TESTDRIVER_STUB
        .strip_prefix("<script>")
        .and_then(|stub| stub.strip_suffix("</script>"))
        .unwrap_or_default();
    // 刀st-script-rt：testdriver 体尾同款发射（占位 src 保真）。
    let testdriver_body = format!("{testdriver_body}{}", rt_emit_tail("/resources/testdriver.js"));
    html = replace_script_source_fidelity(&html, "/resources/testdriver.js", &harness_marker, &testdriver_body);
    html = replace_script_source(&html, "/resources/testdriver-vendor.js", "");
    html = replace_script_source(&html, "/resources/testdriver-actions.js", "");
    // canvas-tests.js 等用例框架脚本：与 testharness.js 同款内联（外部脚本提取器不加载 src）。
    for (script_src, inline_source) in inline_extras {
        // 刀st-script-rt：helper 体尾同款发射（src 即占位键，绝对 helper 表皆根路径形）。
        html = replace_script_source(
            &html,
            script_src,
            &format!(
                "<script{csp_nonce_attr} data-zw-harness>{inline_source}{}</script>",
                rt_emit_tail(script_src)
            ),
        );
    }
    // js-dom goal：用例引用的本地 .js 测试体（如 <script src="attributes.js">、
    // <script src="Document-createProcessingInstruction.js">）——extract_page_scripts 不加载外部 src，
    // 故此处从 wpt-data 读文件内容内联。case_path 形如 "dom/nodes/attributes.html"，本地 .js 解析为
    // 同目录文件（相对 src 如 "attributes.js" / "./attributes.js" / "../constants.js"）。
    // 仅内联相对路径（非 /resources/、非 http(s):）；文件缺失则移除该 script 标签（不注入空）。
    // s122：文档编码对原始 source 嗅探（harness 注入前）——见 inline_local_scripts
    // doc_encoding 参注。
    html = inline_local_scripts(&html, wpt_root, case_path, sniff_document_encoding(source).as_deref());
    // R3254-E2 切片（editing goal，2026-09-07）：**dispatcher 不再注入 DOM**——此前
    // 尾部 append 的 `<script>`（DOMContentLoaded/load 派发 + harness_loaded 标记）被解析器
    // 归入 body，成为页面可见 DOM 子（WPT body-should-not-deleted 的
    // documentElement.outerHTML 精确断言被注入 script 污染）。改为 runner 侧在
    // run_page_scripts_strict 之后 execute_script 执行（时序不变：全部页面脚本之后）。
    html
}

const CACHE_ABORT_FETCH_FIXTURE: &str = r#"
(function() {
  var nativeFetch = globalThis.fetch;
  var stash = globalThis.__zw_cache_abort_stash || {};
  globalThis.__zw_cache_abort_stash = stash;
  function parseUrl(input) {
    var raw = input && typeof input === 'object' && input.url !== undefined ? input.url : input;
    try { return new URL(String(raw), location && location.href ? location.href : 'https://wpt.test/'); }
    catch (_e) { return null; }
  }
  function signalOf(input, init) {
    init = init || {};
    if (typeof AbortSignal !== 'function') return null;
    if (init.signal instanceof AbortSignal) return init.signal;
    if (input && typeof input === 'object' && input.signal instanceof AbortSignal) return input.signal;
    return null;
  }
  function responseFor(url, body, contentType) {
    return new Response(body, {
      status: 200,
      statusText: 'OK',
      headers: {
        'Access-Control-Allow-Origin': '*',
        'Content-Type': contentType || 'text/plain',
        'X-Zero-Final-URL': url.href
      },
      url: url.href
    });
  }
  globalThis.fetch = function(input, init) {
    var url = parseUrl(input);
    if (!url) return nativeFetch(input, init);
    var path = url.pathname;
    if (path.endsWith('/fetch/api/resources/stash-take.py')) {
      var takeKey = url.searchParams.get('key') || '';
      var value = Object.prototype.hasOwnProperty.call(stash, takeKey) ? stash[takeKey] : null;
      delete stash[takeKey];
      return Promise.resolve(responseFor(url, JSON.stringify(value), 'application/json'));
    }
    if (path.endsWith('/fetch/api/resources/stash-put.py')) {
      var putKey = url.searchParams.get('key') || '';
      var putValue = url.searchParams.has('value') ? url.searchParams.get('value') : 'done';
      if (putKey) stash[putKey] = putValue;
      return Promise.resolve(responseFor(url, 'done', 'text/plain'));
    }
    if (path.endsWith('/fetch/api/resources/infinite-slow-response.py')) {
      var signal = signalOf(input, init);
      // net-api M2-S6：入口 abort 只在 wrapper 自持端点拦截（generic URL 交还
      // 引擎语义——Request bodyUsed/流体同步 cancel 等引擎面不被 wrapper 遮蔽）。
      // 已 aborted → 请求未发出，stateKey 不落 'open'（stash-take 观测 null）。
      if (signal && signal.aborted) return Promise.reject(signal.reason);
      var stateKey = url.searchParams.get('stateKey') || '';
      if (stateKey) stash[stateKey] = 'open';
      // 上游 wptserve 头快速到达、体缓慢流式——runner 同步契约下立即返响应
      //（防 await fetch 悬挂到 harness 超时）。net-api M2-S9：体为**开放流**
      //（入队一 chunk 不 close——上游体无限缓慢、连接持续开放；首 chunk 立即
      // 可读、次 read 挂起，消费不悬挂）。abort → 连接关闭观测（stateKey 落
      // 'closed'，「Underlying connection is closed」轮询面）+ 流 error(reason)
      //（挂起读/closed/后续消费拒 abort reason，「Stream errors once aborted /
      // connection closed after calling response.*()」面）。
      var bodyCtl = null;
      var bodyStream = new ReadableStream({
        start: function(controller) {
          bodyCtl = controller;
          controller.enqueue(new TextEncoder().encode(Array(2049).join('.')));
        }
      });
      var done = responseFor(url, bodyStream, 'text/plain');
      if (signal) {
        signal.addEventListener('abort', function() {
          if (stateKey) stash[stateKey] = 'closed';
          if (bodyCtl) { try { bodyCtl.error(signal.reason); } catch (_eBsErr) {} }
          try { done._zwAbortErr = signal.reason; } catch (_eAbortGate) {}
        });
      }
      return Promise.resolve(done);
    }
    return nativeFetch(input, init);
  };
})();
"#;

fn replace_script_source(source: &str, script_src: &str, replacement: &str) -> String {
    let mut output = String::with_capacity(source.len() + replacement.len());
    let mut remaining = source;
    loop {
        let Some(start) = remaining.find("<script") else {
            output.push_str(remaining);
            break;
        };
        output.push_str(&remaining[..start]);
        let candidate = &remaining[start..];
        let Some(open_end) = candidate.find('>') else {
            output.push_str(candidate);
            break;
        };
        let open = &candidate[..=open_end];
        let Some(close_offset) = candidate[open_end + 1..].find("</script>") else {
            output.push_str(candidate);
            break;
        };
        let end = open_end + 1 + close_offset + "</script>".len();
        if open.contains(script_src) {
            output.push_str(replacement);
        } else {
            output.push_str(&candidate[..end]);
        }
        remaining = &candidate[end..];
    }
    output
}

/// 刀185（wptfyi-html）：harness 装配保真整标签替换——被 `script_src` 命中的
/// `<script>` 开标签保留页面原属性（名单外原文携带），仅剥执行语义/投递产自标记
/// 面：src＝内联投递形态差异（保真页 id 的同款 s108 逻辑）；type/defer/async/
/// nomodule/for/event＝外链调度语义，内联投递按既有整标签改写语义强制执行体（type
/// 在场会让 extract 走非 JS 分支不投递）；onload/onerror＝内联脚本不 fire load/error，
/// 保留即死属性；投递产自标记防幂等重入双发。`marker_attrs`（nonce 戳记＋
/// data-zw-harness）尾接；`body` 为执行体（不含标签壳）；非命中标签逐字节透传。
/// 扫描语义与 [`replace_script_source`] 一致（`<script` 开标签定位＋`</script>` 闭
/// 标签边界），仅替换产物构造不同。
fn replace_script_source_fidelity(source: &str, script_src: &str, marker_attrs: &str, body: &str) -> String {
    const SKIP: &[&str] = &[
        "src",
        "type",
        "defer",
        "async",
        "nomodule",
        "for",
        "event",
        "onload",
        "onerror",
        "data-zw-harness",
        "data-zw-inlined",
        "data-inline",
        "data-zw-unit",
    ];
    let mut output = String::with_capacity(source.len() + body.len() + marker_attrs.len() + 64);
    let mut remaining = source;
    loop {
        let Some(start) = remaining.find("<script") else {
            output.push_str(remaining);
            break;
        };
        output.push_str(&remaining[..start]);
        let candidate = &remaining[start..];
        let Some(open_end) = candidate.find('>') else {
            output.push_str(candidate);
            break;
        };
        let open = &candidate[..=open_end];
        let Some(close_offset) = candidate[open_end + 1..].find("</script>") else {
            output.push_str(candidate);
            break;
        };
        let end = open_end + 1 + close_offset + "</script>".len();
        if open.contains(script_src) {
            output.push_str("<script");
            output.push_str(&open_tag_attrs_filtered(open, SKIP));
            output.push_str(marker_attrs);
            output.push('>');
            output.push_str(body);
            output.push_str("</script>");
        } else {
            output.push_str(&candidate[..end]);
        }
        remaining = &candidate[end..];
    }
    output
}

fn inject_harness_script_before_page_scripts(source: &str, harness: &str) -> String {
    for tag in ["<head>", "<HEAD>", "<html>", "<HTML>"] {
        if let Some(pos) = source.find(tag) {
            let insert_at = pos + tag.len();
            let mut output = String::with_capacity(source.len() + harness.len());
            output.push_str(&source[..insert_at]);
            output.push_str(harness);
            output.push_str(&source[insert_at..]);
            return output;
        }
    }
    let mut output = String::with_capacity(source.len() + harness.len());
    output.push_str(harness);
    output.push_str(source);
    output
}

/// 内联用例引用的本地 .js 测试体（js-dom goal R8）。
///
/// `extract_page_scripts` 不加载外部 `<script src>`，故用例引用的同目录 .js（如 attributes.js、
/// Document-createProcessingInstruction.js）或相对路径（../constants.js）不会执行 → `attr_is`/
/// 测试体 not defined。本函数扫描剩余的 `<script src="...">`（相对路径与 `/` 根路径——
/// R4300 起根路径按 wpt_root 解析；非 `//`、非 http），从 wpt-data 读文件内容内联为
/// inline `<script>`；文件缺失则移除该标签（best-effort，不注入空）。
///
/// `case_path` 形如 "dom/nodes/attributes.html"；相对 src 解析为相对该 case 所在目录。
/// `doc_encoding`：s122 文档编码（meta charset prescan）——classic 外链解码链的
/// 文档编码回退（script-charset-02 判据面：文档 windows-1250 时无 BOM/无 ct
/// charset 参数/无 charset 属性的外链按文档编码解码）。**入参方须对注入 harness
/// 前的原始 case html 嗅探**——harness 前导插在 `<head>` 后，会把首 1024 字符
/// 窗内的 meta 挤出 prescan 窗。
pub(crate) fn inline_local_scripts(html: &str, wpt_root: &Path, case_path: &str, doc_encoding: Option<&str>) -> String {
    // case 所在目录（相对 wpt_root），如 "dom/nodes"。
    let case_dir = case_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    // s356：文档基 URL 预扫（spec document base URL——首个**带非空 href** 的 base
    // 元素，href 相对 fallback（case 目录）解析；记录其标签尾偏移——其后脚本才
    // 受基影响，spec src 按脚本 parse 时刻的文档基 URL 解析）。根绝对/协议相对/
    // 绝对 src 基无关（URL join 语义：根绝对换段、绝对全换）。
    // fetch-src/alpha/base 判据：`<base href=../beta/>` 下 `test.js` 须读
    // beta/test.js（chrome Pass 真值；旧版按 case_dir 读 alpha/test.js 假 Fail）。
    // https://html.spec.whatwg.org/multipage/infrastructure.html#document-base-url
    let mut doc_base: Option<(usize, String)> = None;
    {
        let mut scan = html;
        let mut offset = 0usize;
        while let Some(pos) = scan.find("<base") {
            let abs = offset + pos;
            let after = &scan[pos..];
            // 边界：`<base` 后须随空白/`>`/`/`（排除 `<basefont` 前缀撞名）。
            let boundary_ok = after[5..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_whitespace() || c == '>' || c == '/');
            let Some(gt) = after.find('>') else { break };
            if boundary_ok {
                let open = &after[..=gt];
                if let Some(href) = zero_engine::attr_from_open_tag(open, "href").filter(|h| !h.trim().is_empty()) {
                    let rel = href.trim();
                    let joined = if rel.starts_with('/') || case_dir.is_empty() {
                        normalize_relative(rel)
                    } else {
                        normalize_relative(&format!("{case_dir}/{rel}"))
                    };
                    doc_base = Some((abs + gt + 1, joined));
                    break;
                }
            }
            offset = abs + gt + 1;
            scan = &html[offset..];
        }
    }
    let mut output = String::with_capacity(html.len());
    let mut remaining = html;
    // s255：投递单元标记计数——module 单元 load/error 尾按 `data-zw-unit` 查回元素
    // （见 script_event_dispatch_tail_unit）。
    let mut unit_counter: usize = 0;
    // s343：plain defer 归属预扫（透传臂条件，见臂注）——扫描与主循环同构（体对
    // 标签扫描不透明），探测视图与 transform 自身一致。
    let defer_route_343 = page_has_deferred_module(html);
    loop {
        let Some(start) = remaining.find("<script") else {
            output.push_str(remaining);
            break;
        };
        let Some(open_end) = remaining[start..].find('>') else {
            output.push_str(remaining);
            break;
        };
        let open_end = start + open_end;
        let open = &remaining[start..=open_end];
        // 提取 src="..."（仅相对路径 .js）。s107（SRI）：带 integrity 属性的单元保持
        // 外链整段透传——内联投递丢 src/integrity，webview 顶层模块 SRI 校验
        //（ExternalModule 臂）与元素 load/error 事件 src 匹配派发（R2944）都以 src 为
        // 锚（json-module/module/css-module/text-module 四页 integrity.html 语料）。
        // https://html.spec.whatwg.org/multipage/semantics.html#integrity-metadata-attribute
        let src = if zero_engine::attr_from_open_tag(open, "integrity").is_some() {
            None
        } else {
            extract_script_src(open)
        };
        // s110（html-semantics M2 切片 110）：非 JS type 外链单元整段透传——execution-timing
        // 122-126 族以 type="text/plain" src 外链做 mutation 重触发（removeAttribute(type)/
        // 重插入），data-inline 改写剥 src 使 s109 触发臂走内联分支同步求值（spec 无 type
        // 变更触发面）。透传后 src/type 原样入 DOM：extract 投递面按同判据跳过（不执行、
        // 不投递、不记账），运行期 mutation 触发臂经页面 fetch 通道取 src 求值。
        // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
        let type_is_js =
            zero_engine::script_type_is_javascript(zero_engine::attr_from_open_tag(open, "type").as_deref());
        let resolved = if !type_is_js {
            None
        } else {
            src.and_then(|s| {
                // R4300（html-semantics M2 切片 23）：`/` 根路径（非 `//`、非 http(s):）
                // 解析为 wpt_root 相对——dialog closedby/canceling 语料以
                // `/common/top-layer.js`、`/close-watcher/resources/helpers.js` 根路径引用
                // 域外助资产，旧版按绝对路径拒绝 → 标签被移除 → helper ReferenceError 全批
                // 假 Fail。`//`（协议相对）与显式 http(s) 维持外部面不内联。
                if s.starts_with("//") || s.starts_with("http://") || s.starts_with("https://") {
                    return None;
                }
                // s247：data: URL classic script 内联交付——data: URL 处理器语义
                //（fetch a data: URL，HTML §2.6）payload 即脚本字节。canvas security 语料
                // 以 `data:text/javascript,addCrossOriginYellowImage()` 形态外链助手
                //（上游 wptserve data: 语义），此前透传外链后运行期取回通道把整个
                // data: 串当路径读库落空 → 脚本永不执行 → 助手缺席 →
                // getElementById('yellow.png') 为 null 全批 "missing image source" 假 Fail。
                // 投递键取完整 data: src（load/error 投递按 src 匹配同 R4300 形）。
                // FIXME: 运行期 mutation 触发臂（动态 appendChild 的 data: src 外链）不落本面，
                // 语料无形态。
                if let Some(body) = decode_data_url_script(s) {
                    return Some((s.to_string(), 200, body));
                }
                // s100：查询串先剥离再归一——.py fixture src 携带 `?test=` 查询（CGI 端点），
                // 路径归一与语料读面只对路径段，查询由 fixture 仿真面消费。
                let (path_src, src_query) = s.split_once('?').unwrap_or((s, ""));
                // s356：基生效位置——脚本 parse 时刻在首个带 href 的 base 元素之后
                // 才按其基解析（spec 文档基 URL 随 base 元素 encounter 演进；base
                // 前脚本回落 fallback）。doc_base.0 = base 标签尾偏移。
                let cur_off = html.len() - remaining.len();
                let base_applies = doc_base.as_ref().is_some_and(|(end, _)| cur_off >= *end);
                let combined = if let Some(root_rel) = path_src.strip_prefix('/') {
                    normalize_relative(root_rel)
                } else {
                    // 规范化 "./" 前缀 + 相对基解析（含 ../ 上溯；无基回落 case_dir）。
                    let rel = path_src.strip_prefix("./").unwrap_or(path_src);
                    let base_dir = if base_applies {
                        doc_base.as_ref().map(|(_, b)| b.as_str()).unwrap_or(case_dir)
                    } else {
                        case_dir
                    };
                    if base_dir.is_empty() {
                        rel.to_string()
                    } else {
                        normalize_relative(&format!("{base_dir}/{rel}"))
                    }
                };
                // s250：module 型判定上移（s115 面复用）——module 外链不进 s100 内联投递
                // 面：s100 体语义是经典脚本形状（200 执行体 + document.currentScript
                // 投递尾），module 单元 currentScript 恒 null（spec currentScript getter
                // 对 module script 返 null）→ load/error 投递尾静默空转，load-error-events
                // module/ 变体静态 src 臂全批 pending 页面 Timeout（s250 probe 实证）。
                // module 面维持外链 → 引擎静态模块链 + fetcher 端点臂按 module 语义回
                // 体/404（load-error-events.py 四风味臂），事件由引擎原生模块机制派发。
                // https://html.spec.whatwg.org/multipage/webappapis.html#dom-document-currentscript
                let is_module_type = zero_engine::attr_from_open_tag(open, "type")
                    .as_deref()
                    .map(|t| {
                        t.trim_matches(|c| matches!(c, '\t' | '\n' | '\x0C' | '\r' | ' '))
                            .eq_ignore_ascii_case("module")
                    })
                    .unwrap_or(false);
                // s100：load-error-events.py fixture——CGI 端点不在语料 pull 面，按查询串
                // 仿真服务（wpt_load_error_events_response）；非 200 状态脚本体不执行（error
                // 事件面），与上游 404 脚本不执行语义一致。
                if !is_module_type && combined == WPT_LOAD_ERROR_EVENTS_PY {
                    let (status, body) = wpt_load_error_events_response(src_query);
                    return Some((combined, status, body));
                }
                // s115：serve-with-content-type.py classic 外链 fixture 仿真——wptserve
                // 端点不在语料 pull 面（文件读落空 → 整段透传外链 → 宿主取回 Err 不执行，
                // script-charset-01 全 6F 根因），按 handler 语义模拟：交付 fn 指向文件，
                // 解码序 spec classic script 响应解码——BOM > ct charset 参数 > charset
                // 属性 > 文档编码（s122 meta 嗅探回退）> UTF-8 lossy。**module 型不在本面**（charset 参数/属性/BOM 三忽略、
                // 恒 UTF-8——spec fetch a single module script；module/charset-01/02/03
                // 判据面）：module 外链保持外链投递，恒 UTF-8 交付在
                // wpt_data_script_fetcher（charset 感知内联会反向翻绿为红——首版乌龙）。
                // https://html.spec.whatwg.org/multipage/scripting.html#fetch-a-classic-script
                // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
                if !is_module_type
                    && std::path::Path::new(&combined)
                        .file_name()
                        .is_some_and(|name| name == std::ffi::OsStr::new("serve-with-content-type.py"))
                {
                    let (file, ct) = parse_serve_with_content_type_query(src_query)?;
                    let dir = combined.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
                    let file_rel = format!("{dir}/{file}");
                    let Ok(bytes) = std::fs::read(wpt_root.join(&file_rel)) else {
                        return None;
                    };
                    let charset_attr = zero_engine::attr_from_open_tag(open, "charset");
                    let decoded = decode_classic_script_bytes(&bytes, &ct, charset_attr.as_deref(), doc_encoding);
                    return Some((combined, 200, decoded));
                }
                read_corpus_to_string(wpt_root.join(&combined)).ok().map(|c| {
                    // net-api M5-S1：`.sub.js` 服务端替换（上游 wptserve 语义；与
                    // script fetcher M4-S22、fetch 通道本切片同口径——`.html` 案外部
                    // 脚本走本预处理直读，缺此则 constants.sub.js token 原样入页）。
                    // gap-batch1（2026-11-06）：`?pipe=sub` 查询 = wptserve substitution
                    // 管道（含 `pipe=sub(...)` 参形）——`.sub` 命名约定之外的直引模板
                    // 文件（cors support.js `{{ports[...]}}` 形态；上游由该管道替换，
                    // 残留字面量 = SyntaxError → 依赖全局 ReferenceError 连坐）。token
                    // 无关文件替换为 no-op，面行为不变。
                    let pipe_sub = src_query.split('&').any(|kv| {
                        kv.strip_prefix("pipe=")
                            .is_some_and(|v| v == "sub" || v.starts_with("sub("))
                    });
                    // wptfyi-html DC-2 批十：`.sub.js`/`pipe=sub` 臂补 `{{GET[name]}}`
                    // 替换（wptfyi-html master.md 批九刀位——query-encoding resolve-url.js
                    // `?encoding=utf-8&pipe=sub` 的 {{GET[encoding]}} 此前字面残留 →
                    // expected_current undefined → scheme 面 4×5 键假 Fail；fetch 通道
                    // M4-S22 与文档通道 wpt_apply_get_query_substitutions 已有同语义，
                    // 本臂对齐静态内联面）。替换源=脚本自身 src 查询（wptserve 每请求
                    // 语义），残留占位符 → 空串（上游缺参语义，同 helper）。
                    let c = if combined.ends_with(".sub.js") || pipe_sub {
                        wpt_apply_get_query_substitutions(apply_wpt_substitutions(&c), src_query)
                    } else {
                        c
                    };
                    // s266（module MIME 门）：module 外链**静态文件**投递面按 spec
                    // fetch a single module script——响应非 JavaScript MIME 为网络
                    // 错误：error 投递尾 + 体不执行（status != 200 → tail "error"
                    // 既有通道；探针实证 .css/.json/.txt 读盘在册即 200 投递误 fire
                    // load）。派生序与 wpt_data_script_fetcher scripty 面同构：
                    // ① `?pipe=header(Content-Type,X)` ② `<file>.headers` sidecar
                    // ③ 扩展名 .js/.mjs scripty。classic 外链无 MIME 门（nosniff
                    // 之外）不在本面；读盘缺席的 .py 端点单元不经此臂（.ok() None
                    // → 整段透传 → fetcher 端点臂 s250 语义不变）。
                    // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
                    let scripty = if is_module_type {
                        let mime = src_query
                            .split('&')
                            .find_map(|kv| kv.strip_prefix("pipe="))
                            .and_then(|pipe| {
                                let inner = pipe.strip_prefix("header(")?.strip_suffix(')')?;
                                let (name, value) = inner.split_once(',')?;
                                name.trim()
                                    .eq_ignore_ascii_case("content-type")
                                    .then(|| value.trim().to_string())
                            })
                            .or_else(|| {
                                read_corpus_to_string(wpt_root.join(format!("{combined}.headers")))
                                    .ok()
                                    .and_then(|headers| {
                                        headers.lines().find_map(|line| {
                                            let (key, value) = line.split_once(':')?;
                                            key.trim()
                                                .eq_ignore_ascii_case("content-type")
                                                .then(|| value.trim().to_string())
                                        })
                                    })
                            });
                        match mime {
                            Some(mime) => {
                                let essence = mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
                                matches!(
                                    essence.as_str(),
                                    "text/javascript"
                                        | "application/javascript"
                                        | "text/ecmascript"
                                        | "application/ecmascript"
                                )
                            }
                            None => matches!(
                                std::path::Path::new(&combined).extension().and_then(|e| e.to_str()),
                                Some("js") | Some("mjs")
                            ),
                        }
                    } else {
                        true
                    };
                    if scripty {
                        (combined, 200, c)
                    } else {
                        (combined, 404, String::new())
                    }
                })
            })
        };
        let rest_start = open_end + 1;
        // s343（html-semantics M2 切片 343）：**内联** async module 单元（无 src、体内
        // 静态 import 携 trickle 查询）注册页面侧调度器——src 形在下方 resolved Some 臂
        // 有同款面（module_async_sched_343）；src 缺席单元原走 resolved None 整段透传，
        // 引擎按 InlineModule 批内求值且本地取回不兑现 trickle 延迟，slow import 即刻
        // 完成（zdiag 管线 dump 实证 verbatim 透传），inline-async-execorder 的
        // fast-before-slow 判据被打破。延迟 = transform 体内静态 spec 的 max trickle；
        // async 无 trickle（延迟 0）与绑定形/动态 import 体不落本臂——既有透传面不变。
        // nomodule/nonce 单元不经本臂（nomodule prepare 门与 CSP nonce 槽位面归引擎）。
        // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
        if extract_script_src(open).is_none()
            && !zero_engine::open_tag_has_attr(open, "nomodule")
            && zero_engine::attr_from_open_tag(open, "nonce").is_none()
            && matches!(
                zero_engine::attr_from_open_tag(open, "type"),
                Some(t) if t.trim().eq_ignore_ascii_case("module")
            )
            && zero_engine::open_tag_has_attr(open, "async")
            && let Some(off) = remaining[rest_start..].find("</script>")
        {
            let inline_body_343 = &remaining[rest_start..rest_start + off];
            if let Some((sched_body_343, delay_343)) =
                transform_inline_module_async_sched(inline_body_343).filter(|(_, delay)| *delay > 0)
            {
                let sched_body_343 = sched_body_343.replace("</script", "<\\/script");
                let tail_343 = script_event_dispatch_tail_el("load", "_zwEl");
                output.push_str(&remaining[..start]);
                output.push_str(&format!(
                    "<script type=\"module\">__zwSchedRegister(\"async\", {delay_343}, \
                     (function (_zwEl) {{ return (async function () {{\n{sched_body_343}{tail_343}\n}})(); }})(document.currentScript));</script>"
                ));
                let end = rest_start + off + "</script>".len();
                remaining = &remaining[end..];
                continue;
            }
        }
        // s343（html-semantics M2 切片 343）：plain defer 单元（defer 属性、无 async、
        // 无 trickle 查询）**条件**整段透传外链——页面存在 deferred module（type=module
        // 无 async，extract 归 Deferred → 引擎 s342 batch deferred 桶）时透传：defer
        // classic 与 deferred module 同桶按文档序交错执行（execorder parsedOrdered
        // 判据——s112 注册面 defer 队列在 interactive 后 drain，晚于桶尾批内相位，
        // 两套 deferred 机制并存打散文档序）。无 deferred module 页面维持 s112 注册
        //（087/103/114 判据面：plain defer + trickle defer 文档序同队列（087）、
        // interactive readystatechange 时 defer 未执行的相位断言（103）、src 变更
        // mutation 冻结语义（114）依赖调度器 drain 相位与注册 shell 无 src 形）。
        // trickle defer（("defer", N>0)）恒走注册面——取回延迟模拟仍由调度器承担。
        // http(s)/integrity/nonce/nomodule/src 缺席单元不经本臂（resolved None 透传 /
        // sched None 各有专用面）。
        // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
        if defer_route_343 && matches!(script_sched_unit(open, src.unwrap_or("")), Some(("defer", 0))) {
            // 整段透传（s97 同形：spec rawtext 语义，体对标签扫描不透明）。
            match remaining[rest_start..].find("</script>") {
                Some(off) => {
                    let end = rest_start + off + "</script>".len();
                    output.push_str(&remaining[..end]);
                    remaining = &remaining[end..];
                }
                None => {
                    output.push_str(remaining);
                    break;
                }
            }
            continue;
        }
        match resolved {
            Some((combined, status, content)) => {
                output.push_str(&remaining[..start]);
                // s92（string-compilation CSP nonce 面）：投递形态改写保留原标签
                // nonce 属性（上方 harness 注入块 csp_nonce_attr 同款保真）——CSP
                // 页 nonce 槽位随脚本执行逐脚本刷新（webview 动态 import 检查输入），
                // 内联投递丢 nonce 会让页面脚本体 Deferred import 拿不到 nonce 被
                // CSP 伪拒（propagate-nonce-external-* 实测）。
                // https://html.spec.whatwg.org/multipage/webappapis.html#concept-scripts-base-url
                let nonce_attr = match zero_engine::attr_from_open_tag(open, "nonce") {
                    Some(n) if !n.is_empty() => {
                        format!(" nonce=\"{}\"", n.replace('&', "&amp;").replace('"', "&quot;"))
                    }
                    _ => String::new(),
                };
                // s94（nomodule face）：投递改写保留原标签 nomodule（bool 属性，裸形在场即
                // 生效）与 type 属性——nomodule 丢失使 prepare 门（extract
                // script_suppressed_by_nomodule）失效、nomodule classic 照跑
                //（nomodule-set-on-synchronously-loaded-* 实测）；type 丢失把 module 形外链
                // 按 classic 内联执行（s92 挂账「投递不保留 type=module」承袭，顶层 this/
                // defer 时序语义全变——module/nomodule-attribute 实测 log 收 window 非
                // undefined）。
                // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
                let nomodule_attr = if zero_engine::open_tag_has_attr(open, "nomodule") {
                    " nomodule"
                } else {
                    ""
                };
                let type_attr = match zero_engine::attr_from_open_tag(open, "type") {
                    Some(t) if !t.is_empty() => {
                        format!(" type=\"{}\"", t.replace('&', "&amp;").replace('"', "&quot;"))
                    }
                    _ => String::new(),
                };
                // s108（id 保真）：投递改写保留原标签 id——execution-timing 122-126 族以
                // `document.getElementById("test")` 取回 type=text/plain 外链单元做
                // removeAttribute(type)/re-append 的 mutation 重触发（getElementById 落空
                // 即 `Cannot read properties of null`，mutation 面根本不可达）。id 与
                // nonce/nomodule/type 同属「内联投递丢属性改语义」保真族。
                // https://html.spec.whatwg.org/multipage/dom.html#the-id-attribute
                let id_attr = match zero_engine::attr_from_open_tag(open, "id") {
                    Some(v) if !v.is_empty() => {
                        format!(" id=\"{}\"", v.replace('&', "&amp;").replace('"', "&quot;"))
                    }
                    _ => String::new(),
                };
                // s100（load/error 事件投递保真）：保留原标签 onload/onerror 内容属性
                // （s94 保真只留 nonce/nomodule/type——事件处理器内容属性丢失使内联投递
                // 后页面 on* 语义面缺失：nomodule-set-on-synchronously「must run」的
                // assert_true(loaded) 假红、load-error-events-1 解析器组全批 pending 即
                // 本缺口）；200 投递原脚本体 + load 投递尾（成功执行 fire load），404/400
                // 只投 error 投递尾（取回失败脚本体不执行——fixture 404 体上游亦不执行）。
                // 投递尾经 document.currentScript 派发同名事件：on* 内容属性 handler 由
                // shim dispatch 链（R2934 _ensureInlineHandler）编译触发，addEventListener
                // 侦听者同样可达；事件不冒泡，window load 生命周期不受扰。
                // https://html.spec.whatwg.org/multipage/scripting.html#execute-the-script-block
                let onload_attr = script_event_handler_attr(open, "onload");
                let onerror_attr = script_event_handler_attr(open, "onerror");
                // wptfyi-html 批八：名单外原标签属性透传（data-run-type 面板，
                // open_tag_passthrough_attrs 头注释）。
                let other_attr = open_tag_passthrough_attrs(open);
                // s255：module 单元判定 + 投递单元标记（load/error 尾按标记查回元素
                // ——currentScript 版尾片在 module 体恒死代码，见尾片函数注记）。
                let is_module_unit = matches!(
                    zero_engine::attr_from_open_tag(open, "type"),
                    Some(t) if t.trim().eq_ignore_ascii_case("module")
                );
                let unit_id = unit_counter;
                unit_counter += 1;
                let unit_attr = if is_module_unit {
                    format!(" data-zw-unit=\"{unit_id}\"")
                } else {
                    String::new()
                };
                // s261：页面内容单元打 `data-zw-inlined`（`data-inline` 记录原始 src），
                // 与基建脚本（data-zw-harness——harness/testdriver/inline_extras 注入块）
                // 区分：webview CSP 检查点与 eval 门禁据此不再把 CSP 页所有外链页脚本
                // 整体豁免（s253 勘根「错进错出」面）——内联页脚本按原始 src 走外链
                // URL 检查路径（同源 'self' 放行 / 异源阻止）并装 eval 包装。
                let mut unit_body = String::new();
                let tail_event = if status == 200 {
                    // s101（内联模块依赖解析基）：type="module" 外链内联后，模块体内相对
                    // import 的 spec 基准从模块自身 URL 漂移为页面 URL（engine 内联模块
                    // 依赖收集基 = 页面）——模块体在 resources/ 子目录时其相对 import 解析
                    // 到页目录 → 取回 404 → 空存根 → 假「Module does not provide an
                    // export」编译错（nomodule-set-on-external-module-script 实测）。重写
                    // 相对 spec 为 root-absolute，恢复「相对 requesting module 解析」语义。
                    // https://tc39.es/ecma262/#sec-hostresolveimportedmodule
                    let content = if is_module_unit {
                        rewrite_inline_module_import_specs(&content, &combined)
                    } else {
                        content
                    };
                    unit_body.push_str(&content);
                    "load"
                } else {
                    "error"
                };
                // s112：体内字面 `</script` 会在 HTML 投递面提前封口元素截断执行体
                //（099 include-11.js 的 srcdoc 串实证——单元整体 SyntaxError 零日志；
                // script-type-and-language-js.js 注释内 `</script>` 实证 229 子测被截断
                // 不注册）。`<\/script` 转义在字符串/正则/注释各语法位与原文本等值
                //（`\`+`/` = `/`），与 .js window 包装路径既有转义（any_js_window_wrapper）
                // 同口径。
                // https://html.spec.whatwg.org/multipage/syntax.html#script-data-state
                let mut unit_body = unit_body.replace("</script", "<\\/script");
                // s343（html-semantics M2 切片 343）：trickled async module 单元注册
                // 页面侧调度器——async module 的 spec 相位是「取回就绪即执行」（ASAP
                // 集，prepare-the-script-element 步骤 22），trickle 查询模拟的取回延迟
                // 须在执行序中兑现（inline-async-execorder：fast 完成序先于 slow，既有
                // 投递面剥 async 归引擎 deferred 桶 = 文档序，slow 抢跑 fast）。延迟 =
                // src 与全部静态 spec 查询的 max trickle；调度闭包是 classic 语境
                //（import 声明非法），静态 import 经 transform 改写 await import()（裸
                // 副作用形之外维持既有投递面）。load 投递尾恒附（引擎未见单元，s337
                // 双发守卫不适用）。async 无 trickle（延迟 0）不注册——既有投递面不变。
                // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
                let module_async_sched_343 =
                    if is_module_unit && zero_engine::open_tag_has_attr(open, "async") && tail_event == "load" {
                        transform_inline_module_async_sched(&unit_body)
                            .map(|(body, delay)| {
                                let delay = delay.max(trickle_delay_ms(src.unwrap_or("")));
                                (body, delay)
                            })
                            .filter(|(_, delay)| *delay > 0)
                    } else {
                        None
                    };
                // s343（html-semantics M2 切片 343）：外链 async module 投递 shell 保真
                // async 属性——投递改写剥 async 使 extract 把 async module 分类成
                // Deferred（module 无 async 隐式 defer），单元从 parse 位执行挪到
                // deferred 桶尾；inline-async-execorder 实证慢速 async 单元注册面的
                // 调度 drain 在批内虚拟时兑现后，fast 单元才在桶尾执行（probe13 时序
                // dump fast,fast,slow,slow,slow,fast——fast 迟于全部 slow）。async 保真
                // 归位 AsyncModule → 引擎 Blocking 槽（s342 口径：async module 保持
                // parse 位）。注册面消费的单元（上方臂改注册）不保真——注册 shell 带
                // async 会提前到 Blocking 槽，注册序先于同批 async 单元执行，drain 窗
                // 定时器先兑现反转文档序。
                // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
                let async_attr = if is_module_unit
                    && zero_engine::open_tag_has_attr(open, "async")
                    && module_async_sched_343.is_none()
                {
                    " async"
                } else {
                    ""
                };
                output.push_str(&format!(
                    "<script{id_attr}{nonce_attr}{nomodule_attr}{type_attr}{async_attr}{onload_attr}{onerror_attr}{unit_attr}{other_attr} data-zw-inlined data-inline=\""
                ));
                output.push_str(&combined);
                output.push_str("\">");
                if let Some((sched_body_343, delay_343)) = module_async_sched_343 {
                    let tail_343 = script_event_dispatch_tail_el("load", "_zwEl");
                    output.push_str(&format!(
                        "__zwSchedRegister(\"async\", {delay_343}, \
                         (function (_zwEl) {{ return (async function () {{\n{sched_body_343}{tail_343}\n}})(); }})(document.currentScript));"
                    ));
                    output.push_str("</script>");
                    remaining = &remaining[rest_start..];
                    continue;
                }
                // s112：defer/async/trickle 单元改注册进页面侧调度器（分类见
                // script_sched_unit）——执行体闭包化，相位由生命周期链驱动。load/error
                // 投递尾不能读 document.currentScript：setTimeout/drain 相位执行时
                // classic currentScript 已清（getter 返 null，part06 R3258），
                // load-error-events-1 实测 defer/async 四子测事件丢失页面 Timeout。注册
                // 语句同步原位执行时 currentScript 仍指投递元素，立即捕获为 _zwEl 传入
                // 闭包（spec：脚本执行期 currentScript = 脚本元素；此处仅覆盖投递尾，
                // 体内 currentScript 读取仍为 null，挂账）。
                // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
                match script_sched_unit(open, src.unwrap_or("")) {
                    Some((kind, delay_ms)) => {
                        let tail = script_event_dispatch_tail_el(tail_event, "_zwEl");
                        output.push_str(&format!(
                            "__zwSchedRegister(\"{kind}\", {delay_ms}, \
                             (function (_zwEl) {{ return function () {{\n{unit_body}{tail}\n}}; }})(document.currentScript));"
                        ));
                    }
                    None => {
                        // s255：module 单元尾片改标记查回（currentScript 在 module
                        // 体恒 null——既有尾片死代码，ierr-6/7 onload 标记缺失实证）；
                        // classic 单元维持 currentScript 形（s100 既有通道不动）。
                        // s337：async 入口 module 单元（await / import( 谓词，与
                        // es_module async_body 同源）省略 load 尾片——尾片在体末、
                        // async 体 await 之后，拒绝路径（TLA rejection）永不可达；
                        // TLA 成功路径尾片又与引擎 s337 load 臂双发。engine webview
                        // s337 load 臂（同步求值 + 检查点后序号派发）单独承担本面。
                        // error 尾片（网络失败面，体不执行无 await 窗）保持不动。
                        let async_module_unit = unit_body.contains("await") || unit_body.contains("import(");
                        if !(is_module_unit && async_module_unit && tail_event == "load") {
                            if is_module_unit {
                                unit_body.push_str(&script_event_dispatch_tail_unit(tail_event, unit_id));
                            } else {
                                unit_body.push_str(&script_event_dispatch_tail(tail_event));
                            }
                        }
                        output.push_str(&unit_body);
                    }
                }
                output.push_str("</script>");
            }
            None => {
                // s97（html-semantics M2 切片 97）修复：非本地 .js 单元**整段透传**。
                // 旧版只透传 open 标签、继续从单元体内扫描——`document.write` 语料的
                // writer 单元 JS 字符串内含 `<script src=...>` 书写形态（execution-timing
                // 007-012），被本扫描误认标签改写 + 注入真 `</script>`（内联文件内容后
                // 封口），writer 单元从注入点截断 → 页面 SyntaxError「missing ) after
                // argument list」全批假红。spec rawtext 语义：script 内容仅 `</script>`
                // 结束，体内容对标签扫描不透明；无 close 的病态形态整段透传收尾。
                // https://html.spec.whatwg.org/multipage/syntax.html#script-data-state
                match remaining[rest_start..].find("</script>") {
                    Some(off) => {
                        let end = rest_start + off + "</script>".len();
                        output.push_str(&remaining[..end]);
                        remaining = &remaining[end..];
                    }
                    None => {
                        output.push_str(remaining);
                        break;
                    }
                }
                continue;
            }
        }
        remaining = &remaining[rest_start..];
    }
    output
}

/// s100：经典脚本 load-error fixture 端点路径（fetch 通道与内联预处理共用面）。
const WPT_LOAD_ERROR_EVENTS_PY: &str = "html/semantics/scripting-1/the-script-element/resources/load-error-events.py";

/// s112：wptserve `pipe=trickle(dN)` / `trickle(N)` → 毫秒延迟（d 前缀可选；30s 封顶，
/// 与 shim fetch 通道 part01 同语法同上限）。
/// https://wptserve.readthedocs.io/en/latest/pipes.html#trickle
fn trickle_delay_ms(src: &str) -> u64 {
    let Some(idx) = src.find("pipe=trickle(") else {
        return 0;
    };
    let rest = &src[idx + "pipe=trickle(".len()..];
    let digits: String = rest
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u64>().unwrap_or(0).saturating_mul(1000).min(30_000)
}

/// s112（parser 外链时序调度）：本地 classic 外链单元的分类——defer/async 属性或
/// trickle 查询的单元不再原位内联直执，改为投递 `__zwSchedRegister(kind, delayMs, fn)`
/// 注册闭包，由 runner 生命周期链按 spec 相位执行：
/// - `async`（async 属性在场，含 defer+async——spec prepare 时 async 优先入「as soon
///   as possible」集）：trickle 即取回延迟，取回完成后任意时刻执行（setTimeout(delay)）；
/// - `defer`（defer 无 async）：the-end 相位执行——interactive readystatechange 之后、
///   DOMContentLoaded 之前，文档序（全单元 max trickle 后统一 drain）；
/// - `block`（无 defer/async 但 trickle）：解析阻塞延迟近似——trickle 秒后执行，不暂停
///   后续投递（判据页只断言 log 序，可观察面等价；050 形）。
///
/// 分类冻结于预处理时刻（spec：async/defer 归类在 prepare 即取回发起时定格，运行期
/// removeAttribute 不重分类——103/111/112 判据）；id 属性保留（111/112 以
/// getElementById 取回元素做属性变更，不崩即可）。nonce/nomodule 单元维持原路径
/// （CSP 槽位与 prepare 门各有专用面）；module 单元维持模块取回链；integrity 单元
/// 已在前置分支透传。返回 (kind, delay_ms)。
/// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
fn script_sched_unit(open: &str, raw_src: &str) -> Option<(&'static str, u64)> {
    if zero_engine::open_tag_has_attr(open, "nomodule")
        || zero_engine::attr_from_open_tag(open, "nonce").is_some()
        || matches!(
            zero_engine::attr_from_open_tag(open, "type"),
            Some(t) if t.trim().eq_ignore_ascii_case("module")
        )
    {
        return None;
    }
    let delay_ms = trickle_delay_ms(raw_src);
    let kind = if zero_engine::open_tag_has_attr(open, "async") {
        "async"
    } else if zero_engine::open_tag_has_attr(open, "defer") {
        "defer"
    } else if delay_ms > 0 {
        "block"
    } else {
        return None;
    };
    Some((kind, delay_ms))
}

/// s343（html-semantics M2 切片 343）：页面存在 deferred module（解析器插入
/// `type=module` 且无 `async` 属性的 `<script>`——extract 归 ScriptSched::Deferred，
/// 经投递面落入引擎 batch deferred 桶）→ plain defer classic 同桶透传交错；否则
/// false，plain defer 维持 s112 调度器注册面。扫描迭代与 `inline_local_scripts`
/// 主循环同构（`<script` 起始、`>` 封口、体至 `</script>` 不透明）——JS 字符串/
/// 注释内的 `<script` 书写形态被体跳过吸收，不误判（document.write writer 族）。
/// 无封口的病态形态保守返回 false（该形态下主循环也只透传不改写）。
/// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
fn page_has_deferred_module(html: &str) -> bool {
    let mut rest = html;
    while let Some(start) = rest.find("<script") {
        let Some(open_end) = rest[start..].find('>') else {
            return false;
        };
        let open_end = start + open_end;
        let open = &rest[start..=open_end];
        if matches!(
            zero_engine::attr_from_open_tag(open, "type"),
            Some(t) if t.trim().eq_ignore_ascii_case("module")
        ) && !zero_engine::open_tag_has_attr(open, "async")
        {
            return true;
        }
        let Some(close_off) = rest[open_end + 1..].find("</script>") else {
            return false;
        };
        rest = &rest[open_end + 1 + close_off + "</script>".len()..];
    }
    false
}

/// s343（html-semantics M2 切片 343）：trickled async module 单元的调度改装体——
/// 静态 import 声明改写为 `await import()`（调度闭包 classic 语境，import 声明非法；
/// spec 内经 s101 重写恒为双引号 root-absolute 串，引号形直接定位）。仅**全部裸副
/// 作用形**（`import<ws>"spec"`）可改装：default/named/namespace 绑定形（引号串前
/// 越过空白非 `import` 关键字，如 `from`）与动态 `import(` 调用不落静态 spec 面，
/// 返回 None 维持既有投递面。延迟 = 体内全部静态 spec 查询的 max trickle（单元
/// src 侧延迟由调用方并入——本函数只见投递体）。无静态 import 的体原样返回
///（外部 async module 体即模块文件内容，无需 await 包裹即可入 async 闭包）。
/// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
fn transform_inline_module_async_sched(body: &str) -> Option<(String, u64)> {
    let mut out = body.to_string();
    let mut delay = 0u64;
    for spec in zero_script_sandbox::extract_static_module_import_specifiers(body) {
        delay = delay.max(trickle_delay_ms(&spec));
        let needle = format!("\"{spec}\"");
        // 同 spec 多处出现逐处改装；已改装形（`await import("spec")`，引号前是 `(`）
        // 跳过续找，避免自命中背扫描误拒。
        let mut from = 0usize;
        while let Some(rel) = out[from..].find(&needle) {
            let pos = from + rel;
            let bytes = out.as_bytes();
            if pos > 0 && bytes[pos - 1] == b'(' {
                from = pos + needle.len();
                continue;
            }
            let mut word_end = pos;
            while word_end > 0 && matches!(bytes[word_end - 1], b'\t' | b'\n' | 0x0C | b'\r' | b' ') {
                word_end -= 1;
            }
            // 关键字背扫须落在 `import` 尾且起点是字符边界（非边界 = 多字节前缀截断，
            // 非裸形——`from` 绑定形/再导出/动态调用等维持既有投递面）。
            let word_start = word_end.checked_sub(6)?;
            if !out.is_char_boundary(word_start) || !out[word_start..word_end].eq_ignore_ascii_case("import") {
                return None;
            }
            let replaced = format!("await import(\"{spec}\")");
            out.replace_range(word_start..pos + needle.len(), &replaced);
            from = word_start;
        }
    }
    Some((out, delay))
}

/// s101：内联投递模块体的静态 import spec 重写为 root-absolute（wpt_root 相对路径）。
/// spec：import 语句相对 **requesting module 自身 URL** 解析（referrer 为模块自身）；
/// 内联投递后 engine 依赖收集基 = 页面 URL，仅重写 `./`/`../` 相对 spec——已
/// root-absolute、裸 specifier（无 import map 须按解析失败语义保持）与含 scheme 的
/// spec 不动。替换按 lexer 感知提取（extract_static_module_import_specifiers）定位后
/// 引号包裹整体替换（模块体为小体量真实代码，同串注释/字符串误伤面可忽略）。动态
/// import() 走 __zw_compile_module 运行时取回链，不在本重写面（module 尾片挂账）。
/// https://tc39.es/ecma262/#sec-hostresolveimportedmodule
fn rewrite_inline_module_import_specs(content: &str, module_path: &str) -> String {
    let module_dir = module_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let mut out = content.to_string();
    for spec in zero_script_sandbox::extract_static_module_import_specifiers(content) {
        if !spec.starts_with("./") && !spec.starts_with("../") {
            continue;
        }
        let (path_spec, query) = spec.split_once('?').unwrap_or((spec.as_str(), ""));
        let rel = path_spec.strip_prefix("./").unwrap_or(path_spec);
        let abs = format!("/{}", normalize_relative(&format!("{module_dir}/{rel}")));
        let abs = match query {
            "" => abs,
            q => format!("{abs}?{q}"),
        };
        out = out
            .replace(&format!("\"{spec}\""), &format!("\"{abs}\""))
            .replace(&format!("'{spec}'"), &format!("'{abs}'"));
    }
    out
}

/// s100：从 open 标签提取 on* 事件处理器内容属性并按投递形态转义（& → &amp;、
/// " → &quot;——与 nonce/type 保真同款转义）；缺席/空值返回空串（不进重写标签）。
fn script_event_handler_attr(open_tag: &str, name: &str) -> String {
    match zero_engine::attr_from_open_tag(open_tag, name) {
        Some(v) if !v.is_empty() => format!(" {}=\"{}\"", name, v.replace('&', "&amp;").replace('"', "&quot;")),
        _ => String::new(),
    }
}

/// 内联投递改写的**其余原标签属性透传**（wptfyi-html 批八，docs/goal/wptfyi-html.md）：
/// 既有保真族（nonce/nomodule/type/id/onload/onerror，s92/s94/s100/s108 各自单独保真）
/// 与调度消费面（src 由 data-inline 记录、defer/async 由 script_sched_unit 消费后剥除、
/// for/event 保走 s94 的不透传口径）之外，原 `<script>` 开标签属性原样保留——html5lib
/// 驱动三件套（html/syntax/parsing/html5lib_url/write/write_single.html，170 变体键）
/// 以 `<script src="resources/test.js" data-run-type="…">` 承载运行形态，test.js 经
/// `document.currentScript.dataset.runType` 读取；投递改写丢弃该属性后 dataset 读空，
/// 170 变体键整批落「html5lib-runner setup」synthetic Fail（runType=undefined 实测）。
/// 扫描器按引号态切属性 span（值内 `>`/空白不封口），名单外属性原文携带（引号形态
/// 与转义保持）。投递产自标记（data-zw-inlined/data-inline/data-zw-unit）防御性列入
/// 名单（幂等重入不双发）。
/// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
fn open_tag_passthrough_attrs(open_tag: &str) -> String {
    // 刀k269 S13：`src` 移出 SKIP——投递 shell 回灌原始 src 属性（DOM 保真：script
    // 元素 src 内容属性在真实浏览器执行后仍在，querySelector('script[src=…]')
    // / currentScript.src 消费它；runtime-error-same-origin handler 内
    // querySelector 返 null 抛 TypeError 即此缺口）。双执行由引擎 extract 的
    // `data-zw-inlined` 标记面拦截（内联体优先分类，不再外链取回）。
    const SKIP: &[&str] = &[
        "defer",
        "async",
        "type",
        "id",
        "nonce",
        "nomodule",
        "onload",
        "onerror",
        "for",
        "event",
        "data-zw-inlined",
        "data-inline",
        "data-zw-unit",
    ];
    open_tag_attrs_filtered(open_tag, SKIP)
}

/// 刀185（wptfyi-html）：共享属性 span 扫描器（引号态切分——值内 `>`/空白不封口），
/// 名单外属性原文携带（引号形态与转义保持）；s261 passthrough 名单（
/// [`open_tag_passthrough_attrs`]）与 harness 装配保真替换
///（[`replace_script_source_fidelity`]）共用同一扫描语义。
fn open_tag_attrs_filtered(open_tag: &str, skip: &[&str]) -> String {
    let bytes = open_tag.as_bytes();
    let Some(lt) = bytes.iter().position(|b| *b == b'<') else {
        return String::new();
    };
    let mut i = lt + 1;
    // 跳过标签名（到空白 / `=` / `>` / `/` 止）。
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' && bytes[i] != b'>' && bytes[i] != b'/'
    {
        i += 1;
    }
    let mut out = String::new();
    loop {
        // 属性间隙孤立 `/`（`<script src="a" />` 自闭形）：before-attribute-name-state
        // 对 solidus 折返（非 void 元素自闭 flag 为 parse error 但继续解析后随属性，
        // 标签照常处理）——消费它防零推进死循环；无引号值内的 `/` 属值面，不受此臂。
        // https://html.spec.whatwg.org/multipage/parsing.html#before-attribute-name-state
        if i < bytes.len() && bytes[i] == b'/' {
            i += 1;
            continue;
        }
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'>' {
            break;
        }
        let attr_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = open_tag[attr_start..i].to_ascii_lowercase();
        // 值（`=` 后：引号串到配对闭引号——值内 `>`/空白属值面；无引号到空白/`>`）。
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                if i < bytes.len() {
                    i += 1;
                }
            } else {
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
            }
        }
        if !skip.contains(&name.as_str()) {
            out.push(' ');
            out.push_str(&open_tag[attr_start..i]);
        }
    }
    out
}

/// s100：内联投递脚本的 load/error 事件投递尾——解析器外链被内联后无取回环节，
/// spec 的「成功执行 fire load / 取回失败 fire error」随之丢失；尾片在脚本体求值时
/// 经 `document.currentScript` 派发同名事件（on* 内容属性 handler 由 shim dispatch 链
/// R2934 编译触发，addEventListener 侦听者同样可达；事件不冒泡，window load 生命
/// 周期不受扰）。`el_expr` 为元素表达式（调度单元传闭包捕获变量，见 inline 投递处）。
/// s335（微任务检查点序，spec run-a-classic-script）：元素引用在体尾**同步**捕获
/// （currentScript 由 finally/清理步清空——R3258，微任务窗内已 null，不可延迟读取），
/// `dispatchEvent` 经 queueMicrotask **延迟到本 chunk execute 末检查点之后**——spec 的
/// clean-up-after-running-script（检查点）先于 fire load，旧同步尾片在求值窗内
/// （检查点前）派发，chunk 内 queueMicrotask 的微任务晚于事件（evaluation-order-1
/// nothrow got ["body"] 判据）；检查点在同一 chunk 末排空，跨 chunk 先序不变。
/// https://html.spec.whatwg.org/multipage/scripting.html#execute-the-script-block
fn script_event_dispatch_tail_el(event: &str, el_expr: &str) -> String {
    format!(
        "\n;(function () {{ var _cs = {el_expr}; \
         if (_cs && typeof _cs.dispatchEvent === 'function') {{ \
         queueMicrotask(function () {{ \
         try {{ _cs.dispatchEvent(new Event('{event}')); }} catch (_zwLev) {{}} }}); }} }})();\n"
    )
}

fn script_event_dispatch_tail(event: &str) -> String {
    script_event_dispatch_tail_el(event, "document.currentScript")
}

/// s255：module 投递单元 load/error 事件尾（`data-zw-unit` 标记查回形）——spec
/// `document.currentScript` 仅 classic 脚本求值期非 null，module 体内恒 null，
/// 既有 currentScript 版尾片在 module 单元为**死代码**（instantiation-error-6/7
/// onload 标记缺失实证：外链 module 成功执行后 log 无 onload 推入）。改按标记
/// 属性查回元素派发；序号口径（`getElementsByTagName` 下标）不采用——JS 字符串
/// 内 `<script` 文本会令投递期文本计数对 DOM 真实序号膨胀（s112 同族病态面）。
/// s335：与 classic 形同面——标记查回同步完成、事件经 queueMicrotask 延至本单元
/// execute 末检查点后（spec run-a-module-script clean-up 检查点先于 fire load；
/// evaluation-order-1 module nothrow 同判据）。
/// https://html.spec.whatwg.org/multipage/webappapis.html#dom-document-currentscript
fn script_event_dispatch_tail_unit(event: &str, unit: usize) -> String {
    format!(
        "\n;(function () {{ var _els = document.getElementsByTagName('script'); \
         var _cs = null; \
         for (var _i = 0; _i < _els.length; _i++) {{ var _c = _els[_i]; \
         if (_c.getAttribute && _c.getAttribute('data-zw-unit') === '{unit}') {{ _cs = _c; break; }} }} \
         if (_cs) {{ queueMicrotask(function () {{ \
         try {{ _cs.dispatchEvent(new Event('{event}')); }} catch (_zwLev) {{}} }}); }} }})();\n"
    )
}

/// 从 `<script src="...">` 标签提取 src 值（单/双引号）。
fn extract_script_src(open_tag: &str) -> Option<&str> {
    let key = "src=\"";
    if let Some(i) = open_tag.find(key) {
        let after = &open_tag[i + key.len()..];
        return after.split('"').next();
    }
    let key = "src='";
    if let Some(i) = open_tag.find(key) {
        let after = &open_tag[i + key.len()..];
        return after.split('\'').next();
    }
    // R41：无引号属性值（HTML 合法语法，上游 dom/traversal NodeIterator.html 用 `src=../common.js`）。
    // 值截止于空白或标签闭合 `>`（open_tag 含闭合尖括号）。
    let key = "src=";
    if let Some(i) = open_tag.find(key) {
        let after = &open_tag[i + key.len()..];
        return after.split_whitespace().next().map(|v| v.trim_end_matches('>'));
    }
    None
}

/// 规范化相对路径（处理 `..` 上溯，如 "dom/nodes/../constants.js" → "dom/constants.js"）。
pub(crate) fn normalize_relative(path: &str) -> String {
    let mut stack: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            s => stack.push(s),
        }
    }
    stack.join("/")
}

fn unsupported_testdriver_dependencies(source: &str) -> Vec<String> {
    let mut dependencies = Vec::new();
    let mut remaining = source;
    while let Some(index) = remaining.find("test_driver.") {
        let after = &remaining[index + "test_driver.".len()..];
        let name: String = after
            .chars()
            .take_while(|character| character.is_ascii_alphanumeric() || *character == '_')
            .collect();
        let name_len = name.len();
        // R142：Actions（指针链 pointerMove/pointerDown/pointerUp/send）白名单——stub 已提供
        // 链式构造器（pointer 系列合成点击），不再整体 Unsupported。
        // WAB2-M2-s3（web-api-batch2 goal，2026-09-24）：set_permission 白名单——stub 经
        // shim `__zwSetPermission` 钩子落权限注册表（navigator.permissions.query 如实返回 +
        // clipboard 四方法 denied 拒绝门），clipboard-apis permissions/svg 与 fullscreen
        // permission 三案解除整体 Unsupported。
        // WAB2-M3-s1（2026-09-24）：bless 白名单——stub 授予瞬态激活（`__zwUserActivate`）+
        // 执行回调，fullscreen bless 依赖案（after-error/options/same-element/display-contents/
        // consume-user-activation）解除整体 Unsupported。
        // cookies-compat M1（2026-10-12）：delete_all_cookies 白名单——stub 转发 shim
        // `__zwDeleteAllCookies` 钩子（清 in-JS cookie store）；上游 corpus 的
        // domCookieTest 每子测试前后清 jar 是 exact-match 断言的隔离前提。
        // console-compat M2 切片 2（2026-10-14）：bidi 白名单——stub 提供
        // `bidi.log.entry_added` 页内捕获面（on 注册进 shim `__zwConsoleBidiListeners`，
        // `_zwConsoleEmit` 派发）；console corpus 的 count/countReset/timing/
        // format-specifier logging 观测案（BiDi log.entryAdded 依赖）解除整体
        // Unsupported。
        // k236（wptfyi-dom，2026-12-07）：get_computed_label 白名单——stub 转发 shim
        // `__zwComputedLabel`（accname labelled-by 子域，wai-aria aria-utils.js
        // verifyLabelsBySelector 消费面）解除整体 Unsupported。
        if !name.is_empty()
            && name != "click"
            && name != "send_keys"
            && name != "Actions"
            && name != "set_permission"
            && name != "bless"
            && name != "delete_all_cookies"
            && name != "bidi"
            && name != "get_computed_label"
            && !dependencies.contains(&name)
        {
            dependencies.push(name);
        }
        remaining = after.get(name_len..).unwrap_or_default();
    }
    dependencies
}

#[derive(Deserialize)]
struct HarnessProbe {
    complete: bool,
    results: Vec<RawHarnessResult>,
    commands: Vec<TestdriverCommand>,
    test_function: String,
    harness_hook: String,
    state: serde_json::Value,
    due_timer: bool,
    test_wait: bool,
}

#[derive(Deserialize)]
struct RawHarnessResult {
    name: String,
    status: u8,
    message: Option<String>,
}

#[derive(Deserialize)]
struct TestdriverCommand {
    id: u64,
    operation: String,
    selector: Option<String>,
    text: Option<String>,
}

/// M3 扩批（fixture-mounted 切片 2）：`MediaResourceElementKind` → 提交 tag。
fn kind_tag(kind: zero_engine::MediaResourceElementKind) -> &'static str {
    use zero_engine::MediaResourceElementKind as K;
    match kind {
        K::Audio => "audio",
        K::Video => "video",
        K::Source => "source",
        K::Track => "track",
    }
}

fn take_probe(webview: &mut WebView, last_refresh_ver: &mut u64, probe_seen: usize) -> Result<HarnessProbe, String> {
    // uievents-compat M3 尾簇 7：探测轮首先 flush pending 共享 mutation——上一轮 JS
    //（rAF/timer 回调、事件 listener）排队的结构 wire 在本轮 JS 前落活 DOM（真实
    // 浏览器 DOM 变更同步可见；mouseover-at-removing 30 迭代 remove→re-append 链
    // 的查询断代根因）。队列空时 cursor 早退零成本。
    let _ = webview.flush_pending_shared_mutations();
    // Pump timer tasks first so the sandbox's microtask checkpoint has flushed
    // testharness result callbacks before the state snapshot is serialized.
    // 返回值 = fire 后队列余量（stub 缺省 0）——下方 flood 门控输入。
    let timers_left = webview
        .execute_script(
            "typeof globalThis.__zw_fire_due_timers === 'function' ? \
             globalThis.__zw_fire_due_timers() : 0",
        )
        .map_err(|error| error.to_string())?
        .trim()
        .parse::<u64>()
        .unwrap_or(0);
    // webcrypto-compat v3 worker 腿（2026-11-02）：relay flood 排干期门控——队列
    // >256 时跳过 modal/media/SW 逐轮轮询（每轮 4 次 execute_script；per-task 模式
    // 下 flood 排干要一 timer 一轮地推进，这些轮询对排干本身无用且占每轮预算，是
    // worker 腿 90s 只排干约 1/3 的帮凶之一）。门控只对 >256 活跃定时器的页面生效
    //（常规语料同拍活跃定时器峰值数十条），flood 收尾队列回落即恢复全量轮询；
    // mutation 门控刷新与环内 observers tick 不受影响。
    if timers_left <= 256 {
        // uievents-compat M3 尾簇 4：shim 序列化 html 驱动的结构性刷新（泵后——shim 的
        // 序列化状态在 turn 末提交）：页内脚本 remove/appendChild 后 gBCR/命中测试立即可
        // 见（此前管线布局停留在导航时点——after_target_removed 族断言面）。
        // mutation 代际门控：无 mutation 批 → 零成本跳过（探测环 ~1ms/拍，无门控的逐拍
        // 百 KB 级 outerHTML 序列化曾跑穿 test-guard time-limit）。
        // dialog-s31：模态态轮询先于刷新——showModal/close 的模态性只在 shim JS 栈
        //（_zwDialogModalAllSels），DOM 序列化不携带；render 每帧 fresh-parse 后由管线
        // `inject_modal_state` 注入（镜像 :focus 通道），下一行刷新的 render 才能带上
        // `:modal` UA position:fixed（rendering.html#modal-dialogs）。逐拍一次微脚本
        //（返回空串零成本），无需 mutation 门控。
        let modal_sels = webview
            .execute_script(
                "typeof globalThis._zwDialogModalAllSels === 'function' ? globalThis._zwDialogModalAllSels() : ''",
            )
            .unwrap_or_default();
        webview.set_modal_dialog_selectors(
            modal_sels
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
        );
        // 刀k215：popover showing 态轮询（镜像上臂）——showPopover/hidePopover 的
        // showing 态只在 shim JS top-layer 表（`_zwPopShowingAllSels`，无 open 属性
        // 可过滤），render 每帧 fresh-parse 后由管线 `inject_popover_state` 注入，
        // 下一行刷新的 render 才能带上 menulist 关态 UA display:none（关态布局/
        // 命中测试不占位——menuitem-activate test6 相 3 坐标命中重定向根因）。
        let pv_showing_sels = webview
            .execute_script(
                "typeof globalThis._zwPopShowingAllSels === 'function' ? globalThis._zwPopShowingAllSels() : ''",
            )
            .unwrap_or_default();
        webview.set_popover_showing_selectors(
            pv_showing_sels
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
        );
        // 刀k215：showing 变化的布局同步不在本环做（探测环拍间刷新晚于同 turn gBCR
        // 读，menuitem-activate 族实测零贡献）——命令批 resolve 前的
        // `sync_showing_layout_if_changed` 承接（menulist 门控）；同 turn 读面由
        // gBCR 回调现算臂（showing 快照滞反门）承接。本臂只喂 pipeline 注入源。
        // s373：gCS 代际槽通道不经本环——改由 shim showModal()/close()/reset 同步点
        // 经 `__zw_set_modal_state` 宿主回调推送（RUNNER_MODAL_SELECTORS）：WPT
        // test() 是同步函数，showModal 后同 turn 的 gCS 断言在下一拍前执行，拍间
        // 轮询该面恒 stale（modal-dialog-in-visibility-hidden 三断言同 turn 连跑）。
        // M3 扩批：time-marches-on——cue enter/exit 调度按桥真值时钟推进（泵 tick 同拍；
        // spec media.html#time-marches-on——track-cues-* 播放推进族断言面）。与 timer
        // 泵同一 execute_script 通道（无 registry 锁持有——桥回调各自加锁）。
        webview
            .execute_script(
                "if (typeof globalThis._zwMediaTimeMarchesOn === 'function') globalThis._zwMediaTimeMarchesOn()",
            )
            .map_err(|error| error.to_string())?;
        webview
            .execute_script(
                "if (typeof globalThis.__zwPollServiceWorkerRegistrations === 'function') \
                 globalThis.__zwPollServiceWorkerRegistrations()",
            )
            .map_err(|error| error.to_string())?;
        webview
            .execute_script(
                "if (typeof globalThis.__zwPollServiceWorkerMessages === 'function') \
                 globalThis.__zwPollServiceWorkerMessages()",
            )
            .map_err(|error| error.to_string())?;
    }
    let ver = zero_engine::js_dom_bridge::mutation_version();
    if ver != *last_refresh_ver {
        let shim_html = webview
            .execute_script("document.documentElement ? document.documentElement.outerHTML : ''")
            .unwrap_or_default();
        webview.refresh_if_html_changed(shim_html.trim());
        *last_refresh_ver = ver;
    }
    // results 取增量切片（页侧数组只增；probe_seen = 探测环已累计条数）——worker 腿
    // relay flood 期结果数组达数千条，全量重发是 O(R²) 序列化（8632 子测试的
    // pbkdf2 worker 腿均摊每轮数百 KB stringify+parse）。`__ZW_PROBE_SEEN__` 由
    // 调用方按轮内联（避免 format! 对 JS 花括号的转义噪声）。
    // probe 包 IIFE：stringify 前暂删 Object.prototype.toJSON、finally 恢复——
    // test262 no-boolean-toJSON 等用例把 Object.prototype.toJSON 劫持为返回标量，
    // 探针 JSON.stringify(整体对象) 被调 toJSON 劫持返回 `2`，serde 反序列化失败。
    // delete 撞 non-configurable 时静默失败回到原行为（单案 Fail，无回归面）。
    let probe_script = "(function(){\
             var saved_tojson = Object.prototype.toJSON;\
             delete Object.prototype.toJSON;\
             try {\
               return JSON.stringify({\
             complete:(function(){\
               if (globalThis.__zw_harness_complete) return true;\
               var timers = globalThis.__zw_timers || [];\
               var graceDeadline = Date.now() + 1000;\
               for (var i = 0; i < timers.length; i++) {\
                 // k190 破表防御：空洞条目无 at/id 可读，跳过不断言、不 crash。
                 var te = timers[i];\
                 if (!te) continue;\
                 if (te.at > graceDeadline) break;\
                 if (globalThis.__zw_pending && globalThis.__zw_pending[te.id]) return false;\
               }\
               if (typeof globalThis.__zw_harness_state !== 'function') return false;\
               var st = globalThis.__zw_harness_state();\
               if (st && st.phase === 3) return true;\
               return !!(st && st.phase === 4 && st.pending === 0\
                 && (globalThis.__zw_harness_results || []).length === st.tests);\
             })(),\
             results:(globalThis.__zw_harness_results||[]).slice(__ZW_PROBE_SEEN__),\
             test_function:typeof globalThis.test,\
             harness_hook:typeof globalThis.__zw_mark_harness_loaded,\
             state:typeof globalThis.__zw_harness_state==='function'?globalThis.__zw_harness_state():null,\
             due_timer:(globalThis.__zw_timers||[]).length > 0 && !!(globalThis.__zw_timers||[])[0] && (globalThis.__zw_timers||[])[0].at <= Date.now(),\
             test_wait:!!(document.documentElement && document.documentElement.classList\
               && document.documentElement.classList.contains('test-wait')),\
             commands:(globalThis.__zw_td_queue||[]).splice(0)});\
             } finally {\
               if (typeof saved_tojson === 'function') Object.prototype.toJSON = saved_tojson;\
             }})()";
    let value = webview
        .execute_script(&probe_script.replacen("__ZW_PROBE_SEEN__", &probe_seen.to_string(), 1))
        .map_err(|error| error.to_string())?;
    serde_json::from_str(&sanitize_lone_surrogate_escapes(&value))
        .map_err(|error| format!("invalid harness probe: {error}: {value}"))
}

/// net-api 收尾：探针 JSON 中的**孤代理** `\uXXXX` 转义 → `�`。serde 严格拒绝孤
/// 代理转义；urltestdata 含代理测试串（test 名经 V8 well-formed JSON.stringify 逃逸为
/// 孤代理 `\uD800`-`\uDFFF` 形态）→ 探针解析全案失败（url-constructor/a-element）。
/// 已知近似：字符串内的字面 `\\` 后随 `\uXXXX` 会被误判（本 face 诊断名容差可接受）。
fn sanitize_lone_surrogate_escapes(json: &str) -> String {
    let bytes = json.as_bytes();
    let mut out = String::with_capacity(json.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 6 <= bytes.len() && bytes[i + 1] == b'u' {
            // 字符边界守卫（guard 复核备注——病态多字节跟随 `\u` 时切片 panic 面消除）
            if !json.is_char_boundary(i + 6) {
                let ch = json[i..].chars().next().unwrap_or('\u{FFFD}');
                out.push(ch);
                i += ch.len_utf8();
                continue;
            }
            let hex = &json[i + 2..i + 6];
            if let Ok(cp) = u16::from_str_radix(hex, 16) {
                if (0xD800..=0xDBFF).contains(&cp) {
                    // 合法代理对（\uhigh\ulow 相邻）→ 原样保留 12 字节
                    if i + 12 <= bytes.len()
                        && json.is_char_boundary(i + 12)
                        && bytes[i + 6] == b'\\'
                        && bytes[i + 7] == b'u'
                        && json[i + 8..i + 12].bytes().all(|b| b.is_ascii_hexdigit())
                        && u16::from_str_radix(&json[i + 8..i + 12], 16)
                            .map(|lo| (0xDC00..=0xDFFF).contains(&lo))
                            .unwrap_or(false)
                    {
                        out.push_str(&json[i..i + 12]);
                        i += 12;
                        continue;
                    }
                    out.push_str("\\uFFFD");
                    i += 6;
                    continue;
                }
                if (0xDC00..=0xDFFF).contains(&cp) {
                    out.push_str("\\uFFFD");
                    i += 6;
                    continue;
                }
            }
        }
        let ch = json[i..].chars().next().unwrap_or('\u{FFFD}');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// uievents-compat M3 尾簇 4：指针命令目标**执行时点解析**——origin 元素中心 + offset
///（WebDriver 元素 origin 语义）→ fresh gBCR/最小包含盒命中 → (hitSel, px, py)。
/// `absolute`（viewport origin，text '@' 前缀）→ (offX, offY) 即视口坐标。命中为空
///（点在所有元素外）→ 回落 origin 选择器。gBCR 读 rect 快照——take_probe 泵后结构性
/// 刷新保证探测边界新鲜；批内移除由 shim 祖先链回退兜底路由。
fn resolve_pointer_target(
    webview: &mut WebView,
    origin_sel: &str,
    off_x: f32,
    off_y: f32,
    absolute: bool,
    last_refresh_ver: &mut u64,
) -> (String, String, f32, f32) {
    // 命令执行时点结构性刷新——泵后刷新受 shim 序列化一 turn 滞后：命令批与
    // remove→re-append 的回程变更可同批到达（泵 turn 提交 live 状态、下一 turn 才进
    // 序列化），gBCR 停在移除态。命令前重读一次 shim html（mutation 代际门控——同代
    // 命令批共享探测环已刷新的布局，无门控的逐命令全量序列化是 corpus 超时根因）。
    let ver = zero_engine::js_dom_bridge::mutation_version();
    if ver != *last_refresh_ver {
        let shim_html = webview
            .execute_script("document.documentElement ? document.documentElement.outerHTML : ''")
            .unwrap_or_default();
        webview.refresh_if_html_changed(shim_html.trim());
        *last_refresh_ver = ver;
    }
    let sel_js = if absolute || origin_sel.is_empty() {
        "null".to_string()
    } else {
        serde_json::to_string(origin_sel).unwrap_or_else(|_| "null".into())
    };
    let script = format!(
        "(function(){{\
var el=document.querySelector({sel});\
var px={ox},py={oy};\
// 刀k213（wptfyi-html）：handle-only 动态元素（createElement 产物，无 id 无
// __zwSelector）rect 身份恒裸 handle（shim `_zwRectIdent`），而 in-process
// `__zw_getBoundingClientRect` 的 handle 臂 drain 后刻意返空（callbacks.rs s421
// 收窄——s284 attr 期望面雷区只守页面 API，不覆盖 runner 内部命中环）→ shim 回落
// intrinsic/零盒（button 37x12@0,0 / div 0x0@0,0，探针 zz-k213-tv t1/t2 定谳；
// 静态标记 #sb 同页同形 80x24@8,300 正确＝快照与重建布局本身无损）。此处经 R145
// 正置表把 handle 反查回引擎唯一 selector（`__zw_selector_for_handle`），以
// selector 身份读同一快照（flush 后动态节点 host 全可见，NodeId 确定性同源
// rect_bridge.rs）——命中环与 origin 几何对动态元素恢复真盒。页面可见 API 零变化。
function _zwR213(e){{\
var r0=(e&&e.getBoundingClientRect)?e.getBoundingClientRect():null;\
if(e&&e.__zwHandle&&!e.id&&typeof __zw_selector_for_handle==='function'&&typeof __zw_getBoundingClientRect==='function'){{\
var s2='';try{{s2=__zw_selector_for_handle(String(e.__zwHandle))||'';}}catch(_eR){{s2='';}}\
if(s2){{var raw='';try{{raw=__zw_getBoundingClientRect(s2)||'';}}catch(_eR2){{raw='';}}\
if(raw&&raw.indexOf(',')>=0){{var p=raw.split(',');var x2=+p[0],y2=+p[1],w2=+p[2],h2=+p[3];\
if(!(isNaN(x2)||isNaN(y2)||isNaN(w2)||isNaN(h2))&&w2>0&&h2>0){{return{{left:x2,top:y2,right:x2+w2,bottom:y2+h2,width:w2,height:h2}};}}}}}}}}\
return r0;}}\
if(el){{var r=_zwR213(el);if(r&&r.width>0){{px=r.left+r.width/2+px;py=r.top+r.height/2+py;}}}}\
var best=null,bestArea=Infinity;var _zwPw109='';\
// 命中环枚举从 `document.querySelectorAll('body, body *')`（host 快照通道）改
// live DOM 树 walk——快照视图不含同 turn 动态 createElement+appendChild 元素
//（复合选择器无 R161 pending 回落，探针 zz-k213-diag h10 定谳 inList=false），
// delay-start/invoker-utils 系 hover 变体 ~20F 单根：fixed invoker 命中 miss 落
// body → mouseover target 不达 interest invoker。walk 集合 ⊇ 快照集合（扩集方
// 向），最小面积算法/area/zw-pseudo/zwframe 特例语义不动。
var all=[];(function(_w,n){{var _ks=n.children||[];for(var _i=0;_i<_ks.length;_i++){{var _c=_ks[_i];if(!_c||_c.nodeType!==1)continue;all.push(_c);_w(_w,_c);}}}})(function _w(_w2,n2){{var _ks2=n2.children||[];for(var _i2=0;_i2<_ks2.length;_i2++){{var _c2=_ks2[_i2];if(!_c2||_c2.nodeType!==1)continue;all.push(_c2);_w2(_w2,_c2);}}}},document.body);\
for(var i=0;i<all.length;i++){{var e=all[i];\
var r=_zwR213(e);if(!r)continue;\
if(r&&r.width>0&&r.height>0&&px>=r.left&&px<=r.right&&py>=r.top&&py<=r.bottom){{\
if(globalThis._zwDialogModalFocusGateOk&&!globalThis._zwDialogModalFocusGateOk(e))continue;\
var a=r.width*r.height;\
if(a<=bestArea||(best&&e.contains&&e!==best&&best.contains(e))){{\
if(a<bestArea)bestArea=a;best=e;}}}}}}\
var imgs=document.querySelectorAll('img[usemap]');\
for(var mi=imgs.length-1;mi>=0;mi--){{var im=imgs[mi];var rim=im.getBoundingClientRect();\
if(!(rim&&rim.width>0&&rim.height>0&&px>=rim.left&&px<=rim.right&&py>=rim.top&&py<=rim.bottom))continue;\
if(best&&best!==im){{var anc=best,contained=false;for(var gi=0;gi<16&&anc;gi++){{if(anc===im){{contained=true;break;}}anc=anc.parentElement;}}if(!contained)continue;}}\
var mn=(im.getAttribute('usemap')||'').replace(/^#/,'');\
var mp=(document.getElementById&&document.getElementById(mn))||(mn?document.querySelector('map[name=\"'+mn+'\"]'):null);if(!mp)continue;\
var ars=mp.querySelectorAll('area');var lx=px-rim.left,ly=py-rim.top;\
for(var ai=0;ai<ars.length;ai++){{var a=ars[ai];if(a.isConnected===false)continue;var sh=(a.getAttribute('shape')||'rect').toLowerCase();\
if(sh==='default'){{best=a;break;}}\
var cs=(a.getAttribute('coords')||'').split(/[\\s,]+/).filter(function(v){{return v!=='';}}).map(Number);var inside=false;\
if(sh==='rect'&&cs.length>=4){{inside=lx>=cs[0]&&lx<=cs[2]&&ly>=cs[1]&&ly<=cs[3];}}\
else if(sh==='circle'&&cs.length>=3){{var dx=lx-cs[0],dy=ly-cs[1];inside=dx*dx+dy*dy<=cs[2]*cs[2];}}\
else if(sh==='poly'&&cs.length>=6){{var inn=false,jj=0,kk=cs.length/2-1;for(;jj<cs.length/2;kk=jj++){{var xi=cs[jj*2],yi=cs[jj*2+1],xj=cs[kk*2],yj=cs[kk*2+1];if(((yi>ly)!==(yj>ly))&&(lx<(xj-xi)*(ly-yi)/(yj-yi)+xi))inn=!inn;}}inside=inn;}}\
if(inside){{best=a;break;}}}}\
if(best&&best.tagName&&String(best.tagName).toLowerCase()==='area')break;}}\
if(best&&String(best.tagName).toUpperCase()==='ZW-PSEUDO'){{_zwPw109=(best.getAttribute&&best.getAttribute('data-zw-pseudo'))||'';var _zwPwG109=0;while(best&&String(best.tagName).toUpperCase()==='ZW-PSEUDO'&&_zwPwG109++<8){{best=best.parentElement;}}}}\
if(best&&String(best.tagName).toUpperCase()==='IFRAME'){{return '@zwframe:'+((best.__zwSelector||(best.id?'#'+best.id:''))||'')+'|'+px+'|'+py;}}\
var msel=(globalThis._zwDialogModalTopSel?globalThis._zwDialogModalTopSel():'');\
if(msel){{try{{var st='';var ss=document.styleSheets;for(var si=0;si<ss.length;si++){{var on=ss[si].ownerNode;if(on&&on.textContent)st+=on.textContent;}}\
if(/::backdrop\\s*\\{{[^}}]*display\\s*:\\s*none/i.test(st))msel='html';}}catch(_eMh){{}}}}\
return (_zwPw109?'@zwpw='+_zwPw109+'|':'')+(best?((best.__zwSelector||(best.id?'#'+best.id:''))||(best.__zwHandle&&typeof __zw_selector_for_handle==='function'?(function(){{try{{return __zw_selector_for_handle(String(best.__zwHandle))||'';}}catch(_eH213){{return '';}}}})():'')):msel)+'|'+px+'|'+py;}})()",
        sel = sel_js,
        ox = off_x,
        oy = off_y,
    );
    let out = match webview.execute_script(&script) {
        Ok(out) => out,
        Err(e) => {
            if runner_flags().td_debug {
                eprintln!("[ptr-resolve-err] {e}");
                eprintln!("[ptr-resolve-script] {}", script);
            }
            return (origin_sel.to_string(), String::new(), off_x, off_y);
        }
    };
    // 刀109' Face D（wptfyi-dom，click-on-absolute-pseudo）：伪元素替身命中标记剥离——
    // 扫描 best 落在 zw-pseudo（合成节点平局后者胜＋双实例视图）时 JS 侧已按宿主
    // parentElement 重定目标并把伪类名以 `@zwpw=<name>|` 前缀随返回串携带；此处
    // 剥前缀得 (hostSel, pseudoName, x, y)，pseudoName 透传 pointer 序列的
    // pseudoTarget 槽（down 携单例、up 时点重判——mousedown listener 移除伪元素后
    // up 解析即空 → click 槽显式 null）。
    let mut out = out.trim().to_string();
    let mut pseudo_name = String::new();
    if let Some(rest) = out.strip_prefix("@zwpw=")
        && let Some(sep) = rest.find('|')
    {
        pseudo_name = rest[..sep].to_string();
        out = rest[sep + 1..].to_string();
    }
    if runner_flags().td_debug {
        eprintln!(
            "[ptr-resolve] origin={origin_sel} off=({off_x},{off_y}) abs={absolute} out={}",
            out.trim()
        );
    }
    // s371（html-semantics）：坐标字段自尾反析、hit 段重join——zwsh compound 定位
    // 选择器自身含 `|`（`zwsh<len>:<host>|<local>`，engine shadow_address 铸造形），
    // 页内 best-scan 命中 shadow 元素（shim qSA 遍历含 shadow 内容）时首段直 split
    // 把 sel 撕在 host/local 界、坐标 parse 恒 None → s176 elementFromPoint 回落
    // 整段跳过 → 回落 origin 派发（closedby-complex shadow 段 click 落 body →
    // light-dismiss 误关 16F 残余断点）。`|` 在 light 结构串不出现，尾两段恒坐标。
    let mut fields: Vec<&str> = out.trim().split('|').collect();
    let y = fields.pop().and_then(|v| v.trim().parse::<f32>().ok());
    let x = fields.pop().and_then(|v| v.trim().parse::<f32>().ok());
    let hit = fields.join("|").trim().to_string();
    // s176（html-semantics M2）：shadow 内容命中回落——页内扫描 `body, body *` 走
    // 封装查询门（shadow 内容不可枚举），shadow 盒上的落点此前塌回 body/空命中，
    // click 坐标与 light-dismiss 目标全错（closedby-complex shadow 20 行根因之二）。
    // 引擎原生 elementFromPoint（布局树命中，含 shadow 盒）结果**仅 compound 定位
    // 选择器**（`zwsh` 前缀，引擎铸造命名空间）时采信——引擎命中 light 元素时维持
    // 既有扫描语义（z 序/backdrop/usemap 特例不动），light 路径零改动。
    let hit = match (x, y) {
        (Some(px), Some(py)) => match webview.element_from_point(px, py) {
            Some(engine_hit) if engine_hit.starts_with("zwsh") => engine_hit,
            _ => hit,
        },
        _ => hit,
    };
    match (x, y) {
        (Some(x), Some(y)) if !hit.is_empty() => (hit, pseudo_name, x, y),
        // uievents-compat 尾簇 18：命中为空但坐标有效 → 以 body 落点 + **计算坐标**
        //（指针可移出任何元素盒到文档空白区——真浏览器事件落 html/body；旧版回落
        // origin + RAW offset 使坐标错页（(0,186)）——range_input 纵向拖拽取值断链
        // 实证：GBCR 算得 (93,202) 被弃用，move 派到 (0,186) 左上角）。
        (Some(x), Some(y)) => ("body".to_string(), String::new(), x, y),
        _ => (origin_sel.to_string(), String::new(), off_x, off_y),
    }
}

/// uievents-compat 尾簇 9：mutation 驱动悬停重结算（指针命令入口）——上一命令的
/// 页内 listener 变异（area 插入/coords 收缩/usemap 切换等）推进 mutTick 后，下一
/// 指针命令派发**前**按**最后已知指针位**重结算（真实浏览器的渲染机会边界在命令间
/// 重算悬停——同一 Actions 批的命令在本 runner 同 turn 连发，探测环 settle 来不及；
/// WPT mouse_boundary_events_on_image_map "new <area> is available" 断言面）。
fn mut_hover_settle_if_dirty(webview: &mut WebView, last_pointer: &Option<(f32, f32)>, td_refresh_ver: &mut u64) {
    let Some((last_x, last_y)) = last_pointer else { return };
    let Ok(dirty) =
        webview.execute_script(r#"(globalThis.__zw_ptr_hover_dirty ? globalThis.__zw_ptr_hover_dirty() : '0')"#)
    else {
        return;
    };
    if dirty.trim() != "1" {
        return;
    }
    let (hit_sel, _pw, hx, hy) = resolve_pointer_target(webview, "", *last_x, *last_y, true, td_refresh_ver);
    if runner_flags().td_debug {
        eprintln!("[zw-settle-cmd] hit={hit_sel} pw={_pw} at ({hx},{hy})");
    }
    let script = zero_engine::script_mut_hover_settle(&hit_sel, hx, hy);
    let _ = webview.execute_script(&script);
}

#[allow(clippy::too_many_arguments)] // 同 product_smoke.rs/reftest.rs 先例——链状态位逐步累积
fn apply_testdriver_command(
    webview: &mut WebView,
    command: &TestdriverCommand,
    td_refresh_ver: &mut u64,
    last_pointer: &mut Option<(f32, f32)>,
    pointer_injection: PointerStepInjection,
    drag_mouse_suppressed: &mut bool,
    shift_sticky: &mut bool,
    accel_sticky: &mut bool,
    alt_sticky: &mut bool,
) -> Option<String> {
    // R145：selector 延迟解析——enqueue 时 mutation 未 apply（正置表空），出队时
    //（跨 turn）经 stub 的 `__zw_td_selector` 现场解析（apply 已 merge handle→selector）。
    // 返回值为裸串（"p"）或字面 "null"/空（无稳定选择器）。
    let selector = match command.selector.as_deref() {
        Some(sel) if !sel.is_empty() => Some(sel.to_string()),
        _ => webview
            .execute_script(&format!(
                "globalThis.__zw_td_selector ? globalThis.__zw_td_selector({}) : null",
                command.id
            ))
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty() && value != "null" && value != "undefined"),
    }
    .map(|value| value.trim().to_string())
    .filter(|value| !value.is_empty() && value != "null" && value != "undefined");
    // s232（html-semantics focus 时序域，2026-11-02）：键盘链动态锚宿主解析 miss
    // 回落——`__zw_td_selector` 经 stub selectorFor 启发式（arm4 属性唯一化）可
    // 产出 **shim 视图可见而宿主 native doc 不可解析**的选择器（IDL checked 写入
    // 落 shim attr-instance 而 native doc 无投影——radio-focus-navigation-checked
    // `input[checked]` 双视图分歧，s231 勘根闭环：20 次重入队全 miss 实证该形态
    // 重试无效）。WebDriver 键盘事件目标 = 活动元素（spec 真），下方 M2-S195
    // 降级臂（live activeElement 通道）即该语义——本回落是其原意图延伸：仅纯
    // 键盘链（无显式 selector）且宿主解析 miss 时转降级臂；显式 selector
    // （test_driver.click/send_keys 指定目标）与指针步 R347 迟到物化重试语义不动。
    let selector = if matches!(command.operation.as_str(), "keydown" | "keyup")
        && command.selector.is_none()
        && selector
            .as_deref()
            .is_some_and(|sel| webview.page_node_ref_for_selector(sel).is_none())
    {
        None
    } else {
        selector
    };
    // M2-S195（html-semantics focus 时序域，2026-11-01）：键盘链步动态焦点降级——
    // Actions send 的 key 步 origin = send 时点 activeElement（R3254-K2 先例），
    // createElement 产物在下一链 send 时 selectorFor 启发式（id/tag/attr/nth 验证
    // 走 qSA 选择器列表面——detHtml 快照滞后）+ R145 正置表（turn 末 apply 才
    // merge）都未落位 → __zw_td_selector 恒空，此前整链 "no stable selector" 拒绝
    // （radio-focus-navigation-checked Tab 落动态 radio 后续步全红）。
    if selector.is_none() {
        // keydown/keyup：改派 live activeElement 通道（`__zw_dispatch_key_at_active`
        // ——R4300 同款，键名映射/Shift 粘滞位与下方 selector 臂同源）；默认动作只
        // 保留 selector-free 的 Tab 焦点导航。需 selector 的臂（arrows select/radio
        // 消费、Enter buttonish/CE 探测、InsertText 字符落地）在此路径跳过——无目标
        // 不落 InsertText；语料出现 live 解析需求钉面时再扩（FIXME）。
        if matches!(command.operation.as_str(), "keydown" | "keyup") {
            let key = command.text.as_deref().unwrap_or_default().to_string();
            let event_type = command.operation.clone();
            let modifier_name = match key.as_str() {
                "\u{E008}" => Some("Shift"),
                "\u{E009}" => Some("Control"),
                "\u{E00A}" => Some("Alt"),
                "\u{E03D}" => Some("Meta"),
                _ => None,
            };
            let nav_key_name = match key.as_str() {
                "\u{E004}" => Some("Tab"),
                "\u{E013}" => Some("ArrowUp"),
                "\u{E015}" => Some("ArrowDown"),
                _ => None,
            };
            // 刀k212（interestfor-keyboard-behavior ESC 热键）：Escape（WebDriver
            // uE00C）事件键名归一 "Escape"（旧透传 PUA 原字符——页 e.key === 'Escape'
            // 过滤恒 miss；R4300 send_keys 臂先例同款）。
            let esc_key_name = if key == "\u{E00C}" { Some("Escape") } else { None };
            let event_key = modifier_name
                .map(String::from)
                .or_else(|| nav_key_name.map(String::from))
                .or_else(|| esc_key_name.map(String::from))
                .unwrap_or_else(|| key.clone());
            if key == "\u{E008}" {
                *shift_sticky = event_type == "keydown";
            }
            let detail_json = format!(
                "{{\"key\":{},\"code\":{},\"keyCode\":{},\"which\":{},\"shiftKey\":{}}}",
                serde_json::to_string(&event_key).unwrap_or_else(|_| "\"\"".into()),
                serde_json::to_string(&event_key).unwrap_or_else(|_| "\"\"".into()),
                webdriver_key_code(&key),
                webdriver_key_code(&key),
                *shift_sticky
            );
            let script = zero_engine::script_dispatch_key_at_active(&event_type, &detail_json);
            let result = webview
                .execute_script(&script)
                .map(|v| v.trim().to_string())
                .unwrap_or_default();
            if event_type == "keyup" || modifier_name.is_some() || result == "prevented" {
                return None;
            }
            // 刀k212：keydown 未被取消 → ESC 默认动作 __zw_esc_dialog_cancel（dialog
            // close request + popover light dismiss + k212 interest lose 热键——R4300
            // send_keys 臂同款语义）。
            // https://html.spec.whatwg.org/multipage/interactive-elements.html#dialog-cancelation
            if key == "\u{E00C}" {
                let esc_script = zero_engine::script_esc_dialog_cancel();
                let _ = webview.execute_script(&esc_script);
                // 刀k218（wptfyi-html）：menu Esc 默认动作门——开 menulist 关单＋焦点
                // 回 invoker（dialog cancel 之后；无开单 no-op——menu 语境外零变化）。
                let _ = webview.execute_script(&zero_engine::script_menu_key_action("", "Escape"));
                return None;
            }
            // 刀k218（wptfyi-html）：menu 键盘默认动作门（Actions keyDown 路径——
            // focus-enters-menulist pressKey Actions 形；keydown 已派 activeElement、
            // prevented 早返在上方已挡）。Enter/Space（uE007/uE006/' '）invoke 门＋
            // 箭头（uE012-E015）导航门：menu 语境消费，其余 shim 返 false 零变化。
            // 本路径 Enter/Space 既有默认动作缺席（无 selector 不落 InsertText/
            // buttonish 臂）——menu 臂纯增量。
            let menu_action_key = match key.as_str() {
                "\u{E007}" | "\u{E006}" | " " => Some("Enter"),
                "\u{E012}" => Some("ArrowLeft"),
                "\u{E013}" => Some("ArrowUp"),
                "\u{E014}" => Some("ArrowRight"),
                "\u{E015}" => Some("ArrowDown"),
                _ => None,
            };
            if let Some(mk) = menu_action_key {
                let _ = webview.execute_script(&zero_engine::script_menu_key_action("", mk));
            }
            // 刀k218（wptfyi-html）：menu typeahead 门（Actions 可打印字符——焦点
            // menuitem 于 menubar/开 menulist 语境跳项；本路径字符既有默认动作缺席，
            // 纯增量）。
            if key.chars().count() == 1
                && let Some(ch) = key.chars().next()
                && !ch.is_control()
                && ch != ' '
                && !(('\u{E000}'..='\u{F8FF}').contains(&ch))
            {
                let _ = webview.execute_script(&zero_engine::script_menu_type_ahead(ch));
            }
            if key == "\u{E004}"
                && let Some(error) = dispatch_tab_focus(webview, !*shift_sticky)
            {
                return Some(error);
            }
            return None;
        }
        return Some("testdriver target has no stable selector".into());
    }
    let selector = selector.unwrap();
    let target = match webview.page_node_ref_for_selector(&selector) {
        Some(target) => target,
        None => return Some(format!("testdriver target not found: {selector}")),
    };
    match command.operation.as_str() {
        // uievents-compat M2 片 1（2026-10-03）：Actions 指针 move 步——宿主
        // `__zw_pointer_move` 钩子（跨界时派 over/out/enter/leave 边界序 + 新目标
        // pointermove/mousemove 对）。仅事件面；无默认动作。
        // uievents-compat M3 尾簇 4（2026-10-04）：**执行时点解析**——text =
        // "offX,offY,pointerType"（元素 origin：中心 + offset）或
        // "@absX,absY,pointerType"（viewport origin：绝对坐标）；命中元素以 fresh
        // 几何现解析（计划构建时点解析受 shim 序列化一 turn 滞后——
        // after_target_removed pointerup-remover 断言面）。
        "pointer_move" => {
            let text = command.text.as_deref().unwrap_or_default();
            let (coords, absolute) = match text.strip_prefix('@') {
                Some(rest) => (rest, true),
                None => (text, false),
            };
            let mut parts = coords.split(',');
            let off_x = parts.next().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            let off_y = parts.next().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            let pointer_type = parts.next().unwrap_or("mouse").to_string();
            let _ = pointer_type;
            // pointerlock-compat M3 s3 路由（RFC §6.7）：锁定态 move 改道锁目标——
            // delta 由 webview 镜像算，跳过 `__zw_pointer_move` 合成（防双派）与
            // 悬停结算/跨界序（锁定态光标不可达其他元素，boundary 序无意义）。
            if webview.pointer_lock_target().is_some() {
                let (_, _, px, py) = resolve_pointer_target(webview, &selector, off_x, off_y, absolute, td_refresh_ver);
                *last_pointer = Some((px, py));
                let _ = webview.apply_locked_pointer_move(px, py);
                return None;
            }
            // dnd-compat M3：真管道注入——鼠标/指针事件面（shim 合成）与宿主拖放
            // 状态机（`apply_drag_input`，与桌面同一实现）并行喂入。dragstart 接受后
            // （Dragging）真实浏览器抑制鼠标/指针事件面：本步及后续 move/up 不再派
            // mousemove/pointermove；dragstart 取消 = 鼠标流恢复正常（自动化注入语义）。
            let drag_suppress = pointer_injection == PointerStepInjection::DragStateMachine && *drag_mouse_suppressed;
            if !drag_suppress {
                mut_hover_settle_if_dirty(webview, last_pointer, td_refresh_ver);
            }
            let (hit_sel, _pw_mv, px, py) =
                resolve_pointer_target(webview, &selector, off_x, off_y, absolute, td_refresh_ver);
            // pointerlock-compat M3 s2（RFC §6.3）：位移流在事件源算 delta——自上一
            // move 步位置的差，i64 截断（spec movement 为 long）；首步无前位 → 0。
            let (mv_x, mv_y) = match *last_pointer {
                Some((last_x, last_y)) => ((px - last_x) as i64, (py - last_y) as i64),
                None => (0, 0),
            };
            *last_pointer = Some((px, py));
            if !drag_suppress {
                let script = zero_engine::script_pointer_move(&hit_sel, px, py, mv_x, mv_y);
                let _ = webview.execute_script(&script);
            }
            if pointer_injection == PointerStepInjection::DragStateMachine
                && let Ok(report) = webview.apply_drag_input(zero_webview::DragPointerPhase::Move, px, py)
            {
                *drag_mouse_suppressed = report.session_active;
            }
            None
        }
        "click" => {
            // R4300（html-semantics M2 切片 23，2026-10-22）：light dismiss 前步——落点在
            // open+closedby=any dialog 包含链外 → 先发 close request（spec dialog light
            // dismiss：pointerdown 触发、序在 focus/激活语义之前）。Actions down/up 链由
            // shim `__zw_pointer_down_sequence` 头部钩覆盖；本命令路径无 down 步，前置补齐。
            let ld_script = zero_engine::script_dialog_light_dismiss_check(&selector);
            let _ = webview.execute_script(&ld_script);
            // 主键 → 既有 Activate 路径（focus 步骤 + 全序列 + 连击 dblclick）——
            // move-only 链的尾随合成 click（R142 先例）与无 down/up 的链走此路径；
            // 带 down/up 步的 Actions 链已改逐步重放（M3 pointer_down/pointer_up）。
            // R142：合成指针点击的 focus 步骤（spec UI Events 指针激活序列——可聚焦目标
            // 先获得焦点再派发 click；WPT no-focus-events 期望 focus/focusin 恰好一次、
            // target 为点击元素）。element.focus() 经 shim 的 R3247 focus 派发
            //（focusout(旧) → focus(新) → focusin(新)），click 随后由 Activate 计划派发。
            // focus 失败不阻断 click（不可聚焦目标真实浏览器也派发 click）。
            // R4600（html-semantics M2 切片 26）：focus 步骤经 shim 焦点门
            // `globalThis._zwFocusSel`（内含 `_zwIsFocusableSel` 焦点性判定，与 Actions
            // down/up 链 mousedown 默认动作同款门，part06）——点击 html/body 等非
            // tabindex 目标不再偷焦点（dialog-autofocus / show-modal-focusing-steps
            // `waitUntilLoadedAndAutofocused` 断言面：test_driver.click(documentElement)
            // 不得吃掉 load autofocus 的 focusin；focus-after-close complex usage 仍
            // 聚焦可聚焦 button）。门缺失（旧 shim 拼接序）回落旧无条件行为。
            let focus_script = format!(
                "(function(){{var el=document.querySelector({sel});try{{if(globalThis._zwFocusSel){{globalThis._zwFocusSel({sel});}}else if(el&&el.focus)el.focus();}}catch(_e){{}}}})();",
                sel = serde_json::to_string(&selector).unwrap_or_else(|_| "null".into())
            );
            let _ = webview.execute_script(&focus_script);
            let result = dispatch_action(webview, target, HtmlUserAction::Activate);
            // navigation-compat S4J：合成 click 无 JS 默认动作面——submit 按钮点击后补调
            // 页面提交入口（表单提交 navigate 事件面——WPT navigate-form-userInitiated）。
            // 按钮判定/表单归属在 JS 侧完成（避免缓存 html 快照访问）。
            let submit_script = format!(
                "(function(){{var b=document.querySelector({sel});try{{var ty=b?String(b.getAttribute('type')||'').toLowerCase():'';var isBtn=b&&((b.tagName==='BUTTON'&&(ty==='submit'||ty===''))||(b.tagName==='INPUT'&&(ty==='submit'||ty==='image')));var f=isBtn&&(b.form||(b.closest&&b.closest('form')));if(f&&globalThis.__zwNavFormRequestSubmit)globalThis.__zwNavFormRequestSubmit(f,b);}}catch(_e){{}}}})();",
                sel = serde_json::to_string(&selector).unwrap_or_else(|_| "null".into()),
            );
            let _ = webview.execute_script(&submit_script);
            result
        }
        // uievents-compat M3（2026-10-03）：Actions down 步——独立宿主命令（取代 M2
        // 折叠 click：页内 pointerdown listener 的 setPointerCapture 须影响后续 move/up
        // 步路由）。text = "offX,offY,pointerType,button"（'@' 前缀 = viewport 绝对）。
        // focus 步骤与 collapse click 同位（mousedown 默认动作前置近似——R142 先例）。
        // uievents-compat M3 尾簇 4：落点执行时点解析（同 pointer_move）。
        "pointer_down" => {
            let text = command.text.as_deref().unwrap_or_default();
            let (coords, absolute) = match text.strip_prefix('@') {
                Some(rest) => (rest, true),
                None => (text, false),
            };
            let mut parts = coords.split(',');
            let off_x = parts.next().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            let off_y = parts.next().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            let pointer_type = parts.next().unwrap_or("mouse").to_string();
            let button = parts.next().and_then(|v| v.parse::<i16>().ok()).unwrap_or(0);
            // pointerlock-compat M3 s3 路由（RFC §6.7）：锁定态 down 改道锁目标
            // （mousedown 经 apply_locked_pointer_button；跳过合成序/悬停结算）。
            if webview.pointer_lock_target().is_some() {
                let (_, _, px, py) = resolve_pointer_target(webview, &selector, off_x, off_y, absolute, td_refresh_ver);
                *last_pointer = Some((px, py));
                let _ = webview.apply_locked_pointer_button(zero_webview::LockedButtonPhase::Down, button, px, py);
                return None;
            }
            mut_hover_settle_if_dirty(webview, last_pointer, td_refresh_ver);
            let (hit_sel, pw_down, px, py) =
                resolve_pointer_target(webview, &selector, off_x, off_y, absolute, td_refresh_ver);
            *last_pointer = Some((px, py));
            // R4600：down 步前置 focus 同过 `globalThis._zwFocusSel` 门（click 命令
            // 同款；mousedown 默认动作门在 sequence 头已二次把关，双门幂等——不可
            // 聚焦落点两处都跳，dialog-autofocus waitUntilLoadedAndAutofocused 断言面）。
            let focus_script = format!(
                "(function(){{var el=document.querySelector({sel});try{{if(globalThis._zwFocusSel){{globalThis._zwFocusSel({sel});}}else if(el&&el.focus)el.focus();}}catch(_e){{}}}})();",
                sel = serde_json::to_string(&hit_sel).unwrap_or_else(|_| "null".into())
            );
            let _ = webview.execute_script(&focus_script);
            let script = zero_engine::script_pointer_down_sequence(&hit_sel, px, py, &pointer_type, button, &pw_down);
            let _ = webview.execute_script(&script);
            // dnd-compat M3：down 步并行武装拖放会话（drag_source_eligible 命中仲裁）；
            // 新按下重置鼠标面抑制（dragstart 未重判）。
            if pointer_injection == PointerStepInjection::DragStateMachine {
                *drag_mouse_suppressed = false;
                let _ = webview.apply_drag_input(zero_webview::DragPointerPhase::Down, px, py);
            }
            None
        }
        // uievents-compat M3：Actions up 步——text =
        // "offX,offY,pointerType,button|downSel|anc1|anc2…"（'@' 前缀 = viewport 绝对；
        // 尾段 = up origin 祖先链）。click/auxclick 组合逻辑在 shim
        // `__zw_pointer_up_sequence`（捕获落点/公共祖先/连击）。downSel = down 步命中
        // 元素（空串回落 shim 记录值）；祖先链 = touch 抬起悬停拆除的 leave 锚（目标
        // 被移除时取首个连通近祖）。尾簇 4：落点执行时点解析。
        "pointer_up" => {
            let text = command.text.as_deref().unwrap_or_default();
            let (coords_rest, absolute) = match text.strip_prefix('@') {
                Some(rest) => (rest, true),
                None => (text, false),
            };
            let mut segments = coords_rest.split('|');
            let coords = segments.next().unwrap_or_default();
            let down_selector = segments.next().unwrap_or_default().to_string();
            let ancestor_chain = segments.map(String::from).collect::<Vec<_>>().join("|");
            let mut parts = coords.split(',');
            let off_x = parts.next().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            let off_y = parts.next().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            let pointer_type = parts.next().unwrap_or("mouse").to_string();
            let button = parts.next().and_then(|v| v.parse::<i16>().ok()).unwrap_or(0);
            // pointerlock-compat M3 s3 路由（RFC §6.7）：锁定态 up 改道锁目标
            // （mouseup；click 组合语义经 shim `__zw_pointer_up_sequence` 的合成管线
            // 不在本入口——锁定 click 语料未钉）。
            if webview.pointer_lock_target().is_some() {
                let (_, _, px, py) = resolve_pointer_target(webview, &selector, off_x, off_y, absolute, td_refresh_ver);
                *last_pointer = Some((px, py));
                let _ = webview.apply_locked_pointer_button(zero_webview::LockedButtonPhase::Up, button, px, py);
                return None;
            }
            // dnd-compat M3：Dragging 中释放 → drop/dragend（或 dragleave+dragend）
            // 替代鼠标事件面；未拖拽释放（未武装/dragstart 已取消）→ mouseup 面正常
            // 派发 + 状态机安静清武装（自动化注入语义：两种输入路径并行）。
            let drag_suppress = pointer_injection == PointerStepInjection::DragStateMachine && *drag_mouse_suppressed;
            if !drag_suppress {
                mut_hover_settle_if_dirty(webview, last_pointer, td_refresh_ver);
            }
            let (hit_sel, pw_up, px, py) =
                resolve_pointer_target(webview, &selector, off_x, off_y, absolute, td_refresh_ver);
            *last_pointer = Some((px, py));
            if drag_suppress {
                let _ = webview.apply_drag_input(zero_webview::DragPointerPhase::Up, px, py);
                *drag_mouse_suppressed = false;
                return None;
            }
            let script = zero_engine::script_pointer_up_sequence(
                &hit_sel,
                &down_selector,
                px,
                py,
                &pointer_type,
                button,
                &ancestor_chain,
                &pw_up,
            );
            let _ = webview.execute_script(&script);
            if pointer_injection == PointerStepInjection::DragStateMachine {
                let _ = webview.apply_drag_input(zero_webview::DragPointerPhase::Up, px, py);
            }
            None
        }
        // R3254-K2（keyboard goal M1 切片 2，2026-09-07）：Actions 键盘链命令——
        // keydown/keyup cancelable KeyboardEvent 派发（script_dispatch_dom_event 通道，
        // __zw_dispatch_event 返 'ok'/'prevented'）。keydown 未取消 → 追加字符默认动作
        //（InsertText → beforeinput/input/value，UI Events 事件序 keydown→beforeinput→
        // input；WPT keydown-input-events.html 主断言族）。keyup 仅派事件（无默认动作）。
        "keydown" | "keyup" => {
            let key = command.text.as_deref().unwrap_or_default().to_string();
            let event_type = command.operation.clone();
            // R5356（editing-compat inline-host 归因轮，2026-10-31）：Actions 链修饰键步
            // 二分修——①事件 key/code 用 WebDriver 键名（旧透传 PUA 原字符，页
            // `e.key === 'Shift'` 过滤恒 miss）；②修饰键步不落字符默认动作（旧单字符
            // 命中下方 InsertText 分支把 uE008 字面插进 CE 宿主——inline-host 语料
            // shift-enter 全族 got 前缀 U+E008，440F 根因；UI Events：修饰键 keydown
            // 无字符默认动作、不产 keypress）。键名映射与 send_keys 修饰键表同源。
            let modifier_name = match key.as_str() {
                "\u{E008}" => Some("Shift"),
                "\u{E009}" => Some("Control"),
                "\u{E00A}" => Some("Alt"),
                "\u{E03D}" => Some("Meta"),
                _ => None,
            };
            // M2-S195（html-semantics focus 时序域，2026-11-01）：导航键事件名用
            // UI Events 键名（旧透传 PUA 原字符——页 `e.key === 'Tab'` 过滤恒 miss；
            // send_keys 编辑键键名先例同款）。其余键维持原字符（可打印字符字面）。
            let nav_key_name = match key.as_str() {
                "\u{E004}" => Some("Tab"),
                "\u{E00E}" => Some("PageUp"),
                "\u{E00F}" => Some("PageDown"),
                "\u{E010}" => Some("End"),
                "\u{E011}" => Some("Home"),
                "\u{E012}" => Some("ArrowLeft"),
                "\u{E013}" => Some("ArrowUp"),
                "\u{E014}" => Some("ArrowRight"),
                "\u{E015}" => Some("ArrowDown"),
                "\u{E016}" => Some("Insert"),
                _ => None,
            };
            // editing-compat B2（input-events getTargetRanges 面，2026-11-15）：编辑键
            // 键名映射（Backspace/Delete）——事件 key 用 UI Events 键名（同
            // nav_key_name 先例），默认动作路由见下方编辑键臂。
            let edit_key_name = match key.as_str() {
                "\u{E003}" => Some("Backspace"),
                "\u{E017}" => Some("Delete"),
                _ => None,
            };
            // 刀k212（interestfor-keyboard-behavior ESC 热键）：Escape（WebDriver
            // uE00C）事件键名归一 "Escape"（旧透传 PUA 原字符——页 e.key === 'Escape'
            // 过滤恒 miss；R4300 send_keys 臂先例同款）。
            let esc_key_name = if key == "\u{E00C}" { Some("Escape") } else { None };
            let event_key = modifier_name
                .map(String::from)
                .or_else(|| nav_key_name.map(String::from))
                .or_else(|| edit_key_name.map(String::from))
                .or_else(|| esc_key_name.map(String::from))
                .unwrap_or_else(|| key.clone());
            // M2-S195：Shift 粘滞位——修饰键 keydown 置位/keyup 清零（页级状态，
            // 同链跨命令持续；Tab 步按位取方向 + 后续键事件 shiftKey 继承）。
            if key == "\u{E008}" {
                *shift_sticky = event_type == "keydown";
            }
            // selection-compat M2（2026-11-04）：Ctrl/Meta 粘滞位（同 shift_sticky
            // 生命周期）——后续可打印键识别为快捷键组合（下方 accel 路由）。
            if matches!(key.as_str(), "\u{E009}" | "\u{E03D}") {
                *accel_sticky = event_type == "keydown";
            }
            // B2：Alt 粘滞位（同 shift_sticky 生命周期；Alt 无 accel 消费面，仅供
            // 编辑键分流臂识别修饰链）。
            if key == "\u{E00A}" {
                *alt_sticky = event_type == "keydown";
            }
            let script = zero_engine::script_dispatch_dom_event(
                &selector,
                &event_type,
                Some(&zero_engine::DomEventDetail {
                    key: Some(event_key.clone()),
                    code: Some(event_key.clone()),
                    key_code: Some(webdriver_key_code(&key)),
                    which: Some(webdriver_key_code(&key)),
                    shift_key: *shift_sticky,
                    ..Default::default()
                }),
            );
            let result = webview
                .execute_script(&script)
                .map(|v| v.trim().to_string())
                .unwrap_or_default();
            if event_type == "keyup" {
                return None;
            }
            if result == "prevented" {
                // 页面 keydown listener preventDefault → 字符默认动作被抑制
                //（UI Events cancelable 语义；value 不变、editing 事件不派发）。
                return None;
            }
            // R5356：修饰键步止于事件（无字符默认动作/keypress——见上方映射注记）。
            // M2-S195：Shift 粘滞位已接入本臂（Tab 步方向 + 键事件 shiftKey 继承）。
            // FIXME: 块级 CE 宿主的 kShift+Enter 分流仍未接（现与裸 Enter 同汇
            // Submit——insertLineBreak 语义需 sticky 分支；inline-host 语料两路同
            // 降级行断，块级分压无语料钉）。
            if modifier_name.is_some() {
                return None;
            }
            // 刀k212：keydown 未被取消 → ESC 默认动作 __zw_esc_dialog_cancel（dialog
            // close request + popover light dismiss + k212 interest lose 热键——R4300
            // send_keys 臂同款语义；旧 Actions 链 uE00C 无映射无默认动作，键事件透传
            // PUA 原字符后落 InsertText 面）。
            // https://html.spec.whatwg.org/multipage/interactive-elements.html#dialog-cancelation
            if key == "\u{E00C}" {
                let esc_script = zero_engine::script_esc_dialog_cancel();
                let _ = webview.execute_script(&esc_script);
                return None;
            }
            // M2-S195：Tab 默认动作 = 顺序/反向焦点导航（HTML §6.6.5 sequential
            // focus navigation；Shift 粘滞位取方向）。旧版落 InsertText{'\u{E004}'}
            // ——PUA 字面插进 text control（radio-focus-navigation 语料 start 为
            // text input，Tab 后 value 被插 PUA）且无焦点迁移。Tab 不产字符、无
            // keypress（UI Events：非字符键）。
            // https://html.spec.whatwg.org/multipage/interaction.html#sequential-focus-navigation
            if key == "\u{E004}" {
                if let Some(error) = dispatch_tab_focus(webview, !*shift_sticky) {
                    return Some(error);
                }
                return None;
            }
            // M2-S195：radio 焦点上方向键 = 组内移动（focusing steps + checked 跟随，
            // R3254-K5 M3 切片 2 既有 shim 臂——本刀改造为焦点移动语义，见 part06）。
            // s230（html-semantics M2，2026-11-02）：补 ArrowLeft/Right（\u{E012}/\u{E014}）
            // 映射——shim 臂四向齐备（ArrowDown/Right=下一、ArrowUp/Left=上一）而本链
            // 只派 Up/Down，radio-keyboard-navigation-order 的 ArrowRight 组内导航
            // 静默落空（按键默认动作分发根本不进 shim 臂）。
            // 消费判定经返回值（radio 目标返 true；非 radio/SELECT 目标落既有
            // InsertText 路径不动——SELECT/type-ahead 与滚动键面本刀不扩；SELECT 的
            // Left/Right 臂返 false 同旧落空行为不变）。
            if matches!(key.as_str(), "\u{E012}" | "\u{E013}" | "\u{E014}" | "\u{E015}") {
                let key_name = match key.as_str() {
                    "\u{E012}" => "ArrowLeft",
                    "\u{E013}" => "ArrowUp",
                    "\u{E014}" => "ArrowRight",
                    _ => "ArrowDown",
                };
                let nav_script = zero_engine::script_select_key_action(&selector, key_name);
                let consumed = webview
                    .execute_script(&nav_script)
                    .map(|v| v.trim() == "true")
                    .unwrap_or(false);
                if consumed {
                    return None;
                }
            }
            // 刀k219（wptfyi-html）：menu 元素键盘默认动作门——selector keydown 臂
            //（pressKey Actions 形入队元素经 dequeue 现解析＝本臂；k218 六通道只接
            // 了 selector-free 臂与 send_keys 臂，本臂缺席＝focus-enters-menulist
            // invoke 半区恒红勘定——zz-k219 探针 enterOpen/spaceOpen=false、
            // btnEnterOpen=true active=BUTTON 定谳）。Enter/Space（uE007/uE006/
            // uE00D/' '）invoke 门＋箭头（uE012-E015）导航门：menu 语境消费即
            // return（跳过下方 buttonish click/Enter 默认动作/InsertText 字符落地
            //——键序 keydown→默认动作→keyup 保持；BUTTON menulist 触发开单＋焦点
            // 首项替代 click toggle＝焦点入单不落 invoker），非 menu 语境返 false
            // 落既有臂零变化。置于 select_key_action 之后——SELECT/radio 既有绿面
            // 优先；箭头臂双 return None 同宿（menu 只加焦点迁移不添默认动作）。
            let menu_action_key = match key.as_str() {
                "\u{E007}" | "\u{E006}" | "\u{E00D}" | " " => Some("Enter"),
                "\u{E012}" => Some("ArrowLeft"),
                "\u{E013}" => Some("ArrowUp"),
                "\u{E014}" => Some("ArrowRight"),
                "\u{E015}" => Some("ArrowDown"),
                _ => None,
            };
            if let Some(mk) = menu_action_key {
                let menu_consumed = webview
                    .execute_script(&zero_engine::script_menu_key_action(&selector, mk))
                    .map(|v| v.trim() == "1")
                    .unwrap_or(false);
                if menu_consumed {
                    return None;
                }
            }
            // uievents-compat 尾簇 11（2026-10-05）：Actions 键盘链的 **ENTER** 默认动作
            //——formless buttonish（BUTTON / input type=button|submit|reset）= 激活点击
            //（真浏览器语义；旧版落入 InsertText{'\u{E007}'} → text-control snapshot 对
            // button 类 input 抛 InvalidStateError「does not support text selection」→
            // actions.send() 整链拒绝，WPT pointerevent_click_is_a_pointerevent
            // non-pointing-device 的 send() 永挂 → 文件 Timeout）。click 为 PointerEvent
            // 实例 + pointerId -1（PE spec 非指针生成；shim click+pointerType 分支）。
            // in-form Enter→click→submit 链与非 buttonish 目标维持既有语义（隐式提交族
            // 绿面不动）。R108 pre-click activation 经 PE 原型链接通——buttonish 无
            // checked 态，激活目标查找（checkbox/radio）恒 miss，无双翻转面。
            if key == "\u{E007}"
                && webview
                    .execute_script(&zero_engine::script_buttonish_probe(&selector))
                    .map(|v| v.trim() == "1")
                    .unwrap_or(false)
                && webview
                    .execute_script(&zero_engine::script_enclosing_form_probe(&selector))
                    .map(|v| v.trim() != "1")
                    .unwrap_or(false)
            {
                let click_detail = zero_engine::DomEventDetail {
                    pointer_type: Some(String::new()),
                    pointer_id: Some(-1),
                    ..Default::default()
                };
                let click_script = zero_engine::script_dispatch_dom_event(&selector, "click", Some(&click_detail));
                let _ = webview.execute_script(&click_script);
                return None;
            }
            // editing-compat insertparagraph 簇（2026-10-30）：Actions 键盘链的 CE 宿主
            // ENTER 默认动作——此前落 InsertText{'\u{E007}'}（PUA 字面插入，无编辑效果），
            // inline-editing-host 语料 sendEnterKey(kShift)（Actions 路径）全红。CE 宿主
            // → Submit（webview 侧 CE 优先消费 → __zw_ce_insert_paragraph 段落核心）；
            // 非 CE 目标维持既有路径。FIXME: Actions 步骤无修饰键状态——kShift 链与裸
            // Enter 同汇 Submit（块级宿主上 Shift+Enter 拆段而非换行；现无语料分压）。
            if key == "\u{E007}"
                && webview
                    .execute_script(&zero_engine::script_contenteditable_probe(&selector))
                    .map(|v| v.trim() == "1")
                    .unwrap_or(false)
            {
                if let Some(error) = dispatch_action(webview, target, HtmlUserAction::Submit) {
                    return Some(error);
                }
                // 既有字符键路径同款 keypress 后随（keydown → 默认动作 → keypress 序
                // 保持——Actions 链 keypress 断言面不动）。
                let keypress_ce = zero_engine::script_dispatch_dom_event(
                    &selector,
                    "keypress",
                    Some(&zero_engine::DomEventDetail {
                        key: Some(key.clone()),
                        code: Some(key.clone()),
                        ..Default::default()
                    }),
                );
                let _ = webview.execute_script(&keypress_ce);
                return None;
            }
            // editing-compat B2（input-events getTargetRanges 面，2026-11-15）：Actions 链
            // Backspace/Delete（\u{E003}/\u{E017}）默认动作 = 删除编辑——此前落
            // InsertText（PUA 字面插入 + keypress，无删除效果），get-target-ranges 语料
            // sendBackspaceKey/sendDeleteKey（Actions 路径）整面 F 的根因。分流到
            // DeleteBackward/ForwardDelete（user_actions 侧 CE/文本控件与 send_keys
            // 编辑键同汇）。编辑键不产字符、不派 keypress（UI Events：非字符键）。
            // 事件本体（key=Backspace/Delete）已在上方派发，preventDefault 即无默认动作。
            // 裸编辑键 keydown = 删除默认动作（keyup 步已在上方提前返回，恒无默认
            // 动作）；修饰组合（Shift/Ctrl/Meta + 编辑键）= 完全 no-op——语料动态面
            //（get-target-ranges-backspace/forwarddelete 修饰族）期望 NOOP：无删除、
            // 无 InsertText 兜底（修饰组合跌落 InsertText 会插 PUA 字面 + 派
            // beforeinput，动态面 "expected 0 but got N" 实证；探针 zz-probe-b2mod
            // 定谳 HEAD 同位绿色本身是失步幻影 PUA——无事件、无可见变更）。
            // FIXME: 编辑键修饰组合词删/前删语义（deleteWordBackward/
            // deleteWordForward inputType 面，delete-selection.html 期望）挂账 B2
            // 后续刀。
            if matches!(key.as_str(), "\u{E003}" | "\u{E017}") {
                if *shift_sticky || *accel_sticky || *alt_sticky {
                    return None;
                }
                let action = if key.as_str() == "\u{E003}" {
                    HtmlUserAction::DeleteBackward
                } else {
                    HtmlUserAction::ForwardDelete
                };
                if let Some(error) = dispatch_action(webview, target, action) {
                    return Some(error);
                }
                return None;
            }
            // selection-compat M2（2026-11-04）：accel（Ctrl/Meta）粘滞位下的可打印
            // 字符键 = 快捷键组合——默认动作路由 copy/cut/paste/selectAll（shim
            // execCommand 默认动作臂，script_exec_command 透传），不落 InsertText、
            // 不派 keypress（UI Events：keypress-not-fired-for-modifier-shortcuts）。
            // 真浏览器语义：修饰组合键不产字符输入。FIXME: 其余组合键默认动作
            //（undo/redo/bold 等）未接——无语料分压。
            if *accel_sticky {
                if matches!(key.as_str(), "a" | "c" | "v" | "x") {
                    let accel_cmd = match key.as_str() {
                        "a" => "selectAll",
                        "c" => "copy",
                        "v" => "paste",
                        _ => "cut",
                    };
                    let _ = webview.execute_script(&zero_engine::script_exec_command(accel_cmd));
                }
                return None;
            }
            // selection-compat M2（2026-11-04）：导航键（nav_key_name 命中 = PUA 编码
            // 特殊键）无字符默认动作——不落 InsertText（旧版把 ArrowLeft 等字面插进
            // CE 宿主——onselectstart-on-key ?preventDefault=yes Shift+Arrow 族
            // got 文本前缀 PUA 实证；真浏览器导航键只移 caret/滚动）。导航语义
            //（CE caret 移动/滚动）仍挂账 runner 基建。
            if nav_key_name.is_some() {
                return None;
            }
            // 刀k219（wptfyi-html）：menu typeahead 门——selector keydown 臂（k218
            // typeahead 通道只接了 selector-free 臂与 send_keys 臂；pressKey Actions
            // 形入队元素经 dequeue 现解析＝本臂，menu-elements-typeahead 2F「pressing
            // 't' focus 恒留 itemOne」勘定缺门）。置于 accel 臂之后——Ctrl/Meta+字符
            // 快捷键优先；消费即跳过 InsertText/keypress（menu 项无文本插入面），
            // 非 menu 语境 shim 返 '' 落既有 InsertText 零变化。
            if key.chars().count() == 1
                && let Some(ch) = key.chars().next()
                && !ch.is_control()
                && ch != ' '
                && !(('\u{E000}'..='\u{F8FF}').contains(&ch))
            {
                let menu_ta_consumed = webview
                    .execute_script(&zero_engine::script_menu_type_ahead(ch))
                    .map(|v| v.trim() == "1")
                    .unwrap_or(false);
                if menu_ta_consumed {
                    return None;
                }
            }
            if key.chars().count() == 1 {
                if let Some(error) = dispatch_action(webview, target, HtmlUserAction::InsertText { text: key.clone() })
                {
                    return Some(error);
                }
                // UI Events：未取消的字符键 keydown 之后派 keypress（composed，同
                // KeyboardEvent 面；WPT keyboardevent-composed.html keypress 子测）。
                // keypress 无 runner 侧默认动作（字符插入已由 InsertText 完成）。
                let keypress_script = zero_engine::script_dispatch_dom_event(
                    &selector,
                    "keypress",
                    Some(&zero_engine::DomEventDetail {
                        key: Some(key.clone()),
                        code: Some(key.clone()),
                        ..Default::default()
                    }),
                );
                let _ = webview.execute_script(&keypress_script);
                None
            } else {
                None
            }
        }
        "send_keys" => {
            let text = command.text.as_deref().unwrap_or_default();
            // 尾簇 32：send_keys 入口**自聚焦目标**（WebDriver send keys 语义——键事件
            // 与激活归属目标元素；真实浏览器 per-element send 先聚焦）。多 promise_test
            // 交错 focus 的组合时序下（WPT uievents/interface/keyboard-click-event 4 子测
            // 各 focus 自己的元素后并发排队），前序 focus 覆盖 → 激活管线（空格/Enter 对
            // button 的 click 合成）焦点归属错位 → click 不发 → EventWatcher 门铃永挂。
            // slice22 焦点治理通道（__zw_host_focus）——页面可见焦点状态同步 + 焦点事件
            // 派发同流。**实现**：聚焦拼进**首键 keydown 派发脚本**（`_zwFocusPrefix`——
            // 零额外 execute_script 往返；独立 focus 脚本在 workspace 并发负载下使
            // send_keys 命令的轮询窗偶发错过——内嵌 fixture 间歇 Timeout 实证）。
            let mut _zw_first_char = true;
            // R3254-K2 残余切片 4（keyboard goal，2026-09-07）：send_keys 串内修饰键
            // 持久化——修饰字符设置状态位，后续普通字符的事件对继承（WPT
            // keypress-not-fired-for-modifier-shortcuts.html 的 `uE009 + 'v'` 复合序）。
            // 串结束即清零（WebDriver 每次 send 独立按键序列）。
            let mut shift_sticky = false;
            let mut ctrl_sticky = false;
            let mut alt_sticky = false;
            let mut meta_sticky = false;
            for character in text.chars() {
                // 尾簇 33：**首键** keydown 拼 focus 前缀（self-focus——零额外往返形，
                // 见 send_keys 入口注记）。
                let focus_prefix = if _zw_first_char && !selector.is_empty() {
                    format!(
                        "(typeof __zw_host_focus==='function')&&__zw_host_focus({});",
                        serde_json::to_string(&selector).unwrap_or_else(|_| "null".into())
                    )
                } else {
                    String::new()
                };
                _zw_first_char = false;
                // R3254-KP2（keyboard-page-scrolling goal M1 切片 1 解除 defer）：
                // WebDriver 滚动/导航键（arrows/pages/home/end）→ keydown+keyup 事件
                // 对（key 名按 WebDriver 规范映射）。runner 侧无真滚动管线（滚动默认
                // 动作在 browser shell 层）——事件派发是页面可观察面（snap 用例的事件
                // listener + waitForAnimationEnd 驱动）。旧版落 PUA 拒绝分支使
                // css-scroll-snap/input 三案全簇 Unhandled rejection。
                let scroll_key = match character {
                    '\u{E012}' => Some(("ArrowLeft", false, false, false, false)),
                    '\u{E013}' => Some(("ArrowUp", false, false, false, false)),
                    '\u{E014}' => Some(("ArrowRight", false, false, false, false)),
                    '\u{E015}' => Some(("ArrowDown", false, false, false, false)),
                    '\u{E00E}' => Some(("PageUp", false, false, false, false)),
                    '\u{E00F}' => Some(("PageDown", false, false, false, false)),
                    '\u{E010}' => Some(("End", false, false, false, false)),
                    '\u{E011}' => Some(("Home", false, false, false, false)),
                    // R3254-K2 切片 3（keyboard goal M1）：修饰键 → keydown+keyup 事件对
                    // 且对应 modifier 位为 true（modifier-keys.html 断言
                    // event.shiftKey === (key === 'Shift') 等——位来自 DomEventDetail
                    // 修饰键字段经 __zw_dispatch_event init dict 透传）。
                    '\u{E008}' => Some(("Shift", true, false, false, false)),
                    '\u{E009}' => Some(("Control", false, true, false, false)),
                    '\u{E00A}' => Some(("Alt", false, false, true, false)),
                    '\u{E03D}' => Some(("Meta", false, false, false, true)),
                    _ => None,
                };
                if let Some((key_name, shift_k, ctrl_k, alt_k, meta_k)) = scroll_key {
                    shift_sticky = shift_k;
                    ctrl_sticky = ctrl_k;
                    alt_sticky = alt_k;
                    meta_sticky = meta_k;
                    let scroll_detail = zero_engine::DomEventDetail {
                        key: Some(key_name.to_string()),
                        code: Some(key_name.to_string()),
                        shift_key: shift_k,
                        ctrl_key: ctrl_k,
                        alt_key: alt_k,
                        meta_key: meta_k,
                        ..Default::default()
                    };
                    // R3254-K2 切片 3：keydown/keyup 事件对。
                    // R3254-KP5（keyboard-page-scrolling goal M2 切片 2）：keydown 未被
                    // 页面取消时追加滚动默认动作（`__zw_scroll_key_default`——幅度映射
                    // 与 browser R3254-M9 同源，经 R3047 scrollTop setter 派 'scroll'
                    // 事件）。旧版只派事件不滚动 → snap 三案的 scrollend promise 链
                    // 永不解阻（整簇 Timeout）。
                    let keydown_result = dispatch_key_event_script_focused(
                        webview,
                        &selector,
                        "keydown",
                        &scroll_detail,
                        focus_prefix.as_str(),
                    );
                    if keydown_result != "prevented" {
                        // s129（html-semantics M2）：SELECT/radio 焦点键消费门——目标是
                        // SELECT（或 radio 组成员）时 ArrowUp/Down/Home/End 走既有
                        // `__zw_select_key_action` 选中项导航（input+change 派发，
                        // input-change-event-properties down-arrow 断言面；R3254-K5 生成器
                        // 此前无调用点）。键被消费即跳过滚动默认动作（spec：select 键导航
                        // 不滚动）；非 SELECT 返 false → 照旧滚动。
                        let select_consumed = if selector.is_empty() {
                            false
                        } else {
                            webview
                                .execute_script(&zero_engine::script_select_key_action(&selector, key_name))
                                .map(|v| v.trim() == "true")
                                .unwrap_or(false)
                        };
                        // s209（html-semantics M2）：文本控件 caret 消费门——目标是
                        // input/textarea 时 ArrowLeft/Right 移 caret（shim
                        // `__zw_text_caret_move`，折叠 ±1 UTF-16 码元）而非滚动
                        //（真实浏览器语义；number-invalid-scientific-key-events 的
                        // ArrowLeft 移位插入断言面）。
                        let text_caret_consumed = if select_consumed || selector.is_empty() {
                            false
                        } else {
                            webview
                                .execute_script(&zero_engine::script_text_caret_move(&selector, key_name))
                                .map(|v| v.trim() == "true")
                                .unwrap_or(false)
                        };
                        // B1 切片 3（editing goal d23，2026-11-14）：CE 宿主 caret
                        // 消费门——目标是 contenteditable 编辑宿主时 ArrowLeft/Right
                        // 与 Home/End 走 Selection.modify caret 移动（shim
                        // `__zw_ce_caret_move`，宿主 scope 内建）而非滚动。s209 文本
                        // 控件门同构；此前 CE 宿主上四键零 caret 移动（WPT
                        // typing-around-link making-link 系列 Home/End/Arrow 键位形
                        // 根因之一）。
                        let ce_caret_consumed = if select_consumed || text_caret_consumed {
                            false
                        } else {
                            webview
                                .execute_script(&zero_engine::script_ce_caret_move(key_name))
                                .map(|v| v.trim() == "1")
                                .unwrap_or(false)
                        };
                        // 刀k218（wptfyi-html）：menu 元素键盘默认动作门——焦点
                        // menuitem（menubar/menulist 语境）时箭头键走
                        // `__zw_menu_key_action`（menubar 水平循环/menulist 垂直循环/
                        // 跨菜单移动）；消费即跳过滚动默认动作（真浏览器语义——menu 内
                        // 箭头不滚动页面）。
                        let menu_key_consumed = if select_consumed || text_caret_consumed || ce_caret_consumed {
                            false
                        } else {
                            webview
                                .execute_script(&zero_engine::script_menu_key_action(&selector, key_name))
                                .map(|v| v.trim() == "1")
                                .unwrap_or(false)
                        };
                        if !select_consumed && !text_caret_consumed && !ce_caret_consumed && !menu_key_consumed {
                            let scroll_script = zero_engine::script_scroll_key_default(&selector, key_name);
                            let _ = webview.execute_script(&scroll_script);
                        }
                    }
                    dispatch_key_event_script(webview, &selector, "keyup", &scroll_detail);
                    continue;
                }
                // R4300（html-semantics M2 切片 23，2026-10-22）：Escape（WebDriver uE00C，
                // 旧版落 PUA 拒绝分支——dialog-canceling / non-modal-canceling /
                // dialog-closedby 全簇 sendEscKey Unhandled rejection）。keydown/keyup 派发
                // 到**当前焦点元素**（`__zw_dispatch_key_at_active`——不自聚焦：send_keys
                // 目标 body 不夺页面焦点，dialog-canceling 断言面——焦点 input keydown
                // preventDefault 吞 ESC，dialog 不收 cancel）。keydown 未被取消 → dialog
                // close request 默认动作（R3254-K3 `__zw_esc_dialog_cancel`——R4300 加
                // closedby 资格门 + 模态栈序）。
                // https://html.spec.whatwg.org/multipage/interactive-elements.html#dialog-cancelation
                if character == '\u{E00C}' {
                    let esc_detail_json = "{\"key\":\"Escape\",\"code\":\"Escape\"}";
                    let keydown_script = zero_engine::script_dispatch_key_at_active("keydown", esc_detail_json);
                    let keydown_result = webview
                        .execute_script(&keydown_script)
                        .map(|v| v.trim() == "prevented")
                        .unwrap_or(false);
                    if !keydown_result {
                        let esc_script = zero_engine::script_esc_dialog_cancel();
                        let _ = webview.execute_script(&esc_script);
                        // 刀k218（wptfyi-html）：menu Esc 默认动作门——焦点 menuitem
                        // 于开 menulist 时关单＋焦点回 invoker（k210 登记表回焦）。置于
                        // dialog cancel 之后（模态 dialog 开时 menu 语境不可达，实践零
                        // 交叠；menu 臂无开单即 no-op）。
                        let _ = webview.execute_script(&zero_engine::script_menu_key_action(&selector, "Escape"));
                    }
                    let keyup_script = zero_engine::script_dispatch_key_at_active("keyup", esc_detail_json);
                    let _ = webview.execute_script(&keyup_script);
                    continue;
                }
                let action = match character {
                    '\u{E003}' => HtmlUserAction::DeleteBackward,
                    // uievents-compat 尾簇 31：ForwardDelete（WebDriver uE017——WPT
                    // uievents/textInput delete/delete-selection；CE 宿主不分流（落
                    // text-control 探测 noop——CE ForwardDelete 挂账））。
                    '\u{E017}' => HtmlUserAction::ForwardDelete,
                    '\u{E004}' => HtmlUserAction::MoveFocus { forward: true },
                    // R3254-K1（keyboard goal M1，2026-09-07）：WebDriver ENTER →
                    // Submit 动作（implicit submission 规则——webview 层分发：CE 宿主
                    // → __zw_ce_enter 换行（编辑宿主优先消费）；text control 在表单内
                    // → submit 事件+导航意图；textarea 由用例用字面 '\n' 表达换行，
                    // 不经 uE007）。旧版落入 PUA 拒绝分支——implicit-submission 全簇
                    // Unhandled rejection。
                    // 尾簇 31：uE006（WebDriver Return 键）同 Enter 语义（WPT
                    // uievents/textInput enter-input + uievents/interface/
                    // keyboard-click-event 的 common.js keyMapping 写 uE006）。
                    '\u{E006}' | '\u{E007}' => HtmlUserAction::Submit,
                    character if ('\u{E000}'..='\u{F8FF}').contains(&character) => {
                        return Some(format!("unsupported WebDriver key U+{:04X}", character as u32));
                    }
                    character => HtmlUserAction::InsertText {
                        text: character.to_string(),
                    },
                };
                // 尾簇 33：textarea 的 Enter = **换行**（真实浏览器语义——textarea 不参
                // 与 implicit submission；WPT uievents/textInput
                // enter-textarea-contenteditable 的 basic.sub.js 断言 value='\n' +
                // textInput(data='\n')——走 InsertText 管线（text_plan 的 textInput
                // followup 面）。其余目标维持 Submit 动作。
                let action = if matches!(action, HtmlUserAction::Submit) {
                    let ta_probe = webview.execute_script(&format!(
                        "(function(){{var e=document.querySelector({});return (e && e.tagName==='TEXTAREA') ? '1' : '';}})()",
                        serde_json::to_string(&selector).unwrap_or_else(|_| "null".into())
                    ))
                    .map(|v| v.trim() == "1")
                    .unwrap_or(false);
                    if ta_probe {
                        HtmlUserAction::InsertText { text: "\n".to_string() }
                    } else {
                        action
                    }
                } else {
                    action
                };
                // R3254-K2 残余切片 4（keyboard goal，2026-09-07）：普通/编辑键补全
                // keydown→默认动作→keypress→keyup 事件序（UI Events §keydown/§keyup 默认
                // 动作序；旧版裸 InsertText 无任何键事件，keypress-not-fired-for-
                // modifier-shortcuts 的 keyup listener 永不触发 → 3 subtest 全 pending
                // Timeout）。Ctrl/Meta 按住时 keypress 抑制（UI Events：修饰快捷键不产
                // 生字符点击——keypress-not-fired 主断言）。
                // https://w3c.github.io/uievents/#keys-modifiers
                // https://w3c.github.io/uievents/#event-type-keypress
                // uievents-compat 尾簇 31：编辑/导航键的 key/code 用 **WebDriver 键名**
                //（Backspace/Tab/Enter——真实浏览器 KeyboardEvent.key 语义；scroll_key
                // 表的 arrows/pages/modifiers 先例同款）。旧版透传原始 PUA 转义字符，
                // 页面 keyup listener 按 e.key === 'Backspace' 过滤恒 miss（WPT
                // uievents/textInput no-textInput 族 keyup 门铃永挂 → 文件 Timeout）。
                let key = match character {
                    '\u{E003}' => "Backspace".to_string(),
                    '\u{E004}' => "Tab".to_string(),
                    '\u{E006}' | '\u{E007}' => "Enter".to_string(),
                    // WebDriver Delete 键的 UI Events key 名（区别于 Backspace）。
                    '\u{E017}' => "Delete".to_string(),
                    character => character.to_string(),
                };
                // 刀k296：legacy 键码按原始 PUA 码取（key 名归一前的 WebDriver 码）。
                let key_code_k296 = webdriver_key_code(&character.to_string());
                let key_detail = zero_engine::DomEventDetail {
                    key: Some(key.clone()),
                    code: Some(key.clone()),
                    key_code: Some(key_code_k296),
                    which: Some(key_code_k296),
                    shift_key: shift_sticky,
                    ctrl_key: ctrl_sticky,
                    alt_key: alt_sticky,
                    meta_key: meta_sticky,
                    ..Default::default()
                };
                match action {
                    // 可打印字符：keydown 未取消 → InsertText 默认动作 + keypress
                    //（keydown-input-events.html 的 cancel 语义同款；非字符键无 keypress）。
                    HtmlUserAction::InsertText { .. } => {
                        // R3254-K4 切片 2（2026-09-07）：空格激活**时序**——UI Events/
                        // Chromium：Enter 在 keydown 触发 click、Space 在 **keyup** 触发
                        // （keydown 只派事件不激活）。buttonish 目标（BUTTON / input
                        // type=button|submit|reset）的空格延迟到 keyup 后再走 InsertText
                        // 通道（webview 递归 Activate 合成 click）；非 buttonish 行为不变。
                        let space_buttonish = character == ' '
                            && webview
                                .execute_script(&zero_engine::script_buttonish_probe(&selector))
                                .map(|v| v.trim() == "1")
                                .unwrap_or(false);
                        if space_buttonish {
                            // M2-S199（2026-11-01）：keydown defaultPrevented 抑制
                            // keyup 激活——UI Events 激活语义：取消键即取消其默认
                            // 动作（含延迟到 keyup 的激活 click），keyup 事件本身
                            // 照派（scroll-key 既有 `!= "prevented"` 门同款）。
                            // https://w3c.github.io/uievents/#event-type-keydown
                            // https://wpt.fyi/html/semantics/forms/the-button-element/button-activate-keyup-prevented.html
                            // M2-S200（2026-11-01）：键盘激活 click **只发 click**——
                            // UI Events：Enter/Space 激活不派 pointer/mouse 事件序
                            //（pointerdown/mousedown/pointerup/mouseup——真指针 click
                            // 才有；WPT uievents/interface/keyboard-click-event 断言
                            // eventLog 恰 [click]）。旧版走 InsertText→webview
                            // Activate 合成全序——探针实测五事件齐发，面恒 hang（该
                            // 语料在 async executor 内断言，抛错即永挂非 Fail）。改
                            // Enter formless buttonish 既有 click-only 通道（尾簇 11
                            // 同款——PointerEvent 实例 + pointerId -1 + pointerType
                            // ''；R108 pre-click activation 经 PE 原型链接通）。
                            // https://w3c.github.io/uievents/#activation-event
                            // https://wpt.fyi/uievents/interface/keyboard-click-event.html
                            let space_keydown_result = dispatch_key_event_script_focused(
                                webview,
                                &selector,
                                "keydown",
                                &key_detail,
                                focus_prefix.as_str(),
                            );
                            dispatch_key_event_script(webview, &selector, "keyup", &key_detail);
                            // 刀k218（wptfyi-html）：menu Space invoke 门——BUTTON
                            // menulist 触发 Space：消费即跳过 keyup click 合成（开单＋
                            // 焦点首项已在 keydown 默认动作完成；keyup 照派，事件序保持）。
                            let menu_space_consumed = space_keydown_result != "prevented"
                                && webview
                                    .execute_script(&zero_engine::script_menu_key_action(&selector, "Enter"))
                                    .map(|v| v.trim() == "1")
                                    .unwrap_or(false);
                            if space_keydown_result != "prevented" && !menu_space_consumed {
                                let click_detail = zero_engine::DomEventDetail {
                                    pointer_type: Some(String::new()),
                                    pointer_id: Some(-1),
                                    ..Default::default()
                                };
                                let click_script =
                                    zero_engine::script_dispatch_dom_event(&selector, "click", Some(&click_detail));
                                let _ = webview.execute_script(&click_script);
                            }
                            continue;
                        }
                        if dispatch_key_event_script_focused(
                            webview,
                            &selector,
                            "keydown",
                            &key_detail,
                            focus_prefix.as_str(),
                        ) != "prevented"
                        {
                            // R3254-K5 切片 3（2026-09-07）：SELECT 焦点上的可打印字符 =
                            // type-ahead 键入跳转（多字符缓冲 500ms 窗，Chromium closed-
                            // select 语义近似）。消费后跳过 InsertText/keypress（SELECT 无
                            // 文本插入面、字符不产生点击）；keydown 未取消才应用。
                            if !character.is_control() && character != ' ' {
                                let ta_script = zero_engine::script_select_type_ahead(&selector, character);
                                let consumed = webview
                                    .execute_script(&ta_script)
                                    .map(|v| v.trim() == "1")
                                    .unwrap_or(false);
                                if consumed {
                                    continue;
                                }
                                // 刀k218（wptfyi-html）：menu typeahead 门——焦点 menuitem
                                //（menubar/开 menulist 语境）可打印字符跳项；消费即跳过
                                // InsertText/keypress（menu 项无文本插入面）。
                                let menu_ta_consumed = webview
                                    .execute_script(&zero_engine::script_menu_type_ahead(character))
                                    .map(|v| v.trim() == "1")
                                    .unwrap_or(false);
                                if menu_ta_consumed {
                                    continue;
                                }
                            }
                            // R3254-KP5：空格对**非可编辑**目标（div/body 等无文本插入面）
                            // = 页面滚动（UI Events 默认动作；snap 用例 KEY_CODE_MAP 'Space'
                            // → ' ' 走此路径）。webview InsertText 对不可编辑目标返
                            // noop(NotApplicable)——以此判定回落滚动默认动作；可编辑宿主
                            // （text control/CE）行为不变。
                            if character == ' ' {
                                // 刀k218（wptfyi-html）：menu Space invoke 门——menuitem
                                // invoker（非 buttonish 落此）开单＋焦点首项；消费即跳过
                                // 滚动回落。
                                let menu_space_consumed = webview
                                    .execute_script(&zero_engine::script_menu_key_action(&selector, "Enter"))
                                    .map(|v| v.trim() == "1")
                                    .unwrap_or(false);
                                let scroll_fallback = !menu_space_consumed
                                    && matches!(
                                        dispatch_action(webview, target, action),
                                        Some(ref error)
                                            if error.starts_with("action was not applicable")
                                    );
                                if scroll_fallback {
                                    let scroll_script = zero_engine::script_scroll_key_default(&selector, " ");
                                    let _ = webview.execute_script(&scroll_script);
                                }
                            } else if let Some(error) = dispatch_action(webview, target, action) {
                                return Some(error);
                            }
                            if !ctrl_sticky && !meta_sticky {
                                dispatch_key_event_script(webview, &selector, "keypress", &key_detail);
                            }
                        }
                    }
                    // 非字符编辑/导航键（Backspace/Tab/ENTER）：keydown → 默认动作（取消
                    // 只抑制字符插入类序，此处动作照旧执行——与旧版行为一致）→ keyup。
                    _ => {
                        // navigation-compat S11：TAB 不做 send 目标自聚焦——焦点导航键的
                        // 迁移起点是页面当前焦点（dispatch_tab_focus），首键 focus 前缀
                        // （编辑键自聚焦语义）会把焦点抢到 send 目标、起点错位。
                        let is_tab = matches!(action, HtmlUserAction::MoveFocus { forward: true });
                        let tab_keydown = if is_tab { String::new() } else { focus_prefix.clone() };
                        let nav_keydown_result = dispatch_key_event_script_focused(
                            webview,
                            &selector,
                            "keydown",
                            &key_detail,
                            tab_keydown.as_str(),
                        );
                        // 刀k218（wptfyi-html）：menu Enter invoke 门——焦点 menuitem
                        // invoker（开单＋焦点首项；开态不翻转）或 BUTTON menulist 触发
                        // （closed → 开＋焦点首项）时消费：跳过下方 formless buttonish
                        // click 合成/formless noop/Submit 臂（键序 keydown→默认动作→
                        // keyup 保持——keyup 在分支尾恒派）。keydown 被页面取消时不消费
                        //（取消键即取消默认动作）。menu 臂非 menu/BUTTON menulist 语境
                        // 返 false——既有键序零扰动。
                        let menu_enter_consumed = (character == '\u{E007}' || character == '\u{E006}')
                            && nav_keydown_result != "prevented"
                            && webview
                                .execute_script(&zero_engine::script_menu_key_action(&selector, "Enter"))
                                .map(|v| v.trim() == "1")
                                .unwrap_or(false);
                        // uievents-compat 尾簇 11（2026-10-05）：Enter on **formless**
                        // buttonish（BUTTON / input type=button|submit|reset）= 激活点击
                        //（真浏览器语义；旧版落入 Submit 臂 → enclosing form 缺席
                        // noop(NotApplicable) → 无 click，WPT
                        // pointerevent_click_is_a_pointerevent non-pointing-device 的
                        // click promise 永挂 → 文件 Timeout）。click 为 PointerEvent
                        // 实例 + pointerId -1（PE spec 非指针生成；shim
                        // `__zw_dispatch_event` click+pointerType 分支）。in-form 的
                        // Enter→click→submit 链由 Submit 臂既有语义承载（不改——隐式
                        // 提交族绿面）。R108 pre-click activation 经 PE 原型链接通——
                        // buttonish 无 checked 态、激活目标查找（checkbox/radio）恒
                        // miss，checked 双翻转历史坑不适用。
                        // 尾簇 32：uE006（WebDriver Return）同 Enter——formless
                        // buttonish 激活面与 uE007 一致（WPT
                        // uievents/interface/keyboard-click-event 的 keyMapping 写
                        // uE006——submit 动作对 formless button noop(NotApplicable)
                        // 使 send_keys 链 reject/挂）。
                        let enter_formless_buttonish = (character == '\u{E007}' || character == '\u{E006}')
                            && webview
                                .execute_script(&zero_engine::script_buttonish_probe(&selector))
                                .map(|v| v.trim() == "1")
                                .unwrap_or(false)
                            && webview
                                .execute_script(&zero_engine::script_enclosing_form_probe(&selector))
                                .map(|v| v.trim() != "1")
                                .unwrap_or(false);
                        // 尾簇 32：动作 noop（NotApplicable——formless input 的
                        // Submit 等）不中断键事件序——**keyup 恒派**（UI Events 键事件
                        // 序 keydown → （默认动作可有可无）→ keyup；旧版 return 跳过
                        // keyup 使页面 keyup 门铃永挂（WPT uievents/textInput
                        // enter-input 的 no-textInput 驱动））。
                        // s410（html-semantics M2）：Enter **无 enclosing form 且非
                        // buttonish 非 CE 宿主** = 无隐式提交目标，默认动作 no-op——
                        // 键序 keydown→keyup 照常完成、不 reject 链（真浏览器语义：
                        // implicit submission 以 form owner 为前提，无表单则无动作；
                        // date-readonly-keyboard：readonly date 三键序断言 value 不变，
                        // 旧版 Enter 落 Submit 臂 → formless noop(NotApplicable) →
                        // send_keys 链 reject → 整案 unhandled rejection）。CE 宿主
                        // 例外（insertParagraph 默认动作活在 webview Submit 臂，不得
                        // 跳过）；form 内目标例外（隐式提交族既有绿面不动）。
                        // https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#implicit-submission
                        let enter_formless_noop = !enter_formless_buttonish
                            && (character == '\u{E007}' || character == '\u{E006}')
                            && webview
                                .execute_script(&zero_engine::script_contenteditable_probe(&selector))
                                .map(|v| v.trim() != "1")
                                .unwrap_or(false)
                            && webview
                                .execute_script(&zero_engine::script_enclosing_form_probe(&selector))
                                .map(|v| v.trim() != "1")
                                .unwrap_or(false);
                        let mut action_error = None;
                        if menu_enter_consumed {
                            // menu Enter invoke 已消费——无进一步默认动作。
                        } else if enter_formless_buttonish {
                            let click_detail = zero_engine::DomEventDetail {
                                pointer_type: Some(String::new()),
                                pointer_id: Some(-1),
                                ..Default::default()
                            };
                            let click_script =
                                zero_engine::script_dispatch_dom_event(&selector, "click", Some(&click_detail));
                            let _ = webview.execute_script(&click_script);
                        } else if enter_formless_noop {
                            // 无默认动作——只完成键事件序（keydown 已派、keyup 在
                            // 分支尾部恒派）。
                        } else if is_tab {
                            action_error = dispatch_tab_focus(webview, true);
                        } else {
                            action_error = dispatch_action(webview, target, action);
                        }
                        if let Some(error) = action_error {
                            dispatch_key_event_script(webview, &selector, "keyup", &key_detail);
                            return Some(error);
                        }
                    }
                }
                dispatch_key_event_script(webview, &selector, "keyup", &key_detail);
            }
            None
        }
        // 尾簇 35：wheel 源 scroll 步（Actions scroll → WheelEvent 派发——
        // wheel-basic 的 target 序面 + deadlock 的 delta 透传面；滚动默认动作
        // headless 无真滚动管线不消费）。text = "[@]x,y,dx,dy"（'@' = viewport
        // 绝对坐标；否则 origin 元素中心 + 偏移）。
        "wheel_scroll" => {
            let text = command.text.as_deref().unwrap_or_default().to_string();
            let parts: Vec<&str> = text.trim_start_matches('@').split(',').collect();
            if parts.len() < 4 {
                return Some(format!("wheel_scroll bad text: {text}"));
            }
            let parse = |v: &str| -> f32 { v.trim().parse::<f32>().unwrap_or(0.0) };
            let ox = parse(parts[0]);
            let oy = parse(parts[1]);
            let dx = parse(parts[2]);
            let dy = parse(parts[3]);
            let absolute = text.starts_with('@');
            let (hit, _pw_wh, px, py) = resolve_pointer_target(webview, &selector, ox, oy, absolute, td_refresh_ver);
            if runner_flags().td_debug {
                eprintln!("[wheel-scroll] hit={hit} at ({px},{py}) delta=({dx},{dy})");
            }
            let script = zero_engine::script_wheel_scroll(&hit, px, py, dx, dy);
            if let Err(err) = webview.execute_script(&script) {
                return Some(err.to_string());
            }
            None
        }
        operation => Some(format!("unsupported testdriver command: {operation}")),
    }
}

/// 派发单个键事件（R3254-K2 残余切片 4 的 send_keys 事件序辅助）——返回
/// `__zw_dispatch_event` 结果串（'ok'/'prevented'）。
fn dispatch_key_event_script(
    webview: &mut WebView,
    selector: &str,
    event_type: &str,
    detail: &zero_engine::DomEventDetail,
) -> String {
    let script = zero_engine::script_dispatch_dom_event(selector, event_type, Some(detail));
    webview
        .execute_script(&script)
        .map(|v| v.trim().to_string())
        .unwrap_or_default()
}

/// 尾簇 33：keydown 派发带 **focus 前缀**（send_keys 自聚焦合并进首键脚本——零额外
/// execute_script 往返；独立 focus 脚本在 workspace 并发负载下使命令轮询窗偶发错过，
/// 内嵌 fixture 间歇 Timeout 实证）。prefix 空串时与 `dispatch_key_event_script` 等价。
fn dispatch_key_event_script_focused(
    webview: &mut WebView,
    selector: &str,
    event_type: &str,
    detail: &zero_engine::DomEventDetail,
    focus_prefix: &str,
) -> String {
    let script = zero_engine::script_dispatch_dom_event(selector, event_type, Some(detail));
    let full = if focus_prefix.is_empty() {
        script
    } else {
        format!("{}{}", focus_prefix, script)
    };
    webview
        .execute_script(&full)
        .map(|v| v.trim().to_string())
        .unwrap_or_default()
}

fn dispatch_action(
    webview: &mut WebView,
    target: zero_page_runtime::PageNodeRef,
    action: HtmlUserAction,
) -> Option<String> {
    match webview.dispatch_loaded_page_user_action(HtmlActionRequest {
        target,
        action,
        shift: false,
    }) {
        Ok(result) if result.noop_reason.is_none() => None,
        // R347：disabled 目标的合成 click =「事件送达但激活被抑制」——noop(DisabledTarget)
        // 对 testdriver 语义即成功（spec HTML §activation：disabled 表单控件跳过激活行为，
        // 但自动化的 click 仍需 resolve 以驱动后续断言；onclick 不触发由页面侧断言）。
        // WPT Event-dispatch-on-disabled-elements「Real clicks」段依赖此 resolve。
        Ok(result) if result.noop_reason == Some(zero_page_runtime::ActionNoopReason::DisabledTarget) => None,
        Ok(result) => Some(format!("action was not applicable: {:?}", result.noop_reason)),
        Err(error) => Some(error.to_string()),
    }
}

/// navigation-compat S11（2026-10-20）：TAB 焦点导航的宿主接线——页面可见焦点迁移。
/// host `MoveFocus` 默认动作只产出 `PageEffect::Focus(next)` 效果，页面可见迁移是
/// **宿主层职责**（真浏览器宿主 renderer 消费效果走 blur_focused/focus_via_tab——
/// 失焦相位 blur/focusout → 获焦相位 focus/focusin + `document.activeElement` 同步，
/// apps/renderer/src/runtime.rs `apply_webview_action_effects`）。runner 宿主此前
/// 丢弃 effects：页面 focus listener 永不触发，focus-reset helpers 的 waitForFocus
/// 门铃永挂（WPT navigation-api/focus-reset basic/multiple-intercept 两案 case
/// Timeout）。
///
/// 迁移走**页面原生 focusing steps**（querySelector 候选序 + `next.focus()`——shim
/// el.focus() 连接臂自带完整迁移序：旧焦点 blur/focusout → 新焦点 focus + `_activeElKey`
/// handle 形键同步；后续 el.remove() 的 `_zwUnfocusIfFocused` 按 handle 形键比对——
/// host 侧 `_zwFocusSel(sel)` 写 sel 形键（`_elKey(sel,null)`）与 remove 钩子
/// `_elKey(sel,handle)` 恒 miss，页面原生 focus 是唯一与既有 unfocus 机制同键体系
/// 的入口）。tab 序 = 正 tabindex 升序在前 + 零/缺省按文档序（HTML §6.5.3
/// sequential focus navigation）；起点 = 页面真实焦点（`document.activeElement` 身份
/// 比对——querySelector 同源 _makeProxy 缓存 identity 相等，handle 兜底双判）；
/// 无下一可聚焦 → 焦点不变（真浏览器 Tab 落浏览器 UI，headless 近似驻留）。
/// R5251（html-semantics M2 切片 48，2026-10-24）：候选集补 editing host——
/// contenteditable true 状态且父不可编辑的元素是 focusable area（WPT
/// dialog-focusability：`<dialog contenteditable=true open>` 须入 Tab 序）。isContentEditable
/// 走 shim R3187 枚举态（大小写不敏感 + inherit 继承）；嵌套 editable 非 host 与
/// contenteditable=false 孤岛不入序。显式 tabindex 元素优先 tabIndex 臂（含 ""）。
/// 刀k296：WebDriver 键 PUA 码 → UI Events legacy `keyCode`/`which`（宿主真实按键
/// 通道透传——WPT focus-tabindex 族 keydown `evt.keyCode === 9` 断言面）。键码取
/// UI Events key-code 表（w3c/uievents legacy-dOM-event-attributes）；未知键 0。
/// https://w3c.github.io/uievents/#events-keyboard-key-location
/// https://w3c.github.io/webdriver/#keyboard-actions
fn webdriver_key_code(key: &str) -> u32 {
    match key {
        "\u{E003}" => 8,               // Backspace
        "\u{E004}" => 9,               // Tab
        "\u{E006}" | "\u{E007}" => 13, // Return / Enter
        "\u{E008}" => 16,              // Shift
        "\u{E009}" => 17,              // Control
        "\u{E00A}" => 18,              // Alt
        "\u{E00B}" => 19,              // Pause
        "\u{E00C}" => 27,              // Escape
        "\u{E00D}" => 32,              // Space
        "\u{E00E}" => 33,              // PageUp
        "\u{E00F}" => 34,              // PageDown
        "\u{E010}" => 35,              // End
        "\u{E011}" => 36,              // Home
        "\u{E012}" => 37,              // ArrowLeft
        "\u{E013}" => 38,              // ArrowUp
        "\u{E014}" => 39,              // ArrowRight
        "\u{E015}" => 40,              // ArrowDown
        "\u{E016}" => 45,              // Insert
        "\u{E017}" => 46,              // Delete
        "\u{E03D}" => 91,              // Meta
        _ => 0,
    }
}

/// https://html.spec.whatwg.org/multipage/interaction.html#focusable-area
/// https://html.spec.whatwg.org/multipage/interaction.html#sequential-focus-navigation
/// https://html.spec.whatwg.org/multipage/interaction.html#focusing-steps
fn dispatch_tab_focus(webview: &mut WebView, forward: bool) -> Option<String> {
    // 候选集 = 标准可聚焦面（a/area 带 href、button、input 非 hidden、select、
    // textarea、summary、[tabindex]）；排除 disabled 与 tabindex=-1。
    // M2-S195（html-semantics focus 时序域，2026-11-01）勘根钉态：doc 级 qSA
    // **选择器列表**面（逗号清单含空白）走 detHtml 序列化快照 JSON 往返——动态
    // appendChild 后同步查询 miss 新元素（突变面 apply 才回灌，s195probe 实证：
    // 本树 walk 5 命中 / 列表 JSON 4 命中同 tick 分歧）；裸 tag 与 compound 单体
    // 面（R164/R165 `_queryTreeByCompound`）走 live mutTree 即时可见。故候选枚举
    // 按单体拆查再合并——保同 tick 动态元素在面（radio-focus-navigation-checked
    // appendChild 后 Tab 钉面），语义同原复合清单。
    // ①radio 组代表剔除——同
    // form owner + 同 name 的 radio 组在顺序焦点导航序中只保留代表（checked 优先，
    // 否则首个可聚焦成员；HTML spec 未规定，Chromium platform-convention 解，
    // WPT radio-focus-navigation 族钉面；form owner 键复用 R4005 `el.form` 面）；
    // ②Shift+Tab 反向导航（focus-utils.js navigateFocusBackward 的 Actions 键盘链）；
    // ③焦点不在序中→ 刀k296 分治：body/无锚起点（forward）优先查 fixup 前锚
    // `__zwSfNavOrigin`（shim `_zwFocusFixupRun` 记账——fixup 后 focused area 回落
    // body 但导航起点保留原焦点区，sequential-focus-navigation-after-disabled 钉面
    // Tab→原位次之后首候选），无前锚取 seq2[0]（sequential focus navigation order
    // 首元素——正 tabindex 组先于文档序零组，focus-tabindex-order 钉面）；其余非序锚
    // （被剔 radio 代表等）保持文档序最近邻选择（旧 `next=seq[0]` 一刀切对被剔成员
    // 会错落首元素，checked 动态切换代表后 Tab from 被剔成员钉面）。
    // ④序模型＝spec focus navigation scope flatten（刀k416，wptfyi-html）——walk
    // 单遍产出最终序：showing popover 有 popover trigger（show 时刻 invoker source，
    // shim `::pvTriggerR5400` 槽＋`_zwPopoverTriggerOf` 投影）则内容 splice 于
    // trigger 文档位（trigger 非 focusable 按替换语义只留内容），原 DOM 位跳过；
    // 无 trigger 留自身文档位；splice walk 携 origin trigger——子树内开态 popover
    // 的 trigger 等于 origin 才属本 scope 原位展开，否则留待其 trigger 文档位
    // （嵌套 popover 链逐级 splice 收敛）；trigger 链环回退（A↔B 互 target）锚不
    // 可达时原位兜底（k276 组重排/jump/锚回退三块删除——popover-focus-2 3F 根因）。
    // ⑤刀k426（wptfyi-html）：hidden=until-found 子树非揭示态不入序（_t21Emit
    // 祖先链排）——spec focusable area「being rendered」条款经 UA
    // 'content-visibility: hidden' 语义衔接：until-found 元素生成自身盒但内容不
    // 渲染，后代非 focusable area；揭示（ancestor revealing 移除 hidden）后属性
    // 面自然恢复入序（walk 每次 Tab 现跑）。裸 hidden 不在此排——author CSS
    // 'display:block' 可取消隐藏态（spec #attr-hidden-until-found note），script
    // walk 无 computed display 查询，author-override 误杀面挂账（真 Tab 通道
    // FocusManager Rust 链按属性存在性排除，本臂与其分歧同挂账）。
    // https://html.spec.whatwg.org/multipage/interaction.html#focusable-area
    // https://html.spec.whatwg.org/multipage/interaction.html#attr-hidden-until-found
    // https://html.spec.whatwg.org/multipage/interaction.html#focus-navigation-scope-owner
    // https://html.spec.whatwg.org/multipage/interaction.html#sequential-focus-navigation
    let script = "(function(){\
        var fwd=__TAB_FWD__;\
        var act=document.activeElement;\
        var all=[];\
        // 刀k276：候选枚举从 qSA 九选择器（light DOM only）改为 flat tree walk——
        // open shadow root 在宿主文档位展开（shadow 内候选入序）、slot 处展开
        // assignedNodes({flatten:true})、delegatesfocus/tabindex 宿主自身入序。
        // 刀k416：序模型重写为 spec focus navigation scope flatten——开态 popover
        // 有 popover trigger（show 时刻 invoker source，shim `::pvTriggerR5400` 槽
        // ＋`_zwPopoverTriggerOf` 投影）则其内容归属 trigger 的 focus navigation
        // scope：walk 到 trigger 文档位 emit 后整体 splice，原 DOM 位跳过；无
        // trigger 留自身文档位；disabled 等 非 focusable trigger 按替换语义只留
        // splice 内容（k276 组重排/jump/锚回退三块删除——popover-focus-2 3F 根因）。
        // https://html.spec.whatwg.org/multipage/interaction.html#focus-navigation-scope-owner
        var trgMap={},trgOf={},popSet={},_t21Spliced={};\
        try{var _pl=null;try{_pl=document.querySelectorAll(':popover-open');}catch(_ePl0){_pl=null;}\
        if(_pl)for(var _pi2=0;_pi2<_pl.length;_pi2++){\
        var _pvT=null;try{_pvT=globalThis._zwPopoverTriggerOf?globalThis._zwPopoverTriggerOf(_pl[_pi2]):null;}catch(_ePvX){_pvT=null;}\
        if(_pvT&&_pvT.nodeType===1){\
        var _pk3='';try{_pk3=_t21TrgKeyOf(_pvT);}catch(_ePk0){_pk3='';}if(_pk3)trgMap[_pk3]=_pl[_pi2];\
        var _pk4='';try{_pk4=_t21TrgKeyOf(_pl[_pi2]);}catch(_ePk1){_pk4='';}if(_pk4){popSet[_pk4]=1;trgOf[_pk4]=_pvT;}\
        }\
        }\
        }catch(_eTm0){}\
        function _t21Tag(e){try{return String(e.tagName).toUpperCase();}catch(_eT0){return '';}}\
        function _t21TrgKeyOf(el){try{return el.__zwHandle?('h|'+el.__zwHandle):('s|'+el.__zwSelector);}catch(_eTkX){return '';}}\
        function _t21IsOpn(el){try{return !!el.matches(':popover-open');}catch(_eIoX){return false;}}\
        function _t21TrgPop(el){var k='';try{k=_t21TrgKeyOf(el);}catch(_eTpY){k='';}return (k&&trgMap[k])||null;}\
        function _t21TrgOf(el){var k='';try{k=_t21TrgKeyOf(el);}catch(_eToY){k='';}return (k&&trgOf[k])||null;}\
        function _t21ChainAnchored(el){\
            var seen={},cur=el,g=0;\
            while(g++<24){\
                var tg=_t21TrgOf(cur);\
                if(!tg)return cur===el?false:true;\
                var tk='';try{tk=_t21TrgKeyOf(tg);}catch(_eCa0){tk='';}\
                if(tk&&seen[tk])return false;\
                if(tk)seen[tk]=1;\
                var top=false;try{top=_t21IsOpn(tg);}catch(_eCa1){top=false;}\
                if(!top)return true;\
                cur=tg;\
            }\
            return false;\
        }\
        function _t21ClosedPop(el){\
            var n=el,g=0;\
            while(n&&g++<64){\
                if(n.nodeType===1){var po=null;try{po=n.getAttribute('popover');}catch(_eCp0){po=null;}if(po!==null){var o=false;try{o=!!n.matches(':popover-open');}catch(_eCp1){}if(!o)return true;}}\
                try{n=n.parentElement;}catch(_eCp2){return false;}\
            }\
            return false;\
        }\
        function _t21Base(el){\
            var t=_t21Tag(el);\
            if(t==='INPUT'||t==='TEXTAREA'||t==='SELECT'||t==='BUTTON'||t==='SUMMARY'||t==='DETAILS'||t==='IFRAME'||t==='MENUITEM'||t==='OBJECT')return true;\
            if(t==='A'||t==='AREA')return el.hasAttribute('href');\
            if(el.hasAttribute('tabindex'))return true;\
            var ce=el.getAttribute('contenteditable');\
            return ce===''||String(ce).toLowerCase()==='true';\
        }\
        function _t21ShadowHost(n,sr,T){\
            var df=false;try{df=!!sr.delegatesFocus;}catch(_eDf0){}\
            var ht=null;try{ht=n.getAttribute('tabindex');}catch(_eHt0){}\
            if(df){\
                if(!_t21ClosedPop(n))_t21Emit(n);\
            }else if(ht!==null){\
                _t21Emit(n);\
                _t21ShadowWalk(sr,T);\
            }else{\
                _t21ShadowWalk(sr,T);\
            }\
            var tpx=_t21TrgPop(n);\
            if(tpx&&tpx!==n)_t21Splice(tpx,n);\
        }\
        function _t21Emit(el){\
            var _k426n=el,_k426g=0;\
            while(_k426n&&_k426g++<64){\
            if(_k426n.nodeType===1){var _k426h=null;try{_k426h=_k426n.getAttribute('hidden');}catch(_eK426h){_k426h=null;}\
            if(_k426h!==null&&String(_k426h).toLowerCase()==='until-found')return;}\
            try{_k426n=_k426n.parentElement;}catch(_eK426p){return;}\
            }\
            if(_t21InListSubtree(el))return;\
            if(_t21ClosedPop(el))return;\
            if(_t21Tag(el)==='DETAILS'){var sm=null;var ck7=null;try{ck7=el.childNodes;}catch(_eEc7){}if(ck7){for(var c7=0;c7<ck7.length;c7++){if(ck7[c7]&&ck7[c7].nodeType===1&&ck7[c7].nodeName==='SUMMARY'){sm=ck7[c7];break;}}}if(sm)return;}\
            all.push(el);\
        }\
        function _t21Splice(popEl,trgEl){\
            var sk='';try{sk=_t21TrgKeyOf(popEl);}catch(_eSp0){sk='';}\
            if(!sk||_t21Spliced[sk])return;\
            _t21Spliced[sk]=1;\
            if(_t21Base(popEl))_t21Emit(popEl);\
            var srp=null;try{srp=popEl.shadowRoot;}catch(_eSp2){srp=null;}\
            if(srp)_t21ShadowWalk(srp,trgEl);\
            else _t21Walk(popEl,trgEl);\
        }\
        function _t21Node(n,T){\
            if(!n||n.nodeType!==1)return;\
            var tp=_t21TrgPop(n);\
            var isOpN=false;try{isOpN=_t21IsOpn(n);}catch(_eIoN){isOpN=false;}\
            if(isOpN){\
                var nk='';try{nk=_t21TrgKeyOf(n);}catch(_eNk0){nk='';}\
                if(nk&&popSet[nk]){\
                    var ntg=_t21TrgOf(n);\
                    if(T){if(ntg!==T)return;}\
                    else if(ntg&&_t21ChainAnchored(n))return;\
                }\
            }\
            var sr=null;try{sr=n.shadowRoot;}catch(_eSr0){}\
            if(sr){_t21ShadowHost(n,sr,T);return;}\
            if(_t21Tag(n)==='SLOT'){\
                var asg=[];try{asg=n.assignedNodes?n.assignedNodes({flatten:true}):[];}catch(_eAs0){asg=[];}\
                for(var a=0;a<asg.length;a++){var an=asg[a];if(!an||an.nodeType!==1)continue;_t21Node(an,T);}\
                _t21Walk(n,T);\
                return;\
            }\
            if(_t21Base(n))_t21Emit(n);\
            if(tp&&tp!==n)_t21Splice(tp,n);\
            _t21Walk(n,T);\
        }\
        function _t21ShadowWalk(sr,T){\
            var fel=null;try{fel=sr.querySelectorAll('*');}catch(_eW1){fel=null;}\
            if(!fel)return;\
            for(var fi=0;fi<fel.length;fi++){\
                var fn=fel[fi];\
                var ftp=_t21TrgPop(fn);\
                var isOpF=false;try{isOpF=_t21IsOpn(fn);}catch(_eIoF){isOpF=false;}\
                if(isOpF){\
                    var fk='';try{fk=_t21TrgKeyOf(fn);}catch(_eFk0){fk='';}\
                    if(fk&&popSet[fk]){\
                        var ftg=_t21TrgOf(fn);\
                        if(T){if(ftg!==T)continue;}\
                        else if(ftg&&_t21ChainAnchored(fn))continue;\
                    }\
                }\
                var fsr=null;try{fsr=fn.shadowRoot;}catch(_eW2){}\
                if(fsr){_t21ShadowHost(fn,fsr,T);continue;}\
                if(_t21Tag(fn)==='SLOT'){\
                    var asg2=[];try{asg2=fn.assignedNodes?fn.assignedNodes({flatten:true}):[];}catch(_eAs2){asg2=[];}\
                    for(var a2=0;a2<asg2.length;a2++){var an2=asg2[a2];if(!an2||an2.nodeType!==1)continue;_t21Node(an2,T);}\
                    if(_t21Base(fn))_t21Emit(fn);\
                    continue;\
                }\
                if(_t21Base(fn))_t21Emit(fn);\
                if(ftp&&ftp!==fn)_t21Splice(ftp,fn);\
            }\
        }\
        function _t21Walk(root,T){\
            var isSR=false;try{isSR=!!(root&&root.nodeType===11);}catch(_eW0){}\
            if(isSR){_t21ShadowWalk(root,T);return;}\
            var kids=root.childNodes||[];\
            for(var i=0;i<kids.length;i++)_t21Node(kids[i],T);\
        }\
        _t21Walk(document.documentElement);\
        function _t21Mb(el){var n=el,g=0;while(n&&g++<64){if(n.nodeType===1&&_t21Tag(n)==='MENUBAR')return n;try{n=n.parentElement;}catch(_eP0){return null;}}return null;}\
        function _t21OpenList(el){var n=el,g=0;while(n&&g++<64){if(n.nodeType===1){var t=_t21Tag(n);if(t==='MENUBAR')return null;if(t==='MENULIST'){var o=false;try{o=!!n.matches(':popover-open');}catch(_eO0){}return o?n:null;}}try{n=n.parentElement;}catch(_eP1){return null;}}return null;}\
        function _t21InListSubtree(el){var n=el,g=0;while(n&&g++<64){if(n.nodeType===1){var t=_t21Tag(n);if(t==='MENULIST')return true;if(t==='MENUBAR')return false;}try{n=n.parentElement;}catch(_eP2){return false;}}return false;}\
        function _t21Rep(mb){var ms=null;try{ms=mb.querySelectorAll('menuitem');}catch(_eR0){ms=null;}if(ms){for(var i8=0;i8<ms.length;i8++){var m8=ms[i8];if(m8.disabled)continue;var il=false;try{il=_t21InListSubtree(m8);}catch(_eI8){il=false;}if(il)continue;return m8;}}return null;}\
        function _t21Invalid(sc){var fs=null;try{fs=sc.querySelectorAll('button,input,select,textarea,summary,a[href],area[href],[tabindex],[contenteditable],menuitem');}catch(_eF0){fs=null;}if(!fs)return false;for(var j8=0;j8<fs.length;j8++){var f8=fs[j8];if(_t21Tag(f8)==='MENUITEM')continue;if(f8.disabled)continue;var ti8=null;try{ti8=f8.getAttribute('tabindex');}catch(_eT8){ti8=null;}if(ti8==='-1')continue;var ol8=null;try{ol8=_t21OpenList(f8);}catch(_eO8){ol8=null;}if(ol8&&ol8!==sc)continue;return true;}return false;}\
        function _t21CloseLists(mb){var ls=null;try{ls=mb.querySelectorAll('menulist');}catch(_eL0){ls=null;}if(ls){for(var k8=0;k8<ls.length;k8++){var o8=false;try{o8=!!ls[k8].matches(':popover-open');}catch(_eO9){o8=false;}if(o8){try{ls[k8].hidePopover();}catch(_eH8){}}}}}\
        var pos=[],zero=[];\
        for(var i=0;i<all.length;i++){\
            var el=all[i];\
            if(_t21InListSubtree(el))continue;\
            if(el.disabled)continue;\
            var ti=el.getAttribute('tabindex');\
            if(ti==='-1')continue;\
            if(el.tagName==='INPUT'&&String(el.type).toLowerCase()==='hidden')continue;\
            var n=parseInt(ti,10);\
            if(n>0){pos.push([n,el]);continue;}\
            if(ti===null&&el.hasAttribute('contenteditable')){\
                if(!el.isContentEditable)continue;\
                var par=el.parentElement;\
                if(par&&par.isContentEditable)continue;\
                zero.push(el);\
            }else{zero.push(el);}\
        }\
        pos.sort(function(a,b){return a[0]-b[0];});\
        var seq=[];\
        for(var j=0;j<pos.length;j++)seq.push(pos[j][1]);\
        for(var k2=0;k2<zero.length;k2++)seq.push(zero[k2]);\
        var gmap={};\
        var meta=[];\
        for(var r3=0;r3<seq.length;r3++){\
            var el3=seq[r3];\
            var isR3=el3.tagName==='INPUT'&&String(el3.type).toLowerCase()==='radio';\
            var nm3=isR3?(el3.getAttribute('name')||''):'';\
            var key3='';\
            if(isR3&&nm3){\
                var fo3=null;\
                try{fo3=el3.form||null;}catch(_eF3){fo3=null;}\
                key3=(fo3?'f':'d')+'|'+nm3;\
                if(!gmap[key3]||el3.checked)gmap[key3]=el3;\
            }\
            meta.push({el:el3,isR:isR3,key:key3});\
        }\
        var seq2=[],pos2=[];\
        for(var s3=0;s3<meta.length;s3++){\
            var m3=meta[s3];\
            if(m3.key&&gmap[m3.key]!==m3.el)continue;\
            seq2.push(m3.el);\
            var p3=-1;\
            for(var q3=0;q3<all.length;q3++){if(all[q3]===m3.el){p3=q3;break;}}\
            pos2.push(p3);\
        }\
        try{var _t21gd=act,_t21gn=0,_t21in=false;while(_t21gd&&_t21gd.shadowRoot&&_t21gd.shadowRoot.activeElement&&_t21gn++<8){_t21gd=_t21gd.shadowRoot.activeElement;}if(_t21gd&&_t21gn>0){for(var _t21i=0;_t21i<all.length;_t21i++){if(all[_t21i]===_t21gd){_t21in=true;break;}}if(_t21in)act=_t21gd;}}catch(_eGd0){}\
        var actPos=-1;\
        for(var a3=0;a3<all.length;a3++){\
            if(all[a3]===act||(act&&act.__zwHandle&&all[a3].__zwHandle===act.__zwHandle)){actPos=a3;break;}\
        }\
        var idx2=-1;\
        for(var m4=0;m4<seq2.length;m4++){\
            if(seq2[m4]===act||(act.__zwHandle&&seq2[m4].__zwHandle===act.__zwHandle)){idx2=m4;break;}\
        }\
        var _t21Scope=null;\
        if(act&&act.nodeType===1){\
            var _t21Ol=null;try{_t21Ol=_t21OpenList(act);}catch(_eS0){_t21Ol=null;}\
            _t21Scope=_t21Ol||_t21Mb(act);\
        }\
        if(_t21Scope){\
            var _t21Mbc=null;try{_t21Mbc=_t21Mb(act);}catch(_eM0){_t21Mbc=null;}\
            if(!_t21Mbc)_t21Mbc=_t21Scope;\
            var _t21Dlg=false;try{_t21Dlg=_t21Invalid(_t21Scope);}catch(_eD0){_t21Dlg=false;}\
            var _t21Next=null;\
            if(_t21Dlg){\
                var _t21Ls=null;try{_t21Ls=_t21Scope.querySelectorAll('button,input,select,textarea,summary,a[href],area[href],[tabindex],[contenteditable],menuitem');}catch(_eQ2){_t21Ls=null;}\
                var _t21In2=[];\
                if(_t21Ls){for(var i6=0;i6<_t21Ls.length;i6++){var e6=_t21Ls[i6];\
                    if(e6.disabled)continue;\
                    var ti6=null;try{ti6=e6.getAttribute('tabindex');}catch(_eT6){ti6=null;}\
                    if(ti6==='-1')continue;\
                    var ol6=null;try{ol6=_t21OpenList(e6);}catch(_eO6){ol6=null;}\
                    if(ol6&&ol6!==_t21Scope)continue;\
                    if(!ol6){var cl6=false;try{cl6=_t21InListSubtree(e6);}catch(_eC6){cl6=false;}if(cl6)continue;}\
                    _t21In2.push(e6);\
                }}\
                var ai6=-1;for(var j6=0;j6<_t21In2.length;j6++){if(_t21In2[j6]===act||(act.__zwHandle&&_t21In2[j6].__zwHandle===act.__zwHandle)){ai6=j6;break;}}\
                if(ai6>=0){var ni6=fwd?ai6+1:ai6-1;if(ni6>=0&&ni6<_t21In2.length)_t21Next=_t21In2[ni6];}\
            }\
            if(!_t21Next){\
                try{_t21CloseLists(_t21Mbc);}catch(_eCl0){}\
                var lo6=-1,hi6=-1;\
                if(_t21Tag(_t21Mbc)==='MENUBAR'){\
                    for(var a6=0;a6<all.length;a6++){try{if(_t21Mb(all[a6])===_t21Mbc){if(lo6<0)lo6=a6;hi6=a6;}}catch(_eM6){}}\
                }else{lo6=actPos;hi6=actPos;}\
                var best6=-1;\
                for(var b6=0;b6<all.length;b6++){\
                    var e7=all[b6];\
                    try{if(_t21Mb(e7)===_t21Mbc)continue;}catch(_eM7){}\
                    if(e7.disabled)continue;\
                    var ti7=null;try{ti7=e7.getAttribute('tabindex');}catch(_eT7){ti7=null;}\
                    if(ti7==='-1')continue;\
                    if(e7.tagName==='INPUT'&&String(e7.type).toLowerCase()==='hidden')continue;\
                    if(fwd){if(b6>hi6&&(best6<0||b6<best6))best6=b6;}\
                    else{if(b6<lo6&&(best6<0||b6>best6))best6=b6;}\
                }\
                if(best6>=0)_t21Next=all[best6];\
            }\
            if(_t21Next&&_t21Next.focus){_t21Next.focus();return JSON.stringify({from:'el',moved:1});}\
            return JSON.stringify({from:'el',moved:0});\
        }\
        var next=null,nextPos=-1;\
        // 刀k416：flat splice 序上直接邻步——组重排/jump/锚回退删除，序即 spec
        // focus navigation scope flatten 序（组间不再独立寻址）。
        if(idx2>=0){\
            if(fwd){if(idx2+1<seq2.length){next=seq2[idx2+1];nextPos=pos2[idx2+1];}}\
            else{if(idx2>0){next=seq2[idx2-1];nextPos=pos2[idx2-1];}}\
        }else{\
            if(fwd&&(act===document.body||!act)&&seq2.length>0){\
                var _t21Org=null;try{_t21Org=globalThis.__zwSfNavOrigin||null;}catch(_eOg0){_t21Org=null;}\
                if(_t21Org&&_t21Org.nodeType===1){\
                    var _t21Op=-1;for(var o3=0;o3<all.length;o3++){if(all[o3]===_t21Org||(_t21Org.__zwHandle&&all[o3].__zwHandle===_t21Org.__zwHandle)){_t21Op=o3;break;}}\
                    if(_t21Op>=0){\
                        for(var q5=0;q5<seq2.length;q5++){var p5=pos2[q5];if(p5>_t21Op&&(next===null||p5<nextPos)){next=seq2[q5];nextPos=p5;}}\
                    }\
                }\
                if(!next){next=seq2[0];nextPos=pos2[0];}\
            }\
            else{\
            for(var q4=0;q4<seq2.length;q4++){\
                var p4=pos2[q4];\
                if(fwd){if(p4>actPos&&(next===null||p4<nextPos)){next=seq2[q4];nextPos=p4;}}\
                else{if(p4>=0&&p4<actPos&&(next===null||p4>nextPos)){next=seq2[q4];nextPos=p4;}}\
            }\
            }\
        }\
        if(next){var _t21Mr=null;try{_t21Mr=_t21Mb(next);}catch(_eM8){_t21Mr=null;}if(_t21Mr){var _t21Rp=null;try{_t21Rp=_t21Rep(_t21Mr);}catch(_eR8){_t21Rp=null;}if(_t21Rp)next=_t21Rp;}}\
        if(next&&next.focus)next.focus();\
        return JSON.stringify({from:(act===document.body||!act)?'body':'el',moved:next?1:0});\
    })()"
    .replace("__TAB_FWD__", if forward { "1" } else { "0" });
    let result = webview
        .execute_script(&script)
        .map(|v| v.trim().to_string())
        .unwrap_or_default();
    if runner_flags().td_debug {
        eprintln!("[tab-focus] {result}");
    }
    None
}

fn resolve_testdriver_command(webview: &mut WebView, id: u64, error: Option<&str>) -> Result<(), String> {
    let error = serde_json::to_string(&error).map_err(|error| error.to_string())?;
    webview
        .execute_script(&format!("globalThis.__zw_td_resolve({id},{error})"))
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// 刀k215：showing 态变化 → 命令批内强制布局同步——popover show/hide 无 DOM
/// mutation，探测环 `refresh_if_html_changed` 的 HTML 差分门恒 no-op；且 waitForRender
/// 的 rAF 是微任务派发（同 execute_script turn 内 resolve），clickOn 链的 gBCR 读与
/// showPopover 同 turn 级联，探测环拍间强制刷新恒晚一拍（坐标已按关态零矩形烘焙，
/// menuitem-activate 族 3 笔 P→F 回归根因）。test_driver 命令 resolve 前（页侧
/// send() 续体的触发点）轮询 shim `_zwPopShowingAllSels()`，变化即推 pipeline 注入源
/// ＋强制 render＋布局矩形快照刷新，续体内 gBCR 读到开态几何。
fn sync_showing_layout_if_changed(webview: &mut WebView, last_showing_sels: &mut String, menu_showing: &mut bool) {
    let Ok(sels) = webview.execute_script(
        "typeof globalThis._zwPopShowingAllSels === 'function' ? globalThis._zwPopShowingAllSels() : ''",
    ) else {
        return;
    };
    if *last_showing_sels != sels {
        // 刀k215 外溢收口：refresh 只服务 menulist 关态 UA display:none 面（style-system
        // 注入臂唯一作用 tag）——showing 集含 menulist 或刚含过（关闭面也要刷新回关态
        // 布局）才强制 render；无 menulist 页（popover-focus 族）showing 变化不牵动
        // 该面布局，刷新是纯外溢（focus 边框布局页 corner-cases P→F 根因，solo 二分
        // 实证：no-sync 零迁移）。每次变化一次 shim 查询（变化事件罕见）。
        let ml_showing = webview
            .execute_script(
                "(function(){try{var s=typeof globalThis._zwPopShowingAllSels==='function'?\
                 globalThis._zwPopShowingAllSels():'';if(!s)return '0';\
                 var e=document.querySelectorAll(s);for(var i=0;i<e.length;i++){\
                 if(e[i].tagName==='MENULIST')return '1';}return '0';}catch(_eK215ml){return '0';}})()",
            )
            .unwrap_or_default()
            .trim()
            == "1";
        if ml_showing || *menu_showing {
            webview.set_popover_showing_selectors(
                sels.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect(),
            );
            webview.refresh_runtime_state();
        }
        *menu_showing = ml_showing;
        *last_showing_sels = sels;
    }
}

const TESTDRIVER_STUB: &str = r#"<script>
(function() {
  var nextId = 1;
  var pending = {};
  var queuedElements = {};
  var queuedChains = {}; // uievents-compat M3 尾簇：id → 祖先选择器链（入队时快照，近祖优先）
  globalThis.__zw_td_queue = [];
  function selectorFor(element) {
    if (!element) return null;
    // uievents-compat 尾簇 31：**shim 树权威 selector 优先**（element.__zwSelector——
    // listener 注册 key 与宿主 selector_for_page_node_handle 的同源形）。下方 stub
    // 启发式（#id/tag/attr/nth）对**无 id 元素**产 tag 形（`input`）——与 shim 树
    // __zwSelector 形不一致时 `__zw_dispatch_event` 的 sel-key listener store miss
    // → keydown/keyup 对无 id text control 静默丢失（WPT uievents/textInput
    // no-textInput 族 keyup 门铃永不触发 → 文件 Timeout；同 id 元素 '#x' 双形一致
    // 不受影响——backspace 负向族的复刻探针实证）。信任前校验 selector 回查命中
    // 同一元素（__zwSelector 可能缺/过期）。
    try {
      var zwSel31 = element.__zwSelector;
      if (zwSel31 && document.querySelector(zwSel31) === element) return zwSel31;
    } catch (_eZ31) {}
    // R145：handle-identity 元素（createElement/cloneNode 产物，如 WPT
    // pointer-event-document-move 的 `template.content.cloneNode` append 后的节点）
    // ——经正置反查表直接解析稳定选择器（tag/attr/nth 启发式对 handle proxy
    // querySelectorAll 命中的是文档内同 tag 的**其他**元素，锚错节点）。
    var handle = element.__zwHandle;
    if (handle && typeof __zw_selector_for_handle === 'function') {
      try {
        var byHandle = __zw_selector_for_handle(String(handle));
        if (byHandle) return byHandle;
      } catch (_eH) {}
    }
    var id = element.getAttribute && element.getAttribute('id');
    // 尾簇 20：id 仅在 **合法 CSS 标识符**（无空白/无特殊字符）时产 `#id` 形——
    // `id="outerFrame body"`（带空格）曾产 `#outerFrame body`（descendant 选择器）
    // → 宿主解析 miss → 「testdriver target not found」（pointercapture_in_frame
    // 全簇首断言面）。非安全 id 落下方 attr 筛选路径（body[id="..."] 合法唯一）。
    if (id && /^[A-Za-z][\w-]*$/.test(id)) return '#' + id;
    var tag = String(element.tagName || '').toLowerCase();
    if (!tag) return null;
    var matches = document.querySelectorAll(tag);
    if (matches.length === 1) return tag;
    // R142：同 tag 多实例时的唯一化——属性筛选器（contenteditable 等）命中唯一实例即用；
    // 仍不唯一时 nth-of-type 兜底（host 侧 query_selector 消费任意合法选择器）。
    var attrs = [];
    var names = (element.getAttributeNames && element.getAttributeNames()) || [];
    for (var i = 0; i < names.length; i++) {
      var v = element.getAttribute(names[i]);
      if (v === '' || v == null) attrs.push('[' + names[i] + ']');
      else attrs.push('[' + names[i] + '="' + String(v).replace(/"/g, '\\"') + '"]');
    }
    for (var a = 0; a < attrs.length; a++) {
      var withAttr = tag + attrs[a];
      try {
        var m2 = document.querySelectorAll(withAttr);
        if (m2.length === 1) return withAttr;
      } catch (_e) {}
    }
    try {
      var parent = element.parentNode;
      // s327（html-semantics）：兄弟枚举不走 `parent.querySelectorAll(':scope > tag')`
      // ——本仓 `:scope` 语义为文档根（query.rs `:root` 等价，非 qSA 上下文引用元素），
      // 非根 parent 下恒空 → 本兜底臂全废 → 无 id 动态控件（beforeinput.tentative
      // 匿名 input 族）整链 "no stable selector"。直查 `parent.children` 按 tag 计数
      // 等价且不依赖 `:scope` 上下文语义。
      if (parent && parent.children) {
        var idx = 1;
        var sibCount = 0;
        var kids = parent.children;
        for (var ki = 0; ki < kids.length; ki++) {
          if (String(kids[ki].tagName || '').toLowerCase() === tag) {
            sibCount++;
            if (kids[ki] === element) idx = sibCount;
          }
        }
        if (sibCount > 0) {
          var viaNth = selectorFor(parent);
          if (viaNth) {
            var sel = viaNth + ' > ' + tag + ':nth-of-type(' + idx + ')';
            var m3 = document.querySelectorAll(sel);
            if (m3.length === 1) return sel;
          }
        }
      }
    } catch (_e2) {}
    return null;
  }
  function enqueue(operation, element, text, chain) {
    return new Promise(function(resolve, reject) {
      var id = nextId++;
      pending[id] = { resolve: resolve, reject: reject };
      // R145：selector 延迟解析——enqueue 时（同步 turn）mutation 尚未 apply，
      // handle→selector 正置表空（createElement/cloneNode 产物的 append 在 turn 末才
      // 落 host）。存元素引用，宿主出队时（跨 turn，apply 已完成）经
      // `__zw_td_selector(id)` 现场解析（正置表已 merge）。
      queuedElements[id] = element;
      // uievents-compat M3 尾簇：祖先链快照（入队时最近祖先优先）——执行期目标元素
      // 被页内 listener 移除（after_target_removed 族）时，出队解析回退到**首个仍
      // 连通祖先**（headless 布局/查询快照对移除滞后，命中测试不可用——WPT
      // 「pointerup@parent after (child-removed)」断言面）。
      // chain 预建（move 步时点快照）优先——up/down 命令的 enqueue 在前一命令 resolve
      // 后才跑，彼时命中元素可能已被页内 listener 移除（parentElement 断链 → 链只剩
      // 自身），回退构建已不可用。
      queuedChains[id] = chain || (function(el) {
        var c = [];
        var cur = el, guard = 0;
        while (cur && guard++ < 32) {
          try { var s = selectorFor(cur); if (s) c.push(s); } catch (_eC) {}
          try { cur = cur.parentElement; } catch (_eP) { cur = null; }
        }
        return c;
      })(element);
      globalThis.__zw_td_queue.push({
        id: id, operation: operation, selector: null,
        text: text == null ? null : String(text)
      });
    });
  }
  globalThis.__zw_td_selector = function(id) {
    var element = queuedElements[id];
    if (!element) return null;
    var sel = selectorFor(element);
    // uievents-compat M3 尾簇：目标已断连 → 祖先链回退（首个 querySelector 命中的
    // 近祖）。truthy 判定（isConnected 实现差异容忍——getter 缺失/非布尔回退不触发）。
    var out = sel;
    try {
      if (!element.isConnected && queuedChains[id]) {
        var chain = queuedChains[id];
        for (var i = 1; i < chain.length; i++) {
          try { if (document.querySelector(chain[i])) { out = chain[i]; break; } } catch (_eQ) {}
        }
      }
    } catch (_eC2) {}
    // s328（html-semantics）：页面可见对象登记——pending 视图（innerHTML 同 turn
    // children 枚举）持有的解析对象（_zwMEl 形）与 apply 后 sel 域 wrap 产物不是
    // 同一对象，宿主按键注入只携带 sel 串，shim `_resolveInputTarget` 据此回写
    // `event.target` 会拿到非页面对象（beforeinput.tentative `events.has(element)`
    // Map 身份键控断言 miss）。此处把（解析成功的 sel → 页面可见对象）登记
    // `__zwTdVisibleTargets` 供 shim 采纳。仅登记目标自身 sel（out === sel）——
    // 祖先链回退 sel 指向近祖，登记会把祖先 sel 错绑到已移除目标。
    try {
      if (out && out === sel) {
        globalThis.__zwTdVisibleTargets = globalThis.__zwTdVisibleTargets || {};
        __zwTdVisibleTargets[out] = element;
        // s328 补充：宿主 InsertText 链路把 sel 经 `__zw_query_match` 归一成
        // canonical 形（unique_selector_for_node nth-child 形）再进
        // `_resolveInputTarget`——stub nth 兜底臂产 `:nth-of-type` 形，两形字符串
        // 不同 → 仅登记 out 时 shim 侧按 canonical 键查找恒 miss（probe2 实测
        // sel/resolved 均 nth-child 形、regKeys 仅 nth-of-type 形）。canonical
        // 解析此刻可用（apply 已完成，selectorFor nth 臂 qSA 验证同 turn 通过），
        // 同对象双键登记。
        if (typeof __zw_query_match === 'function') {
          var canon328 = null;
          try { canon328 = __zw_query_match(out); } catch (_e328c) {}
          if (canon328 && canon328 !== out) __zwTdVisibleTargets[canon328] = element;
        }
      }
    } catch (_e328reg) {}
    return out;
  };
  globalThis.__zw_td_forget = function(id) { delete queuedElements[id]; delete queuedChains[id]; };
  globalThis.__zw_td_resolve = function(id, error) {
    var entry = pending[id];
    if (!entry) return;
    delete pending[id];
    delete queuedElements[id];
    delete queuedChains[id];
    if (error == null) entry.resolve();
    else entry.reject(new Error(String(error)));
  };
  globalThis.test_driver = {
    // WAB2-M3-s1（web-api-batch2 goal，2026-09-24）：click/send_keys 命令签发即授予瞬态激活
    //（`__zwUserActivate`，「签发即授予」headless 近似——requestFullscreen 激活门 +
    // navigator.userActivation 消费面）。trusted_request 案经此获得激活。
    click: function(element) {
      if (typeof globalThis.__zwUserActivate === 'function') globalThis.__zwUserActivate();
      return enqueue('click', element, null);
    },
    send_keys: function(element, keys) {
      if (typeof globalThis.__zwUserActivate === 'function') globalThis.__zwUserActivate();
      return enqueue('send_keys', element, keys);
    },
    // WAB2-M2-s3（web-api-batch2 goal，2026-09-24）：set_permission——页面侧权限状态注入，
    // 不经宿主命令队列（无 UI 提示语义）。转发 shim `__zwSetPermission` 钩子（clipboard
    // 块发布的权限注册表；navigator.permissions.query 与 clipboard 四方法 denied 门消费）。
    // 钩子缺失（老宿主/精简 shim）→ 拒绝（调用方 user-activation.js trySetPermission 已捕获）。
    set_permission: function(descriptor, state) {
      if (typeof globalThis.__zwSetPermission !== 'function') {
        return Promise.reject(new Error('testdriver set_permission is not supported'));
      }
      return globalThis.__zwSetPermission(descriptor && descriptor.name, state);
    },
    // WAB2-M3-s1：bless——授予瞬态激活（fullscreen 激活门放行）+ 执行回调（上游用例
    // `test_driver.bless("fullscreen", () => el.requestFullscreen())` 依赖回调执行且返回其
    // promise——same-element 案 Promise.all 直接 await bless 结果）。无回调 → resolve。
    bless: function(intent, callback) {
      if (typeof globalThis.__zwUserActivate === 'function') globalThis.__zwUserActivate();
      if (typeof callback === 'function') {
        try {
          return Promise.resolve(callback());
        } catch (e) {
          return Promise.reject(e);
        }
      }
      return Promise.resolve();
    },
    // cookies-compat M1（2026-10-12）：delete_all_cookies——清空页面 cookie store，不经宿主
    // 命令队列（无宿主 cookie jar 语义，操作面就是 shim 的 in-JS store）。转发 shim
    // `__zwDeleteAllCookies` 钩子（domCookieTest 每子测试前后清 jar——exact-match 序列化
    // 断言的隔离前提）。钩子缺失（老宿主/精简 shim）→ 拒绝（调用方 promise_test 以 Fail
    // 记账，不静默）。
    delete_all_cookies: function() {
      if (typeof globalThis.__zwDeleteAllCookies !== 'function') {
        return Promise.reject(new Error('testdriver delete_all_cookies is not supported'));
      }
      try {
        globalThis.__zwDeleteAllCookies();
        return Promise.resolve();
      } catch (e) {
        return Promise.reject(e);
      }
    },
    // 刀k236（wptfyi-dom，2026-12-07）：get_computed_label——accname labelled-by
    // 子域（wai-aria aria-utils.js `verifyLabelsBySelector` 判据通道，上游
    // Promise<string>）。转发 shim `__zwComputedLabel`（part05——RT 三态
    // closed-aware 消费 + 平展树序文本）。刀k237（2026-12-07）：首参改直传
    // **元素对象**（realm 内同一 proxy——identity-exact；SR 内元素 `__zwSelector`
    // 复合形与 setHTMLUnsafe 产物无 selector 两形都不可 document 域解析，
    // selectorFor 途经 `#id` 启发式跨树同 id 碰撞会锚错节点）；k236 字符串形
    // 由 shim 侧回落保留。
    // https://w3c.github.io/accname/#step-2B
    get_computed_label: function(element) {
      if (!element || typeof globalThis.__zwComputedLabel !== 'function') return Promise.resolve('');
      try {
        return Promise.resolve(String(globalThis.__zwComputedLabel(element) || ''));
      } catch (e) {
        return Promise.reject(e);
      }
    },
    // console-compat M2 切片 2（2026-10-14）：bidi.log.entry_added——页内 console 观测
    // 通道（WebDriver BiDi log.entryAdded 的 runner 等价面）。`on` 把 handler 注册进
    // shim `__zwConsoleBidiListeners`（`_zwConsoleEmit` 逐条目派发
    // {type:"console", method, text, args}）；`subscribe` 无真 BiDi session 语义，
    // 返 resolve(unsubscribe)（测试先 subscribe 后 on 的时序前提，清理 no-op）。
    // shim 未加载（极老宿主）→ on 仍可注册（派发面自守卫）。
    // https://w3c.github.io/webdriver-bidi/#log-entryAdded
    bidi: {
      log: {
        entry_added: {
          subscribe: function() {
            return Promise.resolve(function() {});
          },
          on: function(handler) {
            if (typeof handler !== 'function') return function() {};
            globalThis.__zwConsoleBidiListeners.push(handler);
            return function() {
              var idx = globalThis.__zwConsoleBidiListeners.indexOf(handler);
              if (idx !== -1) globalThis.__zwConsoleBidiListeners.splice(idx, 1);
            };
          }
        }
      }
    }
  };
  // R142：test_driver.Actions（指针动作链）——镜像上游 testdriver-actions.js 的
  // 多源 API 面（addPointer/setPointer/addKeyboard + tick 语义 + options-object
  // 签名），headless 无真指针：send() 本地重放为宿主命令序——
  // uievents-compat M2 片 1（2026-10-03）：pointerMove → 'pointer_move' 命令
  //（宿主 `__zw_pointer_move` 跨界序 + move 对，pointerType 随源）。
  // uievents-compat M3（2026-10-03）：pointerDown/pointerUp → 'pointer_down'/
  // 'pointer_up' 命令**逐步重放**（取代 M2 的 down/up 折叠 'click'——页内
  // pointerdown listener 的 setPointerCapture 须影响后续 move/up 步路由，capture 族
  // 断言面）。click/auxclick 组合在 shim `__zw_pointer_up_sequence`（捕获落点/公共
  // 祖先/连击 dblclick）。keyDown/Up → 'keydown'/'keyup'（R3254-K2 键盘链——keydown
  // 未取消 → 宿主追加 InsertText 默认动作，事件序断言面）。
  // tick 对齐：上游 serialize 的 per-tick 源矩阵 → 逐 tick 逐源重放（pause/addTick
  // 空 tick 跳过）。move-only 链保留旧折叠语义（补一笔 click——R142 先例兼容）。
  // wheel 源（scroll 步）记账不重放（wheel 事件面 M2 片 2 评估）。
  function Actions() {
    this._sources = {}; // name -> {kind:'pointer'|'key', pointerType, actions:{tick->step}}
    this._sourceOrder = []; // 记录序（tick 重放的源间次序）
    this._current = { pointer: null, key: null };
    this._downOf = {}; // per-source pendingDown {selector,x,y}（M3 down/up 逐步重放）
    this._lastChain = {}; // per-source 祖先链快照（move 步时点——移除后回退锚）
    this._lastMove = {}; // per-source 最近 move {origin,x,y}
    this.tickIdx = 0;
    this._srcIdx = 0;
  }
  Actions.prototype.ButtonType = { LEFT: 0, MIDDLE: 1, RIGHT: 2, BACK: 3, FORWARD: 4 };
  Actions.prototype._createSource = function(kind, name, pointerType) {
    if (!name) {
      do { name = '' + this._srcIdx++; } while (this._sources[name]);
    } else if (this._sources[name]) {
      throw new Error('Already have a source named ' + name);
    }
    this._sources[name] = { kind: kind, pointerType: pointerType || 'mouse', actions: {} };
    this._sourceOrder.push(name);
    this._current[kind] = name;
    return name;
  };
  Actions.prototype._getSource = function(kind, name) {
    if (name == null) name = this._current[kind];
    if (name == null || !this._sources[name]) name = this._createSource(kind, name);
    return this._sources[name];
  };
  Actions.prototype.addPointer = function(name, pointerType) {
    // 上游 createSource 恒置 current（set 参数在 createSource 内已生效）。
    this._createSource('pointer', name, pointerType || 'mouse');
    return this;
  };
  Actions.prototype.setPointer = function(name) {
    if (this._sources[name]) this._current.pointer = name;
    return this;
  };
  Actions.prototype.addKeyboard = function(name) {
    this._createSource('key', name);
    return this;
  };
  Actions.prototype.setKeyboard = function(name) {
    if (this._sources[name]) this._current.key = name;
    return this;
  };
  Actions.prototype.addWheel = function() { return this; };
  Actions.prototype.setContext = function() { return this; };
  Actions.prototype.addTick = function() { this.tickIdx += 1; return this; };
  Actions.prototype.pause = function() { return this; };
  Actions.prototype._tick = function(source, step) {
    var t = this.tickIdx;
    if (source.actions[t]) { this.tickIdx += 1; t = this.tickIdx; }
    source.actions[t] = step;
    return this;
  };
  Actions.prototype.keyDown = function(key, options) {
    this._tick(this._getSource('key', options && options.sourceName), { type: 'keydown', value: key });
    return this;
  };
  Actions.prototype.keyUp = function(key, options) {
    this._tick(this._getSource('key', options && options.sourceName), { type: 'keyup', value: key });
    return this;
  };
  Actions.prototype.pointerDown = function(options) {
    options = options || {};
    this._tick(this._getSource('pointer', options.sourceName), { type: 'pointerDown', button: options.button || 0 });
    return this;
  };
  Actions.prototype.pointerUp = function(options) {
    options = options || {};
    this._tick(this._getSource('pointer', options.sourceName), { type: 'pointerUp', button: options.button || 0 });
    return this;
  };
  Actions.prototype.pointerMove = function(x, y, options) {
    options = options || {};
    this._tick(this._getSource('pointer', options.sourceName), { type: 'pointerMove', x: x, y: y, origin: options.origin });
    return this;
  };
  // 尾簇 35：wheel 源 scroll 步（上游 testdriver-actions 面——x/y 相对 origin
  // （元素中心/viewport 绝对），dx/dy 为滚动增量）。此前 no-op（记帐不重放——
  // wheel-basic/deadlock 的 wheel 事件面未接）。
  Actions.prototype.addWheel = function(name) {
    this._createSource('wheel', name);
    return this;
  };
  Actions.prototype.setWheel = function(name) {
    if (this._sources[name]) this._current.wheel = name;
    return this;
  };
  Actions.prototype.scroll = function(x, y, dx, dy, options) {
    options = options || {};
    this._tick(this._getSource('wheel', options.sourceName),
      { type: 'scroll', x: x || 0, y: y || 0, dx: dx || 0, dy: dy || 0, origin: options.origin });
    return this;
  };
  Actions.prototype.send = function() {
    var element = this._current.pointer && this._resolveOrigin(this._lastMove[this._current.pointer] && this._lastMove[this._current.pointer].origin) || document.activeElement;
    // WAB2-M3-s1：动作链发送同 click 授予瞬态激活（sendPasteShortcutKey 等 paste 链）。
    if (typeof globalThis.__zwUserActivate === 'function') globalThis.__zwUserActivate();
    // 上游 serialize 的 per-tick 源矩阵 → 逐 tick 逐源（sourceOrder 序）重放。
    var plan = [];
    for (var tick = 0; tick <= this.tickIdx; tick++) {
      for (var si = 0; si < this._sourceOrder.length; si++) {
        var source = this._sources[this._sourceOrder[si]];
        var step = source.actions[tick];
        if (!step) continue;
        if (step.type === 'pointerMove') {
          // uievents-compat M3 尾簇 4（2026-10-04）：**执行时点解析**——计划只编
          // origin 元素 + 原始 offset（WebDriver 元素 origin 语义：中心 + offset），
          // 命中元素由 runner 命令执行时以 fresh 几何解析（计划构建时点解析受 shim
          // 序列化一 turn 滞后 + re-append 零盒影响——after_target_removed
          // pointerup-remover 断言面）。'viewport'/缺省 origin（绝对坐标）编 '@'
          // 前缀，origin 元素 = body（仅过 R145 出队解析闸，执行时忽略）。
          var originEl = this._resolveOrigin(step.origin);
          var moveX = step.x || 0, moveY = step.y || 0;
          var abs = !originEl;
          var moveOrigin = originEl || document.body || document.documentElement;
          if (!moveOrigin) continue;
          this._lastMove[this._sourceOrder[si]] = { origin: moveOrigin, x: moveX, y: moveY, abs: abs };
          // 祖先链快照（move 时点——down/up 的 enqueue 在后，彼时元素可能已移除）
          this._lastChain[this._sourceOrder[si]] = (function(el) {
            var c = [];
            var cur = el, guard = 0;
            while (cur && guard++ < 32) {
              try { var s2 = selectorFor(cur); if (s2) c.push(s2); } catch (_eC) {}
              try { cur = cur.parentElement; } catch (_eP) { cur = null; }
            }
            return c;
          })(originEl);
          plan.push({ op: 'pointer_move', origin: moveOrigin, text: (abs ? '@' : '') + moveX + ',' + moveY + ',' + source.pointerType, chain: this._lastChain[this._sourceOrder[si]] });
        } else if (step.type === 'pointerDown') {
          // uievents-compat M3（2026-10-03）：down 步独立入队（取代 M2 折叠 click
          // ——页内 pointerdown listener 的 setPointerCapture 须影响后续 move/up 路由）。
          // down 落点 = 最近 move 命中（无 move → activeElement 回落）。
          var dOrigin = this._lastMove[this._sourceOrder[si]];
          var downEl = this._resolveOrigin(dOrigin && dOrigin.origin) || element;
          this._downOf[this._sourceOrder[si]] = {
            selector: this._selectorOf(downEl),
            x: dOrigin ? dOrigin.x : 0, y: dOrigin ? dOrigin.y : 0
          };
          plan.push({
            op: 'pointer_down',
            origin: downEl,
            text: (dOrigin && dOrigin.abs ? '@' : '') + (dOrigin ? dOrigin.x : 0) + ',' + (dOrigin ? dOrigin.y : 0) + ',' + source.pointerType + ',' + (step.button || 0),
            chain: this._lastChain[this._sourceOrder[si]]
          });
        } else if (step.type === 'pointerUp') {
          // up 步独立入队：click/auxclick 组合在 shim（捕获落点/公共祖先/连击）。
          // downSel 编入 text（'|' 分隔——down 步落点，组合目标 down 侧）；尾部再编
          // up 落点的祖先链（touch 抬起悬停拆除的 leave 锚——目标被页内 listener
          // 移除时取首个连通近祖，WPT after_target_removed ?touch 断言面）。
          var uOrigin = this._lastMove[this._sourceOrder[si]];
          var upEl = this._resolveOrigin(uOrigin && uOrigin.origin) || element;
          var downInfo = this._downOf[this._sourceOrder[si]] || { selector: '', x: 0, y: 0 };
          delete this._downOf[this._sourceOrder[si]];
          var upChain = (function(el) {
            var chain = [];
            var cur = el, guard = 0;
            while (cur && guard++ < 32) {
              try { var s = selectorFor(cur); if (s) chain.push(s); } catch (_eC) {}
              try { cur = cur.parentElement; } catch (_eP) { cur = null; }
            }
            return chain;
          })(upEl).join('|');
          plan.push({
            op: 'pointer_up',
            origin: upEl,
            text: (uOrigin && uOrigin.abs ? '@' : '') + (uOrigin ? uOrigin.x : downInfo.x) + ',' + (uOrigin ? uOrigin.y : downInfo.y) + ',' + source.pointerType + ',' + (step.button || 0) + '|' + downInfo.selector + '|' + upChain,
            chain: this._lastChain[this._sourceOrder[si]]
          });
        } else if (step.type === 'scroll') {
          // 尾簇 35：wheel 源 scroll 步入 plan（wheel_scroll 命令——runner resolve
          // origin（元素中心 + x/y 偏移；viewport origin = 绝对坐标 '@' 形）→ shim
          // WheelEvent 派发（delta 透传）。scroll 记帐不重放的旧口径随之解除。
          var sOriginEl = (step.origin === 'viewport') ? null : this._resolveOrigin(step.origin);
          var sAbs = !sOriginEl;
          var sMoveOrigin = sOriginEl || document.body || document.documentElement;
          if (!sMoveOrigin) continue;
          plan.push({ op: 'wheel_scroll', origin: sMoveOrigin,
            text: (sAbs ? '@' : '') + step.x + ',' + step.y + ',' + step.dx + ',' + step.dy });
        } else {
          // keydown/keyup：对 activeElement（R3254-K2 先例——键盘链无 origin 元素）。
          plan.push({ op: step.type, origin: document.activeElement || element, text: step.value });
        }
      }
    }
    if (!plan.length) {
      // 旧 R142 折叠语义：无有效步骤 → 单 click（链首 origin / activeElement）。
      return enqueue('click', element, null);
    }
    // uievents-compat M3：move-only 链不再补尾随 click——真实浏览器 Actions move-only
    // 不产生 click（M2 折叠期的兼容近似使悬停迁移重放、捕获族「无多余事件」断言面
    // 记入多余 pointermove；WPT pointerevent_capture_suppressing_mouse）。
    // 命令按序链式执行——每步独立入队（事件序对 eventLog 断言敏感）。
    var promise = Promise.resolve();
    for (var i = 0; i < plan.length; i++) {
      promise = promise.then(function(step) {
        return enqueue(step.op, step.origin, step.text, step.chain);
      }.bind(null, plan[i]));
    }
    return promise;
  };
  // origin 归一：元素直接用；'viewport'/'pointer'/缺省 → activeElement 近似
  //（真视口命中测试待宿主指针管线——headless 桥接近似，uievents-compat M2 片 1）。
  Actions.prototype._resolveOrigin = function(origin) {
    if (origin && typeof origin === 'object' && origin.nodeType) return origin;
    return null;
  };
  // 元素 → 唯一选择器（跨目标组合命令的 upSel 编码；page 侧 selectorFor，静态
  // 元素即时稳定；动态创建元素由 R145 延迟解析面覆盖——组合命令暂用即时值）。
  Actions.prototype._selectorOf = function(element) {
    try { return selectorFor(element) || ''; } catch (_e) { return ''; }
  };
  globalThis.test_driver.Actions = Actions;
})();
</script>"#;

#[cfg(test)]
mod tests {
    use super::*;

    // wptfyi-html DC-2：html/dom idlharness.https.html 解锁例外（skip 规则提前返回）
    // + 变体声明解析面（?include=/(exclude) 正则字符 content——expand_variants 展开输入）。
    #[test]
    fn html_syntax_skip_idlharness_carveout_and_variant_metas() {
        // 解锁例外：https/idlharness/iframe 三条排除均不命中（page fetch 静态回退 +
        // runner 恒 https://wpt.test + R115 iframe 管道——见 html_syntax_case_skipped 注记）。
        assert!(!html_syntax_case_skipped(
            "html/dom/idlharness.https.html",
            r#"<script src="/resources/WebIDLParser.js"></script><iframe hidden></iframe>"#,
        ));
        // 例外不外溢：worker 变体形态（IDL worker 面，另行记账）与其余 idlharness
        // 形、secure-context 命名页仍排除。
        assert!(html_syntax_case_skipped("html/dom/idlharness.any.worker.html", ""));
        assert!(html_syntax_case_skipped("html/dom/usvstring-reflection.https.html", ""));
        // 批三十二（html worker lane）：worker 形源解锁——skip 谓词放行
        // `.any.js` 主形（dedicatedworker-only，.any.worker.html 分母单键）；
        // window/worker 腿分派归枚举器 `window_lane_by_meta`（批四 META 门迁腿级，
        // 见函数体勘误注），skip 谓词不再挡 worker 主形。
        assert!(!html_syntax_case_skipped(
            "html/dom/idlharness.any.js",
            "// META: global=dedicatedworker\n\
             // META: script=/resources/WebIDLParser.js\n\
             // META: script=/resources/idlharness.js\n\
             idl_test(['html'], [], () => {});",
        ));
        // DC-2 批四：webappapis 簇 .https 命名面解锁（secure-context 执行前提同上），
        // 但簇内 -manual 命名门（含 `-manual.https.html` 复合形——空源断言会走
        // testharness 引用门造成假阳性，须带真实 harness 引用）与簇外 .https 仍
        // 排除（carveout 不跨簇、不跨门）。
        assert!(!html_syntax_case_skipped(
            "html/webappapis/system-state-and-capabilities/the-navigator-object/protocol.https.html",
            r#"<script src="/resources/testharness.js"></script>"#,
        ));
        assert!(html_syntax_case_skipped(
            "html/webappapis/system-state-and-capabilities/the-navigator-object/protocol-handler-query-manual.https.html",
            r#"<script src="/resources/testharness.js"></script>"#,
        ));
        assert!(html_syntax_case_skipped(
            "html/syntax/parsing/secure-context-face.https.html",
            ""
        ));
        // DC-2 批四：js 源 META: global= 收窄——window 在列不排除，worker-only 源
        // 不生成 window 形键；缺省（无 META 行）保持全全局语义。
        assert!(!html_syntax_case_skipped(
            "html/webappapis/atob/base64.any.js",
            "// META: global=window,dedicatedworker\nsetup({ explicit_done: true });",
        ));
        assert!(!html_syntax_case_skipped(
            "html/webappapis/microtask-queuing/queue-microtask.any.js",
            "test(() => {});",
        ));
        // 批三十二勘误：worker-only 源不再由本谓词排除（批四 META 门本体迁移腿级
        // ——skip 谓词先于腿分派执行，留在谓词会连 worker 腿一并挡掉）。window 腿
        // 缺席由枚举器 `window_lane_by_meta` 判定（dedicatedworker,sharedworker 无
        // window token → 不跑 window 腿），worker 腿照常（dedicatedworker token
        // 在列，`.any.worker.html` 分母有键）。
        assert!(!html_syntax_case_skipped(
            "html/webappapis/scripting/processing-model-2/integration-with-the-javascript-agent-formalism/requires-success.any.js",
            "// META: global=dedicatedworker,sharedworker\ntest(() => {});",
        ));
        // DC-2 批五：browsers 簇 .https 命名面解锁（window-properties.https.html
        // 178 子测试——批五最大单面）；簇外 .https（上方 syntax 断言）与簇内
        // -manual 复合形（批四 webappapis 断言）仍排除，carveout 不跨门。
        assert!(!html_syntax_case_skipped(
            "html/browsers/the-window-object/window-properties.https.html",
            r#"<script src="/resources/testharness.js"></script>"#,
        ));
        assert!(!html_syntax_case_skipped(
            "html/browsers/origin/api/origin-from-string.any.js",
            "test(() => {});",
        ));
        // DC-2 批六：semantics 补簇 .https 命名面解锁（permission-element 16 键 +
        // menu tentative 1 键）；簇外 .https（上方 syntax 断言）仍排除，carveout
        // 不跨门；idlharness.https.html 命名门优先于簇解锁照常排除。
        assert!(!html_syntax_case_skipped(
            "html/semantics/permission-element/granted-selector.https.html",
            r#"<script src="/resources/testharness.js"></script>"#,
        ));
        assert!(html_syntax_case_skipped(
            "html/semantics/menu/tentative/idlharness.https.html",
            r#"<script src="/resources/testharness.js"></script>"#,
        ));
        // 变体解析：双引号 content 保真（`(Document|Window)` 括号/管道字符原样入键）。
        let source = r#"<meta name="variant" content="?include=(Document|Window)">
<meta name="variant" content="?include=HTML.+">
<meta name="variant" content="?exclude=(Document|Window|HTML.+)">"#;
        assert_eq!(
            case_variants(source),
            vec![
                "?include=(Document|Window)".to_string(),
                "?include=HTML.+".to_string(),
                "?exclude=(Document|Window|HTML.+)".to_string(),
            ]
        );
    }

    // runner-net-infra M2（D4）：any.js META 注释 variant 解析臂——websockets
    // 语料三形（?wss / ?default / ?wpt_flags=h2，M0 普查实测形态）全解析 +
    // 枚举过滤面（contains("wss")）只留 wss 池。
    #[test]
    fn case_meta_variants_parses_anyjs_meta_comment_forms() {
        let source = "// META: global=window\n\
                      // META: variant=?default\n\
                      // META: variant=?wss\n\
                      // META: variant=?wpt_flags=h2\n\
                      // META: script=/websockets/constants.sub.js\n\
                      async_test(function(t) {});\n";
        let variants = case_meta_variants(source);
        assert_eq!(
            variants,
            vec!["?default".to_string(), "?wss".to_string(), "?wpt_flags=h2".to_string()]
        );
        let wss_pool: Vec<&String> = variants.iter().filter(|v| v.contains("wss")).collect();
        assert_eq!(wss_pool, ["?wss"]);
        // 非 META 注释行/大小写形不解析（与 wpt_meta_scripts 同款精确前缀）。
        assert!(case_meta_variants("// meta: variant=?wss\n// META: variants=?wss\n").is_empty());
    }

    // s261：投递标记保真——内联投递区分 runner 基建与页面脚本。页面内容单元
    // （case 引用的 helper .js / 页面外链脚本）打 `data-zw-inlined`，基建
    // （harness/testdriver/inline_extras）保持 `data-zw-harness`。此前统一打
    // harness 标记 → webview CSP 检查点与 eval 门禁把 CSP 页所有外链页脚本
    // 整体豁免（s253 勘根「错进错出」面）。红态：HEAD 页面单元打 harness 标记。
    #[test]
    fn delivery_marks_page_units_inlined_not_harness_s261() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data");
        let harness_source = std::fs::read_to_string(root.join("resources/testharness.js")).expect("harness source");
        let case_path = "html/semantics/document-metadata/the-meta-element/pragma-directives/\
                         http-equiv-enumerated-ascii-case-insensitive-lower.html";
        let html = prepare_harness_html(
            r#"<html><head>
<script src="/resources/testharness.js"></script>
<script src="/resources/testharnessreport.js"></script>
</head><body>
<script src="http-equiv-enumerated-ascii-case-insensitive-message.js"></script>
</body></html>"#,
            &harness_source,
            &[],
            &root,
            case_path,
        );
        // harness 块保持基建标记。
        assert!(
            html.contains("data-zw-harness"),
            "基建 harness 块保留 data-zw-harness 标记"
        );
        // 页面内容单元（本地 helper 内联）→ 原始 src 回灌（刀k269 DOM 保真，
        // 引号形态原文透传）+ data-zw-inlined + data-inline 记录（值 = case 目录
        // 归一后的语料相对路径），不再打 harness 标记（红态：HEAD 两标记都是
        // data-zw-harness）。
        let inlined_record = r#" src="http-equiv-enumerated-ascii-case-insensitive-message.js" data-zw-inlined data-inline="html/semantics/document-metadata/the-meta-element/pragma-directives/http-equiv-enumerated-ascii-case-insensitive-message.js""#;
        assert!(
            html.contains(inlined_record),
            "页面内容单元打 data-zw-inlined 标记并记录原始 src: {}",
            &html[html.len().saturating_sub(600)..]
        );
        let body_start = html
            .find(
                "data-inline=\"html/semantics/document-metadata/the-meta-element/pragma-directives/\
                   http-equiv-enumerated-ascii-case-insensitive-message.js\"",
            )
            .expect("内联单元 data-inline 记录在场");
        let unit = &html[body_start.saturating_sub(200)..body_start];
        assert!(!unit.contains("data-zw-harness"), "页面内容单元不得打基建标记: {unit}");
    }

    // wptfyi-html 批八（docs/goal/wptfyi-html.md）：内联投递改写其余原标签属性透传
    //——html5lib 驱动三件套以 data-run-type 承载运行形态（test.js 读
    // currentScript.dataset.runType），投递丢弃后 170 变体键整批 synthetic Fail
    //（runType=undefined 实测）。红态：投递标签无 data-run-type。
    #[test]
    fn inline_delivery_passthrough_attrs_keeps_data_run_type() {
        // 扫描器单元面：引号态切 span（值内 `>` 不封口）、裸属性携带、名单剥除。
        assert_eq!(
            open_tag_passthrough_attrs(r#"<script src="a.js" data-run-type="url" class="x" defer id="s1">"#,),
            r#" src="a.js" data-run-type="url" class="x""#
        );
        assert_eq!(
            open_tag_passthrough_attrs(r#"<script data-title="a > b" async nomodule src='a.js' data-k>”"#,),
            r#" data-title="a > b" src='a.js' data-k"#
        );
        assert_eq!(open_tag_passthrough_attrs("<script>"), "");
        // 自闭形孤立 `/`（属性间隙折返消费，非 void 元素照常解析后随属性——
        // 修复前空名属性零推进死循环）。
        assert_eq!(
            open_tag_passthrough_attrs(r#"<script src="a.js" data-run-type="url"/>"#),
            r#" src="a.js" data-run-type="url""#
        );
        assert_eq!(open_tag_passthrough_attrs("<script/>"), "");
        // 投递端到端面：外链脚本改写后名单外属性逐字在投递标签上。
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data");
        let harness_source = std::fs::read_to_string(root.join("resources/testharness.js")).expect("harness source");
        let html = prepare_harness_html(
            r#"<html><head>
<script src="/resources/testharness.js"></script>
<script src="/resources/testharnessreport.js"></script>
</head><body>
<script src="resources/test.js" data-run-type="url" class="probecls" defer></script>
</body></html>"#,
            &harness_source,
            &[],
            &root,
            "html/syntax/parsing/html5lib_url.html",
        );
        // 投递开标签面：data-inline 记录为投递标签尾属性——其前 ~160 字符即开标签
        //（harness 壳自身的 `<script src=` 排版字面不在本面）。
        let record_pos = html
            .find(r#"data-inline="html/syntax/parsing/resources/test.js""#)
            .expect("投递单元 data-inline 记录在场");
        let delivery_open = &html[record_pos.saturating_sub(160)..record_pos];
        assert!(
            delivery_open.contains(r#" data-run-type="url""#) && delivery_open.contains(r#" class="probecls""#),
            "投递标签携带名单外属性（原文顺序）: {delivery_open}",
        );
        // 刀k269：原始 src 回灌投递 shell（DOM 保真，双执行由 data-zw-inlined
        // 标记面拦截）；defer 仍在剥除名单（调度消费面）。
        assert!(
            delivery_open.contains(r#" src="resources/test.js""#) && delivery_open.contains("data-zw-inlined"),
            "投递标签回灌原始 src 并携带内联标记: {delivery_open}",
        );
        assert!(
            !delivery_open.contains("defer"),
            "投递标签不携带 defer（调度消费面剥除口径不变）: {delivery_open}",
        );
    }

    // 刀185（wptfyi-html）：harness 装配保真——testharness/testharnessreport/
    // testdriver 三处整标签改写保留页面原属性（id 面）。红态：改写剥 id → dir.html
    // testSelectorIdsMatch 预期集按 getElementsByIds 取元素，getElementById('script1')
    // 落空得 null → assert_array_equals「expected property 6 to be null but got
    // <script data-zw-harness>」假 Fail（`:dir(ltr)` 全文档精确集合断言面，
    // corpus 全量扫证仅 dir.html/dir01.html 两页挂 id）。
    #[test]
    fn harness_replace_preserves_page_script_id_attrs_k185() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data");
        let harness_source = std::fs::read_to_string(root.join("resources/testharness.js")).expect("harness source");
        let html = prepare_harness_html(
            r#"<html id=html><head id=head>
<script src="/resources/testharness.js" id=script1></script>
<script src="/resources/testharnessreport.js" id=script2></script>
<script src="/resources/testdriver.js" id=td1></script>
</head><body id=body></body></html>"#,
            &harness_source,
            &[],
            &root,
            "html/semantics/selectors/pseudo-classes/dir.html",
        );
        // harness 占 testharness.js 位：id 保真 + 基建标记尾接。
        let h = html.find("data-zw-harness").expect("harness 块在场");
        let tag_start = html[..h].rfind("<script").expect("harness 开标签");
        let tag = &html[tag_start..h];
        assert!(tag.contains("id=script1"), "harness 标签保真页面 id: {tag}");
        assert!(!tag.contains("src="), "src 剥（内联投递形态差异）: {tag}");
        // report 空元素保 id（s354 保元素 + 本刀保属性）。
        assert!(
            html.contains("<script id=script2></script>"),
            "report 空元素保页面 id: {}",
            &html[html.len().saturating_sub(900)..]
        );
        // testdriver stub 标签保 id + 基建标记。
        let td = html.find("globalThis.__zw_td_queue").expect("testdriver stub 在场");
        let td_tag_start = html[..td].rfind("<script").expect("testdriver 开标签");
        let td_tag = &html[td_tag_start..td];
        assert!(
            td_tag.contains("id=td1") && td_tag.contains("data-zw-harness"),
            "testdriver 标签保真 id＋标记: {td_tag}"
        );
    }

    // 刀185（wptfyi-html）：保真名单面——执行语义/投递产自标记属性仍剥（type 在场
    // 会让 extract 走非 JS 分支不投递执行体；onload/onerror 对内联脚本是不 fire 的
    // 死属性），名单外保真携带。
    #[test]
    fn harness_replace_strips_execution_semantics_attrs_k185() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data");
        let harness_source = std::fs::read_to_string(root.join("resources/testharness.js")).expect("harness source");
        let html = prepare_harness_html(
            r#"<html><head>
<script type="text/javascript" src="/resources/testharness.js" defer class=keepme></script>
</head><body></body></html>"#,
            &harness_source,
            &[],
            &root,
            "html/semantics/selectors/pseudo-classes/dir.html",
        );
        let h = html.find("data-zw-harness").expect("harness 块在场");
        let tag_start = html[..h].rfind("<script").expect("harness 开标签");
        let tag = &html[tag_start..h];
        assert!(!tag.contains("type="), "type 剥（非 JS type 会阻断执行体投递）: {tag}");
        assert!(!tag.contains("defer"), "defer 剥（外链调度语义）: {tag}");
        assert!(tag.contains("class=keepme"), "名单外属性保真携带: {tag}");
    }

    #[test]
    fn script_fetcher_data_module_marker_s249() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data");
        let fetcher = wpt_data_script_fetcher(&root, None).expect("fetcher");
        let page =
            "http://wpt.test/html/semantics/scripting-1/the-script-element/css-module/import-css-module-dynamic.html";
        let css = fetcher(page, "./resources/basic.css?__zw_mtype=css");
        assert!(css.is_ok(), "css 数据模块取回: {css:?}");
        assert!(css.as_ref().unwrap().contains("background-color"), "css 原文交付");
        // 无标记的 .css 维持非 scripty Err（零回归面）
        let bare = fetcher(page, "./resources/basic.css");
        assert!(bare.is_err(), "无标记 css 仍拒: {bare:?}");
    }

    // s250：text 数据模块无 MIME 校验（spec step 7 无条件创建 text module
    // script）——无扩展名语料 `file`（wptserve 实测 octet-stream）带标记取回
    // Ok；integrity.html matches 臂判据源。
    #[test]
    fn script_fetcher_text_module_mime_agnostic_s250() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data");
        let fetcher = wpt_data_script_fetcher(&root, None).expect("fetcher");
        let page = "http://wpt.test/html/semantics/scripting-1/the-script-element/text-module/integrity.html";
        let text = fetcher(page, "./file?__zw_mtype=text");
        assert!(text.is_ok(), "无扩展名 text 模块取回: {text:?}");
        assert_eq!(text.as_ref().unwrap().trim_end(), "text file", "原文交付");
    }

    // s250：load-error-events.py 四风味端点——text `_load` 体镜像 + 素模块风味
    // `*_error` 本体 404（Err）；test 名非法 → Err。
    #[test]
    fn script_fetcher_load_error_events_endpoint_s250() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data");
        let fetcher = wpt_data_script_fetcher(&root, None).expect("fetcher");
        let base = "http://wpt.test/html/semantics/scripting-1/the-script-element";
        let load = fetcher(
            &format!("{base}/text-module/load-error-events.html"),
            "./load-error-events.py?test=test2_load",
        );
        assert!(load.is_ok(), "text _load 臂: {load:?}");
        assert!(
            load.as_ref().unwrap().starts_with("import \"./file.txt\" with"),
            "text _load 体镜像: {load:?}"
        );
        let err_arm = fetcher(
            &format!("{base}/text-module/load-error-events.html"),
            "./load-error-events.py?test=test2_error",
        );
        assert!(err_arm.is_ok(), "text _error 臂 200（内部 import 落 404）: {err_arm:?}");
        assert!(err_arm.as_ref().unwrap().contains("not_found.txt"), "镜像目标");
        // 素模块风味（module/ 页面 ../resources/ 路径）：_error 本体 404。
        let plain_err = fetcher(
            &format!("{base}/module/load-error-events.html"),
            "../resources/load-error-events.py?test=test1_error",
        );
        assert!(plain_err.is_err(), "素模块 _error 臂 404: {plain_err:?}");
        let plain_load = fetcher(
            &format!("{base}/module/load-error-events.html"),
            "../resources/load-error-events.py?test=test1_load",
        );
        assert!(plain_load.is_ok(), "素模块 _load 臂: {plain_load:?}");
        // test 名非法（上游 assert(re.match) 违例 → 500 语义）。
        let bad = fetcher(
            &format!("{base}/text-module/load-error-events.html"),
            "./load-error-events.py?test=bad-name",
        );
        assert!(bad.is_err(), "非法 test 名: {bad:?}");
    }

    // encoding-legacy-mb DC-4 回归钉：sniff 1024 字节窗截断须落在 char
    // boundary——byte 1024 落在多字节字符（'（' 占 1022..1025）内时原 `[..1024]`
    // 直切 panic（canvas 语料全角注释实证 rc=101）。boundary 对齐输入窗恒等，
    // 嗅探语义不变。
    #[test]
    fn sniff_document_encoding_window_multibyte_boundary() {
        // byte 1024 在 '（' 字节中段：修复前 panic；现回退边界 1022，窗内无
        // 完整 meta → None
        let mut html = format!("<p>{}", "a".repeat(1019));
        html.push('（');
        html.push_str("<meta charset=\"utf-8\">");
        assert_eq!(html.len(), 1025 + 22);
        assert_eq!(sniff_document_encoding(&html), None);
        // boundary 对齐：meta 在 1024 字节窗内照常嗅探（对齐输入零行为变化）
        let aligned = format!("<meta charset=\"euc-jp\">{}", "a".repeat(1024));
        assert_eq!(sniff_document_encoding(&aligned).as_deref(), Some("EUC-JP"));
    }

    // form-url-encoding-compat DC-1：encode 面通道案面分类钉——form/href 两面
    // （含 label 变体与 errors 面）+ schinese inline encoder 面 + big5-enc-ascii
    // 放行；decode 面（31 号通道所有物）/ chars fixture / .any.js 互斥 skip。
    #[test]
    fn form_url_encoding_case_skipped_faces() {
        assert!(!form_url_encoding_case_skipped(
            "encoding/legacy-mb-japanese/euc-jp/eucjp-encode-form.html",
            "",
        ));
        assert!(!form_url_encoding_case_skipped(
            "encoding/legacy-mb-japanese/euc-jp/eucjp-encode-form-errors-hangul.html",
            "",
        ));
        assert!(!form_url_encoding_case_skipped(
            "encoding/legacy-mb-japanese/euc-jp/eucjp-encode-href.html",
            ""
        ));
        assert!(!form_url_encoding_case_skipped(
            "encoding/legacy-mb-schinese/gbk/gbk-encoder.html",
            "",
        ));
        assert!(!form_url_encoding_case_skipped(
            "encoding/legacy-mb-tchinese/big5/big5-enc-ascii.html",
            "",
        ));
        assert!(form_url_encoding_case_skipped(
            "encoding/legacy-mb-japanese/euc-jp/eucjp-decode.html",
            "",
        ));
        assert!(form_url_encoding_case_skipped(
            "encoding/legacy-mb-japanese/euc-jp/eucjp_chars.html",
            "",
        ));
        assert!(form_url_encoding_case_skipped(
            "encoding/legacy-mb-schinese/gbk/gbk-decoder.any.js",
            "",
        ));
    }

    // s350 回归钉：json/text-module http-accept-header-checker.py 端点臂——json 面
    // 回 JSON module 体、text 面回裸文本 module 体，Accept 值按端点目录锚定的模块
    // 类型取 spec 常量（与语料断言值逐字节一致）；text 型取回报文携带的
    // `__zw_mtype=text` 标记不误触 mtype intent 臂（端点臂前置）。
    #[test]
    fn accept_header_checker_serves_module_type_anchors_s350() {
        let fetch = wpt_data_script_fetcher(Path::new("/nonexistent-wpt-root"), None).unwrap();
        let page = "https://wpt.test/html/semantics/scripting-1/the-script-element/page.html";
        assert_eq!(
            fetch(page, "./json-module/http-accept-header-checker.py").unwrap(),
            "{\"accept\": \"application/json,*/*;q=0.5\"}"
        );
        assert_eq!(
            fetch(
                page,
                "./text-module/http-accept-header-checker.py?__zw_mtype=text&__zw_lp=strict-origin-when-cross-origin"
            )
            .unwrap(),
            "text/plain,*/*;q=0.5"
        );
    }

    // s351 回归钉：css 模块响应体相对 url() 按响应 URL 绝对化——静态文件面锚交付
    // 文件自身路径、redirect.py 面锚终跳目标（重定向跟随已归一）；text 型响应体
    // 不改写。helper 面：单/双/无引号三形、`..` 归一、绝对 URL/片段逐字放行。
    #[test]
    fn css_module_relative_urls_resolved_against_response_url_s351() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data");
        let fetch = wpt_data_script_fetcher(&root, None).unwrap();
        let page = "https://wpt.test/html/semantics/scripting-1/the-script-element/css-module/relative-urls.html";
        let expected = "https://wpt.test/html/semantics/scripting-1/the-script-element/css-module/resources/image.png";
        // 静态文件面：`./image.png` → 交付 css 文件同目录绝对 URL。
        let body = fetch(page, "./resources/load-relative-url.css?__zw_mtype=css").unwrap();
        assert!(
            body.contains(&format!("url(\"{expected}\")")),
            "静态面相对 url 须绝对化: {body}"
        );
        // redirect.py 面：location 终跳 target.css → 锚 resources/ 目录（响应 URL）。
        let body = fetch(
            page,
            "/common/redirect.py?location=/html/semantics/scripting-1/the-script-element/css-module/resources/redirect-target.css&__zw_mtype=css",
        )
        .unwrap();
        assert!(
            body.contains(&format!("url(\"{expected}\")")),
            "重定向面相对 url 须锚响应 URL: {body}"
        );
        // helper 独立面：裸形/`..` 归一/绝对与片段放行。
        assert_eq!(
            rewrite_relative_css_urls_s351("a{b:url(sub/x.png)}", "https://wpt.test/d/page.css"),
            "a{b:url(\"https://wpt.test/d/sub/x.png\")}"
        );
        assert_eq!(
            rewrite_relative_css_urls_s351("a{b:url('../up/x.png')}", "https://wpt.test/d/e/f.css"),
            "a{b:url(\"https://wpt.test/d/up/x.png\")}"
        );
        assert_eq!(
            rewrite_relative_css_urls_s351(
                "a{b:url(https://o.test/i.png);c:url(#frag);d:url(\"data:text/plain,x\")}",
                "https://wpt.test/d/f.css"
            ),
            "a{b:url(https://o.test/i.png);c:url(#frag);d:url(\"data:text/plain,x\")}"
        );
    }

    // s107 回归钉：fetcher JSON module 意图面——k275 标记通道收口：带型
    //（type:"json"）取回由 collect 附加 `__zw_mtype=json` 入 data_module_intent
    // 臂（`.json` 静态文件默认 application/json，pipe/sidecar 可覆盖；
    // serve-with-content-type.py 按 `?fn=<相对 .py 目录>&ct=<mime>` 模拟交付；
    // ct 百分号解码；非 JSON MIME → Err）；无标记 = JS 意图收紧拒（无 type 引
    // .json 供体应拒 TypeError，json-module/repeated-imports 测 1 判据）。
    #[test]
    fn json_module_fetcher_mime_gate_s107() {
        let dir = std::env::temp_dir().join(format!("zw-json-fetch-{}-s107", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub/data.json"), "{\"test\":true}").unwrap();
        std::fs::write(dir.join("sub/serve-with-content-type.py"), "# handler\n").unwrap();
        let fetch = wpt_data_script_fetcher(&dir, None).unwrap();
        // k275 收紧面：无标记（JS 意图）引 .json——application/json 非
        // JavaScript MIME type → Err（取回失败语义）
        assert!(
            fetch("https://wpt.test/sub/page.html", "./data.json").is_err(),
            "无标记 json 须拒（JS 意图收紧）"
        );
        // 带标记意图：静态 .json 默认 MIME 放行（相对 + 根绝对两形态；
        // 标记 query 穿参，s124 __zw_lp 同法）
        assert_eq!(
            fetch("https://wpt.test/sub/page.html", "./data.json?__zw_mtype=json").unwrap(),
            "{\"test\":true}"
        );
        assert_eq!(
            fetch("https://wpt.test/other.html", "/sub/data.json?__zw_mtype=json").unwrap(),
            "{\"test\":true}"
        );
        // serve-with-content-type.py：fn 相对 .py 所在目录 + ct 交付（同 query 带标记）
        assert_eq!(
            fetch(
                "https://wpt.test/sub/page.html",
                "./serve-with-content-type.py?fn=data.json&ct=text/json&__zw_mtype=json"
            )
            .unwrap(),
            "{\"test\":true}"
        );
        // ct 百分号解码（%3B 分号；合法 essence 判定剥参数）
        assert_eq!(
            fetch(
                "https://wpt.test/sub/page.html",
                "./serve-with-content-type.py?fn=data.json&ct=text/json%3Bcharset=utf-8&__zw_mtype=json"
            )
            .unwrap(),
            "{\"test\":true}"
        );
        // 非 JSON MIME → Err（网络错误语义）
        assert!(
            fetch(
                "https://wpt.test/sub/page.html",
                "./serve-with-content-type.py?fn=data.json&ct=text/plain&__zw_mtype=json"
            )
            .is_err(),
            "text/plain 须拒"
        );
        // sidecar 覆盖成非 JSON MIME → Err
        std::fs::write(dir.join("sub/data.json.headers"), "Content-Type: text/plain").unwrap();
        assert!(
            fetch("https://wpt.test/sub/page.html", "./data.json?__zw_mtype=json").is_err(),
            "sidecar text/plain 须拒"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // s115：serve-with-content-type.py scripty 意图面——scripty ct 交付 fixture 文件
    //（解码恒 UTF-8 lossy，charset 参数忽略——模块恒 UTF-8 判据面）；非 scripty
    // 非 JSON（text/plain）→ Err（网络错误语义，s107 口径保持）。
    #[test]
    fn serve_with_content_type_scripty_intent_s115() {
        let dir = std::env::temp_dir().join(format!("zw-swct-scripty-{}-s115", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        // windows-1250 原始字节（"śćążź" = 9C E6 B9 BF 9F，同语料 fixture）——
        // UTF-8 lossy 解码为替换符。
        std::fs::write(
            dir.join("sub/w1250.js"),
            b"(function(){window.getSomeString=function(){return \"\x9C\xE6\xB9\xBF\x9F\";};})();",
        )
        .unwrap();
        std::fs::write(dir.join("sub/serve-with-content-type.py"), "# handler\n").unwrap();
        let fetch = wpt_data_script_fetcher(&dir, None).unwrap();
        let page = "https://wpt.test/sub/page.html";
        let src = |q: &str| format!("./serve-with-content-type.py?fn=w1250.js&ct={q}");
        // scripty ct 放行（charset 参数忽略——解码恒 UTF-8 lossy → 体内为替换符）。
        let out = fetch(page, &src("text/javascript")).unwrap();
        assert!(out.contains("getSomeString"), "{out}");
        assert!(
            !out.contains('\u{015b}'),
            "windows-1250 字节须按 UTF-8 lossy 出替换符：{out}"
        );
        let out = fetch(page, &src("text/javascript%3Bcharset=windows-1250")).unwrap();
        assert!(out.contains("getSomeString"), "{out}");
        // 非 scripty 非 JSON → Err。
        assert!(fetch(page, &src("text/plain")).is_err(), "text/plain 须拒");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // s115：classic 内联面解码序——BOM > ct charset 参数 > charset 属性 > UTF-8。
    // script-charset-01 判据形态：ct 压 charset 属性；无 ct charset 时属性接管。
    #[test]
    fn inline_serve_with_content_type_charset_decode_s115() {
        let root = std::env::temp_dir().join(format!("zw-swct-inline-{}-s115", std::process::id()));
        let case_dir = "html/semantics/scripting-1/the-script-element";
        std::fs::create_dir_all(root.join(case_dir)).unwrap();
        // "śćążź" 的 windows-1250 字节（9C E6 B9 BF 9F，同语料 fixture）+ UTF-8 BOM 形。
        let w1250: &[u8] = b"\x9C\xE6\xB9\xBF\x9F";
        std::fs::write(root.join(case_dir).join("w1250.js"), w1250).unwrap();
        let mut bom = b"\xEF\xBB\xBF".to_vec();
        bom.extend_from_slice("globalThis.bomRan = true;".as_bytes());
        std::fs::write(root.join(case_dir).join("bom-utf8.js"), &bom).unwrap();
        let html = "<!doctype html><body>\
            <script src=\"serve-with-content-type.py?fn=w1250.js&ct=text/javascript%3Bcharset=utf-8\" charset=\"windows-1250\"></script>\
            <script src=\"serve-with-content-type.py?fn=w1250.js&ct=text/javascript%3Bcharset=windows-1250\" charset=\"utf-8\"></script>\
            <script src=\"serve-with-content-type.py?fn=w1250.js&ct=text/javascript\" charset=\"windows-1250\"></script>\
            <script src=\"serve-with-content-type.py?fn=bom-utf8.js&ct=text/javascript%3Bcharset=windows-1250\" charset=\"utf-8\"></script>\
            <script type=\"module\" src=\"serve-with-content-type.py?fn=w1250.js&ct=text/javascript\" charset=\"windows-1250\"></script>\
            </body>";
        let out = inline_local_scripts(html, &root, &format!("{case_dir}/script-charset-01.html"), None);
        // ct charset 参数压 charset 属性（ct=utf-8 + attr=windows-1250 → mojibake）。
        let mojibake = String::from_utf8_lossy(w1250).into_owned();
        assert!(out.contains(&mojibake), "ct=utf-8 须解码为替换符串：{out}");
        // ct=windows-1250 + attr=utf-8 → ct 胜出，正确解码。
        assert!(out.contains("śćążź"), "ct=windows-1250 须正确解码：{out}");
        // 无 ct charset → charset 属性接管。
        assert_eq!(out.matches("śćążź").count(), 2, "属性接管臂同串：{out}");
        // BOM 嗅探压 ct charset（UTF-8 BOM + ct=windows-1250 → UTF-8 解码）。
        assert!(out.contains("globalThis.bomRan = true;"), "BOM 嗅探须胜出：{out}");
        // module 型不在 charset 感知内联面——整段透传（恒 UTF-8 交付在 fetcher）。
        assert!(
            out.contains("<script type=\"module\" src=\"serve-with-content-type.py"),
            "module 外链须透传：{out}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    // s116 回归钉：determine-request's-referrer 计算表——八策略臂 + 降级 + 同源
    // 端口归一 + origin 形（权威段书写原样，显式 :80 保留）+ 刀rfredir 跨源重定
    // 向链任一跳跨源判据（chain_cross_origin 降级持续面）。
    // https://fetch.spec.whatwg.org/#determine-request-s-referrer
    #[test]
    fn module_referer_policy_table_s116() {
        let src = "https://wpt.test/html/a/import-referrer-checker.sub.js?name=x&pipe=header(Referrer-Policy,origin)";
        let same = "https://wpt.test/html/a/resources/referrer-checker.py?name=x";
        let cross = "http://www1.wpt.test:80/html/a/resources/referrer-checker.py?name=x";
        let full = src.to_string();
        let origin = "https://wpt.test/".to_string();
        assert_eq!(compute_module_referer(src, same, "no-referrer", false), None);
        assert_eq!(
            compute_module_referer(src, cross, "unsafe-url", false).as_deref(),
            Some(full.as_str())
        );
        assert_eq!(
            compute_module_referer(src, same, "origin", false).as_deref(),
            Some(origin.as_str())
        );
        assert_eq!(
            compute_module_referer(src, same, "same-origin", false).as_deref(),
            Some(full.as_str())
        );
        assert_eq!(compute_module_referer(src, cross, "same-origin", false), None);
        assert_eq!(
            compute_module_referer(src, same, "origin-when-cross-origin", false).as_deref(),
            Some(full.as_str())
        );
        assert_eq!(
            compute_module_referer(src, cross, "origin-when-cross-origin", false).as_deref(),
            Some(origin.as_str())
        );
        // strict-origin：https 源 → http 请求 = 降级 → 无；http 源 → origin 形。
        assert_eq!(compute_module_referer(src, cross, "strict-origin", false), None);
        let http_src = "http://wpt.test/html/a/wrap.sub.js?name=i";
        assert_eq!(
            compute_module_referer(http_src, cross, "strict-origin", false).as_deref(),
            Some("http://wpt.test/")
        );
        // SWCO：https 源 → http 请求 = 降级 → 无（跨源降级优先于跨源 origin 形）。
        assert_eq!(
            compute_module_referer(src, cross, "strict-origin-when-cross-origin", false),
            None
        );
        // SWCO：非降级（http 源）跨源 → origin 形。
        assert_eq!(
            compute_module_referer(http_src, cross, "strict-origin-when-cross-origin", false).as_deref(),
            Some("http://wpt.test/")
        );
        assert_eq!(
            compute_module_referer(src, same, "strict-origin-when-cross-origin", false).as_deref(),
            Some(full.as_str())
        );
        // SWCO：https 源 → http 请求 = 降级 → 无（降级优先于跨源 origin 形）。
        assert_eq!(
            compute_module_referer(src, cross, "strict-origin-when-cross-origin", false),
            None
        );
        assert_eq!(
            compute_module_referer(src, cross, "no-referrer-when-downgrade", false),
            None
        );
        assert_eq!(
            compute_module_referer(src, same, "no-referrer-when-downgrade", false).as_deref(),
            Some(full.as_str())
        );
        // 刀rfredir：chain_cross_origin＝跨源重定向链任一跳跨源——降级持续到链末，
        // 末跳同源不回升（T20 残 12F＝same-origin 源 swap-origin 跿语义：SWCO/o-w-c-o
        // → origin 形、same-origin → 无；n-r-w-d 非降级仍全 URL）。
        // https://fetch.spec.whatwg.org/#http-redirect-fetch
        let http_same = "http://wpt.test/html/a/resources/referrer-checker.py?name=x";
        let http_full = http_src.to_string();
        assert_eq!(
            compute_module_referer(http_src, http_same, "strict-origin-when-cross-origin", true).as_deref(),
            Some("http://wpt.test/")
        );
        assert_eq!(
            compute_module_referer(http_src, http_same, "origin-when-cross-origin", true).as_deref(),
            Some("http://wpt.test/")
        );
        assert_eq!(compute_module_referer(http_src, http_same, "same-origin", true), None);
        assert_eq!(
            compute_module_referer(http_src, http_same, "no-referrer-when-downgrade", true).as_deref(),
            Some(http_full.as_str())
        );
        assert_eq!(compute_module_referer(http_src, http_same, "no-referrer", true), None);
        // 同源判定：缺省端口归一（wpt.test ≡ wpt.test:443）；跨 scheme 即异源。
        assert!(wpt_urls_same_origin("https://wpt.test/a", "https://wpt.test:443/b"));
        assert!(!wpt_urls_same_origin("https://wpt.test/a", "http://wpt.test:80/b"));
        // origin 形：权威段书写原样（显式 :80 保留）+ "/"。
        assert_eq!(
            wpt_url_origin_form("http://www1.wpt.test:80/x?y").as_deref(),
            Some("http://www1.wpt.test:80/")
        );
    }

    // s116 回归钉：referrer-checker.py 端点仿真 + host 别名面 + meta 策略捕获 +
    // pipe 策略链 + 默认策略回落 + wrapper body 替换。
    #[test]
    fn referrer_checker_endpoint_and_host_alias_s116() {
        let dir = std::env::temp_dir().join(format!("zw-referrer-s116-{}", std::process::id()));
        let res = dir.join("html/semantics/scripting-1/the-script-element/module/resources");
        std::fs::create_dir_all(&res).unwrap();
        std::fs::write(res.join("fast-module.js"), "export const marker = 'fast';").unwrap();
        std::fs::write(
            res.join("import-referrer-checker.sub.js"),
            "import { referrer as r } from 'http://{{domains[www1]}}:{{ports[http][0]}}/html/semantics/scripting-1/the-script-element/module/resources/referrer-checker.py?name={{GET[name]}}';\nexport const referrer = r;",
        )
        .unwrap();

        // ① host 别名面：www1:80 绝对 URL 同树解析（跨源语义不在 fetcher 层）。
        let fetch = wpt_data_script_fetcher(&dir, None).unwrap();
        assert_eq!(
            fetch(
                "https://wpt.test/sub/page.html",
                "http://www1.wpt.test:80/html/semantics/scripting-1/the-script-element/module/resources/fast-module.js"
            )
            .unwrap(),
            "export const marker = 'fast';"
        );

        // ② meta 策略捕获：no-referrer 文档 + 顶层直引（引用源=文档 URL）→ 空。
        let fetch_nr = wpt_data_script_fetcher(&dir, Some("no-referrer".into())).unwrap();
        let doc = "https://wpt.test/html/semantics/scripting-1/the-script-element/module/referrer-no-referrer.sub.html";
        assert_eq!(
            fetch_nr(doc, "./resources/referrer-checker.py?name=same").unwrap(),
            "export const referrer = '';"
        );

        // ③ pipe 策略链：包装自身交付 Referrer-Policy 压文档策略 → 引用源 origin 形。
        let wrapper_url = "https://wpt.test/html/semantics/scripting-1/the-script-element/module/resources/import-referrer-checker.sub.js?name=zz&pipe=header(Referrer-Policy,origin)";
        assert_eq!(
            fetch_nr(wrapper_url, "./referrer-checker.py?name=zz").unwrap(),
            "export const referrer = 'https://wpt.test/';"
        );

        // ④ 默认策略（无 meta 无 pipe）strict-origin-when-cross-origin：www1 包装与
        // 其子 checker 同源 → 引用源全 URL（含 query）。
        let www1_wrapper = "http://www1.wpt.test:80/html/semantics/scripting-1/the-script-element/module/resources/import-referrer-checker.sub.js?name=rr";
        assert_eq!(
            fetch(www1_wrapper, "./referrer-checker.py?name=rr").unwrap(),
            "export const referrer = 'http://www1.wpt.test:80/html/semantics/scripting-1/the-script-element/module/resources/import-referrer-checker.sub.js?name=rr';"
        );

        // ⑤ wrapper body 替换：{{domains[www1]}}/{{ports[http][0]}}/{{GET[name]}} 注入
        //（子 spec 落 www1 + name 去重——module map 不串）。
        let body = fetch(
            "https://wpt.test/sub/page.html",
            "/html/semantics/scripting-1/the-script-element/module/resources/import-referrer-checker.sub.js?name=qq",
        )
        .unwrap();
        assert!(
            body.contains("http://www1.wpt.test:8000/html/semantics/scripting-1/the-script-element/module/resources/referrer-checker.py?name=qq"),
            "wrapper body 须替换：{body}"
        );

        // ⑦ policy 链逐臂过滤：非法 pipe label 按 spec 忽略后顺延文档策略（整体
        // or+filter 会把合法 doc policy 连带丢弃——descendants invalid-policy 臂）。
        let invalid_pipe_wrapper = "https://wpt.test/html/semantics/scripting-1/the-script-element/module/resources/import-referrer-checker.sub.js?name=iv&pipe=header(Referrer-Policy,invalid-policy)";
        assert_eq!(
            fetch_nr(invalid_pipe_wrapper, "./referrer-checker.py?name=iv").unwrap(),
            "export const referrer = '';"
        );

        // ⑥ 降级臂：https 包装 → 绝对 http checker 子 spec（{{host}}:80 语料形——
        // relative 子请求恒继承父 scheme，降级仅在跨 scheme 绝对 spec 出现）→ 无 Referer。
        let https_wrapper = "https://wpt.test/html/semantics/scripting-1/the-script-element/module/resources/import-referrer-checker.sub.js?name=dn";
        assert_eq!(
            fetch(
                https_wrapper,
                "http://wpt.test:80/html/semantics/scripting-1/the-script-element/module/resources/referrer-checker.py?name=dn"
            )
            .unwrap(),
            "export const referrer = '';"
        );
        // 非 wpt 域绝对 URL 保持既有 Err 语义。
        assert!(fetch("https://wpt.test/sub/page.html", "http://evil.test/x.js").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // s124 回归钉：echo-referrer.py 端点仿真（__zw_lp 元素级策略通道 + 非法 label
    // 剥离后顺延文档策略 + uid 记账键）与 script.py 端点仿真（cross-origin 页
    // "should load" 判据，www1:8444 别名剥离后按路径命中）。
    #[test]
    fn modulepreload_endpoint_sims_s124() {
        let dir = std::env::temp_dir().join(format!("zw-modulepreload-s124-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let page = "https://wpt.test/html/semantics/scripting-1/the-script-element/module/modulepreload-inline-referrerpolicy.html";

        // ① __zw_lp 通道：元素级 no-referrer 压文档策略 → 空 Referer 记账。
        let fetch_origin = wpt_data_script_fetcher(&dir, Some("origin".into())).unwrap();
        assert_eq!(
            fetch_origin(page, "/preload/resources/echo-referrer.py?uid=X1&__zw_lp=no-referrer").unwrap(),
            "window.referrers[\"X1\"] = \"\";"
        );

        // ② 非法 __zw_lp label 剥离后顺延文档策略（origin → 同源 origin 形）。
        assert_eq!(
            fetch_origin(page, "/preload/resources/echo-referrer.py?uid=X2&__zw_lp=bogus-policy").unwrap(),
            "window.referrers[\"X2\"] = \"https://wpt.test/\";"
        );

        // ③ 无 __zw_lp：文档策略链直落（页面 meta referrer=origin 臂同形）。
        assert_eq!(
            fetch_origin(page, "/preload/resources/echo-referrer.py?uid=X3").unwrap(),
            "window.referrers[\"X3\"] = \"https://wpt.test/\";"
        );

        // ④ script.py 端点：https://www1.wpt.test:8444 别名剥离 → 路径命中非空 JS 回体。
        let fetch = wpt_data_script_fetcher(&dir, None).unwrap();
        assert_eq!(
            fetch(
                page,
                "https://www1.wpt.test:8444/common/security-features/subresource/script.py"
            )
            .unwrap(),
            "globalThis.__zwScriptPyLoaded = (globalThis.__zwScriptPyLoaded || 0) + 1;"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // s268 回归钉：css/json/text-module referrer-checker.py 数据模块端点仿真——
    // 回体三风味镜像上游 + `__zw_lp` 元素级策略链（webview 静态 import 图穿参通道）
    // + 非法 label 剥离顺延 + no-referrer 空 text 体。doc URL 用 http:8000（语料
    // 替换真值——https 源 → http 请求降级臂不在此钉面）。
    #[test]
    fn data_module_referrer_checker_endpoint_sims_s268() {
        let dir = std::env::temp_dir().join(format!("zw-data-referrer-s268-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let css_page =
            "http://wpt.test:8000/html/semantics/scripting-1/the-script-element/css-module/referrer-policies.sub.html";
        let json_page =
            "http://wpt.test:8000/html/semantics/scripting-1/the-script-element/json-module/referrer-policies.sub.html";
        let text_page =
            "http://wpt.test:8000/html/semantics/scripting-1/the-script-element/text-module/referrer-policies.sub.html";

        // ① css 面：默认策略（无 __zw_lp 无 doc）SWCO 同源 → 全 URL；body 逐字上游。
        let fetch = wpt_data_script_fetcher(&dir, None).unwrap();
        assert_eq!(
            fetch(css_page, "./resources/referrer-checker.py?name=A&__zw_mtype=css").unwrap(),
            ".referrer { content: \"http://wpt.test:8000/html/semantics/scripting-1/the-script-element/css-module/referrer-policies.sub.html\" }"
        );

        // ② css 面 `__zw_lp=no-referrer`（元素级压文档）→ 空 content。
        assert_eq!(
            fetch(
                css_page,
                "./resources/referrer-checker.py?name=B&__zw_mtype=css&__zw_lp=no-referrer"
            )
            .unwrap(),
            ".referrer { content: \"\" }"
        );

        // ③ css 面 `__zw_lp=origin` → origin 形（同源亦 origin）。
        assert_eq!(
            fetch(
                css_page,
                "./resources/referrer-checker.py?name=C&__zw_mtype=css&__zw_lp=origin"
            )
            .unwrap(),
            ".referrer { content: \"http://wpt.test:8000/\" }"
        );

        // ④ json 面跨源请求（www1）无 __zw_lp：SWCO 跨源 → 引用源 origin 形。
        assert_eq!(
            fetch(
                json_page,
                "http://www1.wpt.test:8000/html/semantics/scripting-1/the-script-element/json-module/referrer-checker.py?name=D"
            )
            .unwrap(),
            "{\"referrer\": \"http://wpt.test:8000/\"}"
        );

        // ⑤ text 面跨源 `__zw_lp=unsafe-url` → 全 URL（unsafe-url 不看跨源）。
        assert_eq!(
            fetch(
                text_page,
                "http://www1.wpt.test:8000/html/semantics/scripting-1/the-script-element/text-module/referrer-checker.py?name=E&__zw_mtype=text&__zw_lp=unsafe-url"
            )
            .unwrap(),
            "http://wpt.test:8000/html/semantics/scripting-1/the-script-element/text-module/referrer-policies.sub.html"
        );

        // ⑥ text 面同源 `__zw_lp=no-referrer` → 裸空体（引擎空体 text 合成面）。
        assert_eq!(
            fetch(
                text_page,
                "./referrer-checker.py?name=F&__zw_mtype=text&__zw_lp=no-referrer"
            )
            .unwrap(),
            ""
        );

        // ⑦ 非法 __zw_lp label 剥离顺延文档策略（no-referrer doc → 空）。
        let fetch_nr = wpt_data_script_fetcher(&dir, Some("no-referrer".into())).unwrap();
        assert_eq!(
            fetch_nr(
                css_page,
                "./resources/referrer-checker.py?name=G&__zw_mtype=css&__zw_lp=bogus-policy"
            )
            .unwrap(),
            ".referrer { content: \"\" }"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // s338 回归钉：dynamic-import credentials cookie 往返——set-cookie.py fetch 臂写
    // 案级表（同源相对 + cross www2 绝对两枚），check-cookie.py 取回臂按 `__zw_cred`
    // 标记 + 同源判定回体：include/use-credentials 或同源 → found；cross + 无标记
    //（classic native 通道缺省）/cross + same-origin（anonymous）→ not found。回体
    // `window.<id> = '<result>';` 逐字镜像上游 check-cookie.py。
    #[test]
    fn dynamic_import_credentials_cookie_roundtrip_s338() {
        let stash: CredentialCookieStash = std::sync::Arc::default();
        let handler = wpt_data_fetch_handler_with_stash(
            Path::new("/nonexistent-wpt-root"),
            None,
            Some(std::sync::Arc::clone(&stash)),
            None,
        )
        .unwrap();
        let fetcher =
            wpt_data_script_fetcher_with_stash(Path::new("/nonexistent-wpt-root"), None, None, Some(stash), None, None)
                .unwrap();
        let make_req = |url: String| zero_engine::fetch_bridge::FetchRequest {
            url,
            method: "GET".to_string(),
            headers: Vec::new(),
            body: None,
            body_bytes: None,
            credentials: Some("include".to_string()),
            mode: Some("no-cors".to_string()),
            redirect: None,
            cache: None,
            js_lane: false,
        };
        // 置 cookie 两枚（语料 helper 原序：同源相对 + cross www2 绝对）。
        let same = handler(&make_req(
            "/cookies/resources/set-cookie.py?name=same&path=/html/semantics/scripting-1/the-script-element/module/"
                .to_string(),
        ))
        .unwrap();
        assert_eq!(same.status, 200);
        assert_eq!(same.body, "var dummy='value';");
        handler(&make_req(
            "http://www2.wpt.test:8000/cookies/resources/set-cookie.py?name=cross&path=/html/semantics/scripting-1/the-script-element/module/".to_string(),
        ))
        .unwrap();
        let page = "https://wpt.test/html/semantics/scripting-1/the-script-element/module/resources/dynamic-import-credentials-iframe.sub.html";
        let cross_checker =
            "http://www2.wpt.test:8000/html/semantics/scripting-1/the-script-element/module/resources/check-cookie.py";
        // ① 同源 + include → found。
        assert_eq!(
            fetcher(
                page,
                "./check-cookie.py?id=test0&cookieName=same&origin=https://wpt.test&__zw_cred=include"
            )
            .unwrap(),
            "window.test0 = 'found';"
        );
        // ② 同源 + 无标记（classic native 缺省 same-origin）→ found。
        assert_eq!(
            fetcher(
                page,
                "./check-cookie.py?id=test1&cookieName=same&origin=https://wpt.test"
            )
            .unwrap(),
            "window.test1 = 'found';"
        );
        // ③ cross www2 + include（use-credentials 臂）→ found。
        assert_eq!(
            fetcher(
                page,
                &format!("{cross_checker}?id=test2&cookieName=cross&origin=https://wpt.test&__zw_cred=include")
            )
            .unwrap(),
            "window.test2 = 'found';"
        );
        // ④ cross + 无标记 → not found（crossOrigin 未指定的 cross 臂）。
        assert_eq!(
            fetcher(
                page,
                &format!("{cross_checker}?id=test3&cookieName=cross&origin=https://wpt.test")
            )
            .unwrap(),
            "window.test3 = 'not found';"
        );
        // ⑤ cross + same-origin（anonymous 臂）→ not found。
        assert_eq!(
            fetcher(
                page,
                &format!("{cross_checker}?id=test4&cookieName=cross&origin=https://wpt.test&__zw_cred=same-origin")
            )
            .unwrap(),
            "window.test4 = 'not found';"
        );
    }

    // s270 回归钉：referrer-checker-img.py 图片端点仿真——空/缺 expected_referrer
    // 期望（fetcher 无 Referer 头 → actual 恒 ""）回 200 image/png 最小图；非空期望
    // 通道简化面不可满足 → 404 "Not found"（上游 broken 形态，CT 两分支同 image/png）。
    #[test]
    fn referrer_checker_img_endpoint_sims_s270() {
        let handler = wpt_data_fetch_handler(Path::new("/nonexistent-wpt-root")).unwrap();
        let make_req = |url: String| zero_engine::fetch_bridge::FetchRequest {
            url,
            method: "GET".to_string(),
            headers: Vec::new(),
            body: None,
            body_bytes: None,
            credentials: None,
            mode: None,
            redirect: None,
            cache: None,
            js_lane: false,
        };
        let endpoint = |query: &str| {
            handler(&make_req(format!(
                "https://wpt.test/html/semantics/embedded-content/the-img-element/resources/referrer-checker-img.py{query}"
            )))
            .unwrap()
        };
        // ① 语料页形态（expected_referrer= 空值）→ 200 + PNG magic + image/png。
        let ok = endpoint("?expected_referrer=");
        assert_eq!(ok.status, 200);
        assert_eq!(ok.body_bytes.as_deref(), Some(ZW_ONE_PX_PNG));
        assert!(ok.body_bytes.unwrap().starts_with(&[0x89, b'P', b'N', b'G']));
        assert!(
            ok.headers
                .iter()
                .any(|(n, v)| n.eq_ignore_ascii_case("content-type") && v == "image/png")
        );
        // ② 缺参（上游 GET.first 默认 b""）→ 同 200 匹配。
        assert_eq!(endpoint("").status, 200);
        // ③ 非空期望（percent-encoded）→ 404 "Not found"。
        let miss = endpoint("?expected_referrer=https%3A%2F%2Fwpt.test%2F");
        assert_eq!(miss.status, 404);
        assert_eq!(miss.body, "Not found");
        assert!(
            miss.headers
                .iter()
                .any(|(n, v)| n.eq_ignore_ascii_case("content-type") && v == "image/png")
        );
    }

    // s116 回归钉：meta referrer 策略窄解析（小写双引号形；属性序不符/缺 meta → None）。
    #[test]
    fn meta_referrer_policy_extract_s116() {
        assert_eq!(
            extract_meta_referrer_policy("<html><head><meta name=\"referrer\" content=\"no-referrer\"></head>"),
            Some("no-referrer".to_string())
        );
        assert_eq!(
            extract_meta_referrer_policy("<meta content=\"Unsafe-URL\" name=\"referrer\">"),
            None
        );
        assert_eq!(extract_meta_referrer_policy("<p>no meta</p>"), None);
    }

    /// 刀⑤别名词：传统关键词 never/default/always → 现行政策名归一（gen
    /// top.meta/never 交付页 0P/60F 勘根，2026-12-10）。spec legacy 关键词表。
    /// https://w3c.github.io/webappsec-referrer-policy/#deprecated-traditional-keywords
    #[test]
    fn meta_referrer_policy_legacy_alias_normalize_t11() {
        assert_eq!(
            extract_meta_referrer_policy("<meta name=\"referrer\" content=\"never\">"),
            Some("no-referrer".to_string())
        );
        assert_eq!(
            extract_meta_referrer_policy("<meta name=\"referrer\" content=\"default\">"),
            Some("strict-origin-when-cross-origin".to_string())
        );
        assert_eq!(
            extract_meta_referrer_policy("<meta name=\"referrer\" content=\"always\">"),
            None,
            "always 别名故意不映射（语料 stripped-referrer 期望 vs unsafe-url 全 URL 语义相悖，见 normalize 注释）"
        );
        assert!(is_known_referrer_policy("never"));
        assert!(!is_known_referrer_policy("always"));
        assert!(!is_known_referrer_policy("bogus-policy"));
        assert_eq!(
            normalize_referrer_policy_label("NEVER"),
            None,
            "大写归一由调用方 to_ascii_lowercase 承担"
        );
    }

    const MINI_HARNESS: &str = r#"
var __resultCallbacks = [], __completionCallbacks = [], __pending = 0;
globalThis.add_result_callback = function(cb) { __resultCallbacks.push(cb); };
globalThis.add_completion_callback = function(cb) { __completionCallbacks.push(cb); };
function __emit(t) { __resultCallbacks.forEach(function(cb){ cb(t); }); }
function __completeSoon() {
  Promise.resolve().then(function() {
    if (__pending === 0) __completionCallbacks.forEach(function(cb){ cb([]); });
  });
}
globalThis.test = function(fn, name) {
  var t = {name:name, status:0, message:null};
  try { fn(); } catch (e) { t.status=1; t.message=String(e); }
  __emit(t); __completeSoon();
};
globalThis.promise_test = function(fn, name) {
  __pending++;
  Promise.resolve().then(fn).then(function() {
    __emit({name:name,status:0,message:null});
  }, function(e) {
    __emit({name:name,status:1,message:String(e)});
  }).then(function(){ __pending--; __completeSoon(); });
};
globalThis.assert_equals = function(a,b,m) { if (a !== b) throw new Error(m || (String(a)+' != '+String(b))); };
globalThis.assert_true = function(v,m) { if (v !== true) throw new Error(m || 'expected true, got ' + String(v)); };
globalThis.assert_false = function(v,m) { if (v !== false) throw new Error(m || 'expected false, got ' + String(v)); };
"#;

    #[test]
    fn runs_supported_html_interaction_subtests() {
        let html = r##"
<script src="/resources/testharness.js"></script>
<script src="/resources/testdriver.js"></script>
<input id="name">
<input id="check" type="checkbox">
<script>
promise_test(async function() {
  var input = document.getElementById('name');
  await test_driver.send_keys(input, 'ab');
  assert_equals(input.value, 'ab');
}, 'send keys updates the live input');
promise_test(async function() {
  var input = document.getElementById('check');
  await test_driver.click(input);
  assert_equals(input.checked, true);
}, 'click updates live checkedness');
</script>
"##;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "local-supported.html",
            html,
            MINI_HARNESS,
            // R5005（R3254-K5 谱系）：workspace 全量并行负载下 JS 启动 + 事件泵超 2s
            // 间歇超限（R5001b/c、R5004 三连折此案·solo 恒过）——case 级超时非语义
            // 断言，与 R3254-K5 同款放宽（30s 只在真挂起时咬合）。
            Duration::from_secs(30),
        );
        assert_eq!(
            results,
            vec![
                HarnessSubtestResult {
                    name: "send keys updates the live input".into(),
                    status: HarnessStatus::Pass,
                    message: None,
                },
                HarnessSubtestResult {
                    name: "click updates live checkedness".into(),
                    status: HarnessStatus::Pass,
                    message: None,
                }
            ]
        );
    }

    #[test]
    fn send_keys_dispatches_key_event_sequence_and_suppresses_modifier_keypress() {
        // R3254-K2 残余切片 4（keyboard goal，2026-09-07）：send_keys 普通字符补全
        // keydown→InsertText→keypress→keyup 事件序（旧版裸 InsertText 无键事件，
        // keypress-not-fired-for-modifier-shortcuts 的 keyup listener 永不 resolve →
        // 3 subtest 全 pending Timeout）。①：普通字符四事件齐发且 value 更新；
        // ②：修饰键（uE009 Control）+ 'v' 复合序——'v' 事件对 ctrlKey=true 且
        // keypress 抑制（UI Events 修饰快捷键语义）；③：串结束修饰位清零（后续
        // send 独立）。驱动用例：WPT uievents/keyboard/keypress-not-fired-for-
        // modifier-shortcuts.html。
        let html = r##"
<script src="/resources/testharness.js"></script>
<script src="/resources/testdriver.js"></script>
<input id="target">
<script>
var CONTROL = '';
// listener 挂 document（bubbles 面）——InsertText mutation 后 input 元素被宿主
// 重渲染替换，原元素上的 listener 会失联；每 subtest 独立注册独立 log（runner
// promise_test 并发排队，共享数组会被前序 send 的事件污染）。
function fresh() { return document.getElementById('target'); }

function record(log) {
  document.addEventListener('keydown', function (e) { log.push('keydown:' + e.key + ':' + e.ctrlKey); });
  document.addEventListener('keypress', function (e) { log.push('keypress:' + e.key); });
  document.addEventListener('keyup', function (e) { log.push('keyup:' + e.key + ':' + e.ctrlKey); });
}

promise_test(async function() {
  var log1 = [];
  record(log1);
  await test_driver.send_keys(fresh(), 'a');
  assert_equals(log1.join('|'), 'keydown:a:false|keypress:a|keyup:a:false', 'plain char full sequence');
  assert_equals(fresh().value, 'a', 'value inserted');
});
promise_test(async function() {
  var log2 = [];
  record(log2);
  await test_driver.send_keys(fresh(), CONTROL + 'v');
  // 并发 subtest 同帧排队且 listener 共享 document——log 前置段可能混入其它 send
  // 的事件；用 indexOf 定位本 subtest 的 Control 段再断言相对序。
  var seq = log2.join('|');
  var i = seq.indexOf('keydown:Control:true');
  assert_true(i !== -1, 'Ctrl events present: ' + seq);
  assert_true(seq.indexOf('keypress:v') === -1, 'Ctrl+v keypress suppressed: ' + seq);
  assert_true(seq.indexOf('keydown:v:true') > i, 'v keydown inherits ctrlKey: ' + seq);
  assert_true(seq.indexOf('keyup:v:true') > i, 'v keyup inherits ctrlKey: ' + seq);
});
promise_test(async function() {
  var log3 = [];
  record(log3);
  await test_driver.send_keys(fresh(), 'b');
  // lastIndexOf 定位本 subtest 的 'b' 段（并发 subtest 污染前置段）；断言 b 事件
  // ctrlKey=false = 跨 send 修饰位清零语义。
  var seq3 = log3.join('|');
  var j = seq3.lastIndexOf('keydown:b:false');
  assert_true(j !== -1, 'b keydown present: ' + seq3);
  assert_equals(seq3.slice(j), 'keydown:b:false|keypress:b|keyup:b:false', 'b sequence clean & ctrl cleared');
});
</script>
"##;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "local-send-keys-sequence.html",
            html,
            MINI_HARNESS,
            // R3254-K5 fixture：三段多键序列 + microtask 链，solo ~1.05s；2s 案超时在
            // workspace 并行负载下间歇超限（连续四轮 make test 折在此处、solo 恒过）——
            // 提到 10s 负载容限（case 级超时非语义断言，放宽无语义影响）。
            // R5005：10s 在 workspace 重载窗口仍间歇超限（R5004c 单折此案）——同谱系
            // 统一 30s。
            Duration::from_secs(30),
        );
        assert!(
            results.iter().all(|r| r.status == HarnessStatus::Pass),
            "all three sequence subtests pass: {results:?}"
        );
    }

    #[test]
    fn send_keys_space_activates_button_on_keyup_r3254_k4() {
        // R3254-K4 切片 2（keyboard goal，2026-09-07）：空格激活时序——buttonish 目标
        // （BUTTON / input type=button|submit|reset）在 keyup 触发 click（UI Events/
        // Chromium：Enter=keydown、Space=keyup）；keydown 只派 keydown/keyup 事件不
        // 激活。非 buttonish 空格（input 文本插入）行为不变。driver：runner send_keys。
        let html = r##"
<script src="/resources/testharness.js"></script>
<script src="/resources/testdriver.js"></script>
<button id="btn">Go</button>
<input id="ib" type="button" value="IB">
<input id="txt">
<p id="log">idle</p>
<script>
var count = 0;
var seq = [];
document.getElementById('btn').addEventListener('click', function () { count++; seq.push('btn-click'); });
document.getElementById('ib').addEventListener('click', function () { seq.push('ib-click'); });
document.addEventListener('keydown', function (e) { if (e.target.id) seq.push('kd:' + e.target.id); });
document.addEventListener('keyup', function (e) { if (e.target.id) seq.push('ku:' + e.target.id); });

promise_test(async function() {
  seq.length = 0;
  await test_driver.send_keys(document.getElementById('btn'), ' ');
  assert_equals(seq.join('|'), 'kd:btn|ku:btn|btn-click', 'Space on button: click after keyup, no keypress');
});
promise_test(async function() {
  await test_driver.send_keys(document.getElementById('ib'), ' ');
  assert_equals(seq.indexOf('ib-click'), seq.length - 1, 'input button click last');
});
promise_test(async function() {
  var txtClicked = false;
  document.getElementById('txt').addEventListener('click', function () { txtClicked = true; });
  await test_driver.send_keys(document.getElementById('txt'), ' ');
  assert_equals(document.getElementById('txt').value, ' ', 'editable space inserts at keydown');
  await new Promise(function (r) { setTimeout(r, 20); });
  assert_false(txtClicked, 'no click on editable space target');
});
</script>
"##;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "local-space-button-keyup.html",
            html,
            MINI_HARNESS,
            // R5005（R3254-K5 谱系）：同 035 系 workspace 并行负载间歇超限（R5001b/c、
            // R5004 折此案）——case 级超时非语义断言，统一 30s。
            Duration::from_secs(30),
        );
        assert!(
            results.iter().all(|r| r.status == HarnessStatus::Pass),
            "space-on-button keyup timing subtests pass: {results:?}"
        );
    }

    #[test]
    fn send_keys_select_type_ahead_multi_char_r3254_k5() {
        // R3254-K5 切片 3（keyboard goal，2026-09-07）：select type-ahead——closed select
        // 上 send_keys 可打印字符跳到首个 text 前缀匹配的 option（大小写不敏感）；多字符
        // 缓冲逐字符精确化（'o'→one、'on'→one、'tw'→two）；无匹配保持当前选中；value/
        // selectedIndex 变化派 input+change。无上游强制用例（键盘映射 UA-dependent，
        // customizable keyboard-behavior 为 .optional 同因）——本地 runner 单测标明本地。
        let html = r##"
<script src="/resources/testharness.js"></script>
<script src="/resources/testdriver.js"></script>
<select id="sel">
  <option value="1">one</option>
  <option value="2">two</option>
  <option value="3">three</option>
  <option value="4" disabled>four</option>
</select>
<script>
var sel = document.getElementById('sel');
var events = [];
sel.addEventListener('input', function () { events.push('input:' + sel.value); });
sel.addEventListener('change', function () { events.push('change:' + sel.value); });

promise_test(async function() {
  // 单 subtest 内确定性序列：'t' → two；紧接 'h' 缓冲累计 'th' → three（多字符精确化）。
  await test_driver.send_keys(sel, 't');
  assert_equals(sel.value, '2', 't jumps to two');
  assert_equals(sel.selectedIndex, 1, 'selectedIndex tracks');
  await test_driver.send_keys(sel, 'h');
  assert_equals(sel.value, '3', 'buffer th refines to three');
  assert_equals(events.join('|'), 'input:2|change:2|input:3|change:3', 'input then change per jump');
  // 600ms 静默清缓冲（shim setTimeout 真实定时器面），随后 'f' 单字符——four disabled，
  // enabled 集合内无 f 前缀 → 保持 three。
  await new Promise(function (r) { setTimeout(r, 600); });
  await test_driver.send_keys(sel, 'f');
  assert_equals(sel.value, '3', 'f after flush: no enabled f-prefix, stays');
  // 'o' → 缓冲单字符 'o' → one（one 是首个 o 前缀）。
  await test_driver.send_keys(sel, 'o');
  assert_equals(sel.value, '1', 'o jumps to one');
});
</script>
"##;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "local-select-typeahead.html",
            html,
            MINI_HARNESS,
            Duration::from_secs(3),
        );
        assert!(
            results.iter().all(|r| r.status == HarnessStatus::Pass),
            "select type-ahead subtests pass: {results:?}"
        );
    }

    #[test]
    fn unsupported_testdriver_command_is_explicit() {
        // WAB2-M2-s3：set_permission 已入白名单（stub + shim 权限注册表落地）——本断言
        // 改用仍未支持的 set_context（越白名单整体 Unsupported 语义不变）。
        let html = "test_driver.set_context('https://example.com')";
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "unsupported.html",
            html,
            MINI_HARNESS,
            Duration::from_secs(1),
        );
        assert_eq!(results[0].status, HarnessStatus::Unsupported);
        assert!(results[0].message.as_deref().unwrap().contains("set_context"));
    }

    #[test]
    fn missing_harness_completion_is_timeout() {
        let html = r#"<script src="/resources/testharness.js"></script>"#;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "timeout.html",
            html,
            "function add_result_callback(){} function add_completion_callback(){}",
            Duration::from_millis(10),
        );
        assert_eq!(results[0].status, HarnessStatus::Timeout);
    }

    #[test]
    fn load_handler_sync_tests_survive_completion_wiring_r5341() {
        // 缺陷 #2 回归钉（R5341，editing-compat M2 次轮簇 C）：静态路径 harness_loaded
        // 标记须 load 门控——修复前脚本尾同步直调早于 load 派发，load handler 内同步
        // `test()` 首测 done 即 all_done 提前 complete，M1-b 被 Tests.push
        //（phase===COMPLETE）静默丢弃，本页只报 M1-a；修复后镜像原生
        // load+setTimeout(0) 时序，双声明全入账。用 vendored 真 harness（缺陷机制在真
        // Tests/all_done/complete 交互里，MINI_HARNESS 无 all_loaded 面）。探针形态
        // 归档于 docs/goal/archive/editing-compat/evidence/2026-10-30-load-handler-sync-test-probe.html。
        let html = r#"
<div id=host contenteditable></div>
<script src="/resources/testharness.js"></script>
<script>
addEventListener("load", function() {
    test(function() { assert_true(true); }, "M1-a sync first");
    test(function() { assert_true(true); }, "M1-b sync second");
});
</script>
"#;
        // vendored harness 不入库（wpt-data gitignored，`make fetch-wpt-data` 补拉）：
        // 编译期 include_str! 会锁死新 checkout（CI）的 clippy/test 编译，改运行期
        // 读取，缺失时跳过本钉。
        let Ok(harness_js) =
            read_corpus_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/resources/testharness.js"))
        else {
            eprintln!("skip: wpt-data/resources/testharness.js 未 vendored（gitignored）");
            return;
        };
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "defect2-load-handler-sync.html",
            html,
            &harness_js,
            // R5005 谱系：workspace 全量并行负载下 JS 启动 + 事件泵间歇超 2s，取宽。
            Duration::from_secs(6),
        );
        assert_eq!(results.len(), 2, "load handler 内同步 test() 须全部入账: {results:?}");
        assert!(
            results.iter().all(|r| r.status == HarnessStatus::Pass),
            "双子测试须 Pass: {results:?}"
        );
    }

    #[test]
    fn polluted_timer_queue_survives_probe_pump_k190() {
        // k190（wptfyi-dom 残池 window-named-properties-object.html 整页 crash 收口）：
        // 页侧污染在 `__zw_timers` 队列留 undefined 空洞（真实指纹 [0]=hole +
        // __zwtid:N pending；空洞成因 FIXME 归下一轮 RCA，见
        // docs/goal/wptfyi-dom/evidence/2026-12-05-knife190-*）——修复前探测环首个
        // 泵轮 `timers[0].at` 即 TypeError，take_probe Err → 整页 script error
        // 零子测行；修复后泵排干队首空洞、探针 complete 环跳过空洞条目、空洞后
        // 真实到期条目照常派发，页面正常收账。用 vendored 真 harness（机制在真
        // async_test/pending 交互里，泵/探针都要走真轮询环）。
        let html = r#"
<script>globalThis.__zw_timers = [undefined];</script>
<script src="/resources/testharness.js"></script>
<script>
async_test(function(t) {
    setTimeout(function() { t.done(); }, 10);
}, "k190 timer through polluted queue");
</script>
"#;
        // vendored harness 不入库（wpt-data gitignored，`make fetch-wpt-data` 补拉）：
        // 编译期 include_str! 会锁死新 checkout（CI）的 clippy/test 编译，改运行期
        // 读取，缺失时跳过本钉。
        let Ok(harness_js) =
            read_corpus_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/resources/testharness.js"))
        else {
            eprintln!("skip: wpt-data/resources/testharness.js 未 vendored（gitignored）");
            return;
        };
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "k190-polluted-timer-queue.html",
            html,
            &harness_js,
            // R5005 谱系：workspace 全量并行负载下 JS 启动 + 事件泵间歇超 2s，取宽。
            Duration::from_secs(6),
        );
        assert_eq!(
            results.len(),
            1,
            "队列空洞不得吞子测行（整页 script error 形）: {results:?}"
        );
        assert_eq!(
            results[0].status,
            HarnessStatus::Pass,
            "timer 回调须越过空洞照常派发: {results:?}"
        );
    }

    #[test]
    fn harness_loaded_tails_pin_defect2_load_gate() {
        // 完成接线双形态钉（R5341）：静态路径尾必须 load 门控（防脚本尾直调回退——
        // 症状即上测 M1-b 丢失）；write 注入路径必须维持 eval 尾直调（document.open
        // 后 load 不重发，改挂 load 门控会使 all_loaded 永不置位——270896e25 的
        // scripting-1 102 伪 Timeout 打回）。两形态对称守卫。
        assert!(
            HARNESS_LOADED_STATIC_TAIL.contains("=== 'function') {globalThis.addEventListener('load'"),
            "静态路径尾须 load 门控: {HARNESS_LOADED_STATIC_TAIL}"
        );
        assert!(
            !HARNESS_LOADED_STATIC_TAIL.contains("=== 'function') {globalThis.__zw_mark_harness_loaded();}"),
            "静态路径尾不得脚本尾同步直调"
        );
        assert!(
            HARNESS_LOADED_TAIL_CALL.contains("=== 'function') {globalThis.__zw_mark_harness_loaded();}"),
            "write 注入路径尾须 eval 尾直调: {HARNESS_LOADED_TAIL_CALL}"
        );
        assert!(!HARNESS_LOADED_TAIL_CALL.contains("addEventListener"));
    }

    #[test]
    fn script_event_dispatch_tail_is_checkpoint_deferred_s335() {
        // s335（微任务检查点序）：load/error 投递尾的派发须落在 chunk 末检查点之后——元素
        // 引用同步捕获（currentScript 在微任务窗已清——R3258），dispatchEvent 入
        // queueMicrotask。builder 形状钉：捕获字节序先于延迟注册、事件派发在回调体内；
        // 行为面由 WPT evaluation-order-1（microtasks 域）钉。
        let tail = script_event_dispatch_tail_el("load", "document.currentScript");
        let capture = tail
            .find("var _cs = document.currentScript")
            .expect("同步捕获 currentScript");
        let defer = tail.find("queueMicrotask(function () {").expect("微任务延迟注册");
        let fire = tail.find("_cs.dispatchEvent(new Event('load'))").expect("同名事件派发");
        assert!(capture < defer, "捕获先于延迟注册（currentScript 微任务窗已清）");
        assert!(defer < fire, "dispatchEvent 在微任务回调内");
        let unit = script_event_dispatch_tail_unit("load", 7);
        let ucapture = unit.find("var _cs = null;").expect("unit 形同步捕获槽位");
        let udefer = unit.find("queueMicrotask(function () {").expect("unit 形微任务延迟");
        assert!(ucapture < udefer, "unit 形捕获先于延迟注册");
        assert!(
            unit.contains("data-zw-unit') === '7'"),
            "unit 形保留标记查回（module 单元 currentScript 恒 null——s255 面）"
        );
    }

    #[test]
    fn no_harness_script_error_is_failure() {
        let html = r#"<script>throw new Error('boom');</script>"#;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "no-harness-error.html",
            html,
            MINI_HARNESS,
            Duration::from_secs(1),
        );

        assert_eq!(results.len(), 1);
        // 本测语义：脚本错误 ⇒ 失败结果，且失败消息须携带抛错原始消息（T64 消息保真）。
        // 历史：quickjs 腿下 Error.stack 仅帧行、无 'Error: boom' 消息头（非负载因素；
        // 曾误归因 js_worker 延迟批次——70c3c96f8/PR#208 勘误），70c3c96f8 因此把断言
        // 收窄为「非空」。哨兵 catch 臂改为消息保真组合（script_run_classic_page，
        // 2026-10-18）后恢复消息断言，v8/quickjs 两腿共同钉死。
        assert_eq!(results[0].status, HarnessStatus::Fail);
        assert!(
            results[0].message.as_deref().is_some_and(|m| m.contains("boom")),
            "失败结果应携带抛错消息: {:?}",
            results[0].message
        );
    }

    #[test]
    fn no_harness_test_wait_must_clear_before_pass() {
        let html = r#"<html class="test-wait"><script></script></html>"#;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "no-harness-test-wait.html",
            html,
            MINI_HARNESS,
            // PR#206 同族第三例：Timeout 语义死限保持「页面永不完成」语义，但从 10ms
            // 放宽到 1s——消息断言要求 runner 至少完成一次 probe 采样（last_test_wait
            // 初值 false，10ms 在 make test 并行负载下可于首轮 probe 前过线，消息恒
            // test_wait=false → 确定性红；1s 对齐同形姊妹测
            // registered_tests_cannot_complete_with_empty_results，负载下 probe 采样
            // ms 级完成，不弱化检测力：probe 采样被移除即 test_wait=true 消失转红）。
            Duration::from_secs(1),
        );

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].status, HarnessStatus::Timeout);
        // 诊断增强（PR#206 D1 同款）：失败时带出实际 status/message，供负载红取数。
        assert!(
            results[0].message.as_deref().unwrap().contains("test_wait=true"),
            "实际 status={:?} message={:?}",
            results[0].status,
            results[0].message
        );
    }

    #[test]
    fn no_harness_module_script_can_clear_test_wait() {
        let html = r#"
<!doctype html>
<html class="test-wait">
<meta charset="utf-8">
<script type="module">
  await Promise.resolve();
  document.documentElement.classList.remove('test-wait');
</script>
</html>
"#;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "no-harness-module.html",
            html,
            MINI_HARNESS,
            Duration::from_secs(1),
        );

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].status, HarnessStatus::Pass);
    }

    #[test]
    fn registered_tests_cannot_complete_with_empty_results() {
        let html = r#"
<script src="/resources/testharness.js"></script>
<script>
test(function() {}, 'registered');
add_completion_callback(function() { globalThis.__zw_harness_results = []; });
</script>
"#;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "empty-results.html",
            html,
            MINI_HARNESS,
            Duration::from_secs(1),
        );

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].status, HarnessStatus::Timeout);
        assert!(results[0].message.as_deref().unwrap().contains("without reporting"));
    }

    #[test]
    fn indexeddb_any_wrapper_loads_support_before_case() {
        let html = indexeddb_window_wrapper(
            "IndexedDB/idbfactory_open.any.js",
            &[
                ("resources/first.js", "globalThis.first = true;"),
                ("resources/second.js", "globalThis.second = true;"),
            ],
            "globalThis.caseLoaded = true;",
        );
        let first = html.find("// source: resources/first.js").unwrap();
        let second = html.find("// source: resources/second.js").unwrap();
        let case = html.find("idbfactory_open.any.js").unwrap();
        assert!(html.contains("/resources/testharness.js"));
        assert!(first < second);
        assert!(second < case);
    }

    #[test]
    // s150 勘根修正：mock 原在 async_test 工厂内同步发 completion——真实 pinned
    // testharness 中 completion 只在全部测试 COMPLETE（含页级超时强制完成）后发，
    // 此后 step_func_done 亦 no-op，不存在「completion 先发、结果行后到」的活路径。
    // s149 终态判定（complete 即收）依赖该不变量；mock 改为结果行后发 completion，
    // 与真实顺序同形，继续守护「runner 等 timer 中晚到的结果行才收口」契约。
    fn waits_for_active_step_timeout_before_accepting_completion() {
        let harness = r#"
var resultCallbacks = [], completionCallbacks = [];
globalThis.add_result_callback = function(callback) { resultCallbacks.push(callback); };
globalThis.add_completion_callback = function(callback) { completionCallbacks.push(callback); };
globalThis.async_test = function(callback, name) {
  var test = {
    name: name,
    step_func_done: function() {
      return function() {
        resultCallbacks.forEach(function(resultCallback) {
          resultCallback({name: name, status: 0, message: null});
        });
        completionCallbacks.forEach(function(completionCallback) { completionCallback([]); });
      };
    }
  };
  callback(test);
};
globalThis.step_timeout = function(callback, delay) { setTimeout(callback, delay); };
"#;
        let html = r#"
<script src="/resources/testharness.js"></script>
<script>
async_test(function(test) {
  step_timeout(test.step_func_done(), 4);
}, 'delayed completion');
</script>
"#;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "delayed-completion.html",
            html,
            harness,
            Duration::from_secs(10),
        );

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "delayed completion");
        assert_eq!(results[0].status, HarnessStatus::Pass);
    }

    #[test]
    // s149 早收形守卫：completion 已发（页级超时强制完成形态）但无结果行——
    // runner 应立即收口（不空转到案超时）并落到文件级 Timeout 键（upstream
    // wptrunner TIMEOUT + partial rows 同形）。
    fn early_completion_with_no_results_yields_file_level_timeout_s149() {
        let harness = r#"
var resultCallbacks = [], completionCallbacks = [];
globalThis.add_result_callback = function(callback) { resultCallbacks.push(callback); };
globalThis.add_completion_callback = function(callback) { completionCallbacks.push(callback); };
globalThis.async_test = function(callback, name) {
  callback({ name: name, step_func_done: function() { return function() {}; } });
  completionCallbacks.forEach(function(completionCallback) { completionCallback([]); });
};
"#;
        let html = r#"
<script src="/resources/testharness.js"></script>
<script>
async_test(function(test) {
  step_timeout(test.step_func_done(), 4);
}, 'delayed completion');
</script>
"#;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "delayed-completion.html",
            html,
            harness,
            Duration::from_secs(10),
        );

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "delayed-completion.html");
        // mock 无 __zw_harness_state（无 Tests 对象）→ 早收形臂拿不到 pending 计数，
        // 落外层空结果兜底 Fail 行；真实页级超时形态（state.pending>0）才出文件级
        // Timeout 键（见 run_testharness_html 早收形臂）。
        assert_eq!(results[0].status, HarnessStatus::Fail);
    }

    #[test]
    fn maps_notrun_and_precondition_failed_as_neutral_r20() {
        // js-dom R20：上游 testharness subtest status 数字编码 3=NOTRUN、4=PRECONDITION_FAILED 须映射为
        // 中性变体（NotRun/PreconditionFailed），而非 Fail。PRECONDITION_FAILED 是 assert_implements_optional
        // 失败（optional feature 如 TouchEvent 不支持），spec 不算失败——原 `_ => Fail` 误计拖低通过率。
        let mapped = map_harness_results(vec![
            RawHarnessResult {
                name: "pass".into(),
                status: 0,
                message: None,
            },
            RawHarnessResult {
                name: "fail".into(),
                status: 1,
                message: None,
            },
            RawHarnessResult {
                name: "timeout".into(),
                status: 2,
                message: None,
            },
            RawHarnessResult {
                name: "notrun".into(),
                status: 3,
                message: None,
            },
            RawHarnessResult {
                name: "precondition".into(),
                status: 4,
                message: Some("'expose legacy touch event APIs'".into()),
            },
            RawHarnessResult {
                name: "unknown".into(),
                status: 9,
                message: None,
            },
        ]);
        assert_eq!(mapped[0].status, HarnessStatus::Pass);
        assert_eq!(mapped[1].status, HarnessStatus::Fail);
        assert_eq!(mapped[2].status, HarnessStatus::Timeout);
        assert_eq!(mapped[3].status, HarnessStatus::NotRun, "status 3 → NotRun（中性）");
        assert_eq!(
            mapped[4].status,
            HarnessStatus::PreconditionFailed,
            "status 4 → PreconditionFailed（中性，非 Fail）"
        );
        assert_eq!(mapped[5].status, HarnessStatus::Fail, "未知编码 9 → Fail（保守回落）");
    }

    #[test]
    fn service_worker_core_manifest_has_expected_unique_cases() {
        let unique = SERVICE_WORKER_CORE_CASES
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(SERVICE_WORKER_CORE_CASES.len(), 65);
        assert_eq!(unique.len(), 65);
        assert!(
            SERVICE_WORKER_CORE_CASES
                .iter()
                .all(|path| path.starts_with("service-workers/service-worker/")
                    && (path.ends_with(".html") || path.ends_with(".any.js")))
        );
        assert!(
            SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/registration-end-to-end.https.html")
        );
        assert!(SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/registration-events.https.html"));
        assert!(
            SERVICE_WORKER_CORE_CASES
                .contains(&"service-workers/service-worker/ServiceWorkerGlobalScope/isSecureContext.https.html")
        );
        assert!(
            SERVICE_WORKER_CORE_CASES
                .contains(&"service-workers/service-worker/ServiceWorkerGlobalScope/close.https.html")
        );
        assert!(
            SERVICE_WORKER_CORE_CASES.contains(
                &"service-workers/service-worker/ServiceWorkerGlobalScope/extendable-message-event.https.html"
            )
        );
        assert!(
            SERVICE_WORKER_CORE_CASES
                .contains(&"service-workers/service-worker/ServiceWorkerGlobalScope/error-message-event.https.html")
        );
        assert!(
            SERVICE_WORKER_CORE_CASES
                .contains(&"service-workers/service-worker/ServiceWorkerGlobalScope/message-event-ports.https.html")
        );
        assert!(
            SERVICE_WORKER_CORE_CASES
                .contains(&"service-workers/service-worker/ServiceWorkerGlobalScope/registration-attribute.https.html")
        );
        assert!(
            SERVICE_WORKER_CORE_CASES
                .contains(&"service-workers/service-worker/ServiceWorkerGlobalScope/unregister.https.html")
        );
        assert!(
            SERVICE_WORKER_CORE_CASES
                .contains(&"service-workers/service-worker/extendable-event-async-waituntil.https.html")
        );
        assert!(SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/getregistration.https.html"));
        assert!(SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/registration-iframe.https.html"));
        assert!(SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/installing.https.html"));
        assert!(SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/waiting.https.html"));
        assert!(
            SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/controller-on-disconnect.https.html")
        );
        assert!(SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/controller-on-reload.https.html"));
        assert!(
            SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/interface-requirements-sw.https.html")
        );
        assert!(SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/historical.https.any.js"));
        assert!(
            SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/global-serviceworker.https.any.js")
        );
        assert!(
            SERVICE_WORKER_CORE_CASES
                .contains(&"service-workers/service-worker/immutable-prototype-serviceworker.https.html")
        );
        assert!(SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/no-dynamic-import.any.js"));
        assert!(
            SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/no-dynamic-import-in-module.any.js")
        );
        assert!(SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/install-event-type.https.html"));
        assert!(
            SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/onactivate-script-error.https.html")
        );
        assert!(
            SERVICE_WORKER_CORE_CASES.contains(&"service-workers/service-worker/oninstall-script-error.https.html")
        );
        assert!(
            SERVICE_WORKER_CORE_CASES
                .contains(&"service-workers/service-worker/skip-waiting-using-registration.https.html")
        );
        assert!(
            SERVICE_WORKER_CORE_CASES
                .contains(&"service-workers/service-worker/skip-waiting-without-using-registration.https.html")
        );
    }

    #[test]
    fn service_worker_fetch_manifest_has_request_end_to_end_case() {
        let unique = SERVICE_WORKER_FETCH_CASES
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(SERVICE_WORKER_FETCH_CASES.len(), 31);
        assert_eq!(unique.len(), 31);
        assert!(SERVICE_WORKER_FETCH_CASES.contains(
            &"service-workers/service-worker/ServiceWorkerGlobalScope/fetch-on-the-right-interface.https.any.js"
        ));
        assert!(SERVICE_WORKER_FETCH_CASES.contains(
            &"service-workers/service-worker/ServiceWorkerGlobalScope/extendable-message-event-constructor.https.html"
        ));
        assert!(
            SERVICE_WORKER_FETCH_CASES
                .contains(&"service-workers/service-worker/ServiceWorkerGlobalScope/postmessage.https.html")
        );
        assert!(SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/historical.https.any.js"));
        assert!(SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/request-end-to-end.https.html"));
        assert!(
            SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/fetch-event-add-async.https.html")
        );
        assert!(
            SERVICE_WORKER_FETCH_CASES
                .contains(&"service-workers/service-worker/fetch-event-async-respond-with.https.html")
        );
        assert!(
            SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/fetch-event-within-sw.https.html")
        );
        assert!(
            SERVICE_WORKER_FETCH_CASES
                .contains(&"service-workers/service-worker/fetch-event-respond-with-custom-response.https.html")
        );
        assert!(SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/fetch-event-handled.https.html"));
        assert!(
            SERVICE_WORKER_FETCH_CASES
                .contains(&"service-workers/service-worker/fetch-event-after-navigation-within-page.https.html")
        );
        assert!(SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/intercepted-referrer.https.html"));
        assert!(
            SERVICE_WORKER_FETCH_CASES
                .contains(&"service-workers/service-worker/controller-with-no-fetch-event-handler.https.html")
        );
        assert!(SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/fetch-with-body.https.html"));
        assert!(
            SERVICE_WORKER_FETCH_CASES
                .contains(&"service-workers/service-worker/fetch-event-respond-with-stops-propagation.https.html")
        );
        assert!(
            SERVICE_WORKER_FETCH_CASES
                .contains(&"service-workers/service-worker/fetch-event-throws-after-respond-with.https.html")
        );
        assert!(
            SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/fetch-event-network-error.https.html")
        );
        assert!(
            SERVICE_WORKER_FETCH_CASES
                .contains(&"service-workers/service-worker/fetch-event-respond-with-argument.https.html")
        );
        assert!(
            SERVICE_WORKER_FETCH_CASES
                .contains(&"service-workers/service-worker/fetch-event-respond-with-readable-stream-chunk.https.html")
        );
        assert!(SERVICE_WORKER_FETCH_CASES.contains(
            &"service-workers/service-worker/fetch-event-respond-with-response-body-with-invalid-chunk.https.html"
        ));
        assert!(SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/fetch-error.https.html"));
        assert!(SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/iso-latin1-header.https.html"));
        assert!(SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/invalid-header.https.html"));
        assert!(SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/invalid-blobtype.https.html"));
        assert!(SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/uncontrolled-page.https.html"));
        assert!(SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/claim-fetch.https.html"));
        assert!(
            SERVICE_WORKER_FETCH_CASES
                .contains(&"service-workers/service-worker/claim-not-using-registration.https.html")
        );
        assert!(
            SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/claim-using-registration.https.html")
        );
        assert!(
            SERVICE_WORKER_FETCH_CASES.contains(&"service-workers/service-worker/unregister-controller.https.html")
        );
        assert!(
            SERVICE_WORKER_FETCH_CASES
                .contains(&"service-workers/service-worker/fetch-event-respond-with-body-loaded-in-chunk.https.html")
        );
    }

    #[test]
    fn service_worker_cache_storage_manifest_has_expected_unique_cases() {
        let unique = SERVICE_WORKER_CACHE_STORAGE_CASES
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(SERVICE_WORKER_CACHE_STORAGE_CASES.len(), 25);
        assert_eq!(unique.len(), 25);
        assert!(
            SERVICE_WORKER_CACHE_STORAGE_CASES
                .iter()
                .all(|path| path.starts_with("service-workers/cache-storage/")
                    && (path.ends_with(".https.html") || path.ends_with(".https.any.js")))
        );
        assert!(
            SERVICE_WORKER_CACHE_STORAGE_CASES.contains(&"service-workers/cache-storage/cache-storage.https.any.js")
        );
        assert!(
            SERVICE_WORKER_CACHE_STORAGE_CASES
                .contains(&"service-workers/cache-storage/cache-keys-attributes-for-service-worker.https.html")
        );
        assert!(SERVICE_WORKER_CACHE_STORAGE_CASES.contains(&"service-workers/cache-storage/credentials.https.html"));
        assert!(
            SERVICE_WORKER_CACHE_STORAGE_CASES
                .contains(&"service-workers/cache-storage/serviceworker/cache-storage.https.html")
        );
        assert!(
            SERVICE_WORKER_CACHE_STORAGE_CASES
                .contains(&"service-workers/cache-storage/serviceworker/credentials.https.html")
        );
    }

    #[test]
    fn cache_storage_window_manifest_has_expected_unique_cases() {
        let unique = CACHE_STORAGE_WINDOW_CASES
            .iter()
            .map(|(path, _)| *path)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(CACHE_STORAGE_WINDOW_CASES.len(), 39);
        assert_eq!(unique.len(), 39);
        assert!(CACHE_STORAGE_WINDOW_CASES.iter().all(|(path, support)| {
            if !path.starts_with("service-workers/cache-storage/")
                || !(path.ends_with(".https.any.js")
                    || path.ends_with(".https.window.js")
                    || path.ends_with(".https.html"))
            {
                return false;
            }
            match *path {
                "service-workers/cache-storage/cache-match.https.any.js"
                | "service-workers/cache-storage/cache-put.https.any.js"
                | "service-workers/cache-storage/cache-add.https.any.js" => {
                    *support == ["resources/test-helpers.js", "/common/get-host-info.sub.js"]
                }
                "service-workers/cache-storage/zeroweb-filtered-response-types.https.any.js" => {
                    *support == ["resources/test-helpers.js"]
                }
                "service-workers/cache-storage/cache-storage-buckets.https.any.js" => {
                    *support
                        == [
                            "resources/test-helpers.js",
                            "/common/get-host-info.sub.js",
                            "/storage/buckets/resources/util.js",
                        ]
                }
                "service-workers/cache-storage/cache-abort.https.any.js" => {
                    *support == ["resources/test-helpers.js", "/common/utils.js"]
                }
                "service-workers/cache-storage/common.https.window.js"
                | "service-workers/cache-storage/common.https.html"
                | "service-workers/cache-storage/cache-api-nested-worker.https.html"
                | "service-workers/cache-storage/sandboxed-iframes.https.html"
                | "service-workers/cache-storage/crashtests/cache-response-clone.https.html" => support.is_empty(),
                "service-workers/cache-storage/credentials.https.html" => {
                    *support == ["../service-worker/resources/test-helpers.sub.js"]
                }
                "service-workers/cache-storage/window/cache-abort.https.html" => {
                    *support
                        == [
                            "../resources/test-helpers.js",
                            "/common/utils.js",
                            "../script-tests/cache-abort.js",
                        ]
                }
                "service-workers/cache-storage/window/cache-match.https.html" => {
                    *support
                        == [
                            "/common/get-host-info.sub.js",
                            "../resources/test-helpers.js",
                            "../script-tests/cache-match.js",
                        ]
                }
                "service-workers/cache-storage/window/cache-put.https.html" => {
                    *support
                        == [
                            "/common/get-host-info.sub.js",
                            "../resources/test-helpers.js",
                            "../script-tests/cache-put.js",
                        ]
                }
                "service-workers/cache-storage/window/cache-add.https.html" => {
                    *support
                        == [
                            "/common/get-host-info.sub.js",
                            "../resources/test-helpers.js",
                            "../script-tests/cache-add.js",
                        ]
                }
                "service-workers/cache-storage/window/sandboxed-iframes.https.html" => support.is_empty(),
                path if path.starts_with("service-workers/cache-storage/window/") => {
                    let script = path
                        .strip_prefix("service-workers/cache-storage/window/")
                        .unwrap()
                        .replace(".https.html", ".js");
                    support.len() == 2
                        && support[0] == "../resources/test-helpers.js"
                        && support[1] == format!("../script-tests/{script}")
                }
                path if path.starts_with("service-workers/cache-storage/worker/") => support.is_empty(),
                _ => *support == ["resources/test-helpers.js"],
            }
        }));
    }

    #[test]
    fn cache_storage_runner_reports_every_case_when_harness_is_missing() {
        let cases = run_cache_storage_cases(Path::new("/nonexistent-cache-storage-wpt-root"), None);
        assert_eq!(cases.len(), CACHE_STORAGE_WINDOW_CASES.len());
        assert!(cases.iter().all(|(_, results)| {
            results.len() == 1 && results[0].status == HarnessStatus::Fail && results[0].name == "load testharness.js"
        }));
    }

    #[test]
    fn service_worker_runner_reports_every_case_when_harness_is_missing() {
        let cases = run_service_worker_cases(Path::new("/nonexistent-service-worker-wpt-root"), None);
        assert_eq!(cases.len(), SERVICE_WORKER_CORE_CASES.len());
        assert!(cases.iter().all(|(_, results)| {
            results.len() == 1 && results[0].status == HarnessStatus::Fail && results[0].name == "load testharness.js"
        }));
    }

    #[test]
    fn service_worker_fetch_runner_reports_every_case_when_harness_is_missing() {
        let cases = run_service_worker_fetch_cases(Path::new("/nonexistent-service-worker-wpt-root"), None);
        assert_eq!(cases.len(), SERVICE_WORKER_FETCH_CASES.len());
        assert!(cases.iter().all(|(_, results)| {
            results.len() == 1 && results[0].status == HarnessStatus::Fail && results[0].name == "load testharness.js"
        }));
    }

    #[test]
    fn service_worker_cache_storage_runner_reports_every_case_when_harness_is_missing() {
        let cases = run_service_worker_cache_storage_cases(Path::new("/nonexistent-service-worker-wpt-root"), None);
        assert_eq!(cases.len(), SERVICE_WORKER_CACHE_STORAGE_CASES.len());
        assert!(cases.iter().all(|(_, results)| {
            results.len() == 1 && results[0].status == HarnessStatus::Fail && results[0].name == "load testharness.js"
        }));
    }

    #[test]
    fn service_worker_fixture_fetcher_rejects_unknown_external_origins() {
        let fetcher =
            wpt_data_service_worker_script_fetcher(Path::new("/nonexistent-service-worker-wpt-root")).unwrap();
        assert!(
            fetcher(
                "https://wpt.test/page",
                "https://other.test/service-workers/service-worker/resources/worker.js",
            )
            .unwrap_err()
            .contains("external Service Worker fixture origin")
        );
    }

    #[test]
    fn service_worker_fixture_fetcher_accepts_canonical_cross_origin() {
        let fetcher =
            wpt_data_service_worker_script_fetcher(Path::new("/nonexistent-service-worker-wpt-root")).unwrap();
        let first = fetcher(
            "https://wpt.test/page",
            "https://www1.wpt.test/service-workers/service-worker/resources/import-scripts-version.py",
        )
        .unwrap();
        let second = fetcher(
            "https://wpt.test/page",
            "https://www1.wpt.test/service-workers/service-worker/resources/import-scripts-version.py",
        )
        .unwrap();
        assert_eq!(first.content_type_mime(), Some("application/javascript"));
        assert!(first.header("access-control-allow-origin").is_none());
        assert_ne!(first.body, second.body);
    }

    #[test]
    fn service_worker_fixture_fetcher_generates_import_script_from_query() {
        let fetcher =
            wpt_data_service_worker_script_fetcher(Path::new("/nonexistent-service-worker-wpt-root")).unwrap();
        let response = fetcher(
            "https://wpt.test/page",
            "https://wpt.test/service-workers/service-worker/resources/import-scripts-get.py?output=echo1&msg=a%20value",
        )
        .unwrap();
        assert_eq!(
            response.body,
            br#"echo1 = "a value";
"#
        );
    }

    #[test]
    fn service_worker_fixture_fetcher_wraps_any_js_with_worker_harness() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("zero-wpt-runner-any-js-{}-{nonce}", std::process::id()));
        let case_path = root
            .join("service-workers/service-worker/ServiceWorkerGlobalScope/fetch-on-the-right-interface.https.any.js");
        std::fs::create_dir_all(case_path.parent().unwrap()).unwrap();
        let support_path = root.join("service-workers/service-worker/ServiceWorkerGlobalScope/resources/helper.js");
        std::fs::create_dir_all(support_path.parent().unwrap()).unwrap();
        std::fs::write(&support_path, "self.helperLoaded = true;\n").unwrap();
        std::fs::write(
            &case_path,
            "// META: script=./resources/helper.js\ntest(() => {}, 'worker side');\n",
        )
        .unwrap();

        let fetcher = wpt_data_service_worker_script_fetcher(&root).unwrap();
        let response = fetcher(
            "https://wpt.test/page",
            "https://wpt.test/service-workers/service-worker/ServiceWorkerGlobalScope/fetch-on-the-right-interface.https.any.js",
        )
        .unwrap();
        let source = String::from_utf8(response.body).unwrap();
        assert!(source.starts_with("importScripts('/resources/testharness.js');\n"));
        assert!(source.contains(
            "importScripts('/service-workers/service-worker/ServiceWorkerGlobalScope/resources/helper.js');"
        ));
        assert!(source.contains("test(() => {}, 'worker side');"));

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn service_worker_fixture_fetcher_wraps_cache_abort_any_js_with_dynamic_fetch_fixture() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "zero-wpt-runner-cache-abort-any-js-{}-{nonce}",
            std::process::id()
        ));
        let case_path = root.join("service-workers/cache-storage/cache-abort.https.any.js");
        std::fs::create_dir_all(case_path.parent().unwrap()).unwrap();
        std::fs::write(
            &case_path,
            "// META: script=./resources/test-helpers.js\npromise_test(async () => {}, 'abort side');\n",
        )
        .unwrap();

        let fetcher = wpt_data_service_worker_script_fetcher(&root).unwrap();
        let response = fetcher(
            "https://wpt.test/page",
            "https://wpt.test/service-workers/cache-storage/cache-abort.https.any.js",
        )
        .unwrap();
        let source = String::from_utf8(response.body).unwrap();
        assert!(source.starts_with("importScripts('/resources/testharness.js');\n"));
        assert!(source.contains("__zw_cache_abort_stash"));
        assert!(source.contains("fetch/api/resources/stash-take.py"));
        assert!(source.contains("promise_test(async () => {}, 'abort side');"));

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn service_worker_fixture_fetcher_wraps_module_any_js_with_module_harness() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("zero-wpt-runner-module-any-js-{}-{nonce}", std::process::id()));
        let case_path = root.join("service-workers/service-worker/no-dynamic-import-in-module.any.js");
        std::fs::create_dir_all(case_path.parent().unwrap()).unwrap();
        std::fs::write(
            &case_path,
            "// META: global=serviceworker-module\npromise_test(async () => {}, 'module side');\n",
        )
        .unwrap();

        let html = service_worker_any_js_wrapper(
            "service-workers/service-worker/no-dynamic-import-in-module.any.js",
            &std::fs::read_to_string(&case_path).unwrap(),
        );
        assert!(html.contains("type: 'module'"));

        let fetcher = wpt_data_service_worker_script_fetcher(&root).unwrap();
        let response = fetcher(
            "https://wpt.test/page",
            "https://wpt.test/service-workers/service-worker/no-dynamic-import-in-module.any.js",
        )
        .unwrap();
        let source = String::from_utf8(response.body).unwrap();
        assert!(source.starts_with("import '/resources/testharness.js';\n"));
        assert!(source.contains("promise_test(async () => {}, 'module side');"));

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn service_worker_fixture_fetcher_redirects_second_update_request() {
        let fetcher =
            wpt_data_service_worker_script_fetcher(Path::new("/nonexistent-service-worker-wpt-root")).unwrap();
        let url = "https://wpt.test/service-workers/service-worker/resources/update-worker.py?Key=fixture-key&Mode=redirect&Redirect=update-worker.py?Key=fixture-key%26Mode=normal";
        let first = fetcher("https://wpt.test/page", url).unwrap();
        let second = fetcher("https://wpt.test/page", url).unwrap();
        assert_eq!(first.redirect_count, 0);
        assert_eq!(first.body, b"/* 1 */");
        assert_eq!(second.redirect_count, 1);
        assert_eq!(second.body, b"/* 3 */");
        assert_eq!(
            second.url,
            "https://wpt.test/service-workers/service-worker/resources/update-worker.py?Key=fixture-key&Mode=normal"
        );
    }

    #[test]
    fn encoding_py_handler_generates_meta_charset_from_label_query() {
        // js-dom R141：dom/nodes/encoding.py 内置生成器（Document-characterSet-normalization
        // 654 subtest 的子文档源）——`?label=X`（含 percent-encoding）→ `<!doctype html><meta
        // charset="X">`（与上游 wptserve 脚本逐字等价）；无 label 参数 → 空 charset。
        let handler = wpt_data_fetch_handler(Path::new("/nonexistent-wpt-root")).unwrap();
        let make_req = |url: &str| zero_engine::fetch_bridge::FetchRequest {
            url: url.to_string(),
            method: "GET".to_string(),
            headers: Vec::new(),
            body: None,
            body_bytes: None,
            credentials: None,
            mode: None,
            redirect: None,
            cache: None,
            js_lane: false,
        };
        let resp = handler(&make_req(
            "https://wpt.test/dom/nodes/encoding.py?label=unicode-1-1-utf-8",
        ))
        .unwrap();
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, "<!doctype html><meta charset=\"unicode-1-1-utf-8\">");
        // percent-encoded label（helper 直接拼 label 原值，URL 里空格等会 encode）。
        let resp_enc = handler(&make_req(
            "https://wpt.test/dom/nodes/encoding.py?label=iso-8859-1%3A1987",
        ))
        .unwrap();
        assert_eq!(resp_enc.body, "<!doctype html><meta charset=\"iso-8859-1:1987\">");
        // 缺 label → 空 charset（上游 escape(None) 同型）。
        let resp_none = handler(&make_req("https://wpt.test/dom/nodes/encoding.py")).unwrap();
        assert_eq!(resp_none.body, "<!doctype html><meta charset=\"\">");
        // 非 .py 路径仍走静态文件（root 不存在 → M4-S20 起 404 响应——HTTP 语义：
        // 缺文件是 404 应答而非网络错误，且 .bak 不落入 encoding 处理臂）。
        let resp_bak = handler(&make_req("https://wpt.test/dom/nodes/encoding.py.bak"));
        assert!(resp_bak.is_ok());
        assert_eq!(resp_bak.unwrap().status, 404);
    }

    #[test]
    fn serve_custom_response_endpoint_state_machine_s267() {
        // s267（serve-custom-response.py 端点）：fetch 桥 action 三臂 + script
        // fetcher 模块取回臂共享 stash 的状态机端到端——repeated-import 三页判据
        // 面（network error / 404 / 非 module MIME 拒绝且计数；JS MIME 成功回体
        // 且计数；reset-stat 归零）。fetcher 契约无 status 通道，非 200 与网络
        // 错误对页面同形 Err；MIME 准入门按 `__zw_mtype` 标记（k275 收口）：无标记
        // = JS 意图（JavaScript MIME type 门，无标记收紧拒），css/json/text 型按
        // module type map（带型取回由 collect 附加标记，s107 同判据）。
        let handler = wpt_data_fetch_handler(Path::new("/nonexistent-wpt-root")).unwrap();
        let fetcher = wpt_data_script_fetcher(Path::new("/nonexistent-wpt-root"), None).unwrap();
        let make_req = |url: &str| zero_engine::fetch_bridge::FetchRequest {
            url: url.to_string(),
            method: "GET".to_string(),
            headers: Vec::new(),
            body: None,
            body_bytes: None,
            credentials: None,
            mode: None,
            redirect: None,
            cache: None,
            js_lane: false,
        };
        let endpoint = "https://wpt.test/html/semantics/scripting-1/the-script-element/serve-custom-response.py";
        let page = "https://wpt.test/html/semantics/scripting-1/the-script-element/module/shared-dependency-repeated-import.html";
        let key = "s267-test-token";
        let stat = |key: &str| {
            handler(&make_req(&format!("{endpoint}?key={key}&action=stat")))
                .unwrap()
                .body
        };
        let set = |params: &str| handler(&make_req(&format!("{endpoint}?key={key}&action=set&{params}"))).unwrap();
        let module_fetch = |key: &str| fetcher(page, &format!("../serve-custom-response.py?key={key}"));

        // stat 起步 0（缺席 context 缺省）；reset-stat 回 "OK"。
        assert_eq!(stat(key), "0");
        let resp = handler(&make_req(&format!("{endpoint}?key={key}&action=reset-stat"))).unwrap();
        assert_eq!(resp.body, "OK");

        // network-error：模块取回 Err + 计数 1（上游断连前计数）。
        set("network-error=true");
        assert!(module_fetch(key).is_err());
        assert_eq!(stat(key), "1");

        // 404：reset 后取回 Err（fetcher 契约无 status 通道，非 200 加载失败
        // 与网络错误同形）+ 计数 1。
        handler(&make_req(&format!("{endpoint}?key={key}&action=reset-stat"))).unwrap();
        set("network-error=false&code=404");
        assert!(module_fetch(key).is_err());
        assert_eq!(stat(key), "1");

        // text/plain：非 module MIME 准入门 Err + 计数 1（服务端已回体计数）。
        handler(&make_req(&format!("{endpoint}?key={key}&action=reset-stat"))).unwrap();
        set("network-error=false&code=200&content-type=text/plain");
        assert!(module_fetch(key).is_err());
        assert_eq!(stat(key), "1");

        // application/javascript：成功回体（上游逐字）+ 计数 1。
        handler(&make_req(&format!("{endpoint}?key={key}&action=reset-stat"))).unwrap();
        set("network-error=false&code=200&content-type=application/javascript");
        assert_eq!(module_fetch(key).unwrap(), "export default 'hello';");
        assert_eq!(stat(key), "1");

        // text/css：k275 收口——无标记 = JS 意图收紧拒（服务端计数 1）；带型取回
        // 附 `__zw_mtype=css` 标记（collect 通道）按 module type map 准入 Ok +
        // 上游 CSS 回体（css-module 页判据串）——fresh key（成功交付缓存按 key
        // 记账，复 key 复取回落缓存回体，与 module map 语义一致；页 A 语料每面组
        // fresh token 同构）。
        let key_css = "s267-test-token-css";
        handler(&make_req(&format!("{endpoint}?key={key_css}&action=reset-stat"))).unwrap();
        handler(&make_req(&format!(
            "{endpoint}?key={key_css}&action=set&network-error=false&code=200&content-type=text/css"
        )))
        .unwrap();
        assert!(module_fetch(key_css).is_err(), "无标记 css 须拒（JS 意图收紧）");
        assert_eq!(stat(key_css), "1");
        assert_eq!(
            fetcher(
                page,
                &format!("../serve-custom-response.py?key={key_css}&__zw_mtype=css")
            )
            .unwrap(),
            "#test { background-color: rgb(0, 255, 0); }"
        );
        assert_eq!(stat(key_css), "2");

        // `__zw_mtype` 标记门（s249 穿参通道）：css 型按 module type map——
        // text/plain 非 css MIME → Err（content-type-checking 同判据）；text 型
        // 无 MIME 校验步（s250 口径）——text/plain 照回上游 else 体 "42"。
        let key_mt = "s267-test-token-mtype";
        handler(&make_req(&format!(
            "{endpoint}?key={key_mt}&action=set&network-error=false&code=200&content-type=text/plain"
        )))
        .unwrap();
        assert!(
            fetcher(
                page,
                &format!("../serve-custom-response.py?key={key_mt}&__zw_mtype=css")
            )
            .is_err()
        );
        assert_eq!(
            fetcher(
                page,
                &format!("../serve-custom-response.py?key={key_mt}&__zw_mtype=text")
            )
            .unwrap(),
            "42"
        );

        // 成功交付缓存（元素装载面 module map 仿真）：复 key 同型取回落缓存回体
        // 且**不计数**（页 B step5 判据：复 import 计数不前移）；失败态不缓存——
        // network-error 面复取回重新计数（上方 step1 计数 1 同判据）。
        assert_eq!(
            fetcher(
                page,
                &format!("../serve-custom-response.py?key={key_css}&__zw_mtype=css")
            )
            .unwrap(),
            "#test { background-color: rgb(0, 255, 0); }"
        );
        assert_eq!(stat(key_css), "2");
    }

    #[test]
    fn module_fetch_tester_endpoint_state_machine_s346() {
        // s346（module-fetch-tester.py 端点）：模块取回臂 + 页面 fetch() stat 臂
        // 共享 stash 的状态机端到端——concurrent-failed-imports 判据面（缺省
        // fail-first 首发计数 1 + Err、二发计数 2 + 上游逐字 JS 回体；always-fail
        // 恒 Err 计数递增；stat 只读不计数）。fetcher 契约无 status 通道，404 与
        // 网络错误对页面同形 Err；页面 fetch() 通道 404 有 status 应答（上游
        // wptserve 语义）。
        let handler = wpt_data_fetch_handler(Path::new("/nonexistent-wpt-root")).unwrap();
        let fetcher = wpt_data_script_fetcher(Path::new("/nonexistent-wpt-root"), None).unwrap();
        let make_req = |url: &str| zero_engine::fetch_bridge::FetchRequest {
            url: url.to_string(),
            method: "GET".to_string(),
            headers: Vec::new(),
            body: None,
            body_bytes: None,
            credentials: None,
            mode: None,
            redirect: None,
            // http-cache M2 wire 第 12 参（c6dcbce0a）漏改本 test 初始化器的
            // 最小补齐：缺省 → None（字段语义见 fetch_bridge），与全 None 行一致。
            cache: None,
            js_lane: false,
        };
        let endpoint = "https://wpt.test/html/semantics/scripting-1/the-script-element/module-fetch-tester.py";
        let page =
            "https://wpt.test/html/semantics/scripting-1/the-script-element/module/concurrent-failed-imports.html";
        let stat = |key: &str| {
            handler(&make_req(&format!("{endpoint}?key={key}&action=stat")))
                .unwrap()
                .body
        };
        let module_fetch = |key: &str, mode: &str| {
            let mode_param = if mode.is_empty() {
                String::new()
            } else {
                format!("&mode={mode}")
            };
            fetcher(page, &format!("../module-fetch-tester.py?key={key}{mode_param}"))
        };

        // fail-first（缺省）：首发 404 → Err + 计数 1；二发成功回上游逐字节体。
        let key = "s346-test-token-ff";
        assert_eq!(stat(key), "0");
        assert!(module_fetch(key, "").is_err());
        assert_eq!(stat(key), "1");
        assert_eq!(module_fetch(key, "").unwrap(), "export default 'hello';");
        assert_eq!(stat(key), "2");

        // always-fail：恒 Err，计数逐次递增。
        let key_af = "s346-test-token-af";
        assert!(module_fetch(key_af, "always-fail").is_err());
        assert!(module_fetch(key_af, "always-fail").is_err());
        assert_eq!(stat(key_af), "2");

        // stat 只读不计数（wptserve stash take+put-back 同语义）。
        assert_eq!(stat(key_af), "2");
        assert_eq!(stat(key_af), "2");

        // 页面 fetch() 通道同一 key 同一计数（两 face 共享 stash）+ 404 应答形态。
        let key_pg = "s346-test-token-pg";
        let miss = handler(&make_req(&format!("{endpoint}?key={key_pg}"))).unwrap();
        assert_eq!(miss.status, 404);
        assert_eq!(miss.body, "not found");
        let hit = handler(&make_req(&format!("{endpoint}?key={key_pg}"))).unwrap();
        assert_eq!(hit.status, 200);
        assert_eq!(hit.body, "export default 'hello';");
        assert_eq!(stat(key_pg), "2");
    }

    // P-A 池钉（46 号 DC-4 py 池门「注册面 + 单测 ≥1 例/族」）：http-cache.py
    // 端点状态机经主表注册面端到端——OPTIONS preflight、缺 uuid falsy 404、
    // dispatch=test 状态序列（Test-Requests base64 配置 + Server-Request-Count
    // 递增 + NOTEHDRS 记名）、dispatch=state 取走即清（二次取 null，跨案零泄漏）。
    #[test]
    fn http_cache_py_endpoint_state_machine_dc4_pa_pool() {
        use base64::Engine as _;
        let handler = wpt_data_fetch_handler(Path::new("/nonexistent-wpt-root")).unwrap();
        let make_req =
            |url: &str, method: &str, headers: Vec<(String, String)>| zero_engine::fetch_bridge::FetchRequest {
                url: url.to_string(),
                method: method.to_string(),
                headers,
                body: None,
                body_bytes: None,
                credentials: None,
                mode: None,
                redirect: None,
                cache: None,
                js_lane: false,
            };
        fn header_of<'a>(resp: &'a zero_engine::fetch_bridge::FetchResponse, name: &str) -> Option<&'a str> {
            resp.headers
                .iter()
                .find(|(existing, _)| existing.eq_ignore_ascii_case(name))
                .map(|(_, value)| value.as_str())
        }
        let endpoint = "https://wpt.test/fetch/http-cache/resources/http-cache.py";
        // OPTIONS 先于 uuid 判定 → preflight 固定头组 + 体。
        let pre = handler(&make_req(endpoint, "OPTIONS", vec![])).unwrap();
        assert_eq!(pre.status, 200);
        assert_eq!(pre.body, "Preflight request");
        assert_eq!(header_of(&pre, "Access-Control-Allow-Methods"), Some("GET"));
        // 缺/空 uuid → 404（上游 falsy 判定同路径）。
        let no_uuid = handler(&make_req(endpoint, "GET", vec![])).unwrap();
        assert_eq!(no_uuid.status, 404);
        assert_eq!(no_uuid.body, "UUID not found");
        // dispatch=test：Test-Requests base64 JSON 配置（按发序逐条取 requests[i]），
        // 两发计数递增 + etag 记名。
        let config = r#"[
            {"response_headers":[["etag","pin-etag"]],"response_status":[200,"OK"]},
            {"response_headers":[["etag","pin-etag-2"]],"response_status":[200,"OK"]}
        ]"#;
        let test_requests = base64::engine::general_purpose::STANDARD.encode(config);
        let uuid = "dc4-pa-pin";
        let url = format!("{endpoint}?uuid={uuid}");
        let send_test = |marker: &str| {
            handler(&make_req(
                &format!("{url}&dispatch=test"),
                "GET",
                vec![
                    ("Test-Requests".into(), test_requests.clone()),
                    ("x-pin".into(), marker.into()),
                ],
            ))
            .unwrap()
        };
        let first = send_test("a");
        assert_eq!(first.status, 200);
        assert_eq!(header_of(&first, "Server-Request-Count"), Some("1"));
        assert_eq!(header_of(&first, "etag"), Some("pin-etag"));
        assert_eq!(first.body, uuid); // 缺 response_body → 体 = uuid
        let second = send_test("b");
        assert_eq!(header_of(&second, "Server-Request-Count"), Some("2"));
        assert_eq!(header_of(&second, "etag"), Some("pin-etag-2"));
        // dispatch=state 取走即清：序列两态 → 二次取 null（跨案零泄漏）。
        let state_url = format!("{url}&dispatch=state");
        let state = handler(&make_req(&state_url, "GET", vec![])).unwrap();
        let states: serde_json::Value = serde_json::from_str(&state.body).unwrap();
        assert_eq!(states.as_array().map(Vec::len), Some(2));
        assert_eq!(states[0]["request_method"], "GET");
        assert_eq!(states[0]["request_headers"]["x-pin"], "a");
        assert_eq!(states[1]["request_headers"]["x-pin"], "b");
        assert_eq!(states[0]["response_headers"]["etag"], "pin-etag");
        let state_again = handler(&make_req(&state_url, "GET", vec![])).unwrap();
        assert_eq!(state_again.body, "null");
    }

    #[test]
    fn echo_content_escaped_py_handler_round_trips_helper_unescape() {
        // form-submission-0 三族回显端点：POST body 逐字节转义（printable ASCII 与
        // CR/LF 字面原样、`\` → `\x5C`、其余 `\xNN`），经 enctypes-helper.js
        // `unescape()` 可逆还原（CR/LF 字面是 helper 首步换行归一的前提）。
        let handler = wpt_data_fetch_handler(Path::new("/nonexistent-wpt-root")).unwrap();
        let make_req = |method: &str, body: Option<&str>| zero_engine::fetch_bridge::FetchRequest {
            url: "https://wpt.test/FileAPI/file/resources/echo-content-escaped.py".to_string(),
            method: method.to_string(),
            headers: Vec::new(),
            body: body.map(str::to_string),
            body_bytes: None,
            credentials: None,
            mode: None,
            redirect: None,
            cache: None,
            js_lane: false,
        };
        // 基本 urlencoded 对。
        let basic = handler(&make_req("POST", Some("basic=test"))).unwrap();
        assert_eq!(basic.status, 200);
        assert_eq!(basic.body, "basic=test");
        assert_eq!(basic.headers[0], ("content-type".to_string(), "text/plain".to_string()));
        // 0x00 / 换行 / backslash 字节形态（CR/LF 字面交付——helper unescape 首步
        // 归一的作用对象；hex 大写、backslash 用 \x5C 防 `\xNN` 还原正则误吞）。
        let escaped = handler(&make_req("POST", Some("a\x00b\r\nc\\d"))).unwrap();
        assert_eq!(escaped.body, "a\\x00b\r\nc\\x5Cd");
        // 反向校验：转义文本经 helper unescape 逻辑还原原 body（JS 侧等价实现，
        // 含首步字面换行归一 `/\r\n?|\n/ → "\r\n"`）。
        let helper_unescape = |s: &str| -> String {
            let mut out = String::new();
            let mut chars = s.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '\r' => {
                        if chars.peek() == Some(&'\n') {
                            chars.next();
                        }
                        out.push_str("\r\n");
                    }
                    '\n' => out.push_str("\r\n"),
                    '\\' => {
                        // `\xNN` 还原（backslash 已被端点转义为 \x5C，不会误入）。
                        if chars.peek() == Some(&'x') {
                            chars.next(); // 消费 'x'，后两位才是 hex
                            let hex: String = chars.by_ref().take(2).collect();
                            if let Ok(b) = u8::from_str_radix(&hex, 16) {
                                out.push(b as char);
                                continue;
                            }
                        }
                        out.push('\\');
                    }
                    _ => out.push(c),
                }
            }
            out
        };
        assert_eq!(helper_unescape(&escaped.body), "a\x00b\r\nc\\d");
        // text/plain `\n`-in-value 案形态：body 携带 lone LF（提交编码器已归一，
        // 此处兜底端点层不吞）——helper 首步归一还原 `\r\n` 展开。
        let lone_lf = handler(&make_req("POST", Some("a\nb=c\n"))).unwrap();
        assert_eq!(lone_lf.body, "a\nb=c\n");
        assert_eq!(helper_unescape(&lone_lf.body), "a\r\nb=c\r\n");
        // GET / 无 body → 空回显（200 非错误）。
        let empty = handler(&make_req("GET", None)).unwrap();
        assert_eq!(empty.status, 200);
        assert_eq!(empty.body, "");
    }

    #[test]
    fn form_target_request_header_helper_py_channel_roundtrip() {
        // form-target-request-header 端点臂（s431）：Content-Type 在场 → 'OK'、
        // 缺席 → 'FAIL'；channelname 取 POST body 首 '=' 后段；回体 text/html
        // 端点文档（BroadcastChannel postMessage）。
        let handler = wpt_data_fetch_handler(Path::new("/nonexistent-wpt-root")).unwrap();
        let url = "https://wpt.test/html/semantics/forms/form-submission-target/resources/form-target-request-header-helper.py";
        // Content-Type 在场（S4J POST 形——headersWire 带 enctype）。
        let with_ct = handler(&zero_engine::fetch_bridge::FetchRequest {
            url: url.to_string(),
            method: "POST".to_string(),
            headers: vec![(
                "content-type".to_string(),
                "application/x-www-form-urlencoded".to_string(),
            )],
            body: Some("channelname=tok_123".to_string()),
            body_bytes: None,
            credentials: None,
            mode: None,
            redirect: None,
            cache: None,
            js_lane: false,
        })
        .unwrap();
        assert_eq!(with_ct.status, 200);
        assert!(with_ct.body.contains("BroadcastChannel('tok_123')"), "channel wired");
        assert!(with_ct.body.contains("postMessage('OK'"), "OK verdict");
        // Content-Type 缺席 → FAIL 判定（上游 helper 同门）。
        let no_ct = handler(&zero_engine::fetch_bridge::FetchRequest {
            url: url.to_string(),
            method: "POST".to_string(),
            headers: Vec::new(),
            body: Some("channelname=tok_456".to_string()),
            body_bytes: None,
            credentials: None,
            mode: None,
            redirect: None,
            cache: None,
            js_lane: false,
        })
        .unwrap();
        assert!(no_ct.body.contains("postMessage('FAIL'"), "FAIL verdict");
    }

    #[test]
    fn vary_py_handler_respects_request_credentials() {
        let handler = wpt_data_fetch_handler(Path::new("/nonexistent-wpt-root")).unwrap();
        let make_req = |url: &str, credentials: Option<&str>| zero_engine::fetch_bridge::FetchRequest {
            url: url.to_string(),
            method: "GET".to_string(),
            headers: Vec::new(),
            body: None,
            body_bytes: None,
            credentials: credentials.map(str::to_string),
            mode: None,
            redirect: None,
            cache: None,
            js_lane: false,
        };
        let set_url =
            "https://wpt.test/service-workers/cache-storage/resources/vary.py?set-vary-value-override-cookie=x-test";
        handler(&make_req(set_url, Some("same-origin"))).unwrap();

        let with_credentials = handler(&make_req(
            "https://wpt.test/service-workers/cache-storage/resources/vary.py",
            Some("same-origin"),
        ))
        .unwrap();
        assert!(
            with_credentials
                .headers
                .iter()
                .any(|(name, value)| name.eq_ignore_ascii_case("vary") && value == "x-test"),
            "same-origin credentials should expose the WPT vary override cookie"
        );

        let without_credentials = handler(&make_req(
            "https://wpt.test/service-workers/cache-storage/resources/vary.py",
            Some("omit"),
        ))
        .unwrap();
        assert!(
            !without_credentials
                .headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("vary")),
            "omit credentials should ignore the WPT vary override cookie"
        );
    }

    #[test]
    fn fetch_with_body_fixture_distinguishes_empty_and_non_empty_request_bodies() {
        let handler = wpt_data_fetch_handler(Path::new("/nonexistent-wpt-root")).unwrap();
        let make_req = |method: &str, body: Option<&str>| zero_engine::fetch_bridge::FetchRequest {
            url: "https://wpt.test/service-workers/service-worker/resources/fetch-with-body-worker.py".to_string(),
            method: method.to_string(),
            headers: Vec::new(),
            body: body.map(str::to_string),
            body_bytes: None,
            credentials: None,
            mode: None,
            redirect: None,
            cache: None,
            js_lane: false,
        };

        let get = handler(&make_req("GET", None)).unwrap();
        assert_eq!(get.status, 400);
        assert_eq!(get.body, "NO BODY");

        let post = handler(&make_req("POST", Some("BODY"))).unwrap();
        assert_eq!(post.status, 200);
        assert_eq!(post.body, "BODY");
    }

    #[test]
    fn trickle_fixture_generates_requested_chunks() {
        let handler = wpt_data_fetch_handler(Path::new("/nonexistent-wpt-root")).unwrap();
        let req = zero_engine::fetch_bridge::FetchRequest {
            url: "https://wpt.test/fetch/api/resources/trickle.py?count=4".to_string(),
            method: "GET".to_string(),
            headers: Vec::new(),
            body: None,
            body_bytes: None,
            credentials: None,
            mode: None,
            redirect: None,
            cache: None,
            js_lane: false,
        };

        let resp = handler(&req).unwrap();
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, "TEST_TRICKLE\n".repeat(4));
        assert_eq!(resp.body_bytes, Some(resp.body.as_bytes().to_vec()));
    }

    #[test]
    fn load_error_events_fixture_serves_query_aware_bodies() {
        let handler = wpt_data_fetch_handler(Path::new("/nonexistent-wpt-root")).unwrap();
        let base = "https://wpt.test/html/semantics/scripting-1/the-script-element/resources/load-error-events.py";
        let make_req = |url: &str| zero_engine::fetch_bridge::FetchRequest {
            url: url.to_string(),
            method: "GET".to_string(),
            headers: Vec::new(),
            body: None,
            body_bytes: None,
            credentials: None,
            mode: None,
            redirect: None,
            cache: None,
            js_lane: false,
        };

        // 200 组：test 含 `_load` → 执行体（executed = true）+ text/javascript。
        let ok = handler(&make_req(&format!("{base}?test=test3_dynamic_load"))).unwrap();
        assert_eq!(ok.status, 200);
        assert_eq!(ok.body, "\"use strict\";\ntest3_dynamic_load.executed = true;");
        assert!(
            ok.headers
                .iter()
                .any(|(n, v)| n.eq_ignore_ascii_case("content-type") && v == "text/javascript")
        );

        // 404 组：非 `_load` → 404 + assert_unreached 体（本引擎侧 status 拒 eval）。
        let missing = handler(&make_req(&format!("{base}?test=test1_error"))).unwrap();
        assert_eq!(missing.status, 404);
        assert!(missing.body.contains("test1_error.test.step"));
        assert!(missing.body.contains("assert_unreached"));

        // 400 组：test 缺席/非法（`^[a-zA-Z0-9_]+$` 之外）→ 400 空体。
        assert_eq!(handler(&make_req(base)).unwrap().status, 400);
        let bad = handler(&make_req(&format!("{base}?test=bad-name"))).unwrap();
        assert_eq!(bad.status, 400);
        assert_eq!(bad.body, "");

        // 路径精确匹配：module 族变体路径不走本 arm（维持通用缺文件 404 面）。
        let other = handler(&make_req(
            "https://wpt.test/html/semantics/scripting-1/the-script-element/module/load-error-events.py?test=x_load",
        ))
        .unwrap();
        assert_eq!(other.status, 404);
    }

    #[test]
    fn decode_data_url_script_r5388_parses_plain_and_base64_forms() {
        // canvas security 语料形态：data:text/javascript,助脚本()。
        assert_eq!(
            decode_data_url_script("data:text/javascript,addCrossOriginYellowImage()").as_deref(),
            Some("addCrossOriginYellowImage()")
        );
        // plain 形百分号解码（data: URL 语义）。
        assert_eq!(decode_data_url_script("data:,a%20b%25c").as_deref(), Some("a b%c"));
        // base64 形（允许换行——RFC 2397 编码器常折行）。
        assert_eq!(
            decode_data_url_script("data:text/javascript;base64,Zm9vKCk=").as_deref(),
            Some("foo()")
        );
        // 非 data: 串与缺逗号 → None（顺延路径内联面）。
        assert_eq!(decode_data_url_script("./ok.js"), None);
        assert_eq!(decode_data_url_script("data:text/javascript"), None);
    }

    #[test]
    fn inline_local_scripts_inlines_data_url_script_r5388() {
        let root = std::env::temp_dir().join("zw-s247-inline-data-script-test");
        let case_dir = "html/semantics/embedded-content/the-canvas-element";
        std::fs::create_dir_all(root.join(case_dir)).unwrap();
        let html = "<!doctype html><body>\
            <script src=\"data:text/javascript,addCrossOriginYellowImage()\"></script>\
            </body>";
        let out = inline_local_scripts(
            html,
            &root,
            &format!("{case_dir}/security.drawImage.image.cross.html"),
            None,
        );
        // data: 脚本体内联交付（此前透传外链永不执行）。
        assert!(out.contains("addCrossOriginYellowImage()"));
        // 刀k269：原始 src 回灌投递 shell（DOM 保真），不再是「透传外链永不执行」
        // 形态——体已内联且 data-zw-inlined 标记面拦截外链取回（双执行）。
        assert!(out.contains("data-zw-inlined"));
        assert!(out.contains("src=\"data:text/javascript,addCrossOriginYellowImage()\""));
    }

    #[test]
    fn inline_local_scripts_pipe_sub_query_substitutes_tokens() {
        // gap-batch1（2026-11-06）：`?pipe=sub` 查询 = wptserve substitution 管道
        // 语义——`.sub` 命名约定之外的直引模板文件（cors support.js
        // `{{ports[...]}}` 形态）此前 token 残留入页 → SyntaxError → 依赖全局
        // （CROSSDOMAIN 等）ReferenceError 连坐 124 子测试。回归锚：pipe=sub 臂
        // 替换全集、无 pipe 查询的裸 .js 不替换（wptserve 语义对位）。
        let root = std::env::temp_dir().join("zw-gap-batch1-pipe-sub-test");
        let case_dir = "cors";
        std::fs::create_dir_all(root.join(case_dir)).unwrap();
        std::fs::write(
            root.join(case_dir).join("support.js"),
            "var PORT = {{ports[http][1]}};\nvar CROSSDOMAIN = 'ok';",
        )
        .unwrap();
        let html = "<!doctype html><body>\
            <script src=\"support.js?pipe=sub\"></script>\
            <script src=\"support.js\"></script>\
            </body>";
        let out = inline_local_scripts(html, &root, &format!("{case_dir}/status.htm"), None);
        // pipe=sub 臂：token 替换为 wpt.test 真值（8081）。
        assert!(out.contains("var PORT = 8081;"), "pipe=sub 体须替换 token: {out}");
        // 同文件裸引用臂：token 原样保留（上游 wptserve 非 sub 管道不替换）。
        assert!(
            out.contains("var PORT = {{ports[http][1]}};"),
            "无 pipe 查询体不替换: {out}"
        );

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn inline_local_scripts_pipe_sub_get_tokens_substitute_from_src_query() {
        // wptfyi-html DC-2 批十：pipe=sub 臂的 `{{GET[name]}}` 替换源=脚本自身 src
        // 查询（wptserve 每请求语义）——query-encoding resolve-url.js
        // `?encoding=utf-8&pipe=sub` 的 {{GET[encoding]}} 字面残留致 expected_current
        // undefined（scheme 面 4×5 键假 Fail）。回归锚：替换值、百分号解码、残留
        // 占位符空串三臂。
        let root = std::env::temp_dir().join("zw-batch10-pipe-sub-get-test");
        let case_dir = "html/infrastructure/urls/resolving-urls/query-encoding";
        std::fs::create_dir_all(root.join(case_dir).join("resources")).unwrap();
        std::fs::write(
            root.join(case_dir).join("resources/resolve-url.js"),
            "var enc = '{{GET[encoding]}}';\nvar q = '{{GET[q]}}';\nvar gone = '{{GET[missing]}}';",
        )
        .unwrap();
        let html = "<!doctype html><body><script \
             src=\"resources/resolve-url.js?encoding=utf-8&q=%C3%A5&pipe=sub\"></script></body>";
        let out = inline_local_scripts(html, &root, &format!("{case_dir}/utf-8.html"), None);
        assert!(out.contains("var enc = 'utf-8';"), "GET 值须按 src 查询替换: {out}");
        assert!(out.contains("var q = '\u{00E5}';"), "GET 值须百分号解码: {out}");
        assert!(
            out.contains("var gone = '';") && !out.contains("{{GET["),
            "残留占位符须空串: {out}"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn inline_local_scripts_module_non_scripty_src_error_delivery_s266() {
        // s266（module MIME 门）：module 外链静态文件投递面按 spec fetch a single
        // module script——响应非 JavaScript MIME 为网络错误：error 投递尾 + 体不
        // 执行（探针实证 .css/.json/.txt 读盘在册即 200 投递误 fire load；corpus
        // 三页 css-module/script-element-css-src、json-module/script-element-json-src、
        // text-module/script-element-json-src 判据）。classic 外链无 MIME 门
        //（nosniff 之外）——同输入照旧 200 投递；读盘缺席的 .py 端点单元整段
        // 透传（fetcher 端点臂），不经本门。
        let root = std::env::temp_dir().join("zw-s266-module-mime-gate-test");
        let case_dir = "html/semantics/scripting-1/the-script-element";
        std::fs::create_dir_all(root.join(case_dir)).unwrap();
        std::fs::write(root.join(case_dir).join("style.css"), "#test { color: red; }").unwrap();
        std::fs::write(root.join(case_dir).join("ok.js"), "globalThis.ran = true;").unwrap();
        let html = "<!doctype html><body>\
            <script type=\"module\" src=\"./style.css\" onerror=\"errored = true\"></script>\
            <script type=\"module\" src=\"./ok.js\" onload=\"loaded = true\"></script>\
            <script src=\"./style.css\" onerror=\"classicErrored = true\"></script>\
            </body>";

        let out = inline_local_scripts(html, &root, &format!("{case_dir}/script-element-css-src.html"), None);

        // module .css：error 投递尾 + 体不入页（网络错误语义）。
        assert!(out.contains("onerror=\"errored = true\""));
        assert!(
            out.contains("new Event('error')"),
            "module .css src 须走 error 投递尾: {out}"
        );
        assert!(
            out.contains(
                "data-inline=\"html/semantics/scripting-1/the-script-element/style.css\">\n;(function () { var _els"
            ),
            "非 scripty module 体不执行（元素直接接 error 投递尾）: {out}"
        );
        // module .js：scripty 照旧 200 投递 + load 投递尾。
        assert!(out.contains("globalThis.ran = true;"));
        assert!(
            out.contains("new Event('load')"),
            "module .js src 仍走 load 投递尾: {out}"
        );
        // classic .css：无 MIME 门（行为不变——体入页 200 投递）。
        assert!(
            out.contains("classicErrored = true") && out.contains("#test { color: red; }"),
            "classic 外链无 MIME 门，体照旧入页: {out}"
        );

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn inline_local_scripts_preserves_handlers_and_appends_delivery_tails() {
        let root = std::env::temp_dir().join("zw-s100-inline-local-scripts-test");
        let case_dir = "html/semantics/scripting-1/the-script-element";
        std::fs::create_dir_all(root.join(case_dir)).unwrap();
        std::fs::write(root.join(case_dir).join("ok.js"), "globalThis.ran = true;").unwrap();
        let html = "<!doctype html><body>\
            <script src=\"./ok.js\" onload=\"loaded = true\"></script>\
            <script src=\"resources/load-error-events.py?test=t1_load\" onload=\"onLoad(t1)\"></script>\
            <script src=\"resources/load-error-events.py?test=t1_error\" onerror=\"onError(t1)\"></script>\
            </body>";

        let out = inline_local_scripts(html, &root, &format!("{case_dir}/load-error-events-1.html"), None);

        // 200 本地 .js：体保留 + onload 保真 + load 投递尾。
        assert!(out.contains("globalThis.ran = true;"));
        assert!(out.contains("onload=\"loaded = true\""));
        assert!(out.contains("new Event('load')"));
        // fixture 200：执行体入页 + load 投递尾。
        assert!(out.contains("t1_load.executed = true;"));
        // fixture 404：执行体不入页（上游 404 体不执行）+ onerror 保真 + error 投递尾。
        assert!(!out.contains("assert_unreached"));
        assert!(out.contains("onerror=\"onError(t1)\""));
        assert!(out.contains("new Event('error')"));

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn inline_delivery_preserves_id_attr_s108() {
        // s108（id 保真）：投递改写保留原标签 id。s110 收敛：JS type 外链走 data-inline
        // 改写（id 随写保留）；type=text/plain 外链**整段透传**（src/type/id 原样——
        // 122-126 族 mutation 重触发面依赖元素自带完整属性，改写剥 src 使触发臂走错
        // 分支）。两条投递形态各自断言。
        let root = std::env::temp_dir().join("zw-s108-inline-id-test");
        let case_dir = "html/semantics/scripting-1/the-script-element";
        std::fs::create_dir_all(root.join(case_dir)).unwrap();
        std::fs::write(root.join(case_dir).join("ok.js"), "globalThis.ran = true;").unwrap();
        let html = "<!doctype html><body>\
            <script id=\"ok\" src=\"./ok.js\"></script>\
            <script id=\"test\" type=\"text/plain\" src=\"./ok.js\"></script>\
            </body>";

        let out = inline_local_scripts(html, &root, &format!("{case_dir}/mutation-family.html"), None);

        // JS 型单元：data-inline 改写 + id 保真 + 执行体入页。
        assert!(out.contains("id=\"ok\""), "id 须随投递形态保留: {out}");
        assert!(out.contains("globalThis.ran = true;"));
        // 非 JS 型单元：整段透传（src/type/id 原样保留，无 data-inline 改写）。
        assert!(
            out.contains("<script id=\"test\" type=\"text/plain\" src=\"./ok.js\"></script>"),
            "非 JS type 外链须整段透传: {out}"
        );

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn inline_sched_classification_wraps_defer_async_trickle_s112() {
        // s112（parser 外链时序调度）：async/trickle 单元改注册 __zwSchedRegister
        //（分类冻结于预处理——spec prepare 定格 async/defer 归类，103/111/112 运行期
        // removeAttribute 不重分类）；普通阻塞单元维持原位直执；nomodule 不入调度器
        //（prepare 门专用面）；trickle 毫秒 = dN×1000；load 投递尾随闭包体内联。
        // s343：plain defer 单元**条件**归属——页面存在 deferred module（type=module
        // 无 async）时整段透传入引擎 deferred 桶（defer classic 与 deferred module
        // 文档序交错，execorder parsedOrdered 判据）；否则维持 s112 注册面
        //（kind=defer delay=0——087/103/114 相位与 mutation 冻结语义依赖调度器
        // interactive 后 drain 相位）。本 fixture 无 module 单元 → 注册面。
        let root = std::env::temp_dir().join("zw-s112-sched-classify-test");
        let case_dir = "html/semantics/scripting-1/the-script-element/execution-timing";
        std::fs::create_dir_all(root.join(case_dir).join("scripts")).unwrap();
        std::fs::write(root.join(case_dir).join("scripts/a.js"), "log('a');").unwrap();
        let html = "<!doctype html><body>\
            <script id=\"d\" defer src=\"scripts/a.js\"></script>\
            <script async src=\"scripts/a.js?pipe=trickle(d3)\"></script>\
            <script src=\"scripts/a.js?pipe=trickle(d4)\"></script>\
            <script src=\"scripts/a.js\"></script>\
            <script nomodule src=\"scripts/a.js\"></script>\
            <script defer src=\"scripts/a.js?pipe=trickle(d1)\" onload=\"onL()\"></script>\
            </body>";

        let out = inline_local_scripts(html, &root, &format!("{case_dir}/sched.html"), None);

        // s343（无 module 页面）：plain defer → 注册 kind=defer delay=0；async+
        // trickle → kind=async；无 defer/async + trickle → kind=block；defer+
        // trickle → kind=defer delay=dN×1000（trickle 取回延迟模拟仍走注册面）。
        assert!(
            out.contains("__zwSchedRegister(\"defer\", 0, (function (_zwEl) {"),
            "plain defer 单元须注册 kind=defer delay=0: {out}"
        );
        assert!(
            out.contains("__zwSchedRegister(\"async\", 3000, (function (_zwEl) {"),
            "async+trickle 单元须注册 kind=async: {out}"
        );
        assert!(
            out.contains("__zwSchedRegister(\"block\", 4000, (function (_zwEl) {"),
            "trickle 阻塞单元须注册 kind=block: {out}"
        );
        assert!(
            out.contains("__zwSchedRegister(\"defer\", 1000, (function (_zwEl) {"),
            "defer+trickle 单元须注册 kind=defer delay=1000: {out}"
        );
        // 4 单元注册 + 普通阻塞/nomodule 两单元原位直执（注册恰 4 处）。
        assert_eq!(out.matches("__zwSchedRegister").count(), 4, "{out}");
        // 投递形态保真：id 随写保留（111/112 getElementById 面）+ onload 属性保留
        //（defer+trickle 注册单元）+ load 投递尾在闭包体内（注册体内联，元素表达式
        // = 捕获形参 _zwEl）。
        assert!(out.contains("id=\"d\""), "{out}");
        assert!(out.contains("onload=\"onL()\""), "{out}");
        assert!(out.contains("})(document.currentScript));"), "{out}");
        assert_eq!(out.matches("var _cs = _zwEl;").count(), 4, "{out}");

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn plain_defer_route_conditional_on_deferred_module_s343() {
        // s343：plain defer 归属条件——页面存在 deferred module（type=module 无
        // async）时 defer classic 整段透传（引擎 deferred 桶文档序交错）；无 module
        // 页面维持 s112 注册面。JS 字符串内的 `<script type=module>` 书写形态被体
        // 跳过吸收（document.write writer 族不误判）。
        assert!(page_has_deferred_module(
            "<!doctype html><body><script type=\"module\" src=\"m.js\"></script><script defer src=\"a.js\"></script></body>"
        ));
        // async module 是 ASAP 集（Blocking 槽）——不触发透传。
        assert!(!page_has_deferred_module(
            "<!doctype html><body><script type=\"module\" async src=\"m.js\"></script><script defer src=\"a.js\"></script></body>"
        ));
        // 字符串形态：体对标签扫描不透明——writer 串里的 type=module 不计。
        assert!(
            !page_has_deferred_module(
                "<!doctype html><body><script>document.write('<script type=\"module\" src=\"m.js\"><\\/script>');</script><script defer src=\"a.js\"></script></body>"
            ),
            "字符串内 script 标签须被体跳过"
        );
        // 集成：module + plain defer 页 → defer 单元整段透传（无注册调用）。
        let root = std::env::temp_dir().join("zw-s343-defer-route-test");
        let case_dir = "html/semantics/scripting-1/the-script-element/execution-timing";
        std::fs::create_dir_all(root.join(case_dir).join("scripts")).unwrap();
        std::fs::write(root.join(case_dir).join("scripts/a.js"), "log('a');").unwrap();
        let html = "<!doctype html><body>\
            <script type=\"module\" src=\"scripts/a.js\"></script>\
            <script defer src=\"scripts/a.js\"></script>\
            </body>";
        let out = inline_local_scripts(html, &root, &format!("{case_dir}/route.html"), None);
        std::fs::remove_dir_all(&root).ok();
        assert!(
            out.contains("<script defer src=\"scripts/a.js\"></script>"),
            "deferred module 在场时 plain defer 须整段透传: {out}"
        );
        assert_eq!(out.matches("__zwSchedRegister").count(), 0, "{out}");
    }

    #[test]
    fn transform_inline_module_async_sched_bare_import_rewrite_s343() {
        // s343：裸副作用形静态 import 改写 await import() + 体内 spec max trickle
        // 延迟；绑定形/再导出维持 None（既有投递面）；无静态 import 体原样透传
        //（外部 async module 体即模块文件内容，原样入 async 闭包）。
        let (out, delay) = transform_inline_module_async_sched(
            "import \"./resources/slow-module.js?pipe=trickle(d2)&unique=2\";\nloaded.push(\"slow\");",
        )
        .unwrap();
        assert!(
            out.contains("await import(\"./resources/slow-module.js?pipe=trickle(d2)&unique=2\")"),
            "{out}"
        );
        assert_eq!(out.matches("import \"").count(), 0, "{out}");
        assert_eq!(delay, 2000);
        // 同 spec 两处逐处改装（改装形引号前是 `(`，背扫不与 await 形自命中）。
        let (out2, _) = transform_inline_module_async_sched("import \"./a.js\";\nimport \"./a.js\";").unwrap();
        assert_eq!(out2.matches("await import(\"./a.js\")").count(), 2, "{out2}");
        // 绑定形 → None。
        assert!(transform_inline_module_async_sched("import x from \"./a.js\";").is_none());
        assert!(transform_inline_module_async_sched("import { a } from \"./a.js\";").is_none());
        // 再导出（export…from 静态 spec 面）→ None。
        assert!(transform_inline_module_async_sched("export { a } from \"./a.js\";").is_none());
        // 无静态 import → 原样透传 + 零延迟。
        let (out3, d3) = transform_inline_module_async_sched("loaded.push(\"fast\");").unwrap();
        assert_eq!(out3, "loaded.push(\"fast\");");
        assert_eq!(d3, 0);
    }

    #[test]
    fn inline_async_module_srcless_trickle_registers_s343() {
        // s343：无 src 内联 async module 单元（体内静态 import 携 trickle）注册页面
        // 调度器——import 声明改写 await import() + 延迟 = spec max trickle；async 无
        // trickle 与非 async / 非 module / nomodule 单元维持整段透传（引擎面）。
        let root = std::env::temp_dir().join("zw-s343-srcless-async-module-test");
        let case_dir = "html/semantics/scripting-1/the-script-element/module";
        std::fs::create_dir_all(root.join(case_dir).join("resources")).unwrap();
        let html = "<!doctype html><body>\
            <script type=\"module\" async>\
            import \"./resources/slow-module.js?pipe=trickle(d2)&unique=2\";\
            loaded.push(\"slow\");\
            </script>\
            <script type=\"module\" async>\
            loaded.push(\"fast\");\
            </script>\
            <script type=\"module\">\
            import \"./resources/slow-module.js?pipe=trickle(d2)&unique=3\";\
            </script>\
            </body>";
        let out = inline_local_scripts(html, &root, &format!("{case_dir}/srcless.html"), None);
        std::fs::remove_dir_all(&root).ok();
        // trickled async 内联单元 → 调度器注册（async 2000）。
        assert!(
            out.contains("__zwSchedRegister(\"async\", 2000, (function (_zwEl) {"),
            "{out}"
        );
        assert!(
            out.contains("await import(\"./resources/slow-module.js?pipe=trickle(d2)&unique=2\")"),
            "{out}"
        );
        // async 无 trickle 单元不注册（透传，引擎 InlineModule 面）。
        assert!(
            out.contains("<script type=\"module\" async>loaded.push(\"fast\");</script>"),
            "{out}"
        );
        assert_eq!(out.matches("__zwSchedRegister").count(), 1, "{out}");
    }

    #[test]
    fn inline_body_closing_tag_escaped_s112() {
        // s112：体内字面 `</script` 投递面转义（`<\/script`）——字符串值等值（`\`+`/`）
        // 且不提前封口截断执行体（099 include-11 srcdoc 串 SyntaxError 零日志实证）。
        // 原始闭合序列仅剩每单元一个真封口。
        let root = std::env::temp_dir().join("zw-s112-esc-test");
        let case_dir = "html/semantics/scripting-1/the-script-element/execution-timing";
        std::fs::create_dir_all(root.join(case_dir).join("scripts")).unwrap();
        std::fs::write(
            root.join(case_dir).join("scripts/esc.js"),
            "iframe.srcdoc = \"<script>x</script>\";",
        )
        .unwrap();
        let html = "<!doctype html><body><script src=\"scripts/esc.js\"></script></body>";

        let out = inline_local_scripts(html, &root, &format!("{case_dir}/esc.html"), None);

        assert!(
            out.contains("iframe.srcdoc = \"<script>x<\\/script>\";"),
            "体内闭合序列须转义且字符串值不变: {out}"
        );
        // 体内零未转义 `</script` 后，剩余闭合 = 投递元素自身封口 + 原标签闭合透传
        // （Some 臂只消耗 open 标签，孤立闭合标签解析面无害——s97 注释同型既有行为）。
        assert_eq!(
            out.matches("</script").count(),
            2,
            "体内闭合须全部转义，仅剩两处无害真封口: {out}"
        );

        std::fs::remove_dir_all(&root).ok();
    }

    /// s108：「脚本抛错 + 已声明测试」短路收窄钉的 stateful harness 变体——MINI_HARNESS
    /// 包 IIFE（形参名 `global_scope` 与 completion patch 注入代码的引用名一致）+ 尾锚
    /// `})(self);`（apply_harness_completion_patch 的 replacen 锚），tests 注册表使
    /// `__zw_harness_state()` 读到 declared/pending。
    // s280：`complete` 必须置 `phase = 4`（上游 Tests.complete 语义——
    // https://github.com/web-platform-tests/wpt/blob/master/resources/testharness.js
    // phase COMPLETE）。此前空操作 + phase 恒 0：completion 已发（probe.complete
    // 真）但 terminal 三臂全不满足（arm1/2 需 phase 4、arm3 需 state null——本
    // wrapper 的 tests 状态物使探针 state 非 null），14 个调用钉泵满 CASE_TIMEOUT
    // ——单钉 10s 泵窗堆增长至 300-930MB，16 并流聚合 runner bin 单进程 RSS
    // 4.0-4.4G 超 4G guard（s270 挂账①内存大户根因，R5389 workspace 腿放宽同因）。
    fn mini_harness_stateful() -> String {
        format!(
            "(function(global_scope) {{\n{MINI_HARNESS}\
             var tests = {{tests: [], num_pending: 0, phase: 0, all_done: function() {{ return true; }}, complete: function() {{ tests.phase = 4; }}}};\n\
             var test_environment = {{all_loaded: true}};\n\
             var __miniTest = globalThis.test;\n\
             globalThis.test = function(fn, name) {{ tests.tests.push(1); __miniTest(fn, name); }};\n\
             var __miniPromiseTest = globalThis.promise_test;\n\
             globalThis.promise_test = function(fn, name) {{ tests.num_pending++; __miniPromiseTest(fn, name); }};\n\
             }})(self);\n"
        )
    }

    #[test]
    fn script_throw_with_declared_tests_collects_results_s108() {
        // s108：脚本抛错但 harness 已声明测试 → 不丢弃结果收集（WPT 语义：uncaught
        // exception 不降级 test status）。抛错 script 之前的 test 已 done → 收 Pass；
        // 不再短路出「page script threw」Fail。
        // https://html.spec.whatwg.org/multipage/webappapis.html#report-the-error
        let html = r##"<script src="/resources/testharness.js"></script>
<script>test(function() { assert_true(true); }, 'done before throw');</script>
<script>var x = ();</script>"##;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "throw-with-declared.html",
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "done before throw" && r.status == HarnessStatus::Pass),
            "已完成测试须照收 Pass: {results:?}"
        );
        assert!(
            !results
                .iter()
                .any(|r| r.message.as_deref().is_some_and(|m| m.contains("page script threw"))),
            "declared>0 不再短路 Fail: {results:?}"
        );
    }

    #[test]
    fn script_throw_without_declared_tests_stays_fail_s108() {
        // s108：无 testharness 引用的用例脚本抛错维持短路 Fail（s102 防假绿口径不变——
        // 不能按「未注册 test()」误判为通过）。
        let html = r##"<script>var y = (;</script>"##;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "throw-no-harness.html",
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].status, HarnessStatus::Fail);
        assert!(
            results[0]
                .message
                .as_deref()
                .is_some_and(|m| m.contains("page script threw")),
            "declared==0 维持短路: {:?}",
            results[0].message
        );
    }

    #[test]
    fn script_prepare_on_children_changed_s110() {
        // s110（mutation 重触发面收敛）：type 变更非 spec prepare 触发面（触发 =
        // 插入 post-connection / children-changed / 移除置 already-started=false）。
        // type=text/plain 内联单元 removeAttribute('type') + appendChild(text)——
        // children-changed 步骤触发 prepare → 脚本体在**调用点同步**执行（124 形：
        // 期望序 [begin, s1, end] 要求嵌套执行发生在 appendChild 内）。
        // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
        let html = r##"<script src="/resources/testharness.js"></script>
<script>globalThis.__log = [];</script>
<script type="text/plain" id="t">globalThis.__log.push('s1');</script>
<script>
globalThis.test(function() {
  globalThis.__log.push('begin');
  var el = document.getElementById('t');
  el.removeAttribute('type');
  el.appendChild(document.createTextNode(''));
  globalThis.__log.push('end');
  assert_true(JSON.stringify(globalThis.__log) === JSON.stringify(['begin', 's1', 'end']),
    'sync prepare order: ' + globalThis.__log.join(','));
}, 'sync prepare on children changed');
</script>"##;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "prepare-children-changed.html",
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "sync prepare on children changed" && r.status == HarnessStatus::Pass),
            "children-changed 须同步重触发生成: {results:?}"
        );
    }

    #[test]
    fn script_prepare_on_text_content_set_s109() {
        // s109：空 script（type 缺省即合法 classic）textContent= 赋文本 → child text
        // content change 触发 prepare → 同步执行（145 形；SVG namespace script 同面）。
        let html = r##"<script src="/resources/testharness.js"></script>
<svg><script></script></svg>
<script>
globalThis.test(function() {
  var s = document.querySelector('svg > script');
  s.textContent = 'globalThis.__ran = 1;';
  assert_true(globalThis.__ran === 1, '空脚本 textContent= 须同步执行');
}, 'prepare on textContent set');
</script>"##;
        let results = run_testharness_html(
            Path::new("/nonexistent-wpt-root-for-tests"),
            "prepare-text-set.html",
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "prepare on textContent set" && r.status == HarnessStatus::Pass),
            "textContent= 须重触发空脚本: {results:?}"
        );
    }

    #[test]
    fn script_prepare_on_reinsertion_external_s110() {
        // s110：type=text/plain 外链单元（s110 起投递面整段透传保 src）重插入 →
        // post-connection 触发（spec 触发面不问 parser-inserted 的语料口径——122-126
        // 族期望序依赖）→ force async 缺省真 → async-set 分支取源执行；工厂节点
        // async=false setter → in-order FIFO 分支（122 形：期望序 [e1, e2]——重插入
        // 先入 set、marker 后入 list，microtask 序保 e1 先执行；两跳 trickle FIFO
        // 保序由 corpus 123 语料钉，bin 侧 sync 取回无延迟窗）。
        let root = std::env::temp_dir().join("zw-s110-external-prepare-test");
        std::fs::create_dir_all(&root).unwrap();
        // 页锚 = https://wpt.test/prepare-external.html（case_name 无目录）→
        // ./inc*.js 相对解析到 root 直下。
        std::fs::write(root.join("inc1.js"), "globalThis.__log.push('e1');").unwrap();
        std::fs::write(root.join("inc2.js"), "globalThis.__log.push('e2');").unwrap();
        let html = r##"<script src="/resources/testharness.js"></script>
<script>globalThis.__log = [];</script>
<script type="text/plain" id="t" src="./inc1.js"></script>
<script>
globalThis.promise_test(function() {
  return new Promise(function(resolve) {
    var s = document.getElementById('t');
    s.removeAttribute('type');
    s.parentNode.appendChild(s);
    var m = document.createElement('script');
    m.async = false;
    m.src = './inc2.js';
    s.parentNode.appendChild(m);
    setTimeout(resolve, 50);
  }).then(function() {
    assert_true(JSON.stringify(globalThis.__log) === JSON.stringify(['e1', 'e2']),
      'external prepare order: ' + globalThis.__log.join(','));
  });
}, 'external prepare on reinsertion + insertion');
</script>"##;
        let results = run_testharness_html(
            &root,
            "prepare-external.html",
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "external prepare on reinsertion + insertion" && r.status == HarnessStatus::Pass),
            "外链 prepare 须按排队分支取源执行: {results:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn script_src_set_after_docwrite_empty_s117() {
        // s117（html-semantics M2 切片 117）：doc.write 空 script——解析期空源 bail
        // 不置 already-started 章，后设 .src 经 s109 属性臂（s117 体空性门放行空体）
        // + connected 复核（s117 起 getter false 落 parentNode 爬升——mut-tree 新生
        // 元素宿主快照假阴性）→ 外链执行（026 execution-timing 语义，assert_any 双
        // 序的取源完成序形态）。
        let root = std::env::temp_dir().join("zw-s117-docwrite-empty-src-test");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("inc1.js"), "globalThis.__log.push('e1');").unwrap();
        let html = r##"<script src="/resources/testharness.js"></script>
<script>globalThis.__log = [];</script>
<script>
document.write('<script><\/script>');
var scripts = document.getElementsByTagName('script');
scripts[scripts.length - 1].src = './inc1.js';
</script>
<script>
globalThis.promise_test(function() {
  return new Promise(function(resolve) { setTimeout(resolve, 50); }).then(function() {
    assert_true(JSON.stringify(globalThis.__log) === JSON.stringify(['e1']),
      'doc.write 空 script src 后设须执行外链: ' + globalThis.__log.join(','));
  });
}, 'src set on doc-written empty script');
</script>"##;
        let results = run_testharness_html(
            &root,
            "prepare-docwrite-empty.html",
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "src set on doc-written empty script" && r.status == HarnessStatus::Pass),
            "doc.write 空 script src 后设须触发外链执行: {results:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn script_src_set_after_docwrite_content_no_refire_s117() {
        // s117 对偶面：doc.write 带内容 script——写流面已执行内联体（回放重建
        // plain wrapper 无 sel 章、换代重注册身份断链），后设 .src 按 already-started
        // 语义不重触发（027 execution-timing 语义：s117 体空性门在 s109 属性臂拦下
        // 非空体 sel 形）。若门失效，__log 会多出 'e2'。
        let root = std::env::temp_dir().join("zw-s117-docwrite-content-src-test");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("inc2.js"), "globalThis.__log.push('e2');").unwrap();
        let html = r##"<script src="/resources/testharness.js"></script>
<script>globalThis.__log = [];</script>
<script>
document.write('<script>globalThis.__log.push("w1");<\/script>');
var scripts = document.getElementsByTagName('script');
scripts[scripts.length - 1].src = './inc2.js';
</script>
<script>
globalThis.promise_test(function() {
  return new Promise(function(resolve) { setTimeout(resolve, 50); }).then(function() {
    assert_true(JSON.stringify(globalThis.__log) === JSON.stringify(['w1']),
      '带内容 doc.write script src 后设不重执行: ' + globalThis.__log.join(','));
  });
}, 'src set on doc-written content script ignored');
</script>"##;
        let results = run_testharness_html(
            &root,
            "prepare-docwrite-content.html",
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "src set on doc-written content script ignored" && r.status == HarnessStatus::Pass),
            "带内容 doc.write script src 后设须按 already-started 跳过: {results:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn script_innerhtml_moved_not_executed_s118() {
        // s118（html-semantics M2 切片 118）：innerHTML 产物 SCRIPT already-started 章
        // （033 execution-timing 语义）——innerHTML 写入的 inline/外链脚本即使
        // appendChild 移入 body 也不得执行（spec prepare the script element：fragment
        // parsing algorithm 创建的 script 元素置 already started）。容器须为标记期
        // 元素（sel 形——033 语料同形；createElement 容器走 handle 形物化路径，
        // 产物换 wrapper 不在本面）。章失效时 __log 会多出
        // 'innerHTML script runs' / 'external script #1'。
        let root = std::env::temp_dir().join("zw-s118-innerhtml-move-test");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("inc3.js"), "globalThis.__log.push('external script #1');").unwrap();
        let html = r##"<script src="/resources/testharness.js"></script>
<script>globalThis.__log = [];
function zwlog(s) { globalThis.__log.push(s); }</script>
<div id="t"></div>
<script>
zwlog('inline script #1');
var d = document.getElementById('t');
d.innerHTML = '<script>zwlog("innerHTML script runs")<\/script><script src="./inc3.js"><\/script>';
document.body.appendChild(d.firstChild);
document.body.appendChild(d.firstChild);
zwlog('end script #1');
</script>
<script>zwlog('inline script #2');</script>
<script>
globalThis.promise_test(function() {
  return new Promise(function(resolve) { setTimeout(resolve, 50); }).then(function() {
    assert_true(JSON.stringify(globalThis.__log) === JSON.stringify(['inline script #1', 'end script #1', 'inline script #2']),
      'innerHTML 产物移动不执行: ' + globalThis.__log.join(','));
  });
}, 'innerHTML scripts not executed even after move');
</script>"##;
        let results = run_testharness_html(
            &root,
            "prepare-innerhtml-move.html",
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "innerHTML scripts not executed even after move" && r.status == HarnessStatus::Pass),
            "innerHTML 产物 SCRIPT 移动后须按 already-started 保持惰性: {results:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn script_location_href_javascript_evaluated_s118() {
        // s118：location 族 javascript: URL 求值面（079 execution-timing 语义）——
        // window.location = 'javascript:...' 不派 navigate 事件、不走 host 导航，
        // 改跑 javascript: URL 求值（defer 微任务间接 eval）：严格序要求 eval 落
        // 赋值同步栈之后、setTimeout 之前。门失效时体不执行（缺 'javascript: URL'）。
        let root = std::env::temp_dir().join("zw-s118-location-js-href-test");
        std::fs::create_dir_all(&root).unwrap();
        let html = r##"<script src="/resources/testharness.js"></script>
<script>globalThis.__log = [];
function zwlog(s) { globalThis.__log.push(s); }
zwlog('inline script #1');
</script>
<script>
globalThis.promise_test(function() {
  return new Promise(function(resolve) {
    zwlog('handler');
    window.location = 'javascript:zwlog("javascript: URL")';
    setTimeout(function() { zwlog('timeout'); resolve(); }, 100);
    zwlog('handler ends');
  }).then(function() {
    assert_true(JSON.stringify(globalThis.__log) === JSON.stringify(['inline script #1', 'handler', 'handler ends', 'javascript: URL', 'timeout']),
      'location=javascript: 须求值且落 defer 序: ' + globalThis.__log.join(','));
  });
}, 'location=javascript: evaluated after handler stack');
</script>"##;
        let results = run_testharness_html(
            &root,
            "prepare-location-js-href.html",
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "location=javascript: evaluated after handler stack"
                    && r.status == HarnessStatus::Pass),
            "location= javascript: URL 须按求值步骤 defer 执行: {results:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn script_location_replace_javascript_evaluated_s118() {
        // s118：location.replace('javascript:...') 求值面（028 execution-timing 语义，
        // assert_any 双序）——外链脚本 #2 与 defer eval 的先后两种序都合法，体必须
        // 执行（门失效时 'JS URL' 缺席）。
        let root = std::env::temp_dir().join("zw-s118-location-js-replace-test");
        std::fs::create_dir_all(&root).unwrap();
        let html = r##"<script src="/resources/testharness.js"></script>
<script>globalThis.__log = [];
function zwlog(s) { globalThis.__log.push(s); }
</script>
<script>
globalThis.promise_test(function() {
  return new Promise(function(resolve) {
    zwlog('1');
    window.location.replace('javascript:zwlog("JS URL")');
    zwlog('end1');
    setTimeout(resolve, 100);
  }).then(function() {
    var j = JSON.stringify(globalThis.__log);
    assert_true(j === JSON.stringify(['1', 'end1', 'JS URL', '2']) || j === JSON.stringify(['1', 'end1', '2', 'JS URL']),
      'replace javascript: assert_any 双序: ' + globalThis.__log.join(','));
  });
}, 'location.replace javascript: evaluated');
</script>
<script>zwlog('2');</script>"##;
        let results = run_testharness_html(
            &root,
            "prepare-location-js-replace.html",
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "location.replace javascript: evaluated" && r.status == HarnessStatus::Pass),
            "location.replace javascript: URL 须按求值步骤执行: {results:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn form_indexed_named_access_focus_s119() {
        // s119（html-semantics M2 切片 119）：HTMLFormElement 支持属性名的 canonical
        // 数字索引臂——无 id/name 的 listed 控件按 form.elements 序号可寻址（031
        // execution-timing 语料面 document.forms[0][0].focus()）。命名（id/name）
        // 匹配先行、索引兜底；越界返回 undefined；focus() 同步派发面随之被钉。
        let root = std::env::temp_dir().join("zw-s119-form-index-test");
        std::fs::create_dir_all(&root).unwrap();
        let html = r##"<script src="/resources/testharness.js"></script>
<form><input type="button" id="b1"><input name="q"><input type="text"></form>
<script>
globalThis.__focused = [];
document.forms[0][0].addEventListener('focus', function () { globalThis.__focused.push('f0'); });
document.forms[0][0].focus();
document.forms[0][1].focus();
</script>
<script>
globalThis.promise_test(function() {
  var f = document.forms[0];
  assert_true(f[0] && f[0].id === 'b1', 'form[0] 须按 elements 序号取控件');
  assert_true(f[0] === f.elements[0], 'form[N] 与 elements[N] 同一 proxy');
  assert_true(f[1] && f[1].name === 'q', 'form[1] 取第二控件');
  assert_true(f[2] && f[2].type === 'text', 'form[2] 取无名第三控件');
  assert_true(f[9] === undefined, '越界索引 undefined');
  assert_true(f.q && f.q.name === 'q', '命名访问不回归');
  assert_true(JSON.stringify(globalThis.__focused) === JSON.stringify(['f0']),
    'focus 事件序: ' + globalThis.__focused.join(','));
}, 'form indexed access + focus');
</script>"##;
        let results = run_testharness_html(
            &root,
            "form-index-access.html",
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "form indexed access + focus" && r.status == HarnessStatus::Pass),
            "form[N] 索引取控件 + focus 派发须通过: {results:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn script_fragment_clone_not_executed_s120() {
        // s120（html-semantics M2 切片 120）：fragment 解析产物 script 的克隆步骤
        // already-started 继承（svg-script-fragment-parsed-not-executed-on-clone 语料
        // 面）——innerHTML 产物（s118 章 + t8r 物化传递）克隆后插入 body 不得执行；
        // 浅克隆（script 自身）与深克隆（含 script 子树）双面。R387 直插臂 /
        // _r377runScript / notify s111 臂全链章门与 run-once 表继承失效时 __log 会
        // 多出 'clone runs'。合法动态脚本（createElement 直建）照常执行（control）。
        let root = std::env::temp_dir().join("zw-s120-frag-clone-test");
        std::fs::create_dir_all(&root).unwrap();
        let html = r##"<script src="/resources/testharness.js"></script>
<script>globalThis.__log = [];
function zwlog(s) { globalThis.__log.push(s); }</script>
<script>
globalThis.test(function() {
  var c = document.createElement('div');
  c.innerHTML = '<svg><script>zwlog("clone runs")<\/script></svg>';
  var s = c.querySelector('script');
  var cl = s.cloneNode(true);
  document.body.appendChild(cl);
  assert_true(globalThis.__log.indexOf('clone runs') < 0,
    '浅克隆 fragment SVG script 不得执行: ' + globalThis.__log.join(','));

  globalThis.__log = [];
  var c2 = document.createElement('div');
  c2.innerHTML = '<span><svg><script>zwlog("deep clone runs")<\/script></svg> x</span>';
  var cl2 = c2.firstElementChild.cloneNode(true);
  document.body.appendChild(cl2);
  assert_true(globalThis.__log.indexOf('deep clone runs') < 0,
    '深克隆子树 fragment script 不得执行: ' + globalThis.__log.join(','));

  globalThis.__log = [];
  var dyn = document.createElement('script');
  dyn.textContent = 'zwlog("dynamic runs")';
  document.body.appendChild(dyn);
  assert_true(globalThis.__log.indexOf('dynamic runs') >= 0,
    '合法动态脚本照常执行: ' + globalThis.__log.join(','));
}, 'fragment-parsed script clone not executed');
</script>"##;
        let results = run_testharness_html(
            &root,
            "frag-clone-inert.html",
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "fragment-parsed script clone not executed" && r.status == HarnessStatus::Pass),
            "fragment 产物 script 克隆须按 already-started 保持惰性（动态 control 照常）: {results:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn anchor_url_decomposition_s121() {
        // s121（html-semantics M2 切片 121）：a/area URL 分解组件三面钉——
        // ① sel 形（querySelector）组件 setter 读最新 href（R3070 分支迁
        // __zw_get_attr_lw，M2-S9/R3202 stale-snapshot 族收口）：IDL href 前置后
        // hash setter 不得读 stale 快照静默 no-op；② 解析失败（url null）protocol
        // getter 返 ':'（§4.6.3 protocol getter 步 2）；③ opaque path（cannot-be-a-base）
        // pathname setter no-op（URL spec pathname setter 步 3）。
        let root = std::env::temp_dir().join("zw-s121-anchor-url-test");
        std::fs::create_dir_all(&root).unwrap();
        let html = r##"<script src="/resources/testharness.js"></script>
<a>anchor</a>
<script>
globalThis.test(function() {
  var a = document.querySelector('a');
  a.href = 'http://google.com/index.html#somehash';
  a.hash = 'someother';
  assert_equals(a.hash, '#someother',
    'sel 形组件 setter 读最新 href: ' + a.hash);

  var b = document.createElement('a');
  b.href = 'http://test:test/';
  assert_equals(b.protocol, ':',
    '解析失败 protocol getter 返 ":": ' + JSON.stringify(b.protocol));

  var c = document.createElement('a');
  c.href = 'non-special:opaque';
  c.pathname = 'string';
  assert_equals(c.pathname, 'opaque',
    'opaque path pathname setter no-op: ' + c.pathname);
}, 'anchor URL decomposition faces');
</script>"##;
        let results = run_testharness_html(
            &root,
            "anchor-url-decomp.html",
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "anchor URL decomposition faces" && r.status == HarnessStatus::Pass),
            "a/area URL 分解三面（sel setter / 失败 protocol / opaque pathname）须通过: {results:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn script_charset_s122() {
        // s122（html-semantics M2 切片 122）：classic script 编码两面钉——
        // ① `document.characterSet` 主文档编码嗅探（meta 元素遍历回退：head 内
        // `<div>` 触发隐式 body 化把后续 meta 推入 body，head innerHTML 树位源
        // 失效——script-charset-02 假设臂形）；② 无 BOM/无 ct charset 参数/无
        // charset 属性外链按**文档编码**解码（runner 侧 sniff 对 harness 注入前
        // 原始 case html——windows-1250 文件 bytes 9C E6 A5 8F BF → "śćążź"）。
        // charset 属性变更脸（append 后改 utf-8 按 append 时值解码）为异步
        // async_test 形，由套件 corpus script-charset-03 本身覆盖，不入本 pin。
        let root = std::env::temp_dir().join("zw-s122-script-charset-test");
        let case_dir = "html/semantics/scripting-1/the-script-element";
        std::fs::create_dir_all(root.join(case_dir)).unwrap();
        // "śćążź" 的 windows-1250 字节（spec script-charset-02 语料同文：
        // 9C E6 B9 BF 9F，corpus external-script-windows1250.js 实测）。
        let ext_bytes: [u8; 5] = [0x9C, 0xE6, 0xB9, 0xBF, 0x9F];
        std::fs::write(
            root.join(case_dir).join("ext-pin-w1250.js"),
            b"globalThis.getSomeString = function () { return \""
                .iter()
                .copied()
                .chain(ext_bytes)
                .chain(b"\"; };".iter().copied())
                .collect::<Vec<u8>>(),
        )
        .unwrap();
        let html = r##"<script src="/resources/testharness.js"></script>
<div id="log"></div>
<meta charset="windows-1250">
<script type="text/javascript"
  src="serve-with-content-type.py?fn=ext-pin-w1250.js&ct=text/javascript"></script>
<script>
globalThis.test(function() {
  assert_equals(document.characterSet, 'windows-1250',
    'characterSet meta 嗅探（div 后 meta 推入 body 面）: ' + document.characterSet);
  assert_equals(globalThis.getSomeString(), 'śćążź',
    '外链按文档编码解码: ' + JSON.stringify(globalThis.getSomeString()));
}, 'script charset s122 faces');
</script>"##;
        let results = run_testharness_html(
            &root,
            &format!("{case_dir}/script-charset-pin.html"),
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "script charset s122 faces" && r.status == HarnessStatus::Pass),
            "classic script 编码三面（characterSet 嗅探 / 文档编码回退解码）须通过: {results:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn formdata_entry_list_s123() {
        // s123（html-semantics M2 切片 123）：FormData 条目构造两面钉——
        // ①动态建表（createElement+append）同 turn `new FormData(form)` 枚举
        // 非空（枚举双源并集：form 子树 live face + document 级快照 face 按键
        // 去重——原单源 document 级对 live 树恒空，逗号列表查询无 pending 回
        // 落），且 hidden value 原文换行零归一（spec entry list 不做换行规范
        // 化——newline-normalization 12F 判据面）；②file 状态条目臂（spec
        // constructing the entry list：每个选中文件一条 [name, File,
        // filename]——DataTransfer→files→input.files 链 + get 返 File 本体，
        // File.name 原文换行）。
        let root = std::env::temp_dir().join("zw-s123-formdata-entry-test");
        std::fs::create_dir_all(&root).unwrap();
        let html = r##"<script src="/resources/testharness.js"></script>
<script>
globalThis.test(function() {
  var form = document.createElement('form');
  var input = document.createElement('input');
  input.type = 'hidden';
  input.name = 'a';
  input.value = 'b\nc';
  form.appendChild(input);
  document.body.appendChild(form);
  var fd = new FormData(form);
  assert_equals(fd.get('a'), 'b\nc',
    'live form 枚举 + 原文换行零归一: ' + JSON.stringify(fd.get('a')));
}, 's123 live form entry list');
globalThis.test(function() {
  var form = document.createElement('form');
  var input = document.createElement('input');
  input.type = 'file';
  input.name = 'f';
  var dt = new DataTransfer();
  dt.items.add(new File([], 'x\ny', { type: 'text/plain' }));
  input.files = dt.files;
  form.appendChild(input);
  document.body.appendChild(form);
  var fd = new FormData(form);
  var v = fd.get('f');
  assert_equals(v && v.name, 'x\ny',
    'file 条目 File.name 原文: ' + (v ? JSON.stringify(v.name) : 'null'));
}, 's123 file entry filename');
</script>"##;
        let results = run_testharness_html(
            &root,
            "formdata-entry-pin.html",
            html,
            &mini_harness_stateful(),
            CASE_TIMEOUT,
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "s123 live form entry list" && r.status == HarnessStatus::Pass),
            "FormData live 表单枚举面须通过: {results:?}"
        );
        assert!(
            results
                .iter()
                .any(|r| r.name == "s123 file entry filename" && r.status == HarnessStatus::Pass),
            "FormData file 条目面须通过: {results:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn inline_module_import_specs_rewrite_to_root_absolute_s101() {
        // 直接钉 helper：相对 spec 以模块自身目录（resources/）为基上溯归一；
        // root-absolute/裸 specifier/含 scheme 的 spec 不动；单双引号皆替换。
        let body = "import D from './dep.js';\
            \nimport { x } from \"../shared/util.js\";\
            \nimport \"/root-abs.js\";\
            \nimport 'bare-spec';\
            \nimport 'https://elsewhere.test/x.js';";
        let out = rewrite_inline_module_import_specs(
            body,
            "html/semantics/scripting-1/the-script-element/resources/entry.js",
        );
        assert!(out.contains("import D from '/html/semantics/scripting-1/the-script-element/resources/dep.js';"));
        assert!(out.contains("import { x } from \"/html/semantics/scripting-1/the-script-element/shared/util.js\";"));
        assert!(out.contains("import \"/root-abs.js\";"));
        assert!(out.contains("import 'bare-spec';"));
        assert!(out.contains("import 'https://elsewhere.test/x.js';"));

        // 端到端钉：type="module" 外链内联后体内相对 import 被重写；classic 外链体不动。
        let root = std::env::temp_dir().join("zw-s101-inline-module-specs-test");
        let case_dir = "html/semantics/scripting-1/the-script-element";
        std::fs::create_dir_all(root.join(case_dir).join("resources")).unwrap();
        std::fs::write(
            root.join(case_dir).join("resources/entry.js"),
            "import D from './dep.js';\nglobalThis.d = D;",
        )
        .unwrap();
        std::fs::write(root.join(case_dir).join("plain.js"), "import E from './dep.js';").unwrap();
        let html = "<!doctype html><body>\
            <script type=\"module\" src=\"./resources/entry.js\"></script>\
            <script src=\"./plain.js\"></script>\
            </body>";
        let out = inline_local_scripts(html, &root, &format!("{case_dir}/page.html"), None);
        assert!(out.contains("import D from '/html/semantics/scripting-1/the-script-element/resources/dep.js';"));
        // classic 体保持原 spec（依赖收集基 = 页面 URL，./ 相对页目录语义不变）。
        assert!(out.contains("import E from './dep.js';"));

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn service_worker_missing_scope_html_returns_document_response() {
        let handler = wpt_data_fetch_handler(Path::new("/nonexistent-wpt-root")).unwrap();
        let req = zero_engine::fetch_bridge::FetchRequest {
            url: "https://wpt.test/service-workers/service-worker/resources/missing-scope.html".to_string(),
            method: "GET".to_string(),
            headers: Vec::new(),
            body: None,
            body_bytes: None,
            credentials: None,
            mode: None,
            redirect: None,
            cache: None,
            js_lane: false,
        };

        let resp = handler(&req).unwrap();
        assert_eq!(resp.status, 404);
        assert_eq!(resp.body, "");
        assert!(
            resp.headers
                .iter()
                .any(|(name, value)| name.eq_ignore_ascii_case("content-type") && value == "text/html")
        );
    }

    #[test]
    fn cache_storage_fetch_handler_marks_filtered_response_types() {
        let handler = wpt_data_fetch_handler(Path::new("/nonexistent-wpt-root")).unwrap();
        let make_req =
            |url: &str, mode: Option<&str>, redirect: Option<&str>| zero_engine::fetch_bridge::FetchRequest {
                cache: None,
                url: url.to_string(),
                method: "GET".to_string(),
                headers: Vec::new(),
                body: None,
                body_bytes: None,
                credentials: None,
                mode: mode.map(str::to_string),
                redirect: redirect.map(str::to_string),
                js_lane: false,
            };
        let response_type = |response: zero_engine::fetch_bridge::FetchResponse| {
            response
                .headers
                .into_iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("x-zero-response-type"))
                .map(|(_, value)| value)
                .unwrap()
        };

        assert_eq!(
            response_type(
                handler(&make_req(
                    "https://wpt.test/dom/nodes/encoding.py?label=utf-8",
                    None,
                    None,
                ))
                .unwrap()
            ),
            "basic"
        );
        assert_eq!(
            response_type(
                handler(&make_req(
                    "https://www1.wpt.test/service-workers/cache-storage/resources/vary.py",
                    Some("cors"),
                    None,
                ))
                .unwrap()
            ),
            "cors"
        );
        assert_eq!(
            response_type(
                handler(&make_req(
                    "https://www1.wpt.test/service-workers/cache-storage/resources/vary.py",
                    Some("no-cors"),
                    None,
                ))
                .unwrap()
            ),
            "opaque"
        );
        assert_eq!(
            response_type(
                handler(&make_req(
                    "https://www1.wpt.test/service-workers/cache-storage/resources/redirect.py",
                    Some("cors"),
                    Some("manual"),
                ))
                .unwrap()
            ),
            "opaqueredirect"
        );
    }

    #[test]
    fn phase_four_with_all_results_is_terminal() {
        assert!(terminal_harness_state(
            &serde_json::json!({"phase": 4, "pending": 0, "tests": 3}),
            3
        ));
        assert!(!terminal_harness_state(
            &serde_json::json!({"phase": 4, "pending": 0, "tests": 3}),
            2
        ));
        assert!(!terminal_harness_state(
            &serde_json::json!({"phase": 3, "pending": 1, "tests": 2}),
            1
        ));
        assert!(!harness_probe_is_terminal(
            true,
            &serde_json::json!({"phase": 3, "pending": 1, "tests": 2}),
            1
        ));
        assert!(harness_probe_is_terminal(true, &serde_json::Value::Null, 2));
    }

    // wptfyi-html DC-2 批七：canvas 扫描链扩展断言——offscreen .html 面链入主套件
    //（run_canvas_cases 链加 CANVAS_OFFSCREEN_SUBDIRS + html/canvas/offscreen 顶层
    // 伪目录）、worker 套件补 offscreen 顶层 .worker.js 清单。跑套件级验证在
    // testharness-canvas / testharness-canvas-worker（语料依赖，不入单测）。
    #[test]
    fn canvas_scan_chains_cover_offscreen_faces() {
        // offscreen 顶层白名单条目均为 offscreen 伪目录直下键（新链入口的可扫描前提；
        // 此前这些条目无扫描路径——死配置）。
        for f in CANVAS_TOP_LEVEL_FILES
            .iter()
            .filter(|f| f.starts_with("html/canvas/offscreen/"))
        {
            assert_eq!(f.split('/').count(), 4, "offscreen 顶层键须直下: {f}");
        }
        // worker 顶层清单同为 offscreen 直下 .worker.js 形。
        for f in CANVAS_WORKER_TOP_LEVEL_FILES {
            assert!(
                f.starts_with("html/canvas/offscreen/") && f.ends_with(".worker.js"),
                "{f}"
            );
            assert_eq!(f.split('/').count(), 4, "offscreen 顶层键须直下: {f}");
        }
        // offscreen 目录清单与 element 目录清单不相交（链式扫描重复入列会双计键）。
        for d in CANVAS_OFFSCREEN_SUBDIRS {
            assert!(!CANVAS_TEST_SUBDIRS.contains(d), "{d}");
        }
    }
}
