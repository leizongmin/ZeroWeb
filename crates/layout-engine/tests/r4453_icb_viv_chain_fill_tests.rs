//! R4453：ICB 根链 viv 叶 fill——域 A/B/C/2¹⁶ fold 四臂是**正交边界链**
//! （htb 祖先下的 vertical 子树，R5467 oracle m1-m10 全形）的 chrome quirk 域；
//! principal 传播（R4450）/html 显式 vertical 的 ICB 根链无 htb→vertical 边界，
//! chrome 走 fill 正常语义（此前域 A 塌 0 波及 marker 案 li＝挂账残差）。
//!
//! oracle（chrome headless，/tmp/zw-p4443/oracle4453/，2026-12-05）：C1/C4 叶
//! fill 视口行内 extent（默认视口 780×437 实证＝内容无关 fill 目标）、C6 空
//! 叶 fill、C8 definite body 链 fill 600、C10 span 叶 fill、C11 definite 叶
//! 按列断折行 72×400（4 列，非域 C 单列）、C12 小 definite 子下 auto 容器
//! fill（fold 不收缩）；边界塌 0 仅 C3（m2 复测）复现＝域语义保留。
//!
//! 修码：orthog_mixed_block_extent/orthog_viv_block_extent 下穿
//! under_boundary 边界标志（根盒帧 = root_cb_wm 传播帧；边界 = 父帧 htb ∧
//! 子 style vertical），ICB 根链整域 bail（viv_leaves 2¹⁹ paint 集随臂同门）。
//! kill-switch 沿用 `ZW_MIXED_EXTENT=0` / `ZW_VIV_EXTENT=0`。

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

fn assert_h(label: &str, got: f32, want: f32) {
    assert!((got - want).abs() < 0.5, "{label}: got {got}, want {want}");
}

/// ① Q15 两层嵌套：inner 纯文本 auto 叶 fill ICB 行内 extent（修前域 A 塌 0）。
#[test]
fn r4453_icb_viv_nested_leaf_fills() {
    let (doc, r) = compute(
        r#"<html><body style="writing-mode:vertical-lr;margin:0"><div id="outer"><div id="inner">outside decimal</div></div></body></html>"#,
    );
    let inner = find_by_id(&r.root, "inner", &doc).expect("inner 在树");
    assert_h("inner h (ICB 行内 extent fill)", inner.height, 600.0);
    let outer = find_by_id(&r.root, "outer", &doc).expect("outer 在树");
    assert_h("outer h (fill 恒等)", outer.height, 600.0);
}

/// ② 一层叶同域（修前同塌 0）；span 元素子叶同 fill（修前域 B strut heal
/// 127.2 非 fill，C10 oracle）。
#[test]
fn r4453_icb_viv_span_leaf_fills() {
    let (doc, r) = compute(
        r#"<html><body style="writing-mode:vertical-lr;margin:0"><div id="outer"><div id="inner"><span>outside decimal</span></div></div></body></html>"#,
    );
    let inner = find_by_id(&r.root, "inner", &doc).expect("inner 在树");
    assert_h("span 叶 inner h (fill，非 strut)", inner.height, 600.0);
}

/// ③ C11：definite 叶按列断折行（chrome 72×400＝4 列，修前域 C 单列 heal
/// w=18）；容器块轴 shrink-to-fit Σ 列宽同 chrome。
#[test]
fn r4453_icb_viv_definite_leaf_wraps_columns() {
    let (doc, r) = compute(
        r#"<html><body style="writing-mode:vertical-lr;margin:0"><div id="outer"><div id="inner" style="height:400px">outside decimal outside decimal outside decimal outside decimal outside decimal outside decimal outside decimal outside decimal outside decimal outside decimal outside decimal outside decimal</div></div></body></html>"#,
    );
    let inner = find_by_id(&r.root, "inner", &doc).expect("inner 在树");
    assert_h("definite 叶 h", inner.height, 400.0);
    assert_h("definite 叶 w (4 列 Σ，非单列 heal)", inner.width, 72.0);
    let outer = find_by_id(&r.root, "outer", &doc).expect("outer 在树");
    assert_h("容器块轴 w (Σ 子列宽)", outer.width, 72.0);
}

/// ④ C12：小 definite 子下 auto 容器仍 fill（修前 2¹⁶ fold 收缩到 100，
/// chrome fill 视口 extent）。
#[test]
fn r4453_icb_viv_container_fill_with_small_definite_child() {
    let (doc, r) = compute(
        r#"<html><body style="writing-mode:vertical-lr;margin:0"><div id="outer"><div id="inner" style="height:100px">txt</div></div></body></html>"#,
    );
    let outer = find_by_id(&r.root, "outer", &doc).expect("outer 在树");
    assert_h("outer h (fill，fold 不收缩)", outer.height, 600.0);
    let inner = find_by_id(&r.root, "inner", &doc).expect("inner 在树");
    assert_h("definite 子 h 恒等", inner.height, 100.0);
}

/// ⑤ 边界链回归守卫（m2 形，oracle C3 复测）：正交边界下纯文本 auto 叶塌 0
/// 语义保留（域 A 深钉见 r5467_orthog_viv_leaf_extent）。
#[test]
fn r4453_boundary_chain_collapse_preserved() {
    let (doc, r) = compute(
        r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="background:#eee">文本内容测试</div></div></body></html>"#,
    );
    let d = find_by_id(&r.root, "d", &doc).expect("d 在树");
    assert_h("边界链叶 h (塌 0 语义)", d.height, 0.0);
    assert_h("边界链叶 w", d.width, 20.0);
    let p = find_by_id(&r.root, "p", &doc).expect("p 在树");
    assert_h("边界链容器 h 随叶塌 0", p.height, 0.0);
}
