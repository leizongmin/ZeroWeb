//! W3C Permissions API 上游 testharness 通道（`permissions/`）。
//!
//! 独立模块（遵循单文件 2000 行约束，同 `testharness_notifications` 先例），经
//! `pub(crate)` 复用 `crate::testharness` 执行底座。
//!
//! 用例由 `scripts/fetch-permissions-subset.sh`（pinned WPT rev `c154e12b61`）拉到
//! `wpt-data/permissions/`（gitignored）。跳过 `crashtests/`、跨源 permissions-policy
//! 子帧及依赖未实现 `window.open` / `SharedWorker` 的用例。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

pub(crate) fn permissions_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || relative.contains("/crashtests/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name.contains("-crash")
        || name.contains("permissions-policy")
        || name.contains("non-fully-active")
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    source.contains("window.open(") || source.contains("SharedWorker(")
}

/// Run the imported upstream `permissions/` testharness corpus (`testharness-permissions`).
pub fn run_permissions_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        &["permissions"],
        filter,
        permissions_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            worker_variants: true,
            extended_worker_variants: true,
            window_lane_by_meta: true,
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
