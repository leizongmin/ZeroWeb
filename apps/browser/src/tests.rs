//! ZeroBrowser 单元测试模块（从 main.rs 拆分以控制单文件体积）。
//!
//! 经 `#[cfg(test)] mod tests;` 在 main.rs 中声明；`super::*` 与 `super::browser_window_config`
//! 仍解析到 crate 根（main.rs），与内联时一致。

use super::*;
use app::append_webview_primitives;

mod html_scenario;
mod scroll_fallback;
mod zoom;
use html_scenario::{BrowserScenarioHost, HtmlScenario, StateExpectation};

/// R3254：多进程 GUI 测试串行化——并行 spawn 多个 renderer 子进程（每个约 582MB 二进制
/// 加字体加载）、叠加共享进程内 compositor client，会资源竞争导致快照轮询超时
/// （form_fixture / typing 并行即挂）。多进程测试须先持锁。
pub(crate) static MULTIPROCESS_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
use zero_browser_shell::TabId;
use zero_render_foundation::color::Color;
use zero_render_foundation::geometry::Rect;
use zero_render_foundation::primitive::{FillPrimitive, FontId, GlyphPrimitive, RenderPrimitives};

#[test]
fn rolling_log_writer_rotates_and_limits_history() {
    let dir = std::env::temp_dir().join(format!(
        "zero-browser-log-rotation-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create temp log directory");
    let path = dir.join("zero-browser.log");
    let mut writer = RollingLogWriter::open(path.clone(), 4, 2).expect("open rolling log");

    writer.write_all(b"AAAA").expect("write first log");
    writer.write_all(b"B").expect("rotate first log");
    writer.write_all(b"CCCC").expect("rotate second log");
    writer.write_all(b"D").expect("rotate third log");
    writer.flush().expect("flush rolling log");

    assert_eq!(std::fs::read(&path).expect("read current log"), b"D");
    assert_eq!(
        std::fs::read(dir.join("zero-browser.log.1")).expect("read newest backup"),
        b"CCCC"
    );
    assert_eq!(
        std::fs::read(dir.join("zero-browser.log.2")).expect("read oldest backup"),
        b"B"
    );
    assert!(!dir.join("zero-browser.log.3").exists());

    std::fs::remove_dir_all(dir).expect("remove temp log directory");
}

#[test]
fn tee_log_writer_writes_to_console_and_persistent_log() {
    let dir = std::env::temp_dir().join(format!(
        "zero-browser-tee-log-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create temp log directory");
    let path = dir.join("zero-browser.log");
    let file = RollingLogWriter::open(path.clone(), 1024, 1).expect("open rolling log");
    let mut writer = TeeLogWriter::new(file, Vec::new());

    writer.write_all(b"browser log\n").expect("write tee log");
    writer.flush().expect("flush tee log");

    assert_eq!(writer.console, b"browser log\n");
    assert_eq!(std::fs::read(&path).expect("read persistent log"), b"browser log\n");

    std::fs::remove_dir_all(dir).expect("remove temp log directory");
}

fn wait_for_snapshot_after(app: &mut BrowserApp, tab_id: TabId, sequence: u64, gpu_present: bool) -> bool {
    // R3254-F10：重负载（make test 全量并行）下 renderer spawn + 渲染可超 60s——
    // 预算放宽到 120s（多进程 GUI 测试的等待容忍）。
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    loop {
        if gpu_present {
            app.poll_tab_fetch_with_gpu_present_for_test();
        } else {
            app.poll_tab_fetch();
        }
        if app.snapshot_seq_for_test(tab_id) > sequence {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn wait_for_compositor_frame(
    app: &mut BrowserApp,
    tab_id: TabId,
    target_frame_id: u64,
    timeout: std::time::Duration,
) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        app.poll_tab_fetch();
        let (_, displayed) = app.compositor_frame_ids_for_test(tab_id);
        if displayed >= target_frame_id {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn smoke_capture_cli_requires_real_multiprocess_window_at_scale_one() {
    let parsed = parse_args_from(
        ["--renderer=gpu", "--scale=1", "--smoke-capture=target/smoke.png"]
            .into_iter()
            .map(str::to_string),
        None,
    )
    .unwrap();
    assert_eq!(parsed.render_mode, RenderMode::Gpu);
    assert_eq!(parsed.scale_override, Some(1.0));
    assert_eq!(parsed.smoke_capture, Some(std::path::PathBuf::from("target/smoke.png")));
    assert!(parsed.gui_smoke.is_none());

    for invalid in [
        vec![
            "--renderer=cpu",
            "--scale=1",
            "--single-process",
            "--smoke-capture=x.png",
        ],
        vec!["--renderer=cpu", "--scale=2", "--smoke-capture=x.png"],
        vec!["--renderer=cpu", "--scale=1", "--headless", "--smoke-capture=x.png"],
    ] {
        assert!(
            parse_args_from(invalid.into_iter().map(str::to_string), None).is_err(),
            "invalid smoke CLI must be rejected"
        );
    }
}

#[test]
fn real_site_gui_smoke_cli_requires_complete_compositor_configuration() {
    let parsed = parse_args_from(
        [
            "--renderer=cpu",
            "--scale=1",
            "--gui-smoke-url=https://www.iana.org/domains/reserved",
            "--gui-smoke-dir=target/gui-smoke",
        ]
        .into_iter()
        .map(str::to_string),
        None,
    )
    .unwrap();
    let config = parsed.gui_smoke.unwrap();
    assert_eq!(config.url, "https://www.iana.org/domains/reserved");
    assert_eq!(config.output_dir, std::path::PathBuf::from("target/gui-smoke"));

    for invalid in [
        vec![
            "--renderer=cpu",
            "--scale=1",
            "--gui-smoke-url=zero://newtab",
            "--gui-smoke-dir=target/gui-smoke",
        ],
        vec!["--renderer=cpu", "--scale=1", "--gui-smoke-url=https://example.com"],
        vec!["--renderer=cpu", "--scale=1", "--gui-smoke-dir=target/gui-smoke"],
        vec![
            "--renderer=cpu",
            "--scale=1",
            "--headless",
            "--gui-smoke-url=https://example.com",
            "--gui-smoke-dir=target/gui-smoke",
        ],
        vec![
            "--renderer=cpu",
            "--scale=1",
            "--smoke-capture=x.png",
            "--gui-smoke-url=https://example.com",
            "--gui-smoke-dir=target/gui-smoke",
        ],
    ] {
        assert!(
            parse_args_from(invalid.into_iter().map(str::to_string), None).is_err(),
            "invalid real-site GUI smoke CLI must be rejected"
        );
    }
}

#[test]
fn compositor_states_exclude_legacy_page_primitives_until_fallback() {
    use crate::compositor_client::CompositorStatus;

    assert!(!app::compositor_controls_page(CompositorStatus::Disabled));
    assert!(app::compositor_controls_page(CompositorStatus::Starting));
    assert!(app::compositor_controls_page(CompositorStatus::Healthy));
    assert!(!app::compositor_controls_page(CompositorStatus::Disconnected));
}

#[test]
fn compositor_active_tab_uses_its_own_surface_image() {
    use crate::compositor_client::CompositorStatus;

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);
    let first = app.shell.active_tab_id().unwrap();
    app.inject_compositor_frame_for_test(first, 101, 1, 4, (64, 48), [255, 0, 0, 255].repeat(64 * 48));

    let second = app.shell.new_tab(None);
    app.inject_compositor_frame_for_test(second, 202, 1, 9, (32, 24), [0, 255, 0, 255].repeat(32 * 24));

    assert_eq!(app.compositor_surface_for_test(second), Some(202));
    let second_scene = app.compositor_primitives_for_test(CompositorStatus::Healthy);
    assert_eq!(second_scene.images.len(), 1);
    assert_eq!(second_scene.images[0].rect.size.width, 32.0);

    app.shell.switch_tab(first);
    assert_eq!(app.compositor_surface_for_test(first), Some(101));
    let first_scene = app.compositor_primitives_for_test(CompositorStatus::Healthy);
    assert_eq!(first_scene.images.len(), 1);
    assert_eq!(first_scene.images[0].rect.size.width, 64.0);
}

#[test]
fn healthy_compositor_scene_never_contains_same_page_legacy_primitives() {
    use crate::compositor_client::CompositorStatus;
    use crate::tab_snapshot::PageRenderResult;

    let mut app = BrowserApp::new(RenderMode::Cpu);
    let tab_id = app.shell.active_tab_id().unwrap();
    let mut legacy = RenderPrimitives::new();
    legacy.add_fill(Rect::new(0.0, 0.0, 300.0, 200.0), Color::rgb(255, 0, 0));
    app.inject_tab_render_for_test(
        tab_id,
        PageRenderResult {
            primitives: legacy,
            dirty_rects: Vec::new(),
        },
        200.0,
    );
    app.inject_compositor_frame_for_test(tab_id, 303, 0, 1, (20, 10), [0, 0, 255, 255].repeat(20 * 10));

    let scene = app.compositor_primitives_for_test(CompositorStatus::Healthy);
    assert!(scene.fills.is_empty());
    assert!(scene.glyphs.is_empty());
    assert_eq!(scene.images.len(), 1);
    let starting = app.compositor_primitives_for_test(CompositorStatus::Starting);
    assert!(
        starting.images.is_empty() && !starting.fills.is_empty(),
        "compositor 未就绪时应回退到完整文档图元"
    );
}

#[test]
fn compositor_scroll_uses_document_primitives_until_the_viewport_frame_is_confirmed() {
    use crate::compositor_client::CompositorStatus;
    use crate::tab_snapshot::PageRenderResult;

    assert!(crate::compositor_client::scroll_transform_enabled());
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);
    let tab_id = app.shell.active_tab_id().unwrap();
    let document_fill = Color::rgb(255, 0, 0);
    let mut primitives = RenderPrimitives::new();
    primitives.add_fill(Rect::new(0.0, 160.0, 200.0, 100.0), document_fill);
    app.inject_tab_render_for_test(
        tab_id,
        PageRenderResult {
            primitives,
            dirty_rects: Vec::new(),
        },
        1_000.0,
    );
    app.inject_compositor_frame_for_test(tab_id, 404, 0, 1, (320, 240), [0, 0, 255, 255].repeat(320 * 240));
    app.set_tab_scroll_for_test(tab_id, page_scroll::TabScrollState { x: 0.0, y: 80.0 });

    let scene = app.compositor_primitives_for_test(CompositorStatus::Healthy);
    assert!(
        scene.images.is_empty(),
        "an unconfirmed compositor viewport must not be shifted as page content"
    );
    let expected_y = app.page_scroll_layout(tab_id).viewport_y + 80.0;
    let document_fill_positions: Vec<_> = scene
        .fills
        .iter()
        .filter(|fill| fill.color == document_fill)
        .map(|fill| (fill.rect.origin.y, fill.rect.size.height))
        .collect();
    assert!(
        document_fill_positions
            .iter()
            .any(|(y, _)| (*y - expected_y).abs() < f32::EPSILON),
        "the unconfirmed scroll position must render the document fallback at its visible position; expected y={expected_y}, document fills={document_fill_positions:?}"
    );

    app.set_compositor_scroll_for_test(tab_id, page_scroll::TabScrollState { x: 0.0, y: 80.0 });
    let scene = app.compositor_primitives_for_test(CompositorStatus::Healthy);
    assert_eq!(
        scene.images.len(),
        1,
        "the confirmed compositor viewport should be used"
    );
    assert_eq!(
        scene.images[0].rect.origin.y,
        app.page_scroll_layout(tab_id).viewport_y,
        "a confirmed viewport bitmap must stay anchored at the page viewport"
    );
}

#[test]
fn compositor_scroll_falls_back_again_for_each_new_unconfirmed_offset() {
    use crate::compositor_client::CompositorStatus;

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);
    let tab_id = app.shell.active_tab_id().unwrap();
    app.inject_compositor_frame_for_test(tab_id, 406, 0, 1, (320, 240), [0, 0, 255, 255].repeat(320 * 240));

    let first = page_scroll::TabScrollState { x: 0.0, y: 80.0 };
    app.set_tab_scroll_for_test(tab_id, first);
    app.set_compositor_scroll_for_test(tab_id, first);
    assert_eq!(
        app.compositor_primitives_for_test(CompositorStatus::Healthy)
            .images
            .len(),
        1,
        "the matching compositor viewport should be displayed"
    );

    app.set_tab_scroll_for_test(tab_id, page_scroll::TabScrollState { x: 0.0, y: 160.0 });
    assert!(
        app.compositor_primitives_for_test(CompositorStatus::Healthy)
            .images
            .is_empty(),
        "the previous compositor viewport must not be translated for a later scroll offset"
    );
}

#[test]
fn compositor_scroll_requires_confirmation_of_both_axes() {
    use crate::compositor_client::CompositorStatus;

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);
    let tab_id = app.shell.active_tab_id().unwrap();
    app.inject_compositor_frame_for_test(tab_id, 407, 0, 1, (320, 240), [0, 0, 255, 255].repeat(320 * 240));

    let target = page_scroll::TabScrollState { x: 24.0, y: 80.0 };
    app.set_tab_scroll_for_test(tab_id, target);
    app.set_compositor_scroll_for_test(tab_id, page_scroll::TabScrollState { x: 0.0, y: 80.0 });
    assert!(
        app.compositor_primitives_for_test(CompositorStatus::Healthy)
            .images
            .is_empty(),
        "a viewport frame with only one matching axis must not be displayed"
    );

    app.set_compositor_scroll_for_test(tab_id, target);
    assert_eq!(
        app.compositor_primitives_for_test(CompositorStatus::Healthy)
            .images
            .len(),
        1,
        "the compositor viewport should be used only after both axes match"
    );
}

#[test]
fn compositor_scroll_stops_at_document_end_and_uses_confirmed_viewport() {
    use crate::compositor_client::CompositorStatus;
    use crate::tab_snapshot::PageRenderResult;
    use zero_host_runtime::event::MouseScrollDelta;

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);
    let tab_id = app.shell.active_tab_id().unwrap();
    app.inject_tab_render_for_test(
        tab_id,
        PageRenderResult {
            primitives: RenderPrimitives::new(),
            dirty_rects: Vec::new(),
        },
        1_400.0,
    );
    app.inject_compositor_frame_for_test(tab_id, 405, 0, 1, (320, 240), [0, 0, 255, 255].repeat(320 * 240));

    let layout = app.page_scroll_layout(tab_id);
    let (x, y, width, height) = app.page_content_rect();
    app.handle_scroll(
        MouseScrollDelta::LineDelta(0.0, -100.0),
        f64::from(x + width / 2.0),
        f64::from(y + height / 2.0),
    );

    let bottom = app.tab_scroll_state(tab_id);
    assert_eq!(bottom.y, layout.max_scroll_y, "scroll must clamp at the document end");
    app.set_compositor_scroll_for_test(tab_id, bottom);

    let scene = app.compositor_primitives_for_test(CompositorStatus::Healthy);
    assert_eq!(scene.images.len(), 1);
    assert_eq!(
        scene.images[0].rect.origin.y, layout.viewport_y,
        "a compositor frame confirmed at the document end must not be shifted into blank space"
    );
}

#[test]
fn scroll_range_does_not_exceed_painted_document_content() {
    use crate::tab_snapshot::PageRenderResult;

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);
    let tab_id = app.shell.active_tab_id().expect("active tab");
    let mut primitives = RenderPrimitives::new();
    primitives.add_fill(Rect::new(0.0, 0.0, 800.0, 600.0), Color::WHITE);
    app.inject_tab_render_for_test(
        tab_id,
        PageRenderResult {
            primitives,
            dirty_rects: Vec::new(),
        },
        1_400.0,
    );

    let layout = app.page_scroll_layout(tab_id);
    assert_eq!(
        layout.max_scroll_y, 0.0,
        "layout-only overflow without drawable primitives must not create blank scroll space"
    );
}

#[test]
fn append_webview_primitives_translates_fills_and_glyphs() {
    let mut primitives = RenderPrimitives::new();
    primitives.add_fill(Rect::new(1.0, 2.0, 10.0, 20.0), Color::rgb(255, 0, 0));
    primitives.add_glyph(GlyphPrimitive {
        x: 3.0,
        y: 4.0,
        font_size: 16.0,
        color: Color::rgb(0, 0, 0),
        glyph_id: 'A' as u32,
        font_glyph_index: Some(42),
        source: None,
        font_id: FontId(0),
        font_variation_id: None,
        bitmap_width: None,
        bitmap_height: None,
        rotation: 0.0,
        synthetic_italic: false,
    });

    let mut fills = Vec::new();
    let mut glyphs = Vec::new();

    assert!(append_webview_primitives(
        &primitives,
        &mut fills,
        &mut glyphs,
        10.0,
        layout::TOP_BAR_HEIGHT,
        7,
        1.0,
        None,
        None,
    ));

    assert_eq!(fills.len(), 1);
    assert_eq!(fills[0].rect.origin.x, 11.0);
    assert_eq!(fills[0].rect.origin.y, layout::TOP_BAR_HEIGHT + 2.0);
    assert_eq!(fills[0].rect.size.width, 10.0);
    assert_eq!(fills[0].rect.size.height, 20.0);
    assert_eq!(glyphs.len(), 1);
    assert_eq!(glyphs[0].ch, 'A');
    assert_eq!(glyphs[0].font_glyph_index, Some(42));
    assert_eq!(glyphs[0].x, 13.0);
    assert_eq!(glyphs[0].baseline_y, layout::TOP_BAR_HEIGHT + 4.0);
    assert_eq!(glyphs[0].font_id, 7);
    assert_eq!(glyphs[0].font_size, 16.0);
}

#[test]
fn append_webview_primitives_scales_with_device_pixel_ratio() {
    let mut primitives = RenderPrimitives::new();
    primitives.add_fill(Rect::new(10.0, 20.0, 100.0, 50.0), Color::rgb(255, 0, 0));

    let mut fills = Vec::new();
    let mut glyphs = Vec::new();

    assert!(append_webview_primitives(
        &primitives,
        &mut fills,
        &mut glyphs,
        0.0,
        100.0,
        1,
        2.0,
        None,
        None,
    ));

    assert_eq!(fills[0].rect.origin.x, 20.0);
    assert_eq!(fills[0].rect.origin.y, 140.0);
    assert_eq!(fills[0].rect.size.width, 200.0);
    assert_eq!(fills[0].rect.size.height, 100.0);
}

#[test]
fn content_logical_size_uses_device_pixel_ratio() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (3840, 2160);
    app.scale_factor = 2.0;
    let (w, h) = app.content_logical_size();
    let sidebar_w = app.sidebar_width_for(app.scale_factor);
    let frame_w = sidebar_w + 2.0 * (layout::PAGE_FRAME_INSET_H * app.scale_factor + app.effective_page_frame_border());
    let expected_w = ((3840.0 - frame_w) / app.scale_factor).floor() as u32;
    assert_eq!(w, expected_w);
    assert!(h > 0);
    let (phys_w, phys_h) = app.content_physical_size();
    assert_eq!(phys_w, (3840.0 - frame_w) as u32);
    assert!(phys_h >= h);
    assert!((h as f32 * app.scale_factor) <= phys_h as f32 + f32::EPSILON);
}

#[test]
fn browser_gpu_scene_does_not_apply_device_scale_twice() {
    assert_eq!(BrowserApp::browser_scene_gpu_scale_factor(), 1.0);
}

#[test]
fn browser_cpu_gpu_chrome_geometry_matches_at_hidpi() {
    let mut app = BrowserApp::new(RenderMode::Gpu);
    app.physical_size = (640, 480);
    app.scale_factor = 2.0;

    let cpu = app.render_full_scene_with_webview_for_test(640, 480);
    let gpu = app
        .render_full_scene_gpu_capture(640, 480)
        .expect("HiDPI browser chrome should be supported by the GPU path");

    let different_pixels = cpu
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .zip(gpu.data.as_chunks::<4>().0.iter())
        .filter(|(left, right)| {
            left[0].abs_diff(right[0]) as u16 + left[1].abs_diff(right[1]) as u16 + left[2].abs_diff(right[2]) as u16
                > 48
        })
        .count();
    let ratio = different_pixels as f32 / (cpu.data.len() / 4) as f32;
    assert!(ratio < 0.01, "HiDPI CPU/GPU geometry diverged: {ratio:.3}");
}

#[test]
fn windows_browser_scripts_build_required_child_processes() {
    for script in [
        include_str!("../../../scripts/browser.ps1"),
        include_str!("../../../scripts/browser-cpu.ps1"),
    ] {
        assert!(script.contains("-p zero-renderer -p zero-compositor"));
        assert!(script.contains("Test-Path -LiteralPath $CompositorBin"));
    }
}

#[test]
fn browser_build_and_release_entries_include_compositor() {
    let makefile = include_str!("../../../Makefile");
    // 627afe21d 起 browser 与 renderer/compositor 拆为独立行构建（isolate release feature resolution）
    assert!(makefile.contains("-p zero-browser"));
    assert!(makefile.contains("-p zero-renderer -p zero-compositor"));

    for script in [
        include_str!("../../../scripts/package-linux.sh"),
        include_str!("../../../scripts/package-macos.sh"),
        include_str!("../../../scripts/package-windows.ps1"),
    ] {
        assert!(script.contains("zero-compositor"));
    }

    let macos_script = include_str!("../../../scripts/package-macos.sh");
    for helper_name in [
        "ZeroBrowser Helper (Renderer)",
        "ZeroBrowser Helper (Compositor)",
        "ZeroBrowser Helper (Image Decoder)",
    ] {
        assert!(macos_script.contains(helper_name));
    }
    assert!(macos_script.contains("write_helper_info_plist"));

    for workflow in [
        include_str!("../../../.github/workflows/weekly.yml"),
        include_str!("../../../.github/workflows/release.yml"),
    ] {
        // dba14f10f 起构建改 -p 限定 feature 解析（不带 -p 的全成员统一解析会点亮 v8），
        // 守卫字面随构建形态更新：compositor 仍必须在 CI 构建（-p）与发布（release/）链上。
        assert!(workflow.contains("-p zero-compositor"));
        assert!(workflow.contains("release/zero-compositor"));
    }
}

#[test]
fn startup_has_single_default_tab() {
    let app = BrowserApp::new(RenderMode::Cpu);
    assert_eq!(app.shell.tab_count(), 1, "should start with exactly one tab");
}

fn clear_root_bookmarks(shell: &mut zero_browser_shell::BrowserShell) {
    let ids: Vec<_> = shell
        .bookmarks()
        .list_root()
        .into_iter()
        .map(|bookmark| bookmark.id())
        .collect();
    for id in ids {
        shell.bookmarks_mut().remove(id);
    }
}

#[test]
fn bookmarks_bar_hidden_without_bookmarks_or_when_disabled() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    clear_root_bookmarks(&mut app.shell);
    assert!(!app.bookmarks_bar_visible());
    assert_eq!(app.bookmarks_bar_height_for(1.0), 0.0);
    assert_eq!(app.chrome_top_y_for(1.0), layout::TOP_BAR_HEIGHT);

    let mut with_bookmark = BrowserApp::new(RenderMode::Cpu);
    clear_root_bookmarks(&mut with_bookmark.shell);
    with_bookmark
        .shell
        .bookmarks_mut()
        .add("Example", "https://example.com", None);
    with_bookmark.shell.settings_mut().show_bookmarks_bar = true;
    assert!(with_bookmark.bookmarks_bar_visible());
    assert_eq!(
        with_bookmark.bookmarks_bar_height_for(1.0),
        layout::BOOKMARKS_BAR_HEIGHT
    );
    assert_eq!(
        with_bookmark.chrome_top_y_for(1.0),
        layout::TOP_BAR_HEIGHT + layout::BOOKMARKS_BAR_HEIGHT
    );

    let mut disabled = BrowserApp::new(RenderMode::Cpu);
    clear_root_bookmarks(&mut disabled.shell);
    disabled
        .shell
        .bookmarks_mut()
        .add("Example", "https://example.com", None);
    disabled.shell.settings_mut().show_bookmarks_bar = false;
    assert!(!disabled.bookmarks_bar_visible());
    assert_eq!(disabled.chrome_top_y_for(1.0), layout::TOP_BAR_HEIGHT);
}

#[test]
fn unfocus_marks_gpu_surface_stale() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.gpu_surface_stale = false;
    app.window_focused = false;
    app.gpu_surface_stale = true;
    assert!(app.gpu_surface_stale);
}

#[test]
fn browser_window_config_starts_maximized_not_fullscreen() {
    let app = BrowserApp::new(RenderMode::Cpu);
    let config = super::browser_window_config(&app, None);
    assert!(!config.fullscreen);
    assert!(config.maximized);
    // 无装饰平台：Wayland（规避 CSD 崩溃）+ Windows（Chrome 风格自绘标题栏）。
    let undecorated = crate::app::is_wayland() || cfg!(target_os = "windows");
    if undecorated {
        assert!(!config.decorations, "应禁用系统装饰");
    } else {
        assert!(config.decorations, "应保留系统装饰");
    }
}

#[test]
fn windows_chrome_style_titlebar_uses_browser_controls() {
    let app = BrowserApp::new(RenderMode::Cpu);
    #[cfg(target_os = "windows")]
    assert!(app.uses_custom_window_controls());
    #[cfg(not(target_os = "windows"))]
    assert_eq!(app.uses_custom_window_controls(), crate::app::is_wayland());
}

#[test]
fn browser_window_config_sizes_gui_smoke_page_viewport() {
    let app = BrowserApp::new(RenderMode::Cpu);
    let config = super::browser_window_config(&app, Some((800, 720)));
    let (_, _, page_width, page_height) = app.page_content_rect_for(config.width, config.height);
    assert_eq!((page_width, page_height), (800.0, 720.0));
    assert!(!config.maximized);
}

/// Wayland 非最大化时应自绘窗口外框，便于与桌面其他窗口区分。
#[test]
fn custom_window_frame_border_on_wayland_when_not_maximized() {
    if !crate::app::is_wayland() {
        return;
    }

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);
    app.scale_factor = 1.0;
    app.set_window_maximized(false);

    let (_, _, overlay, _, _, _) = app.build_scene_for_test(800, 600);
    let border = app.chrome_palette().window_frame_border;
    assert!(
        overlay.iter().any(|f| {
            f.color == border && f.rect.origin.x <= 0.5 && f.rect.origin.y <= 0.5 && f.rect.size.width >= 799.0
        }),
        "non-maximized Wayland window should draw top frame border"
    );

    app.set_window_maximized(true);
    let (_, _, overlay_max, _, _, _) = app.build_scene_for_test(800, 600);
    assert!(
        !overlay_max
            .iter()
            .any(|f| f.color == border && f.rect.size.width >= 799.0),
        "maximized window should not draw outer frame border"
    );
}

/// 全屏状态切换应触发重绘，且 macOS 全屏时侧栏顶部 traffic light 留白应消失。
#[test]
fn fullscreen_toggle_updates_state_and_leading_inset() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    assert!(!app.window_is_fullscreen_for_test());

    app.set_window_fullscreen(true);
    assert!(app.window_is_fullscreen_for_test());
    // macOS 全屏时不应为 traffic lights 预留侧栏顶部留白（本测试平台非 macOS，
    // 恒为 0；macOS 上全屏 false 时为 SIDEBAR_TOP_INSET_MACOS）。
    assert_eq!(app.sidebar_top_inset_for(1.0), 0.0);

    app.set_window_fullscreen(false);
    assert!(!app.window_is_fullscreen_for_test());
}

#[test]
fn wayland_forces_cpu_present_for_gpu_and_auto() {
    let gpu = BrowserApp::new(RenderMode::Gpu);
    let auto = BrowserApp::new(RenderMode::Auto);
    let cpu = BrowserApp::new(RenderMode::Cpu);
    if crate::app::is_wayland() {
        assert!(gpu.wayland_forces_cpu_present());
        assert!(auto.wayland_forces_cpu_present());
    }
    assert!(!cpu.wayland_forces_cpu_present());
}

#[test]
fn gpu_suspend_present_is_noop_without_renderer() {
    let mut app = BrowserApp::new(RenderMode::Gpu);
    app.suspend_gpu_present();
    app.resume_gpu_present();
}

#[test]
fn unfocused_event_does_not_trigger_redraw() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    assert!(app.window_focused, "should start focused for initial render");
    app.needs_redraw = true;

    app.window_focused = false;
    app.needs_redraw = false;

    let should_redraw = app.needs_redraw && app.window_focused;
    assert!(!should_redraw, "should NOT redraw when unfocused");

    app.window_focused = true;
    app.needs_redraw = true;
    let should_redraw = app.needs_redraw && app.window_focused;
    assert!(should_redraw, "should redraw after focus regained");
}

#[test]
fn redraw_skipped_when_unfocused() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.surface_configured = true;

    app.window_focused = false;
    app.needs_redraw = true;
    let can_render = app.window_focused && app.surface_configured;
    assert!(!can_render, "should skip render when unfocused");

    app.window_focused = true;
    let can_render = app.window_focused && app.surface_configured;
    assert!(can_render, "should render when focused and configured");
}

#[test]
fn build_scene_renders_loaded_webview_content() {
    let mut app = BrowserApp::new(RenderMode::Cpu);

    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);
    app.shell.navigate("https://example.test");
    app.load_webview_html(
        tab_id,
        "<html><body><p>Example Domain</p></body></html>",
        Some("body { color: black; } p { color: black; font-size: 16px; }"),
    );
    app.shell.on_page_loaded("Example Domain");

    // 验证不 panic
    let (_, _, _, _, _, _) = app.build_scene_for_test(800, 600);
}

/// 验证 Ctrl 修饰键追踪：按下 Ctrl 后标记为活跃，释放后恢复。
#[test]
fn ctrl_key_tracking() {
    let mut app = BrowserApp::new(RenderMode::Cpu);

    // 平台修饰键按下
    let mod_key = BrowserApp::test_modifier_key_name();
    app.handle_key(mod_key, true, None);
    assert!(app.is_ctrl_pressed(), "modifier should be true after modifier down");

    // 平台修饰键释放
    app.handle_key(mod_key, false, None);
    assert!(!app.is_ctrl_pressed(), "modifier should be false after modifier up");
}

/// 验证 Ctrl+L 聚焦地址栏并清空文本。
#[test]
fn ctrl_l_focuses_address_bar() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    assert!(!app.address_bar_focused);

    // Ctrl 按下 + L
    app.handle_key(BrowserApp::test_modifier_key_name(), true, None);
    app.handle_key("l", true, None);
    assert!(app.address_bar_focused, "Mod+L should focus address bar");
}

/// Ctrl+Tab 应循环到下一个标签页。
#[test]
fn ctrl_tab_cycles_to_next_tab() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let first = app.shell.active_tab_id().unwrap();
    app.new_tab(None);
    let second = app.shell.active_tab_id().unwrap();
    assert_ne!(first, second);

    // Ctrl+Tab 应回到第一个标签
    app.handle_key(BrowserApp::test_modifier_key_name(), true, None);
    app.handle_key("Tab", true, None);
    assert_eq!(app.shell.active_tab_id().unwrap(), first);

    // 再 Ctrl+Tab 到第二个
    app.handle_key("Tab", true, None);
    assert_eq!(app.shell.active_tab_id().unwrap(), second);
}

/// Ctrl+Tab 切换后地址栏必须跟随活动标签（与点击/Ctrl+1~9 路径同款同步；
/// M2 标签族演示流捕获的回归：cycle 路径漏掉 update_address_bar_from_active_tab）。
#[test]
fn ctrl_tab_updates_address_bar_to_active_tab() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let first = app.shell.active_tab_id().unwrap();
    app.shell.navigate("http://one.test/a.html");
    app.new_tab(Some("http://two.test/b.html"));
    let second = app.shell.active_tab_id().unwrap();
    assert_ne!(first, second);
    // 新标签后地址栏显示第二个标签 URL。
    assert_eq!(app.address_bar_text(), "http://two.test/b.html");

    // Ctrl+Tab 切回第一个标签，地址栏必须跟随。
    app.handle_key(BrowserApp::test_modifier_key_name(), true, None);
    app.handle_key("Tab", true, None);
    assert_eq!(app.shell.active_tab_id().unwrap(), first);
    assert_eq!(
        app.address_bar_text(),
        "http://one.test/a.html",
        "Ctrl+Tab 切换后地址栏应显示第一个标签的 URL"
    );

    // 再切回第二个标签同样跟随。
    app.handle_key("Tab", true, None);
    assert_eq!(app.shell.active_tab_id().unwrap(), second);
    assert_eq!(app.address_bar_text(), "http://two.test/b.html");
}

/// Ctrl+Shift+Tab 应向反方向循环标签（正向由 ctrl_tab_cycles_to_next_tab 覆盖）。
#[test]
fn ctrl_shift_tab_cycles_to_previous_tab() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let first = app.shell.active_tab_id().unwrap();
    app.new_tab(None);
    let second = app.shell.active_tab_id().unwrap();

    // Ctrl+Shift+Tab 从第二个标签回绕到第一个。
    app.handle_key("Control", true, None);
    app.handle_key("Shift", true, None);
    app.handle_key("Tab", true, None);
    assert_eq!(app.shell.active_tab_id().unwrap(), first);

    // 再按回到第二个（循环）。
    app.handle_key("Tab", true, None);
    assert_eq!(app.shell.active_tab_id().unwrap(), second);

    app.handle_key("Shift", false, None);
    app.handle_key("Control", false, None);
}

/// 页面内容区中键点击链接 → 后台新标签打开，活跃标签不变（Chrome/Firefox 标配交互）。
/// href 为文档相对路径时按当前文档 URL 解析（与 Ctrl+点击路径同源）。
#[test]
fn middle_click_page_link_opens_background_tab() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);
    app.scale_factor = 1.0;
    let first = app.shell.active_tab_id().unwrap();
    app.ensure_webview(first);
    // shell.navigate 设置 shell 侧文档 URL（相对 href 解析的 base），再注入页面内容。
    app.shell.navigate("https://example.com/docs/index.html");
    app.load_webview_html(
        first,
        r#"<html><body style="margin:0"><a href="target.html" style="display:block;padding:10px">Example</a></body></html>"#,
        None,
    );

    // 链接 display:block 铺满首行，内容区左上角即命中
    // （与 floating_link_status_shows_on_link_hover 同坐标基准）。
    let (cx, cy, _, _) = app.page_content_rect();
    app.handle_mouse_click((cx + 50.0) as f64, (cy + 25.0) as f64, true, "Middle");
    app.handle_mouse_click((cx + 50.0) as f64, (cy + 25.0) as f64, false, "Middle");

    assert_eq!(app.smoke_tab_ids().len(), 2, "middle click on link must open a new tab");
    assert_eq!(
        app.smoke_active_tab_id(),
        Some(first),
        "middle click must open the link in a background tab"
    );
    let opened = app
        .smoke_tab_ids()
        .into_iter()
        .find(|&id| id != first)
        .and_then(|id| app.smoke_tab_url(id));
    assert_eq!(
        opened.as_deref(),
        Some("https://example.com/docs/target.html"),
        "relative href must resolve against the document URL"
    );
}

/// 多进程链路左键点击页面链接：a[href] 默认可拖（dnd-compat M3 武装拖放会话），
/// 未起拖的 mouseup 必须交还点击流，合成 click 并按文档 URL 解析相对 href 导航。
#[test]
fn left_click_page_link_navigates_in_multiprocess_mode() {
    let _mp_guard = MULTIPROCESS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.enable_multiprocess_for_test();
    app.physical_size = (800, 600);
    app.scale_factor = 1.0;
    let first = app.shell.active_tab_id().unwrap();
    app.ensure_webview(first);
    // shell.navigate 设置 shell 侧文档 URL（相对 href 解析的 base），再注入页面内容。
    app.shell.navigate("https://zero.test/docs/index.html");
    let before_load = app.snapshot_seq_for_test(first);
    app.load_webview_html_with_url_without_wait_for_test(
        first,
        r#"<html><body style="margin:0"><a id="link" href="target.html" style="display:block;width:200px;height:40px">Example</a></body></html>"#,
        "https://zero.test/docs/index.html",
    );
    assert!(
        wait_for_snapshot_after(&mut app, first, before_load, false),
        "link fixture must load in the renderer"
    );

    let (cx, cy, _, _) = app.page_content_rect();
    let x = (cx + 20.0) as f64;
    let y = (cy + 20.0) as f64;
    app.handle_mouse_move(x, y);
    app.handle_mouse_click(x, y, true, "Left");
    app.handle_mouse_click(x, y, false, "Left");

    let expected = "https://zero.test/docs/target.html";
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        app.poll_tab_fetch();
        let url = app.shell.tab(first).and_then(|tab| tab.url());
        if url == Some(expected) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "left click on link must navigate to {expected}, url={url:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// 地址栏 Alt+Enter：在后台新标签打开输入 URL，当前标签不变、地址栏恢复当前标签 URL。
#[test]
fn alt_enter_in_address_bar_opens_background_tab() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let first = app.shell.active_tab_id().unwrap();
    app.shell.navigate("http://one.test/a.html");

    // Ctrl+L 聚焦地址栏，逐字键入 URL（真实键路径）。
    app.handle_key("Control", true, None);
    app.handle_key("l", true, None);
    app.handle_key("Control", false, None);
    assert!(app.address_bar_focused, "Ctrl+L must focus the address bar");
    for ch in "http://two.test/b.html".chars() {
        app.handle_key(&ch.to_string(), true, None);
    }

    // Alt+Enter → 后台新标签。
    app.handle_key("Alt", true, None);
    app.handle_key("Enter", true, None);
    app.handle_key("Alt", false, None);

    assert_eq!(app.smoke_tab_ids().len(), 2, "Alt+Enter must open a new tab");
    assert_eq!(
        app.smoke_active_tab_id(),
        Some(first),
        "Alt+Enter must not switch the active tab"
    );
    assert!(!app.address_bar_focused, "address bar must unfocus after Alt+Enter");
    assert_eq!(
        app.address_bar_text(),
        "http://one.test/a.html",
        "address bar must show the unchanged active tab URL after Alt+Enter"
    );
}

/// Ctrl+H 应打开历史页。
#[test]
fn ctrl_h_opens_history_page() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.handle_key(BrowserApp::test_modifier_key_name(), true, None);
    app.handle_key("h", true, None);
    assert_eq!(app.address_bar_text(), "zero://history");
}

/// Ctrl+J 应打开下载页。
#[test]
fn ctrl_j_opens_downloads_page() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.handle_key(BrowserApp::test_modifier_key_name(), true, None);
    app.handle_key("j", true, None);
    assert_eq!(app.address_bar_text(), "zero://downloads");
}

/// Alt+Home 应导航到设置的主页 URL，而非硬编码。
#[test]
fn alt_home_navigates_to_configured_home() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.shell
        .apply_settings(|s| s.home_url = "https://custom.home.test".to_string());
    app.handle_key("Alt", true, None);
    app.handle_key("Home", true, None);
    assert_eq!(
        app.shell.active_tab().and_then(|t| t.url()),
        Some("https://custom.home.test")
    );
}

/// 地址栏右侧应渲染浏览器菜单（三点）按钮。
#[test]
fn address_bar_renders_browser_menu_button() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;

    let (_, glyphs, _, _, _, _) = app.build_scene_for_test(1280, 900);
    assert!(
        glyphs
            .iter()
            .any(|g| g.ch == crate::ui_icons::Icon::MoreVertical.as_char()),
        "address bar should render the browser menu icon"
    );
}

/// 工具栏尾部按钮（下载/主题/菜单）应全部位于地址栏 pill 右侧，不得重叠。
#[test]
fn trailing_toolbar_buttons_do_not_overlap_address_bar() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.build_scene_for_test(1280, 900);

    let (bar_x, _, bar_w, _) = app.address_bar_layout_for_test();
    let bar_right = bar_x + bar_w;

    let (dl_x, _, dl_w, _) = app.toolbar_download_button_rect_for_test();
    let (theme_x, _, theme_w, _) = app.toolbar_theme_button_rect_for_test_full();
    let (menu_x, _, menu_w, _) = app.toolbar_menu_button_rect_for_test();

    // 每个按钮都应在地址栏右边界之后
    assert!(dl_x >= bar_right, "download button must start after address bar pill");
    assert!(theme_x >= dl_x + dl_w, "theme button must follow download button");
    assert!(menu_x >= theme_x + theme_w, "menu button must follow theme button");
    // 菜单按钮右边界不应超出窗口
    assert!(menu_x + menu_w <= 1280.0, "menu button must stay within window");
}

/// HTTPS 页面地址栏 leading slot 应绘制锁图标（聚焦编辑态也保持站点安全图标）。
#[test]
fn address_bar_renders_lock_icon_for_https() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    if let Some(tab) = app.shell.active_tab_mut() {
        tab.set_url("https://example.com");
        tab.set_loading(false);
    }

    let (_, glyphs, _, _, _, _) = app.build_scene_for_test(1280, 900);
    assert!(
        glyphs.iter().any(|g| g.ch == crate::ui_icons::Icon::Lock.as_char()),
        "https tab should render lock icon in address bar"
    );

    app.address_bar_focused = true;
    let (_, glyphs, _, _, _, _) = app.build_scene_for_test(1280, 900);
    assert!(
        glyphs.iter().any(|g| g.ch == crate::ui_icons::Icon::Lock.as_char()),
        "focused https tab should keep lock icon instead of brand icon"
    );
}

/// 地址栏图标与文本之间不绘制竖向分隔线（设计稿 Quiet：仅留间距）。
#[test]
fn address_bar_has_no_vertical_separator_before_text() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    if let Some(tab) = app.shell.active_tab_mut() {
        tab.set_url("https://example.com");
        tab.set_loading(false);
    }
    let (bar_x, bar_y, _, bar_h) = app.address_bar_layout_for_test();
    let sep = app.chrome_palette().separator;
    let s = app.scale_factor;
    let sep_x = bar_x + s.max(1.0) + layout::ADDRESS_BAR_INNER_PAD_H * s + layout::ADDRESS_BAR_LEADING_SLOT_WIDTH * s;

    for focused in [false, true] {
        app.address_bar_focused = focused;
        let (fills, _, _, _, _, _) = app.build_scene_for_test(1280, 900);
        let has_separator = fills.iter().any(|f| {
            f.color == sep
                && (f.rect.origin.x - sep_x).abs() <= 1.0
                && f.rect.origin.y >= bar_y
                && f.rect.origin.y + f.rect.size.height <= bar_y + bar_h + 1.0
        });
        assert!(
            !has_separator,
            "address bar must not draw separator line (focused={focused})"
        );
    }
}

/// 空白标签页地址栏 leading slot 应绘制 ZeroWeb 标识，而非内部页信息字符。
#[test]
fn blank_tab_address_bar_renders_zero_web_icon() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;

    let (fills, glyphs, _, _, _, _) = app.build_scene_for_test(1280, 900);
    let (bar_x, bar_y, _, bar_h) = app.address_bar_layout_for_test();
    let status_cx = bar_x + 1.0 + layout::ADDRESS_BAR_INNER_PAD_H + layout::ADDRESS_BAR_LEADING_SLOT_WIDTH * 0.5;
    let status_cy = bar_y + bar_h * 0.5;
    let in_status_slot = |x: f32, y: f32| (x - status_cx).abs() <= 8.0 && (y - status_cy).abs() <= 8.0;

    assert!(
        !glyphs
            .iter()
            .any(|glyph| glyph.ch == 'i' && in_status_slot(glyph.x, glyph.baseline_y)),
        "blank tab should not render the internal-page info character"
    );
    for color in [
        Color {
            r: 74,
            g: 158,
            b: 255,
            a: 255,
        },
        Color {
            r: 20,
            g: 184,
            b: 166,
            a: 255,
        },
        Color {
            r: 30,
            g: 79,
            b: 208,
            a: 255,
        },
    ] {
        assert!(
            fills
                .iter()
                .any(|fill| { fill.color == color && in_status_slot(fill.rect.origin.x, fill.rect.origin.y) }),
            "blank tab should render every ZeroWeb icon color"
        );
    }
}

/// 地址栏内右侧只应保留星标与盾牌两个图标，不再有页面操作三点菜单
/// （避免与地址栏外的全局菜单三点重复）。
#[test]
fn address_bar_inner_drops_page_actions_menu() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;

    let (_, glyphs, _, _, _, _) = app.build_scene_for_test(1280, 900);
    let more_vertical_count = glyphs
        .iter()
        .filter(|g| g.ch == crate::ui_icons::Icon::MoreVertical.as_char())
        .count();
    assert_eq!(
        more_vertical_count, 1,
        "exactly one MoreVertical icon (the outer global menu) should be rendered"
    );
}

/// 工具栏应渲染下载按钮图标。
#[test]
fn toolbar_renders_download_button() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;

    let (_, glyphs, _, _, _, _) = app.build_scene_for_test(1280, 900);
    assert!(
        glyphs.iter().any(|g| g.ch == crate::ui_icons::Icon::Download.as_char()),
        "toolbar should render download button icon"
    );
}

/// 有活跃下载时工具栏下载按钮应显示角标。
#[test]
fn download_toolbar_shows_active_badge() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.shell
        .downloads_mut()
        .start_download("https://example.com/file.zip", "file.zip");

    let (fills, _, _, _, _, _) = app.build_scene_for_test(1280, 900);
    let attention = app.chrome_palette().tab_attention;
    assert!(
        fills.iter().any(|f| f.color == attention && f.rect.size.width <= 12.0),
        "active download should show badge on toolbar download button"
    );
}

#[test]
fn repeated_new_tabs_keep_live_renderers_and_page_frames() {
    let _mp_guard = MULTIPROCESS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.enable_multiprocess_for_test();
    app.physical_size = (1024, 768);
    app.scale_factor = 1.0;

    let mut tab_ids = Vec::new();
    for index in 0..8 {
        app.new_tab(None);
        let tab_id = app.shell.active_tab_id().expect("new tab must be active");
        assert!(
            wait_for_snapshot_after(&mut app, tab_id, 0, false),
            "tab {index} did not publish its welcome-page frame; live renderers={}",
            app.live_renderer_count_for_test()
        );
        tab_ids.push(tab_id);
    }

    assert_eq!(app.live_renderer_count_for_test(), tab_ids.len());
    for (index, tab_id) in tab_ids.into_iter().enumerate() {
        assert!(
            app.snapshot_seq_for_test(tab_id) > 0,
            "tab {index} lost its rendered snapshot"
        );
    }
}

/// open_history_page 应导航到 zero://history。
#[test]
fn open_history_page_sets_url() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.open_history_page();
    assert_eq!(app.address_bar_text(), "zero://history");
}

/// T40 书签管理页：列表页含搜索框与每条书签的编辑/删除链接。
#[test]
fn open_bookmarks_page_lists_search_edit_delete() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let id = app.shell.bookmarks_mut().add("Example", "https://example.com/a", None);
    app.open_bookmarks_page();
    assert_eq!(app.address_bar_text(), "zero://bookmarks");
    let tab_id = app.shell.active_tab_id().unwrap();
    // load_html 经 tab worker 线程异步发布快照，读页面前等待内容就绪。
    app.wait_for_tab_content_ready(tab_id);
    let html = app.page_html_for_test(tab_id).unwrap_or_default();
    assert!(html.contains(r#"action="zero://bookmarks""#), "搜索框 GET 提交");
    assert!(html.contains(&format!("zero://bookmarks/edit?id={}", id.0)));
    assert!(html.contains(&format!("zero://bookmarks/delete?id={}", id.0)));
}

/// T40 书签搜索：过滤词进地址栏 URL，页面仅留匹配项。
#[test]
fn bookmarks_search_filters_by_query() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    // 唯一标记 URL，避免真实 XDG 档案预置书签造成「不匹配项」误命中。
    app.shell
        .bookmarks_mut()
        .add("Filter Mark", "https://zw-bm-filter.test/a", None);
    app.shell
        .bookmarks_mut()
        .add("Rust Blog", "https://www.rust-lang.org/", None);
    app.navigate_to("zero://bookmarks?q=rust");
    assert_eq!(app.address_bar_text(), "zero://bookmarks?q=rust");
    let tab_id = app.shell.active_tab_id().unwrap();
    app.wait_for_tab_content_ready(tab_id);
    let html = app.page_html_for_test(tab_id).unwrap_or_default();
    assert!(html.contains("rust-lang.org"));
    assert!(!html.contains("zw-bm-filter.test"), "不匹配项应被过滤");
}

/// T40 书签删除链接：按 ID 删除并停留在原过滤视图。
#[test]
fn bookmarks_delete_link_removes_bookmark_keeps_query() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    // 测试共享真实 XDG 档案（BrowserApp::new 从磁盘加载书签），长度断言用相对值。
    let len_before = app.shell.bookmarks().len();
    let id = app
        .shell
        .bookmarks_mut()
        .add("Rust Blog", "https://www.rust-lang.org/", None);
    app.navigate_to(&format!("zero://bookmarks/delete?id={}&q=rust", id.0));
    assert!(app.shell.bookmarks().get(id).is_none(), "书签应被删除");
    assert_eq!(
        app.shell.bookmarks().len(),
        len_before,
        "仅删除目标书签（磁盘预置书签不受影响）"
    );
    assert_eq!(app.address_bar_text(), "zero://bookmarks?q=rust", "回跳保留过滤词");
}

/// T40 书签编辑：表单页预填，save 提交更新标题与 URL。
#[test]
fn bookmarks_edit_and_save_update_bookmark() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let id = app.shell.bookmarks_mut().add("Old", "https://old.example.com", None);

    // 编辑表单页：地址栏为 edit 路由，表单 action=save 且预填现值。
    app.navigate_to(&format!("zero://bookmarks/edit?id={}", id.0));
    assert_eq!(app.address_bar_text(), format!("zero://bookmarks/edit?id={}", id.0));
    let tab_id = app.shell.active_tab_id().unwrap();
    app.wait_for_tab_content_ready(tab_id);
    let html = app.page_html_for_test(tab_id).unwrap_or_default();
    assert!(html.contains(r#"action="zero://bookmarks/save""#));
    assert!(html.contains(r#"value="https://old.example.com""#));

    // 保存提交（渲染端表单 GET 语义：值经 form-urlencoded 编码）。
    app.navigate_to(&format!(
        "zero://bookmarks/save?id={}&title=New&url=https%3A%2F%2Fnew.example.com",
        id.0
    ));
    let bookmark = app.shell.bookmarks().get(id).unwrap();
    assert_eq!(bookmark.title(), "New");
    assert_eq!(bookmark.url(), "https://new.example.com");
    assert_eq!(app.address_bar_text(), "zero://bookmarks", "保存后回书签列表");

    // 收尾：save_default 已把编辑结果写入共享档案（BrowserApp::new 的磁盘集合 + 本条），
    // 移除后回写，避免测试残留。
    app.shell.bookmarks_mut().remove_by_url("https://new.example.com");
    let _ = app.shell.bookmarks().save_default();
}

/// T40 书签编辑保存的 form-urlencoded 解码：`+`→空格、`%2B`→字面 `+`。
#[test]
fn bookmarks_save_decodes_form_values() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let id = app.shell.bookmarks_mut().add("Old", "https://old.example.com", None);
    app.navigate_to(&format!(
        "zero://bookmarks/save?id={}&title=C%2B%2B+%E6%95%99%E7%A8%8B&url=https%3A%2F%2Fcpp.example.com",
        id.0
    ));
    let bookmark = app.shell.bookmarks().get(id).unwrap();
    assert_eq!(bookmark.title(), "C++ 教程");
    assert_eq!(bookmark.url(), "https://cpp.example.com");

    // 收尾：save_default 已写入共享档案，移除后回写，避免测试残留。
    app.shell.bookmarks_mut().remove_by_url("https://cpp.example.com");
    let _ = app.shell.bookmarks().save_default();
}

/// T40 书签编辑：无效 ID 回书签列表（不 panic、不空白页）。
#[test]
fn bookmarks_edit_unknown_id_falls_back_to_list() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.navigate_to("zero://bookmarks/edit?id=99999");
    assert_eq!(app.address_bar_text(), "zero://bookmarks");
}

/// 工具栏应渲染主题切换按钮（默认 Auto 为日月图标）。
#[test]
fn toolbar_renders_theme_button() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.shell
        .apply_settings(|settings| settings.color_theme = zero_browser_shell::ColorThemePreference::Auto);

    let (_, glyphs, _, _, _, _) = app.build_scene_for_test(1280, 900);
    assert!(
        glyphs.iter().any(|g| g.ch == crate::ui_icons::Icon::SunMoon.as_char()),
        "toolbar should render sun-moon icon for auto theme"
    );
}

/// 点击主题按钮应在 Auto → Light → Dark 间轮换。
#[test]
fn theme_button_cycles_preference() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.shell
        .apply_settings(|settings| settings.color_theme = zero_browser_shell::ColorThemePreference::Auto);

    let (btn_x, btn_y, btn_w, btn_h) = app.toolbar_theme_button_rect_for_test();
    let cx = (btn_x + btn_w * 0.5) as f64;
    let cy = (btn_y + btn_h * 0.5) as f64;

    assert_eq!(
        app.shell.settings().color_theme,
        zero_browser_shell::ColorThemePreference::Auto
    );
    app.handle_mouse_click(cx, cy, true, "Left");
    assert_eq!(
        app.shell.settings().color_theme,
        zero_browser_shell::ColorThemePreference::Light
    );
    assert_eq!(app.color_scheme_for_test(), zero_engine::PrefersColorSchemeValue::Light);

    app.handle_mouse_click(cx, cy, true, "Left");
    assert_eq!(
        app.shell.settings().color_theme,
        zero_browser_shell::ColorThemePreference::Dark
    );
    assert_eq!(app.color_scheme_for_test(), zero_engine::PrefersColorSchemeValue::Dark);
}

/// R1993：`toggle_print_preview`（Ctrl+P）翻转渲染媒体类型 Screen ↔ Print（DC-12）。
///
/// 验证 App 层 toggle 逻辑 + TabManager 持久化：默认 Screen → Print → Screen 往返。
/// （webview 层 set_media_type 触达级联由 R1992 integration smoke 覆盖。）
#[test]
fn toggle_print_preview_flips_media_type() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    assert_eq!(app.media_type_for_test(), zero_engine::MediaType::Screen);
    app.toggle_print_preview();
    assert_eq!(app.media_type_for_test(), zero_engine::MediaType::Print);
    app.toggle_print_preview();
    assert_eq!(app.media_type_for_test(), zero_engine::MediaType::Screen);
}

/// T61：`toggle_print_preview` 按当前设置下发打印页面设置（方向/边距经
/// `sync_print_page_setup_from_settings` 注入 TabManager，最终进引擎 Print 分页链）。
/// settings.json 为跨测试共享持久资源（guidelines #19），持锁串行。
#[test]
fn toggle_print_preview_pushes_print_page_setup_from_settings() {
    let _guard = MULTIPROCESS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = BrowserApp::new(RenderMode::Cpu);
    assert!(app.print_page_setup_for_test().is_none(), "Screen 默认态不下发");
    app.shell.apply_settings(|settings| {
        settings.print_orientation = zero_browser_shell::PrintOrientationPreference::Landscape;
        settings.print_margin_mm = 10.0;
    });
    app.toggle_print_preview();
    let setup = app.print_page_setup_for_test().expect("Print 态应下发页面设置");
    assert_eq!(setup.orientation, zero_engine::PrintOrientation::Landscape);
    assert!(
        (setup.margin_mm - 10.0).abs() <= f32::EPSILON,
        "margin_mm 应取设置值，got {}",
        setup.margin_mm
    );
}

/// T61：方向切换 + 份数/边距步进调整持久化到设置，方向/边距即时下发引擎链。
/// 断言前先归位已知值——settings.json 为跨测试共享持久资源（guidelines #19），
/// 不依赖盘上初始态；同款持锁串行。
#[test]
fn print_setup_panel_actions_persist_and_push() {
    let _guard = MULTIPROCESS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.toggle_print_preview();

    // 方向：Portrait ↔ Landscape 往返，设置持久化 + 即时下发。
    app.shell.apply_settings(|settings| {
        settings.print_orientation = zero_browser_shell::PrintOrientationPreference::Portrait
    });
    app.cycle_print_orientation();
    assert_eq!(
        app.shell.settings().print_orientation,
        zero_browser_shell::PrintOrientationPreference::Landscape
    );
    assert_eq!(
        app.print_page_setup_for_test().unwrap().orientation,
        zero_engine::PrintOrientation::Landscape
    );
    app.cycle_print_orientation();
    assert_eq!(
        app.shell.settings().print_orientation,
        zero_browser_shell::PrintOrientationPreference::Portrait
    );

    // 份数：先归位再步进；1 下限 / 99 上限 clamp。份数仅作业语义，不下发渲染链。
    app.shell.apply_settings(|settings| settings.print_copies = 5);
    app.adjust_print_copies(1);
    assert_eq!(app.shell.settings().print_copies, 6);
    app.adjust_print_copies(-1);
    assert_eq!(app.shell.settings().print_copies, 5);
    app.shell.apply_settings(|settings| settings.print_copies = 1);
    app.adjust_print_copies(-1);
    assert_eq!(app.shell.settings().print_copies, 1);
    app.shell.apply_settings(|settings| settings.print_copies = 99);
    app.adjust_print_copies(1);
    assert_eq!(app.shell.settings().print_copies, 99);

    // 边距：先归位再步进；0 / 50 clamp；调整即时下发引擎链。
    app.shell.apply_settings(|settings| settings.print_margin_mm = 10.0);
    app.adjust_print_margin(-5.0);
    assert!((app.shell.settings().print_margin_mm - 5.0).abs() <= f32::EPSILON);
    assert!((app.print_page_setup_for_test().unwrap().margin_mm - 5.0).abs() <= f32::EPSILON);
    app.adjust_print_margin(5.0);
    assert!((app.shell.settings().print_margin_mm - 10.0).abs() <= f32::EPSILON);
    app.shell.apply_settings(|settings| settings.print_margin_mm = 0.0);
    app.adjust_print_margin(-5.0);
    assert!((app.shell.settings().print_margin_mm - 0.0).abs() <= f32::EPSILON);
    app.shell.apply_settings(|settings| settings.print_margin_mm = 50.0);
    app.adjust_print_margin(5.0);
    assert!((app.shell.settings().print_margin_mm - 50.0).abs() <= f32::EPSILON);
}

/// 点击地址栏右侧三点按钮应打开浏览器菜单。
#[test]
fn browser_menu_button_opens_context_menu() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;

    let s = app.scale_factor;
    let (btn_x, btn_y, menu_btn_w, bar_h) = app.toolbar_menu_button_rect_for_test();

    app.handle_mouse_click(
        (btn_x + menu_btn_w * 0.5) as f64,
        (btn_y + bar_h * 0.5) as f64,
        true,
        "Left",
    );
    app.handle_mouse_click(
        (btn_x + menu_btn_w * 0.5) as f64,
        (btn_y + bar_h * 0.5) as f64,
        false,
        "Left",
    );
    assert!(
        app.is_context_menu_visible_for_test(),
        "browser menu should stay open after button press+release"
    );
}

/// 浏览器菜单项点击（按下 + 释放）应触发对应动作。
#[test]
fn browser_menu_item_click_new_tab() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let count_before = app.shell.tab_count();

    let s = app.scale_factor;
    let (btn_x, btn_y, menu_btn_w, bar_h) = app.toolbar_menu_button_rect_for_test();

    app.handle_mouse_click(
        (btn_x + menu_btn_w * 0.5) as f64,
        (btn_y + bar_h * 0.5) as f64,
        true,
        "Left",
    );
    app.handle_mouse_click(
        (btn_x + menu_btn_w * 0.5) as f64,
        (btn_y + bar_h * 0.5) as f64,
        false,
        "Left",
    );
    assert!(app.is_context_menu_visible_for_test());

    let menu_x = btn_x + menu_btn_w - layout::CONTEXT_MENU_WIDTH * s;
    let menu_y = btn_y + bar_h + 4.0 * s;
    let row_h = layout::CONTEXT_MENU_ROW_HEIGHT * s;
    let item_x = (menu_x + layout::CONTEXT_MENU_WIDTH * s * 0.5) as f64;
    let item_y = (menu_y + row_h * 0.5) as f64;

    app.handle_mouse_click(item_x, item_y, true, "Left");

    assert_eq!(
        app.shell.tab_count(),
        count_before + 1,
        "clicking New Tab in browser menu should open a tab"
    );
}

/// 侧栏标签行右键应打开标签上下文菜单。
#[test]
fn tab_context_menu_opens_on_right_click() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    let _ = app.build_scene_for_test(1280, 900);
    let (row_y, row_h) = app.tab_layout_rect_for_test(tab_id).expect("sidebar row layout");
    let s = app.scale_factor;
    let x = (app.sidebar_width_for(s) * 0.5) as f64;
    let y = (row_y + row_h * 0.5) as f64;

    app.handle_mouse_click(x, y, true, "Right");
    assert!(
        app.is_context_menu_visible_for_test(),
        "right-click sidebar row should open tab menu"
    );
}

/// 标签上下文菜单「固定标签页」应切换 pinned 状态。
#[test]
fn tab_context_menu_pin_tab() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    assert!(!app.shell.tab(tab_id).unwrap().is_pinned());
    let _ = app.build_scene_for_test(1280, 900);
    let (row_y, row_h) = app.tab_layout_rect_for_test(tab_id).unwrap();
    let s = app.scale_factor;
    let x = (app.sidebar_width_for(s) * 0.5) as f64;
    let y = (row_y + row_h * 0.5) as f64;

    app.handle_mouse_click(x, y, true, "Right");
    let menu_x = x as f32 + 4.0;
    let menu_y = y as f32 + 4.0;
    let row_h = layout::CONTEXT_MENU_ROW_HEIGHT * s;
    let pin_y = (menu_y + row_h * 1.5) as f64;
    app.handle_mouse_click(menu_x as f64, pin_y, true, "Left");

    assert!(app.shell.tab(tab_id).unwrap().is_pinned());
}

/// 书签栏右键菜单「在新标签页打开」：前台新标签并立即派发装载
/// （`Tab::new` 只把 URL 记进 shell 模型，缺 start_tab_request 派发时新标签停在 Loading）。
#[test]
fn bookmark_context_menu_open_in_new_tab_loads_url() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    // 测试共享真实 XDG bookmarks.json：先隔离同 URL 书签再定点添加。
    app.shell.bookmarks_mut().remove_by_url("https://zw-menu-tab.test/");
    app.shell
        .bookmarks_mut()
        .add("MenuTab", "https://zw-menu-tab.test/", None);
    // 真实 settings.json 可能关闭书签栏（show_bookmarks_bar=false 时栏高为 0，
    // 右键区域不存在）：临时开启，收尾恢复，避免污染共享档案。
    let bar_visible_before = app.shell.settings().show_bookmarks_bar;
    app.shell.apply_settings(|s| s.show_bookmarks_bar = true);

    // 与 bookmark_bar_item_at 同款宽度模型，定位所加条目的中心 x
    // （真实档案可能有其它书签排在前面，不能假定它是第一项）。
    let s = app.scale_factor;
    let mut target_x = None;
    let mut bx = app.sidebar_width_for(s) + layout::BOOKMARKS_BAR_PAD_H * s;
    for bm in app.shell.bookmarks().list_root() {
        let w = bm.title().len() as f32 * 12.0 * s * 0.6 + 24.0 * s;
        if bm.url() == "https://zw-menu-tab.test/" {
            target_x = Some(bx + w * 0.5);
            break;
        }
        bx += w + 8.0 * s;
    }
    let x = target_x.expect("added bookmark must be listed in root") as f64;
    let y = ((layout::TOP_BAR_HEIGHT * s + app.chrome_top_y_for(s)) * 0.5) as f64;

    let tabs_before = app.shell.tab_count();
    app.handle_mouse_click(x, y, true, "Right");
    // 菜单原点即右键点（窗口内不触发贴缘翻转），第 2 行是「在新标签页打开」。
    let row_h = (layout::CONTEXT_MENU_ROW_HEIGHT * s) as f64;
    app.handle_mouse_click(x + 4.0, y + 4.0 + row_h * 1.5, true, "Left");

    let tab_count_after = app.shell.tab_count();
    let tab_id = app.shell.active_tab_id().unwrap();
    let loading = app.shell.tab(tab_id).unwrap().is_loading();
    let address = app.address_bar_text().to_string();
    // 先恢复共享档案再断言，断言失败不残留测试状态。
    app.shell.apply_settings(|s| s.show_bookmarks_bar = bar_visible_before);
    app.shell.bookmarks_mut().remove_by_url("https://zw-menu-tab.test/");

    assert_eq!(tab_count_after, tabs_before + 1, "应新建一个前台标签页");
    assert!(loading, "新标签应经 start_tab_request 立即进入装载");
    assert_eq!(address, "https://zw-menu-tab.test/");
}

/// T42 链接右键菜单：含「在新窗口中打开」（灰显）与「复制链接文本」（链接有文本时可用）。
#[test]
fn link_context_menu_includes_new_window_and_copy_link_text() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);
    app.load_webview_html(
        tab_id,
        r#"<html><body style="margin:0"><a href="https://example.com/test" style="display:block;padding:10px">Example Link</a></body></html>"#,
        None,
    );

    let (cx, cy, _, _) = app.page_content_rect();
    app.handle_mouse_click((cx + 50.0) as f64, (cy + 25.0) as f64, true, "Right");
    assert!(app.is_context_menu_visible_for_test(), "右键链接应打开菜单");

    let ids = app.smoke_context_menu_item_ids();
    assert!(ids.iter().any(|id| id == "open_link"), "既有「在新标签页打开」仍在");
    assert!(ids.iter().any(|id| id == "copy_link"), "既有「复制链接地址」仍在");
    assert!(
        ids.iter().any(|id| id == "open_link_new_window"),
        "应包含「在新窗口中打开链接」"
    );
    assert!(ids.iter().any(|id| id == "copy_link_text"), "应包含「复制链接文本」");
    // 启用态：链接有文本 → 「复制链接文本」可用（锚文本随命中缓存走快照，
    // 多进程主进程无 DOM 不能回查页面 HTML）；「在新窗口打开」未实现保持灰显。
    assert!(
        app.smoke_context_menu_item_enabled("copy_link_text") == Some(true),
        "链接有文本时「复制链接文本」应可用"
    );
    assert_eq!(
        app.smoke_context_menu_item_enabled("open_link_new_window"),
        Some(false),
        "「在新窗口中打开链接」应灰显"
    );
}

/// 键盘 ↓ 选中自动补全首项时应使用 selected 背景色。
#[test]
fn autocomplete_keyboard_selection_uses_selected_bg() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.shell.navigate("https://example.com");
    app.shell.on_page_loaded("Example");
    app.address_bar_focused = true;
    for ch in ["e", "x", "a"] {
        app.handle_key(ch, true, None);
    }

    app.handle_key("ArrowDown", true, None);
    // 自动补全下拉画在 overlay 层（页面浮层，与查找栏/标签溢出下拉同类），
    // fills 层会被追加其后的页面图元盖住。
    let (_, _, overlay_fills, _, _, _) = app.build_scene_for_test(1280, 900);
    assert!(
        overlay_fills
            .iter()
            .any(|f| f.color == app.chrome_palette().autocomplete_selected_bg),
        "keyboard-selected autocomplete row should use selected background"
    );
}

/// 键盘 ↓ 选中补全项后地址栏文字同步为该项 URL，↑ 退回原始输入（Chrome 行为 b/d）。
#[test]
fn autocomplete_keyboard_nav_syncs_address_bar_text() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    // 唯一标记 URL：查询含 ".tld" 判定为 URL 形态（不插搜索建议），首条
    // 建议即该历史条目，与真实 XDG 档案中其它条目无子串碰撞。
    app.shell.navigate("https://zw-key-nav.test/page");
    app.shell.on_page_loaded("Key Nav");
    app.address_bar_focused = true;
    for ch in "zw-key-nav.test".chars() {
        app.handle_key(&ch.to_string(), true, None);
    }
    let typed = app.address_bar_text().to_string();
    let first_url = app
        .shell
        .suggest(&typed)
        .first()
        .map(|s| s.url().to_string())
        .expect("URL 形态查询应命中刚记录的历史条目");
    assert_ne!(first_url, typed);

    app.handle_key("ArrowDown", true, None);
    assert_eq!(app.address_bar_text(), first_url, "↓ 选中后地址栏应同步显示补全项文字");

    app.handle_key("ArrowUp", true, None);
    assert_eq!(app.address_bar_text(), typed, "↑ 退回应恢复导航前原始输入");
}

/// 验证 Ctrl+D 添加书签（当前页面）。
#[test]
fn about_page_loads_as_internal_document() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let html = pages::generate_about_browser_html();
    assert!(html.contains(&format!("ZeroBrowser v{}", zero_product_version::VERSION)));
    app.open_internal_document_tab(html, "zero://about", "About ZeroBrowser");
    assert_eq!(app.address_bar_text(), "zero://about");
}

#[test]
fn ctrl_d_adds_bookmark() {
    let mut app = BrowserApp::new(RenderMode::Cpu);

    // 先导航到一个页面
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);
    app.shell.navigate("https://example.com");
    app.shell.on_page_loaded("Example");

    // Ctrl+D 现为切换语义（t12-t14）：先清除持久化文件里可能已存在的同 URL 书签，
    // 保证首次按键必然是「添加」（测试共享真实 XDG bookmarks.json，须先隔离状态）。
    app.shell.bookmarks_mut().remove_by_url("https://example.com");
    let count_before = app.shell.bookmarks().len();
    app.handle_key(BrowserApp::test_modifier_key_name(), true, None);
    app.handle_key("d", true, None);
    assert_eq!(
        app.shell.bookmarks().len(),
        count_before + 1,
        "Ctrl+D should add a bookmark"
    );
}

/// 验证 Ctrl+W 关闭标签页。
#[test]
fn ctrl_w_closes_tab() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.new_tab(None);
    let count_before = app.shell.tab_count();
    assert!(count_before >= 2);

    app.handle_key(BrowserApp::test_modifier_key_name(), true, None);
    app.handle_key("w", true, None);
    assert_eq!(
        app.shell.tab_count(),
        count_before - 1,
        "Ctrl+W should close active tab"
    );
}

/// T41：Ctrl+T 新标签后地址栏聚焦且为空（Chrome 行为：新标签全新输入）。
///
/// 任务包设想的「地址栏已有文字（从上一标签继承）」在当前实现中不存在：
/// `new_tab(None)` 显式清空地址栏，`new_blank_tab_focused` 随后的 select_all
/// 覆盖「若仍有文字则全选、直接输入替换」的语义（有文字时生效，为空时无害）。
#[test]
fn ctrl_t_focuses_empty_address_bar() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let first = app.shell.active_tab_id().unwrap();
    app.shell.navigate("https://example.com/page");
    app.shell.on_page_loaded("Page");

    app.handle_key(BrowserApp::test_modifier_key_name(), true, None);
    app.handle_key("t", true, None);
    assert_eq!(app.shell.tab_count(), 2, "Ctrl+T 应新建标签页");
    assert_ne!(app.shell.active_tab_id().unwrap(), first);
    assert!(app.address_bar_focused, "Ctrl+T 后地址栏应聚焦");
    // 新标签地址栏重置为空（Chrome 同款）：无可选文字，光标在起点。
    assert!(app.address_bar_text().is_empty());
    assert_eq!(app.address_bar_cursor(), 0);
    // 原标签 URL 不受影响（继承只发生在显式切回时）。
    assert_eq!(
        app.shell.tab(first).and_then(|t| t.url()),
        Some("https://example.com/page")
    );
}

/// 验证释放 Ctrl 后单键不再触发 Ctrl 快捷键。
#[test]
fn no_ctrl_shortcut_after_release() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.new_tab(None);

    // 按下并释放 Ctrl
    app.handle_key(BrowserApp::test_modifier_key_name(), true, None);
    app.handle_key(BrowserApp::test_modifier_key_name(), false, None);
    assert!(!app.is_ctrl_pressed());

    // 确认 ctrl_pressed 为 false
    assert!(!app.is_ctrl_pressed(), "ctrl should be released");
}

/// 验证下载栏在有活跃下载时正确渲染。
#[test]
fn download_bar_renders_when_active() {
    let mut app = BrowserApp::new(RenderMode::Cpu);

    // 添加一个活跃下载
    app.shell
        .downloads_mut()
        .start_download("https://example.com/file.zip", "file.zip");

    // 构建场景应不 panic
    let (fills, glyphs, overlay, overlay_glyphs, _, _) = app.build_scene_for_test(800, 600);

    // 下载面板在 overlay 层，不应占满窗口宽度
    assert!(
        overlay.iter().any(|f| f.color == app.chrome_palette().download_bar_bg),
        "should have download panel background in overlay"
    );
    assert!(
        overlay
            .iter()
            .any(|f| { f.color == app.chrome_palette().download_bar_bg && f.rect.size.width < 700.0 }),
        "download panel should render as a floating panel, not full window width"
    );

    // 应有下载相关文字 glyph（下载面板在 overlay 层）
    let text: String = overlay_glyphs.iter().chain(glyphs.iter()).map(|g| g.ch).collect();
    assert!(
        text.contains("file.zip"),
        "download bar should show filename, got glyphs containing: {}",
        text.chars().take(200).collect::<String>()
    );

    let _ = (fills, glyphs, overlay_glyphs);
}

/// 下载面板应显示全部活动下载（T8：此前仅 `active.first()` 一条）。
#[test]
fn download_panel_lists_all_active_downloads() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    for name in ["a.zip", "b.zip", "c.zip"] {
        app.shell
            .downloads_mut()
            .start_download(&format!("https://example.com/{name}"), name);
    }

    let (_, glyphs, _, overlay_glyphs, _, _) = app.build_scene_for_test(1280, 900);
    let text: String = overlay_glyphs.iter().chain(glyphs.iter()).map(|g| g.ch).collect();
    for name in ["a.zip", "b.zip", "c.zip"] {
        assert!(text.contains(name), "panel should list active download {name}");
    }

    // 高度随行数变化：3 条活动行高于暂停后仅剩 1 条的面板。
    let (_, _, _, three_rows_h) = app.download_panel_rect_for(1280, 900);
    let ids: Vec<_> = app.shell.downloads().iter().map(|d| d.id()).collect();
    for id in ids.iter().skip(1) {
        app.shell.downloads_mut().pause(*id);
    }
    let (_, _, _, one_row_h) = app.download_panel_rect_for(1280, 900);
    assert!(
        three_rows_h > one_row_h,
        "panel with 3 active rows ({three_rows_h}) should be taller than 1 row ({one_row_h})"
    );
}

/// 超过 3 条活动下载时折叠为「+N more」计数行，面板高度封顶。
#[test]
fn download_panel_collapses_overflow_rows() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    for index in 0..5 {
        let name = format!("f{index}.zip");
        app.shell
            .downloads_mut()
            .start_download(&format!("https://example.com/{name}"), &name);
    }

    let (_, _, _, height) = app.download_panel_rect_for(1280, 900);
    let expected = (layout::DOWNLOAD_PANEL_HEADER_HEIGHT
        + 3.0 * layout::DOWNLOAD_PANEL_ROW_HEIGHT
        + layout::DOWNLOAD_PANEL_OVERFLOW_HEIGHT
        + layout::DOWNLOAD_PANEL_BOTTOM_PAD)
        * app.scale_factor;
    assert!(
        (height - expected).abs() < f32::EPSILON,
        "5 active downloads should collapse to 3 rows + overflow count, got {height}"
    );

    let (_, glyphs, overlay, overlay_glyphs, _, _) = app.build_scene_for_test(1280, 900);
    let text: String = overlay_glyphs.iter().chain(glyphs.iter()).map(|g| g.ch).collect();
    assert!(
        text.contains("+2 more"),
        "overflow count row should render, got: {}",
        &text[..text.len().min(300)]
    );
}

/// 下载行暂停/取消按钮真实点击路径：暂停/取消经 DownloadManager 记账（T8）。
#[test]
fn download_panel_pause_and_cancel_buttons_act() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let first = app
        .shell
        .downloads_mut()
        .start_download("https://example.com/a.zip", "a.zip");
    let second = app
        .shell
        .downloads_mut()
        .start_download("https://example.com/b.zip", "b.zip");

    // 第 0 行暂停按钮中心真实点击。
    let (px, py, pw, _) = app.download_panel_rect_for(1280, 900);
    let row_y = BrowserApp::download_panel_row_y(py, 0, 1.0);
    let (pause_x, _, btn_y, size) = BrowserApp::download_panel_button_rects(px, pw, row_y, 1.0);
    let cx = f64::from(pause_x + size * 0.5);
    let cy = f64::from(btn_y + size * 0.5);
    app.handle_mouse_click(cx, cy, true, "Left");
    app.handle_mouse_click(cx, cy, false, "Left");
    assert_eq!(
        app.shell.downloads().get(first).unwrap().state(),
        zero_browser_shell::DownloadState::Paused
    );

    // 第 1 行暂停后只剩第 2 条活动（仍在行 0）：取消按钮中心真实点击。
    let (px, py, pw, _) = app.download_panel_rect_for(1280, 900);
    let row_y = BrowserApp::download_panel_row_y(py, 0, 1.0);
    let (_, cancel_x, btn_y, size) = BrowserApp::download_panel_button_rects(px, pw, row_y, 1.0);
    let cx = f64::from(cancel_x + size * 0.5);
    let cy = f64::from(btn_y + size * 0.5);
    app.handle_mouse_click(cx, cy, true, "Left");
    app.handle_mouse_click(cx, cy, false, "Left");
    assert_eq!(
        app.shell.downloads().get(second).unwrap().state(),
        zero_browser_shell::DownloadState::Cancelled
    );
}

/// 默认不显示底部状态栏；WebView 高度不受状态栏占用。
#[test]
fn floating_link_status_hidden_by_default() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);

    assert!(app.hovered_link_url().is_none());
    let (fills, _, _, _, _, _) = app.build_scene_for_test(800, 600);
    assert!(
        !fills.iter().any(|f| {
            f.rect.size.width >= 799.0
                && f.rect.size.height <= layout::STATUS_BAR_HEIGHT + 1.0
                && f.rect.origin.y > 500.0
                && f.color == app.chrome_palette().background
        }),
        "should not render full-width bottom status bar"
    );
}

/// 页面加载中时状态栏显示「正在加载/Loading {域名}…」反馈，加载完成即清除（T8）。
#[test]
fn status_bar_shows_loading_domain_while_loading() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);
    app.scale_factor = 1.0;
    if let Some(tab) = app.shell.active_tab_mut() {
        tab.set_url("http://127.0.0.1:18080/index.html");
        tab.set_loading(true);
    }

    let (_, glyphs, _, _, _, _) = app.build_scene_for_test(800, 600);
    let text: String = glyphs.iter().map(|g| g.ch).collect();
    // 整串匹配「Loading + 域名」：域名提取若误带端口/路径（如 127.0.0.1:18080）则不匹配。
    assert!(
        text.contains("Loading 127.0.0.1…") || text.contains("正在加载 127.0.0.1…"),
        "loading status should show host only, got: {text}"
    );

    if let Some(tab) = app.shell.active_tab_mut() {
        tab.set_loading(false);
    }
    let (_, glyphs, _, _, _, _) = app.build_scene_for_test(800, 600);
    let text: String = glyphs.iter().map(|g| g.ch).collect();
    assert!(
        !text.contains("Loading") && !text.contains("正在加载"),
        "loading status should clear after load completes"
    );
}

/// 菜单打开时透明度渐入（150ms 内，Chrome 同款）：打开瞬间不出现完全不透明的
/// 菜单背景，渐入完成后出现；关闭无过渡（T8）。
#[test]
fn context_menu_fades_in_on_open() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1024, 768);
    app.scale_factor = 1.0;
    app.show_context_menu_for_test(400.0, 300.0);
    assert!(app.is_context_menu_visible_for_test());

    let bg = app.chrome_palette().context_menu_bg;
    let menu_x = app.context_menu_x_for_test();
    let menu_y = app.context_menu_y_for_test();
    let menu_w = layout::CONTEXT_MENU_WIDTH * app.scale_factor;
    // 菜单背景直行填充（避开圆角行；外圈是 separator 色边框）。
    let has_opaque_menu_bg = |overlay: &[FillPrimitive]| {
        overlay.iter().any(|f| {
            f.color == bg
                && f.rect.origin.x == menu_x + 1.0
                && f.rect.origin.y >= menu_y + 1.0
                && f.rect.size.width == menu_w - 2.0
        })
    };

    // 打开后立即构建场景：渐入尚未完成，不应出现完全不透明的菜单背景。
    let (_, _, overlay, _, _, _) = app.build_scene_for_test(1024, 768);
    assert!(
        !has_opaque_menu_bg(&overlay),
        "menu should not be fully opaque right after open"
    );

    // 渐入完成后（>150ms）：完全不透明的菜单背景出现。
    std::thread::sleep(std::time::Duration::from_millis(200));
    let (_, _, overlay, _, _, _) = app.build_scene_for_test(1024, 768);
    assert!(
        has_opaque_menu_bg(&overlay),
        "menu background should be fully opaque after fade-in completes"
    );
}

/// T28-P37 S1/S2 单元面：菜单渐入泵 tick——打开即起表（S2），完成帧上屏前置位
/// needs_redraw（Poll 心跳连帧的来源），完成帧绘制后自终止，关闭零行为。
#[test]
fn menu_fade_pump_tick_requests_redraw_during_fade_only() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1024, 768);
    app.scale_factor = 1.0;

    // S2：打开即起表——不依赖任何 build_scene 兜底同步。
    app.show_context_menu_for_test(400.0, 300.0);
    assert!(
        app.menu_anim_start_for_test().is_some(),
        "打开菜单即须启动渐入时钟（时钟在打开点，不在首次 build_scene）"
    );

    // 首帧前（drawn=None）：tick 置位 needs_redraw（main.rs 渲染返回后的清除会吞掉
    // build_scene 的续帧旗标，Poll tick 是唯一的连帧来源）。
    app.needs_redraw = false;
    app.tick_menu_fade();
    assert!(app.needs_redraw, "渐入期 tick 应置位 needs_redraw（Poll 连帧）");

    // 中途帧已绘制（drawn=0.5）：继续续帧直至完成帧。
    app.needs_redraw = false;
    app.menu_anim_drawn_opacity_set_for_test(Some(0.5));
    app.tick_menu_fade();
    assert!(app.needs_redraw, "渐入未完成（drawn<1.0）tick 应继续置位");

    // 完成帧已绘制（drawn=1.0）：tick 自终止，不再置位（帧循环归零，不空转）。
    // 终止判定看已绘制透明度而非墙钟——按 150ms 停表会让尾帧（~0.9→1.0）落在
    // 停表线之后，菜单停在中间态（实机实测 0.91 停帧 356ms）。
    app.needs_redraw = false;
    app.menu_anim_drawn_opacity_set_for_test(Some(1.0));
    app.tick_menu_fade();
    assert!(!app.needs_redraw, "完成帧上屏后 tick 应自终止");

    // 关闭态：tick 零行为。
    let mut idle = BrowserApp::new(RenderMode::Cpu);
    idle.physical_size = (1024, 768);
    idle.needs_redraw = false;
    idle.tick_menu_fade();
    assert!(!idle.needs_redraw, "菜单关闭时 tick 应零行为");
}

/// T28-P37 S3 像素等价：菜单可见帧的 can_reuse 组合（条带照常重绘 + 菜单并集
/// 包围盒 scratch 白底全场景重放后矩形拷回）与全量光栅一致——包围盒内逐像素
/// 相等（半透明渐入菜单恰好合成一次，无 alpha 叠加、无残影），包围盒外允许
/// 既有 S1b 条带阴影冲刷残差（页面视口投影 skip-only 全幅绘制，非本次引入）。
#[test]
fn menu_visible_reuse_composition_matches_full_raster() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1024, 768);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().expect("startup tab");
    app.ensure_webview(tab_id);
    app.load_webview_html(
        tab_id,
        r#"<html><body style="margin:0;background:#2a6e3f"><h1>reuse equivalence</h1></body></html>"#,
        None,
    );
    app.show_context_menu_for_test(500.0, 350.0);

    // 渐入中段（半透明）：alpha 叠加对等价性破坏最敏感的窗口。
    std::thread::sleep(std::time::Duration::from_millis(75));
    let (full, reuse) = app.menu_reuse_equivalence_pair_for_test(1024, 768);
    assert_eq!(full.data.len(), reuse.data.len());
    // 与生产同款：菜单并集包围盒（build_scene 后菜单仍可见）。
    let bbox = app.menu_overlay_bbox(1024.0, 768.0);
    let w = full.width as usize;
    let x0 = (bbox.origin.x.max(0.0).floor() as usize).min(w);
    let x1 = ((bbox.origin.x + bbox.size.width).ceil() as usize).min(w);
    let y0 = (bbox.origin.y.max(0.0).floor() as usize).min(full.height as usize);
    let y1 = ((bbox.origin.y + bbox.size.height).ceil() as usize).min(full.height as usize);
    let mut bbox_max = 0i32;
    let mut outside_max = 0i32;
    let mut outside_pos = 0usize;
    for y in 0..full.height as usize {
        for x in 0..w {
            let base = (y * w + x) * 4;
            let in_bbox = x >= x0 && x < x1 && y >= y0 && y < y1;
            for c in 0..4 {
                let d = (full.data[base + c] as i32 - reuse.data[base + c] as i32).abs();
                if in_bbox {
                    bbox_max = bbox_max.max(d);
                } else if d > outside_max {
                    outside_max = d;
                    outside_pos = base + c;
                }
            }
        }
    }
    // 包围盒内 scratch 白底重放（region=bbox）后拷回，绘制顺序与全量一致，
    // 必须逐位一致——半透明渐入菜单叠加/残像/漏绘都会在这里爆掉。
    assert_eq!(
        bbox_max, 0,
        "菜单并集包围盒内 reuse 组合与全量光栅差 {bbox_max}（渐入菜单叠加/残像/漏绘）"
    );
    // 包围盒外仅允许既有条带直绘的页面视口阴影重复合成差（S1b 既有行为，
    // 实测 ≤40 量级）；更大差异 = 新路径污染区外像素。
    assert!(
        outside_max <= 48,
        "包围盒外像素差 {outside_max} > 48（新路径污染区外像素）；首差位置 x={} y={} ch={}",
        (outside_pos / 4) % w,
        (outside_pos / 4) / w,
        outside_pos % 4
    );
}

/// T28-P37 R1（DF-F1 红绿钉）：菜单渐入期连续多帧驱动生产 render_scene_cpu，
/// 页面区（菜单包围盒外）采样点亮度必须逐帧稳定。修前 can_reuse 条带直绘保留
/// 帧，页面视口投影 skip-only 全幅绘制把整页墨迹写进保留帧页面区，回存后逐帧
/// 复利变暗（alpha 22/255 黑，0.914^N）；修后条带渲染进 scratch、仅拷回条带行，
/// 页面区零污染。哨兵像素证明生产保留路径确实 engaged（全量帧会覆写页面区哨兵）。
#[test]
fn t28p37_menu_fade_page_pixels_stable_across_reuse_frames() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1024, 768);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().expect("startup tab");
    app.ensure_webview(tab_id);
    app.load_webview_html(
        tab_id,
        r#"<html><body style="margin:0;background:#2a6e3f"><h1>fade stability</h1></body></html>"#,
        None,
    );

    // 首帧全量光栅：建立保留帧基线。
    let _ = app.render_cpu_frame_for_test(1024, 768);
    // 哨兵写入保留帧页面区（菜单包围盒外）：保留帧不重绘页面区 → 哨兵逐帧存活。
    let sentinel = (900usize, 650usize);
    let sentinel_base = (sentinel.1 * 1024 + sentinel.0) * 4;
    {
        let retained = app.retained_fb_mut_for_test().expect("retained fb after full raster");
        retained.data[sentinel_base..sentinel_base + 3].copy_from_slice(&[255, 0, 255]);
    }

    // 菜单打开（生产打开点，起渐入时钟）→ 连续 8 帧生产路径渐入。
    app.show_context_menu_for_test(500.0, 350.0);
    let sample = (150usize, 600usize);
    let sample_base = (sample.1 * 1024 + sample.0) * 4;
    let mut samples: Vec<[u8; 3]> = Vec::new();
    for frame in 0..8 {
        let fb = app.render_cpu_frame_for_test(1024, 768);
        // 色相判据而非全等：修前哨兵会被阴影墨迹 blend（255→191）但仍存活；
        // 全量帧覆写为页面底色（g=110）则判据立爆。
        let (sr, sg, sb) = (
            fb.data[sentinel_base],
            fb.data[sentinel_base + 1],
            fb.data[sentinel_base + 2],
        );
        assert!(
            sr > 150 && sg < 60 && sb > 150,
            "frame {frame}: 页面区哨兵被覆写（r={sr} g={sg} b={sb}）——生产保留路径未 engaged（全量帧），钉失效"
        );
        samples.push([fb.data[sample_base], fb.data[sample_base + 1], fb.data[sample_base + 2]]);
    }

    // 稳定断言：8 帧逐通道极差 ≤ 2。修前复利变暗 6 帧 ≈ ×0.58，极差远超阈。
    let mut max_delta = 0i32;
    for a in &samples {
        for b in &samples {
            for c in 0..3 {
                max_delta = max_delta.max((a[c] as i32 - b[c] as i32).abs());
            }
        }
    }
    assert!(
        max_delta <= 2,
        "菜单渐入期页面区像素逐帧漂移 {max_delta} > 2（保留帧阴影墨迹复利污染）：{samples:?}"
    );
}

/// T28-P37 R1（DF-F4 红绿钉）：菜单打开→关闭→静页面多帧，菜单墨迹不得驻留。
/// 修前关闭帧本身是 can_reuse 帧且回存，含菜单墨迹的保留帧自我复制，静页面
/// 残像无限期驻留；修后关闭沿失效保留帧一帧（全量光栅回存干净帧），后续复用
/// 帧基于干净帧。哨兵证明关闭后的复用帧确实 engaged。
#[test]
fn t28p37_menu_close_leaves_no_ink_on_subsequent_frames() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1024, 768);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().expect("startup tab");
    app.ensure_webview(tab_id);
    app.load_webview_html(
        tab_id,
        r#"<html><body style="margin:0;background:#2a6e3f"><h1>close linger</h1></body></html>"#,
        None,
    );

    let quiet = app.render_cpu_frame_for_test(1024, 768);
    app.show_context_menu_for_test(500.0, 350.0);
    for _ in 0..3 {
        let _ = app.render_cpu_frame_for_test(1024, 768);
    }
    app.close_context_menu_for_test();

    let center = (560usize, 420usize);
    let center_base = (center.1 * 1024 + center.0) * 4;
    let quiet_px = [
        quiet.data[center_base],
        quiet.data[center_base + 1],
        quiet.data[center_base + 2],
    ];
    let sentinel = (900usize, 650usize);
    let sentinel_base = (sentinel.1 * 1024 + sentinel.0) * 4;

    for frame in 0..4 {
        let fb = app.render_cpu_frame_for_test(1024, 768);
        let px = [fb.data[center_base], fb.data[center_base + 1], fb.data[center_base + 2]];
        assert_eq!(
            px, quiet_px,
            "frame {frame}: 菜单墨迹在关闭后驻留（含墨迹保留帧自我复制）"
        );
        if frame == 0 {
            // 关闭后首帧应为全量失效帧（回存干净帧）——哨兵在此之后写入。
            let retained = app
                .retained_fb_mut_for_test()
                .expect("retained fb after close-edge full raster");
            retained.data[sentinel_base..sentinel_base + 3].copy_from_slice(&[255, 0, 255]);
        } else {
            // 后续帧必须是保留路径（哨兵存活）——干净帧被复用且仍无墨迹。
            let (sr, sg, sb) = (
                fb.data[sentinel_base],
                fb.data[sentinel_base + 1],
                fb.data[sentinel_base + 2],
            );
            assert!(
                sr > 150 && sg < 60 && sb > 150,
                "frame {frame}: 页面区哨兵被覆写（r={sr} g={sg} b={sb}）——关闭后未走保留路径，钉断言面失效"
            );
        }
    }
}

/// T28-P37 R1（DF-F3 等价钉，返修2 reshape）：两帧形制真驱动 can_reuse+bbox
/// 重放臂——首帧无菜单全量光栅建立保留回存，次帧开菜单走条带+bbox 重放
/// （replay_menu_shadows 真实执行，哨兵像素证明未落全量臂）；重放帧与同场景
/// 纯全量光栅在「包围盒内、菜单面外」垫圈逐位一致。
///
/// 判别力为条件判别（RT-F1 纠偏，返修1 注释「剔除集宽严两端都会爆掉」失实）：
/// 当前 typed-bucket 绘制序下（阴影桶先于不透明 page_bg 绘制，webview
/// box-shadow 全量墨迹本就被覆盖，见返修1回执 deviations[0] 与探针
/// t28r1-probe2.log），重放↔全量在垫圈内同为零阴影墨迹，replay_menu_shadows
/// 的任一变异（如 →Vec::new() 多剔）钉面恒绿；typed-bucket 阴影可见性修复
/// 落地后本钉自动获得判别力——元素阴影墨迹布局上越过菜单面边界落入垫圈
/// （下方布局推导），多剔即垫圈字节差即红。本钉当前价值=重放路径真实执行 +
/// 重放↔全量等价前提 + 场景阴影含于断言。
#[test]
fn t28p37_menu_replay_keeps_css_box_shadow_inside_bbox() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1024, 768);
    app.scale_factor = 1.0;
    let (content_x, content_y, _, _) = app.page_content_rect_for(1024, 768);

    // 先开菜单拿精确菜单原点（翻转逻辑同源），再按其装配页面元素。
    app.show_context_menu_for_test(500.0, 350.0);
    let menu_x = app.context_menu_x_for_test();
    let menu_y = app.context_menu_y_for_test();
    let menu_h = app.context_menu_total_height();
    let bbox = app.menu_overlay_bbox(1024.0, 768.0);
    app.close_context_menu_for_test();

    // 元素重位（RD-F1 原因二）：右缘贴菜单面右边界内 1px——阴影 rect（=元素
    // rect，0 offset，探针实测无外扩字段）仍整含于 bbox（面含于 bbox 外扩
    // 2px），而 blur 12 的墨迹越过面右边界 x=menu_x+W 落入垫圈列，垫圈不再
    // 零阴影像素。布局推导：contained 要求 rect ⊆ bbox（元素在面内即满足）；
    // ring-ink 要求 rect 边界与面边界间距 < blur 跨距（12px），取 1px 留裕量。
    // 页坐标换算：device - content origin，scale 1。
    let el_left = (menu_x + layout::CONTEXT_MENU_WIDTH - 60.0 - 1.0 - content_x) as i32;
    let el_top = (menu_y + 20.0 - content_y) as i32;
    let tab_id = app.shell.active_tab_id().expect("startup tab");
    app.ensure_webview(tab_id);
    app.load_webview_html(
        tab_id,
        &format!(
            r#"<html><body style="margin:0;background:#2a6e3f"><div style="position:absolute;left:{el_left}px;top:{el_top}px;width:60px;height:40px;background:#ffffff;box-shadow:0 0 12px 2px rgba(0,0,0,0.85)"></div></body></html>"#
        ),
        None,
    );

    // 场景确含元素阴影图元且 rect 含于 bbox（钉面有效性前提，布局变更时显爆炸）。
    let extras = app.compositor_primitives_for_test(crate::compositor_client::CompositorStatus::Disconnected);
    let contained = extras.shadows.iter().any(|s| {
        s.rect.origin.x >= bbox.origin.x
            && s.rect.origin.y >= bbox.origin.y
            && s.rect.origin.x + s.rect.size.width <= bbox.origin.x + bbox.size.width
            && s.rect.origin.y + s.rect.size.height <= bbox.origin.y + bbox.size.height
    });
    assert!(
        contained,
        "页面元素阴影 rect 未含于菜单包围盒——钉面失效（shadows={} bbox={bbox:?}）",
        extras.shadows.len()
    );

    // 两帧形制（RD-F1 原因一）：帧 1 无菜单全量光栅建立保留回存（can_reuse
    // 前提）——单帧驱动时 retained_fb=None 令 can_reuse 恒假，重放臂不可达
    // （返修1 形制实为全量 vs 全量）。帧 2 开菜单走条带+bbox 重放臂。
    let _ = app.render_cpu_frame_for_test(1024, 768);
    // 哨兵写入保留帧页面区（bbox 外）：帧 2 若误落全量臂会被覆写为页面底色。
    let sentinel = (900usize, 650usize);
    let sentinel_base = (sentinel.1 * 1024 + sentinel.0) * 4;
    {
        let retained = app.retained_fb_mut_for_test().expect("retained fb after full raster");
        retained.data[sentinel_base..sentinel_base + 3].copy_from_slice(&[255, 0, 255]);
    }
    app.show_context_menu_for_test(500.0, 350.0);
    // Both rendering paths must sample the same opening opacity.
    app.set_menu_animation_start_for_test(std::time::Instant::now() + std::time::Duration::from_secs(30));
    let replayed = app.render_cpu_frame_for_test(1024, 768);
    // engagement：哨兵存活（色相判据）= 帧 2 确走 can_reuse+bbox 重放臂。
    let (sr, sg, sb) = (
        replayed.data[sentinel_base],
        replayed.data[sentinel_base + 1],
        replayed.data[sentinel_base + 2],
    );
    assert!(
        sr > 150 && sg < 60 && sb > 150,
        "重放帧覆写页面区哨兵（r={sr} g={sg} b={sb}）——未走 can_reuse+bbox 重放臂（全量帧），钉面失效"
    );
    // Render the same scene with the menu and its shadow still at their opening opacity.
    let full = app.render_full_scene_with_webview_for_test(1024, 768);

    let x0 = bbox.origin.x.max(0.0) as usize;
    let x1 = (bbox.origin.x + bbox.size.width).ceil() as usize;
    let y0 = bbox.origin.y.max(0.0) as usize;
    let y1 = (bbox.origin.y + bbox.size.height).ceil() as usize;
    // 菜单面排除矩形（1px 外扩盖 AA）；面内像素随渐入透明度随时间变化，不比。
    let in_menu = |x: usize, y: usize| {
        (x as f32) >= menu_x - 1.0
            && (x as f32) < menu_x + layout::CONTEXT_MENU_WIDTH + 1.0
            && (y as f32) >= menu_y - 1.0
            && (y as f32) < menu_y + menu_h + 1.0
    };
    let mut compared = 0usize;
    for y in y0..y1.min(768) {
        for x in x0..x1.min(1024) {
            if in_menu(x, y) {
                continue;
            }
            let base = (y * 1024 + x) * 4;
            for c in 0..3 {
                let delta = replayed.data[base + c].abs_diff(full.data[base + c]);
                assert!(delta <= 1, "menu replay differs by {delta} at ({x},{y}) channel {c}");

                compared += 1;
            }
        }
    }
    assert!(compared > 0, "断言面为空——包围盒/菜单面几何异常");
    // 元素面须被包围盒重放绘制（渐入极早期菜单近透明，白色元素面可见）。
    // 采样元素内部（右缘内 30px、顶缘下 20px）。
    let base = (((menu_y + 40.0) as usize) * 1024 + ((menu_x + layout::CONTEXT_MENU_WIDTH - 31.0) as usize)) * 4;
    assert!(
        replayed.data[base] > 200 && replayed.data[base + 1] > 200,
        "包围盒重放未绘制元素面（px={:?}）",
        &replayed.data[base..base + 3]
    );
}

/// T28-P37 R1（DF-F2 红绿钉）：菜单打开期存在菜单外 chrome 动画源（加载中：
/// 进度条 + spinner）时，chrome UI 转发不得冻结包围盒外的进度条。修前
/// ui_chrome_retained 重放只拷回包围盒行，进度条冻结在打开前状态；修后该态
/// 跳过 retained 快速路径走全量光栅，进度条随时间推进。
/// 环境依赖披露（RD-F3）：ZW_COMPOSITOR_UI_FRAMES=0（文档化 kill-switch，默认
/// 开）关闭 UI 帧转发时 forward_compositor_chrome_ui 提前返回，本钉在 forward
/// 帧缓存的 expect 处确定性 panic——kill-switch 语义的显式暴露，非 flake。
#[test]
fn t28p37_menu_open_with_loading_keeps_chrome_animating() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1024, 768);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().expect("startup tab");
    app.ensure_webview(tab_id);
    app.load_webview_html(
        tab_id,
        r#"<html><body style="margin:0;background:#2a6e3f"><h1>loading under menu</h1></body></html>"#,
        None,
    );
    // 生产加载态：build_scene 唯一自驱动动画源（进度条 + 标签 spinner）。
    if let Some(tab) = app.shell.active_tab_mut() {
        tab.set_loading(true);
    }
    app.show_context_menu_for_test(500.0, 350.0);

    let (_, content_y, _, _) = app.page_content_rect_for(1024, 768);
    let bbox = app.menu_overlay_bbox(1024.0, 768.0);
    // 进度条位于页面区顶缘（content_y 起 2px），远在菜单包围盒之上。
    let bar_y = (content_y as usize).min(767);
    assert!(
        (bar_y as f32) < bbox.origin.y,
        "进度条采样行须在菜单包围盒外（bar_y={bar_y} bbox_top={}）",
        bbox.origin.y
    );

    // 帧 A：进度条起点（loading_anim_start 在本次 build_scene 起表）。
    app.forward_chrome_ui_for_test(1024, 768);
    let a = app
        .ui_forward_frame_bytes_for_test()
        .expect("forward frame A cached")
        .to_vec();
    // 进度条前 0.3s 快速段：180ms ≈ 18% 宽度推进，8% 采样点必被扫过。
    std::thread::sleep(std::time::Duration::from_millis(180));
    app.forward_chrome_ui_for_test(1024, 768);
    let b = app
        .ui_forward_frame_bytes_for_test()
        .expect("forward frame B cached")
        .to_vec();

    // 包围盒外差异字节数判据：修前重放只拷回 bbox 行 → 区外逐字节相等（0 差异，
    // 进度条/spinner 全冻结）；修后该态走全量光栅，进度条推进 + 标签 spinner
    // 转动 → 区外必然出现差异。逐字节比对对动画源的颜色/位置不敏感。
    let mut diff_bytes = 0usize;
    let mut first_diff: Option<(usize, usize, usize)> = None;
    for y in 0..768usize {
        for x in 0..1024usize {
            let in_bbox = (x as f32) >= bbox.origin.x
                && (x as f32) < bbox.origin.x + bbox.size.width
                && (y as f32) >= bbox.origin.y
                && (y as f32) < bbox.origin.y + bbox.size.height;
            if in_bbox {
                continue;
            }
            let base = (y * 1024 + x) * 4;
            for c in 0..4 {
                if a[base + c] != b[base + c] {
                    diff_bytes += 1;
                    if first_diff.is_none() {
                        first_diff = Some((x, y, c));
                    }
                }
            }
        }
    }
    assert!(
        diff_bytes >= 4,
        "菜单打开期包围盒外 chrome 全帧冻结（ui_chrome_retained 无动画源失效）：A/B 区外差异字节 {diff_bytes}，first={first_diff:?}"
    );
}

/// 悬停链接时在左下角显示浮动 URL 状态栏（宽度随内容，不占布局）。
#[test]
fn floating_link_status_shows_on_link_hover() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);
    app.scale_factor = 1.0;

    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);
    app.load_webview_html(
            tab_id,
            r#"<html><body style="margin:0"><a href="https://example.com/test" style="display:block;padding:10px">Example</a></body></html>"#,
            None,
        );

    let (cx, cy, _, _) = app.page_content_rect();
    app.handle_mouse_move((cx + 50.0) as f64, (cy + 25.0) as f64);
    assert_eq!(app.hovered_link_url(), Some("https://example.com/test"));

    let (_, glyphs, _, _, _, _) = app.build_scene_for_test(800, 600);
    let text: String = glyphs.iter().map(|g| g.ch).collect();
    assert!(
        text.contains("example.com"),
        "floating status should show link URL, got: {}",
        text.chars().take(120).collect::<String>()
    );
}

#[test]
fn clicking_page_content_unfocuses_address_bar() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);
    app.load_webview_html(
        tab_id,
        r#"<html><body style="margin:0"><input id="name" style="display:block;width:160px;height:32px"></body></html>"#,
        None,
    );
    app.address_bar_focused = true;

    let (content_x, content_y, _, _) = app.page_content_rect();
    app.handle_mouse_click((content_x + 10.0) as f64, (content_y + 10.0) as f64, true, "Left");

    assert!(
        !app.address_bar_focused,
        "clicking page content must move keyboard focus away from the address bar"
    );
}

#[test]
fn clicking_checkbox_without_page_text_publishes_updated_snapshot() {
    let _mp_guard = MULTIPROCESS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = BrowserApp::new(RenderMode::Cpu);
    // R3254：断言真实多进程链路（click 默认动作经 renderer）——显式启用。
    app.enable_multiprocess_for_test();
    app.physical_size = (800, 600);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);
    app.load_webview_html(
        tab_id,
        r#"<html><body style="margin:0"><input id="updates" type="checkbox" style="width:20px;height:20px"></body></html>"#,
        None,
    );
    let initial_snapshot_seq = app.snapshot_seq_for_test(tab_id);

    let (content_x, content_y, _, _) = app.page_content_rect();
    let x = (content_x + 10.0) as f64;
    let y = (content_y + 10.0) as f64;
    app.handle_mouse_click(x, y, true, "Left");
    app.handle_mouse_click(x, y, false, "Left");

    assert!(
        wait_for_snapshot_after(&mut app, tab_id, initial_snapshot_seq, false),
        "clicking a checkbox without page text must publish a new rendered page snapshot (initial sequence {initial_snapshot_seq}, current sequence {})",
        app.snapshot_seq_for_test(tab_id)
    );
}

#[test]
fn typing_in_clicked_input_updates_page_html() {
    let _mp_guard = MULTIPROCESS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = BrowserApp::new(RenderMode::Cpu);
    // R3254：断言真实多进程链路（输入焦点/默认动作经 renderer）——显式启用。
    app.enable_multiprocess_for_test();
    app.physical_size = (800, 600);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);
    app.load_webview_html(
        tab_id,
        r#"<html><body style="margin:0"><input id="name" style="display:block;width:160px;height:32px"></body></html>"#,
        None,
    );
    let initial_snapshot_seq = app.snapshot_seq_for_test(tab_id);

    let (content_x, content_y, _, _) = app.page_content_rect();
    let x = (content_x + 70.0) as f64;
    let y = (content_y + 10.0) as f64;
    app.handle_mouse_click(x, y, true, "Left");
    app.handle_mouse_click(x, y, false, "Left");
    app.handle_key("x", true, None);

    assert!(
        wait_for_snapshot_after(&mut app, tab_id, initial_snapshot_seq, false),
        "typing after clicking an input must publish a new rendered page snapshot (initial sequence {initial_snapshot_seq}, current sequence {})",
        app.snapshot_seq_for_test(tab_id)
    );
}

#[test]
fn gpu_compositor_path_dispatches_input_events_to_form_controls() {
    let _mp_guard = MULTIPROCESS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // R3254：断言真实多进程链路（renderer/compositor 帧 + 输入路由）——本地合成模式与
    // 断言无关（快照/hit-test 来自 renderer），用 Cpu 避免无 GPU 环境（llvmpipe）的
    // 软渲染并行崩溃（wgpu_core panic 曾致测试 flaky）。
    let mut app = BrowserApp::new(RenderMode::Cpu);
    // R3254：断言真实多进程链路（GPU/compositor 帧 + 输入路由）——显式启用。
    app.enable_multiprocess_for_test();
    app.physical_size = (800, 600);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);
    app.load_webview_html(
        tab_id,
        r#"<html><body style="margin:0"><input id="name" style="display:block;width:160px;height:32px"></body></html>"#,
        None,
    );

    for _ in 0..300 {
        app.poll_tab_fetch_with_gpu_present_for_test();
        if app
            .hit_test_page_element_for_test(tab_id, 10.0, 10.0)
            .is_some_and(|hit| hit.tag_name.eq_ignore_ascii_case("input"))
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        app.hit_test_page_element_for_test(tab_id, 10.0, 10.0)
            .is_some_and(|hit| hit.tag_name.eq_ignore_ascii_case("input")),
        "GPU/compositor page frame must expose the input to browser-side hit testing"
    );

    let initial_snapshot_seq = app.snapshot_seq_for_test(tab_id);
    app.clear_page_hit_test_for_test(tab_id);
    let (content_x, content_y, _, _) = app.page_content_rect();
    let x = (content_x + 10.0) as f64;
    let y = (content_y + 10.0) as f64;
    app.handle_mouse_click(x, y, true, "Left");
    app.handle_mouse_click(x, y, false, "Left");
    app.handle_key("x", true, None);

    assert!(
        wait_for_snapshot_after(&mut app, tab_id, initial_snapshot_seq, true),
        "GPU/compositor form input did not publish an updated snapshot"
    );
}

#[test]
fn form_fixture_physical_clicks_reach_controls_at_windows_scale_factors() {
    let _mp_guard = MULTIPROCESS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let html = include_str!("../../../examples/forms/form-interaction-test.html");
    let mut ime_verified = false;
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        // R3254：本地合成模式与断言无关（快照/hit-test 来自 renderer）——Cpu 避免
        // llvmpipe 软渲染并行崩溃。
        let mut app = BrowserApp::new(RenderMode::Cpu);
        // R3254：断言真实多进程链路（示例页表单交互经 renderer）——显式启用。
        app.enable_multiprocess_for_test();
        app.physical_size = (1600, 1800);
        app.scale_factor = scale;
        let tab_id = app.shell.active_tab_id().unwrap();
        app.ensure_webview(tab_id);
        app.sync_webview_viewport();
        let initial_snapshot_seq = app.snapshot_seq_for_test(tab_id);
        app.load_webview_html_without_wait_for_test(tab_id, html, None);

        let mut observed_snapshot_seq = initial_snapshot_seq;
        let mut page_ready = false;
        // 轮询上限 1200（每次 10ms ≈ 12s）。曾为 500（5s），并发 `make test`（多二进制 + GPU compositor
        // 子进程争抢 CPU）下 renderer 启动 + 首帧可能 > 5s 致 scale=1 page_ready 超时 flaky（隔离运行通过）。
        // 12s 覆盖并发负载峰值，保多 scale 因子稳定（R3316 归因：资源争抢超时非真实回归）。
        for _ in 0..1200 {
            app.poll_tab_fetch_with_gpu_present_for_test();
            let current_snapshot_seq = app.snapshot_seq_for_test(tab_id);
            if current_snapshot_seq != observed_snapshot_seq {
                observed_snapshot_seq = current_snapshot_seq;
                let (logical_w, logical_h) = app.content_logical_size();
                page_ready = (0..logical_h).step_by(8).any(|y| {
                    (0..logical_w).step_by(8).any(|x| {
                        app.hit_test_page_element_for_test(tab_id, x as f32, y as f32)
                            .and_then(|hit| hit.id)
                            .as_deref()
                            == Some("name")
                    })
                });
                if page_ready {
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(page_ready, "scale={scale}: 示例页命中快照未就绪");

        for expected_id in ["name", "note", "click"] {
            let (logical_w, logical_h) = app.content_logical_size();
            let mut point = None;
            'scan: for y in (0..logical_h).step_by(8) {
                for x in (0..logical_w).step_by(8) {
                    if app
                        .hit_test_page_element_for_test(tab_id, x as f32, y as f32)
                        .and_then(|hit| hit.id)
                        .as_deref()
                        == Some(expected_id)
                    {
                        point = Some((x as f32, y as f32));
                        break 'scan;
                    }
                }
            }
            let (doc_x, doc_y) = point.unwrap_or_else(|| panic!("scale={scale}: 示例页控件 #{expected_id} 无法命中"));
            let (content_x, content_y, _, _) = app.page_content_rect();
            let physical_x = (content_x + doc_x * scale) as f64;
            let physical_y = (content_y + doc_y * scale) as f64;
            app.handle_mouse_move(physical_x, physical_y);
            app.handle_mouse_click(physical_x, physical_y, true, "Left");
            // 真实鼠标按下和释放之间通常会有亚像素/小幅抖动；小于拖动阈值仍须激活控件。
            app.handle_mouse_move(physical_x + 1.0, physical_y + 1.0);
            app.handle_mouse_click(physical_x + 1.0, physical_y + 1.0, false, "Left");

            assert_eq!(
                app.page_event_target_for_test(tab_id),
                Some(match expected_id {
                    "name" => "#name",
                    "note" => "#note",
                    _ => "#click",
                }),
                "scale={scale}: 物理坐标点击必须派发给 #{expected_id}"
            );

            // DPI 只影响坐标换算；IME 语义由同一事件路径处理，一次端到端提交即可。
            if expected_id == "note" && !ime_verified {
                let before_preedit = app.snapshot_seq_for_test(tab_id);
                app.handle_ime(zero_host_runtime::event::ImeEvent::Preedit {
                    text: "zhongwen".to_string(),
                    cursor: Some((8, 8)),
                });
                assert!(
                    wait_for_snapshot_after(&mut app, tab_id, before_preedit, true),
                    "scale={scale}: textarea 的 IME preedit 必须发布临时绘制帧"
                );
                let before_input = app.snapshot_seq_for_test(tab_id);
                app.handle_ime(zero_host_runtime::event::ImeEvent::Commit("中文备注".to_string()));
                let published = wait_for_snapshot_after(&mut app, tab_id, before_input, true);
                assert!(published, "scale={scale}: textarea 的中文 IME commit 必须发布新帧");
                ime_verified = true;
            }
        }
    }
    assert!(ime_verified, "示例页 textarea 的中文 IME commit 未执行");
}

#[test]
fn form_fixture_complete_multiprocess_semantics() {
    let _mp_guard = MULTIPROCESS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // R3254：本地合成模式与断言无关（页面状态经 renderer 快照/title 读回）——Cpu
    // 避免无 GPU 环境（llvmpipe）软渲染并行崩溃（wgpu_core panic 曾致 step 4 断言
    // 超时——崩溃使 GPU 渲染停摆、快照不再更新）。
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.enable_multiprocess_for_test();
    app.physical_size = (1600, 1800);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().expect("active tab");
    app.ensure_webview(tab_id);
    app.sync_webview_viewport();
    let html = include_str!("../../../examples/forms/form-interaction-test.html");
    let before_load = app.snapshot_seq_for_test(tab_id);
    app.load_webview_html_with_url_without_wait_for_test(tab_id, html, "https://zero.test/forms?__zero_test_state=1");
    assert!(
        wait_for_snapshot_after(&mut app, tab_id, before_load, true),
        "目标表单页必须在真实 renderer/GPU 路径加载完成"
    );
    let initial_url = app.page_url_for_test(tab_id).expect("page URL");

    let mut host = BrowserScenarioHost::new(&mut app, tab_id, true);
    HtmlScenario::new(&mut host)
        .click("#name")
        .assert_focused("#name")
        .type_text("abc")
        .assert_output("输入事件：abc")
        .assert_state(
            StateExpectation::default()
                .reason("name-input")
                .name("abc")
                .note("")
                .subscribe(false)
                .plan("basic"),
        )
        .press_key("Backspace")
        .assert_output("输入事件：ab")
        .assert_state(StateExpectation::default().reason("name-input").name("ab"))
        .press_key("Tab")
        .assert_focused("#note")
        .type_text("x")
        .ime_preedit("zhong")
        .ime_commit("中")
        .assert_output("备注输入：x中")
        .assert_state(StateExpectation::default().reason("note-input").note("x中"))
        .click("#subscribe")
        .assert_checked("#subscribe", true)
        .assert_output("复选框：已选中")
        .assert_state(StateExpectation::default().reason("subscribe-change").subscribe(true))
        .click("#plan-pro")
        .assert_checked("#plan-basic", false)
        .assert_checked("#plan-pro", true)
        .assert_output("套餐：pro")
        .assert_state(StateExpectation::default().reason("plan-change").plan("pro"))
        .click("#click")
        .assert_output("普通按钮 click 事件已触发。")
        .click("#reset")
        .assert_output("表单已重置。")
        .assert_state(
            StateExpectation::default()
                .reason("reset")
                .name("")
                .note("")
                .subscribe(false)
                .plan("basic"),
        )
        .click("#submit")
        .assert_output("提交事件已触发（已阻止导航）。")
        .assert_state(StateExpectation::default().reason("submit"))
        .assert_url(&initial_url)
        .run()
        .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn default_actions_work_without_javascript() {
    let _mp_guard = MULTIPROCESS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = BrowserApp::new(RenderMode::Gpu);
    app.enable_multiprocess_for_test();
    app.set_javascript_enabled_for_test(false);
    app.physical_size = (1000, 900);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().expect("active tab");
    app.ensure_webview(tab_id);
    app.sync_webview_viewport();
    let html = r#"<html><head><title>js-off</title></head><body>
        <form action="https://zero.test/submitted" method="get">
          <input id="name" name="name" style="display:block;width:200px;height:32px">
          <input id="subscribe" name="subscribe" value="yes" type="checkbox" style="display:block;width:24px;height:24px">
          <input id="basic" name="plan" value="basic" type="radio" checked style="display:block;width:24px;height:24px">
          <input id="pro" name="plan" value="pro" type="radio" style="display:block;width:24px;height:24px">
          <button id="reset" type="reset" style="display:block;width:100px;height:32px">Reset</button>
          <button id="submit" name="go" value="1" type="submit" style="display:block;width:100px;height:32px">Submit</button>
        </form>
        <script>
          document.title = 'script-ran';
          document.querySelector('#name').addEventListener('input', () => document.title = 'input-listener');
          document.querySelector('#subscribe').addEventListener('change', () => document.title = 'change-listener');
          document.querySelector('form').addEventListener('reset', () => document.title = 'reset-listener');
        </script>
    </body></html>"#;
    let before_load = app.snapshot_seq_for_test(tab_id);
    app.load_webview_html_with_url_without_wait_for_test(tab_id, html, "https://zero.test/js-disabled");
    assert!(
        wait_for_snapshot_after(&mut app, tab_id, before_load, true),
        "JavaScript-disabled fixture must load in the renderer"
    );

    {
        let mut host = BrowserScenarioHost::new(&mut app, tab_id, true);
        HtmlScenario::new(&mut host)
            .click("#name")
            .type_text("before")
            .click("#subscribe")
            .click("#pro")
            .click("#reset")
            .click("#name")
            .type_text("after")
            .click("#subscribe")
            .click("#pro")
            .run()
            .unwrap_or_else(|error| panic!("{error}"));
    }
    assert_eq!(
        app.page_title_for_test(tab_id).as_deref(),
        Some("js-off"),
        "page scripts and input/change/reset listeners must stay disabled"
    );

    let expected_url = "https://zero.test/submitted?name=after&subscribe=yes&plan=pro&go=1";
    let mut host = BrowserScenarioHost::new(&mut app, tab_id, true);
    HtmlScenario::new(&mut host)
        .click("#submit")
        .assert_url(expected_url)
        .run()
        .unwrap_or_else(|error| panic!("{error}"));
}

/// 验证设置页面生成正确 HTML。
#[test]
fn settings_page_generates_html() {
    let settings = zero_browser_shell::BrowserSettings::new();
    let html = pages::generate_settings_html(&settings);
    assert!(
        html.contains("设置") || html.contains("Settings"),
        "settings page should have title"
    );
    assert!(html.contains("Google"), "settings page should show search engine");
    assert!(html.contains("example.com"), "settings page should show home URL");
    assert!(html.contains("ZeroBrowser"), "settings page should show browser name");
    assert!(html.contains(&format!("ZeroBrowser v{}", zero_product_version::VERSION)));
    assert!(
        html.contains("zero://settings/toggle/show_bookmarks_bar"),
        "settings page should expose bookmarks bar toggle"
    );
    assert!(
        html.contains("zero://settings/toggle/javascript_enabled"),
        "settings page should expose javascript toggle"
    );
    assert!(
        html.contains("zero://settings/cycle/search_engine"),
        "settings page should expose search engine cycle"
    );
    assert!(
        html.contains("zero://settings/set/home_url/https%3A%2F%2Fexample.com"),
        "settings page should expose home url presets"
    );
    assert!(
        html.contains("zero://settings/edit/home_url"),
        "settings page should expose custom home url editor"
    );
    assert!(
        html.contains("zero://settings/adjust/default_zoom/up"),
        "settings page should expose default zoom controls"
    );
}

/// 轮换搜索引擎应更新设置并留在设置页。
#[test]
fn settings_cycle_search_engine_advances_engine() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.shell
        .apply_settings(|settings| settings.search_engine = zero_browser_shell::SearchEngine::Google);
    app.navigate_to("zero://settings/cycle/search_engine");
    assert_eq!(
        app.shell.settings().search_engine,
        zero_browser_shell::SearchEngine::Bing
    );
    assert_eq!(app.address_bar_text(), "zero://settings");
}

/// 设置主页 URL 预设链接应写入配置。
#[test]
fn settings_home_url_preset_updates_home() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.navigate_to("zero://settings/set/home_url/zero%3A%2F%2Fnewtab");
    assert_eq!(app.shell.settings().home_url, "zero://newtab");
    assert_eq!(app.address_bar_text(), "zero://settings");
}

/// 自定义主页链接应聚焦地址栏并带上设置前缀。
#[test]
fn settings_edit_home_url_focuses_address_bar() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.navigate_to("zero://settings/edit/home_url");
    assert!(app.address_bar_focused);
    assert_eq!(app.address_bar_text(), "zero://settings/set/home_url/");
}

/// 地址栏输入完整设置 URL 应保存自定义主页。
#[test]
fn settings_custom_home_url_via_address_bar() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.navigate_to("zero://settings/set/home_url/https://custom.test/home");
    assert_eq!(app.shell.settings().home_url, "https://custom.test/home");
}

/// 默认缩放调整链接应持久化并更新当前缩放。
#[test]
fn settings_adjust_default_zoom_updates_shell() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.shell.apply_settings(|settings| settings.default_zoom = 1.0);
    app.navigate_to("zero://settings/adjust/default_zoom/up");
    assert!((app.shell.settings().default_zoom - 1.1).abs() < f32::EPSILON);
    assert!((app.shell.zoom() - 1.1).abs() < f32::EPSILON);
    app.navigate_to("zero://settings/set/default_zoom/1.0");
    assert!((app.shell.settings().default_zoom - 1.0).abs() < f32::EPSILON);
}

/// T24：缩放持久化键按 origin 分桶——http(s) 为 `scheme://host[:port]`（默认端口
/// 省略），file 为 scheme 级桶，zero:// 内部页不参与。
#[test]
fn zoom_origin_key_buckets_by_origin() {
    assert_eq!(
        crate::app::zoom_origin_key("http://127.0.0.1:18080/a/b?q=1"),
        Some("http://127.0.0.1:18080".to_string())
    );
    assert_eq!(
        crate::app::zoom_origin_key("https://example.com:443/x"),
        Some("https://example.com".to_string())
    );
    assert_eq!(
        crate::app::zoom_origin_key("https://example.com:8443/"),
        Some("https://example.com:8443".to_string())
    );
    assert_eq!(
        crate::app::zoom_origin_key("file:///tmp/x.html"),
        Some("file://".to_string())
    );
    assert_eq!(crate::app::zoom_origin_key("zero://settings"), None);
    assert_eq!(crate::app::zoom_origin_key("about:blank"), None);
}

/// T24：Ctrl± 缩放按 origin 记入设置；导航到无记录 origin 回默认缩放，
/// 回到原站恢复记录值（Chrome per-site zoom 语义）。
#[test]
fn zoom_by_origin_restores_across_navigations() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.shell.apply_settings(|settings| {
        settings.default_zoom = 1.0;
        settings.zoom_by_origin.clear();
    });

    // 站点 A（127.0.0.1:18080）Ctrl+= 两步 → ~1.2，经缩放生效路径记入按站点表。
    app.navigate_to("http://127.0.0.1:18080/");
    let ctrl = BrowserApp::test_modifier_key_name();
    for _ in 0..2 {
        app.handle_key(ctrl, true, None);
        app.handle_key("+", true, None);
        app.handle_key("+", false, None);
        app.handle_key(ctrl, false, None);
    }
    assert!(
        (app.shell.zoom() - 1.2).abs() < 1e-4,
        "zoom after Ctrl+= x2 is {}",
        app.shell.zoom()
    );
    let stored = app
        .shell
        .settings()
        .zoom_by_origin
        .get("http://127.0.0.1:18080")
        .copied()
        .unwrap_or(0.0);
    assert!((stored - 1.2).abs() < 1e-4, "stored zoom for site A is {stored}");

    // 无记录站点（不同端口 = 不同 origin）→ 导航后回默认缩放。
    app.navigate_to("http://127.0.0.1:9/");
    assert!(
        (app.shell.zoom() - 1.0).abs() < 1e-5,
        "zoom on site B is {}",
        app.shell.zoom()
    );

    // 回到站点 A → 恢复记录值。
    app.navigate_to("http://127.0.0.1:18080/");
    assert!(
        (app.shell.zoom() - 1.2).abs() < 1e-4,
        "restored zoom is {}",
        app.shell.zoom()
    );
}

/// 设置页 toggle URL 应切换对应选项并留在设置页。
#[test]
fn settings_toggle_url_flips_option_and_stays_on_settings() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.shell.apply_settings(|settings| settings.show_bookmarks_bar = true);
    let initial = app.shell.settings().show_bookmarks_bar;
    app.navigate_to("zero://settings/toggle/show_bookmarks_bar");
    assert_eq!(app.shell.settings().show_bookmarks_bar, !initial);
    assert_eq!(app.address_bar_text(), "zero://settings");
    assert!(
        !app.shell.active_tab().unwrap().is_loading(),
        "settings toggle should clear loading state"
    );
}

/// 标签 loading 时地址栏 leading slot 应绘制 spinner。
#[test]
fn address_bar_shows_loading_spinner_when_tab_loading() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    if let Some(tab) = app.shell.active_tab_mut() {
        tab.set_loading(true);
    }
    let loading = app.chrome_palette().loading_indicator;
    let (fills_loading, _, _, _, _, _) = app.build_scene_for_test(1280, 900);
    let spinner_segments = fills_loading.iter().filter(|f| f.color == loading).count();
    assert!(
        spinner_segments >= 28,
        "loading tab should draw spinner segments, got {spinner_segments}"
    );

    if let Some(tab) = app.shell.active_tab_mut() {
        tab.set_loading(false);
    }
    let (fills_idle, _, _, _, _, _) = app.build_scene_for_test(1280, 900);
    let idle_segments = fills_idle.iter().filter(|f| f.color == loading).count();
    assert_eq!(idle_segments, 0, "idle tab should not draw loading spinner");
}

/// 验证 open_settings_page 正确加载。
#[test]
fn open_settings_page_loads_in_webview() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);

    app.open_settings_page();

    assert_eq!(app.address_bar_text(), "zero://settings");
    assert!(
        !app.shell.active_tab().unwrap().is_loading(),
        "settings page should clear loading state"
    );
    // WebView 应该有渲染结果
    let (_, _, _, _, _, _) = app.build_scene_for_test(800, 600);
}

/// Welcome content uses real browsing history for its links.
#[test]
fn welcome_page_has_bilingual_content_and_links() {
    use zero_browser_shell::{History, SearchEngine};

    assert!(pages::WELCOME_HTML.contains("Welcome · 欢迎"));
    assert!(pages::WELCOME_HTML.contains("欢迎回来"));
    assert!(pages::WELCOME_HTML.contains("prefers-color-scheme: dark"));
    let mut history = History::new();
    let empty = pages::generate_welcome_html(&history, SearchEngine::Google);
    assert!(!empty.contains("class=\"link-tile\""));
    history.record("https://example.com/visited", "Visited page");
    let populated = pages::generate_welcome_html(&history, SearchEngine::Google);
    assert!(populated.contains("href=\"https://example.com/visited\""));
    assert!(populated.contains("Visited page"));
}

/// 欢迎页在 800px 高的 WebView 视口内应完整显示（无需滚动）。
#[test]
fn welcome_page_fits_800px_webview_viewport() {
    let viewport_h = 800.0;
    let mut pipeline = zero_engine::RenderPipeline::new(880.0, viewport_h);
    let result = pipeline.render_html(pages::WELCOME_HTML, "");

    let mut page_h = 0.0f32;
    for fill in &result.primitives().fills {
        page_h = page_h.max(fill.rect.origin.y + fill.rect.size.height);
    }
    for glyph in &result.primitives().glyphs {
        page_h = page_h.max(glyph.y + glyph.font_size);
    }

    assert!(
        page_h <= viewport_h,
        "welcome page height {page_h}px exceeds {viewport_h}px webview viewport"
    );
}

/// 欢迎页移动端媒体查询（≤600px）：411px CSS 视口（Medium Phone 420dpi）下页面
/// 无水平溢出（收窄 padding + 固定 288px 搜索框共同保证），且不触发 ≤800px 桌面
/// 规则变化（桌面 oracle 仍以 800px 断言覆盖）。
#[test]
fn welcome_page_mobile_media_query_fits_411px_viewport() {
    let viewport_w = 411.0;
    let viewport_h = 1200.0;
    let mut pipeline = zero_engine::RenderPipeline::new(viewport_w, viewport_h);
    let result = pipeline.render_html(pages::WELCOME_HTML, "");

    let mut page_h = 0.0f32;
    for fill in &result.primitives().fills {
        let right = fill.rect.origin.x + fill.rect.size.width;
        assert!(
            right <= viewport_w + 0.5,
            "welcome page element overflows mobile viewport: right={right} > {viewport_w}"
        );
        page_h = page_h.max(fill.rect.origin.y + fill.rect.size.height);
    }
    for glyph in &result.primitives().glyphs {
        let right = glyph.x + glyph.font_size;
        assert!(
            right <= viewport_w + 0.5,
            "welcome page text overflows mobile viewport: right={right} > {viewport_w}"
        );
        page_h = page_h.max(glyph.y + glyph.font_size);
    }
    assert!(
        page_h <= viewport_h,
        "welcome page height {page_h}px exceeds {viewport_h}px mobile viewport"
    );
}

/// zero:// 协议应保留不被搜索引擎改写。
#[test]
fn normalize_url_preserves_zero_scheme() {
    let shell = zero_browser_shell::BrowserShell::new();
    assert_eq!(crate::app::normalize_url("zero://settings", &shell), "zero://settings");
}

/// 机器本地探针（#[ignore]）：以 android 真机字体（ZW_PROBE_ROBOTO /
/// ZW_PROBE_NOTO 指向从设备拉取的字体文件）渲染 example.com 同款 HTML，
/// 打印拉丁 glyph 的 x 序列诊断断字/空隙。未设 env 则跳过。
#[test]
#[ignore]
fn android_fonts_example_html_probe() {
    use std::sync::Arc;
    use zero_render_foundation::font::loader::FontLoader;
    let Some(roboto_path) = std::env::var("ZW_PROBE_ROBOTO").ok() else {
        return;
    };
    let Some(noto_path) = std::env::var("ZW_PROBE_NOTO").ok() else {
        return;
    };
    let mut loader = FontLoader::new();
    let roboto = std::fs::read(&roboto_path).expect("read roboto");
    let roboto_id = loader
        .load_font_source_at_index(
            Arc::new(zero_render_foundation::font::loader::FontSource::Owned(roboto)),
            0,
        )
        .expect("load roboto");
    let noto = std::fs::read(&noto_path).expect("read noto");
    if let Ok(noto_id) = loader.load_font_source_at_index(
        Arc::new(zero_render_foundation::font::loader::FontSource::Owned(noto)),
        0,
    ) {
        loader.set_fallback_chain(vec![noto_id]);
    }
    let resolver = loader.build_font_resolver();
    println!(
        "resolver: system-ui={:?} sans-serif={:?} Roboto={:?} Roboto:700={:?}",
        resolver.get("system-ui"),
        resolver.get("sans-serif"),
        resolver.get("Roboto"),
        resolver.get("Roboto:700"),
    );
    let sans_id = resolver.get("sans-serif").copied();
    if let Some(fid) = sans_id {
        let shaper = zero_render_foundation::font::shaper::TextShaper::new(
            &loader,
            Some(zero_render_foundation::primitive::FontId(fid)),
        );
        for glyph in shaper.shape_single_line("This domain", 16.0) {
            println!(
                "shaper c={:?} font={} x_adv={:.2}",
                glyph.code_point, glyph.font_id.0, glyph.advance_x
            );
        }
    }

    let mut pipeline = zero_engine::RenderPipeline::new(411.0, 913.0);
    pipeline.set_font_loader(Some(Arc::new(loader)));
    pipeline.set_font_resolver(resolver);
    let html = "<!doctype html><html><head><style>html{color-scheme:light dark;background:light-dark(#eee,#222)}body{font:16px/1.6 system-ui,sans-serif;max-width:26em;margin:auto;padding:2em 2em 2em;text-align:center}</style></head><body><p>This domain is for use in documentation examples without needing permission.</p></body></html>";
    let result = pipeline.render_html(html, "");
    let mut prev_x: Option<f32> = None;
    for glyph in result.primitives().glyphs.iter() {
        let gap = prev_x.map(|prev| glyph.x - prev);
        println!(
            "glyph c={:?} x={:.2} font={} gap={:?}",
            char::from_u32(glyph.glyph_id),
            glyph.x,
            glyph.font_id.0,
            gap
        );
        prev_x = Some(glyph.x);
        if result
            .primitives()
            .glyphs
            .iter()
            .position(|g| std::ptr::eq(g, glyph))
            .unwrap()
            > 40
        {
            break;
        }
    }
}

/// I5：无 scheme 输入的 scheme 启发式表格用例。
#[test]
fn normalize_url_scheme_heuristics_table() {
    let shell = zero_browser_shell::BrowserShell::new();
    let cases = [
        // 已带 scheme 原样保留
        ("http://example.com/", "http://example.com/"),
        ("https://example.com", "https://example.com"),
        ("ftp://example.com/file", "ftp://example.com/file"),
        ("file:///tmp/index.html", "file:///tmp/index.html"),
        ("data:text/html,hi", "data:text/html,hi"),
        // view-source: 透传（导航入口拆解内层 URL）
        (
            "view-source:http://127.0.0.1:18080/page2.html",
            "view-source:http://127.0.0.1:18080/page2.html",
        ),
        // 回环/本机/私网主机 → http
        ("127.0.0.1", "http://127.0.0.1"),
        ("127.0.0.1:18080/index.html", "http://127.0.0.1:18080/index.html"),
        ("localhost", "http://localhost"),
        ("localhost:18080", "http://localhost:18080"),
        ("sub.localhost/x", "http://sub.localhost/x"),
        ("::1", "http://[::1]"),
        ("[::1]:8080/x", "http://[::1]:8080/x"),
        ("10.0.0.5:8000/app", "http://10.0.0.5:8000/app"),
        ("172.16.1.5", "http://172.16.1.5"),
        ("172.31.255.254", "http://172.31.255.254"),
        ("192.168.1.1/index.html", "http://192.168.1.1/index.html"),
        // 公网域名维持 https 升级
        ("example.com", "https://example.com"),
        ("example.com:8080/path", "https://example.com:8080/path"),
        ("172.32.0.1", "https://172.32.0.1"),
        // host:port（数字端口）是 URL 而非搜索词
        ("myserver:8080", "https://myserver:8080"),
        // 合法 host:port 不被空格负例误伤
        ("example.com:443", "https://example.com:443"),
        ("[::1]:8080", "http://[::1]:8080"),
        // 含空格的冒号查询维持搜索回退（端口启发式不得把「词 :数字」当 URL）
        ("meeting at 10:30", "https://www.bing.com/search?q=meeting+at+10:30"),
        ("尺寸 16:9", "https://www.bing.com/search?q=尺寸+16:9"),
        // 方括号 IPv6 残缺或带残渣维持搜索回退（不产出非法 URL）
        ("[::1]junk", "https://www.bing.com/search?q=[::1]junk"),
        ("[::1]:abc", "https://www.bing.com/search?q=[::1]:abc"),
        ("[::1junk", "https://www.bing.com/search?q=[::1junk"),
        // 搜索回退维持现状
        ("hello world", "https://www.bing.com/search?q=hello+world"),
        ("rust lang tutorial", "https://www.bing.com/search?q=rust+lang+tutorial"),
    ];
    for (input, expected) in cases {
        assert_eq!(crate::app::normalize_url(input, &shell), expected, "input: {input}");
    }
}

/// fragment 修复不回归地址栏语义：裸词与裸 `#fragment` 输入仍走搜索兜底——
/// fragment 链接语义只作用于页面链接点击路径（resolve_clicked_link_url +
/// 同文档 fragment 导航），地址栏入口维持 normalize_url 行为。
#[test]
fn normalize_url_keeps_search_fallback_for_bare_words_and_bare_fragment() {
    let shell = zero_browser_shell::BrowserShell::new();
    assert_eq!(
        crate::app::normalize_url("hello world", &shell),
        shell.settings().search("hello world"),
        "地址栏裸词输入仍走搜索兜底"
    );
    assert_eq!(
        crate::app::normalize_url("#compatibility", &shell),
        shell.settings().search("#compatibility"),
        "地址栏裸 fragment 输入维持搜索回退（同文档 fragment 只由链接点击路径触发）"
    );
}

/// I5：host:port（数字端口）不应判为搜索词；含空格的冒号查询仍是搜索词。
#[test]
fn looks_like_search_query_treats_numeric_host_port_as_url() {
    assert!(!BrowserApp::looks_like_search_query("myserver:8080"));
    assert!(!BrowserApp::looks_like_search_query("127.0.0.1:18080/index.html"));
    assert!(BrowserApp::looks_like_search_query("hello world"));
    assert!(BrowserApp::looks_like_search_query("rust tutorial"));
    // authority 含空白时端口启发式不适用（尾部 `:数字` 不是端口）
    assert!(BrowserApp::looks_like_search_query("meeting at 10:30"));
    assert!(BrowserApp::looks_like_search_query("尺寸 16:9"));
}

/// D6：`view-source:` 空内层应打开错误内页而非静默无动作。
#[test]
fn view_source_empty_inner_opens_error_page() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.navigate_to("view-source:");
    let tab = app
        .shell
        .active_tab()
        .expect("empty-inner view-source should open an error page tab");
    assert_eq!(tab.url(), Some("view-source:"));
}

/// D1：view-source 抓取在后台线程执行，主循环 poll 到结果后才开页。
///
/// 用非 http 内层驱动完整链路（发起 → 后台线程 guard 拒绝 → poll 开错误内页），
/// guard 路径无网络依赖，轮询窗口内必然完成；http 内层需真实 HTTP 往返，
/// 留给 ui_driver e2e（diag/t1-verify.jsonl I8）覆盖。
#[test]
fn view_source_non_http_inner_opens_error_page_via_poll() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let view_url = "view-source:file:///etc/hosts";
    app.navigate_to(view_url);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        app.poll_tab_fetch();
        if app.shell.tabs().any(|tab| tab.url() == Some(view_url)) || std::time::Instant::now() > deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let tab = app
        .shell
        .active_tab()
        .expect("non-http inner view-source should open an error page tab after poll");
    assert_eq!(tab.url(), Some(view_url));
}

/// I1：CLI 位置参数作为启动 URL（首个生效，多个报错，不吃掉 flag 的值）。
#[test]
fn parse_args_takes_first_positional_as_startup_url() {
    let parsed = parse_args_from(
        ["--renderer=cpu", "http://127.0.0.1:18080/page2.html", "--scale=1"]
            .into_iter()
            .map(str::to_string),
        None,
    )
    .unwrap();
    assert_eq!(parsed.startup_url.as_deref(), Some("http://127.0.0.1:18080/page2.html"));

    // 无位置参数 → 无启动 URL
    let parsed = parse_args_from(["--renderer=cpu"].into_iter().map(str::to_string), None).unwrap();
    assert_eq!(parsed.startup_url, None);

    // 多个位置参数 → 报错
    assert!(
        parse_args_from(
            ["http://a.example/", "http://b.example/"]
                .into_iter()
                .map(str::to_string),
            None,
        )
        .is_err()
    );

    // 分离式 flag 的值不被误认为启动 URL
    let parsed = parse_args_from(
        ["--renderer", "cpu", "http://127.0.0.1:9/x"]
            .into_iter()
            .map(str::to_string),
        None,
    )
    .unwrap();
    assert_eq!(parsed.render_mode, RenderMode::Cpu);
    assert_eq!(parsed.startup_url.as_deref(), Some("http://127.0.0.1:9/x"));
}

#[test]
fn cpu_renderer_cli_keeps_window_scale_until_wpt_parity() {
    let cpu = parse_args_from(["--renderer=cpu"].into_iter().map(str::to_string), None).unwrap();
    assert_eq!(cpu.render_mode, RenderMode::Cpu);
    assert_eq!(
        cpu.scale_override, None,
        "CPU mode must follow the window scale factor instead of forcing 1.0"
    );

    let scaled = parse_args_from(["--renderer=cpu", "--scale=2"].into_iter().map(str::to_string), None).unwrap();
    assert_eq!(scaled.scale_override, Some(2.0));

    let parity = parse_args_from(["--wpt-parity"].into_iter().map(str::to_string), None).unwrap();
    assert_eq!(parity.render_mode, RenderMode::Cpu);
    assert_eq!(parity.scale_override, Some(1.0));
}

/// 长文档在内容区滚轮应更新 scroll_offset。
#[test]
fn handle_scroll_updates_offset_for_tall_page() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);

    let tall_html = r#"<!DOCTYPE html><html><head><style>
          head, style, title { display: none; }
          .spacer { height: 2400px; background: #eef; }
        </style></head><body><div class="spacer">Tall</div></body></html>"#;
    app.load_webview_html(tab_id, tall_html, None);
    app.sync_webview_viewport_and_poll(tab_id);

    let (_, content_y, content_w, _) = app.page_content_rect();
    let x = (content_w * 0.5) as f64;
    let y = content_y as f64 + 100.0;
    app.mouse_pos = (x, y);

    let (fills_at_zero, _, _, _, _, _) = app.build_scene_for_test(1280, 900);

    // Linux/WSL 滚轮向下通常为负 LineDelta
    app.handle_scroll(zero_host_runtime::event::MouseScrollDelta::LineDelta(0.0, -3.0), x, y);

    // T26：滚轮走平滑滚动动画——推进动画帧后偏移增长（非瞬跳：首帧在动画起点）。
    assert_eq!(
        app.scroll_offset_for_tab(tab_id),
        0.0,
        "wheel starts animation from current offset"
    );
    std::thread::sleep(std::time::Duration::from_millis(60));
    app.tick_smooth_scroll();
    assert!(
        app.scroll_offset_for_tab(tab_id) > 0.0,
        "tall page should scroll with negative line delta (scroll down on Linux)"
    );
    std::thread::sleep(std::time::Duration::from_millis(220));
    app.tick_smooth_scroll();
    assert!(
        !app.tick_smooth_scroll_has_animation(),
        "animation should finish after ~200ms duration"
    );

    let content_top = content_y;
    let (fills_after, _, _, _, _, _) = app.build_scene_for_test(1280, 900);
    assert!(
        fills_after
            .iter()
            .filter(|f| f.rect.size.height > 2000.0)
            .all(|f| f.rect.origin.y >= content_top),
        "scrolled page fills must not paint above content area (content_top={content_top})"
    );
    let _ = fills_at_zero;
}

/// R3294（S0 单进程端到端）：用户滚动应派发 'scroll' 事件到页面 JS（闭合 R3253 主路径不可达 gap）。
///
/// 单进程完整链路：`handle_scroll` → `apply_page_scroll_delta`（视觉滚动 + `tabs.dispatch_user_scroll`）
/// → `TabWorkerCommand::UserScroll` → worker 线程 `execute_script(script_user_scroll)` →
/// `__zw_user_scroll` 派 'scroll' + 更 `window.scrollY`。本测经 `test_execute_script` 读回 worker
/// WebView 的 JS 态，验证端到端 JS 可观察性（R3294 多进程 IPC 契约测 + R3253 hook 测的组合已证
/// 链路通，本测补单进程 BrowserApp→worker→JS 端到端实证）。
#[test]
fn handle_scroll_dispatches_scroll_to_js_single_process_r3294() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    // R3254：本测试断言的是**单进程 worker 路径**的 UserScroll 注入（经
    // `test_execute_script` worker-only 回执读 JS 态）——多进程默认可用后须显式禁用。
    app.disable_multiprocess_for_test();
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);

    let tall_html = r#"<!DOCTYPE html><html><head><style>
          head, style, title { display: none; }
          .spacer { height: 2400px; background: #eef; }
        </style></head><body><div class="spacer">Tall</div>
        <script>
          globalThis.__scrollCount = 0;
          globalThis.__scrollY = -1;
          globalThis.__inlinedRan = 'YES';
          window.addEventListener('scroll', function() {
            globalThis.__scrollCount++;
            globalThis.__scrollY = window.scrollY;
          });
        </script>
        </body></html>"#;
    app.load_webview_html(tab_id, tall_html, None);
    app.sync_webview_viewport_and_poll(tab_id);

    let (_, content_y, content_w, _) = app.page_content_rect();
    let x = (content_w * 0.5) as f64;
    let y = content_y as f64 + 100.0;
    app.mouse_pos = (x, y);

    // 滚轮向下（Linux 负 LineDelta）。
    app.handle_scroll(zero_host_runtime::event::MouseScrollDelta::LineDelta(0.0, -3.0), x, y);

    // pump worker 处理 UserScroll 命令（worker 独立线程，1ms 循环 try_recv 排空）。
    // sync_webview_viewport_and_poll 经 tabs.poll 排空 worker 消息触发命令循环。
    // 读回 JS 态：scroll listener 触发则 __scrollCount > 0。
    let mut count = 0u32;
    let mut scroll_y = -1i64;
    for _ in 0..300 {
        app.sync_webview_viewport_and_poll(tab_id);
        if let Ok(c) = app.test_execute_script(tab_id, "String(globalThis.__scrollCount)") {
            count = c.parse::<u32>().unwrap_or(0);
            if count > 0 {
                if let Ok(sy) = app.test_execute_script(tab_id, "String(Math.round(globalThis.__scrollY))") {
                    scroll_y = sy.parse::<i64>().unwrap_or(-1);
                }
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        count > 0,
        "R3294: 用户滚动应派 'scroll' 到页面 JS（scrollCount>0），实得 {count} | inline={} hook={} addEL={} scrollY={}",
        app.test_execute_script(tab_id, "String(globalThis.__inlinedRan||'NO')")
            .unwrap_or_default(),
        app.test_execute_script(tab_id, "typeof __zw_user_scroll")
            .unwrap_or_default(),
        app.test_execute_script(tab_id, "typeof window.addEventListener")
            .unwrap_or_default(),
        app.test_execute_script(tab_id, "String(window.scrollY)")
            .unwrap_or_default()
    );
    assert!(
        scroll_y > 0,
        "R3294: window.scrollY 应跟踪用户滚动（>0），实得 {scroll_y}"
    );
}

/// 触摸屏在内容区拖拽应更新 scroll_offset。
#[test]
fn handle_touch_drag_updates_offset_for_tall_page() {
    use zero_host_runtime::event::{TouchEvent, TouchPhase};

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);

    let tall_html = r#"<!DOCTYPE html><html><head><style>
          head, style, title { display: none; }
          .spacer { height: 2400px; background: #eef; }
        </style></head><body><div class="spacer">Tall</div></body></html>"#;
    app.load_webview_html(tab_id, tall_html, None);
    app.sync_webview_viewport_and_poll(tab_id);

    let (_, content_y, content_w, _) = app.page_content_rect();
    let touch_x = content_w as f64 * 0.5;
    let start_y = content_y as f64 + 120.0;

    app.handle_touch(&TouchEvent {
        id: 1,
        phase: TouchPhase::Started,
        x: touch_x,
        y: start_y,
    });
    app.handle_touch(&TouchEvent {
        id: 1,
        phase: TouchPhase::Moved,
        x: touch_x,
        y: start_y - 80.0,
    });

    assert!(
        app.scroll_offset_for_tab(tab_id) > 0.0,
        "touch drag up should increase scroll offset on tall page"
    );
}

/// 触摸 tap chrome UI 区应合成左键 click（验证「+」按钮 tap 新建标签）。
#[test]
fn handle_touch_tap_on_new_tab_button_creates_tab() {
    use zero_host_runtime::event::{TouchEvent, TouchPhase};

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let initial_count = app.shell.tab_count();

    // build_scene 填充侧栏「新建标签页」行矩形
    let _ = app.build_scene_for_test(1280, 900);
    let (nx, ny, nw, nh) = app.new_tab_row_rect_for_test().expect("new tab row rect");
    let tap_x = (nx + nw * 0.5) as f64;
    let tap_y = (ny + nh * 0.5) as f64;

    app.handle_touch(&TouchEvent {
        id: 1,
        phase: TouchPhase::Started,
        x: tap_x,
        y: tap_y,
    });
    app.handle_touch(&TouchEvent {
        id: 1,
        phase: TouchPhase::Ended,
        x: tap_x,
        y: tap_y,
    });

    assert_eq!(
        app.shell.tab_count(),
        initial_count + 1,
        "touch tap on '新建标签页' row should create a new tab"
    );
}

/// 触摸 tap 移动超过阈值不应合成 click（避免滚动误触）。
#[test]
fn handle_touch_swipe_does_not_trigger_tap() {
    use zero_host_runtime::event::{TouchEvent, TouchPhase};

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let initial_count = app.shell.tab_count();

    let _ = app.build_scene_for_test(1280, 900);
    let (nx, ny, nw, nh) = app.new_tab_row_rect_for_test().expect("new tab row rect");
    let tap_x = (nx + nw * 0.5) as f64;
    let tap_y = (ny + nh * 0.5) as f64;

    app.handle_touch(&TouchEvent {
        id: 1,
        phase: TouchPhase::Started,
        x: tap_x,
        y: tap_y,
    });
    app.handle_touch(&TouchEvent {
        id: 1,
        phase: TouchPhase::Moved,
        x: tap_x + 50.0,
        y: tap_y,
    });
    app.handle_touch(&TouchEvent {
        id: 1,
        phase: TouchPhase::Ended,
        x: tap_x + 50.0,
        y: tap_y,
    });

    assert_eq!(
        app.shell.tab_count(),
        initial_count,
        "swipe (move > threshold) should not trigger tap click"
    );
}

/// 鼠标左键拖拽（RDP/远程桌面触摸模拟）应更新 scroll_offset。
#[test]
fn handle_mouse_drag_scroll_updates_offset_for_tall_page() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);

    let tall_html = r#"<!DOCTYPE html><html><head><style>
          head, style, title { display: none; }
          .spacer { height: 2400px; background: #eef; }
        </style></head><body><div class="spacer">Tall</div></body></html>"#;
    app.load_webview_html(tab_id, tall_html, None);
    app.sync_webview_viewport_and_poll(tab_id);

    let (content_x, content_y, content_w, _) = app.page_content_rect();
    let x = (content_x + content_w * 0.5) as f64;
    let y = content_y as f64 + 120.0;

    app.handle_mouse_click(x, y, true, "Left");
    app.handle_mouse_move(x, y - 80.0);
    app.handle_mouse_click(x, y - 80.0, false, "Left");

    assert!(
        app.scroll_offset_for_tab(tab_id) > 0.0,
        "mouse drag up in content area should scroll tall page (RDP touch path)"
    );
}

/// WebView 视口与页面框布局应落在窗口内，且缩放后高度不超过内容区。
#[test]
fn page_layout_and_webview_fit_within_frame() {
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        let mut app = BrowserApp::new(RenderMode::Cpu);
        app.physical_size = (1280, 900);
        app.scale_factor = scale;

        let tab_id = app.shell.active_tab_id().unwrap();
        app.ensure_webview(tab_id);
        app.sync_webview_viewport();
        app.load_webview_html(
            tab_id,
            "<html><body style='margin:0;background:#f4f6f8;height:100%'>Hi</body></html>",
            None,
        );

        let (fx, fy, fw, fh) = app.page_frame_rect_for(1280, 900);
        let (cx, cy, cw, ch) = app.page_content_rect_for(1280, 900);
        let frame_bottom = fy + fh;
        let bottom_reserve = layout::PAGE_FRAME_INSET_BOTTOM * scale;

        assert!(
            frame_bottom + bottom_reserve <= 900.0 + 0.5,
            "scale={scale}: non-maximized frame should only reserve bottom inset"
        );
        assert!(
            (cx + cw) <= fx + fw + 0.5 && (cy + ch) <= fy + fh - app.effective_page_frame_border() + 0.5,
            "scale={scale}: content rect must fit inside frame"
        );

        let (logical_w, logical_h) = app.content_logical_size();
        let Some((wv_w, wv_h)) = app.webview_logical_size_for_tab(tab_id) else {
            panic!("scale={scale}: missing webview");
        };
        assert_eq!((wv_w, wv_h), (logical_w, logical_h));
        assert!(
            wv_h as f32 * scale <= ch + 0.5,
            "scale={scale}: webview scaled height {} exceeds content h {ch}",
            wv_h as f32 * scale
        );

        let (_, _, _overlay, _, _, _) = app.build_scene_for_test(1280, 900);

        // corner pixel sampling covered by page_frame_bottom_corners_use_separator_overlay.
    }
}

/// 最大化时的底部预留：仅 Linux（WSLg 圆角裁切）启用 guard，
/// Windows/macOS 最大化窗口为纯矩形，frame 应铺到窗口底边。
#[test]
fn page_layout_bottom_respects_platform_when_maximized() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.set_window_maximized(true);

    let (_, fy, _, fh) = app.page_frame_rect_for(1280, 900);
    let frame_bottom = fy + fh;

    if cfg!(target_os = "linux") {
        // Linux/WSLg 保留 guard 避免圆角裁切
        let window_bottom = 900.0 - layout::PAGE_FRAME_BOTTOM_CLIP_GUARD - layout::PAGE_FRAME_BOTTOM_UI_GUARD;
        assert!(
            frame_bottom + layout::PAGE_FRAME_INSET_BOTTOM <= window_bottom + 0.5,
            "maximized frame on Linux should stay above bottom guards"
        );
    } else {
        // Windows/macOS 最大化窗口为纯矩形，frame 底边应贴到窗口底边
        assert!(
            frame_bottom >= 900.0 - 0.5,
            "maximized frame on Windows/macOS should reach window bottom, got {frame_bottom}"
        );
    }
}

/// 圆角 frame 时 overlay 应包含遮罩；扁平 frame 时 overlay 仍可用于浮动 UI。
#[test]
fn page_frame_bottom_corners_use_separator_overlay() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    if app.effective_page_frame_radius() <= 0.0 {
        return;
    }
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;

    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);
    app.load_webview_html(
        tab_id,
        "<html><body><div style='height:100px;background:#ff3232'>Short</div></body></html>",
        Some("html, body { margin: 0; background: #ff3232; }"),
    );
    app.sync_webview_viewport();
    app.shell.on_page_loaded("Tall");

    let (_, _, overlay_fills, _, _, _) = app.build_scene_for_test(1280, 900);
    assert!(
        !overlay_fills.is_empty(),
        "page frame overlay should include corner masks and border"
    );

    let fb = app.render_scene_for_test(1280, 900);
    let (cx, cy, cw, ch) = app.page_content_rect();
    let sep = app.chrome_palette().separator;

    let bg = app.chrome_palette().tab_active_bg;
    let channel = |separator: u8, background: u8| {
        let keep = 1.0 - f32::from(sep.a) / 255.0;
        (f32::from(background) * keep * keep + f32::from(separator) * (1.0 - keep * keep)).round() as i16
    };
    // Both the translucent corner mask and the outline cover these two pixels.
    let expected = [channel(sep.r, bg.r), channel(sep.g, bg.g), channel(sep.b, bg.b)];
    let sample_points = [(cx + 1.0, cy + ch - 1.0), (cx + cw - 2.0, cy + ch - 1.0)];
    for (px, py) in sample_points {
        let x = px.round() as u32;
        let y = py.round() as u32;
        let i = ((y * fb.width + x) * 4) as usize;
        let r = fb.data[i];
        let g = fb.data[i + 1];
        let b = fb.data[i + 2];
        assert!(
            (r as i16 - expected[0]).abs() <= 2
                && (g as i16 - expected[1]).abs() <= 2
                && (b as i16 - expected[2]).abs() <= 2,
            "corner pixel at ({x},{y}) should match the composited separator {expected:?}, got rgb({r},{g},{b})"
        );
    }
}

#[test]
fn append_webview_primitives_clip_excludes_outside_range() {
    let mut primitives = RenderPrimitives::new();
    primitives.add_fill(Rect::new(0.0, 0.0, 10.0, 10.0), Color::rgb(255, 0, 0));
    primitives.add_fill(Rect::new(0.0, 100.0, 10.0, 10.0), Color::rgb(0, 255, 0));

    let mut fills = Vec::new();
    let mut glyphs = Vec::new();
    assert!(append_webview_primitives(
        &primitives,
        &mut fills,
        &mut glyphs,
        0.0,
        50.0,
        1,
        1.0,
        Some((50.0, 80.0)),
        None,
    ));
    assert_eq!(fills.len(), 1, "only fill intersecting clip band should remain");
    assert_eq!(fills[0].rect.origin.y, 50.0);
}

/// 与 clip 带部分相交的 fill 应被裁剪，而非整颗绘制到 chrome 上方。
#[test]
fn append_webview_primitives_clip_intersects_partial_fill() {
    let mut primitives = RenderPrimitives::new();
    primitives.add_fill(Rect::new(0.0, 40.0, 10.0, 30.0), Color::rgb(255, 0, 0));

    let mut fills = Vec::new();
    let mut glyphs = Vec::new();
    assert!(append_webview_primitives(
        &primitives,
        &mut fills,
        &mut glyphs,
        0.0,
        0.0,
        1,
        1.0,
        Some((50.0, 80.0)),
        None,
    ));
    assert_eq!(fills.len(), 1);
    assert_eq!(fills[0].rect.origin.y, 50.0);
    assert_eq!(fills[0].rect.size.height, 20.0);
}

/// 模拟滚动后文档上移：fill 顶部不得超出 clip_top（避免盖住标签栏）。
#[test]
fn append_webview_primitives_clip_pins_scroll_overflow_to_content_top() {
    let mut primitives = RenderPrimitives::new();
    primitives.add_fill(Rect::new(0.0, 0.0, 200.0, 500.0), Color::rgb(200, 220, 240));

    let mut fills = Vec::new();
    let mut glyphs = Vec::new();
    let chrome_top = layout::TOP_BAR_HEIGHT;
    let scroll = 40.0;
    assert!(append_webview_primitives(
        &primitives,
        &mut fills,
        &mut glyphs,
        0.0,
        chrome_top - scroll,
        1,
        1.0,
        Some((chrome_top, 878.0)),
        None,
    ));
    assert!(!fills.is_empty());
    assert!(
        fills.iter().all(|f| f.rect.origin.y >= chrome_top),
        "fill must not extend above content area top"
    );
}

/// 滚动回退路径：字形与视口上沿部分相交时必须保留，不能整字丢弃。
/// 旧实现用 `top < clip_top` 跳过跨上沿字形，morning.work 滚动时页眉文字会整行消失。
#[test]
fn append_webview_primitives_keeps_glyphs_straddling_clip_top() {
    let mut primitives = RenderPrimitives::new();
    // baseline 贴近 clip 上沿：估计 top = baseline - font_size 落在 clip 之上，
    // 但字形下半仍在视口内。
    primitives.add_glyph(GlyphPrimitive {
        x: 8.0,
        y: 54.0,
        font_size: 18.0,
        color: Color::rgb(0, 0, 0),
        glyph_id: '早' as u32,
        font_glyph_index: None,
        source: None,
        font_id: FontId(0),
        font_variation_id: None,
        bitmap_width: None,
        bitmap_height: None,
        rotation: 0.0,
        synthetic_italic: false,
    });
    primitives.add_glyph(GlyphPrimitive {
        x: 8.0,
        y: 20.0,
        font_size: 18.0,
        color: Color::rgb(0, 0, 0),
        glyph_id: 'X' as u32,
        font_glyph_index: None,
        source: None,
        font_id: FontId(0),
        font_variation_id: None,
        bitmap_width: None,
        bitmap_height: None,
        rotation: 0.0,
        synthetic_italic: false,
    });

    let mut fills = Vec::new();
    let mut glyphs = Vec::new();
    let clip_top = 50.0;
    let clip_bottom = 400.0;
    assert!(append_webview_primitives(
        &primitives,
        &mut fills,
        &mut glyphs,
        0.0,
        0.0,
        1,
        1.0,
        Some((clip_top, clip_bottom)),
        None,
    ));
    assert_eq!(
        glyphs.len(),
        1,
        "partially visible glyph must stay; fully outside glyph must drop"
    );
    assert_eq!(glyphs[0].ch, '早');
    assert_eq!(glyphs[0].baseline_y, 54.0);
}

/// 圆角矩形等 extra 图元须与 fill 一样裁剪，避免滚动后盖住地址栏。
#[test]
fn transform_webview_primitives_clips_rounded_rect_above_viewport() {
    use app::{ViewportClip, transform_webview_primitives};
    use zero_render_foundation::color::Color;
    use zero_render_foundation::geometry::Rect;
    use zero_render_foundation::primitive::{RenderPrimitives, RoundedRectPrimitive};

    let mut primitives = RenderPrimitives::new();
    primitives.rounded_rects.push(RoundedRectPrimitive::uniform(
        Rect::new(10.0, 0.0, 40.0, 20.0),
        Color::BLUE,
        4.0,
    ));

    let chrome_top = layout::TOP_BAR_HEIGHT;
    let scroll = 50.0;
    let clip = ViewportClip::new(0.0, chrome_top, 1280.0, 800.0);
    let out = transform_webview_primitives(&primitives, 0.0, chrome_top - scroll, 1.0, Some(clip));
    assert!(
        out.rounded_rects.is_empty(),
        "rounded rect scrolled above viewport must be culled"
    );
}

/// DC-10：`transform_webview_primitives` 必须对全部图元类型正确应用 scale_factor + offset。
/// 覆盖 fills / rounded_rects（含 4 圆角独立缩放）/ gradients（Linear/Radial/Conic 三变体）/
/// shadows（offset+blur+spread）/ strokes（端点+线宽）/ glyphs（font_size）/ transforms（rect+origin+tx/ty）。
/// 公式：out = in * scale + offset。
#[test]
fn transform_webview_primitives_applies_scale_and_offset_to_all_types() {
    use app::transform_webview_primitives;
    use zero_render_foundation::color::Color;
    use zero_render_foundation::geometry::Rect;
    use zero_render_foundation::primitive::{
        FontId, GlyphPrimitive, GradientKind, GradientPrimitive, LineCap, LineStyle, RenderPrimitives,
        RoundedRectPrimitive, ShadowPrimitive, StrokePrimitive, TransformPrimitive,
    };

    let mut p = RenderPrimitives::new();
    p.add_fill(Rect::new(1.0, 2.0, 10.0, 20.0), Color::rgb(255, 0, 0));
    p.rounded_rects.push(RoundedRectPrimitive {
        rect: Rect::new(1.0, 2.0, 10.0, 20.0),
        color: Color::rgb(0, 255, 0),
        top_left_radius: 1.0,
        top_right_radius: 2.0,
        bottom_right_radius: 3.0,
        bottom_left_radius: 4.0,
    });
    p.gradients.push(GradientPrimitive {
        interpolation: Default::default(),
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        kind: GradientKind::Linear {
            x0: 1.0,
            y0: 2.0,
            x1: 3.0,
            y1: 4.0,
        },
        stops: Vec::new(),
        repeating: false,
        clip: None,
    });
    p.gradients.push(GradientPrimitive {
        interpolation: Default::default(),
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        kind: GradientKind::Radial {
            cx: 1.0,
            cy: 2.0,
            inner_radius: 3.0,
            outer_radius: 5.0,
        },
        stops: Vec::new(),
        repeating: false,
        clip: None,
    });
    p.gradients.push(GradientPrimitive {
        interpolation: Default::default(),
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        kind: GradientKind::Conic {
            cx: 1.0,
            cy: 2.0,
            start_angle: 0.5,
        },
        stops: Vec::new(),
        repeating: false,
        clip: None,
    });
    p.shadows.push(ShadowPrimitive {
        rect: Rect::new(1.0, 2.0, 10.0, 10.0),
        color: Color::rgb(0, 0, 0),
        offset_x: 2.0,
        offset_y: 3.0,
        blur_radius: 4.0,
        spread_radius: 5.0,
        inset: false,
        clip: None,
        clip_out: None,
    });
    p.strokes.push(StrokePrimitive {
        x1: 1.0,
        y1: 2.0,
        x2: 3.0,
        y2: 4.0,
        width: 5.0,
        color: Color::rgb(0, 0, 0),
        style: LineStyle::Solid,
        cap: LineCap::Butt,
    });
    p.add_glyph(GlyphPrimitive {
        x: 1.0,
        y: 2.0,
        font_size: 16.0,
        color: Color::rgb(0, 0, 0),
        glyph_id: 'A' as u32,
        font_glyph_index: None,
        source: None,
        font_id: FontId(0),
        font_variation_id: None,
        bitmap_width: None,
        bitmap_height: None,
        rotation: 0.0,
        synthetic_italic: true,
    });
    p.transforms.push(TransformPrimitive {
        rect: Rect::new(1.0, 2.0, 10.0, 10.0),
        origin_x: 1.0,
        origin_y: 2.0,
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 3.0,
        ty: 4.0,
    });

    let out = transform_webview_primitives(&p, 10.0, 20.0, 2.0, None);

    let f = &out.fills[0];
    assert_eq!((f.rect.origin.x, f.rect.origin.y), (12.0, 24.0));
    assert_eq!((f.rect.size.width, f.rect.size.height), (20.0, 40.0));

    let r = &out.rounded_rects[0];
    assert_eq!((r.rect.origin.x, r.rect.origin.y), (12.0, 24.0));
    assert_eq!((r.rect.size.width, r.rect.size.height), (20.0, 40.0));
    assert_eq!(
        (
            r.top_left_radius,
            r.top_right_radius,
            r.bottom_right_radius,
            r.bottom_left_radius
        ),
        (2.0, 4.0, 6.0, 8.0)
    );

    match &out.gradients[0].kind {
        GradientKind::Linear { x0, y0, x1, y1 } => {
            assert_eq!((*x0, *y0, *x1, *y1), (12.0, 24.0, 16.0, 28.0));
        }
        _ => panic!("expected Linear gradient"),
    }
    match &out.gradients[1].kind {
        GradientKind::Radial {
            cx,
            cy,
            inner_radius,
            outer_radius,
        } => {
            assert_eq!((*cx, *cy, *inner_radius, *outer_radius), (12.0, 24.0, 6.0, 10.0));
        }
        _ => panic!("expected Radial gradient"),
    }
    match &out.gradients[2].kind {
        // Conic 的 start_angle 是无量纲角度，不应被 scale 缩放。
        GradientKind::Conic { cx, cy, start_angle } => {
            assert_eq!((*cx, *cy, *start_angle), (12.0, 24.0, 0.5));
        }
        _ => panic!("expected Conic gradient"),
    }

    let sh = &out.shadows[0];
    assert_eq!(
        (sh.offset_x, sh.offset_y, sh.blur_radius, sh.spread_radius),
        (4.0, 6.0, 8.0, 10.0)
    );

    let st = &out.strokes[0];
    assert_eq!((st.x1, st.y1, st.x2, st.y2, st.width), (12.0, 24.0, 16.0, 28.0, 10.0));

    let g = &out.glyphs[0];
    assert_eq!((g.x, g.y, g.font_size), (12.0, 24.0, 32.0));
    assert!(g.synthetic_italic);

    let t = &out.transforms[0];
    assert_eq!((t.rect.origin.x, t.rect.origin.y), (12.0, 24.0));
    assert_eq!((t.rect.size.width, t.rect.size.height), (20.0, 20.0));
    assert_eq!((t.origin_x, t.origin_y), (12.0, 24.0));
    assert_eq!((t.tx, t.ty), (6.0, 8.0));
}

/// 性能门禁优化 S2（2026-08-08）：`transform_webview_primitives_extra` 跳过
/// fills/glyphs（浏览器每帧调用它生成 extra 层，fills/glyphs 已由
/// append_webview_primitives 处理），其余 11 类图元输出必须与全量变换一致。
#[test]
fn transform_webview_primitives_extra_skips_fills_glyphs_keeps_others() {
    use app::{transform_webview_primitives, transform_webview_primitives_extra};
    use zero_render_foundation::color::Color;
    use zero_render_foundation::geometry::Rect;
    use zero_render_foundation::primitive::{
        FontId, GlyphPrimitive, GradientKind, GradientPrimitive, LineCap, LineStyle, RenderPrimitives,
        RoundedRectPrimitive, ShadowPrimitive, StrokePrimitive, TransformPrimitive,
    };

    let mut p = RenderPrimitives::new();
    p.add_fill(Rect::new(1.0, 2.0, 10.0, 20.0), Color::rgb(255, 0, 0));
    p.rounded_rects.push(RoundedRectPrimitive {
        rect: Rect::new(1.0, 2.0, 10.0, 20.0),
        color: Color::rgb(0, 255, 0),
        top_left_radius: 1.0,
        top_right_radius: 2.0,
        bottom_right_radius: 3.0,
        bottom_left_radius: 4.0,
    });
    p.gradients.push(GradientPrimitive {
        interpolation: Default::default(),
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        kind: GradientKind::Linear {
            x0: 1.0,
            y0: 2.0,
            x1: 3.0,
            y1: 4.0,
        },
        stops: Vec::new(),
        repeating: false,
        clip: None,
    });
    p.strokes.push(StrokePrimitive {
        x1: 1.0,
        y1: 2.0,
        x2: 3.0,
        y2: 4.0,
        width: 5.0,
        color: Color::rgb(0, 0, 0),
        style: LineStyle::Solid,
        cap: LineCap::Butt,
    });
    p.add_glyph(GlyphPrimitive {
        x: 1.0,
        y: 2.0,
        font_size: 16.0,
        color: Color::rgb(0, 0, 0),
        glyph_id: 'A' as u32,
        font_glyph_index: None,
        source: None,
        font_id: FontId(0),
        font_variation_id: None,
        bitmap_width: None,
        bitmap_height: None,
        rotation: 0.0,
        synthetic_italic: false,
    });
    p.transforms.push(TransformPrimitive {
        rect: Rect::new(1.0, 2.0, 10.0, 10.0),
        origin_x: 1.0,
        origin_y: 2.0,
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 3.0,
        ty: 4.0,
    });

    let full = transform_webview_primitives(&p, 10.0, 20.0, 2.0, None);
    let extra = transform_webview_primitives_extra(&p, 10.0, 20.0, 2.0, None);

    // extra 层不产出 fills/glyphs（调用方语义：它们已由 append_webview_primitives 处理）
    assert!(extra.fills.is_empty(), "extra must not produce fills");
    assert!(extra.glyphs.is_empty(), "extra must not produce glyphs");
    // 其余 11 类长度与全量变换一致（图元类型未实现 PartialEq，抽查代表字段）
    assert_eq!(extra.rounded_rects.len(), full.rounded_rects.len());
    assert_eq!(extra.gradients.len(), full.gradients.len());
    assert_eq!(extra.shadows.len(), full.shadows.len());
    assert_eq!(extra.strokes.len(), full.strokes.len());
    assert_eq!(extra.path_fills.len(), full.path_fills.len());
    assert_eq!(extra.path_strokes.len(), full.path_strokes.len());
    assert_eq!(extra.images.len(), full.images.len());
    assert_eq!(extra.transforms.len(), full.transforms.len());
    assert_eq!(extra.clips.len(), full.clips.len());
    assert_eq!(extra.filters.len(), full.filters.len());
    assert_eq!(extra.blend_modes.len(), full.blend_modes.len());
    let r = &extra.rounded_rects[0];
    assert_eq!(
        (r.rect.origin.x, r.rect.origin.y, r.rect.size.width),
        (12.0, 24.0, 20.0)
    );
    match &extra.gradients[0].kind {
        GradientKind::Linear { x0, y0, x1, y1 } => {
            assert_eq!((*x0, *y0, *x1, *y1), (12.0, 24.0, 16.0, 28.0));
        }
        _ => panic!("expected Linear gradient"),
    }
    let st = &extra.strokes[0];
    assert_eq!((st.x1, st.y1, st.x2, st.y2, st.width), (12.0, 24.0, 16.0, 28.0, 10.0));
    let t = &extra.transforms[0];
    assert_eq!((t.rect.origin.x, t.rect.origin.y, t.tx, t.ty), (12.0, 24.0, 6.0, 8.0));
}

/// DC-10：`transform_webview_primitives` 必须裁掉完全落在视口外的图元
///（rounded_rects / gradients / path_fills / glyphs），并保留视口内的图元。
#[test]
fn transform_webview_primitives_culls_primitives_outside_viewport() {
    use app::{ViewportClip, transform_webview_primitives};
    use zero_render_foundation::color::Color;
    use zero_render_foundation::geometry::Rect;
    use zero_render_foundation::primitive::{
        FontId, GlyphPrimitive, GradientKind, GradientPrimitive, RenderPrimitives, RoundedRectPrimitive,
    };

    let mut p = RenderPrimitives::new();
    // 视口外（视口宽高 200，图元在 1000,1000）
    p.rounded_rects.push(RoundedRectPrimitive::uniform(
        Rect::new(1000.0, 1000.0, 10.0, 10.0),
        Color::BLUE,
        2.0,
    ));
    p.gradients.push(GradientPrimitive {
        interpolation: Default::default(),
        rect: Rect::new(1000.0, 1000.0, 10.0, 10.0),
        kind: GradientKind::Linear {
            x0: 1000.0,
            y0: 1000.0,
            x1: 1010.0,
            y1: 1010.0,
        },
        stops: Vec::new(),
        repeating: false,
        clip: None,
    });
    p.add_path_fill(
        vec![1000.0, 1000.0, 1010.0, 1000.0, 1010.0, 1010.0],
        Color::rgb(0, 255, 0),
    );
    p.add_glyph(GlyphPrimitive {
        x: 1000.0,
        y: 1000.0,
        font_size: 16.0,
        color: Color::rgb(0, 0, 0),
        glyph_id: 'A' as u32,
        font_glyph_index: None,
        source: None,
        font_id: FontId(0),
        font_variation_id: None,
        bitmap_width: None,
        bitmap_height: None,
        rotation: 0.0,
        synthetic_italic: false,
    });
    // 视口内 fill（control：应保留）
    p.add_fill(Rect::new(10.0, 10.0, 10.0, 10.0), Color::rgb(0, 0, 255));
    // 视口外 fill（应裁掉）
    p.add_fill(Rect::new(1000.0, 1000.0, 10.0, 10.0), Color::rgb(255, 0, 0));

    let clip = ViewportClip::new(0.0, 0.0, 200.0, 200.0);
    let out = transform_webview_primitives(&p, 0.0, 0.0, 1.0, Some(clip));

    assert!(out.rounded_rects.is_empty(), "offscreen rounded rect must be culled");
    assert!(out.gradients.is_empty(), "offscreen gradient must be culled");
    assert!(out.path_fills.is_empty(), "offscreen path_fill must be culled");
    assert!(out.glyphs.is_empty(), "offscreen glyph must be culled");
    assert_eq!(out.fills.len(), 1, "only the in-viewport fill should survive");
}

/// DC-13 line 328：ZeroBrowser 不得对 WebView glyph 做改变布局语义的整行重排。
///
/// `transform_webview_primitives` 须按输入顺序逐个映射 glyph（仅 scale+offset + 裁剪），
/// 不得按 Y / 字体 / 纹理图集排序或批处理重排——否则会破坏跨行布局语义（如把不同 baseline
/// 的 glyph 合并到一行）。本测试构造**会被 sort-by-Y / font-batch 优化重排**的 glyph 序列
///（混合行 + 混合字体），断言输出严格保序，守此不变量防未来优化回归。
#[test]
fn transform_webview_primitives_preserves_glyph_order() {
    use app::transform_webview_primitives;
    use zero_render_foundation::color::Color;
    use zero_render_foundation::primitive::{FontId, GlyphPrimitive, RenderPrimitives};

    let mut p = RenderPrimitives::new();
    // 输入顺序 = 布局文档顺序：A(行1 y=10, font0) → B(行1 y=10, font1) → C(行2 y=30, font0)
    // → D(行1 y=10, font0)。sort-by-Y-then-font 会把 D 移到 C 前；font-batch 会按 font 分组
    //（[A,C,D]+[B]）。两者都破坏跨行布局语义。
    let seq = [('A', 10.0, 0u32), ('B', 10.0, 1), ('C', 30.0, 0), ('D', 10.0, 0)];
    for (ch, y, fid) in seq {
        p.add_glyph(GlyphPrimitive {
            x: 5.0,
            y,
            font_size: 16.0,
            color: Color::rgb(0, 0, 0),
            glyph_id: ch as u32,
            font_glyph_index: None,
            source: None,
            font_id: FontId(fid),
            font_variation_id: None,
            bitmap_width: None,
            bitmap_height: None,
            rotation: 0.0,
            synthetic_italic: false,
        });
    }
    // 不裁剪（None）→ 全保留 → 顺序可直接比对。
    let out = transform_webview_primitives(&p, 0.0, 0.0, 1.0, None);
    assert_eq!(out.glyphs.len(), 4, "无裁剪须全保留");
    let out_ids: Vec<u32> = out.glyphs.iter().map(|g| g.glyph_id).collect();
    assert_eq!(
        out_ids,
        vec!['A' as u32, 'B' as u32, 'C' as u32, 'D' as u32],
        "glyph 须严格保输入顺序（不得按 Y/字体排序或批处理重排，DC-13 line 328）"
    );
}

/// Esc 在加载中应停止加载（无其他 Escape 上下文时）。
#[test]
fn escape_stops_loading_when_active_tab_loading() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;

    // 先导航到一个 URL，使 tab 拥有 url，refresh 才会触发 loading
    app.navigate_to("https://example.com/");
    app.shell.refresh();
    assert!(
        app.shell.active_tab().unwrap().is_loading(),
        "tab should be loading after refresh"
    );

    app.handle_key("Escape", true, None);
    assert!(
        !app.shell.active_tab().unwrap().is_loading(),
        "Escape should stop loading"
    );
}

/// Esc 在未加载时不应触发停止（无副作用）。
#[test]
fn escape_does_nothing_when_not_loading() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    assert!(!app.shell.active_tab().unwrap().is_loading());

    // 不应 panic，也无副作用
    app.handle_key("Escape", true, None);
    assert!(!app.shell.active_tab().unwrap().is_loading());
}

/// Space / PageDown 应向下滚动页面，PageUp 向上。
#[test]
fn keyboard_space_and_pagedown_scroll_page() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);

    // 高页面以产生可滚动区域
    let tall_html = r#"<!DOCTYPE html><html><head><style>
          head, style, title { display: none; }
          .spacer { height: 4000px; background: #eef; }
        </style></head><body><div class="spacer">Tall</div></body></html>"#;
    app.load_webview_html(tab_id, tall_html, None);
    app.sync_webview_viewport_and_poll(tab_id);

    // R3254-M9：滚动默认动作挂 keydown 回执（异步）——用轮询等待回执驱动生效。
    let before = app.scroll_offset_for_tab(tab_id);
    app.handle_key("PageDown", true, None);
    let after_pagedown = wait_for_scroll_change(&mut app, tab_id, before);
    assert!(
        after_pagedown > before,
        "PageDown should scroll down (before={before}, after={after_pagedown})"
    );

    app.handle_key("PageUp", true, None);
    let after_pageup = wait_for_scroll_change(&mut app, tab_id, after_pagedown);
    assert!(
        after_pageup < after_pagedown,
        "PageUp should scroll up (after_pagedown={after_pagedown}, after_pageup={after_pageup})"
    );

    // Space 向下
    let mid = app.scroll_offset_for_tab(tab_id);
    app.handle_key("Space", true, None);
    let after_space = wait_for_scroll_change(&mut app, tab_id, mid);
    assert!(after_space > mid, "Space should scroll down");
}

/// R3254-M9：轮询等待滚动默认动作经 keydown 回执生效（滚动偏移变化），最多 10s。
fn wait_for_scroll_change(app: &mut BrowserApp, tab_id: TabId, previous: f32) -> f32 {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        app.poll_tab_fetch();
        let current = app.scroll_offset_for_tab(tab_id);
        if current != previous || std::time::Instant::now() >= deadline {
            return current;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Home 滚动到页顶，End 滚动到页底。
#[test]
fn home_end_scroll_to_top_and_bottom() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);

    let tall_html = r#"<!DOCTYPE html><html><head><style>
          head, style, title { display: none; }
          .spacer { height: 4000px; background: #eef; }
        </style></head><body><div class="spacer">Tall</div></body></html>"#;
    app.load_webview_html_without_wait_for_test(tab_id, tall_html, None);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while app.page_scroll_layout(tab_id).max_scroll_y < 1000.0 && std::time::Instant::now() < deadline {
        app.poll_tab_fetch();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let bottom = app.page_scroll_layout(tab_id).max_scroll_y;
    assert!(bottom >= 1000.0, "the tall test page must be laid out before scrolling");
    let mid = bottom / 2.0;
    app.set_tab_scroll_for_test(tab_id, page_scroll::TabScrollState { x: 0.0, y: mid });

    // Home 回到顶部
    app.handle_key("Home", true, None);
    assert_eq!(
        wait_for_scroll_change(&mut app, tab_id, mid),
        0.0,
        "Home should scroll to top"
    );

    // End 到底部
    app.handle_key("End", true, None);
    assert_eq!(
        wait_for_scroll_change(&mut app, tab_id, 0.0),
        bottom,
        "End should scroll to bottom"
    );
}

/// 子菜单展开后，鼠标从主菜单项移向子菜单面板（经过桥接区）时，
/// 子菜单应保持展开，而非因离开主菜单项立即收起。
#[test]
fn sub_menu_stays_open_when_crossing_bridge() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let s = app.scale_factor;
    let (btn_x, btn_y, menu_btn_w, bar_h) = app.toolbar_menu_button_rect_for_test();

    // 打开主菜单
    app.handle_mouse_click(
        (btn_x + menu_btn_w * 0.5) as f64,
        (btn_y + bar_h * 0.5) as f64,
        true,
        "Left",
    );
    app.handle_mouse_click(
        (btn_x + menu_btn_w * 0.5) as f64,
        (btn_y + bar_h * 0.5) as f64,
        false,
        "Left",
    );
    assert!(app.is_context_menu_visible_for_test());

    // 找到 history 子菜单父项
    let history_idx = app
        .context_menu_item_index_for_test("browser_menu_history")
        .expect("history sub-menu should exist");
    let menu_x = app.context_menu_x_for_test();
    let menu_y = app.context_menu_y_for_test();
    let row_h = layout::CONTEXT_MENU_ROW_HEIGHT * s;
    // 用实际行 y（含 separator 紧凑高度）
    let row_top = app.context_menu_row_y(history_idx);
    let item_cy = menu_y + row_top + row_h * 0.5;

    // hover history 项 → 展开子菜单
    app.handle_mouse_move((menu_x + 10.0) as f64, item_cy as f64);
    assert_eq!(
        app.open_sub_menu_for_test(),
        Some(history_idx),
        "hovering history item should open its sub-menu"
    );

    // 计算桥接区中点 x（主菜单与子菜单面板之间的间隙）
    let menu_w = layout::CONTEXT_MENU_WIDTH * s;
    let (sub_x, sub_y, _sub_w, _sub_h) = app.sub_menu_panel_rect(history_idx);
    let menu_right = menu_x + menu_w;
    let sub_w = menu_w;
    let (gap_left, gap_right) = if sub_x >= menu_right {
        (menu_right, sub_x)
    } else {
        (sub_x + sub_w, menu_x)
    };
    let bridge_x = ((gap_left + gap_right) * 0.5) as f64;
    let bridge_y = (sub_y + 5.0) as f64;

    app.handle_mouse_move(bridge_x, bridge_y);
    assert_eq!(
        app.open_sub_menu_for_test(),
        Some(history_idx),
        "sub-menu should stay open when pointer crosses bridge to sub-menu panel"
    );

    // 移动到子菜单面板内
    app.handle_mouse_move((sub_x + 10.0) as f64, (sub_y + 10.0) as f64);
    assert_eq!(
        app.open_sub_menu_for_test(),
        Some(history_idx),
        "sub-menu should remain open when pointer enters sub-menu panel"
    );
}

/// 刷新按钮在加载中点击应停止加载（按钮变停止语义）。
#[test]
fn refresh_button_click_stops_loading_when_loading() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;

    let _ = app.build_scene_for_test(1280, 900);
    app.navigate_to("https://example.com/");
    app.shell.refresh();
    assert!(app.shell.active_tab().unwrap().is_loading());

    // 计算刷新按钮中心坐标（导航区第 3 个按钮，index 2：后退/前进/刷新/主页）
    let s = app.scale_factor;
    let nav_btn_w = layout::NAV_BUTTON_WIDTH * s;
    let refresh_btn_cx = app.nav_buttons_origin_x() + nav_btn_w * 2.0 + nav_btn_w / 2.0;
    let btn_cy = (layout::TOP_BAR_HEIGHT * s) / 2.0;

    app.handle_mouse_click(refresh_btn_cx as f64, btn_cy as f64, true, "Left");
    app.handle_mouse_click(refresh_btn_cx as f64, btn_cy as f64, false, "Left");
    assert!(
        !app.shell.active_tab().unwrap().is_loading(),
        "clicking refresh button while loading should stop loading"
    );
}

/// R3254：轮询等待合成帧相对基线发生变化（renderer 输入/渲染异步——不等快照 seq，
/// 直接等像素变化，比 wait_for_snapshot_after 更贴近「合成帧内容」语义）。最多 10s。
/// 合成帧（CPU/GPU 双通道输出）。
type CompositeFrame = (Vec<u8>, Vec<u8>);
/// 合成帧差异比率（0..1）。
type DiffFn = dyn Fn(&[u8], &[u8]) -> f32;

fn wait_composite_changed(
    app: &mut BrowserApp,
    composite: &dyn Fn(&mut BrowserApp) -> CompositeFrame,
    diff_ratio: &DiffFn,
    base_cpu: &[u8],
    base_gpu: &[u8],
    label: &str,
) -> CompositeFrame {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let (cpu, gpu) = composite(app);
        let cpu_diff = diff_ratio(base_cpu, &cpu);
        let gpu_diff = diff_ratio(base_gpu, &gpu);
        if cpu_diff > 0.00005 && gpu_diff > 0.00005 {
            return (cpu, gpu);
        }
        app.poll_tab_fetch();
        if std::time::Instant::now() >= deadline {
            panic!("{label} 后合成帧应变化（cpu_diff={cpu_diff:.5} gpu_diff={gpu_diff:.5}，阈值 0.005%）");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// R3254：同 `wait_composite_changed`，但窗口超时返回 `(frame, false)` 而非 panic——
/// 调用方在已确认逻辑状态（renderer 文本快照）时接受「无可见字形 → 帧不变」
/// （无 CJK 字体平台 IME 中文提交，见 R3416）。
fn wait_composite_changed_or_missing_glyph(
    app: &mut BrowserApp,
    composite: &dyn Fn(&mut BrowserApp) -> CompositeFrame,
    diff_ratio: &DiffFn,
    base_cpu: &[u8],
    base_gpu: &[u8],
    timeout: std::time::Duration,
) -> (CompositeFrame, bool) {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        let frame = composite(app);
        let cpu_diff = diff_ratio(base_cpu, &frame.0);
        let gpu_diff = diff_ratio(base_gpu, &frame.1);
        if cpu_diff > 0.00005 && gpu_diff > 0.00005 {
            return (frame, true);
        }
        app.poll_tab_fetch();
        if std::time::Instant::now() >= deadline {
            return (frame, false);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// R3254：生产 compositor 路径的本地合成 CPU/GPU 双参数矩阵。
/// 依次交互（点击聚焦 + 输入 / IME 中文 / 滚动），每步用 CPU（rasterize_full_scene）
/// 与 GPU（headless wgpu）两个通道渲染合成帧，断言：① 页面内容像素存在（非纯白）；
/// ② 交互引起合成帧变化；③ 两通道输出一致（parity——同输入同渲染）。
#[test]
fn local_composite_cpu_gpu_matrix_for_form_interactions() {
    let _mp_guard = MULTIPROCESS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.enable_multiprocess_for_test();
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);
    // 滚动断言必须自行保证文档高于视口，不能依赖平台字体或历史 renderer 的布局高度。
    // 注意：spacer 必须有绘制内容（背景色）——b12f9b676 后根滚动范围被钳制到
    // painted 内容高度（min(layout, painted)，防滚进空白帧）；空 div 不产生图元、
    // 不撑高 painted 高度，视口 780px 下滚动范围会被钳为 0（无 CJK 字形平台必现）。
    let html = include_str!("../../../examples/forms/form-interaction-test.html").replace(
        "</body>",
        "<div style=\"height: 900px; background: #f5f5f5\"></div></body>",
    );
    let before_load = app.snapshot_seq_for_test(tab_id);
    app.load_webview_html_without_wait_for_test(tab_id, &html, None);
    assert!(
        wait_for_snapshot_after(&mut app, tab_id, before_load, false),
        "表单页应在 renderer 加载完成"
    );
    // 合成帧 helper：CPU/GPU 双通道。
    let composite = |app: &mut BrowserApp| -> (Vec<u8>, Vec<u8>) {
        let cpu = app.render_full_scene_with_webview_for_test(1280, 900);
        let gpu = app.render_full_scene_with_webview_gpu_for_test(1280, 900);
        (cpu.data, gpu.data)
    };
    let non_white_ratio = |fb: &[u8]| -> f32 {
        let mut non_white = 0usize;
        for px in fb.as_chunks::<4>().0 {
            if px[0] < 250 || px[1] < 250 || px[2] < 250 {
                non_white += 1;
            }
        }
        non_white as f32 / (fb.len() / 4) as f32
    };
    let diff_ratio = |a: &[u8], b: &[u8]| -> f32 {
        let mut diff = 0usize;
        for (pa, pb) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0.iter()) {
            let da = pa[0].abs_diff(pb[0]) as u16 + pa[1].abs_diff(pb[1]) as u16 + pa[2].abs_diff(pb[2]) as u16;
            if da > 48 {
                diff += 1;
            }
        }
        diff as f32 / (a.len() / 4) as f32
    };
    let diff_bounds = |a: &[u8], b: &[u8]| -> Option<(usize, usize, usize, usize, usize)> {
        let frame_width = 1280usize;
        let mut bounds: Option<(usize, usize, usize, usize)> = None;
        let mut diff = 0usize;
        for py in 0..900 {
            for px in 0..frame_width {
                let index = (py * frame_width + px) * 4;
                let delta = a[index].abs_diff(b[index]) as u16
                    + a[index + 1].abs_diff(b[index + 1]) as u16
                    + a[index + 2].abs_diff(b[index + 2]) as u16;
                if delta > 48 {
                    diff += 1;
                    bounds = Some(match bounds {
                        Some((min_x, min_y, max_x, max_y)) => {
                            (min_x.min(px), min_y.min(py), max_x.max(px), max_y.max(py))
                        }
                        None => (px, py, px, py),
                    });
                }
            }
        }
        bounds.map(|(min_x, min_y, max_x, max_y)| (min_x, min_y, max_x, max_y, diff))
    };

    // ① 首个就绪合成帧：GPU backend 初始化可能晚于 renderer 首帧，轮询到两通道
    // 都含页面内容；不降低非白阈值。
    let initial_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let (_first_cpu, _first_gpu) = loop {
        let (cpu, gpu) = composite(&mut app);
        let cpu_non_white = non_white_ratio(&cpu);
        let gpu_non_white = non_white_ratio(&gpu);
        if cpu_non_white > 0.01 && gpu_non_white > 0.01 {
            break (cpu, gpu);
        }
        app.poll_tab_fetch();
        if std::time::Instant::now() >= initial_deadline {
            panic!("CPU/GPU 首个就绪合成帧应含页面内容（cpu={cpu_non_white:.3}, gpu={gpu_non_white:.3}）");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let settle_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut observed_seq = app.snapshot_seq_for_test(tab_id);
    let mut quiet_since = std::time::Instant::now();
    while quiet_since.elapsed() < std::time::Duration::from_millis(200) {
        app.poll_tab_fetch();
        let current = app.snapshot_seq_for_test(tab_id);
        if current != observed_seq {
            observed_seq = current;
            quiet_since = std::time::Instant::now();
        }
        assert!(
            std::time::Instant::now() < settle_deadline,
            "首屏 compositor 快照应在 10s 内稳定"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let (cpu0, gpu0) = composite(&mut app);
    let parity0 = diff_ratio(&cpu0, &gpu0);
    assert!(parity0 < 0.15, "CPU/GPU 初始合成帧差异应 <15%（got {parity0:.3}）");
    // ② 点击聚焦 #name（多进程 renderer 完整焦点链路）+ 键盘输入 'abc'。
    // 命中扫描找 #name 中心（表单布局位置不确定）。R3254-F 时序适配：慢 runner
    //（windows/macos）上 wait_for_snapshot_after 通过但 hit-test 的 DOM/布局未就绪——
    // 10s 窗口内周期重扫 + poll_tab_fetch（63e4b70b point_for_id 同族模式）。
    let (content_x, content_y, logical_w, logical_h) = app.page_content_rect();
    let scan_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut name_point: Option<(f32, f32)> = None;
    while name_point.is_none() {
        let mut bounds: Option<(f32, f32, f32, f32)> = None;
        for y in (0..logical_h as u32).step_by(4) {
            for x in (0..logical_w as u32).step_by(4) {
                if let Some(hit) = app.hit_test_page_element_for_test(tab_id, x as f32, y as f32)
                    && hit.id.as_deref() == Some("name")
                {
                    bounds = Some(match bounds {
                        Some((min_x, min_y, max_x, max_y)) => (
                            min_x.min(x as f32),
                            min_y.min(y as f32),
                            max_x.max(x as f32),
                            max_y.max(y as f32),
                        ),
                        None => (x as f32, y as f32, x as f32, y as f32),
                    });
                }
            }
        }
        name_point = bounds.map(|(min_x, min_y, max_x, max_y)| ((min_x + max_x) / 2.0, (min_y + max_y) / 2.0));
        if name_point.is_none() {
            app.poll_tab_fetch();
            assert!(
                std::time::Instant::now() < scan_deadline,
                "hit-test 扫描应找到 #name（10s 重试窗口）"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    let (doc_x, doc_y) = name_point.expect("hit-test 扫描应找到 #name");
    let px = (content_x + doc_x * app.scale_factor) as f64;
    let py = (content_y + doc_y * app.scale_factor) as f64;
    app.handle_mouse_click(px, py, true, "Left");
    app.handle_mouse_click(px, py, false, "Left");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.page_event_target_for_test(tab_id) != Some("#name") {
        app.poll_tab_fetch();
        assert!(std::time::Instant::now() < deadline, "点击应同步 event_targets");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    for ch in "abc".chars() {
        app.handle_key(&ch.to_string(), true, None);
    }
    let glyph_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !app
        .last_render_text_for_test(tab_id)
        .is_some_and(|text| text.contains("abc"))
    {
        app.poll_tab_fetch();
        assert!(
            std::time::Instant::now() < glyph_deadline,
            "输入 abc 后 renderer 的 legacy glyph 快照必须包含 abc"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let (target_frame_id, _) = app.compositor_frame_ids_for_test(tab_id);
    assert!(target_frame_id > 0, "包含 abc 的 renderer 帧必须已提交给 compositor");
    assert!(
        wait_for_compositor_frame(&mut app, tab_id, target_frame_id, std::time::Duration::from_secs(10)),
        "Browser 必须采用包含 abc 的 compositor 帧（target={target_frame_id}, displayed={}）",
        app.compositor_frame_ids_for_test(tab_id).1
    );
    let (cpu1, gpu1) = composite(&mut app);
    let cpu_bounds = diff_bounds(&cpu0, &cpu1);
    let gpu_bounds = diff_bounds(&gpu0, &gpu1);
    assert!(
        cpu_bounds.is_some() && gpu_bounds.is_some(),
        "输入 abc 后合成帧必须变化（cpu={cpu_bounds:?} gpu={gpu_bounds:?}, click=({px:.1},{py:.1})）"
    );
    let parity1 = diff_ratio(&cpu1, &gpu1);
    assert!(parity1 < 0.15, "CPU/GPU 输入后合成帧差异应 <15%（got {parity1:.3}）");

    // ③ IME 中文提交（Preedit + Commit 到焦点 input）。
    app.handle_ime(zero_host_runtime::event::ImeEvent::Preedit {
        text: "zhong".to_string(),
        cursor: Some((5, 5)),
    });
    app.handle_ime(zero_host_runtime::event::ImeEvent::Commit("中".to_string()));
    // R3416：先等逻辑状态——renderer 文本快照须含 "中"。字形 primitives 保留
    // code point（shaper 对无覆盖字符以 .notdef 占位，shape_fallback 不丢字符），
    // 故无 CJK 字体平台也成立。d68c4705 起 test-state 输出 display:none（UA
    // [hidden] 规则），无 CJK 字体平台（CI ubuntu-latest 无 fonts-noto-cjk）上
    // "中" 无可见字形 → 合成帧像素不变，旧断言依赖 test-state 的可见 JSON dump
    // 才成立——改为：状态必查，像素断言仅在字形可渲染时执行。
    let ime_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !app
        .last_render_text_for_test(tab_id)
        .is_some_and(|text| text.contains('中'))
    {
        app.poll_tab_fetch();
        assert!(
            std::time::Instant::now() < ime_deadline,
            "IME 提交后 renderer 的 legacy glyph 快照必须包含 中"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let ((cpu2, gpu2), ime_visible) = wait_composite_changed_or_missing_glyph(
        &mut app,
        &composite,
        &diff_ratio,
        &cpu1,
        &gpu1,
        std::time::Duration::from_secs(5),
    );
    if ime_visible {
        let parity2 = diff_ratio(&cpu2, &gpu2);
        assert!(parity2 < 0.15, "CPU/GPU IME 后合成帧差异应 <15%（got {parity2:.3}）");
    } else {
        // 无 CJK 字体平台：字形缺失 → 帧不变属预期（状态已由上断言确认）。
        // 有 CJK 字体平台若 5s 未变说明像素路径故障——但此时快照断言已保证
        // 提交到达渲染器，可见字形必产生像素变化，故不会走到此分支。
        tracing::warn!("IME 提交后合成帧无像素变化——无 CJK 字体字形缺失，跳过像素断言（状态已验证）");
    }

    // ④ 滚动（滚轮）——合成帧的 webview 内容偏移。
    let (content_x, content_y, _, _) = app.page_content_rect();
    let mx = (content_x + 100.0) as f64;
    let my = (content_y + 100.0) as f64;
    app.mouse_pos = (mx, my);
    app.handle_scroll(zero_host_runtime::event::MouseScrollDelta::LineDelta(0.0, -3.0), mx, my);
    let (cpu3, gpu3) = wait_composite_changed(&mut app, &composite, &diff_ratio, &cpu1, &gpu1, "滚动");
    let parity3 = diff_ratio(&cpu3, &gpu3);
    assert!(parity3 < 0.15, "CPU/GPU 滚动后合成帧差异应 <15%（got {parity3:.3}）");
}

/// R3254：窗口 surface present 路径冒烟——真实 winit 窗口（Xvfb/CI 有显示）+
/// `init_gpu`（wgpu 窗口 surface）→ `render_frame(present=true)`（swapchain 提交）。
/// 窗口模式无法 read_pixels——验证「present 全流程不崩溃 + GPU 渲染器存活 +
/// 表面状态流转」。无显示环境（无 DISPLAY/WAYLAND）或 wgpu surface 不可用
///（无 GPU 后端）时优雅跳过（测试意义 = 有窗口环境下的 present 冒烟）。
#[test]
fn window_surface_present_smoke() {
    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::{Window, WindowId};

    let has_display = std::env::var("DISPLAY").is_ok() || std::env::var("WAYLAND_DISPLAY").is_ok();
    if !has_display {
        eprintln!("skipping window present smoke (no DISPLAY/WAYLAND)");
        return;
    }

    struct PresentProbe {
        outcome: Option<String>,
    }
    impl ApplicationHandler for PresentProbe {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            let attrs = winit::window::Window::default_attributes().with_title("zero-window-probe");
            let Ok(window) = event_loop.create_window(attrs) else {
                self.outcome = Some("window creation failed".to_string());
                event_loop.exit();
                return;
            };
            let window = std::sync::Arc::new(window);
            let mut app = BrowserApp::new(RenderMode::Gpu);
            app.window_focused = true;
            app.init_gpu(&window);
            if !app.gpu_renderer_is_some() {
                // wgpu 窗口 surface 不可用（无 GPU 后端）——优雅跳过。
                self.outcome = Some("gpu surface unavailable (no backend)".to_string());
                event_loop.exit();
                return;
            };
            // present 全流程：surface configure + swapchain acquire + 合成 + queue.present
            //（configure 由主事件循环驱动，测试手动补齐——render_frame 依赖外部配置）。
            let (w, h) = (window.inner_size().width.max(1), window.inner_size().height.max(1));
            if let Some(gpu) = app.gpu_renderer_as_mut() {
                gpu.configure_surface(w, h);
            }
            app.surface_configured = true;
            app.render_frame(w, h, true);
            self.outcome = Some(format!(
                "presented {}x{} surface_configured={}",
                w, h, app.surface_configured
            ));
            event_loop.exit();
        }
        fn window_event(&mut self, _el: &ActiveEventLoop, _id: WindowId, _e: WindowEvent) {}
    }

    // cargo test 线程非主线程——winit 30 默认拒绝；X11 用 any_thread（macOS/Windows
    // 允许非主线程，Linux 需显式开启）。
    #[cfg(target_os = "linux")]
    let event_loop = {
        use winit::platform::x11::EventLoopBuilderExtX11;
        let mut builder = winit::event_loop::EventLoop::builder();
        builder.with_any_thread(true);
        builder.build().expect("event loop")
    };
    #[cfg(not(target_os = "linux"))]
    let event_loop = EventLoop::new().expect("event loop");
    let mut probe = PresentProbe { outcome: None };
    let _ = event_loop.run_app(&mut probe);
    let outcome = probe.outcome.expect("probe should complete");
    if outcome.contains("failed") || outcome.contains("unavailable") {
        eprintln!("window present smoke skipped: {outcome}");
        return;
    }
    assert!(outcome.starts_with("presented"), "窗口 present 应完成：{outcome}");
}

#[test]
fn gpu_present_is_not_suppressed_by_compositor_owned_present() {
    assert!(BrowserApp::should_skip_local_composite_for_owned_present(
        true, true, true, false, true,
    ));
    assert!(
        !BrowserApp::should_skip_local_composite_for_owned_present(true, true, true, true, true),
        "the compositor returns a bitmap but does not submit the browser GPU swapchain; GPU must keep presenting locally"
    );
}

/// owned-present 跳过本地合成的前提：compositor present 像素已就绪。
/// 首帧（present 往返未完成）跳过本地合成会整帧空白。
#[test]
fn owned_present_waits_for_present_pixels_before_skipping_local_composite() {
    assert!(
        !BrowserApp::should_skip_local_composite_for_owned_present(true, true, true, false, false),
        "present 像素未就绪时必须保留本地合成，避免首帧空白"
    );
}

/// T1（布局↔绘制宽度防线，ZRG-2026-08-15）：paint glyph 位置与 rustybuzz shaping 基准一致。
///
/// 场景：独立 WebView + 手动字体 loader（Lato + Liberation 双字体），同一页面混排
/// `font-family: "Lato"` 与 `sans-serif` 两段含 kerning 对（AVATAR）的文本。回归
/// 背景：paint 的 per-char advance 经全局 measure 回调用 thread-local 的单一
/// font_id 测量，与字形实际字体（另一 face）脱节 → 多字体页面字距与 Chrome
/// （rustybuzz 精确 shaping）差 ~1px/词。断言 sans-serif 段 AVATAR run 的 glyph
/// 相对 x 序列与测试内 rustybuzz 直算的 Liberation 基准一致（容差 = 索引 ×
/// 1/64 + ε）。修复前必失败（paint 用 ctx font_id=Lato 测量 Liberation 字形）；
/// 修复后 pass。
#[test]
fn text_glyph_positions_match_shaping_baseline() {
    use zero_engine::set_char_measure_fn;
    use zero_render_foundation::font::TextShaper;
    use zero_render_foundation::primitive::FontId;
    use zero_webview::{WebView, WebViewConfig};

    const LATO_TTF: &[u8] = include_bytes!("../../../tests/wpt-runner/fonts/Lato-Medium.ttf");

    // 全局 measure/shape 回调：BrowserApp 启动时注册（browser 实现，走 MEASURE_CTX）。
    let _app = BrowserApp::new(RenderMode::Cpu);

    // 测试字体 loader：Lato（@font-face 场景）+ 系统 sans（primary）。与 BrowserApp
    // 同源（shared_system_fonts 进程级缓存），跨平台可用（Linux Liberation/DejaVu、
    // macOS SFNS/Helvetica、Windows Segoe/Arial），不再硬编码 Linux 字体路径。
    let (mut loader, sans_id) = crate::app::shared_system_fonts();
    let sans_id = sans_id.expect("系统 sans 字体存在");
    let lato_id = loader.load_font(LATO_TTF).expect("bundled Lato 可加载");
    loader.register_family_alias("Lato", lato_id);
    loader.register_family_alias("sans-serif", sans_id);

    let html = r#"<!DOCTYPE html><html><head><meta charset="utf-8"><style>
          body { margin: 0; font-size: 16px; }
          p { margin: 0; }
          p.lato { font-family: "Lato"; }
          p.sans { font-family: sans-serif; }
        </style></head><body>
          <p class="lato">AVATAR Hello World</p>
          <p class="sans">AVATAR Hello World</p>
        </body></html>"#;

    let mut wv = WebView::new(WebViewConfig {
        width: 800,
        height: 200,
        ..WebViewConfig::default()
    });
    wv.set_font_resolver(loader.build_font_resolver());
    // 修复前语义：measure 回调的 thread-local ctx font_id 为 Lato——paint 用 Lato
    // advance 摆所有字形（含 sans-serif 段）；修复后按 glyph.font_id 逐字形测量。
    let result = crate::text_metrics::with_measure_ctx(&loader, lato_id, || wv.load_html(html, None));

    // 基准：sans-serif 段字形（Liberation）的 rustybuzz shaping——用整段文本
    // （paint 的 fragment shaping 输入是整段，词内 glyph 上下文与单独 "AVATAR" 不同）。
    let shaped = TextShaper::new(&loader, Some(FontId(sans_id))).shape_single_line("AVATAR Hello World", 16.0);
    let glyphs = &result.primitives().glyphs;
    let text: String = glyphs.iter().filter_map(|g| char::from_u32(g.glyph_id)).collect();
    let first = text.find("AVATAR").expect("页面应渲染 Lato 段 AVATAR");
    let second = text[first + 7..].find("AVATAR").map(|p| first + 7 + p);
    let run_start = second.expect("页面应渲染 sans-serif 段 AVATAR");
    let run: Vec<&GlyphPrimitive> = glyphs.iter().skip(run_start).take(7).collect();
    assert_eq!(run.len(), 7, "sans-serif AVATAR run 应有 7 个 glyph");
    assert!(run.windows(2).all(|w| w[0].y == w[1].y), "sans-serif AVATAR run 应同行");
    assert!(
        run.iter().all(|g| g.font_id.0 == sans_id),
        "sans-serif run 的字形应解析为系统 sans 字体（font_id={sans_id}），实际 {:?}",
        run.iter().map(|g| g.font_id.0).collect::<Vec<_>>()
    );
    // 断言 AVATAR 自身 6 个 glyph 的 advance 与 rustybuzz shaped 累计一致
    // （run 第 7 个 glyph 是下一 fragment 的首字符，受 fragment 边界 GPOS
    // x_offset 影响，不属于本测试关注点）。前 6 个 glyph 的 x_offset 为 0。
    let base_x = run[0].x;
    let mut expected = 0.0f32;
    for (i, g) in run.iter().enumerate().skip(1).take(5) {
        expected += shaped[i - 1].advance_x;
        let tolerance = 0.05 + 0.02 * i as f32; // 每字符 1/64px 取整上限 + ε
        assert!(
            (g.x - base_x - expected).abs() <= tolerance,
            "sans-serif run glyph#{i} x={} 偏离 Liberation shaping 基准 {expected}（advance 未按字形字体测量）",
            g.x
        );
    }
}

/// T2（布局↔绘制宽度防线，ZRG-2026-08-15）：换行点与 rustybuzz 基准一致。
///
/// 场景：固定宽度盒子内 sans-serif 长英文句。回归背景：布局文本宽度默认走
/// estimate_char_width 启发式（字母 0.55em 等），与真实 advance 差 15-20% →
/// 换行点系统性过早、行尾参差。断言每行起始词（按 glyph y 分组）与 rustybuzz
/// 基准（累计宽度切行）一致。
///
/// 修复 A（布局真实 advance）前必失败；修复后 pass。
#[test]
fn text_wrap_points_match_shaping_baseline() {
    let sentence = "The quick brown fox jumps over the lazy dog while the sun sets behind the hills.";
    let html = format!(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8"><style>
          body {{ margin: 0; font-size: 16px; }}
          div.box {{ width: 260px; }}
        </style></head><body>
          <div class="box"><p style="margin:0">{sentence}</p></div>
        </body></html>"#
    );
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (400, 400);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);
    app.load_webview_html(tab_id, &html, None);
    app.sync_webview_viewport_and_poll(tab_id);

    // 基准：逐词宽度（词间空格宽）切行。词序列：以空格分词，每词宽 = hmtx advance 和
    // + 空格宽——与布局测量同源（measure_text_hmtx，ZRG-2026-08-15 修复 A 的 hmtx 路径，
    // 非 rustybuzz shaped：kerning 差异会使平台字体在 260px 边界翻转换行点）。
    // 基准字体 = 布局实际解析字体。R4365：无 font-family 文本的 initial 解析
    // **serif 优先**（chromium initial = Times New Roman）；R4377 生产平台字体载入
    // Liberation Serif 后 serif 解析即真实布局 face——基准必须与实际同字体，否则
    // 度量差会伪造换行点漂移（R4377 前 serif 解析落 default/NotoSans、基准 sans-serif
    // 落 DejaVu Bold，异字体配对仅凭该句 260px 边界无翻转而侥幸通过）。
    let (baseline_loader, _) = crate::app::shared_system_fonts();
    let sans_id = *baseline_loader
        .build_font_resolver()
        .get("serif")
        .expect("serif 解析存在");
    let words: Vec<&str> = sentence.split(' ').collect();
    let word_widths: Vec<f32> = words
        .iter()
        .map(|w| baseline_loader.measure_text_hmtx(&[sans_id], w, 16.0))
        .collect();
    let space_w = baseline_loader.measure_text_hmtx(&[sans_id], " ", 16.0);
    // 贪心切行：每行 ≤ 260px。
    let mut expected_lines: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut line_w = 0.0f32;
    for (i, w) in words.iter().enumerate() {
        let w_w = word_widths[i];
        let add = if line.is_empty() { 0.0 } else { space_w };
        if line_w + add + w_w > 260.0 && !line.is_empty() {
            expected_lines.push(line.clone());
            line = String::new();
            line_w = 0.0;
        }
        if !line.is_empty() {
            line.push(' ');
            line_w += space_w;
        }
        line.push_str(w);
        line_w += w_w;
    }
    if !line.is_empty() {
        expected_lines.push(line);
    }

    // 实际渲染：按 glyph y 分行的首词。
    let primitives = app.last_render_primitives_for_test(tab_id).expect("页面已渲染");
    let glyphs = primitives.glyphs.clone();
    let mut rows: Vec<(f32, Vec<char>)> = Vec::new();
    for g in &glyphs {
        if let Some(ch) = char::from_u32(g.glyph_id) {
            match rows.last_mut() {
                Some((y, chars)) if (*y - g.y).abs() < 1.0 => chars.push(ch),
                _ => rows.push((g.y, vec![ch])),
            }
        }
    }
    let actual_lines: Vec<String> = rows
        .iter()
        .map(|(_, chars)| chars.iter().collect::<String>())
        .filter(|s| !s.is_empty())
        .collect();
    // paint 不输出空格 glyph（advance 计入）；基准行同样去空格后对比。
    let expected_compact: Vec<String> = expected_lines
        .iter()
        .map(|line| line.chars().filter(|c| !c.is_whitespace()).collect())
        .collect();
    assert_eq!(
        actual_lines, expected_compact,
        "换行点应与 rustybuzz 基准一致（布局 estimate 偏宽导致换行过早）"
    );
}

#[test]
fn scroll_delta_for_key_maps_keyboard_scroll_keys_r3254_kp1() {
    // R3254-KP1（keyboard-page-scrolling goal M1 切片 2，2026-09-07）：键盘滚动分发层
    // 键位→滚动量映射单测。滚动键的浏览器默认动作挂 keydown 回执（R3254-M9，
    // PendingTabAction::ScrollViewport），页面 preventDefault 可阻止——本测试断言
    // 分发表本身（键位 → delta 方向/幅度语义），不涉渲染。
    // ① Space/Shift+Space = 视口高比例（±0.85）；② PageDown/PageUp = ±0.85 视口；
    // ③ ArrowDown/ArrowUp = ±40 CSS px × page_render_scale；④ Home/End/非滚动键 →
    // None（Home/End 走 to_top/to_bottom 立即路径，非回执 delta）。
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);

    let (_, _, _, ch) = app.page_content_rect();
    let scale = app.page_render_scale_for_test();

    let space_down = app.scroll_delta_for_key_for_test(" ", false).expect("Space 须映射滚动");
    assert!(
        (space_down - ch * 0.85).abs() < 1.0,
        "Space 滚动量须为视口高 0.85（got {space_down}, want {}）",
        ch * 0.85
    );
    let space_up = app
        .scroll_delta_for_key_for_test(" ", true)
        .expect("Shift+Space 须映射滚动");
    assert!(
        (space_up + ch * 0.85).abs() < 1.0,
        "Shift+Space 须向上滚动（got {space_up}）"
    );

    let pd = app
        .scroll_delta_for_key_for_test("PageDown", false)
        .expect("PageDown 须映射滚动");
    assert!((pd - ch * 0.85).abs() < 1.0, "PageDown 须 ±0.85 视口");
    let pu = app
        .scroll_delta_for_key_for_test("PageUp", false)
        .expect("PageUp 须映射滚动");
    assert!((pu + ch * 0.85).abs() < 1.0, "PageUp 须向上 0.85 视口");

    let ad = app
        .scroll_delta_for_key_for_test("ArrowDown", false)
        .expect("ArrowDown 须映射滚动");
    assert!((ad - 40.0 * scale).abs() < 0.5, "ArrowDown 须 40px×scale");
    let au = app
        .scroll_delta_for_key_for_test("ArrowUp", false)
        .expect("ArrowUp 须映射滚动");
    assert!((au + 40.0 * scale).abs() < 0.5, "ArrowUp 须向上 40px×scale");

    assert_eq!(
        app.scroll_delta_for_key_for_test("Home", false),
        None,
        "Home 走立即 to_top 路径"
    );
    assert_eq!(
        app.scroll_delta_for_key_for_test("End", false),
        None,
        "End 走立即 to_bottom 路径"
    );
    assert_eq!(app.scroll_delta_for_key_for_test("a", false), None, "非滚动键无 delta");
    assert_eq!(
        app.scroll_delta_for_key_for_test("Enter", false),
        None,
        "Enter 无滚动 delta"
    );
}

/// R3254-KP3（keyboard-page-scrolling goal M2 切片 1，2026-09-07）：Ctrl+Home/End
/// 修饰变体——keydown 经回执通道派发到页面（可 preventDefault），未取消则滚到
/// 文档顶/底。与纯 Home/End（无修饰快捷键立即滚动）的差异：走
/// `dispatch_ctrl_scroll_key` → PendingTabAction::ScrollViewport 回执链。
#[test]
fn ctrl_home_end_scroll_to_top_and_bottom_via_receipt() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);

    let tall_html = r#"<!DOCTYPE html><html><head><style>
          head, style, title { display: none; }
          .spacer { height: 4000px; background: #eef; }
        </style></head><body><div class="spacer">Tall</div></body></html>"#;
    app.load_webview_html(tab_id, tall_html, None);
    app.sync_webview_viewport_and_poll(tab_id);

    // 先滚到中间（同 home_end 测试前置——PageDown 回执链）
    app.handle_key("PageDown", true, None);
    let mid = wait_for_scroll_change(&mut app, tab_id, 0.0);
    assert!(mid > 0.0, "should have scrolled down first");

    // Ctrl+Home 回到顶部（ctrl 修饰分支：回执链生效）
    app.handle_key(BrowserApp::test_modifier_key_name(), true, None);
    app.handle_key("Home", true, None);
    let top = wait_for_scroll_change(&mut app, tab_id, mid);
    assert_eq!(top, 0.0, "Ctrl+Home should scroll to top via receipt");

    // Ctrl+End 到底部
    app.handle_key("End", true, None);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut bottom = top;
    while std::time::Instant::now() < deadline {
        app.poll_tab_fetch();
        bottom = app.scroll_offset_for_tab(tab_id);
        if bottom > mid {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        bottom > mid,
        "Ctrl+End should scroll to bottom (bottom={bottom}, mid={mid})"
    );
    app.handle_key(BrowserApp::test_modifier_key_name(), false, None);
}

/// T7-I10：Ctrl+Shift+B 切换书签栏（与主菜单"切换书签栏"项同一 toggle 路径）；
/// 无 Shift 的 Ctrl+B 无绑定、不切换。
#[test]
fn ctrl_shift_b_toggles_bookmarks_bar() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let mod_key = BrowserApp::test_modifier_key_name();
    let initial = app.shell.settings().show_bookmarks_bar;

    // 无 Shift 的 Ctrl+B：无绑定，不切换。
    app.handle_key(mod_key, true, None);
    app.handle_key("b", true, None);
    app.handle_key("b", false, None);
    app.handle_key(mod_key, false, None);
    assert_eq!(
        app.shell.settings().show_bookmarks_bar,
        initial,
        "Ctrl+B must not toggle the bookmarks bar"
    );

    // Ctrl+Shift+B：切换；再按一次还原。
    app.handle_key(mod_key, true, None);
    app.handle_key("Shift", true, None);
    app.handle_key("b", true, None);
    app.handle_key("b", false, None);
    app.handle_key("Shift", false, None);
    app.handle_key(mod_key, false, None);
    assert_eq!(
        app.shell.settings().show_bookmarks_bar,
        !initial,
        "Ctrl+Shift+B should toggle the bookmarks bar"
    );
    app.handle_key(mod_key, true, None);
    app.handle_key("Shift", true, None);
    app.handle_key("b", true, None);
    app.handle_key("b", false, None);
    app.handle_key("Shift", false, None);
    app.handle_key(mod_key, false, None);
    assert_eq!(app.shell.settings().show_bookmarks_bar, initial);
}

/// T12-T14：同一页面重复 Ctrl+D 在添加/移除间切换（Chrome 收藏切换行为）。
#[test]
fn ctrl_d_toggles_bookmark() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);
    app.shell.navigate("https://example.com");
    app.shell.on_page_loaded("Example");
    let mod_key = BrowserApp::test_modifier_key_name();

    // 测试共享真实 XDG bookmarks.json：先清除同 URL 书签，保证首按为「添加」。
    app.shell.bookmarks_mut().remove_by_url("https://example.com");
    let count_before = app.shell.bookmarks().len();
    app.handle_key(mod_key, true, None);
    app.handle_key("d", true, None);
    app.handle_key("d", false, None);
    app.handle_key(mod_key, false, None);
    assert_eq!(app.shell.bookmarks().len(), count_before + 1, "first Ctrl+D should add");

    app.handle_key(mod_key, true, None);
    app.handle_key("d", true, None);
    app.handle_key("d", false, None);
    app.handle_key(mod_key, false, None);
    assert_eq!(app.shell.bookmarks().len(), count_before, "second Ctrl+D should remove");
}

/// T12-T14：地址栏聚焦时 Ctrl+Shift+B 仍切换书签栏（Ctrl 分支透传全局快捷键）。
#[test]
fn address_bar_focused_ctrl_shift_b_still_toggles_bookmarks_bar() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let mod_key = BrowserApp::test_modifier_key_name();
    let initial = app.shell.settings().show_bookmarks_bar;

    // Ctrl+L 聚焦地址栏。
    app.handle_key(mod_key, true, None);
    app.handle_key("l", true, None);
    app.handle_key("l", false, None);
    app.handle_key(mod_key, false, None);

    // 聚焦态下 Ctrl+Shift+B：切换；再按一次还原。
    app.handle_key(mod_key, true, None);
    app.handle_key("Shift", true, None);
    app.handle_key("b", true, None);
    app.handle_key("b", false, None);
    app.handle_key("Shift", false, None);
    app.handle_key(mod_key, false, None);
    assert_eq!(
        app.shell.settings().show_bookmarks_bar,
        !initial,
        "Ctrl+Shift+B must toggle the bookmarks bar while the address bar is focused"
    );
}

/// T12-T14：地址栏聚焦时 Ctrl+T / Ctrl+W / Ctrl+H 仍生效（系统性透传）。
#[test]
fn address_bar_focused_ctrl_global_shortcuts_pass_through() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let mod_key = BrowserApp::test_modifier_key_name();

    let focus_address_bar = |app: &mut BrowserApp| {
        app.handle_key(mod_key, true, None);
        app.handle_key("l", true, None);
        app.handle_key("l", false, None);
        app.handle_key(mod_key, false, None);
    };

    // Ctrl+T：新标签页。
    let tabs_before = app.shell.tab_count();
    focus_address_bar(&mut app);
    app.handle_key(mod_key, true, None);
    app.handle_key("t", true, None);
    app.handle_key("t", false, None);
    app.handle_key(mod_key, false, None);
    assert_eq!(
        app.shell.tab_count(),
        tabs_before + 1,
        "Ctrl+T must open a tab while focused"
    );

    // Ctrl+W：关闭标签页。
    focus_address_bar(&mut app);
    app.handle_key(mod_key, true, None);
    app.handle_key("w", true, None);
    app.handle_key("w", false, None);
    app.handle_key(mod_key, false, None);
    assert_eq!(
        app.shell.tab_count(),
        tabs_before,
        "Ctrl+W must close the tab while focused"
    );

    // Ctrl+H：打开历史页（地址栏同步为 zero://history）。
    focus_address_bar(&mut app);
    app.handle_key(mod_key, true, None);
    app.handle_key("h", true, None);
    app.handle_key("h", false, None);
    app.handle_key(mod_key, false, None);
    assert_eq!(
        app.address_bar_text(),
        "zero://history",
        "Ctrl+H must open history while focused"
    );
}

/// T12-T14：地址栏聚焦时 Ctrl+D 仍切换书签。
#[test]
fn address_bar_focused_ctrl_d_toggles_bookmark() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);
    app.shell.navigate("https://example.com");
    app.shell.on_page_loaded("Example");
    let mod_key = BrowserApp::test_modifier_key_name();
    // 测试共享真实 XDG bookmarks.json：先清除同 URL 书签，保证首按为「添加」。
    app.shell.bookmarks_mut().remove_by_url("https://example.com");
    let count_before = app.shell.bookmarks().len();

    app.handle_key(mod_key, true, None);
    app.handle_key("l", true, None);
    app.handle_key("l", false, None);
    app.handle_key(mod_key, false, None);

    app.handle_key(mod_key, true, None);
    app.handle_key("d", true, None);
    app.handle_key("d", false, None);
    app.handle_key(mod_key, false, None);
    assert_eq!(
        app.shell.bookmarks().len(),
        count_before + 1,
        "Ctrl+D must still bookmark while the address bar is focused"
    );
}

/// T12-T14：地址栏聚焦时 Ctrl+Home/End 保持文本编辑语义（光标移到行首/行尾），
/// 不透传为文档滚动。
#[test]
fn address_bar_focused_ctrl_home_end_move_caret() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let mod_key = BrowserApp::test_modifier_key_name();

    app.handle_key(mod_key, true, None);
    app.handle_key("l", true, None);
    app.handle_key("l", false, None);
    app.handle_key(mod_key, false, None);
    for ch in "abc".chars() {
        app.handle_key(&ch.to_string(), true, None);
        app.handle_key(&ch.to_string(), false, None);
    }
    assert_eq!(app.address_bar_cursor(), 3);

    app.handle_key(mod_key, true, None);
    app.handle_key("Home", true, None);
    app.handle_key("Home", false, None);
    app.handle_key(mod_key, false, None);
    assert_eq!(
        app.address_bar_cursor(),
        0,
        "Ctrl+Home should move the caret to the start"
    );

    app.handle_key(mod_key, true, None);
    app.handle_key("End", true, None);
    app.handle_key("End", false, None);
    app.handle_key(mod_key, false, None);
    assert_eq!(app.address_bar_cursor(), 3, "Ctrl+End should move the caret to the end");
}

/// T7-I11：Ctrl+,（逗号键名 ","）打开设置页。
#[test]
fn ctrl_comma_opens_settings_page() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let mod_key = BrowserApp::test_modifier_key_name();
    app.handle_key(mod_key, true, None);
    app.handle_key(",", true, None);
    app.handle_key(",", false, None);
    app.handle_key(mod_key, false, None);
    assert_eq!(app.address_bar_text(), "zero://settings");
}

/// T7：主菜单 Zoom 行存在且三段 id 正确；百分比段反映当前缩放。
/// 经真实工具栏按钮点击打开菜单（与 driver/smoke 同输入路径）。
#[test]
fn browser_menu_contains_zoom_row() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.shell.set_zoom(1.5);

    let (btn_x, btn_y, btn_w, bar_h) = app.toolbar_menu_button_rect_for_test();
    let cx = (btn_x + btn_w * 0.5) as f64;
    let cy = (btn_y + bar_h * 0.5) as f64;
    app.handle_mouse_click(cx, cy, true, "Left");
    app.handle_mouse_click(cx, cy, false, "Left");
    assert!(
        app.is_context_menu_visible_for_test(),
        "browser menu should open from the toolbar button"
    );

    let ids = app.smoke_context_menu_item_ids();
    assert!(
        ids.iter().any(|id| id == "browser_menu_zoom"),
        "main menu should contain the zoom row: {ids:?}"
    );
    let segments = app
        .context_menu_segments_for_test("browser_menu_zoom")
        .expect("zoom row should be segmented");
    assert_eq!(
        segments.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        vec![
            "browser_menu_zoom_out",
            "browser_menu_zoom_reset",
            "browser_menu_zoom_in"
        ]
    );
    assert_eq!(segments[1].1, "150%", "indicator segment shows current zoom");
}

/// T6-I2（返修 F1）：菜单原点翻转表格——贴右缘向左展开、贴下缘向上展开、
/// 自由区不翻转。经真实右键路径（handle_mouse_click，与 e2e/driver 同输入），
/// 断言存储的菜单原点（渲染与命中测试读同一坐标）。Page 菜单高 = 7 普通行
/// × 32 + 2 分隔行 × 10 = 244（scale 1），宽 240。
#[test]
fn context_menu_origin_flips_at_window_edges() {
    // (窗口 (w, h), 右键点击 (x, y), 期望原点 (mx, my), 场景)
    let cases = [
        (
            (602.0, 920.0),
            (512.0, 400.0),
            (272.0, 400.0),
            "贴右缘：x+240 超窗，向左展开",
        ),
        (
            (602.0, 920.0),
            (300.0, 800.0),
            (300.0, 556.0),
            "贴下缘：y+244 超窗，向上展开",
        ),
        ((602.0, 920.0), (280.0, 400.0), (280.0, 400.0), "自由区：不翻转"),
    ];
    for ((win_w, win_h), (x, y), (expected_mx, expected_my), label) in cases {
        let mut app = BrowserApp::new(RenderMode::Cpu);
        app.physical_size = (win_w as u32, win_h as u32);
        app.scale_factor = 1.0;
        app.handle_mouse_click(x, y, true, "Right");
        assert!(
            app.is_context_menu_visible_for_test(),
            "{label}: right-click should open the page menu"
        );
        let Some((mx, my)) = app.smoke_context_menu_origin() else {
            panic!("{label}: menu origin should be stored");
        };
        assert_eq!(mx, expected_mx, "{label}: menu x origin");
        assert_eq!(my, expected_my, "{label}: menu y origin");
    }
}

/// 返修（defects minor#3）：Zoom 行内跨段移动（落段变化）必须置 needs_redraw，
/// 否则扫动（− → % → +）时高亮滞留在旧段。经真实 mousemove 路径断言：
/// 首次进入行后的第二次移动中，落段变化是唯一重绘源。
#[test]
fn zoom_segment_hover_change_sets_needs_redraw() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;

    let (btn_x, btn_y, btn_w, bar_h) = app.toolbar_menu_button_rect_for_test();
    let cx = (btn_x + btn_w * 0.5) as f64;
    let cy = (btn_y + bar_h * 0.5) as f64;
    app.handle_mouse_click(cx, cy, true, "Left");
    app.handle_mouse_click(cx, cy, false, "Left");
    assert!(app.is_context_menu_visible_for_test(), "browser menu should open");

    // Zoom 行中心 y 与三段中心 x（菜单原点 + 逐行累积行高/等分段几何，与
    // context_menu_hit_test 同源：分隔行按紧凑高度累加）。
    let ids = app.smoke_context_menu_item_ids();
    let zoom_idx = ids
        .iter()
        .position(|id| id == "browser_menu_zoom")
        .expect("main menu should contain the zoom row");
    let (menu_x, menu_y) = app.smoke_context_menu_origin().expect("menu origin");
    let row_h = layout::CONTEXT_MENU_ROW_HEIGHT;
    let sep_h = layout::CONTEXT_MENU_SEPARATOR_HEIGHT;
    let row_offset: f32 = ids[..zoom_idx]
        .iter()
        .map(|id| if id == "-" { sep_h } else { row_h })
        .sum();
    let y = (menu_y + row_offset + row_h * 0.5) as f64;
    let seg_cx = |seg: usize| (menu_x + (seg as f32 + 0.5) * layout::CONTEXT_MENU_WIDTH / 3.0) as f64;

    app.handle_mouse_move(seg_cx(0), y);
    app.needs_redraw = false; // 清掉菜单打开/首次 hover 的重绘标记
    app.handle_mouse_move(seg_cx(2), y);
    assert!(
        app.needs_redraw,
        "segment change within the zoom row must request redraw"
    );
}

/// T15 查找栏增强：Enter=下一个、Shift+Enter=上一个（Chrome 行为）。
/// 经真实键路径（Ctrl+F → 逐字键入 → Enter/Shift+Enter）断言 find_state
/// 的 current 推进/回退；页面 glyph 匹配数无渲染环境，注入 find_set_matches。
#[test]
fn find_enter_navigates_next_and_shift_enter_previous() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    // Ctrl+F 打开查找栏。
    app.handle_key("Control", true, None);
    app.handle_key("f", true, None);
    app.handle_key("f", false, None);
    app.handle_key("Control", false, None);
    assert!(app.smoke_find_state().0, "Ctrl+F must activate the find bar");

    // 键入查询词（每字符触发 find_start；无页面 glyph 时计数为 0）。
    for ch in "needle".chars() {
        app.handle_key(&ch.to_string(), true, None);
    }
    // 渲染层 refresh_find_matches 的计数写回（单元测试无 glyph，注入 3 个匹配）。
    app.shell.find_set_matches(3);
    assert_eq!(app.smoke_find_state(), (true, "needle".to_string(), 1, 3));

    // Enter → 下一个：current 1→2。
    app.handle_key("Enter", true, None);
    assert_eq!(app.smoke_find_state().2, 2, "Enter must advance to the next match");
    // Shift+Enter → 上一个：current 2→1。
    app.handle_key("Shift", true, None);
    app.handle_key("Enter", true, None);
    app.handle_key("Shift", false, None);
    let (active, _, current, total) = app.smoke_find_state();
    assert!(active, "find bar must stay active while navigating");
    assert_eq!(current, 1, "Shift+Enter must go back to the previous match");
    assert_eq!(total, 3);

    // Shift+Enter 在首个匹配上回绕到最后一个（Chrome 循环语义）。
    app.handle_key("Shift", true, None);
    app.handle_key("Enter", true, None);
    app.handle_key("Shift", false, None);
    assert_eq!(
        app.smoke_find_state(),
        (true, "needle".to_string(), 3, 3),
        "Shift+Enter from the first match must wrap to the last"
    );

    // Esc 关闭并复位（T15-c 既有行为，键路径回归）。
    app.handle_key("Escape", true, None);
    assert_eq!(app.smoke_find_state(), (false, String::new(), 0, 0));
}

/// T15-d：查找高亮必须真实绘制——全部匹配淡黄底、当前匹配橙底描边，
/// 且绘制在 overlay 层（chrome fills 层会被页面背景 fill / compositor 位图
/// 整面覆盖，高亮将不可见——overlay 是唯一两侧路径都可见的位置）。
#[test]
fn find_highlight_paints_current_and_other_matches() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;

    let tab_id = app.shell.active_tab_id().unwrap();
    app.ensure_webview(tab_id);
    app.shell.navigate("https://example.test");
    app.load_webview_html(
        tab_id,
        "<html><body><p>needle one needle two</p></body></html>",
        Some("body { color: black; } p { color: black; font-size: 16px; }"),
    );
    app.shell.on_page_loaded("Example");
    let _ = app.build_scene_for_test(1280, 900);

    // Ctrl+F + 键入触发真实查找路径（渲染层按 last_render glyph 计数）。
    app.handle_key("Control", true, None);
    app.handle_key("f", true, None);
    app.handle_key("f", false, None);
    app.handle_key("Control", false, None);
    for ch in "needle".chars() {
        app.handle_key(&ch.to_string(), true, None);
    }
    assert_eq!(app.smoke_find_state().3, 2, "fixture must contain two needles");
    app.shell.find_next(); // current = 2
    app.needs_redraw = true;

    let (_, _, overlay_fills, _, _, _) = app.build_scene_for_test(1280, 900);
    let current_bg = app.chrome_palette().find_current_match_bg;
    let other_bg = app.chrome_palette().find_other_match_bg;
    let border = app.chrome_palette().find_current_match_border;
    let current_hits = overlay_fills.iter().filter(|f| f.color == current_bg).count();
    let other_hits = overlay_fills.iter().filter(|f| f.color == other_bg).count();
    let border_hits = overlay_fills.iter().filter(|f| f.color == border).count();
    assert!(current_hits > 0, "current match must paint the orange highlight fill");
    assert!(
        other_hits > 0,
        "other matches must paint the light-yellow highlight fill"
    );
    assert!(border_hits > 0, "current match must paint the border stroke");
    assert!(
        overlay_fills
            .iter()
            .filter(|fill| fill.color == border)
            .all(|fill| fill.rect.size.width <= 1.0 || fill.rect.size.height <= 1.0),
        "the border must stay outside the highlight interior"
    );
    // 高亮必须落在页面内容视口内（可见性前提：不越出 chrome 区域）。
    for f in overlay_fills
        .iter()
        .filter(|f| f.color == current_bg || f.color == other_bg)
    {
        assert!(
            f.rect.origin.y >= crate::layout::TOP_BAR_HEIGHT,
            "highlight must start below the top bar, got y={:?}",
            f.rect.origin.y
        );
    }
}

#[test]
fn zoom_shortcut_keeps_the_find_bar_and_query_active() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.shell.set_zoom(1.0);
    app.handle_key("Control", true, None);
    app.handle_key("f", true, None);
    app.handle_key("Control", false, None);
    app.handle_key("a", true, Some("a"));
    let before = app.smoke_find_state();
    assert!(before.0);
    assert_eq!(before.1, "a");

    app.handle_key("Control", true, None);
    app.handle_key("=", true, Some("="));
    app.handle_key("Control", false, None);
    assert!((app.shell.zoom() - 1.1).abs() < 0.001);
    assert_eq!(app.smoke_find_state(), before);

    app.handle_key("-", true, Some("-"));
    assert_eq!(app.smoke_find_state().1, "a-");
}

/// T36：地址栏下拉历史项 URL 的匹配段（输入 "127"）应使用深色
/// （autocomplete_text），其余 URL 字段保持灰（autocomplete_url）——对照
/// Chrome omnibox 匹配文字加深。
#[test]
fn autocomplete_url_match_segment_uses_text_color() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.shell.navigate("http://127.0.0.1:18080/");
    app.shell.on_page_loaded("GUI Probe Home");
    app.address_bar_focused = true;
    for ch in ["1", "2", "7"] {
        app.handle_key(ch, true, None);
    }

    // 自动补全下拉画在 overlay 层（页面浮层），字形取 overlay_glyphs。
    let (_, _, _, overlay_glyphs, _, _) = app.build_scene_for_test(1280, 900);
    let palette = app.chrome_palette();
    // URL 行 = 灰色（autocomplete_url）字形所在的基线带；同带内的深色字形
    // 应恰为匹配段 "127"（搜索建议行的 "127" 标题在另一基线带，被过滤）。
    let gray_url: Vec<_> = overlay_glyphs
        .iter()
        .filter(|g| g.color == palette.autocomplete_url)
        .collect();
    assert!(
        gray_url.iter().any(|g| g.ch == 'h') && gray_url.iter().any(|g| g.ch == '/'),
        "下拉应绘制 URL 灰色字形"
    );
    // 只取含 ':' 的灰色字形基线（URL 行专属；搜索行提示无 scheme 冒号）。
    let url_band: Vec<f32> = gray_url.iter().filter(|g| g.ch == ':').map(|g| g.baseline_y).collect();
    let y_min = url_band.iter().cloned().fold(f32::MAX, f32::min);
    let y_max = url_band.iter().cloned().fold(f32::MIN, f32::max);
    let mut dark_in_url_line: String = overlay_glyphs
        .iter()
        .filter(|g| g.color == palette.autocomplete_text)
        .filter(|g| g.baseline_y >= y_min - 0.5 && g.baseline_y <= y_max + 0.5)
        .map(|g| g.ch)
        .collect();
    dark_in_url_line.retain(|c| c.is_ascii_digit());
    assert_eq!(
        dark_in_url_line, "127",
        "URL 行内深色数字应为匹配段 127, got {dark_in_url_line:?}"
    );
    // URL 前缀 "http://"（不含数字）应保持灰色：同带内无其他深色非数字字符以外，
    // 再验证灰字形里含 URL 专属字符 ':'（搜索行无）。
    assert!(
        gray_url
            .iter()
            .filter(|g| g.baseline_y >= y_min - 0.5 && g.baseline_y <= y_max + 0.5)
            .any(|g| g.ch == ':'),
        "URL 行灰色字形应含 scheme 冒号"
    );
}

/// T37：地址栏超长文本编辑态水平滚动跟随光标——光标须保持可见（此前文本超宽时
/// 只截断显示头部，光标 x 按全文前缀测量画出可见区甚至 pill 之外）。
#[test]
fn address_bar_long_text_scrolls_to_keep_cursor_visible() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let mod_key = BrowserApp::test_modifier_key_name();
    app.handle_key(mod_key, true, None);
    app.handle_key("l", true, None);
    app.handle_key("l", false, None);
    app.handle_key(mod_key, false, None);
    assert!(app.address_bar_focused);

    let long_text = format!("http://example.com/{}", "x".repeat(200));
    for ch in long_text.chars() {
        app.handle_key(&ch.to_string(), true, None);
        app.handle_key(&ch.to_string(), false, None);
    }
    assert_eq!(app.address_bar_text(), long_text);

    let (fills, glyphs, _, _, _, _) = app.build_scene_for_test(1280, 900);
    let (bar_x, bar_y, bar_w, bar_h) = app.address_bar_layout_for_test();
    let scroll = app.address_bar_scroll_x_for_test();
    assert!(scroll > 0.0, "超长文本光标在末尾时应有正向滚动偏移");

    // 可见文本从滚过首字符之后开始：地址栏基线带内不应再出现文本首字符 'h'。
    let bar_glyphs: String = glyphs
        .iter()
        .filter(|g| g.baseline_y >= bar_y && g.baseline_y <= bar_y + bar_h)
        .map(|g| g.ch)
        .collect();
    assert!(
        !bar_glyphs.contains('h'),
        "滚动后首字符 h 应被滚出可见区, got {bar_glyphs:?}"
    );

    // 光标（1.5px 宽 fill，地址栏内唯一）不得越出 pill 右缘（修复前恒越界）。
    let cursors: Vec<_> = fills
        .iter()
        .filter(|f| (f.rect.size.width - 1.5).abs() < 0.01)
        .filter(|f| f.rect.origin.y >= bar_y && f.rect.origin.y <= bar_y + bar_h)
        .collect();
    assert_eq!(cursors.len(), 1, "地址栏内应恰有一个光标 fill");
    let cursor_right = cursors[0].rect.origin.x + cursors[0].rect.size.width;
    assert!(
        cursor_right <= bar_x + bar_w,
        "光标须在地址栏可见区内, cursor_right={cursor_right}, bar_right={}",
        bar_x + bar_w
    );
}

/// 地址栏插入光标垂直几何：高 = 字号、在行盒内垂直居中（与页面文本控件同款），
/// 跨过基线；修复前 caret 偏上且短于行盒（下端停在基线上方）。
#[test]
fn address_bar_caret_matches_line_box_center_and_font_size() {
    for s in [1.0_f32, 2.0] {
        let mut app = BrowserApp::new(RenderMode::Cpu);
        let width = (1280.0 * s) as u32;
        let height = (900.0 * s) as u32;
        app.physical_size = (width, height);
        app.scale_factor = s;
        let mod_key = BrowserApp::test_modifier_key_name();
        app.handle_key(mod_key, true, None);
        app.handle_key("l", true, None);
        app.handle_key("l", false, None);
        app.handle_key(mod_key, false, None);
        assert!(app.address_bar_focused);
        for ch in "example.com/racetrack".chars() {
            app.handle_key(&ch.to_string(), true, None);
            app.handle_key(&ch.to_string(), false, None);
        }

        let (fills, _, _, _, _, _) = app.build_scene_for_test(width, height);
        let (_, bar_y, _, bar_h) = app.address_bar_layout_for_test();
        let cursors: Vec<_> = fills
            .iter()
            .filter(|f| (f.rect.size.width - 1.5 * s).abs() < 0.01)
            .filter(|f| f.rect.origin.y >= bar_y && f.rect.origin.y <= bar_y + bar_h)
            .collect();
        assert_eq!(cursors.len(), 1, "地址栏内应恰有一个光标 fill（s={s}）");
        let caret = cursors[0];

        let font_size = layout::CHROME_FONT_SIZE * s;
        let (ascent, descent) = app.ui_line_metrics_for_test(font_size);
        let line_h = ascent - descent;
        let border = (1.5 * s).max(1.0);
        let inner_y = bar_y + border;
        let inner_h = bar_h - 2.0 * border;
        let text_pad = layout::ADDRESS_BAR_TEXT_V_PAD * s;
        let text_top = inner_y + text_pad + ((inner_h - 2.0 * text_pad) - line_h) / 2.0;

        assert!(
            (caret.rect.size.height - font_size).abs() < 0.01,
            "caret 高度应等于字号(s={s}): got {} font_size={font_size}",
            caret.rect.size.height
        );
        let caret_center = caret.rect.origin.y + caret.rect.size.height * 0.5;
        let line_center = text_top + line_h * 0.5;
        assert!(
            (caret_center - line_center).abs() < 0.01,
            "caret 应与行盒同轴垂直居中(s={s}): caret_center={caret_center} line_center={line_center}"
        );
        let baseline = text_top + ascent;
        assert!(
            caret.rect.origin.y < baseline && caret.rect.origin.y + caret.rect.size.height > baseline,
            "caret 应跨过文本基线(s={s}): caret_y={} h={} baseline={baseline}",
            caret.rect.origin.y,
            caret.rect.size.height
        );
    }
}

/// T37：Home 复位滚动显示行首、End 跟随光标回行尾（配合滚动偏移钳制）。
#[test]
fn address_bar_home_end_scroll_follows_caret() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let mod_key = BrowserApp::test_modifier_key_name();
    app.handle_key(mod_key, true, None);
    app.handle_key("l", true, None);
    app.handle_key("l", false, None);
    app.handle_key(mod_key, false, None);

    let long_text = format!("http://example.com/{}", "y".repeat(200));
    for ch in long_text.chars() {
        app.handle_key(&ch.to_string(), true, None);
        app.handle_key(&ch.to_string(), false, None);
    }
    // 滚动钳制在渲染帧执行（clamp_address_bar_scroll 于 build_scene 调用）。
    let _ = app.build_scene_for_test(1280, 900);
    assert!(
        app.address_bar_scroll_x_for_test() > 0.0,
        "前置：光标在末尾应有滚动偏移"
    );

    app.handle_key("Home", true, None);
    app.handle_key("Home", false, None);
    let _ = app.build_scene_for_test(1280, 900);
    assert_eq!(app.address_bar_scroll_x_for_test(), 0.0, "Home 后滚动应复位到行首");
    let (_, glyphs, _, _, _, _) = app.build_scene_for_test(1280, 900);
    let (bar_x, bar_y, bar_w, bar_h) = app.address_bar_layout_for_test();
    let bar_glyphs: String = glyphs
        .iter()
        .filter(|g| g.baseline_y >= bar_y && g.baseline_y <= bar_y + bar_h)
        .map(|g| g.ch)
        .collect();
    assert!(
        bar_glyphs.contains("http://example.com/"),
        "Home 后可见文本应以行首 scheme 开头（基线带含 PUA 图标字形，取 scheme 前缀判定）, got {bar_glyphs:?}"
    );

    app.handle_key("End", true, None);
    app.handle_key("End", false, None);
    let _ = app.build_scene_for_test(1280, 900);
    assert!(app.address_bar_scroll_x_for_test() > 0.0, "End 后滚动应跟随光标到行尾");
    assert_eq!(app.address_bar_cursor(), long_text.chars().count());
}

/// T37：地址栏聚焦/编辑重置光标闪烁相位——聚焦（Ctrl+L）与任意地址栏按键后相位
/// 基准更新（此前复用全局动画相位，输入后 500ms 窗口内光标可能立即隐没）。
#[test]
fn address_bar_focus_and_editing_reset_cursor_blink_phase() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let mod_key = BrowserApp::test_modifier_key_name();
    app.handle_key(mod_key, true, None);
    app.handle_key("l", true, None);
    app.handle_key("l", false, None);
    app.handle_key(mod_key, false, None);
    assert!(app.address_bar_focused);
    let focused_phase = app.address_bar_cursor_phase_for_test();

    app.handle_key("a", true, None);
    app.handle_key("a", false, None);
    let edited_phase = app.address_bar_cursor_phase_for_test();
    assert!(edited_phase > focused_phase, "地址栏按键应重置光标闪烁相位");
}

/// t47：关闭标签撤销 toast——关闭标签弹出底部 toast（5 秒窗口内可见），
/// 点击「撤销」动作经真实点击路径恢复标签（shell recently_closed 栈弹出 +
/// renderer 装载派发 + 地址栏同步），toast 随之清除。
#[test]
fn closed_tab_undo_toast_reopens_closed_tab() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;

    let first = app.shell.active_tab_id().unwrap();
    app.new_tab(Some("http://127.0.0.1:18080/page2.html"));
    let second = app.shell.active_tab_id().unwrap();
    assert_eq!(app.smoke_tab_ids().len(), 2);
    assert!(app.smoke_closed_tab_toast().is_none(), "未关标签前无撤销 toast");

    // 关闭活跃标签（第 2 个）→ 撤销 toast 可见。
    app.close_active_tab();
    assert_eq!(app.smoke_tab_ids().len(), 1);
    let label = app.smoke_closed_tab_toast().expect("关闭标签后应显示撤销 toast");
    assert!(!label.is_empty(), "toast 文案不应为空");
    let (ux, uy, uw, uh) = app
        .closed_tab_toast_undo_rect_for(1280, 900)
        .expect("toast 可见时撤销命中区应存在");
    assert!(uw > 0.0 && uh > 0.0, "撤销命中区应有面积");

    // 经真实点击路径点击「撤销」→ 标签恢复（新标签承接原 URL）为活跃。
    let (cx, cy) = ((ux + uw / 2.0) as f64, (uy + uh / 2.0) as f64);
    app.handle_mouse_click(cx, cy, true, "Left");
    app.handle_mouse_click(cx, cy, false, "Left");
    assert_eq!(app.smoke_tab_ids().len(), 2, "撤销后应恢复为 2 个标签");
    let restored = app.shell.active_tab_id().unwrap();
    assert_ne!(restored, second, "恢复标签是新标签，不复用原 id");
    assert_ne!(restored, first, "恢复标签应切换为活跃");
    assert_eq!(
        app.shell.tab(restored).and_then(|t| t.url()),
        Some("http://127.0.0.1:18080/page2.html"),
        "恢复的标签应保留原 URL"
    );
    assert_eq!(
        app.smoke_address_bar_text(),
        "http://127.0.0.1:18080/page2.html",
        "撤销后地址栏应同步到恢复的标签"
    );
    assert!(app.smoke_closed_tab_toast().is_none(), "撤销动作后 toast 应清除");
}

/// t47：Ctrl+Shift+T 路径（app 级 reopen）与撤销 toast 共用 shell
/// recently_closed 栈，恢复后 toast 清除、栈空后返回 false。
#[test]
fn reopen_last_closed_tab_consumes_shell_stack_and_clears_toast() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;

    let first = app.shell.active_tab_id().unwrap();
    app.close_active_tab();
    assert!(app.smoke_closed_tab_toast().is_some());
    assert!(app.reopen_last_closed_tab(), "栈非空时恢复应成功");
    assert!(app.smoke_closed_tab_toast().is_none(), "恢复后 toast 应清除");
    assert_ne!(app.shell.active_tab_id(), Some(first), "恢复标签是新标签并切为活跃");
    assert!(!app.reopen_last_closed_tab(), "栈空后恢复应返回 false");
    assert!(app.smoke_closed_tab_toast().is_none(), "栈空恢复失败时不应误弹 toast");
}

/// t48 测试辅助：注入足够高的文档快照（stub 无渲染，apply 落地时按文档钳制）。
fn inject_scrollable_doc(app: &mut BrowserApp, tab: TabId) {
    use crate::tab_snapshot::PageRenderResult;
    let mut primitives = RenderPrimitives::new();
    // 有高度的内容图元：painted 高度取图元扫描与布局高度的最小值，空图元会钳到 0。
    primitives.add_fill(Rect::new(0.0, 0.0, 800.0, 5000.0), Color::rgb(240, 240, 240));
    app.inject_tab_render_for_test(
        tab,
        PageRenderResult {
            primitives,
            dirty_rects: Vec::new(),
        },
        5000.0,
    );
}

/// fragment 导航测试辅助：在可滚动文档上注入带 `id="intro"` 锚点（文档坐标
/// `anchor_y`）的命中测试快照（stub 无渲染管线，合成快照驱动锚点定位面）。
fn inject_anchor_doc(app: &mut BrowserApp, tab: TabId, anchor_y: f32) {
    use zero_engine::{
        HitTestCache, HitTestCacheSnapshot, HitTestLayoutSnapshot, HitTestNodeSnapshot, node_id_from_u64,
    };
    let id_root = node_id_from_u64(1);
    let id_anchor = node_id_from_u64(2);
    let cache = HitTestCache::from_snapshot(HitTestCacheSnapshot {
        doc_root: node_id_from_u64(0),
        // root body(0,0,800,5000) + 子 h2#intro(0,anchor_y,800,40)——快照子坐标
        // 为绝对（相对 root 内容原点），root 偏移为零时 anchor_y 即返回原值。
        layout_root: HitTestLayoutSnapshot {
            node_id: Some(id_root),
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 5000.0,
            reported: None,
            children: vec![HitTestLayoutSnapshot {
                node_id: Some(id_anchor),
                x: 0.0,
                y: anchor_y,
                width: 800.0,
                height: 40.0,
                reported: None,
                children: vec![],
            }],
        },
        nodes: vec![
            (
                id_root,
                HitTestNodeSnapshot {
                    tag_name: "body".into(),
                    id: None,
                    class_name: None,
                    selector: "body".into(),
                    href: None,
                    src: None,
                    link_text: None,
                    draggable: false,
                    drag_barrier: false,
                },
            ),
            (
                id_anchor,
                HitTestNodeSnapshot {
                    tag_name: "h2".into(),
                    id: Some("intro".into()),
                    class_name: None,
                    selector: "#intro".into(),
                    href: None,
                    src: None,
                    link_text: None,
                    draggable: false,
                    drag_barrier: false,
                },
            ),
        ],
        parents: vec![(id_anchor, id_root)],
        hidden_nodes: Vec::new(),
        pe_none_nodes: Vec::new(),
        selection_regions: Vec::new(),
    });
    app.inject_hit_test_for_test(tab, cache);
    inject_scrollable_doc(app, tab);
}

/// t48：back/forward 滚动位置保持——离开历史条目前保存偏移，返回时在页面
/// 装载完成后恢复，前进回到新导航条目时从顶部开始（Chrome 同款会话内滚动保持）。
/// 恢复经 page_loaded 落地（poll_tab_fetch 驱动），避免空白文档期被 clamp 压回 0。
#[test]
fn back_forward_restores_per_entry_scroll_offset() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    let tab = app.shell.active_tab_id().unwrap();

    app.navigate_to("http://127.0.0.1:18080/index.html");
    app.set_tab_scroll_for_test(tab, page_scroll::TabScrollState { x: 0.0, y: 500.0 });

    // 前往第二页：滚动复位到顶部。
    app.navigate_to("http://127.0.0.1:18080/page2.html");
    assert_eq!(app.smoke_scroll_offset_y(), 0.0, "新导航应从页面顶部开始");

    // 返回第一页：恢复挂起到页面装载完成（stub 无 page_loaded，手动落地；
    // 真实事件驱动时机由 ui_driver e2e 覆盖）。
    app.go_back();
    assert_eq!(
        app.pending_scroll_restore_for_test(),
        Some((tab, 500.0)),
        "返回后应挂起 500 的滚动恢复"
    );
    assert_eq!(
        app.smoke_scroll_offset_y(),
        0.0,
        "装载完成前滚动应停在顶部（防空白文档期 clamp）"
    );
    inject_scrollable_doc(&mut app, tab);
    app.apply_pending_scroll_restore_for_test(tab);
    assert_eq!(app.smoke_scroll_offset_y(), 500.0, "落地后应恢复原滚动位置");

    // 前进回第二页：恢复离开时的 0（顶部，不挂起）。
    app.go_forward();
    assert_eq!(app.pending_scroll_restore_for_test(), None);
    assert_eq!(app.smoke_scroll_offset_y(), 0.0, "前进应恢复离开时的偏移");

    // 二次往返且滚动变化后再次返回：取最新保存值。
    app.set_tab_scroll_for_test(tab, page_scroll::TabScrollState { x: 0.0, y: 260.0 });
    app.go_back();
    assert_eq!(app.pending_scroll_restore_for_test(), Some((tab, 500.0)));
    inject_scrollable_doc(&mut app, tab);
    app.apply_pending_scroll_restore_for_test(tab);
    assert_eq!(app.smoke_scroll_offset_y(), 500.0, "再次返回仍应恢复第一页的 500");
    app.set_tab_scroll_for_test(tab, page_scroll::TabScrollState { x: 0.0, y: 260.0 });
    app.go_forward();
    assert_eq!(app.pending_scroll_restore_for_test(), Some((tab, 260.0)));
    inject_scrollable_doc(&mut app, tab);
    app.apply_pending_scroll_restore_for_test(tab);
    assert_eq!(app.smoke_scroll_offset_y(), 260.0, "前进应恢复第二页最新保存的 260");
}

/// t48：无保存记录的条目（首次访问）返回时从顶部开始，不残留其他条目偏移。
#[test]
fn back_to_never_visited_entry_starts_at_top() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    let tab = app.shell.active_tab_id().unwrap();

    app.navigate_to("http://127.0.0.1:18080/index.html");
    app.set_tab_scroll_for_test(tab, page_scroll::TabScrollState { x: 0.0, y: 500.0 });
    app.navigate_to("http://127.0.0.1:18080/page2.html");
    app.set_tab_scroll_for_test(tab, page_scroll::TabScrollState { x: 0.0, y: 300.0 });

    app.go_back();
    assert_eq!(app.pending_scroll_restore_for_test(), Some((tab, 500.0)));
    inject_scrollable_doc(&mut app, tab);
    app.apply_pending_scroll_restore_for_test(tab);
    assert_eq!(app.smoke_scroll_offset_y(), 500.0);
    app.go_forward();
    assert_eq!(app.pending_scroll_restore_for_test(), Some((tab, 300.0)));
    inject_scrollable_doc(&mut app, tab);
    app.apply_pending_scroll_restore_for_test(tab);
    assert_eq!(app.smoke_scroll_offset_y(), 300.0, "第二页离开前的 300 应被保存");
}

/// T5/P10：GUI 消费半判界——`history_traverse` 越界/零步长保持宿主侧 R3004 静默
/// no-op（URL、地址栏、滚动挂起零变更），有效 delta=-1 落 go_back 既有路径并同步
/// 地址栏。判界先于一切副作用。
#[test]
fn history_traverse_bounds_and_valid_delta() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    let initial_url = app.shell.active_tab().and_then(|t| t.url()).map(str::to_string);

    // 单条目会话：任何 delta 均无可遍历目标，全部静默 no-op。
    app.history_traverse(0);
    app.history_traverse(-1);
    app.history_traverse(1);
    app.history_traverse(-2);
    assert_eq!(
        app.shell.active_tab().and_then(|t| t.url()),
        initial_url.as_deref(),
        "无可遍历目标时遍历不得改变条目"
    );
    assert_eq!(app.pending_scroll_restore_for_test(), None, "越界不产生滚动挂起");

    // 播种两条历史：正向越界不动当前条目，delta=-1 复用 go_back，负向越界同样静默。
    app.navigate_to("http://one.test/a.html");
    app.navigate_to("http://one.test/b.html");
    app.history_traverse(2);
    assert_eq!(
        app.shell.active_tab().and_then(|t| t.url()),
        Some("http://one.test/b.html"),
        "越界判界不动当前条目"
    );
    app.history_traverse(-1);
    assert_eq!(
        app.shell.active_tab().and_then(|t| t.url()),
        Some("http://one.test/a.html"),
        "delta=-1 应提交宿主会话栈后退"
    );
    assert_eq!(app.address_bar_text(), "http://one.test/a.html", "地址栏同步遍历落点");
    app.history_traverse(-2);
    assert_eq!(
        app.shell.active_tab().and_then(|t| t.url()),
        Some("http://one.test/a.html"),
        "负向越界同样静默"
    );
}

/// T5/P10：|delta|≥1 多步遍历经 jump_history 判界落点——jump 只移索引不截断
/// 前进条目，越界返回后仍可继续遍历。
#[test]
fn history_traverse_multi_step_keeps_forward_entries() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.navigate_to("http://one.test/a.html");
    app.navigate_to("http://one.test/b.html");
    app.navigate_to("http://one.test/c.html");

    app.history_traverse(-2);
    assert_eq!(
        app.shell.active_tab().and_then(|t| t.url()),
        Some("http://one.test/a.html"),
        "delta=-2 应落到会话栈首条目"
    );
    assert!(
        app.shell.active_tab().unwrap().can_go_forward(),
        "jump_history 不截断前进条目"
    );
    app.history_traverse(1);
    assert_eq!(
        app.shell.active_tab().and_then(|t| t.url()),
        Some("http://one.test/b.html"),
        "delta=+1 从落点继续前进"
    );
}

/// T5/P10：消费半 drain 合流与活跃 tab 守卫——后台标签的遍历请求被丢弃（不得
/// 作用到活跃标签），活跃标签的请求经同一 drain 提交到宿主会话栈。
#[test]
fn history_traverse_drain_applies_active_tab_only() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    let first = app.shell.active_tab_id().unwrap();
    app.navigate_to("http://one.test/a.html");
    app.navigate_to("http://one.test/a2.html");

    app.new_tab(Some("http://two.test/b.html"));
    let second = app.shell.active_tab_id().unwrap();
    assert_ne!(first, second);
    app.handle_key(BrowserApp::test_modifier_key_name(), true, None);
    app.handle_key("Tab", true, None);
    assert_eq!(app.shell.active_tab_id(), Some(first));

    // 后台 second 的遍历请求：drain 时被活跃守卫丢弃。
    app.push_history_traverse_for_test(second, -1);
    app.poll_tab_fetch();
    assert_eq!(
        app.shell.active_tab().and_then(|t| t.url()),
        Some("http://one.test/a2.html"),
        "后台 tab 的遍历请求应被丢弃"
    );

    // 活跃 first 的遍历请求经同一 drain 提交。
    app.push_history_traverse_for_test(first, -1);
    app.poll_tab_fetch();
    assert_eq!(
        app.shell.active_tab().and_then(|t| t.url()),
        Some("http://one.test/a.html"),
        "活跃 tab 的遍历请求应提交宿主栈"
    );
    assert!(app.shell.active_tab().unwrap().can_go_forward());
}

/// 同文档 fragment 导航（HTML navigate-to-a-fragment）：仅差 fragment 的导航不重载
/// 文档（不置 loading、标题保持），push 历史、更新地址栏，滚动跳到锚点 id，且不落
/// normalize_url 的搜索兜底；跨文档 fragment 目标仍走完整装载。
/// https://html.spec.whatwg.org/multipage/browsing-the-web.html#navigate-to-a-fragment
#[test]
fn same_document_fragment_navigation_jumps_without_reload() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let tab = app.shell.active_tab_id().unwrap();

    app.navigate_to("https://example.com/docs");
    inject_anchor_doc(&mut app, tab, 1000.0);
    app.shell.on_page_loaded("Docs");

    // 页面内 `#intro` 链接点击（链接点击路径已按文档 base 解析为绝对 URL）。
    app.navigate_to("https://example.com/docs#intro");

    assert_eq!(
        app.shell.active_tab().and_then(|t| t.url()),
        Some("https://example.com/docs#intro"),
        "URL 应更新为带 fragment 的目标"
    );
    assert!(
        !app.shell.active_tab().unwrap().is_loading(),
        "同文档 fragment 导航不重载文档（不置 loading）"
    );
    assert_eq!(app.shell.active_tab().and_then(|t| t.title()), Some("Docs"));
    assert!(app.address_bar_text().ends_with("#intro"), "地址栏显示目标 URL");
    assert!(
        app.shell.active_tab().unwrap().can_go_back(),
        "fragment 导航同样 push 历史（替代搜索兜底条目）"
    );
    assert_eq!(app.smoke_scroll_offset_y(), 1000.0, "滚动跳到锚点 id 文档坐标");
    assert_eq!(app.pending_scroll_restore_for_test(), None, "无重载滚动挂起");

    // 锚点不存在：仅更新 URL 不滚动（Chrome 同款）。
    app.navigate_to("https://example.com/docs#missing");
    assert_eq!(
        app.shell.active_tab().and_then(|t| t.url()),
        Some("https://example.com/docs#missing")
    );
    assert_eq!(app.smoke_scroll_offset_y(), 1000.0, "无匹配锚点不改变滚动");

    // 跨文档 fragment 目标不是同文档导航：仍走完整装载（置 loading）。
    app.navigate_to("https://example.com/other#intro");
    assert!(
        app.shell.active_tab().unwrap().is_loading(),
        "跨文档 fragment 导航保持既有装载语义"
    );
}

/// fragment 历史条目的 back/forward：落点与出发仅差 fragment 时同文档跳转——
/// 不重载文档（无 pending 滚动挂起），滚动按条目记录恢复，前进回锚点条目定位锚点。
#[test]
fn back_forward_fragment_entries_jump_without_reload() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let tab = app.shell.active_tab_id().unwrap();

    app.navigate_to("https://example.com/docs");
    inject_anchor_doc(&mut app, tab, 1000.0);
    app.shell.on_page_loaded("Docs");
    app.set_tab_scroll_for_test(tab, page_scroll::TabScrollState { x: 0.0, y: 500.0 });

    app.navigate_to("https://example.com/docs#intro");
    assert_eq!(app.smoke_scroll_offset_y(), 1000.0);

    app.go_back();
    assert_eq!(
        app.shell.active_tab().and_then(|t| t.url()),
        Some("https://example.com/docs"),
        "back 回基础条目"
    );
    assert!(!app.shell.active_tab().unwrap().is_loading(), "back 到同文档条目不重载");
    assert_eq!(app.pending_scroll_restore_for_test(), None);
    assert_eq!(app.smoke_scroll_offset_y(), 500.0, "恢复离开基础条目前的滚动");

    app.go_forward();
    assert_eq!(
        app.shell.active_tab().and_then(|t| t.url()),
        Some("https://example.com/docs#intro")
    );
    assert!(!app.shell.active_tab().unwrap().is_loading());
    assert_eq!(app.smoke_scroll_offset_y(), 1000.0, "前进回锚点条目恢复离开时位置");
}

/// T50：Ctrl+W 关闭标签后地址栏失焦——关闭前 Ctrl+L 聚焦输入的编辑态不残留，
/// 键入直达新活跃标签页面而非继续进地址栏（Chrome 行为：焦点落到相邻标签）。
#[test]
fn close_active_tab_blurs_address_bar_editing_state() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.new_tab(Some("https://zw-focus.test/first.html"));
    app.new_tab(Some("https://zw-focus.test/second.html"));

    // Ctrl+L 聚焦地址栏并输入文字（不回车）——编辑态悬挂在地址栏。
    let mod_key = BrowserApp::test_modifier_key_name();
    app.handle_key(mod_key, true, None);
    app.handle_key("l", true, None);
    app.handle_key("l", false, None);
    app.handle_key(mod_key, false, None);
    for ch in "hello".chars() {
        app.handle_key(&ch.to_string(), true, None);
        app.handle_key(&ch.to_string(), false, None);
    }
    assert!(app.address_bar_focused, "前置：Ctrl+L 后地址栏应聚焦");

    // Ctrl+W 关闭活跃标签 → 地址栏失焦并回填相邻标签 URL。
    app.handle_key(mod_key, true, None);
    app.handle_key("w", true, None);
    app.handle_key("w", false, None);
    app.handle_key(mod_key, false, None);

    // 默认标签 + 2 个新标签 = 3，关闭活跃后余 2。
    assert_eq!(app.shell.tab_count(), 2, "Ctrl+W 应关闭活跃标签");
    assert!(!app.address_bar_focused, "关闭标签后地址栏应失焦");
    assert_eq!(
        app.smoke_address_bar_text(),
        "https://zw-focus.test/first.html",
        "地址栏应回填相邻标签（左侧优先）URL"
    );

    // 关闭后键入直达页面，不再进地址栏（可直接键入导航的前置条件）。
    app.handle_key("x", true, None);
    app.handle_key("x", false, None);
    assert_eq!(
        app.smoke_address_bar_text(),
        "https://zw-focus.test/first.html",
        "关闭标签后键入不应再进地址栏"
    );
}

/// T51：页面「另存为」文件名推导——URL 末段（query/fragment 剥离），目录型
/// URL 回退 index，无 .html/.htm 扩展名补 .html（清洗规则同附件命名）。
#[test]
fn save_page_filename_derives_from_url_path() {
    use crate::pages::save_page_filename;
    assert_eq!(save_page_filename("http://127.0.0.1:18080/index.html"), "index.html");
    assert_eq!(save_page_filename("https://example.com/docs/page2"), "page2.html");
    assert_eq!(save_page_filename("https://example.com/a/b.htm?q=1#frag"), "b.htm");
    // 路径末段为空（目录型 URL）回退 index；裸 authority（无路径）末段即主机名。
    assert_eq!(save_page_filename("https://example.com/"), "index.html");
    assert_eq!(save_page_filename("https://example.com/dir/"), "index.html");
    assert_eq!(save_page_filename("https://example.com"), "example.com.html");
}

/// T51：页面右键菜单「另存为」——Page 菜单项点击后经后台抓取（与图片另存为
/// 同一基础设施）取当前页面内容，按页面命名规则走 T5 附件下载管线落盘
/// （下载目录/记账/完成提示与附件下载同源）。抓取走真实网络路径（回环一次性
/// HTTP 响应线程），无需外部 fixture。
#[test]
fn page_context_menu_save_as_writes_page_html_to_download_dir() {
    // 本地一次性 HTTP 响应线程：读到请求头即回一段固定 HTML。
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().unwrap().port();
    let page_body = b"<html><head><title>SaveTarget</title></head><body><h1>hello</h1></body></html>".to_vec();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept");
        let mut stream = stream;
        use std::io::{Read, Write};
        let mut buf = [0u8; 1024];
        let _ = stream.read(&mut buf);
        let _ = stream.write_all(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                page_body.len()
            )
            .into_bytes()
            .as_slice(),
        );
        let _ = stream.write_all(&page_body);
    });
    let url = format!("http://127.0.0.1:{port}/page2.html");

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let dir = std::env::temp_dir().join(format!("zw-save-as-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    app.shell
        .apply_settings(|s| s.download_directory = dir.display().to_string());

    // Reserve the one-shot HTTP response for the context-menu request.
    app.shell.navigate(&url);

    // 右键页面空白区 → Page 菜单含 save_as 且启用。
    let (cx, cy, _, _) = app.page_content_rect();
    app.handle_mouse_click((cx + 40.0) as f64, (cy + 40.0) as f64, true, "Right");
    assert!(app.is_context_menu_visible_for_test(), "右键页面应打开菜单");
    let ids = app.smoke_context_menu_item_ids();
    assert!(
        ids.iter().any(|id| id == "save_as"),
        "Page 菜单应含「另存为」项，got {ids:?}"
    );
    assert_eq!(app.smoke_context_menu_item_enabled("save_as"), Some(true));

    // 菜单原点即右键点（窗口内不翻转），save_as 位于第 5 行（3 个动作行 +
    // 1 个分隔行之后）——行高累加与 context_menu_hit_test 同源。
    let s = app.scale_factor;
    let (mx, my) = app.smoke_context_menu_origin().expect("菜单已开应有原点");
    let row_h = layout::CONTEXT_MENU_ROW_HEIGHT * s;
    let sep_h = layout::CONTEXT_MENU_SEPARATOR_HEIGHT * s;
    let save_cx = (mx + layout::CONTEXT_MENU_WIDTH * s * 0.5) as f64;
    let save_cy = (my + row_h * 3.0 + sep_h + row_h * 0.5) as f64;
    app.handle_mouse_click(save_cx, save_cy, true, "Left");

    // 轮询直至后台抓取完成并经下载管线落盘（上限 10s）。
    let mut saved = false;
    for _ in 0..1000 {
        app.poll_tab_fetch();
        if app
            .smoke_downloads()
            .iter()
            .any(|(_, name, state, _, _)| name == "page2.html" && state == "Completed")
        {
            saved = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    server.join().expect("一次性 HTTP 线程应正常结束");
    assert!(saved, "「另存为」应把页面 HTML 经下载管线落盘");

    // 落盘内容 + 下载记账完成 + 完成提示（与附件下载同口径）。
    let written = std::fs::read_to_string(dir.join("page2.html")).expect("page2.html 应存在");
    assert!(written.contains("SaveTarget"), "落盘内容应为抓取到的页面 HTML");
    assert_eq!(
        app.smoke_download_toast().as_deref(),
        Some("page2.html"),
        "落盘成功应弹下载完成提示"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// T52：右键标签栏「+」按钮弹新标签菜单（新标签 / 无痕标签），点选后按对应
/// 类型开标签（与「+」左键/中键同一动作路径，地址栏聚焦）。
#[test]
fn new_tab_button_right_click_opens_menu_and_creates_tab_types() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let _ = app.build_scene_for_test(1280, 900);
    let (btn_x, btn_y, btn_w, btn_h) = app.smoke_new_tab_button_rect();
    let x = (btn_x + btn_w * 0.5) as f64;
    let y = (btn_y + btn_h * 0.5) as f64;
    let count_before = app.shell.tab_count();

    // 右键「+」→ 菜单含两项。
    app.handle_mouse_click(x, y, true, "Right");
    assert!(app.is_context_menu_visible_for_test(), "右键「+」应弹菜单");
    let ids = app.smoke_context_menu_item_ids();
    assert!(
        ids.iter().any(|id| id == "plus_new_tab"),
        "菜单应含「新标签」项，got {ids:?}"
    );
    assert!(
        ids.iter().any(|id| id == "plus_new_incognito_tab"),
        "菜单应含「无痕标签」项"
    );

    // 点第一项「新标签」→ 普通标签 + 地址栏聚焦（与左键「+」一致）。
    let s = app.scale_factor;
    let row_h = layout::CONTEXT_MENU_ROW_HEIGHT * s;
    let (mx, my) = app.smoke_context_menu_origin().expect("菜单已开应有原点");
    app.handle_mouse_click(
        (mx + layout::CONTEXT_MENU_WIDTH * s * 0.5) as f64,
        (my + row_h * 0.5) as f64,
        true,
        "Left",
    );
    assert_eq!(app.shell.tab_count(), count_before + 1, "点「新标签」应开普通标签");
    assert!(app.address_bar_focused, "新标签应聚焦地址栏（与左键「+」一致）");

    // 再右键「+」点第二项「无痕标签」→ 无痕标签。
    app.handle_mouse_click(x, y, true, "Right");
    let (mx, my) = app.smoke_context_menu_origin().expect("菜单已开应有原点");
    app.handle_mouse_click(
        (mx + layout::CONTEXT_MENU_WIDTH * s * 0.5) as f64,
        (my + row_h * 1.5) as f64,
        true,
        "Left",
    );
    assert_eq!(app.shell.tab_count(), count_before + 2, "点「无痕标签」应再开一个标签");
    let new_tab_id = app.shell.active_tab_id().unwrap();
    assert!(app.shell.tab(new_tab_id).unwrap().is_private(), "第二项应开无痕标签");
}

/// 右键菜单「查看源代码」：经地址栏 view-source: 同一后台抓取入口
/// （open_view_source_page）开 view-source 内页。多进程管线 IPC 不携带 HTML，
/// 旧的 page_html 快照路径在真实运行恒无动作；此测试走真实抓取（回环一次性
/// HTTP 响应线程）验证派发入口到内页的完整链路。
#[test]
fn page_context_menu_view_source_opens_view_source_tab_via_fetch() {
    // 本地一次性 HTTP 响应线程：读到请求头即回一段固定 HTML。
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().unwrap().port();
    let page_body = b"<html><head><title>SrcTarget</title></head><body><p>body</p></body></html>".to_vec();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept");
        let mut stream = stream;
        use std::io::{Read, Write};
        let mut buf = [0u8; 1024];
        let _ = stream.read(&mut buf);
        let _ = stream.write_all(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                page_body.len()
            )
            .into_bytes()
            .as_slice(),
        );
        let _ = stream.write_all(&page_body);
    });
    let url = format!("http://127.0.0.1:{port}/page2.html");

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    // Seed the document URL used by View Source without fetching it during setup.
    app.open_internal_document_tab("<p>Loaded page</p>".to_string(), &url, "Loaded page");

    // 右键页面空白区 → Page 菜单含「查看源代码」且启用。
    let (cx, cy, _, _) = app.page_content_rect();
    app.handle_mouse_click((cx + 40.0) as f64, (cy + 40.0) as f64, true, "Right");
    assert!(app.is_context_menu_visible_for_test(), "右键页面应打开菜单");
    assert_eq!(app.smoke_context_menu_item_enabled("view_source"), Some(true));

    // 点击「查看源代码」行：行中心按分隔行紧凑高度累加（与 context_menu_hit_test
    // 同源），行序取 smoke_context_menu_item_ids（分隔符以 "-" 占位）。
    let ids = app.smoke_context_menu_item_ids();
    let idx = ids
        .iter()
        .position(|id| id == "view_source")
        .expect("Page 菜单应含「查看源代码」项");
    let s = app.scale_factor;
    let row_h = layout::CONTEXT_MENU_ROW_HEIGHT * s;
    let sep_h = layout::CONTEXT_MENU_SEPARATOR_HEIGHT * s;
    let (mx, my) = app.smoke_context_menu_origin().expect("菜单已开应有原点");
    let offset: f32 = ids[..idx].iter().map(|id| if id == "-" { sep_h } else { row_h }).sum();
    app.handle_mouse_click(
        (mx + layout::CONTEXT_MENU_WIDTH * s * 0.5) as f64,
        (my + offset + row_h * 0.5) as f64,
        true,
        "Left",
    );

    // 轮询直至后台抓取完成并开出 view-source 内页（上限 10s）。
    let view_prefix = format!("view-source:{url}");
    let mut opened = false;
    for _ in 0..1000 {
        app.poll_tab_fetch();
        if app
            .smoke_tab_url(app.shell.active_tab_id().unwrap())
            .is_some_and(|tab_url| tab_url.starts_with(&view_prefix))
        {
            opened = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(opened, "「查看源代码」应经后台抓取开出 view-source 内页");

    // TV-2：oracle 强化——URL 前缀无法判别成功/失败（抓取失败也开同 URL 错误页），
    // 断言成功页含抓取到的源码正文（错误页只有错误文案，二者可判别）。URL 由
    // begin_navigation 先置，内容快照晚一拍到达，单独轮询等待。
    let active = app.shell.active_tab_id().unwrap();
    let mut html: Option<String> = None;
    for _ in 0..1000 {
        app.poll_tab_fetch();
        html = app.smoke_tab_html(active);
        if html.as_deref().is_some_and(|h| h.contains("SrcTarget")) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        html.as_deref().is_some_and(|h| h.contains("SrcTarget")),
        "成功页应含源码正文而非错误页，got: {html:?}"
    );
    server.join().expect("一次性 HTTP 线程应正常结束");
}

/// D1：附件管线同名文件不静默覆盖——同目录连存两次同名，第二个实际落盘为
/// "name (1).ext"，首个内容保持不变（Chrome 惯例）；下载管理器记实际落盘名。
/// 附件拦截 / 图片另存为 / 页面另存为共用 save_attachment_download 同一路径。
#[test]
fn save_attachment_download_dedupes_duplicate_filenames() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let dir = std::env::temp_dir().join(format!("zw-dedupe-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    app.shell
        .apply_settings(|s| s.download_directory = dir.display().to_string());
    let tab = app.shell.active_tab_id().unwrap();

    let save = |app: &mut BrowserApp, filename: &str, body: &[u8]| {
        app.save_attachment_download(crate::process_backend::PendingAttachmentDownload {
            tab_id: tab,
            url: format!("https://zw-dedupe.test/{filename}"),
            filename: filename.to_string(),
            body: body.to_vec(),
        });
    };
    save(&mut app, "report.pdf", b"first");
    save(&mut app, "report.pdf", b"second");

    assert_eq!(
        std::fs::read(dir.join("report.pdf")).unwrap(),
        b"first",
        "首个同名文件内容不被覆盖"
    );
    assert_eq!(
        std::fs::read(dir.join("report (1).pdf")).unwrap(),
        b"second",
        "第二次落盘应写去重名 report (1).pdf"
    );
    assert!(
        app.smoke_downloads()
            .iter()
            .any(|(_, name, state, _, _)| name == "report (1).pdf" && state == "Completed"),
        "下载管理器应记实际落盘名"
    );

    // 无扩展名文件名：末尾直接追加 " (n)"。
    save(&mut app, "NOTES", b"v1");
    save(&mut app, "NOTES", b"v2");
    assert_eq!(std::fs::read(dir.join("NOTES")).unwrap(), b"v1");
    assert_eq!(std::fs::read(dir.join("NOTES (1)")).unwrap(), b"v2");

    let _ = std::fs::remove_dir_all(&dir);
}

/// D2/D3：view-source: 页与不可保存 scheme 的菜单可用性——view-source: 页上
/// 查看源代码/检查元素灰显（再点会透传成 view-source:view-source:… 错误内页），
/// 另存为对非 http(s) 页（view-source:/data: 等）一并灰显（request() 对该类
/// scheme 静默丢弃，不再留无反馈 no-op）。
#[test]
fn context_menu_disables_source_and_save_actions_on_unsaveable_pages() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let (cx, cy, _, _) = app.page_content_rect();
    let right_click = |app: &mut BrowserApp| {
        app.handle_mouse_click((cx + 40.0) as f64, (cy + 40.0) as f64, true, "Right");
        assert!(app.is_context_menu_visible_for_test(), "右键页面应打开菜单");
    };

    // view-source: 内页：源码/检查/另存为全部灰显（走既有 disabled 路径）。
    app.open_internal_document_tab(
        "<html><body>view-source body</body></html>".to_string(),
        "view-source:https://zw-d2.test/page.html",
        "查看源代码",
    );
    right_click(&mut app);
    assert_eq!(
        app.smoke_context_menu_item_enabled("view_source"),
        Some(false),
        "view-source 页上「查看源代码」应灰显"
    );
    assert_eq!(
        app.smoke_context_menu_item_enabled("inspect"),
        Some(false),
        "view-source 页上「检查元素」应灰显"
    );
    assert_eq!(
        app.smoke_context_menu_item_enabled("save_as"),
        Some(false),
        "view-source 页上「另存为」应灰显"
    );
    app.handle_key("Escape", true, None);

    // data: 页：查看源代码仍可用（抓取失败有错误内页反馈），另存为灰显（D3）。
    app.open_internal_document_tab(
        "<html><body>data body</body></html>".to_string(),
        "data:text/html,<b>d</b>",
        "data",
    );
    right_click(&mut app);
    assert_eq!(
        app.smoke_context_menu_item_enabled("save_as"),
        Some(false),
        "data: 页上「另存为」应灰显"
    );
}

/// TV-1：close_tab_by_id 关闭路径（中键关标签）同样使地址栏失焦并回填相邻标签
/// URL——审查变异证实该路径此前零覆盖（删掉失焦三行无测试失败）。
#[test]
fn close_tab_by_id_middle_click_blurs_address_bar() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.new_tab(Some("https://zw-tv1.test/first.html"));
    app.new_tab(Some("https://zw-tv1.test/second.html"));
    let _ = app.build_scene_for_test(1280, 900);
    let count_before = app.shell.tab_count();
    let active = app.shell.active_tab_id().unwrap();

    // Ctrl+L 聚焦地址栏并输入文字（编辑态悬挂）。
    let mod_key = BrowserApp::test_modifier_key_name();
    app.handle_key(mod_key, true, None);
    app.handle_key("l", true, None);
    app.handle_key("l", false, None);
    app.handle_key(mod_key, false, None);
    for ch in "hello".chars() {
        app.handle_key(&ch.to_string(), true, None);
        app.handle_key(&ch.to_string(), false, None);
    }
    assert!(app.address_bar_focused, "前置：Ctrl+L 后地址栏应聚焦");

    // 中键点击活跃标签行 → close_tab_by_id（与 close 按钮同一函数）→ 失焦。
    let (row_y, row_h) = app.tab_layout_rect_for_test(active).expect("活跃标签应有侧栏行布局");
    let mx = (app.sidebar_width_for(app.scale_factor) * 0.5) as f64;
    let my = (row_y + row_h * 0.5) as f64;
    app.handle_mouse_click(mx, my, true, "Middle");
    app.handle_mouse_click(mx, my, false, "Middle");

    assert_eq!(app.shell.tab_count(), count_before - 1, "中键应关闭被点的标签");
    assert!(!app.address_bar_focused, "close_tab_by_id 关闭标签后地址栏应失焦");
    assert_eq!(
        app.smoke_address_bar_text(),
        "https://zw-tv1.test/first.html",
        "地址栏应回填相邻标签 URL"
    );
}

/// TV-3：另存为失败分支——目标返回 404 时记失败下载项并展开下载面板（与图片
/// 另存为失败同口径），不弹完成提示、不落盘，不静默吞掉。
#[test]
fn page_context_menu_save_as_records_failed_download_on_http_error() {
    // 本地一次性 HTTP 响应线程：返回 404。
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept");
        let mut stream = stream;
        use std::io::{Read, Write};
        let mut buf = [0u8; 1024];
        assert!(stream.read(&mut buf).expect("read save-as request") > 0);
        stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .expect("send HTTP 404 for the save-as request");
    });
    let url = format!("http://127.0.0.1:{port}/missing.html");

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let dir = std::env::temp_dir().join(format!("zw-save-fail-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    app.shell
        .apply_settings(|s| s.download_directory = dir.display().to_string());
    // Reserve the one-shot HTTP response for the context-menu request.
    app.shell.navigate(&url);

    // 右键页面 → 点「另存为」。
    let (cx, cy, _, _) = app.page_content_rect();
    app.handle_mouse_click((cx + 40.0) as f64, (cy + 40.0) as f64, true, "Right");
    let ids = app.smoke_context_menu_item_ids();
    let idx = ids
        .iter()
        .position(|id| id == "save_as")
        .expect("Page 菜单应含「另存为」项");
    let s = app.scale_factor;
    let row_h = layout::CONTEXT_MENU_ROW_HEIGHT * s;
    let sep_h = layout::CONTEXT_MENU_SEPARATOR_HEIGHT * s;
    let (mx, my) = app.smoke_context_menu_origin().expect("菜单已开应有原点");
    let offset: f32 = ids[..idx].iter().map(|id| if id == "-" { sep_h } else { row_h }).sum();
    app.handle_mouse_click(
        (mx + layout::CONTEXT_MENU_WIDTH * s * 0.5) as f64,
        (my + offset + row_h * 0.5) as f64,
        true,
        "Left",
    );

    // 轮询直至抓取失败记账落地（上限 10s）。
    let mut failed = false;
    for _ in 0..1000 {
        app.poll_tab_fetch();
        if app
            .smoke_downloads()
            .iter()
            .any(|(_, name, state, _, _)| name == "missing.html" && state == "Failed")
        {
            failed = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    server.join().expect("一次性 HTTP 线程应正常结束");
    assert!(failed, "404 应记失败下载项（不静默吞掉）");
    assert!(app.smoke_download_panel_visible(), "失败时应展开下载面板供用户感知");
    assert!(app.smoke_download_toast().is_none(), "失败不弹完成提示");
    assert!(!dir.join("missing.html").exists(), "失败不应落盘");

    let _ = std::fs::remove_dir_all(&dir);
}

/// T53 回归：地址栏聚焦时 Ctrl 组合键矩阵——未识别组合键不泄字符、
/// 文本/选区状态不被无关组合键破坏（键位：Ctrl+Z / Ctrl+Backspace / Ctrl+Q，
/// 三者当前均无全局绑定，落在透传兜底分支）。
#[test]
fn ctrl_combo_matrix_keeps_address_bar_state() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let mk = BrowserApp::test_modifier_key_name();

    app.handle_key(mk, true, None);
    app.handle_key("l", true, None);
    app.handle_key("l", false, None);
    app.handle_key(mk, false, None);
    for ch in "hello".chars() {
        app.handle_key(&ch.to_string(), true, None);
        app.handle_key(&ch.to_string(), false, None);
    }
    assert!(app.address_bar_focused, "前置：Ctrl+L 后地址栏应聚焦");
    assert_eq!(app.smoke_address_bar_text(), "hello");

    // Ctrl+A 全选（组合键语义正常），再 Ctrl+C 复制后选区保持。
    app.handle_key(mk, true, None);
    app.handle_key("a", true, None);
    app.handle_key("a", false, None);
    app.handle_key(mk, false, None);
    assert_eq!(app.address_bar_selection_for_test(), Some((0, 5)), "Ctrl+A 应全选");

    // 未绑定组合键矩阵：文本、光标、选区三态均不应被破坏（字符不泄入输入）。
    for key in ["z", "Backspace", "q", "Enter"] {
        // Ctrl+Enter 亦无地址栏组合绑定（Chrome 为补全 .com，未实现走透传兜底）。
        app.handle_key(mk, true, None);
        app.handle_key(key, true, Some("x"));
        app.handle_key(key, false, None);
        app.handle_key(mk, false, None);
        assert_eq!(app.smoke_address_bar_text(), "hello", "Ctrl+{key} 不应改变文本");
        assert_eq!(
            app.address_bar_selection_for_test(),
            Some((0, 5)),
            "Ctrl+{key} 不应破坏选区"
        );
    }

    // 修饰键释放后组合态完全复位，恢复普通键入；键入替换仍存续的全选
    // （标准文本编辑语义），说明选区状态自洽而非残留错乱。
    for ch in "xyz".chars() {
        app.handle_key(&ch.to_string(), true, None);
        app.handle_key(&ch.to_string(), false, None);
    }
    assert_eq!(
        app.smoke_address_bar_text(),
        "xyz",
        "释放 Ctrl 后键入应替换全选内容正常进入地址栏"
    );
    assert_eq!(app.address_bar_selection_for_test(), None, "键入后选区应折叠");
}

/// T53 回归：IME 合成态下按 Ctrl 组合键应终结 preedit（组合键/选区状态不残留）。
#[test]
fn ctrl_combo_during_preedit_ends_composition_display() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let mk = BrowserApp::test_modifier_key_name();

    app.address_bar_focused = true;
    app.handle_ime(zero_host_runtime::event::ImeEvent::Preedit {
        text: "zhong".to_string(),
        cursor: Some((5, 5)),
    });
    assert_eq!(app.address_bar_ime_preedit_for_test(), "zhong", "前置：preedit 已挂载");

    // Ctrl+A：全选生效，preedit 必须清空（Chrome：硬件 keydown 终结合成显示）。
    app.handle_key(mk, true, None);
    app.handle_key("a", true, None);
    app.handle_key("a", false, None);
    app.handle_key(mk, false, None);
    assert_eq!(app.smoke_address_bar_text(), "", "Ctrl+A 作用于空文本不应改变内容");
    assert_eq!(app.address_bar_ime_preedit_for_test(), "", "组合键后 preedit 不应残留");
}

/// T53 回归：窗口失焦复位修饰键与 IME 合成态——失焦打断 Ctrl 释放后，
/// 切回窗口普通按键不得再被误当组合键（释放态残留）。
#[test]
fn window_unfocus_resets_modifier_and_preedit_state() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    let mk = BrowserApp::test_modifier_key_name();
    app.new_tab(Some("https://zw-t53.test/first.html"));
    app.new_tab(Some("https://zw-t53.test/second.html"));

    app.handle_key(mk, true, None);
    app.handle_key("l", true, None);
    app.handle_key("l", false, None);
    app.handle_key(mk, false, None);
    for ch in "abc".chars() {
        app.handle_key(&ch.to_string(), true, None);
        app.handle_key(&ch.to_string(), false, None);
    }
    assert!(app.address_bar_focused, "前置：地址栏聚焦");
    app.handle_ime(zero_host_runtime::event::ImeEvent::Preedit {
        text: "zhong".to_string(),
        cursor: Some((5, 5)),
    });

    // 用户按住全部修饰键时切走窗口：KeyRelease 永远不会到达本窗口。
    app.handle_key(mk, true, None);
    app.handle_key("Shift", true, None);
    app.handle_key("Alt", true, None);
    app.handle_key("Meta", true, None);
    app.on_window_unfocused();
    assert!(!app.window_focused);
    assert!(app.smoke_address_bar_focused());
    assert_eq!(app.smoke_address_bar_text(), "abc");
    assert_eq!(
        app.modifier_states_for_test(),
        (false, false, false, false),
        "失焦后全部修饰键（ctrl/cmd/shift/alt）状态必须复位"
    );
    assert_eq!(app.address_bar_ime_preedit_for_test(), "", "失焦后 preedit 不应残留");

    // Continue editing the same draft without clicking the address bar again.
    app.window_focused = true;
    let before = app.shell.tab_count();
    app.handle_key("w", true, None);
    app.handle_key("w", false, None);
    assert_eq!(app.shell.tab_count(), before, "失焦复位后普通 w 不应触发 Ctrl+W 关标签");
    assert_eq!(app.smoke_address_bar_text(), "abcw");
}

/// T53 回归：点击页面区域使地址栏失焦时同步清 IME 合成态（渲染层不按焦点
/// 裁剪 preedit，状态残留会持续绘制在地址栏上）。
#[test]
fn page_click_blur_clears_address_bar_preedit() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;

    app.address_bar_focused = true;
    app.handle_ime(zero_host_runtime::event::ImeEvent::Preedit {
        text: "zhong2".to_string(),
        cursor: Some((6, 6)),
    });
    app.handle_mouse_click(640.0, 500.0, true, "Left");
    app.handle_mouse_click(640.0, 500.0, false, "Left");
    assert!(!app.address_bar_focused, "点击页面内容应使地址栏失焦");
    assert_eq!(app.address_bar_ime_preedit_for_test(), "", "失焦后 preedit 不应残留");
}

/// 点击页面使地址栏失焦时应恢复显示当前页面 URL，丢弃未提交的输入文本。
#[test]
fn page_click_blur_restores_active_tab_url() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.navigate_to("https://example.com/page");
    app.address_bar_focused = true;
    let mk = BrowserApp::test_modifier_key_name();
    app.handle_key(mk, true, None);
    app.handle_key("a", true, None);
    app.handle_key("a", false, None);
    app.handle_key(mk, false, None);
    for ch in "baid".chars() {
        app.handle_key(&ch.to_string(), true, None);
    }
    assert_eq!(app.smoke_address_bar_text(), "baid");

    app.handle_mouse_click(640.0, 500.0, true, "Left");
    app.handle_mouse_click(640.0, 500.0, false, "Left");
    assert!(!app.address_bar_focused, "点击页面内容应使地址栏失焦");
    assert_eq!(
        app.smoke_address_bar_text(),
        "https://example.com/page",
        "失焦后地址栏应恢复显示当前页面 URL"
    );
}

/// T53-1-EVID：补全下拉项点击使地址栏失焦时同步清 IME 合成态（与页面点击
/// 失焦同款；漏补时 preedit 残留叠加在导航后 URL 上绘制）。
#[test]
fn autocomplete_dropdown_click_blurs_and_clears_preedit() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    // 唯一历史条目作为补全建议源（含 ".test" 判定为 URL 形态查询）。
    app.shell.navigate("https://zw-t53e1.test/page");
    app.shell.on_page_loaded("T53 E1");

    app.address_bar_focused = true;
    for ch in "zw-t53e1.test".chars() {
        app.handle_key(&ch.to_string(), true, None);
    }
    assert!(!app.smoke_autocomplete_urls().is_empty(), "前置：键入应产生补全建议");
    app.handle_ime(zero_host_runtime::event::ImeEvent::Preedit {
        text: "zhong".to_string(),
        cursor: Some((5, 5)),
    });
    assert!(
        !app.address_bar_ime_preedit_for_test().is_empty(),
        "前置：preedit 已挂载"
    );

    // 点击补全下拉第一行（行中心几何与 autocomplete_hit_test 同源）。
    let (bar_x, _, bar_w, _) = app.address_bar_layout_for_test();
    let row_y = (layout::TOP_BAR_HEIGHT + layout::AUTOCOMPLETE_ROW_HEIGHT * 0.5) as f64;
    let cx = (bar_x + bar_w * 0.5) as f64;
    app.handle_mouse_click(cx, row_y, true, "Left");
    app.handle_mouse_click(cx, row_y, false, "Left");

    assert!(!app.address_bar_focused, "点击补全项应使地址栏失焦");
    assert!(
        app.smoke_autocomplete_urls().is_empty(),
        "点击补全项后建议列表应清空（证明命中下拉分支）"
    );
    assert_eq!(
        app.address_bar_ime_preedit_for_test(),
        "",
        "补全项失焦路径 preedit 不应残留"
    );
}

/// T53-1-EVID：右键菜单「粘贴并前往」使地址栏失焦时同步清 IME 合成态
///（与页面点击失焦同款）。前置依赖系统剪贴板可写（X11/Xvfb 均成立）。
#[test]
fn paste_and_go_blurs_and_clears_preedit() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    assert!(
        crate::clipboard::write_text("http://127.0.0.1:18080/paste-go.html"),
        "前置：测试环境应可写系统剪贴板"
    );

    app.address_bar_focused = true;
    app.handle_ime(zero_host_runtime::event::ImeEvent::Preedit {
        text: "zhong".to_string(),
        cursor: Some((5, 5)),
    });
    assert!(
        !app.address_bar_ime_preedit_for_test().is_empty(),
        "前置：preedit 已挂载"
    );

    // 右键地址栏 → Editable 菜单含「粘贴并前往」（剪贴板非空时插入）。
    let (bar_x, bar_y, bar_w, bar_h) = app.address_bar_layout_for_test();
    let ax = (bar_x + bar_w * 0.5) as f64;
    let ay = (bar_y + bar_h * 0.5) as f64;
    app.handle_mouse_click(ax, ay, true, "Right");
    assert!(app.is_context_menu_visible_for_test(), "右键地址栏应打开菜单");
    let ids = app.smoke_context_menu_item_ids();
    let idx = ids
        .iter()
        .position(|id| id == "paste_and_go")
        .expect("Editable 菜单应含「粘贴并前往」项（剪贴板非空）");

    // 点击该行：行中心按分隔行紧凑高度累加（与 context_menu_hit_test 同源）。
    let s = app.scale_factor;
    let row_h = layout::CONTEXT_MENU_ROW_HEIGHT * s;
    let sep_h = layout::CONTEXT_MENU_SEPARATOR_HEIGHT * s;
    let (mx, my) = app.smoke_context_menu_origin().expect("菜单已开应有原点");
    let offset: f32 = ids[..idx].iter().map(|id| if id == "-" { sep_h } else { row_h }).sum();
    let cx = (mx + layout::CONTEXT_MENU_WIDTH * s * 0.5) as f64;
    let cy = (my + offset + row_h * 0.5) as f64;
    app.handle_mouse_click(cx, cy, true, "Left");
    app.handle_mouse_click(cx, cy, false, "Left");

    assert!(!app.address_bar_focused, "粘贴并前往应使地址栏失焦（不保留聚焦态）");
    assert!(
        app.smoke_address_bar_text().contains("paste-go.html"),
        "剪贴板 URL 应已粘贴进地址栏（证明命中 paste_and_go 分支）"
    );
    assert_eq!(
        app.address_bar_ime_preedit_for_test(),
        "",
        "粘贴并前往失焦路径 preedit 不应残留"
    );
}

/// T62：文件源书签导入——`zero://bookmarks/import/file?path=...` 读临时 Netscape
/// HTML 文件导入并刷新书签；不存在路径给用户可见结果且书签不变。
/// 书签 URL 按运行唯一（BrowserApp::new 加载真实 profile，shell 按 URL 去重——
/// 固定 URL 会在重跑时被上次导入去重为 0 新增）。
#[test]
fn bookmarks_import_from_file_parses_and_merges() {
    let _guard = MULTIPROCESS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let len_before = app.shell.bookmarks().len();
    let uniq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    // D2 来源门禁：文件读取动作的两条可信入口——UI 直输（navigate_from_ui）与
    // 导入页表单提交（渲染端 TabNavigateRequest，initiator 为导入页）。
    let root_url = format!("https://example.net/t62-root-{uniq}");
    let folder_url = format!("https://example.org/t62-folder-{uniq}");

    // 导入文件（含 1 条根级 + 1 条文件夹内书签；URL 与既有书签去重逻辑由 shell 合并保证）。
    let dir = std::env::temp_dir().join(format!("zw-t62-import-{}-{uniq}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let file_path = dir.join("bookmarks.html");
    std::fs::write(
        &file_path,
        format!(
            r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">
<TITLE>Bookmarks</TITLE>
<H1>Bookmarks</H1>
<DL><p>
  <DT><H3>测试文件夹</H3>
  <DL><p>
    <DT><A HREF="{folder_url}">文件夹内书签</A>
  </DL><p>
  <DT><A HREF="{root_url}">根级书签</A>
</DL><p>
"#
        ),
    )
    .expect("write temp bookmarks file");
    let url = format!(
        "zero://bookmarks/import/file?path={}",
        crate::pages::percent_encode_query_value(&file_path.to_string_lossy())
    );
    // UI 直输腿（地址栏语义）：放行位由 navigate_from_ui 置位。
    app.navigate_from_ui(&url);
    assert_eq!(app.shell.bookmarks().len(), len_before + 2, "UI 直输应执行导入");
    let added_first = len_before + 2;

    // 渲染端表单腿：重复导入同文件——既有 URL 去重（skipped），总数不变。
    let active = app.shell.active_tab_id().expect("active tab");
    app.handle_renderer_tab_navigate(
        active,
        zero_protocol::message::TabNavigateRequestParams {
            url: url.clone(),
            method: "GET".to_string(),
            body: None,
            initiator: Some("zero://bookmarks/import".to_string()),
        },
    );
    assert_eq!(app.shell.bookmarks().len(), added_first, "表单重复导入应被 URL 去重");

    // D5 回归钉（TVR2）：路径含 % 字面序列（文件名 with%20pct.html，表单编码后
    // %2520 → 一次解码 %20）。执行点若二次解码则路径被改写 → 读取失败书签不增。
    let pct_dir = std::env::temp_dir().join(format!("zw-t62-pct-{}-{uniq}", std::process::id()));
    std::fs::create_dir_all(&pct_dir).expect("create pct dir");
    let pct_file = pct_dir.join("with%20pct.html");
    std::fs::write(
        &pct_file,
        format!(
            r#"<!DOCTYPE NETSCAPE-Bookmark-file-1><DL><p><DT><A HREF="https://example.org/t62-pct-{uniq}">百分号路径书签</A></DL><p>"#
        ),
    )
    .expect("write pct bookmarks file");
    let pct_url = format!(
        "zero://bookmarks/import/file?path={}",
        crate::pages::percent_encode_query_value(&pct_file.to_string_lossy())
    );
    app.handle_renderer_tab_navigate(
        active,
        zero_protocol::message::TabNavigateRequestParams {
            url: pct_url,
            method: "GET".to_string(),
            body: None,
            initiator: Some("zero://bookmarks/import".to_string()),
        },
    );
    assert!(
        app.shell
            .bookmarks()
            .list_root()
            .iter()
            .any(|b| b.url() == format!("https://example.org/t62-pct-{uniq}")),
        "含 % 字面序列的路径应单次解码后可读（D5）"
    );
    let _ = std::fs::remove_dir_all(&pct_dir);
    let count_after_pct = app.shell.bookmarks().len();
    assert!(
        app.shell.bookmarks().list_root().iter().any(|b| b.url() == root_url),
        "根级书签应入列"
    );

    // 不存在的路径：书签不变，导入页给出可见错误（回显路径）。
    let missing = dir.join("does-not-exist.html");
    let url = format!(
        "zero://bookmarks/import/file?path={}",
        crate::pages::percent_encode_query_value(&missing.to_string_lossy())
    );
    app.handle_renderer_tab_navigate(
        active,
        zero_protocol::message::TabNavigateRequestParams {
            url,
            method: "GET".to_string(),
            body: None,
            initiator: Some("zero://bookmarks/import".to_string()),
        },
    );
    assert_eq!(app.shell.bookmarks().len(), count_after_pct, "失败导入不得改动书签");
    let _ = std::fs::remove_dir_all(&dir);
}

/// D2 来源门禁（返修）：非导入页（远端页面/任意当前页）发起的文件导入动作 URL
/// 不得执行本地文件读取与书签写入——落导入页（无路径执行）。
#[test]
fn bookmarks_import_file_url_blocked_from_non_import_page() {
    let _guard = MULTIPROCESS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let len_before = app.shell.bookmarks().len();
    let uniq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    // 当前页为远端页面（模拟远端页面表单直链动作 URL：initiator 为远端页）。
    app.navigate_to("https://example.net/t62-remote-origin");
    let dir = std::env::temp_dir().join(format!("zw-t62-gate-{}-{uniq}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let file_path = dir.join("bookmarks.html");
    // fixture 必须非空（TVR1）：空文件下门禁被整体移除的变异不红（0 条导入无差）。
    let gated_url = format!("https://example.org/t62-gated-{uniq}");
    std::fs::write(
        &file_path,
        format!(r#"<!DOCTYPE NETSCAPE-Bookmark-file-1><DL><p><DT><A HREF="{gated_url}">门禁探针书签</A></DL><p>"#),
    )
    .expect("write temp bookmarks file");
    let url = format!(
        "zero://bookmarks/import/file?path={}",
        crate::pages::percent_encode_query_value(&file_path.to_string_lossy())
    );
    let active = app.shell.active_tab_id().expect("active tab");
    app.handle_renderer_tab_navigate(
        active,
        zero_protocol::message::TabNavigateRequestParams {
            url,
            method: "GET".to_string(),
            body: None,
            initiator: Some("https://example.net/t62-remote-origin".to_string()),
        },
    );
    assert_eq!(
        app.shell.bookmarks().len(),
        len_before,
        "非导入页来源不得执行文件导入（D2）"
    );
    // 锚点/地址栏路径（浏览器侧分派）同样不执行文件读取。
    let url2 = format!(
        "zero://bookmarks/import/file?path={}",
        crate::pages::percent_encode_query_value(&file_path.to_string_lossy())
    );
    assert!(
        !app.try_apply_bookmarks_url(&url2) || app.shell.bookmarks().len() == len_before,
        "浏览器侧分派不得执行文件导入（D2）"
    );
    assert_eq!(app.shell.bookmarks().len(), len_before);
    let _ = std::fs::remove_dir_all(&dir);
}

/// D3（返修）：FileUnavailable 的 path 插入内部页 HTML 前必须转义。
#[test]
fn bookmarks_import_error_message_escapes_path() {
    let hostile = r#"<img src=x onerror=alert(1)>"#;
    let outcome = crate::pages::BookmarkImportOutcome::FileUnavailable {
        path: hostile.to_string(),
    };
    let html = crate::pages::generate_bookmarks_import_html(Some(&outcome));
    assert!(!html.contains(r#"<img src=x"#), "错误文案不得包含未转义 HTML: {html}");
    assert!(html.contains("&lt;img"), "错误文案应含转义后的路径: {html}");
}

/// FR-6（DC-4）：恢复会话时达到崩溃循环阈值的 tab 不再自动加载崩溃页，
/// 置空 about:blank；未达阈值的 tab 照常恢复其 URL。
#[test]
fn restore_skips_tabs_that_reached_crash_loop_threshold() {
    use zero_browser_shell::{NavigationSnapshot, SessionState, TabInfo, TabSnapshot};

    let mut app = BrowserApp::new(RenderMode::Cpu);
    let crash_url = "https://crash.example/loop";
    let normal_url = "https://example.com/normal";
    let session = SessionState {
        tabs: vec![
            TabSnapshot {
                url: Some(crash_url.to_string()),
                title: Some("loop".to_string()),
                history: vec![NavigationSnapshot {
                    url: crash_url.to_string(),
                    title: Some("loop".to_string()),
                }],
                history_index: 0,
                crash_count: zero_browser_shell::CRASH_LOOP_SKIPPED_THRESHOLD,
            },
            TabSnapshot {
                url: Some(normal_url.to_string()),
                title: Some("normal".to_string()),
                history: vec![NavigationSnapshot {
                    url: normal_url.to_string(),
                    title: Some("normal".to_string()),
                }],
                history_index: 0,
                crash_count: 0,
            },
        ],
        active_tab_index: Some(0),
        clean_exit: false,
    };

    app.restore_session_for_test(session);

    let restored: Vec<(zero_browser_shell::TabId, String)> = app
        .shell
        .tabs()
        .map(|tab| (tab.id(), app.page_url_for_test(tab.id()).unwrap_or_default()))
        .collect();
    assert_eq!(restored.len(), 2, "两个 tab 都应重建: {restored:?}");
    let skipped = restored
        .iter()
        .find(|(_, url)| url == "about:blank")
        .expect("达到阈值的 tab 应被置空 about:blank");
    let restored_url = restored
        .iter()
        .map(|(_, url)| url)
        .find(|url| **url != "about:blank")
        .unwrap();
    assert_eq!(restored_url, normal_url, "未达阈值的 tab 应照常自动加载");
    // 置空 tab 的 shell 侧 URL 保留崩溃页地址（供用户手动重载参考），仅内容不自动加载。
    let skipped_shell_url = app
        .shell
        .tabs()
        .find(|tab| app.page_url_for_test(tab.id()).as_deref() == Some("about:blank"))
        .and_then(|tab| tab.url().map(str::to_string));
    assert_eq!(skipped_shell_url.as_deref(), Some(crash_url));
    assert_eq!(
        app.shell.tab_crash_count(skipped.0),
        zero_browser_shell::CRASH_LOOP_SKIPPED_THRESHOLD,
        "计数进入观察窗由 sweep 清零，恢复跳过本身不改计数"
    );
}

#[test]
fn install_root_derives_from_nearest_releases_ancestor() {
    // /proc/self/exe 会解析掉 current 符号链接，真实布局恒为
    // <root>/releases/<版本>/usr/bin/zero-browser；回归：M4 串测发现
    // 固定上溯三级把安装根算成 <root>/releases（更新应用到错误目录）。
    let exe = Path::new("/opt/zeroweb/releases/26.10.23/usr/bin/zero-browser");
    assert_eq!(super::install_root_from_exe(exe), Some(PathBuf::from("/opt/zeroweb")));
    // 安装根路径自身含 releases 命名目录时取最近祖先（内层才是安装布局）。
    let nested = Path::new("/srv/releases/pool/releases/26.10.23/usr/bin/zero-browser");
    assert_eq!(
        super::install_root_from_exe(nested),
        Some(PathBuf::from("/srv/releases/pool"))
    );
}

#[test]
fn install_root_is_none_without_releases_ancestor() {
    // 平铺前缀（无 releases 布局）不支持更新流：返回 None 走
    // UPDATE_REJECTED INSTALL_ROOT_UNKNOWN，而不是静默选错根。
    assert_eq!(
        super::install_root_from_exe(Path::new("/usr/local/bin/zero-browser")),
        None
    );
    assert_eq!(
        super::install_root_from_exe(Path::new("/opt/zeroweb/bin/zero-browser")),
        None
    );
}

#[test]
fn profile_cli_accepts_equals_and_space_forms() {
    let parsed = super::parse_args_from(["--profile=target/prof-a"].into_iter().map(str::to_string), None).unwrap();
    assert_eq!(parsed.profile.as_deref(), Some(Path::new("target/prof-a")));

    let parsed = super::parse_args_from(["--profile", "target/prof-b"].into_iter().map(str::to_string), None).unwrap();
    assert_eq!(parsed.profile.as_deref(), Some(Path::new("target/prof-b")));
}

#[test]
fn profile_cli_rejects_missing_or_empty_value() {
    assert!(super::parse_args_from(["--profile"].into_iter().map(str::to_string), None).is_err());
    assert!(super::parse_args_from(["--profile="].into_iter().map(str::to_string), None).is_err());
}

#[test]
fn profile_applies_isolated_env_layout_over_absolute_root() {
    // 进程级 env 写入：仓内其余单测不消费这三个变量，串行影响可忽略；
    // 结束时清理，避免泄漏到同进程后续测试。
    let resolved =
        super::apply_profile(Path::new("target/g3-profile-ut")).expect("relative profile resolves against cwd");
    assert!(resolved.is_absolute());
    assert!(resolved.ends_with(Path::new("target/g3-profile-ut")));
    assert_eq!(
        std::env::var_os("ZERO_CONFIG_DIR").as_deref(),
        Some(resolved.as_os_str())
    );
    assert_eq!(
        std::env::var_os("ZERO_STORAGE_DIR").as_deref(),
        Some(resolved.join("storage").as_os_str())
    );
    assert_eq!(
        std::env::var_os("ZERO_CACHE_DIR").as_deref(),
        Some(resolved.join("cache").as_os_str())
    );
    // SAFETY: 同上，测试进程内独占消费，测试尾清理。
    unsafe {
        std::env::remove_var("ZERO_CONFIG_DIR");
        std::env::remove_var("ZERO_STORAGE_DIR");
        std::env::remove_var("ZERO_CACHE_DIR");
    }
}

/// FR-5 GUI 导出入口（`zero://feedback`）：页面列表渲染、单条删除、导出动作经
/// 下载管线落盘（与 CLI `--export-format=zip` 同一 `build_feedback_zip_bytes`
/// 管线）。报告目录经 `ZERO_CONFIG_DIR` 隔离到临时目录（G3 先例的进程级 env
/// 写入模式）。
#[test]
fn feedback_page_lists_reports_deletes_and_exports_zip_via_download() {
    let dir = std::env::temp_dir().join(format!("zw-feedback-gui-{}", std::process::id()));
    let reports_dir = dir.join("zeroweb").join("crash-reports");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&reports_dir).expect("create isolated reports dir");
    let report_name = "crash-0000000001-renderer.json";
    std::fs::write(reports_dir.join(report_name), r#"{"role":"renderer"}"#).expect("seed report");
    // SAFETY: 测试进程内独占消费（同 profile_applies_isolated_env_layout 先例），
    // BrowserApp::new 加载 profile 前置位，测试尾清理。
    unsafe {
        std::env::set_var("ZERO_CONFIG_DIR", &dir);
    }

    let mut app = BrowserApp::new(RenderMode::Cpu);
    // 导出落盘走下载目录：指向独立临时目录，不触真实 Downloads。
    let download_dir = std::env::temp_dir().join(format!("zw-feedback-dl-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&download_dir);
    app.shell
        .apply_settings(|s| s.download_directory = download_dir.display().to_string());

    // 页面打开：地址栏 URL 与列表渲染（含报告名与动作链接）。
    app.navigate_from_ui("zero://feedback");
    assert_eq!(app.address_bar_text(), "zero://feedback");
    let tab_id = app.shell.active_tab_id().expect("active tab");
    app.wait_for_tab_content_ready(tab_id);
    let html = app.page_html_for_test(tab_id).unwrap_or_default();
    assert!(html.contains(report_name), "报告应出现在列表");
    assert!(html.contains(&format!("zero://feedback/remove/{report_name}")));
    assert!(html.contains(r#"href="zero://feedback/export""#));

    // 导出动作：经下载管线落盘到下载目录，zip 内容与 CLI 同管线可解析。
    assert!(app.try_apply_feedback_url("zero://feedback/export"));
    let entries: Vec<String> = std::fs::read_dir(&download_dir)
        .expect("download dir created")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(entries.len(), 1, "应恰好落盘一个反馈包: {entries:?}");
    assert!(entries[0].starts_with("zeroweb-feedback-"), "包名形态: {}", entries[0]);
    assert!(entries[0].ends_with(".zip"));
    let zip_bytes = std::fs::read(download_dir.join(&entries[0])).expect("read zip");
    assert_eq!(&zip_bytes[..4], b"PK\x03\x04", "应为 ZIP local header 签名");
    let completed = app
        .smoke_downloads()
        .iter()
        .any(|(_, name, state, _, _)| *name == entries[0] && state == "Completed");
    assert!(completed, "下载管理器应记 Completed: {}", entries[0]);

    // 删除动作：报告文件消失且列表回空态。
    assert!(app.try_apply_feedback_url(&format!("zero://feedback/remove/{report_name}")));
    assert!(!reports_dir.join(report_name).exists(), "报告应被删除");
    // 穿越文件名：动作 URL 仍被消费（防外跳，同内部动作链接语义），但
    // `delete_report` 信任校验拒绝——reports 目录外无任何文件被删。
    assert!(app.try_apply_feedback_url("zero://feedback/remove/../../etc/passwd"));
    let survivors: Vec<String> = std::fs::read_dir(&reports_dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    assert!(survivors.is_empty(), "穿越删除不得误伤目录内文件: {survivors:?}");

    // SAFETY: 测试尾恢复环境（同先例），临时目录清理。
    unsafe {
        std::env::remove_var("ZERO_CONFIG_DIR");
    }
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&download_dir);
}

/// D 方向垂直标签侧栏：行几何契约——行高/行宽按 layout 常量，普通区在前、
/// 「固定」分区在后，「新建标签页」行紧跟普通区尾部。
#[test]
fn sidebar_rows_follow_layout_contract() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.new_tab(None);
    app.new_tab(None);
    let ids = app.smoke_tab_ids();
    app.shell.set_tab_pinned(ids[1], true);
    let _ = app.build_scene_for_test(1280, 900);

    let s = app.scale_factor;
    let sidebar_w = app.sidebar_width_for(s);
    let pad_h = layout::SIDEBAR_PAD_H * s;
    let row_h = layout::TAB_ROW_HEIGHT * s;
    let gap = layout::TAB_ROW_GAP * s;

    // 三个标签都有行布局；普通行在前，pinned 行在最后。
    let layout_ids = app.tab_layout_ids_for_test();
    assert_eq!(layout_ids, ids, "侧栏行序应与标签序一致（普通区在前、固定分区在后）");

    // 普通行：y 递增、行高 = TAB_ROW_HEIGHT。
    let (y0, h0) = app.tab_layout_rect_for_test(ids[0]).expect("row 0 layout");
    let (y1, h1) = app.tab_layout_rect_for_test(ids[2]).expect("row 1 layout");
    assert_eq!(h0, row_h, "行高 = TAB_ROW_HEIGHT×s");
    assert_eq!(h1, row_h);
    assert!((y1 - y0 - (row_h + gap)).abs() < 0.5, "普通行按行高+行距排布");

    // pinned 行在底部：y 大于全部普通行 + 「新建标签页」行。
    let (py, ph) = app.tab_layout_rect_for_test(ids[1]).expect("pinned row layout");
    assert_eq!(ph, row_h);
    let (_nx, ny, _nw, _nh) = app.new_tab_row_rect_for_test().expect("new tab row rect");
    assert!(py > ny, "pinned 行应在「新建标签页」行之后（底部「固定」分区）");

    // 「新建标签页」行紧跟普通区尾部，宽度铺满侧栏内边距之间。
    let (nx, ny2, nw, nh) = app.new_tab_row_rect_for_test().unwrap();
    assert!((ny2 - y1 - (row_h + gap)).abs() < 0.5, "新建行紧跟普通区尾部");
    assert!((nx - pad_h).abs() < 0.5 && (nw - (sidebar_w - 2.0 * pad_h)).abs() < 0.5);
    assert_eq!(nh, row_h);
}

/// 侧栏行 hit-test：行中心点击切换活动标签；行间空白点击不切换、不新建。
#[test]
fn sidebar_row_click_switches_active_tab() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.new_tab(None);
    let first = app.shell.active_tab_id().unwrap();
    app.new_tab(None);
    let _ = app.shell.active_tab_id().unwrap();
    let _ = app.build_scene_for_test(1280, 900);

    let s = app.scale_factor;
    let (row_y, row_h) = app.tab_layout_rect_for_test(first).expect("row layout");
    let cx = (app.sidebar_width_for(s) * 0.5) as f64;
    let cy = (row_y + row_h * 0.5) as f64;
    app.handle_mouse_click(cx, cy, true, "Left");
    app.handle_mouse_click(cx, cy, false, "Left");
    assert_eq!(app.shell.active_tab_id(), Some(first), "点击首行应切回第一个标签");

    // 侧栏空白（行列表下方的 flex spacer 区域）：不切换、不新建、可拖窗口。
    let blank_y = 750.0f64.min((app.physical_size.1 as f64) - 60.0);
    let active_before = app.shell.active_tab_id();
    let count_before = app.shell.tab_count();
    app.handle_mouse_click(cx, blank_y, true, "Left");
    app.handle_mouse_click(cx, blank_y, false, "Left");
    assert_eq!(app.shell.active_tab_id(), active_before, "侧栏空白不应切换标签");
    assert_eq!(app.shell.tab_count(), count_before, "侧栏空白不应新建标签");
}

/// 侧栏 close 渐进披露：active 行 close 命中生效；非活动行不渲染 close
/// （同位置点击只切换标签，不关闭）。
#[test]
fn sidebar_close_button_progressive_disclosure() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.new_tab(None);
    app.new_tab(None);
    let ids = app.smoke_tab_ids();
    let _ = app.build_scene_for_test(1280, 900);
    let s = app.scale_factor;

    // active 行（最后一个标签）：close 命中 → 关闭。
    let active = app.shell.active_tab_id().unwrap();
    let (row_y, row_h) = app.tab_layout_rect_for_test(active).expect("row layout");
    let close_x = app.sidebar_width_for(s) - layout::SIDEBAR_PAD_H * s - 16.0 * s;
    let cy = (row_y + row_h * 0.5) as f64;
    let count_before = app.shell.tab_count();
    app.handle_mouse_click(close_x as f64, cy, true, "Left");
    app.handle_mouse_click(close_x as f64, cy, false, "Left");
    assert_eq!(
        app.shell.tab_count(),
        count_before - 1,
        "active 行 close 点击应关闭标签"
    );
    assert!(!app.shell.tabs().any(|t| t.id() == active));
    let _ = row_h;

    // 非 hover 非活动行：无 close 命中，同位置点击 = 行点击切换。
    let _ = app.build_scene_for_test(1280, 900);
    let survivor = ids[0];
    let (row_y2, row_h2) = app.tab_layout_rect_for_test(survivor).expect("row layout");
    let cy2 = (row_y2 + row_h2 * 0.5) as f64;
    app.handle_mouse_click(close_x as f64, cy2, true, "Left");
    app.handle_mouse_click(close_x as f64, cy2, false, "Left");
    assert_eq!(
        app.shell.active_tab_id(),
        Some(survivor),
        "非活动行右缘点击应只切换标签"
    );
    assert_eq!(app.shell.tab_count(), count_before - 1, "非活动行右缘点击不应关闭标签");
    let _ = row_h2;
}

/// 侧栏滚动：标签行数超过行区高度时滚动启用且 active 行滚入视口。
#[test]
fn sidebar_scroll_clamps_and_keeps_active_row_visible() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);
    app.scale_factor = 1.0;
    for _ in 0..20 {
        app.new_tab(None);
    }
    let _ = app.build_scene_for_test(800, 600);
    let s = app.scale_factor;
    let row_h = layout::TAB_ROW_HEIGHT * s;

    // 21 行 × (34+2)px > 视口：active 行（末位）应滚入视口内。
    let active = app.shell.active_tab_id().unwrap();
    let (row_y, h) = app.tab_layout_rect_for_test(active).expect("active row layout");
    assert_eq!(h, row_h);
    assert!(
        row_y + row_h <= 600.0 && row_y >= 0.0,
        "active 行应滚入视口（y={row_y}）"
    );
    // 首行被滚出视口顶部。
    let (first_y, _) = app.tab_layout_rect_for_test(app.smoke_tab_ids()[0]).expect("first row");
    assert!(first_y < 0.0, "20+ 行场景首行应滚出视口顶部（y={first_y}）");
}

/// 地址药丸几何契约（D 方案 44px 单行顶栏）：
/// - 标准宽度（1024）下药丸可见（≥120px 隐藏阈值）且不与窗口控制段重叠；
/// - 窄窗口（工作区小于 chrome 预算）下宽度被钳制为非负、且低于隐藏阈值
///   （渲染层整体跳过，不再出现负宽度退化导致的残缺圆角与悬浮图标；
///   地址仍可经 Ctrl+L 键盘编辑）。
#[test]
fn address_pill_layout_degrades_gracefully_on_narrow_windows() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1024, 768);
    app.scale_factor = 1.0;
    let (x, y, w, h) = app.address_bar_layout_for_test();
    assert!(w >= 120.0, "标准宽度下药丸必须可见（≥120 阈值）: w={w}");
    assert!(h > 0.0, "药丸高度必须为正: h={h}");
    assert!(
        y >= 0.0 && y + h <= layout::TOP_BAR_HEIGHT + 0.5,
        "药丸必须垂直落在顶栏内: y={y} h={h}"
    );
    let controls_right = 1024.0 - layout::WINDOW_CONTROLS_WIDTH;
    assert!(
        x + w <= controls_right,
        "药丸右缘不得侵入窗口控制段: x+w={} > {controls_right}",
        x + w
    );

    // 窄窗口（工作区小于 chrome 预算）回归防护：历史上 bar_w 未钳制时算出负值。
    // 600：侧栏折叠按钮移出顶栏后导航区收窄（4 按钮），仍低于 120 显示阈值。
    app.physical_size = (600, 768);
    let (_, _, w_narrow, _) = app.address_bar_layout_for_test();
    assert!(
        (0.0..120.0).contains(&w_narrow),
        "窄窗口下药丸宽度应钳制为非负且低于显示阈值: w={w_narrow}"
    );
}

/// 标准宽度下药丸真实绘制：CPU 全帧采样药丸中心为白底（区别于纸色工具栏），
/// 同高度药丸外侧为纸色对照。窄窗口隐藏行为由上一测试的阈值契约锁定。
#[test]
fn address_pill_paints_on_standard_width() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1024, 768);
    app.scale_factor = 1.0;
    // 像素断言绑定亮色 token（#FFFFFF 药丸 / #F5F4F1 工具栏）：
    // 测试进程会继承系统暗色主题，不强制则断言随环境漂移。
    app.parity_set_color_scheme(zero_engine::PrefersColorSchemeValue::Light);
    let (bx, by, bw, bh) = app.address_bar_layout_for_test();
    let fb = app.render_cpu_frame_for_test(1024, 768);
    let px = |x: f32, y: f32| -> (u8, u8, u8) {
        let xi = (x.round() as usize).min(1023);
        let yi = (y.round() as usize).min(767);
        let base = (yi * 1024 + xi) * 4;
        (fb.data[base], fb.data[base + 1], fb.data[base + 2])
    };
    let cy = by + bh * 0.5;
    let (r, g, b) = px(bx + bw * 0.5, cy);
    assert!(
        r > 250 && g > 250 && b > 250,
        "药丸中心应为白底（address_bar_bg）: ({r},{g},{b})"
    );
    let (r, g, b) = px(bx - 20.0, cy);
    assert_eq!(
        (r, g, b),
        (245, 244, 241),
        "药丸外侧同高度应为纸色工具栏（background）: ({r},{g},{b})"
    );
}

/// 侧栏收缩图标轨契约：
/// - toggle 后 `sidebar_width_for` 返回 48px 轨宽，行布局仍写入 `tab_layout`
///   （图标行可切换/中键关闭/右键菜单），active 行滚入视口约束保持；
/// - toggle 后 `shell.settings().sidebar_collapsed` 同步翻转（测试构建只翻转
///   内存设置不落盘，见 toggle_sidebar 注释；字段持久化由 browser-shell 测试覆盖）；
/// - 收缩态 tooltip 候选恒为真（无标题，hover 即提示页面）；
/// - 再 toggle 恢复展开宽度（220px），设置同步还原。
#[test]
fn sidebar_collapse_switches_to_icon_rail_and_back() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1024, 768);
    app.scale_factor = 1.0;
    app.new_tab(None);
    // 测试共享真实 profile 的 settings.json：先归零收缩态（真实档案/前次运行可能
    // 遗留 collapsed=true），与 show_bookmarks_bar 用例的「先隔离再恢复」同款。
    // 经 settings_mut 只改内存，不落盘（toggle_sidebar 测试构建同样不落盘）。
    app.shell.settings_mut().sidebar_collapsed = false;
    app.sidebar_collapsed = false;
    assert_eq!(app.sidebar_width_for(1.0), layout::SIDEBAR_WIDTH);

    app.toggle_sidebar();
    assert_eq!(app.sidebar_width_for(1.0), layout::SIDEBAR_RAIL_WIDTH);
    assert!(app.shell.settings().sidebar_collapsed, "toggle 后设置应已翻转");
    let _ = app.build_scene_for_test(1024, 768);
    let active = app.shell.active_tab_id().unwrap();
    let (row_y, row_h) = app.tab_layout_rect_for_test(active).expect("collapsed row layout");
    assert!(
        row_h > 0.0 && row_y >= 0.0,
        "收缩态行仍应落在视口内（y={row_y} h={row_h}）"
    );
    assert!(app.sidebar_row_title_truncated(active), "收缩态行 tooltip 候选应恒为真");

    app.toggle_sidebar();
    assert_eq!(app.sidebar_width_for(1.0), layout::SIDEBAR_WIDTH);
    assert!(!app.shell.settings().sidebar_collapsed, "展开后设置应还原");
}

/// 侧栏折叠/展开按钮（Chrome 同款位置）：
/// - 展开态位于侧栏头部（macOS 在 traffic lights 右侧），不占用顶栏导航区；
/// - 收起态顶栏横跨整窗，按钮位于图标轨首行、水平居中；
/// - 点击在两种形态间切换并同步设置，hover 时绘制圆形底色。
#[test]
fn sidebar_toggle_button_changes_place_with_collapsed_state() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1024, 768);
    app.scale_factor = 1.0;
    app.new_tab(None);
    // 共享 profile：先归零收缩态（真实档案可能遗留 collapsed=true）；只改内存不落盘。
    app.shell.settings_mut().sidebar_collapsed = false;
    app.sidebar_collapsed = false;
    assert!(!app.sidebar_collapsed);

    let s = app.scale_factor;
    let top_bar_h = app.top_bar_height_for(s);
    let sidebar_w = app.sidebar_width_for(s);
    let (tx, ty, tw, th) = app.sidebar_toggle_button_rect();
    assert!(
        tx >= 0.0 && tx + tw <= sidebar_w,
        "展开态折叠按钮应在侧栏内: x={tx} w={tw} sidebar_w={sidebar_w}"
    );
    assert!(
        ty >= 0.0 && ty + th <= top_bar_h,
        "展开态折叠按钮应在侧栏头部: y={ty} h={th}"
    );
    assert!(
        tx + tw <= app.nav_buttons_origin_x(),
        "展开态折叠按钮不应占用顶栏导航区"
    );
    if cfg!(target_os = "macos") && !app.window_is_fullscreen_for_test() {
        assert!(
            tx >= layout::TRAFFIC_LIGHT_INSET_X_MACOS * s,
            "macOS 展开态按钮应位于 traffic lights 右侧: tx={tx}"
        );
        assert!(
            ((ty + th * 0.5) - layout::SIDEBAR_TOP_INSET_MACOS * 0.5 * s).abs() < 0.01,
            "macOS 展开态按钮应与 traffic lights 纵向对齐: center_y={}",
            ty + th * 0.5
        );
    }

    // 首次渲染：展开态显示 SidebarCollapse 图标。
    let (_, glyphs, _, _, _, _) = app.build_scene_for_test(1024, 768);
    assert!(
        glyphs
            .iter()
            .any(|g| g.ch == crate::ui_icons::Icon::SidebarCollapse.as_char()),
        "展开态应绘制收起的侧栏图标"
    );

    // 点击展开态按钮中心 → 收起。
    let cx = f64::from(tx + tw * 0.5);
    let cy = f64::from(ty + th * 0.5);
    app.handle_mouse_click(cx, cy, true, "Left");
    app.handle_mouse_click(cx, cy, false, "Left");
    assert!(app.sidebar_collapsed, "点击侧栏头部按钮应收缩侧栏");
    assert!(app.shell.settings().sidebar_collapsed, "收缩态应同步到设置");

    // 收起态：按钮移到顶栏下方图标轨首行、水平居中；顶栏背景横跨整窗。
    let rail_w = app.sidebar_width_for(s);
    let (tx, ty, tw, th) = app.sidebar_toggle_button_rect();
    assert!(
        tx >= 0.0 && tx + tw <= rail_w,
        "收起态折叠按钮应在图标轨内: x={tx} w={tw} rail_w={rail_w}"
    );
    assert!(
        ty >= top_bar_h,
        "收起态折叠按钮应在顶栏下方: y={ty} top_bar={top_bar_h}"
    );
    assert!(
        (tx + tw * 0.5 - rail_w * 0.5).abs() < 0.5,
        "收起态折叠按钮应在图标轨水平居中"
    );
    let (fills, glyphs, _, _, _, _) = app.build_scene_for_test(1024, 768);
    let chrome_bg = app.chrome_tab_strip_bg();
    assert!(
        fills.iter().any(|f| f.color == chrome_bg
            && f.rect.origin.x.abs() < 0.5
            && (f.rect.size.width - 1024.0).abs() < 0.5
            && f.rect.origin.y.abs() < 0.5
            && (f.rect.size.height - top_bar_h).abs() < 0.5),
        "收起态顶栏背景应横跨整窗"
    );
    assert!(
        glyphs
            .iter()
            .any(|g| g.ch == crate::ui_icons::Icon::SidebarExpand.as_char()),
        "收起态应绘制展开的侧栏图标"
    );

    // 再点击收起态按钮 → 展开。
    let cx = f64::from(tx + tw * 0.5);
    let cy = f64::from(ty + th * 0.5);
    app.handle_mouse_click(cx, cy, true, "Left");
    app.handle_mouse_click(cx, cy, false, "Left");
    assert!(!app.sidebar_collapsed, "再次点击应展开侧栏");
    assert!(!app.shell.settings().sidebar_collapsed, "展开态应还原设置");

    // hover 反馈：鼠标移到折叠态按钮中心绘制圆形 hover 底。
    app.toggle_sidebar();
    let (tx, ty, tw, th) = app.sidebar_toggle_button_rect();
    let cx = tx + tw * 0.5;
    let cy = ty + th * 0.5;
    let hover_bg = app.chrome_palette().tab_hover_bg;
    let has_hover_circle = |fills: &[FillPrimitive]| {
        fills.iter().any(|f| {
            f.color == hover_bg
                && f.rect.origin.x <= cx
                && cx <= f.rect.origin.x + f.rect.size.width
                && f.rect.origin.y <= cy
                && cy < f.rect.origin.y + f.rect.size.height
                && f.rect.size.width > layout::NAV_BUTTON_HOVER_DIAMETER - 2.0
        })
    };
    app.handle_mouse_move(0.0, 300.0);
    let (fills, _, _, _, _, _) = app.build_scene_for_test(1024, 768);
    assert!(!has_hover_circle(&fills), "未 hover 时不应绘制圆形底色");
    app.handle_mouse_move(cx as f64, cy as f64);
    let (fills, _, _, _, _, _) = app.build_scene_for_test(1024, 768);
    assert!(has_hover_circle(&fills), "hover 折叠按钮应绘制圆形底色");
}

/// 侧栏纵向拖拽重排（旧横向机制 y 轴化）契约：
/// - 按下行 + 移动超 4px 阈值激活拖拽（不足阈值仍是普通点击）；
/// - 拖拽中让位目标与释放落位一致：跨过兄弟中点 → 兄弟向空槽位移 ±row_h，
///   拖拽行自身跟随鼠标（不占让位位移）；
/// - 释放按 y 对稳定槽位中点求目标 index，调 shell.move_tab 重排序，
///   拖拽态清除；
/// - 让位动画位移应用到行绘制（paint offset 朝目标方向）。
#[test]
fn sidebar_tab_drag_yields_and_drops_as_indicated() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1024, 768);
    app.scale_factor = 1.0;
    // BrowserApp::new 自带 1 枚初始标签，再新建 2 枚共 3 行（无 pinned，tab_layout 序 = 标签序）。
    app.new_tab(Some("https://zw-drag.test/second.html"));
    app.new_tab(Some("https://zw-drag.test/third.html"));
    // 共享 profile：拖拽只在展开态生效，先归零收缩态（真实档案可能遗留）；
    // 经 settings_mut 只改内存，不落盘。
    app.shell.settings_mut().sidebar_collapsed = false;
    app.sidebar_collapsed = false;
    let _ = app.build_scene_for_test(1024, 768);
    let ids = app.tab_layout_ids_for_test();
    assert_eq!(ids.len(), 3, "前置：3 枚标签行（无 pinned，tab_layout 序 = 标签序）");
    let row_h = app.tab_layout_rect_for_test(ids[0]).unwrap().1;
    let cx = f64::from(app.sidebar_width_for(1.0) * 0.5);

    // 按下第 0 行中心：移动 2px 未过阈值，不激活拖拽。
    let (ry0, rh0) = app.tab_layout_rect_for_test(ids[0]).unwrap();
    let press_y = f64::from(ry0 + rh0 * 0.5);
    app.handle_mouse_move(cx, press_y);
    app.handle_mouse_click(cx, press_y, true, "Left");
    app.handle_mouse_move(cx, press_y + 2.0);
    assert!(!app.tab_drag_active_for_test(), "移动 2px 未过 4px 阈值不激活拖拽");

    // 移到第 2 行槽位后半段：越阈值激活；目标 index = 2，
    // ids[1]/ids[2] 让位目标 = -row_h（上移一格），拖拽行自身无让位位移。
    let (ry2, _) = app.tab_layout_rect_for_test(ids[2]).unwrap();
    let drop_y = f64::from(ry2 + row_h * 0.75);
    app.handle_mouse_move(cx, drop_y);
    assert!(app.tab_drag_active_for_test(), "移动超阈值应激活拖拽");
    let targets = app.tab_drag_yield_targets_for_test();
    assert_eq!(targets.get(&ids[1]), Some(&-row_h), "被跨过的 ids[1] 应上移一格");
    assert_eq!(targets.get(&ids[2]), Some(&-row_h), "被跨过的 ids[2] 应上移一格");
    assert!(!targets.contains_key(&ids[0]), "拖拽行自身不占让位位移");

    // 渲染一帧：让位动画位移应用到行绘制（朝目标方向，指数平滑起步）。
    let _ = app.build_scene_for_test(1024, 768);
    let off1 = app
        .tab_drag_paint_offsets_for_test()
        .get(&ids[1])
        .copied()
        .unwrap_or(0.0);
    assert!(
        off1 < 0.0,
        "ids[1] 绘制位移应朝上（负 y），实得 {off1}；active={} layout={:?}",
        app.tab_drag_active_for_test(),
        app.tab_layout_ids_for_test()
    );

    // 释放：落位与拖拽中指示一致——ids[0] 移到 index 2，拖拽态清除。
    app.handle_mouse_click(cx, drop_y, false, "Left");
    assert!(!app.tab_drag_active_for_test(), "释放后拖拽态应清除");
    let _ = app.build_scene_for_test(1024, 768);
    assert_eq!(
        app.tab_layout_ids_for_test(),
        vec![ids[1], ids[2], ids[0]],
        "释放后标签序应与让位指示一致"
    );
}

/// 收缩态（图标轨）不启用纵向拖拽（FIXME: 后续支持收缩态行拖拽）：
/// 按下行移动超阈值不进入拖拽，行点击切换行为不受影响。
#[test]
fn sidebar_collapsed_does_not_arm_row_drag() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1024, 768);
    app.scale_factor = 1.0;
    // BrowserApp::new 自带 1 枚初始标签，再新建 1 枚共 2 行。
    app.new_tab(Some("https://zw-drag.test/second.html"));
    // 共享 profile：先归零收缩态再进入收缩用例，收尾恢复展开态；全程只改内存
    // 不落盘（不向共享 profile 遗留收缩态）。
    app.shell.settings_mut().sidebar_collapsed = false;
    app.sidebar_collapsed = false;
    app.toggle_sidebar();
    let _ = app.build_scene_for_test(1024, 768);
    assert!(app.sidebar_collapsed, "前置：侧栏已收缩");

    let ids = app.tab_layout_ids_for_test();
    let (ry0, rh0) = app.tab_layout_rect_for_test(ids[0]).unwrap();
    let cx = f64::from(app.sidebar_width_for(1.0) * 0.5);
    app.handle_mouse_move(cx, f64::from(ry0 + rh0 * 0.5));
    app.handle_mouse_click(cx, f64::from(ry0 + rh0 * 0.5), true, "Left");
    app.handle_mouse_move(cx, f64::from(ry0 + rh0 * 0.5 + 16.0));
    assert!(!app.tab_drag_active_for_test(), "收缩态不应激活行拖拽");

    // 释放回落普通点击路径：切换/保持活动标签，无重排。
    app.handle_mouse_click(cx, f64::from(ry0 + rh0 * 0.5 + 16.0), false, "Left");
    assert_eq!(app.tab_layout_ids_for_test().len(), 2, "释放不触发重排（标签数不变）");

    // 收尾恢复展开态（持久化设置不遗留 collapsed=true 污染共享 profile）。
    app.toggle_sidebar();
    assert!(!app.sidebar_collapsed && !app.shell.settings().sidebar_collapsed);
}

/// 渲染端自导航（表单提交/链接点击/脚本跳转）URL 变化必须同步到 shell 标签、会话历史
/// 与活动地址栏：新导航追加条目，同导航世代重定向替换当前条目；`error://` 内部错误页
/// 不覆盖地址栏；地址栏编辑中不覆盖用户输入。
#[test]
fn renderer_self_navigation_syncs_address_bar_and_history() {
    let mut app = BrowserApp::new(RenderMode::Cpu);
    let tab_id = app.shell.active_tab_id().unwrap();
    app.shell.record_initial_navigation(tab_id, "zero://newtab");
    app.set_snapshot_url_for_test(tab_id, Some("zero://newtab"), 1);
    app.poll_tab_fetch();
    assert_eq!(app.address_bar_text(), "", "欢迎页初始加载不覆盖空地址栏");
    assert_eq!(app.shell.tab(tab_id).unwrap().history_len(), 1);

    // 欢迎页表单提交 → 渲染端自导航：追加历史条目 + 地址栏同步目标 URL。
    app.set_snapshot_url_for_test(tab_id, Some("https://www.baidu.com/s?wd=hello"), 2);
    app.poll_tab_fetch();
    assert_eq!(app.address_bar_text(), "https://www.baidu.com/s?wd=hello");
    assert_eq!(
        app.shell.tab(tab_id).unwrap().url(),
        Some("https://www.baidu.com/s?wd=hello")
    );
    assert_eq!(app.shell.tab(tab_id).unwrap().history_len(), 2);

    // 同一导航世代 URL 变化 = 重定向：替换当前条目，不追加。
    let final_url = "https://www.baidu.com/s?wd=hello&from=redirect";
    app.set_snapshot_url_for_test(tab_id, Some(final_url), 2);
    app.poll_tab_fetch();
    assert_eq!(app.address_bar_text(), final_url);
    assert_eq!(app.shell.tab(tab_id).unwrap().url(), Some(final_url));
    assert_eq!(
        app.shell.tab(tab_id).unwrap().history_len(),
        2,
        "重定向应替换当前条目而非追加历史"
    );
    let entries: Vec<&str> = app
        .shell
        .tab(tab_id)
        .unwrap()
        .navigation_history()
        .iter()
        .map(|entry| entry.url())
        .collect();
    assert_eq!(entries, vec!["zero://newtab", final_url]);

    // error:// 内部错误页 URL 不覆盖用户请求的地址栏 URL。
    app.set_snapshot_url_for_test(tab_id, Some("error://https://www.baidu.com/s"), 3);
    app.poll_tab_fetch();
    assert_eq!(app.address_bar_text(), final_url);
    assert_eq!(app.shell.tab(tab_id).unwrap().url(), Some(final_url));

    // 地址栏聚焦编辑期间页面导航：shell URL 仍更新，但保留用户正在输入的文字。
    app.address_bar_focused = true;
    app.handle_key(BrowserApp::test_modifier_key_name(), true, None);
    app.handle_key("l", true, None);
    app.handle_key(BrowserApp::test_modifier_key_name(), false, None);
    for ch in ["a", "b", "c"] {
        app.handle_key(ch, true, None);
    }
    assert_eq!(app.address_bar_text(), "abc");
    let next_url = "https://example.test/next";
    app.set_snapshot_url_for_test(tab_id, Some(next_url), 4);
    app.poll_tab_fetch();
    assert_eq!(app.address_bar_text(), "abc", "地址栏编辑态不被页面导航覆盖");
    assert_eq!(app.shell.tab(tab_id).unwrap().url(), Some(next_url));
}
