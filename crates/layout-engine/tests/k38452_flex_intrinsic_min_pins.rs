//! k38452（css-flexbox-1 §4.5 + css-sizing-3 #min-percentage-contribution /
//! #min-content-zero）flex item 自动最小量钉测——`flex-item-compressible-001/002`
//! 全绿（26F→0F）的行为锚：
//! - P1 标签固有内容地板：input button 的 min-content = value 标签文本
//!   （appearance:none 后控件内容即标签；Ahem 20px×7 字 = 140），width:100% 在
//!   可用 100 下仍定 140（compressible-001 容器 3 形）；
//! - P2 calc(140px+100%) 的 %-按零地板：min-content 测量按百分比=0 代入，绝对分量
//!   140 参与地板（converter 向 taffy 只传 Percent 分量，引擎 intrinsic 面补地板）；
//! - P3 calc(100%) 收缩权：flex 主轴 R5117 restamp 豁免（ZW_FLEX_MAIN_CALC_SKIP），
//!   item 收缩到可用空间 100 不被盖章 300；
//! - P4 竖排控件标签转置：vertical-lr 控件标签物理口径互换（物理高=行内 extent
//!   140），column 主轴地板 140（compressible-002 容器 3 形）；
//! - P5 竖排 text calc(140px+100%)：同 P2 地板作用于 height 主轴。
//!
//! 根域：WPT css-flexbox/flex-item-compressible 26F（k38452-comp7 基线）；
//! kill-switch 负证见同目录 `k38452_flex_intrinsic_min_pins_kill_switch.rs`。
//! 注：无 specified width 的 button 走 UA widget 默认宽面（value 长度近似，
//! 本刀机制外），钉测全部带语料同形 specified width。

use zero_layout_engine::{LayoutEngine, LayoutResult};

fn layout_doc(html: &str) -> (LayoutResult, zero_dom::Document) {
    let css = r#"
.flexbox { display: flex; width: 300px; height: 40px; border: 1px solid black; }
.colbox { display: inline-flex; flex-direction: column; width: 40px; height: 300px; border: 1px solid black; }
.spacer { flex: 0 0 200px; }
input { font-family: Ahem; font-size: 20px; line-height: 20px; appearance: none; border: 0; padding: 0; margin: 0; }
.t1 { width: 100%; }
.t3 { width: calc(140px + 100%); }
.h1 { height: 100%; }
.h3 { height: calc(140px + 100%); }
.v { writing-mode: vertical-lr; }
"#;
    let full = format!(
        r#"<html><head><style>{css}</style></head><body style="margin:0">{}</body></html>"#,
        html
    );
    let doc = zero_dom::parse_html(&full);
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result: LayoutResult = engine.compute(&doc, &styles);
    (result, doc)
}

fn find_box<'a>(r: &'a LayoutResult, doc: &zero_dom::Document, id: &str) -> &'a zero_layout_engine::types::LayoutBox {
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
    walk(&r.root, id, doc).unwrap_or_else(|| panic!("#{id} 在树"))
}

fn assert_w(r: &LayoutResult, doc: &zero_dom::Document, id: &str, w: f32) {
    let b = find_box(r, doc, id);
    assert!((b.width - w).abs() <= 0.5, "#{id} 应宽 {w}，got {}", b.width);
}

fn assert_h(r: &LayoutResult, doc: &zero_dom::Document, id: &str, h: f32) {
    let b = find_box(r, doc, id);
    assert!((b.height - h).abs() <= 0.5, "#{id} 应高 {h}，got {}", b.height);
}

/// P1：button 标签 min-content 140 为地板——width:100% 与 spacer 竞争下不缩到
/// 可用 100（compressible-001 容器 3：data-expected-width=140）。
#[test]
fn p1_button_label_floor_beats_shrink() {
    let (r, doc) = layout_doc(
        r#"<div class="flexbox"><div class="spacer"></div><input type="button" value="XXXXXXX" class="t1" id="a"></div>"#,
    );
    assert_w(&r, &doc, "a", 140.0);
}

/// P2：text 空 content，calc(140px+100%) 的绝对分量参与 min-content 地板；
/// 可用 100 < 地板 140 → 溢出定 140（compressible-001 容器 11）。
#[test]
fn p2_calc_percentage_zero_floor_row() {
    let (r, doc) =
        layout_doc(r#"<div class="flexbox"><div class="spacer"></div><input type="text" class="t3" id="a"></div>"#);
    assert_w(&r, &doc, "a", 140.0);
}

/// P3：calc(100%) 无绝对分量 → 地板 0，收缩到可用空间 100（R5117 主轴豁免面，
/// compressible-001 容器 6）。
#[test]
fn p3_calc_hundred_percent_shrink_honored() {
    let (r, doc) =
        layout_doc(r#"<div class="flexbox"><div class="spacer"></div><input type="text" class="t1" id="a"></div>"#);
    assert_w(&r, &doc, "a", 100.0);
}

/// P4：vertical-lr button 标签物理转置——column 主轴（height）地板 = 行内 extent
/// 140（compressible-002 容器 3：data-expected-height=140）。
#[test]
fn p4_vertical_label_transposed_column_floor() {
    let (r, doc) = layout_doc(
        r#"<div class="colbox"><div class="spacer"></div><input type="button" value="XXXXXXX" class="h1 v" id="a"></div>"#,
    );
    assert_h(&r, &doc, "a", 140.0);
}

/// P5：竖排 text calc(140px+100%)——同 P2 地板作用于 height 主轴
///（compressible-002 容器 11）。
#[test]
fn p5_vertical_calc_floor_height_axis() {
    let (r, doc) =
        layout_doc(r#"<div class="colbox"><div class="spacer"></div><input type="text" class="h3 v" id="a"></div>"#);
    assert_h(&r, &doc, "a", 140.0);
}
