//! 刀k38394 kill-switch 回退锚（独立测试进程——`ZW_K38394_MIRROR=0` 时 extract
//! 不做 own-vertical-rl grid 行序镜像，行 x 回 k38391 LR 转置序 0/360 即为本刀
//! 前契约负证。进程内 set_var 与并行单测互踩（R3858 教训）——本文件仅此一测，
//! 独占进程环境。几何同 k38394_vertical_rl_grid_row_mirror.rs 主判例）。

use zero_layout_engine::types::LayoutBox;
use zero_layout_engine::{LayoutEngine, LayoutResult};
use zero_style_system::StyleSystem;

#[test]
fn kill_switch_restores_lr_row_order() {
    // Rust 2024：set_var 为 unsafe（进程全局可变）；OnceLock 首读前生效。
    unsafe { std::env::set_var("ZW_K38394_MIRROR", "0") };

    let css = ".grid { display: grid; grid-auto-columns: 20px; grid-auto-rows: 40px;\
               \x20 width: 400px; height: 300px; writing-mode: vertical-rl;\
               \x20 align-content: space-between; }";
    let html = format!(
        "<html><head><style>{css}</style></head>\
         <body><div class=\"grid\"><div></div><div></div></div></body></html>"
    );
    let doc = zero_dom::parse_html(&html);
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result: LayoutResult = engine.compute(&doc, &styles);

    fn find_by_tag<'a>(node: &'a LayoutBox, tag: &str, doc: &zero_dom::Document) -> Option<&'a LayoutBox> {
        let hit = node
            .node_id
            .and_then(|id| doc.get(id))
            .and_then(|n| match &n.kind {
                zero_dom::NodeKind::Element(e) => Some(e.local_name() == tag),
                _ => None,
            })
            .unwrap_or(false);
        if hit {
            return Some(node);
        }
        node.children.iter().find_map(|c| find_by_tag(c, tag, doc))
    }

    let grid = find_by_tag(&result.root, "div", &doc).expect("grid 盒");
    let xs: Vec<f32> = grid.children.iter().map(|c| c.x).collect();
    assert_eq!(
        xs,
        [0.0, 360.0],
        "kill-switch 关镜后行 x 回 LR 转置序（本刀前契约），实得 {xs:?}"
    );
}
