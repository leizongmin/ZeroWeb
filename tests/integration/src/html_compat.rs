//! HTML 行为兼容性的跨 crate 契约测试。

use zero_engine::{DomMutation, form_get_submission_url_with_values, script_commit_resource_element_state};
use zero_page_runtime::{
    AsyncFetchHost, HtmlActionRequest, HtmlUserAction, JsExecutor, PageEffect, PageNodeRef, ResourceFetchMeta,
};
use zero_webview::{AsyncPageLoad, ResourceElementEvent, WebView, WebViewConfig};

const CONFORMANCE_SCRIPT: &str = r#"
globalThis.__events=[];
(function () {
var nameInput=document.querySelector('#name');
var check=document.querySelector('#check');
var form=document.querySelector('#form');
nameInput.addEventListener('beforeinput',function(event){
  globalThis.__events.push('beforeinput:'+event.data);
  if(globalThis.__prevented)event.preventDefault();
});
nameInput.addEventListener('input',function(event){
  globalThis.__events.push('input:'+event.data);
});
check.addEventListener('click',function(event){
  globalThis.__events.push('click:'+check.checked);
  if(globalThis.__prevented)event.preventDefault();
});
check.addEventListener('input',function(){
  globalThis.__events.push('input-check:'+check.checked);
});
check.addEventListener('change',function(){
  globalThis.__events.push('change:'+check.checked);
});
form.addEventListener('reset',function(event){
  globalThis.__events.push('reset');
  if(globalThis.__prevented)event.preventDefault();
});
form.addEventListener('submit',function(event){
  globalThis.__events.push('submit');
  if(globalThis.__prevented)event.preventDefault();
});
})();
"#;

fn conformance_html(prevented: bool) -> String {
    format!(
        r#"<html><body>
        <form id="form" action="https://zero.test/submitted" method="get">
          <input id="name" name="name">
          <input id="next">
          <input id="check" name="subscribe" value="yes" type="checkbox">
          <button id="reset" type="reset">Reset</button>
          <button id="submit" type="submit" name="go" value="1">Submit</button>
        </form>
        <script>globalThis.__prevented={prevented};{CONFORMANCE_SCRIPT}</script>
        </body></html>"#
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ActionObservable {
    value: String,
    checked: bool,
    focus: Option<String>,
    events: Vec<String>,
    navigation: Option<(String, String, Option<String>)>,
}

fn action_request(target: PageNodeRef, action: HtmlUserAction) -> HtmlActionRequest {
    HtmlActionRequest {
        target,
        action,
        shift: false,
    }
}

fn dispatch(
    webview: &mut WebView,
    executor: Option<&dyn JsExecutor>,
    target: PageNodeRef,
    action: HtmlUserAction,
) -> zero_webview::WebViewUserActionResult {
    match executor {
        Some(executor) => webview.dispatch_external_user_action(executor, action_request(target, action)),
        None => webview.dispatch_user_action(action_request(target, action)),
    }
    .expect("dispatch user action")
}

fn run_conformance_host(executor: Option<&dyn JsExecutor>, prevented: bool) -> ActionObservable {
    let html = conformance_html(prevented);
    let url = "https://zero.test/form";
    let mut webview = WebView::new(WebViewConfig::default());
    webview.prepare_document_state(url);
    webview.load_html(&html, None);
    if let Some(executor) = executor {
        executor.set_dom_snapshot(&html, url);
        executor
            .execute_script_direct(&format!("globalThis.__prevented={prevented};{CONFORMANCE_SCRIPT}"))
            .expect("register external listeners");
    }
    let name = webview.page_node_ref_for_selector("#name").expect("name");
    let check = webview.page_node_ref_for_selector("#check").expect("check");
    let reset = webview.page_node_ref_for_selector("#reset").expect("reset");
    let submit = webview.page_node_ref_for_selector("#submit").expect("submit");

    let mut navigation = None;
    let actions = [
        (name, HtmlUserAction::InsertText { text: "A".to_string() }),
        (check, HtmlUserAction::Activate),
        (name, HtmlUserAction::MoveFocus { forward: true }),
        (reset, HtmlUserAction::Reset),
        (name, HtmlUserAction::InsertText { text: "B".to_string() }),
        (check, HtmlUserAction::Activate),
        (submit, HtmlUserAction::Submit),
    ];
    for (target, action) in actions {
        let result = dispatch(&mut webview, executor, target, action);
        for effect in result.effects {
            if let PageEffect::Navigate(intent) = effect {
                navigation = Some((intent.url, intent.method, intent.body));
            }
        }
    }
    let events = match executor {
        Some(executor) => executor.execute_script_direct("globalThis.__events.join('|')"),
        None => webview
            .execute_script("globalThis.__events.join('|')")
            .map_err(|error| error.to_string()),
    }
    .expect("read event log")
    .split('|')
    .filter(|event| !event.is_empty())
    .map(str::to_string)
    .collect();
    let focus = webview
        .user_action_focus_owner()
        .and_then(|node| webview.selector_for_page_node_handle(node.node().get()));
    ActionObservable {
        value: webview
            .form_control_value_overrides()
            .get("#name")
            .cloned()
            .unwrap_or_default(),
        checked: zero_engine::has_attribute(webview.html_content(), "#check", "checked"),
        focus,
        events,
        navigation,
    }
}

fn run_renderer_host(prevented: bool) -> ActionObservable {
    let mut worker = zero_renderer::js_worker::RendererJsWorker::spawn(91);
    let observable = run_conformance_host(Some(&worker), prevented);
    worker.shutdown();
    observable
}

fn run_tab_worker_host(prevented: bool) -> ActionObservable {
    let mut worker = zero_browser::tab_js_worker::TabJsWorkerHandle::spawn(zero_browser_shell::TabId(92));
    let observable = run_conformance_host(Some(&worker), prevented);
    worker.shutdown();
    observable
}

fn run_webview_host(prevented: bool) -> ActionObservable {
    run_conformance_host(None, prevented)
}

#[test]
fn default_action_conformance_across_hosts() {
    let renderer = run_renderer_host(false);
    let tab_worker = run_tab_worker_host(false);
    let webview = run_webview_host(false);
    assert_eq!(renderer, tab_worker);
    assert_eq!(renderer, webview);
    assert_eq!(renderer.value, "B");
    assert!(renderer.checked);
    assert_eq!(renderer.focus.as_deref(), Some("#next"));
    assert_eq!(
        renderer.navigation,
        Some((
            "https://zero.test/submitted?name=B&subscribe=yes&go=1".to_string(),
            "GET".to_string(),
            None,
        ))
    );
}

#[test]
fn prevented_action_conformance_across_hosts() {
    let renderer = run_renderer_host(true);
    let tab_worker = run_tab_worker_host(true);
    let webview = run_webview_host(true);
    assert_eq!(renderer, tab_worker);
    assert_eq!(renderer, webview);
    assert_eq!(renderer.value, "");
    assert!(!renderer.checked);
    assert_eq!(renderer.focus.as_deref(), Some("#next"));
    assert!(renderer.navigation.is_none());
}

#[test]
fn deterministic_short_action_replay_across_hosts() {
    fn replay(executor: Option<&dyn JsExecutor>) -> (String, bool) {
        let html = conformance_html(false);
        let mut webview = WebView::new(WebViewConfig::default());
        webview.prepare_document_state("https://zero.test/replay");
        webview.load_html(&html, None);
        if let Some(executor) = executor {
            executor.set_dom_snapshot(&html, "https://zero.test/replay");
            executor
                .execute_script_direct(&format!("globalThis.__prevented=false;{CONFORMANCE_SCRIPT}"))
                .expect("register replay listeners");
        }
        let name = webview.page_node_ref_for_selector("#name").expect("name");
        let check = webview.page_node_ref_for_selector("#check").expect("check");
        for _ in 0..20 {
            let _ = dispatch(
                &mut webview,
                executor,
                name,
                HtmlUserAction::InsertText { text: "x".to_string() },
            );
            let _ = dispatch(&mut webview, executor, name, HtmlUserAction::DeleteBackward);
            let _ = dispatch(&mut webview, executor, check, HtmlUserAction::Activate);
            let _ = dispatch(&mut webview, executor, check, HtmlUserAction::Activate);
        }
        (
            webview
                .form_control_value_overrides()
                .get("#name")
                .cloned()
                .unwrap_or_default(),
            zero_engine::has_attribute(webview.html_content(), "#check", "checked"),
        )
    }

    let mut renderer_worker = zero_renderer::js_worker::RendererJsWorker::spawn(93);
    let mut tab_worker = zero_browser::tab_js_worker::TabJsWorkerHandle::spawn(zero_browser_shell::TabId(94));
    let renderer = replay(Some(&renderer_worker));
    let tab = replay(Some(&tab_worker));
    let webview = replay(None);
    renderer_worker.shutdown();
    tab_worker.shutdown();
    assert_eq!(renderer, tab);
    assert_eq!(renderer, webview);
    assert_eq!(renderer, (String::new(), false));
}

#[test]
fn text_constraint_conformance_across_hosts() {
    const SCRIPT: &str = r#"
globalThis.__events=[];
['readonly','limited'].forEach(function(id){
  var input=document.getElementById(id);
  input.addEventListener('beforeinput',function(event){
    globalThis.__events.push(id+':beforeinput:'+event.data);
  });
  input.addEventListener('input',function(event){
    globalThis.__events.push(id+':input:'+event.data);
  });
});
document.getElementById('limited').setSelectionRange(1,1);
"#;
    let html = format!(
        r#"<html><body>
        <input id="readonly" value="fixed" readonly>
        <input id="limited" value="A" maxlength="3" minlength="4">
        <script>{SCRIPT}</script>
        </body></html>"#
    );

    fn run(
        html: &str,
        executor: Option<&dyn JsExecutor>,
    ) -> (String, String, String, Vec<Option<zero_page_runtime::ActionNoopReason>>) {
        let url = "https://zero.test/text-constraints";
        let mut webview = WebView::new(WebViewConfig::default());
        webview.prepare_document_state(url);
        webview.load_html(html, None);
        if let Some(executor) = executor {
            executor.set_dom_snapshot(html, url);
            executor
                .execute_script_direct(SCRIPT)
                .expect("register constraint listeners");
        }
        let readonly = webview.page_node_ref_for_selector("#readonly").expect("readonly");
        let limited = webview.page_node_ref_for_selector("#limited").expect("limited");
        let results = [
            dispatch(
                &mut webview,
                executor,
                readonly,
                HtmlUserAction::InsertText { text: "x".to_string() },
            ),
            dispatch(
                &mut webview,
                executor,
                limited,
                HtmlUserAction::InsertText {
                    text: "😀B".to_string(),
                },
            ),
            dispatch(
                &mut webview,
                executor,
                limited,
                HtmlUserAction::InsertText { text: "x".to_string() },
            ),
        ];
        let events = match executor {
            Some(executor) => executor.execute_script_direct("globalThis.__events.join('|')"),
            None => webview
                .execute_script("globalThis.__events.join('|')")
                .map_err(|error| error.to_string()),
        }
        .expect("constraint event log");
        let validity = match executor {
            Some(executor) => executor.execute_script_direct(
                "[String(document.getElementById('limited').validity.tooShort),\
                  String(document.getElementById('limited').checkValidity())].join(',')",
            ),
            None => webview
                .execute_script(
                    "[String(document.getElementById('limited').validity.tooShort),\
                      String(document.getElementById('limited').checkValidity())].join(',')",
                )
                .map_err(|error| error.to_string()),
        }
        .expect("constraint validity");
        (
            webview
                .form_control_value_overrides()
                .get("#limited")
                .cloned()
                .unwrap_or_default(),
            events,
            validity,
            results.into_iter().map(|result| result.noop_reason).collect(),
        )
    }

    let mut renderer_worker = zero_renderer::js_worker::RendererJsWorker::spawn(95);
    let mut tab_worker = zero_browser::tab_js_worker::TabJsWorkerHandle::spawn(zero_browser_shell::TabId(96));
    let renderer = run(&html, Some(&renderer_worker));
    let tab = run(&html, Some(&tab_worker));
    let webview = run(&html, None);
    renderer_worker.shutdown();
    tab_worker.shutdown();
    assert_eq!(renderer, tab);
    assert_eq!(renderer, webview);
    assert_eq!(renderer.0, "A😀");
    assert_eq!(renderer.1, "limited:beforeinput:😀|limited:input:😀");
    assert_eq!(renderer.2, "true,false");
    assert_eq!(
        renderer.3,
        [
            // 刀k578：readonly 键入 = 消费层良性无操作（真浏览器语义）。
            None,
            None,
            Some(zero_page_runtime::ActionNoopReason::MaxLengthReached),
        ]
    );
}

#[test]
fn default_actions_work_without_javascript() {
    let html = r#"<html><body>
        <form id="f" action="https://zero.test/submitted">
          <input id="name" name="name">
          <input id="subscribe" name="subscribe" value="yes" type="checkbox">
          <input id="basic" name="plan" value="basic" type="radio" checked>
          <input id="pro" name="plan" value="pro" type="radio">
        </form>
        <output id="out">unchanged</output>
        <script>document.querySelector('#out').textContent = 'listener-ran';</script>
    </body></html>"#;
    let mut webview = WebView::new(WebViewConfig::default());
    webview.load_html(html, None);

    webview
        .apply_dom_mutations_and_render(&[
            DomMutation::SetFormValue {
                selector: "#name".to_string(),
                value: "before".to_string(),
            },
            DomMutation::SetAttr {
                selector: "#subscribe".to_string(),
                name: "checked".to_string(),
                value: String::new(),
            },
            DomMutation::RemoveAttr {
                selector: "#basic".to_string(),
                name: "checked".to_string(),
            },
            DomMutation::SetAttr {
                selector: "#pro".to_string(),
                name: "checked".to_string(),
                value: String::new(),
            },
        ])
        .expect("apply default actions");

    webview
        .apply_dom_mutations_and_render(&[
            DomMutation::SetFormValue {
                selector: "#name".to_string(),
                value: String::new(),
            },
            DomMutation::RemoveAttr {
                selector: "#subscribe".to_string(),
                name: "checked".to_string(),
            },
            DomMutation::SetAttr {
                selector: "#basic".to_string(),
                name: "checked".to_string(),
                value: String::new(),
            },
            DomMutation::RemoveAttr {
                selector: "#pro".to_string(),
                name: "checked".to_string(),
            },
        ])
        .expect("apply reset defaults");

    webview
        .apply_dom_mutations_and_render(&[
            DomMutation::SetFormValue {
                selector: "#name".to_string(),
                value: "after".to_string(),
            },
            DomMutation::SetAttr {
                selector: "#subscribe".to_string(),
                name: "checked".to_string(),
                value: String::new(),
            },
            DomMutation::RemoveAttr {
                selector: "#basic".to_string(),
                name: "checked".to_string(),
            },
            DomMutation::SetAttr {
                selector: "#pro".to_string(),
                name: "checked".to_string(),
                value: String::new(),
            },
        ])
        .expect("apply post-reset defaults");

    let live_values = webview.form_control_value_overrides();
    assert_eq!(
        form_get_submission_url_with_values(
            webview.html_content(),
            "#f",
            None,
            "https://zero.test/js-disabled",
            &live_values,
        ),
        Some("https://zero.test/submitted?name=after&subscribe=yes&plan=pro".to_string())
    );
    assert_eq!(
        zero_engine::query_text_from_html(webview.html_content(), "#out"),
        "unchanged"
    );
    assert_eq!(
        zero_engine::query_attr_from_html(webview.html_content(), "#name", "value"),
        ""
    );
}

#[test]
fn disabled_fieldset_blocks_interaction_and_submission() {
    // https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#attr-fe-disabled
    let html = r#"<html><body>
        <form id="form" action="https://zero.test/submitted">
          <fieldset disabled>
            <legend><input id="legend" name="legend" value="allowed"></legend>
            <input id="blocked" name="blocked" value="fixed">
            <input id="check" name="check" value="yes" type="checkbox">
          </fieldset>
          <input id="after" name="after" value="outside">
        </form>
    </body></html>"#;
    let mut webview = WebView::new(WebViewConfig::default());
    webview.load_html(html, None);
    let legend = webview.page_node_ref_for_selector("#legend").expect("legend control");
    let blocked = webview.page_node_ref_for_selector("#blocked").expect("blocked control");
    let check = webview.page_node_ref_for_selector("#check").expect("blocked checkbox");

    let blocked_insert = dispatch(
        &mut webview,
        None,
        blocked,
        HtmlUserAction::InsertText { text: "x".to_string() },
    );
    let blocked_activate = dispatch(&mut webview, None, check, HtmlUserAction::Activate);
    let moved = dispatch(&mut webview, None, legend, HtmlUserAction::MoveFocus { forward: true });

    assert_eq!(
        blocked_insert.noop_reason,
        Some(zero_page_runtime::ActionNoopReason::DisabledTarget)
    );
    // Disabled controls can receive pointer events, but activation must have no default effect.
    assert!(!blocked_activate.changed);
    assert!(blocked_activate.effects.is_empty());
    assert!(!zero_engine::has_attribute(webview.html_content(), "#check", "checked"));
    assert_eq!(
        webview
            .user_action_focus_owner()
            .and_then(|node| webview.selector_for_page_node_handle(node.node().get()))
            .as_deref(),
        Some("#after")
    );
    assert_eq!(moved.noop_reason, None);
    assert_eq!(
        form_get_submission_url_with_values(
            webview.html_content(),
            "#form",
            None,
            "https://zero.test/form",
            &webview.form_control_value_overrides(),
        ),
        Some("https://zero.test/submitted?legend=allowed&after=outside".to_string())
    );
}

#[test]
fn label_activation_forwards_to_labeled_control() {
    // R4008（html-semantics M2 切片 19）：label 本体激活的 plan 层转发——Activate 落
    // label → label 自身照常派发 click（label 监听器先收到事件），未取消时对 labeled
    // control 递归完整激活管线（checkbox 翻转 + control click）。取消 label 的 click
    // 抑制转发（默认动作语义）；for= 与包裹式（首个 labelable 后代）两关联面。
    // shim 不承接宿主 generic Event 的转发（renderer 默认动作层拥有真实输入路径）。
    // https://html.spec.whatwg.org/multipage/forms.html#the-label-element
    const SCRIPT: &str = r#"
globalThis.__labelClicks=0;
globalThis.__controlClicks=0;
document.querySelector('#lbl').addEventListener('click',function(event){
  globalThis.__labelClicks++;
  if(globalThis.__preventLabel)event.preventDefault();
});
document.querySelector('#check').addEventListener('click',function(){globalThis.__controlClicks++;});
document.querySelector('#wcheck').addEventListener('click',function(){globalThis.__controlClicks++;});
"#;
    fn run(control_sel: &str, prevent: bool) -> (String, bool, bool) {
        let html = format!(
            r#"<html><body>
            <label id="lbl" for="check">Toggle</label>
            <input id="check" type="checkbox">
            <label id="wrap">Wrapped<input id="wcheck" type="checkbox"></label>
            <script>globalThis.__preventLabel={prevent};{SCRIPT}</script>
            </body></html>"#
        );
        let mut webview = WebView::new(WebViewConfig::default());
        webview.prepare_document_state("https://zero.test/label");
        webview.load_html(&html, None);
        let label = webview
            .page_node_ref_for_selector(if control_sel == "#check" { "#lbl" } else { "#wrap" })
            .expect("label");
        let result = dispatch(&mut webview, None, label, HtmlUserAction::Activate);
        let counts = webview
            .execute_script("globalThis.__labelClicks+','+globalThis.__controlClicks")
            .expect("read click counts");
        (
            counts,
            zero_engine::has_attribute(webview.html_content(), control_sel, "checked"),
            result.canceled,
        )
    }

    // for= 关联：label click 派发 1 次 + control 转发激活 1 次（checkbox 翻转）。
    let (counts, checked, canceled) = run("#check", false);
    assert_eq!(counts, "1,1", "label 与 control 各恰 1 次 click");
    assert!(checked, "转发激活翻转 checkbox");
    assert!(!canceled);

    // 包裹式关联（无 for，首个 labelable 后代）：同语义转发到 #wcheck。计数监听器
    // 只在 #lbl——本面断言转发激活本身（control click 恰 1 次 + 翻转）。
    let (counts, checked, canceled) = run("#wcheck", false);
    assert_eq!(counts, "0,1", "包裹式 label 转发激活 control 恰 1 次");
    assert!(checked, "包裹式转发翻转 checkbox");
    assert!(!canceled);

    // 取消 label 的 click（未取消时才执行激活行为）→ 不转发、不翻转。
    let (counts, checked, canceled) = run("#check", true);
    assert_eq!(counts, "1,0", "取消后 label 自身 click 仍派发，control 零转发");
    assert!(!checked, "取消抑制 checkbox 翻转");
    assert!(canceled);
}

#[test]
fn option_activation_conformance_across_hosts() {
    // https://html.spec.whatwg.org/multipage/form-elements.html#concept-option-selectedness
    const SCRIPT: &str = r#"
globalThis.__optionEvents=[];
globalThis.__preventOption=false;
['a','b','m2'].forEach(function(id){
  document.getElementById(id).addEventListener('click',function(event){
    globalThis.__optionEvents.push('click:'+id+':'+String(this.selected));
    if(id==='a'&&globalThis.__preventOption)event.preventDefault();
  });
});
['s','m'].forEach(function(id){
  var select=document.getElementById(id);
  select.addEventListener('input',function(){globalThis.__optionEvents.push('input:'+id+':'+select.value);});
  select.addEventListener('change',function(){globalThis.__optionEvents.push('change:'+id+':'+select.value);});
});
"#;
    let html = format!(
        r#"<html><body>
        <select id="s"><option id="a" selected>A</option><option id="b">B</option></select>
        <select id="m" multiple><option id="m1" selected>M1</option><option id="m2">M2</option></select>
        <script>{SCRIPT}</script>
        </body></html>"#
    );

    fn run(html: &str, executor: Option<&dyn JsExecutor>) -> (String, Vec<bool>) {
        let url = "https://zero.test/options";
        let mut webview = WebView::new(WebViewConfig::default());
        webview.prepare_document_state(url);
        webview.load_html(html, None);
        if let Some(executor) = executor {
            executor.set_dom_snapshot(html, url);
            executor
                .execute_script_direct(SCRIPT)
                .expect("register option listeners");
        }
        let b = webview.page_node_ref_for_selector("#b").expect("option b");
        let m2 = webview.page_node_ref_for_selector("#m2").expect("option m2");
        let a = webview.page_node_ref_for_selector("#a").expect("option a");
        let first = dispatch(&mut webview, executor, b, HtmlUserAction::Activate);
        assert!(!zero_engine::has_attribute(webview.html_content(), "#a", "selected"));
        assert!(zero_engine::has_attribute(webview.html_content(), "#b", "selected"));
        let second = dispatch(&mut webview, executor, m2, HtmlUserAction::Activate);
        assert_eq!(
            zero_engine::option_activation_snapshot(webview.html_content(), "#a")
                .and_then(|state| state.previous_selected_selector),
            Some("#b".to_string())
        );
        match executor {
            Some(executor) => executor
                .execute_script_direct("globalThis.__preventOption=true")
                .expect("enable cancellation"),
            None => webview
                .execute_script("globalThis.__preventOption=true")
                .expect("enable cancellation"),
        };
        let canceled = dispatch(&mut webview, executor, a, HtmlUserAction::Activate);
        assert!(!zero_engine::has_attribute(webview.html_content(), "#a", "selected"));
        assert!(zero_engine::has_attribute(webview.html_content(), "#b", "selected"));
        let script = "var s=document.getElementById('s'),m1=document.getElementById('m1'),m2=document.getElementById('m2');\
                      [s.value,String(m1.selected),String(m2.selected),globalThis.__optionEvents.join(',')].join('|')";
        let observed = match executor {
            Some(executor) => executor.execute_script_direct(script),
            None => webview.execute_script(script).map_err(|error| error.to_string()),
        }
        .expect("option observable");
        (observed, vec![first.canceled, second.canceled, canceled.canceled])
    }

    let mut renderer = zero_renderer::js_worker::RendererJsWorker::spawn(98);
    let mut tab = zero_browser::tab_js_worker::TabJsWorkerHandle::spawn(zero_browser_shell::TabId(99));
    let renderer_result = run(&html, Some(&renderer));
    let tab_result = run(&html, Some(&tab));
    let webview_result = run(&html, None);
    renderer.shutdown();
    tab.shutdown();

    assert_eq!(renderer_result, tab_result);
    assert_eq!(renderer_result, webview_result);
    assert_eq!(renderer_result.1, [false, false, true]);
    assert_eq!(
        renderer_result.0,
        "B|true|true|click:b:true,input:s:B,change:s:B,click:m2:true,input:m:M1,change:m:M1,click:a:true"
    );
}

#[test]
fn output_reset_and_form_owner_conformance_across_hosts() {
    // https://html.spec.whatwg.org/multipage/form-elements.html#the-output-element
    const SCRIPT: &str = r#"
document.getElementById('nested').value='dirty-nested';
document.getElementById('external').value='dirty-external';
document.getElementById('foreign').value='dirty-foreign';
"#;
    let html = format!(
        r#"<html><body>
        <form id="form">
          <output id="nested">nested-default</output>
          <output id="foreign" form="other">foreign-default</output>
          <button id="reset" type="reset">Reset</button>
        </form>
        <output id="external" form="form">external-default</output>
        <form id="other"></form>
        <script>{SCRIPT}</script>
        </body></html>"#
    );

    fn run(html: &str, executor: Option<&dyn JsExecutor>) -> String {
        let url = "https://zero.test/output-reset";
        let mut webview = WebView::new(WebViewConfig::default());
        webview.prepare_document_state(url);
        webview.load_html(html, None);
        if let Some(executor) = executor {
            executor.set_dom_snapshot(html, url);
            executor.execute_script_direct(SCRIPT).expect("set dirty output values");
        }
        let reset = webview.page_node_ref_for_selector("#reset").expect("reset button");
        let result = dispatch(&mut webview, executor, reset, HtmlUserAction::Reset);
        assert!(!result.canceled);
        let script = "var f=document.getElementById('form'),n=document.getElementById('nested'),\
                      e=document.getElementById('external'),x=document.getElementById('foreign');\
                      [n.value,n.defaultValue,e.value,e.defaultValue,x.value,n.form.id,e.form.id,x.form.id,\
                       Array.prototype.map.call(f.elements,function(c){return c.id;}).join(',')].join('|')";
        match executor {
            Some(executor) => executor.execute_script_direct(script),
            None => webview.execute_script(script).map_err(|error| error.to_string()),
        }
        .expect("output reset observable")
    }

    let mut renderer = zero_renderer::js_worker::RendererJsWorker::spawn(100);
    let mut tab = zero_browser::tab_js_worker::TabJsWorkerHandle::spawn(zero_browser_shell::TabId(101));
    let renderer_result = run(&html, Some(&renderer));
    let tab_result = run(&html, Some(&tab));
    let webview_result = run(&html, None);
    renderer.shutdown();
    tab.shutdown();

    assert_eq!(renderer_result, tab_result);
    assert_eq!(renderer_result, webview_result);
    assert_eq!(
        renderer_result,
        "nested-default|nested-default|external-default|external-default|dirty-foreign|form|form|other|nested,reset,external"
    );
}

#[test]
fn anchor_activation_produces_single_navigation_intent() {
    // https://html.spec.whatwg.org/multipage/links.html#following-hyperlinks-2
    const SCRIPT: &str = "globalThis.__anchorClicks=0;document.getElementById('link').addEventListener('click',function(){globalThis.__anchorClicks++;});";
    let html =
        format!(r#"<html><body><a id="link" href="../next?q=1">Next</a><script>{SCRIPT}</script></body></html>"#);

    fn run(html: &str, executor: Option<&dyn JsExecutor>) -> (Vec<(String, String, Option<String>)>, String) {
        let url = "https://zero.test/path/page";
        let mut webview = WebView::new(WebViewConfig::default());
        webview.prepare_document_state(url);
        webview.load_html(html, None);
        if let Some(executor) = executor {
            executor.set_dom_snapshot(html, url);
            executor
                .execute_script_direct(SCRIPT)
                .expect("register anchor listener");
        }
        let link = webview.page_node_ref_for_selector("#link").expect("anchor");
        let result = dispatch(&mut webview, executor, link, HtmlUserAction::Activate);
        let intents = result
            .effects
            .into_iter()
            .filter_map(|effect| match effect {
                PageEffect::Navigate(intent) => Some((intent.url, intent.method, intent.body)),
                _ => None,
            })
            .collect();
        let clicks = match executor {
            Some(executor) => executor.execute_script_direct("String(globalThis.__anchorClicks)"),
            None => webview
                .execute_script("String(globalThis.__anchorClicks)")
                .map_err(|error| error.to_string()),
        }
        .expect("anchor click count");
        (intents, clicks)
    }

    let mut renderer = zero_renderer::js_worker::RendererJsWorker::spawn(102);
    let mut tab = zero_browser::tab_js_worker::TabJsWorkerHandle::spawn(zero_browser_shell::TabId(103));
    let renderer_result = run(&html, Some(&renderer));
    let tab_result = run(&html, Some(&tab));
    let webview_result = run(&html, None);
    renderer.shutdown();
    tab.shutdown();

    assert_eq!(renderer_result, tab_result);
    assert_eq!(renderer_result, webview_result);
    assert_eq!(
        renderer_result,
        (
            vec![("https://zero.test/next?q=1".to_string(), "GET".to_string(), None)],
            "1".to_string()
        )
    );
}

#[test]
fn prevented_anchor_click_does_not_navigate() {
    // https://dom.spec.whatwg.org/#dom-event-preventdefault
    const SCRIPT: &str =
        "document.getElementById('link').addEventListener('click',function(event){event.preventDefault();});";
    let html = format!(r#"<html><body><a id="link" href="/next">Next</a><script>{SCRIPT}</script></body></html>"#);
    let url = "https://zero.test/current";
    let mut webview = WebView::new(WebViewConfig::default());
    webview.prepare_document_state(url);
    webview.load_html(&html, None);
    let before = webview.page_node_ref_for_selector("#link").expect("anchor before");
    let history_before = webview
        .execute_script("String(history.length)")
        .expect("history before");

    let result = dispatch(&mut webview, None, before, HtmlUserAction::Activate);
    let after = webview.page_node_ref_for_selector("#link").expect("anchor after");
    let history_after = webview.execute_script("String(history.length)").expect("history after");

    assert!(result.canceled);
    assert!(result.effects.is_empty());
    assert_eq!(before.navigation_epoch(), after.navigation_epoch());
    assert_eq!(before.document_generation(), after.document_generation());
    assert_eq!(history_before, history_after);
}

#[test]
fn fragment_anchor_updates_history_without_new_document() {
    // https://html.spec.whatwg.org/multipage/browsing-the-web.html#scroll-to-fragid
    const SCRIPT: &str =
        "globalThis.__hashChanges=0;addEventListener('hashchange',function(){globalThis.__hashChanges++;});";
    let html = format!(
        r##"<html><body><map name="m"><area id="fragment" href="#sec"></map><div id="sec">Section</div><script>{SCRIPT}</script></body></html>"##
    );

    fn run(html: &str, executor: Option<&dyn JsExecutor>) -> (String, bool, bool, usize) {
        let url = "https://zero.test/current";
        let mut webview = WebView::new(WebViewConfig::default());
        webview.prepare_document_state(url);
        webview.load_html(html, None);
        if let Some(executor) = executor {
            executor.set_dom_snapshot(html, url);
            executor
                .execute_script_direct(SCRIPT)
                .expect("register hashchange listener");
        }
        let before = webview.page_node_ref_for_selector("#fragment").expect("area before");
        let result = dispatch(&mut webview, executor, before, HtmlUserAction::Activate);
        let after = webview.page_node_ref_for_selector("#fragment").expect("area after");
        let script = "[location.hash,String(history.length),String(globalThis.__hashChanges)].join('|')";
        let observed = match executor {
            Some(executor) => executor.execute_script_direct(script),
            None => webview.execute_script(script).map_err(|error| error.to_string()),
        }
        .expect("fragment observable");
        (
            observed,
            before.navigation_epoch() == after.navigation_epoch(),
            before.document_generation() == after.document_generation(),
            result.effects.len(),
        )
    }

    let mut renderer = zero_renderer::js_worker::RendererJsWorker::spawn(104);
    let mut tab = zero_browser::tab_js_worker::TabJsWorkerHandle::spawn(zero_browser_shell::TabId(105));
    let renderer_result = run(&html, Some(&renderer));
    let tab_result = run(&html, Some(&tab));
    let webview_result = run(&html, None);
    renderer.shutdown();
    tab.shutdown();

    assert_eq!(renderer_result, tab_result);
    assert_eq!(renderer_result, webview_result);
    assert_eq!(renderer_result.0, "#sec|2|1");
    assert!(renderer_result.1);
    assert!(renderer_result.2);
    assert_eq!(renderer_result.3, 0);
}

#[test]
fn details_summary_activation_and_cancellation_conform_across_hosts() {
    // https://html.spec.whatwg.org/multipage/interactive-elements.html#the-summary-element
    const SCRIPT: &str = r#"
globalThis.__detailsEvents=[];
globalThis.__preventSummary=false;
var details=document.getElementById('details');
document.getElementById('summary').addEventListener('click',function(event){
  globalThis.__detailsEvents.push('click:'+String(details.open));
  if(globalThis.__preventSummary)event.preventDefault();
});
details.addEventListener('toggle',function(){
  globalThis.__detailsEvents.push('toggle:'+String(details.open));
});
"#;
    let html = format!(
        r#"<html><body><details id="details"><summary id="summary">First</summary><summary id="second">Second</summary><p>Body</p></details><script>{SCRIPT}</script></body></html>"#
    );

    fn run(
        html: &str,
        executor: Option<&dyn JsExecutor>,
    ) -> (String, bool, bool, Option<zero_page_runtime::ActionNoopReason>) {
        let url = "https://zero.test/details";
        let mut webview = WebView::new(WebViewConfig::default());
        webview.prepare_document_state(url);
        webview.load_html(html, None);
        if let Some(executor) = executor {
            executor.set_dom_snapshot(html, url);
            executor
                .execute_script_direct(SCRIPT)
                .expect("register details listeners");
        }
        let summary = webview.page_node_ref_for_selector("#summary").expect("first summary");
        let second = webview.page_node_ref_for_selector("#second").expect("second summary");
        let opened = dispatch(&mut webview, executor, summary, HtmlUserAction::Activate);
        match executor {
            Some(executor) => executor
                .execute_script_direct("globalThis.__preventSummary=true")
                .expect("enable summary cancellation"),
            None => webview
                .execute_script("globalThis.__preventSummary=true")
                .expect("enable summary cancellation"),
        };
        let canceled = dispatch(&mut webview, executor, summary, HtmlUserAction::Activate);
        let ignored = dispatch(&mut webview, executor, second, HtmlUserAction::Activate);
        let script = "[String(document.getElementById('details').open),globalThis.__detailsEvents.join(',')].join('|')";
        let observed = match executor {
            Some(executor) => executor.execute_script_direct(script),
            None => webview.execute_script(script).map_err(|error| error.to_string()),
        }
        .expect("details observable");
        (observed, opened.canceled, canceled.canceled, ignored.noop_reason)
    }

    let mut renderer = zero_renderer::js_worker::RendererJsWorker::spawn(106);
    let mut tab = zero_browser::tab_js_worker::TabJsWorkerHandle::spawn(zero_browser_shell::TabId(107));
    let renderer_result = run(&html, Some(&renderer));
    let tab_result = run(&html, Some(&tab));
    let webview_result = run(&html, None);
    renderer.shutdown();
    tab.shutdown();

    assert_eq!(renderer_result, tab_result);
    assert_eq!(renderer_result, webview_result);
    assert_eq!(renderer_result.0, "true|click:false,toggle:true,click:true");
    assert!(!renderer_result.1);
    assert!(renderer_result.2);
    // js-dom R142：非首个 summary 激活语义对齐真实浏览器——click 事件照常派发（Generic
    // 激活态，noop_reason=None = 动作生效），仅无 toggle 默认动作（观察串不含第 4 事件）。
    // 旧断言 NotApplicable 是「非分类目标整体哑火」的旧语义（连 click 都不派发）。
    assert_eq!(renderer_result.3, None);
}

#[test]
fn dialog_popover_invalid_targets_leave_no_top_layer_state() {
    // https://html.spec.whatwg.org/multipage/interactive-elements.html#the-dialog-element
    // https://html.spec.whatwg.org/multipage/popover.html
    const SCRIPT: &str = r#"
var plain=document.getElementById('plain');
plain.returnValue='custom';
var detachedDialog=document.createElement('dialog');
var detachedPopover=document.createElement('div');
detachedPopover.popover='manual';
var detachedDialogError='',detachedPopoverError='';
try{detachedDialog.showModal();}catch(error){detachedDialogError=error.name;}
try{detachedPopover.showPopover();}catch(error){detachedPopoverError=error.name;}

var dialog=document.getElementById('dialog');
dialog.showModal();
dialog.open=false;
var dialogReopened=true;
try{dialog.showModal();}catch(_error){dialogReopened=false;}
dialog.close();

var popover=document.getElementById('popover');
popover.showPopover();
popover.removeAttribute('popover');
popover.setAttribute('popover','manual');
var popoverReopened=true;
try{popover.showPopover();popover.hidePopover();}catch(_error){popoverReopened=false;}
var hiddenError='';
try{popover.hidePopover();}catch(error){hiddenError=error.name;}

var openDialog=document.getElementById('open-dialog');
openDialog.show();
var openError='';
try{openDialog.showModal();}catch(error){openError=error.name;}
document.getElementById('missing-target').click();
globalThis.__topLayerResult=[
  typeof plain.showModal,plain.returnValue,detachedDialogError,detachedPopoverError,
  String(dialogReopened),String(popoverReopened),hiddenError,openError
].join('|');
"#;
    let html = format!(
        r#"<html><body>
        <div id="plain"></div>
        <dialog id="dialog"></dialog><dialog id="open-dialog"></dialog>
        <div id="popover" popover="manual"></div>
        <button id="missing-target" popovertarget="missing">Missing</button>
        <script>{SCRIPT}</script>
        </body></html>"#
    );

    fn run(html: &str, executor: Option<&dyn JsExecutor>) -> String {
        let url = "https://zero.test/top-layer";
        let mut webview = WebView::new(WebViewConfig::default());
        webview.prepare_document_state(url);
        webview.load_html(html, None);
        match executor {
            Some(executor) => {
                executor.set_dom_snapshot(html, url);
                executor.execute_script_direct(SCRIPT).expect("top-layer state script");
                executor.execute_script_direct("globalThis.__topLayerResult")
            }
            None => {
                webview.run_page_scripts().expect("top-layer state script");
                webview
                    .execute_script("globalThis.__topLayerResult")
                    .map_err(|error| error.to_string())
            }
        }
        .expect("top-layer result")
    }

    let mut renderer = zero_renderer::js_worker::RendererJsWorker::spawn(108);
    let mut tab = zero_browser::tab_js_worker::TabJsWorkerHandle::spawn(zero_browser_shell::TabId(109));
    let renderer_result = run(&html, Some(&renderer));
    let tab_result = run(&html, Some(&tab));
    let webview_result = run(&html, None);
    renderer.shutdown();
    tab.shutdown();

    assert_eq!(renderer_result, tab_result);
    assert_eq!(renderer_result, webview_result);
    assert_eq!(
        renderer_result,
        // 第 7 段 hiddenError：对已 hidden 的 popover 再 hidePopover——541e7d228 按
        // spec hide popover 算法（hidden 态静默 no-op）lenient 化 shim 后同步为空，
        // part09 契约测试同轮已翻转同款期望。
        "undefined|custom|InvalidStateError|InvalidStateError|true|true||InvalidStateError"
    );
}

#[test]
fn non_text_selection_api_matches_input_state() {
    // https://html.spec.whatwg.org/multipage/input.html#concept-input-apply
    let mut webview = WebView::new(WebViewConfig::default());
    webview.load_html(
        "<html><body><input id='number' type='number' value='42'>\
         <script>globalThis.__selectionReady=true;</script></body></html>",
        None,
    );
    webview.run_page_scripts().expect("initialize page DOM");

    let observed = webview
        .execute_script(
            "var number=document.getElementById('number');\
             var errorName='none';\
             try{number.setSelectionRange(0,1);}catch(error){errorName=error.name;}\
             [String(number.selectionStart),errorName,number.value].join('|');",
        )
        .expect("observe selection API");

    assert_eq!(observed, "null|InvalidStateError|42");
}

#[test]
fn text_control_hit_caret_and_ime_share_boundaries() {
    // https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#textFieldSelection
    let html = r#"<html><body><input id="name" value="i中😀W"></body></html>"#;
    let mut pipeline = zero_engine::RenderPipeline::new(800.0, 600.0);
    let rendered = pipeline.render_html(html, "input { width: 240px; font-size: 20px; }");
    let boundaries = &rendered.primitives().text_control_boundaries;
    let expected = boundaries
        .iter()
        .find(|boundary| boundary.utf16_offset == 4)
        .expect("boundary after surrogate pair");
    let hit = zero_browser::page_selection::hit_test_text_control_boundary(
        boundaries,
        expected.node_handle,
        expected.x + 0.1,
        expected.y + expected.height / 2.0,
    )
    .expect("text-control boundary hit");
    assert_eq!(hit.utf16_offset, 4);
    assert_eq!((hit.x, hit.y, hit.height), (expected.x, expected.y, expected.height));

    let url = "https://zero.test/pointer-selection";
    let mut webview = WebView::new(WebViewConfig::default());
    webview.prepare_document_state(url);
    webview.load_html(html, None);
    let target = webview.page_node_ref_for_selector("#name").expect("input target");
    let mut worker = zero_renderer::js_worker::RendererJsWorker::spawn(97);
    worker.set_dom_snapshot(html, url);
    assert_eq!(
        worker
            .execute_script_direct("document.getElementById('name').value")
            .expect("initialize text control before dispatching pointer input"),
        "i中😀W"
    );
    webview
        .set_external_text_control_selection(&worker, target, hit.utf16_offset as usize, hit.utf16_offset as usize)
        .expect("set pointer selection");
    assert!(
        dispatch(
            &mut webview,
            Some(&worker),
            target,
            HtmlUserAction::InsertText { text: "X".to_string() },
        )
        .changed
    );
    assert_eq!(
        worker
            .execute_script_direct("document.getElementById('name').value")
            .expect("input value"),
        "i中😀XW"
    );
    worker.shutdown();
}

#[test]
fn label_click_activates_associated_control_once() {
    let html = r#"<html><body>
        <label id="explicit" for="check">Explicit</label>
        <input id="check" type="checkbox">
        <label id="nested">Nested <input id="radio" type="radio"></label>
    </body></html>"#;

    assert_eq!(
        zero_engine::associated_label_control_selector(html, "#explicit").as_deref(),
        Some("#check")
    );
    assert_eq!(
        zero_engine::associated_label_control_selector(html, "#nested").as_deref(),
        Some("#radio")
    );
}

#[test]
fn release_uses_stable_pressed_target_across_reflow() {
    let pressed = zero_page_runtime::PageTarget::new(
        zero_page_runtime::PageNodeRef::new(7, 3, zero_page_runtime::PageNodeHandle::new(42)),
        "#pressed".to_string(),
    );
    let current_hover = zero_page_runtime::PageTarget::new(
        zero_page_runtime::PageNodeRef::new(7, 3, zero_page_runtime::PageNodeHandle::new(99)),
        "#hover".to_string(),
    );

    assert!(pressed.node_ref().is_current(7, 3));
    assert_eq!(pressed.selector(), "#pressed");
    assert_ne!(pressed.node_ref(), current_hover.node_ref());
    assert!(!pressed.node_ref().is_current(7, 4));
}

struct ResourceHost;

impl AsyncFetchHost for ResourceHost {
    fn fetch_text_meta(
        &mut self,
        url: &str,
        _meta: ResourceFetchMeta,
    ) -> std::sync::mpsc::Receiver<Result<String, String>> {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(if url.contains("missing") {
            Err(format!("missing: {url}"))
        } else {
            Ok(String::new())
        })
        .unwrap();
        rx
    }

    fn fetch_bytes_meta(
        &mut self,
        url: &str,
        _meta: ResourceFetchMeta,
    ) -> std::sync::mpsc::Receiver<Result<Vec<u8>, String>> {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(if url.contains("missing") {
            Err(format!("missing: {url}"))
        } else {
            Ok(vec![0])
        })
        .unwrap();
        rx
    }
}

fn finish_resource_load(html: &str) -> (WebView, Vec<ResourceElementEvent>) {
    let mut load = AsyncPageLoad::from_html("https://zero.test/resources/page.html", html.to_string());
    let mut webview = WebView::new(WebViewConfig::default());
    let mut host = ResourceHost;
    for _ in 0..100 {
        if !load.is_active() {
            break;
        }
        load.tick(&mut webview, &mut host, 500.0);
    }
    assert!(!load.is_active(), "resource loading loop must settle");
    let events = load.take_resource_element_events();
    webview.run_page_scripts().expect("register resource listeners");
    (webview, events)
}

fn commit_resource_events(webview: &mut WebView, events: &[ResourceElementEvent]) {
    for event in events {
        let script = script_commit_resource_element_state(
            event.tag,
            &event.url,
            event.outcome.as_str(),
            event.natural_width,
            event.natural_height,
            event.media_duration_ms,
        );
        webview.execute_script(&script).expect("commit resource state");
    }
}

#[test]
fn image_load_state_and_event_are_coherent() {
    // https://html.spec.whatwg.org/multipage/embedded-content.html#updating-the-image-data
    const PNG: &str = "data:image/png;base64,\
        iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAFElEQVR4nGP8z8Dwn4GBgYGJAQoAHxcCAk+Uzr4AAAAASUVORK5CYII=";
    let html = format!(
        r#"<html><body><img id="image" src="{PNG}">
        <script>
        globalThis.__imageLoads=0;globalThis.__imageErrors=0;
        var image=document.getElementById('image');
        image.addEventListener('load',function(){{globalThis.__imageLoads++;}});
        image.addEventListener('error',function(){{globalThis.__imageErrors++;}});
        </script></body></html>"#
    );
    let (mut webview, events) = finish_resource_load(&html);
    assert_eq!(events.len(), 1);
    assert_eq!((events[0].natural_width, events[0].natural_height), (2, 2));
    commit_resource_events(&mut webview, &events);
    commit_resource_events(&mut webview, &events);
    assert_eq!(
        webview
            .execute_script(
                "[image.complete,image.naturalWidth,image.naturalHeight,\
                 globalThis.__imageLoads,globalThis.__imageErrors].join('|')",
            )
            .unwrap(),
        "true|2|2|1|0"
    );
}

#[test]
fn media_resource_fetch_state_is_observable() {
    // media-elements M2 headless 近似驱动：fetch 成功即提交资源状态并派 media 加载事件序列
    // （loadstart→…→canplaythrough；无真解码，事件序同步就绪），readyState 推进至
    // HAVE_ENOUGH_DATA。spec：真浏览器仅在解析出元数据/帧数据后推进——真值化归
    // media-playback 解码层（goal 契约：语义层不返工，替换驱动源）。
    let html = r#"<html><body>
        <audio id="audio" src="ok.mp3"></audio>
        <video id="direct" src="ok.mp4"><source src="missing-ignored.webm"></video>
        <video id="fallback"><source id="source" src="ok.webm"></video>
        <track id="track" src="ok.vtt">
        <script>
        globalThis.__mediaEvents=[];
        globalThis.__beforeFallback=document.getElementById('fallback').networkState;
        ['audio','direct','fallback','source','track'].forEach(function(id){
          var element=document.getElementById(id);
          element.addEventListener('load',function(){globalThis.__mediaEvents.push(id+':load');});
          element.addEventListener('error',function(){globalThis.__mediaEvents.push(id+':error');});
        });
        </script></body></html>"#;
    let (mut webview, events) = finish_resource_load(html);
    assert_eq!(
        events.len(),
        4,
        "audio/direct video/source/track; ignored source is not fetched"
    );
    assert_eq!(
        events.iter().map(|event| event.tag).collect::<Vec<_>>(),
        vec!["audio", "video", "source", "track"],
        "resource settle commits preserve document order"
    );
    commit_resource_events(&mut webview, &events);
    assert_eq!(
        webview
            .execute_script(
                "var a=document.getElementById('audio'),d=document.getElementById('direct');\
                 var f=document.getElementById('fallback'),t=document.getElementById('track');\
                 [globalThis.__mediaEvents.join(','),globalThis.__beforeFallback,\
                  a.networkState,a.readyState,a.error===null,\
                  d.networkState,d.currentSrc,f.networkState,f.currentSrc,t.readyState].join('|')",
            )
            .unwrap(),
        "track:load|2|1|4|true|1|https://zero.test/resources/ok.mp4|1|https://zero.test/resources/ok.webm|2"
    );
}

#[test]
fn resource_failure_dispatches_error_without_hang() {
    // https://html.spec.whatwg.org/multipage/media.html#concept-media-load-resource
    let html = r#"<html><body>
        <img id="image" src="missing.png">
        <audio id="audio" src="missing.mp3"></audio>
        <video id="video"><source id="source" src="missing.webm"></video>
        <track id="track" src="missing.vtt">
        <script>
        globalThis.__resourceEvents=[];
        var image=document.getElementById('image'),audio=document.getElementById('audio');
        var video=document.getElementById('video'),track=document.getElementById('track');
        ['image','audio','video','source','track'].forEach(function(id){
          var element=document.getElementById(id);
          element.addEventListener('load',function(){globalThis.__resourceEvents.push(id+':load');});
          element.addEventListener('error',function(){globalThis.__resourceEvents.push(id+':error');});
        });
        </script></body></html>"#;
    let (mut webview, events) = finish_resource_load(html);
    assert_eq!(events.len(), 4, "img/audio/source/track each settles once");
    commit_resource_events(&mut webview, &events);
    assert_eq!(
        webview
            .execute_script(
                "[globalThis.__resourceEvents.sort().join(','),\
                  image.complete,image.naturalWidth,audio.networkState,audio.error instanceof MediaError,audio.error.code,\
                  video.networkState,video.error.code,track.readyState].join('|')",
            )
            .unwrap(),
        "audio:error,image:error,source:error,track:error,video:error|true|0|3|true|2|3|2|3"
    );
}

#[test]
fn renderer_worker_default_frame_driven_raf_advances() {
    // P9b（perf-mem-20261023）：帧驱动 rAF 产品默认翻转的回归守护——env 未设时 renderer
    // worker init 即注入 __ZW_RAF_FRAME_DRIVEN=true（apps/renderer/src/js_worker.rs
    // raf_frame_driven_enabled 默认 on），页面 requestAnimationFrame 注册延后到 host
    // render 后的 `__zw_raf_tick` 派发，不再走同步 stub 即 fire（HTML event loops：
    // run the animation frame callbacks，https://html.spec.whatwg.org/multipage/webappapis.html#event-loops）。
    let mut worker = zero_renderer::js_worker::RendererJsWorker::spawn(113);
    worker.set_dom_snapshot("<html><body></body></html>", "https://zero.test/raf-default");
    worker
        .execute_script_direct(
            "globalThis.__count = 0;\
             requestAnimationFrame(function(){ globalThis.__count++; });",
        )
        .expect("rAF registration");
    assert_eq!(
        worker.execute_script_direct("String(globalThis.__count)").unwrap(),
        "0",
        "默认帧驱动：tick 前回调不应 fire（注册延后，非同步 stub）"
    );
    assert!(
        worker.raf_interest(),
        "默认帧驱动：注册应置兴趣（host 泵据此刻画派发帧）"
    );
    worker
        .execute_script_direct("if(globalThis.__zw_raf_tick)globalThis.__zw_raf_tick(0);")
        .unwrap();
    assert_eq!(
        worker.execute_script_direct("String(globalThis.__count)").unwrap(),
        "1",
        "默认帧驱动：tick 后回调 fire（帧推进生效）"
    );
    // TV-2（P9b 返修）：跨导航 reset 重注入段——真实触发 ResetDocumentState 臂
    //（apps/renderer/src/js_worker.rs：context 重建 → 清 rAF 兴趣 → 开关重注入 →
    // shim 重装）。默认帧驱动须在新文档继续生效，非仅 init 一次。
    worker.reset_document_state();
    worker.set_dom_snapshot("<html><body></body></html>", "https://zero.test/raf-next");
    worker
        .execute_script_direct(
            "globalThis.__count = 0;\
             requestAnimationFrame(function(){ globalThis.__count++; });",
        )
        .expect("rAF registration after reset");
    assert_eq!(
        worker.execute_script_direct("String(globalThis.__count)").unwrap(),
        "0",
        "复位后新文档：tick 前回调不应 fire（重注入生效）"
    );
    assert!(worker.raf_interest(), "复位后新文档：注册应置兴趣（重注入生效）");
    worker
        .execute_script_direct("if(globalThis.__zw_raf_tick)globalThis.__zw_raf_tick(0);")
        .unwrap();
    assert_eq!(
        worker.execute_script_direct("String(globalThis.__count)").unwrap(),
        "1",
        "复位后新文档：tick 后回调 fire（跨导航帧推进生效）"
    );
    worker.shutdown();
}
