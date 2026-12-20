// 刀122d（wptfyi-dom s10k146，2026-12-02）钉面：升级走查顺序算法＋registry
// upgrade() 参数化＋contents 域 define 候选抑制（净/影双世界）＋scoped define
// belonging 走查＋R90 升级章门常驻回归。
//
// 背景（zz-k122d-probe 探针定谳，探针页按刀①协议用后即删、本钉测为常驻载体）：
// ① 升级章门（R90 读侧伪升级抑制）——define 后未升级元素 instanceof 恒假
//    （_ceUpgraded 章门；候选机 append/显式 upgrade() 物理翻真）。
// ② TEMPLATE contents 域——upgrade(template)/upgrade(template.content) 恒不升级
//    contents（spec contents owner document 无 browsing context）；createElement
//    模板 + innerHTML 产物的 contents 候选不被 define 候选机漏升级（pendingAdded
//    contents 门＋innerHTML setter TEMPLATE ctx null 印）。净世界（w2/w3）与影子
//    世界（w9——_ceDefineCandidatesShadow pendingAdded 门，k122d 钉测 d1 runs=1
//    定谳：runner 视图身份分裂掩盖 ctor 侧违规、桥测直证）两世界分钉。
// ③ shadow-including 先序——host 的 shadow 子树先于 light 子树升级
//    （_ceUpgradeSubtree 栈式；attach 顺序无关）。
// ④ registry.upgrade 参数化 belonging——候选（option 关联、define 前 detached）只被
//    own registry 显式 upgrade() 翻真；他 registry 同名 define＋upgrade() no-op；
//    scoped 关联候选不被全局 define/全局 upgrade() 误升（全局回落阻断）。
// ⑤ scoped define 主文档 belonging 走查——createElement option 印候选由 scoped
//    define 升级（无 initRoot 页面同面）。
// ⑥ attachShadow {customElementRegistry} 关联根登记——影子树内创建（shadowRoot
//    innerHTML 域印）候选经 scoped define 升级；**文档域创建后移入 scoped 影子树的
//    元素恒创建文档域**（part06 刀⑧ 创建时点 own-stamp「移动不重钉」语义，
//    element-mutation.html 全族断言面——移动入树不继承影子根域，k122d 钉测 trace
//    r3:g 定谳）。
// ⑦ createElementNS HTML ns 创建时点 eager 升级（刀122d REG 修复钉面）——定义名
//    instanceof 真经全局默认／scoped option 两形态；显式 null 不构造（槽门＋章门
//    双抑制）。语料锚 registries/Document-createElementNS face 1/2/4。
//
// 候选机纪律（钉面保真前提）：define/append 走查只看文档树——候选要在走查时点保持
// 未升级，须 detached（或 scoped 关联后经显式 upgrade()）；post-define createElement
// 原语即时构造，不作升级走查判据。
//
// spec：
// https://github.com/whatwg/html/issues/10854
// https://html.spec.whatwg.org/multipage/custom-elements.html#custom-elements-upgrades
// https://html.spec.whatwg.org/multipage/scripting.html#the-template-element

const K122D_UPGRADE_WALK_PINS_JS: &str = r#"
globalThis.__p = [];
try { (function () {
  var gRan = [];
  var gCls;
  // ① 升级章门：define 前 detached 候选——读侧不得伪升级（instanceof 假）；append
  //   走查与显式 upgrade() 物理翻真（ctor 共两次）。
  var e1 = document.createElement('x-kd-a');
  var e2 = document.createElement('x-kd-a');
  gCls = (function () { class X extends HTMLElement { constructor() { super(); gRan.push('a'); } } return X; })();
  customElements.define('x-kd-a', gCls);
  var preIof = e1 instanceof gCls;
  document.body.appendChild(e1);
  var postIof = e1 instanceof gCls;
  customElements.upgrade(e2);
  var post2 = e2 instanceof gCls;
  globalThis.__p.push('w1:' + (!preIof && postIof && post2 && gRan.length === 2
    ? 'chaingate' : 'BAD:pre=' + preIof + ',post=' + postIof + ',p2=' + post2 + ',ran=' + gRan.length));
  // ② TEMPLATE contents 域（影子根未建立的净世界）：upgrade(template)/
  //   upgrade(template.content) 恒不升级。
  var log3 = [];
  var clsT = (function () { class X extends HTMLElement { constructor() { super(); log3.push('t'); } } return X; })();
  customElements.define('x-kd-t', clsT);
  var tpl = document.createElement('template');
  tpl.innerHTML = '<x-kd-t id="ta"></x-kd-t>';
  var ta = tpl.content.querySelector('x-kd-t');
  customElements.upgrade(tpl);
  customElements.upgrade(tpl.content);
  globalThis.__p.push('w2:' + (log3.length === 0 && !(ta instanceof clsT) && ta.customElementRegistry === null
    ? 'nulldomain' : 'BAD:runs=' + log3.length));
  // ②b createElement 模板 + innerHTML 产物：define 时候选机不漏升级 contents
  //   （pendingAdded contents 门＋TEMPLATE ctx null 印）。
  var tpl2 = document.createElement('template');
  tpl2.innerHTML = '<x-kd-t2></x-kd-t2>';
  var k2 = tpl2.content.querySelector('x-kd-t2');
  var clsT2 = (function () { class X extends HTMLElement { constructor() { super(); log3.push('t2'); } } return X; })();
  customElements.define('x-kd-t2', clsT2);
  globalThis.__p.push('w3:' + (log3.indexOf('t2') < 0 && !(k2 instanceof clsT2)
    && k2.customElementRegistry === null ? 'nulldomain' : 'BAD:in=' + log3.indexOf('t2')));
  // ③ shadow-including 先序：container > sub(shadow: elA) + elB(light)——候选 detached
  //   装配于 define 之前（走查不被抢先），upgrade(container) 显式走查——shadow 子树
  //   整体先于 light 子树（log 序 a,b）；attach 顺序无关。
  var log2 = [];
  var mkCls = function (id) {
    return (function () { class X extends HTMLElement { constructor() { super(); log2.push(id); } } return X; })();
  };
  var container = document.createElement('div');
  var sub = document.createElement('span');
  var elA = document.createElement('x-kd-a2');
  var elB = document.createElement('x-kd-b2');
  var sr = sub.attachShadow({ mode: 'open' });
  sr.appendChild(elA);
  sub.appendChild(document.createElement('i'));
  container.appendChild(sub);
  container.appendChild(elB);
  customElements.define('x-kd-a2', mkCls('a'));
  customElements.define('x-kd-b2', mkCls('b'));
  customElements.upgrade(container);
  globalThis.__p.push('w4:' + (log2.join(',') === 'a,b' ? 'shadowfirst' : 'BAD:' + log2.join(',')));
  // ④ registry.upgrade 参数化 belonging：option 关联候选（detached、define 前）只被
  //   own registry 翻真；他 registry 同名 define＋upgrade() no-op；scoped 关联候选
  //   不被全局 define／全局 upgrade() 误升（全局回落阻断）。
  var sReg = new CustomElementRegistry();
  var ownCand = document.createElement('x-kd-s', { customElementRegistry: sReg });
  var sClsA = (function () { class X extends HTMLElement { constructor() { super(); log2.push('sa'); } } return X; })();
  var sOther = new CustomElementRegistry();
  var sClsOther = (function () { class X extends HTMLElement { constructor() { super(); log2.push('so'); } } return X; })();
  sOther.define('x-kd-s', sClsOther);
  sOther.upgrade(ownCand);
  var foreignNoop = !(ownCand instanceof sClsOther);
  var pre = ownCand instanceof sClsA;
  sReg.define('x-kd-s', sClsA);
  var afterDefine = ownCand instanceof sClsA;
  sReg.upgrade(ownCand);
  var ownUp = ownCand instanceof sClsA;
  var sReg2 = new CustomElementRegistry();
  var leakCand = document.createElement('x-kd-leak', { customElementRegistry: sReg2 });
  var clsLeak = (function () { class X extends HTMLElement { constructor() { super(); } } return X; })();
  customElements.define('x-kd-leak', clsLeak);
  customElements.upgrade(leakCand);
  var leak = leakCand instanceof clsLeak;
  globalThis.__p.push('w5:' + (!pre && !afterDefine && ownUp && foreignNoop && !leak
    ? 'belonging' : 'BAD:pre=' + pre + ',aftDef=' + afterDefine + ',own=' + ownUp
      + ',fnoop=' + foreignNoop + ',leak=' + leak));
  // ⑤ scoped define 主文档 belonging 走查：createElement option 印候选 append 后由
  //   scoped define 升级（无 initRoot 页面同面）。
  var sReg3 = new CustomElementRegistry();
  var mainCand = document.body.appendChild(document.createElement('x-kd-main', { customElementRegistry: sReg3 }));
  var clsMain = (function () { class X extends HTMLElement { constructor() { super(); } } return X; })();
  sReg3.define('x-kd-main', clsMain);
  globalThis.__p.push('w6:' + (mainCand instanceof clsMain ? 'scopeddefine' : 'BAD'));
  // ⑥ attachShadow registry 关联根登记：影子树内创建（shadowRoot innerHTML 域印）
  //   候选经 scoped define 升级；文档域创建后移入 scoped 影子树的元素恒创建文档域
  //   （创建时点 own-stamp「移动不重钉」）。
  var sReg4 = new CustomElementRegistry();
  var host4 = document.createElement('div');
  var sr4 = host4.attachShadow({ mode: 'open', customElementRegistry: sReg4 });
  sr4.innerHTML = '<x-kd-sr></x-kd-sr>';
  var srCand = sr4.firstChild;
  var movedCand = sr4.appendChild(document.createElement('x-kd-sr'));
  document.body.appendChild(host4);
  var clsSr = (function () { class X extends HTMLElement { constructor() { super(); } } return X; })();
  sReg4.define('x-kd-sr', clsSr);
  globalThis.__p.push('w7:' + (srCand && srCand instanceof clsSr
    && !(movedCand instanceof clsSr)
    && movedCand.customElementRegistry === globalThis.customElements
    ? 'attachroot' : 'BAD:in=' + String(srCand instanceof clsSr)
      + ',mv=' + String(movedCand instanceof clsSr)));
  // 零回归守卫：detached plain innerHTML 子树 define 不抢先升级（章门不撒谎）；
  //   attach 走查整树翻真；post-define createElement 原语即时构造；scoped 升级产物
  //   user proto 优先（章门不劫持真升级原型）。
  var d5 = document.createElement('div');
  d5.innerHTML = '<x-kd-a3></x-kd-a3>';
  var clsA3 = (function () { class X extends HTMLElement { constructor() { super(); } } return X; })();
  customElements.define('x-kd-a3', clsA3);
  var inner = d5.firstElementChild;
  var innerPre = inner instanceof clsA3;
  document.body.appendChild(d5);
  var innerPost = inner instanceof clsA3;
  var lateEl = document.createElement('x-kd-a3');
  var lateIof = lateEl instanceof clsA3;
  var ownProto = Object.getPrototypeOf(ownCand) === sClsA.prototype;
  globalThis.__p.push('w8:' + (!innerPre && innerPost && lateIof && ownProto
    ? 'plainok' : 'BAD:pre=' + innerPre + ',post=' + innerPost + ',late=' + lateIof + ',proto=' + ownProto));
  // ⑦ 影子世界 contents 域抑制：_ceDefineCandidatesShadow pendingAdded 门（影子根
  //   已存在——w4 建立后的 define 走影子世界候选机）。
  var logD = [];
  var tplD = document.createElement('template');
  tplD.innerHTML = '<x-kd-d></x-kd-d>';
  var clsD = (function () { class X extends HTMLElement { constructor() { super(); logD.push('d'); } } return X; })();
  customElements.define('x-kd-d', clsD);
  var kD = tplD.content.querySelector('x-kd-d');
  globalThis.__p.push('w9:' + (logD.length === 0 && !(kD instanceof clsD) && kD.customElementRegistry === null
    ? 'nulldomain' : 'BAD:runs=' + logD.length));
  // ⑧ createElementNS HTML ns 创建时点 eager 升级：定义名 instanceof 真（全局默认
  //   ＋scoped option）；显式 null 不构造（k122c 槽门抑制＋章门失败开放不伪升级）。
  var clsNsG = (function () { class X extends HTMLElement { constructor() { super(); } } return X; })();
  customElements.define('x-kd-nsg', clsNsG);
  var nsG = document.createElementNS('http://www.w3.org/1999/xhtml', 'x-kd-nsg');
  var nsGUp = nsG instanceof clsNsG;
  var sReg5 = new CustomElementRegistry();
  var clsNsS = (function () { class X extends HTMLElement { constructor() { super(); } } return X; })();
  sReg5.define('x-kd-nss', clsNsS);
  var nsS = document.createElementNS('http://www.w3.org/1999/xhtml', 'x-kd-nss', { customElementRegistry: sReg5 });
  var nsSUp = nsS instanceof clsNsS;
  var nsNull = document.createElementNS('http://www.w3.org/1999/xhtml', 'x-kd-nsg', { customElementRegistry: null });
  var nsNullNot = !(nsNull instanceof clsNsG);
  globalThis.__p.push('w10:' + (nsGUp && nsSUp && nsNullNot ? 'nseager' : 'BAD:g=' + nsGUp + ',s=' + nsSUp + ',n=' + !nsNullNot));
})(); } catch (fatalK122d) {
  globalThis.__p.push('FATAL-A:' + (fatalK122d && fatalK122d.message));
}
globalThis.__p.join('|');
"#;

#[test]
fn k122d_upgrade_walk_pins() {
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
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://zero.test/k122d".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    let out = sandbox.execute(K122D_UPGRADE_WALK_PINS_JS).unwrap().value;

    let segs: Vec<&str> = out.split('|').collect();
    assert_eq!(segs.len(), 10, "钉面段数: {}", out);
    for (i, seg) in segs.iter().enumerate() {
        assert!(
            !seg.contains("BAD") && !seg.starts_with("FATAL"),
            "钉面 {} 翻红: {}（全量: {}）",
            i + 1,
            seg,
            out
        );
    }
    assert_eq!(
        segs[0], "w1:chaingate",
        "① 升级章门（读侧伪升级抑制＋append/upgrade() 物理翻真）: {}", out
    );
    assert_eq!(segs[1], "w2:nulldomain", "② TEMPLATE contents 恒不升级（净世界）: {}", out);
    assert_eq!(
        segs[2], "w3:nulldomain",
        "②b createElement 模板 contents define 候选抑制（净世界）: {}", out
    );
    assert_eq!(segs[3], "w4:shadowfirst", "③ shadow-including 先序: {}", out);
    assert_eq!(
        segs[4], "w5:belonging",
        "④ registry.upgrade belonging＋全局回落阻断: {}", out
    );
    assert_eq!(segs[5], "w6:scopeddefine", "⑤ scoped define 主文档走查: {}", out);
    assert_eq!(
        segs[6], "w7:attachroot",
        "⑥ attachShadow 关联根（树内创建升级＋移入恒创建域）: {}", out
    );
    assert_eq!(segs[7], "w8:plainok", "零回归（plain 升级＋user proto）: {}", out);
    assert_eq!(segs[8], "w9:nulldomain", "⑦ 影子世界 contents 抑制: {}", out);
    assert_eq!(
        segs[9], "w10:nseager",
        "⑧ createElementNS HTML ns 创建时点 eager 升级（REG 修复钉面）: {}", out
    );
}
