//! 刀 k383㉒ R6923 钉测：空叶底缘基线链＋border 闸＋scroll 容器真基线参与
//! ＋§8.5 容器导出基线 border 缘钳制。
//!
//! 三机制一体 fixture（flex-align-baseline-overflow-001 target1 判例克隆）＋
//! 钳制交互钉（flex-baseline-overflow-hidden 判例克隆）：
//! 1. R6923 空叶臂——inline-block 空叶（显式高>0）基线=内容底缘，贯通 block 链
//!    first_inflow 传播（此前恒 None → 全组基线 None → 整组跌 cross-start）；
//! 2. border 闸——span `outline: solid cyan 3px`（outline 置宽、border-style 仍
//!    none）：used border 宽=0，基线不被幽灵 +3 抬错；
//! 3. R6922G11 修订——overflow:hidden 容器有真 first_baselines 导出时参与基线
//!    共享（csswg-drafts#7660 chrome 判读；仅 None 时降级防合成毒化复活）；
//! 4. §8.5 出口钳制——容器导出基线超自身 border box 钳到 border 底缘
//!    （css-flexbox-1 §8.5；R6923 链贯通后 overflow 容器超界基线不外泄）。
//!
//! kill-switch：ZW_FLEX_LEAF_BASELINE=0 整链旁路（回退盒底合成）。
//! WPT 判例锚 offsetTop（offsetParent 系）：t1 plain 45 / inner 20。
//! 注意：`compute_styles(&doc, &[])` 不吸收 `<style>` 块——CSS 常量须显式
//! parse_stylesheet 后传入（tests 直连 API 无 UA/文档样式表装载）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

/// flex-align-baseline-overflow-001 target1 样式表（与 WPT 页逐字同源）。
const CSS_T1: &str = ".target{display:flex;position:relative;line-height:0;font-size:20px;\
inline-size:300px;margin-block:10px;padding:10px;border:solid 3px;}\
.inner{overflow:hidden;inline-size:100px;block-size:80px;margin:10px;border:solid 5px;\
padding:10px;font-size:30px;}\
span{display:inline-block;width:1em;height:1em;outline:solid cyan 3px;outline-offset:-3px;}";

/// 布局并返回 #t 第 `index` 个直接子项的 (x, y)（页面绝对系）。
fn box_of(html: &str, index: usize) -> (f32, f32) {
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[Parser::parse_stylesheet(CSS_T1)]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let tid = doc.get_element_by_id("t").expect("target node exists");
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

fn page_t1() -> String {
    let mut s = String::from("<!DOCTYPE html><style>");
    s.push_str(CSS_T1);
    s.push_str("</style><body><div class=target id=t style=\"align-items: first baseline;\">");
    s.push_str("<div><span></span><br><span></span></div>");
    s.push_str("<div class=inner><div><span></span><br><span></span></div></div>");
    s.push_str("</div>");
    s
}

#[test]
fn r6923_overflow001_t1_baseline_chain_shared() {
    // chrome 判例：plain offsetTop 45、inner 20——Δ=25=inner 基线深度差
    //（pt10+bt5+首行 20+margin.top 10 − 首行 20）。引擎绝对系锚由下方实测
    // 常数钉住（重构漂移即红）；相对差恒等式独立断言防框架整体平移伪绿。
    let (_px, py) = box_of(&page_t1(), 0);
    let (_ix, iy) = box_of(&page_t1(), 1);
    assert!(
        (py - iy - 25.0).abs() < 0.5,
        "R6923 t1 基线链共享 Δ 失守（want plain−inner=25 got {}）",
        py - iy
    );
    assert!(
        (py - 35.0).abs() < 0.5 && (iy - 10.0).abs() < 0.5,
        "R6923 t1 绝对锚漂移（want 35/10 got {}/{}）",
        py,
        iy
    );
}

fn page_clamp() -> String {
    let mut s = String::from("<!DOCTYPE html><body><div id=t style=\"display:flex;align-items:baseline;\">");
    // item1＝overflow 容器 flex 盒（40px 盒内 100px 空叶块子，R6923 链贯通后
    // 导出基线=100 穿出盒外，§8.5 出口钳制钳到 border 底缘 40）；item2＝文本
    // 行（默认字体 ascent ≈ 0.8em，行内基线在盒内）。
    s.push_str("<div style=\"display:flex;overflow:hidden;height:40px;align-items:center;\">");
    s.push_str("<div style=\"width:10px;height:100px;\"></div></div>");
    s.push_str("<div>x</div></div>");
    s
}

#[test]
fn r6923_flex_container_baseline_clamped_to_border_edge() {
    // flex-baseline-overflow-hidden 判例克隆（test-flex-block 形）：外层
    // align-items:baseline flex——item1 导出基线钳制后=40（=自身盒高），组基
    // 线=40，item2 顶=组−自身基线；未钳中间态（gen22 recon 实证 6P/0F→3P/3F）
    // item1 导出=100，组基线=100，item2 顶下沉（Δ≈87 vs 钳后 Δ=24，判别域
    // 远离容差）。绝对锚为实测常数（重构漂移即红）。HEAD 无 R6923 链时 item1
    // 基线合成底缘（恰同钳制值 40）恒等绿——本钉测钉的是「钳制在 R6923 后
    // 保持 gen21 语义」的交互不变量。
    let (x1, y1) = box_of(&page_clamp(), 0);
    let (x2, y2) = box_of(&page_clamp(), 1);
    let _ = x1;
    let _ = x2;
    assert!(
        (y1 - 0.0).abs() < 0.5 && (y2 - 24.0).abs() < 0.5,
        "R6923 §8.5 出口钳制失守：item1 基线未钳到底缘（want y1=0/y2=24 got {}/{}）",
        y1,
        y2
    );
}
