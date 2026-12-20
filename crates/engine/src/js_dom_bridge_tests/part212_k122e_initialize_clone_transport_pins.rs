// 刀122e（wptfyi-dom s10k147，2026-12-02）钉面：DSR 克隆传输兜底＋initialize
// 语义门＋idl mask 身份归一的常驻回归。
//
// 背景（zz-k122e-probe/probe3 探针定谳，探针页按刀①协议用后即删、本钉测为
// 常驻载体）：
// ① DSR 克隆传输兜底——宿主 light 子仅含已物化声明式根时 innerHTML 恒
//    spec-clean（引擎 serializer ShadowRoot 无条件 skip，s168），串无
//    shadowrootmode 标记 → cloneNode deep 臂刀⑧物化重解析＋视图转登链短路 →
//    clone.shadowRoot null（initialize.html 8F 共享根因）。修复＝part04 deep 臂
//    前置 `_zwCloneSrTemplatePrefix` 模板形（clonable 位门＋嵌套根经
//    cloneTransport 资格门递归注入；命令式根不传输避免误标 declarative）。
// ② initialize 根已持非 null registry 短路——scoped registries initialize 步
//    no-op 面（option 关联元素／已初始化 SR 二次他实例 initialize）。SR 臂判据
//    仅显式 own 槽（钉测 e5 订正：无槽 SR 是 live 文档默认语义，docDefault 回落
//    会误吞 scoped initialize 首关联）。
// ③ initialize 嵌套影子树不下行——`_pushKids8` 仅 childNodes 下行；嵌套 SR 槽/
//    null 印由克隆转登 DECL_NULL 承载（initialize.html nested 双面）。SR 对象
//    本身非盖章面（walk 仅元素臂）；attachShadow 域 SR wrapper `_zwCERegistry`
//    为 live accessor、initialize 印章写静默丢＝挂账（语料面全部 DSR 域，无
//    attachShadow SR 印章断言）。刀123（s10k148）订正 e4 判据：k122e 旧面
//    n1===r4 是 resolver 宿主链爬升泄漏形——cer-less SR 缺席默认＝宿主 node
//    document registry（upgrade.html face 4 / spec initialize inclusive
//    descendants；详见 e4 面注）， SR 边界内读宿主文档默认而非宿主槽。
// ④ idl mask 身份归一——`_zwIdlOwnMask` get trap `t[p]` 读侧恒以 raw target 为
//    receiver（probe3 chainHit=OTHER 分离实证）：工厂时 bind 键 raw、页面
//    initialize 键 mask proxy → 读面（this=raw）恒 miss＝initialize 写面直读
//    null。修复＝`_zwCeUnwrapIdl` 在 resolver/bind/pinnedNull/adopt/stamp/
//    upgrade 走查/initialize 入口统一归一 raw 身份。belonging ×3（detached
//    XML/HTML/XHTML doc createElementNS 产物）面修复。
//
// spec：
// https://github.com/whatwg/html/issues/10854
// https://dom.spec.whatwg.org/#concept-node-clone
// https://dom.spec.whatwg.org/#valid-custom-element-name

const K122E_INIT_CLONE_PINS_JS: &str = r#"
globalThis.__p = [];
try { (function () {
  // ① 平铺 DSR 克隆传输：文档解析物化声明式 clonable 根（初始 HTML 载体）→
  //    cloneNode deep 保持 shadowRoot＋子元素＋pre-init registry null（spec-clean
  //    innerHTML 面不得短路传输）。
  var h1 = document.getElementById('he1');
  if (!h1) { globalThis.__p.push('e1:nohost'); return; }
  var preSR = h1.shadowRoot;
  if (!preSR) { globalThis.__p.push('e1:noparse'); return; }
  var c1 = h1.cloneNode(true);
  var csr = c1.shadowRoot;
  var ok1 = !!(csr && csr.querySelector('x-k122e-a') && c1.querySelector('#lt1')
    && csr.customElementRegistry === window.customElements);
  globalThis.__p.push('e1:' + (ok1 ? 'carriage' : 'BAD:sr=' + !!csr
    + ',a=' + !!(csr && csr.querySelector('x-k122e-a'))
    + ',lt=' + !!(c1 && c1.querySelector('#lt1'))
    + ',reg=' + String(csr && csr.customElementRegistry === window.customElements)));
  // ② 传输后 initialize 语义：SR registry 关联＋后代直读（克隆体上的写面直读
  //    可见——initialize.html 8F 修复面）。
  var regInit = window.customElements;
  var ca = csr ? csr.querySelector('x-k122e-a') : null;
  var post2 = 'BAD';
  try {
    regInit.initialize(csr);
    post2 = (csr.customElementRegistry === regInit && ca && ca.customElementRegistry === regInit)
      ? 'init' : 'BAD:sr=' + String(csr.customElementRegistry === regInit)
      + ',el=' + String(!!(ca && ca.customElementRegistry === regInit));
  } catch (_eI2b) { post2 = 'BAD:throw:' + (_eI2b && _eI2b.message); }
  globalThis.__p.push('e2:' + post2);
  // ③ 嵌套 DSR 克隆传输：内层 clonable 根随外层模板形递归注入，内根 registry
  //    null（克隆转登 DECL_NULL 域）。
  var h3 = document.getElementById('he3');
  if (!h3 || !h3.shadowRoot) { globalThis.__p.push('e3:noparse'); return; }
  var c3 = h3.cloneNode(true);
  var csr3 = c3.shadowRoot;
  var b3 = csr3 ? csr3.querySelector('x-k122e-b') : null;
  var csr3b = b3 ? b3.shadowRoot : null;
  var ok3 = !!(csr3 && b3 && csr3b && csr3b.querySelector('x-k122e-c')
    && csr3.customElementRegistry === window.customElements
    && csr3b.customElementRegistry === window.customElements);
  globalThis.__p.push('e3:' + (ok3 ? 'nested' : 'BAD:outer=' + !!csr3 + ',b=' + !!b3
    + ',inner=' + !!csr3b + ',c=' + !!(csr3b && csr3b.querySelector('x-k122e-c'))));
  // ④ initialize 浅树盖印＋嵌套影子树不下行（命令式面）。刀123 订正（s10k148，
  //    wptfyi-dom）：k122e 旧判据 n1===r4 是宿主链爬升泄漏形（resolver SR 臂越
  //    SR 边界读到 h4 槽）——living standard initialize 步 4 只遍历 inclusive
  //    descendants（不进影子树）；cer-less SR 缺席默认＝宿主 node document
  //    registry（CustomElementRegistry-upgrade.html face 4 实证：scoped 树内
  //    cer-less DSR 读全局＝宿主文档域非宿主槽链）；no-BC Document 未关联＝
  //    null（scoped-registry-initialize face 1）。本面锚：根 h4 与浅树后代 lk4
  //    盖 r4；SR 边界内 sr4/n1/nsr/n2 读 null（d4 无关联文档默认）。
  var r4 = new CustomElementRegistry();
  var d4 = new Document();
  var h4 = d4.createElement('div');
  var sr4 = h4.attachShadow({ mode: 'open' });
  sr4.innerHTML = '<x-k122e-n1></x-k122e-n1>';
  var n1 = sr4.querySelector('x-k122e-n1');
  var nsr = n1.attachShadow({ mode: 'open' });
  nsr.innerHTML = '<x-k122e-n2></x-k122e-n2>';
  var n2 = nsr.querySelector('x-k122e-n2');
  var lk4 = d4.createElement('div');
  h4.appendChild(lk4);
  r4.initialize(h4);
  var ok4 = h4.customElementRegistry === r4 && lk4.customElementRegistry === r4
    && sr4.customElementRegistry === null && n1.customElementRegistry === null
    && nsr.customElementRegistry === null && n2.customElementRegistry === null;
  globalThis.__p.push('e4:' + (ok4 ? 'nondescent' : 'BAD:h4=' + String(h4.customElementRegistry === r4)
    + ',lk=' + String(lk4.customElementRegistry === r4)
    + ',sr4=' + String(sr4.customElementRegistry === null)
    + ',n1=' + String(n1.customElementRegistry === null)
    + ',nsr=' + String(nsr.customElementRegistry === null)
    + ',n2=' + String(n2.customElementRegistry === null)));
  // ⑤ 根已持非 null registry 短路：option 关联元素遭全局 initialize no-op
  //    （不覆盖 r5）；已初始化子树根（r5 印）遭全局 initialize 整体 no-op，
  //    后代保持 r5（initialize.html「different registry」面锚）。
  var r5 = new CustomElementRegistry();
  var e5 = document.createElement('x-k122e-s1', { customElementRegistry: r5 });
  window.customElements.initialize(e5);
  var d5 = new Document();
  var e5r = d5.createElement('div');
  var e5c = d5.createElement('x-k122e-r');
  e5r.appendChild(e5c);
  r5.initialize(e5r);
  window.customElements.initialize(e5r);
  var ok5 = e5.customElementRegistry === r5 && e5r.customElementRegistry === r5
    && e5c.customElementRegistry === r5;
  globalThis.__p.push('e5:' + (ok5 ? 'nonnullgate' : 'BAD:el=' + String(e5.customElementRegistry === r5)
    + ',root=' + String(e5r.customElementRegistry === r5)
    + ',kid=' + String(e5c.customElementRegistry === r5)));
  // ⑥ idl mask 身份归一（detached XML doc createElementNS 产物——刀122e 修复
  //    主面）：initialize 写面直读可见＋显式 getter 调用同值；option 关联直读
  //    可见；树内混居无串扰（slotless 邻居 null、scoped 邻居保持）。
  var d6 = new Document();
  var r6 = new CustomElementRegistry();
  var m1 = d6.createElementNS('http://www.w3.org/1999/xhtml', 'x-k122e-m1');
  r6.initialize(m1);
  var gdesc = Object.getOwnPropertyDescriptor(globalThis.Element.prototype, 'customElementRegistry');
  var viaCall = gdesc && gdesc.get ? gdesc.get.call(m1) : null;
  var m2 = d6.createElementNS('http://www.w3.org/1999/xhtml', 'x-k122e-m2', { customElementRegistry: r6 });
  var m0 = d6.createElementNS('http://www.w3.org/1999/xhtml', 'x-k122e-m0');
  m1.appendChild(m2);
  m1.appendChild(m0);
  var ok6 = m1.customElementRegistry === r6 && viaCall === r6
    && m2.customElementRegistry === r6 && m0.customElementRegistry === null;
  globalThis.__p.push('e6:' + (ok6 ? 'maskidentity' : 'BAD:direct=' + String(m1.customElementRegistry === r6)
    + ',call=' + String(viaCall === r6) + ',opt=' + String(m2.customElementRegistry === r6)
    + ',m0=' + String(m0.customElementRegistry)));
  // ⑦ 三文档族 belonging（scoped-registry-initialize-upgrades 断言面锚）：
  //    HTML doc（createHTMLDocument）与 XML doc（createDocument）NS 产物
  //    initialize 写面直读可见。
  var r7 = new CustomElementRegistry();
  var d7h = document.implementation.createHTMLDocument('');
  var m7h = d7h.createElementNS('http://www.w3.org/1999/xhtml', 'x-k122e-h1');
  r7.initialize(m7h);
  var d7x = document.implementation.createDocument('http://www.w3.org/1999/xhtml', 'html', null);
  var m7x = d7x.createElementNS('http://www.w3.org/1999/xhtml', 'x-k122e-x1');
  r7.initialize(m7x);
  var ok7 = m7h.customElementRegistry === r7 && m7x.customElementRegistry === r7;
  globalThis.__p.push('e7:' + (ok7 ? 'families' : 'BAD:h=' + String(m7h.customElementRegistry === r7)
    + ',x=' + String(m7x.customElementRegistry === r7)));
})(); } catch (fatalK122e) {
  globalThis.__p.push('FATAL-A:' + (fatalK122e && fatalK122e.message));
}
globalThis.__p.join('|');
"#;

#[test]
fn k122e_initialize_clone_transport_pins() {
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
        "<html><body><div id=\"he1\"><template shadowrootmode=\"open\" shadowrootclonable=\"true\"><x-k122e-a></x-k122e-a></template><span id=\"lt1\">L</span></div><div id=\"he3\"><template shadowrootmode=\"open\" shadowrootclonable=\"true\"><x-k122e-b><template shadowrootmode=\"open\" shadowrootclonable=\"true\"><x-k122e-c></x-k122e-c></template></x-k122e-b></template></div><div id=\"anchor\"></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://zero.test/k122e".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    let out = sandbox.execute(K122E_INIT_CLONE_PINS_JS).unwrap().value;

    let segs: Vec<&str> = out.split('|').collect();
    assert_eq!(segs.len(), 7, "钉面段数: {}", out);
    for (i, seg) in segs.iter().enumerate() {
        assert!(
            !seg.contains("BAD") && !seg.starts_with("FATAL") && !seg.contains("nohost") && !seg.contains("noparse"),
            "钉面 {} 翻红: {}（全量: {}）",
            i + 1,
            seg,
            out
        );
    }
    assert_eq!(
        segs[0], "e1:carriage",
        "① 平铺 DSR 克隆传输（spec-clean light 子不短路）: {}",
        out
    );
    assert_eq!(segs[1], "e2:init", "② 传输后 initialize 直读可见: {}", out);
    assert_eq!(
        segs[2], "e3:nested",
        "③ 嵌套 DSR 克隆传输（内根 registry null）: {}",
        out
    );
    assert_eq!(segs[3], "e4:nondescent", "④ initialize 嵌套影子树不下行: {}", out);
    assert_eq!(segs[4], "e5:nonnullgate", "⑤ 根已持非 null registry 短路: {}", out);
    assert_eq!(
        segs[5], "e6:maskidentity",
        "⑥ idl mask 身份归一（initialize/option/无串扰）: {}",
        out
    );
    assert_eq!(segs[6], "e7:families", "⑦ HTML/XML 文档族 belonging: {}", out);
}
