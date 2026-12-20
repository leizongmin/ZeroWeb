//! R6912/R6913 域核探针：flex 容器 abspos 子元素静态位置（css-flexbox-1
//! §4.1 abspos items——静态位置按「唯一 flex item」求位，justify-content 与
//! direction 感知）。
//!
//! - R6912（postprocess `fix_rtl_abspos_static_position`）：flow 右缘镜像跳过
//!   flex 父——taffy abspos 臂已按 justify+direction 求位，镜像会覆写
//!   （rtl row flex-end 期望主轴终点侧 x=0，镜像恒给右缘 x=40）。
//! - R6913（taffy flexbox abspos 主轴臂）：space-between 单项 ≡ flex-start，
//!   须随 `main_axis_flex_start_reversed` 反转端点（ltr row-reverse 静态位
//!   应落右缘 x=40，非左缘 x=0）。
//! - R6913 门（k341 后补）：垂直书写模式轴交换容器（axis_swapped_vertical）
//!   的水平主轴实为 CSS 块轴、块方向未编码——space-between 反转端点不可判定，
//!   退回主起点分支（vertical-rl column-reverse 巧合格语料实证 x=0）。
//! - 非 flex rtl 流父镜像保持（css-position §10.3.7 回归门，containing-block-020/022 族）。
//!
//! 样式经 `parse_stylesheet` 传入（作者样式表；r5166 harness 走 inline style 属
//! 性不经此通道，`<style>` 块页必须显式传表，否则全默认样式）。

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

/// R6913：horizontal-tb ltr row-reverse + justify-content:space-between 的
/// abspos 子静态位 = 反转主轴起点 = 右缘（唯一 item 按 flex-start 求位，非换轴
/// 容器不触 k341 门）。修复前 space-between 通配臂恒给主起点左缘 x=0。
/// container 80×20、child 40×10。
#[test]
fn r6913_abspos_sole_item_space_between_honors_reversed_main_axis() {
    let html = r#"<html><head></head><body>
<div id="flex"><div id="a"></div></div>
</body></html>"#;
    let css = r#"
body { margin: 0; }
#flex { display: flex; flex-flow: row-reverse; justify-content: space-between; position: relative; width: 80px; height: 20px; }
#a { position: absolute; width: 40px; height: 10px; }
"#;
    let (doc, result) = layout(html, css);
    let (ax, _ay) = box_pos(&result, &doc, "a").expect("abspos 子盒应存在");
    assert!(
        (ax - 40.0).abs() < 0.5,
        "row-reverse space-between 唯一 abspos item 静态位应在主轴反转起点（右缘 x=40），实际 x={ax}"
    );
}

/// R6913 门（k341）：vertical-rl ltr column-reverse space-between 的 abspos 子
/// 静态位 = x=0（语料 position-absolute-001 巧合格实证值）。轴交换后 taffy
/// 水平主轴实为 CSS 块轴（vertical-rl 块方向 rl），反转端点不可判定——若误走
/// 主终点臂（无门 R6913 路由）得 x=-20。
#[test]
fn r6913_gate_vertical_swapped_space_between_keeps_neutral_main_start() {
    let html = r#"<html><head></head><body>
<div id="flex"><div id="a"></div></div>
</body></html>"#;
    let css = r#"
body { margin: 0; }
#flex { display: flex; writing-mode: vertical-rl; flex-flow: column-reverse; justify-content: space-between; position: relative; width: 80px; height: 20px; }
#a { position: absolute; width: 40px; height: 10px; }
"#;
    let (doc, result) = layout(html, css);
    let (ax, _ay) = box_pos(&result, &doc, "a").expect("abspos 子盒应存在");
    assert!(
        ax.abs() < 0.5,
        "垂直换轴容器 space-between 反转端点不可判定，应退回主起点 x=0，实际 x={ax}"
    );
}

/// R6912：rtl flex 容器 row justify-content:flex-end 的 abspos 子静态位 =
/// 主轴终点 = 视觉左缘 x=0（taffy 方向感知值成立，flow 镜像不得覆写成 40）。
#[test]
fn r6912_rtl_flex_abspos_static_pos_not_mirrored_to_flow_edge() {
    let html = r#"<html><head></head><body>
<div id="flex"><div id="a"></div></div>
</body></html>"#;
    let css = r#"
body { margin: 0; }
#flex { display: flex; flex-flow: row; justify-content: flex-end; direction: rtl; position: relative; width: 80px; height: 20px; }
#a { position: absolute; width: 40px; height: 10px; }
"#;
    let (doc, result) = layout(html, css);
    let (ax, _ay) = box_pos(&result, &doc, "a").expect("abspos 子盒应存在");
    assert!(
        ax.abs() < 0.5,
        "rtl row flex-end abspos 静态位应为主轴终点（视觉左缘 x=0），实际 x={ax}"
    );
}

/// R6912 同门对照：rtl flex row flex-start = 主轴起点 = 视觉右缘 x=40
///（修复前后镜像同值巧合 cell，钉死不回退）。
#[test]
fn r6912_rtl_flex_abspos_flex_start_keeps_main_start_edge() {
    let html = r#"<html><head></head><body>
<div id="flex"><div id="a"></div></div>
</body></html>"#;
    let css = r#"
body { margin: 0; }
#flex { display: flex; flex-flow: row; justify-content: flex-start; direction: rtl; position: relative; width: 80px; height: 20px; }
#a { position: absolute; width: 40px; height: 10px; }
"#;
    let (doc, result) = layout(html, css);
    let (ax, _ay) = box_pos(&result, &doc, "a").expect("abspos 子盒应存在");
    assert!(
        (ax - 40.0).abs() < 0.5,
        "rtl row flex-start abspos 静态位应为主轴起点（视觉右缘 x=40），实际 x={ax}"
    );
}

/// R6912 回归门：非 flex rtl 流父的全 auto inset abspos 子仍走 §10.3.7 flow
/// 右缘镜像（containing-block-020/022 族语义；镜像跳过仅限 flex 容器父）。
#[test]
fn r6912_non_flex_rtl_flow_mirror_preserved() {
    let html = r#"<html><head></head><body>
<div id="flow"><div id="a"></div></div>
</body></html>"#;
    let css = r#"
body { margin: 0; }
#flow { direction: rtl; position: relative; width: 80px; height: 20px; }
#a { position: absolute; width: 40px; height: 10px; }
"#;
    let (doc, result) = layout(html, css);
    let (ax, _ay) = box_pos(&result, &doc, "a").expect("abspos 子盒应存在");
    assert!(
        (ax - 40.0).abs() < 0.5,
        "非 flex rtl 流父 abspos 静态位应保持 flow 右缘镜像（x=40），实际 x={ax}"
    );
}
