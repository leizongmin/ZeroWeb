//! rk520h 刀⑫ 钉测（css-sizing-4 §funcdef-width-stretch）：stretch() 函数
//! margin box 拟合——border box ＝ arg − 自身 margin（地板 frame），% 依
//! definite CB 解，不定 % size 槽回 auto（级联 fallback 不复活）、min/max 槽
//! 忽略，box-sizing 无关（wpt css/css-sizing/stretch-function-* 家族锚形）。
//! 修前：stretch() 内参整声明拒收 → 级联早声明 fallback 生效（如 10px）。

/// 布局 inline HTML 并取指定 id 盒（视口 800×600，生产默认路径）。
fn rk520h_box(html: &str, css: &str, id: &str) -> crate::types::LayoutBox {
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

const COLUMN_CSS: &str = r#"
.column { float: left; width: 25px; height: 200px; }
"#;

#[test]
fn rk520h_definite_px_margin_box_fits_arg() {
    // stretch(150px) + margin-bottom 50 → margin box 150 → border box 100。
    let html = r#"<html><body>
<div class="column"><div id="t" style="height: stretch(150px); margin-bottom: 50px;">&nbsp;</div></div>
</body></html>"#;
    let t = rk520h_box(html, COLUMN_CSS, "t");
    assert!(
        (t.height - 100.0).abs() < 0.5,
        "stretch(150px)−margin 50 → border box 100，实测 {}",
        t.height
    );
}

#[test]
fn rk520h_pct_definite_cb_resolves() {
    // stretch(75%) × CB 200 = 150 − margin 50 → 100；不定链形 50% → auto 内容高。
    let html = r#"<html><body>
<div class="column"><div id="t" style="height: stretch(75%); margin-bottom: 50px;">&nbsp;</div></div>
</body></html>"#;
    let t = rk520h_box(html, COLUMN_CSS, "t");
    assert!(
        (t.height - 100.0).abs() < 0.5,
        "stretch(75%)×200−50 → 100，实测 {}",
        t.height
    );
}

#[test]
fn rk520h_indefinite_pct_size_slot_falls_back_auto() {
    // 容器无高 → CB 不定 → stretch(50%) 行为＝auto（css-sizing-4）——内容 100px
    // 撑开，级联 fallback 10px 不复活。
    let html = r#"<html><body>
<div style="width: 100px;"><div id="t" style="height: 10px; height: stretch(50%); overflow: hidden;"><div style="height: 100px;">&nbsp;</div></div></div>
</body></html>"#;
    let t = rk520h_box(html, "", "t");
    assert!(
        (t.height - 100.0).abs() < 0.5,
        "不定 CB 下 stretch(50%)＝auto → 内容高 100，实测 {}",
        t.height
    );
}

#[test]
fn rk520h_min_max_clamp() {
    // min-height: stretch(150px) 把 10px 抬到 150−50=100；max-height: stretch(150px)
    // 把 200px 压到 100。
    let html = r#"<html><body>
<div class="column"><div id="tmin" style="height: 10px; min-height: stretch(150px); margin-bottom: 50px;">&nbsp;</div></div>
<div class="column"><div id="tmax" style="height: 200px; max-height: stretch(150px); margin-bottom: 50px;">&nbsp;</div></div>
</body></html>"#;
    let tmin = rk520h_box(html, COLUMN_CSS, "tmin");
    assert!(
        (tmin.height - 100.0).abs() < 0.5,
        "min-height stretch(150px)−50 → 钳到 100，实测 {}",
        tmin.height
    );
    let tmax = rk520h_box(html, COLUMN_CSS, "tmax");
    assert!(
        (tmax.height - 100.0).abs() < 0.5,
        "max-height stretch(150px)−50 → 钳到 100，实测 {}",
        tmax.height
    );
}

#[test]
fn rk520h_frame_floor_and_box_sizing_ignore() {
    // 地板：stretch(50px)+mb50+border-top 100 → border box 拟 0 但不缩到 frame
    // 以下 → 100。box-sizing 无关：stretch(100px)+pb20+border-box → border box 100
    //（非 100−20）；ContentBox 对照列 border box 亦 100（content 80+padding 20）。
    let html = r#"<html><body>
<div class="column"><div id="tfloor" style="height: stretch(50px); margin-bottom: 50px; border-top: 100px solid green;">&nbsp;</div></div>
<div class="column"><div id="tbb" style="height: stretch(100px); padding-bottom: 20px; box-sizing: border-box;">&nbsp;</div></div>
<div class="column"><div id="tcb" style="height: stretch(100px); padding-bottom: 20px;">&nbsp;</div></div>
</body></html>"#;
    let tfloor = rk520h_box(html, COLUMN_CSS, "tfloor");
    assert!(
        (tfloor.height - 100.0).abs() < 0.5,
        "border box 地板 frame=100，实测 {}",
        tfloor.height
    );
    let tbb = rk520h_box(html, COLUMN_CSS, "tbb");
    assert!(
        (tbb.height - 100.0).abs() < 0.5,
        "border-box 节点 border box＝100（box-sizing 无关），实测 {}",
        tbb.height
    );
    let tcb = rk520h_box(html, COLUMN_CSS, "tcb");
    assert!(
        (tcb.height - 100.0).abs() < 0.5,
        "content-box 节点 border box＝100（content 80+padding 20），实测 {}",
        tcb.height
    );
}

#[test]
fn rk520h_negative_margin_and_pct_margin_against_cb_width() {
    // 负 margin 加回：stretch(50px) + margin-bottom −50 → 100。% margin 依 CB
    // 行内轴宽：stretch(140px) + margin-bottom 200% × 20px = 40 → 100。
    let html = r#"<html><body>
<div style="float: left; width: 20px; height: 200px;"><div id="tneg" style="height: stretch(50px); margin-bottom: -50px;">&nbsp;</div></div>
<div style="float: left; width: 20px; height: 200px;"><div id="tpct" style="height: stretch(140px); margin-bottom: 200%;">&nbsp;</div></div>
</body></html>"#;
    let tneg = rk520h_box(html, "", "tneg");
    assert!(
        (tneg.height - 100.0).abs() < 0.5,
        "stretch(50px)−(−50) → 100，实测 {}",
        tneg.height
    );
    let tpct = rk520h_box(html, "", "tpct");
    assert!(
        (tpct.height - 100.0).abs() < 0.5,
        "stretch(140px)−200%×20 → 100，实测 {}",
        tpct.height
    );
}
