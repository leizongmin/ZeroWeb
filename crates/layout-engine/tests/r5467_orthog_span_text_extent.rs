//! R5467 缺陷 2⁸ 钉：竖排容器 span 包裹纯文本的列断深度伪影。
//!
//! 病理（chrome headless oracle ≈20×140，2026-12-05 探针定谳，run.md
//! 2026-12-04T17:43 取证段）：span（display:Inline 叶盒，wm 竖排继承）有 taffy
//! 子盒 → 容器测量闭包不触发（无子盒的文本-only 容器走 R4437 双轴正确）且 2⁶
//! 原子高写门不中 → 容器 taffy 高槽吃到子帧转置物理宽（span 盒 strut 20）→
//! p content_height=20 作 stored IFC 列断深度 → 每词断列 3 列，Σ列宽 60 写宽
//! （p 60×20）。修 = orthog_reverse_extent_child 非原子 inline 子域无约束测深
//! 重测双轴（`viv_span_heal`）＋测量臂/5.4b 盒级同源（`viv_inline_leaf_extent`，
//! kill-switch `ZW_VIV_INLINE_LEAF_EXTENT=0`）。
//!
//! 修复后 p 20×157.6 与直排同文（20×158，R4437 既有域）同族；对 chrome oracle
//! ≈20×140 的残差属字体度量族挂账（直排 158 vs oracle 140 同差）。

use zero_layout_engine::{LayoutEngine, LayoutResult};

fn layout(inner: &str) -> (LayoutResult, zero_dom::Document) {
    let html = format!(r#"<html><body style="margin:0">{}</body>"#, inner);
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result: LayoutResult = engine.compute(&doc, &styles);
    (result, doc)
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

fn assert_size(b: &zero_layout_engine::types::LayoutBox, w: f32, h: f32, label: &str) {
    assert!(
        (b.width - w).abs() <= 1.0 && (b.height - h).abs() <= 1.0,
        "{label}: expect {w}×{h}, got {}×{}",
        b.width,
        b.height
    );
}

#[test]
fn span_wrapped_text_single_column() {
    // 2⁸ 主钉：span 包裹纯文本单列整深（修复前 60×20 三列伪影）。
    let (r, doc) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span>Hello World Example</span></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc).expect("p 在树");
    assert_size(p, 20.0, 157.6, "span-text p");
}

#[test]
fn direct_text_identity_guard() {
    // 直排对照（无 span，R4437 既有健康域）零扰动。
    let (r, doc) = layout(
        r#"<p id="q" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25">Hello World Example</p>"#,
    );
    let q = find_by_id(&r.root, "q", &doc).expect("q 在树");
    assert_size(q, 20.0, 158.0, "direct-text p");
}

#[test]
fn atomic_domain_untouched_guard() {
    // 2⁷ 域（span>img 原子子）恒等：容器走 2⁶ 原子高写口径，viv_span_heal 不触。
    let (r, doc) = layout(
        r#"<p id="s" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span><img width="50" height="30"></span></p>"#,
    );
    let s = find_by_id(&r.root, "s", &doc).expect("s 在树");
    assert_size(s, 50.0, 30.0, "span-img p");
}

#[test]
fn horizontal_identity_guard() {
    // 水平对照零扰动（本臂反向域限定，不触水平流）。
    let (r, doc) =
        layout(r#"<p id="t" style="margin:0;font-size:16px;line-height:1.25"><span>Hello World Example</span></p>"#);
    let t = find_by_id(&r.root, "t", &doc).expect("t 在树");
    assert_size(t, 800.0, 20.0, "hspan-text p");
}
