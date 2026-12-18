//! 刀 k383㊱ R6936 钉测：grid 容器基线 vm 域消费臂——G5 链 grid 分支读
//! taffy 导出（vrl 镜像 / vlr 直读）+ 无参与行合成基线按容器写向分支
//! （css-grid-1 §9.2 + css-align-3 §9.1 + css-writing-modes-3 §5.2）。
//!
//! 判例克隆（WPT 页 flex-align-baseline-grid-002/003 全量 6 .target）：
//! chrome 锚 div offset-x vrl 110/48/90/33/115/53、vlr 30/93/50/108/25/88、
//! grid offset-x 全 10。修复前（缓存断线 + 链无 grid 分支）vrl got
//! 110/48/110/48/115/53 形——t3/t4 复制 t1/t2（flex §8.5 DOM 极值选子，
//! align-self:start 极值项风味免疫 → descend 值与容器内部风味无关）；
//! 修复中段（合成盒底缘不分写向）t5/t6 got 105/40 形（vm 应取中央）。
//! 勘形证据 .acceptance/wptfyi-css/k38338/probe/（ZW_R6936_PROBE 六目标
//! 逐值闭合：vrl by = frame_h−want、vlr by = want 直读，导出值以节点
//! border-box 帧顶为参考）。

use crate::engine::LayoutEngine;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

/// 与 WPT 页逐字同源（.target/.inner/span 三段；writing-mode 由参数代入）。
const CSS: &str = ".target{display:flex;position:relative;line-height:0;\
font-size:20px;inline-size:300px;margin-block:10px;padding:10px;border:solid 3px;\
writing-mode:{WM}}\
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

/// 布局单 target 页，返回 (首子 div x, grid x)（target content 系）。
fn target_probe(wm: &str, outer_align: &str, inner_align: &str) -> (f32, f32) {
    let css = CSS.replace("{WM}", wm);
    let body = target_body(outer_align, inner_align);
    let html = format!("<!DOCTYPE html><html><head><style>{css}</style></head><body>{body}</body></html>");
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[Parser::parse_stylesheet(&css)]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let mut stack: Vec<&crate::types::LayoutBox> = vec![result.root.as_ref()];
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
    (target.children[0].x, target.children[1].x)
}

/// 全量锚：六 target (外层风味, 内层风味, want div offset-x)。
/// vrl 域（flex-align-baseline-grid-002 chrome 锚）；修复前 t3/t4 复制
/// t1/t2（110/48 形）。比较按 offsetLeft 整数语义 round（47.5→48、
/// 32.5→33 与 WPT runner 同口径）。
#[test]
fn r6936_grid_baseline_vm_vrl() {
    let cases = [
        ("first baseline", "first baseline", 110.0), // T1 首行 first 线 30
        ("last baseline", "first baseline", 48.0),   // T2 尾行 first 线 92.5
        ("first baseline", "last baseline", 90.0),   // T3 首行 last 线 50
        ("last baseline", "last baseline", 33.0),    // T4 尾行 last 线 107.5
        ("first baseline", "end", 115.0),            // T5 无参与 first = 行首项中央 25
        ("last baseline", "end", 53.0),              // T6 无参与 last = 行尾项中央 87.5
    ];
    for (i, (outer, inner, want_div)) in cases.iter().enumerate() {
        let (div_x, grid_x) = target_probe("vertical-rl", outer, inner);
        assert!(
            (div_x + 10.0).round() as i32 == *want_div as i32,
            "R6936 vrl T{} ({outer} × {inner}) div offset-x 失守（want {want_div} got {}；\
             110/48/110/48 形＝链无 grid 分支，105/40 形＝vm 合成未取中央）",
            i + 1,
            div_x + 10.0
        );
        assert!(
            (grid_x + 10.0 - 10.0).abs() < 0.5,
            "R6936 vrl T{} grid offset-x 应驻留 10，got {}",
            i + 1,
            grid_x + 10.0
        );
    }
}

/// vlr 域（flex-align-baseline-grid-003 chrome 锚 30/93/50/108/25/88）——
/// 导出值直读（帧顶 = 物理左缘），与 vrl 镜像式联立钉双向转换。
#[test]
fn r6936_grid_baseline_vm_vlr() {
    let cases = [
        ("first baseline", "first baseline", 30.0),
        ("last baseline", "first baseline", 93.0),
        ("first baseline", "last baseline", 50.0),
        ("last baseline", "last baseline", 108.0),
        ("first baseline", "end", 25.0),
        ("last baseline", "end", 88.0),
    ];
    for (i, (outer, inner, want_div)) in cases.iter().enumerate() {
        let (div_x, grid_x) = target_probe("vertical-lr", outer, inner);
        assert!(
            (div_x + 10.0).round() as i32 == *want_div as i32,
            "R6936 vlr T{} ({outer} × {inner}) div offset-x 失守（want {want_div} got {}）",
            i + 1,
            div_x + 10.0
        );
        assert!(
            (grid_x + 10.0 - 10.0).abs() < 0.5,
            "R6936 vlr T{} grid offset-x 应驻留 10，got {}",
            i + 1,
            grid_x + 10.0
        );
    }
}
