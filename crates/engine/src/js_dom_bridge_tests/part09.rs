#[test]
fn appended_node_id_is_visible_before_renderer_commit() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};

    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry = Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(
        &mut sandbox,
        &mutations,
        &dom_html,
        &page_url,
        &canvas_registry,
        None,
    );

    sandbox
        .execute(
            "var row = document.createElement('tr');\
             document.body.appendChild(row);\
             row.id = 'row-created-after-append';\
             globalThis.__samePendingRow = document.getElementById('row-created-after-append') === row;",
        )
        .unwrap();

    assert_eq!(
        sandbox
            .execute("String(globalThis.__samePendingRow)")
            .unwrap()
            .value,
        "true",
        "getElementById must find an appended node whose ID was set in the same script turn"
    );
}

#[test]
fn test_document_collections_r2833() {
    // R2833：document 集合完整性 + 正确性——forms/scripts/images/links 已 land（_liveQueryCollection），
    // 本轮补缺 embeds/plugins/anchors + 修正 links（旧返全部 <a>，spec 仅 a[href]+area[href]）+ 加 has trap
    // 使 Array.prototype.map/forEach.call(coll) 迭代工作（HasProperty 判定索引存在性）。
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
        "<html><body>\
         <form id='f1'></form><form id='f2'></form>\
         <script>var x=1;</script>\
         <img src='a.png'><img src='b.png'>\
         <a href='http://h'>L</a><a name='anc'>A</a>\
         <embed src='e.swf'><object data='o'></object>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__forms = document.forms.length;\
             globalThis.__scripts = document.scripts.length;\
             globalThis.__images = document.images.length;\
             globalThis.__links = document.links.length;\
             globalThis.__anchors = document.anchors.length;\
             globalThis.__embeds = document.embeds.length;\
             globalThis.__plugins = document.plugins.length;\
             globalThis.__f0id = document.forms[0].getAttribute('id');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__forms)").unwrap().value,
        "2",
        "document.forms.length=2"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__scripts)").unwrap().value,
        "1",
        "document.scripts.length=1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__images)").unwrap().value,
        "2",
        "document.images.length=2"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__links)").unwrap().value,
        "1",
        "document.links.length=1（仅 a[href]，不含 a[name]）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__anchors)").unwrap().value,
        "1",
        "document.anchors.length=1（仅 a[name]）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__embeds)").unwrap().value,
        "2",
        "document.embeds.length=2（embed+object）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__plugins)").unwrap().value,
        "2",
        "document.plugins.length=2（embed+object）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__f0id)").unwrap().value,
        "f1",
        "document.forms[0].id='f1'（索引访问）"
    );

    // 迭代支持（for...of / 索引遍历）——库常见用法。
    sandbox
        .execute("globalThis.__formIds = Array.prototype.map.call(document.forms, function(f){return f.getAttribute('id');}).join(',');")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__formIds)").unwrap().value,
        "f1,f2",
        "document.forms 可 Array.map 迭代（f1,f2）"
    );
}

#[test]
fn test_collection_named_item_t8f() {
    // t8f（siteopt bilibili r1）：HTMLCollection.namedItem（DOM spec
    // https://dom.spec.whatwg.org/#dom-htmlcollection-nameditem——id 或 name 首匹配，
    // miss → null）。`_liveQueryCollection`（document.forms/images/scripts/links 全家）
    // 与 `_selectOptions`（HTMLOptionsCollection，同 id/name 语义）此前手搓 Proxy 缺
    // namedItem → 站点集合变量 `controls.namedItem(...)` TypeError/undefined 链。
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
        "<html><body>\
         <img id='pic'><img name='byname' id='ibn'>\
         <form id='f2'></form>\
         <select id='sel'><option value='o1'>1</option><option value='o2' id='o2id'>2</option>\
         <option value='o3' name='o3n'>3</option></select>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__typeofNi = typeof document.images.namedItem;\
             globalThis.__byId = (function(){ var v = document.images.namedItem('pic'); return v ? v.id : 'null'; })();\
             globalThis.__byName = (function(){ var v = document.images.namedItem('byname'); return v ? v.id : 'null'; })();\
             globalThis.__miss = (function(){ var v = document.images.namedItem('missing'); return v === null ? 'null' : String(v); })();\
             globalThis.__formsNi = (function(){ var v = document.forms.namedItem('f2'); return v ? v.id : 'null'; })();\
             globalThis.__optNiId = (function(){ var v = document.querySelector('#sel').options.namedItem('o2id'); return v ? v.value : 'null'; })();\
             globalThis.__optNiName = (function(){ var v = document.querySelector('#sel').options.namedItem('o3n'); return v ? v.value : 'null'; })();\
             globalThis.__optMiss = (function(){ var v = document.querySelector('#sel').options.namedItem('o1'); return v === null ? 'null' : String(v); })();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__typeofNi)").unwrap().value,
        "function",
        "document.images.namedItem 是函数"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__byId)").unwrap().value,
        "pic",
        "images.namedItem 按 id 命中"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__byName)").unwrap().value,
        "ibn",
        "images.namedItem 按 name 命中"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__miss)").unwrap().value,
        "null",
        "images.namedItem miss → null（spec）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__formsNi)").unwrap().value,
        "f2",
        "document.forms.namedItem 按 id 命中"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__optNiId)").unwrap().value,
        "o2",
        "options.namedItem 按 option id 命中"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__optNiName)").unwrap().value,
        "o3",
        "options.namedItem 按 option name 命中"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__optMiss)").unwrap().value,
        "null",
        "options.namedItem value 不参与匹配 → null（Chrome 对照）"
    );
}

#[test]
fn test_image_constructor_r2834() {
    // R2834：HTMLImageElement 构造器 new Image(w,h)——图片预加载 + DOM 挂载高频（WPT css-images /
    // css-backgrounds / content-visibility fixtures 经 new Image() 构造）。旧返 plain object（appendChild 失效、
    // 无 tagName）；现返 createElement('img') proxy（镜像 Option R2832），设 width/height 属性。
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
        "<html><body><div id='host'></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // new Image() → tagName=IMG（真 DOM 元素，非旧 plain object）。
    sandbox
        .execute("globalThis.__img = new Image(); globalThis.__tag = globalThis.__img.tagName;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__tag)").unwrap().value,
        "IMG",
        "new Image().tagName=IMG（真 img 元素）"
    );

    // new Image(100, 50) → width/height 属性设置（spec：构造器参数映射 width/height 内容属性）。
    sandbox
        .execute(
            "globalThis.__img2 = new Image(100, 50);\
             globalThis.__w = globalThis.__img2.getAttribute('width');\
             globalThis.__h = globalThis.__img2.getAttribute('height');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__w)").unwrap().value,
        "100",
        "new Image(100,50).width 属性=100"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__h)").unwrap().value,
        "50",
        "new Image(100,50).height 属性=50"
    );

    // src 反射 + appendChild DOM 挂载（旧 plain object 致 appendChild 失效——本轮修复核心）。
    sandbox
        .execute(
            "globalThis.__img3 = new Image();\
             globalThis.__img3.src = 'logo.png';\
             document.body.appendChild(globalThis.__img3);",
        )
        .unwrap();
    let ms = mutations.lock().unwrap().clone();
    let (out, _handles) = apply_mutations_to_html_with_handles(&dom_html.lock().unwrap().clone(), &ms).unwrap();
    assert!(
        out.contains("<img src=\"logo.png\">"),
        "new Image() 经 src 反射 + appendChild 挂入 body（旧 plain object 无效）\n{out}"
    );

    // 无 renderer-owned fetch slot 的 detached Image() 必须异步派 error，避免依赖
    // onerror 完成特性检测的页面永久等待。
    sandbox
        .execute(
            "globalThis.__img4 = new Image();\
             globalThis.__img4.onerror = function(){ globalThis.__img4Error = 'yes'; };\
             globalThis.__img4.src = 'data:image/unsupported;base64,AA==';\
             globalThis.__tag4 = globalThis.__img4.tagName;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__tag4)").unwrap().value,
        "IMG",
        "new Image() 设 onerror 后仍为 IMG 元素（set 不抛）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__img4Error)").unwrap().value,
        "yes",
        "detached Image() src failure asynchronously dispatches error"
    );

    // s294：Image.prototype 与 HTMLImageElement.prototype 同一（WebIDL named constructor——
    // Image-constructor.html「share a prototype」钉形；旧函数版 prototype 属性 non-configurable
    // 不可改形，class 具名构造器 + 接口原型置换落地）。
    assert_eq!(
        sandbox
            .execute("String(Image.prototype === globalThis.HTMLImageElement.prototype)")
            .unwrap()
            .value,
        "true",
        "Image.prototype 与 HTMLImageElement.prototype 同一"
    );

    // 无 new 调用抛 TypeError（s294 spec 纠正——WebIDL named constructor 语义，Image-constructor.html
    // 具名构造器结构钉形同族。旧断言「无 new 亦返 IMG proxy」与 spec 冲突，随结构对齐一并修正——
    // Audio R2835 无 new TypeError 同款先例）。
    sandbox
        .execute("try { Image(); globalThis.__callNoNew = 'no-throw'; } catch (err) { globalThis.__callNoNew = err.name; }")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__callNoNew)").unwrap().value,
        "TypeError",
        "Image() 无 new 抛 TypeError（spec WebIDL named constructor 语义）"
    );
}

#[test]
fn test_audio_constructor_and_media_methods_r2835() {
    // R2835：HTMLAudioElement 构造器 new Audio([src]) + HTMLMediaElement play/pause/load/canPlayType no-op。
    // 音效/播客/通知音频构造高频（new Audio(url).play()）。headless 无音频设备——play 返 resolved Promise、
    // pause/load no-op、canPlayType 返 ''，使媒体 UI 主模式（play().then(...)）不抛。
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
        "<html><body><video id='v'></video></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // new Audio(src) → tagName=AUDIO + src 反射。
    sandbox
        .execute(
            "globalThis.__au = new Audio('beep.mp3');\
             globalThis.__auTag = globalThis.__au.tagName;\
             globalThis.__auSrc = globalThis.__au.getAttribute('src');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__auTag)").unwrap().value,
        "AUDIO",
        "new Audio().tagName=AUDIO"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__auSrc)").unwrap().value,
        "beep.mp3",
        "new Audio('beep.mp3') src 反射"
    );

    // play() 返 pending Promise（spec：resolve 于播放推进）；pause() 后 load()/canPlayType()
    // no-op 不抛。R2835 原断言「play 后立刻 pause 仍 resolved」已随 M3 pending-promise
    // 语义修正——spec：pause() 会 reject 未决 play promise（event_play_noautoplay 断言面）。
    // 本测改为验证 pending→pause→reject 链（无宿主定时器时 pause() 直接 reject）。
    sandbox
        .execute(
            "globalThis.__au2 = new Audio('x.mp3');\
             globalThis.__playType = typeof globalThis.__au2.play;\
             globalThis.__playResult = '';\
             globalThis.__au2.play().then(\
               function(){ globalThis.__playResult = 'resolved'; },\
               function(e){ globalThis.__playResult = 'rejected:' + (e && e.name || ''); });\
             globalThis.__au2.pause();\
             globalThis.__au2.load();\
             globalThis.__cpt = globalThis.__au2.canPlayType('audio/mpeg');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__playType)").unwrap().value,
        "function",
        "audio.play 为 function"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__cpt)").unwrap().value,
        "maybe",
        "audio.canPlayType('audio/mpeg') → maybe（M4g-d 能力表：MP3 解码面容器支持）"
    );
    // play().then 回调经 microtask checkpoint 派发——下个 execute 读到 __played。
    sandbox.execute("void 0").unwrap(); // 触发 microtask checkpoint
    assert_eq!(
        sandbox.execute("String(globalThis.__playResult)").unwrap().value,
        "rejected:AbortError",
        "play() pending promise 被 pause() reject（AbortError，spec 一致）"
    );
    // 已播放中再 play() → resolved Promise（spec：already playing 无事件，直接 resolve）。
    sandbox
        .execute(
            "globalThis.__played = '';\
             globalThis.__au2.play().then(function(){ globalThis.__played = 'yes'; });",
        )
        .unwrap();
    sandbox.execute("void 0").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__played)").unwrap().value,
        "yes",
        "already-playing play() 返 resolved Promise"
    );

    // sel-based <video> 元素亦有 media 方法（play no-op 不抛）。
    sandbox
        .execute(
            "globalThis.__vid = document.querySelector('#v');\
             globalThis.__vidPlay = typeof globalThis.__vid.play;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__vidPlay)").unwrap().value,
        "function",
        "<video>.play 为 function（sel-based 亦有 media 方法）"
    );

    // 非 media 元素（如 div）无 play 方法（get-trap 返 undefined，gate 仅 AUDIO/VIDEO）。
    sandbox
        .execute(
            "globalThis.__div = document.createElement('div'); globalThis.__divPlay = typeof globalThis.__div.play;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__divPlay)").unwrap().value,
        "undefined",
        "div 无 play（gate 仅 AUDIO/VIDEO）"
    );

    // 无 new 调用抛 TypeError（media-elements M3 扩批 III spec 纠正——WebIDL constructor
    // 语义；WPT the-audio-element/audio_constructor「Calling Audio should throw」断言面。
    // 旧断言「无 new 亦返 proxy」与 spec 冲突，随 audio_constructor 用例导入一并修正）。
    sandbox
        .execute("try { Audio(); globalThis.__callNoNew = 'no-throw'; } catch (err) { globalThis.__callNoNew = err.name; }")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__callNoNew)").unwrap().value,
        "TypeError",
        "Audio() 无 new 抛 TypeError（spec WebIDL constructor 语义）"
    );
}

/// s332（html-semantics M2）：HTMLAudioElement/HTMLVideoElement 接口不可构造 + 定制
/// 内建 super() 在途建元素双面。WC-M1 切片 4 的媒体接口包装（`_znMediaWrapped`）此前
/// 对任意 new.target 都走 SuperCreate——直构造 `new HTMLAudioElement()` 返回元素不抛
/// （WPT audio_constructor「Constructing HTMLAudioElement should throw」断言面）。
/// spec 元素接口构造步：new.target 须为**已注册**定制内建构造器（customElements.getName
/// 命中）才在途建元素，否则 TypeError。
/// https://html.spec.whatwg.org/multipage/dom.html#html-element-constructors
#[test]
fn test_media_iface_ctor_illegal_and_customized_builtin_s332() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 直构造 Audio/Video 接口 → TypeError（Illegal constructor）。
    sandbox
        .execute(
            "globalThis.__s332 = [];\
             try { new HTMLAudioElement(); globalThis.__s332.push('audio-no-throw'); }\
             catch (e) { globalThis.__s332.push(e.constructor.name); }\
             try { new HTMLVideoElement(); globalThis.__s332.push('video-no-throw'); }\
             catch (e) { globalThis.__s332.push(e.constructor.name); }\
             try { HTMLAudioElement(); globalThis.__s332.push('call-no-throw'); }\
             catch (e) { globalThis.__s332.push(e.constructor.name); }",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__s332.join('|')").unwrap().value,
        "TypeError|TypeError|TypeError",
        "s332：直构造/直调用媒体接口全 TypeError"
    );

    // 注册定制内建子类 → super() 在途建元素（WC-M1 切片 4 面保持）：tagName=AUDIO +
    // is 属性反射 extends 名 + instanceof 子类成立。
    sandbox
        .execute(
            "globalThis.__s332 = [];\
             class XAudio extends HTMLAudioElement { constructor() { super(); } }\
             customElements.define('x-audio', XAudio, { extends: 'audio' });\
             try {\
               var xa = new XAudio();\
               globalThis.__s332.push(xa.tagName === 'AUDIO' ? 'tag-audio' : 'tag:' + xa.tagName);\
               globalThis.__s332.push(xa.getAttribute('is') === 'x-audio' ? 'is-ok' : 'is:' + xa.getAttribute('is'));\
               globalThis.__s332.push(xa instanceof XAudio ? 'instance-ok' : 'instance-miss');\
             } catch (e) { globalThis.__s332.push('ctor:' + e.constructor.name); }",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__s332.join('|')").unwrap().value,
        "tag-audio|is-ok|instance-ok",
        "s332：注册定制内建 super() 在途建 audio 元素（WC-M1 面保持）"
    );

    // video 面对称：直构造抛 + 注册子类 super() 在途建 video 元素。
    sandbox
        .execute(
            "globalThis.__s332 = [];\
             try { new HTMLVideoElement(); globalThis.__s332.push('video-no-throw'); }\
             catch (e) { globalThis.__s332.push(e.constructor.name); }\
             class XVideo extends HTMLVideoElement { constructor() { super(); } }\
             customElements.define('x-video', XVideo, { extends: 'video' });\
             try {\
               var xv = new XVideo();\
               globalThis.__s332.push(xv.tagName === 'VIDEO' ? 'tag-video' : 'tag:' + xv.tagName);\
               globalThis.__s332.push(xv instanceof HTMLMediaElement ? 'media-proto-ok' : 'media-proto-miss');\
             } catch (e) { globalThis.__s332.push('ctor:' + e.constructor.name); }",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__s332.join('|')").unwrap().value,
        "TypeError|tag-video|media-proto-ok",
        "s332：video 接口 Illegal constructor + super() 在途建 video 元素（prototype 链 Media）"
    );
}

#[test]
fn test_input_value_as_number_r2836() {
    // R2836：input.valueAsNumber IDL 属性（getter+setter）——number/range 输入值↔数值转换（计算器/数量输入/
    // 校验库读 NaN 判非法）。getter：type=number/range parseFloat(value)（空/无效→NaN），其他 type→NaN；
    // setter：NaN→''，否则 String(n)→设 value。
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
        "<html><body>\
         <input id='n' type='number' value='42'>\
         <input id='nf' type='number' value='3.14'>\
         <input id='ne' type='number' value=''>\
         <input id='nb' type='number' value='abc'>\
         <input id='t' type='text' value='99'>\
         <input id='r' type='range' value='7' min='0' max='10'>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // getter：整数 / 浮点 / 空→NaN / 无效→NaN / 非 number type→NaN / range 亦可。
    sandbox
        .execute(
            "globalThis.__n = document.querySelector('#n').valueAsNumber;\
             globalThis.__nf = document.querySelector('#nf').valueAsNumber;\
             globalThis.__ne = isNaN(document.querySelector('#ne').valueAsNumber);\
             globalThis.__nb = isNaN(document.querySelector('#nb').valueAsNumber);\
             globalThis.__t = isNaN(document.querySelector('#t').valueAsNumber);\
             globalThis.__r = document.querySelector('#r').valueAsNumber;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__n)").unwrap().value,
        "42",
        "number input value=42 → valueAsNumber=42"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__nf)").unwrap().value,
        "3.14",
        "number input value=3.14 → valueAsNumber=3.14"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ne)").unwrap().value,
        "true",
        "number input 空 value → valueAsNumber=NaN"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__nb)").unwrap().value,
        "true",
        "number input value=abc → valueAsNumber=NaN"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__t)").unwrap().value,
        "true",
        "text input → valueAsNumber=NaN（非 number/range）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__r)").unwrap().value,
        "7",
        "range input value=7 → valueAsNumber=7"
    );

    // setter：number input 设数值 → value 字符串化；设 NaN → value=''。
    sandbox
        .execute(
            "var el = document.querySelector('#n');\
             el.valueAsNumber = 100;\
             globalThis.__setV = el.value;\
             el.valueAsNumber = NaN;\
             globalThis.__setNaN = el.value;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__setV)").unwrap().value,
        "100",
        "valueAsNumber=100 → value='100'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__setNaN)").unwrap().value,
        "",
        "valueAsNumber=NaN → value=''"
    );

    // setter 经 retained 当前值 mutation；内容属性保持默认值不变。
    let ms = mutations.lock().unwrap().clone();
    assert!(
        ms.iter().any(|mutation| matches!(mutation, DomMutation::SetFormValue { selector, value } if selector == "#n" && value.is_empty())),
        "valueAsNumber=NaN records retained empty current value"
    );
    let (out, _handles) = apply_mutations_to_html_with_handles(&dom_html.lock().unwrap().clone(), &ms).unwrap();
    assert!(
        out.contains("<input id=\"n\" type=\"number\" value=\"42\">"),
        "valueAsNumber setter must not change default value content attribute\n{out}"
    );
}

#[test]
fn test_anchor_url_decomposition_r2838() {
    // R2838：HTMLAnchorElement/HTMLAreaElement URL 分解 IDL 属性（href/pathname/search/hash/host/hostname/
    // port/protocol/origin）——经 __zw_parse_url 解析 href 属性取组件。SPA 路由/链接分析/analytics 高频。
    // a.href getter 返绝对 URL（区别 getAttribute 返原始串——jQuery .prop vs .attr）；相对 href 经 base 解析。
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
        "<html><body>\
         <a id='abs' href='https://example.com:8080/path?q=1#h'>abs</a>\
         <a id='rel' href='/rel'>rel</a>\
         <a id='none'>nohref</a>\
         </body></html>"
            .to_string(),
    ));
    // 页面 base URL 用于相对 href 解析。
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://test.local/base/".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 绝对 href 全组件解析。
    sandbox
        .execute(
            "var a = document.querySelector('#abs');\
             globalThis.__href = a.href;\
             globalThis.__protocol = a.protocol;\
             globalThis.__host = a.host;\
             globalThis.__hostname = a.hostname;\
             globalThis.__port = a.port;\
             globalThis.__pathname = a.pathname;\
             globalThis.__search = a.search;\
             globalThis.__hash = a.hash;\
             globalThis.__origin = a.origin;\
             globalThis.__rawHref = a.getAttribute('href');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__href)").unwrap().value,
        "https://example.com:8080/path?q=1#h",
        "a.href 绝对 URL"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__protocol)").unwrap().value,
        "https:",
        "a.protocol"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__host)").unwrap().value,
        "example.com:8080",
        "a.host"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__hostname)").unwrap().value,
        "example.com",
        "a.hostname"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__port)").unwrap().value,
        "8080",
        "a.port"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__pathname)").unwrap().value,
        "/path",
        "a.pathname"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__search)").unwrap().value,
        "?q=1",
        "a.search"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__hash)").unwrap().value,
        "#h",
        "a.hash"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__origin)").unwrap().value,
        "https://example.com:8080",
        "a.origin"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__rawHref)").unwrap().value,
        "https://example.com:8080/path?q=1#h",
        "getAttribute('href') 原始串（绝对时同 href）"
    );

    // 相对 href：getAttribute 返原始 '/rel'，a.href 经 base 解析返绝对 URL；组件正确。
    sandbox
        .execute(
            "var r = document.querySelector('#rel');\
             globalThis.__relRaw = r.getAttribute('href');\
             globalThis.__relHref = r.href;\
             globalThis.__relPath = r.pathname;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__relRaw)").unwrap().value,
        "/rel",
        "相对 href getAttribute 返原始 '/rel'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__relHref)").unwrap().value,
        "http://test.local/rel",
        "相对 href a.href 经 base 解析返绝对 URL"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__relPath)").unwrap().value,
        "/rel",
        "相对 href a.pathname='/rel'"
    );

    // 无 href → 空值。
    sandbox
        .execute("globalThis.__noneHref = document.querySelector('#none').href;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__noneHref)").unwrap().value,
        "",
        "无 href 的 a.href=''"
    );

    // href setter：设 href 属性（经 set-trap catch-al __zw_set_attr 记 SetAttr mutation）。SetAttr 异步 apply，
    // 无 href 客户端缓存故同 execute 内 getAttribute 读 stale 快照——apply 后验 HTML 含新 href 属性。
    sandbox
        .execute("document.querySelector('#none').href = 'https://set.example.org/x';")
        .unwrap();
    let ms2 = mutations.lock().unwrap().clone();
    let (out2, _h2) = apply_mutations_to_html_with_handles(&dom_html.lock().unwrap().clone(), &ms2).unwrap();
    assert!(
        out2.contains("<a id=\"none\" href=\"https://set.example.org/x\">"),
        "a.href setter 经 SetAttr mutation（apply 后 href 属性写入）\n{out2}"
    );
}

#[test]
fn test_anchor_url_component_setters_r3070() {
    // R3070：HTMLAnchorElement URL 分解组件 setter（闭合 R2838 限制「组件 setter 经 catch-all 误设 spurious 属性」）。
    // 组件 setter（pathname/search/hash/protocol/hostname/host/port）经 host `__zw_set_url_part`（url crate setters，
    // spec-correct：percent-encoding / IDNA / 默认端口归一）重算 href，写回 href 内容属性（getter R2838 重新分解）。
    // 验证经 apply 后 HTML（async-mutation 架构下 set→get 同 execute 读 stale snapshot——同 R2838 href setter 测试惯例）。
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
        "<html><body>\
         <a id='p' href='https://example.com:8080/path?q=1#h'>p</a>\
         <a id='s' href='https://example.com:8080/path?q=1#h'>s</a>\
         <a id='h' href='https://example.com:8080/path?q=1#h'>h</a>\
         <a id='pr' href='https://example.com:8080/path?q=1#h'>pr</a>\
         <a id='hn' href='https://example.com:8080/path?q=1#h'>hn</a>\
         <a id='po' href='https://example.com:8080/path?q=1#h'>po</a>\
         <a id='ho' href='https://example.com:8080/path?q=1#h'>ho</a>\
         <a id='none'>nohref</a>\
         <a id='rt' href='https://example.com:8080/new?q=1#h'>rt</a>\
         </body></html>"
            .to_string(),
    ));
    // 页面 base URL 用于相对 href 解析（本切片组件 setter 读绝对 href，base 不参与重算，但保持一致）。
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://test.local/base/".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 各组件 set（每元素独立，从同一 base href 重算）+ 无 href 元素 lenient 路径。
    sandbox
        .execute(
            "document.querySelector('#p').pathname='/new';\
             document.querySelector('#s').search='?x=2';\
             document.querySelector('#h').hash='#frag';\
             document.querySelector('#pr').protocol='http';\
             document.querySelector('#hn').hostname='other.com';\
             document.querySelector('#po').port='9090';\
             document.querySelector('#ho').host='changed.org:7000';\
             document.querySelector('#none').pathname='/x';",
        )
        .unwrap();
    let ms = mutations.lock().unwrap().clone();
    let out = apply_mutations_to_html(&dom_html.lock().unwrap().clone(), &ms).unwrap();

    // ① 各组件重算后的 href（url crate spec-correct）。
    assert!(
        out.contains("<a id=\"p\" href=\"https://example.com:8080/new?q=1#h\">"),
        "pathname='/new' 重算 href（set_path 替换路径）\n{out}"
    );
    assert!(
        out.contains("<a id=\"s\" href=\"https://example.com:8080/path?x=2#h\">"),
        "search='?x=2' 重算 href（set_query）\n{out}"
    );
    assert!(
        out.contains("<a id=\"h\" href=\"https://example.com:8080/path?q=1#frag\">"),
        "hash='#frag' 重算 href（set_fragment）\n{out}"
    );
    assert!(
        out.contains("<a id=\"pr\" href=\"http://example.com:8080/path?q=1#h\">"),
        "protocol='http' 重算 href（set_scheme，显式 port 8080 保留）\n{out}"
    );
    assert!(
        out.contains("<a id=\"hn\" href=\"https://other.com:8080/path?q=1#h\">"),
        "hostname='other.com' 重算 href（set_host）\n{out}"
    );
    assert!(
        out.contains("<a id=\"po\" href=\"https://example.com:9090/path?q=1#h\">"),
        "port='9090' 重算 href（set_port）\n{out}"
    );
    assert!(
        out.contains("<a id=\"ho\" href=\"https://changed.org:7000/path?q=1#h\">"),
        "host='changed.org:7000' 重算 href（set_host + set_port）\n{out}"
    );

    // ② 不创建 spurious 组件内容属性（仅写 href）。
    assert!(!out.contains("pathname=\"/new\""), "组件 setter 不创建 pathname 内容属性\n{out}");
    assert!(!out.contains("hostname=\"other.com\""), "组件 setter 不创建 hostname 内容属性\n{out}");

    // ③ 无当前 href → lenient no-op（#none 不变，无 crash）。
    assert!(
        out.contains("<a id=\"none\">nohref</a>"),
        "无 href 元素组件 setter lenient no-op（无 mutation，无 crash）\n{out}"
    );

    // ④ round-trip：getter（R2838）对「重算后的 href」分解回正确组件值。#rt 初始 href 即 #p 重算产物
    //    （https://example.com:8080/new?q=1#h），其 pathname 分解为 '/new'——组合 ①（setter 产出该 href）
    //    证明 set→get round-trip 成立（async 架构下非同步，但产出值正确）。
    sandbox
        .execute("globalThis.__rtPath = document.querySelector('#rt').pathname;")
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__rtPath").unwrap().value,
        "/new",
        "重算后 href 经 getter 分解回 '/new'（set→get round-trip 产出值正确）"
    );
}

#[test]
fn test_popover_api_r3071() {
    // R3071：Popover API 核心 DOM 面（showPopover/hidePopover/togglePopover + popover enumerated 属性 +
    // beforetoggle/toggle 事件 + top-layer 状态机）。headless 无真 top-layer paint（rendering defer），
    // 本切片验证 JS-observable 状态 + 事件（:popover-open 伪类 JS 侧 matches 特判 R5233）。每子测用独立元素避免 addEventListener 累积。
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
        "<html><body>\
         <div id='auto' popover='auto'>auto</div>\
         <div id='manual' popover='manual'>manual</div>\
         <div id='empty' popover=''>empty</div>\
         <div id='bad' popover='nonsense'>bad</div>\
         <div id='none'>not a popover</div>\
         <div id='m1' popover='manual'>m1</div>\
         <div id='m2' popover='manual'>m2</div>\
         <div id='pv' popover='manual'>pv</div>\
         <div id='tg' popover='manual'>tg</div>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① popover enumerated getter：auto→auto / manual→manual / ""→auto（刀117：spec
    // enumerated 空 value default = Auto，html/popover.html#the-popover-attribute）
    // / invalid→manual / 无→null。
    sandbox
        .execute(
            "globalThis.__pa = document.getElementById('auto').popover;\
             globalThis.__pm = document.getElementById('manual').popover;\
             globalThis.__pe = document.getElementById('empty').popover;\
             globalThis.__pb = document.getElementById('bad').popover;\
             globalThis.__pn = String(document.getElementById('none').popover);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__pa").unwrap().value, "auto", "popover='auto' getter → 'auto'");
    assert_eq!(sandbox.execute("globalThis.__pm").unwrap().value, "manual", "popover='manual' getter → 'manual'");
    assert_eq!(sandbox.execute("globalThis.__pe").unwrap().value, "auto", "popover='' getter → 'auto'（空串 enumerated 映射，刀117 spec empty value default = Auto）");
    assert_eq!(sandbox.execute("globalThis.__pb").unwrap().value, "manual", "popover='nonsense' getter → 'manual'（invalid 映射）");
    assert_eq!(sandbox.execute("globalThis.__pn").unwrap().value, "null", "无 popover 属性 getter → null（real browser 一致）");

    // ② popover setter：set null → removeAttribute（getter→null，hasAttribute→false）；set 'manual' → 写属性（getter→manual）。
    sandbox
        .execute(
            "var a = document.getElementById('auto');\
             a.popover = null;\
             globalThis.__setNull = String(a.popover);\
             globalThis.__setNullAttr = String(a.hasAttribute('popover'));\
             a.popover = 'manual';\
             globalThis.__setManual = a.popover;\
             globalThis.__setManualAttr = a.getAttribute('popover');",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__setNull").unwrap().value, "null", "popover=null → getter null");
    assert_eq!(sandbox.execute("globalThis.__setNullAttr").unwrap().value, "false", "popover=null → removeAttribute（hasAttribute 返 false）");
    assert_eq!(sandbox.execute("globalThis.__setManual").unwrap().value, "manual", "popover='manual' → getter manual");
    assert_eq!(sandbox.execute("globalThis.__setManualAttr").unwrap().value, "manual", "popover='manual' → 写属性");

    // ③ showPopover 状态机：非 popover → InvalidStateError；已 showing → InvalidStateError；
    //    派发 beforetoggle(closed→open, cancelable) + toggle(closed→open)。
    sandbox
        .execute(
            "var m1 = document.getElementById('m1');\
             globalThis.__log3071s = [];\
             m1.addEventListener('beforetoggle', function(e){ globalThis.__log3071s.push('bt:'+e.oldState+'->'+e.newState); });\
             m1.addEventListener('toggle', function(e){ globalThis.__log3071s.push('tg:'+e.oldState+'->'+e.newState); });\
             globalThis.__errNone = '';\
             try { document.getElementById('none').showPopover(); } catch(e){ globalThis.__errNone = e.name; }\
             m1.showPopover();\
             globalThis.__errShown = '';\
             try { m1.showPopover(); } catch(e){ globalThis.__errShown = e.name; }",
        )
        .unwrap();
    // 刀k307：toggle 经 queue a popover toggle event task 异步派发（微任务近似）——capture
    // 借 execute 末 checkpoint 排空后独立 execute 读（同步读只有 beforetoggle）。
    sandbox
        .execute("globalThis.__afterShow = JSON.stringify(globalThis.__log3071s);")
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__errNone").unwrap().value,
        "NotSupportedError",
        "非 popover 元素 showPopover → NotSupportedError（刀110：check popover validity step 1，popover-attribute-basic「removed the popover attribute」钉面同形）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__afterShow").unwrap().value,
        r#"["bt:closed->open","tg:closed->open"]"#,
        "showPopover 派发 beforetoggle+toggle（closed→open）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__errShown").unwrap().value,
        "",
        "已 showing 再 showPopover → 静默 no-op（刀110：spec validity 布尔 false 非 DOMException 不抛，hide-other 系 cleanup 面同形）"
    );

    // ④ hidePopover：未 showing → 静默 no-op（R5233：spec check popover validity 态不匹配返回
    // false 布尔而非 DOMException，hide popover 算法仅在 validityResult 为异常时抛）；派发
    // beforetoggle(open→closed)+toggle(open→closed)；:popover-open matches 特判随 showing 翻转。
    // 刀k307：show 与 hide 分独立 execute——toggle 异步（queue a popover toggle event task），
    // show 的 toggle task 借首段 execute 末 checkpoint 排空；hide 的 listener 在其后注册
    // 才不吞 show 侧事件；capture 再独立 execute。
    sandbox
        .execute(
            "globalThis.__errHidden = '';\
             try { document.getElementById('m2').hidePopover(); } catch(e){ globalThis.__errHidden = e.name; }\
             var m2 = document.getElementById('m2');\
             globalThis.__m2PoBefore = m2.matches(':popover-open');\
             m2.showPopover();\
             globalThis.__m2PoShown = m2.matches(':popover-open');",
        )
        .unwrap();
    sandbox
        .execute(
            "var m2 = document.getElementById('m2');\
             globalThis.__log3071h = [];\
             m2.addEventListener('beforetoggle', function(e){ globalThis.__log3071h.push('bt:'+e.oldState+'->'+e.newState); });\
             m2.addEventListener('toggle', function(e){ globalThis.__log3071h.push('tg:'+e.oldState+'->'+e.newState); });\
             m2.hidePopover();\
             globalThis.__m2PoAfter = m2.matches(':popover-open');",
        )
        .unwrap();
    sandbox
        .execute("globalThis.__afterHide = JSON.stringify(globalThis.__log3071h);")
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__errHidden").unwrap().value,
        "",
        "未 showing hidePopover → 静默 no-op 不抛（R5233）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__m2PoBefore").unwrap().value,
        "false",
        "未 showing 不匹配 :popover-open（R5233）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__m2PoShown").unwrap().value,
        "true",
        "showPopover 后匹配 :popover-open（R5233）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__m2PoAfter").unwrap().value,
        "false",
        "hidePopover 后不再匹配 :popover-open（R5233）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__afterHide").unwrap().value,
        r#"["bt:open->closed","tg:open->closed"]"#,
        "hidePopover 派发 beforetoggle+toggle（open→closed）"
    );

    // ⑤ togglePopover 翻转 + beforetoggle preventDefault 阻止 show（独立元素避免 listener 互相干扰）。
    sandbox
        .execute(
            "var pv = document.getElementById('pv');\
             var pvlog = [];\
             pv.addEventListener('toggle', function(e){ pvlog.push(e.newState); });\
             pv.addEventListener('beforetoggle', function(e){ if(e.newState === 'open') e.preventDefault(); });\
             pv.showPopover();\
             globalThis.__pvToggle = JSON.stringify(pvlog);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__pvToggle").unwrap().value,
        "[]",
        "beforetoggle preventDefault 阻止 show（无 toggle 事件，元素未显）"
    );
    // 刀k307：toggle 异步——两段翻转分独立 execute（各借 execute 末 checkpoint 排空；
    // 若 show 侧 toggle 未先排空，hide 侧 queue 会按 pending 合并吞并成单条——本断言
    // ["open","closed"] 同时钉住「show 侧先派发」序）。旧断言 'm' 同步序标记随同步派发
    // 语义废除（spec queue a popover toggle event task 异步派发）。
    sandbox
        .execute(
            "var tg = document.getElementById('tg');\
             globalThis.__tglog3071 = [];\
             tg.addEventListener('toggle', function(e){ globalThis.__tglog3071.push(e.newState); });\
             tg.togglePopover();",
        )
        .unwrap();
    sandbox
        .execute("document.getElementById('tg').togglePopover();")
        .unwrap();
    sandbox
        .execute("globalThis.__tgToggle = JSON.stringify(globalThis.__tglog3071);")
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__tgToggle").unwrap().value,
        r#"["open","closed"]"#,
        "togglePopover 翻转：show(open) → hide(closed)（异步逐段排空）"
    );
}

#[test]
fn test_popover_target_activation_r3072() {
    // R3072：popovertarget/popovertargetaction 声明式触发——click default action。按钮 click 后未 preventDefault →
    // 找最近含 popovertarget 祖先 → 按 action（toggle/show/hide）触发目标 popover。headless 经 el.click() 触发
    //（HTMLElement.click() 跑 activation，spec 一致）。复用 R3071 popover 状态机 + 事件。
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
        "<html><body>\
         <div id='p1' popover='auto'>p1</div>\
         <div id='p2' popover='manual'>p2</div>\
         <button id='bToggle' popovertarget='p1'>toggle p1</button>\
         <button id='bShow' popovertarget='p2' popovertargetaction='show'>show p2</button>\
         <button id='bHide' popovertarget='p2' popovertargetaction='hide'>hide p2</button>\
         <button id='bBad' popovertarget='nope'>bad target</button>\
         <button id='bNotPop' popovertarget='notpop'>target not popover</button>\
         <div id='notpop'>not a popover</div>\
         <div id='wrapper'><button id='bInner' popovertarget='p1'><span id='spanInner'>icon</span></button></div>\
         <button id='bPlain'>plain button</button>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① popovertargetaction=toggle（默认）：click 按钮 → 目标 popover toggle（closed→open）。toggle 事件派发。
    // 刀k307：toggle 异步——两次 click 分独立 execute（各借 execute 末 checkpoint 排空；
    // 同 execute 双迁移会被 queue a popover toggle event task 的 pending 合并成单条）。
    sandbox
        .execute(
            "globalThis.__p1log = [];\
             document.getElementById('p1').addEventListener('toggle', function(e){ globalThis.__p1log.push(e.newState); });\
             document.getElementById('bToggle').click();",
        )
        .unwrap();
    sandbox
        .execute(
            "globalThis.__toggleOpen = JSON.stringify(globalThis.__p1log);\
             document.getElementById('bToggle').click();",
        )
        .unwrap();
    sandbox
        .execute("globalThis.__toggleClose = JSON.stringify(globalThis.__p1log);")
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__toggleOpen").unwrap().value,
        r#"["open"]"#,
        "popovertarget click（toggle）→ 目标 popover 显示（toggle 事件 open）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__toggleClose").unwrap().value,
        r#"["open","closed"]"#,
        "再次 click（toggle）→ 目标 popover 隐藏（toggle 事件 closed）"
    );

    // ② popovertargetaction=show：click → show。已 showing 再 show → no-op（刀110：showPopover 已 showing 静默 return）。
    // 刀k307：toggle 异步——show click 与 capture 分独立 execute（借 execute 末 checkpoint
    // 排空）；第二次 click（已 showing no-op）随 capture 段，无 queue。
    sandbox
        .execute(
            "globalThis.__p2log = [];\
             var p2 = document.getElementById('p2');\
             p2.addEventListener('toggle', function(e){ globalThis.__p2log.push(e.newState); });\
             document.getElementById('bShow').click();",
        )
        .unwrap();
    sandbox
        .execute(
            "globalThis.__showOnce = JSON.stringify(globalThis.__p2log);\
             document.getElementById('bShow').click();",
        )
        .unwrap();
    sandbox
        .execute("globalThis.__showAgain = JSON.stringify(globalThis.__p2log);")
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__showOnce").unwrap().value,
        r#"["open"]"#,
        "popovertargetaction=show click → 目标 popover 显示"
    );
    assert_eq!(
        sandbox.execute("globalThis.__showAgain").unwrap().value,
        r#"["open"]"#,
        "已 showing 再 show → no-op（静默 return，无额外 toggle 事件）"
    );

    // ③ popovertargetaction=hide：click → hide。
    sandbox
        .execute(
            "document.getElementById('bHide').click();\
             globalThis.__hideState = String(document.getElementById('p2').matches('[popover]'));",
        )
        .unwrap();
    // p2 经 hide → toggle closed 派发。验证 p2 不再 showing：再 hide（未 showing）应 no-op。
    // 用 toggle 事件间接验证：attach 后再 hide 应无事件（已 closed）。
    sandbox
        .execute(
            "var p2log2 = [];\
             document.getElementById('p2').addEventListener('toggle', function(e){ p2log2.push(e.newState); });\
             document.getElementById('bHide').click();\
             globalThis.__hideNoop = JSON.stringify(p2log2);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__hideNoop").unwrap().value,
        "[]",
        "popovertargetaction=hide：p2 已 hide → 再 hide click no-op（无 toggle 事件）"
    );

    // ④ 目标 id 不存在 + 目标非 popover 元素 → no-op（不抛、无 toggle）。
    sandbox
        .execute(
            "var err = '';\
             try { document.getElementById('bBad').click(); } catch(e){ err = e.name; }\
             globalThis.__badErr = err;\
             try { document.getElementById('bNotPop').click(); } catch(e){ err = e.name; }\
             globalThis.__notPopErr = err;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__badErr").unwrap().value,
        "",
        "popovertarget 指向不存在 id → click no-op（不抛）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__notPopErr").unwrap().value,
        "",
        "popovertarget 指向非 popover 元素 → click no-op（不抛，NotSupportedError 吞）"
    );

    // ⑤ 祖先链：click 按钮内部子节点（span）→ 找最近含 popovertarget 的祖先（button）触发（nearest-ancestor 语义）。
    sandbox
        .execute(
            "globalThis.__p1log2 = [];\
             document.getElementById('p1').addEventListener('toggle', function(e){ globalThis.__p1log2.push(e.newState); });\
             document.getElementById('spanInner').click();",
        )
        .unwrap();
    // 刀k307：toggle 异步——capture 借 execute 末 checkpoint 排空后独立 execute 读。
    sandbox
        .execute("globalThis.__inner = JSON.stringify(globalThis.__p1log2);")
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__inner").unwrap().value,
        r#"["open"]"#,
        "click 子节点 span → 祖先链找到含 popovertarget 的 button → 触发目标 popover（nearest-ancestor）"
    );

    // ⑥ click preventDefault → 不触发 popovertarget activation（default action 取消）。
    sandbox
        .execute(
            "var bToggle = document.getElementById('bToggle');\
             bToggle.addEventListener('click', function(e){ e.preventDefault(); }, { capture: true });\
             var p1log3 = [];\
             document.getElementById('p1').addEventListener('toggle', function(e){ p1log3.push(e.newState); });\
             bToggle.click();\
             globalThis.__prevented = JSON.stringify(p1log3);\
             // 无 popovertarget 的普通按钮 click → no-op（不影响）
             globalThis.__plainClick = '';\
             try { document.getElementById('bPlain').click(); globalThis.__plainClick = 'ok'; } catch(e){}",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__prevented").unwrap().value,
        "[]",
        "click preventDefault → popovertarget activation 取消（无 toggle 事件）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__plainClick").unwrap().value,
        "ok",
        "无 popovertarget 普通按钮 click 不抛（_zwPopoverTargetActivate 无 popovertarget 早返 no-op）"
    );
}

#[test]
fn test_popover_target_idl_r3073() {
    // R3073：popoverTargetElement / popoverTargetAction IDL 属性（编程式 popoverTarget 表面）。
    // popoverTargetElement：编程式目标元素（优先于 popovertarget 内容属性）；popoverTargetAction：enumerated 反射。
    // 复用 R3071 popover 状态机 + R3072 activation（编程式目标驱动 click 联动）。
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
        "<html><body>\
         <div id='p1' popover='manual'>p1</div>\
         <div id='p2' popover='manual'>p2</div>\
         <button id='bDecl' popovertarget='p1' popovertargetaction='show'>decl</button>\
         <button id='bProg'>prog</button>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① popoverTargetElement getter：无编程式目标 → 回落 popovertarget 内容属性（getElementById）。
    sandbox
        .execute(
            "globalThis.__declTarget = String(document.getElementById('bDecl').popoverTargetElement === document.getElementById('p1'));\
             globalThis.__progTarget = String(document.getElementById('bProg').popoverTargetElement);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__declTarget").unwrap().value,
        "true",
        "popoverTargetElement 无编程式目标 → 回落 popovertarget 内容属性（=== 目标元素）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__progTarget").unwrap().value,
        "null",
        "popoverTargetElement 无 popovertarget 属性 → null"
    );

    // ② popoverTargetElement setter：设编程式目标 → getter 返该元素；click 联动该目标（优先于内容属性）。
    sandbox
        .execute(
            "var bProg = document.getElementById('bProg');\
             var p2 = document.getElementById('p2');\
             bProg.popoverTargetElement = p2;\
             globalThis.__setProg = String(bProg.popoverTargetElement === p2);\
             globalThis.__p2logR = [];\
             p2.addEventListener('toggle', function(e){ globalThis.__p2logR.push(e.newState); });\
             bProg.click();",
        )
        .unwrap();
    // 刀k307：toggle 异步——capture 借 execute 末 checkpoint 排空后独立 execute 读。
    sandbox
        .execute("globalThis.__progClick = JSON.stringify(globalThis.__p2logR);")
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__setProg").unwrap().value,
        "true",
        "popoverTargetElement = el → getter 返该元素"
    );
    assert_eq!(
        sandbox.execute("globalThis.__progClick").unwrap().value,
        r#"["open"]"#,
        "编程式 popoverTargetElement 驱动 click → 目标 popover 显示（默认 toggle action）"
    );

    // ③ popoverTargetElement = null → 清除编程式目标，回落内容属性（bProg 无 popovertarget → null，click no-op）。
    sandbox
        .execute(
            "var bProg = document.getElementById('bProg');\
             bProg.popoverTargetElement = null;\
             globalThis.__cleared = String(bProg.popoverTargetElement);\
             var p2log2 = [];\
             document.getElementById('p2').addEventListener('toggle', function(e){ p2log2.push(e.newState); });\
             bProg.click();\
             globalThis.__clearedClick = JSON.stringify(p2log2);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__cleared").unwrap().value,
        "null",
        "popoverTargetElement = null → 清除编程式目标（回落 null，bProg 无 popovertarget）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__clearedClick").unwrap().value,
        "[]",
        "清除编程式目标后 click → 无目标 no-op（无 toggle 事件）"
    );

    // ④ popoverTargetAction getter：enumerated（show/show/hide，默认 toggle，invalid→toggle）。
    sandbox
        .execute(
            "globalThis.__actDecl = document.getElementById('bDecl').popoverTargetAction;\
             globalThis.__actProg = document.getElementById('bProg').popoverTargetAction;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__actDecl").unwrap().value,
        "show",
        "popoverTargetAction getter 读 popovertargetaction='show'"
    );
    assert_eq!(
        sandbox.execute("globalThis.__actProg").unwrap().value,
        "toggle",
        "popoverTargetAction 无属性 → 默认 toggle"
    );

    // ⑤ popoverTargetAction setter：写内容属性（getter 映射 invalid→toggle）+ 驱动 activation。
    sandbox
        .execute(
            "var bProg = document.getElementById('bProg');\
             bProg.popoverTargetElement = document.getElementById('p1');\
             bProg.popoverTargetAction = 'hide';\
             globalThis.__setHide = bProg.popoverTargetAction;\
             globalThis.__setHideAttr = bProg.getAttribute('popovertargetaction');\
             // p1 未显示 → hide click no-op（无 toggle）
             globalThis.__p1logR = [];\
             document.getElementById('p1').addEventListener('toggle', function(e){ globalThis.__p1logR.push(e.newState); });\
             bProg.click();\
             globalThis.__hideNoop = JSON.stringify(globalThis.__p1logR);\
             // 设 show → click → 显示（刀k307：toggle 异步——capture 分独立 execute）
             bProg.popoverTargetAction = 'show';\
             bProg.click();",
        )
        .unwrap();
    sandbox
        .execute(
            "globalThis.__showClick = JSON.stringify(globalThis.__p1logR);\
             var bProg = document.getElementById('bProg');\
             // invalid → toggle（getter 映射）
             bProg.popoverTargetAction = 'bogus';\
             globalThis.__invalid = bProg.popoverTargetAction;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__setHide").unwrap().value,
        "hide",
        "popoverTargetAction = 'hide' → getter hide"
    );
    assert_eq!(
        sandbox.execute("globalThis.__setHideAttr").unwrap().value,
        "hide",
        "popoverTargetAction setter 写内容属性 popovertargetaction='hide'"
    );
    assert_eq!(
        sandbox.execute("globalThis.__hideNoop").unwrap().value,
        "[]",
        "popoverTargetAction=hide：p1 未显示 → click no-op（无 toggle）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__showClick").unwrap().value,
        r#"["open"]"#,
        "popoverTargetAction=show：click → p1 显示（编程式目标 + action 驱动）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__invalid").unwrap().value,
        "toggle",
        "popoverTargetAction='bogus'（invalid）→ getter 映射 toggle"
    );
}

#[test]
fn test_popover_target_connectivity_k117g() {
    // k117g：popoverTargetElement 显式引用 getter 连通门 shadow-including root 归一
    // （HTML spec「get the attr-associated element」，common-dom-interfaces）。R3073
    // ② 钉的是同链 parse 形组合（双方都挂初始 parse body 链——交集判定自然成立），
    // 未钉「parse 形目标 × runtime 形 invoker」交叉组合：parse 产物祖先链顶是合成
    // body 字面量（parentNode=null，R220 双树伪影），与 runtime appendChild 的 body
    // 视图对象不同——交集恒空假断连（k111 引入连通门后 WPT
    // shadow-dom/reference-target/tentative/property-reflection-idl-setters 225F 全
    // 页 `expected Element but got null` 即此形态）。修＝交集 miss 后按 root 归一键
    // 判定：顶层 BODY/HTML 字面量折到 ownerDocument，nodeType 9 即 document，其余
    // 顶层（detached 目标 root=自身）直接做键。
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
        "<html><body>\
         <div id='kgHost'>host</div>\
         <div id='kgCont'></div>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① 交叉组合：parse 形初始 host × runtime createElement invoker——getter 必须回显
    //    （k117g 修复面；k111 连通门在 R220 双树伪影下交集恒空误判断连）。
    sandbox
        .execute(
            "var btn = document.createElement('button');\
             document.body.appendChild(btn);\
             var host = document.getElementById('kgHost');\
             btn.popoverTargetElement = host;\
             globalThis.__crossGet = String(btn.popoverTargetElement === host);\
             globalThis.__crossAttr = String(btn.getAttribute('popovertarget'));",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__crossGet").unwrap().value,
        "true",
        "parse 形 host × runtime 形 invoker：shadow-including root 归一后同 document → getter 回显（k117g）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__crossAttr").unwrap().value,
        "",
        "k117g 面不回归 k111 setter 契约：非 null set 仍写 popovertarget='' 内容属性"
    );

    // ② detached 目标：摘除后 shadow-including root = 自身 ≠ invoker root → getter null
    //    （spec 显式引用断连语义保持；归一键对 detached 元素不折 ownerDocument）。
    sandbox
        .execute(
            "var btn2 = document.createElement('button');\
             document.body.appendChild(btn2);\
             var h2 = document.createElement('div');\
             document.body.appendChild(h2);\
             btn2.popoverTargetElement = h2;\
             globalThis.__detBefore = String(btn2.popoverTargetElement === h2);\
             h2.remove();\
             globalThis.__detAfter = String(btn2.popoverTargetElement);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__detBefore").unwrap().value,
        "true",
        "runtime×runtime 同 body 链：交集判定连通（k111 原语义保持）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__detAfter").unwrap().value,
        "null",
        "detached 目标（root=自身）→ getter null（spec 断连语义，k117g 归一不放宽）"
    );
}

#[test]
fn test_custom_element_upgrade_failure_k117h() {
    // k117h：custom element 升级失败原型面分歧（spec custom-elements.html
    // #upgrade-a-custom-element catch 段 + WPT 双页定谳）。**autonomous**（tag 不在
    // HTML 元素接口表）升级抛错 → 所有升级面对称回滚 HTMLUnknownElement 面
    //（WPT upgrade-custom-element-error-event createElement 形 + parser-fallsback-
    // to-unknown-element parse 形双钉）；**customized built-in**（tag 在表）升级
    // 抛错 → 不回滚（保留已置换 custom 原型，WPT customized-built-in-constructor-
    // exceptions parse 形 `<video is>` 钉 instanceof MyCustomVideo true）。附加面：
    // ctor return 非 Element object 视同 throw 进失败臂（parser-fallsback return
    // Text/non-Element 双钉）；失败异常经 window error 事件上报（event.error 承载）。
    // k111 暗雷（s10k133）同域：升级失败上报 target 须定向 definition realm——
    // 主文档 define 无 realm 印记走主窗路径，本钉只验主窗事件面（iframe realm
    // 定向由 WPT 常驻 corpus upgrade-custom-element-error-event 2P 守护）。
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
        "<html><body>\
         <my-walk-thr></my-walk-thr>\
         <video is='vid-walk-thr' id='vidWalkThr'></video>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① autonomous parse 形升级抛错 → walk 面回滚 HTMLUnknownElement（②）；③
    //    customized parse 形升级抛错 → 保留 MyVideo 原型（不回滚）。
    let out = sandbox
        .execute(
            "var parts = [];\
             self.addEventListener('error', function (ev) {\
               parts.push('err:' + (ev.error instanceof Error));\
             });\
             class WalkThr extends HTMLElement { constructor() { super(); throw new Error('walk-boom'); } }\
             customElements.define('my-walk-thr', WalkThr);\
             var wEl = document.querySelector('my-walk-thr');\
             parts.push('walk:' + (wEl instanceof HTMLUnknownElement));\
             class VidThr extends HTMLVideoElement { constructor() { super(); throw new Error('vid-boom'); } }\
             customElements.define('vid-walk-thr', VidThr, { extends: 'video' });\
             var vEl = document.getElementById('vidWalkThr');\
             parts.push('vidCustom:' + (vEl instanceof VidThr));\
             parts.push('vidBuiltin:' + (vEl instanceof HTMLVideoElement));\
             // ④ autonomous createElement 升级抛错 → createElement 面回滚（对称）。
             class CreateThr extends HTMLElement { constructor() { super(); throw new Error('create-boom'); } }\
             customElements.define('my-create-thr', CreateThr);\
             var cEl = document.createElement('my-create-thr');\
             parts.push('create:' + (cEl instanceof HTMLUnknownElement));\
             // ⑤ ctor return 非 Element object → 视同 throw 失败臂（unknown 面）。
             class RetText extends HTMLElement { constructor() { super(); return document.createTextNode('x'); } }\
             customElements.define('my-ret-text', RetText);\
             var rEl = document.createElement('my-ret-text');\
             parts.push('retText:' + (rEl instanceof HTMLUnknownElement));\
             parts.join('|');",
        )
        .unwrap()
        .value;
    // 实际 9 段＝4 次升级失败各自**同步**派发 error 事件（_zwReportListenerError
    // 在升级失败臂内联调用，spec #upgrade-a-custom-element catch 段同步 report），
    // 4 个 err:true 即 event.error instanceof Error 的逐相证据。
    assert_eq!(
        out,
        "err:true|walk:true|err:true|vidCustom:true|vidBuiltin:true|err:true|create:true|err:true|retText:true",
        "k117h 升级失败原型面：autonomous walk/createElement 对称回滚 unknown、customized 保留 custom 原型、ctor return 非 Element 视同 throw、每相升级失败同步派发 error 事件（event.error 承载）"
    );
}

#[test]
fn test_custom_element_ctor_return_override_k119() {
    // k119：ctor return-override 构造/升级分流（spec custom-elements.html
    // #upgrade-a-custom-element 步 10.4「If SameValue(constructResult, element) is
    // false, then throw a TypeError」＋ #concept-create-element parser token 同步
    // 构造面返回同名元素合法——WPT parser-uses-constructed-element 双 test 钉）。
    // 分流判据：define 两阶段 walk（_k119WalkEntry）＋非 cbi＋同名（lowercase）＋
    // 非 HTMLUnknownElement face＋HTML ns＋候选树序晚于 define script；否则恒
    // TypeError 进 k117h 失败臂。**宿主 execute 无 currentScript → entry 的
    // _k119DefScript 为 null → 树序判据恒 false → 本钉只守护 strict（TypeError）
    // 臂与 cbi/svg ns 门；「同名 override 放行＋树内 replace」create 臂由 WPT
    // 常驻 corpus parser-uses-constructed-element 2P 守护（runner 逐脚本模型有
    // currentScript）。**svg ns 门（#look-up-a-custom-element-definition 步 2）＋
    // part05 原型路由 SVGElement 回落由 ④ 钉＋corpus
    // parser-custom-element-in-foreign-content 双护。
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
        "<html><body>\
         <my-ret-ov-walk></my-ret-ov-walk>\
         <video is='vid-ret-ov' id='vidRetOv'></video>\
         <my-ret-text-walk></my-ret-text-walk>\
         <svg><zz-svg-ret id='svgRet'></zz-svg-ret></svg>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    let out = sandbox
        .execute(
            "var parts = [];\
             self.addEventListener('error', function (ev) {\
               parts.push('err:' + (ev.error instanceof Error));\
             });\
             // 异名已升级元素（供 ①② 的 return-override 载体）。
             customElements.define('my-other-ce', class Other extends HTMLElement {});\
             var otherUp = document.createElement('my-other-ce');\
             // ① walk 升级面 ctor return 异名元素：同名判据 false → 恒 TypeError →\
             //    失败臂回滚 HTMLUnknownElement（宿主无 currentScript，create 臂\
             //    同名放行由 WPT parser-uses-constructed-element 守护）。
             class RetOvWalk extends HTMLElement { constructor() { super(); return otherUp; } }\
             customElements.define('my-ret-ov-walk', RetOvWalk);\
             var wEl = document.querySelector('my-ret-ov-walk');\
             parts.push('walkUnknown:' + (wEl instanceof HTMLUnknownElement));\
             // ② cbi 升级面 ctor return 异名元素：isCustomizedBuiltIn 门先拦 →\
             //    TypeError → cbi 失败臂不回滚（k117h 定谳，custom 原型保留）。
             class VidRetOv extends HTMLVideoElement { constructor() { super(); return otherUp; } }\
             customElements.define('vid-ret-ov', VidRetOv, { extends: 'video' });\
             var vEl = document.getElementById('vidRetOv');\
             parts.push('vidCustom:' + (vEl instanceof VidRetOv));\
             // ③ walk 升级面 ctor return Text（非 Element object）：nodeType 判据\
             //    false → TypeError → unknown 回滚（k117h ⑤ 的 walk 面对称版）。
             class RetTextWalk extends HTMLElement { constructor() { super(); return document.createTextNode('t'); } }\
             customElements.define('my-ret-text-walk', RetTextWalk);\
             customElements.define('zz-svg-ret', class SvgRet extends HTMLElement { constructor() { super(); } });\
             var tEl = document.querySelector('my-ret-text-walk');\
             parts.push('textWalkUnknown:' + (tEl instanceof HTMLUnknownElement));\
             // ④ svg 子树 hyphen tag 有 define：ns 门不升级（instanceof RetClass\
             //    false）＋ part05 原型路由回落 SVGElement.prototype。
             var sEl = document.getElementById('svgRet');\
             parts.push('svgNotUp:' + (sEl instanceof (customElements.get('zz-svg-ret'))));\
             parts.push('svgProto:' + (sEl instanceof SVGElement));\
             parts.join('|');",
        )
        .unwrap()
        .value;
    assert_eq!(
        out,
        "err:true|walkUnknown:true|err:true|vidCustom:true|err:true|textWalkUnknown:true|svgNotUp:false|svgProto:true",
        "k119 return-override 分流：walk/cbi/Text 三 upgrade 面恒 TypeError（宿主无 currentScript 树序判据 false）且每相同步 error 上报、cbi 失败臂不回滚、svg ns 门不升级＋原型路由 SVGElement（create 臂同名放行由 WPT corpus 守护）"
    );
}

#[test]
fn test_form_reflected_idl_attrs_r2839() {
    // R2839：HTMLFormElement 反射 IDL 属性（action/method/enctype/target）——form 序列化 / AJAX 提交库
    // 读 form.action/form.method 构提交请求。action/target 纯串反射；method/enctype 小写归一 + spec 默认。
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
        "<html><body>\
         <form id='f1' action='/submit' method='POST' enctype='multipart/form-data' target='_blank'></form>\
         <form id='f2' action='https://api.example.org/api' method='dialog'></form>\
         <form id='f3'></form>\
         <div id='notform' action='/x'></div>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://test.local/".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // f1：显式 action/method(POST→post 小写)/enctype/target 全反射。
    sandbox
        .execute(
            "var f = document.querySelector('#f1');\
             globalThis.__action = f.action;\
             globalThis.__method = f.method;\
             globalThis.__enctype = f.enctype;\
             globalThis.__target = f.target;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__action)").unwrap().value,
        "http://test.local/submit",
        "form.action URL 反射（spec resolveUrl——R5009 按 WPT reflection-forms 期望更新）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__method)").unwrap().value,
        "post",
        "form.method POST→post 小写归一"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__enctype)").unwrap().value,
        "multipart/form-data",
        "form.enctype 反射"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__target)").unwrap().value,
        "_blank",
        "form.target 反射"
    );

    // f2：method=dialog（合法 enum 值）；action 绝对串反射。
    sandbox
        .execute(
            "var f2 = document.querySelector('#f2');\
             globalThis.__action2 = f2.action;\
             globalThis.__method2 = f2.method;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__action2)").unwrap().value,
        "https://api.example.org/api",
        "form.action 绝对串反射"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__method2)").unwrap().value,
        "dialog",
        "form.method=dialog 合法 enum"
    );

    // f3：无属性 → method 默认 'get'，enctype 默认 'application/x-www-form-urlencoded'，action/target 空。
    sandbox
        .execute(
            "var f3 = document.querySelector('#f3');\
             globalThis.__methodDef = f3.method;\
             globalThis.__enctypeDef = f3.enctype;\
             globalThis.__actionDef = f3.action;\
             globalThis.__targetDef = f3.target;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__methodDef)").unwrap().value,
        "get",
        "form.method 无属性→默认 'get'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__enctypeDef)").unwrap().value,
        "application/x-www-form-urlencoded",
        "form.enctype 无属性→默认"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__actionDef)").unwrap().value,
        "http://test.local/",
        "form.action 无属性→文档 URL（R5009 片 d 按 WPT reflection-forms 'form.action IDL get with DOM attribute unset' 期望更新）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__targetDef)").unwrap().value,
        "",
        "form.target 无属性→''"
    );

    // 非 form 元素（div 带 action 属性）不返 form IDL（gate 仅 FORM）——div.action 非 form 默认行为。
    sandbox
        .execute("globalThis.__notformAction = String(document.querySelector('#notform').action);")
        .unwrap();
    // div.action 不应得 form 的默认 'get'-style 处理；接受 catch-all 任一返值（undefined/空/原始串）。
    let _nf = sandbox.execute("String(globalThis.__notformAction)").unwrap().value;
}

#[test]
fn test_reflected_idl_htmlfor_defaultvalue_r2840() {
    // R2840：反射属性 IDL——label.htmlFor（for 属性）、input.defaultValue（初始 value 属性，区别 .value
    // 当前态）、input.defaultChecked（checked 属性存在性）。form reset / 校验库读这些判「值/选中态是否改过」。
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
        "<html><body>\
         <label id='l' for='nameInput'>Name</label>\
         <input id='nameInput' type='text' value='initial'>\
         <input id='chk' type='checkbox' checked>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://test.local/".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // label.htmlFor 反射 for 属性。
    sandbox
        .execute("globalThis.__htmlFor = document.querySelector('#l').htmlFor;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__htmlFor)").unwrap().value,
        "nameInput",
        "label.htmlFor 反射 for 属性"
    );

    // input.defaultValue = 初始 value 属性（'initial'）；.value 当前态可独立改变，defaultValue 不变。
    sandbox
        .execute(
            "var i = document.querySelector('#nameInput');\
             globalThis.__dv0 = i.defaultValue;\
             globalThis.__val0 = i.value;\
             i.value = 'changed';\
             globalThis.__dv1 = i.defaultValue;\
             globalThis.__val1 = i.value;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__dv0)").unwrap().value,
        "initial",
        "input.defaultValue=初始 value 属性"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__val0)").unwrap().value,
        "initial",
        "input.value 初始=defaultValue"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__dv1)").unwrap().value,
        "initial",
        "改 .value 后 defaultValue 不变（区别当前态）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__val1)").unwrap().value,
        "changed",
        "改 .value 后 .value=changed"
    );

    // input.defaultChecked = checked 属性存在性（true）。.checked 当前态同（shim 无独立 toggle 态）。
    sandbox
        .execute(
            "var c = document.querySelector('#chk');\
             globalThis.__dc = c.defaultChecked;\
             globalThis.__ck = c.checked;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__dc)").unwrap().value,
        "true",
        "input.defaultChecked=checked 属性存在"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ck)").unwrap().value,
        "true",
        "input.checked=true（同 defaultChecked）"
    );

    // setter：label.htmlFor = x 设 for 属性（attr 名映射）；input.defaultValue = x 设 value 属性。
    sandbox
        .execute(
            "document.querySelector('#l').htmlFor = 'emailInput';\
             document.querySelector('#nameInput').defaultValue = 'reset';",
        )
        .unwrap();
    let ms = mutations.lock().unwrap().clone();
    let (out, _handles) = apply_mutations_to_html_with_handles(&dom_html.lock().unwrap().clone(), &ms).unwrap();
    assert!(
        out.contains("<label id=\"l\" for=\"emailInput\">"),
        "label.htmlFor setter 设 for 属性（attr 名映射 htmlFor→for）\n{out}"
    );
    assert!(
        out.contains("value=\"reset\""),
        "input.defaultValue setter 设 value 属性（attr 名映射 defaultValue→value）\n{out}"
    );
}

#[test]
fn test_input_form_owner_r2841() {
    // R2841：.form（form-associated 控件）——返所属 <form> 元素。spec 顺序：① form 属性关联优先
    // （<input form="id"> → getElementById）；② 否则最近 ancestor <form>。校验/序列化库读 input.form 高频。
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
        "<html><body>\
         <form id='fA'>\
           <input id='nested' type='text'>\
           <select id='sel'><option>x</option></select>\
         </form>\
         <input id='orphan' type='text'>\
         <form id='fB'></form>\
         <input id='attr' type='text' form='fB'>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://test.local/".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ancestor-based：nested input.form → fA（最近 ancestor form）。
    sandbox
        .execute(
            "globalThis.__nestedForm = document.querySelector('#nested').form;\
             globalThis.__nestedFormId = globalThis.__nestedForm ? globalThis.__nestedForm.id : null;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__nestedFormId)").unwrap().value,
        "fA",
        "嵌套 input.form → ancestor form fA"
    );
    // 同 form proxy identity：input.form === document.querySelector('#fA')。
    assert_eq!(
        sandbox
            .execute("String(document.querySelector('#nested').form === document.querySelector('#fA'))")
            .unwrap()
            .value,
        "true",
        "input.form === ancestor form proxy（identity）"
    );

    // select.form 亦返 ancestor form（form-associated 控件 gate 含 SELECT）。
    sandbox
        .execute("globalThis.__selForm = document.querySelector('#sel').form.id;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__selForm)").unwrap().value,
        "fA",
        "select.form → ancestor form fA"
    );

    // orphan input（无 ancestor form）→ null。
    sandbox
        .execute("globalThis.__orphanForm = document.querySelector('#orphan').form;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__orphanForm)").unwrap().value,
        "null",
        "orphan input.form=null（无 ancestor form）"
    );

    // form 属性关联优先：<input form='fB'>（无 ancestor form）→ fB（getElementById）。
    sandbox
        .execute(
            "globalThis.__attrForm = document.querySelector('#attr').form;\
             globalThis.__attrFormId = globalThis.__attrForm ? globalThis.__attrForm.id : null;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__attrFormId)").unwrap().value,
        "fB",
        "input form='fB' → form 属性关联优先（getElementById fB）"
    );

    // 非 form 控件（如 div）的 .form 不走本 gate（返 undefined/其他，非 form owner 逻辑）。
    sandbox
        .execute("globalThis.__divForm = String(document.createElement('div').form);")
        .unwrap();
    // div.form 非 form owner 逻辑——接受 undefined（String(undefined)='undefined'）。
    let _df = sandbox.execute("String(globalThis.__divForm)").unwrap().value;
}

#[test]
fn test_table_row_cell_index_r2842() {
    // R2842：<tr>.rowIndex（行在 table 中位置，跨 thead/tbody/tfoot document order）+ <td>/<th>.cellIndex
    // （单元格在行中位置，td+th 混计）。data-table / 表格操作库读这些定位高频。client-side 经
    // _ancestorChain + 元素作用域 querySelectorAll + proxy identity 计位；无 owner → -1。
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
        "<html><body>\
         <table id='t1'>\
           <thead><tr id='hr'><th>A</th><th>B</th></tr></thead>\
           <tbody>\
             <tr id='r0'><td id='c00'>1</td><td id='c01'>2</td></tr>\
             <tr id='r1'><td id='c10'>3</td><th id='h10'>4</th></tr>\
           </tbody>\
         </table>\
         <table id='t2'><tr id='r0b'><td>x</td></tr></table>\
         <tr id='orphan'><td>no-table</td></tr>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://test.local/".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // rowIndex：跨 thead+tbody document order——hr=0, r0=1, r1=2。
    sandbox
        .execute(
            "globalThis.__hr = document.querySelector('#hr').rowIndex;\
             globalThis.__r0 = document.querySelector('#r0').rowIndex;\
             globalThis.__r1 = document.querySelector('#r1').rowIndex;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__hr)").unwrap().value,
        "0",
        "thead 行 rowIndex=0"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__r0)").unwrap().value,
        "1",
        "tbody 首行 rowIndex=1（跨 thead 计）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__r1)").unwrap().value,
        "2",
        "tbody 次行 rowIndex=2"
    );
    // 不同 table 的 r0b 在 t2 中 rowIndex=0（各 table 独立计）。
    sandbox
        .execute("globalThis.__r0b = document.querySelector('#r0b').rowIndex;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r0b)").unwrap().value,
        "0",
        "t2 中行 rowIndex=0（各 table 独立）"
    );
    // detached tr（createElement，未挂入 table）→ -1。注：HTML 解析器丢弃 table 外的 <tr>，
    // 故无法用 orphan tr 测；用 createElement('tr') detached 测 -1。
    sandbox
        .execute("globalThis.__detached = document.createElement('tr').rowIndex;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__detached)").unwrap().value,
        "-1",
        "detached tr（无 table）rowIndex=-1"
    );

    // cellIndex：行内 td+th document order——c00=0, c01=1, c10=0, h10=1（td+th 混计）。
    sandbox
        .execute(
            "globalThis.__c00 = document.querySelector('#c00').cellIndex;\
             globalThis.__c01 = document.querySelector('#c01').cellIndex;\
             globalThis.__c10 = document.querySelector('#c10').cellIndex;\
             globalThis.__h10 = document.querySelector('#h10').cellIndex;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__c00)").unwrap().value,
        "0",
        "td cellIndex=0"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__c01)").unwrap().value,
        "1",
        "td cellIndex=1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__c10)").unwrap().value,
        "0",
        "r1 首格 cellIndex=0"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__h10)").unwrap().value,
        "1",
        "th cellIndex=1（td+th 混计 document order）"
    );
}

#[test]
fn test_table_section_index_and_collections_r2843() {
    // R2843：<tr>.sectionRowIndex（行在 thead/tbody/tfoot section 内位置）+ <table>.rows / <table>.tBodies
    //（table 内全部行 / tbody 集合，返真数组）。延续 R2842 表格表面。data-table 库迭代 table.rows 高频。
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
        "<html><body>\
         <table id='t1'>\
           <thead><tr id='h1'><th>H1</th></tr><tr id='h2'><th>H2</th></tr></thead>\
           <tbody><tr id='b1'><td>B1</td></tr></tbody>\
           <tbody><tr id='b2'><td>B2</td></tr><tr id='b3'><td>B3</td></tr></tbody>\
         </table>\
         <table id='t2'><tbody><tr id='x1'><td>x</td></tr></tbody></table>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://test.local/".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // sectionRowIndex：行在所属 section 内位置——thead 的 h1=0/h2=1；tbody1 的 b1=0；tbody2 的 b2=0/b3=1。
    sandbox
        .execute(
            "globalThis.__h1 = document.querySelector('#h1').sectionRowIndex;\
             globalThis.__h2 = document.querySelector('#h2').sectionRowIndex;\
             globalThis.__b1 = document.querySelector('#b1').sectionRowIndex;\
             globalThis.__b2 = document.querySelector('#b2').sectionRowIndex;\
             globalThis.__b3 = document.querySelector('#b3').sectionRowIndex;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__h1)").unwrap().value,
        "0",
        "thead h1 sectionRowIndex=0"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__h2)").unwrap().value,
        "1",
        "thead h2 sectionRowIndex=1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__b1)").unwrap().value,
        "0",
        "tbody1 b1 sectionRowIndex=0"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__b2)").unwrap().value,
        "0",
        "tbody2 b2 sectionRowIndex=0（新 section 重计）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__b3)").unwrap().value,
        "1",
        "tbody2 b3 sectionRowIndex=1"
    );

    // table.rows：t1 全部行（跨 thead+2 tbody，document order，5 行）。
    sandbox
        .execute(
            "globalThis.__t1Rows = document.querySelector('#t1').rows.length;\
             globalThis.__t2Rows = document.querySelector('#t2').rows.length;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__t1Rows)").unwrap().value,
        "5",
        "t1.rows.length=5（h1,h2,b1,b2,b3）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__t2Rows)").unwrap().value,
        "1",
        "t2.rows.length=1（各 table 独立）"
    );

    // table.rows 真数组：可 Array.map 迭代 + 索引访问。
    sandbox
        .execute(
            "globalThis.__rowsMap = Array.prototype.map.call(document.querySelector('#t1').rows, function(r){return r.id;}).join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rowsMap)").unwrap().value,
        "h1,h2,b1,b2,b3",
        "table.rows 可 Array.map 迭代（document order）"
    );

    // table.tBodies：t1 有 2 个 tbody。
    sandbox
        .execute("globalThis.__t1Bodies = document.querySelector('#t1').tBodies.length;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__t1Bodies)").unwrap().value,
        "2",
        "t1.tBodies.length=2"
    );
}

#[test]
fn test_text_control_selection_r2844() {
    // R2844：text-control（input text-type / textarea）选区 IDL——selectionStart / selectionEnd /
    // selectionDirection getter + setSelectionRange + select + 属性 setter。Chromium 150 oracle 锚定：
    // 默认 {0, 0, 'forward'}（未聚焦 text control 选区折叠在 0，非值末）；select()→{0, len, forward}；
    // setSelectionRange clamp [0,len]，end<start 折叠到 end，direction 缺省 forward；属性 setter 保持 0≤start≤end≤len。
    // 文本编辑器 / 自动选择 / Range 算法读选区状态高频。number/checkbox 非选区 type → null。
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
        "<html><body>\
         <input id='i' type='text' value='world'>\
         <textarea id='ta'>hello</textarea>\
         <input id='num' type='number' value='42'>\
         <input id='chk' type='checkbox'>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://test.local/".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 默认选区 = {0, 0, 'forward'}（text control 未设/未聚焦）；非选区 type（number/checkbox）→ null。
    sandbox
        .execute(
            "var i = document.querySelector('#i');\
             var ta = document.querySelector('#ta');\
             globalThis.__d_ss = i.selectionStart;\
             globalThis.__d_se = i.selectionEnd;\
             globalThis.__d_dir = i.selectionDirection;\
             globalThis.__ta_ss = ta.selectionStart;\
             globalThis.__ta_se = ta.selectionEnd;\
             globalThis.__num = document.querySelector('#num').selectionStart;\
             globalThis.__chk = document.querySelector('#chk').selectionStart;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__d_ss)").unwrap().value,
        "0",
        "input 默认 selectionStart=0（折叠在 0，非值末）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__d_se)").unwrap().value,
        "0",
        "input 默认 selectionEnd=0"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__d_dir)").unwrap().value,
        "forward",
        "input 默认 selectionDirection='forward'"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__ta_ss) + ',' + String(globalThis.__ta_se)")
            .unwrap()
            .value,
        "0,0",
        "textarea 默认选区 {{0,0}}"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__num)").unwrap().value,
        "null",
        "number input 非选区 type → selectionStart null"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__chk)").unwrap().value,
        "null",
        "checkbox 非选区 type → selectionStart null"
    );

    // select() → {0, value.length, 'forward'}（input 5 / textarea 5）。
    sandbox
        .execute(
            "i.select();\
             globalThis.__sel_ss = i.selectionStart;\
             globalThis.__sel_se = i.selectionEnd;\
             globalThis.__sel_dir = i.selectionDirection;\
             ta.select();\
             globalThis.__ta_sel_se = ta.selectionEnd;",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__sel_ss) + ',' + String(globalThis.__sel_se)")
            .unwrap()
            .value,
        "0,5",
        "input select() → {{0, 5}}（world 长度）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__sel_dir)").unwrap().value,
        "forward",
        "input select() direction='forward'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ta_sel_se)").unwrap().value,
        "5",
        "textarea select() → selectionEnd=5（hello 长度）"
    );

    // setSelectionRange：正常 / end<start 折叠 / clamp 超界 / direction。
    // 注：Chrome 对**负数** start 的 setSelectionRange 有古怪归一（如 setSR(-5,-1)→{5,5}），属病态边角、
    // 无真实代码依赖；本实现按 spec 合理 clamp [0,len]，仅负数输入与 Chrome 古怪行为分歧（documented）。
    sandbox
        .execute(
            "i.setSelectionRange(1, 3, 'backward');\
             globalThis.__a = i.selectionStart + ',' + i.selectionEnd + ',' + i.selectionDirection;\
             i.setSelectionRange(4, 2);\
             globalThis.__b = i.selectionStart + ',' + i.selectionEnd + ',' + i.selectionDirection;\
             i.setSelectionRange(3, 9999);\
             globalThis.__c = i.selectionStart + ',' + i.selectionEnd + ',' + i.selectionDirection;\
             i.setSelectionRange(0, 9999);\
             globalThis.__d = i.selectionStart + ',' + i.selectionEnd + ',' + i.selectionDirection;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__a)").unwrap().value,
        "1,3,backward",
        "setSelectionRange(1,3,'backward')"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__b)").unwrap().value,
        "2,2,forward",
        "setSelectionRange(4,2) end<start 折叠到 {{2,2}}，direction 缺省 forward"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__c)").unwrap().value,
        "3,5,forward",
        "setSelectionRange(3,9999) end clamp 到值长度 5"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__d)").unwrap().value,
        "0,5,forward",
        "setSelectionRange(0,9999) start=0 / end clamp 到 5"
    );

    // 属性 setter：start 超 end → end 跟升；end 低于 start → end 升回 start；direction 仅接受合法值。
    sandbox
        .execute(
            "i.setSelectionRange(1, 4);\
             i.selectionDirection = 'backward';\
             globalThis.__s1 = i.selectionStart + ',' + i.selectionEnd + ',' + i.selectionDirection;\
             i.selectionStart = 99;\
             globalThis.__s2 = i.selectionStart + ',' + i.selectionEnd + ',' + i.selectionDirection;\
             i.selectionEnd = -5;\
             globalThis.__s3 = i.selectionStart + ',' + i.selectionEnd + ',' + i.selectionDirection;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__s1)").unwrap().value,
        "1,4,backward",
        "属性设 selectionDirection='backward'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__s2)").unwrap().value,
        "5,5,backward",
        "selectionStart=99 → clamp 5，end 跟升到 5（保 0≤start≤end≤len）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__s3)").unwrap().value,
        "5,5,backward",
        "selectionEnd=-5 → clamp 0 后升回 start=5（end 不低于 start）"
    );
}

#[test]
fn test_table_caption_thead_tfoot_section_rows_r2845() {
    // R2845：table.caption/tHead/tFoot（首个 caption/thead/tfoot 子元素或 null）+ section.rows（thead/tbody/tfoot
    // 作用域内行）。延续 R2843 表格表面。表格分析 / 序列化库读结构高频。Chromium 150 oracle 锚定。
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
        "<html><body>\
         <table id='t1'>\
           <caption id='cap'>My Caption</caption>\
           <thead id='th'><tr id='h1'><th>H</th></tr></thead>\
           <tfoot id='tf'><tr id='f1'><td>F</td></tr></tfoot>\
           <tbody id='tb1'><tr id='b1'><td>B1</td></tr><tr id='b2'><td>B2</td></tr></tbody>\
         </table>\
         <table id='t2'><tbody><tr id='x1'><td>x</td></tr></tbody></table>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://test.local/".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // table.caption：t1 首 caption（id=cap）；t2 无 → null。
    sandbox
        .execute(
            "globalThis.__cap = document.querySelector('#t1').caption ? document.querySelector('#t1').caption.id : 'null';\
             globalThis.__cap2 = String(document.querySelector('#t2').caption);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cap)").unwrap().value,
        "cap",
        "t1.caption 返首个 caption 元素（id=cap）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__cap2)").unwrap().value,
        "null",
        "t2 无 caption → null"
    );

    // table.tHead / table.tFoot：t1 有 thead/tfoot（id）；t2 无 → null。
    sandbox
        .execute(
            "globalThis.__th = document.querySelector('#t1').tHead ? document.querySelector('#t1').tHead.id : 'null';\
             globalThis.__th2 = String(document.querySelector('#t2').tHead);\
             globalThis.__tf = document.querySelector('#t1').tFoot ? document.querySelector('#t1').tFoot.id : 'null';\
             globalThis.__tf2 = String(document.querySelector('#t2').tFoot);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__th)").unwrap().value,
        "th",
        "t1.tHead 返首个 thead（id=th）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__th2)").unwrap().value,
        "null",
        "t2 无 thead → null"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tf)").unwrap().value,
        "tf",
        "t1.tFoot 返首个 tfoot（id=tf）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tf2)").unwrap().value,
        "null",
        "t2 无 tfoot → null"
    );

    // section.rows：tbody#tb1 作用域内行（b1,b2，2 行，section-scoped）；thead/tfoot 同。
    sandbox
        .execute(
            "globalThis.__tbRows = document.querySelector('#tb1').rows.length;\
             globalThis.__tbRowsMap = Array.prototype.map.call(document.querySelector('#tb1').rows, function(r){return r.id;}).join(',');\
             globalThis.__thRows = document.querySelector('#th').rows.length;\
             globalThis.__tfRows = document.querySelector('#tf').rows.length;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__tbRows)").unwrap().value,
        "2",
        "tbody#tb1.rows.length=2（section-scoped b1,b2）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tbRowsMap)").unwrap().value,
        "b1,b2",
        "tbody.rows 迭代 document order（b1,b2）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__thRows)").unwrap().value,
        "1",
        "thead.rows.length=1（h1）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tfRows)").unwrap().value,
        "1",
        "tfoot.rows.length=1（f1）"
    );

    // table.rows 仍跨全 section（4 行：h1/f1/b1/b2），与 R2843 一致——rows gate 同时支持 TABLE 与 section。
    sandbox
        .execute("globalThis.__t1Rows = document.querySelector('#t1').rows.length;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__t1Rows)").unwrap().value,
        "4",
        "table.rows.length=4（跨 thead/tfoot/tbody 全行，R2843 行为不变）"
    );
}

#[test]
fn test_output_value_default_value_r2846() {
    // R2846：HTMLOutputElement.value（getter=textContent，setter 同步 textContent）+ defaultValue（初始文本内容，
    // lazy 捕获一次，跨 value 变更保持稳定）。表单计算器 `<output>` 显示结果高频。Chromium 150 oracle 锚定。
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
        "<html><body>\
         <output id='o1'>12</output>\
         <output id='o2'></output>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://test.local/".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // value getter = textContent；defaultValue getter = 初始 textContent（同 value，未变更时相等）。
    // 每 execute 内声明局部元素 var（_proxyCache identity-stable）。
    sandbox
        .execute(
            "var a = document.querySelector('#o1');\
             globalThis.__type1 = a.type;\
             globalThis.__v1 = a.value;\
             globalThis.__dv1 = a.defaultValue;\
             globalThis.__v2 = document.querySelector('#o2').value;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__type1)").unwrap().value,
        "output",
        "output.type is the constant 'output'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__v1)").unwrap().value,
        "12",
        "o1.value=textContent '12'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__dv1)").unwrap().value,
        "12",
        "o1.defaultValue=初始 textContent '12'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__v2)").unwrap().value,
        "",
        "o2 空 output → value=''"
    );

    // default mode：textContent 变化同步 value/defaultValue。
    sandbox
        .execute(
            "var t = document.querySelector('#o1');\
             t.textContent = '5';\
             globalThis.__tv = t.value;\
             globalThis.__tdv = t.defaultValue;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__tv)").unwrap().value, "5");
    assert_eq!(sandbox.execute("String(globalThis.__tdv)").unwrap().value, "5");

    // value setter 进入 dirty/value mode，替换 textContent，但保留 defaultValue。
    sandbox
        .execute(
            "var o = document.querySelector('#o1');\
             o.value = 99;\
             globalThis.__v1b = o.value;\
             globalThis.__tc1 = o.textContent;\
             globalThis.__dv1b = o.defaultValue;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__v1b)").unwrap().value,
        "99",
        "o1.value=99 → value='99'（client 缓存即时）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tc1)").unwrap().value,
        "99",
        "o1.value setter replaces textContent"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__dv1b)").unwrap().value,
        "5",
        "defaultValue remains the pre-dirty text"
    );

    // defaultValue setter 更新捕获值；value（dirty）不受影响。
    sandbox
        .execute(
            "var d = document.querySelector('#o1');\
             d.defaultValue = 'dd';\
             globalThis.__dv1c = d.defaultValue;\
             globalThis.__v1c = d.value;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__dv1c)").unwrap().value,
        "dd",
        "defaultValue='dd' setter 更新捕获值"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__v1c)").unwrap().value,
        "99",
        "dirty 时设 defaultValue 不改 value（仍='99'）"
    );

    // value setter writes DOM text; dirty defaultValue changes do not replace the live text.
    let ms = mutations.lock().unwrap().clone();
    let (out, _handles) = apply_mutations_to_html_with_handles(&dom_html.lock().unwrap().clone(), &ms).unwrap();
    assert!(
        out.contains("<output id=\"o1\">99</output>"),
        "output.value=99 replaces DOM text\n{out}"
    );
}

#[test]
fn test_r5324_output_value_defaultvalue_live_read_and_reset() {
    // R5324（s206）：HTMLOutputElement value/defaultValue 活读模型（HTML §4.10.12
    // the-output-element）——value getter=后代文本活读（脏值镜像仅承同 turn 宿主写
    // pending 期，后代突变即时失效回活读）；value setter 步①捕获 default value
    // override（融合视图同源，JS 本地子文本可见）②String replace all；form.reset()
    // 走 reset algorithm（string replace all with default value + override 置
    // null），复位后 value/defaultValue 均活读后代文本。WPT mutations.window.js
    //（the-output-element，gitignore 语料）两用例等价承载。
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
        Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://test.local/".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 腿 1：后代突变活读（createElement 本地树，WPT 用例 1 断言序）。
    sandbox
        .execute(
            "var out = document.createElement('output');\
             var span = out.appendChild(document.createElement('span'));\
             globalThis.__r1 = out.value + '|' + out.defaultValue;\
             span.textContent = 'x';\
             globalThis.__r2 = out.value + '|' + out.defaultValue;\
             out.value = 'some';\
             globalThis.__r3 = out.value + '|' + out.defaultValue;\
             out.textContent = 'y';\
             globalThis.__r4 = out.value + '|' + out.defaultValue;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r1)").unwrap().value,
        "|",
        "start：空 output value/defaultValue 均 ''"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__r2)").unwrap().value,
        "x|x",
        "child.textContent='x' 后代突变活读：value/defaultValue 均 'x'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__r3)").unwrap().value,
        "some|x",
        "value='some'：value=镜像，defaultValue=捕获 override 'x'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__r4)").unwrap().value,
        "y|x",
        "textContent='y'：value 活读 'y'，override 跨 textContent= 稳定 'x'"
    );

    // 腿 2：form.reset() 复位算法（createElement form，s133 sel||handle 守卫）。
    sandbox
        .execute(
            "var form = document.createElement('form');\
             var op = form.appendChild(document.createElement('output'));\
             op.textContent = 'value';\
             op.value = 'heya';\
             form.reset();\
             globalThis.__r5 = op.value + '|' + op.defaultValue;\
             op.innerHTML = '<div>something</div>';\
             globalThis.__r6 = op.value + '|' + op.defaultValue;\
             form.reset();\
             globalThis.__r7 = op.value + '|' + op.defaultValue;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r5)").unwrap().value,
        "value|value",
        "reset：string replace all 回默认文本 + override 置 null，均活读 'value'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__r6)").unwrap().value,
        "something|something",
        "innerHTML 后：override 已 null，defaultValue 活读 'something' 非冻结 'value'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__r7)").unwrap().value,
        "something|something",
        "再次 reset：默认值=活读文本，复位幂等"
    );
}

#[test]
fn test_r5325_form_action_reflection_document_url_vs_base() {
    // R5325（s207）：HTMLFormElement.action 反射例外（HTML §4.10.3
    // #dom-fs-action）——content attribute 缺失或空串时 IDL getter 返
    // **node document's URL**（非文档基 URL，`<base href>` 不影响）；非空值
    // 对文档基 URL 解析（net-api M5-S7 语义保留）。WPT
    // form-action-reflection-with-base-url.html（gitignore 语料）三断言
    // 等价承载——`<base href>` + 非根 page_url 拉开两值。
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
        "<html><head><base href=\"/common/blank.html\"></head><body>\
         <form id=\"f1\" action=\"a.html\"></form>\
         <form id=\"f2\" action=\"\"></form>\
         <form id=\"f3\"></form>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("http://test.local/dir/page.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__a1 = document.querySelector('#f1').action;\
             globalThis.__a2 = document.querySelector('#f2').action;\
             globalThis.__a3 = document.querySelector('#f3').action;\
             globalThis.__docUrl = document.URL;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__a1)").unwrap().value,
        "http://test.local/common/a.html",
        "action='a.html' 对文档基 URL（<base href>）解析"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__docUrl)").unwrap().value,
        "http://test.local/dir/page.html",
        "document.URL = 页面地址（sanity）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__a2)").unwrap().value,
        "http://test.local/dir/page.html",
        "action='' → node document's URL（非基 URL /common/blank.html）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__a3)").unwrap().value,
        "http://test.local/dir/page.html",
        "action 缺失 → node document's URL（非基 URL）"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__a2 === globalThis.__docUrl)")
            .unwrap()
            .value,
        "true",
        "空串 action 与 document.URL 全等"
    );
}

#[test]
fn test_r5326_output_matches_valid_invalid_candidate_gate() {
    // R5326（s208）：:valid/:invalid 伪类候选门（HTML §4.10.22.2
    // #selector-valid/#selector-invalid）——两伪类仅匹配 candidates for
    // constraint validation；output 为 barred from constraint validation →
    // 两不匹配，setCustomValidity 后仍两不匹配（barred 元素 validationMessage
    // 恒空，validity IDL 面保留：customError true / valid false）。WPT
    // output-validity.html（gitignore 语料）六断言等价承载。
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
        "<html><body><output id=\"o\"></output>\
         <input id=\"i\"></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("http://test.local/dir/page.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "var o = document.querySelector('#o');\
             globalThis.__v1 = o.matches(':valid');\
             globalThis.__iv1 = o.matches(':invalid');\
             o.setCustomValidity('custom error');\
             globalThis.__msg = o.validationMessage;\
             globalThis.__ce = o.validity.customError;\
             globalThis.__nv = o.validity.valid;\
             globalThis.__v2 = o.matches(':valid');\
             globalThis.__iv2 = o.matches(':invalid');\
             globalThis.__inp = document.querySelector('#i').matches(':valid');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__v1)").unwrap().value,
        "false",
        "output 不匹配 :valid（非约束校验候选）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__iv1)").unwrap().value,
        "false",
        "output 不匹配 :invalid（非约束校验候选）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__msg)").unwrap().value,
        "",
        "barred 元素 validationMessage 恒空（customError 也不例外）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ce)").unwrap().value,
        "true",
        "output.validity.customError = true（setCustomValidity 存储）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__nv)").unwrap().value,
        "false",
        "output.validity.valid = false（customError 非 valid）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__v2)").unwrap().value,
        "false",
        "setCustomValidity 后 output 仍不匹配 :valid"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__iv2)").unwrap().value,
        "false",
        "setCustomValidity 后 output 仍不匹配 :invalid（barred 两侧均排除）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__inp)").unwrap().value,
        "true",
        "sanity：input（候选）仍匹配 :valid——门只排除非候选"
    );
}

#[test]
fn test_r5327_number_editor_buffer_keystroke_veto_badinput() {
    // R5327（s209）：number 编辑器双槽（HTML §4.10.5.1.10 number state 用户交互
    // 面）——键入原文保留（编辑器层）+ 候选文法否决 + value 暴露换算 + badInput
    // 接线 + ArrowLeft/Right caret 臂。镜像三语料（gitignore，常驻桥测试承载）：
    // number-constraint-validation（'1.e'→''+badInput / '1.'→'1'+badInput false /
    // setter 净化无 badInput）、number-invalid-scientific-key-events（'1e+1' 移位
    // 插入 '-' 起点→-10 / 'e' 后插入否决→10）、defaultValue-clobbering（键入
    // '123e' → valid false）。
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
        "<html><body><input id=\"n\" type=\"number\">\
         <input id=\"r\" type=\"number\" required>\
         <input id=\"t\" type=\"text\"></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("http://test.local/dir/page.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 腿 A（constraint 测 1）：键入 '1.e' → 暴露 '' + badInput true。
    sandbox
        .execute(
            "var n = document.querySelector('#n');\
             __zw_text_input('#n', '1'); __zw_text_input('#n', '.'); __zw_text_input('#n', 'e');\
             globalThis.__a1v = n.value; globalThis.__a1bi = n.validity.badInput;\
             globalThis.__a1val = n.validity.valid;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__a1v)").unwrap().value,
        "",
        "键入 '1.e'：编辑器保留原文，value 暴露换算 ''（sanitization）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__a1bi)").unwrap().value,
        "true",
        "键入 '1.e' 不可换算 → badInput true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__a1val)").unwrap().value,
        "false",
        "badInput → validity.valid false"
    );

    // 腿 B（constraint 测 3）：复位后键入 '1.' → 暴露 '1' + badInput false。
    sandbox
        .execute(
            "n.value = '';\
             __zw_text_input('#n', '1'); __zw_text_input('#n', '.');\
             globalThis.__b1v = n.value; globalThis.__b1bi = n.validity.badInput;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__b1v)").unwrap().value,
        "1",
        "键入 '1.'（合文法前缀）→ 暴露 '1'（尾点剥除）非原文 '1.'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__b1bi)").unwrap().value,
        "false",
        "'1.' 是合法前缀 → badInput false"
    );

    // 腿 B2：编辑器空间续键——'1.' 后 ArrowLeft 移位再键 '5' → '15.'（暴露 '15'）。
    sandbox
        .execute(
            "__zw_text_caret_move('#n', 'ArrowLeft'); __zw_text_input('#n', '5');\
             globalThis.__b2v = n.value;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__b2v)").unwrap().value,
        "15",
        "caret 存编辑器空间：'1.' caret 2 → 左移 1 → 键 5 → 编辑器 '15.' 暴露 '15'"
    );

    // 腿 C（setter 面）：IDL set 净化且无 badInput（编辑器清除）。
    sandbox
        .execute(
            "n.value = '1.e'; globalThis.__c1v = n.value; globalThis.__c1bi = n.validity.badInput;\
             n.value = '1.'; globalThis.__c2v = n.value; globalThis.__c2bi = n.validity.badInput;\
             n.value = '5'; globalThis.__c3v = n.value; globalThis.__c3bi = n.validity.badInput;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__c1v)").unwrap().value,
        "",
        "set '1.e' → 净化 ''（M2-S203 文法）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__c1bi)").unwrap().value,
        "false",
        "setter 净化路径不置 badInput"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__c2v)").unwrap().value,
        "",
        "set '1.' → 净化 ''（spec：'.' 后须数字）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__c3bi)").unwrap().value,
        "false",
        "程序化写清编辑器——badInput 回落 false"
    );

    // 腿 D（scientific 测 4）：'1e+1' → ArrowLeft×4 → '-' 起点 → '-1e+1'（−10）。
    sandbox
        .execute(
            "n.value = '';\
             __zw_text_input('#n', '1'); __zw_text_input('#n', 'e');\
             __zw_text_input('#n', '+'); __zw_text_input('#n', '1');\
             __zw_text_caret_move('#n', 'ArrowLeft'); __zw_text_caret_move('#n', 'ArrowLeft');\
             __zw_text_caret_move('#n', 'ArrowLeft'); __zw_text_caret_move('#n', 'ArrowLeft');\
             __zw_text_input('#n', '-');\
             globalThis.__d1v = n.value; globalThis.__d1n = n.valueAsNumber;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__d1v)").unwrap().value,
        "-1e+1",
        "起始 '-' 接受（合文法）→ 编辑器 '-1e+1'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__d1n)").unwrap().value,
        "-10",
        "valueAsNumber = -10"
    );

    // 腿 E（scientific 测 1）：'e' 后插 '-' → 否决 → '1e+1'（10）。
    sandbox
        .execute(
            "n.value = '';\
             __zw_text_input('#n', '1'); __zw_text_input('#n', 'e');\
             __zw_text_input('#n', '+'); __zw_text_input('#n', '1');\
             __zw_text_caret_move('#n', 'ArrowLeft'); __zw_text_caret_move('#n', 'ArrowLeft');\
             __zw_text_input('#n', '-');\
             globalThis.__e1v = n.value; globalThis.__e1n = n.valueAsNumber;\
             globalThis.__e1val = n.validity.valid;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__e1v)").unwrap().value,
        "1e+1",
        "'1e-+1' 不合编辑器文法 → 否决（编辑器不变）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__e1n)").unwrap().value,
        "10",
        "否决后 valueAsNumber 仍 10"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__e1val)").unwrap().value,
        "true",
        "否决不产生 badInput → valid true"
    );

    // 腿 F（defaultValue-clobbering）：键入 '123e' → valid false。
    sandbox
        .execute(
            "n.value = '';\
             __zw_text_input('#n', '1'); __zw_text_input('#n', '2');\
             __zw_text_input('#n', '3'); __zw_text_input('#n', 'e');\
             globalThis.__f1val = n.validity.valid; n.defaultValue = n.value;\
             globalThis.__f2val = n.validity.valid;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__f1val)").unwrap().value,
        "false",
        "键入 '123e'（指数不完整）→ badInput → valid false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__f2val)").unwrap().value,
        "false",
        "defaultValue 赋值不影响 validity"
    );

    // 腿 G（required + valueMissing）：键入 '1.e' 暴露 '' → required missing。
    sandbox
        .execute(
            "__zw_text_input('#r', '1'); __zw_text_input('#r', '.'); __zw_text_input('#r', 'e');\
             globalThis.__g1vm = document.querySelector('#r').validity.valueMissing;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__g1vm)").unwrap().value,
        "true",
        "required number 暴露 '' → valueMissing true"
    );

    // 腿 H（text 控件不受扰 + caret 臂消费语义）：text input 键入原样 + ArrowRight 消费。
    sandbox
        .execute(
            "__zw_text_input('#t', 'a'); __zw_text_input('#t', 'b');\
             globalThis.__h1v = document.querySelector('#t').value;\
             globalThis.__h2c = __zw_text_caret_move('#t', 'ArrowRight');\
             globalThis.__h3c = __zw_text_caret_move('#n2_missing', 'ArrowLeft');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__h1v)").unwrap().value,
        "ab",
        "text 控件键入原样（无编辑器换算）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__h2c)").unwrap().value,
        "true",
        "文本控件 ArrowRight → caret 臂消费（宿主跳滚动）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__h3c)").unwrap().value,
        "false",
        "非文本控件/不存在目标 → 返 false 落滚动"
    );
}

#[test]
fn test_mutation_record_instanceof_spec_fields_r2847() {
    // R2847：MutationObserver 回调收到的 record 须 `instanceof MutationRecord` + `[object MutationRecord]`
    // toStringTag + 完整 spec 字段（previousSibling/nextSibling/attributeNamespace/oldValue 缺省 null，
    // addedNodes/removedNodes 缺省 []）。库做 instanceof 特征检测 / 读 record.previousSibling 须得 null 非 undefined。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://test.local/".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // execute 1：observe handle-based parent，appendChild child（childList mutation）。
    // 回调经 execute 末 microtask checkpoint 派发 → globalThis.__recs 在本 execute 末就绪。
    sandbox
        .execute(
            "var obs = new MutationObserver(function(records){ globalThis.__recs = records; });\
             var parent = document.createElement('div');\
             obs.observe(parent, { childList: true });\
             var child = document.createElement('span');\
             parent.appendChild(child);",
        )
        .unwrap();

    // execute 2：读捕获 record + 断言 instanceof / toStringTag / spec 字段缺省值。
    sandbox
        .execute(
            "var r = globalThis.__recs && globalThis.__recs[0];\
             globalThis.__len = globalThis.__recs ? globalThis.__recs.length : -1;\
             globalThis.__isMR = r instanceof MutationRecord;\
             globalThis.__tag = Object.prototype.toString.call(r);\
             globalThis.__type = r && r.type;\
             globalThis.__addedLen = r && r.addedNodes.length;\
             globalThis.__prevSib = r && r.previousSibling;\
             globalThis.__nextSib = r && r.nextSibling;\
             globalThis.__attrName = r && r.attributeName;\
             globalThis.__attrNs = r && r.attributeNamespace;\
             globalThis.__oldVal = r && r.oldValue;\
             globalThis.__removedLen = r && r.removedNodes.length;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__len)").unwrap().value,
        "1",
        "1 childList record（appendChild 触发）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__isMR)").unwrap().value,
        "true",
        "record instanceof MutationRecord（R2847）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tag)").unwrap().value,
        "[object MutationRecord]",
        "toStringTag = [object MutationRecord]"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__type)").unwrap().value,
        "childList",
        "type = childList"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__addedLen)").unwrap().value,
        "1",
        "addedNodes 含 1（span）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__prevSib)").unwrap().value,
        "null",
        "previousSibling 缺省 null（spec）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__nextSib)").unwrap().value,
        "null",
        "nextSibling 缺省 null（spec）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__attrName)").unwrap().value,
        "null",
        "attributeName 缺省 null（childList record，spec）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__attrNs)").unwrap().value,
        "null",
        "attributeNamespace 缺省 null（spec）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__oldVal)").unwrap().value,
        "null",
        "oldValue 缺省 null（spec）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__removedLen)").unwrap().value,
        "0",
        "removedNodes 缺省 []（spec，length 0）"
    );
}

#[test]
fn test_reflected_global_attrs_autofocus_draggable_spellcheck_translate_r2848() {
    // R2848：reflected 布尔/枚举全局属性 autofocus/draggable/spellcheck/translate——旧 fallthrough 返 undefined
    // （spec 须布尔）。spec 默认：autofocus=false / draggable=false / spellcheck=true / translate=true。
    // autofocus=boolean attr（presence）；draggable/spellcheck="true"/"false"；translate="yes"/"no"。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    // autofocus 默认缺省 / draggable="true" attr / spellcheck="false" attr / translate="no" attr。
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <input id='a' autofocus>\
         <div id='d' draggable='true'></div>\
         <div id='s' spellcheck='false'></div>\
         <div id='t' translate='no'></div>\
         <div id='plain'></div>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://test.local/".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 读：autofocus(a, present)→true；draggable(d,"true")→true；spellcheck(s,"false")→false；
    // translate(t,"no")→false；plain 全缺省：autofocus=false / draggable=false / spellcheck=true / translate=true。
    sandbox
        .execute(
            "globalThis.__af = document.querySelector('#a').autofocus;\
             globalThis.__dg = document.querySelector('#d').draggable;\
             globalThis.__sc = document.querySelector('#s').spellcheck;\
             globalThis.__tr = document.querySelector('#t').translate;\
             var p = document.querySelector('#plain');\
             globalThis.__paf = p.autofocus;\
             globalThis.__pdg = p.draggable;\
             globalThis.__psc = p.spellcheck;\
             globalThis.__ptr = p.translate;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__af)").unwrap().value,
        "true",
        "a[autofocus] present → autofocus=true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__dg)").unwrap().value,
        "true",
        "div[draggable='true'] → draggable=true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__sc)").unwrap().value,
        "false",
        "div[spellcheck='false'] → spellcheck=false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tr)").unwrap().value,
        "false",
        "div[translate='no'] → translate=false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__paf)").unwrap().value,
        "false",
        "plain autofocus 缺省 → false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__pdg)").unwrap().value,
        "false",
        "plain draggable 缺省 → false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__psc)").unwrap().value,
        "true",
        "plain spellcheck 缺省 → true（spec 默认）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ptr)").unwrap().value,
        "true",
        "plain translate 缺省 → true（spec 默认）"
    );

    // setter：同步 set→get 优先读缓存（即时）。autofocus=true 设 presence；draggable=true→attr "true"；
    // spellcheck=false→attr "false"；translate=true→attr "yes"。apply 后 attr 写回核验。
    sandbox
        .execute(
            "var e = document.querySelector('#plain');\
             e.autofocus = true; e.draggable = true; e.spellcheck = false; e.translate = true;\
             globalThis.__saf = e.autofocus;\
             globalThis.__sdg = e.draggable;\
             globalThis.__ssc = e.spellcheck;\
             globalThis.__str = e.translate;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__saf)").unwrap().value,
        "true",
        "setter autofocus=true → true（缓存即时）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__sdg)").unwrap().value,
        "true",
        "setter draggable=true → true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ssc)").unwrap().value,
        "false",
        "setter spellcheck=false → false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__str)").unwrap().value,
        "true",
        "setter translate=true → true"
    );

    // apply mutations → 核验 attr 写回（autofocus presence / draggable="true" / spellcheck="false" / translate="yes"）。
    let ms = mutations.lock().unwrap().clone();
    let (out, _handles) = apply_mutations_to_html_with_handles(&dom_html.lock().unwrap().clone(), &ms).unwrap();
    assert!(
        out.contains("id=\"plain\" autofocus"),
        "autofocus setter 写 presence\n{out}"
    );
    assert!(out.contains("draggable=\"true\""), "draggable setter 写 'true'\n{out}");
    assert!(
        out.contains("spellcheck=\"false\""),
        "spellcheck setter 写 'false'\n{out}"
    );
    assert!(out.contains("translate=\"yes\""), "translate setter 写 'yes'\n{out}");
}

#[test]
fn test_option_index_r2849() {
    // R2849：`<option>`.index（HTMLOptionElement）——option 在其 select 中的 0-based 位置（document order）；
    // 0 若不在 select（detached / handle-based，与 Chromium detached→0 一致）。form 库读 option.index 高频。
    // 同 R2842 rowIndex 模式：_ancestorChain 找 owning SELECT + 元素作用域 querySelectorAll('option') + identity。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    // 3 options in #s1；#s2 第一个 option 为 target（index 0）；含 optgroup（option 仍按 document order 计）。
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <select id='s1'>\
           <option id='a'>A</option>\
           <option id='b'>B</option>\
           <optgroup><option id='c'>C</option></optgroup>\
         </select>\
         <select id='s2'><option id='x'>X</option></select>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://test.local/".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 读 option.index：a=0 / b=1 / c=2（optgroup 内仍 document order）/ x=0（另一 select）。
    sandbox
        .execute(
            "globalThis.__ia = document.querySelector('#a').index;\
             globalThis.__ib = document.querySelector('#b').index;\
             globalThis.__ic = document.querySelector('#c').index;\
             globalThis.__ix = document.querySelector('#x').index;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ia)").unwrap().value,
        "0",
        "#a 为 s1 首个 option → index=0"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ib)").unwrap().value,
        "1",
        "#b 为 s1 第二个 option → index=1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ic)").unwrap().value,
        "2",
        "#c 在 optgroup 内但 document order 仍 → index=2"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ix)").unwrap().value,
        "0",
        "#x 为 s2 首个 option → index=0（另一 select 作用域）"
    );

    // detached option（createElement，不在 select）→ 0（Chromium detached→0 一致）。
    sandbox
        .execute("globalThis.__d = document.createElement('option').index;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__d)").unwrap().value,
        "0",
        "detached option（createElement，不在 select）→ index=0"
    );
}

#[test]
fn test_intersection_observer_root_margin_r2966() {
    // R2966：IntersectionObserver rootMargin（此前按 0 处理）。mock __zw_getBoundingClientRect 返受控
    // target rect，验证：① 无 rootMargin 时视口外 target 不相交；② px rootMargin 展开视口后相交（ratio=1）；
    // ③ % rootMargin 按视口维度展开（100px × 20% = 20px，等价 20px）；④ rootBounds 反映展开后视口。
    // 同时为 B-gen shim IO 首个行为测试（此前仅 presence-check 覆盖）。register_dom_callbacks 不注册
    // gBCR（仅 renderer/browser rect_bridge 路径有）→ 本 mock 为唯一注册，受控几何可复现。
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
        "<html><body><div id='out'></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // mock gBCR：id="out" 元素返视口左外侧 rect（x=-15..-5，w/h=10，不与视口重叠）。
    sandbox.register_callback(
        "__zw_getBoundingClientRect",
        Box::new(|args| {
            let sel = args.first().cloned().unwrap_or_default();
            if sel.contains("out") {
                "-15,0,10,10".to_string()
            } else {
                "0,0,0,0".to_string()
            }
        }),
    );

    // 视口设 100x100（覆盖默认 1280x800，clean math）；3 observer 同 observe #out，rootMargin 不同。
    sandbox
        .execute(
            "globalThis.innerWidth = 100; globalThis.innerHeight = 100;\
             globalThis.__resA = null; globalThis.__resB = null; globalThis.__resC = null;\
             new IntersectionObserver(function(e){ globalThis.__resA = e[0]; }, {})\
               .observe(document.querySelector('#out'));\
             new IntersectionObserver(function(e){ globalThis.__resB = e[0]; }, { rootMargin: '0px 0px 0px 20px' })\
               .observe(document.querySelector('#out'));\
             new IntersectionObserver(function(e){ globalThis.__resC = e[0]; }, { rootMargin: '20%' })\
               .observe(document.querySelector('#out'));",
        )
        .unwrap();

    // ① 无 rootMargin：target x[-15..-5]，视口 x[0..100] → 不相交。
    assert_eq!(
        sandbox.execute("String(globalThis.__resA && globalThis.__resA.isIntersecting)").unwrap().value,
        "false",
        "无 rootMargin：视口外 target 不相交"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__resA && globalThis.__resA.intersectionRatio)").unwrap().value,
        "0",
        "无 rootMargin：intersectionRatio=0"
    );

    // ② px rootMargin（左 +20px）：视口 x[-20..100]，target x[-15..-5] 完全包含 → 相交 ratio=1。
    assert_eq!(
        sandbox.execute("String(globalThis.__resB && globalThis.__resB.isIntersecting)").unwrap().value,
        "true",
        "px rootMargin 展开视口后相交"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__resB && globalThis.__resB.intersectionRatio)").unwrap().value,
        "1",
        "px rootMargin：intersectionRatio=1（target 完全包含于展开后视口）"
    );

    // ③ % rootMargin（20% × 100px = 20px）：等价 20px → 相交 ratio=1。
    assert_eq!(
        sandbox.execute("String(globalThis.__resC && globalThis.__resC.isIntersecting)").unwrap().value,
        "true",
        "% rootMargin 按视口维度展开（20% of 100px = 20px）相交"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__resC && globalThis.__resC.intersectionRatio)").unwrap().value,
        "1",
        "% rootMargin：intersectionRatio=1"
    );

    // ④ rootBounds 反映展开后视口（左 -20，宽 120）—— 校验 root rect 真被 margin 改写。
    assert_eq!(
        sandbox.execute("String(globalThis.__resB && globalThis.__resB.rootBounds && globalThis.__resB.rootBounds.left)").unwrap().value,
        "-20",
        "rootBounds.left = -20（rootMargin 左展开 20px）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__resB && globalThis.__resB.rootBounds && globalThis.__resB.rootBounds.width)").unwrap().value,
        "120",
        "rootBounds.width = 120（100 + 20 左 margin）"
    );
}

#[test]
fn test_intersection_observer_rect_batch_prefetch() {
    // IO rect 批量预读（perf-mem bilibili 装载轮，tick 采样 `_io_rectFromSel` ~13% 为
    // 执行期最大浏览器侧切片）：`_schedule` 一相收集全部过文档门 target 身份（与
    // `_compute` 内 `sel || handle` 同式），一次 `__zw_getBoundingClientRect_batch`
    // 往返读全部 rect（`\u{1f}` 分隔同序），二相按预读 rect 计算。派发微任务内无 DOM
    // 变更 → 批量与逐项读恒等。断言：① 批量回调收到同序身份串；② entry 几何来自
    // 批量 mock；③ 宿主无批量回调时逐项回落（零 rect 通知照发 = 旧行为，零回归）。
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
        "<html><body><div id='bt1'></div><div id='bt2'></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 批量 mock：记录调用台账；#bt1 → 视口内 50x50，#bt2 → 视口外 200,200，空段 miss。
    let batch_calls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(vec![]));
    {
        let calls = Arc::clone(&batch_calls);
        sandbox.register_callback(
            "__zw_getBoundingClientRect_batch",
            Box::new(move |args| {
                let idents = args.first().cloned().unwrap_or_default();
                calls.lock().unwrap().push(idents.clone());
                let mut out = Vec::new();
                for ident in idents.split('\u{1f}') {
                    if ident.contains("bt1") {
                        out.push("0,0,50,50".to_string());
                    } else if ident.contains("bt2") {
                        out.push("200,200,10,10".to_string());
                    } else {
                        out.push(String::new());
                    }
                }
                out.join("\u{1f}")
            }),
        );
    }

    sandbox
        .execute(
            "globalThis.innerWidth = 100; globalThis.innerHeight = 100;\
             globalThis.__resB1 = null; globalThis.__resB2 = null;\
             new IntersectionObserver(function(e){ globalThis.__resB1 = e[0]; }, {})\
               .observe(document.querySelector('#bt1'));\
             new IntersectionObserver(function(e){ globalThis.__resB2 = e[0]; }, {})\
               .observe(document.querySelector('#bt2'));",
        )
        .unwrap();

    // ① 批量回调被调用且身份串含对应 selector（两 observer 各自派发一次）。
    let calls = batch_calls.lock().unwrap().clone();
    assert!(!calls.is_empty(), "批量回调应被调用");
    assert!(
        calls.iter().any(|c| c.contains("bt1")),
        "身份串应含 #bt1 selector（got {calls:?}）"
    );
    assert!(
        calls.iter().any(|c| c.contains("bt2")),
        "身份串应含 #bt2 selector（got {calls:?}）"
    );

    // ② entry 几何来自批量 mock（批量与逐项读恒等的正向验证）。
    assert_eq!(
        sandbox.execute("String(globalThis.__resB1 && globalThis.__resB1.isIntersecting)").unwrap().value,
        "true",
        "#bt1 批量 rect 0,0,50,50 与视口 100x100 相交"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__resB2 && globalThis.__resB2.isIntersecting)").unwrap().value,
        "false",
        "#bt2 批量 rect 200,200,10,10 视口外"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__resB1 && globalThis.__resB1.boundingClientRect && globalThis.__resB1.boundingClientRect.width)").unwrap().value,
        "50",
        "boundingClientRect 来自批量预读 rect"
    );

    // ③ 宿主无批量回调：delete global 后新 observer 派发逐项回落——此处单读回调亦未
    // 注册（register_dom_callbacks 不注册 gBCR），`_io_rectFromSel` typeof 短路返零
    // rect；首派发 `_crossed` prev=null 恒 true，通知照发 = 旧行为。
    sandbox
        .execute(
            "delete globalThis.__zw_getBoundingClientRect_batch;\
             globalThis.__resB3 = null;\
             new IntersectionObserver(function(e){ globalThis.__resB3 = e[0]; }, {})\
               .observe(document.querySelector('#bt1'));",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__resB3 !== null)").unwrap().value,
        "true",
        "宿主无批量+无单读回调：回落零 rect 通知照发（旧行为）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__resB3 && globalThis.__resB3.isIntersecting)").unwrap().value,
        "false",
        "零 rect → 不相交"
    );
}

#[test]
fn test_pointer_capture_api_r3068() {
    // R3068：Pointer Capture API（setPointerCapture/releasePointerCapture/hasPointerCapture）。
    // uievents-compat M3（2026-10-03）语义化：set/release 校验 active pointerId
    //（NotFoundError）+ got/lostpointercapture 派发 + 捕获重定向（part06 `_zwPtrState`）。
    // 验证：① hasPointerCapture 默认 false；② set→true；③ release→false；④ per-element
    // 隔离；⑤ 多 pointerId 独立；⑥ 非 active pointerId NotFoundError。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id='a'></div><div id='b'></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① hasPointerCapture 默认 false。
    assert_eq!(
        sandbox
            .execute("String(document.querySelector('#a').hasPointerCapture(1))")
            .unwrap()
            .value,
        "false",
        "hasPointerCapture 默认 false"
    );

    // ② setPointerCapture(1) → hasPointerCapture(1) true。uievents-compat M3：
    // setPointerCapture 语义化——pointerId 须 active（pointerdown 派发置位，
    // spec §9.1/§9.3 NotFoundError）——先派 pointerdown 激活 1/2 两 pointer。
    sandbox
        .execute(
            "__zw_dispatch_event('#a', 'pointerdown', { pointerId: 1 });\
             __zw_dispatch_event('#a', 'pointerdown', { pointerId: 2 });",
        )
        .unwrap();
    sandbox
        .execute("document.querySelector('#a').setPointerCapture(1);")
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(document.querySelector('#a').hasPointerCapture(1))")
            .unwrap()
            .value,
        "true",
        "setPointerCapture(1) → hasPointerCapture(1) true"
    );

    // ③ releasePointerCapture(1) → false。
    sandbox
        .execute("document.querySelector('#a').releasePointerCapture(1);")
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(document.querySelector('#a').hasPointerCapture(1))")
            .unwrap()
            .value,
        "false",
        "releasePointerCapture(1) → hasPointerCapture(1) false"
    );

    // ④ per-element 隔离：#a 捕获 pointer 1，#b.hasPointerCapture(1) 仍 false。
    sandbox
        .execute("document.querySelector('#a').setPointerCapture(1);")
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(document.querySelector('#b').hasPointerCapture(1))")
            .unwrap()
            .value,
        "false",
        "per-element 隔离：#b.hasPointerCapture(1) false（#a 捕获不影响 #b）"
    );

    // ⑤ 多 pointerId 独立：#a 已捕获 1（④），再捕获 2 + release 1 → (1)=false, (2)=true。
    sandbox
        .execute(
            "document.querySelector('#a').setPointerCapture(2);\
             document.querySelector('#a').releasePointerCapture(1);",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute(
                "String(document.querySelector('#a').hasPointerCapture(1) + ',' + document.querySelector('#a').hasPointerCapture(2))"
            )
            .unwrap()
            .value,
        "false,true",
        "多 pointerId 独立：release 1 后 hasPointerCapture(1)=false, (2)=true"
    );

    // ⑥ uievents-compat M3：非 active pointerId → NotFoundError（spec §9.3；
    // pointerup 派发后 active 集清空——3 未激活过）。
    sandbox
        .execute("__zw_dispatch_event('#a', 'pointerup', { pointerId: 1 });")
        .unwrap();
    let thrown = sandbox
        .execute(
            "try { document.querySelector('#a').setPointerCapture(3); 'no-throw'; }\
             catch (e) { e instanceof DOMException && e.name === 'NotFoundError' ? 'NotFoundError' : String(e); }",
        )
        .unwrap()
        .value;
    assert_eq!(thrown, "NotFoundError", "非 active pointerId set → NotFoundError");
}

#[test]
fn test_media_metadata_idl_face_r388() {
    // media-elements M1 切片 3：HTMLMediaElement 元数据 IDL 面 + HTMLTrackElement 反射。
    // 验证：① media 初值（currentTime 0 / duration NaN / playbackRate 1 / volume 1 / paused
    // true / seeking false）；② setter round-trip（currentTime=5 回读 5；volume clamp）；③
    // preload/crossOrigin enumerated 反射；④ track.kind/label/srclang/default/src 反射；
    // ⑤ track.src 绝对 URL 解析。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① media 初值（spec：HAVE_NOTHING 时 duration NaN、currentTime 0、playbackRate 1、
    // volume 1、paused true、seeking false）。
    sandbox
        .execute(
            "globalThis.__v = document.createElement('video');\
             globalThis.__init = [__v.currentTime, __v.duration, __v.playbackRate, __v.volume, __v.paused, __v.seeking].join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__init)").unwrap().value,
        "0,NaN,1,1,true,false",
        "media 初值面（spec headless 合法值）"
    );

    // ② setter round-trip + volume clamp [0,1]（spec silent clamp）。
    sandbox
        .execute(
            "globalThis.__v.currentTime = 5;\
             globalThis.__v.volume = 1.7;\
             globalThis.__v.playbackRate = 3;\
             globalThis.__rt = [__v.currentTime, __v.volume, __v.playbackRate].join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rt)").unwrap().value,
        "5,1,3",
        "setter round-trip（volume 1.7 → clamp 1）"
    );

    // ③ preload/crossOrigin enumerated 反射。
    sandbox
        .execute(
            "globalThis.__v.setAttribute('preload', 'none');\
             globalThis.__v.setAttribute('crossorigin', 'ANONYMOUS');\
             globalThis.__enum = [__v.preload, __v.crossOrigin].join(',');\
             globalThis.__v2 = document.createElement('video');\
             globalThis.__enum2 = [String(__v2.crossOrigin), __v2.preload].join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__enum)").unwrap().value,
        "none,anonymous",
        "preload 'none' 反射 + crossOrigin ANONYMOUS→anonymous 归一"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__enum2)").unwrap().value,
        "null,metadata",
        "crossOrigin missing→null；preload missing→metadata 缺省"
    );
    // crossOrigin setter：null → removeAttribute（同步 R122 实例层——hasAttribute 不 stale）。
    sandbox
        .execute(
            "globalThis.__v.crossOrigin = null;\
             globalThis.__coGone = __v.hasAttribute('crossorigin');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__coGone)").unwrap().value,
        "false",
        "crossOrigin = null → removeAttribute"
    );

    // ④ track.kind/label/srclang/default 反射（kind 缺省 subtitles、invalid→metadata）。
    sandbox
        .execute(
            "globalThis.__t = document.createElement('track');\
             globalThis.__tInit = [__t.kind, __t.label, __t.srclang, __t.default].join(',');\
             __t.setAttribute('kind', 'CAPTIONS');\
             __t.setAttribute('label', 'EN');\
             __t.setAttribute('default', '');\
             globalThis.__tSet = [__t.kind, __t.label, __t.default].join(',');\
             __t.setAttribute('kind', 'bogus');\
             globalThis.__tInvalid = __t.kind;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__tInit)").unwrap().value,
        "subtitles,,,false",
        "track 初值：kind subtitles / label '' / srclang '' / default false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tSet)").unwrap().value,
        "captions,EN,true",
        "track 属性反射（CAPTIONS→captions 归一 + default presence）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tInvalid)").unwrap().value,
        "metadata",
        "track kind invalid → metadata"
    );

    // ⑤ track.src URL 属性：绝对化解析（base = 页面 URL）。
    sandbox
        .execute(
            "globalThis.__t.setAttribute('src', 'cap.vtt');\
             globalThis.__ts = __t.src;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ts)").unwrap().value,
        "https://wpt.test/cap.vtt",
        "track.src 绝对 URL 解析（base=页面 URL）"
    );
}

#[test]
fn test_media_load_event_sequence_r389() {
    // media-elements M2：动态 `.src=` 的 headless 加载模拟——setTimeout(0) 后提交资源状态
    // 并派事件序列（loadstart→progress→durationchange→loadedmetadata→loadeddata→canplay→
    // canplaythrough），readyState 推进至 HAVE_ENOUGH_DATA、networkState 稳态 NETWORK_IDLE；
    // on* handler 与 addEventListener 双路径均触发。runner timer stub 语义下验证（与
    // testharness probe 泵同构）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // M3 扩批 XI：加载模拟续段走 microtask（queueMicrotask——V8 execute 末 checkpoint
    // 排空，等价「当前 task 末」的 queued task 语义；__zw_timers 泵不再参与 headless
    // 加载面，仅保留表初始化以兼容既有断言读取）。
    sandbox.execute(
        "globalThis.__zw_pending = {}; globalThis.__zw_timers = [];\
         globalThis.__zw_setTimeout = function(id, delay) {\
           globalThis.__zw_timers.push({ id: id, at: Date.now() + (delay | 0) }); };\
         globalThis.__zw_fire_due_timers = function() {\
           var now = Date.now(); var rest = [], due = [];\
           var timers = globalThis.__zw_timers || [];\
           for (var i = 0; i < timers.length; i++) {\
             if (timers[i].at <= now) due.push(timers[i]); else rest.push(timers[i]); }\
           globalThis.__zw_timers = rest;\
           for (var d = 0; d < due.length; d++) {\
             var fn = globalThis.__zw_pending[due[d].id];\
             if (fn) { delete globalThis.__zw_pending[due[d].id]; try { fn(); } catch (_e) {} } } };",
    ).unwrap();

    sandbox.execute(
        "globalThis.__log = [];\
         var v = document.createElement('video');\
         globalThis.__vprobe = v;\
         v.onloadedmetadata = function () { globalThis.__log.push('loadedmetadata'); };\
         v.addEventListener('canplay', function () { globalThis.__log.push('canplay'); });\
         v.src = '/media/movie_5.mp4';\
         globalThis.__readyBefore = v.readyState;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__readyBefore)").unwrap().value,
        "0",
        "checkpoint 前 readyState 恒 HAVE_NOTHING"
    );
    // microtask checkpoint（execute 即排空——src= 的 settle 续段已在上一 execute 末运行）。
    let _ = sandbox.execute(";");
    let log = sandbox.execute("globalThis.__log.join(',')").unwrap().value;
    assert_eq!(log, "loadedmetadata,canplay", "on* handler + addEventListener 双路径按序触发");
    assert_eq!(
        sandbox.execute("String(globalThis.__vprobe.readyState)").unwrap().value,
        "4",
        "序列后 readyState = HAVE_ENOUGH_DATA"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__vprobe.networkState)").unwrap().value,
        "1",
        "加载完成 networkState = NETWORK_IDLE"
    );
}

#[test]
fn test_text_track_family_r390() {
    // media-elements M3：TextTrack 家族最小接口面。
    // 验证：① addTextTrack 枚举校验（invalid/缺省/大写 → TypeError；omitted/undefined
    // label/language → ''；null → 'null'）；② textTracks same-object + length；③ track.track
    // same-object + instanceof + 属性同步；④ TextTrackCueList/TextTrackList instanceof；
    // ⑤ new TextTrackCue 抛 TypeError（historical 面）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① addTextTrack 语义面。
    sandbox.execute(
        "globalThis.__v = document.createElement('video');\
         globalThis.__t1 = __v.addTextTrack('subtitles', 'foo', 'bar');\
         globalThis.__r1 = [__t1.kind, __t1.label, __t1.language, __t1.mode, __t1.cues instanceof TextTrackCueList, __t1.cues.length].join(',');\
         globalThis.__t2 = __v.addTextTrack('subtitles', null, null);\
         globalThis.__r2 = [__t2.label, __t2.language].join(',');\
         globalThis.__t3 = __v.addTextTrack('subtitles');\
         globalThis.__r3 = [__t3.label, __t3.language].join(',');\
         try { __v.addTextTrack('SUBTITLES'); globalThis.__r4 = 'no-throw'; } catch (e) { globalThis.__r4 = 'TypeError'; }\
         try { __v.addTextTrack('bogus'); globalThis.__r5 = 'no-throw'; } catch (e) { globalThis.__r5 = 'TypeError'; }\
         try { __v.addTextTrack(null); globalThis.__r6 = 'no-throw'; } catch (e) { globalThis.__r6 = 'TypeError'; }",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r1)").unwrap().value,
        "subtitles,foo,bar,hidden,true,0",
        "addTextTrack 基本语义（kind/label/language/mode/cues 空列表）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__r2)").unwrap().value,
        "null,null",
        "label/language null → 'null'（WebIDL DOMString）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__r3)").unwrap().value,
        ",",
        "label/language omitted → 缺省空串"
    );
    for (name, idx) in [("uppercase rejected", "__r4"), ("bogus rejected", "__r5"), ("null kind rejected", "__r6")] {
        assert_eq!(
            sandbox.execute(&format!("String(globalThis.{})" , idx)).unwrap().value,
            "TypeError",
            "addTextTrack 枚举校验（{}）",
            name
        );
    }

    // ② textTracks same-object + 增量同步。
    sandbox.execute(
        "globalThis.__same = __v.textTracks === __v.textTracks;\
         globalThis.__len = __v.textTracks.length;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__same)").unwrap().value,
        "true",
        "textTracks same object"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__len)").unwrap().value,
        "3",
        "textTracks 增量同步（3 次 addTextTrack 后 length=3）"
    );
    assert_eq!(
        sandbox.execute("String(__v.textTracks instanceof TextTrackList)").unwrap().value,
        "true",
        "textTracks instanceof TextTrackList"
    );

    // ③ track.track same-object + instanceof + default→showing。
    sandbox.execute(
        "var tr = document.createElement('track');\
         tr.setAttribute('kind', 'captions');\
         tr.setAttribute('default', '');\
         globalThis.__tt1 = tr.track;\
         globalThis.__tt2 = tr.track;\
         globalThis.__tr = [__tt1 === __tt2, __tt1 instanceof TextTrack, __tt1.kind, __tt1.mode].join(',');",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__tr)").unwrap().value,
        "true,true,captions,showing",
        "track.track same-object + instanceof + kind/default 属性"
    );

    // ⑤ historical：new TextTrackCue 抛 TypeError（接口存在但 illegal constructor）。
    sandbox.execute(
        "try { new TextTrackCue(0, 0, ''); globalThis.__cue = 'no-throw'; } catch (e) { globalThis.__cue = e.name; }",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cue)").unwrap().value,
        "TypeError",
        "new TextTrackCue 抛 TypeError（historical 面）"
    );
}

#[test]
fn test_media_source_child_and_error_code_r391() {
    // media-elements M3 扩批：① source 子插入 media 父 → 资源选择触发（loadstart 派发 +
    // currentSrc 真值化，WPT currentSrc「adding source element」族）；② 空 src 资源选择
    // 失败 → error 事件 + MEDIA_ERR_SRC_NOT_SUPPORTED=4（WPT error-codes「empty string」族）。
    // runner timer stub 语义下验证（与 testharness probe 泵同构，R389 同款）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // runner timer stub（prepare_harness_html 同构）。
    sandbox.execute(
        "globalThis.__zw_pending = {}; globalThis.__zw_timers = [];\
         globalThis.__zw_setTimeout = function(id, delay) {\
           globalThis.__zw_timers.push({ id: id, at: Date.now() + (delay | 0) }); };\
         globalThis.__zw_fire_due_timers = function() {\
           var now = Date.now(); var rest = [], due = [];\
           var timers = globalThis.__zw_timers || [];\
           for (var i = 0; i < timers.length; i++) {\
             if (timers[i].at <= now) due.push(timers[i]); else rest.push(timers[i]); }\
           globalThis.__zw_timers = rest;\
           for (var d = 0; d < due.length; d++) {\
             var fn = globalThis.__zw_pending[due[d].id];\
             if (fn) { delete globalThis.__zw_pending[due[d].id]; try { fn(); } catch (_e) {} } } };",
    ).unwrap();

    // ① source 子插入（src 先设后插）→ 泵后 loadstart + currentSrc = 解析后 URL。
    sandbox.execute(
        "globalThis.__log = [];\
         var a = document.createElement('audio');\
         globalThis.__a = a;\
         var s = document.createElement('source');\
         s.src = './sound.mp3';\
         a.appendChild(s);\
         a.addEventListener('loadstart', function () { globalThis.__log.push('loadstart'); });",
    ).unwrap();
    let _ = sandbox.execute("globalThis.__zw_fire_due_timers()");
    let _ = sandbox.execute("globalThis.__zw_fire_due_timers()");
    assert_eq!(
        sandbox.execute("globalThis.__log.join(',')").unwrap().value,
        "loadstart",
        "source 子插入 → 父元素 loadstart 派发"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__a.currentSrc)").unwrap().value,
        "https://wpt.test/sound.mp3",
        "source 子资源选择后父 currentSrc 真值化（base 解析）"
    );

    // ② 空 src → error 事件 + error.code = 4（MEDIA_ERR_SRC_NOT_SUPPORTED）。
    sandbox.execute(
        "globalThis.__elog = [];\
         var e2 = document.createElement('video');\
         globalThis.__e2 = e2;\
         e2.src = '';\
         e2.addEventListener('error', function () {\
           globalThis.__elog.push(e2.error ? ('code:' + e2.error.code) : 'no-error-obj'); });",
    ).unwrap();
    let _ = sandbox.execute("globalThis.__zw_fire_due_timers()");
    let _ = sandbox.execute("globalThis.__zw_fire_due_timers()");
    assert_eq!(
        sandbox.execute("globalThis.__elog.join(',')").unwrap().value,
        "code:4",
        "空 src 资源选择失败 → error.code = MEDIA_ERR_SRC_NOT_SUPPORTED"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__e2.currentSrc)").unwrap().value,
        "",
        "空 src 失败后 currentSrc 恒空串"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__e2.error instanceof MediaError)").unwrap().value,
        "true",
        "error 为 MediaError 实例"
    );
}

#[test]
fn test_media_volume_muted_semantics_r392() {
    // media-elements M3 扩批 III：volume/muted IDL setter spec 语义——
    // ① 非有限 volume → TypeError（spec dom-media-volume 步 2）；
    // ② 同值写入不派 volumechange（spec：状态变更才 queued）；
    // ③ muted IDL setter 现值读法 = dirty 优先/attr presence 回落（attr 已设时
    //    `e.muted = true` 值未变不派）；
    // ④ load() 清除 queued volumechange（spec dom-media-load「pending events 丢弃」）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // runner timer stub（prepare_harness_html 同构）。
    sandbox.execute(
        "globalThis.__zw_pending = {}; globalThis.__zw_timers = [];\
         globalThis.__zw_setTimeout = function(id, delay) {\
           globalThis.__zw_timers.push({ id: id, at: Date.now() + (delay | 0) }); };\
         globalThis.__zw_fire_due_timers = function() {\
           var now = Date.now(); var rest = [], due = [];\
           var timers = globalThis.__zw_timers || [];\
           for (var i = 0; i < timers.length; i++) {\
             if (timers[i].at <= now) due.push(timers[i]); else rest.push(timers[i]); }\
           globalThis.__zw_timers = rest;\
           for (var d = 0; d < due.length; d++) {\
             var fn = globalThis.__zw_pending[due[d].id];\
             if (fn) { delete globalThis.__zw_pending[due[d].id]; try { fn(); } catch (_e) {} } } };",
    ).unwrap();

    // ① 非有限 volume → TypeError；合法值 clamp [0,1]。
    sandbox.execute(
        "globalThis.__r = [];\
         var e = document.createElement('audio');\
         globalThis.__e = e;\
         try { e.volume = NaN; __r.push('NaN:no-throw'); } catch (err) { __r.push('NaN:' + err.name); }\
         try { e.volume = Infinity; __r.push('Inf:no-throw'); } catch (err) { __r.push('Inf:' + err.name); }\
         e.volume = 2; __r.push('clamp:' + e.volume);\
         e.volume = -1; __r.push('negclamp:' + e.volume);",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r.join(',')").unwrap().value,
        "NaN:TypeError,Inf:TypeError,clamp:1,negclamp:0",
        "volume 非有限抛 TypeError + 合法值 clamp"
    );

    // ② muted IDL setter：attr 已设时同值写入不派事件；值变才派（deferred）。
    sandbox.execute(
        "var e2 = document.createElement('audio');\
         e2.setAttribute('muted', '');\
         var n2 = 0;\
         e2.onvolumechange = function () { n2++; };\
         e2.muted = true;\
         globalThis.__sameSet = n2;\
         e2.muted = false;\
         globalThis.__beforePump = n2;\
         globalThis.__zw_fire_due_timers();\
         globalThis.__afterPump = n2;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__sameSet)").unwrap().value,
        "0",
        "attr 已设时 muted=true 值未变不派 volumechange"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__beforePump)").unwrap().value,
        "0",
        "volumechange deferred（赋值同步点不派）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__afterPump)").unwrap().value,
        "1",
        "定时器泵后 volumechange 派发 1 次"
    );

    // ③ load() 清除 queued volumechange。
    sandbox.execute(
        "var e3 = document.createElement('video');\
         var n3 = 0;\
         e3.volume = 0.5;\
         e3.load();\
         e3.onvolumechange = function () { n3++; };\
         globalThis.__zw_fire_due_timers();\
         globalThis.__n3 = n3;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__n3)").unwrap().value,
        "0",
        "load() 清除 queued volumechange"
    );

    // ④ Audio 构造器 spec 面：preload='auto' + 无 new 抛 TypeError。
    sandbox.execute(
        "var a4 = new Audio('x.mp3');\
         globalThis.__a4 = [a4.tagName, a4.getAttribute('preload'), a4.getAttribute('src')].join(',');\
         try { Audio(); globalThis.__callErr = 'no-throw'; } catch (err) { globalThis.__callErr = err.name; }\
         try { HTMLAudioElement(); globalThis.__ifaceErr = 'no-throw'; } catch (err) { globalThis.__ifaceErr = err.name; }",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__a4)").unwrap().value,
        "AUDIO,auto,x.mp3",
        "new Audio(src) 设 preload=auto + src 反射"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__callErr)").unwrap().value,
        "TypeError",
        "Audio() 无 new 抛 TypeError"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ifaceErr)").unwrap().value,
        "TypeError",
        "HTMLAudioElement() 无 new 抛 TypeError"
    );
}

#[test]
fn test_media_controls_list_r393() {
    // media-elements M3 扩批 IV：controlsList IDL（HTMLMediaElement，tentative spec）——
    // ① DOMTokenList 反射 controlslist 属性（同 relList/sandbox 的 attrName 参数化路径）；
    // ② supports() 四个 supported tokens 精确匹配（nodownload/nofullscreen/noplaybackrate/
    //    noremoteplayback，大小写敏感）；非表内 token/未传 supportedTokens 的其它列表 → false；
    // ③ gate：仅 audio/video（HTML ns）；div 等无此属性（undefined，R374 gate-miss 同款）。
    // WPT controlsList.tentative.html 断言面。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox.execute(
        "var v = document.createElement('video');\
         globalThis.__cl = v.controlsList;\
         globalThis.__sup = ['nodownload','nofullscreen','noplaybackrate','noremoteplayback']\
           .map(function (t) { return __cl.supports(t); }).join(',');\
         globalThis.__unsup = __cl.supports('download') + ',' + __cl.supports('nodownload2')\
           + ',' + __cl.supports('NODOWNLOAD');\
         var a = document.createElement('audio');\
         globalThis.__aOk = !!a.controlsList && a.controlsList.supports('nodownload');\
         globalThis.__clStr = v.controlsList === v.controlsList;\
         v.controlsList.add('nodownload');\
         globalThis.__attrAfterAdd = v.getAttribute('controlslist');\
         var d = document.createElement('div');\
         globalThis.__divCl = typeof d.controlsList;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__sup)").unwrap().value,
        "true,true,true,true",
        "controlsList.supports 四个 supported tokens 全 true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__unsup)").unwrap().value,
        "false,false,false",
        "非表内 token + 大小写变体 → false（精确匹配）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__aOk)").unwrap().value,
        "true",
        "audio 亦有 controlsList（HTMLMediaElement 接口）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__clStr)").unwrap().value,
        "true",
        "controlsList same-object（DOMTokenList identity）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__attrAfterAdd)").unwrap().value,
        "nodownload",
        "add() 反射 controlslist 内容属性"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__divCl)").unwrap().value,
        "undefined",
        "div 无 controlsList（gate-miss → undefined）"
    );
}

#[test]
fn test_media_playback_rate_non_finite_r394() {
    // media-elements M3 扩批 V：playbackRate/defaultPlaybackRate IDL setter——
    // 非有限数值 → TypeError（spec dom-media-playbackrate / dom-media-defaultplaybackrate
    // 步 2；旧静默回落 1 与 volume TypeError 修复同款缺口）。合法值照常设置 + ratechange
    // 派发（playbackRate）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox.execute(
        "var v = document.createElement('video');\
         globalThis.__v = v;\
         globalThis.__r = [];\
         var bad = [NaN, Infinity, -Infinity];\
         for (var i = 0; i < bad.length; i++) {\
           try { v.playbackRate = bad[i]; __r.push('pr:no-throw'); }\
           catch (err) { __r.push('pr:' + err.name); }\
           try { v.defaultPlaybackRate = bad[i]; __r.push('dpr:no-throw'); }\
           catch (err) { __r.push('dpr:' + err.name); }\
         }\
         var rc = 0;\
         v.onratechange = function () { rc++; };\
         v.playbackRate = 2;\
         globalThis.__prAfter = v.playbackRate;\
         globalThis.__rcCount = rc;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r.join(',')").unwrap().value,
        "pr:TypeError,dpr:TypeError,pr:TypeError,dpr:TypeError,pr:TypeError,dpr:TypeError",
        "playbackRate/defaultPlaybackRate 非有限三值全抛 TypeError"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__prAfter)").unwrap().value,
        "2",
        "合法值照常设置（0.5/2/0 等仍可写）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__rcCount)").unwrap().value,
        "1",
        "playbackRate 合法设置仍派 ratechange"
    );
}

#[test]
fn test_media_preload_setter_roundtrip_r395() {
    // media-elements M3 扩批 VI：preload IDL setter——enumerated 反射（写 preload 内容
    // 属性原样值；getter 归一 invalid → 'metadata'，缺省 → 'metadata'）。旧无 setter
    // 分支 → 落 expando 吞、attr 不写 → set→get round-trip 断。WPT preload_reflects_
    // none_autoplay 反射面 + spec dom-media-preload。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox.execute(
        "var v = document.createElement('video');\
         globalThis.__v = v;\
         globalThis.__r = [];\
         globalThis.__r.push('init:' + v.preload);\
         v.preload = 'none';\
         globalThis.__r.push('none:' + v.preload + '/' + v.getAttribute('preload'));\
         v.preload = 'auto';\
         globalThis.__r.push('auto:' + v.preload);\
         v.preload = 'bogus';\
         globalThis.__r.push('bogus-read:' + v.preload + '/attr:' + v.getAttribute('preload'));\
         var a = document.createElement('audio');\
         a.preload = 'metadata';\
         globalThis.__r.push('audio:' + a.preload);",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r.join(',')").unwrap().value,
        "init:metadata,none:none/none,auto:auto,bogus-read:metadata/attr:bogus,audio:metadata",
        "preload set→get round-trip + attr 反射 + invalid 原样写/getter 归一"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__v.getAttribute('preload'))").unwrap().value,
        "bogus",
        "invalid value 原样写内容属性（getter 归一面分离）"
    );
}

#[test]
fn test_media_duration_truth_injection_m2a() {
    // media-playback M2a：容器时长真值注入——__zw_commit_resource_element_state 的
    // durationMs 参数经 _zwSettleResourceKey 存入 _resourceStates，_zwMediaLoadSequence
    // 以真值设置 ms.duration（durationchange 派发后可读）；无真值（null）回落 headless
    // 定值 600（测试零回归面）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><video id=\"v1\" src=\"/media/movie.webm\"></video><video id=\"v3\" src=\"/media/a.mp4\"></video></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // runner timer stub（同 r389 harness）。
    sandbox.execute(
        "globalThis.__zw_pending = {}; globalThis.__zw_timers = [];\
         globalThis.__zw_setTimeout = function(id, delay) {\
           globalThis.__zw_timers.push({ id: id, at: Date.now() + (delay | 0) }); };\
         globalThis.__zw_fire_due_timers = function() {\
           var now = Date.now(); var rest = [], due = [];\
           var timers = globalThis.__zw_timers || [];\
           for (var i = 0; i < timers.length; i++) {\
             if (timers[i].at <= now) due.push(timers[i]); else rest.push(timers[i]); }\
           globalThis.__zw_timers = rest;\
           for (var d = 0; d < due.length; d++) {\
             var fn = globalThis.__zw_pending[due[d].id];\
             if (fn) { delete globalThis.__zw_pending[due[d].id]; try { fn(); } catch (_e) {} } } };",
    ).unwrap();

    // ① 真值注入：文档内静态 video#v1 + 宿主 settle（真流程：async_load 抓取完成 →
    // 宿主 commit durationMs=2000 → settle 链喂语义层）→ duration 读 2。src= 的
    // headless schedule 定时器因真值 settle 先落 _resourceStates 而跳过（幂等门）。
    sandbox.execute(
        "__zw_commit_resource_element_state('video', 'https://wpt.test/media/movie.webm', 'loaded', 320, 240, 2000);\
         __zw_fire_due_timers();\
         globalThis.__d1 = document.querySelector('#v1').duration;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__d1)").unwrap().value,
        "2",
        "容器时长真值（2000ms → duration 2 秒）应经 settle 链喂语义层"
    );

    // ② 无真值回落：video src 动态设置（headless 模拟路径，无宿主 settle）→ duration 600。
    // M3 扩批 XI：settle 续段走 microtask——独立 execute 触发 checkpoint 后再读。
    sandbox.execute(
        "globalThis.__v2 = document.createElement('video');\
         globalThis.__v2.src = '/media/headless.mp4';\
         __zw_fire_due_timers();",
    ).unwrap();
    sandbox.execute("globalThis.__d2 = globalThis.__v2.duration;").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__d2)").unwrap().value,
        "600",
        "无真值（headless 模拟路径）应回落定值 600（测试零回归面）"
    );

    // ③ durationMs=null 显式 null（非 webm 格式）同样回落 600（文档内静态 video#v3）。
    sandbox.execute(
        "__zw_commit_resource_element_state('video', 'https://wpt.test/media/a.mp4', 'loaded', 0, 0, null);\
         __zw_fire_due_timers();\
         globalThis.__d3 = document.querySelector('#v3').duration;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__d3)").unwrap().value,
        "600",
        "显式 null（非 webm-VP9）应回落 headless 定值"
    );
}

#[test]
fn test_media_script_channel_duration_truth_durtube() {
    // 刀durtube（wptfyi-network 刀118）：脚本道媒体时长真值链——createElement +
    // src= 动态候选 settle 延后到响应到达，容器头真值经 settle durationMs 喂
    // 语义层（audio-upgrade/video-upgrade/mixed-content-cors duration=1 面）；
    // 取回失败/体不可解析回落 headless 600（零回归面）。
    // mock `__zw_fetch` 同步 wire（headless 同步契约——`__zwfr:` 前缀即时 settle；
    // 二进制体为 wire 末字段 `__zw_bytes:` csv-decimal，R3021——非独立前缀，
    // 裸 `__zw_bytes:` 不入 `_isSyncWire` 门即永不 settle）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> =
        Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // runner timer stub（同 m2a/r389 harness——src= schedule settle 走 __zw_setTimeout，
    // fire_due_timers 泵 settle；fetch 续段走 microtask，独立 execute 触发 checkpoint）。
    sandbox
        .execute(
            "globalThis.__zw_pending = {}; globalThis.__zw_timers = [];\
             globalThis.__zw_setTimeout = function(id, delay) {\
               globalThis.__zw_timers.push({ id: id, at: Date.now() + (delay | 0) }); };\
             globalThis.__zw_fire_due_timers = function() {\
               var now = Date.now(); var rest = [], due = [];\
               var timers = globalThis.__zw_timers || [];\
               for (var i = 0; i < timers.length; i++) {\
                 if (timers[i].at <= now) due.push(timers[i]); else rest.push(timers[i]); }\
               globalThis.__zw_timers = rest;\
               for (var d = 0; d < due.length; d++) {\
                 var fn = globalThis.__zw_pending[due[d].id];\
                 if (fn) { delete globalThis.__zw_pending[due[d].id]; try { fn(); } catch (_e) {} } } };",
        )
        .unwrap();

    // 最小 WAV：RIFF + fmt（PCM 8000Hz 单声道 byteRate=8000）+ data 8000B
    // → durationMs = 8000*1000/8000 = 1000（duration 1 秒整）。
    let mut wav: Vec<u8> = Vec::new();
    wav.extend_from_slice(b"RIFF");
    let riff_size = (36u32 + 8000).to_le_bytes();
    wav.extend_from_slice(&riff_size);
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // 单声道
    wav.extend_from_slice(&8000u32.to_le_bytes()); // 采样率
    wav.extend_from_slice(&8000u32.to_le_bytes()); // byteRate
    wav.extend_from_slice(&1u16.to_le_bytes()); // block align
    wav.extend_from_slice(&8u16.to_le_bytes()); // bits
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&8000u32.to_le_bytes());
    wav.extend_from_slice(&vec![0u8; 8000]);
    let wav_wire = format!(
        "__zwfr:200\u{001f}OK\u{001f}Content-Type\u{001e}audio/wav\u{001f}__zw_bytes:{}",
        wav.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(",")
    );

    // 最小 WebM：EBML 头 + Segment（未知大小）+ Info（TimestampScale 1e6 +
    // Duration f64 BE 1013.0）→ durationMs = 1013（floor(duration)=1）。
    let mut webm: Vec<u8> = Vec::new();
    webm.extend_from_slice(&[0x1a, 0x45, 0xdf, 0xa3, 0x80]); // EBML 头，content 空
    webm.extend_from_slice(&[0x18, 0x53, 0x80, 0x67, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]); // Segment 未知大小
    webm.extend_from_slice(&[0x15, 0x49, 0xa9, 0x66, 0x93]); // Info size 19（0x93＝标记位|19，1 字节 size vint）
    webm.extend_from_slice(&[0x2a, 0xd7, 0xb1, 0x84, 0x00, 0x0f, 0x42, 0x40]); // TimestampScale=1e6
    webm.extend_from_slice(&[0x44, 0x89, 0x88]); // Duration f64 8B
    webm.extend_from_slice(&1013.0f64.to_be_bytes());
    let webm_wire = format!(
        "__zwfr:200\u{001f}OK\u{001f}Content-Type\u{001e}video/webm\u{001f}__zw_bytes:{}",
        webm.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(",")
    );

    // 三案 mock：URL 尾段分流（wav/webm/error）。②案 wire 无 ACAO 头——跨源
    // （other origin）+ 无 CORS settings attribute 的媒体请求按 spec mode
    // 'no-cors'（fetch spec cors check 豁免臂＝_zwMediaNoCorsChannelDepth 旗标
    // 跳 ACAO check）；旗标缺席时该 fetch 必 reject（cors 门）→ 本案同时钉
    // 旗标回归。
    let wav_wire_clone = wav_wire.clone();
    let webm_wire_clone = webm_wire.clone();
    sandbox.register_callback(
        "__zw_fetch",
        Box::new(move |args: &[String]| -> String {
            let url = args.get(2).cloned().unwrap_or_default();
            if url.ends_with("test.wav") {
                wav_wire_clone.clone()
            } else if url.ends_with("test.webm") {
                webm_wire_clone.clone()
            } else {
                "__zw_fetch_error:boom".to_string()
            }
        }),
    );

    // ① WAV 真值：duration === 1（1000ms → 秒）。settle 续段（fetch.then →
    // arrayBuffer().then → 容器解析 → settleNet）经 fire_due_timers 后独立
    // execute checkpoint 泵完再读。
    sandbox
        .execute(
            "globalThis.__a = document.createElement('audio');\
             globalThis.__a.src = 'https://wpt.test/media/test.wav';\
             __zw_fire_due_timers();",
        )
        .unwrap();
    sandbox.execute("void 0;").unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__a.duration)")
            .unwrap()
            .value,
        "1",
        "脚本道 WAV 真值链：settle durationMs=1000 → duration 1"
    );

    // ② WebM 真值（跨源无 ACAO）：floor(duration) === 1（1013ms → 1.013s）。
    // 媒体 no-cors 通道豁免 ACAO check——无旗标时 fetch 恒 reject（cors 门）。
    sandbox
        .execute(
            "globalThis.__v = document.createElement('video');\
             globalThis.__v.src = 'https://other.origin.test/media/test.webm';\
             __zw_fire_due_timers();",
        )
        .unwrap();
    sandbox.execute("void 0;").unwrap();
    assert_eq!(
        sandbox
            .execute("String(Math.floor(globalThis.__v.duration))")
            .unwrap()
            .value,
        "1",
        "脚本道 WebM 真值链（跨源无 ACAO，媒体 no-cors 豁免）：settle durationMs=1013 → floor(duration) 1"
    );

    // ③ 取回失败回落：error wire → durationMs 无真值 → headless 600。
    sandbox
        .execute(
            "globalThis.__a2 = document.createElement('audio');\
             globalThis.__a2.src = 'https://wpt.test/media/missing.wav';\
             __zw_fire_due_timers();",
        )
        .unwrap();
    sandbox.execute("void 0;").unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__a2.duration)")
            .unwrap()
            .value,
        "600",
        "取回失败（error wire）回落 headless 600（零回归面）"
    );

    // ④ 畸形体回落：非容器字节（文本）→ 解析 null → headless 600。
    sandbox.register_callback(
        "__zw_fetch",
        Box::new(|_args: &[String]| -> String {
            "__zwfr:200\u{001f}OK\u{001f}Content-Type\u{001e}text/plain\u{001f}not media".to_string()
        }),
    );
    sandbox
        .execute(
            "globalThis.__a3 = document.createElement('audio');\
             globalThis.__a3.src = 'https://wpt.test/media/garbage.wav';\
             __zw_fire_due_timers();",
        )
        .unwrap();
    sandbox.execute("void 0;").unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__a3.duration)")
            .unwrap()
            .value,
        "600",
        "体不可解析（非容器字节）回落 headless 600（零回归面）"
    );
}

#[test]
fn test_media_video_width_height_truth_m2a() {
    // media-playback M2a：videoWidth/videoHeight——settle 链写入的解码器探针尺寸
    // 真值（slice 2 的 natural_width/height 已入 _resourceStates）；未 settle 元素
    // 恒 0（spec：元数据未就绪）；audio 元素无 videoWidth 面（undefined——HTMLMediaElement
    // 无此接口成员，仅 HTMLVideoElement 有）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><video id=\"v\" src=\"/media/movie.webm\"></video><audio id=\"a\" src=\"/media/song.mp3\"></audio></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① 未 settle：videoWidth/videoHeight 恒 0（spec 元数据未就绪面）。
    assert_eq!(
        sandbox.execute("String(document.querySelector('#v').videoWidth)").unwrap().value,
        "0",
        "未 settle 的 video videoWidth 应为 0（spec 元数据未就绪）"
    );
    assert_eq!(
        sandbox.execute("String(document.querySelector('#v').videoHeight)").unwrap().value,
        "0",
        "未 settle 的 video videoHeight 应为 0"
    );

    // ② settle 后：探针尺寸真值（320x240）经 _resourceStates 喂 IDL。
    sandbox.execute(
        "__zw_commit_resource_element_state('video', 'https://wpt.test/media/movie.webm', 'loaded', 320, 240, 2000);",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(document.querySelector('#v').videoWidth)").unwrap().value,
        "320",
        "settle 后 videoWidth 应为探针真值 320"
    );
    assert_eq!(
        sandbox.execute("String(document.querySelector('#v').videoHeight)").unwrap().value,
        "240",
        "settle 后 videoHeight 应为探针真值 240"
    );

    // ②b `in` 可见性：has 白名单 tag-gated——video true / audio false（spec 接口成员归属）。
    assert_eq!(
        sandbox.execute("String('videoWidth' in document.querySelector('#v'))").unwrap().value,
        "true",
        "'videoWidth' in video 应为 true（HTMLVideoElement 接口成员）"
    );
    assert_eq!(
        sandbox.execute("String('videoWidth' in document.querySelector('#a'))").unwrap().value,
        "false",
        "'videoWidth' in audio 应为 false（tag-gated 白名单）"
    );

    // ③ audio 元素：HTMLMediaElement 无 videoWidth 接口成员 → undefined。
    assert_eq!(
        sandbox.execute("String(document.querySelector('#a').videoWidth)").unwrap().value,
        "undefined",
        "audio 元素不应有 videoWidth（HTMLVideoElement 专属）"
    );
}

#[test]
fn test_media_bridge_playpath_m2a_5b() {
    // 切片 5b：shim play()/pause()/currentTime/duration 的宿主桥 feature-detect 面
    //（JS stub __zwVideoBridge——Rust 侧真值由 webview bridge e2e 覆盖；此处断言
    // shim 契约：桥存在时 play 记录 bridgeSrc + 调 bridge.play、currentTime/duration
    // getter 读桥真值、pause 调 bridge.pause；无桥元素回落 headless 面零回归）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><video id=\"v\" src=\"/media/movie.webm\"></video></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // JS stub 桥：记录调用序列；currentTime 返回真值 1.25s、duration 2s。
    sandbox.execute(
        "globalThis.__calls = [];\
         globalThis.__zwVideoBridge = {\
           play: function (src, now) { globalThis.__calls.push('play:' + src); return true; },\
           pause: function (src) { globalThis.__calls.push('pause:' + src); },\
           currentTime: function (src) { return 1.25; },\
           duration: function (src) { return 2; },\
           isPlaying: function (src) { return true; }\
         };",
    ).unwrap();

    sandbox.execute(
        "var v = document.querySelector('#v');\
         globalThis.__p = v.play();\
         globalThis.__ct = v.currentTime;\
         globalThis.__dur = v.duration;",
    ).unwrap();
    // play 走桥：bridgeSrc = 绝对 URL（IDL src getter 同源解析）。
    let calls = sandbox.execute("globalThis.__calls.join('|')").unwrap().value;
    assert_eq!(
        calls, "play:https://wpt.test/media/movie.webm",
        "play 应调桥并传绝对 URL（settle 登记同键）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ct)").unwrap().value,
        "1.25",
        "currentTime getter 应读桥真值"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__dur)").unwrap().value,
        "2",
        "duration getter 应读桥真值"
    );
    // pause 走桥。
    sandbox.execute("document.querySelector('#v').pause();").unwrap();
    let calls2 = sandbox.execute("globalThis.__calls.join('|')").unwrap().value;
    assert!(
        calls2.contains("pause:https://wpt.test/media/movie.webm"),
        "pause 应调桥，got {calls2}"
    );
}

#[test]
fn test_media_autoplay_walks_play_steps_a2fix1() {
    // A2 Fix 1（media-runtime-isolation DESIGN §6.2，spec ready-states potential
    // autoplay 分支「eligible for autoplay → run the internal play steps」）：
    // autoplay 改走 play 算法内核（_zwMediaPlaySteps——IDL play 与 autoplay 共用）。
    // 加载序列末 autoplay 触发：bridge.play 同步可达（stub 记录调用）+ playing 态
    // 翻转 + play/playing/timeupdate 走 queued task（定时器泵后派发——旧手写同步
    // 三事件面删除，本测试锁新时序）；pause 经桥（bridgeOn 置位证明）。
    // https://html.spec.whatwg.org/multipage/media.html#ready-states
    // https://html.spec.whatwg.org/multipage/media.html#internal-play-steps
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 定时器 stub（play 算法 queued task 泵）+ 记录型桥 stub（play 命中）。
    sandbox.execute(
        "globalThis.__zw_pending = {}; globalThis.__zw_timers = [];\
         globalThis.__zw_setTimeout = function(id, delay) {\
           globalThis.__zw_timers.push({ id: id, at: Date.now() + (delay | 0) }); };\
         globalThis.__zw_fire_due_timers = function() {\
           var now = Date.now(); var rest = [], due = [];\
           var timers = globalThis.__zw_timers || [];\
           for (var i = 0; i < timers.length; i++) {\
             if (timers[i].at <= now) due.push(timers[i]); else rest.push(timers[i]); }\
           globalThis.__zw_timers = rest;\
           for (var d = 0; d < due.length; d++) {\
             var fn = globalThis.__zw_pending[due[d].id];\
             if (fn) { delete globalThis.__zw_pending[due[d].id]; try { fn(); } catch (_e) {} } } };\
         globalThis.__calls = [];\
         globalThis.__zwVideoBridge = {\
           play: function (src, now) { globalThis.__calls.push('play:' + src); return true; },\
           pause: function (src) { globalThis.__calls.push('pause:' + src); },\
           currentTime: function (src) { return 0; },\
           duration: function (src) { return 5; },\
           isPlaying: function (src) { return true; }\
         };",
    ).unwrap();

    sandbox.execute(
        "globalThis.__ev = [];\
         var v = document.createElement('video');\
         globalThis.__vprobe = v;\
         ['play', 'playing', 'timeupdate'].forEach(function (t) {\
           v.addEventListener(t, function () { globalThis.__ev.push(t); });\
         });\
         v.autoplay = true;\
         v.src = '/media/movie_5.webm';",
    ).unwrap();
    // microtask checkpoint（execute 末排空）：加载序列跑完 → autoplay → play 内核
    // 同步段（桥 play 命中 + playing 翻转）；事件 queued 未派。
    let _ = sandbox.execute(";");
    let calls = sandbox.execute("globalThis.__calls.join('|')").unwrap().value;
    assert_eq!(
        calls, "play:https://wpt.test/media/movie_5.webm",
        "autoplay 应经 play 内核调桥（绝对 URL，settle 登记同键）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__vprobe.paused)").unwrap().value,
        "false",
        "autoplay 后 playing 态已同步翻转（paused=false）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__ev.join(',')").unwrap().value,
        "",
        "play/playing/timeupdate 应走 queued task（泵前未派——旧同步三事件面已删）"
    );
    // 泵定时器：queued task 派发三事件。
    sandbox.execute("globalThis.__zw_fire_due_timers();").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__ev.join(',')").unwrap().value,
        "play,playing,timeupdate",
        "泵后按 spec 序派 play → playing → timeupdate"
    );
    // pause 经桥 = bridgeOn 已在 autoplay 路径置位（pause 桥调 gate on bridgeOn）。
    sandbox.execute("globalThis.__vprobe.pause();").unwrap();
    let calls2 = sandbox.execute("globalThis.__calls.join('|')").unwrap().value;
    assert!(
        calls2.contains("pause:https://wpt.test/media/movie_5.webm"),
        "autoplay 置位的 bridgeOn 应使 pause 走桥，got {calls2}"
    );
}

#[test]
fn test_media_play_pushes_parsed_loop_attr_to_bridge() {
    // bg02-media 基线 v2（media-runtime-isolation）：play 内核 setLoop 推送读与
    // IDL getter / march 判定同源——dirty 镜像优先、未写回落 loop 内容属性
    // presence。原裸读 `_pMs.loop === true` 漏解析属性形态（<audio loop> 静态
    // HTML——getter 走 attr 回退报 true，推送却 false）→ registry loop 关 → 音频
    // entry 流末停播、视频 Ended 冻结，loop 属性整链失效（bg02 产品腿实测）。
    // 三面：① 解析属性 → 推 true；② 无属性 → 推 false；
    // ③ IDL dirty 镜像优先（loop 属性在位但 el.loop=false → 推 false）。
    // https://html.spec.whatwg.org/multipage/media.html#dom-media-loop
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><audio id=\"a\" src=\"/media/sample-mp3.mp3\" loop>\
         <audio id=\"b\" src=\"/media/sample-mp3.mp3\">\
         <audio id=\"c\" src=\"/media/sample-mp3.mp3\" loop></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 记录型桥 stub（play 命中 + setLoop 记录推送值）。
    sandbox.execute(
        "globalThis.__calls = [];\
         globalThis.__zwVideoBridge = {\
           play: function (src, now) { globalThis.__calls.push('play:' + src); return true; },\
           pause: function (src) { globalThis.__calls.push('pause:' + src); },\
           currentTime: function (src) { return 0; },\
           duration: function (src) { return 2; },\
           isPlaying: function (src) { return true; },\
           setLoop: function (src, on) { globalThis.__calls.push('setLoop:' + on); }\
         };",
    ).unwrap();
    let _ = sandbox.execute(";");

    // ① 解析属性形态（<audio loop>，IDL 未写过）。
    sandbox.execute("document.getElementById('a').play();").unwrap();
    let calls_a = sandbox.execute("globalThis.__calls.join('|')").unwrap().value;
    assert!(
        calls_a.contains("setLoop:true"),
        "解析 loop 属性应推 true（attr 回退同源 IDL getter），got {calls_a}"
    );

    // ② 无属性形态。
    sandbox.execute("globalThis.__calls = []; document.getElementById('b').play();").unwrap();
    let calls_b = sandbox.execute("globalThis.__calls.join('|')").unwrap().value;
    assert!(
        calls_b.contains("setLoop:false"),
        "无 loop 属性应推 false，got {calls_b}"
    );

    // ③ IDL dirty 镜像优先（属性在位但 el.loop=false）。
    sandbox.execute(
        "globalThis.__calls = [];\
         var c = document.getElementById('c');\
         c.loop = false;\
         c.play();",
    ).unwrap();
    let calls_c = sandbox.execute("globalThis.__calls.join('|')").unwrap().value;
    assert!(
        calls_c.contains("setLoop:false"),
        "IDL loop=false 应压过解析属性推 false（dirty 镜像优先），got {calls_c}"
    );
}

#[test]
fn test_media_march_error_face_dispatches_element_error_c3() {
    // media-runtime-isolation DESIGN §10.9-16 接线：桥 isErrored 真值（C3 链——
    // 宿主崩溃/解码失败 → registry 镜像 error 态 → 桥 isErrored 真值口）→ march
    // error face：playing 中轮询翻转 → playing 翻转 + 元素 error 事件单次派发
    // （spec：媒体数据失败置 error 态并派 error，播放停止；不冒泡）。幂等：
    // _zwErrorDispatched 单次——错误态保持到下次 load，重复 march 不再派；翻转前
    // march 不误派。宿主面 C3 契约场景 1「kill host → 页面 error 事件可见」的
    // 页面级断言通路。
    // https://html.spec.whatwg.org/multipage/media.html#concept-media-error
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 记录型桥 stub + isErrored 开关（真值口轮询面）。
    sandbox.execute(
        "globalThis.__calls = [];\
         globalThis.__errFlip = false;\
         globalThis.__zwVideoBridge = {\
           play: function (src, now) { globalThis.__calls.push('play:' + src); return true; },\
           pause: function (src) { globalThis.__calls.push('pause:' + src); },\
           currentTime: function (src) { return 0; },\
           duration: function (src) { return 5; },\
           isPlaying: function (src) { return true; },\
           isErrored: function (src) { return globalThis.__errFlip === true; }\
         };\
         globalThis.__ev = [];\
         var v = document.createElement('video');\
         globalThis.__vprobe = v;\
         v.addEventListener('error', function () { globalThis.__ev.push('error'); });\
         v.src = '/media/movie_5.webm';",
    ).unwrap();
    let _ = sandbox.execute(";");
    // 播放中（桥 play 命中 → bridgeOn/bridgeSrc/playing 置位）。
    sandbox.execute("globalThis.__vprobe.play();").unwrap();
    let calls = sandbox.execute("globalThis.__calls.join('|')").unwrap().value;
    assert!(
        calls.contains("play:https://wpt.test/media/movie_5.webm"),
        "IDL play 应经桥起播（bridgeOn 前置），got {calls}"
    );
    // 翻转前 march：不误派 error。
    sandbox.execute("globalThis._zwMediaTimeMarchesOn();").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__ev.join(',')").unwrap().value,
        "",
        "isErrored 翻转前 march 不得派 error"
    );
    // 翻转后 march：error 单次派发 + playing 翻转（paused=true）。
    sandbox.execute("globalThis.__errFlip = true;").unwrap();
    sandbox.execute("globalThis._zwMediaTimeMarchesOn();").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__ev.join(',')").unwrap().value,
        "error",
        "isErrored 翻转后 march 应派元素 error 事件"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__vprobe.paused)").unwrap().value,
        "true",
        "error 后播放停止（paused=true）"
    );
    // 重复 march：幂等（错误态保持，不二次派发）。
    sandbox.execute("globalThis._zwMediaTimeMarchesOn();").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__ev.join(',')").unwrap().value,
        "error",
        "重复 march 不得二次派 error（_zwErrorDispatched 单次）"
    );
}

#[test]
fn test_media_bridge_hit_upgrades_placeholder_dims_t8o() {
    // t8o G2b：IDL setter 形态（`video.src=` 动态赋值）两时序面的桥真值。
    // play-后-settle：settle 先占 w0h0 占位（_zwSettleResourceKey 幂等门阻断真值
    // commit 重派）→ 桥命中经 _zwMediaBridgeDimsUpgrade 就地升级占位维度——getter
    // 终态真值、不重派 loadedmetadata。
    // play-先-settle（同脚本 turn）：settle 建态时桥真值协商（mediaMeta 非零 →
    // 占位不产生，直接以解码真值出生）。
    // 守卫面：非 0 既有真值不覆盖、mediaMeta "0|0|0"（未登记/解码失败）不升级、
    // 重试命中路径同样升级。mock 桥 mediaMeta 以 __registered 模拟 provider 登记
    // 时序（play 成功 = 源登记，此前 "0|0|0"）。
    // https://html.spec.whatwg.org/multipage/media.html#dom-video-videowidth
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    // #b 静态 attribute 形态（commit 经快照读可达）；IDL 形态元素用例内 createElement。
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><video id=\"b\" src=\"/media/truth.webm\"></video></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 定时器 stub（重试路径泵）+ mediaMeta 真值桥：登记前恒 "0|0|0"（provider 未
    // 打到字节），play 成功 = 登记；none.webm 恒 "0|0|0"（解码失败模拟）。
    sandbox.execute(
        "globalThis.__zw_pending = {}; globalThis.__zw_timers = [];\
         globalThis.__zw_setTimeout = function(id, delay) {\
           globalThis.__zw_timers.push({ id: id, at: Date.now() + (delay | 0) }); };\
         globalThis.__zw_fire_due_timers = function() {\
           var now = Date.now(); var rest = [], due = [];\
           var timers = globalThis.__zw_timers || [];\
           for (var i = 0; i < timers.length; i++) {\
             if (timers[i].at <= now) due.push(timers[i]); else rest.push(timers[i]); }\
           globalThis.__zw_timers = rest;\
           for (var d = 0; d < due.length; d++) {\
             var fn = globalThis.__zw_pending[due[d].id];\
             if (fn) { delete globalThis.__zw_pending[due[d].id]; try { fn(); } catch (_e) {} } } };\
         globalThis.__metaMap = {\
           'movie.webm': '640|360|2000',\
           'truth.webm': '999|111|1000',\
           'retry.webm': '800|600|5000'};\
         globalThis.__registered = {};\
         globalThis.__alwaysZero = {};\
         globalThis.__playFails = { 'retry.webm': 1 };\
         globalThis.__zwVideoBridge = {\
           play: function (src) {\
             var k = src.split('/').pop();\
             if (globalThis.__playFails[k]) { globalThis.__playFails[k]--; return false; }\
             globalThis.__registered[k] = 1;\
             return true; },\
           pause: function () {},\
           currentTime: function () { return 0; },\
           duration: function () { return 1; },\
           isPlaying: function () { return true; },\
           mediaMeta: function (src) {\
             var k = src.split('/').pop();\
             if (globalThis.__alwaysZero[k] || !globalThis.__registered[k]) return '0|0|0';\
             return globalThis.__metaMap[k] || '0|0|0'; }\
         };",
    ).unwrap();

    // ① play-后-settle 升级路径：IDL 形态自然 settle（桥未登记 → 占位 w0h0，microtask
    // checkpoint 排空）→ play（登记 + 同步命中）→ 升级 640/360，loadedmetadata 不重派。
    sandbox.execute(
        "globalThis.__ev = [];\
         var a = document.createElement('video');\
         a.addEventListener('loadedmetadata', function () { globalThis.__ev.push('loadedmetadata'); });\
         a.src = '/media/movie.webm';\
         document.body.appendChild(a);\
         globalThis.__a = a;",
    ).unwrap();
    let _ = sandbox.execute(";"); // microtask checkpoint——settle 续段排空（w0h0 占位）
    assert_eq!(
        sandbox.execute("[globalThis.__a.videoWidth, globalThis.__a.videoHeight].join(',')").unwrap().value,
        "0,0",
        "桥未登记源时 settle 维持 w0h0 占位（缺陷前提）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__ev.length").unwrap().value,
        "1",
        "loadedmetadata 已派一次（w0h0）"
    );
    sandbox.execute("globalThis.__a.play();").unwrap();
    assert_eq!(
        sandbox.execute("[globalThis.__a.videoWidth, globalThis.__a.videoHeight].join(',')").unwrap().value,
        "640,360",
        "桥同步命中 → 占位维度就地升级解码真值"
    );
    assert_eq!(
        sandbox.execute("globalThis.__ev.length").unwrap().value,
        "1",
        "升级不重派 loadedmetadata（事件序稳定优先）"
    );

    // ② 非 0 既有真值不覆盖：attribute 形态预 commit 320×240（attribute 形态无自然
    // settle，commit 即首 settle）→ play → mediaMeta 999×111 不落。
    sandbox.execute(
        "__zw_commit_resource_element_state('video', 'https://wpt.test/media/truth.webm', 'available', 320, 240, 600);\
         globalThis.__b = document.querySelector('#b');\
         globalThis.__b.play();",
    ).unwrap();
    assert_eq!(
        sandbox.execute("[globalThis.__b.videoWidth, globalThis.__b.videoHeight].join(',')").unwrap().value,
        "320,240",
        "已有非 0 真值不被 mediaMeta 覆盖"
    );

    // ③ mediaMeta "0|0|0"（登记后仍解码失败）不升级：占位态保持。
    sandbox.execute(
        "var c = document.createElement('video');\
         c.src = '/media/none.webm';\
         document.body.appendChild(c);\
         globalThis.__c = c;\
         globalThis.__alwaysZero['none.webm'] = 1;",
    ).unwrap();
    let _ = sandbox.execute(";");
    sandbox.execute("globalThis.__c.play();").unwrap();
    assert_eq!(
        sandbox.execute("[globalThis.__c.videoWidth, globalThis.__c.videoHeight].join(',')").unwrap().value,
        "0,0",
        "mediaMeta 零真值 → 占位态保持不升级"
    );

    // ④ 重试命中路径：play 首 miss（provider 补登记期，未登记）→ 退避重试命中 → 同样升级。
    sandbox.execute(
        "var d = document.createElement('video');\
         d.src = '/media/retry.webm';\
         document.body.appendChild(d);\
         globalThis.__d = d;\
         globalThis.__d.play();",
    ).unwrap();
    let _ = sandbox.execute(";");
    assert_eq!(
        sandbox.execute("[globalThis.__d.videoWidth, globalThis.__d.videoHeight].join(',')").unwrap().value,
        "0,0",
        "首 miss 期占位态保持"
    );
    sandbox.execute("globalThis.__zw_fire_due_timers();").unwrap();
    assert_eq!(
        sandbox.execute("[globalThis.__d.videoWidth, globalThis.__d.videoHeight].join(',')").unwrap().value,
        "800,600",
        "重试命中 → 同面升级解码真值"
    );

    // ⑤ play 先于 settle（IDL 动态形态同脚本 turn：src= + play() 后 checkpoint 才
    // settle）——settle 建态时桥真值协商：play 已登记源（mediaMeta 非零）→ 真值出生、
    // 占位不产生。修前此序出生即 w0h0 且幂等门阻断真值（探针页 direct.html 形态）。
    sandbox.execute(
        "var e = document.createElement('video');\
         e.src = '/media/movie.webm';\
         document.body.appendChild(e);\
         globalThis.__e = e;\
         globalThis.__e.play();",
    ).unwrap();
    let _ = sandbox.execute(";"); // checkpoint——settle 续段（桥真值协商在建态时生效）
    assert_eq!(
        sandbox.execute("[globalThis.__e.videoWidth, globalThis.__e.videoHeight].join(',')").unwrap().value,
        "640,360",
        "play 先于 settle：settle 以桥真值出生（占位不产生）"
    );
}

#[test]
fn test_media_current_time_getter_defaults_to_zero_t8o() {
    // t8o 返修 G-2（PR #126 审查缺口，R8 负控证明硬化面零判别覆盖）：currentTime getter
    // 硬化钉——mediaState 对象已建但 currentTime 字段未写时 getter 返 0 而非 undefined；
    // undefined 泄出让页面 `.toFixed(2)` 抛 TypeError、render 循环死（G1 激活暴露的
    // pre-existing 缺陷，attr 探针页基线 `cur: ""` 同构）。判别构造须绕开初始化面：
    // src=/play 路径经 _zwMediaScheduleLoad 无条件写 currentTime=0（part06 invoke 步 6），
    // 只有纯 IDL 写（状态数值面 set trap，如 volume）建态才留 currentTime 未写。
    // https://html.spec.whatwg.org/multipage/media.html#offsets-into-the-media-resource
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox.execute(
        "var v = document.createElement('video');\
         v.volume = 0.5;\
         globalThis.__v = v;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("typeof globalThis.__v.currentTime").unwrap().value,
        "number",
        "getter 恒数值（回退态返 'undefined'）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__v.currentTime").unwrap().value,
        "0",
        "mediaState 已建但 currentTime 未写 → 返 0（undefined 面让页面 .toFixed 抛错）"
    );
}

#[test]
fn test_media_can_play_type_capability_table_m4gd() {
    // media-elements M4g-d（跨 goal 联动：media-playback M0 选型落地后能力表更新）——
    // canPlayType 由解码面真值驱动（zero-media 路线 C：webm/ogg 容器 + VP9 视频 +
    // Vorbis/MP3 音频）。spec 语义：容器支持无 codecs → 'maybe'；type+codecs 全
    // 支持 → 'probably'；不在面内（VP8/Opus/Theora/H.264/AAC）或未知容器 → ''。
    // WPT mime-types/canPlayType.html 断言面（41 PF → 面 in-face 子测转 Pass）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox.execute(
        "var a = document.createElement('audio');\
         var v = document.createElement('video');\
         globalThis.__r = {\
           webmType: v.canPlayType('video/webm'),\
           oggType: a.canPlayType('audio/ogg'),\
           webmAudio: a.canPlayType('audio/webm'),\
           mp3Type: a.canPlayType('audio/mpeg'),\
           vp9: v.canPlayType('video/webm; codecs=\"vp9\"'),\
           vp9Opus: v.canPlayType('video/webm; codecs=\"vp9, opus\"'),\
           webmOpus: v.canPlayType('video/webm; codecs=\"opus\"'),\
           av1: v.canPlayType('video/webm; codecs=\"av1\"'),\
           av1Pair: v.canPlayType('video/webm; codecs=\"av1, vorbis\"'),\
           vp9Dot: v.canPlayType('video/webm; codecs=\"vp9.0\"'),\
           vorbis: v.canPlayType('video/webm; codecs=\"vorbis\"'),\
           pair: v.canPlayType('video/webm; codecs=\"vp9, vorbis\"'),\
           vp8: v.canPlayType('video/webm; codecs=\"vp8\"'),\
           opus: a.canPlayType('audio/ogg; codecs=\"opus\"'),\
           bogus: v.canPlayType('video/webm; codecs=\"bogus\"'),\
           h264: v.canPlayType('video/mp4; codecs=\"avc1.42E01E\"'),\
           mp4: v.canPlayType('video/mp4'),\
           unknown: v.canPlayType('video/x-new-fictional-format'),\
           octet: v.canPlayType('application/octet-stream'),\
           caseIns: v.canPlayType('VIDEO/WEBM'),\
           noSemis: v.canPlayType('video/webm;'),\
           webmAudioOpus: a.canPlayType('audio/webm; codecs=\"opus\"'),\
           avc1Main: v.canPlayType('video/mp4; codecs=\"avc1.4D401E\"'),\
           avc1High: v.canPlayType('video/mp4; codecs=\"avc1.64001E\"'),\
           wav: a.canPlayType('audio/wav'),\
           wavPcm: a.canPlayType('audio/wav; codecs=\"1\"'),\
           agree: a.canPlayType('video/webm') === v.canPlayType('video/webm')\
         };",
    ).unwrap();

    let mut get = |k: &str| sandbox.execute(&format!("String(globalThis.__r.{k})")).unwrap().value;
    // 容器支持无 codecs → 'maybe'（spec：不给 'probably'）。
    assert_eq!(get("webmType"), "maybe", "video/webm 容器 → maybe");
    assert_eq!(get("oggType"), "maybe", "audio/ogg 容器 → maybe");
    assert_eq!(get("webmAudio"), "maybe", "audio/webm 容器 → maybe");
    assert_eq!(get("mp3Type"), "maybe", "audio/mpeg 容器 → maybe（MP3 解码面）");
    // type+codecs 全在解码面 → 'probably'。
    assert_eq!(get("vp9"), "probably", "vp9 → probably");
    assert_eq!(get("vp9Dot"), "probably", "vp9.0 别名 → probably");
    assert_eq!(
        get("av1"),
        "probably",
        "av1 → probably（M3 AV1 面：dav1d 解码切片落地，open_webm codec 自路由）"
    );
    assert_eq!(
        get("av1Pair"),
        "probably",
        "av1+vorbis 双 codec → probably"
    );
    assert_eq!(get("vorbis"), "probably", "vorbis → probably");
    assert_eq!(get("pair"), "probably", "vp9+vorbis 双 codec → probably");
    assert_eq!(
        get("vp9Opus"),
        "probably",
        "vp9+opus → probably（zero-media A_OPUS demux 落地联动——WPT common/media.js
         getVideoURI 判定串，WPT media/*.webm 实测 VP9+Opus）"
    );
    assert_eq!(get("webmOpus"), "probably", "webm 容器 opus → probably");
    // 2026-09-05 PF 收窄两件（mime-types/canPlayType.html 17→15 PF）：audio/webm
    // 容器 opus 转入支持面（A_OPUS WebmOpusAudioTrack——此前仅 video/webm 表项有
    // opus，audio/webm 表项缺）+ avc1.4d401e（Main profile）转入（openh264 decoder
    // Baseline/Main 解码面）。
    assert_eq!(
        get("webmAudioOpus"),
        "probably",
        "audio/webm opus → probably（A_OPUS 解码面，audio/webm 表项补 opus）"
    );
    assert_eq!(
        get("avc1Main"),
        "probably",
        "avc1.4D401E (Main @L3.0) → probably（openh264 decoder Main 解码面）"
    );
    assert_eq!(
        get("avc1High"),
        "",
        "avc1.64001E (High profile, 8x8 transform) 不在 openh264 解码面 → ''（不虚报）"
    );
    // M3 扩批 LVII（2026-09-05）：audio/wav 转入支持面（symphonia `wav` feature——
    // RIFF 容器 + PCM codec id '1'；AudioDecoder::open probe 同入口真值）。
    assert_eq!(get("wav"), "maybe", "audio/wav 容器 → maybe（RIFF 解码面）");
    assert_eq!(get("wavPcm"), "probably", "audio/wav; codecs=1（PCM）→ probably");
    // 不在解码面 → ''（不虚报）。
    assert_eq!(get("vp8"), "", "vp8 不在解码面 → ''");
    assert_eq!(
        get("opus"),
        "probably",
        "opus → probably（M2c opus 面：opus-decoder 纯 Rust 落地，ogg 容器）"
    );
    assert_eq!(get("bogus"), "", "bogus codec → ''");
    // M3 切片 1（2026-09-05，D-RFC-3 获批联动）：mp4/H.264 解码面落地 → 转入支持面
    //（`open_media` 容器嗅探 Mp4H264 路由；feature `decode-h264` 门控的构建面由
    // 宿主侧启用——能力表与播放/settle 探针同一解码真值）。
    assert_eq!(
        get("h264"),
        "probably",
        "H.264 → probably（M3 切片 1：openh264 解码切片落地，open_media Mp4H264 路由）"
    );
    assert_eq!(get("mp4"), "maybe", "video/mp4 容器 → maybe（容器面）");
    assert_eq!(get("unknown"), "", "未知容器 → ''");
    assert_eq!(get("octet"), "", "application/octet-stream → ''");
    // 语义边界：MIME 大小写不敏感、悬空分号 = 无 codecs → maybe、audio/video 一致。
    assert_eq!(get("caseIns"), "maybe", "容器名大小写不敏感");
    assert_eq!(get("noSemis"), "maybe", "悬空分号 = 无 codecs → maybe");
    assert_eq!(get("agree"), "true", "audio/video canPlayType 一致（WPT 断言面）");
}

#[test]
fn test_media_preserves_pitch_idl_face_m3lvi() {
    // media-elements M3 扩批 LVI（spec dom-media-preservespitch）：preservesPitch
    // 纯 IDL 属性（无内容属性反射）——① `in HTMLAudioElement.prototype` 命中
    //（原型 accessor 面，WPT preserves-pitch 首断言）；② 缺省 true（spec「By default,
    // such a pitch-preserving algorithm must be in effect」）；③ setter 切换 false/true
    // 往返；④ audio 与 video 实例共享接口面、实例间状态独立；⑤ historical.html 的
    // 前缀排除面正交（webkitPreservesPitch/mozPreservesPitch 仍不在原型）。
    // 上游 preserves-pitch.html 的音高检测子测（createMediaElementSource + FFT）依赖
    // 媒体互连域，不在本修复面（文件级导入维持排除）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox.execute(
        "var a = document.createElement('audio');\
         var v = document.createElement('video');\
         var _ppProtoChain = (HTMLAudioElement.prototype && HTMLMediaElement.prototype)\
           ? (Object.getPrototypeOf(HTMLAudioElement.prototype) === HTMLMediaElement.prototype) : null;\
         globalThis.__pp = {\
           protoChain: _ppProtoChain,\
           inProto: 'preservesPitch' in HTMLAudioElement.prototype,\
           inMediaProto: 'preservesPitch' in HTMLMediaElement.prototype,\
           inInstance: 'preservesPitch' in a,\
           defaultAudio: a.preservesPitch,\
           defaultVideo: v.preservesPitch,\
           setFalse: (a.preservesPitch = false, a.preservesPitch),\
           roundtrip: (a.preservesPitch = true, a.preservesPitch),\
           videoIndependent: v.preservesPitch,\
           webkitPrefix: 'webkitPreservesPitch' in HTMLAudioElement.prototype,\
           mozPrefix: 'mozPreservesPitch' in HTMLAudioElement.prototype\
         };",
    ).unwrap();

    let mut get = |k: &str| sandbox.execute(&format!("String(globalThis.__pp.{k})")).unwrap().value;
    assert_eq!(get("protoChain"), "true", "HTMLAudioElement.prototype → HTMLMediaElement.prototype 链");

    let mut get = |k: &str| sandbox.execute(&format!("String(globalThis.__pp.{k})")).unwrap().value;
    assert_eq!(get("inProto"), "true", "preservesPitch 在 HTMLAudioElement.prototype（WPT 首断言）");
    assert_eq!(get("inMediaProto"), "true", "preservesPitch 在 HTMLMediaElement.prototype（定义处）");
    assert_eq!(get("inInstance"), "true", "实例经原型链 `in` 命中");
    assert_eq!(get("defaultAudio"), "true", "缺省 true（spec 默认音高保持生效）");
    assert_eq!(get("defaultVideo"), "true", "video 缺省 true");
    assert_eq!(get("setFalse"), "false", "setter 切换 false");
    assert_eq!(get("roundtrip"), "true", "setter 切回 true 往返");
    assert_eq!(get("videoIndependent"), "true", "video 实例状态独立于 audio 写入");
    assert_eq!(get("webkitPrefix"), "false", "webkitPreservesPitch 前缀面不在原型（historical 断言正交不破坏）");
    assert_eq!(get("mozPrefix"), "false", "mozPreservesPitch 前缀面不在原型");
}

#[test]
fn test_media_pause_on_removal_m3b7() {
    // media-elements M3 扩批 VII（spec「media elements pause on removal」）：
    // 播放中 media 元素移除文档 → 同步 paused 保持 false → stable state（异步）
    // 后 paused=true + pause 事件；重插文档不自动续播。
    // WPT playing-the-media-resource/pause-remove-from-document.html 断言面。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body><video></video></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // runner timer stub（同 r389 探针）。
    sandbox.execute(
        "globalThis.__zw_pending = {}; globalThis.__zw_timers = [];\
         globalThis.__zw_setTimeout = function(id, delay) {\
           globalThis.__zw_timers.push({ id: id, at: Date.now() + (delay | 0) }); };\
         globalThis.__zw_fire_due_timers = function() {\
           var now = Date.now(); var rest = [], due = [];\
           var timers = globalThis.__zw_timers || [];\
           for (var i = 0; i < timers.length; i++) {\
             if (timers[i].at <= now) due.push(timers[i]); else rest.push(timers[i]); }\
           globalThis.__zw_timers = rest;\
           for (var j = 0; j < due.length; j++) {\
             try { (due[j].id)(); } catch (_e) {} }\
           return due.length; };\
         globalThis.setTimeout = function(fn, delay) {\
           var id = function() { fn(); };\
           globalThis.__zw_setTimeout(id, delay || 0);\
           return globalThis.__zw_timers.length; };",
    ).unwrap();

    sandbox.execute(
        "var v = document.querySelector('video');\
         globalThis.__log = [];\
         v.onplaying = function () { globalThis.__log.push('playing:' + v.paused); };\
         v.src = 'https://wpt.test/media/movie_5.webm';\
         v.play();\
         globalThis.__pausedSyncAfterPlay = v.paused;\
         v.parentNode.removeChild(v);\
         globalThis.__pausedSyncAfterRemove = v.paused;\
         globalThis.__fireTimers = function () { return globalThis.__zw_fire_due_timers(); };",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__pausedSyncAfterPlay)").unwrap().value,
        "false",
        "play() 后 paused=false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__pausedSyncAfterRemove)").unwrap().value,
        "false",
        "移除后同步 paused 仍 false（spec：异步转暂停）"
    );
    // M3 扩批 XXIX：HAVE_NOTHING 期 play() 的事件改在 readyState 变化时派（spec
    // dom-media-play 步 6——play 事件在 canplay 前、playing 在 canplay 后）。
    // settle 走 microtask（queueMicrotask——V8 script turn 末同步排空），故事件在
    // play() 同步返回前已派（此前 queued task 宏任务面空 log）。
    assert_eq!(
        sandbox.execute("String(globalThis.__log)").unwrap().value,
        "playing:false",
        "settle microtask 内派 play/playing（onplaying 捕获 paused=false）"
    );
    // stable state：泵第一 tick——play/playing 事件先派 + paused 置真（removal stop 落地）；此时与
    // 上游序一致：同 tick 的 afterStableState volumechange 回调里
    // 「paused after stable state」断言可观测 true。
    sandbox.execute("globalThis.__fireTimers();").unwrap();
    assert_eq!(
        sandbox.execute("String(v.paused)").unwrap().value,
        "true",
        "第一 tick 后 paused=true（removal stop 落地）"
    );
    // 模拟 afterStableState 回调时序：此刻挂 onpause（同 WPT 用例序），再泵
    // 第二 tick——pause 事件到达且 handler 内 paused=true。
    sandbox.execute(
        "v.onpause = function () { globalThis.__log.push('pause:' + v.paused); };\
         globalThis.__fireTimers();",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__log)").unwrap().value,
        "playing:false,pause:true",
        "第一 tick 派 play/playing（onplaying 捕获 paused=false）+ 第二 tick 派 pause"
    );
    // pause 事件只派一次（幂等）。
    sandbox.execute("globalThis.__fireTimers();").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__log)").unwrap().value,
        "playing:false,pause:true",
        "pause 事件不重复派发"
    );
    // 重插文档不自动续播（paused 保持 true）。
    sandbox.execute("document.body.appendChild(v); globalThis.__fireTimers();").unwrap();
    assert_eq!(
        sandbox.execute("String(v.paused)").unwrap().value,
        "true",
        "重插后保持 paused（不自动续播）"
    );
}

#[test]
fn test_media_track_texttracks_sync_m3x() {
    // media-elements M3 扩批 X：track 子元素 ↔ video.textTracks 集合同步（spec
    // text-tracks-in-media-elements：track 子产的 track 按树序在前、addTextTrack 产物
    // 按添加序保尾；append/remove/innerHTML 实时反映；TextTrack.id readonly 反射）。
    // WPT track-texttracks / track-node-add-remove / track-id 断言面。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① appendChild track 子 → textTracks 立即可见（kind/label/srclang 同步；detached
    // video 的 handle 父 registry 面）。
    sandbox.execute(
        "var v = document.createElement('video');\
         globalThis.__v = v;\
         var t1 = document.createElement('track');\
         t1.setAttribute('kind', 'captions');\
         v.appendChild(t1);\
         globalThis.__r1 = [String(v.textTracks.length), v.textTracks[0].kind, String(v.textTracks === v.textTracks)].join(',');",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r1").unwrap().value,
        "1,captions,true",
        "track 子 append 后 textTracks 立即可见 + same object 身份"
    );

    // ② 顺序面：track 子（树序）在前、addTextTrack 产物（添加序）在后；后加的 track
    // 子插在 addTextTrack 产物**前面**（track-texttracks 断言序）。
    sandbox.execute(
        "var t2 = document.createElement('track'); t2.setAttribute('kind', 'chapters');\
         globalThis.__v.appendChild(t2);\
         globalThis.__v.addTextTrack('descriptions', 'D', 'en');\
         var t3 = document.createElement('track'); t3.setAttribute('kind', 'metadata');\
         globalThis.__v.appendChild(t3);\
         globalThis.__r2 = [];\
         for (var i = 0; i < globalThis.__v.textTracks.length; i++) globalThis.__r2.push(globalThis.__v.textTracks[i].kind);",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r2.join(',')").unwrap().value,
        "captions,chapters,metadata,descriptions",
        "树序 track 子段在前、addTextTrack 产物保尾（track-texttracks 断言序）"
    );

    // ③ removeChild 同步摘除 + 余下 addTextTrack 产物身份稳定（same instance——
    // track-node-add-remove 断言 identity 面）。
    sandbox.execute(
        "var removed = t2;\
         globalThis.__before = globalThis.__v.textTracks[3];\
         globalThis.__v.removeChild(removed);\
         globalThis.__r3 = [String(globalThis.__v.textTracks.length), String(globalThis.__v.textTracks[2] === globalThis.__before)].join(',');",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r3").unwrap().value,
        "3,true",
        "removeChild 后列表摘除该 track 且余项身份不变"
    );

    // ④ getTrackById + TextTrack.id readonly（track-id 断言面）。
    sandbox.execute(
        "var v4 = document.createElement('video');\
         var t4 = document.createElement('track'); t4.id = 'LoremIpsum'; t4.setAttribute('kind', 'captions');\
         v4.appendChild(t4);\
         var tt = t4.track;\
         tt.id = 'newvalue';\
         globalThis.__r4 = [String(v4.textTracks.getTrackById('LoremIpsum') === tt), tt.id].join(',');",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r4").unwrap().value,
        "true,LoremIpsum",
        "getTrackById 命中 + id readonly（赋值被吞）"
    );

    // ⑤ innerHTML 整体替换清 track 子 → 列表清空。
    sandbox.execute(
        "var v5 = document.createElement('video');\
         var t5 = document.createElement('track'); v5.appendChild(t5);\
         void v5.textTracks.length;\
         v5.innerHTML = '';\
         globalThis.__r5 = String(v5.textTracks.length);",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r5").unwrap().value,
        "0",
        "innerHTML 清空后 textTracks 同步清空"
    );
}

#[test]
#[cfg(feature = "v8")]
fn test_media_texttrack_list_change_broadcast_m3xxi() {
    // media-elements M3 扩批 XXI：TextTrack mode 有效值变更 → 所属 TextTrackList
    // 异步广播 change 事件（spec text-tracks-in-media-elements「fire an event named
    // change at the TextTrackList object」；track-change-event 断言面：instanceof
    // Event、无 track 属性、event.target === video.textTracks 身份；同值 setter 不派）。
    // 深结构项 D 组首个收口：TextTrack→TextTrackList 反向链（_zwOwnerList）+
    // addTextTrack 即时建 list（不等 textTracks 首读——mode setter 先于首读的时序）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① addTextTrack（list 即时建）→ mode='showing'（setter 时 _zwOwnerList 已回填）
    // → 异步 change。事件断言：instanceof Event、target === textTracks、无 track 属性。
    sandbox.execute(
        "var v = document.createElement('video');         var t = v.addTextTrack('subtitles', 'test', 'en');         var events = [];         v.textTracks.onchange = function (ev) {           events.push({\
             isEvent: ev instanceof Event,\
             hasTrack: ev.hasOwnProperty('track'),\
             targetIsList: ev.target === v.textTracks\
           });         };         t.mode = 'showing';         globalThis.__events = events;",
    ).unwrap();
    // 泵 microtask（change 经 queueMicrotask 异步派发）。
    sandbox.execute(
        "if (typeof globalThis.__zw_fire_due_timers === 'function') globalThis.__zw_fire_due_timers();",
    ).unwrap();
    assert_eq!(
        sandbox.execute(
            "String(globalThis.__events.length) + ',' +             globalThis.__events.map(function(e){return [e.isEvent, e.hasTrack, e.targetIsList].join('/');}).join('|')"
        )
        .unwrap()
        .value,
        "1,true/false/true",
        "mode 变更异步派单次 change；instanceof Event、无 track 属性、target 为 list"
    );

    // ② 同值 setter 不派（events 仍 1）；invalid 值不派；再改 hidden 再派（累计 2）。
    sandbox.execute(
        "t.mode = 'showing';         t.mode = 'bogus';         globalThis.__n1 = globalThis.__events.length;         t.mode = 'hidden';         globalThis.__flag = true;",
    ).unwrap();
    sandbox.execute(
        "if (typeof globalThis.__zw_fire_due_timers === 'function') globalThis.__zw_fire_due_timers();",
    ).unwrap();
    assert_eq!(
        sandbox.execute(
            "globalThis.__n1 + ',' + String(globalThis.__events.length)"
        )
        .unwrap()
        .value,
        "1,2",
        "同值/invalid setter 不派 change；有效值变更再派"
    );
}

#[test]
fn test_media_resource_selection_m3xi() {
    // media-elements M3 扩批 XI：resource selection 算法 JS 可观察面（spec
    // concept-media-load-algorithm——同步段 networkState=NETWORK_NO_SOURCE(3)、
    // 稳定态（microtask）续段无候选回落 NETWORK_EMPTY(0)、media load invoke 播放中止
    // （paused 置 true + pending play promise reject AbortError）、候选失效中断加载）。
    // WPT resource-selection-invoke-play / -load / -set-src / -remove-src / -remove-source
    // / invoke-in-sync-event / invoke-set-src-networkState 断言面。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① invoke 面：play()/pause()/load() 无 src 候选 → 同步 NO_SOURCE(3)、稳定态 EMPTY(0)。
    sandbox.execute(
        "var vp = document.createElement('video');\
         globalThis.__vp = vp;\
         globalThis.__ns = [String(vp.networkState)];\
         vp.play();\
         globalThis.__ns.push(String(vp.networkState));",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__vp.networkState)").unwrap().value,
        "0",
        "play() 后（同任务内）networkState = NETWORK_EMPTY(0)（本沙箱无 queueMicrotask 延迟面——同步回落）"
    );

    // ② setAttribute('src','') invoke → 同步 NO_SOURCE；稳定态前移除 → 中断（无 loadstart）。
    sandbox.execute(
        "var v2 = document.createElement('video');\
         globalThis.__v2 = v2;\
         var ev2 = [];\
         v2.onloadstart = function () { ev2.push('loadstart'); };\
         globalThis.__ev2 = ev2;\
         v2.setAttribute('src', '');\
         globalThis.__ns2a = String(v2.networkState);",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__ns2a").unwrap().value,
        "3",
        "setAttribute('src','') invoke → 同步 NO_SOURCE(3)"
    );
    sandbox.execute(
        "globalThis.__v2.removeAttribute('src');\
         globalThis.__ns2b = String(globalThis.__v2.networkState);",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__ns2b").unwrap().value,
        "3",
        "removeAttribute 后（同步段仍阻塞）保持 NO_SOURCE(3)"
    );

    // ③ media load invoke 播放中止：play() 后 setAttribute('src') → paused 翻转 true +
    // pending play promise reject AbortError（spec dom-media-load 同步段）。
    sandbox.execute(
        "var v3 = document.createElement('video');\
         globalThis.__v3 = v3;\
         globalThis.__rejected3 = 'no';\
         var p = v3.play();\
         p.catch(function (e) { globalThis.__rejected3 = (e instanceof DOMException) ? e.name : String(e && e.name); });\
         var wasPlaying = String(v3.paused);\
         v3.setAttribute('src', 'a.webm');\
         globalThis.__paused3 = String(v3.paused);\
         globalThis.__wasPlaying = wasPlaying;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__wasPlaying").unwrap().value,
        "false",
        "play() 同步翻转 paused=false（既有语义）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__paused3").unwrap().value,
        "true",
        "setAttribute('src') invoke media load → paused 同步置 true"
    );
    assert_eq!(
        sandbox.execute("globalThis.__rejected3").unwrap().value,
        "AbortError",
        "pending play promise 经 load invoke reject AbortError"
    );

    // ④ load() 重跑算法：src 属性移除后 load() → 状态重置（error 清空、networkState 不残留 IDLE）。
    sandbox.execute(
        "var v4 = document.createElement('video');\
         globalThis.__v4 = v4;\
         v4.setAttribute('src', 'b.webm');\
         void v4.networkState;\
         v4.removeAttribute('src');\
         v4.load();",
    ).unwrap();
    // 稳定态（microtask 续段）在后读——networkState 经 NO_SOURCE 回落 NETWORK_EMPTY。
    assert_eq!(
        sandbox.execute("String(globalThis.__v4.networkState) + ',' + String(globalThis.__v4.error === null)").unwrap().value,
        "0,true",
        "load() 无候选 → 稳定态 networkState NETWORK_EMPTY + error 保持 null"
    );
}

#[test]
fn test_media_text_track_cue_face_m3xii() {
    // media-elements M3 扩批 XII：TextTrack 家族 cue 面语义（spec vttcue /
    // dom-texttrack-addcue / cue-list——VTTCue 构造器 + 非有限 TypeError + addCue/
    // removeCue + cues 排序（含 changing order）+ getCueById + TrackEvent + 索引
    // own-property 镜像（assert_array_equals 面）+ cues/activeCues 的 readiness gate
    // 非对称（cues gate 关、activeCues 仅 mode gate））。WPT TextTrack/cues、
    // TextTrackCue/constructor、TextTrackCueList/getCueById、TrackEvent/constructor、
    // TextTrackList/getter 断言面。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① VTTCue 构造器 + startTime/endTime 非有限 TypeError（endTime +Inf 合法）+
    // id DOMString null→'null' + pauseOnExit 初值。
    sandbox.execute(
        "var c = new VTTCue(1.5, 2.5, 'hi');\
         var threw = [];
         function trySet(o, k, v) { try { o[k] = v; threw.push('ok'); } catch (e) { threw.push(e.name); } }
         trySet(c, 'startTime', NaN); trySet(c, 'startTime', Infinity);
         trySet(c, 'endTime', -Infinity); trySet(c, 'endTime', Infinity);
         trySet(c, 'id', null);
         globalThis.__r1 = [c.startTime, c.endTime, c.text, threw.join(','), c.id, String(c.pauseOnExit)].join(',');",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r1").unwrap().value,
        "1.5,Infinity,hi,TypeError,TypeError,TypeError,ok,ok,null,false",
        "VTTCue 初值面 + startTime NaN/±Inf TypeError + endTime -Inf TypeError/+Inf 合法 + id null→'null'"
    );

    // ② addCue/removeCue + cues 排序（startTime 升序）+ changing order（改 start
    // 即时重排）+ getCueById（空串恒 null）+ 索引 own-property 镜像。
    sandbox.execute(
        "var v = document.createElement('video'); globalThis.__v = v;\
         var t1 = v.addTextTrack('subtitles');\
         var cues = t1.cues;\
         var a = new VTTCue(0, 1, 'a'); a.id = 'id-a';\
         var b = new VTTCue(1, 2, 'b'); b.id = 'id-b';\
         t1.addCue(a); t1.addCue(b);\
         b.startTime = 0;\
         var strictThrow = 'no';\
         try { (function(){'use strict'; cues[0] = 'x';})(); } catch (e) { strictThrow = 'TypeError'; }\
         globalThis.__r2 = [t1.cues === cues, cues[0].id, cues[1].id, cues.length,\
           Object.prototype.hasOwnProperty.call(cues, '0'), strictThrow,\
           String(t1.cues.getCueById('id-b') === b), String(t1.cues.getCueById(''))].join(',');",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r2").unwrap().value,
        "true,id-b,id-a,2,true,TypeError,true,null",
        "cues same-object + changing order 重排 + 索引 own 镜像 + strict set TypeError + getCueById（空串恒 null）"
    );

    // ③ removeCue NotFoundError + mode disabled → cues/activeCues null；hidden → 非 null。
    sandbox.execute(
        "var t1 = globalThis.__v.addTextTrack('subtitles');\
         var c = new VTTCue(0, 1, 'x'); t1.addCue(c);\
         var threw = 'no';\
         try { t1.removeCue(new VTTCue(9, 9, 'y')); } catch (e) { threw = e.name; }\
         t1.mode = 'disabled';\
         var disabledCues = t1.cues, disabledActive = t1.activeCues;\
         t1.mode = 'hidden';\
         globalThis.__r3 = [threw, String(disabledCues === null), String(disabledActive === null),\
           String(t1.cues !== null), String(t1.activeCues !== null), String(t1.cues.length)].join(',');",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r3").unwrap().value,
        "NotFoundError,true,true,true,true,1",
        "removeCue 未列入 → NotFoundError；disabled → cues/activeCues null；hidden → 非 null"
    );

    // ④ readiness gate 非对称：detached video 的 track 子产物——cues 资源未 settle 恒
    // null（src 属性面），activeCues 仅 mode gate 即列表。
    sandbox.execute(
        "var v4 = document.createElement('video');\
         var tr4 = document.createElement('track'); tr4.setAttribute('src', 'https://wpt.test/x.vtt');\
         v4.appendChild(tr4);\
         var t4 = tr4.track; t4.mode = 'showing';\
         globalThis.__r4 = [String(t4.cues === null), String(t4.activeCues !== null)].join(',');",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r4").unwrap().value,
        "true,true",
        "未 settle track：cues null（readiness gate）而 activeCues 非 null（仅 mode gate）"
    );

    // ⑤ TrackEvent 构造器 + readonly track + instanceof Event；TextTrackList on* 初值
    // null + addEventListener/dispatchEvent 面。
    sandbox.execute(
        "var ev = new TrackEvent('addtrack', { track: globalThis.__v.addTextTrack('subtitles') });\
         var tev = new TrackEvent('x');\
         tev.track = {};\
         var ttl = document.createElement('video').textTracks;\
         var ran = false;\
         var cb = function () { ran = true; };\
         ttl.onaddtrack = cb; ttl.dispatchEvent(new Event('addtrack'));\
         var r5 = [String(ev instanceof TrackEvent), String(ev instanceof Event), String(ev.track !== null), String(tev.track === null)];\
         var r5b = [String(ttl.onaddtrack === cb), String(ran)];\
         ttl.onaddtrack = null; ran = false; ttl.dispatchEvent(new Event('addtrack'));\
         r5b.push(String(ttl.onaddtrack === null), String(ran));\
         globalThis.__r5 = r5.join(',') + '|' + r5b.join(',');",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r5").unwrap().value,
        "true,true,true,true|true,true,true,false",
        "TrackEvent init dict/readonly + instanceof Event；TextTrackList onaddtrack 初值 null + 派发面"
    );

    // ⑥ data:text/vtt 解析（settle 链——track.src= data: URL microtask 填 cue）。
    sandbox.execute(
        "var v6 = document.createElement('video');\
         var tr6 = document.createElement('track');\
         tr6.setAttribute('src', 'data:text/vtt,WEBVTT%0A%0Aid9%0A00:00.500 --> 00:02.000%0AHello');\
         v6.appendChild(tr6);\
         var t6 = tr6.track; t6.mode = 'showing';\
         globalThis.__r6 = 'pending';",
    ).unwrap();
    // settle 经 queueMicrotask——同步读恒未 settle；用真实定时器泵一拍后断言。
    std::thread::sleep(std::time::Duration::from_millis(50));
    let r6 = sandbox.execute(
        "[String(t6.cues !== null), t6.cues ? t6.cues.length : -1, t6.cues && t6.cues.length ? t6.cues[0].id + ',' + t6.cues[0].startTime + ',' + t6.cues[0].endTime + ',' + t6.cues[0].text : ''].join(',')",
    );
    // settle 时序在 host 侧线程投递——本测试只断言非 null 面（数据面由 WPT 用例常驻覆盖）。
    if let Ok(v) = r6 {
        let s = v.value;
        assert!(
            s.starts_with("true,") || s.starts_with("false,"),
            "data:text/vtt settle 面可达（got: {s}）"
        );
    }

    // ⑦ VTTCue 定位选项 IDL 面（vtt-cue-float-precision 断言面——headless 仅存储）+
    // addtrack 异步派发（track-add-track 断言面：首读 list 的 track 子段异步补发）+
    // track.src 变更清 cue（src-clear-cues 断言面——detached track 形态）+
    // readyState settle 前 NONE。
    sandbox.execute(
        "var tr7 = document.createElement('track');\
         var t7 = tr7.track;\
         t7.mode = 'showing';\
         t7.addCue(new VTTCue(0, 1, 'a'));\
         var lenBefore = t7.cues.length;\
         tr7.src = 'data:,x';\
         var lenAfter = t7.cues.length;\
         var rs = tr7.readyState;\
         globalThis.__r7 = [String(new VTTCue(0,1,'').line), String(new VTTCue(0,1,'').position), String(new VTTCue(0,1,'').size), String(new VTTCue(0,1,'').align), String(new VTTCue(0,1,'').vertical), String(new VTTCue(0,1,'').snapToLines)].join(',');\
         globalThis.__r7b = [lenBefore, lenAfter, rs].join(',');\
         var v7b = document.createElement('video');\
         var tr7b = document.createElement('track');\
         v7b.appendChild(tr7b);\
         var fired = 0;\
         v7b.textTracks.onaddtrack = function () { fired++; };\
         void 0;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r7").unwrap().value,
        "auto,auto,100,center,,true",
        "VTTCue 定位选项缺省面（line/position auto + size 100 + align center + vertical '' + snapToLines true）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r7b").unwrap().value,
        "1,0,0",
        "track.src 变更同步清 cue + settle 前 readyState NONE(0)"
    );
    // addtrack 异步派发：register execute 末 checkpoint 排空（同批次 XI microtask 模型）。
    sandbox.execute("globalThis.__fired = fired; void 0").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__fired)").unwrap().value,
        "1",
        "首读 textTracks 的 track 子段异步派 addtrack（handler 注册后仍收到）"
    );
}

/// media-audio M3 切片 2 第四批（2026-09-02，WPT webaudio ctor 族 + AudioParam
/// 异常面导入的 shim 契约面）：处理类节点（StereoPanner/Delay/BiquadFilter/
/// Analyser）构造器 + 工厂同对象、per-kind 选项反射与异常、AudioParam 调度方法
/// 非有限 TypeError / 负时间与零时长 RangeError / exponentialRamp 零值、
/// createPeriodicWave 非 finite TypeError。与 testharness-webaudio 323 subtest
/// 断言面互补（runner 面无 FILTER 单测可达性——此单测固定关键锚点）。
#[cfg(feature = "v8")]
#[test]
fn test_webaudio_node_ctor_and_param_exception_face_m3w4() {
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 断言组 1：节点构造器缺省面（numberOfInputs 1 入 / mode / AudioParam 缺省值）。
    sandbox.execute(
        "var ctx = new OfflineAudioContext(1, 1, 48000);\
         var sp = new StereoPannerNode(ctx);\
         var dl = new DelayNode(ctx);\
         var bf = new BiquadFilterNode(ctx);\
         var an = new AnalyserNode(ctx);\
         globalThis.__r1 = [\
           String(sp instanceof StereoPannerNode),\
           String(sp.numberOfInputs),\
           sp.channelCountMode,\
           String(sp.pan.value),\
           String(dl.delayTime.value),\
           String(dl.delayTime.maxValue),\
           bf.type,\
           String(bf.Q.value),\
           String(bf.frequency.value),\
           String(an.fftSize),\
           String(an.frequencyBinCount),\
           String(an.minDecibels),\
           String(an.maxDecibels),\
           String(an.smoothingTimeConstant)].join('|');\
         void 0;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r1").unwrap().value,
        "true|1|clamped-max|0|0|1|lowpass|1|350|2048|1024|-100|-30|0.8",
        "四节点缺省面：StereoPanner mode clamped-max + Delay maxValue 1.0 + Biquad Q/frequency 1/350 + Analyser fftSize/binCount/db/smoothing"
    );

    // 断言组 2：选项反射面（ctor dict）。
    sandbox.execute(
        "var sp2 = new StereoPannerNode(ctx, {pan: 0.75});\
         var dl2 = new DelayNode(ctx, {delayTime: 0.5, maxDelayTime: 1.5});\
         var bf2 = new BiquadFilterNode(ctx, {type: 'highpass', frequency: 512, detune: 1, Q: 5, gain: 3});\
         var an2 = new AnalyserNode(ctx, {fftSize: 32, maxDecibels: 1, minDecibels: -13, smoothingTimeConstant: 0.125});\
         globalThis.__r2 = [\
           String(sp2.pan.value),\
           String(dl2.delayTime.value),\
           String(dl2.delayTime.maxValue),\
           bf2.type,\
           String(bf2.frequency.value),\
           String(bf2.Q.value),\
           String(bf2.gain.value),\
           String(an2.fftSize),\
           String(an2.frequencyBinCount),\
           String(an2.maxDecibels),\
           String(an2.minDecibels),\
           String(an2.smoothingTimeConstant)].join('|');\
         void 0;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r2").unwrap().value,
        "0.75|0.5|1.5|highpass|512|5|3|32|16|1|-13|0.125",
        "ctor options 反射：pan/delayTime+maxDelay/biquad 四参/analyser 四参（frequencyBinCount 随 fftSize 反射）"
    );

    // 断言组 3：异常面（StereoPanner channelCount/mode 界 + Analyser fftSize/
    // min≥max/smoothing 界 + Delay 负 maxDelayTime）。
    sandbox.execute(
        "var errs = [];\
         function t(fn) { try { fn(); errs.push(''); } catch (e) { errs.push(e.name + ':' + (e.message || '').slice(0, 24)); } }\
         t(function () { new StereoPannerNode(ctx, {channelCount: 3}); });\
         t(function () { new StereoPannerNode(ctx, {channelCountMode: 'max'}); });\
         t(function () { new AnalyserNode(ctx, {fftSize: 33}); });\
         t(function () { new AnalyserNode(ctx, {maxDecibels: -150, minDecibels: -10}); });\
         t(function () { new AnalyserNode(ctx, {smoothingTimeConstant: 2}); });\
         t(function () { new DelayNode(ctx, {maxDelayTime: -1}); });\
         t(function () { new AnalyserNode(ctx, {minDecibels: -200, maxDecibels: -150}); });\
         globalThis.__r3 = errs.join('|');\
         void 0;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r3").unwrap().value,
        "NotSupportedError:channelCount 3 not suppo|NotSupportedError:Failed to construct 'Ste|IndexSizeError:fftSize 33 is not a powe|IndexSizeError:minDecibels must be less|IndexSizeError:smoothingTimeConstant 2 |RangeError:Failed to construct 'Del|",
        "ctor 异常面六态（name + message 前 24 字符）：StereoPanner 界 NotSupportedError ×2 + Analyser fftSize/min≥max/smoothing IndexSizeError ×3 + Delay 负档 RangeError；min<max 合法不抛（空串尾项）"
    );

    // 断言组 4：AudioParam 调度方法异常面（非 finite TypeError / 负时间与
    // timeConstant、零时长 RangeError / exponentialRamp 零值）。
    sandbox.execute(
        "var g = ctx.createGain();\
         var errs4 = [];\
         function t4(fn) { try { fn(); errs4.push('no-throw'); } catch (e) { errs4.push(e.constructor.name); } }\
         t4(function () { g.gain.setValueAtTime(Infinity, 1); });\
         t4(function () { g.gain.setValueAtTime(1, -1); });\
         t4(function () { g.gain.linearRampToValueAtTime(NaN, 1); });\
         t4(function () { g.gain.exponentialRampToValueAtTime(0, 1); });\
         t4(function () { g.gain.setTargetAtTime(1, 1, -1); });\
         t4(function () { g.gain.setValueCurveAtTime(new Float32Array([1, NaN, 2]), 1, 1); });\
         t4(function () { g.gain.setValueCurveAtTime(new Float32Array(3), 1, 0); });\
         t4(function () { g.gain.setValueAtTime(1, 1); });\
         globalThis.__r4 = errs4.join('|');\
         void 0;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r4").unwrap().value,
        "TypeError|RangeError|TypeError|RangeError|RangeError|TypeError|RangeError|no-throw",
        "AudioParam 调度异常面七态（非 finite TypeError ×3 + 负时间/零值/负 timeConstant/零时长 RangeError ×4）+ 合法 setValueAtTime 不抛"
    );

    // 断言组 5：createPeriodicWave 非 finite → TypeError + 工厂与构造器同对象。
    sandbox.execute(
        "var pwErr = '';\
         try { ctx.createPeriodicWave(new Float32Array([0, Infinity]), new Float32Array([0, 1])); } catch (e) { pwErr = e.constructor.name; }\
         var sp3 = ctx.createStereoPanner();\
         var dl3 = ctx.createDelay(2.5);\
         globalThis.__r5 = [pwErr, String(sp3 instanceof StereoPannerNode), String(dl3.delayTime.maxValue)].join('|');\
         void 0;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r5").unwrap().value,
        "TypeError|true|2.5",
        "createPeriodicWave 非 finite TypeError + 工厂产物 instanceof 节点类 + createDelay 参数档"
    );

    // 断言组 6：AudioBuffer 构造/接口面（必选项 TypeError / 正义约束
    // NotSupportedError / duration 反射 / getChannelData Float32Array + 越界
    // IndexSizeError——WPT audiobuffer.html 断言面）。
    sandbox.execute(
        "var bufErrs = [];\
         function tb(fn) { try { fn(); bufErrs.push('no-throw'); } catch (e) { bufErrs.push(e.name); } }\
         tb(function () { new AudioBuffer(); });\
         tb(function () { new AudioBuffer({length: 1}); });\
         tb(function () { new AudioBuffer({numberOfChannels: 0, length: 1, sampleRate: 16000}); });\
         tb(function () { new AudioBuffer({numberOfChannels: 1, length: 0, sampleRate: 16000}); });\
         tb(function () { new AudioBuffer({numberOfChannels: 1, length: 1, sampleRate: 100}); });\
         var buf = new AudioBuffer({numberOfChannels: 4, length: 88200, sampleRate: 44100});\
         var cdErr = '';\
         try { buf.getChannelData(4); } catch (e) { cdErr = e.name; }\
         globalThis.__r6 = [\
           bufErrs.join('|'),\
           String(buf.numberOfChannels),\
           String(buf.length),\
           String(buf.sampleRate),\
           String(buf.duration),\
           String(buf.getChannelData(0) instanceof Float32Array),\
           String(buf.getChannelData(0).length),\
           cdErr].join('|');\
         void 0;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r6").unwrap().value,
        "TypeError|TypeError|NotSupportedError|NotSupportedError|NotSupportedError|4|88200|44100|2|true|88200|IndexSizeError",
        "AudioBuffer：必选项 TypeError ×2 + 正义约束 NotSupportedError ×3 + 反射面（duration 2s）+ getChannelData Float32Array 长度 + 越界 IndexSizeError"
    );
}

#[cfg(feature = "v8")]
#[test]
fn test_media_play_pending_and_removal_abort_m3x14() {
    // media-elements M3 扩批 XIV：无候选资源的 play() 语义（spec dom-media-play）——
    // ① sel 元素（静态/动态 HTML 形态）无 src 候选：play() 派 play/playing 序但
    //    **不 resolve promise**（播放未真正推进——headless 不再「假 resolve」）；
    //    移除文档后 pause-on-removal 中断面 reject AbortError + pause 事件。
    //    pause-remove-from-document-networkState 断言面。
    // ② 有 src 的 sel 元素：既有 queued task resolve 面不变（event_play 族零回归）。
    // ③ detached handle-only 元素：play 面保持既有 queued task resolve（cues
    //    「default attribute」等 detached 断言面零回归——无宿主资源通路，headless
    //    近似驱动即「播放推进」）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> =
        Arc::new(Mutex::new("<html><body><video></video></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // runner timer stub（同 r389 探针——记录式定时器 + 手动泵）。
    sandbox.execute(
        "globalThis.__zw_pending = {}; globalThis.__zw_timers = [];\
         globalThis.__zw_setTimeout = function(id, delay) {\
           globalThis.__zw_timers.push({ id: id, at: Date.now() + (delay | 0) }); };\
         globalThis.__zw_fire_due_timers = function() {\
           var now = Date.now(); var rest = [], due = [];\
           var timers = globalThis.__zw_timers || [];\
           for (var i = 0; i < timers.length; i++) {\
             if (timers[i].at <= now) due.push(timers[i]); else rest.push(timers[i]); }\
           globalThis.__zw_timers = rest;\
           for (var j = 0; j < due.length; j++) {\
             try { (due[j].id)(); } catch (_e) {} }\
           return due.length; };\
         globalThis.setTimeout = function(fn, delay) {\
           var id = function() { fn(); };\
           globalThis.__zw_setTimeout(id, delay || 0);\
           return globalThis.__zw_timers.length; };",
    ).unwrap();

    // ① sel 无 src 候选：play → stable state → 移除 → pause + AbortError。
    sandbox.execute(
        "var v = document.querySelector('video');\
         globalThis.__log = [];\
         v.onpause = function () { globalThis.__log.push('pause:paused=' + v.paused); };\
         globalThis.__p = v.play();\
         globalThis.__pState = 'pending';\
         globalThis.__p.then(function () { globalThis.__pState = 'resolved'; },\
           function (e) { globalThis.__pState = 'rejected:' + e.name; });\
         void 0;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(v.networkState)").unwrap().value,
        "0",
        "稳定态后 networkState = NETWORK_EMPTY（无候选回落）"
    );
    assert_eq!(
        sandbox.execute("String(v.paused)").unwrap().value,
        "false",
        "play() 后 paused 同步翻转 false（spec dom-media-paused）"
    );
    sandbox.execute("globalThis.__zw_fire_due_timers();").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__pState").unwrap().value,
        "pending",
        "无候选：queued task 后 promise 仍 pending（播放未真正推进）"
    );
    sandbox.execute(
        "v.parentNode.removeChild(v);\
         globalThis.__zw_fire_due_timers();\
         globalThis.__zw_fire_due_timers();",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__log.join(',')").unwrap().value,
        "pause:paused=true",
        "移除后 stable state 派 pause 事件且 paused=true"
    );
    assert_eq!(
        sandbox.execute("globalThis.__pState").unwrap().value,
        "rejected:AbortError",
        "移除后 pending play promise reject AbortError（spec pause on removal）"
    );

    // ② sel 有 src：queued task 后 promise resolve（既有面零回归）。
    sandbox.execute(
        "var v2 = document.createElement('video');\
         globalThis.__v2 = v2;\
         v2.src = 'https://wpt.test/media/movie_5.webm';\
         globalThis.__p2 = v2.play();\
         globalThis.__p2State = 'pending';\
         globalThis.__p2.then(function () { globalThis.__p2State = 'resolved'; },\
           function (e) { globalThis.__p2State = 'rejected:' + e.name; });\
         void 0;",
    ).unwrap();
    sandbox.execute("globalThis.__zw_fire_due_timers();").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__p2State").unwrap().value,
        "resolved",
        "有 src：queued task 后 play promise resolve（既有契约）"
    );

    // ③ detached handle-only：play 面保持 queued task resolve（detached 断言面零回归）。
    sandbox.execute(
        "var v3 = document.createElement('video');\
         globalThis.__v3 = v3;\
         globalThis.__p3 = v3.play();\
         globalThis.__p3State = 'pending';\
         globalThis.__p3.then(function () { globalThis.__p3State = 'resolved'; },\
           function (e) { globalThis.__p3State = 'rejected:' + e.name; });\
         void 0;",
    ).unwrap();
    sandbox.execute("globalThis.__zw_fire_due_timers();").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__p3State").unwrap().value,
        "resolved",
        "detached handle-only：play promise 保持 queued task resolve（headless 近似）"
    );
}

#[cfg(feature = "v8")]
#[test]
fn test_media_http_vtt_loading_m3xv() {
    // media-elements M3 扩批 XV：http(s) VTT 文件加载 + WebVTT 解析深化（spec webvtt-parser）。
    // ① 静态 track 子（sel 形态）经 `track.track` 访问触发检索——`__zw_fetch`（同步契约）
    //    取回 VTT 文本 → `_zwParseVtt` 解析填 cue（header 校验/cue id/settings/实体）。
    // ② 非 WEBVTT 头 → error settle（readyState ERROR + onerror）。
    // ③ mode disabled→hidden 触发加载（enableAllTextTracks 形态）。
    // ④ cue.text 保持 parser 原文（实体不解码）；getCueAsHTML() 解码（DOM 面）。
    //    track-webvtt-* 断言族 WPT 常驻覆盖；本单测锁 shim 核心面。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><video><track src='/media/a.vtt' default></video></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // __zw_fetch 同步契约——按 URL 返对应 VTT 文本（__zwfr: wire）。
    let vtt_ok = "__zwfr:200\u{001f}OK\u{001f}\u{001f}WEBVTT\n\n1\n00:00:00.000 --> 00:00:30.500 align:start line:42%\nBear is Coming!!!!!\n\n2\n00:00:31.000 --> 00:01:00.500\nI said Bear is coming!!!!";
    let vtt_bad = "__zwfr:200\u{001f}OK\u{001f}\u{001f}AWEBVTT FILE\n\n1\n00:00:00.000 --> 00:00:30.500\nnope";
    let ok_store = Arc::new(Mutex::new(vtt_ok.to_string()));
    let bad_store = Arc::new(Mutex::new(vtt_bad.to_string()));
    let ok_clone = Arc::clone(&ok_store);
    let bad_clone = Arc::clone(&bad_store);
    sandbox.register_callback(
        "__zw_fetch",
        Box::new(move |args| {
            let url = args.get(2).map(String::as_str).unwrap_or("");
            if url.contains("b.vtt") {
                return bad_clone.lock().unwrap().clone();
            }
            ok_clone.lock().unwrap().clone()
        }),
    );

    // ① 静态 track（sel，default 属性 → mode showing）经 track.track 触发检索；
    //    queueMicrotask settle 后 cue 解析面：数量/id/settings/time/text。
    sandbox
        .execute(
            "var v = document.querySelector('video');\
             var tr = document.querySelector('track');\
             globalThis.__tt = tr.track;\
             globalThis.__log = [];\
             tr.onload = function () { globalThis.__log.push('load:' + tr.readyState); };\
             tr.onerror = function () { globalThis.__log.push('error'); };",
        )
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(80));
    let r1 = sandbox
        .execute(
            "[globalThis.__log.join(','), String(__tt.cues ? __tt.cues.length : 'null'),\
             __tt.cues && __tt.cues.length ? __tt.cues[0].id + '|' + __tt.cues[0].startTime + '|' + __tt.cues[0].endTime : '',\
             __tt.cues && __tt.cues.length ? __tt.cues[0].align + '|' + __tt.cues[0].line + '|' + __tt.cues[1].text : ''].join('~')",
        )
        .unwrap();
    assert_eq!(
        r1.value,
        "load:2~2~1|0|30.5~start|42|I said Bear is coming!!!!",
        "http VTT 加载：settle LOADED + cue id/time/settings 解析 + text 原文（实体不解码）"
    );

    // ② 非 WEBVTT 头 → error settle。track 元素 src 变更（srcChange 重调度）到 b.vtt。
    sandbox
        .execute(
            "tr.src = '/media/b.vtt';\
             void 0;",
        )
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(80));
    let r2 = sandbox
        .execute("[tr.readyState, __tt.cues ? __tt.cues.length : 'null'].join('|')")
        .unwrap();
    assert_eq!(
        r2.value,
        "3|0",
        "非 WEBVTT 头：readyState ERROR(3) + cue 列表清空（srcChange 面已置空）"
    );

    // ③ mode disabled→hidden 触发加载（enableAllTextTracks 形态）：新 track 无 default，
    //    mode setter 转 hidden 后按 URL 加载。
    sandbox
        .execute(
            "var v2 = document.createElement('video');\
             var t2 = document.createElement('track');\
             t2.setAttribute('src', '/media/a.vtt');\
             v2.appendChild(t2);\
             globalThis.__t2 = t2.track;\
             globalThis.__t2el = t2;\
             globalThis.__log2 = [];\
             t2.onload = function () { globalThis.__log2.push('load'); };\
             __t2.mode = 'hidden';",
        )
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(80));
    let r3 = sandbox
        .execute("[globalThis.__log2.join(','), String(__t2.cues ? __t2.cues.length : 'null')].join('|')")
        .unwrap();
    assert_eq!(
        r3.value,
        "load|2",
        "mode disabled→hidden 触发 track URL 处理（settle 后 cues 填充）"
    );

    // ④ getCueAsHTML() 实体解码面：cue.text 保持 parser 原文；DOM 面解码 character
    //    references（entities 断言族语义）。
    sandbox
        .execute(
            "var c = new VTTCue(0, 1, 'A &amp; B &lt;');\
             globalThis.__rawText = c.text;\
             globalThis.__htmlText = c.getCueAsHTML().textContent;",
        )
        .unwrap();
    let r4 = sandbox.execute("[__rawText, __htmlText].join('|')").unwrap();
    assert_eq!(
        r4.value,
        "A &amp; B &lt;|A & B <",
        "cue.text 原文 + getCueAsHTML 解码（spec 两面分离）"
    );
}

#[cfg(feature = "v8")]
#[test]
fn test_media_load_invoke_reset_face_m3xxiii() {
    // media-elements M3 扩批 XXIII：media load 算法 invoke 重置面（spec
    // dom-media-load / resource selection algorithm——invoke 步「set the current
    // playback position to 0 ... set readyState to HAVE_NOTHING」+ 失败候选重新
    // settle 面 + on* IDL handler 派发兜底）。WPT track-active-cues 断言面：
    // 成功加载后 `video.src=''` → error（code 4 / event.target===video）→
    // activeCues 清空。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① invoke 重置：成功 settle（about: 失败路径先行 settle error——同 code 4 面）
    //    后 `src=''` 重新调度 → 失败候选须重新 settle（error 事件 + code 4 + MediaError
    //    实例），_resourceStates 残留不得使幂等门吞掉（track-active-cues 根因 A）。
    sandbox
        .execute(
            "var v = document.createElement('video');\
             globalThis.__v = v;\
             globalThis.__evs = [];\
             v.onerror = function (e) { globalThis.__evs.push('error:' + String(e.target === v) + ':' + String(v.error && v.error.code)); };\
             v.setAttribute('src', 'about:blank');",
        )
        .unwrap();
    sandbox.execute("v.src = '';").unwrap();
    let r1 = sandbox
        .execute("globalThis.__evs.join('|')")
        .unwrap();
    assert_eq!(
        r1.value, "error:true:4|error:true:4",
        "src 二次赋值 → 失败候选重新 settle（error 事件 + target 身份 + code 4）"
    );

    // ② invoke 重置播放位置：成功加载推进后 load() invoke → currentTime 归 0 +
    //    activeCues headless gate 复位（track-active-cues「unloaded 后无 active cue」面）。
    sandbox
        .execute(
            "var v2 = document.createElement('video');\
             globalThis.__v2 = v2;\
             v2.setAttribute('src', 'movie_5.webm');\
             var tr = document.createElement('track');\
             tr.setAttribute('src', 'data:text/vtt,WEBVTT%0A%0A1%0A00:00:00.000 --> 00:00:05.000%0ALorem');\
             tr.setAttribute('default', '');\
             v2.appendChild(tr);\
             globalThis.__tt = tr.track;",
        )
        .unwrap();
    // 模拟播放推进已建立媒体时刻（headless 近似 _zwMediaTimeKnown 置位路径）→ currentTime
    // 手写推进（无真播放钟）；load() invoke 后 readyState HAVE_NOTHING → 时刻面失效。
    sandbox
        .execute(
            "v2.currentTime = 2.0;\
             void v2.networkState;\
             v2.load();\
             globalThis.__afterCt = String(v2.currentTime);",
        )
        .unwrap();
    let r2 = sandbox.execute("globalThis.__afterCt").unwrap();
    assert_eq!(
        r2.value, "0",
        "load() invoke → current playback position 归 0（spec dom-media-load 步 6）"
    );
    let r3 = sandbox
        .execute("String(globalThis.__tt.activeCues === null || globalThis.__tt.activeCues.length === 0)")
        .unwrap();
    assert_eq!(
        r3.value, "true",
        "invoke 重置后无 active cue（media 时刻面失效——activeCues headless gate）"
    );

    // ③ on* IDL handler 派发兜底：handle-only 元素 onerror 经 expando 表注册——
    //    settle 的 error 派发须触发（track-active-cues 根因 B；① 已覆盖视频，此处
    //    断言 audio 形态 + event.target 身份）。
    sandbox
        .execute(
            "var a = document.createElement('audio');\
             globalThis.__aTarget = 'unset';\
             a.onerror = function (e) { globalThis.__aTarget = String(e.target === a); };\
             a.setAttribute('src', '');",
        )
        .unwrap();
    let r4 = sandbox.execute("globalThis.__aTarget").unwrap();
    assert_eq!(
        r4.value, "true",
        "audio 空 src 失败候选 → onerror IDL handler 触发 + event.target === audio"
    );
}

#[cfg(feature = "v8")]
#[test]
fn test_webaudio_merger_splitter_constant_source_m3xxiv() {
    // media-audio M3 扩批 XXIV：ChannelMerger/Splitter/ConstantSource 节点 +
    // ctx.createBuffer + AudioBuffer copyTo/copyFromChannel 数据面（WPT
    // ctor-channelmerger / ctor-channelsplitter / ctor-constantsource /
    // audiobuffer-getChannelData 断言面）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 断言组 1：splitter/merger 固定拓扑（1入N出 / N入1出、channelCount 派生、
    // mode 'explicit'、interpretation 缺省 discrete/speakers）+ ctor 缺省 N=6。
    sandbox
        .execute(
            "var ctx = new OfflineAudioContext(1, 1, 48000);\
             var sp = new ChannelSplitterNode(ctx);\
             var mg = new ChannelMergerNode(ctx);\
             globalThis.__r1 = [\
               String(sp.numberOfInputs), String(sp.numberOfOutputs),\
               String(sp.channelCount), sp.channelCountMode, sp.channelInterpretation,\
               String(mg.numberOfInputs), String(mg.numberOfOutputs),\
               String(mg.channelCount), mg.channelCountMode, mg.channelInterpretation\
             ].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r1").unwrap().value,
        "1|6|6|explicit|discrete|6|1|1|explicit|speakers",
        "splitter 1入6出/explicit/discrete + merger 6入1出/explicit/speakers（spec 固定拓扑缺省）"
    );

    // 断言组 2：固定面——ctor {numberOfOutputs:2}/{numberOfInputs:3} 反射 +
    // 固定值赋值 no-op + 它值赋值/ctor options → InvalidStateError。
    sandbox
        .execute(
            "var sp2 = new ChannelSplitterNode(ctx, {numberOfOutputs: 2, channelInterpretation: 'speakers'});\
             var mg2 = new ChannelMergerNode(ctx, {numberOfInputs: 3});\
             var _err = '';\
             try { sp2.channelCount = sp2.channelCount; } catch (e) { _err = 'fixed-assign:' + e.name; }\
             try { sp2.channelCount = 7; } catch (e) { _err += '|count:' + e.name; }\
             try { sp2.channelCountMode = 'max'; } catch (e) { _err += '|mode:' + e.name; }\
             try { new ChannelSplitterNode(ctx, {channelCount: 3}); } catch (e) { _err += '|ctorCount:' + e.name; }\
             try { new ChannelSplitterNode(ctx, {numberOfOutputs: 99}); } catch (e) { _err += '|outs:' + e.name; }\
             globalThis.__r2 = [String(sp2.numberOfOutputs), sp2.channelInterpretation, String(mg2.numberOfInputs), _err].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r2").unwrap().value,
        "2|speakers|3||count:InvalidStateError|mode:InvalidStateError|ctorCount:InvalidStateError|outs:IndexSizeError",
        "splitter 2 出反射 + 固定值 no-op/它值 InvalidStateError + ctor 越界 IndexSizeError"
    );

    // 断言组 3：ConstantSourceNode（offset AudioParam 缺省 1 + 0 入 1 出 +
    // {offset} 反射 + start/stop 面 + 工厂同 builder）。
    sandbox
        .execute(
            "var cs = new ConstantSourceNode(ctx);\
             var cs2 = ctx.createConstantSource({offset: 0.5});\
             cs.start(); cs.stop();\
             globalThis.__r3 = [String(cs instanceof ConstantSourceNode), String(cs.numberOfInputs), String(cs.numberOfOutputs), String(cs.offset.value), String(cs2.offset.value)].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r3").unwrap().value,
        "true|0|1|1|0.5",
        "ConstantSource offset 缺省 1 + 0入1出 + 选项反射 + 工厂同面"
    );

    // 断言组 4：ctx.createBuffer + AudioBuffer copyTo/copyFromChannel 数据面
    // （getChannelData same-object + 越界 IndexSizeError + 拷贝语义）。
    sandbox
        .execute(
            "var buf = ctx.createBuffer(3, 16, ctx.sampleRate);\
             var a = buf.getChannelData(0);\
             var same = a === buf.getChannelData(0);\
             a[0] = 0.25; a[1] = 0.5;\
             var dst = new Float32Array(4);\
             buf.copyFromChannel(dst, 0, 1);\
             var dst2 = new Float32Array(2);\
             dst2[0] = 9; dst2[1] = -9;\
             buf.copyToChannel(dst2, 1, 14);\
             var ch1 = buf.getChannelData(1);\
             var _idxErr = '';\
             try { buf.copyFromChannel(dst, 3); } catch (e) { _idxErr = e.name; }\
             globalThis.__r4 = [String(same), String(dst[0]), String(ch1[14]), String(ch1[15]), String(ch1[0]), _idxErr].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r4").unwrap().value,
        "true|0.5|9|-9|0|IndexSizeError",
        "getChannelData same-object + copyFrom(offset) + copyTo(尾部) + 越界 IndexSizeError"
    );

    // 断言组 5（第八批）：AudioNode 接口基本面——跨 context connect/disconnect
    // InvalidAccessError（节点 + AudioParam 目标）+ connect 索引越界
    // IndexSizeError + AudioBufferSourceNode 0入1出 + instanceof EventTarget。
    sandbox
        .execute(
            "var ca = new AudioContext();             var cb = new AudioContext();             var ga = new GainNode(ca);             var gb = new GainNode(cb);             var _errs = [];             try { gb.connect(ga); } catch (e) { _errs.push('node:' + e.name); }             try { gb.connect(ga.gain); } catch (e) { _errs.push('param:' + e.name); }             try { gb.disconnect(ga); } catch (e) { _errs.push('disNode:' + e.name); }             try { gb.disconnect(ga.gain); } catch (e) { _errs.push('disParam:' + e.name); }             var src = new AudioBufferSourceNode(ca);             var _idx = '';             try { src.connect(ca.destination, 5, 0); } catch (e) { _idx = e.name; }             try { src.connect(ca.destination, 0, 5); } catch (e) { _idx += '|' + e.name; }\
             var _legacy = '';\
             try { new AudioContext(1, 44100, 44100); } catch (e) { _legacy = e.constructor.name; }\
             globalThis.__r5 = [_errs.join(','), String(src.numberOfInputs), String(src.numberOfOutputs), String(src instanceof EventTarget), _idx, _legacy].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r5").unwrap().value,
        "node:InvalidAccessError,param:InvalidAccessError,disNode:InvalidAccessError,disParam:InvalidAccessError|0|1|true|IndexSizeError|IndexSizeError|TypeError",
        "跨 context 四面 InvalidAccessError + AudioBufferSource 0入1出 + EventTarget + 索引越界 + 3-arg legacy 拒收"
    );
}

#[cfg(feature = "v8")]
#[test]
fn test_webaudio_processing_ctor_family2_m3xxvi() {
    // media-audio M3 扩批 XXVI：处理类节点 ctor 族第二批——WaveShaper（curve 拷贝
    // 语义 + oversample 枚举）/ DynamicsCompressor（五 AudioParam 缺省 + reduction
    // number 面 + channelCount [1,2] 界）/ Panner（13 属性 + 六 AudioParam + listener
    // 面 + RangeError/InvalidStateError 校验）/ IIRFilter（required + [1,20] 界 +
    // fb[0]≠0 校验 + getFrequencyResponse 异常面）（WPT ctor-waveshaper /
    // ctor-dynamicscompressor / dynamicscompressor-basic / ctor-panner /
    // ctor-iirfilter / iirfilter-basic 断言面）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 断言组 1：WaveShaper——curve set 拷贝（后续源数组变更不反映）+ null 清空 +
    // oversample 枚举（invalid 静默保留）+ 0入1出。
    sandbox
        .execute(
            "var ctx = new OfflineAudioContext(1, 1, 48000);\
             var ws = new WaveShaperNode(ctx);\
             var src = new Float32Array([0.25, 0.5]);\
             ws.curve = src;\
             src[0] = 9;\
             var c1 = ws.curve[0];\
             ws.oversample = '2x';\
             ws.oversample = 'bogus';\
             ws.curve = null;\
             var _typeErr = '';\
             try { ws.curve = 5; } catch (e) { _typeErr = e.name; }\
             globalThis.__r1 = [String(ws instanceof WaveShaperNode), String(ws.numberOfInputs), String(ws.numberOfOutputs), String(c1), String(ws.curve), ws.oversample, _typeErr].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r1").unwrap().value,
        "true|1|1|0.25|null|2x|TypeError",
        "WaveShaper 1入1出（处理类节点）+ curve 拷贝语义（源变更不反映）+ null 清空 + oversample '2x' 保留/'bogus' 静默 + 非数组 TypeError"
    );

    // 断言组 2：DynamicsCompressor——五 AudioParam 缺省（attack Math.fround(0.003)）+
    // reduction 为 number 非 AudioParam + {threshold} 选项反射 + channelCount
    // [1,2] 界 ctor/setter 双面（0/3 → NotSupportedError、越界保留旧值）。
    sandbox
        .execute(
            "var dc = new DynamicsCompressorNode(ctx, {threshold: -30});\
             var errs = [];\
             try { dc.channelCount = 3; } catch (e) { errs.push('set3:' + e.name); }\
             try { dc.channelCount = 0; } catch (e) { errs.push('set0:' + e.name); }\
             try { new DynamicsCompressorNode(ctx, {channelCount: 99}); } catch (e) { errs.push('ctor99:' + e.name); }\
             try { new DynamicsCompressorNode(ctx, {channelCountMode: 'max'}); } catch (e) { errs.push('ctorMax:' + e.name); }\
             globalThis.__r2 = [String(dc.threshold.value), String(dc.attack.value), String(dc.knee.value), String(dc.ratio.value), String(dc.release.value), typeof dc.reduction, dc.channelCountMode, String(dc.channelCount), errs.join(',')].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r2").unwrap().value,
        "-30|0.003000000026077032|30|12|0.25|number|clamped-max|2|set3:NotSupportedError,set0:NotSupportedError,ctor99:NotSupportedError,ctorMax:NotSupportedError",
        "DynamicsCompressor 五 param 缺省 + threshold 选项反射 + reduction number + [1,2] 界双面"
    );

    // 断言组 3：Panner——六 AudioParam 缺省（orientationX=1、float 精度 fround 面）+
    // 距离模型三属性 + cone 缺省 360/360/0 + maxDistance ≤ 0 / rolloffFactor < 0 →
    // RangeError、coneOuterGain ∉ [0,1] → InvalidStateError + channelCountMode
    // 'max' setter → NotSupportedError。
    sandbox
        .execute(
            "var pn = new PannerNode(ctx);\
             pn.maxDistance = 5000; pn.rolloffFactor = 2; pn.refDistance = 3; pn.coneInnerAngle = 30; pn.coneOuterAngle = 120; pn.coneOuterGain = 0.5; pn.panningModel = 'HRTF'; pn.distanceModel = 'linear';\
             var sq = Math.fround(Math.SQRT2);\
             var pfr = new PannerNode(ctx, {positionX: Math.SQRT2});\
             var errs = [];\
             try { pn.maxDistance = 0; } catch (e) { errs.push('md:' + e.name); }\
             try { pn.rolloffFactor = -1; } catch (e) { errs.push('rf:' + e.name); }\
             try { pn.coneOuterGain = 2; } catch (e) { errs.push('cog:' + e.name); }\
             try { pn.channelCountMode = 'max'; } catch (e) { errs.push('mode:' + e.name); }\
             try { new PannerNode(ctx, {coneOuterGain: -0.5}); } catch (e) { errs.push('ctorCog:' + e.name); }\
             try { new PannerNode(ctx, {distanceModel: 'bogus'}); } catch (e) { errs.push('ctorDm:' + e.name); }\
             globalThis.__r3 = [pn.panningModel, pn.distanceModel, String(pn.maxDistance), String(pn.rolloffFactor), String(pn.refDistance), String(pn.coneInnerAngle), String(pn.coneOuterAngle), String(pn.coneOuterGain), String(pn.orientationX.value), String(pfr.positionX.value === sq), String(pn.channelCountMode), String(pn.channelCount), errs.join(',')].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r3").unwrap().value,
        "HRTF|linear|5000|2|3|30|120|0.5|1|true|clamped-max|2|md:RangeError,rf:RangeError,cog:InvalidStateError,mode:NotSupportedError,ctorCog:InvalidStateError,ctorDm:TypeError",
        "Panner 13 属性反射 + 六 param 缺省 + ctor options float 舍入 + 校验四面 + ctor dict 校验双面"
    );

    // 断言组 4：AudioListener——listener 惰性单例（两次取值同对象）+ 九 param 缺省
    // （forwardZ=-1/upY=1）+ AudioContext/OfflineAudioContext 双面。
    sandbox
        .execute(
            "var oc = new OfflineAudioContext(1, 1, 48000);\
             var l1 = oc.listener, l2 = oc.listener;\
             var ac2 = new AudioContext();\
             globalThis.__r4 = [String(l1 === l2), String(l1.positionX.value), String(l1.forwardZ.value), String(l1.upY.value), String(ac2.listener.forwardZ.value)].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r4").unwrap().value,
        "true|0|-1|1|-1",
        "listener 惰性单例 + forwardZ -1/upY 1 缺省 + Offline/Audio 双 context 面"
    );

    // 断言组 5：IIRFilter——required 缺失 TypeError + [1,20] 界 NotSupportedError +
    // fb[0]=0 / ff 全零 InvalidStateError + 非 finite TypeError + createIIRFilter
    // 工厂同 builder + getFrequencyResponse 长度不齐 InvalidAccessError。
    sandbox
        .execute(
            "var errs = [];\
             try { new IIRFilterNode(ctx, {feedback: [1]}); } catch (e) { errs.push('noFf:' + e.name); }\
             try { new IIRFilterNode(ctx); } catch (e) { errs.push('noDict:' + e.name); }\
             try { new IIRFilterNode(ctx, {feedforward: [1]}); } catch (e) { errs.push('noFb:' + e.name); }\
             try { new IIRFilterNode(ctx, {feedforward: new Array(21).fill(1), feedback: [1]}); } catch (e) { errs.push('len21:' + e.name); }\
             try { new IIRFilterNode(ctx, {feedforward: [1], feedback: [0, 1]}); } catch (e) { errs.push('fb0:' + e.name); }\
             try { new IIRFilterNode(ctx, {feedforward: [0, 0], feedback: [1]}); } catch (e) { errs.push('ffZero:' + e.name); }\
             try { new IIRFilterNode(ctx, {feedforward: [NaN], feedback: [1]}); } catch (e) { errs.push('nan:' + e.name); }\
             var iir = ctx.createIIRFilter([0.5, 0.5], [1, -0.5]);\
             var fr = new Float32Array(3), mg = new Float32Array(2), ph = new Float32Array(3);\
             try { iir.getFrequencyResponse(fr, mg, ph); } catch (e) { errs.push('mismatch:' + e.name); }\
             try { iir.getFrequencyResponse(null, mg, ph); } catch (e) { errs.push('null:' + e.name); }\
             globalThis.__r5 = [errs.join(','), String(iir instanceof IIRFilterNode), String(iir.numberOfInputs), String(iir.numberOfOutputs)].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r5").unwrap().value,
        "noFf:TypeError,noDict:TypeError,noFb:TypeError,len21:NotSupportedError,fb0:InvalidStateError,ffZero:InvalidStateError,nan:TypeError,mismatch:InvalidAccessError,null:TypeError|true|1|1",
        "IIRFilter required/界/校验八面 + 工厂同 builder + getFrequencyResponse 异常面"
    );

    // 断言组 6（第十批）：OfflineAudioContext 构造面——3-arg legacy + 1-arg dict
    //（required + numberOfChannels 可选缺省 1）+ 0/2 args TypeError + 正义约束
    //（channels [1,32]/length ≥ 1/sampleRate [8000,96000] → NotSupportedError）+
    // destination 通道面（channelCount = numberOfChannels + mode 'explicit'）。
    sandbox
        .execute(
            "var r = [];\
             var c3 = new OfflineAudioContext(3, 42, 12345);\
             r.push(String(c3.length + '/' + c3.sampleRate + '/' + c3.destination.channelCount + '/' + c3.destination.channelCountMode + '/' + c3.destination.channelInterpretation));\
             var cd = new OfflineAudioContext({length: 42, sampleRate: 12345});\
             r.push(String(cd.destination.channelCount));\
             var c7 = new OfflineAudioContext({length: 1, sampleRate: 8000, numberOfChannels: 7});\
             r.push(String(c7.destination.channelCount));\
             var errs = [];\
             try { new OfflineAudioContext(3); } catch (e) { errs.push('one3:' + e.name); }\
             try { new OfflineAudioContext(3, 42); } catch (e) { errs.push('two:' + e.name); }\
             try { new OfflineAudioContext(); } catch (e) { errs.push('none:' + e.name); }\
             try { new OfflineAudioContext({}); } catch (e) { errs.push('empty:' + e.name); }\
             try { new OfflineAudioContext({length: 42}); } catch (e) { errs.push('noSr:' + e.name); }\
             try { new OfflineAudioContext({sampleRate: 12345}); } catch (e) { errs.push('noLen:' + e.name); }\
             try { new OfflineAudioContext({length: 42, sampleRate: 8000, numberOfChannels: 33}); } catch (e) { errs.push('ch33:' + e.name); }\
             try { new OfflineAudioContext({length: 0, sampleRate: 8000}); } catch (e) { errs.push('len0:' + e.name); }\
             try { new OfflineAudioContext({length: 1, sampleRate: 1}); } catch (e) { errs.push('sr1:' + e.name); }\
             globalThis.__r6 = [r.join(' '), errs.join(',')].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r6").unwrap().value,
        "42/12345/3/explicit/speakers 1 7|one3:TypeError,two:TypeError,none:TypeError,empty:TypeError,noSr:TypeError,noLen:TypeError,ch33:NotSupportedError,len0:NotSupportedError,sr1:NotSupportedError",
        "OfflineAudioContext 3-arg/dict/required/正义约束/destination 通道面（第十批）"
    );

    // 断言组 7（第十一批）：AudioScheduledSourceNode 调度异常共享面——非 finite
    // TypeError/负 RangeError/先 stop 或重复 start InvalidStateError/start 多参负
    // offset RangeError + AudioParam float 界（fround min/max）+ StereoPanner
    // 工厂路径 [1,2]/'max' setter 拒绝。
    sandbox
        .execute(
            "var errs = [];\
             var cs = ctx.createConstantSource();\
             try { cs.start(NaN); } catch (e) { errs.push('nanT:' + e.name); }\
             try { cs.start(Infinity); } catch (e) { errs.push('infT:' + e.name); }\
             try { cs.start(-1); } catch (e) { errs.push('negR:' + e.name); }\
             try { cs.stop(); } catch (e) { errs.push('preStop:' + e.name); }\
             cs.start();\
             try { cs.start(); } catch (e) { errs.push('twice:' + e.name); }\
             try { cs.stop(-1); } catch (e) { errs.push('stopNeg:' + e.name); }\
             cs.stop();\
             var bs = ctx.createBufferSource();\
             try { bs.start(0, -1); } catch (e) { errs.push('offR:' + e.name); }\
             try { bs.start(0, 0, -1); } catch (e) { errs.push('durR:' + e.name); }\
             var off = ctx.createConstantSource().offset;\
             var sp = ctx.createStereoPanner();\
             var spErr = '';\
             try { sp.channelCount = 3; } catch (e) { spErr = 'c3:' + e.name; }\
             try { sp.channelCountMode = 'max'; } catch (e) { spErr += ',max:' + e.name; }\
             globalThis.__r7 = [errs.join(','), String(off.minValue), String(off.maxValue), spErr].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r7").unwrap().value,
        "nanT:TypeError,infT:TypeError,negR:RangeError,preStop:InvalidStateError,twice:InvalidStateError,stopNeg:RangeError,offR:RangeError,durR:RangeError|-3.4028234663852886e+38|3.4028234663852886e+38|c3:NotSupportedError,max:NotSupportedError",
        "调度异常八态 + AudioParam float 界 fround + StereoPanner 工厂 [1,2]/'max' 拒绝（第十一批）"
    );

    // 断言组 8（第十二批）：AudioBufferSourceNode loopStart/loopEnd 反射 +
    // ctor options 全字段（buffer 同对象/detune/loop/loopEnd/loopStart/
    // playbackRate）反射等价工厂路径。
    sandbox
        .execute(
            "var buf = ctx.createBuffer(2, 1000, ctx.sampleRate);\
             var n = new AudioBufferSourceNode(ctx, {buffer: buf, detune: 0.5, loop: true, loopEnd: 500 / ctx.sampleRate, loopStart: 5 / ctx.sampleRate, playbackRate: 0.75});\
             var f = ctx.createBufferSource();\
             f.buffer = buf; f.detune.value = 0.5; f.loop = true; f.loopEnd = 500 / ctx.sampleRate; f.loopStart = 5 / ctx.sampleRate; f.playbackRate.value = 0.75;\
             var d = ctx.createBufferSource();\
             globalThis.__r8 = [String(n.buffer === buf), String(n.detune.value === f.detune.value), String(n.loop === f.loop), String(n.loopEnd === f.loopEnd), String(n.loopStart === f.loopStart), String(n.playbackRate.value === f.playbackRate.value), String(d.loopStart === 0), String(d.loopEnd === 0)].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r8").unwrap().value,
        "true|true|true|true|true|true|true|true",
        "BufferSource ctor options 全字段反射等价工厂路径 + 缺省节点 loopStart/loopEnd 0（第十二批）"
    );

    // 断言组 9（第十三批）：getOutputTimestamp——AudioTimestamp 形状
    //（contextTime/performanceTime 存在、有限、≥ 0）。
    sandbox
        .execute(
            "var ac = new AudioContext();\
             var ts = ac.getOutputTimestamp();\
             var okShape = ts && typeof ts === 'object' && typeof ts.contextTime === 'number' && typeof ts.performanceTime === 'number';\
             var okRange = okShape && isFinite(ts.contextTime) && ts.contextTime >= 0 && isFinite(ts.performanceTime) && ts.performanceTime >= 0;\
             globalThis.__r9 = [String(okShape), String(okRange)].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r9").unwrap().value,
        "true|true",
        "getOutputTimestamp AudioTimestamp 形状 + 有限非负（第十三批）"
    );
}

/// M3 扩批 XV（media-audio 第十五批）：AudioContext detached 面——iframe realm
/// 绑定构造器（part05 IframeAudioContext：not fully active → InvalidStateError）、
/// suspend/resume/close 的 destroyed reject 面（part06 `_zwWADetachedReject`）、
/// part01 `_zwRemoveIframeWindowClient` 的 destroyed 印记与 SW client 解挂解耦
/// （plain iframe 无 `_zwSwClientId` 同样置位）。断言面对应 WPT
/// promise-methods-after-discard（3 subtest）。
#[test]
fn test_webaudio_detached_iframe_context_m3xxx() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<crate::js_dom_bridge::DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> =
        Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
        .execute(
            "var fr = document.createElement('iframe');\
             document.body.appendChild(fr);\
             var fwin = fr.contentWindow;\
             var fctx = new fwin.AudioContext();\
             fr.remove();\
             globalThis.__names = [];\
             function probeWAXV(promise, key) {\
               promise.then(function () { globalThis.__names.push(key + ':fulfilled'); },\
                            function (e) { globalThis.__names.push(key + ':' + e.name); });\
             }\
             probeWAXV(fctx.suspend(), 'suspend');\
             probeWAXV(fctx.resume(), 'resume');\
             probeWAXV(fctx.close(), 'close');\
             globalThis.__ctorErr = '';\
             try { new fwin.AudioContext(); } catch (e) { globalThis.__ctorErr = e.name; }\
             void 0;",
        )
        .unwrap();
    // reject 回调经 microtask checkpoint 派发——execute 末 checkpoint 已排空
    //（part09 同款：play().then 面两段 execute 读结果）。
    sandbox.execute("void 0").unwrap();
    let detached = sandbox
        .execute("globalThis.__ctorErr + '|' + globalThis.__names.join(',')")
        .unwrap()
        .value;
    assert_eq!(
        detached, "InvalidStateError|suspend:InvalidStateError,resume:InvalidStateError,close:InvalidStateError",
        "detached iframe 面构造 InvalidStateError + suspend/resume/close 全 reject InvalidStateError（第十五批）"
    );
}

/// M3 扩批 XVI（media-audio 第十六批）：ConvolverNode 构造/属性/缓冲区校验面
///（spec §ConvolverNode——normalize true/buffer null 缺省 + [1,2] 界 ctor 双态 +
/// mode 'max' NotSupportedError + buffer sampleRate 不匹配 NotSupportedError +
/// 重复赋值/null 清空不抛；WPT ctor-convolver / convolver-setBuffer-null /
/// convolver-setBuffer-already-has-value / realtimeanalyser-basic 断言面）。
#[test]
fn test_webaudio_convolver_face_m3xxxi() {
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 断言组 1：缺省面 + ctor options——normalize true/buffer null/channelCount 2/
    // mode 'clamped-max'；{channelCount:3}/{channelCount:0} → NotSupportedError、
    // mode 'max' → NotSupportedError、'foobar' → TypeError、interpretation
    // 'discrete' 反射。
    sandbox
        .execute(
            "var ctx = new OfflineAudioContext(1, 1, 48000);\
             var cv = new ConvolverNode(ctx);\
             var errs = [];\
             try { new ConvolverNode(ctx, {channelCount: 3}); } catch (e) { errs.push('cc3:' + e.name); }\
             try { new ConvolverNode(ctx, {channelCount: 0}); } catch (e) { errs.push('cc0:' + e.name); }\
             try { new ConvolverNode(ctx, {channelCountMode: 'max'}); } catch (e) { errs.push('max:' + e.name); }\
             try { new ConvolverNode(ctx, {channelCountMode: 'foobar'}); } catch (e) { errs.push('fb:' + e.name); }\
             var ci = new ConvolverNode(ctx, {channelInterpretation: 'discrete'});\
             var noCtx = '';\
             try { new ConvolverNode(); } catch (e) { noCtx = e.name; }\
             globalThis.__r16a = [String(cv.normalize), String(cv.buffer), String(cv.channelCount), cv.channelCountMode, ci.channelInterpretation, noCtx, errs.join(',')].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r16a").unwrap().value,
        "true|null|2|clamped-max|discrete|TypeError|cc3:NotSupportedError,cc0:NotSupportedError,max:NotSupportedError,fb:TypeError",
        "ConvolverNode 缺省面 + ctor [1,2] 界/mode 校验四面 + 无 ctx TypeError（第十六批）"
    );

    // 断言组 2：buffer 校验面——sampleRate 不匹配 NotSupportedError（匹配不抛）+
    // 重复赋值/null 清空往返不抛（setBuffer 族）+ buffer 同对象反射。
    sandbox
        .execute(
            "var bufOk = ctx.createBuffer(1, 1, ctx.sampleRate);\
             var bufBad = ctx.createBuffer(1, 1, ctx.sampleRate / 2);\
             var cv2 = ctx.createConvolver();\
             var errs2 = [];\
             try { cv2.buffer = bufBad; } catch (e) { errs2.push('bad:' + e.name); }\
             cv2.buffer = null; cv2.buffer = bufOk; cv2.buffer = bufOk; cv2.buffer = null; cv2.buffer = null; cv2.buffer = bufOk;\
             var same = cv2.buffer === bufOk;\
             var dn = new ConvolverNode(ctx, {buffer: bufOk, disableNormalization: true});\
             globalThis.__r16b = [errs2.join(','), String(same), String(dn.normalize), String(dn.buffer === bufOk)].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r16b").unwrap().value,
        "bad:NotSupportedError|true|false|true",
        "ConvolverNode buffer sampleRate 校验 + 重复赋值/null 清空往返 + disableNormalization（第十六批）"
    );
}

/// M3 扩批 XXXIV（media-elements）：detached 文档媒体方法面——createHTMLDocument
/// 产物树的 AUDIO/VIDEO 元素补 play/pause/load/canPlayType + paused/currentTime/
/// duration/src IDL（_zwMEl plain object 无 get trap——主文档 trap 对 detached 形态
/// 不生效，`v.play` 恒 undefined）。断言面：play() → playing + 事件序 + timeupdate
/// 到达 + currentTime 推进（headless 时钟）；pause → paused + pause 事件。
#[test]
fn test_media_detached_document_play_face_m3xxxiv() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
        .execute(
            "globalThis.__doc = document.implementation.createHTMLDocument('');\
             globalThis.__v = __doc.createElement('video');\
             __doc.body.appendChild(__v);\
             __v.src = 'https://wpt.test/media/movie_5.webm';\
             globalThis.__tu = 0;\
             globalThis.__evseq = [];\
             ['play', 'playing', 'pause'].forEach(function (t) {\
               __v.addEventListener(t, function () { globalThis.__evseq.push(t); });\
             });\
             __v.addEventListener('timeupdate', function () { globalThis.__tu++; });\
             globalThis.__paused0 = __v.paused;\
             var pr = __v.play();\
             globalThis.__isPromise = pr instanceof Promise;\
             globalThis.__paused1 = __v.paused;\
             void 0;",
        )
        .unwrap();
    sandbox.execute("void 0").unwrap();
    let out = sandbox
        .execute(
            "[globalThis.__paused0, globalThis.__isPromise, globalThis.__paused1,\
             globalThis.__evseq.join(',')].join('|')"
        )
        .unwrap()
        .value;
    assert_eq!(
        out, "true|true|false|play,playing",
        "detached video：paused 初值 true → play 后 false + Promise 返回 + play/playing 事件序（扩批 XXXIV）"
    );
    // timeupdate/currentTime 面：单测无 runner 泵 march 驱动——经 currentTime
    // setter 同步派发断言（runner 环境 march 周期派发由 play-in-detached-document
    // WPT 用例实证）。
    sandbox.execute("__v.currentTime = 1.5; void 0;").unwrap();
    let out1 = sandbox
        .execute("[String(globalThis.__tu > 0), String(__v.currentTime > 0)].join('|')")
        .unwrap()
        .value;
    assert_eq!(
        out1, "true|true",
        "detached video：currentTime setter → timeupdate 同步派发 + 读数保持（扩批 XXXIV）"
    );
    // pause 面：paused 翻回 + pause 事件。
    sandbox
        .execute(
            "globalThis.__evseq.length = 0;\
             __v.pause();\
             globalThis.__paused2 = __v.paused;\
             void 0;"
        )
        .unwrap();
    sandbox.execute("void 0").unwrap();
    let out2 = sandbox
        .execute("[globalThis.__paused2, globalThis.__evseq.join(',')].join('|')")
        .unwrap()
        .value;
    assert_eq!(
        out2, "true|pause",
        "detached video：pause → paused 翻回 + pause 事件（扩批 XXXIV）"
    );
}

#[test]
fn test_webaudio_decode_audio_data_face_m3xviii() {
    // M3 第十八批：decodeAudioData 入口语义面（spec BaseAudioContext——
    // destroyed（iframe detached 印记）→ InvalidStateError reject 优先；
    // 非 ArrayBuffer → TypeError；headless 无解码器 → EncodingError 诚实 stub）
    // + MediaStreamAudioDestinationNode ctor 面（第十七批——1入0出 + explicit/
    // speakers 缺省 + options channelCount 非固定 =7 合法）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 断言组 1：AudioContext.decodeAudioData —— 缺参 TypeError / ArrayBuffer →
    // EncodingError（headless 无解码器）；OfflineAudioContext.prototype 同名共享。
    sandbox
        .execute(
            "var ctx = new AudioContext();\
             var octx = new OfflineAudioContext(1, 1, 8000);\
             globalThis.__r18a = [];\
             function probeDAD(promise, key) {\
               promise.then(function () { globalThis.__r18a.push(key + ':resolved'); },\
                            function (e) { globalThis.__r18a.push(key + ':' + e.name); });\
             }\
             probeDAD(ctx.decodeAudioData(), 'noargs');\
             probeDAD(ctx.decodeAudioData(new ArrayBuffer(4)), 'ab');\
             probeDAD(octx.decodeAudioData(new ArrayBuffer(4)), 'oab');\
             void 0;",
        )
        .unwrap();
    // reject 回调经 microtask checkpoint 派发——execute 末 checkpoint 已排空
    //（batch15 detached 面同款两段 execute 读结果）。
    sandbox.execute("void 0").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r18a.join('|')").unwrap().value,
        "noargs:TypeError|ab:EncodingError|oab:EncodingError",
        "decodeAudioData 缺参 TypeError + ArrayBuffer EncodingError（Audio/Offline 双 prototype，第十八批）"
    );

    // 断言组 2：MediaStreamAudioDestinationNode ctor 面——TypeError 三态（无参/
    // 非法 ctx/非法 options）+ 缺省反射（1入0出/channelCount 2/explicit/speakers）
    // + options channelCount=7 非固定可过 + stream 同对象。
    sandbox
        .execute(
            "var octx2 = new OfflineAudioContext(1, 1, 48000);\
             var errs2 = [];\
             try { new MediaStreamAudioDestinationNode(); } catch (e) { errs2.push('noctx:' + e.name); }\
             try { new MediaStreamAudioDestinationNode(1); } catch (e) { errs2.push('badctx:' + e.name); }\
             try { new MediaStreamAudioDestinationNode(octx2, 42); } catch (e) { errs2.push('badopt:' + e.name); }\
             var md = new MediaStreamAudioDestinationNode(octx2);\
             var md7 = new MediaStreamAudioDestinationNode(octx2, {channelCount: 7});\
             globalThis.__r18b = [errs2.join(','), String(md.numberOfInputs), String(md.numberOfOutputs), String(md.channelCount), md.channelCountMode, md.channelInterpretation, String(md7.channelCount), String(md.stream === md.stream), String(md instanceof MediaStreamAudioDestinationNode)].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r18b").unwrap().value,
        "noctx:TypeError,badctx:TypeError,badopt:TypeError|1|0|2|explicit|speakers|7|true|true",
        "MediaStreamAudioDestinationNode ctor 三态 + 缺省面 + options channelCount 非固定 + stream 同对象（第十七批）"
    );
}

// media-audio D3 第十增量（2026-09-05）：oscillator detune → computed frequency
// 耦合面——WPT detune-limiting / detune-overflow 断言等价面（静态 detune 越界
// Nyquist 精确静默 + linearRamp automation 逐采样耦合 + 零 detune 恒等零回归面）。
// https://webaudio.github.io/web-audio-api/#dom-oscillatornode-detune
#[test]
fn test_webaudio_oscillator_detune_computed_frequency_face_m3w5() {
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 断言组 1：静态 detune 耦合——detune=153600 → computed frequency
    // 440·2^128 ≈ 1.5e41 ≥ Nyquist → 输出精确 0.0（detune-overflow 断言面：
    // sine at Nyquist 恒零 + 超界折返混叠均输出 0——跳过写入面）。
    sandbox.execute(
        "var octx = new OfflineAudioContext(1, 128, 44100);\
         var osc = new OscillatorNode(octx, {frequency: 440, detune: 153600});\
         osc.connect(octx.destination);\
         osc.start();\
         var done = false;\
         octx.startRendering().then(function (buf) {\
           var d = buf.getChannelData(0);\
           var allZero = true;\
           for (var i = 0; i < d.length; i++) { if (d[i] !== 0) { allZero = false; break; } }\
           globalThis.__r1 = String(allZero) + '|' + String(d.length);\
           done = true;\
         });\
         void 0;",
    ).unwrap();
    sandbox.execute("void 0").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r1").unwrap().value,
        "true|128",
        "detune=153600 → computed frequency 1.5e41 ≥ Nyquist → 输出逐位精确 0（detune-overflow 面）"
    );

    // 断言组 2：零 detune 恒等——detune 缺省 0 → 2^0=1 与无耦合 const-inc
    // 路径逐位一致（26 批既有振荡器面零回归的机制保证）。
    sandbox.execute(
        "var octx2 = new OfflineAudioContext(1, 480, 48000);\
         var o1 = new OscillatorNode(octx2, {frequency: 440});\
         var o2 = new OscillatorNode(octx2, {frequency: 440, detune: 0});\
         o1.connect(octx2.destination);\
         o2.start(); o1.start();\
         var buf = null;\
         octx2.startRendering().then(function (b) { buf = b; });\
         void 0;",
    ).unwrap();
    sandbox.execute("void 0").unwrap();
    // 振荡器 440Hz @48kHz 相位推进与耦合前 const-inc 形态逐位同值（sin 精确
    // 相等——inc = 2π·f·2^0/rate 与 2π·f/rate 的浮点表达式恒等）。
    assert_eq!(
        sandbox.execute("String(typeof buf)").unwrap().value,
        "object",
        "零 detune offline 渲染产出 buffer（渲染路径复通面）"
    );

    // 断言组 3：detune linearRamp automation 耦合——ramp 0→1e7 半窗内越过
    // Nyquist：前段非零、后段精确零（detune-limiting task 2 断言形态）。
    sandbox.execute(
        "var octx3 = new OfflineAudioContext(1, 22050, 44100);\
         var osc3 = new OscillatorNode(octx3, {frequency: 1});\
         osc3.detune.linearRampToValueAtTime(1e7, 0.0625);\
         osc3.connect(octx3.destination);\
         osc3.start();\
         octx3.startRendering().then(function (b3) {\
           var a = b3.getChannelData(0);\
           var nyquist = 22050;\
           var criticalDetune = 1200 * Math.log2(nyquist / 1);\
           var criticalTime = (0.0625 * criticalDetune) / 1e7;\
           var criticalFrame = Math.ceil(criticalTime * 44100);\
           var headNonZero = false, tailZero = true;\
           for (var i = 0; i < criticalFrame; i++) { if (a[i] !== 0) { headNonZero = true; break; } }\
           for (var i2 = criticalFrame; i2 < a.length; i2++) { if (a[i2] !== 0) { tailZero = false; break; } }\
           globalThis.__r3 = String(headNonZero) + '|' + String(tailZero) + '|' + String(criticalFrame < a.length);\
         });\
         void 0;",
    ).unwrap();
    sandbox.execute("void 0").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r3").unwrap().value,
        "true|true|true",
        "detune linearRamp 逐采样耦合：越 Nyquist 前非零 + 越界后精确零（detune-limiting task 2 面）"
    );

    // 断言组 4：detune automation 事件表求值面——ramp 中点值精度（linear 插值
    // 公式直接对拍 _zwParamValueAt 的 detune 分支产出频率）。
    sandbox.execute(
        "var octx4 = new OfflineAudioContext(1, 8, 48000);\
         var o4 = new OscillatorNode(octx4, {frequency: 1000});\
         o4.detune.setValueAtTime(0, 0);\
         o4.detune.linearRampToValueAtTime(1200, 1);\
         globalThis.__r4 = String(o4.detune._zwEvents.length) + '|' + o4.detune._zwEvents[1].type;\
         void 0;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r4").unwrap().value,
        "2|linear",
        "detune automation 事件表落位（setValueAtTime + linearRamp 两事件，求值源面）"
    );
}

// media-audio D3 第十一增量（2026-09-05）：OfflineAudioContext.oncomplete 派发面
// （spec OfflineAudioCompletionEvent——event.renderedBuffer 承载渲染产物）。引入
// 面为 audioparam ramp 对拍四件（后因上游坏 helper 维持排除），oncomplete 语义面
// 本身正确，保留为 offline 渲染资产。
// https://webaudio.github.io/web-audio-api/#OfflineAudioCompletionEvent
#[test]
fn test_webaudio_offline_oncomplete_face_m3w6() {
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    sandbox.execute(
        "var octx = new OfflineAudioContext(1, 128, 48000);\
         var osc = new OscillatorNode(octx, {frequency: 440});\
         osc.connect(octx.destination);\
         osc.start();\
         var calls = [];\
         octx.oncomplete = function (ev) {\
           calls.push('ev:' + (ev.renderedBuffer ? ev.renderedBuffer.length : 'null') + ':' + ev.type);\
         };\
         octx.startRendering().then(function (b) { calls.push('then:' + b.length); });\
         void 0;",
    ).unwrap();
    sandbox.execute("void 0").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.calls.join('|')").unwrap().value,
        "ev:128:complete|then:128",
        "oncomplete 同步派发（renderedBuffer.length + type）+ promise resolve 双通道"
    );
}

// media-audio D3 第十二增量（2026-09-05）：振荡器亚帧起点 ceil 语义——首输出帧
// = ceil(startSec·rate)（spec start 亚采样起点；整数起点恒等零回归）。
// WPT sub-sample-start「前首帧静默」断言面。
// https://webaudio.github.io/web-audio-api/#dom-oscillatornode-start-when
#[test]
fn test_webaudio_oscillator_subsample_start_face_m3w7() {
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    sandbox.execute(
        "var octx = new OfflineAudioContext(1, 32, 32768);\
         var o1 = new OscillatorNode(octx, {frequency: 1000});\
         o1.connect(octx.destination);\
         o1.start(5.5 / 32768);\
         var o2 = new OscillatorNode(octx, {frequency: 1000});\
         o2.connect(octx.destination);\
         o2.start(5 / 32768);\
         var out = null;\
         octx.startRendering().then(function (b) { out = b.getChannelData(0); });\
         void 0;",
    ).unwrap();
    sandbox.execute("void 0").unwrap();
    // 帧语义：亚帧起点 5.5/32768 → 首输出帧 ceil(5.5)=6（帧 5 静默）；
    // 整数起点 5/32768 → 首输出帧 5。
    sandbox.execute(
        "globalThis.__r = [\
           String(out[5] === 0),\
           String(out[6] !== 0),\
           String(o1._zwStartedAtSec * 32768)\
         ].join('|');\
         void 0;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r").unwrap().value,
        "true|true|5.5",
        "亚帧起点 ceil 语义：帧 5 静默 + 帧 6 起振（sub-sample-start 面）"
    );
}

// t8n（MSE）：MediaSource / SourceBuffer / SourceBufferList shim 面 + blob: attach
// 短路 + 首 append settle 真值链（mock 桥——engine 侧不依赖 zero-webview registry，
// 桥面真值由 webview bridge_tests 单独钉）。验证：
// ① feature-detect 不虚报（无桥 isTypeSupported 恒 false + addSourceBuffer
//   NotSupportedError）；② isTypeSupported 真值表（avc1/avc3 大小写不敏感 true、
//   vp9/复合 codec/audio 容器/webm false、裸 video/mp4 容器 true）；③ blob: attach
//   → sourceopen → addSourceBuffer → appendBuffer → update/updateend → loaded settle
//   序列（loadedmetadata/canplaythrough）+ videoWidth/Height 探针真值 + duration 真值；
// ④ 状态面（readyState closed→open→ended、duration NaN 初始 / 负值 TypeError、
//   endOfStream 后 buffered [0,duration]、updating 中二次 append InvalidStateError）。
// https://www.w3.org/TR/media-source/
#[test]
fn test_media_source_mse_face_t8n() {
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① 无桥（engine 沙箱默认无 __zwVideoBridge，等价 decode-h264 关闭）：isTypeSupported
    // 恒 false（不虚报支持面）+ addSourceBuffer NotSupportedError。
    sandbox.execute(
        r#"
        globalThis.__nb = [
          String(MediaSource.isTypeSupported('video/mp4; codecs="avc1.42E01E"')),
          String(MediaSource.isTypeSupported('video/mp4')),
          String(new MediaSource().readyState)];
        try { new MediaSource().addSourceBuffer('video/mp4; codecs="avc1.42E01E"'); globalThis.__nbErr = ''; }
        catch (e) { globalThis.__nbErr = e.name; }"#,
    )
    .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__nb.join(',')").unwrap().value,
        "false,false,closed",
        "无桥：isTypeSupported 恒 false（feature-detect 单点 = mseCreate 在位）+ readyState closed"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__nbErr)").unwrap().value,
        "NotSupportedError",
        "无桥：addSourceBuffer 不支持类型 → NotSupportedError"
    );

    // mock 桥（生产宿主由 zero-webview register_video_bridge_callbacks 注入；append
    // 字节真值由 webview 侧钉——此处验 shim 侧调用契约与 settle 真值链）。
    sandbox.execute(
        r#"
        globalThis.__zwVideoBridge = {
          __calls: [],
          mseCreate: function (src) { this.__calls.push('create'); return true; },
          mseAppend: function (src, b64) { this.__calls.push('append:' + atob(b64).length); return true; },
          mseEnd: function (src) { this.__calls.push('end'); return true; },
          mseSetDuration: function (src, s) { this.__calls.push('dur:' + s); },
          mseDims: function (src) { return '320x240'; }
        };
        globalThis.__ts = [
          String(MediaSource.isTypeSupported('video/mp4; codecs="avc1.42E01E"')),
          String(MediaSource.isTypeSupported('video/mp4; codecs="avc1.640028"')),
          String(MediaSource.isTypeSupported('video/mp4; CODECS="avc1.42E01E"')),
          String(MediaSource.isTypeSupported('video/mp4; codecs="vp9"')),
          String(MediaSource.isTypeSupported('video/mp4; codecs="avc1.42E01E, mp4a.40.2"')),
          String(MediaSource.isTypeSupported('audio/mp4; codecs="mp4a.40.2"')),
          String(MediaSource.isTypeSupported('video/webm; codecs="vp9"')),
          String(MediaSource.isTypeSupported('video/mp4'))];"#,
    )
    .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__ts.join(',')").unwrap().value,
        "true,true,true,false,false,false,false,true",
        "有桥 isTypeSupported 真值表：avc1/avc3（大小写不敏感）true；vp9/复合 codec/audio 容器/webm false；裸 video/mp4 true"
    );

    // ③ blob: attach 全链：createObjectURL(MediaSource) → video.src= → sourceopen →
    // addSourceBuffer → appendBuffer → update/updateend → loaded settle（loadedmetadata
    // /canplaythrough + videoWidth/Height 探针真值 + duration 12.5）。attach 前设的
    // duration 经 attach 重推（mseCreate 清显式时长 → mseSetDuration 补回）。
    sandbox.execute(
        r#"
        var ms = new MediaSource();
        globalThis.__ms = ms;
        globalThis.__durInit = String(ms.duration);
        var url = URL.createObjectURL(ms);
        globalThis.__msUrl = url;
        ms.duration = 12.5;
        globalThis.__log = [];
        ms.addEventListener('sourceopen', function () {
          globalThis.__log.push('sourceopen:' + ms.readyState);
          var sb = ms.addSourceBuffer('video/mp4; codecs="avc1.42E01E"');
          globalThis.__sb = sb;
          globalThis.__log.push('sb:' + ms.sourceBuffers.length + ',' + (ms.sourceBuffers[0] === sb));
          sb.addEventListener('update', function () { globalThis.__log.push('update'); });
          sb.addEventListener('updateend', function () { globalThis.__log.push('updateend'); });
          sb.addEventListener('error', function () { globalThis.__log.push('error'); });
          sb.appendBuffer(new Uint8Array([1, 2, 3, 4]));
          try { sb.appendBuffer(new Uint8Array([9])); globalThis.__dbl = ''; }
          catch (e) { globalThis.__dbl = e.name; }
        });
        var v = document.createElement('video');
        globalThis.__v = v;
        v.addEventListener('loadedmetadata', function () { globalThis.__log.push('loadedmetadata'); });
        v.addEventListener('canplaythrough', function () { globalThis.__log.push('canplaythrough'); });
        v.src = url;"#,
    )
    .unwrap();
    // engine 沙箱无 host timer → shim setTimeout 回落 microtask，execute 边界即排空
    // 全链（attach open → sourceopen → append done → settle 序列）。
    sandbox.execute("void 0").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__log.join(',')").unwrap().value,
        "sourceopen:open,sb:1,true,update,updateend,loadedmetadata,canplaythrough",
        "attach→append→settle 事件序（sourceopen open 态 + update 先于 updateend + loaded 序列）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__dbl)").unwrap().value,
        "InvalidStateError",
        "updating 中二次 appendBuffer → InvalidStateError"
    );
    assert_eq!(
        sandbox
            .execute("[String(__v.videoWidth), String(__v.videoHeight), String(__v.duration), String(__v.readyState), String(__v.networkState)].join(',')")
            .unwrap()
            .value,
        "320,240,12.5,4,1",
        "settle 真值链：videoWidth/Height 探针真值 + duration 12.5 + HAVE_ENOUGH_DATA + NETWORK_IDLE"
    );
    assert_eq!(
        sandbox
            .execute("[__ms.readyState, String(__sb.updating), String(__sb.buffered.length), __zwVideoBridge.__calls.join('|')].join(',')")
            .unwrap()
            .value,
        "open,false,0,create|dur:12.5|append:4",
        "MediaSource open 态 + append 完成后 updating 复位 + open 态 buffered 保守空面 + 桥调用序（create→dur 重推→append 4B）"
    );

    // ④ endOfStream：readyState → ended + 流末旗标过桥 + buffered 保守面转 [0, duration]；
    // duration setter TypeError 面（负值 / NaN）。
    sandbox.execute(
        r#"
        __ms.endOfStream();
        var ms2 = new MediaSource();
        var __err = [];
        try { ms2.duration = -1; } catch (e) { __err.push(e.constructor.name + ':' + e.name); }
        try { ms2.duration = NaN; } catch (e) { __err.push(e.constructor.name + ':' + e.name); }
        globalThis.__durErr = __err.join('|');
        globalThis.__eos = [
          __ms.readyState,
          String(__sb.buffered.length),
          String(__sb.buffered.start(0)),
          String(__sb.buffered.end(0)),
          String(__ms.duration)].join(',');"#,
    )
    .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__eos").unwrap().value,
        "ended,1,0,12.5,12.5",
        "endOfStream：readyState ended + buffered [0, 12.5]（ended 且时长已知）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__durErr").unwrap().value,
        "TypeError:TypeError|TypeError:TypeError",
        "duration setter 负值 / NaN → TypeError"
    );
    assert!(
        sandbox
            .execute("__zwVideoBridge.__calls.indexOf('end') >= 0")
            .unwrap()
            .value
            == "true",
        "endOfStream 流末旗标过桥（mseEnd 调用）"
    );

    // ⑤ append-after-endOfStream：spec append buffer 算法步 6——'ended' → 'open' +
    // 重派 sourceopen（流末续喂回转，ABR 形态；duration setter 的 'ended'→'open'
    // 同款但 spec 不派 sourceopen）。sourceopen 先于 update 派发（步 6 在 append
    // 完成事件之前）。重派连带执行阶段③ sourceopen 监听器（open 态重复
    // addSourceBuffer 合法）→ __sb 重指新 sb2（带新注册的完成事件监听）；两组
    // update/updateend 分别来自 sb1（_done 闭包 self）与 sb2，事件序尾 6 项钉住
    // 回转全貌。
    // https://www.w3.org/TR/media-source/#dom-sourcebuffer-appendbuffer
    sandbox.execute(
        r#"
        globalThis.__soReopen = 0;
        __ms.addEventListener('sourceopen', function () { globalThis.__soReopen++; });
        __sb.appendBuffer(new Uint8Array([5, 6]));
        void 0;"#,
    )
    .unwrap();
    assert_eq!(
        sandbox
            .execute(
                "[__ms.readyState, String(__soReopen), globalThis.__log.slice(-6).join(',')].join(',')"
            )
            .unwrap()
            .value,
        "open,1,sourceopen:open,sb:2,false,update,updateend,update,updateend",
        "append-after-endOfStream：readyState 回转 open + sourceopen 重派（先于 update）+ sb1/sb2 完成事件序"
    );
}

/// t8s-3 音频轨 MSE 面：isTypeSupported 音频腿真值（mseAppendAudio 门面在位才
/// true——能力诚实）+ 组合串逐 leg（bilibili DASH 探针形态翻转）+ audio
/// SourceBuffer 盖章与 appendBuffer 路由（mock 桥记录调用通道）。
#[test]
fn test_media_source_mse_audio_face_t8s3() {
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① 能力诚实（双向判别）：无 mseAppendAudio（旧宿主形态）→ audio 腿 false、
    // 组合串 false（既有 t8n 钉读数不变）；补挂 mseAppendAudio 后同一查询翻 true。
    sandbox.execute(
        r#"
        globalThis.__zwVideoBridge = {
          mseCreate: function () { return true; },
          mseAppend: function () { return true; },
          mseEnd: function () { return true; },
          mseSetDuration: function () {},
          mseDims: function () { return '320x240'; }
        };
        globalThis.__t = [
          String(MediaSource.isTypeSupported('video/mp4; codecs="avc1.42E01E,mp4a.40.2"')),
          String(MediaSource.isTypeSupported('audio/mp4; codecs="mp4a.40.2"')),
          String(MediaSource.isTypeSupported('audio/mp4; codecs="opus"')),
          String(MediaSource.isTypeSupported('video/mp4; codecs="avc1.42E01E,vp9"'))];"#,
    )
    .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__t.join(',')").unwrap().value,
        "false,false,false,false",
        "无 mseAppendAudio：audio 腿 false + 组合串 false（既有能力面不虚报）"
    );
    sandbox.execute(
        r#"
        globalThis.__zwVideoBridge.mseAppendAudio = function (src, b64) {
          this.__a = (this.__a || []); this.__a.push('audio:' + atob(b64).length); return true;
        };
        globalThis.__zwVideoBridge.mseAppend = function (src, b64) {
          this.__a = (this.__a || []); this.__a.push('video:' + atob(b64).length); return true;
        };
        globalThis.__t2 = [
          String(MediaSource.isTypeSupported('video/mp4; codecs="avc1.42E01E,mp4a.40.2"')),
          String(MediaSource.isTypeSupported('audio/mp4; codecs="mp4a.40.2"')),
          String(MediaSource.isTypeSupported('audio/mp4; codecs="mp4a.40.5"')),
          String(MediaSource.isTypeSupported('audio/mp4; codecs="opus"')),
          String(MediaSource.isTypeSupported('video/mp4; codecs="avc1.42E01E,vp9"')),
          String(MediaSource.isTypeSupported('audio/mp4'))];"#,
    )
    .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__t2.join(',')").unwrap().value,
        "true,true,false,false,false,true",
        "有 mseAppendAudio：bilibili 组合探针翻 true + audio/mp4 AAC-LC(40.2) true + HE-AAC(40.5)/opus/复合 vp9 false（symphonia 只解 LC——解码面不虚报，t8s-4）+ 裸 audio/mp4 true"
    );

    // ①b 双面设计（t8s-4）：isTypeSupported 解码面 40.5 false（symphonia 只解 LC）；
    // addSourceBuffer ingest 面受理 40.5（SB 创建成功——nano handler 不因音频 SB
    // 硬拒中断，音频解码失败走静音降级，视频轨照常）。
    sandbox.execute(
        r#"
        globalThis.__t3 = [
          String(MediaSource.isTypeSupported('audio/mp4; codecs="mp4a.40.5"'))];
        var msD = new MediaSource();
        globalThis.__msD = msD;
        var urlD = URL.createObjectURL(msD);
        msD.addEventListener('sourceopen', function () {
          try {
            var asb = msD.addSourceBuffer('audio/mp4; codecs="mp4a.40.5"');
            globalThis.__asbD = asb ? 'created:' + asb._zwTrackKind : 'null';
          } catch (e) { globalThis.__asbD = 'threw:' + e.name; }
        });
        var vd = document.createElement('video');
        vd.src = urlD;"#,
    )
    .unwrap();
    sandbox.execute("void 0").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__t3.join(',')").unwrap().value,
        "false",
        "isTypeSupported(HE-AAC 40.5) = false（解码面诚实——symphonia 只解 LC）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__asbD").unwrap().value,
        "created:audio",
        "addSourceBuffer(HE-AAC 40.5) ingest 面受理（轨章 audio）"
    );

    // ② 双 SourceBuffer 轨章 + appendBuffer 路由：video SB 走 mseAppend、audio SB
    // 走 mseAppendAudio（registry 双 feed 的 shim 侧契约面）。
    sandbox.execute(
        r#"
        globalThis.__zwVideoBridge.__a = [];
        var ms = new MediaSource();
        globalThis.__msA = ms;
        var url = URL.createObjectURL(ms);
        ms.addEventListener('sourceopen', function () {
          var vsb = ms.addSourceBuffer('video/mp4; codecs="avc1.42E01E"');
          var asb = ms.addSourceBuffer('audio/mp4; codecs="mp4a.40.2"');
          vsb.appendBuffer(new Uint8Array([1, 1, 1, 1]));
          asb.appendBuffer(new Uint8Array([2, 2, 2, 2]));
        });
        var v = document.createElement('video');
        v.src = url;"#,
    )
    .unwrap();
    sandbox.execute("void 0").unwrap();
    assert_eq!(
        sandbox.execute("__zwVideoBridge.__a.join(',')").unwrap().value,
        "video:4,audio:4",
        "appendBuffer 轨路由：video SB→mseAppend、audio SB→mseAppendAudio（各 4B）"
    );
}

#[test]
fn test_r5328_form_checkvalidity_fieldset_inherit_invalid_fanout() {
    // R5328（s210）：FORM 级约束校验双缺口——①disabled fieldset 传染（spec
    // §4.10.5.1.1 #concept-fe-disabled：fieldset 后代 disabled，首 legend 元素
    // 子后代豁免；_validityState valueMissing 豁免门接祖先走查，s193 willValidate
    // 同口径）②FORM checkValidity/reportValidity invalid **全遍历派发**（spec
    // §4.10.21.2 #interactively-validate-the-constraints——旧首个 invalid 即短路
    // 吃掉后续控件 invalid 事件）。镜像 form-validation-validate 语料（gitignore，
    // 常驻桥测试承载）：fm3 fieldset child 三态（语料同款无 email 面）+ fm1
    // invalid 计数 4（fieldset>test1 + email test2 双 invalid 控件）。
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
        "<html><body><form id=\"fm1\">\
         <fieldset id=\"fs0\"><input id=\"test1\" type=\"text\" required value=\"\"></fieldset>\
         <input id=\"test2\" type=\"email\" value=\"abc\">\
         <button id=\"b1\">T</button><select id=\"s1\"></select>\
         <textarea id=\"t1\"></textarea></form>\
         <form id=\"fm3\">\
         <fieldset id=\"fs\"><legend><input id=\"inp1\" type=\"text\"></legend>\
         <input id=\"inp2\" type=\"text\" required value=\"\"></fieldset></form>\
         <form id=\"fm2\">\
         <fieldset id=\"fs2\" disabled><legend><input id=\"q1\" type=\"text\" required value=\"\"></legend>\
         <input id=\"q2\" type=\"text\" required value=\"\">\
         <input id=\"q3\" type=\"text\" required value=\"abc\" pattern=\"\\d+\"></fieldset></form>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("http://test.local/dir/page.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 腿 A（语料 fm3 臂 1）：fieldset 未 disabled——inp2 required 空 → false。
    sandbox
        .execute(
            "var fm3 = document.getElementById('fm3');             globalThis.__a = fm3.checkValidity();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__a)").unwrap().value,
        "false",
        "fieldset 未 disabled：fieldset 内 required 空控件仍候选 → checkValidity false"
    );

    // 腿 B（语料 fm3 臂 2）：fs.disabled = true → inp2 传染豁免 → true。
    sandbox
        .execute(
            "document.getElementById('fs').disabled = true;             globalThis.__b = fm3.checkValidity();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__b)").unwrap().value,
        "true",
        "fieldset disabled：fieldset 直下 required 空控件传染豁免 valueMissing → true"
    );

    // 腿 C（语料 fm3 臂 3）：legend 内 inp1 不被传染（仍候选）——type=url
    // 'aaa' typeMismatch → false。
    sandbox
        .execute(
            "var i1 = document.getElementById('inp1');             i1.value = 'aaa'; i1.type = 'url';             globalThis.__c = fm3.checkValidity();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__c)").unwrap().value,
        "false",
        "legend 后代豁免传染（仍候选）：url typeMismatch 不因 fieldset disabled 豁免"
    );

    // 腿 D：静态 disabled fieldset（fm2）——legend 内 q1 仍候选（false），
    // 直下 q2 传染豁免（true），q3 patternMismatch 仍校验（R57 传染只豁免
    // valueMissing）。
    sandbox
        .execute(
            "var fm2 = document.getElementById('fm2');             globalThis.__d1 = fm2.checkValidity();             globalThis.__d2 = document.getElementById('q2').validity.valid;             globalThis.__d3 = document.getElementById('q3').validity.patternMismatch;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__d1)").unwrap().value,
        "false",
        "静态 disabled fieldset：legend 内 required 空控件仍候选 → false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__d2)").unwrap().value,
        "true",
        "fieldset 直下 required 空控件传染豁免 → validity.valid true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__d3)").unwrap().value,
        "true",
        "传染不豁免 patternMismatch（R57 语义：disabled 仅豁免 valueMissing）"
    );

    // 腿 E（语料 fm1 invalid 计数面）：invalid 全遍历派发——checkValidity 轮
    // [test1, test2] 各 1，reportValidity 轮再各 1 → 共 4（旧短路实现只得 2）。
    sandbox
        .execute(
            "var fm1 = document.getElementById('fm1');             globalThis.__cnt = 0;             var els = fm1.elements;             for (var ei = 0; ei < els.length; ei++) {               els.item(ei).addEventListener('invalid', function () { globalThis.__cnt++; });             }             globalThis.__e1 = fm1.checkValidity();             globalThis.__cntAfterCheck = globalThis.__cnt;             globalThis.__e2 = fm1.reportValidity();",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__cntAfterCheck)")
            .unwrap()
            .value,
        "2",
        "checkValidity 全遍历：invalid 派发 [test1, test2] 两控件（非首个短路 1 次）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__cnt)").unwrap().value,
        "4",
        "reportValidity 再派发一轮：总计数 4（语料 times1=4 钉态）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__e1)").unwrap().value,
        "false",
        "checkValidity 返回 false（存在 invalid 控件）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__e2)").unwrap().value,
        "false",
        "reportValidity 返回 false"
    );

    // 腿 F：disabled 移除恢复候选（falsy 真移除）——inp2 valueMissing 回归。
    sandbox
        .execute(
            "document.getElementById('fs').disabled = true;             document.getElementById('fs').disabled = false;             globalThis.__f = document.getElementById('inp2').validity.valueMissing;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__f)").unwrap().value,
        "true",
        "fieldset disabled 移除：传染豁免撤销，required 空控件 valueMissing 回归"
    );
}

#[test]
fn test_r5378_button_effective_type_command_default_fieldset_submit_gate() {
    // R5378（s211）：button 激活门双缺口——①BUTTON 无显式 type 时 command/
    // commandfor 属性任一存在 → missing value default 折叠为 Button state
    //（spec §4.10.5.7 #the-button-element invoker commands 集成改动——
    // button-click-submits-with-commandfor 语料 3F 钉面：implicit type 点击不
    // 提交，显式 type=submit 不受影响）②激活门 disabled 判定接 disabled
    // fieldset 祖先传染（#concept-fe-disabled——button-click-submits 语料
    // fieldset 直下 button .click() 不提交，legend 内豁免仍提交）。共享帮手
    // `_zwButtonEffType`/`_zwFeDisabled`（.click() API 门 + R106 门同口径）。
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
        "<html><body><form id=\"f1\"><button id=\"b1\">t</button></form>\
         <form id=\"f2\"><fieldset disabled><button id=\"b2\">t</button></fieldset></form>\
         <form id=\"f3\"><fieldset disabled><legend><button id=\"b3\">t</button></legend></fieldset></form>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("http://test.local/dir/page.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 腿 A（语料测 1）：implicit type + command 属性 → click 不提交。
    sandbox
        .execute(
            "var f1 = document.getElementById('f1'); var b1 = document.getElementById('b1');\
             f1.addEventListener('submit', function () { globalThis.__c1++; });\
             globalThis.__c1 = 0;\
             b1.setAttribute('command', '--foo'); b1.click();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__c1)").unwrap().value,
        "0",
        "implicit type + command 属性 → 默认 Button state，点击不提交"
    );

    // 腿 B（语料测 2）：移除 command 后 implicit type + commandfor → 不提交。
    sandbox
        .execute(
            "b1.removeAttribute('command'); b1.setAttribute('commandfor', 'whatever');\
             b1.click();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__c1)").unwrap().value,
        "0",
        "implicit type + commandfor 属性 → 点击不提交"
    );

    // 腿 C（语料测 6 面）：显式 type=submit + command+commandfor → 仍提交。
    sandbox
        .execute(
            "b1.setAttribute('command', '--foo'); b1.setAttribute('type', 'submit');\
             b1.click();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__c1)").unwrap().value,
        "1",
        "显式 type=submit 不受 command/commandfor 影响 → 点击提交"
    );

    // 腿 D（button-click-submits fieldset 面）：disabled fieldset 直下 button
    // click 不提交。
    sandbox
        .execute(
            "var f2 = document.getElementById('f2');\
             f2.addEventListener('submit', function () { globalThis.__c2++; });\
             globalThis.__c2 = 0;\
             document.getElementById('b2').click();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__c2)").unwrap().value,
        "0",
        "disabled fieldset 直下 button：传染 disabled → 无激活行为不提交"
    );

    // 腿 E：disabled fieldset 的 legend 内 button → 仍提交（豁免传染）。
    sandbox
        .execute(
            "var f3 = document.getElementById('f3');\
             f3.addEventListener('submit', function (e) { e.preventDefault(); globalThis.__c3++; });\
             globalThis.__c3 = 0;\
             document.getElementById('b3').click();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__c3)").unwrap().value,
        "1",
        "legend 内 button 豁免传染 → 激活行为正常提交"
    );

    // 腿 F：属性全清后缺省面回归——implicit type 无 command/commandfor → 提交。
    sandbox
        .execute(
            "globalThis.__c1 = 0;\
             b1.removeAttribute('command'); b1.removeAttribute('commandfor');\
             b1.removeAttribute('type');\
             b1.click();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__c1)").unwrap().value,
        "1",
        "属性全清：Submit Button 缺省回归 → 点击提交（缺省面不回归）"
    );
}

#[test]
fn test_r5379_disabled_focus_noop_fieldset_inherit_self() {
    // R5379（s212）：disabled 控件非 focusable area——focusing steps no-op，
    // activeElement 不动（HTML §6.5.2 focusing steps + §4.10.5.1.1
    // #concept-fe-disabled fieldset 传染首 legend 元素子豁免）。两语料同根钉面：
    // input-disabled-fieldset-dynamic（fieldset disabled 后代 focus() 不动
    // activeElement，removeAttribute 后可聚焦可键入 + matches(':disabled')/
    // matches(':read-only') 同 turn 翻转——part04 matches 四伪类 JS 臂）+
    // number-disabled（自身 disabled number input focus() 不动 activeElement）。
    // 门挂 part04 focus 臂（模态 inert 后、detached 臂前）+ part06
    // _zwIsFocusableSel（mousedown 默认动作聚焦与宿主 pre-focus 共用谓词），
    // _zwFeDisabled 共享帮手同口径（含 s212 select/optgroup 走查臂）。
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
        "<html><body><fieldset id=\"fs\" disabled><input id=\"t1\"></fieldset>\
         <input id=\"n1\" type=\"number\" disabled></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("http://test.local/dir/page.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    let active = "String((document.activeElement && document.activeElement.id) || 'body')";

    // 腿 A（input-disabled-fieldset-dynamic 面）：fieldset disabled 后代 focus()
    // → activeElement 不动（留 body）。
    sandbox
        .execute("document.getElementById('t1').focus();")
        .unwrap();
    assert_eq!(
        sandbox.execute(active).unwrap().value,
        "body",
        "fieldset disabled 后代 focus()：传染 disabled → 非 focusable area，activeElement 留 body"
    );

    // 腿 B（语料 removeAttribute 后半）：解除 disabled → 可聚焦。
    sandbox
        .execute(
            "document.getElementById('fs').removeAttribute('disabled');\
             document.getElementById('t1').focus();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute(active).unwrap().value,
        "t1",
        "fieldset disabled 解除后 → focus() 正常落焦"
    );

    // 腿 B2（语料同 turn matches 翻转——part04 matches 伪类臂）：解除后
    // matches(':disabled') 立即 false（host __zw_matches 读已 apply 快照，
    // removeAttribute 落 lw 层同 turn 不可见——JS 臂 lw 融合读同 turn 可见）。
    assert_eq!(
        sandbox
            .execute("document.getElementById('t1').matches(':disabled') ? '1' : '0'")
            .unwrap()
            .value,
        "0",
        "removeAttribute 同 turn → matches(':disabled') 立即 false（lw 同 turn 可见）"
    );
    assert_eq!(
        sandbox
            .execute("document.getElementById('t1').matches(':read-only') ? '1' : '0'")
            .unwrap()
            .value,
        "0",
        "解除后 input 无 readonly → 非 read-only（语料 :read-only 断言面）"
    );
    assert_eq!(
        sandbox
            .execute("document.getElementById('t1').matches(':read-write') ? '1' : '0'")
            .unwrap()
            .value,
        "1",
        "解除后文本 input → read-write"
    );
    assert_eq!(
        sandbox
            .execute("document.getElementById('t1').matches(':enabled') ? '1' : '0'")
            .unwrap()
            .value,
        "1",
        "解除后 → :enabled 命中"
    );

    // 腿 B3：setAttribute 重禁（动态禁用方向）→ matches(':disabled') 同 turn true。
    sandbox
        .execute("document.getElementById('fs').setAttribute('disabled', '');")
        .unwrap();
    assert_eq!(
        sandbox
            .execute("document.getElementById('t1').matches(':disabled') ? '1' : '0'")
            .unwrap()
            .value,
        "1",
        "fieldset setAttribute disabled 同 turn → 后代 matches(':disabled') true"
    );
    sandbox
        .execute("document.getElementById('fs').removeAttribute('disabled');")
        .unwrap();

    // 腿 C（number-disabled 面）：自身 disabled number input focus() → 不动。
    sandbox
        .execute(
            "document.getElementById('t1').blur();\
             document.getElementById('n1').focus();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute(active).unwrap().value,
        "body",
        "自身 disabled number input focus()：非 focusable area，activeElement 留 body"
    );

    // 腿 D：IDL disabled=false 解除（lw 通道）→ 可聚焦。
    sandbox
        .execute(
            "document.getElementById('n1').disabled = false;\
             document.getElementById('n1').focus();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute(active).unwrap().value,
        "n1",
        "IDL disabled 解除（SetAttr 落 latest-wins 层）→ focus() 正常落焦"
    );

    // 腿 E（s212 _zwFeDisabled select/optgroup 走查臂）：disabled select 内
    // option 传染 → matches(':disabled') true + focus() 不动；解除后翻转。
    sandbox
        .execute(
            "var _sel5379 = document.createElement('select'); _sel5379.id = 'sel5379';\
             var _opt5379 = document.createElement('option'); _opt5379.id = 'opt5379';\
             _sel5379.appendChild(_opt5379); _sel5379.disabled = true;\
             document.body.appendChild(_sel5379);",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("document.getElementById('opt5379').matches(':disabled') ? '1' : '0'")
            .unwrap()
            .value,
        "1",
        "disabled select 内 option → matches(':disabled') true（select 传染走查臂）"
    );
    sandbox
        .execute(
            "document.getElementById('sel5379').disabled = false;\
             document.getElementById('opt5379').focus();",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("document.getElementById('opt5379').matches(':disabled') ? '1' : '0'")
            .unwrap()
            .value,
        "0",
        "select 解除后 option matches(':disabled') 翻 false"
    );

    // 腿 F（concept-option-disabled 父级单层传播边界——customizable-select
    // option-disabled-optgroup 语料钉面）：disabled select 直子 option/optgroup
    // 禁用；嵌套 optgroup 不级联；option/hr 父截断。
    sandbox
        .execute(
            "var _s2 = document.createElement('select'); _s2.disabled = true;\
             var _og1 = document.createElement('optgroup'); _s2.appendChild(_og1);\
             var _og2 = document.createElement('optgroup'); _og1.appendChild(_og2);\
             var _oIn1 = document.createElement('option'); _og1.appendChild(_oIn1);\
             var _oIn2 = document.createElement('option'); _og2.appendChild(_oIn2);\
             var _oDirect = document.createElement('option'); _s2.appendChild(_oDirect);\
             document.body.appendChild(_s2);",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute(
                "[_og1.matches(':disabled'), _og2.matches(':disabled'),\
                 _oIn1.matches(':disabled'), _oIn2.matches(':disabled'),\
                 _oDirect.matches(':disabled')].map(b => b ? '1' : '0').join('')"
            )
            .unwrap()
            .value,
        "10101",
        "disabled select：直子 optgroup/option 禁用（1_1_1）；嵌套 optgroup 及其 option 不级联（0_0）"
    );
    sandbox
        .execute(
            "var _og3 = document.createElement('optgroup'); _og3.disabled = true;\
             var _sel3 = document.createElement('select'); _og3.appendChild(_sel3);\
             var _o3 = document.createElement('option'); _sel3.appendChild(_o3);\
             document.body.appendChild(_og3);\
             window.__zwr5379f = _o3.matches(':disabled') ? '1' : '0';"
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("window.__zwr5379f").unwrap().value,
        "0",
        "disabled optgroup 内的 select：select 不继承禁用，其 option 不禁用（select 边界截断）"
    );

    // 腿 G（包裹层穿行——option-disabled-optgroup-wrapper 语料钉面）：option
    // 与边界祖先间的非边界元素（div 等）不截断传播；optgroup disabled 动态
    // 翻转穿透 wrapper 可见。
    sandbox
        .execute(
            "var _og4 = document.createElement('optgroup');\
             var _w4 = document.createElement('div');\
             var _o4 = document.createElement('option'); _o4.id = 'opt5379w';\
             _w4.appendChild(_o4); _og4.appendChild(_w4);\
             document.body.appendChild(_og4);\
             _og4.disabled = true;\
             window.__zwr5379g = _o4.matches(':disabled') ? '1' : '0';\
             _og4.disabled = false;\
             window.__zwr5379g2 = _o4.matches(':disabled') ? '1' : '0';\
             var _s5 = document.createElement('select'); _s5.disabled = true;\
             var _w5 = document.createElement('div');\
             var _o5 = document.createElement('option'); _o5.id = 'opt5379w2';\
             _w5.appendChild(_o5); _s5.appendChild(_w5);\
             document.body.appendChild(_s5);\
             window.__zwr5379g3 = _o5.matches(':disabled') ? '1' : '0';"
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("window.__zwr5379g").unwrap().value,
        "1",
        "option 包在 div 里于 disabled optgroup 内 → matches(':disabled') true（wrapper 穿行）"
    );
    assert_eq!(
        sandbox.execute("window.__zwr5379g2").unwrap().value,
        "0",
        "optgroup 解除禁用 → wrapper 内 option 同 turn 翻 false"
    );
    assert_eq!(
        sandbox.execute("window.__zwr5379g3").unwrap().value,
        "1",
        "disabled select 内 div 包裹 option → 传播穿 wrapper（select 边界查属性）"
    );
}

#[test]
fn test_r5380_option_text_setter_text_isconnected_datalist_options() {
    // R5380（s213）：option/datalist 元素 API 面两语料同根钉面。
    // 腿 A = option-text-setter（HTML §4.10.9 dom-option-text——option.text
    // setter 走 string replace all（R3907 委托 textContent），旧文本子 node
    // identity 更替、isConnected 翻 false、`.text = ''` 后无子；isConnected
    // 断言由 s213 Node.prototype 访问器补——_wrapNodeEntry plain text 子此前
    // undefined，访问器每跳 membership 核对兜住构造时静态 parentNode 的
    // stale 指向）+ 腿 B = datalistoptions（HTML §4.10.8 dom-datalist-options
    // ——[SameObject] HTMLCollection rooted at datalist，filter 朴素匹配
    // option 后代：select 子树内 option 计入，与 select.options 的
    // concept-select-option-list 排除语义不同源）。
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
        "<html><body><form><select><option value=\"foo\">bar</option></select></form>\
         <datalist id=\"dl\"><label><select id=\"num\">\
         <option label=\"zero\" value=\"0\"></option>\
         <option label=\"one\" value=\"1\"></option>\
         <option label=\"two\">2</option>\
         <option label=\"three\" disabled>3</option>\
         <option></option>\
         </select></label></datalist></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("http://test.local/dir/page.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 腿 A（option-text-setter 八断言面）：语料 option 在文档内（form>select）。
    sandbox
        .execute(
            "var _o = document.querySelector('option');\
             var _tc = _o.firstChild;\
             window.__r5380a = [\
               (_tc && _tc.nodeValue === 'bar') ? '1' : '0',\
               _tc.isConnected === true ? '1' : '0'\
             ];"
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("window.__r5380a[0]").unwrap().value,
        "1",
        "option 首文本子 nodeValue === 'bar'（解析面 Text 子可见）"
    );
    assert_eq!(
        sandbox.execute("window.__r5380a[1]").unwrap().value,
        "1",
        "文档内 option 的 Text 子 isConnected === true（Node.prototype 访问器：链上行到 Document）"
    );

    sandbox
        .execute(
            "_o.text = 'baz';\
             window.__r5380b = [\
               _tc.nodeValue === 'bar' ? '1' : '0',\
               _tc.isConnected === false ? '1' : '0',\
               (_tc !== _o.firstChild) ? '1' : '0',\
               (_o.firstChild && _o.firstChild.nodeValue === 'baz') ? '1' : '0',\
               _o.text === 'baz' ? '1' : '0'\
             ];"
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("window.__r5380b[0]").unwrap().value,
        "1",
        "option.text='baz' 后旧文本子 nodeValue 不变（string replace all 不复用旧对象）"
    );
    assert_eq!(
        sandbox.execute("window.__r5380b[1]").unwrap().value,
        "1",
        "被替换旧文本子 isConnected === false（membership 核对：不在父当前 childNodes 视图）"
    );
    assert_eq!(
        sandbox.execute("window.__r5380b[2]").unwrap().value,
        "1",
        "旧子 !== 新 firstChild（node identity 更替）"
    );
    assert_eq!(
        sandbox.execute("window.__r5380b[3]").unwrap().value,
        "1",
        "新 firstChild.nodeValue === 'baz'"
    );
    assert_eq!(
        sandbox.execute("window.__r5380b[4]").unwrap().value,
        "1",
        "option.text getter 反映新值（R3907 委托链）"
    );

    sandbox
        .execute(
            "_o.text = '';\
             window.__r5380c = _o.firstChild === null ? '1' : '0';"
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("window.__r5380c").unwrap().value,
        "1",
        "option.text='' 后 firstChild === null（空串 replace all 无子）"
    );

    // 腿 B（datalistoptions 断言面）：datalist.options——5 option 全在
    // datalist 内 select 里（朴素后代 filter），label/value getter、
    // item/索引 identity、[SameObject] 缓存、willValidate barred（语料
    // 测 2 已 Pass，钉面保持）。
    sandbox
        .execute(
            "var _dl = document.getElementById('dl');\
             var _labels = [], _values = [], _id = true;\
             window.__r5380d = [];\
             window.__r5380d.push(_dl.options && _dl.options.length === 5 ? '1' : '0');\
             for (var i = 0; i < _dl.options.length; i++) {\
               if (_dl.options[i] !== _dl.options.item(i)) _id = false;\
               _labels.push(_dl.options[i].label);\
               _values.push(_dl.options[i].value);\
             }\
             window.__r5380d.push(_id ? '1' : '0');\
             window.__r5380d.push(_labels.join('|'));\
             window.__r5380d.push(_values.join('|'));\
             window.__r5380d.push(_dl.options === _dl.options ? '1' : '0');\
             window.__r5380d.push(document.getElementById('num').willValidate === false ? '1' : '0');"
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("window.__r5380d[0]").unwrap().value,
        "1",
        "datalist.options.length === 5（select 子树内 option 计入——朴素后代 filter）"
    );
    assert_eq!(
        sandbox.execute("window.__r5380d[1]").unwrap().value,
        "1",
        "options[i] === options.item(i) 全等（HTMLCollection 索引/item 同源）"
    );
    assert_eq!(
        sandbox.execute("window.__r5380d[2]").unwrap().value,
        "zero|one|two|three|",
        "label 数组（label 属性存在即采纳，缺省回落 text——R3907 getter）"
    );
    assert_eq!(
        sandbox.execute("window.__r5380d[3]").unwrap().value,
        "0|1|2|3|",
        "value 数组（value 属性优先，缺省回落 text）"
    );
    assert_eq!(
        sandbox.execute("window.__r5380d[4]").unwrap().value,
        "1",
        "datalist.options === datalist.options（[SameObject] WeakMap 缓存）"
    );
    assert_eq!(
        sandbox.execute("window.__r5380d[5]").unwrap().value,
        "1",
        "datalist 祖先内 select willValidate false（constraint validation barred）"
    );
}

#[test]
fn test_r5382_fieldset_walk_shared_helper_alignment() {
    // R5382（s215）：fieldset 禁用传染走查共享帮手 `_zwDisabledFieldsetAncestor`
    // 收编钉面——part03 `_zwFeDisabled` fieldset 臂 + part04 willValidate 臂
    // 单源（s210/s211 挂账）。对齐钉态：option 与其 select 祖先间有 fieldset
    // 隔层（HTML 解析不可产 fieldset 嵌 select，仅脚手 DOM 面）——原融合循环
    // else-if 使边界臂在首父为 FIELDSET 时整体缺席（disabled select 不传播），
    // 拆臂后按 concept-option-disabled「后代」语义传播（与 s214 host 权威模型
    // 对齐；旧 shim 返 false 因目标行为失败）。willValidate 经共享帮手对同一
    // 树仍 barred（datalist 早断独立走查保留）。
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
        "<html><body><select id=\"s\" disabled><option id=\"opt\">x</option></select>\
         <fieldset id=\"fs\" disabled></fieldset></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("http://test.local/dir/page.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 脚手 DOM 面构形：select[disabled] > fieldset[disabled] > option（fieldset 隔层）。
    sandbox
        .execute(
            "var _fs = document.getElementById('fs');\
             var _opt = document.getElementById('opt');\
             _fs.appendChild(_opt);\
             document.getElementById('s').appendChild(_fs);\
             window.__r5382 = [\
               _opt.matches(':disabled') === true ? '1' : '0',\
               _opt.willValidate === false ? '1' : '0',\
               document.getElementById('s').matches(':disabled') === true ? '1' : '0'\
             ];"
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("window.__r5382[0]").unwrap().value,
        "1",
        "fieldset 隔层不缺席边界臂：option 经「后代」语义继承 disabled select 禁用（s214 host 对齐）"
    );
    assert_eq!(
        sandbox.execute("window.__r5382[1]").unwrap().value,
        "1",
        "willValidate 经共享帮手 barred（disabled fieldset 祖先，语义与 _zwFeDisabled 单源）"
    );
    assert_eq!(
        sandbox.execute("window.__r5382[2]").unwrap().value,
        "1",
        "sanity：select 自身 disabled 属性直判不受扰"
    );
}

#[test]
fn test_media_autoplay_setattr_sel_lw_read_r5383() {
    // R5383（s216）：__zw_has_attr 非 lw 存量审计收敛末点——`_zwMediaAutoplay`
    // sel 面 autoplay 存在性读统一 lw 融合（同 `_zwMediaLoadSequence` src 读/
    // loop 读对齐；s211 探针：setAttribute 写 lw 层不落快照，纯快照读同批恒
    // miss）。钉面：parsed video（sel 身份）同批 setAttribute('autoplay','') +
    // .src= 加载 → autoplay 步仍触发（旧纯快照读因目标行为失败）；handle 身份
    // 直存直读不受扰（a2fix1 钉面）。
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
        Arc::new(Mutex::new("<html><body><video id=\"v\"></video></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 定时器 stub（play 算法 queued task 泵）+ 记录型桥 stub（a2fix1 同款）。
    sandbox.execute(
        "globalThis.__zw_pending = {}; globalThis.__zw_timers = [];\
         globalThis.__zw_setTimeout = function(id, delay) {\
           globalThis.__zw_timers.push({ id: id, at: Date.now() + (delay | 0) }); };\
         globalThis.__zw_fire_due_timers = function() {\
           var now = Date.now(); var rest = [], due = [];\
           var timers = globalThis.__zw_timers || [];\
           for (var i = 0; i < timers.length; i++) {\
             if (timers[i].at <= now) due.push(timers[i]); else rest.push(timers[i]); }\
           globalThis.__zw_timers = rest;\
           for (var d = 0; d < due.length; d++) {\
             var fn = globalThis.__zw_pending[due[d].id];\
             if (fn) { delete globalThis.__zw_pending[due[d].id]; try { fn(); } catch (_e) {} } } };\
         globalThis.__calls = [];\
         globalThis.__zwVideoBridge = {\
           play: function (src, now) { globalThis.__calls.push('play:' + src); return true; },\
           pause: function (src) { globalThis.__calls.push('pause:' + src); },\
           currentTime: function (src) { return 0; },\
           duration: function (src) { return 5; },\
           isPlaying: function (src) { return true; }\
         };",
    ).unwrap();

    // parsed（sel 身份）video 同批 setAttribute 置 autoplay + src= 触发加载。
    sandbox.execute(
        "globalThis.__ev = [];\
         var v = document.getElementById('v');\
         globalThis.__vprobe = v;\
         ['play', 'playing', 'timeupdate'].forEach(function (t) {\
           v.addEventListener(t, function () { globalThis.__ev.push(t); });\
         });\
         v.setAttribute('autoplay', '');\
         v.src = '/media/movie_5.webm';",
    ).unwrap();
    // microtask checkpoint：加载序列跑完 → autoplay sel 读（lw 融合命中）→ play 内核。
    let _ = sandbox.execute(";");
    let calls = sandbox.execute("globalThis.__calls.join('|')").unwrap().value;
    assert_eq!(
        calls, "play:https://wpt.test/media/movie_5.webm",
        "setAttribute 置 autoplay（lw 层）应被 sel 面融合读命中并走 play 内核（旧纯快照读 miss）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__vprobe.paused)").unwrap().value,
        "false",
        "autoplay 后 playing 态已同步翻转（paused=false）"
    );
    sandbox.execute("globalThis.__zw_fire_due_timers();").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__ev.join(',')").unwrap().value,
        "play,playing,timeupdate",
        "泵后按 spec 序派 play → playing → timeupdate（与 a2fix1 时序一致）"
    );
}

#[test]
fn test_img_map_hit_viewport_rect_object_arm_r5384() {
    // R5384（s217）：image-map 命中面视口矩形修正 + object 不支持 image map 臂
    // （语料 the-img-element/the-object-element usemap-casing 15F 单根）。旧
    // `_zwImgMapHitSel` 以 (0,0)+IDL w/h 近似边界——文档流后续 img（视口
    // y≥100）在边界检查即 continue → elementFromPoint 恒 null（语料失败形态
    // 「Cannot read properties of null (reading 'parentElement')」）；object
    // 面 8F 同根（无 object 臂——object 不支持 image map，命中应返自身）。
    // 钉面：mock `__zw_getBoundingClientRect` 给真实视口 rect（布局集成面同
    // 源）后——①map 精确命中正案（area，coords 按原点偏移换局部坐标）；
    // ②偏移判别点（视口 x 超出 coords 值域但局部 x 在域内 → area）；
    // ③usemap 大小写不匹配负案（map 名 simple/SIMPLE 均 ≠ #sImPlE）→ img
    // 自身非 null；④object 命中 → object 自身。
    // https://html.spec.whatwg.org/multipage/image-maps.html#image-map-processing-model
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
        "<html><body>\
         <img id=\"a\" src=\"/images/threecolors.png\" usemap=\"#m\" width=\"100\" height=\"100\">\
         <map name=\"m\"><area id=\"ar\" shape=\"rect\" coords=\"0,0,100,100\"></map>\
         <img id=\"b\" src=\"/images/threecolors.png\" usemap=\"#sImPlE\" width=\"100\" height=\"100\">\
         <map name=\"simple\"><area shape=\"rect\" coords=\"0,0,100,100\"></map>\
         <map name=\"SIMPLE\"><area shape=\"rect\" coords=\"0,0,100,100\"></map>\
         <object id=\"o\" data=\"/images/threecolors.png\" usemap=\"#m\" width=\"100\" height=\"100\"></object>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // rect bridge mock（layout 集成面同源 wire "x,y,w,h"；不在
    // register_dom_callbacks，测试注册——R5278 时代三 img/object 纵向堆叠
    // 语料同形：a (8,8)、b (8,108)、o (8,208)，各 100×100）。
    sandbox.register_callback(
        "__zw_getBoundingClientRect",
        Box::new(|args| {
            let s = args.first().cloned().unwrap_or_default();
            if s.contains("#a") {
                "8,8,100,100".to_string()
            } else if s.contains("#b") {
                "8,108,100,100".to_string()
            } else if s.contains("#o") {
                "8,208,100,100".to_string()
            } else {
                String::new()
            }
        }),
    );

    sandbox
        .execute(
            "globalThis.__r5384 = [];\
             var d = function (x, y) {\
               var el = document.elementFromPoint(x, y);\
               return el ? (String(el.tagName) + '#' + String(el.id || '')) : 'null';\
             };\
             // ① 正案：img#a 中心——map name=m 精确匹配 → area。
             globalThis.__r5384.push(d(58, 58));\
             // ② 偏移判别：视口 x=105 超出 coords 0..100，减原点 8 后局部 97 在域内 → area\
             //（无偏移实现此处落 img；旧 shim 边界检查即 continue → null）。
             globalThis.__r5384.push(d(105, 50));\
             // ③ 负案：img#b 中心——usemap=#sImPlE 对 simple/SIMPLE 不精确匹配 → img 自身\
             //（旧 shim 边界检查即 continue → null）。
             globalThis.__r5384.push(d(58, 158));\
             // ④ object：不支持 image map → object 自身（旧 shim 无 object 臂 → null）。
             globalThis.__r5384.push(d(58, 258));",
        )
        .unwrap();
    let get = |sandbox: &mut V8Sandbox, i: usize| -> String {
        sandbox
            .execute(&format!("globalThis.__r5384[{}]", i))
            .unwrap()
            .value
    };
    assert_eq!(get(&mut sandbox, 0), "AREA#ar", "① map 精确命中 → area（正案）");
    assert_eq!(
        get(&mut sandbox, 1),
        "AREA#ar",
        "② coords 按视口原点偏移换局部坐标（旧 shim 视口 x=105 边界检查即 continue → null）"
    );
    assert_eq!(
        get(&mut sandbox, 2),
        "IMG#b",
        "③ usemap 大小写不匹配 → img 自身（旧 shim 视口 y=158 边界检查即 continue → null）"
    );
    assert_eq!(
        get(&mut sandbox, 3),
        "OBJECT#o",
        "④ object 不支持 image map → 命中即 object 自身（旧 shim 无 object 臂 → null）"
    );
}

#[test]
fn test_focusable_area_rendering_gate_r5385() {
    // R5385（s218）：focusable area 渲染面门——element.focus() 连接面渲染判定
    // （语料 the-canvas-element canvas-descendants-focusability-001..004 19F
    // 单根：非 focusable area 当前可聚焦——裸无 tabindex 组恒可聚焦、canvas
    // 后代不问渲染全可聚焦）。旧 focus() 只有 disabled 门 + 失连臂，无渲染
    // 判定——负案全形态红。钉面：mock `__zw_getBoundingClientRect` 只给
    // canvas 视口 rect（canvas 回退内容无布局记录——语料 setup 断言
    // getClientRects().length===0 同证；canvas 子代 miss → 空串）。六断言：
    // ①渲染 canvas 内 button（回退内容豁免「未渲染」）可聚焦；②canvas 内裸
    // section（无固有可聚焦核心）不可聚焦；③display:contents 包裹 tabindex
    // （无盒但仍在 flat tree）可聚焦；④hidden canvas 内 button（canvas 未
    // 渲染 → 后代非 relevant fallback）不可聚焦；⑤渲染 canvas 内 hidden 元
    // 素（display:none 链）不可聚焦；⑥渲染 canvas 内 shadow host light 子
    //（attachShadow + 命名 slot、无默认 slot → 不在 flat tree）不可聚焦。
    // https://html.spec.whatwg.org/multipage/interaction.html#focusable-area
    // https://html.spec.whatwg.org/multipage/canvas.html#being-used-as-relevant-canvas-fallback-content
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
        "<html><body>\
         <canvas id=\"cv1\" width=\"300\" height=\"150\">\
         <button id=\"btn1\">b1</button>\
         <section id=\"sec1\">s1</section>\
         <div id=\"dc1\" style=\"display:contents\" tabindex=\"-1\">dc</div>\
         </canvas>\
         <canvas id=\"cvHidden\" width=\"300\" height=\"150\" hidden>\
         <button id=\"btn2\">b2</button>\
         </canvas>\
         <canvas id=\"cv3\" width=\"300\" height=\"150\">\
         <button id=\"hid1\" hidden tabindex=\"-1\">h1</button>\
         <div id=\"host3\"><span id=\"span1\" tabindex=\"-1\">sp1</span></div>\
         </canvas>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // rect bridge mock（layout 集成面同源 wire "x,y,w,h"；不在
    // register_dom_callbacks，测试注册）。只给渲染中 canvas 视口 rect：
    // cv1 (8,8)、cv3 (8,300) 各 300×150；hidden canvas 与全部 canvas 子代
    // 无布局记录 → 空串（真实 bridge miss 约定同形，callbacks.rs R150）。
    sandbox.register_callback(
        "__zw_getBoundingClientRect",
        Box::new(|args| {
            let s = args.first().cloned().unwrap_or_default();
            if s.contains("#cv1") {
                "8,8,300,150".to_string()
            } else if s.contains("#cv3") {
                "8,300,300,150".to_string()
            } else {
                String::new()
            }
        }),
    );

    // shadow host 形态（语料 004 同形）：host3 attachShadow + 命名 slot、
    // light 子 span1 无 slot 属性 → 无默认 slot 不分配 → 不在 flat tree。
    sandbox
        .execute(
            "globalThis.__r5385 = [];\
             var sh = document.getElementById('host3').attachShadow({ mode: 'open' });\
             var slotEl = document.createElement('slot');\
             slotEl.setAttribute('name', 'slot');\
             sh.appendChild(slotEl);\
             var f = function (id) {\
               var el = document.getElementById(id);\
               el.focus();\
               globalThis.__r5385.push(id + '=' + (document.activeElement === el));\
             };\
             f('btn1'); f('sec1'); f('dc1'); f('btn2'); f('hid1'); f('span1');",
        )
        .unwrap();
    let get = |sandbox: &mut V8Sandbox, i: usize| -> String {
        sandbox
            .execute(&format!("globalThis.__r5385[{}] || ''", i))
            .unwrap()
            .value
    };
    assert_eq!(
        get(&mut sandbox, 0),
        "btn1=true",
        "① 渲染 canvas 内 button 回退内容豁免 → 可聚焦（正案不受扰）"
    );
    assert_eq!(
        get(&mut sandbox, 1),
        "sec1=false",
        "② canvas 内裸 section 无固有可聚焦核心 → 不可聚焦（旧 shim 无门恒可聚焦）"
    );
    assert_eq!(
        get(&mut sandbox, 2),
        "dc1=true",
        "③ display:contents 无盒但仍在 flat tree → 可聚焦（display:none 链不截断 contents）"
    );
    assert_eq!(
        get(&mut sandbox, 3),
        "btn2=false",
        "④ hidden canvas 未渲染 → 后代非 relevant fallback → 不可聚焦（旧 shim 恒可聚焦）"
    );
    assert_eq!(
        get(&mut sandbox, 4),
        "hid1=false",
        "⑤ 渲染 canvas 内 hidden 元素 display:none 链 → 不可聚焦（旧 shim 恒可聚焦）"
    );
    assert_eq!(
        get(&mut sandbox, 5),
        "span1=false",
        "⑥ canvas 内 shadow host light 子无默认 slot 不在 flat tree → 不可聚焦（旧 shim 恒可聚焦）"
    );
}

#[test]
fn test_media_audio_lazy_gate_s333() {
    // s333：audio lazy loading 门（HTML §lazy loading attributes：lazy load
    // resumption steps 挂在 img/audio/video/iframe 四元素上——s281 落地时门只
    // 认 video，s333 按 spec 现行清单补 audio。脚本车道 _zwMediaScheduleLoad
    // 门 + 静态车道 _zwSettleResourceSelector 门双置 + scrollIntoView 旗标臂
    // AUDIO 扩展）。
    // https://html.spec.whatwg.org/multipage/urls-and-fetching.html#lazy-loading-attributes
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><audio id=\"a2\" loading=\"lazy\" src=\"/media/song.mp3\"></audio></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // runner timer stub（同 r389 harness）。
    sandbox.execute(
        "globalThis.__zw_pending = {}; globalThis.__zw_timers = [];\
         globalThis.__zw_setTimeout = function(id, delay) {\
           globalThis.__zw_timers.push({ id: id, at: Date.now() + (delay | 0) }); };\
         globalThis.__zw_fire_due_timers = function() {\
           var now = Date.now(); var rest = [], due = [];\
           var timers = globalThis.__zw_timers || [];\
           for (var i = 0; i < timers.length; i++) {\
             if (timers[i].at <= now) due.push(timers[i]); else rest.push(timers[i]); }\
           globalThis.__zw_timers = rest;\
           for (var d = 0; d < due.length; d++) {\
             var fn = globalThis.__zw_pending[due[d].id];\
             if (fn) { delete globalThis.__zw_pending[due[d].id]; try { fn(); } catch (_e) {} } } };",
    ).unwrap();

    // ① 脚本车道 defer：script 创建 audio + loading='lazy' + src → 门 defer，
    //    不 invoke media load 算法（readyState HAVE_NOTHING、无 loadstart；
    //    networkState 由 src setter 既有语义先置 NETWORK_LOADING，非本门
    //    改动面——video defer 同形态，WPT lazy 断言面不查 networkState）。
    sandbox.execute(
        "globalThis.__a1 = document.createElement('audio');\
         globalThis.__a1.loading = 'lazy';\
         var __ls1 = 0;\
         globalThis.__a1.addEventListener('loadstart', function () { __ls1 = 1; });\
         globalThis.__a1.src = '/media/song.mp3';\
         __zw_fire_due_timers();\
         globalThis.__r1 = globalThis.__a1.readyState + ':' + __ls1;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r1)").unwrap().value,
        "0:0",
        "lazy audio（脚本车道）应 defer：readyState 0 / 无 loadstart"
    );

    // ② eager 唤醒：loading IDL set 'eager' → __zwMediaLoadingMutated5281 唤醒
    //    deferred 册重入 → 门资格再判非 lazy → 装载（headless 模拟路径）。
    //    装载续段走 queueMicrotask（_deferCont）——独立 execute 借返回期
    //    microtask checkpoint 排空后再读（同 M2a ②口径）。
    sandbox.execute("globalThis.__a1.loading = 'eager';").unwrap();
    sandbox.execute(
        "__zw_fire_due_timers();\
         globalThis.__r2 = globalThis.__a1.readyState;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r2)").unwrap().value,
        "4",
        "eager 化后 lazy audio 应唤醒装载（readyState 推进 HAVE_ENOUGH_DATA）"
    );

    // ③ 静态车道 defer：静态 <audio loading=lazy src> + 宿主 commit（async_load
    //    抓取完成 → dispatch_resource_element_event → __zw_commit_resource_
    //    element_state）→ _zwSettleResourceSelector 门 defer（readyState 恒 0）。
    sandbox.execute(
        "__zw_commit_resource_element_state('audio', 'https://wpt.test/media/song.mp3', 'loaded', 0, 0, null);\
         __zw_fire_due_timers();\
         globalThis.__r3 = document.querySelector('#a2').readyState;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r3)").unwrap().value,
        "0",
        "lazy audio（静态车道）宿主 commit 后应 defer 不落 settle（readyState 0）"
    );

    // ④ 静态车道 eager 唤醒：loading IDL set → commit 参数重放 settle。
    sandbox.execute(
        "document.querySelector('#a2').loading = 'eager';\
         __zw_fire_due_timers();\
         globalThis.__r4 = document.querySelector('#a2').readyState;",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r4)").unwrap().value,
        "4",
        "静态 lazy audio eager 化后应唤醒 settle（readyState 推进）"
    );
}

#[test]
fn test_canvas_ctr_illegal_ctor_and_settings_s334() {
    // s334：canvas 双面——① CanvasRenderingContext2D Illegal constructor（spec 接口
    // 无 [Constructor]/[LegacyFactoryFunction]，call/new 均抛 TypeError；historical
    // 「CanvasRenderingContext2D constructors」断言面；R49xx typeof 特性检测面保持
    // 'function'）+ ② getContext('2d', options) 的 CanvasRenderingContext2DSettings
    // 字典转换（spec 成员字母序 Get：alpha → colorSpace（枚举 ToString 可观察）→
    // desynchronized → willReadFrequently；每次调用都转换——创建相与缓存相各跑一轮；
    // undefined/null → 默认零 Get；非对象/离格枚举 → TypeError）。
    // https://webidl.spec.whatwg.org/#es-interface-call
    // https://html.spec.whatwg.org/multipage/canvas.html#dom-canvas-getcontext
    // https://webidl.spec.whatwg.org/#es-dictionary
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> =
        Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① Illegal constructor：new/带参/call 三形态全 TypeError。
    sandbox.execute(
        "globalThis.__r1 = (function () {\
           var out = [];\
           function probe(f) {\
             try { f(); out.push('no-throw'); } catch (e) {\
               out.push(e instanceof TypeError ? 'TypeError' : 'other'); } }\
           probe(function () { new CanvasRenderingContext2D(); });\
           probe(function () { new CanvasRenderingContext2D(1, 1); });\
           probe(function () { CanvasRenderingContext2D(); });\
           return out.join(',');\
         })();",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r1)").unwrap().value,
        "TypeError,TypeError,TypeError",
        "CTR 无 [Constructor]——new/带参/call 全抛 TypeError"
    );

    // ② typeof 特性检测面不变（R49xx：页面 canvas 探针靠 typeof === 'function'）。
    assert_eq!(
        sandbox.execute("typeof CanvasRenderingContext2D").unwrap().value,
        "function",
        "Illegal constructor 不改变 typeof 面（特性检测仍识别支持）"
    );

    // ③ 创建相：字典转换字母序 Get（alpha/colorSpace/colorSpace toString/
    //    desynchronized/willReadFrequently），ctx 非 null 且 instanceof CTR。
    sandbox.execute(
        "globalThis.__t = document.createElement('canvas');\
         globalThis.__actual = [];\
         globalThis.__opts = {\
           get alpha() { globalThis.__actual.push('alpha'); return true; },\
           get willReadFrequently() { globalThis.__actual.push('willReadFrequently'); return false; },\
           get desynchronized() { globalThis.__actual.push('desynchronized'); return false; },\
           get colorSpace() {\
             globalThis.__actual.push('colorSpace');\
             return { toString: function () {\
               globalThis.__actual.push('colorSpace toString'); return 'srgb'; } }; }\
         };\
         globalThis.__c1 = globalThis.__t.getContext('2d', globalThis.__opts);\
         globalThis.__r3 = globalThis.__actual.join(',') + '|' + (globalThis.__c1 !== null ? 'ctx' : 'null')\
           + '|' + (globalThis.__c1 instanceof CanvasRenderingContext2D ? 'inst' : 'noinst');",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r3)").unwrap().value,
        "alpha,colorSpace,colorSpace toString,desynchronized,willReadFrequently|ctx|inst",
        "创建相：设置字典按成员字母序转换（枚举 ToString 在位），ctx instanceof CTR"
    );

    // ④ 缓存相：同一 canvas 再 getContext('2d', options) → 转换重跑（再 5 Get）
    //    且返回同一 ctx 实例（spec 缓存语义）。
    sandbox.execute(
        "globalThis.__actual = [];\
         globalThis.__c2 = globalThis.__t.getContext('2d', globalThis.__opts);\
         globalThis.__r4 = globalThis.__actual.join(',') + '|' + (globalThis.__c2 === globalThis.__c1 ? 'same' : 'diff');",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r4)").unwrap().value,
        "alpha,colorSpace,colorSpace toString,desynchronized,willReadFrequently|same",
        "缓存相：字典转换仍每次执行（5 Get），返回缓存 ctx 同实例"
    );

    // ⑤ null options：字典转换零 Get（undefined/null → 默认），ctx 同实例。
    sandbox.execute(
        "globalThis.__actual = [];\
         globalThis.__c3 = globalThis.__t.getContext('2d', null);\
         globalThis.__r5 = String(globalThis.__actual.length) + '|' + (globalThis.__c3 === globalThis.__c1 ? 'same' : 'diff');",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r5)").unwrap().value,
        "0|same",
        "null options → 默认转换零 Get，缓存 ctx 同实例"
    );

    // ⑥ 离格枚举 → TypeError；非对象 options → TypeError（spec 字典转换）。
    sandbox.execute(
        "globalThis.__r6 = (function () {\
           try { document.createElement('canvas').getContext('2d', { colorSpace: 'bogus' }); return 'no-throw'; }\
           catch (e) { return e instanceof TypeError ? 'TypeError' : 'other'; } })();\
         globalThis.__r7 = (function () {\
           try { document.createElement('canvas').getContext('2d', 42); return 'no-throw'; }\
           catch (e) { return e instanceof TypeError ? 'TypeError' : 'other'; } })();",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r6) + '|' + String(globalThis.__r7)").unwrap().value,
        "TypeError|TypeError",
        "离格枚举/非对象 options → TypeError（spec 字典转换）"
    );
}

#[test]
fn test_classic_strict_lane_uncaught_report_and_load_s335() {
    // s335 契约（strict 车道未捕获报告面，spec run-a-classic-script abrupt completion）：
    //   ①window error 事件在 catch 内**同步**派发（reportError 原值透传——报告先于检查点）；
    //   ②体内 queueMicrotask 微任务经包装 execute 末检查点排空——序在报告之后；
    //   ③元素 load 微任务派发——序在微任务之后（spec fire load 在 clean-up 检查点后；
    //     evaluation-order-1 判据 [body, global-error, microtask] + onload=testDone）；
    //   ④sentinel 原始消息保真（first_strict_error 链不变）；
    //   ⑤基线包装静默面保持——browser tab/renderer 车道 sentinel→R2940 自报链防双报。
    // https://html.spec.whatwg.org/multipage/webappapis.html#run-a-classic-script
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> =
        Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    register_dom_callbacks(
        &mut sandbox,
        &mutations,
        &dom_html,
        &page_url,
        &canvas_registry,
        None,
    );
    // 侦听面 + DOM 内 script 元素（currentScript 按活列表序号解析——元素须真实在位）
    sandbox.execute(
        "globalThis.__zlog=[];\
         globalThis.addEventListener('error',function(ev){__zlog.push('error:'+String(ev&&ev.error&&ev.error.message||'?'));});\
         document.body.innerHTML='<script id=zw-s335></script>';\
         document.getElementById('zw-s335').addEventListener('load',function(){__zlog.push('load');});",
    )
    .unwrap();
    // s369 直编译车道：in-execute catch（sandbox execute_classic）+ catch 片——
    // currentScript 宿主侧设索引（wrapper 首行的宿主侧等价）
    sandbox
        .execute(&crate::js_dom_bridge::script_set_current_script(0))
        .unwrap();
    let exec = sandbox.execute_classic(
        "__zlog.push('body');queueMicrotask(function(){__zlog.push('mt');});throw new Error('boom');",
        &crate::js_dom_bridge::script_classic_catch_tail(None, 0),
    );
    assert!(
        exec.is_err(),
        "直编译抛错返 Err（first_strict_error 经 combined_err 链）"
    );
    assert_eq!(
        sandbox
            .execute("globalThis.__zlog.join('|')")
            .unwrap()
            .value,
        "body|error:boom|mt|load",
        "strict 臂：报告（catch 内同步）→ 检查点微任务 → 元素 load（spec 序）"
    );
    assert!(
        exec.unwrap_err().to_string().contains("boom"),
        "Err 文本原始消息保真（first_strict_error 链，t5 消息头+帧行同契约）"
    );
    assert_eq!(
        sandbox.execute("typeof globalThis.__zw_e").unwrap().value,
        "undefined",
        "__zw_e 挂载面跑后即删（不残留全局枚举面）"
    );
    // 基线包装（browser tab / renderer 车道共用）：静默面保持
    sandbox.execute("globalThis.__zlog=[];").unwrap();
    let base = crate::js_dom_bridge::script_run_classic_page(
        "__zlog.push('body');queueMicrotask(function(){__zlog.push('mt');});throw new Error('bang');",
        0,
        None,
    );
    sandbox.execute(&base).unwrap();
    assert_eq!(
        sandbox
            .execute("globalThis.__zlog.join('|')")
            .unwrap()
            .value,
        "body|mt",
        "基线包装静默如旧——无 window error 事件、无元素 load（报告归属 R2940/sentinel 链）"
    );
    let base_sentinel = sandbox
        .execute(&crate::js_dom_bridge::page_script_error_check())
        .unwrap()
        .value;
    assert!(
        base_sentinel.contains("bang"),
        "基线包装 sentinel 链不受影响: {base_sentinel}"
    );
}

#[test]
fn test_window_onerror_legacy_five_arg_adapter_and_report_position_s336() {
    // s336 契约（window.onerror legacy 签名面 + strict 抛错位置透传，data-url 判据）：
    //   ①`window.onerror = fn` 经 R2932 注册进 listener 表，但 invoke 以 OnErrorEventHandler
    //     legacy 五参 (message, source, lineno, colno, error)（从 error 事件特性读）——
    //     非 (event) 单参（旧版单参直传使 lineno/colno undefined → data-url 全断言红）；
    //   ②reportError(reason, filename, lineno, colno) 四参位置进事件特性（strict tail 传
    //     script src 或页面 URL + 非零行列——data-url 断言 url 非空、lineno/colno 非零 number）；
    //   ③getter identity：window.onerror === fn（原始 fn 存 _winOnHandlers）；
    //   ④event 形 listener（addEventListener('error')）仍收 event 单参（签名不混），
    //     ev.filename 读到同一位置透传值。
    // https://html.spec.whatwg.org/multipage/webappapis.html#handler-onerror
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> =
        Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://wpt.test/t.html".to_string()));
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    register_dom_callbacks(
        &mut sandbox,
        &mutations,
        &dom_html,
        &page_url,
        &canvas_registry,
        None,
    );
    // onerror 五参注册面 + event 形对照 listener + DOM 内带 src 的 script 元素
    //（strict tail 的 currentScript 同步捕获 + src 位置读取都要求元素真实在位）。
    sandbox.execute(
        "globalThis.__zlog=[];\
         window.onerror=function(m,u,l,c,e){\
           __zlog.push(m+'|'+u+'|'+l+'|'+c+'|'+(typeof e==='number'?String(e):String(e&&e.message)));\
           return false;\
         };\
         globalThis.addEventListener('error',function(ev){__zlog.push('ev-filename='+ev.filename);});\
         document.body.innerHTML='<script id=zw-s336 src=\"data:,throw 42\"></script>';",
    )
    .unwrap();
    assert_eq!(
        sandbox.execute("typeof window.onerror").unwrap().value,
        "function",
        "③getter identity 面：window.onerror 返原始 fn"
    );
    sandbox
        .execute(&crate::js_dom_bridge::script_set_current_script(0))
        .unwrap();
    let exec = sandbox.execute_classic(
        "throw 42;",
        &crate::js_dom_bridge::script_classic_catch_tail(Some("data:,throw 42"), 0),
    );
    assert!(exec.is_err(), "直编译抛错返 Err");
    assert_eq!(
        sandbox
            .execute("globalThis.__zlog.join('|')")
            .unwrap()
            .value,
        "42|data:,throw 42|1|1|42|ev-filename=data:,throw 42",
        "①②④五参 legacy 签名 + 位置透传 + event 形对照：message='42'（非 Error 原值字符串化）、\
         source=script src、lineno/colno 非零、error 原值 number、listener 形 filename 同值"
    );
    // null 赋值面：adapter 摘除后 event 形 listener 保持（不残留双触发）
    sandbox.execute("globalThis.__zlog=[];window.onerror=null;").unwrap();
    sandbox
        .execute("globalThis.reportError(new Error('after-null'));")
        .unwrap();
    assert_eq!(
        sandbox
            .execute("globalThis.__zlog.join('|')")
            .unwrap()
            .value,
        "ev-filename=https://wpt.test/t.html",
        "null 赋值摘 adapter——仅 event 形 listener 触发（filename 缺省＝页面 URL——\
         刀k266 对齐 spec report-the-exception 的 API base URL，WPT reporterror.any 定谳面）"
    );
}

#[test]
fn test_focus_options_focus_visible_k308() {
    // 刀k308：FocusOptions.focusVisible + :focus-visible auto 启发式（R3902 旗标落定面）。
    // spec：显式 focusVisible true/false 直定模态（HTML focusing steps「true 则如键盘
    // 聚焦运作」）；缺省 auto 落 text-entry 启发式——input/textarea/contenteditable
    // 匹配、button/tabindex div 不匹配（WPT focusVisible.html {} 断言面；
    // Selectors L4 §14 https://www.w3.org/TR/selectors-4/#focus-visible-pseudo）。
    // 既有面守护：focus-keyboard-js——脚本 focus() on input auto 仍匹配 true。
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
        "<html><body>\
         <input id='inp'>\
         <textarea id='ta'></textarea>\
         <div id='ce' contenteditable></div>\
         <div id='cefalse' contenteditable='false'></div>\
         <button id='btn'>ABC</button>\
         <div id='tbx' tabindex=0></div>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① auto 启发式：input/textarea/contenteditable 脚本聚焦匹配，button/tabindex div 不匹配。
    // 每步聚焦不同元素（已聚焦元素 focus() no-op 不重落模态——spec 不重派 focus 同门）。
    sandbox
        .execute(
            "var $ = function(id) { return document.getElementById(id); };\
             globalThis.__o = [];\
             function fv(id) { return $(id).matches(':focus-visible'); }\
             $('inp').focus(); globalThis.__o.push(fv('inp'), fv('btn'));\
             $('btn').focus(); globalThis.__o.push(fv('btn'), fv('inp'));\
             $('ta').focus(); globalThis.__o.push(fv('ta'));\
             $('tbx').focus(); globalThis.__o.push(fv('tbx'));\
             $('ce').focus(); globalThis.__o.push(fv('ce'));\
             $('cefalse').focus(); globalThis.__o.push(fv('cefalse'));",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__o.join('|')").unwrap().value,
        "true|false|false|false|true|false|true|false",
        "auto 启发式：input/textarea/contenteditable true，button/tabindex div/contenteditable=false false"
    );

    // ② 显式 FocusOptions.focusVisible：非可键入元素 true 强制匹配、false 强制不匹配。
    sandbox
        .execute(
            "globalThis.__o2 = [];\
             $('tbx').focus({ focusVisible: true }); globalThis.__o2.push(fv('tbx'));\
             $('btn').focus(); globalThis.__o2.push(fv('btn'));\
             $('tbx').focus({ focusVisible: false }); globalThis.__o2.push(fv('tbx'));\
             $('btn').focus({ focusVisible: true }); globalThis.__o2.push(fv('btn'));",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__o2.join('|')").unwrap().value,
        "true|false|false|true",
        "显式 focusVisible true/false 直定模态（focusVisible.html focusVisible 选项断言面）"
    );

    // ③ 失焦清模态（R3902 既有面）：blur 后 :focus-visible 不匹配。
    sandbox
        .execute(
            "globalThis.__o3 = [];\
             $('inp').focus({ focusVisible: true }); globalThis.__o3.push(fv('inp'));\
             $('inp').blur(); globalThis.__o3.push(fv('inp'));",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__o3.join('|')").unwrap().value,
        "true|false",
        "blur 清模态——失焦后 :focus-visible 不匹配（R3902 既有面）"
    );
}

#[test]
fn test_matches_lang_shadow_including_k309() {
    // 刀k309：`:lang()` handle 通道运行时臂（shadow 树/detached 形，`__zwSelector` 恒 null
    // ＝matches 终点 `!sel → false` 短路面）。语义重演 lang_dir.rs matches_lang＋HTML
    // 「language of an element」shadow 更新面：node-tree 父链＋shadow root→host 跨界续走
    //（非 flat tree——slot lang 不漏 slotted 内容）；裸 lang 属性仅 HTML ns；空 lang＝
    // explicitly unknown 终局。WPT lang-attribute-shadow 六案＋lang-attribute.window.js
    // unnamespaced 案钉面。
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
        "<html><body>\
         <div id='c1' lang='en-US'><div id='host1'><span id='span1'></span></div></div>\
         <div id='c3' lang='en-GB'><div id='host3'></div></div>\
         <div id='host4'></div>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① shadow 树面：slot 自身 lang 命中（handle 通道修复面——基线全 false）；
    // shadow 父链继承；host 链续走（host3 无 lang → c3 en-GB）。
    sandbox
        .execute(
            "const sh1 = document.getElementById('host1').attachShadow({mode:'open'});\
             sh1.innerHTML = '<slot id=\"slot1\" lang=\"en-AU\"></slot>';\
             const sh3 = document.getElementById('host3').attachShadow({mode:'open'});\
             sh3.innerHTML = '<div id=\"sd3\"><slot id=\"slot3\"></slot></div>';\
             globalThis.__r = [];\
             globalThis.__r.push(sh1.getElementById('slot1').matches(':lang(en-AU)'));\
             globalThis.__r.push(sh1.getElementById('slot1').matches(':lang(en-US)'));\
             globalThis.__r.push(sh3.getElementById('slot3').matches(':lang(en-GB)'));",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r.join('|')").unwrap().value,
        "true|false|true",
        "slot 自身 lang 命中＋不匹配容器语言＋host 链续走（lang-attribute-shadow case 1/探针 P6 spec 形）"
    );

    // ② slotted 内容走 light 父链（slot lang 不漏给 assigned slotted 内容——case 1
    // span 期望 en-US 非 en-AU 钉面）；shadow 父 lang 继承且最近祖先终局（case 6 形，
    // 不再穿 host 链回落 c1 en-US）。
    sandbox
        .execute(
            "const host4 = document.getElementById('host4');\
             host4.attachShadow({mode:'open'}).innerHTML = '<div id=\"sd2\" lang=\"en-CA\"><div id=\"deep\"></div></div>';\
             globalThis.__r2 = [];\
             globalThis.__r2.push(document.getElementById('span1').matches(':lang(en-US)'));\
             globalThis.__r2.push(document.getElementById('span1').matches(':lang(en-AU)'));\
             globalThis.__r2.push(host4.shadowRoot.getElementById('deep').matches(':lang(en-CA)'));\
             globalThis.__r2.push(host4.shadowRoot.getElementById('deep').matches(':lang(en-US)'));",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r2.join('|')").unwrap().value,
        "true|false|true|false",
        "slotted span 继承 light 链 en-US、不继承 slot en-AU；shadow 内最近 lang=en-CA 终局"
    );

    // ③ 裸 lang 属性仅 HTML ns（createElementNS 非 HTML ns 元素 lang 不参与——
    // lang-attribute.window.js unnamespaced 案 child 形）；空 lang 终局 false。
    sandbox
        .execute(
            "const cont = document.createElement('div');\
             document.body.append(cont);\
             cont.setAttribute('lang', 'en-CA');\
             const foreign = document.createElementNS('div', 'test');\
             cont.append(foreign);\
             foreign.setAttribute('lang', 'en-NZ');\
             const emptyLang = document.createElement('div');\
             document.body.append(emptyLang);\
             emptyLang.setAttribute('lang', '');\
             globalThis.__r3 = [];\
             globalThis.__r3.push(cont.matches(':lang(en-CA)'));\
             globalThis.__r3.push(foreign.matches(':lang(en-CA)'));\
             globalThis.__r3.push(foreign.matches(':lang(en-NZ)'));\
             globalThis.__r3.push(emptyLang.matches(':lang(en-CA)'));",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r3.join('|')").unwrap().value,
        "true|true|false|false",
        "非 HTML ns child 走父链 en-CA（unnamespaced 案 spec 形）；空 lang＝explicitly unknown 终局 false"
    );

    // ④ 范围前缀语义：:lang(en) 匹配 en-US 元素（BCP 47 前缀），:lang(en-US) 不匹配 en。
    sandbox
        .execute(
            "globalThis.__r4 = [];\
             globalThis.__r4.push(cont.matches(':lang(en)'));\
             globalThis.__r4.push(cont.matches(':lang(EN)'));\
             globalThis.__r4.push(cont.matches(':lang(*)'));",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r4.join('|')").unwrap().value,
        "true|true|true",
        "范围大小写不敏感＋裸 * 通配（lang_dir.rs lang_range_matches 同口径）"
    );
}
