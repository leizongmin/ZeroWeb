//! CSS 属性定义和计算样式结构。
//!
//! 定义 `ComputedStyle` 结构体，包含所有 Tier 1 CSS 属性的 typed 字段，
//! 以及 `PropertyRegistry` 用于查询初始值和继承性。

pub mod apply;
pub mod apply_advanced;
mod computed_style;
mod default_impl;
/// grid-line 词元/转义/整数槽公共机器（刀 k38356r2）——parse computed 面与
/// engine grid_cssom specified 面共享。
pub mod grid_line;
/// `subgrid` 文法与 resolved 线名展开（刀 k380，css-grid-2 §subgrids）——
/// parse/apply/supports/CSSOM 四消费点单源，engine gCS resolved 通道共享。
pub mod grid_subgrid;
/// ident() 函数文法与求值（css-values-5 §ident）——crate 内共享（apply 求值
/// 臂＋validate 写面臂＋matcher supports 臂三消费点）。
pub(crate) mod ident;
pub mod inherit;
/// 刀 k38351（wptfyi-css）：离散关键字属性通用文法表与槽位（10 属性族——
/// text-underline-position/baseline-source/alignment-baseline/dominant-baseline/
/// forced-color-adjust/scroll-axis-lock/interactivity/color-interpolation-filters/
/// initial-letter/link-parameters），求值/写面/继承/串化/动画写达五消费点单源。
pub mod keyword_extras;
pub mod parse;
pub mod parse_grid_lanes;
pub mod registry;
/// CSS Inline Layout 3 `text-box-trim` / `text-box-edge` / `text-box` 简写。
pub mod text_box;
pub mod types;

// Re-export all public items so `pub use property::*` in lib.rs works unchanged.
pub use apply::*;
pub use computed_style::*;
pub use inherit::*;
pub use parse::*;
pub use parse_grid_lanes::*;
pub use registry::*;
pub use text_box::*;
pub use types::*;

#[cfg(test)]
mod tests;
