//! R4465 kill-switch：`ZW_VM_PCT_RESTACK=0` 单独回退 restack 闸（基臂保持 on）——
//! 区分两臂贡献的归因开关：margin/padding 百分比仍按 §7.2 物理高解析，但
//! pct-margin 容器整容器跳过 postprocess restack（多子与 R4440 正交单子臂均不进），
//! 容器 extent/列序滞留 taffy 值。
//!
//! 值源：kill bin 同形 DOM 实测（layout-dump ZW_VM_PCT_RESTACK=0 2026-12-05）。
//! 独立 bin：env 须在任何引擎构造前置（同 r4457/r4464 工艺）。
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
fn r4465_kill_restack_keeps_basis_fixes_taffy_geometry() {
    // SAFETY: 测试进程专属 env，单线程 bin 内先于引擎构造设置。
    unsafe { std::env::set_var("ZW_VM_PCT_RESTACK", "0") };

    // percent-margin-vrl-004 同形（body UA margin 8 + p 16 塌穿链）：基臂 on →
    // foo/bar margin 值已按物理高解（20/89），但 restack 跳过 → outer extent 滞
    // taffy（w 156 非 restack Σ 206）、列序滞 taffy LTR 位（foo x 61 / bar x 111，
    // chrome/restack 后为 RTL 镜像 111/61）。
    let html = r#"<html><body>
<p>Test passes if there are 2 <strong>identical</strong> blue rectangles.</p>
<div id="outer" style="background-color:blue;border-top:3px solid blue;border-right:3px solid blue;border-bottom:2px solid blue;border-left:3px solid blue;height:160px;writing-mode:vertical-rl"><div id="foo" style="background-color:yellow;height:50px;width:50px;margin-bottom:0%;margin-left:0%;margin-right:31.25%;margin-top:12.5%"></div><div id="bar" style="background-color:yellow;height:50px;width:50px;margin-bottom:0%;margin-left:31.25%;margin-right:0%;margin-top:55.625%"></div></div>
</body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    let r: LayoutResult = engine.compute(&doc, &styles);

    let foo = rect_of(&doc, "foo", &r);
    let bar = rect_of(&doc, "bar", &r);
    assert!(
        (foo.0 - 61.0).abs() < 0.5 && (bar.0 - 111.0).abs() < 0.5,
        "kill restack 列序滞 taffy LTR 位（foo {} / bar {}，非 restack RTL 111/61）",
        foo.0,
        bar.0
    );
    // margin 值语义由基臂负责，不受本开关影响：foo abs y 73 = 50(body)+3(border)+mt 20。
    assert!(
        (foo.1 - 73.0).abs() < 0.5,
        "kill restack foo y {} 应 73（mt 12.5%×160=20，基臂仍 on）",
        foo.1
    );
    // outer extent 滞 taffy 156（restack Σ 写回被跳过）——经子列位差间接钳定：
    // chrome 形应为 foo 右列（x 111>61 foo>bar 互换）；此断言防 kill 域静默漂移。
    assert!(
        foo.0 < bar.0,
        "kill restack foo.x {} 应 < bar.x {}（taffy LTR 序保持）",
        foo.0,
        bar.0
    );
}
