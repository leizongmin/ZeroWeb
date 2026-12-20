//! R6915 域核钉测：垂直书写模式 flex 容器 abspos 子静态位（css-flexbox-1
//! §4.1 abspos items——静态位按「唯一 flex item」求位，justify/align 与轴映射
//! 感知）＋css-writing-modes-3 §2/§7.1 垂直轴映射。
//!
//! R6915（postprocess `fix_vertical_mode_abs_pos` flex 臂）：垂直 flex 容器的
//! 全 auto inset abspos 子按物理轴合成静态位——CSS row 主轴=行内轴（物理垂直，
//! direction:rtl 反转）、CSS column 主轴=块轴（物理水平，vertical-rl 右→左）；
//! taffy 交换帧 abspos 臂只认 taffy Direction（块方向未编码，k341 挂账）静态位
//! 恒失真，in-flow 子有垂直 restack 通道而 abspos 子没有。修复前谱系（探针
//! 实测）：C1/C2 x=0（恒左缘）、C3 y=70（交换帧容器宽误作垂直尺寸）。
//!
//! 布局：容器 80×20（content）、子 40×10，body margin 0、容器在原点。
//! 样式经 `parse_stylesheet` 传入（`<style>` 块页必须显式传表，r5166 harness
//! inline style 不经此通道）。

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

fn assert_pos(css_container: &str, child_css: &str, want_x: f32, want_y: f32, what: &str) {
    let html = r#"<html><head></head><body>
<div id="flex"><div id="a"></div></div>
</body></html>"#;
    let css = format!(
        "body {{ margin: 0; }}\n#flex {{ display: flex; position: relative; width: 80px; height: 20px; {css_container} }}\n#a {{ width: 40px; height: 10px; {child_css} }}"
    );
    let (doc, result) = layout(html, &css);
    let (x, y) = box_pos(&result, &doc, "a").unwrap_or_else(|| panic!("{what}: abspos 子盒应存在"));
    assert!(
        (x - want_x).abs() < 0.5 && (y - want_y).abs() < 0.5,
        "{what}: 期望 ({want_x},{want_y})，实际 ({x},{y})"
    );
}

/// C1：vrl ltr row flex-start——主轴=行内轴（顶）、交叉=块轴起点=右缘 x=40。
/// 修复前恒 x=0（taffy 交换帧左缘）。
#[test]
fn r6915_vrl_row_flex_start_cross_at_block_start_right() {
    assert_pos(
        "writing-mode: vertical-rl; flex-flow: row; justify-content: flex-start; align-items: flex-start;",
        "position: absolute;",
        40.0,
        0.0,
        "vrl row fs",
    );
}

/// C2：vrl ltr column flex-start——主轴=块轴起点=右缘 x=40、交叉=行内轴顶 y=0。
#[test]
fn r6915_vrl_column_flex_start_main_at_block_start_right() {
    assert_pos(
        "writing-mode: vertical-rl; flex-flow: column; justify-content: flex-start; align-items: flex-start;",
        "position: absolute;",
        40.0,
        0.0,
        "vrl column fs",
    );
}

/// C3：vrl **rtl** row flex-start——direction:rtl 反转行内轴 → 主轴起点=底缘
/// y=10；交叉=块轴起点=右缘 x=40。修复前 y=70（交换帧容器宽 80 误作垂直尺寸）。
#[test]
fn r6915_vrl_rtl_row_flex_start_main_at_inline_end_bottom() {
    assert_pos(
        "writing-mode: vertical-rl; direction: rtl; flex-flow: row; justify-content: flex-start;",
        "position: absolute;",
        40.0,
        10.0,
        "vrl rtl row fs",
    );
}

/// 交叉 flex-end：vrl row align-items:flex-end = 块轴终点=左缘 x=0。
#[test]
fn r6915_vrl_row_flex_end_cross_at_block_end_left() {
    assert_pos(
        "writing-mode: vertical-rl; flex-flow: row; justify-content: flex-start; align-items: flex-end;",
        "position: absolute;",
        0.0,
        0.0,
        "vrl row fe",
    );
}

/// vlr 块起点=左缘：vlr row fs 交叉 x=0。
#[test]
fn r6915_vlr_row_flex_start_cross_at_block_start_left() {
    assert_pos(
        "writing-mode: vertical-lr; flex-flow: row; justify-content: flex-start; align-items: flex-start;",
        "position: absolute;",
        0.0,
        0.0,
        "vlr row fs",
    );
}

/// column-reverse × space-between（语料 position-absolute-001 cell 74 同解）：
/// 反转主轴起点=左缘 x=0、space-between 单项 ≡ flex-start（k341 门中性值）。
#[test]
fn r6915_vrl_column_reverse_space_between_at_reversed_start_left() {
    assert_pos(
        "writing-mode: vertical-rl; flex-flow: column-reverse; justify-content: space-between;",
        "position: absolute;",
        0.0,
        0.0,
        "vrl column-reverse sb",
    );
}

/// 双轴 center：x=(80−40)/2=20、y=(20−10)/2=5。
#[test]
fn r6915_vrl_row_center_both_axes() {
    assert_pos(
        "writing-mode: vertical-rl; flex-flow: row; justify-content: center; align-items: center;",
        "position: absolute;",
        20.0,
        5.0,
        "vrl row center",
    );
}

/// margin 参与静态位（终点侧物理边扣 margin）：vrl row fs（交叉=Right 边）+
/// 子 margin-right:10px → x=80−10−40=30；主轴对齐 Top 边 y=mt=0（终点侧
/// margin-bottom 不位移起点边对齐的盒子）。
#[test]
fn r6915_vrl_row_flex_start_margins_deducted_at_end_edges() {
    assert_pos(
        "writing-mode: vertical-rl; flex-flow: row; justify-content: flex-start; align-items: flex-start;",
        "position: absolute; margin-right: 10px; margin-bottom: 2px;",
        30.0,
        0.0,
        "vrl row fs margins",
    );
}

/// in-flow 对照基线（垂直 restack 通道既有行为钉死）：vrl row align fs in-flow
/// 子 = 块起点右缘 x=40；vrl+rtl row fs = 主轴底缘 y=10。
#[test]
fn r6915_inflow_vrl_baselines_unchanged() {
    assert_pos(
        "writing-mode: vertical-rl; flex-flow: row; align-items: flex-start;",
        "",
        40.0,
        0.0,
        "in-flow vrl row fs",
    );
    assert_pos(
        "writing-mode: vertical-rl; direction: rtl; flex-flow: row; justify-content: flex-start;",
        "",
        40.0,
        10.0,
        "in-flow vrl rtl row fs",
    );
}
