//! R6922G13：竖排（vertical-rl）flex 基线组嵌套镜像链钉测。
//!
//! chrome 实证锚（flex-align-baseline-flex-002 八方向 nowrap + overflow-002
//! 六变体联立拟合；b38 solo 40P/12P 与逐键 offset 全等）：
//! - vrl 嵌套节点 taffy 未翻译帧 X=inline/Y=block，物理水平前进量 = 块轴镜像
//!   位 `父块幅 −(kid block 位 + kid block 幅) − kid margin-block-start`
//!   （vrl mbs = CSS margin-right；taffy 未翻译帧不落 margin 位移，须按样式
//!   回加，负值合法）；
//! - 合成链（链上出现过块级子）钳位 `[0, w−ml−mr]`（overflow-002 T3 −200
//!   实证上界 130−10−10 = 110；T5 +200 下界 0），纯行内叶链不钳；
//! - reverse 方向嵌套容器（RowReverse/ColumnReverse）主轴起点在 taffy 序尾
//!   ——first 链取 DOM 尾子（flex-002 T3 row-reverse：取 div30 时 plain
//!   x=20，误取 div10 则 30，钉测可判别）；
//! - 含合成基线成员的组恒贴 cross-start（左冲），B = max(ml+bx)、x = B−bx。
//!
//! 断言换算：WPT `offsetLeft = 布局树 x + 10`（target padding 10）。样式全
//! 内联（单测 helper 不解析 `<style>` 表，同 r6922g12_nested_baseline_chain_
//! pin 口径）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_style_system::StyleSystem;

/// 布局并返回目标元素盒（容器内容盒系坐标）——兄弟钉测各自内联，不跨文件共享。
fn box_of(html: &str, id: &str) -> LayoutBox {
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let target = doc.get_element_by_id(id).expect("node exists");
    let mut stack: Vec<&LayoutBox> = vec![result.root.as_ref()];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(target) {
            return b.clone();
        }
        stack.extend(b.children.iter());
    }
    panic!("box for {id} not found");
}

fn assert_close(label: &str, got: f32, want: f32) {
    assert!((got - want).abs() < 0.5, "{label}: want {want} got {got}");
}

const SPAN: &str = r#"<span style="display:inline-block; width:1em; height:1em;"></span>"#;

/// overflow-002 vrl 形态内联化（复刻该页 `<style>` 表）：vrl target（行盒
/// plain 2 span + overflow:hidden inner 包同构 div）。
fn vrl_page(align: &str, inner_div_style: &str) -> String {
    format!(
        r#"<html><body>
<div id="t" style="display:flex; line-height:0; font-size:20px; inline-size:300px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:{align};">
  <div id="plain">{SPAN}<br>{SPAN}</div>
  <div id="inner" style="overflow:hidden; inline-size:100px; block-size:80px; margin:10px; border:solid 5px; padding:10px; font-size:30px;">
    <div style="{inner_div_style}">{SPAN}<br>{SPAN}</div>
  </div>
</div>
</body></html>"#
    )
}

/// V1 形态（overflow-002 T1，first baseline 无 margin）：inner 合成链
/// bx = 35 + 30 + 15 = 80、plain 行内叶链 bx = 20 + 10 = 30（均不越钳位界）。
/// 组 B = max(0+30, 10+80) = 90 → plain x=60（offset 70）、inner x=10
///（offset 20）——chrome want 全等。
#[test]
fn r6922g13_vrl_row_first_nested_chain_v1() {
    let html = vrl_page("first baseline", "");
    let plain = box_of(&html, "plain");
    let inner = box_of(&html, "inner");
    assert_close("V1 plain x", plain.x, 60.0);
    assert_close("V1 inner x", inner.x, 10.0);
}

/// V3 形态（overflow-002 T3，first baseline + 内层 div `margin-block-start:
/// -200px`）：镜像前进量回加负 mbs → bx 原值 280 出上界 → 钳 130−10−10 = 110
/// → B = max(0+30, 10+110) = 120 → plain x=90（offset 100）、inner x=10
///（offset 20）。
#[test]
fn r6922g13_vrl_chain_mbs_ceiling_v3() {
    let html = vrl_page("first baseline", "margin-block-start:-200px;");
    let plain = box_of(&html, "plain");
    let inner = box_of(&html, "inner");
    assert_close("V3 plain x", plain.x, 90.0);
    assert_close("V3 inner x", inner.x, 10.0);
}

/// V5 形态（overflow-002 T5，first baseline + `margin-block-start: 200px`）：
/// bx 原值 −120 出下界 → 钳 0 → B = max(0+30, 10+0) = 30 → plain x=0
///（offset 10）、inner x=30（offset 40）。
#[test]
fn r6922g13_vrl_chain_mbs_floor_v5() {
    let html = vrl_page("first baseline", "margin-block-start:200px;");
    let plain = box_of(&html, "plain");
    let inner = box_of(&html, "inner");
    assert_close("V5 plain x", plain.x, 0.0);
    assert_close("V5 inner x", inner.x, 30.0);
}

/// flex-002 T3 形态（row-reverse 嵌套 flex，first baseline）：reverse 容器
/// 主轴起点在序尾 → first 链取 DOM 尾子 div30（fs30）：inner bx = 15+0+15
/// = 30、plain 单 span 叶 bx = 10 → B = max(0+10, 0+30) = 30 → plain x=20
///（offset 30）、inner x=0（offset 10）。误取 div10（bx=40）则 plain x=30
/// ——钉测判别选子方向。
#[test]
fn r6922g13_vrl_reverse_direction_selection_t3() {
    let html = format!(
        r#"<html><body>
<div id="t" style="display:flex; line-height:0; font-size:20px; inline-size:200px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:first baseline;">
  <div id="plain">{SPAN}</div>
  <div id="inner" style="display:flex; border:solid 5px; padding:10px; flex-direction:row-reverse;">
    <div style="font-size:10px;">{SPAN}</div>
    <div style="font-size:30px;">{SPAN}</div>
  </div>
</div>
</body></html>"#
    );
    let plain = box_of(&html, "plain");
    let inner = box_of(&html, "inner");
    assert_close("T3 plain x", plain.x, 20.0);
    assert_close("T3 inner x", inner.x, 0.0);
}
