//! gCS perspective-origin resolved-value echo——刀 K280（wptfyi-css，2026-12-05）；
//! k281 同族扩面 transform-origin（css-transforms-1 §transform-origin-property，
//! x/y 同 border box 基 + z `<length>` 第三分量，parsing/transform-origin-computed
//! 23 断言页仲裁）。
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
//! - prop ∈ { "perspective-origin", "transform-origin" }（k281 同族扩面）；
//! - display 非 inline/none（无盒不解析，同 used-size 门集口径）；
//! - 元素在 rect 表有盒（display:contents / 未布局回落）；
//! - 槽值含非 Px 叶（纯 px 对静态串化即 resolved，现役通过池零接触；
//!   transform-origin z 声明非 Px 叶同入 echo 门——静态路径无法解析）。
//!
//! 几何 = [`super::computed_style_cache::GEN_RECT_CACHE`] 代际 rect 表
//!（used-size/insets 同表同语义）；x 基 = border box 宽、y 基 = border box 高。
//! px 串化 [`super::computed_style::format_num`]（6 位有效数字 Chromium serialize
//! 口径）；负值不钳（origin 允许负偏移，上游页 -60px/-10px 锚）。
//! https://drafts.csswg.org/cssom-1/#resolved-value
//! https://drafts.csswg.org/css-transforms-2/#perspective-origin-property
//! https://drafts.csswg.org/css-transforms-1/#transform-origin-property

use zero_css_parser::values::{CalcContext, DisplayValue, LengthValue};
use zero_style_system::ComputedStyle;

use super::DomMutation;
use super::computed_style_cache::{gcs_viewport_dims, with_generation_rects_for_selector};

/// K280 face 判别字面（电池 FM 门 rodata 探针，`#[used]` 防链接裁除——k267/k268
/// 先例）。
#[used]
static K280_PERSPECTIVE_ORIGIN_BOX_FACE: &str = "ZW-K280-PERSPECTIVE-ORIGIN-BOX-FACE1";

/// K281 face 判别字面（transform-origin 同族 echo 扩面；同上 rodata 探针）。
#[used]
static K281_TRANSFORM_ORIGIN_BOX_FACE: &str = "ZW-K281-TRANSFORM-ORIGIN-BOX-FACE1";

/// K282 face 判别字面（动画 consult 串 origin 族盒解析升形；同上 rodata 探针）。
#[used]
static K282_ORIGIN_CONSULT_BOX_FACE: &str = "ZW-K282-ORIGIN-CONSULT-BOX-FACE1";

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
            resolved_perspective_origin_from_rect(rect, prop, style, vw, vh)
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
            resolved_perspective_origin_from_rect(rect, prop, style, vw, vh)
        },
    )
}

/// k282 臂 1 共用核：动画三咨询采纳串（%/calc 保形）槽位化 tmp 样式。门序：
/// consult 已答 → prop ∈ origin 族 → apply_advanced 单点槽位化（k281 文法单源
/// [`values::parse_transform_origin`]，edge-offset/CSS-wide 关键字/空串拒收）→
/// display 非 inline/none ∧ 槽值含非 Px 叶（纯 px 串对静态串化即 resolved，
/// consult 直通零漂移）。返 None = 咨询串原样回落（不劣化既有基线）。
/// https://drafts.csswg.org/css-transforms-1/#transform-origin-property
fn origin_consult_resolve_style(prop: &str, consult: Option<&str>, style: &ComputedStyle) -> Option<ComputedStyle> {
    let v = consult?;
    if !matches!(prop, "perspective-origin" | "transform-origin") {
        return None;
    }
    let mut tmp = style.clone();
    if !zero_style_system::property::apply_advanced::apply_advanced_property_value(&mut tmp, prop, v, None) {
        return None;
    }
    if !origin_prop_gate(prop, &tmp) {
        return None;
    }
    Some(tmp)
}

/// selector 通道动画 consult 串 origin 族盒解析升形（k282 臂 1）——cssa/waapi
/// keyframe 与 transition 采纳串是 %/calc 保形，而计算值百分比相对自身 border
/// box、Chromium gCS 全形解析 px；期望侧静态读经 K280/K281 echo 已是 px 形，
/// 动画产物需同口径盒解析。rect miss / 门拒回落原串（P2F-safe）。
/// https://drafts.csswg.org/cssom-1/#resolved-value
pub(crate) fn consult_origin_box_resolve_for_selector(
    sel: &str,
    prop: &str,
    consult: Option<String>,
    style: &ComputedStyle,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    mutations: impl FnOnce() -> Vec<DomMutation>,
) -> Option<String> {
    let Some(tmp) = origin_consult_resolve_style(prop, consult.as_deref(), style) else {
        return consult;
    };
    let (vw, vh) = gcs_viewport_dims();
    let resolved = with_generation_rects_for_selector(
        sel,
        html,
        drain_gen,
        style_version,
        mutations,
        |_doc, _styles, nid, rects| {
            let rect = *rects.get(&crate::hit_test::node_id_to_u64(nid))?;
            resolved_perspective_origin_from_rect(rect, prop, &tmp, vw, vh)
        },
    );
    Some(resolved.unwrap_or_else(|| consult.unwrap_or_default()))
}

/// handle 通道动画 consult 串 origin 族盒解析升形——createElement 产物走 s421
/// 视图槽 + rect 表（[`resolved_perspective_origin_for_handle`] 同咨询式）；
/// style=None（echo 预判 display 门外）原串直通零漂移。
#[allow(clippy::too_many_arguments)]
pub(crate) fn consult_origin_box_resolve_for_handle(
    handle: &str,
    prop: &str,
    consult: Option<String>,
    style: Option<&ComputedStyle>,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    view_gen: usize,
    applied: usize,
    pending: impl FnOnce() -> Vec<DomMutation>,
) -> Option<String> {
    let Some(st) = style else {
        return consult;
    };
    let Some(tmp) = origin_consult_resolve_style(prop, consult.as_deref(), st) else {
        return consult;
    };
    let (vw, vh) = gcs_viewport_dims();
    let resolved = super::computed_style_cache::with_pending_view_rects_for_handle(
        handle,
        html,
        drain_gen,
        style_version,
        view_gen,
        applied,
        pending,
        |_doc, _styles, nid, rects| {
            let rect = *rects.get(&crate::hit_test::node_id_to_u64(nid))?;
            resolved_perspective_origin_from_rect(rect, prop, &tmp, vw, vh)
        },
    );
    Some(resolved.unwrap_or_else(|| consult.unwrap_or_default()))
}

/// 共用门集（selector/handle 双通道同语义）：prop + display 非 inline/none +
/// 槽值含非 Px 叶（任一分量非 Px——纯 px（z 亦 Px/None）对静态串化即 resolved，
/// P2F-safe）。k281 扩 transform-origin 同族（x/y/z 三分量，z 文法仅 `<length>`）。
fn origin_prop_gate(prop: &str, style: &ComputedStyle) -> bool {
    if matches!(style.display, DisplayValue::Inline | DisplayValue::None) {
        return false;
    }
    match prop {
        "perspective-origin" => {
            !matches!(style.perspective_origin_x, LengthValue::Px(_))
                || !matches!(style.perspective_origin_y, LengthValue::Px(_))
        }
        "transform-origin" => {
            !matches!(style.transform_origin_x, LengthValue::Px(_))
                || !matches!(style.transform_origin_y, LengthValue::Px(_))
                || style
                    .transform_origin_z
                    .as_ref()
                    .is_some_and(|z| !matches!(z, LengthValue::Px(_)))
        }
        _ => false,
    }
}

/// 布局落位 rect → box 解析 px 对（x 基 = border box 宽、y 基 = border box 高）。
/// 任一轴求值 None 回落 None（静态串化零漂移）。transform-origin 有 z 声明时
/// 追加第三分量（`<length>` 无盒基——font 相对/calc 按元素字号求值；z 求值
/// None 同样整体回落）。
fn resolved_perspective_origin_from_rect(
    rect: (f32, f32, f32, f32),
    prop: &str,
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
    let (xv, yv) = if prop == "transform-origin" {
        (&style.transform_origin_x, &style.transform_origin_y)
    } else {
        (&style.perspective_origin_x, &style.perspective_origin_y)
    };
    let x = resolve_origin_axis(xv, f64::from(w), font_px, vw, vh)?;
    let y = resolve_origin_axis(yv, f64::from(h), font_px, vw, vh)?;
    let mut out = format!(
        "{} {}",
        super::computed_style::format_num(x, "px"),
        super::computed_style::format_num(y, "px")
    );
    if prop == "transform-origin"
        && let Some(zv) = &style.transform_origin_z
    {
        let z = resolve_origin_z(zv, font_px, vw, vh)?;
        out.push(' ');
        out.push_str(&super::computed_style::format_num(z, "px"));
    }
    Some(out)
}

/// z 分量求值：Px 直出；% 文法不产（防御回落 None）；calc 无盒基（parent_length
/// 不设——z 文法拒 % 叶，求值不触轴基）；其余单位叶（Em/Rem 等）`resolve_length`
/// 统一求值。
fn resolve_origin_z(v: &LengthValue, font_px: f64, vw: f64, vh: f64) -> Option<f64> {
    match v {
        LengthValue::Px(p) => Some(*p),
        LengthValue::Percentage(_) => None,
        LengthValue::Calc(expr) => {
            let ctx = CalcContext {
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
            resolved_perspective_origin_from_rect((0.0, 0.0, 200.0, 300.0), "perspective-origin", &s, 1280.0, 800.0),
            Some("20px 150px".to_string())
        );
        let s = style_with(LengthValue::Percentage(100.0), LengthValue::Percentage(100.0));
        assert_eq!(
            resolved_perspective_origin_from_rect((0.0, 0.0, 200.0, 300.0), "perspective-origin", &s, 1280.0, 800.0),
            Some("200px 300px".to_string()),
            "bottom right 槽形 = 100% 100%"
        );
    }

    #[test]
    fn mixed_px_percentage_pair_resolves_only_missing_axis() {
        // 20% 30px 混合对：x 按宽解析、y Px 直出。
        let s = style_with(LengthValue::Percentage(20.0), LengthValue::Px(30.0));
        assert_eq!(
            resolved_perspective_origin_from_rect((0.0, 0.0, 200.0, 300.0), "perspective-origin", &s, 1280.0, 800.0),
            Some("40px 30px".to_string())
        );
    }

    #[test]
    fn negative_values_not_clamped() {
        // 负偏移合法（上游页 right 30% top -60px → 140px -60px 锚）。
        let s = style_with(LengthValue::Percentage(70.0), LengthValue::Px(-60.0));
        assert_eq!(
            resolved_perspective_origin_from_rect((0.0, 0.0, 200.0, 300.0), "perspective-origin", &s, 1280.0, 800.0),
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
            resolved_perspective_origin_from_rect((0.0, 0.0, 200.0, 300.0), "perspective-origin", &s, 1280.0, 800.0),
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
        // k281：transform-origin 槽默认纯 px 对（50% 50% 是 %——非本 prop 槽位）；
        // style_with 只置 perspective 槽，transform 槽保持默认 %——门按槽位判定
        // （prop ∈ 门集但槽全 Px 才排除；此处 transform 槽默认 50% 50% 非 Px →
        // 入门。改用纯 px transform 槽形断言排除面，见下方 k281 门测）。
        let mut to = ComputedStyle::default();
        to.display = DisplayValue::Block;
        assert!(origin_prop_gate("transform-origin", &to), "默认 50% 50% 槽入 echo 门");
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
            resolved_perspective_origin_from_rect((0.0, 0.0, f32::NAN, 300.0), "perspective-origin", &s, 1280.0, 800.0),
            None,
            "非有限 rect 回落静态串化"
        );
    }

    // ── k281：transform-origin 同族门集与 z 分量串化 ──

    fn transform_style(x: LengthValue, y: LengthValue, z: Option<LengthValue>) -> ComputedStyle {
        let mut s = ComputedStyle::default();
        s.transform_origin_x = x;
        s.transform_origin_y = y;
        s.transform_origin_z = z;
        s.display = DisplayValue::Block;
        s
    }

    #[test]
    fn transform_origin_gate_slot_forms() {
        // 默认槽（50% 50%，z None）入门；纯 px 对+z None 排除（静态即 resolved）。
        // ComputedStyle::default() display = Inline（无盒门集排除形）——显式 Block。
        let mut dflt = ComputedStyle::default();
        dflt.display = DisplayValue::Block;
        assert!(origin_prop_gate("transform-origin", &dflt));
        let mut px = transform_style(LengthValue::Px(20.0), LengthValue::Px(150.0), None);
        px.display = DisplayValue::Block;
        assert!(!origin_prop_gate("transform-origin", &px), "纯 px 对+z None 排除");
        // 纯 px 对 + z Px 亦排除（静态串化含 z 即 resolved——k281 序列化追加）。
        let pxz = transform_style(
            LengthValue::Px(20.0),
            LengthValue::Px(150.0),
            Some(LengthValue::Px(5.0)),
        );
        assert!(!origin_prop_gate("transform-origin", &pxz), "纯 px 三分量排除");
        // z 非 Px（calc/em）入门。
        let zcalc = transform_style(
            LengthValue::Px(20.0),
            LengthValue::Px(150.0),
            Some(LengthValue::Em(0.5)),
        );
        assert!(origin_prop_gate("transform-origin", &zcalc), "z 非静态可解析形入门");
        assert!(!origin_prop_gate("other-prop", &px), "非门集 prop 不入");
    }

    #[test]
    fn transform_origin_box_resolution_with_z() {
        // 200×300 盒（上游官方页锚）：10% → 20px/150px；bottom right → 200px 300px；
        // z 恒第三分量（-1px bottom 5px → "-1px 300px 5px"）。
        let s = transform_style(LengthValue::Percentage(10.0), LengthValue::Percentage(50.0), None);
        assert_eq!(
            resolved_perspective_origin_from_rect((0.0, 0.0, 200.0, 300.0), "transform-origin", &s, 1280.0, 800.0),
            Some("20px 150px".to_string())
        );
        let z = transform_style(
            LengthValue::Px(-1.0),
            LengthValue::Percentage(100.0),
            Some(LengthValue::Px(5.0)),
        );
        assert_eq!(
            resolved_perspective_origin_from_rect((0.0, 0.0, 200.0, 300.0), "transform-origin", &z, 1280.0, 800.0),
            Some("-1px 300px 5px".to_string())
        );
        // z calc-em 按元素 font-size（40px 锚：10px − 0.5em = −10px）。
        let em_leaf = LengthValue::Calc(Box::new(zero_css_parser::values::CalcExpr::BinaryOp(
            Box::new(zero_css_parser::values::CalcExpr::Length(LengthValue::Px(10.0))),
            zero_css_parser::values::CalcOp::Subtract,
            Box::new(zero_css_parser::values::CalcExpr::Length(LengthValue::Em(0.5))),
        )));
        let mut zc = transform_style(
            LengthValue::Percentage(50.0),
            LengthValue::Percentage(50.0),
            Some(em_leaf),
        );
        zc.font_size = LengthValue::Px(40.0);
        assert_eq!(
            resolved_perspective_origin_from_rect((0.0, 0.0, 200.0, 300.0), "transform-origin", &zc, 1280.0, 800.0),
            Some("100px 150px -10px".to_string())
        );
        // y 轴 calc 按盒高基（20% 30px 同族混合对——x 宽基/y 高基）。
        let mixed = transform_style(LengthValue::Percentage(20.0), LengthValue::Px(30.0), None);
        assert_eq!(
            resolved_perspective_origin_from_rect((0.0, 0.0, 200.0, 300.0), "transform-origin", &mixed, 1280.0, 800.0),
            Some("40px 30px".to_string())
        );
    }

    #[test]
    fn face_marker_present() {
        // FM 门 rodata 探针（bin 指纹门 gen/b0 双臂判据）。
        assert!(K280_PERSPECTIVE_ORIGIN_BOX_FACE.starts_with("ZW-K280-"));
        assert!(K281_TRANSFORM_ORIGIN_BOX_FACE.starts_with("ZW-K281-"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 刀 k282 钉：consult 槽位化核门序——prop 域外 None（直通）/ 文法域外
    /// 关键字 None / 纯 px consult None（静态串化即 resolved，零漂移）/
    /// display:none None（无盒不解析）/ 混合形槽位化 Some 且槽值已写入。
    #[test]
    fn test_k282_origin_consult_gate() {
        let mut style = ComputedStyle::default();
        style.display = DisplayValue::Block;
        assert!(origin_consult_resolve_style("width", Some("50% 50%"), &style).is_none());
        assert!(origin_consult_resolve_style("transform-origin", Some("initial"), &style).is_none());
        assert!(origin_consult_resolve_style("transform-origin", Some("25px 25px"), &style).is_none());
        assert!(origin_consult_resolve_style("perspective-origin", Some("0px 0px"), &style).is_none());
        let mut hidden = ComputedStyle::default();
        hidden.display = DisplayValue::None;
        assert!(origin_consult_resolve_style("transform-origin", Some("50% 50%"), &hidden).is_none());
        let tmp = origin_consult_resolve_style("transform-origin", Some("35% calc(35% + 30px)"), &style)
            .expect("混合形应槽位化");
        assert!(matches!(tmp.transform_origin_x, LengthValue::Percentage(_)));
        let tmp2 =
            origin_consult_resolve_style("transform-origin", Some("top left"), &style).expect("关键字端点应槽位化");
        assert!(matches!(tmp2.transform_origin_x, LengthValue::Percentage(_)));
    }
}
