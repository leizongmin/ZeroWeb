/// Run imported `ai/` Built-in AI testharness corpus (`testharness-ai`).
use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const AI_SUBDIRS: &[&str] = &[
    "ai",
    "ai/decision-model",
    "ai/language_detection",
    "ai/language-model",
    "ai/language-model/prompt",
    "ai/language-model/prompt/context",
    "ai/language-model/prompt/empty-inputs",
    "ai/language-model/prompt/multimodal",
    "ai/language-model/prompt/multimodal/audio",
    "ai/language-model/prompt/multimodal/image",
    "ai/language-model/prompt/multimodal/video",
    "ai/language-model/prompt/streaming",
    "ai/language-model/response-constraint",
    "ai/language-model/response-constraint/json-schema",
    "ai/language-model/response-constraint/regex",
    "ai/proofreader",
    "ai/rewriter",
    "ai/semantic_embedder",
    "ai/summarizer",
    "ai/summarizer/speed",
    "ai/translator",
    "ai/writer",
];

fn ai_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || name == "util.js"
        || name == "locale-util.js"
        || name.contains("-iframe")
        || name.contains("detached")
        || name.contains("iframe-helper")
    {
        return true;
    }
    source.contains("createElement('iframe')")
        || source.contains("createElement(\"iframe\")")
        || source.contains("createElement(\"iframe\"")
        || source.contains("<iframe")
}

/// Run imported `ai/` testharness corpus.
pub fn run_ai_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        AI_SUBDIRS,
        filter,
        ai_case_skipped,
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
