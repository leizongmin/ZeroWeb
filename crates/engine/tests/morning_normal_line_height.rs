//! morning.work 首页 `line-height:normal` 行盒：显式 `"Segoe UI"` 栈应对齐
//! Chrome/Linux 实际使用的 Noto Sans 整数度量，generic `sans-serif` 仍走常数比。

use zero_engine::RenderPipeline;
use zero_layout_engine::LayoutBox;
use zero_render_foundation::font::FontLoader;

fn find_line_box(layout: &LayoutBox) -> Option<&LayoutBox> {
    for child in &layout.children {
        if let Some(found) = find_line_box(child) {
            return Some(found);
        }
    }
    (layout.height > 0.0 && layout.height < 100.0 && layout.width > 0.0).then_some(layout)
}

fn load_linux_morning_fonts() -> Option<FontLoader> {
    let mut loader = FontLoader::new();
    let regular = [
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/opentype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ];
    let bold = [
        "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
        "/usr/share/fonts/opentype/noto/NotoSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
    ];
    let mut loaded_noto = false;
    for path in regular {
        if let Ok(data) = std::fs::read(path)
            && loader.load_font(&data).is_ok()
            && path.contains("NotoSans-Regular")
        {
            loaded_noto = true;
        }
    }
    for path in bold {
        if let Ok(data) = std::fs::read(path) {
            let _ = loader.load_font(&data);
        }
    }
    loader.register_unavailable_family_substitutes();
    loaded_noto.then_some(loader)
}

fn render_line_height(loader: &FontLoader, family: &str, size: f32, text: &str) -> f32 {
    let html = format!(
        "<body style='margin:0'><div style='font-family:{family};font-size:{size}px;font-weight:400'>{text}</div></body>"
    );
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_font_resolver(loader.build_font_resolver());
    pipeline.set_font_metric_map(loader.build_line_metric_map());
    let result = pipeline.render_html(&html, "");
    find_line_box(&result.layout.root)
        .map(|box_node| box_node.height)
        .unwrap_or(0.0)
}

#[test]
fn morning_segoe_stack_normal_line_matches_chrome_noto_metrics() {
    let Some(loader) = load_linux_morning_fonts() else {
        eprintln!("skipping: Noto Sans is not installed");
        return;
    };
    let map = loader.build_line_metric_map();
    let segoe = map
        .get("Segoe UI")
        .or_else(|| map.get("Noto Sans"))
        .expect("Segoe UI or Noto Sans metrics");
    let expected = (segoe.ascent * 17.6).round() - (segoe.descent * 17.6).round() + (segoe.line_gap * 17.6).round();
    let height = render_line_height(
        &loader,
        "\"Segoe UI\", \"Lucida Grande\", Helvetica, Arial, sans-serif",
        17.6,
        "如何打造一款属于自己的 Visual Studio Code 颜色主题",
    );
    assert!(
        (height - expected).abs() < 0.1,
        "explicit Segoe UI normal line should use Chrome Noto metrics {expected}, got {height}"
    );
    assert!(
        (height - 24.0).abs() < 0.1,
        "morning title line-height:normal should be 24px like Chrome, got {height}"
    );

    let generic = render_line_height(&loader, "sans-serif", 17.6, "Hello");
    let constant = (17.6 * 1.164_f32).floor();
    assert!(
        (generic - constant).abs() < 0.1,
        "generic sans-serif should keep constant normal line {constant}, got {generic}"
    );
}
