//! R5467 缺陷 2¹¹ kill-switch 钉：`ZW_ORTHO_FRAG_MARGIN=0` 回退 fragment 边缘/
//! 字段旧口径——fragment y 停游标值、margin 字段 0.0，extent 停 30（行内轴
//! margin 三断链病理签名）。
//!
//! env 进程级单读域（R3858/R5152 教训）：开关在 `orthog_frag_margin`（LazyLock）
//! 读取，本 bin 独立进程内置位后再 compute；主钉（臂开）见
//! r5467_orthog_frag_margin.rs。

use zero_layout_engine::LayoutEngine;
use zero_layout_engine::types::LayoutBox;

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
fn kill_switch_reverts_frag_margin_to_border_box_extent() {
    // Rust 2024：set_var unsafe（进程级全局态）。
    unsafe {
        std::env::set_var("ZW_ORTHO_FRAG_MARGIN", "0");
    }
    let html = r#"<html><body style="margin:0"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><img width="50" height="30" style="margin:5px"></p></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 60.0).abs() < 0.5 && (p.height - 30.0).abs() < 0.5,
        "kill 下容器应 60×30（行内 extent 停 border box 口径＝修复前病理域），实得 {}x{}",
        p.width,
        p.height
    );
}
