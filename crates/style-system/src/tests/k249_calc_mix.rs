//! k249：calc-mix() tree-counting 权重叶钉面（CSS Values 5 §calc-mix）。
//!
//! css-parser `eval_weight_expr` 增 [`CalcContext`] 参数＋TreeCounting 臂
//! ——`calc-mix(1 calc(50% * sibling-index()), 3 50%)` 形权重树随兄弟真值
//! 求值（此前 fail-closed None → 整 mix None → scale 槽 none）。
//!
//! 首轮电池 P2F=12 红线收窄课（钉测 s1 锁死）：text-indent apply 期 **不**
//! 折叠 mix 树 px——引擎 gCS 对 mix 树已产 canonical 零权重 % 形（`0%`、
//! `calc(0% + 10px)`），页期望即该形；apply 层 px 化（`10px`/`0px`）反而
//! 偏离。apply 臂 eval 失败/不折叠时须存原值＋return true（折叠落空即丢
//! 声明的近失已由 s1 反向钉永久看守）。
//!
//! driving: wptfyi-css k249（css-values calc-mix sibling-weight 4 键 F2P）。

use crate::ComputedStyle;
use zero_css_parser::values::{LengthValue, TransformFunction};
use zero_dom::parse_html;

/// 单子形：#t 为 div 唯一元素子 → sibling-index()=1、sibling-count()=1。
fn compute_decls_sole_child(decls: &str) -> ComputedStyle {
    let html = r#"<html><head></head><body><div><p id="t"></p></div></body></html>"#;
    let doc = parse_html(html);
    let stylesheets = vec![zero_css_parser::Parser::parse_stylesheet(&format!("#t {{ {decls} }}"))];
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &stylesheets);
    let t = doc.query_selector(doc.root(), "#t").expect("#t");
    styles.get(&t).expect("style").clone()
}

/// 双子形：#t 为 div 第 2 个元素子 → sibling-index()=2（k245 同款）。
fn compute_decls_second_child(decls: &str) -> ComputedStyle {
    let html = r#"<html><head></head><body><div><div></div><p id="t"></p></div></body></html>"#;
    let doc = parse_html(html);
    let stylesheets = vec![zero_css_parser::Parser::parse_stylesheet(&format!("#t {{ {decls} }}"))];
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &stylesheets);
    let t = doc.query_selector(doc.root(), "#t").expect("#t");
    styles.get(&t).expect("style").clone()
}

/// s1：零权重 mix 树 text-indent apply 期保形不折叠（页 `calc(10px +
/// calc-mix(1% 0%, 3px 0%))` 期望 `calc(0% + 10px)`——canonical 折叠归引擎
/// 序列化层；apply 层存原 Calc 树）。
#[test]
fn s1_zero_weight_mix_tree_kept_raw_at_apply() {
    let s = compute_decls_sole_child("text-indent: calc(10px + calc-mix(1% 0%, 3px 0%));");
    assert!(
        matches!(s.text_indent.length, LengthValue::Calc(_)),
        "零权重 mix 树 apply 期应保 Calc 原树（引擎 canonical 层折叠），got {:?}",
        s.text_indent.length
    );
}

/// s2：tree-counting 权重叶随兄弟真值（calc-mix-computed 页键③形）——
/// index=1 → 权重 `calc(50%·1)`=50＋50% → Σ=100 → (1·50 + 3·50)/100 = 2。
#[test]
fn s2_sibling_weight_eval_sole_child() {
    let s = compute_decls_sole_child("scale: calc-mix(1 calc(50% * sibling-index()), 3 50%);");
    assert!(
        matches!(s.individual_scale, Some(TransformFunction::Scale(n, Some(sy))) if n == 2.0 && sy == 2.0),
        "scale 应 2（sibling 权重 50/50），got {:?}",
        s.individual_scale
    );
}

/// s2b：兄弟真值进分母 max(Σ,100) 门——index=2 → 权重 100＋50 → Σ=150>
/// 100 归一 → (1·100 + 3·50)/150 = 5/3。
#[test]
fn s2b_sibling_weight_denominator_normalizes_over_100() {
    let s = compute_decls_second_child("scale: calc-mix(1 calc(50% * sibling-index()), 3 50%);");
    assert!(
        matches!(s.individual_scale, Some(TransformFunction::Scale(n, Some(sy))) if (n - 5.0 / 3.0).abs() < 1e-9 && (sy - 5.0 / 3.0).abs() < 1e-9),
        "scale 应 5/3（Σ=150 归一），got {:?}",
        s.individual_scale
    );
}

/// s3：Σ>100% 缺失权重零填充＋归一（serialize 页 `1 75%, 3 75%, 5, 7`
/// 行形）——fill = max(0, 100−150)/2 = 0 → (75 + 225 + 0 + 0)/150 = 2
///（eval_mix 既有算术管线级回归钉）。
#[test]
fn s3_over_100_weights_missing_fill_zero() {
    let s = compute_decls_sole_child("scale: calc-mix(1 75%, 3 75%, 5, 7);");
    assert!(
        matches!(s.individual_scale, Some(TransformFunction::Scale(n, Some(sy))) if n == 2.0 && sy == 2.0),
        "scale 应 2（Σ=150 归一＋缺失项 0 填充），got {:?}",
        s.individual_scale
    );
}

/// s4：% 项树 text-indent apply 期保 Calc（页键⑦形——`10%` 项依赖父宽）。
#[test]
fn s4_percent_item_tree_kept_calc() {
    let s = compute_decls_sole_child("text-indent: calc(10px + calc-mix(10% * sibling-index() 50%, 30% 50%));");
    assert!(
        matches!(s.text_indent.length, LengthValue::Calc(_)),
        "% 项 mix 树应保留 Calc 原样，got {:?}",
        s.text_indent.length
    );
}

/// s5：invalid 页文法门回归钉——项族混型（length×number）与 px 权重树
///（字面权重文法 `<percentage [0,100]>`）仍整声明拒收，scale 槽 None。
#[test]
fn s5_invalid_grammar_forms_still_rejected() {
    let s = compute_decls_sole_child("scale: calc-mix(1px 50%, 3 50%);");
    assert!(
        s.individual_scale.is_none(),
        "项族混型应拒收，got {:?}",
        s.individual_scale
    );
    let s = compute_decls_sole_child("scale: calc-mix(1 50px, 3 50%);");
    assert!(
        s.individual_scale.is_none(),
        "px 权重应拒收（权重文法限 % 族），got {:?}",
        s.individual_scale
    );
}
