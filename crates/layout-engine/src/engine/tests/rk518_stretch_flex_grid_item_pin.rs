//! rk518 刀⑱ 探针（css-sizing-4 §funcdef-width-stretch + css-grid-1
//! §grid-item-sizing + css-flexbox-1 §algo-main-item）：flex/grid **item** 槽
//! 消费面——grid item width/max-width 槽对 grid area 解算、height 槽 margin-box
//! 折算；flex 容器交叉轴 height 槽 → item 交叉拉伸 / % 高 / aspect-ratio 传递
//! main 尺寸。WPT stretch-function-{flex-container,grid-items}-001 锚形。

/// 布局 inline HTML 并取指定 id 盒（视口 800×600；rk517 同构）。
fn rk518_box(html: &str, css: &str, id: &str) -> crate::types::LayoutBox {
    let doc = zero_dom::parse_html(html);
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = crate::engine::LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let dom_id = doc.get_element_by_id(id).expect("目标元素应存在");
    find_box(&result.root, dom_id).expect("目标盒应存在")
}

fn find_box(root: &crate::types::LayoutBox, id: zero_dom::NodeId) -> Option<crate::types::LayoutBox> {
    let mut stack = vec![root.clone()];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(id) {
            return Some(b);
        }
        stack.extend(b.children.iter().cloned());
    }
    None
}

/// 探针 g1（grid-items 行1）：item width 槽 arg 150 − mr 50 → border box 100
///（grid area 200px 语境；css-grid-1 §grid-item-sizing margin-box fit）。
#[test]
fn rk518_grid_item_width_slot_px() {
    let html = r#"<html><body><div class="grid"><div id="t" class="test" style="width: stretch(150px); margin-right: 50px;"></div></div></body></html>"#;
    let t = rk518_box(
        html,
        r#".grid { display: grid; grid-template: 25px / 200px; } .test { background: green; }"#,
        "t",
    );
    assert!(
        (t.width - 100.0).abs() < 0.5,
        "探针：grid item width 槽 150−mr50 → 100，实测 {}×{}",
        t.width,
        t.height
    );
}

/// 探针 g2（grid-items 行2）：% 内参对 grid area 解算——75%×200=150 − mr50
/// → 100。
#[test]
fn rk518_grid_item_width_slot_pct() {
    let html = r#"<html><body><div class="grid"><div id="t" class="test" style="width: stretch(75%); margin-right: 50px;"></div></div></body></html>"#;
    let t = rk518_box(
        html,
        r#".grid { display: grid; grid-template: 25px / 200px; } .test { background: green; }"#,
        "t",
    );
    assert!(
        (t.width - 100.0).abs() < 0.5,
        "探针：grid item % 内参 75%×grid area 200 → 100，实测 {}×{}",
        t.width,
        t.height
    );
}

/// 探针 g3（grid-items 行3）：height 槽 arg 75 − mb 50 → 高 25（w:100 定值）。
#[test]
fn rk518_grid_item_height_slot() {
    let html = r#"<html><body><div class="grid"><div id="t" class="test" style="width: 100px; height: stretch(75px); margin-bottom: 50px;"></div></div></body></html>"#;
    let t = rk518_box(
        html,
        r#".grid { display: grid; grid-template: 25px / 200px; } .test { background: green; }"#,
        "t",
    );
    assert!(
        (t.width - 100.0).abs() < 0.5 && (t.height - 25.0).abs() < 0.5,
        "探针：grid item height 槽 75−mb50 → 25（宽 100），实测 {}×{}",
        t.width,
        t.height
    );
}

/// 探针 g4（grid-items 行4）：w300 被 max-width 槽 clamp——arg 150 − mr50
/// → 100。
#[test]
fn rk518_grid_item_maxw_slot_cap() {
    let html = r#"<html><body><div class="grid"><div id="t" class="test" style="width: 300px; max-width: stretch(150px); margin-right: 50px;"></div></div></body></html>"#;
    let t = rk518_box(
        html,
        r#".grid { display: grid; grid-template: 25px / 200px; } .test { background: green; }"#,
        "t",
    );
    assert!(
        (t.width - 100.0).abs() < 0.5,
        "探针：grid item w300 max-width 槽 150−mr50 → 100，实测 {}×{}",
        t.width,
        t.height
    );
}

/// 探针 f1（flex-container 基面）：容器 height 槽 arg 150 − mb 50 → border box
/// 高 100（宽 100 定值）。
#[test]
fn rk518_flex_container_height_slot() {
    let html = r#"<html><body><div id="c" class="flex"></div></body></html>"#;
    let c = rk518_box(
        html,
        r#".flex { display: flex; width: 100px; height: stretch(150px); margin-bottom: 50px; }"#,
        "c",
    );
    assert!(
        (c.width - 100.0).abs() < 0.5 && (c.height - 100.0).abs() < 0.5,
        "探针：flex 容器 height 槽 150−mb50 → 100×100，实测 {}×{}",
        c.width,
        c.height
    );
}

/// 探针 f2（flex-container item1）：ar 1/2 item 交叉拉伸 100 → main 50×100
///（css-flexbox-1 §9.2 transferred：交叉轴 stretch 定值经比回传主轴）。
#[test]
fn rk518_flex_item_ar_cross_transfer() {
    let html = r#"<html><body><div class="flex"><div id="t" class="test" style="aspect-ratio: 1 / 2;"></div></div></body></html>"#;
    let t = rk518_box(
        html,
        r#".flex { display: flex; width: 100px; height: stretch(150px); margin-bottom: 50px; } .test { flex: none; background: green; }"#,
        "t",
    );
    assert!(
        (t.width - 50.0).abs() < 0.5 && (t.height - 100.0).abs() < 0.5,
        "探针：ar 1/2 item 交叉拉伸 100 → main 50，实测 {}×{}",
        t.width,
        t.height
    );
}

/// 探针 f3（flex-container item2）：w50 + h:100% 对槽定值容器 content 100
/// 解算 → 50×100（R695 walk 槽父对子 % 高明确包含块，flex 父同域）。
#[test]
fn rk518_flex_item_pct_height_against_slot() {
    let html = r#"<html><body><div class="flex"><div id="t" class="test" style="width: 50px; height: 100%;"></div></div></body></html>"#;
    let t = rk518_box(
        html,
        r#".flex { display: flex; width: 100px; height: stretch(150px); margin-bottom: 50px; } .test { flex: none; background: green; }"#,
        "t",
    );
    assert!(
        (t.width - 50.0).abs() < 0.5 && (t.height - 100.0).abs() < 0.5,
        "探针：h:100% 对槽定值容器 100 → 50×100，实测 {}×{}",
        t.width,
        t.height
    );
}
