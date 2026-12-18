//! 刀 k383㉗ R6927 钉测：R6922 zone 根 `align-items: last baseline` flavor 旗
//! 通路——免交换臂归一映射 taffy BASELINE（GEN5 组臂关键字形态）后，行向基线
//! 消费/组拆分按容器 flavor 旗取 **last** 基线通道。
//!
//! 判例克隆（与 WPT 页样式逐字同源）：flex-align-baseline-006/007——zone 根
//! `#target`（竖排 flex column → 翻译物理行域）三块项（span+`<br>`+span strut，
//! item1/2 横排 htb、item3 继承竖排）：
//! - item1 fs20 + margin/padding-bottom 20：last 基线 = 末行 40（first 形 20）；
//! - item2 fs30：last 60（first 30）；
//! - item3 fs10 竖排：末柱 5（first≡last）。
//! 组锚 = max(last merged) = 60 → 项位 y = want 20/0/55；flavor 丢失（消费
//! first：锚 30）时 got = 10/0/25，判别域远离容差。
//!
//! chrome 判例锚 offsetTop（offsetParent = position:relative 的 #target）：
//! 006/007 各 20/0/55。注意：`compute_styles(&doc, &[])` 不吸收 `<style>` 块
//! ——CSS 常量须显式 parse_stylesheet 后传入（tests 直连 API 无 UA/文档样式
//! 表装载）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

/// flex-align-baseline-006 样式表（与 WPT 页逐字同源；007 仅 writing-mode 镜像）。
const CSS_006: &str = "#target{display:flex;flex-direction:column;height:100px;\
align-items:last baseline;width:200px;border:solid 3px;position:relative;\
line-height:0;writing-mode:vertical-rl}\
span{display:inline-block;width:1em;height:1em;outline:solid cornflowerblue 3px;outline-offset:-3px}\
#target>div{flex:none}\
#target>:nth-child(1){background:lime;margin-bottom:20px;padding-bottom:20px;font-size:20px;writing-mode:horizontal-tb}\
#target>:nth-child(2){background:hotpink;font-size:30px;writing-mode:horizontal-tb}\
#target>:nth-child(3){background:papayawhip;font-size:10px}";

/// 布局并返回 #target 第 `index` 个直接子项的 y（树内相对系）。
fn item_y(css: &str, index: usize) -> f32 {
    let html = format!(
        "<!DOCTYPE html><style>{css}</style><body>\
<div id=\"target\">\
<div data-offset-y=\"20\"><span></span><br><span></span></div>\
<div data-offset-y=\"0\"><span></span><br><span></span></div>\
<div data-offset-y=\"55\"><span></span><br><span></span></div>\
</div>"
    );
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
    t.children.get(index).expect("flex item box exists").y
}

/// 行向消费/组拆分四站点（消费门、extent 拆分、组锚 max、应用组选择）共用
/// item_baseline_wants_last 判据——任一站点漏改即回退 first 组锚，三项同时
/// 跌 10/0/25 形。006（v-rl）/007（v-lr 镜像）同期望，转置朝向不改变 y 断言。
#[test]
fn r6927_zone_last_baseline_flavor_006() {
    let (y1, y2, y3) = (item_y(CSS_006, 0), item_y(CSS_006, 1), item_y(CSS_006, 2));
    assert!(
        (y1 - 20.0).abs() < 0.5 && (y2 - 0.0).abs() < 0.5 && (y3 - 55.0).abs() < 0.5,
        "R6927 006 zone last flavor 失守（want 20/0/55 got {}/{}/{}；10/0/25 形＝flavor 丢失跌 first 组锚）",
        y1,
        y2,
        y3
    );
}

#[test]
fn r6927_zone_last_baseline_flavor_007() {
    let css_007 = CSS_006.replace("vertical-rl", "vertical-lr");
    let (y1, y2, y3) = (item_y(&css_007, 0), item_y(&css_007, 1), item_y(&css_007, 2));
    assert!(
        (y1 - 20.0).abs() < 0.5 && (y2 - 0.0).abs() < 0.5 && (y3 - 55.0).abs() < 0.5,
        "R6927 007 zone last flavor 镜像失守（want 20/0/55 got {}/{}/{}）",
        y1,
        y2,
        y3
    );
}
