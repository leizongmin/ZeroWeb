//! WebHID API 上游 testharness 通道（`webhid/`）。
//!
//! 覆盖 `webhid/idlharness.https.any.js`（window + dedicated worker 变体）与
//! `unload-iframe.https.window.js`；permissions-policy 跨源子框架语料由
//! 通用 runner 跳过（与 device API 通道同口径）。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const WEBHID_SUBDIRS: &[&str] = &["webhid"];

fn webhid_case_skipped(relative: &str, source: &str) -> bool {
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

/// Run imported `webhid/` testharness corpus (`testharness-webhid`).
pub fn run_webhid_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        WEBHID_SUBDIRS,
        filter,
        webhid_case_skipped,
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
