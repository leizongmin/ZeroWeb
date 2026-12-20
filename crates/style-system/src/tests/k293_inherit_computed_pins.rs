//! k293：注册属性计算值继承面钉测（css-properties-values-api-1 §2.3/§3
//! <https://drafts.css-houdini.org/css-properties-values-api/#compute-the-value>
//! × css-variables-1 §2.3「computed value: specified value with variables
//! substituted」）。
//!
//! 勘形定谳：注册属性声明值的 var() 替换在**声明元素** computed-value 期
//! 一次完成，继承面传父计算值。HEAD 的 raw 直通（替换留待逐读）只与同元素
//! 读面等价；跨元素继承携带 raw 残形让后代用**后代表**重代——语料判例
//! registered-properties-inheritance test1「--inherited-length-2 应得父
//! 计算值 22px，got 40px」（#inner 自有 --non-inherited-length-1: 40px
//! 污染代入语境）。落表域＝**纯绝对产物**（font 相对产物保 raw——§2.7.1
//! 环检测证据＋读面逐读 canonicalize 域，k293 首轮电池 unit-cycles/
//! var-reference-registered-properties P2F 归因收窄）。钉值断言 k288 站后
//! custom_properties 表（计算态承载表——gCS 读面同串零漂）。

use super::super::*;
use super::helpers::make_test_dom;
use zero_css_parser::Parser as CssParser;

/// test1 判例形：`<length>` 声明值 var(--nil1) 在声明元素 #outer 代入
/// （--nil1 inherits:false，outer 表 22px）→ 计算值 22px；#inner 自有
/// --nil1: 40px 不得污染继承面（HEAD raw 残形后代表重代＝红）。
#[test]
fn k293_inheritance_carries_computed_value() {
    let (mut doc, _html, _body, div, p) = make_test_dom();
    doc.set_attribute(div, "id", "outer");
    doc.set_attribute(p, "id", "inner");
    let css = "@property --k293il2 { syntax: \"<length>\"; inherits: true; initial-value: 2px; }\n\
               @property --k293nil1 { syntax: \"<length>\"; inherits: false; initial-value: 4px; }\n\
               #outer { --k293il2: var(--k293nil1); --k293nil1: 22px; }\n\
               #inner { --k293nil1: 40px; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    assert_eq!(
        styles
            .get(&inner)
            .unwrap()
            .custom_properties
            .get("--k293il2")
            .map(String::as_str),
        Some("22px"),
        "继承面应传父计算值 22px（HEAD raw 残形后代表重代 40px＝红）"
    );
}

/// 声明元素臂：同一形态 outer 表即落代入产物 22px（计算值落表本体——
/// HEAD 保 raw 'var(...)'＝红）。
#[test]
fn k293_declaring_element_writes_product() {
    let (mut doc, _html, _body, div, _p) = make_test_dom();
    doc.set_attribute(div, "id", "outer");
    let css = "@property --k293a { syntax: \"<length>\"; inherits: true; initial-value: 2px; }\n\
               @property --k293b { syntax: \"<length>\"; inherits: false; initial-value: 4px; }\n\
               #outer { --k293a: var(--k293b); --k293b: 22px; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let outer = doc.query_selector(doc.root(), "#outer").expect("outer");
    assert_eq!(
        styles
            .get(&outer)
            .unwrap()
            .custom_properties
            .get("--k293a")
            .map(String::as_str),
        Some("22px"),
        "声明元素代入产物计算值落表（HEAD raw 直通＝红）"
    );
}

/// calc 纯绝对链形：声明元素代入 calc 产物 typed 落表 → 继承面传同一
/// 计算值（inner 不得用后代表重代）。k293 首轮电池归因后本钉取代原
/// font 相对 var 形（10em 产物落表抹环证据＝unit-cycles P2F——font 相对
/// 产物域保 raw，absolute-before-inheritance var 形挂 FIXME(k293+)）。
#[test]
fn k293_calc_absolute_product_inherited_as_computed() {
    let (mut doc, _html, _body, div, p) = make_test_dom();
    doc.set_attribute(div, "id", "outer");
    doc.set_attribute(p, "id", "inner");
    let css = "@property --k293ie { syntax: \"<length>\"; inherits: true; initial-value: 0px; }\n\
               #outer { --k293u: calc(10px + 10px); --k293ie: var(--k293u); }\n\
               #inner { --k293u: 99px; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let outer = doc.query_selector(doc.root(), "#outer").expect("outer");
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    assert_eq!(
        styles
            .get(&outer)
            .unwrap()
            .custom_properties
            .get("--k293ie")
            .map(String::as_str),
        Some("20px"),
        "outer 代入产物 typed 落表 20px（HEAD raw＝红）"
    );
    assert_eq!(
        styles
            .get(&inner)
            .unwrap()
            .custom_properties
            .get("--k293ie")
            .map(String::as_str),
        Some("20px"),
        "inner 应继承父计算值 20px（HEAD 后代表 99px 重代＝红）"
    );
}

/// 本元素声明臂（机制面）：消费端 var() 引用同元素表名 → 代入产物落表
/// 40px（HEAD raw＝红；gCS 读面串化恒等，表载面不同）。
#[test]
fn k293_local_declaration_product_written() {
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "inner");
    let css = "@property --k293lc { syntax: \"<length>\"; inherits: false; initial-value: 1px; }\n\
               @property --k293src { syntax: \"<length>\"; inherits: false; initial-value: 2px; }\n\
               #inner { --k293src: 40px; --k293lc: var(--k293src); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    assert_eq!(
        styles
            .get(&inner)
            .unwrap()
            .custom_properties
            .get("--k293lc")
            .map(String::as_str),
        Some("40px"),
        "本元素代入产物计算值落表（HEAD raw＝红）"
    );
}

/// test1「--non-inherited-length-3 → 50px」判例形：消费端 var() 引用未
/// 声明注册名 → gather 步骤 3 initial 兜底 5px 供代入 → typed 产物
/// 50px 落表（HEAD raw 残形＝红——k293 勘形订正 k292 误挂账域）。
#[test]
fn k293_consumer_resolves_unset_registered_via_initial_floor() {
    let (mut doc, _html, _body, div, _p) = make_test_dom();
    doc.set_attribute(div, "id", "outer");
    let css = "@property --k293c3 { syntax: \"<length>\"; inherits: false; initial-value: 6px; }\n\
               @property --k293c2 { syntax: \"<length>\"; inherits: false; initial-value: 5px; }\n\
               #outer { --k293c3: calc(var(--k293c2) * 10); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let outer = doc.query_selector(doc.root(), "#outer").expect("outer");
    assert_eq!(
        styles
            .get(&outer)
            .unwrap()
            .custom_properties
            .get("--k293c3")
            .map(String::as_str),
        Some("50px"),
        "未声明注册名 initial 兜底代入 → typed 产物 50px（HEAD raw＝红）"
    );
}

/// 控制锚：替换失败 IACVT inherit 臂不受 k293 扰（k292 既有绿——
/// var(--undef) inherits:true 仍取父表计算态值 42px）。
#[test]
fn k293_control_fail_arm_parent_value_intact() {
    let (mut doc, _html, _body, div, p) = make_test_dom();
    doc.set_attribute(div, "id", "outer");
    doc.set_attribute(p, "id", "inner");
    let css = "@property --k293p4 { syntax: \"<length>\"; inherits: true; initial-value: 0px; }\n\
               #outer { --k293p4: 42px; }\n\
               #inner { --k293p4: var(--k293undef); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    assert_eq!(
        styles
            .get(&inner)
            .unwrap()
            .custom_properties
            .get("--k293p4")
            .map(String::as_str),
        Some("42px"),
        "替换失败 IACVT inherits:true 取父值（k292 既有绿不受扰）"
    );
}

/// 控制锚：font 相对产物保 raw（单位洁净门域——§2.7.1 环检测依赖表内
/// var(/相对单位词形证据，落表抹证＝环失明；unit-cycles「detected via var
/// references」判例族＋k287 消费端父基语义域零扰）。
#[test]
fn k293_control_font_relative_product_keeps_raw() {
    let (mut doc, _html, _body, div, p) = make_test_dom();
    doc.set_attribute(div, "id", "outer");
    doc.set_attribute(p, "id", "inner");
    let css = "@property --k293ie { syntax: \"<length>\"; inherits: true; initial-value: 0px; }\n\
               #outer { --k293u: 10em; --k293ie: var(--k293u); }\n\
               #inner { --k293u: 20em; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let outer = doc.query_selector(doc.root(), "#outer").expect("outer");
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    for (el, id) in [(&outer, "outer"), (&inner, "inner")] {
        assert_eq!(
            styles
                .get(el)
                .unwrap()
                .custom_properties
                .get("--k293ie")
                .map(String::as_str),
            Some("var(--k293u)"),
            "{id} font 相对产物保 raw（洁净门域不落表）"
        );
    }
}
