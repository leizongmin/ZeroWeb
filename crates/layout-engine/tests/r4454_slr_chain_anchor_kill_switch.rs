//! R4454 kill-switch 钉（独立测试 bin 防环境变量竞态）：`ZW_SLR_CHAIN_ANCHOR=0`
//! 时 slr 链上底锚臂关闭，子 y 保持顶锚。

use zero_layout_engine::LayoutEngine;

fn find_y(b: &zero_layout_engine::types::LayoutBox, id: &str, doc: &zero_dom::Document) -> Option<f32> {
    if b.node_id
        .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
    {
        return Some(b.y);
    }
    b.children.iter().find_map(|c| find_y(c, id, doc))
}

#[test]
fn r4454_slr_chain_anchor_kill_switch_off() {
    // SAFETY: 测试进程单线程初始化前设 env，kill-switch OnceLock 未读（先例 2¹⁰/2¹⁴/2¹⁵）。
    unsafe { std::env::set_var("ZW_SLR_CHAIN_ANCHOR", "0") };
    let doc = zero_dom::parse_html(
        r#"<html style="writing-mode:sideways-lr"><body style="margin:0"><div id="d" style="height:100px;width:100px"></div><p id="p"><img src="x.png" width="358" height="36" /></p></body></html>"#,
    );
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let dy = find_y(&r.root, "d", &doc).expect("d 在树");
    assert!((dy - 0.0).abs() < 0.5, "kill-switch 下 div.y 应顶锚 0: got {dy}");
    let py = find_y(&r.root, "p", &doc).expect("p 在树");
    assert!((py - 0.0).abs() < 0.5, "kill-switch 下 p.y 应顶锚 0: got {py}");
}
