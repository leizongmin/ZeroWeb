// k154 css-values-5 if() S5 门窄放开钉测（2026-11-29）
// corpus 形蒸馏：WPT css/css-mixins/mixins/mixin-parameters.html
// m11『var() works inside if, in condition and true branch』＋ m11b
//『...false branch』——@mixin @result 内常规属性 `color: if(style(...):
// var(--true); else: var(--false))` 此前被 style-system 4.76 if() 站
// S5 常规属性门拦（只处理自订属性）→ 裸 if( 文本下游 IACVT → color
// initial 黑。face＝mixin 展开站 zwif 尾注源通道（k151 zwmx/k153 zwmt
// 同型）＋S5 门窄放开（唯尾注形进站；直写声明门照拦＝attr-security-if
// 空洞 skip 稳持）。钉面五向：
//   C1 m11 判据形——condition 真 → var(--true)=green；
//   C2 m11b 判据形——condition 假 → else var(--false)=green；
//   C3 直写常规属性 if() 不放行——S5 门窄化守卫（黑＝门拦态）；
//   C4 自订属性既有面——if() 站 --* 行为不变（'green'）；
//   C5 m10 形蒸馏——@apply 嵌套 var() 常规属性（无 if()）零 marker
//      干扰（'rgb(0, 128, 0)'）。
// https://drafts.csswg.org/css-values-5/#if-notation
const K154_IF_S5_GATE_PIN_JS: &str = r##"
(function () {
  function eq(a, b, m) { if (a !== b) return 'FAIL:' + m + '(' + JSON.stringify(a) + '!=' + JSON.stringify(b) + ')'; return null; }
  var fails = [];
  function chk(r) { if (r) fails.push(r); }
  function stage(name, fn) { try { fn(); } catch (e) { fails.push('STAGE-' + name + ':' + (e && e.message || e)); } }
  function gcs(id, prop) { return getComputedStyle(document.getElementById(id)).getPropertyValue(prop); }
  function mk(styleText, id) {
    var st = document.createElement('style');
    st.textContent = styleText;
    document.head.appendChild(st);
    var d = document.createElement('div');
    d.id = id;
    document.body.appendChild(d);
  }

  stage('C1', function () {
    // m11 判据形：condition style(--x: var(--val)) 真 → var(--true)。
    mk('@mixin --m11(--val, --true, --false) { @result { color: if(style(--x: var(--val)): var(--true); else: var(--false)) } } #c1 { --x: a; @apply --m11(a, green, red); }', 'c1');
    chk(eq(gcs('c1', 'color'), 'rgb(0, 128, 0)', 'C1 m11 true branch'));
  });

  stage('C2', function () {
    // m11b 判据形：condition 假 → else var(--false)。
    mk('@mixin --m11b(--val, --true, --false) { @result { color: if(style(--x: var(--val)): var(--true); else: var(--false)) } } #c2 { --x: a; @apply --m11b(b, red, green); }', 'c2');
    chk(eq(gcs('c2', 'color'), 'rgb(0, 128, 0)', 'C2 m11b else branch'));
  });

  stage('C3', function () {
    // 直写常规属性 if() 无 zwif 凭据 → S5 门照拦 → IACVT → initial 黑。
    mk('#c3 { --x: a; color: if(style(--x: a): green; else: red); }', 'c3');
    chk(eq(gcs('c3', 'color'), 'rgb(0, 0, 0)', 'C3 direct decl gate holds'));
  });

  stage('C4', function () {
    // 自订属性既有面：if() 站 --* 行为不变。
    mk('#c4 { --x: a; --o: if(style(--x: a): green; else: red); }', 'c4');
    chk(eq(gcs('c4', '--o'), 'green', 'C4 custom prop baseline'));
  });

  stage('C5', function () {
    // m10 形蒸馏：@apply 嵌套 var() 常规属性无 if() → 零 marker 干扰。
    mk('@mixin --c5inner(--ic) { @result { color: var(--ic); } } @mixin --c5outer(--oc) { @result { @apply --c5inner(var(--oc)); } } #c5 { @apply --c5outer(green); }', 'c5');
    chk(eq(gcs('c5', 'color'), 'rgb(0, 128, 0)', 'C5 m10 nesting clean'));
  });

  if (fails.length) return 'K154-PINS:' + fails.join(' | ');
  return 'PASS';
})()"##;

#[test]
fn test_k154_if_s5_gate_pins() {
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
        "<html><head><title>k154pins</title></head><body></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("https://wpt.test/css-mixins/pins-k154.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    let verdict = match sandbox.execute(K154_IF_S5_GATE_PIN_JS) {
        Ok(v) => v.value,
        Err(e) => panic!("k154 if S5 gate execute error: {}", e),
    };
    assert_eq!(verdict, "PASS", "k154 if() S5 门窄放开钉测失败：{}", verdict);
}
