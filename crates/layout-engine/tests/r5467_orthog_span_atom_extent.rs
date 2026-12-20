//! R5467 缺陷 2⁷ 钉：竖排容器 span 包裹的原子行内子（img/inline-block）收集与
//! 物理高——R1576 嵌套原子递归臂放行竖排（collect 侧）＋ 12.0 臂 2⁶ 高写探针扩
//! 子树（sizing 侧）双刀协作。
//!
//! 修复前病理（ZW_VPROBE7 插桩定谳 2026-12-04）：R1576 旧门 `!self.vertical` 把
//! 竖排容器里含原子后裔的 span 挡在递归外 → span 落 build_flatten_run_for_element
//!（只收文本）原子零收集；后续 FLAT_CHILD_WALK 递归（collect_flat_inline_children）
//! 的 Element 分支同样只有 flatten 臂——两条路都丢 img。span-only img 终局
//! w=50/h=50（taffy 转置伪影：子帧按父书写模式转置、父帧按祖父 htb 物理轴，
//! 缺陷 2⁶ 同机制；2⁶ 高写因原子探针只查直接 LayoutBox 子漏检 span 孙子层不触发）。
//!
//! chrome headless oracle（2026-12-04，/tmp/zw-oracle6）：水平 span>img 行盒 h=30
//!（img 深度）完好；竖排同构应 w=50（Σ列宽）/h=30（最深列深）；span 文本+img 混合
//! h = 文本 advance + 30（oracle 45.11，ZW 估算 47.6 挂账③族容差）。

use zero_layout_engine::types::LayoutBox;
use zero_layout_engine::{LayoutEngine, LayoutResult};

/// 按 DOM id 找盒（深度优先）。
fn find_by_id<'a>(b: &'a LayoutBox, id: &str, doc: &zero_dom::Document) -> Option<&'a LayoutBox> {
    if b.node_id
        .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
    {
        return Some(b);
    }
    for c in &b.children {
        if let Some(f) = find_by_id(c, id, doc) {
            return Some(f);
        }
    }
    None
}

fn layout(inner: &str) -> (LayoutResult, zero_dom::Document) {
    let html = format!(r#"<html><body style="margin:0">{}</body></html>"#, inner);
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r: LayoutResult = engine.compute(&doc, &styles);
    let doc2 = zero_dom::parse_html(&html);
    (r, doc2)
}

#[test]
fn span_wrapped_img_collected_and_sized() {
    // oracle h=30：span>img 原子深度；w=50 = img 列宽（修复前病理 50×50 转置伪影）。
    let (r, doc2) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span><img width="50" height="30"></span></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc2).expect("p 在树");
    assert!(
        (p.height - 30.0).abs() < 0.5,
        "span>img 容器物理高应 = 原子深度 30（oracle 同值），实得 {}",
        p.height
    );
    assert!(
        (p.width - 50.0).abs() < 0.5,
        "span>img 容器物理宽应 = Σ列宽 50，实得 {}",
        p.width
    );
}

#[test]
fn span_text_img_mixed_extent() {
    // oracle h=45.11：文本 ab/cd advance（估算 47.6）+ img 深度 30 同列（挂账③族
    // 字体度量余差钉容差域 [44, 51]；修复前病理 50 落域内不可分辨——以 span-only
    // 钉与 kill 钉共同锚定本刀）。
    let (r, doc2) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span>ab<img width="50" height="30">cd</span></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc2).expect("p 在树");
    assert!(
        (44.0..=51.0).contains(&p.height),
        "span 文本+img 容器物理高应 = 30+文本 advance（oracle 45.11），实得 {}",
        p.height
    );
}

#[test]
fn horizontal_span_img_identity_guard() {
    // 回归守卫：水平域 span>img 既有完好行为零扰动（R1576 臂水平既有放行路径恒等）。
    // 行盒高 = img 深度 30；块宽 = 容器满宽 800。
    let (r, doc2) = layout(
        r#"<p id="p" style="margin:0;font-size:16px;line-height:1.25"><span><img width="50" height="30"></span></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc2).expect("p 在树");
    assert!(
        (p.height - 30.0).abs() < 0.5,
        "水平 span>img 行盒高应 = 30（既有行为恒等），实得 {}",
        p.height
    );
    assert!(
        (p.width - 800.0).abs() < 0.5,
        "水平块容器宽应 = 800（满宽恒等），实得 {}",
        p.width
    );
}

#[test]
fn span_text_only_flatten_identity_guard() {
    // 回归守卫：纯文本 span 域列断深度伪影已由 2⁸ 刀修复（R1576 臂 child_has_nested_
    // atomic 门不含此域；20 系 2026-12-04 基线差分定谳的既有病理——竖排容器 span
    // 包裹纯文本 strut 高转置伪影毒化列断深度，p 60×20 三列；同文直排 ZW=158/
    // chrome oracle≈140，/tmp/zw-oracle5 vlr=139.72）。修复后单列整深 = span 自身
    // IFC 行内 extent 157.6（与直排 158 同族，残差属字体度量族挂账③；钉值翻臂
    // 如原注释预告）。零扰动口径移交 r5467_orthog_span_text_extent.rs 直排/水平/
    // 原子域恒等守卫。
    let (r, doc2) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span>Hello World Example</span></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc2).expect("p 在树");
    assert!(
        (p.height - 157.6).abs() < 1.0,
        "纯文本 span 容器物理高应为行内 extent 157.6（2⁸ 修复后单列整深），实得 {}",
        p.height
    );
    assert!(
        (p.width - 20.0).abs() < 1.0,
        "纯文本 span 容器物理宽应 = Σ列宽 20（单列），实得 {}",
        p.width
    );
}
