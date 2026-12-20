//! 刀 k231：intrinsic 语境关键字贡献真值钉（css-sizing-3 §5.2＋css-sizing-4 §5.2
//! sizing-values + csswg #10721/#11006）。
//! driving: keyword-sizes-for-intrinsic-contributions 16F 五根因——
//! F1 stretch 误作 real length（cap/贡献 0）；F2 min walk width:max-content 按
//! min-content 测；F3 R5044 max-width:max-content cap 误用 min-content 值；
//! F4 bare fit-content floor/cap 未按 walk 基分域；F5 min-width:max-content 地板丢失。
//! 模型：MinContent/MaxContent＝定尺寸（双 walk 同值），FitContent(bare)/Stretch
//! ＝auto-like（W_max walk max-content / W_min walk min-content，父 shrink-to-fit
//! 公式合成 fit-content(avail)），min/max 槽 stretch＝中性。
//! 复刻页口径：.test float margin5/border3/padding2（offset frame 10）＋Ahem
//! "XXX XXX"（min-content 60 / max-content 140）＋wrapper width 0/100/200
//!（float 可用宽 0/80/180）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use std::sync::Arc;
use zero_dom::NodeKind;
use zero_style_system::StyleSystem;

fn find_id<'a>(doc: &zero_dom::Document, root: &'a LayoutBox, id: &str) -> Option<&'a LayoutBox> {
    let mut stack: Vec<&LayoutBox> = vec![root];
    while let Some(b) = stack.pop() {
        let hit = b
            .node_id
            .and_then(|nid| doc.get(nid))
            .map(|n| {
                matches!(
                    &n.kind,
                    NodeKind::Element(e) if e.get_attribute("id").as_deref() == Some(id)
                )
            })
            .unwrap_or(false);
        if hit {
            return Some(b);
        }
        stack.extend(&b.children);
    }
    None
}

fn layout(body: &str) -> (zero_dom::Document, LayoutBox) {
    let html = format!("<!DOCTYPE html>\n<body>{body}</body>");
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    (doc, Arc::try_unwrap(result.root).unwrap_or_else(|arc| (*arc).clone()))
}

/// 复刻页面 .test 形：float + margin5 + border3 + padding2 + Ahem 20px/1 单子 div。
/// `expected` = data-expected-width（offsetWidth 口径 = laid border-box）。
fn assert_float_width(child_css: &str, wrapper_w: u32, expected: f32, label: &str) {
    let html = format!(
        r#"<div style="width:{wrapper_w}px"><div id="t" style="float:left;margin:5px;border:3px solid;padding:2px;font:20px/1 Ahem"><div style="{child_css}">XXX XXX</div></div></div>"#
    );
    let (doc, root) = layout(&html);
    let got = find_id(&doc, &root, "t").map(|b| b.width).unwrap_or(f32::NAN);
    assert!(
        (got - expected).abs() < 0.5,
        "{label}: expected {expected} got {got} (wrapper {wrapper_w}px, child `{child_css}`)"
    );
}

/// F1（css-sizing-4 §5.2）：stretch 非 real length——preferred 槽贡献 auto-like
///（.test 4/8/12：0/80/180 可用宽 → 70/90/150），min/max 槽中性（.test 16/28 形）。
/// 旧 resolve_length(Stretch)→0 使全槽贡献/截断 0（got 10）。
#[test]
fn k231_stretch_not_real_length() {
    assert_float_width("width:stretch", 0, 70.0, "F1 width:stretch w0");
    assert_float_width("width:stretch", 100, 90.0, "F1 width:stretch w100");
    assert_float_width("width:stretch", 200, 150.0, "F1 width:stretch w200");
    // min/max 槽 stretch 中性：width:0px + min-width:stretch 贡献 0；width:200px +
    // max-width:stretch 不截断（child 200 保持）。
    assert_float_width("width:0px;min-width:stretch", 0, 10.0, "F1 min-width:stretch neutral");
    assert_float_width(
        "width:200px;max-width:stretch",
        0,
        210.0,
        "F1 max-width:stretch neutral",
    );
    assert_float_width(
        "width:200px;max-width:stretch",
        200,
        210.0,
        "F1 max-width:stretch neutral w200",
    );
}

/// F2（css-sizing-3 §5.2）：width:max-content 定尺寸双 walk——父 min-content 测量
/// 同取 140（.test 3/7：窄 wrapper 不被可用宽夹）。
#[test]
fn k231_width_max_content_fixed_both_walks() {
    assert_float_width("width:max-content", 0, 150.0, "F2 width:max-content w0");
    assert_float_width("width:max-content", 100, 150.0, "F2 width:max-content w100");
    assert_float_width("width:max-content", 200, 150.0, "F2 width:max-content w200");
}

/// F4（css-sizing-4 §5.2 + #10721）：bare fit-content floor/cap 按 walk 基分域——
/// min-width:fit-content（width:0px）地板 max walk 140 / min walk 60；max-width:
/// fit-content（width:200px）cap max walk 140 / min walk 60——父 shrink-to-fit 公式
/// 合成 fit-content(avail)（.test 14/18/26/30：70/90/150）。
#[test]
fn k231_fit_content_walk_basis_split() {
    assert_float_width(
        "width:0px;min-width:fit-content",
        0,
        70.0,
        "F4 min-width:fit-content w0",
    );
    assert_float_width(
        "width:0px;min-width:fit-content",
        100,
        90.0,
        "F4 min-width:fit-content w100",
    );
    assert_float_width(
        "width:200px;max-width:fit-content",
        0,
        70.0,
        "F4 max-width:fit-content w0",
    );
    assert_float_width(
        "width:200px;max-width:fit-content",
        100,
        90.0,
        "F4 max-width:fit-content w100",
    );
    assert_float_width(
        "width:200px;max-width:fit-content",
        200,
        150.0,
        "F4 max-width:fit-content w200",
    );
}

/// F3＋F5（css-sizing-3 §5.2）：max-content 关键字槽定值——max-width:max-content
/// cap 内容 max（.test 27/31）；min-width:max-content 地板内容 max（.test 15/19）。
/// 双槽全 wrapper 150（child 定值 140）。
#[test]
fn k231_max_content_slots_fixed_value() {
    assert_float_width(
        "width:0px;min-width:max-content",
        0,
        150.0,
        "F5 min-width:max-content w0",
    );
    assert_float_width(
        "width:0px;min-width:max-content",
        100,
        150.0,
        "F5 min-width:max-content w100",
    );
    assert_float_width(
        "width:200px;max-width:max-content",
        0,
        150.0,
        "F3 max-width:max-content w0",
    );
    assert_float_width(
        "width:200px;max-width:max-content",
        100,
        150.0,
        "F3 max-width:max-content w100",
    );
    assert_float_width(
        "width:200px;max-width:max-content",
        200,
        150.0,
        "F3 max-width:max-content w200",
    );
}

/// 绿守卫（修前已绿形）：width:min-content / fit-content 定值与 auto-like、
/// min/max 槽 min-content 关键字、width:0px 裸形——R5044/R5507/k203 旧域零回退。
#[test]
fn k231_green_guards() {
    assert_float_width("width:min-content", 0, 70.0, "G width:min-content w0");
    assert_float_width("width:min-content", 100, 70.0, "G width:min-content w100");
    assert_float_width("width:min-content", 200, 70.0, "G width:min-content w200");
    assert_float_width("width:fit-content", 0, 70.0, "G width:fit-content w0");
    assert_float_width("width:fit-content", 100, 90.0, "G width:fit-content w100");
    assert_float_width("width:fit-content", 200, 150.0, "G width:fit-content w200");
    assert_float_width("width:0px;min-width:min-content", 200, 70.0, "G min-width:min-content");
    assert_float_width(
        "width:200px;max-width:min-content",
        100,
        70.0,
        "G max-width:min-content",
    );
    // 无关键字定宽/裸 0：float shrink 基线形（R5368 定宽替换域）。
    assert_float_width("width:60px", 0, 70.0, "G definite width 60");
    assert_float_width("", 200, 150.0, "G auto child max-content");
}

/// 页面矩阵全 36 案断言（三槽 × 三 wrapper × 四关键字——含上述针脚，作整表回归锚）。
#[test]
fn k231_full_matrix_36_cases() {
    let cases: &[(&str, &str, [u32; 3])] = &[
        ("width:min-content", "width:min-content", [70, 70, 70]),
        ("width:fit-content", "width:fit-content", [70, 90, 150]),
        ("width:max-content", "width:max-content", [150, 150, 150]),
        ("width:stretch", "width:stretch", [70, 90, 150]),
        ("min-width:min-content", "width:0px;min-width:min-content", [70, 70, 70]),
        (
            "min-width:fit-content",
            "width:0px;min-width:fit-content",
            [70, 90, 150],
        ),
        (
            "min-width:max-content",
            "width:0px;min-width:max-content",
            [150, 150, 150],
        ),
        ("min-width:stretch", "width:0px;min-width:stretch", [10, 10, 10]),
        (
            "max-width:min-content",
            "width:200px;max-width:min-content",
            [70, 70, 70],
        ),
        (
            "max-width:fit-content",
            "width:200px;max-width:fit-content",
            [70, 90, 150],
        ),
        (
            "max-width:max-content",
            "width:200px;max-width:max-content",
            [150, 150, 150],
        ),
        ("max-width:stretch", "width:200px;max-width:stretch", [210, 210, 210]),
    ];
    for (label, css, exp) in cases {
        for (i, w) in [0u32, 100, 200].iter().enumerate() {
            assert_float_width(css, *w, exp[i] as f32, &format!("matrix {label} w={w}"));
        }
    }
}
