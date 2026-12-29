// 刀124（wptfyi-dom s10k149，2026-12-02）钉面：scoped registries 残面四族收敛的
// 常驻回归——主文档 registry getter 身份域／importNode template content options
// 克隆／importNode 期望域重钉＋影树下行／createContextualFragment 域盖章＋方法面。
//
// 背景（zz-k124-fb/fc 探针定谳，探针页按刀①协议 park，本钉为常驻载体）：
// ① 主文档 getter receiver——document proxy get trap `t[prop]` 以 raw target 为
//    receiver，`_zwCeDocGetter` 主文档身份分支恒失配落 `_zwCeDocDefault(raw)` →
//    null。修＝trap 内 customElementRegistry accessor 窄面 `Reflect.get(t, prop,
//    proxy)`（Document-customElementRegistry.html 1F）。
// ② importNode(tpl.content) options 形真克隆——t8i 早退（lit 一参消费面保护）使
//    视图自导入跳过 cloneNode＋刀122b 走查全链，dst===src 同 handle（fb 探针
//    hdl=__n2 双侧实证）。修＝早退收窄 `typeof deep !== 'object'`（lit 一参形
//    保持视图本体；options 形走 R145 真克隆入走查）。
// ③ 期望域重钉——走查旧形仅「源 null」重钉；克隆臂重建产物携全局域伪影（t6 探
//    针：emptyRegistry 源克隆 reg=global＋proto Global 升级）。修＝「dst 公共域
//    ≠ 期望域即重钉」（源非 null → 源域保持；源 null → 'pr' null 印/'fb' eff）。
// ④ 影树下行——DSR 克隆根 shadowRoot 不在 childNodes 链上，走查不达（fd 探针：
//    cer DSR 宿主克隆 shadow 内容全局升级，null 粘滞破）。修＝src/dst 双侧
//    shadowRoot 在场时 'pr' preserve 配对下行。
// ⑤ CCF 域盖章＋方法面——产物快照物化无显式槽落全局域（fc 探针 reg=global），
//    frag 字面量缺 ParentNode 查询面。修＝ctx 域盖章（TEMPLATE → null 域；元素
//    → resolve）＋scoped 升级走查＋querySelector(All) DFS。
//
// spec：
// https://dom.spec.whatwg.org/#dom-document-customElementRegistry
// https://dom.spec.whatwg.org/#dom-document-importnode
// https://html.spec.whatwg.org/multipage/parsing.html#parsing-html-fragments
// https://github.com/whatwg/html/issues/10854

const K124_REGISTRIES_FACE_PINS_JS: &str = r#"
globalThis.__p = [];
try { (function () {
  // ① 主文档默认域：document.customElementRegistry === window.customElements。
  var f1 = document.customElementRegistry === window.customElements;
  globalThis.__p.push('f1:' + (f1 ? 'docdefault' : 'BAD:reg=' + String(document.customElementRegistry === window.customElements)));
  var scoped = new CustomElementRegistry();
  var empty = new CustomElementRegistry();
  class GXEl extends HTMLElement {};
  class SXEl extends HTMLElement {};
  customElements.define('x-k124-some', GXEl);
  scoped.define('x-k124-some', SXEl);
  // ② template content + {customElementRegistry: scoped} → 克隆件 scoped 域升级。
  var tpl2 = document.createElement('template');
  tpl2.innerHTML = '<div><x-k124-some></x-k124-some></div>';
  var c2 = document.importNode(tpl2.content, { selfOnly: false, customElementRegistry: scoped });
  var s2 = c2 && c2.querySelector('x-k124-some');
  var f2 = !!s2 && s2.customElementRegistry === scoped && s2 instanceof SXEl && !(s2 instanceof GXEl);
  globalThis.__p.push('f2:' + (f2 ? 'scopedopt' : 'BAD:reg=' + String(!!(s2 && s2.customElementRegistry === scoped))
    + ',isS=' + String(!!(s2 && s2 instanceof SXEl)) + ',isG=' + String(!!(s2 && s2 instanceof GXEl))));
  // ③ template content 无 options（options 形仍走真克隆）→ 全局域升级。
  var tpl3 = document.createElement('template');
  tpl3.innerHTML = '<div><x-k124-some></x-k124-some></div>';
  var c3 = document.importNode(tpl3.content, { selfOnly: false });
  var s3 = c3 && c3.querySelector('x-k124-some');
  var f3 = !!s3 && s3.customElementRegistry === window.customElements && s3 instanceof GXEl && !(s3 instanceof SXEl);
  globalThis.__p.push('f3:' + (f3 ? 'globaldefault' : 'BAD:reg=' + String(!!(s3 && s3.customElementRegistry === window.customElements))
    + ',isG=' + String(!!(s3 && s3 instanceof GXEl))));
  // ④ CCF template ctx → null 域（scoped option 模板不传播）＋不升级＋方法面在。
  class WXEl extends HTMLElement {};
  customElements.define('x-k124-new', WXEl);
  class NXEl extends HTMLElement {};
  var regN = new CustomElementRegistry();
  regN.define('x-k124-new', NXEl);
  var tplC = document.createElement('template', { customElementRegistry: regN });
  var rg = document.createRange();
  rg.selectNodeContents(tplC);
  var fr = rg.createContextualFragment('<x-k124-new><x-k124-new></x-k124-new></x-k124-new>');
  var outer4 = typeof fr.querySelector === 'function' ? fr.querySelector('x-k124-new') : null;
  var inner4 = outer4 && outer4.childNodes && outer4.childNodes[0];
  var f4 = !!outer4 && outer4.customElementRegistry === null
    && !(outer4 instanceof NXEl) && !(outer4 instanceof WXEl)
    && !!inner4 && inner4.customElementRegistry === null && !(inner4 instanceof WXEl);
  globalThis.__p.push('f4:' + (f4 ? 'nulldomain' : 'BAD:qs=' + String(typeof fr.querySelector === 'function')
    + ',oreg=' + String(!!(outer4 && outer4.customElementRegistry === null))
    + ',oW=' + String(!!(outer4 && outer4 instanceof WXEl))
    + ',ireg=' + String(!!(inner4 && inner4.customElementRegistry === null))));
  // ⑤ CCF scoped div ctx → scoped 域升级。
  var divN = document.createElement('div', { customElementRegistry: regN });
  var rg2 = document.createRange();
  rg2.selectNodeContents(divN);
  var fr2 = rg2.createContextualFragment('<x-k124-new><x-k124-new></x-k124-new></x-k124-new>');
  var outer5 = fr2.querySelector('x-k124-new');
  var inner5 = outer5 && outer5.childNodes && outer5.childNodes[0];
  var f5 = !!outer5 && outer5.customElementRegistry === regN && outer5 instanceof NXEl && !(outer5 instanceof WXEl)
    && !!inner5 && inner5 instanceof NXEl;
  globalThis.__p.push('f5:' + (f5 ? 'scopedctx' : 'BAD:reg=' + String(!!(outer5 && outer5.customElementRegistry === regN))
    + ',isN=' + String(!!(outer5 && outer5 instanceof NXEl))
    + ',iN=' + String(!!(inner5 && inner5 instanceof NXEl))));
  // ⑥ cer DSR 宿主 importNode 克隆影树 null 粘滞：内容候选不被全局升级（全局
  //    define x-k124-dsr 在场——旧形 R5433 克隆臂全局升级伪影在此可观测）。
  var fixture6 = document.createElement('div');
  fixture6.setHTMLUnsafe('<div><template shadowrootmode="open" shadowrootclonable shadowrootcustomelementregistry><x-k124-dsr></x-k124-dsr></template></div>');
  var host124 = fixture6.firstElementChild;
  var source6 = host124 && host124.shadowRoot && host124.shadowRoot.querySelector('x-k124-dsr');
  class DXEl extends HTMLElement {};
  customElements.define('x-k124-dsr', DXEl);
  var c6 = host124 && document.importNode(host124, { selfOnly: false, customElementRegistry: scoped });
  var sr6 = c6 && c6.shadowRoot;
  var d6 = sr6 && sr6.querySelector('x-k124-dsr');
  var f6 = !!source6 && !!d6 && d6 !== source6 && d6.customElementRegistry === null && !(d6 instanceof DXEl);
  globalThis.__p.push('f6:' + (f6 ? 'nullsticky' : 'BAD:sr=' + String(!!sr6)
    + ',source=' + String(!!source6) + ',reg=' + String(!!(d6 && d6.customElementRegistry === null))
    + ',isD=' + String(!!(d6 && d6 instanceof DXEl))));
  // ⑦ 源 emptyRegistry 域保持：克隆子树不落全局域不升级（期望域重钉）。
  var d7 = document.createElement('div', { customElementRegistry: empty });
  d7.innerHTML = '<x-k124-some></x-k124-some>';
  var c7 = document.importNode(d7, { selfOnly: false, customElementRegistry: scoped });
  var s7 = c7 && c7.querySelector('x-k124-some');
  var f7 = !!c7 && c7.customElementRegistry === empty && !!s7
    && s7.customElementRegistry === empty && !(s7 instanceof GXEl) && !(s7 instanceof SXEl);
  globalThis.__p.push('f7:' + (f7 ? 'targetreg' : 'BAD:creg=' + String(!!(c7 && c7.customElementRegistry === empty))
    + ',sreg=' + String(!!(s7 && s7.customElementRegistry === empty))
    + ',isG=' + String(!!(s7 && s7 instanceof GXEl))));
  // ⑧ 主文档 append 漏斗容器域根父（刀124 返修）：scoped 容器 append 显式 null
  //    子保持 null（lookup(parent)）；global 容器（body）append 模板 contents null
  //    印产物重域文档默认＋升级（spec concept-node-adopt 后代重解析）。
  class PXEl extends HTMLElement {};
  customElements.define('x-k124-pin', PXEl);
  var scopedP = new CustomElementRegistry();
  class PXElS extends HTMLElement {};
  scopedP.define('x-k124-pin', PXElS);
  var scopedDiv = document.createElement('div', { customElementRegistry: scopedP });
  var nullChild = document.createElement('x-k124-pin', { customElementRegistry: null });
  scopedDiv.append(nullChild);
  var f8a = nullChild.customElementRegistry === null && !(nullChild instanceof PXElS);
  var tpl8 = document.createElement('template');
  tpl8.innerHTML = '<x-k124-pin></x-k124-pin>';
  var outer8 = tpl8.content.querySelector('x-k124-pin');
  document.body.append(outer8);
  var f8b = outer8.customElementRegistry === window.customElements && outer8 instanceof PXEl;
  globalThis.__p.push('f8:' + ((f8a && f8b) ? 'parentanchored' : 'BAD:a=' + String(!!f8a)
    + ',areg=' + String(nullChild && nullChild.customElementRegistry === null)
    + ',b=' + String(!!f8b)
    + ',breg=' + String(!!(outer8 && outer8.customElementRegistry === window.customElements))));
})(); } catch (fatalK124) {
  globalThis.__p.push('FATAL-A:' + (fatalK124 && fatalK124.message));
}
globalThis.__p.join('|');
"#;

#[test]
fn k124_registries_face_pins() {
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
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://zero.test/k124".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    let out = sandbox.execute(K124_REGISTRIES_FACE_PINS_JS).unwrap().value;

    let segs: Vec<&str> = out.split('|').collect();
    assert_eq!(segs.len(), 8, "钉面段数: {}", out);
    for (i, seg) in segs.iter().enumerate() {
        assert!(
            !seg.contains("BAD") && !seg.starts_with("FATAL"),
            "钉面 {} 翻红: {}（全量: {}）",
            i + 1,
            seg,
            out
        );
    }
    assert_eq!(segs[0], "f1:docdefault", "① 主文档 getter 默认域: {}", out);
    assert_eq!(
        segs[1], "f2:scopedopt",
        "② importNode(tpl.content) options 形 scoped 域升级: {}", out
    );
    assert_eq!(
        segs[2], "f3:globaldefault",
        "③ importNode(tpl.content) options 形全局默认升级: {}", out
    );
    assert_eq!(segs[3], "f4:nulldomain", "④ CCF template ctx null 域＋方法面: {}", out);
    assert_eq!(segs[4], "f5:scopedctx", "⑤ CCF scoped div ctx 升级: {}", out);
    assert_eq!(segs[5], "f6:nullsticky", "⑥ cer DSR 克隆影树 null 粘滞: {}", out);
    assert_eq!(
        segs[6], "f7:targetreg",
        "⑦ 源 emptyRegistry 域保持（期望域重钉）: {}", out
    );
    assert_eq!(
        segs[7], "f8:parentanchored",
        "⑧ 主文档 append 漏斗容器域根父（scoped 保持 null／body 重域 global）: {}", out
    );
}
