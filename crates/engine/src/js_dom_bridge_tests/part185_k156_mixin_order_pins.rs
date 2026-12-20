// k156 @apply 展开体顶层交错序钉测（2026-11-29）
// corpus 形蒸馏：WPT css/css-mixins/mixins/mixin-conditionals.html
//『Bare locals overriding earlier conditional-wrapped locals』（m5）——
// 裸局部 `--some-color: green` 源序居条件组（@media pink／@supports
// fuchsia）**后**，须按 css-mixins-1 §4.1「at the conditional group
// rule's location」就地生效、§4「declarations appearing later win」
// last-wins。此前 expand_apply 整段 compile_at_body 桶化（declarations/
// nested/nested_at 三桶无交错位）→ 声明桶先、条件组桶后发射 → fuchsia
// 末位胜（got rgb(255,0,255)）。
// face＝展开体顶层按源序切段（顶层 AtKeyword 项为段界）逐段编译按序
// 拼接；声明全前置形（m1/m3/m4/m6）切段后拼接序与桶序逐位恒等。
// https://drafts.csswg.org/css-mixins-1/#conditional-rules
const K156_MIXIN_ORDER_PIN_JS: &str = r##"
(function () {
  function eq(a, b, m) { if (a !== b) return 'FAIL:' + m + '(' + JSON.stringify(a) + '!=' + JSON.stringify(b) + ')'; return null; }
  var fails = [];
  function chk(r) { if (r) fails.push(r); }
  function stage(name, fn) { try { fn(); } catch (e) { fails.push('STAGE-' + name + ':' + (e && e.message || e)); } }
  function gv(el, p) { return getComputedStyle(el).getPropertyValue(p); }
  function mk(styleText, id) {
    var st = document.createElement('style');
    st.textContent = styleText;
    document.head.appendChild(st);
    var d = document.createElement('div');
    d.id = id;
    document.body.appendChild(d);
  }

  stage('D1', function () {
    // 判据形原样（m5 蒸馏）：条件组后裸局部 last-wins → green。
    mk('@mixin --m5p() { @media all { --c: pink; } @supports (color: green) { --c: fuchsia; } --c: green; @result { color: var(--c); } } #d1 { @apply --m5p; }', 'd1');
    chk(eq(gv(document.getElementById('d1'), 'color'), 'rgb(0, 128, 0)', 'D1 bare local after conditionals'));
  });

  stage('D2', function () {
    // 声明前置形（m3 蒸馏）：桶序＝源序恒等形零漂移 → green＋blue。
    mk('@mixin --m3p() { --c: red; @media all { --c: green; } @supports (color: green) { --o: blue; } @result { color: var(--c); --custom-property: var(--o); } } #d2 { @apply --m3p; }', 'd2');
    var e2 = document.getElementById('d2');
    chk(eq(gv(e2, 'color'), 'rgb(0, 128, 0)', 'D2 decls-first color'));
    chk(eq(gv(e2, '--custom-property'), 'blue', 'D2 decls-first custom property'));
  });

  stage('D3', function () {
    // @result 多臂＋条件组（m1 蒸馏）：各条件组臂按源序浮出 → green＋exists。
    mk('@mixin --m1p() { @result { color: red; --cp: wrong; } @media all { @result { color: green; } } @supports (color: green) { @result { --cp: exists; } } } #d3 { @apply --m1p; }', 'd3');
    var e3 = document.getElementById('d3');
    chk(eq(gv(e3, 'color'), 'rgb(0, 128, 0)', 'D3 multi-result color'));
    chk(eq(gv(e3, '--cp'), 'exists', 'D3 multi-result custom property'));
  });

  stage('D4', function () {
    // @apply 语句形居条件组后（恒等形守卫）：尾段展开不破 → 尾胜 blue。
    mk('@mixin --innerp() { @result { --c: blue; } } @mixin --outerp() { @media all { @result { --c: pink; } } @apply --innerp; } #d4 { @apply --outerp; }', 'd4');
    chk(eq(gv(document.getElementById('d4'), '--c'), 'blue', 'D4 apply-statement after conditional'));
  });

  if (fails.length) return 'K156-PINS:' + fails.join(' | ');
  return 'PASS';
})()"##;

#[test]
fn test_k156_mixin_order_pins() {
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
        "<html><head><title>k156pins</title></head><body></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("https://wpt.test/css-mixins/pins-k156.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    let verdict = match sandbox.execute(K156_MIXIN_ORDER_PIN_JS) {
        Ok(v) => v.value,
        Err(e) => panic!("k156 mixin order execute error: {}", e),
    };
    assert_eq!(verdict, "PASS", "k156 展开体交错序钉测失败：{}", verdict);
}
