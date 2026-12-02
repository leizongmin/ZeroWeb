//! 刀 k228：替换叶循环 % 宽固有贡献真值钉（css-sizing-3 §5.1 循环百分比）。
//! driving: kw-abspos 残 16F 宽轴 8——CSS width 持 % 的替换叶 max-content 贡献
//! 旧读 taffy 首趟 laid 值（max-content 语境 0、fit-content 语境 stretch 反灌），
//! R5560 改读 HTML attr 固有宽；min-content 贡献 0 与 auto 旧径为绿守卫。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use std::sync::Arc;
use zero_dom::NodeKind;
use zero_style_system::StyleSystem;

fn find_id<'a>(doc: &zero_dom::Document, root: &'a LayoutBox, id: &str) -> Option<&'a LayoutBox> {
    let mut stack: Vec<&LayoutBox> = vec![root];
    while let Some(b) = stack.pop() {
        let hit = b
            .node_id
            .and_then(|nid| doc.get(nid))
            .map(|n| {
                matches!(
                    &n.kind,
                    NodeKind::Element(e) if e.get_attribute("id").as_deref() == Some(id)
                )
            })
            .unwrap_or(false);
        if hit {
            return Some(b);
        }
        stack.extend(&b.children);
    }
    None
}

fn layout(body: &str) -> (zero_dom::Document, LayoutBox) {
    let html = format!("<!DOCTYPE html>\n<body>{body}</body>");
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    (doc, Arc::try_unwrap(result.root).unwrap_or_else(|arc| (*arc).clone()))
}

fn abspos_canvas(canvas_style: &str, box_kw: &str) -> String {
    format!(
        r#"<div style="position:relative;width:100px;height:100px"><div id="t" style="position:absolute;inset:0;margin:5px;border:3px solid;padding:2px;width:{box_kw}"><canvas id="c" width="20" height="10" style="display:block;{canvas_style}"></canvas></div></div>"#
    )
}

/// max-content 语境（kw-abspos .test 19 形）：容器 width:max-content，canvas
/// width:100% 循环——R5560 前 laid 首趟 0 → 贡献 0 盒 10；修后 attr 固有 20
/// → border-box 30。
#[test]
fn r5560_max_content_cyclic_pct_canvas() {
    let (doc, root) = layout(&abspos_canvas("width:100%", "max-content"));
    let t = find_id(&doc, &root, "t").expect("test box");
    assert!(
        (t.width - 30.0).abs() < 0.5,
        "max-content with cyclic % canvas contributes attr intrinsic 20, got {}",
        t.width
    );
}

/// fit-content 语境（kw-abspos .test 18 形）：fit = min(maxc 30, max(minc 10,
/// stretch 90)) = 30；R5560 前 maxc 项被 stretch 反灌 → fit 退化 90。
#[test]
fn r5560_fit_content_cyclic_pct_canvas() {
    let (doc, root) = layout(&abspos_canvas("width:100%", "fit-content"));
    let t = find_id(&doc, &root, "t").expect("test box");
    assert!(
        (t.width - 30.0).abs() < 0.5,
        "fit-content clamps to max-content 30 via attr intrinsic, got {}",
        t.width
    );
}

/// 绿守卫（R5318 旧径）：width:auto 替换叶不走 R5560 门——attr 传递已入 laid，
/// 贡献 30 不变。
#[test]
fn r5560_auto_width_canvas_guard() {
    let (doc, root) = layout(&abspos_canvas("", "max-content"));
    let t = find_id(&doc, &root, "t").expect("test box");
    assert!(
        (t.width - 30.0).abs() < 0.5,
        "auto-width canvas keeps R5318 laid path, got {}",
        t.width
    );
}

/// 绿守卫（min-content 通道）：循环 % 替换叶 min-content 贡献 0（css-sizing-3
/// §5.1）→ 盒 = frame 10；不在 max-content 测量函数，R5560 不触。
#[test]
fn r5560_min_content_contribution_zero_guard() {
    let (doc, root) = layout(&abspos_canvas("width:100%", "min-content"));
    let t = find_id(&doc, &root, "t").expect("test box");
    assert!(
        (t.width - 10.0).abs() < 0.5,
        "min-content with cyclic % canvas contributes 0, got {}",
        t.width
    );
}
