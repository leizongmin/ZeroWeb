//! 刀 k383㉟ R6935 钉测：grid 容器基线导出 taffy-local 臂——last-baseline
//! 行 flush-end 线 + 无参与 last 侧行尾项合成（css-align-3 §4.2 +
//! css-grid-1 §9.2 Baseline Export）。
//!
//! 判例克隆（WPT 页 flex-align-baseline-grid-001 全量 6 .target）：chrome
//! 锚 div offset-y 35/100/55/115/25/90、grid offset-y 全 10。修复前 got
//! 35/100/35/100/25/115（T3/T4 last 行 flush-start 45/110 形、T6 end 行
//! last 侧 [0] 项 end 位 125 形）。勘形 scratch dump 2026-12-18：行内
//! 基线共享线模型 = first 风味 flush 行首（线 = max d）、last 风味 flush
//! 行末（线 = row_size − max(h−d_last)，单基线项 h−d=0 → 线 = 轨末），
//! 无参与行 first 侧取行首项、last 侧取行尾项自身基线（span 底缘）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

/// 与 WPT 页逐字同源（.target/.inner/span 三段）。
const CSS: &str = ".target{display:flex;position:relative;line-height:0;\
font-size:20px;inline-size:300px;margin-block:10px;padding:10px;border:solid 3px}\
.inner{display:grid;gap:10px;grid-template:50px 50px / 50px 50px 50px;\
border:solid 5px;padding:10px}\
.inner>div:first-child,.inner>div:last-child{align-self:start}\
span{display:inline-block;width:1em;height:1em;\
outline:solid cyan 3px;outline-offset:-3px}";

/// 各 .target 内体（外层 align-items 风味由参数代入；6 item font-size
/// 20/10/30/15/35/25，首末项 align-self:start 与页同源）。
fn target_body(outer_align: &str, inner_align: &str) -> String {
    format!(
        "<div class=\"target\" style=\"align-items: {outer_align};\">\
<div><span></span></div>\
<div class=\"inner\" style=\"align-items: {inner_align};\">\
<div style=\"font-size: 20px;\"><span></span></div>\
<div style=\"font-size: 10px;\"><span></span></div>\
<div style=\"font-size: 30px;\"><span></span></div>\
<div style=\"font-size: 15px;\"><span></span></div>\
<div style=\"font-size: 35px;\"><span></span></div>\
<div style=\"font-size: 25px;\"><span></span></div>\
</div></div>"
    )
}

/// 布局单 target 页，返回 (首子 div y, grid y)（target content 系）。
fn target_probe(outer_align: &str, inner_align: &str) -> (f32, f32) {
    let body = target_body(outer_align, inner_align);
    let html = format!("<!DOCTYPE html><html><head><style>{CSS}</style></head><body>{body}</body></html>");
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[Parser::parse_stylesheet(CSS)]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let mut stack: Vec<&LayoutBox> = vec![result.root.as_ref()];
    let target = 'found: {
        while let Some(b) = stack.pop() {
            if b.node_id.and_then(|id| doc.get_attribute(id, "class")).as_deref() == Some("target") {
                break 'found b;
            }
            for c in b.children.iter().rev() {
                stack.push(c);
            }
        }
        unreachable!("target box exists");
    };
    (target.children[0].y, target.children[1].y)
}

/// 全量锚：六 target (外层风味, 内层风味, want div y, want grid y)。
/// 修复前 got 25/25/35/35/15/115 形（T3/T4/T6 三缺）。
#[test]
fn r6935_grid_container_baseline_export() {
    let cases = [
        ("first baseline", "first baseline", 35.0), // T1 参与行 first 线 = max d
        ("last baseline", "first baseline", 100.0), // T2 last 槽 = 尾行 first 线 110
        ("first baseline", "last baseline", 55.0),  // T3 首行 last 线 flush 轨末 65
        ("last baseline", "last baseline", 115.0),  // T4 尾行 last 线 flush 轨末 125
        ("first baseline", "end", 25.0),            // T5 无参与 first = 行首项基线 35
        ("last baseline", "end", 90.0),             // T6 无参与 last = 行尾项基线 100
    ];
    for (i, (outer, inner, want_div)) in cases.iter().enumerate() {
        let (div_y, grid_y) = target_probe(outer, inner);
        assert!(
            (div_y + 10.0 - want_div).abs() < 0.5,
            "R6935 T{} ({outer} × {inner}) div offset-y 失守（want {want_div} got {}；\
             25/35/115 形＝grid 基线导出臂未生效）",
            i + 1,
            div_y + 10.0
        );
        assert!(
            (grid_y + 10.0 - 10.0).abs() < 0.5,
            "R6935 T{} grid offset-y 应驻留 10，got {}",
            i + 1,
            grid_y + 10.0
        );
    }
}
