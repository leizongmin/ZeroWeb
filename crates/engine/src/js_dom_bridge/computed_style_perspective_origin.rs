//! gCS perspective-origin resolved-value echo——刀 K280（wptfyi-css，2026-12-05）。
//!
//! CSSOM-1 §resolved value + css-transforms-2 §perspective-origin-property：
//! perspective-origin 计算值百分比相对**自身 border box 尺寸**，Chromium gCS 读数
//! 全形 box 解析 px（关键字/四值 edge-offset 在 cascade 槽已归一 %/Calc 形——
//! style-system `parse_origin_xy`；em/calc 叶按元素 font-size 求值）。此前静态
//! 级联串化保 %/Calc 原形（[`super::computed_style::length_to_css`] 无 box 基），
//! 三页直靶全红：
//! - css-variables/variable-reference-perspective-origin.html 6F（var 电池腿直靶）
//! - css-transforms/parsing/perspective-origin-computed.html 21F（上游官方页）
//! - css-transforms/transforms-support-calc.html 1F（calc 形）
//!
//! 门集（任一不满足返 None 回落静态串化零漂移，P2F-safe）：
//! - prop == "perspective-origin"；
//! - display 非 inline/none（无盒不解析，同 used-size 门集口径）；
//! - 元素在 rect 表有盒（display:contents / 未布局回落）；
//! - 槽值含非 Px 叶（纯 px 对静态串化即 resolved，现役通过池零接触）。
//!
//! 几何 = [`super::computed_style_cache::GEN_RECT_CACHE`] 代际 rect 表
//!（used-size/insets 同表同语义）；x 基 = border box 宽、y 基 = border box 高。
//! px 串化 [`super::computed_style::format_num`]（6 位有效数字 Chromium serialize
//! 口径）；负值不钳（origin 允许负偏移，上游页 -60px/-10px 锚）。
//! https://drafts.csswg.org/cssom-1/#resolved-value
//! https://drafts.csswg.org/css-transforms-2/#perspective-origin-property

use zero_css_parser::values::{CalcContext, DisplayValue, LengthValue};
use zero_style_system::ComputedStyle;

use super::DomMutation;
use super::computed_style_cache::{gcs_viewport_dims, with_generation_rects_for_selector};

/// K280 face 判别字面（电池 FM 门 rodata 探针，`#[used]` 防链接裁除——k267/k268
/// 先例）。
#[used]
static K280_PERSPECTIVE_ORIGIN_BOX_FACE: &str = "ZW-K280-PERSPECTIVE-ORIGIN-BOX-FACE1";

/// selector 通道 gCS perspective-origin resolved-value echo。门集与回落语义见
/// 模块头；几何取代际 rect 表（[`with_generation_rects_for_selector`]，insets
/// selector 通道同咨询式）。
pub(crate) fn resolved_perspective_origin_for_selector(
    sel: &str,
    prop: &str,
    style: &ComputedStyle,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    mutations: impl FnOnce() -> Vec<DomMutation>,
) -> Option<String> {
    if !origin_prop_gate(prop, style) {
        return None;
    }
    let (vw, vh) = gcs_viewport_dims();
    with_generation_rects_for_selector(
        sel,
        html,
        drain_gen,
        style_version,
        mutations,
        |_doc, _styles, nid, rects| {
            let rect = *rects.get(&crate::hit_test::node_id_to_u64(nid))?;
            resolved_perspective_origin_from_rect(rect, style, vw, vh)
        },
    )
}

/// handle 通道 gCS perspective-origin resolved-value echo——createElement 产物
///（裸 handle `__n{n}` 身份）动态元素走 s421 视图槽 + rect 表（insets handle
/// 通道同咨询式 [`super::computed_style_cache::with_pending_view_rects_for_handle`]）；
/// miss 回落 None 静态串化零漂移。
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolved_perspective_origin_for_handle(
    handle: &str,
    prop: &str,
    style: &ComputedStyle,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    view_gen: usize,
    applied: usize,
    pending: impl FnOnce() -> Vec<DomMutation>,
) -> Option<String> {
    if !origin_prop_gate(prop, style) {
        return None;
    }
    let (vw, vh) = gcs_viewport_dims();
    super::computed_style_cache::with_pending_view_rects_for_handle(
        handle,
        html,
        drain_gen,
        style_version,
        view_gen,
        applied,
        pending,
        |_doc, _styles, nid, rects| {
            let rect = *rects.get(&crate::hit_test::node_id_to_u64(nid))?;
            resolved_perspective_origin_from_rect(rect, style, vw, vh)
        },
    )
}

/// 共用门集（selector/handle 双通道同语义）：prop + display 非 inline/none +
/// 槽值含非 Px 叶（x ∨ y 非 Px——纯 px 对静态串化即 resolved，P2F-safe）。
fn origin_prop_gate(prop: &str, style: &ComputedStyle) -> bool {
    prop == "perspective-origin"
        && !matches!(style.display, DisplayValue::Inline | DisplayValue::None)
        && (!matches!(style.perspective_origin_x, LengthValue::Px(_))
            || !matches!(style.perspective_origin_y, LengthValue::Px(_)))
}

/// 布局落位 rect → box 解析 px 对（x 基 = border box 宽、y 基 = border box 高）。
/// 任一轴求值 None 回落 None（静态串化零漂移）。
fn resolved_perspective_origin_from_rect(
    rect: (f32, f32, f32, f32),
    style: &ComputedStyle,
    vw: f64,
    vh: f64,
) -> Option<String> {
    let (_, _, w, h) = rect;
    if !w.is_finite() || !h.is_finite() {
        return None;
    }
    // 元素 font-size px（calc-em 叶与 Em/Rem 单位叶同基——margins 求值基同式）。
    let font_px = zero_style_system::computed::resolve_length(
        &style.font_size,
        zero_style_system::computed::ROOT_FONT_SIZE,
        Some(vw),
        Some(vh),
    );
    let x = resolve_origin_axis(&style.perspective_origin_x, f64::from(w), font_px, vw, vh)?;
    let y = resolve_origin_axis(&style.perspective_origin_y, f64::from(h), font_px, vw, vh)?;
    Some(format!(
        "{} {}",
        super::computed_style::format_num(x, "px"),
        super::computed_style::format_num(y, "px")
    ))
}

/// 单轴求值：Px 直出；% 按 border box 对应轴基；Calc 经
/// `CalcContext::parent_length` 同轴基 + 元素 font-size（R5465/k237 求值基
/// 同源口径）；其余单位叶（Em/Rem/vw/vh 等）`resolve_length` 统一求值。
fn resolve_origin_axis(v: &LengthValue, basis: f64, font_px: f64, vw: f64, vh: f64) -> Option<f64> {
    match v {
        LengthValue::Px(p) => Some(*p),
        LengthValue::Percentage(p) => Some(p / 100.0 * basis),
        LengthValue::Calc(expr) => {
            let ctx = CalcContext {
                parent_length: Some(basis),
                font_size: Some(font_px),
                root_font_size: Some(zero_style_system::computed::ROOT_FONT_SIZE),
                viewport_width: Some(vw),
                viewport_height: Some(vh),
                ..Default::default()
            };
            zero_css_parser::values::eval_calc_with_context(expr, &ctx).filter(|v| v.is_finite())
        }
        other => {
            let px = zero_style_system::computed::resolve_length(other, font_px, Some(vw), Some(vh));
            px.is_finite().then_some(px)
        }
    }
}

/// 门集与求值核钉测（几何全路径由电池 variable-reference-perspective-origin 页
/// var 腿键级账＋上游 perspective-origin-computed 页 21 断言作行为仲裁件）。
#[cfg(test)]
mod k280_perspective_origin_tests {
    use super::*;

    fn style_with(x: LengthValue, y: LengthValue) -> ComputedStyle {
        let mut s = ComputedStyle::default();
        s.perspective_origin_x = x;
        s.perspective_origin_y = y;
        // ComputedStyle::default() display = Inline（无盒门集排除形）——正例钉测
        // 显式置 Block 盒形。
        s.display = DisplayValue::Block;
        s
    }

    #[test]
    fn percentage_pairs_resolve_against_border_box() {
        // 200×300 盒（上游官方页锚）：10% → x=20px/y=150px；关键字槽 = % 形
        //（parse_origin_xy 归一）同通道。
        let s = style_with(LengthValue::Percentage(10.0), LengthValue::Percentage(50.0));
        assert_eq!(
            resolved_perspective_origin_from_rect((0.0, 0.0, 200.0, 300.0), &s, 1280.0, 800.0),
            Some("20px 150px".to_string())
        );
        let s = style_with(LengthValue::Percentage(100.0), LengthValue::Percentage(100.0));
        assert_eq!(
            resolved_perspective_origin_from_rect((0.0, 0.0, 200.0, 300.0), &s, 1280.0, 800.0),
            Some("200px 300px".to_string()),
            "bottom right 槽形 = 100% 100%"
        );
    }

    #[test]
    fn mixed_px_percentage_pair_resolves_only_missing_axis() {
        // 20% 30px 混合对：x 按宽解析、y Px 直出。
        let s = style_with(LengthValue::Percentage(20.0), LengthValue::Px(30.0));
        assert_eq!(
            resolved_perspective_origin_from_rect((0.0, 0.0, 200.0, 300.0), &s, 1280.0, 800.0),
            Some("40px 30px".to_string())
        );
    }

    #[test]
    fn negative_values_not_clamped() {
        // 负偏移合法（上游页 right 30% top -60px → 140px -60px 锚）。
        let s = style_with(LengthValue::Percentage(70.0), LengthValue::Px(-60.0));
        assert_eq!(
            resolved_perspective_origin_from_rect((0.0, 0.0, 200.0, 300.0), &s, 1280.0, 800.0),
            Some("140px -60px".to_string())
        );
    }

    #[test]
    fn calc_em_resolves_with_element_font_size() {
        // calc-em 叶按元素 font-size（上游页 font-size:40px 锚：
        // 10px - 0.5em = 10px - 20px = -10px）。
        let em_leaf = LengthValue::Calc(Box::new(zero_css_parser::values::CalcExpr::BinaryOp(
            Box::new(zero_css_parser::values::CalcExpr::Length(LengthValue::Px(10.0))),
            zero_css_parser::values::CalcOp::Subtract,
            Box::new(zero_css_parser::values::CalcExpr::Length(LengthValue::Em(0.5))),
        )));
        let mut s = style_with(LengthValue::Percentage(100.0), em_leaf);
        s.font_size = LengthValue::Px(40.0);
        assert_eq!(
            resolved_perspective_origin_from_rect((0.0, 0.0, 200.0, 300.0), &s, 1280.0, 800.0),
            Some("200px -10px".to_string())
        );
    }

    #[test]
    fn pure_px_pair_gated_out_for_zero_drift() {
        // 纯 px 对静态串化即 resolved——门排除（P2F-safe 现役通过池零接触）。
        let s = style_with(LengthValue::Px(123.0), LengthValue::Px(40.0));
        assert!(!origin_prop_gate("perspective-origin", &s));
    }

    #[test]
    fn gate_excludes_non_target_props_and_boxless_displays() {
        let s = style_with(LengthValue::Percentage(10.0), LengthValue::Percentage(50.0));
        assert!(origin_prop_gate("perspective-origin", &s), "% 对入 echo 门");
        assert!(!origin_prop_gate("transform-origin", &s), "非本刀 prop 不入");
        for d in [DisplayValue::Inline, DisplayValue::None] {
            let mut boxed = style_with(LengthValue::Percentage(10.0), LengthValue::Percentage(50.0));
            boxed.display = d.clone();
            assert!(!origin_prop_gate("perspective-origin", &boxed), "{d:?} 无盒不入");
        }
        let mut block = style_with(LengthValue::Percentage(10.0), LengthValue::Percentage(50.0));
        block.display = DisplayValue::Block;
        assert!(origin_prop_gate("perspective-origin", &block));
    }

    #[test]
    fn nonfinite_rect_falls_back() {
        let s = style_with(LengthValue::Percentage(10.0), LengthValue::Percentage(50.0));
        assert_eq!(
            resolved_perspective_origin_from_rect((0.0, 0.0, f32::NAN, 300.0), &s, 1280.0, 800.0),
            None,
            "非有限 rect 回落静态串化"
        );
    }

    #[test]
    fn face_marker_present() {
        // FM 门 rodata 探针（bin 指纹门 gen/b0 双臂判据）。
        assert!(K280_PERSPECTIVE_ORIGIN_BOX_FACE.starts_with("ZW-K280-"));
    }
}
