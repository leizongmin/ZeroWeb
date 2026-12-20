//! rk514 刀⑭ 钉测（css-sizing-4 §funcdef-width-stretch + css-writing-modes-3
//! §5.2）：stretch() height 槽定值链向下传播——槽父（写面捕获后 computed
//! height 退 fallback Auto）对子百分比/`stretch` 关键字高是明确包含块（R695
//! 子 % 链消费，修前子被 compute-to-auto 塌 0）；竖排节点 % margin 基＝CB
//! 行内尺寸（物理高）。WPT css/css-sizing/stretch-function-block-size-*
//! 家族锚形。

/// 布局 inline HTML 并取指定 id 盒（视口 800×600，生产默认路径；rk520h 同构）。
fn rk514_box(html: &str, css: &str, id: &str) -> crate::types::LayoutBox {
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
.fill { height: 100%; }
"#;

#[test]
fn rk514_pct_child_resolves_against_slot_parent() {
    // 槽父 stretch(150px)−mb50 → 内容高 100；子 height:100% 应 100（修前 R695
    // 把子 % compute-to-auto → 塌 0）。
    let html = r#"<html><body>
<div class="column"><div style="height: stretch(150px); margin-bottom: 50px;"><div id="t" class="fill"></div></div></div>
</body></html>"#;
    let t = rk514_box(html, COLUMN_CSS, "t");
    assert!(
        (t.height - 100.0).abs() < 0.5,
        "槽父内容高 100 → 子 100% 应 100，实测 {}",
        t.height
    );
}

#[test]
fn rk514_pct_child_resolves_against_pct_slot_parent() {
    // % 内参同链：stretch(75%)×200−50 → 100。
    let html = r#"<html><body>
<div class="column"><div style="height: stretch(75%); margin-bottom: 50px;"><div id="t" class="fill"></div></div></div>
</body></html>"#;
    let css = r#".column { float: left; width: 25px; height: 200px; }
.fill { height: 100%; }"#;
    let t = rk514_box(html, css, "t");
    assert!(
        (t.height - 100.0).abs() < 0.5,
        "stretch(75%)×200−50 → 子 100% 应 100，实测 {}",
        t.height
    );
}

#[test]
fn rk514_stretch_keyword_child_fills_slot_parent() {
    // 子 `height: stretch`（css-sizing-4 §7 裸关键字，R4086 Percentage(100)
    // 同链）对槽父内容高 100 拉满。
    let html = r#"<html><body>
<div class="column"><div style="height: stretch(150px); margin-bottom: 50px;"><div id="t" class="fill"></div></div></div>
</body></html>"#;
    let css = r#".column { float: left; width: 25px; height: 200px; }
.fill { height: stretch; }"#;
    let t = rk514_box(html, css, "t");
    assert!(
        (t.height - 100.0).abs() < 0.5,
        "槽父内容高 100 → 子 stretch 应 100，实测 {}",
        t.height
    );
}

#[test]
fn rk514_min_max_slot_children_keep_taffy_native() {
    // min/max 槽父（computed height Px definite）子 % 已绿——刀⑭ 不得翻红：
    // min 槽抬 10→100、max 槽压 200→100，子 100% 双 100。
    let html = r#"<html><body>
<div class="column"><div style="height: 10px; min-height: stretch(150px); margin-bottom: 50px;"><div id="tmin" class="fill"></div></div></div>
<div class="column"><div style="height: 200px; max-height: stretch(150px); margin-bottom: 50px;"><div id="tmax" class="fill"></div></div></div>
</body></html>"#;
    let css = r#".column { float: left; width: 25px; height: 200px; }
.fill { height: 100%; }"#;
    let tmin = rk514_box(html, css, "tmin");
    assert!(
        (tmin.height - 100.0).abs() < 0.5,
        "min 槽父 100 → 子 100% 应 100，实测 {}",
        tmin.height
    );
    let tmax = rk514_box(html, css, "tmax");
    assert!(
        (tmax.height - 100.0).abs() < 0.5,
        "max 槽父 100 → 子 100% 应 100，实测 {}",
        tmax.height
    );
}

#[test]
fn rk514_orthogonal_child_pct_height_against_slot_parent() {
    // 正交子（vertical-lr）height:100% 对 htb 槽父内容高 100 解析
    //（css-writing-modes-4 §orthogonal-auto 可用行内尺寸）。
    let html = r#"<html><body>
<div style="width: 100px; height: stretch(150px); margin-bottom: 50px;"><div id="t" class="vtest"></div></div>
</body></html>"#;
    let css = r#".vtest { writing-mode: vertical-lr; width: 100px; height: 100%; }"#;
    let t = rk514_box(html, css, "t");
    assert!(
        (t.height - 100.0).abs() < 0.5,
        "槽父内容高 100 → 正交子 100% 应 100，实测 {}",
        t.height
    );
}

#[test]
fn rk514_vertical_margin_pct_base_is_cb_inline_size() {
    // 竖排节点（继承 vertical-lr）% margin 基＝CB 行内尺寸（物理高 100，
    // 非 CB 宽 200）：width:stretch(75%)×200=150 − margin-right 50%×100=50
    // → border box 宽 100。
    let html = r#"<html><body>
<div class="vcontainer"><div id="t" class="vtest"></div></div>
</body></html>"#;
    let css = r#".vcontainer { writing-mode: vertical-lr; width: 200px; height: 100px; }
.vtest { width: stretch(75%); margin-right: 50%; }"#;
    let t = rk514_box(html, css, "t");
    assert!(
        (t.width - 100.0).abs() < 0.5,
        "75%×200 − 50%×100（CB 行内尺寸）→ 宽 100，实测 {}",
        t.width
    );
}

#[test]
fn rk514_htb_margin_pct_base_stays_cb_width() {
    // 横排对照：% margin 基不变＝CB 宽（CSS2 §8.3）——rk520h
    // negative_margin_and_pct_margin_against_cb_width 同形，防换基误伤。
    let html = r#"<html><body>
<div style="float: left; width: 20px; height: 200px;"><div id="tpct" style="height: stretch(140px); margin-bottom: 200%;">&nbsp;</div></div>
</body></html>"#;
    let tpct = rk514_box(html, "", "tpct");
    assert!(
        (tpct.height - 100.0).abs() < 0.5,
        "横排 % margin 基仍＝CB 宽：140−200%×20 → 100，实测 {}",
        tpct.height
    );
}

#[test]
fn rk514_orthogonal_margin_pct_base_is_htb_cb_width() {
    // 正交流（竖排子、htb CB）：margin % 基＝**CB** 行内尺寸＝CB 宽 100（非 CB
    // 高 200，非自身 wm 行内轴）：height:stretch(75%)×200=150 − margin-bottom
    // 50%×100=50 → 高 100（WPT stretch-function-inline-size-orthogonal-001
    // assert 同构；首版按自身 wm 定向的回归钉）。
    let html = r#"<html><body>
<div style="width: 100px; height: 200px;"><div id="t" class="otest"></div></div>
</body></html>"#;
    let css = r#".otest { writing-mode: vertical-lr; width: 100px; height: stretch(75%); margin-bottom: 50%; }"#;
    let t = rk514_box(html, css, "t");
    assert!(
        (t.height - 100.0).abs() < 0.5,
        "正交流 % margin 基＝CB 宽：150−50%×100 → 高 100，实测 {}",
        t.height
    );
}
