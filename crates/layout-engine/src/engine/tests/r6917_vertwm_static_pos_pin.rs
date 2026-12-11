//! R6917 钉测：vertWM 形（CB=flex 容器本体，vertical-rl，带 border/padding）
//! abspos 全 auto inset 子静态位。语料 flex-abspos-staticpos-{align-self,
//! justify-content}-vertWM-001..004（css-flexbox-1 §4.1 唯一 item；css-align-3
//! §5.3 last baseline 回退 self-end；css-flexbox-1 §9.2 space-around/evenly
//! 单 item 收缩 center）。
//! 页面期望换算：data-offset-x = offsetLeft = child.x + padding_left（R1398
//! 剥 border 后 content-frame 终值），容器 content 16×10（big）/4×2（small）、
//! border 1px、padding 1px 2px、子 8×6 ⇒ big offsetLeft−2、small offsetLeft+2。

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

/// 页面 vertWM 形：flex 容器本体 position:relative（CB），带 border+padding
///（隔离 R1398 边框补偿域）；`cw×ch` 为容器 content 尺寸（big 16×10／small 4×2）。
#[allow(clippy::too_many_arguments)]
fn assert_vertwm(wm: &str, flow: &str, jc: &str, ai: &str, cw: f32, ch: f32, want_x: f32, want_y: f32, what: &str) {
    let html = r#"<html><head></head><body>
<div id="c"><div id="a"></div></div>
</body></html>"#;
    let css = format!(
        "body {{ margin: 0; }}\n#c {{ display: flex; position: relative; flex-flow: {flow}; writing-mode: {wm}; justify-content: {jc}; align-items: {ai}; padding: 1px 2px; border: 1px solid black; width: {cw}px; height: {ch}px; }}\n#a {{ position: absolute; width: 8px; height: 6px; }}"
    );
    let (doc, result) = layout(html, &css);
    let node = doc
        .get_element_by_id("a")
        .unwrap_or_else(|| panic!("{what}: 子元素应存在"));
    let b = find_box(&result.root, node).unwrap_or_else(|| panic!("{what}: 子盒应存在"));
    assert!(
        (b.x - want_x).abs() < 0.5 && (b.y - want_y).abs() < 0.5,
        "{what}: 期望 ({want_x},{want_y})，实际 ({},{})",
        b.x,
        b.y
    );
}

// vertWM-001：row + vertical-rl（主轴=物理垂直、交叉=水平 rl 右→左）
#[test]
fn r6917_vrl_row_auto_start() {
    // auto→容器 normal→start＝cross-start（右缘）：x=16−8=8、y=0
    assert_vertwm(
        "vertical-rl",
        "row",
        "normal",
        "auto",
        16.0,
        10.0,
        8.0,
        0.0,
        "row auto big",
    );
}
#[test]
fn r6917_vrl_row_auto_small_overflow() {
    // small content 4×2、子 8 宽溢出：start 右锚 x=4−8=−4（页 data-offset-x=−2）
    assert_vertwm(
        "vertical-rl",
        "row",
        "normal",
        "auto",
        4.0,
        2.0,
        -4.0,
        0.0,
        "row auto small",
    );
}
#[test]
fn r6917_vrl_row_align_self_center() {
    // align-self 覆盖容器：center x=(16−8)/2=4
    assert_vertwm(
        "vertical-rl",
        "row",
        "normal",
        "center",
        16.0,
        10.0,
        4.0,
        0.0,
        "row center",
    );
}
#[test]
fn r6917_vrl_row_center_small_overflow() {
    assert_vertwm(
        "vertical-rl",
        "row",
        "normal",
        "center",
        4.0,
        2.0,
        -2.0,
        0.0,
        "row center small",
    );
}
#[test]
fn r6917_vrl_row_align_self_end() {
    assert_vertwm("vertical-rl", "row", "normal", "end", 16.0, 10.0, 0.0, 0.0, "row end");
}
#[test]
fn r6917_vrl_row_align_self_flex_end() {
    assert_vertwm(
        "vertical-rl",
        "row",
        "normal",
        "flex-end",
        16.0,
        10.0,
        0.0,
        0.0,
        "row flex-end",
    );
}
#[test]
fn r6917_vrl_row_align_self_baseline() {
    // css-align §5.3：baseline 静态位回退 start
    assert_vertwm(
        "vertical-rl",
        "row",
        "normal",
        "baseline",
        16.0,
        10.0,
        8.0,
        0.0,
        "row baseline",
    );
}
#[test]
fn r6917_vrl_row_align_self_last_baseline() {
    // last baseline 回退 self-end（vertWM-001 data-offset-x=2 ⇒ x=0）
    assert_vertwm(
        "vertical-rl",
        "row",
        "normal",
        "last baseline",
        16.0,
        10.0,
        0.0,
        0.0,
        "row last baseline",
    );
}

// vertWM-003：column + vertical-rl（主轴=水平 rl、交叉=行内垂直；align-self 驱动 y）
#[test]
fn r6917_vrl_col_auto() {
    // 主轴 column=块轴 rl 起点＝右缘 x=8；交叉行内 ltr 起点＝顶 y=0
    assert_vertwm(
        "vertical-rl",
        "column",
        "normal",
        "auto",
        16.0,
        10.0,
        8.0,
        0.0,
        "col auto",
    );
}
#[test]
fn r6917_vrl_col_align_self_center() {
    assert_vertwm(
        "vertical-rl",
        "column",
        "normal",
        "center",
        16.0,
        10.0,
        8.0,
        2.0,
        "col center",
    );
}
#[test]
fn r6917_vrl_col_align_self_end() {
    assert_vertwm(
        "vertical-rl",
        "column",
        "normal",
        "end",
        16.0,
        10.0,
        8.0,
        4.0,
        "col end",
    );
}
#[test]
fn r6917_vrl_col_align_self_last_baseline() {
    assert_vertwm(
        "vertical-rl",
        "column",
        "normal",
        "last baseline",
        16.0,
        10.0,
        8.0,
        4.0,
        "col last baseline",
    );
}

// justify-content-vertWM-001：row + vertical-rl，容器 justify-content 驱动主轴 y
#[test]
fn r6917_vrl_jc_center() {
    assert_vertwm(
        "vertical-rl",
        "row",
        "center",
        "normal",
        16.0,
        10.0,
        8.0,
        2.0,
        "jc center",
    );
}
#[test]
fn r6917_vrl_jc_flex_end() {
    // 主轴终点＝行内 ltr 终点＝底：y=10−6=4（页 offset-y=5）
    assert_vertwm(
        "vertical-rl",
        "row",
        "flex-end",
        "normal",
        16.0,
        10.0,
        8.0,
        4.0,
        "jc flex-end",
    );
}
#[test]
fn r6917_vrl_jc_space_around_single_item() {
    // css-flexbox-1 §9.2：单 item space-around 收缩为 center（页 offset-y=3 ⇒ y=2）
    assert_vertwm(
        "vertical-rl",
        "row",
        "space-around",
        "normal",
        16.0,
        10.0,
        8.0,
        2.0,
        "jc space-around",
    );
}
#[test]
fn r6917_vrl_jc_space_between_single_item() {
    // 单 item space-between 收缩为 flex-start（页 offset-y=1 ⇒ y=0）
    assert_vertwm(
        "vertical-rl",
        "row",
        "space-between",
        "normal",
        16.0,
        10.0,
        8.0,
        0.0,
        "jc space-between",
    );
}
