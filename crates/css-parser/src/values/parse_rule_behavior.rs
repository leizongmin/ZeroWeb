//! css-gaps-1 gap decoration 行为属性文法：break / visibility-items / overlap。
//!
//! 三族单关键词属性（均非继承、discrete）：
//!
//! - `{column,row}-rule-break` / `rule-break`（§break）：
//!   `none | normal | intersection`，初值 `normal`。
//! - `{column,row}-rule-visibility-items` / `rule-visibility-items`（§visibility-items）：
//!   `all | around | between | normal`，初值 `normal`。
//! - `rule-overlap`（§overlap）：`row-over-column | column-over-row`，
//!   初值 `row-over-column`（无 per-axis longhand——单属性）。
//!
//! https://drafts.csswg.org/css-gaps-1/#break
//! https://drafts.csswg.org/css-gaps-1/#visibility-items
//! https://drafts.csswg.org/css-gaps-1/#overlap

/// `*-rule-break` 值（css-gaps-1 §break）。`Normal` 的容器特化语义
///（grid = T 交断/十字续行、flex = none、multicol 分轴）由消费侧裁决。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuleBreakValue {
    /// `none` —— 单条连续装饰，穿过 item「背后」。
    None,
    /// `normal` —— 初值，行为随容器类型。
    Normal,
    /// `intersection` —— T 交与十字交处均断段。
    Intersection,
}

/// 解析 `none | normal | intersection`。
pub fn parse_rule_break(value: &str) -> Option<RuleBreakValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" => Some(RuleBreakValue::None),
        "normal" => Some(RuleBreakValue::Normal),
        "intersection" => Some(RuleBreakValue::Intersection),
        _ => None,
    }
}

/// `*-rule-visibility-items` 值（css-gaps-1 §visibility-items）：空邻域段的
/// 可见性裁剪。`Normal` 初值 = grid 时 `all`、multicol 分轴特化（消费侧裁决）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuleVisibilityItemsValue {
    /// `all` —— 全段绘制。
    All,
    /// `around` —— 邻域至少一侧有 item 才绘。
    Around,
    /// `between` —— 邻域两侧均有 item 才绘。
    Between,
    /// `normal` —— 初值，行为随容器类型。
    Normal,
}

/// 解析 `all | around | between | normal`。
pub fn parse_rule_visibility_items(value: &str) -> Option<RuleVisibilityItemsValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "all" => Some(RuleVisibilityItemsValue::All),
        "around" => Some(RuleVisibilityItemsValue::Around),
        "between" => Some(RuleVisibilityItemsValue::Between),
        "normal" => Some(RuleVisibilityItemsValue::Normal),
        _ => None,
    }
}

/// `rule-overlap` 值（css-gaps-1 §overlap）：交叉区行/列装饰绘制序。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuleOverlapValue {
    /// `row-over-column`（初值）—— 行装饰绘在列装饰之上。
    RowOverColumn,
    /// `column-over-row` —— 列装饰绘在行装饰之上。
    ColumnOverRow,
}

/// 解析 `row-over-column | column-over-row`。
pub fn parse_rule_overlap(value: &str) -> Option<RuleOverlapValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "row-over-column" => Some(RuleOverlapValue::RowOverColumn),
        "column-over-row" => Some(RuleOverlapValue::ColumnOverRow),
        _ => None,
    }
}
