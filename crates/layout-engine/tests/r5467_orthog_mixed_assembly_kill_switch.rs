//! R5467 缺陷 2⁹ kill-switch 钉：`ZW_ORTHO_MIXED_ASSEMBLY=0` 回退 junk 深度现状——
//! 正交反向域原子子容器恢复 taffy 堆叠伪迹装配（p 80×70 双列病理签名）。
//!
//! 独立 bin：env 在测试进程启动前置位（家规 2⁸ kill 钉同型）。

use zero_layout_engine::{LayoutEngine, LayoutResult};

#[test]
fn kill_switch_restores_junk_depth_assembly() {
    unsafe { std::env::set_var("ZW_ORTHO_MIXED_ASSEMBLY", "0") };
    let html = r#"<html><body style="margin:0"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span style="display:inline-block;width:30px;height:70px;background:#eee"></span><img width="50" height="30"></p></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r: LayoutResult = engine.compute(&doc, &styles);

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
    let p = find_by_id(&r.root, "p", &doc).expect("p 在树");
    assert!(
        (p.width - 80.0).abs() < 1.0 && (p.height - 70.0).abs() < 1.0,
        "kill-switch 后应回退 junk 深度双列病理 80×70，实得 {}×{}",
        p.width,
        p.height
    );
}
