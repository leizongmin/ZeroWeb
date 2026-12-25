//! W3C WebMCP 上游 testharness 通道（`webmcp/`）。
//!
//! 覆盖 ModelContext / Tool / ToolActivatedEvent / ToolCancelEvent、
//! imperative/declarative 工具注册与 tool-source。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const WEBMCP_SUBDIRS: &[&str] = &[
    "webmcp",
    "webmcp/declarative",
    "webmcp/imperative",
    "webmcp/tool-source",
];

fn webmcp_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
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

/// Run imported `webmcp/` testharness corpus (`testharness-webmcp`).
pub fn run_webmcp_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        WEBMCP_SUBDIRS,
        filter,
        webmcp_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            worker_variants: true,
            window_lane_by_meta: true,
            inject_sidecar: Some(crate::testharness::inject_csp_sidecar_meta),
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
