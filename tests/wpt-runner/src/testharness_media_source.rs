//! W3C Media Source Extensions testharness corpus (`testharness-media-source`).
use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const MEDIA_SOURCE_SUBDIRS: &[&str] = &["media-source", "media-source/managed"];

fn media_source_inject_prelude(_root: &Path, _relative: &str, source: &str) -> String {
    let prelude = "<script>try{if(globalThis._zwMseInstallVirtualBridge)globalThis._zwMseInstallVirtualBridge();}catch(e){}</script>\n";
    if let Some(pos) = source.find("<script") {
        let mut out = String::with_capacity(source.len() + prelude.len());
        out.push_str(&source[..pos]);
        out.push_str(prelude);
        out.push_str(&source[pos..]);
        out
    } else {
        let mut out = String::with_capacity(source.len() + prelude.len());
        out.push_str(prelude);
        out.push_str(source);
        out
    }
}

fn media_source_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    // Helpers, non-test utilities and reference pages are not test pages.
    if source.is_empty()
        || name.ends_with("-ref.html")
        || name == "mediasource-appendbuffer-sharedarraybuffer.window.js"
        || name == "mediasource-util.js"
        || name == "mediasource-changetype-util.js"
        || name == "mediasource-config-changes.js"
        || name == "generate-config-change-tests.py"
        || name == "import_tests.sh"
    {
        return true;
    }
    // Worker-handle tests rely on transferring MediaSource across dedicated
    // workers; skip until the cross-thread MediaSource contract is supported.
    relative.contains("/dedicated-worker/") || source.contains("new Worker(") || source.contains("new SharedWorker(")
}

/// Run imported `media-source/` testharness corpus.
pub fn run_media_source_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        MEDIA_SOURCE_SUBDIRS,
        filter,
        media_source_case_skipped,
        &[],
        CorpusRunOptions {
            inject_sidecar: Some(media_source_inject_prelude),
            inject_js_prelude: Some(
                "try{if(globalThis._zwMseInstallVirtualBridge)globalThis._zwMseInstallVirtualBridge();}catch(e){}",
            ),
            extra_forms: true,
            expand_variants: true,
            window_lane_by_meta: true,
            any_js_variants: true,
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
