//! WICG WebUSB API 上游 testharness 通道（`webusb/`）。
//!
//! 覆盖 `webusb/*.https.any.js`（window + dedicated worker 变体）、
//! `webusb/*.https.window.js`、各 `USB*` 结果/描述符接口与
//! `navigator.usb.test` 虚拟设备测试 API。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const WEBUSB_SUBDIRS: &[&str] = &["webusb"];

fn webusb_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || relative.contains("/requestDevice/sandboxed_iframe")
        || relative.contains("/getDevices/sandboxed_iframe")
        || name.contains("-manual.")
        || name.contains("permissions-policy")
        || name == "usbDevice-iframe.https.html"
        || name == "usbDevice-worker.https.html"
        || name == "usb.serviceworker.https.html"
        || name.ends_with("-ref.html")
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported `webusb/` testharness corpus (`testharness-webusb`).
pub fn run_webusb_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        WEBUSB_SUBDIRS,
        filter,
        webusb_case_skipped,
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
