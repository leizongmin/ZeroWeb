// 刀116'（wptfyi-dom，domparsing XMLSerializer 簇）：XMLSerializer 命名空间序列化
// 全机常驻钉。缺陷面：serializeToString 旧实现零 namespace prefix 机——不产 xmlns
// 声明、不做前缀检索/生成、不剥冗余/inconsistent xmlns 声明（WPT
// XMLSerializer-serializeToString 24F＋xml-serialization 2F）。修复（part02.js）：
// 按 DOM-Parsing §3.2.1 全算法重写 _zwXmlSerializeNode——namespace prefix map
//（URI→前缀序表 MRU）＋recording the namespace＋元素 qname 七分支＋属性循环
//（XMLNS skip 组/候选前缀/生成 ns${index} 全局计数器）＋document/fragment 全子
// 序列化；配套三世界 attr ns 印桥（_zwParseEl setAttributeNS 委托 mut 树权威记录、
// setAttribute xmlns 形名显式 null 印、_ensureMutTree mime 门 ns 链补印、轻量
// createElement 工厂 __zwAttrNsMeta）。钉断言面（字节级，语料同源）：①前缀替换/
// 最近声明检索 ②生成前缀 ns${index}＋#44 重复声明保留＋#29 NOT-preserved ③
// XLink 信任形（无声明保留原前缀 vs 有声明生成）④#47 redundant/inconsistent/
// 按局部名剥除＋line295 共存面 ⑤自闭合三判别＋default-reset＋xml: 前缀元素
// ⑥Document 遍历＋text/attr 转义回归。WPT 上游 domparsing 腿为判读通道（本钉
// 防跨刀回归）。
// https://w3c.github.io/DOM-Parsing/#xml-serializing-an-element

/// 刀116' 钉共用沙箱装配（同 part201 k114_sandbox 形制）。
macro_rules! k116_sandbox {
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
        let page_url = Arc::new(Mutex::new("https://zero.test/k116".to_string()));
        let canvas_registry = Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
        sandbox
    }};
}

/// ①前缀替换/最近声明检索（语料同字节）：无前缀 attr 落 MRU 已声明前缀；带前缀
/// attr 被同 ns 既有前缀替换；跨兄弟子树最近声明（x1）胜出；#45 异 ns 同名前缀
/// 按最近声明取 q。
#[test]
fn xmlserial_prefix_replacement_k116() {
    let mut sandbox = k116_sandbox!();
    sandbox
        .execute(
            "var P = function (s) { return new DOMParser().parseFromString(s, 'text/xml'); };
             var S = function (n) { return new XMLSerializer().serializeToString(n); };
             var r1 = P('<r xmlns:xx=\"uri\"></r>').documentElement;
             r1.setAttributeNS('uri', 'name', 'v');
             var r2 = P('<r xmlns:xx=\"uri\"></r>').documentElement;
             r2.setAttributeNS('uri', 'p:name', 'v');
             var r3 = P('<el1 xmlns:p=\"u1\" xmlns:q=\"u1\"><el2 xmlns:q=\"u2\"/></el1>').documentElement;
             r3.firstChild.setAttributeNS('u1', 'name', 'v');
             var r4 = P('<r xmlns:x0=\"uri\" xmlns:x2=\"uri\"><b xmlns:x1=\"uri\"/></r>').documentElement;
             r4.firstChild.setAttributeNS('uri', 'name', 'v');
             globalThis.__r116a = [
               S(r1) === '<r xmlns:xx=\"uri\" xx:name=\"v\"/>' ? '1' : '0:' + S(r1),
               S(r2) === '<r xmlns:xx=\"uri\" xx:name=\"v\"/>' ? '1' : '0:' + S(r2),
               S(r3) === '<el1 xmlns:p=\"u1\" xmlns:q=\"u1\"><el2 xmlns:q=\"u2\" q:name=\"v\"/></el1>' ? '1' : '0:' + S(r3),
               S(r4) === '<r xmlns:x0=\"uri\" xmlns:x2=\"uri\"><b xmlns:x1=\"uri\" x1:name=\"v\"/></r>' ? '1' : '0:' + S(r4),
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r116a").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "无前缀 attr 落 MRU 已声明前缀 xx: {}", parts[0]);
    assert_eq!(parts[1], "1", "带前缀 p:name 被同 ns 既有前缀 xx 替换: {}", parts[1]);
    assert_eq!(parts[2], "1", "#45 异 ns 同名前缀按子树最近声明取 q: {}", parts[2]);
    assert_eq!(parts[3], "1", "最近声明 x1 胜出（非首个 x0）: {}", parts[3]);
}

/// ②生成前缀 ns${index} 全局计数器（跨元素递增）＋#44 与既有 xmlns:ns1 撞名不避让
///（重复声明保留）＋#29 NOT-preserved（既有声明存在 → attr 前缀不信任，生成 ns1）。
#[test]
fn xmlserial_generated_prefix_k116() {
    let mut sandbox = k116_sandbox!();
    sandbox
        .execute(
            "var P = function (s) { return new DOMParser().parseFromString(s, 'text/xml'); };
             var S = function (n) { return new XMLSerializer().serializeToString(n); };
             var r1 = P('<root><child1/><child2/></root>').documentElement;
             r1.firstChild.setAttributeNS('uri1', 'attr1', 'value1');
             r1.firstChild.setAttributeNS('uri2', 'attr2', 'value2');
             r1.lastChild.setAttributeNS('uri3', 'attr3', 'value3');
             var r2 = P('<root xmlns:ns2=\"uri2\"><child xmlns:ns1=\"uri1\"/></root>').documentElement;
             r2.firstChild.setAttributeNS('uri3', 'attr1', 'value1');
             var r3 = P('<r xmlns:xx=\"uri\"></r>').documentElement;
             r3.setAttributeNS('uri2', 'p:name', 'value');
             globalThis.__r116b = [
               S(r1) === '<root><child1 xmlns:ns1=\"uri1\" ns1:attr1=\"value1\" xmlns:ns2=\"uri2\" ns2:attr2=\"value2\"/><child2 xmlns:ns3=\"uri3\" ns3:attr3=\"value3\"/></root>' ? '1' : '0:' + S(r1),
               S(r2) === '<root xmlns:ns2=\"uri2\"><child xmlns:ns1=\"uri1\" xmlns:ns1=\"uri3\" ns1:attr1=\"value1\"/></root>' ? '1' : '0:' + S(r2),
               S(r3) === '<r xmlns:xx=\"uri\" xmlns:ns1=\"uri2\" ns1:name=\"value\"/>' ? '1' : '0:' + S(r3),
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r116b").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "生成前缀 ns1/ns2/ns3 跨元素全局递增: {}", parts[0]);
    assert_eq!(parts[1], "1", "#44 撞名 ns1 不避让（重复声明保留）: {}", parts[1]);
    assert_eq!(parts[2], "1", "#29 既有声明存在 → attr 前缀不信任生成 ns1: {}", parts[2]);
}

/// ③XLink 信任形（浏览器真值分岔，语料 'no special handling for XLink'）：全序列化
/// 无任何非 XML 声明入 map 时保留 attr 自带前缀（xl:type）＋发射声明；同 ns 无前缀
/// attr 仍生成 ns1（href）。产物为 XML 文档 createElement 轻量节点（__zwAttrNsMeta 面）。
#[test]
fn xmlserial_xlink_trust_k116() {
    let mut sandbox = k116_sandbox!();
    sandbox
        .execute(
            "var d = new DOMParser().parseFromString('<w/>', 'text/xml');
             var S = function (n) { return new XMLSerializer().serializeToString(n); };
             var r1 = d.createElement('root');
             r1.setAttributeNS('http://www.w3.org/1999/xlink', 'href', 'v');
             var r2 = d.createElement('root');
             r2.setAttributeNS('http://www.w3.org/1999/xlink', 'xl:type', 'v');
             globalThis.__r116c = [
               S(r1) === '<root xmlns:ns1=\"http://www.w3.org/1999/xlink\" ns1:href=\"v\"/>' ? '1' : '0:' + S(r1),
               S(r2) === '<root xmlns:xl=\"http://www.w3.org/1999/xlink\" xl:type=\"v\"/>' ? '1' : '0:' + S(r2),
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r116c").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "XLink 无前缀 attr 生成 ns1（无特殊处理）: {}", parts[0]);
    assert_eq!(parts[1], "1", "XLink xl 前缀信任保留（无声明入 map 时）: {}", parts[1]);
}

/// ④#47 redundant/inconsistent/按局部名剥除＋line295 共存面：redundant xmlns 三案
///（''/同 ns 冗余剥除）＋inconsistent 五子案（setAttributeNS(XMLNS,'xmlns',x) 印记
/// 分流）＋drop-by-local-name 三案（setAttribute 字面 xmlns null 印剥除）＋恒等
/// no-redundant-empty＋xmlns="" 与 xmlns:foo="" 共存（浏览器真值例外面）。
#[test]
fn xmlserial_inconsistent_xmlns_k116() {
    let mut sandbox = k116_sandbox!();
    sandbox
        .execute(
            "var P = function (s) { return new DOMParser().parseFromString(s, 'text/xml'); };
             var S = function (n) { return new XMLSerializer().serializeToString(n); };
             var XL = 'http://www.w3.org/2000/xmlns/';
             var a1 = S(P('<root><child xmlns=\"\"/></root>').documentElement);
             var a2 = S(P('<root xmlns=\"\"><child xmlns=\"\"/></root>').documentElement);
             var a3 = S(P('<root xmlns=\"u1\"><child xmlns=\"u1\"/></root>').documentElement);
             var b = P('<root xmlns=\"uri1\"/>').documentElement;
             var mk = function (tag, ns, q, v) {
               var el = ns === null ? b.ownerDocument.createElement(tag) : b.ownerDocument.createElementNS(ns, tag);
               el.setAttributeNS(XL, q, v);
               b.appendChild(el);
             };
             mk('child', null, 'xmlns', 'FAIL1');
             mk('child2', 'uri2', 'xmlns', 'FAIL2');
             mk('child3', 'uri1', 'xmlns', 'FAIL3');
             mk('child4', 'uri4', 'xmlns', 'uri4');
             mk('child5', null, 'xmlns', '');
             var c1 = P('<package></package>').documentElement;
             c1.setAttribute('xmlns', 'http://www.idpf.org/2007/opf');
             c1.appendChild(c1.ownerDocument.createElement('manifest')).setAttribute('xmlns', 'http://www.idpf.org/2007/opf');
             var c2 = P('<package xmlns=\"http://www.idpf.org/2007/opf\"></package>').documentElement;
             c2.appendChild(c2.ownerDocument.createElement('manifest')).setAttribute('xmlns', 'http://www.idpf.org/2007/opf');
             var c3 = P('<package xmlns=\"http://www.idpf.org/2007/opf\"></package>').documentElement;
             c3.appendChild(c3.ownerDocument.createElement('manifest'));
             var d1 = P('<root xmlns=\"urn:bar\"><outer xmlns=\"\"><inner>value1</inner></outer></root>').documentElement;
             var e1 = P('<root xmlns=\"\" xmlns:foo=\"urn:bar\"/>').documentElement;
             e1.setAttributeNS(XL, 'xmlns:foo', '');
             globalThis.__r116d = [
               a1 === '<root><child/></root>' ? '1' : '0:' + a1,
               a2 === '<root><child/></root>' ? '1' : '0:' + a2,
               a3 === '<root xmlns=\"u1\"><child/></root>' ? '1' : '0:' + a3,
               S(b) === '<root xmlns=\"uri1\"><child xmlns=\"\"/><child2 xmlns=\"uri2\"/><child3/><child4 xmlns=\"uri4\"/><child5 xmlns=\"\"/></root>' ? '1' : '0:' + S(b),
               S(c1) === '<package><manifest/></package>' ? '1' : '0:' + S(c1),
               S(c2) === '<package xmlns=\"http://www.idpf.org/2007/opf\"><manifest xmlns=\"\"/></package>' ? '1' : '0:' + S(c2),
               S(c3) === '<package xmlns=\"http://www.idpf.org/2007/opf\"><manifest xmlns=\"\"/></package>' ? '1' : '0:' + S(c3),
               S(d1) === '<root xmlns=\"urn:bar\"><outer xmlns=\"\"><inner>value1</inner></outer></root>' ? '1' : '0:' + S(d1),
               S(e1) === '<root xmlns=\"\" xmlns:foo=\"\"/>' ? '1' : '0:' + S(e1),
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r116d").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "#47 redundant xmlns=\"\" 剥除: {}", parts[0]);
    assert_eq!(parts[1], "1", "#47 redundant 根+子 xmlns=\"\" 双剥: {}", parts[1]);
    assert_eq!(parts[2], "1", "#47 redundant 同 ns 根保子剥: {}", parts[2]);
    assert_eq!(parts[3], "1", "#47 inconsistent 五子案全字节: {}", parts[3]);
    assert_eq!(parts[4], "1", "setAttribute 字面 xmlns 按局部名剥除（root1）: {}", parts[4]);
    assert_eq!(parts[5], "1", "drop-by-local-name root2（manifest xmlns=\"\"）: {}", parts[5]);
    assert_eq!(parts[6], "1", "drop-by-local-name root3（无 setAttribute 同形）: {}", parts[6]);
    assert_eq!(parts[7], "1", "no-redundant-empty 恒等（outer xmlns=\"\" 必要保留）: {}", parts[7]);
    assert_eq!(parts[8], "1", "xmlns=\"\" 与 xmlns:foo=\"\" 共存（他绑例外面）: {}", parts[8]);
}

/// ⑤自闭合三判别（按元素 ns：HTML void ` />`／HTML 空全尾／非 HTML `/>`）＋void 带
/// 子全尾标签＋default-reset（replaceChild 换 urn:foo 元素后 child1 xmlns=\"\" 重置）
/// ＋xml: 前缀元素（XML ns 候选前缀 xml 复用、声明零发射）。
#[test]
fn xmlserial_selfclose_and_reset_k116() {
    let mut sandbox = k116_sandbox!();
    sandbox
        .execute(
            "var P = function (s) { return new DOMParser().parseFromString(s, 'text/xml'); };
             var S = function (n) { return new XMLSerializer().serializeToString(n); };
             var XMLNS = 'http://www.w3.org/XML/1998/namespace';
             var img = document.createElement('img');
             img.appendChild(document.createElement('style'));
             img.appendChild(document.createElement('style'));
             var br = document.createElement('br');
             var div = document.createElement('div');
             var root = P('<root><child1>value1</child1></root>').documentElement;
             var element = root.ownerDocument.createElementNS('urn:foo', 'another');
             var child1 = root.firstChild;
             root.replaceChild(element, child1);
             element.appendChild(child1);
             var xr = P('<root/>').documentElement;
             var foo = xr.ownerDocument.createElementNS(XMLNS, 'foo');
             var bar = xr.ownerDocument.createElementNS(XMLNS, 'bar');
             foo.appendChild(bar);
             xr.appendChild(foo);
             var x2 = P('<w/>').documentElement.ownerDocument.createElement('x');
             globalThis.__r116e = [
               S(img) === '<img xmlns=\"http://www.w3.org/1999/xhtml\"><style></style><style></style></img>' ? '1' : '0:' + S(img),
               S(br) === '<br xmlns=\"http://www.w3.org/1999/xhtml\" />' ? '1' : '0:' + S(br),
               S(div) === '<div xmlns=\"http://www.w3.org/1999/xhtml\"></div>' ? '1' : '0:' + S(div),
               S(root) === '<root><another xmlns=\"urn:foo\"><child1 xmlns=\"\">value1</child1></another></root>' ? '1' : '0:' + S(root),
               S(xr) === '<root><xml:foo><xml:bar/></xml:foo></root>' ? '1' : '0:' + S(xr),
               S(x2) === '<x/>' ? '1' : '0:' + S(x2),
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r116e").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "void 元素带子全尾标签（img+style×2）: {}", parts[0]);
    assert_eq!(parts[1], "1", "HTML ns void 空 → ' />'（br）: {}", parts[1]);
    assert_eq!(parts[2], "1", "HTML ns 空 → 全尾标签（div）: {}", parts[2]);
    assert_eq!(parts[3], "1", "default-reset（another xmlns=urn:foo／child1 xmlns=\"\"）: {}", parts[3]);
    assert_eq!(parts[4], "1", "xml: 前缀元素复用 XML ns 候选（零声明发射）: {}", parts[4]);
    assert_eq!(parts[5], "1", "非 HTML ns 空 → '/>'（x）: {}", parts[5]);
}

/// ⑥Document 全子遍历（head 空自闭合/body 链）＋text/attr XML 转义回归守卫
///（&lt; &amp; &quot; ＋ \\t\\n 数值实体）＋基础 root 恒等。
#[test]
fn xmlserial_document_walk_k116() {
    let mut sandbox = k116_sandbox!();
    sandbox
        .execute(
            "var P = function (s) { return new DOMParser().parseFromString(s, 'text/xml'); };
             var S = function (n) { return new XMLSerializer().serializeToString(n); };
             var doc = P('<html><head></head><body><div></div><span></span></body></html>');
             var t = P('<root><child1>value1</child1></root>').documentElement;
             var e = P('<r/>').documentElement;
             e.setAttribute('a', 'x\"&y\\nz');
             var tn = P('<w/>').documentElement;
             tn.appendChild(tn.ownerDocument.createTextNode('a < b & c'));
             globalThis.__r116f = [
               S(doc) === '<html><head/><body><div/><span/></body></html>' ? '1' : '0:' + S(doc),
               S(t) === '<root><child1>value1</child1></root>' ? '1' : '0:' + S(t),
               S(e) === '<r a=\"x&quot;&amp;y&#xA;z\"/>' ? '1' : '0:' + S(e),
               S(tn) === '<w>a &lt; b &amp; c</w>' ? '1' : '0:' + S(tn),
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r116f").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "Document 全子遍历（head 自闭合/body 链）: {}", parts[0]);
    assert_eq!(parts[1], "1", "基础 root 恒等（text 转义通路）: {}", parts[1]);
    assert_eq!(parts[2], "1", "attr 转义（&quot; &amp; &#xA; 数值实体）: {}", parts[2]);
    assert_eq!(parts[3], "1", "text 转义（&lt; &amp; 最小集）: {}", parts[3]);
}
