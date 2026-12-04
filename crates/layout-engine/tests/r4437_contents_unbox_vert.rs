//! R4437 钉：竖排容器 `display:contents` unbox——元素子树保留与根链 extent 归位。
//!
//! 历史病理（chrome oracle /tmp/zw-oracle4437/ 两案逐位实证）：R3848 VirtualBox
//! 臂在 `block_flow_contents_unbox_on` 竖排 early-return 域把元素型 contents 子建
//! 为无子匿名叶（new_leaf_with_context 不递归）→ 元素子树整体丢弃（内容丢失级）。
//! R4437 修复两轴：
//! 1. 谓词竖排扩展（env `ZW_CONTENTS_UNBOX_VERT`，default-on，`=0` 回丢弃病理）——
//!    案 a p vrl > c contents > d1/d2/d3：p 112 / c 无盒 / 77 / 34 / 6 chrome 逐位；
//!    kill 域 p 0 / c 0 / 全 MISSING（探针 /tmp/zw-p4437/probe-kill-unbox.log）。
//! 2. 根盒 extent 归位（normalize_vertical_root_extent，ZW_VIV_SIZING 同族门）——
//!    案 b html vrl > body contents > d1/d2：taffy 根 shrink 54 → 归位 780，
//!    R4429 根链折叠补偿 cursor 780 → d1 745/d2 721 chrome 逐位；
//!    ZW_VRL_PAIR=0 raw Σ 签名 d2 718（探针 /tmp/zw-p4437/probe-kill-pair.log）。
//!
//! chrome oracle 页 /tmp/zw-oracle4437/contents-{block,root}-vrl.html（案 b 脚本用
//! document.body rect + clientWidth 780 gutter 对齐）。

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

fn compute(body_html: &str, vw: f32) -> (Document, LayoutResult) {
    let html = format!(r#"<html><body style="margin:0">{body_html}</body></html>"#);
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(f64::from(vw), 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(vw, 600.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

fn assert_rect(b: Option<&LayoutBox>, w: f32, x: f32) {
    let b = b.expect("box present");
    assert!((b.width - w).abs() < 0.5, "width {} != {w}", b.width);
    assert!((b.x - x).abs() < 0.5, "x {} != {x}", b.x);
}

#[test]
fn vrl_container_contents_children_preserved_chrome_parity() {
    // 案 a：p vrl > c display:contents(margin 7/2) > d1/d2/d3（R4435 案 A 子集，
    // viewport 800）。
    let (doc, r) = compute(
        r#"<div id="p" style="writing-mode:vertical-rl;margin:0"><div id="c" style="display:contents;margin-left:7px;margin-right:2px"><div id="d1" style="writing-mode:vertical-rl;width:30px;height:40px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="width:40px;height:50px;margin-left:8px;margin-right:2px;background:#ddd"></div><div id="d3" style="writing-mode:vertical-rl;width:20px;height:30px;margin-left:6px;margin-right:4px;background:#ccc"></div></div></div>"#,
        800.0,
    );
    let f = |id| find_by_id(&r.root, id, &doc);
    // chrome：p 112（c 透明，首末子缘带 7/2 折叠进 Σ）；d1 77 / d2 34 / d3 6。
    assert_rect(f("p"), 112.0, 0.0);
    assert!(f("c").is_none(), "display:contents 生成无盒");
    assert_rect(f("d1"), 30.0, 77.0);
    assert_rect(f("d2"), 40.0, 34.0);
    assert_rect(f("d3"), 20.0, 6.0);
}

#[test]
fn vrl_root_auto_extent_normalized_contents_root_chain_fold() {
    // 案 b：html vrl overflow hidden > body display:contents > d1/d2（viewport 780
    // 对齐 chrome clientWidth 20px gutter）。
    let html = r#"<html style="writing-mode:vertical-rl;margin:0;overflow:hidden"><body style="display:contents;margin:0"><div id="d1" style="writing-mode:vertical-rl;width:30px;height:40px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="writing-mode:vertical-rl;width:20px;height:30px;margin-left:6px;margin-right:4px;background:#ccc"></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(780.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(780.0, 600.0);
    let r = engine.compute(&doc, &styles);
    let f = |id| find_by_id(&r.root, id, &doc);
    // 根盒 = html（R5498 转置域根元素即盒树根；html 无 id 属性，经 r.root 断言）。
    let root_tag = r.root.node_id.and_then(|nid| doc.get(nid)).and_then(|n| match &n.kind {
        zero_dom::NodeKind::Element(e) => Some(e.local_name().to_string()),
        _ => None,
    });
    assert_eq!(root_tag.as_deref(), Some("html"), "根盒 = html 元素");
    // 根盒 auto extent 归位 780（taffy shrink 54 病理）；R4429 根链折叠补偿：
    // d1 = 780−5−30 = 745，d2 = 721（gap 4 = fold(ml3, mr4)）chrome 逐位。
    assert!((r.root.width - 780.0).abs() < 0.5, "root width {} != 780", r.root.width);
    assert!(r.root.x.abs() < 0.5, "root x {} != 0", r.root.x);
    assert_rect(f("d1"), 30.0, 745.0);
    assert_rect(f("d2"), 20.0, 721.0);
}
