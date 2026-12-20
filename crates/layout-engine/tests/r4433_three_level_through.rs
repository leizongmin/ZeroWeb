//! R4433 钉：三级嵌套 viv 穿透链递归读算（CSS2 §8.3.1 collapse-through 逐级合并）。
//!
//! R4430 helper 单层读算把 viv 孙代当 raw leaf——taffy junk margin 配对直通
//! p extent（67/77/70，应 69/75/72）。R4433：竖排子容器递归取 (content
//! extent, eff 对)，本盒 Σ/折叠/分缘迁移/eff 合并全走子 eff 对；非竖排
//! （正交 htb）子维持 raw outer 既有行为。oracle /tmp/zw-oracle4433/
//!（2026-12-05 chrome 三案定谳，页位坐标；局部 x = 页位 − 祖先 content 原点）：
//! - three-level（p>q>r 全 vrl margin 0，r 装 d1/d2 twins）：r eff 5/8 逐级
//!   collapse 合并传播——R 56·local0（border-box = q content box）、Q 56、
//!   P 69 = q outer Σ（eff_ml 8 + 56 + eff_mr 5；p 在 htb 父下不穿透）、
//!   D1 local 26、D2 local 0；
//! - q-own（q margin-left:12px;margin-right:7px）：中层 own 与迁出缘逐缘
//!   max 合并（eff 12/7 = max(12,8)/max(7,5)）——P 75 = 12+56+7、Q 56·x12、
//!   R 56·local0、D1 26、D2 0；
//! - r-border（r border-left:3px）：迄缘 border 阻断（r eff_ml 0）——
//!   R 67 = content 64+border、Q 67（Σ 72 − 起 5 − 迄 0）、P 72、D1 local 34
//!   = 64−30、D2 local 8。
//!
//! kill-switch 随 ZW_VRL_PAIR（r4433_through_kill_switch 独立进程钉）。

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

const TWINS: &str = r#"<div id="d1" style="width:30px;height:20px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:6px;background:#ddd"></div>"#;

fn compute_body(q_style: &str, r_style: &str) -> (Document, LayoutResult) {
    let html = format!(
        r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0"><div id="q" style="writing-mode:vertical-rl;{q_style}"><div id="r" style="writing-mode:vertical-rl;{r_style}">{TWINS}</div></div></div></body></html>"#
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

/// chrome oracle /tmp/zw-oracle4433/ 逐位断言（盒面 w/x 局部坐标，0.5 容差）。
fn assert_rect(r: &LayoutResult, doc: &Document, id: &str, w: f32, x: f32, label: &str) {
    let b = box_of(r, doc, id);
    assert!((b.width - w).abs() < 0.5, "{label} {id}.width 应 {w}，实得 {}", b.width);
    assert!((b.x - x).abs() < 0.5, "{label} {id}.x 应 {x}，实得 {}", b.x);
}

#[test]
fn three_level_nested_chain_merges_eff_transitively() {
    // three-level：R 56·local0、Q 56·x8、P 69、D1 26、D2 0。
    let (doc, r) = compute_body("margin:0", "margin:0");
    assert_rect(&r, &doc, "p", 69.0, 0.0, "three-level");
    assert_rect(&r, &doc, "q", 56.0, 8.0, "three-level");
    assert_rect(&r, &doc, "r", 56.0, 0.0, "three-level");
    assert_rect(&r, &doc, "d1", 30.0, 26.0, "three-level");
    assert_rect(&r, &doc, "d2", 20.0, 0.0, "three-level");
}

#[test]
fn middle_level_own_margins_merge_with_migrated_pair() {
    // q-own：中层 own 12/7 与迁出缘逐缘 max——P 75、Q 56·x12、R 56·local0。
    let (doc, r) = compute_body("margin-left:12px;margin-right:7px", "margin:0");
    assert_rect(&r, &doc, "p", 75.0, 0.0, "q-own");
    assert_rect(&r, &doc, "q", 56.0, 12.0, "q-own");
    assert_rect(&r, &doc, "r", 56.0, 0.0, "q-own");
    assert_rect(&r, &doc, "d1", 30.0, 26.0, "q-own");
    assert_rect(&r, &doc, "d2", 20.0, 0.0, "q-own");
}

#[test]
fn leaf_level_end_border_blocks_deepest_migration() {
    // r-border：r border-left 阻断迄缘——R 67·local0、Q 67·x0、P 72、D1 34、D2 8。
    let (doc, r) = compute_body("margin:0", "margin:0;border-left:3px solid #080");
    assert_rect(&r, &doc, "p", 72.0, 0.0, "r-border");
    assert_rect(&r, &doc, "q", 67.0, 0.0, "r-border");
    assert_rect(&r, &doc, "r", 67.0, 0.0, "r-border");
    assert_rect(&r, &doc, "d1", 30.0, 34.0, "r-border");
    assert_rect(&r, &doc, "d2", 20.0, 8.0, "r-border");
}
