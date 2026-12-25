//! W3C Presentation API 上游 testharness 通道（`presentation-api/`）。
//!
//! 覆盖 controlling-ua 的 PresentationRequest 构造/校验、defaultRequest、
//! getAvailability、idlharness 与 sandbox allow-presentation 语料。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const PRESENTATION_API_SUBDIRS: &[&str] = &["presentation-api/controlling-ua"];

fn presentation_api_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || relative.contains("/support/")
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

/// Run imported `presentation-api/` testharness corpus (`testharness-presentation-api`).
pub fn run_presentation_api_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        PRESENTATION_API_SUBDIRS,
        filter,
        presentation_api_case_skipped,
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
