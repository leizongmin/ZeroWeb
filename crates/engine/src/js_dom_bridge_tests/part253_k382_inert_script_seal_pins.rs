// 刀k382（wptfyi-dom，domparsing scripting-disabled 11F）：DOMParser 产物文档
// inert script 全机常驻钉。缺陷面：HTML spec prepare-the-script-element 对
// scripting-disabled 文档产物置 already-started 后永不执行；本引擎 shim 缺
// 出生章——产物内 script 经 appendChild/importNode/adoptNode/cloneNode 转移
// 入活树即执行（WPT DOMParser-parseFromString-xml-scripting-support-disabled
// 2P/11F）。修复三面（part02）：①`_zwParseElAdoptMTree` 出生盖章——
// `_zwOwnerDoc.__zwScriptingEnabled === false` 判据下逐节点 `__zwFragNoExec`
// 章（复用既有传播链：物化墙 s120 逐节点臂＋克隆臂 15563＋插入臂章门
// part03:7234，零新增消费点）；②`_zwParsedDoc.prototype.rootElement` SVG 1.1
// 兼容访问器（rootElement===documentElement 形＋svg ns 门＋前缀
// _zwK363AttrNsOf 门）；③R186 面前缀限定根回落——querySelector 直查 miss 时
// getElementsByTagName('*') 大小写不敏感遍历定位真根。负控面：活文档动态
// createElement('script') 插入臂不受章影响仍执行（章只印 inert 产物）。
// FIXME(spec-gap): iframe contentDocument（无 __zwScriptingEnabled 旗标的可执
// 行域）查询产物不在本盖章域——spec 该域产物 script 可执行，见 part02 Edit A 注记。
// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
// https://dom.spec.whatwg.org/#dom-domparser-parsefromstring
// https://www.w3.org/TR/SVG11/struct.html#NewDocument

/// 刀k382 钉共用沙箱装配（同 part201 k114_sandbox 形制）。
macro_rules! k382_sandbox {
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
        let page_url = Arc::new(Mutex::new("https://zero.test/k382".to_string()));
        let canvas_registry = Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
        sandbox
    }};
}

/// ①inert 转移面：text/html 产物 script 经 appendChild/importNode/adoptNode/
/// cloneNode 转移入活树均不执行（mark 恒 0）；text/xml 产物同；前缀限定
/// xml 产物经 rootElement 链转移同 inert。②负控：活文档动态建 script 插入
/// 仍执行（章不过度触发）。
#[test]
fn inert_script_transfer_faces_k382() {
    let mut sandbox = k382_sandbox!();
    sandbox
        .execute(
            "globalThis.__m1 = 0; globalThis.__m2 = 0; globalThis.__m3 = 0;
             globalThis.__m4 = 0; globalThis.__m5 = 0; globalThis.__m6 = 0;
             globalThis.__mk382neg = 0;
             var P = function (s, t) { return new DOMParser().parseFromString(s, t); };
             var Sc = function (v) { return '<scr' + 'ipt>window.__m' + v + ' = 1;<\\/scr' + 'ipt>'; };
             var d1 = P('<html><body>' + Sc(1) + '</body></html>', 'text/html');
             globalThis.__dg1 = d1.body.firstChild.nodeType + '/' + d1.body.firstChild.tagName;
             document.body.appendChild(d1.body.firstChild);
             var d2 = P('<html><body>' + Sc(2) + '</body></html>', 'text/html');
             document.body.appendChild(document.importNode(d2.body.firstChild, true));
             var d3 = P('<html><body>' + Sc(3) + '</body></html>', 'text/html');
             document.body.appendChild(document.adoptNode(d3.body.firstChild));
             var d4 = P('<html><body>' + Sc(4) + '</body></html>', 'text/html');
             document.body.appendChild(d4.body.firstChild.cloneNode(true));
             var d5 = P('<svg xmlns=\"http://www.w3.org/2000/svg\">' + Sc(5) + '</svg>', 'text/xml');
             globalThis.__dg5 = d5.rootElement ? ('re/' + d5.rootElement.tagName) : 're-null';
             document.body.appendChild(d5.rootElement.firstChild);
             var d6 = P(\"<xx:svg xmlns:xx='http://www.w3.org/2000/svg'><xx:scr\" +
                        'ipt>window.__m6 = 1;<\\/xx:scr' + 'ipt></xx:svg>', 'text/xml');
             globalThis.__dg6 = d6.rootElement ? ('re/' + d6.rootElement.tagName) : 're-null';
             var x6s = null;
             var al6 = d6.rootElement.getElementsByTagName('*');
             for (var i6 = 0; i6 < al6.length; i6++) {
               if (String(al6[i6].tagName).toLowerCase().indexOf('script') >= 0) { x6s = al6[i6]; break; }
             }
             document.body.appendChild(x6s);
             var s9 = document.createElement('script');
             s9.textContent = 'window.__mk382neg = 1;';
             document.body.appendChild(s9);
             globalThis.__r382a = [__m1, __m2, __m3, __m4, __m5, __m6, __mk382neg,
               __dg1, __dg5, __dg6].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r382a").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "0", "html appendChild 转移后不执行: {}", parts[0]);
    assert_eq!(parts[1], "0", "importNode 转移后不执行: {}", parts[1]);
    assert_eq!(parts[2], "0", "adoptNode 转移后不执行: {}", parts[2]);
    assert_eq!(parts[3], "0", "cloneNode 转移后不执行: {}", parts[3]);
    assert_eq!(parts[4], "0", "text/xml rootElement 链转移后不执行: {}", parts[4]);
    assert_eq!(parts[5], "0", "前缀限定 xml rootElement 链转移后不执行: {}", parts[5]);
    assert_eq!(
        parts[6], "1",
        "负控：活文档动态 createElement('script') 插入仍执行（章不过度触发）: {}",
        parts[6]
    );
    assert_eq!(parts[7], "1/SCRIPT", "产物 body 首子＝script 元素形: {}", parts[7]);
    assert_eq!(parts[8], "re/svg", "text/xml 产物 rootElement 形: {}", parts[8]);
    // 前缀限定根 tagName 恒限定名（前缀保留）——DOM spec §dom-element-tagname：
    // 非 HTML ns 元素 tagName＝qualified name（'xx:svg' 非 'svg'）；语料前缀面
    // 只断言转移不执行（mark===0），无 tagName 断言面。旧形 're/svg' 系无前缀
    // dg5 形误拷，b9 接管席按 spec 修正。
    // https://dom.spec.whatwg.org/#dom-element-tagname
    assert_eq!(parts[9], "re/xx:svg", "前缀限定产物 rootElement 形: {}", parts[9]);
}

/// ③rootElement 访问器面：无前缀 svg 根 ===documentElement 形（svg ns 门）；
/// 非 svg 根 null；④R186 前缀回落面：前缀限定根 tagName 保源大小写＋
/// rootElement 链非空。
#[test]
fn root_element_prefixed_faces_k382() {
    let mut sandbox = k382_sandbox!();
    sandbox
        .execute(
            "var P = function (s, t) { return new DOMParser().parseFromString(s, t); };
             var x1 = P('<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>', 'text/xml');
             var x3 = P('<foo xmlns=\"urn:z\"></foo>', 'text/xml');
             var x2 = P(\"<xx:svg xmlns:xx='http://www.w3.org/2000/svg'></xx:svg>\", 'text/xml');
             var r1 = x1.rootElement;
             var r3 = x3.rootElement;
             var r2 = x2.rootElement;
             globalThis.__r382b = [
               r1 ? String(r1.namespaceURI) : 'null',
               r1 ? String(r1.tagName).toLowerCase() : 'null',
               r3 === null ? 'null-ok' : 'bad:' + String(r3 && r3.tagName),
               r2 ? String(r2.tagName).toLowerCase() : 'null',
               r2 ? String(r2.namespaceURI || 'ns-unstamped') : 'null',
               x2.documentElement ? String(x2.documentElement.tagName).toLowerCase() : 'null'
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r382b").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(
        parts[0], "http://www.w3.org/2000/svg",
        "无前缀 svg 根 rootElement 非 null 且 ns 印 svg: {}",
        parts[0]
    );
    assert_eq!(parts[1], "svg", "rootElement tagName 形: {}", parts[1]);
    assert_eq!(parts[2], "null-ok", "非 svg 根 rootElement null: {}", parts[2]);
    assert_eq!(
        parts[3], "xx:svg",
        "前缀限定根 tagName 保源大小写（R186 回落）: {}",
        parts[3]
    );
    // parts[4]（前缀根 namespaceURI）不判：R186 ns 印走默认 xmlns 域，前缀根印否是
    // 既存引擎面（语料无此判据）；rootElement getter 经 _zwK363AttrNsOf 独立解析前缀
    //（本测 parts[3] 即其证），不扩 R186 印面，留诊断不设向。
    assert_eq!(
        parts[5], "xx:svg",
        "前缀限定产物 documentElement＝源串真根（非合成 HTML 包装）: {}",
        parts[5]
    );
}
