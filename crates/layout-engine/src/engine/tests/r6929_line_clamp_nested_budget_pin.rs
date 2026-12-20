//! 刀 k383㉙ R6929 钉测：line-clamp 嵌套块逐行预算下传——块链经
//! `LayoutInput.line_clamp_budget` 下传剩余预算 R（预算 − 已见行数）、子块容器
//! 经 `LayoutOutput.lines_consumed` 回报切片后可见行数 min(内见行, R)，父链按
//! 回报递减；末可见行落在嵌套块内部时 last 基线不再按未裁内容深锚。
//!
//! 判例克隆（与 WPT 页逐字同源）：flex-align-baseline-line-clamp-001 嵌套形
//! 判例——`.target`（flex 行域，padding 10，line-height:0）两块项：div（fs30
//! 空 inline-block span，基线深度 30）＋ `.line-clamp`（R3791 legacy 上下文 →
//! display:block＋line-clamp:Count(3)；border 10、fs40、内容 span×40）：
//! - wrapping div：lc 唯一子 div 内含 5 行（span×br 交替），预算 3 → 子切片
//!   3 行、回报 3，lc last = 整体第 3 行基线 120＋border 10 = 130 → div y =
//!   10+130−30 = **110**；descent 缺失（子按未裁第 5 行导出）时 got = 190；
//! - nested div after first line：lc 子 [span(1 行), div(4 行)]，span 耗 1 后
//!   div 继承 R=2 → 切片前 2 行回报 2，lc last = 第 3 行（div 内第 2 行）→
//!   div y = **110**；
//! - block within inline：lc 子 [span, br, i(span+div(3 行))]，span 耗 1 →
//!   i 继承 R=2、内 div 再继承 R=1 → 切片 1 行，lc last = 第 3 行（div 第 1
//!   行）→ div y = **110**；
//! - ≤cap 守卫：wrapping div 内 2 行 ≤ 预算 3，descent 不扰动 ≤cap 行为 →
//!   div y = 70（钳不触发的恒等判例）。
//!
//! chrome 判例锚 offsetTop（offsetParent = position:relative 的 .target）：
//! first 组 30；last 组嵌套三形 110；≤cap 守卫 70。引擎树内系 −10（.target
//! padding，同 r6928 钉测）：20 / 100 / 60。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

/// flex-align-baseline-line-clamp-001 样式表（与 WPT 页逐字同源）。
const CSS: &str = ".target{display:flex;inline-size:100px;position:relative;\
line-height:0;padding:10px}\
.target>div{background:hotpink;font-size:30px}\
.line-clamp{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:3;\
line-clamp:3 no-ellipsis;border:solid 10px;font-size:40px !important;overflow:hidden}\
span{display:inline-block;width:1em;height:1em;outline:solid cyan 3px;outline-offset:-3px}";

/// 布局并返回第 `target_index` 个 .target 首子项（基线断言 div）的 y（树内相对系）。
fn first_div_y(target_index: usize) -> f32 {
    let html = format!(
        "<!DOCTYPE html><style>{CSS}</style><body>\
<div class=\"target\" style=\"align-items: first baseline;\"><div data-offset-y=\"30\"><span></span></div>\
<div class=\"line-clamp\"><div><span></span><br><span></span><br><span></span><br><span></span><br><span></span></div></div></div>\
<div class=\"target\" style=\"align-items: last baseline;\"><div data-offset-y=\"110\"><span></span></div>\
<div class=\"line-clamp\"><div><span></span><br><span></span><br><span></span><br><span></span><br><span></span></div></div></div>\
<div class=\"target\" style=\"align-items: last baseline;\"><div data-offset-y=\"110\"><span></span></div>\
<div class=\"line-clamp\"><span></span><div><span></span><br><span></span><br><span></span><br><span></span></div></div></div>\
<div class=\"target\" style=\"align-items: last baseline;\"><div data-offset-y=\"110\"><span></span></div>\
<div class=\"line-clamp\"><span></span><br><i><span></span><div><span></span><br><span></span><br><span></span></div></i></div></div>\
<div class=\"target\" style=\"align-items: last baseline;\"><div data-offset-y=\"70\"><span></span></div>\
<div class=\"line-clamp\"><div><span></span><br><span></span></div></div></div>"
    );
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[Parser::parse_stylesheet(CSS)]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let targets: Vec<_> = {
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
    targets
        .get(target_index)
        .and_then(|t| t.children.first())
        .expect("flex item box exists")
        .y
}

/// first 组守卫（嵌套 wrapping div 形，预算内恒不裁）＋ last 组嵌套三形判别
///（descent 后 want 100）＋ ≤cap wrapping div 守卫（want 60）。
#[test]
fn r6929_line_clamp_nested_budget_descent() {
    let y_first_wrapped = first_div_y(0);
    let y_last_wrapping_div = first_div_y(1);
    let y_last_nested_after_span = first_div_y(2);
    let y_last_block_in_inline = first_div_y(3);
    let y_last_within_cap = first_div_y(4);
    assert!(
        (y_first_wrapped - 20.0).abs() < 0.5,
        "R6929 first 基线组失守（want 20 got {y_first_wrapped}）",
    );
    assert!(
        (y_last_wrapping_div - 100.0).abs() < 0.5,
        "R6929 wrapping div 切片失守（want 100 got {y_last_wrapping_div}；\
         180 形＝子按未裁末行导出、无逐行下传）",
    );
    assert!(
        (y_last_nested_after_span - 100.0).abs() < 0.5,
        "R6929 span+div 行数递减失守（want 100 got {y_last_nested_after_span}；\
         R 未随 span 消耗递减时 div 切 3 行深锚）",
    );
    assert!(
        (y_last_block_in_inline - 100.0).abs() < 0.5,
        "R6929 block-in-inline 链下传失守（want 100 got {y_last_block_in_inline}）",
    );
    assert!(
        (y_last_within_cap - 60.0).abs() < 0.5,
        "R6929 ≤cap 守卫失守（want 60 got {y_last_within_cap}）",
    );
}
