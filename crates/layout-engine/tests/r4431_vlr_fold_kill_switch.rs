//! R4431 kill-switch 回退锚（独立测试进程——`ZW_VRL_PAIR=0` 时 vlr 镜像折叠
//! 与 vrl/R4429 折叠、R4430 穿透链整体回退 raw Σ 口径：restack offset 回
//! taffy Σ 默认、容器宽回 layout.content_width。进程内 set_var 与并行单测互踩
//!（R3858 教训）——本文件仅此一测，独占进程环境）。
//!
//! 几何同 r4431_vlr_pair_fold.rs twin 判例。修复前签名（探针
//! /tmp/zw-p4431/probe-kill.log 取证）：p = raw Σ 72、d1.x 3（ml 直落）、
//! d2.x 46（Σ 链 38+8）。

use zero_layout_engine::{LayoutEngine, LayoutResult};

#[test]
fn kill_switch_restores_raw_vlr_sum() {
    // Rust 2024：set_var 为 unsafe（进程全局可变）；OnceLock 首读前生效。
    unsafe { std::env::set_var("ZW_VRL_PAIR", "0") };

    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-lr;margin:0"><div id="d1" style="width:30px;height:20px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:6px;background:#ddd"></div></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result: LayoutResult = engine.compute(&doc, &styles);

    fn walk<'a>(
        b: &'a zero_layout_engine::types::LayoutBox,
        id: &str,
        doc: &zero_dom::Document,
    ) -> Option<&'a zero_layout_engine::types::LayoutBox> {
        if b.node_id
            .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
        {
            return Some(b);
        }
        b.children.iter().find_map(|c| walk(c, id, doc))
    }
    let p = walk(&result.root, "p", &doc).expect("p 盒在树");
    let d1 = walk(&result.root, "d1", &doc).expect("d1 盒在树");
    let d2 = walk(&result.root, "d2", &doc).expect("d2 盒在树");
    assert!((p.width - 72.0).abs() <= 0.5, "kill p 应回 raw Σ 72，实得 {}", p.width);
    assert!((d1.x - 3.0).abs() <= 0.5, "kill d1.x 应回 3，实得 {}", d1.x);
    assert!((d2.x - 46.0).abs() <= 0.5, "kill d2.x 应回 Σ 链 46，实得 {}", d2.x);
}
