// wptfyi-css 刀 k307 常驻钉测（2026-12-06）：shim WAAPI 注册门 random() 豁免＋
// 属性索引形标准属性展开——
// ① dict 标准属性（camelCase fontWeight）数组端点注册＋hold 求值：k265a `--`
//    前缀门放开；刀前对象形原样进下游 → Array.isArray 门跳过 ③/④ →
//    build_keyframes_rule 收对象形 None → 整动画 inert、gCS 恒 underlying 400；
// ② random() 端点 dict 形注册：③ 门 random( 子串豁免（k306 引擎 station 2/3
//    端点入钟替换承接）——--number（真页手写测 1 形，自洽中点断言对 SENTINEL
//    seed 零依赖）与 camelCase fontWeight（真页手写测 2 形）双臂；
// ③ 零漂对照：normal 关键字端点维持拦截（③ 门关键字臂不放宽 → gCS 恒静态）。
// <https://drafts.csswg.org/web-animations-1/#processing-a-property-indexed-keyframes-argument>
//（harness 形同 part08 R2965：V8Sandbox + register_dom_callbacks；断言走
//  WAAPI hold 通道 pause + currentTime seek + __zw_get_computed_style——真页
//  interpolation 断言同法，fill:forwards 远 dur 防 headless finish 分叉。）

#[test]
fn test_k307_shim_dict_stdprop_and_random_registration() {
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
        "<html><head><style>@property --number { syntax: '<number>'; inherits: true; initial-value: 0; }</style></head>\
         <body><div id='a'></div><div id='b'></div><div id='c'></div><div id='e'></div></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① dict 标准属性 camelCase 数组端点：注册面（_zwRegId 非空）＋hold 中点
    //    '200'（刀前 inert：regid null ＋ gCS 恒 underlying '400'）。
    sandbox
        .execute(
            "globalThis.__animA = document.querySelector('#a').animate(\
               {fontWeight: ['100', '300']}, {duration: 100000, fill: 'forwards'});\
             globalThis.__animA.pause();\
             globalThis.__animA.currentTime = 50000;\
             globalThis.__regA = String(globalThis.__animA._zwRegId);\
             globalThis.__midA = __zw_get_computed_style('#a', 'font-weight');",
        )
        .unwrap();
    let reg_a = sandbox.execute("String(globalThis.__regA)").unwrap().value;
    let mid_a = sandbox.execute("String(globalThis.__midA)").unwrap().value;
    assert!(
        reg_a != "null" && reg_a != "0" && reg_a != "undefined",
        "dict fontWeight 数组端点注册面（k265a 门放开；刀前 inert regid=null）got {reg_a}"
    );
    assert_eq!(
        mid_a.trim(),
        "200",
        "dict fontWeight hold 中点（刀前 gCS 恒 underlying 400）got {mid_a}"
    );

    // ② random() 端点 dict 形（③ 门豁免＋k306 station 2/3 入钟替换承接）：
    //    --number 自洽中点（ct=0 from 实测 → ct=mid expected=(from+300)/2，
    //    SENTINEL seed 零依赖；刀前 inert：from=0、mid 恒 0 ≠ 150）。
    sandbox
        .execute(
            "globalThis.__animB = document.querySelector('#b').animate(\
               {'--number': ['random(0, 100, 1)', '300']}, {duration: 100000, fill: 'forwards'});\
             globalThis.__animB.pause();\
             globalThis.__animB.currentTime = 0;\
             globalThis.__fromB = parseFloat(__zw_get_computed_style('#b', '--number'));\
             globalThis.__animB.currentTime = 50000;\
             globalThis.__expB = globalThis.__fromB + (300 - globalThis.__fromB) / 2;\
             globalThis.__midB = parseFloat(__zw_get_computed_style('#b', '--number'));",
        )
        .unwrap();
    let from_b: f64 = sandbox
        .execute("String(globalThis.__fromB)")
        .unwrap()
        .value
        .parse()
        .unwrap();
    let exp_b: f64 = sandbox
        .execute("String(globalThis.__expB)")
        .unwrap()
        .value
        .parse()
        .unwrap();
    let mid_b: f64 = sandbox
        .execute("String(globalThis.__midB)")
        .unwrap()
        .value
        .parse()
        .unwrap();
    assert!(
        from_b > 0.0 && from_b <= 100.0,
        "dict --number random 端点注册面：from 为 SENTINEL 替换形 ∈ (0,100]（刀前 inert 恒 0）got {from_b}"
    );
    assert!(
        (mid_b - exp_b).abs() < 1e-6,
        "dict --number 自洽中点（刀前 expected 150 got 0）expected {exp_b} got {mid_b}"
    );

    // ②b camelCase fontWeight random 端点（真页手写测 2 形）：注册＋自洽中点
    //（刀前 inert：from=400 underlying、mid 恒 400 ≠ 350）。
    sandbox
        .execute(
            "globalThis.__animC = document.querySelector('#c').animate(\
               {fontWeight: ['random(100, 200, 1)', '300']}, {duration: 100000, fill: 'forwards'});\
             globalThis.__animC.pause();\
             globalThis.__animC.currentTime = 0;\
             globalThis.__fromC = parseFloat(__zw_get_computed_style('#c', 'font-weight'));\
             globalThis.__animC.currentTime = 50000;\
             globalThis.__expC = globalThis.__fromC + (300 - globalThis.__fromC) / 2;\
             globalThis.__midC = parseFloat(__zw_get_computed_style('#c', 'font-weight'));",
        )
        .unwrap();
    let from_c: f64 = sandbox
        .execute("String(globalThis.__fromC)")
        .unwrap()
        .value
        .parse()
        .unwrap();
    let exp_c: f64 = sandbox
        .execute("String(globalThis.__expC)")
        .unwrap()
        .value
        .parse()
        .unwrap();
    let mid_c: f64 = sandbox
        .execute("String(globalThis.__midC)")
        .unwrap()
        .value
        .parse()
        .unwrap();
    assert!(
        from_c >= 100.0 && from_c <= 200.0,
        "dict fontWeight random 端点注册面：from 为 SENTINEL 替换形 ∈ [100,200]（刀前恒 400 underlying）got {from_c}"
    );
    assert!(
        (mid_c - exp_c).abs() < 1e-6,
        "dict fontWeight 自洽中点（刀前 expected 350 got 400）expected {exp_c} got {mid_c}"
    );

    // ③ 零漂对照：normal 关键字端点维持拦截 → 不注册 → gCS 恒静态 'normal'。
    sandbox
        .execute(
            "globalThis.__animD = document.querySelector('#e').animate(\
               {fontStretch: ['normal', 'inherit']}, {duration: 100000, fill: 'forwards'});\
             globalThis.__animD.pause();\
             globalThis.__animD.currentTime = 50000;\
             globalThis.__regD = String(globalThis.__animD._zwRegId);\
             globalThis.__midD = __zw_get_computed_style('#e', 'font-stretch');",
        )
        .unwrap();
    let reg_d = sandbox.execute("String(globalThis.__regD)").unwrap().value;
    let mid_d = sandbox.execute("String(globalThis.__midD)").unwrap().value;
    assert!(
        reg_d == "null" || reg_d == "0" || reg_d == "undefined",
        "normal 端点零漂：③ 门关键字臂维持拦截（不注册）regid got {reg_d}"
    );
    assert_eq!(
        mid_d.trim(),
        "100%",
        "normal 端点零漂：gCS 恒静态初始值 got {mid_d}"
    );
}
