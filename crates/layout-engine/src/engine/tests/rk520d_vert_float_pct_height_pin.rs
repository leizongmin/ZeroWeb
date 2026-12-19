//! rk520d 刀⑪a 钉测（css-writing-modes-3 §5 definite inline sizes + CSS2 §10.5 转置）：
//! vertical 容器内 float 子 / 正交流子的 % 物理高按容器**已用**行内尺寸解析。
//! taffy 各 sizing/stretch 臂排除 float 子树（R4428），容器 style height auto 时
//! 行内基 indefinite → height:75% 塌 0（ortho-htb-alongside-vrl-floats 全族
//! float 不涂实证；006 破 5% 阈值，002/014 阈值下假绿）。
//! Chromium 契约值：body 行内 584（ICB 600 − margin 16）→ 75%=438 / 25%=146 / 50%=292。
//! 臂 default-off（010 得高后 junk 位涂色 diff 破阈值），钉测经 env-free 核心
//! [`resolve_vertical_child_pct_heights_inner`] 直调——契约面与开关解耦。

/// 布局 inline HTML 并取指定 id 盒（视口 800×600）；先钉 default-off 路径（% 高塌 0，
/// 刀⑪b 前既有行为锚），再深拷贝布局树走 env-free 核心复跑 opt-in 契约
///（生产臂消费同一树态——taffy 终局后、Arc 包装前）。
fn rk520d_box(html: &str, css: &str, id: &str) -> crate::types::LayoutBox {
    let doc = zero_dom::parse_html(html);
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = crate::engine::LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let dom_id = doc.get_element_by_id(id).expect("目标元素应存在");
    // 默认（default-off）路径：float/正交子 % 高塌 0。
    let base = find_box(&result.root, dom_id).expect("默认路径目标盒应存在");
    assert_eq!(base.height, 0.0, "default-off 路径 {id} 应维持 taffy 塌 0（臂未启用）");
    // opt-in 契约：env-free 核心直调（Arc 不可变，取 owned 克隆——与生产臂同树态）。
    let mut tree = (*result.root).clone();
    crate::vertical_block_flow::resolve_vertical_child_pct_heights_inner(&mut tree, &styles);
    find_box(&tree, dom_id).expect("opt-in 目标盒应存在")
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

const RK520D_HTML: &str = r#"<html><head></head><body>
  <div id="tall-fuchsia-float">&nbsp;</div>
  <div id="second-blue-float">&nbsp;</div>
  <div id="third-olive-float-with-clear">&nbsp;</div>
  <div id="fourth-fuchsia-float-with-clear">&nbsp;</div>
  <div id="orange-horiz-tb">&nbsp;</div>
  </body></html>"#;

const RK520D_CSS: &str = r#"
  html { writing-mode: vertical-rl; }
  div { width: 100px; }
  #tall-fuchsia-float { float: left; height: 75%; }
  #second-blue-float { clear: left; float: left; height: 25%; }
  #third-olive-float-with-clear { clear: left; float: left; height: 50%; }
  #fourth-fuchsia-float-with-clear { clear: left; float: left; height: 75%; }
  #orange-horiz-tb { height: 50%; writing-mode: horizontal-tb; }
"#;

#[test]
fn rk520d_vrl_float_pct_height_resolves_used_inline_chain() {
    // float 75%/25%/50%/75% × body 已用行内 584（ICB 600 − body margin 16）。
    // 修前：taffy 行内基 indefinite → 全族 h=0。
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
fn rk520d_orthogonal_child_pct_height_resolves_cb_used_height() {
    // 正交流子（htb 子于 vrl 容器）：50% × CB 已用物理高 584 = 292（Chromium 契约）。
    let b = rk520d_box(RK520D_HTML, RK520D_CSS, "orange-horiz-tb");
    assert!(
        (b.height - 292.0).abs() < 0.5,
        "正交子高＝292（50% × CB 已用高 584），实测 {}",
        b.height
    );
}
