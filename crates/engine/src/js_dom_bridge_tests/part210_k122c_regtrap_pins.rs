// 刀122c（wptfyi-dom s10k144，2026-12-02）钉面：innerHTML 重建臂 createElement
// option 域传递＋模板 contents null 域＋R90 getPrototypeOf trap 槽门常驻回归。
//
// 背景（zz-k122c-probe 探针定谳，探针页按刀①协议用后即删、本钉测为常驻载体）：
// ① 重建臂域传递——`_wcRebuildAsHandle` 重建产物按 fragment 解析上下文域
//    createElement（scoped 实例经 option 走既有条目表升级；null 印记显式
//    null option 抑制全局升级）；undefined＝缺省域零 delta。
// ② 模板 contents null 域——TEMPLATE 子树 contents owner document 无
//    browsing context → 文档 registry null（嵌套模板递归同域；模板元素自身
//    仍按容器 ctxReg 域重建）。
// ③ R90 trap 槽门——显式 own 槽优先于全局原型路由：null 印/scoped 印不得被
//    R90 全局 ctor 原型路由劫持；hyphen 名（合法 CE 名形状）建前/未升级落
//    HTMLElement 链；文档默认全局印与无槽保持既有路由零变化。
//
// spec：
// https://github.com/whatwg/html/issues/10854
// https://html.spec.whatwg.org/multipage/scripting.html#the-template-element

const K122C_REGTRAP_PINS_JS: &str = r#"
globalThis.__p = [];
try { (function () {
  var gRan = 'NEVER';
  customElements.define('x-pc-a', class extends HTMLElement { constructor() { super(); gRan = 'RAN'; } });
  var sReg = new CustomElementRegistry();
  var sRan = 'NEVER';
  sReg.define('x-pc-b', class extends HTMLElement { constructor() { super(); sRan = 'RAN'; } });
  var sCls = sReg.get('x-pc-b');
  var gCls = customElements.get('x-pc-a');
  // ① scoped 重建：scoped 容器 innerHTML → 子按 scoped 域 createElement 升级
  //   （ctor 体真实运行＋registry 槽 scoped）。
  var d1 = document.createElement('div', { customElementRegistry: sReg });
  d1.innerHTML = '<x-pc-b></x-pc-b>';
  var c1 = d1.firstElementChild;
  globalThis.__p.push('w1:' + (c1 && c1 instanceof sCls && sRan === 'RAN'
    && c1.customElementRegistry === sReg ? 'upgraded' : 'BAD'));
  // ①② null 重建：null 容器 innerHTML → 全局定义 hyphen 候选 NOT upgraded，
  //   原型 HTMLElement 链（槽门）＋registry null。
  var d2 = document.createElement('div', { customElementRegistry: null });
  d2.innerHTML = '<x-pc-a></x-pc-a>';
  var c2 = d2.firstElementChild;
  globalThis.__p.push('w2:' + (!(c2 instanceof gCls)
    && c2.__proto__.constructor.name === 'HTMLElement'
    && c2.customElementRegistry === null ? 'suppressed' : 'BAD'));
  // ② null 容器模板 contents：内容子 null 域（NOT upgraded＋HTMLElement 链＋
  //   registry null）；SR-innerHTML 模板 contents 面同语义。
  var d3 = document.createElement('div', { customElementRegistry: null });
  d3.innerHTML = '<template><x-pc-a></x-pc-a></template>';
  var t3 = d3.firstElementChild;
  var k3 = t3 && t3.content && t3.content.querySelector('x-pc-a');
  globalThis.__p.push('w3:' + (k3 && !(k3 instanceof gCls)
    && k3.__proto__.constructor.name === 'HTMLElement'
    && k3.customElementRegistry === null ? 'nulldomain' : 'BAD'));
  // ② scoped 容器模板 contents：内容子仍 null 域（模板自身 scoped 重建不泄
  //   contents——spec contents owner 无 browsing context）。
  var d4 = document.createElement('div', { customElementRegistry: sReg });
  d4.innerHTML = '<template><x-pc-b></x-pc-b></template>';
  var t4 = d4.firstElementChild;
  var k4 = t4 && t4.content && t4.content.querySelector('x-pc-b');
  globalThis.__p.push('w4:' + (k4 && !(k4 instanceof sCls)
    && k4.__proto__.constructor.name === 'HTMLElement'
    && k4.customElementRegistry === null ? 'nulldomain'
    : 'DIAG isIof=' + (k4 ? (k4 instanceof sCls) : 'nok4')
      + ' proto=' + (k4 ? k4.__proto__.constructor.name : 'nok4')
      + ' reg=' + (k4 ? String(k4.customElementRegistry && k4.customElementRegistry.name || k4.customElementRegistry) : 'nok4')
      + ' tplReg=' + String(t4 && t4.customElementRegistry && (t4.customElementRegistry.name || 'obj'))));
  // ③ createElement 显式 null option：NOT upgraded＋HTMLElement 链。
  var e1 = document.createElement('x-pc-a', { customElementRegistry: null });
  globalThis.__p.push('w5:' + (!(e1 instanceof gCls)
    && e1.__proto__.constructor.name === 'HTMLElement' ? 'suppressed' : 'BAD'));
  // ③ createElement scoped option：scoped 定义升级（既有 option 路径）。
  var e2 = document.createElement('x-pc-b', { customElementRegistry: sReg });
  globalThis.__p.push('w6:' + (e2 instanceof sCls ? 'upgraded' : 'BAD'));
  // 零回归守卫：plain 容器 innerHTML / plain createElement 全局升级不变；
  // iface 链不变；未定义候选不误升级＋非 hyphen 名 unknown 桶（plain 路径
  // 无槽域未定义 hyphen 的 HTMLElement 原型缺口＝既有行为，刀界外 custody）；
  // scoped 升级产物 user proto 优先（槽门不劫持真升级原型）。
  var d5 = document.createElement('div');
  d5.innerHTML = '<x-pc-a></x-pc-a>';
  globalThis.__p.push('w7:' + (d5.firstElementChild instanceof gCls ? 'upgraded' : 'BAD'));
  globalThis.__p.push('w8:' + (document.createElement('x-pc-a') instanceof gCls ? 'upgraded' : 'BAD'));
  var d6 = document.createElement('div');
  d6.innerHTML = '<x-pc-never></x-pc-never>';
  var u6 = d6.firstElementChild;
  var d6b = document.createElement('div');
  d6b.innerHTML = '<someelement122c></someelement122c>';
  globalThis.__p.push('w9:' + (d6 instanceof HTMLDivElement
    && u6 && !(u6 instanceof gCls) && !(u6 instanceof sCls)
    && d6b.firstElementChild.__proto__.constructor.name === 'HTMLUnknownElement' ? 'plain'
    : 'DIAG divIface=' + (d6 instanceof HTMLDivElement) + ' u6cls='
      + (u6 ? String(u6 instanceof gCls) + '/' + String(u6 instanceof sCls) : 'nou6')
      + ' unkProto=' + d6b.firstElementChild.__proto__.constructor.name));
  globalThis.__p.push('w10:' + (Object.getPrototypeOf(c1) === sCls.prototype ? 'userproto' : 'BAD'));
})(); } catch (fatalK122c) {
  globalThis.__p.push('FATAL-A:' + (fatalK122c && fatalK122c.message));
}
globalThis.__p.join('|');
"#;

#[test]
fn k122c_regtrap_pins() {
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
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://zero.test/k122c".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    let out = sandbox.execute(K122C_REGTRAP_PINS_JS).unwrap().value;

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
        segs[0], "w1:upgraded",
        "① scoped 重建升级（ctor 体运行＋槽 scoped）: {}",
        out
    );
    assert_eq!(
        segs[1], "w2:suppressed",
        "①② null 重建抑制＋HTMLElement 链＋registry null: {}",
        out
    );
    assert_eq!(segs[2], "w3:nulldomain", "② null 容器模板 contents null 域: {}", out);
    assert_eq!(
        segs[3], "w4:nulldomain",
        "② scoped 容器模板 contents 仍 null 域: {}",
        out
    );
    assert_eq!(
        segs[4], "w5:suppressed",
        "③ createElement 显式 null option 抑制: {}",
        out
    );
    assert_eq!(segs[5], "w6:upgraded", "③ createElement scoped option 升级: {}", out);
    assert_eq!(segs[6], "w7:upgraded", "零回归 plain innerHTML 全局升级不变: {}", out);
    assert_eq!(
        segs[7], "w8:upgraded",
        "零回归 plain createElement 全局升级不变: {}",
        out
    );
    assert_eq!(
        segs[8], "w9:plain",
        "零回归 iface 链＋未定义候选不误升级＋非 hyphen unknown 桶: {}",
        out
    );
    assert_eq!(
        segs[9], "w10:userproto",
        "零回归 scoped 升级产物 user proto 优先: {}",
        out
    );
}
