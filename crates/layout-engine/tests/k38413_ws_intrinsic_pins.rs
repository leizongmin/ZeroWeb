//! k38413（css-text-4 §white-space × css-sizing-3 §intrinsic-sizes）white-space
//! 内在尺寸四臂钉测：
//! - A 测量 preserve 门扩 BreakSpaces——纯空白 break-spaces 原子盒不再走空叶 0 宽；
//! - B 悬挂越界空白剔除——pre-wrap 空格越出约束不计测量宽（min-content 腿）；
//! - C break-spaces 空格贴前单元——断点在空格后（"X␣" 不可再拆）；
//! - E flatten run 读子树文本节点自身 white-space 条目（R5081 注入形态，
//!   preserve-breaks ::before \A 在 collapse nowrap 容器保持强制断行）。
//!
//! 根域：WPT css-text/white-space/white-space-intrinsic-size-021 余 25F
//! （k38407 治愈 58F 后残余：A=8 B=9 C=6 E=2）。
//! kill-switch 负证见同目录 `k38413_ws_intrinsic_pins_kill_switch.rs`。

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

/// Arm A：0 宽 float（min-content 域）内纯空白 break-spaces 盒 = 空格占宽
///（ws021 div15/16：got 0 应 10；修复前空叶早返 0×0）。
#[test]
fn break_spaces_whitespace_only_min_content() {
    let (r, doc) = layout(
        r#"<div style="float:left;width:0;font:10px/1 Ahem"><div id="a" style="display:inline-block;white-space:break-spaces"> </div><div id="b" style="display:inline-block;white-space:break-spaces">  </div></div>"#,
    );
    assert_wh(&r, &doc, "a", 10.0, 10.0);
    assert_wh(&r, &doc, "b", 10.0, 20.0);
}

/// Arm A 宽域：普通块内纯空白 break-spaces 原子盒 10×10（修复前 0×0）。
#[test]
fn break_spaces_whitespace_only_max_content() {
    let (r, doc) = layout(
        r#"<p style="margin:0;font:10px/1 Ahem"><span id="a" style="display:inline-block;white-space:break-spaces"> </span></p>"#,
    );
    assert_wh(&r, &doc, "a", 10.0, 10.0);
}

/// Arm B：0 宽域（s2f 探针 Definite(0)）pre-wrap 悬挂越界空格剔除——
/// " " 0×10、"  " 0×10、"X  É" 10×20（悬挂空格不计测量宽，X/É 独占行）。
#[test]
fn pre_wrap_hanging_space_excluded_from_min_content() {
    let (r, doc) = layout(
        r#"<div style="float:left;width:0;font:10px/1 Ahem"><div id="a" style="display:inline-block;white-space:pre-wrap"> </div><div id="b" style="display:inline-block;white-space:pre-wrap">  </div><div id="c" style="display:inline-block;white-space:pre-wrap">X  É</div></div>"#,
    );
    assert_wh(&r, &doc, "a", 0.0, 10.0);
    assert_wh(&r, &doc, "b", 0.0, 10.0);
    assert_wh(&r, &doc, "c", 10.0, 20.0);
}

/// Arm B 宽域对照：max-content 空格计宽不动（"X  É" 40×10、ws021 wide PASS 案锚）。
#[test]
fn pre_wrap_max_content_counts_spaces() {
    let (r, doc) = layout(
        r#"<p style="margin:0;font:10px/1 Ahem"><span id="a" style="display:inline-block;white-space:pre-wrap">X  É</span></p>"#,
    );
    assert_wh(&r, &doc, "a", 40.0, 10.0);
}

/// Arm B 配套：div83 形态（preserve wrap + x-br 前置悬挂空格）——x-br flatten run
/// \n 消费留下的零宽书签位片段不得把测量右缘毒化到 hang 空格之后（got 20 应 10）。
#[test]
fn pre_wrap_xbr_hanging_space_zero_width_marker_excluded() {
    let mut doc = zero_dom::parse_html(
        r#"<html><body style="margin:0"><div style="float:left;width:0;font:10px/1 Ahem"><div id="t" style="display:inline-block;border:solid black;white-space:pre-wrap">X <x-br></x-br>É</div></div></body></html>"#,
    );
    fn find_xbr(doc: &zero_dom::Document, id: zero_dom::NodeId) -> Option<zero_dom::NodeId> {
        if let Some(node) = doc.get(id) {
            if matches!(&node.kind, zero_dom::NodeKind::Element(e) if e.name.local == *"x-br") {
                return Some(id);
            }
            for c in doc.child_nodes(id) {
                if let Some(hit) = find_xbr(doc, c) {
                    return Some(hit);
                }
            }
        }
        None
    }
    let xbr = find_xbr(&doc, doc.root()).expect("x-br 在树");
    let nl = doc.create_text_node("\n");
    let _ = doc.append_child(xbr, nl);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let mut styles = sys.compute_styles(&doc, &[]);
    let pseudo_style = zero_style_system::ComputedStyle {
        white_space: zero_style_system::WhiteSpaceValue::PreLine,
        ..Default::default()
    };
    styles.insert(nl, pseudo_style);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    // fixture 形态：.container > div = inline-block + border（client 区不含 border），
    // 断言对齐 clientWidth/clientHeight = content 区。
    fn find_box<'a>(
        b: &'a zero_layout_engine::types::LayoutBox,
        id: &str,
        doc: &zero_dom::Document,
    ) -> Option<&'a zero_layout_engine::types::LayoutBox> {
        if b.node_id
            .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
        {
            return Some(b);
        }
        b.children.iter().find_map(|c| find_box(c, id, doc))
    }
    let b = find_box(&r.root, "t", &doc).expect("#t 在树");
    let (cw, ch) = (b.content_width, b.content_height);
    assert!(
        (cw - 10.0).abs() <= 0.5 && (ch - 20.0).abs() <= 0.5,
        "div83 client 区应 10×20（X␣ / É 两行，悬挂空格与零宽书签位不计宽），got {cw}×{ch}"
    );
}

/// Arm C：min-content 域 break-spaces 空格贴前单元——"X É" 断点在空格后
///（"X␣"=20 不可拆，got 10 应 20）、" X" 前导空格独立（10×20）。
#[test]
fn break_spaces_space_glue_min_content() {
    let (r, doc) = layout(
        r#"<div style="float:left;width:0;font:10px/1 Ahem"><div id="a" style="display:inline-block;white-space:break-spaces">X É</div><div id="b" style="display:inline-block;white-space:break-spaces"> X</div><div id="c" style="display:inline-block;white-space:break-spaces">X  É</div></div>"#,
    );
    assert_wh(&r, &doc, "a", 20.0, 20.0);
    assert_wh(&r, &doc, "b", 10.0, 20.0);
    assert_wh(&r, &doc, "c", 20.0, 20.0);
}

/// Arm C 宽域对照：max-content 总宽不变（空格计一次，"X É" 30×10 ws021 wide PASS 锚）。
#[test]
fn break_spaces_max_content_width_unchanged() {
    let (r, doc) = layout(
        r#"<p style="margin:0;font:10px/1 Ahem"><span id="a" style="display:inline-block;white-space:break-spaces">X É</span></p>"#,
    );
    assert_wh(&r, &doc, "a", 30.0, 10.0);
}

/// Arm E：R5081 注入形态（x-br::before content \a + 自身 PreLine 条目）在
/// collapse nowrap 容器保持强制断行（ws021 div82：got H10 应 H20）——flatten
/// run 不再按宿主继承的 nowrap 折叠 \A。宽容器同形（div178）。
#[test]
fn pseudo_preline_forced_break_survives_nowrap_container() {
    for (tag, width, want_h) in [("narrow", 0.0, 20.0), ("wide", 800.0, 20.0)] {
        let mut doc = zero_dom::parse_html(&format!(
            r#"<html><body style="margin:0"><div style="float:left;width:{width}px;font:10px/1 Ahem"><div id="t" style="display:inline-block;white-space:nowrap">X <x-br></x-br>É</div></div></body></html>"#
        ));
        // 定位 x-br（未知 inline 元素），模拟 inject_pseudo_text_nodes：
        // 注入 content \a 文本节点 + 伪元素自身 white-space 条目。
        fn find_xbr(doc: &zero_dom::Document, id: zero_dom::NodeId) -> Option<zero_dom::NodeId> {
            if let Some(node) = doc.get(id) {
                if matches!(&node.kind, zero_dom::NodeKind::Element(e) if e.name.local == *"x-br") {
                    return Some(id);
                }
                for c in doc.child_nodes(id) {
                    if let Some(hit) = find_xbr(doc, c) {
                        return Some(hit);
                    }
                }
            }
            None
        }
        let xbr = find_xbr(&doc, doc.root()).expect("x-br 在树");
        let nl = doc.create_text_node("\n");
        let _ = doc.append_child(xbr, nl);
        let mut sys = zero_style_system::StyleSystem::new();
        sys.set_viewport(800.0, 600.0);
        let mut styles = sys.compute_styles(&doc, &[]);
        let pseudo_style = zero_style_system::ComputedStyle {
            white_space: zero_style_system::WhiteSpaceValue::PreLine,
            ..Default::default()
        };
        styles.insert(nl, pseudo_style);
        let mut engine = LayoutEngine::new(800.0, 600.0);
        let r = engine.compute(&doc, &styles);
        let (_, h) = find_width_height(&r, &doc, "t");
        assert!((h - want_h).abs() <= 0.5, "{tag}: 强制断行 H 应 {want_h}，got {h}");
    }
}
