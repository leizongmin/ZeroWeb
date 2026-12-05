//! R4434 kill-switch 回退锚（独立测试进程——`ZW_VRL_PAIR=0` 时 vlr 穿透/折叠
//! 整链回退 raw taffy 口径：helper 不被调用、apply_inner 穿透臂与 cursor 链
//! through_first 跳过。进程内 set_var 与并行单测互踩（R3858 教训）——本文件
//! 仅此一测，独占进程环境）。
//!
//! R4440 追杀 `ZW_ORTHOG_SINGLE=0`：正交单子 restack（p 域）随本钉回退，保持
//! raw 病理签名纯净（先例 r5467_orthog_block_axis_margin_width 双杀）。
//!
//! R5468 追杀 `ZW_VM_MARGIN_INSIDE=0`：竖排容器块轴 margin stay-inside 旗标
//!（转置塌穿幻影刀新层）随本钉回退——本钉 raw 签名取证于该层落码前，件 A 在
//! 场会改变 raw 兄弟 gap（Σ→max 塌穿）与容器 extent（三杀保持签名纯净）。
//!
//! 几何同 r4434_three_level_vlr_through.rs three-level-vlr 判例。kill 态签名
//!（探针 /tmp/zw-p4434/probe-kill.log 取证）：p 67（raw Σ 巧同修复态，靠
//! q/r/d 断面分辨）、q 81·x3、r 72·x3、d1.x 3、d2.x 46。

use zero_layout_engine::{LayoutEngine, LayoutResult};

#[test]
fn kill_switch_restores_raw_vlr_three_level_geometry() {
    // Rust 2024：set_var 为 unsafe（进程全局可变）；OnceLock 首读前生效。
    unsafe { std::env::set_var("ZW_VRL_PAIR", "0") };
    unsafe { std::env::set_var("ZW_ORTHOG_SINGLE", "0") };
    unsafe { std::env::set_var("ZW_VM_MARGIN_INSIDE", "0") };

    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-lr;margin:0"><div id="q" style="writing-mode:vertical-lr;margin:0"><div id="r" style="writing-mode:vertical-lr;margin:0"><div id="d1" style="width:30px;height:20px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:6px;background:#ddd"></div></div></div></div></body></html>"#;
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
    let r = walk(&result.root, "r", &doc).expect("r 盒在树");
    let d1 = walk(&result.root, "d1", &doc).expect("d1 盒在树");
    let d2 = walk(&result.root, "d2", &doc).expect("d2 盒在树");
    assert!((p.width - 67.0).abs() <= 0.5, "kill p 应回 raw Σ 67，实得 {}", p.width);
    assert!(
        (q.width - 81.0).abs() <= 0.5 && (q.x - 3.0).abs() <= 0.5,
        "kill q 应回 81·x3，实得 {}·x{}",
        q.width,
        q.x
    );
    assert!(
        (r.width - 72.0).abs() <= 0.5 && (r.x - 3.0).abs() <= 0.5,
        "kill r 应回 72·x3，实得 {}·x{}",
        r.width,
        r.x
    );
    assert!((d1.x - 3.0).abs() <= 0.5, "kill d1.x 应回 3，实得 {}", d1.x);
    assert!((d2.x - 46.0).abs() <= 0.5, "kill d2.x 应回 46，实得 {}", d2.x);
}
