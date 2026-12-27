//! k38454（css-align-3 §9.2 × css-flexbox-1 §8.5 列域横排项）：htb column 容器
//! 横排项合成基线组钉测——`multiline-align-self` column 六变体（.flexbox
//! 5/7/8/13/15/16）清零的行为锚：
//! - P1 ltr wrap：组锚贴物理左（逻辑起点）——基线项 x=5（组 max 深度 5＝
//!   margin-inline-start 5px 项左系 margin；旧臂 got 0）。
//! - P2 rtl wrap：组锚贴物理右（rtl 逻辑起点，wrap-reverse^rtl 镜像）——
//!   基线项 x=45（margin-inline-start 解析物理右 5px：max_r 5 → offset 15；
//!   依赖 style-system logical margin direction 映射本刀面）。
//! - P3 wrap-reverse 两形：ltr rev 组锚贴物理右（线 1 [30,60)）x=50/50；
//!   rtl rev 组锚贴物理左（线 1 [0,30)，margin 落物理右 → 左系深度全 0）x=0/0。
//!
//! 容器 60×70（两线各 30×70，7+7 item；线内主轴 7×10=70 恰满）。
//! kill-switch 负证见同目录 `k38454_column_hbaseline_synth_kill_switch.rs`。

use zero_layout_engine::{LayoutEngine, LayoutResult};

const CSS: &str = r#"
.fb { position: relative; display: flex; flex-direction: column; width: 60px; height: 70px; align-content: flex-start; background: grey; }
.rtl { direction: rtl; }
.wraprev { flex-wrap: wrap-reverse; }
.plainwrap { flex-wrap: wrap; }
.it { flex: 1 10px; width: 10px; }
.fstart { align-self: flex-start; }
.fcenter { align-self: center; }
.fend { align-self: flex-end; }
.base { align-self: baseline; }
.mis5 { margin-inline-start: 5px; }
.st { align-self: stretch; width: auto; }
.w30 { width: 30px; align-self: flex-start; }
"#;

fn flex_column(html: &str, extra_class: &str) -> (LayoutResult, zero_dom::Document) {
    let full = format!(
        r#"<html><head><style>{}</style></head><body style="margin:0"><div class="fb {}" id="fb">{}</div></body></html>"#,
        CSS, extra_class, html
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

fn assert_w(r: &LayoutResult, doc: &zero_dom::Document, id: &str, w: f32) {
    let b = find_box(r, doc, id);
    assert!((b.width - w).abs() <= 0.5, "#{id} 应 w={w}，got {}", b.width);
}

/// 语料同形 14 item 两线（7+7；i4/i5、i11/i12 基线组，i5/i12 带
/// margin-inline-start 5px；i6/i13 stretch、i7/i14 w30 撑线交叉 30）。
const ITEMS: &str = r#"<div class="it fstart" id="i1"></div>
<div class="it fcenter" id="i2"></div>
<div class="it fend" id="i3"></div>
<div class="it base" id="i4"></div>
<div class="it base mis5" id="i5"></div>
<div class="it st" id="i6"></div>
<div class="it w30" id="i7"></div>
<div class="it fstart" id="i8"></div>
<div class="it fcenter" id="i9"></div>
<div class="it fend" id="i10"></div>
<div class="it base" id="i11"></div>
<div class="it base mis5" id="i12"></div>
<div class="it st" id="i13"></div>
<div class="it w30" id="i14"></div>"#;

/// P1：ltr column wrap——组锚贴物理左（逻辑起点）：基线组 x=5/5
///（item5 左系 margin 5 为组 max 深度；旧臂 got 0）；非基线项位形不变。
#[test]
fn p1_ltr_column_wrap_baseline_group_anchors_at_line_start() {
    let (r, doc) = flex_column(ITEMS, "plainwrap");
    // 线 1（区间 [0,30)）：flex-start 0、center 10、flex-end 20。
    assert_x(&r, &doc, "i1", 0.0);
    assert_x(&r, &doc, "i2", 10.0);
    assert_x(&r, &doc, "i3", 20.0);
    // 基线组（本刀面）：合成深度 = margin 左系——i4 深 0、i5 深 5（mis5），
    // 组 max 5 → i4 offset 5、i5 offset 0（margin-box 0，border 0+5=5）。
    assert_x(&r, &doc, "i4", 5.0);
    assert_x(&r, &doc, "i5", 5.0);
    // 撑线项与 stretch 不受本刀扰动。
    assert_x(&r, &doc, "i6", 0.0);
    assert_w(&r, &doc, "i6", 30.0);
    assert_x(&r, &doc, "i7", 0.0);
    assert_w(&r, &doc, "i7", 30.0);
    // 线 2（区间 [30,60)）：镜像位。
    assert_x(&r, &doc, "i11", 35.0);
    assert_x(&r, &doc, "i12", 35.0);
    // 容器：交叉 60（定值）、主轴 70（定值）。
    let fb = find_box(&r, &doc, "fb");
    assert!((fb.width - 60.0).abs() <= 0.5, "fb 应宽 60，got {}", fb.width);
    assert!((fb.height - 70.0).abs() <= 0.5, "fb 应高 70，got {}", fb.height);
}

/// P2：rtl column wrap——组锚贴物理右（rtl 逻辑起点）：margin-inline-start
/// 解析物理右 5px，右系组 max 5 → 基线组 x=45/45（offset 15）。
#[test]
fn p2_rtl_column_wrap_baseline_group_anchors_at_physical_end() {
    let (r, doc) = flex_column(ITEMS, "rtl plainwrap");
    // 线 1（区间 [30,60)，rtl 线堆叠自右端起）：flex-start 50、center 40、
    // flex-end 30。
    assert_x(&r, &doc, "i1", 50.0);
    assert_x(&r, &doc, "i2", 40.0);
    assert_x(&r, &doc, "i3", 30.0);
    // 基线组（本刀面）：i4 margin.right 0、i5 margin.right 5（mis5 经 rtl
    // 映射），组 max 5 → i4 offset = free 20 + 0 − 5 = 15、i5 offset 15。
    assert_x(&r, &doc, "i4", 45.0);
    assert_x(&r, &doc, "i5", 45.0);
    // 线 2（区间 [0,30)）：镜像位（基线组 offset 15）。
    assert_x(&r, &doc, "i8", 20.0);
    assert_x(&r, &doc, "i11", 15.0);
    assert_x(&r, &doc, "i12", 15.0);
}

/// P3：wrap-reverse 两形——组锚随 wrap-reverse 翻转。ltr rev：线 1 [30,60)
/// 组锚贴物理右（i4/i5 x=50/50）；rtl rev：线 1 [0,30) 组锚贴物理左
///（mis5 落物理右 → 左系深度全 0，i4/i5 x=0/0）。
#[test]
fn p3_wrap_reverse_flips_group_anchor_side() {
    // ltr wrap-reverse：线 1 贴远端 [30,60)，组锚贴物理右（逻辑终缘）。
    let (r, doc) = flex_column(ITEMS, "wraprev");
    assert_x(&r, &doc, "i4", 50.0);
    assert_x(&r, &doc, "i5", 50.0);
    assert_x(&r, &doc, "i1", 50.0);
    // rtl wrap-reverse：物理侧 = 翻转 ^ rtl 镜像 = 贴物理左；线 1 [0,30)。
    let (r2, doc2) = flex_column(ITEMS, "rtl wraprev");
    assert_x(&r2, &doc2, "i4", 0.0);
    assert_x(&r2, &doc2, "i5", 0.0);
    assert_x(&r2, &doc2, "i1", 0.0);
}
