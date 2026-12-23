//! Cookie Store API 上游 testharness 通道（`cookiestore/`）。
//!
//! 独立模块（遵循单文件 2000 行约束，同 `testharness_web_locks` 先例），经
//! `pub(crate)` 复用 `crate::testharness` 执行底座。
//!
//! 用例由 `scripts/fetch-cookiestore-subset.sh`（pinned WPT rev `c154e12b61`）拉到
//! `wpt-data/cookiestore/`（gitignored）。扫描 `cookiestore/` 顶层 `.window.js`/
//! `.any.js`/`.html`（含 `.https.any.js` window 腿，按 `META: global=` 过滤
//! serviceworker-only 源），跳过跨帧/跨源/ServiceWorker 不可测形态。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

pub(crate) fn cookiestore_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || name.ends_with("-manual.html")
        || name.ends_with("-ref.html")
        || name.contains("-crash")
        || name.starts_with("serviceworker_")
        || name.starts_with("cookieStoreManager_")
        || name == "cookieStore_subscribe_arguments.https.any.js"
        || name == "cookieStore_subscriptions_empty.https.window.js"
        || name == "cookieStore_get_set_across_frames.https.html"
        || name == "cookieStore_get_set_across_origins.sub.https.html"
        || name == "cookieStore_in_detached_frame.https.html"
        || name == "cookieStore_opaque_origin.https.html"
        || name == "cookieStore_delete_domain.sub.https.html"
        || name == "cookieStore_set_domain_parsing.sub.https.html"
        || name == "cookieStore_set_domain_parsing.tentative.sub.https.html"
        || name == "cookieStore_get_set_creation_url.sub.https.html"
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    source.contains("window.open(") || source.contains("service_worker_test(") || source.contains("test_driver.")
}

/// Run the imported upstream `cookiestore/` testharness corpus (`testharness-cookiestore`).
pub fn run_cookiestore_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        &["cookiestore"],
        filter,
        cookiestore_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            worker_variants: false,
            extended_worker_variants: true,
            window_lane_by_meta: true,
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
