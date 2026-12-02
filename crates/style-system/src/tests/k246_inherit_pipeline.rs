//! k246 inherit() 全管线钉面（css-values-5 §inherit-notation）。
//!
//! 级联门（cascade.rs `is_cascade_value_valid`）→ 4.45 父表替换站（lib.rs）→
//! apply z-index 臂的端到端链路钉测。单站钉测（gate/substitute/gather）各自绿
//! 不证管线通——级联门缺位时 z-index 声明在级联即丢（apply-on-dummy 拒
//! unknown-function 形），4.45 站永无米下锅（k246 首轮电池 F2P=3/9 的根因）。
//!
//! driving: wptfyi-css inherit-function-basic/invalidation 页形态。

use zero_dom::parse_html;

/// 全管线求值 helper：HTML＋CSS → 目标元素 ComputedStyle。
fn compute_z_index(html: &str, css: &str, selector: &str) -> crate::property::types::ZIndexValue {
    let doc = parse_html(html);
    let stylesheets = vec![zero_css_parser::Parser::parse_stylesheet(css)];
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &stylesheets);
    let el = doc.query_selector(doc.root(), selector).expect(selector);
    styles.get(&el).expect("style").z_index.clone()
}

#[test]
fn k246_pipeline_parent_map_read() {
    // inherit-function-basic「inherit() on value set on parent」形态：
    // 自身 --z:13 不参与，z-index = 父表 2。
    let z = compute_z_index(
        r#"<html><head><style>
            #parent { --z: 2; }
            #target { --z: 13; z-index: inherit(--z); }
        </style></head><body><div id="parent"><div id="target"></div></div></body></html>"#,
        r#"#parent { --z: 2; } #target { --z: 13; z-index: inherit(--z); }"#,
        "#target",
    );
    assert_eq!(z, crate::property::types::ZIndexValue::Integer(2));
}

#[test]
fn k246_pipeline_fallback_and_chain() {
    // 回退臂：祖先无 --z → fallback 4（inherit-function-basic「no value set」形）。
    let z = compute_z_index(
        r#"<html><head><style>
            #t { --z: 13; z-index: inherit(--z, 4); }
        </style></head><body><div id="t"></div></body></html>"#,
        r#"#t { --z: 13; z-index: inherit(--z, 4); }"#,
        "#t",
    );
    assert_eq!(z, crate::property::types::ZIndexValue::Integer(4));
    // 链式臂：父级级联累积（e2 继承 e1 的 --v，z-index 命中 e2 级联值）。
    let z2 = compute_z_index(
        r#"<html><head><style>
            #e1 { --v: e1; }
            #e2 { --v: e2 inherit(--v); z-index: inherit(--v-count, 7); }
        </style></head><body><div id="e1"><div id="e2"></div></div></body></html>"#,
        r#"#e1 { --v: e1; } #e2 { --v: e2 inherit(--v); z-index: inherit(--v-count, 7); }"#,
        "#e2",
    );
    assert_eq!(z2, crate::property::types::ZIndexValue::Integer(7));
}
