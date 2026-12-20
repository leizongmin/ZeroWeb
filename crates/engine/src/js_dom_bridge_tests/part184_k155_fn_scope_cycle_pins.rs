// k155 custom function 调用环判按实例身份钉测（2026-11-29）
// corpus 形蒸馏：WPT css/css-mixins/functions/function-shadow.html
//『Function with same name in different scopes』——外层 shadow 定义
// --a(){result: 24px}＋--b(){result: --a()}；内层 shadow 定义
// --a(){result: --b()}。词法链 s2 --a → s1 --b → s1 --a 合法互调
//（判据注释「Nothing is in a cycle here」），此前环判按**名字**判重
//（call_stack.iter().any(|n| n == name)）→ 栈 [--a(s2), --b] 重扫
// lookup(--a) 命中 s1 异实例同名 → 误判重入 → Cycle → IACVT → got ''。
// face＝环判按函数实例（表内规则引用地址；collect 后只读地址稳定；
// 同表同名 lookup 地址恒同＝真环重入照判）。
// declarative shadow 走初始文档路径物化（片段路径 opt-in 不物化——
// whatwg/dom#831，探针页 probe-k155-nested-shadow.html 同证）。
// https://drafts.csswg.org/css-mixins-1/#invalid-at-substitution
// https://drafts.csswg.org/css-shadow-1/#css-tree-scoped-reference
const K155_FN_SCOPE_CYCLE_PIN_JS: &str = r##"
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
    // 判据形原样（初始文档承载）：双层嵌套 shadow 同名互调 → s1 --a = 24px。
    var outer = document.getElementById('outer1');
    if (!outer) { fails.push('FAIL:D1 no outer1'); return; }
    var sr1 = outer.shadowRoot;
    if (!sr1) { fails.push('FAIL:D1 no sr1'); return; }
    var sr2 = sr1.querySelector('.h2').shadowRoot;
    if (!sr2) { fails.push('FAIL:D1 no sr2'); return; }
    var t = sr2.querySelector('.tg');
    chk(eq(gv(t, '--actual'), '24px', 'D1 cross-scope mutual call'));
  });

  stage('D2', function () {
    // 真环保持：同表 --f→--g→--f → Cycle → IACVT → 表缺席 ''。
    mk('@function --f() { result: --g(); } @function --g() { result: --f(); } #d2 { --actual: --f(); }', 'd2');
    chk(eq(gv(document.getElementById('d2'), '--actual'), '', 'D2 true cycle stays IACVT'));
  });

  stage('D3', function () {
    // 单层 shadow 同名遮蔽（初始文档承载）：shadow 内 --aa=12px 遮文档。
    var outer = document.getElementById('outer3');
    if (!outer) { fails.push('FAIL:D3 no outer3'); return; }
    var sr = outer.shadowRoot;
    if (!sr) { fails.push('FAIL:D3 no shadow root'); return; }
    chk(eq(gv(sr.querySelector('.t3'), '--v'), '12px', 'D3 shadow scope shadowing'));
  });

  stage('D4', function () {
    // 文档域同名直调：#d4 { --v: --aa() } 走文档表 --aa=7px
    //（≠D3 shadow 内 12px——同表异 scope 遮蔽互证）。
    mk('#d4 { --v: --aa(); }', 'd4');
    chk(eq(gv(document.getElementById('d4'), '--v'), '7px', 'D4 doc-scope direct call'));
  });

  if (fails.length) return 'K155-PINS:' + fails.join(' | ');
  return 'PASS';
})()"##;

#[test]
fn test_k155_fn_scope_cycle_pins() {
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
        "<html><head><title>k155pins</title><style>@function --aa() { result: 7px; }</style></head><body>\
         <div id=\"outer1\"><template shadowrootmode=open>\
         <style>@function --a() { result: 24px; } @function --b() { result: --a(); }</style>\
         <div class=\"h2\"><template shadowrootmode=open>\
         <style>@function --a() { result: --b(); } .tg { --actual: --a(); }</style>\
         <div class=\"tg\"></div>\
         </template></div>\
         </template></div>\
         <div id=\"outer3\"><template shadowrootmode=open>\
         <style>@function --aa() { result: 12px; } .t3 { --v: --aa(); }</style>\
         <div class=\"t3\"></div>\
         </template></div>\
         <div id=\"d2\"></div>\
         <div id=\"d4\"></div>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("https://wpt.test/css-mixins/pins-k155.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    let verdict = match sandbox.execute(K155_FN_SCOPE_CYCLE_PIN_JS) {
        Ok(v) => v.value,
        Err(e) => panic!("k155 fn scope cycle execute error: {}", e),
    };
    assert_eq!(verdict, "PASS", "k155 调用环判实例身份钉测失败：{}", verdict);
}
