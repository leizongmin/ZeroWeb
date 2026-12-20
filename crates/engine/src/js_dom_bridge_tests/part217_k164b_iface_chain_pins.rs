// 刀164b 常驻钉测（2026-12-04，wptfyi-dom）：接口对象 ctor 链全域终修——
// part16 relink 相之后 k129 wrap 换全局槽致 k126 表域外接口（dom.idl 存量族
// Attr/CharacterData/Document/DocumentType/AbortSignal/CustomEvent/StaticRange）
// 的接口对象 [[Prototype]] 指向换手前旧基座函数（idlharness「prototype of X is
// not Y」existence 面 7×2 变体全 F）。修＝part18 刀164b 镜像 k126 ctor 半臂按
// __zwIdlTable 全域父边只错修。本钉锁七链恒等（WebIDL §interface-object
// [[Prototype]]＝父接口对象）＋k126 既有域不回退（Event→Function.prototype／
// Node→EventTarget 正链零触碰）。常驻语料承载＝dom/idlharness 两变体 existence
// 面（runner 全链）。
// https://webidl.spec.whatwg.org/#interface-object

#[test]
fn test_interface_object_ctor_chain_k164b() {
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(crate::js_dom_bridge::generate_js_dom_shim()).unwrap();

    sandbox
        .execute(
            r#"
      var _k164b = {};
      var _pairs = [
        ['Attr', 'Node'], ['CharacterData', 'Node'], ['Document', 'Node'],
        ['DocumentType', 'Node'], ['AbortSignal', 'EventTarget'],
        ['CustomEvent', 'Event'], ['StaticRange', 'AbstractRange']
      ];
      for (var i = 0; i < _pairs.length; i++) {
        var _c = globalThis[_pairs[i][0]];
        var _p = globalThis[_pairs[i][1]];
        _k164b[_pairs[i][0]] = (typeof _c === 'function' && typeof _p === 'function')
          ? String(Object.getPrototypeOf(_c) === _p) : 'absent';
      }
      _k164b['EventNoBase'] =
        String(Object.getPrototypeOf(globalThis.Event) === Function.prototype);
      _k164b['NodeToET'] =
        String(Object.getPrototypeOf(globalThis.Node) === globalThis.EventTarget);
      _k164b['NodeProtoIdentity'] =
        String(Object.getPrototypeOf(globalThis.Attr).prototype === globalThis.Node.prototype);
      globalThis.__k164b = JSON.stringify(_k164b);
"#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__k164b").unwrap().value;
    for (name, parent) in [
        ("Attr", "Node"),
        ("CharacterData", "Node"),
        ("Document", "Node"),
        ("DocumentType", "Node"),
        ("AbortSignal", "EventTarget"),
        ("CustomEvent", "Event"),
        ("StaticRange", "AbstractRange"),
    ] {
        let key = format!("\"{}\":\"{}\"", name, "true");
        assert!(
            raw.contains(&key),
            "{} 接口对象 [[Prototype]] 必须是 {} 接口对象（刀164b 链终修）：{}",
            name,
            parent,
            raw
        );
    }
    assert!(
        raw.contains("\"EventNoBase\":\"true\""),
        "Event 无父接口——[[Prototype]] 恒 Function.prototype（k126 域不回退）：{}",
        raw
    );
    assert!(
        raw.contains("\"NodeToET\":\"true\""),
        "Node→EventTarget 正链零触碰（k126 既有修保持）：{}",
        raw
    );
    assert!(
        raw.contains("\"NodeProtoIdentity\":\"true\""),
        "链终修不换原型对象（wrap 保值挪槽恒等）：{}",
        raw
    );
}
