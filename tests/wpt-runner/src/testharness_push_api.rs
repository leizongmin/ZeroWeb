//! Push API 上游 testharness 通道（`push-api/`）。
//!
//! 覆盖 PushManager / PushSubscription / Window.pushManager、
//! ServiceWorkerRegistration.pushManager、PushEvent / PushSubscriptionChangeEvent
//! 与 PushMessageData。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const PUSH_API_SUBDIRS: &[&str] = &["push-api"];

fn push_api_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name.ends_with(".worker.js")
    {
        return true;
    }
    // 多源 iframe 用例（thirdPartyIframe 指向 alt.wpt.test / 跨站端口）依赖 wptserve
    // 多 origin 路由；本 runner 单源静态语料 loader 不提供 alt.wpt.test 子文档服务，
    // iframe 脚本不会执行，promise_setup 无限 pending。与其它跨源 iframe 套件同口径排除。
    if relative.starts_with("push-api/cross-origin-") {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported `push-api/` testharness corpus (`testharness-push-api`).
pub fn run_push_api_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        PUSH_API_SUBDIRS,
        filter,
        push_api_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            worker_variants: true,
            window_lane_by_meta: true,
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
