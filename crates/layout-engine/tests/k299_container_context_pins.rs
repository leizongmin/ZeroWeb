//! k299（css-values-5 §8 calc-size）页语境钉测：container(inline-block) 包裹
//! target 的完整期望表——复刻 WPT css/css-values/calc-size/
//! calc-size-width-box-sizing.html 全部 14 行的两个 getBoundingClientRect
//! 断言（target border_box / container border_box）。body 语境三案另见
//! k299_calcsize_width_boxsizing_pins.rs；本文件钉容器贡献链（槽形分信 +
//! 收缩贡献 + min-content 子递归）。
//!
//! 注意：WPT 页还有 target gCS width 断言，其 resolved value 在
//! box-sizing:border-box 时按 border-box 口径返回（auto 行 "19px"＝border
//! box 非 content 7）——属 css-sizing gCS resolved-value 语义，不在本钉测
//! 域（引擎 rect 无 gCS 串行化）。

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

fn compute(html: &str) -> (Document, LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(780.0_f64, 493.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(780.0, 493.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

/// 页语境：container(#container inline-block) > target(#target) > child(width:7px)。
/// 每行＝(target 追加样式, target border_box, container border_box)，与 WPT 页
/// tests[] 数组逐行对应。
#[test]
fn k299_container_context_full_table() {
    const CONTAINER: &str = "display:inline-block;font-size:20px;";
    const BASE: &str = "display:inline-block;height:123px;border-style:solid;\
border-width:20px 1px 20px 3px;padding:20px 3px 20px 5px;margin:20px 2px 20px 1px;";
    let rows: &[(&str, f64, f64)] = &[
        ("width:auto;", 19.0, 22.0),
        ("width:auto;box-sizing:border-box;", 19.0, 22.0),
        ("width:calc-size(auto, size);", 19.0, 22.0),
        ("width:calc-size(auto, size * 2);", 26.0, 29.0),
        ("width:calc-size(auto, size * 2);box-sizing:content-box;", 26.0, 29.0),
        ("width:calc-size(auto, size * 2);box-sizing:border-box;", 38.0, 41.0),
        ("width:calc-size(min-content, size * 2);", 26.0, 29.0),
        (
            "width:calc-size(fit-content, size * 2);box-sizing:border-box;",
            38.0,
            41.0,
        ),
        ("min-width:calc-size(min-content, size * 2);", 26.0, 29.0),
        (
            "min-width:calc-size(max-content, size * 2);box-sizing:border-box;",
            38.0,
            41.0,
        ),
        ("width:200px;max-width:calc-size(max-content, size * 2);", 26.0, 29.0),
        (
            "width:200px;max-width:calc-size(min-content, size * 2);box-sizing:border-box;",
            38.0,
            41.0,
        ),
        ("width:calc-size(11px, size * 2);", 34.0, 37.0),
        ("width:calc-size(11px, size * 2);box-sizing:border-box;", 22.0, 25.0),
    ];
    for (i, (extra, rect_px, container_px)) in rows.iter().enumerate() {
        let html = format!(
            r#"<html><body style="margin:0"><div id="container" style="{CONTAINER}"><div id="target" style="{BASE}{extra}"><div id="child" style="height:20px;width:7px"></div></div></div></body></html>"#
        );
        let (doc, r) = compute(&html);
        let t = find_by_id(&r.root, "target", &doc).unwrap_or_else(|| panic!("row {i}: target 缺"));
        let c = find_by_id(&r.root, "container", &doc).unwrap_or_else(|| panic!("row {i}: container 缺"));
        assert_eq!(f64::from(t.width), *rect_px, "row {i} ({extra}): target border_box");
        assert_eq!(
            f64::from(c.width),
            *container_px,
            "row {i} ({extra}): container border_box"
        );
    }
}
