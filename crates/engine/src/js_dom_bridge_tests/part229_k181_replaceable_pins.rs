// 刀181 常驻钉测（2026-12-04，wptfyi-dom）：window [Replaceable] accessor 三键——
// origin（k174）/event（k102）slot 形 setter 加抛脸分支＋innerWidth（本刀新装
// accessor 化）。WPT webidl/ecmascript-binding/replaceable-setter-throws-if-
// defineownproperty-fails.html 8 test 面核心：Replaceable set＝CreateDataProperty
// 全 desc 覆写——own non-configurable accessor/data 上必败抛 TypeError（真实调
// defineProperty 原生语义裁决），desc 原形保持；configurable 上 slot 落值
//（accessor 永久保持，k102/k174 形不回退）。品牌门 nullish 宽容＋其余抛。
// 断言形状纪律：JSON dump 转义串形；typeof 直拼字段不带引号。
// https://webidl.spec.whatwg.org/#Replaceable

#[test]
fn test_replaceable_window_k181_pins() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(crate::js_dom_bridge::generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            r#"
      var _k181 = {};
      function _shape(k) {
        var d = Object.getOwnPropertyDescriptor(globalThis, k);
        if (!d) return 'missing';
        var s = '{g:' + (typeof d.get) + ',s:' + (typeof d.set) + ',e:' + d.enumerable + ',c:' + d.configurable;
        if ('value' in d) s += ',v:' + JSON.stringify(d.value === undefined ? 'undef' : String(d.value));
        return s + '}';
      }
      // 装载形：三键均 accessor {g,s,e:true,c:true}
      _k181['originLoad'] = _shape('origin');
      _k181['eventLoad'] = _shape('event');
      _k181['innerWidthLoad'] = _shape('innerWidth');
      // 品牌门：desc.get/set.call({}) 抛 TypeError（nullish 宽容面单独不测——call(undefined)
      // 经 k102/k174 语料在案）
      function _brand(k) {
        var d = Object.getOwnPropertyDescriptor(globalThis, k);
        try { d.get.call({}); return 'GET-NO-THROW'; } catch (e) { if (e.name !== 'TypeError') return 'WRONG:' + e.name; }
        try { d.set.call({}, 1); return 'SET-NO-THROW'; } catch (e) { return String(e.name); }
      }
      _k181['originBrand'] = _brand('origin');
      _k181['eventBrand'] = _brand('event');
      _k181['innerWidthBrand'] = _brand('innerWidth');
      // slot 回归（configurable 路径）：innerWidth 赋值→读回（part01b resize 钩子同槽）；
      // event 赋值→读回→还原；origin 动态读（slot 未置时 location.origin）→赋值→读回
      globalThis.innerWidth = 640;
      _k181['iwSlot'] = String(globalThis.innerWidth);
      var _evPrev = globalThis.event;
      globalThis.event = 'sentinel';
      _k181['evSlot'] = String(globalThis.event);
      globalThis.event = _evPrev;
      var _orLoc = String(globalThis.origin);
      _k181['orDynamic'] = String(_orLoc === (globalThis.location && globalThis.location.origin) || _orLoc === 'null');
      globalThis.origin = 'custom-origin';
      _k181['orSlot'] = String(globalThis.origin);
      // === event data 形（WPT 判据）：set fn → defineProperty {value:1,w:false,c:false}
      // → set.call 抛 TypeError → desc {v:1,w:false,e:true,c:false} ===
      var _evSet = Object.getOwnPropertyDescriptor(globalThis, 'event').set;
      Object.defineProperty(globalThis, 'event', { value: 1, writable: false, configurable: false });
      var _evThrew = null;
      try { _evSet.call(globalThis, 2); } catch (e) { _evThrew = e.name; }
      _k181['evThrow'] = _evThrew || 'NO-THROW';
      _k181['evAfter'] = _shape('event');
      // === origin accessor 形：defineProperty {configurable:false} → 赋值抛 →
      // desc {g,s,e:true,c:false} ===
      Object.defineProperty(globalThis, 'origin', { configurable: false });
      var _orThrew = null;
      try { globalThis.origin = 1; } catch (e) { _orThrew = e.name; }
      _k181['orThrow'] = _orThrew || 'NO-THROW';
      _k181['orAfter'] = _shape('origin');
      // === innerWidth accessor 形：同 origin ===
      Object.defineProperty(globalThis, 'innerWidth', { configurable: false });
      var _iwThrew = null;
      try { globalThis.innerWidth = 1; } catch (e) { _iwThrew = e.name; }
      _k181['iwThrow'] = _iwThrew || 'NO-THROW';
      _k181['iwAfter'] = _shape('innerWidth');
      globalThis.__zwK181Pin = JSON.stringify(_k181);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK181Pin").unwrap().value;
    // 装载形三键 accessor＋品牌门全 TypeError
    assert!(
        raw.contains("\"originLoad\":\"{g:function,s:function,e:true,c:true}\"")
            && raw.contains("\"eventLoad\":\"{g:function,s:function,e:true,c:true}\"")
            && raw.contains("\"innerWidthLoad\":\"{g:function,s:function,e:true,c:true}\"")
            && raw.contains("\"originBrand\":\"TypeError\"")
            && raw.contains("\"eventBrand\":\"TypeError\"")
            && raw.contains("\"innerWidthBrand\":\"TypeError\""),
        "装载形＋品牌门：{}",
        raw
    );
    // slot 回归（configurable 落值路径）＋origin 动态读
    assert!(
        raw.contains("\"iwSlot\":\"640\"")
            && raw.contains("\"evSlot\":\"sentinel\"")
            && raw.contains("\"orDynamic\":\"true\"")
            && raw.contains("\"orSlot\":\"custom-origin\""),
        "slot 回归面：{}",
        raw
    );
    // 抛脸三键＋desc 原形保持（event data 形 / origin·innerWidth accessor 形）
    assert!(
        raw.contains("\"evThrow\":\"TypeError\"")
            && raw.contains("\"evAfter\":\"{g:undefined,s:undefined,e:true,c:false,v:\\\"1\\\"}\"")
            && raw.contains("\"orThrow\":\"TypeError\"")
            && raw.contains("\"orAfter\":\"{g:function,s:function,e:true,c:false}\"")
            && raw.contains("\"iwThrow\":\"TypeError\"")
            && raw.contains("\"iwAfter\":\"{g:function,s:function,e:true,c:false}\""),
        "Replaceable set 抛脸＋desc 保持：{}",
        raw
    );
}
