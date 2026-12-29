// 刀122a（wptfyi-dom s10k141→s10k142 翻转窗，2026-12-02）钉面：registries 簇
// 克隆/域印/升级走查六面修复的常驻回归。
//
// 背景（电池 A/B 与 zz 探针定谳，探针页按刀①协议用后即删、本钉测为常驻载体）：
// ① R145 槽位修正——刀⑧ createElement 创建时点 own 印（主文档 global）对
//    template contents 域产物是建模伪影（innerHTML 重建经主文档 createElement
//    创建），刀122a E6 槽传递把伪影 glob 带上克隆后 resolve 槽早退越过程 noBc
//    域回落（ShadowRoot-init-customElementRegistry test12 assert host null 翻
//    红面）。修正＝R145 克隆产物槽位与 `_zwCeNoBc` 印同域落 null（part04）。
// ② E6 槽传递——own 槽（显式 option/null 印/scoped 实例）随克隆直传；
//    attribute.html 克隆案断言面。
// ③ R168 裸属性——`customelementregistry` 无值属性（`<body customelementregistry>`）
//    旧 regex 强制 `=` 恒 miss；值组可选后 iframe body 视图树根直印 null。
// ④ E9 body 视图重路由——iframe docElement.setHTMLUnsafe 解析物经
//    `doc.body.innerHTML` 路由进 body 视图（docEl.childNodes 附加臂对查询不可达）。
// ⑤ per-realm define 走查——iframe doc plain 域元素 define 后 `_zwCeRealmDefineUpgradeWalk`
//    升级（constructor test during=构造器真实运行，语料 attribute.html C 面）。
// ⑥ iframe 工厂 own cloneNode 槽传递（part05 `_zwIframeCreateElement` 字面量）。
//
// spec：
// https://dom.spec.whatwg.org/#concept-node-clone
// https://html.spec.whatwg.org/multipage/dom.html#template-contents-owner-document
// https://html.spec.whatwg.org/multipage/custom-elements.html#custom-elements-scoped-registries

const K122_REGISTRIES_CLONE_PINS_JS: &str = r#"
globalThis.__p = [];
try { (function () {
  // ①② R145 槽位修正 + E6 null 传递（ShadowRoot-init test12 面）：contents 克隆
  //    宿主 registry null；再克隆保持 null（E6 对 nullM 源直传）。
  var tpl = document.createElement('template');
  tpl.innerHTML = '<div></div>';
  var host = tpl.content.cloneNode(true).firstChild;
  globalThis.__p.push('c1:' + (host && host.customElementRegistry === null ? 'null' : 'BAD'));
  var sr = host && host.attachShadow ? host.attachShadow({ mode: 'open', customElementRegistry: null, clonable: true }) : null;
  globalThis.__p.push('c2:' + (sr && sr.customElementRegistry === null ? 'null' : 'BAD'));
  var cloneHost = host.cloneNode(true);
  globalThis.__p.push('c3:' + (cloneHost && cloneHost.customElementRegistry === null ? 'null' : 'BAD'));
  // ③ E6 显式 null 槽传递（attribute.html 克隆案面）。
  var nullEl = document.createElement('div', { customElementRegistry: null });
  var nullClone = nullEl.cloneNode(false);
  globalThis.__p.push('c4:' + (nullClone && nullClone.customElementRegistry === null ? 'null' : 'BAD'));
  // ④ E6 scoped 实例槽传递：克隆保持同一 scoped 实例身份。
  var scopedReg = new CustomElementRegistry();
  var scopedEl = document.createElement('div', { customElementRegistry: scopedReg });
  var scopedClone = scopedEl.cloneNode(false);
  globalThis.__p.push('c5:' + (scopedClone && scopedClone.customElementRegistry === scopedReg ? 'same' : 'BAD'));
  // ⑤ 刀⑧ 创建时点 plain 印守卫：主文档 createElement 产物 global（零回归面）。
  globalThis.__p.push('c6:' + (document.createElement('div').customElementRegistry === window.customElements ? 'global' : 'BAD'));
  // ⑥ E6 glob 传递守卫：主文档元素克隆落 global（walk/槽双路径同值）。
  globalThis.__p.push('c7:' + (document.createElement('div').cloneNode(true).customElementRegistry === window.customElements ? 'global' : 'BAD'));
})(); } catch (fatalK122a) {
  globalThis.__p.push('FATAL-A:' + (fatalK122a && fatalK122a.message));
}
try { (function () {
  // ⑦ R168 裸属性 + body 视图（probe7 面）：srcdoc `<body customelementregistry>`
  //    裸属性（无 =值）→ body 视图 resolve null。
  var d1 = document.getElementById('k122-srcdoc').contentDocument;
  if (!d1) { globalThis.__p.push('r1:nodoc'); return; }
  var b1 = d1.body;
  globalThis.__p.push('r1:' + (b1 && b1.getAttribute && b1.getAttribute('customelementregistry') != null ? 'attr' : 'BAD'));
  var qb = d1.querySelector('body');
  globalThis.__p.push('r2:' + (qb && qb.customElementRegistry === null ? 'null' : 'BAD'));
  // ⑧④ E9 body 视图重路由 + A 面：docElement.setHTMLUnsafe 解析物查询可达、registry null。
  var f2 = document.createElement('iframe');
  document.body.appendChild(f2);
  var d2 = f2.contentDocument, w2 = f2.contentWindow;
  if (!d2 || !w2) { globalThis.__p.push('r3:nowin'); return; }
  d2.documentElement.setHTMLUnsafe('<div customelementregistry></div>');
  var q2 = d2.querySelector('div');
  globalThis.__p.push('r3:' + (q2 && q2.customElementRegistry === null ? 'null' : (q2 ? 'BAD' : 'miss')));
  // ⑨⑥ iframe 工厂 own cloneNode 槽传递（probe9 B2 面）。
  var f3 = document.createElement('iframe');
  document.body.appendChild(f3);
  var d3 = f3.contentDocument, w3 = f3.contentWindow;
  if (!d3 || !w3) { globalThis.__p.push('r4:nowin'); return; }
  var el3 = d3.createElement('div', { customElementRegistry: null });
  var cl3 = el3.cloneNode(false);
  globalThis.__p.push('r4:' + (cl3 && cl3.customElementRegistry === null ? 'null' : 'BAD'));
  // ⑩⑤ per-realm define 存量升级走查（attribute.html constructor 面）：iframe doc
  //    body 视图既有 `<a-b>` 元素（无 customelementregistry 属性——null 钉扎抑制
  //    面归 ⑨ 反例域），per-realm define 后走查升级（ctor 体真实运行＝during 面）。
  var f4 = document.createElement('iframe');
  document.body.appendChild(f4);
  var d4 = f4.contentDocument, w4 = f4.contentWindow;
  if (!d4 || !w4) { globalThis.__p.push('r5:nowin'); return; }
  d4.body.setHTMLUnsafe('<a-b></a-b>');
  var during = 'NEVER';
  try {
    w4.__zzAB = class extends w4.HTMLElement {
      constructor() { super(); during = 'RAN'; }
    };
    w4.customElements.define('a-b', w4.__zzAB);
  } catch (eDef122) { globalThis.__p.push('r5:EDEF:' + (eDef122 && eDef122.message)); return; }
  var q4 = d4.querySelector('a-b');
  globalThis.__p.push('r5:' + (q4 && q4.constructor === w4.__zzAB && during === 'RAN' ? 'upgraded' : (q4 ? 'BAD' : 'miss')));
})(); } catch (fatalK122b) {
  globalThis.__p.push('FATAL-B:' + (fatalK122b && fatalK122b.message));
}
globalThis.__p.join('|');
"#;

#[test]
fn k122_registries_clone_pins() {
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
        "<html><body><div id=\"anchor\"></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("https://zero.test/k122".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "var frame = document.createElement('iframe');\
             frame.id = 'k122-srcdoc';\
             frame.srcdoc = '<!doctype html><body customelementregistry id=bx><div id=sd></div></body>';\
             document.body.appendChild(frame);",
        )
        .unwrap();
    sandbox.execute("0").unwrap();

    let out = sandbox
        .execute(K122_REGISTRIES_CLONE_PINS_JS)
        .unwrap()
        .value;

    let segs: Vec<&str> = out.split('|').collect();
    assert_eq!(segs.len(), 12, "钉面段数: {}", out);
    for (i, seg) in segs.iter().enumerate() {
        assert!(
            !seg.contains("BAD") && !seg.starts_with("FATAL") && seg.rsplit(':').next() != Some("miss"),
            "钉面 {} 翻红: {}（全量: {}）",
            i + 1,
            seg,
            out
        );
    }
    assert_eq!(segs[0], "c1:null", "① R145 contents 克隆宿主 null（ShadowRoot-init test12 面）: {}", out);
    assert_eq!(segs[1], "c2:null", "② attachShadow null 根 getter null: {}", out);
    assert_eq!(segs[2], "c3:null", "③ E6 nullM 源再克隆保持 null: {}", out);
    assert_eq!(segs[3], "c4:null", "④ E6 显式 null 槽传递: {}", out);
    assert_eq!(segs[4], "c5:same", "⑤ E6 scoped 实例身份传递: {}", out);
    assert_eq!(segs[5], "c6:global", "⑥ 刀⑧ plain 创建印守卫: {}", out);
    assert_eq!(segs[6], "c7:global", "⑦ 主文档元素克隆 global 守卫: {}", out);
    assert_eq!(segs[7], "r1:attr", "⑧ R168 裸属性可读（iframe body 视图）: {}", out);
    assert_eq!(segs[8], "r2:null", "⑨ R168 body 视图 resolve null: {}", out);
    assert_eq!(segs[9], "r3:null", "⑩ E9 body 视图重路由＋null 域（probe9 A 面）: {}", out);
    assert_eq!(segs[10], "r4:null", "⑪ iframe 工厂 cloneNode null 槽传递（probe9 B 面）: {}", out);
    assert_eq!(segs[11], "r5:upgraded", "⑫ per-realm define 存量升级走查（ctor 体真实运行）: {}", out);
}
