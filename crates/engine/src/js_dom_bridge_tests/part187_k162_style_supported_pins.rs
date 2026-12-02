// wptfyi-css k162 刀 常驻钉测（2026-11-29）：CSSStyleDeclaration supported
// property names 与 CSS.supports css-wide 臂同源一致性——`__zw_style_supported_prop`
// 并集 known_properties()（registry 单源）：CSS-supports-CSSStyleDeclaration 语料
// 全谱 `assert_equals(CSS.supports(p, "inherit"), p in style)` 依赖两通道同清单，
// 此前 has 面仅窄清单（grid 家族+核心簇）→ 引擎支持属性 supports true ≠ in false
// 全谱挂（366 键）。钉面：扩面代表集一致性 + 窄清单保持 + vendor 双 false 恒等 +
// 基础成员/custom 放行哨。

#[test]
fn test_k162_style_supported_prop_consistency() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 一致性判据形（CSS-supports-CSSStyleDeclaration 页同构）：每属性三通道恒等
    // `sup(dashed, inherit) === (camel in style) === (dashed in style)` 且等于
    // 引擎支持态（known_properties 含 dashed 名）。代表集覆盖：扩面新增
    // （animation-name/transform/offset-path/scroll-snap-type/container-type——
    // 修前 has 窄清单外恒 false 的失败形）＋窄清单保持（grid-template-columns
    // ＋color——DC-2 grid 批次原面）＋vendor 前缀双 false（WebkitAnimation/
    // MozAppearance——known_properties 与窄清单皆不含，页 `_webkit_cased`
    // assert_false 键语义）＋未知属性双 false。
    let js = r#"
        var st = document.createElement('div').style;
        var rows = [];
        function chk(idl, dashed, expectSup) {
          var sup = CSS.supports(dashed, 'inherit');
          var hc = idl in st;
          var hd = dashed in st;
          rows.push(idl + '=' + (sup === hc && hc === hd && sup === expectSup ? 'ok' : 'BAD sup=' + sup + ' camel=' + hc + ' dashed=' + hd));
        }
        chk('color', 'color', true);
        chk('backgroundColor', 'background-color', true);
        chk('animationName', 'animation-name', true);
        chk('transform', 'transform', true);
        chk('offsetPath', 'offset-path', true);
        chk('scrollSnapType', 'scroll-snap-type', true);
        chk('containerType', 'container-type', true);
        chk('gridTemplateColumns', 'grid-template-columns', true);
        chk('WebkitAnimation', '-webkit-animation', false);
        chk('MozAppearance', '-moz-appearance', false);
        chk('bogusPropXyz', 'bogus-prop-xyz', false);
        rows.join('|');
    "#;
    let got = sandbox.execute(js).unwrap().value;
    assert!(
        !got.contains("BAD"),
        "k162 一致性钉失败（supports vs in 全谱同源）：{got}"
    );
    let parts = got.split('|').count();
    assert_eq!(parts, 11, "k162 钉行数完整性: {got}");

    // 面板语义哨（_zwStyleHas 既有臂零回归）：Object.prototype 基础成员放行
    // （`'toString' in style` 原型链真值）、custom `--*` 直接放行、接口成员恒真、
    // 索引名越界 false。
    let js_sentinel = r#"
        var st = document.createElement('div').style;
        [
          ('toString' in st) === true,
          ('--custom-x' in st) === true,
          ('getPropertyValue' in st) === true,
          ('cssText' in st) === true,
          ('0' in st) === false
        ].every(function (b) { return b; }) ? 'ok' : 'BAD';
    "#;
    assert_eq!(
        sandbox.execute(js_sentinel).unwrap().value,
        "ok",
        "k162 has 面语义哨（基础成员/custom/接口成员/索引越界）"
    );
}
