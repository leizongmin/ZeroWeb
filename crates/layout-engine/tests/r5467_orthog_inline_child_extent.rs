//! R5467 缺陷 2⁵ 钉：竖排块盒含 inline 元素子（span/b）的 extent 塌缩——12.0 臂
//! `orthog_reverse_extent_child` 旧门「盒树有流内元素子即 bail」，span 盒树子致整
//! 臂跳过，extent 停留 taffy 交换帧塌缩值，子内容多列溢出裁切。
//!
//! 病理（探针＋chrome headless oracle 2026-12-04）：block p>span 定深 40 长文本，
//! chrome 4 列 80；ZW 旧 20（taffy 塌缩）。混流形态（"Good <span>Morning</span>
//! Dear"）chrome 3 列 60＝逐形态对齐。inline-block/float×span 交叉域同修
//!（intrinsic_sizing `vertical_block_extent_intrinsic_width` 纯 inline 门同步收窄）。
//!
//! 修复：两门收窄为「流内块级子 bail」——inline 元素子经 collect 竖排 flatten run
//!（collect_items :1555 竖排不走 FLAT_CHILD_WALK）整子树扁平化后与臂内 IFC 折列
//! 同源（词边界断行）。kill-switch：块域 `ZW_ORTHO_REVERSE_EXTENT=0`、intrinsic
//! 域 `ZW_ORTHO_INTRINSIC_VERTICAL=0`（2′ 同开关）。
//!
//! 挂账（探针实证，非本刀域）：两 span 无空格连写（`<span>Good</span><span>
//! Morning</span>`）chrome 1 列 20（词不可断溢出），ZW IFC 折列同真值 20 但被
//! only-grow 门挡在 taffy 交换帧值 40（不收缩设计，缺陷 2 补宽臂同口径）；flatten
//! 域嵌套 `<br>` 不产强制断列（与不定深 1+直子 br 计数两端一致，FIXME）。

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
fn block_domain_span_wrapped_soft_wrap_extent_follows_columns() {
    // chrome oracle 同构同值：span 包裹长文本定深 40 折 4 列，p extent 80。
    // 修复前病理：p 20（taffy 交换帧塌缩，12.0 臂 bail），子内容 80 溢出裁切。
    let r = compute(
        r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;height:40px;margin:0;font-size:16px;line-height:1.25"><span>Hello World Example Text</span></p></div></body></html>"#,
    );
    let doc = zero_dom::parse_html(r#"<html><body><div><p id="p">Hello World Example Text</p></div></body></html>"#);
    let p = find_by_id(&r.root, "p", &doc).expect("竖排 p 在树");
    assert!(
        (p.width - 80.0).abs() < 0.5,
        "span 包裹定深软换 extent 应 4 列 80（chrome oracle 同值），实得 {}",
        p.width
    );
}

#[test]
fn block_domain_mixed_text_and_inline_child_extent() {
    // chrome oracle 同构同值："Good <span>Morning</span> Dear" 3 词折 3 列 60。
    // 混流形态（直子文本 + inline 子）与纯 span 域同臂收口。
    let r = compute(
        r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;height:40px;margin:0;font-size:16px;line-height:1.25">Good <span>Morning</span> Dear</p></div></body></html>"#,
    );
    let doc = zero_dom::parse_html(r#"<html><body><div><p id="p">Good Morning Dear</p></div></body></html>"#);
    let p = find_by_id(&r.root, "p", &doc).expect("竖排混流 p 在树");
    assert!(
        (p.width - 60.0).abs() < 0.5,
        "混流形态 extent 应 3 列 60（chrome oracle 同值），实得 {}",
        p.width
    );
}

#[test]
fn inline_block_domain_span_wrapped_container_follows_columns() {
    // chrome oracle 同构同值：inline-block 容器>span 定深软换，容器/子均 80
    //（intrinsic_sizing 纯 inline 门收窄臂——放行前该形态 bail 回水平 advance
    // 路径虚撑或单列塌缩）。
    let r = compute(
        r#"<html><body style="margin:0"><div><div id="ib" style="display:inline-block"><p id="p" style="writing-mode:vertical-rl;height:40px;margin:0;font-size:16px;line-height:1.25"><span>Hello World Example Text</span></p></div></div></body></html>"#,
    );
    let doc = zero_dom::parse_html(
        r#"<html><body><div><div id="ib"><p id="p">Hello World Example Text</p></div></div></body></html>"#,
    );
    let ib = find_by_id(&r.root, "ib", &doc).expect("inline-block 容器在树");
    assert!(
        (ib.width - 80.0).abs() < 0.5,
        "inline-block×span 容器应跟随 4 列 80（chrome oracle 同值），实得 {}",
        ib.width
    );
    let p = find_by_id(&r.root, "p", &doc).expect("竖排 p 在树");
    assert!(
        (p.width - 80.0).abs() < 0.5,
        "inline-block×span 子 extent 应 80，实得 {}",
        p.width
    );
}

#[test]
fn plain_text_baseline_extent_unchanged() {
    // 回归守卫：裸文本形态（既有 12.0 臂域）恒等 80——门收窄不扰动纯 inline 域。
    let r = compute(
        r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;height:40px;margin:0;font-size:16px;line-height:1.25">Hello World Example Text</p></div></body></html>"#,
    );
    let doc = zero_dom::parse_html(r#"<html><body><div><p id="p">Hello World Example Text</p></div></body></html>"#);
    let p = find_by_id(&r.root, "p", &doc).expect("竖排 p 在树");
    assert!(
        (p.width - 80.0).abs() < 0.5,
        "裸文本基线 extent 应保持 4 列 80（既有域恒等），实得 {}",
        p.width
    );
}
