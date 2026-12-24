/// Run imported `encrypted-media/` W3C EME testharness corpus (`testharness-encrypted-media`).
use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const ENCRYPTED_MEDIA_SUBDIRS: &[&str] = &["encrypted-media"];

fn encrypted_media_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    // DRM tests require external licence servers / non-ClearKey CDMs; the
    // permissions-policy tests need WPT's cross-origin policy fixtures.
    if name.starts_with("drm-") || name.contains("permissions-policy") || name.contains("-ref.") {
        return true;
    }
    source.contains("iframe") && source.contains("sandbox")
}

/// Run imported `encrypted-media/` testharness corpus.
pub fn run_encrypted_media_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        ENCRYPTED_MEDIA_SUBDIRS,
        filter,
        encrypted_media_case_skipped,
        &[],
        CorpusRunOptions {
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
