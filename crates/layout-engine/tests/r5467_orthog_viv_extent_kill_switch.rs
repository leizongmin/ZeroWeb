//! R5467 缺陷 2¹⁶ kill-switch 钉：`ZW_VIV_EXTENT=0` 关 viv extent 臂 → 内层单叶
//! 容器行内轴回 ICB junk 800（修复前病理签名），外层连锁塌 800。
//! 独立 bin：env 进程级单读域（R3858/R5152），set_var 须 unsafe（edition 2024）。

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
fn kill_switch_restores_icb_junk() {
    // SAFETY: 测试进程单线程初始化前设 env，kill-switch OnceLock 未读（先例 2¹⁰/2¹⁴/2¹⁵）。
    unsafe { std::env::set_var("ZW_VIV_EXTENT", "0") };
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="inner" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="width:30px;height:20px;background:#eee"></div></div></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    let inner = find_by_id(&r.root, "inner", &doc).expect("内层在树");
    // junk 签名 800（探针实证病理值＝ICB 高）：区分性签名（非同值巧合域），
    // 直接钉住病理回收口径。
    assert!(
        (inner.height - 800.0).abs() < 0.5,
        "kill 后内层应回 ICB junk 800，实得 {}",
        inner.height
    );
}
