//! R4429 kill-switch 回退锚（独立测试进程——`ZW_VRL_PAIR=0` 时折叠链整体回退
//! 求和口径：apply_inner ZW_VRL_PAIR 臂跳过 restack，子位由
//! compute_vertical_block_flow Σ 链 + 宽改写 Σ 兜底；进程内 set_var 与并行单测
//! 互踩，R3858 教训——本文件仅此一测，独占进程环境）。
//!
//! 谱系与几何同 r4429_vrl_block_axis_margin_collapse.rs 主判例（69 案形态）。

use zero_layout_engine::{LayoutEngine, LayoutResult};

#[test]
fn kill_switch_restores_sum_extent() {
    // Rust 2024：set_var 为 unsafe（进程全局可变）；OnceLock 首读前生效。
    unsafe { std::env::set_var("ZW_VRL_PAIR", "0") };

    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0"><div id="d1" style="width:30px;height:20px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:6px;background:#ddd"></div></div></body></html>"#;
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
    // 求和口径回退态：P = Σ outer 72（2¹⁵ 折叠写回被 apply_inner Σ 兜底覆写）、
    // d1.x = 37（Σ 链 outer 34 + ml 3）——修复前几何逐位。
    assert!(
        (p.width - 72.0).abs() <= 0.5,
        "kill-switch=0 恢复求和 Σ 宽 72，实得 {}",
        p.width
    );
    assert!(
        (d1.x - 37.0).abs() <= 0.5,
        "kill-switch=0 恢复求和链 d1.x 37，实得 {}",
        d1.x
    );
}
