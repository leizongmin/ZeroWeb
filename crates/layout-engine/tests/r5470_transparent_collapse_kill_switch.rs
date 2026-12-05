//! R5470 kill-switch 回退锚（独立测试进程——`ZW_VM_EMPTY_COLLAPSE=0` 时透明
//! 形 gate 全 false（transparent_tail/has_transparent_any 短路、elig 全
//! false），全空角/透明尾回 R5469 前旧相邻对 Σ 模型：全空角 c 起缘不折、
//! extent 漏整对——r1 o w=46、c x=8 w=30、e2 x=38；透明尾加法尾——r6 o
//! w=105；透明中位 trailing 泄漏——r12 d x=19、o w=211。R5470 主态真值见
//! r5470_transparent_collapse_through.rs；进程内 set_var 与并行单测互踩，
//! R3858 教训——本文件仅此一测，独占进程环境）。
#[test]
fn kill_switch_restores_pre_transparent_sigma() {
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

    // 全空角（r5470 r1 同 DOM）：kill 态回旧 Σ——o w=46、c x=8 w=30（e2 整对
    // 漏 extent）、e2 x=38。
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:0"><div id="c" style="writing-mode:vertical-lr;margin:8px"><div id="e1" style="margin-left:5px;margin-right:30px"></div><div id="e2" style="margin-left:3px;margin-right:7px"></div></div></div></body></html>"#;
    let doc: zero_dom::Document = zero_dom::parse_html(html);
    let r = compute(html);
    let o = rect_of(&doc, "o", &r);
    assert!(
        (o.2 - 46.0).abs() < 0.5,
        "kill-switch=0 outer w 回旧 Σ 46，实得 {}",
        o.2
    );
    let c = rect_of(&doc, "c", &r);
    assert!(
        (c.0 - 8.0).abs() < 0.5 && (c.2 - 30.0).abs() < 0.5,
        "kill-switch=0 c x=8 w=30，实得 x={} w={}",
        c.0,
        c.2
    );
    let e2 = rect_of(&doc, "e2", &r);
    assert!(
        (e2.0 - 38.0).abs() < 0.5,
        "kill-switch=0 e2 x=38（旧偏移），实得 {}",
        e2.0
    );

    // 透明尾（r5470 r6 同 DOM）：kill 态加法尾——o w=105=5+100。
    let html2 = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:0"><div id="c" style="writing-mode:vertical-lr;margin-left:2px;margin-right:100px"><div id="e" style="margin-left:5px;margin-right:30px"></div></div></div></body></html>"#;
    let doc2: zero_dom::Document = zero_dom::parse_html(html2);
    let r2 = compute(html2);
    let o2 = rect_of(&doc2, "o", &r2);
    assert!(
        (o2.2 - 105.0).abs() < 0.5,
        "kill-switch=0 outer w 回加法尾 105，实得 {}",
        o2.2
    );

    // 透明中位（r5470 r12 同 DOM）：kill 态 trailing 泄漏——d x=19、o w=211。
    let html3 = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="writing-mode:vertical-lr;margin:8px"><div id="c" style="writing-mode:vertical-lr;margin:2px"><div id="e" style="margin-left:5px;margin-right:6px"></div></div><div id="d" style="width:200px;height:100px;background:#eee"></div></div></body></html>"#;
    let doc3: zero_dom::Document = zero_dom::parse_html(html3);
    let r3 = compute(html3);
    let d3 = rect_of(&doc3, "d", &r3);
    assert!(
        (d3.0 - 19.0).abs() < 0.5,
        "kill-switch=0 d x=19（trailing 泄漏），实得 {}",
        d3.0
    );
    let o3 = rect_of(&doc3, "o", &r3);
    assert!((o3.2 - 211.0).abs() < 0.5, "kill-switch=0 outer w=211，实得 {}", o3.2);
}
