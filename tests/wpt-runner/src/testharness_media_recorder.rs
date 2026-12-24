//! W3C MediaStream Recording 上游 testharness 通道（`mediacapture-record/`）。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const MEDIA_RECORDER_SUBDIRS: &[&str] = &[
    "mediacapture-record",
    "mediacapture-record/legacy",
    "mediacapture-record/passthrough",
];

fn media_recorder_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/support/")
        || relative.contains("/utils/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name.contains("permissions-policy")
        || name == "MediaRecorder-destroy-script-execution.html"
        || name == "MediaRecorder-detached-context.html"
        || name == "MediaRecorder-peerconnection.https.html"
        || name == "MediaRecorder-peerconnection-no-sink.https.html"
        || name == "MediaRecorder-canvas-media-source.https.html"
        || name == "MediaRecorder-passthrough.https.html"
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    source.contains("iframe") || source.contains("window.open(")
}

/// Run imported `mediacapture-record/` testharness corpus (`testharness-media-recorder`).
pub fn run_media_recorder_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        MEDIA_RECORDER_SUBDIRS,
        filter,
        media_recorder_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            expand_variants: true,
            worker_variants: true,
            window_lane_by_meta: true,
            any_js_variants: true,
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
