//! Web Locks API 上游 testharness 通道（`web-locks/`）。
//!
//! 独立模块（遵循单文件 2000 行约束，同 `testharness_mathml` / `testharness_fileapi`
//! 先例），经 `pub(crate)` 复用 `crate::testharness` 执行底座。
//!
//! 用例由 `scripts/fetch-web-locks-subset.sh`（pinned WPT rev `c154e12b61`）拉到
//! `wpt-data/web-locks/`（gitignored）。扫描 `web-locks/` 顶层 `.html`/`.any.js`/
//! `.window.js`（含 `.https.any.js` 的 window 与 dedicatedworker 双变体），
//! 跳过 bfcache/crashtests/跨窗/SharedWorker/ServiceWorker 不可测形态。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

pub(crate) fn web_locks_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/bfcache/")
        || relative.contains("/crashtests/")
        || relative.contains("/resources/")
        || name.ends_with("-manual.html")
        || name.ends_with("-ref.html")
        || name.contains("-crash")
        // 跨浏览上下文 / 分区 / iframe / storage-buckets / ServiceWorker / 非安全上下文暂不纳入
        || name == "frames.https.html"
        || name == "non-fully-active.https.html"
        || name == "partitioned-web-locks.tentative.https.html"
        || name == "storage-buckets.tentative.https.any.js"
        || name == "windows.https.window.js"
        || name == "opaque-origin.https.html"
        || name == "query-ordering.https.html"
        || name == "clientids.https.html"
        || name == "workers.https.html"
        || name == "non-secure-context.any.js"
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    source.contains("window.open(") || source.contains("SharedWorker(") || source.contains("service_worker_test(")
}

/// Run the imported upstream `web-locks/` testharness corpus (`testharness-web-locks`).
pub fn run_web_locks_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        &["web-locks"],
        filter,
        web_locks_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            worker_variants: true,
            extended_worker_variants: true,
            window_lane_by_meta: true,
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
