//! Shape Detection API 上游 testharness 通道（`shape-detection/`）。
//!
//! 覆盖 `shape-detection/*`（FaceDetector / BarcodeDetector / TextDetector、
//! idlharness、detection-* 与单检测语料）。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const SHAPE_DETECTION_SUBDIRS: &[&str] = &["shape-detection"];

fn shape_detection_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || name.ends_with(".sub.https.html")
        || name.ends_with(".sub.html")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported `shape-detection/` testharness corpus (`testharness-shape-detection`).
pub fn run_shape_detection_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        SHAPE_DETECTION_SUBDIRS,
        filter,
        shape_detection_case_skipped,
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
