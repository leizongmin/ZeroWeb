//! k38456（css-writing-modes-3 §2 垂直行内基向 × css-flexbox-1 §8.5 组锚贴缘）：
//! rtl column 族钉测——taffy Row 帧（R6922 CSS column 竖排翻译）行内基向自底
//! 向上（rtl ⊕ sideways-lr）时，k38446 输出侧行内轴镜像把内部 cross 两端物理
//! 对调，基线组锚贴缘选择随 effective wrap-reverse 翻转（multiline-align-self
//! rtl column 族 8 案 wrap expected 30 got 45 / wrap-reverse expected 15 got 0
//! 实证；v-rl 21-24/29-32 ＋ v-lr 37-40/45-48，语料同形 14 item 两线）：
//! - P1 rtl column 族 wrap（column/column-reverse × vrl/vlr）：组锚贴交叉终缘
//!   ——基线组 y=30/30（线 1）、0/0（线 2）；flex-start 50、flex-end 30 位形
//!   不变，线 2 20/0。
//! - P2 rtl column 族 wrap-reverse：组锚退回贴交叉起点——基线组 y=15/15
//!   （线 1）、45/45（线 2）；flex-start 0、flex-end 20，线 2 30/50。
//! - P3 v-rl 主轴序镜像 x 锚（column 主序右→左 x 降序、column-reverse 升序；
//!   mis5 在竖排 rtl 落行内轴 y 不触 x）：i4.x=30、i5.x 按主序 20/40。
//! - P4 ltr column wrap 对照（21 同形）：组锚贴交叉起点承续——基线组 y=5/5
//!   ＋35/35（本刀零扰动；i5 mis5 入基线深度 → 组 y=5 非 0）。
//!
//! 容器 70×60（width 70 = 主轴 7×10 恰满；两线各 30，w30 撑线交叉 30）。
//! kill-switch 负证见同目录 `k38456_rtl_column_baseline_anchor_kill_switch.rs`。

use zero_layout_engine::{LayoutEngine, LayoutResult};

const CSS: &str = r#"
.fb { position: relative; display: flex; max-width: 600px; align-content: flex-start; background: grey; }
.vrl { writing-mode: vertical-rl; }
.vlr { writing-mode: vertical-lr; }
.rtl { direction: rtl; }
.colwrap { flex-flow: column wrap; }
.colrevwrap { flex-flow: column-reverse wrap; }
.colwraprev { flex-flow: column wrap-reverse; }
.colrevwraprev { flex-flow: column-reverse wrap-reverse; }
.w70 { width: 70px; }
.it { flex: 1 10px; height: 10px; }
.fs { align-self: flex-start; }
.fc { align-self: center; }
.fe { align-self: flex-end; }
.base { align-self: baseline; }
.mis5 { margin-inline-start: 5px; }
.st { align-self: stretch; height: auto; }
.w30 { height: 30px; align-self: flex-start; }
"#;

/// 语料同形 14 item 两线（7+7；i4/i5、i11/i12 基线组，i5/i12 带
/// margin-inline-start 5px；i6/i13 stretch、i7/i14 h30 撑线交叉 30）。
const ITEMS: &str = r#"<div class="it fs" id="i1"></div>
<div class="it fc" id="i2"></div>
<div class="it fe" id="i3"></div>
<div class="it base" id="i4"></div>
<div class="it base mis5" id="i5"></div>
<div class="it st" id="i6"></div>
<div class="it w30" id="i7"></div>
<div class="it fs" id="i8"></div>
<div class="it fc" id="i9"></div>
<div class="it fe" id="i10"></div>
<div class="it base" id="i11"></div>
<div class="it base mis5" id="i12"></div>
<div class="it st" id="i13"></div>
<div class="it w30" id="i14"></div>"#;

fn flex_column(extra_class: &str) -> (LayoutResult, zero_dom::Document) {
    let full = format!(
        r#"<html><head><style>{}</style></head><body style="margin:0"><div class="fb w70 {}" id="fb">{}</div></body></html>"#,
        CSS, extra_class, ITEMS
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

fn assert_x(r: &LayoutResult, doc: &zero_dom::Document, id: &str, x: f32) {
    let b = find_box(r, doc, id);
    assert!((b.x - x).abs() <= 0.5, "#{id} 应 x={x}，got {}", b.x);
}

/// P1：rtl column 族 wrap（multiline-align-self 23/31/39/47 同形）——行内基向
/// 自底向上（rtl ⊕ sideways-lr）时 effective wrap-reverse ≡ 真，组锚贴交叉
/// 终缘（k38456 翻转面）：基线组 y=30/30 ＋ 0/0；非基线项位形不变。
#[test]
fn p1_rtl_column_wrap_baseline_group_anchors_at_cross_end() {
    for extra in [
        "vrl rtl colwrap",
        "vlr rtl colwrap",
        "vrl rtl colrevwrap",
        "vlr rtl colrevwrap",
    ] {
        let (r, doc) = flex_column(extra);
        // 线 1（物理 y [0,30)）：flex-start 50、center 40、flex-end 30。
        assert_y(&r, &doc, "i1", 50.0);
        assert_y(&r, &doc, "i2", 40.0);
        assert_y(&r, &doc, "i3", 30.0);
        // 基线组（本刀面）：组锚贴行交叉终缘 → 组 y=30。
        assert_y(&r, &doc, "i4", 30.0);
        assert_y(&r, &doc, "i5", 30.0);
        // 线 2（物理 y [30,60)）：flex-start 20、flex-end 0；基线组 y=0。
        assert_y(&r, &doc, "i8", 20.0);
        assert_y(&r, &doc, "i10", 0.0);
        assert_y(&r, &doc, "i11", 0.0);
        assert_y(&r, &doc, "i12", 0.0);
    }
}

/// P2：rtl column 族 wrap-reverse（24/32/40/48 同形）——effective wrap-reverse
/// ≡ 假，组锚退回贴交叉起点（翻转面第二臂）：基线组 y=15/15 ＋ 45/45。
#[test]
fn p2_rtl_column_wraprev_baseline_group_anchors_at_cross_start() {
    for extra in [
        "vrl rtl colwraprev",
        "vlr rtl colwraprev",
        "vrl rtl colrevwraprev",
        "vlr rtl colrevwraprev",
    ] {
        let (r, doc) = flex_column(extra);
        // 线 1（wrap-reverse 翻转，物理 y [0,30)）：flex-start 0、flex-end 20。
        assert_y(&r, &doc, "i1", 0.0);
        assert_y(&r, &doc, "i3", 20.0);
        // 基线组：组锚贴交叉起点 → 组 y=15。
        assert_y(&r, &doc, "i4", 15.0);
        assert_y(&r, &doc, "i5", 15.0);
        // 线 2（物理 y [30,60)）：flex-start 30、flex-end 50；基线组 y=45。
        assert_y(&r, &doc, "i8", 30.0);
        assert_y(&r, &doc, "i10", 50.0);
        assert_y(&r, &doc, "i11", 45.0);
        assert_y(&r, &doc, "i12", 45.0);
    }
}

/// P3：v-rl 主轴序镜像 x 锚（k38446 输出侧行序镜像配对面）——column wrap 主
/// 序右→左 x 降序（i4 30/i5 20）、column-reverse 升序（i4 30/i5 40）；mis5 在
/// 竖排 rtl 落行内轴（y）不触 x。vlr 直系同 face 由 census 全量承判。
#[test]
fn p3_vrl_column_main_axis_order_x_anchors() {
    let (r, doc) = flex_column("vrl rtl colwrap");
    assert_x(&r, &doc, "i4", 30.0);
    assert_x(&r, &doc, "i5", 20.0);
    let (r2, doc2) = flex_column("vrl rtl colrevwrap");
    assert_x(&r2, &doc2, "i4", 30.0);
    assert_x(&r2, &doc2, "i5", 40.0);
}

/// P4：ltr column wrap 对照（21 同形，本刀零扰动承续）——行内基向自顶向下
/// （gate 不入翻转臂），组锚贴交叉起点：基线组 y=5/5 ＋ 35/35（i5 mis5 落
/// margin-top 入基线深度 → 组 y=5 非 0）；线 2 flex-start 30、flex-end 50。
#[test]
fn p4_ltr_column_wrap_control_unaffected() {
    let (r, doc) = flex_column("vrl colwrap");
    assert_y(&r, &doc, "i1", 0.0);
    assert_y(&r, &doc, "i3", 20.0);
    assert_y(&r, &doc, "i4", 5.0);
    assert_y(&r, &doc, "i5", 5.0);
    assert_y(&r, &doc, "i8", 30.0);
    assert_y(&r, &doc, "i10", 50.0);
    assert_y(&r, &doc, "i11", 35.0);
    assert_y(&r, &doc, "i12", 35.0);
}
