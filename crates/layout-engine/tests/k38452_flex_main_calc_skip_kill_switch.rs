//! k38452 kill-switch 负证②：`ZW_FLEX_MAIN_CALC_SKIP=0`——R5117 flex 主轴
//! restamp 恢复 → calc(140px+100%) 被按包含块宽 300 解析盖章 440（140+300，
//! 压过标签/地板面；主钉测 P2 翻转）。独立 bin 设置 env（Rust 2024
//! `unsafe { std::env::set_var }`，LazyLock 首读前生效，测试并行进程隔离）。

use zero_layout_engine::{LayoutEngine, LayoutResult};

fn layout_doc(html: &str) -> (LayoutResult, zero_dom::Document) {
    let css = r#"
.flexbox { display: flex; width: 300px; height: 300px; border: 1px solid black; }
.spacer { flex: 0 0 200px; }
input { font-family: Ahem; font-size: 20px; line-height: 20px; appearance: none; border: 0; padding: 0; margin: 0; }
.t3 { width: calc(140px + 100%); }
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

/// `ZW_FLEX_MAIN_CALC_SKIP=0`：主轴 restamp 恢复 → calc(140px+100%) 盖章 440。
#[test]
fn kill_flex_main_calc_skip_off_restamp() {
    // SAFETY: 测试进程独占，先于任何布局调用（LazyLock 首读前）设置。
    unsafe { std::env::set_var("ZW_FLEX_MAIN_CALC_SKIP", "0") };
    let (r, doc) =
        layout_doc(r#"<div class="flexbox"><div class="spacer"></div><input type="text" class="t3" id="a"></div>"#);
    let b = find_box(&r, &doc, "a");
    assert!(
        (b.width - 440.0).abs() <= 0.5,
        "#a 应宽 440（140+300 restamp），got {}",
        b.width
    );
}
