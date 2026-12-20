//! k287：§2.7.1 Dependency Cycles via Relative Units 全判据对齐钉测
//!（css-properties-values-api-1 #dependency-cycles-via-relative-units）。
//!
//! 语料锚：pva unit-cycles.html 20F＋var-reference-unit-cycles.html 2F——
//! 注册 `<length>` font 相对单位值与 font-size/line-height 槽 var() 引用
//! 链成环（传递）：环内注册成员 → initial、链上未注册桥键 → guaranteed-
//! invalid、槽声明 → IACVT；非环（未引用/未注册 copy&paste）→ 声明元素
//! 绝对化（em/ex @ 自身 font、rem @ 根、lh @ 自身行高）。
//! 红先行：钉以 @property 规则通道驱动（HEAD 可编译、HEAD 红）。
//! <https://drafts.css-houdini.org/css-properties-values-api-1/#dependency-cycles-via-relative-units>

use super::super::*;
use super::helpers::make_test_dom;
use zero_css_parser::Parser as CssParser;

const REG_LEN0: &str = "@property --zzb { syntax: \"<length>\"; inherits: false; initial-value: 0px; }";

/// 注册 `<length>` @property 规则文本（inherits 可调——「Inherited lengths
/// … may be used」判例族须 inherits:true，否则消费元素从 initial 起算）。
fn reg(name: &str, init: &str, inherits: bool) -> String {
    format!("@property {name} {{ syntax: \"<length>\"; inherits: {inherits}; initial-value: {init}; }}")
}

fn table_of(st: &ComputedStyle) -> &std::collections::HashMap<String, String> {
    &st.custom_properties
}

#[test]
fn k287_reg_em_inherited_absolutized_at_decl() {
    // 声明元素 font-size 缺省（＝继承父 font）→ em 绝对化 64px；消费元素
    // font-size var() 引用不构成环（unit-cycles「Inherited lengths with em
    // units may be used」判例——HEAD 环误判 16px＝红）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "{REG_LEN0}\n@property --zza {{ syntax: \"<length>\"; inherits: true; initial-value: 0px; }}\n\
         #main {{ --zza: 4em; }}\n#actual {{ font-size: var(--zza); }}"
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 64.0, "inherited absolute 4em @16"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k287_reg_rem_absolutized_root_basis() {
    // rem 非环域（根基与 font-size 槽无关）→ typed 绝对化 32px（HEAD em
    // 子串守卫吞 rem 保 raw＝红；gCS 读面 rem×元素 font 漂移由此根除）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!("{}\n#actual {{ --zzr: 2rem; }}", reg("--zzr", "0px", false));
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    assert_eq!(
        table_of(styles.get(&p).expect("p style"))
            .get("--zzr")
            .map(String::as_str),
        Some("32px"),
        "2rem absolutized at root basis"
    );
}

#[test]
fn k287_font_size_ch_parent_basis_ahem() {
    // font-size 槽 ch 基＝父 font×1.0（Ahem '0' advance 口径——与
    // resolve_length 泛型臂 1.0 同源；HEAD 槽臂 map_or(0.5) 分裂＝红）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "#actual { font-size: 10ch; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 160.0, "10ch @ parent 16×1.0"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k287_cycle_member_stamped_initial() {
    // 直引环成员：注册 <length> 2em 被 font-size var() 引用 → 成员表值裁
    // initial 0px＋font-size IACVT 继承 16px（HEAD 值 raw 2em＝红）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!("{REG_LEN0}\n#actual {{ --zzb: 2em; font-size: var(--zzb); }}");
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    let st = styles.get(&p).expect("p style");
    assert_eq!(
        table_of(st).get("--zzb").map(String::as_str),
        Some("0px"),
        "cycle member computed to initial"
    );
    match &st.font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 16.0, "slot IACVT → inherit"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k287_transitive_cycle_members_and_bridges() {
    // 传递环（unit-cycles「detected via var references」簇）：font-size →
    // --zy(未注册桥) → --zx(注册成员 3em) 成环 → --zx 裁 initial 3px、
    // --zy 桥键除名（guaranteed-invalid）；链外消费者 --za/--zb 声明原样
    // 保留（gCS 读面 view 据裁后表替换/落 fallback）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "@property --zx { syntax: \"<length>\"; inherits: false; initial-value: 3px; }\n\
               #actual { --zx: 3em; --zy: var(--zx); font-size: var(--zy); --za: var(--zx, 5px); --zb: var(--zy, 5px); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&p).expect("p style");
    let t = table_of(st);
    assert_eq!(t.get("--zx").map(String::as_str), Some("3px"), "member → initial");
    assert!(!t.contains_key("--zy"), "unregistered bridge removed");
    assert!(t.contains_key("--za"), "off-chain consumer decl kept");
    assert!(t.contains_key("--zb"), "off-chain consumer decl kept");
    match &st.font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 16.0, "transitive slot IACVT"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k287_root_rem_cycle_invalidated() {
    // 根元素 rem 自引环：rem @ root font-size 槽＝环 → 成员裁 initial＋
    // 槽 IACVT 16px（unit-cycles「rem … on root element」判例——HEAD 32px＝红）。
    let (doc, html, _body, _div, _p) = make_test_dom();
    let css = format!(
        "{}\nhtml {{ --zzr2: 2rem; font-size: var(--zzr2); }}",
        reg("--zzr2", "0px", false)
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    let st = styles.get(&html).expect("html style");
    assert_eq!(
        table_of(st).get("--zzr2").map(String::as_str),
        Some("0px"),
        "root rem cycle member → initial"
    );
    match &st.font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 16.0, "root slot IACVT → initial 16px"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k287_reg_lh_absent_line_height_absolutized() {
    // 声明元素无 line-height 槽引用 → 4lh 绝对化 76.8px（4×16×1.2）；消费
    // 元素 line-height var() 引用非环（unit-cycles「Inherited lengths with
    // lh units may be used」判例——HEAD k258 raw 信号误裁＝红）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "{}\n#main {{ --zzl: 4lh; }}\n#actual {{ line-height: var(--zzl); }}",
        reg("--zzl", "0px", true)
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    match &styles.get(&p).expect("p style").line_height {
        LineHeightValue::Length(zero_css_parser::values::LengthValue::Px(v)) => {
            assert_eq!(*v, 76.8, "inherited absolute 4lh")
        }
        other => panic!("expected px line-height, got {other:?}"),
    }
}

#[test]
fn k287_line_height_slot_member_stamped() {
    // line-height 槽消费环成员：--zzlh 2lh → 裁 initial 0px＋line-height
    // IACVT normal（unit-cycles「lh … from line-height」判例；HEAD 值
    // raw 2lh＝红，槽 IACVT 臂 k258 已绿恒同）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "{}\n#actual {{ --zzlh: 2lh; line-height: var(--zzlh); }}",
        reg("--zzlh", "0px", false)
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    let st = styles.get(&p).expect("p style");
    assert_eq!(
        table_of(st).get("--zzlh").map(String::as_str),
        Some("0px"),
        "line-height cycle member → initial"
    );
    assert!(matches!(st.line_height, LineHeightValue::Normal), "slot IACVT → normal");
}

#[test]
fn k287_lh_font_size_slot_cycle() {
    // lh 在 font-size 槽消费亦成环（lh → line-height → font-size 依赖链）：
    // --zzfl 2lh 被 font-size var() 引用 → 裁 initial＋槽 IACVT 16px
    //（unit-cycles「lh units may not be referenced from font-size」——HEAD
    // 38.4px＝红）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "{}\n#actual {{ --zzfl: 2lh; font-size: var(--zzfl); }}",
        reg("--zzfl", "0px", false)
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    let st = styles.get(&p).expect("p style");
    assert_eq!(
        table_of(st).get("--zzfl").map(String::as_str),
        Some("0px"),
        "font-size/lh cycle member → initial"
    );
    match &st.font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 16.0, "slot IACVT → inherit"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k287_env_fallback_through_custom_prop() {
    // var() 代入产物 env() 残留再裁（css-env-1 未知名 fallback）：自定义
    // 属性值内嵌 env(test, 0px) 经 var() 引入消费属性 → fallback 裁定
    //（HEAD 产物 env( 恒留 → 消费属性 IACVT＝红）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "#actual { --zze: calc(21em + env(test, 0px)); font-size: var(--zze); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => {
            assert_eq!(*v, 336.0, "env fallback → calc(21em + 0px) @ parent 16")
        }
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k287_unreg_copy_paste_control() {
    // 控制锚（unit-cycles 首 test 通道）：未注册属性 em 值＝copy&paste
    // 非环 → font-size: var() 父基 160px 恒同。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "#main { --zu: 10em; }\n#actual { font-size: var(--zu); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 160.0, "unregistered copy&paste 160px"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k287_lh_basis_element_used_line_height() {
    // lh 基＝元素自身 used line-height（css-values-4 #lh——电池 recon P2F
    // registered-property-computation「10lh expected 200px got 120px」判例：
    // 元素 line-height: 20px 时 10lh=200px，通用 1.2em 近似臂仅缺省回落）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "{}\n#actual {{ font-size: 10px; line-height: 20px; --zzlh20: 10lh; }}",
        reg("--zzlh20", "0px", false)
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    assert_eq!(
        table_of(styles.get(&p).expect("p style"))
            .get("--zzlh20")
            .map(String::as_str),
        Some("200px"),
        "10lh @ used line-height 20px"
    );
}

#[test]
fn k287_reg_ex_inherited_absolutized() {
    // 声明元素 ex 绝对化（4ex @ 16×0.8＝51.2px）→ 消费端非环 51.2px
    //（unit-cycles「Inherited lengths with ex units」判例——HEAD raw 直通
    // ＋k285 环误判 16px＝红）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "{}\n#main {{ --zze3: 4ex; }}\n#actual {{ font-size: var(--zze3); }}",
        reg("--zze3", "0px", true)
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert!((*v - 51.2).abs() < 0.1, "inherited absolute 4ex"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}
