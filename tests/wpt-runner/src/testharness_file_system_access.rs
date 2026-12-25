//! WICG File System Access API 上游 testharness 通道（`file-system-access/`）。
//!
//! 覆盖 FileSystemHandle 权限查询、show*Picker 参数校验、getDirectory、
//! idlharness 与 sandboxed move 语料；manual/跨源/opaque-origin 语料按口径跳过。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const FILE_SYSTEM_ACCESS_SUBDIRS: &[&str] = &["file-system-access"];

fn file_system_access_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || relative.contains("/script-tests/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name == "opaque-origin.https.window.js"
        || name == "showPicker-cross-origin.https.window.js"
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported `file-system-access/` testharness corpus (`testharness-file-system-access`).
pub fn run_file_system_access_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        FILE_SYSTEM_ACCESS_SUBDIRS,
        filter,
        file_system_access_case_skipped,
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
