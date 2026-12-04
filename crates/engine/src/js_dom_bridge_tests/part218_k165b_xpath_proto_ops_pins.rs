// 刀165b 常驻钉测（2026-12-04，wptfyi-dom）：Document.prototype XPathEvaluatorBase
// 三操作描述符面——刀111' 兜底臂以描述符对象字面量匿名函数挂载，属性键推断
// name="value"、evaluate 声明形参 5 个→length 5（IDL 最小重载数 2）＝idlharness
// do_member_operation_asserts「property has wrong .name/.length」3F×2 变体。
// 修＝具名函数表达式＋evaluate .length=2。本钉锁三操作 fn.name/fn.length 恒等
//（WebIDL §es-operations：name＝成员名、length＝必选参数个数）；行为面（求值/
// too-few TypeError）由既有 arity 门保持，instance 侧 own 方法不受影响。
// 常驻语料承载＝dom/idlharness 两变体 operation 面三键（runner 全链）。
// https://webidl.spec.whatwg.org/#es-operations

#[test]
fn test_document_xpath_proto_ops_k165b() {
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
      var _k165b = {};
      var _ops = [['createExpression', 'createExpression', 1],
                  ['createNSResolver', 'createNSResolver', 1],
                  ['evaluate', 'evaluate', 2]];
      for (var i = 0; i < _ops.length; i++) {
        var _key = _ops[i][0];
        var _fn = Object.getOwnPropertyDescriptor(globalThis.Document.prototype, _key);
        _k165b[_key] = (_fn && typeof _fn.value === 'function')
          ? _fn.value.name + ':' + _fn.value.length
          : 'absent';
      }
      _k165b['InstanceEval'] = String(typeof globalThis.document.evaluate === 'function');
      globalThis.__k165b = JSON.stringify(_k165b);
"#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__k165b").unwrap().value;
    assert!(
        raw.contains("\"createExpression\":\"createExpression:1\""),
        "Document.prototype.createExpression name/length 必须＝成员名/必选参数数（刀165b）：{}",
        raw
    );
    assert!(
        raw.contains("\"createNSResolver\":\"createNSResolver:1\""),
        "Document.prototype.createNSResolver name/length 必须＝成员名/必选参数数（刀165b）：{}",
        raw
    );
    assert!(
        raw.contains("\"evaluate\":\"evaluate:2\""),
        "Document.prototype.evaluate name/length 必须＝evaluate/2（旧形 value:5）：{}",
        raw
    );
    assert!(
        raw.contains("\"InstanceEval\":\"true\""),
        "document.evaluate 实例侧 own 方法在案不回退（刀94 面保持；实例面无 name/length 断言）：{}",
        raw
    );
}
