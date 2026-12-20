//! R5473 vertical caption 带块级子臂主钉（WPT block-flow-direction-vrl-019/srl-059
//! 同构案体：body 下 vertical-rl `display:table-caption` 含块级 div 子）。病理：
//! caption-as-table retrofit（R4436）gate 无子盒不接 → 空网格 shrink_table_to_block_
//! content 按 htb 语义收缩 → cap 块轴 extent 塌单列（w=20 应 Σ 子列）、显式 height 丢
//!（height:180px 实 h=100）、vrl 子列左起向右堆（方向反，css-writing-modes-3 §3.1
//! 块流右到左）、子块轴 junk 传染（border-right 子 w=40 实 20）。
//!
//! 修后（table.rs layout_vertical_caption_with_block_children，chrome oracle
//! /tmp/zw-p4443/e5473/p1-p4 探针逐值锚定）：
//! - cap 行内轴（物理高）= definite CSS height；auto = max 块子行内 outer；
//! - cap 块轴（物理宽）= Σ 块子块轴 margin-box outer；
//! - 子 restack：vrl 首子贴物理右缘向左堆（§7.3），border 计入子 border-box；
//! - 子行内轴：显式 height 直算（content-box + 纵向 frame）。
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

#[test]
fn r5473_caption_explicit_height_180_preserved() {
    let f = compute(
        r#"<html><body style="margin:0"><div id="cap" style="display:table-caption;writing-mode:vertical-rl;height:180px"><div id="s1" style="width:20px;height:100px;background:blue">AAAA</div></div></body></html>"#,
    );
    let cap = box_of(&f, "cap");
    assert_eq!(cap.height, 180.0, "cap 显式 height:180px 保留（旧径塌 100）");
    assert_eq!(cap.width, 20.0, "cap 块轴 extent = Σ 子列（单子 20）");
    let s1 = box_of(&f, "s1");
    assert_eq!(s1.height, 100.0, "子显式 height 直算");
    assert_eq!(s1.x, 0.0, "单子贴物理右缘（cap w=20-子 20）");
    assert_eq!(s1.width, 20.0);
}

#[test]
fn r5473_caption_auto_height_max_child_and_rtl_restack() {
    let f = compute(
        r#"<html><body style="margin:0"><div id="cap" style="display:table-caption;writing-mode:vertical-rl"><div id="s1" style="width:20px;height:100px;background:blue">AAAA</div><div id="s2" style="width:20px;height:100px;background:blue">BBBB</div><div id="s3" style="width:20px;height:100px;background:blue">CCCC</div></div></body></html>"#,
    );
    let cap = box_of(&f, "cap");
    assert_eq!(cap.height, 100.0, "cap auto 行内轴 = max 子行内 outer");
    assert_eq!(cap.width, 60.0, "cap 块轴 extent = Σ 3 子列（旧径塌单列 20）");
    // vrl 块流右到左（css-writing-modes-3 §3.1）：首子贴物理右缘向左堆。
    let s1 = box_of(&f, "s1");
    let s2 = box_of(&f, "s2");
    let s3 = box_of(&f, "s3");
    assert_eq!(s1.x, 40.0, "首子贴右缘（chrome oracle p2 x=40）");
    assert_eq!(s2.x, 20.0);
    assert_eq!(s3.x, 0.0);
    for (id, b) in [("s1", s1), ("s2", s2), ("s3", s3)] {
        assert_eq!(b.width, 20.0, "子 {id} 块轴 border-box 宽");
        assert_eq!(b.height, 100.0, "子 {id} 行内轴高");
        assert_eq!(b.y, 0.0, "子 {id} 顶对齐（行内轴无累计游标）");
    }
}

#[test]
fn r5473_caption_child_border_counts_into_block_extent() {
    let s2 = r#"<div id="s2" style="width:20px;height:100px;background:blue">BBBB</div>"#;
    let s3 = r#"<div id="s3" style="width:20px;height:100px;background:blue">CCCC</div>"#;
    let s1b = r#"<div id="s1" style="width:20px;height:100px;background:blue;border-right:20px solid #00f">AAAA</div>"#;
    let html = format!(
        r#"<html><body style="margin:0"><div id="cap" style="display:table-caption;writing-mode:vertical-rl;height:180px">{s1b}{s2}{s3}{s2}</div></body></html>"#
    );
    let f = compute(&html);
    let cap = box_of(&f, "cap");
    assert_eq!(cap.height, 180.0, "cap 显式 height 保留");
    assert_eq!(
        cap.width, 100.0,
        "cap 块轴 extent = 40+20+20+20（旧径 taffy junk 传染塌值）"
    );
    // taffy auto 列宽不含水平 border（junk 源）；臂按 style border LR 修正。
    let s1 = box_of(&f, "s1");
    assert_eq!(s1.width, 40.0, "border-right 子 border-box = 20+20（chrome oracle p3）");
    assert_eq!(s1.x, 60.0, "首子贴右缘（100-40）");
    let s2b = box_of(&f, "s2");
    let s3b = box_of(&f, "s3");
    assert_eq!(s2b.x, 40.0);
    assert_eq!(s3b.x, 20.0);
}
