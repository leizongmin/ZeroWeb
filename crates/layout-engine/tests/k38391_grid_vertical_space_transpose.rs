//! 刀k38391：own-vertical-wm grid 容器（父横排物理帧）空间轴转置回归钉。
//!
//! 纯 taffy 层复现 css-grid alignment/ 垂直书写分布族：竖排容器 taffy grid
//! 内部按转置语义运行（行向量＝块轴落 taffy Y 槽＝物理 X），engine 对「自身
//! 竖排＋父横排」容器不做帧交换，容器空间槽此前仍按物理喂入——行轴自由空间
//! 吃物理高槽（grid-align-content-distribution-vertical-lr 第二行 offsetLeft
//! got 260 应 360＝300−40，space-around 首行 got 55 应 80＝220/4）。修复：
//! `grid_space_transpose` 旗置位时空间槽组整体转置、输出侧逆转置回物理帧
//! （容器自身盒恒物理帧，data-expected-width=400 断言面）。
//!
//! https://drafts.csswg.org/css-writing-modes-3/#vertical-writing-mode
//! https://drafts.csswg.org/css-align-3/#distribution

use taffy::prelude::*;

/// item 槽位 (x, y, width, height)。
type ItemBox = (f32, f32, f32, f32);
/// items 槽位表＋容器自身物理盒 (w, h)。
type LayoutResult = (Vec<ItemBox>, (f32, f32));

/// 物理 400×300 竖排容器（taffy 槽＝物理帧＋转置旗），4 item 2×2 显式占轨、
/// 子树转置帧尺寸（taffy 20×40＝物理 CSS 40×20 经 converter 交换）。
fn layout(align: Option<AlignContent>, transpose: bool) -> LayoutResult {
    let mut taffy: TaffyTree<()> = TaffyTree::new();
    let mk = |taffy: &mut TaffyTree<()>, row: i16, col: i16| {
        taffy
            .new_leaf(Style {
                grid_row: Line {
                    start: line(row),
                    end: line(row + 1),
                },
                grid_column: Line {
                    start: line(col),
                    end: line(col + 1),
                },
                size: Size {
                    width: length(20.0_f32),
                    height: length(40.0_f32),
                },
                ..Default::default()
            })
            .unwrap()
    };
    let kids: Vec<_> = [(1, 1), (1, 2), (2, 1), (2, 2)]
        .iter()
        .map(|&(r, c)| mk(&mut taffy, r, c))
        .collect();
    let root = taffy
        .new_with_children(
            Style {
                display: Display::Grid,
                grid_auto_columns: vec![length(20.0_f32)],
                grid_auto_rows: vec![length(40.0_f32)],
                size: Size {
                    width: length(400.0_f32),
                    height: length(300.0_f32),
                },
                align_content: align,
                vertical_writing_mode: true,
                grid_space_transpose: transpose,
                ..Default::default()
            },
            &kids,
        )
        .unwrap();
    taffy.compute_layout(root, Size::MAX_CONTENT).unwrap();
    let rl = taffy.layout(root).unwrap();
    let items = kids
        .iter()
        .map(|n| {
            let l = taffy.layout(*n).unwrap();
            (l.location.x, l.location.y, l.size.width, l.size.height)
        })
        .collect();
    (items, (rl.size.width, rl.size.height))
}

/// 竖排容器＋转置旗：行轴（块轴＝物理 X）自由空间按物理宽 400 分配
/// ——space-between 行 y（extract 后＝物理 offsetLeft）0/360、space-around
/// 80/280、space-evenly 100/260；列 y 0/280（行内轴吃物理高 300，justify
/// 未设时列依序 0/20——本钉 align 臂不改列）。item 尺寸不吞 distributed
/// gap（恒 20×40），容器自身盒恒物理帧 400×300。
#[test]
fn vertical_grid_space_transpose_distributes_rows_over_physical_width() {
    for (keyword, expect_row) in [
        (AlignContent::SPACE_BETWEEN, [0.0, 360.0]),
        (AlignContent::SPACE_AROUND, [80.0, 280.0]),
        (AlignContent::SPACE_EVENLY, [107.0, 253.0]),
    ] {
        let (items, root_box) = layout(Some(keyword), true);
        assert_eq!(root_box, (400.0, 300.0), "{keyword:?} 容器自身盒须回物理帧");
        // items 顺序 (row,col)：(1,1) (1,2) (2,1) (2,2)——行 y 按 1/2 两行分布，
        // 列 x 依序 0/20（taffy X＝物理 Y，行内轴未设分布）
        let expect = [
            (0.0, expect_row[0]),
            (20.0, expect_row[0]),
            (0.0, expect_row[1]),
            (20.0, expect_row[1]),
        ];
        for (i, item) in items.iter().enumerate() {
            let (x, y, w, h) = *item;
            assert_eq!(
                y, expect[i].1,
                "{keyword:?} item{i} 行 y（extract 后＝物理 offsetLeft）"
            );
            assert_eq!(x, expect[i].0, "{keyword:?} item{i} 列 x（taffy X＝物理 Y）");
            assert_eq!(w, 20.0, "{keyword:?} item{i} 宽（不得吞并 distributed gap）");
            assert_eq!(h, 40.0, "{keyword:?} item{i} 高");
        }
    }
}

/// 无旗对照（物理帧喂入、无转置＝修复前形态）：行轴吃物理高槽 300，
/// space-between 第二行 y=260——本断言钉住的是「旗关闭＝既有行为」边界，
/// 防旗被误全局置位扰动横排/已转置一致帧。
#[test]
fn no_transpose_flag_keeps_legacy_physical_frame() {
    let (items, root_box) = layout(Some(AlignContent::SPACE_BETWEEN), false);
    assert_eq!(root_box, (400.0, 300.0));
    assert_eq!(items[2].1, 260.0, "无旗＝300 空间分配（300−40）");
}

/// 横排容器控制臂：转置旗默认 false，htb grid 几何不受本刀影响
/// （2×40px 行、300px 容器 space-between → y 0/260 横排语义）。
#[test]
fn horizontal_grid_unaffected() {
    let mut taffy: TaffyTree<()> = TaffyTree::new();
    let mk = |taffy: &mut TaffyTree<()>, row: i16| {
        taffy
            .new_leaf(Style {
                grid_row: Line {
                    start: line(row),
                    end: line(row + 1),
                },
                ..Default::default()
            })
            .unwrap()
    };
    let (a, b) = (mk(&mut taffy, 1), mk(&mut taffy, 2));
    let root = taffy
        .new_with_children(
            Style {
                display: Display::Grid,
                grid_auto_rows: vec![length(40.0_f32)],
                size: Size {
                    width: length(300.0_f32),
                    height: length(300.0_f32),
                },
                align_content: Some(AlignContent::SPACE_BETWEEN),
                ..Default::default()
            },
            &[a, b],
        )
        .unwrap();
    taffy.compute_layout(root, Size::MAX_CONTENT).unwrap();
    let (ya, yb) = (taffy.layout(a).unwrap().location.y, taffy.layout(b).unwrap().location.y);
    assert_eq!((ya, yb), (0.0, 260.0));
}
