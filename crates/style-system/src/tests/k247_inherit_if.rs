//! k247：inherit() within if()——4.45 站替换产物 zwif 尾注窄放行臂
//! （css-values-5 §if-notation × §inherit-notation）。
//!
//! 4.45 替换产物含 if() 调用且 inherit() 已全量消解 → 尾插 k154 zwif 凭据
//! 进 4.76 S5 门（mixin 展开产物同形同剥注消费端）；直写 if()（无 inherit(
//! ）与残 unresolved `inherit()`（空参求值未实现）不插——门拦态零变
//! （attr-security-if 12P 空洞 skip 稳持面）。
//!
//! driving: wptfyi-css inherit-function-basic「inherit() can be used within
//! if()」页形态（parent --z:2／own --z:13 → style(--z > 2) 真 → 支路 4）。

use zero_dom::parse_html;

use crate::property::types::ZIndexValue;

/// 全管线求值 helper：HTML＋CSS → 目标元素 z-index 计算值。
fn computed_z_index(html: &str, css: &str, selector: &str) -> ZIndexValue {
    let doc = parse_html(html);
    let stylesheets = vec![zero_css_parser::Parser::parse_stylesheet(css)];
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &stylesheets);
    let el = doc.query_selector(doc.root(), selector).expect(selector);
    styles.get(&el).expect("style").z_index.clone()
}

/// k247-s1：页形态全管线——inherit(--z) 先父表消解（2），zwif 凭据进
/// 4.76，style(--z > 2) 读自身合并表（13）真 → 支路 4。
#[test]
fn k247_pipeline_inherit_within_if() {
    let z = computed_z_index(
        r#"<html><head><style>
            #parent { --z: 2; }
            #target { --z: 13; z-index: if(style(--z > inherit(--z)):4; else:7); }
        </style></head><body><div id="parent"><div id="target"></div></div></body></html>"#,
        r#"#parent { --z: 2; } #target { --z: 13; z-index: if(style(--z > inherit(--z)):4; else:7); }"#,
        "#target",
    );
    assert_eq!(z, ZIndexValue::Integer(4));
}

/// k247-s2：控制形——直写 if()（无 inherit( 调用）不经 4.45 触达，无凭据
/// 照拦（attr-security-if 空洞 skip 同型）→ IACVT auto。
#[test]
fn k247_control_direct_if_still_blocked() {
    let z = computed_z_index(
        r#"<html><head><style>
            #t { --z: 13; z-index: if(style(--z > 2):4; else:7); }
        </style></head><body><div id="t"></div></body></html>"#,
        r#"#t { --z: 13; z-index: if(style(--z > 2):4; else:7); }"#,
        "#t",
    );
    assert_eq!(z, ZIndexValue::Auto);
}

/// k247-s3：残 unresolved inherit(（空参 `inherit()` 求值未实现 FIXME）——
/// 替换产物仍含 inherit( 调用 → 不插凭据，门拦态零变 → auto。
#[test]
fn k247_unresolved_empty_inherit_in_if_stays_blocked() {
    let z = computed_z_index(
        r#"<html><head><style>
            #t { z-index: if(style(--x > inherit()):4; else:7); }
        </style></head><body><div id="t"></div></body></html>"#,
        r#"#t { z-index: if(style(--x > inherit()):4; else:7); }"#,
        "#t",
    );
    assert_eq!(z, ZIndexValue::Auto);
}
