// 刀k315（wptfyi-html，2026-12-14）：check popover validity fullscreen 臂常驻钉。
// 缺陷面：requestFullscreen 不入 `_zwTopLayer`（part04 enter step 仅 `_fsStack.push`，
// 刀k313），fullscreen 包含态元素 `showPopover()` 误走静默 return——WPT
// popover-top-layer-combinations「Calling showPopover() on an already-fullscreen
// element should throw InvalidStateError」did-not-throw 面。修复（part01）：
// `_zwShowPopover` connected 检查后补 `_fsStack` 成员判定，命中抛 InvalidStateError
//（check popover validity spec 步）；栈存 raw 键、入参经刀k265 stable 化
//（adopt 域 '@h'），双向域各比一次（raw==raw ∪ stable(栈员)==stable）。
// 钉断言面：①fullscreen 元素 showPopover 抛 InvalidStateError（raw 键域）
// ②他元素不受牵连（非栈员 popover 正常 show）③exitFullscreen 后同元素恢复可 show
//（出栈即失效）。WPT 组合页腿为判读通道（adopt '@h' 域匹配经该页覆盖——钉沙箱
// 无 reanchor/收养流，raw 域足钉语义）。
// https://html.spec.whatwg.org/multipage/popover.html#check-popover-validity
// https://fullscreen.spec.whatwg.org/#api-fullscreen

/// 刀k315 钉共用沙箱装配（同 part201 k114_sandbox 形制）。
macro_rules! k315_sandbox {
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
        let page_url = Arc::new(Mutex::new("https://zero.test/k315".to_string()));
        let canvas_registry = Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
        sandbox
    }};
}

/// ①fullscreen 元素 showPopover 抛 InvalidStateError；②非栈员 popover 不受牵连。
#[test]
fn fullscreen_showpopover_invalid_state_faces_k315() {
    let mut sandbox = k315_sandbox!();
    sandbox
        .execute(
            "var fsEl = document.createElement('div');
             fsEl.setAttribute('popover', '');
             document.body.appendChild(fsEl);
             var other = document.createElement('div');
             other.setAttribute('popover', '');
             document.body.appendChild(other);
             globalThis.__zwUserActivate();
             globalThis.__r315a = 'pending';
             fsEl.requestFullscreen().then(function () {
                 try {
                     fsEl.showPopover();
                     globalThis.__r315a = '0:no-throw';
                 } catch (e) {
                     globalThis.__r315a = (e.name === 'InvalidStateError') ? '1' : '0:' + e.name;
                 }
                 try {
                     other.showPopover();
                     globalThis.__r315b = '1';
                     other.hidePopover();
                 } catch (e) {
                     globalThis.__r315b = '0:' + e.name;
                 }
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r315a)").unwrap().value,
        "1",
        "fullscreen 元素 showPopover 应抛 InvalidStateError: {}",
        sandbox.execute("String(globalThis.__r315a)").unwrap().value
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__r315b)").unwrap().value,
        "1",
        "非栈员 popover showPopover 不受 fullscreen 牵连: {}",
        sandbox.execute("String(globalThis.__r315b)").unwrap().value
    );
    assert_eq!(
        sandbox
            .execute("String(document.fullscreenElement === fsEl)")
            .unwrap()
            .value,
        "true",
        "fullscreenElement 反映全屏元素"
    );
}

/// ③exitFullscreen 出栈后同元素恢复可 show（臂不越 fullscreen 生命周期泄漏）；
/// 随后第二次 requestFullscreen 再入栈 → 再抛（栈成员判定非一次性）。
#[test]
fn fullscreen_exit_then_reshow_k315() {
    let mut sandbox = k315_sandbox!();
    sandbox
        .execute(
            "var fsEl = document.createElement('div');
             fsEl.setAttribute('popover', '');
             document.body.appendChild(fsEl);
             globalThis.__zwUserActivate();
             globalThis.__r315c = 'pending';
             fsEl.requestFullscreen().then(function () {
                 return document.exitFullscreen();
             }).then(function () {
                 try {
                     fsEl.showPopover();
                     globalThis.__r315c = '1';
                     fsEl.hidePopover();
                 } catch (e) {
                     globalThis.__r315c = '0:exit-then-show:' + e.name;
                 }
                 globalThis.__zwUserActivate();
                 return fsEl.requestFullscreen();
             }).then(function () {
                 try {
                     fsEl.showPopover();
                     globalThis.__r315d = '0:no-throw';
                 } catch (e) {
                     globalThis.__r315d = (e.name === 'InvalidStateError') ? '1' : '0:' + e.name;
                 }
             });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r315c)").unwrap().value,
        "1",
        "exitFullscreen 出栈后 showPopover 恢复可用: {}",
        sandbox.execute("String(globalThis.__r315c)").unwrap().value
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__r315d)").unwrap().value,
        "1",
        "再入栈后 showPopover 再抛 InvalidStateError: {}",
        sandbox.execute("String(globalThis.__r315d)").unwrap().value
    );
}
