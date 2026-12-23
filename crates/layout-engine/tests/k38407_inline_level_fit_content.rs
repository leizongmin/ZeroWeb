//! k38407（css-sizing-3 §5.2 × CSS2 §10.3.9）行内级原子盒 shrink-to-fit 钉测：
//! width:auto 的 inline-block = min(max(min-content, available), max-content)，
//! 不继承父块 stretch 宽。修复前 taffy block 同 BFC 臂把父容器 stretch 宽
//! 注入 known.width——0 宽 float 内原子盒测 0 宽、宽容器内空白原子盒拉伸
//! 满宽（WPT css-text/white-space/white-space-intrinsic-size-021 83F 根因）。
//! kill-switch 负证见同目录 `k38407_inline_level_fit_content_kill_switch.rs`。

use zero_layout_engine::{LayoutEngine, LayoutResult};

fn layout(inner: &str) -> (LayoutResult, zero_dom::Document) {
    let html = format!(r#"<html><body style="margin:0">{}</body>"#, inner);
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result: LayoutResult = engine.compute(&doc, &styles);
    (result, doc)
}

fn find_width_height(r: &LayoutResult, doc: &zero_dom::Document, id: &str) -> (f32, f32) {
    fn walk<'a>(
        b: &'a zero_layout_engine::types::LayoutBox,
        id: &str,
        doc: &zero_dom::Document,
    ) -> Option<&'a zero_layout_engine::types::LayoutBox> {
        if b.node_id
            .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
        {
            return Some(b);
        }
        b.children.iter().find_map(|c| walk(c, id, doc))
    }
    let b = walk(&r.root, id, doc).unwrap_or_else(|| panic!("#{id} 在树"));
    (b.width, b.height)
}

fn assert_wh(r: &LayoutResult, doc: &zero_dom::Document, id: &str, want_w: f32, want_h: f32) {
    let (w, h) = find_width_height(r, doc, id);
    assert!(
        (w - want_w).abs() <= 0.5 && (h - want_h).abs() <= 0.5,
        "#{id} 应 {want_w}×{want_h}，got {w}×{h}"
    );
}

#[test]
fn narrow_zero_width_float_inline_block_shrinks_to_min_content() {
    // 0 宽 float（min-content 域，WPT 021 narrow 臂同形）：
    // "X"→10・" X"（折叠前导空格）→10・pre " X"（保留空格）→20・" "（折叠空白）→0。
    let (r, doc) = layout(
        r#"<div style="float:left;width:0;font:10px/1 Ahem"><div id="a" style="display:inline-block">X</div><div id="b" style="display:inline-block"> X</div><div id="c" style="display:inline-block;white-space:pre"> X</div><div id="d" style="display:inline-block"> </div></div>"#,
    );
    assert_wh(&r, &doc, "a", 10.0, 10.0);
    assert_wh(&r, &doc, "b", 10.0, 10.0);
    assert_wh(&r, &doc, "c", 20.0, 10.0);
    assert_wh(&r, &doc, "d", 0.0, 0.0);
}

#[test]
fn wide_float_inline_block_max_content() {
    // auto 宽 float（max-content 域）：逐盒 max-content，非容器宽 stretch。
    let (r, doc) = layout(
        r#"<div style="float:left;font:10px/1 Ahem"><div id="a" style="display:inline-block">X</div><div id="b" style="display:inline-block"> X</div><div id="c" style="display:inline-block;white-space:pre"> X</div><div id="d" style="display:inline-block"> </div></div>"#,
    );
    assert_wh(&r, &doc, "a", 10.0, 10.0);
    assert_wh(&r, &doc, "b", 10.0, 10.0);
    assert_wh(&r, &doc, "c", 20.0, 10.0);
    assert_wh(&r, &doc, "d", 0.0, 0.0);
}

#[test]
fn block_container_inline_block_no_stretch() {
    // 宽容器（available 800）内原子盒收缩内容宽：空白折叠盒 0×0（修复前拉伸
    // 800×0），break-spaces "X É" 30×10（保留空格计推进）。
    let (r, doc) = layout(
        r#"<p style="margin:0;font:10px/1 Ahem"><span id="a" style="display:inline-block">X</span> <span id="b" style="display:inline-block"> </span> <span id="c" style="display:inline-block;white-space:break-spaces">X É</span></p>"#,
    );
    assert_wh(&r, &doc, "a", 10.0, 10.0);
    assert_wh(&r, &doc, "b", 0.0, 0.0);
    assert_wh(&r, &doc, "c", 30.0, 10.0);
}

#[test]
fn multi_word_min_content_breaks_lines() {
    // 0 宽 float 内多词盒（collapse + wrap）：available=0 < min-content →
    // min-content 独行逐词断列 10×20（修复前单行 20×10）。
    let (r, doc) = layout(
        r#"<div style="float:left;width:0;font:10px/1 Ahem"><div id="a" style="display:inline-block">X É</div></div>"#,
    );
    assert_wh(&r, &doc, "a", 10.0, 20.0);
}
