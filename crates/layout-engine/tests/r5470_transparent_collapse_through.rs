//! R5470：透明塌穿——全空子容器整盒透明＋透明尾 fold/ext max 判据（CSS 2.1
//! §8.3.1 collapse-through 递归形）。
//!
//! 病理（修复前）：R5469 链走的资格子谓词限叶空盒（[`vm_block_collapse_through_child`]
//! 要求 `children.is_empty()`）——全空子容器（子全为空盒）走层把后续资格子的
//! 整对漏进 extent 尾（r1 c w=7＝e2 整对 resolve、r9 c w=40＝e2.ml），父层把
//! 该容器按实盒 Σ 渲染（o w 加法尾、钉位偏移）。
//!
//! chrome oracle（/tmp/zw-p4443/e5469jiao/ 2026-12-06，chrome 157
//! --headless --virtual-time-budget=3000 --dump-dom data-r 法）十六案定谳：
//! - q1/q7（混合链，父 htb）：c w=30＝链 fold 留 extent 内（R5469 现模型对）
//!   ——回归防翻转；
//! - r1/r2/r5/r9（全空角，父 vlr）：c extent 0、整链 fold 归起缘 margin
//!   （r1 o w=30=max(8,5,30,3,7)、c x=30、空子全钉 content 缘 x=30；r9 fold
//!   集 = own 2 ∪ e1(5,6) ∪ e2(40,1) = 40）；
//! - r6（透明尾 fold 判别）：c(ml:2,mr:100)>[e(5,30)]——o w=100＝max(30,
//!   c.mr 100)（起缘 fold 30 钉 c、尾 fold 100 扩 extent）、非加法 130；
//! - r7/r8（小值/own margin 控制组）：o w=6＝bedge——r8 o 自身 mr:50 留盒外
//!   （margin 不扩 extent，extent=max(bedge, fold(chain)) 不含 own）；
//! - q4（穿透全空角）：o w=30＝max(30, m.mr 8)；
//! - r10（中位实子+透明尾）：o w=206＝max(206, fold([0,6,2]))、c x=206；
//! - r11（混合链尾）：o w=30=bedge 非 32（e 整对与 c 链同 fold、尾 max 非
//!   加法）；
//! - r12（透明中位）：c(m:2)>[e(5,6)] 先于 d(200)——c extent 0、trailing
//!   margin 不入后继链（d x=14=bedge 6 非 8）、o w=206。
//!
//! 修法：走层 all-empty 分支（整链 fold 重写起缘 margin、全子钉位、extent 0）
//! ＋透明实盒分支（bb/bedge 同实盒、trailing 不入后继链、末透明子整对留迄缘）
//! ＋透明尾分支（extent=max(bedge, fold(chain))、own margin 只入写回）＋fork
//! gate 扩 transparent_tail/has_transparent_any。kill-switch 同闸（独立 kill
//! bin）。谱系：R5469（叶空盒链走）、R5468（margin 内留）、R4429-R4434（穿透
//! 臂）、R5467（viv 叶信号）。
use zero_dom::Document;
use zero_layout_engine::LayoutResult;
use zero_style_system::StyleSystem;

/// 按 id 找盒的视口绝对 rect（x/y/w/h）——自根累加偏移（含 frame）。
fn rect_of(doc: &Document, id: &str, r: &LayoutResult) -> (f32, f32, f32, f32) {
    fn walk(
        b: &zero_layout_engine::types::LayoutBox,
        off_x: f32,
        off_y: f32,
        doc: &Document,
        id: &str,
        out: &mut Option<(f32, f32, f32, f32)>,
    ) {
        let ax = off_x + b.x;
        let ay = off_y + b.y;
        if out.is_none()
            && b.node_id
                .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
        {
            *out = Some((ax, ay, b.width, b.height));
        }
        let child_off_x = ax + b.padding_left + b.border_left;
        let child_off_y = ay + b.padding_top + b.border_top;
        for c in &b.children {
            walk(c, child_off_x, child_off_y, doc, id, out);
        }
    }
    let mut out = None;
    walk(&r.root, 0.0, 0.0, doc, id, &mut out);
    out.unwrap_or_else(|| panic!("box {id} 不在树"))
}

fn compute(html: &str) -> (Document, LayoutResult) {
    let doc: Document = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

/// 钉 x/w（chrome data-r 真值；高不钉——R4465② fill 拉伸 junk 800 已知域）。
fn assert_xw(doc: &Document, r: &LayoutResult, id: &str, x: f32, w: f32) {
    let (ax, _ay, aw, _ah) = rect_of(doc, id, r);
    assert!(
        (ax - x).abs() < 0.5 && (aw - w).abs() < 0.5,
        "{id}: x={ax} w={aw}，chrome 真值 x={x} w={w}"
    );
}

/// q1 回归钉（混合链单空子，父 htb）：c w=30＝链 fold 留 extent 内（R5469
/// 现模型）、e x=13＝ml-offset——本刀不得翻转混合链。
#[test]
fn q1_mixed_chain_single_empty() {
    let (doc, r) = compute(
        r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="c" style="writing-mode:vertical-lr;margin:8px"><div id="e" style="margin-left:5px;margin-right:30px"></div></div></body></html>"#,
    );
    assert_xw(&doc, &r, "c", 8.0, 30.0);
    assert_xw(&doc, &r, "e", 13.0, 0.0);
}

/// q7 回归钉（混合链双空子）：c w=30、e1 x=13、e2 x=38＝resolve([30,3])。
#[test]
fn q7_mixed_chain_two_empty() {
    let (doc, r) = compute(
        r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="c" style="writing-mode:vertical-lr;margin:8px"><div id="e1" style="margin-left:5px;margin-right:30px"></div><div id="e2" style="margin-left:3px;margin-right:7px"></div></div></body></html>"#,
    );
    assert_xw(&doc, &r, "c", 8.0, 30.0);
    assert_xw(&doc, &r, "e1", 13.0, 0.0);
    assert_xw(&doc, &r, "e2", 38.0, 0.0);
}

/// q4 钉（穿透全空角）：m extent 0、整链 fold 归 m 起缘 margin——o w=30=
/// max(30, m.mr 8) 非加法 38。
#[test]
fn q4_through_all_empty() {
    let (doc, r) = compute(
        r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:0"><div id="m" style="writing-mode:vertical-lr;margin:8px"><div id="e" style="margin-left:5px;margin-right:30px"></div></div></div></body></html>"#,
    );
    assert_xw(&doc, &r, "o", 0.0, 30.0);
    assert_xw(&doc, &r, "m", 30.0, 0.0);
    assert_xw(&doc, &r, "e", 30.0, 0.0);
}

/// r1 钉（全空角本体）：c extent 0、整链 fold=max(8,5,30,3,7)=30 归 c 起缘
/// margin（修复前 c w=7＝e2 整对漏 extent）——空子全钉 content 缘 x=30。
#[test]
fn r1_all_empty_corner() {
    let (doc, r) = compute(
        r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:0"><div id="c" style="writing-mode:vertical-lr;margin:8px"><div id="e1" style="margin-left:5px;margin-right:30px"></div><div id="e2" style="margin-left:3px;margin-right:7px"></div></div></div></body></html>"#,
    );
    assert_xw(&doc, &r, "o", 0.0, 30.0);
    assert_xw(&doc, &r, "c", 30.0, 0.0);
    assert_xw(&doc, &r, "e1", 30.0, 0.0);
    assert_xw(&doc, &r, "e2", 30.0, 0.0);
}

/// r2 钉（全空角单子）：fold=max(8,16,40)=40——o w=40、c x=40。
#[test]
fn r2_all_empty_single() {
    let (doc, r) = compute(
        r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:0"><div id="c" style="writing-mode:vertical-lr;margin:8px"><div id="e" style="margin-left:16px;margin-right:40px"></div></div></div></body></html>"#,
    );
    assert_xw(&doc, &r, "o", 0.0, 40.0);
    assert_xw(&doc, &r, "c", 40.0, 0.0);
    assert_xw(&doc, &r, "e", 40.0, 0.0);
}

/// r5 钉（全空角三连子）：fold=max(8,5,30,3,7,9,2)=30——三空子全钉 30。
#[test]
fn r5_all_empty_triple() {
    let (doc, r) = compute(
        r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:0"><div id="c" style="writing-mode:vertical-lr;margin:8px"><div id="e1" style="margin-left:5px;margin-right:30px"></div><div id="e2" style="margin-left:3px;margin-right:7px"></div><div id="e3" style="margin-left:9px;margin-right:2px"></div></div></div></body></html>"#,
    );
    assert_xw(&doc, &r, "o", 0.0, 30.0);
    assert_xw(&doc, &r, "c", 30.0, 0.0);
    assert_xw(&doc, &r, "e1", 30.0, 0.0);
    assert_xw(&doc, &r, "e2", 30.0, 0.0);
    assert_xw(&doc, &r, "e3", 30.0, 0.0);
}

/// r6 钉（透明尾 fold 判别）：c(ml:2,mr:100)>[e(5,30)]——起缘 fold 30 钉 c、
/// 尾 fold 100 扩 extent（o w=100 非 130 加法、非 30 截断）。
#[test]
fn r6_transparent_tail_fold() {
    let (doc, r) = compute(
        r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:0"><div id="c" style="writing-mode:vertical-lr;margin-left:2px;margin-right:100px"><div id="e" style="margin-left:5px;margin-right:30px"></div></div></div></body></html>"#,
    );
    assert_xw(&doc, &r, "o", 0.0, 100.0);
    assert_xw(&doc, &r, "c", 30.0, 0.0);
    assert_xw(&doc, &r, "e", 30.0, 0.0);
}

/// r7 钉（小值控制组）：o w=6＝max(bedge 6, fold(6,2))。
#[test]
fn r7_transparent_tail_small() {
    let (doc, r) = compute(
        r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:0"><div id="c" style="writing-mode:vertical-lr;margin:2px"><div id="e" style="margin-left:5px;margin-right:6px"></div></div></div></body></html>"#,
    );
    assert_xw(&doc, &r, "o", 0.0, 6.0);
    assert_xw(&doc, &r, "c", 6.0, 0.0);
    assert_xw(&doc, &r, "e", 6.0, 0.0);
}

/// r8 钉（own margin 控制组）：o 自身 mr:50 留盒外——o w=6＝bedge（50 不扩
/// extent，只入 margin 写回）。
#[test]
fn r8_transparent_tail_own_margin_outside() {
    let (doc, r) = compute(
        r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin-left:0;margin-right:50px"><div id="c" style="writing-mode:vertical-lr;margin:2px"><div id="e" style="margin-left:5px;margin-right:6px"></div></div></div></body></html>"#,
    );
    assert_xw(&doc, &r, "o", 0.0, 6.0);
    assert_xw(&doc, &r, "c", 6.0, 0.0);
    assert_xw(&doc, &r, "e", 6.0, 0.0);
}

/// r9 钉（全空角 fold 集判别）：fold 集 = own 2 ∪ e1(5,6) ∪ e2(40,1) = 40
/// ——o w=40、c x=40＝e2.ml 主导（N 路 max 非 pairwise）。
#[test]
fn r9_all_empty_fold_set() {
    let (doc, r) = compute(
        r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:0"><div id="c" style="writing-mode:vertical-lr;margin-left:2px;margin-right:1px"><div id="e1" style="margin-left:5px;margin-right:6px"></div><div id="e2" style="margin-left:40px;margin-right:1px"></div></div></div></body></html>"#,
    );
    assert_xw(&doc, &r, "o", 0.0, 40.0);
    assert_xw(&doc, &r, "c", 40.0, 0.0);
    assert_xw(&doc, &r, "e1", 40.0, 0.0);
    assert_xw(&doc, &r, "e2", 40.0, 0.0);
}

/// r10 钉（中位实子+透明尾）：d 200 后接透明 c——c x=206=200+6、o w=206=
/// max(bedge 206, fold([0,6,2]))。
#[test]
fn r10_real_then_transparent_tail() {
    let (doc, r) = compute(
        r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:0"><div id="d" style="width:200px;height:100px;background:#eee"></div><div id="c" style="writing-mode:vertical-lr;margin:2px"><div id="e" style="margin-left:5px;margin-right:6px"></div></div></div></body></html>"#,
    );
    assert_xw(&doc, &r, "o", 0.0, 206.0);
    assert_xw(&doc, &r, "d", 0.0, 200.0);
    assert_xw(&doc, &r, "c", 206.0, 0.0);
    assert_xw(&doc, &r, "e", 206.0, 0.0);
}

/// r11 钉（混合链尾）：e(5,30) 叶资格前接透明 c——c x=38=8+30、o w=30=bedge
/// 非 32（尾 max 非加法）。
#[test]
fn r11_mixed_chain_transparent_tail() {
    let (doc, r) = compute(
        r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:8px"><div id="e" style="margin-left:5px;margin-right:30px"></div><div id="c" style="writing-mode:vertical-lr;margin:2px"><div id="e2" style="margin-left:5px;margin-right:6px"></div></div></div></body></html>"#,
    );
    assert_xw(&doc, &r, "o", 8.0, 30.0);
    assert_xw(&doc, &r, "e", 13.0, 0.0);
    assert_xw(&doc, &r, "c", 38.0, 0.0);
    assert_xw(&doc, &r, "e2", 38.0, 0.0);
}

/// r12 钉（透明中位）：透明 c 先于实子 d——trailing margin 不入后继链（d
/// x=14=bedge 6 非 8）、o w=206（修复前 d x=16、o w=208 加法泄漏）。
#[test]
fn r12_transparent_mid_trailing_not_propagated() {
    let (doc, r) = compute(
        r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:8px"><div id="c" style="writing-mode:vertical-lr;margin:2px"><div id="e" style="margin-left:5px;margin-right:6px"></div></div><div id="d" style="width:200px;height:100px;background:#eee"></div></div></body></html>"#,
    );
    assert_xw(&doc, &r, "o", 8.0, 206.0);
    assert_xw(&doc, &r, "c", 14.0, 0.0);
    assert_xw(&doc, &r, "e", 14.0, 0.0);
    assert_xw(&doc, &r, "d", 14.0, 200.0);
}
