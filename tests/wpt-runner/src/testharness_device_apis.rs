//! W3C Badging / Geolocation / Screen Wake Lock / Battery Status / Screen Orientation /
//! Generic Sensor 家族上游 testharness 通道。
//!
//! 独立模块（遵循单文件 2000 行约束，同 `testharness_gamepad` 先例），经
//! `pub(crate)` 复用 `crate::testharness` 执行底座。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

pub(crate) fn device_api_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || relative.contains("/support/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name.contains("permissions-policy")
        || name.contains("permission-policy")
        || name.contains("cross-origin")
        || name.contains("cross_origin")
        || name.contains("non-fully-active")
        || name.contains("not-fully-active")
        || name.contains("iframe-access")
        || name.contains("subframe")
        || name.contains("detached")
        || name.ends_with("-tests.js")
        || name.ends_with("-test.sub.js")
        || name.ends_with("-tests.sub.js")
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    source.contains("SharedWorker(")
}

fn run_single_device_suite(
    wpt_root: &Path,
    subdir: &str,
    filter: Option<&str>,
    worker_variants: bool,
) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        &[subdir],
        filter,
        device_api_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            worker_variants,
            window_lane_by_meta: true,
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}

/// Run imported `badging/` testharness corpus (`testharness-badging`).
pub fn run_badging_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_single_device_suite(wpt_root, "badging", filter, true)
}

/// Run imported `geolocation/` testharness corpus (`testharness-geolocation`).
pub fn run_geolocation_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_single_device_suite(wpt_root, "geolocation", filter, false)
}

/// Run imported `screen-wake-lock/` testharness corpus (`testharness-screen-wake-lock`).
pub fn run_screen_wake_lock_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_single_device_suite(wpt_root, "screen-wake-lock", filter, false)
}

/// Run imported `battery-status/` testharness corpus (`testharness-battery-status`).
pub fn run_battery_status_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_single_device_suite(wpt_root, "battery-status", filter, false)
}

/// Run imported `screen-orientation/` testharness corpus (`testharness-screen-orientation`).
pub fn run_screen_orientation_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_single_device_suite(wpt_root, "screen-orientation", filter, false)
}

/// Run imported `generic-sensor/` testharness corpus (`testharness-generic-sensor`).
pub fn run_generic_sensor_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_single_device_suite(wpt_root, "generic-sensor", filter, false)
}

/// Run imported `accelerometer/` testharness corpus (`testharness-accelerometer`).
pub fn run_accelerometer_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_single_device_suite(wpt_root, "accelerometer", filter, false)
}

/// Run imported `magnetometer/` testharness corpus (`testharness-magnetometer`).
pub fn run_magnetometer_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_single_device_suite(wpt_root, "magnetometer", filter, false)
}

/// Run imported `orientation-sensor/` testharness corpus (`testharness-orientation-sensor`).
pub fn run_orientation_sensor_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_single_device_suite(wpt_root, "orientation-sensor", filter, false)
}

/// Run imported `gyroscope/` testharness corpus (`testharness-gyroscope`).
pub fn run_gyroscope_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_single_device_suite(wpt_root, "gyroscope", filter, false)
}

/// Run imported `ambient-light/` testharness corpus (`testharness-ambient-light`).
pub fn run_ambient_light_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    run_single_device_suite(wpt_root, "ambient-light", filter, false)
}
