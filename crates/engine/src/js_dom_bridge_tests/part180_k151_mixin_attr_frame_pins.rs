// k151 css-mixins @mixin 体 attr() 帧作用域钉测（2026-11-28）
// corpus 形蒸馏：WPT css/css-mixins/mixins/mixin-parameters.html m7
//『var() can be accessed from attributes』——`color: attr(color-attr
// type(<color>))` 在 @mixin @result 体内，属性值 `var(--my-color)` 为运行时
// 来源文本，逃过展开期 var 改名站；此前 type(<color>) 直查属性值 "var(...)"
// 文法拒 → 声明丢弃 → 初始黑。face＝展开站 attr 声明帧链尾注（`/* zwmx{n} */`）
// ＋ pre-cascade attr 站 Mixin 域通道（Syntax 型别属性值 splice＋帧改名，
// 续解经 4.5 var 站消费改名绑定）。钉面五向：
//   D1 m7 判据形——@apply --m7(green) 属性值 var(--my-color) → gCS 绿；
//   D2 元素级直解——属性值 var(--elem-var)（非帧键）→ 元素级值；
//   D3 属性缺失 IACVT——无 color-attr 属性 → 初始（声明丢弃）；
//   D4 参数遮蔽——元素级同名 --my-color 与参数并存 → 参数胜（作用域遮蔽）；
//   D5 字面内容不受扰——属性值纯字面 "red"（无替换词）→ 直查绿→rgb 形。
// https://drafts.csswg.org/css-mixins-1/#mixin-arguments
const K151_MIXIN_ATTR_FRAME_PIN_JS: &str = r##"
(function () {
  function eq(a, b, m) { if (a !== b) return 'FAIL:' + m + '(' + JSON.stringify(a) + '!=' + JSON.stringify(b) + ')'; return null; }
  var fails = [];
  function chk(r) { if (r) fails.push(r); }
  function stage(name, fn) { try { fn(); } catch (e) { fails.push('STAGE-' + name + ':' + (e && e.message || e)); } }
  function gcs(id) { return getComputedStyle(document.getElementById(id)).color; }

  stage('D1', function () {
    var st = document.createElement('style');
    st.textContent = '@mixin --m7(--my-color) { @result { color: attr(color-attr type(<color>)); } } #e7 { @apply --m7(green); }';
    document.head.appendChild(st);
    var d = document.createElement('div');
    d.id = 'e7';
    d.setAttribute('color-attr', 'var(--my-color)');
    document.body.appendChild(d);
    chk(eq(gcs('e7'), 'rgb(0, 128, 0)', 'D1 m7 judge shape'));
  });

  stage('D2', function () {
    var st = document.createElement('style');
    st.textContent = '@mixin --m9(--c) { @result { color: attr(color-attr type(<color>)); } }'
      + ' #e9 { --elem-var: rgb(0, 0, 255); @apply --m9(junk); }';
    document.head.appendChild(st);
    var d = document.createElement('div');
    d.id = 'e9';
    d.setAttribute('color-attr', 'var(--elem-var)');
    document.body.appendChild(d);
    chk(eq(gcs('e9'), 'rgb(0, 0, 255)', 'D2 element-level var passthrough'));
  });

  stage('D3', function () {
    var st = document.createElement('style');
    st.textContent = '@mixin --m10(--c) { @result { color: attr(color-attr type(<color>)); } } #e10 { @apply --m10(green); }';
    document.head.appendChild(st);
    var d = document.createElement('div');
    d.id = 'e10';
    // 无 color-attr 属性 → IACVT → 初始。
    document.body.appendChild(d);
    chk(eq(gcs('e10'), 'rgb(0, 0, 0)', 'D3 missing attr IACVT'));
  });

  stage('D4', function () {
    var st = document.createElement('style');
    st.textContent = '@mixin --m11(--my-color) { @result { color: attr(color-attr type(<color>)); } }'
      + ' #e11 { --my-color: rgb(255, 0, 0); @apply --m11(rgb(0, 128, 0)); }';
    document.head.appendChild(st);
    var d = document.createElement('div');
    d.id = 'e11';
    d.setAttribute('color-attr', 'var(--my-color)');
    document.body.appendChild(d);
    chk(eq(gcs('e11'), 'rgb(0, 128, 0)', 'D4 param shadows element-level'));
  });

  stage('D5', function () {
    var st = document.createElement('style');
    st.textContent = '@mixin --m12(--c) { @result { color: attr(color-attr type(<color>)); } } #e12 { @apply --m12(x); }';
    document.head.appendChild(st);
    var d = document.createElement('div');
    d.id = 'e12';
    d.setAttribute('color-attr', 'rgb(0, 128, 0)');
    document.body.appendChild(d);
    chk(eq(gcs('e12'), 'rgb(0, 128, 0)', 'D5 literal attr content'));
  });

  if (fails.length) return 'K151-PINS:' + fails.join(' | ');
  return 'PASS';
})()"##;

#[test]
fn test_k151_mixin_attr_frame_pins() {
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
        "<html><head><title>k151pins</title></head><body></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("https://wpt.test/css-mixins/pins-k151.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    let verdict = match sandbox.execute(K151_MIXIN_ATTR_FRAME_PIN_JS) {
        Ok(v) => v.value,
        Err(e) => panic!("k151 mixin attr frame execute error: {}", e),
    };
    assert_eq!(verdict, "PASS", "k151 @mixin 体 attr() 帧作用域钉测失败：{}", verdict);
}
