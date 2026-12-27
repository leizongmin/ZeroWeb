//! k38453（css-flexbox-1 §2 flex-wrap: wrap-reverse × §8.5 基线组）：行向容器
//! wrap-reverse 基线共享组锚翻转钉测——`multiline-align-self` wrap-reverse row
//! 四变体（.flexbox 2/4/10/12）清零的行为锚：
//! - P1 wrap-reverse：基线组锚贴行交叉**终缘**（组内最大贡献项 margin-box 终缘
//!   与行终缘齐平，组内基线共享不变）——item4/item5 应 y=50（行 1 区间
//!   [30,60)，贴端翻转；旧贴起点臂 got 35）；flex-start/center/flex-end 同线
//!   翻转位（50/40/30）为对照；行 2（区间 [0,30)）镜像位（i8=20、i11=20）。
//! - P2 wrap 对照：非翻转臂行为不变——item4/item5 应 y=5/5（组锚贴行起点，
//!   item5 margin-top 5 计入深度 15、item4 深度 10，offset 5）。
//!
//! 根域：WPT css-flexbox/alignment/multiline-align-self 34F 簇之 A 族
//!（k38452 census 存档）；kill-switch 负证见同目录
//! `k38453_row_wraprev_baseline_kill_switch.rs`。

use zero_layout_engine::{LayoutEngine, LayoutResult};

const CSS: &str = r#"
.fb { position: relative; display: flex; flex-direction: row; width: 70px; align-content: flex-start; background: grey; }
.rev { flex-wrap: wrap-reverse; }
.nowraprev { flex-wrap: wrap; }
.it { flex: 1 10px; height: 10px; }
.fstart { align-self: flex-start; }
.fcenter { align-self: center; }
.fend { align-self: flex-end; }
.base { align-self: baseline; }
.m5 { margin-top: 5px; }
.st { align-self: stretch; height: auto; }
.h30 { height: 30px; align-self: flex-start; }
"#;

fn flex_row(html: &str, wrap_class: &str) -> (LayoutResult, zero_dom::Document) {
    let full = format!(
        r#"<html><head><style>{}</style></head><body style="margin:0"><div class="fb {}" id="fb">{}</div></body></html>"#,
        CSS, wrap_class, html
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

fn assert_h(r: &LayoutResult, doc: &zero_dom::Document, id: &str, h: f32) {
    let b = find_box(r, doc, id);
    assert!((b.height - h).abs() <= 0.5, "#{id} 应 h={h}，got {}", b.height);
}

/// 语料同形 14 item 两线（7+7；i6/i13 stretch、i7/i14 h30 撑行交叉 30，
/// i4/i5、i11/i12 为基线组，i5/i12 带 margin-top 5）。
const ITEMS: &str = r#"<div class="it fstart" id="i1"></div>
<div class="it fcenter" id="i2"></div>
<div class="it fend" id="i3"></div>
<div class="it base" id="i4"></div>
<div class="it base m5" id="i5"></div>
<div class="it st" id="i6"></div>
<div class="it h30" id="i7"></div>
<div class="it fstart" id="i8"></div>
<div class="it fcenter" id="i9"></div>
<div class="it fend" id="i10"></div>
<div class="it base" id="i11"></div>
<div class="it base m5" id="i12"></div>
<div class="it st" id="i13"></div>
<div class="it h30" id="i14"></div>"#;

/// P1：wrap-reverse 基线组锚贴行交叉终缘——行 1 基线项 y=50（翻转臂），
/// 行 2 镜像 y=20；flex-start/center/flex-end 翻转位对照；容器 70×60。
#[test]
fn p1_wrap_reverse_baseline_group_anchors_at_line_end() {
    let (r, doc) = flex_row(ITEMS, "rev");
    // 行 1：区间 [30,60)，轴翻转——flex-start 贴端 50、center 40、flex-end 30。
    assert_y(&r, &doc, "i1", 50.0);
    assert_y(&r, &doc, "i2", 40.0);
    assert_y(&r, &doc, "i3", 30.0);
    // 基线组（本刀面）：贴终缘——i4 深度 10、i5 外交叉 15（margin 5+10），
    // 组最大贡献 0 → i4 offset 20、i5 offset 15（margin-box 终缘齐行终缘 60）。
    assert_y(&r, &doc, "i4", 50.0);
    assert_y(&r, &doc, "i5", 50.0);
    // 撑行项与 stretch 不受本刀扰动。
    assert_y(&r, &doc, "i6", 30.0);
    assert_h(&r, &doc, "i6", 30.0);
    assert_y(&r, &doc, "i7", 30.0);
    // 行 2：区间 [0,30)——镜像位。
    assert_y(&r, &doc, "i8", 20.0);
    assert_y(&r, &doc, "i9", 10.0);
    assert_y(&r, &doc, "i10", 0.0);
    assert_y(&r, &doc, "i11", 20.0);
    assert_y(&r, &doc, "i12", 20.0);
    // 容器：两线 × 30 = 60，宽 70。
    let fb = find_box(&r, &doc, "fb");
    assert!((fb.width - 70.0).abs() <= 0.5, "fb 应宽 70，got {}", fb.width);
    assert!((fb.height - 60.0).abs() <= 0.5, "fb 应高 60，got {}", fb.height);
}

/// P2：wrap（非翻转）对照——基线组锚贴行起点行为不变（i4/i5 y=5/5）。
#[test]
fn p2_wrap_baseline_anchors_unaffected() {
    let (r, doc) = flex_row(ITEMS, "nowraprev");
    assert_y(&r, &doc, "i1", 0.0);
    assert_y(&r, &doc, "i3", 20.0);
    assert_y(&r, &doc, "i4", 5.0);
    assert_y(&r, &doc, "i5", 5.0);
    assert_y(&r, &doc, "i8", 30.0);
    assert_y(&r, &doc, "i11", 35.0);
}
