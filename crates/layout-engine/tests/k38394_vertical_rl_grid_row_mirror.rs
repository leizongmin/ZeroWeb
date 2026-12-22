//! 刀k38394：own-vertical-rl grid 行序镜像回归钉（engine extract 域）。
//!
//! k38391 转置域内 taffy 行轴（转置帧 Y 槽＝物理 X）按 LR 语义分布（第一行落
//! 物理左缘），而 vertical-rl 块流右→左（css-writing-modes-3 §7.1）：engine
//! extract 对「父 htb＋自身 vertical-rl＋grid 容器＋definite width」把流内 item
//! x 镜像到内容盒对称位——margin box 镜像式 x' = cw − (x + w + mr) + ml（margin
//! 槽物理语义，零 margin 退化纯几何式）。域窄于 tree.rs grid_space_transpose：
//! definite width 门（auto/fit-content 容器 taffy 宽 junk，镜像会翻转下游 extent
//! 消费者的重建值——margin-auto-rl-001 4P→4F 归因后排除）。
//!
//! 钉值与 WPT css-grid alignment 分布族一致
//!（grid-align-content-distribution-vertical-rl：400 宽 2 行 40px
//! space-between 行 x 360/0、space-around 280/80——本刀前 0/360、80/280 LR 序）。
//!
//! https://drafts.csswg.org/css-writing-modes-3/#vertical-writing-mode
//! https://drafts.csswg.org/css-align-3/#propdef-align-content

use zero_layout_engine::LayoutEngine;
use zero_layout_engine::types::LayoutBox;
use zero_style_system::StyleSystem;

/// 按标签先序找盒（head 无布局盒自然 miss）。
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

/// 400×300 vertical-rl grid（auto 轨 40×20）＋ 2 item 自动占位（2 行 × 1 列），
/// 按 content 关键字断言流内 item 物理位 (x, y)（子坐标相对父内容盒）。
/// 行位 x 镜像（r1 右缘 360 / r2 左缘 0），列位 y 行内轴不翻。
fn assert_distribution(align: &str, expect: [(f32, f32); 2]) {
    let css = format!(
        ".grid {{ display: grid; grid-auto-columns: 20px; grid-auto-rows: 40px;\
         \x20 width: 400px; height: 300px; writing-mode: vertical-rl;\
         \x20 align-content: {align}; }}\
         \x20.grid div {{ margin: 0; }}"
    );
    let html = format!(
        "<html><head><style>{css}</style></head>\
         <body><div class=\"grid\"><div></div><div></div></div></body></html>"
    );
    let doc = zero_dom::parse_html(&html);
    let sheet = zero_css_parser::Parser::parse_stylesheet(&css);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let grid = find_by_tag(&result.root, "div", &doc).expect("grid 盒");
    assert_eq!(
        (grid.width, grid.height),
        (400.0, 300.0),
        "{align} 容器自身盒物理帧（k38391 转置域容器输出不交换）"
    );
    assert_eq!(grid.children.len(), 2, "{align} 流内 item 数");
    let actual: Vec<(f32, f32)> = grid.children.iter().map(|c| (c.x, c.y)).collect();
    for (i, expect) in expect.iter().enumerate() {
        assert_eq!(
            actual[i], *expect,
            "{align} item{i} 物理位 (x=块轴镜像, y=行内轴依序)，实得 {:?}",
            actual
        );
    }
}

/// space-between：LR 转置态行 x 0/360（刀前 LR 序），RL 镜像后 360/0
///（WPT grid-align-content-distribution-vertical-rl 同值域）。
#[test]
fn rl_row_order_mirrors_space_between() {
    assert_distribution("space-between", [(360.0, 0.0), (0.0, 0.0)]);
}

/// space-around：LR 转置态行 x 80/280，RL 镜像后 280/80。
#[test]
fn rl_row_order_mirrors_space_around() {
    assert_distribution("space-around", [(280.0, 0.0), (80.0, 0.0)]);
}

/// margin box 镜像：definite 宽 100px 行轨内 definite 尺寸 item（60×20）＋
/// 物理 margin-right 10px——RL 真值 margin box 右缘贴轨起点（右缘 100），
/// border box x = 100−(60+10) = 30；纯几何式误给 40（margin 槽仍挂物理右侧，
/// item 越出内容盒右缘——solo-b minimum-width-rl-002 90/80 归因同病）。
#[test]
fn margin_box_mirror_places_asymmetric_margin_item() {
    let css = ".grid { display: grid; grid-template-rows: 100px; grid-template-columns: 40px;\
               \x20 width: 140px; height: 60px; writing-mode: vertical-rl; }\
               \x20.item { width: 60px; height: 20px; margin-right: 10px; }";
    let html = "<html><head><style>{CSS}</style></head>\
                <body><div class=\"grid\"><div class=\"item\"></div></div></body></html>";
    let doc = zero_dom::parse_html(&html.replace("{CSS}", css));
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let grid = find_by_tag(&result.root, "div", &doc).expect("grid 盒");
    assert_eq!((grid.width, grid.height), (140.0, 60.0), "容器盒含 margin 不膨胀");
    let item = &grid.children[0];
    // 行轨 100px 落内容盒块起点：LR 转置态轨 [0,100]、item border [0,60]；
    // RL 镜像＝轨 [40,140]、margin box 右缘贴轨起点（右缘 140）：border box
    // x = 140 − (0+60+10) + 0 = 70（纯几何式误 80——margin 槽仍挂物理右侧，
    // item 越出内容盒右缘；solo-b minimum-width-rl-002 90/80 归因同病）。
    assert_eq!(
        item.x, 70.0,
        "margin box 镜像：x' = cw − (x+w+mr) + ml = 140−70+0，实得 {}",
        item.x
    );
    assert_eq!(item.width, 60.0, "item 尺寸不随镜像变化");
}

/// vertical-lr 对照：块流左→右，行序 LR 即物理序，镜像臂不得触发
///（门仅 VerticalRl）——行 x 保持 LR 转置序 0/360。
#[test]
fn vertical_lr_rows_keep_lr_order() {
    let css = ".grid { display: grid; grid-auto-columns: 20px; grid-auto-rows: 40px;\
               \x20 width: 400px; height: 300px; writing-mode: vertical-lr;\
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
    let result = engine.compute(&doc, &styles);
    let grid = find_by_tag(&result.root, "div", &doc).expect("grid 盒");
    let xs: Vec<f32> = grid.children.iter().map(|c| c.x).collect();
    assert_eq!(
        xs,
        [0.0, 360.0],
        "vertical-lr 行序不镜像（LR 转置序即物理序），实得 {xs:?}"
    );
}
