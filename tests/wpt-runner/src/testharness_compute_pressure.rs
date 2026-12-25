//! W3C Compute Pressure Level 1 上游 testharness 通道（`compute-pressure/`）。
//!
//! 覆盖 PressureObserver / PressureRecord、idlharness 与压力观察状态机语料；
//! `.window.js` 仅执行 window variant，跳过依赖 RemoteContext HTTP dispatcher
//! 的 dedicated_worker variant。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const COMPUTE_PRESSURE_SUBDIRS: &[&str] = &["compute-pressure"];

fn compute_pressure_variant_skipped(variant: &str) -> bool {
    variant.contains("globalScope=dedicated_worker")
}

fn compute_pressure_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/") || name.contains("-manual.") || name.ends_with("-ref.html") {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported `compute-pressure/` testharness corpus (`testharness-compute-pressure`).
pub fn run_compute_pressure_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        COMPUTE_PRESSURE_SUBDIRS,
        filter,
        compute_pressure_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            worker_variants: true,
            window_lane_by_meta: true,
            any_js_variants: true,
            variant_skipped: Some(compute_pressure_variant_skipped),
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
