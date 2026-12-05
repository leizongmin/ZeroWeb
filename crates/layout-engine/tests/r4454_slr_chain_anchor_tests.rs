//! R4454：sideways-lr 链上 auto 高 slr 容器块子底边锚定——R4444 根层臂的链上推广。
//!
//! spec（css-writing-modes-3 sideways-lr）：行内方向自下而上，块级子的行内起点 =
//! 盒底边。chrome oracle（slr-066 形 /tmp/zw-p4443/oracle4453/slr66，2026-12-05）：
//! slr body（auto 高 fill）下 div definite 底对齐 content 底缘、p 同律 img 贴底；
//! ZW 顶锚＝R4453 fold 收门后 R4444 底锚合作链断裂的暴露域（R4452 旧绿＝fold 塌
//! body＋R4444 贴底的像素巧合）。
//!
//! 修码：`anchor_slr_chain_children`（vertical_block_flow.rs）——slr 容器＋style
//! height auto＋ICB 链（祖先全 vertical）＋块级 vertical 子，逐子行内 extent 真值
//! 校验（子 h ≤ 容器 content_height 才锚；slr 块级子水平并列不占行内 extent），
//! 锚定式 child.y = content_height − margin_bottom − height。definite 域归
//! VRL-STACK 臂 2（不相交）；正交 htb 子不入锚域；根盒归 R4444。kill-switch
//! `ZW_SLR_CHAIN_ANCHOR=0`（见 r4454_slr_chain_anchor_kill_switch.rs）。
//!
//! R4454b：inline_finalization R4562 排除臂同权纳入 slr 标记盒（非 float 域）——
//! 竖排 IFC Σ列宽写回 content_height 对 slr 同为双轴跨域误测（p fill 584 被砍
//! 36）；排除后 slr 盒行内 extent 回 taffy/R4453 walk 链 fill。

use zero_layout_engine::{LayoutEngine, LayoutResult};

fn compute(html: &str) -> (zero_dom::Document, LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

fn find_by_id<'a>(
    b: &'a zero_layout_engine::types::LayoutBox,
    id: &str,
    doc: &zero_dom::Document,
) -> Option<&'a zero_layout_engine::types::LayoutBox> {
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

fn assert_close(label: &str, got: f32, want: f32) {
    assert!((got - want).abs() < 0.5, "{label}: got {got}, want {want}");
}

const SLR66_BODY: &str = r#"<html style="writing-mode:sideways-lr"><body id="body" style="margin:0"><div id="d" style="height:100px;width:100px"></div><p id="p"><img src="x.png" width="358" height="36" /></p></body></html>"#;

/// ① slr-066 形（R4454b 后）：body（auto 高 fill 600）下 div 底锚 y=500；p 重测
/// 排除后 extent 回 taffy fill 600、(a) 臂逐子锚公式自然落 y=0（fill 子无扰动）。
/// img 在 p 内的行内轴侧锚＝R1785 inline 子域，不入本臂。
#[test]
fn r4454_slr_chain_auto_container_bottom_anchors() {
    let (doc, r) = compute(SLR66_BODY);
    let body = find_by_id(&r.root, "body", &doc).expect("body 在树");
    assert_close("body h (fill 前提)", body.height, 600.0);
    let d = find_by_id(&r.root, "d", &doc).expect("d 在树");
    assert_close("div.y (底锚 600-100)", d.y, 500.0);
    assert_close("div h 恒等", d.height, 100.0);
    let p = find_by_id(&r.root, "p", &doc).expect("p 在树");
    assert_close("p.y (fill 子公式 y=600-600)", p.y, 0.0);
    assert_close("p h (重测排除后 taffy fill)", p.height, 600.0);
}

/// ② vlr 对照（同形）：底锚不适用——div/p y 保持顶锚 0。
#[test]
fn r4454_slr_chain_vlr_noop_control() {
    let (doc, r) = compute(
        r#"<html style="writing-mode:vertical-lr"><body style="margin:0"><div id="d" style="height:100px;width:100px"></div><p id="p"><img src="x.png" width="358" height="36" /></p></body></html>"#,
    );
    let d = find_by_id(&r.root, "d", &doc).expect("d 在树");
    assert_close("vlr div.y 顶锚不变", d.y, 0.0);
    let p = find_by_id(&r.root, "p", &doc).expect("p 在树");
    assert_close("vlr p.y 顶锚不变", p.y, 0.0);
}

/// ③ definite 高 slr 容器＝VRL-STACK 臂 2 域（不相交）：子 y=400−100=300 臂 2 值，
/// 本臂不入（height auto 门）。
#[test]
fn r4454_slr_chain_definite_container_arm2_domain() {
    let (doc, r) = compute(
        r#"<html style="writing-mode:sideways-lr"><body style="margin:0"><div id="c" style="height:400px"><div id="d" style="height:100px;width:50px"></div></div></body></html>"#,
    );
    let d = find_by_id(&r.root, "d", &doc).expect("d 在树");
    assert_close("definite 容器子 y（臂 2 底锚值恒等）", d.y, 300.0);
}

/// ④ 链上嵌套形：深层 auto 高 slr 容器同样 fill（chrome oracle nested 形
/// c=100×437、d.y=337=437−100，2026-12-05）→ 600 视口下 c fill 600、d.y=500。
#[test]
fn r4454_slr_chain_nested_auto_container_bottom_anchors() {
    let (doc, r) = compute(
        r#"<html style="writing-mode:sideways-lr"><body style="margin:0"><div id="c"><div id="d" style="height:100px;width:50px"></div></div></body></html>"#,
    );
    let c = find_by_id(&r.root, "c", &doc).expect("c 在树");
    assert_close("c h (fill 前提)", c.height, 600.0);
    let d = find_by_id(&r.root, "d", &doc).expect("d 在树");
    assert_close("嵌套 fill 容器子 y 底锚 (600-100)", d.y, 500.0);
}

/// ⑤ 正交边界出域：html slr＋body htb（principal 传播 root_cb_wm=htb）→ body
/// 子树 slr 容器不入链（extent junk 域），孙容器子 y 不动。chrome oracle
/// boundary 形：真边界下 slr 容器 shrink（m=100×100）、d.y=0 不底锚。
#[test]
fn r4454_slr_chain_boundary_subtree_excluded() {
    let (doc, r) = compute(
        r#"<html style="writing-mode:sideways-lr"><body style="margin:0;writing-mode:horizontal-tb"><div id="m" style="writing-mode:sideways-lr"><div id="d" style="height:100px;width:50px"></div></div></body></html>"#,
    );
    let d = find_by_id(&r.root, "d", &doc).expect("d 在树");
    assert_close("边界子树 slr 容器子 y 不动", d.y, 0.0);
}
