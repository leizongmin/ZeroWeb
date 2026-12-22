//! W3C Web Speech API 上游 testharness 通道（`speech-api/`）。
//!
//! 独立模块（遵循单文件 2000 行约束，同 `testharness_scheduler` 先例），经
//! `pub(crate)` 复用 `crate::testharness` 执行底座。
//!
//! 用例由 `scripts/fetch-speech-api-subset.sh`（pinned WPT rev `c154e12b61`）拉到
//! `wpt-data/speech-api/`（gitignored）。跳过 `*-manual.*`、跨帧/detached iframe 与
//! `webspeech.js` 辅助库。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

pub(crate) fn speech_api_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name.contains("detached-iframe")
        || name == "webspeech.js"
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    source.contains("SharedWorker(")
}

/// Run the imported upstream `speech-api/` testharness corpus (`testharness-speech-api`).
pub fn run_speech_api_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        &["speech-api"],
        filter,
        speech_api_case_skipped,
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
