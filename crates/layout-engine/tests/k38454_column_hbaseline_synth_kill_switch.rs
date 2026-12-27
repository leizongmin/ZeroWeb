//! k38454 kill-switch 负证：`ZW_COLUMN_HBASELINE_SYNTH=0`——列域横排项合成基
//! 线组关闭，回旧 start/翻转回退臂（css-flexbox-1 旧 align 臂：baseline 按列
//! flex-start 处理形）。ltr column wrap 单线容器基线项 x=0（旧臂 offset 0）。
//! 对应主钉测 P1 翻转位（x=5）。独立 bin 设置 env（Rust 2024
//! `unsafe { std::env::set_var }`，LazyLock 首读前生效；主钉测见
//! `k38454_column_hbaseline_synth_pins.rs`）。

use zero_layout_engine::{LayoutEngine, LayoutResult};

const CSS: &str = r#"
.fb { position: relative; display: flex; flex-direction: column; flex-wrap: wrap; width: 60px; height: 70px; align-content: flex-start; background: grey; }
.it { flex: 1 10px; width: 10px; }
.fstart { align-self: flex-start; }
.fcenter { align-self: center; }
.fend { align-self: flex-end; }
.base { align-self: baseline; }
.mis5 { margin-inline-start: 5px; }
.st { align-self: stretch; width: auto; }
.w30 { width: 30px; align-self: flex-start; }
"#;

fn flex_column() -> (LayoutResult, zero_dom::Document) {
    let items = r#"<div class="it fstart" id="i1"></div><div class="it fcenter" id="i2"></div><div class="it fend" id="i3"></div><div class="it base" id="i4"></div><div class="it base mis5" id="i5"></div><div class="it st" id="i6"></div><div class="it w30" id="i7"></div>"#;
    let full = format!(
        r#"<html><head><style>{CSS}</style></head><body style="margin:0"><div class="fb">{items}</div></body></html>"#
    );
    let doc = zero_dom::parse_html(&full);
    let sheet = zero_css_parser::Parser::parse_stylesheet(CSS);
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

fn assert_x(r: &LayoutResult, doc: &zero_dom::Document, id: &str, x: f32) {
    let b = find_box(r, doc, id);
    assert!((b.x - x).abs() <= 0.5, "#{id} 应 x={x}，got {}", b.x);
}

/// `ZW_COLUMN_HBASELINE_SYNTH=0`：合成组臂关闭 → 基线项回旧回退臂（列域
/// baseline 按 flex-start 位形：ltr 非 wrap-reverse → offset 0）。i1 flex-start
/// 位 0 恒（非本开关辖）；i4 旧臂 x=0；i5 同 offset 0 但放置层恒加
/// margin.cross_start（ltr → margin.left 5）→ x=5（margin 生效非本开关辖——
/// 开关判据在 i4：旧臂 0 vs 主钉测 P1 翻转位 5）。
#[test]
fn kill_column_hbaseline_synth_off_fallback_arm() {
    // SAFETY: 测试进程独占，先于任何布局调用（LazyLock 首读前）设置。
    unsafe { std::env::set_var("ZW_COLUMN_HBASELINE_SYNTH", "0") };
    let (r, doc) = flex_column();
    assert_x(&r, &doc, "i1", 0.0);
    assert_x(&r, &doc, "i4", 0.0);
    assert_x(&r, &doc, "i5", 5.0);
}
