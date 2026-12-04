// 刀186 常驻钉测（2026-12-05，wptfyi-dom）：iterator prototype object `next` 品牌
// 门——WPT webidl/ecmascript-binding/iterator-prototype-object.html 子测「next()
// throws TypeError when called on ineligible receiver」根因＝proto.next 是无门 stub
//（任意 this 返 {done:true}）。本刀：per-proto WeakSet 品牌注册表（_ZW_ITER_BRAND_MAP，
// 实例在 _zwHeadersLiveIter 创建时注册），门内 brand check 过后委托 receiver 的 own
// live next；ineligible receiver（裸对象／跨接口迭代器）抛 TypeError。断言形状纪律
// 同 part226-233：JSON dump 转义串形。
// https://webidl.spec.whatwg.org/#es-iterators

#[test]
fn test_iter_proto_next_brand_gate_k186_pins() {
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
      var _k186 = {};
      function _cap(name, fn) {
        try { fn(); _k186[name] = 'NO-THROW'; } catch (e) { _k186[name] = e.name; }
      }
      // Headers 形：proto 提取＋标签面（k180 回归）
      var _h = new Headers();
      _h.set('a', '1'); _h.set('b', '2');
      var _it = _h.entries();
      var _hp = Object.getPrototypeOf(_it);
      _k186['tag'] = Object.prototype.toString.call(_hp);
      _k186['tagInst'] = Object.prototype.toString.call(_it);
      // eligible receiver：proto.next.call(it) 推进 live 迭代（门内委托 own next）
      var _r1 = _hp.next.call(_it);
      _k186['elig1'] = JSON.stringify(_r1);
      _k186['elig2'] = _hp.next.call(_it).done === false ? 'adv' : 'done';
      // ineligible receiver：裸对象抛 TypeError（WPT 判据原形）
      _cap('inelPlain', function () { _hp.next.call({}); });
      // 跨接口：URLSearchParams 迭代器原型 next 收 Headers 迭代器（他接口品牌）抛
      _cap('inelForeign', function () {
        var _uit = new URLSearchParams('x=1').entries();
        Object.getPrototypeOf(_uit).next.call(_it);
      });
      // 反向：Headers 原型 next 收 URLSearchParams 迭代器抛
      _cap('inelForeign2', function () {
        var _uit = new URLSearchParams('x=1').entries();
        _hp.next.call(_uit);
      });
      // URLSearchParams 形 eligible（本接口品牌过门）
      var _u = new URLSearchParams('x=1');
      var _uit = _u.entries();
      var _up = Object.getPrototypeOf(_uit);
      _k186['uProtoDistinct'] = String(_up !== _hp);
      _k186['uElig'] = JSON.stringify(_up.next.call(_uit));
      // 实例 own next 主通道回归（新实例；门不劫持常规读）
      var _it2 = _h.entries();
      _k186['ownNext'] = _it2.next().done === false ? 'ok' : 'bad';
      // 游标共享：门内委托推进与 own next 同一 live 游标（_it 已耗尽续读 done）
      _k186['exhaust'] = _it.next().done === true ? 'done' : 'bad';
      // 消费路径回归：Symbol.iterator→own next（Array.from/spread 不经门）
      _k186['spread'] = Array.from(_h.keys()).join(',');
      // 原型 own keys 无品牌表污染（字符串键仅 next；tag 为 symbol 键）
      _k186['protoKeys'] = JSON.stringify(Reflect.ownKeys(_hp).filter(function (k) { return typeof k === 'string'; }));
      globalThis.__zwK186Pin = JSON.stringify(_k186);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK186Pin").unwrap().value;
    // k180 标签面回归：原型/实例 class string
    assert!(
        raw.contains("\"tag\":\"[object Headers Iterator]\"")
            && raw.contains("\"tagInst\":\"[object Headers Iterator]\""),
        "iterator 标签面：{}",
        raw
    );
    // eligible receiver：门内委托推进 live 迭代（Headers 两对恰序）
    assert!(
        raw.contains("\"elig1\":\"{\\\"done\\\":false,\\\"value\\\":[\\\"a\\\",\\\"1\\\"]}\"")
            && raw.contains("\"elig2\":\"adv\""),
        "eligible 推进面：{}",
        raw
    );
    // ineligible 三形：裸对象＋跨接口双向全 TypeError（WPT 判据原形）
    assert!(
        raw.contains("\"inelPlain\":\"TypeError\"")
            && raw.contains("\"inelForeign\":\"TypeError\"")
            && raw.contains("\"inelForeign2\":\"TypeError\""),
        "ineligible 品牌门：{}",
        raw
    );
    // per-interface 原型恒等（k180 子测④回归）＋URLSearchParams eligible
    assert!(
        raw.contains("\"uProtoDistinct\":\"true\"")
            && raw.contains("\"uElig\":\"{\\\"done\\\":false,\\\"value\\\":[\\\"x\\\",\\\"1\\\"]}\""),
        "URLSearchParams 形：{}",
        raw
    );
    // own next 主通道（新实例）＋游标共享耗尽面＋消费路径＋原型键面零污染
    assert!(
        raw.contains("\"ownNext\":\"ok\"")
            && raw.contains("\"exhaust\":\"done\"")
            && raw.contains("\"spread\":\"a,b\"")
            && raw.contains("\"protoKeys\":\"[\\\"next\\\"]\""),
        "主通道/游标共享/消费/键面回归：{}",
        raw
    );
}
