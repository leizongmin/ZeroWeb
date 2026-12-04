//! R4430 钉：viv 嵌套容器块轴 margin 穿透折叠（collapse-through，CSS2 §8.3.1）。
//!
//! R4429 相邻 sibling 折叠的上域：viv 父下的 vrl auto 容器 q，其块轴缘与首/末
//! 子缘相邻——子缘 margin 迁出 q 的 border-box（extent 减首子 mr/末子 ml），
//! q 自身 margin 与迁出值按 [`collapse_two_margins`] 合并成 q 在父层的外显
//! margin。oracle /tmp/zw-oracle4430/（2026-12-05 chrome 八案定谳，页位坐标；
//! 本钉断言局部 x，页位 = q.x + 局部 x）：
//! - baseline：P 69 / Q 56·x8 / D1 34 / D2 8（穿透模型：extent 56 = 5+30+6+20+8
//!   −5−8；eff 5/8 = collapse(0,5)/collapse(0,8)）；
//! - q 自身 margin 12/7：P 75 = max(7,5)+56+max(12,8)（「忽略父自身 margin」
//!   模型被否证，正正 max 合并定谳）；
//! - q 自身 margin 2/4：与 baseline 恒等（max(4,5)=5/max(2,8)=8 退化案守卫）；
//! - 分缘 gate：q border-right/padding-right 3px 阻断起缘穿透（d1.mr 5 留
//!   q 内：Q 64 = 3+5+30+6+20，P 72 = 0+64+8），迄缘 d2.ml 8 照迁；
//! - htb 叶子不扰穿透（q-htb-child 与 baseline 恒等——混排子照入 q 块流）；
//! - 单子双缘迁出：Q 30 = 38−5−3、P 38 = 5+30+3、Q x3（q-single-child）；
//! - definite width 不入（q-defwidth 65：chrome P70/Q65·x0/D1 35/D2 9 含
//!   overflow quirk，独立域挂账不入本刀，gate = style width Auto）。
//! - 正交域不穿透：69 案（R4429 钉 orthog_flow_root_keeps_edge_margins）p 在
//!   htb body 下 chrome P=69 缘不入穿透——父块轴同向 gate（parent VerticalRl）
//!   即该钉保护，本文件不重复钉。
//!
//! 穿透实现双消费者：apply_inner（12.7，本盒写回 width/eff margin + cursor 链
//! 首子免减 mr）＋ orthog_reverse_extent_child 2¹⁵ 臂（12.0b，viv 容器子走穿透
//! 贡献读算替代 taffy stale outer——12.0b 时点子 margin 是 taffy 交换帧 junk
//! 配对 ml←首子.ml/mr←末子.mr，eff 侧必须 style 真值）。
//! kill-switch 随 ZW_VRL_PAIR（r4429_viv_ct_kill_switch 独立进程钉）。

use zero_dom::Document;
use zero_layout_engine::types::LayoutBox;
use zero_layout_engine::{LayoutEngine, LayoutResult};

fn find_by_id<'a>(b: &'a LayoutBox, id: &str, doc: &Document) -> Option<&'a LayoutBox> {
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

fn compute_body(inner: &str) -> (Document, LayoutResult) {
    let html = format!(
        r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0">{inner}</div></body></html>"#
    );
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

fn box_of<'a>(r: &'a LayoutResult, doc: &Document, id: &str) -> &'a LayoutBox {
    find_by_id(&r.root, id, doc).unwrap_or_else(|| panic!("{id} 盒在树"))
}

/// chrome oracle /tmp/zw-oracle4430/ 逐位断言（盒面 w/x 局部坐标，0.5 容差）。
fn assert_rect(r: &LayoutResult, doc: &Document, id: &str, w: f32, x: f32, label: &str) {
    let b = box_of(r, doc, id);
    assert!((b.width - w).abs() < 0.5, "{label} {id}.width 应 {w}，实得 {}", b.width);
    assert!((b.x - x).abs() < 0.5, "{label} {id}.x 应 {x}，实得 {}", b.x);
}

const TWINS: &str = r#"<div id="d1" style="width:30px;height:20px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:6px;background:#ddd"></div>"#;

fn nested(q_style: &str) -> String {
    format!(
        r#"<div id="q" style="writing-mode:vertical-rl;{}">{TWINS}</div>"#,
        q_style
    )
}

#[test]
fn baseline_nested_collapses_through() {
    let (doc, r) = compute_body(&nested("margin:0"));
    assert_rect(&r, &doc, "p", 69.0, 0.0, "baseline");
    assert_rect(&r, &doc, "q", 56.0, 8.0, "baseline");
    assert_rect(&r, &doc, "d1", 30.0, 26.0, "baseline");
    assert_rect(&r, &doc, "d2", 20.0, 0.0, "baseline");
}

#[test]
fn own_margin_merges_with_child_edge() {
    // q-own-margin-large：eff = max(7,5)/max(12,8)，P 75 / Q x12 / D1 38 / D2 12。
    let (doc, r) = compute_body(&nested("margin-left:12px;margin-right:7px"));
    assert_rect(&r, &doc, "p", 75.0, 0.0, "own-large");
    assert_rect(&r, &doc, "q", 56.0, 12.0, "own-large");
    assert_rect(&r, &doc, "d1", 30.0, 26.0, "own-large");
    assert_rect(&r, &doc, "d2", 20.0, 0.0, "own-large");
}

#[test]
fn own_margin_small_degenerate_max() {
    // q-own-margin 2/4：max(4,5)=5/max(2,8)=8 与 baseline 恒等（退化守卫）。
    let (doc, r) = compute_body(&nested("margin-left:2px;margin-right:4px"));
    assert_rect(&r, &doc, "p", 69.0, 0.0, "own-small");
    assert_rect(&r, &doc, "q", 56.0, 8.0, "own-small");
    assert_rect(&r, &doc, "d1", 30.0, 26.0, "own-small");
    assert_rect(&r, &doc, "d2", 20.0, 0.0, "own-small");
}

#[test]
fn border_blocks_start_side_only() {
    // q-border：起缘（border-right 3px）阻断——d1.mr 5 留 q 内（Q 64 = 3+5+30+6+20），
    // 迄缘 d2.ml 8 照迁（P 72 = 0+64+8；d1 局部 26 = 页 8+content 起点偏移后 34）。
    let (doc, r) = compute_body(&nested("border-right:3px solid #080"));
    assert_rect(&r, &doc, "p", 72.0, 0.0, "border");
    assert_rect(&r, &doc, "q", 64.0, 8.0, "border");
    assert_rect(&r, &doc, "d1", 30.0, 26.0, "border");
    assert_rect(&r, &doc, "d2", 20.0, 0.0, "border");
}

#[test]
fn padding_blocks_start_side_only() {
    // q-padding：padding-right 3px 同 border 阻断面（chrome 与 q-border 逐位恒等）。
    let (doc, r) = compute_body(&nested("padding-right:3px"));
    assert_rect(&r, &doc, "p", 72.0, 0.0, "padding");
    assert_rect(&r, &doc, "q", 64.0, 8.0, "padding");
    assert_rect(&r, &doc, "d1", 30.0, 26.0, "padding");
    assert_rect(&r, &doc, "d2", 20.0, 0.0, "padding");
}

#[test]
fn htb_child_flows_same_collapse() {
    // q-htb-child：d2 显式 horizontal-tb 叶照入 q 块流，穿透面与 baseline 恒等。
    let (doc, r) = compute_body(
        r#"<div id="q" style="writing-mode:vertical-rl;margin:0"><div id="d1" style="width:30px;height:20px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="writing-mode:horizontal-tb;width:20px;height:10px;margin-left:8px;margin-right:6px;background:#ddd"></div></div>"#,
    );
    assert_rect(&r, &doc, "p", 69.0, 0.0, "htb-child");
    assert_rect(&r, &doc, "q", 56.0, 8.0, "htb-child");
    assert_rect(&r, &doc, "d1", 30.0, 26.0, "htb-child");
    assert_rect(&r, &doc, "d2", 20.0, 0.0, "htb-child");
}

#[test]
fn single_child_both_edges_migrate() {
    // q-single-child：首末同子，双缘各自迁出（Q 30 = 38−5−3、P 38 = 5+30+3、
    // Q x3 = 38−5−30）。
    let (doc, r) = compute_body(
        r#"<div id="q" style="writing-mode:vertical-rl;margin:0"><div id="d1" style="width:30px;height:20px;margin-left:3px;margin-right:5px;background:#eee"></div></div>"#,
    );
    assert_rect(&r, &doc, "p", 38.0, 0.0, "single");
    assert_rect(&r, &doc, "q", 30.0, 3.0, "single");
    assert_rect(&r, &doc, "d1", 30.0, 0.0, "single");
}
