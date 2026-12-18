//! 刀 k383㉜ R6933 钉测：v-lr 转置 clamp 切片链——前进量 = 帧 y + kid
//! margin-block-start（行内位/上边框伪影不进基线链；taffy 块布局把 kid mbs
//! 落帧 X，y+mbs 复原真块位）＋ park/extent/预算
//! 切片链门对 v-lr 放行（帧级行柱同构，镜像只在物理提取层）。
//!
//! 判例克隆（与 WPT 页 flex-align-baseline-line-clamp-003 逐字同源，002 的
//! v-lr 孪生页）：CSS 同 002 仅 writing-mode: vertical-lr；12 组 .target 全量：
//! - 5 行 lc（first/last）：预算 3 → 行 4/5 驻留，extent 收缩 → first **15**
//!   （预修复 55 形＝advance 消费 x+y 把行内位/上边框伪影计入基线链）＋
//!   last **95**（预修复 5/185 形＝park 门显式排除 vlr 驻留失效）；
//! - 2 行 lc：≤cap 不触发 → first **15** ＋ last **55** 恒等守卫；
//! - 3 行 lc：恰 cap 不驻留 → first **15** ＋ last **95** 恒等守卫；
//! - 包裹 div 5 行 / 首行后嵌套 div / 行内块 i>div 三族嵌套形：预算下传帧级
//!   通用 → first **15** ＋ last **95**（预修复 45/125 形＝嵌套预算竖排域
//!   未下传）。
//!
//! chrome 判例锚 offset-x（offsetParent = position:relative 的 .target）：
//! 25 / 105 / 25 / 65 / 25 / 105 ×2 ＋ 嵌套三族 25 / 105。引擎树内系 −10
//! （.target padding，同 r6931 钉测）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

/// flex-align-baseline-line-clamp-003 样式表（与 WPT 页逐字同源，002 仅
/// writing-mode 差异）。
const CSS: &str = ".target{display:flex;inline-size:100px;position:relative;\
line-height:0;padding:10px;writing-mode:vertical-lr}\
.target>div{background:hotpink;font-size:30px}\
.line-clamp{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:3;\
line-clamp:3 no-ellipsis;border:solid 10px;font-size:40px !important;overflow:hidden}\
span{display:inline-block;width:1em;height:1em;outline:solid cyan 3px;outline-offset:-3px}";

/// 布局并返回第 `target_index` 个 .target 首子项 div1 的 x（树内系）。
/// FIXME(挂账): line-clamp 盒 LayoutBox 物理宽在 v-lr 轴仍泄漏帧宽（同
/// r6931 钉测挂账 paint-extent 缺陷族），003 断言只读 offset-x 由 G5 taffy
/// 侧翻面，不直接致败。
fn target_probe(target_index: usize) -> f32 {
    const LC5: &str = "<span></span><br><span></span><br><span></span><br><span></span><br><span></span>";
    const LC2: &str = "<span></span><br><span></span>";
    const LC3: &str = "<span></span><br><span></span><br><span></span>";
    let html = format!(
        "<!DOCTYPE html><style>{CSS}</style><body>\
<div class=\"target\" style=\"align-items: first baseline;\"><div data-offset-x=\"25\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\">{LC5}</div></div>\
<div class=\"target\" style=\"align-items: last baseline;\"><div data-offset-x=\"105\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\">{LC5}</div></div>\
<div class=\"target\" style=\"align-items: first baseline;\"><div data-offset-x=\"25\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\">{LC2}</div></div>\
<div class=\"target\" style=\"align-items: last baseline;\"><div data-offset-x=\"65\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\">{LC2}</div></div>\
<div class=\"target\" style=\"align-items: first baseline;\"><div data-offset-x=\"25\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\">{LC3}</div></div>\
<div class=\"target\" style=\"align-items: last baseline;\"><div data-offset-x=\"105\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\">{LC3}</div></div>\
<div class=\"target\" style=\"align-items: first baseline;\"><div data-offset-x=\"25\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\"><div>{LC5}</div></div></div>\
<div class=\"target\" style=\"align-items: last baseline;\"><div data-offset-x=\"105\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\"><div>{LC5}</div></div></div>\
<div class=\"target\" style=\"align-items: first baseline;\"><div data-offset-x=\"25\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\"><span></span><div><span></span><br><span></span><br><span></span><br><span></span></div></div></div>\
<div class=\"target\" style=\"align-items: last baseline;\"><div data-offset-x=\"105\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\"><span></span><div><span></span><br><span></span><br><span></span><br><span></span></div></div></div>\
<div class=\"target\" style=\"align-items: first baseline;\"><div data-offset-x=\"25\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\"><span></span><br><i><span></span><div><span></span><br><span></span><br><span></span></div></i></div></div>\
<div class=\"target\" style=\"align-items: last baseline;\"><div data-offset-x=\"105\"><span></span></div>\
<div class=\"line-clamp\" data-offset-x=\"10\"><span></span><br><i><span></span><div><span></span><br><span></span><br><span></span></div></i></div></div>"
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

/// 003 页 12 组全量锚（树内系＝页值−10）：first 组全 15 ＋ last 组 95，
/// 2 行 last 55（≤cap 恒等守卫）。
#[test]
fn r6933_vertical_clamp_vlr_chain() {
    let wants = [15.0, 95.0, 15.0, 55.0, 15.0, 95.0, 15.0, 95.0, 15.0, 95.0, 15.0, 95.0];
    for (i, want) in wants.iter().enumerate() {
        let got = target_probe(i);
        assert!(
            (got - want).abs() < 0.5,
            "R6933 target{i} 失守（want {want} got {got}；55/95 形＝前进量消费 \
             x+y 伪影或 park/预算门未放行 v-lr）",
        );
    }
}
