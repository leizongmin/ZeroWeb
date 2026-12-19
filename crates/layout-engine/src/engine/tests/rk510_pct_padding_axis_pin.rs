//! rk510 刀⑧ padding 百分比基准轴钉测（CSS2 §8.2 + css-writing-modes-3 §7.2）：
//! padding % 四侧恒对包含块宽（htb CB）／包含块行内尺寸（vm CB，R4465 旗标臂）。
//! 旧径 generate_item_list 以 Rect-vs-Size 按轴分解析子 padding 并经
//! set_unrounded_layout 全量回写 → 物理 top/bottom % 对 CB 高解（auto 高 → 0），
//! percent-padding-vlr-003/vrl-002 正交案红（206×115 vs 206×165）。
//! vm 臂（父竖排，全高基）维持 R4465 chrome oracle 口径不受本刀影响。

/// 布局 inline HTML 并取指定 id 元素的物理 padding 四元组 (left, top, right, bottom)。
fn rk510_phys_padding(html: &str, id: &str) -> (f32, f32, f32, f32) {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = crate::engine::LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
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
    let dom_id = doc.get_element_by_id(id).expect("目标元素应存在");
    let b = find(&result.root, dom_id).expect("目标盒应存在");
    (b.padding_left, b.padding_top, b.padding_right, b.padding_bottom)
}

#[test]
fn rk510_htb_cb_pct_padding_all_sides_against_width() {
    // 正交形（percent-padding-vlr-003 缩）：htb CB 宽 200 × vlr 子，物理四侧 %。
    let (l, t, r, b) = rk510_phys_padding(
        r#"<div style="width:200px"><div id="t" style="writing-mode:vertical-lr; height:50px; padding:10% 25% 2.5% 50%"></div></div>"#,
        "t",
    );
    assert_eq!(
        (l, t, r, b),
        (100.0, 20.0, 50.0, 5.0),
        "htb CB（含正交子）：padding % 四侧恒对 CB 宽 200（§8.2）"
    );
}

#[test]
fn rk510_htb_cb_definite_height_still_width_basis() {
    // 非正交形：CB 定宽 200 定高 100，top/bottom % 亦按宽（旧径按高解 10/5）。
    let (l, t, r, b) = rk510_phys_padding(
        r#"<div style="width:200px; height:100px"><div id="t" style="padding-top:10%; padding-bottom:5%"></div></div>"#,
        "t",
    );
    assert_eq!(
        (l, t, r, b),
        (0.0, 20.0, 0.0, 10.0),
        "htb CB 定高：物理 top/bottom % 基为宽 200（5%×200=10）而非高 100（5%×100=5）"
    );
}

#[test]
fn rk510_vm_cb_pct_padding_all_sides_against_height() {
    // vm 臂（R4465 形，chrome oracle）：vrl CB 行内尺寸＝物理高 160，四侧 % 全解 40。
    let (l, t, r, b) = rk510_phys_padding(
        r#"<div style="writing-mode:vertical-rl; height:160px"><div id="t" style="padding:25%"></div></div>"#,
        "t",
    );
    assert_eq!(
        (l, t, r, b),
        (40.0, 40.0, 40.0, 40.0),
        "vm CB：padding % 四侧恒对 CB 行内尺寸（物理高 160，R4465 口径不变）"
    );
}
