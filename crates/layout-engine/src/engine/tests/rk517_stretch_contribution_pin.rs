//! rk517 刀⑰ 探针（css-sizing-4 §funcdef-width-stretch + css-sizing-3
//! §intrinsic-contribution）：非 replaced 块级子 stretch() 槽固有贡献——width
//! 槽 arg 即 margin-box 全额入账（min/max-content 两模式同值）、min/max 槽
//! clamp 内容贡献、frame 地板（border box 不缩到 padding 以下）、% margin 贡献
//! 语境 →0。WPT stretch-function-{,min-max-}contribution-001 锚形（各 5 行）。

/// 布局 inline HTML 并取指定 id 盒（视口 800×600；rk516 同构）。
fn rk517_box(html: &str, css: &str, id: &str) -> crate::types::LayoutBox {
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

/// 探针 c1（contribution-001 行1）：max-content 容器内非 replaced 子 width 槽
/// 贡献 = arg 100（mr 10px 槽内扣、walk 补回）——容器 100。
#[test]
fn rk517_block_width_slot_max_content() {
    let html = r#"<html><body><div id="w" class="c"><div style="width: stretch(100px); margin-right: 10px;"></div></div></body></html>"#;
    let w = rk517_box(html, r#".c { width: max-content; background: green; }"#, "w");
    assert!(
        (w.width - 100.0).abs() < 0.5,
        "探针：max-content 容器 width 槽子贡献 = arg 100，实测 {}",
        w.width
    );
}

/// 探针 c2（contribution-001 行2）：min-content 容器同槽——fixed arg 的
/// min-content 贡献同 = arg（margins included）。
#[test]
fn rk517_block_width_slot_min_content() {
    let html = r#"<html><body><div id="w" class="c"><div style="width: stretch(100px); margin-right: 10px;"></div></div></body></html>"#;
    let w = rk517_box(html, r#".c { width: min-content; background: green; }"#, "w");
    assert!(
        (w.width - 100.0).abs() < 0.5,
        "探针：min-content 容器 width 槽子贡献 = arg 100，实测 {}",
        w.width
    );
}

/// 探针 c3（contribution-001 行3）：border-box 槽 100（padding-right 20 内含）
/// → 贡献 100。
#[test]
fn rk517_block_width_slot_borderbox() {
    let html = r#"<html><body><div id="w" class="c"><div style="width: stretch(100px); padding-right: 20px; box-sizing: border-box;"></div></div></body></html>"#;
    let w = rk517_box(html, r#".c { width: max-content; background: green; }"#, "w");
    assert!(
        (w.width - 100.0).abs() < 0.5,
        "探针：border-box width 槽 100 → 贡献 100，实测 {}",
        w.width
    );
}

/// 探针 c4（contribution-001 行4）：% margin 贡献语境 →0——arg 100 全额入账。
#[test]
fn rk517_block_width_slot_pct_margin() {
    let html = r#"<html><body><div id="w" class="c"><div style="width: stretch(100px); margin-right: 20%;"></div></div></body></html>"#;
    let w = rk517_box(html, r#".c { width: max-content; background: green; }"#, "w");
    assert!(
        (w.width - 100.0).abs() < 0.5,
        "探针：% margin 贡献 →0，width 槽贡献 = 100，实测 {}",
        w.width
    );
}

/// 探针 c5（contribution-001 行5）：frame 地板——arg 50 < padding-left 100，
/// border box 不缩到 padding 以下 → 贡献 100。
#[test]
fn rk517_block_width_slot_frame_floor() {
    let html = r#"<html><body><div id="w" class="c"><div style="width: stretch(50px); padding-left: 100px;"></div></div></body></html>"#;
    let w = rk517_box(html, r#".c { width: max-content; background: green; }"#, "w");
    assert!(
        (w.width - 100.0).abs() < 0.5,
        "探针：arg 50 < padding 100 → frame 地板贡献 100，实测 {}",
        w.width
    );
}

/// 探针 m1（min-max-contribution-001 行1）：w500 + max-width 槽 100（mr 10
/// 槽内扣）→ cap 90 + walk 补回 10 → 100。
#[test]
fn rk517_maxw_slot_cap() {
    let html = r#"<html><body><div id="w" class="c"><div style="width: 500px; max-width: stretch(100px); margin-right: 10px;"></div></div></body></html>"#;
    let w = rk517_box(html, r#".c { width: max-content; background: green; }"#, "w");
    assert!(
        (w.width - 100.0).abs() < 0.5,
        "探针：max-width 槽 cap w500 → 贡献 100，实测 {}",
        w.width
    );
}

/// 探针 m2（min-max-contribution-001 行2）：w10 + min-width 槽 100（mr 10）
/// → floor 90 + 10 → 100。
#[test]
fn rk517_minw_slot_floor() {
    let html = r#"<html><body><div id="w" class="c"><div style="width: 10px; min-width: stretch(100px); margin-right: 10px;"></div></div></body></html>"#;
    let w = rk517_box(html, r#".c { width: max-content; background: green; }"#, "w");
    assert!(
        (w.width - 100.0).abs() < 0.5,
        "探针：min-width 槽 floor w10 → 贡献 100，实测 {}",
        w.width
    );
}

/// 探针 m3（min-max-contribution-001 行3）：w500 + max-width 槽 100 + pr 20
/// → cap 100 → 100。
#[test]
fn rk517_maxw_slot_cap_padding() {
    let html = r#"<html><body><div id="w" class="c"><div style="width: 500px; max-width: stretch(100px); padding-right: 20px;"></div></div></body></html>"#;
    let w = rk517_box(html, r#".c { width: max-content; background: green; }"#, "w");
    assert!(
        (w.width - 100.0).abs() < 0.5,
        "探针：max-width 槽 cap w500+pr20 → 贡献 100，实测 {}",
        w.width
    );
}

/// 探针 m4（min-max-contribution-001 行4）：w10 + min-width 槽 100 + border-right
/// 20 → floor 100（frame 20 地板不抬 arg）→ 100。
#[test]
fn rk517_minw_slot_floor_border() {
    let html = r#"<html><body><div id="w" class="c"><div style="width: 10px; min-width: stretch(100px); border-right: 20px solid green;"></div></div></body></html>"#;
    let w = rk517_box(html, r#".c { width: max-content; background: green; }"#, "w");
    assert!(
        (w.width - 100.0).abs() < 0.5,
        "探针：min-width 槽 floor w10+br20 → 贡献 100，实测 {}",
        w.width
    );
}

/// 探针 m5（min-max-contribution-001 行5）：容器子（auto 宽）max-width 槽 100
///（mr 10）+ 内部 w500 孙——walk 贡献 500 被 cap 90 → +10 → 100。
#[test]
fn rk517_maxw_slot_cap_container_child() {
    let html = r#"<html><body><div id="w" class="c"><div style="max-width: stretch(100px); margin-right: 10px;"><div style="width: 500px;"></div></div></div></body></html>"#;
    let w = rk517_box(html, r#".c { width: max-content; background: green; }"#, "w");
    assert!(
        (w.width - 100.0).abs() < 0.5,
        "探针：容器子 max-width 槽 cap walked 500 → 贡献 100，实测 {}",
        w.width
    );
}
