#[test]
fn test_url_setters_r2780() {
    // R2780：URL 组件 setter + 双向 searchParams 同步（host callback __zw_set_url_part → url crate setters）。
    // 注册 __zw_parse_url + __zw_set_url_part 两回调（复用 production 纯函数）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.register_callback(
        "__zw_parse_url",
        Box::new(|args: &[String]| -> String {
            let input = args.first().map(String::as_str).unwrap_or("");
            let base = args.get(1).map(String::as_str);
            parse_url_to_json(input, base)
        }),
    );
    sandbox.register_callback(
        "__zw_set_url_part",
        Box::new(|args: &[String]| -> String {
            let prev = args.first().map(String::as_str).unwrap_or("");
            let part = args.get(1).map(String::as_str).unwrap_or("");
            let value = args.get(2).map(String::as_str).unwrap_or("");
            set_url_part(prev, part, value)
        }),
    );
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // pathname setter（SPA 路由高频）。
    assert_eq!(
        sandbox
            .execute("var u = new URL('https://example.com/old'); u.pathname = '/new/path'; u.pathname + '|' + u.href")
            .unwrap()
            .value,
        "/new/path|https://example.com/new/path"
    );
    // hash setter（SPA 路由）。
    assert_eq!(
        sandbox
            .execute("var u = new URL('https://example.com/p'); u.hash = '#section'; u.hash + '|' + u.href")
            .unwrap()
            .value,
        "#section|https://example.com/p#section"
    );
    // protocol setter（http→https）。
    assert_eq!(
        sandbox
            .execute("var u = new URL('http://example.com/p'); u.protocol = 'https:'; u.protocol + '|' + u.href")
            .unwrap()
            .value,
        "https:|https://example.com/p"
    );
    // hostname setter + host 联动（_load 全字段重载）。
    assert_eq!(
        sandbox
            .execute("var u = new URL('https://old.example.com/p'); u.hostname = 'new.example.com'; u.hostname + '|' + u.host")
            .unwrap()
            .value,
        "new.example.com|new.example.com"
    );
    // port setter（非默认）+ host/href 联动。
    assert_eq!(
        sandbox
            .execute("var u = new URL('https://example.com/p'); u.port = '8443'; u.port + '|' + u.host + '|' + u.href")
            .unwrap()
            .value,
        "8443|example.com:8443|https://example.com:8443/p"
    );
    // search setter → searchParams 同步（search→params 方向）。
    assert_eq!(
        sandbox
            .execute("var u = new URL('https://example.com/p?a=1'); u.search = '?x=9&y=8'; u.searchParams.get('x') + '|' + u.searchParams.get('y')")
            .unwrap()
            .value,
        "9|8"
    );
    // searchParams append → search/href 同步（params→search 方向，无递归）。
    assert_eq!(
        sandbox
            .execute(
                "var u = new URL('https://example.com/p'); u.searchParams.append('k', 'v'); u.search + '|' + u.href"
            )
            .unwrap()
            .value,
        "?k=v|https://example.com/p?k=v"
    );
    // searchParams 多次 set → search 反映最后值 + 无递归（多次 mutate 不爆栈）。
    assert_eq!(
        sandbox
            .execute(
                "var u = new URL('https://example.com/p'); u.searchParams.set('a','1'); u.searchParams.set('b','2'); u.searchParams.set('a','9'); u.searchParams.get('a') + '|' + u.search"
            )
            .unwrap()
            .value,
        "9|?a=9&b=2"
    );
    // searchParams delete → search 更新。
    assert_eq!(
        sandbox
            .execute("var u = new URL('https://example.com/p?a=1&b=2'); u.searchParams.delete('a'); u.search")
            .unwrap()
            .value,
        "?b=2"
    );
    // href setter（整体替换）+ searchParams 同步。
    assert_eq!(
        sandbox
            .execute("var u = new URL('https://example.com/old'); u.href = 'http://other.test/x?z=5#w'; u.host + '|' + u.pathname + '|' + u.searchParams.get('z') + '|' + u.hash")
            .unwrap()
            .value,
        "other.test|/x|5|#w"
    );
    // 无效 href setter 抛 TypeError（Url::parse 失败，spec 一致）。
    assert_eq!(
        sandbox
            .execute("var u = new URL('https://example.com/'); try { u.href = 'not a valid url'; 'no-throw'; } catch (e) { e.name; }")
            .unwrap()
            .value,
        "TypeError"
    );
    // searchParams 稳定实例（多次访问同对象，spec 一致）。
    assert_eq!(
        sandbox
            .execute("var u = new URL('https://example.com/p'); u.searchParams === u.searchParams")
            .unwrap()
            .value,
        "true"
    );
}

#[test]
fn test_set_url_part_rust_r2780() {
    // R2780：set_url_part 纯函数单测（直调，验 url crate setter 正确性 + 非法 scheme 返空串不 panic）。
    use super::*;
    // pathname setter。
    let r = set_url_part("https://example.com/old", "pathname", "/new/path");
    assert!(r.contains("\"pathname\":\"/new/path\""), "pathname setter: {r}");
    assert!(
        r.contains("\"href\":\"https://example.com/new/path\""),
        "href after pathname: {r}"
    );
    // search setter。
    let r = set_url_part("https://example.com/p", "search", "?a=1&b=2");
    assert!(r.contains("\"search\":\"?a=1&b=2\""), "search setter: {r}");
    // hash 清除（空串）。
    let r = set_url_part("https://example.com/p#sec", "hash", "");
    assert!(r.contains("\"hash\":\"\""), "hash clear: {r}");
    // port setter。
    let r = set_url_part("https://example.com/p", "port", "8443");
    assert!(r.contains("\"port\":\"8443\""), "port setter: {r}");
    // href setter（整体替换）。
    let r = set_url_part("https://example.com/old", "href", "http://other.test/x?q=1");
    assert!(r.contains("\"host\":\"other.test\""), "href replace host: {r}");
    // 非法 scheme → **无操作**（net-api M3 收尾：URL spec scheme setter 失败即 return
    // ——URL 不变也不抛；WPT url-setters-stripping leading-U+0000 面同判）。
    let r = set_url_part("https://example.com/p", "protocol", "ht!tp");
    assert!(
        r.contains("\"protocol\":\"https:\"") && r.contains("\"href\":\"https://example.com/p\""),
        "protocol setter failure no-op: {r}"
    );
    // 非法 href 返空串。
    assert_eq!(set_url_part("https://example.com/p", "href", "not a url"), "");
    // 未知 part 不改 URL（返回原序列化）。
    let r = set_url_part("https://example.com/p", "unknownpart", "x");
    assert!(
        r.contains("\"href\":\"https://example.com/p\""),
        "unknown part noop: {r}"
    );
}

#[test]
fn test_match_media_r2781() {
    // R2781：window.matchMedia（host callback __zw_match_media → zero_css_parser::media_query）。
    // 响应式设计 / viewport 查询高频（shim 曾缺失）。viewport 默认 1280x800（shim innerWidth/innerHeight）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.register_callback(
        "__zw_match_media",
        Box::new(|args: &[String]| -> String {
            let query = args.first().map(String::as_str).unwrap_or("");
            let width = args.get(1).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
            let height = args.get(2).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
            match_media_to_json(query, width, height)
        }),
    );
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // (min-width: 768px) @1280 → true；(max-width: 500px) @1280 → false。
    assert_eq!(
        sandbox
            .execute("matchMedia('(min-width: 768px)').matches + '|' + matchMedia('(max-width: 500px)').matches")
            .unwrap()
            .value,
        "true|false"
    );
    // media 字段返回 query 串。
    assert_eq!(
        sandbox.execute("matchMedia('(min-width: 768px)').media").unwrap().value,
        "(min-width: 768px)"
    );
    // orientation：landscape @1280x800 → true；portrait → false（is_portrait = h > w）。
    assert_eq!(
        sandbox
            .execute(
                "matchMedia('(orientation: landscape)').matches + '|' + matchMedia('(orientation: portrait)').matches"
            )
            .unwrap()
            .value,
        "true|false"
    );
    // prefers-color-scheme 默认 light：light → true；dark → false。
    assert_eq!(
        sandbox
            .execute("matchMedia('(prefers-color-scheme: light)').matches + '|' + matchMedia('(prefers-color-scheme: dark)').matches")
            .unwrap()
            .value,
        "true|false"
    );
    // 逗号分隔 query list（OR 语义）：任一 match → true。
    assert_eq!(
        sandbox
            .execute("matchMedia('(max-width: 1px), (min-width: 768px)').matches")
            .unwrap()
            .value,
        "true"
    );
    // viewport 覆盖：@500 → (min-width: 768px) → false。
    assert_eq!(
        sandbox
            .execute("globalThis.innerWidth = 500; matchMedia('(min-width: 768px)').matches")
            .unwrap()
            .value,
        "false"
    );
    // MediaQueryList extends EventTarget（R2779）+ legacy addListener/removeListener。
    assert_eq!(
        sandbox
            .execute(
                "var m = matchMedia('(min-width: 1px)');\
                 (m instanceof MediaQueryList) + '|' + (m instanceof EventTarget) + '|' +\
                 typeof m.addListener + '|' + typeof m.removeListener"
            )
            .unwrap()
            .value,
        "true|true|function|function"
    );
}

#[test]
fn test_match_media_change_event_r3255() {
    // R3255（CSSOM View §media-query-list）：resize 后 matches 翻转的 MediaQueryList 派 'change' 事件。
    // R2781 落地 matchMedia 但 change 不派发（documented 限制）；R3254 resize 钩子驱动 _zwFireMqlChanges。
    // 验证：① resize 跨断点 → change listener 触发；② matches 更新为新值；③ 事件带 media + matches；
    // ④ 未跨断点（matches 不变）不派 change；⑤ legacy addListener 亦触发。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.register_callback(
        "__zw_match_media",
        Box::new(|args: &[String]| -> String {
            let query = args.first().map(String::as_str).unwrap_or("");
            let width = args.get(1).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
            let height = args.get(2).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
            match_media_to_json(query, width, height)
        }),
    );
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // ① 初始 @1280：(min-width: 768px) matches=true。注册 change listener + 记录事件 media|matches。
    sandbox
        .execute(
            "globalThis.__chg = 'none|none';\
             var mql = matchMedia('(min-width: 768px)');\
             mql.addEventListener('change', function(e){ globalThis.__chg = e.media + '|' + (mql.matches ? 'true' : 'false'); });\
             globalThis.__mqlMatchesBefore = mql.matches;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__mqlMatchesBefore").unwrap().value, "true", "@1280 (min-width:768px) matches=true");

    // ② __zw_user_resize(500, 400) → 跨断点（< 768）→ matches 翻转 false → 派 change。
    sandbox.execute("__zw_user_resize(500, 400);").unwrap();
    assert_eq!(sandbox.execute("globalThis.__chg").unwrap().value, "(min-width: 768px)|false", "resize 跨断点 → change 派发，media + matches（新值 false）");

    // ③ 再次 resize(400, 300)（仍 < 768，matches 不变）→ 不派 change（__chg 保持上次值）。
    sandbox.execute("__zw_user_resize(400, 300);").unwrap();
    assert_eq!(sandbox.execute("globalThis.__chg").unwrap().value, "(min-width: 768px)|false", "未跨断点（matches 不变）不派 change");

    // ④ resize(1024, 768)（回到 ≥ 768）→ matches 翻转 true → 再派 change。
    sandbox.execute("__zw_user_resize(1024, 768);").unwrap();
    assert_eq!(sandbox.execute("globalThis.__chg").unwrap().value, "(min-width: 768px)|true", "resize 回跨断点 → matches=true → change 派发");

    // ⑤ legacy addListener（旧 API）亦触发 change——不同 MQL，注册后 resize 跨断点派发。
    sandbox
        .execute(
            "globalThis.__legacy = 0;\
             var m2 = matchMedia('(max-width: 600px)');\
             m2.addListener(function(){ globalThis.__legacy++; });\
             __zw_user_resize(300, 200);", // 600 以下 → (max-width:600px) matches 翻转 true → legacy change
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__legacy").unwrap().value, "1", "legacy addListener 亦触发 change（R3255）");
}

#[test]
fn test_console_host_bridge_r3256() {
    // R3256（Console Standard）：console.* 经 `__zw_console_log(level,msg)` 桥接宿主。旧实现全 no-op（page
    // console 输出丢失）。验证：① level 正确传递（log/warn/error）；② 多参数空格拼接 + 序列化（string/number/
    // object JSON）；③ typeof 守卫（未注册回调时 no-op，向后兼容）；④ count/group 等非输出类保持 no-op 不调回调。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    let captured: Arc<Mutex<Vec<(String, String, String)>>> = Arc::new(Mutex::new(vec![]));
    let cap = Arc::clone(&captured);
    sandbox.register_callback(
        "__zw_console_log",
        Box::new(move |args: &[String]| -> String {
            let level = args.first().cloned().unwrap_or_default();
            let msg = args.get(1).cloned().unwrap_or_default();
            let values = args.get(2).cloned().unwrap_or_default();
            cap.lock().unwrap().push((level, msg, values));
            String::new()
        }),
    );
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // ① ② 多参数 + 序列化：log('hello', 42, {a:1}) → level=log, msg="hello 42 {\"a\":1}"。
    sandbox
        .execute("console.log('hello', 42, { a: 1 }); console.warn('careful'); console.error('broken');")
        .unwrap();
    let got = captured.lock().unwrap().clone();
    assert_eq!(got.len(), 3, "三次 console 调用各触发一次回调");
    assert_eq!(got[0].0, "log", "level=log");
    assert_eq!(got[0].1, "hello 42 {\"a\":1}", "多参数空格拼接 + object JSON 序列化");
    assert_eq!(got[1].0, "warn", "level=warn");
    assert_eq!(got[1].1, "careful");
    assert_eq!(got[2].0, "error", "level=error");
    assert_eq!(got[2].1, "broken");

    // ③ console-compat M2 切片 1（count/time 状态语义，console.spec §1.2/§1.4）：
    // count 走 count map 记账并输出 "label: N"（level=count）；time 首建仅记时不输出；
    // group 派发（level=group）。旧口径「count/group/time 非 output 类全 no-op」由
    // WPT console-label-conversion（label ToString 转换可观测）+ count-logging
    // （"default: 1..N" 输出面）作废。timeLog/timeEnd/告警面（missing-label warn）
    // 由 WPT BiDi 通道解封后随通道切片补钉。
    let before = captured.lock().unwrap().len();
    sandbox
        .execute("console.count('x'); console.count('x'); console.time('t'); console.group('g');")
        .unwrap();
    let got = captured.lock().unwrap().clone();
    assert_eq!(got.len() - before, 3, "count×2（输出）+ time（无输出）+ group（输出）→ 3 条回调");
    assert_eq!(got[before].0, "count", "count 派发 level=count");
    assert_eq!(got[before].1, "x: 1", "count 记账首值 1");
    assert_eq!(got[before + 1].1, "x: 2", "count 同 label 递增");
    assert_eq!(got[before + 2].0, "group", "group 派发 level=group");
    // label ToString 转换（WebIDL optional DOMString）：undefined/缺参 → "default"；
    // 转换异常（toString 抛）原样再抛——console-label-conversion 10 子测试口径。
    let before = captured.lock().unwrap().len();
    sandbox
        .execute(
            "globalThis.__thrown = 0;\
             try { console.count({ toString() { throw new RangeError('conv'); } }); }\
             catch (e) { globalThis.__thrown = (e instanceof RangeError) ? 1 : -1; }\
             console.count(undefined); console.countReset(); console.count(undefined);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__thrown").unwrap().value, "1", "label.toString() 异常向外传播");
    let got = captured.lock().unwrap().clone();
    assert_eq!(got.len() - before, 2, "异常案不计账不输出；countReset 存在 label 静默重置");
    assert_eq!(got[before].1, "default: 1", "undefined → 'default'");
    assert_eq!(got[before + 1].1, "default: 1", "countReset 后重新从 1 计数");

    // ④ t8h（console 桥 Error 保真）：Error 实例经 `_zwSerializeConsoleValue` 展开为
    // {name,message,stack} 平面（JSON round-trip 对 Error 产出 '{}'，宿主面全盲——
    // bilibili hydration 爆发 60+ 条 `[object Object]` 的根因）。钉三键在 valuesJson。
    let before = captured.lock().unwrap().len();
    sandbox.execute("console.error(new TypeError('boom at x'))").unwrap();
    let got = captured.lock().unwrap().clone();
    let (_, _, values) = &got[before];
    assert!(
        values.contains(r#""name":"TypeError""#) && values.contains(r#""message":"boom at x""#),
        "Error 展开保真：valuesJson 含 name+message（旧值为空对象），got: {values}"
    );
    assert!(
        values.contains(r#""stack":"TypeError: boom at x"#),
        "stack 首行含 name: message（V8 stack 语义），got: {values}"
    );

    // ⑤ 非 Error 的同形普通对象不误伤：{name,message,stack} 三键经 round-trip 照常，
    // shim 层不做 error 判别（headless 侧识别后才附 subtype——见 apps/browser 测试）。
    //（本测试所有 lock 均为 `lock().clone()` 立即释放——MutexGuard 若借用穿过 assert!
    // format_args 存活到后续步骤，再 lock 即 futex 死锁，见 docs/learnings/bugs 该条。）
    let before = captured.lock().unwrap().len();
    sandbox
        .execute("console.log({ name: 'plain', message: 'm', stack: 's' })")
        .unwrap();
    let got = captured.lock().unwrap().clone();
    let (_, _, values) = &got[before];
    assert_eq!(
        values,
        r#"[{"name":"plain","message":"m","stack":"s"}]"#,
        "普通对象三键 round-trip 原样（JSON 键序稳定）"
    );

    // ⑥ 审查 B-1 钉：revoked Proxy 传给 console——instanceof 触发 [[GetPrototypeOf]] 抛
    // TypeError，守卫（try 包 instanceof）后不向页面抛异常、不炸桥，走 round-trip 回退。
    // （console 序列化 best-effort 不变量：任何入参形态下 console.* 不打断页面脚本。）
    sandbox
        .execute(
            "var __rv = Proxy.revocable({}, {}); __rv.revoke();\
             globalThis.__noThrow = 'set';\
             console.error(__rv.proxy);\
             globalThis.__after = 'reached';",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__noThrow + '|' + globalThis.__after").unwrap().value,
        "set|reached",
        "revoked Proxy 经 console.error 不向页面抛异常、后续脚本继续"
    );
    let got = captured.lock().unwrap().clone();
    let (_, _, values) = &got[got.len() - 1];
    assert!(
        !values.contains(r#""name":"TypeError","#),
        "revoked Proxy 非真实 Error，不产出展开三键（回退序列化），got: {values}"
    );

    // ⑦ M2 切片 2 Formatter（console.spec §2.2）：%s String 转换 / %d %i parseInt /
    // %f parseFloat / %o 原样透传 / %c 消费不产出 / 未知占位缺参字面保留。Symbol 入
    // %d/%i/%f → NaN（spec 特例——parseInt(Symbol) 本会抛 TypeError）。
    let before = captured.lock().unwrap().len();
    sandbox
        .execute(
            "console.log('n=%d f=%f s=%s', 42, 1.5, 'x');\
             console.log('i=%i o=%O c=%c', '7', { a: 1 }, 'red', 'tail');\
             console.log('sym %d %s', Symbol('q'), 'ok');\
             console.log('keep 100%% %d missing', 9);",
        )
        .unwrap();
    let got = captured.lock().unwrap().clone();
    assert_eq!(got[before].1, "n=42 f=1.5 s=x", "%d/%f/%s 数值与字符串转换");
    assert_eq!(
        got[before + 1].1, "i=7 o={\"a\":1} c= tail",
        "%i 整数化；%O 对象 JSON 形态；%c 消费不产出；余参后置空格拼接"
    );
    assert_eq!(got[before + 2].1, "sym NaN ok", "Symbol 入 %d → NaN（spec 特例，parseInt 本会抛）");
    assert_eq!(got[before + 3].1, "keep 100% 9 missing", "%% 转义 + 占位符消耗后字面保留");
    // valuesJson（CDP S11 面）保持**未格式化**原参——args[0] 即占位符原文。
    assert_eq!(got[before].2, r#"["n=%d f=%f s=%s",42,1.5,"x"]"#, "valuesJson 未格式化原参");

    // ⑧ M2 切片 2 BiDi log.entryAdded 页内捕获通道：stub 经
    // `globalThis.__zwConsoleBidiListeners` 注册，`_zwConsoleEmit` 派发
    // {type:"console", method, text, args}——text 为格式化后单行，args 为未格式化
    // value-only remoteObject 列表（arg[0] type/value 保真；listener 异常不外溢）。
    sandbox
        .execute(
            "globalThis.__zwBidi = []; \
             globalThis.__zwConsoleBidiListeners.push(function (e) { globalThis.__zwBidi.push(e); throw new Error('listener boom'); });\
             console.count('k'); console.log('%d', 42);",
        )
        .unwrap();
    let count = sandbox
        .execute("globalThis.__zwBidi.length")
        .unwrap()
        .value;
    assert_eq!(count, "2", "每条 console 输出派发一个 BiDi 条目（listener 抛错不中断派发）");
    assert_eq!(
        sandbox
            .execute(
                "var e0 = globalThis.__zwBidi[0]; \
                 [e0.type, e0.method, e0.text, e0.args.length, e0.args[0].type, e0.args[0].value].join('|')"
            )
            .unwrap()
            .value,
        "console|count|k: 1|1|string|k: 1",
        "BiDi 条目形态：type/method/text/args——count 的 Logger 参数即 spec concat 单串"
    );
    assert_eq!(
        sandbox
            .execute(
                "var e1 = globalThis.__zwBidi[1]; \
                 [e1.method, e1.text, e1.args[0].value, e1.args[1].type + ':' + e1.args[1].value].join('|')"
            )
            .unwrap()
            .value,
        "log|42|%d|number:42",
        "BiDi text 已格式化 / args 未格式化原参（remoteObject 形态）"
    );

    // ⑦ 审查 B-3 钉：无自有 stack/message 的 Error 子类实例（Object.create(Error.prototype)）
    // ——`== null` 守卫下 stack/message 序列化为空串（非 "undefined" 假栈），headless 侧
    // 据空串走 `name: message` 首行回退。
    let before = captured.lock().unwrap().len();
    sandbox
        .execute("console.error(Object.create(Error.prototype))")
        .unwrap();
    let got = captured.lock().unwrap().clone();
    let (_, _, values) = &got[before];
    assert!(
        values.contains(r#""stack":""#) && values.contains(r#""message":""#),
        "无自有 stack/message → 空串（headless 走 name: message 回退），got: {values}"
    );
}

#[test]
fn test_message_channel_r2782() {
    // R2782：MessageChannel + MessagePort + MessageEvent（postMessage 双端口，纯 JS）。MessagePort extends
    // EventTarget（R2779）；postMessage 经 structuredClone（R2773）深拷贝 + queueMicrotask（R2774）异步派发
    // 'message' 事件（execute 末 microtask checkpoint，下 execute 可读）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // port1/port2 + instanceof MessagePort/EventTarget。
    assert_eq!(
        sandbox
            .execute(
                "var ch = new MessageChannel();\
                 typeof ch.port1 + '|' + typeof ch.port2 + '|' +\
                 (ch.port1 instanceof MessagePort) + '|' + (ch.port2 instanceof EventTarget)"
            )
            .unwrap()
            .value,
        "object|object|true|true"
    );
    // postMessage port1→port2：异步派发（execute 末 microtask），下 execute 可读 __got。
    sandbox
        .execute(
            "ch.port2.onmessage = function (e) { globalThis.__got = e.data.x + 1; };\
             ch.port1.postMessage({ x: 41 }); 'sent'",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__got").unwrap().value, "42");
    assert_eq!(
        sandbox
            .execute(
                "var transferred = new Uint8Array([1, 2, 3, 4]);\
                 ch.port1.postMessage('', [transferred.buffer]);\
                 String(transferred.byteLength)"
            )
            .unwrap()
            .value,
        "0",
        "ArrayBuffer transfer detaches the sender buffer"
    );
    // structuredClone 深拷贝：postMessage 时克隆，后续 mutate 原对象不影响收到的（R2773 验证）。
    sandbox
        .execute(
            "var orig = { v: 1 };\
             ch.port2.onmessage = function (e) { globalThis.__msgV = e.data.v; };\
             ch.port1.postMessage(orig); orig.v = 5; 'sent'",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__msgV").unwrap().value, "1");
    // 反向 port2→port1。
    sandbox
        .execute(
            "ch.port1.onmessage = function (e) { globalThis.__rev = e.data; };\
             ch.port2.postMessage('hello'); 'sent'",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__rev").unwrap().value, "hello");
    // MessageEvent 字段：instanceof MessageEvent & Event + type=message + source=null。
    sandbox
        .execute(
            "ch.port2.onmessage = function (e) {\
                 globalThis.__mev = (e instanceof MessageEvent) + '|' + (e instanceof Event) + '|' + e.type + '|' + (e.source === null);\
             }; ch.port1.postMessage('x'); 'sent'"
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__mev").unwrap().value,
        "true|true|message|true"
    );
    // close() 停止派发：postMessage on closed port no-op。
    sandbox
        .execute(
            "var c = new MessageChannel(); globalThis.__cl = 'none';\
             c.port2.onmessage = function () { globalThis.__cl = 'got'; };\
             c.port1.close(); c.port1.postMessage('z'); 'sent'",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__cl").unwrap().value, "none");
}

#[test]
fn test_broadcast_channel_r2783() {
    // R2783：BroadcastChannel（同源广播，纯 JS）。extends EventTarget R2779；postMessage 经
    // structuredClone R2773 + queueMicrotask R2782 异步派发到所有同名其他实例（sender 不收自己）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // typeof + name + instanceof BroadcastChannel/EventTarget。
    assert_eq!(
        sandbox
            .execute(
                "var bc = new BroadcastChannel('news');\
                 typeof BroadcastChannel + '|' + bc.name + '|' +\
                 (bc instanceof BroadcastChannel) + '|' + (bc instanceof EventTarget)"
            )
            .unwrap()
            .value,
        "function|news|true|true"
    );
    // 广播：a post → b & c 收，a 不收自己（sender skipped）。
    sandbox
        .execute(
            "var a = new BroadcastChannel('ch'); var b = new BroadcastChannel('ch'); var c = new BroadcastChannel('ch');\
             globalThis.__got = '';\
             a.onmessage = function () { globalThis.__got += 'a'; };\
             b.onmessage = function (e) { globalThis.__got += 'b:' + e.data + ';'; };\
             c.onmessage = function (e) { globalThis.__got += 'c:' + e.data + ';'; };\
             a.postMessage('hi'); 'sent'"
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__got").unwrap().value, "b:hi;c:hi;");
    // structuredClone 深拷贝：postMessage 时克隆，后续 mutate 原对象不影响收到的。
    sandbox
        .execute(
            "var msg = { v: 1 }; globalThis.__mv = -1;\
             b.onmessage = function (e) { globalThis.__mv = e.data.v; };\
             a.postMessage(msg); msg.v = 99; 'sent'",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__mv").unwrap().value, "1");
    // 不同 name 无串扰：a（ch）post 不触达 x（other）。
    sandbox
        .execute(
            "var x = new BroadcastChannel('other'); globalThis.__cross = 'none';\
             x.onmessage = function () { globalThis.__cross = 'got'; };\
             a.postMessage('to-ch'); 'sent'",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__cross").unwrap().value, "none");
    // close() → 移出注册表，不再收（仅 c 收，b 已 close）。
    sandbox
        .execute(
            "globalThis.__cl = ''; b.close();\
             c.onmessage = function () { globalThis.__cl += 'c'; };\
             a.postMessage('after'); 'sent'",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__cl").unwrap().value, "c");
}

#[test]
fn test_location_read_spec_r2784() {
    // R2784：location 读侧 spec 化（_parseLocation → new URL R2778，spec-correct）。注册
    // __zw_get_page_url（返测试 URL）+ __zw_parse_url（使 new URL 路径激活）。验默认端口归一等精度提升。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    // https 默认端口 443 → 归一省略（旧 regex 会保留 :443，spec 改进）。
    sandbox.register_callback(
        "__zw_get_page_url",
        Box::new(|_args: &[String]| "https://example.com:443/path?q=1#sec".to_string()),
    );
    sandbox.register_callback(
        "__zw_parse_url",
        Box::new(|args: &[String]| -> String {
            let input = args.first().map(String::as_str).unwrap_or("");
            let base = args.get(1).map(String::as_str);
            parse_url_to_json(input, base)
        }),
    );
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 默认端口 443 归一省略（host=example.com 非 example.com:443）+ 全组件 spec-correct。
    assert_eq!(
        sandbox
            .execute(
                "location.protocol + '|' + location.hostname + '|' + location.host + '|' +\
                 location.pathname + '|' + location.search + '|' + location.hash + '|' +\
                 location.origin + '|' + location.href"
            )
            .unwrap()
            .value,
        "https:|example.com|example.com|/path|?q=1|#sec|https://example.com|https://example.com/path?q=1#sec"
    );
    // toString === href。
    assert_eq!(
        sandbox.execute("location.toString()").unwrap().value,
        "https://example.com/path?q=1#sec"
    );
}

#[test]
fn test_css_escape_supports_r2785() {
    // R2785：CSS namespace（escape 选择器转义 + supports 特性检测）。escape 纯 JS（chromium oracle
    // 锚定）；supports 委托 host __zw_css_supports（known-property gate + apply）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.register_callback(
        "__zw_css_supports",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str);
            if css_supports(prop, value) {
                "1".into()
            } else {
                "0".into()
            }
        }),
    );
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // CSS.escape（chromium oracle 锚定：特殊符 \char / 首数字 \hex+space / -a 直留 / 空串不抛）。
    assert_eq!(sandbox.execute("CSS.escape('a.b#c')").unwrap().value, "a\\.b\\#c");
    assert_eq!(sandbox.execute("CSS.escape('foo bar')").unwrap().value, "foo\\ bar");
    assert_eq!(sandbox.execute("CSS.escape('1abc')").unwrap().value, "\\31 abc");
    assert_eq!(sandbox.execute("CSS.escape('-a')").unwrap().value, "-a");
    assert_eq!(sandbox.execute("CSS.escape('')").unwrap().value, "");
    // CSS.supports 两参：已知属性+合法值 true；非法值/未知属性 false。
    assert_eq!(
        sandbox
            .execute("CSS.supports('display','grid') + '|' + CSS.supports('color','red')")
            .unwrap()
            .value,
        "true|true"
    );
    assert_eq!(
        sandbox
            .execute("CSS.supports('display','bogusxyz') + '|' + CSS.supports('fakeprop','x')")
            .unwrap()
            .value,
        "false|false"
    );
    // 独立变换三属性走 known_properties + apply 链（g12 批：registry 缺项使
    // `CSS.supports('scale', …)` 短路 false——computed-testcommon 前置门整页
    // 翻红，calc-infinity-nan-computed scale ∞ 组驱动）。
    assert_eq!(
        sandbox
            .execute(
                "CSS.supports('scale','2') + '|' + CSS.supports('rotate','45deg') + '|' + \
                 CSS.supports('translate','10px') + '|' + CSS.supports('scale','calc(infinity)')"
            )
            .unwrap()
            .value,
        "true|true|true|true"
    );
    // backdrop-filter 五站全在（apply/gCS/插值/写回/初始，R2762/R4272）但
    // known_properties 白名单缺串即 supports 短路假——filter-effects 语料
    // 以 `CSS.supports('backdrop-filter', …)` 前置门，整页翻红。
    assert_eq!(
        sandbox
            .execute("CSS.supports('backdrop-filter','blur(2px)') + '|' + CSS.supports('backdrop-filter','bogusxyz')")
            .unwrap()
            .value,
        "true|false"
    );
    // column-rule 简写：gCS 重组（computed_style.rs:805 R2755）与 cascade 展开
    // （shorthand expand_column_rule）本在，缺 apply 简写臂（decl_supported 的
    // apply oracle 对简写恒假）+ 白名单缺串 → multicol 语料 supports 门整组
    // 连坐（css-multicol parsing 列 rule 页实证）。
    assert_eq!(
        sandbox
            .execute(
                "CSS.supports('column-rule','medium solid currentcolor') + '|' + \
                 CSS.supports('column-rule','10px') + '|' + \
                 CSS.supports('column-rule','dotted') + '|' + \
                 CSS.supports('column-rule','bogusxyz') + '|' + \
                 CSS.supports('column-rule','red medium green')"
            )
            .unwrap()
            .value,
        "true|true|true|false|false"
    );
    // shape-margin / shape-image-threshold（css-shapes-1 刀）：同 backdrop 形
    // ——五站在而白名单缺串即 supports 短路假，shape-* 语料 `assert_true:
    // 'from'/'to' value should be supported` 前置门整页翻红。shape-margin 拒
    // auto 关键字（非 <length-percentage>）；threshold 非法值假。
    assert_eq!(
        sandbox
            .execute(
                "CSS.supports('shape-margin','10px') + '|' + \
                 CSS.supports('shape-margin','auto') + '|' + \
                 CSS.supports('shape-image-threshold','0.5') + '|' + \
                 CSS.supports('shape-image-threshold','80%') + '|' + \
                 CSS.supports('shape-image-threshold','bogusxyz')"
            )
            .unwrap()
            .value,
        "true|false|true|true|false"
    );
    // CSS.supports 单参：括号条件 / 声明 / not。
    assert_eq!(
        sandbox
            .execute("CSS.supports('(display: grid)') + '|' + CSS.supports('display: grid')")
            .unwrap()
            .value,
        "true|true"
    );
    assert_eq!(
        sandbox.execute("CSS.supports('not (display: grid)')").unwrap().value,
        "false"
    );
}

#[test]
fn test_css_supports_and_or_r2951() {
    // R2951：CSS.supports 单参 condition 经 css-parser parse_supports_condition 完整求值
    //（and/or/not/嵌套/selector）。R2785 的 eval_supports_condition 未实现 and/or（恒 false）——本切片修。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.register_callback(
        "__zw_css_supports",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str);
            if css_supports(prop, value) {
                "1".into()
            } else {
                "0".into()
            }
        }),
    );
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // and：两声明均支持 → true；一真一假 → false。
    assert_eq!(
        sandbox
            .execute("CSS.supports('(display: grid) and (display: flex)')")
            .unwrap()
            .value,
        "true",
        "and：两支持声明 → true"
    );
    assert_eq!(
        sandbox
            .execute("CSS.supports('(display: grid) and (fakeprop: x)')")
            .unwrap()
            .value,
        "false",
        "and：一支持一不支持 → false"
    );
    // or：任一支持 → true；均不支持 → false。
    assert_eq!(
        sandbox
            .execute("CSS.supports('(display: grid) or (fakeprop: x)')")
            .unwrap()
            .value,
        "true",
        "or：任一支持 → true"
    );
    assert_eq!(
        sandbox
            .execute("CSS.supports('(fake1: x) or (fake2: y)')")
            .unwrap()
            .value,
        "false",
        "or：均不支持 → false"
    );
    // not：支持声明取反 → false；不支持取反 → true。
    assert_eq!(
        sandbox.execute("CSS.supports('not (display: grid)')").unwrap().value,
        "false",
        "not：支持声明取反 → false"
    );
    assert_eq!(
        sandbox.execute("CSS.supports('not (fakeprop: x)')").unwrap().value,
        "true",
        "not：不支持取反 → true"
    );
    // 嵌套（多括号层）+ 组合。
    assert_eq!(
        sandbox.execute("CSS.supports('((display: grid))')").unwrap().value,
        "true",
        "嵌套括号 → true"
    );
    assert_eq!(
        sandbox
            .execute("CSS.supports('(display: grid) and ((color: red) or (fakeprop: x))')")
            .unwrap()
            .value,
        "true",
        "and + 嵌套 or（or 内一真）→ true"
    );
    // selector()（permissive true）+ 混用 and/or 拒绝（spec：同层不可混 and/or）。
    assert_eq!(
        sandbox.execute("CSS.supports('selector(.a > .b)')").unwrap().value,
        "true",
        "selector() → permissive true"
    );
    assert_eq!(
        sandbox
            .execute("CSS.supports('(display: grid) and (color: red) or (fakeprop: x)')")
            .unwrap()
            .value,
        "false",
        "同层混用 and/or → spec 非法 → false"
    );
}

#[test]
fn test_css_supports_calc_size_motion3() {
    // MOTION-3 Slice 1：CSS.supports calc-size()/interpolate-size 前置门
    //（css-values-5 §8 calc-size() + §interpolate-size）。支持性=解析层
    // 文法判定：尺寸槽不定形（sum 含 `size` 词元/keyword basis）判真
    //——apply oracle 对不定形 fail-closed 恒拒（used size 需 layout 期），
    // interpolation-testcommon 每 test 以 CSS.supports(prop, from/to)
    // 前置门，假阴性即 calc-size 插值页 support 断言整桶翻红。
    // <https://drafts.csswg.org/css-values-5/#calc-size>
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.register_callback(
        "__zw_css_supports",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str);
            if css_supports(prop, value) {
                "1".into()
            } else {
                "0".into()
            }
        }),
    );
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 不定形判真（此前 apply oracle fail-closed → false）。
    assert_eq!(
        sandbox
            .execute(
                "CSS.supports('height','calc-size(auto, size)') + '|' + \
                 CSS.supports('height','calc-size(50px, size)') + '|' + \
                 CSS.supports('width','calc-size(min-content, size * 2)') + '|' + \
                 CSS.supports('min-width','calc-size(calc-size(auto, size / 2), size * 2)')"
            )
            .unwrap()
            .value,
        "true|true|true|true",
        "calc-size 不定形（size 词元/keyword/nested basis）文法判真"
    );
    // definite 形既有真不漂移；invalid 形保持拒。
    assert_eq!(
        sandbox
            .execute(
                "CSS.supports('height','calc-size(any, 50px)') + '|' + \
                 CSS.supports('height','calc-size(0, 0px)') + '|' + \
                 CSS.supports('height','calc-size(any, size)') + '|' + \
                 CSS.supports('height','calc(12% + calc-size(auto, size))') + '|' + \
                 CSS.supports('margin-top','calc-size(auto, size)')"
            )
            .unwrap()
            .value,
        "true|false|false|false|false",
        "definite 真/裸数 basis 拒/any+size 词元拒/math 内嵌拒/非尺寸槽回落通用拒"
    );
    // interpolate-size：注册表外属性文法单点裁决（numeric-only | allow-keywords）。
    assert_eq!(
        sandbox
            .execute(
                "CSS.supports('interpolate-size','allow-keywords') + '|' + \
                 CSS.supports('interpolate-size','numeric-only') + '|' + \
                 CSS.supports('interpolate-size','auto') + '|' + \
                 CSS.supports('interpolate-size','var(--x)')"
            )
            .unwrap()
            .value,
        "true|true|false|true",
        "interpolate-size 写面文法同源：关键字域真/域外拒/var 放行"
    );
}

#[test]
fn test_document_cookie_r2786() {
    // R2786：document.cookie get/set（in-JS 存储，set-then-read 常见模式）。**已知限制**：不接真 cookie jar
    // / 无 origin 隔离 / 无 expiry（host-layer defer）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 初始空。
    assert_eq!(sandbox.execute("document.cookie").unwrap().value, "");
    // set 单 cookie（带属性，仅取 name=value）。
    sandbox
        .execute("document.cookie = 'theme=dark; Path=/; Max-Age=3600'")
        .unwrap();
    assert_eq!(sandbox.execute("document.cookie").unwrap().value, "theme=dark");
    // set 第二个 cookie → getter 串含两者。
    sandbox.execute("document.cookie = 'lang=en'").unwrap();
    assert!(sandbox.execute("document.cookie").unwrap().value.contains("theme=dark"));
    assert!(sandbox.execute("document.cookie").unwrap().value.contains("lang=en"));
    // 覆盖同名 cookie（name 唯一）。
    sandbox.execute("document.cookie = 'theme=light'").unwrap();
    assert_eq!(
        sandbox
            .execute("document.cookie.split('; ').sort().join('; ')")
            .unwrap()
            .value,
        "lang=en; theme=light"
    );
    // value 含 '='（split on 首 '='，value 保留后续 '='）。
    sandbox.execute("document.cookie = 'token=a=b=c'").unwrap();
    assert!(
        sandbox
            .execute("document.cookie")
            .unwrap()
            .value
            .contains("token=a=b=c")
    );
    // 刀ckjar（2026-12-23）：无 '=' 串 → nameless 形存储（bis §5.6 name-value 解析
    // ——name 空、value 取整段裁 WSP；读回仅 value 不带 '='，Chrome 同形；WPT
    // cookies name.html/value.html 判据面）。
    sandbox.execute("document.cookie = 'justtext'").unwrap();
    assert_eq!(
        sandbox
            .execute("document.cookie.split('; ').pop()")
            .unwrap()
            .value,
        "justtext",
        "nameless 读回仅 value 不带 '='"
    );
}

#[test]
fn test_text_encoder_decoder_utf8_r2771() {
    // R2771：TextEncoder（str→UTF-8 Uint8Array）+ TextDecoder（bytes→str）。纯 JS UTF-8
    //（BMP + astral 代理对）。fetch body / 字符串↔字节互转高频。encode 'ZeroWeb' = ASCII 7 字节，
    // 中文 = 3 字节/字，round-trip 保真。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // TextEncoder：encoding=utf-8；encode('ZeroWeb') = 7 ASCII 字节 [90,...,98]。
    assert_eq!(
        sandbox
            .execute(
                "var a = new TextEncoder().encode('ZeroWeb');\
                 new TextEncoder().encoding + '|' + a.length + '|' + a[0] + '|' + a[6]"
            )
            .unwrap()
            .value,
        "utf-8|7|90|98"
    );
    // 中文多字节：'中' = U+4E2D → 3 字节 UTF-8。
    assert_eq!(
        sandbox.execute("new TextEncoder().encode('中').length").unwrap().value,
        "3"
    );
    // TextDecoder：字面字节序列 → 字符串。
    assert_eq!(
        sandbox
            .execute("new TextDecoder().decode(new Uint8Array([0x5a,0x65,0x72,0x6f]))")
            .unwrap()
            .value,
        "Zero"
    );
    // Round-trip（ASCII + 中文混排）保真。
    assert_eq!(
        sandbox
            .execute(
                "var e = new TextEncoder(), d = new TextDecoder();\
                 d.decode(e.encode('ZeroWeb 中文'))"
            )
            .unwrap()
            .value,
        "ZeroWeb 中文"
    );
}

#[test]
fn test_text_decoder_utf8_fast_path_parity() {
    // utf-8 快路（perf-mem bilibili 装载轮，签名级归因 `decode` 4.0%≈109 ticks——
    // fetch 响应体逐字节状态机）：非 stream decode 走 ASCII 批量直组 / 多字节原生
    // escape+decodeURIComponent 解码；非 strict UTF-8 返 null 回落逐字节状态机。
    // 本钉测对齐快路与状态机语义：①ASCII；②多字节 BMP+astral（代理对拆分）；
    // ③非法序列 non-fatal（U+FFFD + 重处理续字节——快路 URIError 回落臂）；
    // ④截断尾序列 non-fatal（flush 补 U+FFFD）；⑤fatal throw；⑥stream 模式不走
    // 快路（跨 chunk 多字节驻留不受影响）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // ①ASCII 直组（快路主臂）。
    assert_eq!(
        sandbox
            .execute("new TextDecoder().decode(new Uint8Array([0x5a,0x65,0x72,0x6f,0x57,0x65,0x62]))")
            .unwrap()
            .value,
        "ZeroWeb"
    );
    // ②多字节 BMP（中文 E4 B8 AD）+ astral（U+1F600 = F0 9F 98 80，代理对拆分）。
    assert_eq!(
        sandbox
            .execute(
                "var d = new TextDecoder();\
                 var r1 = d.decode(new Uint8Array([0xe4,0xb8,0xad,0xe6,0x96,0x87]));\
                 var r2 = d.decode(new Uint8Array([0xf0,0x9f,0x98,0x80]));\
                 r1 + '|' + r2 + '|' + r2.length"
            )
            .unwrap()
            .value,
        "中文|😀|2"
    );
    // ③非法序列 non-fatal：0xFF 非法前导 → U+FFFD；0xC0 overlong 前导（0xC0 0xAF
    // = overlong '/'）→ 状态机逐位产 2 U+FFFD——快路 URIError 回落臂保语义。
    assert_eq!(
        sandbox
            .execute("new TextDecoder().decode(new Uint8Array([0x41,0xff,0x42]))")
            .unwrap()
            .value,
        "A\u{FFFD}B"
    );
    assert_eq!(
        sandbox
            .execute("new TextDecoder().decode(new Uint8Array([0xc0,0xaf]))")
            .unwrap()
            .value,
        "\u{FFFD}\u{FFFD}"
    );
    // ④截断尾序列 non-fatal：E4 B8（缺续字节）→ flush 补 1 U+FFFD。
    assert_eq!(
        sandbox
            .execute("new TextDecoder().decode(new Uint8Array([0xe4,0xb8]))")
            .unwrap()
            .value,
        "\u{FFFD}"
    );
    // ⑤fatal throw。
    assert_eq!(
        sandbox
            .execute(
                "try { new TextDecoder('utf-8', { fatal: true })\
                       .decode(new Uint8Array([0xff])); 'no-throw' } catch (e) { 'threw' }"
            )
            .unwrap()
            .value,
        "threw"
    );
    // ⑥stream 模式（快路旁路——跨 chunk 多字节驻留语义不变）。
    assert_eq!(
        sandbox
            .execute(
                "var d = new TextDecoder();\
                 var p1 = d.decode(new Uint8Array([0xe4, 0xb8]), { stream: true });\
                 var p2 = d.decode(new Uint8Array([0xad]), { stream: true });\
                 p1.length + '|' + p2"
            )
            .unwrap()
            .value,
        "0|中"
    );
    // ⑦大输入 parity（>8192 chunk 边界跨切，ASCII+多字节混排 bulk apply 面）。
    assert_eq!(
        sandbox
            .execute(
                "var bytes = new Uint8Array(20000);\
                 for (var i = 0; i < 20000; i++) bytes[i] = ((i % 97) === 0) ? 0xe4 : (0x20 + (i % 95));\
                 new TextDecoder().decode(bytes).length"
            )
            .unwrap()
            .value,
        "20000"
    );
}

#[test]
fn test_url_search_params_r2772() {
    // R2772：URLSearchParams（query 解析/序列化，location.search/fetch query 高频）。纯 JS。
    // 构造（string/?前缀/对象）+ get/getAll/has/set/append/delete + toString（space→+）+ 可迭代。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 构造 + get（`?` 前缀可省）。
    assert_eq!(
        sandbox
            .execute("new URLSearchParams('?a=1&b=2').get('a')")
            .unwrap()
            .value,
        "1"
    );
    assert_eq!(
        sandbox
            .execute("new URLSearchParams('a=1&b=2').get('b')")
            .unwrap()
            .value,
        "2"
    );
    // 缺键 get → null；getAll 多值。
    assert_eq!(
        sandbox
            .execute("String(new URLSearchParams('a=1').get('z'))")
            .unwrap()
            .value,
        "null"
    );
    assert_eq!(
        sandbox
            .execute("new URLSearchParams('a=1&a=2').getAll('a').join(',')")
            .unwrap()
            .value,
        "1,2"
    );
    // has / append / set / delete。
    assert_eq!(
        sandbox.execute("new URLSearchParams('a=1').has('a')").unwrap().value,
        "true"
    );
    sandbox
        .execute("globalThis.__p = new URLSearchParams('a=1&b=2'); __p.append('c', '3'); __p.set('a', '9'); __p.delete('b');")
        .unwrap();
    assert_eq!(sandbox.execute("__p.get('a')").unwrap().value, "9");
    assert_eq!(sandbox.execute("String(__p.has('b'))").unwrap().value, "false");
    assert_eq!(sandbox.execute("__p.get('c')").unwrap().value, "3");
    // toString（space→+，round-trip）。
    assert_eq!(
        sandbox
            .execute("new URLSearchParams('q=hello+world&n=42').toString()")
            .unwrap()
            .value,
        "q=hello+world&n=42"
    );
    // 对象构造。
    assert_eq!(
        sandbox
            .execute("new URLSearchParams({ x: '1', y: '2' }).toString()")
            .unwrap()
            .value,
        "x=1&y=2"
    );
    // 可迭代：for...of 收集键。
    assert_eq!(
        sandbox
            .execute("var ks = []; for (var kv of new URLSearchParams('a=1&b=2')) ks.push(kv[0]); ks.join(',')")
            .unwrap()
            .value,
        "a,b"
    );
}

#[test]
fn test_url_search_params_sequence_iterable_k162b() {
    // 刀162b：非数组可迭代对象＝sequence 形态（WebIDL 重载解析：callable @@iterator 先于
    // record 匹配，spec #es-sequence）——sequence-conversion.html「object with overridden
    // Symbol.iterator」案。断言：① 对象覆盖 @@iterator（getter 恰取一次）→ 逐 next 收集
    // 二元组；② 非二元组项 → TypeError；③ 纯对象字面量 record 形不变。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 可迭代对象（覆盖 @@iterator）→ 二元组收集；getter 恰取一次。
    sandbox
        .execute(
            "var cc = 0;\
             function* gf() { yield ['foo', 'bar']; yield ['baz', 'quux']; }\
             var obj = {};\
             Object.defineProperty(obj, Symbol.iterator, { get: function () { ++cc; return gf; } });\
             var sp = new URLSearchParams(obj);\
             globalThis.__uspGet1 = String(sp.get('foo'));\
             globalThis.__uspGet2 = String(sp.get('baz'));\
             globalThis.__uspCc = cc;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__uspGet1").unwrap().value, "bar", "可迭代对象二元组 [foo,bar] 收集");
    assert_eq!(sandbox.execute("globalThis.__uspGet2").unwrap().value, "quux", "二元组 [baz,quux] 收集");
    assert_eq!(sandbox.execute("globalThis.__uspCc").unwrap().value, "1", "GetMethod 恰取一次");
    // 非二元组项 → TypeError。
    sandbox
        .execute(
            "function* gf3() { yield 'not-a-pair'; }\
             var obj2 = { };\
             Object.defineProperty(obj2, Symbol.iterator, { get: function () { return gf3; } });\
             globalThis.__uspThrow = 0;\
             try { new URLSearchParams(obj2); } catch (e) { globalThis.__uspThrow = 1; }",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__uspThrow").unwrap().value, "1", "非二元组项 TypeError");
    // 纯对象字面量（无 @@iterator）record 形不变。
    assert_eq!(
        sandbox
            .execute("new URLSearchParams({ x: '1', y: '2' }).toString()")
            .unwrap()
            .value,
        "x=1&y=2"
    );
}

#[test]
fn test_structured_clone_r2773() {
    // R2773：structuredClone（深拷贝，postMessage/React state 高频）。递归 + 循环引用（WeakMap）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // primitive 原样返回。
    assert_eq!(sandbox.execute("structuredClone(42)").unwrap().value, "42");
    assert_eq!(sandbox.execute("structuredClone('hi')").unwrap().value, "hi");
    assert_eq!(sandbox.execute("String(structuredClone(null))").unwrap().value, "null");
    // 嵌套对象深拷贝独立（改 clone 不影响原）。
    assert_eq!(
        sandbox
            .execute("var a = { x: 1, n: { y: 2 } }; var b = structuredClone(a); b.n.y = 99; a.n.y")
            .unwrap()
            .value,
        "2"
    );
    // 数组深拷贝独立。
    assert_eq!(
        sandbox
            .execute("var a = [1, [2, 3]]; var b = structuredClone(a); b[1][0] = 99; a[1][0]")
            .unwrap()
            .value,
        "2"
    );
    // Date 保类型 + 值。
    assert_eq!(
        sandbox
            .execute("structuredClone(new Date(2020, 0, 1)).getTime() === new Date(2020, 0, 1).getTime()")
            .unwrap()
            .value,
        "true"
    );
    // RegExp 保 flags。
    assert_eq!(sandbox.execute("structuredClone(/abc/gi).flags").unwrap().value, "gi");
    // 循环引用不爆栈（self-ref 解到 clone 自身）。
    assert_eq!(
        sandbox
            .execute("var a = {}; a.self = a; var b = structuredClone(a); b.self === b")
            .unwrap()
            .value,
        "true"
    );
    // function 抛 DataCloneError（spec）。
    assert_eq!(
        sandbox
            .execute("try { structuredClone(function(){}); 'no-throw' } catch (e) { 'threw' }")
            .unwrap()
            .value,
        "threw"
    );
}

#[test]
fn test_structured_clone_transfer_port_k322() {
    // 刀k322：公开 structuredClone(value, {transfer}) 路径 xfer.orig 预填缺口——
    // orig 空表恒 miss → MessagePort 转移恒抛「could not be cloned」（battery
    // structured-clone.with-transferables「MessagePort/detached 二次拒/delete-global」
    // 三案同根，2026-12-15 修正）。postMessage 路径（part05）orig 预填先例同构。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // transfer MessagePort 成功：克隆体接管配对（copy._other === port1）且类型保真。
    assert_eq!(
        sandbox
            .execute(
                "var ch = new MessageChannel(); \
                 var copy = structuredClone(ch.port2, { transfer: [ch.port2] }); \
                 String(copy instanceof MessagePort && copy._other === ch.port1)"
            )
            .unwrap()
            .value,
        "true"
    );
    // 已转移 port 二次转移拒（spec transfer 步 is-detached check → DataCloneError）。
    assert_eq!(
        sandbox
            .execute(
                "try { structuredClone(ch.port2, { transfer: [ch.port2] }); 'no-throw' } \
                 catch (e) { e.name }"
            )
            .unwrap()
            .value,
        "DataCloneError"
    );
    // delete globalThis.MessagePort 后转移仍成功（_zwTransferPort 原型链 constructor
    // 兜底——battery「An object whose interface is deleted from the global object
    // must still be received」面）。
    assert_eq!(
        sandbox
            .execute(
                "var ch2 = new MessageChannel(); \
                 var mpC = globalThis.MessagePort; delete globalThis.MessagePort; \
                 var ok = false; \
                 try { var c2 = structuredClone(ch2.port1, { transfer: [ch2.port1] }); \
                       ok = c2 instanceof mpC; } finally { globalThis.MessagePort = mpC; } \
                 String(ok)"
            )
            .unwrap()
            .value,
        "true"
    );
}

#[test]
fn test_queue_microtask_r2774() {
    // R2774：queueMicrotask（microtask 调度，高频）。V8 embed 未暴露全局，用 Promise.resolve().then
    // polyfill；execute 末 microtask checkpoint 派发。callback 在该 execute 末运行（下 execute 可读）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // typeof function（全局已定义）。
    assert_eq!(sandbox.execute("typeof queueMicrotask").unwrap().value, "function");
    // callback 在 execute 末 microtask checkpoint 派发——下 execute 可读 __ran。
    sandbox
        .execute("globalThis.__ran = false; queueMicrotask(function(){ globalThis.__ran = true; });")
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__ran)").unwrap().value, "true");
    // 非 callable 抛 TypeError（spec）。
    assert_eq!(
        sandbox
            .execute("try { queueMicrotask('notfn'); 'no-throw' } catch (e) { 'threw' }")
            .unwrap()
            .value,
        "threw"
    );
}

#[test]
fn test_queue_microtask_site_promise_replacement_r_baidu_storm() {
    // R-baidu-storm（2026-09-29）：queueMicrotask 载体不得依赖**调用时**的 globalThis.Promise。
    // baidu core-js polyfill 替换 globalThis.Promise 且其内部调度（yc）经 globalThis.queueMicrotask
    // 再入：旧实现 `Promise.resolve().then(cb)` 走调用时全局查找 → queueMicrotask → 站点
    // Promise.resolve → 站点调度器 → queueMicrotask 的同步互递归（storm 现场 JIT 栈实证：每圈
    // Xp→queueMicrotask→es 消耗原生栈，直至 StackGuard → GC → RangeError 被站点 catch 后重试 →
    // 单核 CPU 风暴、renderer 主循环楔死）。spec：queueMicrotask 直接入 microtask 队列
    // （https://html.spec.whatwg.org/multipage/timers-and-processes.html#microtask-queuing），
    // 不经任何站点可替换的 promise 机制。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 毒化：模拟 baidu core-js——Promise 构造器 resolve 路径经 queueMicrotask 再入。
    // 旧实现下首次 queueMicrotask 即进入无限同步递归（栈溢出 → execute Err）。
    sandbox
        .execute(
            r#"
            globalThis.__ran = false;
            globalThis.__reentered = 0;
            var _q = queueMicrotask;
            globalThis.Promise = function P(exec) {
              exec(function (v) { _q(function () { globalThis.__reentered += 1; }); },
                  function () {});
            };
            globalThis.Promise.resolve = function (v) {
              return new globalThis.Promise(function (res) { res(v); });
            };
            globalThis.Promise.prototype.then = function (f) {
              _q(f);
              return globalThis.Promise.resolve();
            };
            queueMicrotask(function () { globalThis.__ran = true; });
            'queued';
            "#,
        )
        .unwrap();
    // callback 恰在本 execute 末 checkpoint 派发一次；站点毒化 Promise 未被 queueMicrotask 触达
    //（__reentered 恒 0——旧实现此断言前 execute 已栈溢出）。
    assert_eq!(sandbox.execute("String(globalThis.__ran)").unwrap().value, "true");
    assert_eq!(
        sandbox.execute("String(globalThis.__reentered)").unwrap().value,
        "0"
    );
}

#[test]
fn test_clone_node_e2e() {
    // cloneNode(deep) 复用既有回调组合：create(tag) + 逐属性 set_attr_handle + (deep) set_inner_html_handle。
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
        "<html><body><div id='src' class='row' data-x='1'><span>child</span></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // deep clone → 记 CreateElement + 复制源全部属性 + SetInnerHtmlOnHandle。
    sandbox
        .execute("document.querySelector('#src').cloneNode(true);")
        .unwrap();
    let ms = mutations.lock().unwrap();
    // CreateElement(tag=div)。
    let created_tag = ms.iter().find_map(|m| match m {
        DomMutation::CreateElement { tag, .. } => Some(tag.clone()),
        _ => None,
    });
    assert_eq!(created_tag.as_deref(), Some("div"), "cloneNode 应 CreateElement(div)");
    // SetAttrOnHandle 复制源全部 3 属性（id/class/data-x，含值）。
    let has_attr = |name: &str, value: &str| {
        ms.iter().any(|m| match m {
            DomMutation::SetAttrOnHandle { name: n, value: v, .. } => n == name && v == value,
            _ => false,
        })
    };
    assert!(has_attr("id", "src"), "应复制 id=src");
    assert!(has_attr("class", "row"), "应复制 class=row");
    assert!(has_attr("data-x", "1"), "应复制 data-x=1");
    // deep：SetInnerHtmlOnHandle 含源后代 <span>child</span>。
    let deep = ms.iter().any(|m| match m {
        DomMutation::SetInnerHtmlOnHandle { html, .. } => html.contains("<span>child</span>"),
        _ => false,
    });
    assert!(deep, "deep clone 应 SetInnerHtmlOnHandle 含源后代");
}

#[test]
fn test_collect_element_ids_dedup_preserve_order() {
    let html = "<html><body>\
                    <div id=\"container\"></div>\
                    <span id=\"target\"></span>\
                    <p id=\"container\"></p>\
                    <b></div>\
                    </body></html>";
    let ids = collect_element_ids(html);
    // 去重（首个 container 保留），保序，跳过无 id 元素。
    assert_eq!(ids, "container|target");
}

#[test]
fn test_collect_element_ids_empty() {
    let html = "<html><body><div></div><p class=\"x\"></p></body></html>";
    assert_eq!(collect_element_ids(html), "");
}

#[test]
fn test_apply_inner_html() {
    let html = "<html><body><div id=\"d\">old</div></body></html>";
    let mutations = vec![DomMutation::SetInnerHtml {
        selector: "#d".into(),
        html: "<b>new</b>".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    assert!(out.contains("<b>new</b>"));
}

#[test]
fn test_shim_not_empty() {
    assert!(generate_js_dom_shim().contains("__zw_set_attr"));
    assert!(generate_js_dom_shim().contains("addEventListener"));
}

#[test]
fn test_shim_async_resolve_callback_e2e() {
    // P1b S1（方案 A）端到端：注入**生产** DOM shim（含 __zwResolveCallback + pending 表），
    // 验证 V8Sandbox::resolve_async_callback 经 shim 的 JS 契约真实 resolve Promise。
    // 宿主回调同步返「回调 ID」，JS 建 pending Promise；Rust resolve 触发 .then。
    use zero_script_sandbox::{Sandbox, SandboxConfig, V8Sandbox};
    let config = SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    // 注入生产 shim（tab_js_worker.rs / js_worker.rs 同款）。
    sandbox.execute(generate_js_dom_shim()).unwrap();
    sandbox.register_callback("__zw_start_async", Box::new(|args| format!("aid:{}", args[0])));
    sandbox
        .execute(
            "var id = __zw_start_async('99');
                 new Promise(function(resolve){ globalThis.__zw_pending[id] = resolve; })
                     .then(function(v){ globalThis.__result = v; });",
        )
        .unwrap();
    // resolve 前：Promise pending。
    let before = sandbox.execute("typeof globalThis.__result").unwrap();
    assert_eq!(before.value, "undefined");
    // Rust 异步完成 → resolve（shim 的 __zwResolveCallback 触发 + microtask drain）。
    sandbox.resolve_async_callback("aid:99", "resolved!");
    let after = sandbox.execute("globalThis.__result").unwrap();
    assert_eq!(after.value, "resolved!");
}

#[test]
fn test_shim_includes_runtime_stubs() {
    let shim = generate_js_dom_shim();
    assert!(shim.contains("globalThis.setTimeout"));
    assert!(shim.contains("globalThis.navigator"));
    assert!(shim.contains("attachEvent"));
    assert!(shim.contains("__zw_get_page_url"));
    assert!(shim.contains("globalThis.screen"));
    assert!(shim.contains("parentNode"));
    // P1b S1（方案 A）异步回调 resolve 通道 JS 侧契约。
    assert!(shim.contains("globalThis.__zwResolveCallback"));
    assert!(shim.contains("globalThis.__zw_pending"));
    // P1a select：<select>.value/selectedIndex getter + setter 经 host 回调。
    assert!(shim.contains("__zw_select_value"));
    assert!(shim.contains("__zw_select_index"));
    assert!(shim.contains("__zw_select_option"));
}

#[test]
fn test_shim_includes_modern_reftest_stubs() {
    // 现代动态 reftest 的 `requestAnimationFrame(() => …; takeScreenshot())` 模式
    // 要求这两个全局存在，否则 setup mutation 永不执行（R917 未捕获的 yield gap）。
    let shim = generate_js_dom_shim();
    assert!(shim.contains("globalThis.requestAnimationFrame"));
    assert!(shim.contains("globalThis.cancelAnimationFrame"));
    assert!(shim.contains("globalThis.takeScreenshot"));
    // `Element.append(...nodesOrStrings)` 现代 API（区别于 appendChild）。
    assert!(shim.contains("if (prop === 'append')"));
    // `getBoundingClientRect()` 方法必须返回零 DOMRect，否则调用抛 TypeError
    // 中断脚本，使其后的 mutation 丢失（120 reftest 文件用作 reflow 触发器）。
    assert!(shim.contains("if (prop === 'getBoundingClientRect')"));
    // HTML 规范 named access on window（`id="x"` → 全局 `x`，257 reftest 文件）。
    assert!(shim.contains("_installNamedAccess"));
    assert!(shim.contains("__zw_collect_ids"));
    // slice30（RP-1）：同名多命中面——多命中名清单回调 + shim 集合安装（spec 多命中
    // 返 HTMLCollection）。
    assert!(shim.contains("__zw_collect_ids_multi"));
    assert!(shim.contains("_namedAccessMatches"));
    // `createElementNS`（XHTML 命名空间 alias createElement；SVG OOS 不渲染但不中断）。
    assert!(shim.contains("createElementNS:"));
    // `getComputedStyle`：动态 reftest 常作「强制 reflow」触发器调用，缺失则抛
    // ReferenceError 中断脚本丢失后续 mutation。返空 CSSStyleDeclaration 桩不抛。
    assert!(shim.contains("globalThis.getComputedStyle"));
    assert!(shim.contains("getPropertyValue"));
}

#[test]
fn test_merge_style_property() {
    let merged = merge_style_property("color: blue", "width", "10px");
    assert!(merged.contains("color: blue"));
    assert!(merged.contains("width: 10px"));
    let replaced = merge_style_property(&merged, "color", "red");
    assert!(!replaced.contains("blue"));
    assert!(replaced.contains("color: red"));
    // R3211：空值移除声明（spec setProperty/IDL setter 空值语义；`el.style.color=''` 应移除而非留
    // `color: `）。设既有声明为空 → 该声明消失；设不存在属性为空 → 无 dangling 残留。
    let cleared = merge_style_property("color: red; font-size: 10px", "color", "");
    assert!(
        !cleared.contains("color"),
        "empty value should remove the declaration, got: {cleared}"
    );
    assert!(cleared.contains("font-size: 10px"));
    let no_dangle = merge_style_property("color: red", "margin", "  ");
    assert!(
        !no_dangle.contains("margin"),
        "whitespace-only value should not leave a dangling declaration, got: {no_dangle}"
    );
}

#[test]
fn test_enclosing_form_selector() {
    // P1a form submit：input 在 form 内 → 返 form 的 stable selector。
    let html = "<html><body><form id='f'><input id='i'></form></body></html>";
    assert_eq!(enclosing_form_selector(html, "#i").as_deref(), Some("#f"));
    // input 无 enclosing form → None。
    let no_form = "<html><body><div><input id='i'></div></body></html>";
    assert_eq!(enclosing_form_selector(no_form, "#i"), None);
    // 嵌套：input 在 form 内的 div 内 → 仍解析到 form。
    let nested = "<html><body><form id='outer'><div><input id='deep'></div></form></body></html>";
    assert_eq!(enclosing_form_selector(nested, "#deep").as_deref(), Some("#outer"));
    // 未命中 selector → None。
    assert_eq!(enclosing_form_selector(html, "#missing"), None);
}

#[test]
fn test_is_submit_button() {
    // P1a form submit：submit-button 判定。
    assert!(is_submit_button(
        "<html><body><form><input id='b' type='submit'></form></body></html>",
        "#b",
    ));
    assert!(is_submit_button(
        "<html><body><form><input id='i' type='image'></form></body></html>",
        "#i",
    ));
    // button 默认 type=submit → 提交。
    assert!(is_submit_button(
        "<html><body><form><button id='btn'>Go</button></form></body></html>",
        "#btn",
    ));
    assert!(is_submit_button(
        "<html><body><form><button id='s' type='submit'>Go</button></form></body></html>",
        "#s",
    ));
    // 非提交：
    assert!(!is_submit_button(
        "<html><body><form><input id='t' type='text'></form></body></html>",
        "#t",
    ));
    assert!(!is_submit_button(
        "<html><body><form><button id='nb' type='button'>Go</button></form></body></html>",
        "#nb",
    ));
    assert!(!is_submit_button(
        "<html><body><form><button id='reset' type='reset'>Clear</button></form></body></html>",
        "#reset",
    ));
    assert!(!is_submit_button(
        "<html><body><form><div id='d'>x</div></form></body></html>",
        "#d",
    ));
}

#[test]
fn test_is_reset_button_r3050() {
    // R3050：reset-button 判定（供 renderer click 路由）。仅显式 type=reset。
    assert!(is_reset_button(
        "<html><body><form><input id='r' type='reset'></form></body></html>",
        "#r",
    ));
    assert!(is_reset_button(
        "<html><body><form><button id='br' type='reset'>Clear</button></form></body></html>",
        "#br",
    ));
    // 非 reset：
    assert!(!is_reset_button(
        "<html><body><form><input id='s' type='submit'></form></body></html>",
        "#s",
    ));
    // button 默认 type=submit（非 reset）。
    assert!(!is_reset_button(
        "<html><body><form><button id='btn'>Go</button></form></body></html>",
        "#btn",
    ));
    assert!(!is_reset_button(
        "<html><body><form><button id='nb' type='button'>Go</button></form></body></html>",
        "#nb",
    ));
    assert!(!is_reset_button(
        "<html><body><form><input id='t' type='text'></form></body></html>",
        "#t",
    ));
}

#[test]
fn test_anchor_click_target_r3052() {
    // R3052：anchor_click_target 解析 <a href> click 导航目标。
    let base = "https://example.com/dir/page";

    // ① 绝对 URL（http/https）→ Some（原样）。
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='a' href='https://other.com/x'>l</a></body></html>",
            "#a",
            base
        ),
        Some("https://other.com/x".to_string()),
        "绝对 https href → Some(原样)"
    );
    // ② 相对 href（/page, page.html, ../up）→ resolve_document_url 按 base 解析为绝对。
    assert_eq!(
        anchor_click_target("<html><body><a id='r' href='/p2'>l</a></body></html>", "#r", base),
        Some("https://example.com/p2".to_string()),
        "相对 /p2 → 绝对 https://example.com/p2"
    );
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='rel' href='next.html'>l</a></body></html>",
            "#rel",
            base
        ),
        Some("https://example.com/dir/next.html".to_string()),
        "相对 next.html → 按 base 目录解析"
    );
    // ③ 协议相对 //host → 用 base scheme。
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='pr' href='//cdn.example.com/asset'>l</a></body></html>",
            "#pr",
            base
        )
        .as_deref(),
        Some("https://cdn.example.com/asset"),
        "协议相对 //host → 继承 base scheme"
    );

    // ④ 非导航 scheme / fragment → None。
    assert_eq!(
        anchor_click_target("<html><body><a id='h' href='#sec'>l</a></body></html>", "#h", base),
        None,
        "#hash → None（同文档锚，headless no-op）"
    );
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='j' href='javascript:void(0)'>l</a></body></html>",
            "#j",
            base
        ),
        None,
        "javascript: → None（不 eval）"
    );
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='m' href='mailto:a@b.com'>l</a></body></html>",
            "#m",
            base
        ),
        None,
        "mailto: → None（外部 handler）"
    );
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='d' href='data:text/html,hi'>l</a></body></html>",
            "#d",
            base
        ),
        None,
        "data: → None"
    );

    // ⑤ target 面不再过滤（slice29 修：_blank/_top/_parent → 同 traversable 导航，
    // 新建辅助上下文面降级——见 anchor_click_target 文档注释）；target=_self/默认 → Some。
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='b' href='https://x.com/' target='_blank'>l</a></body></html>",
            "#b",
            base
        ),
        Some("https://x.com/".to_string()),
        "target=_blank → Some（激活保导航，新建 tab 面降级）"
    );
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='s' href='https://x.com/' target='_self'>l</a></body></html>",
            "#s",
            base
        ),
        Some("https://x.com/".to_string()),
        "target=_self → Some（同标签页导航）"
    );

    // ⑥ 非 <a> / 无 href → None。
    assert_eq!(
        anchor_click_target("<html><body><div id='d' href='https://x.com/'>l</div></body></html>", "#d", base),
        None,
        "非 <a> 元素 → None（即使有 href）"
    );
    assert_eq!(
        anchor_click_target("<html><body><a id='n'>l</a></body></html>", "#n", base),
        None,
        "<a> 无 href → None"
    );
    assert_eq!(
        anchor_click_target("<html><body><a id='e' href=''>l</a></body></html>", "#e", base),
        None,
        "<a> 空 href → None"
    );
}

#[test]
fn test_anchor_click_target_blank_nav_s29() {
    // slice29 变体/边界钉：target 面导航解析（R3052 契约更新——_blank/_top/_parent
    // 不再 no-op；嵌入态「新建辅助 browsing context」面降级为当前 traversable 导航，
    // 保住激活主语义。与 R2979 window.open popup-blocked 降级同族）。
    // https://html.spec.whatwg.org/multipage/nav-history-apis.html#chosen-navigable
    let base = "https://example.com/dir/page";

    // ① target 值 ASCII 大小写不敏感（https://html.spec.whatwg.org/multipage/links.html#attr-hyperlink-target）。
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='bl' href='https://x.com/' target='_BLANK'>l</a></body></html>",
            "#bl",
            base
        ),
        Some("https://x.com/".to_string()),
        "target=_BLANK（大写）→ Some"
    );
    // ② _top：顶级 traversable 即本文档 → 同 tab 导航。
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='t' href='/top' target='_top'>l</a></body></html>",
            "#t",
            base
        ),
        Some("https://example.com/top".to_string()),
        "target=_top → Some（顶级 traversable 同 tab）"
    );
    // ③ _parent：无父可升 → 当前 traversable。
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='p' href='/par' target='_parent'>l</a></body></html>",
            "#p",
            base
        ),
        Some("https://example.com/par".to_string()),
        "target=_parent → Some"
    );
    // ④ 非 _ 前缀命名 target 本就导航（现状守卫，改不改同值）。
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='n' href='/named' target='frame1'>l</a></body></html>",
            "#n",
            base
        ),
        Some("https://example.com/named".to_string()),
        "命名 target → Some（现状守卫）"
    );
    // ⑤ 非导航 scheme 守卫不受本修影响（回归守卫）。
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='j' href='javascript:void(0)' target='_blank'>l</a></body></html>",
            "#j",
            base
        ),
        None,
        "javascript: + _blank → 仍 None（scheme 守卫优先）"
    );
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='h' href='#sec' target='_blank'>l</a></body></html>",
            "#h",
            base
        ),
        None,
        "#hash + _blank → 仍 None（同文档锚走 hash 分支）"
    );
}

#[test]
fn test_anchor_click_target_hit_descendant_walk_s29() {
    // slice29 P1b 变体/边界钉：事件路径激活目标行走——renderer hit_test 取最深元素，
    // 真实站点击目标常为锚点内层后代（baidu SERP 标题 `<a><span>…</span></a>` 命中
    // SPAN）。DOM 事件派发在事件路径上取首个具激活行为的元素为 activation target，
    // 激活的是锚点祖先（与 GUI 管线 hit_test_link 的 find_link_href_cached 祖先行走
    // 同语义）。https://dom.spec.whatwg.org/#concept-event-dispatch
    let base = "https://www.baidu.com/s";

    // ① 内层 span 命中 → 最近 a 祖先的 href 解析出导航 URL。
    assert_eq!(
        anchor_click_target(
            "<html><body><a href='https://x.com/link' target='_blank'><em id='t'>title</em></a></body></html>",
            "#t",
            base
        ),
        Some("https://x.com/link".to_string()),
        "span-in-anchor 命中 → 激活 a 祖先 → Some"
    );
    // ② hash 锚点内层后代 → hash 分支同语义（anchor_hash_target 行走）。
    assert_eq!(
        anchor_hash_target(
            "<html><body><a id='sec' href='#top'><strong id='st'>t</strong></a></body></html>",
            "#st"
        ),
        Some("#top".to_string()),
        "hash 锚内层后代 → 激活 a 祖先 → Some"
    );
    // ③ javascript: 锚点内层后代 → JS 分支同语义（anchor_javascript_target 行走）。
    assert_eq!(
        anchor_javascript_target(
            "<html><body><a href='javascript:void(0)'><span id='jt'>t</span></a></body></html>",
            "#jt"
        ),
        Some("void(0)".to_string()),
        "javascript: 锚内层后代 → 激活 a 祖先 → Some"
    );
    // ④ 负控：不在锚点内的 span → 仍 None（不误激活）。
    assert_eq!(
        anchor_click_target(
            "<html><body><p><span id='free'>t</span></p></body></html>",
            "#free",
            base
        ),
        None,
        "非锚点内 span → None（负控）"
    );
    // ⑤ 直接命中 a 本身（回归守卫，行走不改变原语义）。
    assert_eq!(
        anchor_click_target(
            "<html><body><a id='d' href='/direct'>l</a></body></html>",
            "#d",
            base
        ),
        Some("https://www.baidu.com/direct".to_string()),
        "直接命中 a → 行走前后同值"
    );
    // ⑥ 多层嵌套（span 内 b）→ 仍走到 a 祖先。
    assert_eq!(
        anchor_click_target(
            "<html><body><a href='/deep'><span><b id='deep'>t</b></span></a></body></html>",
            "#deep",
            base
        ),
        Some("https://www.baidu.com/deep".to_string()),
        "多层嵌套后代 → 走到 a 祖先"
    );
}

#[test]
fn test_script_call_form_reset_r3050() {
    // R3050：script_call_form_reset 生成调 R3048 reset 闭包的 shim 脚本。
    // s433：主通道经 Symbol.for('zw-form-reset')（named-first 后 `name=reset` 控件
    // 遮蔽 `f.reset` 属性——[OverrideBuiltins]）；typeof f.reset 仅作回落 guard。
    // 选择器安全嵌入（引号转义）；form 不存在/两者均非函数 → no-op guard。
    let s = script_call_form_reset("#myform");
    assert!(s.contains("querySelector('#myform')"), "脚本含 querySelector('#myform')\n{s}");
    assert!(s.contains("Symbol.for('zw-form-reset')"), "主通道 Symbol 内部直调\n{s}");
    assert!(s.contains("typeof r==='function'"), "Symbol 通道函数 guard\n{s}");
    assert!(s.contains("typeof f.reset==='function'"), "含回落 reset 函数 guard（防 throw）\n{s}");
    // 选择器转义：嵌入引号经 escape_js_string 转义（不破坏 JS 串）。
    let s2 = script_call_form_reset("#a'b");
    assert!(s2.contains("\\'#a\\'b'") || !s2.contains("'#a'b'"), "选择器引号转义（不裸含 '#a'b'）\n{s2}");
}

#[test]
fn test_script_dispatch_native_event_r3124() {
    // R3124：script_dispatch_native_event 生成经原生绑定派发的 IIFE。
    // ① typeof 守卫（__zw_native_query_selector 未定义时 no-op，防 ReferenceError）。
    // ② event 对象丰富化：{type, target:t, currentTarget:t, bubbles:true}（闭合 R3121 限制① bare {type}）。
    // ③ 选择器 / 事件类型经 escape_js_string 安全嵌入（引号转义）。
    let s = script_dispatch_native_event("#btn", "click");
    assert!(
        s.contains("typeof __zw_native_query_selector!=='function'"),
        "含 typeof 守卫（未安装绑定时 no-op）\n{s}"
    );
    assert!(
        s.contains("dispatchEvent({type:'click',target:t,currentTarget:t,bubbles:true})"),
        "dispatchEvent 调丰富 event 对象（type/target/currentTarget/bubbles）\n{s}"
    );
    assert!(
        s.contains("__zw_native_query_selector('#btn')"),
        "选择器安全嵌入\n{s}"
    );
    // 选择器转义：嵌入引号经 escape_js_string 转义（不破坏 JS 串）。
    let s2 = script_dispatch_native_event("#a'b", "input");
    assert!(
        s2.contains("\\'#a\\'b'") || !s2.contains("'#a'b'"),
        "选择器引号转义（不裸含 '#a'b'）\n{s2}"
    );
    assert!(
        s2.contains("type:'input'"),
        "事件类型嵌入\n{s2}"
    );
}

#[test]
fn test_anchor_hash_target_r3053() {
    // R3053：anchor_hash_target 解析 <a href="#..."> click 的 hash 目标（供 renderer click 路由
    // 判定是否设 location.hash，闭合 R3052 限制③）。返回 Some(hash)（含前导 '#'）当 <a> 且 href 以 '#' 开头。
    // ① 普通锚 #sec / # → Some（原样含 '#')。
    assert_eq!(
        anchor_hash_target("<html><body><a id='a' href='#sec'>l</a></body></html>", "#a"),
        Some("#sec".to_string()),
        "href='#sec' → Some('#sec')"
    );
    assert_eq!(
        anchor_hash_target("<html><body><a id='e' href='#'>l</a></body></html>", "#e"),
        Some("#".to_string()),
        "href='#'（空锚）→ Some('#')"
    );
    // ② href 带空白：trim 后仍判 '#' 开头，返回 trim 后值（mirror anchor_click_target trim；
    // shim _setLocationHash 会归一化，故去空白无副作用）。
    assert_eq!(
        anchor_hash_target("<html><body><a id='w' href='  #top  '>l</a></body></html>", "#w"),
        Some("#top".to_string()),
        "href 含空白 → trim 后 Some('#top')"
    );

    // ③ 非 hash href → None（绝对 / 相对 / 非导航 scheme）。
    assert_eq!(
        anchor_hash_target("<html><body><a id='u' href='https://x.com/'>l</a></body></html>", "#u"),
        None,
        "绝对 URL href → None"
    );
    assert_eq!(
        anchor_hash_target("<html><body><a id='r' href='/p2'>l</a></body></html>", "#r"),
        None,
        "相对 /p2 href → None"
    );
    assert_eq!(
        anchor_hash_target("<html><body><a id='j' href='javascript:void(0)'>l</a></body></html>", "#j"),
        None,
        "javascript: href → None"
    );

    // ④ 非 <a> / 无 href → None。
    assert_eq!(
        anchor_hash_target("<html><body><div id='d' href='#sec'>l</div></body></html>", "#d"),
        None,
        "非 <a> 元素 → None（即使 href='#sec'）"
    );
    assert_eq!(
        anchor_hash_target("<html><body><a id='n'>l</a></body></html>", "#n"),
        None,
        "<a> 无 href → None"
    );
    assert_eq!(
        anchor_hash_target("<html><body><a id='x' href=''>l</a></body></html>", "#x"),
        None,
        "<a> 空 href → None（不以 '#' 开头）"
    );
}

#[test]
fn test_script_call_set_location_hash_r3053() {
    // R3053：script_call_set_location_hash 生成设 location.hash 的脚本。
    // 调 shim location.hash = hash（R3006：更新 hash + history entry + 派 hashchange）。
    let s = script_call_set_location_hash("#sec");
    assert!(s.contains("location.hash='#sec'"), "脚本设 location.hash='#sec'\n{s}");
    // hash 经 escape_js_string 安全嵌入（引号 / 反斜杠转义，不破坏 JS 串）。
    let s2 = script_call_set_location_hash("#a'b\\c");
    assert!(!s2.contains("'#a'b\\c'"), "hash 引号/反斜杠转义（不裸含原值）\n{s2}");
    assert!(s2.contains("location.hash="), "转义后仍是 location.hash 赋值\n{s2}");
}

#[test]
fn test_remove_attr_and_has_attribute() {
    // P1a checkbox：RemoveAttr 真正移除属性；has_attribute 判存在性。
    let html = "<html><body><input id='c' type='checkbox' checked></body></html>";
    assert!(has_attribute(html, "#c", "checked"));
    let out = apply_mutations_to_html(
        html,
        &[DomMutation::RemoveAttr {
            selector: "#c".into(),
            name: "checked".into(),
        }],
    )
    .unwrap();
    assert!(!out.contains("checked"));
    assert!(!has_attribute(&out, "#c", "checked"));
    // 无该属性 → has_attribute false。
    assert!(!has_attribute(
        "<html><body><input id='n' type='checkbox'></body></html>",
        "#n",
        "checked",
    ));
}

#[test]
fn test_is_checkbox() {
    assert!(is_checkbox(
        "<html><body><input id='c' type='checkbox'></body></html>",
        "#c",
    ));
    assert!(!is_checkbox(
        "<html><body><input id='t' type='text'></body></html>",
        "#t",
    ));
    assert!(!is_checkbox("<html><body><div id='d'></div></body></html>", "#d",));
}

#[test]
fn test_toggle_radio_html() {
    // P1a radio：toggle target → set checked + 同 name 组兄弟 unset（直接 doc 操作）。
    let html = "<html><body><form>\
            <input id='a' type='radio' name='g' checked>\
            <input id='b' type='radio' name='g'>\
            <input id='c' type='checkbox' checked>\
            </form></body></html>";
    // toggle #b → #b checked、#a unchecked（同 name 组）；#c checkbox 不受影响。
    let out = toggle_radio_html(html, "#b").unwrap();
    assert!(has_attribute(&out, "#b", "checked"));
    assert!(!has_attribute(&out, "#a", "checked"));
    assert!(has_attribute(&out, "#c", "checked"));
    // 非 radio → None。
    assert_eq!(toggle_radio_html(html, "#c"), None);
}

#[test]
fn test_select_value_read() {
    let html = "<html><body><select id='s'>\
            <option value='a'>A</option>\
            <option value='b' selected>B</option>\
            <option value='c'>C</option>\
            </select></body></html>";
    assert!(is_select(html, "#s"));
    // selected option b → "b"。
    assert_eq!(select_value_from_html(html, "#s"), "b");
    assert_eq!(select_index_from_html(html, "#s"), 1);
    // 无 selected 属性 → 默认首个 option。
    let html2 =
        "<html><body><select id='s'><option value='x'>X</option><option value='y'>Y</option></select></body></html>";
    assert_eq!(select_value_from_html(html2, "#s"), "x");
    assert_eq!(select_index_from_html(html2, "#s"), 0);
    // option 无 value 属性 → text content。
    let html3 = "<html><body><select id='s'><option>Plain</option></select></body></html>";
    assert_eq!(select_value_from_html(html3, "#s"), "Plain");
    // 无 option → 空串 / -1。
    let html4 = "<html><body><select id='s'></select></body></html>";
    assert_eq!(select_value_from_html(html4, "#s"), "");
    assert_eq!(select_index_from_html(html4, "#s"), -1);
}

#[test]
fn test_set_selected_option_html() {
    let html = "<html><body><select id='s'>\
            <option value='a' selected>A</option>\
            <option value='b'>B</option>\
            <option value='c'>C</option>\
            </select></body></html>";
    // 设 value='c' → c selected、a/b deselect。
    let out = set_selected_option_html(html, "#s", "c").unwrap();
    assert!(has_attribute(&out, "#s > option:nth-of-type(3)", "selected") || out.contains("value=\"c\" selected"));
    assert!(!has_attribute(&out, "#s > option:nth-of-type(1)", "selected"));
    // 经 value 读回 = "c"。
    assert_eq!(select_value_from_html(&out, "#s"), "c");
    // 匹配 option 无 value 属性（按 text content）。
    let html2 = "<html><body><select id='s'><option>One</option><option>Two</option></select></body></html>";
    let out2 = set_selected_option_html(html2, "#s", "Two").unwrap();
    assert_eq!(select_value_from_html(&out2, "#s"), "Two");
    // 无匹配 value → None（不改）。
    assert_eq!(set_selected_option_html(html, "#s", "zzz"), None);
    // 非 select → None。
    assert_eq!(set_selected_option_html(html, "body", "a"), None);
}

#[test]
fn test_apply_select_option_mutation() {
    let html = "<html><body><select id='s'>\
            <option value='a' selected>A</option>\
            <option value='b'>B</option>\
            </select></body></html>";
    let out = apply_mutations_to_html(
        html,
        &[DomMutation::SelectOption {
            selector: "#s".into(),
            value: "b".into(),
        }],
    )
    .unwrap();
    assert_eq!(select_value_from_html(&out, "#s"), "b");
    // SelectOption 也参与 handle→selector map（apply_dom_mutations 末尾无新 handle，map 空）。
    let (_, handles) = apply_mutations_to_html_with_handles(
        html,
        &[DomMutation::SelectOption {
            selector: "#s".into(),
            value: "b".into(),
        }],
    )
    .unwrap();
    assert!(handles.is_empty(), "SelectOption 不创建 handle");
}

/// R3183：实证 polyfill 生产路径的 R3182 context-element 修复——`apply_dom_mutations` 经
/// `replace_inner_html`（R3182 用 html5ever `parse_fragment` + table context）应用 `SetInnerHtml`。
/// `table.innerHTML='<tr><td>x</td></tr>'` 序列化含 `tbody>tr>td`（context-element 解析），
/// 旧 body-wrap 在 body context 下 `<tr>` foster-parent → table 仅含文本 "x"。
#[test]
fn test_apply_set_inner_html_table_context_r3183() {
    let html = "<html><body><table id='t'></table></body></html>";
    let out = apply_mutations_to_html(
        html,
        &[DomMutation::SetInnerHtml {
            selector: "#t".into(),
            html: "<tr><td>x</td></tr>".into(),
        }],
    )
    .unwrap();
    // context-element（table）解析 → 隐式 tbody 包裹 tr>td（R3182 修复）。
    assert!(
        out.contains("<tbody><tr><td>x</td></tr></tbody>"),
        "table.innerHTML 经 context-element 解析应含 tbody>tr>td，got: {out}"
    );
    // 旧 body-wrap bug：table 仅含孤立文本 "x"（<table...>x</table>）。修复后无此结构。
    assert!(
        !out.contains(">x</table>"),
        "table 不应含孤立文本 x（旧 foster-parent bug），got: {out}"
    );
}

/// R5000 M2 首簇（html-syntax-compat）：纯文本 innerHTML 的 character reference 展开——
/// `SetInnerHtml` 纯文本（无 `<`）同样过 fragment 解析（html5ever charref 语义）。
/// `div.innerHTML = '&AElig;&#x41;'` 序列化应含 "ÆA"；旧无 `<` 快速路径直通产出
/// 字面 "&AElig;&#x41;"（WPT html/syntax/parsing/named-character-references 0/2231 根因）。
#[test]
fn test_apply_set_inner_html_character_reference_r5000() {
    let html = "<html><body><div id='d'></div></body></html>";
    let out = apply_mutations_to_html(
        html,
        &[DomMutation::SetInnerHtml {
            selector: "#d".into(),
            html: "&AElig;&#x41;".into(),
        }],
    )
    .unwrap();
    assert!(
        out.contains("<div id=\"d\">ÆA</div>"),
        "innerHTML 纯文本应展开 character reference 为 ÆA，got: {out}"
    );
}

/// R3206：innerHTML setter 经 `copy_subtree_from` 重建 SVG 外部命名空间属性时保留 prefix + ns。
/// `div.innerHTML = '<svg><use xlink:href="#a"/></svg>'` round-trip（apply → 序列化）须保留 `xlink:href`
/// 前缀。旧 `copy_subtree_from` 恒走 `set_attribute(local)`，把 `xlink:href` 重建为裸 `href`（无 ns），
/// 配合 serializer（R3206 读侧）闭合 write + read 全 round-trip。
#[test]
fn test_apply_set_inner_html_svg_xlink_prefix_r3206() {
    let html = r#"<html><body><div id="t"></div></body></html>"#;
    let out = apply_mutations_to_html(
        html,
        &[DomMutation::SetInnerHtml {
            selector: "#t".into(),
            html: r##"<svg><use xlink:href="#a"/></svg>"##.into(),
        }],
    )
    .unwrap();
    // apply 后序列化保留 xlink:href 前缀（write 侧 copy_subtree_from 保留 QualName）。
    assert!(
        out.contains(r##"xlink:href="#a""##),
        "innerHTML setter 应保留 xlink:href 前缀（write side），got: {out}"
    );
    // 裸 href 是丢失前缀的症状（旧 bug），不应出现。
    assert!(
        !out.contains(r##" href="#a""##),
        "不应序列化为丢前缀的裸 href（旧 copy_subtree_from bug），got: {out}"
    );
}

/// R3207：spec `dom-element-insertadjacenthtml` position 为 ASCII 大小写不敏感。beforebegin/afterend
/// 的 context element = 目标父。旧实现 `match position`（大小写敏感）对大写 position（如 BEFOREBEGIN）
/// 错走 `_` 分支用**目标自身**作 context（应为父），致 table 等 context-sensitive 片段解析错——
/// 实测 `<tr><td>y</td></tr>` 在 caption（目标）context 下 foster-parent 丢行结构（仅剩文本 "y"），
/// 而正确 table（父）context 下解析为 `<tbody><tr><td>y</td></tr></tbody>`。修复：先规范化小写。
#[test]
fn test_insert_adjacent_html_position_case_insensitive_r3207() {
    let base = "<html><body><table id='tb'><caption id='c'>x</caption></table></body></html>";
    let frag = "<tr><td>y</td></tr>";
    let lower = apply_mutations_to_html(
        base,
        &[DomMutation::InsertAdjacentHtml {
            selector: "#c".into(),
            position: "beforebegin".into(),
            html: frag.into(),
        }],
    )
    .unwrap();
    let upper = apply_mutations_to_html(
        base,
        &[DomMutation::InsertAdjacentHtml {
            selector: "#c".into(),
            position: "BEFOREBEGIN".into(),
            html: frag.into(),
        }],
    )
    .unwrap();
    // 大小写 position 应产 identical output（spec ASCII-case-insensitive）。
    assert_eq!(
        lower, upper,
        "ASCII-case-insensitive position should produce identical output"
    );
    // 正确（父 table）context：片段解析为 tbody>tr>td（行结构保留），非 foster-parent 丢行。
    assert!(
        lower.contains("<tbody><tr><td>y</td></tr></tbody>"),
        "table context 应解析为 tbody>tr>td，got: {lower}"
    );
}

/// R3208：spec outerHTML setter——目标父为 Document（即 `<html>` 根元素）应抛 NoModificationAllowedError。
/// 旧实现只查 parent null（NotFoundError），不查 parent is Document，故 `documentElement.outerHTML=...`
/// 不报错，移除 html 后 Document 直接挂片段节点（畸形树，实测序列化为孤立 "y"）。
/// spec：https://dom.spec.whatwg.org/#dom-element-outerhtml（outerHTML setter step 3）。
#[test]
fn test_set_outer_html_root_element_errors_r3208() {
    let html = "<html><head></head><body><div id='t'>x</div></body></html>";
    let res = apply_mutations_to_html(
        html,
        &[DomMutation::SetOuterHtml {
            selector: "html".into(),
            html: "<html><body>y</body></html>".into(),
        }],
    );
    assert!(
        res.is_err(),
        "html 根元素 outerHTML 赋值应失败（parent is Document → NoModificationAllowedError）"
    );
    // 常规元素 outerHTML 不受影响（parent 为 element）——回归保护。
    let ok = apply_mutations_to_html(
        "<html><body><div id='t'><span>x</span></div></body></html>",
        &[DomMutation::SetOuterHtml {
            selector: "#t".into(),
            html: "<p>y</p>".into(),
        }],
    )
    .unwrap();
    assert!(ok.contains("<p>y</p>"), "常规元素 outerHTML 仍正常替换: {ok}");
}

#[test]
fn test_is_text_input() {
    // P1a change-on-blur：文本输入判定（textarea + input 文本类；排除 action 类型）。
    assert!(is_text_input(
        "<html><body><input id='t' type='text'></body></html>",
        "#t",
    ));
    assert!(is_text_input(
        "<html><body><input id='e' type='email'></body></html>",
        "#e",
    ));
    assert!(is_text_input(
        "<html><body><textarea id='ta'></textarea></body></html>",
        "#ta",
    ));
    // input 无 type → 默认 text。
    assert!(is_text_input("<html><body><input id='n'></body></html>", "#n"));
    // action 类型排除（change 在 click 派发）。
    assert!(!is_text_input(
        "<html><body><input id='cb' type='checkbox'></body></html>",
        "#cb",
    ));
    assert!(!is_text_input(
        "<html><body><input id='s' type='submit'></body></html>",
        "#s",
    ));
    assert!(!is_text_input("<html><body><div id='d'></div></body></html>", "#d",));
}

#[test]
fn test_next_focus_selector() {
    // P1a Tab 焦点导航：tabindex>0 升序在前（d=1, c=2），0/默认文档序在后（a, b）→ [d,c,a,b]。
    let html = "<html><body>\
            <input id='a'>\
            <button id='b'>x</button>\
            <input id='c' tabindex='2'>\
            <input id='d' tabindex='1'>\
            </body></html>";
    // 无 current → first = d（tabindex=1）。
    assert_eq!(next_focus_selector(html, None, true).as_deref(), Some("#d"));
    // current=d → c（tabindex=2）。
    assert_eq!(next_focus_selector(html, Some("#d"), true).as_deref(), Some("#c"));
    // current=c → a（文档序 tabindex=0/default）。
    assert_eq!(next_focus_selector(html, Some("#c"), true).as_deref(), Some("#a"));
    // backward：current=a → prev=c。
    assert_eq!(next_focus_selector(html, Some("#a"), false).as_deref(), Some("#c"));
    // 无 focusable → None。
    assert_eq!(
        next_focus_selector("<html><body><div>no focusable</div></body></html>", None, true),
        None
    );
}

/// R3254-H2：无 id/class 的同 tag 可聚焦元素——Tab 导航必须返回**唯一**选择器
///（此前返回歧义 `"input"` 命中文档第一个 input，纯键盘操作全部落到第一个元素）。
#[test]
fn test_next_focus_selector_returns_unique_for_same_tag_inputs() {
    let html = "<html><body><input><input><button>x</button></body></html>";
    let first = next_focus_selector(html, None, true).expect("first input");
    let second = next_focus_selector(html, Some(&first), true).expect("second input");
    let third = next_focus_selector(html, Some(&second), true).expect("button");
    assert_ne!(first, "input", "首元素选择器必须唯一，不能是歧义裸 tag");
    assert_ne!(second, "input", "第二元素选择器必须唯一，不能是歧义裸 tag");
    assert_ne!(first, second, "两个 input 的选择器必须不同");
    assert_eq!(third, "button");
    // 两个选择器各自命中且互不相同。
    let doc = parse_html(html);
    let n1 = find_by_selector(&doc, &first).expect("first resolves");
    let n2 = find_by_selector(&doc, &second).expect("second resolves");
    assert_ne!(n1, n2, "选择器必须指向不同节点");
    // 反向导航同样唯一。
    let back = next_focus_selector(html, Some(&second), false).expect("back");
    assert_eq!(back, first);
}

/// R5251：editing host（contenteditable true 状态）是 focusable area，参与 Tab 序
///（WPT dialog-focusability：`<dialog contenteditable=true open>` 须落在文档序
/// after3 与其内 button 之间；修复前 Tab 从 after3 直接跳 within4）。
#[test]
fn test_next_focus_selector_editing_host_dialog_r5251() {
    let html = "<html><body>\
            <button id='after3'>after</button>\
            <dialog id='dialog4' open contenteditable='true'>\
              <button id='within4'>button</button>\
            </dialog>\
            </body></html>";
    // after3 → dialog4（editing host，文档序 tabindex=0）→ within4。
    assert_eq!(
        next_focus_selector(html, Some("#after3"), true).as_deref(),
        Some("#dialog4")
    );
    assert_eq!(
        next_focus_selector(html, Some("#dialog4"), true).as_deref(),
        Some("#within4")
    );
    // 反向：within4 → dialog4。
    assert_eq!(
        next_focus_selector(html, Some("#within4"), false).as_deref(),
        Some("#dialog4")
    );
    // contenteditable='' 与 'true' 同为 true 状态；host 内嵌套 editable 元素不是
    // editing host，不单独入 Tab 序（Tab 循环回唯一 focusable——host 自身）。
    let html2 = "<html><body><div id='host' contenteditable=''><p id='inner'>t</p></div></body></html>";
    assert_eq!(
        next_focus_selector(html2, None, true).as_deref(),
        Some("#host")
    );
    assert_eq!(
        next_focus_selector(html2, Some("#host"), true).as_deref(),
        Some("#host")
    );
}

#[test]
fn test_insert_adjacent_html_e2e() {
    // 端到端：注入生产 shim + register_dom_callbacks，验证 insertAdjacentHTML JS 契约——
    // 调用入队 InsertAdjacentHtml mutation（sel + position + html 三参数透传）。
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
        "<html><body><ul id='list'><li>x</li></ul></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // beforeend：追加列表项。
    sandbox
        .execute("document.querySelector('#list').insertAdjacentHTML('beforeend', '<li>a</li>');")
        .unwrap();
    // afterbegin：首部插入。
    sandbox
        .execute("document.querySelector('#list').insertAdjacentHTML('afterbegin', '<li>0</li>');")
        .unwrap();
    // 非法 position：spec 步骤 2 位置校验恒开（刀⑨ Fix B，a06ccc8c7）——shim 恒抛
    // SyntaxError 且 mutation 不入队（校验先于 host 入队）。
    assert!(
        sandbox
            .execute("document.querySelector('#list').insertAdjacentHTML('nowhere', '<b/>');")
            .is_err(),
        "非法 position 应恒抛 SyntaxError"
    );

    let positions: Vec<String> = mutations
        .lock()
        .unwrap()
        .iter()
        .filter_map(|m| match m {
            DomMutation::InsertAdjacentHtml { position, .. } => Some(position.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        positions.len(),
        2,
        "合法 position 均应入队 InsertAdjacentHtml mutation（非法值校验前抛不入队）"
    );
    // 校验 position 透传（非法值在校验即抛，不达入队）。
    assert_eq!(
        positions.iter().map(String::as_str).collect::<Vec<_>>(),
        vec!["beforeend", "afterbegin"]
    );
}

#[test]
fn test_outer_html_e2e() {
    // 端到端：outerHTML getter 真实序列化（含自身 tag/属性/子树）+ setter 入队 SetOuterHtml。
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
        "<html><body><div id='t' class='c'>hi<span>x</span></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // getter：含自身 tag/属性 + 子树。
    sandbox
        .execute("globalThis.__o = document.querySelector('#t').outerHTML;")
        .unwrap();
    let outer = sandbox.execute("globalThis.__o").unwrap().value;
    assert!(outer.contains("<div"), "getter 含自身 tag\n{outer}");
    assert!(outer.contains("class=\"c\""), "getter 含属性\n{outer}");
    assert!(outer.contains("<span>x</span>"), "getter 含子树\n{outer}");

    // setter：入队 SetOuterHtml（selector + html 透传）。
    sandbox
        .execute("document.querySelector('#t').outerHTML = '<b>1</b>';")
        .unwrap();
    let set_mutation =
        mutations.lock().unwrap().iter().any(
            |m| matches!(m, DomMutation::SetOuterHtml { selector, html } if selector == "#t" && html == "<b>1</b>"),
        );
    assert!(set_mutation, "outerHTML setter 应入队 SetOuterHtml(#t, <b>1</b>)");
}

#[test]
fn test_prepend_order_e2e() {
    // prepend 多节点 + 字符串混合：参数序 == DOM 序（反序插入 afterbegin 保证）。
    // prepend(b, "str", i) on <div id=t>existing → <b></b>str<i></i>existing。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let initial = "<html><body><div id='t'>existing</div></body></html>".to_string();
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(initial.clone()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
        .execute(
            "var b = document.createElement('b');\
             var i = document.createElement('i');\
             document.querySelector('#t').prepend(b, 'str', i);",
        )
        .unwrap();
    let ms = mutations.lock().unwrap().clone();
    let (out, _handles) = apply_mutations_to_html_with_handles(&initial, &ms).unwrap();
    assert!(
        out.contains("<b></b>str<i></i>existing"),
        "prepend 应保持参数序（b,str,i）\n{out}"
    );
}

#[test]
fn test_before_after_order_e2e() {
    // before（前兄弟，正序 beforebegin）+ after（后兄弟，反序 afterend）。
    // 初始 <div id=t> 处于 body。before(x,y) → x,y 在 t 前；after(p,q) → p,q 在 t 后。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let initial = "<html><body><div id='t'>x</div></body></html>".to_string();
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(initial.clone()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
        .execute(
            "var x=document.createElement('x');var y=document.createElement('y');\
             var p=document.createElement('p');var q=document.createElement('q');\
             var t=document.querySelector('#t');\
             t.before(x,y); t.after(p,q);",
        )
        .unwrap();
    let ms = mutations.lock().unwrap().clone();
    let (out, _handles) = apply_mutations_to_html_with_handles(&initial, &ms).unwrap();
    // 期望 body 内顺序：x, y, t, p, q（before 正序在前、after 反序在后均保持参数序）。
    let ix = out.find("<x>").unwrap();
    let iy = out.find("<y>").unwrap();
    let it = out.find("<div id=\"t\">").unwrap();
    let ip = out.find("<p>").unwrap();
    let iq = out.find("<q>").unwrap();
    assert!(
        ix < iy && iy < it && it < ip && ip < iq,
        "before/after 应保持参数序 x<y<t<p<q\n{out}"
    );
}

#[test]
fn test_prepend_detached_noop_e2e() {
    // handle-only（detached）目标 prepend 无操作（无 parent/参考子，不抛）。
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
    // detached div.prepend(...) 不抛、不入队 InsertAdjacent*。
    sandbox
        .execute("var d=document.createElement('div'); d.prepend('x'); globalThis.__ok='done';")
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__ok").unwrap().value, "done");
    let has_adj = mutations.lock().unwrap().iter().any(|m| {
        matches!(
            m,
            DomMutation::InsertAdjacentText { .. } | DomMutation::InsertAdjacentElement { .. }
        )
    });
    assert!(!has_adj, "detached 目标 prepend 不应入队 InsertAdjacent* mutation");
}

#[test]
fn test_replace_child_e2e() {
    // replaceChild(new, old)：在 old 位置替换为新节点，返回 old。父 [a,b] → replaceChild(newP,a) → [newP,b]。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let initial = "<html><body><ul id='list'><li id='a'>A</li><li id='b'>B</li></ul></body></html>".to_string();
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(initial.clone()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
        .execute(
            "var np = document.createElement('li'); np.id = 'new';\
             var list = document.querySelector('#list');\
             var old = list.replaceChild(np, document.querySelector('#a'));\
             globalThis.__ret = (old && old.id) || '';",
        )
        .unwrap();
    // spec：返回被替换的 old 节点（id=a）。
    assert_eq!(sandbox.execute("globalThis.__ret").unwrap().value, "a");
    let ms = mutations.lock().unwrap().clone();
    let (out, _handles) = apply_mutations_to_html_with_handles(&initial, &ms).unwrap();
    // new 在 a 原位置，a 被移除，b 保留。
    assert!(out.contains("<li id=\"new\">"), "replaceChild 应插入新节点\n{out}");
    assert!(!out.contains("<li id=\"a\">"), "replaceChild 应移除 old\n{out}");
    assert!(out.contains("<li id=\"b\">B</li>"), "replaceChild 应保留兄弟 b\n{out}");
    // 顺序：new 在 b 之前。
    let i_new = out.find("<li id=\"new\">").unwrap();
    let i_b = out.find("<li id=\"b\">").unwrap();
    assert!(i_new < i_b, "new 应在 b 之前（a 原位置）\n{out}");
}

#[test]
fn test_replace_with_e2e() {
    // replaceWith(x, y)：用 x,y 替换自身。body [t] → t.replaceWith(x,y) → [x,y]（t 移除）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let initial = "<html><body><div id='t'>x</div></body></html>".to_string();
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(initial.clone()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
        .execute(
            "var x=document.createElement('x');var y=document.createElement('y');\
             document.querySelector('#t').replaceWith(x, 'mid', y);",
        )
        .unwrap();
    let ms = mutations.lock().unwrap().clone();
    let (out, _handles) = apply_mutations_to_html_with_handles(&initial, &ms).unwrap();
    assert!(!out.contains("<div id=\"t\">"), "replaceWith 应移除自身\n{out}");
    // 顺序：x, mid(text), y 保持参数序。
    let ix = out.find("<x>").unwrap();
    let imid = out.find("mid").unwrap();
    let iy = out.find("<y>").unwrap();
    assert!(ix < imid && imid < iy, "replaceWith 应保持参数序 x<mid<y\n{out}");
}

#[test]
fn test_node_level_traversal_e2e() {
    // 节点级遍历：childNodes/firstChild/lastChild（含文本/元素/注释）、
    // nextSibling/previousSibling（跨非元素节点）。经 JS 读属性 + 断言 nodeType/nodeValue。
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
        "<html><body><div id='t'>text1<span id='s'>x</span><!--c-->text2</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // childNodes：4 个子（text/span/comment/text），nodeType 正确。
    sandbox
        .execute(
            "globalThis.__cn = document.querySelector('#t').childNodes;\
             globalThis.__len = __cn.length;\
             globalThis.__types = Array.prototype.map.call(__cn, function(n){return n.nodeType;}).join(',');\
             globalThis.__t0 = __cn[0].nodeValue;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__len").unwrap().value, "4");
    // nodeType: text(3), element(1), comment(8), text(3)。
    assert_eq!(sandbox.execute("globalThis.__types").unwrap().value, "3,1,8,3");
    assert_eq!(sandbox.execute("globalThis.__t0").unwrap().value, "text1");

    // firstChild/lastChild：文本节点。
    sandbox
        .execute(
            "globalThis.__fc = document.querySelector('#t').firstChild.nodeType;\
             globalThis.__fv = document.querySelector('#t').firstChild.nodeValue;\
             globalThis.__lc = document.querySelector('#t').lastChild.nodeValue;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__fc").unwrap().value, "3");
    assert_eq!(sandbox.execute("globalThis.__fv").unwrap().value, "text1");
    assert_eq!(sandbox.execute("globalThis.__lc").unwrap().value, "text2");

    // 空元素 childNodes.length=0、firstChild=null。
    sandbox
        .execute(
            "globalThis.__e = document.querySelector('#s').childNodes.length;\
             globalThis.__ef = document.querySelector('#s').firstChild;",
        )
        .unwrap();
    // #s 含文本 "x"（1 个 text 子）。
    assert_eq!(sandbox.execute("globalThis.__e").unwrap().value, "1");

    // nextSibling/previousSibling 跨非元素节点：span 的前兄弟=text1、后兄弟=comment。
    sandbox
        .execute(
            "var s = document.querySelector('#s');\
             globalThis.__ps = s.previousSibling.nodeValue;\
             globalThis.__ns = s.nextSibling.nodeType;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__ps").unwrap().value, "text1");
    assert_eq!(sandbox.execute("globalThis.__ns").unwrap().value, "8");
}

#[test]
fn test_create_document_fragment_e2e() {
    // 端到端：createDocumentFragment（nodeType 11 / nodeName）+ 建 fragment 子 + append 到 DOM
    // → flatten 子节点到目标（fragment 自身不入树）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let initial = "<html><body><ul id='list'></ul></body></html>".to_string();
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(initial.clone()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "var f = document.createDocumentFragment();\
             var a = document.createElement('li'); a.id = 'a';\
             var b = document.createElement('li'); b.id = 'b';\
             f.appendChild(a); f.appendChild(b);\
             globalThis.__nt = f.nodeType;\
             globalThis.__nn = f.nodeName;\
             document.querySelector('#list').appendChild(f);",
        )
        .unwrap();
    // fragment nodeType 11 / nodeName '#document-fragment'。
    assert_eq!(sandbox.execute("globalThis.__nt").unwrap().value, "11");
    assert_eq!(sandbox.execute("globalThis.__nn").unwrap().value, "#document-fragment");

    let ms = mutations.lock().unwrap().clone();
    let (out, _handles) = apply_mutations_to_html_with_handles(&initial, &ms).unwrap();
    assert!(out.contains("<li id=\"a\">"), "flatten 后 li#a 应在 #list 内\n{out}");
    assert!(out.contains("<li id=\"b\">"), "flatten 后 li#b 应在 #list 内\n{out}");
    let ia = out.find("<li id=\"a\">").unwrap();
    let ib = out.find("<li id=\"b\">").unwrap();
    assert!(ia < ib, "flatten 保持子节点顺序 a<b\n{out}");

    // 入队了 AppendFragmentChildren（sel 版）。
    let has_flatten = mutations.lock().unwrap().iter().any(
        |m| matches!(m, DomMutation::AppendFragmentChildren { parent_selector, .. } if parent_selector == "#list"),
    );
    assert!(has_flatten, "appendChild(fragment) 应入队 AppendFragmentChildren");
}

#[test]
fn test_insert_before_fragment_flatten_e2e() {
    // R2688 self-review 修复验证：insertBefore(fragment, ref) 须 flatten 子节点（spec）。
    // 旧行为：插 fragment 节点本身 → childNodes 漏子（藏在被跳过的 fragment wrapper 内）+
    //   fragment 未清空。修复后：fragment 子移到 ref 前、fragment 清空。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let initial = "<html><body><ul id='list'><li id='first'>F</li></ul></body></html>".to_string();
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(initial.clone()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "var f = document.createDocumentFragment();\
             var a = document.createElement('li'); a.id = 'a';\
             var b = document.createElement('li'); b.id = 'b';\
             f.appendChild(a); f.appendChild(b);\
             var list = document.querySelector('#list');\
             list.insertBefore(f, list.firstChild);",
        )
        .unwrap();
    // 入队 InsertFragmentBefore（非 InsertBefore 插 fragment 节点本身）。
    let used_flatten =
        mutations.lock().unwrap().iter().any(
            |m| matches!(m, DomMutation::InsertFragmentBefore { parent_selector, .. } if parent_selector == "#list"),
        );
    assert!(
        used_flatten,
        "insertBefore(fragment, ref) 应入队 InsertFragmentBefore（flatten）"
    );

    let ms = mutations.lock().unwrap().clone();
    let (out, _handles) = apply_mutations_to_html_with_handles(&initial, &ms).unwrap();
    // flatten 后顺序：a, b, first（fragment 子在 first 之前）。
    let ia = out.find("<li id=\"a\">").unwrap();
    let ib = out.find("<li id=\"b\">").unwrap();
    let ifirst = out.find("<li id=\"first\">").unwrap();
    assert!(ia < ib && ib < ifirst, "flatten 后 a<b<first\n{out}");
}

#[test]
fn test_fragment_flatten_all_insertion_paths_e2e() {
    // R2689：闭合 fragment flatten 同类 bug——prepend/before/after/replaceChild 接 fragment
    // 须 flatten 子节点（非插 wrapper）。经 JS→mutation→apply 序列化验最终 DOM 序。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let initial = "<html><body><div id='t'>X</div></body></html>".to_string();
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(initial.clone()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // prepend(fragment)：fragment 子成为 #t 首子（在 X 前）。
    sandbox
        .execute(
            "var f1=document.createDocumentFragment();\
             var a=document.createElement('a'); var b=document.createElement('b');\
             f1.appendChild(a); f1.appendChild(b);\
             document.querySelector('#t').prepend(f1);",
        )
        .unwrap();
    let ms1 = mutations.lock().unwrap().clone();
    let (out1, _) = apply_mutations_to_html_with_handles(&initial, &ms1).unwrap();
    // #t 内：a, b, X（fragment 子在前）。
    let o1a = out1.find("<a>").unwrap();
    let o1b = out1.find("<b>").unwrap();
    let o1x = out1.find("X</div>").unwrap();
    assert!(o1a < o1b && o1b < o1x, "prepend(fragment): a<b<X\n{out1}");

    // before(fragment)：fragment 子作 #t 前兄弟。
    mutations.lock().unwrap().clear();
    // 测试内 drain → 同步 bump drain 代际（增量视图链前提，见 MUT_DRAIN_GEN）。
    crate::js_dom_bridge::bump_mut_drain_gen();
    sandbox
        .execute(
            "var f2=document.createDocumentFragment();\
             var c=document.createElement('c');\
             f2.appendChild(c);\
             document.querySelector('#t').before(f2);",
        )
        .unwrap();
    let ms2 = mutations.lock().unwrap().clone();
    let (out2, _) = apply_mutations_to_html_with_handles(&out1, &ms2).unwrap();
    let o2c = out2.find("<c>").unwrap();
    let o2t = out2.find("<div id=\"t\">").unwrap();
    assert!(o2c < o2t, "before(fragment): c 在 #t 前\n{out2}");

    // after(fragment)：fragment 子作 #t 后兄弟。
    mutations.lock().unwrap().clear();
    // 测试内 drain → 同步 bump drain 代际（增量视图链前提，见 MUT_DRAIN_GEN）。
    crate::js_dom_bridge::bump_mut_drain_gen();
    sandbox
        .execute(
            "var f3=document.createDocumentFragment();\
             var d=document.createElement('d');\
             f3.appendChild(d);\
             document.querySelector('#t').after(f3);",
        )
        .unwrap();
    let ms3 = mutations.lock().unwrap().clone();
    let (out3, _) = apply_mutations_to_html_with_handles(&out2, &ms3).unwrap();
    let o3t = out3.find("<div id=\"t\">").unwrap();
    let o3d = out3.find("<d>").unwrap();
    assert!(o3t < o3d, "after(fragment): d 在 #t 后\n{out3}");

    // replaceChild(fragment, old)：fragment 子替换 #t（old=#t）。
    mutations.lock().unwrap().clear();
    // 测试内 drain → 同步 bump drain 代际（增量视图链前提，见 MUT_DRAIN_GEN）。
    crate::js_dom_bridge::bump_mut_drain_gen();
    sandbox
        .execute(
            "var f4=document.createDocumentFragment();\
             var e=document.createElement('e');\
             f4.appendChild(e);\
             var body=document.querySelector('body');\
             body.replaceChild(f4, document.querySelector('#t'));",
        )
        .unwrap();
    let ms4 = mutations.lock().unwrap().clone();
    let (out4, _) = apply_mutations_to_html_with_handles(&out3, &ms4).unwrap();
    assert!(out4.contains("<e>"), "replaceChild(fragment): e 替换 #t\n{out4}");
    assert!(
        !out4.contains("<div id=\"t\">"),
        "replaceChild(fragment): #t 应被移除\n{out4}"
    );
}

#[test]
fn test_parent_node_nested_e2e() {
    // R2690：parentNode/parentElement 嵌套正确性（旧 stub 恒返 body）。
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
        "<html><body><div id='outer'><div id='inner'>x</div></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // inner.parentNode.id === 'outer'（旧 stub 错返 body → id ''）。
    sandbox
        .execute("globalThis.__p = document.querySelector('#inner').parentNode.id;")
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__p").unwrap().value, "outer");
    // inner.parentElement 同。
    sandbox
        .execute("globalThis.__pe = document.querySelector('#inner').parentElement.id;")
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__pe").unwrap().value, "outer");
    // outer.parentNode.tagName === 'BODY'。
    sandbox
        .execute("globalThis.__op = document.querySelector('#outer').parentNode.tagName;")
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__op").unwrap().value, "BODY");
    // js-dom M4 R79：html.parentNode 现为 document（spec Node.parentNode：documentElement 的
    // 父是 Document——旧断言 null；contains/compareDocumentPosition 的树链前提）。
    sandbox
        .execute("globalThis.__hp = document.querySelector('html').parentNode === document;")
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__hp").unwrap().value, "true");
}

#[test]
fn test_default_submit_button_selector_r3254_k3() {
    // R3254-K3 切片 B（keyboard goal，2026-09-07）：隐式提交 default button 解析——
    // tree order 首个 submit button；`<button>` 无 type 默认 submit；disabled 不影响
    // 存在性判定（禁用由 webview 探针处理）。无 submit button → None。
    use crate::js_dom_bridge::{default_submit_button_selector, enclosing_form_selector};
    let html = r#"<html><body>
<form id="f1"><input id="t" name="q"><input id="s" type="submit" disabled></form>
<form id="f2"><input id="t2"><button id="b2">go</button></form>
<form id="f3"><input id="t3"></form>
</body></html>"#;
    // f1：submit input 存在（disabled 仍算 default button）。
    let f1 = enclosing_form_selector(html, "#t").unwrap();
    let got1 = default_submit_button_selector(html, &f1).expect("f1 default button");
    assert!(got1.contains("#s"), "f1 default button 应为 #s（got {got1}）");
    // f2：`<button>`（无 type）= submit。
    let f2 = enclosing_form_selector(html, "#t2").unwrap();
    let got2 = default_submit_button_selector(html, &f2).expect("f2 default button");
    assert!(got2.contains("#b2"), "f2 default button 应为 #b2（got {got2}）");
    // f3：无 submit button。
    let f3 = enclosing_form_selector(html, "#t3").unwrap();
    assert_eq!(default_submit_button_selector(html, &f3), None, "f3 无 default button");
}

#[test]
fn test_default_submit_button_selector_first_in_tree_order_p1() {
    // P1（site-opt google，2026-10-15）：default button = spec「tree order 首个 submit
    // button」。回归：多 submit button 表单必须选中**首个**（<input name=btnK> 在前、
    // <input name=btnI> 在后 → btnK；含嵌套祖先也应保持 tree order 先序命中）。
    use crate::js_dom_bridge::{default_submit_button_selector, enclosing_form_selector};
    // flat：q、btnK、btnI 三兄弟，tree order 首个 submit = btnK。
    let flat = r#"<html><body>
<form id="f1"><input name="q"><input type="submit" id="btnK" name="btnK" value="Google Search"><input type="submit" id="btnI" name="btnI" value="Lucky"></form>
</body></html>"#;
    let f1 = enclosing_form_selector(flat, "input[name=q]").unwrap();
    let got = default_submit_button_selector(flat, &f1).expect("f1 default button");
    assert!(got.contains("#btnK"), "flat 表单首个 submit 应为 btnK（got {got}）");
    assert!(!got.contains("#btnI"), "不得选中 btnI（末尾 submit，got {got}）");

    // 嵌套：div 内 btnK 后于... btnK 在 btnI 之前（tree order），首个仍为 btnK。
    let nested = r#"<html><body>
<form id="f2"><div><input type="submit" id="btnK" name="btnK"></div><input type="submit" id="btnI" name="btnI"></form>
</body></html>"#;
    let f2 = enclosing_form_selector(nested, "input[name=btnI]").unwrap();
    let got2 = default_submit_button_selector(nested, &f2).expect("f2 default button");
    assert!(got2.contains("#btnK"), "嵌套表单首个 submit 应为 btnK（got {got2}）");
    assert!(!got2.contains("#btnI"), "不得选中 btnI（got {got2}）");
}

#[test]
fn test_serialization_form_roundtrip_r3254_k3_probe() {
    // R3254-K3 切片 C 探针：连续两次 insertAdjacentHTML(form) 后 serialize→re-parse 的
    // 保真度——form element pointer 语义下 form 结构是否丢失（WPT implicit-submission
    // subtest 2 的 live 层分歧根因）。
    use crate::js_dom_bridge::{apply_mutations_to_html, parse_html, find_by_selector};
    let html = "<html><body><div id=log></div></body></html>";
    let frag = "<iframe name=\"f0\"></iframe><form action=\"about:blank\"><input name=text value=abc><input name=submitButton type=submit></form>";
    let m1 = crate::js_dom_bridge::DomMutation::InsertAdjacentHtml {
        selector: "body".into(),
        position: "afterbegin".into(),
        html: frag.into(),
    };
    let once = apply_mutations_to_html(html, std::slice::from_ref(&m1)).unwrap();
    let twice = apply_mutations_to_html(&once, std::slice::from_ref(&m1)).unwrap();
    // 再解析两次 apply 后的串：两个 form 应都存在且各含 2 个 input。
    let doc = parse_html(&twice);
    let forms = doc.query_selector_all(doc.root(), "form");
    println!("[PROBE] forms after 2x apply = {}", forms.len());
    let doc2 = parse_html(&once);
    let forms1 = doc2.query_selector_all(doc2.root(), "form");
    println!("[PROBE] forms after 1x apply = {}", forms1.len());
    println!("[PROBE] once = {}", once);
    println!("[PROBE] twice = {}", twice);
    assert_eq!(forms1.len(), 1);
    assert_eq!(forms.len(), 2, "serialize→re-parse 往返后 form 结构应保真");
}

#[test]
fn test_class_decl_global_export_r3254_k3() {
    // R3254-E2 切片 7（editing goal，2026-09-07）：顶层 `class NAME` 的全局发布——
    // strict eval 独立变量环境下类声明困在 eval 作用域，跨 `<script>` 不可见
    // （editor-test-utils.js 的 EditorTestUtils → deleteFromDocument-HTMLDetails
    // test() 全不注册）。script_run_classic_page 的行首 class 导出应使第二脚本可见。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    let wrapped = crate::js_dom_bridge::script_run_classic_page(
        "class ZooKeeper { greet() { return 'hi'; } }",
        0,
        None,
    );
    sandbox
        .execute(&wrapped)
        .unwrap();
    sandbox
        .execute(&crate::js_dom_bridge::script_run_classic_page(
            "globalThis.__r = (typeof ZooKeeper) + '/' + (new ZooKeeper().greet());",
            1,
            None,
        ))
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r)").unwrap().value,
        "function/hi",
        "顶层 class 声明须跨脚本全局可见（script_run_classic_page class 导出）",
    );
}

#[test]
fn test_delete_contents_cross_element_r3254_k3_probe() {
    // R3254-E2 切片 8 探针：跨元素 deleteContents 后 div.innerHTML 读回（HTMLDetails
    // 13F 根因定位——host 读 stale vs 本地视图）。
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
        "<html><body><div id=container>abc<details><summary>def</summary>ghi</details>jkl</div></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    // 形态 A：初始 doc 子直接建域（bridge 视图全链 ✓）。
    sandbox
        .execute(
            r##"
var div = document.getElementById('container');
var abc = div.firstChild;          // text 'abc'
var jkl = div.lastChild;           // text 'jkl'
var r = document.createRange();
r.setStart(abc, 3);
r.setEnd(jkl, 0);
globalThis.__st = [];
getSelection().removeAllRanges();
getSelection().addRange(r);
getSelection().deleteFromDocument();
__st.push('A:html=' + div.innerHTML);
"##,
        )
        .unwrap();
    // 形态 C：端点即 cac 边界形态（div@1 → details@2）——deleteFromDocument-HTMLDetails
    // 首案的 R268 路径索引覆盖。
    sandbox
        .execute(
            r##"
var div3 = document.createElement('div');
div3.id = 'container3';
document.body.appendChild(div3);
div3.innerHTML = 'abc<details><summary>def</summary>ghi</details>jkl';
var r3 = document.createRange();
r3.setStart(div3, 1);
r3.setEnd(div3.firstChild.nextSibling, 2);
getSelection().removeAllRanges();
getSelection().addRange(r3);
getSelection().deleteFromDocument();
__st.push('C:html=' + div3.innerHTML);
"##,
        )
        .unwrap();
    // 形态 B：innerHTML setter 先行（WPT setupEditingHost 同款）→ 解析子建域 → delete。
    sandbox
        .execute(
            r##"
var div2 = document.createElement('div');
div2.id = 'container2';
document.body.appendChild(div2);
div2.innerHTML = 'abc<details><summary>def</summary>ghi</details>jkl';
var abc2 = div2.firstChild;
var jkl2 = div2.lastChild;
var r2 = document.createRange();
r2.setStart(abc2, 3);
r2.setEnd(jkl2, 0);
getSelection().removeAllRanges();
getSelection().addRange(r2);
getSelection().deleteFromDocument();
__st.push('B:html=' + div2.innerHTML);
"##,
        )
        .unwrap();
    let st = sandbox.execute("String(globalThis.__st)").unwrap().value;
    println!("[PROBE-DEL] {st}");
}

#[test]
fn test_text_decoder_legacy_labels_encoding_compat_m2() {
    // encoding-compat M2：TextDecoder labels 标签匹配 + legacy 编码解码（host
    // __zw_text_* 面）。验：标签大小写/whitespace trample 全表匹配 → .encoding 规范名；
    // 未知标签 / replacement 编码构造 → RangeError；windows-1252 / GBK / GB18030 /
    // iso-2022-jp / utf-16le 解码真值；fatal malformed → TypeError；ignoreBOM 保留
    // U+FEFF；stream:true 跨调用模式机驻留。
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

    // 标签全表匹配：trample + 大小写不敏感（spec get-an-encoding-by-label）。
    assert_eq!(
        sandbox.execute("new TextDecoder('  windows-1252\t').encoding").unwrap().value,
        "windows-1252"
    );
    assert_eq!(
        sandbox.execute("new TextDecoder('CP1252').encoding").unwrap().value,
        "windows-1252"
    );
    assert_eq!(sandbox.execute("new TextDecoder('GBK').encoding").unwrap().value, "gbk");
    assert_eq!(sandbox.execute("new TextDecoder('Shift_JIS').encoding").unwrap().value, "shift_jis");
    // utf-16 标签 → utf-16le 规范名（spec：BOM 嗅探缺省语义）。
    assert_eq!(sandbox.execute("new TextDecoder('utf-16').encoding").unwrap().value, "utf-16le");
    // 未知标签 → RangeError。
    assert!(sandbox
        .execute("try { new TextDecoder('invalid-invalidLabel'); 'no-throw' } catch (e) { e.constructor.name + ':' + (e instanceof RangeError) }")
        .unwrap()
        .value
        .contains("RangeError:true"));
    // NUL 污染标签 → RangeError（api-invalid-label 面）。
    assert_eq!(
        sandbox
            .execute("try { new TextDecoder('\\0unicode-1-1-utf-8'); 'no-throw' } catch (e) { e instanceof RangeError }")
            .unwrap()
            .value,
        "true"
    );
    // replacement 编码构造 → RangeError（api-replacement-encodings 面）。
    assert_eq!(
        sandbox
            .execute("try { new TextDecoder('csiso2022kr'); 'no-throw' } catch (e) { e instanceof RangeError }")
            .unwrap()
            .value,
        "true"
    );

    // legacy 解码真值：windows-1252 0x80 → €（单字节表）。
    assert_eq!(
        sandbox
            .execute("new TextDecoder('windows-1252').decode(new Uint8Array([0x41,0x80]))")
            .unwrap()
            .value,
        "A€"
    );
    // GBK 双字节：0x81 0x40 → U+4E02（index-gbk[0]）。
    assert_eq!(
        sandbox
            .execute("new TextDecoder('GBK').decode(new Uint8Array([0x81,0x40])).charCodeAt(0).toString(16)")
            .unwrap()
            .value,
        "4e02"
    );
    // GB18030 四字节线性指针 0 → U+0080。
    assert_eq!(
        sandbox
            .execute("new TextDecoder('gb18030').decode(new Uint8Array([0x81,0x30,0x81,0x30])).charCodeAt(0)")
            .unwrap()
            .value,
        "128"
    );
    // iso-2022-jp ESC ( B 回 ASCII + ESC $ B 双字节（WPT iso-2022-jp-decoder 向量）。
    assert_eq!(
        sandbox
            .execute("new TextDecoder('ISO-2022-JP').decode(new Uint8Array([0x1b,0x28,0x42,0x50]))")
            .unwrap()
            .value,
        "P"
    );
    // utf-16le + BOM 剥除（spec decode-BOM）；ignoreBOM 保留 U+FEFF。
    assert_eq!(
        sandbox
            .execute("new TextDecoder('utf-16le').decode(new Uint8Array([0xff,0xfe,0x7a,0]))")
            .unwrap()
            .value,
        "z"
    );
    assert_eq!(
        sandbox
            .execute("new TextDecoder('utf-16le',{ignoreBOM:true}).decode(new Uint8Array([0xff,0xfe,0x7a,0])).charCodeAt(0).toString(16)")
            .unwrap()
            .value,
        "feff"
    );

    // fatal：utf-16be 孤立尾字节 → TypeError；错误后 decoder 重建可复用（spec reset）。
    assert_eq!(
        sandbox
            .execute("var fd = new TextDecoder('utf-16be',{fatal:true}); try { fd.decode(new Uint8Array([0,0xa2,0x7a])); 'no-throw' } catch (e) { e.constructor.name }")
            .unwrap()
            .value,
        "TypeError"
    );
    assert_eq!(
        sandbox
            .execute("fd.decode(new Uint8Array([0,0xa2]))")
            .unwrap()
            .value,
        "¢"
    );

    // stream:true 跨 decode 调用：iso-2022-jp 模式机驻留（首块 ESC ( B 不 flush，次块裸 0x50 仍 ASCII）。
    assert_eq!(
        sandbox
            .execute("var sd = new TextDecoder('ISO-2022-JP'); sd.decode(new Uint8Array([0x1b,0x28,0x42]),{stream:true}) + sd.decode(new Uint8Array([0x50]))")
            .unwrap()
            .value,
        "P"
    );
    // 非 stream flush 后重置（下轮 decode 序列全新状态）。
    assert_eq!(
        sandbox
            .execute("var rd = new TextDecoder('windows-1252'); rd.decode(new Uint8Array([0x41])) + rd.decode(new Uint8Array([0x41]))")
            .unwrap()
            .value,
        "AA"
    );

    // fatal stream 错误后 iso-2022-jp 转义态保留（spec do not flush 置位不重置 decoder——
    // 唯一状态合法存续的解码器；stream 面错误后 shim 不重建 handle，WPT textdecoder-mistakes
    // `fatal stream: iso-2022-jp` 等价本地锁定）。
    assert_eq!(
        sandbox
            .execute("var fd1 = new TextDecoder('iso-2022-jp',{fatal:true}); fd1.decode(new Uint8Array([0x7e]))")
            .unwrap()
            .value,
        "~"
    );
    assert_eq!(
        sandbox
            .execute("try { fd1.decode(new Uint8Array([0x1b,0x28,0x4a,0xff]),{stream:true}); 'no-throw' } catch (e) { e.constructor.name }")
            .unwrap()
            .value,
        "TypeError"
    );
    assert_eq!(
        sandbox
            .execute("fd1.decode(new Uint8Array([0x7e])).charCodeAt(0).toString(16)")
            .unwrap()
            .value,
        "203e"
    );

    // UTF-8 主干零回归（host 未触路径——纯 JS 快路仍剥 BOM）。
    assert_eq!(
        sandbox
            .execute("new TextDecoder().decode(new Uint8Array([0xef,0xbb,0xbf,0x7a]))")
            .unwrap()
            .value,
        "z"
    );
}

#[test]
fn test_document_cookie_semantics_c2k() {
    // cookies-compat M2（2026-10-12）：document.cookie 语义收敛回归——RFC 6265bis
    // §5.1/§5.5/§5.6 window 面核心语义单测（WPT cookies corpus 可执行子集为验收
    // 标尺，`make testharness-cookies` 为常驻断言集；此处锁最小语义不随 shim 回退）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // CTL 拒收（整串 %x00-08/%x0A-1F/%x7F → 忽略整条；HTAB 豁免）。
    sandbox.execute("__zwDeleteAllCookies()").unwrap();
    sandbox
        .execute("document.cookie = 'bad\\u0000name=1'").unwrap();
    sandbox
        .execute("document.cookie = 'badname=\\u00071'").unwrap();
    assert_eq!(sandbox.execute("document.cookie").unwrap().value, "");
    sandbox.execute("document.cookie = 'tab\\tname=1'").unwrap();
    assert_eq!(
        sandbox.execute("document.cookie").unwrap().value,
        "tab\tname=1",
        "HTAB 在 name 内豁免，原样存储"
    );

    // 刀ckjar（2026-12-23）：无 '=' 或空 name → nameless 形（bis §5.6——name 空、
    // value 取整段；同空 name 互覆，读回仅 value 不带 '='；WPT name.html 判据面，
    // `=empty` 覆盖 `novalue` 后存 "empty"）。
    sandbox.execute("__zwDeleteAllCookies()").unwrap();
    sandbox.execute("document.cookie = 'novalue'").unwrap();
    sandbox.execute("document.cookie = '=empty'").unwrap();
    assert_eq!(
        sandbox.execute("document.cookie").unwrap().value,
        "empty",
        "nameless 同名覆盖，读回仅 value 不带 '='"
    );

    // expires：过去拒收，未来保留（RFC 1123 cookie-date）。
    sandbox.execute("__zwDeleteAllCookies()").unwrap();
    sandbox
        .execute("document.cookie = 'past=1; Expires=Thu, 10 Apr 1980 16:33:12 GMT'")
        .unwrap();
    assert_eq!(sandbox.execute("document.cookie").unwrap().value, "");
    sandbox
        .execute("document.cookie = 'future=1; Expires=Fri, 01 Jan 2038 00:00:00 GMT'")
        .unwrap();
    assert_eq!(sandbox.execute("document.cookie").unwrap().value, "future=1");

    // max-age：<=0 即刻过期；非法值仅忽略属性。
    sandbox.execute("__zwDeleteAllCookies()").unwrap();
    sandbox.execute("document.cookie = 'gone=1; Max-Age=0'").unwrap();
    assert_eq!(sandbox.execute("document.cookie").unwrap().value, "");
    sandbox.execute("document.cookie = 'keep=1; Max-Age=1000'").unwrap();
    assert_eq!(sandbox.execute("document.cookie").unwrap().value, "keep=1");
    sandbox.execute("__zwDeleteAllCookies()").unwrap();
    sandbox.execute("document.cookie = 'nan=1; Max-Age=abc, 500'").unwrap();
    assert_eq!(
        sandbox.execute("document.cookie").unwrap().value,
        "nan=1",
        "Max-Age 非法值忽略属性，cookie 本体保留"
    );

    // 覆盖语义：同 name 替换值且保留创建序。
    sandbox.execute("__zwDeleteAllCookies()").unwrap();
    sandbox.execute("document.cookie = 'a=1'").unwrap();
    sandbox.execute("document.cookie = 'b=2'").unwrap();
    sandbox.execute("document.cookie = 'a=3'").unwrap();
    assert_eq!(
        sandbox.execute("document.cookie").unwrap().value,
        "a=3; b=2",
        "覆盖保留首设创建序（bis §5.6 creation-time）"
    );

    // path 可见性：Path=/a 在默认文档（/）不可见；显式 Path=/ 可见。
    sandbox.execute("__zwDeleteAllCookies()").unwrap();
    sandbox.execute("document.cookie = 'deep=1; Path=/a'").unwrap();
    sandbox.execute("document.cookie = 'root=2; Path=/'").unwrap();
    assert_eq!(
        sandbox.execute("document.cookie").unwrap().value,
        "root=2",
        "Path 不匹配（默认文档 /）不可见"
    );

    // domain 属性：非本源域整废；同域保留。默认沙箱 host 为空 → 任何 Domain 属性
    // 都不 domain-match → 整废。
    sandbox.execute("__zwDeleteAllCookies()").unwrap();
    sandbox
        .execute("document.cookie = 'alien=1; Domain=example.com'")
        .unwrap();
    assert_eq!(sandbox.execute("document.cookie").unwrap().value, "");

    // __Host- / __Secure- prefix（大小写不敏感）。
    sandbox.execute("__zwDeleteAllCookies()").unwrap();
    sandbox.execute("document.cookie = '__Secure-a=1; Path=/'").unwrap();
    assert_eq!(sandbox.execute("document.cookie").unwrap().value, "");
    sandbox
        .execute("document.cookie = '__SeCuRe-a=1; Secure; Path=/'")
        .unwrap();
    assert_eq!(
        sandbox.execute("document.cookie").unwrap().value,
        "__SeCuRe-a=1",
        "name 大小写原样保留（仅前缀匹配不敏感）"
    );
    sandbox.execute("__zwDeleteAllCookies()").unwrap();
    sandbox
        .execute("document.cookie = '__Host-b=1; Secure; Path=/'")
        .unwrap();
    assert_eq!(sandbox.execute("document.cookie").unwrap().value, "__Host-b=1");
    sandbox.execute("__zwDeleteAllCookies()").unwrap();
    sandbox
        .execute("document.cookie = '__Host-b=1; Secure; Path=/; Domain=example.com'")
        .unwrap();
    assert_eq!(sandbox.execute("document.cookie").unwrap().value, "");
    sandbox
        .execute("document.cookie = '__HOST-b=1; Path=/'")
        .unwrap();
    assert_eq!(
        sandbox.execute("document.cookie").unwrap().value,
        "",
        "__Host- 缺 Secure → 拒（默认沙箱非 https）"
    );

    // HttpOnly 属性经 document.cookie 整条忽略（RFC 6265 §5.3 步骤 6）；HTAB 在属性
    // 名内部（"Http\tOnly"）不识别为 HttpOnly——cookie 本体保留。
    sandbox.execute("__zwDeleteAllCookies()").unwrap();
    sandbox.execute("document.cookie = 'hp=1; HttpOnly'").unwrap();
    assert_eq!(
        sandbox.execute("document.cookie").unwrap().value,
        "",
        "HttpOnly 属性 → 整条忽略"
    );
    sandbox.execute("document.cookie = 'hptab=1; Http\\tOnly;'").unwrap();
    assert_eq!(
        sandbox.execute("document.cookie").unwrap().value,
        "hptab=1",
        "HTAB 在 HttpOnly 属性名内部 → 属性未知，cookie 保留"
    );

    // __Http- / __Host-Http- 前缀（Chromium HttpOnly 前缀扩展，WPT corpus 口径）：
    // 经 DOM 恒拒收（HttpOnly 属性整条忽略 → 前缀必需属性不可达）。
    sandbox.execute("__zwDeleteAllCookies()").unwrap();
    sandbox.execute("document.cookie = '__Http-c=1; Path=/'").unwrap();
    sandbox
        .execute("document.cookie = '__Http-c=1; Secure; Path=/'")
        .unwrap();
    sandbox
        .execute("document.cookie = '__Http-c=1; Secure; Path=/; HttpOnly'")
        .unwrap();
    sandbox
        .execute("document.cookie = '__Host-Http-d=1; Secure; Path=/'")
        .unwrap();
    assert_eq!(
        sandbox.execute("document.cookie").unwrap().value,
        "",
        "__Http- / __Host-Http- 经 document.cookie 恒拒收"
    );
}

/// R5294（html-syntax-compat）：fragment 解析不 trim——`innerHTML`/`insertAdjacentHTML`/
/// `outerHTML` setter 入参串的首尾空白属文本节点内容（spec fragment parsing algorithm
/// 无 trim 步骤）。旧 `replace_inner_html` 先 `html.trim()` 再解析，`x.innerHTML =
/// "…parent. "` 尾随空格在 DOM 构建前丢失（WPT css/selectors/dir-style-04 行中缺格翻红）。
#[test]
fn test_apply_set_inner_html_trailing_ws_preserved_r5294() {
    let html = "<html><body><div id='d'></div></body></html>";
    let out = apply_mutations_to_html(
        html,
        &[DomMutation::SetInnerHtml {
            selector: "#d".into(),
            html: "This span should inherit dir from the parent. ".into(),
        }],
    )
    .unwrap();
    assert!(
        out.contains("<div id=\"d\">This span should inherit dir from the parent. </div>"),
        "innerHTML 尾随空格应保留（dir-style-04 行中缺格根因），got: {out}"
    );
}

/// R5294：前导空白同样保留（host 树与 shim 本地视图逐子对齐的前提——t7-r2/D1
/// child-index 对齐契约现建立在两端都解析原文串上）。
#[test]
fn test_apply_set_inner_html_leading_ws_preserved_r5294() {
    let html = "<html><body><div id='d'></div></body></html>";
    let out = apply_mutations_to_html(
        html,
        &[DomMutation::SetInnerHtml {
            selector: "#d".into(),
            html: "\n<div class=\"a\"></div>".into(),
        }],
    )
    .unwrap();
    assert!(
        out.contains("<div id=\"d\">\n<div class=\"a\"></div></div>"),
        "innerHTML 前导空白文本节点应保留（shim 视图 child-index 对齐前提），got: {out}"
    );
}

/// R5294：`insertAdjacentHTML`/`outerHTML` 同一语义（spec fragment parsing 无 trim）。
/// 片段串首尾均为空白文本节点（端侧空白才是旧 trim 的作用面）。
#[test]
fn test_apply_insert_adjacent_html_and_outer_html_ws_preserved_r5294() {
    let html = "<html><body><div id='d'><span id='s'></span></div></body></html>";
    let out = apply_mutations_to_html(
        html,
        &[
            DomMutation::InsertAdjacentHtml {
                selector: "#d".into(),
                position: "beforeend".into(),
                html: "x. ".into(),
            },
            DomMutation::SetOuterHtml {
                selector: "#s".into(),
                html: " <b>y</b> ".into(),
            },
        ],
    )
    .unwrap();
    assert!(
        out.contains("<div id=\"d\"> <b>y</b> x. </div>"),
        "IAH/outerHTML 片段端侧空白应保留，got: {out}"
    );
}

#[test]
fn test_origin_agent_cluster_getter_k323() {
    // 刀k323：originAgentCluster 主窗 meta 面——`.headers` sidecar
    // `Origin-Agent-Cluster: ?1` 头转注入 `<meta http-equiv>`（runner
    // inject_origin_agent_cluster_sidecar_meta 同形）后 getter 翻 true
    //（getter-special-cases data-url-yes/javascript-url-yes 父窗钉定——javascript:
    // 子文档经 about:blank 继承父值）；?0/缺省 site-keyed false；k295 CSP
    // sandbox opaque 面承持（blocked 判定先于 OAC 值——opaque origin 恒
    // origin-keyed）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 夹具＝扫描消费面手工对象（head.getElementsByTagName('meta') + getAttribute）——
    // 裸沙箱无宿主解析回调，DOMParser thin doc querySelector 恒 null（探针实证
    // head=false）；真文档 head/meta 全 surface 由语料家族 A/B 实测钉定
    //（getter-special-cases 四页 F2P＋csp-sandbox 双页承持）。document 换装走
    // __zwSwapDocumentRef（k139 readonly accessor，plain 赋值静默失效——part06
    // 工厂注记同款），shim 换装路由 part03 同形。
    sandbox
        .execute(
            "globalThis.__k323Doc = function (metas) { \
               return { head: { getElementsByTagName: function (tag) { \
                 return tag === 'meta' ? metas : []; } } }; }; \
             globalThis.__k323Meta = function (he, ct) { \
               return { getAttribute: function (n) { \
                 if (n === 'http-equiv') return he; \
                 if (n === 'content') return ct; \
                 return null; } }; }; \
             globalThis.__k323SetDoc = function (metas) { \
               globalThis.__zwSwapDocumentRef(__k323Doc(metas)); };",
        )
        .unwrap();

    // ?1 meta → origin-keyed true。
    assert_eq!(
        sandbox
            .execute(
                "__k323SetDoc([__k323Meta('Origin-Agent-Cluster', '?1')]); \
                 String(originAgentCluster)"
            )
            .unwrap()
            .value,
        "true"
    );
    // ?0 meta → site-keyed false。
    assert_eq!(
        sandbox
            .execute(
                "__k323SetDoc([__k323Meta('Origin-Agent-Cluster', '?0')]); \
                 String(originAgentCluster)"
            )
            .unwrap()
            .value,
        "false"
    );
    // 缺省（无 OAC meta）→ false。
    assert_eq!(
        sandbox
            .execute("__k323SetDoc([]); String(originAgentCluster)")
            .unwrap()
            .value,
        "false"
    );
    // k295 面承持：CSP sandbox（缺 allow-same-origin → opaque）+ OAC ?0 并存
    // → 恒 origin-keyed true（blocked 先于 OAC 值，spec opaque 恒 origin-keyed）。
    assert_eq!(
        sandbox
            .execute(
                "__k323SetDoc([\
                 __k323Meta('Content-Security-Policy', 'sandbox allow-scripts'), \
                 __k323Meta('Origin-Agent-Cluster', '?0')]); String(originAgentCluster)"
            )
            .unwrap()
            .value,
        "true"
    );
}

// 刀k482 面收编（wptfyi-net url setters/origin 刀）——Rust 层 set_url_part 纯函数
// 直调断言，覆盖六族修复：
// ① host/hostname setter IgnoreInvalidPunycode 臂（whatwg/url#737，crate 硬拒的
//    xn-- 形标签原样保留＝WPT toascii/url-setters 期望；userinfo/port 保真）；
// ② 非 special 无 host hostname setter 后 crate 序列化 '/.' 转义标记剥除（spec：
//    host 置位后 '//p' 不再歧义 authority）；
// ③ 非 special 无 host pathname 手工组段（'..' pop、'.' 字面保留、'//' 头 '/.'
//    转义、'' → '/' 不可擦除、crate 漏 '^' 补编 %5E——a: 大表面）；
// ④ 组件臂 opaque path 空格规范化（search='' 后尾随空格落 %20）；
// ⑤ blob origin 内层 http/https 白名单（ftp/ws/wss/双层 blob → null）。
#[test]
fn test_set_url_part_faces_k482() {
    use super::*;
    // ① xn-- 形标签原样保留＋userinfo/port 保真。
    let r = set_url_part("https://example.com/", "host", "xn--a");
    assert!(r.contains("\"href\":\"https://xn--a/\""), "host xn--a: {r}");
    let r = set_url_part("https://example.com/", "hostname", "xn--");
    assert!(r.contains("\"href\":\"https://xn--/\""), "hostname xn--: {r}");
    let r = set_url_part("https://user:pw@x:8080/p", "hostname", "xn--a");
    assert!(
        r.contains("\"href\":\"https://user:pw@xn--a:8080/p\""),
        "hostname xn--a userinfo/port: {r}"
    );
    // 非 IDNA 失败面维持 no-op：非 ASCII 标签（xn--a.ß）与纯非法形。
    assert_eq!(set_url_part("https://example.com/", "host", "xn--a.ß"), "");
    // ② '/.' 转义标记剥除（crate 对 host 面＋path // 头插入；实 host 与空 host 双形）。
    let r = set_url_part("non-spec:/.//p", "hostname", "h");
    assert!(r.contains("\"href\":\"non-spec://h//p\""), "hostname h strip: {r}");
    let r = set_url_part("non-spec:/.//p", "hostname", "");
    assert!(r.contains("\"href\":\"non-spec:////p\""), "hostname empty strip: {r}");
    // ③ 手工组段：'..' pop、'.' 字面保留、'//' 头 '/.' 转义、'' → '/'、'^' 补编。
    for value in ["/.//p", "/..//p", "//p"] {
        let r = set_url_part("non-spec:/", "pathname", value);
        assert!(
            r.contains("\"href\":\"non-spec:/.//p\""),
            "pathname {value:?} marker: {r}"
        );
    }
    let r = set_url_part("non-spec:/.//", "pathname", "p");
    assert!(r.contains("\"href\":\"non-spec:/p\""), "pathname p drop marker: {r}");
    let r = set_url_part("foo:/some/path", "pathname", "");
    assert!(r.contains("\"href\":\"foo:/\""), "pathname empty path-only: {r}");
    let r = set_url_part("a:/", "pathname", " \t\n!\"#$%&'()*+,-./09:;<=>?@AZ[\\]^_`az{|}~");
    assert!(
        r.contains("\"pathname\":\"/%20!%22%23$%&'()*+,-./09:;%3C=%3E%3F@AZ[\\\\]%5E_%60az%7B|%7D~\""),
        "pathname default encode set: {r}"
    );
    // ④ opaque path 空格规范化：search/hash 清除后尾随空格 %20。
    let r = set_url_part("data:space ?query", "search", "");
    assert!(r.contains("\"href\":\"data:space%20\""), "search empty trailing: {r}");
    let r = set_url_part("data:space    #fragment", "hash", "");
    assert!(
        r.contains("\"href\":\"data:space   %20\""),
        "hash empty trailing spaces: {r}"
    );
    // ⑤ blob origin：内层非 http/https（ftp/ws/双层 blob）→ null；内层 https 保持。
    let r = set_url_part("blob:ftp://host/path", "search", "");
    assert!(r.contains("\"origin\":\"null\""), "blob ftp origin null: {r}");
    let r = set_url_part("blob:https://example.org/", "search", "");
    assert!(
        r.contains("\"origin\":\"https://example.org\""),
        "blob https origin kept: {r}"
    );
}
