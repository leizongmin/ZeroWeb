//! 刀 k383㉔ R6924 钉测：列域 x 基线通道（css-align-3 §9.2 竖排项列域基线共享
//! × css-writing-modes-3 行柱几何）。
//!
//! fixture = WPT flex-align-baseline-001（nowrap）/ 004（wrap-reverse）样式表
//! 逐字同源，6 个竖排 `line1<br>line2` 二柱项。钉面：
//! 1. facing 锚代数——END 组（v-rl first / v-lr last）锚 = S − max(outer−depth)、
//!    START 组锚 = max(depth)；wrap-reverse 组锚**公式形式**互换（组员不随换，
//!    此前按元组整体互换把对侧组公式结果发给本组＝004 got=want+5 恒差）；
//! 2. 锚几何 outer——收集期实测物理 border-box 交叉宽＋margin（R6924
//!    `column_cross_size` 通道；转置帧 size 槽是行进残值口径不可用）；
//! 3. x 基线导出——inline_finalization 竖排叶 x 钩（first/last 列心，
//!    content_w = n×lh 结构真值）。
//!
//! WPT 判例锚 offset-x：001 = 120/105/126/20/35/42、004 = 15/0/21/125/140/147。
//! kill-switch：ZW_FLEX_LEAF_BASELINE=0 整链旁路。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

/// WPT flex-align-baseline-001 样式表（逐字同源；004 仅多 `flex-wrap:wrap-reverse`）。
const CSS: &str = "#target{display:flex;%WRAP%flex-direction:column;align-items:last baseline;width:200px;border:solid 3px;position:relative}\
#target>:nth-child(1){margin-right:20px;padding-right:20px;font-size:20px;line-height:20px;align-self:first baseline;writing-mode:vertical-rl}\
#target>:nth-child(2){font-size:30px;line-height:30px;writing-mode:vertical-lr}\
#target>:nth-child(3){font-size:16px;line-height:16px;writing-mode:vertical-lr}\
#target>:nth-child(4){margin-left:20px;padding-left:20px;font-size:20px;line-height:20px;align-self:first baseline;writing-mode:vertical-lr}\
#target>:nth-child(5){font-size:30px;line-height:30px;writing-mode:vertical-rl}\
#target>:nth-child(6){font-size:16px;line-height:16px;writing-mode:vertical-rl}";

/// 布局并返回 #target 各直接子项的 x（offsetLeft 同基准）。
fn item_xs(wrap_reverse: bool) -> Vec<f32> {
    let css = if wrap_reverse {
        CSS.replace("%WRAP%", "flex-wrap:wrap-reverse;")
    } else {
        CSS.replace("%WRAP%", "")
    };
    let mut html = String::from("<!DOCTYPE html><style>");
    html.push_str(&css);
    html.push_str("</style><body><div id=target>");
    for _ in 0..6 {
        html.push_str("<div>line1<br>line2</div>");
    }
    html.push_str("</div>");
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[Parser::parse_stylesheet(&css)]);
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
    target
        .expect("target box exists")
        .children
        .iter()
        .map(|c| c.x)
        .collect()
}

/// k383㉔：nowrap 判例——END 组锚 S−max(outer−depth)=200−50=150（START 组锚
/// max(depth)=50），六项 x 与 WPT flex-align-baseline-001 data-offset-x 逐项同。
#[test]
fn r6924_column_baseline_001_xs() {
    assert_eq!(item_xs(false), vec![120.0, 105.0, 126.0, 20.0, 35.0, 42.0]);
}

/// k383㉔：wrap-reverse 判例——公式形式互换：END 组锚 = max(depth)=45、START
/// 组锚 = S−max(contrib)=155，六项 x 与 WPT flex-align-baseline-004 逐项同。
#[test]
fn r6924_column_baseline_004_wrap_reverse_xs() {
    assert_eq!(item_xs(true), vec![15.0, 0.0, 21.0, 125.0, 140.0, 147.0]);
}
