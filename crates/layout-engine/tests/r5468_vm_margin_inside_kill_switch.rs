//! R5468 kill-switch：`ZW_VM_MARGIN_INSIDE=0` 整臂回退——converter 不置位
//! `block_margins_stay_inside`，vrl 容器恢复 taffy 转置父子塌穿（旧径）。
//!
//! 旧链判定形（kill bin 实测 2026-12-05）：mlpx kid 的物理 margin-left:40px 塌穿
//! 上提 → body/outer 幻影 mt=40、整链下移——outer abs y=40（chrome 应 0）。
//! 独立 bin：env 须在任何引擎构造前置（同 r4457/r4464/r4465 工艺——cargo test
//! 同 bin 并行测试共享进程 env，OnceLock 首读即冻结）。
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
fn r5468_kill_inside_restores_transposed_collapse_phantom() {
    // SAFETY: 测试进程专属 env，单线程 bin 内先于引擎构造设置。
    unsafe { std::env::set_var("ZW_VM_MARGIN_INSIDE", "0") };

    // mlpx 同形（r5468 主钉案）：杀臂后 kid margin-left 40 重入塌穿链 →
    // outer 被幻影 mt=40 下移（abs y=40，chrome/主钉应为 0）。
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="height:160px;writing-mode:vertical-rl;background:#eee"><div id="k" style="width:50px;height:50px;background:blue;margin-left:40px"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    let r: LayoutResult = engine.compute(&doc, &styles);

    let outer = rect_of(&doc, "o", &r);
    assert!(
        (outer.1 - 40.0).abs() < 0.5,
        "杀臂 outer y {:?} 应 40（旧径幻影 mt=40 链移复现，证旗标确在阻断）",
        outer.1
    );
    let kid = rect_of(&doc, "k", &r);
    assert!(
        (kid.0 - 40.0).abs() < 0.5 && (kid.1 - 40.0).abs() < 0.5,
        "杀臂 kid {:?} 应 (40,40)（x 槽位通道不随本臂变、y 随幻影链移）",
        kid
    );
}
