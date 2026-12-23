//! W3C Web Neural Network (WebNN) API 上游 testharness 通道（`webnn/`）。
//!
//! 覆盖 `webnn/idlharness.https.any.js`（window + dedicated worker）、
//! `webnn/validation_tests/` 与 `webnn/conformance_tests/`（含 `?cpu`/`?gpu`/`?npu`
//! 及 `?op=...&device=...` 全部 `META: variant=` 矩阵）。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const WEBNN_SUBDIRS: &[&str] = &[
    "webnn",
    "webnn/validation_tests",
    "webnn/conformance_tests",
    "webnn/conformance_tests/subgraphs",
];

fn webnn_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || relative.contains("/support/")
        || relative.contains("/tools/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name.contains("permissions-policy")
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported `webnn/` testharness corpus (`testharness-webnn`).
pub fn run_webnn_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        WEBNN_SUBDIRS,
        filter,
        webnn_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            worker_variants: true,
            window_lane_by_meta: true,
            any_js_variants: true,
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
