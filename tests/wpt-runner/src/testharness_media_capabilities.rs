//! W3C Media Capabilities API 上游 testharness 通道（`media-capabilities/`）。
//!
//! 独立模块（遵循单文件 2000 行约束，同 `testharness_scheduler` 先例），经
//! `pub(crate)` 复用 `crate::testharness` 执行底座。
//!
//! 用例由 `scripts/fetch-media-capabilities-subset.sh`（pinned WPT rev `c154e12b61`）拉到
//! `wpt-data/media-capabilities/`（gitignored）。跳过 EME（`EncryptedMedia`）及 WebRTC
//! `RTCRtpReceiver`/`RTCRtpSender` 强依赖窗口变体外的全部 `.any.js`（window + dedicatedworker）。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

pub(crate) fn media_capabilities_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name.contains("EncryptedMedia")
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    source.contains("SharedWorker(")
}

/// Run the imported upstream `media-capabilities/` testharness corpus (`testharness-media-capabilities`).
pub fn run_media_capabilities_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        &["media-capabilities"],
        filter,
        media_capabilities_case_skipped,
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
