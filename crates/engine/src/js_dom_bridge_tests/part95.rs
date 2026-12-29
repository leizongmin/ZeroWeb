// T42 P40：接口原型 Symbol.toStringTag 描述符 configurable 语义钉。sec_sdk/captcha
// 类脚本内嵌 core-js web.dom-iterables 对全局 DOM 接口原型 defineBuiltIn 重定义
// toStringTag（描述符带 configurable:true），守卫 classof(mi)!==symbol 恒真——
// own **不可配置** toStringTag 即抛 "Cannot redefine property:
// Symbol(Symbol.toStringTag)"，整个 bundle 顶层执行中止（juejin captcha 全 14 处
// 栈证）。WebIDL 接口原型对象 @@toStringTag = {writable:false, enumerable:false,
// configurable:true}（Chrome 实测对照全族 c=true；w/e 缺省 false 与 defineProperty
// 默认一致，故本组只钉 configurable 位点）。WPT 上游无单点用例（断言面拆散于
// 各接口 own-keys 测试），以等价本地沙箱钉常驻：Ke 臂 + 完整 dom-iterables 循环
// reduce + 同族描述符面。
// https://webidl.spec.whatwg.org/#interface-prototype-object

/// T42 钉共用沙箱装配（同 s37_sandbox!）。
macro_rules! t42_sandbox {
    ($html:expr) => {{
        use std::sync::{Arc, Mutex};
        use zero_script_sandbox::{Sandbox, V8Sandbox};

        let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
            persistent_context: true,
            ..Default::default()
        })
        .unwrap();
        sandbox.execute(generate_js_dom_shim()).unwrap();
        let mutations = Arc::new(Mutex::new(Vec::<DomMutation>::new()));
        let dom_html = Arc::new(Mutex::new($html.to_string()));
        let page_url = Arc::new(Mutex::new("https://zero.test/t42".to_string()));
        let canvas_registry = Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
        sandbox
    }};
}

// ①SVG 列表族：dom-iterables 循环表在册 5 接口（抛错首点 SVGLengthList）。描述符
// configurable:true + core-js Ke 臂（configurable:true 描述符重定义）零抛。
#[test]
fn svg_list_tostringtag_configurable_t42() {
    let mut sandbox = t42_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var names42 = ['SVGLengthList','SVGNumberList','SVGPointList','SVGStringList','SVGTransformList'];
             globalThis.__r_out = names42.map(function (n) {
               var C = globalThis[n];
               if (!C || !C.prototype) return n + ':absent';
               var d = Object.getOwnPropertyDescriptor(C.prototype, Symbol.toStringTag);
               if (!d) return n + ':none';
               try {
                 Object.defineProperty(C.prototype, Symbol.toStringTag, { value: n, configurable: true });
               } catch (e) { return n + ':THROW'; }
               return n + ':' + d.configurable + ':' + C.prototype[Symbol.toStringTag];
             }).join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r_out").unwrap().value;
    for name in ["SVGLengthList", "SVGNumberList", "SVGPointList", "SVGStringList", "SVGTransformList"] {
        let seg = out.split('|').find(|s| s.starts_with(name)).unwrap_or("");
        assert_eq!(
            seg,
            &format!("{name}:true:{name}"),
            "{name} 原型 toStringTag 须 configurable:true 且可被 core-js Ke 臂重定义（WebIDL 接口原型对象）"
        );
    }
}

// ②完整循环 reduce：captcha/index.js dom-iterables 逐名走表（37 名，恒真守卫同款
// ——classof(mi)!==symbol 恒真、无 own 跳过）。全部在册接口零抛即修复判据；
// 修复前此处于 SVGLengthList 止步（红钉活体 loop_done=7）。
#[test]
fn dom_iterables_full_loop_reduce_t42() {
    let mut sandbox = t42_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var table42 = {CSSRuleList:0,CSSStyleDeclaration:0,CSSValueList:0,ClientRectList:0,DOMRectList:0,DOMStringList:0,DOMTokenList:1,DataTransferItemList:0,FileList:0,HTMLAllCollection:0,HTMLCollection:0,HTMLFormElement:0,HTMLSelectElement:0,MediaList:0,MimeTypeArray:0,NamedNodeMap:0,NodeList:1,PaintRequestList:0,Plugin:0,PluginArray:0,SVGLengthList:0,SVGNumberList:0,SVGPathSegList:0,SVGPointList:0,SVGStringList:0,SVGTransformList:0,SourceBufferList:0,StyleSheetList:0,TextTrackCueList:0,TextTrackList:0,TouchList:0};
             var hit42 = 0, threw42 = '';
             for (var vi in table42) {
               var gi = globalThis[vi], mi = gi && gi.prototype;
               if (!mi) continue;
               try { Object.defineProperty(mi, Symbol.toStringTag, { value: vi, configurable: true }); hit42++; }
               catch (e) { threw42 = vi + ':' + (e && e.message ? e.message : String(e)); break; }
             }
             globalThis.__r_hit = hit42;
             globalThis.__r_threw = threw42;",
        )
        .unwrap();
    let hit: u32 = sandbox.execute("globalThis.__r_hit").unwrap().value.parse().unwrap();
    let threw = sandbox.execute("globalThis.__r_threw").unwrap().value;
    assert_eq!(
        threw, "",
        "core-js dom-iterables 循环全程零抛（Cannot redefine property 族断根）"
    );
    assert!(
        hit >= 15,
        "在册接口原型覆盖数 {hit} 过少——shim 暴露面或循环走表异常"
    );
}

// ③同族描述符面：part05 事件族（Event + 子类泛型位点 MessageEvent）+ canvas/位图族
// （ImageData/CanvasFilter/ImageBitmap/OffscreenCanvas）+ MessagePort + SVG 非列表族
// （SVGAnimatedString/SVGLength/SVGRect/SVGMatrix）——同病位点一并钉 configurable:true。
#[test]
fn sibling_families_tostringtag_configurable_t42() {
    let mut sandbox = t42_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var fam42 = ['Event','MessageEvent','ProgressEvent','ImageData','CanvasFilter','ImageBitmap','OffscreenCanvas','MessagePort','SVGAnimatedString','SVGLength','SVGRect','SVGMatrix'];
             globalThis.__r_fam = fam42.map(function (n) {
               var C = globalThis[n];
               if (!C || !C.prototype) return n + ':absent';
               var d = Object.getOwnPropertyDescriptor(C.prototype, Symbol.toStringTag);
               if (!d) return n + ':none';
               try {
                 Object.defineProperty(C.prototype, Symbol.toStringTag, { value: n, configurable: true });
               } catch (e) { return n + ':THROW'; }
               return n + ':' + d.configurable;
             }).join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r_fam").unwrap().value;
    for seg in out.split('|') {
        assert!(
            seg.ends_with(":true"),
            "{seg}——接口原型 toStringTag 须 configurable:true（core-js Ke 臂可重定义；WebIDL 接口原型对象）"
        );
    }
}
// s229（html-semantics M2，2026-11-02）：`:active` 按压态槽归属契约——thread_local。
// 根因：M2-S196 曾用进程级 static Mutex 承载 per-document 按压态，runner rayon
// 多 job（每线程独立 WebView 顺序多页）下 A 页写入串进并发 B 页查询（WPT
// active-onblur button 页 `:active` 假匹配 body 实证——本页从未标记过 body）。
// 本测试钉两点：他线程写入的按压选择器在本线程 sync 后不得出现；同线程写读
// 回路保持。归属模型判据见 DOC_ACTIVE_SELECTOR 声明处注记。
// https://html.spec.whatwg.org/multipage/interaction.html#selector-active
#[test]
fn s229_doc_active_slot_thread_local() {
    let writer = std::thread::spawn(|| {
        DOC_ACTIVE_SELECTOR.with(|slot| *slot.borrow_mut() = "#s229-bleed-probe".to_string());
    });
    writer.join().expect("写入线程须正常结束");

    let mut doc = zero_dom::parse_html(
        "<html><body><div id=\"s229-bleed-probe\">x</div></body></html>",
    );
    sync_active_state(&mut doc);
    let hit = doc.query_selector(doc.root(), ":active");
    assert!(
        hit.is_none(),
        "他线程写入的按压选择器不得串入本线程查询视图"
    );

    DOC_ACTIVE_SELECTOR.with(|slot| *slot.borrow_mut() = "#s229-bleed-probe".to_string());
    sync_active_state(&mut doc);
    let hit = doc.query_selector(doc.root(), ":active");
    assert!(hit.is_some(), "同线程按压写入须在本线程查询可见");

    // 收尾清槽（测试共用主线程，不给他测试留串态）。
    DOC_ACTIVE_SELECTOR.with(|slot| *slot.borrow_mut() = String::new());
}

// T43 B6（site-optimizer perf-mem T43）：XMLHttpRequest 接口方法原型形状钉。站点包装
// 库（juejin sdk-glue 类 XHR 代理）按 `XMLHttpRequest.prototype.open` 习惯取方法——
// 修复前实例 own + 原型缺席 → undefined.apply 断链（glue 栈证 `at r.open … .apply`）。
// xhr.spec interface members 挂 interface prototype object；WebIDL §operations 原型层
// 描述符 {writable, enumerable, configurable}=true、arity=必选参数个数、name=操作名
//（WebIDL §create-an-operation-function；Chrome 对照 open=2/send=0（send body 为
// optional）—abort=0/setRequestHeader=2/getResponseHeader=1/getAllResponseHeaders=0/
// overrideMimeType=1，name 一一对应操作名）。https://xhr.spec.whatwg.org/#interface-xmlhttprequest
// https://webidl.spec.whatwg.org/#interface-prototype-object
#[test]
fn xhr_iface_methods_prototype_shape_t43() {
    let mut sandbox = t42_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var X = globalThis.XMLHttpRequest;
             var names = ['open','overrideMimeType','send','abort','setRequestHeader','getResponseHeader','getAllResponseHeaders'];
             var out = [];
             for (var i = 0; i < names.length; i++) {
               var n = names[i];
               var d = Object.getOwnPropertyDescriptor(X.prototype, n);
               if (!d || typeof d.value !== 'function') { out.push(n + ':absent'); continue; }
               out.push(n + ':' + d.writable + ':' + d.enumerable + ':' + d.configurable + ':' + d.value.length + ':' + d.value.name);
             }
             globalThis.__r = out.join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r").unwrap().value;
    // 期望段：op:w:e:c:arity:fname（WebIDL operations 全 true；arity=必选参数数——
    // send body optional → 0；fname=操作名——匿名委派器须显式补挂，否则 name 为 ''）。
    let expect = [
        "open:true:true:true:2:open",
        "overrideMimeType:true:true:true:1:overrideMimeType",
        "send:true:true:true:0:send",
        "abort:true:true:true:0:abort",
        "setRequestHeader:true:true:true:2:setRequestHeader",
        "getResponseHeader:true:true:true:1:getResponseHeader",
        "getAllResponseHeaders:true:true:true:0:getAllResponseHeaders",
    ];
    let segs: Vec<&str> = out.split('|').collect();
    assert_eq!(segs.len(), expect.len(), "七接口方法逐一在案：{out}");
    for (seg, want) in segs.iter().zip(expect.iter()) {
        assert_eq!(seg, want, "XHR 原型方法描述符/arity 须为 WebIDL operations 形：{seg}");
    }
}

// T43 B6 邻近变体：实例无 own 接口方法（Chrome parity）+ 双实例独立实现槽 +
// open→setRequestHeader 功能回路走原型委派。隔离性以实现槽闭包逐实例不同证明；
// 请求头入实例请求头槽（xhr.spec setRequestHeader 仅入 request headers——未发送时
// getAllResponseHeaders() 恒 ''，响应头契约）。
#[test]
fn xhr_instance_no_own_iface_methods_t43() {
    let mut sandbox = t42_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var X = globalThis.XMLHttpRequest;
             var a = new X(), b = new X();
             var names = ['open','overrideMimeType','send','abort','setRequestHeader','getResponseHeader','getAllResponseHeaders'];
             var ownBad = [];
             for (var i = 0; i < names.length; i++) {
               if (Object.prototype.hasOwnProperty.call(a, names[i])) ownBad.push(names[i]);
             }
             a.open('GET', 'https://zero.test/t43-a', true);
             a.setRequestHeader('X-T43', 'alpha');
             b.open('POST', 'https://zero.test/t43-b', true);
             b.setRequestHeader('X-T43', 'beta');
             globalThis.__r = [
               ownBad.join(','),
               String(a.readyState), String(b.readyState),
               String(a._zwXhrHeaders['x-t43'] === 'alpha'),
               String(b._zwXhrHeaders['x-t43'] === 'beta'),
               String(a._zwImpl_open !== b._zwImpl_open),
               String(a._zwXhrUrl !== b._zwXhrUrl),
               String(a.getAllResponseHeaders() === ''),
               String(Object.prototype.hasOwnProperty.call(a, '_zwImpl_send')),
               typeof X.prototype.open,
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "", "实例不得有 own 接口方法：{}", parts[0]);
    assert_eq!(parts[1], "1", "open 后 readyState=1（OPENED，功能面经原型委派生效）");
    assert_eq!(parts[2], "1");
    assert_eq!(parts[3], "true", "实例 A 请求头入槽（委派生效）");
    assert_eq!(parts[4], "true", "实例 B 请求头入槽（委派生效）");
    assert_eq!(parts[5], "true", "实现槽闭包逐实例独立（互不共享）");
    assert_eq!(parts[6], "true", "请求状态逐实例独立");
    assert_eq!(parts[7], "true", "未发送时 getAllResponseHeaders() 恒 ''（响应头契约）");
    assert_eq!(parts[8], "true", "实现槽为实例 own（非枚举内部槽）");
    assert_eq!(parts[9], "function");
}

// T43 B6 邻近变体：外来 this（分离调用/伪造宿主对象）→ TypeError（Illegal invocation
// 同型）；跨实例 .call 正确委派。
#[test]
fn xhr_prototype_method_detached_this_t43() {
    let mut sandbox = t42_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var X = globalThis.XMLHttpRequest;
             var detachedErr = '';
             try { X.prototype.open('GET', 'https://zero.test/x', true); }
             catch (e) { detachedErr = e.constructor.name + ':' + e.message; }
             var xhr = new X();
             var callOk = '';
             try { X.prototype.open.call(xhr, 'GET', 'https://zero.test/call', true); callOk = String(xhr.readyState); }
             catch (e) { callOk = 'THROW'; }
             globalThis.__r = detachedErr + '|' + callOk;",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    // 仅断言构造器名不足以区分 guard 语义（修复前实例 own+原型缺席时分离调用抛
    // '… is not a function' 型 TypeError）——message 须为 Illegal invocation（同 Chrome
    // 拒绝外来 this 的文本），防委派器丢失 guard。
    assert_eq!(
        parts[0], "TypeError:Illegal invocation",
        "分离调用（this 无实现槽）须 TypeError('Illegal invocation')"
    );
    assert_eq!(parts[1], "1", "prototype.open.call(xhr,…) 委派生效");
}

// T44（site-optimizer perf-mem T44）：PluginArray/MimeTypeArray/Plugin 接口对象形状钉①。
// 掘金 cdn-retry bundle（bundle-dcf007.js headless 检测器，五检测器之一）以标识符直引
// `PluginArray.prototype`——接口全局缺失即 ReferenceError 顶层断链；修复前 shim 无此三
// 构造器、navigator.plugins 为 plain 空对象（part02 字面量 _emptyCollection()）。
// spec：HTML §system-state #navigatorplugins（接口对象暴露，WebIDL §interface-objects）；
// 形状对照 Chrome 活体实测（run 目录 evidence/t44-chrome-iface.json，2026-11-06）：
// 构造器 name=<接口名>、length=0；原型 @@toStringTag 同名 {w:false,e:false,c:true}
//（T42 core-js Ke 臂可重定义同款）；原型 gOPN 键序 PluginArray
// [length,item,namedItem,refresh,constructor]、MimeTypeArray [length,item,namedItem,
// constructor]、Plugin [name,filename,description,length,item,namedItem,constructor]
//（constructor 为 own——WebIDL 接口原型对象 {w:true,e:false,c:true}，赋值新建 own
// 默认 enumerable:false 恰合）；原型直链 Object.prototype（三接口均无父接口）。
// https://html.spec.whatwg.org/multipage/system-state.html#navigatorplugins
// https://webidl.spec.whatwg.org/#interface-objects
#[test]
fn plugin_iface_objects_shape_t44() {
    let mut sandbox = t42_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var P44 = ['PluginArray','MimeTypeArray','Plugin'];
             var wantKeys44 = {PluginArray:'length,item,namedItem,refresh,constructor',
                               MimeTypeArray:'length,item,namedItem,constructor',
                               Plugin:'name,filename,description,length,item,namedItem,constructor'};
             globalThis.__r44 = P44.map(function (n) {
               var C = globalThis[n];
               if (typeof C !== 'function') return n + ':absent';
               if (C.name !== n || C.length !== 0) return n + ':ctor';
               var d = Object.getOwnPropertyDescriptor(C.prototype, Symbol.toStringTag);
               if (!d || d.value !== n || d.writable !== false || d.enumerable !== false
                   || d.configurable !== true) return n + ':tag';
               try {
                 Object.defineProperty(C.prototype, Symbol.toStringTag, { value: n, configurable: true });
               } catch (e) { return n + ':THROW'; }
               var keys = Object.getOwnPropertyNames(C.prototype).join(',');
               if (keys !== wantKeys44[n]) return n + ':keys=' + keys;
               if (Object.getPrototypeOf(C.prototype) !== Object.prototype) return n + ':chain';
               return n + ':ok';
             }).join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r44").unwrap().value;
    for name in ["PluginArray", "MimeTypeArray", "Plugin"] {
        // 须按段名精确取（starts_with 会把 "PluginArray:ok" 误配给 "Plugin"）。
        let seg = out.split('|').find(|s| s.split(':').next() == Some(name)).unwrap_or("");
        assert_eq!(
            seg,
            &format!("{name}:ok"),
            "{name} 接口对象须按 WebIDL interface object 形状在案（name/length/toStringTag c:true/原型键序/原型链）"
        );
    }
}

// T44 钉②：原型成员描述符面——PluginArray/MimeTypeArray 的 length 为只读访问器
//（WebIDL readonly attribute：gOPD 有 get 无 set；e/c=true，Chrome gOPD 活体实测），
// 操作成员 item/namedItem/refresh 为数据属性 {w,e,c}=true（WebIDL §operations，T43
// XHR 同款）；Plugin 的 name/filename/description/length 只读访问器（无 set——实例
// 字段只读的机制面；空插件集下无自然实例，钉描述符形态即钉只读语义）。
#[test]
fn plugin_proto_member_descriptors_t44() {
    let mut sandbox = t42_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var PA44 = globalThis.PluginArray, MA44 = globalThis.MimeTypeArray, PL44 = globalThis.Plugin;
             if (typeof PA44 !== 'function' || typeof MA44 !== 'function' || typeof PL44 !== 'function') {
               globalThis.__r44 = 'absent';
             } else {
               var seg44 = function (o, k) {
                 var d = Object.getOwnPropertyDescriptor(o, k);
                 if (!d) return k + ':none';
                 if (typeof d.get === 'function') {
                   return k + ':acc:' + (d.set === undefined ? 'noset' : 'set') + ':' + d.enumerable + ':' + d.configurable;
                 }
                 return k + ':' + d.writable + ':' + d.enumerable + ':' + d.configurable + ':' + typeof d.value;
               };
               globalThis.__r44 = [
                 seg44(PA44.prototype,'length'), seg44(PA44.prototype,'item'), seg44(PA44.prototype,'namedItem'), seg44(PA44.prototype,'refresh'),
                 seg44(MA44.prototype,'length'), seg44(MA44.prototype,'item'), seg44(MA44.prototype,'namedItem'),
                 seg44(PL44.prototype,'name'), seg44(PL44.prototype,'filename'), seg44(PL44.prototype,'description'), seg44(PL44.prototype,'length'),
                 seg44(PL44.prototype,'item'), seg44(PL44.prototype,'namedItem')
               ].join('|');
             }",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r44").unwrap().value;
    let expect = [
        "length:acc:noset:true:true",
        "item:true:true:true:function",
        "namedItem:true:true:true:function",
        "refresh:true:true:true:function",
        "length:acc:noset:true:true",
        "item:true:true:true:function",
        "namedItem:true:true:true:function",
        "name:acc:noset:true:true",
        "filename:acc:noset:true:true",
        "description:acc:noset:true:true",
        "length:acc:noset:true:true",
        "item:true:true:true:function",
        "namedItem:true:true:true:function",
    ];
    let segs: Vec<&str> = out.split('|').collect();
    assert_eq!(segs.len(), expect.len(), "十三成员逐一在案：{out}");
    for (seg, want) in segs.iter().zip(expect.iter()) {
        assert_eq!(seg, want, "Plugin 族原型成员描述符须为 WebIDL 形：{seg}");
    }
}

// T44 钉③：navigator.plugins/mimeTypes 重铸实例面——instanceof、原型链同一性、
// toString 标签、空插件集语义（length 0 / item / namedItem 恒 null / refresh no-op）、
// [SameObject] 身份稳定、无 own 键（Chrome parity：length 上移原型访问器，own 面
// 为空——JSON.stringify 形态同 Chrome）。修复前 plain 空对象（无接口原型）全臂红。
#[test]
fn navigator_plugins_instance_shapes_t44() {
    let mut sandbox = t42_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var np44 = navigator.plugins, nm44 = navigator.mimeTypes;
             var PA44 = globalThis.PluginArray, MA44 = globalThis.MimeTypeArray;
             if (typeof PA44 !== 'function' || typeof MA44 !== 'function') {
               globalThis.__r44 = 'absent';
             } else {
               globalThis.__r44 = [
                 String(np44 instanceof PA44),
                 String(Object.getPrototypeOf(np44) === PA44.prototype),
                 String(Object.prototype.toString.call(np44)),
                 String(nm44 instanceof MA44),
                 String(Object.prototype.toString.call(nm44)),
                 String(np44.length), String(np44.item(0)), String(np44.namedItem('PDF Viewer')),
                 String(nm44.length), String(nm44.item(0)), String(nm44.namedItem('application/pdf')),
                 typeof np44.refresh, String(np44.refresh()),
                 String(np44 === navigator.plugins), String(nm44 === navigator.mimeTypes),
                 String(Object.getOwnPropertyNames(np44).join(',')),
                 String('length' in np44),
                 String(JSON.stringify(np44)),
               ].join('|');
             }",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r44").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "true", "navigator.plugins instanceof PluginArray");
    assert_eq!(parts[1], "true", "原型链同一性（getPrototypeOf === PluginArray.prototype）");
    assert_eq!(parts[2], "[object PluginArray]", "toString 标签（原型 @@toStringTag）");
    assert_eq!(parts[3], "true", "navigator.mimeTypes instanceof MimeTypeArray");
    assert_eq!(parts[4], "[object MimeTypeArray]");
    assert_eq!(parts[5], "0", "空插件集 length（诚实空集，不做条目内容模仿）");
    assert_eq!(parts[6], "null", "item(0) 越界 null");
    assert_eq!(parts[7], "null", "namedItem 无命中 null");
    assert_eq!(parts[8], "0", "mimeTypes 空集 length");
    assert_eq!(parts[9], "null");
    assert_eq!(parts[10], "null");
    assert_eq!(parts[11], "function", "refresh 操作在原型");
    assert_eq!(parts[12], "undefined", "refresh() 空集 no-op 返回 undefined");
    assert_eq!(parts[13], "true", "[SameObject] plugins 身份稳定");
    assert_eq!(parts[14], "true", "[SameObject] mimeTypes 身份稳定");
    assert_eq!(parts[15], "", "实例无 own 键（length 上移原型，Chrome parity）");
    assert_eq!(parts[16], "true", "length 经原型可见");
    assert_eq!(parts[17], "{}", "JSON.stringify 空 own 面（同 Chrome）");
}

// T58（site-optimizer perf-mem T58）：navigator.pdfViewerEnabled 常驻回归钉。行为面
// 为 T44 同切片在案：part02.js navigator 字面量 `pdfViewerEnabled: false`
//（part02.js:9457-9462 T44 注记）——上游 WPT plugins-and-mimetypes.html 首测属性
// 存在 + boolean 类型，且为插件断言分支选择键（falsy → 空插件集断言臂，与 headless
// 诚实空集一致；Chrome 的 true 侧绑定其 PDF 家族插件条目，不模仿条目内容）。T44
// 三钉只盖 plugins/mimeTypes 接口与实例面，本钉补属性面（此前全测试树零
// pdfViewerEnabled 断言）。不钉 own-vs-prototype 实现位（非 T44 契约面）。
// https://html.spec.whatwg.org/multipage/system-state.html#dom-navigator-pdfviewerenabled
#[test]
fn navigator_pdf_viewer_enabled_t58() {
    let mut sandbox = t42_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "globalThis.__r58 = [
               String('pdfViewerEnabled' in navigator),
               typeof navigator.pdfViewerEnabled,
               String(navigator.pdfViewerEnabled === false),
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r58").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(
        parts[0], "true",
        "navigator 上须存在 pdfViewerEnabled 属性（上游 plugins-and-mimetypes.html 首测面）"
    );
    assert_eq!(parts[1], "boolean", "pdfViewerEnabled 须为 boolean 类型");
    assert_eq!(
        parts[2], "true",
        "pdfViewerEnabled === false（falsy 侧空插件集断言臂，与 headless 诚实空集一致）"
    );
}

// T66（site-optimizer perf-mem T66）：Navigator 平台对象语义常驻钉。T65 判据③定谳
// （运行目录 evidence/t65-diagnosis.md）：navigator 此前为平面对象（无接口原型），
// 站点风控 SDK「从根沿原型走 s 步再存储」的反篡改 canary 写落 Object.prototype 变
// 可枚举属性，页面 for-in 写循环枚举到继承键后 TypeError 被静默吞→cookie 链断。
// 修复面：window.Navigator 接口对象 + 原型链 navigator → Navigator.prototype →
// Object.prototype + toString 品牌。钉四断言面（判据④）：构造器类型、原型恒等、
// 品牌、Object.prototype 落点吸收（for-in 平面对象零继承键）。WPT 上游无单点用例
// （原型/品牌面拆散于各接口 own-keys 测试），以等价本地沙箱钉常驻（T42 同款形制）。
// https://html.spec.whatwg.org/multipage/system-state.html#the-navigator-object
// https://webidl.spec.whatwg.org/#interface-object
#[test]
fn navigator_platform_object_t66() {
    let mut sandbox = t42_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "globalThis.__r66 = [
               typeof globalThis.Navigator,
               typeof globalThis.Navigator.prototype,
               String(Object.getPrototypeOf(navigator) === globalThis.Navigator.prototype),
               Object.prototype.toString.call(navigator),
               String(Object.getPrototypeOf(globalThis.Navigator.prototype) === Object.prototype),
               String(navigator instanceof globalThis.Navigator),
               (function () {
                 var required = [
                   'registerProtocolHandler', 'unregisterProtocolHandler', 'appCodeName',
                   'appName', 'appVersion', 'platform', 'product', 'productSub', 'userAgent',
                   'vendor', 'vendorSub', 'taintEnabled', 'oscpu', 'language', 'languages',
                   'onLine', 'cookieEnabled', 'plugins', 'mimeTypes', 'javaEnabled',
                   'pdfViewerEnabled', 'hardwareConcurrency', 'maxTouchPoints'
                 ];
                 var proto = globalThis.Navigator.prototype;
                 return required.filter(function(key) {
                   return !Object.prototype.propertyIsEnumerable.call(proto, key);
                 }).join(',');
               })(),
               (function () { var ex = ''; try { new globalThis.Navigator(); } catch (e) { ex = e.constructor.name + ':' + e.message; } return ex; })(),
               (function () { var ks = []; for (var k in {}) ks.push(k); return ks.join(','); })(),
               Object.getOwnPropertyNames(navigator).slice(0, 3).join(','),
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r66").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(
        parts[0], "function",
        "window.Navigator 构造器暴露（HTML §the-navigator-object）"
    );
    assert_eq!(parts[1], "object", "Navigator.prototype 接口原型对象在位");
    assert_eq!(
        parts[2], "true",
        "getPrototypeOf(navigator) === Navigator.prototype（平台对象原型恒等）"
    );
    assert_eq!(parts[3], "[object Navigator]", "toString 品牌（原型 @@toStringTag）");
    assert_eq!(
        parts[4], "true",
        "原型链 navigator → Navigator.prototype → Object.prototype"
    );
    assert_eq!(parts[5], "true", "navigator instanceof Navigator（品牌可判别）");
    assert_eq!(parts[6], "", "expected these enumerable Navigator members: {}", parts[6]);
    assert_eq!(
        parts[7], "TypeError:Illegal constructor",
        "接口不可 new（WebIDL 无 [Constructor]，Chrome 同语义）"
    );
    assert_eq!(
        parts[8], "",
        "for-in 平面对象零继承键（T65 Object.prototype 污染形态不复发——canary 落点吸收面）"
    );
    assert_eq!(
        parts[9], "doNotTrack,deviceMemory,connection",
        "navigator own 键面＝k127 单例供体 own-影蔽转换后余面（表内 IDL 成员 \
         userAgent 等 own 槽删位露原型 accessor——assert_inherits 禁 own 断言面； \
         T66 原型链换位与品牌面不变）"
    );
}

// T43 B6 邻近变体（TV-F3）：iframe 包装路。part05.js IframeXMLHttpRequest 构造真实
// XMLHttpRequest 实例（stamp _zwXhrBaseUrl/_zwXhrFetch own 属性）并共享主 realm 原型——
// 原型委派不受实例自有附加属性遮蔽（委派器只查 this 的 _zwImpl_<name> 槽），wrapper
// 侧 open/setRequestHeader 与主 realm 同链同形状（无 own 接口方法）。
#[test]
fn xhr_iframe_wrapper_shared_prototype_t43() {
    let mut sandbox = t42_sandbox!("<html><body><iframe name='cw43'></iframe></body></html>");
    sandbox
        .execute(
            "var cw = document.getElementsByTagName('iframe')[0].contentWindow;
             var IX = cw.XMLHttpRequest;
             var ix = new IX();
             var names = ['open','overrideMimeType','send','abort','setRequestHeader','getResponseHeader','getAllResponseHeaders'];
             var ownBad = [];
             for (var i = 0; i < names.length; i++) {
               if (Object.prototype.hasOwnProperty.call(ix, names[i])) ownBad.push(names[i]);
             }
             ix.open('GET', 'sub/page.html', true);
             ix.setRequestHeader('X-T43', 'gamma');
             globalThis.__r = [
               String(Object.getPrototypeOf(ix) === globalThis.XMLHttpRequest.prototype),
               ownBad.join(','),
               String(ix.readyState),
               String(ix._zwXhrHeaders['x-t43'] === 'gamma'),
               typeof ix._zwXhrBaseUrl,
               typeof IX.prototype.open,
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "true", "wrapper 实例共享主 realm XHR 原型");
    assert_eq!(parts[1], "", "wrapper 实例无 own 接口方法（同主 realm 形状）");
    assert_eq!(parts[2], "1", "wrapper 侧 open 经共享原型委派生效");
    assert_eq!(parts[3], "true", "wrapper 侧 setRequestHeader 入本实例槽");
    assert_eq!(parts[4], "string", "wrapper stamp 属性在位（baseUrl）");
    assert_eq!(parts[5], "function", "共享原型委派器在案");
}
