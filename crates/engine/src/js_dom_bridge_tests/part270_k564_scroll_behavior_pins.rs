// 刀k564（wptfyi-cssom-view）：CSSOM View scroll-behavior 回归钉。
// 覆盖：
// ① Element.scroll()/scrollTo/scrollBy 的 behavior:'smooth' 同步读不立即到位，
//   微任务/帧排空后到终值；② 新 smooth/instant 滚动取消旧动画（abort 用例）；
// ③ 元素 scrollLeft/scrollTop 赋值默认按计算值 scroll-behavior 结算；
// ④ window smooth scroll 与 scroll() 别名（CSSOM View §scroll-behavior）。
// <https://drafts.csswg.org/cssom-view-1/#scroll-behavior>

fn k564_sandbox() -> zero_script_sandbox::V8Sandbox {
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
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
}

#[test]
fn test_scroll_behavior_smooth_and_abort_r564() {
    use zero_script_sandbox::Sandbox;
    let mut sandbox = k564_sandbox();
    // ① smooth 调用当场未到位；execute 末微任务排空（rAF 8 帧）后到终值。
    sandbox
        .execute(
            "var d = document.getElementById('d');\
             d.scrollTo({ left: 40, top: 100, behavior: 'smooth' });\
             globalThis.__t0 = String(d.scrollTop);\
             globalThis.__l0 = String(d.scrollLeft);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__t0").unwrap().value,
        "0",
        "smooth scrollTo 调用点 scrollTop 不得立即跳到 100"
    );
    assert_eq!(
        sandbox.execute("globalThis.__l0").unwrap().value,
        "0",
        "smooth scrollTo 调用点 scrollLeft 不得立即跳到 40"
    );
    assert_eq!(
        sandbox
            .execute("String(d.scrollTop) + ',' + String(d.scrollLeft)")
            .unwrap()
            .value,
        "100,40",
        "rAF 排空后 smooth scrollTo 到终值"
    );

    // ② 新 smooth 滚动取消旧动画；instant 滚动立即落位并取消旧动画。
    sandbox
        .execute(
            "d.scrollTo({ left: 0, top: 0, behavior: 'instant' });\
             d.scrollTo({ left: 50, top: 100, behavior: 'smooth' });\
             d.scrollTo({ left: 25, top: 50, behavior: 'smooth' });\
             globalThis.__abortEarly = String(d.scrollTop);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__abortEarly").unwrap().value,
        "0",
        "第二次 smooth 重新起动画（调用点未到位）"
    );
    assert_eq!(
        sandbox
            .execute("String(d.scrollTop) + ',' + String(d.scrollLeft)")
            .unwrap()
            .value,
        "50,25",
        "旧 smooth 动画被后一次 smooth 取消，终值为最后一次目标"
    );

    sandbox
        .execute(
            "d.scrollTo({ left: 0, top: 0, behavior: 'instant' });\
             d.scrollTo({ left: 50, top: 100, behavior: 'smooth' });\
             d.scrollTo({ left: 0, top: 0, behavior: 'instant' });\
             globalThis.__instEarly = String(d.scrollTop);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__instEarly").unwrap().value,
        "0",
        "instant 滚动取消 smooth 动画并立即归零"
    );

    // ③ 计算值 scroll-behavior:smooth 驱动默认/auto 行为；scroll() 为 scrollTo 别名。
    sandbox
        .execute(
            "globalThis.__zw_get_computed_style = function(sel, prop) {\
               return prop === 'scroll-behavior' ? 'smooth' : '';\
             };\
             globalThis.__zw_get_computed_style_by_handle = function(h, prop) {\
               return prop === 'scroll-behavior' ? 'smooth' : '';\
             };\
             d.scrollTo({ left: 0, top: 0, behavior: 'instant' });\
             d.scrollTo({ left: 10, top: 80 });\
             globalThis.__csEarly = String(d.scrollTop);\
             d.scroll({ left: 5, top: 20, behavior: 'instant' });\
             globalThis.__alias = String(d.scrollTop) + ',' + String(d.scrollLeft);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__csEarly").unwrap().value,
        "0",
        "computed scroll-behavior:smooth 时缺省 behavior 异步"
    );
    assert_eq!(
        sandbox.execute("globalThis.__alias").unwrap().value,
        "20,5",
        "Element.scroll({{behavior:'instant'}}) 别名立即生效"
    );
    assert_eq!(
        sandbox
            .execute("String(d.scrollTop) + ',' + String(d.scrollLeft)")
            .unwrap()
            .value,
        "20,5",
        "instant 覆盖后续不被旧 smooth 覆盖"
    );

    // ④ Element.scrollLeft/scrollTop 属性赋值同样遵循计算值 scroll-behavior。
    sandbox
        .execute(
            "globalThis.__zw_get_computed_style = function(sel, prop) {\
               return prop === 'scroll-behavior' ? 'smooth' : '';\
             };\
             globalThis.__zw_get_computed_style_by_handle = function(h, prop) {\
               return prop === 'scroll-behavior' ? 'smooth' : '';\
             };\
             d.scrollLeft = 0; d.scrollTop = 0;\
             d.scrollTo({ left: 0, top: 0, behavior: 'instant' });\
             d.scrollLeft = 300;\
             globalThis.__propEarly = String(d.scrollLeft);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__propEarly").unwrap().value,
        "0",
        "smooth 计算值下 scrollLeft 赋值异步（调用点未到位）"
    );
    assert_eq!(
        sandbox
            .execute("String(d.scrollLeft) + ',' + String(d.scrollTop)")
            .unwrap()
            .value,
        "300,0",
        "scrollLeft 赋值动画终值 300，另一轴保持 0"
    );

    // ⑤ window smooth scroll 生效（Window.scrollTo 走同一动画内核）。
    sandbox
        .execute(
            "window.scrollTo({ left: 0, top: 0, behavior: 'instant' });\
             window.scrollTo({ left: 0, top: 120, behavior: 'smooth' });\
             globalThis.__winEarly = String(window.scrollY);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__winEarly").unwrap().value,
        "0",
        "window smooth scrollTo 调用点 scrollY 未立即到位"
    );
    assert_eq!(
        sandbox.execute("String(window.scrollY)").unwrap().value,
        "120",
        "window smooth scrollTo 帧排空后 scrollY=120"
    );
}
