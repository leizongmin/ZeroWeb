//! k38453 kill-switch 负证：`ZW_ROW_WRAPREV_BASELINE_FLIP=0`——行向 wrap-reverse
//! 基线组锚回贴行交叉起点旧臂（css-flexbox-1 §8.5 未翻转形），单线容器基线项
//! y=5（offset = 组最大深度 15 − 深度）。对应主钉测 P1 翻转位。独立 bin 设置
//! env（Rust 2024 `unsafe { std::env::set_var }`，LazyLock 首读前生效；主钉测见
//! `k38453_row_wraprev_baseline_pins.rs`）。

use zero_layout_engine::{LayoutEngine, LayoutResult};

const CSS: &str = r#"
.fb { position: relative; display: flex; flex-direction: row; flex-wrap: wrap-reverse; width: 70px; align-content: flex-start; background: grey; }
.it { flex: 1 10px; height: 10px; }
.fstart { align-self: flex-start; }
.fend { align-self: flex-end; }
.base { align-self: baseline; }
.m5 { margin-top: 5px; }
.st { align-self: stretch; height: auto; }
.h30 { height: 30px; align-self: flex-start; }
"#;

fn flex_row() -> (LayoutResult, zero_dom::Document) {
    let items = r#"<div class="it fstart" id="i1"></div><div class="it base" id="i4"></div><div class="it base m5" id="i5"></div><div class="it st" id="i6"></div><div class="it h30" id="i7"></div>"#;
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

fn assert_y(r: &LayoutResult, doc: &zero_dom::Document, id: &str, y: f32) {
    let b = find_box(r, doc, id);
    assert!((b.y - y).abs() <= 0.5, "#{id} 应 y={y}，got {}", b.y);
}

/// `ZW_ROW_WRAPREV_BASELINE_FLIP=0`：翻转臂关闭 → 基线组锚回贴行交叉起点
/// 旧臂。单线容器（线区间 [0,30)）：i1 flex-start 翻转位 20 恒（非本开关辖）；
/// i4/i5 旧贴起点位＝组最大深度 15 − 深度 10/15 → y=5/5（margin-box）。
#[test]
fn kill_row_wraprev_baseline_flip_off_unflipped_anchor() {
    // SAFETY: 测试进程独占，先于任何布局调用（LazyLock 首读前）设置。
    unsafe { std::env::set_var("ZW_ROW_WRAPREV_BASELINE_FLIP", "0") };
    let (r, doc) = flex_row();
    assert_y(&r, &doc, "i1", 20.0);
    assert_y(&r, &doc, "i4", 5.0);
    assert_y(&r, &doc, "i5", 5.0);
}
