//! 刀 k383㉞ R6932 钉测：flex 基线组内 table 根项真基线重对齐 vm 转置伴生
//! （`flex_table_baseline::adjust_flex_table_baseline_groups` vm 臂）。
//!
//! 判例克隆（WPT 页 flex-align-baseline-table-002/003 逐字同源，各 2
//! .target 全量）：chrome 判例锚 div offset-x 115/65（v-rl）/45/95（v-lr）、
//! table offset-x 全 0。预修复 got 16/2（v-rl）/2/16（v-lr）（引擎 vm 表
//! 内部盒几何 htb 式垃圾——caption 不占栈、行跨 38≠50、cell 基线位移未施
//! ——共享基线定位全组错位）。深度改由 chrome 算术导出（勘形 scratch
//! dump 2026-12-18）：表 chrome 跨 180 = caption 栈 40+40 + 行跨 50×2，
//! B_first/B_last = 65/115，div d=20，重对齐后 div x 恰中锚。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

/// table-002/003 样式表（与 WPT 页逐字同源）。
const CSS: &str = ".target{display:flex;position:relative;writing-mode:WM}\
.target>div,.target td{background:hotpink;font-size:20px;line-height:0}\
.target table{border-spacing:0}\
.target td{padding:5px;min-width:5px;min-height:5px}\
.target caption{margin:10px;background:lime;block-size:20px}\
.target span{display:inline-block;width:1em;height:1em;\
outline:solid cyan 3px;outline-offset:-3px}";

/// 各 .target 除 writing-mode/锚外与 WPT 页逐字同源（两页 body 全同）。
const BODY: &str = "\
<div class=\"target\" style=\"align-items: first baseline;\">
  <div data-offset-x=\"X1\"><span></span></div>
  <table data-offset-x=\"0\">
    <caption>top</caption>
    <tr style=\"vertical-align: baseline;\">
      <td style=\"font-size: 10px;\"><span></span><br><span></span></td>
      <td><span></span><br><span></span></td>
    </tr>
    <tr style=\"vertical-align: baseline;\">
      <td><span></span><br><span></span></td>
      <td style=\"font-size: 10px;\"><span></span><br><span></span></td>
    </tr>
    <caption style=\"caption-side: bottom;\">bottom</caption>
  </table>
</div>

<div class=\"target\" style=\"align-items: last baseline;\">
  <div data-offset-x=\"X2\"><span></span></div>
  <table data-offset-x=\"0\">
    <caption>top</caption>
    <tr style=\"vertical-align: baseline;\">
      <td style=\"font-size: 10px;\"><span></span><br><span></span></td>
      <td><span></span><br><span></span></td>
    </tr>
    <tr style=\"vertical-align: baseline;\">
      <td><span></span><br><span></span></td>
      <td style=\"font-size: 10px;\"><span></span><br><span></span></td>
    </tr>
    <caption style=\"caption-side: bottom;\">bottom</caption>
  </table>
</div>";

/// 布局并返回第 `target_index` 个 .target 的 (首子 div x, table x)（树内系）。
fn target_probe(writing_mode: &str, wants: [f32; 2], target_index: usize) -> (f32, f32) {
    let css = CSS.replace("WM", writing_mode);
    let body = BODY
        .replace("X1", &wants[0].to_string())
        .replace("X2", &wants[1].to_string());
    let html = format!("<!DOCTYPE html><html><head><style>{css}</style></head><body>{body}</body></html>");
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[Parser::parse_stylesheet(&css)]);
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
    let div_x = t.children.first().expect("div item box").x;
    let table_x = t
        .children
        .iter()
        .find(|c| {
            c.node_id
                .and_then(|id| doc.get(id))
                .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name() == "table"))
        })
        .map(|b| b.x)
        .expect("table item box");
    (div_x, table_x)
}

/// 002/003 全量锚：div x 115/65（v-rl）/45/95（v-lr）（重对齐后恰中 chrome
/// 判例），table x 恒 0（definer 锚定）。预修复 got 16/2/2/16。
#[test]
fn r6932_vm_table_flex_baseline_realign() {
    for (wm, wants) in [("vertical-rl", [115.0, 65.0]), ("vertical-lr", [45.0, 95.0])] {
        for (i, want) in wants.iter().enumerate() {
            let (div_x, table_x) = target_probe(wm, wants, i);
            assert!(
                (div_x - want).abs() < 0.5,
                "R6932 {wm} target{i} div x 失守（want {want} got {div_x}；16/2/2/16 形＝\
                 vm 表真基线重对齐未生效，{want} 形＝公式过）",
            );
            assert!(
                table_x.abs() < 0.5,
                "R6932 {wm} target{i} table x 应驻留 0（definer 锚定），got {table_x}",
            );
        }
    }
}
