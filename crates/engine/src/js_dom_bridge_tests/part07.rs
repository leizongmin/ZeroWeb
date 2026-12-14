#[test]
fn test_event_subclasses2_r2812() {
    // R2812：Event 子类簇 #2——HashChangeEvent / PopStateEvent / StorageEvent / ProgressEvent /
    // TransitionEvent / AnimationEvent（均 extends Event）。SPA hash/history 路由 + 跨标签页 storage 同步 +
    // XHR/资源加载进度 + CSS 过渡/动画回调高频。复用 R2811 _defineEventSubclass 工厂 + createEvent map 扩展。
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

    // feature-detection：6 构造器均为 function + instanceof Event。
    sandbox
        .execute(
            "globalThis.__fns = ['HashChangeEvent','PopStateEvent','StorageEvent','ProgressEvent',\
               'TransitionEvent','AnimationEvent']\
               .map(function(n){ return typeof globalThis[n] === 'function'; }).every(Boolean);\
             globalThis.__chain = new ProgressEvent('load') instanceof Event;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__fns)").unwrap().value,
        "true",
        "6 构造器须均为 function"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__chain)").unwrap().value,
        "true",
        "子类 instanceof Event"
    );

    // HashChangeEvent: oldURL/newURL（SPA hash 路由）。
    sandbox
        .execute(
            "globalThis.__he = new HashChangeEvent('hashchange', { oldURL: '#/a', newURL: '#/b' });\
             globalThis.__heOld = __he.oldURL; globalThis.__heNew = __he.newURL;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__heOld)").unwrap().value,
        "#/a",
        "HashChangeEvent oldURL"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__heNew)").unwrap().value,
        "#/b",
        "HashChangeEvent newURL"
    );

    // PopStateEvent: state（history 路由）。
    sandbox
        .execute("globalThis.__ps = new PopStateEvent('popstate', { state: { page: 2 } }); globalThis.__psS = __ps.state.page;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__psS)").unwrap().value,
        "2",
        "PopStateEvent state"
    );

    // StorageEvent: key/newValue/oldValue/url/storageArea（跨标签页 storage 同步）。
    sandbox
        .execute(
            "globalThis.__se = new StorageEvent('storage', { key: 'k', newValue: 'v2', oldValue: 'v1', url: 'http://x' });\
             globalThis.__seKey = __se.key; globalThis.__seNew = __se.newValue; globalThis.__seOld = __se.oldValue;\
             globalThis.__seUrl = __se.url; globalThis.__seArea = __se.storageArea;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__seKey)").unwrap().value,
        "k",
        "StorageEvent key"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__seNew)").unwrap().value,
        "v2",
        "StorageEvent newValue"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__seOld)").unwrap().value,
        "v1",
        "StorageEvent oldValue"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__seUrl)").unwrap().value,
        "http://x",
        "StorageEvent url"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__seArea)").unwrap().value,
        "null",
        "StorageEvent storageArea 默认 null"
    );

    // ProgressEvent: lengthComputable/loaded/total + 默认（XHR/资源加载进度）。
    sandbox
        .execute(
            "globalThis.__pe = new ProgressEvent('progress', { lengthComputable: true, loaded: 50, total: 100 });\
             globalThis.__peLC = __pe.lengthComputable; globalThis.__peL = __pe.loaded; globalThis.__peT = __pe.total;\
             globalThis.__peDef = new ProgressEvent('load').lengthComputable;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__peLC)").unwrap().value,
        "true",
        "ProgressEvent lengthComputable"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__peL)").unwrap().value,
        "50",
        "ProgressEvent loaded"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__peT)").unwrap().value,
        "100",
        "ProgressEvent total"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__peDef)").unwrap().value,
        "false",
        "ProgressEvent lengthComputable 默认 false"
    );

    // TransitionEvent / AnimationEvent: propertyName/animationName + elapsedTime + pseudoElement。
    sandbox
        .execute(
            "globalThis.__te = new TransitionEvent('transitionend', { propertyName: 'opacity', elapsedTime: 0.5 });\
             globalThis.__teP = __te.propertyName; globalThis.__teE = __te.elapsedTime;\
             globalThis.__ae = new AnimationEvent('animationend', { animationName: 'fade', elapsedTime: 1.2 });\
             globalThis.__aeN = __ae.animationName; globalThis.__aeE = __ae.elapsedTime;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__teP)").unwrap().value,
        "opacity",
        "TransitionEvent propertyName"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__teE)").unwrap().value,
        "0.5",
        "TransitionEvent elapsedTime"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__aeN)").unwrap().value,
        "fade",
        "AnimationEvent animationName"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__aeE)").unwrap().value,
        "1.2",
        "AnimationEvent elapsedTime"
    );

    // createEvent 映射（map）：createEvent('StorageEvent') instanceof StorageEvent（StorageEvent legacy createable）。
    sandbox
        .execute(
            "globalThis.__cse = document.createEvent('StorageEvent') instanceof StorageEvent;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cse)").unwrap().value,
        "true",
        "createEvent('StorageEvent') instanceof StorageEvent"
    );
    // R17：ProgressEvent 是 non-createable modern event interface（spec createEvent 仅支持 legacy；
    // WPT someNonCreateableEvents）→ createEvent('ProgressEvent') 抛 NotSupportedError（不再 lenient 返实例）。
    sandbox
        .execute(
            "globalThis.__cpr = (function(){ try { document.createEvent('ProgressEvent'); return 'no-throw'; }\
             catch(e){ return e instanceof DOMException && e.name; } })();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cpr)").unwrap().value,
        "NotSupportedError",
        "createEvent('ProgressEvent') 抛 NotSupportedError（non-createable，R17）"
    );
    // R14：spec 合规——未知 event type 抛 NotSupportedError（不再 lenient 回落 Event）。
    sandbox
        .execute(
            "globalThis.__cuk = (function(){ try { document.createEvent('UnknownEvent'); return 'no-throw'; }\
             catch(e){ return e instanceof DOMException && e.name; } })();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cuk)").unwrap().value,
        "NotSupportedError",
        "createEvent(未知 type) 抛 NotSupportedError（spec，R14）"
    );
}

#[test]
fn test_custom_elements_r2813() {
    // R2813：customElements (CustomElementRegistry) scoped registry slice——web components 生态门控。
    // define/get/getName/whenDefined（同步 bookkeeping + whenDefined Promise）+ upgrade stub defer。
    // 诚实 defer element upgrade + lifecycle 回调（element proxy 非 ctor 实例 + 需 mutation 观察——深项）。
    // Promise.then 经 execute 末 microtask checkpoint 派发（同 R2774），下 execute 可读。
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

    // feature-detection：typeof customElements === 'object'。
    assert_eq!(
        sandbox.execute("typeof customElements").unwrap().value,
        "object",
        "window.customElements 须存在（object）"
    );

    // define（class extends HTMLElement）+ get 返同 ctor + getName 反查。
    sandbox
        .execute(
            "globalThis.MyEl = class MyEl extends HTMLElement {};\
             customElements.define('my-el', globalThis.MyEl);\
             globalThis.__same = (customElements.get('my-el') === globalThis.MyEl);\
             globalThis.__name = customElements.getName(globalThis.MyEl);\
             globalThis.__missing = customElements.get('no-such');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__same)").unwrap().value,
        "true",
        "get(name) 返已注册 ctor"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__name)").unwrap().value,
        "my-el",
        "getName(ctor) 反查 name"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__missing)").unwrap().value,
        "undefined",
        "get(未注册) 返 undefined"
    );

    // 无效名抛：'div'（无连字符）/ 'MyEl'（大写）/ 'font-face'（reserved）。
    sandbox
        .execute(
            "function _try(fn){ try { fn(); return 'no-throw'; } catch(e){ return 'threw'; } }\
             globalThis.__bad1 = _try(function(){ customElements.define('div', function(){}); });\
             globalThis.__bad2 = _try(function(){ customElements.define('MyEl', function(){}); });\
             globalThis.__bad3 = _try(function(){ customElements.define('font-face', function(){}); });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__bad1)").unwrap().value,
        "threw",
        "无连字符名须抛"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__bad2)").unwrap().value,
        "threw",
        "大写名须抛"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__bad3)").unwrap().value,
        "threw",
        "reserved 名须抛"
    );

    // 重复名抛 / 重复 ctor 抛 / ctor 非 function 抛。
    sandbox
        .execute(
            "globalThis.__dupName = _try(function(){ customElements.define('my-el', function(){}); });\
             globalThis.__dupCtor = _try(function(){ customElements.define('other-el', globalThis.MyEl); });\
             globalThis.__notFn = _try(function(){ customElements.define('ok-el', 42); });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__dupName)").unwrap().value,
        "threw",
        "重复名须抛"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__dupCtor)").unwrap().value,
        "threw",
        "重复 ctor 须抛"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__notFn)").unwrap().value,
        "threw",
        "ctor 非 function 须抛"
    );

    // whenDefined 已定义 → Promise<ctor> resolve（execute 末 microtask 派发，下 execute 可读）。
    sandbox
        .execute(
            "globalThis.__wdCtor = null; globalThis.__wd = false;\
             customElements.whenDefined('my-el').then(function(c){ globalThis.__wdCtor = (c === globalThis.MyEl); globalThis.__wd = true; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__wd)").unwrap().value,
        "true",
        "whenDefined(已定义) resolve"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__wdCtor)").unwrap().value,
        "true",
        "whenDefined resolve 值为 ctor"
    );

    // whenDefined pending → define 触发 resolve（先挂起，下 execute define，再下 execute 读）。
    sandbox
        .execute(
            "globalThis.__later = false; globalThis.__laterCtor = null;\
             customElements.whenDefined('pending-el').then(function(c){ globalThis.__laterCtor = c; globalThis.__later = true; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__later)").unwrap().value,
        "false",
        "未 define 前 whenDefined pending 不 resolve"
    );
    sandbox
        .execute("globalThis.PendingEl = class extends HTMLElement {}; customElements.define('pending-el', globalThis.PendingEl);")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__later)").unwrap().value,
        "true",
        "define 触发挂起的 whenDefined resolve"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__laterCtor === globalThis.PendingEl)")
            .unwrap()
            .value,
        "true",
        "挂起 resolve 值为 define 的 ctor"
    );

    // whenDefined 无效名 → Promise reject（.catch）。
    sandbox
        .execute(
            "globalThis.__rej = false;\
             customElements.whenDefined('BadName').catch(function(){ globalThis.__rej = true; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rej)").unwrap().value,
        "true",
        "whenDefined(无效名) reject"
    );

    // upgrade(root) no-op 不抛（defer，element proxy 非 ctor 实例）。
    sandbox
        .execute("globalThis.__up = _try(function(){ customElements.upgrade(document.body); });")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__up)").unwrap().value,
        "no-throw",
        "upgrade no-op 不抛"
    );
}

#[test]
fn test_history_pushstate_r2814() {
    // R2814：history session history stack——SPA 路由核心（react-router / vue-router 等）。原 stub no-op，
    // 现实现 in-memory entries + cursor：pushState/replaceState 维护 state/length，back/forward/go 移 cursor
    // + _defer 异步派发 popstate（window listener，复用 R2812 PopStateEvent）。popstate 经 execute 末
    // microtask 派发，下 execute 可读（同 R2774）。已知限制：仅 in-memory（不更新 location / 不接 host 导航）。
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

    // 初始 length=1 / state=null；pushState 推进 length + state；replaceState 原地替换 state 不增 length。
    sandbox
        .execute(
            "globalThis.__initLen = history.length;\
             globalThis.__initState = history.state;\
             history.pushState({ page: 1 }, '', '/a');\
             globalThis.__len2 = history.length; globalThis.__st2 = history.state.page;\
             history.pushState({ page: 2 }, '', '/b');\
             globalThis.__len3 = history.length; globalThis.__st3 = history.state.page;\
             history.replaceState({ page: 20 }, '', '/b2');\
             globalThis.__len3b = history.length; globalThis.__st3b = history.state.page;\
             globalThis.__sr = history.scrollRestoration;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__initLen)").unwrap().value,
        "1",
        "初始 length=1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__initState)").unwrap().value,
        "null",
        "初始 state=null"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__len2)").unwrap().value,
        "2",
        "pushState 后 length=2"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__st2)").unwrap().value,
        "1",
        "pushState state.page=1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__len3)").unwrap().value,
        "3",
        "二次 pushState length=3"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__st3)").unwrap().value,
        "2",
        "state.page=2"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__len3b)").unwrap().value,
        "3",
        "replaceState 不增 length=3"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__st3b)").unwrap().value,
        "20",
        "replaceState state.page=20"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__sr)").unwrap().value,
        "auto",
        "scrollRestoration='auto'"
    );

    // 安装 popstate listener + back() → cursor 回退到 {page:1}（execute 末 microtask 派发 popstate）。
    sandbox
        .execute(
            "globalThis.__popState = null;\
             addEventListener('popstate', function(e){ globalThis.__popState = e.state; });\
             history.back();",
        )
        .unwrap();
    sandbox
        .execute(
            "globalThis.__popPage = globalThis.__popState ? globalThis.__popState.page : null;\
             globalThis.__curState = history.state.page; globalThis.__curLen = history.length;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__popPage)").unwrap().value,
        "1",
        "back() popstate 携带 state.page=1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__curState)").unwrap().value,
        "1",
        "back() 后 history.state 回到 entry page=1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__curLen)").unwrap().value,
        "3",
        "back() 不改 length=3"
    );

    // forward() → cursor 前进到 {page:20}，popstate 携带 {page:20}。
    sandbox.execute("history.forward();").unwrap();
    sandbox
        .execute("globalThis.__fwdPop = globalThis.__popState.page; globalThis.__fwdCur = history.state.page;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__fwdPop)").unwrap().value,
        "20",
        "forward() popstate state.page=20"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__fwdCur)").unwrap().value,
        "20",
        "forward() 后 state.page=20"
    );

    // go(-2) → cursor 回到 idx0（state=null）；go(0) 不动。
    sandbox.execute("history.go(-2);").unwrap();
    sandbox
        .execute("globalThis.__goStateIsNull = (history.state === null);")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__goStateIsNull)").unwrap().value,
        "true",
        "go(-2) 回到初始 entry state=null"
    );

    // 截断：cursor 在 idx0 时 pushState → forward entries 截断 + 新 entry → length=2。
    sandbox
        .execute(
            "history.pushState({ page: 9 }, '', '/x');\
             globalThis.__truncLen = history.length; globalThis.__truncSt = history.state.page;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__truncLen)").unwrap().value,
        "2",
        "back 后 pushState 截断 forward → length=2"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__truncSt)").unwrap().value,
        "9",
        "截断后 state.page=9"
    );

    // go(99) 越界 clamp 到末尾不抛（state 末 entry）。
    sandbox
        .execute(
            "globalThis.__oob = (function(){ try { history.go(99); return 'ok'; } catch(e){ return 'threw'; } })();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__oob)").unwrap().value,
        "ok",
        "go(越界) 不抛（no-op）"
    );
}

#[test]
fn test_history_go_out_of_range_noop_r3004() {
    // R3004：history.go(delta) 越界须为 **no-op**（不动 cursor、不派发 popstate）——spec/MDN：「out-of-range
    // delta does nothing」。旧实现 clamp target 到 [0,len-1] 后移动 + 派发 popstate（SPA router 计算的 delta
    // 过冲时误导航到边界）。经 history.state 同步可观测：越界 go 后 state 不变；in-range go 正常移动。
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

    // 建 3 entry（init null + a + b），back 到中间（cursor 在 a，state.page=1）。
    // M2-S3：back/forward/go 入队 task 末尾（spec traverse 排队；WPT 004）——microtask 在
    // execute 边界 drain，结算态在下一次 execute 读。
    sandbox
        .execute(
            "history.pushState({ page: 1 }, '', '/a');\
             history.pushState({ page: 2 }, '', '/b');\
             history.back();",
        )
        .unwrap();
    sandbox
        .execute(
            "globalThis.__midState = history.state.page;\
             globalThis.__midLen = history.length;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__midState)").unwrap().value,
        "1",
        "back 后 cursor 在中间 entry state.page=1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__midLen)").unwrap().value,
        "3",
        "length=3"
    );

    // go(-100) 越界（仅能回退 1）→ no-op：state 不变（仍 page=1），length 不变。
    sandbox.execute("history.go(-100);").unwrap();
    sandbox
        .execute(
            "globalThis.__afterBack = history.state.page;\
             globalThis.__afterBackLen = history.length;\
             globalThis.__oobBack = (function(){ try { return 'ok'; } catch(e){ return 'threw'; } })();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__oobBack)").unwrap().value,
        "ok",
        "go(-100) 越界不抛"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__afterBack)").unwrap().value,
        "1",
        "go(-100) 越界 no-op：state 不变 page=1（旧 clamp 会移到 idx0 state=null）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__afterBackLen)").unwrap().value,
        "3",
        "go(-100) 越界 length 不变=3"
    );

    // go(100) 越界（仅能前进 1）→ no-op：state 不变。
    sandbox.execute("history.go(100);").unwrap();
    sandbox
        .execute("globalThis.__afterFwd = history.state.page;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__afterFwd)").unwrap().value,
        "1",
        "go(100) 越界 no-op：state 不变 page=1（旧 clamp 会移到 idx2 state.page=2）"
    );

    // in-range go(-1) 正常移动（state→null，回 init entry）。
    sandbox.execute("history.go(-1);").unwrap();
    sandbox
        .execute("globalThis.__inRangeBack = (history.state === null);")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__inRangeBack)").unwrap().value,
        "true",
        "in-range go(-1) 正常回退到 init entry state=null"
    );

    // in-range go(2) 正常前进（state→page=2，b entry）。
    sandbox.execute("history.go(2);").unwrap();
    sandbox
        .execute("globalThis.__inRangeFwd = history.state.page;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__inRangeFwd)").unwrap().value,
        "2",
        "in-range go(2) 正常前进到 b entry state.page=2"
    );

    // go(0) 不移动（headless 无真 reload，近似 no-op：state 不变）。
    sandbox
        .execute(
            "history.go(0);\
             globalThis.__goZero = history.state.page;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__goZero)").unwrap().value,
        "2",
        "go(0) 不移动：state 仍 page=2（headless 近似 reload no-op）"
    );
}

#[test]
fn test_node_relation_implementation_r2815() {
    // R2815：document.implementation (DOMImplementation) + 节点关系方法（getRootNode/compareDocumentPosition/
    // isSameNode）+ Node.DOCUMENT_POSITION_* 常量。compareDocumentPosition bitmask 经 _ancestorChain + LCA +
    // __zw_element_children 子序比较。createComment defer（需 host DomMutation 桥）。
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
        "<html><body><div id='parent'><div id='a'>A</div><div id='b'>B</div></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // document.implementation.hasFeature 恒 true + createHTMLDocument 返 hollow doc（body/title）。
    sandbox
        .execute(
            "globalThis.__hf = document.implementation.hasFeature('HTML', '1.0');\
             globalThis.__hdoc = document.implementation.createHTMLDocument('hi');\
             globalThis.__hbody = __hdoc.body.tagName; globalThis.__htitle = __hdoc.title;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__hf)").unwrap().value,
        "true",
        "hasFeature 恒 true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__hbody)").unwrap().value,
        "BODY",
        "createHTMLDocument doc.body.tagName BODY"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__htitle)").unwrap().value,
        "hi",
        "createHTMLDocument title 透传"
    );

    // getRootNode：#a 在文档内 → 根是 Document（spec dom-node-getrootnode：沿 parentNode
    // 上行到 null 父为止，documentElement 的 parentNode 是 document[R79]，继续上行到 document）。
    // R136 勘误：旧断言期望 documentElement（html）是 R2815 时 _ancestorChain 只返元素父的
    // shim 旧语义；WPT rootNode.html "must return the document when a node is in document"
    // 断言根 === document。
    sandbox
        .execute(
            "globalThis.__a = document.querySelector('#a');\
             globalThis.__rootIsDoc = (__a.getRootNode() === document);\
             globalThis.__detached = document.createElement('div').getRootNode();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rootIsDoc)").unwrap().value,
        "true",
        "getRootNode() === document（文档内节点的根是 Document）"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__detached === null)")
            .unwrap()
            .value,
        "false",
        "detached 元素 getRootNode() 返自身（非 null）"
    );

    // isSameNode：自身 true / 他节点 false。
    sandbox
        .execute(
            "globalThis.__b = document.querySelector('#b');\
             globalThis.__same = __a.isSameNode(document.querySelector('#a'));\
             globalThis.__diff = __a.isSameNode(__b);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__same)").unwrap().value,
        "true",
        "isSameNode 自身 true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__diff)").unwrap().value,
        "false",
        "isSameNode 他节点 false"
    );

    // compareDocumentPosition bitmask + Node 常量。
    sandbox
        .execute(
            "globalThis.__F = Node.DOCUMENT_POSITION_FOLLOWING;\
             globalThis.__Ct = Node.DOCUMENT_POSITION_CONTAINS;\
             globalThis.__self = __a.compareDocumentPosition(__a);\
             globalThis.__htmlBody = document.documentElement.compareDocumentPosition(document.body);\
             globalThis.__bodyHtml = document.body.compareDocumentPosition(document.documentElement);\
             globalThis.__parent = document.querySelector('#parent');\
             globalThis.__ab = __a.compareDocumentPosition(__b);\
             globalThis.__ba = __b.compareDocumentPosition(__a);\
             globalThis.__parentA = __parent.compareDocumentPosition(__a);\
             globalThis.__aParent = __a.compareDocumentPosition(__parent);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__F)").unwrap().value,
        "4",
        "Node.DOCUMENT_POSITION_FOLLOWING=4"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__Ct)").unwrap().value,
        "8",
        "Node.DOCUMENT_POSITION_CONTAINS=8"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__self)").unwrap().value,
        "0",
        "compareDocumentPosition(自身)=0"
    );
    // html 含 body，body 跟随 html → CONTAINED_BY(16)|FOLLOWING(4)=20。
    assert_eq!(
        sandbox.execute("String(globalThis.__htmlBody)").unwrap().value,
        "20",
        "html.cDP(body)=CONTAINED_BY|FOLLOWING=20"
    );
    // body 看 html：html 含 body + html 先于 body → CONTAINS(8)|PRECEDING(2)=10。
    assert_eq!(
        sandbox.execute("String(globalThis.__bodyHtml)").unwrap().value,
        "10",
        "body.cDP(html)=CONTAINS|PRECEDING=10"
    );
    // a 先于 b（兄弟）→ b 跟随 a → FOLLOWING(4)。
    assert_eq!(
        sandbox.execute("String(globalThis.__ab)").unwrap().value,
        "4",
        "a.cDP(b)=FOLLOWING=4（a 先于 b）"
    );
    // b 看 a → a 先于 b → PRECEDING(2)。
    assert_eq!(
        sandbox.execute("String(globalThis.__ba)").unwrap().value,
        "2",
        "b.cDP(a)=PRECEDING=2"
    );
    // parent 含 a，a 跟随 → CONTAINED_BY|FOLLOWING=20。
    assert_eq!(
        sandbox.execute("String(globalThis.__parentA)").unwrap().value,
        "20",
        "parent.cDP(a)=CONTAINED_BY|FOLLOWING=20"
    );
    // a 看 parent → CONTAINS|PRECEDING=10。
    assert_eq!(
        sandbox.execute("String(globalThis.__aParent)").unwrap().value,
        "10",
        "a.cDP(parent)=CONTAINS|PRECEDING=10"
    );
}

#[test]
fn test_create_comment_r2816() {
    // R2816：document.createComment——注释节点（nodeType 8）。host DomMutation::CreateComment 变体 + apply
    //（doc.create_comment）+ __zw_create_comment callback；shim _commentHandles 标识 nodeType/nodeName +
    // textContent/nodeValue/data 经 query_text_from_mutations（CreateComment arm）读回。框架 placeholder/anchor。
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

    // createComment 返节点：nodeType=8 / nodeName '#comment' / tagName undefined / nodeValue=data=textContent=文本。
    sandbox
        .execute(
            "globalThis.__c = document.createComment('hi there');\
             globalThis.__nt = __c.nodeType;\
             globalThis.__nn = __c.nodeName;\
             globalThis.__tag = __c.tagName;\
             globalThis.__nv = __c.nodeValue;\
             globalThis.__data = __c.data;\
             globalThis.__tc = __c.textContent;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__nt)").unwrap().value,
        "8",
        "createComment nodeType=8"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__nn)").unwrap().value,
        "#comment",
        "nodeName '#comment'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tag)").unwrap().value,
        "undefined",
        "comment tagName undefined"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__nv)").unwrap().value,
        "hi there",
        "nodeValue=注释文本"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__data)").unwrap().value,
        "hi there",
        "data=注释文本"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tc)").unwrap().value,
        "hi there",
        "textContent=注释文本"
    );

    // 区别于 createTextNode（nodeType=3）。
    sandbox
        .execute(
            "globalThis.__t = document.createTextNode('txt');\
             globalThis.__tnt = __t.nodeType;\
             globalThis.__cnt = __c.nodeType;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__tnt)").unwrap().value,
        "3",
        "createTextNode nodeType=3"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__cnt)").unwrap().value,
        "8",
        "createComment 仍 nodeType=8（区别 text）"
    );

    // host 记 CreateComment mutation（验证 host 桥接）。
    let muts = mutations.lock().unwrap();
    let has_comment = muts
        .iter()
        .any(|m| matches!(m, DomMutation::CreateComment { text, .. } if text == "hi there"));
    drop(muts);
    assert!(
        has_comment,
        "createComment 须经 __zw_create_comment 记 DomMutation::CreateComment"
    );

    // 空串/数字参数 lenient 转 string 不抛。
    sandbox
        .execute(
            "globalThis.__ok = (function(){ try { document.createComment(''); document.createComment(42); return 'ok'; } catch(e){ return 'threw'; } })();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ok)").unwrap().value,
        "ok",
        "createComment lenient 不抛"
    );
}

#[test]
fn test_create_processing_instruction_r9() {
    // js-dom M4 R9：document.createProcessingInstruction(target, data)（spec `dom-document-createprocessinginstruction`）——
    // PI 节点（nodeType 7）。polyfill document（part06.js）方法 + spec 校验（target 须合法 Name production、data
    // 不得含 `?>`，违则抛 InvalidCharacterError DOMException）+ __zw_create_processing_instruction callback →
    // DomMutation::CreateProcessingInstruction → apply（doc.create_processing_instruction）。与 native dom_bindings
    // factories.rs R7 对齐（A/B 等价）。shim _piHandles 标识 nodeType/nodeName(=target)/target/data。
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

    // createProcessingInstruction 返节点：nodeType=7 / nodeName=target / tagName undefined / target/data 读回。
    sandbox
        .execute(
            "globalThis.__pi = document.createProcessingInstruction('xml-stylesheet', 'href=\"x.css\"');\
             globalThis.__nt = __pi.nodeType;\
             globalThis.__nn = __pi.nodeName;\
             globalThis.__tag = __pi.tagName;\
             globalThis.__tgt = __pi.target;\
             globalThis.__data = __pi.data;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__nt)").unwrap().value,
        "7",
        "createProcessingInstruction nodeType=7"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__nn)").unwrap().value,
        "xml-stylesheet",
        "nodeName=target"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tag)").unwrap().value,
        "undefined",
        "PI tagName undefined"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tgt)").unwrap().value,
        "xml-stylesheet",
        "target 读回"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__data)").unwrap().value,
        "href=\"x.css\"",
        "data 读回"
    );

    // host 记 CreateProcessingInstruction mutation（验证 host 桥接）。
    let muts = mutations.lock().unwrap();
    let has_pi = muts.iter().any(|m| {
        matches!(m, DomMutation::CreateProcessingInstruction { target, data, .. }
            if target == "xml-stylesheet" && data == "href=\"x.css\"")
    });
    drop(muts);
    assert!(
        has_pi,
        "createProcessingInstruction 须经 __zw_create_processing_instruction 记 DomMutation::CreateProcessingInstruction"
    );

    // spec 校验：非法 target（Name production 失败）抛 InvalidCharacterError。
    sandbox
        .execute(
            "globalThis.__err1 = (function(){ try { document.createProcessingInstruction('0bad', 'x'); return 'no-throw'; }\
             catch(e){ return e instanceof DOMException && e.name; } })();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__err1)").unwrap().value,
        "InvalidCharacterError",
        "非法 target 抛 InvalidCharacterError DOMException"
    );

    // spec 校验：data 含 `?>` 抛 InvalidCharacterError。
    sandbox
        .execute(
            "globalThis.__err2 = (function(){ try { document.createProcessingInstruction('ok', 'a?>b'); return 'no-throw'; }\
             catch(e){ return e instanceof DOMException && e.name; } })();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__err2)").unwrap().value,
        "InvalidCharacterError",
        "data 含 ?> 抛 InvalidCharacterError DOMException"
    );

    // ProcessingInstruction 构造器占位存在（instanceof 不抛 TypeError）。
    sandbox
        .execute(
            "globalThis.__hasPI = (typeof ProcessingInstruction === 'function');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__hasPI)").unwrap().value,
        "true",
        "ProcessingInstruction 构造器占位存在"
    );
}

#[test]
fn test_modern_interaction_stubs_r2817() {
    // R2817：现代交互 API stubs 簇——navigator.clipboard/permissions + element.requestFullscreen +
    // document.fullscreen/exitFullscreen + element/window scroll。headless 无真剪贴板/全屏/滚动 → resolving
    // Promise（clipboard/fullscreen）或 no-op（scroll）。高频 feature-detection 点不抛。Promise 经 execute
    // 末 microtask checkpoint 派发，下 execute 可读（同 R2774/R2814）。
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

    // navigator.clipboard（R2817 stubs + R2964 真实化）：typeof object + writeText/readText 返 Promise +
    // writeText→readText 进程内 store 往返（writeText 同步写 store，readText 读之；execute 末 microtask 派发）。
    assert_eq!(
        sandbox.execute("typeof navigator.clipboard").unwrap().value,
        "object",
        "navigator.clipboard 存在"
    );
    sandbox
        .execute(
            "globalThis.__wb = false; globalThis.__rt = 'X';\
             navigator.clipboard.writeText('hi').then(function(){ globalThis.__wb = true; });\
             navigator.clipboard.readText().then(function(t){ globalThis.__rt = t; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__wb)").unwrap().value,
        "true",
        "clipboard.writeText Promise resolves"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__rt)").unwrap().value,
        "hi",
        "clipboard.readText 返 writeText 写入值（R2964 进程内 store 往返）"
    );

    // navigator.permissions.query → Promise<PermissionStatus state 'prompt'>。
    sandbox
        .execute(
            "globalThis.__perm = null;\
             navigator.permissions.query({ name: 'clipboard' }).then(function(s){ globalThis.__perm = s.state + ':' + s.name; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__perm)").unwrap().value,
        "prompt:clipboard",
        "permissions.query → state 'prompt' + name 透传"
    );

    // element.requestFullscreen → Promise resolves + 设 fullscreenElement=body；exitFullscreen 清 + resolve。
    // （R2817 时 fullscreenElement 恒 null；R2938 升级为 spec-alike 状态追踪；WAB2-M3-s1 增激活门
    // ——先授瞬态激活，详见 test_fullscreen_api_r2938 / test_fullscreen_activation_and_steps_wab2m3s1。）
    sandbox
        .execute(
            "globalThis.__fs = false;\
             globalThis.__zwUserActivate();\
             document.body.requestFullscreen().then(function(){ globalThis.__fs = true; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__fs)").unwrap().value,
        "true",
        "requestFullscreen Promise resolves"
    );
    assert_eq!(
        sandbox
            .execute("String(document.fullscreenElement === document.body)")
            .unwrap()
            .value,
        "true",
        "R2938 fullscreenElement 反映全屏元素（body）"
    );
    sandbox
        .execute("globalThis.__ef = false; document.exitFullscreen().then(function(){ globalThis.__ef = true; });")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ef)").unwrap().value,
        "true",
        "exitFullscreen Promise resolves"
    );
    assert_eq!(
        sandbox.execute("String(document.fullscreenElement)").unwrap().value,
        "null",
        "R2938 exitFullscreen 后 fullscreenElement 复 null"
    );

    // element scroll 方法 no-op 返 undefined；window scroll 同；scrollX/pageXOffset 恒 0。
    sandbox
        .execute(
            "globalThis.__siv = document.body.scrollIntoView();\
             globalThis.__sto = document.body.scrollTo(0, 0);\
             globalThis.__wst = window.scrollTo(0, 0);\
             globalThis.__sX = window.scrollX; globalThis.__pXO = window.pageXOffset;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__siv)").unwrap().value,
        "undefined",
        "scrollIntoView no-op 返 undefined"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__sto)").unwrap().value,
        "undefined",
        "scrollTo no-op 返 undefined"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__wst)").unwrap().value,
        "undefined",
        "window.scrollTo no-op 返 undefined"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__sX)").unwrap().value,
        "0",
        "scrollX 恒 0"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__pXO)").unwrap().value,
        "0",
        "pageXOffset 恒 0"
    );
}

#[test]
fn test_permissions_query_request_change_security_hardening_m4() {
    // security-hardening M4（DC-2 Permissions 面）：navigator.permissions 单例 status +
    // request headless 语义（'prompt'→自动授予、'denied' 维持）+ change 事件
    // （listener + onchange）+ desc 必选成员校验。WAB2-M3-s1 既有 query/instanceof
    // 行为零回归（ fullscreen allowWithoutGesture TypeError 保留）。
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

    // ① 单例：同 descriptor 两次 query 返回**同一** PermissionStatus 实例（spec
    // identical descriptor 语义）+ instanceof 面。
    sandbox
        .execute(
            "globalThis.__r = '';\
             navigator.permissions.query({ name: 'geolocation' }).then(function(s1){\
               navigator.permissions.query({ name: 'geolocation' }).then(function(s2){\
                 globalThis.__r = (s1 === s2) + ':' + (s1 instanceof PermissionStatus) + ':' + s1.state;\
               });\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r)").unwrap().value,
        "true:true:prompt",
        "query 同 descriptor 须返回同一 PermissionStatus 实例，初始 state 'prompt'"
    );

    // ② request headless 语义：'prompt' → 自动授予（query 如实反映授予后状态）。
    sandbox
        .execute(
            "globalThis.__rq = '';\
             navigator.permissions.request({ name: 'geolocation' }).then(function(s){\
               navigator.permissions.query({ name: 'geolocation' }).then(function(q){\
                 globalThis.__rq = s.state + ':' + q.state;\
               });\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rq)").unwrap().value,
        "granted:granted",
        "request 须自动授予 'prompt' 权限且 query 反映 granted"
    );

    // ③ request 维持 'denied'（显式拒绝语义不自动翻转）。
    sandbox
        .execute(
            "globalThis.__rd = '';\
             globalThis.__zwSetPermission('camera', 'denied').then(function(){\
               navigator.permissions.request({ name: 'camera' }).then(function(s){\
                 globalThis.__rd = s.state;\
               });\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rd)").unwrap().value,
        "denied",
        "request 对 'denied' 权限须维持 denied"
    );

    // ④ change 事件：listener + onchange 同收 'change' Event；state 活值如实。
    sandbox
        .execute(
            "globalThis.__ev = [];\
             navigator.permissions.query({ name: 'midi' }).then(function(s){\
               s.addEventListener('change', function(e){\
                 globalThis.__ev.push('listener:' + e.type + ':' + s.state + ':' + (e.target === s));\
               });\
               s.onchange = function(e){\
                 globalThis.__ev.push('onchange:' + e.type);\
               };\
               globalThis.__zwSetPermission('midi', 'granted');\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__ev.join('|')").unwrap().value,
        "listener:change:granted:true|onchange:change",
        "状态实际变化须派发 change（listener + onchange，e.target 为 status 单例，state 活值 granted）"
    );

    // ⑤ 同值重设不派发（状态实际变化才通知）。
    sandbox
        .execute(
            "globalThis.__ev2 = 0;\
             navigator.permissions.query({ name: 'midi' }).then(function(s){\
               s.addEventListener('change', function(){ globalThis.__ev2 = globalThis.__ev2 + 1; });\
               globalThis.__zwSetPermission('midi', 'granted');\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ev2)").unwrap().value,
        "0",
        "同值重设不得派发 change"
    );

    // ⑥ desc 必选成员校验：query/request 非法 desc → rejected promise（TypeError）。
    sandbox
        .execute(
            "globalThis.__err = '';\
             navigator.permissions.query(null).then(function(){ globalThis.__err = 'resolved'; },\
               function(e){ globalThis.__err = 'query:' + e.name; });",
        )
        .unwrap();
    sandbox
        .execute(
            "navigator.permissions.request({}).then(function(){ globalThis.__err += '|resolved'; },\
               function(e){ globalThis.__err += '|request:' + e.name; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__err)").unwrap().value,
        "query:TypeError|request:TypeError",
        "非法 desc 须 reject TypeError（必选成员 name）"
    );
}

#[test]
fn test_clipboard_write_read_round_trip_r2964() {
    // R2964：navigator.clipboard.writeText/readText 真实化（进程内 store 往返）。覆盖写入→读、覆盖写、
    // 非字符串归一、空默认。headless 无 OS 剪贴板——store 同页/同进程 write→read 通（复制按钮 + 粘贴检查）。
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

    // 新 sandbox readText 默认空。
    sandbox.execute("globalThis.__e='X'; navigator.clipboard.readText().then(function(t){globalThis.__e=t;});").unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__e)").unwrap().value, "");
    // writeText→readText 往返。
    sandbox
        .execute(
            "globalThis.__r='X';\
             navigator.clipboard.writeText('hello').then(function(){ return navigator.clipboard.readText(); })\
               .then(function(t){ globalThis.__r = t; });",
        )
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__r)").unwrap().value, "hello");
    // 覆盖写：writeText('second') → readText()='second'（非首值残留）。
    sandbox
        .execute(
            "globalThis.__r2='X';\
             navigator.clipboard.writeText('second').then(function(){ return navigator.clipboard.readText(); })\
               .then(function(t){ globalThis.__r2 = t; });",
        )
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__r2)").unwrap().value, "second");
    // 非字符串归一（数字 → '42'，null → 'null'... 实际 null→'' 因 String(null)=='null'... 验 number 归一）。
    sandbox
        .execute(
            "globalThis.__r3='X';\
             navigator.clipboard.writeText(42).then(function(){ return navigator.clipboard.readText(); })\
               .then(function(t){ globalThis.__r3 = t; });",
        )
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__r3)").unwrap().value, "42");
    // WAB2-M2（web-api-batch2 goal M2 切片 1）：read/write 富 MIME 真实化——read() 返
    // [ClipboardItem]（前面 writeText('42') 已落 text/plain 单项）；write([]) 不抛且清写。
    sandbox
        .execute(
            "globalThis.__rw='X';\
             Promise.all([navigator.clipboard.read(), navigator.clipboard.write([])]).then(function(r){\
               globalThis.__rw = String(r[0].length) + ':' + (r[0][0] instanceof ClipboardItem) + ':' + (r[0][0].types.join(',')); });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rw)").unwrap().value,
        "1:true:text/plain",
        "WAB2-M2 read() 返绑定代际的 ClipboardItem 单项"
    );
}

/// WAB2-M2（web-api-batch2 goal M2 切片 1，2026-09-23）：ClipboardItem/Clipboard 富 MIME
/// 面——接口 instanceof、write/read Blob 往返、输入校验（sequence 转换 TypeError、>1 项
/// NotAllowedError、image/* 须 Blob、writeText 缺参 TypeError）、read 项 getType 代际失效。
/// 镜像 WPT clipboard-apis 基线失败簇（basics/write-blobs/cached-getType-reject）。
#[test]
fn test_clipboard_item_rich_mime_wab2m2() {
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

    // 接口面：navigator.clipboard instanceof Clipboard + SameObject + ClipboardItem 全局。
    assert_eq!(
        sandbox
            .execute("[navigator.clipboard instanceof Clipboard, navigator.clipboard === navigator.clipboard, typeof globalThis.ClipboardItem].join(',')")
            .unwrap()
            .value,
        "true,true,function",
        "WAB2-M2 Clipboard 接口 instanceof + SameObject + ClipboardItem 全局"
    );
    // write([Blob item]) → read()[0].getType 往返（Blob 字节 + type 保真）。
    sandbox
        .execute(
            "new Blob(['hello'], {type: 'text/plain'});\
             navigator.clipboard.write([new ClipboardItem({'text/plain': new Blob(['hello'], {type: 'text/plain'})})])\
               .then(function(){ return navigator.clipboard.read(); })\
               .then(function(items){\
                 globalThis.__g = items.length + ':' + (items[0] instanceof ClipboardItem) + ':' + items[0].types.length;\
                 return items[0].getType('text/plain');\
               })\
               .then(function(b){ globalThis.__g += ':' + b.type + ':' + b.size; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__g)").unwrap().value,
        "1:true:1:text/plain:5",
        "WAB2-M2 write→read Blob 往返（types + getType 字节/type 保真）"
    );
    // 输入校验簇：write() / write(null) / write('str') / write(blob) / write([blob]) → TypeError；
    // >1 项 → NotAllowedError；image/* DOMString → TypeError；writeText() 缺参 → TypeError。
    sandbox
        .execute(
            "globalThis.__err=[];\
             function probe(tag, p){ return p.then(function(){ globalThis.__err.push(tag+':resolved'); },\
               function(e){ globalThis.__err.push(tag+':'+e.name); }); }\
             var blob = new Blob(['x'], {type: 'text/plain'});\
             Promise.all([\
               probe('noarg', navigator.clipboard.write()),\
               probe('null', navigator.clipboard.write(null)),\
               probe('str', navigator.clipboard.write('Bad string')),\
               probe('blob', navigator.clipboard.write(blob)),\
               probe('arrblob', navigator.clipboard.write([blob])),\
               probe('two', navigator.clipboard.write([new ClipboardItem({'text/plain': blob}), new ClipboardItem({'text/plain': blob})])),\
               probe('imgstr', navigator.clipboard.write([new ClipboardItem({'image/png': 'not an image'})])),\
               probe('wt-noarg', navigator.clipboard.writeText())\
             ]);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__err.join('|')").unwrap().value,
        "noarg:TypeError|null:TypeError|str:TypeError|blob:TypeError|arrblob:TypeError|two:NotAllowedError|imgstr:TypeError|wt-noarg:TypeError",
        "WAB2-M2 输入校验（sequence TypeError / >1 项 NotAllowedError / image/* Blob / 缺参）"
    );
    // DOMString 与 Promise<DOMString> 值（write-domstring 上游案）+ read 项 getType 代际失效。
    sandbox
        .execute(
            "globalThis.__d=[];\
             var item = new ClipboardItem({'text/plain': Promise.resolve('promised text')});\
             navigator.clipboard.write([new ClipboardItem({'text/plain': 'plain text', 'text/html': '<p>hi</p>'})])\
               .then(function(){ return navigator.clipboard.write([item]); })\
               .then(function(){\
                 var stale = null;\
                 return navigator.clipboard.read().then(function(items){\
                   stale = items[0];\
                   globalThis.__d.push('stale-types:' + stale.types.join(','));\
                   return navigator.clipboard.writeText('newer');\
                 }).then(function(){ return stale.getType('text/plain'); })\
                   .then(function(){ globalThis.__d.push('stale:resolved'); },\
                         function(e){ globalThis.__d.push('stale:' + e.name); });\
               });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__d.join('|')").unwrap().value,
        "stale-types:text/plain|stale:InvalidStateError",
        "WAB2-M2 Promise 值写入 + read 项 getType 代际失效（InvalidStateError）"
    );
    // getType missing type → NotFoundError。
    sandbox
        .execute(
            "globalThis.__nf='X'; navigator.clipboard.read().then(function(items){\
               return items[0].getType('text/html'); }).then(function(){ globalThis.__nf='resolved'; },\
             function(e){ globalThis.__nf=e.name; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__nf)").unwrap().value,
        "NotFoundError",
        "WAB2-M2 getType missing type → NotFoundError"
    );
}

/// WAB2-M2-s2（web-api-batch2 goal M2 切片 2，2026-09-23）：execCommand('copy')
/// defaultPrevented → navigator.clipboard store 桥。镜像 WPT read-resource-load /
/// read-sanitize 流：oncopy handler preventDefault + clipboardData.setData 定制载荷 →
/// navigator.clipboard.read() 取同内容（spec copy "update the clipboard content"）。
#[test]
fn test_clipboard_execcommand_copy_bridge_wab2m2s2() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body><button id=\"b\"></button></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "document.oncopy = function (ev) {\
               ev.preventDefault();\
               ev.clipboardData.setData('text/html', '<img src=invalid onerror=fail()>');\
               ev.clipboardData.setData('text/plain', 'plain fallback');\
             };\
             document.execCommand('copy');\
             globalThis.__r = 'pending';\
             navigator.clipboard.read().then(function (items) {\
               if (!items.length) { globalThis.__r = 'empty'; return null; }\
               return items[0].getType('text/html');\
             }).then(function (b) {\
               if (!b) return;\
               return b.text().then(function (t) {\
                 globalThis.__r = t + '|' + b.type + '|' + (typeof globalThis.__failRegistry);\
               });\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r)").unwrap().value,
        "<img src=invalid onerror=fail()>|text/html|undefined",
        "WAB2-M2-s2 copy defaultPrevented 载荷经桥落 store（read/getType/text 往返）"
    );
    // 未 preventDefault：不落 store（R2936 permissive 语义保持——前一轮 copy 已清空判定）。
    sandbox
        .execute(
            "document.oncopy = function (ev) { ev.clipboardData.setData('text/plain', 'should not land'); };\
             navigator.clipboard.writeText('current');\
             document.execCommand('copy');\
             globalThis.__r2 = 'pending';\
             navigator.clipboard.readText().then(function (t) { globalThis.__r2 = t; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r2)").unwrap().value,
        "current",
        "WAB2-M2-s2 未 preventDefault 不落 store"
    );
}

/// WAB2-M2-s3（web-api-batch2 goal M2 切片 3，2026-09-24）：权限 denied 拒绝语义 +
/// read(options) 字典校验 + image/* 载荷魔数校验 + DataTransfer types 'Files'。
/// 镜像 WPT permissions/readText-denied、readText-granted、writeText-denied、
/// read-unsanitized-null、unsanitized-standard-html-read-fail、write-image malformed、
/// dataTransfer-clearData 案。
#[test]
fn test_clipboard_permission_denied_and_validation_wab2m2s3() {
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

    // 默认 'prompt'（中性放行）；query 面如实反映注入态。镜像 permissions/readText-granted
    // （tryGrant → granted → readText 放行）路径。
    // security-hardening M4：PermissionStatus.state 为活值 + query 单例（spec
    // identical-descriptor 语义）——注入前状态须在**注入前**的 execute 捕获（同 execute
    // 内注入先于微任务排空，活值读取会得 granted）。
    assert_eq!(
        sandbox
            .execute(
                "globalThis.__q=[];\
                 navigator.permissions.query({name:'clipboard-read'}).then(function(s){\
                   globalThis.__q.push('default:' + s.state);\
                 });\
                 void 0;",
            )
            .unwrap()
            .value,
        "undefined",
        "default-state execute settles"
    );
    assert_eq!(
        sandbox
            .execute(
                "globalThis.__zwSetPermission('clipboard-read', 'granted');\
                 navigator.permissions.query({name:'clipboard-read'}).then(function(s){\
                   globalThis.__q.push('after:' + s.state);\
                 });\
                 navigator.clipboard.readText().then(function(t){ globalThis.__q.push('readText:' + JSON.stringify(t)); });\
                 void 0;",
            )
            .unwrap()
            .value,
        "undefined",
        "inject-state execute settles"
    );
    assert_eq!(
        sandbox.execute("globalThis.__q.join('|')").unwrap().value,
        "default:prompt|after:granted|readText:\"\"",
        "WAB2-M2-s3 query 默认 prompt / 注入 granted 后如实返回且 readText 放行"
    );

    // denied → NotAllowedError 拒绝；read/write 门独立（deny read 不拦 write）。
    // 镜像 permissions/readText-denied 与 writeText-denied（NotAllowedError）。
    sandbox
        .execute(
            "globalThis.__r=[];\
             globalThis.__zwSetPermission('clipboard-read', 'denied');\
             navigator.clipboard.readText().then(function(){ globalThis.__r.push('rt:resolved'); },\
               function(e){ globalThis.__r.push('rt:' + e.name); });\
             navigator.clipboard.read().then(function(){ globalThis.__r.push('r:resolved'); },\
               function(e){ globalThis.__r.push('r:' + e.name); });\
             navigator.clipboard.writeText('denied write? no').then(function(){ globalThis.__r.push('wt:resolved'); },\
               function(e){ globalThis.__r.push('wt:' + e.name); });\
             globalThis.__zwSetPermission('clipboard-write', 'denied');\
             navigator.clipboard.writeText('x').then(function(){ globalThis.__r.push('wt2:resolved'); },\
               function(e){ globalThis.__r.push('wt2:' + e.name); });\
             navigator.clipboard.write([]).then(function(){ globalThis.__r.push('w:resolved'); },\
               function(e){ globalThis.__r.push('w:' + e.name); });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r.join('|')").unwrap().value,
        "rt:NotAllowedError|r:NotAllowedError|wt:resolved|wt2:NotAllowedError|w:NotAllowedError",
        "WAB2-M2-s3 denied → NotAllowedError（read/readText/write/writeText 门独立）"
    );

    // read(options) 字典校验：null/非序列 → TypeError；非单 'text/html' → NotAllowedError；
    // ['text/html'] 与空数组放行（权限 granted 态下）。
    sandbox
        .execute(
            "globalThis.__v=[];\
             globalThis.__zwSetPermission('clipboard-read', 'granted');\
             function attempt(label, opts) {\
               navigator.clipboard.read(opts).then(function(){ globalThis.__v.push(label + ':resolved'); },\
                 function(e){ globalThis.__v.push(label + ':' + (e.name || 'error')); });\
             }\
             attempt('null', {unsanitized: null});\
             attempt('str', {unsanitized: 'text/plain'});\
             attempt('plain', {unsanitized: ['text/plain']});\
             attempt('multi', {unsanitized: ['text/html', 'text/plain']});\
             attempt('svg', {unsanitized: ['image/svg+xml']});\
             attempt('html', {unsanitized: ['text/html']});\
             attempt('empty', {unsanitized: []});",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__v.join('|')").unwrap().value,
        "null:TypeError|str:TypeError|plain:NotAllowedError|multi:NotAllowedError|svg:NotAllowedError|html:resolved|empty:resolved",
        "WAB2-M2-s3 read(options) unsanitized 字典校验（镜像 unsanitized-null/-standard-read-fail 案）"
    );

    // image/* 载荷魔数校验：文本冒充 image/png → DataError；真 PNG 魔数字节放行。
    // 镜像 async-write-image-read-image "Verify write error on malformed data"。
    sandbox
        .execute(
            "globalThis.__i=[];\
             globalThis.__zwSetPermission('clipboard-write', 'granted');\
             navigator.clipboard.write([new ClipboardItem({'image/png': new Blob(['not a png'], {type:'image/png'})})])\
               .then(function(){ globalThis.__i.push('bad:resolved'); },\
                 function(e){ globalThis.__i.push('bad:' + e.name); });\
             var pngBytes = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10, 0, 0]);\
             navigator.clipboard.write([new ClipboardItem({'image/png': new Blob([pngBytes], {type:'image/png'})})])\
               .then(function(){ globalThis.__i.push('good:resolved'); },\
                 function(e){ globalThis.__i.push('good:' + e.name); });\
             void 0;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__i.join('|')").unwrap().value,
        "bad:DataError|good:resolved",
        "WAB2-M2-s3 write() image 魔数校验（malformed → DataError，真 PNG 魔数放行）"
    );

    // DataTransfer types 'Files'：file 项非空 → 追加；clearData() 仅清 string 项；
    // items.clear() 连带清 file 项。镜像 dataTransfer-clearData 案关键断言。
    sandbox
        .execute(
            "var dt = new DataTransfer();\
             var f1 = new File(['a'], '1.png', {type: 'image/png'});\
             dt.items.add(f1);\
             globalThis.__t = [];\
             globalThis.__t.push('add:' + dt.types.join(',') + ':' + dt.items.length + ':' + dt.files.length);\
             dt.setData('text/plain', 'hi');\
             globalThis.__t.push('set:' + dt.types.length);\
             dt.clearData();\
             globalThis.__t.push('clear:' + dt.types.join(',') + ':files' + dt.files.length);\
             dt.items.clear();\
             globalThis.__t.push('itemsClear:' + dt.types.length + ':files' + dt.files.length);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__t.join('|')").unwrap().value,
        "add:Files:1:1|set:2|clear:Files:files1|itemsClear:0:files0",
        "WAB2-M2-s3 DataTransfer types 'Files'（file 项追加 + clearData 保 files + items.clear 全清）"
    );
}

#[test]
fn test_fullscreen_api_r2938() {
    // R2938 + WAB2-M3-s1（web-api-batch2 goal M3 切片 1，2026-09-24）Fullscreen API：异步 step 化
    // 状态机——grant 路径（激活授予后）requestFullscreen 经 enter step 设 fullscreenElement + 派
    // fullscreenchange + resolve；调用后同步 fullscreenElement 保持 null（step 未跑）。deny 路径
    //（fullscreenEnabled=false）异步派 fullscreenerror + reject TypeError；无激活无权限也走 error
    // 路径（激活门）。exitFullscreen 清状态 + 派 fullscreenchange + resolve；**非全屏态 reject
    // TypeError**（WPT promises-reject「Not in fullscreen」，旧 resolve 与上游案冲突已修正）。
    // fullscreenchange/error 为 Event 真原型（instanceof）+ bubbles/composed + target=元素。
    // https://fullscreen.spec.whatwg.org/
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body><div id='d'></div></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // fullscreenEnabled 默认 true；fullscreenElement 初值 null。
    assert_eq!(
        sandbox.execute("String(document.fullscreenEnabled)").unwrap().value,
        "true",
        "fullscreenEnabled 默认 true"
    );
    assert_eq!(
        sandbox.execute("String(document.fullscreenElement)").unwrap().value,
        "null",
        "fullscreenElement 初值 null"
    );

    // 激活门：无激活无权限 → fullscreenerror + TypeError 拒绝（WPT not-allowed/without-user-activation），
    // 不设状态、不派 change。
    sandbox
        .execute(
            "globalThis.__gate = [];\
             document.addEventListener('fullscreenerror', function(){ globalThis.__gate.push('error'); });\
             document.getElementById('d').requestFullscreen().then(\
               function(){ globalThis.__gate.push('resolved'); },\
               function(e){ globalThis.__gate.push((e instanceof TypeError) ? 'TypeError' : 'other'); });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__gate.join(',')").unwrap().value,
        "TypeError,error",
        "激活门：无激活 → TypeError 拒绝先入列 + fullscreenerror 微任务随后（WPT timing 案次序）"
    );
    assert_eq!(
        sandbox.execute("String(document.fullscreenElement)").unwrap().value,
        "null",
        "激活门拒绝路径不设 fullscreenElement"
    );

    // grant 路径（激活授予）：调用后同步 fullscreenElement 保持 null（异步 step），step 内设状态 +
    // 派 fullscreenchange（target=元素、Event 真原型、bubbles/composed）+ resolve。
    sandbox
        .execute(
            "globalThis.__fc = 0; globalThis.__fev = null;\
             document.addEventListener('fullscreenchange', function(ev){\
               globalThis.__fc++;\
               globalThis.__fev = { target: ev.target && ev.target.id, ioe: ev instanceof Event,\
                                    bubbles: ev.bubbles, composed: ev.composed };\
             });\
             globalThis.__syncNull = 'unset';\
             globalThis.__ok = false;\
             globalThis.__zwUserActivate();\
             var p = document.getElementById('d').requestFullscreen();\
             globalThis.__syncNull = String(document.fullscreenElement);\
             p.then(function(){ globalThis.__ok = true; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__syncNull").unwrap().value,
        "null",
        "调用后同步 fullscreenElement 保持 null（step 异步）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__fc)").unwrap().value,
        "1",
        "requestFullscreen 派发一次 fullscreenchange"
    );
    assert_eq!(
        sandbox.execute("JSON.stringify(globalThis.__fev)").unwrap().value,
        r#"{"target":"d","ioe":true,"bubbles":true,"composed":true}"#,
        "fullscreenchange target=元素 + instanceof Event + bubbles/composed"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ok)").unwrap().value,
        "true",
        "requestFullscreen Promise resolves"
    );

    // 相同元素重复 requestFullscreen → no-op（不重复派 fullscreenchange，仍 resolve；重授激活）。
    sandbox
        .execute(
            "globalThis.__ok2 = false;\
             globalThis.__zwUserActivate();\
             document.getElementById('d').requestFullscreen().then(function(){ globalThis.__ok2 = true; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__fc)").unwrap().value,
        "1",
        "相同元素重复 requestFullscreen 不再派 fullscreenchange（no-op）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ok2)").unwrap().value,
        "true",
        "重复 requestFullscreen 仍 resolve"
    );

    // exitFullscreen → step 内清状态 + 派 fullscreenchange + resolve。
    sandbox
        .execute(
            "globalThis.__ef = false;\
             document.exitFullscreen().then(function(){ globalThis.__ef = true; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__fc)").unwrap().value,
        "2",
        "exitFullscreen 派发 fullscreenchange（第二次）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ef)").unwrap().value,
        "true",
        "exitFullscreen Promise resolves"
    );
    assert_eq!(
        sandbox.execute("String(document.fullscreenElement)").unwrap().value,
        "null",
        "exitFullscreen 后 fullscreenElement 复 null"
    );

    // 非全屏态 exitFullscreen → TypeError 拒绝，不派事件（WPT promises-reject「Not in fullscreen」）。
    sandbox
        .execute(
            "globalThis.__ef2 = 'p';\
             document.exitFullscreen().then(function(){ globalThis.__ef2 = 'resolved'; },\
               function(e){ globalThis.__ef2 = (e instanceof TypeError) ? 'TypeError' : 'other'; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ef2)").unwrap().value,
        "TypeError",
        "非全屏态 exitFullscreen 拒绝 TypeError"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__fc)").unwrap().value,
        "2",
        "非全屏态 exitFullscreen 不派 fullscreenchange"
    );

    // document.onfullscreenchange IDL handler：注册后由 fullscreenchange 触发（重授激活）。
    sandbox
        .execute(
            "globalThis.__ofc = 0;\
             document.onfullscreenchange = function(){ globalThis.__ofc++; };\
             globalThis.__zwUserActivate();\
             document.body.requestFullscreen();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ofc)").unwrap().value,
        "1",
        "document.onfullscreenchange IDL handler 触发"
    );
    sandbox.execute("document.exitFullscreen();").unwrap(); // 清理全屏态

    // deny 路径：host `__zw_fullscreen_enabled` 返 '0' → fullscreenEnabled=false → requestFullscreen reject
    // TypeError + 派 fullscreenerror（document listener + document.onfullscreenerror IDL handler 触发）。
    sandbox.register_callback("__zw_fullscreen_enabled", Box::new(|_args: &[String]| "0".to_string()));
    assert_eq!(
        sandbox.execute("String(document.fullscreenEnabled)").unwrap().value,
        "false",
        "host 禁用后 fullscreenEnabled=false"
    );
    sandbox
        .execute(
            "globalThis.__ferr = 0; globalThis.__rej = null;\
             document.addEventListener('fullscreenerror', function(){ globalThis.__ferr++; });\
             document.onfullscreenerror = function(){ globalThis.__ferr += 10; };\
             document.body.requestFullscreen().then(function(){ globalThis.__rej = 'resolved'; },\
               function(err){ globalThis.__rej = (err instanceof TypeError) ? 'TypeError' : 'other'; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ferr)").unwrap().value,
        "11",
        "deny 路径派 fullscreenerror（document listener + document.onfullscreenerror）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__rej)").unwrap().value,
        "TypeError",
        "deny 路径 reject TypeError"
    );
    assert_eq!(
        sandbox.execute("String(document.fullscreenElement)").unwrap().value,
        "null",
        "deny 路径不设 fullscreenElement"
    );
}

/// WAB2-M3-s1（web-api-batch2 goal M3 切片 1，2026-09-24）：fullscreen 激活消费 / 权限豁免 /
/// ready check / 双 exit 弹栈 / fullscreenOptions 成员读取 / PermissionStatus + userActivation 面。
/// 镜像 WPT consume-user-activation、without-user-activation、promises-reject、
/// exit-fullscreen-twice、permission.tentative、fullscreen-options 案核心断言。
#[test]
fn test_fullscreen_activation_and_steps_wab2m3s1() {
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
        "<html><body><div id='a'></div><div id='b'></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 激活消费（consume-user-activation 案）：bless 式授予 → isActive true → requestFullscreen
    // 同步消费 → isActive false；首次 resolve、二次 TypeError 拒绝。
    sandbox
        .execute(
            "globalThis.__c = [];\
             globalThis.__zwUserActivate();\
             globalThis.__c.push('after-bless:' + navigator.userActivation.isActive);\
             var p1 = document.getElementById('a').requestFullscreen();\
             globalThis.__c.push('after-req:' + navigator.userActivation.isActive);\
             var p2 = document.getElementById('b').requestFullscreen();\
             Promise.all([\
               p1.then(function(){ globalThis.__c.push('p1:resolved'); },\
                 function(e){ globalThis.__c.push('p1:' + e.name); }),\
               p2.then(function(){ globalThis.__c.push('p2:resolved'); },\
                 function(e){ globalThis.__c.push('p2:' + (e instanceof TypeError ? 'TypeError' : e.name)); })\
             ]);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__c.join('|')").unwrap().value,
        "after-bless:true|after-req:false|p1:resolved|p2:TypeError",
        "激活授予 → 请求同步消费 → 首次 resolve 二次 TypeError（镜像 consume-user-activation）"
    );

    // 权限豁免（without-user-activation 案 sub2）：'fullscreen' granted → 无激活也 resolve（b→真
    // 切换 enter，非同元素 no-op）；PermissionStatus instanceof + state 如实。hasBeenActive 粘性。
    sandbox
        .execute(
            "globalThis.__w = [];\
             globalThis.__zwSetPermission('fullscreen', 'granted');\
             navigator.permissions.query({name:'fullscreen'}).then(function(s){\
               globalThis.__w.push('ioe:' + (s instanceof PermissionStatus) + ':state:' + s.state);\
             });\
             globalThis.__w.push('ever:' + navigator.userActivation.hasBeenActive);\
             document.getElementById('b').requestFullscreen().then(\
               function(){ globalThis.__w.push('req:resolved'); },\
               function(e){ globalThis.__w.push('req:' + e.name); });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__w.join('|')").unwrap().value,
        "ever:true|ioe:true:state:granted|req:resolved",
        "fullscreen 权限 granted 豁免激活门 + PermissionStatus 真原型（镜像 permission.tentative）"
    );

    // ready check（promises-reject 案）：detached 元素（createElement 未挂载）→ TypeError。
    sandbox
        .execute(
            "globalThis.__r = [];\
             var det = document.createElement('span');\
             det.requestFullscreen().then(function(){ globalThis.__r.push('det:resolved'); },\
               function(e){ globalThis.__r.push('det:' + (e instanceof TypeError ? 'TypeError' : e.name)); });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r.join('|')").unwrap().value,
        "det:TypeError",
        "detached 元素 requestFullscreen 拒绝 TypeError（镜像 promises-reject）"
    );

    // 双 exit 弹栈（exit-fullscreen-twice 案）：切回 a（真 enter）→ enter 后注册计数器 →
    // 两次 exitFullscreen → 各自 resolve、各退栈顶各派一次 change（刀k313 fullscreen
    // element stack 语义：兄弟 enter push 不替换，双 exit 依栈深各派一次）、
    // 同步态在 step 前保持、终态 null。
    sandbox
        .execute(
            "globalThis.__d = []; globalThis.__dc = 0;\
             document.getElementById('a').requestFullscreen().then(function(){\
               globalThis.__dc = 0;\
               document.onfullscreenchange = function(){ globalThis.__dc++; };\
               globalThis.__d.push('sync-keep:' + (document.fullscreenElement != null));\
               var e1 = document.exitFullscreen();\
               globalThis.__d.push('sync-after-exit1:' + (document.fullscreenElement != null));\
               var e2 = document.exitFullscreen();\
               return Promise.all([\
                 e1.then(function(){ globalThis.__d.push('e1:resolved'); },\
                   function(){ globalThis.__d.push('e1:rejected'); }),\
                 e2.then(function(){ globalThis.__d.push('e2:resolved'); },\
                   function(){ globalThis.__d.push('e2:rejected'); })\
               ]).then(function(){\
                 globalThis.__d.push('events:' + globalThis.__dc + ':final:' + String(document.fullscreenElement));\
               });\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__d.join('|')").unwrap().value,
        "sync-keep:true|sync-after-exit1:true|e1:resolved|e2:resolved|events:2:final:null",
        "双 exit 均 resolve + 各弹栈顶各一次 fullscreenchange + 同步态保持（镜像 exit-fullscreen-twice，刀k313 栈语义）"
    );

    // fullscreenOptions 成员读取（options 案）：screen/navigationUI getter 触发即记录。
    sandbox
        .execute(
            "globalThis.__reads = [];\
             var opts = {\
               get screen() { globalThis.__reads.push('screen'); return undefined; },\
               get navigationUI() { globalThis.__reads.push('nav'); return 'hide'; }\
             };\
             document.getElementById('a').requestFullscreen(opts).then(function(){\
               globalThis.__reads.push('resolved');\
               return document.exitFullscreen();\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__reads.join(',')").unwrap().value,
        "nav,screen,resolved",
        "fullscreenOptions.screen/navigationUI getter 调用时触发（镜像 fullscreen-options 案）"
    );
}

/// WAB2-M3-s2（web-api-batch2 goal M3 切片 2，2026-09-24）：节点移除对全屏状态联动——
/// 移除全屏元素自身/其祖先 → fullscreenElement **同步**置 null + 异步 fullscreenchange
///（detached → target=document）。镜像 WPT model/remove-single、remove-parent、remove-first。
#[test]
fn test_fullscreen_removal_exit_wab2m3s2() {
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
        "<html><body><div id='outer'><div id='inner'></div></div><div id='other'></div></body></html>"
            .to_string()),
    );
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 权限豁免态（省激活注入）；单槽事件计数 + target 记录。
    sandbox
        .execute(
            "globalThis.__zwSetPermission('fullscreen', 'granted');\
             globalThis.__log = [];\
             document.onfullscreenchange = function(ev){\
               globalThis.__log.push('change:' + (ev.target === document ? 'document' : 'element'));\
             };",
        )
        .unwrap();

    // ① remove-single：移除全屏元素自身 → 同步置 null + change（detached → document）。
    sandbox
        .execute(
            "var el = document.createElement('div'); document.body.appendChild(el);\
             el.requestFullscreen().then(function(){\
               globalThis.__log.push('sync:' + String(document.fullscreenElement != null));\
               el.remove();\
               globalThis.__log.push('after-rm:' + String(document.fullscreenElement));\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__log.join('|')").unwrap().value,
        "change:element|sync:true|after-rm:null|change:document",
        "移除全屏元素自身：同步 null + change 回落 document（镜像 remove-single）"
    );

    // ② remove-parent：移除全屏元素的祖先 → 同步 null + change(document)。
    sandbox
        .execute(
            "globalThis.__log = [];\
             var par = document.createElement('div'); document.body.appendChild(par);\
             var chi = document.createElement('div'); par.appendChild(chi);\
             chi.requestFullscreen().then(function(){\
               par.remove();\
               globalThis.__log.push('after-parent-rm:' + String(document.fullscreenElement));\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__log.join('|')").unwrap().value,
        "change:element|after-parent-rm:null|change:document",
        "移除全屏元素祖先：同步 null + change 回落 document（镜像 remove-parent）"
    );

    // ③ 无涉移除（remove-child 语义）：全屏元素保持（镜像 remove-child 案「不应受影响」）。
    sandbox
        .execute(
            "globalThis.__log = [];\
             var keep = document.createElement('div'); document.body.appendChild(keep);\
             var tmp = document.createElement('div'); document.body.appendChild(tmp);\
             keep.requestFullscreen().then(function(){\
               tmp.remove();\
               globalThis.__log.push('kept:' + String(document.fullscreenElement === keep));\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__log.join('|')").unwrap().value,
        "change:element|kept:true",
        "无涉移除不影响全屏状态（镜像 remove-child）"
    );
}

#[test]
fn test_pointer_lock_api_r2939() {
    // R2939 Pointer Lock API（spec-alike）+ M2 RFC s1（2026-10-19）语义组：
    // ① 激活门（FR-1）：无瞬态激活 → 请求 reject NotAllowedError + 派 pointerlockerror，不置态
    //   （镜像 WPT pointerlock-requires-gesture/without_gesture）；
    // ② grant 路径：激活注入后 requestPointerLock 设 pointerLockElement + 派 pointerlockchange +
    //   resolve；change 事件面（FR-2/N1）：target===document、bubbles=false、cancelable=false、
    //   isTrusted=true、Event 真原型；激活**不消费**（后续请求无需再注入——unadjustedMovement_update
    //   案一次激活连续请求面）；
    // ③ 同元素同选项 → no-op（不派事件仍 resolve）；同元素异选项（unadjustedMovement 翻转）→
    //   重授派 change（N2 no-op 条件过粗修复）；options 非字典 → TypeError reject；
    // ④ exitPointerLock 返 void + 清态 + 派 change；非锁定 no-op；
    // ⑤ document.onpointerlockchange/onpointerlockerror IDL handler 触发；
    // ⑥ 移除解锁（FR-6）：remove() 锁定元素/其祖先 → 同步 null + 异步 change（target=document）；
    // ⑦ 导航清理（FR-10）：__zw_reset_form_state 清 _pl*/_fs*/激活（gate 复拒）；
    // ⑧ deny 开关（RFC §6.1：permission-denied 归 NotAllowedError）+ 派 pointerlockerror。
    // https://w3c.github.io/pointerlock/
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
        "<html><body><canvas id='c'></canvas></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // pointerLockElement 初值 null。
    assert_eq!(
        sandbox.execute("String(document.pointerLockElement)").unwrap().value,
        "null",
        "pointerLockElement 初值 null"
    );

    // ① 激活门：无激活 → 两次请求均 reject NotAllowedError（DOMException）+ pointerlockerror
    //（document listener + onpointerlockerror IDL 双计）+ 不置态（镜像 without_gesture 两连请求）。
    sandbox
        .execute(
            "globalThis.__plerr = 0; globalThis.__rej1 = [];\
             document.addEventListener('pointerlockerror', function(){ globalThis.__plerr++; });\
             document.onpointerlockerror = function(){ globalThis.__plerr += 10; };\
             globalThis.__plReq1 = function(){\
               return document.body.requestPointerLock().then(function(){ globalThis.__rej1.push('resolved'); },\
                 function(e){ globalThis.__rej1.push((e instanceof DOMException) ? e.name : 'other:' + e); });\
             };\
             __plReq1(); __plReq1();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__rej1.join('|')").unwrap().value,
        "NotAllowedError|NotAllowedError",
        "无激活两次请求均 reject NotAllowedError（镜像 without_gesture）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__plerr)").unwrap().value,
        "22",
        "激活门失败每次请求派 pointerlockerror（listener+IDL 双计）"
    );
    assert_eq!(
        sandbox.execute("String(document.pointerLockElement)").unwrap().value,
        "null",
        "激活门失败不置 pointerLockElement"
    );

    // ② 激活注入 → grant：change 事件面断言（target=document/不冒泡/不可取消/trusted/Event 真原型）+
    // 状态设位 + resolve。**只注入这一次**——后续 ③④⑦ 请求全部通过即证明门不消费激活。
    sandbox
        .execute(
            "globalThis.__zwUserActivate();\
             globalThis.__plc = 0; globalThis.__plface = ''; globalThis.__ple = '';\
             document.addEventListener('pointerlockchange', function(ev){\
               globalThis.__plc++;\
               globalThis.__plface = (ev.target === document ? 'doc' : 'other') + ':' +\
                 (ev.bubbles === false) + ':' + (ev.cancelable === false) + ':' +\
                 (ev.isTrusted === true) + ':' + (ev instanceof Event ? 'Event' : 'bare');\
               globalThis.__ple = document.pointerLockElement ? document.pointerLockElement.id : '(null)';\
             });\
             globalThis.__ok = false;\
             document.getElementById('c').requestPointerLock().then(function(){ globalThis.__ok = true; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__plc)").unwrap().value,
        "1",
        "grant 派发一次 pointerlockchange"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__plface)").unwrap().value,
        "doc:true:true:true:Event",
        "change 事件面：target=document/不冒泡/不可取消/isTrusted/Event 真原型（镜像 api_behavior）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ple)").unwrap().value,
        "c",
        "handler 内 pointerLockElement === 锁定元素（id='c'）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ok)").unwrap().value,
        "true",
        "requestPointerLock Promise resolves"
    );

    // ③ 相同元素重复 requestPointerLock（无 options，有效 unadjustedMovement 同为 false）→
    // no-op（计数不变仍 resolve）；无需再注入激活 → 证明激活门不消费。
    sandbox
        .execute(
            "globalThis.__ok3 = false;\
             document.getElementById('c').requestPointerLock().then(function(){ globalThis.__ok3 = true; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__plc)").unwrap().value,
        "1",
        "同元素同选项重复请求不派 pointerlockchange（no-op）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ok3)").unwrap().value,
        "true",
        "no-op 请求仍 resolve 且激活未被消费"
    );

    // ④ 同元素异选项（unadjustedMovement 翻转）→ 重授派 change（镜像 unadjustedMovement_update 案）。
    sandbox
        .execute(
            "globalThis.__ok4 = false;\
             document.getElementById('c').requestPointerLock({ unadjustedMovement: true })\
               .then(function(){ globalThis.__ok4 = true; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__plc)").unwrap().value,
        "2",
        "同元素异选项重授派 pointerlockchange（N2 修复）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ple)").unwrap().value,
        "c",
        "重授后 pointerLockElement 保持目标元素"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ok4)").unwrap().value,
        "true",
        "异选项请求 resolve（不实现 NotSupportedError——语料 unadjustedMovement 两案）"
    );

    // options 非字典参数 → TypeError reject（镜像 requestFullscreen ①），不派事件不改状态。
    sandbox
        .execute(
            "globalThis.__rej5 = null;\
             document.getElementById('c').requestPointerLock('x').then(\
               function(){ globalThis.__rej5 = 'resolved'; },\
               function(e){ globalThis.__rej5 = (e instanceof TypeError) ? 'TypeError' : 'other'; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rej5)").unwrap().value,
        "TypeError",
        "非字典 options reject TypeError"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__plc)").unwrap().value,
        "2",
        "options 校验失败不派事件"
    );

    // ⑤ exitPointerLock → 清状态 + 派 pointerlockchange；返 void（undefined，与 exitFullscreen 返
    // Promise 不同）。
    sandbox
        .execute("globalThis.__ex = typeof document.exitPointerLock();")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ex)").unwrap().value,
        "undefined",
        "exitPointerLock 返 void（undefined，spec 非 Promise）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__plc)").unwrap().value,
        "3",
        "exitPointerLock 派发 pointerlockchange（第三次）"
    );
    assert_eq!(
        sandbox.execute("String(document.pointerLockElement)").unwrap().value,
        "null",
        "exitPointerLock 后 pointerLockElement 复 null"
    );

    // 非锁定态 exitPointerLock → no-op，不派事件（计数不变）。
    sandbox.execute("document.exitPointerLock();").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__plc)").unwrap().value,
        "3",
        "非锁定态 exitPointerLock 不派 pointerlockchange"
    );

    // document.onpointerlockchange IDL handler：注册后由 pointerlockchange 触发。
    sandbox
        .execute(
            "globalThis.__oplc = 0;\
             document.onpointerlockchange = function(){ globalThis.__oplc++; };\
             document.body.requestPointerLock();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__oplc)").unwrap().value,
        "1",
        "document.onpointerlockchange IDL handler 触发"
    );
    sandbox.execute("document.exitPointerLock();").unwrap(); // 清理锁定态

    // ⑥ 移除解锁（FR-6 shim 侧，镜像 WPT remove_target 案面 + fullscreen removal 测试结构）：
    // remove() 锁定元素自身 → 同步 null + 异步 change（锁定元素 detached → target=document）。
    sandbox
        .execute(
            "globalThis.__rm = [];\
             document.onpointerlockchange = function(ev){\
               globalThis.__rm.push('change:' + (ev.target === document ? 'document' : 'element'));\
             };\
             var el = document.createElement('div'); document.body.appendChild(el);\
             el.requestPointerLock().then(function(){\
               globalThis.__rm.push('sync:' + String(document.pointerLockElement != null));\
               el.remove();\
               globalThis.__rm.push('after-rm:' + String(document.pointerLockElement));\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__rm.join('|')").unwrap().value,
        "change:document|sync:true|after-rm:null|change:document",
        "移除锁定元素：grant change(document) + 同步 null + 异步 change(document)"
    );

    // 祖先链命中：移除锁定元素的父 → 同步 null + 异步 change。
    sandbox
        .execute(
            "globalThis.__rm2 = [];\
             document.onpointerlockchange = function(ev){\
               globalThis.__rm2.push('change:' + (ev.target === document ? 'document' : 'element'));\
             };\
             var par = document.createElement('div'); document.body.appendChild(par);\
             var chi = document.createElement('div'); par.appendChild(chi);\
             chi.requestPointerLock().then(function(){\
               par.remove();\
               globalThis.__rm2.push('after-parent-rm:' + String(document.pointerLockElement));\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__rm2.join('|')").unwrap().value,
        "change:document|after-parent-rm:null|change:document",
        "移除锁定元素祖先：grant change + 同步 null + 异步 change"
    );

    // 无涉移除不影响锁态（镜像 remove-child「不应受影响」面）。
    sandbox
        .execute(
            "globalThis.__rm3 = [];\
             document.onpointerlockchange = function(){ globalThis.__rm3.push('change'); };\
             var keep = document.createElement('div'); document.body.appendChild(keep);\
             var tmp = document.createElement('div'); document.body.appendChild(tmp);\
             keep.requestPointerLock().then(function(){\
               tmp.remove();\
               globalThis.__rm3.push('kept:' + String(document.pointerLockElement === keep));\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__rm3.join('|')").unwrap().value,
        "change|kept:true",
        "无涉移除不影响锁定态"
    );

    // ⑦ 导航清理（FR-10 shim 侧 + _fs* 同族）：锁态 + 全屏并存 → __zw_reset_form_state() →
    // pointerLockElement/fullscreenElement 双清 + 激活清零（gate 复拒 NotAllowedError）。
    sandbox
        .execute(
            "document.getElementById('c').requestPointerLock();\
             document.getElementById('c').requestFullscreen().then(function(){\
               globalThis.__navr = String(document.pointerLockElement != null) + ':' +\
                 String(document.fullscreenElement != null);\
               __zw_reset_form_state();\
               globalThis.__navr += '|' + String(document.pointerLockElement) + ':' +\
                 String(document.fullscreenElement);\
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__navr)").unwrap().value,
        "true:true|null:null",
        "导航清理：_pl*/_fs* 双清（FR-10 + fullscreen 同族泄漏修复）"
    );
    sandbox
        .execute(
            "globalThis.__rej9 = null;\
             document.body.requestPointerLock().then(function(){ globalThis.__rej9 = 'resolved'; },\
               function(e){ globalThis.__rej9 = (e instanceof DOMException && e.name === 'NotAllowedError')\
                 ? 'NotAllowedError' : 'other'; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rej9)").unwrap().value,
        "NotAllowedError",
        "导航清理后激活已清零 → 激活门复拒 NotAllowedError"
    );

    // ⑧ deny 路径（RFC §6.1：host `__zw_pointer_lock_enabled` 返 '0' = permission-denied 归
    // NotAllowedError）+ pointerlockerror（listener + IDL 双计）。先注入激活——证明 deny 判定
    // 独立于激活门（deny 检查在前）。
    sandbox.register_callback(
        "__zw_pointer_lock_enabled",
        Box::new(|_args: &[String]| "0".to_string()),
    );
    sandbox
        .execute(
            "globalThis.__zwUserActivate();\
             globalThis.__plerr2 = 0; globalThis.__rej10 = null;\
             document.addEventListener('pointerlockerror', function(){ globalThis.__plerr2++; });\
             document.onpointerlockerror = function(){ globalThis.__plerr2 += 10; };\
             document.body.requestPointerLock().then(function(){ globalThis.__rej10 = 'resolved'; },\
               function(e){ globalThis.__rej10 = (e instanceof DOMException && e.name === 'NotAllowedError')\
                 ? 'NotAllowedError' : 'other'; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__plerr2)").unwrap().value,
        "11",
        "deny 路径派 pointerlockerror（document listener + document.onpointerlockerror）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__rej10)").unwrap().value,
        "NotAllowedError",
        "deny 路径 reject NotAllowedError（RFC §6.1 permission-denied 语义）"
    );
    assert_eq!(
        sandbox.execute("String(document.pointerLockElement)").unwrap().value,
        "null",
        "deny 路径不设 pointerLockElement"
    );
}

#[test]
fn test_window_onerror_report_r2940() {
    // R2940 onerror host 集成：ErrorEvent 构造器 + createEvent('ErrorEvent') + __zw_report_error hook。
    // hook 派发 window 'error' 事件（addEventListener 接 ErrorEvent 读 .message/.filename/.lineno/.colno）+
    // 调 legacy window.onerror（spec 特殊 5-arg 签名 msg/src/line/col/err），不重复触发 onerror（dispatch 前
    // 暂移除 onerror listener、legacy 调、dispatch 完装回）。onerror 返 true → defaultPrevented（错误已处理）。
    // host（tab_scripts）执行页面 <script> 出错时经 zero_engine::script_report_error 生成调用串执行此 hook。
    // https://html.spec.whatwg.org/#runtime-script-errors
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
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://test.local/page".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ErrorEvent 构造器（字段 message/filename/lineno/colno/error）。R17：ErrorEvent 为 non-createable
    // modern event interface（spec createEvent 仅支持 legacy；WPT someNonCreateableEvents）→ 用 `new ErrorEvent`
    // 构造（modern 路径），不再 createEvent。
    sandbox
        .execute(
            "globalThis.__ev = new ErrorEvent('error', {message:'boom', filename:'a.js', lineno:7, colno:3});\
             globalThis.__ce = new ErrorEvent('error');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ev.message)").unwrap().value,
        "boom",
        "ErrorEvent.message"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ev.filename)").unwrap().value,
        "a.js",
        "ErrorEvent.filename"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ev.lineno)").unwrap().value,
        "7",
        "ErrorEvent.lineno"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ev.colno)").unwrap().value,
        "3",
        "ErrorEvent.colno"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ev.error)").unwrap().value,
        "undefined",
        // 刀k268 同步：WebIDL `any error;` 无缺省，init absent → undefined（WPT
        // event-handler-processing-algorithm-error/document-synthetic-errorevent
        // "Initial values of ErrorEvent members" 同钉）；k266 契约 absent→null 作废。
        "ErrorEvent.error（init absent → undefined，WebIDL any 无缺省）"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__ev instanceof ErrorEvent)")
            .unwrap()
            .value,
        "true",
        "ErrorEvent instanceof"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__ce instanceof ErrorEvent)")
            .unwrap()
            .value,
        "true",
        "new ErrorEvent 返 ErrorEvent 实例（modern 路径，R17）"
    );

    // __zw_report_error：window.addEventListener('error') 接 ErrorEvent + window.onerror legacy 5-arg，不重复触发。
    sandbox
        .execute(
            "globalThis.__ael = null; globalThis.__oe = null; globalThis.__oeCount = 0;\
             window.addEventListener('error', function(e){\
               globalThis.__ael = e.message + '|' + e.filename + '|' + e.lineno + '|' + e.colno;\
             });\
             window.onerror = function(msg, src, line, col, err){\
               globalThis.__oeCount++;\
               globalThis.__oe = String(msg) + '|' + String(src) + '|' + line + '|' + col + '|' + String(err);\
               return false;\
             };\
             __zw_report_error('TypeError: x is undefined', 'https://test.local/a.js', 42, 9);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ael)").unwrap().value,
        "TypeError: x is undefined|https://test.local/a.js|42|9",
        "addEventListener('error') listener 接 ErrorEvent（字段透传）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__oe)").unwrap().value,
        "TypeError: x is undefined|https://test.local/a.js|42|9|null",
        "window.onerror legacy 5-arg 签名（msg/src/line/col/err）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__oeCount)").unwrap().value,
        "1",
        "onerror 仅触发一次（不与 event 派发重复）"
    );

    // onerror 返 true → defaultPrevented（错误「已处理」，spec：抑制默认动作）。
    sandbox
        .execute(
            "globalThis.__dp = 'unset';\
             window.onerror = function(){ return true; };\
             window.addEventListener('error', function(e){ globalThis.__dp = String(e.defaultPrevented); });\
             __zw_report_error('handled', 'b.js', 1, 1);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__dp)").unwrap().value,
        "true",
        "onerror 返 true → ErrorEvent.defaultPrevented"
    );

    // 仅 addEventListener('error')（无 onerror）也能触发——hook 不依赖 onerror 存在。
    sandbox
        .execute(
            "window.onerror = null;\
             globalThis.__only2 = null;\
             window.addEventListener('error', function(e){ globalThis.__only2 = e.message; });\
             __zw_report_error('solo', 'c.js', 5, 5);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__only2)").unwrap().value,
        "solo",
        "无 onerror 时 addEventListener('error') 仍触发"
    );
}

#[test]
fn test_page_lifecycle_load_r2941() {
    // R2941 页面生命周期事件派发：host（tab_scripts::finish）在页面脚本阶段完成后依次派发
    // DOMContentLoaded + load（均经 __zw_dispatch_event('html', type, null) → document/window listener 同键）。
    // 触发 document.addEventListener('DOMContentLoaded') / window.addEventListener('load') / window.onload
    //（R2932 IDL）/ document.onDOMContentLoaded（R2941 IDL）。DOMContentLoaded 先于 load（spec）。
    // https://html.spec.whatwg.org/#the-end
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

    // document.onDOMContentLoaded（R2941 新增 IDL handler）可读写（无值初 null）。
    assert_eq!(
        sandbox.execute("String(document.onDOMContentLoaded)").unwrap().value,
        "null",
        "document.onDOMContentLoaded 初值 null"
    );

    // 注册四类 hook：document.addEListener('DOMContentLoaded') / window.onload / window.addEventListener('load') /
    // document.onDOMContentLoaded。记录触发顺序进 __order。
    sandbox
        .execute(
            "globalThis.__order = [];\
             document.addEventListener('DOMContentLoaded', function(){ globalThis.__order.push('dcl-ael'); });\
             document.onDOMContentLoaded = function(){ globalThis.__order.push('dcl-idl'); };\
             window.onload = function(){ globalThis.__order.push('load-idl'); };\
             window.addEventListener('load', function(){ globalThis.__order.push('load-ael'); });",
        )
        .unwrap();

    // host 模拟：finish() 依次派发 DOMContentLoaded + load（DOMContentLoaded 先于 load）。
    sandbox
        .execute(
            "__zw_dispatch_event('html', 'DOMContentLoaded', null);\
             __zw_dispatch_event('html', 'load', null);",
        )
        .unwrap();
    // DOMContentLoaded 触发 document.addEventListener + document.onDOMContentLoaded（均 html 键）。
    assert_eq!(
        sandbox
            .execute("String(globalThis.__order.indexOf('dcl-ael') >= 0)")
            .unwrap()
            .value,
        "true",
        "DOMContentLoaded 派发触发 document.addEventListener('DOMContentLoaded')"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__order.indexOf('dcl-idl') >= 0)")
            .unwrap()
            .value,
        "true",
        "DOMContentLoaded 派发触发 document.onDOMContentLoaded（R2941 IDL）"
    );
    // load 触发 window.onload（R2932 IDL）+ window.addEventListener('load')。
    assert_eq!(
        sandbox
            .execute("String(globalThis.__order.indexOf('load-idl') >= 0)")
            .unwrap()
            .value,
        "true",
        "load 派发触发 window.onload（R2932 IDL）"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__order.indexOf('load-ael') >= 0)")
            .unwrap()
            .value,
        "true",
        "load 派发触发 window.addEventListener('load')"
    );
    // DOMContentLoaded 整体先于 load（spec：DOMContentLoaded → load）：最后一条 dcl 记录在首条 load 记录前。
    sandbox.execute(
        "globalThis.__dclFirst = (function(){ var s = globalThis.__order.join(','); return s.lastIndexOf('dcl') < s.indexOf('load'); })();",
    ).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__dclFirst)").unwrap().value,
        "true",
        "DOMContentLoaded 先于 load"
    );
}

#[test]
fn test_img_element_events_r2943() {
    // R2943 img 元素级 onload/onerror：`__zw_dispatch_img_event(absUrl, type)` 按 src 绝对 URL 匹配 `<img>`
    // proxy，用其自身 selector 派发 load/error（保证 listener store key 与 page JS 经 querySelectorAll
    // 获取 proxy 时一致 → img.onload/onerror + addEventListener('load'/'error') 触发）。模拟 host 在 img
    // fetch 完成（'load'）/ 失败（'error'）时调用。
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
         <img id='i1' src='https://example.com/a.png'>\
         <img src='https://example.com/b.png'>\
         <img src='https://example.com/c.png'>\
         <img srcset='https://example.com/d.png 1x'>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://example.com/page".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // img#i1：load listener + IDL（重复 settle 仍仅各触发一次）；b load；c error。
    sandbox
        .execute(
            "globalThis.__hit = [];\
             var imgs = document.querySelectorAll('img');\
             imgs[0].addEventListener('load', function(){ globalThis.__hit.push('i1-load-ael'); });\
             imgs[0].onload = function(){ globalThis.__hit.push('i1-load-idl'); };\
             imgs[0].onerror = function(){ globalThis.__hit.push('i1-error'); };\
             imgs[1].onload = function(){ globalThis.__hit.push('b-load'); };\
             imgs[2].onerror = function(){ globalThis.__hit.push('c-error'); };\
             imgs[3].onload = function(){ globalThis.__hit.push('d-load'); };",
        )
        .unwrap();

    // host 派发：i1 重复 load 后再 error（均须被首次 settle 去重）+ b load + c error。
    sandbox
        .execute(
            "__zw_dispatch_img_event('https://example.com/a.png', 'load');\
             __zw_dispatch_img_event('https://example.com/a.png', 'load');\
             __zw_dispatch_img_event('https://example.com/a.png', 'error');\
             __zw_dispatch_img_event('https://example.com/b.png', 'load');\
             __zw_dispatch_img_event('https://example.com/c.png', 'error');\
             __zw_dispatch_img_event('https://example.com/d.png', 'load');",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__hit.indexOf('i1-load-ael') >= 0)")
            .unwrap()
            .value,
        "true",
        "img#i1 addEventListener('load') 触发（元素自身 selector 派发）"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__hit.indexOf('i1-load-idl') >= 0)")
            .unwrap()
            .value,
        "true",
        "img#i1 onload IDL 触发"
    );
    assert_eq!(
        sandbox
            .execute(
                "String(globalThis.__hit.filter(function(x){return x==='i1-load-ael';}).length===1 && \
                 globalThis.__hit.filter(function(x){return x==='i1-load-idl';}).length===1 && \
                 globalThis.__hit.indexOf('i1-error')<0)",
            )
            .unwrap()
            .value,
        "true",
        "同一 img 请求仅首次 settle，load 不重复且后续 error 不触发"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__hit.indexOf('b-load') >= 0)")
            .unwrap()
            .value,
        "true",
        "img b.png onload 触发（多 img 按 src 区分）"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__hit.indexOf('c-error') >= 0)")
            .unwrap()
            .value,
        "true",
        "独立 img fetch/decode 失败派 error"
    );
    assert_eq!(
        sandbox
            .execute(
                "String(globalThis.__hit.indexOf('d-load') >= 0 && imgs[3].complete && \
                 imgs[3].currentSrc === 'https://example.com/d.png')",
            )
            .unwrap()
            .value,
        "true",
        "srcset-only img 匹配首候选并提交 complete/currentSrc"
    );
    // 未匹配 src 不派发（计数不变）。
    sandbox
        .execute(
            "globalThis.__before = globalThis.__hit.length;\
             __zw_dispatch_img_event('https://example.com/missing.png', 'load');",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__hit.length === globalThis.__before)")
            .unwrap()
            .value,
        "true",
        "未匹配 src 的派发不触发任何 img listener"
    );
}

#[test]
fn test_link_script_element_events_r2944() {
    // R2944 link/script 元素级 onload/onerror：`__zw_dispatch_link_event(href,type)` / `__zw_dispatch_script_event(src,type)`
    // 经通用 `__zw_dispatch_element_event(tag,attr,url,type)` 按 href/src 绝对 URL 匹配元素 proxy，用其自身
    // selector 派发（保证 listener key 匹配）。模拟 host 在样式表/外部脚本 fetch 成功（load）/ 失败（error）时调用。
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
        "<html><head>\
         <link rel='stylesheet' href='https://example.com/a.css'>\
         <script src='https://example.com/s.js'></script>\
         </head><body></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://example.com/page".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // link.onload/onerror + script.onload/onerror 注册（querySelectorAll 取唯一 selector proxy）。
    sandbox
        .execute(
            "globalThis.__hit = [];\
             var link = document.querySelectorAll('link')[0];\
             link.onload = function(){ globalThis.__hit.push('link-load'); };\
             link.onerror = function(){ globalThis.__hit.push('link-error'); };\
             var sc = document.querySelectorAll('script')[0];\
             sc.onload = function(){ globalThis.__hit.push('script-load'); };\
             sc.onerror = function(){ globalThis.__hit.push('script-error'); };",
        )
        .unwrap();

    // host 派发：link load + link error + script load + script error（绝对 URL）。
    sandbox
        .execute(
            "__zw_dispatch_link_event('https://example.com/a.css', 'load');\
             __zw_dispatch_link_event('https://example.com/a.css', 'error');\
             __zw_dispatch_script_event('https://example.com/s.js', 'load');\
             __zw_dispatch_script_event('https://example.com/s.js', 'error');",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__hit.indexOf('link-load') >= 0)")
            .unwrap()
            .value,
        "true",
        "link onload 触发"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__hit.indexOf('link-error') >= 0)")
            .unwrap()
            .value,
        "true",
        "link onerror 触发"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__hit.indexOf('script-load') >= 0)")
            .unwrap()
            .value,
        "true",
        "script onload 触发（外部脚本 fetch+执行成功）"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__hit.indexOf('script-error') >= 0)")
            .unwrap()
            .value,
        "true",
        "script onerror 触发（外部脚本 fetch 失败）"
    );
    // 未匹配 href/src 不派发。
    sandbox
        .execute(
            "globalThis.__before = globalThis.__hit.length;\
             __zw_dispatch_link_event('https://example.com/missing.css', 'load');\
             __zw_dispatch_script_event('https://example.com/missing.js', 'load');",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__hit.length === globalThis.__before)")
            .unwrap()
            .value,
        "true",
        "未匹配 href/src 的派发不触发任何 listener"
    );
}

#[test]
fn test_resource_element_events_not_bubbling_p101() {
    // P101：元素资源 load/error 按 spec 派在元素自身、非 bubble 不可取消
    //（https://html.spec.whatwg.org/multipage/links.html#link-type-stylesheet 与
    // https://html.spec.whatwg.org/multipage/scripting.html#script-processing-model
    // 走 fire an event 缺省 flags；https://dom.spec.whatwg.org/#concept-event-fire）。
    // 此前泛型缺省 bubbles:true 冒泡到 window/document，误触页面全局 load 监听器
    //（github.com 两张样式表分发因冒泡执行全局初始化重活被看门狗 30s 强停并产生
    // pageerror「Execution timeout」，见 P101 问题卡）。回归面：window/document 的
    // load/error 监听器不得被元素资源事件触发；泛型类型（无 detail flags）保持冒泡。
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
        "<html><head>\
         <link rel='stylesheet' href='https://example.com/a.css'>\
         </head><body></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://example.com/page".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__winLoad = 0; globalThis.__winError = 0;\
             globalThis.__evProps = null;\
             window.addEventListener('load', function(){ globalThis.__winLoad++; });\
             window.addEventListener('error', function(){ globalThis.__winError++; });\
             var link = document.querySelectorAll('link')[0];\
             link.onload = function(ev){ globalThis.__evProps = [ev.bubbles, ev.cancelable]; };",
        )
        .unwrap();

    // host 派发 link load（匹配 URL）→ 元素 handler 触发，window 侧不触发。
    sandbox
        .execute("__zw_dispatch_link_event('https://example.com/a.css', 'load');")
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__evProps === null ? 'none' : String(globalThis.__evProps))")
            .unwrap()
            .value,
        "false,false",
        "元素资源 load 事件 bubbles=false、cancelable=false"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__winLoad)")
            .unwrap()
            .value,
        "0",
        "link load 不冒泡到 window load 监听器"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__winError)")
            .unwrap()
            .value,
        "0",
        "link load 不冒泡到 window error 监听器"
    );

    // 相邻边界：泛型类型（无 detail flags 覆盖）保持既有冒泡语义——window 监听器触发。
    sandbox
        .execute(
            "globalThis.__winPing = 0;\
             window.addEventListener('p101ping', function(){ globalThis.__winPing++; });\
             __zw_dispatch_event('html', 'p101ping', null);",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__winPing)")
            .unwrap()
            .value,
        "1",
        "泛型类型无 detail flags 时保持 bubbles:true（用户/宿主事件语义不变）"
    );
}

#[test]
fn test_body_onload_reflection_r2946() {
    // R2946 <body on*> → window.on* 反射（HTML spec body→window event handler reflection）。
    // <body onload="..."> 经 __zw_reflect_body_handlers（__zw_begin_script 内 / lifecycle 派发前调用）
    // 编译为 window.onload，使 __zw_dispatch_event('html','load') 触发——与 window.addEventListener('load')
    // / window.onload = fn 路径合一。每页一次（page URL 去重）。刀k272 spec 契约：window-reflecting
    // body set 内容属性登记（body parse 时点）**替换**既有 handler 值，非「JS 已设值则跳过」——
    // 上游 compile-error-in-body-onerror 钉 `onerror="{"` 注释「sets the event handler to null
    // before compiling」直证（head 脚本 IDL 设值先于 body attr 登记 → 被替换，编译失败置 null）；
    // 其后体内脚本 IDL 赋值晚于反射 → JS 值存活。
    // https://html.spec.whatwg.org/multipage/webappapis.html#window-reflecting-body-element-event-handler-set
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
        "<html><body onload=\"globalThis.__hit='body-onload'\" onresize=\"globalThis.__resize='body-resize'\"></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://example.com/page".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 反射（__zw_begin_script 内调）+ 派 load → body onload 触发。
    sandbox
        .execute("__zw_begin_script && __zw_begin_script(); __zw_dispatch_event('html','load',null);")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__hit)").unwrap().value,
        "body-onload",
        "<body onload> 反射为 window.onload，load 派发触发"
    );

    // 另一 on* 类型（onresize）也反射；派 resize 触发。
    sandbox.execute("__zw_dispatch_event('html','resize',null);").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__resize)").unwrap().value,
        "body-resize",
        "<body onresize> 反射为 window.onresize，resize 派发触发"
    );

    // 刀k272 替换语义：JS IDL 设值后重反射（模拟 body parse 晚于 head 脚本的登记时点）→
    // 内容属性登记**替换**既有 JS 值（真实导航场景 attr 恒晚于 head 脚本设值；「同文档换 URL」
    // 无真实 parse 对应，钉序即 spec 时序）。
    sandbox
        .execute(
            "globalThis.__hit = null;\
             globalThis.onload = function(){ globalThis.__hit = 'js-onload'; };",
        )
        .unwrap();
    // 换 page URL → 反射去重失效 → 重反射：body attr 登记替换 head 脚本已设 window.onload。
    *page_url.lock().unwrap() = "https://example.com/page2".to_string();
    sandbox.execute("__zw_begin_script && __zw_begin_script();").unwrap();
    sandbox.execute("__zw_dispatch_event('html','load',null);").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__hit)").unwrap().value,
        "body-onload",
        "body onload 内容属性登记替换既有 JS 设值（window-reflecting body set，刀k272 spec 形）"
    );

    // 体后赋值存活序：IDL 赋值晚于反射点 → JS 值不被后续派发覆盖（spec 一致——登记只在
    // body parse 时点发生一次）。
    sandbox.execute("globalThis.__hit = null;").unwrap();
    sandbox
        .execute("globalThis.onload = function(){ globalThis.__hit = 'late-js-onload'; };")
        .unwrap();
    sandbox.execute("__zw_dispatch_event('html','load',null);").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__hit)").unwrap().value,
        "late-js-onload",
        "反射点之后的 IDL 赋值存活（attr 登记仅 body parse 时点一次）"
    );
}

#[test]
fn test_fontface_set_events_r2947() {
    // R2947 CSS Font Loading API：document.fonts FontFaceSet——.ready Promise（settle 时解析）、
    // 'loadingdone'/'loadingerror' 事件（addEventListener + IDL handler）、status、check()。
    // 宿主经 __zw_font_settle(hadLoaded, hadError) 触发（finish_page_load 调用）。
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
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://example.com/page".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // document.fonts 存在 + .ready 是 Promise + status 初始 'loaded'。
    assert_eq!(
        sandbox
            .execute("String(document.fonts instanceof Object)")
            .unwrap()
            .value,
        "true",
        "document.fonts 存在"
    );
    assert_eq!(
        sandbox.execute("String(document.fonts.status)").unwrap().value,
        "loaded",
        "FontFaceSet 初始 status='loaded'"
    );
    assert_eq!(
        sandbox
            .execute("String(document.fonts.check('1em Foo'))")
            .unwrap()
            .value,
        "true",
        "FontFaceSet.check() 返 true"
    );

    // 注册 ready.then + loadingdone/error listener + IDL handler。
    sandbox
        .execute(
            "globalThis.__hit = [];\
             document.fonts.ready.then(function(){ globalThis.__hit.push('ready'); });\
             document.fonts.addEventListener('loadingdone', function(){ globalThis.__hit.push('ael-done'); });\
             document.fonts.onloadingdone = function(){ globalThis.__hit.push('idl-done'); };\
             document.fonts.addEventListener('loadingerror', function(){ globalThis.__hit.push('ael-err'); });",
        )
        .unwrap();

    // settle(true, false)：有成功加载 → loadingdone（ael + IDL）+ ready 解析。
    sandbox.execute("globalThis.__zw_font_settle(true, false);").unwrap();
    let has = |sandbox: &mut V8Sandbox, s: &str| -> bool {
        sandbox
            .execute(&format!("String(globalThis.__hit.indexOf('{s}') >= 0)"))
            .unwrap()
            .value
            == "true"
    };
    assert!(has(&mut sandbox, "ael-done"), "loadingdone addEventListener 触发");
    assert!(has(&mut sandbox, "idl-done"), "onloadingdone IDL 触发");
    assert!(has(&mut sandbox, "ready"), "ready Promise 解析");
    // ready 仅 resolve 一次：再 settle 不重复触发 then。
    sandbox.execute("globalThis.__zw_font_settle(false, false);").unwrap();
    let ready_count = sandbox
        .execute("String(globalThis.__hit.filter(function(x){return x==='ready';}).length)")
        .unwrap()
        .value;
    assert_eq!(
        ready_count, "1",
        "ready Promise 仅 resolve 一次（spec：单 Promise settle 一次）"
    );

    // settle(_, true)：有失败 → loadingerror。
    sandbox.execute("globalThis.__zw_font_settle(false, true);").unwrap();
    assert!(
        has(&mut sandbox, "ael-err"),
        "loadingerror 事件派发（@font-face 加载失败）"
    );
}

#[test]
fn test_location_reflects_pushstate_replacestate_r3005() {
    // R3005：pushState/replaceState 须更新 location（SPA router 读 location.pathname 路由高频）。旧实现 location
    // 读 __zw_get_page_url（host 页面 URL），history 仅 in-memory → location 永不反映 pushState。修复：pushState/
    // replaceState 的 url 经 new URL(rel, base) 解析为绝对（相对当前 location.href）存入 entry；location.href getter
    // 返 _hist_current().url（非空绝对）否则 host 页面 URL。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://example.com/start".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__p0 = location.pathname;\
             history.pushState({ p: 1 }, '', '/a'); globalThis.__p1 = location.pathname;\
             history.pushState({ p: 2 }, '', '/b'); globalThis.__p2 = location.pathname;",
        )
        .unwrap();
    // M2-S3：back() 入队 task 末尾——execute 边界 drain 后读（pushState/replaceState 仍同步反映）。
    sandbox.execute("history.back();").unwrap();
    sandbox
        .execute("globalThis.__pBack = location.pathname;")
        .unwrap();
    sandbox
        .execute(
            "history.replaceState({ p: 3 }, '', '/c'); globalThis.__pRep = location.pathname; globalThis.__sRep = history.state.p;\
             history.pushState({ p: 9 }, ''); globalThis.__pNoUrl = location.pathname;\
             globalThis.__href1 = location.href;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__p0").unwrap().value, "/start", "初始 location.pathname=/start（host 页面 URL）");
    assert_eq!(sandbox.execute("globalThis.__p1").unwrap().value, "/a", "pushState('/a') 后 location.pathname=/a（旧 stale /start）");
    assert_eq!(sandbox.execute("globalThis.__p2").unwrap().value, "/b", "pushState('/b') 后 location.pathname=/b");
    assert_eq!(sandbox.execute("globalThis.__pBack").unwrap().value, "/a", "back() 后 location.pathname=/a");
    assert_eq!(sandbox.execute("globalThis.__pRep").unwrap().value, "/c", "replaceState('/c') 后 location.pathname=/c（替换当前 entry URL）");
    assert_eq!(sandbox.execute("globalThis.__sRep").unwrap().value, "3", "replaceState state.p=3");
    assert_eq!(sandbox.execute("globalThis.__pNoUrl").unwrap().value, "/c", "pushState 空串 url 不改 location（保持 /c——M2-S3 ①空串≡当前文档 URL；刀144 arity 钉面更新：单参调用形 spec 非法 req=2，Chrome 同抛）");
    assert_eq!(sandbox.execute("globalThis.__href1").unwrap().value, "https://example.com/c", "location.href 绝对 URL");
}

#[test]
fn test_instanceof_prototype_chain_r10() {
    // js-dom M4 R10：`instanceof` 原型链（spec Node/Element/HTMLElement 子类）——polyfill Proxy 默认走 target({})原型，
    // `el instanceof Element/Node` 恒 false（createElement/cloneNode 用例 89 instanceof 块）。R10 给 _makeProxy 的
    // Proxy handler 加 getPrototypeOf trap，按节点类型返对应 prototype（element→HTMLElement.prototype 链 Element→Node，
    // PI→ProcessingInstruction，fragment→DocumentFragment）。仅影响 instanceof/getPrototypeOf，不影响 get/set。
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
        "<html><body><div id='d'></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // createElement 返回的 element instanceof Element/HTMLElement/Node 为 true。
    sandbox
        .execute(
            "globalThis.__el = document.createElement('div');\
             globalThis.__eEl = __el instanceof Element;\
             globalThis.__eHtml = __el instanceof HTMLElement;\
             globalThis.__eNode = __el instanceof Node;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__eEl)").unwrap().value,
        "true",
        "createElement('div') instanceof Element"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__eHtml)").unwrap().value,
        "true",
        "createElement('div') instanceof HTMLElement"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__eNode)").unwrap().value,
        "true",
        "createElement('div') instanceof Node"
    );

    // selector-based 元素（querySelector）同样 instanceof Element/Node。
    sandbox
        .execute(
            "globalThis.__qs = document.querySelector('#d');\
             globalThis.__qsEl = __qs instanceof Element;\
             globalThis.__qsNode = __qs instanceof Node;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__qsEl)").unwrap().value,
        "true",
        "querySelector 元素 instanceof Element"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__qsNode)").unwrap().value,
        "true",
        "querySelector 元素 instanceof Node"
    );

    // PI 节点 instanceof ProcessingInstruction/Node（构造器占位 + getPrototypeOf 返 PI.prototype）。
    sandbox
        .execute(
            "globalThis.__pi = document.createProcessingInstruction('xml-ss', 'href=\"x\"');\
             globalThis.__piPI = __pi instanceof ProcessingInstruction;\
             globalThis.__piNode = __pi instanceof Node;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__piPI)").unwrap().value,
        "true",
        "createProcessingInstruction instanceof ProcessingInstruction"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__piNode)").unwrap().value,
        "true",
        "createProcessingInstruction instanceof Node"
    );

    // instanceof 不误伤：element instanceof DocumentFragment 应为 false（原型链不含 fragment）。
    sandbox
        .execute("globalThis.__eFrag = __el instanceof DocumentFragment;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__eFrag)").unwrap().value,
        "false",
        "element instanceof DocumentFragment = false（原型链正确）"
    );

    // getPrototypeOf 不破坏基本属性读写（get trap 仍工作）。
    assert_eq!(
        sandbox.execute("String(__el.tagName)").unwrap().value,
        "DIV",
        "getPrototypeOf 不破坏 get trap（tagName 仍可读）"
    );
}

#[test]
fn test_element_local_name_r11() {
    // js-dom M4 R11：`element.localName`（spec `dom-element-localname`）——polyfill 元素 proxy 此前无 localName
    // getter（返 undefined）。createElement 用例核心断言之一（`elt.localName` == tag 小写）。R11 在 part04 get
    // trap 加 localName：HTML 元素 = tagName 小写；带 prefix（`svg:rect`，createElementNS）去 prefix 取冒号后；
    // 非 Element（text/comment/PI/fragment）→ null（spec Element 接口范围）。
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
        "<html><body><span id='s'></span></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // createElement('div') → tagName DIV / localName 'div'（小写）。
    sandbox
        .execute(
            "globalThis.__el = document.createElement('div');\
             globalThis.__tag = __el.tagName;\
             globalThis.__ln = __el.localName;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__tag)").unwrap().value, "DIV", "tagName 大写");
    assert_eq!(
        sandbox.execute("String(globalThis.__ln)").unwrap().value,
        "div",
        "localName 小写 = tag"
    );

    // createElement('FOO')（大写输入）→ localName 'foo'（HTML 小写化，与 tagName 一致）。
    sandbox
        .execute("globalThis.__ln2 = document.createElement('FOO').localName;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ln2)").unwrap().value,
        "foo",
        "createElement('FOO') localName 小写化"
    );

    // selector-based 元素（querySelector）localName 可读。
    sandbox
        .execute("globalThis.__ln3 = document.querySelector('#s').localName;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ln3)").unwrap().value,
        "span",
        "querySelector 元素 localName"
    );

    // 带 prefix 的限定名（createElementNS `svg:rect`，非 HTML ns 但 polyfill 忽略 ns）→ localName 'rect'（去 prefix）。
    sandbox
        .execute("globalThis.__ln4 = document.createElementNS('http://www.w3.org/2000/svg', 'svg:rect').localName;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ln4)").unwrap().value,
        "rect",
        "createElementNS 限定名 localName 去 prefix"
    );

    // 非 Element 节点 localName → undefined（DOM spec：localName 是 Element 接口成员，
    // Text/Comment 等非 Element 节点无此属性——刀66 已按 WPT historical 语义把 shim
    // 从 null 改为 undefined，本钉测同步）。
    sandbox
        .execute(
            "globalThis.__tLn = document.createTextNode('x').localName;\
             globalThis.__cLn = document.createComment('y').localName;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__tLn)").unwrap().value,
        "undefined",
        "Text 节点 localName = undefined"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__cLn)").unwrap().value,
        "undefined",
        "Comment 节点 localName = undefined"
    );
}

#[test]
fn test_html_element_subclass_instanceof_r11() {
    // js-dom M4 R11：具体 HTML 元素子类 instanceof（spec HTML 元素接口表）——`document.createElement('div')
    // instanceof HTMLDivElement` 等（Node-cloneNode 用例 create_element_and_check 对每个 tag 查对应接口）。
    // R11 注册 ~64 个 HTML*Element 构造器（prototype → HTMLElement.prototype）+ __zwHtmlTagIface tag→接口映射，
    // getPrototypeOf 按 tag 返对应子类 prototype。未知/自定义元素 → HTMLUnknownElement。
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

    // div → HTMLDivElement（同时仍 instanceof HTMLElement/Element/Node，原型链完整）。
    sandbox
        .execute(
            "globalThis.__d = document.createElement('div');\
             globalThis.__dDiv = __d instanceof HTMLDivElement;\
             globalThis.__dHtml = __d instanceof HTMLElement;\
             globalThis.__dEl = __d instanceof Element;\
             globalThis.__dNode = __d instanceof Node;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__dDiv)").unwrap().value, "true", "div instanceof HTMLDivElement");
    assert_eq!(sandbox.execute("String(globalThis.__dHtml)").unwrap().value, "true", "div instanceof HTMLElement（链）");
    assert_eq!(sandbox.execute("String(globalThis.__dEl)").unwrap().value, "true", "div instanceof Element（链）");
    assert_eq!(sandbox.execute("String(globalThis.__dNode)").unwrap().value, "true", "div instanceof Node（链）");

    // 多 tag → 对应接口（覆盖 cloneNode 用例代表性 tag）。
    sandbox
        .execute(
            "globalThis.__ck = (function(){\
               var m = {h1:'HTMLHeadingElement',a:'HTMLAnchorElement',p:'HTMLParagraphElement',\
                 span:'HTMLSpanElement',input:'HTMLInputElement',\
                 table:'HTMLTableElement',script:'HTMLScriptElement',form:'HTMLFormElement'};\
               var out = {};\
               for (var t in m) { var el = document.createElement(t); out[t] = (el instanceof window[m[t]]); }\
               return out;\
             })();",
        )
        .unwrap();
    for (tag, iface) in [
        ("h1", "HTMLHeadingElement"),
        ("a", "HTMLAnchorElement"),
        ("p", "HTMLParagraphElement"),
        ("span", "HTMLSpanElement"),
        ("input", "HTMLInputElement"),
        ("table", "HTMLTableElement"),
        ("script", "HTMLScriptElement"),
        ("form", "HTMLFormElement"),
    ] {
        assert_eq!(
            sandbox.execute(&format!("String(globalThis.__ck.{tag})")).unwrap().value,
            "true",
            "createElement('{tag}') instanceof {iface}"
        );
    }

    // 跨接口不误伤：div instanceof HTMLSpanElement 应为 false。
    sandbox.execute("globalThis.__dSpan = __d instanceof HTMLSpanElement;").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__dSpan)").unwrap().value,
        "false",
        "div instanceof HTMLSpanElement = false（接口精确）"
    );
}

#[test]
fn test_prefix_and_get_elements_by_tag_name_ns_r12() {
    // js-dom M4 R12 + R18：element.prefix getter + getElementsByTagNameNS（element/document 两级）。
    // case.html 用例 createElementNS('ns','prefix:local') 后查 node.prefix；getElementsByTagNameNS 此前
    // is not a function（20 subtest）。prefix 从限定名冒号前取。R12 时 polyfill `_realTag` 强制大写 → prefix
    // 大写（仅 ABC 态匹配 case.js），R18 createElementNS 改经 `__zw_create_element_ns` + `_nsHandles` 保留原
    // qualifiedName 大小写后，prefix **大小写敏感**（`svg:rect` → `'svg'`）。无冒号 → null。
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
        "<html><body><div id='d'><span>x</span><p>y</p></div><span id='top'>z</span></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // prefix：createElementNS('ns','svg:rect') → prefix 'svg'（R18：大小写敏感，不再大写化）。
    sandbox
        .execute(
            "globalThis.__e = document.createElementNS('http://www.w3.org/2000/svg', 'svg:rect');\
             globalThis.__pf = __e.prefix;\
             globalThis.__ln = __e.localName;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__pf)").unwrap().value,
        "svg",
        "createElementNS 限定名 prefix（冒号前，R18 大小写敏感）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ln)").unwrap().value,
        "rect",
        "localName（冒号后小写）"
    );

    // 普通元素（createElement，无冒号）prefix → null（spec）。
    sandbox.execute("globalThis.__pf2 = document.createElement('div').prefix;").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__pf2)").unwrap().value,
        "null",
        "createElement（无冒号）prefix = null"
    );

    // document.getElementsByTagNameNS 忽略 ns，按 localName 查（返 HTMLCollection）。
    sandbox
        .execute("globalThis.__spanCnt = document.getElementsByTagNameNS('http://www.w3.org/1999/xhtml', 'span').length;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__spanCnt)").unwrap().value,
        "2",
        "document.getElementsByTagNameNS('xhtml','span') 命中 2 个 span"
    );

    // element.getElementsByTagNameNS 子树作用域（div 内 1 个 span）。R120 spec 纠正：
    // null ns 只匹配无 ns 元素（WPT Empty lists：getElementsByTagNameNS(null,"div") === []
    // ——HTML ns 元素不被 null 命中）——用 HTMLNS 查询命中 1，null 查询 0。
    sandbox
        .execute("globalThis.__divSpan = document.querySelector('#d').getElementsByTagNameNS('http://www.w3.org/1999/xhtml', 'span').length;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__divSpan)").unwrap().value,
        "1",
        "element.getElementsByTagNameNS 子树 span 命中 1 个"
    );

    // '*' 通配（element 级，全后代）。
    sandbox
        .execute("globalThis.__allCnt = document.querySelector('#d').getElementsByTagNameNS('http://www.w3.org/1999/xhtml', '*').length;")
        .unwrap();
    // div 内 span + p + 文本不计 → 2 元素后代
    assert_eq!(
        sandbox.execute("String(globalThis.__allCnt)").unwrap().value,
        "2",
        "element.getElementsByTagNameNS('*') 全后代元素"
    );
}

#[test]
fn test_create_element_ns_case_sensitive_and_namespace_uri_r18() {
    // js-dom M4 R18：createElementNS 经 `__zw_create_element_ns` → host `create_element_ns`，**大小写敏感**
    // 保留原 qualifiedName（spec createElementNS 不小写 localName，区别 createElement 的 HTML 无条件小写）。
    // 修 R12 遗留：case.js 测 abc/Abc/ABC 三态 prefix，R12 仅 ABC 态匹配（_realTag 大写化），R18 三态全过。
    // 覆盖：① prefix 大小写三态（abc:l / Abc:l / ABC:l）；② localName 大小写敏感（Abc）；③ 裸名无 prefix；
    // ④ namespaceURI 读回（SVG/HTML/null）；⑤ tagName/nodeName = 大小写敏感 qualifiedName。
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
        "<html><body></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①② prefix/localName 大小写三态（spec createElementNS 大小写敏感，abc/Abc/ABC 均原样保留）。
    sandbox
        .execute(
            "globalThis.__eLo = document.createElementNS('http://www.w3.org/2000/svg', 'abc:l');\
             globalThis.__eMix = document.createElementNS('http://www.w3.org/2000/svg', 'Abc:l');\
             globalThis.__eUp = document.createElementNS('http://www.w3.org/2000/svg', 'ABC:l');\
             globalThis.__pLo = __eLo.prefix; globalThis.__pMix = __eMix.prefix; globalThis.__pUp = __eUp.prefix;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__pLo)").unwrap().value,
        "abc",
        "R18 prefix 大小写三态：abc:l → prefix 'abc'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__pMix)").unwrap().value,
        "Abc",
        "R18 prefix 大小写三态：Abc:l → prefix 'Abc'（原样保留）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__pUp)").unwrap().value,
        "ABC",
        "R18 prefix 大小写三态：ABC:l → prefix 'ABC'"
    );

    // ③ 裸名（无冒号）prefix → null（spec dom-node-prefix）；localName 大小写敏感。
    sandbox
        .execute(
            "globalThis.__bare = document.createElementNS('http://www.w3.org/2000/svg', 'Abc');\
             globalThis.__barePf = __bare.prefix;\
             globalThis.__bareLn = __bare.localName;\
             globalThis.__bareTag = __bare.tagName;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__barePf)").unwrap().value,
        "null",
        "裸名（无冒号）prefix = null"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__bareLn)").unwrap().value,
        "Abc",
        "裸名 localName 大小写敏感（createElementNS 不小写）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__bareTag)").unwrap().value,
        "Abc",
        "裸名 tagName/nodeName = 大小写敏感 qualifiedName"
    );

    // ④ namespaceURI 读回（SVG/null/HTML）。createElementNS 记 namespace，getter 读回；上游用法
    // `createElementNS(null, ...)`（Document-createElementNS.html / Element-classlist.html）→ namespaceURI
    // null（无命名空间）；普通 createElement 元素恒为 HTML 命名空间（spec HTML 元素）。
    sandbox
        .execute(
            "globalThis.__svgNs = document.createElementNS('http://www.w3.org/2000/svg', 'rect').namespaceURI;\
             globalThis.__noNs = document.createElementNS(null, 'span').namespaceURI;\
             globalThis.__htmlNs = document.createElement('div').namespaceURI;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__svgNs)").unwrap().value,
        "http://www.w3.org/2000/svg",
        "createElementNS SVG namespaceURI 读回"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__noNs)").unwrap().value,
        "null",
        "createElementNS(null, …) → namespaceURI = null（无命名空间，上游用法）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__htmlNs)").unwrap().value,
        "http://www.w3.org/1999/xhtml",
        "createElement（HTML 元素）namespaceURI 恒为 XHTML"
    );
}

#[test]
fn test_classlist_dedupe_and_contains_whitespace_r13() {
    // js-dom M4 R13：classList 两处 spec 修复——① DOMTokenList token 集合有序去重（`"a a a"` → length 1，
    // 首位置保留）+ ASCII 空白分隔规范化；② contains() 空串/含 ASCII 空白 token → 返 false（不抛，
    // 区别于 add/remove/toggle/replace 的 check 抛）。WPT Element-classlist checkItems/checkContains。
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
        "<html><body><div id='d' class='a a a  b'></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 去重：class="a a a  b" → length 2（a, b），item(0)="a"。
    sandbox
        .execute(
            "globalThis.__d = document.querySelector('#d');\
             globalThis.__len = __d.classList.length;\
             globalThis.__i0 = __d.classList.item(0);\
             globalThis.__i1 = __d.classList.item(1);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__len)").unwrap().value, "2", "class='a a a  b' 去重 length=2");
    assert_eq!(sandbox.execute("String(globalThis.__i0)").unwrap().value, "a", "item(0)=a");
    assert_eq!(sandbox.execute("String(globalThis.__i1)").unwrap().value, "b", "item(1)=b");

    // 空白/空串 contains → false（不抛）。
    sandbox
        .execute(
            "globalThis.__cEmpty = __d.classList.contains('');\
             globalThis.__cWs = __d.classList.contains('  ');\
             globalThis.__cTab = __d.classList.contains('a\t');\
             globalThis.__cA = __d.classList.contains('a');",
        )
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__cEmpty)").unwrap().value, "false", "contains('')=false 不抛");
    assert_eq!(sandbox.execute("String(globalThis.__cWs)").unwrap().value, "false", "contains('  ')=false 不抛");
    assert_eq!(sandbox.execute("String(globalThis.__cTab)").unwrap().value, "false", "contains('a\\t')=false 不抛");
    assert_eq!(sandbox.execute("String(globalThis.__cA)").unwrap().value, "true", "contains('a')=true");

    // add 后去重写回：add('a')（已存在）应为 no-op，class 仍去重。
    sandbox
        .execute(
            "globalThis.__add = (function(){ __d.classList.add('a'); return __d.classList.length; })();",
        )
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__add)").unwrap().value, "2", "add('a') 已存在 no-op，length 仍 2");

    // 前后空白 token 规范化：setAttribute('class','  \\t\\na\\tb\\n') → 去重空白分隔 [a,b]。
    sandbox
        .execute(
            "globalThis.__norm = (function(){\
               __d.setAttribute('class', '  \\t\\na\\tb\\n');\
               return __d.classList.length;\
             })();",
        )
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__norm)").unwrap().value, "2", "前后空白 + 中间空白 规范化 length=2");
}

#[test]
fn test_classlist_replace_validation_dedup_mutation_and_assignment_r19() {
    // js-dom M4 R19：classList.replace 四个 spec bug 修复（WPT Element-classlist.html checkReplace）：
    // ① 校验顺序特殊——两 token 的空串 SyntaxError 先于两 token 的 ASCII 空白 InvalidCharacterError
    //    （区别 add/remove 逐参先空后空白），故 replace(" ","") 抛 SyntaxError（newT="" 先于 oldT=" " 空白）。
    // ② replace("c","a") in "a b c" → "a b"（oldT 位置换 newT 后全局有序去重，保首个 newT）。
    // ③ replace("a","a") oldT===newT 存在 → 返 true 且必触发 mutation（强制 write，绕过 runUpdate「值相同 return」）。
    // ④ classList = x assignment no-op（readonly accessor 无 setter，须早于 generic expando fallthrough）。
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
        "<html><body><div id='d' class='x'></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① 校验顺序：replace(" ","") → SyntaxError（newT="" 空串先于 oldT=" " 空白）。
    // capture 异常 name，期望 "SyntaxError"。
    sandbox
        .execute(
            "globalThis.__e1 = null;\
             try { document.querySelector('#d').classList.replace(' ', ''); }\
             catch (e) { globalThis.__e1 = e.name; }",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__e1)").unwrap().value,
        "SyntaxError",
        "R19 replace(' ','') 抛 SyntaxError（newT 空串先于 oldT 空白）"
    );

    // ② replace 去重：建 div class="a b c"，replace("c","a") → "a b"（c 位置换 a，全局去重保首个 a）。
    sandbox
        .execute(
            "globalThis.__e2 = document.createElement('div'); __e2.className = 'a b c';\
             __e2.classList.replace('c', 'a');\
             globalThis.__cl2 = __e2.className;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cl2)").unwrap().value,
        "a b",
        "R19 replace('c','a') in 'a b c' → 'a b'（去重）"
    );
    // 另一方向：replace("c","a") in "c b a" → "a b"（c@0 换 a，去重保首个）。
    sandbox
        .execute(
            "globalThis.__e2b = document.createElement('div'); __e2b.className = 'c b a';\
             __e2b.classList.replace('c', 'a');\
             globalThis.__cl2b = __e2b.className;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cl2b)").unwrap().value,
        "a b",
        "R19 replace('c','a') in 'c b a' → 'a b'（c@0 换 a 去重）"
    );

    // ③ oldT===newT 存在 → 返 true（规范化 attribute）。
    sandbox
        .execute(
            "globalThis.__e3 = document.createElement('div'); __e3.className = 'a a a  b';\
             globalThis.__r3 = __e3.classList.replace('a', 'a');\
             globalThis.__cl3 = __e3.className;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r3)").unwrap().value,
        "true",
        "R19 replace('a','a') oldT 存在 → 返 true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__cl3)").unwrap().value,
        "a b",
        "R19 replace('a','a') 规范化 'a a a  b' → 'a b'"
    );
    // oldT===newT 不存在 → 返 false。
    sandbox
        .execute(
            "globalThis.__e3b = document.createElement('div'); __e3b.className = 'x';\
             globalThis.__r3b = __e3b.classList.replace('z', 'z');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r3b)").unwrap().value,
        "false",
        "R19 replace('z','z') oldT 不存在 → 返 false"
    );

    // ④ classList assignment no-op：classList = 'foo' 后 classList 不变（仍可读 className，未被覆盖为串）。
    //    且 identity——spec classList 是 cached accessor，每次 get 返同一对象（WPT assignToClassList 断言
    //    assert_equals(e.classList, expect)，赋值前引用 expect === 赋值后再读的 classList）。
    sandbox
        .execute(
            "globalThis.__e4 = document.createElement('div'); __e4.className = 'orig';\
             globalThis.__expect4 = __e4.classList;\
             __e4.classList = 'foo';\
             globalThis.__cl4 = __e4.className;\
             globalThis.__isFn = typeof __e4.classList.add;\
             globalThis.__same = (__e4.classList === globalThis.__expect4);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cl4)").unwrap().value,
        "orig",
        "R19 classList='foo' no-op（className 保持原值）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__isFn)").unwrap().value,
        "function",
        "R19 classList 赋值后仍是 DOMTokenList 对象（add 是 function，非被串覆盖）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__same)").unwrap().value,
        "true",
        "R19 classList identity：cached accessor 每次返回同一 DOMTokenList 对象"
    );
}

#[test]
fn test_create_event_aliases_and_not_supported_r14() {
    // js-dom M4 R14：document.createEvent spec 合规——① alias 表覆盖 WPT Document-createEvent.https.html
    // 全集（含复数 Events/HTMLEvents/SVGEvents→Event、MouseEvents→MouseEvent、UIEvents→UIEvent、custom→CustomEvent
    // + 缺失子类 BeforeUnloadEvent/DeviceMotionEvent/DeviceOrientationEvent/TextEvent/TouchEvent/MessageEvent）；
    // ② Object.getPrototypeOf(ev)===window[iface].prototype（createEvent 返事件原型链 = 对应构造器 prototype）；
    // ③ 未知 type 抛 NotSupportedError（spec，不再 lenient 回落 Event）。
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

    // alias → 对应构造器 prototype（WPT testAlias 等价：getPrototypeOf===window[iface].prototype）。
    // 覆盖 alias / lowercase / uppercase 三态（用例对每个 alias 跑三态）。
    sandbox
        .execute(
            "globalThis.__aliasOk = (function(){\
               var cases = [\
                 ['Event','Event'],['Events','Event'],['HTMLEvents','Event'],['SVGEvents','Event'],\
                 ['CustomEvent','CustomEvent'],['custom','CustomEvent'],\
                 ['MouseEvent','MouseEvent'],['MouseEvents','MouseEvent'],\
                 ['UIEvent','UIEvent'],['UIEvents','UIEvent'],\
                 ['KeyboardEvent','KeyboardEvent'],['FocusEvent','FocusEvent'],\
                 ['BeforeUnloadEvent','BeforeUnloadEvent'],\
                 ['CompositionEvent','CompositionEvent'],\
                 ['DeviceMotionEvent','DeviceMotionEvent'],\
                 ['DeviceOrientationEvent','DeviceOrientationEvent'],\
                 ['MessageEvent','MessageEvent'],['StorageEvent','StorageEvent'],\
                 ['TextEvent','TextEvent'],['DragEvent','DragEvent'],['HashChangeEvent','HashChangeEvent']\
               ];\
               for (var i=0;i<cases.length;i++){\
                 var arg=cases[i][0], iface=cases[i][1];\
                 var ev=document.createEvent(arg);\
                 if (Object.getPrototypeOf(ev)!==window[iface].prototype) return 'fail:'+arg;\
               }\
               return 'ok';\
             })();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__aliasOk)").unwrap().value,
        "ok",
        "createEvent alias 全集 prototype 链正确（含复数/小写/缺失子类）"
    );

    // 未知 type（含复数形式 CustomEvents/KeyEvents）→ NotSupportedError。
    sandbox
        .execute(
            "globalThis.__unk = (function(){\
               var unknowns=['foo','CustomEvents','KeyEvents','BogusEvent'];\
               for (var i=0;i<unknowns.length;i++){\
                 try { document.createEvent(unknowns[i]); return 'no-throw:'+unknowns[i]; }\
                 catch(e){ if(!(e instanceof DOMException && e.name==='NotSupportedError')) return 'wrong:'+e.name; }\
               }\
               return 'ok';\
             })();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__unk)").unwrap().value,
        "ok",
        "createEvent 未知/复数 type 抛 NotSupportedError"
    );

    // createEvent 返事件初始化正确（type='' / eventPhase=0 / bubbles=false）。target 默认值另测
    //（polyfill event target 默认可能为 undefined，spec 期望 null——独立 gap，本切片聚焦 alias + NotSupported）。
    sandbox
        .execute(
            "globalThis.__ev = document.createEvent('MouseEvent');\
             globalThis.__init = [__ev.type, __ev.eventPhase, __ev.bubbles].join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__init)").unwrap().value,
        ",0,false",
        "createEvent 返事件初始化（type 空/eventPhase 0/bubbles false）"
    );
}

#[test]
fn test_event_constants_none_capturing_at_target_bubbling_r23() {
    // js-dom M4 R23：Event eventPhase 常量（spec `Event` 接口静态 + 原型属性）。WPT Event-constants.html
    // testConstants 检查 4 对象（Event 接口 / Event.prototype / createEvent('Event') / createEvent('CustomEvent')）
    // 各有 NONE=0 / CAPTURING_PHASE=1 / AT_TARGET=2 / BUBBLING_PHASE=3（共 16 subtest）。polyfill 在 Event 构造器
    // + Event.prototype 挂常量（enumerable:false），实例经原型链继承（CustomEvent.prototype 链 Event.prototype）。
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

    // 4 对象 × 4 常量全检查（镜像 WPT testConstants）：Event 接口 / Event.prototype /
    // createEvent('Event') 实例 / createEvent('CustomEvent') 实例。
    sandbox
        .execute(
            "globalThis.__c = [\
[Event.NONE, Event.CAPTURING_PHASE, Event.AT_TARGET, Event.BUBBLING_PHASE].join(','),\
[Event.prototype.NONE, Event.prototype.CAPTURING_PHASE, Event.prototype.AT_TARGET, Event.prototype.BUBBLING_PHASE].join(','),\
[document.createEvent('Event').NONE, document.createEvent('Event').CAPTURING_PHASE, document.createEvent('Event').AT_TARGET, document.createEvent('Event').BUBBLING_PHASE].join(','),\
[document.createEvent('CustomEvent').NONE, document.createEvent('CustomEvent').CAPTURING_PHASE, document.createEvent('CustomEvent').AT_TARGET, document.createEvent('CustomEvent').BUBBLING_PHASE].join(',')\
].join(';');",
        )
        .unwrap();
    let val = sandbox.execute("String(globalThis.__c)").unwrap().value;
    // 4 对象均应为 "0,1,2,3"，分号分隔。
    assert_eq!(
        val,
        "0,1,2,3;0,1,2,3;0,1,2,3;0,1,2,3",
        "R23 Event eventPhase 常量（Event/prototype/Event 实例/CustomEvent 实例 各 NONE=0/CAPTURING=1/AT_TARGET=2/BUBBLING=3）"
    );

    // 常量 enumerable（WebIDL 常量 [[Enumerable]]: true——刀90 规范形开放；旧断言
    // 「spec DOM 原型属性非 enumerable」为事实错误，钉过时订正循 r3046 先例）。
    sandbox
        .execute("globalThis.__enum = Object.keys(Event.prototype).filter(function(k){return ['NONE','CAPTURING_PHASE','AT_TARGET','BUBBLING_PHASE'].indexOf(k)>=0;}).length;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__enum)").unwrap().value,
        "4",
        "R23 eventPhase 常量 enumerable（Object.keys 含四常量，WebIDL [[Enumerable]]:true，刀90）"
    );
}

#[test]
fn test_event_subclass_init_props_inherit_parent_chain_r24() {
    // js-dom M4 R24：事件子类 init 属性父链继承（WPT Event-subclasses-constructors.html assert_props 递归
    // 检查父链）。旧 `_defineEventSubclass` 只设子类自身 props → MouseEvent（extends UIEvent）实例缺 view/detail。
    // R24：工厂记录子类 props 到注册表，构造器沿父链收集全部 props 设值（子类先、父类后）。覆盖：
    // ① MouseEvent 默认值（view=null/detail=0 父链 + ctrlKey=false/screenX=0 自身）；
    // ② MouseEvent 设定值（view=window/detail=7/ctrlKey=true/screenX=40）；
    // ③ KeyboardEvent（改用工厂，extends UIEvent）默认 + 设定；
    // ④ WheelEvent（extends MouseEvent extends UIEvent）三层父链 view/detail。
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

    // ① MouseEvent 默认值：父链 UIEvent（view=null/detail=0）+ 自身（ctrlKey=false/screenX=0/button=0/relatedTarget=null）。
    sandbox
        .execute(
            "globalThis.__m = new MouseEvent('click');\
             globalThis.__md = [\
               String(__m.view), String(__m.detail),\
               String(__m.ctrlKey), String(__m.shiftKey), String(__m.altKey), String(__m.metaKey),\
               String(__m.screenX), String(__m.clientX), String(__m.button), String(__m.buttons),\
               String(__m.relatedTarget === null)\
             ].join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__md)").unwrap().value,
        "null,0,false,false,false,false,0,0,0,0,true",
        "R24 MouseEvent 默认值（含 UIEvent 父链 view=null/detail=0）"
    );

    // ② MouseEvent 设定值：ctrlKey=true/screenX=40/detail=7/view=window（init dict 反映到实例）。
    sandbox
        .execute(
            "globalThis.__m2 = new MouseEvent('click', {ctrlKey:true, screenX:40, clientX:40, button:40, detail:7, view:window});\
             globalThis.__md2 = [\
               String(__m2.view === window), String(__m2.detail),\
               String(__m2.ctrlKey), String(__m2.screenX), String(__m2.clientX), String(__m2.button)\
             ].join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__md2)").unwrap().value,
        "true,7,true,40,40,40",
        "R24 MouseEvent 设定值（init dict 反映：view=window/detail=7/ctrlKey=true/screenX=40）"
    );

    // ③ KeyboardEvent（R24 改用工厂 extends UIEvent）：默认（key=''/code=''/location=0/repeat=false/ctrlKey=false/view=null）
    // + 父链 view/detail。
    sandbox
        .execute(
            "globalThis.__k = new KeyboardEvent('keydown');\
             globalThis.__kd = [String(__k.key), String(__k.code), String(__k.location), String(__k.repeat), String(__k.isComposing), String(__k.charCode), String(__k.keyCode), String(__k.which), String(__k.ctrlKey), String(__k.view), String(__k.detail)].join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__kd)").unwrap().value,
        ",,0,false,false,0,0,0,false,null,0",
        "R24 KeyboardEvent 默认（extends UIEvent：含 view=null/detail=0 父链 + 全属性）"
    );

    // ④ WheelEvent（extends MouseEvent extends UIEvent）三层父链：view/detail（UIEvent）+ ctrlKey（MouseEvent）+ delta（自身）。
    sandbox
        .execute(
            "globalThis.__w = new WheelEvent('wheel');\
             globalThis.__wd = [String(__w.view), String(__w.detail), String(__w.ctrlKey), String(__w.screenX), String(__w.deltaX), String(__w.deltaMode)].join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__wd)").unwrap().value,
        "null,0,false,0,0,0",
        "R24 WheelEvent 三层父链继承（UIEvent view/detail + MouseEvent ctrlKey/screenX + 自身 delta）"
    );
}

#[test]
fn test_event_cancel_bubble_mirror_r26() {
    // js-dom M4 R26/R29：Event.cancelBubble（spec `dom-event-cancelbubble`，stop propagation flag 的 legacy 公开别名）。
    // R26：① 初始 false；② initEvent 设 false（spec initialize 重置 dispatch flags）；③ stopPropagation/
    // stopImmediatePropagation 设 true。polyfill _makeEvent 加 cancelBubble（R26 普通 data 字段，stop 方法联动）。
    // R29：cancelBubble 改 defineProperty getter/setter，后端直接复用 stop propagation flag `_propagationStopped`
    //——setter 设 true→置 flag（等同 stopPropagation，dispatch bubble 循环读 flag 止上溯），设 false→no-op
    //（spec：flag 一旦设除非 initEvent 否则不可清）；getter 返 flag。覆盖 WPT Event-cancelBubble.html 全 8 test：
    // R26 4（初始/initEvent/stop/stopImmediate）+ R29 4（setter=false no-op / dispatch 后 flag 清 / setter dispatch 止上溯）。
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

    // ① 初始 false（createEvent 后）。
    sandbox
        .execute("globalThis.__e0 = document.createEvent('Event').cancelBubble;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__e0)").unwrap().value,
        "false",
        "R26 cancelBubble 初始 false（createEvent 后）"
    );

    // ② initEvent 设 false（即使之前 cancelBubble=true，initEvent 重置）。
    sandbox
        .execute(
            "globalThis.__e1 = document.createEvent('Event');\
             __e1.cancelBubble = true;\
             __e1.initEvent('foo', true, false);\
             globalThis.__cb1 = __e1.cancelBubble;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cb1)").unwrap().value,
        "false",
        "R26 initEvent 设 cancelBubble=false（spec initialize 重置 dispatch flags）"
    );

    // ③ stopPropagation 设 cancelBubble=true。
    sandbox
        .execute(
            "globalThis.__e2 = document.createEvent('Event');\
             __e2.stopPropagation();\
             globalThis.__cb2 = __e2.cancelBubble;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cb2)").unwrap().value,
        "true",
        "R26 stopPropagation 设 cancelBubble=true"
    );

    // ④ stopImmediatePropagation 设 cancelBubble=true。
    sandbox
        .execute(
            "globalThis.__e3 = document.createEvent('Event');\
             __e3.stopImmediatePropagation();\
             globalThis.__cb3 = __e3.cancelBubble;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cb3)").unwrap().value,
        "true",
        "R26 stopImmediatePropagation 设 cancelBubble=true"
    );

    // ── R29：cancelBubble setter dispatch 副作用（spec `dom-event-cancelbubble` setter）──

    // ⑤ cancelBubble=false 为 no-op：stopPropagation 置 flag 后，设 false 不清 flag（getter 仍 true）。
    // spec：stop propagation flag 一旦设除非 initEvent 否则不可清。WPT "Event.cancelBubble=false must have no effect"。
    sandbox
        .execute(
            "globalThis.__e4 = document.createEvent('Event');\
             __e4.stopPropagation();\
             __e4.cancelBubble = false;\
             globalThis.__cb4 = __e4.cancelBubble;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cb4)").unwrap().value,
        "true",
        "R29 cancelBubble=false 设值 no-op（flag 不可被 setter 清）"
    );

    // ⑥ cancelBubble=true setter 直接置 flag（不经 stopPropagation，getter 返 true）。
    sandbox
        .execute(
            "globalThis.__e5 = document.createEvent('Event');\
             __e5.cancelBubble = true;\
             globalThis.__cb5 = __e5.cancelBubble;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cb5)").unwrap().value,
        "true",
        "R29 cancelBubble=true setter 置 stop propagation flag"
    );

    // ⑦ dispatch 后 flag 清（spec concept-event-dispatch 步骤14 unset）→ cancelBubble=false。
    // 监听器内 stopPropagation 设 flag，dispatch finally 清 flag。WPT "cancelBubble must be false after dispatched"。
    sandbox
        .execute(
            "globalThis.__e6 = document.createEvent('Event');\
             __e6.initEvent('foobar', true, true);\
             document.body.addEventListener('foobar', function (e) { e.stopPropagation(); });\
             document.body.dispatchEvent(__e6);\
             globalThis.__cb6 = __e6.cancelBubble;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cb6)").unwrap().value,
        "false",
        "R29 dispatch 后 stop propagation flag 清（cancelBubble=false，spec dispatch 步骤14）"
    );
}

#[test]
fn test_event_listener_handle_event_object_r27() {
    // js-dom M4 R27：spec `EventListener` invoke——addEventListener 注册的 listener 若是**对象**（非函数），
    // dispatch 时 Get 其 handleEvent 属性再调用（this=对象本身）。WPT EventListener-handleEvent.html。
    // 覆盖：① 对象 listener handleEvent 被调 + this=对象 + evt.target 正确；② handleEvent 每次 dispatch 都 Get
    //（getter 每次 dispatch 触发）；③ 函数 listener 仍直接 call（this=currentTarget，不回归）。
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

    // ① 对象 listener：handleEvent 被调 + this=对象 + evt.type/target 正确（镜像 WPT "calls handleEvent"）。
    sandbox
        .execute(
            "globalThis.__tgt = document.createElement('div');\
             globalThis.__obj = { _this: null, _type: null, _target: null };\
             __obj.handleEvent = function(evt) { this._this = (this === __obj); this._type = evt.type; this._target = (evt.target === __tgt); };\
             __tgt.addEventListener('foo', __obj);\
             __tgt.dispatchEvent(new Event('foo'));",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__obj._this)").unwrap().value,
        "true",
        "R27 对象 listener handleEvent 被调时 this=对象本身"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__obj._type)").unwrap().value,
        "foo",
        "R27 对象 listener handleEvent 收到正确 evt.type"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__obj._target)").unwrap().value,
        "true",
        "R27 对象 listener handleEvent 收到 evt.target=target"
    );

    // ② handleEvent 每次 dispatch 都 Get（getter 每次派发触发，WPT "performs Get every time"）。
    sandbox
        .execute(
            "globalThis.__getCount = 0;\
             globalThis.__tgt2 = document.createElement('div');\
             __tgt2.addEventListener('bar', { get handleEvent() { globalThis.__getCount++; return function(){}; } });\
             __tgt2.dispatchEvent(new Event('bar'));\
             __tgt2.dispatchEvent(new Event('bar'));",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__getCount)").unwrap().value,
        "2",
        "R27 handleEvent 每次 dispatch 都 Get（2 次派发 → getter 触发 2 次）"
    );

    // ③ 函数 listener 不回归：直接 call，this=currentTarget（target）。
    sandbox
        .execute(
            "globalThis.__fnThis = null;\
             globalThis.__tgt3 = document.createElement('div');\
             __tgt3.addEventListener('baz', function(evt) { globalThis.__fnThis = (this === __tgt3); });\
             __tgt3.dispatchEvent(new Event('baz'));",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__fnThis)").unwrap().value,
        "true",
        "R27 函数 listener 不回归：this=currentTarget（target）"
    );
}

#[test]
fn test_event_return_value_mirror_r28() {
    // js-dom M4 R28：Event.returnValue（spec `dom-event-returnvalue`，legacy = !canceled flag）。
    // WPT Event-returnValue.html：① 初始 true；② preventDefault 仅 cancelable 时设 false；③ returnValue=false
    // 仅 cancelable 时触发 prevent；④ initEvent 重置（true）；⑤ returnValue=true 已 canceled 后 no-op。
    // _makeEvent 用 defineProperty（getter 返 !_defaultPrevented，setter false+cancelable 触发 prevent）。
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

    // ① 初始 true。
    sandbox.execute("globalThis.__rv0 = new Event('foo').returnValue;").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rv0)").unwrap().value,
        "true",
        "R28 returnValue 初始 true"
    );

    // ② preventDefault(cancelable=false) 不改 returnValue（仍 true）。
    sandbox
        .execute(
            "globalThis.__e1 = new Event('foo', {cancelable:false});\
             __e1.preventDefault();\
             globalThis.__rv1 = __e1.returnValue;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rv1)").unwrap().value,
        "true",
        "R28 preventDefault(cancelable=false) 不改 returnValue（仍 true）"
    );

    // ③ preventDefault(cancelable=true) 设 returnValue=false。
    sandbox
        .execute(
            "globalThis.__e2 = new Event('foo', {cancelable:true});\
             __e2.preventDefault();\
             globalThis.__rv2 = __e2.returnValue;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rv2)").unwrap().value,
        "false",
        "R28 preventDefault(cancelable=true) 设 returnValue=false"
    );

    // ④ returnValue=false(cancelable=true) 触发 prevent（defaultPrevented=true）。
    sandbox
        .execute(
            "globalThis.__e3 = new Event('foo', {cancelable:true});\
             __e3.returnValue = false;\
             globalThis.__rv3 = __e3.returnValue;\
             globalThis.__dp3 = __e3.defaultPrevented;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rv3)").unwrap().value,
        "false",
        "R28 returnValue=false(cancelable=true) → returnValue=false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__dp3)").unwrap().value,
        "true",
        "R28 returnValue=false(cancelable=true) 触发 prevent（defaultPrevented=true）"
    );

    // ⑤ returnValue=false(cancelable=false) no-op（仍 true，未 prevent）。
    sandbox
        .execute(
            "globalThis.__e4 = new Event('foo', {cancelable:false});\
             __e4.returnValue = false;\
             globalThis.__rv4 = __e4.returnValue;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rv4)").unwrap().value,
        "true",
        "R28 returnValue=false(cancelable=false) no-op（仍 true）"
    );

    // ⑥ initEvent 重置 returnValue=true（即使之前 prevent）。
    sandbox
        .execute(
            "globalThis.__e5 = document.createEvent('Event');\
             __e5.returnValue = false;\
             __e5.initEvent('foo', true, true);\
             globalThis.__rv5 = __e5.returnValue;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rv5)").unwrap().value,
        "true",
        "R28 initEvent 重置 returnValue=true"
    );

    // ⑦ returnValue=true 已 canceled 后 no-op（仍 false，defaultPrevented 保持）。
    sandbox
        .execute(
            "globalThis.__e6 = new Event('foo', {cancelable:true});\
             __e6.preventDefault();\
             __e6.returnValue = true;\
             globalThis.__rv6 = __e6.returnValue;\
             globalThis.__dp6 = __e6.defaultPrevented;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rv6)").unwrap().value,
        "false",
        "R28 returnValue=true 已 canceled 后 no-op（仍 false）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__dp6)").unwrap().value,
        "true",
        "R28 returnValue=true 已 canceled 后 defaultPrevented 保持 true"
    );
}

#[test]
fn test_create_document_type_r15() {
    // js-dom M4 R15：implementation.createDocumentType(qualifiedName, publicId, systemId)（spec
    // `dom-domimplementation-createdocumenttype`）——建 DocumentType 节点（nodeType 10）。此前返 null stub
    //（79 subtest "Cannot read null.name"）。R15 返 DocumentType：name=nodeName=qualifiedName、publicId、systemId、
    // nodeType 10、ownerDocument（主 document + detached doc 两路径）。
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

    // 主 document.implementation.createDocumentType：name/nodeName/publicId/systemId/nodeType/ownerDocument。
    sandbox
        .execute(
            "globalThis.__dt = document.implementation.createDocumentType('html', '', 'about:legacy-compat');\
             globalThis.__name = __dt.name;\
             globalThis.__nn = __dt.nodeName;\
             globalThis.__pid = __dt.publicId;\
             globalThis.__sid = __dt.systemId;\
             globalThis.__nt = __dt.nodeType;\
             globalThis.__od = __dt.ownerDocument === document;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__name)").unwrap().value, "html", "name=qualifiedName");
    assert_eq!(sandbox.execute("String(globalThis.__nn)").unwrap().value, "html", "nodeName=qualifiedName");
    assert_eq!(sandbox.execute("String(globalThis.__pid)").unwrap().value, "", "publicId");
    assert_eq!(sandbox.execute("String(globalThis.__sid)").unwrap().value, "about:legacy-compat", "systemId");
    assert_eq!(sandbox.execute("String(globalThis.__nt)").unwrap().value, "10", "nodeType=10 (DOCUMENT_TYPE_NODE)");
    assert_eq!(sandbox.execute("String(globalThis.__od)").unwrap().value, "true", "ownerDocument === document");

    // 三空参：name='' 仍合法（spec createDocumentType 不校验）。
    sandbox
        .execute(
            "globalThis.__e = document.implementation.createDocumentType('', '', '');\
             globalThis.__eName = __e.name;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__eName)").unwrap().value, "", "空 qualifiedName name=''");

    // detached doc（createHTMLDocument）的 implementation.createDocumentType：ownerDocument 指向 detached doc。
    sandbox
        .execute(
            "globalThis.__dd = document.implementation.createHTMLDocument('t');\
             globalThis.__ddDt = __dd.implementation.createDocumentType('x', 'p', 's');\
             globalThis.__ddOd = __ddDt.ownerDocument === __dd;\
             globalThis.__ddName = __ddDt.name;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__ddOd)").unwrap().value, "true", "detached doc doctype.ownerDocument === detached doc");
    assert_eq!(sandbox.execute("String(globalThis.__ddName)").unwrap().value, "x", "detached doc doctype.name");
}



// pointerlock-compat M3 s2（2026-10-19）：位移流 shim 面——`__zw_pointer_move` 第 5/6
// 参透传 mousemove movementX/Y（Pointer Lock spec #dom-mouseevent-movementx——自上一
// mouse 事件的 screen 差，不限锁定态）；合成 screenX/Y = clientX/Y（无宿主窗口几何时
// 视口即 screen 基准，movementX_Y_basic 逐步断言依赖）。pointermove 走 PointerEvent
// 分支不消费位移（s2 消费面 = MouseEvent——RFC §6.3 mouse 分支最小实现）。
#[test]
fn test_pointer_move_movement_stream_s2() {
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
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
        .execute(
            "globalThis.__mv = [];\
             document.addEventListener('mousemove', function (e) {\
               globalThis.__mv.push(e.movementX + ',' + e.movementY + ',' + e.screenX + ',' + e.screenY + ',' + e.clientX);\
             });",
        )
        .unwrap();
    sandbox.execute(&script_pointer_move("html", 100.0, 50.0, 7, -3)).unwrap();
    sandbox.execute(&script_pointer_move("html", 90.0, 80.0, -10, 30)).unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__mv.join('|')").unwrap().value,
        "7,-3,100,50,100|-10,30,90,80,90",
        "mousemove 位移流透传 + 合成 screenX/Y=clientX/Y"
    );
}
