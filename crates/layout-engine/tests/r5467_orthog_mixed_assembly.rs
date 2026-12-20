//! R5467 缺陷 2⁹ 钉：正交反向域（父 htb）原子子容器跨 inline 盒共列装配。
//!
//! 病理（ZW_VPROBE_T29 探针定谳 2026-12-04，run.md 2⁹ 段）：竖排容器含 inline-block
//! /inline 原子子时，taffy 交换帧给容器 max 子高 junk（span-img 探针 ch=70/80），
//! R4469 原子子容器臂与 R965 adjust_inline_block_positions 均以该 junk 为列断深度 →
//! ib（70 inline size）恰满列、img（+30>70）断到第二列 → Σ列宽 80 自洽化
//!（p 80×70）。span 不是分裂因子（direct ib+img 同病）；two-img 健康（无 InlineBlock
//! 子，臂门不开）。
//!
//! 修 = 5.6 R4469 臂（float_positioning shrink_inline_blocks_to_content）：正交反向域
//!（父 htb + 非 abspos + plain-block CB 链）auto 行内尺寸容器列断深度改用链上可用
//! 行内空间（indefinite → ICB 行内尺寸，R5462 同款；Px definite 层截断继承），并补
//! 行内 extent 写回（content_height/height = 装配行延伸）。下游 R965 以写回后的
//! content_height 为深度、content_width 为块轴锚，重排与本臂装配自然同形。
//! kill-switch `ZW_ORTHO_MIXED_ASSEMBLY=0`。
//!
//! chrome headless oracle（2026-12-04，/tmp/zw-oracle29/children.html）：p 0,0 50×100；
//! ib（inline-block 30×70）x=10 y=0（列宽 50 中央基线装配 (50−30)/2）；img x=0 y=70
//! 50×30。ZW 三盒逐位一致。

use zero_layout_engine::types::LayoutBox;
use zero_layout_engine::{LayoutEngine, LayoutResult};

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
    (r, doc)
}

/// 容器逐位核对（oracle /tmp/zw-oracle29/children.html：p 0,0 50×100 / ib 10,0 30×70 /
/// img 0,70 50×30）。
#[test]
fn ib_img_single_column_assembly() {
    let (r, doc) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span id="ib" style="display:inline-block;width:30px;height:70px;background:#eee"></span><img id="im" width="50" height="30"></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc).expect("p 在树");
    assert!(
        (p.width - 50.0).abs() < 1.0 && (p.height - 100.0).abs() < 1.0,
        "ib+img p 应单列装配 50×100（oracle 同值；修复前 80×70 双列），实得 {}×{}",
        p.width,
        p.height
    );
    let ib = find_by_id(&r.root, "ib", &doc).expect("ib 在树");
    assert!(
        (ib.x - 10.0).abs() < 1.0
            && (ib.y - 0.0).abs() < 1.0
            && (ib.width - 30.0).abs() < 1.0
            && (ib.height - 70.0).abs() < 1.0,
        "ib 应中央基线装配 x=10 y=0 30×70（chrome 逐位一致），实得 ({},{}) {}×{}",
        ib.x,
        ib.y,
        ib.width,
        ib.height
    );
    let im = find_by_id(&r.root, "im", &doc).expect("im 在树");
    assert!(
        (im.x - 0.0).abs() < 1.0
            && (im.y - 70.0).abs() < 1.0
            && (im.width - 50.0).abs() < 1.0
            && (im.height - 30.0).abs() < 1.0,
        "img 应同列续排 x=0 y=70 50×30（chrome 逐位一致），实得 ({},{}) {}×{}",
        im.x,
        im.y,
        im.width,
        im.height
    );
}

/// 侦察原案（round-6 span-img）：direct ib + span 包裹 img——span 非分裂因子，装配
/// 同 50×100。span 自身盒仍留 taffy 伪位（paint 包装盒，无 bg 不可见）——同族盒级
/// 残留挂账（2⁸ span-img span 盒 50×20 同族），不在本刀域。
#[test]
fn ib_span_img_recon_case_assembly() {
    let (r, doc) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span style="display:inline-block;width:30px;height:70px;background:#eee"></span><span><img width="50" height="30"></span></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc).expect("p 在树");
    assert!(
        (p.width - 50.0).abs() < 1.0 && (p.height - 100.0).abs() < 1.0,
        "ib+span[img] p 应单列装配 50×100（chrome oracle 同值；修复前 80×70），实得 {}×{}",
        p.width,
        p.height
    );
}

/// 健康域零扰动：two-img（无 InlineBlock 子 → 本臂门不开，R4445/纯 IFC 域既有装配）
/// 50×90 恒等；子盒 img2 x=5 中央装配延续。
#[test]
fn two_img_identity_guard() {
    let (r, doc) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><img width="50" height="30"><img width="40" height="60"></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc).expect("p 在树");
    assert!(
        (p.width - 50.0).abs() < 1.0 && (p.height - 90.0).abs() < 1.0,
        "two-img p 应保持既有单列装配 50×90（oracle 同值），实得 {}×{}",
        p.width,
        p.height
    );
}

/// 水平对照零扰动：htb 孪生（ib+img 同线装配）既有行为恒等（800×70，块级 p 满宽）。
#[test]
fn horizontal_identity_guard() {
    let (r, doc) = layout(
        r#"<p id="p" style="margin:0;font-size:16px;line-height:1.25"><span style="display:inline-block;width:30px;height:70px;background:#eee"></span><img width="50" height="30"></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc).expect("p 在树");
    assert!(
        (p.width - 800.0).abs() < 1.0 && (p.height - 70.0).abs() < 1.0,
        "htb 孪生 p 应保持既有行为 800×70，实得 {}×{}",
        p.width,
        p.height
    );
}

/// definite 行内尺寸恒等：CSS height Px（80）容器列断深度 = 自身高度（definite 臂
/// 既有语义，本刀不触）——ib 恰满列、img 断第二列，Σ列宽 80 双列 80×80（本刀前后
/// 恒等；chrome 同构域另账）。
#[test]
fn definite_height_identity_guard() {
    let (r, doc) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;height:80px;font-size:16px;line-height:1.25"><span style="display:inline-block;width:30px;height:70px;background:#eee"></span><img width="50" height="30"></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc).expect("p 在树");
    assert!(
        (p.width - 80.0).abs() < 1.0 && (p.height - 80.0).abs() < 1.0,
        "definite height p 应保持既有双列 80×80，实得 {}×{}",
        p.width,
        p.height
    );
}
