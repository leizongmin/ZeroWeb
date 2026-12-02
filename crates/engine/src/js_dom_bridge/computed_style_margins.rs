//! gCS margin 族 resolved-value echo——刀 CSSOM-MARGIN-USEDECHO（k237）。
//!
//! CSSOM-1 §resolved value：margin 四属性的 resolved value = used value（布局
//! 解析后的 px）。converter 对 margin 的 calc 只保留百分比部分（P% ± Npx →
//! Percent），min()/max()/clamp() 含 % 数学函数形整体塌 0（converter
//! `extract_calc_percentage` 对数学函数返 None → length(0)）——computed 串化
//! 保留函数形（`min(20px, 10%)`），real browser resolved 返 used px（Chromium
//! oracle：`minmax-length-percent-serialize` used 桶 12F 驱动）。
//!
//! v1 刀域（P2F-safe 面）：computed 值为 Calc（compute_styles 已把无 % calc
//! 解析为 Px，存续 Calc 必含 % 叶——恰为数学函数/混合 calc 域）；纯 Px/%/auto
//! 维持 computed 静态串化零漂移。块流语境门：非 inline/none、非 abspos/fixed、
//! 父非 flex/grid（flex item margin 求值语境不同，layout 塌 0 面未修，echo 不
//! 抢跑——渲染一致性优先）、父 border/padding 全 Px（% padding 递归解析挂 v2）。
//! used 值 = 数学函数全式按包含块（父 content 宽）求值——与 layout 期
//! `apply_calc_margin_adjustments` 求值公式同源（同 parent_length 基），渲染与
//! 读面一致。
//!
//! margin-% 基准：四属性一律相对包含块 **inline size**（CSS2 §8.3 margin %），
//! 故 left/top/bottom/right 统一用父 content 宽求值。
//! https://drafts.csswg.org/cssom-1/#resolved-values
//! https://drafts.csswg.org/css2/#margin-properties

use std::collections::HashMap;

use zero_css_parser::values::{CalcContext, CalcExpr};
use zero_css_parser::values::{DisplayValue, LengthValue, PositionValue};
use zero_dom::{Document, NodeId};
use zero_style_system::ComputedStyle;

use super::DomMutation;
use super::computed_style::format_num;
use super::computed_style_cache::{gcs_viewport_dims, with_generation_rects_for_selector};

/// 电池 FACE-MARKER（k237 margin used echo 刀：b0 剥 face 0 命中/b1 命中；
/// ASCII 代码字面——FACE-MARKER 必须代码字面 ASCII 教训）。
#[used]
static K237_MARGIN_USEDECHO_MARKER: &str = "K237M margin-used-echo";

/// selector 通道 gCS margin 族 resolved-value echo。
///
/// 门集（miss 返 None 回落 computed 静态串化零漂移）：
/// - prop ∈ margin 四属性；computed 值为 Calc（含 % 叶域）或纯 Percentage
///   （css-values-4 % 长度即 calc 树单叶——纯 % 臂与数学函数形同通道求值，
///   消除表达式/参照半迁移不对称：b0 双方静态 "%" 恒等假绿，一侧转 used px
///   后恒等断裂＝minmax-percentage-computed P2F 形）；
/// - display 非 inline/none；position 非 absolute/fixed（脱流 margin 求值语境
///   不同——abspos margin 语义属 abspos sizing 域）；
/// - 父存在、非 flex/grid/inline、父 border/padding 全 Px、父 rect 在表。
///
/// 命中：`eval_calc_with_context(expr, parent_length = 父 content 宽)` → px 串。
pub(crate) fn resolved_margin_for_selector(
    sel: &str,
    prop: &str,
    style: &ComputedStyle,
    html: &str,
    drain_gen: usize,
    style_version: usize,
    mutations: impl FnOnce() -> Vec<DomMutation>,
) -> Option<String> {
    let expr = margin_prop_gate(prop, style)?;
    if !margin_elem_gate(style) {
        return None;
    }
    let (vw, vh) = gcs_viewport_dims();
    with_generation_rects_for_selector(
        sel,
        html,
        drain_gen,
        style_version,
        mutations,
        |doc, styles, nid, rects| resolved_margin_from_rects(&expr, style, doc, styles, nid, &rects, vw, vh),
    )
}

/// 门集（prop 分派 + Calc/纯 Percentage 形）；命中返该 margin 槽的求值树
///（Calc 克隆 / % 单叶构造——css-values-4 % 长度即 calc 单叶，同一求值通道）。
fn margin_prop_gate(prop: &str, style: &ComputedStyle) -> Option<CalcExpr> {
    let value = match prop {
        "margin-top" => &style.margin_top,
        "margin-right" => &style.margin_right,
        "margin-bottom" => &style.margin_bottom,
        "margin-left" => &style.margin_left,
        _ => return None,
    };
    match value {
        LengthValue::Calc(expr) => Some((**expr).clone()),
        LengthValue::Percentage(p) => Some(CalcExpr::Length(LengthValue::Percentage(*p))),
        _ => None,
    }
}

/// 元素语境门（[`resolved_margin_for_selector`] 门集的 display/position 臂）：
/// inline/none 无可读 used 值；contents 不生成盒（css-display-3
/// §valdef-display-contents），resolved 维持 computed——本页
/// display-contents-computed-style 电池仲裁：25% 不许走 used px；abspos/fixed
/// 脱流 margin 语境属 abspos sizing 域。
fn margin_elem_gate(style: &ComputedStyle) -> bool {
    !matches!(
        style.display,
        DisplayValue::Inline | DisplayValue::None | DisplayValue::Contents
    ) && !matches!(style.position, PositionValue::Absolute | PositionValue::Fixed)
}

/// 块流语境门 + 父 content 宽求值（[`resolved_margin_for_selector`] 几何臂）。
fn resolved_margin_from_rects(
    expr: &CalcExpr,
    style: &ComputedStyle,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    nid: NodeId,
    rects: &HashMap<u64, (f32, f32, f32, f32)>,
    vw: f64,
    vh: f64,
) -> Option<String> {
    let parent_id = doc.parent_node(nid)?;
    let parent = styles.get(&parent_id)?;
    if matches!(parent.display, DisplayValue::None) {
        return None;
    }
    // flex/grid item margin 求值语境不同（layout 塌 0 面未修，echo 不抢跑）；
    // inline 父 content 盒无块流语义。
    if matches!(
        parent.display,
        DisplayValue::Flex
            | DisplayValue::InlineFlex
            | DisplayValue::Grid
            | DisplayValue::InlineGrid
            | DisplayValue::Inline
    ) {
        return None;
    }
    // 父 border/padding 全 Px（% padding 需递归祖父基，v2 census 批）；border
    // 按 used 口径——style none/hidden 宽 0（ComputedStyle 默认 medium 3px 宽
    // 不可直接减，CB 宽差 6px 实证），与 computed_style_insets::border_px 同门。
    let px_of = |v: &LengthValue| -> Option<f32> {
        match v {
            LengthValue::Px(p) => Some(*p as f32),
            _ => None,
        }
    };
    let border_px = |wv: &LengthValue, sv: &zero_style_system::BorderStyleValue| -> Option<f32> {
        match sv {
            zero_style_system::BorderStyleValue::None | zero_style_system::BorderStyleValue::Hidden => Some(0.0),
            _ => px_of(wv),
        }
    };
    let bl = border_px(&parent.border_left_width, &parent.border_left_style)?;
    let br = border_px(&parent.border_right_width, &parent.border_right_style)?;
    let pl = px_of(&parent.padding_left)?;
    let pr = px_of(&parent.padding_right)?;
    let (_, _, pw, _) = *rects.get(&crate::hit_test::node_id_to_u64(parent_id))?;
    // rect = border box；content 宽 = border box − 两侧 border − 两侧 padding。
    let content_width = pw - bl - br - pl - pr;
    if !(content_width.is_finite()) {
        return None;
    }
    let font_size_px = zero_style_system::computed::resolve_length(
        &style.font_size,
        zero_style_system::computed::ROOT_FONT_SIZE,
        Some(vw),
        Some(vh),
    );
    // 求值基与 layout 期 apply_calc_margin_adjustments 同源（同 parent_length
    // 基），渲染与读面一致。
    let ctx = CalcContext {
        parent_length: Some(f64::from(content_width)),
        font_size: Some(font_size_px),
        root_font_size: Some(zero_style_system::computed::ROOT_FONT_SIZE),
        viewport_width: Some(vw),
        viewport_height: Some(vh),
        ..Default::default()
    };
    let used = zero_css_parser::values::eval_calc_with_context(expr, &ctx)?;
    Some(format_num(used, "px"))
}

/// 门集钉测（k237 v1.1 纯 % 臂——P2F 半迁移不对称根因：表达式侧迁移 used px
/// 而参照侧纯 % 留静态串化；本臂使两侧同通道。几何求值全路径由电池
/// minmax-percentage-computed 页键级账作行为仲裁件）。
#[cfg(test)]
mod k237_margin_gate_tests {
    use super::*;

    fn style_with(v: LengthValue) -> ComputedStyle {
        let mut s = ComputedStyle::default();
        s.margin_left = v;
        s
    }

    #[test]
    fn plain_percentage_enters_eval_channel() {
        // 纯 % margin 与数学函数形同通道（P2F 对侧补齐）。
        let e = margin_prop_gate("margin-left", &style_with(LengthValue::Percentage(1.0)));
        assert_eq!(
            e,
            Some(CalcExpr::Length(LengthValue::Percentage(1.0))),
            "plain % margin 应入 used 求值通道"
        );
    }

    #[test]
    fn calc_and_non_margin_gates_hold() {
        // Calc 形克隆放行；Px/auto 不入（静态串化零漂移）；非 margin prop 不入。
        let calc = LengthValue::Calc(Box::new(CalcExpr::Length(LengthValue::Percentage(10.0))));
        assert!(margin_prop_gate("margin-left", &style_with(calc)).is_some());
        assert!(margin_prop_gate("margin-left", &style_with(LengthValue::Px(5.0))).is_none());
        assert!(margin_prop_gate("width", &style_with(LengthValue::Percentage(1.0))).is_none());
    }

    #[test]
    fn contents_element_keeps_computed_not_used() {
        // display:contents 无盒，resolved 维持 computed——display-contents-
        // computed-style 电池页仲裁形（v1.1 gen2 P2F 回归钉）；inline/none/
        // abspos 同门排除，block 放行。
        let mut s = style_with(LengthValue::Percentage(0.25));
        s.display = DisplayValue::Contents;
        assert!(!margin_elem_gate(&s), "display:contents 不得入 used echo");
        let mut ok = style_with(LengthValue::Percentage(0.25));
        ok.display = DisplayValue::Block;
        assert!(margin_elem_gate(&ok), "block 元素走 used echo");
        ok.display = DisplayValue::Inline;
        assert!(!margin_elem_gate(&ok));
        ok.display = DisplayValue::None;
        assert!(!margin_elem_gate(&ok));
        ok.display = DisplayValue::Block;
        ok.position = PositionValue::Absolute;
        assert!(!margin_elem_gate(&ok));
    }
}
