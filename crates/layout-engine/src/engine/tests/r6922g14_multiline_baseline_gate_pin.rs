//! R6922G14：竖排多行 flex 基线组单行门钉测。
//!
//! `g5_multi_line` 单行判据 = 流内 item 主轴外尺寸总和 > 容器主轴内容盒
//!（css-flexbox-1 §7.2 行拟合口径）。gen6 原判用事后盒位（每 item y+h ≤
//! 内容盒）——taffy 已换行的容器逐行都装得下，判恒单行 → G5 组装臂把跨行
//! 基线子并成单组摆回首行位（multiline-align-self 34/36/42/44 gen5 回归
//! 实证：wrap 页行 B 基线子 expected offsetLeft 35 / got 5）。
//!
//! 三层事实（multiline-align-self `.flexbox 34`，offsetLeft = 布局树 x）：
//! - 真页（48 容器全文档）修后 offsetLeft 5/35 全过（b41 电池 recon +4 实
//!   证）；同容器**隔离**单测下引擎树给 0/30（taffy 逐行 start 位，孪生精
//!   确复刻探针 g14 时代勘形）——5/35 的全页值经文档语境测量路径产生
//!   （语境依赖挂账独立勘形轮，先于本刀存在）。故本钉测只锚「跨行不再
//!   并组」这一门行为：旧门 a1=b1=5（单组摆首行位），修后 a1=0、b1=30
//!   （各行独立落位）。
//! - nowrap 单行 / wrap 但总和装得下（de-facto 单行）：G5 照常参与，基线
//!   组 B = max(ml+bx) = 10 → 全组 x = 5（门改不得误杀单行容器）。
//!
//! 样式全内联（单测 helper 不解析 `<style>` 表，同 r6922g13 钉测口径）。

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

/// 页 `.flexbox 34` 缩小版（vertical-lr row wrap，height 30 → 每行 3 项 ×
/// 10px 主轴幅，行 cross 幅 = 30）：隔离态引擎树各行基线子独立落位——
/// 行 A 贴本行 cross-start（x=0）、行 B 贴行 B cross-start（x=30）。旧门
/// （事后盒位判恒单行）会把两行基线子并成单组全摆 x=5——本断言即门回归
/// 判别器。
#[test]
fn r6922g14_vlr_wrap_multiline_baseline_per_line() {
    let html = r#"<html><body>
<div id="t" style="display:flex; flex-wrap:wrap; writing-mode:vertical-lr; align-content:flex-start; height:30px;">
  <div id="a1" style="flex: 1 10px; width:10px; align-self:baseline;"></div>
  <div id="a2" style="flex: 1 10px; width:10px; align-self:baseline; margin-block-start:5px;"></div>
  <div style="flex: 1 10px; width:30px; align-self:flex-start;"></div>
  <div id="b1" style="flex: 1 10px; width:10px; align-self:baseline;"></div>
  <div id="b2" style="flex: 1 10px; width:10px; align-self:baseline; margin-block-start:5px;"></div>
  <div style="flex: 1 10px; width:30px; align-self:flex-start;"></div>
</div>
</body></html>"#;
    let a1 = box_of(html, "a1");
    let b1 = box_of(html, "b1");
    assert_close("wrap line-A baseline x (own line start)", a1.x, 0.0);
    assert_close("wrap line-B baseline x (own line start)", b1.x, 30.0);
}

/// nowrap 同构（单行）：G5 照常参与，跨项基线组 B = max(ml+bx) = 10 →
/// 全组 x = 5（门改不得影响单行容器既有落位）。
#[test]
fn r6922g14_vlr_nowrap_baseline_group_unchanged() {
    let html = r#"<html><body>
<div id="t" style="display:flex; writing-mode:vertical-lr; align-content:flex-start; height:70px;">
  <div id="a1" style="flex: 1 10px; width:10px; align-self:baseline;"></div>
  <div id="a2" style="flex: 1 10px; width:10px; align-self:baseline; margin-block-start:5px;"></div>
  <div style="flex: 1 10px; width:30px; align-self:flex-start;"></div>
  <div id="b1" style="flex: 1 10px; width:10px; align-self:baseline;"></div>
  <div id="b2" style="flex: 1 10px; width:10px; align-self:baseline; margin-block-start:5px;"></div>
  <div style="flex: 1 10px; width:30px; align-self:flex-start;"></div>
</div>
</body></html>"#;
    let a1 = box_of(html, "a1");
    let b1 = box_of(html, "b1");
    assert_close("nowrap baseline x (first)", a1.x, 5.0);
    assert_close("nowrap baseline x (fourth)", b1.x, 5.0);
}

/// wrap 声明但主轴总和装得下（de-facto 单行）：门必须仍判单行、G5 照常
/// 参与（flex-002 vrl wrap 单行目标 gen6 门意图），基线组 x = 5。
#[test]
fn r6922g14_vlr_wrap_defacto_single_line_g5_runs() {
    let html = r#"<html><body>
<div id="t" style="display:flex; flex-wrap:wrap; writing-mode:vertical-lr; align-content:flex-start; height:70px;">
  <div id="a1" style="flex: 1 10px; width:10px; align-self:baseline;"></div>
  <div id="a2" style="flex: 1 10px; width:10px; align-self:baseline; margin-block-start:5px;"></div>
  <div style="flex: 1 10px; width:30px; align-self:flex-start;"></div>
  <div id="b1" style="flex: 1 10px; width:10px; align-self:baseline;"></div>
  <div id="b2" style="flex: 1 10px; width:10px; align-self:baseline; margin-block-start:5px;"></div>
  <div style="flex: 1 10px; width:30px; align-self:flex-start;"></div>
</div>
</body></html>"#;
    let a1 = box_of(html, "a1");
    let b1 = box_of(html, "b1");
    assert_close("de-facto single-line baseline x (first)", a1.x, 5.0);
    assert_close("de-facto single-line baseline x (fourth)", b1.x, 5.0);
}
