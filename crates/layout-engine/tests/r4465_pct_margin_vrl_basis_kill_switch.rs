//! R4465 kill-switch：`ZW_VM_PCT_INLINE_BASE=0` 整链回退——taffy 百分比基臂不置位
//! （回 htb 宽基）且 postprocess pct-margin restack 闸同臂关闭（闸放开前提＝基已修）。
//!
//! 旧链签名（kill bin 实测 2026-12-05）：mt25 kid mt=200（25%×ICB 宽 800）、
//! kid rect (0,200)；pm004 形 outer w 349 junk、foo mt 97.2（基≈可用宽−边框）。
//!
//! 独立 bin：env 须在任何引擎构造前置（同 r4457/r4464 工艺——cargo test 同 bin
//! 并行测试共享进程 env，不能在分测试内置位；OnceLock 首读即冻结）。
use zero_dom::Document;
use zero_layout_engine::LayoutResult;

fn rect_of(doc: &Document, id: &str, r: &LayoutResult) -> (f32, f32, f32, f32) {
    fn walk(
        b: &zero_layout_engine::types::LayoutBox,
        off_x: f32,
        off_y: f32,
        doc: &Document,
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
        let child_off_x = ax + b.padding_left + b.border_left;
        let child_off_y = ay + b.padding_top + b.border_top;
        for c in &b.children {
            walk(c, child_off_x, child_off_y, doc, id, out);
        }
    }
    let mut out = None;
    walk(&r.root, 0.0, 0.0, doc, id, &mut out);
    out.unwrap_or_else(|| panic!("box {id} 不在树"))
}

#[test]
fn r4465_kill_inline_base_restores_width_basis() {
    // SAFETY: 测试进程专属 env，单线程 bin 内先于引擎构造设置。
    unsafe { std::env::set_var("ZW_VM_PCT_INLINE_BASE", "0") };

    // 旧基判定形：单探针（mt25）——25% 按 ICB 宽 800 解析为 200，kid 落 (0,200)。
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="height:160px;writing-mode:vertical-rl;background:#eee"><div id="k" style="width:50px;height:50px;background:blue;margin-top:25%"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    let r: LayoutResult = engine.compute(&doc, &styles);

    let kid = rect_of(&doc, "k", &r);
    assert!(
        (kid.0 - 0.0).abs() < 0.5 && (kid.1 - 200.0).abs() < 0.5,
        "kill 基 kid {:?} 应 (0,200)（旧 htb 宽基 25%×800）",
        kid
    );
}
