//! WHATWG Notifications API 上游 testharness 通道（`notifications/`）。
//!
//! 独立模块（遵循单文件 2000 行约束，同 `testharness_scheduler` 先例），经
//! `pub(crate)` 复用 `crate::testharness` 执行底座。
//!
//! 用例由 `scripts/fetch-notifications-subset.sh`（pinned WPT rev `c154e12b61`）拉到
//! `wpt-data/notifications/`（gitignored）。跳过 `*-manual.*`、ServiceWorker 强依赖、
//! 跨源子帧及 crash 测试。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

pub(crate) fn notifications_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || relative.contains("/crashtests/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name.contains("-crash")
        || name.contains("cross-origin")
        || name.contains("across-processes")
        || name.contains("registration-association")
        || name.contains("shownotification")
        || name.contains("worker-gc")
        || name.contains("icon-fetch")
        || name.contains("fetch-url-resolve")
        || name == "permissions-non-secure.html"
        || name.ends_with("-sw.js")
        || name == "common.js"
        || name == "instance-checks.js"
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    source.contains("service_worker_test(")
        || source.contains("prepareActiveServiceWorker")
        || source.contains("navigator.serviceWorker")
        || source.contains("SharedWorker(")
}

/// Run the imported upstream `notifications/` testharness corpus (`testharness-notifications`).
pub fn run_notifications_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        &["notifications"],
        filter,
        notifications_case_skipped,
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
