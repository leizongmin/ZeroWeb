//! table.rs 表格布局回归测试（从 table.rs 抽出，保持 2000 行约束）。

use super::*;
// R964：count_col_elements 抽到 table_grid 模块。
// R1718：collect_col_widths 同模块。
use crate::table_grid::{collect_col_widths, count_col_elements};
use std::collections::HashMap;
use std::rc::Rc;
use zero_css_parser::values::{DisplayValue, VisibilityValue};
use zero_dom::Document;
use zero_style_system::ComputedStyle;

/// CSS §17.2.1：display:table 的连续直接 table-cell 子元素应合并到同一个
/// 匿名 table-row（水平多列），而非每个 cell 各占一行。回归 subpixel-table-cell-width-001。
#[test]
fn test_build_grid_consecutive_direct_cells_share_one_row() {
    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cell1_id = doc.create_element("div");
    let cell2_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    styles.insert(table_id, ts);
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    styles.insert(cell1_id, cs.clone());
    styles.insert(cell2_id, cs);

    let table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![
            LayoutBox {
                node_id: Some(cell1_id),
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(cell2_id),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);

    // 2 个直接 cell → 1 个匿名行（2 列），而非 2 行各 1 列
    assert_eq!(
        grid.rows.len(),
        1,
        "consecutive direct cells should share one anonymous row"
    );
    assert_eq!(grid.col_count, 2, "two cells should produce 2 columns");
    let row = &grid.rows[0];
    assert!(row.is_anonymous, "the row wrapping direct cells should be anonymous");
    assert_eq!(row.cells.len(), 2);
    assert_eq!(row.cells[0].col_start, 0);
    assert_eq!(row.cells[0].col_end, 1);
    assert_eq!(row.cells[1].col_start, 1);
    assert_eq!(row.cells[1].col_end, 2);
    // cell.child_index 指向 table_box.children（配合 is_anonymous 导航）
    assert_eq!(row.cells[0].child_index, 0);
    assert_eq!(row.cells[1].child_index, 1);
}

/// CSS Tables §4.1：table-row 上 `visibility:collapse` 的行应被标记为折叠
/// （高度为 0、不贡献 border-spacing）。镜像列折叠 `detect_collapsed_columns`。
/// 匿名行（无 table-row 元素）不可折叠。
#[test]
fn test_build_grid_detects_collapsed_rows() {
    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let row1_id = doc.create_element("div");
    let row2_id = doc.create_element("div");
    let cell1_id = doc.create_element("div");
    let cell2_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    styles.insert(table_id, ts);

    let mut row1_style = ComputedStyle::default();
    row1_style.display = DisplayValue::TableRow;
    styles.insert(row1_id, row1_style);

    let mut row2_style = ComputedStyle::default();
    row2_style.display = DisplayValue::TableRow;
    row2_style.visibility = VisibilityValue::Collapse; // 第 2 行折叠
    styles.insert(row2_id, row2_style);

    let cell_style = {
        let mut cs = ComputedStyle::default();
        cs.display = DisplayValue::TableCell;
        cs
    };
    styles.insert(cell1_id, cell_style.clone());
    styles.insert(cell2_id, cell_style);

    let table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![
            LayoutBox {
                node_id: Some(row1_id),
                children: vec![LayoutBox {
                    node_id: Some(cell1_id),
                    ..Default::default()
                }],
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(row2_id),
                children: vec![LayoutBox {
                    node_id: Some(cell2_id),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);

    assert_eq!(grid.rows.len(), 2, "two table-row children → two rows");
    assert!(
        !grid.rows[0].is_anonymous && !grid.rows[1].is_anonymous,
        "table-row children produce non-anonymous rows"
    );
    assert_eq!(
        grid.collapsed_rows,
        vec![false, true],
        "only the 2nd row (visibility:collapse) should be collapsed"
    );
}

/// CSS Tables §4：`<col>`/`<colgroup>` 元素定义网格列。
/// count_col_elements 应统计 colgroup 内 col 的 span 之和，
/// 以及无内部 col 时 colgroup 自身的 span。
#[test]
fn test_count_col_elements() {
    let mut doc = Document::new();
    let mut styles = HashMap::new();

    // 场景 1：colgroup（作为 table 子元素）内含 4 个 col（各 span=1）
    let mut cg1 = make_box(&mut doc, &mut styles, DisplayValue::TableColumnGroup);
    let c1 = make_box(&mut doc, &mut styles, DisplayValue::TableColumn);
    let c2 = make_box(&mut doc, &mut styles, DisplayValue::TableColumn);
    let c3 = make_box(&mut doc, &mut styles, DisplayValue::TableColumn);
    let c4 = make_box(&mut doc, &mut styles, DisplayValue::TableColumn);
    cg1.children = vec![c1, c2, c3, c4];
    let table1 = LayoutBox {
        children: vec![cg1],
        ..Default::default()
    };
    assert_eq!(
        count_col_elements(&table1, &styles, &doc),
        4,
        "colgroup with 4 inner cols"
    );

    // 场景 2：直接 col 子元素（span=2）
    let d1 = make_box(&mut doc, &mut styles, DisplayValue::TableColumn);
    doc.set_attribute(d1.node_id.unwrap(), "span", "2");
    let table2 = LayoutBox {
        children: vec![d1.clone()],
        ..Default::default()
    };
    assert_eq!(count_col_elements(&table2, &styles, &doc), 2, "direct col with span=2");

    // 场景 3：colgroup 无内部 col，自身 span=3
    let cg3 = make_box(&mut doc, &mut styles, DisplayValue::TableColumnGroup);
    doc.set_attribute(cg3.node_id.unwrap(), "span", "3");
    let table3 = LayoutBox {
        children: vec![cg3.clone()],
        ..Default::default()
    };
    assert_eq!(
        count_col_elements(&table3, &styles, &doc),
        3,
        "colgroup span=3, no inner col"
    );

    // 场景 4：无 col 元素（仅 cell）→ 0
    let cell = make_box(&mut doc, &mut styles, DisplayValue::TableCell);
    let table4 = LayoutBox {
        children: vec![cell],
        ..Default::default()
    };
    assert_eq!(count_col_elements(&table4, &styles, &doc), 0, "no col elements");
}

/// 创建一个 display 为 d 的元素，注册 computed style，返回对应 LayoutBox。
fn make_box(doc: &mut Document, styles: &mut HashMap<NodeId, ComputedStyle>, d: DisplayValue) -> LayoutBox {
    let id = doc.create_element("div");
    let mut s = ComputedStyle::default();
    s.display = d;
    styles.insert(id, s);
    LayoutBox {
        node_id: Some(id),
        ..Default::default()
    }
}

/// R289：表格单元格 vertical-align:bottom 应把内容压到 **content 区** 底部，
/// 不溢出到 border 区。回归 background-043（img 偏低 6px = border 之和）。
///
/// 旧实现 `available = cell_box.height - content_height` 用了 border-box 高，
/// 子元素 y 又相对 content box 度量，导致 valign:bottom/middle 把内容推出 content 区
/// （多算 border+padding）。修复后用 `cell_box.content_height`。
#[test]
fn test_table_cell_valign_bottom_stays_in_content_box() {
    use zero_css_parser::values::{LengthValue, VerticalAlignValue};
    use zero_style_system::property::types::BorderStyleValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    // table: height 206px（R89 行高分配会把单元格撑到 ~206 border-box）
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.height = LengthValue::Px(206.0);
    styles.insert(table_id, ts);
    // cell: border 3px 四边 + vertical-align:bottom
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    cs.border_top_width = LengthValue::Px(3.0);
    cs.border_right_width = LengthValue::Px(3.0);
    cs.border_bottom_width = LengthValue::Px(3.0);
    cs.border_left_width = LengthValue::Px(3.0);
    cs.border_top_style = BorderStyleValue::Solid;
    cs.border_right_style = BorderStyleValue::Solid;
    cs.border_bottom_style = BorderStyleValue::Solid;
    cs.border_left_style = BorderStyleValue::Solid;
    cs.vertical_align = VerticalAlignValue::Bottom;
    styles.insert(cell_id, cs);

    // 单元格内一个 15px 高的内容（模拟 background-043 的 <img height=15>）
    let content_box = LayoutBox {
        height: 15.0,
        width: 100.0,
        ..Default::default()
    };
    // cell LayoutBox：border 由 extract_layout 从 taffy 回读，测试直接设
    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        border_top: 3.0,
        border_right: 3.0,
        border_bottom: 3.0,
        border_left: 3.0,
        children: vec![content_box],
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        content_width: 200.0,
        children: vec![cell_box],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    position_cells(&mut table_box, &doc, &grid, &[200.0], 0.0, 0.0, &styles, None, None);

    let cell = &table_box.children[0];
    let content = &cell.children[0];
    // 内容底 = content.y + content.height，应 ≤ cell.content_height（不溢出 content 区到 border）
    let content_bottom = content.y + content.height;
    assert!(
        content_bottom <= cell.content_height + 0.5,
        "valign:bottom content bottom ({content_bottom}) should stay within content_height ({}) \
         (border-box height={}); old bug pushed it ~border past content area",
        cell.content_height,
        cell.height
    );
    // 旧 bug 会把 content_bottom 推到 cell.height（border-box）——明确断言未发生
    assert!(
        content_bottom < cell.height,
        "content bottom ({content_bottom}) must not reach border-box height ({}) \
         (would mean valign used border-box instead of content-box)",
        cell.height
    );
}

/// R1717：text-only table-cell（无 child box，文本经 IFC 在 paint 期渲染）的 vertical-align
/// 内容偏移写入 `cell.valign_offset`，供 paint_text 偏移文本起点。
///
/// 单元格预-extra 高度（text 块高度）= post-extra height − row_extra。本测试构造 cell
/// 初始 height=18（模拟文本块高度）+ table height=120 → row_extra≈102，valign:middle
/// → valign_offset ≈ (content_h − 18)/2。valign:top 不触发（gate 排除）。
#[test]
fn test_table_cell_text_valign_offset_for_text_only_cell() {
    use zero_css_parser::values::{LengthValue, VerticalAlignValue};

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.height = LengthValue::Px(120.0);
    styles.insert(table_id, ts);
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    cs.vertical_align = VerticalAlignValue::Middle;
    styles.insert(cell_id, cs);

    // text-only cell：无 children（文本经 IFC paint 期渲染），初始 height=18 = 文本块高度
    //（content_row_heights 据此算 row_extra；position_cells 随后把 height 撑到 row_height）。
    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        height: 18.0,
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        content_width: 200.0,
        children: vec![cell_box],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    position_cells(&mut table_box, &doc, &grid, &[200.0], 0.0, 0.0, &styles, None, None);

    let cell = &table_box.children[0];
    // valign:middle → 文本居中，offset ≈ (content_height − text_h)/2 = (120−18)/2 = 51
    assert!(
        cell.valign_offset > 40.0 && cell.valign_offset < 60.0,
        "valign:middle text-only cell valign_offset should be ~51 (centered), got {}",
        cell.valign_offset
    );

    // valign:top → gate 排除，valign_offset 应保持 0（top 不位移文本）
    styles.get_mut(&cell_id).unwrap().vertical_align = VerticalAlignValue::Top;
    let cell_box2 = LayoutBox {
        node_id: Some(cell_id),
        height: 18.0,
        ..Default::default()
    };
    let mut table_box2 = LayoutBox {
        node_id: Some(table_id),
        content_width: 200.0,
        children: vec![cell_box2],
        ..Default::default()
    };
    let grid2 = build_grid(&table_box2, &doc, &styles);
    position_cells(&mut table_box2, &doc, &grid2, &[200.0], 0.0, 0.0, &styles, None, None);
    assert!(
        table_box2.children[0].valign_offset == 0.0,
        "valign:top should not set valign_offset, got {}",
        table_box2.children[0].valign_offset
    );
}

/// R1718：`<colgroup><col width="40%"><col width="30%"><col width="30%">` → 列宽按 %
/// 解析（available_width=300 → 120/90/90）。colgroup 含 col 子时按各 col 的 width 映射。
/// col 无 box，须在 grid 直接读 DOM 属性（compute_column_widths 此前忽略 col width）。
#[test]
fn test_collect_col_widths_resolves_percent_and_px() {
    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cg_id = doc.create_element("div");
    let col0 = doc.create_element("div");
    let col1 = doc.create_element("div"); // 无 width 属性 → None
    let col2 = doc.create_element("div");
    let _ = doc.append_child(root, table_id);
    let _ = doc.append_child(table_id, cg_id);
    let _ = doc.append_child(cg_id, col0);
    let _ = doc.append_child(cg_id, col1);
    let _ = doc.append_child(cg_id, col2);
    doc.set_attribute(col0, "width", "40%");
    doc.set_attribute(col2, "width", "60"); // px（无 %）

    let mut styles = HashMap::new();
    let mk = |d: DisplayValue| {
        let mut s = ComputedStyle::default();
        s.display = d;
        s
    };
    styles.insert(table_id, mk(DisplayValue::Table));
    styles.insert(cg_id, mk(DisplayValue::TableColumnGroup));
    styles.insert(col0, mk(DisplayValue::TableColumn));
    styles.insert(col1, mk(DisplayValue::TableColumn));
    styles.insert(col2, mk(DisplayValue::TableColumn));

    let col = |nid| LayoutBox {
        node_id: Some(nid),
        ..Default::default()
    };
    let colgroup = LayoutBox {
        node_id: Some(cg_id),
        children: vec![col(col0), col(col1), col(col2)],
        ..Default::default()
    };
    let table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![colgroup],
        ..Default::default()
    };

    let widths = collect_col_widths(&table_box, 3, &styles, &doc, 300.0);
    // 40% of 300 = 120，col1 无 width → None，"60" px = 60。
    assert_eq!(widths, vec![Some(120.0), None, Some(60.0)]);
}

#[test]
fn test_collect_col_widths_rejects_non_finite_html_width_attr() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cg_id = doc.create_element("div");
    let col0 = doc.create_element("div");
    let col1 = doc.create_element("div");
    let col2 = doc.create_element("div");
    let _ = doc.append_child(root, table_id);
    let _ = doc.append_child(table_id, cg_id);
    let _ = doc.append_child(cg_id, col0);
    let _ = doc.append_child(cg_id, col1);
    let _ = doc.append_child(cg_id, col2);
    doc.set_attribute(col0, "width", "Infinity");
    doc.set_attribute(col1, "width", "NaNpx");
    doc.set_attribute(col2, "width", "Infinity%");

    let mut styles = HashMap::new();
    let mk = |d: DisplayValue| {
        let mut s = ComputedStyle::default();
        s.display = d;
        s
    };
    styles.insert(table_id, mk(DisplayValue::Table));
    styles.insert(cg_id, mk(DisplayValue::TableColumnGroup));
    let mut col0_style = mk(DisplayValue::TableColumn);
    col0_style.width = LengthValue::Px(48.0);
    styles.insert(col0, col0_style);
    styles.insert(col1, mk(DisplayValue::TableColumn));
    styles.insert(col2, mk(DisplayValue::TableColumn));

    let col = |nid| LayoutBox {
        node_id: Some(nid),
        ..Default::default()
    };
    let table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![LayoutBox {
            node_id: Some(cg_id),
            children: vec![col(col0), col(col1), col(col2)],
            ..Default::default()
        }],
        ..Default::default()
    };

    let widths = collect_col_widths(&table_box, 3, &styles, &doc, 300.0);

    assert_eq!(
        widths,
        vec![Some(48.0), None, None],
        "non-finite HTML width attrs should be ignored before CSS fallback"
    );
}

#[test]
fn test_collect_col_widths_resolves_relative_css_length() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let col_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);
    let _ = doc.append_child(table_id, col_id);

    let mut styles = HashMap::new();
    let mut table_style = ComputedStyle::default();
    table_style.display = DisplayValue::Table;
    styles.insert(table_id, table_style);
    let mut col_style = ComputedStyle::default();
    col_style.display = DisplayValue::TableColumn;
    col_style.font_size = LengthValue::Px(20.0);
    col_style.width = LengthValue::Em(5.0);
    styles.insert(col_id, col_style);

    let table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![LayoutBox {
            node_id: Some(col_id),
            ..Default::default()
        }],
        ..Default::default()
    };

    let widths = collect_col_widths(&table_box, 1, &styles, &doc, 300.0);

    assert_eq!(widths, vec![Some(100.0)], "5em at 20px should resolve to 100px");
}

/// R769：table-cell 建立 BFC（CSS §9.4.1），其首子 margin-top 不应向上穿透单元格
/// 而丢失——BFC 的 margin 不与子元素折叠（§8.3.1）。但 taffy 把单元格按普通 Block
/// 布局，把首子 margin-top 折叠上提到 `cell.margin_top`；自定义表格布局忽略单元格
/// margin → 内容从 content-box 顶（y=0）开始，等量空白留底部（cell_content_height
/// 已按 child.margin_top 计入高度）。`position_cells` 把内容子树下移 `cell.margin_top`，
/// 把顶部留白从底部移到顶部，对齐 Chromium BFC margin 包含语义。
/// 回归 margin-collapse-110/111（chromium Oracle 14.80%→4.75%）。
#[test]
fn test_table_cell_bfc_first_child_margin_top_preserved() {
    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    styles.insert(table_id, ts);
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    styles.insert(cell_id, cs);

    // 单元格内一个 30px 高的内容块，自身 margin-top/bottom = 50px（模拟
    // margin-collapse-110 的 `div { margin: 1em 0 }`）。taffy 折叠后首子 y=0。
    let content_box = LayoutBox {
        height: 30.0,
        width: 100.0,
        margin_top: 50.0,
        margin_bottom: 50.0,
        ..Default::default()
    };
    // cell.margin_top = 50px：taffy 把首子 margin-top 折叠上提到单元格（BFC
    // 单元格应包含此 margin 作顶部留白，而非丢失）。cell_content_height 会按
    // child.margin_top 计入 50 → 总高 130，故下移后仍在 content 区内。
    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        margin_top: 50.0,
        content_width: 100.0,
        children: vec![content_box],
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        content_width: 100.0,
        children: vec![cell_box],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    position_cells(&mut table_box, &doc, &grid, &[100.0], 0.0, 0.0, &styles, None, None);

    let cell = &table_box.children[0];
    let content = &cell.children[0];
    // 首子应被下移 cell.margin_top（BFC 顶部留白），而非停在 y=0（旧 bug 丢失 margin）
    assert_eq!(
        content.y, 50.0,
        "first child should shift down by cell.margin_top (BFC margin containment), \
         got y={}; old behavior left content at y=0 losing the top margin",
        content.y
    );
    // 下移后内容底仍在 content 区内（顶部留白从底部移到顶部，总高不变）
    let content_bottom = content.y + content.height;
    assert!(
        content_bottom <= cell.content_height + 0.5,
        "shifted content bottom ({content_bottom}) must stay within content_height ({})",
        cell.content_height
    );
}

/// R769c：auto-width（shrink-to-fit）`display:table` 的行/单元格宽度须用列宽之和，
/// 而非 taffy 拉伸的容器宽。旧实现 `position_cells` 用 `table_box.content_width`
/// （taffy 对 auto 表拉伸到容器，如 784），早于 `apply_table_size_constraints` 收缩表盒，
/// 致行（背景）保持拉伸宽而表盒收缩——anonymous-table-cell-margin-collapsing 的绿行
/// 渲染 784px 宽（应 ~100）。修复：`table_content_width = min(content_width, col_sum+spacing)`。
#[test]
fn test_auto_width_table_shrink_to_fit_uses_col_sum_not_container() {
    use zero_css_parser::values::{DisplayValue, LengthValue};

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let row_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table; // 无 width → auto → shrink-to-fit
    styles.insert(table_id, ts);
    let mut rs = ComputedStyle::default();
    rs.display = DisplayValue::TableRow;
    styles.insert(row_id, rs);
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    cs.width = LengthValue::Px(100.0); // 显式 100px cell
    styles.insert(cell_id, cs);

    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        width: 100.0,
        ..Default::default()
    };
    let row_box = LayoutBox {
        node_id: Some(row_id),
        children: vec![cell_box],
        ..Default::default()
    };
    // taffy 对 auto-width 表拉伸到容器宽 784（典型视口填充）
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        content_width: 784.0,
        width: 784.0,
        children: vec![row_box],
        ..Default::default()
    };

    layout_table(&mut table_box, &doc, &styles, Default::default(), None, None);

    // auto-width 表应 shrink-to-fit 到内容（~100），而非保持容器宽 784
    assert!(
        table_box.content_width < 200.0,
        "auto-width table content_width should shrink-to-fit to ~100 (col sum), got {} \
         (old bug kept taffy's stretched 784)",
        table_box.content_width
    );
}

/// CSS §17.6.1（separated borders model）：border-spacing 不仅分隔相邻 cell，还构成
/// 表格四边周界（外缘 cell 与 table 边缘之间）。旧实现只计列间 spacing，漏掉周界 → 带
/// border-spacing 的表尺寸偏小（visibility-collapse-border-spacing-002：1 列 100px +
/// spacing 50 → 应 200px，旧实现 100px）。同时空 cell（无内容）行高应为 0——chromium 对
/// 空 cell 不应用 strut（旧 20px 默认致带 border-spacing 的空表/折叠行表尺寸偏大）。
#[test]
fn test_separated_border_spacing_perimeter_and_empty_row_zero() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let row_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table; // 默认 border-collapse: separate
    ts.border_spacing.horizontal = 50.0;
    ts.border_spacing.vertical = 100.0;
    styles.insert(table_id, ts);
    let mut rs = ComputedStyle::default();
    rs.display = DisplayValue::TableRow;
    styles.insert(row_id, rs);
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    cs.width = LengthValue::Px(100.0); // 显式 100px 列宽
    styles.insert(cell_id, cs);

    // 空 cell（无子内容）
    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        width: 100.0,
        height: 0.0,
        ..Default::default()
    };
    let row_box = LayoutBox {
        node_id: Some(row_id),
        children: vec![cell_box],
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        content_width: 784.0,
        width: 784.0,
        children: vec![row_box],
        ..Default::default()
    };

    layout_table(&mut table_box, &doc, &styles, Default::default(), None, None);

    // 周界 spacing：左 50 + cell 100 + 右 50 = 200（旧实现仅 100，漏周界）
    assert!(
        (table_box.content_width - 200.0).abs() < 1.0,
        "separated-border table content_width should include perimeter spacing (50+100+50=200), \
         got {} (old impl gave 100, missing perimeter)",
        table_box.content_width,
    );
    // 空 cell 行高 0（无 strut）+ 上下周界 spacing 100+100 = 200
    assert!(
        (table_box.content_height - 200.0).abs() < 1.0,
        "empty-cell row should be 0 (no strut) + top/bottom perimeter spacing 100+100=200, \
         got {} (old impl added 20px strut)",
        table_box.content_height,
    );
}

/// separated 边框模型：指定高度的空 `<tr>`（无 cell，如 Hacker News spacer 行）
/// 仍是真实行盒，占据行位并计入表高；不能像 collapse 的 R5288 那样丢弃。
#[test]
fn test_separated_empty_row_with_specified_height_occupies_space() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("table");
    let row1_id = doc.create_element("tr");
    let cell1_id = doc.create_element("td");
    let spacer_id = doc.create_element("tr");
    let row2_id = doc.create_element("tr");
    let cell2_id = doc.create_element("td");
    for (p, c) in [
        (root, table_id),
        (table_id, row1_id),
        (row1_id, cell1_id),
        (table_id, spacer_id),
        (table_id, row2_id),
        (row2_id, cell2_id),
    ] {
        let _ = doc.append_child(p, c);
    }

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.border_collapse = zero_style_system::BorderCollapseValue::Separate;
    styles.insert(table_id, ts);
    for row_id in [row1_id, row2_id] {
        let mut rs = ComputedStyle::default();
        rs.display = DisplayValue::TableRow;
        styles.insert(row_id, rs);
    }
    let mut ss = ComputedStyle::default();
    ss.display = DisplayValue::TableRow;
    ss.height = LengthValue::Px(5.0);
    styles.insert(spacer_id, ss);
    for cell_id in [cell1_id, cell2_id] {
        let mut cs = ComputedStyle::default();
        cs.display = DisplayValue::TableCell;
        cs.width = LengthValue::Px(100.0);
        styles.insert(cell_id, cs);
    }

    let cell_box = |id| LayoutBox {
        node_id: Some(id),
        width: 100.0,
        height: 10.0,
        content_width: 100.0,
        content_height: 10.0,
        ..Default::default()
    };
    let row_box = |id, cell_id| LayoutBox {
        node_id: Some(id),
        children: vec![cell_box(cell_id)],
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![
            row_box(row1_id, cell1_id),
            LayoutBox {
                node_id: Some(spacer_id),
                ..Default::default()
            },
            row_box(row2_id, cell2_id),
        ],
        ..Default::default()
    };

    layout_table(&mut table_box, &doc, &styles, Default::default(), None, None);

    assert_eq!(table_box.children.len(), 3);
    assert!(
        (table_box.children[0].y - 0.0).abs() < 0.5,
        "row1 y={}",
        table_box.children[0].y
    );
    assert!(
        (table_box.children[2].y - 15.0).abs() < 0.5,
        "row2 must sit after row1 (10) + spacer (5): got y={}",
        table_box.children[2].y
    );
    assert!(
        (table_box.children[1].height - 5.0).abs() < 0.5,
        "spacer row height should be 5, got {}",
        table_box.children[1].height
    );
    assert!(
        (table_box.content_height - 25.0).abs() < 0.5,
        "table height must include empty spacer row (10+5+10=25), got {}",
        table_box.content_height
    );
}

/// R292：`border-collapse: collapse` 时，表四边缘的 cell border 与 table border
/// 折叠——table border 胜出（更宽）时覆盖 cell border，后者不应再叠加进表尺寸。
/// 旧实现把「列宽含半 cell border（border-center 语义）」+「表 border 整圈」两者
/// 都计入 → 表尺寸偏大（subpixel-collapsed-borders-001 宽多 5px、高多 ~10px）。
///
/// 本用例镜像 subpixel-collapsed-borders-001 几何：1×1 表，table border 5px，
/// cell border 4.95px。期望表 content 宽被扣除外边缘被覆盖的 cell border，
/// 接近 CSS2 §17.6.2 折叠语义的几何（而非旧的双重计入）。
#[test]
fn test_collapse_table_size_deducts_covered_edge_cell_border() {
    use zero_css_parser::values::LengthValue;
    use zero_style_system::property::types::{BorderCollapseValue, BorderStyleValue};

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    // table: border-collapse collapse + 四边 5px border
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.border_collapse = BorderCollapseValue::Collapse;
    styles.insert(table_id, ts);
    // cell: 四边 4.95px border（table border 5 胜出，覆盖 cell 边缘 border）
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    cs.border_top_width = LengthValue::Px(4.95);
    cs.border_right_width = LengthValue::Px(4.95);
    cs.border_bottom_width = LengthValue::Px(4.95);
    cs.border_left_width = LengthValue::Px(4.95);
    cs.border_top_style = BorderStyleValue::Solid;
    cs.border_right_style = BorderStyleValue::Solid;
    cs.border_bottom_style = BorderStyleValue::Solid;
    cs.border_left_style = BorderStyleValue::Solid;
    styles.insert(cell_id, cs);

    // cell LayoutBox：border 由 extract_layout 从 taffy 回读，测试直接设 4.95
    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        border_top: 4.95,
        border_right: 4.95,
        border_bottom: 4.95,
        border_left: 4.95,
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        // table border 5px（extract_layout 回读）
        border_top: 5.0,
        border_right: 5.0,
        border_bottom: 5.0,
        border_left: 5.0,
        children: vec![cell_box],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    assert!(!grid.rows.is_empty(), "grid should have at least one row");

    // 模拟 compute_column_widths 的 collapse 列宽：content(50) + (bl+br)/2 = 54.95
    let col_width = 50.0_f32 + (4.95 + 4.95) / 2.0; // 54.95
    // R5241：行高为边框中心间距（border-box − ½(bt+bb)）——position_cells 半分摊
    // 后的产出形态（旧整 border 口径 59.9 下整扣等价，见 apply_table_size_constraints 注）。
    let total_row_height = 50.0_f32 + (4.95 + 4.95) / 2.0; // 54.95

    apply_table_size_constraints(
        &mut table_box,
        &doc,
        &grid,
        total_row_height,
        &[col_width],
        0.0,
        &styles,
    );

    // 期望：左+右边缘 cell border 被 table border 覆盖 → 扣 (bl+br)/2 = 4.95
    // content_width = col_width(54.95) - 4.95 = 50.0（旧 bug 会留 54.95，多算 ~5px）
    let expected_content_width = 50.0_f32;
    assert!(
        (table_box.content_width - expected_content_width).abs() < 0.5,
        "collapse table content_width ({}) should deduct covered edge cell border to ≈{} \
         (col_width={}); old double-count bug left it at {}",
        table_box.content_width,
        expected_content_width,
        col_width,
        col_width,
    );
    // 期望：顶+底边缘 cell border 被覆盖 → 扣 (bt+bb)/2 = 4.95（R5241 半分摊行高
    // 下的镜像口径；旧整 border 行高下整扣 9.9 代数等价）
    // content_height = row_height(54.95) - 4.95 = 50.0（旧 bug 会留 59.9，多算 ~10px）
    let expected_content_height = 50.0_f32;
    assert!(
        (table_box.content_height - expected_content_height).abs() < 0.5,
        "collapse table content_height ({}) should deduct covered top+bottom cell border to ≈{} \
         (row_height={}); old double-count bug left it at {}",
        table_box.content_height,
        expected_content_height,
        total_row_height,
        total_row_height,
    );
}

/// R5241（CSS2 §17.5.2.1 行高 = 边框中心间距）：collapse 模式行高贡献 =
/// cell border-box − ½(bt+bb)，与列宽半 border 分摊同构。镜像
/// border-conflict-element-001a 几何：1×1 表，td 四边 20px border、空 cell
/// （border-box 高 40）→ 行高 20（旧整 border 口径 40 使表高翻倍）。
/// R5262：真表容器下 cell 盒高同步为边框中心跨度（= 行高 20）——盒缘随格线
/// 原点平移落在格线上（chromium 001e td getBoundingClientRect 40×40 = 整
/// border-box 60 − ½边框 实证）；外缘带由 paint 端外展居中，不再依赖盒高
/// 保留整边框。
#[test]
fn test_collapse_row_height_deducts_half_cell_borders() {
    use zero_css_parser::values::LengthValue;
    use zero_style_system::property::types::{BorderCollapseValue, BorderStyleValue};

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let row_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.border_collapse = BorderCollapseValue::Collapse;
    styles.insert(table_id, ts);
    let mut rs = ComputedStyle::default();
    rs.display = DisplayValue::TableRow;
    styles.insert(row_id, rs);
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    cs.border_top_width = LengthValue::Px(20.0);
    cs.border_right_width = LengthValue::Px(20.0);
    cs.border_bottom_width = LengthValue::Px(20.0);
    cs.border_left_width = LengthValue::Px(20.0);
    cs.border_top_style = BorderStyleValue::Solid;
    cs.border_right_style = BorderStyleValue::Solid;
    cs.border_bottom_style = BorderStyleValue::Solid;
    cs.border_left_style = BorderStyleValue::Solid;
    styles.insert(cell_id, cs);

    // cell border-box 高 40（空内容 + 四边 20 border），列宽 20（边框中心间距）
    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        border_top: 20.0,
        border_right: 20.0,
        border_bottom: 20.0,
        border_left: 20.0,
        height: 40.0,
        ..Default::default()
    };
    let row_box = LayoutBox {
        node_id: Some(row_id),
        children: vec![cell_box],
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![row_box],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    position_cells(&mut table_box, &doc, &grid, &[20.0], 0.0, 0.0, &styles, None, None);

    let row = &table_box.children[0];
    assert!(
        (row.height - 20.0).abs() < 0.5,
        "collapse row height should be border-box 40 − ½(20+20) = 20, got {} (old full-border \
         model kept 40 and doubled the table height)",
        row.height
    );
    let cell = &row.children[0];
    assert!(
        (cell.height - 20.0).abs() < 0.5,
        "cell box height = border-center span (row height 20, chromium 001e cell 40×40 vs \
         border-box 60), got {}",
        cell.height
    );
}

/// R5583（CSS Tables §4.3 行塌缩×跨行 cell）：cell 跨越含 collapse 行时有效
/// span 裁剪到非塌缩段——cell 内容高**不抬升起始行**（行保持指定高，内容溢出；
/// driving: WPT align-content-table-cell-002..005：td rowspan=2 内容 600 +
/// tr height 300 + 塌缩尾行，行高应 300 而非 600）。cell 盒由 k215 装配 Σ 终高
/// （300+0）自然裁到非塌缩段。负控制：无 collapse 行时内容照旧抬行（600）。
#[test]
fn test_collapse_span_cell_content_not_inflate_start_row() {
    use zero_css_parser::values::LengthValue;

    let build = |collapsed: bool| {
        let mut doc = Document::new();
        let root = doc.root();
        let table_id = doc.create_element("div");
        let row1_id = doc.create_element("div");
        let row2_id = doc.create_element("div");
        let cell_id = doc.create_element("div");
        let _ = doc.append_child(root, table_id);
        doc.set_attribute(cell_id, "rowspan", "2");

        let mut styles = HashMap::new();
        let mut ts = ComputedStyle::default();
        ts.display = DisplayValue::Table;
        styles.insert(table_id, ts);
        let mut r1s = ComputedStyle::default();
        r1s.display = DisplayValue::TableRow;
        r1s.height = LengthValue::Px(300.0);
        styles.insert(row1_id, r1s);
        let mut r2s = ComputedStyle::default();
        r2s.display = DisplayValue::TableRow;
        if collapsed {
            r2s.visibility = VisibilityValue::Collapse;
        }
        styles.insert(row2_id, r2s);
        let mut cs = ComputedStyle::default();
        cs.display = DisplayValue::TableCell;
        styles.insert(cell_id, cs);

        let table_box = LayoutBox {
            node_id: Some(table_id),
            children: vec![
                LayoutBox {
                    node_id: Some(row1_id),
                    children: vec![LayoutBox {
                        node_id: Some(cell_id),
                        height: 600.0,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                LayoutBox {
                    node_id: Some(row2_id),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        (doc, styles, table_box)
    };

    // 正控制：塌缩尾行 → 起始行保 300、cell 裁到非塌缩段
    let (doc, styles, mut table_box) = build(true);
    let grid = build_grid(&table_box, &doc, &styles);
    assert_eq!(grid.rows.len(), 2, "two tr → two grid rows");
    assert!(
        grid.collapsed_rows.get(1).copied().unwrap_or(false),
        "row 2 (visibility:collapse) should be detected as collapsed"
    );
    position_cells(&mut table_box, &doc, &grid, &[50.0], 0.0, 0.0, &styles, None, None);
    let row1 = &table_box.children[0];
    assert!(
        (row1.height - 300.0).abs() < 0.5,
        "spanning cell content (600) must not inflate row 1 past its specified 300 when the \
         span covers a collapsed row, got {}",
        row1.height
    );
    let cell = &row1.children[0];
    assert!(
        (cell.height - 300.0).abs() < 0.5,
        "k215 assembly should clip the spanning cell to the non-collapsed span (300+0), got {}",
        cell.height
    );

    // 负控制：无 collapse → 内容照旧抬行（600），gate 未误伤普通跨行 cell
    let (doc, styles, mut table_box) = build(false);
    let grid = build_grid(&table_box, &doc, &styles);
    position_cells(&mut table_box, &doc, &grid, &[50.0], 0.0, 0.0, &styles, None, None);
    let row1 = &table_box.children[0];
    assert!(
        (row1.height - 600.0).abs() < 0.5,
        "without collapse the spanning cell content still inflates row 1 to 600, got {}",
        row1.height
    );
}

/// R5262（CSS2 §17.6.2 collapse 带几何）：真表容器格线原点平移 + cell 盒边框
/// 中心跨度 + 表盒 edge 每缘 max。镜像 border-conflict-element-001e test 表：
/// table（红框 20）> tbody > 3 行 × 4 空 td（border 20 + padding 10，taffy
/// border-box 高 60），列宽 40。chromium 探针真值：表 180×140、td border-box
/// 40×40 起排于表盒 +10（tbody 盒 content 帧 −10、高 120）、行高 40。
#[test]
fn test_collapse_grid_origin_real_table_geometry() {
    use zero_css_parser::values::LengthValue;
    use zero_style_system::property::types::BorderCollapseValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("table");
    let rg_id = doc.create_element("tbody");
    let _ = doc.append_child(root, table_id);
    let _ = doc.append_child(table_id, rg_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.border_collapse = BorderCollapseValue::Collapse;
    styles.insert(table_id, ts);
    let mut rgs = ComputedStyle::default();
    rgs.display = DisplayValue::TableRowGroup;
    styles.insert(rg_id, rgs);

    // 3 行 × 4 cell，全部带 20px border + 10px padding（taffy border-box 高 60）
    let mut row_ids = Vec::new();
    let mut cell_ids = Vec::new();
    for _r in 0..3 {
        let row_id = doc.create_element("tr");
        let _ = doc.append_child(rg_id, row_id);
        row_ids.push(row_id);
        let mut rs = ComputedStyle::default();
        rs.display = DisplayValue::TableRow;
        styles.insert(row_id, rs);
        for _c in 0..4 {
            let cell_id = doc.create_element("td");
            let _ = doc.append_child(row_id, cell_id);
            cell_ids.push(cell_id);
            let mut cs = ComputedStyle::default();
            cs.display = DisplayValue::TableCell;
            cs.border_top_width = LengthValue::Px(20.0);
            cs.border_right_width = LengthValue::Px(20.0);
            cs.border_bottom_width = LengthValue::Px(20.0);
            cs.border_left_width = LengthValue::Px(20.0);
            cs.padding_top = LengthValue::Px(10.0);
            cs.padding_right = LengthValue::Px(10.0);
            cs.padding_bottom = LengthValue::Px(10.0);
            cs.padding_left = LengthValue::Px(10.0);
            styles.insert(cell_id, cs);
        }
    }

    let mut cell_proto = LayoutBox {
        border_top: 20.0,
        border_right: 20.0,
        border_bottom: 20.0,
        border_left: 20.0,
        padding_top: 10.0,
        padding_right: 10.0,
        padding_bottom: 10.0,
        padding_left: 10.0,
        ..Default::default()
    };
    let mut rows = Vec::new();
    for (r, &row_id) in row_ids.iter().enumerate() {
        let cells: Vec<LayoutBox> = (0..4)
            .map(|c| {
                let id = cell_ids[r * 4 + c];
                cell_proto.node_id = Some(id);
                cell_proto.height = 60.0;
                cell_proto.clone()
            })
            .collect();
        rows.push(LayoutBox {
            node_id: Some(row_id),
            children: cells,
            ..Default::default()
        });
    }
    let rg_box = LayoutBox {
        node_id: Some(rg_id),
        children: rows,
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        border_top: 20.0,
        border_right: 20.0,
        border_bottom: 20.0,
        border_left: 20.0,
        children: vec![rg_box],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    position_cells(
        &mut table_box,
        &doc,
        &grid,
        &[40.0, 40.0, 40.0, 40.0],
        0.0,
        0.0,
        &styles,
        None,
        None,
    );

    // 表盒 180×140（Fix 1 edge 每缘 max：edge_w = 20+20；R5241 outer 半带 = 0，
    // 表框 ≥ cell 框 → covered）
    assert!(
        (table_box.width - 180.0).abs() < 0.5 && (table_box.height - 140.0).abs() < 0.5,
        "table border-box 180×140 (chromium probe), got {}×{}",
        table_box.width,
        table_box.height
    );
    // 行组盒 content 帧 (−10, −10)、高 120（格线原点平移）
    let rg = &table_box.children[0];
    assert!(
        (rg.x - (-10.0)).abs() < 0.5 && (rg.y - (-10.0)).abs() < 0.5 && (rg.height - 120.0).abs() < 0.5,
        "rowgroup at (−10,−10) h=120 (band center = table+10), got ({},{}) h={}",
        rg.x,
        rg.y,
        rg.height
    );
    for row in &rg.children {
        assert!(
            (row.height - 40.0).abs() < 0.5,
            "row height = border-center span 40, got {}",
            row.height
        );
        for cell in &row.children {
            assert!(
                (cell.height - 40.0).abs() < 0.5,
                "td border-box 40×40 at band center (chromium getBoundingClientRect), got h={}",
                cell.height
            );
        }
    }
    // 首行 cells 落行帧 x 0/40/80/120（行组已承载 −10 平移）
    let first_row = &rg.children[0];
    for (i, cell) in first_row.children.iter().enumerate() {
        assert!(
            (cell.x - (i as f32 * 40.0)).abs() < 0.5,
            "td{} x = {} in row frame",
            i,
            i as f32 * 40.0
        );
    }
}

/// R5262 门禁：格线原点平移与 cell 盒高跨度仅适用于**真表容器**（display:table
/// 的实际节点）。匿名 table 根（node_id None，body 下裸 table-cell 的 R5208/R5209
/// retrofit 形态，line-box-direction-srl-055 实证域）保持 legacy 几何——cell 盒
/// 保留整 border-box 高、无 +½外缘带平移。
#[test]
fn test_collapse_grid_origin_skips_anon_root() {
    use zero_css_parser::values::LengthValue;
    use zero_style_system::property::types::{BorderCollapseValue, BorderStyleValue};

    let mut doc = Document::new();
    let root = doc.root();
    let row_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let _ = doc.append_child(root, row_id);
    let _ = doc.append_child(row_id, cell_id);

    let mut styles = HashMap::new();
    let mut rs = ComputedStyle::default();
    rs.display = DisplayValue::TableRow;
    rs.border_collapse = BorderCollapseValue::Collapse;
    styles.insert(row_id, rs);
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    cs.border_top_width = LengthValue::Px(20.0);
    cs.border_right_width = LengthValue::Px(20.0);
    cs.border_bottom_width = LengthValue::Px(20.0);
    cs.border_left_width = LengthValue::Px(20.0);
    cs.border_top_style = BorderStyleValue::Solid;
    cs.border_right_style = BorderStyleValue::Solid;
    cs.border_bottom_style = BorderStyleValue::Solid;
    cs.border_left_style = BorderStyleValue::Solid;
    styles.insert(cell_id, cs);

    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        border_top: 20.0,
        border_right: 20.0,
        border_bottom: 20.0,
        border_left: 20.0,
        height: 40.0,
        ..Default::default()
    };
    let row_box = LayoutBox {
        node_id: Some(row_id),
        children: vec![cell_box],
        ..Default::default()
    };
    // 匿名 table 根：node_id None（R5202 形态，样式不可查 → grid_shift_ok = false）
    let mut table_box = LayoutBox {
        node_id: None,
        is_anon_table_root: true,
        children: vec![row_box],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    position_cells(&mut table_box, &doc, &grid, &[20.0], 0.0, 0.0, &styles, None, None);

    let row = &table_box.children[0];
    let cell = &row.children[0];
    assert!(
        (cell.height - 40.0).abs() < 0.5,
        "anon-root retrofit keeps R5241 guard: cell box keeps full border-box height 40, got {}",
        cell.height
    );
    assert!(
        (cell.x - 0.0).abs() < 0.5 && (cell.y - 0.0).abs() < 0.5,
        "anon-root retrofit has no grid origin shift, got ({},{})",
        cell.x,
        cell.y
    );
}

/// R5241（CSS2 §17.6.2.1）：cell 边框胜出（> table 自身边框）的表边缘，胜出边框
/// 外半伸出到边框中心距之外 → 计入表 border-box。镜像 border-conflict-element-001a
/// 单 cell 几何：表无自身边框，td 四边 20px border、空 cell → 列宽/行高 20（中心
/// 距），表 border-box = 20 + 外半 10+10 = 40（chromium 一致；旧实现缺外缘 20×20）。
#[test]
fn test_collapse_table_size_adds_won_outer_cell_border_halves() {
    // R5282 默认回退 border-center 后，本测锚定 winner-center 外半入账，经测试缝启用。
    crate::table::set_winner_center_test(true);
    use zero_css_parser::values::LengthValue;
    use zero_style_system::property::types::{BorderCollapseValue, BorderStyleValue};

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.border_collapse = BorderCollapseValue::Collapse;
    styles.insert(table_id, ts);
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    cs.border_top_width = LengthValue::Px(20.0);
    cs.border_right_width = LengthValue::Px(20.0);
    cs.border_bottom_width = LengthValue::Px(20.0);
    cs.border_left_width = LengthValue::Px(20.0);
    cs.border_top_style = BorderStyleValue::Solid;
    cs.border_right_style = BorderStyleValue::Solid;
    cs.border_bottom_style = BorderStyleValue::Solid;
    cs.border_left_style = BorderStyleValue::Solid;
    styles.insert(cell_id, cs);

    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        border_top: 20.0,
        border_right: 20.0,
        border_bottom: 20.0,
        border_left: 20.0,
        height: 40.0,
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![cell_box],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);

    // 边框中心距口径（compute_column_widths auto cell / position_cells 半分摊产出）
    let col_width = 20.0_f32;
    let total_row_height = 20.0_f32;
    apply_table_size_constraints(
        &mut table_box,
        &doc,
        &grid,
        total_row_height,
        &[col_width],
        0.0,
        &styles,
    );

    // R5282 winner-center：border-box = extent + 周界胜者外半 = 20 + (10+10) = 40
    //（与 R5241 口径同一结果）；外半带由 content 盒吸收（pb=0）→ content = 40，
    // 格线落 content 帧 10/30，cell 带居中格线。
    assert!(
        (table_box.width - 40.0).abs() < 0.5 && (table_box.height - 40.0).abs() < 0.5,
        "collapse table border-box should be extent 20 + won outer halves 10+10 = 40, \
         got {}x{}",
        table_box.width,
        table_box.height
    );
    assert!(
        (table_box.content_width - 40.0).abs() < 0.5 && (table_box.content_height - 40.0).abs() < 0.5,
        "winner-center content box absorbs outer halves (pb=0): content = extent + outer = 40, \
         got content={}x{}",
        table_box.content_width,
        table_box.content_height
    );
}

#[test]
fn test_table_min_width_relative_length_expands_content_width() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut table_style = ComputedStyle::default();
    table_style.display = DisplayValue::Table;
    table_style.font_size = LengthValue::Px(20.0);
    table_style.min_width = LengthValue::Em(10.0);
    styles.insert(table_id, table_style);

    let mut cell_style = ComputedStyle::default();
    cell_style.display = DisplayValue::TableCell;
    styles.insert(cell_id, cell_style);

    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        width: 50.0,
        height: 20.0,
        content_width: 50.0,
        content_height: 20.0,
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![cell_box],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    apply_table_size_constraints(&mut table_box, &doc, &grid, 20.0, &[50.0], 0.0, &styles);

    assert_eq!(
        table_box.content_width, 200.0,
        "table min-width:10em at 20px should expand content width to 200"
    );
}

#[test]
fn test_table_min_width_relative_length_expands_auto_columns() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut table_style = ComputedStyle::default();
    table_style.display = DisplayValue::Table;
    table_style.font_size = LengthValue::Px(20.0);
    table_style.min_width = LengthValue::Em(10.0);
    styles.insert(table_id, table_style);

    let mut cell_style = ComputedStyle::default();
    cell_style.display = DisplayValue::TableCell;
    styles.insert(cell_id, cell_style);

    let content = LayoutBox {
        width: 50.0,
        ..Default::default()
    };
    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        children: vec![content],
        ..Default::default()
    };
    let table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![cell_box],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    let (col_widths, _auto_shrunk, _spec_clamped) =
        compute_column_widths_inner(&table_box, &grid, &styles, &doc, Default::default(), None, None);

    assert_eq!(col_widths.len(), 1);
    assert!(
        (col_widths[0] - 200.0).abs() < 2.0,
        "table min-width:10em at 20px should expand auto column to 200, got {}",
        col_widths[0]
    );
}

/// R4298（CSS2 §17.5.2）：显式 width 表的列宽总和超出可用宽时按比例压缩
/// （auto 布局此前缺失压缩臂，表格溢出包含块）。3×280 列 / width:360 表 → 各 120；
/// auto_shrunk 标志驱动 cell content 压缩后重排（table_cell_content 重测）。
#[test]
fn test_r4298_explicit_width_table_shrinks_overflowing_columns() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("table");
    let cell1 = doc.create_element("td");
    let cell2 = doc.create_element("td");
    let cell3 = doc.create_element("td");
    let _ = doc.append_child(root, table_id);
    for c in [&cell1, &cell2, &cell3] {
        let _ = doc.append_child(table_id, *c);
    }

    let mut styles = HashMap::new();
    let mut table_style = ComputedStyle::default();
    table_style.display = DisplayValue::Table;
    // 显式 width:360（content_width 由调用方置 360）
    table_style.width = LengthValue::Px(360.0);
    styles.insert(table_id, table_style);
    let mut content_ids = Vec::new();
    for c in [&cell1, &cell2, &cell3] {
        let mut cs = ComputedStyle::default();
        cs.display = DisplayValue::TableCell;
        styles.insert(*c, cs);
        // cell 内容块（显式 width:280）——intrinsic 取子显式宽 280
        //（夹具重点是压缩数学；intrinsic 测量路径由真实 corpus 覆盖）
        let content_id = doc.create_element("div");
        let _ = doc.append_child(*c, content_id);
        let mut bs = ComputedStyle::default();
        bs.display = DisplayValue::Block;
        bs.width = LengthValue::Px(280.0);
        styles.insert(content_id, bs);
        content_ids.push(content_id);
    }

    // 每格内容 280 宽（测量端换行后的内容宽），总和 840 > 360。
    // intrinsic 取自 cell **content**（子树 max-content），故子盒承载 280 宽。
    let make_cell = |id: zero_dom::NodeId, content_id: zero_dom::NodeId| LayoutBox {
        node_id: Some(id),
        width: 280.0,
        content_width: 280.0,
        height: 60.0,
        children: vec![LayoutBox {
            node_id: Some(content_id),
            width: 280.0,
            content_width: 280.0,
            height: 60.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let [c1, c2, c3] = [&cell1, &cell2, &cell3];
    let [k1, k2, k3] = [&content_ids[0], &content_ids[1], &content_ids[2]];
    let table_box = LayoutBox {
        node_id: Some(table_id),
        content_width: 360.0,
        width: 360.0,
        children: vec![make_cell(*c1, *k1), make_cell(*c2, *k2), make_cell(*c3, *k3)],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    let (col_widths, auto_shrunk, _spec_clamped) =
        compute_column_widths_inner(&table_box, &grid, &styles, &doc, Default::default(), None, None);

    assert!(auto_shrunk, "840 > 360 应触发压缩");
    assert_eq!(col_widths.len(), 3);
    for (i, w) in col_widths.iter().enumerate() {
        assert!((w - 120.0).abs() < 1.0, "列 {} 应压缩到 120（360/3），实际 {}", i, w);
    }
}

/// `<col>`/`<colgroup>` 的 background-color 应被收集为列背景（CSS Tables §17.5.3）。
/// visibility:collapse 的列跳过，非透明背景列记录 (node_id, x, width)。
#[test]
fn test_collect_table_col_backgrounds() {
    use zero_css_parser::values::{ColorValue, VisibilityValue};
    use zero_style_system::property::types::DisplayValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("table");
    let col1_id = doc.create_element("col"); // red
    let col2_id = doc.create_element("col"); // blue, visibility:collapse
    let col3_id = doc.create_element("col"); // green
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    styles.insert(table_id, ts);
    let mk_col_style = |bg: ColorValue, vis: VisibilityValue| {
        let mut s = ComputedStyle::default();
        s.display = DisplayValue::TableColumn;
        s.background_color = bg;
        s.visibility = vis;
        s
    };
    styles.insert(
        col1_id,
        mk_col_style(ColorValue::Rgba(255, 0, 0, 255), VisibilityValue::Visible),
    );
    styles.insert(
        col2_id,
        mk_col_style(ColorValue::Rgba(0, 0, 255, 255), VisibilityValue::Collapse),
    );
    styles.insert(
        col3_id,
        mk_col_style(ColorValue::Rgba(0, 128, 0, 255), VisibilityValue::Visible),
    );

    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![
            LayoutBox {
                node_id: Some(col1_id),
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(col2_id),
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(col3_id),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // 3 列，col2 折叠；col_widths = [65, 0, 160]（折叠列宽 0）
    let grid = TableGrid {
        rows: Vec::new(),
        col_count: 3,
        collapsed_cols: vec![false, true, false],
        collapsed_rows: Vec::new(),
        empty_row_extra: Vec::new(),
    };
    let col_widths = [65.0f32, 0.0, 160.0];

    collect_table_col_backgrounds(&mut table_box, &grid, &col_widths, 0.0, 0.0, &styles, &doc);

    // 仅 col1(red) 和 col3(green)；col2(blue) 折叠跳过；x/width 镜像单元格定位
    let entries = &table_box.table_col_backgrounds;
    assert_eq!(entries.len(), 2, "collapsed col should be skipped");
    assert_eq!(entries[0].node_id, col1_id, "first entry = col1 (red)");
    assert!(
        (entries[0].origin_x - 0.0).abs() < 0.01 && (entries[0].origin_w - 65.0).abs() < 0.01,
        "col1 x=0 w=65"
    );
    assert_eq!(entries[1].node_id, col3_id, "second entry = col3 (green)");
    // col2 折叠不引入 spacing/位移 → col3 从 x=65 起
    assert!(
        (entries[1].origin_x - 65.0).abs() < 0.01 && (entries[1].origin_w - 160.0).abs() < 0.01,
        "col3 x=65 w=160 (collapsed col2 contributes no offset), got x={} w={}",
        entries[1].origin_x,
        entries[1].origin_w
    );
}

/// §17.6.1 周界 spacing：separated 模式下首列与 table 内容边缘之间有一个
/// border-spacing，col/colgroup 背景列几何起点须与 position_cells 的 cell_x
/// 起点（perimeter_x）一致——fixed-table-layout-022/023：漏加致 col 背景
/// 整体左移一个 spacing。collapse 模式 perimeter 为 0，维持 x=0 起。
#[test]
fn test_collect_table_col_backgrounds_perimeter_spacing() {
    use zero_css_parser::values::ColorValue;
    use zero_style_system::property::types::BorderCollapseValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("table");
    let col1_id = doc.create_element("col");
    let col2_id = doc.create_element("col");
    let _ = doc.append_child(root, table_id);

    let mk_style = |display: DisplayValue, collapse: BorderCollapseValue| {
        let mut s = ComputedStyle::default();
        s.display = display;
        s.border_collapse = collapse;
        s
    };
    let mk_col = |_id, collapse| {
        let mut s = mk_style(DisplayValue::TableColumn, collapse);
        s.background_color = ColorValue::Rgba(255, 0, 0, 255);
        s
    };

    let grid = TableGrid {
        rows: Vec::new(),
        col_count: 2,
        collapsed_cols: vec![false, false],
        collapsed_rows: Vec::new(),
        empty_row_extra: Vec::new(),
    };
    let col_widths = [65.0f32, 160.0];

    // separated：perimeter_x = spacing_x(15)，首列 x 从 15 起、列间再加 15
    let mut styles = HashMap::new();
    styles.insert(table_id, mk_style(DisplayValue::Table, BorderCollapseValue::Separate));
    styles.insert(col1_id, mk_col(col1_id, BorderCollapseValue::Separate));
    styles.insert(col2_id, mk_col(col2_id, BorderCollapseValue::Separate));
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![
            LayoutBox {
                node_id: Some(col1_id),
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(col2_id),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    collect_table_col_backgrounds(&mut table_box, &grid, &col_widths, 15.0, 0.0, &styles, &doc);
    let entries = &table_box.table_col_backgrounds;
    assert_eq!(entries.len(), 2, "both separated cols collected");
    assert!(
        (entries[0].origin_x - 15.0).abs() < 0.01 && (entries[0].origin_w - 65.0).abs() < 0.01,
        "separated col1 x=15 (perimeter) w=65, got x={} w={}",
        entries[0].origin_x,
        entries[0].origin_w
    );
    assert!(
        (entries[1].origin_x - 95.0).abs() < 0.01 && (entries[1].origin_w - 160.0).abs() < 0.01,
        "separated col2 x=95 (15+65+15) w=160, got x={} w={}",
        entries[1].origin_x,
        entries[1].origin_w
    );

    // collapse：perimeter 为 0，维持 x=0 起；列间 spacing 参数与 position_cells
    // 的 cell 推进同口径（§17.6.1 collapse 模式应忽略 border-spacing 为既有
    // 全域口径，cell 推进亦不判模式，不在本锚范围）。
    let mut styles = HashMap::new();
    styles.insert(table_id, mk_style(DisplayValue::Table, BorderCollapseValue::Collapse));
    styles.insert(col1_id, mk_col(col1_id, BorderCollapseValue::Collapse));
    styles.insert(col2_id, mk_col(col2_id, BorderCollapseValue::Collapse));
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![
            LayoutBox {
                node_id: Some(col1_id),
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(col2_id),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    collect_table_col_backgrounds(&mut table_box, &grid, &col_widths, 15.0, 0.0, &styles, &doc);
    let entries = &table_box.table_col_backgrounds;
    assert_eq!(entries.len(), 2, "both collapse-mode cols collected");
    assert!(
        (entries[0].origin_x - 0.0).abs() < 0.01,
        "collapse col1 x=0 (no perimeter), got x={}",
        entries[0].origin_x
    );
    assert!(
        (entries[1].origin_x - 80.0).abs() < 0.01,
        "collapse col2 x=80 (65+spacing, mirrors cell advance), got x={}",
        entries[1].origin_x
    );
}

/// CSS Tables §17.5.2.1：table-layout:fixed + 显式 width 时，内容列宽和若超出 width，
/// 应按比例收缩列到 width（内容溢出 cell 由 cell 的 overflow 裁剪），而非让内容撑宽表格。
/// 回归 table-cell-overflow-auto-scrolled（fixed 表 width:100px 含 200px 内容 div）。
#[test]
fn test_fixed_layout_caps_columns_at_explicit_width_when_content_wider() {
    use zero_css_parser::values::LengthValue;
    use zero_style_system::TableLayoutValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.table_layout = TableLayoutValue::Fixed;
    ts.width = LengthValue::Px(100.0);
    styles.insert(table_id, ts);
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    styles.insert(cell_id, cs);

    // cell 内 200px 宽内容（比 table width 100px 更宽 → 应溢出而非撑宽表）
    let content = LayoutBox {
        width: 200.0,
        ..Default::default()
    };
    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        children: vec![content],
        ..Default::default()
    };
    let table_box = LayoutBox {
        node_id: Some(table_id),
        content_width: 100.0,
        children: vec![cell_box],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    let (col_widths, _auto_shrunk, _spec_clamped) =
        compute_column_widths_inner(&table_box, &grid, &styles, &doc, Default::default(), None, None);

    // 修复前：内容 200px 撑宽列到 ~200；修复后：fixed + width:100px 收缩列到 ~100
    let total: f32 = col_widths.iter().sum();
    assert!(
        (total - 100.0).abs() < 2.0,
        "fixed-layout table (width:100px) with 200px content should cap column sum at ~100, got {}",
        total
    );
}

/// R364：显式 width 列在扩展填满容器时冻结，仅 auto 列吸收剩余空间。
/// CSS Tables auto 布局：显式 width 单元格的列不增长（chromium 行为）。
/// definite-width 表（width:200px）含 width:20px cell + auto cell：20px 列保持 20，
/// auto 列吸收剩余 ~180。修复前按比例扩展会把 20px 列撑到 ~133。
#[test]
fn test_r364_explicit_width_column_frozen_during_expansion() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cell_a = doc.create_element("div"); // width:20px（显式）
    let cell_b = doc.create_element("div"); // width:auto
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.width = LengthValue::Px(200.0); // definite table width → 扩展填满触发
    styles.insert(table_id, ts);
    let mut ca = ComputedStyle::default();
    ca.display = DisplayValue::TableCell;
    ca.width = LengthValue::Px(20.0); // 显式 width
    styles.insert(cell_a, ca);
    let mut cb = ComputedStyle::default();
    cb.display = DisplayValue::TableCell; // width:auto
    styles.insert(cell_b, cb);

    let cell_a_box = LayoutBox {
        node_id: Some(cell_a),
        width: 20.0,
        content_width: 20.0,
        ..Default::default()
    };
    let cell_b_box = LayoutBox {
        node_id: Some(cell_b),
        width: 10.0,
        content_width: 10.0,
        ..Default::default()
    };
    let table_box = LayoutBox {
        node_id: Some(table_id),
        content_width: 200.0,
        children: vec![cell_a_box, cell_b_box],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    let (col_widths, _auto_shrunk, _spec_clamped) =
        compute_column_widths_inner(&table_box, &grid, &styles, &doc, Default::default(), None, None);
    assert_eq!(col_widths.len(), 2, "应有 2 列");
    // 显式 20px 列冻结（不吸收剩余空间），保持 ~20 而非被比例撑大
    assert!(
        (col_widths[0] - 20.0).abs() < 3.0,
        "显式 width:20px 列应冻结在 ~20，got {}",
        col_widths[0]
    );
    // auto 列吸收剩余空间 → ~180（200 - 20）
    assert!(
        (col_widths[1] - 180.0).abs() < 5.0,
        "auto 列应吸收剩余 ~180，got {}",
        col_widths[1]
    );
}

#[test]
fn test_explicit_cell_width_relative_length_freezes_column() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cell_a = doc.create_element("div");
    let cell_b = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut table_style = ComputedStyle::default();
    table_style.display = DisplayValue::Table;
    table_style.width = LengthValue::Px(200.0);
    styles.insert(table_id, table_style);

    let mut cell_a_style = ComputedStyle::default();
    cell_a_style.display = DisplayValue::TableCell;
    cell_a_style.font_size = LengthValue::Px(20.0);
    cell_a_style.width = LengthValue::Em(5.0);
    styles.insert(cell_a, cell_a_style);

    let mut cell_b_style = ComputedStyle::default();
    cell_b_style.display = DisplayValue::TableCell;
    styles.insert(cell_b, cell_b_style);

    let cell_a_box = LayoutBox {
        node_id: Some(cell_a),
        width: 10.0,
        content_width: 10.0,
        ..Default::default()
    };
    let cell_b_box = LayoutBox {
        node_id: Some(cell_b),
        width: 10.0,
        content_width: 10.0,
        ..Default::default()
    };
    let table_box = LayoutBox {
        node_id: Some(table_id),
        content_width: 200.0,
        children: vec![cell_a_box, cell_b_box],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    let (col_widths, _auto_shrunk, _spec_clamped) =
        compute_column_widths_inner(&table_box, &grid, &styles, &doc, Default::default(), None, None);

    assert_eq!(col_widths.len(), 2);
    assert!(
        (col_widths[0] - 100.0).abs() < 1.0,
        "5em at 20px explicit cell width should freeze first column at 100, got {}",
        col_widths[0]
    );
    assert!(
        (col_widths[1] - 100.0).abs() < 1.0,
        "auto column should absorb remaining width, got {}",
        col_widths[1]
    );
}

/// R364b：显式 width 小于单元格 min-content 时，列宽取 max(explicit, min-content)。
/// 显式 3px cell（min-content ~9.6px 来自 compute_cell_intrinsic_width）→ 列宽 ~9.6 而非 3
///（修复前 cell_used_width 显式分支直接返回 explicit，不 floor 到 min-content）。
#[test]
fn test_r364b_explicit_width_floored_at_min_content() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    styles.insert(table_id, ts);
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    cs.width = LengthValue::Px(3.0); // 显式 3px（>= 2.0 阈值 → 走 explicit 分支）< min-content
    styles.insert(cell_id, cs);

    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        width: 3.0,
        content_width: 3.0,
        ..Default::default()
    };
    let table_box = LayoutBox {
        node_id: Some(table_id),
        content_width: 200.0,
        children: vec![cell_box],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    let (col_widths, _auto_shrunk, _spec_clamped) =
        compute_column_widths_inner(&table_box, &grid, &styles, &doc, Default::default(), None, None);
    // 列宽应 floor 到 min-content（~9.6），远大于显式 3px（修复前会返回 3）
    assert!(
        col_widths[0] >= 8.0,
        "显式 width:3px < min-content 时列宽应 floor 到 ~9.6，got {}",
        col_widths[0]
    );
}

/// R702/R679：cell 含 block 子（width ≈ cell width）+ 文本（含大量空白）时，
/// `compute_cell_intrinsic_width` 应返回 `box_content_max_width`（内容 max-content），
/// 而非 `collect_text_length` 把空白也计入的 char_count 估算。修复前：block 子
/// width ≈ cell width 时 else-if 跳过 → 落 text path → char_count（含空白）过大
/// → table 不 shrink-to-fit（margin-collapse-101 table 1446px 溢出 viewport）。
#[test]
fn test_r702_cell_intrinsic_uses_max_content_not_whitespace_charcount() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let inner_id = doc.create_element("div");
    let text_id = doc.create_text_node("A\n\n\n\n\n"); // 「A」+ 大量空白（块间换行）
    let _ = doc.append_child(root, table_id);
    let _ = doc.append_child(table_id, cell_id);
    let _ = doc.append_child(cell_id, inner_id);
    let _ = doc.append_child(inner_id, text_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    styles.insert(table_id, ts);
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    cs.font_size = LengthValue::Px(50.0);
    styles.insert(cell_id, cs);
    let mut inner_style = ComputedStyle::default();
    inner_style.display = DisplayValue::Block;
    inner_style.font_size = LengthValue::Px(50.0);
    styles.insert(inner_id, inner_style);

    // inner.width ≈ cell.width → compute_cell_intrinsic_width 的 else-if（child < cell*0.95）跳过 → text path
    let inner_box = LayoutBox {
        node_id: Some(inner_id),
        width: 778.0,
        content_width: 778.0,
        ..Default::default()
    };
    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        width: 778.0,
        content_width: 778.0,
        children: vec![inner_box],
        ..Default::default()
    };

    let intrinsic = compute_cell_intrinsic_width(&cell_box, &styles, &doc, Default::default(), None);
    // 修复前 char_count = 6 chars × char_width(30) = 180；修复后 box_content_max_width ≈ 「A」宽
    assert!(
        intrinsic < 80.0,
        "cell intrinsic 应用 box_content_max_content（~「A」宽），不应被空白 char_count 撑大，got {}",
        intrinsic
    );
}

#[test]
fn table_cell_direct_text_intrinsic_uses_shaped_advance() {
    struct FixedAdvance;

    impl crate::inline::AdvanceSource for FixedAdvance {
        fn measure(&self, _ch: char, _font_id: Option<u32>, _font_size: f32, _is_ahem: bool) -> f32 {
            9.0
        }
    }

    let mut doc = Document::new();
    let root = doc.root();
    let cell_id = doc.create_element("td");
    let text_id = doc.create_text_node("fi");
    let _ = doc.append_child(root, cell_id);
    let _ = doc.append_child(cell_id, text_id);

    let mut cell_style = ComputedStyle::default();
    cell_style.display = DisplayValue::TableCell;
    cell_style.font_family = vec!["Test".to_string()];
    cell_style.font_size = zero_css_parser::values::LengthValue::Px(32.0);
    let styles = HashMap::from([(cell_id, cell_style)]);
    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        width: 32.0,
        content_width: 32.0,
        padding_left: 3.0,
        padding_right: 2.0,
        border_left: 1.0,
        ..Default::default()
    };
    let source = crate::inline::AdvanceSourceHandle(Rc::new(FixedAdvance));
    let resolver = Rc::new(HashMap::from([("Test".to_string(), 7)]));
    let inline_fonts = crate::inline_finalization::InlineFontContext {
        advance_source: Some(&source),
        resolver: Some(&resolver),
        ..Default::default()
    };

    let intrinsic = compute_cell_intrinsic_width(&cell_box, &styles, &doc, inline_fonts, None);
    assert_eq!(intrinsic, 24.0);
}

/// R2050：`compute_cell_intrinsic_width` 对含显式宽子元素（如 `<td><div style="width:50px">`）
/// 的 cell，应返回 **border-box** 宽度（content + padding + border），与 `box_content_max_width`
/// 文本路径（intrinsic_sizing.rs:143 返回 inner + padding + border）语义一致。修复前漏掉
/// border，致该类 cell 列宽 = content+padding（55）而非 border-box（59），separated 表整体
/// 偏窄、行背景右侧短缺（table-backgrounds-bs-row-001：aqua 行 bg 287 vs ref 303）。
#[test]
fn test_r2050_cell_intrinsic_explicit_child_includes_border() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let cell_id = doc.create_element("td");
    let inner_id = doc.create_element("div");
    let _ = doc.append_child(root, cell_id);
    let _ = doc.append_child(cell_id, inner_id);

    let mut styles = HashMap::new();
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    styles.insert(cell_id, cs);
    let mut inner_style = ComputedStyle::default();
    inner_style.display = DisplayValue::Block;
    inner_style.width = LengthValue::Px(50.0); // 显式宽子元素
    styles.insert(inner_id, inner_style);

    // cell: content 50（来自 inner.width）+ padding (3+2)=5 + border (3+1)=4 = border-box 59。
    let inner_box = LayoutBox {
        node_id: Some(inner_id),
        width: 50.0,
        content_width: 50.0,
        ..Default::default()
    };
    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        width: 50.0,
        content_width: 50.0,
        padding_left: 3.0,
        padding_right: 2.0,
        border_left: 3.0,
        border_right: 1.0,
        children: vec![inner_box],
        ..Default::default()
    };

    let intrinsic = compute_cell_intrinsic_width(&cell_box, &styles, &doc, Default::default(), None);
    // 修复前 = 50 + 5(padding) = 55（漏 border）；修复后 = 50 + 5 + 4 = 59（border-box）。
    assert_eq!(
        intrinsic, 59.0,
        "含显式宽子元素的 cell intrinsic 应为 border-box（content+padding+border=59），got {}",
        intrinsic
    );
}

/// R1131 slice 3：grow_vrl_cell_block_extent 单测。
/// 验证 None scale / rowspan gate / Some scale + text → N×fs 增长 三条路径。
#[test]
fn test_r1131_grow_vrl_cell_block_extent() {
    use zero_css_parser::values::LengthValue;

    // doc：cell 元素 + 文本 "AAAAA"（5 非空白 char）
    let mut doc = Document::new();
    let root = doc.root();
    let cell_id = doc.create_element("td");
    let text_id = doc.create_text_node("AA BB CC DD");
    let _ = doc.append_child(root, cell_id);
    let _ = doc.append_child(cell_id, text_id);

    // styles：cell font_size = 20px
    let mut styles = HashMap::new();
    let mut cs = ComputedStyle::default();
    cs.font_size = LengthValue::Px(20.0);
    styles.insert(cell_id, cs);

    // cb：width=40（taffy 原单字符宽），node_id=cell_id
    let mut cb = LayoutBox::default();
    cb.node_id = Some(cell_id);
    cb.width = 40.0;

    // cell：colspan=1, col [0,1)
    let cell = TableCell {
        child_index: 0,
        colspan: 1,
        rowspan: 1,
        col_start: 0,
        col_end: 1,
        parent_rg_idx: None,
        row_self_cell: false,
        anon_max_width: 0.0,
    };
    let grid = TableGrid {
        rows: vec![],
        col_count: 1,
        collapsed_cols: vec![],
        collapsed_rows: vec![],
        empty_row_extra: Vec::new(),
    };
    let col_widths = [100.0_f32];
    // R1146：新签名取 final_col_widths（已含 cap 分布）+ cap_fired: bool，不再内部 ×scale。
    // 模拟 vrl_cap_scale=0.25 后的 final_col_widths（100×0.25=25）。
    let scaled = [25.0_f32];

    // 1. cap_fired=false → cb.width
    let w = grow_vrl_cell_block_extent(&cb, &cell, &col_widths, false, 0.0, &grid, &styles, &doc);
    assert_eq!(w, 40.0, "cap_fired=false returns cb.width");

    // 2. rowspan>1 → cb.width（gate，避 vrl-006 回归）
    let mut cell_rs = cell.clone();
    cell_rs.rowspan = 2;
    let w = grow_vrl_cell_block_extent(&cb, &cell_rs, &scaled, true, 0.0, &grid, &styles, &doc);
    assert_eq!(w, 40.0, "rowspan>1 gated → cb.width");

    // 3. cap_fired=true + multi-word text → word-based packing 增长。text "AA BB CC DD"
    //    = 4 words × 2 char × 20 = 40/word；cell_h_scaled = final_col_widths[0] = 25。
    //    每 word 40 > 25 故每 word 一列 → N=4；grown = 4×20 = 80。
    let w = grow_vrl_cell_block_extent(&cb, &cell, &scaled, true, 0.0, &grid, &styles, &doc);
    assert!(
        (w - 80.0).abs() < 0.01,
        "scale 0.25 + 4-word (each 40>cell_h 25) → N=4 cols ×20 = 80, got {}",
        w
    );
    assert!(w > cb.width, "grown > original width");
}

/// R3628：vertical table cell block extent growth 也要解析 residual font-size。
#[test]
fn r3628_grow_vrl_cell_block_extent_resolves_residual_font_size() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let cell_id = doc.create_element("td");
    let text_id = doc.create_text_node("AA BB");
    let _ = doc.append_child(root, cell_id);
    let _ = doc.append_child(cell_id, text_id);

    let mut styles = HashMap::new();
    let mut cs = ComputedStyle::default();
    cs.font_size = LengthValue::Em(2.0);
    styles.insert(cell_id, cs);

    let cb = LayoutBox {
        node_id: Some(cell_id),
        width: 40.0,
        ..Default::default()
    };
    let cell = TableCell {
        child_index: 0,
        colspan: 1,
        rowspan: 1,
        col_start: 0,
        col_end: 1,
        parent_rg_idx: None,
        row_self_cell: false,
        anon_max_width: 0.0,
    };
    let grid = TableGrid {
        rows: vec![],
        col_count: 1,
        collapsed_cols: vec![],
        collapsed_rows: vec![],
        empty_row_extra: Vec::new(),
    };

    let w = grow_vrl_cell_block_extent(&cb, &cell, &[50.0], true, 0.0, &grid, &styles, &doc);
    assert!(
        (w - 64.0).abs() < 0.01,
        "font-size:2em should resolve to 32px, two wrapped words => 64px block extent, got {}",
        w
    );
}

#[test]
fn test_vertical_table_height_relative_length_distributes_to_cells() {
    use zero_css_parser::values::LengthValue;
    use zero_style_system::WritingModeValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("table");
    let cell_a = doc.create_element("td");
    let cell_b = doc.create_element("td");
    let cell_c = doc.create_element("td");
    let _ = doc.append_child(root, table_id);
    let _ = doc.append_child(table_id, cell_a);
    let _ = doc.append_child(table_id, cell_b);
    let _ = doc.append_child(table_id, cell_c);

    let mut styles = HashMap::new();
    let mut table_style = ComputedStyle::default();
    table_style.display = DisplayValue::Table;
    table_style.writing_mode = WritingModeValue::VerticalRl;
    table_style.font_size = LengthValue::Px(20.0);
    table_style.height = LengthValue::Em(7.0);
    styles.insert(table_id, table_style);

    for cell_id in [cell_a, cell_b, cell_c] {
        let mut cell_style = ComputedStyle::default();
        cell_style.display = DisplayValue::TableCell;
        cell_style.font_size = LengthValue::Px(20.0);
        styles.insert(cell_id, cell_style);
    }

    let cell_box = |node_id| LayoutBox {
        node_id: Some(node_id),
        width: 20.0,
        height: 20.0,
        content_width: 20.0,
        content_height: 20.0,
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        writing_mode: WritingModeValue::VerticalRl,
        children: vec![cell_box(cell_a), cell_box(cell_b), cell_box(cell_c)],
        ..Default::default()
    };

    layout_table(&mut table_box, &doc, &styles, Default::default(), None, None);

    assert!(
        (table_box.content_height - 140.0).abs() < 1.0,
        "vertical table height:7em at 20px should distribute to ~140px content_height, got {}",
        table_box.content_height
    );
}

#[test]
fn test_col_min_content_does_not_match_ahem_substring() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("table");
    let cell_id = doc.create_element("td");
    let text_id = doc.create_text_node("AAAA");
    let _ = doc.append_child(root, table_id);
    let _ = doc.append_child(table_id, cell_id);
    let _ = doc.append_child(cell_id, text_id);

    let mut styles = HashMap::new();
    let mut cell_style = ComputedStyle::default();
    cell_style.display = DisplayValue::TableCell;
    cell_style.font_family = vec!["NotAhem".to_string()];
    cell_style.font_size = LengthValue::Px(10.0);
    styles.insert(cell_id, cell_style);

    let table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![LayoutBox {
            node_id: Some(cell_id),
            ..Default::default()
        }],
        ..Default::default()
    };
    let grid = TableGrid {
        rows: vec![TableRow {
            child_index: 0,
            row_group_index: None,
            cells: vec![TableCell {
                child_index: 0,
                colspan: 1,
                rowspan: 1,
                col_start: 0,
                col_end: 1,
                parent_rg_idx: None,
                row_self_cell: false,
                anon_max_width: 0.0,
            }],
            is_anonymous: true,
        }],
        col_count: 1,
        collapsed_cols: vec![false],
        collapsed_rows: vec![false],
        empty_row_extra: Vec::new(),
    };

    let min_content = compute_col_min_content(&table_box, &grid, 1, &styles, &doc);
    assert_eq!(min_content, vec![24.0]);

    styles.get_mut(&cell_id).unwrap().font_family = vec!["\"Ahem\"".to_string()];
    let min_content = compute_col_min_content(&table_box, &grid, 1, &styles, &doc);
    assert_eq!(min_content, vec![40.0]);
}

/// R3628：table col min-content 估算的 font-size 也要解析 residual real length。
#[test]
fn r3628_col_min_content_resolves_residual_font_size() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("table");
    let cell_id = doc.create_element("td");
    let text_id = doc.create_text_node("AAAA");
    let _ = doc.append_child(root, table_id);
    let _ = doc.append_child(table_id, cell_id);
    let _ = doc.append_child(cell_id, text_id);

    let mut styles = HashMap::new();
    let mut cell_style = ComputedStyle::default();
    cell_style.display = DisplayValue::TableCell;
    cell_style.font_family = vec!["Ahem".to_string()];
    cell_style.font_size = LengthValue::Em(2.0);
    styles.insert(cell_id, cell_style);

    let table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![LayoutBox {
            node_id: Some(cell_id),
            ..Default::default()
        }],
        ..Default::default()
    };
    let grid = TableGrid {
        rows: vec![TableRow {
            child_index: 0,
            row_group_index: None,
            cells: vec![TableCell {
                child_index: 0,
                colspan: 1,
                rowspan: 1,
                col_start: 0,
                col_end: 1,
                parent_rg_idx: None,
                row_self_cell: false,
                anon_max_width: 0.0,
            }],
            is_anonymous: true,
        }],
        col_count: 1,
        collapsed_cols: vec![false],
        collapsed_rows: vec![false],
        empty_row_extra: Vec::new(),
    };

    let min_content = compute_col_min_content(&table_box, &grid, 1, &styles, &doc);
    assert_eq!(
        min_content,
        vec![128.0],
        "Ahem text width should use font-size:2em => 32px, four chars => 128px"
    );
}

#[test]
fn test_top_caption_extent_sums_top_caption_heights() {
    // R1653：top_caption_extent（caption-side:top 默认）= Σ caption 子盒高度；
    // caption-side:bottom 排除（由 post-processing 移到表底）；非 caption 子盒不计。
    use zero_style_system::property::CaptionSideValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("table");
    let cap1_id = doc.create_element("caption");
    let cap2_id = doc.create_element("caption");
    let thead_id = doc.create_element("thead");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    styles.insert(table_id, ts);
    let mut cap1 = ComputedStyle::default();
    cap1.display = DisplayValue::TableCaption; // caption-side:top（默认）
    styles.insert(cap1_id, cap1);
    let mut cap2 = ComputedStyle::default();
    cap2.display = DisplayValue::TableCaption;
    cap2.caption_side = CaptionSideValue::Bottom; // 排除
    styles.insert(cap2_id, cap2);
    let mut th = ComputedStyle::default();
    th.display = DisplayValue::TableHeaderGroup;
    styles.insert(thead_id, th);

    let table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![
            LayoutBox {
                node_id: Some(cap1_id),
                height: 19.0,
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(cap2_id),
                height: 15.0,
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(thead_id),
                height: 33.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    // 仅 cap1（19）计入；cap2 bottom（15）排除；thead（33）非 caption 排除。
    assert_eq!(
        top_caption_extent(&table_box, &styles),
        19.0,
        "only top caption (cap1=19) counted; bottom caption + thead excluded"
    );
}

/// R2061：abspos table（top+bottom + height:auto + margin:auto）经 layout_table
/// 收到内容高后，应按 §10.3.7 用 auto-margin 垂直居中。taffy 先把 abspos table
/// stretch 到 CB 高度（entry_height），layout_table 收到内容高，recenter 据 leftover
/// 分配 auto margin 并下移 table。回归 position-absolute-center-007。
#[test]
fn test_r2061_abspos_table_vertical_centering_auto_margins() {
    use zero_css_parser::values::LengthValue;
    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut s = ComputedStyle::default();
    s.display = DisplayValue::Table;
    s.top = LengthValue::Px(0.0);
    s.bottom = LengthValue::Px(0.0);
    s.height = LengthValue::Auto;
    s.margin_top = LengthValue::Auto;
    s.margin_bottom = LengthValue::Auto;
    styles.insert(table_id, s);

    // table 内容高 100（layout_table 后），entry_height=200（taffy stretch = CB 可用）。
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        is_absolute: true,
        x: 0.0,
        y: 0.0,
        width: 100.0,
        height: 100.0,
        ..Default::default()
    };

    recenter_abspos_table_vertically(&mut table_box, 200.0, &styles);

    // leftover = 200 − 100 = 100；mt=mb 均 auto → 各 50；table 下移 50。
    assert_eq!(table_box.y, 50.0, "table should shift down by leftover/2 = 50");
    assert_eq!(table_box.margin_top, 50.0, "auto margin-top = leftover/2");
    assert_eq!(table_box.margin_bottom, 50.0, "auto margin-bottom = leftover/2");
    assert_eq!(table_box.height, 100.0, "table content height unchanged by recenter");
}

/// R2061：abspos table 是非流内子元素，其高度变化**不应**塌缩父容器高度或位移兄弟。
/// 回归 position-absolute-center-007：父 height:200px 的唯一正常流外子是 abspos table，
/// 旧 reflow 把 table 收缩的 delta 加到父高度致父 200→100 塌缩。
#[test]
fn test_r2061_reflow_skips_abspos_table_parent_height() {
    // 父容器高度 200，唯一子是 abspos table（高度从 taffy stretch 200 收到内容 100）。
    let abspos_table = LayoutBox {
        is_absolute: true,
        height: 100.0,
        ..Default::default()
    };
    let mut parent = LayoutBox {
        height: 200.0,
        content_height: 200.0,
        writing_mode: WritingModeValue::HorizontalTb,
        children: vec![abspos_table],
        ..Default::default()
    };
    let old_table_height = 200.0_f32;
    // parent 无 node_id：row-flex 判定查不到样式恒 false，空 map 与生产路径等价。
    reflow_siblings_after_table_height_change(&mut parent, 0, old_table_height, true, &HashMap::new());

    // abspos table 不在流内：父高度不被 table 收缩 delta（200→100）影响，保持 200。
    assert_eq!(
        parent.height, 200.0,
        "abspos table height change must not shrink parent (out-of-flow)"
    );
    assert_eq!(
        parent.content_height, 200.0,
        "abspos table height change must not shrink parent content_height"
    );
}

/// R2061：recenter 仅在 abspos + top/bottom Px + height Auto + auto margin 时触发；
/// 非 abspos table（in-flow）即使高度变化也不被 recenter 触碰（早返 no-op）。
#[test]
fn test_r2061_recenter_noop_for_inflow_table() {
    use zero_css_parser::values::LengthValue;
    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut s = ComputedStyle::default();
    s.display = DisplayValue::Table;
    s.top = LengthValue::Px(0.0);
    s.bottom = LengthValue::Px(0.0);
    s.height = LengthValue::Auto;
    s.margin_top = LengthValue::Auto;
    s.margin_bottom = LengthValue::Auto;
    styles.insert(table_id, s);

    // 非 abspos（is_absolute=false）：recenter 应 no-op。
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        is_absolute: false,
        y: 0.0,
        height: 100.0,
        ..Default::default()
    };
    recenter_abspos_table_vertically(&mut table_box, 200.0, &styles);
    assert_eq!(table_box.y, 0.0, "in-flow table must not be recentered");
    assert_eq!(table_box.margin_top, 0.0, "in-flow table margin untouched");
}

/// R5374（css-tables-3 §abspos × CSS2 §10.3.7）：abspos 表的 given available-size
/// 不得超过 CB 的 available-size。taffy shrink-to-fit available 按「CB 宽 − right」
/// 口径计（right 负 → available 超 CB 宽），表收在 max-content 而非 CB 宽内。回归
/// absolute-tables-011：CB padding-box 100 + `right:-100px` + width auto → 表收
/// 136，应钳到 100 且按 §10.3.7 右缘重定 x（右缘 = 100 − (−100) − 0 = 200 内容盒
/// 相对，x = 200 − 100 = 100）。
#[test]
fn test_r5374_abspos_table_available_clamped_to_cb() {
    use zero_css_parser::values::LengthValue;
    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let row_id = doc.create_element("div");
    let cell_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.width = LengthValue::Auto;
    ts.left = LengthValue::Auto;
    ts.right = LengthValue::Px(-100.0);
    ts.height = LengthValue::Px(100.0);
    styles.insert(table_id, ts);
    let mut rs = ComputedStyle::default();
    rs.display = DisplayValue::TableRow;
    styles.insert(row_id, rs);
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCell;
    cs.width = LengthValue::Px(136.0); // 模拟 max-content 136（taffy 未钳口径的收缩结果）
    styles.insert(cell_id, cs);

    let cell_box = LayoutBox {
        node_id: Some(cell_id),
        width: 136.0,
        ..Default::default()
    };
    let row_box = LayoutBox {
        node_id: Some(row_id),
        children: vec![cell_box],
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        is_absolute: true,
        x: 64.0, // taffy 解；钳宽后按 §10.3.7 右缘重定
        width: 136.0,
        content_width: 136.0,
        children: vec![row_box],
        ..Default::default()
    };

    super::clamp_abspos_table_available_width(
        &mut table_box,
        true,  // cb_is_abspos_cb
        100.0, // cb_pb_width
        100.0, // cb_pb_right_in_content
        &doc,
        &styles,
        Default::default(),
    );

    assert!(
        (table_box.width - 100.0).abs() < 0.01,
        "abspos table width should clamp to CB padding-box 100, got {}",
        table_box.width
    );
    assert!(
        (table_box.x - 100.0).abs() < 0.01,
        "abspos table x should re-solve to 100 (right edge 200 in content coords), got {}",
        table_box.x
    );
}

/// R5374 反向门：in-flow 表（is_absolute=false）不做 available 钳制——CSS2 §10.3.7
/// 定位方程与 css-tables §abspos 只作用于 abspos；in-flow 表宽由 §17.5.2 承载。
#[test]
fn test_r5374_clamp_noop_for_inflow_table() {
    use zero_css_parser::values::LengthValue;
    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut s = ComputedStyle::default();
    s.display = DisplayValue::Table;
    s.width = LengthValue::Auto;
    s.left = LengthValue::Auto;
    s.right = LengthValue::Px(-100.0);
    styles.insert(table_id, s);

    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        is_absolute: false,
        x: 7.0,
        width: 136.0,
        content_width: 136.0,
        ..Default::default()
    };

    super::clamp_abspos_table_available_width(&mut table_box, true, 100.0, 100.0, &doc, &styles, Default::default());

    assert_eq!(table_box.width, 136.0, "in-flow table width untouched");
    assert_eq!(table_box.x, 7.0, "in-flow table x untouched");
}

#[test]
fn r3635_abspos_table_recenter_accepts_residual_real_insets() {
    use zero_css_parser::values::LengthValue;
    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut s = ComputedStyle::default();
    s.display = DisplayValue::Table;
    s.font_size = LengthValue::Px(20.0);
    s.top = LengthValue::Em(1.0);
    s.bottom = LengthValue::Ch(2.0);
    s.height = LengthValue::Auto;
    s.margin_top = LengthValue::Auto;
    s.margin_bottom = LengthValue::Auto;
    styles.insert(table_id, s);

    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        is_absolute: true,
        y: 0.0,
        height: 80.0,
        ..Default::default()
    };

    recenter_abspos_table_vertically(&mut table_box, 200.0, &styles);

    assert_eq!(table_box.y, 60.0, "residual real insets should trigger recenter");
    assert_eq!(table_box.margin_top, 60.0);
    assert_eq!(table_box.margin_bottom, 60.0);
}

/// R4141（CSS2 §17.2.1.1）：merge_orphan_table_run 生成的匿名 table 包装盒须携带
/// content_width（run 子 x..x+width 覆盖宽）。此前 content_width 留默认 0，
/// position_cells 的 table_content_width = min(0, col_sum) = 0 → 行组内行盒宽全 0
///（table-anonymous-objects-061：rowgroup 两行不可见）。
#[test]
fn test_merge_orphan_run_sets_content_width() {
    use crate::engine::LayoutEngine;
    use crate::types::LayoutBox;
    use zero_style_system::StyleSystem;

    // div 内 3 个裸 table-cell span + 1 个 table-row-group span（内含 2 行 × 3 cell）。
    // 内联样式（StyleSystem 由此测试不经样式表——与 061 用例同构）。
    let html = r#"<html><body><div>
        <span style="display:table-cell">a</span>
        <span style="display:table-cell">b</span>
        <span style="display:table-cell">c</span>
        <span style="display:table-row-group">
            <span style="display:table-row"><span style="display:table-cell">r2c1</span><span style="display:table-cell">r2c2</span><span style="display:table-cell">r2c3</span></span>
            <span style="display:table-row"><span style="display:table-cell">r3c1</span><span style="display:table-cell">r3c2</span><span style="display:table-cell">r3c3</span></span>
        </span>
    </div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);

    // 找匿名 table 包装盒（无 node_id、is_anon_table_root）
    fn find_anon(b: &LayoutBox) -> Option<&LayoutBox> {
        if b.is_anon_table_root && b.node_id.is_none() {
            return Some(b);
        }
        for c in &b.children {
            if let Some(f) = find_anon(c) {
                return Some(f);
            }
        }
        None
    }
    let wrapper = find_anon(&result.root).expect("应存在匿名 table 包装盒");
    assert!(
        wrapper.content_width > 0.01,
        "匿名 table 包装盒 content_width 应 > 0（run 子覆盖宽），got {}",
        wrapper.content_width
    );
    // 行组内的行盒宽 = 表 content 宽（非 0）
    for rg in &wrapper.children {
        for row in &rg.children {
            assert!(
                row.width > 0.01,
                "行组内行盒宽应 = table_content_width（非 0），got {}",
                row.width
            );
        }
    }
}

/// R4436：vertical orphan caption 固有尺寸臂——caption-as-table retrofit（无父表的
/// `display:table-caption` 直接跑 layout_table）在空 grid 下不再塌成边框壳：
/// 块轴 extent（物理宽）= 列流 IFC 的 Σ 列宽、行内 extent = definite CSS height
///（物理高）。line-box-direction-vrl-017/srl-057 15.72% 双红（caption 40×40/ch=0
/// 文本全灭）驱动；ZW_VIV_SIZING 同族 kill-switch。
#[test]
fn test_r4436_vertical_orphan_caption_sized_to_column_flow() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let caption_id = doc.create_element("div");
    let text_id = doc.create_text_node("AAAA BBBB CCCC");
    let _ = doc.append_child(root, caption_id);
    let _ = doc.append_child(caption_id, text_id);

    let mut styles = HashMap::new();
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCaption;
    cs.font_size = LengthValue::Px(20.0);
    cs.height = LengthValue::Px(140.0);
    styles.insert(caption_id, cs);

    let mut caption_box = LayoutBox {
        node_id: Some(caption_id),
        writing_mode: WritingModeValue::VerticalRl,
        width: 40.0,
        height: 40.0,
        border_left: 20.0,
        border_right: 20.0,
        border_top: 20.0,
        border_bottom: 20.0,
        ..Default::default()
    };

    layout_table(&mut caption_box, &doc, &styles, Default::default(), None, None);

    assert_eq!(
        caption_box.content_height, 140.0,
        "definite CSS height 应保留为行内 extent（旧路径被 shrink 清 0）"
    );
    assert!(
        caption_box.content_width > 0.01,
        "块轴 extent 应 = 列流 Σ 列宽（非边框壳 0），got {}",
        caption_box.content_width
    );
    assert!(
        (caption_box.width - (caption_box.content_width + 40.0)).abs() < 0.5,
        "border-box 宽 = content_width + 40 边框，got {} vs content {}",
        caption_box.width,
        caption_box.content_width
    );
    assert!(
        (caption_box.height - 180.0).abs() < 0.5,
        "border-box 高 = 140 + 40 边框，got {}",
        caption_box.height
    );
}

/// R4436 gate 负例：horizontal-tb orphan caption 不触达新臂——维持既有空表收缩路径
///（content 0；horizontal caption 的语料现状由真表路径承载，R4432 收窄教训同源）。
#[test]
fn test_r4436_horizontal_orphan_caption_keeps_legacy_shrink() {
    use zero_css_parser::values::LengthValue;

    let mut doc = Document::new();
    let root = doc.root();
    let caption_id = doc.create_element("div");
    let text_id = doc.create_text_node("AAAA BBBB CCCC");
    let _ = doc.append_child(root, caption_id);
    let _ = doc.append_child(caption_id, text_id);

    let mut styles = HashMap::new();
    let mut cs = ComputedStyle::default();
    cs.display = DisplayValue::TableCaption;
    cs.font_size = LengthValue::Px(20.0);
    cs.height = LengthValue::Px(140.0);
    styles.insert(caption_id, cs);

    let mut caption_box = LayoutBox {
        node_id: Some(caption_id),
        writing_mode: WritingModeValue::HorizontalTb,
        width: 40.0,
        height: 40.0,
        border_left: 20.0,
        border_right: 20.0,
        border_top: 20.0,
        border_bottom: 20.0,
        ..Default::default()
    };

    layout_table(&mut caption_box, &doc, &styles, Default::default(), None, None);

    assert_eq!(
        caption_box.content_width, 0.0,
        "horizontal caption 走既有 shrink 路径（content 0 边框壳），不触达 R4436 臂"
    );
}

/// R5082（CSS2 §17.5.2.1 + R4243 口径）：`<col>` 百分比宽在 separated border-spacing 下
/// 相对「表 content 宽 − 水平 border-spacing×(列数+1)」解析，与 auto 分配同基准
///（col_available）。旧实现把原始 content 宽传给 collect_col_widths——
/// fixed-table-layout-022（533 表 + 58 边框 + 75 spacing → 基准 400）：13% 列
/// 52px 被 13%×475=61.75 取代，td 全体错位。
#[test]
fn test_col_percent_width_resolves_against_spacing_adjusted_base() {
    use zero_css_parser::values::LengthValue;
    use zero_style_system::{BorderCollapseValue, BorderSpacingComputedValue};

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let col1_id = doc.create_element("div");
    let col2_id = doc.create_element("div");
    let row_id = doc.create_element("div");
    let cell1_id = doc.create_element("div");
    let cell2_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);
    let _ = doc.append_child(table_id, col1_id);
    let _ = doc.append_child(table_id, col2_id);
    let _ = doc.append_child(table_id, row_id);
    let _ = doc.append_child(row_id, cell1_id);
    let _ = doc.append_child(row_id, cell2_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.width = LengthValue::Px(400.0);
    ts.border_collapse = BorderCollapseValue::Separate;
    ts.border_spacing = BorderSpacingComputedValue {
        horizontal: 25.0,
        vertical: 4.0,
    };
    styles.insert(table_id, ts);
    let mut c1 = ComputedStyle::default();
    c1.display = DisplayValue::TableColumn;
    c1.width = LengthValue::Percentage(13.0);
    styles.insert(col1_id, c1);
    let mut c2 = ComputedStyle::default();
    c2.display = DisplayValue::TableColumn;
    styles.insert(col2_id, c2);
    let mut rs = ComputedStyle::default();
    rs.display = DisplayValue::TableRow;
    styles.insert(row_id, rs);
    for cid in [cell1_id, cell2_id] {
        let mut cs = ComputedStyle::default();
        cs.display = DisplayValue::TableCell;
        styles.insert(cid, cs);
    }

    let mk_cell = |nid| LayoutBox {
        node_id: Some(nid),
        ..Default::default()
    };
    let row_box = LayoutBox {
        node_id: Some(row_id),
        children: vec![mk_cell(cell1_id), mk_cell(cell2_id)],
        ..Default::default()
    };
    let table_box = LayoutBox {
        node_id: Some(table_id),
        content_width: 400.0,
        children: vec![
            LayoutBox {
                node_id: Some(col1_id),
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(col2_id),
                ..Default::default()
            },
            row_box,
        ],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    let (col_widths, _auto_shrunk, _spec_clamped) =
        compute_column_widths_inner(&table_box, &grid, &styles, &doc, Default::default(), None, None);

    // 基准 = 400 − 25×3 = 325：col1 = 13%×325 = 42.25；col2（auto）= 325 − 42.25 = 282.75。
    // 旧实现基准 400：col1 = 52（+9.75 偏移），col2 同步错位。
    assert!(
        (col_widths[0] - 42.25).abs() < 1.0,
        "13% col should resolve against 400−25×3=325 → 42.25, got {}",
        col_widths[0]
    );
    assert!(
        (col_widths[1] - 282.75).abs() < 1.5,
        "auto col should take spacing-adjusted leftover 282.75, got {}",
        col_widths[1]
    );
}

/// R5095（css-tables-3 §3.10.5 Distribution algorithm）：table 指定 height > Σ行内容高时，
/// 存在 auto-height 行（行元素与独占 cell 均无 definite height）→ 非 auto 行收足参考高、
/// 余量**均分给 auto 行**；旧行为全行均分把指定行抬高、auto 行欠分
///（border-image-repeat-round-003 ref 页 64/auto/64 → 96/32/96，chromium 64/96/64）。
#[test]
fn test_r5095_table_height_excess_goes_to_auto_row() {
    use zero_css_parser::values::{DisplayValue, LengthValue};

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.height = LengthValue::Px(224.0);
    ts.width = LengthValue::Px(224.0);
    styles.insert(table_id, ts);

    // 3 行：row1/row3 cell 指定高 64，row2 cell 无指定（auto-height 行）
    let mut row_boxes: Vec<LayoutBox> = Vec::new();
    for row_i in 0..3 {
        let row_id = doc.create_element("div");
        let mut rs = ComputedStyle::default();
        rs.display = DisplayValue::TableRow;
        styles.insert(row_id, rs);
        let mut cell_boxes: Vec<LayoutBox> = Vec::new();
        for _col_i in 0..3 {
            let cell_id = doc.create_element("div");
            let mut cs = ComputedStyle::default();
            cs.display = DisplayValue::TableCell;
            cs.width = LengthValue::Px(64.0);
            // 角行 cell 指定高 64（ref 页 corner cell 形态）；中行 cell auto
            if row_i != 1 {
                cs.height = LengthValue::Px(64.0);
            }
            styles.insert(cell_id, cs);
            cell_boxes.push(LayoutBox {
                node_id: Some(cell_id),
                width: 64.0,
                height: if row_i != 1 { 64.0 } else { 0.0 },
                ..Default::default()
            });
        }
        row_boxes.push(LayoutBox {
            node_id: Some(row_id),
            children: cell_boxes,
            ..Default::default()
        });
    }
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        content_width: 224.0,
        width: 224.0,
        children: row_boxes,
        ..Default::default()
    };

    layout_table(&mut table_box, &doc, &styles, Default::default(), None, None);

    // 指定行保持 64（不吸收余量），auto 中行收足 224 − 128 = 96
    let heights: Vec<f32> = table_box.children.iter().map(|r| r.height).collect();
    assert_eq!(heights.len(), 3, "3 rows expected");
    assert!(
        (heights[0] - 64.0).abs() < 0.5 && (heights[2] - 64.0).abs() < 0.5,
        "R5095: specified rows must keep height 64 (got {:?}); old equal-split raised them to ~74.7",
        heights
    );
    assert!(
        (heights[1] - 96.0).abs() < 0.5,
        "R5095: auto row must absorb the excess (224 − 2×64 = 96, got {}); \
         old equal-split gave ~74.7 (border-image-repeat-round-003 ref 页中行 32px 带症状)",
        heights[1]
    );
}

// ==== R5282 winner-center 尺寸模型锚点（CSS2 §17.6.2 边框中心模型取证）====
//
// 2×2 探针（chromium headless 实测像素 + dbaron ref 算术双源核对）：
// table border:4px solid；td bt2/br6/bb2/bl6 + padding 1/2/4/3，子 div 50×10。
// collapse 胜者：纵向格线 wv=[6,6,6]（周界 max(4, 6)=6），横向 wh=[4,2,4]
// （上下周界 max(4,2)=4，内格线 max(2,2)=2）。
// 列槽 = 50 + pads 5 + 6/2 + 6/2 = 61；行槽 = 10 + pads 5 + 4/2 + 2/2 = 18（r1 镜像）。
// extent 122×36；表 border-box = extent + 外侧半带 = 128×40；内容原点 =
// 格线 + 胜者/2 + 自身 padding（非自身 border + padding）。
#[test]
fn collapse_winner_center_probe_geometry() {
    // R5282 默认回退后仍锚定 probe 几何（格线定位/胜者半宽），经测试缝启用。
    crate::table::set_winner_center_test(true);
    use zero_css_parser::values::LengthValue;
    use zero_style_system::property::types::{BorderCollapseValue, BorderStyleValue};

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("table");
    let _ = doc.append_child(root, table_id);
    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.border_collapse = BorderCollapseValue::Collapse;
    ts.border_top_width = LengthValue::Px(4.0);
    ts.border_right_width = LengthValue::Px(4.0);
    ts.border_bottom_width = LengthValue::Px(4.0);
    ts.border_left_width = LengthValue::Px(4.0);
    ts.border_top_style = BorderStyleValue::Solid;
    ts.border_right_style = BorderStyleValue::Solid;
    ts.border_bottom_style = BorderStyleValue::Solid;
    ts.border_left_style = BorderStyleValue::Solid;
    styles.insert(table_id, ts);

    let mut cell_ids = Vec::new();
    let mut row_ids = Vec::new();
    for _r in 0..2 {
        let row_id = doc.create_element("tr");
        let _ = doc.append_child(table_id, row_id);
        row_ids.push(row_id);
        let mut rs = ComputedStyle::default();
        rs.display = DisplayValue::TableRow;
        styles.insert(row_id, rs);
        for _c in 0..2 {
            let cell_id = doc.create_element("td");
            let _ = doc.append_child(row_id, cell_id);
            cell_ids.push(cell_id);
            let mut cs = ComputedStyle::default();
            cs.display = DisplayValue::TableCell;
            cs.border_top_width = LengthValue::Px(2.0);
            cs.border_right_width = LengthValue::Px(6.0);
            cs.border_bottom_width = LengthValue::Px(2.0);
            cs.border_left_width = LengthValue::Px(6.0);
            cs.border_top_style = BorderStyleValue::Solid;
            cs.border_right_style = BorderStyleValue::Solid;
            cs.border_bottom_style = BorderStyleValue::Solid;
            cs.border_left_style = BorderStyleValue::Solid;
            cs.padding_top = LengthValue::Px(1.0);
            cs.padding_right = LengthValue::Px(2.0);
            cs.padding_bottom = LengthValue::Px(4.0);
            cs.padding_left = LengthValue::Px(3.0);
            styles.insert(cell_id, cs);
        }
    }

    let mk_cell = |id: usize| LayoutBox {
        node_id: Some(cell_ids[id]),
        // taffy border-box：内容 div 50x10 + pads + borders
        width: 50.0 + 5.0 + 12.0,
        height: 10.0 + 5.0 + 4.0,
        border_top: 2.0,
        border_right: 6.0,
        border_bottom: 2.0,
        border_left: 6.0,
        padding_top: 1.0,
        padding_right: 2.0,
        padding_bottom: 4.0,
        padding_left: 3.0,
        content_width: 50.0,
        content_height: 10.0,
        children: vec![LayoutBox {
            x: 6.0 + 3.0,
            y: 2.0 + 1.0,
            width: 50.0,
            height: 10.0,
            content_width: 50.0,
            content_height: 10.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let rows = (0..2)
        .map(|r| LayoutBox {
            node_id: Some(row_ids[r]),
            children: vec![mk_cell(r * 2), mk_cell(r * 2 + 1)],
            ..Default::default()
        })
        .collect();
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        border_top: 4.0,
        border_right: 4.0,
        border_bottom: 4.0,
        border_left: 4.0,
        content_width: 800.0,
        width: 808.0,
        children: rows,
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    assert_eq!(grid.rows.len(), 2);
    assert_eq!(grid.col_count, 2);
    // 列槽直接喂 chromium 口径值（61 = content 50 + pads 5 + 两侧胜者半带 3+3）；
    // intrinsic 测量走 taffy 子布局，手工树测不出（另案覆盖）。
    let col_widths = vec![61.0f32, 61.0];
    position_cells(&mut table_box, &doc, &grid, &col_widths, 0.0, 0.0, &styles, None, None);

    // position_cells 内部已跑 apply_table_size_constraints（游标 = extent 36）。
    // 胜者：wv=[6,6,6]、wh=[4,2,4] → grid_dx = 6/2−4 = −1，grid_dy = 4/2−4 = −2。
    // 行盒承载平移：row0 = (−1,−2)、row1 = (−1,16)（content 帧）；cell 盒在行帧
    // 贴格线原点（c00 局部 (0,0)），content 帧 = 行帧偏移 + 局部：
    // c[0][0]=(−1,−2)、c[0][1]=(60,−2)、c[1][0]=(−1,16)。
    let cell_at = |t: &LayoutBox, r: usize, c: usize| -> (f32, f32, f32, f32) {
        let row = &grid.rows[r];
        let rb = get_row_box(t, row).expect("row box");
        let cb = get_cell_box(rb, &row.cells[c]).expect("cell box");
        (rb.x + cb.x, rb.y + cb.y, cb.width, cb.height)
    };
    let (x, y, _w, _h) = cell_at(&table_box, 0, 0);
    assert!(
        (x - -1.0).abs() < 0.01 && (y - -2.0).abs() < 0.01,
        "c00 ({x},{y}) != (−1,−2)"
    );
    let (x, y, _w, _h) = cell_at(&table_box, 0, 1);
    assert!(
        (x - 60.0).abs() < 0.01 && (y - -2.0).abs() < 0.01,
        "c01 ({x},{y}) != (60,−2)"
    );
    let (x, y, _w, _h) = cell_at(&table_box, 1, 0);
    assert!(
        (x - -1.0).abs() < 0.01 && (y - 16.0).abs() < 0.01,
        "c10 ({x},{y}) != (−1,16)"
    );

    // 表 border-box = extent 122×36 + 外侧半带 3/2 每边 = 128×40；ZW content 盒
    // 吸收外半带：content = extent + 外半 − padding/border 8 = 120×32（格线越出
    // content 缘 1px，落在 border 带内）。
    assert!(
        (table_box.width - 128.0).abs() < 0.01 && (table_box.height - 40.0).abs() < 0.01,
        "box {}x{} (content {}x{}) != 128x40",
        table_box.width,
        table_box.height,
        table_box.content_width,
        table_box.content_height
    );
    assert!(
        (table_box.content_width - 120.0).abs() < 0.01 && (table_box.content_height - 32.0).abs() < 0.01,
        "content {}x{} != 120x32 (extent + 外半 − pb)",
        table_box.content_width,
        table_box.content_height
    );

    // resolve + 内容半移后：周界 cell border = 胜者（c00 左 6、上 4）；内容原点 =
    // 格线 + 胜者/2 + 自身 padding。c00 内容帧坐标 = −1 + (bl/2−own_bl + own_bl+pl)
    // = 格线 −1 + 3 + 3 = 5；y = −2 + (bt/2−own_bt + own_bt+pt) = −2 + 2 + 1 = 1。
    resolve_collapsed_borders(&mut table_box, &grid, &styles, &doc);
    apply_collapse_content_half_shift(&mut table_box, &grid, &styles);
    let (x, y, _w, _h) = cell_at(&table_box, 0, 0);
    assert!(
        (x - -1.0).abs() < 0.01 && (y - -2.0).abs() < 0.01,
        "post c00 moved: ({x},{y})"
    );
    let row = &grid.rows[0];
    let rb = get_row_box(&table_box, row).expect("row box");
    let cb = get_cell_box(rb, &row.cells[0]).expect("cell box");
    assert!(
        (cb.border_left - 6.0).abs() < 0.01,
        "c00 perimeter bl {} != 6",
        cb.border_left
    );
    assert!(
        (cb.border_top - 4.0).abs() < 0.01,
        "c00 perimeter bt {} != 4",
        cb.border_top
    );
    let (cx, cy) = (cb.children[0].x, cb.children[0].y);
    // cell 帧内 = own border+padding 9/3 + 半移 dx −3/dy 0 = (6,3)
    assert!(
        (cx - 6.0).abs() < 0.01 && (cy - 3.0).abs() < 0.01,
        "c00 child in-cell ({cx},{cy}) != (6,3)"
    );
    // 内容帧绝对 = cell origin + in-cell = (5,1) = 格线 + 胜者/2 + padding
    assert!(
        (x + cx - 5.0).abs() < 0.01 && (y + cy - 1.0).abs() < 0.01,
        "c00 child content-frame ({},{}) != (5,1)",
        x + cx,
        y + cy
    );
    // 内容尺寸 = 槽 − 两侧胜者/2 − pads（c00: 61−3−3−5=50，18−2−1−5=10）
    assert!(
        (cb.content_width - 50.0).abs() < 0.01 && (cb.content_height - 10.0).abs() < 0.01,
        "c00 content {}x{} != 50x10",
        cb.content_width,
        cb.content_height
    );
}

/// R5283：无框 collapse 表内容不得位移——cell style none/hidden 的自身框 used
/// 宽为 0（CSS2 §8.5.4；ComputedStyle 默认注释「converter 在 style=none/hidden
/// 时把 border-width 抑制为 0」不变量）。ComputedStyle border-width 初值
/// medium=3px 在无声明时仍在，winner-center 半移把它当自然布局框读入会把无框
/// 表子代整体 −3px 位移（multicol-basic-001..004 ref 族 flag-on 回归根因）。
/// 对照臂：声明 solid 4px 的 cell 保持 −own/2 半移（winner = own 时 dx = −own/2
/// 与 border-center 恒等式，R5282 probe 口径）。
#[test]
fn collapse_winner_center_borderless_cell_no_half_shift() {
    crate::table::set_winner_center_test(true);
    use zero_css_parser::values::LengthValue;
    use zero_style_system::property::types::{BorderCollapseValue, BorderStyleValue};

    for bordered in [false, true] {
        let bw = if bordered { 4.0 } else { 0.0 };
        let mut doc = Document::new();
        let root = doc.root();
        let table_id = doc.create_element("table");
        let _ = doc.append_child(root, table_id);
        let row_id = doc.create_element("tr");
        let _ = doc.append_child(table_id, row_id);
        let cell_id = doc.create_element("td");
        let _ = doc.append_child(row_id, cell_id);

        let mut styles = HashMap::new();
        let mut ts = ComputedStyle::default();
        ts.display = DisplayValue::Table;
        ts.border_collapse = BorderCollapseValue::Collapse;
        styles.insert(table_id, ts);
        let mut rstyle = ComputedStyle::default();
        rstyle.display = DisplayValue::TableRow;
        styles.insert(row_id, rstyle);
        let mut cs = ComputedStyle::default();
        cs.display = DisplayValue::TableCell;
        cs.padding_top = LengthValue::Px(5.0);
        cs.padding_left = LengthValue::Px(3.0);
        if bordered {
            cs.border_top_width = LengthValue::Px(4.0);
            cs.border_right_width = LengthValue::Px(4.0);
            cs.border_bottom_width = LengthValue::Px(4.0);
            cs.border_left_width = LengthValue::Px(4.0);
            cs.border_top_style = BorderStyleValue::Solid;
            cs.border_right_style = BorderStyleValue::Solid;
            cs.border_bottom_style = BorderStyleValue::Solid;
            cs.border_left_style = BorderStyleValue::Solid;
        }
        styles.insert(cell_id, cs);

        let cell_box = LayoutBox {
            node_id: Some(cell_id),
            // taffy border-box：内容 20x10 + pads（3/5）+ borders（有框臂 4×4）
            width: 20.0 + 3.0 + 2.0 * bw,
            height: 10.0 + 5.0 + 2.0 * bw,
            border_top: bw,
            border_right: bw,
            border_bottom: bw,
            border_left: bw,
            padding_top: 5.0,
            padding_left: 3.0,
            content_width: 20.0,
            content_height: 10.0,
            // 自然子代位 = 自身 border + padding（style none 时 used border 0）
            children: vec![LayoutBox {
                x: bw + 3.0,
                y: bw + 5.0,
                width: 20.0,
                height: 10.0,
                content_width: 20.0,
                content_height: 10.0,
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut table_box = LayoutBox {
            node_id: Some(table_id),
            children: vec![LayoutBox {
                node_id: Some(row_id),
                children: vec![cell_box],
                ..Default::default()
            }],
            ..Default::default()
        };

        let grid = build_grid(&table_box, &doc, &styles);
        // 列槽 = content + pads（+ winner 半带 2+2，有框臂）
        let slot_w = 20.0 + 3.0 + 2.0 * bw;
        position_cells(&mut table_box, &doc, &grid, &[slot_w], 0.0, 0.0, &styles, None, None);

        resolve_collapsed_borders(&mut table_box, &grid, &styles, &doc);
        apply_collapse_content_half_shift(&mut table_box, &grid, &styles);

        let row = &grid.rows[0];
        let rb = get_row_box(&table_box, row).expect("row box");
        let cb = get_cell_box(rb, &row.cells[0]).expect("cell box");
        if bordered {
            // 胜者 = 自身 4px：半移 dx = 4/2 − 4 = −2，子代 = 自然位 −2
            assert!(
                (cb.children[0].x - (bw + 3.0 - 2.0)).abs() < 0.01
                    && (cb.children[0].y - (bw + 5.0 - 2.0)).abs() < 0.01,
                "bordered child in-cell ({},{}) != (5,7)",
                cb.children[0].x,
                cb.children[0].y
            );
            assert_eq!(cb.collapse_half_shift, (-2.0, -2.0), "bordered shift");
        } else {
            // 无框：无胜者、自身框 used 0 → 零位移，子代保持自然位
            assert!(
                (cb.border_left - 0.0).abs() < 0.01 && (cb.border_top - 0.0).abs() < 0.01,
                "borderless cell border ({},{}) != (0,0)",
                cb.border_left,
                cb.border_top
            );
            assert!(
                (cb.children[0].x - 3.0).abs() < 0.01 && (cb.children[0].y - 5.0).abs() < 0.01,
                "borderless child in-cell ({},{}) != (3,5)",
                cb.children[0].x,
                cb.children[0].y
            );
            assert_eq!(cb.collapse_half_shift, (0.0, 0.0), "borderless shift");
        }
    }
}

/// R5283：collapse 列槽 = max over cells(自身 L/2 + content + 自身 R/2)（css2
/// #collapsing-borders「带以格线为中心」：列须容的是**每个 cell 自己**的半带，
/// border-collapse-006 官方注释推导 max(75,50)=75 实证）；逐格线胜者注入在
/// 不同行胜不同格线时双重计入（0+75+50=125≠75）已撤。cell content_width =
/// 槽 − per-edge 消解胜者/2（r1 = 75−75−0 = 0、r2 = 75−0−50 = 25），表
/// border-box = extent + 周界胜者外半 = 75+75+50 = 200。
#[test]
fn collapse_winner_center_column_slot_per_cell_edge_basis() {
    crate::table::set_winner_center_test(true);
    use zero_css_parser::values::LengthValue;
    use zero_style_system::property::types::{BorderCollapseValue, BorderStyleValue};

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("table");
    let _ = doc.append_child(root, table_id);
    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.border_collapse = BorderCollapseValue::Collapse;
    styles.insert(table_id, ts);

    let mut row_ids = Vec::new();
    let mut cell_ids = Vec::new();
    for _r in 0..2 {
        let row_id = doc.create_element("tr");
        let _ = doc.append_child(table_id, row_id);
        row_ids.push(row_id);
        let mut rs = ComputedStyle::default();
        rs.display = DisplayValue::TableRow;
        styles.insert(row_id, rs);
        let cell_id = doc.create_element("td");
        let _ = doc.append_child(row_id, cell_id);
        cell_ids.push(cell_id);
        let mut cs = ComputedStyle::default();
        cs.display = DisplayValue::TableCell;
        styles.insert(cell_id, cs);
    }
    // r1 border-left 150、r2 border-right 100（006 形态）
    {
        let cs = styles.get_mut(&cell_ids[0]).unwrap();
        cs.border_left_width = LengthValue::Px(150.0);
        cs.border_left_style = BorderStyleValue::Solid;
    }
    {
        let cs = styles.get_mut(&cell_ids[1]).unwrap();
        cs.border_right_width = LengthValue::Px(100.0);
        cs.border_right_style = BorderStyleValue::Solid;
    }

    let mk_cell = |idx: usize, bl: f32, br: f32| LayoutBox {
        node_id: Some(cell_ids[idx]),
        width: bl + br,
        height: 25.0,
        border_top: 0.0,
        border_right: br,
        border_bottom: 0.0,
        border_left: bl,
        content_width: 0.0,
        content_height: 25.0,
        children: vec![LayoutBox {
            x: bl,
            y: 0.0,
            width: 0.0,
            height: 25.0,
            content_width: 0.0,
            content_height: 25.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        children: vec![
            LayoutBox {
                node_id: Some(row_ids[0]),
                children: vec![mk_cell(0, 150.0, 0.0)],
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(row_ids[1]),
                children: vec![mk_cell(1, 0.0, 100.0)],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    // 槽 75 = max(自身 L/2+content, 自身 R/2+content) = max(75, 50)——非逐格线
    // 注入的 0+75+50 = 125（R5282 注入臂回归实证，修前本测红）
    let (col_widths, _, _) =
        compute_column_widths_inner(&table_box, &grid, &styles, &doc, Default::default(), None, None);
    assert!(
        col_widths.len() == 1 && (col_widths[0] - 75.0).abs() < 0.01,
        "column slot {:?} != [75] (per-cell own-half max)",
        col_widths
    );
    position_cells(&mut table_box, &doc, &grid, &[75.0], 0.0, 0.0, &styles, None, None);
    resolve_collapsed_borders(&mut table_box, &grid, &styles, &doc);
    apply_collapse_content_half_shift(&mut table_box, &grid, &styles);

    // 表 border-box = extent 75 + 周界胜者外半 75+50 = 200
    assert!(
        (table_box.width - 200.0).abs() < 0.01,
        "table width {} != 200",
        table_box.width
    );
    let cell_at = |r: usize| -> &LayoutBox {
        let row = &grid.rows[r];
        let rb = get_row_box(&table_box, row).expect("row box");
        get_cell_box(rb, &row.cells[0]).expect("cell box")
    };
    let r1 = cell_at(0);
    let r2 = cell_at(1);
    // per-edge 消解：r1 bl=150/br=0、r2 bl=0/br=100
    assert!(
        (r1.border_left - 150.0).abs() < 0.01 && (r1.border_right - 0.0).abs() < 0.01,
        "r1 borders ({},{}) != (150,0)",
        r1.border_left,
        r1.border_right
    );
    assert!(
        (r2.border_left - 0.0).abs() < 0.01 && (r2.border_right - 100.0).abs() < 0.01,
        "r2 borders ({},{}) != (0,100)",
        r2.border_left,
        r2.border_right
    );
    // content_width = 槽 − per-edge 胜者/2：r1 = 0、r2 = 25
    assert!(
        (r1.content_width - 0.0).abs() < 0.01,
        "r1 content_width {} != 0",
        r1.content_width
    );
    assert!(
        (r2.content_width - 25.0).abs() < 0.01,
        "r2 content_width {} != 25",
        r2.content_width
    );
}

// R5285：行局部格线胜者列槽锚——bc-row-001 首表形态（chromium headless 探针定谳：
// td offsetWidth [59,57,57,57,57]、表 offsetWidth 291）。table border-width
// 4px 2px 8px 6px、td border-width 2px 0 4px 2px + padding 1/2/4/3、div 50×10、
// 1 行 5 列。行局部胜者 = [6,2,2,2,2,2]（左缘表 6 胜 cell 2；内线 = 右邻 bl 2；
// 右缘表 2 胜 cell 0）→ 槽 = [3+55+1, 1+55+1 ×4]；extent = 3 + 287 + 1 = 291。
// 旧全局/own-half 口径（R5283）槽 56×5 = 280——ON ✗1.19 的缺口 7px = 内线 4 +
// 左缘 2 + 右缘 1。行局部性同时保住 bc-006（上行测试槽 75：非邻接行源不进需求）。
#[test]
fn collapse_winner_center_column_row_local_line_winners() {
    crate::table::set_winner_center_test(true);
    use zero_css_parser::values::LengthValue;
    use zero_style_system::property::types::{BorderCollapseValue, BorderStyleValue};

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("table");
    let _ = doc.append_child(root, table_id);
    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.border_collapse = BorderCollapseValue::Collapse;
    ts.border_top_width = LengthValue::Px(4.0);
    ts.border_right_width = LengthValue::Px(2.0);
    ts.border_bottom_width = LengthValue::Px(8.0);
    ts.border_left_width = LengthValue::Px(6.0);
    ts.border_top_style = BorderStyleValue::Solid;
    ts.border_right_style = BorderStyleValue::Solid;
    ts.border_bottom_style = BorderStyleValue::Solid;
    ts.border_left_style = BorderStyleValue::Solid;
    styles.insert(table_id, ts);

    let row_id = doc.create_element("tr");
    let _ = doc.append_child(table_id, row_id);
    let mut rs = ComputedStyle::default();
    rs.display = DisplayValue::TableRow;
    styles.insert(row_id, rs);

    let mut cell_ids = Vec::new();
    for _c in 0..5 {
        let cell_id = doc.create_element("td");
        let _ = doc.append_child(row_id, cell_id);
        cell_ids.push(cell_id);
        let mut cs = ComputedStyle::default();
        cs.display = DisplayValue::TableCell;
        cs.border_top_width = LengthValue::Px(2.0);
        cs.border_right_width = LengthValue::Px(0.0);
        cs.border_bottom_width = LengthValue::Px(4.0);
        cs.border_left_width = LengthValue::Px(2.0);
        cs.border_top_style = BorderStyleValue::Solid;
        cs.border_right_style = BorderStyleValue::Solid;
        cs.border_bottom_style = BorderStyleValue::Solid;
        cs.border_left_style = BorderStyleValue::Solid;
        cs.padding_top = LengthValue::Px(1.0);
        cs.padding_right = LengthValue::Px(2.0);
        cs.padding_bottom = LengthValue::Px(4.0);
        cs.padding_left = LengthValue::Px(3.0);
        // content 域 50 经显式 width 喂入（probe 先例：intrinsic 测量走 taffy
        // 子布局，手工树测不出——winner-center 显式臂 = content-box explicit）。
        cs.width = LengthValue::Px(50.0);
        styles.insert(cell_id, cs);
    }

    // border-box 57 = div 50 + pads 5 + borders (2+0)；content 域 55
    let mk_cell = |id: usize| LayoutBox {
        node_id: Some(cell_ids[id]),
        width: 57.0,
        height: 10.0 + 5.0 + 6.0,
        border_top: 2.0,
        border_right: 0.0,
        border_bottom: 4.0,
        border_left: 2.0,
        padding_top: 1.0,
        padding_right: 2.0,
        padding_bottom: 4.0,
        padding_left: 3.0,
        content_width: 50.0,
        content_height: 10.0,
        children: vec![LayoutBox {
            x: 2.0 + 3.0,
            y: 2.0 + 1.0,
            width: 50.0,
            height: 10.0,
            content_width: 50.0,
            content_height: 10.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        border_top: 4.0,
        border_right: 2.0,
        border_bottom: 8.0,
        border_left: 6.0,
        content_width: 800.0,
        children: vec![LayoutBox {
            node_id: Some(row_id),
            children: (0..5).map(mk_cell).collect(),
            ..Default::default()
        }],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    let (col_widths, _, _) =
        compute_column_widths_inner(&table_box, &grid, &styles, &doc, Default::default(), None, None);
    let expect = [59.0, 57.0, 57.0, 57.0, 57.0];
    assert!(
        col_widths.len() == 5 && col_widths.iter().zip(expect).all(|(w, e)| (w - e).abs() < 0.01),
        "column slots {:?} != [59,57,57,57,57] (row-local line winners, chromium probe)",
        col_widths
    );
    position_cells(&mut table_box, &doc, &grid, &col_widths, 0.0, 0.0, &styles, None, None);
    resolve_collapsed_borders(&mut table_box, &grid, &styles, &doc);
    apply_collapse_content_half_shift(&mut table_box, &grid, &styles);
    // extent = Σ槽 287 + 左缘外半 3 + 右缘外半 1 = 291（chromium offsetWidth 实证）
    assert!(
        (table_box.width - 291.0).abs() < 0.01,
        "table width {} != 291",
        table_box.width
    );
}

/// position_cells 重入幂等：嵌套表/自动压缩表会跑两趟表布局，middle 对齐的
/// child-box 单元格内容不得被累计位移两次（HN header `.pagetop` 被下移 8px 根因）。
#[test]
fn test_position_cells_valign_middle_idempotent_across_reruns() {
    use zero_css_parser::values::VerticalAlignValue;

    let mut doc = Document::new();
    let root = doc.root();
    let table_id = doc.create_element("div");
    let cell_mid_id = doc.create_element("div");
    let cell_tall_id = doc.create_element("div");
    let _ = doc.append_child(root, table_id);

    let mut styles = HashMap::new();
    let mut ts = ComputedStyle::default();
    ts.display = DisplayValue::Table;
    ts.border_collapse = zero_style_system::BorderCollapseValue::Separate;
    styles.insert(table_id, ts);

    let mut mid = ComputedStyle::default();
    mid.display = DisplayValue::TableCell;
    mid.vertical_align = VerticalAlignValue::Middle;
    styles.insert(cell_mid_id, mid);
    let mut tall = ComputedStyle::default();
    tall.display = DisplayValue::TableCell;
    tall.vertical_align = VerticalAlignValue::Top;
    styles.insert(cell_tall_id, tall);

    let cell_mid = LayoutBox {
        node_id: Some(cell_mid_id),
        width: 100.0,
        height: 10.0,
        content_width: 100.0,
        content_height: 10.0,
        children: vec![LayoutBox {
            width: 50.0,
            height: 10.0,
            content_width: 50.0,
            content_height: 10.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let cell_tall = LayoutBox {
        node_id: Some(cell_tall_id),
        width: 100.0,
        height: 20.0,
        content_width: 100.0,
        content_height: 20.0,
        children: vec![LayoutBox {
            width: 50.0,
            height: 20.0,
            content_width: 50.0,
            content_height: 20.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut table_box = LayoutBox {
        node_id: Some(table_id),
        width: 200.0,
        content_width: 200.0,
        children: vec![cell_mid, cell_tall],
        ..Default::default()
    };

    let grid = build_grid(&table_box, &doc, &styles);
    position_cells(
        &mut table_box,
        &doc,
        &grid,
        &[100.0, 100.0],
        0.0,
        0.0,
        &styles,
        None,
        None,
    );
    let y_after_first = table_box.children[0].children[0].y;
    assert!(
        (y_after_first - 5.0).abs() < 0.01,
        "first pass middle-align child y should be (20-10)/2 = 5, got {y_after_first}"
    );
    assert!(
        (table_box.children[0].valign_offset - 5.0).abs() < 0.01,
        "child-box cell valign_offset should record applied shift 5, got {}",
        table_box.children[0].valign_offset
    );

    position_cells(
        &mut table_box,
        &doc,
        &grid,
        &[100.0, 100.0],
        0.0,
        0.0,
        &styles,
        None,
        None,
    );
    let y_after_second = table_box.children[0].children[0].y;
    assert!(
        (y_after_second - 5.0).abs() < 0.01,
        "second pass must undo previous shift before reapplying (idempotent 5, got {y_after_second})"
    );
}
