// 刀k385（wptfyi-dom，2026-12-14，sanitizer-api 簇 +259P）：审门前置＋政策通道
// ＋runScripts 授权写全机常驻钉。缺陷面：①setHTMLUnsafe 语料面实服务臂
// （part04 trap，part14 plain 臂 hasOwnProperty 门零可达）此前无 options 审定
// ＝unvetted 选项零违规零阻断（unvetted-parser-options 83F 簇根因）；
// ②viaPolicy（branded TrustedHTMLParserOptions / default CPO 产物）误走
// createHTML 转换（#615 vetted options satisfies 语义）＝default-createHTML 页
// 136F＋P2F 2；③parseHTMLUnsafe 净化管线 s-set 分支 raw 串零 TT 转换＝
// empty-config createHTMLCalls 断言红；④createParserOptions extra args 固定
// 三参截断＝「forwards extra arguments」红；⑤runScripts:true 授权写产物脚本
// 体文本被 6.3 exec consult 门当 author sink 转换＝幻影违规「HTMLScriptElement
// text|…」＋执行阻断（zz-k385 probe-b/c/e 五连定谳：转换站点＝exec consult，
// k280 旗窗在 exec 前已降检查无效；part05 _zwUnsafeRunScripts 授权域信任盖章
// 修复）。spec 序：options 审定先于 TT 字符串转换；解析 sink（parseHTMLUnsafe）
// 对 branded TrustedHTML 值 runScripts 免审（「runScripts is not an option」判据
// 面——raw 串走 strict 审门为既有引擎语义，非本刀面）。钉面语境三沙箱分立：
// A 无 default policy（审门 throw 域）、B default 仅 createHTML（转换计数域）、
// C default 双回调（viaPolicy 域）——政策组装形即判据变量，语料各页分页同理。
// https://w3c.github.io/trusted-types/dist/spec/#get-trusted-type-compliant-parser-options-algorithm
// https://github.com/w3c/trusted-types/issues/615
// https://github.com/whatwg/html/pull/12495
// 刀rpvpos（2026-12-22）：sample 按 'report-sample' opt-in 选择性纳入（CSP3
// §6.7.2）——k385 meta 补 token 保 A 组 options 违规 sample 形断言面
// （「sink 名|」空载荷）。

/// 刀k385 钉共用沙箱装配——CSP enforced 种子＋记录式定时器 stub
/// （part175 同款：违规派发 setTimeout(0) task，`__zw_fire` 手动驱动）。
macro_rules! k385_sandbox {
    () => {{
        use std::sync::{Arc, Mutex};
        use zero_script_sandbox::{Sandbox, V8Sandbox};

        let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
            persistent_context: true,
            ..Default::default()
        })
        .unwrap();
        sandbox.execute(generate_js_dom_shim()).unwrap();
        sandbox.execute(
            "globalThis.__zw_pending = {};\
             globalThis.__zw_armed = [];\
             globalThis.__zw_setTimeout = function (id, delay) { globalThis.__zw_armed.push(id); };\
             globalThis.__zw_fire = function () {\
               var armed = globalThis.__zw_armed; globalThis.__zw_armed = [];\
               for (var i = 0; i < armed.length; i++) { globalThis.__zwResolveCallback(armed[i], ''); } };",
        )
        .unwrap();
        let mutations = Arc::new(Mutex::new(Vec::<DomMutation>::new()));
        let dom_html = Arc::new(Mutex::new(
            "<html><head><meta http-equiv=\"Content-Security-Policy\" \
             content=\"require-trusted-types-for 'script' 'report-sample'\"><title>k385</title></head>\
             <body><div id=\"k385page\"></div></body></html>"
                .to_string(),
        ));
        let page_url = Arc::new(Mutex::new("https://wpt.test/sanitizer-api/pins-k385.html".to_string()));
        let canvas_registry = Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
        sandbox
    }};
}

/// A 组（无 default policy——审门 throw 面语境）：①unvetted sanitizer 配置
/// Element/ShadowRoot setHTMLUnsafe → TypeError＋violation exactly-1（sample
/// 「sink 名|」空载荷＝options 违规非字符串违规，blockedURI
/// 'trusted-types-sink'）＋目标零变异；②unvetted runScripts:true → TypeError
/// ＋violation＋脚本不执行；③解析 sink branded 值 runScripts:true 免审直通
/// ＋零违规；④branded TrustedHTMLParserOptions runScripts:true → 零违规＋
/// 脚本执行（授权写信任盖章）；⑤branded sanitizer 配置 → 零违规＋消毒生效。
#[test]
fn unvetted_audit_dispatch_faces_k385() {
    let mut sandbox = k385_sandbox!();
    sandbox
        .execute(
            r#"
globalThis.__k385a = (function () {
  var bad = [];
  var doc = globalThis.document;
  var tt = globalThis.trustedTypes;
  globalThis.__v385 = [];
  doc.addEventListener('securitypolicyviolation', function (e) {
    globalThis.__v385.push({ s: e.sample, b: e.blockedURI, dp: e.disposition });
  });
  globalThis.__k385ran = false;
  function fire() { globalThis.__zw_fire(); }
  function violCount() { fire(); return globalThis.__v385.length; }
  var bpe = tt.createPolicy('k385pe', { createParserOptions: function (o) { return o; } });
  var bph = tt.createPolicy('k385ph', { createHTML: function (s) { return s; } });
  var mk = function () { var d = doc.createElement('div'); doc.body.appendChild(d); return d; };

  // ① unvetted sanitizer 配置 Element 面。
  var e1 = mk();
  var t1 = null;
  try { e1.setHTMLUnsafe('<p id=k385p1>x</p>', { sanitizer: { removeElements: ['span'] } }); }
  catch (err) { t1 = err && err.name; }
  if (t1 !== 'TypeError') bad.push('p1-throw:' + t1);
  if (violCount() !== 1) bad.push('p1-vc:' + globalThis.__v385.length);
  var v1 = globalThis.__v385[globalThis.__v385.length - 1] || {};
  if (v1.s !== 'Element setHTMLUnsafe|') bad.push('p1-sample:' + v1.s);
  if (v1.b !== 'trusted-types-sink') bad.push('p1-blocked:' + v1.b);
  if (e1.innerHTML !== '') bad.push('p1-landed:' + e1.innerHTML);

  // ② ShadowRoot 面（sink 名动态域）。
  var host2 = mk();
  var sr2 = host2.attachShadow({ mode: 'open' });
  var t2 = null;
  try { sr2.setHTMLUnsafe('<p id=k385p2>y</p>', { sanitizer: { removeElements: [] } }); }
  catch (err) { t2 = err && err.name; }
  if (t2 !== 'TypeError') bad.push('p2-throw:' + t2);
  if (violCount() !== 2) bad.push('p2-vc:' + globalThis.__v385.length);
  var v2 = globalThis.__v385[globalThis.__v385.length - 1] || {};
  if (v2.s !== 'ShadowRoot setHTMLUnsafe|') bad.push('p2-sample:' + v2.s);

  // ③ unvetted runScripts:true → TypeError＋violation＋不执行。
  var e3 = mk();
  var t3 = null;
  try { e3.setHTMLUnsafe('<scr' + 'ipt>globalThis.__k385ran = true;<\/scr' + 'ipt>',
    { runScripts: true }); }
  catch (err) { t3 = err && err.name; }
  if (t3 !== 'TypeError') bad.push('p3-throw:' + t3);
  if (violCount() !== 3) bad.push('p3-vc:' + globalThis.__v385.length);
  var v3 = globalThis.__v385[globalThis.__v385.length - 1] || {};
  if (v3.s !== 'Element setHTMLUnsafe|') bad.push('p3-sample:' + v3.s);
  if (globalThis.__k385ran !== false) bad.push('p3-ran');

  // ④ 解析 sink branded 值 runScripts:true 免审（非 author-supplied，语料
  // 「TrustedHTML with runScripts true is allowed」判据面）＋零违规。
  var th4 = bph.createHTML('<p id=k385p4>z</p>');
  var vc4 = globalThis.__v385.length;
  var d4 = null;
  var t4 = null;
  try { d4 = globalThis.Document.parseHTMLUnsafe(th4, { runScripts: true }); }
  catch (err) { t4 = err && err.name; }
  if (t4 !== null) bad.push('p4-throw:' + t4);
  if (!d4 || !d4.querySelector('#k385p4')) bad.push('p4-parse');
  if (violCount() !== vc4) bad.push('p4-viol:' + (globalThis.__v385.length - vc4));

  // ⑤ branded runScripts:true → 零违规＋脚本执行（part05 信任盖章面）。
  var brs = bpe.createParserOptions({ runScripts: true });
  var e5 = mk();
  var t5 = null;
  try { e5.setHTMLUnsafe('<scr' + 'ipt>globalThis.__k385ran = true;<\/scr' + 'ipt>', brs); }
  catch (err) { t5 = err && err.name; }
  if (t5 !== null) bad.push('p5-throw:' + t5);
  if (violCount() !== 3) bad.push('p5-viol:' + globalThis.__v385.length);
  if (globalThis.__k385ran !== true) bad.push('p5-notran');

  // ⑥ branded sanitizer 配置 → 零违规＋消毒生效。
  var bsan = bpe.createParserOptions({ sanitizer: { removeElements: ['span'] } });
  var e6 = mk();
  var t6 = null;
  try { e6.setHTMLUnsafe('<div id=k385w><span id=k385i></span></div>', bsan); }
  catch (err) { t6 = err && err.name; }
  if (t6 !== null) bad.push('p6-throw:' + t6);
  if (violCount() !== 3) bad.push('p6-viol:' + globalThis.__v385.length);
  if (e6.querySelector('#k385i') !== null) bad.push('p6-span');
  if (e6.querySelector('#k385w') === null) bad.push('p6-div');

  return bad.length === 0 ? { ok: true } : { ok: false, bad: bad.join('|') };
})();
"#,
        )
        .unwrap();
    let verdict = sandbox.execute("JSON.stringify(globalThis.__k385a)").unwrap().value;
    assert!(
        verdict.contains("\"ok\":true"),
        "刀k385 A 组（unvetted 审门违规派发/解析 sink runScripts 免审/branded 授权写）：{}",
        verdict
    );
}

/// B 组（default policy 仅 createHTML——转换计数域，语料
/// default-createHTML 页政策组装形）：①setHTMLUnsafe raw 串＋empty sanitizer
/// config → createHTML 恰好一次＋内容正常落位；②raw 串＋无 options →
/// createHTML 恰好一次（default 转换基线面）；③Document.parseHTMLUnsafe raw
/// 串＋empty config → createHTML 恰好一次（part13 s-set 分支 TT 转换面）。
#[test]
fn empty_config_createhtml_faces_k385() {
    let mut sandbox = k385_sandbox!();
    sandbox
        .execute(
            r#"
globalThis.__k385b = (function () {
  var bad = [];
  var doc = globalThis.document;
  var tt = globalThis.trustedTypes;
  globalThis.__htmlCalls = 0;
  tt.createPolicy('default', {
    createHTML: function (s) { globalThis.__htmlCalls++; return s; },
  });
  var mk = function () { var d = doc.createElement('div'); doc.body.appendChild(d); return d; };

  // ① setHTMLUnsafe＋empty config → createHTML 一次＋落位。
  var e1 = mk();
  var c1 = globalThis.__htmlCalls;
  var t1 = null;
  try { e1.setHTMLUnsafe('<div id=k385w1><span id=k385i1></span></div>', { sanitizer: {} }); }
  catch (err) { t1 = err && err.name; }
  if (t1 !== null) bad.push('p1-throw:' + t1);
  if (globalThis.__htmlCalls - c1 !== 1) bad.push('p1-calls:' + (globalThis.__htmlCalls - c1));
  if (e1.querySelector('#k385w1') === null) bad.push('p1-div');
  if (e1.querySelector('#k385i1') === null) bad.push('p1-span');

  // ② 无 options raw 串 → createHTML 一次（default 转换基线）。
  var e2 = mk();
  var c2 = globalThis.__htmlCalls;
  var t2 = null;
  try { e2.setHTMLUnsafe('<div id=k385w2></div>'); }
  catch (err) { t2 = err && err.name; }
  if (t2 !== null) bad.push('p2-throw:' + t2);
  if (globalThis.__htmlCalls - c2 !== 1) bad.push('p2-calls:' + (globalThis.__htmlCalls - c2));
  if (e2.querySelector('#k385w2') === null) bad.push('p2-div');

  // ③ parseHTMLUnsafe＋empty config → createHTML 一次（s-set 分支转换面）。
  var c3 = globalThis.__htmlCalls;
  var d3 = null;
  var t3 = null;
  try { d3 = globalThis.Document.parseHTMLUnsafe('<div id=k385w3><span id=k385i3></span></div>',
    { sanitizer: {} }); }
  catch (err) { t3 = err && err.name; }
  if (t3 !== null) bad.push('p3-throw:' + t3);
  if (globalThis.__htmlCalls - c3 !== 1) bad.push('p3-calls:' + (globalThis.__htmlCalls - c3));
  if (!d3 || d3.querySelector('#k385w3') === null) bad.push('p3-div');

  return bad.length === 0 ? { ok: true } : { ok: false, bad: bad.join('|') };
})();
"#,
        )
        .unwrap();
    let verdict = sandbox.execute("JSON.stringify(globalThis.__k385b)").unwrap().value;
    assert!(
        verdict.contains("\"ok\":true"),
        "刀k385 B 组（empty-config／无 options raw 串 createHTML 恰好一次）：{}",
        verdict
    );
}

/// C 组（default policy 双回调——viaPolicy 域）：①viaPolicy（branded 产物）
/// 跳 default policy createHTML（createHTMLCalls 增量 0，#615 satisfies 语义）
/// ＋消毒生效＋零违规；②createParserOptions extra args 全量透传（policy 方法
/// 直调第 4+ 参原样达回调——side-channel 捕获判据，政策包装层把数组产物
/// 对象化属既有语义非本刀面）。
#[test]
fn via_policy_extra_args_faces_k385() {
    let mut sandbox = k385_sandbox!();
    sandbox
        .execute(
            r#"
globalThis.__k385c = (function () {
  var bad = [];
  var doc = globalThis.document;
  var tt = globalThis.trustedTypes;
  globalThis.__v385c = [];
  doc.addEventListener('securitypolicyviolation', function (e) {
    globalThis.__v385c.push({ s: e.sample });
  });
  globalThis.__htmlCalls = 0;
  globalThis.__extraArgs = null;
  tt.createPolicy('default', {
    createHTML: function (s) { globalThis.__htmlCalls++; return s; },
    createParserOptions: function (o) { return o; },
  });
  var mk = function () { var d = doc.createElement('div'); doc.body.appendChild(d); return d; };

  // ① viaPolicy：branded 产物跳 createHTML。
  var brs = tt.defaultPolicy.createParserOptions({ sanitizer: { removeElements: ['span'] } });
  var e1 = mk();
  var c1 = globalThis.__htmlCalls;
  var t1 = null;
  try { e1.setHTMLUnsafe('<div id=k385w4><span id=k385i4></span></div>', brs); }
  catch (err) { t1 = err && err.name; }
  if (t1 !== null) bad.push('p1-throw:' + t1);
  if (globalThis.__htmlCalls !== c1) bad.push('p1-createhtml:' + (globalThis.__htmlCalls - c1));
  if (e1.querySelector('#k385i4') !== null) bad.push('p1-span');
  if (e1.querySelector('#k385w4') === null) bad.push('p1-div');
  if (globalThis.__v385c.length !== 0) bad.push('p1-viol:' + globalThis.__v385c.length);

  // ② extra args 透传（policy 方法直调，side-channel 捕获）。
  globalThis.__extraArgs = null;
  var pol2 = tt.createPolicy('k385x', {
    createParserOptions: function () {
      globalThis.__extraArgs = Array.prototype.slice.call(arguments);
      return { ok: 1 };
    },
  });
  pol2.createParserOptions({ a: 1 }, 'arg1', 42, { extra: true });
  var got = globalThis.__extraArgs;
  if (!got || got.length !== 4) bad.push('p2-len:' + (got && got.length));
  if (got && got[1] !== 'arg1') bad.push('p2-arg1:' + got[1]);
  if (got && got[2] !== 42) bad.push('p2-arg2:' + got[2]);
  if (got && (!got[3] || got[3].extra !== true)) bad.push('p2-extra');

  return bad.length === 0 ? { ok: true } : { ok: false, bad: bad.join('|') };
})();
"#,
        )
        .unwrap();
    let verdict = sandbox.execute("JSON.stringify(globalThis.__k385c)").unwrap().value;
    assert!(
        verdict.contains("\"ok\":true"),
        "刀k385 C 组（viaPolicy 跳 createHTML/extra args 透传）：{}",
        verdict
    );
}
