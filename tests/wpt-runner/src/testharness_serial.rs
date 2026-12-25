//! Web Serial API 上游 testharness 通道（`serial/`）。
//!
//! 覆盖 `serial/idlharness.https.any.js`（window + dedicated worker 变体）及
//! sandboxed iframe 语料；permissions-policy / manual 语料按通用 runner 口径跳过。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const SERIAL_SUBDIRS: &[&str] = &["serial", "serial/getPorts", "serial/requestPort"];

fn serial_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || relative.contains("getPorts/sandboxed_iframe")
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

/// Run imported `serial/` testharness corpus (`testharness-serial`).
pub fn run_serial_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        SERIAL_SUBDIRS,
        filter,
        serial_case_skipped,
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
