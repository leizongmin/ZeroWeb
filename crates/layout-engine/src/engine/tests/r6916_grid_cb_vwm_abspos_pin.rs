//! R6916 探针钉测：012 形（CB=grid 包裹竖排 flex 容器）abspos 子静态位。
//! 语料 position-absolute-012 收割表（Firefox，flex-direction 类无 CSS 规则
//! ⇒ 全 row）：主轴=行内轴（物理垂直，jc 驱动 y、direction:rtl 反转），
//! 交叉=块轴（物理水平，ai 驱动 x；vrl 块起点=右缘、vlr=左缘）。
//! 16 组合期望值取自页面数组 key 33-40（vrl）/65-72（vlr）。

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

fn box_pos(result: &crate::engine::LayoutResult, doc: &zero_dom::Document, id: &str) -> Option<(f32, f32)> {
    let node = doc.get_element_by_id(id)?;
    find_box(&result.root, node).map(|b| (b.x, b.y))
}

fn assert_pos_grid(wm: &str, dir: &str, jc: &str, ai: &str, want_x: f32, want_y: f32, what: &str) {
    assert_pos_grid_wrap(wm, dir, jc, ai, "nowrap", want_x, want_y, what);
}

#[allow(clippy::too_many_arguments)]
fn assert_pos_grid_wrap(wm: &str, dir: &str, jc: &str, ai: &str, wrap: &str, want_x: f32, want_y: f32, what: &str) {
    let html = r#"<html><head></head><body>
<div id="grid"><div id="flex"><div id="a"></div></div></div>
</body></html>"#;
    let css = format!(
        "body {{ margin: 0; }}\n#grid {{ display: grid; position: relative; }}\n#flex {{ display: flex; width: 100px; height: 100px; writing-mode: {wm}; direction: {dir}; justify-content: {jc}; align-items: {ai}; flex-wrap: {wrap}; }}\n#a {{ position: absolute; width: 50px; height: 50px; }}"
    );
    let (doc, result) = layout(html, &css);
    let (x, y) = box_pos(&result, &doc, "a").unwrap_or_else(|| panic!("{what}: abspos 子盒应存在"));
    assert!(
        (x - want_x).abs() < 0.5 && (y - want_y).abs() < 0.5,
        "{what}: 期望 ({want_x},{want_y})，实际 ({x},{y})"
    );
}

// vrl ltr（R6916 前后不变域，基线）
#[test]
fn r6916_vrl_ltr_fs_fs() {
    assert_pos_grid(
        "vertical-rl",
        "ltr",
        "flex-start",
        "flex-start",
        50.0,
        0.0,
        "vrl ltr fs/fs",
    );
}
#[test]
fn r6916_vrl_ltr_fs_fe() {
    assert_pos_grid(
        "vertical-rl",
        "ltr",
        "flex-start",
        "flex-end",
        0.0,
        0.0,
        "vrl ltr fs/fe",
    );
}
#[test]
fn r6916_vrl_ltr_fe_fs() {
    assert_pos_grid(
        "vertical-rl",
        "ltr",
        "flex-end",
        "flex-start",
        50.0,
        50.0,
        "vrl ltr fe/fs",
    );
}
#[test]
fn r6916_vrl_ltr_fe_fe() {
    assert_pos_grid("vertical-rl", "ltr", "flex-end", "flex-end", 0.0, 50.0, "vrl ltr fe/fe");
}
// vrl rtl（R6916 电池 F2P 域）
#[test]
fn r6916_vrl_rtl_fs_fs() {
    assert_pos_grid(
        "vertical-rl",
        "rtl",
        "flex-start",
        "flex-start",
        50.0,
        50.0,
        "vrl rtl fs/fs",
    );
}
#[test]
fn r6916_vrl_rtl_fs_fe() {
    assert_pos_grid(
        "vertical-rl",
        "rtl",
        "flex-start",
        "flex-end",
        0.0,
        50.0,
        "vrl rtl fs/fe",
    );
}
#[test]
fn r6916_vrl_rtl_fe_fs() {
    assert_pos_grid(
        "vertical-rl",
        "rtl",
        "flex-end",
        "flex-start",
        50.0,
        0.0,
        "vrl rtl fe/fs",
    );
}
#[test]
fn r6916_vrl_rtl_fe_fe() {
    assert_pos_grid("vertical-rl", "rtl", "flex-end", "flex-end", 0.0, 0.0, "vrl rtl fe/fe");
}
// vlr ltr（不变域，基线）
#[test]
fn r6916_vlr_ltr_fs_fs() {
    assert_pos_grid(
        "vertical-lr",
        "ltr",
        "flex-start",
        "flex-start",
        0.0,
        0.0,
        "vlr ltr fs/fs",
    );
}
#[test]
fn r6916_vlr_ltr_fs_fe() {
    assert_pos_grid(
        "vertical-lr",
        "ltr",
        "flex-start",
        "flex-end",
        50.0,
        0.0,
        "vlr ltr fs/fe",
    );
}
#[test]
fn r6916_vlr_ltr_fe_fs() {
    assert_pos_grid(
        "vertical-lr",
        "ltr",
        "flex-end",
        "flex-start",
        0.0,
        50.0,
        "vlr ltr fe/fs",
    );
}
#[test]
fn r6916_vlr_ltr_fe_fe() {
    assert_pos_grid(
        "vertical-lr",
        "ltr",
        "flex-end",
        "flex-end",
        50.0,
        50.0,
        "vlr ltr fe/fe",
    );
}
// vlr rtl（R6916 电池 P2F 域）
#[test]
fn r6916_vlr_rtl_fs_fs() {
    assert_pos_grid(
        "vertical-lr",
        "rtl",
        "flex-start",
        "flex-start",
        0.0,
        50.0,
        "vlr rtl fs/fs",
    );
}
#[test]
fn r6916_vlr_rtl_fs_fe() {
    assert_pos_grid(
        "vertical-lr",
        "rtl",
        "flex-start",
        "flex-end",
        50.0,
        50.0,
        "vlr rtl fs/fe",
    );
}
#[test]
fn r6916_vlr_rtl_fe_fs() {
    assert_pos_grid(
        "vertical-lr",
        "rtl",
        "flex-end",
        "flex-start",
        0.0,
        0.0,
        "vlr rtl fe/fs",
    );
}
#[test]
fn r6916_vlr_rtl_fe_fe() {
    assert_pos_grid("vertical-lr", "rtl", "flex-end", "flex-end", 50.0, 0.0, "vlr rtl fe/fe");
}
// wrap-reverse（R6916 交叉轴翻转臂；期望值=语料 013 wrap-reverse 带收割表模型）
#[test]
fn r6916_vrl_ltr_fs_fs_wrapreverse() {
    assert_pos_grid_wrap(
        "vertical-rl",
        "ltr",
        "flex-start",
        "flex-start",
        "wrap-reverse",
        0.0,
        0.0,
        "vrl ltr fs/fs wrap-reverse",
    );
}
#[test]
fn r6916_vrl_ltr_fs_fe_wrapreverse() {
    assert_pos_grid_wrap(
        "vertical-rl",
        "ltr",
        "flex-start",
        "flex-end",
        "wrap-reverse",
        50.0,
        0.0,
        "vrl ltr fs/fe wrap-reverse",
    );
}
#[test]
fn r6916_vrl_rtl_fs_fs_wrapreverse() {
    assert_pos_grid_wrap(
        "vertical-rl",
        "rtl",
        "flex-start",
        "flex-start",
        "wrap-reverse",
        0.0,
        50.0,
        "vrl rtl fs/fs wrap-reverse",
    );
}
#[test]
fn r6916_vrl_rtl_fs_fe_wrapreverse() {
    assert_pos_grid_wrap(
        "vertical-rl",
        "rtl",
        "flex-start",
        "flex-end",
        "wrap-reverse",
        50.0,
        50.0,
        "vrl rtl fs/fe wrap-reverse",
    );
}
#[test]
fn r6916_vlr_ltr_fs_fs_wrapreverse() {
    assert_pos_grid_wrap(
        "vertical-lr",
        "ltr",
        "flex-start",
        "flex-start",
        "wrap-reverse",
        50.0,
        0.0,
        "vlr ltr fs/fs wrap-reverse",
    );
}
#[test]
fn r6916_vlr_ltr_fs_fe_wrapreverse() {
    assert_pos_grid_wrap(
        "vertical-lr",
        "ltr",
        "flex-start",
        "flex-end",
        "wrap-reverse",
        0.0,
        0.0,
        "vlr ltr fs/fe wrap-reverse",
    );
}
#[test]
fn r6916_vlr_rtl_fs_fs_wrapreverse() {
    assert_pos_grid_wrap(
        "vertical-lr",
        "rtl",
        "flex-start",
        "flex-start",
        "wrap-reverse",
        50.0,
        50.0,
        "vlr rtl fs/fs wrap-reverse",
    );
}
#[test]
fn r6916_vlr_rtl_fs_fe_wrapreverse() {
    assert_pos_grid_wrap(
        "vertical-lr",
        "rtl",
        "flex-start",
        "flex-end",
        "wrap-reverse",
        0.0,
        50.0,
        "vlr rtl fs/fe wrap-reverse",
    );
}
