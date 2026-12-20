//! 表格 collapsed-border 解析。
//!
//! 从 `table.rs` 抽出（R342c，2000 行规则）。包含 resolve_collapsed_borders（CSS §17.6.2
//! collapsed 边框冲突解析）及其辅助：BorderSource 优先级、resolve_border、边框颜色读取、
//! length/colour 工具。共享 table.rs 的 TableCell/TableRow/TableGrid 类型与 get_row_box_mut。

use std::collections::HashMap;
use zero_dom::NodeId;
use zero_style_system::ComputedStyle;
use zero_style_system::property::types::BorderStyleValue;

use crate::table::{TableGrid, get_cell_box, get_row_box, get_row_box_mut};
use crate::types::LayoutBox;

/// border-collapse: collapse 模式下的边框冲突解决。
///
/// CSS 2.1 §17.6.2.1：当多个边框重叠时，按以下优先级选择"胜出"的边框：
/// 1. border-style：hidden > 其他；none < 其他
/// 2. border-width：越宽越好
/// 3. 来源优先级：cell > row > row-group > col > col-group > table
///
/// 处理两类冲突：
/// - 外边缘：table 边框与 cell 边框
/// - 内部边缘：相邻 cell 之间的边框（包括 hidden/none 样式处理）
///
/// R3810：collapse 模式下每列左右缘的 col/colgroup 边框半宽（§17.5.2.1 列宽从
/// 左 border 中心到右 border 中心——覆盖元素的边框一半计入该列宽度）。
/// 来源优先级 §17.6.2.1：col > colgroup（R3805 同构）。返回 None = 非 collapse。
/// 仅读 col 源自身边框（不与 cell/table 冲突解析）——保守：与 cell 边框竞争时
/// chromium 取胜出边的一半，此处 cell 边框半宽已由既有 explicit-width 路径计入，
/// 不会重复少算驱动案（border-*-width-applies-to-005/006：空 cell + colgroup 96px
/// border-left → 列宽 floor = 48）。
pub(crate) fn col_border_width_halves(
    table_box: &LayoutBox,
    grid: &TableGrid,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
) -> Option<Vec<(f32, f32)>> {
    use crate::table::{get_display, get_span};
    use zero_css_parser::values::DisplayValue;

    let table_style = table_box.node_id.and_then(|id| styles.get(&id))?;
    if !matches!(
        table_style.border_collapse,
        zero_style_system::BorderCollapseValue::Collapse
    ) {
        return None;
    }
    if grid.col_count == 0 {
        return None;
    }

    // 每列的覆盖 (colgroup, col)——游标推进与 resolve_collapsed_borders 的 col_cover 同构。
    let mut col_cover: Vec<(Option<NodeId>, Option<NodeId>)> = vec![(None, None); grid.col_count];
    let mut cursor = 0usize;
    for child in &table_box.children {
        if cursor >= grid.col_count {
            break;
        }
        match get_display(child, styles) {
            Some(DisplayValue::TableColumnGroup) => {
                let has_inner_cols = child
                    .children
                    .iter()
                    .any(|c| get_display(c, styles) == Some(DisplayValue::TableColumn));
                let rg_span = if has_inner_cols {
                    child
                        .children
                        .iter()
                        .filter(|c| get_display(c, styles) == Some(DisplayValue::TableColumn))
                        .map(|c| get_span(c, doc))
                        .sum::<usize>()
                } else {
                    get_span(child, doc)
                };
                let start = cursor.min(grid.col_count);
                let end = (cursor + rg_span).min(grid.col_count);
                let rg_id = child.node_id;
                for slot in col_cover.iter_mut().take(end).skip(start) {
                    slot.0 = rg_id;
                }
                let mut inner_cursor = cursor;
                for inner in &child.children {
                    if get_display(inner, styles) != Some(DisplayValue::TableColumn) {
                        continue;
                    }
                    let cspan = get_span(inner, doc);
                    let istart = inner_cursor.min(grid.col_count);
                    let iend = (inner_cursor + cspan).min(grid.col_count);
                    let col_id = inner.node_id;
                    for slot in col_cover.iter_mut().take(iend).skip(istart) {
                        slot.1 = col_id;
                    }
                    inner_cursor += cspan;
                }
                cursor += rg_span;
            }
            Some(DisplayValue::TableColumn) => {
                let cspan = get_span(child, doc);
                let start = cursor.min(grid.col_count);
                let end = (cursor + cspan).min(grid.col_count);
                let col_id = child.node_id;
                for slot in col_cover.iter_mut().take(end).skip(start) {
                    slot.1 = col_id;
                }
                cursor += cspan;
            }
            _ => {}
        }
    }

    // 元素某侧的边框半宽（none/hidden 样式为 0；col > colgroup 优先级——先组后列，
    // 列非零则覆盖组的值）。
    let edge_half = |elem: Option<NodeId>, right: bool| -> f32 {
        let Some(id) = elem else { return 0.0 };
        let Some(es) = styles.get(&id) else { return 0.0 };
        let (w, st) = if right {
            (length_to_px(&es.border_right_width, es), &es.border_right_style)
        } else {
            (length_to_px(&es.border_left_width, es), &es.border_left_style)
        };
        if w <= 0.0 || matches!(st, BorderStyleValue::None | BorderStyleValue::Hidden) {
            return 0.0;
        }
        w / 2.0
    };

    let mut halves = Vec::with_capacity(grid.col_count);
    for cover in &col_cover {
        // col 覆盖优先：col 有边框值用 col 的，否则回落 colgroup。
        let lh = {
            let g = edge_half(cover.0, false);
            let c = edge_half(cover.1, false);
            if c > 0.0 { c } else { g }
        };
        let rh = {
            let g = edge_half(cover.0, true);
            let c = edge_half(cover.1, true);
            if c > 0.0 { c } else { g }
        };
        halves.push((lh, rh));
    }
    Some(halves)
}

/// R5282：collapse 垂直格线的 col/colgroup 边框源整宽（winner-center 尺寸模型输入）。
///
/// 与 `col_border_width_halves`（旧模型「每列宽 floor」近似，组边重复计入每个覆盖列）
/// 不同，此函数按 §17.6.2.1 冲突候选语义把边框落到**实际格线**：colgroup border-left
/// 只参与其首列左格线、border-right 只参与末列右格线；col 边同理（span>1 时落首/
/// 末列界线）。chromium 实证（R3810 形态）：colgroup border-left 1in + 两空列 →
/// 格线 [96,0,0]、列槽 [48,0]、表盒 96 = extent 48 + 外半 48。
pub(crate) fn col_border_line_widths(
    table_box: &LayoutBox,
    grid: &TableGrid,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
) -> Option<Vec<f32>> {
    use crate::table::{get_display, get_span};
    use zero_css_parser::values::DisplayValue;

    let table_style = table_box.node_id.and_then(|id| styles.get(&id))?;
    if !matches!(
        table_style.border_collapse,
        zero_style_system::BorderCollapseValue::Collapse
    ) {
        return None;
    }
    if grid.col_count == 0 {
        return None;
    }

    // 覆盖扫描与 col_border_width_halves 同构
    let mut col_cover: Vec<(Option<NodeId>, Option<NodeId>)> = vec![(None, None); grid.col_count];
    let mut cursor = 0usize;
    for child in &table_box.children {
        if cursor >= grid.col_count {
            break;
        }
        match get_display(child, styles) {
            Some(DisplayValue::TableColumnGroup) => {
                let has_inner_cols = child
                    .children
                    .iter()
                    .any(|c| get_display(c, styles) == Some(DisplayValue::TableColumn));
                let rg_span = if has_inner_cols {
                    child
                        .children
                        .iter()
                        .filter(|c| get_display(c, styles) == Some(DisplayValue::TableColumn))
                        .map(|c| get_span(c, doc))
                        .sum::<usize>()
                } else {
                    get_span(child, doc)
                };
                let start = cursor.min(grid.col_count);
                let end = (cursor + rg_span).min(grid.col_count);
                let rg_id = child.node_id;
                for slot in col_cover.iter_mut().take(end).skip(start) {
                    slot.0 = rg_id;
                }
                let mut inner_cursor = cursor;
                for inner in &child.children {
                    if get_display(inner, styles) != Some(DisplayValue::TableColumn) {
                        continue;
                    }
                    let cspan = get_span(inner, doc);
                    let istart = inner_cursor.min(grid.col_count);
                    let iend = (inner_cursor + cspan).min(grid.col_count);
                    let col_id = inner.node_id;
                    for slot in col_cover.iter_mut().take(iend).skip(istart) {
                        slot.1 = col_id;
                    }
                    inner_cursor += cspan;
                }
                cursor += rg_span;
            }
            Some(DisplayValue::TableColumn) => {
                let cspan = get_span(child, doc);
                let start = cursor.min(grid.col_count);
                let end = (cursor + cspan).min(grid.col_count);
                let col_id = child.node_id;
                for slot in col_cover.iter_mut().take(end).skip(start) {
                    slot.1 = col_id;
                }
                cursor += cspan;
            }
            _ => {}
        }
    }

    let edge_w = |elem: Option<NodeId>, right: bool| -> f32 {
        let Some(id) = elem else { return 0.0 };
        let Some(es) = styles.get(&id) else { return 0.0 };
        let (w, st) = if right {
            (length_to_px(&es.border_right_width, es), &es.border_right_style)
        } else {
            (length_to_px(&es.border_left_width, es), &es.border_left_style)
        };
        if w <= 0.0 || matches!(st, BorderStyleValue::None | BorderStyleValue::Hidden) {
            return 0.0;
        }
        w
    };

    let cols = grid.col_count;
    let mut lines = vec![0.0f32; cols + 1];
    for i in 0..cols {
        let (g, c) = col_cover[i];
        // 左界线：本列是所属组/列的首列（i==0 或与前列 cover 异号）时组/列 border-left 参线
        let (g_prev, c_prev) = if i > 0 { col_cover[i - 1] } else { (None, None) };
        if g != g_prev {
            lines[i] = lines[i].max(edge_w(g, false));
        }
        if c != c_prev {
            lines[i] = lines[i].max(edge_w(c, false));
        }
        // 右界线：本列是所属组/列的末列（i==cols−1 或与后列 cover 异号）时 border-right 参线
        let (g_next, c_next) = if i + 1 < cols { col_cover[i + 1] } else { (None, None) };
        if g != g_next {
            lines[i + 1] = lines[i + 1].max(edge_w(g, true));
        }
        if c != c_next {
            lines[i + 1] = lines[i + 1].max(edge_w(c, true));
        }
    }
    Some(lines)
}

pub(crate) fn resolve_collapsed_borders(
    table_box: &mut LayoutBox,
    grid: &TableGrid,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
) {
    use zero_style_system::BorderCollapseValue;

    let table_style = match table_box.node_id.and_then(|id| styles.get(&id)) {
        Some(s) => s,
        None => return,
    };

    let is_collapsed = matches!(table_style.border_collapse, BorderCollapseValue::Collapse);

    if !is_collapsed {
        return;
    }

    let table_bt = length_to_px(&table_style.border_top_width, table_style);
    let table_br = length_to_px(&table_style.border_right_width, table_style);
    let table_bb = length_to_px(&table_style.border_bottom_width, table_style);
    let table_bl = length_to_px(&table_style.border_left_width, table_style);

    let row_count = grid.rows.len();
    if row_count == 0 {
        return;
    }
    let last_row = row_count - 1;
    let last_col = grid.col_count.saturating_sub(1);

    // R5288：行间空行指定高度并入内边胜者宽（与 collapse_boundary_winners 的 wh
    // 同源同门——winner-center 真表容器；legacy border-center 行槽不含胜者半带，
    // 并入会带宽而槽不移，故排他）。消费点：内部 TOP 边（行 row_idx-1/row_idx
    // 共享线，含被跳过空行的高度）。
    let empty_row_merge = crate::table::empty_row_merge_enabled()
        && crate::table::collapse_winner_center_table(table_box)
        && matches!(
            table_style.display,
            zero_css_parser::values::DisplayValue::Table | zero_css_parser::values::DisplayValue::InlineTable
        );

    // R3805：列覆盖映射——每列 → 覆盖它的 (colgroup, col) 元素（§17.6.2.1 Column /
    // ColumnGroup 参与左右缘冲突解析的前提）。游标推进与 collect_table_col_backgrounds
    // 的 Pass 1/2 同构：colgroup 占 span（含内部 col 时为其和），col 依次占自身 span。
    let mut col_cover: Vec<(Option<NodeId>, Option<NodeId>)> = vec![(None, None); grid.col_count];
    {
        use crate::table::{get_display, get_span};
        use zero_css_parser::values::DisplayValue;
        let mut cursor = 0usize;
        for child in &table_box.children {
            if cursor >= grid.col_count {
                break;
            }
            let display = get_display(child, styles);
            match display {
                Some(DisplayValue::TableColumnGroup) => {
                    let has_inner_cols = child
                        .children
                        .iter()
                        .any(|c| get_display(c, styles) == Some(DisplayValue::TableColumn));
                    let rg_span = if has_inner_cols {
                        child
                            .children
                            .iter()
                            .filter(|c| get_display(c, styles) == Some(DisplayValue::TableColumn))
                            .map(|c| get_span(c, doc))
                            .sum::<usize>()
                    } else {
                        get_span(child, doc)
                    };
                    let start = cursor.min(grid.col_count);
                    let end = (cursor + rg_span).min(grid.col_count);
                    let rg_id = child.node_id;
                    for slot in col_cover.iter_mut().take(end).skip(start) {
                        slot.0 = rg_id;
                    }
                    // 内部 col 覆盖各自 span（列级来源优先于组级）
                    let mut inner_cursor = cursor;
                    for inner in &child.children {
                        if get_display(inner, styles) != Some(DisplayValue::TableColumn) {
                            continue;
                        }
                        let cspan = get_span(inner, doc);
                        let istart = inner_cursor.min(grid.col_count);
                        let iend = (inner_cursor + cspan).min(grid.col_count);
                        let col_id = inner.node_id;
                        for slot in col_cover.iter_mut().take(iend).skip(istart) {
                            slot.1 = col_id;
                        }
                        inner_cursor += cspan;
                    }
                    cursor += rg_span;
                }
                Some(DisplayValue::TableColumn) => {
                    let cspan = get_span(child, doc);
                    let start = cursor.min(grid.col_count);
                    let end = (cursor + cspan).min(grid.col_count);
                    let col_id = child.node_id;
                    for slot in col_cover.iter_mut().take(end).skip(start) {
                        slot.1 = col_id;
                    }
                    cursor += cspan;
                }
                _ => {}
            }
        }
    }

    /// 单元格四边边框信息（宽度 + 样式），从 ComputedStyle 读取
    #[derive(Clone)]
    struct CellBorderInfo {
        top_w: f32,
        top_s: BorderStyleValue,
        right_w: f32,
        right_s: BorderStyleValue,
        bottom_w: f32,
        bottom_s: BorderStyleValue,
        left_w: f32,
        left_s: BorderStyleValue,
    }

    // 阶段 1：收集所有单元格的边框信息（从 ComputedStyle 读取）
    // cell_border_data[row_idx][cell_idx] = CellBorderInfo
    // cell_col_map[row_idx][col] = cell_idx（该列对应的单元格在行内的索引）
    let mut cell_border_data: Vec<Vec<Option<CellBorderInfo>>> = Vec::with_capacity(row_count);
    let mut cell_col_map: Vec<Vec<usize>> = Vec::with_capacity(row_count);

    for row in grid.rows.iter() {
        let mut borders = Vec::with_capacity(row.cells.len());
        let mut col_map = vec![0usize; grid.col_count];

        let row_box = match get_row_box(table_box, row) {
            Some(b) => b,
            None => {
                cell_border_data.push(borders);
                cell_col_map.push(col_map);
                continue;
            }
        };

        for (cell_idx, cell) in row.cells.iter().enumerate() {
            let cell_box = match get_cell_box(row_box, cell) {
                Some(b) => b,
                None => {
                    borders.push(None);
                    continue;
                }
            };

            let cell_style = match cell_box.node_id.and_then(|id| styles.get(&id)) {
                Some(s) => s,
                None => {
                    borders.push(None);
                    continue;
                }
            };

            let info = CellBorderInfo {
                top_w: length_to_px(&cell_style.border_top_width, cell_style),
                top_s: cell_style.border_top_style.clone(),
                right_w: length_to_px(&cell_style.border_right_width, cell_style),
                right_s: cell_style.border_right_style.clone(),
                bottom_w: length_to_px(&cell_style.border_bottom_width, cell_style),
                bottom_s: cell_style.border_bottom_style.clone(),
                left_w: length_to_px(&cell_style.border_left_width, cell_style),
                left_s: cell_style.border_left_style.clone(),
            };

            for slot in col_map
                .iter_mut()
                .take(cell.col_end.min(grid.col_count))
                .skip(cell.col_start)
            {
                *slot = cell_idx;
            }

            borders.push(Some(info));
        }

        cell_border_data.push(borders);
        cell_col_map.push(col_map);
    }

    // R3805：Column/ColumnGroup 边框参与左右缘冲突的解析 helper（§17.6.2.1 优先级
    // Cell > Row > RowGroup > Column > ColumnGroup > Table，故在 Table 之后、RowGroup
    // 之前解析）。col/colgroup 的 border 仅作用于其覆盖列的左右缘（§17.5.3 表格层）。
    fn resolve_element_side(
        winner: &mut (f32, BorderStyleValue, u32, BorderSource),
        elem_id: Option<NodeId>,
        side: u8,
        styles: &HashMap<NodeId, ComputedStyle>,
    ) {
        let Some(id) = elem_id else { return };
        let Some(es) = styles.get(&id) else { return };
        let (w, st, color) = match side {
            1 => (
                length_to_px(&es.border_right_width, es),
                &es.border_right_style,
                color_value_to_u32(&es.border_right_color, &es.color),
            ),
            3 => (
                length_to_px(&es.border_left_width, es),
                &es.border_left_style,
                color_value_to_u32(&es.border_left_color, &es.color),
            ),
            _ => return,
        };
        if w <= 0.0 || matches!(st, BorderStyleValue::None | BorderStyleValue::Hidden) {
            return;
        }
        let (ref mut win_w, ref mut win_s, ref mut win_color, ref mut win_src) = *winner;
        let res = resolve_border((*win_w, win_s, *win_src), (w, st, BorderSource::Column));
        if let BorderSource::Column = res {
            *win_w = w;
            *win_s = st.clone();
            *win_color = color;
            *win_src = BorderSource::Column;
        }
    }

    // 阶段 2：解析所有边框冲突，收集需要覆盖的边框值
    // 格式：((row_idx, cell_idx), side, width, color_override, style_override)
    // side: 0=top, 1=right, 2=bottom, 3=left
    // color_override: Some(rgba_u32) 表示使用此颜色替代 cell 原始颜色
    // style_override: Some(BorderStyleValue) 表示使用此样式替代 cell 原始样式
    #[allow(clippy::type_complexity)]
    let mut overrides: Vec<((usize, usize), u8, f32, Option<u32>, Option<BorderStyleValue>)> = Vec::new();

    for (row_idx, row) in grid.rows.iter().enumerate() {
        for (cell_idx, cell) in row.cells.iter().enumerate() {
            let Some(Some(cb)) = cell_border_data.get(row_idx).and_then(|b| b.get(cell_idx)) else {
                continue;
            };

            let is_first_row = row_idx == 0;
            let _is_last_row = row_idx == last_row;
            let is_first_col = cell.col_start == 0;
            let is_last_col = cell.col_end > last_col;

            // ── Top edge ──
            if is_first_row {
                // 外边缘：table vs rowgroup vs cell（CSS 2.1 §17.6.2.1 多来源解析）
                // 优先级：Cell > Row > RowGroup > Table
                // 先解析低优先级对，再与高优先级比较
                let rg_info = get_row_group_border_info(table_box, grid, row_idx, styles, 0);
                let (mut win_w, mut win_s) = (table_bt, &table_style.border_top_style as &BorderStyleValue);
                let mut win_color = color_value_to_u32(&table_style.border_top_color, &table_style.color);
                let mut win_src = BorderSource::Table;
                if let Some((rg_w, rg_s, rg_c)) = rg_info {
                    let winner = resolve_border((win_w, win_s, win_src), (rg_w, rg_s, BorderSource::RowGroup));
                    if winner == BorderSource::RowGroup {
                        win_w = rg_w;
                        win_s = rg_s;
                        win_color = rg_c;
                        win_src = BorderSource::RowGroup;
                    }
                }
                let winner = resolve_border((win_w, win_s, win_src), (cb.top_w, &cb.top_s, BorderSource::Cell));
                if winner != BorderSource::Cell {
                    if matches!(cb.top_s, BorderStyleValue::Hidden) {
                        overrides.push(((row_idx, cell_idx), 0, 0.0, None, None));
                    } else {
                        let style_ov = if win_s != &cb.top_s { Some(win_s.clone()) } else { None };
                        overrides.push(((row_idx, cell_idx), 0, win_w, Some(win_color), style_ov));
                    }
                } else if matches!(cb.top_s, BorderStyleValue::Hidden) {
                    overrides.push(((row_idx, cell_idx), 0, 0.0, None, None));
                }
            } else if row_idx > 0 {
                // 内部边：上一行同列 cell 的 bottom vs 当前 cell 的 top
                let prev_col_map = &cell_col_map[row_idx - 1];
                // 找到上一行中覆盖当前 cell 第一列的单元格
                let col_to_check = cell.col_start.min(grid.col_count.saturating_sub(1));
                let prev_cell_idx = prev_col_map[col_to_check];
                if let Some(Some(prev_cb)) = cell_border_data.get(row_idx - 1).and_then(|b| b.get(prev_cell_idx)) {
                    // hidden 样式优先：强制宽度为 0
                    if matches!(cb.top_s, BorderStyleValue::Hidden)
                        || matches!(prev_cb.bottom_s, BorderStyleValue::Hidden)
                    {
                        // hidden 强制两侧宽度为 0
                        overrides.push(((row_idx, cell_idx), 0, 0.0, None, None));
                        overrides.push(((row_idx - 1, prev_cell_idx), 2, 0.0, None, None));
                    } else {
                        // Cell-vs-Cell 内部边：手动判断哪个 cell 的边框获胜
                        // resolve_border 在两边都是 Cell 时无法区分具体哪个 cell 赢
                        // CSS 2.1 §17.6.2.1：同 style 同 width 平局时，最左/最上格胜出（用 >=）。
                        let prev_a_wins = {
                            let prio_a = border_style_priority(&prev_cb.bottom_s);
                            let prio_b = border_style_priority(&cb.top_s);
                            if prio_a != prio_b {
                                prio_a > prio_b
                            } else {
                                prev_cb.bottom_w.floor() >= cb.top_w.floor()
                            }
                        };
                        let (mut win_w, win_style) = if prev_a_wins {
                            (prev_cb.bottom_w, &prev_cb.bottom_s)
                        } else {
                            (cb.top_w, &cb.top_s)
                        };
                        // R5288：被跳过空行（本行与上一行之间的 DOM 空行）的指定高度
                        // 并入该格线胜者带（grid.empty_row_extra[row_idx]，与
                        // collapse_boundary_winners 的 wh 同源）——带跨上 cell 内容底
                        // 到下 cell 内容顶，paint 半带合成恰好覆盖空行槽位。
                        if empty_row_merge {
                            win_w += grid.empty_row_extra.get(row_idx).copied().unwrap_or(0.0);
                        }
                        // 提前取两侧颜色：§17.6.2.1 平局异色时也须把胜出色 propagate 到败者侧
                        //（旧触发条件只看宽/style 差，同宽同 style 异色平局不推 override → 共享边
                        // 被相邻两格各画半宽异色，border-conflict-element-001a 谱系，R1626）。
                        let prev_bottom_color =
                            get_cell_border_color(table_box, grid, row_idx - 1, prev_cell_idx, 2, styles);
                        let cur_top_color = get_cell_border_color(table_box, grid, row_idx, cell_idx, 0, styles);
                        let colors_differ = matches!(
                            (prev_bottom_color, cur_top_color),
                            (Some(wc), Some(cc)) if wc != cc
                        );
                        // 覆盖当前 cell 的顶边（side=0）
                        let need_override_cur = (win_w - cb.top_w).abs() > 0.001
                            || win_style != &cb.top_s
                            || (prev_a_wins && colors_differ);
                        if need_override_cur {
                            let win_color = if prev_a_wins { prev_bottom_color } else { None };
                            let style_ov = if win_style != &cb.top_s {
                                Some(win_style.clone())
                            } else {
                                None
                            };
                            overrides.push(((row_idx, cell_idx), 0, win_w, win_color, style_ov));
                        }
                        // 覆盖上一行 cell 的底边（side=2）—— CSS 2.1 §17.6.2.1 双侧同步
                        let need_override_prev = (win_w - prev_cb.bottom_w).abs() > 0.001
                            || win_style != &prev_cb.bottom_s
                            || (!prev_a_wins && colors_differ);
                        if need_override_prev {
                            let win_color = if !prev_a_wins { cur_top_color } else { None };
                            let style_ov = if win_style != &prev_cb.bottom_s {
                                Some(win_style.clone())
                            } else {
                                None
                            };
                            overrides.push(((row_idx - 1, prev_cell_idx), 2, win_w, win_color, style_ov));
                        }
                    }
                }
            }

            // ── Bottom edge ──
            // CSS 2.1 §17.6.2：rowspan 单元格的底边在最后跨越行的底部。
            let cell_last_row = row_idx + cell.rowspan - 1;
            let cell_at_table_bottom = cell_last_row >= last_row;

            if cell_at_table_bottom {
                // 单元格底边在表格底部：table vs rowgroup vs cell 多来源解析
                let rg_info = get_row_group_border_info(table_box, grid, cell_last_row, styles, 2);
                let (mut win_w, mut win_s) = (table_bb, &table_style.border_bottom_style as &BorderStyleValue);
                let mut win_color = color_value_to_u32(&table_style.border_bottom_color, &table_style.color);
                let mut win_src = BorderSource::Table;
                if let Some((rg_w, rg_s, rg_c)) = rg_info {
                    let winner = resolve_border((win_w, win_s, win_src), (rg_w, rg_s, BorderSource::RowGroup));
                    if winner == BorderSource::RowGroup {
                        win_w = rg_w;
                        win_s = rg_s;
                        win_color = rg_c;
                        win_src = BorderSource::RowGroup;
                    }
                }
                let winner = resolve_border((win_w, win_s, win_src), (cb.bottom_w, &cb.bottom_s, BorderSource::Cell));
                if winner != BorderSource::Cell {
                    if matches!(cb.bottom_s, BorderStyleValue::Hidden) {
                        overrides.push(((row_idx, cell_idx), 2, 0.0, None, None));
                    } else {
                        let style_ov = if win_s != &cb.bottom_s {
                            Some(win_s.clone())
                        } else {
                            None
                        };
                        overrides.push(((row_idx, cell_idx), 2, win_w, Some(win_color), style_ov));
                    }
                } else if matches!(cb.bottom_s, BorderStyleValue::Hidden) {
                    overrides.push(((row_idx, cell_idx), 2, 0.0, None, None));
                }
            }

            // CSS 2.1 §17.6.2.1：行边框参与边框冲突解决。
            // 检查单元格底边所在行的 border-bottom。
            if cell_last_row < row_count
                && let Some(row_at_bottom) = grid.rows.get(cell_last_row)
            {
                let row_box_ref = get_row_box(table_box, row_at_bottom);
                if let Some(rb) = row_box_ref
                    && let Some(rs) = rb.node_id.and_then(|id| styles.get(&id))
                {
                    let row_bb = length_to_px(&rs.border_bottom_width, rs);
                    if row_bb > 0.0
                        && !matches!(
                            rs.border_bottom_style,
                            BorderStyleValue::None | BorderStyleValue::Hidden
                        )
                    {
                        // 行边框与单元格边框冲突解决
                        let winner = resolve_border(
                            (cb.bottom_w, &cb.bottom_s, BorderSource::Cell),
                            (row_bb, &rs.border_bottom_style, BorderSource::Row),
                        );
                        if winner == BorderSource::Row {
                            // 行边框获胜：使用行的颜色和宽度
                            let row_color = color_value_to_u32(&rs.border_bottom_color, &rs.color);
                            overrides.push((
                                (row_idx, cell_idx),
                                2,
                                row_bb,
                                Some(row_color),
                                Some(rs.border_bottom_style.clone()),
                            ));
                        }
                    }
                }
            }

            // CSS 2.1 §17.6.2.1：行边框参与顶边冲突解决（镜像下方 BOTTOM 的 ROW 处理，
            // 补 TOP 对称缺口——原仅 BOTTOM 读 row border-bottom，TOP 漏 row border-top）。
            // 单元格顶边所在起始行（row_idx）的 border-top 与单元格 border-top 冲突解决。
            if row_idx < row_count
                && let Some(row_at_top) = grid.rows.get(row_idx)
            {
                let row_box_ref = get_row_box(table_box, row_at_top);
                if let Some(rb) = row_box_ref
                    && let Some(rs) = rb.node_id.and_then(|id| styles.get(&id))
                {
                    let row_bt = length_to_px(&rs.border_top_width, rs);
                    if row_bt > 0.0 && !matches!(rs.border_top_style, BorderStyleValue::None | BorderStyleValue::Hidden)
                    {
                        // 行边框与单元格顶边冲突解决
                        let winner = resolve_border(
                            (cb.top_w, &cb.top_s, BorderSource::Cell),
                            (row_bt, &rs.border_top_style, BorderSource::Row),
                        );
                        if winner == BorderSource::Row {
                            // 行边框获胜：使用行的颜色和宽度
                            let row_color = color_value_to_u32(&rs.border_top_color, &rs.color);
                            overrides.push((
                                (row_idx, cell_idx),
                                0,
                                row_bt,
                                Some(row_color),
                                Some(rs.border_top_style.clone()),
                            ));
                        }
                    }
                }
            }

            // ── Left edge ──
            if is_first_col {
                // 外边缘：table vs rowgroup vs cell 多来源解析
                let rg_info = get_row_group_border_info(table_box, grid, row_idx, styles, 3);
                let (mut win_w, mut win_s) = (table_bl, &table_style.border_left_style as &BorderStyleValue);
                let mut win_color = color_value_to_u32(&table_style.border_left_color, &table_style.color);
                let mut win_src = BorderSource::Table;
                // R3805：ColumnGroup → Column 依次解析（col 覆盖列的列级来源优先于组级）。
                // R3810：改为就地可变元组——旧代码传 `&mut (win_w, win_s.clone(), …)` 临时
                // 副本，resolve_element_side 的胜出结果随临时值丢弃，col/colgroup 边框从未
                // 真正进入 winner（border-*-width-applies-to-005/006 的 col 边框失权根因）。
                let cover = col_cover.get(cell.col_start).copied().unwrap_or((None, None));
                let mut cover_win = (win_w, win_s.clone(), win_color, win_src);
                resolve_element_side(&mut cover_win, cover.0, 3, styles);
                resolve_element_side(&mut cover_win, cover.1, 3, styles);
                win_w = cover_win.0;
                win_s = &cover_win.1;
                win_color = cover_win.2;
                win_src = cover_win.3;
                if let Some((rg_w, rg_s, rg_c)) = rg_info {
                    let winner = resolve_border((win_w, win_s, win_src), (rg_w, rg_s, BorderSource::RowGroup));
                    if winner == BorderSource::RowGroup {
                        win_w = rg_w;
                        win_s = rg_s;
                        win_color = rg_c;
                        win_src = BorderSource::RowGroup;
                    }
                }
                // R3805：Row 参与左缘冲突（CSS2 §17.6.2.1 优先级 Cell > Row > RowGroup > Table；
                // 旧实现 Row 仅参与顶/底缘，display:table-row 的 border-left 在 collapse 中失权——
                // border-left-width-applies-to-004 族 driving）。
                if let Some(rb) = get_row_box(table_box, row)
                    && let Some(rs) = rb.node_id.and_then(|id| styles.get(&id))
                {
                    let row_bl = length_to_px(&rs.border_left_width, rs);
                    if row_bl > 0.0
                        && !matches!(rs.border_left_style, BorderStyleValue::None | BorderStyleValue::Hidden)
                    {
                        let winner = resolve_border(
                            (win_w, win_s, win_src),
                            (row_bl, &rs.border_left_style, BorderSource::Row),
                        );
                        if winner == BorderSource::Row {
                            win_w = row_bl;
                            win_s = &rs.border_left_style;
                            win_color = color_value_to_u32(&rs.border_left_color, &rs.color);
                            win_src = BorderSource::Row;
                        }
                    }
                }
                let winner = resolve_border((win_w, win_s, win_src), (cb.left_w, &cb.left_s, BorderSource::Cell));
                if winner != BorderSource::Cell {
                    if matches!(cb.left_s, BorderStyleValue::Hidden) {
                        overrides.push(((row_idx, cell_idx), 3, 0.0, None, None));
                    } else {
                        let style_ov = if win_s != &cb.left_s { Some(win_s.clone()) } else { None };
                        overrides.push(((row_idx, cell_idx), 3, win_w, Some(win_color), style_ov));
                    }
                } else if matches!(cb.left_s, BorderStyleValue::Hidden) {
                    overrides.push(((row_idx, cell_idx), 3, 0.0, None, None));
                }
            } else if cell.col_start > 0 {
                // 内部边：左侧 cell 的 right vs 当前 cell 的 left
                let left_cell_idx = cell_col_map[row_idx][cell.col_start - 1];
                if let Some(Some(left_cb)) = cell_border_data.get(row_idx).and_then(|b| b.get(left_cell_idx)) {
                    if matches!(cb.left_s, BorderStyleValue::Hidden)
                        || matches!(left_cb.right_s, BorderStyleValue::Hidden)
                    {
                        // hidden 强制两侧宽度为 0
                        overrides.push(((row_idx, cell_idx), 3, 0.0, None, None));
                        overrides.push(((row_idx, left_cell_idx), 1, 0.0, None, None));
                    } else {
                        // Cell-vs-Cell 内部边：手动判断哪个 cell 的边框获胜
                        // CSS 2.1 §17.6.2.1：同 style 同 width 平局时，最左/最上格胜出（用 >=）。
                        let left_a_wins = {
                            let prio_a = border_style_priority(&left_cb.right_s);
                            let prio_b = border_style_priority(&cb.left_s);
                            if prio_a != prio_b {
                                prio_a > prio_b
                            } else {
                                left_cb.right_w.floor() >= cb.left_w.floor()
                            }
                        };
                        let (win_w, win_style) = if left_a_wins {
                            (left_cb.right_w, &left_cb.right_s)
                        } else {
                            (cb.left_w, &cb.left_s)
                        };
                        // 提前取两侧颜色：平局异色时也须把胜出色 propagate 到败者侧（R1626）。
                        let left_right_color =
                            get_cell_border_color(table_box, grid, row_idx, left_cell_idx, 1, styles);
                        let cur_left_color = get_cell_border_color(table_box, grid, row_idx, cell_idx, 3, styles);
                        let colors_differ = matches!(
                            (left_right_color, cur_left_color),
                            (Some(wc), Some(cc)) if wc != cc
                        );
                        // 覆盖当前 cell 的左边（side=3）
                        let need_override_cur = (win_w - cb.left_w).abs() > 0.001
                            || win_style != &cb.left_s
                            || (left_a_wins && colors_differ);
                        if need_override_cur {
                            let win_color = if left_a_wins { left_right_color } else { None };
                            let style_ov = if win_style != &cb.left_s {
                                Some(win_style.clone())
                            } else {
                                None
                            };
                            overrides.push(((row_idx, cell_idx), 3, win_w, win_color, style_ov));
                        }
                        // 覆盖左侧 cell 的右边（side=1）—— CSS 2.1 §17.6.2.1 双侧同步
                        let need_override_left = (win_w - left_cb.right_w).abs() > 0.001
                            || win_style != &left_cb.right_s
                            || (!left_a_wins && colors_differ);
                        if need_override_left {
                            let win_color = if !left_a_wins { cur_left_color } else { None };
                            let style_ov = if win_style != &left_cb.right_s {
                                Some(win_style.clone())
                            } else {
                                None
                            };
                            overrides.push(((row_idx, left_cell_idx), 1, win_w, win_color, style_ov));
                        }
                    }
                }
            }

            // ── Right edge ──
            if is_last_col {
                // 外边缘：table vs rowgroup vs cell 多来源解析
                let rg_info = get_row_group_border_info(table_box, grid, row_idx, styles, 1);
                let (mut win_w, mut win_s) = (table_br, &table_style.border_right_style as &BorderStyleValue);
                let mut win_color = color_value_to_u32(&table_style.border_right_color, &table_style.color);
                let mut win_src = BorderSource::Table;
                // R3805：ColumnGroup → Column 依次解析（镜像左缘）。R3810 同左缘改就地
                // 可变元组（临时副本丢弃胜出结果的同根因）。
                let cover = col_cover.get(cell.col_start).copied().unwrap_or((None, None));
                let mut cover_win = (win_w, win_s.clone(), win_color, win_src);
                resolve_element_side(&mut cover_win, cover.0, 1, styles);
                resolve_element_side(&mut cover_win, cover.1, 1, styles);
                win_w = cover_win.0;
                win_s = &cover_win.1;
                win_color = cover_win.2;
                win_src = cover_win.3;
                if let Some((rg_w, rg_s, rg_c)) = rg_info {
                    let winner = resolve_border((win_w, win_s, win_src), (rg_w, rg_s, BorderSource::RowGroup));
                    if winner == BorderSource::RowGroup {
                        win_w = rg_w;
                        win_s = rg_s;
                        win_color = rg_c;
                        win_src = BorderSource::RowGroup;
                    }
                }
                // R3805：Row 参与右缘冲突（镜像左缘，§17.6.2.1 Cell > Row > RowGroup > Table）。
                if let Some(rb) = get_row_box(table_box, row)
                    && let Some(rs) = rb.node_id.and_then(|id| styles.get(&id))
                {
                    let row_br = length_to_px(&rs.border_right_width, rs);
                    if row_br > 0.0
                        && !matches!(rs.border_right_style, BorderStyleValue::None | BorderStyleValue::Hidden)
                    {
                        let winner = resolve_border(
                            (win_w, win_s, win_src),
                            (row_br, &rs.border_right_style, BorderSource::Row),
                        );
                        if winner == BorderSource::Row {
                            win_w = row_br;
                            win_s = &rs.border_right_style;
                            win_color = color_value_to_u32(&rs.border_right_color, &rs.color);
                            win_src = BorderSource::Row;
                        }
                    }
                }
                let winner = resolve_border((win_w, win_s, win_src), (cb.right_w, &cb.right_s, BorderSource::Cell));
                if winner != BorderSource::Cell {
                    if matches!(cb.right_s, BorderStyleValue::Hidden) {
                        overrides.push(((row_idx, cell_idx), 1, 0.0, None, None));
                    } else {
                        let style_ov = if win_s != &cb.right_s {
                            Some(win_s.clone())
                        } else {
                            None
                        };
                        // R5100：行/行组胜出右缘 → side 4（= side 1 + cell 宽增长，
                        // §17.6.1 边框区外扩；border-right-width-applies-to-001..004
                        // 族实证）。Table/ColumnGroup/Column 胜出维持 side 1（带绘于
                        // 表内容区内缘——005 colgroup 胜出 A/B 判例，外扩翻红）。
                        let side = if matches!(win_src, BorderSource::Row | BorderSource::RowGroup) {
                            4
                        } else {
                            1
                        };
                        overrides.push(((row_idx, cell_idx), side, win_w, Some(win_color), style_ov));
                    }
                } else if matches!(cb.right_s, BorderStyleValue::Hidden) {
                    overrides.push(((row_idx, cell_idx), 1, 0.0, None, None));
                }
            }
        }
    }

    // 阶段 3：应用所有边框覆盖到 LayoutBox
    for ((row_idx, cell_idx), side, width, color_override, style_override) in overrides {
        // R5284：hidden 胜者零宽——CSS2.1 §17.6.2.1 hidden 抑制该缘一切边框，paint
        // 不出线且不占布局空间（与 none 同为零消费；used border 不变量同
        // tree.rs border_px / apply_collapse_content_half_shift 口径）。否则 specified
        // 初值 medium=3px 随 hidden 胜者进盒（rules=groups 表 hidden 提示的周界
        // cell 盒 +3px 内容错位根因），paint 端跳过 hidden 而布局端消费宽度。
        let width = match &style_override {
            Some(BorderStyleValue::Hidden) => 0.0,
            _ => width,
        };
        let row = &grid.rows[row_idx];
        let row_box = match get_row_box_mut(table_box, row) {
            Some(b) => b,
            None => continue,
        };
        let cell = &row.cells[cell_idx];
        let cell_box = if let Some(rg_idx) = cell.parent_rg_idx {
            row_box
                .children
                .get_mut(rg_idx)
                .and_then(|rg| rg.children.get_mut(cell.child_index))
        } else {
            row_box.children.get_mut(cell.child_index)
        };
        let Some(cell_box) = cell_box else {
            continue;
        };
        match side {
            0 => {
                cell_box.border_top = width;
                if let Some(c) = color_override {
                    cell_box.collapsed_border_color_overrides.get_or_insert_default()[0] = Some(c);
                }
                if let Some(s) = style_override {
                    cell_box.collapsed_border_style_overrides[0] = Some(s);
                }
            }
            1 => {
                cell_box.border_right = width;
                if let Some(c) = color_override {
                    cell_box.collapsed_border_color_overrides.get_or_insert_default()[1] = Some(c);
                }
                if let Some(s) = style_override {
                    cell_box.collapsed_border_style_overrides[1] = Some(s);
                }
            }
            // R5100：side 4 = 右缘 + cell 宽增长（行/行组胜出右缘，§17.6.1 边框区
            // 外扩语义）。colgroup/column/table 胜出走 side 1（带绘于内容区内缘，
            // 005 A/B 判例）。side 4 仅由右缘外边缘 section 发射。
            // R5282：winner-center 下槽宽已含周界胜者内半（cell 盒右缘 = 格线），
            // 带绘于盒缘外半落表盒外侧半带内——增长会把盒推过格线（chromium 探针：
            // rowgroup border-right 30 表盒 130 = extent 115 + 15，cell 盒 [50,115)
            // 即到格线），增长仅 legacy 模型需要。
            4 => {
                let prev = cell_box.border_right;
                cell_box.border_right = width;
                if width > prev && !crate::table::collapse_winner_center_enabled() {
                    cell_box.width += width - prev;
                }
                if let Some(c) = color_override {
                    cell_box.collapsed_border_color_overrides.get_or_insert_default()[1] = Some(c);
                }
                if let Some(s) = style_override {
                    cell_box.collapsed_border_style_overrides[1] = Some(s);
                }
            }
            2 => {
                // R5100（CSS2 §17.6.1 collapsing border model）：胜出边框宽入 cell
                // border-box——底缘 override 变宽时 cell 高同步增长（converter 侧按
                // 原 border 记账），行高/表高随 Σ cell 增长（border-bottom-width-
                // applies-to-001 族：rowgroup border-bottom 96px 胜出但 cell 高 0，
                // 底缘带绘于 cell 底边之 upside 方块错位顶部）。缩窄（delta<0）不收缩
                // 高（converter 记账的 border 分量不动，仅变宽切片）。
                let prev = cell_box.border_bottom;
                cell_box.border_bottom = width;
                // R5282：winner-center 行槽已含下格线胜者半宽（镜像 side 4 门）。
                if width > prev && !crate::table::collapse_winner_center_enabled() {
                    cell_box.height += width - prev;
                }
                if let Some(c) = color_override {
                    cell_box.collapsed_border_color_overrides.get_or_insert_default()[2] = Some(c);
                }
                if let Some(s) = style_override {
                    cell_box.collapsed_border_style_overrides[2] = Some(s);
                }
            }
            3 => {
                cell_box.border_left = width;
                if let Some(c) = color_override {
                    cell_box.collapsed_border_color_overrides.get_or_insert_default()[3] = Some(c);
                }
                if let Some(s) = style_override {
                    cell_box.collapsed_border_style_overrides[3] = Some(s);
                }
            }
            _ => {}
        }
    }

    // 阶段 4：标记外边缘单元格，供 paint 阶段判断是否减半边框厚度
    // CSS 2.1 §17.6.2：外边缘的边框没有邻居共享，应绘制完整厚度
    for (row_idx, row) in grid.rows.iter().enumerate() {
        for cell in &row.cells {
            let row_box = match get_row_box_mut(table_box, row) {
                Some(b) => b,
                None => continue,
            };
            let cell_box = if let Some(rg_idx) = cell.parent_rg_idx {
                row_box
                    .children
                    .get_mut(rg_idx)
                    .and_then(|rg| rg.children.get_mut(cell.child_index))
            } else {
                row_box.children.get_mut(cell.child_index)
            };
            let Some(cell_box) = cell_box else {
                continue;
            };
            let is_first_row = row_idx == 0;
            let actual_last_row = row_idx + cell.rowspan - 1;
            let cell_at_bottom = actual_last_row >= last_row;
            let is_first_col = cell.col_start == 0;
            let is_last_col = cell.col_end > last_col;
            if is_first_row {
                cell_box.collapsed_border_outer_edge[0] = true;
            }
            if is_last_col {
                cell_box.collapsed_border_outer_edge[1] = true;
            }
            if cell_at_bottom {
                cell_box.collapsed_border_outer_edge[2] = true;
            }
            if is_first_col {
                cell_box.collapsed_border_outer_edge[3] = true;
            }
        }
    }
}

/// 边框来源优先级（CSS 2.1 §17.6.2.1）。
#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum BorderSource {
    Table = 0, // 最低优先级
    ColumnGroup = 1,
    Column = 2,
    RowGroup = 3,
    Row = 4,
    Cell = 5, // 最高优先级
}

/// border-style 优先级数值。
///
/// CSS 2.1 §17.6.2.1 中边的优先级顺序：
/// hidden > double > solid > dashed > dotted > ridge > outset > groove > inset > none
pub(crate) fn border_style_priority(style: &BorderStyleValue) -> i32 {
    use BorderStyleValue;
    match style {
        BorderStyleValue::Hidden => 100, // hidden 最高（强制为空）
        BorderStyleValue::None => -1,    // none 最低（等价于无边框）
        BorderStyleValue::Double => 8,
        BorderStyleValue::Solid => 7,
        BorderStyleValue::Dashed => 6,
        BorderStyleValue::Dotted => 5,
        BorderStyleValue::Ridge => 4,
        BorderStyleValue::Outset => 3,
        BorderStyleValue::Groove => 2,
        BorderStyleValue::Inset => 1,
    }
}

/// 解析两条边框的冲突，返回胜出方的来源。
///
/// 比较规则（CSS 2.1 §17.6.2.1）：
/// 1. hidden 样式总是胜出
/// 2. none 样式总是输
/// 3. 更高的 style 优先级胜出
/// 4. 同一 style 时，更宽的边框胜出（宽度先 floor 到整数像素再比较）
/// 5. 同 width 同 style 时，更高来源优先级胜出
pub(crate) fn resolve_border(
    a: (f32, &BorderStyleValue, BorderSource),
    b: (f32, &BorderStyleValue, BorderSource),
) -> BorderSource {
    let (width_a, style_a, source_a) = a;
    let (width_b, style_b, source_b) = b;

    // hidden 总是胜出
    if matches!(style_a, BorderStyleValue::Hidden) {
        return source_a;
    }
    if matches!(style_b, BorderStyleValue::Hidden) {
        return source_b;
    }

    // none 总是输
    let a_is_none = matches!(style_a, BorderStyleValue::None);
    let b_is_none = matches!(style_b, BorderStyleValue::None);
    if a_is_none && !b_is_none {
        return source_b;
    }
    if b_is_none && !a_is_none {
        return source_a;
    }

    // style 优先级
    let prio_a = border_style_priority(style_a);
    let prio_b = border_style_priority(style_b);
    if prio_a > prio_b {
        return source_a;
    }
    if prio_b > prio_a {
        return source_b;
    }

    // 同 style 时比 width（floor 到整数像素再比较，w3c/csswg-drafts#606）
    let fw_a = width_a.floor();
    let fw_b = width_b.floor();
    if fw_a > fw_b {
        return source_a;
    }
    if fw_b > fw_a {
        return source_b;
    }

    // 同 width 同 style 时比来源优先级
    if source_a as i32 >= source_b as i32 {
        source_a
    } else {
        source_b
    }
}

/// 将 border width LengthValue 转换为像素值。
///
/// Percent/auto/intrinsic 不属于 border-width used value；direct-style 残留时按 0 处理。
pub(crate) fn length_to_px(value: &zero_css_parser::values::LengthValue, style: &ComputedStyle) -> f32 {
    use zero_css_parser::values::LengthValue;
    match value {
        LengthValue::Auto
        | LengthValue::Percentage(_)
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::FitContent(_) => 0.0,
        other => {
            let font_size_px = zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None);
            zero_style_system::computed::resolve_length(other, font_size_px, None, None) as f32
        }
    }
}

/// 将 ColorValue 转换为 RGBA u32 格式（0xRRGGBBAA）。
///
/// `current` 为元素自身计算 `color`，用于解析 `currentColor`（CSS-Color §resolving；
/// border-color 初始值即 currentColor）。`transparent` 必须保留 alpha=0——旧实现
/// 落入黑色 fallback 使 collapse 胜出边被画成不透明黑（CSS2 §17.6.2 table-backgrounds
/// bc/bs 族 driving，transparent 边框应不可见）。
pub(crate) fn color_value_to_u32(
    color: &zero_css_parser::values::ColorValue,
    current: &zero_css_parser::values::ColorValue,
) -> u32 {
    match color {
        zero_css_parser::values::ColorValue::CurrentColor => {
            if current != color {
                return color_value_to_u32(current, current);
            }
            0x000000FF
        }
        zero_css_parser::values::ColorValue::Transparent => 0x00000000,
        zero_css_parser::values::ColorValue::Rgba(r, g, b, a) => {
            ((*r as u32) << 24) | ((*g as u32) << 16) | ((*b as u32) << 8) | (*a as u32)
        }
        zero_css_parser::values::ColorValue::Named(name) => {
            // 常见颜色名称到 RGBA 的映射
            match name.to_lowercase().as_str() {
                "green" => 0x008000FF,
                "red" => 0xFF0000FF,
                "blue" => 0x0000FFFF,
                "black" => 0x000000FF,
                "white" => 0xFFFFFFFF,
                "orange" => 0xFFA500FF,
                "yellow" => 0xFFFF00FF,
                "purple" => 0x800080FF,
                "cyan" | "aqua" => 0x00FFFFFF,
                "magenta" | "fuchsia" => 0xFF00FFFF,
                "silver" => 0xC0C0C0FF,
                "gray" | "grey" => 0x808080FF,
                "maroon" => 0x800000FF,
                "olive" => 0x808000FF,
                "navy" => 0x000080FF,
                "teal" => 0x008080FF,
                "lime" => 0x00FF00FF,
                _ => 0x000000FF,
            }
        }
        _ => 0x000000FF,
    }
}

/// 获取指定单元格指定边的边框颜色（RGBA u32）。
/// side: 0=top, 1=right, 2=bottom, 3=left
pub(crate) fn get_cell_border_color(
    table_box: &LayoutBox,
    grid: &TableGrid,
    row_idx: usize,
    cell_idx: usize,
    side: u8,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> Option<u32> {
    let row = grid.rows.get(row_idx)?;
    let row_box = get_row_box(table_box, row)?;
    let cell = row.cells.get(cell_idx)?;
    let cell_box = get_cell_box(row_box, cell)?;
    let cell_style = cell_box.node_id.and_then(|id| styles.get(&id))?;
    let color = match side {
        0 => &cell_style.border_top_color,
        1 => &cell_style.border_right_color,
        2 => &cell_style.border_bottom_color,
        3 => &cell_style.border_left_color,
        _ => return None,
    };
    Some(color_value_to_u32(color, &cell_style.color))
}

/// 获取行所在的行组（tbody/thead/tfoot）的边框信息。
/// 返回 (width, style, color) 用于参与外边缘的边框冲突解决。
/// 如果行不在行组内或行组没有有效边框，返回 None。
pub(crate) fn get_row_group_border_info<'a>(
    table_box: &LayoutBox,
    grid: &TableGrid,
    row_idx: usize,
    styles: &'a HashMap<NodeId, ComputedStyle>,
    side: u8, // 0=top, 1=right, 2=bottom, 3=left
) -> Option<(f32, &'a BorderStyleValue, u32)> {
    let row = grid.rows.get(row_idx)?;
    let rg_idx = row.row_group_index?;
    let rg_box = table_box.children.get(rg_idx)?;
    let rg_style = rg_box.node_id.and_then(|id| styles.get(&id))?;
    let (width, style, color) = match side {
        0 => (
            length_to_px(&rg_style.border_top_width, rg_style),
            &rg_style.border_top_style,
            color_value_to_u32(&rg_style.border_top_color, &rg_style.color),
        ),
        1 => (
            length_to_px(&rg_style.border_right_width, rg_style),
            &rg_style.border_right_style,
            color_value_to_u32(&rg_style.border_right_color, &rg_style.color),
        ),
        2 => (
            length_to_px(&rg_style.border_bottom_width, rg_style),
            &rg_style.border_bottom_style,
            color_value_to_u32(&rg_style.border_bottom_color, &rg_style.color),
        ),
        3 => (
            length_to_px(&rg_style.border_left_width, rg_style),
            &rg_style.border_left_style,
            color_value_to_u32(&rg_style.border_left_color, &rg_style.color),
        ),
        _ => return None,
    };
    // none/hidden 样式的边框不参与冲突解决（已由 border-width zeroing 处理）
    if matches!(style, BorderStyleValue::None) || width <= 0.0 {
        return None;
    }
    Some((width, style, color))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zero_css_parser::values::{ColorValue, LengthValue};

    // R3803：collapse 胜出边颜色转换保留 transparent 与 currentColor 语义。
    // 旧实现 `_ => 0x000000FF` 把 Transparent 打成不透明黑（CSS2 §17.6.2
    // table-backgrounds bc/bs 族 driving：transparent 边框应不可见）。
    #[test]
    fn collapsed_border_color_keeps_transparent_alpha() {
        let c = color_value_to_u32(&ColorValue::Transparent, &ColorValue::Named("black".into()));
        assert_eq!(c, 0x00000000, "transparent must stay alpha=0, got {:#010X}", c);
    }

    #[test]
    fn collapsed_border_color_resolves_current_color_from_element() {
        let current = ColorValue::Named("green".into());
        let c = color_value_to_u32(&ColorValue::CurrentColor, &current);
        assert_eq!(
            c, 0x008000FF,
            "currentColor must resolve to element color, got {:#010X}",
            c
        );
        // 元素 color 本身未解析（仍为 currentColor）时回落黑色（旧行为）
        let c = color_value_to_u32(&ColorValue::CurrentColor, &ColorValue::CurrentColor);
        assert_eq!(
            c, 0x000000FF,
            "unresolved currentColor falls back to black, got {:#010X}",
            c
        );
    }

    #[test]
    fn collapsed_border_length_uses_source_font_size_for_em() {
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Px(20.0);

        assert_eq!(length_to_px(&LengthValue::Em(2.0), &style), 40.0);
    }

    #[test]
    fn collapsed_border_length_resolves_non_px_real_units() {
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Px(20.0);

        // 4ch@20px＝80：ch 兜底 1em（1d69df3f5），旧 0.5em 锁值 40 未随同步。
        assert_eq!(length_to_px(&LengthValue::Ch(4.0), &style), 80.0);
        assert_eq!(length_to_px(&LengthValue::Percentage(50.0), &style), 0.0);
    }
}
