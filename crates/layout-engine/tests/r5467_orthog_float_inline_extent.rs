//! R5467 缺陷 2″ 钉：float 子树内正交竖排文本盒（父 float 为 htb）的行内 extent
//!（物理高）不被步 6.5 inline-only 重测跨轴覆写。
//!
//! 病理（管线快照取证 2026-12-04）：taffy+R4437 已正确解 p2 = 20×50（ch=50.4），
//! 步 6.5 `remeasure_inline_only_containers` 的 R4459 float 臂放行该域，但 viv
//!（无约束测深）门要求 vertical 父——htb float 父下落约束测深 = content_width
//!（20），full_height = Σ 列宽（块轴跨度）写回 content_height（双轴跨域误测），
//! 收缩臂把物理高 50.4 砍到单列行高 20（探针快照 6.5 前后 50.4→20.0 实证）。
//!
//! 修复：viv 门并入 `inside_float_subtree`（R4459 自述的 shrink-wrap 无约束测深
//! 语义，slr-047/vlr-007 竖排根域已 viv=true，本臂扩到水平父 float 域）；子树含
//! float 的排除照旧（ortho-floats/clearance 回归面）。kill-switch
//! `ZW_VIV_SIZING=0`（病理域锚定见 r5467_orthog_float_inline_extent_kill_switch.rs）。
//!
//! chrome oracle（headless 2026-12-04）同构 "Hello." 竖排物理高 39.5——ZW 列模型
//! 50.4 为既有 shaping 挂账（block/bare 域同值），本钉锚定 float 域与 block/bare
//! 域同源恒等：不再塌单列行高。

use zero_layout_engine::types::LayoutBox;
use zero_layout_engine::{LayoutEngine, LayoutResult};

fn compute(html: &str) -> LayoutResult {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    engine.compute(&doc, &styles)
}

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

#[test]
fn float_domain_vertical_text_keeps_inline_extent() {
    let html = r#"<html><body style="font-size:16px;line-height:1.25;margin:0"><div id="fl" style="float:left"><p id="p2" style="writing-mode:vertical-rl;margin:0">Hello.</p></div></body></html>"#;
    let r = compute(html);
    let doc = zero_dom::parse_html(html);

    let p = find_by_id(&r.root, "p2", &doc).expect("float 内竖排 p 在树");
    // 修复前病理：步 6.5 约束测深（= content_width 20）跨轴误测，物理高 50.4 被砍到
    // 20（h 19.6）；修复后与 block/bare 域同源（taffy+R4437 值 50/50.4）。
    assert!(
        (p.height - 50.0).abs() < 0.5,
        "float 域竖排 p 物理高应保持最深列深（50.4 取整），实得 {}（塌单列行高 20 = 步 6.5 跨轴误测复发）",
        p.height
    );
    assert!(
        (p.content_height - 50.4).abs() < 0.5,
        "float 域竖排 p content_height 应为行内 extent 50.4（estimate/block 域同源），实得 {}",
        p.content_height
    );
    assert!(
        (p.width - 20.0).abs() < 0.5,
        "float 域竖排 p 物理宽应保持单列行高 20，实得 {}",
        p.width
    );

    let fl = find_by_id(&r.root, "fl", &doc).expect("float 容器在树");
    assert!(
        (fl.height - 50.0).abs() < 0.5,
        "float 容器高应随竖排子行内 extent（50.4 取整），实得 {}",
        fl.height
    );
    assert!(
        (fl.width - 20.0).abs() < 0.5,
        "float shrink-to-fit 宽应保持行高 20（chrome oracle 同值），实得 {}",
        fl.width
    );
}

#[test]
fn float_domain_matches_block_domain_extent() {
    // 域内恒等：同文本竖排 p 在 float 父与普通块流父下物理几何一致（唯容器宽不同
    // ——float shrink-to-fit 20 vs 块流 fill 800）。
    let float_html = r#"<html><body style="font-size:16px;line-height:1.25;margin:0"><div id="fl" style="float:left"><p id="p2" style="writing-mode:vertical-rl;margin:0">Hello.</p></div></body></html>"#;
    let block_html = r#"<html><body style="font-size:16px;line-height:1.25;margin:0"><div id="bk"><p id="p4" style="writing-mode:vertical-rl;margin:0">Hello.</p></div></body></html>"#;
    let rf = compute(float_html);
    let rb = compute(block_html);
    let docf = zero_dom::parse_html(float_html);
    let docb = zero_dom::parse_html(block_html);
    let pf = find_by_id(&rf.root, "p2", &docf).expect("float 域 p 在树");
    let pb = find_by_id(&rb.root, "p4", &docb).expect("block 域 p 在树");
    assert!(
        (pf.height - pb.height).abs() < 0.5 && (pf.content_height - pb.content_height).abs() < 0.5,
        "float 域与 block 域竖排 p 物理高应同源恒等（float {}/{} vs block {}/{}）",
        pf.height,
        pf.content_height,
        pb.height,
        pb.content_height
    );
}
