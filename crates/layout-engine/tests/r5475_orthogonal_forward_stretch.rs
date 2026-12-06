//! R5475 主钉：orthogonal forward 行内轴 stretch 伪影修正
//!（css-writing-modes-3 §7.3 orthogonal-auto）。病理（nested-orthogonal-001，
//! chrome oracle 三层全 100×100）：vertical 盒下 htb 块级子经交换帧 taffy 把
//! auto 行内轴（物理高）拉到父传导值——中 htb h=784 == 外 vlr h=784 == body
//! content width 三点互证。修法＝chain 起点（vertical 父 + htb 子 + stretch
//! 签名）重写内容 extent ＋ auto 高祖先链向上收缩。样式内联（compute_styles
//! 不读 <style> author 表；同 r4464/r5468 工艺）。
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

/// 三层正交嵌套主链：外 vlr → 中 htb → 内 vrl(definite 100)。
#[test]
fn r5475_nested_orthogonal_chain_heals_to_fit_content() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="outer" style="writing-mode:vertical-lr"><div id="mid" style="writing-mode:horizontal-tb"><div id="inner" style="writing-mode:vertical-rl;height:100px">&nbsp;</div></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    // chrome oracle：三层全 100×100（外 vlr fit-content = 内层列 extent 100）。
    let outer = box_of(&doc, &r, "outer");
    assert_eq!(
        outer.height, 100.0,
        "外 vlr 物理 h＝行内轴 fit-content 100（旧径 junk 拉伸）"
    );
    assert_eq!(outer.content_height, 100.0, "外 vlr ch 同步");
    let mid = box_of(&doc, &r, "mid");
    assert_eq!(mid.height, 100.0, "中 htb height auto＝内容高 100（旧径传导 junk）");
    let inner = box_of(&doc, &r, "inner");
    assert_eq!(inner.height, 100.0, "内 vrl definite height 不触臂");
    // 祖先收缩：body auto 高链上修到内容 100 后，根链 ICB fill 语义收口 600
    //（chrome html/body 视口高同值）；旧径＝传导 junk 残撑 > 600。
    let body = &r.root.children.last().expect("body 在树");
    assert_eq!(
        body.height, 600.0,
        "body＝ICB fill 600（内容 100 已收缩，junk 残撑清除）"
    );
}

/// definite height 子：height Auto gate 不 fire，几何保持显式值。
#[test]
fn r5475_definite_height_child_chain_does_not_fire() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="outer" style="writing-mode:vertical-lr"><div id="leaf" style="writing-mode:horizontal-tb;height:50px">x</div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let leaf = box_of(&doc, &r, "leaf");
    assert_eq!(leaf.height, 50.0, "definite height 50 不触臂（height Auto gate）");
}
