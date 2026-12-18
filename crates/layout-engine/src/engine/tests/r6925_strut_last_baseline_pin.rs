//! 刀 k383㉕ R6925 钉测：last 基线链贯通——叶末行导出＋块容器 last 链＋交换帧
//! 落位换算＋htb flex 域竖排空叶底缘合成。
//!
//! 两判例克隆（与 WPT 页样式逐字同源）：
//! 1. flex-align-baseline-005（align-items: last baseline 行向 strut 面）：
//!    - item1 多行 strut（空 span+`<br>`）last 基线 = 末行（叶 last_baseline
//!      导出，此前恒 None → flex 层 last.or(first) 跌回首行，组锚 −20 整组错抬）；
//!    - item3 正交竖排叶（v-lr，父 htb）：其空 span 叶在 htb flex 域内按底缘
//!      合成（R6923 臂扩域），div3 交换帧（帧 y=物理 x）块容器 last 链取子的
//!      帧 x（= 物理 y）叠加（此前取帧 y 混轴 20 错值 → y=40 want 50）；
//! 2. flex-align-baseline-overflow-001 target2（last baseline × scroll 容器链）：
//!    inner（overflow:hidden）last 基线 = 末流内子 strut div 末行 60 ＋ content
//!    inset 15，组锚抬升后 plain−inner Δ=35（chrome want 55−20；旧口径 inner
//!    无 last 导出跌回首行使 Δ=25）。
//!
//! kill-switch：ZW_FLEX_LEAF_BASELINE=0 整链旁路（回退盒底合成）。
//! WPT 判例锚 offsetTop（offsetParent 系）：005 三项 20/0/50；t2 plain 55 /
//! inner 20。注意：`compute_styles(&doc, &[])` 不吸收 `<style>` 块——CSS 常量
//! 须显式 parse_stylesheet 后传入（tests 直连 API 无 UA/文档样式表装载）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

/// flex-align-baseline-005 样式表（与 WPT 页逐字同源）。
const CSS_005: &str = "#target{display:flex;align-items:last baseline;width:200px;border:solid 3px;position:relative;line-height:0}\
span{display:inline-block;width:1em;height:1em;outline:solid cornflowerblue 3px;outline-offset:-3px}\
#target>div{flex:none}\
#target>:nth-child(1){background:lime;margin-bottom:20px;padding-bottom:20px;font-size:20px}\
#target>:nth-child(2){background:hotpink;font-size:30px}\
#target>:nth-child(3){background:papayawhip;font-size:10px;writing-mode:vertical-lr}";

/// flex-align-baseline-overflow-001 样式表（与 WPT 页逐字同源，同 R6923 钉测）。
const CSS_T2: &str = ".target{display:flex;position:relative;line-height:0;font-size:20px;\
inline-size:300px;margin-block:10px;padding:10px;border:solid 3px;}\
.inner{overflow:hidden;inline-size:100px;block-size:80px;margin:10px;border:solid 5px;\
padding:10px;font-size:30px;}\
span{display:inline-block;width:1em;height:1em;outline:solid cyan 3px;outline-offset:-3px;}";

/// 布局并返回 #target 第 `index` 个直接子项的 (x, y)（树内相对系）。
fn box_of(css: &'static str, body: &str, index: usize) -> (f32, f32) {
    let html = format!("<!DOCTYPE html><style>{css}</style><body>{body}");
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[Parser::parse_stylesheet(css)]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let tid = doc.get_element_by_id("target").expect("target node exists");
    let mut stack: Vec<&LayoutBox> = vec![result.root.as_ref()];
    let mut target: Option<&LayoutBox> = None;
    while let Some(b) = stack.pop() {
        if b.node_id == Some(tid) {
            target = Some(b);
            break;
        }
        for c in &b.children {
            stack.push(c);
        }
    }
    let t = target.expect("target box exists");
    let item = t.children.get(index).expect("flex item box exists");
    (item.x, item.y)
}

fn page_005() -> String {
    "<div id=\"target\">\
<div data-offset-y=\"20\"><span></span><br><span></span></div>\
<div data-offset-y=\"0\"><span></span><br><span></span></div>\
<div data-offset-y=\"50\"><span></span><br><span></span></div>\
</div>"
        .to_string()
}

#[test]
fn r6925_005_last_baseline_row_strut() {
    // chrome 判例：三项 offsetTop 20/0/50。组锚 = max(merged)：
    // item1 merged=末行 40（跌回首行则 20 → y=40 ≠ 20，判别域 20 远离容差）、
    // item2 merged=60、item3 merged=竖排末柱链 10（合成高回退则 20 → y=40）。
    let (_x1, y1) = box_of(CSS_005, &page_005(), 0);
    let (_x2, y2) = box_of(CSS_005, &page_005(), 1);
    let (_x3, y3) = box_of(CSS_005, &page_005(), 2);
    assert!(
        (y1 - 20.0).abs() < 0.5 && (y2 - 0.0).abs() < 0.5 && (y3 - 50.0).abs() < 0.5,
        "R6925 005 last 基线链失守（want 20/0/50 got {}/{}/{}）",
        y1,
        y2,
        y3
    );
}

fn page_t2() -> String {
    "<div class=target id=target style=\"align-items: last baseline;\">\
<div><span></span><br><span></span></div>\
<div class=inner><div><span></span><br><span></span></div></div>\
</div>"
        .to_string()
}

#[test]
fn r6925_overflow001_t2_inner_last_chain() {
    // chrome 判例：plain offsetTop 55、inner 20——Δ=35=inner last 基线深度差
    //（inner 末流内子 strut div 末行 60＋content inset 15＋margin.top 10 −
    // plain 末行 40＋margin.top 0 的组锚位差；旧口径 inner 无 last 导出跌回
    // 首行 45 → Δ=25）。引擎绝对系锚由下方实测常数钉住（重构漂移即红）；
    // 相对差恒等式独立断言防框架整体平移伪绿。
    let (_px, py) = box_of(CSS_T2, &page_t2(), 0);
    let (_ix, iy) = box_of(CSS_T2, &page_t2(), 1);
    assert!(
        (py - iy - 35.0).abs() < 0.5,
        "R6925 t2 inner last 链失守（want plain−inner=35 got {}）",
        py - iy
    );
    assert!(
        (py - 45.0).abs() < 0.5 && (iy - 10.0).abs() < 0.5,
        "R6925 t2 绝对锚漂移（want 45/10 got {}/{}）",
        py,
        iy
    );
}
