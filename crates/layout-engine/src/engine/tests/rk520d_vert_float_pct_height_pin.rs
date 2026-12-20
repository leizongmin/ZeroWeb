//! rk520d 刀⑪a/b 钉测（css-writing-modes-3 §5 definite inline sizes + CSS2 §10.5 转置）：
//! **definite 链**（body height 显式 px——ref 页 html height:100% + body
//! calc(100%−16px) 同构）vertical 容器内 float 子 / 正交流子的 % 物理高按容器
//! **已用**行内尺寸解析：body 行内 584（ICB 600 − margin 16）→ 75%=438 / 25%=146
//! / 50%=292。taffy 各 sizing/stretch 臂排除 float 子树（R4428）→ % 塌 0。
//! **indefinite 链不入臂**（刀⑪b 定谳修正，`rk520f` 锚）：CB height Auto → % 高
//! indefinite → Chromium 渲染内容高，used fill 值不作 % 基（ortho 全族 test 页
//! body auto 高，584 基解析 diff 反升 16..28% 实证）；内容高臂需竖排行含量测 FIXME。
//! 定位链（extent heal + 混树列模型）刀⑪b 落地，default-on。

/// 布局 inline HTML 并取指定 id 盒（视口 800×600，生产默认路径）。
fn rk520d_box(html: &str, css: &str, id: &str) -> crate::types::LayoutBox {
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

fn find_body(root: &crate::types::LayoutBox) -> Option<crate::types::LayoutBox> {
    let mut stack = vec![root.clone()];
    while let Some(b) = stack.pop() {
        if b.children.len() == 5 {
            return Some(b);
        }
        stack.extend(b.children.iter().cloned());
    }
    None
}

const RK520D_HTML: &str = r#"<html><head></head><body>
  <div id="tall-fuchsia-float">&nbsp;</div>
  <div id="second-blue-float">&nbsp;</div>
  <div id="third-olive-float-with-clear">&nbsp;</div>
  <div id="fourth-fuchsia-float-with-clear">&nbsp;</div>
  <div id="orange-horiz-tb">&nbsp;</div>
  </body></html>"#;

const RK520D_CSS: &str = r#"
  html { writing-mode: vertical-rl; }
  body { height: 584px; }
  div { width: 100px; }
  #tall-fuchsia-float { float: left; height: 75%; }
  #second-blue-float { clear: left; float: left; height: 25%; }
  #third-olive-float-with-clear { clear: left; float: left; height: 50%; }
  #fourth-fuchsia-float-with-clear { clear: left; float: left; height: 75%; }
  #orange-horiz-tb { height: 50%; writing-mode: horizontal-tb; }
"#;

#[test]
fn rk520d_vrl_float_pct_height_resolves_used_inline_chain() {
    // definite 链（body height:584px）：float 75%/25%/50%/75% × 已用行内 584
    // （ICB 600 − body margin 16）。修前：taffy 行内基 indefinite → 全族 h=0。
    for (id, expect) in [
        ("tall-fuchsia-float", 438.0),
        ("second-blue-float", 146.0),
        ("third-olive-float-with-clear", 292.0),
        ("fourth-fuchsia-float-with-clear", 438.0),
    ] {
        let b = rk520d_box(RK520D_HTML, RK520D_CSS, id);
        assert!(
            (b.height - expect).abs() < 0.5,
            "{id} 高＝{expect}（% × 已用行内 584），实测 {}",
            b.height
        );
    }
}

#[test]
fn rk520f_indefinite_chain_pct_height_not_resolved() {
    // 刀⑪b 定谳锚：indefinite 链（body height auto）% 高不入臂——used fill 值
    // （584）不作 % 基（Chromium 渲染内容高；584 基解析画大块，ortho 全族 diff
    // 反升实证）。taffy 现值维持（% × indefinite 塌 0——内容高臂落地前的既有态）。
    for id in [
        "tall-fuchsia-float",
        "second-blue-float",
        "third-olive-float-with-clear",
        "fourth-fuchsia-float-with-clear",
    ] {
        let b = rk520d_box(RK520D_HTML, RK520D_INDEFINITE_CSS, id);
        assert!(
            b.height.abs() < 0.5,
            "{id} indefinite 链应维持 taffy 现值 h=0（不入 % 臂），实测 {}",
            b.height
        );
    }
}

const RK520D_INDEFINITE_CSS: &str = r#"
  html { writing-mode: vertical-rl; }
  div { width: 100px; }
  #tall-fuchsia-float { float: left; height: 75%; }
  #second-blue-float { clear: left; float: left; height: 25%; }
  #third-olive-float-with-clear { clear: left; float: left; height: 50%; }
  #fourth-fuchsia-float-with-clear { clear: left; float: left; height: 75%; }
  #orange-horiz-tb { height: 50%; writing-mode: horizontal-tb; }
"#;

#[test]
fn rk520d_orthogonal_child_pct_height_resolves_cb_used_height() {
    // 正交流子（htb 子于 vrl 容器）：50% × CB 已用物理高 584 = 292（Chromium 契约）。
    let b = rk520d_box(RK520D_HTML, RK520D_CSS, "orange-horiz-tb");
    assert!(
        (b.height - 292.0).abs() < 0.5,
        "正交子高＝292（50% × CB 已用高 584），实测 {}",
        b.height
    );
}

#[test]
fn rk520e_mixed_column_arm_positions_band_and_bfc_fit() {
    // 刀⑪b 混树列模型契约（006 Chromium oracle 逐位反推，body content 坐标——
    // 父 rel 相对 body content 区域；本形无 p，float 直下 body）：
    // · extent heal：Σ 子 margin-box = 4×100 + orange 100 = 500 → html
    //   min(516, 800)=516、body min(500, 500)=500（无流内块前导，无 §8.3.1 折叠差）；
    // · float 列：clear:left 全员换列，游标 = content 右缘 500，列宽 100 连续向左：
    //   f1 [400,500]、f2 [300,400]、f3 [200,300]、f4 [100,200]（父 rel x = 列左缘）；
    // · orange §9.5 fit：f1 列 free 146 < 292 不容 → blue 列（k=1）free 438 ≥ 292，
    //   贴列左缘 x=300、y=146。
    // 修前：float h=0（taffy 行内基 indefinite 塌 0）+ htb band 模型 y 堆积出视口。
    let doc = zero_dom::parse_html(RK520D_HTML);
    let sheet = zero_css_parser::Parser::parse_stylesheet(RK520D_CSS);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = crate::engine::LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    // body = 5 子容器（4 float + orange）。
    let body = find_body(&result.root).expect("body 容器应存在");
    let by_id = |id: &str| -> crate::types::LayoutBox {
        let dom_id = doc.get_element_by_id(id).expect("id 应存在");
        body.children
            .iter()
            .find(|c| c.node_id == Some(dom_id))
            .cloned()
            .expect("body 子盒应存在")
    };
    // float 列位（父 rel x = 列左缘；y = 0 行内起始）。
    for (id, x, h) in [
        ("tall-fuchsia-float", 400.0, 438.0),
        ("second-blue-float", 300.0, 146.0),
        ("third-olive-float-with-clear", 200.0, 292.0),
        ("fourth-fuchsia-float-with-clear", 100.0, 438.0),
    ] {
        let b = by_id(id);
        assert!(
            (b.x - x).abs() < 0.5 && (b.height - h).abs() < 0.5 && b.y.abs() < 0.5,
            "{id} 列契约 x={x} h={h} y=0，实测 x={} h={} y={}",
            b.x,
            b.height,
            b.y
        );
    }
    // orange：earliest-float fit → blue 列（x=300 列左缘）y=146（blue 列尾）。
    let orange = by_id("orange-horiz-tb");
    assert!(
        (orange.x - 300.0).abs() < 0.5 && (orange.y - 146.0).abs() < 0.5 && (orange.height - 292.0).abs() < 0.5,
        "orange fit 契约 x=300 y=146 h=292，实测 x={} y={} h={}",
        orange.x,
        orange.y,
        orange.height
    );
}
