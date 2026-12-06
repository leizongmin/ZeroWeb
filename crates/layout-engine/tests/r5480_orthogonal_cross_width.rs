//! R5480 主钉：orthogonal 嵌套宽度轴 fill junk 修正
//!（css-writing-modes-3 §7.3 orthogonal-auto 宽度向）。病理
//!（orthogonal-writing-mode-with-scrollable-descendant）：outer vlr → orthogonal
//! htb → parent htb(width auto, overflow:auto) → content 10×80——交换帧 taffy
//! fill 环 orthogonal w=79==outer 79、parent w=784（body 传导）。修法＝W1
//! chain 起点（orthogonal 容器下 htb 子宽>父宽签名）＋W2 fill 环（子宽≈自身宽）
//! ＋vertical 容器块轴 Σ resync。样式内联（compute_styles 不读 <style> 表）。
use zero_dom::Document;
use zero_layout_engine::LayoutResult;
use zero_style_system::StyleSystem;

fn box_of<'a>(doc: &'a Document, r: &'a LayoutResult, id: &str) -> &'a zero_layout_engine::types::LayoutBox {
    fn walk<'a>(
        b: &'a zero_layout_engine::types::LayoutBox,
        doc: &Document,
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
    walk(&r.root, doc, id, &mut out);
    out.unwrap_or_else(|| panic!("box {id} 不在树"))
}

fn compute(html: &str) -> LayoutResult {
    let doc: Document = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    engine.compute(&doc, &styles)
}

/// 三层正交嵌套宽度链：外 vlr → 中 htb → 滚动容器 htb(width auto) → content 10×80。
#[test]
fn r5480_cross_width_chain_heals_to_content_extent() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="outer" style="writing-mode:vertical-lr"><div id="orth" style="writing-mode:horizontal-tb"><div id="parent" style="height:79px;overflow:auto"><div id="content" style="width:10px;height:80px"></div></div></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    // W1：parent 784 junk → 内容 extent 10。
    let parent = box_of(&doc, &r, "parent");
    assert_eq!(
        parent.width, 10.0,
        "parent w＝内容 extent 10（旧径 junk 784 body 传导）"
    );
    // W2：orth fill 环 79→10。
    let orth = box_of(&doc, &r, "orth");
    assert_eq!(orth.width, 10.0, "orth w＝fit-content 10（旧径 fill 环 79）");
    // resync：outer 块轴 Σ＝10。
    let outer = box_of(&doc, &r, "outer");
    assert_eq!(outer.width, 10.0, "outer w＝Σ 子宽 10（旧径环值 79）");
    // 高轴不触：parent definite 79 保持，orth/outer h 不变。
    assert_eq!(parent.height, 79.0, "parent definite h 不触宽度臂");
    assert_eq!(outer.height, 79.0, "outer h 高轴域不触");
    // content 本体几何不动。
    let content = box_of(&doc, &r, "content");
    assert_eq!((content.width, content.height), (10.0, 80.0), "content 10×80 不变");
}

/// definite 宽 orth：W2 不触（width Auto gate）；parent fill orth content 宽
///（W1 provenance＝父 definite → fill 父 content）。
#[test]
fn r5480_definite_width_orth_fills_content_not_extent() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="outer" style="writing-mode:vertical-lr"><div id="orth" style="writing-mode:horizontal-tb;width:79px"><div id="parent" style="height:79px;overflow:auto"><div id="content" style="width:10px;height:80px"></div></div></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let orth = box_of(&doc, &r, "orth");
    assert_eq!(orth.width, 79.0, "orth definite w 79 不触臂（width Auto gate）");
    let parent = box_of(&doc, &r, "parent");
    assert_eq!(
        parent.width, 79.0,
        "parent width auto＝fill orth content 79（provenance 分派）"
    );
}
