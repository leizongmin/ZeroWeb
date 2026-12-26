//! CSS 属性值类型。
//!
//! 定义 CSS 属性值的类型化表示，以及解析函数。

pub mod anchor;
pub mod anchor_area;
pub mod attr;
pub mod box_shadow_decl;
pub mod calc_mix;
pub mod calc_stop_gates;
pub mod color;
pub mod color_math;
pub mod dashed_function;
pub mod named_colors;
pub mod parse_animation_range;
pub mod parse_animation_trigger;
pub mod parse_basic_shape;
pub mod parse_extended;
pub mod parse_extended_border;
pub mod parse_extended_visual;
pub mod parse_gap_rule;
pub mod parse_layout;
pub mod parse_misc;
pub mod parse_rule_behavior;
pub mod parse_rule_color;
pub mod parse_rule_inset;
pub mod parse_rule_style;
pub mod parse_rule_width;
pub mod parse_scroll_timeline;
pub mod parse_transform;
pub mod parse_transform_origin;
pub mod random;
pub mod serialize_calc_size;
pub mod serialize_gradient;
pub mod serialize_math;
pub mod serialize_position;
pub mod serialize_transitions;
mod transform_helpers;
pub mod types;

// Re-export all public items.
pub use anchor::*;
pub use attr::{
    AttrCycleGuards, attr_calls_valid, attr_declares_url_type, attr_target_fetches_url, eval_attr_call, has_attr_call,
    has_attr_in_var_call, has_attr_word, mixin_attr_chain, strip_mixin_attr_marker, substitute_attr_values,
    substitute_attr_values_checked, substitute_attr_values_deferring, substitute_attr_values_deferring_guarded,
    substitute_attr_values_fallback_forced, substitute_attr_values_fn_domain, substitute_attr_values_mixin,
    substitute_attr_values_readjudicate,
};
pub use calc_mix::{CalcDimensionClass, CalcMixItem, CalcMixWeight, classify_calc_dimension};
pub use color::*;
pub use color_math::*;
pub use dashed_function::dashed_function_value_valid;
pub use named_colors::*;
pub use parse_animation_range::{
    AnimationRangeItem, AnimationRangeName, AnimationRangeShape, AnimationRangeSide, animation_range_segments,
    fold_animation_range_specified, fold_trigger_range_specified, parse_animation_range_shorthand,
    parse_animation_range_side, parse_trigger_range_segments, parse_trigger_range_shorthand, range_offset_elides,
    serialize_animation_range_shorthand, serialize_trigger_range_shorthand,
};
pub use parse_animation_trigger::{
    TimelineTriggerShorthand, parse_animation_trigger_list, parse_timeline_trigger_name_list,
    parse_timeline_trigger_shorthand, parse_timeline_trigger_source_list, parse_trigger_scope_list,
    serialize_timeline_trigger_shorthand,
};
pub use parse_extended::*;
pub use parse_extended_border::*;
pub use parse_extended_visual::*;
pub use parse_gap_rule::*;
pub use parse_layout::*;
pub use parse_misc::*;
pub use parse_rule_behavior::*;
pub use parse_rule_color::*;
pub use parse_rule_inset::*;
pub use parse_rule_style::*;
pub use parse_rule_width::*;
pub use parse_transform::*;
pub use parse_transform_origin::{
    TransformOriginSpec, canonicalize_transform_origin_specified, parse_transform_origin,
};
pub use random::{
    RANDOM_ITEM_UNRESOLVED_ITEM, RandomEvalContext, RandomFamily, RandomSpec, canonicalize_random_keys,
    parse_random_args, random_family_allowed, random_item_args_valid, rewrite_random_item_var_items,
    substitute_random_values,
};
pub use serialize_calc_size::*;
pub use serialize_gradient::*;
pub use serialize_math::*;
pub use serialize_position::canonicalize_position_decl;
pub use types::*;

#[cfg(test)]
mod tests;
