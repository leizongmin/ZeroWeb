// k152 CSSGroupingRule 容器建模钉测（2026-11-28）
// corpus 形蒸馏：WPT css/cssom/CSSGroupingRule-insertRule.html 7 键——
// `@media all { * {} }` 分组规则此前 wire 物化无 cssRules 读面＋无 insertRule
// 方法（FIXME(compat) 记档形）。face＝_makeMediaRule 分组建模：块体配对
// brace 拆子规则物化 cssRules（@media 递归／style rule _ruleFromText）＋
// insertRule 写面（index 先于 parse 校验＝IndexSizeError；未传头插 0；
// @import/@namespace 组内 HierarchyRequestError；splice 后 cssText 重建保
// flush 持久）。钉面十一向：
//   A1 setup 读面——sheet.cssRules[0] 分组规则 cssRules.length===1＋type 4
//      ＋conditionText 'all'；
//   A2 index before first——insertRule('.foo {}', 0) 返 0＋首位移；
//   A3 index after final——index 1 返 1＋首恒承；
//   A4 index not specified——未传头插返 0（CSSOM 默认≠sheet 级尾插）；
//   A5 index exceeds length——'???' + 2 恒 IndexSizeError（校验先于 parse）
//      ＋规则不变；
//   A6 CSS parsing error——'???' + 0 SyntaxError＋规则不变；
//   A7/A8 constraint violation——@import/@namespace 组内 HierarchyRequestError；
//   A9 cssText 重建——插入后分组 cssText '@media all {' 起头含子 cssText；
//   A10 嵌套 @media 臂——递归物化 type 4＋子 cssRules＋parentRule 回指；
//   A11 判据页原形——createTextNode+appendChild 动态建 style（沙箱曾证
//      不经同步通道）→ k152b 空 wire 自愈后 cssRules 读面成立。
// https://drafts.csswg.org/cssom-1/#the-cssgroupingrule-interface
const K152_GROUPING_INSERT_RULE_PIN_JS: &str = r##"
(function () {
  function eq(a, b, m) { if (a !== b) return 'FAIL:' + m + '(' + JSON.stringify(a) + '!=' + JSON.stringify(b) + ')'; return null; }
  var fails = [];
  function chk(r) { if (r) fails.push(r); }
  function stage(name, fn) { try { fn(); } catch (e) { fails.push('STAGE-' + name + ':' + (e && e.message || e)); } }
  function mkGrouping() {
    var style = document.createElement('style');
    style.textContent = '@media all { * {} }';
    document.head.appendChild(style);
    return style.sheet.cssRules[0];
  }
  function throwName(fn) {
    try { fn(); return 'FAIL:no-throw'; }
    catch (e) { return String(e && e.name); }
  }

  stage('A1', function () {
    var g = mkGrouping();
    chk(eq(g.type, 4, 'A1 type'));
    chk(eq(g.conditionText, 'all', 'A1 conditionText'));
    chk(eq(g.cssRules.length, 1, 'A1 cssRules.length'));
    chk(eq(g.cssRules[0].type, 1, 'A1 inner type'));
    chk(eq(g.parentStyleSheet != null, true, 'A1 parentStyleSheet'));
  });

  stage('A2', function () {
    var g = mkGrouping();
    var first = g.cssRules[0].cssText;
    var ret = g.insertRule('.foo {}', 0);
    chk(eq(ret, 0, 'A2 result'));
    chk(eq(g.cssRules.length, 2, 'A2 length'));
    chk(eq(g.cssRules[0].cssText !== first, true, 'A2 head replaced'));
    chk(eq(g.cssRules[1].cssText, first, 'A2 tail kept'));
  });

  stage('A3', function () {
    var g = mkGrouping();
    var first = g.cssRules[0].cssText;
    var ret = g.insertRule('.foo {}', 1);
    chk(eq(ret, 1, 'A3 result'));
    chk(eq(g.cssRules.length, 2, 'A3 length'));
    chk(eq(g.cssRules[0].cssText, first, 'A3 head kept'));
    chk(eq(g.cssRules[1].cssText !== first, true, 'A3 tail replaced'));
  });

  stage('A4', function () {
    var g = mkGrouping();
    var ret = g.insertRule('.foo {}');
    chk(eq(ret, 0, 'A4 result'));
    chk(eq(g.cssRules.length, 2, 'A4 length'));
    chk(eq(g.cssRules[1].type, 1, 'A4 head is inserted'));
  });

  stage('A5', function () {
    var g = mkGrouping();
    var first = g.cssRules[0].cssText;
    chk(eq(throwName(function () { g.insertRule('???', 2); }), 'IndexSizeError', 'A5 name'));
    chk(eq(g.cssRules.length, 1, 'A5 length'));
    chk(eq(g.cssRules[0].cssText, first, 'A5 kept'));
  });

  stage('A6', function () {
    var g = mkGrouping();
    var first = g.cssRules[0].cssText;
    chk(eq(throwName(function () { g.insertRule('???', 0); }), 'SyntaxError', 'A6 name'));
    chk(eq(g.cssRules.length, 1, 'A6 length'));
    chk(eq(g.cssRules[0].cssText, first, 'A6 kept'));
  });

  stage('A7', function () {
    var g = mkGrouping();
    chk(eq(throwName(function () { g.insertRule('@import url("foo.css");', 0); }), 'HierarchyRequestError', 'A7 name'));
    chk(eq(g.cssRules.length, 1, 'A7 length'));
  });

  stage('A8', function () {
    var g = mkGrouping();
    chk(eq(throwName(function () { g.insertRule('@namespace url(http://www.w3.org/1999/xhtml);', 0); }), 'HierarchyRequestError', 'A8 name'));
    chk(eq(g.cssRules.length, 1, 'A8 length'));
  });

  stage('A9', function () {
    var g = mkGrouping();
    g.insertRule('.foo { color: red }', 1);
    var ct = String(g.cssText);
    chk(eq(ct.indexOf('@media all {') === 0, true, 'A9 head form'));
    chk(eq(ct.indexOf('.foo') >= 0, true, 'A9 child serialized'));
    chk(eq(ct.slice(-1), '}', 'A9 tail brace'));
  });

  stage('A10', function () {
    var g = mkGrouping();
    var ret = g.insertRule('@media screen { .bar { color: red } }', 0);
    chk(eq(ret, 0, 'A10 result'));
    chk(eq(g.cssRules.length, 2, 'A10 length'));
    chk(eq(g.cssRules[0].type, 4, 'A10 nested type'));
    chk(eq(g.cssRules[0].conditionText, 'screen', 'A10 nested condition'));
    chk(eq(g.cssRules[0].cssRules.length, 1, 'A10 nested inner'));
    chk(eq(g.cssRules[0].parentRule === g, true, 'A10 nested parentRule'));
    chk(eq(g.cssRules[1].parentRule === g, true, 'A10 style parentRule'));
  });

  stage('A11', function () {
    // 判据页 create(t) 原形：createTextNode+appendChild 建表（不经 textContent
    // setter 同步通道）——引擎文本此前恒空，k152b 空 wire 自愈补投后读面成立。
    var style = document.createElement('style');
    style.appendChild(document.createTextNode('@media all { * {} }'));
    document.head.appendChild(style);
    var g = style.sheet.cssRules[0];
    chk(eq(g.type, 4, 'A11 type'));
    chk(eq(g.conditionText, 'all', 'A11 conditionText'));
    chk(eq(g.cssRules.length, 1, 'A11 cssRules.length'));
    var ret = g.insertRule('.foo {}', 0);
    chk(eq(ret, 0, 'A11 insertRule result'));
    chk(eq(g.cssRules.length, 2, 'A11 length after insert'));
  });

  if (fails.length) return 'K152-PINS:' + fails.join(' | ');
  return 'PASS';
})()"##;

#[test]
fn test_k152_grouping_insert_rule_pins() {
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
        "<html><head><title>k152pins</title></head><body></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("https://wpt.test/cssom/pins-k152.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    let verdict = match sandbox.execute(K152_GROUPING_INSERT_RULE_PIN_JS) {
        Ok(v) => v.value,
        Err(e) => panic!("k152 grouping insertRule execute error: {}", e),
    };
    assert_eq!(verdict, "PASS", "k152 CSSGroupingRule 容器建模钉测失败：{}", verdict);
}
