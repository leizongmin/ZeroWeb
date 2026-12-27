//! CSS Table 布局 — 数据类型与叶 helper。
//!
//! R832 从 `table.rs` 抽出（2000 行规则）：表数据类型（TableCell / TableRow /
//! TableGrid）+ 自包含叶 helper（display 判定、colspan/rowspan/span 读取、
//! border-spacing/inset 解析、行/单元格盒访问、单元格固有宽度估算、文本长度收集）。
//! 这些函数**不调用** table.rs 的大布局函数（build_grid/compute_column_widths/
//! position_cells 等），依赖单向（table.rs → 本模块），经 table.rs 的
//! `use crate::table_types::*` 调用。纯移动，零行为变化。

use std::collections::HashMap;

use zero_css_parser::values::{DisplayValue, FloatValue};

use zero_dom::NodeId;

use zero_style_system::ComputedStyle;

use crate::types::LayoutBox;

fn font_family_is_ahem(family: &[String]) -> bool {
    family.iter().any(|f| f.trim_matches('"').eq_ignore_ascii_case("Ahem"))
}

fn resolve_table_font_size_px(style: &ComputedStyle) -> f32 {
    let px = zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None);
    if px.is_finite() && px > 0.0 { px as f32 } else { 16.0 }
}

/// 一个表格单元格的信息。
#[derive(Debug, Clone)]
pub(crate) struct TableCell {
    /// 在行 LayoutBox children 中的索引。
    pub(crate) child_index: usize,
    /// colspan 值（默认 1）。
    pub(crate) colspan: usize,
    /// rowspan 值（默认 1）。
    pub(crate) rowspan: usize,
    /// 单元格跨的列范围 [start, end)。
    pub(crate) col_start: usize,
    pub(crate) col_end: usize,
    /// 嵌套行组中的单元格：指向 table_box.children 中的行组索引。
    /// None 表示单元格在 row_box.children[child_index] 中查找（默认）。
    /// Some(rg_idx) 表示单元格在 table_box.children[rg_idx].children[child_index] 中查找。
    /// 用于孤立行组（table_box 本身是行组）中混合嵌套行组和直接子单元格的匿名行。
    pub(crate) parent_rg_idx: Option<usize>,
    /// R4470：bare-row 匿名 cell——行无 cell 子（纯文本/inline 内容，CSS Tables §3.1 应
    /// 生成匿名 cell）时以**行盒自身**充当 cell（几何 = 行盒，get_cell_box 直通行盒）。
    /// 仅 vertical 表 build_grid 生成（水平域维持 R978 现状零回归）。
    pub(crate) row_self_cell: bool,
    /// R5168：匿名 cell 占位 entry（child_index == usize::MAX，无盒）的 run 文本
    /// max-content 宽（fragment_inline_max_width，行样式度量）——列宽 Pass 1 的列宽
    /// 来源；普通 cell 恒 0.0。
    pub(crate) anon_max_width: f32,
}

/// 一个表格行的信息。
#[derive(Debug, Clone)]
pub(crate) struct TableRow {
    /// 在 table LayoutBox children 中的索引。
    /// 当行是直接子 table-row 时，这是 table_box.children 中的索引。
    pub(crate) child_index: usize,
    /// 行所在的行组（tbody/thead/tfoot）在 table LayoutBox children 中的索引。
    /// None 表示行是 table 的直接 table-row 子元素。
    pub(crate) row_group_index: Option<usize>,
    /// 行内的单元格列表。
    pub(crate) cells: Vec<TableCell>,
    /// 是否为匿名行（cells 直接在 row-group 中，无包裹 table-row）。
    pub(crate) is_anonymous: bool,
}

/// 解析后的表格网格结构。
#[derive(Debug)]
pub(crate) struct TableGrid {
    /// 行列表。
    pub(crate) rows: Vec<TableRow>,
    /// 总列数。
    pub(crate) col_count: usize,
    /// 每列是否被 visibility:collapse 折叠。
    /// CSS Tables §4.1：visibility:collapse 的列宽度为 0，不参与布局。
    pub(crate) collapsed_cols: Vec<bool>,
    /// 每行是否被 visibility:collapse 折叠。
    /// CSS Tables §4.1：visibility:collapse 的行高度为 0，不参与布局，亦不贡献
    /// 与相邻行之间的 border-spacing（与 `collapsed_cols` 对称）。
    pub(crate) collapsed_rows: Vec<bool>,
    /// R5288（CSS2 §17.6.2 × 行间空行）：不入 grid 的空 table-row（无 cell，
    /// build_grid 跳过）的指定高度按格线并入折叠胜者带。index = 格线 k（第 k 行
    /// 顶缘，k=1..rows-1 内部线）；首/末周界线（0/rows）恒 0——表前/表后空行
    /// 占位 FIXME 挂账。仅 winner-center 路径消费（collapse_boundary_winners 的
    /// wh 与 resolve_collapsed_borders 内边胜者宽），高度吸收进相邻内容行的折叠带
    ///（mozilla bug 1819266 border-collapse-empty-row：带跨上 cell 内容底到下 cell
    /// 内容顶，不外溢空行槽）。
    pub(crate) empty_row_extra: Vec<f32>,
}
/// 获取 LayoutBox 对应的 display 值。
pub(crate) fn get_display(box_node: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> Option<DisplayValue> {
    box_node
        .node_id
        .and_then(|id| styles.get(&id))
        .map(|s| s.display.clone())
}

/// 判断 display 值是否为某种 table-row 类型。
pub(crate) fn is_table_row(display: &DisplayValue) -> bool {
    matches!(display, DisplayValue::TableRow)
}

/// 判断 display 值是否为 table-cell。
pub(crate) fn is_table_cell(display: &DisplayValue) -> bool {
    matches!(display, DisplayValue::TableCell)
}

/// 判断 display 值是否为行组（tbody/thead/tfoot）。
pub(crate) fn is_row_group(display: &DisplayValue) -> bool {
    matches!(
        display,
        DisplayValue::TableRowGroup | DisplayValue::TableHeaderGroup | DisplayValue::TableFooterGroup
    )
}

/// 判断 display 值是否为 table 内部元素（需要匿名 table 包装）。
pub(crate) fn is_table_internal(display: &DisplayValue) -> bool {
    matches!(
        display,
        DisplayValue::TableRowGroup
            | DisplayValue::TableHeaderGroup
            | DisplayValue::TableFooterGroup
            | DisplayValue::TableRow
            | DisplayValue::TableCell
            | DisplayValue::TableColumn
            | DisplayValue::TableColumnGroup
            | DisplayValue::TableCaption
    )
}

/// R5277（CSS2 §17.4.1）：caption 子树是否 frame-only——无任何非 ASCII 空白文本节点。
/// 供 R5172 空 caption 收缩例外与 apply_table_size_constraints 的 caption 壳下界共用
/// 同一分类（caption 收缩 ⟺ 表下界计入，两处口径必须一致）。nbsp（U+00A0）算内容
///（R4034 口径：`char::is_whitespace` 按 White_Space 含 nbsp，误判会吞 inline 内容）。
pub(crate) fn caption_is_frame_only(doc: &zero_dom::Document, root: NodeId) -> bool {
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        for child in doc.child_nodes(id).iter() {
            match doc.get(*child).map(|n| &n.kind) {
                Some(zero_dom::NodeKind::Text(t)) => {
                    if t.content.chars().any(|c| !c.is_ascii_whitespace()) {
                        return false;
                    }
                }
                // R5570：元素子即内容——空 div 亦有盒语义（definite width 是 caption
                // shrink-to-fit 的内容界）。旧实现只查文本漏判元素子（栈 push 后无
                // false 出口），r5172 双案 caption>div(width:200) 误判 frame-only →
                // 表宽下界落壳值（60/0）碾掉 R5172 收缩（270/200）。
                Some(zero_dom::NodeKind::Element(_)) => return false,
                _ => {}
            }
        }
    }
    true
}

/// 从 DOM 中读取元素的 colspan 属性值。
pub(crate) fn get_colspan(box_node: &LayoutBox, doc: &zero_dom::Document) -> usize {
    if let Some(node_id) = box_node.node_id {
        doc.get_attribute(node_id, "colspan")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(1)
            .max(1)
    } else {
        1
    }
}

/// 从 DOM 属性中读取 rowspan 值（默认 1）。
pub(crate) fn get_rowspan(box_node: &LayoutBox, doc: &zero_dom::Document) -> usize {
    if let Some(node_id) = box_node.node_id {
        doc.get_attribute(node_id, "rowspan")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(1)
            .max(1)
    } else {
        1
    }
}

/// 从 ComputedStyle 中读取 border-spacing 值。
pub(crate) fn get_border_spacing(style: &ComputedStyle) -> (f32, f32) {
    (style.border_spacing.horizontal, style.border_spacing.vertical)
}

/// 从 ComputedStyle 中读取 position: relative 的 inset 偏移量。
///
/// `horizontal` 为 true 时读取 left，否则读取 top。
pub(crate) fn resolve_length_inset(
    box_node: &LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    horizontal: bool,
) -> f32 {
    use zero_css_parser::values::LengthValue;
    let Some(node_id) = box_node.node_id else {
        return 0.0;
    };
    let Some(style) = styles.get(&node_id) else {
        return 0.0;
    };
    let value = if horizontal { &style.left } else { &style.top };
    match value {
        LengthValue::Px(v) => *v as f32,
        _ => 0.0,
    }
}
/// 从 DOM 中读取元素的 span 属性值（用于 col/colgroup）。
pub(crate) fn get_span(box_node: &LayoutBox, doc: &zero_dom::Document) -> usize {
    if let Some(node_id) = box_node.node_id {
        doc.get_attribute(node_id, "span")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(1)
            .max(1)
    } else {
        1
    }
}

/// 从一个 table-row 子元素构建 TableRow。
///
/// `blocked_cols`（R4480）：被上游行 rowspan cell 占用的列集——本行 cell 分配
/// col_start 时越过（CSS Tables §17.5.1 网格模型：spanning cell 在其覆盖的
/// 后继行占位）。horizontal 域传 `&[]`（占位臂 vertical-gated，零回归面）。
///
/// R5168：**DOM 序**遍历（CSS2 §17.2.1 匿名 cell）——行内连续 inline 级子（inline
/// 元素 + 非空白文本节点）为一个匿名 cell 预留 1 列。行盒在 step 8 常只有 boxed
/// cell 子（裸 inline 走 R2160 multi-inline 跳过、无 taffy 盒，step 12 才由
/// backfill 回填代理盒），盒序遍历看不见 inline run → boxed cell 挤到 col0
///（table-anonymous-objects-088：c1 在 col1，ref 也在 col1——旧盒序给 col0，
/// 列数 2 vs ref 3）。占位 entry 无盒时 `child_index = usize::MAX`（get_cell_box
/// 落 None，全部消费方 let-else/if-let 跳过，仅占列数）；若 R5168 合成盒存在
///（`is_anon_table_cell` 且 fragment 相交）接其真盒。
pub(crate) fn build_row(
    child_idx: usize,
    row_box: &LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    blocked_cols: &[usize],
) -> TableRow {
    let Some(row_node_id) = row_box.node_id else {
        return build_row_box_order(child_idx, row_box, doc, blocked_cols);
    };
    // R5168 kill-switch：`ZW_ANON_CELL_WRAP=0` 整组回退（合成 pass + 网格列预留一并
    // 关闭），与存储臂 `ZW_CELL_IFC_STORE` 分立，供 ON/OFF 归因。
    if !crate::table_anon_cell::anon_cell_wrap_enabled() {
        return build_row_box_order(child_idx, row_box, doc, blocked_cols);
    }
    // R5168 水平域门（同 table_anon_cell 合成 pass）：vertical 行保持盒序旧路径
    //（R4470 bare-row 臂 tuned 语义，不混入网格预留）。
    if row_box.writing_mode.is_vertical_block_flow() {
        return build_row_box_order(child_idx, row_box, doc, blocked_cols);
    }
    // DOM/盒树不一致防御：DOM 无子而盒有子（盒树未镜像 DOM 的场景）——退回盒序
    // 旧路径（pre-R5168 行为），不因 DOM 遍历走空而丢行。
    if doc.child_nodes(row_node_id).is_empty() && !row_box.children.is_empty() {
        return build_row_box_order(child_idx, row_box, doc, blocked_cols);
    }

    let mut cells: Vec<TableCell> = Vec::new();
    let mut col_cursor = 0usize;
    // 当前 inline run：成员 DOM id + 是否含非空白内容。
    let mut run_ids: Vec<NodeId> = Vec::new();
    let mut run_has_content = false;
    // 匿名列宽度量基准：行样式（合成 cell 借行 node_id，继承属性同源）。
    let row_style = styles.get(&row_node_id).cloned().unwrap_or_default();

    let flush_run = |cells: &mut Vec<TableCell>, col_cursor: &mut usize, run_ids: &[NodeId], has_content: bool| {
        if run_ids.is_empty() {
            return;
        }
        if has_content {
            while blocked_cols.contains(col_cursor) {
                *col_cursor += 1;
            }
            // run 的合成盒接线：R5168 包裹出的匿名 cell（node_id 借行），按 fragment
            // 成员相交匹配；无合成盒 → usize::MAX 占位（get_cell_box 落 None，消费方
            // 全部 let-else/if-let 跳过，仅占列数）。
            let synth_idx = row_box.children.iter().position(|b| {
                b.is_anon_table_cell
                    && b.fragment_node_ids
                        .as_ref()
                        .is_some_and(|frags| run_ids.iter().any(|id| frags.contains(id)))
            });
            // 占位列宽：run 文本 max-content 宽（estimate 口径，与 paint IFC 同源，
            // r109 shrink 同款自洽度量）。合成盒存在时列宽照走此值（盒 width=0，
            // cell_used_width 不可用）。
            let run_width = crate::intrinsic_sizing::fragment_inline_max_width(&row_style, run_ids, doc);
            let col_start = *col_cursor;
            let col_end = col_start + 1;
            cells.push(TableCell {
                child_index: synth_idx.unwrap_or(usize::MAX),
                colspan: 1,
                rowspan: 1,
                col_start,
                col_end,
                parent_rg_idx: None,
                row_self_cell: false,
                anon_max_width: run_width,
            });
            *col_cursor = col_end;
        }
    };

    for dom_child in doc.child_nodes(row_node_id) {
        let Some(node) = doc.get(dom_child) else {
            continue;
        };
        match &node.kind {
            zero_dom::NodeKind::Text(t) => {
                run_ids.push(dom_child);
                run_has_content |= !t.content.trim().is_empty();
            }
            zero_dom::NodeKind::Element(_) => {
                let style = styles.get(&dom_child);
                let display = style.map(|s| s.display.clone());
                // OOF（§9.7/§9.5）脱离正常流，不占列（build_row_box_order 同语义）。
                let oof = style.is_some_and(|s| {
                    !matches!(s.float, FloatValue::None)
                        || matches!(
                            s.position,
                            zero_style_system::property::types::PositionValue::Absolute
                                | zero_style_system::property::types::PositionValue::Fixed
                        )
                });
                if oof {
                    flush_run(&mut cells, &mut col_cursor, &run_ids, run_has_content);
                    run_ids.clear();
                    run_has_content = false;
                    continue;
                }
                let is_inline = matches!(display, Some(DisplayValue::Inline));
                if is_inline {
                    run_ids.push(dom_child);
                    run_has_content = true; // inline 元素（即使空）也构成匿名 cell 内容
                    continue;
                }
                // 非 inline 元素：run 终结；自身按盒序语义收集（旧路径全量当 cell，
                // 含 table-internal/块化子——保持不变，仅 inline/text 改走预留）。
                flush_run(&mut cells, &mut col_cursor, &run_ids, run_has_content);
                run_ids.clear();
                run_has_content = false;
                let box_idx = row_box.children.iter().position(|b| b.node_id == Some(dom_child));
                let Some(box_idx) = box_idx else {
                    continue; // 无盒（如 display:none / 未盒化）→ 旧路径同款跳过
                };
                let cell_box = &row_box.children[box_idx];
                // 合成匿名 cell 的 node_id 借宿主行——其 DOM 身份与本 DOM 子不对应，
                // 已由上面的 run 接线处理，这里按 node_id 匹配不会命中（防御跳过）。
                if cell_box.is_anon_table_cell {
                    continue;
                }
                let colspan = get_colspan(cell_box, doc);
                let rowspan = get_rowspan(cell_box, doc);
                while blocked_cols.contains(&col_cursor) {
                    col_cursor += 1;
                }
                let col_start = col_cursor;
                let col_end = col_start + colspan;
                cells.push(TableCell {
                    child_index: box_idx,
                    colspan,
                    rowspan,
                    col_start,
                    col_end,
                    parent_rg_idx: None,
                    row_self_cell: false,
                    anon_max_width: 0.0,
                });
                col_cursor = col_end;
            }
            _ => {}
        }
    }
    flush_run(&mut cells, &mut col_cursor, &run_ids, run_has_content);

    TableRow {
        child_index: child_idx,
        row_group_index: None, // 由调用方设置
        cells,
        is_anonymous: false,
    }
}

/// 盒序旧路径（无 DOM 身份的行盒 fallback；R5168 前的唯一实现）。
fn build_row_box_order(
    child_idx: usize,
    row_box: &LayoutBox,
    doc: &zero_dom::Document,
    blocked_cols: &[usize],
) -> TableRow {
    let mut cells = Vec::new();
    let mut col_cursor = 0usize;

    for (cell_idx, cell_child) in row_box.children.iter().enumerate() {
        // CSS 2.1 §9.7 + §9.5：floated / 绝对定位子元素脱离正常流，不参与 table grid。
        // 典型场景 float-applies-to-007：`display:table-cell` + `float:right` 经 §9.7 块化为
        // Block+float，此时它不再是 table cell，而应作为浮动块布局（脱离 table-row 流）。
        // 旧实现把所有 table-row 子元素无条件当 cell 收集，致块化后的浮动 cell 仍被当 cell
        // 撑满行宽（ZW 784px 应 96px 浮右）。此处跳过 out-of-flow 子，让它走浮动布局路径。
        if !matches!(cell_child.float, FloatValue::None) || cell_child.is_absolute || cell_child.is_fixed {
            continue;
        }
        let colspan = get_colspan(cell_child, doc);
        let rowspan = get_rowspan(cell_child, doc);
        while blocked_cols.contains(&col_cursor) {
            col_cursor += 1;
        }
        let col_start = col_cursor;
        let col_end = col_start + colspan;
        cells.push(TableCell {
            child_index: cell_idx,
            colspan,
            rowspan,
            col_start,
            col_end,
            parent_rg_idx: None,
            row_self_cell: false,
            anon_max_width: 0.0,
        });
        col_cursor = col_end;
    }

    TableRow {
        child_index: child_idx,
        row_group_index: None, // 由调用方设置
        cells,
        is_anonymous: false,
    }
}
/// 获取行盒 — 处理直接 table-row、row-group 内的行和匿名行三种情况。
///
/// 当 `row.row_group_index` 为 Some 时，行在 row-group 内。
/// 当 `row.is_anonymous` 为 true 时，行是匿名行，行盒为 row-group 本身。
/// 当为 None 时，行是 table 的直接 children[row.child_index]。
pub(crate) fn get_row_box<'a>(table_box: &'a LayoutBox, row: &TableRow) -> Option<&'a LayoutBox> {
    match row.row_group_index {
        Some(rg_idx) => {
            let row_group = table_box.children.get(rg_idx)?;
            if row.is_anonymous {
                // 匿名行：cells 是 row-group 的直接子元素，row-group 即为行盒
                Some(row_group)
            } else {
                row_group.children.get(row.child_index)
            }
        }
        None => {
            if row.is_anonymous {
                // 孤立匿名行：table_box 本身是行组，行盒就是 table_box
                Some(table_box)
            } else {
                // 直接 table-row：table_box.children[row.child_index]
                table_box.children.get(row.child_index)
            }
        }
    }
}

/// 获取单元格盒。
/// 获取单元格盒（不可变引用）。
///
/// 根据 cell.parent_rg_idx 决定查找路径：
/// - None: 直接在 row_box.children 中查找
/// - Some(rg_idx): 在 row_box.children[rg_idx].children 中查找（嵌套行组场景）
pub(crate) fn get_cell_box<'a>(row_box: &'a LayoutBox, cell: &TableCell) -> Option<&'a LayoutBox> {
    // R4470：bare-row 匿名 cell = 行盒自身。
    if cell.row_self_cell {
        return Some(row_box);
    }
    if let Some(rg_idx) = cell.parent_rg_idx {
        row_box
            .children
            .get(rg_idx)
            .and_then(|rg| rg.children.get(cell.child_index))
    } else {
        row_box.children.get(cell.child_index)
    }
}

/// 估算单元格的固有内容宽度。
///
/// 当 CSS width:0 被应用时，taffy 会将单元格布局为 0 宽度。
/// 但 CSS 表格规范要求 width:0 解析为 min-content 宽度。
/// 计算单元格的最小内容宽度。
///
/// 策略：
/// 1. 检查子元素是否有显式 CSS width → 使用这些宽度之和
/// 2. 如果 cell_box.width 接近 0（taffy 将子元素也约束为 0），
///    从 DOM 文本内容和字体大小估算 min-content 宽度
/// 3. 否则用字体大小估算单字符宽度作为最小宽度
///
/// R3814：style 的水平 margin 中 calc px 残差（% 按 0——intrinsic sizing，CSS Sizing §5）。
/// cell 自身样式 + 匿名 cell 包裹的块级子样式一并计入。
fn calc_style_margin_px(own: Option<&ComputedStyle>, children: &[&ComputedStyle]) -> f32 {
    use zero_css_parser::values::{CalcExpr, LengthValue};
    fn walk(e: &CalcExpr) -> f32 {
        match e {
            CalcExpr::Length(LengthValue::Px(px)) => *px as f32,
            CalcExpr::BinaryOp(l, _, r) => walk(l) + walk(r),
            CalcExpr::Min(list) | CalcExpr::Max(list) => list.iter().map(walk).fold(0.0, f32::max),
            _ => 0.0,
        }
    }
    fn style_px(s: &zero_style_system::ComputedStyle) -> f32 {
        // 仅 calc 表达式贡献 px 残差（普通 Px margin 的核算在既有路径，重复计入会
        // 使带 px margin 的 cell 固有宽虚增——c42-ibx-pad 等回归根因）。
        fn one(v: &zero_css_parser::values::LengthValue) -> f32 {
            match v {
                LengthValue::Calc(expr) => walk(expr).max(0.0),
                _ => 0.0,
            }
        }
        one(&s.margin_left).max(0.0) + one(&s.margin_right).max(0.0)
    }
    own.map(style_px).unwrap_or(0.0) + children.iter().map(|c| style_px(c)).sum::<f32>()
}

/// vertical 表 extent length（height/min-height/max-height）解析：仅 definite
/// length（Px/em/rem 等）生效；Auto/%/min-content/max-content/fit-content → None。
/// 原 table/table_vertical.rs 私有 helper，R4479 提升为共享（列宽槽位深度与
/// position_cells_vertical 的 target 口径必须同源）。
pub(crate) fn resolve_vertical_table_extent_length(
    value: &zero_css_parser::values::LengthValue,
    font_size: &zero_css_parser::values::LengthValue,
    table_width: f32,
    table_height: f32,
) -> Option<f32> {
    use zero_css_parser::values::LengthValue;
    match value {
        LengthValue::Auto
        | LengthValue::Percentage(_)
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::FitContent(_) => None,
        other => {
            let font_size_px = zero_style_system::computed::resolve_length(
                font_size,
                16.0,
                Some(table_width as f64),
                Some(table_height as f64),
            );
            let px = zero_style_system::computed::resolve_length(
                other,
                font_size_px,
                Some(table_width as f64),
                Some(table_height as f64),
            );
            px.is_finite().then_some(px as f32)
        }
    }
}

/// vertical 表 inline extent 目标值（CSS height + min/max clamp）解析。
/// `None` = auto（无 definite inline 约束）。
///
/// position_cells_vertical（α-4b-4 row_extras / α-4b-6 cap）与
/// `compute_column_widths_inner` 的列宽槽位深度（R4479 measurement depth thread）
/// 共用同一 target 口径，避免两处漂移。
pub(crate) fn vertical_table_inline_target(
    table_box: &LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> Option<f32> {
    use zero_css_parser::values::LengthValue;
    table_box.node_id.and_then(|id| styles.get(&id)).and_then(|s| {
        let h_px = resolve_vertical_table_extent_length(&s.height, &s.font_size, table_box.width, table_box.height);
        let mn_px =
            resolve_vertical_table_extent_length(&s.min_height, &s.font_size, table_box.width, table_box.height);
        let mx_px = match &s.max_height {
            LengthValue::Px(v) if *v == f64::INFINITY => None,
            other => resolve_vertical_table_extent_length(other, &s.font_size, table_box.width, table_box.height),
        };
        let mut t = h_px;
        if let Some(mx) = mx_px {
            t = t.map(|v| v.min(mx));
        }
        if let Some(mn) = mn_px {
            t = t.map(|v| v.max(mn));
        }
        // height:auto 时仅 min-height 作下限（同 horizontal apply_table_size_constraints）。
        t.or(mn_px)
    })
}

/// R4479（CSS Writing Modes §7.1 + CSS Tables §17.5.2）：vertical 表列宽测量槽位深度
/// = (target_inline − 周界 spacing − 列间 gap) / 列数。vertical 表的「列宽」是行内轴
///（y）槽位，cell intrinsic 的 IFC wrap 深度应 = 列宽槽位，而非 taffy 交换帧 junk
/// extent（R4478 探针定谳：测量时点 cell extent 随调用轮次漂移 744/40）。槽位口径与
/// position_cells_vertical 的 avail_for_cols 同式。`None` = 非 vertical 表 / auto 表
///（无 definite inline target）/ 槽位退化（≤0.5）——auto 表 viv 臂维持 R4478 INFINITY
/// 回落；ZW_VIV_SIZING 关闭时 viv 臂整跳，本值自然失效。
pub(crate) fn vertical_table_slot_depth(
    table_box: &LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    col_count: usize,
    spacing_x: f32,
    separated: bool,
) -> Option<f32> {
    if !table_box.writing_mode.is_vertical_block_flow() {
        return None;
    }
    vertical_table_inline_target(table_box, styles).and_then(|target| {
        let gaps = if col_count > 1 {
            (col_count - 1) as f32 * spacing_x
        } else {
            0.0
        };
        let perim = if separated { spacing_x } else { 0.0 };
        let slot = (target - 2.0 * perim - gaps) / col_count as f32;
        (slot > 0.5 && slot.is_finite()).then_some(slot)
    })
}

/// R5444 kill-switch 判据（CSS2 §17.5.2 table intrinsic = 流内内容 + css-position-3
/// §9.1，R5370 同门）：OOF（absolute/fixed）子不计 cell/table 内部盒固有宽。旧径
/// 三臂（显式宽/R4028 max-content/95% 启发式）+ char/leaf 文本回退都把 abs 子的
/// laid-out/DOM max-content 计入——s-11-1-1b-005 探针实证 td(width:20px) + abs p →
/// 列/表 279.5（p max-content），cell 黑底带随之 279.5 宽致 1.52%。
/// `ZW_CELL_INTRINSIC_OOF_SKIP=0` 回退计数行为（R4028/R4029 提交态）。
/// 非 table 盒不走此判据——R5300 abs 塌 0 补测链依赖普通块盒的 abs 文本宽度量
///（ZW abs 定位以父盒为 sizing 语境；chrome §10.1 ICB 语义偏差另案挂账 D2）。
pub(crate) fn cell_intrinsic_oof_skip_enabled() -> bool {
    static ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_CELL_INTRINSIC_OOF_SKIP").as_deref() != Ok("0"));
    *ON
}

/// R5447（CSS2 §17.5.2 cell content-box 语义；chrome oracle A-G/H 形定谳）：cell 指定
/// 绝对宽度的列贡献 = width + padding + border（separated 显式臂 + fixed 分支
/// col_cell_spec 两处，`c5525-fltmult-000` ref 侧 td width:100 + border:20×2 旧径
/// 列 100 应 140）。`ZW_CELL_SPEC_FRAME=0` 回退 specified 直接当列宽的旧行为。
pub(crate) fn cell_spec_frame_enabled() -> bool {
    static ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_CELL_SPEC_FRAME").as_deref() != Ok("0"));
    *ON
}

pub(crate) fn compute_cell_intrinsic_width(
    cell_box: &LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    depth_override: Option<f32>,
) -> f32 {
    compute_cell_intrinsic_width_impl(cell_box, styles, doc, inline_fonts, false, depth_override)
}

/// `for_explicit_floor=true`：作为显式 width cell 的 min-content 下限（R364b）调用。
/// 该语境维持旧 95% 启发式——R4028 DOM 度量会计入溢出内容（Ahem 长行 max-content
/// > 显式列宽），把「指定宽」列撑破（c5501 族：td.test width:10em 列 103 → 147）。
///
/// `depth_override`（R4479）：vertical 表列宽测量时由 `compute_column_widths_inner`
/// thread 进来的列宽槽位深度（target_inline/列数）。仅替换 viv 臂的 auto 分支
///（taffy junk extent/INFINITY 回落）；cell 显式 CSS height 仍优先——definite
/// 行内尺寸是更强的约束（CSS Tables §17.5.2 列宽槽位语义）。
pub(crate) fn compute_cell_intrinsic_width_impl(
    cell_box: &LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    for_explicit_floor: bool,
    depth_override: Option<f32>,
) -> f32 {
    // R4432：vertical-cell 固有宽 viv 臂——vertical 表链内 cell 的「宽度」（块轴
    // extent）= **列流 IFC 的 Σ 列宽**，非水平文本 advance。max_depth = cell 的
    // definite 行内尺寸（CSS height，物理高；auto 回落当前 border-box 减 frame）。
    // 旧水平模型（文本 advance/box_content_max_width）对 vertical-cell 全错
    //（line-box-direction-vrl-015：cell 塌 40×40 内容 0 实证）。
    // ZW_VIV_SIZING kill-switch 同族（R4428 flip default-on）。
    if cell_box.writing_mode.is_vertical_block_flow()
        && std::env::var("ZW_VIV_SIZING").as_deref() != Ok("0")
        && !cell_box.is_absolute
        && !cell_box.is_fixed
        && let Some(id) = cell_box.node_id
        && let Some(cs) = styles.get(&id)
    {
        use zero_css_parser::values::LengthValue;
        let frame_h = cell_box.border_top + cell_box.border_bottom + cell_box.padding_top + cell_box.padding_bottom;
        let depth = match &cs.height {
            LengthValue::Px(v) if v.is_finite() && *v > 0.0 => *v as f32,
            _ => {
                if let Some(slot) = depth_override {
                    // R4479：列宽测量深度 thread——vertical 表 cell intrinsic 的 IFC 深度
                    // = 列宽槽位（target_inline/列数，CSS height/列宽槽位），取代 taffy
                    // 交换帧 junk extent（R4478 探针定谳：测量时点 cell extent 随调用轮次
                    // 漂移 744/40，非真实行内可用尺寸）。槽位深度下 IFC 按目标列宽 wrap，
                    // col_widths 随之进入 R1146 cap 重分配域（Σ max-content > target）。
                    slot
                } else {
                    let fallback = cell_box.height - frame_h;
                    // R4478：taffy 交换帧对 vertical cell 行内 extent 的 junk 值（≤ frame →
                    // ≤0，row-progression-vrl-002：cell 40 − 边框 40 = 0）不得否决 viv 臂——
                    // 回落 INFINITY（max-content 单列测量，col 宽 = line 宽 + frame；行高
                    // 盈余由 position_cells_vertical α-4b-4 row_extras / R1146 cap 分配，
                    // wrap 增长由 R1131 grow 臂驱动——三段链在 cap 触发下自洽）。IFC 深度
                    // INFINITY = 不折列（R4437 IBC 臂同款先例）。
                    if fallback > 0.5 { fallback } else { f32::INFINITY }
                }
            }
        };
        if depth > 0.5
            && let Some(dom_id) = cell_box.node_id
        {
            let mut inline_ctx = crate::inline::InlineFormattingContext::new(depth)
                .with_vertical(true)
                .with_vertical_rtl(matches!(
                    cell_box.writing_mode,
                    zero_style_system::WritingModeValue::VerticalRl
                ));
            inline_ctx = crate::inline_finalization::configure_inline_fonts(inline_ctx, inline_fonts, false);
            inline_ctx.layout(doc, dom_id, styles);
            // 物理宽（块轴）= Σ 列宽；列数 ≥1 时至少一列宽（空内容 cell 列宽取 strut）。
            let block_extent = if inline_ctx.lines.is_empty() {
                let (fs, lh) = crate::inline::resolve_font_metrics(Some(cs));
                lh.max(fs)
            } else {
                inline_ctx.total_height()
            };
            return block_extent
                + cell_box.padding_left
                + cell_box.padding_right
                + cell_box.border_left
                + cell_box.border_right;
        }
    }
    let padding = cell_box.padding_left + cell_box.padding_right;
    let is_zero_width = cell_box.width < 2.0;

    // R3814：cell 自身水平 margin 的 calc px 残差计入固有宽（CSS Sizing §5：intrinsic
    // sizing 时 calc() 的 % 分量按 0 解析，px 分量保留——calc-margins-table-caption：
    // margin-left calc(10% + 100px) → 固有宽贡献 100）。taffy/converter 路径只保留 %
    // 分量（converter:512），px 残差在 intrinsic 语境丢失。
    let child_styles: Vec<&zero_style_system::ComputedStyle> = cell_box
        .children
        .iter()
        .filter_map(|c| c.node_id.and_then(|id| styles.get(&id)))
        .collect();
    let calc_margin_px = calc_style_margin_px(cell_box.node_id.and_then(|id| styles.get(&id)), &child_styles);

    // R5466 片 3（css-writing-modes-3 §7 正交流 + css-sizing-3 intrinsic sizing）：
    // htb cell 内 vertical-flow 块级子——cell 固有宽沿子的**块轴**测：vertical IFC
    // 行内轴（物理垂直）不设限 → min-content = max-content = Σ列宽 = 行高，文本
    // advance 进物理高（inline 轴）不进宽。旧水平测量把文本 run advance 当宽
    //（vrl-007 ref 臂 nbsp 句侧列地基 128.8/137.6；chrome oracle：vertical p 块轴
    // ~20 → 侧列 = max(52, 20) = 52、data 列 400）。混合轴向内容（vertical 子 +
    // cell 直接文本/水平块子）与块轴 definite 宽子未案驱动不入臂（FIXME：混合域
    // 应逐子按轴测量合成，definite 宽子应直接贡献指定宽）。
    // kill-switch `ZW_CELL_ORTHOG_INTRINSIC=0` 回退水平旧径。
    static ORTHOG_INTRINSIC_ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_CELL_ORTHOG_INTRINSIC").as_deref() != Ok("0"));
    let child_axis_ready = |c: &LayoutBox| -> bool {
        if c.is_absolute || c.is_fixed {
            return true; // OOF 子不入固有宽（R5444 同口径），不阻断入臂
        }
        if !c.writing_mode.is_vertical_block_flow() {
            return false;
        }
        let Some(id) = c.node_id else {
            return true; // 匿名盒随盒树 writing_mode 判定
        };
        styles.get(&id).is_none_or(|s| {
            // 块轴 definite 宽子不入臂（指定宽应直接贡献，旧径维持）
            crate::intrinsic_sizing::resolve_intrinsic_real_length(&s.width, s).is_none()
                && !matches!(
                    s.display,
                    DisplayValue::Inline
                        | DisplayValue::InlineBlock
                        | DisplayValue::InlineFlex
                        | DisplayValue::InlineGrid
                        | DisplayValue::InlineTable
                )
        })
    };
    if *ORTHOG_INTRINSIC_ON
        && !cell_box.writing_mode.is_vertical_block_flow()
        && !cell_box.children.is_empty()
        && cell_box.children.iter().all(child_axis_ready)
        && cell_box.children.iter().any(|c| !c.is_absolute && !c.is_fixed)
    {
        let mut block_extent = 0.0f32;
        for child in &cell_box.children {
            if child.is_absolute || child.is_fixed {
                continue;
            }
            let Some(dom_id) = child.node_id else {
                continue;
            };
            let Some(cs) = styles.get(&dom_id) else {
                continue;
            };
            // 行内深度 INFINITY = 单列不折（R4478 同款）；vertical 文本块轴无折行
            // 压力，min/max 同值。
            let mut inline_ctx = crate::inline::InlineFormattingContext::new(f32::INFINITY)
                .with_vertical(true)
                .with_vertical_rtl(matches!(
                    child.writing_mode,
                    zero_style_system::WritingModeValue::VerticalRl
                ));
            inline_ctx = crate::inline_finalization::configure_inline_fonts(inline_ctx, inline_fonts, false);
            inline_ctx.layout(doc, dom_id, styles);
            let extent = if inline_ctx.lines.is_empty() {
                let (fs, lh) = crate::inline::resolve_font_metrics(Some(cs));
                lh.max(fs)
            } else {
                inline_ctx.total_height()
            };
            block_extent = block_extent.max(extent + child.margin_left + child.margin_right);
        }
        if block_extent > 0.0 {
            return block_extent + padding + cell_box.border_left + cell_box.border_right + calc_margin_px;
        }
    }
    let mut content_width = 0.0f32;
    let mut has_explicit_child = false;

    // R5261（CSS2 §17.5.2 cell max-content + css-sizing-3 §max-content inline 轴求和）：
    // 同一假设行内的 inline 级贡献共享一个 run，列宽贡献 = run **求和**而非逐子
    // max——img-swatch 参照表形态（`<td><img>×9</td>`，border-conflict-element-
    // 001d/001e）旧 max 致列宽 = 单图宽（20px），行内逐图折行成竖条。刀k529 起 run
    // 成员扩为三类：显式宽原子（width+margin，v1 面）、非显式宽 inline 级盒（DOM
    // max-content——R1153「span 实际宽由 IFC 决定」的过测顾虑在 max-content 语义
    // 下不成立，列宽本应容纳其单行内容；laid-out 宽兜底防度量缺径回 0）、run 内
    // 间隔直接文本节点（单行 advance——空白间隔也占行宽，漏计则 span+原子恰差
    // space 宽仍折行：baseline-alignment ref row1 实证）。断链仅限：`<br>` 强制
    // 断行、块级子、脱流（abspos/fixed）子与非文本元素间隔（contents 穿透保守
    // 断——`<img><br><img>` 的 max-content 语义是 max 而非和）。显式 width cell
    // 的 min-content floor 趟（R364b）语义为词级拆分下限，非显式宽 inline 盒不
    // 入 run（落通用臂），显式宽原子维持 v1 求和。
    let cell_dom_children: Vec<NodeId> = cell_box.node_id.map(|id| doc.child_nodes(id)).unwrap_or_default();
    let cell_dom_index: HashMap<NodeId, usize> = cell_dom_children.iter().enumerate().map(|(i, c)| (*c, i)).collect();
    let cell_style = cell_box.node_id.and_then(|id| styles.get(&id));
    let mut inline_run_sum = 0.0f32;
    let mut inline_run_active = false;
    let mut last_run_dom_idx: Option<usize> = None;

    for child in cell_box.children.iter() {
        // 检查子元素是否有显式 CSS width
        let child_has_explicit_width = child
            .node_id
            .and_then(|id| styles.get(&id))
            .map(|s| {
                use zero_css_parser::values::LengthValue;
                !matches!(s.width, LengthValue::Auto)
            })
            .unwrap_or(false);
        let child_is_inline_level = child
            .node_id
            .and_then(|id| styles.get(&id))
            .map(|s| {
                matches!(
                    s.display,
                    DisplayValue::Inline
                        | DisplayValue::InlineBlock
                        | DisplayValue::InlineFlex
                        | DisplayValue::InlineGrid
                        | DisplayValue::InlineTable
                )
            })
            .unwrap_or(false);
        // R5345（css-sizing-3 §5 intrinsic sizing）：百分比（及 min/max/fit-content）
        // 指定宽在固有测量中按 auto 解析——块级 % 宽子的列宽贡献 = 内容 max-content
        // （R4028 递归），而非 post-taffy 对可用宽解析的拉伸值（blocks-025：td 内
        // div width:20% 旧读 152px 拉伸宽撑爆列/表，cell 空带漏出表底色）。
        // definite 判据与 R4568 box_content_max_width_inner 块支同源
        //（resolve_intrinsic_real_length：Percentage/MinContent/MaxContent/FitContent
        // → None）。
        let child_width_definite = child
            .node_id
            .and_then(|id| styles.get(&id))
            .map(|s| crate::intrinsic_sizing::resolve_intrinsic_real_length(&s.width, s).is_some())
            .unwrap_or(false);

        // 刀k529 slice2 追修（css-sizing-3 §5 max-content 强制断行机会）：`<br>` 盒
        // 不入 run 且强制断链——br 的 laid-out 宽是行盒整行可用宽（taffy 拉伸至可用
        // 宽 800），作成员会把 `<img><br><img>` 两图列宽撑到 840（r5261_br 实证）；
        // max-content 语义 br = 硬断行机会，两图各占行，列宽 = 单图 max。
        let child_is_br = child.node_id.and_then(|id| doc.get(id)).is_some_and(
            |n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("br")),
        );
        if child_is_br {
            if inline_run_active {
                content_width = content_width.max(inline_run_sum);
                inline_run_sum = 0.0;
                inline_run_active = false;
                last_run_dom_idx = None;
            }
            continue;
        }
        // 刀k529 slice2：inline 级子统一入 run（成员三类见上方 R5261 注释）；floor
        // 趟仅显式 definite 宽原子维持 v1 求和，其余落通用臂。R109 纯块载体
        // split inline（如 `<td><a><img display:block></a></td>`）floor 趟按
        // 块级子 min-content 计入（内容不可拆行，不能按空 inline 贡献 0）。
        let child_is_split_wrapper = child.is_r109_split && child.fragment_node_ids.is_none();
        let child_joins_run = child_is_inline_level
            && !child.is_absolute
            && !child.is_fixed
            && !(for_explicit_floor && child_is_split_wrapper)
            && (!for_explicit_floor || (child_has_explicit_width && child_width_definite));
        if child_joins_run {
            // 断链判定：上一成员与本子之间的 cell 直接 DOM 子必须全为文本节点
            //（其单行 advance 计入 run）；`<br>`/非文本元素间隔断链。首成员或不在
            // cell 直接子清单的提升/合成盒（contents 穿透子）不判间隔，直接续 run。
            // css-sizing-3 §5 两趟语义分野：可折叠空白间隔是**软换行机会**——
            // min-content（floor 趟，R364b）须**全取**换行机会断链（absolute-tables-
            // 015：td 内两 100px inline-block 空白间隔，floor 求和 200+ 越过
            // min-content 下限假红实证）；max-content 趟不取软机会，空白 advance
            // 计入 run（baseline-alignment ref row1 span+原子恰差 space 宽仍折行
            // 实证面）。
            if let Some(li) = last_run_dom_idx {
                let cur_idx = child.node_id.and_then(|id| cell_dom_index.get(&id)).copied();
                let mut run_broken = false;
                match cur_idx {
                    Some(ci) if ci > li => {
                        for gap_idx in li + 1..ci {
                            let Some(gap_id) = cell_dom_children.get(gap_idx) else {
                                run_broken = true;
                                break;
                            };
                            match doc.get(*gap_id).map(|n| &n.kind) {
                                Some(zero_dom::NodeKind::Text(_)) if !for_explicit_floor => {
                                    let adv = direct_text_node_advance(*gap_id, cell_style, doc, inline_fonts);
                                    inline_run_sum += adv;
                                }
                                _ => {
                                    run_broken = true;
                                    break;
                                }
                            }
                        }
                    }
                    _ => run_broken = true,
                }
                if run_broken {
                    content_width = content_width.max(inline_run_sum);
                    inline_run_sum = 0.0;
                }
            }
            last_run_dom_idx = child.node_id.and_then(|id| cell_dom_index.get(&id).copied());
            // 成员贡献：显式 definite 宽原子 outer width（taffy 忠实保留显式宽）；
            // 其余（auto / R5345 %→auto）取 DOM 级 max-content 与 laid-out 宽较大者
            let member_width = if child_has_explicit_width && child_width_definite {
                child.width
            } else {
                crate::intrinsic_sizing::box_content_max_width(child, doc, styles).max(child.width)
            };
            inline_run_sum += member_width + child.margin_left + child.margin_right;
            inline_run_active = true;
            has_explicit_child = true;
            continue;
        }
        if inline_run_active {
            content_width = content_width.max(inline_run_sum);
            inline_run_sum = 0.0;
            inline_run_active = false;
        }

        // R5444：OOF（absolute/fixed）子不计固有宽（三臂在此前全部旁路——显式宽臂
        // probe D p width:300px 计入 300、R4028 臂 probe C/E max-content 279.5、95%
        // 臂 laid-out 宽同泄）。abs 子的尺寸/定位语义另案（宽按父 cell 退化可用宽塌
        // min-content 43，CSS §10.1 应 ICB——R5444 挂账 D2）。flush 在前保 R5261
        // 「间隔任意 DOM 节点即断」的 run 断链语义。
        if cell_intrinsic_oof_skip_enabled() && (child.is_absolute || child.is_fixed) {
            continue;
        }

        if for_explicit_floor && child_is_split_wrapper {
            let member_w = crate::intrinsic_sizing::block_min_content_width(child, doc, styles).max(child.width);
            content_width = content_width.max(member_w + child.margin_left + child.margin_right);
            has_explicit_child = true;
            continue;
        }

        if child_has_explicit_width && child_width_definite {
            // 有显式 width 的子元素：使用其 outer width（taffy 忠实保留显式宽）
            content_width = content_width.max(child.width + child.margin_left + child.margin_right);
            has_explicit_child = true;
        } else if std::env::var("ZW_CELL_INTRINSIC_DESTRETCH").as_deref() != Ok("0")
            && !for_explicit_floor
            && child
                .node_id
                .and_then(|id| styles.get(&id))
                .map(|s| {
                    !matches!(
                        s.display,
                        DisplayValue::Inline
                            | DisplayValue::InlineBlock
                            | DisplayValue::InlineFlex
                            | DisplayValue::InlineGrid
                            | DisplayValue::InlineTable
                    )
                })
                .unwrap_or(true)
        {
            // R4028（CSS Tables §17.5.2 intrinsic width）：auto 宽**块级**子元素的列宽
            // 贡献 = 其 DOM 级 max-content（box_content_max_width 递归），而非 post-taffy
            // 拉伸宽。inline 级子不适用（R1153：span 实际宽由 IFC 决定，递归过测）。
            // DOM 度量 0（纯背景空 div）也是真实 max-content，不回落拉伸启发式——
            // 例外：**abspos 子**（R4029）——CSS 固有宽不计 abspos（box_content_max_width
            // 跳过），但 ZW 的 abspos 定位以 cell 为包含块，cell 塌缩会错位 abspos 内容
            //（content-visibility-095：td 内 abspos 文本 4.50% 实证）——回落旧 laid-out 宽。
            let child_is_abspos = child.is_absolute || child.is_fixed;
            let measured = crate::intrinsic_sizing::box_content_max_width(child, doc, styles)
                + child.margin_left
                + child.margin_right;
            if measured > 0.0 {
                content_width = content_width.max(measured);
                has_explicit_child = true;
            } else if child_is_abspos && child.width > 0.0 {
                content_width = content_width.max(child.width + child.margin_left + child.margin_right);
                has_explicit_child = true;
            }
        } else if child.width > 0.0 && (!is_zero_width && child.width < cell_box.width * 0.95) {
            // 非 0 宽度单元格：子元素宽度远小于 cell 宽度时使用
            content_width = content_width.max(child.width + child.margin_left + child.margin_right);
            has_explicit_child = true;
        }
    }
    // R5261：run 延伸到最后一个子元素时的收尾 flush
    if inline_run_active {
        content_width = content_width.max(inline_run_sum);
    }

    // R1001：cell 的**直接匿名 inline 文本**（cell 的直接文本节点子元素）。
    // box_content_max_width 仅测叶盒文本 + block 子递归；cell 的直接文本（非叶、与 block 子
    // 混合生成匿名 block）被漏测，致含直接文本的 cell 塌缩（table-cell-overflow-explicit-height
    // twin：tall div block 子 + "Can you see this text?" 直接文本，cell 测 8px 应 ~211px）。
    // 仅测**直接**文本节点（非 text_content 全后代）——多 block cell 的文本在 block 后代内，
    // cell 直接文本=0，避免过计（margin-collapse-101 安全）。
    let (direct_text_w, direct_text_is_shaped) = cell_direct_text_width(cell_box, styles, doc, inline_fonts);

    if has_explicit_child && content_width > 0.0 {
        // R2050：返回 cell 的 border-box 宽度（content + padding + border），与下方
        // box_content_max_width 路径（line 143 返回 inner + padding + border）语义一致。
        // 旧实现漏掉 border，致含显式宽子元素（如 `<td><div style="width:50px">`）的
        // cell 列宽 = content+padding（55）而非 border-box（59），separated 表整体偏窄、
        // 行背景右侧短缺（table-backgrounds-bs-row-001：aqua 行 bg 宽 287 vs ref 303）。
        return content_width.max(direct_text_w)
            + padding
            + cell_box.border_left
            + cell_box.border_right
            + calc_margin_px;
    }

    // 当 cell_box.width 接近 0 时，taffy 将所有子元素也约束为 0，
    // 无法从 layout 结果获取真实内容宽度。
    // 从 DOM 文本内容估算 min-content 宽度。
    let (font_size, is_ahem) = cell_box
        .node_id
        .and_then(|id| styles.get(&id))
        .map(|s| {
            let fs = resolve_table_font_size_px(s);
            let ahem = font_family_is_ahem(&s.font_family);
            (fs, ahem)
        })
        .unwrap_or((16.0, false));

    let char_width = if is_ahem { font_size } else { font_size * 0.6 };

    // 收集单元格内的文本内容长度
    let text_len = collect_text_length(cell_box, doc, styles);
    if text_len > 0 {
        // R5466 片 1（css-tables-3 §3.6.3 + chrome oracle 探针组）：floor 语境（R364b
        // 显式宽 cell 的列宽下限）取词级 **min-content**——指定宽是 used width，内容可
        // 断行（chrome：td width:52 + 块级 p "Sentence after." 侧列 = max(52, 词 min
        // 57.75) = 57.75，max-content 124.8 不参与列宽）。本 fallback（95% 臂失败的块级
        // 子域）旧回落 box_content_max_width = max-content，让内容 max-content 越过指定
        // 宽——R364b 注释自称 min-content 与实现背离（R4028 停用 DOM max 臂防 c5501
        // 撑破，fallback 同病未防）。min-content 语义与 R5434 col used-width 钳臂
        //（ZW_TABLE_COL_USED_WIDTH）同构：min-content floor 由内容撑起。
        // kill-switch `ZW_TABLE_SPEC_FLOOR_MINC=0` 回退 max-content 旧径。
        static FLOOR_MINC_ON: std::sync::LazyLock<bool> =
            std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_SPEC_FLOOR_MINC").as_deref() != Ok("0"));
        if for_explicit_floor && *FLOOR_MINC_ON {
            let mc = crate::intrinsic_sizing::block_min_content_width(cell_box, doc, styles);
            if mc > 0.0 {
                return mc + calc_margin_px;
            }
        }
        // R702/R679：优先用 intrinsic max-content（DOM-based，不依赖 layout 结果）。
        // collect_text_length 把 block 子之间的空白/换行也计入字符数，致 char_count
        // 估算严重过宽（如 margin-collapse-101：31 字符含大量块间空白 → 930px 列，
        // table 1446px 溢出 viewport；应 shrink-to-fit 到内容 max-content）。
        // box_content_max_width 返回 border-box，即 cell 对列的宽度贡献。
        // R1001：与 cell 直接文本取 max（直接匿名 inline 内容）。
        let intrinsic = crate::intrinsic_sizing::box_content_max_width(cell_box, doc, styles);
        let result = if direct_text_is_shaped && cell_box.children.is_empty() {
            direct_text_w + padding + cell_box.border_left + cell_box.border_right
        } else {
            intrinsic.max(direct_text_w)
        };
        if result > 0.0 {
            return result + calc_margin_px;
        }
        return char_width * text_len as f32 + padding + calc_margin_px;
    }

    // R1153：无直接文本也无直接显式宽子元素时，用递归 max-content 捕获**嵌套**显式宽后代。
    // compute_cell_intrinsic_width 的直接子元素循环只看一层，会漏测 td > div > div{width:100px}
    // 这类嵌套结构（c5503-mrgn-b-000 td.control：直接子 .teal/.aqua 无显式宽，但孙 .blank
    // 有 width:100px → control 列应 ~100px，旧实现回落 char_width+padding=9.6 致表塌缩）。
    // box_content_max_width 递归 block 子 + 叶盒显式宽，返回 border-box（含 cell padding+border）。
    // ★ gated：仅当 cell 直接子元素**全为 block 级**时采用。含 inline 直接子元素的 cell
    // 走此回退路径时，inline 子（如 span 含 block canvas）的 width 不可靠（R109 inline-
    // containing-block 纠缠），递归会过测致 percent-height-replaced-in-percent-cell-004
    // 表爆炸（3.38→88%）。全 block 子（c5503 .teal/.aqua div）递归可靠。
    let all_block_children = cell_box.children.iter().all(|c| {
        if c.is_absolute || c.is_fixed {
            return true;
        }
        c.node_id
            .and_then(|id| styles.get(&id))
            .map(|s| {
                !matches!(
                    s.display,
                    DisplayValue::Inline
                        | DisplayValue::InlineBlock
                        | DisplayValue::InlineFlex
                        | DisplayValue::InlineGrid
                        | DisplayValue::InlineTable
                )
            })
            .unwrap_or(true)
    });
    if all_block_children {
        let recursed = crate::intrinsic_sizing::box_content_max_width(cell_box, doc, styles);
        if recursed > char_width + padding {
            return recursed + calc_margin_px;
        }
    }

    char_width + padding + calc_margin_px
}

/// R1001：测量 cell 的**直接文本节点**子元素的 max-content 宽度（cell 的匿名 inline 内容）。
///
/// 仅遍历 cell 的 DOM 直接子节点中的文本节点（非全后代），用 cell 的 font 度量。
/// 用于 `compute_cell_intrinsic_width` 补测 cell 直接文本（box_content_max_width 漏测的非叶
/// 直接文本）。返回 0 = 无直接文本。
/// 刀k529 slice2（css-tables §17.5.2 cell max-content 行级求和）：cell 直接文本
/// 节点（run 内间隔）的单行 advance。复用 R3278-F shaped 通道（LTR + 水平书写、
/// 未禁用时，字体上下文取 cell 样式——直接文本继承 cell 字体），回退 R1001 的
/// fragment_inline_max_width 单节点口径。
fn direct_text_node_advance(
    node_id: NodeId,
    cell_style: Option<&ComputedStyle>,
    doc: &zero_dom::Document,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) -> f32 {
    use zero_dom::NodeKind;
    let Some(NodeKind::Text(text)) = doc.get(node_id).map(|n| &n.kind) else {
        return 0.0;
    };
    let Some(style) = cell_style else {
        return 0.0;
    };
    if matches!(
        (style.direction.clone(), style.writing_mode.clone()),
        (
            zero_style_system::DirectionValue::Ltr,
            zero_style_system::WritingModeValue::HorizontalTb
        )
    ) && std::env::var("ZW_TABLE_SHAPED_INTRINSIC").as_deref() != Ok("0")
        && let (Some(source), Some(resolver)) = (inline_fonts.advance_source, inline_fonts.resolver)
    {
        let text = crate::inline::collapse_whitespace(&text.content);
        let font_ids = crate::font_resolution::resolve_font_ids_for_style(
            resolver,
            &style.font_family,
            &style.font_weight,
            &style.font_style,
            style.font_stretch,
        );
        let (font_size, _) = crate::inline::resolve_font_metrics(Some(style));
        let is_ahem = style
            .font_family
            .iter()
            .any(|family| family.trim_matches('"').eq_ignore_ascii_case("Ahem"));
        let letter_spacing = match style.letter_spacing {
            zero_style_system::property::types::LengthValue::Px(value) => value as f32,
            _ => 0.0,
        };
        // https://drafts.csswg.org/css-sizing-3/#intrinsic-sizes（R3278-F 同口径）
        return source.measure_text_with_font_context(
            &text,
            &font_ids,
            font_size,
            is_ahem,
            &style.font_size_adjust,
            &style.font_variation_settings,
        ) + letter_spacing * text.chars().count() as f32;
    }
    // 回退走 R4367 线程本地真实 advance（fragment_inline_max_width 的 R5034 行缘
    // 折叠语义会把孤立空白节点记 0，run 内间隔空白须计宽）
    crate::intrinsic_sizing::text_node_inline_advance(&text.content, style)
}

fn cell_direct_text_width(
    cell_box: &LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) -> (f32, bool) {
    use zero_dom::NodeKind;
    let Some(id) = cell_box.node_id else {
        return (0.0, false);
    };
    let Some(style) = styles.get(&id) else {
        return (0.0, false);
    };
    let text_children: Vec<NodeId> = doc
        .child_nodes(id)
        .into_iter()
        .filter(|&cid| doc.get(cid).is_some_and(|n| matches!(n.kind, NodeKind::Text(_))))
        .collect();
    if text_children.is_empty() {
        return (0.0, false);
    }
    if matches!(
        (style.direction.clone(), style.writing_mode.clone()),
        (
            zero_style_system::DirectionValue::Ltr,
            zero_style_system::WritingModeValue::HorizontalTb
        )
    ) && std::env::var("ZW_TABLE_SHAPED_INTRINSIC").as_deref() != Ok("0")
        && let (Some(source), Some(resolver)) = (inline_fonts.advance_source, inline_fonts.resolver)
    {
        let text = text_children
            .iter()
            .filter_map(|child_id| match &doc.get(*child_id)?.kind {
                NodeKind::Text(text) => Some(text.content.as_str()),
                _ => None,
            })
            .collect::<String>();
        let text = crate::inline::collapse_whitespace(&text);
        let font_ids = crate::font_resolution::resolve_font_ids_for_style(
            resolver,
            &style.font_family,
            &style.font_weight,
            &style.font_style,
            style.font_stretch,
        );
        let (font_size, _) = crate::inline::resolve_font_metrics(Some(style));
        let is_ahem = style
            .font_family
            .iter()
            .any(|family| family.trim_matches('"').eq_ignore_ascii_case("Ahem"));
        let letter_spacing = match style.letter_spacing {
            zero_style_system::property::types::LengthValue::Px(value) => value as f32,
            _ => 0.0,
        };
        // https://drafts.csswg.org/css-sizing-3/#intrinsic-sizes
        // R3278-F：table cell 的 max-content 使用与 IFC 相同的真实字体 advance。
        return (
            source.measure_text_with_font_context(
                &text,
                &font_ids,
                font_size,
                is_ahem,
                &style.font_size_adjust,
                &style.font_variation_settings,
            ) + letter_spacing * text.chars().count() as f32,
            true,
        );
    }
    (
        crate::intrinsic_sizing::fragment_inline_max_width(style, &text_children, doc),
        false,
    )
}

/// 递归收集 LayoutBox 子树中的文本字符数。
/// 使用 DOM text_content() 方法获取元素的完整文本内容。
/// 注意：使用 .chars().count() 计算字符数而非 .len()（字节数），
/// 因为多字节 Unicode 字符（如 CJK）的字节数不等于字符数。
pub(crate) fn collect_text_length(
    box_node: &LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> usize {
    let Some(root) = box_node.node_id else {
        return 0;
    };
    // R5444：OOF（absolute/fixed）子树文本不计 char 估算（CSS Tables §17.5.2 固有宽
    // = 流内内容；旧 doc.text_content 递归把纯 abs 内容 cell 的估算撑到 abs 文本宽
    // ——三臂跳过 OOF 后 char 回退臂成为最后泄漏缝）。除 OOF 剪枝外与旧
    // text_content 递归拼接 + trim 一次语义一致（collect_text 同构）。kill-switch
    // `ZW_CELL_INTRINSIC_OOF_SKIP=0` 回退（含 abs 文本）。
    let skip_oof = cell_intrinsic_oof_skip_enabled();
    fn collect(
        id: NodeId,
        doc: &zero_dom::Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        skip_oof: bool,
        out: &mut String,
    ) {
        let Some(node) = doc.get(id) else {
            return;
        };
        match &node.kind {
            zero_dom::NodeKind::Text(data) => out.push_str(&data.content),
            zero_dom::NodeKind::Element(_) => {
                if skip_oof
                    && styles.get(&id).is_some_and(|s| {
                        matches!(
                            s.position,
                            zero_css_parser::values::PositionValue::Absolute
                                | zero_css_parser::values::PositionValue::Fixed
                        )
                    })
                {
                    return;
                }
                for &child in &node.children {
                    collect(child, doc, styles, skip_oof, out);
                }
            }
            _ => {}
        }
    }
    let mut text = String::new();
    collect(root, doc, styles, skip_oof, &mut text);
    let trimmed = text.trim();
    trimmed.chars().count()
}

/// R1146：计算 vertical 表每列的 min-content（最长不可断 word 的宽度）。
///
/// CSS §17.5.2.2 auto table layout：列宽下限 = min-content。word 按普通空白断
/// （space/tab/newline），nbsp（U+00A0）是非断空白，留在 word 内参与宽度。每 word 宽 =
/// char 数（含 nbsp，Ahem 下每 glyph = fs；变宽字体近似 0.6×fs）× char_width。colspan>1
/// 的 cell 不贡献 min-content floor（其最长 word 应由多列合计承载，保守跳过避免过估每列）。
pub(crate) fn compute_col_min_content(
    table_box: &LayoutBox,
    grid: &TableGrid,
    n_cols: usize,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
) -> Vec<f32> {
    let mut min_content = vec![0.0f32; n_cols];
    for row in &grid.rows {
        let Some(rb) = get_row_box(table_box, row) else {
            continue;
        };
        for cell in &row.cells {
            if cell.colspan != 1 {
                continue;
            }
            let cb = if let Some(rg_idx) = cell.parent_rg_idx {
                rb.children.get(rg_idx).and_then(|rg| rg.children.get(cell.child_index))
            } else {
                rb.children.get(cell.child_index)
            };
            let Some(cb) = cb else { continue };
            let Some(nid) = cb.node_id else { continue };
            let Some(text) = doc.text_content(nid) else { continue };
            let (fs, ahem) = styles
                .get(&nid)
                .map(|s| (resolve_table_font_size_px(s), font_family_is_ahem(&s.font_family)))
                .unwrap_or((16.0, false));
            let cw = if ahem { fs } else { fs * 0.6 };
            if cw <= 0.0 {
                continue;
            }
            // word = 按 break-opportunity 空白分割（nbsp U+00A0 留 word 内）。
            let longest = text
                .split(|c: char| c.is_whitespace() && c != '\u{00A0}')
                .map(|w| w.chars().count() as f32 * cw)
                .fold(0.0f32, f32::max);
            if cell.col_start < n_cols {
                min_content[cell.col_start] = min_content[cell.col_start].max(longest);
            }
        }
    }
    min_content
}

/// α-4b-1（RFC `vertical-mode-table-rl-transpose-rfc.md` §4.1）：对 `writing-mode:
/// vertical-rl/lr` 的表，把行/cell 定位从 horizontal-tb **转置** 到 vertical——
/// 行沿 x（vertical-rl 右到左 / vertical-lr 左到右），cell 沿 y 顶到底。
///
/// `col_widths`（逻辑列宽，WM-agnostic）映射为 cell 的 y 高度；行的 x 宽 = 该行
/// cell 内容宽的最大值。WM gate：仅 vertical-rl/lr 触发，horizontal-tb 走原
/// `position_cells`（字节一致零回归）。
///
/// **α-4b-1 范围**：简单表（无 colspan/rowspan）+ border-spacing 轴互换。
/// 有 colspan/rowspan 时回退到 `position_cells`（旧行为），留给 α-4b-2。
/// row-extras（table height 展开）/ vertical-align / caption-side 在转置轴的
/// 处理留给 α-4b-4。
/// R1131 slice 3：vrl_cap_scale 触发时增长 cell 的 block extent（x 宽）以容纳 IFC wrap 列数。
///
/// vrl 表 inline extent 被 cap（vrl_cap_scale）→ 文本强制 wrap 成 N 列沿 block 轴（x）排。
/// 旧 cell.width（taffy 原值，~单字符宽）不足以容纳 N 列，wrap 列溢出 cell 盒 →
/// row-progression-vrl 簇残余 11-13%。本函数按 N = ceil(文本像素高 / cell_h_scaled)
/// 增长 cell.width = N × fs。
///
/// **post-R1100 重试**：R1116 试 area-conservation 增长 0-flip，因彼时 vertical IFC
/// container_width=0（R1050）致文本不 wrap；R1100（α-1）修 IFC container_width WM-aware
/// 后文本能 wrap，故 cell.width 增长方有意义。
///
/// **gate**：rowspan>1 跳过（ZW rowspan partial，避 vrl-006 回归，R1110 先例）；
/// vrl_cap_scale 仅 vrl 触发故天然 vrl-only（避 vlr Path A/B 发散，R1119）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn grow_vrl_cell_block_extent(
    cb: &LayoutBox,
    cell: &TableCell,
    final_col_widths: &[f32],
    cap_fired: bool,
    spacing_x: f32,
    grid: &TableGrid,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
) -> f32 {
    // cap 未触发（表 inline extent 未超 target）→ cell.width 保持 taffy 原值。
    if !cap_fired {
        return cb.width;
    }
    // rowspan gate
    if cell.rowspan > 1 {
        return cb.width;
    }
    let fs = cb
        .node_id
        .and_then(|id| styles.get(&id))
        .map(resolve_table_font_size_px)
        .unwrap_or(16.0);
    if fs <= 0.0 {
        return cb.width;
    }
    // cell_h_scaled：cell 的 inline extent（y）= Σ final_col_widths[col] + colspan gap。
    // R1146：final_col_widths 已含 min-content floor（CSS auto-layout 分布），不再 ×scale。
    let mut cell_h_scaled = 0.0f32;
    let mut spanned_non_collapsed = 0usize;
    for col in cell.col_start..cell.col_end {
        if col < final_col_widths.len() {
            cell_h_scaled += final_col_widths[col];
            if !grid.collapsed_cols.get(col).copied().unwrap_or(false) {
                spanned_non_collapsed += 1;
            }
        }
    }
    if spanned_non_collapsed > 1 {
        cell_h_scaled += (spanned_non_collapsed - 1) as f32 * spacing_x;
    }
    if cell_h_scaled <= 0.0 {
        return cb.width;
    }
    // 列数 N 按 **word-based 贪心 packing** 计（非连续 char 数）。IFC 实际换行按 word
    //（break opportunity = 空白除 nbsp U+00A0）；R1131 原 char 公式低估列数（如 4 word
    // 各 1 列，char 公式给 3 列）→ cell 过窄 → wrap 列溢出（row-progression 残余）。
    // 每 word 高 = char 数（含 nbsp，nbsp 渲染）× fs；贪心 pack 到 cell_h_scaled 满即换列。
    let n = cb
        .node_id
        .and_then(|id| doc.text_content(id))
        .map(|t| {
            // word = 按 break-opportunity 空白分割（nbsp U+00A0 不分割，留在 word 内）。
            let words = t.split(|c: char| c.is_whitespace() && c != '\u{00A0}');
            let mut cols = 1usize;
            let mut col_h = 0.0f32;
            for word in words {
                let wc = word.chars().count() as f32;
                if wc == 0.0 {
                    continue;
                }
                let word_h = wc * fs;
                if col_h + word_h > cell_h_scaled && col_h > 0.0 {
                    cols += 1;
                    col_h = word_h;
                } else {
                    col_h += word_h;
                }
            }
            cols.max(1) as f32
        })
        .unwrap_or(1.0);
    // R4479：cell 块轴 extent（x）= IFC wrap 块 extent（N × 行厚）+ 块轴 frame
    //（vertical 下 padding/border 左右 = block 轴槽位）——旧式缺 frame，cap 触发行
    // 厚只含字形（row-progression-vrl-002 td padding-left 1em：行 80 应 100，
    // 表 360 应 420 实证）。
    let block_frame = cb.padding_left + cb.padding_right + cb.border_left + cb.border_right;
    (n * fs + block_frame).max(cb.width)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// build_row 须跳过 out-of-flow（floated / 绝对定位）子元素——它们经 §9.7 块化后
    /// 脱离 table-row 流，不应被当 cell 收集。float-applies-to-007 回归保护。
    #[test]
    fn build_row_skips_floated_children() {
        let doc = zero_dom::Document::new();
        // 行内 3 个子：正常 cell / floated cell / 绝对定位 cell
        let row_box = LayoutBox {
            children: vec![
                LayoutBox { ..LayoutBox::default() },
                LayoutBox {
                    float: FloatValue::Right,
                    ..LayoutBox::default()
                },
                LayoutBox {
                    is_absolute: true,
                    ..LayoutBox::default()
                },
            ],
            ..LayoutBox::default()
        };
        let row = build_row(0, &row_box, &doc, &HashMap::new(), &[]);
        // 仅第 1 个（in-flow）子被收集为 cell；floated 与 abspos 被跳过
        assert_eq!(row.cells.len(), 1);
        assert_eq!(row.cells[0].child_index, 0);
        assert_eq!(row.cells[0].colspan, 1);
    }

    /// 正常 in-flow 子元素（含 is_fixed=false、float=None）应全部收集为 cell。
    #[test]
    fn build_row_collects_all_inflow_children() {
        let doc = zero_dom::Document::new();
        let row_box = LayoutBox {
            children: vec![
                LayoutBox { ..LayoutBox::default() },
                LayoutBox { ..LayoutBox::default() },
                LayoutBox { ..LayoutBox::default() },
            ],
            ..LayoutBox::default()
        };
        let row = build_row(0, &row_box, &doc, &HashMap::new(), &[]);
        assert_eq!(row.cells.len(), 3);
        // col_end 累计：每个 colspan=1 → 1,2,3
        assert_eq!(row.cells[2].col_end, 3);
    }

    /// R4480：rowspan 占位列跳过——上游行的 rowspan>1 cell 占用的列，后续行分配
    /// col_start 时须越过（CSS Tables §17.5.1 网格模型）。vrl-006：row3 中列
    /// rowspan=2 → row4 的第 2 个 cell 应落 col2（旧式落 col1 与占位冲突）。
    #[test]
    fn build_row_skips_rowspan_occupied_columns() {
        let doc = zero_dom::Document::new();
        let row_box = LayoutBox {
            children: vec![
                LayoutBox { ..LayoutBox::default() },
                LayoutBox { ..LayoutBox::default() },
            ],
            ..LayoutBox::default()
        };
        // col1 被 rowspan=2 cell 占用（还剩 1 行）
        let row = build_row(0, &row_box, &doc, &HashMap::new(), &[1]);
        assert_eq!(row.cells.len(), 2);
        assert_eq!(row.cells[0].col_start, 0);
        // 第 2 个 cell 越过被占的 col1 → col2
        assert_eq!(row.cells[1].col_start, 2);
        assert_eq!(row.cells[1].col_end, 3);
    }
}
