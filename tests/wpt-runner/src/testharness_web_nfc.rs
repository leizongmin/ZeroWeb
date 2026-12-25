//! Web NFC API 上游 testharness 通道（`web-nfc/`）。
//!
//! 覆盖 `web-nfc/*.window.js`、`*.html` 页面、NDEFRecord/Message/ReadingEvent 与
//! NDEFReader scan/write/makeReadOnly + WebNFCTest mock 语料。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const WEB_NFC_SUBDIRS: &[&str] = &["web-nfc"];

fn web_nfc_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/") || name.contains("-manual.") || name.ends_with("-ref.html") {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported `web-nfc/` testharness corpus (`testharness-web-nfc`).
pub fn run_web_nfc_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        WEB_NFC_SUBDIRS,
        filter,
        web_nfc_case_skipped,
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
