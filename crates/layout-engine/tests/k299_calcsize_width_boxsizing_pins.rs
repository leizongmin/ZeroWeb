//! k299（css-values-5 §8 calc-size ＋ css-sizing-3 §5.1 box-sizing）钉测：
//! `width: calc-size(...)`/`max-width: calc-size(...)` 的 auto/intrinsic basis
//! 口径跟 box-sizing（content-box→content 尺寸、border-box→border box），
//! 且终值不被 inline_finalization 声明宽恢复臂打回。
//! 判例页：css-values/calc-size/calc-size-width-box-sizing.html（15 案）。

use zero_dom::{Document, NodeKind};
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

fn local_name(b: &LayoutBox, doc: &Document) -> String {
    b.node_id
        .and_then(|nid| doc.get(nid))
        .and_then(|n| match &n.kind {
            NodeKind::Element(e) => Some(e.local_name().to_string()),
            _ => None,
        })
        .unwrap_or_default()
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

/// target frame（border 左右 1+3＋padding 左右 3+5）＝12；margin 左右 1+2。
/// auto basis 口径：content-box→子 content 7；border-box→19（frame 12 含入）。
const BASE_STYLE: &str = "display:inline-block;height:123px;border-style:solid;\
border-width:20px 1px 20px 3px;padding:20px 3px 20px 5px;margin:20px 2px 20px 1px;";

/// case 5 形（content-box＋`calc-size(auto, size * 2)`）：basis = content 7 →
/// used content 14、border box 26。
#[test]
fn k299_case5_content_box_auto_basis_doubles_content() {
    let (doc, r) = compute(&format!(
        r#"<html><body style="margin:0"><div id="t" style="{BASE_STYLE}width:calc-size(auto, size * 2)"><div style="height:20px;width:7px"></div></div></body></html>"#
    ));
    assert_eq!(local_name(&r.root, &doc), "html");
    let t = find_by_id(&r.root, "t", &doc).expect("target 盒在");
    assert!(
        (t.width - 26.0).abs() < 0.5,
        "content-box auto basis：border box 应 26（content 14＋frame 12），got {}",
        t.width
    );
    assert!(
        (t.content_width - 14.0).abs() < 0.5,
        "content-box auto basis：content 应 14（basis 7×2），got {}",
        t.content_width
    );
}

/// case 7 形（border-box＋`calc-size(auto, size * 2)`）：basis = border box 19
///（auto basis 含 frame）→ used border box 38。
#[test]
fn k299_case7_border_box_auto_basis_doubles_border_box() {
    let (doc, r) = compute(&format!(
        r#"<html><body style="margin:0"><div id="t" style="{BASE_STYLE}box-sizing:border-box;width:calc-size(auto, size * 2)"><div style="height:20px;width:7px"></div></div></body></html>"#
    ));
    let t = find_by_id(&r.root, "t", &doc).expect("target 盒在");
    assert!(
        (t.width - 38.0).abs() < 0.5,
        "border-box auto basis：border box 应 38（basis 19×2），got {}",
        t.width
    );
    assert!(
        (t.content_width - 26.0).abs() < 0.5,
        "border-box auto basis：content 应 26（38−frame 12），got {}",
        t.content_width
    );
}

/// case 12 形（`width:200px`＋`max-width:calc-size(max-content, size * 2)`）：
/// max-content basis = content 7 → max-width 14 钳 declared 200 →
/// border box 26。声明宽恢复臂不得打回 212。
#[test]
fn k299_case12_max_width_calc_size_clamps_declared() {
    let (doc, r) = compute(&format!(
        r#"<html><body style="margin:0"><div id="t" style="{BASE_STYLE}width:200px;max-width:calc-size(max-content, size * 2)"><div style="height:20px;width:7px"></div></div></body></html>"#
    ));
    let t = find_by_id(&r.root, "t", &doc).expect("target 盒在");
    assert!(
        (t.width - 26.0).abs() < 0.5,
        "max-width 槽钳制：border box 应 26（min(200, 14)＋frame 12），got {}（声明宽恢复臂打回？）",
        t.width
    );
    assert!(
        (t.content_width - 14.0).abs() < 0.5,
        "max-width 槽钳制：content 应 14（max-content basis 7×2），got {}",
        t.content_width
    );
}
