//! Web MIDI API 上游 testharness 通道（`webmidi/`）。
//!
//! 覆盖 `webmidi/idlharness.https.window.js`（Navigator.requestMIDIAccess 与
//! MIDI 接口族）；permissions-policy / manual 语料按通用 runner 口径跳过。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const WEBMIDI_SUBDIRS: &[&str] = &["webmidi"];

fn webmidi_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || name.contains("permissions-policy")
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

/// Run imported `webmidi/` testharness corpus (`testharness-webmidi`).
pub fn run_webmidi_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        WEBMIDI_SUBDIRS,
        filter,
        webmidi_case_skipped,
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
