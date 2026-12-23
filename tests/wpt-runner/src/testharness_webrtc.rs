//! W3C WebRTC 1.0、WebRTC Stats、WebRTC Encoded Transform 与 Media Capture & Streams
//! 上游 testharness 通道。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

fn webrtc_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || relative.contains("/support/")
        || relative.contains("/tools/")
        || relative.contains("/third_party/")
        || name.contains("-manual.")
        || name.contains(".helper.")
        || name.ends_with("-ref.html")
        || name.contains("permissions-policy")
        || name.contains("simulcast")
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

fn run_subdirs_with_skip(
    wpt_root: &Path,
    subdirs: &[&str],
    filter: Option<&str>,
    skip_fn: fn(&str, &str) -> bool,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        subdirs,
        filter,
        skip_fn,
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

fn run_subdirs(wpt_root: &Path, subdirs: &[&str], filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_subdirs_with_skip(wpt_root, subdirs, filter, webrtc_case_skipped)
}

fn webrtc_core_skipped(relative: &str, source: &str) -> bool {
    if webrtc_case_skipped(relative, source) {
        return true;
    }
    let name = relative.rsplit('/').next().unwrap_or(relative);
    name.starts_with("RTCPeerConnection-")
}

fn webrtc_pc_skipped(relative: &str, source: &str) -> bool {
    if webrtc_case_skipped(relative, source) {
        return true;
    }
    let name = relative.rsplit('/').next().unwrap_or(relative);
    !name.starts_with("RTCPeerConnection-")
}

/// Run non-`RTCPeerConnection-*` slice of `webrtc/` (`testharness-webrtc-core`).
pub fn run_webrtc_core_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_subdirs_with_skip(wpt_root, &["webrtc", "webrtc/protocol"], filter, webrtc_core_skipped)
}

/// Run `RTCPeerConnection-*` slice of `webrtc/` (`testharness-webrtc-pc`).
pub fn run_webrtc_pc_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_subdirs_with_skip(wpt_root, &["webrtc", "webrtc/protocol"], filter, webrtc_pc_skipped)
}

/// Run imported `webrtc-stats/` testharness corpus (`testharness-webrtc-stats`).
pub fn run_webrtc_stats_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_subdirs(wpt_root, &["webrtc-stats"], filter)
}

/// Run imported `webrtc-encoded-transform/` testharness corpus (`testharness-webrtc-encoded-transform`).
pub fn run_webrtc_encoded_transform_cases(
    wpt_root: &Path,
    filter: Option<&str>,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_subdirs(wpt_root, &["webrtc-encoded-transform"], filter)
}

/// Run imported `webrtc-extensions/` + `webrtc-svc/` + `webrtc-ice/` + `webrtc-identity/` (`testharness-webrtc-ext`).
pub fn run_webrtc_ext_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_subdirs(
        wpt_root,
        &["webrtc-extensions", "webrtc-svc", "webrtc-ice", "webrtc-identity"],
        filter,
    )
}

/// Run imported `mediacapture-streams/` testharness corpus (`testharness-mediacapture-streams`).
pub fn run_mediacapture_streams_cases(
    wpt_root: &Path,
    filter: Option<&str>,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_subdirs(wpt_root, &["mediacapture-streams"], filter)
}
