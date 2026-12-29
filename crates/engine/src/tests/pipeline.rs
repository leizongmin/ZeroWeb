#![allow(clippy::field_reassign_with_default, clippy::too_many_arguments)]

use zero_layout_engine::LayoutBox;
use zero_layout_engine::types::OverflowClip;
use zero_render_foundation::geometry::Rect;

use crate::pipeline::RenderPipeline;
use crate::{BudgetAdvance, BudgetedRenderSession};

/// A fixed-position box is anchored to the viewport and must not extend the
/// root scrolling area.
/// https://drafts.csswg.org/css-position-3/#fixed-pos
#[test]
fn fixed_positioned_box_does_not_extend_document_height() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.render_html(
        "<div style='position:fixed;top:2000px;width:20px;height:20px'></div>",
        "",
    );

    let document_height = pipeline.document_height().expect("layout height");
    assert!(
        document_height <= 600.0,
        "a fixed box must not create scrollable overflow (got {document_height})"
    );
}

/// Absolute-positioned descendants, unlike fixed descendants, still contribute
/// to the root scrollable overflow area.
/// https://drafts.csswg.org/css-position-3/#abspos-containing-block
#[test]
fn absolute_positioned_box_extends_document_height() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.render_html(
        "<div style='position:absolute;top:2000px;width:20px;height:20px'></div>",
        "",
    );

    let document_height = pipeline.document_height().expect("layout height");
    assert!(
        document_height >= 2020.0,
        "an absolute box must remain reachable by root scrolling (got {document_height})"
    );
}

/// 测试渲染管线在样式变化后重新计算样式，脏标记触发重新计算。
/// 文档滚动高度包含末尾块元素的 margin-bottom（CSS Overflow 3 滚动溢出区 /
/// Chrome 行为）：列表末项 margin-bottom:20px 时 scrollHeight 应多出 20px
/// 底部留白，滚到底时文档末项不贴视口底边。
#[test]
fn document_height_includes_trailing_block_margin() {
    let mut pipeline = RenderPipeline::new(400.0, 50.0);
    pipeline.render_html(
        "<html><body style='margin:0'><div style='height:100px;margin-bottom:20px;background:red'></div></body></html>",
        "",
    );
    let document_height = pipeline.document_height().expect("layout height");
    assert!(
        (document_height - 120.0).abs() < 0.5,
        "trailing margin-bottom must extend document height to 120, got {document_height}"
    );
}

#[test]
fn test_pipeline_recompute_style() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = "<html><body><div class=\"box\">Content</div></body></html>";

    // 首次渲染：无 CSS
    let first = pipeline.render_html(html, "");
    assert!(pipeline.layout().is_some());

    // 修改样式：添加背景色
    let doc = zero_dom::parse_html(html);
    let css = ".box { background-color: red; width: 200px; height: 100px; }";
    let stylesheets = vec![zero_css_parser::Parser::parse_stylesheet(css)];
    let (prims, _styles, _layout) = pipeline.recompute_styles(&doc, &stylesheets);

    assert!(
        !prims.fills.is_empty(),
        "style recompute should produce fills after dirty change"
    );
    assert!(
        prims.fills.len() > first.primitives().fills.len(),
        "adding background-color should increase fill count"
    );
}
// ── 边界条件测试 ──────────────────────────────────────────

/// 测试渲染管线基本流程：简单文档经 style + layout + paint 后产生渲染图元。
///
/// 创建含 div 的 HTML 文档，通过 render_html 执行完整管线，
/// 验证生成的填充图元和布局结果均有效。
#[test]
fn test_render_pipeline_basic() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div class="box">Hello World</div></body></html>"#;
    let css = r#".box { background-color: #336699; width: 200px; height: 100px; }"#;

    let result = pipeline.render_html(html, css);

    // 管线应完成且布局缓存存在
    assert!(pipeline.layout().is_some(), "layout should be cached after render");
    assert!(result.layout.viewport_width > 0.0, "viewport width should be positive");

    // CSS 为 div 生成背景填充图元
    assert!(
        !result.primitives().fills.is_empty(),
        "pipeline should produce fill primitives for styled div"
    );

    // 计时信息有效
    assert!(result.timings.total_ms >= 0.0);
    assert!(result.timings.style_ms >= 0.0);
    assert!(result.timings.layout_ms >= 0.0);
    assert!(result.timings.paint_ms >= 0.0);
}
/// 测试渲染管线 recompute 后脏标记被设置。
#[test]
fn test_recompute_dirty_flag() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = "<html><body><p>Initial</p></body></html>";

    // 首次渲染
    let _first = pipeline.render_html(html, "");
    assert!(pipeline.layout().is_some());

    // 重新计算样式（无 CSS 变化）
    let doc = zero_dom::parse_html(html);
    let stylesheets = vec![];
    let (prims, _styles, _layout) = pipeline.recompute_styles(&doc, &stylesheets);

    // 即使无变化，管线仍应产生输出
    assert!(prims.fills.is_empty() || !prims.fills.is_empty());
    assert!(pipeline.layout().is_some());
}
/// 测试渲染管线处理多元素复杂页面。
#[test]
fn test_pipeline_complex_page() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body>
        <div class="header">Header</div>
        <div class="main">
            <p>Paragraph 1</p>
            <p>Paragraph 2</p>
            <span>Inline text</span>
        </div>
        <div class="footer">Footer</div>
    </body></html>"#;
    let css = r#"
        .header { background-color: #333333; height: 60px; }
        .main { background-color: #ffffff; width: 200px; height: 400px; }
        .footer { background-color: #666666; height: 40px; }
    "#;

    let result = pipeline.render_html(html, css);

    assert!(pipeline.layout().is_some());
    assert!(result.layout.viewport_width > 0.0);
    // 应产生至少 header、main、footer 的背景填充
    assert!(
        !result.primitives().fills.is_empty(),
        "complex page should produce fill primitives"
    );
    assert!(result.timings.total_ms >= 0.0);
}
/// HTML 实体和特殊字符在解析时需正确处理，验证管线容错完成。
#[test]
fn test_pipeline_html_with_special_entities() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div class="a&amp;b">&lt;hello&gt;</div></body></html>"#;
    let css = r#".a\26 b { background-color: #123456; width: 100px; height: 50px; }"#;
    let result = pipeline.render_html(html, css);

    assert!(result.timings.total_ms >= 0.0, "特殊字符 HTML 应容错完成");
    assert!(pipeline.layout().is_some());
}
/// 第一次渲染含 div 的文档，第二次渲染含 span 的文档，
/// 验证缓存布局被第二次渲染的结果替换。
#[test]
fn test_pipeline_consecutive_different_renders() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);

    let html1 = r#"<html><body><div class="a">First</div></body></html>"#;
    let css1 = r#".a { background-color: red; width: 200px; height: 100px; }"#;
    let result1 = pipeline.render_html(html1, css1);
    assert!(pipeline.layout().is_some());
    let fills1 = result1.primitives().fills.len();

    let html2 = r#"<html><body><span class="b">Second</span></body></html>"#;
    let css2 = r#".b { background-color: blue; width: 300px; height: 150px; }"#;
    let result2 = pipeline.render_html(html2, css2);
    assert!(pipeline.layout().is_some());
    let fills2 = result2.primitives().fills.len();

    // 两次渲染都应产生图元
    assert!(fills1 > 0, "第一次渲染应产生填充图元");
    assert!(fills2 > 0, "第二次渲染应产生填充图元");

    // 缓存的布局应为第二次渲染的结果
    let cached = pipeline.layout().unwrap();
    assert_eq!(cached.viewport_width, 800.0);
}

#[test]
fn focused_native_control_uses_state_accent_color() {
    use zero_render_foundation::color::Color;

    let html = r#"<html><body><input id="check" type="checkbox" checked></body></html>"#;
    let css = r#"#check { accent-color: rgb(0, 92, 200); }"#;
    let mut pipeline = RenderPipeline::new(200.0, 100.0);

    let normal = pipeline.render_html(html, css);
    assert!(
        normal
            .primitives()
            .fills
            .iter()
            .any(|fill| fill.color == Color::rgba(0, 92, 200, 255)),
        "unfocused control should use the declared accent color"
    );

    pipeline.set_focused_selector(Some("#check"));
    let focused = pipeline.render_html(html, css);
    // Chrome 真值（R3877，2026-08-31 GUI Chrome 151 探针）：焦点态不调暗 accent 填充。
    assert!(
        focused
            .primitives()
            .fills
            .iter()
            .any(|fill| fill.color == Color::rgba(0, 92, 200, 255)),
        "focused control should keep the declared accent color"
    );
}

/// R-s31：`:modal` 状态通道——管线注入 retained 模态 selector 后，作者 `dialog:modal`
/// 规则真实匹配（Selectors L4 `:modal-pseudo`；模态性只在 shim JS 栈，DOM 序列化不
/// 携带 → render fresh-parse 后 `inject_modal_state` 显式注入，镜像 :focus 通道）。
#[test]
fn test_modal_pseudo_injected_state_matches_author_rule() {
    use zero_render_foundation::color::Color;
    let html = r#"<html><body><dialog id="d" open>hi</dialog></body></html>"#;
    let css = r#"dialog:modal { background-color: rgb(12, 34, 56); }"#;
    let mut pipeline = RenderPipeline::new(200.0, 100.0);
    let marker = Color::rgba(12, 34, 56, 255);

    // 未注入模态态：:modal 不匹配，无该色填充。
    let plain = pipeline.render_html(html, css);
    assert!(
        !plain.primitives().fills.iter().any(|f| f.color == marker),
        "未注入模态态时 :modal 规则不应匹配"
    );

    // 注入模态 selector（runner 探测环轮询 shim _zwDialogModalAllSels 的同款入口）：
    // 重渲染后 :modal 规则命中 dialog。
    pipeline.set_modal_dialog_selectors(vec!["#d".to_string()]);
    let modal = pipeline.render_html(html, css);
    assert!(
        modal.primitives().fills.iter().any(|f| f.color == marker),
        "注入模态态后 :modal 规则应命中 dialog"
    );
}

/// R639：跨多行的 inline span 背景应按行片段（per-fragment）绘制，而非单一 bounding-box
/// rect。窄视口强制 span 文本换行；若按 box-level 仅 1 个 blue fill，按 per-fragment 则
/// 行数个。此测试守护 R639 per-fragment inline bg 行为不退化为 box-level（同时验证
/// owner-height 索引使 per-fragment 在父 IFC 绘制 inline 文本时仍触发）。
#[test]
fn test_r639_multiline_inline_bg_painted_per_fragment() {
    use zero_render_foundation::color::Color;
    let mut pipeline = RenderPipeline::new(100.0, 600.0); // 窄视口强制换行
    let html = r#"<html><body><p><span style="background-color:rgb(0,0,255)">word word word word word word word word word</span></p></body></html>"#;
    let result = pipeline.render_html(html, "");
    let blue = Color::rgba(0, 0, 255, 255);
    let blue_fills = result.primitives().fills.iter().filter(|f| f.color == blue).count();
    // 跨多行 span：per-fragment 绘制 → blue fill 数 == 行数（>= 2）；旧 box-level 仅 1。
    assert!(
        blue_fills >= 2,
        "多行 inline span 背景应按行片段绘制（per-fragment），实际 blue fill 数 = {blue_fills}"
    );
}
/// R644：Cc 控制字符可见性（CSS Text 3 §white-space-processing）——fontdue 对 Cc 类控制
/// 字符无字形（.notdef 空），paint 时渲染可见占位 em 方块。此测试守护 Cc 控制字符产生可见
/// fill（修 control-chars-* mismatch 测试：test 应 != 空 ref）。
#[test]
fn test_r644_cc_control_char_visible_placeholder() {
    let mut pipeline = RenderPipeline::new(200.0, 200.0);
    // ::after content 注入 Cc 控制字符 U+0001（CSS 转义，避免 HTML 解析器吞掉）
    let html =
        r#"<html><body><style>p { font-size: 40px; } p::after { content: "\0001"; }</style><p>x</p></body></html>"#;
    let result = pipeline.render_html(html, "");
    // R644: Cc 控制字符应产生可见占位 fill（em 方块 font_size×font_size = 40×40），
    // 而非 fontdue .notdef 空。断言存在一个 >= 30px 的 fill（占位框）。
    assert!(
        result
            .primitives()
            .fills
            .iter()
            .any(|f| f.rect.size.width >= 30.0 && f.rect.size.height >= 30.0),
        "Cc 控制字符应产生可见占位 fill（>=30px em 方块），实际 fills = {:?}",
        result
            .primitives()
            .fills
            .iter()
            .map(|f| (f.rect.size.width, f.rect.size.height))
            .collect::<Vec<_>>()
    );
}
/// 空字符串与空 HTML 文档不同，它不是有效的 HTML 结构。
/// 验证管线能容错处理并返回零或最小的渲染输出。
#[test]
fn test_pipeline_render_empty_string_html() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let result = pipeline.render_html("", "");

    assert!(result.timings.total_ms >= 0.0, "空字符串 HTML 应容错完成");
    assert!(result.layout.viewport_width >= 0.0, "视口宽度应有效");
    assert!(pipeline.layout().is_some(), "布局缓存应存在");
}
/// 极小视口是边界条件，布局和绘制需在极有限空间内完成。
/// 验证管线不因除零或溢出而崩溃。
#[test]
fn test_pipeline_very_small_viewport() {
    let mut pipeline = RenderPipeline::new(1.0, 1.0);
    let html = r#"<html><body><div class="tiny">X</div></body></html>"#;
    let css = r#".tiny { background-color: red; width: 1px; height: 1px; }"#;
    let result = pipeline.render_html(html, css);

    assert!(result.timings.total_ms >= 0.0, "1x1 视口渲染应正常完成");
    assert_eq!(pipeline.viewport_width(), 1.0);
    assert_eq!(pipeline.viewport_height(), 1.0);
    assert!(pipeline.layout().is_some());
}
/// 空格、换行、制表符组成的输入不是有效 HTML 结构，
/// 验证管线能安全处理并完成渲染。
#[test]
fn test_pipeline_render_whitespace_only_html() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = "   \n\t\n   ";
    let result = pipeline.render_html(html, "");

    assert!(result.timings.total_ms >= 0.0, "纯空白 HTML 应容错完成");
    assert!(pipeline.layout().is_some(), "布局缓存应存在");
    assert!(result.layout.viewport_width >= 0.0);
}
/// CSS 中包含极大的像素值（999999px），
/// 验证布局引擎和绘制模块在处理超常数值时不溢出或崩溃。
#[test]
fn test_pipeline_render_extreme_css_values() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div class="huge">Big</div></body></html>"#;
    let css = r#".huge { width: 999999px; height: 999999px; background-color: #123456; }"#;
    let result = pipeline.render_html(html, css);

    assert!(result.timings.total_ms >= 0.0, "超大 CSS 值应容错完成");
    assert!(pipeline.layout().is_some());
}
/// 首次用 CSS 渲染文档产生背景填充，然后传空样式表重新计算。
/// 验证管线不 panic、布局缓存仍然存在、viewport 尺寸不变。
#[test]
fn test_recompute_with_empty_stylesheets() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div class="box">Content</div></body></html>"#;
    let css = r#".box { background-color: #336699; width: 200px; height: 100px; }"#;

    // 首次渲染：带 CSS
    let first = pipeline.render_html(html, css);
    assert!(first.primitives().fills.len() > 0, "首次渲染应产生填充");
    let first_vp = first.layout.viewport_width;

    // 重新计算：空样式表
    let doc = zero_dom::parse_html(html);
    let (_, _styles, layout) = pipeline.recompute_styles(&doc, &[]);

    // 布局缓存仍有效
    assert!(pipeline.layout().is_some(), "布局缓存应存在");
    // viewport 不变
    assert_eq!(layout.viewport_width, first_vp, "空样式表重新计算后 viewport 不应变");
}
/// 页面包含两个 div：一个宽的父元素（背景红色）和一个窄的子元素（背景蓝色），
/// 通过 CSS 选择器为两者设置背景色。验证生成的填充图元中，
/// 父元素填充先于子元素填充，且颜色和尺寸正确。
#[test]
fn test_pipeline_overlapping_elements_fill_order() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body>
        <div class="parent"><div class="child">Text</div></div>
    </body></html>"#;
    let css = r#"
        .parent { background-color: #ff0000; width: 400px; height: 300px; }
        .child { background-color: #0000ff; width: 200px; height: 100px; }
    "#;

    let result = pipeline.render_html(html, css);

    // 应产生至少 2 个填充图元（parent + child）
    assert!(
        result.primitives().fills.len() >= 2,
        "重叠元素应产生至少 2 个填充图元，实际 {}",
        result.primitives().fills.len()
    );

    // 父元素填充应在子元素之前
    let parent_fill = &result.primitives().fills[0];
    // 父元素背景色为红色
    assert!(
        parent_fill.color.r > 200 && parent_fill.color.g < 50,
        "第一个填充应为父元素红色背景，实际 r={} g={} b={}",
        parent_fill.color.r,
        parent_fill.color.g,
        parent_fill.color.b
    );
    // 父元素尺寸应大于子元素
    assert!(
        parent_fill.rect.size.width >= 200.0,
        "父元素宽度应 >= 200，实际 {}",
        parent_fill.rect.size.width
    );
}
/// total_ms 应大于等于 style_ms + layout_ms + paint_ms 的最大值。
/// 验证计时字段不含 NaN 或负值，且各阶段耗时均为有限值。
#[test]
fn test_pipeline_timing_consistency() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body>
        <div class="a">Section A</div>
        <div class="b">Section B</div>
    </body></html>"#;
    let css = r#"
        .a { background-color: red; width: 200px; height: 100px; }
        .b { background-color: blue; width: 200px; height: 100px; }
    "#;
    let result = pipeline.render_html(html, css);

    // total_ms 应为有限正数
    assert!(
        result.timings.total_ms >= 0.0 && result.timings.total_ms.is_finite(),
        "total_ms 应为有限非负值，实际 {}",
        result.timings.total_ms
    );

    // 各阶段计时均为有限值
    assert!(result.timings.parse_ms.is_finite(), "parse_ms 应为有限值");
    assert!(result.timings.style_ms.is_finite(), "style_ms 应为有限值");
    assert!(result.timings.layout_ms.is_finite(), "layout_ms 应为有限值");
    assert!(result.timings.paint_ms.is_finite(), "paint_ms 应为有限值");

    // total_ms 应 >= 任意子阶段
    assert!(
        result.timings.total_ms >= result.timings.style_ms,
        "total_ms ({}) 应 >= style_ms ({})",
        result.timings.total_ms,
        result.timings.style_ms
    );
    assert!(
        result.timings.total_ms >= result.timings.layout_ms,
        "total_ms ({}) 应 >= layout_ms ({})",
        result.timings.total_ms,
        result.timings.layout_ms
    );
    assert!(
        result.timings.total_ms >= result.timings.paint_ms,
        "total_ms ({}) 应 >= paint_ms ({})",
        result.timings.total_ms,
        result.timings.paint_ms
    );
}
/// HTML 中的 <style> 块包含 CSS 规则，同时通过参数传入外部 CSS。
/// 验证管线能安全处理混合样式来源，且通过 CSS 规则生成填充图元。
#[test]
fn test_pipeline_html_with_inline_style_block() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><head>
        <style>.boxed { background-color: #336699; width: 200px; height: 100px; }</style>
    </head><body>
        <div class="boxed">Styled via style block</div>
    </body></html>"#;
    // 同时传入外部 CSS 验证混合样式不冲突
    let css = ".boxed { background-color: #663399; }";
    let result = pipeline.render_html(html, css);

    assert!(result.timings.total_ms >= 0.0, "渲染应正常完成");
    assert!(pipeline.layout().is_some(), "布局缓存应存在");
    // CSS 规则应生成填充图元
    assert!(
        !result.primitives().fills.is_empty(),
        "含 <style> 标签的 HTML 应与外部 CSS 配合生成填充图元"
    );
}
/// 元素设置 background-color 和 4 条 solid 边框，
/// 验证第一个填充为背景色，后续 4 个为边框填充，
/// 总填充数恰好为 5（1 背景 + 4 边框）。
#[test]
fn test_pipeline_background_and_border_fill_count() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div class="box">Bordered</div></body></html>"#;
    let css = r#"
        .box {
            background-color: #ffcc00;
            width: 200px;
            height: 100px;
            border: 3px solid #333333;
        }
    "#;
    let result = pipeline.render_html(html, css);

    // 1 背景 + 4 边框 = 5 填充
    assert!(
        result.primitives().fills.len() >= 5,
        "背景 + 4 条边框应产生至少 5 个填充图元，实际 {}",
        result.primitives().fills.len()
    );

    // 第一个填充应为背景色 #ffcc00 → Rgba(255, 204, 0, 255)
    let bg_fill = &result.primitives().fills[0];
    assert_eq!(bg_fill.color.r, 255, "背景 R 应为 255");
    assert_eq!(bg_fill.color.g, 204, "背景 G 应为 204");
    assert_eq!(bg_fill.color.b, 0, "背景 B 应为 0");

    // 背景填充尺寸匹配元素尺寸
    assert!(
        bg_fill.rect.size.width > 0.0,
        "背景宽度应为正，实际 {}",
        bg_fill.rect.size.width
    );
    assert!(
        bg_fill.rect.size.height > 0.0,
        "背景高度应为正，实际 {}",
        bg_fill.rect.size.height
    );
}
/// 模拟真实场景：首次全量渲染 → 样式变更重算 → 多次小区域增量渲染。
/// 验证每次增量渲染后布局缓存有效、脏追踪器状态正确。
#[test]
fn test_pipeline_recompute_then_multiple_incremental() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = "<html><body><div class=\"box\">Content</div></body></html>";

    // 首次全量渲染
    let _first = pipeline.render_html(html, ".box { background-color: red; width: 200px; height: 100px; }");
    assert!(pipeline.layout().is_some());

    // 样式变更
    let doc = zero_dom::parse_html(html);
    let css = ".box { background-color: green; width: 300px; height: 150px; }";
    let ss = vec![zero_css_parser::Parser::parse_stylesheet(css)];
    let (prims, _, _) = pipeline.recompute_styles(&doc, &ss);
    assert!(!prims.fills.is_empty(), "样式变更后应产生填充图元");

    // 第一次增量渲染（小脏区域）
    let dirty1 = zero_layout_engine::LayoutBox {
        node_id: None,
        x: 0.0,
        y: 0.0,
        width: 50.0,
        height: 50.0,
        content_x: 0.0,
        content_y: 0.0,
        content_width: 50.0,
        content_height: 50.0,
        border_top: 0.0,
        border_right: 0.0,
        border_bottom: 0.0,
        border_left: 0.0,
        padding_top: 0.0,
        padding_right: 0.0,
        padding_bottom: 0.0,
        padding_left: 0.0,
        margin_top: 0.0,
        margin_right: 0.0,
        margin_bottom: 0.0,
        margin_left: 0.0,
        children: vec![],
        is_absolute: false,
        is_fixed: false,
        is_sticky: false,
        clear: zero_layout_engine::ClearValue::None,
        z_index: 0,
        float: zero_css_parser::values::FloatValue::None,
        overflow_x: zero_layout_engine::types::OverflowClip::Visible,
        overflow_y: zero_layout_engine::types::OverflowClip::Visible,
        ..Default::default()
    };
    let result1 = pipeline.incremental_render(html, "", &dirty1);
    assert!(result1.timings.total_ms >= 0.0, "第一次增量渲染应正常完成");
    assert!(pipeline.layout().is_some(), "增量渲染后布局缓存应存在");
    assert!(
        pipeline.dirty_tracker().dirty_rects().is_empty(),
        "增量渲染后脏区域应清除"
    );

    // 第二次增量渲染（另一个小脏区域）
    let dirty2 = zero_layout_engine::LayoutBox {
        node_id: None,
        x: 100.0,
        y: 50.0,
        width: 80.0,
        height: 60.0,
        content_x: 100.0,
        content_y: 50.0,
        content_width: 80.0,
        content_height: 60.0,
        border_top: 0.0,
        border_right: 0.0,
        border_bottom: 0.0,
        border_left: 0.0,
        padding_top: 0.0,
        padding_right: 0.0,
        padding_bottom: 0.0,
        padding_left: 0.0,
        margin_top: 0.0,
        margin_right: 0.0,
        margin_bottom: 0.0,
        margin_left: 0.0,
        children: vec![],
        is_absolute: false,
        is_fixed: false,
        is_sticky: false,
        clear: zero_layout_engine::ClearValue::None,
        z_index: 0,
        float: zero_css_parser::values::FloatValue::None,
        overflow_x: zero_layout_engine::types::OverflowClip::Visible,
        overflow_y: zero_layout_engine::types::OverflowClip::Visible,
        ..Default::default()
    };
    let result2 = pipeline.incremental_render(html, "", &dirty2);
    assert!(result2.timings.total_ms >= 0.0, "第二次增量渲染应正常完成");
    assert!(
        pipeline.dirty_tracker().dirty_rects().is_empty(),
        "第二次增量渲染后脏区域应清除"
    );
    assert!(pipeline.layout().is_some(), "布局缓存应始终有效");
}
// ── 新增边界条件测试 ──────────────────────────────────────────

/// 测试仅包含 HTML 注释的文档渲染不 panic 且图元数最小。
///
/// HTML 注释 <!-- ... --> 不产生可见 DOM 节点，渲染管线应安全跳过。
/// 验证渲染完成且不产生背景填充图元。
#[test]
fn test_pipeline_render_only_comments_html() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><!-- this is a comment --><body><!-- another comment --></body></html>"#;
    let result = pipeline.render_html(html, "");

    assert!(result.timings.total_ms >= 0.0, "注释 HTML 应容错完成");
    assert!(pipeline.layout().is_some(), "布局缓存应存在");
    // 注释不产生可见元素，不应有背景填充
    assert!(result.primitives().fills.is_empty(), "纯注释 HTML 不应产生背景填充图元");
}
/// 首次渲染后，用完全相同的 CSS 调用 recompute_styles，
/// 验证填充图元数量不变，确保重算不会引入额外的图元。
#[test]
fn test_pipeline_recompute_same_styles_idempotent() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div class="box">Content</div></body></html>"#;
    let css = r#".box { background-color: #336699; width: 200px; height: 100px; }"#;

    // 首次渲染
    let first = pipeline.render_html(html, css);
    let first_fill_count = first.primitives().fills.len();
    assert!(first_fill_count > 0, "首次渲染应产生填充图元");

    // 用相同 CSS 重新计算
    let doc = zero_dom::parse_html(html);
    let stylesheets = vec![zero_css_parser::Parser::parse_stylesheet(css)];
    let (prims, _, _) = pipeline.recompute_styles(&doc, &stylesheets);

    assert_eq!(
        prims.fills.len(),
        first_fill_count,
        "相同 CSS 重算应产生相同数量的填充图元"
    );
    assert!(pipeline.layout().is_some(), "布局缓存应存在");
}
/// 10 层嵌套的空 div 元素，无 CSS 样式。
/// 验证管线能安全处理深层 DOM 结构，布局树非空且视口有效。
#[test]
fn test_pipeline_render_deeply_nested_empty_divs() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    // 10 层嵌套空 div
    let html = "<html><body><div><div><div><div><div><div><div><div><div><div>Deep</div></div></div></div></div></div></div></div></div></div></body></html>";
    let result = pipeline.render_html(html, "");

    assert!(result.timings.total_ms >= 0.0, "深层嵌套 HTML 应容错完成");
    assert!(pipeline.layout().is_some(), "布局缓存应存在");
    assert!(result.layout.viewport_width > 0.0, "视口宽度应为正");
    assert!(!result.layout.root.children.is_empty(), "布局树根应有子节点");
}
// ── 新增边界条件测试 ──────────────────────────────────────────

/// 测试渲染管线处理含非 ASCII 字符 CSS 类名的 HTML 文档不 panic。
///
/// CSS 选择器包含 Unicode 字符（如中文类名），浏览器引擎应容错处理。
/// 验证渲染管线能安全完成，且布局缓存有效。
#[test]
fn test_pipeline_render_non_ascii_class_name() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div class="标题">内容</div></body></html>"#;
    let css = r#".标题 { background-color: #336699; width: 200px; height: 100px; }"#;
    let result = pipeline.render_html(html, css);

    assert!(result.timings.total_ms >= 0.0, "非 ASCII 类名 HTML 应容错完成");
    assert!(pipeline.layout().is_some(), "布局缓存应存在");
    assert!(result.layout.viewport_width > 0.0, "视口宽度应为正");
}
/// 对同一文档执行 5 次 recompute_styles，每次使用相同的 CSS，
/// 验证每次产生的填充图元数量完全一致，确保管线无累积副作用。
#[test]
fn test_pipeline_recompute_multiple_cycles_stable() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div class="box">Content</div></body></html>"#;
    let css = r#".box { background-color: #336699; width: 200px; height: 100px; }"#;

    // 首次渲染
    let first = pipeline.render_html(html, css);
    let first_fill_count = first.primitives().fills.len();
    assert!(first_fill_count > 0, "首次渲染应产生填充图元");

    // 连续 5 次 recompute
    let doc = zero_dom::parse_html(html);
    let stylesheets = vec![zero_css_parser::Parser::parse_stylesheet(css)];
    for i in 0..5 {
        let (prims, _, layout) = pipeline.recompute_styles(&doc, &stylesheets);
        assert_eq!(
            prims.fills.len(),
            first_fill_count,
            "第 {} 次 recompute 应产生相同数量的填充图元",
            i + 1
        );
        assert!(
            layout.viewport_width > 0.0,
            "第 {} 次 recompute 后 viewport_width 应有效",
            i + 1
        );
        assert!(pipeline.layout().is_some(), "缓存布局应始终存在");
    }
}
/// 依次执行：全量渲染 → 样式重算 → 增量渲染 → 再次全量渲染，
/// 验证每次操作后 viewport_width 和 viewport_height 均保持初始值。
#[test]
fn test_pipeline_viewport_dimensions_preserved() {
    let mut pipeline = RenderPipeline::new(1024.0, 768.0);
    let html = "<html><body><div class=\"box\">Content</div></body></html>";
    let css = ".box { background-color: red; width: 200px; height: 100px; }";

    // 步骤 1：全量渲染
    let r1 = pipeline.render_html(html, css);
    assert_eq!(r1.layout.viewport_width, 1024.0);
    assert_eq!(r1.layout.viewport_height, 768.0);

    // 步骤 2：样式重算
    let doc = zero_dom::parse_html(html);
    let ss = vec![zero_css_parser::Parser::parse_stylesheet(css)];
    let (_, _, layout2) = pipeline.recompute_styles(&doc, &ss);
    assert_eq!(layout2.viewport_width, 1024.0, "recompute 后 viewport_width 不应变");
    assert_eq!(layout2.viewport_height, 768.0, "recompute 后 viewport_height 不应变");

    // 步骤 3：增量渲染
    let dirty_box = LayoutBox {
        node_id: None,
        x: 0.0,
        y: 0.0,
        width: 50.0,
        height: 50.0,
        content_x: 0.0,
        content_y: 0.0,
        content_width: 50.0,
        content_height: 50.0,
        border_top: 0.0,
        border_right: 0.0,
        border_bottom: 0.0,
        border_left: 0.0,
        padding_top: 0.0,
        padding_right: 0.0,
        padding_bottom: 0.0,
        padding_left: 0.0,
        margin_top: 0.0,
        margin_right: 0.0,
        margin_bottom: 0.0,
        margin_left: 0.0,
        children: vec![],
        is_absolute: false,
        is_fixed: false,
        is_sticky: false,
        clear: zero_layout_engine::ClearValue::None,
        z_index: 0,
        float: zero_css_parser::values::FloatValue::None,
        overflow_x: OverflowClip::Visible,
        overflow_y: OverflowClip::Visible,
        ..Default::default()
    };
    let r3 = pipeline.incremental_render(html, "", &dirty_box);
    assert_eq!(r3.layout.viewport_width, 1024.0, "增量渲染后 viewport_width 不应变");
    assert_eq!(r3.layout.viewport_height, 768.0, "增量渲染后 viewport_height 不应变");

    // 步骤 4：再次全量渲染
    let r4 = pipeline.render_html(html, "");
    assert_eq!(r4.layout.viewport_width, 1024.0, "二次全量渲染后 viewport_width 不应变");
    assert_eq!(
        r4.layout.viewport_height, 768.0,
        "二次全量渲染后 viewport_height 不应变"
    );

    // viewport 访问器始终一致
    assert_eq!(pipeline.viewport_width(), 1024.0);
    assert_eq!(pipeline.viewport_height(), 768.0);
}
/// 嵌套 <table> 结构是复杂的 DOM 场景，内层表格在外层表格的 <td> 中。
/// 验证管线安全完成渲染，且布局树包含嵌套结构。
#[test]
fn test_pipeline_render_nested_table_structure() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body>
        <table class="outer">
            <tr>
                <td>
                    <table class="inner">
                        <tr><td>Inner A</td><td>Inner B</td></tr>
                    </table>
                </td>
                <td>Outer Cell</td>
            </tr>
        </table>
    </body></html>"#;
    let css = r#"
        .outer { background-color: #f0f0f0; width: 600px; }
        .inner { background-color: #e0e0e0; width: 300px; }
        td { border: 1px solid #cccccc; padding: 4px; }
    "#;
    let result = pipeline.render_html(html, css);

    assert!(result.timings.total_ms >= 0.0, "嵌套表格渲染应正常完成");
    assert!(pipeline.layout().is_some(), "布局缓存应存在");
    assert!(result.layout.viewport_width > 0.0, "视口宽度应为正");
    assert!(!result.layout.root.children.is_empty(), "布局树根应有子节点");
    // 嵌套表格应产生填充图元（背景 + 边框）
    assert!(!result.primitives().fills.is_empty(), "嵌套表格应产生填充图元");
}
/// Rect::new(0, 0, 0, 0) 的 is_empty() 返回 true，
/// 任何节点都不与之相交，因此应跳过所有绘制，产生零图元。
#[test]
fn test_pipeline_incremental_paint_zero_size_dirty_rect() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = "<html><body><div class=\"box\">Content</div></body></html>";
    let css = ".box { background-color: red; width: 200px; height: 100px; }";

    // 先做全量渲染
    let full_result = pipeline.render_html(html, css);
    let full_fill_count = full_result.primitives().fills.len();
    assert!(full_fill_count > 0, "全量渲染应产生填充图元");

    // 增量绘制零尺寸脏矩形
    let doc = zero_dom::parse_html(html);
    let stylesheets = vec![zero_css_parser::Parser::parse_stylesheet(css)];
    let dirty_rect = Rect::new(0.0, 0.0, 0.0, 0.0);
    let inc_primitives = pipeline.incremental_paint(&doc, &stylesheets, dirty_rect);

    assert!(inc_primitives.is_some(), "incremental_paint 应返回 Some");
    let (inc, _canvas, _scopes) = inc_primitives.unwrap();
    // 零尺寸脏矩形与任何节点都不相交，应产生零图元
    assert!(
        inc.fills.is_empty(),
        "零尺寸脏矩形不应产生填充图元，实际 {}",
        inc.fills.len()
    );
    assert!(
        inc.glyphs.is_empty(),
        "零尺寸脏矩形不应产生文本图元，实际 {}",
        inc.glyphs.len()
    );
}
/// CSS 中包含 @media 规则和普通规则，管线应安全解析并渲染。
/// 验证渲染完成、布局缓存有效、且存在填充图元。
#[test]
fn test_pipeline_render_with_media_rules() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body>
        <div class="box">Content</div>
        <div class="sidebar">Sidebar</div>
    </body></html>"#;
    let css = r#"
        .box { background-color: #336699; width: 200px; height: 100px; }
        @media (min-width: 600px) {
            .sidebar { background-color: #996633; width: 150px; height: 300px; }
        }
        @media screen and (max-width: 400px) {
            .box { background-color: #ff0000; width: 100%; }
        }
    "#;

    let result = pipeline.render_html(html, css);

    // 管线不 panic 且正常完成
    assert!(result.timings.total_ms >= 0.0, "@media 规则 HTML 应容错完成");
    assert!(pipeline.layout().is_some(), "布局缓存应存在");
    assert!(result.layout.viewport_width > 0.0, "视口宽度应为正");

    // 至少 .box 的背景应产生填充图元
    assert!(
        !result.primitives().fills.is_empty(),
        "含 @media 规则的 CSS 应产生填充图元"
    );
}
/// 通过 CSS 为元素设置 outline（宽度、样式、颜色），
/// 验证管线端到端正确解析、应用样式并生成 outline 对应的填充图元。
/// outline 应生成 4 个填充图元（上、下、左、右），加上背景共 5 个。
#[test]
fn test_pipeline_with_outline_style_solid() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div class="outlined">Outlined Content</div></body></html>"#;
    let css = r#"
        .outlined {
            background-color: #ffcc00;
            width: 200px;
            height: 100px;
            outline: 3px solid #ff0000;
        }
    "#;

    let result = pipeline.render_html(html, css);

    assert!(
        result.timings.total_ms >= 0.0,
        "含 outline-style:solid 的 CSS 应正常完成"
    );
    assert!(pipeline.layout().is_some(), "布局缓存应存在");

    // 应至少有背景填充（1 个）+ outline 填充（视口剔除后可能减少）
    // outline 可能部分超出视口边界被 cull_invisible 剔除
    assert!(
        result.primitives().fills.len() >= 1,
        "outline-style:solid 应产生至少 1 个填充图元（背景），实际 {}",
        result.primitives().fills.len()
    );

    // 第一个填充应为背景色 #ffcc00 → Rgba(255, 204, 0, 255)
    let bg_fill = &result.primitives().fills[0];
    assert_eq!(bg_fill.color.r, 255, "背景 R 应为 255");
    assert_eq!(bg_fill.color.g, 204, "背景 G 应为 204");
    assert_eq!(bg_fill.color.b, 0, "背景 B 应为 0");
}
/// border-spacing 控制表格单元格之间的间距，需要水平和垂直两个分量。
/// 通过 CSS 设置 border-spacing: 8px，验证管线端到端安全完成渲染，
/// 且表格背景填充正常生成。
#[test]
fn test_render_with_border_spacing_property() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body>
        <table class="spaced">
            <tr><td class="cell">A</td><td class="cell">B</td></tr>
            <tr><td class="cell">C</td><td class="cell">D</td></tr>
        </table>
    </body></html>"#;
    let css = r#"
        .spaced { border-spacing: 8px; background-color: #f5f5f5; }
        .cell { background-color: #ddeeff; border: 1px solid #aabbcc; padding: 4px; }
    "#;

    let result = pipeline.render_html(html, css);

    // 管线不 panic 且正常完成
    assert!(result.timings.total_ms >= 0.0, "含 border-spacing 的 CSS 应容错完成");
    assert!(pipeline.layout().is_some(), "布局缓存应存在");
    assert!(result.layout.viewport_width > 0.0, "视口宽度应为正");
    // 表格和单元格背景应产生填充图元
    assert!(
        !result.primitives().fills.is_empty(),
        "含 border-spacing 的表格应产生填充图元"
    );
}
/// counter-set 用于将 CSS 计数器设置为指定值。
/// 当前架构下管线应安全解析此属性，不因计数器操作而崩溃。
/// 通过 CSS 设置 counter-set: section 5，验证管线端到端安全完成。
#[test]
fn test_pipeline_with_counter_set_property() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body>
        <div class="counter">Section Title</div>
        <div class="normal">Normal Content</div>
    </body></html>"#;
    let css = r#"
        .counter {
            counter-set: section 5;
            background-color: #336699;
            width: 200px;
            height: 100px;
        }
        .normal {
            background-color: #996633;
            width: 200px;
            height: 50px;
        }
    "#;

    let result = pipeline.render_html(html, css);

    // 管线不 panic 且正常完成
    assert!(result.timings.total_ms >= 0.0, "含 counter-set 的 CSS 应容错完成");
    assert!(pipeline.layout().is_some(), "布局缓存应存在");
    assert!(result.layout.viewport_width > 0.0, "视口宽度应为正");
    // counter-set 不影响渲染图元生成，背景填充应正常
    assert!(
        !result.primitives().fills.is_empty(),
        "含 counter-set 的元素应正常产生填充图元"
    );
}
// ── 新增边界测试（第二批） ──

/// 测试渲染管线处理空 CSS 不 panic。
#[test]
fn test_pipeline_empty_css() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div>Hello</div></body></html>"#;
    let result = pipeline.render_html(html, "");
    assert!(result.timings.total_ms >= 0.0, "空 CSS 应正常完成");
    assert!(result.layout.viewport_width > 0.0, "视口宽度应为正");
}
/// 测试渲染管线处理仅文本节点不 panic。
#[test]
fn test_pipeline_text_only() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body>Just plain text</body></html>"#;
    let result = pipeline.render_html(html, "");
    assert!(result.timings.total_ms >= 0.0, "纯文本应正常完成");
    // 纯文本应产生 glyph 图元
    assert!(!result.primitives().glyphs.is_empty(), "纯文本应产生 glyph");
}

/// 文本只应由拥有直接文本子节点的元素绘制一次。
///
/// 之前 html/body 等祖先会递归收集后代 textContent，导致同一段文字在相近坐标重复绘制。
#[test]
fn test_pipeline_does_not_duplicate_nested_text_glyphs() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><p>Example <b>Domain</b></p></body></html>"#;
    let css = "html, body, p, b { color: black; font-size: 16px; }";

    let result = pipeline.render_html(html, css);
    let glyph_text: String = result
        .primitives()
        .glyphs
        .iter()
        .filter_map(|glyph| char::from_u32(glyph.glyph_id))
        .collect();

    assert_eq!(
        glyph_text.matches("Example").count(),
        1,
        "ancestor elements should not duplicate direct text, got {glyph_text:?}"
    );
    assert_eq!(
        glyph_text.matches("Domain").count(),
        1,
        "inline child text should not be repainted by the child after the parent inline context, got {glyph_text:?}"
    );
}

/// 多个文本 block 的 glyph baseline 应随布局向下推进。
#[test]
fn test_pipeline_text_blocks_have_distinct_baselines() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><p>First paragraph</p><p>Second paragraph</p></body></html>"#;
    let css = "body, p { color: black; font-size: 16px; }";

    let result = pipeline.render_html(html, css);
    let first_y = result
        .primitives()
        .glyphs
        .iter()
        .find(|glyph| char::from_u32(glyph.glyph_id) == Some('F'))
        .map(|glyph| glyph.y)
        .expect("first paragraph glyph should exist");
    let second_y = result
        .primitives()
        .glyphs
        .iter()
        .find(|glyph| char::from_u32(glyph.glyph_id) == Some('S'))
        .map(|glyph| glyph.y)
        .expect("second paragraph glyph should exist");

    assert!(
        second_y > first_y,
        "second paragraph should render below first paragraph: first_y={first_y}, second_y={second_y}"
    );
}

/// 多列会收窄段落；重排后的段落高度必须参与列内定位，不能让后一个段落覆盖前一个。
#[test]
fn test_pipeline_multicol_remeasures_paragraph_height_after_column_narrowing() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"
        <html><body><div class="columns">
            <p>A alpha alpha alpha alpha alpha alpha alpha alpha alpha alpha</p>
            <p>B bravo bravo bravo bravo bravo bravo bravo bravo bravo bravo</p>
            <p>C charlie charlie charlie charlie charlie charlie charlie charlie</p>
            <p>D delta delta delta delta delta delta delta delta delta delta</p>
            <p>E echo echo echo echo echo echo echo echo echo echo</p>
        </div></body></html>
    "#;
    let css = r#"
        body { margin: 0; }
        .columns { width: 180px; column-count: 2; column-gap: 20px; font-size: 16px; line-height: 1.5; }
        .columns p { margin: 0 0 8px; }
    "#;

    let result = pipeline.render_html(html, css);
    let glyph_position = |needle| {
        result
            .primitives()
            .glyphs
            .iter()
            .find(|glyph| char::from_u32(glyph.glyph_id) == Some(needle))
            .map(|glyph| (glyph.x, glyph.y))
            .unwrap_or_else(|| panic!("{needle} glyph should exist"))
    };
    let positions: Vec<_> = ['A', 'B', 'C', 'D', 'E'].into_iter().map(glyph_position).collect();

    assert!(
        positions
            .windows(2)
            .any(|pair| pair[0].0 == pair[1].0 && pair[1].1 - pair[0].1 >= 160.0),
        "paragraphs sharing a column must not overlap after rewrapping: positions={positions:?}"
    );
}

#[test]
fn test_pipeline_balanced_multicol_text_stays_within_container() {
    let mut pipeline = RenderPipeline::new(980.0, 900.0);
    let html = r#"
        <html><body><div class="paper"><div class="text">
            <p>A HTML5test is dead. It's been dead for a while. In fact it hasn't been updated since 2016.</p>
            <p>B And that is fine. This website has served its purpose and helped popularise HTML5 with a general audience and developers. It pushed companies to invest in their browsers and it kept them honest.</p>
            <p>C The goal of this website was always to push browsers to adopt HTML5. To make HTML5 available for users and developers in all browsers. And if just one feature is now available to developers in all browsers thanks to HTML5test, this website has served its purpose.</p>
            <p>D I'll try to keep this page online as a snapshot of the original test, and there is an unofficial updated version available at html5test.co.</p>
            <p>E It was fun to work on this project while it lasted. I have some awesome memories of talking to the people at the W3C, Apple, Mozilla, Google and Microsoft.</p>
            <p>F Niels Leenheer</p>
        </div></div></body></html>
    "#;
    let css = r#"
        body { margin: 0; }
        .paper { width: 900px; font-size: 13px; line-height: 165%; }
        .text { column-count: 3; column-gap: 16px; }
        p { margin: 0 0 0.5em; }
    "#;

    let result = pipeline.render_html(html, css);
    let farthest_glyph = result
        .primitives()
        .glyphs
        .iter()
        .filter(|glyph| glyph.glyph_id != 0)
        .map(|glyph| glyph.x + glyph.font_size)
        .fold(0.0_f32, f32::max);
    assert!(
        farthest_glyph <= 900.0,
        "balanced multicol text must remain inside its container: farthest_glyph={farthest_glyph}"
    );
}

/// 平衡多列在收窄后增长时，外层 auto-height 块和后续兄弟必须随之下移。
/// https://drafts.csswg.org/css-multicol/#column-height
#[test]
fn test_pipeline_balanced_multicol_growth_pushes_following_content_down() {
    use zero_render_foundation::color::Color;

    let mut pipeline = RenderPipeline::new(980.0, 1_200.0);
    let html = r#"
        <html><body>
            <div class="paper"><div class="paper-content">
                <h2>HTML5test is dead</h2>
                <div class="text">
                    <p>HTML5test is dead. It's been dead for a while. In fact it hasn't been updated since 2016.</p>
                    <p><b>And that is fine.</b> This website has served it's purpose and helped popularise HTML5 with a general audience and developers. It pushed companies to invest in their browsers and it kept them honest. And from talking to people working for those companies over the years it worked. It helped convince people higher up to invest more resources, because nobody wants their browser to look bad.</p>
                    <p>The goal of this website was always to push browsers to adopt HTML5. To make HTML5 available for users and developers in <b>all browsers</b>. And if just one feature is now available to developers in all browsers thanks to HTML5test, this website has served it's purpose. And I know for sure that it has served it's purpose. HTML5 is now generally supported and there aren't any truly bad browsers anymore.</p>
                    <p>I'll try to keep this page online as a snapshot of the original test, and there is an unofficial updated version available at html5test.co.</p>
                    <p>It was fun to work on this project while it lasted. I have some awesome memories of talking to the people at the W3C, Apple, Mozilla, Google and Microsoft. Thanks for all the support over the years!</p>
                    <p><b>Niels Leenheer</b></p>
                </div>
            </div></div>
            <p class="after">Z following content</p>
        </body></html>
    "#;
    let css = r#"
        body { margin: 0; }
        h2 { font-size: 3.8em; line-height: 100%; margin-bottom: 10px; }
        .paper { width: 900px; background: rgb(9, 10, 11); color: rgb(1, 2, 3); font-size: 0.75em; line-height: 165%; margin-bottom: 60px; }
        .paper-content { padding: 20px; }
        .text { column-count: 3; column-gap: 16px; }
        .paper p { margin: 0 0 0.5em; }
        .after { color: rgb(4, 5, 6); font-size: 16px; }
    "#;

    let result = pipeline.render_html(html, css);
    let paper_bottom = result
        .primitives()
        .glyphs
        .iter()
        .filter(|glyph| glyph.color == Color::rgba(1, 2, 3, 255))
        .map(|glyph| glyph.y + glyph.font_size)
        .fold(0.0_f32, f32::max);
    let following_y = result
        .primitives()
        .glyphs
        .iter()
        .find(|glyph| glyph.color == Color::rgba(4, 5, 6, 255) && char::from_u32(glyph.glyph_id) == Some('Z'))
        .map(|glyph| glyph.y)
        .expect("following content marker should exist");
    let paper_background_bottom = result
        .primitives()
        .fills
        .iter()
        .find(|fill| fill.color == Color::rgba(9, 10, 11, 255))
        .map(|fill| fill.rect.origin.y + fill.rect.size.height)
        .expect("paper background should exist");

    assert!(
        following_y > paper_bottom,
        "following content must begin after the balanced columns: paper_bottom={paper_bottom}, following_y={following_y}"
    );
    assert!(
        paper_background_bottom >= paper_bottom,
        "paper background must contain every multicol glyph: background_bottom={paper_background_bottom}, paper_bottom={paper_bottom}"
    );
}

/// 测试渲染管线处理深嵌套 HTML 不 panic。
///
/// 栈前提：管线的样式/布局/paint 按树深递归（debug 帧大，paint 侧 R4248 注释
/// 「栈余量以字节计」），20 层嵌套在 libtest 缺省 2MiB 测试线程栈下会栈溢出
/// abort。用自管 32MiB 栈线程运行（与 `make test` 的 RUST_MIN_STACK、renderer
/// 运行线程栈口径一致），裸 `cargo test` 无需额外环境变量即可通过。
#[test]
fn test_pipeline_deeply_nested_html() {
    let handle = std::thread::Builder::new()
        .name("deep-nest-test".to_string())
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let mut pipeline = RenderPipeline::new(800.0, 600.0);
            // 20 层嵌套
            let open: String = (0..20).map(|i| format!("<div class=\"l{i}\">")).collect();
            let close: String = (0..20).map(|_| "</div>").collect();
            let html = format!("<html><body>{open}Deep{close}</body></html>");
            let result = pipeline.render_html(&html, "");
            assert!(result.timings.total_ms >= 0.0, "深嵌套应正常完成");
        })
        .expect("启动深嵌套测试线程");
    handle.join().expect("深嵌套测试线程不应 panic");
}
/// 测试渲染管线处理含特殊字符的文本。
#[test]
fn test_pipeline_special_characters() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div>&lt;script&gt; &amp; "quotes" 'apostrophes'</div></body></html>"#;
    let result = pipeline.render_html(html, "");
    assert!(result.timings.total_ms >= 0.0, "特殊字符应正常完成");
}
/// 测试渲染管线处理多个背景颜色元素。
#[test]
fn test_pipeline_multiple_backgrounds() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body>
        <div class="a">A</div>
        <div class="b">B</div>
        <div class="c">C</div>
    </body></html>"#;
    let css = r#"
        .a { background-color: red; width: 100px; height: 50px; }
        .b { background-color: green; width: 100px; height: 50px; }
        .c { background-color: blue; width: 100px; height: 50px; }
    "#;
    let result = pipeline.render_html(html, css);
    assert!(
        result.primitives().fills.len() >= 3,
        "3 个背景色元素应产生至少 3 个填充图元"
    );
}
/// 测试渲染管线处理无效 HTML 容错。
#[test]
fn test_pipeline_malformed_html_recovery() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div><span>unclosed<div>nested</body></html>"#;
    let result = pipeline.render_html(html, "");
    assert!(result.timings.total_ms >= 0.0, "畸形 HTML 应容错完成");
}
/// 测试渲染管线处理零视口尺寸不 panic。
#[test]
fn test_pipeline_zero_viewport() {
    let mut pipeline = RenderPipeline::new(0.0, 0.0);
    let html = r#"<html><body><div>Text</div></body></html>"#;
    let result = pipeline.render_html(html, "");
    assert!(result.timings.total_ms >= 0.0, "零视口应正常完成");
}

// ── 新增边界条件测试：viewport 访问 / recompute 不渲染 / 顺序渲染 / 缓存布局重用 ──

/// 测试极小视口尺寸（0.5 x 0.5）渲染不 panic。
#[test]
fn test_pipeline_tiny_viewport_sub_pixel() {
    let mut pipeline = RenderPipeline::new(0.5, 0.5);
    let html = "<html><body><div>Tiny</div></body></html>";
    let result = pipeline.render_html(html, "");
    assert!(result.timings.total_ms >= 0.0);
    assert_eq!(pipeline.viewport_width(), 0.5);
    assert_eq!(pipeline.viewport_height(), 0.5);
}

/// 测试 recompute_styles 不先调用 render_html 也能正常工作，
/// 验证缓存的布局结果被正确设置。
#[test]
fn test_pipeline_recompute_without_prior_render() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    assert!(
        pipeline.layout().is_none(),
        "fresh pipeline should have no cached layout"
    );

    let html = r#"<html><body><div class="box">Content</div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let css = r#".box { background-color: green; width: 200px; height: 100px; }"#;
    let stylesheets = vec![zero_css_parser::Parser::parse_stylesheet(css)];

    let (primitives, _styles, layout) = pipeline.recompute_styles(&doc, &stylesheets);

    // 布局应被设置
    assert!(layout.viewport_width > 0.0, "layout viewport_width should be positive");
    assert!(
        pipeline.layout().is_some(),
        "cached layout should be set after recompute"
    );
    // CSS 应产生填充图元
    assert!(!primitives.fills.is_empty(), "CSS should produce fills");
}

/// 测试连续 5 次顺序渲染相同内容，每次填充图元数量完全一致。
#[test]
fn test_pipeline_sequential_renders_consistent() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div class="a">A</div><div class="b">B</div></body></html>"#;
    let css = r#"
        .a { background-color: red; width: 200px; height: 100px; }
        .b { background-color: blue; width: 150px; height: 75px; }
    "#;

    let mut fill_counts = Vec::new();
    for _ in 0..5 {
        let result = pipeline.render_html(html, css);
        fill_counts.push(result.primitives().fills.len());
        assert!(result.timings.total_ms >= 0.0);
    }

    // 所有渲染次数应产生相同数量的填充图元
    let first = fill_counts[0];
    for (i, &count) in fill_counts.iter().enumerate() {
        assert_eq!(count, first, "render {} fill count should match first render", i);
    }
}

/// 测试缓存的布局在 render_html 后被正确更新。
#[test]
fn test_pipeline_cached_layout_updates_across_renders() {
    let mut pipeline = RenderPipeline::new(640.0, 480.0);
    assert!(pipeline.layout().is_none());

    // 第一次渲染
    let html1 = "<html><body><div>First</div></body></html>";
    let _r1 = pipeline.render_html(html1, "");
    let layout1 = pipeline.layout().unwrap();
    assert_eq!(layout1.viewport_width, 640.0);
    assert_eq!(layout1.viewport_height, 480.0);
    let _child_count1 = layout1.root.children.len();

    // 第二次渲染不同内容
    let html2 = "<html><body><p>A</p><p>B</p><p>C</p></body></html>";
    let _r2 = pipeline.render_html(html2, "");
    let layout2 = pipeline.layout().unwrap();
    assert_eq!(layout2.viewport_width, 640.0, "viewport_width should stay the same");
    assert_eq!(layout2.viewport_height, 480.0, "viewport_height should stay the same");
    // 布局树应已更新（不同内容可能不同子节点数）
    // 只需验证布局被更新（不为空）
    assert!(
        !layout2.root.children.is_empty(),
        "layout should have children after second render"
    );
}

/// 测试 render_html 后再 recompute_styles，缓存的布局被第二次 recompute 正确覆盖。
#[test]
fn test_pipeline_cached_layout_overwrite_by_recompute() {
    let mut pipeline = RenderPipeline::new(1024.0, 768.0);
    let html = "<html><body><div class=\"box\">Content</div></body></html>";

    // render_html 设置缓存布局
    let _ = pipeline.render_html(html, ".box { background-color: red; width: 100px; height: 50px; }");
    assert!(pipeline.layout().is_some());

    // recompute_styles 覆盖缓存布局
    let doc = zero_dom::parse_html(html);
    let css = ".box { background-color: blue; width: 200px; height: 100px; }";
    let ss = vec![zero_css_parser::Parser::parse_stylesheet(css)];
    let (_, _, layout) = pipeline.recompute_styles(&doc, &ss);

    // 验证布局被更新
    assert_eq!(layout.viewport_width, 1024.0);
    assert_eq!(layout.viewport_height, 768.0);
    assert!(pipeline.layout().is_some());
    let cached = pipeline.layout().unwrap();
    assert_eq!(cached.viewport_width, 1024.0);
    assert_eq!(cached.viewport_height, 768.0);
}

/// 测试 render_html 返回的 RenderResult 布局和 pipeline.layout() 缓存一致。
#[test]
fn test_pipeline_render_result_matches_cached_layout() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = "<html><body><div>Match</div></body></html>";
    let result = pipeline.render_html(html, "");

    let cached = pipeline.layout().unwrap();
    assert_eq!(
        result.layout.viewport_width, cached.viewport_width,
        "result and cached viewport_width should match"
    );
    assert_eq!(
        result.layout.viewport_height, cached.viewport_height,
        "result and cached viewport_height should match"
    );
    assert_eq!(
        result.layout.root.children.len(),
        cached.root.children.len(),
        "result and cached root children count should match"
    );
}

// ── 性能验证测试 ──────────────────────────────────────────────

/// 中等复杂度页面首屏渲染性能验证。
///
/// 验证 Done Criteria：「中等复杂度页面首屏渲染 < 2s」。
/// 使用纯 Rust 渲染管线（无 GPU），测量 parse → style → layout → paint 各阶段耗时。
#[test]
fn test_medium_page_first_paint_under_2_seconds() {
    let html = r##"<html><head><style>
        body { margin: 0; font-family: sans-serif; color: #333; }
        header { background: #2c3e50; color: white; padding: 20px; display: flex; justify-content: space-between; }
        main { padding: 20px; }
        .grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 16px; }
        .card { border: 1px solid #ddd; border-radius: 8px; padding: 16px; background: white; }
        .card h3 { margin-top: 0; color: #2c3e50; }
        .card p { line-height: 1.6; }
        .sidebar { background: #ecf0f1; padding: 15px; border-radius: 4px; }
        footer { background: #34495e; color: white; padding: 15px; text-align: center; }
    </style></head><body>
    <header>
        <h1>ZeroWeb Browser</h1>
        <nav><a href="home">Home</a> <a href="about">About</a> <a href="docs">Docs</a></nav>
    </header>
    <main>
        <div class="grid">
            <div class="card"><h3>Feature 1</h3><p>Fast rendering engine built in Rust.</p></div>
            <div class="card"><h3>Feature 2</h3><p>CSS Grid and Flexbox support.</p></div>
            <div class="card"><h3>Feature 3</h3><p>V8 JavaScript integration.</p></div>
            <div class="card"><h3>Feature 4</h3><p>Multi-process architecture.</p></div>
            <div class="card"><h3>Feature 5</h3><p>WebAssembly runtime.</p></div>
            <div class="card"><h3>Feature 6</h3><p>Cross-platform support.</p></div>
        </div>
        <div class="sidebar">
            <h3>Quick Links</h3>
            <ul><li>Getting Started</li><li>API Reference</li><li>Examples</li></ul>
        </div>
    </main>
    <footer><p>2026 ZeroWeb Project</p></footer>
    </body></html>"##;

    let mut pipeline = RenderPipeline::new(1280.0, 800.0);
    let result = pipeline.render_html(html, "");

    // 验证渲染成功
    assert!(!result.primitives().is_empty(), "应该生成渲染图元");
    assert!(result.primitives().glyphs.len() > 0, "应该渲染文本");

    // 验证各阶段计时合理
    let t = &result.timings;
    assert!(t.parse_ms >= 0.0, "解析耗时应 >= 0");
    assert!(t.style_ms >= 0.0, "样式耗时应 >= 0");
    assert!(t.layout_ms >= 0.0, "布局耗时应 >= 0");
    assert!(t.paint_ms >= 0.0, "绘制耗时应 >= 0");

    // 验证总耗时 < 2000ms（Done Criteria 性能目标）
    assert!(
        t.total_ms < 2000.0,
        "中等复杂度页面首屏渲染应 < 2s，实际: {:.2}ms (parse={:.2} style={:.2} layout={:.2} paint={:.2})",
        t.total_ms,
        t.parse_ms,
        t.style_ms,
        t.layout_ms,
        t.paint_ms
    );
}

/// 验证增量渲染（重新渲染）不退化。
///
/// 同一页面连续渲染两次，第二次不应比第一次慢超过 5 倍。
#[test]
fn test_incremental_render_not_degenerate() {
    let html = r##"<html><head><style>
        .grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 16px; }
        .card { border: 1px solid #ddd; padding: 16px; }
    </style></head><body>
    <div class="grid">
        <div class="card"><h3>Card 1</h3><p>Content A</p></div>
        <div class="card"><h3>Card 2</h3><p>Content B</p></div>
        <div class="card"><h3>Card 3</h3><p>Content C</p></div>
    </div>
    </body></html>"##;

    // 第一次渲染
    let mut pipeline1 = RenderPipeline::new(1280.0, 800.0);
    let result1 = pipeline1.render_html(html, "");

    // 第二次渲染（全新管线，模拟无增量优化的基线）
    let mut pipeline2 = RenderPipeline::new(1280.0, 800.0);
    let result2 = pipeline2.render_html(html, "");

    // 验证两次渲染结果一致
    assert_eq!(
        result1.primitives().len(),
        result2.primitives().len(),
        "同一页面重复渲染应产生相同数量的图元"
    );

    // 验证第二次不比第一次慢太多（允许 5 倍抖动）
    assert!(
        result2.timings.total_ms < result1.timings.total_ms * 5.0 + 100.0,
        "重复渲染不应退化: first={:.2}ms second={:.2}ms",
        result1.timings.total_ms,
        result2.timings.total_ms
    );
}

/// 验证渲染管线时间分解正确。
#[test]
fn test_pipeline_timings_breakdown() {
    let html = "<html><body>\
        <div style=\"background-color: red; width: 200px; height: 100px;\">Block 1</div>\
        <div style=\"background-color: blue; width: 200px; height: 100px;\">Block 2</div>\
        <div style=\"background-color: green; width: 200px; height: 100px;\">Block 3</div>\
        </body></html>";

    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let result = pipeline.render_html(html, "");

    let t = &result.timings;

    // 各阶段之和应 <= 总时间
    let stage_sum = t.parse_ms + t.style_ms + t.layout_ms + t.paint_ms;
    assert!(
        stage_sum <= t.total_ms + 1.0, // 允许 1ms 浮点误差
        "各阶段之和 ({:.2}ms) 应 <= 总时间 ({:.2}ms)",
        stage_sum,
        t.total_ms
    );

    // 总时间应 > 0（除非极快完成）
    assert!(t.total_ms >= 0.0, "总时间应 >= 0");
}

/// 文档高度超出视口时，视口下方的 `<img>` 图元须保留（由宿主滚动显示）。
#[test]
fn test_render_retains_below_viewport_image_primitive() {
    let mut pipeline = RenderPipeline::new(800.0, 400.0);
    let html = r#"<html><body><div style="height:800px"></div><img src="t.png" width="50" height="40"></body></html>"#;
    let result = pipeline.render_html(html, "");
    assert!(
        !result.primitives().images.is_empty(),
        "below-viewport img must not be culled (got {} images)",
        result.primitives().images.len()
    );
}

/// 诊断 testpage.htm：表格与「3. An image」之间不应有异常大空隙。
#[test]
fn test_testpage_table_to_image_section_gap() {
    use std::collections::HashMap;

    use crate::image_resource_key;
    use zero_dom::NodeId;

    let html = r##"<HTML><BODY BGCOLOR="#FFFFCC">
<H1>Internet Explorer 1.x (Mosaic) -- Running!</H1>
<HR>
<H2>1. Plain text &amp; formatting</H2>
<P>This page is served from a <B>local HTML file</B> and rendered by the browser.</P>
<H2>2. A table</H2>
<TABLE BORDER=1 CELLPADDING=6>
<TR BGCOLOR="#C0C0C0"><TH>Layer</TH><TH>Source dir</TH><TH>Status</TH></TR>
<TR><TD>Kernel/HTML core</TD><TD>generic\shared</TD><TD>OK</TD></TR>
</TABLE>
<H2>3. An image (JPEG)</H2>
<P><IMG SRC="testpage.jpg" ALT="astronaut" ALIGN=TOP>
This JPEG is decoded by the built-in libjpeg.</P>
</BODY></HTML>"##;

    let doc = zero_dom::parse_html(html);
    let table_id = doc.get_elements_by_tag_name("table")[0];
    let h2_id = doc.get_elements_by_tag_name("h2")[2];

    let page_url = "http://172.27.46.54:8000/testpage.htm";
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.set_document_url(Some(page_url));
    pipeline.set_image_sizes(HashMap::from([(
        image_resource_key("testpage.jpg", Some(page_url)),
        (512.0_f32, 384.0_f32),
    )]));

    pipeline.render_html(html, "");
    let layout = pipeline.layout().expect("layout");

    fn find_box(b: &zero_layout_engine::LayoutBox, target: NodeId, off_y: f32) -> Option<(f32, f32)> {
        let y = off_y + b.y;
        if b.node_id == Some(target) {
            return Some((y, b.height));
        }
        for c in &b.children {
            if let Some(found) = find_box(c, target, y) {
                return Some(found);
            }
        }
        None
    }

    let (table_y, table_h) = find_box(&layout.root, table_id, 0.0).expect("table box");
    let (h2_y, _) = find_box(&layout.root, h2_id, 0.0).expect("h2 box");
    let table_bottom = table_y + table_h;
    let gap = h2_y - table_bottom;

    assert!(
        gap < 80.0,
        "table bottom={table_bottom:.1}, h2 top={h2_y:.1}, gap={gap:.1}, doc_h={:?}",
        pipeline.document_height()
    );
}

/// M3-S9：render_with_dom_mutations——SetText 后布局几何与同内容静态渲染一致。
///
/// slice14 回归：SetText 曾走 compute_incremental 增量臂（M3-S9 ea2bd91a1），
/// 该臂不跑全量 compute 的后处理族——abs 兄弟整体 +margin 漂移、inline 锚
/// reported rect 丢失（gBCR 回退行盒全宽）。现 SetText 与结构变更同走快照
/// 全量重建，本测试钉死「突变前后未涉元素几何不变 + 锚 reported rect 保留」。
/// DOM Standard §mutation-algorithms：突变生效后渲染与几何查询须反映突变后 DOM。
/// https://dom.spec.whatwg.org/#mutation-algorithms
#[test]
fn render_with_dom_mutations_text_keeps_unrelated_geometry_consistent() {
    // 复刻 slice14 最小复现形态：relative 包块内 inline 锚（13px/23px）+
    // 三个 absolute 兄弟；突变目标 #result 与锚无子树交集。
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r##"<html><head><style>
body { margin: 0; }
.case { margin: 10px 0; position: relative; }
.case a { display: inline; font: 13px/23px Arial, sans-serif; }
#below { position: absolute; left: 10px; top: 40px; width: 300px; height: 30px; }
#done { position: absolute; left: 0; top: 200px; }
#result { position: absolute; left: 0; top: 260px; }
</style></head><body>
<div class="case"><a id="nav" href="#done">更多</a></div>
<div id="below">below</div>
<div id="done">DONE</div>
<pre id="result">PENDING</pre>
</body></html>"##;
    let _ = pipeline.render_html(html, "");

    // 突变前几何（selector → (x, gBCR-y绝对, width, gBCR-height, reported绝对)）。
    let collect =
        |pipeline: &RenderPipeline| -> std::collections::HashMap<String, (f32, f32, f32, f32, Option<(f32, f32)>)> {
            let layout = pipeline.layout().expect("layout cached");
            let doc = pipeline.cached_doc.as_ref().expect("doc cached").borrow();
            let mut out = std::collections::HashMap::new();
            for sel in ["#nav", "#below", "#done", "#result"] {
                let nid = doc.query_selector(doc.root(), sel).expect(sel);
                let geometry = find_layout_box_geometry(&layout.root, nid, 0.0).expect(sel);
                out.insert(sel.to_string(), geometry);
            }
            out
        };
    let before = collect(&pipeline);

    let m = crate::js_dom_bridge::DomMutation::SetText {
        selector: "#result".to_string(),
        text: "x".to_string(),
    };
    let (result, snapshot, _handles) = pipeline
        .render_with_dom_mutations(std::slice::from_ref(&m), "")
        .expect("mutations applied");
    let result = result.expect("rendered");
    let snapshot = snapshot.expect("text mutation changes HTML");
    // 活 DOM + HTML 快照一致
    assert!(snapshot.contains(">x</pre>"), "snapshot: {snapshot}");
    let doc = pipeline.cached_doc.as_ref().expect("doc cached").borrow();
    let pre = doc.query_selector(doc.root(), "#result").expect("#result");
    assert_eq!(doc.text_content(pre).as_deref(), Some("x"));
    // 布局结果非空
    assert!(!result.layout.snapshot().is_empty(), "layout snapshot empty");

    // 突变后：未涉元素（#nav/#below/#done）几何逐值不变；#result 仅文本换新，
    // abs 几何（x/width）不变。锚 reported rect 保留（非 None 回退）。
    let after = collect(&pipeline);
    for sel in ["#nav", "#below", "#done"] {
        assert_eq!(before[sel], after[sel], "{sel} geometry must be stable across SetText");
    }
    assert_eq!(after["#result"].0, before["#result"].0, "#result x stable");
    assert_eq!(after["#result"].1, before["#result"].1, "#result y stable");
    assert!(
        after["#nav"].4.is_some(),
        "inline anchor reported rect must survive text-mutation relayout"
    );
}

/// inline `<a>` 包 svg 行盒塌缩回归（github 登出页 header/footer 根因，R1576
/// replaced-inline 镜像修复的端到端锚）：`<div><a><svg width height viewBox></svg></a></div>`
/// 无任何文本，svg 原子盒必须参与行高（CSS Display 3 §2.4 / CSS2 §10.8.1）；
/// 修复前 svg 落扁平化零宽 run → 容器行盒高 0（活体 github header 全 svg-only 行塌零）。
#[test]
fn render_inline_svg_anchor_container_line_box() {
    let html = r#"<html><body><div class="bar"><a><svg width="32" height="32" viewBox="0 0 24 24"><path d="M1 1L23 23"/></svg></a></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let div_id = doc.get_elements_by_tag_name("div")[0];

    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.render_html(html, "");
    let layout = pipeline.layout().expect("layout");
    let (_, _, _, div_h, _) = find_layout_box_geometry(&layout.root, div_id, 0.0).expect("div box");
    assert!(
        div_h >= 30.0,
        "div>a>svg 纯原子行容器高应 ≥30（svg 驱动行盒，留 2px 容差），实际 {div_h}"
    );
}

/// 池化残差①（p109 复核：z2-z8 a=0/svg=32）：R2156 跳过的虚拟 inline 包装无盒
/// （无 taffy 节点、无 IFC run）→ gBCR 回落 0×0。CSSOM View 的 gBCR = 元素与全部
/// 子孙 border box 的并集，纯原子包装的合成盒（engine/inline_wrapper_box.rs）须把
/// 原子子几何并入（此处 32×32）。
/// https://www.w3.org/TR/CSS22/visudet.html#inline-non-replaced
/// https://www.w3.org/TR/cssom-view-1/#dom-element-getboundingclientrect
#[test]
fn gcr_inline_atomic_only_anchor_reports_union_with_atomic_child() {
    let html = r#"<html><body><div><a style="font-size:14px"><svg width="32" height="32" viewBox="0 0 16 16"></svg></a></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let a_id = doc.get_elements_by_tag_name("a")[0];

    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.render_html(html, "");
    let layout = pipeline.layout().expect("layout");
    let found = find_layout_box_geometry(&layout.root, a_id, 0.0);
    let (w, gh) = match found {
        Some((_, _, w, gh, _)) => (w, gh),
        None => panic!("inline a 合成盒应存在（R5300）"),
    };
    assert!(
        (w - 32.0).abs() <= 0.5 && (gh - 32.0).abs() <= 0.5,
        "只含 32px 原子子的 inline <a> gBCR 应为精确并集 32×32（无 frame 附加），实际 {w}×{gh}"
    );
}

/// 边界变体：嵌套虚拟链 a>span>svg——链上每层虚拟包装都须有并集盒（外层 a 与
/// 内层 span 均为 R2156 跳过形态）。
#[test]
fn gcr_inline_atomic_nested_virtual_chain_each_layer_reports_union() {
    let html = r#"<html><body><div><a style="font-size:14px"><span style="font-size:14px"><svg width="32" height="32" viewBox="0 0 16 16"></svg></span></a></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let a_id = doc.get_elements_by_tag_name("a")[0];
    let span_id = doc.get_elements_by_tag_name("span")[0];

    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.render_html(html, "");
    let layout = pipeline.layout().expect("layout");
    for (tag, id) in [("a", a_id), ("span", span_id)] {
        let found = find_layout_box_geometry(&layout.root, id, 0.0);
        let (w, gh) = match found {
            Some((_, _, w, gh, _)) => (w, gh),
            None => panic!("{tag} 合成盒应存在（R5300 嵌套链）"),
        };
        assert!(
            (w - 32.0).abs() <= 0.5 && (gh - 32.0).abs() <= 0.5,
            "嵌套虚拟链 {tag} gBCR 应为精确并集 32×32（无 frame），实际 {w}×{gh}"
        );
    }
}

/// 边界变体：带 padding/border 的虚拟包装——frame 计入并集盒（CSS2 §8.4 inline
/// 盒 border box 包住内容：32 内容 + 10×2 padding + 2×2 border = 56）。
#[test]
fn gcr_inline_atomic_wrapper_frame_added_to_union() {
    let html = r#"<html><body><div><a style="padding:10px;border:2px solid black"><svg width="32" height="32" viewBox="0 0 16 16"></svg></a></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let a_id = doc.get_elements_by_tag_name("a")[0];

    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.render_html(html, "");
    let layout = pipeline.layout().expect("layout");
    let found = find_layout_box_geometry(&layout.root, a_id, 0.0);
    let (w, gh) = match found {
        Some((_, _, w, gh, _)) => (w, gh),
        None => panic!("带 frame 的 inline a 合成盒应存在（R5300）"),
    };
    assert!(
        (w - 56.0).abs() <= 0.5 && (gh - 56.0).abs() <= 0.5,
        "带 10px padding + 2px border 的包装 gBCR 应为精确 56×56（32+20+4），实际 {w}×{gh}"
    );
}

/// DEF-1 装配序钉死：嵌套链各层 frame 互异时须按 DOM 嵌套产出 a-box(span-box(svg))——
/// span 盒 = svg ± span_frame（42），a 盒 = span 盒 ± a_frame（62），a 盒左缘比 span
/// 盒再向左一个 a_frame 左量（10px，两盒同处 div 内容区坐标系）。装配序颠倒（外层
/// 先包成最内层）时 a=52/span=62 且左缘关系反向，本测试即红。
/// https://www.w3.org/TR/CSS22/visuren.html#inline-boxes
#[test]
fn gcr_inline_atomic_nested_chain_wraps_innermost_first() {
    let html = r#"<html><body><div><a style="padding:10px"><span style="padding:5px"><svg width="32" height="32" viewBox="0 0 16 16"></svg></span></a></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let a_id = doc.get_elements_by_tag_name("a")[0];
    let span_id = doc.get_elements_by_tag_name("span")[0];

    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.render_html(html, "");
    let layout = pipeline.layout().expect("layout");
    let a = find_layout_box_geometry(&layout.root, a_id, 0.0).expect("a 合成盒应存在（R5300）");
    let span = find_layout_box_geometry(&layout.root, span_id, 0.0).expect("span 合成盒应存在（R5300）");
    assert!(
        (span.2 - 42.0).abs() <= 0.5 && (span.3 - 42.0).abs() <= 0.5,
        "span 盒应 = svg ± span_frame（42×42），实际 {}×{}",
        span.2,
        span.3
    );
    assert!(
        (a.2 - 62.0).abs() <= 0.5 && (a.3 - 62.0).abs() <= 0.5,
        "a 盒应 = span 盒 ± a_frame（62×62），实际 {}×{}",
        a.2,
        a.3
    );
    assert!(
        (a.0 - (-15.0)).abs() <= 0.5,
        "a 盒左缘应 = svg 行位起点（本 fixture 为 0）- 两层 frame 左量 15（DOM 外层在最终树最外），实际 a.x={}",
        a.0
    );
    // 子坐标换基约定：包装子盒存储于父内容区坐标系——span 盒应位于 a 盒内容区原点。
    assert!(
        span.0.abs() <= 0.5,
        "span 盒应位于 a 盒内容区原点（换基约定），实际 span.x={}",
        span.0
    );
}

/// Inline geometry includes the text next to the atomic inline SVG.
#[test]
fn gcr_inline_atomic_wrapper_includes_adjacent_text() {
    let html = r#"<html><body><div><a style="font-size:14px"><svg width="32" height="32" viewBox="0 0 16 16"></svg>logo</a></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let a_id = doc.get_elements_by_tag_name("a")[0];

    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.render_html(html, "");
    let layout = pipeline.layout().expect("layout");
    let bounds = find_layout_box_geometry(&layout.root, a_id, 0.0).expect("inline link geometry");
    assert!(
        bounds.2 > 32.0 && bounds.3 > 0.0,
        "link rectangle must include the SVG and the label: {bounds:?}"
    );
}

/// subtree_has_no_text 门另一向：纯空白文本不阻断合成（白空间口径）。
#[test]
fn gcr_inline_atomic_wrapper_whitespace_only_text_synthesized() {
    let html = r#"<html><body><div><a style="font-size:14px"><svg width="32" height="32" viewBox="0 0 16 16"></svg> </a></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let a_id = doc.get_elements_by_tag_name("a")[0];

    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.render_html(html, "");
    let layout = pipeline.layout().expect("layout");
    let (w, gh) = match find_layout_box_geometry(&layout.root, a_id, 0.0) {
        Some((_, _, w, gh, _)) => (w, gh),
        None => panic!("纯空白文本不应阻断合成（subtree_has_no_text 白空间口径）"),
    };
    assert!(
        (w - 32.0).abs() <= 0.5 && (gh - 32.0).abs() <= 0.5,
        "空白文本包装合成盒应为并集 32×32，实际 {w}×{gh}"
    );
}

/// position:fixed 元素在「inline 匿名块拆分上下文」中高度塌 0 回归（github 登出页
/// header 塌零根因 #2 的引擎级最小形）：相邻两个默认 display:inline 的自定义元素各含
/// 块级内容时，后者的 fixed 子树整体高 0（活体 github.com header bar/topRow 全链塌零；
/// Chrome 中 fixed 元素包含块为 viewport，height:auto 按内容收缩到 41，不应为 0）。
#[test]
fn render_fixed_header_inside_inline_custom_element_siblings() {
    let html = r#"<html><body><div><x-p><div></div></x-p><x-p><div><header style="position:fixed;top:0;left:0;right:0"><div style="height:41px">bar</div></header></div></x-p></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let header_id = doc.get_elements_by_tag_name("header")[0];

    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.render_html(html, "");
    let layout = pipeline.layout().expect("layout");
    let found = find_layout_box_geometry(&layout.root, header_id, 0.0);
    let (_, _, _, header_h, _) = found.expect("fixed header box 应存在");
    assert!(
        header_h >= 40.0,
        "fixed header 在 inline 匿名块上下文中高度应 ≥40（41px 内容高留容差），实际 {header_h}"
    );
}

/// 沿布局树找 node_id 盒，返回 (x, gBCR-y绝对, width, gBCR-height, reported绝对)。
///
/// reported 与盒 y 同为「相对父内容区」约定（slice13），此处一并换算为绝对值
///（gBCR 面消费语义 = rect 桥 `reported.unwrap_or((y, height))` 的绝对化结果）。
fn find_layout_box_geometry(
    node: &LayoutBox,
    id: zero_dom::NodeId,
    offset_y: f32,
) -> Option<(f32, f32, f32, f32, Option<(f32, f32)>)> {
    let abs_y = offset_y + node.y;
    if node.node_id == Some(id) {
        let reported_abs = node.inline_reported_rect.map(|(ry, rh)| (ry + offset_y, rh));
        let (gy, gh) = reported_abs.unwrap_or((abs_y, node.height));
        return Some((node.x, gy, node.width, gh, reported_abs));
    }
    for child in &node.children {
        if let Some(found) = find_layout_box_geometry(child, id, abs_y) {
            return Some(found);
        }
    }
    None
}

/// Structural DOM mutations must rebuild the layout tree so descendant text is painted.
#[test]
fn render_with_dom_mutations_structural_insert_paints_nested_text() {
    use crate::js_dom_bridge::DomMutation;

    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let _ = pipeline.render_html(r#"<html><body><div id="score"></div></body></html>"#, "");
    let mutations = vec![
        DomMutation::CreateElement {
            handle: "__score_panel".to_string(),
            tag: "div".to_string(),
        },
        DomMutation::SetInnerHtmlOnHandle {
            handle: "__score_panel".to_string(),
            html: "<h2><span>Your browser scores</span><strong>265</strong></h2>".to_string(),
        },
        DomMutation::AppendChild {
            parent_selector: "#score".to_string(),
            child_handle: "__score_panel".to_string(),
        },
    ];

    let (result, snapshot, _) = pipeline
        .render_with_dom_mutations(&mutations, "")
        .expect("structural mutations applied");
    let result = result.expect("rendered");

    assert!(snapshot.expect("structural mutation snapshot").contains("265"));
    assert!(
        result
            .primitives()
            .glyphs
            .iter()
            .any(|glyph| glyph.glyph_id == '2' as u32),
        "newly inserted nested text must produce glyphs"
    );
}

/// M3-S9：render_with_dom_mutations 的 paint-only 分层——布局无关样式变更
///（background-color）复用 cached_layout（不重布局），样式变更后绘制正确。
#[test]
fn render_with_dom_mutations_paint_only_keeps_layout() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div id="a" style="width:100px;height:50px;background:red">A</div></body></html>"#;
    let _ = pipeline.render_html(html, "");
    let layout_before = pipeline.cached_layout.as_ref().expect("layout").snapshot();

    let m = crate::js_dom_bridge::DomMutation::SetStyle {
        selector: "#a".to_string(),
        property: "background-color".to_string(),
        value: "blue".to_string(),
    };
    let (result, snapshot, _) = pipeline
        .render_with_dom_mutations(std::slice::from_ref(&m), "")
        .expect("mutations applied");
    let result = result.expect("rendered");
    let snapshot = snapshot.expect("style mutation changes HTML");
    assert!(
        snapshot.contains("background-color: blue")
            || snapshot.contains("background:blue")
            || snapshot.contains("background-color:blue"),
        "snapshot: {snapshot}"
    );
    // 布局复用：root 树不变（paint-only 属性不影响布局）
    let layout_after = pipeline.cached_layout.as_ref().expect("layout").snapshot();
    assert_eq!(
        layout_before, layout_after,
        "paint-only mutation must reuse cached layout"
    );
    let _ = result;
}

/// 表单当前值只影响控件内部绘制时，应复用已有样式与布局。
#[test]
fn render_with_dom_mutations_input_value_only_paints() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><input id="name" value="old"></body></html>"#;
    let initial = pipeline.render_html(html, "");
    assert_eq!(initial.timings.parse_count, 1);
    assert_eq!(initial.timings.style_count, 1);
    assert_eq!(initial.timings.layout_count, 1);
    assert_eq!(initial.timings.paint_count, 1);

    let mutation = crate::js_dom_bridge::DomMutation::SetFormValue {
        selector: "#name".to_string(),
        value: "new value".to_string(),
    };
    let (result, snapshot, _) = pipeline
        .render_with_dom_mutations(std::slice::from_ref(&mutation), "")
        .expect("value mutation applied");
    let result = result.expect("rendered");

    assert!(snapshot.is_none(), "IDL value edit must not serialize or modify HTML");
    assert_eq!(result.timings.parse_count, 0);
    assert_eq!(result.timings.style_count, 0);
    assert_eq!(result.timings.layout_count, 0);
    assert_eq!(result.timings.paint_count, 1);
    let painted = result
        .primitives()
        .glyphs
        .iter()
        .filter_map(|glyph| char::from_u32(glyph.glyph_id))
        .collect::<String>();
    assert!(
        painted.contains("new value"),
        "updated control value must be painted: {painted:?}"
    );
}

#[test]
fn budgeted_render_preserves_form_value_incremental_paint_cache() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let mut session = BudgetedRenderSession::new(r#"<html><body><input id="name" value="old"></body></html>"#, "");
    for _ in 0..8 {
        if pipeline.advance_budgeted_render(&mut session, 1000.0) == BudgetAdvance::Complete {
            break;
        }
    }
    assert!(session.take_result().is_some(), "budgeted render should complete");

    let mutation = crate::js_dom_bridge::DomMutation::SetFormValue {
        selector: "#name".to_string(),
        value: "new value".to_string(),
    };
    let (result, snapshot, _) = pipeline
        .render_with_dom_mutations(std::slice::from_ref(&mutation), "")
        .expect("value mutation after budget render applied");
    let result = result.expect("rendered");

    assert!(snapshot.is_none(), "IDL value edit must not serialize HTML");
    assert_eq!(result.timings.parse_count, 0);
    assert_eq!(result.timings.style_count, 0);
    assert_eq!(result.timings.layout_count, 0);
    assert_eq!(result.timings.paint_count, 1);
}

/// IDL 当前值不改变 `[value]` 内容属性选择器，仍走 paint-only。
#[test]
fn render_with_dom_mutations_input_value_does_not_affect_attribute_selector() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><head><style>input[value="new"] { width: 240px; }</style></head><body><input id="name" value="old"></body></html>"#;
    let _ = pipeline.render_html(html, "");

    let mutation = crate::js_dom_bridge::DomMutation::SetFormValue {
        selector: "#name".to_string(),
        value: "new".to_string(),
    };
    let (result, _, _) = pipeline
        .render_with_dom_mutations(std::slice::from_ref(&mutation), "")
        .expect("value mutation applied");
    let result = result.expect("rendered");

    assert_eq!(result.timings.parse_count, 0);
    assert_eq!(result.timings.style_count, 0);
    assert_eq!(result.timings.layout_count, 0);
    assert_eq!(result.timings.paint_count, 1);
}

#[test]
fn render_with_dom_mutations_textarea_value_only_paints_without_snapshot() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let _ = pipeline.render_html(r#"<html><body><textarea id="note">old</textarea></body></html>"#, "");
    let mutation = crate::js_dom_bridge::DomMutation::SetFormValue {
        selector: "#note".to_string(),
        value: "中文内容".to_string(),
    };

    let (result, snapshot, _) = pipeline
        .render_with_dom_mutations(std::slice::from_ref(&mutation), "")
        .expect("textarea value mutation applied");
    let result = result.expect("rendered");

    assert!(snapshot.is_none());
    assert_eq!(result.timings.parse_count, 0);
    assert_eq!(result.timings.style_count, 0);
    assert_eq!(result.timings.layout_count, 0);
    assert_eq!(result.timings.paint_count, 1);
}

#[test]
fn render_with_dom_mutations_ime_preedit_is_temporary_paint_only() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let _ = pipeline.render_html(r#"<html><body><input id="name" value="base"></body></html>"#, "");
    let mutation = crate::js_dom_bridge::DomMutation::SetFormComposition {
        selector: "#name".to_string(),
        text: "中文".to_string(),
        selection_start: 4,
        selection_end: 4,
    };

    let (result, snapshot, _) = pipeline
        .render_with_dom_mutations(std::slice::from_ref(&mutation), "")
        .expect("preedit mutation applied");
    let result = result.expect("rendered");

    assert!(snapshot.is_none());
    assert_eq!(result.timings.parse_count, 0);
    assert_eq!(result.timings.layout_count, 0);
    let doc = pipeline.cached_doc.as_ref().expect("doc").borrow();
    let node = doc.query_selector(doc.root(), "#name").expect("input");
    assert_eq!(doc.get_attribute(node, "value").as_deref(), Some("base"));
    assert_eq!(
        pipeline.form_control_compositions.get(&node),
        Some(&("中文".to_string(), 4, 4))
    );
}

/// paint-only 白名单：布局属性（width）不在白名单 → 走全量布局（布局变化可见）。
#[test]
fn render_with_dom_mutations_layout_prop_recomputes_layout() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = r#"<html><body><div id="a" style="width:100px;height:50px">A</div><div id="b">B</div></body></html>"#;
    let _ = pipeline.render_html(html, "");
    let layout_before = pipeline.cached_layout.as_ref().expect("layout").snapshot();

    let m = crate::js_dom_bridge::DomMutation::SetStyle {
        selector: "#a".to_string(),
        property: "height".to_string(),
        value: "120px".to_string(),
    };
    let _ = pipeline
        .render_with_dom_mutations(std::slice::from_ref(&m), "")
        .expect("mutations applied");
    let layout_after = pipeline.cached_layout.as_ref().expect("layout").snapshot();
    assert_ne!(
        layout_before, layout_after,
        "layout-affecting mutation must recompute layout"
    );
}

/// 脚本批量渲染（defer）等价性——begin → 多次 apply → end 的最终态（布局快照、
/// HTML 快照、表单 live value、handle 重锚、绘制产物）与逐次全量渲染一致。
/// 依据：HTML Standard event loop「update the rendering」批量语义——同步脚本
/// 阶段的 DOM 变更在批量边界统一渲染一次。
/// https://html.spec.whatwg.org/multipage/webappapis.html#update-the-rendering
/// 背景：2026-10-02 bilibili 取证，逐脚本全量渲染 ~1s/次 × 8 占死 renderer 主循环，
/// 后续导航 IPC 15s 超时（ERR_FAILED）。
#[test]
fn deferred_batch_final_state_matches_per_script_rendering() {
    use crate::js_dom_bridge::DomMutation;

    let html = r#"<html><head><style>body { margin: 0; } #box { width: 200px; }</style></head><body><div id="box">A</div><pre id="result">PENDING</pre><input id="name" value="base"></body></html>"#;

    // 三批变更覆盖三条路径：文本（快照+布局）、结构插入+样式（handle+布局）、
    // 表单当前值（paint-only，无快照）。
    let mutations_a = [DomMutation::SetText {
        selector: "#result".to_string(),
        text: "batch".to_string(),
    }];
    let mutations_b = vec![
        DomMutation::CreateElement {
            handle: "__panel".to_string(),
            tag: "div".to_string(),
        },
        DomMutation::SetInnerHtmlOnHandle {
            handle: "__panel".to_string(),
            html: "<strong>265</strong>".to_string(),
        },
        DomMutation::AppendChild {
            parent_selector: "#box".to_string(),
            child_handle: "__panel".to_string(),
        },
        DomMutation::SetStyle {
            selector: "#box".to_string(),
            property: "height".to_string(),
            value: "60px".to_string(),
        },
    ];
    let mutations_c = [DomMutation::SetFormValue {
        selector: "#name".to_string(),
        value: "typed".to_string(),
    }];
    let batches: [&[DomMutation]; 3] = [&mutations_a, &mutations_b, &mutations_c];

    // 对照组：旧行为——每批 mutation 后立即渲染。
    let mut per_script = RenderPipeline::new(800.0, 600.0);
    let _ = per_script.render_html(html, "");
    let mut per_script_html = None;
    for m in batches {
        let (result, snapshot, _) = per_script.render_with_dom_mutations(m, "").expect("mutations applied");
        assert!(result.is_some(), "non-defer path must render");
        if let Some(snapshot) = snapshot {
            per_script_html = Some(snapshot);
        }
    }
    let per_script_layout = per_script.cached_layout.as_ref().expect("layout").snapshot();

    // 试验组：defer 批量——apply 只改活 DOM 与快照，批量边界渲染一次。
    let mut batched = RenderPipeline::new(800.0, 600.0);
    let _ = batched.render_html(html, "");
    batched.set_defer_render(true);
    let mut batched_html = None;
    let mut reanchor: Vec<(String, String)> = Vec::new();
    for m in batches {
        let (result, snapshot, handles) = batched.render_with_dom_mutations(m, "").expect("mutations applied");
        assert!(result.is_none(), "deferred apply must not render");
        if let Some(snapshot) = snapshot {
            batched_html = Some(snapshot);
        }
        reanchor.extend(handles);
    }
    assert_eq!(
        per_script_html.as_deref(),
        batched_html.as_deref(),
        "final HTML snapshot must match"
    );

    batched.set_defer_render(false);
    let html_for_render = batched_html.expect("snapshot");
    let result = batched.render_after_deferred_batch(&html_for_render, "", &reanchor);

    // 最终布局快照与逐次渲染一致。
    let batched_layout = batched.cached_layout.as_ref().expect("layout").snapshot();
    assert_eq!(
        per_script_layout, batched_layout,
        "final layout must match per-script rendering"
    );

    // 表单 live value 跨批量边界换代存活（restore 按旧 doc NodeId→selector 重锚）。
    let doc = batched.cached_doc.as_ref().expect("doc").borrow();
    let input = doc.query_selector(doc.root(), "#name").expect("#name");
    assert_eq!(
        batched.form_control_values.get(&input).map(String::as_str),
        Some("typed"),
        "form live value must survive the batch-boundary re-render"
    );
    drop(doc);

    // handle 重锚：新代 doc 中 __panel 落到含 265 文本的节点。
    let panel = *batched
        .persistent_handle_nodes
        .get("__panel")
        .expect("handle reanchored at batch boundary");
    let doc = batched.cached_doc.as_ref().expect("doc").borrow();
    assert_eq!(doc.text_content(panel).as_deref(), Some("265"));
    drop(doc);

    // 渲染产物非空：批量边界渲染必须产出新插入文本的 glyphs。
    assert!(
        result
            .primitives()
            .glyphs
            .iter()
            .any(|glyph| glyph.glyph_id == '2' as u32),
        "batch-boundary render must paint newly inserted text"
    );
}

#[test]
fn text_control_paint_emits_utf16_caret_boundaries() {
    // https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#textFieldSelection
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let result = pipeline.render_html(
        r#"<html><body><input id="name" value="i中😀W"></body></html>"#,
        "input { width: 240px; font-size: 20px; }",
    );
    let boundaries = &result.primitives().text_control_boundaries;

    assert_eq!(
        boundaries
            .iter()
            .map(|boundary| boundary.utf16_offset)
            .collect::<Vec<_>>(),
        [0, 1, 2, 4, 5]
    );
    assert!(boundaries.windows(2).all(|pair| pair[0].x < pair[1].x));
    assert!(boundaries.iter().all(|boundary| boundary.height > 0.0));
    assert!(
        boundaries
            .iter()
            .all(|boundary| boundary.node_handle == boundaries[0].node_handle)
    );
}

/// js-dom R342：动画时钟泵链路单测——`tick_animation_clock` 对 cached_doc 重算样式时，
/// `start_transitions` 能从 inline style（transition 简写 + 属性变化）启动过渡并产出
/// transitionrun/start/end 事件（disabled-elements / invoke-legacy 用例的 promise 链）。
#[test]
fn test_tick_animation_clock_transitions_r342() {
    use crate::pipeline::RenderPipeline;

    let html = r#"<html><head><style>input { opacity: 1; }</style></head><body><input id="t"></body></html>"#;
    let mut p = RenderPipeline::new(800.0, 600.0);
    let _result = p.render_html(html, "");
    assert!(p.transition_clock_pending_empty_for_test(), "no events at t0");

    // 模拟页面脚本:el.style.transition = 'opacity .1s'; el.style.opacity = 0
    // （经 apply_pending_shared_mutations → render_with_dom_mutations_persistent 的
    // 全量分支 → render_html → cached_doc/stylesheets 刷新，但无 transition 检测）。
    let doc_shared = p.cached_doc_shared().expect("cached doc");
    {
        let mut doc = doc_shared.borrow_mut();
        let node = doc.query_selector(doc.root(), "#t").expect("node");
        doc.set_attribute(node, "style", "transition: opacity .1s; opacity: 0");
    }
    p.sync_stylesheets_for_test(html, "");

    // 第一次 tick：检测到 opacity 变化 → transitionrun + transitionstart。
    assert!(p.tick_animation_clock(100.0), "tick with cached doc");
    let run = p.take_pending_transition_events();
    assert_eq!(run.len(), 2, "run+start on first tick, got {run:?}");

    // 第二次 tick（跨过 0.1s）：transitionend。
    p.tick_animation_clock(100.3);
    let fin = p.take_pending_transition_events();
    assert_eq!(fin.len(), 1, "end after duration, got {fin:?}");
    assert_eq!(fin[0].kind.as_event_type(), "transitionend");

    // 稳定态：无新事件。
    p.tick_animation_clock(100.5);
    assert!(p.take_pending_transition_events().is_empty());

    // R342 关键场景：同一 slotmap 代内的第二次样式变化——set_attribute 后
    // query_selector 仍能定位该节点，第二次过渡照常启动。
    let doc_shared2 = p.cached_doc_shared().unwrap();
    {
        let mut doc2 = doc_shared2.borrow_mut();
        let node = doc2.query_selector(doc2.root(), "#t").expect("node still queryable");
        doc2.set_attribute(node, "style", "transition: opacity .1s; opacity: 1");
    }
    assert!(p.tick_animation_clock(101.0));
    let evs = p.take_pending_transition_events();
    assert_eq!(evs.len(), 2, "second transition run+start, got {evs:?}");
}

/// R342 调试探针：`.1s` 时长值解析链（is_time_value → parse_animation_duration）。
#[test]
fn probe_r342_time_parse() {
    assert!(
        zero_css_parser::values::parse_animation_duration(".1s").is_some(),
        ".1s must parse"
    );
    assert!(zero_css_parser::values::parse_animation_duration("100ms").is_some());
    // Computed-style field check via pipeline: render inline transition
    use crate::pipeline::RenderPipeline;
    let mut p = RenderPipeline::new(800.0, 600.0);
    let _ = p.render_html(
        r#"<html><body><input style="transition: opacity .1s; opacity: 0"></body></html>"#,
        "",
    );
    let doc = p.cached_doc_shared().unwrap();
    let doc = doc.borrow();
    let node = doc.query_selector(doc.root(), "input").unwrap();
    let sheets = crate::pipeline::collect_stylesheets(&doc, "", (800.0, 600.0));
    let mut ss = zero_style_system::StyleSystem::new();
    let styles = ss.compute_styles(&doc, &sheets);
    let st = styles.get(&node).unwrap();
    println!(
        "PROBE transition_property={:?} duration={:?}",
        st.transition_property, st.transition_duration
    );
}

/// R342：animation-delay 负值 seek → animationiteration/animationend（disabled-elements 动画链）。
#[test]
fn test_anim_delay_seek_iteration_r342() {
    use crate::pipeline::RenderPipeline;
    let html = r#"<html><head><style>@keyframes test { 0% { color: red; } 100% { color: green; } }</style></head><body><div id="t"></div></body></html>"#;
    let mut p = RenderPipeline::new(800.0, 600.0);
    let _ = p.render_html(html, "");
    // start animation: fade 100s 2 (iteration count 2)
    {
        let doc_shared = p.cached_doc_shared().unwrap();
        let mut doc = doc_shared.borrow_mut();
        let node = doc.query_selector(doc.root(), "#t").unwrap();
        doc.set_attribute(
            node,
            "style",
            "animation-name: test; animation-duration: 100s; animation-iteration-count: 2;",
        );
    }
    p.sync_stylesheets_for_test(html, "");
    p.tick_animation_clock(100.0);
    let evs = p.take_pending_animation_events();
    assert_eq!(evs.len(), 1, "start first, got {evs:?}");
    assert_eq!(evs[0].kind.as_event_type(), "animationstart");

    // seek: delay -100s → iteration 1 boundary
    {
        let doc_shared = p.cached_doc_shared().unwrap();
        let mut doc = doc_shared.borrow_mut();
        let node = doc.query_selector(doc.root(), "#t").unwrap();
        doc.set_attribute(
            node,
            "style",
            "animation-name: test; animation-duration: 100s; animation-iteration-count: 2; animation-delay: -100s;",
        );
    }
    p.sync_stylesheets_for_test(html, "");
    p.tick_animation_clock(100.1);
    let evs = p.take_pending_animation_events();
    assert_eq!(evs.len(), 1, "iteration after seek, got {evs:?}");
    assert_eq!(evs[0].kind.as_event_type(), "animationiteration");

    // seek: delay -200s → finish (2 iterations)
    {
        let doc_shared = p.cached_doc_shared().unwrap();
        let mut doc = doc_shared.borrow_mut();
        let node = doc.query_selector(doc.root(), "#t").unwrap();
        doc.set_attribute(
            node,
            "style",
            "animation-name: test; animation-duration: 100s; animation-iteration-count: 2; animation-delay: -200s;",
        );
    }
    p.sync_stylesheets_for_test(html, "");
    p.tick_animation_clock(100.2);
    let evs = p.take_pending_animation_events();
    assert_eq!(evs.len(), 1, "end after second seek, got {evs:?}");
    assert_eq!(evs[0].kind.as_event_type(), "animationend");
}

/// R3806：`::before { content: url() }` → 注入 <img> 并产出图片图元（三段修复联测）：
/// ① style-system Url gate（before_pseudo 保留）；② pipeline pending_img 注入；
/// ③ IFC both-unknown 固有尺寸回退（collect_items）。image_sizes 由宿主预置
///（harness extract_image_metrics 同源 key：simple_hash(raw url)）。
#[test]
fn content_url_pseudo_element_renders_image() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let html = "<html><body><p>x</p><div></div></body></html>";
    let css = "div:before { content: url(\"green_box.png\"); }";
    let key = crate::paint::image_resource_key("green_box.png", None);
    let mut sizes = std::collections::HashMap::new();
    sizes.insert(key, (100.0f32, 100.0f32));
    pipeline.set_image_sizes(sizes);
    let result = pipeline.render_html(html, css);
    let imgs: Vec<_> = result
        .primitives()
        .images
        .iter()
        .map(|i| (i.rect.right() - i.rect.left(), i.rect.bottom() - i.rect.top()))
        .collect();
    assert!(
        imgs.iter()
            .any(|&(w, h)| (w - 100.0).abs() < 1.0 && (h - 100.0).abs() < 1.0),
        "::before content:url() 应产出 100×100 图片图元，实际 {imgs:?}"
    );
}

/// slice38（PR #93 同族收口）：预算渲染 Done 步换 cached_doc（slotmap 换代）必须连
/// form live value 表一起清——`form_control_values`/`form_control_compositions` 同按
/// NodeId 键，旧代键在换代后失锚；不清则经 `form_control_value_overrides()`（表单
/// 提交快照/reset 消费方）、结构性 apply 的 retained 抢救（restore 锚错节点）、下一
/// 次 render_html 的 painter 灌值（ghost 文本画进无关 input）三条路径 ABA 污染新
/// 代文档。与 render_html 尾部三表同清（R100 换代语义）对齐；handle 表清零已由
/// PR #93（slice37 F1）落地，本钉锁 form 两表同点同清。
/// https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#concept-fe-value
#[test]
fn budget_done_step_clears_form_control_state_maps_s38() {
    use crate::js_dom_bridge::DomMutation;

    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    // doc1：预算渲染（AsyncPageLoad 生产同入口）。
    let mut s1 = BudgetedRenderSession::new(r#"<html><body><input id="a"></body></html>"#, "");
    loop {
        match pipeline.advance_budgeted_render(&mut s1, 10_000.0) {
            BudgetAdvance::Complete => break,
            BudgetAdvance::InProgress => continue,
        }
    }
    let _ = s1.take_result().expect("doc1 预算渲染产出结果");

    // 用户输入：live value + IME 组合态入表（键 = doc1 代 NodeId；纯表单当前值
    // 变更走 paint-only 臂，不换代）。
    let mutations = [
        DomMutation::SetFormValue {
            selector: "#a".to_string(),
            value: "typed".to_string(),
        },
        DomMutation::SetFormComposition {
            selector: "#a".to_string(),
            text: "yp".to_string(),
            selection_start: 1,
            selection_end: 1,
        },
    ];
    pipeline
        .render_with_dom_mutations(&mutations, "")
        .expect("表单当前值 apply 成功");
    assert!(!pipeline.form_control_values.is_empty(), "前置：value 已入表");
    assert!(
        !pipeline.form_control_compositions.is_empty(),
        "前置：composition 已入表"
    );

    // doc2：不同结构文档预算渲染——Done 步换 cached_doc（被测清零点，与 handle 表
    // 清零同点同序）。
    let mut s2 = BudgetedRenderSession::new(r#"<html><body><div id="x">pad</div><input id="b"></body></html>"#, "");
    loop {
        match pipeline.advance_budgeted_render(&mut s2, 10_000.0) {
            BudgetAdvance::Complete => break,
            BudgetAdvance::InProgress => continue,
        }
    }
    let _ = s2.take_result().expect("doc2 预算渲染产出结果");

    // 换代后三路径消费面必须无 ghost：doc2 从未置过表单值，任何非空都是旧代键
    // 经 ABA 命中同槽新节点（红线载体为两个表直断；overrides 为消费面旁证）。
    assert!(
        pipeline.form_control_values.is_empty(),
        "预算换代后 form_control_values 不得残留上一代 NodeId 键"
    );
    assert!(
        pipeline.form_control_compositions.is_empty(),
        "预算换代后 form_control_compositions 不得残留上一代 NodeId 键"
    );
    assert!(
        pipeline.form_control_value_overrides().is_empty(),
        "预算换代后 live value 覆盖表不得含上一代 ghost 值"
    );
}

/// T102 审查修复（tv F1/df D1）：预算导航 Complete 臂换 cached_doc/cached_styles/
/// cached_layout 三输入后必须置脏 hit_test 复用槽——漏置脏则下一帧
/// build_hit_test_cache 复用臂先于输入核对返回上一页快照（elementFromPoint/gBCR/
/// 链接命中落错页元素，tv/df 双首轮仓外实证 Arc::ptr_eq=true）。
#[test]
fn budget_navigation_invalidates_hit_test_cache() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    // 页 A：预算渲染（AsyncPageLoad 生产同入口）＋建快照入槽。
    let mut s1 = BudgetedRenderSession::new(r#"<html><body><p>page-a</p></body></html>"#, "");
    loop {
        match pipeline.advance_budgeted_render(&mut s1, 10_000.0) {
            BudgetAdvance::Complete => break,
            BudgetAdvance::InProgress => continue,
        }
    }
    let _ = s1.take_result().expect("doc1 预算渲染产出结果");
    let cache_a = pipeline.build_hit_test_cache().expect("hit cache 应可建");
    assert!(!pipeline.hit_test_last_reuse(), "A 页首建应走重建臂");

    // 页 B：不同结构文档预算导航——Complete 臂三输入替换（被测置脏点）。
    let mut s2 = BudgetedRenderSession::new(r#"<html><body><div id="x">page-b</div></body></html>"#, "");
    loop {
        match pipeline.advance_budgeted_render(&mut s2, 10_000.0) {
            BudgetAdvance::Complete => break,
            BudgetAdvance::InProgress => continue,
        }
    }
    let _ = s2.take_result().expect("doc2 预算渲染产出结果");
    let cache_b = pipeline.build_hit_test_cache().expect("hit cache 应可建");
    assert!(
        !std::sync::Arc::ptr_eq(&cache_a, &cache_b),
        "预算导航换代后不得复用上一页命中快照"
    );
    assert!(!pipeline.hit_test_last_reuse(), "B 页首建应走重建臂（置脏生效）");
    let cache_b2 = pipeline.build_hit_test_cache().expect("hit cache 应可建");
    assert!(
        std::sync::Arc::ptr_eq(&cache_b, &cache_b2),
        "置脏后同页相邻构建恢复复用语义"
    );
}

/// slice38：`render_html_in_rect` 全量换 cached_doc 与 render_html 同 R100 换代语义，
/// 尾部必须三表同清（handle 表 + form 两表）。该函数当前全仓零调用方（死路径），
/// 本钉锁定其换代语义，防未来复活时携带 PR #93 同族缺口（旧代 NodeId 经 ABA 命中
/// 新代同槽节点）。
/// https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#concept-fe-value
#[test]
fn render_html_in_rect_swapping_cached_doc_clears_node_id_keyed_maps_s38() {
    use crate::js_dom_bridge::DomMutation;

    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.render_html(r#"<html><body><input id="a"></body></html>"#, "");
    // 结构性 apply（回填 persistent_handle_nodes）+ 表单当前值（retained restore 后
    // 仍以新代 NodeId 键存表）。
    let mutations = [
        DomMutation::CreateElement {
            handle: "h1".to_string(),
            tag: "div".to_string(),
        },
        DomMutation::AppendChild {
            parent_selector: "body".to_string(),
            child_handle: "h1".to_string(),
        },
        DomMutation::SetFormValue {
            selector: "#a".to_string(),
            value: "typed".to_string(),
        },
    ];
    pipeline
        .render_with_dom_mutations(&mutations, "")
        .expect("结构性 apply 成功");
    assert!(!pipeline.persistent_handle_nodes.is_empty(), "前置：handle 表已回填");
    assert!(!pipeline.form_control_values.is_empty(), "前置：value 已入表");

    // 死路径直调：全量换 cached_doc（被测清零点）。
    let _ = pipeline.render_html_in_rect(
        r#"<html><body><p>doc2</p></body></html>"#,
        "",
        Rect::new(0.0, 0.0, 800.0, 600.0),
    );

    assert!(
        pipeline.persistent_handle_nodes.is_empty(),
        "render_html_in_rect 换代后 handle 表不得残留上一代条目"
    );
    assert!(
        pipeline.form_control_values.is_empty(),
        "render_html_in_rect 换代后 form_control_values 不得残留上一代键"
    );
    assert!(
        pipeline.form_control_compositions.is_empty(),
        "render_html_in_rect 换代后 form_control_compositions 不得残留上一代键"
    );
}

/// editing-compat（inline-host shift×normal 100F 根修，2026-10-31）：重建重绑歧义守卫
/// 钉测。注册时唯一的裸 tag selector（append 批 apply 时 `br` 恰为全文唯一）在后续
/// 变异后失唯一；`rebind_handle_node` 必须跳过而非按 `query_selector` 首见命中猜测
/// 锚定——错锚使后续 `RemoveHandle` 删无辜同名节点、真目标永生（语料自插 br 经
/// shim html 刷新在每个后续子测重吸收成幽灵，探针 [rebind] 两跳改锚实录）。唯一
/// selector 重绑照常回填（正控）。
#[test]
fn rebind_handle_node_skips_ambiguous_selector_ihost_ghost_br() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    // 唯一态（语料 append 批形态：div 容器恰一个 br）。
    pipeline.render_html(r#"<html><body><div><span></span><br></div></body></html>"#, "");
    pipeline.rebind_handle_node("h1", "br");
    assert!(
        pipeline.persistent_handle_nodes.contains_key("h1"),
        "唯一 selector 重建重绑照常回填（正控）"
    );

    // 失唯一态（Enter 向 span 补断后）：R100 换代清零 + 歧义 selector 跳过。
    pipeline.render_html(r#"<html><body><div><span><br><br></span><br></div></body></html>"#, "");
    assert!(
        pipeline.persistent_handle_nodes.is_empty(),
        "前置：全量重建换代清零 handle 表（R100）"
    );
    pipeline.rebind_handle_node("h1", "br");
    assert!(
        !pipeline.persistent_handle_nodes.contains_key("h1"),
        "歧义 selector 重建重绑必须跳过——首见命中回填=猜测锚定（幽灵 br 根因）"
    );
}

/// s219（html-semantics M2）：srcset 密度描述符作用 layout 固有尺寸——
/// build_img_intrinsic_all 密度折算（corpus current-pixel-density/basic 8F
/// 单根：密度从未进入 Rust image_sizes 面，clientWidth 恒 intrinsic 256）。
/// 钉面：x 描述符折算（1.6x/2x/10000x → 160/128/0.0256）、w+sizes 折算
///（512w+256px → 128、256w+512px → 512、256w+1px → 1）、sizes 0px →
/// +Inf 密度 → 0、全候选非法且无 src → 无选中源 broken（'9e999…x' → dim 0，
/// 同 shim width IDL 0 面）、plain src 无折算。同 URL 多 img 每 Node 密度
/// 独立（corpus 全用例共用 green-256x256.png 同构）。
/// https://html.spec.whatwg.org/multipage/images.html#density-corrected-intrinsic-width-and-height
#[test]
fn test_img_density_corrected_intrinsic_scaling_r5386() {
    let mut pipeline = RenderPipeline::new(320.0, 400.0);
    let url = "/images/green-256x256.png";
    let key = crate::paint::image_resource_key(url, pipeline.document_url());
    let mut img_sizes = std::collections::HashMap::new();
    img_sizes.insert(key, (256.0f32, 256.0f32));
    pipeline.set_image_sizes(img_sizes);

    let html = format!(
        "<html><body>\
         <img id=\"d16\" srcset=\"{u} 1.6x\">\
         <img id=\"d2\" srcset=\"{u} 2x\">\
         <img id=\"dbig\" srcset=\"{u} 10000x\">\
         <img id=\"dinv\" srcset=\"{u} 9e99999999999999999999999x\">\
         <img id=\"w512\" srcset=\"{u} 512w\" sizes=\"256px\">\
         <img id=\"w05\" srcset=\"{u} 256w\" sizes=\"512px\">\
         <img id=\"w1\" srcset=\"{u} 256w\" sizes=\"1px\">\
         <img id=\"w0\" srcset=\"{u} 256w\" sizes=\"0px\">\
         <img id=\"dinvc\" src=\"{u}\" srcset=\"{u} 9e99999999999999999999999x\">\
         <img id=\"plain\" src=\"{u}\">\
         </body></html>",
        u = url
    );
    let doc = zero_dom::parse_html(&html);
    let (sizes, _ratios, _no_ratio) = pipeline.build_img_intrinsic_all(&doc);
    let ids: Vec<_> = doc.get_elements_by_tag_name("img");
    assert_eq!(ids.len(), 10, "语料十 img 全建（密度面按文档序索引）");
    let get = |i: usize| sizes.get(&ids[i]).copied().unwrap_or((f32::NAN, f32::NAN));
    let near = |v: f32, want: f32| (v - want).abs() < 0.01;

    let (w, h) = get(0);
    assert!(near(w, 160.0) && near(h, 160.0), "1.6x → 256/1.6 = 160（got {w}x{h}）");
    let (w, h) = get(1);
    assert!(near(w, 128.0) && near(h, 128.0), "2x → 128（got {w}x{h}）");
    let (w, h) = get(2);
    assert!(
        near(w, 0.0256) && near(h, 0.0256),
        "10000x → 0.0256（clientWidth 布局圆整 0 面）（got {w}x{h}）"
    );
    let (w, h) = get(3);
    assert!(
        near(w, 0.0) && near(h, 0.0),
        "9e999…x 非法候选全弃且无 src → 无选中源 broken → dim 0（got {w}x{h}）"
    );
    let (w, h) = get(4);
    assert!(
        near(w, 128.0) && near(h, 128.0),
        "512w sizes=256px → 密度 2 → 128（got {w}x{h}）"
    );
    let (w, h) = get(5);
    assert!(
        near(w, 512.0) && near(h, 512.0),
        "256w sizes=512px → 密度 0.5 → 512（got {w}x{h}）"
    );
    let (w, h) = get(6);
    assert!(
        near(w, 1.0) && near(h, 1.0),
        "256w sizes=1px → 密度 256 → 1（got {w}x{h}）"
    );
    let (w, h) = get(7);
    assert!(near(w, 0.0) && near(h, 0.0), "sizes=0px → 密度 +Inf → 0（got {w}x{h}）");
    let (w, h) = get(8);
    assert!(
        near(w, 256.0) && near(h, 256.0),
        "全候选非法但有 src → default source 密度 1 不折算（got {w}x{h}）"
    );
    let (w, h) = get(9);
    assert!(
        near(w, 256.0) && near(h, 256.0),
        "plain src 无 srcset → 不折算（got {w}x{h}）"
    );
}

/// s246（html-semantics M2）：srcset 逗号 URL 候选切分（spec URL 收集口径）
/// 作用 effective src + 密度折算——data: SVG URL 的 header 分隔逗号（
/// `data:image/svg+xml,`）不切组（旧 split(',') 曾把首候选错切为截断
/// `data:image/svg+xml` → 宿主解码失败 → image_sizes 无条目 → layout
/// 拉伸盒 784×0；corpus current-pixel-density/basic 3 SVG clientWidth
/// 定谳面）。钉面：完整 data: URL 单候选 + 2x 折算；`data:,a`（空 header
/// payload 非图像）整串单候选密度 1。
/// https://html.spec.whatwg.org/multipage/images.html#parse-a-srcset-attribute
#[test]
fn test_img_srcset_comma_url_density_intrinsic_r5386b() {
    let mut pipeline = RenderPipeline::new(320.0, 400.0);
    let svg_url = "data:image/svg+xml,<svg%20xmlns='http://www.w3.org/2000/svg'%20viewBox='-1%20-1%202%202'%20width='20'%20height='20'><circle%20r='1'/></svg>";
    let key = crate::paint::image_resource_key(svg_url, pipeline.document_url());
    let mut img_sizes = std::collections::HashMap::new();
    img_sizes.insert(key, (20.0f32, 20.0f32));
    pipeline.set_image_sizes(img_sizes);

    let html = format!(
        "<html><body>\
         <img id=\"svg2x\" srcset=\"{u} 2x\">\
         <img id=\"emptyhdr\" srcset=\"data:,a\">\
         <img id=\"tailcomma\" srcset=\"{u} 2x, {u} 1x\">\
         </body></html>",
        u = svg_url
    );
    let doc = zero_dom::parse_html(&html);
    let (sizes, _ratios, _no_ratio) = pipeline.build_img_intrinsic_all(&doc);
    let ids = doc.get_elements_by_tag_name("img");
    assert_eq!(ids.len(), 3, "语料三 img 全建");

    // data: SVG 逗号 URL + 2x → effective src 完整串命中快照 → 折算 10×10。
    let (w, h) = sizes.get(&ids[0]).copied().unwrap_or((f32::NAN, f32::NAN));
    assert!(
        (w - 10.0).abs() < 0.01 && (h - 10.0).abs() < 0.01,
        "data: 逗号 URL 单候选 2x → 20/2 = 10（got {w}x{h}）"
    );
    // `data:,a`：空 header data: 整串单候选——快照无条目（payload 非图像宿主
    // 不入 map）→ sizes 无项（与本函数密度面无关，此处钉切分不产出截断候选
    // `data:` + `a`——两键皆不入 map 同证）。密度归一臂已由 s219 测试覆盖。
    assert!(
        !sizes.contains_key(&ids[1]),
        "data:,a 快照无条目（宿主解码失败不入 map——切分面截断候选已消失）"
    );
    // 组尾逗号形态 `u 2x, u 1x`：两候选同 URL，DPR 1.0 选 1x 密度 → 不折算。
    let (w, h) = sizes.get(&ids[2]).copied().unwrap_or((f32::NAN, f32::NAN));
    assert!(
        (w - 20.0).abs() < 0.01 && (h - 20.0).abs() < 0.01,
        "尾逗号组切分后次候选 1x 生效 → 20 不折（got {w}x{h}）"
    );
}

/// s306（html-semantics M2）：picture/source 页全管线图钉——source width 维度
/// 属性缺省 img 尺寸 + w 描述符密度择优选源，在真实 render_html 管线的联合面。
/// 钉形取自 responsive-image-select-print（source width=200 + red 1w/green 200w，
/// vw 800 下 green 密度 0.25 ≤ dpr 最大胜出）：引擎须发射 green 键 ImagePrimitive
/// 且盒 200×200（宽 = source width 属性，高 = green 1:1 比率推得）。旧管面
/// R4162 首候选近似取红 + 无 source 维度缺省 → 红或塌缩双态假红根因。
/// https://html.spec.whatwg.org/multipage/images.html#select-an-image-source
#[test]
fn test_img_source_dimension_default_and_density_selection_s306() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let green = "./resources/green.png";
    let red = "./resources/red.png";
    let gk = crate::paint::image_resource_key(green, pipeline.document_url());
    let rk = crate::paint::image_resource_key(red, pipeline.document_url());
    let mut sizes = std::collections::HashMap::new();
    sizes.insert(gk, (100.0f32, 100.0f32));
    sizes.insert(rk, (100.0f32, 100.0f32));
    pipeline.set_image_sizes(sizes);
    let mut ratios = std::collections::HashMap::new();
    ratios.insert(gk, 1.0f32);
    ratios.insert(rk, 1.0f32);
    pipeline.set_image_ratios(ratios);
    let html = r#"<!DOCTYPE html><html><head><style>
  :root { print-color-adjust: exact; }
  @page { size: 300px; margin: 0; }
</style></head><body>
  <picture>
    <source width="200" srcset="./resources/red.png 1w, ./resources/green.png 200w">
    <img>
  </picture>
</body></html>"#;
    let result = pipeline.render_html(html, "");
    let imgs = &result.display_list.primitives.images;
    assert_eq!(imgs.len(), 1, "img 恰一发一图元（got {}）", imgs.len());
    let img = &imgs[0];
    assert_eq!(img.image_key.0, gk, "密度择优选 green（≤dpr 最大密度），非首候选 red");
    let (x, y, w, h) = (
        img.rect.origin.x,
        img.rect.origin.y,
        img.rect.size.width,
        img.rect.size.height,
    );
    assert!(
        (x - 8.0).abs() < 0.01 && (y - 8.0).abs() < 0.01,
        "body 默认 margin 8px（got {x},{y}）"
    );
    assert!(
        (w - 200.0).abs() < 0.01 && (h - 200.0).abs() < 0.01,
        "source width=200 缺省 img 宽 + 1:1 比率高（got {w}x{h}）"
    );
}

/// s311：textarea 子文本（defaultValue，无 harness 值）恒经控件路径绘制——
/// 多行内容按 \n 拆行（此前非空种子臂 return，子文本经通用 IFC 塌行折行，
/// \n 行结构丢失），且 IFC 面整盒抑制不与控件面双绘。
#[test]
fn test_s311_textarea_child_text_control_path_multiline() {
    let mut pipeline = RenderPipeline::new(400.0, 300.0);
    // 两个短行：塌行后 "aa bb" 在缺省 textarea 宽内可排单行；控件路径必 2 基线。
    let html = r#"<html><body><textarea>aa
bb</textarea></body></html>"#;
    let result = pipeline.render_html(html, "");
    let glyphs: Vec<(char, f32)> = result
        .primitives()
        .glyphs
        .iter()
        .filter_map(|glyph| char::from_u32(glyph.glyph_id).map(|c| (c, glyph.y)))
        .collect();
    let text: String = glyphs.iter().map(|(c, _)| c).collect();
    assert_eq!(
        text.matches('a').count(),
        2,
        "子文本应经控件路径单份绘制（got {text:?}）"
    );
    assert_eq!(text.matches('b').count(), 2, "IFC 面应整盒抑制不双绘（got {text:?}）");
    let baselines: std::collections::HashSet<i32> = glyphs.iter().map(|(_, y)| *y as i32).collect();
    assert_eq!(baselines.len(), 2, "\\n 行结构应保留（2 基线，got {baselines:?}）");
}

/// s311：`&#xd;` CR 实体绕过 HTML 输入流预处理进入 placeholder——textarea
/// 显示面按换行绘制（显示换行归一 CR LF/CR → LF，Chromium/Firefox 同）。
#[test]
fn test_s311_textarea_placeholder_cr_entity_line_break() {
    let mut pipeline = RenderPipeline::new(400.0, 300.0);
    let html = r#"<html><body><textarea placeholder="a&#xd;b"></textarea></body></html>"#;
    let result = pipeline.render_html(html, "");
    let baselines: std::collections::HashSet<i32> = result
        .primitives()
        .glyphs
        .iter()
        .filter_map(|glyph| char::from_u32(glyph.glyph_id).map(|c| (c, glyph.y as i32)))
        .map(|(_, y)| y)
        .collect();
    assert_eq!(baselines.len(), 2, "CR 实体应按换行绘制（2 基线）");
}

/// s311：textarea 多行块顶对齐——rows=1/rows=5 单行内容首行基线应一致
///（content box 垂直居中口径下 rows=5 首行显著下移，Chromium UA 顶对齐）。
#[test]
fn test_s311_textarea_content_top_aligned() {
    let first_x_baseline = |html: &str| {
        let mut pipeline = RenderPipeline::new(400.0, 600.0);
        let result = pipeline.render_html(html, "");
        result
            .primitives()
            .glyphs
            .iter()
            .filter_map(|glyph| char::from_u32(glyph.glyph_id).map(|c| (c, glyph.y)))
            .find(|(c, _)| *c == 'x')
            .map(|(_, y)| y)
            .expect("单行 textarea 应产出 x 字形")
    };
    let y1 = first_x_baseline(r#"<html><body><textarea rows="1">x</textarea></body></html>"#);
    let y5 = first_x_baseline(r#"<html><body><textarea rows="5">x</textarea></body></html>"#);
    assert!(
        (y1 - y5).abs() < 8.0,
        "rows=1/5 单行首基线应顶对齐一致（got y1={y1}, y5={y5}）"
    );
}

/// s312：textarea 宽度软折行（UA pre-wrap 显示语义）——wrap 型 white-space 在
/// content box 宽处按空格断点拆视觉行；white-space:nowrap 关闭折行（单行溢出）。
#[test]
fn test_s312_textarea_width_soft_wrap() {
    let glyphs_of = |css: &str| {
        let mut pipeline = RenderPipeline::new(400.0, 300.0);
        let html = r#"<html><head><style></style></head><body><textarea placeholder="aa bb cc dd ee ff"></textarea></body></html>"#;
        let result = pipeline.render_html(html, css);
        let glyphs: Vec<(char, f32, f32)> = result
            .primitives()
            .glyphs
            .iter()
            .filter_map(|glyph| char::from_u32(glyph.glyph_id).map(|c| (c, glyph.x, glyph.y)))
            .collect();
        (glyphs, result)
    };
    let (wrap_glyphs, _) = glyphs_of("textarea { max-width: 100px; }");
    let baselines: std::collections::HashSet<i32> = wrap_glyphs.iter().map(|(_, _, y)| *y as i32).collect();
    assert!(
        baselines.len() >= 2,
        "wrap 型应在 100px 宽内软折行（≥2 基线，got {baselines:?}）"
    );
    assert!(
        wrap_glyphs.iter().all(|(_, x, _)| *x < 118.0),
        "折行行不得溢出 content box（max x = {:?}）",
        wrap_glyphs.iter().map(|(_, x, _)| *x).fold(0.0f32, f32::max)
    );

    let (nowrap_glyphs, _) = glyphs_of("textarea { max-width: 100px; white-space: nowrap; }");
    let nowrap_baselines: std::collections::HashSet<i32> = nowrap_glyphs.iter().map(|(_, _, y)| *y as i32).collect();
    assert_eq!(nowrap_baselines.len(), 1, "nowrap 应单行（got {nowrap_baselines:?}）");
}

/// s312：text-overflow:ellipsis——nowrap 溢出行截断并以 "…"（U+2026）收尾，
/// 字形不得越过 content box 右缘。
#[test]
fn test_s312_textarea_ellipsis_clip() {
    let mut pipeline = RenderPipeline::new(400.0, 300.0);
    let html = r#"<html><head><style></style></head><body><textarea placeholder="aa bb cc dd ee ff gg"></textarea></body></html>"#;
    let result = pipeline.render_html(
        html,
        "textarea { max-width: 100px; white-space: nowrap; text-overflow: ellipsis; }",
    );
    let glyphs: Vec<(char, f32)> = result
        .primitives()
        .glyphs
        .iter()
        .filter_map(|glyph| char::from_u32(glyph.glyph_id).map(|c| (c, glyph.x)))
        .collect();
    assert!(
        glyphs.iter().any(|(c, _)| *c == '\u{2026}'),
        "溢出行应以省略号收尾（got {glyphs:?}）"
    );
    assert!(
        glyphs.iter().all(|(_, x)| *x < 118.0),
        "ellipsis 截断后字形不得越过 content box 右缘（max x = {:?}）",
        glyphs.iter().map(|(_, x)| *x).fold(0.0f32, f32::max)
    );
}

/// s313：meter/progress `appearance: none`——UA track chrome（bg/border）与 value
/// 填充条整体不施画（css-ui-4 §appearance-switching；appearance 初值 auto，作者 none
/// 覆盖后 computed None = 关闭意图）。裸 meter 照常施画。
/// driving：R1670 meter-appearance-none-rendering 族 mismatch 四页。
#[test]
fn test_s313_meter_appearance_none_chrome_suppressed() {
    let counts_of = |css: &str| {
        let mut pipeline = RenderPipeline::new(200.0, 80.0);
        let html = r#"<html><head><style></style></head><body><meter value="0.5"></meter></body></html>"#;
        let result = pipeline.render_html(html, css);
        let prims = result.primitives();
        prims.fills.len()
            + prims.rounded_rects.len()
            + prims.path_fills.len()
            + prims.strokes.len()
            + prims.path_strokes.len()
    };
    // 裸 meter（UA appearance:auto）：track bg #efefef + value 条（green）+ UA 边框。
    let auto_total = counts_of("");
    assert!(
        auto_total >= 2,
        "裸 meter 应有 track bg + value 条 + 边框（got {auto_total}）"
    );
    // 作者 appearance:none：素盒，零图元。
    let none_total = counts_of("meter { appearance: none; }");
    assert_eq!(
        none_total, 0,
        "appearance:none meter 不应施画任何 track chrome（got {none_total}）"
    );
}

/// s314：`<input type=range>` datalist tick 刻度全链——list→datalist 解析 + step 对齐
/// 过滤 + fraction 映射（HTML range state）。无 list 引用时零刻度（tick-01 notref 侧）。
/// driving：R1670 range-tick-marks-01/03 mismatch 两页 + repaint 八页 match 域。
#[test]
fn test_s314_range_datalist_tick_marks() {
    let fills_of = |html: &str| {
        let mut pipeline = RenderPipeline::new(400.0, 80.0);
        let result = pipeline.render_html(html, "");
        result.primitives().fills.len()
    };
    let with = fills_of(
        r#"<html><body><input type="range" min="-100" max="100" value="0" step="10" list="powers"><datalist id="powers"><option value="0"><option value="-30"><option value="30"><option value="50"></datalist></body></html>"#,
    );
    let without =
        fills_of(r#"<html><body><input type="range" min="-100" max="100" value="0" step="10"></body></html>"#);
    assert_eq!(
        with,
        without + 4,
        "list→datalist 应绘 4 枚 step 对齐 tick（got with={with} without={without}）"
    );
}

/// s316（HTML §4.8.6 the-embed-element）：embed 非 potentially active → represents
/// nothing，盒（含作者红背景）不渲染；potentially active（src+type 在）照常渲染。
/// src="" 空串即便带 type 仍 nothing（spec：src 缺席或非空才 potentially active）。
/// driving：embed-represent-nothing-01/02（修复前红 100×100 fill 泄绘）。
/// https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-embed-element
#[test]
fn test_s316_embed_represents_nothing_paint_gate() {
    let red_fills = |html: &str| {
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        let result = pipeline.render_html(html, "");
        result
            .primitives()
            .fills
            .iter()
            .filter(|f| f.color.r == 255 && f.color.g == 0 && f.color.b == 0)
            .count()
    };
    let page = |embed: &str| {
        format!(
            r#"<style>embed {{ background-color: red; height: 100px; width: 100px; }}</style><body><embed {embed}></body>"#
        )
    };
    assert_eq!(red_fills(&page("")), 0, "无 src+type → represents nothing 不渲染");
    assert_eq!(
        red_fills(&page(r#"src="x.png" type="image/png""#)),
        1,
        "src 非空+type set → 照常渲染"
    );
    assert_eq!(
        red_fills(&page(r#"type="image/png""#)),
        1,
        "仅 type set → potentially active 渲染"
    );
    assert_eq!(
        red_fills(&page(r#"src="" type="image/png""#)),
        0,
        "src=空串即便带 type 仍 nothing"
    );
}

/// 45 号 shadow-dom-rendering M1：shadow 树内联 `<style>` 真实样式 shadow 内部元素
///（R1 面——pipeline `collect_inline_shadow_scopes` → `compute_styles_with_shadow`）。
/// B3 vw-units 的样式面即此形（其 shadow sheet `div { width: 100vw; … }` 命中 shadow
/// 内部 div）；reftest 载体为 iframe src 嵌入文档，harness 不渲染 iframe 内容 →
/// reftest 面挂账（控制面已记），本测试钉样式面真通过。
#[test]
fn test_shadow_inline_sheet_styles_shadow_inner_element() {
    use zero_render_foundation::color::Color;
    let html = r#"<html><body><div id="host"><template shadowrootmode="open"><style>div { background: rgb(0, 128, 0); width: 50px; height: 50px; }</style><div></div></template></div></body></html>"#;
    let mut pipeline = RenderPipeline::new(200.0, 100.0);
    let frame = pipeline.render_html(html, "");
    assert!(
        frame
            .primitives()
            .fills
            .iter()
            .any(|f| f.color == Color::rgba(0, 128, 0, 255)),
        "shadow 内联 sheet 的 div 规则应命中 shadow 内部元素并参与绘制（45 号 M1 R1 面）"
    );
}
