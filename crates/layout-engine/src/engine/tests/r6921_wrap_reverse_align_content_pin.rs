//! R6921 钉测：align-content flex-start/flex-end 保留 flex-relative 语义——
//! wrap-reverse 下 cross-start/end 互换（css-flexbox-1 §5.3），flex-start pack 到
//! 交叉轴末边（底）、flex-end pack 到首边（顶）；start/end 不随 wrap-reverse
//! 翻转（css-align-3 legacy 等价仅在非 flex 上下文成立）。R1412 旧折算
//! （flex-start→Start、flex-end→End）在 wrap-reverse 下翻边丢失，驱动
//! css-flexbox align-content-horiz/vert-002 族。
//! https://www.w3.org/TR/css-flexbox-1/#align-content-property
//!
//! 坐标约定：item 的 LayoutBox.y 是容器内容盒相对（taffy 子坐标约定）——断言
//! 直接用容器内容盒系精确值。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_style_system::StyleSystem;

/// 2 item（120×60，容器宽 200 → wrap 成 2 行，行高各 60，总 120，free 180）。
/// 返回 (a.y, b.y)（容器内容盒系）。
fn line_ys(align_content: &str) -> (f32, f32) {
    let html = format!(
        r#"<html><body>
<div style="display:flex; flex-wrap:wrap-reverse; align-content:{ac}; height:300px; width:200px;">
  <div id="a" style="height:60px; width:120px; flex:none;"></div>
  <div id="b" style="height:60px; width:120px; flex:none;"></div>
</div>
</body></html>"#,
        ac = align_content
    );
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let find = |id: &str| -> f32 {
        let target = doc.get_element_by_id(id).expect("node exists");
        let mut stack: Vec<&LayoutBox> = vec![result.root.as_ref()];
        while let Some(b) = stack.pop() {
            if b.node_id == Some(target) {
                return b.y;
            }
            stack.extend(b.children.iter());
        }
        panic!("box for {id} not found");
    };
    (find("a"), find("b"))
}

fn assert_close(label: &str, got: f32, want: f32) {
    assert!((got - want).abs() < 0.5, "{label}: want {want} got {got}",);
}

/// wrap-reverse + flex-start：行组 pack 到交叉轴末边（底）——视觉序首行（DOM
/// 末行 b）在 free_space=180，DOM 首行 a 在其下 240。
#[test]
fn r6921_wrap_reverse_flex_start_packs_to_cross_end() {
    let (ay, by) = line_ys("flex-start");
    assert_close("flex-start a.y", ay, 240.0);
    assert_close("flex-start b.y", by, 180.0);
}

/// wrap-reverse + flex-end：行组 pack 到交叉轴首边（顶）——b 在 0、a 在 60。
#[test]
fn r6921_wrap_reverse_flex_end_packs_to_cross_start() {
    let (ay, by) = line_ys("flex-end");
    assert_close("flex-end a.y", ay, 60.0);
    assert_close("flex-end b.y", by, 0.0);
}

/// wrap-reverse + bare start：不翻边——与 flex-end 同布局（b=0、a=60）。
#[test]
fn r6921_wrap_reverse_start_not_flipped() {
    let (ay, by) = line_ys("start");
    assert_close("start a.y", ay, 60.0);
    assert_close("start b.y", by, 0.0);
}

/// wrap-reverse + bare end：不翻边——与 flex-start 同布局（b=180、a=240）。
#[test]
fn r6921_wrap_reverse_end_not_flipped() {
    let (ay, by) = line_ys("end");
    assert_close("end a.y", ay, 240.0);
    assert_close("end b.y", by, 180.0);
}
