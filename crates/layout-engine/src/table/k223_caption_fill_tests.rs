//! 刀 k223（CSS2 §17.4.1 caption 盒模型）：width:auto 的 caption 盒宽 = 表
//! wrapper content 宽（caption 视同块盒 fill CB）——R5172 的 taffy 期 max-content
//! 收缩是表终宽未知时的近似，apply_table_size_constraints 落定表宽后在 caption
//! 定位循环以终值修正（stretch-table-001 case7：caption 应 40 got 20）。
//! 保留域：frame-only 空 caption 维持 R5277/R5172 壳收缩（border-right-width-
//! applies-to-015 判例）；specified-width 表 caption taffy 已 fill，no-op 门不动。

use crate::types::LayoutBox;
use zero_dom::{Document, NodeKind};

fn layout(html: &str, css: &str) -> crate::LayoutResult {
    let doc = zero_dom::parse_html(html);
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = crate::LayoutEngine::new(800.0, 600.0);
    engine.compute(&doc, &styles)
}

/// 找指定 id 的 LayoutBox（深度优先）。
fn find_id<'a>(b: &'a LayoutBox, doc: &'a Document, id: &str) -> Option<&'a LayoutBox> {
    if let Some(nid) = b.node_id
        && let Some(node) = doc.get(nid)
        && let NodeKind::Element(e) = &node.kind
        && e.get_attribute("id").as_deref() == Some(id)
    {
        return Some(b);
    }
    b.children.iter().find_map(|c| find_id(c, doc, id))
}

/// case7 形：auto 宽表（2 列 × spacer 20 = 表宽 40）内含子盒的 auto caption
/// 应 fill 表宽 40，而非 R5172 收缩到内容 max-content 20。DOCTYPE 必带（同
/// k215 钉：quirks 表高规约背景）。
#[test]
fn k223_caption_auto_width_fills_table_width() {
    let css = "table { border-spacing: 0; margin: 0; } \
               td { border: 0; padding: 0; } \
               .stretch { height: stretch; } \
               .spacer { height: 10px; width: 20px; }";
    let html = format!(
        r#"<!DOCTYPE html><html><head><style>{css}</style></head><body>
<table id="t">
  <caption class="stretch" id="cap"><div class="spacer"></div></caption>
  <tbody><tr>
    <td><div class="spacer"></div></td>
    <td><div class="spacer"></div></td>
  </tr></tbody>
</table>
</body></html>"#
    );
    let result = layout(&html, css);
    let doc = zero_dom::parse_html(&html);
    let cap = find_id(&result.root, &doc, "cap").expect("caption box");
    assert!(
        (cap.width - 40.0).abs() < 0.5,
        "caption width should fill table width 40, got {}",
        cap.width
    );
    assert!(
        (cap.height - 10.0).abs() < 0.5,
        "caption height should stay content 10, got {}",
        cap.height
    );
}

/// 保留域守卫：auto 表 + frame-only 空 caption + grid 宽 > 壳宽——R5172 收缩
/// 例外维持壳宽（6），fill 臂不得触达（若误 fill 会写成表宽 40）。
#[test]
fn k223_caption_frame_only_shell_keeps_shrink() {
    let css = "table { border-spacing: 0; margin: 0; } \
               td { border: 0; padding: 0; } \
               .spacer { height: 10px; width: 20px; } \
               caption { padding: 3px; }";
    let html = format!(
        r#"<!DOCTYPE html><html><head><style>{css}</style></head><body>
<table id="t">
  <caption id="cap"></caption>
  <tbody><tr>
    <td><div class="spacer"></div></td>
    <td><div class="spacer"></div></td>
  </tr></tbody>
</table>
</body></html>"#
    );
    let result = layout(&html, css);
    let doc = zero_dom::parse_html(&html);
    let cap = find_id(&result.root, &doc, "cap").expect("caption box");
    assert!(
        (cap.width - 6.0).abs() < 0.5,
        "frame-only empty caption should keep shell width 6 (R5172/R5277), got {}",
        cap.width
    );
}

/// specified-width 表（100px）：taffy 已把 auto caption fill 到表宽，k223 no-op
/// 门不 churn，终值仍 100。
#[test]
fn k223_caption_specified_table_stays_filled() {
    let css = "table { border-spacing: 0; margin: 0; width: 100px; } \
               td { border: 0; padding: 0; } \
               .spacer { height: 10px; width: 20px; }";
    let html = format!(
        r#"<!DOCTYPE html><html><head><style>{css}</style></head><body>
<table id="t">
  <caption id="cap"><div class="spacer"></div></caption>
  <tbody><tr>
    <td><div class="spacer"></div></td>
    <td><div class="spacer"></div></td>
  </tr></tbody>
</table>
</body></html>"#
    );
    let result = layout(&html, css);
    let doc = zero_dom::parse_html(&html);
    let cap = find_id(&result.root, &doc, "cap").expect("caption box");
    assert!(
        (cap.width - 100.0).abs() < 0.5,
        "caption under specified-width table should stay filled 100, got {}",
        cap.width
    );
}
