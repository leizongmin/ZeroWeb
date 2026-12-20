//! multicol.rs 多列布局回归测试（从 multicol.rs 抽出，保持 2000 行约束）。

use super::*;

// R5141 拆分后部分被测函数迁入子模块（`use super::*` 不穿透私有 use 导入）。
use super::assign::assign_children_to_columns_with_breaking;
use super::assign::constrain_subtree_width;
use super::assign::rebalance_wrap_last_row;
use super::info::{compute_column_count, compute_single_column_width, length_to_px};

/// R904：em 单位按 element font-size 解析（非 root 16）。column-width:2em 在
/// font-size 20px 容器内 = 40px（旧实现误为 32px = 2×16）。
#[test]
fn test_length_to_px_em_uses_element_font_size() {
    use zero_css_parser::values::LengthValue;
    // 2em @ font-size 20px → 40px（非 32px）。
    assert!(
        (length_to_px(&LengthValue::Em(2.0), 800.0, 20.0) - 40.0).abs() < 0.01,
        "em must resolve against element font-size (2em@20px=40), not root 16"
    );
    // 1em @ font-size 16px（默认）→ 16px（不变，零回归）。
    assert!((length_to_px(&LengthValue::Em(1.0), 800.0, 16.0) - 16.0).abs() < 0.01);
    // Px/Percentage 不受 font_size_px 影响。
    assert!((length_to_px(&LengthValue::Px(50.0), 800.0, 20.0) - 50.0).abs() < 0.01);
    assert!((length_to_px(&LengthValue::Percentage(10.0), 800.0, 20.0) - 80.0).abs() < 0.01);
}

#[test]
fn r3633_compute_column_info_resolves_residual_font_size_for_gap() {
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Em(2.0);
    style.column_count = ColumnCountComputedValue::Number(2);
    style.column_gap = LengthValue::Em(1.0);

    let info = compute_column_info(&style, 300.0).expect("column info");

    assert!(
        (info.gap - 32.0).abs() < 0.01,
        "column-gap:1em should resolve against font-size:2em=32px, got {}",
        info.gap
    );
    assert!(
        (info.column_width - 134.0).abs() < 0.01,
        "two columns in 300px with 32px gap should be 134px each, got {}",
        info.column_width
    );
}

#[test]
fn test_compute_column_count_basic() {
    // 800px 容器, 200px 最小列宽, 0 gap → 4 列
    assert_eq!(compute_column_count(800.0, 200.0, 0.0), 4);
}

#[test]
fn test_compute_column_count_with_gap() {
    // 800px 容器, 200px 最小列宽, 20px gap
    // n <= (800 + 20) / (200 + 20) = 820 / 220 = 3.72 → 3
    assert_eq!(compute_column_count(800.0, 200.0, 20.0), 3);
}

#[test]
fn test_compute_single_column_width() {
    // 800px / 3 列, 20px gap
    // total_gap = 2 * 20 = 40
    // column_width = (800 - 40) / 3 = 253.33
    let w = compute_single_column_width(800.0, 3, 20.0);
    assert!((w - 253.333).abs() < 1.0);
}

#[test]
fn test_assign_children_balanced_sequential() {
    // 5 children, each 100px high, 3 columns
    // Total = 500, target = 166.67
    // Sequential:
    // child0(100): col0=100 < 166.67 → col0=[0]
    // child1(100): col0=200 >= 166.67 → col1=[1]
    // child2(100): col1=100 < 166.67 → col1=[1,2]
    // Wait, col1=100+100=200 >= 166.67, so child2 goes to col1
    // Actually: child1 in col1, child2: col1=100 < 166.67 → col1=[1,2]
    // No: after child1 fills col1 to 100, child2: col1=100 < 166.67, so add child2.
    // col1 now = 200 >= 166.67
    // child3: col1=200 >= 166.67 → col2=[3]
    // child4: col2=100 < 166.67 → col2=[3,4]
    let children = vec![(0, 100.0), (1, 100.0), (2, 100.0), (3, 100.0), (4, 100.0)];
    let cols = assign_children_to_columns_balanced(&children, 3, &[false; 5], &[false; 5], &[], &[], &[], 0.0);
    assert_eq!(cols.len(), 3);
    assert_eq!(cols[0].len(), 2); // [0, 1]
    assert_eq!(cols[1].len(), 2); // [2, 3]
    assert_eq!(cols[2].len(), 1); // [4]
}

#[test]
fn test_assign_children_balanced_uneven() {
    // 3 children: 200, 100, 200; 2 columns
    // Total = 500, target = 250
    // child0(200): col0=200 < 250 → col0=[0]
    // child1(100): col0=300 >= 250 → col1=[1]
    // child2(200): col1=100 < 250 → col1=[1,2]
    // Wait: child1(100): col0=200 < 250, so it's added to col0! col0=[0,1], height=300
    // child2(200): 300 >= 250 → col1=[2], height=200
    let children = vec![(0, 200.0), (1, 100.0), (2, 200.0)];
    let cols = assign_children_to_columns_balanced(&children, 2, &[false; 5], &[false; 5], &[], &[], &[], 0.0);
    assert_eq!(cols.len(), 2);
    assert_eq!(cols[0].len(), 2); // [0, 1]
    assert_eq!(cols[1].len(), 1); // [2]
}

#[test]
fn test_assign_children_balanced_equal() {
    // 4 children, each 100px high, 2 columns
    // Total = 400, target = 200
    // child0(100): col0=100 < 200 → col0=[0]
    // child1(100): col0=200 >= 200 → col1=[1]
    // Wait: 100 < 200, so child1 is added! col0=[0,1], h=200
    // child2(100): 200 >= 200 → col1=[2], h=100
    // child3(100): 100 < 200 → col1=[2,3], h=200
    let children = vec![(0, 100.0), (1, 100.0), (2, 100.0), (3, 100.0)];
    let cols = assign_children_to_columns_balanced(&children, 2, &[false; 5], &[false; 5], &[], &[], &[], 0.0);
    assert_eq!(cols.len(), 2);
    assert_eq!(cols[0].len(), 2); // [0, 1]
    assert_eq!(cols[1].len(), 2); // [2, 3]
}

/// R1037：balance-mode column-breaking 对 explicit-height 子元素跨列拆分。
/// 单个 200px explicit 子 + 2 列 → target=100，child>target → 拆 2 片各 100px。
#[test]
fn test_assign_children_balanced_explicit_height_breaks() {
    let children = vec![(0, 200.0)];
    let cols = assign_children_to_columns_balanced(&children, 2, &[false; 1], &[false; 1], &[true], &[], &[], 0.0);
    assert_eq!(cols.len(), 2);
    assert_eq!(cols[0].len(), 1);
    assert_eq!(cols[0][0].fragment_y_offset, 0.0);
    assert!((cols[0][0].visual_height - 100.0).abs() < 0.01);
    assert_eq!(cols[1].len(), 1);
    assert!((cols[1][0].fragment_y_offset - 100.0).abs() < 0.01);
}

/// R1037：auto-height（非 explicit）子元素不拆分（CSS Fragmentation monolithic）。
/// 同 200px 子但 explicit_height=[false] → 整体留 col0，col1 空。
#[test]
fn test_assign_children_balanced_auto_height_no_break() {
    let children = vec![(0, 200.0)];
    let cols = assign_children_to_columns_balanced(&children, 2, &[false; 1], &[false; 1], &[false], &[], &[], 0.0);
    assert_eq!(cols.len(), 2);
    assert_eq!(cols[0].len(), 1); // 整体留 col0
    assert!((cols[0][0].visual_height - 200.0).abs() < 0.01);
    assert_eq!(cols[1].len(), 0); // col1 空，未拆分
}

/// R4509：平衡列高不可分约束下限——100px 不可分子（break-inside:avoid /
/// contain:size monolithic，height 信息在 layout_multicol 处折算成 min_target），
/// 4 列 target 由 25 抬到 100 → 子整体留 col0 不拆（balance-break-avoidance-000）。
#[test]
fn test_assign_children_balanced_unbreakable_floor() {
    let children = vec![(0, 100.0)];
    // min_target=100（下限 = 最高不可分子）→ target=max(25,100)=100 → 不拆
    let cols = assign_children_to_columns_balanced(&children, 4, &[false; 1], &[false; 1], &[true], &[], &[], 100.0);
    assert_eq!(cols[0].len(), 1);
    assert!((cols[0][0].visual_height - 100.0).abs() < 0.01);
    assert!(cols[1].is_empty() && cols[2].is_empty() && cols[3].is_empty());
}

/// R4509：avoid 粘连 run——break-after:avoid 禁断两子间列断点，run 和 100 抬高
/// target（=100）→ 两子同列（balance-break-avoidance-001）。
#[test]
fn test_assign_children_balanced_avoid_glued_run() {
    let children = vec![(0, 50.0), (1, 50.0)];
    // min_target=100（run {0,1} 不可分）→ child0 col0(50)，child1 50<100 → 同列
    let cols =
        assign_children_to_columns_balanced(&children, 4, &[false; 2], &[false; 2], &[true, true], &[], &[], 100.0);
    assert_eq!(cols[0].len(), 2);
    assert!(cols[1].is_empty() && cols[2].is_empty() && cols[3].is_empty());
}

/// 自动高度的 balance 多列没有固定列高，内容不得生成容器右侧的溢出列。
#[test]
fn test_auto_height_balanced_multicol_does_not_create_overflow_columns() {
    let mut doc = zero_dom::Document::new();
    let container_id = doc.create_element("div");
    let mut style = ComputedStyle::default();
    style.column_count = ColumnCountComputedValue::Number(3);
    style.column_gap = LengthValue::Px(10.0);
    let styles = HashMap::from([(container_id, style)]);
    let mut container = LayoutBox {
        node_id: Some(container_id),
        content_width: 320.0,
        content_height: 100.0,
        children: (0..5)
            .map(|_| LayoutBox {
                width: 100.0,
                content_width: 100.0,
                height: 100.0,
                content_height: 100.0,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let info = compute_column_info(styles.get(&container_id).unwrap(), container.content_width).unwrap();

    layout_multicol(&mut container, &info, &styles, false, None, &doc);

    assert!(
        container
            .children
            .iter()
            .flat_map(|child| &child.column_span_offsets)
            .all(|(_, _, col_x, col_w, _, _)| { col_x + col_w <= container.content_width + 0.01 }),
        "height:auto balance must use only the configured columns"
    );
}

/// balance + height:auto 的容器高度应为最高列，供外层块盒继续排布后续内容。
#[test]
fn test_auto_height_balanced_multicol_uses_tallest_column_height() {
    let mut doc = zero_dom::Document::new();
    let container_id = doc.create_element("div");
    let mut style = ComputedStyle::default();
    style.column_count = ColumnCountComputedValue::Number(3);
    let styles = HashMap::from([(container_id, style)]);
    let mut container = LayoutBox {
        node_id: Some(container_id),
        content_width: 300.0,
        content_height: 100.0,
        height: 100.0,
        children: (0..5)
            .map(|_| LayoutBox {
                width: 100.0,
                content_width: 100.0,
                height: 100.0,
                content_height: 100.0,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let info = compute_column_info(styles.get(&container_id).unwrap(), container.content_width).unwrap();

    layout_multicol(&mut container, &info, &styles, false, None, &doc);

    assert!(
        (container.content_height - 200.0).abs() < 0.01,
        "height={}",
        container.content_height
    );
    assert!((container.height - 200.0).abs() < 0.01, "height={}", container.height);
}

#[test]
fn test_assign_children_with_breaking() {
    // 4 children, each 100px high, 3 columns, 150px height limit
    // child0(100): col0=100 → col0=[0]
    // child1(100): col0=200 > 150, move to col1 → col1=[1]
    // child2(100): col1=200 > 150, move to col2 → col2=[2]
    // child3(100): col2=200 > 150, no more cols, stays → col2=[2,3]
    let children = vec![(0, 100.0), (1, 100.0), (2, 100.0), (3, 100.0)];
    let cols =
        assign_children_to_columns_with_breaking(&children, 3, 150.0, &[false; 4], &[false; 4], &[], &[], &[], false);
    assert_eq!(cols.len(), 3);
    assert_eq!(cols[0].len(), 1);
    assert_eq!(cols[1].len(), 1);
    assert_eq!(cols[2].len(), 2); // last 2 overflow into col2
}

#[test]
fn test_assign_children_with_breaking_oversized() {
    // Single child larger than column height — stays in current column
    let children = vec![(0, 300.0)];
    let cols =
        assign_children_to_columns_with_breaking(&children, 3, 100.0, &[false; 4], &[false; 4], &[], &[], &[], false);
    assert_eq!(cols.len(), 3);
    assert_eq!(cols[0].len(), 1); // oversized child stays in first column
}

#[test]
fn test_assign_children_with_breaking_single_col_oversized_no_panic() {
    // 回归：col_count=1（column-count:1 或计算为单列）+ column-fill:auto + 明确高度 +
    // oversized 子元素后跟另一个子元素。修复前 line 378 无守卫 current_col+=1 越界，
    // 使后续子元素 columns[current_col].push 在 line 350 panic（index OOB, len 1 idx 1）。
    // 修复后：单列时 oversized 内容 clip 到唯一列，后续子元素也落入唯一列，无 panic。
    let children = vec![(0, 300.0), (1, 50.0)];
    let cols =
        assign_children_to_columns_with_breaking(&children, 1, 100.0, &[false; 4], &[false; 4], &[], &[], &[], false);
    assert_eq!(cols.len(), 1);
    // 两子元素都分配到唯一列（clip），不应 panic
    assert!(cols[0].iter().any(|f| f.child_idx == 0));
    assert!(cols[0].iter().any(|f| f.child_idx == 1));
}

/// R1074：inline 方向列溢出定位。definite 高度 multicol 内容超 col_count×列高时，
/// 额外 column box 应在 inline 方向（向右）溢出，而非堆到下方行。`position_multicol_children`
/// 传 row_height=0.0 时，col_idx ≥ col_count 的溢出列 col_x 单调递增（col_idx×(col_w+gap)），
/// 落到容器右外侧；同 y_base 单行。对应 multicol-span-all-children-height-002（block2 4 列：
/// 2 in-article + 2 右溢出）匹配 chromium（z_vs_chr 3.99%→0.29%）。
#[test]
fn test_position_multicol_inline_overflow_row_height_zero() {
    use crate::types::LayoutBox;
    // 2 列 × 列宽 100 + gap 10；单个超高子元素被 multirow assign 拆成 4 片（4 列）。
    let info = ColumnInfo {
        count: 2,
        column_width: 100.0,
        gap: 10.0,
        sequential_fill: false,
    };
    let mut container = LayoutBox::default();
    container.content_width = 210.0;
    container.children = vec![LayoutBox::default()];
    // 4 列每列一片（child 0 的 4 个 50px 片段），模拟 multirow assign 输出。
    let assignments: Vec<Vec<ColumnFragment>> = (0..4)
        .map(|off| {
            vec![ColumnFragment {
                child_idx: 0,
                fragment_y_offset: off as f32 * 50.0,
                visual_height: 50.0,
            }]
        })
        .collect();

    let region_height = position_multicol_children(
        &mut container,
        &assignments,
        &info,
        0.0,
        0.0,
        false,
        &std::collections::HashMap::new(),
        &[],
    );
    // 行高 50（单行），未向下堆叠。
    assert!(
        (region_height - 50.0).abs() < 0.01,
        "single inline row, region_height=50"
    );

    let offsets = &container.children[0].column_span_offsets;
    assert_eq!(offsets.len(), 4, "4 fragments (one per column incl. 2 overflow)");
    // tuple = (child_x, child_y, col_x, col_w, col_top, col_h)；col_x = col_idx×(col_w+gap)。
    // 溢出列 col2/col3 落到 220/330（容器右外侧），非 wrap 回 0/110。
    let col_xs: Vec<f32> = offsets.iter().map(|t| t.2).collect();
    assert!((col_xs[0] - 0.0).abs() < 0.01, "col0 x=0");
    assert!((col_xs[1] - 110.0).abs() < 0.01, "col1 x=110");
    assert!(
        (col_xs[2] - 220.0).abs() < 0.01,
        "col2 (overflow) x=220 inline, not wrapped"
    );
    assert!((col_xs[3] - 330.0).abs() < 0.01, "col3 (overflow) x=330 inline");
    // 所有片段同 y_base（单行），col_top=0（非跨行下移）。
    for t in offsets {
        assert!((t.4 - 0.0).abs() < 0.01, "col_top=0 (inline, no row stacking)");
    }
}

/// R1035：multi-row 列模型。3 列 × 100px 高度，5 个 100px 子元素 → 总 500 > 3×100=300，
/// 溢出换行：col0=[0], col1=[1], col2=[2], col3(row1)=[3], col4(row1)=[4]。
#[test]
fn test_assign_children_multirow_basic() {
    let children = vec![(0, 100.0), (1, 100.0), (2, 100.0), (3, 100.0), (4, 100.0)];
    let cols = assign_children_to_columns_multirow(&children, 3, 100.0, &[]);
    assert_eq!(cols.len(), 5, "overflow creates 2 extra columns (row 1)");
    assert_eq!(cols[0].len(), 1);
    assert_eq!(cols[3][0].child_idx, 3); // row1 col0 = child 3
    assert_eq!(cols[4][0].child_idx, 4);
}

/// R1035：内容恰好填满（4×100=400 = 4×100 容量）不应触发 multi-row。
#[test]
fn test_assign_children_multirow_no_overflow_stays_single_row() {
    let children = vec![(0, 100.0), (1, 100.0), (2, 100.0), (3, 100.0)];
    let cols = assign_children_to_columns_multirow(&children, 4, 100.0, &[]);
    assert_eq!(cols.len(), 4, "exact fit = single row");
}

/// R1035：超高子元素跨多列 + 跨行 breaking。
/// 2 列 × 100px，单个 250px 子元素 → col0[0..100], col1[100..200], col2(row1)[200..250]。
#[test]
fn test_assign_children_multirow_oversized_breaks_across_rows() {
    let children = vec![(0, 250.0)];
    let cols = assign_children_to_columns_multirow(&children, 2, 100.0, &[]);
    assert_eq!(cols.len(), 3, "oversized child breaks across 2 cols + row1");
    assert_eq!(cols[0][0].fragment_y_offset, 0.0);
    assert_eq!(cols[0][0].visual_height, 100.0);
    assert_eq!(cols[1][0].fragment_y_offset, 100.0);
    assert!((cols[2][0].visual_height - 50.0).abs() < 0.01);
}

/// R903：`break-before:column` 强制换列——3 子元素各带 forced break，3 列 → 每列一个
///（首个子元素的 break 在空列上 no-op，故仍落 col0；后续两个推进到 col1/col2）。
/// 对应 multicol-break-001（A/B/C 各入独立列，chromium Oracle 1.22%→1.06% 改善）。
#[test]
fn test_break_before_column_forces_new_column_balanced() {
    let children = vec![(0, 100.0), (1, 100.0), (2, 100.0)];
    // 全部 forced break（模拟 `div > div { break-before: column }`）
    let cols = assign_children_to_columns_balanced(&children, 3, &[true, true, true], &[false; 3], &[], &[], &[], 0.0);
    assert_eq!(cols.len(), 3);
    // 首个子元素 break 在空 col0 上 no-op → col0=[0]；col1=[1]；col2=[2]。
    assert_eq!(cols[0].len(), 1);
    assert_eq!(cols[1].len(), 1);
    assert_eq!(cols[2].len(), 1);
    assert_eq!(cols[0][0].child_idx, 0);
    assert_eq!(cols[1][0].child_idx, 1);
    assert_eq!(cols[2][0].child_idx, 2);
}

/// R903：`break-before:column` 在 column-fill:auto + 明确高度路径也生效。
/// height:3em 容纳多子，但 forced break 使每个强制入新列。
#[test]
fn test_break_before_column_forces_new_column_breaking() {
    // max_col_height=200 容纳全部 3 子（各 50），但 forced break 强制换列。
    let children = vec![(0, 50.0), (1, 50.0), (2, 50.0)];
    let cols = assign_children_to_columns_with_breaking(
        &children,
        3,
        200.0,
        &[false, true, true],
        &[false; 3],
        &[],
        &[],
        &[],
        false,
    );
    assert_eq!(cols.len(), 3);
    assert_eq!(cols[0].len(), 1); // child0 无 forced break → col0
    assert_eq!(cols[1].len(), 1); // child1 forced → col1
    assert_eq!(cols[2].len(), 1); // child2 forced → col2
}

/// R903：首个子元素的 forced break 在空列上 no-op（不创建前导空列）。
#[test]
fn test_break_before_column_first_child_is_noop() {
    let children = vec![(0, 100.0), (1, 100.0)];
    // 仅首个 forced break → no-op（col0 空，不创建前导空列），child0 仍落 col0。
    let cols = assign_children_to_columns_balanced(&children, 2, &[true, false], &[false; 2], &[], &[], &[], 0.0);
    assert_eq!(cols.len(), 2);
    assert!(
        cols[0].iter().any(|f| f.child_idx == 0),
        "first-child break-before must not create a leading empty column"
    );
    // child1 因 target_height（100>=100）推进 col1。
    assert!(cols[1].iter().any(|f| f.child_idx == 1));
}

/// R1027：`break-after:column` 强制换列——mirror R903 break-before，但作用于
/// 「放置完子元素后」。3 子各 100，3 列，target=100：child0 落 col0 后 break-after
/// 推进 col1；child1 落 col1 后推进 col2；child2 落 col2（末列，break-after no-op）。
/// 对应 multicol-break-000（`div > div { break-after: column }`，A/B/C 各入独立列）。
#[test]
fn test_break_after_column_forces_new_column_balanced() {
    let children = vec![(0, 100.0), (1, 100.0), (2, 100.0)];
    // 全部 break-after（模拟 `div > div { break-after: column }`）
    let cols = assign_children_to_columns_balanced(&children, 3, &[false; 3], &[true, true, true], &[], &[], &[], 0.0);
    assert_eq!(cols.len(), 3);
    assert_eq!(cols[0].len(), 1);
    assert_eq!(cols[1].len(), 1);
    assert_eq!(cols[2].len(), 1);
    assert_eq!(cols[0][0].child_idx, 0);
    assert_eq!(cols[1][0].child_idx, 1);
    assert_eq!(cols[2][0].child_idx, 2);
}

/// R1027：`break-after:column` 在 column-fill:auto + 明确高度路径也生效。
/// max_col_height=200 容纳全部 3 子（各 50），但 break-after 使每个强制入新列。
#[test]
fn test_break_after_column_forces_new_column_breaking() {
    let children = vec![(0, 50.0), (1, 50.0), (2, 50.0)];
    let cols = assign_children_to_columns_with_breaking(
        &children,
        3,
        200.0,
        &[false; 3],
        &[true, true, true],
        &[],
        &[],
        &[],
        false,
    );
    assert_eq!(cols.len(), 3);
    assert_eq!(cols[0].len(), 1);
    assert_eq!(cols[1].len(), 1);
    assert_eq!(cols[2].len(), 1);
    assert_eq!(cols[0][0].child_idx, 0);
    assert_eq!(cols[1][0].child_idx, 1);
    assert_eq!(cols[2][0].child_idx, 2);
}

/// R5584：wrap 语境（固定列高 + column-wrap 非 nowrap）下 break-after 旗标越界
/// 换行 push 新列行（css-multicol-2 #cwr）。column-height-016 oracle：col_count=2
/// 的 8×break-after 子须得 8 列（行定位层还原 4 行 × pitch），旧界
/// `current_col + 1 < col_count` 吞掉 child1-7 的旗标全叠末列。wrap_columns=false
/// 维持 inline 溢出边界（旗标越界 no-op，既有语义 pin）。
#[test]
fn wrap_forced_breaks_push_beyond_col_count() {
    let children: Vec<(usize, f32)> = (0..8).map(|i| (i, 1.0)).collect();
    let flags_after = [true; 8];
    let wrapped =
        assign_children_to_columns_with_breaking(&children, 2, 25.0, &[false; 8], &flags_after, &[], &[], &[], true);
    assert_eq!(wrapped.len(), 8, "wrap 语境 8 旗标 → 8 列");
    for (k, col) in wrapped.iter().enumerate() {
        assert_eq!(col.len(), 1, "每列恰一子");
        assert_eq!(col[0].child_idx, k);
        assert!((col[0].visual_height - 1.0).abs() < 0.01);
    }
    let inline =
        assign_children_to_columns_with_breaking(&children, 2, 25.0, &[false; 8], &flags_after, &[], &[], &[], false);
    assert_eq!(inline.len(), 2, "inline 语境旗标越界 no-op，仍 2 列");
}

/// R5584：column-height:0（css-multicol-2 #ch <length [0,∞]>）每列容量 0 → 每子
/// 独占一列、片段取整高（overflow visible 照绘）。column-height-023 oracle：
/// 10×20px 子 → 10 列 5 行 ×行距 20。负值防御回退空列。
#[test]
fn multirow_zero_column_height_child_per_column() {
    let children = vec![(0usize, 20.0), (1usize, 20.0), (2usize, 20.0), (3usize, 20.0)];
    let cols = assign_children_to_columns_multirow(&children, 2, 0.0, &[]);
    assert_eq!(cols.len(), 4, "0 容量列：每子独占一列");
    for (k, col) in cols.iter().enumerate() {
        assert_eq!(col.len(), 1);
        assert_eq!(col[0].child_idx, k);
        assert!((col[0].visual_height - 20.0).abs() < 0.01, "片段取整高");
    }
    let cols_neg = assign_children_to_columns_multirow(&children, 2, -5.0, &[]);
    assert_eq!(cols_neg.len(), 2);
    assert!(cols_neg.iter().all(|c| c.is_empty()), "负列高回退空列");
}

/// R1027：末子元素的 break-after 在末列上 no-op（`current_col + 1 < col_count` 守卫
/// 防止越界，不创建尾随空列）。
#[test]
fn test_break_after_column_last_child_in_last_col_is_noop() {
    let children = vec![(0, 100.0), (1, 100.0)];
    // 仅末子 break-after → child0 落 col0 后 break-after 推进 col1；child1 落 col1（末列），
    // 其 break-after 因 current_col+1 >= col_count no-op，不创建尾随空列。
    let cols = assign_children_to_columns_balanced(&children, 2, &[false; 2], &[false, true], &[], &[], &[], 0.0);
    assert_eq!(cols.len(), 2);
    assert!(cols[0].iter().any(|f| f.child_idx == 0));
    assert!(cols[1].iter().any(|f| f.child_idx == 1));
}

/// R1352：`has_descendant_spanner`（DFS 后代）vs `has_direct_spanner_child`（仅直接子）
/// 的关键语义差异——这是 R1352 修复 remove-transform-descendant 回归的 gate 核心。
///
/// - **direct-child spanner**（004a/004b 结构：wrapper > spanner）：两函数都 true，
///   `enable_painter_core` = true，painter 跑列循环 + cso 传播 → block 分布修对。
/// - **grandchild spanner**（remove-transform：wrapper > div > div(spanner)）：descendant
///   = true（仍触发 try_layout_nested_spanner 做 baseline x/y 回填），但 direct-child =
///   false → `enable_painter_core` = false → 不设 flag、不传 cso、painter 不跑列循环 →
///   保留 R1341 baseline 0.63%（避 painter 误处理 deep-nesting spanner 的回归）。
#[test]
fn test_r1352_direct_vs_descendant_spanner_gate() {
    use zero_dom::Document;
    let mut doc = Document::new();
    // 分配 distinct NodeId（slotmap 保证唯一）。
    let wrapper_id = doc.create_element("div");
    let child_id = doc.create_element("div");
    let grandchild_id = doc.create_element("div");
    let spanner_id = doc.create_element("div");

    // 场景 1：grandchild spanner（remove-transform 结构 wrapper > child > grandchild-spanner）。
    let mut style_spanner = ComputedStyle::default();
    style_spanner.column_span = ColumnSpanComputedValue::All;
    let styles_deep = HashMap::from([(grandchild_id, style_spanner)]);
    let mut child = LayoutBox {
        node_id: Some(child_id),
        ..Default::default()
    };
    child.children.push(LayoutBox {
        node_id: Some(grandchild_id),
        ..Default::default()
    });
    let mut wrapper = LayoutBox {
        node_id: Some(wrapper_id),
        ..Default::default()
    };
    wrapper.children.push(child);
    // descendant gate 命中（spanner 是后代）→ try_layout_nested_spanner 仍触发做 x/y 回填。
    assert!(
        has_descendant_spanner(&wrapper, &styles_deep),
        "descendant gate must fire for grandchild spanner (baseline x/y backfill)"
    );
    // direct-child gate 不命中（spanner 非直接子）→ enable_painter_core=false，避 painter 回归。
    assert!(
        !has_direct_spanner_child(&wrapper, &styles_deep),
        "direct-child gate must NOT fire for grandchild spanner (R1352 regression fix)"
    );

    // 场景 2：direct-child spanner（004a 结构 wrapper > spanner）。两 gate 都命中。
    let styles_direct = HashMap::from([(spanner_id, {
        let mut s = ComputedStyle::default();
        s.column_span = ColumnSpanComputedValue::All;
        s
    })]);
    let mut wrapper2 = LayoutBox {
        node_id: Some(wrapper_id),
        ..Default::default()
    };
    wrapper2.children.push(LayoutBox {
        node_id: Some(spanner_id),
        ..Default::default()
    });
    assert!(
        has_descendant_spanner(&wrapper2, &styles_direct),
        "descendant gate must fire for direct-child spanner"
    );
    assert!(
        has_direct_spanner_child(&wrapper2, &styles_direct),
        "direct-child gate must fire for direct-child spanner (004a/004b case)"
    );

    // 场景 3：无 spanner → 两 gate 都 false。
    let wrapper3 = LayoutBox::default();
    let empty_styles = HashMap::new();
    assert!(!has_descendant_spanner(&wrapper3, &empty_styles));
    assert!(!has_direct_spanner_child(&wrapper3, &empty_styles));
}

/// zero-column-width-layout：column-width:0 合法，used value 钳到 ≥1px。
/// 50px 容器 + column-gap:0 + column-width:0 → 50 列 × 1px（旧实现 `<= 0.0` 误判为无多列）。
#[test]
fn test_column_width_zero_clamps_used_to_one_px() {
    use zero_css_parser::values::LengthValue;
    // column-width:0 + column-gap:0（无 column-count）
    let mut style = ComputedStyle::default();
    style.column_width = ColumnWidthComputedValue::Length(LengthValue::Px(0.0));
    style.column_gap = LengthValue::Px(0.0);
    let info = compute_column_info(&style, 50.0).expect("column-width:0 must produce multicol");
    assert_eq!(info.count, 50, "50px / 1px-used = 50 columns");
    assert!(
        (info.column_width - 1.0).abs() < 0.01,
        "used column-width clamped to 1px"
    );

    // column-count:3 + column-width:0 + gap:0 → used hint 1px，count=min(3, floor(50/1))=3，
    // 最终列宽 = container/count = 50/3 ≈ 16.67（1px clamp 仅作用于 hint，非最终列宽）。
    let mut style2 = ComputedStyle::default();
    style2.column_count = ColumnCountComputedValue::Number(3);
    style2.column_width = ColumnWidthComputedValue::Length(LengthValue::Px(0.0));
    style2.column_gap = LengthValue::Px(0.0);
    let info2 = compute_column_info(&style2, 50.0).expect("count+width:0 must produce multicol");
    assert_eq!(info2.count, 3);
    assert!(
        (info2.column_width - 16.667).abs() < 0.1,
        "final column-width = container/count = 50/3"
    );

    // column-width:-100px（负值非法）→ 无多列（None）。
    let mut style_neg = ComputedStyle::default();
    style_neg.column_width = ColumnWidthComputedValue::Length(LengthValue::Px(-100.0));
    style_neg.column_gap = LengthValue::Px(0.0);
    assert!(
        compute_column_info(&style_neg, 50.0).is_none(),
        "negative column-width is invalid → no multicol"
    );
}

/// R4522 回归：definite-height balance 容器中**嵌套 multicol 子**的溢出行剪裁
/// （children-height-007：inner 290 border-box > 2×110 列高，chromium 无内联溢出列——
/// 第 3 片 [220,290) 剪裁；与平铺子 R1075 溢出列模型分叉，由 cap_nested 标志区分）。
#[test]
fn multirow_cap_nested_clips_overflow_rows() {
    // 单个嵌套子 290 高、列高 110、2 列：无 cap → 3 片（含溢出列）；cap → 2 片。
    let children = vec![(0usize, 290.0f32)];
    let uncapped = assign_children_to_columns_multirow(&children, 2, 110.0, &[]);
    assert_eq!(uncapped.len(), 3, "无 cap 应产生溢出列（R1075 平铺子模型）");
    assert_eq!(uncapped[2].len(), 1);
    assert!((uncapped[2][0].visual_height - 70.0).abs() < 0.01);

    let capped = assign_children_to_columns_multirow(&children, 2, 110.0, &[true]);
    assert_eq!(capped.len(), 2, "cap 后不得创建溢出列");
    assert_eq!(capped[0].len(), 1);
    assert!((capped[0][0].fragment_y_offset - 0.0).abs() < 0.01);
    assert!((capped[0][0].visual_height - 110.0).abs() < 0.01);
    assert_eq!(capped[1].len(), 1);
    assert!((capped[1][0].fragment_y_offset - 110.0).abs() < 0.01);
    assert!((capped[1][0].visual_height - 110.0).abs() < 0.01);

    // 混排：嵌套子（cap）+ 平铺子（不 cap）——平铺子保留溢出列语义。
    let mixed = vec![(0usize, 290.0f32), (1usize, 250.0f32)];
    let mixed_cols = assign_children_to_columns_multirow(&mixed, 2, 110.0, &[true, false]);
    // 子 0 cap：col0 [0,110) + col1 [110,220)，子 1 从 col1 剩余空间续填并允许溢出列。
    assert!(mixed_cols.iter().any(|col| col.iter().any(|f| f.child_idx == 0)));
    assert!(mixed_cols.len() > 2, "平铺子 250 应仍可产生溢出列");
}

/// 平铺子（cap=false）在同样入参下维持 R1075 溢出列行为（002 谱系守卫）。
#[test]
fn multirow_plain_child_keeps_overflow_columns() {
    let children = vec![(0usize, 290.0f32)];
    let cols = assign_children_to_columns_multirow(&children, 2, 110.0, &[]);
    assert!(cols.len() >= 3);
    let total: f32 = cols.iter().flatten().map(|f| f.visual_height).sum();
    assert!((total - 290.0).abs() < 0.01, "无 cap 时全部行渲染");
}

/// R5132：不可分（嵌套 multicol）子先推后放——不等高不可分子不堆叠进已达标列
///（nested-005 校准：[80,100,100]/target 100 → 一子一列；无旗标时维持旧放置后推进序）。
#[test]
fn unbreakable_children_advance_before_overshoot() {
    let children: Vec<(usize, f32)> = vec![(0, 80.0), (1, 100.0), (2, 100.0)];
    let unbreakable = [true, true, true];
    let cols =
        assign_children_to_columns_balanced(&children, 3, &[false; 3], &[false; 3], &[], &unbreakable, &[], 100.0);
    let counts: Vec<usize> = cols.iter().map(|c| c.len()).collect();
    assert_eq!(counts, vec![1, 1, 1], "不可分子须一子一列，不得堆叠 col0/col2 空置");
    // 旧序（无旗标）对照：堆叠 [[0,1],[2],[]] 形态——防止语义被意外统一。
    let legacy = assign_children_to_columns_balanced(&children, 3, &[false; 3], &[false; 3], &[], &[], &[], 93.4);
    assert_eq!(legacy[0].len(), 2, "可分语义保持放置后推进旧序");
}

/// R5136：sequential 路径嵌套 multicol 子的**首不可断单元**（contain:size 首子）放不进
/// 部分填充列剩余空间 → 先推进下一列再整子单片段放置（css-break-3 Class A2；
/// multicol-nested-024 chromium 实证：内层 mc 首子 100 > 外层 col0 剩余 50 → 内层整体
/// 落 col1，col0 底部留空，不切片）。旗标 = 首不可断单元高（100），非子全高（200）。
#[test]
fn nested_seq_unbreakable_advances_partial_column() {
    // 子 0 普通块 100 高 → col0 部分填充；子 1 嵌套 mc 全高 200、首不可断单元 100
    //（剩余 50 < 100）→ 推进 col1 整子放置。
    let children = vec![(0usize, 100.0f32), (1usize, 200.0f32)];
    let cols = assign_children_to_columns_with_breaking(
        &children,
        3,
        150.0,
        &[false; 2],
        &[false; 2],
        &[0.0, 100.0],
        &[],
        &[],
        false,
    );
    assert_eq!(cols[0].len(), 1, "普通块留在 col0");
    assert_eq!(cols[1].len(), 1, "嵌套 mc 推进 col1 整子放置");
    let frag = &cols[1][0];
    assert_eq!(frag.child_idx, 1);
    assert!((frag.fragment_y_offset - 0.0).abs() < 0.01, "整子单片段，无切片偏移");
    assert!((frag.visual_height - 200.0).abs() < 0.01, "visual_height 取全高");
    assert!(cols[2].is_empty());
}

/// R5136：同旗标在 **fresh 列**（首子、当前列无内容）不推进——不可断单元高于
/// fragmentainer 时原地整放溢出（css-break-3 Class C3；multicol-nested-011 R5135
/// 语义保持，防止新臂把 011 推进空列产生错位）。
#[test]
fn nested_seq_unbreakable_fresh_column_stays_in_place() {
    // 单嵌套 mc 子全高 200、首不可断单元 100，fresh 列高 150：臂 3 gate
    // current_col_height > 0.0 不满足 → R5135 原位整放臂（visual_height 全高溢出）。
    let children = vec![(0usize, 200.0f32)];
    let cols =
        assign_children_to_columns_with_breaking(&children, 3, 150.0, &[false], &[false], &[100.0], &[], &[], false);
    assert_eq!(cols.len(), 3);
    assert_eq!(cols[0].len(), 1, "fresh 列原地整放，不推进");
    assert!((cols[0][0].visual_height - 200.0).abs() < 0.01);
    assert!(cols[1].is_empty());
}

/// R5142：嵌套 mc 子在**末列**超高（forced break 先推进到末列，余 100 < 全高 200）
/// → 单片段整子原地放置（css-break-3 Class C3；chromium children-height-007：外层
/// 不为嵌套碎片化上下文创建内联溢出列）。此前续片堆积同列（两片段同 x 入 cso）→
/// paint 层 cso 推导 gap 为负、clip_w 收缩误裁整子树（change-transform-in-nested
/// 全链白屏实证）。
#[test]
fn nested_seq_cap_last_column_no_pileup() {
    // 子 0 break-after:column 1 高 → col0 后推进 col1；子 1 嵌套 mc 全高 200 旗标置位
    // → col1（末列）单片段全高，无续片堆积。
    let children = vec![(0usize, 1.0f32), (1usize, 200.0f32)];
    let cols = assign_children_to_columns_with_breaking(
        &children,
        2,
        100.0,
        &[false; 2],
        &[true, false],
        &[],
        &[],
        &[false, true],
        false,
    );
    assert_eq!(cols[0].len(), 1, "break 子留 col0");
    assert_eq!(cols[1].len(), 1, "嵌套 mc 末列单片段，无续片堆积");
    let frag = &cols[1][0];
    assert_eq!(frag.child_idx, 1);
    assert!((frag.visual_height - 200.0).abs() < 0.01, "C3 整子全高溢出");
}

/// R5142：末列超高但旗标未置位（平铺可分子）→ 维持切片堆积行为（R1039 paint 层
/// 按溢出行跳过续片；平铺子内联溢出列是独立域，不在本轮范围）。
#[test]
fn seq_cap_off_tiled_child_slices_unchanged() {
    let children = vec![(0usize, 1.0f32), (1usize, 200.0f32)];
    let cols = assign_children_to_columns_with_breaking(
        &children,
        2,
        100.0,
        &[false; 2],
        &[true, false],
        &[],
        &[],
        &[false, false],
        false,
    );
    assert_eq!(cols[0].len(), 1, "break 子留 col0");
    assert_eq!(cols[1].len(), 2, "平铺子维持末列切片堆积（既有行为）");
}

/// R5142：嵌套 mc 子在**非末列**超高 → 维持跨列切片（spanner-fragmentation-000 系
/// chromium 实证：嵌套子跨既有列碎片化照常），仅无下一列可续时丢弃剩余。
#[test]
fn nested_seq_cap_slices_across_existing_columns() {
    // 单嵌套 mc 子全高 220，col_count=2 列高 100：col0 切 100 → col1 切 100 →
    // 末列已满且无下一列 → 剩余 20 丢弃。
    let children = vec![(0usize, 220.0f32)];
    let cols =
        assign_children_to_columns_with_breaking(&children, 2, 100.0, &[false], &[false], &[], &[], &[true], false);
    assert_eq!(cols[0].len(), 1, "col0 首片 100");
    assert_eq!(cols[1].len(), 1, "col1 次片 100，剩余 20 丢弃");
}

/// R5142：嵌套 mc 子超高且**起点已越末列列底**（前序兄弟已填满）→ 维持堆积切片
///（breaking 多片段 → paint 层 R1039 按溢出行跳过）。不可降为零片段——cso 空的
/// mc 子会漏进通用施绘路径整宽误绘（007-ref 5.83% 实证）。
#[test]
fn nested_seq_cap_beyond_column_bottom_keeps_pile() {
    // 110 + 110 恰填 col0/col1（max 110）；子 2 全高 130 嵌套 mc 起点 available=0
    // → col1 堆积两片段（110 + 20），R1039 双跳过。
    let children = vec![(0usize, 110.0f32), (1usize, 110.0f32), (2usize, 130.0f32)];
    let cols = assign_children_to_columns_with_breaking(
        &children,
        2,
        110.0,
        &[false; 3],
        &[false; 3],
        &[],
        &[],
        &[true, true, true],
        false,
    );
    assert_eq!(cols[0].len(), 1, "子 0 恰填 col0");
    assert_eq!(cols[1].len(), 3, "子 1 恰填 col1 + 子 2 堆积两片段（breaking）");
    assert_eq!(cols[1][0].child_idx, 1);
    assert_eq!(cols[1][1].child_idx, 2);
    assert!((cols[1][1].visual_height - 110.0).abs() < 0.01);
    assert!((cols[1][2].visual_height - 20.0).abs() < 0.01);
}

/// R5136：balance 路径 contain:size 子并入先推后放旗标（css-contain §3.1 整体化，
/// multicol-nested-024 内层 balance mc 实证：contain:size 子一子一列）。旗标计算
///（含显式高子，高度来源无关）由 layout_multicol corpus 校准，此处校验放置机制。
#[test]
fn balanced_contain_size_child_pushes_before_place() {
    // 子 0 可分 50 高 → col0（target 75）；子 1 contain:size 100 高放不下剩余 25
    // → 先推进 col1 再整子放置。
    let children: Vec<(usize, f32)> = vec![(0, 50.0), (1, 100.0)];
    let unbreakable = [false, true];
    let cols = assign_children_to_columns_balanced(&children, 2, &[false; 2], &[false; 2], &[], &unbreakable, &[], 0.0);
    assert_eq!(cols[0].len(), 1, "可分子留 col0");
    assert_eq!(cols[1].len(), 1, "contain:size 子推进 col1");
    assert_eq!(cols[1][0].child_idx, 1);
    assert!((cols[1][0].visual_height - 100.0).abs() < 0.01, "整子放置不切片");
}

/// R5431：css-break-3 monolithic——overflow≠visible 子不可跨列拆（哪怕 explicit
/// height）。overflow-clip-margin-mul-column-border-box 实证：overflow:clip＋
/// height:50 容器被 R1037 拆两列（内容蓝列1绿列2、边框断⊓），ref 侧 auto 高
/// 同盒 compact 单列。旗标计算（ComputedStyle overflow_x/y）由 layout_multicol
/// 调用处完成，此处校验放置机制三臂。
#[test]
fn balanced_overflow_unsplittable_child_not_column_broken() {
    // ★臂1：单 overflow:clip explicit-height 子 100 高超 target → 不拆，整子单片段
    // 落 col0（旧 R1037 会 50/50 拆两列）。
    let children: Vec<(usize, f32)> = vec![(0, 100.0)];
    let cols = assign_children_to_columns_balanced(&children, 2, &[false], &[false], &[true], &[], &[true], 0.0);
    assert_eq!(cols[0].len(), 1, "monolithic 子不拆，单片段落 col0");
    assert_eq!(cols[1].len(), 0, "col1 无碎片");
    assert!((cols[0][0].visual_height - 100.0).abs() < 0.01, "整子高度不被切片");
    assert!((cols[0][0].fragment_y_offset - 0.0).abs() < 0.01, "无跨列偏移");

    // ★臂2：同形非 monolithic 子维持 R1037 可拆（回归卫——门不误杀既有语义）。
    let cols = assign_children_to_columns_balanced(&children, 2, &[false], &[false], &[true], &[], &[false], 0.0);
    assert!(cols[0].len() + cols[1].len() >= 2, "可分 explicit 子照拆两列");

    // ★臂3：先推后放——子 1 overflow:clip 100 高放不下子 0 剩余 → 推进 col1 整子放置。
    let children: Vec<(usize, f32)> = vec![(0, 50.0), (1, 100.0)];
    let cols = assign_children_to_columns_balanced(
        &children,
        2,
        &[false; 2],
        &[false; 2],
        &[true, true],
        &[],
        &[false, true],
        0.0,
    );
    assert_eq!(cols[0].len(), 1, "可分子留 col0");
    assert_eq!(cols[1].len(), 1, "monolithic 子先推后放整子落 col1");
    assert!((cols[1][0].visual_height - 100.0).abs() < 0.01, "整子放置不切片");
}

/// R5138：列宽约束链不入 OOF 子树——absolute/fixed 宽按自身 containing block
/// 解析（css-position §10.1），不随 in-flow 祖先 content 宽传导。此前 auto 宽
/// absolute 中间层（shrink-to-fit 0）把 fixed 子显式 width 也钳 0
///（fixed-in-multicol-with-transform-container 三案 fixed 绿方整体消失）。
#[test]
fn constrain_subtree_width_skips_oof_subtree() {
    // 结构：in-flow 子（content 50）> absolute（shrink 0）> fixed（显式 100）。
    let fixed_box = LayoutBox {
        width: 100.0,
        content_width: 100.0,
        is_fixed: true,
        ..Default::default()
    };
    let mut abs_box = LayoutBox {
        width: 0.0,
        content_width: 0.0,
        is_absolute: true,
        ..Default::default()
    };
    abs_box.children.push(fixed_box);
    let mut in_flow = LayoutBox {
        width: 50.0,
        content_width: 50.0,
        ..Default::default()
    };
    in_flow.children.push(abs_box);

    constrain_subtree_width(&mut in_flow, 50.0, &std::collections::HashMap::new());

    assert_eq!(
        in_flow.children[0].children[0].width, 100.0,
        "fixed 显式宽不被 OOF 链钳 0"
    );
    assert_eq!(in_flow.children[0].children[0].content_width, 100.0);
    // in-flow 自身约束不变（50 ≤ 50 不触发；子 50 保留）。
    assert_eq!(in_flow.width, 50.0);
}

/// R5143：百分比指定宽后代以**约束后父内容宽**为基准重导出而非钳到父宽
/// （css-multicol-1 §1 列盒为列内后代包含块，used 宽可超父宽右溢）。
/// nested-016 实证：wrap 钳 10px 后 ib `width:500%` 应 500%×10=50px；既有
/// 级联把 taffy 按容器全宽解析的 250 钳到 10。display:inline（CSS2 §10.3.1
/// width 不适用）与显式长度（R5135 corpus 校准）维持既有钳制。
#[test]
fn constrain_subtree_width_rederives_percentage_descendant() {
    use zero_css_parser::values::DisplayValue;
    use zero_dom::Document;
    let mut doc = Document::new();
    let ib_id = doc.create_element("div");

    // 结构：mc 子 wrap（auto 宽 100 > 约束 10 → 钳 10）> ib（width:500%，taffy 解析 250）。
    let ib_style = ComputedStyle {
        width: LengthValue::Percentage(500.0),
        display: DisplayValue::InlineBlock,
        ..Default::default()
    };
    let mut styles = std::collections::HashMap::new();
    styles.insert(ib_id, ib_style);

    let ib = LayoutBox {
        node_id: Some(ib_id),
        width: 250.0,
        content_width: 250.0,
        ..Default::default()
    };
    let mut wrap = LayoutBox {
        width: 100.0,
        content_width: 100.0,
        ..Default::default()
    };
    wrap.children.push(ib);

    constrain_subtree_width(&mut wrap, 10.0, &styles);

    assert_eq!(wrap.width, 10.0, "auto 宽 wrap 钳到列宽 10");
    assert_eq!(
        wrap.children[0].width, 50.0,
        "ib 500% 按约束后 wrap content 10 重导出 = 50，非钳 10"
    );
    assert_eq!(wrap.children[0].content_width, 50.0);
}

/// R5143：display:inline 子的百分比 width 不适用（CSS2 §10.3.1），维持既有
/// 钳制路径不重导出。
#[test]
fn constrain_subtree_width_keeps_clamp_for_inline_percentage() {
    use zero_css_parser::values::DisplayValue;
    use zero_dom::Document;
    let mut doc = Document::new();
    let span_id = doc.create_element("span");

    let span_style = ComputedStyle {
        width: LengthValue::Percentage(500.0),
        display: DisplayValue::Inline,
        ..Default::default()
    };
    let mut styles = std::collections::HashMap::new();
    styles.insert(span_id, span_style);

    let span = LayoutBox {
        node_id: Some(span_id),
        width: 250.0,
        content_width: 250.0,
        ..Default::default()
    };
    let mut wrap = LayoutBox {
        width: 100.0,
        content_width: 100.0,
        ..Default::default()
    };
    wrap.children.push(span);

    constrain_subtree_width(&mut wrap, 10.0, &styles);

    assert_eq!(
        wrap.children[0].width, 10.0,
        "inline 百分比宽维持既有钳制（width 不适用语义由上游保证）"
    );
}

#[test]
fn test_assign_empty_unbreakable_oversized_single_fragment() {
    // R5156：空盒（无断点机会）超高 → 单片段全高原地溢出（Class C3），不跨列切片。
    // nested_unbreakable = 盒自身高（R5135 既有臂复用）。
    let children = vec![(0, 200.0)];
    let cols =
        assign_children_to_columns_with_breaking(&children, 3, 100.0, &[false], &[false], &[200.0], &[], &[], false);
    assert_eq!(cols[0].len(), 1, "空盒应单片段留在 col0");
    assert_eq!(cols[0][0].fragment_y_offset, 0.0);
    assert!(
        (cols[0][0].visual_height - 200.0).abs() < 0.01,
        "片段应为全高 200（原地溢出），实际 {}",
        cols[0][0].visual_height
    );
    assert!(cols[1].is_empty() && cols[2].is_empty(), "不可断盒不跨列切片");
}

#[test]
fn test_assign_empty_unbreakable_advances_to_next_column() {
    // R5156：部分填充列剩余空间放不下不可断空盒 → 先推进下一列再整子放置（Class A2）。
    let children = vec![(0, 50.0), (1, 200.0)];
    let cols = assign_children_to_columns_with_breaking(
        &children,
        3,
        100.0,
        &[false; 2],
        &[false; 2],
        &[0.0, 200.0],
        &[],
        &[],
        false,
    );
    assert_eq!(cols[0].len(), 1, "前导兄弟照常落 col0");
    assert_eq!(cols[1].len(), 1, "不可断空盒应整子推进 col1");
    assert!(
        (cols[1][0].visual_height - 200.0).abs() < 0.01,
        "整子放置应为全高 200，实际 {}",
        cols[1][0].visual_height
    );
    assert!(cols[2].is_empty());
}

/// R5575（multicol-span-float-004）：count==1 区域分段模型接管 wrapper 装饰的标志。
/// spanner 前后区域内容全零（spanner 为首子 + 尾随 0 高 clear）时 segs 空表，
/// 但 `is_nested_spanner_deco_segmented` 须置位——painter `spanner_segs_active`
/// 靠它抑制整盒 bg/border（空区域 = 零可见装饰），否则 wrapper 背景画满全高。
#[test]
fn test_count1_region_segments_flags_wrapper_when_segs_empty() {
    let mut doc = zero_dom::Document::new();
    let container_id = doc.create_element("div");
    let wrapper_id = doc.create_element("div");
    let spanner_id = doc.create_element("div");
    let clear_id = doc.create_element("div");
    let mut container_style = ComputedStyle::default();
    container_style.column_count = ColumnCountComputedValue::Number(1);
    container_style.column_fill = zero_style_system::property::types::ColumnFillComputedValue::Auto;
    let mut spanner_style = ComputedStyle::default();
    spanner_style.column_span = ColumnSpanComputedValue::All;
    let styles = HashMap::from([
        (container_id, container_style),
        (wrapper_id, ComputedStyle::default()),
        (spanner_id, spanner_style),
        (clear_id, ComputedStyle::default()),
    ]);
    let mut container = LayoutBox {
        node_id: Some(container_id),
        content_width: 800.0,
        content_height: 100.0,
        height: 100.0,
        children: vec![LayoutBox {
            node_id: Some(wrapper_id),
            width: 800.0,
            content_width: 800.0,
            height: 100.0,
            content_height: 100.0,
            children: vec![
                LayoutBox {
                    node_id: Some(spanner_id),
                    width: 800.0,
                    content_width: 800.0,
                    height: 100.0,
                    content_height: 100.0,
                    ..Default::default()
                },
                LayoutBox {
                    node_id: Some(clear_id),
                    width: 800.0,
                    content_width: 800.0,
                    height: 0.0,
                    content_height: 0.0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let info = compute_column_info(styles.get(&container_id).unwrap(), container.content_width).unwrap();

    layout_multicol(&mut container, &info, &styles, false, None, &doc);

    let wrapper = &container.children[0];
    assert!(
        wrapper.is_nested_spanner_deco_segmented,
        "count==1 区域分段须置 wrapper 装饰接管标志"
    );
    assert!(
        wrapper.nested_spanner_box_segs.is_empty(),
        "spanner 前后区域内容全零时 segs 应为空表"
    );
    let spanner = &wrapper.children[0];
    assert!(
        (spanner.width - container.content_width).abs() < 0.01,
        "spanner 应跨 article 内容全宽 {}，实际 {}",
        container.content_width,
        spanner.width
    );
}

/// R5576（multicol-span-float-002/003）：spanner 及其后继 in-flow 兄弟下移避让
/// 前置 float 视觉底。float 脱流不占自然堆叠高，spanner 流位（taffy/step5）不知
/// float 深度——avoid pass 须把 spanner 与后继推到 float 底之下（CSS Multicol
/// §6.1：spanner 前置内容自动平衡，spanner 从其后开始；ref 页语义等效 clear:both）。
#[test]
fn test_avoid_floats_before_spanner_pushes_below_float_bottom() {
    let mut doc = zero_dom::Document::new();
    let float_id = doc.create_element("div");
    let spanner_id = doc.create_element("div");
    let block_id = doc.create_element("div");
    let mut spanner_style = ComputedStyle::default();
    spanner_style.column_span = ColumnSpanComputedValue::All;
    let styles = HashMap::from([
        (float_id, ComputedStyle::default()),
        (spanner_id, spanner_style),
        (block_id, ComputedStyle::default()),
    ]);
    let mut container = LayoutBox {
        content_width: 300.0,
        content_height: 60.0,
        height: 60.0,
        children: vec![
            LayoutBox {
                node_id: Some(float_id),
                float: zero_css_parser::values::FloatValue::Left,
                width: 100.0,
                content_width: 100.0,
                height: 20.0,
                content_height: 20.0,
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(spanner_id),
                width: 300.0,
                content_width: 300.0,
                height: 20.0,
                content_height: 20.0,
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(block_id),
                width: 300.0,
                content_width: 300.0,
                height: 20.0,
                content_height: 20.0,
                y: 20.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    avoid_floats_before_spanner(&mut container, &styles, false);

    assert!(
        (container.children[1].y - 20.0).abs() < 0.01,
        "spanner 应下移到 float 底 20 之下，实际 {}",
        container.children[1].y
    );
    assert!(
        (container.children[2].y - 40.0).abs() < 0.01,
        "spanner 后继 in-flow 兄弟应连锁下移到 40，实际 {}",
        container.children[2].y
    );
}

/// R5576 嵌套形态（multicol-span-float-003）：float 嵌在非 BFC 匿名 wrapper 内
///（float 脱流致 wrapper 高 0），spanner 流位与 wrapper 同顶——避让须下潜子树
/// 收集嵌套 float 视觉底（BFC 后代独立上下文不下潜）。
#[test]
fn test_avoid_floats_before_spanner_sees_nested_float() {
    let mut doc = zero_dom::Document::new();
    let anon_id = doc.create_element("span");
    let float_id = doc.create_element("div");
    let spanner_id = doc.create_element("div");
    let mut spanner_style = ComputedStyle::default();
    spanner_style.column_span = ColumnSpanComputedValue::All;
    let styles = HashMap::from([
        (anon_id, ComputedStyle::default()),
        (float_id, ComputedStyle::default()),
        (spanner_id, spanner_style),
    ]);
    let mut container = LayoutBox {
        content_width: 300.0,
        content_height: 60.0,
        height: 60.0,
        children: vec![
            LayoutBox {
                node_id: Some(anon_id),
                width: 300.0,
                content_width: 300.0,
                children: vec![LayoutBox {
                    node_id: Some(float_id),
                    float: zero_css_parser::values::FloatValue::Right,
                    width: 100.0,
                    content_width: 100.0,
                    height: 20.0,
                    content_height: 20.0,
                    ..Default::default()
                }],
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(spanner_id),
                width: 300.0,
                content_width: 300.0,
                height: 20.0,
                content_height: 20.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    avoid_floats_before_spanner(&mut container, &styles, false);

    assert!(
        (container.children[1].y - 20.0).abs() < 0.01,
        "spanner 应避让嵌套 float 视觉底 20，实际 {}",
        container.children[1].y
    );
}

/// R5577（multicol-span-all-010）：CB 建立者中和后代 spanner——`establishes_fixed_cb`
/// 覆盖 transform/filter/contain 系全套静态 CB 建立面；CB 元素**以下**子树内的
/// column-span:all 不被 `has_descendant_spanner` 认作真 spanner（css-multicol §6.1
/// ＋ css-position §3.1 containing block）。010 形态（wrapper 自身是 CB div）由
/// `try_layout_nested_spanner` 的 no_cb gate 拦截，同一原语判定。
#[test]
fn test_cb_wrapper_neutralizes_descendant_spanner() {
    use zero_style_system::property::types::{
        ContainComputedValue, ContainerType, FilterComputedValue, WillChangeValue,
    };
    let transform_case = {
        let mut s = ComputedStyle::default();
        s.transform =
            zero_css_parser::values::TransformValue::List(vec![zero_css_parser::values::TransformFunction::Scale(
                1.0,
                Some(1.0),
            )]);
        s
    };
    let cases: Vec<(&str, ComputedStyle)> = vec![
        ("transform", transform_case),
        ("perspective", {
            let mut s = ComputedStyle::default();
            s.perspective = zero_css_parser::values::LengthValue::Px(10.0);
            s
        }),
        ("filter", {
            let mut s = ComputedStyle::default();
            s.filter = vec![FilterComputedValue::Contrast(1.0)];
            s
        }),
        ("backdrop-filter", {
            let mut s = ComputedStyle::default();
            s.backdrop_filter = vec![FilterComputedValue::Blur(1.0)];
            s
        }),
        ("contain-paint", {
            let mut s = ComputedStyle::default();
            s.contain = ContainComputedValue::Paint;
            s
        }),
        ("contain-layout", {
            let mut s = ComputedStyle::default();
            s.contain = ContainComputedValue::Layout;
            s
        }),
        ("contain-content", {
            let mut s = ComputedStyle::default();
            s.contain = ContainComputedValue::Content;
            s
        }),
        ("contain-strict", {
            let mut s = ComputedStyle::default();
            s.contain = ContainComputedValue::Strict;
            s
        }),
        ("will-change", {
            let mut s = ComputedStyle::default();
            s.will_change = vec![WillChangeValue::Custom("transform".into())];
            s
        }),
        ("container-type", {
            let mut s = ComputedStyle::default();
            s.container_type = ContainerType::Size;
            s
        }),
        ("content-visibility-hidden", {
            let mut s = ComputedStyle::default();
            s.content_visibility = zero_css_parser::values::ContentVisibilityValue::Hidden;
            s
        }),
    ];
    for (name, ws) in &cases {
        assert!(establishes_fixed_cb(ws), "{} 建立 fixed-CB", name);
    }
    // 负控制：contain style/size 单独不建立 fixed-CB；默认样式（010 spanner 直子形态）
    // 亦非 CB——后者靠 no_cb gate 判 wrapper 自身。
    assert!(!establishes_fixed_cb(&ComputedStyle::default()));
    for flag in [ContainComputedValue::Style, ContainComputedValue::Size] {
        let mut s = ComputedStyle::default();
        s.contain = flag;
        assert!(!establishes_fixed_cb(&s), "contain style/size 非 fixed-CB");
    }
    // 深形抑制：wrapper > CBdiv > spanner → 检测不命中（CB 子树不下钻）。
    let mut doc = zero_dom::Document::new();
    let cb_id = doc.create_element("div");
    let spanner_id = doc.create_element("div");
    let mut spanner_style = ComputedStyle::default();
    spanner_style.column_span = ColumnSpanComputedValue::All;
    let (ws_plain, ws_cb) = (ComputedStyle::default(), cases[2].1.clone());
    let styles = HashMap::from([(cb_id, ws_cb.clone()), (spanner_id, spanner_style)]);
    let wrapper = LayoutBox {
        children: vec![LayoutBox {
            node_id: Some(cb_id),
            children: vec![LayoutBox {
                node_id: Some(spanner_id),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(!has_descendant_spanner(&wrapper, &styles), "CB 子树内 spanner 须被中和");
    // 负控制同形（wrapper > 普通div > spanner）→ 仍命中。
    let styles_plain = HashMap::from([
        (cb_id, ws_plain),
        (spanner_id, {
            let mut s = ComputedStyle::default();
            s.column_span = ColumnSpanComputedValue::All;
            s
        }),
    ]);
    assert!(
        has_descendant_spanner(&wrapper, &styles_plain),
        "无 CB 时 spanner 须仍命中"
    );
}

/// R5577：avoid pass 不在 CB 建立者子树内找 spanner 锚点——wrapper（filter）内
/// float+被中和 spanner 不触发避让位移（10x 形态防回归）。
#[test]
fn test_avoid_spanner_skips_cb_subtree() {
    use zero_style_system::property::types::FilterComputedValue;
    let mut doc = zero_dom::Document::new();
    let wrapper_id = doc.create_element("div");
    let float_id = doc.create_element("div");
    let spanner_id = doc.create_element("div");
    let mut ws = ComputedStyle::default();
    ws.filter = vec![FilterComputedValue::Contrast(1.0)];
    let mut spanner_style = ComputedStyle::default();
    spanner_style.column_span = ColumnSpanComputedValue::All;
    let styles = HashMap::from([
        (wrapper_id, ws),
        (float_id, ComputedStyle::default()),
        (spanner_id, spanner_style),
    ]);
    let mut wrapper = LayoutBox {
        node_id: Some(wrapper_id),
        children: vec![
            LayoutBox {
                node_id: Some(float_id),
                float: zero_css_parser::values::FloatValue::Left,
                height: 20.0,
                content_height: 20.0,
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(spanner_id),
                height: 20.0,
                content_height: 20.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    avoid_floats_before_spanner(&mut wrapper, &styles, false);
    assert!(
        (wrapper.children[1].y - 0.0).abs() < 0.01,
        "CB 子树内被中和 spanner 不作锚点，y 须不变，实际 {}",
        wrapper.children[1].y
    );
}

/// R5579（css-multicol §6.1）：嵌套-only spanner 形态（无直接 spanner 子、仅 wrapper
/// 内 spanner——span-all-014：columns:2 容器 [block, wrapper[spanner], flow-root]）。
/// 布局主路径的 has_spanner 只认直接子——wrapper-only 形态旧版落常规列路径，wrapper
/// 连同 spanner 被当普通块整排进单列（dump 铁证：S x=58 w=50 列内块）。本刀在
/// with_spanners 分支前对嵌套-only 形态先试 R4504 扁平化。pin 直调
/// try_flatten_nested_spanner_wrappers：正形态 wrapper gate 全过（无 CB/border/
/// padding/abspos、margin 穿透）→ 扁平化命中＋spanner 全宽提升（width=容器内容宽）
/// ＋cso 清空（spanner 按常规盒绘制语义）；负控制 CB wrapper（R5577 gate）不扁平化。
#[test]
fn test_flatten_nested_only_spanner_wrapper() {
    use zero_dom::Document;
    use zero_style_system::property::types::FilterComputedValue;
    let mut doc = Document::new();
    let a_id = doc.create_element("div");
    let wrapper_id = doc.create_element("div");
    let spanner_id = doc.create_element("div");
    let cb_wrapper_id = doc.create_element("div");
    let spanner2_id = doc.create_element("div");

    let spanner_style = {
        let mut s = ComputedStyle::default();
        s.column_span = ColumnSpanComputedValue::All;
        s
    };
    let cb_wrapper_style = {
        let mut s = ComputedStyle::default();
        s.filter = vec![FilterComputedValue::Contrast(1.0)];
        s
    };
    let styles: HashMap<NodeId, ComputedStyle> = HashMap::from([
        (a_id, ComputedStyle::default()),
        (wrapper_id, ComputedStyle::default()),
        (spanner_id, spanner_style.clone()),
        (cb_wrapper_id, cb_wrapper_style),
        (spanner2_id, spanner_style),
    ]);

    let mk_wrapper = |wid, sid| -> LayoutBox {
        // wrapper 有独立高度但 margin 穿透（mt/mb=0 恰等于子 mt/mb=0）——gate 要求。
        let mut w = LayoutBox {
            node_id: Some(wid),
            height: 50.0,
            content_height: 50.0,
            is_block_level: true,
            ..Default::default()
        };
        w.children.push(LayoutBox {
            node_id: Some(sid),
            height: 50.0,
            content_height: 50.0,
            ..Default::default()
        });
        w
    };

    let info = ColumnInfo {
        count: 2,
        column_width: 50.0,
        gap: 0.0,
        sequential_fill: false,
    };
    let mut container = LayoutBox {
        node_id: Some(doc.create_element("div")),
        content_width: 100.0,
        is_block_level: true,
        ..Default::default()
    };
    container.children.push(LayoutBox {
        node_id: Some(a_id),
        height: 100.0,
        content_height: 100.0,
        is_block_level: true,
        ..Default::default()
    });
    container.children.push(mk_wrapper(wrapper_id, spanner_id));

    assert!(
        try_flatten_nested_spanner_wrappers(&mut container, &info, &styles, false),
        "嵌套-only 形态（无直接 spanner 子）须触发 R4504 扁平化（span-all-014）"
    );
    // spanner 全宽提升：wrapper 内 spanner width = 容器内容宽，cso 清空（spanner 常规盒绘制）。
    let s = &container.children[1].children[0];
    assert!(
        (s.width - 100.0).abs() < 0.01,
        "扁平化后 spanner 须全宽（容器内容宽 100），实际 {}",
        s.width
    );
    assert!(
        s.column_span_offsets.is_empty(),
        "扁平化 spanner 须清 cso（spanner 按常规盒绘制）"
    );

    // 负控制：CB wrapper（filter）不扁平化（R5577 establishes_fixed_cb gate 延续）。
    let mut container2 = LayoutBox {
        node_id: Some(doc.create_element("div")),
        content_width: 100.0,
        is_block_level: true,
        ..Default::default()
    };
    container2.children.push(LayoutBox {
        node_id: Some(a_id),
        height: 100.0,
        content_height: 100.0,
        is_block_level: true,
        ..Default::default()
    });
    container2.children.push(mk_wrapper(cb_wrapper_id, spanner2_id));
    assert!(
        !try_flatten_nested_spanner_wrappers(&mut container2, &info, &styles, false),
        "CB 建立者 wrapper 不得扁平化（spanner 中和语义）"
    );
}

/// R5579（css-multicol §3.4 + css-break §2）：balance 模式 explicit-height 子跨列切分
/// 机制（assign 层）——单 explicit 子 100px / 2 列 target 50 → 两片段（offset 0/50）；
/// 非 explicit 负控制整体落列 1（旧 span-all-014 失败形态：A 整体留列 1、列 2 红底
/// 裸露）。gate 布线（spanner 前段 region_idx==0 auto 高容器启用 explicit 切分）由
/// 常驻 WPT multicol-span-all-014/018 端到端验证。
#[test]
fn test_balance_explicit_height_child_splits_across_columns() {
    let children = vec![(0, 100.0)];
    // explicit → 切两半（balance target 50）。
    let cols = assign_children_to_columns_balanced(&children, 2, &[], &[], &[true], &[], &[], 0.0);
    assert_eq!(cols[0].len(), 1, "列 1 首片段");
    assert_eq!(cols[1].len(), 1, "列 2 续片段（R1037 explicit 切分）");
    assert!((cols[0][0].fragment_y_offset - 0.0).abs() < 0.01 && (cols[0][0].visual_height - 50.0).abs() < 0.01);
    assert!((cols[1][0].fragment_y_offset - 50.0).abs() < 0.01 && (cols[1][0].visual_height - 50.0).abs() < 0.01);
    // 非 explicit 负控制 → 整体落列 1（不可分语义）。
    let cols2 = assign_children_to_columns_balanced(&children, 2, &[], &[], &[false], &[], &[], 0.0);
    assert_eq!(cols2[0].len(), 1);
    assert_eq!(cols2[1].len(), 0, "非 explicit 子不切分（负控制）");
    assert!((cols2[0][0].visual_height - 100.0).abs() < 0.01);
}

/// R5580（css-multicol §6.1）：padded wrapper（唯一 in-flow 子即 spanner）扁平化——
/// WrapperPre 合成盒把 padding 带保留为 pre-segment 内容（span-all-013：A h40 explicit
/// ＋B[padding-top:20][S spanner h70]，balance 30/列：A 切 30+10、padding 带 20 落列 2，
/// spanner 行全宽 y30 起、容器高 30+70=100 恰盖红底）。负控制：wrapper 含 spanner 前
/// 普通子（非唯一子形态）维持旧路径不扁平化。
#[test]
fn test_flatten_padded_wrapper_preserves_padding_band() {
    use zero_dom::Document;
    let mut doc = Document::new();
    let a_id = doc.create_element("div");
    let wrapper_id = doc.create_element("div");
    let spanner_id = doc.create_element("div");
    let pre_id = doc.create_element("div");
    let neg_wrapper_id = doc.create_element("div");
    let spanner2_id = doc.create_element("div");

    let spanner_style = {
        let mut s = ComputedStyle::default();
        s.column_span = ColumnSpanComputedValue::All;
        s
    };
    let a_style = {
        let mut s = ComputedStyle::default();
        s.height = LengthValue::Px(40.0);
        s
    };
    let styles: HashMap<NodeId, ComputedStyle> = HashMap::from([
        (a_id, a_style),
        (wrapper_id, ComputedStyle::default()),
        (spanner_id, spanner_style.clone()),
        (pre_id, ComputedStyle::default()),
        (neg_wrapper_id, ComputedStyle::default()),
        (spanner2_id, spanner_style),
    ]);

    let container_id = doc.create_element("div");
    // R4267/R4499 容器高写回 gate 读容器 style（auto 高才写回）——真实管线容器样式
    // 必在级联 map，pin 环境补默认项（漏项会被 is_some_and 短路当 explicit 高跳过）。
    let container_styles: HashMap<NodeId, ComputedStyle> = {
        let mut m = styles.clone();
        m.insert(container_id, ComputedStyle::default());
        m
    };

    let mk_padded_wrapper = |wid, sid| -> LayoutBox {
        // padding-top:20 绿底 wrapper，唯一 in-flow 子 = spanner h70（margin 穿透
        // gate：wrapper mt/mb=0 == 子 mt/mb=0）。
        let mut w = LayoutBox {
            node_id: Some(wid),
            height: 90.0,
            content_height: 70.0,
            padding_top: 20.0,
            is_block_level: true,
            ..Default::default()
        };
        w.children.push(LayoutBox {
            node_id: Some(sid),
            height: 70.0,
            content_height: 70.0,
            ..Default::default()
        });
        w
    };

    let info = ColumnInfo {
        count: 2,
        column_width: 50.0,
        gap: 0.0,
        sequential_fill: false,
    };
    let mut container = LayoutBox {
        node_id: Some(container_id),
        content_width: 100.0,
        is_block_level: true,
        ..Default::default()
    };
    // R4267 容器高写回 gate 按「taffy 未碎片化堆叠值 → 真收缩」建模：pin 预置
    // 堆叠值 130（40+90，真实管线 taffy 值），验证写回收缩到 100。
    container.content_height = 130.0;
    container.height = 130.0;
    container.children.push(LayoutBox {
        node_id: Some(a_id),
        height: 40.0,
        content_height: 40.0,
        is_block_level: true,
        ..Default::default()
    });
    container.children.push(mk_padded_wrapper(wrapper_id, spanner_id));

    assert!(
        try_flatten_nested_spanner_wrappers(&mut container, &info, &container_styles, false),
        "padded wrapper（唯一 in-flow 子即 spanner）须扁平化（span-all-013）"
    );
    // wrapper 重定位到 pre-fragment：高 = padding 带 20；spanner 子全宽 100、清 cso。
    let b = &container.children[1];
    assert!(
        (b.height - 20.0).abs() < 0.01,
        "wrapper 高 = padding 带 20（pre-fragment），实际 {}",
        b.height
    );
    let s = &b.children[0];
    assert!(
        (s.width - 100.0).abs() < 0.01,
        "扁平化后 spanner 须全宽（容器内容宽 100），实际 {}",
        s.width
    );
    assert!(
        s.column_span_offsets.is_empty(),
        "扁平化 spanner 须清 cso（spanner 按常规盒绘制）"
    );
    // 容器高 = pre 段均衡 30 + spanner 70 = 100（恰盖 100×100 红底的关键）。
    assert!(
        (container.content_height - 100.0).abs() < 0.01,
        "容器高 100（段 30 + spanner 70），实际 {}",
        container.content_height
    );

    // 负控制：wrapper 含 spanner 前普通子（非「唯一 in-flow 子即 spanner」形态，
    // slice-1 不覆盖 → 旧路径不扁平化）。
    let mut neg_wrapper = LayoutBox {
        node_id: Some(neg_wrapper_id),
        height: 100.0,
        content_height: 80.0,
        padding_top: 20.0,
        is_block_level: true,
        ..Default::default()
    };
    neg_wrapper.children.push(LayoutBox {
        node_id: Some(pre_id),
        height: 10.0,
        content_height: 10.0,
        is_block_level: true,
        ..Default::default()
    });
    neg_wrapper.children.push(LayoutBox {
        node_id: Some(spanner2_id),
        height: 70.0,
        content_height: 70.0,
        ..Default::default()
    });
    let mut container2 = LayoutBox {
        node_id: Some(doc.create_element("div")),
        content_width: 100.0,
        is_block_level: true,
        ..Default::default()
    };
    container2.children.push(neg_wrapper);
    assert!(
        !try_flatten_nested_spanner_wrappers(&mut container2, &info, &styles, false),
        "padded wrapper 含 spanner 前普通子不得扁平化（slice-1 未覆盖）"
    );
}

/// R5584：wrap 行模型 balance 末行余量平衡（css-multicol §3.3 balancing）。
/// column-height-003 oracle：180px 子 → [50,50,50,30] 重切为 [50,50,40,40]
///（首行填满到约束高，余量 80 在下一行平衡），绿精确覆盖两行无缝隙。
#[test]
fn rebalance_wrap_last_row_balances_remainder() {
    let mut cols = vec![
        vec![ColumnFragment {
            child_idx: 0,
            fragment_y_offset: 0.0,
            visual_height: 50.0,
        }],
        vec![ColumnFragment {
            child_idx: 0,
            fragment_y_offset: 50.0,
            visual_height: 50.0,
        }],
        vec![ColumnFragment {
            child_idx: 0,
            fragment_y_offset: 100.0,
            visual_height: 50.0,
        }],
        vec![ColumnFragment {
            child_idx: 0,
            fragment_y_offset: 150.0,
            visual_height: 30.0,
        }],
    ];
    rebalance_wrap_last_row(&mut cols, 2);
    assert_eq!(cols.len(), 4);
    assert!((cols[2][0].fragment_y_offset - 100.0).abs() < 0.01 && (cols[2][0].visual_height - 40.0).abs() < 0.01);
    assert!((cols[3][0].fragment_y_offset - 140.0).abs() < 0.01 && (cols[3][0].visual_height - 40.0).abs() < 0.01);
}

/// R5584：ragged 末行（末行不足 col_count 列）同样重切到平衡高。
/// [50,50,30] count=2 → 末行 [30] → [15,15]。
#[test]
fn rebalance_wrap_last_row_handles_ragged_tail() {
    let mut cols = vec![
        vec![ColumnFragment {
            child_idx: 0,
            fragment_y_offset: 0.0,
            visual_height: 50.0,
        }],
        vec![ColumnFragment {
            child_idx: 0,
            fragment_y_offset: 50.0,
            visual_height: 50.0,
        }],
        vec![ColumnFragment {
            child_idx: 0,
            fragment_y_offset: 100.0,
            visual_height: 30.0,
        }],
    ];
    rebalance_wrap_last_row(&mut cols, 2);
    assert_eq!(cols.len(), 4, "末行重切到 col_count 列");
    assert!((cols[2][0].visual_height - 15.0).abs() < 0.01);
    assert!((cols[3][0].fragment_y_offset - 115.0).abs() < 0.01 && (cols[3][0].visual_height - 15.0).abs() < 0.01);
}

/// R5584：单行分配无末行余量，重切 no-op。
#[test]
fn rebalance_wrap_last_row_single_row_noop() {
    let mut cols = vec![
        vec![ColumnFragment {
            child_idx: 0,
            fragment_y_offset: 0.0,
            visual_height: 50.0,
        }],
        vec![ColumnFragment {
            child_idx: 0,
            fragment_y_offset: 50.0,
            visual_height: 50.0,
        }],
    ];
    let before = cols.clone();
    rebalance_wrap_last_row(&mut cols, 2);
    assert_eq!(cols, before);
}

/// R5585（css-multicol-2 #cwr × column-height-024）：wrap 语境超高子（40 > 列高 20）
/// 跨列续切须越过 col_count（旧界 `current_col < col_count` 吞 frag2 → 白柱右半缺失
/// 0.20%）；且续片恰填末列后不再 push 尾随空列（rows 多计一行，容器高 120→145）。
#[test]
fn wrap_breaking_fragments_oversized_child_past_col_count() {
    let children: Vec<(usize, f32)> = (0..9).map(|i| (i, if i == 8 { 40.0 } else { 1.0 })).collect();
    let forced: Vec<bool> = vec![true; 9];
    let cols = assign_children_to_columns_with_breaking(&children, 2, 20.0, &forced, &[], &[], &[], &[], true);
    assert_eq!(cols.len(), 10, "9 forced-break 子 + 白柱 frag2 = 10 列，无尾随空列");
    for (i, c) in cols.iter().enumerate().take(8) {
        assert_eq!(c.len(), 1, "col{i} 单绿片段");
        assert_eq!(c[0].visual_height, 1.0, "col{i} 绿 1px");
    }
    assert_eq!(
        cols[8],
        vec![ColumnFragment {
            child_idx: 8,
            fragment_y_offset: 0.0,
            visual_height: 20.0
        }],
        "白柱 frag1 落 col8（row5 左列）"
    );
    assert_eq!(
        cols[9],
        vec![ColumnFragment {
            child_idx: 8,
            fragment_y_offset: 20.0,
            visual_height: 20.0
        }],
        "白柱 frag2 落 col9（row5 右列）——旧列界吞片的回归钉"
    );
}
