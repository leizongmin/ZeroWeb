//! R6919 钉测：flex 容器含 in-flow 兄弟时 abspos 子静态位勘形刀（混合子域）。
//! 语料 css-flexbox-1/abspos/position-absolute-002.html（9 容器域，容器 2..9 全 8
//! 失败形）。css-flexbox-1 §4.1 唯一 flex item 求位 × CSS2 §10.3.7 块流静态位分域：
//! 1. flex 容器的 abspos 子静态位＝「唯一 flex item」位，不落「前 in-flow 兄弟
//!    margin-box 底」块流槽位（R4017 `fix_abspos_static_position_y` 对 flex 容器
//!    豁免——旧值实证：容器 2..9 offsetTop got 60/60/20/100/…＝前兄弟主轴末端）；
//! 2. flex 容器 abspos 子 auto margin 按 0，不吸收剩余空间（CSS2 §10.3.7 inset
//!    全 auto → auto margins 置 0；flex-abspos-staticpos-margin-001..003 语料
//!    「"auto" margin should be treated as 0」注释同证）。
//! 容器 100×100 无 border/padding，坐标即内容盒原点偏移（探针实测形）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;

fn layout(html: &str, css: &str) -> (zero_dom::Document, crate::engine::LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    (doc, result)
}

fn find_box(root: &LayoutBox, node_id: zero_dom::NodeId) -> Option<&LayoutBox> {
    let mut stack = vec![root];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(node_id) {
            return Some(b);
        }
        stack.extend(b.children.iter());
    }
    None
}

/// 取 `id` 盒的 (x, y, width, height)。
fn box_xywh(
    doc: &zero_dom::Document,
    result: &crate::engine::LayoutResult,
    id: &str,
    what: &str,
) -> (f32, f32, f32, f32) {
    let node = doc
        .get_element_by_id(id)
        .unwrap_or_else(|| panic!("{what}: #{id} 应存在"));
    let b = find_box(&result.root, node).unwrap_or_else(|| panic!("{what}: #{id} 盒应存在"));
    (b.x, b.y, b.width, b.height)
}

/// 断言 `id` 盒位于 (want_x, want_y)。
fn assert_xy(
    doc: &zero_dom::Document,
    result: &crate::engine::LayoutResult,
    id: &str,
    want_x: f32,
    want_y: f32,
    what: &str,
) {
    let (x, y, _, _) = box_xywh(doc, result, id, what);
    assert!(
        (x - want_x).abs() < 0.5 && (y - want_y).abs() < 0.5,
        "{what}: #{id} 期望 ({want_x},{want_y})，实际 ({x},{y})"
    );
}

/// 断言 `id` 盒位于 (want_x, want_y) 且尺寸 (want_w, want_h)。
#[allow(clippy::too_many_arguments)]
fn assert_xywh(
    doc: &zero_dom::Document,
    result: &crate::engine::LayoutResult,
    id: &str,
    want_x: f32,
    want_y: f32,
    want_w: f32,
    want_h: f32,
    what: &str,
) {
    let (x, y, w, h) = box_xywh(doc, result, id, what);
    assert!(
        (x - want_x).abs() < 0.5 && (y - want_y).abs() < 0.5 && (w - want_w).abs() < 0.5 && (h - want_h).abs() < 0.5,
        "{what}: #{id} 期望 ({want_x},{want_y},{want_w}x{want_h})，实际 ({x},{y},{w}x{h})"
    );
}

/// 容器 2 形：`align-items:center` 四子（流/abs/流/abs+insets）——abs 静态位＝
/// 唯一 item 居中位 (0,40)，不落 f1 margin-box 底（旧 got (0,60)）。
#[test]
fn r6919_c2_center_four_children() {
    let html = r#"<html><head></head><body>
<div class="c"><div id="f1"></div><div id="a1" class="abs"></div><div id="f2"></div><div id="a2" class="abs ai"></div></div>
</body></html>"#;
    let css = "body { margin: 0; } \
         .c { display: flex; position: relative; align-items: center; width: 100px; height: 100px; } \
         .c > div { width: 20px; height: 20px; flex: none; } \
         .abs { position: absolute; } \
         .ai { top: 5px; left: 5px; }";
    let (doc, result) = layout(html, css);
    assert_xy(&doc, &result, "f1", 0.0, 40.0, "c2");
    assert_xy(&doc, &result, "a1", 0.0, 40.0, "c2");
    assert_xy(&doc, &result, "f2", 20.0, 40.0, "c2");
    assert_xy(&doc, &result, "a2", 5.0, 5.0, "c2");
}

/// 容器 4 形：`flex-direction:column; direction:rtl`——唯一 item 静态位＝行内
/// 反转起点（右缘 x=80、块起点 y=0），不落 f1 块轴末端（旧 got (80,20)）。
#[test]
fn r6919_c4_column_rtl() {
    let html = r#"<html><head></head><body>
<div class="c"><div id="f1"></div><div id="a1" class="abs"></div><div id="f2"></div><div id="a2" class="abs ai"></div></div>
</body></html>"#;
    let css = "body { margin: 0; } \
         .c { display: flex; position: relative; flex-direction: column; direction: rtl; width: 100px; height: 100px; } \
         .c > div { width: 20px; height: 20px; flex: none; } \
         .abs { position: absolute; } \
         .ai { top: 5px; left: 5px; }";
    let (doc, result) = layout(html, css);
    assert_xy(&doc, &result, "a1", 80.0, 0.0, "c4");
    assert_xy(&doc, &result, "a2", 5.0, 5.0, "c4");
}

/// 容器 5 形：`flex-wrap:wrap-reverse`——唯一 item 行落反转交叉起点＝容器
/// cross end（y=80），不落首行流子 margin-box 底（旧 got (0,100)）。
#[test]
fn r6919_c5_wrap_reverse() {
    let html = r#"<html><head></head><body>
<div class="c"><div id="f1" style="width:90px"></div><div id="a1" class="abs"></div><div id="f2"></div><div id="a2" class="abs"></div><div id="f3"></div><div id="a3" class="abs"></div><div id="a4" class="abs ai"></div></div>
</body></html>"#;
    let css = "body { margin: 0; } \
         .c { display: flex; position: relative; flex-wrap: wrap-reverse; width: 100px; height: 100px; } \
         .c > div { width: 20px; height: 20px; flex: none; } \
         .abs { position: absolute; } \
         .ai { top: 5px; left: 5px; }";
    let (doc, result) = layout(html, css);
    assert_xy(&doc, &result, "f1", 0.0, 80.0, "c5");
    assert_xy(&doc, &result, "f2", 0.0, 30.0, "c5");
    assert_xy(&doc, &result, "f3", 20.0, 30.0, "c5");
    assert_xy(&doc, &result, "a1", 0.0, 80.0, "c5");
    assert_xy(&doc, &result, "a2", 0.0, 80.0, "c5");
    assert_xy(&doc, &result, "a3", 0.0, 80.0, "c5");
    assert_xy(&doc, &result, "a4", 5.0, 5.0, "c5");
}

/// 容器 6 形：子 `margin:auto`——流内子吸收空间居中 (40,40)；abspos 子 auto
/// margin 按 0（CSS2 §10.3.7 inset 全 auto 特例），静态位＝(0,0)；带 inset 子
/// (top:5;left:5) 不被 auto margin 推移＝(5,5)（旧 taffy 吸收 got (40,60)/(45,?)）。
#[test]
fn r6919_c6_margin_auto_not_absorbed() {
    let html = r#"<html><head></head><body>
<div class="c"><div id="f1" class="ma"></div><div id="a1" class="abs ma"></div><div id="a2" class="abs ma"></div><div id="a3" class="abs ma ai"></div></div>
</body></html>"#;
    let css = "body { margin: 0; } \
         .c { display: flex; position: relative; width: 100px; height: 100px; } \
         .c > div { width: 20px; height: 20px; flex: none; } \
         .abs { position: absolute; } \
         .ma { margin: auto; } \
         .ai { top: 5px; left: 5px; }";
    let (doc, result) = layout(html, css);
    assert_xy(&doc, &result, "f1", 40.0, 40.0, "c6");
    assert_xy(&doc, &result, "a1", 0.0, 0.0, "c6");
    assert_xy(&doc, &result, "a2", 0.0, 0.0, "c6");
    assert_xy(&doc, &result, "a3", 5.0, 5.0, "c6");
}

/// 容器 7 形：`align-items:stretch`——abspos 子不参与 stretch（css-flexbox-1
/// §4.1 Example 3），height:auto 高 0、静态位 y=0（旧 got (0,100)＝f1 stretch
/// 后 margin-box 底）。
#[test]
fn r6919_c7_stretch_not_applied_to_abspos() {
    let html = r#"<html><head></head><body>
<div class="c"><div id="f1" class="ha"></div><div id="a1" class="abs ha"></div><div id="a2" class="abs ha ai"></div></div>
</body></html>"#;
    let css = "body { margin: 0; } \
         .c { display: flex; position: relative; align-items: stretch; width: 100px; height: 100px; } \
         .c > div { width: 20px; flex: none; } \
         .abs { position: absolute; } \
         .ha { height: auto; } \
         .ai { top: 5px; left: 5px; }";
    let (doc, result) = layout(html, css);
    assert_xywh(&doc, &result, "f1", 0.0, 0.0, 20.0, 100.0, "c7");
    assert_xywh(&doc, &result, "a1", 0.0, 0.0, 20.0, 0.0, "c7");
    assert_xywh(&doc, &result, "a2", 5.0, 5.0, 20.0, 0.0, "c7");
}

/// 容器 8 形：`flex-wrap:wrap`——abs 子静态位恒内容盒起点 (0,0)（唯一 item 单行
/// flex-start），不随流换行槽位延续（旧 got (0,20)/(0,70)/(0,70)）。
#[test]
fn r6919_c8_wrap_static_pos_content_start() {
    let html = r#"<html><head></head><body>
<div class="c"><div id="f1" style="width:100px"></div><div id="a1" class="abs"></div><div id="f2" style="width:50px"></div><div id="a2" class="abs"></div><div id="f3" style="width:50px"></div><div id="a3" class="abs"></div></div>
</body></html>"#;
    let css = "body { margin: 0; } \
         .c { display: flex; position: relative; flex-wrap: wrap; width: 100px; height: 100px; } \
         .c > div { height: 20px; flex: none; } \
         .abs { position: absolute; }";
    let (doc, result) = layout(html, css);
    assert_xy(&doc, &result, "f1", 0.0, 0.0, "c8");
    assert_xy(&doc, &result, "f2", 0.0, 50.0, "c8");
    assert_xy(&doc, &result, "f3", 50.0, 50.0, "c8");
    assert_xy(&doc, &result, "a1", 0.0, 0.0, "c8");
    assert_xy(&doc, &result, "a2", 0.0, 0.0, "c8");
    assert_xy(&doc, &result, "a3", 0.0, 0.0, "c8");
}

/// 容器 9 形：`flex-wrap:wrap; align-items:flex-end`——唯一 item 静态位按实际
/// align-items＝容器 cross end−子高（y=80），不落首行流子 margin-box 底（旧 got 50）。
#[test]
fn r6919_c9_wrap_flex_end() {
    let html = r#"<html><head></head><body>
<div class="c"><div id="f1" style="width:100px"></div><div id="a1" class="abs"></div><div id="f2" style="width:50px"></div><div id="a2" class="abs"></div><div id="f3" style="width:50px"></div><div id="a3" class="abs"></div></div>
</body></html>"#;
    let css = "body { margin: 0; } \
         .c { display: flex; position: relative; flex-wrap: wrap; align-items: flex-end; width: 100px; height: 100px; } \
         .c > div { height: 20px; flex: none; } \
         .abs { position: absolute; }";
    let (doc, result) = layout(html, css);
    assert_xy(&doc, &result, "f1", 0.0, 30.0, "c9");
    assert_xy(&doc, &result, "f2", 0.0, 80.0, "c9");
    assert_xy(&doc, &result, "f3", 50.0, 80.0, "c9");
    assert_xy(&doc, &result, "a1", 0.0, 80.0, "c9");
    assert_xy(&doc, &result, "a2", 0.0, 80.0, "c9");
    assert_xy(&doc, &result, "a3", 0.0, 80.0, "c9");
}
