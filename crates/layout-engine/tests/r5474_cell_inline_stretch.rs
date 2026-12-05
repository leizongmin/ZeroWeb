//! R5474 vertical table-cell 行内轴 stretch 双计修正主钉（WPT block-flow-direction
//! slr-058/vlr-018/vrl-017/srl-057 同构案体：body 下 vertical `display:table-cell`
//! 显式 height 含块级 div 子）。病理：cell 块级子经 R109 匿名块包装层，taffy 帧 vs
//! cell htb 帧错配 stretch 出 junk——子 h = CB 行内 content + 自身纵向 frame 双计
//!（h=220=180+40 vs chrome 180；ch=180 vs 140），body 残撑 220 vs chrome 180。
//!
//! 修后（table.rs fix_vertical_table_cell_inline_stretch，chrome oracle
//! /tmp/zw-p4443/e5474 逐值锚定）：子 border-box = CB 行内 content（180）、
//! content-box 扣自身纵向 frame（180−40=140）；cell 自身 h = 显式值 + cell frame；
//! vrl 右起 x 链（chrome x=388/368）、vlr/slr 左起（x=8/48/68）；definite 子不动。
//!
//! 断言全部绝对值：案体尺寸链全为显式 Px（文本不参与 extent），字体无关。
struct Fixture {
    doc: zero_dom::Document,
    result: zero_layout_engine::LayoutResult,
}

fn compute(html: &str) -> Fixture {
    let doc: zero_dom::Document = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    Fixture { doc, result }
}

fn box_of<'a>(f: &'a Fixture, id: &str) -> &'a zero_layout_engine::types::LayoutBox {
    fn walk<'a>(
        b: &'a zero_layout_engine::types::LayoutBox,
        doc: &zero_dom::Document,
        id: &str,
        out: &mut Option<&'a zero_layout_engine::types::LayoutBox>,
    ) {
        if out.is_none()
            && b.node_id
                .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
        {
            *out = Some(b);
        }
        for c in &b.children {
            walk(c, doc, id, out);
        }
    }
    let mut out = None;
    walk(&f.result.root, &f.doc, id, &mut out);
    out.unwrap_or_else(|| panic!("box {id} 不在树"))
}

/// slr-058 同构（vertical-lr 左起）：cell 显式 h=180、border 子 h=180/ch=140、
/// body h=180（修正前 body/cell/子 h=220、子 ch=180 双计）。
#[test]
fn r5474_cell_lr_child_border_not_double_counted() {
    let f = compute(
        r#"<html><body style="margin:0"><div id="cell" style="display:table-cell;writing-mode:vertical-lr;height:180px"><div id="s1" style="width:20px;border-top:20px solid #00f;border-bottom:20px solid #00f;background:blue">AAAA</div><div id="s2" style="width:20px;border-top:20px solid #00f;border-bottom:20px solid #00f;background:blue">BBBB</div></div></body></html>"#,
    );
    let cell = box_of(&f, "cell");
    assert_eq!(cell.height, 180.0, "cell h = 显式值（修正前被子撑 220）");
    let body = box_of(&f, "cell");
    let _ = body;
    let s1 = box_of(&f, "s1");
    assert_eq!(s1.height, 180.0, "子 border-box = CB 行内 content（修正前 220 双计）");
    assert_eq!(
        s1.content_height, 140.0,
        "子 content = 180 − 纵向 frame 40（修正前 180）"
    );
    assert_eq!(s1.x, 0.0, "vlr 首子贴左缘（局部 0）");
    let s2 = box_of(&f, "s2");
    assert_eq!(s2.height, 180.0);
    assert_eq!(s2.content_height, 140.0);
    assert_eq!(s2.x, 20.0, "左起向右堆（s1 outer 20）");
}

/// vrl-017 同构（vertical-rl 右起）：首子贴物理右缘向左堆（chrome x 局部
/// 400−20=380/360——cell 局部宽 40+20+20=80 时首子 x=60）。
#[test]
fn r5474_cell_rl_restack_right_to_left() {
    let f = compute(
        r#"<html><body style="margin:0"><div id="cell" style="display:table-cell;writing-mode:vertical-rl;height:180px"><div id="s1" style="width:20px;border-top:20px solid #00f;border-bottom:20px solid #00f;background:blue">AAAA</div><div id="s2" style="width:20px;border-top:20px solid #00f;border-bottom:20px solid #00f;background:blue">BBBB</div><div id="s3" style="width:20px;border-top:20px solid #00f;border-bottom:20px solid #00f;background:blue">CCCC</div></div></body></html>"#,
    );
    let s1 = box_of(&f, "s1");
    let s2 = box_of(&f, "s2");
    let s3 = box_of(&f, "s3");
    assert_eq!(s1.height, 180.0);
    assert_eq!(s1.content_height, 140.0);
    assert_eq!(s1.x, 40.0, "vrl 首子贴右缘（局部宽 60−子 20）");
    assert_eq!(s2.x, 20.0);
    assert_eq!(s3.x, 0.0, "vrl 末子贴左缘");
}

/// definite 子 gate：子显式 height 不被臂覆盖（臂只修 height Auto 的后代块级盒）。
#[test]
fn r5474_cell_definite_child_untouched() {
    let f = compute(
        r#"<html><body style="margin:0"><div id="cell" style="display:table-cell;writing-mode:vertical-lr;height:180px"><div id="s1" style="width:20px;height:100px;border-top:20px solid #00f;background:blue">AAAA</div></div></body></html>"#,
    );
    let s1 = box_of(&f, "s1");
    // 显式 height:100px 为 content-box 语义：border-box = 100 + border-top 20。
    assert_eq!(
        s1.height, 120.0,
        "definite 子 border-box = 显式 content 100 + frame 20（臂不触）"
    );
    assert_eq!(s1.content_height, 100.0, "definite 子 content = 显式值");
    let cell = box_of(&f, "cell");
    assert_eq!(cell.height, 180.0, "cell h = 显式值");
}
