//! W3C WebVTT 上游 testharness 通道（`webvtt/` API 与解析测试页）。
//!
//! 递归扫描 `webvtt/` 下含 testharness 的 HTML 页与 `idlharness.window.js`；
//! 纯渲染 reftest 页不含 testharness，自动跳过。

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
        if entry.path().is_dir() && name != "resources" && name != "support" && name != "tools" {
            subdirs.push(name);
        }
    }
    subdirs.sort();
    for name in subdirs {
        collect_scan_dirs(wpt_root, &dir.join(&name), out);
    }
}

fn webvtt_case_skipped(relative: &str, source: &str) -> bool {
    if !source.contains("testharness") {
        return true;
    }
    if relative.contains("/support/") || relative.contains("/resources/") {
        return true;
    }
    source.contains("window.open(")
}

/// Run imported `webvtt/` testharness corpus (`testharness-webvtt`).
pub fn run_webvtt_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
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
    collect_scan_dirs(wpt_root, Path::new("webvtt"), &mut scan_dirs);
    scan_dirs.sort();
    scan_dirs.dedup();
    let mut cases = Vec::new();
    for subdir in &scan_dirs {
        let Ok(entries) = std::fs::read_dir(wpt_root.join(subdir)) else {
            continue;
        };
        for entry in entries.flatten() {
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
            if filter.is_some_and(|filter| !filter.split('|').any(|part| relative.contains(part))) {
                continue;
            }
            let Ok(source) = read_corpus_to_string(&path) else {
                continue;
            };
            if !is_idl_window_js && webvtt_case_skipped(&relative, &source) {
                continue;
            }
            let results = if is_idl_window_js {
                run_any_js_window_case(wpt_root, &relative, &source, &harness_source)
            } else {
                run_testharness_html_inner(
                    wpt_root,
                    &relative,
                    &source,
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
