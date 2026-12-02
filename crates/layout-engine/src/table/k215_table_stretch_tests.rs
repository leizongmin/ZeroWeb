//! 刀 k215（css-sizing-4 §stretch-fit-sizing + CSS2 §17.5.3 跨行 cell）：
//! - `height:stretch` 的 table 按 **definite** CB content 高解析——旧路径 Stretch
//!   落 `resolve_table_used_length` 非定长回退臂（`resolve_length(Stretch)`=0）＝
//!   target 塌 0、行不展开（stretch-table-001 case2：30px div 内表应 30 got 10）。
//!   auto CB（body 直下，case1）不解析、保持内容高 10（spec：stretch 只对
//!   definite CB 尺寸生效，否则回落 fit-content）。
//! - rowspan>1 的 cell used 高 = Σ 跨越行终高 + 行间 spacing——单行装配臂只赋
//!   起始行行高（case6：rowspan=2 td.stretch 应 20 got 10）。
//! kill-switch `ZW_TABLE_K215=0` 的回退等价由电池 A/B 归因（LazyLock 进程级
//! 快照，进程内并行测试不可 set_var 翻转——table.rs R3858 判例）。

use crate::types::LayoutBox;
use std::sync::Arc;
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

/// case2：definite 30px div 内 `height:stretch` 表应撑满 CB content 高 30
///（两行内容各 10px spacer < 30，行按 target 分配展开）。
/// DOCTYPE 必带：quirks 模式 `<table>` height 规约 min-height、height=Auto
///（CSS 2.1 §17.5.2，style-system quirks 表高臂），stretch 声明不会到布局层。
#[test]
fn k215_stretch_table_in_definite_div_reaches_cb_height() {
    let css = "table { border-spacing: 0; margin: 0; } \
               td { border: 0; padding: 0; } \
               .stretch { height: stretch; } \
               .spacer { height: 10px; width: 20px; }";
    let html = format!(
        r#"<!DOCTYPE html><html><head><style>{css}</style></head><body>
<div style="height: 30px" id="cb">
  <table class="stretch" id="t">
    <tbody><tr>
      <td><div class="spacer"></div></td>
      <td><div class="spacer"></div></td>
    </tr></tbody>
  </table>
</div>
</body></html>"#
    );
    let doc = zero_dom::parse_html(&html);
    let result = layout(&html, css);
    let root = Arc::try_unwrap(result.root).unwrap_or_else(|arc| (*arc).clone());
    let t = find_id(&root, &doc, "t").expect("表盒应存在");
    assert!(
        (t.height - 30.0).abs() < 0.5,
        "stretch 表应按 definite CB content 高解析为 30（旧态 0 化塌回内容高 10），实得 {}",
        t.height
    );
}

/// case1：auto CB（body 直下）的 `height:stretch` 表不解析——保持内容高 10。
/// definiteness 门防把 body 后验内容高（可能含 margin 残留）当伪 CB 定值。
#[test]
fn k215_stretch_table_in_auto_parent_stays_content_height() {
    let css = "table { border-spacing: 0; margin: 0; } \
               td { border: 0; padding: 0; } \
               .stretch { height: stretch; } \
               .spacer { height: 10px; width: 20px; }";
    let html = format!(
        r#"<!DOCTYPE html><html><head><style>{css}</style></head><body>
<table class="stretch" id="t">
  <tbody><tr>
    <td><div class="spacer"></div></td>
    <td><div class="spacer"></div></td>
  </tr></tbody>
</table>
</body></html>"#
    );
    let doc = zero_dom::parse_html(&html);
    let result = layout(&html, css);
    let root = Arc::try_unwrap(result.root).unwrap_or_else(|arc| (*arc).clone());
    let t = find_id(&root, &doc, "t").expect("表盒应存在");
    assert!(
        (t.height - 10.0).abs() < 0.5,
        "auto CB 下 stretch 表应保持内容高 10（spec：indefinite CB 回落 fit-content），实得 {}",
        t.height
    );
}

/// case6：rowspan=2 的 cell used 高 = Σ 跨越行终高（10+10）——旧态滞留起始行
/// 行高 10。td 自带 `height:stretch`（镜像 WPT 原案），span 装配 grow-only。
#[test]
fn k215_rowspan_cell_height_spans_final_row_heights() {
    let css = "table { border-spacing: 0; margin: 0; } \
               td { border: 0; padding: 0; } \
               .stretch { height: stretch; } \
               .spacer { height: 10px; width: 20px; }";
    let html = format!(
        r#"<!DOCTYPE html><html><head><style>{css}</style></head><body>
<table id="t">
  <tbody>
    <tr id="row1">
      <td id="td1"><div class="spacer"></div></td>
      <td class="stretch" rowspan="2" id="span-cell"><div class="spacer"></div></td>
    </tr>
    <tr id="row2"><td id="td2"><div class="spacer"></div></td></tr>
  </tbody>
</table>
</body></html>"#
    );
    let doc = zero_dom::parse_html(&html);
    let result = layout(&html, css);
    let root = Arc::try_unwrap(result.root).unwrap_or_else(|arc| (*arc).clone());
    let cell = find_id(&root, &doc, "span-cell").expect("跨行 cell 应存在");
    assert!(
        (cell.height - 20.0).abs() < 0.5,
        "rowspan=2 cell 高应 = Σ 跨越行终高 10+10=20（旧态滞留起始行高 10），实得 {}",
        cell.height
    );
}
