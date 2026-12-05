//! R5469 kill-switch 回退锚（独立测试进程——`ZW_VM_EMPTY_COLLAPSE=0` 时塌穿
//! 资格子判定全 false，restack 回旧相邻对 Σ 模型：空盒 margin 对满额渲染两次
//! ——混合链 container w=232=32+200、d x=32；穿透 mid extent 216=32+200、
//! outer w=240=16+216+8。R5469 主态真值见 r5469_empty_collapse_through.rs；
//! 进程内 set_var 与并行单测互踩，R3858 教训——本文件仅此一测，独占进程环境）。
#[test]
fn kill_switch_restores_full_sigma_empty_child() {
    // Rust 2024：set_var 为 unsafe（进程全局可变）；OnceLock 首读前生效。
    unsafe { std::env::set_var("ZW_VM_EMPTY_COLLAPSE", "0") };

    fn compute(html: &str) -> zero_layout_engine::LayoutResult {
        let doc: zero_dom::Document = zero_dom::parse_html(html);
        let mut sys = zero_style_system::StyleSystem::new();
        sys.set_viewport(800.0_f64, 600.0);
        let styles = sys.compute_styles(&doc, &[]);
        let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
        engine.compute(&doc, &styles)
    }
    fn rect_of(doc: &zero_dom::Document, id: &str, r: &zero_layout_engine::LayoutResult) -> (f32, f32, f32, f32) {
        fn walk(
            b: &zero_layout_engine::types::LayoutBox,
            off_x: f32,
            off_y: f32,
            doc: &zero_dom::Document,
            id: &str,
            out: &mut Option<(f32, f32, f32, f32)>,
        ) {
            let ax = off_x + b.x;
            let ay = off_y + b.y;
            if out.is_none()
                && b.node_id
                    .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
            {
                *out = Some((ax, ay, b.width, b.height));
            }
            let cx = ax + b.padding_left + b.border_left;
            let cy = ay + b.padding_top + b.border_top;
            for c in &b.children {
                walk(c, cx, cy, doc, id, out);
            }
        }
        let mut out = None;
        walk(&r.root, 0.0, 0.0, doc, id, &mut out);
        out.unwrap_or_else(|| panic!("box {id} 不在树"))
    }

    // 混合链形态（r5468 mixed_chain_guard 同 DOM）：kill 态回旧 Σ 契约。
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="c" style="writing-mode:vertical-lr;margin:0"><div id="e" style="margin-left:16px;margin-right:16px"></div><div id="d" style="width:200px;height:100px;background:#eee"></div></div></body></html>"#;
    let doc: zero_dom::Document = zero_dom::parse_html(html);
    let r = compute(html);
    let c = rect_of(&doc, "c", &r);
    assert!(
        (c.2 - 232.0).abs() < 0.5,
        "kill-switch=0 container w 回满额 Σ 232，实得 {}",
        c.2
    );
    let d = rect_of(&doc, "d", &r);
    assert!((d.0 - 32.0).abs() < 0.5, "kill-switch=0 d x 回双渲染 32，实得 {}", d.0);

    // 穿透形态（r5468 transposed_through 同 DOM）：kill 态 mid extent 满额。
    let html2 = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:0"><div id="m" style="writing-mode:vertical-lr;margin:8px"><div id="e2" style="margin-left:16px;margin-right:16px"></div><div id="d2" style="width:200px;height:100px;background:#eee"></div></div></div></body></html>"#;
    let doc2: zero_dom::Document = zero_dom::parse_html(html2);
    let r2 = compute(html2);
    let m = rect_of(&doc2, "m", &r2);
    assert!(
        (m.2 - 216.0).abs() < 0.5,
        "kill-switch=0 mid extent 回满额 216，实得 {}",
        m.2
    );
    let d2 = rect_of(&doc2, "d2", &r2);
    assert!(
        (d2.0 - 32.0).abs() < 0.5,
        "kill-switch=0 d2 x 回双渲染 32，实得 {}",
        d2.0
    );
    let o = rect_of(&doc2, "o", &r2);
    assert!(
        (o.2 - 240.0).abs() < 0.5,
        "kill-switch=0 outer w 回 240（=16+216+8），实得 {}",
        o.2
    );
}
