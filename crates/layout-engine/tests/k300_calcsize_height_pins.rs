//! k300（css-values-5 §8 calc-size）height 槽钉测：复刻 WPT css/css-values/
//! calc-size/calc-size-height.html 的 basic_tests 真值表——17 行 ×
//! auto/definite 容器两语境（target gCS height ＝ content-box 高，target 无
//! frame）。钉 R5117 后处理对 k187 槽承载形的让位（`calc-size(any,
//! 31% + 12px)` auto 容器 12px＝% 项按 0；definite 容器 43px＝% 相对 CB）。

use zero_dom::Document;
use zero_layout_engine::types::LayoutBox;
use zero_layout_engine::{LayoutEngine, LayoutResult};

fn find_by_id<'a>(b: &'a LayoutBox, id: &str, doc: &Document) -> Option<&'a LayoutBox> {
    if b.node_id
        .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
    {
        return Some(b);
    }
    for c in &b.children {
        if let Some(f) = find_by_id(c, id, doc) {
            return Some(f);
        }
    }
    None
}

fn target_height(value: &str, container_h: &str) -> f64 {
    let html = format!(
        r#"<html><body style="margin:0"><div id="container" style="font-size:20px;height:{container_h}"><div id="target" style="height:{value}"><div id="child" style="width:123px;height:10px"></div></div></div></body></html>"#
    );
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(780.0_f64, 493.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(780.0, 493.0);
    let r: LayoutResult = engine.compute(&doc, &styles);
    let t = find_by_id(&r.root, "target", &doc).expect("target 缺");
    f64::from(t.content_height)
}

/// WPT 页 basic_tests 真值表逐行（value, auto 容器期望, definite 100px 容器期望）。
#[test]
fn k300_calcsize_height_full_table() {
    let rows: &[(&str, f64, f64)] = &[
        ("calc-size(any, 357px)", 357.0, 357.0),
        ("calc-size(any, 31%)", 0.0, 31.0),
        ("calc-size(31%, size)", 10.0, 31.0),
        ("calc-size(max-content, 31%)", 0.0, 31.0),
        ("calc-size(fit-content, 72px)", 72.0, 72.0),
        ("calc-size(37px, 93px)", 93.0, 93.0),
        ("calc-size(83px, size * 3)", 249.0, 249.0),
        ("calc-size(min-content, size / 2)", 5.0, 5.0),
        ("calc-size(max-content, size * 1.2)", 12.0, 12.0),
        ("calc-size(fit-content, size / 2 + 30px)", 35.0, 35.0),
        ("calc-size(30px, 15em)", 300.0, 300.0),
        ("calc-size(calc-size(any, 30px), 15em)", 300.0, 300.0),
        ("calc-size(calc-size(2in, 30px), 15em)", 300.0, 300.0),
        ("calc-size(calc-size(min-content, 30px), 15em)", 300.0, 300.0),
        ("calc-size(calc-size(min-content, size), size)", 10.0, 10.0),
        ("calc-size(any, 31% + 12px)", 12.0, 43.0),
        ("calc-size(auto, size * 1.5)", 15.0, 15.0),
    ];
    for (i, (value, auto_px, definite_px)) in rows.iter().enumerate() {
        assert_eq!(target_height(value, "auto"), *auto_px, "row {i} ({value}): auto 容器");
        assert_eq!(
            target_height(value, "100px"),
            *definite_px,
            "row {i} ({value}): definite 容器"
        );
    }
}
