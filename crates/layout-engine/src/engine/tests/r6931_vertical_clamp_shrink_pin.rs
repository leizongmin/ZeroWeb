//! 刀 k383㉛ R6931 钉测：v-rl 转置 clamp 切片链——预算耗尽流内子 border-box
//! end 对齐钳制边界驻留（尺寸保留），容器 extent 随游标收缩到预算内行。
//!
//! 判例克隆（与 WPT 页 flex-align-baseline-line-clamp-002 逐字同源）：
//! `.target`（flex 行域 v-rl 转置帧，taffy column，帧高 = 物理宽）两块项：
//! div1（fs30 空 inline-block span）＋ `.line-clamp`（legacy 上下文 →
//! display:block＋line-clamp:Count(3)；border 10、fs40、内容 span×40，帧高
//! = 物理宽 = 边框 20 + 行×40）：
//! - 5 行 lc：预算 3 → 行 4/5 驻留（end=边界 130），lc 帧高 220 → **140**；
//!   G5 嵌套 descend first = 140−行1end50+leaf20 = 110 → div1 x = **95**（驻
//!   留前 220−50+20 = 190 → 175）；last = kids.last end 对齐边界合成 30 →
//!   div1 x = **15**（行 min(N,cap) 锚恒等，驻留前后不变）；
//! - 2 行 lc：≤cap 不触发（extent 100）→ div1 x = **55** 恒等守卫；
//! - 3 行 lc：恰 cap 不驻留（extent 140）→ div1 x = **95** 恒等守卫。
//!
//! chrome 判例锚 offset-x（offsetParent = position:relative 的 .target）：
//! 105 / 25 / 65 / 105。引擎树内系 −10（.target padding，同 r6929 钉测）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

/// flex-align-baseline-line-clamp-002 样式表（与 WPT 页逐字同源）。
const CSS: &str = ".target{display:flex;inline-size:100px;position:relative;\
line-height:0;padding:10px;writing-mode:vertical-rl}\
.target>div{background:hotpink;font-size:30px}\
.line-clamp{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:3;\
line-clamp:3 no-ellipsis;border:solid 10px;font-size:40px !important;overflow:hidden}\
span{display:inline-block;width:1em;height:1em;outline:solid cyan 3px;outline-offset:-3px}";

/// 布局并返回第 `target_index` 个 .target 首子项 div1 的 x（树内系）。
/// FIXME(挂账): line-clamp 盒 LayoutBox 物理宽仍 220（taffy 帧高已 140）——
/// engine 侧 extent 重算/R3918 walk 轴向不对称（htb 收缩高、vrl 不收缩宽），
/// 预存 paint 层缺口本刀域外（002 断言只读 offset-x，由 G5 taffy 侧翻面）。
fn target_probe(target_index: usize) -> f32 {
    let html = format!(
        "<!DOCTYPE html><style>{CSS}</style><body>\
<div class=\"target\" style=\"align-items: first baseline;\"><div data-offset-x=\"105\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\"><span></span><br><span></span><br><span></span><br><span></span><br><span></span></div></div>\
<div class=\"target\" style=\"align-items: last baseline;\"><div data-offset-x=\"25\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\"><span></span><br><span></span><br><span></span><br><span></span><br><span></span></div></div>\
<div class=\"target\" style=\"align-items: first baseline;\"><div data-offset-x=\"65\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\"><span></span><br><span></span></div></div>\
<div class=\"target\" style=\"align-items: first baseline;\"><div data-offset-x=\"105\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\"><span></span><br><span></span><br><span></span></div></div>\
<div class=\"target\" style=\"align-items: first baseline;\"><div data-offset-x=\"105\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\"><div><span></span><br><span></span><br><span></span><br><span></span><br><span></span></div></div></div>\
<div class=\"target\" style=\"align-items: last baseline;\"><div data-offset-x=\"25\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\"><div><span></span><br><span></span><br><span></span><br><span></span><br><span></span></div></div></div>"
    );
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[Parser::parse_stylesheet(CSS)]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let targets: Vec<&LayoutBox> = {
        let mut stack: Vec<&LayoutBox> = vec![result.root.as_ref()];
        let mut found = Vec::new();
        while let Some(b) = stack.pop() {
            if let Some(id) = b.node_id
                && doc.get_attribute(id, "class").as_deref() == Some("target")
            {
                found.push(b);
            }
            for c in b.children.iter().rev() {
                stack.push(c);
            }
        }
        found
    };
    let t = targets.get(target_index).expect("target box exists");
    let div1 = t.children.first().expect("flex item box exists");
    div1.x
}

/// first 组 5 行形（extent 收缩翻面 95）＋ last 组恒等守卫 ＋ ≤cap/恰 cap 守卫
/// ＋嵌套块形（002 target7/8：lc>div>span×5，KV3 上界取 taffy 帧高后 110 不被
/// LB 旧值 60 钳断）。
#[test]
fn r6931_vertical_clamp_shrink() {
    let x_first_five = target_probe(0);
    let x_last_five = target_probe(1);
    let x_first_two = target_probe(2);
    let x_first_three = target_probe(3);
    let x_nested_first = target_probe(4);
    let x_nested_last = target_probe(5);
    assert!(
        (x_first_five - 95.0).abs() < 0.5,
        "R6931 first 基线组未随 extent 收缩（want 95 got {x_first_five}；\
         175 形＝descend 消费钳前 extent 220）",
    );
    assert!(
        (x_last_five - 15.0).abs() < 0.5,
        "R6931 last 基线组失守（want 15 got {x_last_five}；\
         驻留丢 leaf-half 时组锚错位）",
    );
    assert!(
        (x_first_two - 55.0).abs() < 0.5,
        "R6931 ≤cap 守卫失守（want 55 got {x_first_two}）",
    );
    assert!(
        (x_first_three - 95.0).abs() < 0.5,
        "R6931 恰 cap 守卫失守（want 95 got {x_first_three}）",
    );
    assert!(
        (x_nested_first - 95.0).abs() < 0.5,
        "R6931 嵌套块形 first 失守（want 95 got {x_nested_first}；\
         45 形＝KV3 上界消费 LB 旧宽 60 钳断合成链 110）",
    );
    assert!(
        (x_nested_last - 15.0).abs() < 0.5,
        "R6931 嵌套块形 last 失守（want 15 got {x_nested_last}）",
    );
}
