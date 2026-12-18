//! R6943 钉测：multicol 域行内 CB（block-in-inline 拆分宿主 span）内 absolute
//! 盒落位＋内容块级行跨列碎片化（css-multicol-1 §abspos-position × css-break-3
//! × css-position-3 §def-cb）。复刻 WPT css-multicol/
//! abspos-in-inline-containing-block-fragmentation.html 双形（勘形真值见
//! `.acceptance/wptfyi-css/k38344/`）：
//! ①全 auto（静态位臂）：abs 盒 y＝行内流末行底（3 行×30px＝90，块级静态位
//!   ＝行底）；内容行 A/B/C 越列断到列 2 顶（x=pitch 200 保留 abs 偏移，
//!   y=列顶推进 0/20/40）。
//! ②top:0（inset 臂）：abs 盒 y＝锚行 content area 顶（行顶 60＋half-leading
//!   (30−20)/2＝65）；A 留列 1（65+20=85≤列高 100），B/C 断列 2。
//! 行几何由列宽重测 IFC 承载（R900/remeasure 同式），行高取显式 line-height
//! （30/20px），不依赖字体 metrics。修复前：abs 盒恒 (0,0)（R5166 消费 span
//! 嵌套 IFC 局部锚 y=0）、内容行零感知列界（2F 形）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

const CSS: &str = "body{margin:0}\
.multicol{position:relative;columns:2;column-gap:0;column-fill:auto;width:400px;height:100px;\
font-size:20px;line-height:30px}\
.abs{position:absolute;left:0;width:100px;line-height:20px}\
.top{top:0}";

fn page(abs_attrs: &str) -> String {
    format!(
        "<!DOCTYPE html><html><head><style>{CSS}</style></head><body>\
<div class=\"multicol\">XX<br>XX<br>XX <span style=\"position:relative\">XX\
<div class=\"abs {abs_attrs}\"><div>A</div><div>B</div><div>C</div></div></span></div></body></html>"
    )
}

/// 盒帧＝multicol content 帧系 (x, y)；各内容子帧同系。
type Frame = (f32, f32);

/// multicol content 帧系下找 absolute 盒：返回（abs 盒帧, 各内容子帧）。
/// child.x/y 为父 content 相对，逐层加 border/padding 前进（本钉全无框盒）。
fn abs_frames(b: &LayoutBox, fx: f32, fy: f32) -> Option<(Frame, Vec<Frame>)> {
    if b.is_absolute {
        let cx = fx + b.border_left + b.padding_left;
        let cy = fy + b.border_top + b.padding_top;
        let kids = b.children.iter().map(|c| (cx + c.x, cy + c.y)).collect();
        return Some(((fx, fy), kids));
    }
    let cx = fx + b.border_left + b.padding_left;
    let cy = fy + b.border_top + b.padding_top;
    b.children.iter().find_map(|c| abs_frames(c, cx + c.x, cy + c.y))
}

fn multicol_box(b: &LayoutBox) -> Option<&LayoutBox> {
    if b.is_multicol && b.fragment_node_ids.is_none() {
        return Some(b);
    }
    b.children.iter().find_map(multicol_box)
}

fn compute(abs_attrs: &str) -> ((f32, f32), Vec<(f32, f32)>) {
    let doc = zero_dom::parse_html(&page(abs_attrs));
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[Parser::parse_stylesheet(CSS)]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let mc = multicol_box(result.root.as_ref()).expect("multicol 盒必在树中");
    abs_frames(mc, 0.0, 0.0).expect("abs 盒必在 multicol 子树中")
}

#[test]
fn r6943_auto_insets_static_pos_at_last_line_bottom_and_content_breaks_to_column_2() {
    let (abs, kids) = compute("");
    assert_eq!(
        abs,
        (0.0, 90.0),
        "全 auto 静态位＝行内流末行底（3 行×30px＝90；修复前锚未落流位恒 y=0）"
    );
    assert_eq!(
        kids,
        vec![(200.0, 0.0), (200.0, 20.0), (200.0, 40.0)],
        "内容行 A/B/C 起点越列高 100 全体断到列 2 顶：x=+pitch 200（保留 abs 自身 \
         偏移 0），y=列顶推进 0/20/40（修复前内容行零感知列界，恒 x=0 y=0/20/40）"
    );
}

#[test]
fn r6943_top_inset_at_anchor_line_content_area_top_and_overflow_breaks_to_column_2() {
    let (abs, kids) = compute("top");
    assert_eq!(
        abs,
        (0.0, 65.0),
        "top:0 inset＝锚行 content area 顶：行顶 60＋half-leading (30−20)/2＝65"
    );
    assert_eq!(
        kids,
        vec![(0.0, 65.0), (200.0, 0.0), (200.0, 20.0)],
        "A 在列 1 余量内（65+20=85≤100）不动，B/C 断到列 2 顶（x=200，y=0/20）"
    );
}
