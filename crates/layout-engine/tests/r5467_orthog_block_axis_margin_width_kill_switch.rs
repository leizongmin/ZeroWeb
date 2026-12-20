//! R5467 缺陷 2¹⁵ kill-switch 钉：`ZW_ORTHO_REVERSE_EXTENT=0` 关臂入口
//! （2¹⁰ 高写/2¹⁴ margin extent/2¹⁵ 块轴宽同门）→ 容器回 taffy 交换帧 junk。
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
fn kill_switch_restores_pre_arm_junk() {
    // SAFETY: 测试进程单线程初始化前设 env，kill-switch OnceLock 未读（先例 2¹⁰/2¹⁴）。
    // 2¹⁷ 域 2 fold（ZW_MIXED_EXTENT）同对象行内轴面——kill 集含之，隔离 2¹⁵ 臂贡献。
    // R4440 追杀 ZW_ORTHOG_SINGLE：正交单子 restack（p 域宽改写 Σ outer）同回退。
    // R5468 追杀 ZW_VM_MARGIN_INSIDE：竖排容器块轴 margin stay-inside 新层在场
    // 会把 junk 30 顶成 chrome 值 40（kid ml 10 入 extent）——本钉 raw 签名取证
    // 于该层落码前，追杀保持纯净（r4434_vlr_through_kill_switch 同例）。
    unsafe {
        std::env::set_var("ZW_ORTHO_REVERSE_EXTENT", "0");
        std::env::set_var("ZW_MIXED_EXTENT", "0");
        std::env::set_var("ZW_ORTHOG_SINGLE", "0");
        std::env::set_var("ZW_VM_MARGIN_INSIDE", "0");
    }
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="width:30px;height:20px;margin-left:10px;background:#eee"></div></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    // junk 签名 30×30（实测）：taffy 交换帧 junk 恰同盒宽 30（转置巧合），本钉证
    // 臂门出处（关臂后宽来自 taffy junk 非 2¹⁵ 写回）；区分性证据＝主钉与探针
    // 历史（修复前 ml-only junk 30 应 40）。
    assert!(
        (p.width - 30.0).abs() < 0.5 && (p.height - 30.0).abs() < 0.5,
        "kill 后应回 taffy junk 30×30，实得 {}x{}",
        p.width,
        p.height
    );
}
