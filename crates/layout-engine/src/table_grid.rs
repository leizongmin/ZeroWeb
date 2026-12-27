//! CSS Table 网格构建（row × column grid）。
//!
//! 从 `table.rs` 抽出（R964，2000 行规则）。本模块仅含 grid 构建逻辑：
//! `build_grid`（从 table 容器子元素构建 `TableGrid`）+ 其叶 helper
//! `count_col_elements` / `detect_collapsed_columns`。其余 table 布局阶段
//! （列宽计算、单元格定位、尺寸约束、列背景收集）仍在 `table.rs`。

use std::collections::HashMap;

use zero_css_parser::values::{DisplayValue, FloatValue, PositionValue, VisibilityValue};
use zero_dom::{Document, NodeId};
use zero_style_system::ComputedStyle;

use crate::table_types::*;
use crate::types::LayoutBox;

/// R5370 kill-switch（css-position-3 §9.1 absolute/fixed + CSS2 §17.2.1）：OOF 子
/// （absolute/fixed）不参与 table 匿名盒生成——build_grid 的 R3815 匿名 cell 包裹
/// 与 table_shrink 的空 grid block 内容收缩均按流内语义消费块级子，abspos 子被
/// 包成 cell 后 cell 布局覆写其 definite 宽高为表/格几何（transform-abspos-006/
/// 007：200×100 + left/top 被 100×200@表原点覆写，6.28%）。同 R3817 float 先例
/// 按样式判（权威源）。`ZW_TABLE_OOF_CHILD_EXCLUDE=0` 回退旧「OOF 也包裹/收缩」
/// 行为，default-on。
pub(crate) static TABLE_OOF_CHILD_EXCLUDE: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_OOF_CHILD_EXCLUDE").as_deref() != Ok("0"));

/// 从 table 容器的子元素中构建 grid 结构。
///
/// 处理以下结构：
/// - `table > tr > td` — 直接子元素是 table-row
/// - `table > tbody > tr > td` — 直接子元素是 table-row-group
/// - `table > td` — 直接子元素是 table-cell（匿名行生成）
///
/// R3815：文档结构元素（html/body）判定——display:table 的结构子元素不参与匿名 cell 包裹。
fn is_document_structure_child(child: &LayoutBox, doc: &zero_dom::Document) -> bool {
    child.node_id.is_some_and(|id| {
        doc.get(id).is_some_and(|n| {
            matches!(&n.kind, zero_dom::NodeKind::Element(e)
                if matches!(e.local_name().to_ascii_lowercase().as_str(), "html" | "body"))
        })
    })
}

/// R3815：table 内部盒 display 判定（匿名 cell 包裹臂的排除集）。
fn is_table_internal_display(d: &DisplayValue) -> bool {
    matches!(
        d,
        DisplayValue::TableRow
            | DisplayValue::TableRowGroup
            | DisplayValue::TableHeaderGroup
            | DisplayValue::TableFooterGroup
            | DisplayValue::TableCell
            | DisplayValue::TableColumn
            | DisplayValue::TableColumnGroup
    )
}

/// R4480：rowspan 网格占位——本行落位后的簿记。覆盖中的列剩余行数 −1（清 0 移除），
/// 本行新 rowspan>1 cell 以 (col_start, rowspan−1) 入账（CSS Tables §17.5.1 网格模型：
/// spanning cell 在其覆盖的后继行继续占位）。vertical-gated（horizontal 维持现状零回归）。
fn update_rowspan_occupancy(occupied: &mut Vec<(usize, usize)>, row: &TableRow, vertical: bool) {
    if !vertical {
        return;
    }
    for e in occupied.iter_mut() {
        e.1 = e.1.saturating_sub(1);
    }
    occupied.retain(|(_, r)| *r > 0);
    for c in &row.cells {
        if c.rowspan > 1 {
            occupied.push((c.col_start, c.rowspan - 1));
        }
    }
}

/// R4480：当前行须跳过的被占列集（剩余覆盖行数 > 0 的列）。
fn blocked_cols_of(occupied: &[(usize, usize)], vertical: bool) -> Vec<usize> {
    if !vertical {
        return Vec::new();
    }
    occupied.iter().filter(|(_, r)| *r > 0).map(|(c, _)| *c).collect()
}

/// R5288：空行指定高度记账值（CSS2 §17.5.3 行高来源——行元素 computed height，
/// definite 才算，percent/auto 视 None；visibility:collapse 的空行高度 0 不并入）。
/// kill-switch `ZW_TABLE_EMPTY_ROW_MERGE=0` 回退跳过空行原行为（记账恒空）。
fn empty_row_specified_height(row_box: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> Option<f32> {
    if !crate::table::empty_row_merge_enabled() {
        return None;
    }
    use zero_css_parser::values::VisibilityValue;
    let id = row_box.node_id?;
    let rs = styles.get(&id)?;
    if matches!(rs.visibility, VisibilityValue::Collapse) {
        return None;
    }
    crate::table::resolve_table_used_length(&rs.height, rs)
}

/// R5583：空 table-row（无 cell 子）是否 `visibility:collapse`。§4.1/§4.3——
/// 塌缩空行仍须入 grid：跨行 cell 的有效 span 裁剪依赖塌缩行在册（content
/// 行高 pass 据此跳过其内容抬行）。样式通道与
/// [`crate::table_visibility::detect_collapsed_rows`] 同款。
fn empty_row_collapsed(row_el: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    row_el
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.visibility, VisibilityValue::Collapse))
}

pub(crate) fn build_grid(
    table_box: &LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> TableGrid {
    // CSS Tables §17.5.2.1：separated 边框模型下空 `<tr>` 仍是真实行盒（指定高
    // 占行位、参与 row_y 推进与表高；Chrome 实证 HN spacer 行 height:5/10）；
    // collapse 模型维持 R5288（空行高并入格线胜者带，不入 grid）。
    let table_separated = table_box
        .node_id
        .and_then(|id| styles.get(&id))
        .is_none_or(|s| matches!(s.border_collapse, zero_style_system::BorderCollapseValue::Separate));

    let mut rows = Vec::new();
    let mut max_cols = 0usize;
    // R4480：rowspan 网格占位簿记（vertical 域）——(col, 剩余覆盖行数)。
    let rowspan_vertical = table_box.writing_mode.is_vertical_block_flow();
    let mut rowspan_occupied: Vec<(usize, usize)> = Vec::new();
    // R5288：跳过的空行（无 cell）指定高度记账——(格线, 高)。格线 = 记账时的
    // rows.len()（下一内容行的顶缘）；首/末周界线在构造前清零。
    let mut empty_extras: Vec<(usize, f32)> = Vec::new();

    // 检测孤立行组模式：table_box 本身是行组（无外层 table 容器）
    // 此时 table_box.children 中的嵌套行组和直接子单元格需要特殊处理
    let is_orphan = table_box.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
        matches!(
            s.display,
            DisplayValue::TableRowGroup | DisplayValue::TableHeaderGroup | DisplayValue::TableFooterGroup
        )
    });

    // 收集行组，按 CSS 规范顺序排列（thead → tbody → tfoot）
    // 先收集所有子元素及其类型，按行组排序优先级重排
    let mut children_with_priority: Vec<(usize, &LayoutBox, Option<DisplayValue>)> = Vec::new();
    for (child_idx, child) in table_box.children.iter().enumerate() {
        let child_display = get_display(child, styles);
        children_with_priority.push((child_idx, child, child_display));
    }

    // R4001（CSS22 §17.2.1 + csswg 决议）：仅**首个** thead / **首个** tfoot 参与
    // 重排（thead → 表头位，tfoot → 表尾位）；后续 thead/tfoot 按 spec「当作普通
    // 行组」保持 DOM 顺序（driving: row-group-order——thead1/thead2/thead3 混插
    // tbody，chromium 渲染 thead1 最前、thead2/thead3 留 DOM 位；tfoot1 最后、
    // tfoot2/tfoot3 留 DOM 位）。旧实现（R3829 后）thead/tfoot 全部置 0/无重排：
    // tfoot 不挪表尾。稳定排序保留同优先级内 DOM 顺序。
    // 优先级先按 DOM 序一次性标记（sort 闭包不得有副作用——sort_by_key 对同一
    // 元素的 key 调用次数不定）。
    let mut first_thead_seen = false;
    let mut first_tfoot_seen = false;
    let mut children_with_prio: Vec<(usize, &LayoutBox, Option<DisplayValue>, u8)> =
        Vec::with_capacity(children_with_priority.len());
    for (idx, child, display) in children_with_priority {
        let prio = match display.as_ref() {
            Some(DisplayValue::TableHeaderGroup) => {
                if first_thead_seen {
                    1
                } else {
                    first_thead_seen = true;
                    0
                }
            }
            Some(DisplayValue::TableFooterGroup) => {
                if first_tfoot_seen {
                    1
                } else {
                    first_tfoot_seen = true;
                    2
                }
            }
            _ => 1,
        };
        children_with_prio.push((idx, child, display, prio));
    }
    children_with_prio.sort_by_key(|&(_, _, _, prio)| prio);
    let children_with_priority: Vec<(usize, &LayoutBox, Option<DisplayValue>)> =
        children_with_prio.into_iter().map(|(i, c, d, _)| (i, c, d)).collect();

    // R3817：匿名 cell 包裹臂仅限「真表容器」上下文。build_grid 也会对孤立
    // table-internal 盒（table-cell/table-row/table-row-group 的 retrofit 路径）
    // 调用——此时其块级子元素是普通流内内容（§17.2.1 匿名 cell 只为 display:table
    // 的子元素生成），包裹会把 cell 内容错误压入单列表致 12 案回归
    //（table-cell-overflow/outline/dynamic-cell-height/abspos 等）。
    // 孤立 table-internal 盒经 mark_anonymous_table_roots 也带 is_anon_table_root
    //（但持有 node_id）；合成匿名 table 包装盒（merge_orphan_table_run）无 node_id——
    // 以 node_id.is_none() 区分二者。
    let container_is_true_table = table_box
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.display, DisplayValue::Table | DisplayValue::InlineTable))
        || (table_box.is_anon_table_root && table_box.node_id.is_none());

    let mut orphan_anonymous_cells: Vec<TableCell> = Vec::new();
    let mut orphan_first_child_idx = 0usize;
    let mut orphan_col_cursor = 0usize;

    // 直接 table-cell 子元素（无 table-row 包裹）累加器。
    // CSS §17.2.1：连续的直接 table-cell 子元素应合并到同一个匿名 table-row
    // （水平排列为多列），而非每个 cell 各占一行。cell.child_index 指向
    // table_box.children 中的索引，配合 is_anonymous=true 的匿名行使
    // get_row_box 返回 table_box、get_cell_box 返回 table_box.children[idx]。
    let mut direct_cells: Vec<TableCell> = Vec::new();
    let mut direct_first_child_idx = 0usize;
    let mut direct_col_cursor = 0usize;

    for (child_idx, child, child_display) in &children_with_priority {
        if is_orphan {
            match child_display {
                // R5209（CSS2 §17.2.1：行组非 row 子 → 匿名 cell）：孤立行组内
                // wrap_stray_runs_in_row_group 合成的空匿名 cell 借宿主行组 node_id
                //（样式查表得 TableRowGroup），按 is_anon_table_cell 旗标识别收进
                // 网格——161~166 中段 [匿名cell][cell]…[row] 形态。
                Some(d) if is_table_cell(d) || child.is_anon_table_cell => {
                    let colspan = get_colspan(child, doc);
                    let rowspan = get_rowspan(child, doc);
                    let col_start = orphan_col_cursor;
                    let col_end = col_start + colspan;
                    max_cols = max_cols.max(col_end);
                    orphan_anonymous_cells.push(TableCell {
                        child_index: *child_idx,
                        colspan,
                        rowspan,
                        col_start,
                        col_end,
                        parent_rg_idx: None,
                        row_self_cell: false,
                        anon_max_width: 0.0,
                    });
                    orphan_col_cursor = col_end;
                    if orphan_anonymous_cells.len() == 1 {
                        orphan_first_child_idx = *child_idx;
                    }
                    continue;
                }
                Some(d) if is_row_group(d) => {
                    // 嵌套行组：CSS 表格匿名盒修复
                    // 嵌套行组的单元格应合并到外层行组的同一匿名行
                    for (rg_child_idx, rg_child) in child.children.iter().enumerate() {
                        let rg_display = get_display(rg_child, styles);
                        if rg_display.as_ref().is_some_and(is_table_cell) {
                            let colspan = get_colspan(rg_child, doc);
                            let rowspan = get_rowspan(rg_child, doc);
                            let col_start = orphan_col_cursor;
                            let col_end = col_start + colspan;
                            max_cols = max_cols.max(col_end);
                            orphan_anonymous_cells.push(TableCell {
                                child_index: rg_child_idx,
                                colspan,
                                rowspan,
                                col_start,
                                col_end,
                                parent_rg_idx: Some(*child_idx),
                                row_self_cell: false,
                                anon_max_width: 0.0,
                            });
                            orphan_col_cursor = col_end;
                            if orphan_anonymous_cells.len() == 1 {
                                orphan_first_child_idx = *child_idx;
                            }
                        } else if rg_display.as_ref().is_some_and(is_table_row) {
                            // 嵌套行组中的行：提取其单元格
                            for (cell_idx, cell_child) in rg_child.children.iter().enumerate() {
                                // R5168/R5169：合成匿名 cell（node_id 借宿主行、非独立
                                // cell）不在此提取——build_row DOM 序遍历已为其预留匿名
                                // 列，此处再计即幻影列。
                                if cell_child.is_anon_table_cell {
                                    continue;
                                }
                                let cell_colspan = get_colspan(cell_child, doc);
                                let cell_rowspan = get_rowspan(cell_child, doc);
                                let col_start = orphan_col_cursor;
                                let col_end = col_start + cell_colspan;
                                max_cols = max_cols.max(col_end);
                                orphan_anonymous_cells.push(TableCell {
                                    child_index: cell_idx,
                                    colspan: cell_colspan,
                                    rowspan: cell_rowspan,
                                    col_start,
                                    col_end,
                                    parent_rg_idx: Some(*child_idx),
                                    row_self_cell: false,
                                    anon_max_width: 0.0,
                                });
                                orphan_col_cursor = col_end;
                                if orphan_anonymous_cells.len() == 1 {
                                    orphan_first_child_idx = *child_idx;
                                }
                            }
                        }
                    }
                    continue;
                }
                Some(d) if is_table_row(d) => {
                    if !orphan_anonymous_cells.is_empty() {
                        rows.push(TableRow {
                            child_index: orphan_first_child_idx,
                            row_group_index: None,
                            cells: std::mem::take(&mut orphan_anonymous_cells),
                            is_anonymous: true,
                        });
                        orphan_col_cursor = 0;
                    }
                }
                _ => {
                    if !orphan_anonymous_cells.is_empty() {
                        rows.push(TableRow {
                            child_index: orphan_first_child_idx,
                            row_group_index: None,
                            cells: std::mem::take(&mut orphan_anonymous_cells),
                            is_anonymous: true,
                        });
                        orphan_col_cursor = 0;
                    }
                    continue;
                }
            }
        }

        // 遇到非 table-cell 子元素时，flush 已累积的连续直接 table-cell
        //（CSS §17.2.1：连续 cell 合并为一个匿名行）
        if !direct_cells.is_empty() && !child_display.as_ref().is_some_and(is_table_cell) {
            rows.push(TableRow {
                child_index: direct_first_child_idx,
                row_group_index: None,
                cells: std::mem::take(&mut direct_cells),
                is_anonymous: true,
            });
            direct_col_cursor = 0;
        }

        match child_display {
            Some(d) if is_table_row(d) => {
                // 直接子元素是 table-row
                let blocked = blocked_cols_of(&rowspan_occupied, rowspan_vertical);
                let row = build_row(*child_idx, child, doc, styles, &blocked);
                max_cols = max_cols.max(row.cells.last().map(|c| c.col_end).unwrap_or(0));
                update_rowspan_occupancy(&mut rowspan_occupied, &row, rowspan_vertical);
                if !row.cells.is_empty() {
                    rows.push(TableRow {
                        row_group_index: None,
                        is_anonymous: false,
                        ..row
                    });
                } else if table_box.writing_mode.is_vertical_block_flow() && row_has_in_flow_content(child, doc) {
                    // R4470：bare-row 匿名 cell 生成（vertical 域，CSS Tables §3.1）——
                    // 行无 cell 子（纯文本/inline 内容，如 inline-table-alignment-002 的
                    // `<span style="display:table-row">F</span>`）时，旧逻辑整行不入 grid
                    //（row.cells 空 → 跳过）→ layout_table 空表早退 → 行位滞留 taffy 交换
                    // 帧 junk（首行不贴 block-start 右缘 + 次行溢出盒右缘 +120px）。合成
                    // row-self 匿名 cell（几何 = 行盒自身，get_cell_box 直通行盒）→ 行参与
                    // position_cells_vertical 块轴 rl 堆叠，表 extent = Σ 行块轴 extent。
                    // 水平域维持 R978 现状（行内文本经 IFC 渲染，零回归面）。
                    max_cols = max_cols.max(1);
                    rows.push(TableRow {
                        child_index: *child_idx,
                        row_group_index: None,
                        cells: vec![TableCell {
                            child_index: 0,
                            colspan: 1,
                            rowspan: 1,
                            col_start: 0,
                            col_end: 1,
                            parent_rg_idx: None,
                            row_self_cell: true,
                            anon_max_width: 0.0,
                        }],
                        is_anonymous: false,
                    });
                } else {
                    // R5583（CSS Tables §4.1/§4.3 塌缩行语义）：visibility:collapse
                    // 的空行仍须入 grid（cells 空、高度 0）——跨行 cell 的有效 span
                    // 裁剪依赖塌缩行在册（content 行高 pass 据此跳过其内容抬行，
                    // align-content-table-cell-002..005）。非塌缩空行维持 R5288 现状。
                    if empty_row_collapsed(child, styles) {
                        rows.push(TableRow {
                            child_index: *child_idx,
                            row_group_index: None,
                            cells: Vec::new(),
                            is_anonymous: false,
                        });
                    // R5288：空行（无 cell）不入 grid——指定高度记账到当前格线
                    //（= 下一内容行的顶缘），折叠路径并入格线胜者带（消费端同门
                    // winner-center；周界线在构造前清零）。
                    } else if let Some(h) = empty_row_specified_height(child, styles) {
                        if table_separated {
                            rows.push(TableRow {
                                row_group_index: None,
                                is_anonymous: false,
                                ..row
                            });
                        } else {
                            empty_extras.push((rows.len(), h));
                        }
                    }
                }
            }
            Some(d) if is_row_group(d) => {
                // 直接子元素是 table-row-group (tbody/thead/tfoot)
                // 从 row-group 中提取行，同时处理嵌套 row-group 和直接 cell。
                // CSS 表格匿名盒修复：row-group 中没有包裹行的 cell
                // 应收集到同一个匿名行中（而非每个 cell 一个匿名行）。
                let mut anonymous_cells: Vec<TableCell> = Vec::new();
                let mut anonymous_row_group_idx: Option<usize> = None;
                let mut anonymous_first_child_idx: usize = 0;
                let mut col_cursor = 0usize;

                for (rg_child_idx, rg_child) in child.children.iter().enumerate() {
                    let rg_display = get_display(rg_child, styles);
                    if rg_display.as_ref().is_some_and(is_table_row) {
                        // 先 flush 之前收集的匿名 cell
                        if !anonymous_cells.is_empty() {
                            max_cols = max_cols.max(col_cursor);
                            let rg_idx = if is_orphan {
                                None
                            } else {
                                anonymous_row_group_idx.or(Some(*child_idx))
                            };
                            rows.push(TableRow {
                                child_index: anonymous_first_child_idx,
                                row_group_index: rg_idx,
                                cells: std::mem::take(&mut anonymous_cells),
                                is_anonymous: true,
                            });
                            col_cursor = 0;
                        }
                        let blocked = blocked_cols_of(&rowspan_occupied, rowspan_vertical);
                        let row = build_row(rg_child_idx, rg_child, doc, styles, &blocked);
                        max_cols = max_cols.max(row.cells.last().map(|c| c.col_end).unwrap_or(0));
                        update_rowspan_occupancy(&mut rowspan_occupied, &row, rowspan_vertical);
                        if !row.cells.is_empty() {
                            rows.push(TableRow {
                                row_group_index: Some(*child_idx),
                                is_anonymous: false,
                                ..row
                            });
                        } else {
                            // R5583：塌缩空行入 grid（同直连行；cells 空高度 0，
                            // 供跨行 cell 有效 span 裁剪）。
                            if empty_row_collapsed(rg_child, styles) {
                                rows.push(TableRow {
                                    row_group_index: Some(*child_idx),
                                    is_anonymous: false,
                                    ..row
                                });
                            // R5288：行组内空行同款记账（格线口径与直连行一致）。
                            } else if let Some(h) = empty_row_specified_height(rg_child, styles) {
                                if table_separated {
                                    rows.push(TableRow {
                                        row_group_index: Some(*child_idx),
                                        is_anonymous: false,
                                        ..row
                                    });
                                } else {
                                    empty_extras.push((rows.len(), h));
                                }
                            }
                        }
                    } else if rg_display.as_ref().is_some_and(is_row_group) {
                        // 嵌套 row-group：递归提取其行/单元格
                        // CSS 表格匿名盒修复：内部 row-group 的内容视为外部 row-group 的直接内容
                        // 先 flush 之前收集的匿名 cell
                        if !anonymous_cells.is_empty() {
                            max_cols = max_cols.max(col_cursor);
                            let rg_idx = if is_orphan {
                                None
                            } else {
                                anonymous_row_group_idx.or(Some(*child_idx))
                            };
                            rows.push(TableRow {
                                child_index: anonymous_first_child_idx,
                                row_group_index: rg_idx,
                                cells: std::mem::take(&mut anonymous_cells),
                                is_anonymous: true,
                            });
                            col_cursor = 0;
                        }
                        for (nested_idx, nested_child) in rg_child.children.iter().enumerate() {
                            let nested_display = get_display(nested_child, styles);
                            if nested_display.as_ref().is_some_and(is_table_row) {
                                let blocked = blocked_cols_of(&rowspan_occupied, rowspan_vertical);
                                let row = build_row(nested_idx, nested_child, doc, styles, &blocked);
                                max_cols = max_cols.max(row.cells.last().map(|c| c.col_end).unwrap_or(0));
                                update_rowspan_occupancy(&mut rowspan_occupied, &row, rowspan_vertical);
                                if !row.cells.is_empty() {
                                    rows.push(TableRow {
                                        row_group_index: Some(*child_idx),
                                        ..row
                                    });
                                } else {
                                    // R5583：嵌套行组内塌缩空行同款入 grid。
                                    if empty_row_collapsed(nested_child, styles) {
                                        rows.push(TableRow {
                                            row_group_index: Some(*child_idx),
                                            ..row
                                        });
                                    // R5288：嵌套行组内空行同款记账。
                                    } else if let Some(h) = empty_row_specified_height(nested_child, styles) {
                                        if table_separated {
                                            rows.push(TableRow {
                                                row_group_index: Some(*child_idx),
                                                is_anonymous: false,
                                                ..row
                                            });
                                        } else {
                                            empty_extras.push((rows.len(), h));
                                        }
                                    }
                                }
                            } else if nested_display.as_ref().is_some_and(is_table_cell) {
                                // 嵌套 row-group 中的直接 cell：收集到匿名行
                                let cell_colspan = get_colspan(nested_child, doc);
                                let cell_rowspan = get_rowspan(nested_child, doc);
                                let col_start = col_cursor;
                                let col_end = col_start + cell_colspan;
                                max_cols = max_cols.max(col_end);
                                // 孤立模式下嵌套行组的单元格需要通过 parent_rg_idx 定位
                                let parent_rg = if is_orphan { Some(*child_idx) } else { None };
                                anonymous_cells.push(TableCell {
                                    child_index: nested_idx,
                                    colspan: cell_colspan,
                                    rowspan: cell_rowspan,
                                    col_start,
                                    col_end,
                                    parent_rg_idx: parent_rg,
                                    row_self_cell: false,
                                    anon_max_width: 0.0,
                                });
                                col_cursor = col_end;
                                if anonymous_row_group_idx.is_none() {
                                    anonymous_row_group_idx = Some(*child_idx);
                                    anonymous_first_child_idx = rg_child_idx;
                                }
                            }
                        }
                    } else if rg_display.as_ref().is_some_and(is_table_cell) {
                        // row-group 中的直接 cell（无包裹行）：
                        // 收集到匿名行（所有相邻 cell 合并到同一行）
                        let cell_colspan = get_colspan(rg_child, doc);
                        let cell_rowspan = get_rowspan(rg_child, doc);
                        let col_start = col_cursor;
                        let col_end = col_start + cell_colspan;
                        max_cols = max_cols.max(col_end);
                        anonymous_cells.push(TableCell {
                            child_index: rg_child_idx,
                            colspan: cell_colspan,
                            rowspan: cell_rowspan,
                            col_start,
                            col_end,
                            parent_rg_idx: None,
                            row_self_cell: false,
                            anon_max_width: 0.0,
                        });
                        col_cursor = col_end;
                        if anonymous_row_group_idx.is_none() {
                            anonymous_row_group_idx = Some(*child_idx);
                            anonymous_first_child_idx = rg_child_idx;
                        }
                    }
                }
                // flush 最后的匿名 cell
                if !anonymous_cells.is_empty() {
                    max_cols = max_cols.max(col_cursor);
                    // 孤立模式下：匿名行直接使用 table_box 作为行盒
                    // 混合嵌套行组单元格（parent_rg_idx=Some）和直接子单元格（parent_rg_idx=None）
                    let rg_idx = if is_orphan {
                        None
                    } else {
                        Some(anonymous_row_group_idx.unwrap_or(*child_idx))
                    };
                    rows.push(TableRow {
                        child_index: anonymous_first_child_idx,
                        row_group_index: rg_idx,
                        cells: anonymous_cells,
                        is_anonymous: true,
                    });
                }
            }
            Some(d) if is_table_cell(d) => {
                // 直接子元素是 table-cell — 累加到当前匿名行（连续 cell 合并为一行）
                let colspan = get_colspan(child, doc);
                let rowspan = get_rowspan(child, doc);
                let col_start = direct_col_cursor;
                let col_end = col_start + colspan;
                if direct_cells.is_empty() {
                    direct_first_child_idx = *child_idx;
                }
                direct_cells.push(TableCell {
                    child_index: *child_idx,
                    colspan,
                    rowspan,
                    col_start,
                    col_end,
                    parent_rg_idx: None,
                    row_self_cell: false,
                    anon_max_width: 0.0,
                });
                direct_col_cursor = col_end;
                max_cols = max_cols.max(col_end);
            }
            // R3815：table 直接子元素中的非表格内部块级盒 → 匿名 cell（CSS2 §17.2.1
            // 匿名盒规则：display:table 的块级子元素包入匿名 cell + 匿名行）。
            // calc-margins-table-caption：table 内普通 div（margin calc(10%+100px)）→
            // 匿名 cell 固有宽含 margin px 残差 → 列宽 100（旧跳过致表宽 0）。
            // 限定：html/body 结构子元素不包裹（root-degenerate 场景破坏
            // shrink_table_to_block_content / margin:auto 居中既有路径）；caption/
            // column/colgroup/inline/none/contents 排除。
            Some(d)
                if container_is_true_table
                    && !is_table_internal_display(d)
                    && !matches!(
                        d,
                        DisplayValue::Inline
                            | DisplayValue::None
                            | DisplayValue::Contents
                            | DisplayValue::TableCaption
                    )
                    && !is_document_structure_child(child, doc)
                    // R3817：仅包裹非浮动块子（float 按样式判——权威源；box.float
                    // 会被 adjust_float_positions 清零，R3816 的「互斥」结论即源于
                    // 读到清零后的 box.float：r1382 的浮动 #test 被误判非浮动而在
                    // #table 层被包成 cell，宽 800 非 96）。浮动块子（块化
                    // table-row-group+float）由 R1382 孤立 run 合并机制处理——其
                    // table-internal 后代走 §17.2.1.1 匿名 table 包装 + shrink-to-fit
                    //（float-applies-to-001 期望 96×96）；非浮动块子（calc-margins-
                    // table-caption）才走匿名 cell 包裹 + 列宽 accounting（R3814 的
                    // calc px 残差由此计入固有宽）。
                    && child
                        .node_id
                        .and_then(|id| styles.get(&id))
                        .is_some_and(|s| {
                            matches!(s.float, FloatValue::None)
                                // R5370（css-position-3 §9.1）：OOF 子不生成匿名 cell
                                //（cell 布局按流内语义覆写 definite 宽高，见
                                // TABLE_OOF_CHILD_EXCLUDE 文档）；sticky 仍在流内，
                                // 维持包裹。
                                && (!*TABLE_OOF_CHILD_EXCLUDE
                                    || !matches!(s.position, PositionValue::Absolute | PositionValue::Fixed))
                        }) =>
            {
                if !direct_cells.is_empty() {
                    max_cols = max_cols.max(direct_col_cursor);
                    rows.push(TableRow {
                        child_index: direct_first_child_idx,
                        row_group_index: None,
                        cells: std::mem::take(&mut direct_cells),
                        is_anonymous: true,
                    });
                    direct_col_cursor = 0;
                }
                let col_start = direct_col_cursor;
                let col_end = col_start + 1;
                rows.push(TableRow {
                    child_index: *child_idx,
                    row_group_index: None,
                    cells: vec![TableCell {
                        child_index: *child_idx,
                        colspan: 1,
                        rowspan: 1,
                        col_start,
                        col_end,
                        parent_rg_idx: None,
                        row_self_cell: false,
                        anon_max_width: 0.0,
                    }],
                    is_anonymous: true,
                });
                direct_col_cursor = col_end;
                max_cols = max_cols.max(col_end);
            }
            _ => {
                // 其他类型（caption、column、inline 子等）— 跳过
            }
        }
    }

    if is_orphan && !orphan_anonymous_cells.is_empty() {
        rows.push(TableRow {
            child_index: orphan_first_child_idx,
            row_group_index: None,
            cells: orphan_anonymous_cells,
            is_anonymous: true,
        });
    }

    // flush 连续的直接 table-cell 子元素为一个匿名行（CSS §17.2.1）
    if !direct_cells.is_empty() {
        rows.push(TableRow {
            child_index: direct_first_child_idx,
            row_group_index: None,
            cells: std::mem::take(&mut direct_cells),
            is_anonymous: true,
        });
    }

    // CSS Tables §4（dimensioning the row/column grid）：`<col>`/`<colgroup>`
    // 元素定义网格列。列数 = max(单元格导出列数, col 元素导出列数)。
    // 对 separated 和 collapsed border model 均生效——collapsed 模式下列宽
    // 语义（border 中心间距）由 compute_column_widths 的 cell-width-as-content
    // 处理，此处只负责网格列数。
    max_cols = max_cols.max(count_col_elements(table_box, styles, doc));

    // 检测 visibility:collapse 的列
    // CSS Tables §4.1：col/colgroup 上 visibility:collapse 的列宽度为 0
    let collapsed_cols = detect_collapsed_columns(table_box, max_cols, styles, doc);

    // 检测 visibility:collapse 的行（CSS Tables §4.1，与列折叠对称）
    let collapsed_rows = crate::table_visibility::detect_collapsed_rows(table_box, &rows, styles);

    // R5288：空行高度按格线收敛。首/末周界线（0/rows.len()）不并入——表前/表后
    // 空行占位 FIXME 挂账（现行为：高度丢弃，与 R5288 前一致）。
    let mut empty_row_extra = vec![0.0f32; rows.len() + 1];
    for (line, h) in empty_extras {
        if line > 0 && line < rows.len() {
            empty_row_extra[line] += h;
        }
    }

    TableGrid {
        rows,
        col_count: max_cols,
        collapsed_cols,
        collapsed_rows,
        empty_row_extra,
    }
}

/// 统计 `<col>`/`<colgroup>` 子元素定义的网格列数。
///
/// CSS Tables §4：colgroup 的 span 属性（默认 1）决定其覆盖的列数；
/// 若 colgroup 内含 `<col>` 子元素，则按内部 col 的 span 之和计算
/// （与 `detect_collapsed_columns` 的 col_cursor 推进逻辑保持一致）。
pub(crate) fn count_col_elements(
    table_box: &LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
) -> usize {
    let mut total = 0usize;
    for child in &table_box.children {
        let child_display = get_display(child, styles);
        match child_display {
            Some(DisplayValue::TableColumnGroup) => {
                let inner: usize = child
                    .children
                    .iter()
                    .filter(|c| get_display(c, styles) == Some(DisplayValue::TableColumn))
                    .map(|c| get_span(c, doc))
                    .sum();
                if inner > 0 {
                    total += inner;
                } else {
                    total += get_span(child, doc);
                }
            }
            Some(DisplayValue::TableColumn) => {
                total += get_span(child, doc);
            }
            _ => {}
        }
    }
    total
}

/// 检测 table 中被 visibility:collapse 折叠的列。
///
/// 遍历 table 的 `<col>` 和 `<colgroup>` 子元素，
/// 检查其 computed style 的 visibility 属性是否为 Collapse。
/// colgroup 的 span 属性决定其覆盖的列数。
pub(crate) fn detect_collapsed_columns(
    table_box: &LayoutBox,
    col_count: usize,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
) -> Vec<bool> {
    use zero_css_parser::values::VisibilityValue;

    let mut collapsed = vec![false; col_count];
    let mut col_cursor = 0usize;

    for child in &table_box.children {
        let child_display = get_display(child, styles);
        match child_display {
            Some(DisplayValue::TableColumnGroup) => {
                // colgroup：检查其 visibility，以及内部 col 的 visibility
                let rg_span = get_span(child, doc);
                let rg_vis = child
                    .node_id
                    .and_then(|id| styles.get(&id))
                    .map(|s| s.visibility.clone());

                if rg_vis == Some(VisibilityValue::Collapse) {
                    // 整个 colgroup 折叠
                    for i in 0..rg_span {
                        let col_idx = col_cursor + i;
                        if col_idx < col_count {
                            collapsed[col_idx] = true;
                        }
                    }
                } else {
                    // colgroup 未折叠，检查内部 col
                    for col_child in &child.children {
                        let col_display = get_display(col_child, styles);
                        if col_display == Some(DisplayValue::TableColumn) {
                            let col_span = get_span(col_child, doc);
                            let col_vis = col_child
                                .node_id
                                .and_then(|id| styles.get(&id))
                                .map(|s| s.visibility.clone());
                            if col_vis == Some(VisibilityValue::Collapse) {
                                for i in 0..col_span {
                                    let col_idx = col_cursor + i;
                                    if col_idx < col_count {
                                        collapsed[col_idx] = true;
                                    }
                                }
                            }
                            col_cursor += col_span;
                        }
                    }
                    continue; // colgroup 内部已推进 col_cursor
                }
                col_cursor += rg_span;
            }
            Some(DisplayValue::TableColumn) => {
                let col_span = get_span(child, doc);
                let col_vis = child
                    .node_id
                    .and_then(|id| styles.get(&id))
                    .map(|s| s.visibility.clone());
                if col_vis == Some(VisibilityValue::Collapse) {
                    for i in 0..col_span {
                        let col_idx = col_cursor + i;
                        if col_idx < col_count {
                            collapsed[col_idx] = true;
                        }
                    }
                }
                col_cursor += col_span;
            }
            _ => {}
        }
    }

    let collapsed_indices: Vec<usize> = collapsed
        .iter()
        .enumerate()
        .filter(|(_, c)| **c)
        .map(|(i, _)| i)
        .collect();
    if !collapsed_indices.is_empty() {
        tracing::debug!(
            "detect_collapsed_columns: col_count={}, collapsed={:?}",
            col_count,
            collapsed_indices
        );
    }
    collapsed
}

/// R1718：收集 `<col>`/`<colgroup>` 的 `width` 属性并映射到列索引（≡ detect_collapsed_columns
/// 遍历模式）。返回每列的 col 指定宽度（px，% 已按 `available_width` 解析）；无 col width 的
/// 列返回 None。col width 行为同显式 cell width（compute_column_widths 据此设列宽 floor +
/// col_explicit，auto 扩展期冻结）。colgroup 含 col 子时按各 col 的 width；否则 colgroup 自身
/// width 平铺到其 span 覆盖的列。
pub(crate) fn collect_col_widths(
    table_box: &LayoutBox,
    col_count: usize,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
    available_width: f32,
) -> Vec<Option<f32>> {
    let mut col_widths = vec![None; col_count];
    let mut col_cursor = 0usize;
    let resolve_style_width = |s: &ComputedStyle| -> Option<f32> {
        use zero_css_parser::values::LengthValue;
        match &s.width {
            LengthValue::Auto | LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_) => None,
            LengthValue::Percentage(p) => Some((*p as f32 / 100.0 * available_width).max(0.0)),
            LengthValue::Px(v) if *v == f64::INFINITY => None,
            other => {
                let font_size_px = zero_style_system::computed::resolve_length(&s.font_size, 16.0, None, None);
                let px = zero_style_system::computed::resolve_length(other, font_size_px, None, None);
                px.is_finite().then_some((px as f32).max(0.0))
            }
        }
    };
    let resolve = |w: &str| -> Option<f32> {
        // https://html.spec.whatwg.org/multipage/rendering.html#tables-2
        let w = w.trim();
        if let Some(pct) = w.strip_suffix('%') {
            let p = pct.trim().parse::<f32>().ok().filter(|n| n.is_finite())?;
            let px = p / 100.0 * available_width;
            px.is_finite().then_some(px.max(0.0))
        } else {
            let n = w.strip_suffix("px").unwrap_or(w).trim();
            n.parse::<f32>().ok().filter(|n| n.is_finite()).map(|v| v.max(0.0))
        }
    };
    let apply = |col_widths: &mut Vec<Option<f32>>,
                 nid: Option<NodeId>,
                 span: usize,
                 cursor: usize,
                 resolve: &dyn Fn(&str) -> Option<f32>| {
        let Some(nid) = nid else {
            return;
        };
        // R2045：HTML width 属性优先（<col width="100">/"50%"），否则读 CSS width 属性
        // （ComputedStyle 已解析为 Px/%）。此前仅读 HTML attr → CSS-width col（如
        // `#test{display:table-column;width:1in}`）被当 auto 列，错误吸收剩余宽（175px 而非 96）。
        let px = doc
            .get_attribute(nid, "width")
            .and_then(|w| resolve(&w))
            .or_else(|| styles.get(&nid).and_then(resolve_style_width));
        let Some(px) = px else {
            return;
        };
        for i in 0..span {
            let idx = cursor + i;
            if idx < col_count {
                col_widths[idx] = Some(px);
            }
        }
    };
    for child in &table_box.children {
        let child_display = get_display(child, styles);
        match child_display {
            Some(DisplayValue::TableColumnGroup) => {
                let has_col_children = child
                    .children
                    .iter()
                    .any(|c| get_display(c, styles) == Some(DisplayValue::TableColumn));
                if has_col_children {
                    for col_child in &child.children {
                        if get_display(col_child, styles) == Some(DisplayValue::TableColumn) {
                            let col_span = get_span(col_child, doc);
                            apply(&mut col_widths, col_child.node_id, col_span, col_cursor, &resolve);
                            col_cursor += col_span;
                        }
                    }
                    continue;
                }
                let rg_span = get_span(child, doc);
                apply(&mut col_widths, child.node_id, rg_span, col_cursor, &resolve);
                col_cursor += rg_span;
            }
            Some(DisplayValue::TableColumn) => {
                let col_span = get_span(child, doc);
                apply(&mut col_widths, child.node_id, col_span, col_cursor, &resolve);
                col_cursor += col_span;
            }
            _ => {}
        }
    }
    col_widths
}

/// R4470：bare-row 内容判定——行盒的 DOM 子树含元素子或非空白文本（有可渲染内容，
/// CSS Tables §3.1 应生成匿名 cell）。纯空白/空行不生成（旧塌缩语义不变）。
fn row_has_in_flow_content(row_box: &LayoutBox, doc: &Document) -> bool {
    let Some(row_id) = row_box.node_id else {
        return !row_box.children.is_empty();
    };
    doc.child_nodes(row_id).iter().any(|&cid| match doc.get(cid) {
        Some(node) => match &node.kind {
            zero_dom::NodeKind::Element(_) => true,
            zero_dom::NodeKind::Text(t) => !t.content.trim().is_empty(),
            _ => false,
        },
        None => false,
    })
}
