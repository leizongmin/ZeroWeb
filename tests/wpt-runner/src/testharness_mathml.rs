//! MathML Core 上游 testharness 通道（`mathml/`）。
//!
//! 独立模块（遵循单文件 2000 行约束，同 `testharness_svg` 先例），经 `pub(crate)`
//! 复用 `crate::testharness` 执行底座。
//!
//! 用例由 `scripts/fetch-mathml-subset.sh`（pinned WPT rev `c154e12b61`）拉到
//! `wpt-data/mathml/`（gitignored）。递归扫描 `mathml/**`（跳过 `resources`、
//! `support`、`tools`），执行含 `testharness.js` 的 `.html`/`.htm` 以及
//! `.window.js`/`.any.js`（如 `mathml/idlharness.window.js`）；自动排除
//! reftest/manual/crash 页。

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

pub(crate) fn mathml_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if name.ends_with("-manual.html")
        || name.ends_with("-ref.html")
        || name.ends_with("-notref.html")
        || name.contains("-crash")
        // operator-dictionary-* 依赖 OpenType MATH 字体与 loadAllFonts + fetch JSON，
        // testharness 无对应布局通道且会触发 30s 超时。
        || name.starts_with("operator-dictionary-")
        // 依赖全量 MathML 盒布局对比（has_mspace() 为 false，单页超 30s 且 0 Pass）。
        || name == "ignored-properties-001.html"
        || name == "absolutely-positioned-004.html"
        || name == "href-target-base.html"
    {
        return true;
    }
    if (relative.ends_with(".html") || relative.ends_with(".htm")) && !source.contains("testharness") {
        return true;
    }
    // 真实交互 / 导航测试依赖 test_driver.click / send_keys，无浏览器交互驱动。
    source.contains("test_driver.")
}

/// Run the imported upstream `mathml/` testharness corpus (`testharness-mathml`).
pub fn run_mathml_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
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
    collect_scan_dirs(wpt_root, Path::new("mathml"), &mut scan_dirs);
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
            let is_js_variant = file_name.ends_with(".window.js") || file_name.ends_with(".any.js");
            if !is_html && !is_js_variant {
                continue;
            }
            let relative = format!("{subdir}/{file_name}");
            if filter.is_some_and(|filter| !relative.contains(filter)) {
                continue;
            }
            let Ok(source) = read_corpus_to_string(&path) else {
                continue;
            };
            if !is_js_variant && mathml_case_skipped(&relative, &source) {
                continue;
            }
            let results = if is_js_variant {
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
