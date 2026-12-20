//! R4430 kill-switch 回退锚（独立测试进程——`ZW_VRL_PAIR=0` 时 viv 穿透链整体
//! 回退 raw 口径：apply_inner 穿透臂跳过（q 宽回 R4429 前 Σ、margin 保 taffy
//! junk）、2¹⁵ 穿透贡献读算关（p extent 回 stale outer Σ）。进程内 set_var 与
//! 并行单测互踩（R3858 教训）——本文件仅此一测，独占进程环境）。
//!
//! R4440 追杀 `ZW_ORTHOG_SINGLE=0`：正交单子 restack（p 域）随本钉回退，保持
//! raw 病理签名纯净（先例 r5467_orthog_block_axis_margin_width 双杀）。
//!
//! 几何同 r4429_viv_collapse_through.rs baseline 判例（viv-nested 形态）。

use zero_layout_engine::{LayoutEngine, LayoutResult};

#[test]
fn kill_switch_restores_raw_nested_extent() {
    // Rust 2024：set_var 为 unsafe（进程全局可变）；OnceLock 首读前生效。
    unsafe { std::env::set_var("ZW_VRL_PAIR", "0") };
    unsafe { std::env::set_var("ZW_ORTHOG_SINGLE", "0") };

    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0"><div id="q" style="writing-mode:vertical-rl;margin:0"><div id="d1" style="width:30px;height:20px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:6px;background:#ddd"></div></div></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result: LayoutResult = engine.compute(&doc, &styles);

    fn walk<'a>(
        b: &'a zero_layout_engine::types::LayoutBox,
        id: &str,
        doc: &zero_dom::Document,
    ) -> Option<&'a zero_layout_engine::types::LayoutBox> {
        if b.node_id
            .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
        {
            return Some(b);
        }
        b.children.iter().find_map(|c| walk(c, id, doc))
    }
    let p = walk(&result.root, "p", &doc).expect("p 盒在树");
    let q = walk(&result.root, "q", &doc).expect("q 盒在树");
    let d1 = walk(&result.root, "d1", &doc).expect("d1 盒在树");
    // raw 回退态（探针 /tmp/zw-p4430/probe-kill.log 取证）：p = taffy stale q
    // outer Σ 67（q 58+3+6）、q = R4429 前 Σ 宽 72·x3、d1 局部 x 37（q 局部链
    // Σ 态）——修复前几何逐位。
    assert!((p.width - 67.0).abs() <= 0.5, "kill p 应回 raw Σ 67，实得 {}", p.width);
    assert!(
        (q.width - 72.0).abs() <= 0.5 && (q.x - 3.0).abs() <= 0.5,
        "kill q 应回 72·x3，实得 {}·x{}",
        q.width,
        q.x
    );
    assert!((d1.x - 37.0).abs() <= 0.5, "kill d1 局部 x 应回 37，实得 {}", d1.x);
}
