//! rk503c3 回归测试：grid 容器 abspos 子静态位 content-edge 臂（css-grid-2 §10.2
//! With a Grid Container as Parent）——grid 容器直接子的静态位＝「唯一 grid item」
//! 位于 content edges 围合的 grid area，且 inset 全 auto 域 auto margin 取 0
//!（CSS2 §10.3.7，不吸收 free space）。旧链 = taffy 全 auto CB（padding box）+
//! §11.2 auto margin 吸收 + 11.7b 块流臂 y 覆写 → positioned-grid-items-024
//! 落 (50,100)，期望 (0,0)。域门：容器 Grid/InlineGrid + 水平 tb + ltr +
//! grid-placement 四 longhand 全 auto + self-alignment start 组 + per-axis 双
//! auto inset；definite 落位域（grid-abspos-staticpos-* 族）与 rtl/竖排域不动。
//! 探针：rk503c3 探针 A/B/C（坐标基 / -024 镜像 / definite margin 幂等）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_dom::NodeId;
use zero_style_system::StyleSystem;

fn find(root: &LayoutBox, id: NodeId) -> Option<LayoutBox> {
    let mut stack = vec![root.clone()];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(id) {
            return Some(b);
        }
        stack.extend(b.children.iter().cloned());
    }
    None
}

fn layout(html: &str) -> (zero_dom::Document, LayoutBox) {
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let abs_id = doc.get_element_by_id("abs").unwrap();
    let abs = find(&result.root, abs_id).unwrap();
    (doc, abs)
}

/// -024 精确镜像：全 auto 落位 + `margin-top/margin-left: auto` + 全 auto inset →
/// 静态位 = content edge + auto margin 0 = (0,0)。旧值 (50,100)（taffy 吸收 +
/// 块流臂 y=前兄弟底）。
#[test]
fn rk503c3_grid_staticpos_auto_margins_zeroed() {
    let html = r#"<html><body style="margin:0">
<div style="display: grid; grid-template-columns: 50px 50px; grid-template-rows: 50px 50px; width: 100px; height: 100px; position: relative;">
  <div style="grid-column: 2 / 3; grid-row: 1 / 2;"></div>
  <div style="grid-column: 1 / 2; grid-row: 2 / 3;"></div>
  <div style="grid-column: 2 / 3; grid-row: 2 / 3;"></div>
  <div id="abs" style="position: absolute; margin-top: auto; margin-left: auto; width: 50%; height: 50%;"></div>
</div>
</body></html>"#;
    let (_doc, abs) = layout(html);
    assert!(
        (abs.x - 0.0).abs() < 0.5 && (abs.y - 0.0).abs() < 0.5,
        "-024 镜像静态位应 (0,0)（content edge + auto margin 0），实际 ({},{})",
        abs.x,
        abs.y
    );
}

/// 容器带 border 5 + padding 10（探针 A 坐标基）：全 auto 落位 + 无 margin 无
/// inset → 静态位 = content edge = (0,0)（content 相对）。旧值 (−10,50)（taffy
/// 落 padding-box 原点 + 块流臂 y 覆写）。
#[test]
fn rk503c3_grid_staticpos_padding_container_content_edge() {
    let html = r#"<html><body style="margin:0">
<div style="display: grid; grid-template-columns: 50px 50px; grid-template-rows: 50px 50px; width: 100px; height: 100px; padding: 10px; border: 5px solid black; position: relative;">
  <div style="grid-column: 1 / 2; grid-row: 1 / 2; width: 50px; height: 50px;"></div>
  <div id="abs" style="position: absolute; width: 50px; height: 50px;"></div>
</div>
</body></html>"#;
    let (_doc, abs) = layout(html);
    assert!(
        (abs.x - 0.0).abs() < 0.5 && (abs.y - 0.0).abs() < 0.5,
        "padding 容器静态位应 (0,0)（content edge），实际 ({},{})",
        abs.x,
        abs.y
    );
}

/// definite margin 幂等守卫（探针 C）：margin-top:30 / margin-left:20 → 静态位 =
/// content edge + margin = (20,30)，与 taffy 现值一致，臂介入不位移。
#[test]
fn rk503c3_grid_staticpos_definite_margin_offset() {
    let html = r#"<html><body style="margin:0">
<div style="display: grid; grid-template-columns: 50px 50px; grid-template-rows: 50px 50px; width: 100px; height: 100px; position: relative;">
  <div style="grid-column: 2 / 3; grid-row: 1 / 2;"></div>
  <div style="grid-column: 1 / 2; grid-row: 2 / 3;"></div>
  <div style="grid-column: 2 / 3; grid-row: 2 / 3;"></div>
  <div id="abs" style="position: absolute; margin-top: 30px; margin-left: 20px; width: 50%; height: 50%;"></div>
</div>
</body></html>"#;
    let (_doc, abs) = layout(html);
    assert!(
        (abs.x - 20.0).abs() < 0.5 && (abs.y - 30.0).abs() < 0.5,
        "definite margin 静态位应 (20,30)，实际 ({},{})",
        abs.x,
        abs.y
    );
}

/// definite 落位域守卫：`grid-area: 2/2/3/3`（placement 非 auto）+ 全 auto inset →
/// taffy 落位区对齐承接（grid-abspos-staticpos-* 族语义），臂不介入 → (50,50)。
#[test]
fn rk503c3_grid_staticpos_definite_placement_not_content_edge() {
    let html = r#"<html><body style="margin:0">
<div style="display: grid; grid-template-columns: 50px 50px; grid-template-rows: 50px 50px; width: 100px; height: 100px; position: relative;">
  <div id="abs" style="position: absolute; grid-area: 2 / 2 / 3 / 3; width: 50px; height: 50px;"></div>
</div>
</body></html>"#;
    let (_doc, abs) = layout(html);
    assert!(
        (abs.x - 50.0).abs() < 0.5 && (abs.y - 50.0).abs() < 0.5,
        "definite 落位应落 grid area (50,50)，实际 ({},{})",
        abs.x,
        abs.y
    );
}

/// per-axis 门守卫（FIXME 扩域前现状钉死）：`justify-self: end`（非 start 组）→
/// x 轴臂不介入（taffy 吸收值 50 保留），y 轴 align-self 缺省 auto（start 组）仍
/// 介入 → y=0。center/end/Right 域 FIXME 挂账扩域，扩域时同步改本钉测。
#[test]
fn rk503c3_grid_staticpos_justify_end_x_axis_untouched() {
    let html = r#"<html><body style="margin:0">
<div style="display: grid; grid-template-columns: 50px 50px; grid-template-rows: 50px 50px; width: 100px; height: 100px; position: relative;">
  <div style="grid-column: 2 / 3; grid-row: 1 / 2;"></div>
  <div style="grid-column: 1 / 2; grid-row: 2 / 3;"></div>
  <div style="grid-column: 2 / 3; grid-row: 2 / 3;"></div>
  <div id="abs" style="position: absolute; justify-self: end; margin-top: auto; margin-left: auto; width: 50%; height: 50%;"></div>
</div>
</body></html>"#;
    let (_doc, abs) = layout(html);
    assert!(
        (abs.x - 50.0).abs() < 0.5 && (abs.y - 0.0).abs() < 0.5,
        "justify-self:end 应 x=50 y=0，实际 ({},{})",
        abs.x,
        abs.y
    );
}

/// CSS Box Alignment 3 §align-abspos + CSS Grid 2 §10.2：非 positioned grid 容器含大
/// border/padding 且声明 `align-items: center / end` 时，静态位 abspos 子继承容器
/// `align-items` 并在容器 content box 内居中或底对齐（grid-abspos-staticpos-align-items-*）。
#[test]
fn grid_staticpos_align_items_center_and_end_with_border_padding() {
    let html_center = r#"<html><body style="margin:0">
<div style="display: grid; padding: 13px; padding-top: 74px; padding-bottom: 42px; border: 23px solid black; border-bottom-width: 45px; width: 100px; height: 500px; align-items: center;">
  <div id="abs" style="position: absolute; width: 50px; height: 100px;"></div>
</div>
</body></html>"#;
    let (_doc, abs_c) = layout(html_center);
    assert!(
        (abs_c.y - 200.0).abs() < 0.5,
        "align-items:center 应在 content box (h=500) 内居中 y=200，实际 {}",
        abs_c.y
    );

    let html_end = r#"<html><body style="margin:0">
<div style="display: grid; padding: 13px; padding-bottom: 42px; border: 23px solid black; border-bottom-width: 45px; width: 100px; height: 100px; align-items: end;">
  <div id="abs" style="position: absolute; width: 50px; height: 50px;"></div>
</div>
</body></html>"#;
    let (_doc, abs_e) = layout(html_end);
    assert!(
        (abs_e.y - 50.0).abs() < 0.5,
        "align-items:end 应在 content box (h=100) 底对齐 y=50，实际 {}",
        abs_e.y
    );
}

/// CSS Grid 2 §10.2：definite `grid-area: 1 / 1` 的 abspos 子有前驱 in-flow grid item
/// 兄弟时，不得落入块流兄弟堆叠公式被推到 `prev.y + prev.height`（grid-items-relative-
/// positioned-containing-block-001 形态）。
#[test]
fn grid_abspos_definite_placement_not_stacked_below_inflow_sibling() {
    let html = r#"<html><body style="margin:0">
<div style="display: grid; width: 100%; grid-template-columns: 100px; grid-template-rows: 100px;">
  <div style="position: relative; grid-area: 1 / 1;"></div>
  <div id="abs" style="position: absolute; width: 100px; height: 100px; grid-area: 1 / 1;"></div>
</div>
</body></html>"#;
    let (_doc, abs) = layout(html);
    assert!(
        (abs.x - 0.0).abs() < 0.5 && (abs.y - 0.0).abs() < 0.5,
        "definite grid-area: 1 / 1 abspos 应保持 (0,0)，不被块流兄弟堆叠推到 y=100，实际 ({},{})",
        abs.x,
        abs.y
    );
}
