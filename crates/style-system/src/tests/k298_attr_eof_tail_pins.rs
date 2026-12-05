//! k298（css-syntax-3 consume-a-function EOF 恢复＋css-values-5
//! §attr-notations）：attr() 调用未闭合括号的声明边界残片剥除——
//! cssText 串行化尾分号／规则块恢复吞并的 `}` 落进未闭 attr( 跨度，
//! 剥除后按语义尾裁节（attr-all-types 59/60/61 EOF 形全管线观测）。
//! <https://drafts.csswg.org/css-syntax-3/#consume-a-function>

use super::super::*;
use super::helpers::make_test_dom;
use zero_css_parser::Parser as CssParser;

#[test]
fn k298_attr_eof_tail_sheet_bg_color() {
    // EOF 恢复形＋块恢复 `}` 残片：`type(<color>)` 已闭合而 attr( 未闭，
    // consume_declaration 把 `}` 并进值——残片剥除后按闭合形语义替换。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    doc.set_attribute(p, "data-foo", "#ff0099aa");
    let css = "#actual { background-color: attr(data-foo type(<color>) }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&p).expect("p style");
    assert_eq!(
        st.background_color,
        crate::property::types::ColorValue::Rgba(255, 0, 153, 170),
        "EOF 形＋`}}` 残片应等价闭合形替换（attr 59 形）"
    );
}

#[test]
fn k298_attr_eof_union_blue() {
    // EOF 形 union（attr 60 形）：`type(invalid | blue)` 未闭 attr——
    // blue 分量命中。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    doc.set_attribute(p, "data-foo", "blue");
    let css = "#actual { background-color: attr(data-foo type(invalid | blue) }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&p).expect("p style");
    assert_eq!(
        st.background_color,
        crate::property::types::ColorValue::Rgba(0, 0, 255, 255),
        "EOF 形 union 应取命中分量（attr 60 形）"
    );
}

#[test]
fn k298_attr_eof_truncated_form() {
    // 真截断形（`type(<color>` 末 `)` 整体缺失）同享 EOF 恢复语义。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    doc.set_attribute(p, "data-foo", "#ff0099aa");
    let css = "#actual { background-color: attr(data-foo type(<color>";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&p).expect("p style");
    assert_eq!(
        st.background_color,
        crate::property::types::ColorValue::Rgba(255, 0, 153, 170),
        "真截断形应同享 EOF 恢复替换"
    );
}

#[test]
fn k298_attr_eof_invalid_type_stays_rejected() {
    // 残片剥除不洗白未知型别——`type(<invalid>)` EOF 形保持 IACVT
    //（attr 62 invalid 语料面）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    doc.set_attribute(p, "data-foo", "#ff0099aa");
    let css = "#actual { background-color: attr(data-foo type(<invalid>) }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&p).expect("p style");
    assert_eq!(
        st.background_color,
        crate::property::types::ColorValue::Transparent,
        "未知型别 EOF 形应保持 IACVT（attr 62 面）"
    );
}
