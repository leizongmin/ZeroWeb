//! R5467 挂账⑤ 修复 kill-switch 钉：`ZW_ORTHO_REVERSE_EXTENT=0` 关闭 12.0 臂后，
//! width 块轴关键字域回落交换帧塌值（关键字域 arm 外无恢复路径，探针实得 0，
//! 以「显著小于 extent」为病理签名；taffy 内部值不精确锚定）。
//!
//! env 进程级单读域（R3858/R5152 教训）：独立测试 bin 置位后再 compute。

use zero_layout_engine::LayoutEngine;
use zero_layout_engine::types::LayoutBox;

fn compute_width(style: &str, text: &str) -> f32 {
    let html = format!(
        r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25;{}">{}</p></div></body></html>"#,
        style, text
    );
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    let doc2 = zero_dom::parse_html(&html);
    find_by_id(&r.root, "p", &doc2).expect("p 在树").width
}

fn find_by_id<'a>(b: &'a LayoutBox, id: &str, doc: &zero_dom::Document) -> Option<&'a LayoutBox> {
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

#[test]
fn kill_switch_reverts_fit_content_to_definite_arg() {
    // Rust 2024：set_var unsafe（进程级全局态）。
    unsafe {
        std::env::set_var("ZW_ORTHO_REVERSE_EXTENT", "0");
    }
    let w = compute_width("width:fit-content(100px)", "Hello World Example Text");
    assert!(
        w < 10.0,
        "kill-switch 下 fit-content(100px) 应回落交换帧塌值（显著小于 extent 20＝修复前病理域），实得 {}",
        w
    );
    let w = compute_width("width:min-content", "Hello World Example Text");
    assert!(
        w < 10.0,
        "kill-switch 下 min-content 应回落交换帧塌值（显著小于 extent 20＝修复前病理域），实得 {}",
        w
    );
}
