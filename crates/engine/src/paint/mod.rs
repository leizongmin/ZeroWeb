//! 绘制命令生成 — 将布局盒树转换为渲染图元。

mod border_shape;
mod clip;
mod color;
mod gradient;
mod helpers;
mod iframe_document;
pub(crate) mod painter;
pub(crate) mod svg_cross_filter_refs;
pub(crate) mod svg_displacement_scale;
pub(crate) mod svg_filter_chain;
pub(crate) mod svg_filter_functions;
pub(crate) mod svg_filter_taint;
pub(crate) mod svg_shape_disable;
pub(crate) mod svg_style_sanitize;
// k239：pub(crate)——gCS transform matrix 串化复用 matrix3d_2d_projection（同 crate
// js_dom_bridge 消费；渲染域逻辑零改动，仅可见性放开）。
pub(crate) mod transform;

// Re-export all public items so `pub use paint::*` in lib.rs works unchanged.
pub use color::*;
pub use helpers::*;
pub use iframe_document::{
    IframePaintDocument, clear_iframe_paint_documents, iframe_paint_collect_script, iframe_paint_documents_fingerprint,
    set_iframe_paint_documents_json,
};
pub use painter::*;

#[cfg(test)]
mod tests;
