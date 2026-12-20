//! rk520c 刀⑩钉测（CSS2 §10.1 + css-values-4 §8.5）：无 positioned 祖先的
//! absolute 盒 `width: calc(含 %)` 的视口-CB（ICB）全式求值。
//! converter 对嵌套 calc 只认扁平 P%±Npx（extract_calc_percentage）→ taffy
//! Dimension 0；apply_calc_size_adjustments 对 abspos 子无 CB 基回退自宽 →
//! %×0+px 偏移 junk（sizing-orthog-htb-in-vlr-013 ref 臂 table
//! calc(52px+100%+52px) 塌 104，应 904）。扁平形 taffy 父基解析在父≠CB
//! （body 宽 904 ≠ ICB 800）时 % 部分同样错。

/// 布局 inline HTML 并取指定 id 盒（视口 800×600）。
fn rk520c_box(html: &str, css: &str, id: &str) -> crate::types::LayoutBox {
    let doc = zero_dom::parse_html(html);
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = crate::engine::LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let dom_id = doc.get_element_by_id(id).expect("目标元素应存在");
    fn find(root: &crate::types::LayoutBox, id: zero_dom::NodeId) -> Option<crate::types::LayoutBox> {
        let mut stack = vec![root.clone()];
        while let Some(b) = stack.pop() {
            if b.node_id == Some(id) {
                return Some(b);
            }
            stack.extend(b.children.iter().cloned());
        }
        None
    }
    find(&result.root, dom_id).expect("目标盒应存在")
}

/// html 宽 100vw+104（body 904 ≠ ICB 800）——父基错位判别的关键面。
const RK520C_WIDE_HTML: &str = "html { width: calc(52px + 100vw + 52px); }";

#[test]
fn rk520c_abspos_table_calc_pct_width_resolves_icb() {
    // vlr-013 ref 臂复刻缩形：table abspos width calc(52px+100%+52px) →
    // 100% = ICB 800 → 表 904，data cell 分配 800 于 x=52。
    // 修前：converter 嵌套 calc 塌 0 → 5a.1.5 自宽基 %×0+104 = 104。
    let css = format!(
        "{RK520C_WIDE_HTML}\n body {{ margin: 8px 0px; }}\n table {{ border-spacing: 0px; position: absolute; width: calc(52px + 100% + 52px); }}\n td {{ padding: 0px; }}\n #before, #after {{ width: 52px; }}\n #data {{ border: solid blue 3px; display: block; }}"
    );
    let html = r#"<html><body><table id="t"><tr><td id="before">S</td><td id="data">01 02 03 04 05 06 07 08</td><td id="after">S</td></tr></table></body></html>"#;
    let t = rk520c_box(html, &css, "t");
    assert!(
        (t.width - 904.0).abs() < 0.5,
        "table 宽＝52+100%×800+52＝904（§10.1 视口 CB），实测 {}",
        t.width
    );
    let d = rk520c_box(html, &css, "data");
    assert_eq!(d.width, 800.0, "data cell＝904−52−52＝800（列分配消费已正的表宽）");
    assert_eq!(d.x, 52.0, "data cell 列位 x=52");
}

#[test]
fn rk520c_abspos_div_nested_calc_pct_width_uses_icb() {
    // 共享面守卫：普通块 abspos 同嵌套 calc → 904（非表特有）。
    let css = format!(
        "{RK520C_WIDE_HTML}\n body {{ margin: 0; }}\n div {{ position: absolute; width: calc(52px + 100% + 52px); }}"
    );
    let html = r#"<html><body><div id="d">x</div></body></html>"#;
    let d = rk520c_box(html, &css, "d");
    assert!(
        (d.width - 904.0).abs() < 0.5,
        "abspos div 嵌套 calc 宽＝52+800+52＝904，实测 {}",
        d.width
    );
}

#[test]
fn rk520c_abspos_div_flat_calc_pct_width_uses_icb_not_parent() {
    // 扁平 calc(P%±Npx)：taffy 父基（body 904）→ %×904−10＝894 junk；
    // §10.1 应 ICB 基 800−10＝790。
    let css =
        format!("{RK520C_WIDE_HTML}\n body {{ margin: 0; }}\n div {{ position: absolute; width: calc(100% - 10px); }}");
    let html = r#"<html><body><div id="d">x</div></body></html>"#;
    let d = rk520c_box(html, &css, "d");
    assert!(
        (d.width - 790.0).abs() < 0.5,
        "abspos div calc(100%-10px)＝800−10＝790（父 904 基即错 104），实测 {}",
        d.width
    );
}
