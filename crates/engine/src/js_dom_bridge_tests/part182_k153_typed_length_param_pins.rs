// k153 css-mixins typed <length> 参数计算值代入钉测（2026-11-29）
// corpus 形蒸馏：WPT css/css-mixins/mixins/mixin-parameters.html m8
//『var() resolves typed parameters』＋ m15『var() typed default parameters
// are resolved against the element』——typed type(<length>) 实参/缺省此前
// 仅 token canonical 化（1.0em→1em）不按元素 font-size 解算。face＝展开站
// 绑定值 `/* zwmt */` 尾注（parse 期无元素语境）＋ style-system gather 后
// 表级计算（应用元素级联 font-size 胜者窄解 px；typed 强制失败删键＝
// guaranteed-invalid 不绑定语义）。钉面六向：
//   B1 m8 判据形——@result font-size:10px 语境 1.0em → '10px'；
//   B2 m15 缺省形——元素级 font-size:12px ＋缺省 1em → '12px'；
//   B3 px 直传——16px 元素实参 5px → '5px'；
//   B4 em 按元素自身 font——20px 元素 1em → '20px'（≠父 16px 近似）；
//   B5 非法值 IACVT——type(<length>) 实参 'junk' → 绑定删 → var 消费者
//      guaranteed-invalid → gCS ''；
//   B6 calc 形——calc(1em + 2px) @10px → '12px'。
// https://drafts.csswg.org/css-mixins-1/#mixin-arguments
const K153_TYPED_LENGTH_PARAM_PIN_JS: &str = r##"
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

  stage('B1', function () {
    // m8 判据形：@result 自带 font-size:10px——级联胜者即 10px。
    mk('@mixin --b8m(--my-length type(<length>)) { @result { font-size: 10px; --some-length: var(--my-length); } } #b8 { @apply --b8m(1.0em); }', 'b8');
    chk(eq(gcs('b8', '--some-length'), '10px', 'B1 m8 shape'));
  });

  stage('B2', function () {
    // m15 缺省形：元素级 font-size:12px ＋ typed 缺省 1em。
    mk('@mixin --b15m(--my-length type(<length>): 1em) { @result { --some-length: var(--my-length); } } #b15 { font-size: 12px; @apply --b15m(); }', 'b15');
    chk(eq(gcs('b15', '--some-length'), '12px', 'B2 m15 default shape'));
  });

  stage('B3', function () {
    mk('@mixin --b3m(--l type(<length>)) { @result { --out: var(--l); } } #b3 { @apply --b3m(5px); }', 'b3');
    chk(eq(gcs('b3', '--out'), '5px', 'B3 px passthrough'));
  });

  stage('B4', function () {
    // em 按元素自身 font-size（父 16px 近似会得 16px——判据 20px）。
    mk('@mixin --b4m(--l type(<length>)) { @result { --out: var(--l); } } #b4 { font-size: 20px; @apply --b4m(1em); }', 'b4');
    chk(eq(gcs('b4', '--out'), '20px', 'B4 em against own font'));
  });

  stage('B5', function () {
    // typed 强制失败（'junk' 非 <length>）→ 绑定删 → var 消费者
    // guaranteed-invalid → gCS ''（DF-2 空串序列化面）。
    mk('@mixin --b5m(--l type(<length>)) { @result { --out: var(--l); } } #b5 { @apply --b5m(junk); }', 'b5');
    chk(eq(gcs('b5', '--out'), '', 'B5 illegal value IACVT'));
  });

  stage('B6', function () {
    mk('@mixin --b6m(--l type(<length>)) { @result { font-size: 10px; --out: var(--l); } } #b6 { @apply --b6m(calc(1em + 2px)); }', 'b6');
    chk(eq(gcs('b6', '--out'), '12px', 'B6 calc form'));
  });

  if (fails.length) return 'K153-PINS:' + fails.join(' | ');
  return 'PASS';
})()"##;

#[test]
fn test_k153_typed_length_param_pins() {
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
        "<html><head><title>k153pins</title></head><body></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("https://wpt.test/css-mixins/pins-k153.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    let verdict = match sandbox.execute(K153_TYPED_LENGTH_PARAM_PIN_JS) {
        Ok(v) => v.value,
        Err(e) => panic!("k153 typed length param execute error: {}", e),
    };
    assert_eq!(verdict, "PASS", "k153 typed <length> 参数计算值代入钉测失败：{}", verdict);
}
