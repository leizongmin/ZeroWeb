//! R5471 kill-switch 回退锚（独立测试进程、单 test 串行——进程内 set_var
//! 与并行单测互踩，R3858/R5470 教训）。两修点各关一臂钉回退态实证值：
//! - `ZW_ORTHO_BLOCK_STF=0`（修①回退，每次现读 env）：htb 子域 % margin
//!   回 0 解析——003 element 回 fill 径 w=400 x=33、004 x=93；
//! - `ZW_ORTHO_REVERSE_EXTENT=0`（修②回退）：竖排子域 fit-content 约束
//!   消失——002 element 回自由值 h=575 w=0、005 回 h=1150 w=0。
//!
//! 两 key 交叉独立（实证：STF=0 不动 001/002/005/006、REVERSE=0 不动
//! 003/004/007/008），主态真值见 r5471_orthogonal_sizing.rs。
#[test]
fn kill_switch_restores_pre_r5471_arms() {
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

    // 修①回退态（STF 臂关）：htb 子 % margin 回 0、WPT 003/004 同构。
    unsafe { std::env::set_var("ZW_ORTHO_BLOCK_STF", "0") };
    let html003 = r#"<html><body><p>The test passes if it has the same visual effect as reference.</p><div id="container" style="background:cyan;border:solid thick;height:200px;width:500px;writing-mode:vertical-lr"><div id="element" style="background:magenta;font:50px/1 Ahem;margin:10%">XX X X X XX X X XX X XX</div></div></body></html>"#;
    let doc003: zero_dom::Document = zero_dom::parse_html(html003);
    let r003 = compute(html003);
    let (x3, _y3, w3, _h3) = rect_of(&doc003, "element", &r003);
    assert!(
        (x3 - 33.0).abs() < 0.5 && (w3 - 400.0).abs() < 0.5,
        "kill STF=0：003 element 回 w=400 x=33，实得 x={x3} w={w3}"
    );

    // 修②回退态（REVERSE 臂关）：竖排子约束消失，WPT 002/005 同构。
    unsafe { std::env::set_var("ZW_ORTHO_REVERSE_EXTENT", "0") };
    let html002 = r#"<html><body><p>The test passes if it has the same visual effect as reference.</p><div id="container" style="background:cyan;border:solid thick;height:200px;width:500px"><div id="element" style="background:magenta;font:25px/1 Ahem;margin:10%;writing-mode:vertical-rl">XX X X X XX X X XX X XX</div></div></body></html>"#;
    let doc002: zero_dom::Document = zero_dom::parse_html(html002);
    let r002 = compute(html002);
    let (_x2, _y2, _w2, h2) = rect_of(&doc002, "element", &r002);
    assert!(
        (h2 - 575.0).abs() < 0.5,
        "kill REVERSE=0：002 element 回自由值 h=575，实得 {h2}"
    );

    let html005 = r#"<html><body><p>The test passes if it has the same visual effect as reference.</p><div id="container" style="background:cyan;border:solid thick;height:500px;width:200px"><div id="element" style="background:magenta;font:50px/1 Ahem;margin:10%;writing-mode:vertical-lr">XX X X X XX X X XX X XX</div></div></body></html>"#;
    let doc005: zero_dom::Document = zero_dom::parse_html(html005);
    let r005 = compute(html005);
    let (_x5, _y5, _w5, h5) = rect_of(&doc005, "element", &r005);
    assert!(
        (h5 - 1150.0).abs() < 0.5,
        "kill REVERSE=0：005 element 回自由值 h=1150，实得 {h5}"
    );

    // 清理：恢复主态旗标（防同进程后续干扰；本 bin 单 test 无后续，防御性）。
    unsafe {
        std::env::remove_var("ZW_ORTHO_BLOCK_STF");
        std::env::remove_var("ZW_ORTHO_REVERSE_EXTENT");
    }
}
