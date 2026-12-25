//! 缩放持久化回归：主菜单百分比段复位 100% 后，默认缩放应持久化为 100%。

use super::*;

/// 回归：default_zoom=1.1 时，经主菜单 Zoom 行复位 100% 后再启动，
/// 未记录按站点缩放的页面应按 100% 打开，而不是回落到旧的 110%。
#[test]
#[serial_test::serial]
fn menu_zoom_reset_persists_default_zoom_for_next_start() {
    let dir = std::env::temp_dir().join(format!("zw-zoom-reset-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create isolated config dir");
    // SAFETY: 测试进程内独占消费（同 feedback_page_lists_reports_deletes_and_exports_zip_via_download 先例），
    // BrowserApp::new 加载 profile 前置位，测试尾清理。
    unsafe {
        std::env::set_var("ZERO_CONFIG_DIR", &dir);
    }

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 1.0;
    app.shell.apply_settings(|settings| {
        settings.default_zoom = 1.1;
        settings.zoom_by_origin.clear();
    });
    // 未记录站点按 default_zoom 打开（110%）。
    app.navigate_to("https://example.com/");
    assert!(
        (app.shell.zoom() - 1.1).abs() < 1e-4,
        "zoom before menu reset={}",
        app.shell.zoom()
    );

    // 打开主菜单，点击 Zoom 行中间百分比段（复位 100%）。
    let (btn_x, btn_y, btn_w, bar_h) = app.toolbar_menu_button_rect_for_test();
    let cx = (btn_x + btn_w * 0.5) as f64;
    let cy = (btn_y + bar_h * 0.5) as f64;
    app.handle_mouse_click(cx, cy, true, "Left");
    app.handle_mouse_click(cx, cy, false, "Left");
    assert!(app.is_context_menu_visible_for_test(), "browser menu should open");
    let zoom_idx = app
        .context_menu_item_index_for_test("browser_menu_zoom")
        .expect("main menu should contain zoom row");
    let s = app.scale_factor;
    let reset_x = (app.context_menu_x_for_test() + layout::CONTEXT_MENU_WIDTH * s * 0.5) as f64;
    let reset_y = (app.context_menu_y_for_test()
        + app.context_menu_row_y(zoom_idx)
        + layout::CONTEXT_MENU_ROW_HEIGHT * s * 0.5) as f64;
    app.handle_mouse_click(reset_x, reset_y, true, "Left");

    assert!(
        (app.shell.zoom() - 1.0).abs() < 1e-6,
        "zoom after menu reset={}",
        app.shell.zoom()
    );
    assert!(
        (app.shell.settings().default_zoom - 1.0).abs() < 1e-6,
        "default_zoom after menu reset={}",
        app.shell.settings().default_zoom
    );

    // 模拟下次启动：重新加载持久化设置，未记录站点应按 100% 打开。
    drop(app);
    let mut restarted = BrowserApp::new(RenderMode::Cpu);
    assert!((restarted.shell.settings().default_zoom - 1.0).abs() < 1e-6);
    restarted.navigate_to("https://example.org/");
    assert!(
        (restarted.shell.zoom() - 1.0).abs() < 1e-6,
        "zoom after restart={}",
        restarted.shell.zoom()
    );

    // SAFETY: 测试尾恢复环境（同先例），临时目录清理。
    unsafe {
        std::env::remove_var("ZERO_CONFIG_DIR");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 回归：无修饰键的裸 `-`/`+`/`0` 缩放快捷键必须走 `apply_page_zoom_change`，
/// 同步 renderer 视口（dsf + CSS 视口）并按站点持久化，否则滚动回退会用新缩放
/// 变换旧视口布局的图元，页面缩小并错位。
#[test]
#[serial_test::serial]
fn bare_zoom_shortcuts_sync_render_zoom_and_viewport() {
    let dir = std::env::temp_dir().join(format!("zw-bare-zoom-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create isolated config dir");
    // SAFETY: 测试进程内独占消费，测试尾清理。
    unsafe {
        std::env::set_var("ZERO_CONFIG_DIR", &dir);
    }

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (1280, 900);
    app.scale_factor = 2.0;
    app.shell.apply_settings(|settings| {
        settings.default_zoom = 1.0;
        settings.zoom_by_origin.clear();
    });
    app.navigate_to("https://example.com/");
    app.sync_webview_viewport();
    let tab_id = app.shell.active_tab_id().expect("active tab");
    let viewport_100 = app.webview_logical_size_for_tab(tab_id).expect("logical viewport");

    for _ in 0..2 {
        app.handle_key("-", true, None);
        app.handle_key("-", false, None);
    }
    assert!(
        (app.shell.zoom() - 0.8).abs() < 1e-4,
        "bare '-' zoom={}",
        app.shell.zoom()
    );
    assert!(
        (app.page_render_scale_for_test() - 1.6).abs() < 1e-4,
        "render scale={}",
        app.page_render_scale_for_test()
    );
    let synced = app
        .webview_logical_size_for_tab(tab_id)
        .expect("logical viewport after zoom");
    assert_ne!(synced, viewport_100, "zoom must push the new CSS viewport to renderer");
    assert_eq!(
        synced,
        app.content_logical_size(),
        "renderer viewport must match zoomed layout size"
    );
    let stored = app
        .shell
        .settings()
        .zoom_by_origin
        .get("https://example.com")
        .copied()
        .unwrap_or(0.0);
    assert!(
        (stored - 0.8).abs() < 1e-4,
        "bare '-' must persist site zoom, got {stored}"
    );

    app.handle_key("0", true, None);
    app.handle_key("0", false, None);
    assert!(
        (app.shell.zoom() - 1.0).abs() < 1e-6,
        "bare '0' zoom={}",
        app.shell.zoom()
    );
    assert_eq!(
        app.webview_logical_size_for_tab(tab_id),
        Some(viewport_100),
        "reset must restore the 100% CSS viewport"
    );

    // SAFETY: 测试尾恢复环境，临时目录清理。
    unsafe {
        std::env::remove_var("ZERO_CONFIG_DIR");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
