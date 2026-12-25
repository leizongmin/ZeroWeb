//! Web-based Payment Handler API 上游 testharness 通道（`web-based-payment-handler/`）。
//!
//! 覆盖 PaymentManager / ServiceWorkerRegistration.paymentManager、
//! CanMakePaymentEvent / PaymentRequestEvent 构造与 ServiceWorkerGlobalScope 事件。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const WEB_BASED_PAYMENT_HANDLER_SUBDIRS: &[&str] = &["web-based-payment-handler"];

fn web_based_payment_handler_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/payment-app/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name.ends_with(".worker.js")
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported `web-based-payment-handler/` testharness corpus
/// (`testharness-web-based-payment-handler`).
pub fn run_web_based_payment_handler_cases(
    wpt_root: &Path,
    filter: Option<&str>,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        WEB_BASED_PAYMENT_HANDLER_SUBDIRS,
        filter,
        web_based_payment_handler_case_skipped,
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
