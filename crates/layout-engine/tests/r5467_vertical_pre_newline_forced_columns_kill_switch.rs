//! R5467 挂账⑥ kill-switch：`ZW_VERTICAL_FORCED_BREAK=0` 回退竖排 `\n` 强制断列
//! 消费臂——标记词静默丢弃，多行不定深 pre 塌缩单列延伸（病理签名：块轴 extent
//! 停留单列行高 20、inline 轴深度单列延伸 >100）。独立测试二进制（旗标 LazyLock
//! 进程级缓存，与正测隔离）。注意：`ZW_ORTHO_MEASURE` measure 臂与 extent 臂的
//! white-space 旗标传播不受本开关控制（属旗标接线非消费臂），off 态病理值由
//! 单列 IFC 自然产出。

use zero_layout_engine::LayoutEngine;
use zero_layout_engine::types::LayoutBox;

fn compute(html: &str) -> (f32, f32) {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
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
    let p = find_by_id(&r.root, "p", &doc).expect("竖排 pre p 在树");
    (p.width, p.height)
}

#[test]
fn kill_switch_restores_single_column_collapse() {
    // Rust 2024：set_var unsafe（进程级全局态）。
    unsafe {
        std::env::set_var("ZW_VERTICAL_FORCED_BREAK", "0");
    }
    let (w, h) = compute(
        r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;white-space:pre;margin:0;font-size:16px;line-height:1.25">line1
line2
line3</p></div></body></html>"#,
    );
    assert!(
        w < 30.0,
        "kill-switch off 应回退单列塌缩（extent 停留单列行高 20），实得 {w}"
    );
    assert!(
        h > 100.0,
        "kill-switch off 应残留单列 inline 轴延伸（三词连排 138 域），实得 {h}"
    );
}
