//! CSS Viewport 1 `zoom` 属性有效缩放应用（Layout / Paint 期）。
//!
//! 规范：<https://drafts.csswg.org/css-viewport/#zoom-property>
//!
//! 设计不变式：
//! - 级联与继承期 `ComputedStyle` 所有长度保持**未缩放**，使 `inherit` 与
//!   `getComputedStyle()` 自动返回未缩放计算值，同时沿祖先链累乘
//!   `effective_zoom = parent.effective_zoom * own_zoom`。
//! - 进入布局/绘制前调用 [`apply_effective_zoom_to_styles`] 或 [`with_effective_zoom`]，
//!   按每个节点的 `effective_zoom` 将物理长度缩放为 used/effective 像素。
//! - 无任何元素 `effective_zoom != 1.0` 的页面走零分配快速路径；`zoom_applied`
//!   保证重复调用幂等（不二次缩放）。

use std::borrow::Cow;
use std::collections::HashMap;

use zero_css_parser::values::{
    CalcExpr, ColumnRuleWidthValue, LengthValue, RuleInsetComponent, RuleWidthSegment, TextUnderlineOffsetValue,
    TransformFunction, TransformValue,
};
use zero_dom::NodeId;

use crate::property::ComputedStyle;
use crate::property::types::{
    BackgroundPositionComputedValue, BackgroundSizeComputedValue, BgSizeComponentComputed,
    BorderImageOutsetComputedComponent, BorderImageWidthComputedComponent, ColumnHeightComputedValue,
    ColumnWidthComputedValue, FilterComputedValue, FlexBasisValue, LineHeightValue, ScrollPadding, TabSizeValue,
    TextDecorationThicknessValue, VerticalAlignValue,
};

/// 判断有效缩放因子是否偏离 1.0（需要缩放）。
#[inline]
pub fn is_zoomed(zoom: f32) -> bool {
    zoom.is_finite() && zoom > 0.0 && (zoom - 1.0).abs() > 1e-6
}

fn style_needs_zoom(style: &ComputedStyle) -> bool {
    if !style.zoom_applied && is_zoomed(style.effective_zoom) {
        return true;
    }
    for p in [
        style.before_pseudo.as_deref(),
        style.after_pseudo.as_deref(),
        style.marker_pseudo.as_deref(),
        style.placeholder_pseudo.as_deref(),
        style.selection_pseudo.as_deref(),
        style.first_letter_pseudo.as_deref(),
        style.first_line_pseudo.as_deref(),
        style.scroll_marker_pseudo.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if style_needs_zoom(p) {
            return true;
        }
    }
    if let Some(g) = style.scroll_marker_group.as_deref()
        && style_needs_zoom(&g.style)
    {
        return true;
    }
    if let Some(b) = style.scroll_buttons.as_deref()
        && b.buttons.iter().any(|(_, p)| style_needs_zoom(p))
    {
        return true;
    }
    if let Some(slots) = style.other_pseudos.as_deref()
        && slots.iter().any(|(_, p)| style_needs_zoom(p))
    {
        return true;
    }
    false
}

/// 检查样式表中是否存在尚未应用有效缩放的节点。
pub fn has_pending_zoom(styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    styles.values().any(style_needs_zoom)
}

/// 按需返回应用有效缩放后的样式表（无缩放节点或已应用时零分配借用）。
pub fn with_effective_zoom<'a>(styles: &'a HashMap<NodeId, ComputedStyle>) -> Cow<'a, HashMap<NodeId, ComputedStyle>> {
    if !has_pending_zoom(styles) {
        return Cow::Borrowed(styles);
    }
    let mut cloned = styles.clone();
    apply_effective_zoom_to_styles(&mut cloned);
    Cow::Owned(cloned)
}

/// 原位对样式表内所有待缩放节点应用 `effective_zoom`（幂等）。
pub fn apply_effective_zoom_to_styles(styles: &mut HashMap<NodeId, ComputedStyle>) {
    for style in styles.values_mut() {
        apply_effective_zoom_to_style(style);
    }
}

/// 将 `LengthValue` 中非百分比、非字号相对的物理/视口/容器长度按 `z` 缩放。
///
/// 百分比相对包含块（已缩放）不缩放；`em`/`ex`/`ch`/`cap`/`ic`/`lh` 相对自身
/// 已缩放的 `font_size`/`line_height`，不重复缩放；`rem`/`rlh`/`rex`/`rcap`
/// 及视口/容器单位在未提前归约到 `Px` 时按 `z` 缩放。
pub fn scale_length(len: &mut LengthValue, z: f64) {
    match len {
        LengthValue::Px(v)
        | LengthValue::Rem(v)
        | LengthValue::Rex(v)
        | LengthValue::Rcap(v)
        | LengthValue::Vw(v)
        | LengthValue::Vh(v)
        | LengthValue::Vmin(v)
        | LengthValue::Vmax(v)
        | LengthValue::Svw(v)
        | LengthValue::Svh(v)
        | LengthValue::Svmin(v)
        | LengthValue::Svmax(v)
        | LengthValue::Svb(v)
        | LengthValue::Svi(v)
        | LengthValue::Lvw(v)
        | LengthValue::Lvh(v)
        | LengthValue::Lvmin(v)
        | LengthValue::Lvmax(v)
        | LengthValue::Lvb(v)
        | LengthValue::Lvi(v)
        | LengthValue::Dvw(v)
        | LengthValue::Dvh(v)
        | LengthValue::Dvmin(v)
        | LengthValue::Dvmax(v)
        | LengthValue::Dvb(v)
        | LengthValue::Dvi(v)
        | LengthValue::Vb(v)
        | LengthValue::Vi(v)
        | LengthValue::Cqw(v)
        | LengthValue::Cqh(v)
        | LengthValue::Cqi(v)
        | LengthValue::Cqb(v)
        | LengthValue::Cqmin(v)
        | LengthValue::Cqmax(v) => {
            if v.is_finite() {
                *v *= z;
            }
        }
        LengthValue::FitContent(inner) => scale_length(inner, z),
        LengthValue::Calc(expr) => scale_calc_expr(expr, z),
        _ => {}
    }
}

/// 将 `CalcExpr` 中的长度叶按 `z` 缩放（百分比与无量纲数不缩放）。
pub fn scale_calc_expr(expr: &mut CalcExpr, z: f64) {
    match expr {
        CalcExpr::Length(l) => scale_length(l, z),
        CalcExpr::BinaryOp(l, _, r) | CalcExpr::BinaryMathOp(_, l, r) => {
            scale_calc_expr(l, z);
            scale_calc_expr(r, z);
        }
        CalcExpr::Min(items) | CalcExpr::Max(items) => {
            for item in items {
                scale_calc_expr(item, z);
            }
        }
        CalcExpr::Clamp { min, val, max } => {
            scale_calc_expr(min, z);
            scale_calc_expr(val, z);
            scale_calc_expr(max, z);
        }
        CalcExpr::UnaryOp(_, inner) => scale_calc_expr(inner, z),
        CalcExpr::Mix(items) => {
            for item in items {
                scale_calc_expr(&mut item.value, z);
            }
        }
        CalcExpr::Progress { value, start, end, .. } => {
            scale_calc_expr(value, z);
            scale_calc_expr(start, z);
            scale_calc_expr(end, z);
        }
        CalcExpr::Number(_)
        | CalcExpr::Time(_)
        | CalcExpr::Resolution(_)
        | CalcExpr::TreeCounting(_)
        | CalcExpr::Anchor { .. } => {}
    }
}

fn scale_bg_position(pos: &mut BackgroundPositionComputedValue, z: f64) {
    let zf = z as f32;
    match pos {
        BackgroundPositionComputedValue::Length(v) => {
            if v.is_finite() {
                *v *= zf;
            }
        }
        BackgroundPositionComputedValue::Calc(expr) => scale_calc_expr(expr, z),
        BackgroundPositionComputedValue::TwoValue(a, b) => {
            scale_bg_position(a, z);
            scale_bg_position(b, z);
        }
        BackgroundPositionComputedValue::EdgeOffset(_, inner) => scale_bg_position(inner, z),
        _ => {}
    }
}

fn scale_bg_size_comp(comp: &mut BgSizeComponentComputed, z: f64) {
    let zf = z as f32;
    match comp {
        BgSizeComponentComputed::Length(v) => {
            if v.is_finite() {
                *v *= zf;
            }
        }
        BgSizeComponentComputed::Calc(expr) => scale_calc_expr(expr, z),
        _ => {}
    }
}

fn scale_bg_size(size: &mut BackgroundSizeComputedValue, z: f64) {
    let zf = z as f32;
    match size {
        BackgroundSizeComputedValue::Length(v) => {
            if v.is_finite() {
                *v *= zf;
            }
        }
        BackgroundSizeComputedValue::Calc(expr) => scale_calc_expr(expr, z),
        BackgroundSizeComputedValue::TwoValue(a, b) => {
            scale_bg_size_comp(a, z);
            scale_bg_size_comp(b, z);
        }
        _ => {}
    }
}

fn scale_filter(f: &mut FilterComputedValue, z: f32) {
    match f {
        FilterComputedValue::Blur(r) => {
            if r.is_finite() {
                *r *= z;
            }
        }
        FilterComputedValue::DropShadow(ox, oy, blur, _) => {
            if ox.is_finite() {
                *ox *= z;
            }
            if oy.is_finite() {
                *oy *= z;
            }
            if blur.is_finite() {
                *blur *= z;
            }
        }
        _ => {}
    }
}

fn scale_transform_fn(tf: &mut TransformFunction, z: f64) {
    match tf {
        TransformFunction::Translate(tx, ty) => {
            *tx *= z;
            *ty *= z;
        }
        TransformFunction::TranslateMixed(tx, tx_pct, ty, ty_pct) => {
            if !*tx_pct {
                *tx *= z;
            }
            if !*ty_pct {
                *ty *= z;
            }
        }
        TransformFunction::Translate3dMixed(tx, tx_pct, ty, ty_pct, tz) => {
            if !*tx_pct {
                *tx *= z;
            }
            if !*ty_pct {
                *ty *= z;
            }
            *tz *= z;
        }
        TransformFunction::TranslateCalc(tx_px, _tx_pct, ty_px, _ty_pct, tz_px) => {
            *tx_px *= z;
            *ty_px *= z;
            *tz_px *= z;
        }
        TransformFunction::TranslateXMixed(tx, is_pct) | TransformFunction::TranslateYMixed(tx, is_pct) => {
            if !*is_pct {
                *tx *= z;
            }
        }
        TransformFunction::TranslateX(v) | TransformFunction::TranslateY(v) => *v *= z,
        TransformFunction::Translate3d(tx, ty, tz) => {
            *tx *= z;
            *ty *= z;
            *tz *= z;
        }
        TransformFunction::Perspective(d) => {
            if d.is_finite() {
                *d *= z;
            }
        }
        // CSS Viewport 1 §4.2 / CSS Transforms 1: matrix(a,b,c,d,tx,ty) 平移分量 tx,ty 按 zoom 缩放。
        TransformFunction::Matrix(_, _, _, _, tx, ty) => {
            *tx *= z;
            *ty *= z;
        }
        // CSS Transforms 2: matrix3d 列主序 4x4 矩阵，平移列 [12..15] 乘 zoom，透视行 [3,7,11] 除 zoom。
        TransformFunction::Matrix3d(m) => {
            m[12] *= z;
            m[13] *= z;
            m[14] *= z;
            if z != 0.0 {
                m[3] /= z;
                m[7] /= z;
                m[11] /= z;
            }
        }
        _ => {}
    }
}

fn scale_rule_width_value(w: &mut ColumnRuleWidthValue, z: f64) {
    match w {
        ColumnRuleWidthValue::Thin => *w = ColumnRuleWidthValue::Length(LengthValue::Px(1.0 * z)),
        ColumnRuleWidthValue::Medium => *w = ColumnRuleWidthValue::Length(LengthValue::Px(3.0 * z)),
        ColumnRuleWidthValue::Thick => *w = ColumnRuleWidthValue::Length(LengthValue::Px(5.0 * z)),
        ColumnRuleWidthValue::Length(l) => scale_length(l, z),
    }
}

fn scale_rule_width_segment(seg: &mut RuleWidthSegment, z: f64) {
    match seg {
        RuleWidthSegment::Plain(w) => scale_rule_width_value(w, z),
        RuleWidthSegment::Repeat { widths, .. } => {
            for w in widths {
                scale_rule_width_value(w, z);
            }
        }
    }
}

fn scale_rule_inset(c: &mut RuleInsetComponent, z: f64) {
    if let RuleInsetComponent::Length(l) = c {
        scale_length(l, z);
    }
}

fn scale_border_image_width_comp(c: &mut BorderImageWidthComputedComponent, z: f32) {
    if let BorderImageWidthComputedComponent::Length(v) = c
        && v.is_finite()
    {
        *v *= z;
    }
}

fn scale_border_image_outset_comp(c: &mut BorderImageOutsetComputedComponent, z: f32) {
    if let BorderImageOutsetComputedComponent::Length(v) = c
        && v.is_finite()
    {
        *v *= z;
    }
}

fn scale_scroll_padding(p: &mut ScrollPadding, z: f32) {
    if let ScrollPadding::Length(v) = p
        && v.is_finite()
    {
        *v *= z;
    }
}

/// 原位对单个 `ComputedStyle` 及其伪元素样式应用 `effective_zoom`（幂等）。
pub fn apply_effective_zoom_to_style(style: &mut ComputedStyle) {
    if !style.zoom_applied && is_zoomed(style.effective_zoom) {
        let zf = style.effective_zoom;
        let z = zf as f64;
        style.zoom_applied = true;

        // 1. 盒模型尺寸/内外边距
        scale_length(&mut style.width, z);
        scale_length(&mut style.height, z);
        scale_length(&mut style.min_width, z);
        scale_length(&mut style.min_height, z);
        scale_length(&mut style.max_width, z);
        scale_length(&mut style.max_height, z);
        scale_length(&mut style.margin_top, z);
        scale_length(&mut style.margin_right, z);
        scale_length(&mut style.margin_bottom, z);
        scale_length(&mut style.margin_left, z);
        scale_length(&mut style.padding_top, z);
        scale_length(&mut style.padding_right, z);
        scale_length(&mut style.padding_bottom, z);
        scale_length(&mut style.padding_left, z);

        // 2. 边框、圆角、Outline、表格间距
        scale_length(&mut style.border_top_width, z);
        scale_length(&mut style.border_right_width, z);
        scale_length(&mut style.border_bottom_width, z);
        scale_length(&mut style.border_left_width, z);
        scale_length(&mut style.border_top_left_radius, z);
        scale_length(&mut style.border_top_right_radius, z);
        scale_length(&mut style.border_bottom_right_radius, z);
        scale_length(&mut style.border_bottom_left_radius, z);
        if let Some(ry) = style.border_radius_y.as_deref_mut() {
            for r in ry.iter_mut() {
                scale_length(r, z);
            }
        }
        scale_length(&mut style.outline_width, z);
        scale_length(&mut style.outline_offset, z);
        style.border_spacing.horizontal *= zf;
        style.border_spacing.vertical *= zf;

        // 3. 定位与裁剪
        scale_length(&mut style.top, z);
        scale_length(&mut style.right, z);
        scale_length(&mut style.bottom, z);
        scale_length(&mut style.left, z);
        if let crate::property::types::ClipRectComputedValue::Rect(top, right, bottom, left) = &mut style.clip {
            scale_length(top, z);
            scale_length(right, z);
            scale_length(bottom, z);
            scale_length(left, z);
        }

        // 4. 字体与排版
        scale_length(&mut style.font_size, z);
        if let LineHeightValue::Length(l) = &mut style.line_height {
            scale_length(l, z);
        }
        scale_length(&mut style.letter_spacing, z);
        scale_length(&mut style.word_spacing, z);
        scale_length(&mut style.text_indent.length, z);
        if let VerticalAlignValue::Length(l) = &mut style.vertical_align {
            scale_length(l, z);
        }
        if let TabSizeValue::Length(l) = &mut style.tab_size {
            scale_length(l, z);
        }
        if let TextDecorationThicknessValue::Length(l) = &mut style.text_decoration_thickness {
            scale_length(l, z);
        }
        if let TextUnderlineOffsetValue::Length(l) = &mut style.text_underline_offset {
            scale_length(l, z);
        }
        scale_length(&mut style.text_decoration_inset.start, z);
        scale_length(&mut style.text_decoration_inset.end, z);

        // 5. Flex / Grid / Multicol / Sizing
        match &mut style.flex_basis {
            FlexBasisValue::Length(l) | FlexBasisValue::StretchFn(l) => scale_length(l, z),
            _ => {}
        }
        scale_length(&mut style.gap, z);
        scale_length(&mut style.row_gap, z);
        scale_length(&mut style.column_gap, z);
        if let ColumnWidthComputedValue::Length(l) = &mut style.column_width {
            scale_length(l, z);
        }
        if let ColumnHeightComputedValue::Length(l) = &mut style.column_height {
            scale_length(l, z);
        }
        for seg in &mut style.column_rule_width {
            scale_rule_width_segment(seg, z);
        }
        for seg in &mut style.row_rule_width {
            scale_rule_width_segment(seg, z);
        }
        scale_rule_inset(&mut style.column_rule_inset_cap_start, z);
        scale_rule_inset(&mut style.column_rule_inset_cap_end, z);
        scale_rule_inset(&mut style.column_rule_inset_junction_start, z);
        scale_rule_inset(&mut style.column_rule_inset_junction_end, z);
        scale_rule_inset(&mut style.row_rule_inset_cap_start, z);
        scale_rule_inset(&mut style.row_rule_inset_cap_end, z);
        scale_rule_inset(&mut style.row_rule_inset_junction_start, z);
        scale_rule_inset(&mut style.row_rule_inset_junction_end, z);
        if let Some(l) = &mut style.contain_intrinsic_width {
            scale_length(l, z);
        }
        if let Some(l) = &mut style.contain_intrinsic_height {
            scale_length(l, z);
        }

        // 6. 阴影与滤镜
        for sh in &mut style.box_shadow {
            sh.offset_x *= zf;
            sh.offset_y *= zf;
            sh.blur_radius *= zf;
            sh.spread_radius *= zf;
        }
        for sh in &mut style.text_shadow {
            sh.offset_x *= zf;
            sh.offset_y *= zf;
            sh.blur_radius *= zf;
        }
        for f in &mut style.filter {
            scale_filter(f, zf);
        }
        for f in &mut style.backdrop_filter {
            scale_filter(f, zf);
        }

        // 7. 背景、遮罩、Border-image、形状、Overflow-clip
        for p in &mut style.background_position {
            scale_bg_position(p, z);
        }
        for s in &mut style.background_size {
            scale_bg_size(s, z);
        }
        scale_bg_position(&mut style.object_position, z);
        for p in &mut style.mask_position {
            scale_bg_position(p, z);
        }
        for s in &mut style.mask_size {
            scale_bg_size(s, z);
        }
        scale_border_image_width_comp(&mut style.border_image_width.top, zf);
        scale_border_image_width_comp(&mut style.border_image_width.right, zf);
        scale_border_image_width_comp(&mut style.border_image_width.bottom, zf);
        scale_border_image_width_comp(&mut style.border_image_width.left, zf);
        scale_border_image_outset_comp(&mut style.border_image_outset.top, zf);
        scale_border_image_outset_comp(&mut style.border_image_outset.right, zf);
        scale_border_image_outset_comp(&mut style.border_image_outset.bottom, zf);
        scale_border_image_outset_comp(&mut style.border_image_outset.left, zf);
        scale_border_image_width_comp(&mut style.mask_border_width.top, zf);
        scale_border_image_width_comp(&mut style.mask_border_width.right, zf);
        scale_border_image_width_comp(&mut style.mask_border_width.bottom, zf);
        scale_border_image_width_comp(&mut style.mask_border_width.left, zf);
        scale_border_image_outset_comp(&mut style.mask_border_outset.top, zf);
        scale_border_image_outset_comp(&mut style.mask_border_outset.right, zf);
        scale_border_image_outset_comp(&mut style.mask_border_outset.bottom, zf);
        scale_border_image_outset_comp(&mut style.mask_border_outset.left, zf);
        scale_length(&mut style.shape_margin, z);
        scale_length(&mut style.overflow_clip_margin.length, z);
        if let Some(d) = &mut style.offset_distance {
            scale_length(d, z);
        }

        // 8. 变换与透视
        if let TransformValue::List(fns) = &mut style.transform {
            for tf in fns {
                scale_transform_fn(tf, z);
            }
        }
        if let Some(tf) = &mut style.individual_translate {
            scale_transform_fn(tf, z);
        }
        scale_length(&mut style.transform_origin_x, z);
        scale_length(&mut style.transform_origin_y, z);
        if let Some(oz) = &mut style.transform_origin_z {
            scale_length(oz, z);
        }
        scale_length(&mut style.perspective, z);
        scale_length(&mut style.perspective_origin_x, z);
        scale_length(&mut style.perspective_origin_y, z);

        // 9. Scroll Snap（SVG user-space 几何与 stroke-width 随 <svg> 视口自动缩放，
        // 不在此二次缩放——见 WPT css-viewport/zoom/stroke.html & svg-stroke-width.html）
        style.scroll_margin_top *= zf;
        style.scroll_margin_right *= zf;
        style.scroll_margin_bottom *= zf;
        style.scroll_margin_left *= zf;
        scale_scroll_padding(&mut style.scroll_padding_top, zf);
        scale_scroll_padding(&mut style.scroll_padding_right, zf);
        scale_scroll_padding(&mut style.scroll_padding_bottom, zf);
        scale_scroll_padding(&mut style.scroll_padding_left, zf);
    }

    // 10. 递归处理伪元素样式
    for p in [
        style.before_pseudo.as_deref_mut(),
        style.after_pseudo.as_deref_mut(),
        style.marker_pseudo.as_deref_mut(),
        style.placeholder_pseudo.as_deref_mut(),
        style.selection_pseudo.as_deref_mut(),
        style.first_letter_pseudo.as_deref_mut(),
        style.first_line_pseudo.as_deref_mut(),
        style.scroll_marker_pseudo.as_deref_mut(),
    ]
    .into_iter()
    .flatten()
    {
        apply_effective_zoom_to_style(p);
    }
    if let Some(g) = style.scroll_marker_group.as_deref_mut() {
        apply_effective_zoom_to_style(&mut g.style);
    }
    if let Some(b) = style.scroll_buttons.as_deref_mut() {
        for (_, p) in &mut b.buttons {
            apply_effective_zoom_to_style(p);
        }
    }
    if let Some(slots) = style.other_pseudos.as_deref_mut() {
        for (_, p) in slots.iter_mut() {
            apply_effective_zoom_to_style(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StyleSystem;
    use zero_css_parser::parser::Parser;
    use zero_dom::parse_html;

    #[test]
    fn effective_zoom_compounds_and_preserves_unzoomed_inherit() {
        let html = r#"<!doctype html>
        <div id="p" style="width: 100px; font-size: 12px; zoom: 2">
            <div id="c1" style="width: inherit; height: 50px"></div>
            <div id="c2" style="zoom: 0.5; width: 40px"></div>
        </div>"#;
        let doc = parse_html(html);
        let mut sys = StyleSystem::new();
        let mut styles = sys.compute_styles(&doc, &[]);
        let p = doc.query_selector(doc.root(), "#p").unwrap();
        let c1 = doc.query_selector(doc.root(), "#c1").unwrap();
        let c2 = doc.query_selector(doc.root(), "#c2").unwrap();

        // 级联结果保持未缩放（供 getComputedStyle 与 inherit 使用）
        assert!((styles[&p].effective_zoom - 2.0).abs() < 1e-6);
        assert_eq!(styles[&p].width, LengthValue::Px(100.0));
        assert!((styles[&c1].effective_zoom - 2.0).abs() < 1e-6);
        assert_eq!(styles[&c1].width, LengthValue::Px(100.0));
        assert_eq!(styles[&c1].font_size, LengthValue::Px(12.0));
        assert!((styles[&c2].effective_zoom - 1.0).abs() < 1e-6);
        assert_eq!(styles[&c2].width, LengthValue::Px(40.0));

        // 应用有效缩放后（且二次调用幂等）
        apply_effective_zoom_to_styles(&mut styles);
        apply_effective_zoom_to_styles(&mut styles);
        assert_eq!(styles[&p].width, LengthValue::Px(200.0));
        assert_eq!(styles[&c1].width, LengthValue::Px(200.0));
        assert_eq!(styles[&c1].height, LengthValue::Px(100.0));
        assert_eq!(styles[&c1].font_size, LengthValue::Px(24.0));
        assert_eq!(styles[&c2].width, LengthValue::Px(40.0));
    }

    #[test]
    fn explicit_inherit_from_unzoomed_parent_into_zoomed_child() {
        let html = r#"<!doctype html>
        <div id="parent"><div id="child"></div></div>"#;
        let css = r#"
            #parent { width: 100px; border: 2px solid black; }
            #child { zoom: 3; width: inherit; border: 0px solid black; border-width: inherit; }
        "#;
        let doc = parse_html(html);
        let sheet = Parser::parse_stylesheet(css);
        let mut sys = StyleSystem::new();
        let styles = sys.compute_styles(&doc, &[sheet]);
        let child = doc.query_selector(doc.root(), "#child").unwrap();

        // 未应用前 getComputedStyle 口径为 100px / 2px
        assert_eq!(styles[&child].width, LengthValue::Px(100.0));
        assert_eq!(styles[&child].border_top_width, LengthValue::Px(2.0));

        // with_effective_zoom 返回缩放后副本，原表不变
        let zoomed = with_effective_zoom(&styles);
        assert_eq!(zoomed[&child].width, LengthValue::Px(300.0));
        assert_eq!(zoomed[&child].border_top_width, LengthValue::Px(6.0));
        assert_eq!(styles[&child].width, LengthValue::Px(100.0));
    }

    #[test]
    fn matrix_and_box_shadow_scale_by_effective_zoom() {
        let html = r#"<div id="t" style="zoom: 2; box-shadow: 5px 10px 2px 1px black; transform: matrix(1, 0, 0, -1, 100, 50)"></div>"#;
        let doc = parse_html(html);
        let mut sys = StyleSystem::new();
        let mut styles = sys.compute_styles(&doc, &[]);
        apply_effective_zoom_to_styles(&mut styles);
        let t = doc.query_selector(doc.root(), "#t").unwrap();
        let st = &styles[&t];
        assert_eq!(st.box_shadow[0].offset_x, 10.0);
        assert_eq!(st.box_shadow[0].offset_y, 20.0);
        assert_eq!(st.box_shadow[0].blur_radius, 4.0);
        assert_eq!(st.box_shadow[0].spread_radius, 2.0);
        assert_eq!(
            st.transform,
            TransformValue::List(vec![TransformFunction::Matrix(1.0, 0.0, 0.0, -1.0, 200.0, 100.0)])
        );
    }
}
