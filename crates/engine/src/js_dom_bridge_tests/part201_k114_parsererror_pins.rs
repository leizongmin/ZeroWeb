// 刀114'（wptfyi-dom，domparsing parsererror 簇）：XML mime well-formedness
// 前置校验＋parsererror 错误文档合成常驻钉。缺陷面：parseFromString XML mime
// 旧走 HTML 管线零 well-formedness 检查——17 畸形谱（未声明前缀/坏标签/交错
// 闭合/缺引号值/保留前缀声明等）＋PUBLIC 缺 SystemLiteral＋根后残尾全部静默
// 解析成普通文档（WPT DOMParser-parseFromString-xml-parsererror 19F＋
// DOMParser-parseFromString-xml error-document 4F＋doctype 1F）。修复：源串
// 先经 _zwXmlWf114 扫描——失败换合成错误文档（Firefox 形：documentElement＝
// mozilla ns parsererror 根；根前 PI/注释保留＝PI-attributes xml-parser 源
// firstChild 断言兼容），合法经 _zwXmlNorm114 归一化（doctype 内部子集剥除/
// CDATA 展开为转义文本/ENTITY 展开/孤立代理→U+FFFD）再走既有 HTML 管线。
// 钉断言面：①畸形谱 error-doc 形（ns/localName/tagName/getElementsByTagName
// 恰一/contentType 保持）②合法 XML 零变化守卫 ③PI-only 错误文档 firstChild
// PI 存活 ④CDATA 代理归一化 ⑤内部子集 doctype face＋实体展开 ⑥HTML mime
// 零变化守卫。WPT 上游 domparsing 腿为判读通道（本钉防跨刀回归）。
// https://www.w3.org/TR/xml/#sec-well-formed
// https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#dom-domparser-parsefromstring

/// 刀114' 钉共用沙箱装配（同 part119 t72_sandbox 形制）。
macro_rules! k114_sandbox {
    () => {{
        use std::sync::{Arc, Mutex};
        use zero_script_sandbox::{Sandbox, V8Sandbox};

        let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
            persistent_context: true,
            ..Default::default()
        })
        .unwrap();
        sandbox.execute(generate_js_dom_shim()).unwrap();
        let mutations = Arc::new(Mutex::new(Vec::<DomMutation>::new()));
        let dom_html = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
        let page_url = Arc::new(Mutex::new("https://zero.test/k114".to_string()));
        let canvas_registry = Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
        sandbox
    }};
}

/// ①畸形谱 error-doc 形＋contentType 保持（17 谱抽样：未声明前缀/坏标签/交错
/// 闭合/缺值属性/保留前缀声明）＋合法 XML 零变化守卫。
#[test]
fn domparser_xml_wf_error_document_k114() {
    let mut sandbox = k114_sandbox!();
    sandbox
        .execute(
            "globalThis.__r114 = [];
             var samples = [
               '<span x:test=\"testing\">1</span>',
               '< span>2</span>',
               '<span><em>4</span></em>',
               '<span novalue>9</span>',
               '<span xmlns:xmlns=\"\">13</span>',
               '<span data-test=testing>14</span>',
             ];
             for (var k = 0; k < samples.length; k++) {
               var doc = new DOMParser().parseFromString(samples[k], 'text/xml');
               var de = doc.documentElement;
               var ok = de
                 && de.namespaceURI === 'http://www.mozilla.org/newlayout/xml/parsererror.xml'
                 && de.localName === 'parsererror'
                 && de.tagName === 'parsererror'
                 && doc.getElementsByTagName('parsererror').length === 1
                 && doc.contentType === 'text/xml'
                 && (doc instanceof Document);
               __r114.push(ok ? '1' : '0:' + samples[k]);
             }
             var good = new DOMParser().parseFromString('<foo/>', 'text/xml');
             __r114.push(good.documentElement.namespaceURI === null ? '1' : '0:good-ns');
             __r114.push(good.documentElement.localName === 'foo' ? '1' : '0:good-local');
             __r114.push(good.getElementsByTagName('parsererror').length === 0 ? '1' : '0:good-count');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r114.join('|')").unwrap().value;
    for (idx, part) in out.split('|').enumerate() {
        assert_eq!(part, "1", "畸形谱第 {} 形 error-doc 形失配: {}", idx, part);
    }
}

/// ②PUBLIC 缺 SystemLiteral → 错误文档（getElementById 不可见）；空串/引号值
/// SystemLiteral 合法保留原解析。
#[test]
fn domparser_xml_doctype_system_id_k114() {
    let mut sandbox = k114_sandbox!();
    sandbox
        .execute(
            "var missing = new DOMParser().parseFromString(
                '<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Strict//EN\"><html><div id=\"test\"/></html>',
                'application/xhtml+xml');
             var empty = new DOMParser().parseFromString(
                '<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Strict//EN\" \"\"><html><div id=\"test\"/></html>',
                'application/xhtml+xml');
             var quoted = new DOMParser().parseFromString(
                '<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Strict//EN\" \"x\"><html><div id=\"test\"/></html>',
                'application/xhtml+xml');
             globalThis.__r114b = [
               missing.documentElement.localName === 'parsererror'
                 && missing.documentElement.namespaceURI === 'http://www.mozilla.org/newlayout/xml/parsererror.xml'
                 && missing.getElementById('test') === null ? '1' : '0:missing',
               empty.getElementById('test') !== null ? '1' : '0:empty',
               quoted.getElementById('test') !== null ? '1' : '0:quoted',
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r114b").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "PUBLIC 缺 SystemLiteral → parsererror 错误文档且 #test 不可见");
    assert_eq!(parts[1], "1", "空串 SystemLiteral 合法（非错误文档）");
    assert_eq!(parts[2], "1", "引号 SystemLiteral 合法（非错误文档）");
}

/// ③PI-only 错误文档：firstChild PI 视图存活（processing-instruction-attributes
/// xml-parser 源依赖——Blink 兼容 hybrid：根前 PI 保留于文档子级）。
#[test]
fn domparser_xml_pi_only_error_firstchild_k114() {
    let mut sandbox = k114_sandbox!();
    sandbox
        .execute(
            "var doc = new DOMParser().parseFromString('<?t a=\"b\" x=\"yy\"?>', 'application/xml');
             var pi = doc.firstChild;
             var de = doc.documentElement;
             globalThis.__r114c = [
               pi && pi.nodeType === 7 ? '1' : '0:nodeType',
               pi && pi.target === 't' ? '1' : '0:target',
               pi && pi.data === 'a=\"b\" x=\"yy\"' ? '1' : '0:data',
               de && de.localName === 'parsererror'
                 && de.namespaceURI === 'http://www.mozilla.org/newlayout/xml/parsererror.xml' ? '1' : '0:root',
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r114c").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "PI-only 错误文档 firstChild nodeType 7（PROCESSING_INSTRUCTION_NODE，corpus 同款）");
    assert_eq!(parts[1], "1", "PI target 恒等");
    assert_eq!(parts[2], "1", "PI data 恒等（R123 属性序列化源）");
    assert_eq!(parts[3], "1", "documentElement 仍为 mozilla ns parsererror");
}

/// ④CDATA 代理归一化：孤立代理→U+FFFD、合法代理对保留（crbug.com/40814739）。
#[test]
fn domparser_xml_cdata_surrogate_k114() {
    let mut sandbox = k114_sandbox!();
    sandbox
        .execute(
            "var lone = new DOMParser().parseFromString(
                '<rss><title><![CDATA[broken ' + String.fromCharCode(0xD83C) + ']]></title></rss>', 'text/xml');
             var fire = String.fromCharCode(0xD83D, 0xDD25);
             var pair = new DOMParser().parseFromString(
                '<rss><title><![CDATA[works ' + fire + ']]></title></rss>', 'text/xml');
             globalThis.__r114d = [
               lone.documentElement.localName === 'rss' ? '1' : '0:root',
               lone.querySelector('title').textContent === 'broken \\uFFFD' ? '1' : '0:lone',
               pair.querySelector('title').textContent === 'works ' + fire ? '1' : '0:pair',
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r114d").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "CDATA 代理归一化文档根元素 rss");
    assert_eq!(parts[1], "1", "孤立代理替换 U+FFFD");
    assert_eq!(parts[2], "1", "合法代理对保留");
}

/// ⑤内部子集：doctype face（name/publicId/systemId 恒 ''）＋ENTITY 引用展开
/// ＋XMLSerializer doctype/documentElement 序列化形。
#[test]
fn domparser_xml_internal_subset_entity_k114() {
    let mut sandbox = k114_sandbox!();
    sandbox
        .execute(
            "var doc = new DOMParser().parseFromString(
                '<!DOCTYPE foo [ <!ENTITY x \"y\"> ]><foo>&x;</foo>', 'text/xml');
             var dt = doc.doctype;
             globalThis.__r114e = [
               dt && dt.nodeType === 10 ? '1' : '0:nodeType',
               dt && dt.name === 'foo' ? '1' : '0:name',
               dt && dt.publicId === '' && dt.systemId === '' ? '1' : '0:ids',
               new XMLSerializer().serializeToString(doc.documentElement) === '<foo>y</foo>' ? '1' : '0:ser',
               (dt ? new XMLSerializer().serializeToString(dt) === '<!DOCTYPE foo>' : false) ? '1' : '0:dtser',
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r114e").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "doc.doctype face nodeType 10");
    assert_eq!(parts[1], "1", "doctype name foo");
    assert_eq!(parts[2], "1", "doctype publicId/systemId 恒空串（spec DOMString）");
    assert_eq!(parts[3], "1", "ENTITY 引用展开（documentElement 序列化 <foo>y</foo>）");
    assert_eq!(parts[4], "1", "doctype 序列化 <!DOCTYPE foo>（内部子集不序列化）");
}

/// ⑥HTML mime 零变化守卫：text/html 不进校验器（畸形 HTML 照旧 HTML 容错解析）。
#[test]
fn domparser_html_mime_wf_bypass_k114() {
    let mut sandbox = k114_sandbox!();
    sandbox
        .execute(
            "var doc = new DOMParser().parseFromString('<span x:test=\"testing\">1</span>', 'text/html');
             var unclosed = new DOMParser().parseFromString('<foo>', 'text/html');
             globalThis.__r114f = [
               doc.documentElement.localName === 'html'
                 && doc.getElementsByTagName('span').length === 1 ? '1' : '0:html-span',
               unclosed.getElementsByTagName('foo').length === 1 ? '1' : '0:html-foo',
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r114f").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "text/html 未声明前缀属性照旧解析成 html>span（校验器不进 HTML mime）");
    assert_eq!(parts[1], "1", "text/html 未闭合标签照旧容错解析（foo 在树内）");
}
