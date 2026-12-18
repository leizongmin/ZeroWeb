//! 刀 k383㉝ R6926 钉测：flex 基线组内 table 根项真基线重对齐（引擎后处理，
//! `flex_table_baseline::adjust_flex_table_baseline_groups`）。
//!
//! 判例克隆（WPT 页 flex-align-baseline-table-001 逐字同源，4 .target 全量）：
//! chrome 判例锚 div offset-y 45/95/20/70、table offset-y 全 0。预修复 got
//! 6/206/210/210（table 项伪深度 = taffy 垃圾高度 → 共享基线定位全组错位）。
//! 勘形证据 .acceptance/wptfyi-css/k38334/：表真基线深度 T1-T4 =
//! 65/115/40/90（caption 栈 +mt+mb 修正 / 各 cell 首行基线 max / 空行
//! cy+ch / 空行 行高−(bt+pt+min-h)），div 深度 20，重对齐后 div y =
//! B_true − 20 恰中锚。
//!
//! 转置孪生页 002/003（vertical-rl/lr）留独立刀：引擎 v-rl 表内部几何另有
//! 转置怪相（caption 宽 18≠20、cell 基线位移未施），htb-only 守卫不触。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

/// table-001 样式表（与 WPT 页逐字同源）。
const CSS: &str = ".target{display:flex;position:relative}\
.target>div,.target td{background:hotpink;font-size:20px;line-height:0}\
.target table{border-spacing:0}\
.target td{padding:5px;min-width:5px;min-height:5px}\
.target caption{margin:10px;background:lime;block-size:20px}\
.target span{display:inline-block;width:1em;height:1em;\
outline:solid cyan 3px;outline-offset:-3px}";

/// table-001 四 .target（与 WPT 页逐字同源）。
const BODY: &str = "\
<div class=\"target\" style=\"align-items: first baseline;\">
  <div data-offset-y=\"45\"><span></span></div>
  <table data-offset-y=\"0\">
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
  <div data-offset-y=\"95\"><span></span></div>
  <table data-offset-y=\"0\">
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

<div class=\"target\" style=\"align-items: first baseline;\">
  <div data-offset-y=\"20\"><span></span></div>
  <table data-offset-y=\"0\">
    <tr>
      <td style=\"border: solid 10px;\"></td>
      <td style=\"border: solid 5px;\"></td>
      <td style=\"border: solid 20px;\"></td>
    </tr>
    <tr>
      <td style=\"border: solid 10px;\"></td>
      <td style=\"border: solid 5px;\"></td>
      <td style=\"border: solid 20px;\"></td>
    </tr>
  </table>
</div>

<div class=\"target\" style=\"align-items: last baseline;\">
  <div data-offset-y=\"70\"><span></span></div>
  <table data-offset-y=\"0\">
    <tr>
      <td style=\"border: solid 10px;\"></td>
      <td style=\"border: solid 5px;\"></td>
      <td style=\"border: solid 20px;\"></td>
    </tr>
    <tr>
      <td style=\"border: solid 10px;\"></td>
      <td style=\"border: solid 5px;\"></td>
      <td style=\"border: solid 20px;\"></td>
    </tr>
  </table>
</div>";

/// 布局并返回第 `target_index` 个 .target 的 (首子 div y, table y)（树内系）。
fn target_probe(target_index: usize) -> (f32, f32) {
    let html = format!("<!DOCTYPE html><html><head><style>{CSS}</style></head><body>{BODY}</body></html>");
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
    let div_y = t.children.first().expect("div item box").y;
    let table_y = t
        .children
        .iter()
        .find(|c| {
            c.node_id
                .and_then(|id| doc.get(id))
                .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name() == "table"))
        })
        .map(|b| b.y)
        .expect("table item box");
    (div_y, table_y)
}

/// 004 全量锚：div y 45/95/20/70（重对齐后恰中 chrome 判例），table y 恒 0
///（伪深度最大项＝definer 驻留行顶）。
#[test]
fn r6926_table_flex_baseline_realign() {
    let wants = [45.0, 95.0, 20.0, 70.0];
    for (i, want) in wants.iter().enumerate() {
        let (div_y, table_y) = target_probe(i);
        assert!(
            (div_y - want).abs() < 0.5,
            "R6926 target{i} div y 失守（want {want} got {div_y}；6/206/210/210 形＝\
             表真基线重对齐未生效，45/95/20/70 形＝公式过）",
        );
        assert!(
            table_y.abs() < 0.5,
            "R6926 target{i} table y 应驻留 0（definer 锚定），got {table_y}",
        );
    }
}
