//! Device Orientation and Motion 上游 testharness 通道（`orientation-event/`）。
//!
//! 覆盖 DeviceOrientationEvent / DeviceMotionEvent、idlharness、虚拟传感器事件
//! 与 requestPermission；manual 及依赖 HTTP 重定向的安全上下文语料跳过。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const ORIENTATION_EVENT_SUBDIRS: &[&str] = &["orientation-event"];

fn orientation_event_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name == "device-orientation-events-unavailable-on-insecure-origins.html"
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported `orientation-event/` testharness corpus (`testharness-orientation-event`).
pub fn run_orientation_event_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        ORIENTATION_EVENT_SUBDIRS,
        filter,
        orientation_event_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            window_lane_by_meta: true,
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
