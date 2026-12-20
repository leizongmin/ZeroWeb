//! R6941 钉测：fixed 块级 OOF 的 static position（css-position-3 §static-position
//! / CSS2 §10.3.7）。k383⑭ display 块化后 fixed 与 abs 同落块流 OOF 域，但
//! R4017/R5227 两 pass 与 10.5 垂直臂此前 abs-only 门把 fixed 静态位全域留白
//! （探针实证 fixed inner 恒 taffy 原点，同结构 abs inner 正常落位）。
//! 本钉复刻 WPT css-position/static-position
//! static-position-through-absolute-in-inline-containing-block.html 的双文档
//! 等值契约：inner 为 in-flow（reference）与 position:fixed（target）时相对
//! container 的偏移必须相等——fixed 静态位语义＝其在流假想位。五形状：
//! horizontal-tb/vertical-rl/vertical-lr × insets 有无（vertical-rl+insets
//! 形为已知挂账缺口，不在本钉域）。比较按 WPT runner 整数语义 round。

use crate::engine::LayoutEngine;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

const CSS: &str = "body{margin:0}\
.container{transform:translateX(0);font:20px/1 Ahem;width:300px;height:300px}\
.outer{position:absolute;inline-size:100px}\
.insets{inset-block-start:3px;inset-inline-start:7px}\
.inner{inline-size:5px;block-size:5px}";

/// 布局单文档，返回 .inner 盒相对 .container 盒原点的物理偏移 (left, top)
///（沿盒树自顶向下累计——LayoutBox x/y 为父内容盒相对）。
fn inner_offset(wm: &str, outer_class: &str, inner_style: &str) -> (f32, f32) {
    let html = format!(
        "<!DOCTYPE html><html><head><style>{CSS}</style></head><body>\
<div class=\"container\" style=\"writing-mode:{wm}\">XX<br>XX <span style=\"position: relative\">XX<span class=\"{outer_class}\">YY<div class=\"inner\" style=\"{inner_style}\"></div></span></span></div>\
</body></html>"
    );
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[Parser::parse_stylesheet(CSS)]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    // 单遍 DFS 累计：同时定位 container 与 inner 的绝对原点。
    let mut container_pos: Option<(f32, f32)> = None;
    let mut inner_pos: Option<(f32, f32)> = None;
    let mut stack: Vec<(&crate::types::LayoutBox, f32, f32)> = vec![(result.root.as_ref(), 0.0, 0.0)];
    while let Some((b, ax, ay)) = stack.pop() {
        match b.node_id.and_then(|id| doc.get_attribute(id, "class")).as_deref() {
            Some("container") => container_pos = Some((ax, ay)),
            Some("inner") => inner_pos = Some((ax, ay)),
            _ => {}
        }
        for c in b.children.iter().rev() {
            stack.push((c, ax + b.x, ay + b.y));
        }
    }
    let (cx, cy) = container_pos.expect("container box exists");
    let (ix, iy) = inner_pos.expect("inner box exists");
    (ix - cx, iy - cy)
}

#[test]
fn r6941_abspos_fixed_static_position_dual_doc_equality() {
    // (writing-mode, outer insets 有无)：五形状全等值。vertical-rl+insets 为
    // 挂账缺口（k383㊳ 勘形：target −3 vs reference −83，vertical 块列静态位
    // 模型缺口），不入本钉。
    let cases = [
        ("horizontal-tb", ""),
        ("horizontal-tb", "insets"),
        ("vertical-rl", ""),
        ("vertical-lr", ""),
        ("vertical-lr", "insets"),
    ];
    for (wm, outer_class) in cases {
        let reference = inner_offset(wm, outer_class, "");
        let target = inner_offset(wm, outer_class, "position: fixed");
        assert_eq!(
            reference.0.round(),
            target.0.round(),
            "R6941 {wm} outer={outer_class:?} left: fixed 静态位须等于 in-flow 假想位"
        );
        assert_eq!(
            reference.1.round(),
            target.1.round(),
            "R6941 {wm} outer={outer_class:?} top: fixed 静态位须等于 in-flow 假想位"
        );
    }
}
