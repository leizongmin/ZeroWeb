//! W3C AccName 1.2 上游 testharness 通道（`accname/` 与 `accname/name/`）。
//!
//! 独立模块（遵循单文件 2000 行约束，同 `testharness_notifications` 先例），经
//! `pub(crate)` 复用 `crate::testharness` 执行底座。
//!
//! 用例由 `scripts/fetch-accname-subset.sh`（pinned WPT rev `c154e12b61`）拉到
//! `wpt-data/accname/`（gitignored）。跳过 `manual/` 及非 testharness 文档。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

pub(crate) fn accname_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/manual/")
        || relative.contains("/resources/")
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

/// Run the imported upstream `accname/` testharness corpus (`testharness-accname`).
pub fn run_accname_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        &["accname", "accname/name"],
        filter,
        accname_case_skipped,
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
