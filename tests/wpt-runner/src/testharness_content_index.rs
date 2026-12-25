//! WICG Content Index API 上游 testharness 通道（`content-index/`）。
//!
//! 覆盖 ContentIndex / ServiceWorkerRegistration.index 与 idlharness。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const CONTENT_INDEX_SUBDIRS: &[&str] = &["content-index"];

fn content_index_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/") || name.contains("-manual.") || name.ends_with("-ref.html") {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported `content-index/` testharness corpus (`testharness-content-index`).
pub fn run_content_index_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        CONTENT_INDEX_SUBDIRS,
        filter,
        content_index_case_skipped,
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
