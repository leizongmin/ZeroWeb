//! 刀 k383㉘ R6928 钉测：line-clamp Count(n) 盒 last 基线取预算内末个可见行
//! 盒（叶测量通道，与 R2431 `apply_line_clamp_cap` 截断语义同源）——flex 基
//! 线组消费钳后基线，同组项不再按未裁内容深锚错推。
//!
//! 判例克隆（与 WPT 页样式逐字同源）：flex-align-baseline-line-clamp-001
//! Five lines / Two lines 判例——`.target`（flex 行域，padding 10，
//! line-height:0）两块项：div（fs30 空 inline-block span，基线深度 30）＋
//! `.line-clamp`（R3791 legacy 上下文 → display:block＋line-clamp:Count(3)；
//! border 10、fs40、5 行 span×40 内容）：
//! - first baseline 组：lc 首行基线 50（预算内，恒不裁）→ div y = 30；
//! - last baseline 组（5 行 > cap 3）：末可见行 = 第 3 行基线 120＋border
//!   10 = 130 → div y = 10+130−30 = **110**；flavor 丢失（消费未裁第 5 行
//!   210）时 got = 190，判别域 80px；
//! - last baseline 组（2 行 ≤ cap 3）：钳不触发，物理末行 = 第 2 行基线
//!   90 → div y = 70（钳不改变 ≤cap 行为的守卫判例）。
//!
//! chrome 判例锚 offsetTop（offsetParent = position:relative 的 .target）：
//! 30 / 110 / 70。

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
    let five_lines = "<span></span><br><span></span><br><span></span><br><span></span><br><span></span>";
    let html = format!(
        "<!DOCTYPE html><style>{CSS}</style><body>\
<div class=\"target\" style=\"align-items: first baseline;\"><div data-offset-y=\"30\"><span></span></div>\
<div class=\"line-clamp\">{five_lines}</div></div>\
<div class=\"target\" style=\"align-items: last baseline;\"><div data-offset-y=\"110\"><span></span></div>\
<div class=\"line-clamp\">{five_lines}</div></div>\
<div class=\"target\" style=\"align-items: last baseline;\"><div data-offset-y=\"70\"><span></span></div>\
<div class=\"line-clamp\"><span></span><br><span></span></div></div>"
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

/// 样式级钉测：legacy `-webkit-line-clamp` 经 R3791 上下文合并进标准槽位，
/// `.line-clamp` 元素 computed.line_clamp = Count(3)（基线预算切片的前置通道）。
#[test]
fn r6928_line_clamp_computed_count() {
    let doc = zero_dom::parse_html(
        "<!DOCTYPE html><style>.line-clamp{display:-webkit-box;-webkit-box-orient:vertical;\
-webkit-line-clamp:3;line-clamp:3 no-ellipsis;border:solid 10px}</style>\
<body><div id=\"lc\" class=\"line-clamp\"><span></span></div>",
    );
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(
        &doc,
        &[Parser::parse_stylesheet(
            ".line-clamp{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:3;\
line-clamp:3 no-ellipsis;border:solid 10px}",
        )],
    );
    let id = doc.get_element_by_id("lc").expect("line-clamp element exists");
    let s = styles.get(&id).expect("style computed");
    assert!(
        matches!(
            s.line_clamp,
            zero_style_system::property::types::LineClampComputedValue::Count(3)
        ),
        "R6928 computed.line_clamp 应为 Count(3)，实际 {:?}",
        s.line_clamp
    );
}

/// first baseline 组恒绿守卫＋last 组判别（cap 内 110；≤cap 守卫 70）。
#[test]
fn r6928_line_clamp_last_baseline_budget() {
    let y_first = first_div_y(0);
    let y_last_capped = first_div_y(1);
    let y_last_within_cap = first_div_y(2);
    assert!(
        (y_first - 20.0).abs() < 0.5,
        "R6928 first 基线组失守（want 20 got {y_first}）",
    );
    assert!(
        (y_last_capped - 100.0).abs() < 0.5,
        "R6928 last 基线 cap 切片失守（want 100 got {y_last_capped}；180 形＝消费未裁末行深锚）",
    );
    assert!(
        (y_last_within_cap - 60.0).abs() < 0.5,
        "R6928 ≤cap 守卫失守（want 60 got {y_last_within_cap}）",
    );
}
