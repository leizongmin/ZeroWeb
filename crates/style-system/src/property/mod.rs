//! CSS 属性定义和计算样式结构。
//!
//! 定义 `ComputedStyle` 结构体，包含所有 Tier 1 CSS 属性的 typed 字段，
//! 以及 `PropertyRegistry` 用于查询初始值和继承性。

pub mod apply;
pub mod apply_advanced;
mod computed_style;
mod default_impl;
/// `subgrid` 文法与 resolved 线名展开（刀 k380，css-grid-2 §subgrids）——
/// parse/apply/supports/CSSOM 四消费点单源，engine gCS resolved 通道共享。
pub mod grid_subgrid;
/// ident() 函数文法与求值（css-values-5 §ident）——crate 内共享（apply 求值
/// 臂＋validate 写面臂＋matcher supports 臂三消费点）。
pub(crate) mod ident;
pub mod inherit;
pub mod parse;
pub mod parse_grid_lanes;
pub mod registry;
pub mod types;

// Re-export all public items so `pub use property::*` in lib.rs works unchanged.
pub use apply::*;
pub use computed_style::*;
pub use inherit::*;
pub use parse::*;
pub use parse_grid_lanes::*;
pub use registry::*;
pub use types::*;

#[cfg(test)]
mod tests;
