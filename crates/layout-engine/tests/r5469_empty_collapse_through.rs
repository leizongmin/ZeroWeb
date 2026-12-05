//! R5469：塌穿资格子（空盒）restack 对内合并（CSS 2.1 §8.3.1 collapse-through
//! 转置形）。
//!
//! 病理（修复前）：vrl/vlr 容器 restack（R1544/R4429/R4431 相邻折叠模型）把
//! 空盒的 block-start/end margin 对按满额 margin-box 渲染两次（position 偏移
//! ＋下一兄弟 gap）且 extent 计满额 Σ——mlpx 空盒 16/16 → 兄弟 x=32、extent
//! 232（chrome 216）。
//!
//! chrome oracle（/tmp/zw-p4443/e5469/ 2026-12-06，chrome 157 --headless=new
//! --virtual-time-budget=1500 --dump-dom data-r 法）八问定谳：
//! - p1（混合链 e(16,16)+d(ml:20)）：c w=220、e x=16、d x=20——空盒 ml-offset
//!   制、整对合并渲染一次（d=resolve([16,16,20])=20）；
//! - p2（e(ml:5,mr:30)）：c w=230、e x=5、d x=30——e 位置=ml-offset 非远端
//!   贴靠（resolve=30）；
//! - p3（双空盒 e1(30,5)+e2(8,4)）：e1 x=30、e2 x=30、d x=30、c w=230——边界
//!   不前进、ml+mr 列表式入 pending、链 N 路一次合并（非逐盒解析）；
//! - p4（负 margin e(−10,−6)）：c w=190、e x=−10、d x=−10——N 路 min(−10,−6,
//!   0)=−10（pairwise 会得 −16，fold-vs-pairwise 判别案）；
//! - p5（vrl 镜像）：c w=216、e x=200、d x=0——镜像自洽（e bb_right=216−16）；
//! - p6（BFC 空盒 overflow:hidden）：c w=232、d x=32——**BFC 盒不塌穿**（满额
//!   Σ 与旧模型同值，资格判定保守排除命中 chrome）；
//! - p7（穿透起缘 fold，outer>mid(own 8)>e(5,30)）：mid x=30=max(8,5,30) 非
//!   pairwise 8、mid extent 200、e/d 贴 mid content 缘、o w=238=30+200+8；
//! - p8（穿透迄缘 fold，mid>[d(mR:30), e(16,40)]）：mid extent 200（d-only，
//!   资格末子 extent 消费）、m mr=max(8,30,16,40)=40、o w=248、e 仍渲染
//!   x=238=mid content 起+230（bb=bedge+resolve([30,16])）。
//!
//! 修法：apply_inner 新链走 [`restack_collapse_through_chain`]（vlr/vrl 镜像
//! 同构）——塌穿资格子（[`vm_block_collapse_through_child`]：无子盒、行内零
//! 内容、块轴缘 frame 零、width auto、非 BFC）ml/mr 对内合并：bb=bedge+
//! resolve(pending∪{ml})、边界不推进、整对列表式入 pending；实盒径原样；迄缘
//! 迁出 fold 集扩为 pending∪{own}。负值链 N 路语义由
//! [`collapse_margin_chain`] 承担（[`collapse_two_margins`] 顺序折叠对混合
//! 符号链会丢信息）。kill-switch `ZW_VM_EMPTY_COLLAPSE=0`（独立 kill bin，
//! R3858 教训）。谱系：R5468 挂账（本刀收口）、R4429/R4431（相邻折叠模型）、
//! R4430/R4432/R4434（穿透臂）、R1544（restack 层原形）。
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

fn compute(html: &str) -> LayoutResult {
    let doc: Document = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    engine.compute(&doc, &styles)
}

/// p1 钉：混合链（容器 vlr 直置 htb body）e(16,16)+d(ml:20)——整对合并渲染
/// 一次：d x=20=resolve([16,16,20])（R5469 前双渲染 x=36）、c w=220（前 252）。
#[test]
fn p1_pair_merges_once_with_next_margin() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="c" style="writing-mode:vertical-lr;margin:0"><div id="e" style="margin-left:16px;margin-right:16px"></div><div id="d" style="width:200px;height:100px;margin-left:20px;background:#eee"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let e = rect_of(&doc, "e", &r);
    assert!(
        (e.0 - 16.0).abs() < 0.5 && (e.1 - 0.0).abs() < 0.5,
        "e pos {:?} != chrome (16,0)（ml-offset 制）",
        e
    );
    let d = rect_of(&doc, "d", &r);
    assert!(
        (d.0 - 20.0).abs() < 0.5,
        "d x {:?} != chrome 20（整对合并渲染一次）",
        d.0
    );
    let c = rect_of(&doc, "c", &r);
    assert!(
        (c.2 - 220.0).abs() < 0.5,
        "c w {:?} != chrome 220（extent=塌穿对合并一次）",
        c.2
    );
}

/// p2 钉：空盒位置=ml-offset 制判别——e(ml:5,mr:30) 渲染 x=5（远端贴靠会给
/// 30）、d x=30=resolve([5,30])。
#[test]
fn p2_empty_position_is_ml_offset() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="c" style="writing-mode:vertical-lr;margin:0"><div id="e" style="margin-left:5px;margin-right:30px"></div><div id="d" style="width:200px;height:100px;background:#eee"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let e = rect_of(&doc, "e", &r);
    assert!(
        (e.0 - 5.0).abs() < 0.5,
        "e x {:?} != chrome 5（ml-offset 制非远端贴靠）",
        e.0
    );
    let d = rect_of(&doc, "d", &r);
    assert!(
        (d.0 - 30.0).abs() < 0.5,
        "d x {:?} != chrome 30（resolve([5,30])）",
        d.0
    );
    let c = rect_of(&doc, "c", &r);
    assert!((c.2 - 230.0).abs() < 0.5, "c w {:?} != chrome 230", c.2);
}

/// p3 钉：双空盒链 N 路一次合并——e1(30,5)+e2(8,4)+d：三者全 x=30、c w=230
///（边界不前进、pending 列表累积；逐盒解析会给 e2 x=38）。
#[test]
fn p3_double_empty_chain_resolves_once() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="c" style="writing-mode:vertical-lr;margin:0"><div id="e1" style="margin-left:30px;margin-right:5px"></div><div id="e2" style="margin-left:8px;margin-right:4px"></div><div id="d" style="width:200px;height:100px;background:#eee"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let e1 = rect_of(&doc, "e1", &r);
    assert!((e1.0 - 30.0).abs() < 0.5, "e1 x {:?} != chrome 30", e1.0);
    let e2 = rect_of(&doc, "e2", &r);
    assert!(
        (e2.0 - 30.0).abs() < 0.5,
        "e2 x {:?} != chrome 30（N 路一次合并非逐盒 38）",
        e2.0
    );
    let d = rect_of(&doc, "d", &r);
    assert!((d.0 - 30.0).abs() < 0.5, "d x {:?} != chrome 30", d.0);
    let c = rect_of(&doc, "c", &r);
    assert!((c.2 - 230.0).abs() < 0.5, "c w {:?} != chrome 230", c.2);
}

/// p4 钉：负 margin 链 N 路语义——e(−10,−6)+d：全 x=−10、c w=190=
/// min(−10,−6,0)+200（pairwise 顺序折叠会得 −16+200=184，fold-vs-pairwise
/// 判别案）。
#[test]
fn p4_negative_chain_n_way_semantics() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="c" style="writing-mode:vertical-lr;margin:0"><div id="e" style="margin-left:-10px;margin-right:-6px"></div><div id="d" style="width:200px;height:100px;background:#eee"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let e = rect_of(&doc, "e", &r);
    assert!((e.0 - (-10.0)).abs() < 0.5, "e x {:?} != chrome −10", e.0);
    let d = rect_of(&doc, "d", &r);
    assert!((d.0 - (-10.0)).abs() < 0.5, "d x {:?} != chrome −10", d.0);
    let c = rect_of(&doc, "c", &r);
    assert!(
        (c.2 - 190.0).abs() < 0.5,
        "c w {:?} != chrome 190（N 路 min 语义）",
        c.2
    );
}

/// p5 钉：vrl 镜像——e(16,16)+d：d 贴 content 左起（x=0）、e bb_right=216−16
///（x=200）、c w=216——与 p1/p2 的 vlr 值镜像自洽。
#[test]
fn p5_vrl_mirror() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="c" style="writing-mode:vertical-rl;margin:0"><div id="e" style="margin-left:16px;margin-right:16px"></div><div id="d" style="width:200px;height:100px;background:#eee"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let e = rect_of(&doc, "e", &r);
    assert!(
        (e.0 - 200.0).abs() < 0.5,
        "e x {:?} != chrome 200（bb_right=extent−塌穿对）",
        e.0
    );
    let d = rect_of(&doc, "d", &r);
    assert!(
        (d.0 - 0.0).abs() < 0.5,
        "d x {:?} != chrome 0（vrl 右起 d 贴左端）",
        d.0
    );
    let c = rect_of(&doc, "c", &r);
    assert!((c.2 - 216.0).abs() < 0.5, "c w {:?} != chrome 216", c.2);
}

/// p6 钉：BFC 空盒（overflow:hidden）不塌穿——资格判定排除，margin 对照满额
/// Σ 渲染两次（d x=32、c w=232，与 R5469 前同值）。
#[test]
fn p6_bfc_empty_child_not_eligible() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="c" style="writing-mode:vertical-lr;margin:0"><div id="e" style="margin-left:16px;margin-right:16px;overflow:hidden"></div><div id="d" style="width:200px;height:100px;background:#eee"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let d = rect_of(&doc, "d", &r);
    assert!(
        (d.0 - 32.0).abs() < 0.5,
        "d x {:?} != chrome 32（BFC 空盒满额双渲染）",
        d.0
    );
    let c = rect_of(&doc, "c", &r);
    assert!(
        (c.2 - 232.0).abs() < 0.5,
        "c w {:?} != chrome 232（BFC 不塌穿 extent 满额）",
        c.2
    );
}

/// p7 钉：穿透起缘 fold 集并入空盒整对——outer(vlr)>mid(own m:8)>e(5,30)+d：
/// mid x=30=max(8,5,30)（pairwise 会停 8）、mid extent 200（资格首子消费）、
/// e/d 贴 mid content 缘（x=30 abs）、o w=238=30+200+8。
#[test]
fn p7_through_start_edge_folds_empty_pair() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:0"><div id="m" style="writing-mode:vertical-lr;margin:8px"><div id="e" style="margin-left:5px;margin-right:30px"></div><div id="d" style="width:200px;height:100px;background:#eee"></div></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let m = rect_of(&doc, "m", &r);
    assert!(
        (m.0 - 30.0).abs() < 0.5 && (m.1 - 8.0).abs() < 0.5,
        "mid pos {:?} != chrome (30,8)（fold=max(8,5,30)）",
        m
    );
    assert!(
        (m.2 - 200.0).abs() < 0.5,
        "mid w {:?} != chrome 200（资格首子 extent 消费）",
        m.2
    );
    let e = rect_of(&doc, "e", &r);
    assert!(
        (e.0 - 30.0).abs() < 0.5,
        "e x {:?} != chrome 30（消费贴 mid content 缘）",
        e.0
    );
    let d = rect_of(&doc, "d", &r);
    assert!((d.0 - 30.0).abs() < 0.5, "d x {:?} != chrome 30（贴缘随消费空子）", d.0);
    let o = rect_of(&doc, "o", &r);
    assert!(
        (o.2 - 238.0).abs() < 0.5,
        "o w {:?} != chrome 238（=30+200+8；高 fill 拉伸 R4465② 不钉）",
        o.2
    );
}

/// p8 钉：穿透迄缘 fold 集=pending∪{整对,own}——mid>[d(mR:30), e(16,40)]：
/// mid extent 200（d-only，资格末子消费）、m mr=40=max(8,30,16,40)、o w=248、
/// d x=8、e 仍渲染 x=238=8+200+30（bb=bedge+resolve([30,16])）。
#[test]
fn p8_through_end_edge_folds_pending_with_empty_pair() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:0"><div id="m" style="writing-mode:vertical-lr;margin:8px"><div id="d" style="width:200px;height:100px;margin-right:30px;background:#eee"></div><div id="e" style="margin-left:16px;margin-right:40px"></div></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let m = rect_of(&doc, "m", &r);
    assert!(
        (m.0 - 8.0).abs() < 0.5 && (m.2 - 200.0).abs() < 0.5,
        "mid {:?} != chrome (8,?,200)（extent d-only）",
        m
    );
    let d = rect_of(&doc, "d", &r);
    assert!(
        (d.0 - 8.0).abs() < 0.5,
        "d x {:?} != chrome 8（贴 mid content 缘）",
        d.0
    );
    let e = rect_of(&doc, "e", &r);
    assert!(
        (e.0 - 238.0).abs() < 0.5,
        "e x {:?} != chrome 238（extent 消费但 bb 仍按链位渲染）",
        e.0
    );
    let o = rect_of(&doc, "o", &r);
    assert!(
        (o.2 - 248.0).abs() < 0.5,
        "o w {:?} != chrome 248（=8+200+40 迄缘 fold=max(8,30,16,40)）",
        o.2
    );
}
