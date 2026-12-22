//! 刀k38389（勘形期历史标签 k38388）：grid content-distribution（space-between/around/evenly）分配空间
//! 不得计入 item 的 grid area 回归钉。
//!
//! 纯 taffy 层复现 grid-justify-content-distribution-001：2×20px 固定轨、
//! 300px 容器，修复前 in-flow item 的 grid area 以「尾线哨兵 offset」收边——
//! 分布关键字下哨兵携带下一轨对齐偏移，首轨区域吞并 distributed gap，
//! item 被拉伸（首 item width 280 应 20）。修复后 area 以跨过轨道自身
//! extent（offset+base_size）收边；normal/center 恒带整体平移，两式恒等。
//!
//! https://drafts.csswg.org/css-grid-1/#aligning-content
//! https://drafts.csswg.org/css-align-3/#distribution

use taffy::prelude::*;

/// 2 item 显式占轨（rows=false：列 1/2 同行；rows=true：行 1/2 同列——分布
/// 关键字须作用在有多轨的轴上），返回各自 (x, y, width, height)。
fn layout(justify: Option<AlignContent>, align: Option<AlignContent>, rows: bool) -> Vec<(f32, f32, f32, f32)> {
    let mut taffy: TaffyTree<()> = TaffyTree::new();
    let mk = |taffy: &mut TaffyTree<()>, col: i16, row: i16| {
        taffy
            .new_leaf(Style {
                grid_column: Line {
                    start: line(col),
                    end: line(col + 1),
                },
                grid_row: Line {
                    start: line(row),
                    end: line(row + 1),
                },
                ..Default::default()
            })
            .unwrap()
    };
    let (a, b) = if rows {
        (mk(&mut taffy, 1, 1), mk(&mut taffy, 1, 2))
    } else {
        (mk(&mut taffy, 1, 1), mk(&mut taffy, 2, 1))
    };
    let root = taffy
        .new_with_children(
            Style {
                display: Display::Grid,
                grid_auto_columns: vec![length(20.0_f32)],
                grid_auto_rows: vec![length(40.0_f32)],
                size: Size {
                    width: length(300.0_f32),
                    height: length(200.0_f32),
                },
                justify_content: justify,
                align_content: align,
                ..Default::default()
            },
            &[a, b],
        )
        .unwrap();
    taffy.compute_layout(root, Size::MAX_CONTENT).unwrap();
    [a, b]
        .iter()
        .map(|n| {
            let l = taffy.layout(*n).unwrap();
            (l.location.x, l.location.y, l.size.width, l.size.height)
        })
        .collect()
}

/// justify-content（列轴）：offset 0/280・65/215・87/193，宽恒 20
///（修复前首 item 宽 280/150/106）。
#[test]
fn justify_content_distribution_keeps_track_width() {
    for (keyword, expect_x) in [
        (AlignContent::SPACE_BETWEEN, [0.0, 280.0]),
        (AlignContent::SPACE_AROUND, [65.0, 215.0]),
        (AlignContent::SPACE_EVENLY, [87.0, 193.0]),
    ] {
        let items = layout(Some(keyword), None, false);
        for (i, expect) in expect_x.iter().enumerate() {
            let (x, y, w, h) = items[i];
            assert_eq!(x, *expect, "{keyword:?} item{i} x");
            assert_eq!(y, 0.0, "{keyword:?} item{i} y");
            assert_eq!(w, 20.0, "{keyword:?} item{i} width（不得吞并 distributed gap）");
            assert_eq!(h, 40.0, "{keyword:?} item{i} height");
        }
    }
}

/// align-content（行轴）镜像：2×40px 行、200px 容器 → y 0/160・30/130・40/120，
/// 高恒 40。
#[test]
fn align_content_distribution_keeps_track_height() {
    for (keyword, expect_y) in [
        (AlignContent::SPACE_BETWEEN, [0.0, 160.0]),
        (AlignContent::SPACE_AROUND, [30.0, 130.0]),
        (AlignContent::SPACE_EVENLY, [40.0, 120.0]),
    ] {
        let items = layout(None, Some(keyword), true);
        for (i, expect) in expect_y.iter().enumerate() {
            let (x, y, w, h) = items[i];
            assert_eq!(x, 0.0, "{keyword:?} item{i} x");
            assert_eq!(y, *expect, "{keyword:?} item{i} y");
            assert_eq!(w, 20.0, "{keyword:?} item{i} width");
            assert_eq!(h, 40.0, "{keyword:?} item{i} height（不得吞并 distributed gap）");
        }
    }
}

/// normal（无分布）控制臂：轨不生长、item 依序排布 0/20，宽 20。
#[test]
fn normal_alignment_keeps_sequential_positions() {
    let items = layout(None, None, false);
    assert_eq!(items[0], (0.0, 0.0, 20.0, 40.0));
    assert_eq!(items[1], (20.0, 0.0, 20.0, 40.0));
}
