//! rk515 刀⑮ 钉测（css-sizing-4 §funcdef-width-stretch §aspect-ratio-size-transfers）：
//! abspos 槽父的子代定值链——abspos 盒带 stretch() height 槽（写面捕获后 computed
//! height 退 Auto）对子百分比/`stretch` 关键字高是明确包含块（内容盒＝margin-box
//! arg − 自身 margin − frame）；min-height 槽经 aspect-ratio 传递（margin 先扣再
//! 传比）。WPT stretch-function-abspos-{containing-block,percentage-child,
//! aspect-ratio}-001 锚形。

/// 布局 inline HTML 并取指定 id 盒（视口 800×600，生产默认路径；rk514 同构）。
fn rk515_box(html: &str, css: &str, id: &str) -> crate::types::LayoutBox {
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

const CONTAINER_CSS: &str = r#"
.container { position: relative; width: 200px; height: 400px; }
.abspos { position: absolute; top: 0; }
"#;

#[test]
fn rk515_abspos_slot_child_pct() {
    // containing-block-001 col1：abspos 槽父 h:stretch(150px)−mb50 → 内容盒高 100；
    // 子 height:100% 应 100（修前 R695 把子 % compute-to-auto 塌 0）。
    let html = r#"<html><body>
<div class="container"><div class="abspos" style="left:0; width:25px; height:stretch(150px); margin-bottom:50px;"><div id="t" style="height:100%;"></div></div></div>
</body></html>"#;
    let t = rk515_box(html, CONTAINER_CSS, "t");
    assert!(
        (t.height - 100.0).abs() < 0.5,
        "abspos 槽父内容高 100 → 子 100% 应 100，实测 {}",
        t.height
    );
}

#[test]
fn rk515_abspos_slot_child_stretch_keyword() {
    // col2：子 height:stretch（裸关键字，R4086 Percentage(100) 同链）应拉满 100。
    let html = r#"<html><body>
<div class="container"><div class="abspos" style="left:25px; width:25px; height:stretch(150px); margin-bottom:50px;"><div id="t" style="height:stretch;"></div></div></div>
</body></html>"#;
    let t = rk515_box(html, CONTAINER_CSS, "t");
    assert!(
        (t.height - 100.0).abs() < 0.5,
        "abspos 槽父内容高 100 → 子 stretch 应 100，实测 {}",
        t.height
    );
}

#[test]
fn rk515_abspos_max_slot_child_pct() {
    // col3：own height Px 200 + max-height 槽 150−mb50 → 槽帽后 100 → 子 100% 应 100。
    let html = r#"<html><body>
<div class="container"><div class="abspos" style="left:50px; width:25px; height:200px; max-height:stretch(150px); margin-bottom:50px;"><div id="t" style="height:100%;"></div></div></div>
</body></html>"#;
    let t = rk515_box(html, CONTAINER_CSS, "t");
    assert!(
        (t.height - 100.0).abs() < 0.5,
        "max 槽帽后 abspos 高 100 → 子 100% 应 100，实测 {}",
        t.height
    );
}

#[test]
fn rk515_abspos_orthogonal_child_pct() {
    // col4：正交子（vertical-lr）height:100% 对 abspos 槽父内容高 100 解析。
    let html = r#"<html><body>
<div class="container"><div class="abspos" style="left:75px; width:25px; height:stretch(150px); margin-bottom:50px;"><div id="t" style="writing-mode:vertical-lr; width:25px; height:100%;"></div></div></div>
</body></html>"#;
    let t = rk515_box(html, CONTAINER_CSS, "t");
    assert!(
        (t.height - 100.0).abs() < 0.5,
        "abspos 槽父内容高 100 → 正交子 100% 应 100，实测 {}",
        t.height
    );
}

#[test]
fn rk515_abspos_pct_slot_child_pct() {
    // percentage-child-001：stretch(50%)×CB400=200 − mb100 → 内容盒高 100；子 100% 应 100。
    let html = r#"<html><body>
<div class="container"><div class="abspos" style="left:0; width:50px; height:stretch(50%); margin-bottom:100px;"><div id="t" style="height:100%;"></div></div></div>
</body></html>"#;
    let t = rk515_box(html, CONTAINER_CSS, "t");
    assert!(
        (t.height - 100.0).abs() < 0.5,
        "abspos % 槽父内容高 100 → 子 100% 应 100，实测 {}",
        t.height
    );
}

#[test]
fn rk515_abspos_min_slot_aspect_ratio_transfer() {
    // aspect-ratio-001：min-height 槽 150−mb50=100（margin 先扣再传比）→
    // aspect-ratio 1/1 传比 → 盒 100×100（修前实测 0×0）。
    let html = r#"<html><body>
<div class="container"><div id="t" class="abspos" style="left:0; aspect-ratio:1/1; min-height:stretch(150px); margin-bottom:50px;"></div></div>
</body></html>"#;
    let t = rk515_box(html, CONTAINER_CSS, "t");
    assert!(
        (t.width - 100.0).abs() < 0.5 && (t.height - 100.0).abs() < 0.5,
        "min-height 槽 100 经 ar 1/1 传递 → 盒 100×100，实测 {}×{}",
        t.width,
        t.height
    );
}

#[test]
fn rk515_abspos_plain_min_height_aspect_ratio_control() {
    // 对照（非槽形）：裸 min-height:100px + ar 1/1 → 盒 100×100——定位槽形
    // 0×0 的病灶面（taffy abspos ar 传递 vs 写面捕获 fallback Auto 遮蔽）。
    let html = r#"<html><body>
<div class="container"><div id="t" class="abspos" style="left:0; aspect-ratio:1/1; min-height:100px;"></div></div>
</body></html>"#;
    let t = rk515_box(html, CONTAINER_CSS, "t");
    assert!(
        (t.width - 100.0).abs() < 0.5 && (t.height - 100.0).abs() < 0.5,
        "对照：裸 min-height 100 经 ar 1/1 → 盒 100×100，实测 {}×{}",
        t.width,
        t.height
    );
}

#[test]
fn rk515_probe_min_only_no_ar() {
    // 探针 c1：裸 min-height:100px、无 ar、空内容 → 高是否 100（min 尊重面）。
    let html = r#"<html><body>
<div class="container"><div id="t" class="abspos" style="left:0; min-height:100px;"></div></div>
</body></html>"#;
    let t = rk515_box(html, CONTAINER_CSS, "t");
    assert!(
        (t.height - 100.0).abs() < 0.5,
        "探针：裸 min-height 100 无 ar → 高 100，实测 {}×{}",
        t.width,
        t.height
    );
}

#[test]
fn rk515_probe_definite_height_ar_transfer() {
    // 探针 c2：height:100px + ar 1/1（definite 块传比）→ 宽 100？
    let html = r#"<html><body>
<div class="container"><div id="t" class="abspos" style="left:0; height:100px; aspect-ratio:1/1;"></div></div>
</body></html>"#;
    let t = rk515_box(html, CONTAINER_CSS, "t");
    assert!(
        (t.width - 100.0).abs() < 0.5,
        "探针：height 100 + ar 1/1 → 宽 100，实测 {}×{}",
        t.width,
        t.height
    );
}
