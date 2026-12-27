// 刀k564（wptfyi-network）：Streams WebIDL 原型面回归钉。
// 覆盖 constructor 必须 new、reader/controller/strategy 方法与 accessor 在 prototype、
// TransformStream readonly accessor 无 setter、ReadableStream.from 名长。
// <https://streams.spec.whatwg.org/>

fn k564_streams_sandbox() -> zero_script_sandbox::V8Sandbox {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> =
        Arc::new(Mutex::new("<html><body><div id='d'>x</div></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://wpt.test:8000/streams/x.html".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
}

#[test]
fn test_streams_idl_prototypes_r564() {
    use zero_script_sandbox::Sandbox;
    let mut sandbox = k564_streams_sandbox();
    sandbox
        .execute(
            "var rs = new ReadableStream();\
             var rdr = rs.getReader();\
             var ts = new TransformStream();\
             var st = new CountQueuingStrategy({ highWaterMark: 5 });\
             var ws = new WritableStream();\
             var wr = ws.getWriter();\
             var out = [];\
             out.push(Object.getOwnPropertyDescriptor(ReadableStream.prototype, 'getReader').value.name);\
             out.push(String(Object.prototype.hasOwnProperty.call(rs, 'getReader')));\
             out.push(String(rdr instanceof ReadableStreamDefaultReader));\
             out.push(String(Object.getOwnPropertyDescriptor(ReadableStreamDefaultReader.prototype, 'read').value.name === 'read'));\
             out.push(String(Object.getOwnPropertyDescriptor(ReadableStreamDefaultReader.prototype, 'read').value.length === 0));\
             out.push(String(Object.getOwnPropertyDescriptor(TransformStream.prototype, 'readable').set === undefined));\
             out.push(String(Object.getOwnPropertyDescriptor(CountQueuingStrategy.prototype, 'highWaterMark').get.call(st) === 5));\
             out.push(String(st.size === new CountQueuingStrategy({ highWaterMark: 1 }).size));\
             out.push(String(wr instanceof WritableStreamDefaultWriter));\
             out.push(String(Object.getOwnPropertyDescriptor(WritableStreamDefaultWriter.prototype, 'write').value.name === 'write'));\
             out.push(ReadableStream.from.name + ':' + ReadableStream.from.length);\
             var threwReadable = false, threwWritable = false;\
             try { ReadableStream(); } catch (e) { threwReadable = e instanceof TypeError; }\
             try { WritableStream(); } catch (e) { threwWritable = e instanceof TypeError; }\
             out.push(String(threwReadable) + ',' + String(threwWritable));\
             globalThis.__r = out.join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r").unwrap().value,
        "getReader|false|true|true|true|true|true|true|true|true|from:1|true,true",
        "Streams 接口原型/构造器/accessor/静态方法描述符"
    );
}
