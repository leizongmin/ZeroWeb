//! ZeroBrowser — 基于 Rust 的跨平台浏览器应用
//!
//! M11 里程碑：完整浏览器应用，连接 BrowserShell（数据模型）、
//! WebView（页面渲染）和 HostRuntime（窗口管理）。

#![cfg_attr(test, allow(unused_imports))]
#![cfg_attr(test, allow(unused_variables))]
// Windows 子系统选择（编译期）：
// - 默认（打包发布）：GUI 子系统，双击 .exe 不弹控制台黑窗。
// - 启用 `windows-console` feature（开发脚本 browser.ps1 / browser-cpu.ps1）：
//   console 子系统，tracing 日志直接输出到调用方控制台，Ctrl+C 可终止。
// 测试构建始终保留 console 子系统（否则 test 输出不可见）。
// 注意：zero-renderer.exe 始终用 GUI 子系统（由 browser 通过管道 spawn，不能弹窗）。
#![cfg_attr(
    all(windows, not(test), not(feature = "windows-console")),
    windows_subsystem = "windows"
)]
#![allow(unused_comparisons)]
#![allow(clippy::collapsible_if)]
#![allow(clippy::absurd_extreme_comparisons)]
// WIP：多进程后端（ProcessTabBackend 部分 API）与 tab_js_worker 线程 worker 脚本路径
// 尚未全量接线，存在未用方法/字段/变体；T4/T5 统一脚本/帧后评估删除或接线。
#![allow(dead_code)]

mod addressbar_smoke;
mod app;
mod app_click_injector;
mod clipboard;
mod colors;
mod compositor_client;
mod data_smoke;
mod download_smoke;
mod favicon_fetch;
mod fetch_proxy;
mod find_smoke;
mod gpu_crash_guard;
mod gui_smoke;
mod headless;
mod image_save_fetch;
mod input_keys;
mod layout;
mod mem_trace;
mod menu_zoom_smoke;
mod page_find;
mod page_scroll;
mod page_selection;
mod pages;
mod paint_ipc;
mod parity_smoke;
mod process_backend;
mod service_worker_owner;
mod shutdown_signal;
mod smoke_capture;
mod tab_chrome;
mod tab_favicon;
#[cfg(any(test, feature = "test-support"))]
mod tab_js_worker;
mod tab_manager;
#[cfg(any(test, feature = "test-support"))]
mod tab_scripts;
mod tab_smoke;
mod tab_snapshot;
#[cfg(any(test, feature = "test-support"))]
mod tab_worker;
#[cfg(not(any(test, feature = "test-support")))]
#[path = "tab_worker_stub.rs"]
mod tab_worker;
mod text_input;
mod text_metrics;
mod ui_driver;
mod ui_icons;
mod view_source_fetch;
#[cfg(target_os = "windows")]
mod windows_titlebar;

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use zero_host_runtime::event::AppEvent;
use zero_host_runtime::window::{HostRuntime, WindowConfig};
use zero_render_foundation::config::RenderMode;

use app::BrowserApp;
use app::WindowChromeAction;

/// 单个 Browser 日志文件的最大大小；达到后轮转，避免 GUI 版日志无限增长。
const BROWSER_LOG_MAX_BYTES: u64 = 10 * 1024 * 1024;
/// 保留的历史 Browser 日志数量（`.1` 最新，`.5` 最旧）。
const BROWSER_LOG_BACKUP_COUNT: usize = 5;

// --- CLI 参数 ---

struct CliArgs {
    render_mode: RenderMode,
    /// CLI 或 `ZEROWEB_RENDERER` 显式指定过渲染模式——GPU 崩溃守卫据此放行
    /// （显式 gpu 清除崩溃标记立即重试；auto 默认才受标记约束）。
    render_mode_explicit: bool,
    scale_override: Option<f32>,
    headless: bool,
    remote_debugging_port: u16,
    /// opt-in CDP 认证令牌（renderer-trust-boundary 待决项的非破坏部分）：
    /// 设置后客户端首条消息须带 `token` 字段，否则拒答 -32001。默认不设（保持
    /// Chrome 同款本地端口形态，不破坏既有自动化客户端）。
    remote_debugging_token: Option<String>,
    viewport_width: f32,
    viewport_height: f32,
    /// 与 WPT reftest 对齐：CPU 光栅化 + 1.0 缩放（便于肉眼对比 product-smoke）。
    wpt_parity: bool,
    /// 显式启用真实窗口最终帧产品 smoke，并在成功呈现后写入 PNG。
    smoke_capture: Option<PathBuf>,
    /// 显式启用真实网站 compositor GUI 操作 smoke。
    gui_smoke: Option<gui_smoke::GuiSmokeConfig>,
    /// 显式启用 Chrome 一致性真实窗口交互场景。
    parity_smoke: Option<parity_smoke::ParitySmokeConfig>,
    /// 显式启用标签族/导航控制真实窗口 smoke。
    tab_smoke: Option<tab_smoke::TabSmokeConfig>,
    /// 显式启用地址栏真实窗口 smoke。
    addressbar_smoke: Option<addressbar_smoke::AddressbarSmokeConfig>,
    /// 显式启用下载管理器真实窗口 smoke。
    download_smoke: Option<download_smoke::DownloadSmokeConfig>,
    /// 显式启用右键菜单/缩放真实窗口 smoke。
    menu_zoom_smoke: Option<menu_zoom_smoke::MenuZoomSmokeConfig>,
    /// 显式启用页面查找真实窗口 smoke。
    find_smoke: Option<find_smoke::FindSmokeConfig>,
    /// 显式启用数据面真实窗口 smoke。
    data_smoke: Option<data_smoke::DataSmokeConfig>,
    /// 显式启用脚本化真实窗口 UI 驱动器（JSONL 动作 → 真实输入路径）。
    ui_driver: Option<ui_driver::UiDriverConfig>,
    /// CLI 位置参数：启动 URL（对齐 Chrome `zero-browser <url>` 启动行为）。
    startup_url: Option<String>,
    /// 显式触发本地源更新检查与应用（交付闭环 RFC FR-7；值为更新源目录）。
    check_updates: Option<PathBuf>,
    /// 显式回滚到上一版本（交付闭环 RFC FR-3）。
    rollback_update: bool,
    /// FR-5：列举本地崩溃报告（预览面），然后退出。
    list_crash_reports: bool,
    /// FR-5：删除指定崩溃报告，然后退出。
    delete_crash_report: Option<String>,
    /// FR-5/FR-6：导出反馈包（IF-4）到指定目录，然后退出。
    export_feedback: Option<PathBuf>,
    /// 反馈包形态（RFC §4.4）：zip 为 IF-4 原始形态，dir 为 S4 回退缺省。
    export_format: ExportFormat,
    /// 导出勾选的报告文件名（可重复；缺省导出全部）。
    feedback_reports: Vec<String>,
    /// 导出附带会话摘要（tab 计数，不含 URL）。
    include_session_summary: bool,
    /// 会话摘要含各 tab URL（隐含 `--include-session-summary`；NFR-1 须显式勾选）。
    include_session_urls: bool,
    /// 独立 profile 根目录：配置/存储/缓存收敛其下，覆盖同名 ZERO_* 环境变量。
    profile: Option<PathBuf>,
}

/// 反馈包导出形态（RFC §4.4）：缺省目录形态保持 S4/M4 证据可复现，zip 为
/// IF-4 原始形态（stored 不压缩，零新依赖）的显式 opt-in。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExportFormat {
    Dir,
    Zip,
}

impl ExportFormat {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "dir" => Ok(Self::Dir),
            "zip" => Ok(Self::Zip),
            _ => Err(format!("--export-format must be dir or zip, got: {value}")),
        }
    }
}

/// 把 `--profile` 目录落实为隔离环境变量，返回绝对化的 profile 根。
///
/// 布局契约：配置=根（`zeroweb` 子目录）、存储=根/`storage`、缓存=根/`cache`。
/// CLI 显式给出 profile 即覆盖既有 ZERO_* 环境变量（与 Chrome `--user-data-dir`
/// 语义一致）；相对路径按当前工作目录绝对化，避免相对值被平台层静默忽略后
/// 回落真实用户目录。renderer 子进程经 env 继承同一隔离。
fn apply_profile(profile: &Path) -> Result<PathBuf, String> {
    let root = std::path::absolute(profile)
        .map_err(|error| format!("--profile {}: cannot resolve path: {error}", profile.display()))?;
    // SAFETY: main 启动期单线程点，先于任何线程与 renderer 子进程创建。
    unsafe {
        std::env::set_var("ZERO_CONFIG_DIR", &root);
        std::env::set_var("ZERO_STORAGE_DIR", root.join("storage"));
        std::env::set_var("ZERO_CACHE_DIR", root.join("cache"));
    }
    Ok(root)
}

fn parse_args() -> Result<CliArgs, String> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print_usage();
        std::process::exit(0);
    }
    if args.iter().any(|arg| arg == "--version") {
        println!("{}", zero_product_version::version_string());
        std::process::exit(0);
    }
    parse_args_from(args, RenderMode::from_env()?)
}

fn parse_args_from(
    args: impl IntoIterator<Item = String>,
    env_render_mode: Option<RenderMode>,
) -> Result<CliArgs, String> {
    let mut args = args.into_iter();
    let mut render_mode = None;
    let mut scale_override = None;
    let mut headless = false;
    let mut remote_debugging_port = 0u16;
    let mut remote_debugging_token = None;
    let mut viewport_width = 800.0f32;
    let mut viewport_height = 600.0f32;
    let mut wpt_parity = false;
    let mut smoke_capture = None;
    let mut gui_smoke_url = None;
    let mut gui_smoke_dir = None;
    let mut tab_smoke_url_one = None;
    let mut tab_smoke_url_two = None;
    let mut tab_smoke_dir = None;
    let mut addressbar_smoke_base = None;
    let mut addressbar_smoke_dir = None;
    let mut download_smoke_base = None;
    let mut download_smoke_dir = None;
    let mut menu_zoom_smoke_base = None;
    let mut menu_zoom_smoke_dir = None;
    let mut find_smoke_base = None;
    let mut find_smoke_dir = None;
    let mut data_smoke_base = None;
    let mut data_smoke_dir = None;
    let mut ui_driver_script: Option<PathBuf> = None;
    let mut ui_driver_out: Option<PathBuf> = None;
    let mut parity_scenario = None;
    let mut parity_output_dir = None;
    let mut startup_url: Option<String> = None;
    let mut check_updates: Option<PathBuf> = None;
    let mut list_crash_reports = false;
    let mut delete_crash_report: Option<String> = None;
    let mut export_feedback: Option<PathBuf> = None;
    let mut export_format = ExportFormat::Dir;
    let mut feedback_reports: Vec<String> = Vec::new();
    let mut include_session_summary = false;
    let mut include_session_urls = false;
    let mut rollback_update = false;
    let mut profile = None;

    while let Some(arg) = args.next() {
        if arg == "--single-process" || arg == "--multi-process" {
            return Err(format!(
                "{arg} is no longer supported; ZeroBrowser always uses isolated renderer processes"
            ));
        }

        // CLI 位置参数 = 启动 URL（此前被静默丢弃，导致 zero-browser <url> 停在新标签页）。
        if !arg.starts_with("--") {
            if startup_url.is_some() {
                return Err("multiple startup URLs provided; only one is supported".to_string());
            }
            startup_url = Some(arg);
            continue;
        }

        if let Some(value) = arg.strip_prefix("--renderer=") {
            render_mode = Some(value.parse()?);
            continue;
        }

        if arg == "--renderer" {
            let value = args
                .next()
                .ok_or_else(|| format!("--renderer requires {}", RenderMode::values()))?;
            render_mode = Some(value.parse()?);
        }

        if let Some(value) = arg.strip_prefix("--scale=") {
            let s = value.parse::<f32>().map_err(|_| format!("invalid scale: {value}"))?;
            if s <= 0.0 || !s.is_finite() {
                return Err(format!("scale must be positive: {s}"));
            }
            scale_override = Some(s);
        }

        if arg == "--headless" {
            headless = true;
        }

        if let Some(value) = arg.strip_prefix("--remote-debugging-port=") {
            remote_debugging_port = value.parse::<u16>().map_err(|_| format!("invalid port: {value}"))?;
        }

        if arg == "--remote-debugging-port" {
            let value = args
                .next()
                .ok_or_else(|| "--remote-debugging-port requires a port number".to_string())?;
            remote_debugging_port = value.parse::<u16>().map_err(|_| format!("invalid port: {value}"))?;
        }

        if let Some(value) = arg.strip_prefix("--remote-debugging-token=") {
            remote_debugging_token = Some(value.to_string());
        }

        if arg == "--remote-debugging-token" {
            let value = args
                .next()
                .ok_or_else(|| "--remote-debugging-token requires a token value".to_string())?;
            remote_debugging_token = Some(value.to_string());
        }

        if arg == "--wpt-parity" {
            wpt_parity = true;
        }

        if let Some(value) = arg.strip_prefix("--check-updates=") {
            if value.is_empty() {
                return Err("--check-updates requires a local source directory".to_string());
            }
            check_updates = Some(PathBuf::from(value));
        }

        if arg == "--rollback-update" {
            rollback_update = true;
        }

        if let Some(value) = arg.strip_prefix("--profile=") {
            if value.is_empty() {
                return Err("--profile requires a directory".to_string());
            }
            profile = Some(PathBuf::from(value));
        }

        if arg == "--profile" {
            let value = args
                .next()
                .ok_or_else(|| "--profile requires a directory".to_string())?;
            if value.is_empty() {
                return Err("--profile requires a directory".to_string());
            }
            profile = Some(PathBuf::from(value));
        }

        if arg == "--list-crash-reports" {
            list_crash_reports = true;
        }

        if let Some(value) = arg.strip_prefix("--delete-crash-report=") {
            if value.is_empty() {
                return Err("--delete-crash-report requires a report file name".to_string());
            }
            delete_crash_report = Some(value.to_string());
        }

        if let Some(value) = arg.strip_prefix("--export-feedback=") {
            if value.is_empty() {
                return Err("--export-feedback requires a target directory".to_string());
            }
            export_feedback = Some(PathBuf::from(value));
        }

        if let Some(value) = arg.strip_prefix("--export-format=") {
            export_format = ExportFormat::parse(value)?;
        }

        if let Some(value) = arg.strip_prefix("--feedback-report=") {
            if value.is_empty() {
                return Err("--feedback-report requires a report file name".to_string());
            }
            feedback_reports.push(value.to_string());
        }

        if arg == "--include-session-summary" {
            include_session_summary = true;
        }

        if arg == "--include-session-urls" {
            include_session_urls = true;
        }

        if let Some(value) = arg.strip_prefix("--viewport-width=") {
            viewport_width = value.parse::<f32>().map_err(|_| format!("invalid width: {value}"))?;
            if viewport_width <= 0.0 || !viewport_width.is_finite() {
                return Err(format!("viewport width must be positive: {viewport_width}"));
            }
        }

        if let Some(value) = arg.strip_prefix("--viewport-height=") {
            viewport_height = value.parse::<f32>().map_err(|_| format!("invalid height: {value}"))?;
            if viewport_height <= 0.0 || !viewport_height.is_finite() {
                return Err(format!("viewport height must be positive: {viewport_height}"));
            }
        }

        if let Some(value) = arg.strip_prefix("--smoke-capture=") {
            if value.is_empty() {
                return Err("--smoke-capture requires a PNG path".to_string());
            }
            smoke_capture = Some(PathBuf::from(value));
        }

        if arg == "--smoke-capture" {
            let value = args
                .next()
                .ok_or_else(|| "--smoke-capture requires a PNG path".to_string())?;
            if value.is_empty() {
                return Err("--smoke-capture requires a PNG path".to_string());
            }
            smoke_capture = Some(PathBuf::from(value));
        }

        if let Some(value) = arg.strip_prefix("--gui-smoke-url=") {
            gui_smoke_url = Some(value.to_string());
        }

        if arg == "--gui-smoke-url" {
            gui_smoke_url = Some(
                args.next()
                    .ok_or_else(|| "--gui-smoke-url requires an HTTP(S) URL".to_string())?,
            );
        }

        if let Some(value) = arg.strip_prefix("--gui-smoke-dir=") {
            gui_smoke_dir = Some(PathBuf::from(value));
        }

        if arg == "--gui-smoke-dir" {
            gui_smoke_dir =
                Some(PathBuf::from(args.next().ok_or_else(|| {
                    "--gui-smoke-dir requires a directory path".to_string()
                })?));
        }

        if let Some(value) = arg.strip_prefix("--tab-smoke-url-one=") {
            tab_smoke_url_one = Some(value.to_string());
        }

        if arg == "--tab-smoke-url-one" {
            tab_smoke_url_one = Some(
                args.next()
                    .ok_or_else(|| "--tab-smoke-url-one requires an HTTP(S) URL".to_string())?,
            );
        }

        if let Some(value) = arg.strip_prefix("--tab-smoke-url-two=") {
            tab_smoke_url_two = Some(value.to_string());
        }

        if arg == "--tab-smoke-url-two" {
            tab_smoke_url_two = Some(
                args.next()
                    .ok_or_else(|| "--tab-smoke-url-two requires an HTTP(S) URL".to_string())?,
            );
        }

        if let Some(value) = arg.strip_prefix("--tab-smoke-dir=") {
            tab_smoke_dir = Some(PathBuf::from(value));
        }

        if arg == "--tab-smoke-dir" {
            tab_smoke_dir =
                Some(PathBuf::from(args.next().ok_or_else(|| {
                    "--tab-smoke-dir requires a directory path".to_string()
                })?));
        }

        if let Some(value) = arg.strip_prefix("--addressbar-smoke-base=") {
            addressbar_smoke_base = Some(value.to_string());
        }

        if arg == "--addressbar-smoke-base" {
            addressbar_smoke_base = Some(
                args.next()
                    .ok_or_else(|| "--addressbar-smoke-base requires an HTTP(S) origin".to_string())?,
            );
        }

        if let Some(value) = arg.strip_prefix("--addressbar-smoke-dir=") {
            addressbar_smoke_dir = Some(PathBuf::from(value));
        }

        if arg == "--addressbar-smoke-dir" {
            addressbar_smoke_dir =
                Some(PathBuf::from(args.next().ok_or_else(|| {
                    "--addressbar-smoke-dir requires a directory path".to_string()
                })?));
        }

        if let Some(value) = arg.strip_prefix("--download-smoke-base=") {
            download_smoke_base = Some(value.to_string());
        }

        if arg == "--download-smoke-base" {
            download_smoke_base = Some(
                args.next()
                    .ok_or_else(|| "--download-smoke-base requires an HTTP(S) origin".to_string())?,
            );
        }

        if let Some(value) = arg.strip_prefix("--download-smoke-dir=") {
            download_smoke_dir = Some(PathBuf::from(value));
        }

        if arg == "--download-smoke-dir" {
            download_smoke_dir =
                Some(PathBuf::from(args.next().ok_or_else(|| {
                    "--download-smoke-dir requires a directory path".to_string()
                })?));
        }

        if let Some(value) = arg.strip_prefix("--menu-zoom-smoke-base=") {
            menu_zoom_smoke_base = Some(value.to_string());
        }

        if arg == "--menu-zoom-smoke-base" {
            menu_zoom_smoke_base = Some(
                args.next()
                    .ok_or_else(|| "--menu-zoom-smoke-base requires an HTTP(S) origin".to_string())?,
            );
        }

        if let Some(value) = arg.strip_prefix("--menu-zoom-smoke-dir=") {
            menu_zoom_smoke_dir = Some(PathBuf::from(value));
        }

        if arg == "--menu-zoom-smoke-dir" {
            menu_zoom_smoke_dir =
                Some(PathBuf::from(args.next().ok_or_else(|| {
                    "--menu-zoom-smoke-dir requires a directory path".to_string()
                })?));
        }

        if let Some(value) = arg.strip_prefix("--find-smoke-base=") {
            find_smoke_base = Some(value.to_string());
        }

        if arg == "--find-smoke-base" {
            find_smoke_base = Some(
                args.next()
                    .ok_or_else(|| "--find-smoke-base requires an HTTP(S) origin".to_string())?,
            );
        }

        if let Some(value) = arg.strip_prefix("--find-smoke-dir=") {
            find_smoke_dir = Some(PathBuf::from(value));
        }

        if arg == "--find-smoke-dir" {
            find_smoke_dir =
                Some(PathBuf::from(args.next().ok_or_else(|| {
                    "--find-smoke-dir requires a directory path".to_string()
                })?));
        }

        if let Some(value) = arg.strip_prefix("--data-smoke-base=") {
            data_smoke_base = Some(value.to_string());
        }

        if arg == "--data-smoke-base" {
            data_smoke_base = Some(
                args.next()
                    .ok_or_else(|| "--data-smoke-base requires an HTTP(S) origin".to_string())?,
            );
        }

        if let Some(value) = arg.strip_prefix("--data-smoke-dir=") {
            data_smoke_dir = Some(PathBuf::from(value));
        }

        if arg == "--data-smoke-dir" {
            data_smoke_dir =
                Some(PathBuf::from(args.next().ok_or_else(|| {
                    "--data-smoke-dir requires a directory path".to_string()
                })?));
        }

        if let Some(value) = arg.strip_prefix("--ui-driver-script=") {
            ui_driver_script = Some(PathBuf::from(value));
        }

        if arg == "--ui-driver-script" {
            ui_driver_script =
                Some(PathBuf::from(args.next().ok_or_else(|| {
                    "--ui-driver-script requires a JSONL script path".to_string()
                })?));
        }

        if let Some(value) = arg.strip_prefix("--ui-driver-out=") {
            ui_driver_out = Some(PathBuf::from(value));
        }

        if arg == "--ui-driver-out" {
            ui_driver_out =
                Some(PathBuf::from(args.next().ok_or_else(|| {
                    "--ui-driver-out requires a directory path".to_string()
                })?));
        }

        if let Some(value) = arg.strip_prefix("--parity-scenario=") {
            parity_scenario = Some(PathBuf::from(value));
        }

        if arg == "--parity-scenario" {
            parity_scenario = Some(PathBuf::from(
                args.next()
                    .ok_or_else(|| "--parity-scenario requires a JSON path".to_string())?,
            ));
        }

        if let Some(value) = arg.strip_prefix("--parity-output-dir=") {
            parity_output_dir = Some(PathBuf::from(value));
        }

        if arg == "--parity-output-dir" {
            parity_output_dir =
                Some(PathBuf::from(args.next().ok_or_else(|| {
                    "--parity-output-dir requires a directory path".to_string()
                })?));
        }
    }

    let cli_render_mode = render_mode;
    let cli_scale = scale_override;
    let mut render_mode = cli_render_mode.or(env_render_mode).unwrap_or_default();
    let mut scale_override = cli_scale;
    // make browser / browser.ps1 默认 --renderer=gpu；make browser-cpu / browser-cpu.ps1 传 --renderer=cpu。
    if wpt_parity {
        if cli_render_mode.is_none() {
            render_mode = RenderMode::Cpu;
        }
        if cli_scale.is_none() {
            scale_override = Some(1.0);
        }
    }
    let gui_smoke = match (gui_smoke_url, gui_smoke_dir) {
        (Some(url), Some(output_dir)) => Some(gui_smoke::GuiSmokeConfig::new(url, output_dir)?),
        (None, None) => None,
        _ => {
            return Err("--gui-smoke-url and --gui-smoke-dir must be provided together".to_string());
        }
    };
    let parity_smoke = match (parity_scenario, parity_output_dir) {
        (Some(scenario), Some(output_dir)) => Some(parity_smoke::ParitySmokeConfig::load(scenario, output_dir)?),
        (None, None) => None,
        _ => {
            return Err("--parity-scenario and --parity-output-dir must be provided together".to_string());
        }
    };
    let tab_smoke = match (tab_smoke_url_one, tab_smoke_url_two, tab_smoke_dir) {
        (Some(url_one), Some(url_two), Some(output_dir)) => {
            Some(tab_smoke::TabSmokeConfig::new(url_one, url_two, output_dir)?)
        }
        (None, None, None) => None,
        _ => {
            return Err(
                "--tab-smoke-url-one, --tab-smoke-url-two and --tab-smoke-dir must be provided together".to_string(),
            );
        }
    };
    let addressbar_smoke = match (addressbar_smoke_base, addressbar_smoke_dir) {
        (Some(base), Some(output_dir)) => Some(addressbar_smoke::AddressbarSmokeConfig::new(base, output_dir)?),
        (None, None) => None,
        _ => {
            return Err("--addressbar-smoke-base and --addressbar-smoke-dir must be provided together".to_string());
        }
    };
    let download_smoke = match (download_smoke_base, download_smoke_dir) {
        (Some(base), Some(output_dir)) => Some(download_smoke::DownloadSmokeConfig::new(base, output_dir)?),
        (None, None) => None,
        _ => {
            return Err("--download-smoke-base and --download-smoke-dir must be provided together".to_string());
        }
    };
    let menu_zoom_smoke = match (menu_zoom_smoke_base, menu_zoom_smoke_dir) {
        (Some(base), Some(output_dir)) => Some(menu_zoom_smoke::MenuZoomSmokeConfig::new(base, output_dir)?),
        (None, None) => None,
        _ => {
            return Err("--menu-zoom-smoke-base and --menu-zoom-smoke-dir must be provided together".to_string());
        }
    };
    let find_smoke = match (find_smoke_base, find_smoke_dir) {
        (Some(base), Some(output_dir)) => Some(find_smoke::FindSmokeConfig::new(base, output_dir)?),
        (None, None) => None,
        _ => {
            return Err("--find-smoke-base and --find-smoke-dir must be provided together".to_string());
        }
    };
    let data_smoke = match (data_smoke_base, data_smoke_dir) {
        (Some(base), Some(output_dir)) => Some(data_smoke::DataSmokeConfig::new(base, output_dir)?),
        (None, None) => None,
        _ => {
            return Err("--data-smoke-base and --data-smoke-dir must be provided together".to_string());
        }
    };
    let ui_driver = match (ui_driver_script, ui_driver_out) {
        (Some(script), Some(output_dir)) => Some(ui_driver::UiDriverConfig::new(script, output_dir)?),
        (None, None) => None,
        _ => {
            return Err("--ui-driver-script and --ui-driver-out must be provided together".to_string());
        }
    };
    let smoke_modes = usize::from(smoke_capture.is_some())
        + usize::from(gui_smoke.is_some())
        + usize::from(parity_smoke.is_some())
        + usize::from(tab_smoke.is_some())
        + usize::from(addressbar_smoke.is_some())
        + usize::from(download_smoke.is_some())
        + usize::from(menu_zoom_smoke.is_some())
        + usize::from(find_smoke.is_some())
        + usize::from(ui_driver.is_some());
    if smoke_modes > 1 {
        return Err(
            "smoke modes (capture/gui/parity/tab/addressbar/download/menu-zoom/find/ui-driver) are mutually exclusive"
                .to_string(),
        );
    }
    if smoke_modes > 0 {
        if headless {
            return Err("GUI smoke requires a real window".to_string());
        }
        let gpu_dmabuf_smoke = zero_runtime_config::enabled_when_true("ZERO_BROWSER_GPU_DMABUF_SMOKE");
        if gpu_dmabuf_smoke && render_mode == RenderMode::Cpu {
            return Err("GPU dma-buf smoke requires --renderer=gpu|auto --scale=1".to_string());
        }
        if scale_override != Some(1.0) {
            return Err("GUI smoke requires --scale=1".to_string());
        }
    }
    Ok(CliArgs {
        render_mode,
        render_mode_explicit: cli_render_mode.is_some() || env_render_mode.is_some(),
        scale_override,
        headless,
        remote_debugging_port,
        remote_debugging_token,
        viewport_width,
        viewport_height,
        wpt_parity,
        smoke_capture,
        gui_smoke,
        parity_smoke,
        tab_smoke,
        addressbar_smoke,
        download_smoke,
        menu_zoom_smoke,
        find_smoke,
        data_smoke,
        ui_driver,
        startup_url,
        check_updates,
        rollback_update,
        list_crash_reports,
        delete_crash_report,
        export_feedback,
        export_format,
        feedback_reports,
        include_session_summary,
        include_session_urls,
        profile,
    })
}

fn print_usage() {
    println!(
        "Usage: zero-browser [options] [url]

Arguments:
  <url>                          Navigate to this URL once the window is ready
                                 (headless: loaded as the initial tab);
                                 normalized like address bar input

Options:
  --renderer=<mode>              Choose rendering backend ({})
  --scale=<factor>               Override window scale factor (e.g. --scale=2 for HiDPI)
  --headless                     Run without a window (remote debugging mode)
  --remote-debugging-port=<port> CDP endpoint (headless: on by default at 9222;
                                 GUI: opt-in switch, auxiliary session, loopback only)
  --viewport-width=<px>          Headless/GUI smoke page viewport width (default: 800)
  --viewport-height=<px>         Headless/GUI smoke page viewport height (default: 600)
  --wpt-parity                   Match WPT/product-smoke: CPU renderer and 1.0 scale
  --smoke-capture=<png>          Capture the real presented window frame, emit region stats, then exit
  --data-smoke-base=<url>        Data smoke: local fixture origin (http/https)
  --data-smoke-dir=<dir>         Write data smoke step screenshots into this directory
  --ui-driver-script=<path>      UI driver: JSONL action script (click/move/key/type/wait/shot/assert)
  --ui-driver-out=<dir>          Write ui driver screenshots and result.json into this directory
  --find-smoke-base=<url>        Find smoke: local fixture origin (http/https)
  --find-smoke-dir=<dir>         Write find smoke step screenshots into this directory
  --menu-zoom-smoke-base=<url>   Menu/zoom smoke: local fixture origin (http/https)
  --menu-zoom-smoke-dir=<dir>    Write menu/zoom smoke step screenshots into this directory
  --download-smoke-base=<url>    Download smoke: local fixture origin (http/https)
  --download-smoke-dir=<dir>     Write download smoke step screenshots into this directory
  --addressbar-smoke-base=<url>  Addressbar smoke: local fixture origin (http/https)
  --addressbar-smoke-dir=<dir>   Write addressbar smoke step screenshots into this directory
  --tab-smoke-url-one=<url>      Tab smoke: first tab target URL (http/https)
  --tab-smoke-url-two=<url>      Tab smoke: second tab target URL (http/https)
  --tab-smoke-dir=<dir>          Write tab smoke step screenshots into this directory
  --gui-smoke-url=<url>          Run compositor GUI actions against a real HTTP(S) website
  --gui-smoke-dir=<dir>          Write GUI smoke step screenshots into this directory
  --parity-scenario=<json>       Run a real-window Chrome parity interaction scenario
  --parity-output-dir=<dir>      Write ZeroWeb parity evidence into this directory
  --version                      Print version and build commit, then exit
  --profile=<dir>                Use an isolated profile: config, storage, and
                                 cache live under <dir> (overrides ZERO_* env)
  --check-updates=<dir>          Check and apply an update from a local source
                                 directory (manifest.json + .deb), then exit
  --rollback-update              Roll back to the previous release, then exit
  --list-crash-reports           List local crash reports (name/role/time/size),
                                 then exit
  --delete-crash-report=<file>   Delete one local crash report, then exit
  --export-feedback=<dir>        Export a feedback package (directory with
                                 selected reports + environment.json), then exit
  --export-format=<dir|zip>      Feedback package layout: dir (default) or zip
                                 (stored, uncompressed per RFC §4.4)
  --feedback-report=<file>       Export only this report (repeatable; default: all)
  --include-session-summary      Attach session summary (tab counts, no URLs)
  --include-session-urls         Include tab URLs in the session summary
                                 (implies --include-session-summary)
  --help, -h                     Show this help

Environment: {}={}",
        RenderMode::values(),
        RenderMode::ENV_VAR,
        RenderMode::values()
    );
}

// --- 平台检测 ---

fn logical_size_from_window(window: &winit::window::Window) -> ((u32, u32), f32) {
    let physical = window.inner_size();
    let scale = normalized_window_scale(window.scale_factor());
    let logical_width = ((physical.width as f32 / scale).round() as u32).max(1);
    let logical_height = ((physical.height as f32 / scale).round() as u32).max(1);
    ((logical_width, logical_height), scale)
}

fn normalized_window_scale(scale: f64) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale as f32
    } else {
        1.0
    }
}

/// 在 winit 初始化前检测平台缩放提示。
///
/// X11 下 winit 只有设置了 `Xft.dpi` 或 `WINIT_X11_SCALE_FACTOR` 才会返回正确的缩放因子，
/// 否则默认返回 1.0。此函数从常见环境变量中读取缩放设置，供 winit 使用。
///
/// 优先级：`WINIT_X11_SCALE_FACTOR` > `GDK_SCALE` > `QT_SCALE_FACTOR` > Xft.dpi > 1.0
fn detect_and_set_platform_scale() {
    if std::env::var("WINIT_X11_SCALE_FACTOR").is_ok() {
        return;
    }

    for var in ["GDK_SCALE", "QT_SCALE_FACTOR"] {
        if let Ok(val) = std::env::var(var)
            && let Ok(scale) = val.parse::<f64>()
            && scale > 1.0
            && scale.is_finite()
        {
            // SAFETY: 在 winit 初始化前（单线程）设置环境变量，无竞态风险
            unsafe {
                std::env::set_var("WINIT_X11_SCALE_FACTOR", format!("{scale}"));
            }
            tracing::info!("Detected {var}={scale}, setting WINIT_X11_SCALE_FACTOR={scale}");
            return;
        }
    }

    try_detect_x11_dpi();
}

/// 尝试从 X11 显示器 DPI 估算缩放因子。
fn try_detect_x11_dpi() {
    if std::env::var("WAYLAND_DISPLAY").is_ok() || std::env::var("WAYLAND_SOCKET").is_ok() {
        return;
    }
    let output = match std::process::Command::new("xdpyinfo").output() {
        Ok(o) if o.status.success() => o.stdout,
        _ => return,
    };
    let text = String::from_utf8_lossy(&output);
    for line in text.lines() {
        if line.contains("resolution:") && line.contains("dots per inch") {
            let dpi = line
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.split('x').next())
                .and_then(|s| s.parse::<f64>().ok());
            if let Some(dpi) = dpi
                && dpi > 96.0
                && dpi.is_finite()
            {
                let scale = (dpi / 96.0).round();
                if scale > 1.0 {
                    unsafe {
                        std::env::set_var("WINIT_X11_SCALE_FACTOR", format!("{scale}"));
                    }
                    tracing::info!("Detected X11 DPI {dpi}, setting WINIT_X11_SCALE_FACTOR={scale}");
                    return;
                }
            }
        }
    }
}

// --- 测试 ---

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests;

// --- 无头模式入口 ---

/// 解析更新操作安装根：默认从 `current_exe` 推导。安装布局为
/// `<root>/releases/<版本>/usr/bin/zero-browser`，`current` 链接只是启动入口，
/// `/proc/self/exe` 恒解析到 releases 内的真实路径，故向上找最近的 `releases`
/// 祖先目录，其父即安装根；平铺前缀（无 `releases` 祖先）返回 None。
/// 可用 `ZERO_UPDATE_INSTALL_ROOT` 覆盖（隔离验收用）。
fn update_install_root() -> Option<PathBuf> {
    match std::env::var("ZERO_UPDATE_INSTALL_ROOT") {
        Ok(value) if !value.is_empty() => Some(PathBuf::from(value)),
        _ => std::env::current_exe().ok().as_deref().and_then(install_root_from_exe),
    }
}

/// 从已解析的 exe 路径推导安装根（[`update_install_root`] 的纯路径部分）。
///
/// 取最近的 `releases` 祖先而非固定层数：M4 串测发现固定「上溯三级」在
/// `/proc/self/exe` 解析掉 `current` 符号链接后会把安装根算成 `<root>/releases`，
/// 更新被应用到错误目录（UPDATE_APPLIED 但 current 不翻转）。
fn install_root_from_exe(exe: &Path) -> Option<PathBuf> {
    exe.ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "releases"))
        .and_then(|releases| releases.parent())
        .map(Path::to_path_buf)
}

/// 执行本地源更新检查与应用（交付闭环 RFC FR-2/FR-7）。stdout 输出单行机器
/// 可读结果（`UPDATE_APPLIED <版本> (previous <旧版本|none>)` 或
/// `UPDATE_REJECTED <原因码>`）；应用成功退出 0，拒绝/失败退出 1。
fn run_check_updates(source_dir: &Path) -> i32 {
    let Some(install_root) = update_install_root() else {
        eprintln!("UPDATE_REJECTED INSTALL_ROOT_UNKNOWN");
        return 1;
    };
    let root = zero_browser_shell::InstallRoot::new(install_root);
    let current_version = zero_product_version::VERSION;
    tracing::info!(
        "checking updates: source={} current={current_version}",
        source_dir.display()
    );
    match zero_browser_shell::apply_update(
        source_dir,
        &root,
        current_version,
        &zero_browser_shell::dpkg_deb_extract,
        &zero_browser_shell::probe_prefix_version,
    ) {
        Ok(applied) => match applied.previous_version {
            Some(previous) => println!("UPDATE_APPLIED {} (previous {previous})", applied.version),
            None => println!("UPDATE_APPLIED {} (previous none)", applied.version),
        },
        Err(error) => {
            println!("UPDATE_REJECTED {}", error.as_str());
            return 1;
        }
    }
    0
}

/// 执行显式回滚（交付闭环 RFC FR-3）。stdout 输出单行机器可读结果
/// （`UPDATE_ROLLBACK <版本>` 或 `UPDATE_REJECTED <原因码>`）；成功退出 0。
fn run_rollback_update() -> i32 {
    let Some(install_root) = update_install_root() else {
        eprintln!("UPDATE_REJECTED INSTALL_ROOT_UNKNOWN");
        return 1;
    };
    let root = zero_browser_shell::InstallRoot::new(install_root);
    match zero_browser_shell::rollback(&root, &zero_browser_shell::probe_prefix_version) {
        Ok(version) => println!("UPDATE_ROLLBACK {version}"),
        Err(error) => {
            println!("UPDATE_REJECTED {}", error.as_str());
            return 1;
        }
    }
    0
}

/// FR-5：列举本地崩溃报告（预览面）。stdout 每行
/// `REPORT <文件名> <角色> <unix秒> <字节数>`；无报告输出 `NO_REPORTS`。
fn run_list_crash_reports() -> i32 {
    let entries = zero_browser_shell::list_reports(&zero_browser_shell::crash_reports_dir());
    if entries.is_empty() {
        println!("NO_REPORTS");
        return 0;
    }
    for entry in &entries {
        println!(
            "REPORT {} {} {} {}",
            entry.file_name, entry.role, entry.timestamp, entry.size_bytes
        );
    }
    0
}

/// FR-5：删除单份报告。stdout 单行 `REPORT_DELETED <文件名>`，
/// 失败 `REPORT_DELETE_REJECTED <原因>`。
fn run_delete_crash_report(file_name: &str) -> i32 {
    match zero_browser_shell::delete_report(&zero_browser_shell::crash_reports_dir(), file_name) {
        Ok(()) => {
            println!("REPORT_DELETED {file_name}");
            0
        }
        Err(error) => {
            eprintln!("REPORT_DELETE_REJECTED {error}");
            1
        }
    }
}

/// FR-5/FR-6：导出反馈包（IF-4，目录或 zip 形态）。stdout 单行
/// `FEEDBACK_EXPORTED <路径>` 或 `FEEDBACK_REJECTED <原因>`。
///
/// 勾选列表缺省取全部现存报告（用户显式传 flag 即显式动作）；会话摘要与
/// URL 各需显式开关，默认不含任何页面数据（NFR-1）。
fn run_export_feedback(
    target_dir: &Path,
    format: ExportFormat,
    selected: &[String],
    include_session_summary: bool,
    include_session_urls: bool,
) -> i32 {
    let reports_dir = zero_browser_shell::crash_reports_dir();
    let selected: Vec<String> = if selected.is_empty() {
        let all: Vec<String> = zero_browser_shell::list_reports(&reports_dir)
            .into_iter()
            .map(|entry| entry.file_name)
            .collect();
        if all.is_empty() {
            // FR-5：无报告可导出即拒绝，不产生空包。
            eprintln!("FEEDBACK_REJECTED NO_REPORTS");
            return 1;
        }
        all
    } else {
        selected.to_vec()
    };
    let session_summary = if include_session_summary || include_session_urls {
        zero_browser_shell::SessionState::load_default().map(|session| {
            let urls = include_session_urls.then(|| {
                session
                    .tabs
                    .iter()
                    .filter_map(|tab| tab.url.clone())
                    .collect::<Vec<_>>()
            });
            zero_browser_shell::SessionSummary {
                tab_count: session.tabs.len(),
                crash_loop_skipped_tabs: session.tabs.iter().filter(|tab| tab.is_crash_loop_skipped()).count(),
                urls,
            }
        })
    } else {
        None
    };
    let options = zero_browser_shell::FeedbackExportOptions { session_summary };
    let export = match format {
        ExportFormat::Dir => zero_browser_shell::export_feedback(
            &reports_dir,
            target_dir,
            zero_product_version::VERSION,
            zero_product_version::BUILD_COMMIT,
            &selected,
            &options,
        ),
        ExportFormat::Zip => zero_browser_shell::export_feedback_zip(
            &reports_dir,
            target_dir,
            zero_product_version::VERSION,
            zero_product_version::BUILD_COMMIT,
            &selected,
            &options,
        ),
    };
    match export {
        Ok(path) => {
            println!("FEEDBACK_EXPORTED {}", path.display());
            0
        }
        Err(error) => {
            eprintln!("FEEDBACK_REJECTED {error}");
            1
        }
    }
}

fn run_headless(cli: CliArgs) {
    let port = if cli.remote_debugging_port > 0 {
        cli.remote_debugging_port
    } else {
        9222
    };

    tracing::info!(
        "Starting headless mode on port {}, viewport: {:.0}x{:.0}",
        port,
        cli.viewport_width,
        cli.viewport_height
    );

    let server = std::sync::Arc::new({
        let server =
            headless::HeadlessServer::new(port, cli.viewport_width, cli.viewport_height, cli.startup_url.clone());
        // renderer-trust-boundary ①a（2026-11-01 拍板）：CDP 默认强制 token——未显式
        // 指定 `--remote-debugging-token` 时生成随机令牌（Chromium 同款能力模型）：
        // stderr 交付操作员、发现端点 webSocketDebuggerUrl 交付标准 CDP 客户端；
        // 无令牌 WS 连接一律 -32001，显式令牌仍走首消息 `params.token` 带外通路。
        let token = match cli.remote_debugging_token.clone() {
            Some(token) => token,
            None => {
                let token = headless::HeadlessSecurityConfig::generate_auth_token();
                eprintln!("CDP auth token: {token}");
                token
            }
        };
        server.with_security(headless::HeadlessSecurityConfig::new().with_token(token))
    });
    let actual_addr = server.addr();

    println!("ZeroWeb headless server: ws://{}", actual_addr);
    println!("DevTools URL: http://{}", actual_addr);

    if let Err(e) = server.run() {
        tracing::error!("Headless server error: {e}");
        std::process::exit(1);
    }
}

// --- 入口 ---

/// 按平台调整窗口配置。
///
/// - Wayland：禁用 CSD，避免失焦时 subsurface commit 导致 compositor 断开
/// - Windows：使用自绘 caption buttons；最大化命中区交由系统显示 Snap Layout
/// - macOS：使用一体化标题栏（系统 traffic lights 与标签栏同排）
fn browser_window_config(app: &BrowserApp, smoke_viewport: Option<(u32, u32)>) -> WindowConfig {
    let mut config = WindowConfig::new("ZeroBrowser")
        .with_size(1024, 768)
        .with_resizable(true)
        .with_maximized(true);
    if let Some((viewport_width, viewport_height)) = smoke_viewport {
        let (_, _, current_width, current_height) = app.page_content_rect_for(1024, 768);
        let window_width = (1024.0 + viewport_width as f32 - current_width).round().max(1.0) as u32;
        let window_height = (768.0 + viewport_height as f32 - current_height).round().max(1.0) as u32;
        config = config.with_size(window_width, window_height).with_maximized(false);
    }
    if app::is_wayland() {
        tracing::warn!("Wayland: disabling client-side decorations (CSD subsurface crash on focus switch)");
        config = config.with_decorations(false);
    } else if cfg!(target_os = "windows") {
        tracing::info!("Windows: using Chrome-style custom caption buttons with system Snap Layout hit testing");
        config = config.with_decorations(false);
    } else if app::uses_unified_titlebar() {
        config = config.with_unified_titlebar(true);
    }
    config
}

fn apply_window_chrome_action(app: &mut BrowserApp, window: &winit::window::Window) {
    let Some(action) = app.take_window_chrome_action() else {
        return;
    };
    match action {
        WindowChromeAction::Minimize => {
            if window.fullscreen().is_some() {
                window.set_fullscreen(None);
                app.mark_surface_stale();
                sync_window_size_from_window(app, window);
            }
            window.set_minimized(true);
            sync_window_chrome_icon(app, window);
        }
        WindowChromeAction::ToggleMaximize => {
            // Wayland 下不可同时对 fullscreen 表面调用 set_maximized，须分步切换
            if window.fullscreen().is_some() {
                window.set_fullscreen(None);
                app.mark_surface_stale();
                sync_window_size_from_window(app, window);
                sync_window_chrome_icon(app, window);
            } else if window.is_maximized() {
                window.set_maximized(false);
                sync_window_chrome_icon(app, window);
            } else {
                window.set_maximized(true);
                sync_window_chrome_icon(app, window);
            }
        }
        WindowChromeAction::Close => {
            app.persist_user_data();
            // 必须在 process::exit 前 kill 子进程：process::exit 跳过 Drop，
            // 否则 zero-renderer.exe 孤儿会锁住自身 exe，下次 cargo build 报 os error 5。
            app.shutdown_child_processes();
            std::process::exit(0);
        }
        WindowChromeAction::ToggleFullscreen => {
            if window.fullscreen().is_some() {
                window.set_fullscreen(None);
            } else {
                window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
            }
            app.mark_surface_stale();
            sync_window_size_from_window(app, window);
            sync_window_chrome_icon(app, window);
        }
        WindowChromeAction::StartDrag => {
            if let Err(err) = window.drag_window() {
                tracing::warn!("drag_window failed: {err}");
            }
        }
    }
}

fn sync_window_size_from_window(app: &mut BrowserApp, window: &winit::window::Window) {
    let physical = window.inner_size();
    app.physical_size = (physical.width, physical.height);
    let scale = normalized_window_scale(window.scale_factor());
    let logical_width = ((physical.width as f32 / scale).round() as u32).max(1);
    let logical_height = ((physical.height as f32 / scale).round() as u32).max(1);
    app.set_window_size((logical_width, logical_height));
    app.scale_factor = scale;
    app.sync_webview_viewport();
}

fn sync_window_chrome_icon(app: &mut BrowserApp, window: &winit::window::Window) {
    let fullscreen = window.fullscreen().is_some();
    app.set_window_fullscreen(fullscreen);
    app.set_window_maximized(fullscreen || window.is_maximized());
}

/// 同步窗口标题为当前活跃标签页的标题（任务栏可见）。
fn sync_window_title(app: &mut BrowserApp, window: &winit::window::Window) {
    if let Some(title) = app.window_title_if_changed() {
        window.set_title(&title);
        app.confirm_window_title(&title);
    }
}

fn browser_log_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .map(|base| base.join("ZeroWeb").join("logs").join("zero-browser.log"))
}

struct RollingLogWriter {
    path: PathBuf,
    file: Option<File>,
    max_bytes: u64,
    backup_count: usize,
}

impl RollingLogWriter {
    fn open(path: PathBuf, max_bytes: u64, backup_count: usize) -> io::Result<Self> {
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self {
            path,
            file: Some(file),
            max_bytes,
            backup_count,
        })
    }

    fn backup_path(&self, index: usize) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{index}"));
        self.path.with_file_name(name)
    }

    fn rotate(&mut self) -> io::Result<()> {
        if let Some(mut file) = self.file.take() {
            file.flush()?;
        }

        if self.backup_count > 0 {
            for index in (1..=self.backup_count).rev() {
                let source = if index == 1 {
                    self.path.clone()
                } else {
                    self.backup_path(index - 1)
                };
                let destination = self.backup_path(index);
                if source.exists() {
                    if destination.exists() {
                        fs::remove_file(&destination)?;
                    }
                    fs::rename(source, destination)?;
                }
            }
        }

        self.file = Some(OpenOptions::new().create(true).append(true).open(&self.path)?);
        Ok(())
    }
}

impl Write for RollingLogWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let current_size = self.file.as_ref().expect("log file is open").metadata()?.len();
        if current_size > 0 && current_size.saturating_add(buffer.len() as u64) > self.max_bytes {
            self.rotate()?;
        }
        self.file.as_mut().expect("log file is open").write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.as_mut().expect("log file is open").flush()
    }
}

/// 将浏览器日志同时写到持久化日志和启动它的控制台。
///
/// GUI 子系统没有关联控制台时，标准错误输出会失败；这不应影响文件日志。
struct TeeLogWriter<W> {
    file: RollingLogWriter,
    console: W,
}

impl<W> TeeLogWriter<W> {
    fn new(file: RollingLogWriter, console: W) -> Self {
        Self { file, console }
    }
}

impl<W: Write> Write for TeeLogWriter<W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let _ = self.console.write_all(buffer);
        self.file.write_all(buffer)?;
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let _ = self.console.flush();
        self.file.flush()
    }
}

/// 日志级别 env 覆盖（`ZW_LOG_LEVEL`，默认 INFO）——诊断期临时提级，生产零变化。
fn configured_log_level() -> tracing::Level {
    std::env::var("ZW_LOG_LEVEL")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(tracing::Level::INFO)
}

fn init_logging() {
    let level = configured_log_level();
    let Some(path) = browser_log_path() else {
        // t2-pb1 fix#17：日志写 stderr 不写 stdout。fmt() 默认 writer 是 stdout，
        // 而宿主以管道 spawn zero-browser 时 stdout 常无读取者（playwright/CDP 自动化
        // 只读 stderr）：64KB 管道缓冲写满后所有打日志的 browser 线程阻塞在 write，
        // 导航/CDP 派发全部停摆（bilibili 实测 goto 必超时， Example 页日志量小才幸存）。
        // Chromium 日志同样走 stderr；stdout 留给程序输出（如 --version）。
        tracing_subscriber::fmt()
            .with_max_level(level)
            .with_writer(io::stderr)
            .init();
        return;
    };
    let Some(parent) = path.parent() else {
        tracing_subscriber::fmt()
            .with_max_level(level)
            .with_writer(io::stderr)
            .init();
        return;
    };
    if let Err(error) = fs::create_dir_all(parent) {
        eprintln!("无法创建浏览器日志目录: {error}");
        tracing_subscriber::fmt()
            .with_max_level(level)
            .with_writer(io::stderr)
            .init();
        return;
    }
    match RollingLogWriter::open(path.clone(), BROWSER_LOG_MAX_BYTES, BROWSER_LOG_BACKUP_COUNT) {
        Ok(file) => tracing_subscriber::fmt()
            .with_max_level(level)
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(TeeLogWriter::new(file, io::stderr())))
            .init(),
        Err(error) => {
            eprintln!("无法打开浏览器日志文件 {}: {error}", path.display());
            tracing_subscriber::fmt()
                .with_max_level(level)
                .with_writer(io::stderr)
                .init();
        }
    }
}

fn main() {
    // 解析提前于 panic hook：`--profile` 注入的环境变量须先生效，崩溃报告
    // 目录才随 profile（含启动期 panic）；解析本身是纯字符串操作。
    let cli = match parse_args() {
        Ok(args) => args,
        Err(err) => {
            eprintln!("{err}");
            print_usage();
            std::process::exit(2);
        }
    };
    if let Some(profile) = cli.profile.as_deref() {
        if let Err(err) = apply_profile(profile) {
            eprintln!("{err}");
            std::process::exit(2);
        }
    }

    // T79 S9：分配器滞留收敛（arena/mmap/trim 阈值，劈分证据见
    // zero-runtime-config tune 文档）——进程最早时机单次调用（arena 生成前
    // 语义最完整），置于 profile 解析后以尊重 profile 注入的环境变量；
    // `ZEROWEB_MALLOC_TUNE=0` 关。
    mem_trace::tune_malloc_retention_policy();

    // FR-4：browser 进程 panic 时写本地白名单崩溃报告（必须在一切初始化前
    // 安装，覆盖启动期 panic）；写报告失败不阻断退出，原钩子行为保持。
    zero_browser_shell::install_browser_panic_hook(
        zero_browser_shell::crash_reports_dir(),
        zero_product_version::VERSION,
        zero_product_version::BUILD_COMMIT,
    );

    init_logging();

    // 注册 Ctrl+C handler：把信号转成 flag，事件循环检测到后走
    // shutdown_child_processes 正常退出路径，避免孤儿 renderer 锁住 exe。
    // 必须在进入事件循环前安装。
    shutdown_signal::install();

    detect_and_set_platform_scale();

    tracing::info!("ZeroBrowser starting...");
    tracing::info!("Tabs use zero-renderer child processes");
    if cli.wpt_parity {
        tracing::info!("WPT parity mode: CPU renderer, scale 1.0 (aligned with product-smoke / reftest)");
    }
    tracing::info!("Renderer mode: {}", cli.render_mode);
    #[cfg(target_os = "linux")]
    if cli.render_mode == RenderMode::Cpu || cli.parity_smoke.is_some() {
        // CPU present 与 parity GPU readback 都需要 compositor RGBA 交付。
        // parity 仍会把 GPU 合成帧上传到 Browser GPU 场景。
        // SAFETY: 须在 compositor worker / 子进程启动前设置。
        unsafe {
            std::env::set_var("ZW_BROWSER_GPU_DMABUF_IMPORT", "0");
        }
    }
    if cli.smoke_capture.is_some() || cli.gui_smoke.is_some() || cli.parity_smoke.is_some() {
        // SAFETY: 设置发生在任何 renderer/compositor 子进程和工作线程启动之前。
        unsafe {
            std::env::set_var("ZERO_BROWSER_PRODUCT_SMOKE", "1");
        }
        let fixture = cli
            .gui_smoke
            .as_ref()
            .map(|config| config.url.as_str())
            .or_else(|| cli.parity_smoke.as_ref().map(parity_smoke::ParitySmokeConfig::url))
            .unwrap_or("zero://newtab");
        tracing::info!("SMOKE_EVENT component=browser event=enabled fixture={fixture}");
    }

    if let Some(source_dir) = cli.check_updates.clone() {
        let code = run_check_updates(&source_dir);
        std::process::exit(code);
    }

    if cli.rollback_update {
        let code = run_rollback_update();
        std::process::exit(code);
    }

    if cli.list_crash_reports {
        std::process::exit(run_list_crash_reports());
    }

    if let Some(file_name) = cli.delete_crash_report.clone() {
        std::process::exit(run_delete_crash_report(&file_name));
    }

    if let Some(target_dir) = cli.export_feedback.clone() {
        let code = run_export_feedback(
            &target_dir,
            cli.export_format,
            &cli.feedback_reports,
            cli.include_session_summary,
            cli.include_session_urls,
        );
        std::process::exit(code);
    }

    if cli.headless {
        run_headless(cli);
        return;
    }

    // M3（devtools goal DC-3）：GUI 模式 CDP server 可开关——CLI 显式传
    // `--remote-debugging-port` 才开启（默认关）。会话形态 = 独立 headless 会话
    //（自带 renderer 子进程，附接流程与 `--headless` 完全一致）；GUI 标签页桥接
    // 属深结构碰头协调项（挂账 docs/goal/archive/devtools/master.md）。端口仅绑 loopback。
    if cli.remote_debugging_port > 0 {
        let cdp_server = Arc::new(headless::HeadlessServer::new(
            cli.remote_debugging_port,
            cli.viewport_width,
            cli.viewport_height,
            // 启动 URL 归 GUI 窗口消费；辅助会话不带（避免同 URL 双加载）。
            None,
        ));
        println!(
            "ZeroWeb CDP server (GUI mode, auxiliary session): ws://{}",
            cdp_server.addr()
        );
        if let Err(e) = std::thread::Builder::new().name("cdp-server".into()).spawn(move || {
            if let Err(e) = cdp_server.run() {
                tracing::error!("CDP server error: {e}");
            }
        }) {
            tracing::error!("Failed to spawn CDP server thread: {e}");
        }
    }

    if let Some(scale) = cli.scale_override {
        // SAFETY: 在 winit 初始化前（单线程）设置，无竞态风险
        unsafe {
            std::env::set_var("WINIT_X11_SCALE_FACTOR", format!("{scale}"));
        }
        tracing::info!("CLI --scale={scale}, overriding WINIT_X11_SCALE_FACTOR");
    }

    // GPU 崩溃守卫：显式 gpu 清标记立即重试；auto + 残留崩溃标记 → 本次 CPU。
    let mut gpu_crash_guard = gpu_crash_guard::GpuCrashGuard::open();
    let render_mode = gpu_crash_guard.startup_adjust(cli.render_mode, cli.render_mode_explicit);
    let mut app = BrowserApp::new(render_mode);
    app.set_gpu_crash_guard(gpu_crash_guard);
    // I1：CLI 位置参数作为启动 URL，窗口就绪（ensure_startup_tab）后导航加载。
    app.set_startup_url(cli.startup_url.clone());
    let smoke_viewport = cli
        .parity_smoke
        .as_ref()
        .map(parity_smoke::ParitySmokeConfig::viewport)
        .or_else(|| {
            cli.gui_smoke
                .as_ref()
                .map(|_| (cli.viewport_width.round() as u32, cli.viewport_height.round() as u32))
        })
        .or_else(|| {
            cli.ui_driver
                .as_ref()
                .map(|_| (cli.viewport_width.round() as u32, cli.viewport_height.round() as u32))
        });
    let config = browser_window_config(&app, smoke_viewport);
    let scale_override = cli.scale_override;
    // The window manager owns the size of a maximized window. Waiting for the
    // normal window size here prevents the first frame if the resize is ignored.
    let forced_physical_size = scale_override
        .filter(|_| !config.maximized)
        .map(|_| (config.width, config.height));
    let runtime = HostRuntime::new(config);
    let smoke_capture_path = cli.smoke_capture;
    let mut gui_smoke = cli.gui_smoke.map(gui_smoke::GuiSmoke::new);
    let mut parity_smoke = cli.parity_smoke.map(parity_smoke::ParitySmoke::new);
    let mut tab_smoke = cli.tab_smoke.map(tab_smoke::TabSmoke::new);
    let mut addressbar_smoke = cli.addressbar_smoke.map(addressbar_smoke::AddressbarSmoke::new);
    let mut download_smoke = cli.download_smoke.map(download_smoke::DownloadSmoke::new);
    let mut menu_zoom_smoke = cli.menu_zoom_smoke.map(menu_zoom_smoke::MenuZoomSmoke::new);
    let mut find_smoke = cli.find_smoke.map(find_smoke::FindSmoke::new);
    let mut data_smoke = cli.data_smoke.map(data_smoke::DataSmoke::new);
    let mut ui_driver = match cli.ui_driver {
        Some(config) => match ui_driver::UiDriver::new(config) {
            Ok(driver) => Some(driver),
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(2);
            }
        },
        None => None,
    };

    tracing::info!("Entering event loop...");

    // CPU surface 由 main 管理生命周期
    let mut cpu_surface: Option<softbuffer::Surface<Arc<winit::window::Window>, Arc<winit::window::Window>>> = None;
    #[cfg(target_os = "windows")]
    let mut windows_caption_hit_test_installed = false;
    let poll_active = Arc::new(AtomicBool::new(true));

    if let Err(e) = runtime.run_with_window_polling(Duration::from_millis(16), poll_active, move |event, window| {
        let event_received_at = Instant::now();
        // Ctrl+C / 系统关机信号：走和窗口关闭按钮一样的清理路径，
        // 避免 process::exit 跳过 Drop 导致 zero-renderer 子进程成为孤儿。
        if shutdown_signal::is_set() {
            tracing::info!("Shutdown signal received, exiting gracefully...");
            app.persist_user_data();
            app.shutdown_child_processes();
            std::process::exit(0);
        }
        if let Some(smoke) = gui_smoke.as_ref()
            && let Err(error) = smoke.check_timeout()
        {
            tracing::error!("GUI_SMOKE_FAILURE error={error}");
            app.shutdown_child_processes();
            std::process::exit(3);
        }
        if let Some(smoke) = parity_smoke.as_ref()
            && let Err(error) = smoke.check_timeout()
        {
            tracing::error!("PARITY_SMOKE_FAILURE error={error}");
            app.shutdown_child_processes();
            std::process::exit(3);
        }
        if let Some(smoke) = tab_smoke.as_ref()
            && let Err(error) = smoke.check_timeout()
        {
            tracing::error!("TAB_SMOKE_FAILURE error={error}");
            app.shutdown_child_processes();
            std::process::exit(3);
        }
        if let Some(smoke) = addressbar_smoke.as_ref()
            && let Err(error) = smoke.check_timeout()
        {
            tracing::error!("ADDR_SMOKE_FAILURE error={error}");
            app.shutdown_child_processes();
            std::process::exit(3);
        }
        if let Some(smoke) = download_smoke.as_ref()
            && let Err(error) = smoke.check_timeout()
        {
            tracing::error!("DL_SMOKE_FAILURE error={error}");
            app.shutdown_child_processes();
            std::process::exit(3);
        }
        if let Some(smoke) = menu_zoom_smoke.as_ref()
            && let Err(error) = smoke.check_timeout()
        {
            tracing::error!("MZ_SMOKE_FAILURE error={error}");
            app.shutdown_child_processes();
            std::process::exit(3);
        }
        if let Some(smoke) = find_smoke.as_ref()
            && let Err(error) = smoke.check_timeout()
        {
            tracing::error!("FIND_SMOKE_FAILURE error={error}");
            app.shutdown_child_processes();
            std::process::exit(3);
        }
        if let Some(smoke) = data_smoke.as_ref()
            && let Err(error) = smoke.check_timeout()
        {
            tracing::error!("DATA_SMOKE_FAILURE error={error}");
            app.shutdown_child_processes();
            std::process::exit(3);
        }
        if let Some(driver) = ui_driver.as_ref()
            && let Err(error) = driver.check_timeout()
        {
            tracing::error!("UI_DRIVER_FAILURE error={error}");
            app.shutdown_child_processes();
            std::process::exit(3);
        }
        if let Some(driver) = ui_driver.as_mut() {
            match driver.tick(&mut app) {
                Ok(true) => {
                    app.persist_user_data();
                    app.shutdown_child_processes();
                    std::process::exit(0);
                }
                Ok(false) => {}
                Err(error) => {
                    tracing::error!("UI_DRIVER_FAILURE error={error}");
                    app.shutdown_child_processes();
                    std::process::exit(3);
                }
            }
        }
        if let Some(smoke) = addressbar_smoke.as_mut()
            && let Err(error) = smoke.sample_mid_load(&mut app)
        {
            tracing::error!("ADDR_SMOKE_FAILURE error={error}");
            app.shutdown_child_processes();
            std::process::exit(3);
        }

        app.poll_tab_fetch();
        app.expire_scrollbar_overlay();
        // T26：推进滚轮平滑滚动动画（动画期间置 needs_redraw → 下方 request_redraw 连续成帧）。
        app.tick_smooth_scroll();
        // M2-S3c：推进 env 门控点击注入（armed 期置 needs_redraw 同款自续；禁用零行为）。
        app.tick_click_injector();
        #[cfg(target_os = "windows")]
        app.sync_windows_caption_hover();
        match event {
            AppEvent::RedrawRequested => {
                if !app.window_focused
                    && smoke_capture_path.is_none()
                    && gui_smoke.is_none()
                    && parity_smoke.is_none()
                    && tab_smoke.is_none()
                    && addressbar_smoke.is_none()
                    && download_smoke.is_none()
                    && menu_zoom_smoke.is_none()
                    && find_smoke.is_none()
                    && data_smoke.is_none()
                    && ui_driver.is_none()
                {
                    app.needs_redraw = false;
                } else {
                    if !app.surface_configured {
                        if let Some(ref win) = window {
                            if let Some((width, height)) = forced_physical_size
                                && win.inner_size() != winit::dpi::PhysicalSize::new(width, height)
                            {
                                let _ = win.request_inner_size(winit::dpi::PhysicalSize::new(width, height));
                                return;
                            }
                            let wayland_cpu = app.wayland_forces_cpu_present();
                            let needs_gpu = !wayland_cpu
                                && matches!(app.render_mode(), RenderMode::Gpu | RenderMode::Auto)
                                && app.gpu_renderer_is_none()
                                && cpu_surface.is_none();
                            let needs_cpu = matches!(app.render_mode(), RenderMode::Cpu)
                                || wayland_cpu
                                || (app.gpu_renderer_is_none()
                                    && matches!(app.render_mode(), RenderMode::Auto)
                                    && cpu_surface.is_none());

                            if needs_gpu || needs_cpu {
                                let physical_size = win.inner_size();
                                let scale_factor =
                                    scale_override.unwrap_or_else(|| normalized_window_scale(win.scale_factor()));
                                let logical_size = (
                                    ((physical_size.width as f32 / scale_factor).round() as u32).max(1),
                                    ((physical_size.height as f32 / scale_factor).round() as u32).max(1),
                                );
                                app.set_window_size(logical_size);
                                app.physical_size = (physical_size.width, physical_size.height);
                                app.scale_factor = scale_factor;
                                app.sync_color_scheme_from_window(win);
                                app.ensure_startup_tab();
                                sync_window_chrome_icon(&mut app, win);
                                app.sync_webview_viewport();
                                #[cfg(target_os = "windows")]
                                if !windows_caption_hit_test_installed {
                                    match windows_titlebar::install(win) {
                                        Ok(()) => {
                                            windows_caption_hit_test_installed = true;
                                            tracing::info!("Windows: native maximize hit testing installed");
                                        }
                                        Err(error) => {
                                            tracing::error!(
                                                "Windows: cannot install native maximize hit testing: {error}"
                                            );
                                        }
                                    }
                                }
                                if let Some(smoke) = gui_smoke.as_mut() {
                                    smoke.start(&mut app);
                                }
                                if let Some(smoke) = parity_smoke.as_mut() {
                                    smoke.start(&mut app);
                                }
                                if let Some(smoke) = tab_smoke.as_mut() {
                                    smoke.start(&mut app);
                                }
                                if let Some(smoke) = addressbar_smoke.as_mut() {
                                    smoke.start(&mut app);
                                }
                                if let Some(smoke) = download_smoke.as_mut() {
                                    smoke.start(&mut app);
                                }
                                if let Some(smoke) = menu_zoom_smoke.as_mut() {
                                    smoke.start(&mut app);
                                }
                                if let Some(smoke) = find_smoke.as_mut() {
                                    smoke.start(&mut app);
                                }
                                if let Some(smoke) = data_smoke.as_mut() {
                                    smoke.start(&mut app);
                                }
                                if let Some(driver) = ui_driver.as_mut() {
                                    driver.start(&mut app);
                                }
                                tracing::debug!(
                                    "Surface init — physical: {}x{}, logical: {}x{}, scale: {:.2}",
                                    physical_size.width,
                                    physical_size.height,
                                    logical_size.0,
                                    logical_size.1,
                                    scale_factor
                                );

                                match app.render_mode() {
                                    RenderMode::Cpu => app.init_cpu_surface(win, &mut cpu_surface),
                                    RenderMode::Gpu | RenderMode::Auto => {
                                        if needs_gpu {
                                            app.init_gpu(win);
                                        }
                                        if wayland_cpu
                                            || (app.gpu_renderer_is_none()
                                                && matches!(app.render_mode(), RenderMode::Auto))
                                        {
                                            app.init_cpu_surface(win, &mut cpu_surface);
                                        }
                                    }
                                }
                            }
                        }
                        let phys = app.physical_size;
                        if let Some(ref mut gpu) = app.gpu_renderer_as_mut() {
                            gpu.configure_surface(phys.0, phys.1);
                            app.surface_configured = true;
                        } else if cpu_surface.is_some() {
                            app.surface_configured = true;
                        }
                    } else if app.gpu_surface_stale {
                        let (w, h) = app.physical_size;
                        if let Some(ref mut gpu) = app.gpu_renderer_as_mut() {
                            gpu.configure_surface(w, h);
                        }
                        app.gpu_surface_stale = false;
                    }

                    app.resume_gpu_present();

                    // 必须在场景装配前锁定来源；render 后的 poll 可能采用新快照，
                    // 不能把新状态误配到刚呈现的上一张 framebuffer。
                    let presented_source = app.product_smoke_frame_source();
                    let capture_gpu_frame = app.gpu_renderer_is_some()
                        && (smoke_capture_path.is_some()
                            || gui_smoke.is_some()
                            || tab_smoke.is_some()
                            || addressbar_smoke.is_some()
                            || download_smoke.is_some()
                            || menu_zoom_smoke.is_some()
                            || find_smoke.is_some()
                            || data_smoke.is_some());
                    let render_started = Instant::now();
                    let presented_frame = if app.gpu_renderer_is_some() {
                        app.render_frame(app.physical_size.0, app.physical_size.1, true);
                        if capture_gpu_frame {
                            match app.render_full_scene_gpu_capture(app.physical_size.0, app.physical_size.1) {
                                Ok(frame) => Some(frame),
                                Err(error) => {
                                    tracing::error!("GPU_SMOKE_CAPTURE_FAILURE error={error}");
                                    app.shutdown_child_processes();
                                    std::process::exit(3);
                                }
                            }
                        } else {
                            None
                        }
                    } else {
                        app.render_cpu(app.physical_size.0, app.physical_size.1, &mut cpu_surface, true)
                    };
                    app.account_page_selection_render(render_started);
                    app.needs_redraw = false;
                    app.poll_tab_fetch();
                    app.begin_tab_fetch_after_paint();
                    if let (Some(path), Some(frame), Some(source)) = (
                        smoke_capture_path.as_deref(),
                        presented_frame.as_ref(),
                        presented_source,
                    ) {
                        let mode = if zero_runtime_config::enabled_when_true("ZERO_BROWSER_GPU_DMABUF_SMOKE") {
                            "gpu-dmabuf"
                        } else if compositor_client::enabled() {
                            "compositor"
                        } else {
                            "legacy"
                        };
                        let chrome_height = app.page_content_rect_for(frame.width, frame.height).1.ceil() as u32;
                        let (page_x, page_y, page_width, page_height) =
                            app.page_content_rect_for(frame.width, frame.height);
                        let result = smoke_capture::capture_presented_frame(
                            path,
                            frame,
                            smoke_capture::PixelRegion {
                                x: 0,
                                y: 0,
                                width: frame.width,
                                height: chrome_height,
                            },
                            smoke_capture::PixelRegion {
                                x: page_x.floor().max(0.0) as u32,
                                y: page_y.floor().max(0.0) as u32,
                                width: page_width.ceil().max(0.0) as u32,
                                height: page_height.ceil().max(0.0) as u32,
                            },
                            mode,
                            "zero://newtab",
                            source,
                        );
                        match result {
                            Ok(()) => {
                                tracing::info!(
                                    "SMOKE_EVENT component=browser event=frame_captured source={source} fallback=false"
                                );
                                app.shutdown_child_processes();
                                std::process::exit(0);
                            }
                            Err(error) => {
                                tracing::error!("SMOKE_FAILURE error={error}");
                                app.shutdown_child_processes();
                                std::process::exit(3);
                            }
                        }
                    }
                    if let (Some(smoke), Some(frame), Some(source)) =
                        (gui_smoke.as_mut(), presented_frame.as_ref(), presented_source)
                    {
                        match smoke.on_presented_frame(&mut app, frame, source) {
                            Ok(true) => {
                                app.shutdown_child_processes();
                                std::process::exit(0);
                            }
                            Ok(false) => {}
                            Err(error) => {
                                tracing::error!("GUI_SMOKE_FAILURE error={error}");
                                app.shutdown_child_processes();
                                std::process::exit(3);
                            }
                        }
                    }
                    if let (Some(smoke), Some(frame), Some(source)) =
                        (tab_smoke.as_mut(), presented_frame.as_ref(), presented_source)
                    {
                        match smoke.on_presented_frame(&mut app, frame, source) {
                            Ok(true) => {
                                app.shutdown_child_processes();
                                std::process::exit(0);
                            }
                            Ok(false) => {}
                            Err(error) => {
                                tracing::error!("TAB_SMOKE_FAILURE error={error}");
                                app.shutdown_child_processes();
                                std::process::exit(3);
                            }
                        }
                    }
                    if let (Some(smoke), Some(frame), Some(source)) =
                        (addressbar_smoke.as_mut(), presented_frame.as_ref(), presented_source)
                    {
                        match smoke.on_presented_frame(&mut app, frame, source) {
                            Ok(true) => {
                                app.shutdown_child_processes();
                                std::process::exit(0);
                            }
                            Ok(false) => {}
                            Err(error) => {
                                tracing::error!("ADDR_SMOKE_FAILURE error={error}");
                                app.shutdown_child_processes();
                                std::process::exit(3);
                            }
                        }
                    }
                    if let (Some(smoke), Some(frame), Some(source)) =
                        (download_smoke.as_mut(), presented_frame.as_ref(), presented_source)
                    {
                        match smoke.on_presented_frame(&mut app, frame, source) {
                            Ok(true) => {
                                app.shutdown_child_processes();
                                std::process::exit(0);
                            }
                            Ok(false) => {}
                            Err(error) => {
                                tracing::error!("DL_SMOKE_FAILURE error={error}");
                                app.shutdown_child_processes();
                                std::process::exit(3);
                            }
                        }
                    }
                    if let (Some(smoke), Some(frame), Some(source)) =
                        (menu_zoom_smoke.as_mut(), presented_frame.as_ref(), presented_source)
                    {
                        match smoke.on_presented_frame(&mut app, frame, source) {
                            Ok(true) => {
                                app.shutdown_child_processes();
                                std::process::exit(0);
                            }
                            Ok(false) => {}
                            Err(error) => {
                                tracing::error!("MZ_SMOKE_FAILURE error={error}");
                                app.shutdown_child_processes();
                                std::process::exit(3);
                            }
                        }
                    }
                    if let (Some(smoke), Some(frame), Some(source)) =
                        (find_smoke.as_mut(), presented_frame.as_ref(), presented_source)
                    {
                        match smoke.on_presented_frame(&mut app, frame, source) {
                            Ok(true) => {
                                app.shutdown_child_processes();
                                std::process::exit(0);
                            }
                            Ok(false) => {}
                            Err(error) => {
                                tracing::error!("FIND_SMOKE_FAILURE error={error}");
                                app.shutdown_child_processes();
                                std::process::exit(3);
                            }
                        }
                    }
                    if let (Some(smoke), Some(frame), Some(source)) =
                        (data_smoke.as_mut(), presented_frame.as_ref(), presented_source)
                    {
                        match smoke.on_presented_frame(&mut app, frame, source) {
                            Ok(true) => {
                                app.shutdown_child_processes();
                                std::process::exit(0);
                            }
                            Ok(false) => {}
                            Err(error) => {
                                tracing::error!("DATA_SMOKE_FAILURE error={error}");
                                app.shutdown_child_processes();
                                std::process::exit(3);
                            }
                        }
                    }
                }
            }
            AppEvent::Resized { width, height } if width > 0 && height > 0 => {
                tracing::debug!("Window resized: {width}x{height}");
                app::resize_trace("browser", format!("resized {width}x{height}"));
                app.physical_size = (width, height);
                // ui_driver 流程首个 shot 位于 claim 冻结窗内：窗口定型时预创建
                // 离屏捕获渲染器，把创建成本移出关键窗（幂等，尺寸变更时重建）。
                if ui_driver.is_some() {
                    app.prewarm_capture_renderer();
                }
                if let Some(ref win) = window {
                    let scale_factor = scale_override.unwrap_or_else(|| normalized_window_scale(win.scale_factor()));
                    let logical_size = (
                        ((width as f32 / scale_factor).round() as u32).max(1),
                        ((height as f32 / scale_factor).round() as u32).max(1),
                    );
                    app.set_window_size(logical_size);
                    app.scale_factor = scale_factor;
                    sync_window_chrome_icon(&mut app, win);
                } else {
                    app.set_window_size((width, height));
                    app.scale_factor = 1.0;
                }
                if app.window_focused
                    && let Some(ref mut gpu) = app.gpu_renderer_as_mut()
                {
                    let configure_start = Instant::now();
                    gpu.configure_surface(width, height);
                    app::resize_trace(
                        "browser",
                        format!(
                            "configure_surface {width}x{height} in {}us",
                            configure_start.elapsed().as_micros()
                        ),
                    );
                } else {
                    app.gpu_surface_stale = true;
                }
                app.sync_webview_viewport();
                app.needs_redraw = true;
            }
            AppEvent::ScaleFactorChanged { scale_factor } => {
                tracing::debug!("Window scale factor changed: {scale_factor}");
                if let Some(ref win) = window {
                    let physical_size = win.inner_size();
                    let normalized_scale =
                        scale_override.unwrap_or_else(|| normalized_window_scale(win.scale_factor()));
                    let logical_size = (
                        ((physical_size.width as f32 / normalized_scale).round() as u32).max(1),
                        ((physical_size.height as f32 / normalized_scale).round() as u32).max(1),
                    );
                    app.physical_size = (physical_size.width, physical_size.height);
                    app.set_window_size(logical_size);
                    app.scale_factor = normalized_scale;
                    if app.window_focused
                        && let Some(ref mut gpu) = app.gpu_renderer_as_mut()
                    {
                        gpu.configure_surface(physical_size.width, physical_size.height);
                    } else {
                        app.gpu_surface_stale = true;
                    }
                    app.sync_webview_viewport();
                } else {
                    app.scale_factor = scale_override.unwrap_or_else(|| normalized_window_scale(scale_factor));
                }
                app.needs_redraw = true;
            }
            AppEvent::CloseRequested => {
                app.persist_user_data();
                tracing::info!("Window closed");
            }
            AppEvent::KeyboardInput { key, text, pressed } => {
                app.handle_key(&key, pressed, text.as_deref());
            }
            AppEvent::MouseMoved { x, y } => {
                app.handle_mouse_move(x, y);
            }
            AppEvent::MouseInput { button, pressed, x, y } => {
                let btn_str = match button {
                    zero_host_runtime::event::MouseButton::Left => "Left",
                    zero_host_runtime::event::MouseButton::Right => "Right",
                    zero_host_runtime::event::MouseButton::Middle => "Middle",
                    _ => "Other",
                };
                app.handle_mouse_move(x, y);
                app.handle_mouse_click_at(x, y, pressed, btn_str, event_received_at);
            }
            AppEvent::MouseWheel { delta, x, y } => {
                app.handle_scroll(delta, x, y);
            }
            AppEvent::PanGesture { delta_x, delta_y, x, y } => {
                app.handle_pan_gesture(delta_x, delta_y, x, y);
            }
            AppEvent::Touch(touch) => {
                app.handle_touch(&touch);
            }
            AppEvent::Ime(event) => {
                app.handle_ime(event);
            }
            AppEvent::ThemeChanged { dark } => {
                app.handle_system_theme_changed(dark);
            }
            AppEvent::Focused => {
                tracing::debug!("Window focused");
                app.window_focused = true;
                app.gpu_surface_stale = true;
                app.needs_redraw = true;
                if let Some(ref win) = window {
                    sync_window_chrome_icon(&mut app, win);
                }
            }
            AppEvent::Unfocused => {
                tracing::debug!("Window unfocused");
                app.on_window_unfocused();
            }
            _ => {}
        }

        if app.surface_configured
            && app.gpu_renderer_is_some()
            && let Some(smoke) = parity_smoke.as_mut()
        {
            // compositor 完成可能在本轮窗口事件处理期间到达；证据 tick 前再 poll 一次，
            // 保证状态与最新可显示页面帧来自同一输入事务。
            app.poll_tab_fetch();
            let source = app.product_smoke_frame_source();
            if let Some(source) = source {
                match app.render_full_scene_gpu_capture(app.physical_size.0, app.physical_size.1) {
                    Ok(frame) => {
                        let result = smoke.on_presented_frame(&mut app, &frame, source);
                        match result {
                            Ok(true) => {
                                app.shutdown_child_processes();
                                std::process::exit(0);
                            }
                            Ok(false) => {}
                            Err(error) => {
                                tracing::error!("PARITY_SMOKE_FAILURE error={error}");
                                app.shutdown_child_processes();
                                std::process::exit(3);
                            }
                        }
                    }
                    Err(error) => {
                        tracing::error!("GPU_SMOKE_CAPTURE_FAILURE error={error}");
                        app.shutdown_child_processes();
                        std::process::exit(3);
                    }
                }
            }
        }

        // Schedule the next menu frame after rendering has cleared its redraw flag.
        let menu_animation_redraw = app.tick_menu_fade();
        if (app.needs_redraw
            || parity_smoke.is_some()
            || tab_smoke.is_some()
            || addressbar_smoke.is_some()
            || download_smoke.is_some()
            || menu_zoom_smoke.is_some()
            || find_smoke.is_some()
            || data_smoke.is_some()
            || ui_driver.is_some())
            && (app.window_focused
                || smoke_capture_path.is_some()
                || gui_smoke.is_some()
                || parity_smoke.is_some()
                || tab_smoke.is_some()
                || addressbar_smoke.is_some()
                || download_smoke.is_some()
                || menu_zoom_smoke.is_some()
                || find_smoke.is_some()
                || data_smoke.is_some()
                || ui_driver.is_some())
            && let Some(ref win) = window
        {
            if menu_animation_redraw {
                app.trace_menu_animation_redraw();
            }
            win.request_redraw();
        }

        if let Some(ref win) = window {
            app.sync_ime_state(win);
            apply_window_chrome_action(&mut app, win);
            sync_window_title(&mut app, win);
        }
    }) {
        tracing::error!("Event loop error: {e}");
        std::process::exit(1);
    }

    tracing::info!("ZeroBrowser exited");
}
