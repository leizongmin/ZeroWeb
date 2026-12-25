//! WICG Background Fetch API 上游 testharness 通道（`background-fetch/`）。
//!
//! 覆盖 BackgroundFetchManager / BackgroundFetchRegistration /
//! BackgroundFetchRecord 与 ServiceWorkerRegistration.backgroundFetch。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const BACKGROUND_FETCH_SUBDIRS: &[&str] = &["background-fetch"];

fn background_fetch_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name.ends_with(".worker.js")
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported `background-fetch/` testharness corpus (`testharness-background-fetch`).
pub fn run_background_fetch_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        BACKGROUND_FETCH_SUBDIRS,
        filter,
        background_fetch_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            worker_variants: true,
            window_lane_by_meta: true,
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
