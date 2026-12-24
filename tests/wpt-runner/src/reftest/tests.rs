use super::*;

/// R329：`@font-face` 自定义字体加载端到端验证。
///
/// CSS 声明 `@font-face { font-family: "R329Alias"; src: url("Ahem.ttf"); }`，
/// 基目录指向 `tests/wpt-runner/fonts/`（含真实 Ahem.ttf）。`load_font_faces_into`
/// 应解析 src、加载字体、并把**声明族名** "R329Alias" 注册为别名（与字体内部名
/// "Ahem" 不同）。`build_font_resolver` 须含 "R329Alias" → font_id。
#[test]
fn test_font_face_loads_custom_family_alias() {
    let fonts_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
    let ahem = fonts_dir.join("Ahem.ttf");
    if !ahem.exists() {
        // 无 Ahem.ttf 的环境（如 CI 缺字体）跳过，不计失败
        eprintln!("[R329] Ahem.ttf missing, skipping @font-face load test");
        return;
    }
    let css = r#"@font-face { font-family: "R329Alias"; src: url("Ahem.ttf"); }"#;
    let mut loader = create_font_loader();
    load_font_faces_into(&mut loader, Some(&fonts_dir), css);
    let resolver = loader.build_font_resolver();
    assert!(
        resolver.contains_key("R329Alias"),
        "@font-face declared family 'R329Alias' must resolve to a loaded font_id; \
             resolver keys: {:?}",
        resolver.keys().collect::<Vec<_>>()
    );
}

#[test]
fn font_face_loads_base64_data_uri() {
    use base64::Engine;

    let ahem = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts/Ahem.ttf");
    let Ok(bytes) = std::fs::read(ahem) else {
        return;
    };
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    let css = format!("@font-face {{ font-family: DataFont; src: url(data:font/ttf;base64,{encoded}); }}");
    let mut loader = create_font_loader();
    load_font_faces_into(&mut loader, None, &css);

    assert!(loader.build_font_resolver().contains_key("DataFont"));
}

/// R329：本地路径解析不把 data:/http: 源误当文件路径。
#[test]
fn test_font_face_resolves_local_and_skips_remote() {
    let css = r#"@font-face { font-family: "Remote"; src: url("https://example.com/x.woff"); }"#;
    let faces = extract_font_faces(css);
    assert_eq!(faces.len(), 1);
    // 远程源无法解析到本地路径
    assert!(resolve_font_src("https://example.com/x.woff", None).is_none());
    assert!(resolve_font_src("data:application/font-woff;base64,AAAA", None).is_none());
    // 相对路径需 base_dir
    assert!(resolve_font_src("rel.woff", None).is_none());
}

/// 验证 position:relative + top 偏移是否正确应用。
/// 测试：border-bottom 96px black + height 96px = 空顶 + 黑底
/// 参考：background black + height 96px + position:relative; top:96px = 空顶 + 黑底
/// 两者应在视觉上相同（black 在下半部分）。
#[test]
fn test_reftest_relative_top_offset() {
    // First, verify the test HTML renders correctly: black at bottom half
    let test_only = ReftestCase {
            id: "test/border-bottom-only".into(),
            test_html: "<html><body style=\"margin:0\"><div style=\"border-bottom: 96px solid black; height: 96px; width: 96px;\"></div></body></html>".into(),
            // Same HTML as ref - should match itself
            ref_html: "<html><body style=\"margin:0\"><div style=\"border-bottom: 96px solid black; height: 96px; width: 96px;\"></div></body></html>".into(),
            css: String::new(),
            is_match: true,
            ref_base_dir: None,
            // 内联案恒 HTML 文档形态（刀k448 xml_form 默认 false）。
            test_xml_form: false,
            ref_xml_form: false,
        };
    let config = ReftestConfig::default();
    let result = run_reftest(&test_only, &config);
    assert!(result.passed, "Self-comparison should always pass: {}", result.message);

    // Now verify the reference renders the same visual: black div offset down
    let case = ReftestCase {
            id: "test/relative-top".into(),
            test_html: "<html><body style=\"margin:0\"><div style=\"border-bottom: 96px solid black; height: 96px; width: 96px;\"></div></body></html>".into(),
            ref_html: "<html><body style=\"margin:0\"><div style=\"background-color: black; height: 96px; width: 96px; position: relative; top: 96px;\"></div></body></html>".into(),
            css: String::new(),
            is_match: true,
            ref_base_dir: None,
            // 内联案恒 HTML 文档形态（刀k448 xml_form 默认 false）。
            test_xml_form: false,
            ref_xml_form: false,
        };
    let result = run_reftest(&case, &config);
    assert!(
        result.passed,
        "position:relative + top:96px should produce same visual as border-bottom: {}",
        result.message
    );
}

#[test]
fn test_reftest_identical_pages() {
    let case = ReftestCase {
        id: "test/identical".into(),
        test_html: "<html><body><div style=\"width:100px;height:50px;background:red;\">A</div></body></html>".into(),
        ref_html: "<html><body><div style=\"width:100px;height:50px;background:red;\">A</div></body></html>".into(),
        css: String::new(),
        is_match: true,
        ref_base_dir: None,
        // 内联案恒 HTML 文档形态（刀k448 xml_form 默认 false）。
        test_xml_form: false,
        ref_xml_form: false,
    };
    let config = ReftestConfig::default();
    let result = run_reftest(&case, &config);
    assert!(result.passed, "Identical pages should match: {}", result.message);
}

#[test]
fn test_reftest_different_pages() {
    let case = ReftestCase {
        id: "test/different".into(),
        test_html: "<html><body><div style=\"width:100px;height:50px;background:red;\">A</div></body></html>".into(),
        ref_html: "<html><body><div style=\"width:100px;height:50px;background:blue;\">B</div></body></html>".into(),
        css: String::new(),
        is_match: true,
        ref_base_dir: None,
        // 内联案恒 HTML 文档形态（刀k448 xml_form 默认 false）。
        test_xml_form: false,
        ref_xml_form: false,
    };
    let config = ReftestConfig::default();
    let result = run_reftest(&case, &config);
    assert!(!result.passed, "Different pages should not match: {}", result.message);
}

#[test]
fn test_reftest_mismatch_mode() {
    let case = ReftestCase {
            id: "test/mismatch".into(),
            test_html: "<html><body style=\"margin:0\"><div style=\"width:100%;height:100%;background:red;\">Red</div></body></html>".into(),
            ref_html: "<html><body style=\"margin:0\"><div style=\"width:100%;height:100%;background:blue;\">Blue</div></body></html>".into(),
            css: String::new(),
            is_match: false,
            ref_base_dir: None,
            // 内联案恒 HTML 文档形态（刀k448 xml_form 默认 false）。
            test_xml_form: false,
            ref_xml_form: false,
        };
    let config = ReftestConfig::default();
    let result = run_reftest(&case, &config);
    assert!(
        result.passed,
        "Different pages should pass mismatch: {}",
        result.message
    );
}

/// R5231：mismatch 地板 0.0001→0.00005（48px→24px @ 800×600）——小面积真结构差
/// （如 empty-string-symbol 缺 "1." marker 墨迹 33px，maxch=255）应判不匹配通过；
/// 仍低于地板的近零差（<24px）维持 fail。两侧边界各锚一例。
#[test]
fn test_mismatch_small_structural_diff_boundary() {
    // 6×6 实心红方块 = 36px ∈ (24, 48]——旧地板下误判 fail、新地板应通过。
    let small_diff = ReftestCase {
            id: "test/mismatch-small-structural".into(),
            test_html: "<html><body style=\"margin:0\"><div style=\"position:absolute;width:6px;height:6px;background:red\"></div></body></html>".into(),
            ref_html: "<html><body style=\"margin:0\"></body></html>".into(),
            css: String::new(),
            is_match: false,
            ref_base_dir: None,
            // 内联案恒 HTML 文档形态（刀k448 xml_form 默认 false）。
            test_xml_form: false,
            ref_xml_form: false,
        };
    let result = run_reftest(&small_diff, &ReftestConfig::default());
    assert!(
        result.passed,
        "36px structural diff should pass mismatch (floor 24px): {}",
        result.message
    );

    // 2×2 = 4px（AA 边缘至多 ~12px）仍低于 24px 地板 → 维持 fail。
    let tiny_diff = ReftestCase {
            id: "test/mismatch-tiny".into(),
            test_html: "<html><body style=\"margin:0\"><div style=\"position:absolute;width:2px;height:2px;background:red\"></div></body></html>".into(),
            ref_html: "<html><body style=\"margin:0\"></body></html>".into(),
            css: String::new(),
            is_match: false,
            ref_base_dir: None,
            // 内联案恒 HTML 文档形态（刀k448 xml_form 默认 false）。
            test_xml_form: false,
            ref_xml_form: false,
        };
    let result = run_reftest(&tiny_diff, &ReftestConfig::default());
    assert!(
        !result.passed,
        "Sub-floor diff should not pass mismatch: {}",
        result.message
    );
}

/// R1991：`--media print` 端到端接线验证（DC-12 @media print 级联）。
///
/// 同一页面声明 `@media screen { body: blue } @media print { body: red }`：
/// `ReftestConfig.media_type = Screen` 渲染蓝底，`Print` 渲染红底。两 framebuffer
/// 应显著不同 → 证明 config.media_type 经 `pipeline.set_media_type` →
/// `StyleSystem.set_media_type` 触达级联过滤（@media print/screen 规则按渲染媒体类型生效）。
#[test]
fn test_media_type_print_applies_print_rules() {
    let html = concat!(
        "<html><head><style>",
        "@media screen { body { background-color: blue; } }",
        "@media print  { body { background-color: red;  } }",
        "</style></head>",
        "<body style=\"margin:0\"><div style=\"width:100%;height:100%;\"></div></body></html>"
    );
    let screen_cfg = ReftestConfig {
        media_type: zero_css_parser::media_query::MediaType::Screen,
        ..Default::default()
    };
    let print_cfg = ReftestConfig {
        media_type: zero_css_parser::media_query::MediaType::Print,
        ..Default::default()
    };

    let screen_fb = render_to_framebuffer_with_base(html, "", &screen_cfg, None);
    let print_fb = render_to_framebuffer_with_base(html, "", &print_cfg, None);

    // Screen(蓝) vs Print(红) 整页背景不同 → diff_pixel_count 应远大于 0。
    let (diff_pixels, _) = compare_pixels(&screen_fb, &print_fb, 5);
    assert!(
        diff_pixels > 100,
        "Screen vs Print render must differ (media_type wiring broken): diff_pixels={diff_pixels}"
    );
}

/// R3270（#5）：`--gpu` 路径真 GPU 渲染——红块页面 GPU framebuffer 中心应为红，
/// 且与 CPU 渲染逐像素一致（GPU 支持子集：不透明无 clip/blend/滤镜）。
#[test]
fn test_gpu_render_matches_cpu_for_supported_scene() {
    let html = concat!(
        "<html><body style=\"margin:0\">",
        "<div style=\"width:40px;height:40px;background:#f00;\"></div>",
        "</body></html>"
    );
    let cfg = ReftestConfig::default();
    let cpu_fb = render_to_framebuffer_with_base(html, "", &cfg, None);
    let gpu_fb = render_to_framebuffer_gpu_with_base(html, "", &cfg, None);
    // GPU framebuffer 尺寸一致
    assert_eq!((gpu_fb.width, gpu_fb.height), (cpu_fb.width, cpu_fb.height));
    // 红块中心 (20,20) 应为红
    let b = (20 * cpu_fb.width as usize + 20) * 4;
    assert_eq!(&gpu_fb.data[b..b + 3], &[255, 0, 0], "GPU 红块中心应为红");
    // 与 CPU 全帧逐像素一致（容差 0——#2 修复后 headless 直通 byte）
    let (diff_pixels, max_channel) = compare_pixels(&cpu_fb, &gpu_fb, 0);
    assert_eq!(
        diff_pixels, 0,
        "GPU 与 CPU 渲染应逐像素一致（支持子集），diff={diff_pixels} max_channel={max_channel}"
    );
}

/// 递归算 LayoutBox 树的最大 abs bottom（镜像 pipeline.rs `layout_extent_y`）。
/// 供 R2000 端到端分页测试量 layout extent。
fn r2000_max_abs_bottom(b: &zero_layout_engine::types::LayoutBox, parent_offset_y: f32) -> f32 {
    let abs_top = parent_offset_y + b.y;
    let mut max_y = abs_top + b.height;
    for child in &b.children {
        max_y = max_y.max(r2000_max_abs_bottom(child, abs_top));
    }
    max_y
}

/// R2000/R2005/R2014 Print 测试共享互斥锁。
///
/// 这些测试通过 `std::env::set_var` 操作进程全局的 Print kill-switch
/// （`ZW_PRINT_PAGINATE` / `ZW_PRINT_TALL_FB`）。cargo 默认多线程跑测试时，
/// 同进程各线程共享环境变量 → 并发 set/remove 互相覆盖，致 r2000 实测
/// `extent_off == extent_on`（kill-switch 失效，分页未关）假失败。串行化这组
/// 测试消除 env 竞态（其余测试仍并发）。单线程 `--test-threads=1` 复现零失败
/// 印证本根因。根治需把 kill-switch 从 env 改为 `RenderConfig` 字段（多会话）。
static PRINT_ENV_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// R2000：Print 分页端到端验证（经完整 parse→cascade→layout→paginate 管线，真实 HTML）。
///
/// Print 模式 + `page-break-before:always` → 分页 post-process（R2000 default-on）
/// 把第二个 div（green）推到 A4 页边界（≈1122.5）→ layout extent 从 ~150 增到 ~1172。
/// 对比 pagination-off（env `ZW_PRINT_PAGINATE=0`）→ extent 显著增大（>900px）证全管线分页生效。
/// 注：framebuffer 按 viewport_height 创建（高内容裁剪），故量 **layout root extent** 非 fb.height。
#[test]
fn r2000_print_pagination_end_to_end_layout_extent_grows() {
    let _env_guard = PRINT_ENV_MUTEX.lock().unwrap();
    let html = concat!(
        // DOCTYPE 归位 standards 语义（R4443 quirks body-fills-html 回归归位，与渲染流对
        // 11 个 lib 测试页的处理同款）：无 DOCTYPE 时 quirks body auto 高 fills ICB＝600，
        // 分页关臂 extent 被抬高致本断言恒假；本测试原意即 standards 域（分页关 extent
        // 由内容驱动 150、开臂由分页内容驱动）。
        "<!DOCTYPE html><html><body style=\"margin:0\">",
        "<div style=\"width:100px;height:100px;background:red\"></div>",
        "<div style=\"width:100px;height:50px;background:green;page-break-before:always\"></div>",
        "</body></html>"
    );
    let print_cfg = ReftestConfig {
        media_type: zero_css_parser::media_query::MediaType::Print,
        ..Default::default()
    };
    // 分页关（kill-switch）。
    unsafe {
        std::env::set_var("ZW_PRINT_PAGINATE", "0");
    }
    let (_fb_off, root_off, _) = render_to_framebuffer_with_layout_with_base(html, "", &print_cfg, None);
    let extent_off = r2000_max_abs_bottom(&root_off, 0.0);

    // 分页开（default-on：移除 env 即启用）。
    unsafe {
        std::env::remove_var("ZW_PRINT_PAGINATE");
    }
    let (_fb_on, root_on, _) = render_to_framebuffer_with_layout_with_base(html, "", &print_cfg, None);
    let extent_on = r2000_max_abs_bottom(&root_on, 0.0);

    assert!(
        extent_on > extent_off + 900.0,
        "分页须使 layout extent 显著增大（B 推到 A4 页边界 1122.5）: off={extent_off} on={extent_on}"
    );
}

/// R2005 P5 bounded：`ZW_PRINT_TALL_FB=1` + Print 模式 → framebuffer 高度按 page-aligned
/// doc extent（tall），让分页可视化（默认 viewport 600 会裁掉 >600 的分页内容）。
/// default-off（env 未设）→ framebuffer 高度 = viewport（零影响现有 print 测试）。
#[test]
fn r2005_print_tall_framebuffer_env_grows_height() {
    let _env_guard = PRINT_ENV_MUTEX.lock().unwrap();
    let html = concat!(
        "<html><body style=\"margin:0\">",
        "<div style=\"width:100px;height:100px;background:red\"></div>",
        "<div style=\"width:100px;height:50px;background:green;page-break-before:always\"></div>",
        "</body></html>"
    );
    let print_cfg = ReftestConfig {
        media_type: zero_css_parser::media_query::MediaType::Print,
        ..Default::default()
    };
    // default-off：framebuffer 高度 = viewport（600）。
    unsafe {
        std::env::remove_var("ZW_PRINT_TALL_FB");
    }
    let (fb_off, _root, _) = render_to_framebuffer_with_layout_with_base(html, "", &print_cfg, None);
    assert_eq!(fb_off.height, 600, "default-off 须用 viewport 高度");

    // env=1：framebuffer 高度 = page-aligned extent（B 推到 1122.5 → 2 页 → ceil×1122.5≈2245）。
    unsafe {
        std::env::set_var("ZW_PRINT_TALL_FB", "1");
    }
    let (fb_on, _root_on, _) = render_to_framebuffer_with_layout_with_base(html, "", &print_cfg, None);
    unsafe {
        std::env::remove_var("ZW_PRINT_TALL_FB");
    }
    assert!(
        fb_on.height > 1100,
        "ZW_PRINT_TALL_FB=1 须按 page-aligned extent 渲染 tall framebuffer，got height={}",
        fb_on.height
    );
    assert!(fb_on.height > fb_off.height, "tall framebuffer 须高于 viewport");
}

/// R2014 综合集成验证：Print 模式下 @page `{ size: A4; margin: 2cm }` 同时驱动
/// ① 根布局宽 = 页内容宽（R2013 layout-width-for-print：A4 宽 793.7 − 2×2cm(75.59) ≈ 642.5，
///    **非** viewport 800），② 自定义页高驱动分页（R2010 size + R1999/R2000 pagination）。
/// 端到端经全管线（parse → cascade → @page 解析 → layout → paginate），验 R2010/R2011/R2013
/// 三切片在真实 @page 文档上**协同**生效（单元测试各切片独立，未验协同）。
/// 镜像 R2000 e2e 方法论（端到端可发单元测试漏的集成 bug，如 R2000 匿名包装盒）。
fn r2014_max_box_width(b: &zero_layout_engine::types::LayoutBox) -> f32 {
    let mut max_w = b.width.max(b.content_width);
    for child in &b.children {
        max_w = max_w.max(r2014_max_box_width(child));
    }
    max_w
}

#[test]
fn r2014_print_page_size_margin_width_integration_end_to_end() {
    let _env_guard = PRINT_ENV_MUTEX.lock().unwrap();
    // @page A4 + 2cm margin：页内容宽 = 793.7 − 151.18 ≈ 642.5。body margin:0 消默认 8px。
    // 三 div：red（页 0）+ green（page-break-before→页 1）+ blue（页 1）。width:100% 撑满页内容宽。
    let html = concat!(
        "<html><head><style>",
        "@page { size: A4; margin: 2cm; }",
        "body { margin: 0; }",
        "div { width: 100%; }",
        "</style></head><body>",
        "<div style=\"height:100px;background:red\"></div>",
        "<div style=\"height:100px;background:green;page-break-before:always\"></div>",
        "<div style=\"height:100px;background:blue\"></div>",
        "</body></html>"
    );
    let print_cfg = ReftestConfig {
        media_type: zero_css_parser::media_query::MediaType::Print,
        ..Default::default()
    };
    let screen_cfg = ReftestConfig::default();

    unsafe {
        std::env::remove_var("ZW_PRINT_PAGINATE");
    }
    let (_fb_p, root_p, _) = render_to_framebuffer_with_layout_with_base(html, "", &print_cfg, None);
    let (_fb_s, root_s, _) = render_to_framebuffer_with_layout_with_base(html, "", &screen_cfg, None);

    let max_w_print = r2014_max_box_width(&root_p);
    let max_w_screen = r2014_max_box_width(&root_s);
    let a4_content_w = 210.0 / 25.4 * 96.0 - 2.0 * (2.0 * 96.0 / 2.54);

    // R2013：Print 模式根布局宽 = 页内容宽（≈642.5），非 viewport 800。
    assert!(
        (max_w_print - a4_content_w).abs() < 8.0,
        "Print max box width 须 = A4 内容宽 {a4_content_w:.1}（R2013 layout-width-for-print），got {max_w_print:.1}"
    );
    // Screen 模式：根布局宽仍 = viewport（800），证 R2013 仅 Print 触发（Screen 零回归）。
    assert!(
        max_w_screen > a4_content_w + 50.0,
        "Screen max box width 须 = viewport 800（不受 @page 影响），got {max_w_screen:.1}"
    );

    // R2010 + R1999/R2000：自定义 A4 页高 + 分页 → green 推到页 1（extent > 1 页）。
    let extent_print = r2000_max_abs_bottom(&root_p, 0.0);
    assert!(
        extent_print > 1000.0,
        "Print extent 须跨页（green 推到 A4 页 1 边界 1122.5），got {extent_print:.1}"
    );
}

/// R2022：vertical-rl 文本朝向实证（R5467 后翻转——R1050/R1052「4-layer deadlock」已解）。
///
/// 渲染 `writing-mode:vertical-rl` 的 "WWW"，layout-tree dump 实测：vertical-rl div
/// `writing_mode=VerticalRl` 已设且 w=46（单行块 extent ＝ 默认 line-height ≈ 40px 字号
/// × 1.15）——R5467 竖排 extent 修复（651fe9712「收窄放行 flatten 折列」缺陷 2⁵、
/// b0a4076e5 挂账⑤ 竖排反向 width 块轴关键字 extent）后 inline-size 不再塌缩，
/// R1050「container_width=0」deadlock 已不存在。本测试翻转 pin：断言健康单行 extent
///（≥ 字号，< 400 防 stretch 外溢），防回归到塌缩或溢胀。
#[test]
fn r2022_vertical_rl_container_width_zero_deadlock_confirmed() {
    let html = "<html><body style=\"margin:0\">\
        <div style=\"writing-mode:vertical-rl;font-size:40px;letter-spacing:0\">WWW</div>\
        </body></html>";
    let cfg = ReftestConfig::default();
    let (_fb, root, _) = render_to_framebuffer_with_layout_with_base(html, "", &cfg, None);
    // 找到 vertical-rl div（wm=VerticalRl）—— 证 writing-mode 已解析应用。
    fn find_vertical(b: &zero_layout_engine::types::LayoutBox) -> Option<&zero_layout_engine::types::LayoutBox> {
        if matches!(b.writing_mode, zero_style_system::WritingModeValue::VerticalRl) {
            return Some(b);
        }
        for c in &b.children {
            if let Some(v) = find_vertical(c) {
                return Some(v);
            }
        }
        None
    }
    let vdiv = find_vertical(&root).expect("vertical-rl div 存在");
    // R5467 修复后健康形：单行块 extent ＝ line-height（40px 字号默认 ≈ 46）。
    // 下界 ≥ 字号（防回到 R1050 塌缩），上界 < 400（防 stretch/泄漏外溢）。
    assert!(
        vdiv.width >= 40.0 && vdiv.width < 400.0,
        "vertical-rl div inline-size 须为健康单行 extent（≈line-height，R5467 修复后形），got w={}",
        vdiv.width
    );
}

#[test]
fn test_struct_check_detects_sibling_overlap() {
    // 两个**普通块流**兄弟盒经负 margin 重叠（第二个 margin-top:-50px 拉 50px，100×50=5000px²
    // 交集）须被检出。R1504：positioned（abspos/relative/fixed）/float 盒按设计重叠已被排除，
    // 故测试改用 normal-block 重叠（真 bug 模式，如 R1492 长高重叠）。
    let html = "<html><body style=\"margin:0\">\
            <div style=\"width:100px;height:100px;background:red\"></div>\
            <div style=\"width:100px;height:100px;margin-top:-50px;background:blue\"></div>\
            </body></html>";
    let config = ReftestConfig::default();
    let (_fb, root, _) = render_to_framebuffer_with_layout_with_base(html, "", &config, None);
    let labels = collect_dom_labels(html);
    let issues = check_sibling_overlaps(&root, &labels, &Default::default());
    assert!(
        !issues.is_empty(),
        "overlapping normal-block siblings must be flagged, got {issues:?}"
    );
    assert!(
        issues.iter().any(|s| s.contains("overlap")),
        "issue must mention overlap: {issues:?}"
    );
}

#[test]
fn test_struct_check_passes_stacked_blocks() {
    // 两个垂直堆叠的 block 兄弟盒（正常流，无重叠）须通过。
    let html = "<html><body style=\"margin:0\">\
            <div style=\"width:100px;height:100px;background:red\"></div>\
            <div style=\"width:100px;height:100px;background:blue\"></div>\
            </body></html>";
    let config = ReftestConfig::default();
    let (_fb, root, _) = render_to_framebuffer_with_layout_with_base(html, "", &config, None);
    let labels = collect_dom_labels(html);
    let issues = check_sibling_overlaps(&root, &labels, &Default::default());
    assert!(
        issues.is_empty(),
        "stacked block siblings must not flag overlap: {issues:?}"
    );
}

#[test]
fn test_collapsed_containers_detects_inline_wrapping_inline_block() {
    // R1576 inline-box-model：`<p><a><img class=inline-block h-24></a></p>` 的 `<p>` 须随
    // inline-block 子内容长高（IFC 递归 inline 元素收集嵌套 atomic inline 盒），不应塌缩为 0。
    // default-on（ZW_INLINE_BOX_RECURSE）修复后 check 须**不**检出 `<p>` 塌缩。
    let html = "<html><body style=\"margin:0\">\
            <p><a href=\"#\"><img style=\"display:inline-block;height:24px;width:24px\" src=\"x.png\"></a></p>\
            </body></html>";
    let config = ReftestConfig::default();
    let (_fb, root, _) = render_to_framebuffer_with_layout_with_base(html, "", &config, None);
    let labels = collect_dom_labels(html);
    let issues = check_collapsed_containers(&root, &labels);
    assert!(
        !issues.iter().any(|s| s.contains("[p]")),
        "R1576: <p> wrapping inline>inline-block must grow (not collapse), still flagged: {issues:?}"
    );
}

#[test]
fn test_collapsed_containers_ignores_abspos_child() {
    // R1575：父盒 h=0 但子为 abspos（脱离流）是正确行为（position-absolute-* 测试），
    // 不应 flag。仅 in-flow 高子内容触发。
    let html = "<html><body style=\"margin:0;position:relative\">\
            <div style=\"height:0\"><div style=\"position:absolute;width:100px;height:100px\"></div></div>\
            </body></html>";
    let config = ReftestConfig::default();
    let (_fb, root, _) = render_to_framebuffer_with_layout_with_base(html, "", &config, None);
    let labels = collect_dom_labels(html);
    let issues = check_collapsed_containers(&root, &labels);
    assert!(
        issues.is_empty(),
        "parent with only abspos child must not be flagged: {issues:?}"
    );
}

#[test]
fn test_count_boxes_by_class_exact_match() {
    // 4 个 .card + 2 个 .card-sub（须精确匹配，card-sub 不计入 card）。
    let html = "<html><body>\
            <div class=\"card\"><p class=\"card-sub\">a</p></div>\
            <div class=\"card\"><p class=\"card-sub\">b</p></div>\
            <div class=\"card\">c</div>\
            <div class=\"card\">d</div>\
            </body></html>";
    let config = ReftestConfig::default();
    let (_fb, root, _) = render_to_framebuffer_with_layout_with_base(html, "", &config, None);
    let labels = collect_dom_labels(html);
    assert_eq!(
        count_boxes_by_class(&root, &labels, "card"),
        4,
        "exact .card count must be 4 (not counting .card-sub)"
    );
    assert_eq!(
        count_boxes_by_class(&root, &labels, "card-sub"),
        2,
        ".card-sub count must be 2"
    );
    assert_eq!(
        count_boxes_by_class(&root, &labels, "nope"),
        0,
        "absent class must count 0"
    );
}

#[test]
fn test_count_lines_for_class() {
    // title = 1 line；tagline = 2 lines（<br> 强制断行）；验证 content_height / line_height 行数估算。
    let html = "<html><body style=\"margin:0\">\
            <h1 class=\"title\">ZeroBrowser</h1>\
            <p class=\"tagline\">line one<br>line two</p>\
            </body></html>";
    let config = ReftestConfig::default();
    let (_fb, root, _) = render_to_framebuffer_with_layout_with_base(html, "", &config, None);
    let labels = collect_dom_labels(html);
    assert_eq!(
        count_lines_for_class(&root, &labels, "title"),
        Some(1),
        "title (single word) must be 1 line"
    );
    assert_eq!(
        count_lines_for_class(&root, &labels, "tagline"),
        Some(2),
        "tagline (<br>) must be 2 lines"
    );
}

#[test]
fn test_text_concatenation_passes_grid_container() {
    // welcome 谱系：`.cards`（grid）含 2 个 `.card` block 子元素，各自持文本。正常布局下
    // 容器自身 text_node 映射为空（文本由各 card 各自的 IFC 渲染）→ 不应 flag 串联。
    let html = "<html><body style=\"margin:0\">\
            <div class=\"cards\" style=\"display:grid;grid-template-columns:1fr 1fr\">\
              <div class=\"card\">Card one text</div>\
              <div class=\"card\">Card two text</div>\
            </div>\
            </body></html>";
    let config = ReftestConfig::default();
    let (_fb, root, _) = render_to_framebuffer_with_layout_with_base(html, "", &config, None);
    let labels = collect_dom_labels(html);
    let (has_direct_text, non_ws_text_nodes) = collect_concat_dom_info(html);
    let issues = check_text_concatenation(&root, &labels, &has_direct_text, &non_ws_text_nodes);
    assert!(
        !issues
            .iter()
            .any(|s| s.contains("text concatenation") && s.contains("[div.cards]")),
        "correct grid container must not be flagged for concatenation: {issues:?}"
    );
}

#[test]
fn test_text_concatenation_flags_absorbed_children() {
    // 模拟 R109 inline-ownership 退化：把一个 card 子盒 text_node_line_heights 的条目注入
    // `.cards` 容器自身映射（= 父容器 IFC 吸收了子元素文本）。容器无直接文本、有 ≥2 block 子、
    // 自身 text_node 映射含非空白文本节点 → 必被 flag（sibling 文本串联）。
    let html = "<html><body style=\"margin:0\">\
            <div class=\"cards\" style=\"display:grid;grid-template-columns:1fr 1fr\">\
              <div class=\"card\">Card one text</div>\
              <div class=\"card\">Card two text</div>\
            </div>\
            </body></html>";
    let config = ReftestConfig::default();
    let (_fb, root, _) = render_to_framebuffer_with_layout_with_base(html, "", &config, None);
    let labels = collect_dom_labels(html);
    let (has_direct_text, non_ws_text_nodes) = collect_concat_dom_info(html);
    // 基线：正常渲染不 flag。
    assert!(
        check_text_concatenation(&root, &labels, &has_direct_text, &non_ws_text_nodes)
            .iter()
            .all(|s| !(s.contains("text concatenation") && s.contains("[div.cards]"))),
        "baseline must not flag the cards container"
    );
    // 递归找一个含**非空白**文本节点的 text_node_line_heights（card 子树内的真实文本），
    // 注入 cards 容器模拟吸收。须过滤空白节点（store_font_sizes_from_ifc 也存空白片段，
    // 空白节点不在 non_ws_text_nodes，注入它们不会触发检查——与检查的过滤一致）。
    fn first_non_ws_text_entries(
        b: &zero_layout_engine::types::LayoutBox,
        non_ws: &std::collections::HashSet<zero_dom::NodeId>,
    ) -> Option<Vec<(zero_dom::NodeId, f32)>> {
        let matched: Vec<_> = b
            .text_node_line_heights
            .iter()
            .filter(|(k, _)| non_ws.contains(k))
            .map(|(k, v)| (*k, *v))
            .collect();
        if !matched.is_empty() {
            return Some(matched);
        }
        b.children.iter().find_map(|c| first_non_ws_text_entries(c, non_ws))
    }
    let mut root2 = root.clone();
    fn find_mut<'a>(
        b: &'a mut zero_layout_engine::types::LayoutBox,
        labels: &std::collections::HashMap<zero_dom::NodeId, String>,
        needle: &str,
    ) -> Option<&'a mut zero_layout_engine::types::LayoutBox> {
        if let Some(id) = b.node_id
            && let Some(label) = labels.get(&id)
            && label.split('.').any(|c| c == needle)
        {
            return Some(b);
        }
        for child in &mut b.children {
            if let Some(found) = find_mut(child, labels, needle) {
                return Some(found);
            }
        }
        None
    }
    let entries = first_non_ws_text_entries(&root, &non_ws_text_nodes)
        .expect("some box has non-whitespace text_node_line_heights entries");
    let cards = find_mut(&mut root2, &labels, "cards").expect("cards container found");
    for (id, h) in entries {
        cards.text_node_line_heights.insert(id, h);
    }
    let issues = check_text_concatenation(&root2, &labels, &has_direct_text, &non_ws_text_nodes);
    assert!(
        issues
            .iter()
            .any(|s| s.contains("text concatenation") && s.contains("[div.cards]")),
        "absorbed child text into cards container must be flagged: {issues:?}"
    );
}

#[test]
fn test_text_concatenation_ignores_container_with_direct_text() {
    // 条件 3 排除：容器有直接文本子节点 + block 子元素（合法 block-in-inline / 自带文本）。
    // 容器自身 IFC 含其直接文本是合法的，不应 flag。
    let html = "<html><body style=\"margin:0\">\
            <div class=\"wrap\">Intro direct text\
              <div>block one</div>\
              <div>block two</div>\
            </div>\
            </body></html>";
    let config = ReftestConfig::default();
    let (_fb, root, _) = render_to_framebuffer_with_layout_with_base(html, "", &config, None);
    let labels = collect_dom_labels(html);
    let (has_direct_text, non_ws_text_nodes) = collect_concat_dom_info(html);
    assert!(
        has_direct_text
            .iter()
            .any(|id| labels.get(id).is_some_and(|l| l.contains("wrap"))),
        ".wrap has direct text and must be in has_direct_text set"
    );
    let issues = check_text_concatenation(&root, &labels, &has_direct_text, &non_ws_text_nodes);
    assert!(
        !issues
            .iter()
            .any(|s| s.contains("text concatenation") && s.contains("[div.wrap]")),
        "container with legitimate direct text must not be flagged: {issues:?}"
    );
}

#[test]
fn test_text_concatenation_skips_table_internal() {
    // R1652：table-internal 容器（tr/td/th/tbody/…）合法拥有自身/子 cell 文本（td IFC 处理
    // cell 内容，tr 的 text_node_line_heights 含子 cell 文本属正常 table 布局）。本检查针对
    // flex/grid/block 的 R109 inline-ownership 串联，table 不属此列 → 即使满足三条件也不应 flag。
    // legacy-html fixture 19-testpage-minimal 的 `<tr>` 误报即此（LAYOUT_DUMP 表格几何正确）。
    let html = "<html><body style=\"margin:0\">\
            <table>\
              <tr><td>cell A text</td><td>cell B text</td></tr>\
            </table>\
            </body></html>";
    let config = ReftestConfig::default();
    let (_fb, root, _) = render_to_framebuffer_with_layout_with_base(html, "", &config, None);
    let labels = collect_dom_labels(html);
    let (has_direct_text, non_ws_text_nodes) = collect_concat_dom_info(html);
    let issues = check_text_concatenation(&root, &labels, &has_direct_text, &non_ws_text_nodes);
    assert!(
        !issues
            .iter()
            .any(|s| s.contains("text concatenation") && (s.contains("[tr]") || s.contains("[td]"))),
        "table-internal containers must not be flagged (legitimate cell text ownership): {issues:?}"
    );
}

#[test]
fn test_replaced_collapse_flags_zero_size_img() {
    // DC-13 line 327：塌缩的 img（width/height<2）须被检出（logo 不可见退化）。
    // 用一个 0×0 的 <img>（无 src + 无尺寸属性 → 塌缩）+ 一个有尺寸的 img 对比。
    let html = "<html><body style=\"margin:0\">\
            <img class=\"collapsed\" style=\"width:0;height:0\" src=\"x.png\">\
            <img class=\"visible\" style=\"width:40px;height:30px\" src=\"y.png\">\
            </body></html>";
    let config = ReftestConfig::default();
    let (_fb, root, _) = render_to_framebuffer_with_layout_with_base(html, "", &config, None);
    let labels = collect_dom_labels(html);
    let issues = check_replaced_collapse(&root, &labels);
    // 仅 .collapsed 被检出；.visible（40×30）不报。
    assert!(
        issues
            .iter()
            .any(|s| s.contains("[img.collapsed]") && s.contains("collapsed replaced")),
        "zero-size img must be flagged: {issues:?}"
    );
    assert!(
        !issues.iter().any(|s| s.contains("[img.visible]")),
        "sized img must not be flagged: {issues:?}"
    );
}

#[test]
fn r2016_quirks_mode_percent_height_resolves_against_viewport() {
    let count_red = |fb: &zero_render_foundation::surface::FrameBuffer| -> usize {
        let mut n = 0usize;
        for px in fb.data.as_chunks::<4>().0 {
            if px[0] > 240 && px[1] < 15 && px[2] < 15 {
                n += 1;
            }
        }
        n
    };
    let cfg = ReftestConfig::default(); // 800×600
    // 无 doctype → html5ever Quirks；<!DOCTYPE html> → NoQuirks。div height:50% of auto body。
    let quirks = "<html><body style=\"margin:0\"><div style=\"height:50%;background:red\"></div></body></html>";
    let standards =
        "<!DOCTYPE html><html><body style=\"margin:0\"><div style=\"height:50%;background:red\"></div></body></html>";
    let (fb_q, _, _) = render_to_framebuffer_with_layout_with_base(quirks, "", &cfg, None);
    let (fb_s, _, _) = render_to_framebuffer_with_layout_with_base(standards, "", &cfg, None);
    let red_q = count_red(&fb_q);
    let red_s = count_red(&fb_s);
    // quirks：height:50% 按 ICB（viewport 600）解析 → 300px 高 × 800 宽 ≈ 240000 red。
    assert!(
        red_q > 200_000,
        "quirks mode height:50% 须按 viewport 解析（≈240000 red），got {red_q}"
    );
    // standards：height:50% of auto body = indefinite → 空 div auto/0 高 ≈ 0 red。
    assert!(
        red_s < 5_000,
        "standards mode height:50% of auto parent 须 indefinite（≈0 red），got {red_s}"
    );
}

/// R2016 hardening：quirks 百分比高度**链式**正确——内层 height:50% 应解析 against 外层
///（已 definite 的 300px）→ 150px，**非** against viewport（否则 300px）。
/// 外 div height:50%（→300）红底 + 内 div height:50%（→150）蓝底。蓝面积 ≈ 800×150=120000
///（若误对 viewport 解析则 800×300=240000）。
#[test]
fn r2016_quirks_percent_height_chains_against_resolved_parent() {
    let count_blue = |fb: &zero_render_foundation::surface::FrameBuffer| -> usize {
        let mut n = 0usize;
        for px in fb.data.as_chunks::<4>().0 {
            // blue 像素：B 高，R/G 低。
            if px[0] < 15 && px[1] < 15 && px[2] > 240 {
                n += 1;
            }
        }
        n
    };
    let cfg = ReftestConfig::default(); // 800×600
    let quirks = "<html><body style=\"margin:0\">\
        <div style=\"height:50%;background:red\">\
            <div style=\"height:50%;background:blue\"></div>\
        </div></body></html>";
    let (fb, _, _) = render_to_framebuffer_with_layout_with_base(quirks, "", &cfg, None);
    let blue = count_blue(&fb);
    // 内 div = 50% of 外 div(300) = 150px → 蓝面积 ≈ 800×150 = 120000（非 viewport 的 240000）。
    assert!(
        (blue as f32 - 120_000.0).abs() < 20_000.0,
        "quirks 内层 height:50% 须解析 against 外层(300px)→150px（蓝≈120000），\
         非 viewport（蓝≈240000）；got blue={blue}"
    );
}

#[test]
fn test_reftest_config_default() {
    let config = ReftestConfig::default();
    assert_eq!(config.viewport_width, 800);
    assert_eq!(config.viewport_height, 600);
    assert!((config.max_diff_ratio - 0.01).abs() < f64::EPSILON);
    assert_eq!(config.max_channel_diff, 5);
}

#[test]
fn test_reftest_fuzzy_threshold() {
    let case = ReftestCase {
        id: "test/fuzzy".into(),
        test_html:
            "<html><body><div style=\"background:rgb(100,100,100);width:50px;height:50px;\">A</div></body></html>"
                .into(),
        ref_html:
            "<html><body><div style=\"background:rgb(102,102,102);width:50px;height:50px;\">A</div></body></html>"
                .into(),
        css: String::new(),
        is_match: true,
        ref_base_dir: None,
        // 内联案恒 HTML 文档形态（刀k448 xml_form 默认 false）。
        test_xml_form: false,
        ref_xml_form: false,
    };
    let config = ReftestConfig {
        max_diff_ratio: 0.1,
        max_channel_diff: 10,
        ..Default::default()
    };
    let result = run_reftest(&case, &config);
    assert!(
        result.passed,
        "Small color diff should match with fuzzy threshold: {}",
        result.message
    );
}

#[test]
fn test_extract_stylesheet_hrefs() {
    let html = r#"
            <html><head>
                <link rel="stylesheet" href="/fonts/ahem.css">
                <link rel='alternate stylesheet' href='theme.css'>
                <link rel="help" href="spec.html">
            </head></html>
        "#;
    let hrefs = extract_stylesheet_hrefs(html);
    assert_eq!(hrefs, vec!["/fonts/ahem.css".to_string(), "theme.css".to_string()]);
}

#[test]
#[ignore]
fn debug_clear_applies_to_009_blue_bbox() {
    fn blue_bbox(fb: &FrameBuffer) -> Option<(u32, u32, u32, u32)> {
        let mut min_x = fb.width;
        let mut min_y = fb.height;
        let mut max_x = 0;
        let mut max_y = 0;
        let mut found = false;

        for y in 0..fb.height {
            for x in 0..fb.width {
                let idx = ((y * fb.width + x) * 4) as usize;
                let px = &fb.data[idx..idx + 4];
                let is_blue = px[0] < 32 && px[1] < 32 && px[2] > 200 && px[3] > 200;
                if is_blue {
                    found = true;
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }

        found.then_some((min_x, min_y, max_x, max_y))
    }

    let wpt_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data");
    let case_path = wpt_root.join("css/CSS2/floats-clear/clear-applies-to-009.xht");
    let ref_path = wpt_root.join("css/CSS2/floats-clear/clear-applies-to-009-ref.xht");
    let test_html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let base_dir = case_path.parent().expect("base dir");
    let config = ReftestConfig::default();

    let test_fb = render_to_framebuffer_with_base(&test_html, "", &config, Some(base_dir));
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &config, Some(base_dir));

    println!("test blue bbox: {:?}", blue_bbox(&test_fb));
    println!("ref  blue bbox: {:?}", blue_bbox(&ref_fb));
}

#[test]
#[ignore]
fn debug_clear_applies_to_009_layout_snapshot() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/floats-clear/clear-applies-to-009.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let linked_css = load_linked_stylesheets(&html, case_path.parent());
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_skip_indicators(true);
    let font_loader = create_font_loader();
    pipeline.set_font_resolver(font_loader.build_font_resolver());
    let rendered = pipeline.render_html(&html, &linked_css);
    println!("{}", rendered.layout.snapshot());
    for i in 0..8 {
        if let Some((x, y, w, h)) = rendered.layout.root.nth_box(i) {
            println!("box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }
    for fill in &rendered.primitives().fills {
        if fill.color.r < 32 && fill.color.g < 32 && fill.color.b > 200 && fill.color.a > 200 {
            println!(
                "blue fill rect=({:.2},{:.2},{:.2},{:.2})",
                fill.rect.origin.x, fill.rect.origin.y, fill.rect.size.width, fill.rect.size.height
            );
        }
    }
    for rr in &rendered.primitives().rounded_rects {
        if rr.color.r < 32 && rr.color.g < 32 && rr.color.b > 200 && rr.color.a > 200 {
            println!(
                "blue rr rect=({:.2},{:.2},{:.2},{:.2})",
                rr.rect.origin.x, rr.rect.origin.y, rr.rect.size.width, rr.rect.size.height
            );
        }
    }

    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/floats-clear/clear-applies-to-009-ref.xht");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let ref_linked_css = load_linked_stylesheets(&ref_html, ref_path.parent());
    let mut ref_pipeline = RenderPipeline::new(800.0, 600.0);
    ref_pipeline.set_skip_indicators(true);
    let ref_font_loader = create_font_loader();
    ref_pipeline.set_font_resolver(ref_font_loader.build_font_resolver());
    let ref_rendered = ref_pipeline.render_html(&ref_html, &ref_linked_css);
    println!("--- ref ---");
    println!("{}", ref_rendered.layout.snapshot());
    for i in 0..8 {
        if let Some((x, y, w, h)) = ref_rendered.layout.root.nth_box(i) {
            println!("ref box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }
}

#[test]
#[ignore]
fn debug_clear_applies_to_001_layout_snapshot() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/floats-clear/clear-applies-to-001.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let linked_css = load_linked_stylesheets(&html, case_path.parent());
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_skip_indicators(true);
    let font_loader = create_font_loader();
    pipeline.set_font_resolver(font_loader.build_font_resolver());
    let rendered = pipeline.render_html(&html, &linked_css);
    println!("{}", rendered.layout.snapshot());
    for i in 0..12 {
        if let Some((x, y, w, h)) = rendered.layout.root.nth_box(i) {
            println!("box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }

    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/floats-clear/clear-applies-to-001-ref.xht");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let ref_linked_css = load_linked_stylesheets(&ref_html, ref_path.parent());
    let mut ref_pipeline = RenderPipeline::new(800.0, 600.0);
    ref_pipeline.set_skip_indicators(true);
    let ref_font_loader = create_font_loader();
    ref_pipeline.set_font_resolver(ref_font_loader.build_font_resolver());
    let ref_rendered = ref_pipeline.render_html(&ref_html, &ref_linked_css);
    println!("--- ref ---");
    println!("{}", ref_rendered.layout.snapshot());
    for i in 0..12 {
        if let Some((x, y, w, h)) = ref_rendered.layout.root.nth_box(i) {
            println!("ref box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }
}

#[test]
#[ignore]
fn debug_clear_clearance_calculation_001_layout_snapshot() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/floats-clear/clear-clearance-calculation-001.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let linked_css = load_linked_stylesheets(&html, case_path.parent());
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_skip_indicators(true);
    let font_loader = create_font_loader();
    pipeline.set_font_resolver(font_loader.build_font_resolver());
    let rendered = pipeline.render_html(&html, &linked_css);
    println!("{}", rendered.layout.snapshot());
    for i in 0..12 {
        if let Some((x, y, w, h)) = rendered.layout.root.nth_box(i) {
            println!("box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }

    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/floats-clear/clear-clearance-calculation-001-ref.xht");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let ref_linked_css = load_linked_stylesheets(&ref_html, ref_path.parent());
    let mut ref_pipeline = RenderPipeline::new(800.0, 600.0);
    ref_pipeline.set_skip_indicators(true);
    let ref_font_loader = create_font_loader();
    ref_pipeline.set_font_resolver(ref_font_loader.build_font_resolver());
    let ref_rendered = ref_pipeline.render_html(&ref_html, &ref_linked_css);
    println!("--- ref ---");
    println!("{}", ref_rendered.layout.snapshot());
    for i in 0..12 {
        if let Some((x, y, w, h)) = ref_rendered.layout.root.nth_box(i) {
            println!("ref box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }
}

#[test]
#[ignore]
fn debug_clear_clearance_calculation_003_layout_snapshot() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/floats-clear/clear-clearance-calculation-003.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let linked_css = load_linked_stylesheets(&html, case_path.parent());
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_skip_indicators(true);
    let font_loader = create_font_loader();
    pipeline.set_font_resolver(font_loader.build_font_resolver());
    let rendered = pipeline.render_html(&html, &linked_css);
    println!("{}", rendered.layout.snapshot());
    for i in 0..14 {
        if let Some((x, y, w, h)) = rendered.layout.root.nth_box(i) {
            println!("box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }

    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/floats-clear/clear-clearance-calculation-003-ref.xht");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let ref_linked_css = load_linked_stylesheets(&ref_html, ref_path.parent());
    let mut ref_pipeline = RenderPipeline::new(800.0, 600.0);
    ref_pipeline.set_skip_indicators(true);
    let ref_font_loader = create_font_loader();
    ref_pipeline.set_font_resolver(ref_font_loader.build_font_resolver());
    let ref_rendered = ref_pipeline.render_html(&ref_html, &ref_linked_css);
    println!("--- ref ---");
    println!("{}", ref_rendered.layout.snapshot());
    for i in 0..14 {
        if let Some((x, y, w, h)) = ref_rendered.layout.root.nth_box(i) {
            println!("ref box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }
}

#[test]
#[ignore]
fn debug_clear_clearance_calculation_004_layout_snapshot() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/floats-clear/clear-clearance-calculation-004.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let linked_css = load_linked_stylesheets(&html, case_path.parent());
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_skip_indicators(true);
    let font_loader = create_font_loader();
    pipeline.set_font_resolver(font_loader.build_font_resolver());
    let rendered = pipeline.render_html(&html, &linked_css);
    println!("{}", rendered.layout.snapshot());
    for i in 0..14 {
        if let Some((x, y, w, h)) = rendered.layout.root.nth_box(i) {
            println!("box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }

    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/floats-clear/clear-clearance-calculation-004-ref.xht");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let ref_linked_css = load_linked_stylesheets(&ref_html, ref_path.parent());
    let mut ref_pipeline = RenderPipeline::new(800.0, 600.0);
    ref_pipeline.set_skip_indicators(true);
    let ref_font_loader = create_font_loader();
    ref_pipeline.set_font_resolver(ref_font_loader.build_font_resolver());
    let ref_rendered = ref_pipeline.render_html(&ref_html, &ref_linked_css);
    println!("--- ref ---");
    println!("{}", ref_rendered.layout.snapshot());
    for i in 0..14 {
        if let Some((x, y, w, h)) = ref_rendered.layout.root.nth_box(i) {
            println!("ref box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }
}

#[test]
#[ignore]
fn debug_clear_clearance_calculation_005_layout_snapshot() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/floats-clear/clear-clearance-calculation-005.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let linked_css = load_linked_stylesheets(&html, case_path.parent());
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_skip_indicators(true);
    let font_loader = create_font_loader();
    pipeline.set_font_resolver(font_loader.build_font_resolver());
    let rendered = pipeline.render_html(&html, &linked_css);
    println!("{}", rendered.layout.snapshot());
    for i in 0..16 {
        if let Some((x, y, w, h)) = rendered.layout.root.nth_box(i) {
            println!("box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }
    for (i, fill) in rendered.primitives().fills.iter().enumerate().take(16) {
        println!(
            "fill[{i}] rect=({:.2},{:.2},{:.2},{:.2}) color=({}, {}, {}, {})",
            fill.rect.origin.x,
            fill.rect.origin.y,
            fill.rect.size.width,
            fill.rect.size.height,
            fill.color.r,
            fill.color.g,
            fill.color.b,
            fill.color.a
        );
    }

    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/floats-clear/clear-clearance-calculation-005-ref.xht");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let ref_linked_css = load_linked_stylesheets(&ref_html, ref_path.parent());
    let mut ref_pipeline = RenderPipeline::new(800.0, 600.0);
    ref_pipeline.set_skip_indicators(true);
    let ref_font_loader = create_font_loader();
    ref_pipeline.set_font_resolver(ref_font_loader.build_font_resolver());
    let ref_rendered = ref_pipeline.render_html(&ref_html, &ref_linked_css);
    println!("--- ref ---");
    println!("{}", ref_rendered.layout.snapshot());
    for i in 0..16 {
        if let Some((x, y, w, h)) = ref_rendered.layout.root.nth_box(i) {
            println!("ref box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }
}

#[test]
#[ignore]
fn debug_clear_003_layout_snapshot() {
    let case_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/CSS2/floats-clear/clear-003.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let linked_css = load_linked_stylesheets(&html, case_path.parent());
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_skip_indicators(true);
    let font_loader = create_font_loader();
    pipeline.set_font_resolver(font_loader.build_font_resolver());
    let rendered = pipeline.render_html(&html, &linked_css);
    println!("{}", rendered.layout.snapshot());
    for i in 0..12 {
        if let Some((x, y, w, h)) = rendered.layout.root.nth_box(i) {
            println!("box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }
    for (i, fill) in rendered.primitives().fills.iter().enumerate().take(12) {
        println!(
            "fill[{i}] rect=({:.2},{:.2},{:.2},{:.2}) color=({}, {}, {}, {})",
            fill.rect.origin.x,
            fill.rect.origin.y,
            fill.rect.size.width,
            fill.rect.size.height,
            fill.color.r,
            fill.color.g,
            fill.color.b,
            fill.color.a
        );
    }

    let ref_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/CSS2/floats-clear/clear-003-ref.xht");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let ref_linked_css = load_linked_stylesheets(&ref_html, ref_path.parent());
    let mut ref_pipeline = RenderPipeline::new(800.0, 600.0);
    ref_pipeline.set_skip_indicators(true);
    let ref_font_loader = create_font_loader();
    ref_pipeline.set_font_resolver(ref_font_loader.build_font_resolver());
    let ref_rendered = ref_pipeline.render_html(&ref_html, &ref_linked_css);
    println!("--- ref ---");
    println!("{}", ref_rendered.layout.snapshot());
    for i in 0..12 {
        if let Some((x, y, w, h)) = ref_rendered.layout.root.nth_box(i) {
            println!("ref box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }
    for (i, fill) in ref_rendered.primitives().fills.iter().enumerate().take(12) {
        println!(
            "ref fill[{i}] rect=({:.2},{:.2},{:.2},{:.2}) color=({}, {}, {}, {})",
            fill.rect.origin.x,
            fill.rect.origin.y,
            fill.rect.size.width,
            fill.rect.size.height,
            fill.color.r,
            fill.color.g,
            fill.color.b,
            fill.color.a
        );
    }
}

#[test]
#[ignore]
fn debug_clear_float_003_layout_snapshot() {
    let case_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/CSS2/floats-clear/clear-float-003.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let linked_css = load_linked_stylesheets(&html, case_path.parent());
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_skip_indicators(true);
    let font_loader = create_font_loader();
    pipeline.set_font_resolver(font_loader.build_font_resolver());
    let rendered = pipeline.render_html(&html, &linked_css);
    println!("{}", rendered.layout.snapshot());
    for i in 0..12 {
        if let Some((x, y, w, h)) = rendered.layout.root.nth_box(i) {
            println!("box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }
    for (i, fill) in rendered.primitives().fills.iter().enumerate().take(12) {
        println!(
            "fill[{i}] rect=({:.2},{:.2},{:.2},{:.2}) color=({}, {}, {}, {})",
            fill.rect.origin.x,
            fill.rect.origin.y,
            fill.rect.size.width,
            fill.rect.size.height,
            fill.color.r,
            fill.color.g,
            fill.color.b,
            fill.color.a
        );
    }

    let ref_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/CSS2/floats-clear/clear-float-003-ref.xht");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let ref_linked_css = load_linked_stylesheets(&ref_html, ref_path.parent());
    let mut ref_pipeline = RenderPipeline::new(800.0, 600.0);
    ref_pipeline.set_skip_indicators(true);
    let ref_font_loader = create_font_loader();
    ref_pipeline.set_font_resolver(ref_font_loader.build_font_resolver());
    let ref_rendered = ref_pipeline.render_html(&ref_html, &ref_linked_css);
    println!("--- ref ---");
    println!("{}", ref_rendered.layout.snapshot());
    for i in 0..12 {
        if let Some((x, y, w, h)) = ref_rendered.layout.root.nth_box(i) {
            println!("ref box[{i}] abs=({x:.2},{y:.2}) size=({w:.2},{h:.2})");
        }
    }
    for (i, fill) in ref_rendered.primitives().fills.iter().enumerate().take(12) {
        println!(
            "ref fill[{i}] rect=({:.2},{:.2},{:.2},{:.2}) color=({}, {}, {}, {})",
            fill.rect.origin.x,
            fill.rect.origin.y,
            fill.rect.size.width,
            fill.rect.size.height,
            fill.color.r,
            fill.color.g,
            fill.color.b,
            fill.color.a
        );
    }
}

// ── 分类容差测试 ──

#[test]
fn test_category_from_path_layout() {
    assert_eq!(
        ReftestCategory::from_path("css/CSS2/box-001.html"),
        ReftestCategory::Layout
    );
    assert_eq!(
        ReftestCategory::from_path("css/css-flexbox/001.html"),
        ReftestCategory::Layout
    );
}

#[test]
fn test_category_from_path_text() {
    assert_eq!(
        ReftestCategory::from_path("css/css-text/001.html"),
        ReftestCategory::Text
    );
    assert_eq!(
        ReftestCategory::from_path("css/css-fonts/001.html"),
        ReftestCategory::Text
    );
}

#[test]
fn test_category_defaults() {
    assert_eq!(ReftestCategory::Layout.default_max_diff_ratio(), 0.01);
    assert_eq!(ReftestCategory::Text.default_max_diff_ratio(), 0.05);
    assert_eq!(ReftestCategory::Layout.default_max_channel_diff(), 5);
    assert_eq!(ReftestCategory::Text.default_max_channel_diff(), 15);
}

#[test]
fn test_config_for_category() {
    let config = ReftestConfig::for_category(ReftestCategory::Text);
    assert!((config.max_diff_ratio - 0.05).abs() < f64::EPSILON);
    assert_eq!(config.max_channel_diff, 15);
}

/// DC-14 锁定严格容差不变量：Layout 0.1%/2、Text 0.5%/5、Unknown 0.1%/2。
/// 严格容差是默认松容差（Layout 1%/5、Text 5%/15）的 1/10（R280 量化），
/// 是唯一可信达标指标（goal DC-14 line 162-163/315-316，不可放宽）。
#[test]
fn test_strict_tolerance_dc14_locked() {
    // Layout: 默认 1% / 5 → 严格 0.1% / 2
    assert!((ReftestCategory::Layout.strict_max_diff_ratio() - 0.001).abs() < f64::EPSILON);
    assert_eq!(ReftestCategory::Layout.strict_max_channel_diff(), 2);
    assert!((ReftestCategory::Layout.default_max_diff_ratio() - 0.01).abs() < f64::EPSILON);
    assert_eq!(ReftestCategory::Layout.default_max_channel_diff(), 5);

    // Text: 默认 5% / 15 → 严格 0.5% / 5
    assert!((ReftestCategory::Text.strict_max_diff_ratio() - 0.005).abs() < f64::EPSILON);
    assert_eq!(ReftestCategory::Text.strict_max_channel_diff(), 5);
    assert!((ReftestCategory::Text.default_max_diff_ratio() - 0.05).abs() < f64::EPSILON);
    assert_eq!(ReftestCategory::Text.default_max_channel_diff(), 15);

    // Unknown: 默认 2% / 8 → 严格 0.1% / 2（未知分类按最严格处理）
    assert!((ReftestCategory::Unknown.strict_max_diff_ratio() - 0.001).abs() < f64::EPSILON);
    assert_eq!(ReftestCategory::Unknown.strict_max_channel_diff(), 2);

    // 严格恒为默认的 1/10（10× 松 → 严格，R280 量化）
    for cat in [ReftestCategory::Layout, ReftestCategory::Text] {
        let ratio_factor = cat.default_max_diff_ratio() / cat.strict_max_diff_ratio();
        assert!(
            (ratio_factor - 10.0).abs() < 1e-9,
            "strict ratio should be 1/10 of default"
        );
    }
}

#[test]
fn test_fuzzy_override() {
    let mut config = ReftestConfig::for_category(ReftestCategory::Layout);
    let fuzzy = FuzzyMeta {
        max_diff: Some(20),
        total_pixels: Some(500),
    };
    config.with_fuzzy_override(&fuzzy);
    assert_eq!(config.max_channel_diff, 20);
    // total_pixels=500, viewport=800x600=480000, ratio=500/480000≈0.001
    assert!(config.max_diff_ratio < 0.01);
}

// --- CSS 布局 reftest 用例 ---

/// 辅助函数：使用默认配置运行 match reftest。
fn assert_match(id: &str, test_html: &str, ref_html: &str) {
    let case = ReftestCase {
        id: id.into(),
        test_html: test_html.into(),
        ref_html: ref_html.into(),
        css: String::new(),
        is_match: true,
        ref_base_dir: None,
        // 内联案恒 HTML 文档形态（刀k448 xml_form 默认 false）。
        test_xml_form: false,
        ref_xml_form: false,
    };
    let config = ReftestConfig {
        viewport_width: 200,
        viewport_height: 200,
        ..Default::default()
    };
    let result = run_reftest(&case, &config);
    assert!(result.passed, "{}: {}", id, result.message);
}

/// 辅助函数：使用默认配置运行 mismatch reftest。
fn assert_mismatch(id: &str, test_html: &str, ref_html: &str) {
    let case = ReftestCase {
        id: id.into(),
        test_html: test_html.into(),
        ref_html: ref_html.into(),
        css: String::new(),
        is_match: false,
        ref_base_dir: None,
        // 内联案恒 HTML 文档形态（刀k448 xml_form 默认 false）。
        test_xml_form: false,
        ref_xml_form: false,
    };
    let config = ReftestConfig {
        viewport_width: 200,
        viewport_height: 200,
        ..Default::default()
    };
    let result = run_reftest(&case, &config);
    assert!(result.passed, "{}: {}", id, result.message);
}

// ── Block 布局 ──

#[test]
fn reftest_block_width_height() {
    assert_match(
        "block/width-height",
        "<div style=\"width:100px;height:80px;background:red;\"></div>",
        "<div style=\"width:100px;height:80px;background:red;\"></div>",
    );
}

#[test]
fn reftest_block_margin_collapsing() {
    assert_match(
        "block/margin-no-effect-on-bg",
        "<div style=\"width:100px;height:50px;background:blue;margin:10px;\"></div>",
        "<div style=\"width:100px;height:50px;background:blue;margin:10px;\"></div>",
    );
}

#[test]
fn reftest_block_different_margin() {
    assert_mismatch(
        "block/different-margin",
        "<div style=\"width:80px;height:40px;background:green;margin:0;\"></div>",
        "<div style=\"width:80px;height:40px;background:green;margin:20px;\"></div>",
    );
}

#[test]
fn reftest_block_stacking() {
    assert_mismatch(
        "block/stacking-vs-single",
        "<div style=\"width:100px;height:40px;background:red;\"></div><div style=\"width:100px;height:40px;background:blue;\"></div>",
        "<div style=\"width:100px;height:80px;background:red;\"></div>",
    );
}

// ── 盒模型 ──

#[test]
fn reftest_padding_expands_box() {
    assert_mismatch(
        "box-model/padding-expands",
        "<div style=\"width:80px;height:40px;background:red;padding:10px;\"></div>",
        "<div style=\"width:80px;height:40px;background:red;padding:0;\"></div>",
    );
}

#[test]
fn reftest_border_visible() {
    assert_mismatch(
        "box-model/border-visible",
        "<div style=\"width:80px;height:40px;background:yellow;border:2px solid black;\"></div>",
        "<div style=\"width:80px;height:40px;background:yellow;border:none;\"></div>",
    );
}

// ── Flexbox ──

#[test]
fn reftest_flex_direction_row() {
    assert_match(
        "flex/row-identical",
        "<div style=\"display:flex;width:200px;height:50px;\"><div style=\"width:100px;height:50px;background:red;\"></div><div style=\"width:100px;height:50px;background:blue;\"></div></div>",
        "<div style=\"display:flex;width:200px;height:50px;\"><div style=\"width:100px;height:50px;background:red;\"></div><div style=\"width:100px;height:50px;background:blue;\"></div></div>",
    );
}

#[test]
fn reftest_flex_vs_block() {
    assert_mismatch(
        "flex/row-vs-block",
        "<div style=\"display:flex;width:200px;height:100px;\"><div style=\"width:100px;height:50px;background:red;\"></div><div style=\"width:100px;height:50px;background:blue;\"></div></div>",
        "<div style=\"width:200px;height:100px;\"><div style=\"width:100px;height:50px;background:red;\"></div><div style=\"width:100px;height:50px;background:blue;\"></div></div>",
    );
}

// ── 定位 ──

#[test]
fn reftest_absolute_position() {
    assert_mismatch(
        "position/absolute-shift",
        "<div style=\"position:relative;width:200px;height:100px;\"><div style=\"position:absolute;top:20px;left:20px;width:50px;height:50px;background:green;\"></div></div>",
        "<div style=\"position:relative;width:200px;height:100px;\"><div style=\"position:absolute;top:0;left:0;width:50px;height:50px;background:green;\"></div></div>",
    );
}

// ── 背景颜色 ──

#[test]
fn reftest_named_vs_hex_color() {
    assert_match(
        "color/named-vs-hex",
        "<div style=\"width:100px;height:50px;background:red;\"></div>",
        "<div style=\"width:100px;height:50px;background:#FF0000;\"></div>",
    );
}

#[test]
fn reftest_rgb_vs_hex() {
    assert_match(
        "color/rgb-vs-hex",
        "<div style=\"width:100px;height:50px;background:rgb(0,128,255);\"></div>",
        "<div style=\"width:100px;height:50px;background:#0080FF;\"></div>",
    );
}

#[test]
fn reftest_different_colors() {
    assert_mismatch(
        "color/different",
        "<div style=\"width:100px;height:50px;background:red;\"></div>",
        "<div style=\"width:100px;height:50px;background:green;\"></div>",
    );
}

// ── 尺寸 ──

#[test]
fn reftest_different_sizes() {
    assert_mismatch(
        "size/different",
        "<div style=\"width:100px;height:50px;background:blue;\"></div>",
        "<div style=\"width:50px;height:100px;background:blue;\"></div>",
    );
}

#[test]
fn reftest_display_none() {
    assert_mismatch(
        "display/none-vs-visible",
        "<div style=\"width:100px;height:50px;background:red;\"></div>",
        "<div style=\"width:100px;height:50px;background:red;display:none;\"></div>",
    );
}

// ── 嵌套结构 ──

#[test]
fn reftest_nested_same_bg() {
    assert_match(
        "nested/same-structure",
        "<div style=\"width:100px;height:80px;background:red;\"><div style=\"width:50px;height:40px;background:blue;\"></div></div>",
        "<div style=\"width:100px;height:80px;background:red;\"><div style=\"width:50px;height:40px;background:blue;\"></div></div>",
    );
}

#[test]
fn reftest_sibling_order() {
    assert_mismatch(
        "nested/sibling-order",
        "<div style=\"width:200px;height:50px;\"><div style=\"width:100px;height:50px;background:red;\"></div><div style=\"width:100px;height:50px;background:blue;\"></div></div>",
        "<div style=\"width:200px;height:50px;\"><div style=\"width:100px;height:50px;background:blue;\"></div><div style=\"width:100px;height:50px;background:red;\"></div></div>",
    );
}

// DC-13 产品静态 smoke：渲染 morning.work 中文文章 fixture（含外链 CSS + 图片）。
// 通过 base_dir 测试 <link> 外链 CSS 与 <img> 子资源加载路径。
#[test]
#[ignore]
fn dump_morning_work_png() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/browser/assets/morning-work");
    let html = std::fs::read_to_string(base.join("article.html")).expect("read article.html");
    let config = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &config, Some(&base));
    let out = std::path::Path::new("/tmp/mw-zeroweb-cpu.png");
    save_fb_as_png(&fb, out);
    // 报告关键区域像素：文章正文区应有 CJK 文本（深色像素），代码块应有背景
    let px = fb.data;
    let w = fb.width as usize;
    let at = |x: usize, y: usize| -> (u8, u8, u8, u8) {
        let i = (y * w + x) * 4;
        (px[i], px[i + 1], px[i + 2], px[i + 3])
    };
    println!("morning.work samples (CJK 文本应深色，代码块应有灰背景):");
    for &(x, y) in &[(60, 80), (100, 150), (100, 250), (100, 400)] {
        println!("  ({},{}) = {:?}", x, y, at(x, y));
    }
    // 统计非背景像素（页面 bg #f9f7f4 ≈ (249,247,244)）
    let mut non_bg = 0usize;
    for i in (0..px.len()).step_by(4) {
        let c = (px[i], px[i + 1], px[i + 2]);
        if !(c.0 > 245 && c.1 > 243 && c.2 > 240) {
            non_bg += 1;
        }
    }
    println!("non-background pixels: {} (of {})", non_bg, px.len() / 4);
}

/// R878：根元素 `display:none` 时背景不传播到画布（CSS §9.2.4/§14.2）。
///
/// `html{display:none;background:green}` + `body{background:red}` + `<p>FAIL</p>`
/// ——根元素不生成盒、整个文档树不参与渲染，故根元素与 body 背景均不传播到 canvas，
/// canvas 保持默认白（与 chromium 实测一致，root-box-003）。
#[test]
fn test_root_element_display_none_no_canvas_background() {
    let html = r#"<html><head><style>
   html { display: none; background: green; color: red; }
   body { background: red; color: yellow; }
  </style></head>
  <body>
   <p>FAIL</p>
  </body></html>"#;
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer(html, "", &cfg);
    let px = &fb.data;
    // 全画布应为白（无背景传播，无文档树渲染）
    for chunk in px.chunks(4) {
        if chunk.len() == 4 {
            assert_eq!(
                [chunk[0], chunk[1], chunk[2]],
                [255, 255, 255],
                "canvas must stay white"
            );
        }
    }
}

/// R878 回归守卫：根元素背景正常传播到画布不受 display:none 修复影响。
///
/// `html{background:green}`（无 display:none）→ 全画布绿（canvas 传播仍工作）。
#[test]
fn test_root_element_background_still_propagates_to_canvas() {
    let html = r#"<html><head><style>
   html { background: green; }
  </style></head>
  <body></body></html>"#;
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer(html, "", &cfg);
    let px = &fb.data;
    // 全画布应为绿（根背景传播）
    for chunk in px.chunks(4) {
        if chunk.len() == 4 {
            assert_eq!([chunk[0], chunk[1], chunk[2]], [0, 128, 0], "canvas must be green");
        }
    }
}

/// R879：`background:transparent`（解析为 `background-image:none` → `vec![None]`）
/// 不应阻止 body 背景传播到画布。CSS §14.2：html 背景透明时 body 背景传播到 canvas。
///
/// `body{background:green}` + `html{background:transparent}` → 全画布绿
///（background-root-005 等 cluster，R721 定位、R879 修 `vec![None]` 误判）。
#[test]
fn test_background_image_none_does_not_block_body_canvas_propagation() {
    let html = r#"<html><head><style>
   body { background: green; color: white; }
   html { background: transparent; color: yellow; }
  </style></head>
  <body>
   <p>body green should fill canvas</p>
  </body></html>"#;
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer(html, "", &cfg);
    let px = &fb.data;
    // 绝大多数像素应为绿（body green 传播到画布）；允许少量文本反走样像素
    let mut green = 0usize;
    let mut total = 0usize;
    for chunk in px.chunks(4) {
        if chunk.len() == 4 {
            total += 1;
            if chunk[1] >= 100 && chunk[0] < 80 && chunk[2] < 80 {
                green += 1;
            }
        }
    }
    assert!(
        green * 100 > total * 90,
        "canvas must be predominantly green: {green}/{total}"
    );
}

/// R880：无 positioned 祖先的 abspos 元素以初始包含块（视口）为 CB，其
/// `left/top`（Px 或百分比）与百分比 `width/height` 相对**视口**解析，不受
/// CB 链上祖先 border/padding 影响（CSS §10.1/§10.3/§10.6）。
///
/// `body{border+padding:1em}` + `div{position:absolute;top:0;left:0;width:100%;
/// height:100%;background:green}` → div 覆盖整个视口（绿），body 的红不外露。
/// 旧实现把 div 放在父 content origin（=border-box+border+padding=48px）而非视口
/// (0,0)，致左上 L 形红区（abspos-containing-block-010，9.35% diff）。
#[test]
fn test_abspos_viewport_cb_ignores_ancestor_border_padding() {
    let html = r#"<!DOCTYPE html><html><head><style>
   body { margin: 1em; border: 1em solid red; padding: 1em; background: red; }
   div { position: absolute; top: 0; left: 0; width: 100%; height: 100%; background: green; }
  </style></head>
  <body>
   <p>FAIL</p>
   <div>x</div>
  </body></html>"#;
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer(html, "", &cfg);
    let px = &fb.data;
    // div 覆盖整个视口：几乎全绿，无任何红（body 红被完全覆盖）
    let mut red = 0usize;
    for chunk in px.chunks(4) {
        if chunk.len() == 4 && chunk[0] >= 150 && chunk[1] < 80 && chunk[2] < 80 {
            red += 1;
        }
    }
    assert_eq!(
        red, 0,
        "no red (body bg) must be visible; abspos div must cover viewport"
    );
}
/// R881：`float:left` 容器（width:auto）应 shrink-to-fit 包裹其 inline-level
/// replaced 子元素（img），CSS §10.3.5。旧 float shrink 只考虑 block-level 子元素，
/// 致 `div{float:left}` 仅含 `<img>` 时撑满全宽，img 无法覆盖 div 背景（max-width-110，
/// 200×200 img 受 max-width:100px 约束为 100×100，但 div 784px 满宽→红 68400px 外露）。
#[test]
fn test_float_shrink_to_fit_includes_inline_replaced_child() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/CSS2/normal-flow");
    let img = base.join("support/green200x200.png");
    if !img.exists() {
        eprintln!("[R881] green200x200.png missing, skipping");
        return;
    }
    let html = r#"<!DOCTYPE html><html><head><style>
  div { background-color: red; float: left; }
  img { height: auto; max-width: 100px; vertical-align: bottom; width: auto; }
  </style></head>
  <body>
  <p>x</p>
  <div><img src="support/green200x200.png" alt="x" /></div>
  </body></html>"#;
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(html, "", &cfg, Some(&base));
    let px = &fb.data;
    // div shrink 包裹 img（100×100）→ green img 完全覆盖 div，无 red 外露
    let mut red = 0usize;
    for chunk in px.chunks(4) {
        if chunk.len() == 4 && chunk[0] >= 150 && chunk[1] < 80 && chunk[2] < 80 {
            red += 1;
        }
    }
    assert_eq!(red, 0, "float div must shrink-to-fit img; no red bg must be visible");
}

/// R988 端到端回归门禁：background-root-101/102 类（onload setTimeout + className
/// mutation）经 harness 应用 JS mutation 后必须渲染绿色 canvas。覆盖 V8-init、
/// setTimeout-onload、className-mutation 捕获、dom serializer 保留 `<style>` CDATA
/// （R917 续）、head+body 相邻兄弟选择器、§14.2 canvas 背景传播全链。
/// 任一环节回归 → body 不绿。
#[test]
fn test_r988_background_root_render_after_mutation() {
    let script = r#"<script type="text/javascript">
    function test() {
      document.getElementsByTagName('$ROOT')[0].className = 'after';
      document.getElementsByTagName('p')[0].className = 'after';
      document.documentElement.className = "";
    }
  </script>"#;
    // 102：body.class mutation（无兄弟选择器）。
    let html_102 = format!(
        r#"<html class="reftest-wait"><head><style><![CDATA[
    body.before {{ background: red; }} body.after {{ background: green; }}
  ]]></style>{script}</head>
 <body class="before" onload="setTimeout(test, 5)"><p class="before">x</p></body></html>"#,
        script = script.replace("$ROOT", "body")
    );
    // 101：head+body 相邻兄弟选择器（JS 改 head.class）。
    let html_101 = format!(
        r#"<html class="reftest-wait"><head class="before"><style><![CDATA[
    head.before + body {{ background: red; }} head.after + body {{ background: green; }}
  ]]></style>{script}</head>
 <body onload="setTimeout(test, 5)"><p class="before">x</p></body></html>"#,
        script = script.replace("$ROOT", "head")
    );

    let cfg = ReftestConfig::default();
    let green_pct = |html: &str| -> usize {
        let fb = render_to_framebuffer(html, "", &cfg);
        let (w, h) = (fb.width as usize, fb.height as usize);
        let (mut green, mut total) = (0usize, 0usize);
        for y in (h / 2..h).step_by(4) {
            for x in (0..w).step_by(4) {
                let i = (y * w + x) * 4;
                if i + 2 < fb.data.len() {
                    total += 1;
                    if fb.data[i + 1] > 80 && fb.data[i] < 100 && fb.data[i + 2] < 100 {
                        green += 1;
                    }
                }
            }
        }
        green * 100 / total.max(1)
    };
    let pct102 = green_pct(&html_102);
    let pct101 = green_pct(&html_101);
    assert!(
        pct102 > 50,
        "102 body.class mutation must paint green canvas (got {pct102}%) — harness-JS or canvas-propagation regression"
    );
    assert!(
        pct101 > 50,
        "101 head+body sibling selector must paint green canvas after head.class mutation (got {pct101}%) — sibling-selector or serializer regression"
    );
}

/// media-playback M1b（首帧上屏 e2e）：`<video src="...webm">` 经 zero-media 解码
/// 首帧 → ImageCache（key=resource hash）→ painter ImagePrimitive → CPU 光栅化
/// 像素上屏。断言真实文件像素（testsrc2 纹样首帧的 RGB 均值窗口，同
/// zero-media 单测锚点）+ 320x240 固有尺寸 1:1 落位。
#[test]
fn m1b_video_first_frame_renders_to_framebuffer() {
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/media/sample-webm-vp9.webm");
    if !fixture.exists() {
        eprintln!("[M1b] fixture missing, skipping video first-frame e2e");
        return;
    }
    let base = fixture
        .parent()
        .and_then(std::path::Path::parent)
        .map(std::path::Path::to_path_buf);
    let base = base.as_deref();
    let html = r#"<html><body style="margin:0"><video src="media/sample-webm-vp9.webm" style="width:320px;height:240px;display:block"></video></body></html>"#;
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(html, "", &cfg, base);

    // 帧区（(0,0)-(320,240)）采样：testsrc2 纹样 RGB 均值 ≈123.3（zero-media M2
    // 色度精化后 limited-range 转换与 ffmpeg swscale RGBA 一致；窗口 ±15）。
    // 占位行为（无解码像素）下该区为白底 → 均值 ≈255。
    // （旧锚点 ≈153.5 为全范围误释 + 色度索引坍缩的叠加伪值，M2 精化同步更正。）
    let (mut sum, mut n) = (0u64, 0u64);
    for y in (0..240).step_by(4) {
        for x in (0..320).step_by(4) {
            let i = ((y * fb.width as usize) + x) * 4;
            if i + 2 < fb.data.len() {
                sum += u64::from(fb.data[i]) + u64::from(fb.data[i + 1]) + u64::from(fb.data[i + 2]);
                n += 1;
            }
        }
    }
    let mean = sum as f64 / (n.max(1) as f64 * 3.0);
    assert!(
        (108.0..=138.0).contains(&mean),
        "video first frame should paint decoded pixels (RGB mean {mean:.1}, expect ~123.3); \
         placeholder-white would be ~255 — decode/inject/primitive chain broken"
    );

    // 帧区外（y>250）应保持背景白——帧未越界绘制。
    let i = ((260 * fb.width as usize) + 160) * 4;
    if i + 2 < fb.data.len() {
        assert_eq!(
            [fb.data[i], fb.data[i + 1], fb.data[i + 2]],
            [255, 255, 255],
            "area below video box must stay background white"
        );
    }
}

/// M1b 负例对照：非 webm 的 src（解码失败）→ 无像素 → 占位（帧区白底）。
/// 与正例共同锁定「像素来自真实解码」而非碰巧背景色。
#[test]
fn m1b_video_undecodable_src_stays_placeholder() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/media/sample-mp3.mp3");
    if !fixture.exists() {
        return;
    }
    let base = fixture
        .parent()
        .and_then(std::path::Path::parent)
        .map(std::path::Path::to_path_buf);
    let html = r#"<html><body style="margin:0"><video src="media/sample-mp3.mp3" style="width:320px;height:240px;display:block"></video></body></html>"#;
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(html, "", &cfg, base.as_deref());
    let i = ((100 * fb.width as usize) + 160) * 4;
    assert_eq!(
        [fb.data[i], fb.data[i + 1], fb.data[i + 2]],
        [255, 255, 255],
        "non-webm src must not paint (placeholder stays white)"
    );
}

/// R4121-N 后续：no-layout-containment-fixedpos 深挖探针——styles map 与布局树对该
/// fixed div 的 position 认定对照（`cargo test --ignored` 手动跑，println 取证）。
/// 测试页：contain:layout 红盒 > container-type:inline-size > position:fixed inset:0 绿块。
/// csswg #10544：fixed 应被 containment CB 捕获 → 绿块 100×100 于红盒内；ZW 全页绿 =
/// 按视口解析。本探针直接断言/打印三处信号：styles map 的 computed position、
/// LayoutBox.is_fixed、终态几何。
#[test]
#[ignore]
fn debug_no_layout_containment_fixedpos_styles_probe() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/css-conditional/container-queries/no-layout-containment-fixedpos.html");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let linked_css = load_linked_stylesheets(&html, case_path.parent());
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_skip_indicators(true);
    let font_loader = create_font_loader();
    pipeline.set_font_resolver(font_loader.build_font_resolver());
    let rendered = pipeline.render_html(&html, &linked_css);

    let styles = pipeline.cached_styles_snapshot();
    // R4121-N 探针：pipeline 的 cached_doc 不可达（pub(crate)），按同序重 parse 出平行
    // doc——compute_styles 确定性 → NodeId 一一对应，styles map 可直接按平行 NodeId 查。
    // 布局树侧直接用盒自带 node_id + is_fixed。两例试图对齐同一 DOM 节点。
    let doc2 = zero_dom::parse_html(&html);
    // 遍历布局树，对每个有 node_id 的盒打印几何 + is_fixed + 平行 doc/styles 的 position。
    fn walk(
        node: &zero_layout_engine::LayoutBox,
        depth: usize,
        styles: &std::collections::HashMap<zero_dom::NodeId, zero_style_system::ComputedStyle>,
        doc: &zero_dom::Document,
        out: &mut Vec<String>,
    ) {
        if let Some(nid) = node.node_id {
            let pos = styles
                .get(&nid)
                .map(|s| format!("{:?}", s.position))
                .unwrap_or_else(|| "<missing>".to_string());
            let tag = doc.get(nid).map(|n| match &n.kind {
                zero_dom::NodeKind::Element(e) => e.local_name().to_string(),
                zero_dom::NodeKind::Text(t) => format!("#text({:?})", t.content.chars().take(12).collect::<String>()),
                _ => "?".to_string(),
            });
            out.push(format!(
                "{}node {nid:?} {tag:?} geom=({:.1},{:.1},{:.1}x{:.1}) is_fixed={} is_abs={} is_abspos_cb={} style.pos={pos}",
                "  ".repeat(depth),
                node.x,
                node.y,
                node.width,
                node.height,
                node.is_fixed,
                node.is_absolute,
                node.is_abspos_cb,
            ));
        }
        for c in &node.children {
            walk(c, depth + 1, styles, doc, out);
        }
    }
    let mut out = Vec::new();
    walk(&rendered.layout.root, 0, &styles, &doc2, &mut out);
    for line in &out {
        println!("{line}");
    }
    // 取证门：布局树须恰有一个 is_fixed=true 的盒（inset:0 绿块）且 styles=Fixed。
    let fixed_boxes: Vec<&String> = out.iter().filter(|l| l.contains("is_fixed=true")).collect();
    println!("fixed_boxes={}", fixed_boxes.len());
    assert_eq!(fixed_boxes.len(), 1, "布局树应恰有一个 fixed 盒（绿块）");
    assert!(
        fixed_boxes[0].contains("style.pos=Fixed"),
        "styles map 对该盒的 position 应为 Fixed，实况：{}",
        fixed_boxes[0]
    );
}

/// R4123 勘察：table-backgrounds-bs-colgroup-001 像素级 diff 探针（`cargo test --ignored`
/// 手动跑）。测试页三张表（color/imagetl/imagebr）× colgroup.t 背景，分表 vs ref 分表
/// 对齐对比，打印各表 bbox 与逐像素差异条带（`cargo test --ignored` 手动跑取证）。
#[test]
#[ignore]
fn debug_table_backgrounds_bs_colgroup_probe() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/tables/table-backgrounds-bs-colgroup-001.xht");
    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/tables/table-backgrounds-bs-colgroup-001-ref.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    // 逐行差异统计：找出差异集中的行带（每张表 ~90px 高）。
    let mut row_diff = vec![0u32; fb.height as usize];
    for (y, row) in row_diff.iter_mut().enumerate() {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            let j = (y * ref_fb.width as usize + x) * 4;
            let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
            if d > 30 {
                *row += 1;
            }
        }
    }
    // 合并连续差异行带并打印。
    let mut bands: Vec<(usize, usize, u32)> = Vec::new();
    for (y, cnt) in row_diff.iter().enumerate() {
        if *cnt > 0 {
            match bands.last_mut() {
                Some(b) if b.1 + 1 == y => {
                    b.1 = y;
                    b.2 += *cnt;
                }
                _ => bands.push((y, y, *cnt)),
            }
        }
    }
    for (y0, y1, total) in &bands {
        println!("diff band y={y0}..={y1} pixels={total}");
    }
    println!("total bands: {}", bands.len());
    // R4123-N：bs-colgroup 深域（border-spacing 外缝）挂账——本探针仅勘察输出，
    // 不作门禁断言（残余 2px 平移属已归因深域）。
}

/// R4123 勘察二：bs-colgroup-001 test 页单页 dump——三张表各自整体 bbox + colgroup.t
/// 背景色（aqua）色带的实际像素范围（`cargo test --ignored` 手动跑取证）。
#[test]
#[ignore]
fn debug_table_backgrounds_bs_colgroup_single_dump() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/tables/table-backgrounds-bs-colgroup-001.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    // aqua ≈ (0,255,255)。逐行找 aqua 像素的 x 范围与 y 带。
    let is_aqua = |px: &[u8]| px[0] < 40 && px[1] > 200 && px[2] > 200;
    let mut y0 = usize::MAX;
    let mut y1 = 0usize;
    let mut x_min = usize::MAX;
    let mut x_max = 0usize;
    let mut count = 0usize;
    for y in 0..fb.height as usize {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            if is_aqua(&fb.data[i..i + 4]) {
                y0 = y0.min(y);
                y1 = y1.max(y);
                x_min = x_min.min(x);
                x_max = x_max.max(x);
                count += 1;
            }
        }
    }
    println!("aqua 总数={count} x=[{x_min},{x_max}] y=[{y0},{y1}] （测试页 3 表共 3 个 colgroup.t 列带）");
    // ref 页对照
    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/tables/table-backgrounds-bs-colgroup-001-ref.xht");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    let mut count = 0usize;
    let mut ry0 = usize::MAX;
    let mut ry1 = 0usize;
    let mut rx_min = usize::MAX;
    let mut rx_max = 0usize;
    for y in 0..ref_fb.height as usize {
        for x in 0..ref_fb.width as usize {
            let i = (y * ref_fb.width as usize + x) * 4;
            if is_aqua(&ref_fb.data[i..i + 4]) {
                ry0 = ry0.min(y);
                ry1 = ry1.max(y);
                rx_min = rx_min.min(x);
                rx_max = rx_max.max(x);
                count += 1;
            }
        }
    }
    println!("ref aqua 总数={count} x=[{rx_min},{rx_max}] y=[{ry0},{ry1}]（ref 3 个 div.color 各 181 宽）");
}

/// R4123 勘察三：bs-colgroup-001 color 表区域精确定位——只看第一张表（y 15..167），
/// 打印 test vs ref 的 aqua 色带 x 区间逐列统计，并对比 91 处 vstripe 列。
#[test]
#[ignore]
fn debug_table_backgrounds_bs_colgroup_band() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/tables/table-backgrounds-bs-colgroup-001.xht");
    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/tables/table-backgrounds-bs-colgroup-001-ref.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    // 第一张表（color）：test y≈15..160，ref y≈25..142。取 y=30 一行逐像素对比。
    let y = 30usize;
    let mut runs_test: Vec<(usize, [u8; 3])> = Vec::new();
    let mut runs_ref: Vec<(usize, [u8; 3])> = Vec::new();
    for x in 0..400usize {
        let i = (y * fb.width as usize + x) * 4;
        let c = [fb.data[i], fb.data[i + 1], fb.data[i + 2]];
        if runs_test.last().map(|(_, pc)| *pc != c).unwrap_or(true) {
            runs_test.push((x, c));
        }
        let j = (y * ref_fb.width as usize + x) * 4;
        let c = [ref_fb.data[j], ref_fb.data[j + 1], ref_fb.data[j + 2]];
        if runs_ref.last().map(|(_, pc)| *pc != c).unwrap_or(true) {
            runs_ref.push((x, c));
        }
    }
    println!("test y={y} 颜色游程:");
    for (x, c) in &runs_test {
        println!("  x={x} {:?}", c);
    }
    println!("ref y={y} 颜色游程:");
    for (x, c) in &runs_ref {
        println!("  x={x} {:?}", c);
    }
}

/// R4123 勘察四：bs-rowgroup-001 行间缝探测——tbody.t 背景在行 border-spacing（3px 纵向）
/// 处是否露白（chromium ref 模拟为横条带）。逐行统计 tbody aqua 区域内的颜色。
#[test]
#[ignore]
fn debug_table_backgrounds_bs_rowgroup_probe() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/tables/table-backgrounds-bs-rowgroup-001.xht");
    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/tables/table-backgrounds-bs-rowgroup-001-ref.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    // 找 tbody.t 背景色（假设 aqua 系；先 dump test/ref 表区 y=30..140 的每行 x=60..200
    // 主导色）。
    for (label, f) in [("test", &fb), ("ref", &ref_fb)] {
        let mut line = format!("{label} 行主导色: ");
        for y in (28..50).step_by(2) {
            let i = (y * f.width as usize + 120) * 4;
            line.push_str(&format!("y{y}=({},{},{}) ", fb.data[i], fb.data[i + 1], fb.data[i + 2]));
        }
        println!("{line}");
    }
}

/// R4123 勘察五：bs-rowgroup-001 diff 带定位（`cargo test --ignored`）。
#[test]
#[ignore]
fn debug_table_backgrounds_bs_rowgroup_bands() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/tables/table-backgrounds-bs-rowgroup-001.xht");
    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/CSS2/tables/table-backgrounds-bs-rowgroup-001-ref.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    let mut row_diff = vec![0u32; fb.height as usize];
    for (y, row) in row_diff.iter_mut().enumerate() {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            let j = (y * ref_fb.width as usize + x) * 4;
            let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
            if d > 30 {
                *row += 1;
            }
        }
    }
    let mut bands: Vec<(usize, usize, u32)> = Vec::new();
    for (y, cnt) in row_diff.iter().enumerate() {
        if *cnt > 0 {
            match bands.last_mut() {
                Some(b) if b.1 + 1 == y => {
                    b.1 = y;
                    b.2 += *cnt;
                }
                _ => bands.push((y, y, *cnt)),
            }
        }
    }
    for (y0, y1, total) in &bands {
        println!("diff band y={y0}..={y1} pixels={total}");
    }
}

/// R4124 勘察：display-in-container 像素 diff 带定位（`cargo test --ignored`）。
/// 三张卡（150/200/150px）：@container (min-width:148px) 应对前两张生效（flex 行内排布），
/// 第三张 not_a_container 不应激活任何 @container 规则（回退 block 布局）。
/// ZW ContainerContext 恒视口（800px）→ 全部 @container 求值相同 → 无法区分。
#[test]
#[ignore]
fn debug_display_in_container_probe() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/css-conditional/container-queries/display-in-container.html");
    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/css-conditional/container-queries/display-in-container-ref.html");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    let mut row_diff = vec![0u32; fb.height as usize];
    for (y, row) in row_diff.iter_mut().enumerate() {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            let j = (y * ref_fb.width as usize + x) * 4;
            let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
            if d > 30 {
                *row += 1;
            }
        }
    }
    let mut bands: Vec<(usize, usize, u32)> = Vec::new();
    for (y, cnt) in row_diff.iter().enumerate() {
        if *cnt > 0 {
            match bands.last_mut() {
                Some(b) if b.1 + 1 == y => {
                    b.1 = y;
                    b.2 += *cnt;
                }
                _ => bands.push((y, y, *cnt)),
            }
        }
    }
    for (y0, y1, total) in &bands {
        println!("diff band y={y0}..={y1} pixels={total}");
    }
    if bands.is_empty() {
        println!("zero diff — 全绿");
    }
}

/// R4125 勘察：container-units-gradient 像素 diff（`cargo test --ignored`）。
/// 5 盒渐变（cqw/cqh/cqi/cqb/cqmin/cqmax stop 位置）@ 400×300 容器。
#[test]
#[ignore]
fn debug_container_units_gradient_probe() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/css-conditional/container-queries/container-units-gradient.html");
    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/css-conditional/container-queries/container-units-gradient-ref.html");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    let mut row_diff = vec![0u32; fb.height as usize];
    for (y, row) in row_diff.iter_mut().enumerate() {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            let j = (y * ref_fb.width as usize + x) * 4;
            let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
            if d > 30 {
                *row += 1;
            }
        }
    }
    let mut bands: Vec<(usize, usize, u32)> = Vec::new();
    for (y, cnt) in row_diff.iter().enumerate() {
        if *cnt > 0 {
            match bands.last_mut() {
                Some(b) if b.1 + 1 == y => {
                    b.1 = y;
                    b.2 += *cnt;
                }
                _ => bands.push((y, y, *cnt)),
            }
        }
    }
    for (y0, y1, total) in &bands {
        println!("diff band y={y0}..={y1} pixels={total}");
    }
    if bands.is_empty() {
        println!("zero diff — 全绿");
    }
}

/// R4125 勘察二：cq 停止点解析链验证——单盒渐变 inline style 渲染像素 dump
/// （`cargo test --ignored`）。左半 green / 右半 blue = 5cqw(=20px)@400 容器正确相位。
#[test]
#[ignore]
fn debug_container_units_single_box() {
    let html = r#"<html><head><style>
      body { margin: 0; }
      .container { container-type: size; width: 400px; height: 300px; }
      .box { width: 100px; height: 100px; background: linear-gradient(green 5cqw, blue 10cqh); }
    </style></head><body>
      <div class=container><div class=box></div></div>
    </body></html>"#;
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(html, "", &cfg, None);
    // 盒在容器 content 原点 (0,0)：dump y=50 一行 x=0..100 每 10px 的颜色。
    let mut line = String::from("y=50 colors: ");
    for x in (0..100).step_by(10) {
        let i = (50 * fb.width as usize + x) * 4;
        line.push_str(&format!(
            "x{}=({},{},{}) ",
            x,
            fb.data[i],
            fb.data[i + 1],
            fb.data[i + 2]
        ));
    }
    println!("{line}");
    println!("期望：x<20 green(0,128,0)，x>=20 向 blue 过渡，x>=30 纯 blue(0,0,255)");
}

/// R4125 勘察三：cq 尺寸属性（width:10cqw）验证——若盒宽=40px@400 容器则 cq 尺寸生效。
#[test]
#[ignore]
fn debug_container_units_width_prop() {
    let html = r#"<html><head><style>
      body { margin: 0; }
      .container { container-type: size; width: 400px; height: 300px; background: red; }
      .box { width: 10cqw; height: 50px; background: green; }
      /* 对照：px 宽盒 */
      .box2 { width: 40px; height: 50px; background: blue; }
    </style></head><body>
      <div class=container><div class=box></div><div class=box2></div></div>
    </body></html>"#;
    let cfg = ReftestConfig::default();
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_skip_indicators(true);
    let font_loader = create_font_loader();
    pipeline.set_font_resolver(font_loader.build_font_resolver());
    let rendered = pipeline.render_html(html, "");
    let styles = pipeline.cached_styles_snapshot();
    // styles map: dump 每个节点的 width
    for (nid, s) in styles.iter() {
        println!("node {:?} width={:?} height={:?}", nid, s.width, s.height);
    }
    let fb = render_to_framebuffer_with_base(html, "", &cfg, None);
    let _ = fb;
    // 从 primitives 统计绿色/蓝色填充的 bbox（同 pipeline 渲染结果）。
    for fill in &rendered.primitives().fills {
        let (r, g, b) = (fill.color.r, fill.color.g, fill.color.b);
        if (g > 100 && r < 80 && b < 80) || (b > 100 && r < 80 && g < 80) {
            println!(
                "fill ({:3},{:3},{:3}) rect=({:.1},{:.1},{:.1}x{:.1})",
                r, g, b, fill.rect.origin.x, fill.rect.origin.y, fill.rect.size.width, fill.rect.size.height
            );
        }
    }
}

/// R4126 勘察：multiple-conditions-001 探针——逗号分隔多条件（OR）@container。
/// 4 容器 50/100/175/200px：A(<75 或 >150→cyan)、B(75-150→pink 或 =200→pink)、
/// C(>150→cyan)、D(75-150→pink 或 =200→pink)。
#[test]
#[ignore]
fn debug_multiple_conditions_probe() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/css-conditional/container-queries/multiple-conditions-001.html");
    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/css-conditional/container-queries/multiple-conditions-001-ref.html");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    let mut diff = 0u32;
    let mut row_diff = vec![0u32; fb.height as usize];
    for (y, row) in row_diff.iter_mut().enumerate() {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            let j = (y * ref_fb.width as usize + x) * 4;
            let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
            if d > 30 {
                diff += 1;
                *row += 1;
            }
        }
    }
    println!("diff pixels={diff}");
    let mut bands: Vec<(usize, usize, u32)> = Vec::new();
    for (y, cnt) in row_diff.iter().enumerate() {
        if *cnt > 0 {
            match bands.last_mut() {
                Some(b) if b.1 + 1 == y => {
                    b.1 = y;
                    b.2 += *cnt;
                }
                _ => bands.push((y, y, *cnt)),
            }
        }
    }
    for (y0, y1, total) in &bands {
        // 打印该带 test 与 ref 的主色
        let ymid = (y0 + y1) / 2;
        let pick = |f: &FrameBuffer| {
            let mut counts: std::collections::HashMap<[u8; 3], u32> = std::collections::HashMap::new();
            for x in 0..f.width as usize {
                let i = (ymid * f.width as usize + x) * 4;
                *counts.entry([f.data[i], f.data[i + 1], f.data[i + 2]]).or_default() += 1;
            }
            counts.into_iter().max_by_key(|(_, c)| *c).map(|(c, _)| c)
        };
        println!(
            "band y={y0}..={y1} px={total} test主色={:?} ref主色={:?}",
            pick(&fb),
            pick(&ref_fb)
        );
    }
    if diff == 0 {
        println!("zero diff — 全绿");
    }
    let _ = &ref_fb;
    // dump ZW styles map：四个容器子 div 的 background_color + 容器链尺寸。
    let case_dir = case_path.parent().unwrap();
    let _ = case_dir;
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_skip_indicators(true);
    let font_loader = create_font_loader();
    pipeline.set_font_resolver(font_loader.build_font_resolver());
    let rendered = pipeline.render_html(&html, "");
    let styles = pipeline.cached_styles_snapshot();
    for (nid, s) in styles.iter() {
        if s.display == zero_css_parser::values::DisplayValue::Block {
            println!(
                "node {:?} bg={:?} container_type={:?} w={:?}",
                nid, s.background_color, s.container_type, s.width
            );
        }
    }
    let _ = rendered;
}

/// R4126 勘察二：单 B 卡（100px 容器）+ R2 规则（75-150 pink）——隔离 R2 未生效问题。
#[test]
#[ignore]
fn debug_r2_single_b_card() {
    let html = r#"<html><head><style>
      .container { container-type: inline-size; }
      .container > div { width: 100%; height: 20px; }
      @container (75px <= width <= 150px) { div { background-color: pink; } }
    </style></head><body>
      <div class="container" style="width: 100px"><div>B</div></div>
    </body></html>"#;
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_skip_indicators(true);
    let font_loader = create_font_loader();
    pipeline.set_font_resolver(font_loader.build_font_resolver());
    let rendered = pipeline.render_html(html, "");
    let styles = pipeline.cached_styles_snapshot();
    for (nid, s) in styles.iter() {
        if s.width == zero_css_parser::values::LengthValue::Percentage(100.0) {
            println!("div node {:?} bg={:?}", nid, s.background_color);
        }
    }
    let _ = rendered;
}

/// R4126 勘察三：4 卡双规则页——R2 单独 vs R1+R2 对分。
#[test]
#[ignore]
fn debug_r2_full_page_split() {
    for (label, r1) in [
        ("仅R2", ""),
        (
            "R1+R2",
            "@container (width < 75px), (width > 150px) { div { background-color: cyan; } }\n",
        ),
    ] {
        let html = format!(
            r#"<html><head><style>
      .container {{ container-type: inline-size; }}
      .container > div {{ width: 100%; height: 20px; }}
      {r1}@container (75px <= width <= 150px), (width = 200px) {{ div {{ background-color: pink; }} }}
    </style></head><body>
      <div class="container" style="width: 50px"><div>A</div></div>
      <div class="container" style="width: 100px"><div>B</div></div>
      <div class="container" style="width: 175px"><div>C</div></div>
      <div class="container" style="width: 200px"><div>D</div></div>
    </body></html>"#
        );
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        pipeline.set_skip_indicators(true);
        let font_loader = create_font_loader();
        pipeline.set_font_resolver(font_loader.build_font_resolver());
        let rendered = pipeline.render_html(&html, "");
        let styles = pipeline.cached_styles_snapshot();
        let mut bgs = Vec::new();
        for (nid, s) in styles.iter() {
            if s.width == zero_css_parser::values::LengthValue::Percentage(100.0) {
                bgs.push(format!("{:?}->{:?}", nid, s.background_color));
            }
        }
        bgs.sort();
        println!(
            "{label}: {:?}",
            bgs.iter().map(|b| b.contains("255, 192, 203")).collect::<Vec<_>>()
        );
        let _ = rendered;
    }
}

/// R4127 勘察：pseudo-elements-002b 像素 diff（@container 内 ::first-letter/::first-line）。
#[test]
#[ignore]
fn debug_pseudo_elements_002b_probe() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/css-conditional/container-queries/pseudo-elements-002b.html");
    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/css-conditional/container-queries/pseudo-elements-002b-ref.html");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    let mut diff = 0u32;
    let mut row_diff = vec![0u32; fb.height as usize];
    for (y, row) in row_diff.iter_mut().enumerate() {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            let j = (y * ref_fb.width as usize + x) * 4;
            let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
            if d > 30 {
                diff += 1;
                *row += 1;
            }
        }
    }
    let mut bands: Vec<(usize, usize, u32)> = Vec::new();
    for (y, cnt) in row_diff.iter().enumerate() {
        if *cnt > 0 {
            match bands.last_mut() {
                Some(b) if b.1 + 1 == y => {
                    b.1 = y;
                    b.2 += *cnt;
                }
                _ => bands.push((y, y, *cnt)),
            }
        }
    }
    println!("diff pixels={diff} bands={}", bands.len());
    for (y0, y1, total) in bands.iter().take(6) {
        println!("  band y={y0}..={y1} px={total}");
    }
    if diff == 0 {
        println!("zero diff — 全绿");
    }
}

/// R4128 勘察：css-ui/box-sizing-007 像素 diff 带（img border-box + padding 固有尺寸）。
#[test]
#[ignore]
fn debug_box_sizing_007_probe() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-ui/box-sizing-007.html");
    let ref_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-ui/reference/box-sizing-007-ref.html");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    let mut diff = 0u32;
    let mut row_diff = vec![0u32; fb.height as usize];
    for (y, row) in row_diff.iter_mut().enumerate() {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            let j = (y * ref_fb.width as usize + x) * 4;
            let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
            if d > 30 {
                diff += 1;
                *row += 1;
            }
        }
    }
    println!("diff pixels={diff}");
    let mut bands: Vec<(usize, usize, u32)> = Vec::new();
    for (y, cnt) in row_diff.iter().enumerate() {
        if *cnt > 0 {
            match bands.last_mut() {
                Some(b) if b.1 + 1 == y => {
                    b.1 = y;
                    b.2 += *cnt;
                }
                _ => bands.push((y, y, *cnt)),
            }
        }
    }
    for (y0, y1, total) in bands.iter().take(8) {
        println!("  band y={y0}..={y1} px={total}");
    }
}

/// R4129 勘察：intrinsic-percent-replaced-002（quirks + float + canvas %height +
/// ratio 传宽）像素 diff 定位。
#[test]
#[ignore]
fn debug_ipr_002_probe() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/css-sizing/intrinsic-percent-replaced-002.html");
    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/reference/ref-filled-green-100px-square-only.html");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, None);
    // 绿方 bbox 对比
    for (label, f) in [("test", &fb), ("ref", &ref_fb)] {
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
        for y in 0..f.height as usize {
            for x in 0..f.width as usize {
                let i = (y * f.width as usize + x) * 4;
                if f.data[i + 1] > 100 && f.data[i] < 100 && f.data[i + 2] < 100 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        println!(
            "{label} green bbox=({x0},{y0})..({x1},{y1}) size=({},{})",
            x1.saturating_sub(x0) + 1,
            y1.saturating_sub(y0) + 1
        );
    }
}

/// R4130 勘察：root-box-003——html display:none 但 background:green 应铺满画布
/// （CSS2.1 §14.2 背景传播独立于 display）。
#[test]
#[ignore]
fn debug_root_box_003_probe() {
    let case_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/CSS2/box-display/root-box-003.xht");
    let ref_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/CSS2/box-display/root-box-003-ref.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    let dump = |f: &FrameBuffer, label: &str| {
        // 采样五个点的颜色
        let pts = [(100, 100), (400, 300), (700, 500)];
        let cols: Vec<String> = pts
            .iter()
            .map(|(x, y)| {
                let i = (y * f.width as usize + x) * 4;
                format!("({},{},{})", f.data[i], f.data[i + 1], f.data[i + 2])
            })
            .collect();
        println!("{label}: {}", cols.join(" "));
    };
    dump(&fb, "test");
    dump(&ref_fb, "ref ");
}

/// R4130 勘察二：intrinsic-percent-replaced-015——outer(aspect-ratio 2/1 width 200)、
/// inner(min-content, height 100%)、div(height 100%)、img(height 100%) 嵌套链。
/// ref 满绿 200×100；img 高 100% 需相对 height:100% 链逐级传递
///（aspect-ratio 宽作百分比基准）。
#[test]
#[ignore]
fn debug_ipr_015_probe() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/css-sizing/intrinsic-percent-replaced-015.html");
    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/reference/ref-filled-green-100px-square.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    for (label, f) in [("test", &fb), ("ref ", &ref_fb)] {
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
        for y in 0..f.height as usize {
            for x in 0..f.width as usize {
                let i = (y * f.width as usize + x) * 4;
                if f.data[i + 1] > 100 && f.data[i] < 100 && f.data[i + 2] < 100 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        println!(
            "{label} green bbox=({x0},{y0})..({x1},{y1}) size=({},{})",
            x1.saturating_sub(x0) + 1,
            y1.saturating_sub(y0) + 1
        );
    }
}

/// R4131 勘察二：t425-hsla-basic-a——两块绿色方块（hsla 不透明+0.6 叠白底）。
#[test]
#[ignore]
fn debug_t425_hsla_probe() {
    let case_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-color/t425-hsla-basic-a.xht");
    let ref_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-color/t425-hsla-basic-a-ref.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    for (label, f) in [("test", &fb), ("ref ", &ref_fb)] {
        // 网格采样 y=0..600 step 50
        for y in (0..250usize).step_by(50) {
            let i = (y * f.width as usize + 100) * 4;
            println!(
                "{label} x=100 y={y}: ({},{},{})",
                f.data[i],
                f.data[i + 1],
                f.data[i + 2]
            );
        }
    }
}

/// R4131 勘察三：t425 hsla styles dump——#one/#two 的 computed background_color。
#[test]
#[ignore]
fn debug_t425_hsla_styles() {
    let case_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-color/t425-hsla-basic-a.xht");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let linked_css = load_linked_stylesheets(&html, case_path.parent());
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_skip_indicators(true);
    let font_loader = create_font_loader();
    pipeline.set_font_resolver(font_loader.build_font_resolver());
    let _ = pipeline.render_html(&html, &linked_css);
    let styles = pipeline.cached_styles_snapshot();
    for (nid, s) in styles.iter() {
        if matches!(
            s.background_color,
            zero_css_parser::values::ColorValue::Hsla(..) | zero_css_parser::values::ColorValue::Rgba(..)
        ) {
            println!("node {:?} bg={:?}", nid, s.background_color);
        }
    }
}

/// R4132 勘察：bidi-text 族水位——002（inline 分割 + 边框）、007b（控制符+letter-spacing）
/// 像素 diff 带。定性 bidi 算法保真度。
#[test]
#[ignore]
fn debug_bidi_text_probe() {
    let cfg = ReftestConfig::default();
    for (name, test_rel, ref_rel) in [
        ("bidi-002", "bidi-002.xht", "bidi-002-ref.xht"),
        ("bidi-007b", "bidi-007b.xht", "bidi-007b-ref.xht"),
        ("bidi-009a", "bidi-009a.xht", "bidi-005a-ref.xht"),
    ] {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/CSS2/bidi-text");
        let html = std::fs::read_to_string(base.join(test_rel)).expect("read test");
        let ref_html = std::fs::read_to_string(base.join(ref_rel)).expect("read ref");
        let fb = render_to_framebuffer_with_base(&html, "", &cfg, Some(&base));
        let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, Some(&base));
        let mut diff = 0u32;
        let mut row_diff = vec![0u32; fb.height as usize];
        for (y, row) in row_diff.iter_mut().enumerate() {
            for x in 0..fb.width as usize {
                let i = (y * fb.width as usize + x) * 4;
                let j = (y * ref_fb.width as usize + x) * 4;
                let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                    + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                    + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
                if d > 30 {
                    diff += 1;
                    *row += 1;
                }
            }
        }
        let mut bands: Vec<(usize, usize, u32)> = Vec::new();
        for (y, cnt) in row_diff.iter().enumerate() {
            if *cnt > 0 {
                match bands.last_mut() {
                    Some(b) if b.1 + 1 == y => {
                        b.1 = y;
                        b.2 += *cnt;
                    }
                    _ => bands.push((y, y, *cnt)),
                }
            }
        }
        let band_str: Vec<String> = bands
            .iter()
            .take(5)
            .map(|(y0, y1, t)| format!("y{y0}..{y1}({t})"))
            .collect();
        println!("{name}: diff={diff} bands={band_str:?}");
    }
}

/// R4133 勘察：css-overflow margin-block-end-scroll-area-001（32.83%）静态像素定性。
/// 案语义：div#test{height:200px;overflow:hidden;font-size:100px} 含 div#red{height:200px;background:red}
/// 与 filler + p{height:1px}；onload 把 #test.scrollTop=200（JS）→ chromium 中红块滚出视口 → 无红 PASS。
/// ZW reftest 无 JS：scrollTop 不发生，红块应仍渲染于 y=0..200。滚动语义属 JS 域。
/// 静态可判语义：①红块本身渲染正确（位置/尺寸）；②overflow:hidden 裁剪生效；
/// ③scrollable region 含子 margin-bottom 缘（css-overflow-3 #scrollable）= 滚动距离语义，JS 域。
#[test]
#[ignore]
fn debug_r4133_margin_block_end_scroll_area() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-overflow");
    let html = std::fs::read_to_string(base.join("margin-block-end-scroll-area-001.html")).expect("read test");
    let cfg = ReftestConfig::default();
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, Some(&base));
    // 网格采样：x=400（块中心）y=0..350 step 25 —— 红块 y=0..200 应为 red，y>=200 应白
    for y in (0..350usize).step_by(25) {
        let i = (y * fb.width as usize + 400) * 4;
        println!("x=400 y={y}: ({},{},{})", fb.data[i], fb.data[i + 1], fb.data[i + 2]);
    }
    // 红像素行带统计（r>150, g<100, b<100）
    let mut red_rows: Vec<(usize, u32)> = Vec::new();
    for y in 0..fb.height as usize {
        let mut cnt = 0u32;
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            if fb.data[i] > 150 && fb.data[i + 1] < 100 && fb.data[i + 2] < 100 {
                cnt += 1;
            }
        }
        if cnt > 0 {
            red_rows.push((y, cnt));
        }
    }
    if let (Some(first), Some(last)) = (red_rows.first(), red_rows.last()) {
        println!(
            "red band: y{}..{} ({} rows), first-row count={}, last-row count={}",
            first.0,
            last.0,
            red_rows.len(),
            first.1,
            last.1
        );
    } else {
        println!("red band: NONE");
    }
}

/// R4133 勘察八：对照页对——无 transform 页 vs 有 transform 页 vs「预大写文本页」
/// 三方对比，分离「transform 应用」与「transform 后字形 metrics」两个变量。
#[test]
#[ignore]
fn debug_r4133_bicameral_3way() {
    let cfg = ReftestConfig::default();
    let with_tt = r#"<!DOCTYPE html><html><head><style>
    .test span { text-transform: uppercase; }
    .test { line-height: 2; color: blue; font-size: 16px; }
    .test div { white-space: nowrap; text-align: center; width: 3em; display: inline-block; }
    </style></head><body><div class="test"><div>Ÿ <span>ÿ</span></div></div></body></html>"#;
    // 预转换：无 transform，span 里直接写 Ÿ
    let prett = r#"<!DOCTYPE html><html><head><style>
    .test { line-height: 2; color: blue; font-size: 16px; }
    .test div { white-space: nowrap; text-align: center; width: 3em; display: inline-block; }
    </style></head><body><div class="test"><div>Ÿ <span>Ÿ</span></div></div></body></html>"#;
    let f1 = render_to_framebuffer_with_base(with_tt, "", &cfg, None);
    let f2 = render_to_framebuffer_with_base(prett, "", &cfg, None);
    // 双页 XOR
    let mut diff = 0u32;
    for y in 0..f1.height as usize {
        for x in 0..f1.width as usize {
            let i = (y * f1.width as usize + x) * 4;
            let j = (y * f2.width as usize + x) * 4;
            let d = (f1.data[i] as i32 - f2.data[j] as i32).abs()
                + (f1.data[i + 1] as i32 - f2.data[j + 1] as i32).abs()
                + (f1.data[i + 2] as i32 - f2.data[j + 2] as i32).abs();
            if d > 30 {
                diff += 1;
            }
        }
    }
    println!("with_tt vs prett(Ÿ hard-coded): diff={diff}");
    // 各自 runs
    for (label, f) in [("with_tt", &f1), ("prett  ", &f2)] {
        let y = 55usize;
        let mut xs: Vec<usize> = Vec::new();
        let mut in_run = false;
        for x in 0..f.width as usize {
            let i = (y * f.width as usize + x) * 4;
            let nw = f.data[i] < 250 || f.data[i + 1] < 250 || f.data[i + 2] < 250;
            if nw && !in_run {
                xs.push(x);
                in_run = true;
            } else if !nw {
                in_run = false;
            }
        }
        println!("{label} y55 runs: {:?}", &xs[..xs.len().min(8)]);
    }
}

/// R4133 勘察十四：word-spacing nbsp 定性（inline 流测量）——块级 p 直接文本，
/// 用像素扫描文本 glyph 的 x 范围测宽度。三组对照：space / nbsp / tab。
#[test]
#[ignore]
fn debug_r4133_word_spacing_nbsp3() {
    let cfg = ReftestConfig::default();
    let mk = |txt: &str, ws: bool| {
        format!(
            r#"<!DOCTYPE html><html><head><style>
            body {{ margin:0; }}
            p {{ margin:0; font-family: monospace; font-size:16px; color: black; {} }}
            </style></head><body>
            <p>{}</p></body></html>"#,
            if ws { "word-spacing: 4em;" } else { "" },
            txt
        )
    };
    let text_extent = |html: &str| -> f32 {
        let fb = render_to_framebuffer_with_base(html, "", &cfg, None);
        let mut max_x = 0usize;
        for row_px in fb.data.chunks(fb.width as usize * 4) {
            for (x, px) in row_px.chunks(4).enumerate() {
                if px[0] < 128 && px[1] < 128 && px[2] < 128 && x > max_x {
                    max_x = x;
                }
            }
        }
        max_x as f32
    };
    for (label, txt) in [("nbsp", "A&#160;B"), ("space", "A B"), ("plain", "AB")] {
        let w0 = text_extent(&mk(txt, false));
        let w1 = text_extent(&mk(txt, true));
        println!("{label}: no-ws={w0:.1}px ws={w1:.1}px delta={:.1}", w1 - w0);
    }
}

/// R4133 勘察二十二：glyph 级 x 位（primitives）——「A B」B 字形 x，
/// ws 声明在 p vs span 的对照，彻底分离 layout/paint 两侧。
#[test]
#[ignore]
fn debug_r4133_ws_glyph_primitives() {
    for (label, html) in [
        (
            "p-ws",
            "<html><body><p style=\"font-size:16px; word-spacing:64px\">A B</p></body></html>",
        ),
        (
            "span-ws",
            "<html><body><p style=\"font-size:16px\"><span style=\"word-spacing:64px\">A B</span></p></body></html>",
        ),
        (
            "p-ws-nbsp",
            "<html><body><p style=\"font-size:16px; word-spacing:64px\">A&#160;B</p></body></html>",
        ),
        (
            "span-ws-nbsp",
            "<html><body><p style=\"font-size:16px\"><span style=\"word-spacing:64px\">A&#160;B</span></p></body></html>",
        ),
    ] {
        let mut pipeline = zero_engine::RenderPipeline::new(800.0, 600.0);
        pipeline.set_skip_indicators(true);
        let font_loader = reftest_fonts::create_font_loader();
        pipeline.set_font_resolver(font_loader.build_font_resolver());
        let result = pipeline.render_html(html, "");
        let glyphs: Vec<_> = result.primitives().glyphs.iter().filter(|g| g.glyph_id != 0).collect();
        let xs: Vec<String> = glyphs
            .iter()
            .filter_map(|g| g.glyph_id.try_into().ok().map(|c: char| format!("{c}@{:.1}", g.x)))
            .collect();
        println!("{label}: {}", xs.join(" "));
    }
}

/// R4133 勘察二十三：span+nbsp 的 fragment 文本字符 dump——glyph code_point 序列。
#[test]
#[ignore]
fn debug_r4133_ws_span_nbsp_glyphs() {
    let html =
        "<html><body><p style=\"font-size:16px\"><span style=\"word-spacing:64px\">A&#160;B</span></p></body></html>";
    let mut pipeline = zero_engine::RenderPipeline::new(800.0, 600.0);
    pipeline.set_skip_indicators(true);
    let font_loader = reftest_fonts::create_font_loader();
    pipeline.set_font_resolver(font_loader.build_font_resolver());
    let result = pipeline.render_html(html, "");
    for g in result.primitives().glyphs.iter().filter(|g| g.glyph_id != 0) {
        let ch = char::try_from(g.glyph_id).unwrap_or('?');
        println!("glyph '{ch}' U+{:04X} @ x={:.2}", g.glyph_id, g.x);
    }
}

/// R4134 勘察一：span-bg 全宽伪影最小复现——嵌套 inline span（含 padding-left）
/// 的 bg 是否画满行宽。四组对照：单 span bg / 嵌套 span bg+padding / 纯文本 /
/// 单 span bg+padding。
#[test]
#[ignore]
fn debug_r4134_span_bg_fullwidth() {
    let cfg = ReftestConfig::default();
    let mk = |body: &str| {
        format!(
            r#"<!DOCTYPE html><html><head><style>
            body {{ margin:0; }}
            p {{ margin:1em; font-family: monospace; font-size:16px; }}
            .blue {{ background: blue; color: blue; }}
            .spacer {{ padding-left: 4em; }}
            </style></head><body>{body}</body></html>"#
        )
    };
    let cases = [
        ("single-bg", r#"<p><span class="blue">A B</span></p>"#),
        (
            "nested-bg-pad",
            r#"<p><span class="blue">A <span class="spacer"></span>B</span></p>"#,
        ),
        ("single-bg-pad", r#"<p><span class="blue spacer">A B</span></p>"#),
        ("plain-text", r#"<p>A B</p>"#),
    ];
    for (label, body) in cases {
        let html = mk(body);
        let fb = render_to_framebuffer_with_base(&html, "", &cfg, None);
        // 找蓝 bar 范围（蓝 >150 且红 <100）
        let mut first: Option<usize> = None;
        let mut last = 0usize;
        let mut rows = 0u32;
        for y in 0..fb.height as usize {
            for x in 0..fb.width as usize {
                let i = (y * fb.width as usize + x) * 4;
                if fb.data[i + 2] > 150 && fb.data[i] < 100 {
                    if first.is_none() {
                        first = Some(x);
                    }
                    last = last.max(x);
                    rows += 1;
                }
            }
        }
        println!("{label}: blue bar {first:?}..{last} px_count={rows}");
    }
}

/// R4134 勘察二：布局树 dump——nested-bg-pad 案的外层 span 盒宽（taffy 拉伸
/// vs 内容宽）。
#[test]
#[ignore]
fn debug_r4134_span_bg_layout_dump() {
    let cfg = ReftestConfig::default();
    let mk = |body: &str| {
        format!(
            r#"<!DOCTYPE html><html><head><style>
            body {{ margin:0; }}
            p {{ margin:1em; font-family: monospace; font-size:16px; }}
            .blue {{ background: blue; color: blue; }}
            .spacer {{ padding-left: 4em; }}
            </style></head><body>{body}</body></html>"#
        )
    };
    for (label, body) in [
        ("single-bg", r#"<p><span class="blue">A B</span></p>"#),
        (
            "nested-bg-pad",
            r#"<p><span class="blue">A <span class="spacer"></span>B</span></p>"#,
        ),
    ] {
        let html = mk(body);
        let (_fb, root, _h) = render_to_framebuffer_with_layout_with_base(&html, "", &cfg, None);
        fn walk(b: &zero_layout_engine::types::LayoutBox, depth: usize, out: &mut Vec<String>) {
            let tag = b.node_id.map(|id| format!("{id:?}")).unwrap_or("-".into());
            out.push(format!(
                "d{depth} node={tag} x={:.1} y={:.1} w={:.1} h={:.1}",
                b.x, b.y, b.width, b.height
            ));
            for c in &b.children {
                walk(c, depth + 1, out);
            }
        }
        let mut out = Vec::new();
        walk(&root, 0, &mut out);
        println!("{label}: {}", out.join(" | "));
    }
}

/// R4134 勘察三：纯文本嵌套对照——嵌套 span 有内容（非空 inline）时的外层
/// bg 宽。分离「空 inline 子贡献 0」与「文本丢失」两个变量。
#[test]
#[ignore]
fn debug_r4134_nested_variants() {
    let cfg = ReftestConfig::default();
    let mk = |body: &str| {
        format!(
            r#"<!DOCTYPE html><html><head><style>
            body {{ margin:0; }}
            p {{ margin:1em; font-family: monospace; font-size:16px; }}
            .blue {{ background: blue; color: blue; }}
            .spacer {{ padding-left: 4em; }}
            </style></head><body>{body}</body></html>"#
        )
    };
    let bar = |html: &str| -> (Option<usize>, usize) {
        let fb = render_to_framebuffer_with_base(html, "", &cfg, None);
        let mut first = None;
        let mut last = 0usize;
        for y in 0..fb.height as usize {
            for x in 0..fb.width as usize {
                let i = (y * fb.width as usize + x) * 4;
                if fb.data[i + 2] > 150 && fb.data[i] < 100 {
                    if first.is_none() {
                        first = Some(x);
                    }
                    last = last.max(x);
                }
            }
        }
        (first, last)
    };
    let cases = [
        (
            "nested-nonempty",
            r#"<p><span class="blue">A <span class="spacer">x</span>B</span></p>"#,
        ),
        (
            "nested-empty-nopad",
            r#"<p><span class="blue">A <span>B</span></span></p>"#,
        ),
        (
            "nested-empty-pad-text-after",
            r#"<p><span class="blue"><span class="spacer"></span>TEXT</span></p>"#,
        ),
    ];
    for (label, body) in cases {
        let (f, l) = bar(&mk(body));
        println!("{label}: bar {f:?}..{l} len={}", l - f.unwrap_or(0));
    }
}

/// R4135 勘察：border-image-repeat round-003 像素带定位——diff 集中在角还是边。
#[test]
#[ignore]
fn debug_r4135_border_image_round() {
    let cfg = ReftestConfig::default();
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-backgrounds");
    let html = std::fs::read_to_string(base.join("border-image-repeat-round-003.html")).expect("read test");
    let ref_html =
        std::fs::read_to_string(base.join("reference/border-image-repeat-round-003-ref.html")).expect("read ref");
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, Some(&base));
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, Some(&base));
    let mut row_diff = vec![0u32; fb.height as usize];
    for (y, row) in row_diff.iter_mut().enumerate() {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            let j = (y * ref_fb.width as usize + x) * 4;
            let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
            if d > 30 {
                *row += 1;
            }
        }
    }
    let mut bands: Vec<(usize, usize, u32)> = Vec::new();
    for (y, cnt) in row_diff.iter().enumerate() {
        if *cnt > 0 {
            match bands.last_mut() {
                Some(b) if b.1 + 1 == y => {
                    b.1 = y;
                    b.2 += *cnt;
                }
                _ => bands.push((y, y, *cnt)),
            }
        }
    }
    for (y0, y1, t) in bands.iter().take(10) {
        println!("band y{y0}..{y1}: {t}px");
    }
    println!(
        "total bands: {} total-rows-with-diff: {}",
        bands.len(),
        row_diff.iter().filter(|c| **c > 0).count()
    );
}

/// R4135 勘察七：ref 页 inline-table 盒位置 dump——3 个 subtest 的 y/x/宽高。
#[test]
#[ignore]
fn debug_r4135_ref_subtest_boxes() {
    let cfg = ReftestConfig::default();
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-backgrounds");
    let ref_html =
        std::fs::read_to_string(base.join("reference/border-image-repeat-round-003-ref.html")).expect("read");
    let (_fb, root, _h) = render_to_framebuffer_with_layout_with_base(&ref_html, "", &cfg, Some(&base));
    fn walk(b: &zero_layout_engine::types::LayoutBox, depth: usize, out: &mut Vec<String>) {
        if depth <= 3 {
            let tag = b.node_id.map(|id| format!("{id:?}")).unwrap_or("-".into());
            out.push(format!(
                "d{depth} {tag} x={:.0} y={:.0} w={:.0} h={:.0}",
                b.x, b.y, b.width, b.height
            ));
        }
        for c in &b.children {
            walk(c, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(&root, 0, &mut out);
    for l in out.iter().take(16) {
        println!("{l}");
    }
}

/// R4135 勘察十：不同高度区分 taffy 堆叠 vs IFC 换行——s1 h=100 s2 h=50。
#[test]
#[ignore]
fn debug_r4135_stack_vs_wrap() {
    let cfg = ReftestConfig::default();
    let html = r#"<!DOCTYPE html><html><head><style>
    body { margin: 8px; }
    div#s1 { background-color: black; display: inline-table; margin-right: 1em;
             table-layout: fixed; height: 100px; width: 224px; }
    div#s2 { background-color: black; display: inline-table; table-layout: fixed;
             height: 50px; width: 208px; }
    .r { display: table-row; }
    .c { display: table-cell; }
    </style></head><body>
    <div id="s1"><div class="r"><div class="c"></div></div></div>
    <div id="s2"><div class="r"><div class="c"></div></div></div>
    </body></html>"#;
    let doc = zero_dom::parse_html(html);
    let (_fb, root, _h) = render_to_framebuffer_with_layout_with_base(html, "", &cfg, None);
    fn find2(root: &zero_layout_engine::types::LayoutBox, doc: &zero_dom::Document) -> Vec<(String, f32, f32, f32)> {
        let mut out = Vec::new();
        fn walk(
            b: &zero_layout_engine::types::LayoutBox,
            doc: &zero_dom::Document,
            out: &mut Vec<(String, f32, f32, f32)>,
        ) {
            if let Some(nid) = b.node_id
                && let Some(n) = doc.get(nid)
                && let zero_dom::NodeKind::Element(e) = &n.kind
                && let Some(id) = e.get_attribute("id")
            {
                out.push((id, b.x, b.y, b.width));
            }
            for c in &b.children {
                walk(c, doc, out);
            }
        }
        walk(root, doc, &mut out);
        out
    }
    for (id, x, y, w) in find2(&root, &doc) {
        println!("{id}: x={x:.0} y={y:.0} w={w:.0}");
    }
    println!("y=0 both = same-line; s2 y=100 = taffy-stack; s2 y~100+line = IFC-wrap");
}

/// R4135 勘察十二：属性级 bisect——从 full bisect 逐步退化到 simple，定位翻转属性。
#[test]
#[ignore]
fn debug_r4135_property_bisect() {
    let cfg = ReftestConfig::default();
    // 变体 = 逐步去掉可疑属性
    let variants: Vec<(&str, String)> = vec![
        (
            "A-full-bisect",
            r#"<!DOCTYPE html><html><head><style>
            body { margin: 8px; }
            div#s1 { background-color: black; display: inline-table; margin-right: 1em;
                     table-layout: fixed; height: 100px; width: 224px; }
            div#s2 { background-color: black; display: inline-table; table-layout: fixed;
                     height: 50px; width: 208px; }
            .r { display: table-row; } .c { display: table-cell; }
            </style></head><body>
            <div id="s1"><div class="r"><div class="c"></div></div></div>
            <div id="s2"><div class="r"><div class="c"></div></div></div>
            </body></html>"#
                .to_string(),
        ),
        (
            "B-no-rows",
            r#"<!DOCTYPE html><html><head><style>
            body { margin: 8px; }
            div#s1 { background-color: black; display: inline-table; margin-right: 1em;
                     table-layout: fixed; height: 100px; width: 224px; }
            div#s2 { background-color: black; display: inline-table; table-layout: fixed;
                     height: 50px; width: 208px; }
            </style></head><body>
            <div id="s1"></div>
            <div id="s2"></div>
            </body></html>"#
                .to_string(),
        ),
        (
            "C-no-rows-no-fixed",
            r#"<!DOCTYPE html><html><head><style>
            body { margin: 8px; }
            div#s1 { background-color: black; display: inline-table; margin-right: 1em;
                     height: 100px; width: 224px; }
            div#s2 { background-color: black; display: inline-table;
                     height: 50px; width: 208px; }
            </style></head><body>
            <div id="s1"></div>
            <div id="s2"></div>
            </body></html>"#
                .to_string(),
        ),
        (
            "D-no-rows-no-idcss",
            r#"<!DOCTYPE html><html><head><style>
            body { margin: 8px; }
            .s { background-color: black; display: inline-table; }
            </style></head><body>
            <div class="s" style="margin-right: 1em; height: 100px; width: 224px;"></div>
            <div class="s" style="height: 50px; width: 208px;"></div>
            </body></html>"#
                .to_string(),
        ),
        (
            "E-simple-h50",
            r#"<!DOCTYPE html><html><head><style>
            body { margin: 8px; }
            .t { display: inline-table; height: 50px; width: 100px; background: blue; }
            </style></head><body>
            <div class="t"></div><div class="t"></div>
            </body></html>"#
                .to_string(),
        ),
    ];
    for (label, html) in variants {
        let doc = zero_dom::parse_html(&html);
        let (_fb, root, _h) = render_to_framebuffer_with_layout_with_base(&html, "", &cfg, None);
        let mut out: Vec<(String, f32, f32, f32)> = Vec::new();
        fn walk(
            b: &zero_layout_engine::types::LayoutBox,
            doc: &zero_dom::Document,
            out: &mut Vec<(String, f32, f32, f32)>,
        ) {
            if let Some(nid) = b.node_id
                && let Some(n) = doc.get(nid)
                && let zero_dom::NodeKind::Element(e) = &n.kind
            {
                let key = e.get_attribute("id").or_else(|| e.get_attribute("class"));
                if let Some(k) = key {
                    out.push((format!("{k}:{:.0},{:.0},{:.0}", b.x, b.y, b.width), 0.0, 0.0, 0.0));
                }
            }
            for c in &b.children {
                walk(c, doc, out);
            }
        }
        walk(&root, &doc, &mut out);
        let s: Vec<String> = out.iter().map(|(k, _, _, _)| k.clone()).collect();
        println!("{label}: {}", s.join(" | "));
    }
}

/// R4136 勘察：calc() margin px 部分——普通块流（非 intrinsic）下
/// margin-left: calc(10% + 100px) 的占位（应 = 10%×CB + 100px）。
#[test]
#[ignore]
fn debug_r4136_calc_margin() {
    let cfg = ReftestConfig::default();
    // 容器 400px；内层带 margin-left: calc(10% + 100px) 的 50px 绿块。
    // chromium：绿块 x = 40 + 100 = 140。
    let html = r#"<!DOCTYPE html><html><head><style>
        body { margin: 0; }
        .wrap { width: 400px; height: 60px; background: red; position: relative; }
        .inner { width: 50px; height: 50px; background: green; margin-left: calc(10% + 100px); }
        </style></head><body>
        <div class="wrap"><div class="inner"></div></div>
        </body></html>"#;
    let fb = render_to_framebuffer_with_base(html, "", &cfg, None);
    // 找绿块最左 x
    let mut first: Option<usize> = None;
    for y in 0..fb.height as usize {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            if fb.data[i + 1] > 100 && fb.data[i] < 100 && fb.data[i + 2] < 100 && first.is_none_or(|prev| x < prev) {
                first = Some(x);
            }
        }
    }
    println!("calc(10%+100px) @400px wrap: green starts at x={first:?} (expect 140)");
    // 对照 2：纯百分比 margin calc(10% + 0px)
    let html2 = r#"<!DOCTYPE html><html><head><style>
        body { margin: 0; }
        .wrap { width: 400px; height: 60px; background: red; position: relative; }
        .inner { width: 50px; height: 50px; background: green; margin-left: calc(10% + 0px); }
        </style></head><body>
        <div class="wrap"><div class="inner"></div></div>
        </body></html>"#;
    let fb2 = render_to_framebuffer_with_base(html2, "", &cfg, None);
    let mut first2: Option<usize> = None;
    for y in 0..fb2.height as usize {
        for x in 0..fb2.width as usize {
            let i = (y * fb2.width as usize + x) * 4;
            if fb2.data[i + 1] > 100 && fb2.data[i] < 100 && fb2.data[i + 2] < 100 && first2.is_none_or(|prev| x < prev)
            {
                first2 = Some(x);
            }
        }
    }
    println!("calc(10%+0px) @400px: green starts at x={first2:?} (expect 40)");
}

/// R4137 勘察：invalid-001 残差定性——green inset 阴影的绘制几何。
#[test]
#[ignore]
fn debug_r4137_invalid_residual() {
    let cfg = ReftestConfig::default();
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-backgrounds");
    let html = std::fs::read_to_string(base.join("box-shadow-invalid-001.html")).expect("read");
    let ref_html = std::fs::read_to_string(base.join("reference/ref-filled-green-100px-square.xht")).expect("read");
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, Some(&base));
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, Some(&base));
    let mut row_diff = vec![0u32; fb.height as usize];
    for (y, row) in row_diff.iter_mut().enumerate() {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            let j = (y * ref_fb.width as usize + x) * 4;
            let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
            if d > 30 {
                *row += 1;
            }
        }
    }
    let mut bands: Vec<(usize, usize, u32)> = Vec::new();
    for (y, cnt) in row_diff.iter().enumerate() {
        if *cnt > 0 {
            match bands.last_mut() {
                Some(b) if b.1 + 1 == y => {
                    b.1 = y;
                    b.2 += *cnt;
                }
                _ => bands.push((y, y, *cnt)),
            }
        }
    }
    let s: Vec<String> = bands
        .iter()
        .take(6)
        .map(|(a, b, t)| format!("y{a}..{b}({t})"))
        .collect();
    println!("invalid-001 diff bands: {}", s.join(" "));
}

/// R4138 勘察：box-shadow calc 参数——test 页 vs ref 页（26px 43px 60px）像素对比。
#[test]
#[ignore]
fn debug_r4138_shadow_calc() {
    let cfg = ReftestConfig::default();
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-backgrounds");
    let html = std::fs::read_to_string(base.join("box-shadow-calc.html")).expect("read");
    let ref_html = std::fs::read_to_string(base.join("box-shadow-calc-ref.html")).expect("read");
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, Some(&base));
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, Some(&base));
    // 黑色像素 run 带（阴影位置）：test vs ref
    for (label, f) in [("test", &fb), ("ref ", &ref_fb)] {
        let mut xs: Vec<usize> = Vec::new();
        let mut ys: Vec<usize> = Vec::new();
        for y in 0..f.height as usize {
            for x in 0..f.width as usize {
                let i = (y * f.width as usize + x) * 4;
                if f.data[i] < 50 && f.data[i + 1] < 50 && f.data[i + 2] < 50 {
                    xs.push(x);
                    ys.push(y);
                }
            }
        }
        if xs.is_empty() {
            println!("{label}: no black pixels");
        } else {
            let (x0, x1) = (xs.iter().min().unwrap(), xs.iter().max().unwrap());
            let (y0, y1) = (ys.iter().min().unwrap(), ys.iter().max().unwrap());
            println!("{label}: black extent x{x0}..{x1} y{y0}..{y1}");
        }
    }
}

/// R4138 勘察五：calc 阴影解析 bisect——从简到繁。
#[test]
#[ignore]
fn debug_r4138_parse_bisect() {
    for (label, val) in [
        ("plain", "10px 20px black"),
        ("calc-ox", "calc(1em + 10px) 20px black"),
        ("calc-oy", "10px calc(2em + 11px) black"),
        ("calc-blur", "10px 20px calc(3em + 12px) black"),
        ("full", "calc(1em + 10px) calc(2em + 11px) calc(3em + 12px) black"),
    ] {
        let r = zero_css_parser::values::parse_box_shadow(val, false);
        println!("{label}: {}", if r.is_some() { "OK" } else { "None" });
    }
}

/// R4139 勘察：outset 阴影方角——test vs ref 像素 diff 带（8 subtest 位置）。
#[test]
#[ignore]
fn debug_r4139_outset_no_radius() {
    let cfg = ReftestConfig::default();
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-backgrounds");
    let html = std::fs::read_to_string(base.join("box-shadow-outset-without-border-radius-001.html")).expect("read");
    let ref_html = std::fs::read_to_string(base.join("reference/box-shadow-outset-without-border-radius-001-ref.html"))
        .expect("read");
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, Some(&base));
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, Some(&base));
    let mut row_diff = vec![0u32; fb.height as usize];
    for (y, row) in row_diff.iter_mut().enumerate() {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            let j = (y * ref_fb.width as usize + x) * 4;
            let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
            if d > 30 {
                *row += 1;
            }
        }
    }
    let mut bands: Vec<(usize, usize, u32)> = Vec::new();
    for (y, cnt) in row_diff.iter().enumerate() {
        if *cnt > 0 {
            match bands.last_mut() {
                Some(b) if b.1 + 1 == y => {
                    b.1 = y;
                    b.2 += *cnt;
                }
                _ => bands.push((y, y, *cnt)),
            }
        }
    }
    let s: Vec<String> = bands
        .iter()
        .take(8)
        .map(|(a, b, t)| format!("y{a}..{b}({t})"))
        .collect();
    println!("outset-no-radius diff bands: {}", s.join(" "));
    // 各带 x 范围（test 有墨 ref 无墨 = ZW 多画的；反之 = ZW 缺的）
    let dark = |f: &zero_render_foundation::surface::FrameBuffer, x: usize, y: usize| -> bool {
        let i = (y * f.width as usize + x) * 4;
        f.data[i] < 60 && f.data[i + 1] < 60 && f.data[i + 2] < 60
    };
    for (y0, y1, _t) in bands.iter().take(8) {
        let mid = (y0 + y1) / 2;
        let mut extra: Vec<(usize, usize)> = Vec::new();
        let mut missing: Vec<(usize, usize)> = Vec::new();
        for x in 0..fb.width as usize {
            let t_has = dark(&fb, x, mid);
            let r_has = dark(&ref_fb, x, mid);
            if t_has && !r_has {
                if let Some(last) = extra.last_mut() {
                    if x - last.1 <= 2 {
                        last.1 = x;
                    } else {
                        extra.push((x, x));
                    }
                } else {
                    extra.push((x, x));
                }
            } else if r_has && !t_has {
                if let Some(last) = missing.last_mut() {
                    if x - last.1 <= 2 {
                        last.1 = x;
                    } else {
                        missing.push((x, x));
                    }
                } else {
                    missing.push((x, x));
                }
            }
        }
        let e: Vec<String> = extra.iter().take(3).map(|(a, b)| format!("x{a}-{b}")).collect();
        let m: Vec<String> = missing.iter().take(3).map(|(a, b)| format!("x{a}-{b}")).collect();
        println!("  y{mid}: extra[{e:?}] missing[{m:?}]");
    }
}

/// R4139 探针：inline-block + vertical-align:top + margin-top 的盒顶 y 定位
///（chromium 期望 8+32=40；ZW 观测 ~65 → margin-top 双计假设验证）。
#[test]
#[ignore]
fn debug_r4139_inline_block_margin_top() {
    let cfg = ReftestConfig::default();
    for mt in [0u32, 8, 16, 32, 42] {
        let html = format!(
            "<body style=\"margin:8px\"><div style=\"display:inline-block;vertical-align:top;margin-top:{mt}px;width:80px;height:80px;background:black\"></div></body>"
        );
        let fb = render_to_framebuffer_with_base(&html, "", &cfg, None);
        let mut top = None;
        'outer: for y in 0..fb.height as usize {
            for x in 0..fb.width as usize {
                let i = (y * fb.width as usize + x) * 4;
                if fb.data[i] < 60 && fb.data[i + 1] < 60 && fb.data[i + 2] < 60 {
                    top = Some(y);
                    break 'outer;
                }
            }
        }
        println!("margin-top:{mt} → black top y = {:?}", top);
    }
    // 对照：block 布局（无 inline-block）
    for mt in [0u32, 32] {
        let html = format!(
            "<body style=\"margin:8px\"><div style=\"display:block;margin-top:{mt}px;width:80px;height:80px;background:black\"></div></body>"
        );
        let fb = render_to_framebuffer_with_base(&html, "", &cfg, None);
        let mut top = None;
        'outer: for y in 0..fb.height as usize {
            for x in 0..fb.width as usize {
                let i = (y * fb.width as usize + x) * 4;
                if fb.data[i] < 60 && fb.data[i + 1] < 60 && fb.data[i + 2] < 60 {
                    top = Some(y);
                    break 'outer;
                }
            }
        }
        println!("block margin-top:{mt} → black top y = {:?}", top);
    }
}

/// R4140 探针：直接布局 case A/B/E（body margin 8 + inline-block mt:32 组合），
/// dump 布局树各盒——定位双计层级（taffy 折叠抬升 vs IFC run.y）。
#[test]
#[ignore]
fn debug_r4140_layout_dump() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;

    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!(
            "{pad}box node_id={:?} x={} y={} w={} h={} mt={} mb={} cheight={}",
            b.node_id, b.x, b.y, b.width, b.height, b.margin_top, b.margin_bottom, b.content_height
        );
        for c in &b.children {
            dump(c, depth + 1);
        }
    }

    for (label, markup) in [
        ("A", r#"<body><div class="atom"></div></body>"#),
        ("B", r#"<body>x<div class="atom"></div></body>"#),
        ("E", r#"<body><div class="plain"></div><div class="atom"></div></body>"#),
    ] {
        let html = format!(
            r#"<html><head><style>
        body {{ margin: 8px; }}
        .atom {{ display: inline-block; vertical-align: top; margin-top: 32px; width: 20px; height: 20px; background: red; }}
        .plain {{ display: inline-block; vertical-align: top; width: 20px; height: 20px; background: blue; }}
    </style></head>{}</html>"#,
            markup
        );
        println!("=== case {label} ===");
        let doc = parse_html(&html);
        let stylesheet = CssParser::parse_stylesheet(
            "body { margin: 8px; } .atom { display: inline-block; vertical-align: top; margin-top: 32px; width: 20px; height: 20px; background: red; } .plain { display: inline-block; vertical-align: top; width: 20px; height: 20px; background: blue; }",
        );
        let mut sys = StyleSystem::new();
        let styles = sys.compute_styles(&doc, &[stylesheet]);
        let mut engine = LayoutEngine::new(800.0, 600.0);
        let result = engine.compute(&doc, &styles);
        dump(&result.root, 1);
    }
}

/// R4140 锚点：inline-block margin-top 语义谱（chromium：盒顶 = body margin + mt）。
/// 双计 bug（本轮修复）时 mt:32 观测 64，正确值 40；mt 每档均校验。
#[test]
fn r4140_inline_block_first_atom_margin_top() {
    let cfg = ReftestConfig::default();
    for (mt, expect) in [(0u32, 8i64), (8, 16), (16, 24), (32, 40), (42, 50)] {
        let html = format!(
            "<body style=\"margin:8px\"><div style=\"display:inline-block;vertical-align:top;margin-top:{mt}px;width:80px;height:80px;background:black\"></div></body>"
        );
        let fb = render_to_framebuffer_with_base(&html, "", &cfg, None);
        let mut top = None;
        'outer: for y in 0..fb.height as usize {
            for x in 0..fb.width as usize {
                let i = (y * fb.width as usize + x) * 4;
                if fb.data[i] < 60 && fb.data[i + 1] < 60 && fb.data[i + 2] < 60 {
                    top = Some(y as i64);
                    break 'outer;
                }
            }
        }
        assert_eq!(
            top,
            Some(expect),
            "inline-block margin-top:{mt} 盒顶应 y={expect}（body margin 8 + mt，CSS §8.3.1 行内级不折叠）"
        );
    }
    // 对照：block 首子 margin 与 body 折叠（max(8,32)=32）——折叠语义不因本修复改变
    let html = "<body style=\"margin:8px\"><div style=\"display:block;margin-top:32px;width:80px;height:80px;background:black\"></div></body>";
    let fb = render_to_framebuffer_with_base(html, "", &cfg, None);
    let mut top = None;
    'outer: for y in 0..fb.height as usize {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            if fb.data[i] < 60 && fb.data[i + 1] < 60 && fb.data[i + 2] < 60 {
                top = Some(y as i64);
                break 'outer;
            }
        }
    }
    assert_eq!(top, Some(32), "block 首子 margin 仍应与 body 折叠（max(8,32)=32）");
}

/// R4141 探针：case 061 布局树——bare display:table-cell span 序列是否生成匿名表。
#[test]
#[ignore]
fn debug_r4141_anon_table_061_tree() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("wpt-data/css/CSS2/tables/table-anonymous-objects-061.xht"),
    )
    .expect("read");
    let doc = parse_html(&html);
    let stylesheet = CssParser::parse_stylesheet("");
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!(
            "{pad}node={:?} x={} y={} w={} h={} mt={} cwidth={}",
            b.node_id, b.x, b.y, b.width, b.height, b.margin_top, b.content_width
        );
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4142 探针四：061 原案二分——剥离绿层/裁剪文案，定位触发因子。
#[test]
#[ignore]
fn debug_r4142_bisect_061() {
    let cfg = ReftestConfig::default();
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/CSS2/tables");
    let html = std::fs::read_to_string(base.join("table-anonymous-objects-061.xht")).expect("read");

    let count_red_bands = |doc_html: &str| -> Vec<(usize, usize)> {
        let fb = render_to_framebuffer_with_base(doc_html, "", &cfg, Some(&base));
        let mut rows: Vec<usize> = Vec::new();
        for y in 0..fb.height as usize {
            for x in 0..fb.width as usize {
                let i = (y * fb.width as usize + x) * 4;
                if fb.data[i] > 150 && fb.data[i + 1] < 120 && fb.data[i + 2] < 120 {
                    rows.push(y);
                    break;
                }
            }
        }
        let mut bands: Vec<(usize, usize)> = Vec::new();
        for y in &rows {
            match bands.last_mut() {
                Some(b) if y - b.1 <= 2 => b.1 = *y,
                _ => bands.push((*y, *y)),
            }
        }
        bands
    };

    // V0：原案
    let b0 = count_red_bands(&html);
    // V1：剥离整个绿色绝对定位层（第二个 relative 子 div）
    let v1 = {
        let s = html.clone();
        match s.find("<div style=\"position: absolute; z-index: 2;") {
            Some(start) => {
                format!("{}<div/></div></div></body></html>", &s[..start])
            }
            None => s.clone(),
        }
    };
    let b1 = count_red_bands(&v1);
    let fmt = |bands: &[(usize, usize)]| {
        bands
            .iter()
            .map(|(a, b)| format!("{a}..{b}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    println!("V0-orig: {} bands [{}]", b0.len(), fmt(&b0));
    println!("V1-no-green: {} bands [{}]", b1.len(), fmt(&b1));
}

/// R4143 勘察：box-shadow-table-row-display（17.54%）diff 带定位。
#[test]
#[ignore]
fn debug_r4143_row_display_shadow() {
    let cfg = ReftestConfig::default();
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-backgrounds");
    let html = std::fs::read_to_string(base.join("box-shadow-table-row-display.html")).expect("read");
    let ref_html = std::fs::read_to_string(base.join("box-shadow-table-row-display-ref.html")).expect("read");
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, Some(&base));
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, Some(&base));
    let mut bands: Vec<(usize, usize, u32)> = Vec::new();
    for y in 0..fb.height as usize {
        let mut cnt = 0u32;
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            let j = (y * ref_fb.width as usize + x) * 4;
            let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
            if d > 30 {
                cnt += 1;
            }
        }
        if cnt > 0 {
            match bands.last_mut() {
                Some(b) if b.1 + 1 == y => {
                    b.1 = y;
                    b.2 += cnt;
                }
                _ => bands.push((y, y, cnt)),
            }
        }
    }
    for (y0, y1, t) in bands.iter().take(8) {
        println!("diff band y{y0}..{y1} ({t}px)");
    }
    // 页面 ink 布局：灰行块位置
    let gray_rows = |f: &zero_render_foundation::surface::FrameBuffer| -> Vec<(usize, usize)> {
        #[allow(clippy::needless_range_loop)]
        fn bands_of(rows: Vec<usize>) -> Vec<(usize, usize)> {
            let mut bands: Vec<(usize, usize)> = Vec::new();
            for y in &rows {
                match bands.last_mut() {
                    Some(b) if y - b.1 <= 2 => b.1 = *y,
                    _ => bands.push((*y, *y)),
                }
            }
            bands
        }
        let _ = bands_of;

        let mut rows: Vec<usize> = Vec::new();
        for y in 0..f.height as usize {
            for x in 0..f.width as usize {
                let i = (y * f.width as usize + x) * 4;
                let (r, g, b) = (f.data[i], f.data[i + 1], f.data[i + 2]);
                if (r as i32 - 153).abs() < 12 && (g as i32 - 153).abs() < 12 && (b as i32 - 153).abs() < 12 {
                    rows.push(y);
                    break;
                }
            }
        }
        let mut bands: Vec<(usize, usize)> = Vec::new();
        for y in &rows {
            match bands.last_mut() {
                Some(b) if y - b.1 <= 2 => b.1 = *y,
                _ => bands.push((*y, *y)),
            }
        }
        bands
    };
    println!("TEST gray rows {:?}", gray_rows(&fb));
    println!("REF  gray rows {:?}", gray_rows(&ref_fb));
}

/// R4143 探针二：行阴影 gap 区采样——test 页表格间隙 (y=260..289) 应有黑色 blur。
#[test]
#[ignore]
fn debug_r4143_gap_sample() {
    let cfg = ReftestConfig::default();
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-backgrounds");
    let html = std::fs::read_to_string(base.join("box-shadow-table-row-display.html")).expect("read");
    let ref_html = std::fs::read_to_string(base.join("box-shadow-table-row-display-ref.html")).expect("read");
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, Some(&base));
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, Some(&base));
    // 采样 gap 中线 y=270、块外左侧 x=20（块 x 50..250）、以及页顶 y=20
    for (label, x, y) in [
        ("gap1-mid", 150usize, 270usize),
        ("left-of-block", 20, 150),
        ("above-block", 150, 20),
    ] {
        let i = (y * fb.width as usize + x) * 4;
        let j = (y * ref_fb.width as usize + x) * 4;
        println!(
            "{label} ({x},{y}): TEST rgb({},{},{}) REF rgb({},{},{})",
            fb.data[i],
            fb.data[i + 1],
            fb.data[i + 2],
            ref_fb.data[j],
            ref_fb.data[j + 1],
            ref_fb.data[j + 2]
        );
    }
    // 全页暗度剖面（每 10px 行平均亮度，看阴影晕染分布差异）
    for y in (0..600usize).step_by(100) {
        let avg = |f: &zero_render_foundation::surface::FrameBuffer| -> u32 {
            let mut sum = 0u64;
            for x in 0..f.width as usize {
                let i = (y * f.width as usize + x) * 4;
                sum += (f.data[i] as u64 + f.data[i + 1] as u64 + f.data[i + 2] as u64) / 3;
            }
            (sum / f.width as u64) as u32
        };
        println!("row y{y}: TEST avg={} REF avg={}", avg(&fb), avg(&ref_fb));
    }
}

/// R4144 勘察：box-shadow-table-border-collapse-001（6.67%）diff 带定位。
#[test]
#[ignore]
fn debug_r4144_collapse_shadow() {
    let cfg = ReftestConfig::default();
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-backgrounds");
    let html = std::fs::read_to_string(base.join("box-shadow-table-border-collapse-001.html")).expect("read");
    let ref_html =
        std::fs::read_to_string(base.join("reference/box-shadow-table-border-collapse-001-ref.html")).expect("read");
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, Some(&base));
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, Some(&base));
    let mut bands: Vec<(usize, usize, u32)> = Vec::new();
    for y in 0..fb.height as usize {
        let mut cnt = 0u32;
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            let j = (y * ref_fb.width as usize + x) * 4;
            let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
            if d > 30 {
                cnt += 1;
            }
        }
        if cnt > 0 {
            match bands.last_mut() {
                Some(b) if b.1 + 1 == y => {
                    b.1 = y;
                    b.2 += cnt;
                }
                _ => bands.push((y, y, cnt)),
            }
        }
    }
    for (y0, y1, t) in bands.iter().take(8) {
        // 每带中线的 TEST/REF 墨色采样
        let mid = (y0 + y1) / 2;
        let sample = |f: &zero_render_foundation::surface::FrameBuffer| -> String {
            for x in 0..f.width as usize {
                let i = (mid * f.width as usize + x) * 4;
                if f.data[i] < 240 || f.data[i + 1] < 240 || f.data[i + 2] < 240 {
                    return format!("first-ink x{x} rgb({},{},{})", f.data[i], f.data[i + 1], f.data[i + 2]);
                }
            }
            "all-white".into()
        };
        println!(
            "diff band y{y0}..{y1} ({t}px) TEST[{}] REF[{}]",
            sample(&fb),
            sample(&ref_fb)
        );
    }
    if bands.is_empty() {
        println!("no diff bands");
    }
}

/// R4144 探针二：collapse 缘像素剖面——左缘 x 方向颜色扫描。
#[test]
#[ignore]
fn debug_r4144_edge_profile() {
    let cfg = ReftestConfig::default();
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-backgrounds");
    let html = std::fs::read_to_string(base.join("box-shadow-table-border-collapse-001.html")).expect("read");
    let ref_html =
        std::fs::read_to_string(base.join("reference/box-shadow-table-border-collapse-001-ref.html")).expect("read");
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, Some(&base));
    let ref_fb = render_to_framebuffer_with_base(&ref_html, "", &cfg, Some(&base));
    for y in [30usize, 60, 100, 150] {
        let mut profile = String::new();
        for x in [4usize, 8, 12, 20, 30, 36, 40, 60, 100, 140, 180, 220] {
            let i = (y * fb.width as usize + x) * 4;
            profile.push_str(&format!(
                "x{}:({},{},{}), ",
                x,
                fb.data[i],
                fb.data[i + 1],
                fb.data[i + 2]
            ));
        }
        let first_ink = |f: &zero_render_foundation::surface::FrameBuffer| -> String {
            for x in 0..f.width as usize {
                let i = (y * f.width as usize + x) * 4;
                if f.data[i] < 240 || f.data[i + 1] < 240 || f.data[i + 2] < 240 {
                    return format!(
                        "first-ink x{} rgb({},{},{})",
                        x,
                        f.data[i],
                        f.data[i + 1],
                        f.data[i + 2]
                    );
                }
            }
            "none".into()
        };
        println!("y{y} TEST {profile} | {}", first_ink(&fb));
        println!("y{y} REF  | {}", first_ink(&ref_fb));
    }
}

/// R4144 探针三：collapse 案布局树 dump。
#[test]
#[ignore]
fn debug_r4144_collapse_tree() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = r#"<html><head><style>
        table { border: red solid 29px; border-collapse: collapse; table-layout: fixed; width: 160px; }
        tr { border-color: blue; border-style: solid; }
        tr#top-row { border-width: 30px 30px 0px; }
        tr#bottom-row { border-width: 0px 30px 30px; }
        td { padding: 0; }
    </style></head><body style="margin:8px">
    <table><tr id="top-row"><td>1<td>2<tr id="bottom-row"><td>3<td>4</table></body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet(
        "table { border: red solid 29px; border-collapse: collapse; table-layout: fixed; width: 160px; } tr { border-color: blue; border-style: solid; } tr#top-row { border-width: 30px 30px 0px; } tr#bottom-row { border-width: 0px 30px 30px; } td { padding: 0; }",
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!(
            "{pad}node={:?} x={} y={} w={} h={} bl={} br={} bt={} bb={}",
            b.node_id, b.x, b.y, b.width, b.height, b.border_left, b.border_right, b.border_top, b.border_bottom
        );
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4144 探针四：collapse 案全页墨迹普查（行/列分布）。
#[test]
#[ignore]
fn debug_r4144_ink_census() {
    let cfg = ReftestConfig::default();
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-backgrounds");
    let html = std::fs::read_to_string(base.join("box-shadow-table-border-collapse-001.html")).expect("read");
    let fb = render_to_framebuffer_with_base(&html, "", &cfg, Some(&base));
    let mut rows: Vec<(usize, usize)> = Vec::new();
    for y in 0..fb.height as usize {
        let mut cnt = 0usize;
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            if fb.data[i] < 240 || fb.data[i + 1] < 240 || fb.data[i + 2] < 240 {
                cnt += 1;
            }
        }
        if cnt > 0 {
            rows.push((y, cnt));
        }
    }
    if rows.is_empty() {
        println!("PAGE BLANK");
        return;
    }
    let y0 = rows[0].0;
    let y1 = rows[rows.len() - 1].0;
    println!("ink rows y{y0}..{y1} ({} 行有墨), 首行墨数={}", rows.len(), rows[0].1);
}

/// R4147 勘察：intrinsic-percent-replaced-015 布局树——aspect-ratio 高度传递链。
#[test]
#[ignore]
fn debug_r4147_ipr015_tree() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = r#"<html><head><style>
        .outer { width: 200px; aspect-ratio: 2/1; }
        .inner { width: min-content; height: 100%; background: red; }
        img { height: 100%; }
    </style></head><body>
    <div class="outer"><div class="inner"><div style="height:100%">
    <img src="aspect-ratio/support/200x200-green.png"></div></div></div></body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet(
        ".outer { width: 200px; aspect-ratio: 2/1; } .inner { width: min-content; height: 100%; background: red; } img { height: 100%; }",
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!(
            "{pad}node={:?} x={} y={} w={} h={} cwidth={} cheight={}",
            b.node_id, b.x, b.y, b.width, b.height, b.content_width, b.content_height
        );
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4148 勘察：intrinsic-percent-replaced-024（flex 变体）布局树。
#[test]
#[ignore]
fn debug_r4148_ipr024_tree() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = r#"<html><head><style>
        .outer { display: flex; flex-direction: column; }
        .inner { display: flex; width: 100%; height: 100px; }
        .test { height: 100%; background: red; }
        .test > img { height: 100%; }
    </style></head><body>
    <div class="outer"><div class="inner"><div class="test">
    <img src="aspect-ratio/support/200x200-green.png"></div></div></div></body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet(
        ".outer { display: flex; flex-direction: column; } .inner { display: flex; width: 100%; height: 100px; } .test { height: 100%; background: red; } .test > img { height: 100%; }",
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!(
            "{pad}node={:?} x={} y={} w={} h={} cwidth={} cheight={}",
            b.node_id, b.x, b.y, b.width, b.height, b.content_width, b.content_height
        );
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4149 勘察 1：dynamic-011 变体（min-width:min-content + width:0px + canvas h:100%）
/// 布局树——min 关键字 floor 前后对照（`cargo test -- --nocapture --ignored`）。
#[test]
#[ignore]
fn debug_r4149_kw_min_floor() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let cases = [
        (
            "no-kw",
            r#"<body><div style="float: left; background: green; height: 100px"><div style="height: 100%"><canvas width="1" height="1" style="height: 100%"></canvas></div></div></body>"#,
        ),
        (
            "minwidth-mc",
            r#"<body><div style="float: left; background: green; height: 100px"><div style="min-width: min-content; width: 0px; height: 100%"><canvas width="1" height="1" style="height: 100%"></canvas></div></div></body>"#,
        ),
        (
            "maxwidth-mc",
            r#"<body><div style="float: left; background: green; height: 100px"><div style="max-width: min-content; width: 200px; height: 100%"><canvas width="1" height="1" style="height: 100%"></canvas></div></div></body>"#,
        ),
    ];
    for (name, body) in cases {
        let html = format!("<html>{body}</html>");
        let doc = parse_html(&html);
        let stylesheet = CssParser::parse_stylesheet("");
        let mut sys = StyleSystem::new();
        let styles = sys.compute_styles(&doc, &[stylesheet]);
        let mut engine = LayoutEngine::new(800.0, 600.0);
        let mut img_sizes = std::collections::HashMap::new();
        for canvas_id in doc.get_elements_by_tag_name("canvas") {
            let w = doc
                .get_attribute(canvas_id, "width")
                .and_then(|v| v.trim().parse::<f32>().ok())
                .unwrap_or(300.0);
            let h = doc
                .get_attribute(canvas_id, "height")
                .and_then(|v| v.trim().parse::<f32>().ok())
                .unwrap_or(150.0);
            img_sizes.insert(canvas_id, (w, h));
        }
        let result = engine.compute_with_img_sizes(&doc, &styles, img_sizes, std::collections::HashMap::new());
        println!("== case {name}");
        fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
            let pad = "  ".repeat(depth);
            println!(
                "{pad}node={:?} replaced={} w={} h={}",
                b.node_id, b.is_replaced, b.width, b.height
            );
            for c in &b.children {
                dump(c, depth + 1);
            }
        }
        dump(&result.root, 1);
    }
}

/// R4149 勘察 2：border-box-and-max-content-002（AR + content-box + max-width:max-content
/// + border-box padding .item）布局树——max 关键字 cap 臂 gate 验证。
#[test]
#[ignore]
fn debug_r4149_ar_maxcontent_cap() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = r#"<html><head><style>
        .wrapper { border: 1px solid red; width: max-content; }
        .item { max-width: max-content; height: 500px; aspect-ratio: 1; padding: 10px 20px; box-sizing: border-box; background-color: blue; }
    </style></head><body>
    <div class="wrapper"><div class="item"></div></div></body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet(
        ".wrapper { border: 1px solid red; width: max-content; } .item { max-width: max-content; height: 500px; aspect-ratio: 1; padding: 10px 20px; box-sizing: border-box; background-color: blue; }",
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!(
            "{pad}node={:?} replaced={} w={} h={}",
            b.node_id, b.is_replaced, b.width, b.height
        );
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4180 勘察：flex-basis-with-container-type（column flex 内 aspect-ratio:1 +
/// container-type:size 盒 → 100cqh 子）布局树（`cargo test -- --nocapture --ignored`）。
/// 实证：容器 computed width/height = Auto（尺寸来自布局期 aspect-ratio transfer）→
/// R4124 容器链条目 h=None → 子 100cqh 按 fail-closed 解析 0（styles map 实测 Px(0)）；
/// block 父同构 final h=100 系布局期 AR 传递后内容撑出的间接结果。修复需两遍样式
/// （布局后按实际容器尺寸 re-resolve cq 长度）= R4125 已挂账「auto 容器尺寸静态推导
/// 边界」深域，勿单点重试。
#[test]
#[ignore]
fn debug_r4180_flex_ct_tree() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = r#"<html><head><style>body{margin:0}</style></head><body>
    <div style="display: flex; flex-direction: column; width: 100px;">
      <div style="aspect-ratio: 1; container-type: size;">
        <div style="width:100%; height:100cqh; background: green;"></div>
      </div>
    </div></body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet(
        "body { margin: 0; } div { display: flex; flex-direction: column; width: 100px; } div > div { aspect-ratio: 1; container-type: size; } div > div > div { width: 100%; height: 100cqh; background: green; }",
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(480.0, 480.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!(
            "{pad}node={:?} x={} y={} w={} h={} cwidth={} cheight={}",
            b.node_id, b.x, b.y, b.width, b.height, b.content_width, b.content_height
        );
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4182 勘察：line-clamp-auto-043（max-height 盒 overflow 域 clamp 点）布局树
///（`cargo test -- --nocapture --ignored`）。实证：clamp 点落 .max-height 盒的
/// overflow 域（内容 3 行 > max-height 1lh=2 行，盒高定死不可收缩）时，clamp 由
/// 后继匿名文本块的 own-IFC cap 路径承接（clamped=true 而 cap=None——该路径无
/// ellipsis host 接线，ref 期望「Line B…」末行省略号）；ref 语义 = 约束盒整体消费
/// 后 clamp 点落其后的行（「clamp point can't be in the overflow of a box」）。
/// 修复需约束盒原子消费 + own-IFC cap 路径的 ellipsis 接线，与 auto-044 嵌套约束
/// 链「最后可行 clamp 点」搜索同域（深域挂账，勿单点重试）。
#[test]
#[ignore]
fn debug_r4182_auto043_tree() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = r#"<html><head><style>
.clamp {
  line-clamp: auto;
  max-height: 2lh;
  width: 500px;
  font: 16px / 32px serif;
  white-space: pre;
  background-color: yellow;
}
.max-height {
  max-height: 1lh;
  text-align: right;
}
</style></head><body style="margin:0">
<div class="clamp">
  <div class="max-height">Line 1
Line 2
Line 3</div>
  Line B
Line C</div>
</body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet(
        ".clamp { line-clamp: auto; max-height: 2lh; width: 500px; font: 16px / 32px serif; white-space: pre; background-color: yellow; } .max-height { max-height: 1lh; text-align: right; }",
    );
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!(
            "{pad}node={:?} y={} h={} cap={:?} clamped={} hidden={}",
            b.node_id, b.y, b.height, b.line_clamp_cap, b.line_clamp_clamped, b.line_clamp_hidden
        );
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4183 勘察：line-clamp-034（line-clamp 与 -webkit-line-clamp 级联竞争）布局树。
#[test]
#[ignore]
fn debug_r4183_lc034_tree() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = r#"<html><head><style>
.clamp {
  line-clamp: 4;
  -webkit-line-clamp: 4;
  font: 16px / 32px serif;
  white-space: pre;
  background-color: yellow;
}
</style></head><body style="margin:0">
<div class="clamp">Line 1
Line 2
Line 3
Line 4
Line 5</div></body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet(
        ".clamp { line-clamp: 4; -webkit-line-clamp: 4; font: 16px / 32px serif; white-space: pre; background-color: yellow; }",
    );
    let mut sys = StyleSystem::new();
    sys.set_viewport(480.0, 480.0);
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    for (id, st) in styles.iter() {
        if let Some(zero_dom::NodeData {
            kind: zero_dom::NodeKind::Element(e),
            ..
        }) = doc.get(*id)
            && e.local_name() == "div"
        {
            println!("div node={:?} line_clamp={:?}", id, st.line_clamp);
        }
    }
    let mut engine = LayoutEngine::new(480.0, 480.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!(
            "{pad}node={:?} y={} h={} cap={:?} clamped={} hidden={}",
            b.node_id, b.y, b.height, b.line_clamp_cap, b.line_clamp_clamped, b.line_clamp_hidden
        );
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4185 勘察：flexbox-single-line-clamp-1（单行 flex line cross 钳制到容器 max-height）。
#[test]
#[ignore]
fn debug_r4185_flex_single_line_clamp() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = r#"<html><head><style>
.container { display: flex; background: gray; max-height: 200px; }
.panel { background: lightblue; width: 150px; border: 1px solid purple; box-sizing: border-box; }
.tall-child { width: 50px; height: 400px; }
</style></head><body style="margin:0">
<div class="container">
  <div class="panel">
    <div class="tall-child"></div>
  </div>
</div></body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet(
        ".container { display: flex; background: gray; max-height: 200px; } .panel { background: lightblue; width: 150px; border: 1px solid purple; box-sizing: border-box; } .tall-child { width: 50px; height: 400px; }",
    );
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!(
            "{pad}node={:?} y={} h={} cw={} ch={}",
            b.node_id, b.y, b.height, b.content_width, b.content_height
        );
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4186 勘察：flex-align-content-end（wrap 多行 align-content:flex-end 打包位置）。
#[test]
#[ignore]
fn debug_r4186_align_content_end() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = r#"<html><head><style>
body { margin: 0; }
.container {
  position: relative;
  height: 14em;
  width: 20em;
  display: flex;
  flex-wrap: wrap;
  align-content: flex-end;
  background: red;
  margin: 1em;
  border: 1px solid black;
  font-size: 16px;
}
span {
  height: 2em;
  display: inline-block;
  flex: none;
  background: green;
  color: white;
  margin: 1em;
  width: 8em;
}
</style></head><body>
<div class="container"><span>first</span><span>second</span><span>third</span><span>forth</span></div>
</body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet(
        ".container { position: relative; height: 14em; width: 20em; display: flex; flex-wrap: wrap; align-content: flex-end; background: red; margin: 1em; border: 1px solid black; font-size: 16px; } span { height: 2em; display: inline-block; flex: none; background: green; color: white; margin: 1em; width: 8em; }",
    );
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!("{pad}node={:?} y={} h={} w={}", b.node_id, b.y, b.height, b.width);
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4186 勘察二：flex-align-content-end 像素 diff 定位（`cargo test -- --nocapture --ignored`）。
#[test]
#[ignore]
fn debug_r4186_align_content_end_pixels() {
    let case_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data/css/css-flexbox/flex-align-content-end.html");
    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/css-flexbox/reference/flex-align-content-end-ref.html");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = crate::reftest::ReftestConfig::default();
    let fb = crate::reftest::tests::render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = crate::reftest::tests::render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    let mut row_diff = vec![0u32; fb.height as usize];
    for (y, row) in row_diff.iter_mut().enumerate() {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            let j = (y * ref_fb.width as usize + x) * 4;
            let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
            if d > 30 {
                *row += 1;
            }
        }
    }
    let mut bands: Vec<(usize, usize, u32)> = Vec::new();
    for (y, cnt) in row_diff.iter().enumerate() {
        if *cnt > 0 {
            match bands.last_mut() {
                Some(b) if b.1 + 1 == y => {
                    b.1 = y;
                    b.2 += *cnt;
                }
                _ => bands.push((y, y, *cnt)),
            }
        }
    }
    for (y0, y1, total) in &bands {
        println!("diff band y={y0}..={y1} pixels={total}");
    }
    if bands.is_empty() {
        println!("zero diff — 全绿");
    }
}

/// R4186 勘察三：flexbox-overflow-horiz-001（definite 容器 cross → line cross = 内高，
/// stretch item = line − margin）。
#[test]
#[ignore]
fn debug_r4186_overflow_horiz() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = r#"<html><head><style>
body { margin: 0; }
.flexContainer { background: purple; display: flex; width: 70px; height: 70px; float: left; margin-right: 5px; }
.bigItem { background: blue; height: 200px; flex: 3; }
.smallItem { background: teal; margin-bottom: 10px; flex: 1; }
</style></head><body>
  <div class="flexContainer">
    <div class="bigItem"></div>
    <div class="smallItem"></div>
  </div>
</body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet(
        ".flexContainer { display: flex; width: 70px; height: 70px; } .bigItem { height: 200px; flex: 3; } .smallItem { margin-bottom: 10px; flex: 1; }",
    );
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!("{pad}node={:?} y={} h={} w={}", b.node_id, b.y, b.height, b.width);
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4187 勘察：flexbox-definite-sizes-003（嵌套 flex 链 max-height:100% 传播）。
#[test]
#[ignore]
fn debug_r4187_definite_sizes() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = r#"<html><head><style>
body { margin: 0; overflow: hidden }
.outerFlex { display: flex; width: 100px; max-height: 100px; }
.innerFlex { display: flex; width: 100px; background: red; align-items: flex-end; }
.block { width: 100px; max-height: 100%; background-color: green; }
</style></head><body>
<div class="outerFlex" style="max-height: 100px">
  <div class="innerFlex">
    <div class="block"><div style="height:9999px"></div></div>
  </div>
</div>
</body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet(
        ".outerFlex { display: flex; width: 100px; max-height: 100px; } .innerFlex { display: flex; width: 100px; background: red; align-items: flex-end; } .block { width: 100px; max-height: 100%; background-color: green; }",
    );
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!("{pad}node={:?} y={} h={} w={}", b.node_id, b.y, b.height, b.width);
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4188 勘察：`<p>` 段落页级偏移定量化（ref 页 p+div，找绿色方块起始行）。
#[test]
#[ignore]
fn debug_r4188_p_offset() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    // 模拟 definite-sizes-001-ref：默认 margin 的 body + p + 100 方块
    let html = r#"<html><head><style>div { width: 100px; height: 100px; background: green; }</style></head>
<body><p>Test passes if you see a green 100px x 100px square, and no red</p><div></div></body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet("div { width: 100px; height: 100px; background: green; }");
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!("{pad}node={:?} y={} h={} w={}", b.node_id, b.y, b.height, b.width);
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
    // chromium: body margin 8; p margin 16 collapsed with body? No — body has default margin 8,
    // p is first child → p's top margin collapses THROUGH body? body is not BFC... html/body
    // margin 8 + p margin 16: p top margin collapses with body's? body margin = 8 (UA), p
    // margin-top 16 → collapsed = max(8,16)=16? Chromium: html margin 0, body margin 8; p
    // margin-top 16 collapses with body margin-top 8 → 16 → p at y=16? Actually body{margin:8px}
    // and p{margin:16px 0}: parent-child collapse → effective top = max(8,16) = 16 → p text at 16.
    // p height = 1 line ≈ 18-19px → p bottom ≈ 35; p margin-bottom 16 → div top = 51.
    // ZW: check where div lands.
}

/// R4188 勘察二：flexbox-definite-sizes-003 像素 diff 带（定位偏移量）。
#[test]
#[ignore]
fn debug_r4188_ds003_pixels() {
    let case_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/css-flexbox/flexbox-definite-sizes-003.html");
    let ref_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wpt-data/css/css-flexbox/flexbox-definite-sizes-001-ref.html");
    let html = std::fs::read_to_string(&case_path).expect("read test html");
    let ref_html = std::fs::read_to_string(&ref_path).expect("read ref html");
    let cfg = crate::reftest::ReftestConfig::default();
    let fb = crate::reftest::tests::render_to_framebuffer_with_base(&html, "", &cfg, case_path.parent());
    let ref_fb = crate::reftest::tests::render_to_framebuffer_with_base(&ref_html, "", &cfg, ref_path.parent());
    let mut row_diff = vec![0u32; fb.height as usize];
    for (y, row) in row_diff.iter_mut().enumerate() {
        for x in 0..fb.width as usize {
            let i = (y * fb.width as usize + x) * 4;
            let j = (y * ref_fb.width as usize + x) * 4;
            let d = (fb.data[i] as i32 - ref_fb.data[j] as i32).abs()
                + (fb.data[i + 1] as i32 - ref_fb.data[j + 1] as i32).abs()
                + (fb.data[i + 2] as i32 - ref_fb.data[j + 2] as i32).abs();
            if d > 30 {
                *row += 1;
            }
        }
    }
    let mut bands: Vec<(usize, usize, u32)> = Vec::new();
    for (y, cnt) in row_diff.iter().enumerate() {
        if *cnt > 0 {
            match bands.last_mut() {
                Some(b) if b.1 + 1 == y => {
                    b.1 = y;
                    b.2 += *cnt;
                }
                _ => bands.push((y, y, *cnt)),
            }
        }
    }
    for (y0, y1, total) in &bands {
        println!("diff band y={y0}..={y1} pixels={total}");
    }
    if bands.is_empty() {
        println!("zero diff — 全绿");
    }
}

/// R4190 勘察：grid-aspect-ratio-037（stretch 对齐一轴 + 定长另一轴 → AR 应被忽略）。
#[test]
#[ignore]
fn debug_r4190_grid_ar_stretch() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = r#"<html><head><style>body { margin: 8px; }</style></head><body>
<div style="display: grid; grid-template: 100px / 100px;">
  <div style="aspect-ratio: 1/2; height: 100%; justify-self: stretch; background: green;"></div>
</div>
</body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet("body { margin: 8px; }");
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!("{pad}node={:?} y={} h={} w={}", b.node_id, b.y, b.height, b.width);
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4192 勘察：margin-trim 嵌套残余（block-end-self-collapsing-block-start-margin 2.25%）。
#[test]
#[ignore]
fn debug_r4192_mt_nested() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = r#"<html><head><style>body { margin: 8px; }</style></head><body>
<div style="width:100px; height:100px; background:red;">
  <div style="display:flow-root; background:red;">
    <div style="position:absolute; width:100px; height:70px; background:green;"></div>
    <div style="margin-top:70px; margin-trim:block-end;">
      <div style="margin-top:222px;"></div>
    </div>
    <div style="height:30px; background:green;"></div>
  </div>
</div>
</body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet("body { margin: 8px; }");
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!("{pad}node={:?} y={} h={} w={}", b.node_id, b.y, b.height, b.width);
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4193 勘察：contain-inline-size-regular-container（inline-size containment fit-content 宽）。
#[test]
#[ignore]
fn debug_r4193_cis_regular() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_layout_engine::LayoutEngine;
    use zero_style_system::StyleSystem;
    let html = r#"<html><head><style>body { margin: 8px; }</style></head><body>
<div style="contain:inline-size; width:fit-content; border:solid green; border-width:0 50px; background:red;">
  <div style="width:100px; height:100px;"></div>
</div>
</body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet("body { margin: 8px; }");
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn dump(b: &zero_layout_engine::types::LayoutBox, depth: usize) {
        let pad = "  ".repeat(depth);
        println!(
            "{pad}node={:?} y={} h={} w={} cw={}",
            b.node_id, b.y, b.height, b.width, b.content_width
        );
        for c in &b.children {
            dump(c, depth + 1);
        }
    }
    dump(&result.root, 1);
}

/// R4193 勘察二：computed contain 值检查。
#[test]
#[ignore]
fn debug_r4193_cis_computed() {
    use zero_css_parser::Parser as CssParser;
    use zero_dom::parse_html;
    use zero_style_system::StyleSystem;
    let html = r#"<html><body><div id="t" style="contain:inline-size; width:fit-content; border:solid green; border-width:0 50px;"></div></body></html>"#;
    let doc = parse_html(html);
    let stylesheet = CssParser::parse_stylesheet("");
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    for (id, st) in styles.iter() {
        let is_t = doc.get(*id).is_some_and(|n| match &n.kind {
            zero_dom::NodeKind::Element(e) => e.get_attribute("id").is_some_and(|v| v == "t"),
            _ => false,
        });
        if is_t {
            println!(
                "DBG contain={:?} has_size={} has_inline={} width={:?} blw={:?}",
                st.contain,
                st.contain.has_size(),
                st.contain.has_inline_size(),
                st.width,
                st.border_left_width
            );
        }
    }
}

/// s306：图源 URL 抓取全候选过采集契约（engine DOM 版委托）。三断言：picture
/// source srcset w 多候选全抓、img 自身 src 与 source 候选并取、img 自身 srcset
/// 非首候选在列。驱动案 responsive-image-select-print（首候选红/次候选绿，host
/// 密度择优选绿）——旧首 URL 单抓致绿永不进 ImageCache → 盒 200×0 零绘制。
#[test]
fn picture_page_collects_all_declared_candidates_s306() {
    use crate::reftest::resources::extract_img_srcs;

    // ① 驱动案形态（responsive-image-select-print）：source srcset w 描述符多候选
    // ——全候选过采集（s70 契约）：host 选源随 viewport 密度择优，任一候选都可能
    // 被选中，漏抓 → 选中侧固有尺寸/ratio 双查 miss → img 盒塌缩不绘制（s306 定谳）。
    let html = r#"<body><picture>
  <source width="200" srcset="./resources/red.png 1w, ./resources/green.png 200w">
  <img>
</picture></body>"#;
    let srcs = extract_img_srcs(html);
    assert!(
        srcs.contains(&"./resources/red.png".to_string()),
        "首 source 候选: {srcs:?}"
    );
    assert!(
        srcs.contains(&"./resources/green.png".to_string()),
        "次 source 候选必抓: {srcs:?}"
    );

    // ② img 自身 src + picture source 候选并取（过采集无害，键 = 原始串）。
    let html2 = r#"<picture><source srcset="a.png"><img src="b.png"></picture>"#;
    let srcs2 = extract_img_srcs(html2);
    assert!(srcs2.contains(&"b.png".to_string()), "自 src 在列: {srcs2:?}");
    assert!(srcs2.contains(&"a.png".to_string()), "source 候选并取: {srcs2:?}");

    // ③ img 自身 srcset 全候选（含非首组）。
    let html3 = r#"<body><img srcset="x.png 2x, y.png 1x"></body>"#;
    let srcs3 = extract_img_srcs(html3);
    assert!(
        srcs3.contains(&"x.png".to_string()) && srcs3.contains(&"y.png".to_string()),
        "{srcs3:?}"
    );
}

include!("iframe_comments_bridge_tests.rs");
include!("iframe_detached_query_tests.rs");
