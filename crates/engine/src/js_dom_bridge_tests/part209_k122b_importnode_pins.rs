// 刀122b（wptfyi-dom s10k143，2026-12-02）钉面：importNode options 字典 + registry
// 重钉/升级/pin 配对走查的常驻回归。
//
// 背景（zz-k122b-probe1/2 探针定谳，探针页按刀①协议用后即删、本钉测为常驻载体）：
// ① options 字典——`importNode(node, options)` 第二参对象形态（whatwg/html#10854
//    scoped registries 扩展）：selfOnly true → 浅，其余 → 深；旧 boolean 双形态
//    并存（true 深/false/undefined/缺省浅——corpus arity 面钉死）；
//    customElementRegistry null → TypeError（WPT Document-importNode arity 面）。
// ② fallback 重钉——源子树 getter 读 null（null 印槽/DSR null 域）→ 克隆槽重钉
//    effective（option 在场 = 该 registry，缺席 = 导入文档默认）；源非 null 保持。
// ③ 升级——重钉后按克隆 getter 解析 registry 查 ctor，未升级即 _ceRunCtor。
// ④ pin 臂——连字符候选查无 ctor → setPrototypeOf(HTMLElement.prototype)
//   （未升级候选原型即 HTMLElement.prototype；R90 trap 全局表路由会把 scoped
//    绑定候选误读全局 ctor 原型——user proto trap 优先级压过路由）。
//
// spec：
// https://dom.spec.whatwg.org/#dom-document-importnode
// https://github.com/whatwg/html/issues/10854

const K122B_IMPORTNODE_PINS_JS: &str = r#"
globalThis.__p = [];
try { (function () {
  var root = document.createElement('div');
  root.appendChild(document.createElement('span'));
  // ① options 字典深浅：{} / {selfOnly:false} 深；{selfOnly:true} 浅；
  //    boolean 双形态不变（false/undefined 浅、true 深）。
  globalThis.__p.push('w1:' + (document.importNode(root, {}).hasChildNodes() ? 'deep' : 'BAD'));
  globalThis.__p.push('w2:' + (document.importNode(root, { selfOnly: false }).hasChildNodes() ? 'deep' : 'BAD'));
  globalThis.__p.push('w3:' + (document.importNode(root, { selfOnly: true }).hasChildNodes() ? 'BAD' : 'shallow'));
  globalThis.__p.push('w4:' + (document.importNode(root, false).hasChildNodes() ? 'BAD' : 'shallow')
    + '/' + (document.importNode(root).hasChildNodes() ? 'BAD' : 'shallow')
    + '/' + (document.importNode(root, true).hasChildNodes() ? 'deep' : 'BAD'));
  // ① customElementRegistry null → TypeError。
  var threw = 'NO';
  try { document.importNode(root, { customElementRegistry: null }); } catch (e122b) { threw = (e122b && e122b.constructor === TypeError) ? 'TypeError' : 'WRONG'; }
  globalThis.__p.push('w5:' + threw);
  // ② fallback 重钉：null 印槽源（container + child 同 null）import 带 scoped option
  //    → 克隆自与子槽均重钉 scoped。
  var scopedReg = new CustomElementRegistry();
  var container = document.createElement('div', { customElementRegistry: null });
  var kid = document.createElement('span', { customElementRegistry: null });
  container.appendChild(kid);
  var imported = document.importNode(container, { customElementRegistry: scopedReg });
  globalThis.__p.push('w6:' + (imported.customElementRegistry === scopedReg ? 'scoped' : 'BAD')
    + '/' + (imported.firstChild.customElementRegistry === scopedReg ? 'scoped' : 'BAD'));
  // ② 非 null 源保持：global 印槽源 import 带 scoped option → 保持 global。
  var g = document.createElement('div');
  var gImp = document.importNode(g, { customElementRegistry: scopedReg });
  globalThis.__p.push('w7:' + (gImp.customElementRegistry === window.customElements ? 'global' : 'BAD'));
  // ③ 升级：null 印槽 x-pin-a（scoped 定义）import 带 scoped option → 克隆升级
  //    ScopedClass（ctor 体真实运行）。
  var during = 'NEVER';
  scopedReg.define('x-pin-a', class extends HTMLElement { constructor() { super(); during = 'RAN'; } });
  var cand = document.createElement('x-pin-a', { customElementRegistry: null });
  var candImp = document.importNode(cand, { customElementRegistry: scopedReg });
  globalThis.__p.push('w8:' + (candImp instanceof scopedReg.get('x-pin-a') && during === 'RAN' ? 'upgraded' : 'BAD'));
  // ④ pin 臂：null 印槽 x-pin-b（仅 global 定义）import 带 scoped option →
  //    scoped 查无 ctor → 原型 HTMLElement.prototype（非全局类误路由）。
  var gCls = class extends HTMLElement {};
  customElements.define('x-pin-b', gCls);
  var candB = document.createElement('x-pin-b', { customElementRegistry: null });
  var candBImp = document.importNode(candB, { customElementRegistry: scopedReg });
  var pn = candBImp.__proto__.constructor.name;
  globalThis.__p.push('w9:' + (!(candBImp instanceof gCls) && pn === 'HTMLElement' ? 'pinned' : 'BAD:' + pn));
  // 零回归守卫：已升级 global 产物 import（无 option）→ instanceof 保持；普通 div
  // 克隆 iface 链不变（pin 臂不触非连字符 tag）。
  var upg = document.createElement('x-pin-b');
  var upgImp = document.importNode(upg);
  globalThis.__p.push('w10:' + (upgImp instanceof gCls ? 'upgraded' : 'BAD'));
  var dv = document.importNode(document.createElement('div'));
  globalThis.__p.push('w11:' + (dv instanceof HTMLDivElement ? 'div' : 'BAD'));
})(); } catch (fatalK122b2) {
  globalThis.__p.push('FATAL-A:' + (fatalK122b2 && fatalK122b2.message));
}
globalThis.__p.join('|');
"#;

#[test]
fn k122b_importnode_pins() {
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
        Arc::new(Mutex::new("https://zero.test/k122b".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    let out = sandbox
        .execute(K122B_IMPORTNODE_PINS_JS)
        .unwrap()
        .value;

    let segs: Vec<&str> = out.split('|').collect();
    assert_eq!(segs.len(), 11, "钉面段数: {}", out);
    for (i, seg) in segs.iter().enumerate() {
        assert!(
            !seg.contains("BAD") && !seg.starts_with("FATAL"),
            "钉面 {} 翻红: {}（全量: {}）",
            i + 1,
            seg,
            out
        );
    }
    assert_eq!(segs[0], "w1:deep", "① options {{}} 深: {}", out);
    assert_eq!(segs[1], "w2:deep", "① options {{selfOnly:false}} 深: {}", out);
    assert_eq!(segs[2], "w3:shallow", "① options {{selfOnly:true}} 浅: {}", out);
    assert_eq!(segs[3], "w4:shallow/shallow/deep", "① boolean 双形态不变: {}", out);
    assert_eq!(segs[4], "w5:TypeError", "① customElementRegistry null TypeError: {}", out);
    assert_eq!(segs[5], "w6:scoped/scoped", "② fallback 重钉 null 印槽源→scoped（自+子）: {}", out);
    assert_eq!(segs[6], "w7:global", "② 非 null 源保持 global: {}", out);
    assert_eq!(segs[7], "w8:upgraded", "③ 重钉后 scoped 定义升级（ctor 体运行）: {}", out);
    assert_eq!(segs[8], "w9:pinned", "④ 查无 ctor 连字符候选原型 pin HTMLElement: {}", out);
    assert_eq!(segs[9], "w10:upgraded", "零回归 已升级 global 产物 import instanceof 保持: {}", out);
    assert_eq!(segs[10], "w11:div", "零回归 普通 div 克隆 iface 链不变: {}", out);
}
