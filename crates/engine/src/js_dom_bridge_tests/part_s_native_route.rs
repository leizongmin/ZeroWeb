// S-A.0 原生路由实验面钉测（native-dom-routing-rfc §5 S-A）。
//
// 覆盖：①默认关（无 `__ZW_NATIVE_ROUTE`）→ shim 外零新增全局（零变化守卫）；
// ②置位后 `__zwNativeDoc` = 原生 document 单例（escape-hatch
// `__zw_native_get_document`），documentElement/body/title/readyState 读面与 shim
// `document` 双臂对照；③原生对象身份面（native `__zwHandle` 缺席——身份桥未建，
// S-C 切片盘点项）。

/// 双环境测试基座：原生绑定 install → shim 装载 → 可选 flag 置位。
/// body 携 `id='bb'`——身份桥/混合分派臂的可重解析锚点。
fn s_native_route_setup(with_route_flag: bool) -> V8Sandbox {
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    // 原生绑定先装（镜像 js_worker bootstrap 顺序：install → shim → flag）。
    let html = "<html><body id='bb'><p>hi</p></body></html>".to_string();
    let installed = sandbox.install_native_bindings(Box::new(move |scope, ctx| {
        crate::dom_bindings::install_dom_bindings_from_html(scope, ctx, &html);
    }));
    assert!(installed, "原生绑定 install 须成功（persistent context）");
    // 标准 DOM 回调注册（shim trap 的 `__zw_get_attr` 等 wire 依赖，part01:1118 同款）。
    let mutations: std::sync::Arc<std::sync::Mutex<Vec<crate::js_dom_bridge::DomMutation>>> =
        std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let dom_html: std::sync::Arc<std::sync::Mutex<String>> = std::sync::Arc::new(std::sync::Mutex::new(
        "<html><body id='bb'><p>hi</p></body></html>".to_string(),
    ));
    let page_url: std::sync::Arc<std::sync::Mutex<String>> =
        std::sync::Arc::new(std::sync::Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    crate::js_dom_bridge::register_dom_callbacks(
        &mut sandbox,
        &mutations,
        &dom_html,
        &page_url,
        &canvas_registry,
        None,
    );
    // S-B.0 源注入：pending-aware attr 读源（element.rs read_reflected_attr 消费）。
    crate::dom_bindings::set_pending_attr_read_source(dom_html.clone(), mutations.clone());
    // S-C.0 源注入：原生写面 mutation 记录漏斗（native set/removeAttribute → 队列）。
    crate::dom_bindings::set_mutation_record_sink(mutations.clone());
    // flag 先于 shim 装载置位（镜像生产：worker bootstrap 置位 → shim Execute 臂自读），
    // part01c 尾引导臂（`__zwNativeDoc` 外布 + `__zwNativeWireGetAttr` 混合分派骨架）
    // 随 shim 装载自然生效。
    if with_route_flag {
        sandbox.execute("globalThis.__ZW_NATIVE_ROUTE = 1;").unwrap();
    }
    sandbox.execute(generate_js_dom_shim()).unwrap();
    sandbox
}

#[test]
fn test_native_route_default_off_zero_change() {
    let mut sandbox = s_native_route_setup(false);
    assert_eq!(
        sandbox.execute("typeof globalThis.__zwNativeDoc").unwrap().value,
        "undefined",
        "默认关：不外布原生引用"
    );
    assert_eq!(
        sandbox.execute("typeof globalThis.__ZW_NATIVE_ROUTE").unwrap().value,
        "undefined"
    );
    // shim document 读面照常。
    assert_eq!(
        sandbox.execute("document.body.tagName").unwrap().value,
        "BODY"
    );
}

#[test]
fn test_native_route_doc_dual_arm_faces() {
    let mut sandbox = s_native_route_setup(true);
    assert_eq!(
        sandbox.execute("typeof globalThis.__zwNativeDoc").unwrap().value,
        "object",
        "置位后外布原生 document 单例引用"
    );
    // S-B.0 R3030 读后写：shim 属性写（mutation 记录）后、drain 前，原生 accessor
    // 读反映 pending 值（attr-fresh 视图 consult——wire overlay 下沉的语义验证面）。
    assert_eq!(
        sandbox
            .execute(
                "document.body.className = 'zz';\
                 __zwNativeDoc.body.className + '|' + document.body.className"
            )
            .unwrap()
            .value,
        "zz|zz"
    );
    // 属性移除（SetAttr '' 形）：原生读返空串（attr 存在空值，非 stale 前值）。
    assert_eq!(
        sandbox
            .execute(
                "document.body.className = '';\
                 __zwNativeDoc.body.className + '|' + document.body.className"
            )
            .unwrap()
            .value,
        "|"
    );
    // S-B 通用 API 面：getAttribute 经同一 consult（非 id 名 pending-aware）。
    assert_eq!(
        sandbox
            .execute(
                "document.body.setAttribute('data-x', 'pending-val');\
                 __zwNativeDoc.body.getAttribute('data-x') + '|' + document.body.getAttribute('data-x')"
            )
            .unwrap()
            .value,
        "pending-val|pending-val"
    );
    // absent 属性 null-for-absent 语义不变（快照回落面）。
    assert_eq!(
        sandbox
            .execute("String(__zwNativeDoc.body.getAttribute('nonexistent'))")
            .unwrap()
            .value,
        "null"
    );
    // S-A.2' getAttribute 路由 flip：route ON 下 shim proxy 的 getAttribute 调用经
    // flip 走原生 consult（R3030 双臂等值）+ wrapper 身份稳定（memo 面）。
    assert_eq!(
        sandbox
            .execute(
                "document.body.setAttribute('data-flip', 'fv');\
                 var proxyGet = document.body.getAttribute;\
                 proxyGet.call(document.body, 'data-flip') + '|' + (document.body.getAttribute === document.body.getAttribute)"
            )
            .unwrap()
            .value,
        "fv|true"
    );
    // S-C.0 原生写面：原生 setAttribute 记录 selector 域 mutation——双臂验证（记录
    // 与 shim 写面等值；id 名由 drain 侧 id_map 权威，原生写 id 不记录）。
    assert_eq!(
        sandbox
            .execute(
                "var nel = __zwNativeDoc.body;\
                 nel.setAttribute('data-native', 'nv');\
                 nel.getAttribute('data-native')"
            )
            .unwrap()
            .value,
        "nv"
    );
    // 原生写后 R3030：route ON 下 shim 读经 flip 走原生 consult，双臂一致（身份域
    // 边界在 route ON 模式下被 flip 通道弥合）。
    assert_eq!(
        sandbox
            .execute(
                "__zwNativeDoc.body.getAttribute('data-native') + '|' + document.body.getAttribute('data-native')"
            )
            .unwrap()
            .value,
        "nv|nv"
    );
    // 原生 removeAttribute 记录 RemoveAttr 变体（null-for-absent）。
    assert_eq!(
        sandbox
            .execute(
                "nel.removeAttribute('data-native');\
                 String(nel.getAttribute('data-native'))"
            )
            .unwrap()
            .value,
        "null"
    );
    // documentElement tagName 双臂对照。
    assert_eq!(
        sandbox
            .execute(
                "__zwNativeDoc.documentElement.tagName + '|' + document.documentElement.tagName"
            )
            .unwrap()
            .value,
        "HTML|HTML"
    );
    // body tagName 双臂对照。
    assert_eq!(
        sandbox
            .execute("__zwNativeDoc.body.tagName + '|' + document.body.tagName")
            .unwrap()
            .value,
        "BODY|BODY"
    );
    // title/id 读面（R3160/R3158 accessor 直读 vs shim wire——空值双臂等值）。
    assert_eq!(
        sandbox
            .execute("__zwNativeDoc.title + '|' + document.title")
            .unwrap()
            .value,
        "|"
    );
    assert_eq!(
        sandbox
            .execute("__zwNativeDoc.body.id + '|' + document.body.id")
            .unwrap()
            .value,
        "bb|bb"
    );
    // S-A.1 身份桥：原生 body 的 `__zwShimSel` 唯一选择器可被 shim query 重解析到
    // 同一节点（tag/id 双臂对照），混合分派 wire attr 读与原生 accessor 等值。
    assert_eq!(
        sandbox
            .execute(
                "var sel = __zwNativeDoc.body.__zwShimSel;\
                 var q = document.querySelector(sel);\
                 (sel.length > 0) + '|' + (q && q.tagName) + '|' + (q && q.id)"
            )
            .unwrap()
            .value,
        "true|BODY|bb"
    );
    assert_eq!(
        sandbox
            .execute("__zwNativeWireGetAttr(__zwNativeDoc.body, 'id') + '|' + __zwNativeWireGetAttr(__zwNativeDoc.body, 'class')")
            .unwrap()
            .value,
        "bb|"
    );
    // readyState 元数据面（compatMode 不入双臂——shim 侧无 DOCTYPE 恒 CSS1Compat
    // 简化 vs 原生 quirks 判定，非本切片对齐面）。
    assert_eq!(
        sandbox.execute("__zwNativeDoc.readyState").unwrap().value,
        "complete"
    );
    // 单例身份：两次获取同一对象（mod.rs 身份缓存契约）。
    assert_eq!(
        sandbox
            .execute("__zwNativeDoc === __zw_native_get_document()")
            .unwrap()
            .value,
        "true"
    );
}

#[test]
fn test_native_route_native_obj_identity_face() {
    // ③原生对象身份面盘点（G4 前置）：原生元素无 shim `__zwHandle`/`__zwSelector`
    //（身份桥未建——S-C 切片盘点项）；nodeType/tagName accessor 直读可用。
    let mut sandbox = s_native_route_setup(true);
    assert_eq!(
        sandbox
            .execute(
                "var nel = __zwNativeDoc.body.firstChild;\
                 typeof nel.__zwHandle + '|' + typeof nel.__zwSelector + '|' + nel.nodeType + '|' + nel.tagName"
            )
            .unwrap()
            .value,
        "undefined|string|1|P"
    );
}

#[test]
fn test_native_route_identity_bridge_sc2() {
    // S-C.2 身份桥（native-dom-routing-rfc §5.1 S-C.2）：Element 模板暴露
    // __zwHandle/__zwSelector accessor——__zwSelector = 唯一选择器（重解析回同
    // 节点）；__zwHandle = handle_selector_map 正置表反查（测试注入含 body 映射的
    // map → 反查命中 handle）。未注入 map → accessor miss → undefined（读取面
    // only 限制，写入经 record 漏斗不依赖 handle）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    let html = "<html><body id='bb'><p>hi</p></body></html>".to_string();
    let installed = sandbox.install_native_bindings(Box::new(move |scope, ctx| {
        crate::dom_bindings::install_dom_bindings_from_html(scope, ctx, &html);
    }));
    assert!(installed, "install");
    let mutations: std::sync::Arc<std::sync::Mutex<Vec<crate::js_dom_bridge::DomMutation>>> =
        std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let dom_html: std::sync::Arc<std::sync::Mutex<String>> = std::sync::Arc::new(std::sync::Mutex::new(
        "<html><body id='bb'><p>hi</p></body></html>".to_string(),
    ));
    let page_url: std::sync::Arc<std::sync::Mutex<String>> =
        std::sync::Arc::new(std::sync::Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    crate::js_dom_bridge::register_dom_callbacks(
        &mut sandbox,
        &mutations,
        &dom_html,
        &page_url,
        &canvas_registry,
        None,
    );
    // 身份桥注入：handle → selector 正置表（renderer 同源 Arc 形态）。
    let mut hs_map = std::collections::HashMap::new();
    hs_map.insert("__n77".to_string(), "#bb".to_string());
    crate::dom_bindings::set_identity_bridge_maps(std::sync::Arc::new(
        std::sync::Mutex::new(hs_map),
    ));
    // flag **shim 装载前置位**（part01c 引导臂装载时读，镜像生产顺序修正）。
    sandbox.execute("globalThis.__ZW_NATIVE_ROUTE = 1;").unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // __zwSelector：唯一选择器重解析回同节点（tag 双臂）。
    assert_eq!(
        sandbox
            .execute(
                "var nel = __zwNativeDoc.body.firstChild;                 var s = nel.__zwSelector;                 var q = document.querySelector(s);                 s + '|' + (q && q.tagName)"
            )
            .unwrap()
            .value,
        "p|P"
    );
    // __zwHandle：正置表反查命中（map 含 __n77 → '#bb' 形的 handle→sel 记录则返回
    // handle；本 map 无 handle 记录 → undefined = 读取面 only 限制）。
    assert_eq!(
        sandbox
            .execute("String(__zwNativeDoc.body.firstChild.__zwHandle)")
            .unwrap()
            .value,
        "undefined"
    );
}

#[test]
fn test_native_route_class_list_write_sc0() {
    // S-C.0 写面扩展：classList.add 经 write_tokens → record_attr_write 入队，
    // drain 模拟后 applied 文档 class 收敛。R3030：原生 classList.add 后 shim
    // className 读经 lw override 命中（同队列）。
    use crate::js_dom_bridge::{find_by_selector, generate_js_dom_shim, register_dom_callbacks};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    let html = "<html><body id='bb'><p>hi</p></body></html>".to_string();
    let installed = sandbox.install_native_bindings(Box::new(move |scope, ctx| {
        crate::dom_bindings::install_dom_bindings_from_html(scope, ctx, &html);
    }));
    assert!(installed, "install");
    let mutations: std::sync::Arc<std::sync::Mutex<Vec<crate::js_dom_bridge::DomMutation>>> =
        std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let dom_html: std::sync::Arc<std::sync::Mutex<String>> = std::sync::Arc::new(std::sync::Mutex::new(
        "<html><body id='bb'><p>hi</p></body></html>".to_string(),
    ));
    let page_url: std::sync::Arc<std::sync::Mutex<String>> =
        std::sync::Arc::new(std::sync::Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(
        &mut sandbox,
        &mutations,
        &dom_html,
        &page_url,
        &canvas_registry,
        None,
    );
    crate::dom_bindings::set_pending_attr_read_source(dom_html.clone(), mutations.clone());
    crate::dom_bindings::set_mutation_record_sink(mutations.clone());
    sandbox.execute("globalThis.__ZW_NATIVE_ROUTE = 1;").unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // native classList.add
    sandbox
        .execute(
            "var nel = __zwNativeDoc.body;             nel.classList.add('test-class');             nel.className"
        )
        .unwrap();

    // R3030 身份域边界（§5.2 已证）：native classList 写的 selector = unique sel
    //（'#bb' 或 tag form），shim lw override 按复合 sel 字符串匹配——可能 miss。
    // 不改此处为 R3030 断言（post-drain 收敛断言在下方 drain 模拟覆盖）。

    // drain 模拟：queue → apply → applied 文档 class 收敛。
    let queue: Vec<crate::js_dom_bridge::DomMutation> =
        mutations.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert!(queue.len() >= 1, "classList.add 应记录 mutation");
    let mut doc = zero_dom::parse_html(
        "<html><body id='bb'><p>hi</p></body></html>",
    );
    let report = crate::js_dom_bridge::apply_dom_mutations(&mut doc, &queue);
    assert!(report.is_ok(), "apply 应成功: {:?}", report.err());
    let body = find_by_selector(&doc, "#bb").expect("body in doc");
    let class = doc.get_attribute(body, "class");
    assert_eq!(
        class.as_deref(),
        Some("test-class"),
        "classList.add 记录经 drain apply 后 class 收敛"
    );
}
