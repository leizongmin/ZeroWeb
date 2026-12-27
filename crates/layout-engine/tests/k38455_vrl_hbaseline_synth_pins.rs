//! k38455（css-writing-modes-3 §2 转置帧合成基线组）：竖排 row 族容器合成
//! 基线组钉测——`multiline-align-self` vertical row 变体（.flexbox
//! 17-20/25-28 v-rl，33-36/41-44 v-lr 现绿承续）的行为锚：
//! - P1 v-rl row wrap（ltr+rtl）：镜像帧贴逻辑 cross start（物理右）——基线
//!   组 x=45/45、线 2 15/15（taffy 合成臂 offset ≡ 右系深度 synth_max，经
//!   engine R6922 RL 行序镜像落地；旧 G15 vlr 向堆叠左冲式 got 0/30）。
//! - P2 v-rl row wrap-reverse：镜像桥贴物理左式——组 x=0/0、线 2 30/30
//!   （offset = free + mr + 2·ml − max_first_baseline）。
//! - P3 v-lr 直帧对照：wrap 5/5 + 35/35（G15 vlr 臂现绿承续，本刀零扰动）；
//!   wrap-reverse 50/50 + 20/20（htb 贴右式直帧承续）。
//!
//! 容器 60×70（两线各 30×70，7+7 item；线内主轴 7×10=70 恰满）。
//! kill-switch 负证见同目录 `k38455_vrl_hbaseline_synth_kill_switch.rs`。

use zero_layout_engine::{LayoutEngine, LayoutResult};

const CSS: &str = r#"
.fb { position: relative; display: flex; width: 60px; height: 70px; align-content: flex-start; background: grey; }
.vrl { writing-mode: vertical-rl; }
.vlr { writing-mode: vertical-lr; }
.rtl { direction: rtl; }
.rowwrap { flex-flow: row wrap; }
.rowrevwrap { flex-flow: row wrap-reverse; }
.it { flex: 1 10px; width: 10px; }
.fstart { align-self: flex-start; }
.fcenter { align-self: center; }
.fend { align-self: flex-end; }
.base { align-self: baseline; }
.mbs5 { margin-block-start: 5px; }
.st { align-self: stretch; width: auto; }
.w30 { width: 30px; align-self: flex-start; }
"#;

fn flex_row(html: &str, extra_class: &str) -> (LayoutResult, zero_dom::Document) {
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

/// 语料同形 14 item 两线（7+7；i4/i5、i11/i12 基线组，i5/i12 带
/// margin-block-start 5px；i6/i13 stretch、i7/i14 w30 撑线交叉 30）。
const ITEMS: &str = r#"<div class="it fstart" id="i1"></div>
<div class="it fcenter" id="i2"></div>
<div class="it fend" id="i3"></div>
<div class="it base" id="i4"></div>
<div class="it base mbs5" id="i5"></div>
<div class="it st" id="i6"></div>
<div class="it w30" id="i7"></div>
<div class="it fstart" id="i8"></div>
<div class="it fcenter" id="i9"></div>
<div class="it fend" id="i10"></div>
<div class="it base" id="i11"></div>
<div class="it base mbs5" id="i12"></div>
<div class="it st" id="i13"></div>
<div class="it w30" id="i14"></div>"#;

/// P1：v-rl row wrap（multiline-align-self 17/19 同形）——镜像帧组锚贴逻辑
/// cross start（v-rl 块流起点物理右）：基线组 x=45/45、线 2 15/15；direction
/// rtl 不改竖排 cross 侧（20 期望同形实证）。非基线项位形不变。
#[test]
fn p1_vrl_row_wrap_baseline_group_anchors_at_block_start() {
    for extra in ["vrl rowwrap", "vrl rtl rowwrap"] {
        let (r, doc) = flex_row(ITEMS, extra);
        // 线 1（镜像帧 taffy [0,30) → 物理 [30,60)）：flex-start 50、center 40、
        // flex-end 30。
        assert_x(&r, &doc, "i1", 50.0);
        assert_x(&r, &doc, "i2", 40.0);
        assert_x(&r, &doc, "i3", 30.0);
        // 基线组（本刀面）：taffy offset ≡ 右系深度 synth_max=5（i5 mbs5 物理
        // 右 5）→ border 5 → 镜像 60−5−10=45；组员 border 左缘对齐。
        assert_x(&r, &doc, "i4", 45.0);
        assert_x(&r, &doc, "i5", 45.0);
        // 线 2（taffy [30,60) → 物理 [0,30)）：基线组 offset 5 → 镜像 15。
        assert_x(&r, &doc, "i11", 15.0);
        assert_x(&r, &doc, "i12", 15.0);
    }
}

/// P2：v-rl row wrap-reverse（18/20 同形）——镜像桥贴物理左式：组 x=0/0、
/// 线 2 30/30。
#[test]
fn p2_vrl_row_wraprev_baseline_group_anchors_at_physical_left() {
    for extra in ["vrl rowrevwrap", "vrl rtl rowrevwrap"] {
        let (r, doc) = flex_row(ITEMS, extra);
        // 线 1（wrap-reverse 翻转，物理 [0,30)）：flex-start 0、center 10、
        // flex-end 20。
        assert_x(&r, &doc, "i1", 0.0);
        assert_x(&r, &doc, "i3", 20.0);
        // 基线组：物理左锚（翻转后逻辑起点 = 物理左），mbs5 落物理右不入左系
        // 深度 → x=0/0（旧 taffy 贴左式经镜像 got 20）。
        assert_x(&r, &doc, "i4", 0.0);
        assert_x(&r, &doc, "i5", 0.0);
        // 线 2（物理 [30,60)）：基线组 30/30。
        assert_x(&r, &doc, "i11", 30.0);
        assert_x(&r, &doc, "i12", 30.0);
    }
}

/// P3：v-lr 直帧对照（33/34 同形，本刀零扰动承续）——wrap 基线组 5/5 +
/// 35/35（G15 vlr 臂贴左冲式）；wrap-reverse 50/50 + 20/20（htb 贴右式）。
#[test]
fn p3_vlr_direct_frame_unaffected() {
    let (r, doc) = flex_row(ITEMS, "vlr rowwrap");
    assert_x(&r, &doc, "i4", 5.0);
    assert_x(&r, &doc, "i5", 5.0);
    assert_x(&r, &doc, "i11", 35.0);
    assert_x(&r, &doc, "i12", 35.0);

    let (r2, doc2) = flex_row(ITEMS, "vlr rowrevwrap");
    assert_x(&r2, &doc2, "i4", 50.0);
    assert_x(&r2, &doc2, "i5", 50.0);
    assert_x(&r2, &doc2, "i11", 20.0);
    assert_x(&r2, &doc2, "i12", 20.0);
}
