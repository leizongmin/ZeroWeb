//! W3C HTML-AAM / DPUB-AAM / SVG-AAM 与 ECMAScript `js/builtins` 上游 testharness 通道。
//!
//! 独立模块（遵循单文件 2000 行约束，同 `testharness_accname` 先例），经
//! `pub(crate)` 复用 `crate::testharness` 执行底座。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

pub(crate) fn aam_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/manual/")
        || relative.contains("/resources/")
        || relative.contains("/aamtests/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name.contains("-crash")
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

pub(crate) fn js_builtins_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || relative.contains("/support/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name.contains("subframe")
        || name == "Math.maxmin.js"
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported `html-aam/` testharness corpus (`testharness-html-aam`).
pub fn run_html_aam_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        &["html-aam", "html-aam/accname-computation-by-element"],
        filter,
        aam_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            worker_variants: false,
            window_lane_by_meta: true,
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}

/// Run imported `dpub-aam/` testharness corpus (`testharness-dpub-aam`).
pub fn run_dpub_aam_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        &["dpub-aam/role"],
        filter,
        aam_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            worker_variants: false,
            window_lane_by_meta: true,
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}

/// Run imported `svg-aam/` testharness corpus (`testharness-svg-aam`).
pub fn run_svg_aam_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        &["svg-aam/name", "svg-aam/role"],
        filter,
        aam_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            worker_variants: false,
            window_lane_by_meta: true,
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}

/// Run imported `js/builtins/` testharness corpus (`testharness-js-builtins`).
pub fn run_js_builtins_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        &["js/builtins"],
        filter,
        js_builtins_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            worker_variants: false,
            window_lane_by_meta: true,
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
