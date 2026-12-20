//! R4464 kill-switch：`ZW_VIV_SIZING=0` 回退旧链（锚定族整体关闭——R4429/R4438
//! 子锚、根锚、R5455 回退、本刀 restack/子锚回退全不进；根 extent 交 taffy 原生
//! viv restack 改写）。旧链签名（HEAD 码同形实测 dump-c135-kill/dump-head-kill
//! 2026-12-05）：根 w 0（无流内子 Σ=0）贴 x0、body 留 taffy LR 位（贴 content
//! 左缘 abs 0）、绿罩仅 11.5 视口解析（对未锚定 body 原点恰巧 427）。
//!
//! 独立 bin：env 须在任何引擎构造前置（同 r4457 工艺——cargo test 同 bin 并行
//! 测试共享进程 env，不能在分测试内置位）。
use zero_dom::Document;
use zero_layout_engine::{LayoutEngine, LayoutResult};

#[test]
fn r4464_kill_switch_restores_pre_anchor_chain() {
    // SAFETY: 测试进程专属 env，单线程 bin 内先于引擎构造设置。
    unsafe { std::env::set_var("ZW_VIV_SIZING", "0") };
    let html = r#"<html id="rt" style="writing-mode:vertical-rl"><body id="bd" style="margin:0"><div id="gn" style="position:absolute;right:273px;top:0;width:100px;height:100px;background:green"></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r: LayoutResult = engine.compute(&doc, &styles);

    let abs_x = |doc: &Document, id: &str, r: &LayoutResult| -> f32 {
        fn walk(b: &zero_layout_engine::types::LayoutBox, off_x: f32, doc: &Document, id: &str, out: &mut Option<f32>) {
            let ax = off_x + b.x;
            if out.is_none()
                && b.node_id
                    .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
            {
                *out = Some(ax);
            }
            let child_off = ax + b.padding_left + b.border_left;
            for c in &b.children {
                walk(c, child_off, doc, id, out);
            }
        }
        let mut out = None;
        walk(&r.root, 0.0, doc, id, &mut out);
        out.unwrap_or_else(|| panic!("box {id} 不在树"))
    };

    // 旧链：根 extent restack Σ 改写不锚右（x 留 taffy 0）、body 留 taffy 0、
    // 绿罩 11.5 only。
    assert!(
        (r.root.width - 0.0).abs() < 0.5,
        "kill 根 w {} != 0（taffy/restack Σ 保留，无流内子）",
        r.root.width
    );
    assert!((r.root.x.abs()) < 0.5, "kill 根 x {} != 0（无锚定）", r.root.x);
    assert!(
        (abs_x(&doc, "bd", &r) - 0.0).abs() < 0.5,
        "kill body abs x（taffy LR 位）"
    );
    assert!(
        (abs_x(&doc, "gn", &r) - 427.0).abs() < 0.5,
        "kill 绿罩 abs x（11.5 only）"
    );
}
