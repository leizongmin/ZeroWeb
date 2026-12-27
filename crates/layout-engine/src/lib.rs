//! # zero-layout-engine
//!
//! 布局引擎 — 基于 taffy 扩展，支持 Block/Inline/Flexbox/Grid。
//!
//! ## 核心模块
//!
//! - [`types`] — 布局输出类型（LayoutBox、LayoutResult）
//! - [`converter`] — ComputedStyle → taffy::Style 转换
//! - [`tree`] — DOM 树到 taffy 树的构建
//! - [`engine`] — LayoutEngine 协调器
//! - [`inline`] — 行内格式化上下文（文本布局、行换行）
//! - [`dirty`] — 布局脏标记追踪器（增量布局）

#![warn(missing_docs)]
#![allow(clippy::field_reassign_with_default)]
#![allow(clippy::len_zero)]
#![allow(clippy::collapsible_if)]

pub mod aspect_ratio_transfer;
pub mod bfc_root_displace;
mod block_webkit_center;
mod broken_img_alt;
pub mod converter;
pub mod dirty;
pub mod engine;
mod env_cache;
mod final_ifc_reuse;
/// R6926 flex 基线组内 table 根项真基线重对齐（k383㉝）。
pub mod flex_table_baseline;
pub mod float_positioning;
pub mod font_resolution;
mod form_layout;
pub mod image_state;
pub mod inline;
pub mod inline_block_split;
mod inline_content;
pub mod inline_finalization;
mod inline_metric_storage;
mod intrinsic_font_measure;
pub mod intrinsic_sizing;
pub mod layout_probe;
pub mod margin_collapse;
pub mod multicol;
#[allow(dead_code)] // R1350 Phase 1 dormant：empirical balancing 模型，Phase 2 wiring 待定
pub mod multicol_balancing;
mod node_id_map;
pub mod print_pagination;
pub mod quirks_body_fill;
pub mod r109;
pub(crate) mod replaced_pct_max;
pub mod subtree_hash;
pub(crate) mod svg_default_size;
pub mod table;
pub mod table_anon_cell;
pub mod table_borders;
pub mod table_cell_content;
pub mod table_float_fix;
pub mod table_grid;
pub mod table_shrink;
pub mod table_types;
pub mod table_visibility;
pub(crate) mod text_box_trim;
pub mod tree;
pub mod types;
pub mod vertical_block_flow;

pub use converter::*;
pub use dirty::*;
pub use engine::*;
pub use inline::*;
pub use margin_collapse::*;
pub use multicol::*;
pub use node_id_map::{NodeIdBuildHasher, NodeIdHasher, NodeIdMap, NodeIdSet};
pub use table::*;
pub use tree::*;
pub use types::*;
