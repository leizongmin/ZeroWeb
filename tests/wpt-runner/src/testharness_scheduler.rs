//! Prioritized Task Scheduling API 上游 testharness 通道（`scheduler/`）。
//!
//! 独立模块（遵循单文件 2000 行约束，同 `testharness_web_locks` 先例），经
//! `pub(crate)` 复用 `crate::testharness` 执行底座。
//!
//! 用例由 `scripts/fetch-scheduler-subset.sh`（pinned WPT rev `c154e12b61`）拉到
//! `wpt-data/scheduler/`（gitignored）。覆盖 `scheduler/` 顶层与
//! `scheduler/tentative/yield/` 的 `.any.js`（window + dedicatedworker 双腿）与
//! `.window.js` / `.html`，跳过跨帧 / detached iframe / `requestIdleCallback` 形态。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

pub(crate) fn scheduler_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || name.ends_with("-manual.html")
        || name.ends_with("-ref.html")
        || name.contains("-crash")
        || name.contains("detach")
        || name.contains("iframe")
        || name.contains("subframe")
        || name.contains("cross-origin")
        || name.contains("same-origin-propagation")
        || name == "yield-priority-idle-callbacks.html"
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    source.contains("window.open(") || source.contains("SharedWorker(")
}

/// Run the imported upstream `scheduler/` testharness corpus (`testharness-scheduler`).
pub fn run_scheduler_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        &["scheduler", "scheduler/tentative/yield"],
        filter,
        scheduler_case_skipped,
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
