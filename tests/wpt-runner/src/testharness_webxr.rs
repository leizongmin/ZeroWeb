//! W3C WebXR Device API testharness corpus (`testharness-webxr`).
use crate::testharness::{
    HarnessStatus, HarnessSubtestResult, corpus_case_timeout, run_any_js_window_case, run_testharness_html_inner,
};
use crate::wpt_file_loader::read_corpus_to_string;
use std::path::Path;

fn collect_scan_dirs(wpt_root: &Path, dir: &Path, out: &mut Vec<String>) {
    out.push(dir.to_string_lossy().to_string());
    let Ok(entries) = std::fs::read_dir(wpt_root.join(dir)) else {
        return;
    };
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if entry.path().is_dir() && name != "resources" && name != "support" {
            subdirs.push(name);
        }
    }
    subdirs.sort();
    for name in subdirs {
        collect_scan_dirs(wpt_root, &dir.join(&name), out);
    }
}

fn webxr_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/") || relative.contains("/support/") {
        return true;
    }
    if name.contains("-manual.") || name.ends_with("-ref.html") || source.contains("reftest-wait") {
        return true;
    }
    if name.contains(".http.") || relative.contains("/http/") {
        return true;
    }
    // Files requiring a non-testharness harness or service worker/iframe cross-origin
    // aren't runnable in the single-page corpus lane.
    if !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported `webxr/` testharness corpus.
pub fn run_webxr_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let harness_source = match read_corpus_to_string(wpt_root.join("resources/testharness.js")) {
        Ok(source) => source,
        Err(error) => {
            return vec![(
                "resources/testharness.js".to_string(),
                vec![HarnessSubtestResult {
                    name: "load testharness.js".into(),
                    status: HarnessStatus::Fail,
                    message: Some(error.to_string()),
                }],
            )];
        }
    };
    let mut scan_dirs = Vec::new();
    collect_scan_dirs(wpt_root, Path::new("webxr"), &mut scan_dirs);
    scan_dirs.sort();
    scan_dirs.dedup();
    let mut cases = Vec::new();
    for subdir in &scan_dirs {
        let Ok(entries) = std::fs::read_dir(wpt_root.join(subdir)) else {
            continue;
        };
        let mut files: Vec<_> = entries.flatten().collect();
        files.sort_by_key(|e| e.file_name());
        for entry in files {
            let path = entry.path();
            if path.is_dir() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().to_string();
            let is_html = file_name.ends_with(".html") || file_name.ends_with(".htm");
            let is_idl_js = file_name.ends_with("idlharness.https.window.js");
            if !is_html && !is_idl_js {
                continue;
            }
            let relative = format!("{subdir}/{file_name}");
            if filter.is_some_and(|f| !f.split('|').any(|part| relative.contains(part))) {
                continue;
            }
            let Ok(source) = read_corpus_to_string(&path) else {
                continue;
            };
            if !is_idl_js && webxr_case_skipped(&relative, &source) {
                continue;
            }
            let results = if is_idl_js {
                run_any_js_window_case(wpt_root, &relative, &source, &harness_source)
            } else {
                let mut page_source = source;
                let headers_rel = format!("{relative}.headers");
                if let Ok(headers) = read_corpus_to_string(wpt_root.join(&headers_rel)) {
                    let lower = headers.to_ascii_lowercase();
                    if lower.contains("permissions-policy") && lower.contains("xr-spatial-tracking=()") {
                        page_source = page_source.replacen(
                            "<script",
                            "<script>globalThis.__zwXrSpatialTrackingDisabled = true;</script><script",
                            1,
                        );
                    }
                }
                run_testharness_html_inner(
                    wpt_root,
                    &relative,
                    &page_source,
                    &harness_source,
                    &[],
                    corpus_case_timeout(),
                )
            };
            cases.push((relative, results));
        }
    }
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
