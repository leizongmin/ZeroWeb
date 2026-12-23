//! W3C WebCodecs API 上游 testharness 通道（`webcodecs/`）。
//!
//! 覆盖 `webcodecs/idlharness.https.any.js`、`videoFrame-*`、`audio-data*`、
//! `encoded-*-chunk*`、`audio-decoder*`、`audio-encoder*`、`video-decoder*`、
//! `video-encoder*`、`image-decoder*` 与 `full-cycle-test` 全部 window/worker/variant 矩阵。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const WEBCODECS_SUBDIRS: &[&str] = &["webcodecs"];

fn webcodecs_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || relative.contains("/support/")
        || relative.contains("/tools/")
        || name.contains("-manual.")
        || name.contains(".helper.")
        || name.ends_with("-ref.html")
        || name.contains("permissions-policy")
        || name.contains("crossOriginSource")
        || name.contains("crossAgentCluster")
        || name.contains("crossOrigin.https")
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported `webcodecs/` testharness corpus (`testharness-webcodecs`).
pub fn run_webcodecs_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        WEBCODECS_SUBDIRS,
        filter,
        webcodecs_case_skipped,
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
