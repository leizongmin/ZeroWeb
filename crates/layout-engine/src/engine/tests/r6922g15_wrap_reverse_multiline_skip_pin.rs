//! R6922G15：竖排多行 wrap-reverse 跳过臂钉测（gen15 wrap 正向每行基线组
//! 位移臂的 wrap-only 门守护）。
//!
//! gen15 把 `g5_multi_line` 的整臂跳过收窄为 wrap-reverse：multi + `Wrap`
//! 进每行基线组臂（组 x = 行 cross-start + B−bx，multiline-align-self
//! 33/35/41/43 chrome 期望 5/35）；multi + `WrapReverse` 维持跳过——taffy
//! 逐行反向堆叠位与 chrome 贴行 start 翻转侧零位移位重合（真页
//! `.flexbox 34` 实证，见下）。若门误把 wrap-reverse 也放进 multi 分支，
//! 行 A 会被搬到正向 row-start 并加组位移（a1 → 0 + B−bx ≈ 5 形），本
//! 断言（a1=50/b1=20）即误伤判别器。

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

/// multiline-align-self `.flexbox 34` 精确复刻（vertical-lr row
/// wrap-reverse，height 70 → 2 行 × 7 项 × 10px 主轴幅；行 cross 幅 30，
/// wrap-reverse 行 1 落 cross-end 侧 x=30..60、行 2 落 x=0..30）。样式全
/// 内联（helper 不解析 `<style>` 表，同 r6922g13/g14 钉测口径）。
/// chrome 期望 a1 offset-x=50/b1=20（G14CTX 轮四方全等定谳：taffy 直映 =
/// 单测复刻 = runner got = chrome 期望）；本断言锁定该态不被 gen15 multi
/// 分支捕获。
#[test]
fn r6922g15_vlr_wrap_reverse_multiline_taffy_reverse_stack_kept() {
    let html = r#"<html><body>
<div id="t" style="display:flex; flex-direction:row; flex-wrap:wrap-reverse; writing-mode:vertical-lr; align-content:flex-start; height:70px;">
  <div style="flex: 1 10px; width:10px; align-self:flex-start;"></div>
  <div style="flex: 1 10px; width:10px; align-self:center;"></div>
  <div style="flex: 1 10px; width:10px; align-self:flex-end;"></div>
  <div id="a1" style="flex: 1 10px; width:10px; align-self:baseline;"></div>
  <div style="flex: 1 10px; width:10px; align-self:baseline; margin-block-start:5px;"></div>
  <div style="flex: 1 10px; align-self:stretch;"></div>
  <div style="flex: 1 10px; width:30px; align-self:flex-start;"></div>
  <div style="flex: 1 10px; width:10px; align-self:flex-start;"></div>
  <div style="flex: 1 10px; width:10px; align-self:center;"></div>
  <div style="flex: 1 10px; width:10px; align-self:flex-end;"></div>
  <div id="b1" style="flex: 1 10px; width:10px; align-self:baseline;"></div>
  <div style="flex: 1 10px; width:10px; align-self:baseline; margin-block-start:5px;"></div>
  <div style="flex: 1 10px; align-self:stretch;"></div>
  <div style="flex: 1 10px; width:30px; align-self:flex-start;"></div>
</div>
</body></html>"#;
    let a1 = box_of(html, "a1");
    let b1 = box_of(html, "b1");
    assert_close("wrap-reverse line-1 baseline x (row at cross-end)", a1.x, 50.0);
    assert_close("wrap-reverse line-2 baseline x (row at cross-start)", b1.x, 20.0);
}
