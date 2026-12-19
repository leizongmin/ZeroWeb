//! 刀 k383㊶ R6944 钉测：flex 基线组内 fieldset 项真基线重对齐（引擎后处理，
//! `flex_table_baseline::adjust_flex_fieldset_baseline_groups`）。
//!
//! 判例克隆（WPT 页 flex-align-baseline-fieldset-001/002/003 逐字同源，
//! 2 .target 全量 × 3 页）：chrome 判例锚 div offset-y 20/40（001 htb）、
//! offset-x 35/15（002 v-rl 镜式）、25/45（003 v-lr 直式），fieldset
//! offset 全 0。预修复 got：001 div y 10/50、002 x 29/5、003 x 15/49
//!（fieldset 伪基线 = 提取 content_x+首子 tbl 垃圾 → taffy 共享基线
//! 定位错位；勘形证据 .acceptance/wptfyi-css/k38340/fieldset-kanban.md +
//! scratch dump + k38344 probe）。HTML §15.3.12 + csswg-drafts#7656：
//! fieldset 基线 = 匿名 content box 基线（legend 不参与基线候选），band
//! = max(border 10, legend 内容跨 20) = 20、content_start = 30；内容行
//! 基线 rel htb {20,40}/vm {10,30} → fs B_true htb 50/70、vm 40/60
//!（v-rl/v-lr 同值，legend 位置无关）；div d htb 30/vm 15（中央口径）；
//! v-rl w_ref = fs chrome 块轴跨 90（引擎垃圾宽 64 不消费）。
//!
//! 判例克隆 BODY 取 001 页 data-offset-y 属性形（002/003 同构页用
//! data-offset-x；属性对布局惰性，钉测锚走 want 数组）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

/// fieldset-001 样式表（与 WPT 页逐字同源；002/003 追加 .target
/// writing-mode 规则，勘形 dump 与真页引擎值逐位恒等实证）。
const CSS: &str = ".target{display:flex;position:relative;line-height:0}\
.target>div{background:hotpink;font-size:30px}\
fieldset{padding:10px;border:solid 10px;margin:0;font-size:20px}\
span{display:inline-block;width:1em;height:1em;\
outline:solid cyan 3px;outline-offset:-3px}";

/// 001/002/003 共用两 .target（与 WPT 页逐字同源：rowA first baseline
/// legend 前置、rowB last baseline legend 后置）。
const BODY: &str = "\
<div class=\"target\" style=\"align-items: first baseline;\">
  <div data-offset-y=\"20\"><span></span></div>
  <fieldset data-offset-y=\"0\">
    <legend><span></span></legend>
    <span></span><br><span></span>
  </fieldset>
</div>

<div class=\"target\" style=\"align-items: last baseline;\">
  <div data-offset-y=\"40\"><span></span></div>
  <fieldset data-offset-y=\"0\">
    <span></span><br><span></span>
    <legend><span></span></legend>
  </fieldset>
</div>";

/// 布局并返回第 `target_index` 个 .target 的 (div offset, fieldset offset)
///（树内系；htb 取 y、vm 取 x）。
fn target_probe(wm_rule: &str, target_index: usize) -> (f32, f32) {
    let css = format!("{CSS}{wm_rule}");
    let html = format!("<!DOCTYPE html><html><head><style>{css}</style></head><body>{BODY}</body></html>");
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
    let vm = !wm_rule.is_empty();
    let pos = |b: &LayoutBox| if vm { b.x } else { b.y };
    let div_pos = pos(t.children.first().expect("div item box"));
    let fs_pos = t
        .children
        .iter()
        .find(|c| {
            c.node_id
                .and_then(|id| doc.get(id))
                .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name() == "fieldset"))
        })
        .map(pos)
        .expect("fieldset item box");
    (div_pos, fs_pos)
}

/// 001 htb 全量锚：div y 20/40（重对齐后恰中 chrome 判例），fieldset y 恒
/// 0（伪深度最大项＝锚驻留行顶）。
#[test]
fn r6944_fieldset_flex_baseline_htb() {
    let wants = [20.0, 40.0];
    for (i, want) in wants.iter().enumerate() {
        let (div_pos, fs_pos) = target_probe("", i);
        assert!(
            (div_pos - want).abs() < 0.5,
            "R6944 001 target{i} div y 失守（want {want} got {div_pos}；10/50 形＝\
             fieldset 真基线重对齐未生效，20/40 形＝公式过）",
        );
        assert!(
            fs_pos.abs() < 0.5,
            "R6944 001 target{i} fieldset y 应驻留 0（锚定前提），got {fs_pos}",
        );
    }
}

/// 002 v-rl 镜式臂：div x 35/15，fieldset x 恒 0。
#[test]
fn r6944_fieldset_flex_baseline_vrl() {
    let wants = [35.0, 15.0];
    for (i, want) in wants.iter().enumerate() {
        let (div_pos, fs_pos) = target_probe(".target{writing-mode:vertical-rl}", i);
        assert!(
            (div_pos - want).abs() < 0.5,
            "R6944 002 target{i} div x 失守（want {want} got {div_pos}；29/5 形＝\
             镜式写位未生效，35/15 形＝公式过）",
        );
        assert!(
            fs_pos.abs() < 0.5,
            "R6944 002 target{i} fieldset x 应驻留 0（锚定前提），got {fs_pos}",
        );
    }
}

/// 003 v-lr 直式臂：div x 25/45，fieldset x 恒 0。
#[test]
fn r6944_fieldset_flex_baseline_vlr() {
    let wants = [25.0, 45.0];
    for (i, want) in wants.iter().enumerate() {
        let (div_pos, fs_pos) = target_probe(".target{writing-mode:vertical-lr}", i);
        assert!(
            (div_pos - want).abs() < 0.5,
            "R6944 003 target{i} div x 失守（want {want} got {div_pos}；15/49 形＝\
             直式写位未生效，25/45 形＝公式过）",
        );
        assert!(
            fs_pos.abs() < 0.5,
            "R6944 003 target{i} fieldset x 应驻留 0（锚定前提），got {fs_pos}",
        );
    }
}

// kill-switch `ZW_R6944_FIELDSET_BASELINE=0` OFF 轮不设单测（进程内 set_var
// 不可靠——env 进程级快照 + libtest 并行线程污染，R3858 教训），由 solo
// A/B 外部运行验证。
