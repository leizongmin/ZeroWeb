//! R5467 挂账⑥ 钉：竖排 IFC 折列的 `\n` 强制断列语义（R4398 水平消费臂竖排镜像，
//! css-text-3 §3.1/§5.2）——pre/pre-line 文本 run 内嵌 `\n` 经 split_into_words 空词
//! 标记产出，旧竖排 emit 无消费点静默丢弃 → 多行 pre 塌缩单列（P5 探针 chrome
//! 3 列 60 vs ZW 20×138 实证；P1 定深域是「每行恰满深软断」巧合对齐，行中途 `\n`
//! 仍错）。
//!
//! 修复面（四臂同刀）：emit_vertical_text_runs 空词标记消费 + 空列 strut（R5322
//! 竖排镜像）＋三处竖排 IFC 构建点容器 white-space 旗标传播（12.0 extent 臂 /
//! viv 臂 / ZW_ORTHO_MEASURE measure 臂 / intrinsic 定深列数臂——缺传则标记不
//! 产出，extent 与 auto 高双双单列虚高）。
//!
//! chrome headless oracle 2026-12-04：P1 100×40、P5 60×32、E1（`a\n\nb`）60×10
//!（中段空列占行高列宽）、E2（`a\n`）20×10（尾空列 flush 非空门裁除）。高差
//!（43/9 vs 32/10）= estimate-vs-real 字体度量跨源域（挂账④同源），本刀不触。
//! kill-switch：`ZW_VERTICAL_FORCED_BREAK=0`（病理域锚定见
//! r5467_vertical_pre_newline_forced_columns_kill_switch.rs）。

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
fn indefinite_depth_pre_newline_three_columns() {
    // P5（chrome oracle 60 宽 = 3 列 × 行高 20）：不定深 pre 三行文本，`\n` 强制
    // 断列。修复前病理：标记静默丢弃，三词连排单列 20 宽 × 138 延伸。
    let r = compute(
        r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;white-space:pre;margin:0;font-size:16px;line-height:1.25">line1
line2
line3</p></div></body></html>"#,
    );
    let doc = zero_dom::parse_html(r#"<html><body><div><p id="p">line1 line2 line3</p></div></body></html>"#);
    let p = find_by_id(&r.root, "p", &doc).expect("竖排 pre p 在树");
    assert!(
        (p.width - 60.0).abs() < 0.5,
        "不定深 pre 三行应 3 强制断列 60（chrome oracle 同值），实得 {}",
        p.width
    );
    assert!(
        p.height < 60.0,
        "各列单行深度，块高不应残留单列延伸（修复前 138），实得 {}",
        p.height
    );
}

#[test]
fn mid_empty_line_strut_column() {
    // E1（chrome oracle 60 宽）：连续 `\n` 产出空列仍占行高列宽（R5322 竖排镜像，
    // 中段空行计入列数）。
    let r = compute(
        r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;white-space:pre;margin:0;font-size:16px;line-height:1.25">a

b</p></div></body></html>"#,
    );
    let doc = zero_dom::parse_html(r#"<html><body><div><p id="p">a b</p></div></body></html>"#);
    let p = find_by_id(&r.root, "p", &doc).expect("竖排 pre p 在树");
    assert!(
        (p.width - 60.0).abs() < 0.5,
        "a/空/b 三列应 60（chrome oracle 同值，空列 strut 20），实得 {}",
        p.width
    );
}

#[test]
fn trailing_newline_no_extra_column() {
    // E2（chrome oracle 20 宽）：尾 `\n` 的空 pending 列由折列 flush 非空门裁除，
    // 不贡献 extent。
    let r = compute(
        r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;white-space:pre;margin:0;font-size:16px;line-height:1.25">a
</p></div></body></html>"#,
    );
    let doc = zero_dom::parse_html(r#"<html><body><div><p id="p">a</p></div></body></html>"#);
    let p = find_by_id(&r.root, "p", &doc).expect("竖排 pre p 在树");
    assert!(
        (p.width - 20.0).abs() < 0.5,
        "尾 \\n 不应产出额外空列（chrome oracle 单列 20），实得 {}",
        p.width
    );
}

#[test]
fn definite_height_pre_identity() {
    // P1 回归守卫（chrome oracle 100×40）：定深 40 五行 pre——修复前「每行恰满深
    // 软断」巧合对齐 5 列，修后强制断列同值恒等。
    let r = compute(
        r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;height:40px;white-space:pre;margin:0;font-size:16px;line-height:1.25">line1
line2
line3
line4
line5</p></div></body></html>"#,
    );
    let doc =
        zero_dom::parse_html(r#"<html><body><div><p id="p">line1 line2 line3 line4 line5</p></div></body></html>"#);
    let p = find_by_id(&r.root, "p", &doc).expect("竖排 pre p 在树");
    assert!(
        (p.width - 100.0).abs() < 0.5,
        "定深五行 pre extent 应保持 5 列 100（既有域恒等），实得 {}",
        p.width
    );
}

#[test]
fn hard_br_domain_identity() {
    // P3/P4 回归守卫（chrome oracle 均 80×40）：`<br>` 强制断列走 item 级臂（直子
    // 与 span 包裹两形态），不受本刀词级标记消费扰动。find 文档结构与 compute 逐层
    // 一致（NodeId 按节点序列分配，2⁵ 钉测纪律）。
    let sty = "writing-mode:vertical-rl;height:40px;margin:0;font-size:16px;line-height:1.25";
    let r3 = compute(&format!(
        r#"<html><body style="margin:0"><div><p id="p3" style="{sty}">aa<br>bb<br>cc<br>dd</p></div></body></html>"#
    ));
    let doc3 = zero_dom::parse_html(r#"<html><body><div><p id="p3">aa bb cc dd</p></div></body></html>"#);
    let p3 = find_by_id(&r3.root, "p3", &doc3).expect("直子 br p 在树");
    assert!(
        (p3.width - 80.0).abs() < 0.5,
        "直子 br 4 列应恒等 80，实得 {}",
        p3.width
    );
    let r4 = compute(&format!(
        r#"<html><body style="margin:0"><div><p id="p4" style="{sty}"><span>aa<br>bb<br>cc<br>dd</span></p></div></body></html>"#
    ));
    let doc4 = zero_dom::parse_html(r#"<html><body><div><p id="p4"><span>aa bb cc dd</span></p></div></body></html>"#);
    let p4 = find_by_id(&r4.root, "p4", &doc4).expect("span 包裹 br p 在树");
    assert!(
        (p4.width - 80.0).abs() < 0.5,
        "span 包裹 br 4 列应恒等 80，实得 {}",
        p4.width
    );
}
