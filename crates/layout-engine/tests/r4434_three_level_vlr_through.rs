//! R4434 钉：vlr 三级嵌套穿透链（R4433 vrl 递归读算的 vlr 镜像，CSS2 §8.3.1
//! collapse-through 逐级合并）。
//!
//! R4433 helper 递归只认 vrl 语义（起缘 = 首子 eff_mr 过 border-right 门、
//! 迄缘 = 末子 eff_ml 过 border-left＋auto 门）——vlr 容器链读算全错（探针
//! before：q76/r67·d1.x 3，应 58/58·0）。R4434：helper wm 感知 vlr 分支
//!（折叠对 = (prev.eff_mr, next.eff_ml)、起缘 = 物理 LEFT 首子 eff_ml 过
//! border-left 门、迄缘 = 物理 RIGHT 末子 eff_mr 过 border-right＋auto 门）
//! ＋ apply_inner viv 穿透臂 vlr 镜像（父须同向 vlr）＋ vlr cursor 链
//! through_first（offset[0] = −first_ml）＋ 2¹⁵ 臂 vlr 折叠/restack 镜像
//!（首子 border-box x = eff_ml，相邻推进 = box + fold(mr, ml)）。
//! oracle /tmp/zw-oracle4434/（2026-12-05 chrome 三案定谳，局部 x = 页位 −
//! 祖先 content 原点）：
//! - three-level-vlr（p>q>r 全 vlr margin 0，r 装 d1/d2 twins）：r eff 3/6
//!   双缘迁（R 58 = 72−fold 重叠 5−3−6）、Q 58·x3（eff_ml 3 留 p 内——正交
//!   域缘不入穿透）、P 67 = 3+58+6、R·D1 local 0、D2 local 38；
//! - q-own-vlr（q margin-left:12px;margin-right:7px）：中层 own 与迁出缘逐缘
//!   max 合并（eff 12/6 = max(12,3)/max(7,6)）——P 77 = 12+58+6、Q 58·x12；
//! - r-border-vlr（r border-right:3px）：迄缘 border 阻断（r eff_mr 0）——
//!   R 67 = content 64+border、Q 67（Σ 70−起 3−迄 0）、P 70 = 3+67+0。
//!
//! kill-switch 随 ZW_VRL_PAIR（r4434_vlr_through_kill_switch 独立进程钉）。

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
        r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-lr;margin:0"><div id="q" style="writing-mode:vertical-lr;{q_style}"><div id="r" style="writing-mode:vertical-lr;{r_style}">{TWINS}</div></div></div></body></html>"#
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

/// chrome oracle /tmp/zw-oracle4434/ 逐位断言（盒面 w/x 局部坐标，0.5 容差）。
fn assert_rect(r: &LayoutResult, doc: &Document, id: &str, w: f32, x: f32, label: &str) {
    let b = box_of(r, doc, id);
    assert!((b.width - w).abs() < 0.5, "{label} {id}.width 应 {w}，实得 {}", b.width);
    assert!((b.x - x).abs() < 0.5, "{label} {id}.x 应 {x}，实得 {}", b.x);
}

#[test]
fn vlr_three_level_nested_chain_merges_eff_transitively() {
    // three-level-vlr：R 58·local0、Q 58·x3、P 67、D1 0、D2 38。
    let (doc, r) = compute_body("margin:0", "margin:0");
    assert_rect(&r, &doc, "p", 67.0, 0.0, "three-level-vlr");
    assert_rect(&r, &doc, "q", 58.0, 3.0, "three-level-vlr");
    assert_rect(&r, &doc, "r", 58.0, 0.0, "three-level-vlr");
    assert_rect(&r, &doc, "d1", 30.0, 0.0, "three-level-vlr");
    assert_rect(&r, &doc, "d2", 20.0, 38.0, "three-level-vlr");
}

#[test]
fn vlr_middle_level_own_margins_merge_with_migrated_pair() {
    // q-own-vlr：中层 own 12/7 与迁出缘逐缘 max——P 77、Q 58·x12、R 58·local0。
    let (doc, r) = compute_body("margin-left:12px;margin-right:7px", "margin:0");
    assert_rect(&r, &doc, "p", 77.0, 0.0, "q-own-vlr");
    assert_rect(&r, &doc, "q", 58.0, 12.0, "q-own-vlr");
    assert_rect(&r, &doc, "r", 58.0, 0.0, "q-own-vlr");
    assert_rect(&r, &doc, "d1", 30.0, 0.0, "q-own-vlr");
    assert_rect(&r, &doc, "d2", 20.0, 38.0, "q-own-vlr");
}

#[test]
fn vlr_leaf_level_end_border_blocks_deepest_migration() {
    // r-border-vlr：r border-right 阻断迄缘——R 67·local0、Q 67·x3、P 70。
    let (doc, r) = compute_body("margin:0", "margin:0;border-right:3px solid #080");
    assert_rect(&r, &doc, "p", 70.0, 0.0, "r-border-vlr");
    assert_rect(&r, &doc, "q", 67.0, 3.0, "r-border-vlr");
    assert_rect(&r, &doc, "r", 67.0, 0.0, "r-border-vlr");
    assert_rect(&r, &doc, "d1", 30.0, 0.0, "r-border-vlr");
    assert_rect(&r, &doc, "d2", 20.0, 38.0, "r-border-vlr");
}
