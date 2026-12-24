//! Upstream W3C scroll-animations testharness corpus (`testharness-scroll-animations`).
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
        if entry.path().is_dir() && name != "support" && name != "resources" && name != "crashtests" {
            subdirs.push(name);
        }
    }
    subdirs.sort();
    for name in subdirs {
        collect_scan_dirs(wpt_root, &dir.join(&name), out);
    }
}

fn scroll_animations_inject_prelude(source: &str) -> String {
    let prelude = "<script>globalThis.__zwScrollAnimChannel=true;</script>\n";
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

fn scroll_animations_case_skipped(relative: &str, source: &str) -> bool {
    if relative.contains("/support/") || relative.contains("/resources/") || relative.contains("/crashtests/") {
        return true;
    }
    if relative.ends_with("-ref.html") || source.contains("reftest-wait") {
        return true;
    }
    !source.contains("testharness")
}

/// Run imported `scroll-animations/` testharness corpus.
pub fn run_scroll_animations_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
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
    collect_scan_dirs(wpt_root, Path::new("scroll-animations"), &mut scan_dirs);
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
            let is_idl_window_js = file_name == "idlharness.window.js";
            if !is_html && !is_idl_window_js {
                continue;
            }
            let relative = format!("{subdir}/{file_name}");
            if filter.is_some_and(|f| !f.split('|').any(|part| relative.contains(part))) {
                continue;
            }
            let Ok(source) = read_corpus_to_string(&path) else {
                continue;
            };
            if !is_idl_window_js && scroll_animations_case_skipped(&relative, &source) {
                continue;
            }
            let results = if is_idl_window_js {
                let src = format!("globalThis.__zwScrollAnimChannel=true;\n{source}");
                run_any_js_window_case(wpt_root, &relative, &src, &harness_source)
            } else {
                let src = scroll_animations_inject_prelude(&source);
                run_testharness_html_inner(wpt_root, &relative, &src, &harness_source, &[], corpus_case_timeout())
            };
            cases.push((relative, results));
        }
    }
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
