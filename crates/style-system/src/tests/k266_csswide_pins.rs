//! k266（css-variables-1 §2/§2.2 ＋ css-variables-2 §defining-variables）：
//! CSS-wide 关键字作为 custom property 值——gather 步骤 2.5 语义钉。
//!
//! 语料锚：variable-css-wide-keywords.html 27F／variable-css-wide-keywords-after-substitution.html 6F
//! ——刀前关键字按 raw token 落表（gCS 回显原文、var() 替换产物落属性文法
//! IACVT），inherit 初值兜底被自身 raw 关键字覆盖。
//! <https://drafts.csswg.org/css-variables-1/#guaranteed-invalid>
//! <https://drafts.csswg.org/css-variables-2/#defining-variables>

use super::super::*;
use zero_css_parser::Parser as CssParser;

/// 两级 DOM（body 带 base 声明＋p 被测元素），返回 (body 表, p 表)。
fn two_level(base_style: &str, child_style: &str) -> (ComputedStyle, ComputedStyle) {
    let html = format!(r#"<html><head></head><body style="{base_style}"><p style="{child_style}"></p></body></html>"#);
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[]);
    let body = doc.query_selector(doc.root(), "body").expect("body");
    let p = doc.query_selector(doc.root(), "p").expect("p");
    let drop = styles.get(&body).expect("body style").clone();
    let child = styles.get(&p).expect("p style").clone();
    (drop, child)
}

fn two_level_sheet(base_style: &str, child_style: &str, sheet: &str) -> (ComputedStyle, ComputedStyle) {
    let html = format!(r#"<html><head></head><body style="{base_style}"><p style="{child_style}"></p></body></html>"#);
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(sheet)]);
    let body = doc.query_selector(doc.root(), "body").expect("body");
    let p = doc.query_selector(doc.root(), "p").expect("p");
    let drop = styles.get(&body).expect("body style").clone();
    let child = styles.get(&p).expect("p style").clone();
    (drop, child)
}

fn tbl(style: &ComputedStyle, key: &str) -> Option<String> {
    style.custom_properties.get(key).cloned()
}

#[test]
fn k266_initial_unregistered_guaranteed_invalid() {
    // `--x: initial`（未注册）→ guaranteed-invalid＝除名（gCS 空、var() 走 fallback）。
    let (_body, child) = two_level("--x: 100px;", "--x: initial;");
    assert!(
        tbl(&child, "--x").is_none(),
        "unregistered initial must drop to guaranteed-invalid, got {:?}",
        tbl(&child, "--x")
    );
}

#[test]
fn k266_inherit_unset_revert_take_parent_value() {
    // inherit/unset/revert/revert-layer（无更低声明的 cascade 残余形）→ 父表值 100px。
    for kw in ["inherit", "unset", "revert", "revert-layer"] {
        let child_decl = format!("--x: {kw};");
        let (_body, child) = two_level("--x: 100px;", &child_decl);
        assert_eq!(
            tbl(&child, "--x").as_deref(),
            Some("100px"),
            "--x: {kw} must resolve to parent value, got {:?}",
            tbl(&child, "--x")
        );
    }
}

#[test]
fn k266_case_insensitive_sole_token() {
    // ASCII 大小写不敏感＋首尾空白容忍；多 token 不识别（保护钉）。
    let (_b, child) = two_level("--x: 100px;", "--x: INITIAL;");
    assert!(tbl(&child, "--x").is_none(), "INITIAL must mean initial");
    let (_b, child) = two_level("--x: 100px;", "--x:  initial ;");
    assert!(tbl(&child, "--x").is_none(), "surrounding whitespace tolerated");
    let (_b, child) = two_level("--x: 100px;", "--x: initial blue;");
    assert_eq!(
        tbl(&child, "--x").as_deref(),
        Some("initial blue"),
        "non-sole-token stays raw"
    );
}

#[test]
fn k266_registered_initial_and_inherit() {
    // 注册属性：initial→initial-value（inherits 无关）；显式 inherit→父值
    //（inherits:false 亦然——css-cascade-4 显式继承胜过继承性开关）。
    let sheet = "@property --rt { syntax: '<length>'; initial-value: 1px; inherits: true; }
        @property --rf { syntax: '<length>'; initial-value: 2px; inherits: false; }";
    let (_b, child) = two_level_sheet("--rt: 10px; --rf: 10px;", "--rt: initial; --rf: inherit;", sheet);
    assert_eq!(tbl(&child, "--rt").as_deref(), Some("1px"));
    assert_eq!(
        tbl(&child, "--rf").as_deref(),
        Some("10px"),
        "explicit inherit wins over inherits:false, got {:?}",
        tbl(&child, "--rf")
    );
}

#[test]
fn k266_registered_unset_revert_by_inherits() {
    // inherits:false：unset/revert → initial-value（继承性关闭，回退初值）。
    let sheet = "@property --rf { syntax: '<length>'; initial-value: 2px; inherits: false; }
        @property --rf2 { syntax: '<length>'; initial-value: 3px; inherits: false; }";
    let (_b, child) = two_level_sheet("--rf: 10px;", "--rf: unset; --rf2: revert;", sheet);
    assert_eq!(tbl(&child, "--rf").as_deref(), Some("2px"));
    assert_eq!(tbl(&child, "--rf2").as_deref(), Some("3px"));
}

#[test]
fn k266_keyword_after_var_substitution() {
    // css-variables-2：替换后唯一非空白 token 关键字同等对待——父
    // `--is-initial: initial`（→ guaranteed-invalid 除名）。零漂移设计：表值
    // 保 raw（替换后非关键字不预解析），消费端才走 fallback。
    let (body, child) = two_level(
        "--is-initial: initial; --y2: 9px;",
        "--y: var(--is-initial, 7px); --y2: var(--is-initial, inherit);",
    );
    assert!(tbl(&body, "--is-initial").is_none(), "parent initial drops out");
    assert_eq!(
        tbl(&child, "--y").as_deref(),
        Some("var(--is-initial, 7px)"),
        "raw var form preserved in table (resolved fallback not a keyword), got {:?}",
        tbl(&child, "--y")
    );
    assert_eq!(
        resolve_var("var(--y)", &child.custom_properties),
        "7px",
        "fallback 7px consumed after parent initial drops out"
    );
    // 替换产物 `inherit` 命中关键字 → inherit 语义当场生效（继承父 --y2=9px），
    // 不再回写 raw。
    assert_eq!(
        tbl(&child, "--y2").as_deref(),
        Some("9px"),
        "substituted keyword inherit applies parent value, got {:?}",
        tbl(&child, "--y2")
    );
}

#[test]
fn k266_unresolved_var_stays_raw() {
    // 保护钉：未定义无 fallback → None → 保留原文（刀前行为零漂移）。
    let (_b, child) = two_level("--x: 100px;", "--x: var(--nope-nofallback);");
    assert_eq!(
        tbl(&child, "--x").as_deref(),
        Some("var(--nope-nofallback)"),
        "unresolved var keeps raw (zero drift)"
    );
}

#[test]
fn k266_fallback_consumption_after_initial() {
    // 消费端：`var(--x, blue)` 对 initial 除名后的表走 fallback（主语料 27F 的
    // 背景翻绿通道）。
    let (_b, child) = two_level("--x: 100px;", "--x: initial;");
    assert_eq!(
        resolve_var("var(--x, blue)", &child.custom_properties),
        "blue",
        "guaranteed-invalid --x lets fallback through"
    );
}

#[test]
fn k266_substituted_inherit_consumes_parent_value() {
    // inherit 解析为父值后，消费端替换产物为父值文本——关键字不再进入属性文法
    //（variable-css-wide-keywords `background: var(--x, fallback)` 家族通道）。
    let (_b, child) = two_level("--x: 100px;", "--x: inherit;");
    assert_eq!(resolve_var("var(--x)", &child.custom_properties), "100px");
}
