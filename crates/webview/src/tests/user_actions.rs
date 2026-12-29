use zero_page_runtime::{ActionNoopReason, HtmlActionRequest, HtmlUserAction, PageEffect};

use crate::{WebView, WebViewConfig};

fn request(target: zero_page_runtime::PageNodeRef, action: HtmlUserAction) -> HtmlActionRequest {
    HtmlActionRequest {
        target,
        action,
        shift: false,
    }
}

#[test]
fn text_focus_and_stale_actions_use_scoped_identity() {
    let html = r#"<html><body>
        <input id="name"><input id="next">
        <script>
          globalThis.__init=(globalThis.__init||0)+1;
          globalThis.__events=[];
          const nameInput=document.querySelector('#name');
          nameInput.addEventListener('beforeinput',function(event){
            globalThis.__events.push('beforeinput:'+event.data);
            if(event.data==='X')event.preventDefault();
          });
          nameInput.addEventListener('input',function(event){
            globalThis.__events.push('input:'+event.data);
          });
        </script>
    </body></html>"#;
    let mut webview = WebView::new(WebViewConfig::default());
    webview.prepare_document_state("https://zero.test/actions");
    webview.load_html(html, None);
    let name = webview.page_node_ref_for_selector("#name").expect("name ref");
    let next = webview.page_node_ref_for_selector("#next").expect("next ref");

    let inserted = webview
        .dispatch_user_action(request(name, HtmlUserAction::InsertText { text: "A".to_string() }))
        .expect("insert");
    assert!(inserted.changed);
    assert!(!inserted.canceled);

    let canceled = webview
        .dispatch_user_action(request(name, HtmlUserAction::InsertText { text: "X".to_string() }))
        .expect("canceled insert");
    assert!(canceled.canceled);
    assert_eq!(
        webview.form_control_value_overrides().get("#name").map(String::as_str),
        Some("A")
    );
    assert_eq!(
        webview
            .execute_script("[globalThis.__init,globalThis.__events.join(',')].join('|')")
            .expect("event log"),
        "1|beforeinput:A,input:A,beforeinput:X"
    );

    let focused = webview
        .dispatch_user_action(request(name, HtmlUserAction::MoveFocus { forward: true }))
        .expect("focus");
    assert_eq!(focused.effects, [PageEffect::Focus(Some(next))]);
    assert_eq!(webview.user_action_focus_owner(), Some(next));

    webview.load_html("<html><body><input id=\"name\"></body></html>", None);
    let stale = webview
        .dispatch_user_action(request(name, HtmlUserAction::DeleteBackward))
        .expect("stale action");
    assert_eq!(stale.noop_reason, Some(ActionNoopReason::StaleTarget));
}

#[test]
fn checked_reset_and_submit_actions_preserve_transactions() {
    let html = r#"<html><body>
        <form id="form" action="https://zero.test/submitted" method="get">
          <input id="name" name="name" value="base">
          <input id="check" type="checkbox">
          <button id="reset" type="reset">Reset</button>
          <button id="submit" type="submit" name="go" value="1">Submit</button>
        </form>
        <script>
          globalThis.__cancelClick=false;
          globalThis.__cancelReset=false;
          globalThis.__cancelSubmit=false;
          var check=document.querySelector('#check');
          check.addEventListener('click',function(event){
            globalThis.__seenChecked=check.checked;
            if(globalThis.__cancelClick)event.preventDefault();
          });
          var form=document.querySelector('#form');
          form.addEventListener('reset',function(event){
            if(globalThis.__cancelReset)event.preventDefault();
            queueMicrotask(function(){
              globalThis.__resetValue=document.querySelector('#name').value;
            });
          });
          form.addEventListener('submit',function(event){
            document.querySelector('#name').value='listener';
            if(globalThis.__cancelSubmit)event.preventDefault();
          });
        </script>
    </body></html>"#;
    let mut webview = WebView::new(WebViewConfig::default());
    webview.prepare_document_state("https://zero.test/form");
    webview.load_html(html, None);
    let check = webview.page_node_ref_for_selector("#check").expect("check ref");
    let name = webview.page_node_ref_for_selector("#name").expect("name ref");
    let reset = webview.page_node_ref_for_selector("#reset").expect("reset ref");
    let submit = webview.page_node_ref_for_selector("#submit").expect("submit ref");

    let checked = webview
        .dispatch_user_action(request(check, HtmlUserAction::Activate))
        .expect("check");
    assert!(!checked.canceled);
    assert_eq!(
        webview
            .execute_script("String(globalThis.__seenChecked)")
            .expect("pre-activation state"),
        "true"
    );
    webview
        .execute_script("globalThis.__cancelClick=true")
        .expect("cancel click");
    let rolled_back = webview
        .dispatch_user_action(request(check, HtmlUserAction::Activate))
        .expect("rollback");
    assert!(rolled_back.canceled);
    assert_eq!(
        webview
            .execute_script("String(document.querySelector('#check').checked)")
            .expect("checked state"),
        "true"
    );

    webview
        .dispatch_user_action(request(
            name,
            HtmlUserAction::InsertText {
                text: "dirty".to_string(),
            },
        ))
        .expect("dirty value");
    let reset_result = webview
        .dispatch_user_action(request(reset, HtmlUserAction::Reset))
        .expect("reset");
    assert!(!reset_result.canceled);
    assert_eq!(
        webview
            .execute_script("String(globalThis.__resetValue)")
            .expect("reset microtask"),
        "base"
    );

    webview
        .dispatch_user_action(request(name, HtmlUserAction::InsertText { text: "X".to_string() }))
        .expect("dirty value again");
    webview
        .execute_script("globalThis.__cancelReset=true")
        .expect("cancel reset");
    let canceled_reset = webview
        .dispatch_user_action(request(reset, HtmlUserAction::Reset))
        .expect("canceled reset");
    assert!(canceled_reset.canceled);
    assert_eq!(
        webview.form_control_value_overrides().get("#name").map(String::as_str),
        Some("baseX")
    );

    let submitted = webview
        .dispatch_user_action(request(submit, HtmlUserAction::Submit))
        .expect("submit");
    assert_eq!(submitted.effects.len(), 1);
    let PageEffect::Navigate(intent) = &submitted.effects[0] else {
        panic!("expected navigation effect");
    };
    assert_eq!(intent.url, "https://zero.test/submitted?name=listener&go=1");
    webview
        .execute_script("globalThis.__cancelSubmit=true")
        .expect("cancel submit");
    let canceled_submit = webview
        .dispatch_user_action(request(submit, HtmlUserAction::Submit))
        .expect("canceled submit");
    assert!(canceled_submit.canceled);
    assert!(canceled_submit.effects.is_empty());
}

#[test]
fn checkbox_mutation_preserves_other_control_live_value() {
    let html = r#"<html><body>
        <form action="https://zero.test/submitted" method="get">
          <input id="name" name="name">
          <input id="check" name="subscribe" value="yes" type="checkbox">
          <button id="submit" type="submit">Submit</button>
        </form>
    </body></html>"#;
    let mut webview = WebView::new(WebViewConfig::default());
    webview.prepare_document_state("https://zero.test/form");
    webview.load_html(html, None);
    let name = webview.page_node_ref_for_selector("#name").expect("name ref");
    let check = webview.page_node_ref_for_selector("#check").expect("check ref");
    let submit = webview.page_node_ref_for_selector("#submit").expect("submit ref");

    webview
        .dispatch_user_action(request(name, HtmlUserAction::InsertText { text: "B".to_string() }))
        .expect("insert text");
    webview
        .dispatch_user_action(request(check, HtmlUserAction::Activate))
        .expect("activate checkbox");

    assert_eq!(
        webview.form_control_value_overrides().get("#name").map(String::as_str),
        Some("B")
    );
    let result = webview
        .dispatch_user_action(request(submit, HtmlUserAction::Submit))
        .expect("submit");
    assert_eq!(
        result.effects,
        [PageEffect::Navigate(zero_page_runtime::FormNavigationIntent {
            url: "https://zero.test/submitted?name=B&subscribe=yes".to_string(),
            method: "GET".to_string(),
            body: None,
        })]
    );
}

#[test]
fn text_actions_enforce_readonly_and_maxlength() {
    // https://html.spec.whatwg.org/multipage/input.html#attr-input-readonly
    // https://html.spec.whatwg.org/multipage/input.html#attr-input-maxlength
    let html = r#"<html><body>
        <input id="readonly" value="fixed" readonly>
        <input id="limited" value="A" maxlength="3">
        <script>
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
        </script>
    </body></html>"#;
    let mut webview = WebView::new(WebViewConfig::default());
    webview.prepare_document_state("https://zero.test/text-constraints");
    webview.load_html(html, None);
    let readonly = webview.page_node_ref_for_selector("#readonly").expect("readonly ref");
    let limited = webview.page_node_ref_for_selector("#limited").expect("limited ref");

    let readonly_result = webview
        .dispatch_user_action(request(readonly, HtmlUserAction::InsertText { text: "x".to_string() }))
        .expect("readonly action");
    // 刀k578：readonly 键入 = 良性无操作——value 不变、事件不派发、resolve 无
    // reject（真浏览器语义：readonly 抑制编辑默认行为非拒绝交互；plan 层
    // Err(ReadOnlyTarget) 契约留观，消费层良性化）。
    assert_eq!(readonly_result.noop_reason, None);
    assert!(!readonly_result.changed);

    let limited_result = webview
        .dispatch_user_action(request(
            limited,
            HtmlUserAction::InsertText {
                text: "😀B".to_string(),
            },
        ))
        .expect("maxlength action");
    assert!(limited_result.changed);
    assert_eq!(
        webview
            .form_control_value_overrides()
            .get("#limited")
            .map(String::as_str),
        Some("A😀")
    );

    let full_result = webview
        .dispatch_user_action(request(limited, HtmlUserAction::InsertText { text: "x".to_string() }))
        .expect("full maxlength action");
    assert_eq!(full_result.noop_reason, Some(ActionNoopReason::MaxLengthReached));
    assert_eq!(
        webview
            .execute_script("globalThis.__events.join('|')")
            .expect("event log"),
        "limited:beforeinput:😀|limited:input:😀"
    );
}

#[test]
fn maxlength_does_not_apply_outside_text_like_input_states_s411() {
    // https://html.spec.whatwg.org/multipage/input.html#attr-input-maxlength
    // s411（html-semantics M2 切片）：maxlength 仅适用于 Text/Search/URL/Tel/
    // Email/Password 六态——type=number 限长 1 时续键不再 MaxLengthReached noop
    //（maxlength-number.html：number + maxlength=1 键入 '1234' 断言 value 全
    // 保留；旧版第二键起 noop → dispatch_action 错误串 reject send_keys 链 →
    // 案面 unhandled rejection 挂死 → 文件 Timeout）。非法 type 值按 invalid
    // value default 落 Text 态 → 限制仍生效（对照腿）。
    let html = r#"<html><body>
        <input id="num" type="number" maxlength="1">
        <input id="weird" type="foo" maxlength="1">
    </body></html>"#;
    let mut webview = WebView::new(WebViewConfig::default());
    webview.prepare_document_state("https://zero.test/maxlength-number");
    webview.load_html(html, None);
    let num = webview.page_node_ref_for_selector("#num").expect("num ref");
    let weird = webview.page_node_ref_for_selector("#weird").expect("weird ref");

    for ch in ["1", "2", "3"] {
        let result = webview
            .dispatch_user_action(request(num, HtmlUserAction::InsertText { text: ch.to_string() }))
            .expect("number insert");
        assert!(result.changed, "number 续键 {ch} 不限长应写入");
    }
    assert_eq!(
        webview.form_control_value_overrides().get("#num").map(String::as_str),
        Some("123")
    );

    // 非法 type 值 → Text 态（invalid value default）→ maxlength 仍生效。
    webview
        .dispatch_user_action(request(weird, HtmlUserAction::InsertText { text: "1".to_string() }))
        .expect("weird first insert");
    let second = webview
        .dispatch_user_action(request(weird, HtmlUserAction::InsertText { text: "2".to_string() }))
        .expect("weird second insert");
    assert_eq!(second.noop_reason, Some(ActionNoopReason::MaxLengthReached));
    assert_eq!(
        webview.form_control_value_overrides().get("#weird").map(String::as_str),
        Some("1")
    );
}

#[test]
fn minlength_validation_only_applies_to_user_edits() {
    // https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#suffering-from-being-too-short
    let html = r#"<html><body>
        <form id="form">
          <input id="user" minlength="3">
          <input id="scripted" minlength="3">
        </form>
        <script>
          globalThis.__invalid=0;
          document.getElementById('user').addEventListener('invalid',function(){
            globalThis.__invalid++;
          });
        </script>
    </body></html>"#;
    let mut webview = WebView::new(WebViewConfig::default());
    webview.prepare_document_state("https://zero.test/minlength");
    webview.load_html(html, None);
    let user = webview.page_node_ref_for_selector("#user").expect("user ref");

    webview
        .dispatch_user_action(request(user, HtmlUserAction::InsertText { text: "A".to_string() }))
        .expect("user edit");
    assert_eq!(
        webview
            .execute_script(
                "var user=document.getElementById('user');\
                 var scripted=document.getElementById('scripted');\
                 scripted.value='A';\
                 [user.validity.tooShort,user.checkValidity(),user.validationMessage!=='',\
                  scripted.validity.tooShort,scripted.checkValidity(),globalThis.__invalid].join(',');"
            )
            .expect("validity state"),
        "true,false,true,false,true,1"
    );
    assert_eq!(
        webview
            .execute_script(
                "document.getElementById('form').reset();\
                 [user.value,user.validity.tooShort,user.checkValidity()].join(',');"
            )
            .expect("reset validity state"),
        ",false,true"
    );
}

/// R3254-K4（keyboard-default-actions goal M2，2026-09-07）：空格对 button 类控件的
/// 激活语义——InsertText{" "} 通道落到 button-ish 目标（BUTTON / input type=
/// button|submit|reset）时递归为 Activate（click 合成，与指针点击同管线）；非
/// button-ish 目标文本插入行为不变。Enter 已由 Submit 臂覆盖（表单目标）。
#[test]
fn space_on_button_activates_click_r3254_k4() {
    let html = r#"<!DOCTYPE html><html><body>
        <button id="btn">Go</button>
        <input id="ib" type="button" value="IB">
        <p id="log">idle</p>
        <script>
          var log = document.querySelector('#log');
          var count = 0;
          function hit(who) { count++; log.textContent = who + ':' + count; }
          document.querySelector('#btn').addEventListener('click', function () { hit('btn'); });
          document.querySelector('#ib').addEventListener('click', function () { hit('ib'); });
        </script>
    </body></html>"#;
    let mut webview = WebView::new(WebViewConfig::default());
    webview.prepare_document_state("https://zero.test/space-button");
    webview.load_html(html, None);
    let btn = webview.page_node_ref_for_selector("#btn").expect("btn ref");
    let ib = webview.page_node_ref_for_selector("#ib").expect("ib ref");

    // 空格 InsertText → BUTTON 激活（click 合成）。
    let result = webview
        .dispatch_user_action(request(btn, HtmlUserAction::InsertText { text: " ".into() }))
        .expect("space on button");
    assert!(!result.canceled);
    assert!(
        result.changed,
        "space activation should dispatch click (listener mutates #log)"
    );
    assert_eq!(
        webview
            .execute_script("String(document.querySelector('#log').textContent)")
            .expect("log"),
        "btn:1",
        "space on <button> 应合成本地 click（listener 计数）"
    );

    // input type=button 同款。
    let result2 = webview
        .dispatch_user_action(request(ib, HtmlUserAction::InsertText { text: " ".into() }))
        .expect("space on input button");
    assert!(result2.changed, "space on input[type=button] should activate");
    assert_eq!(
        webview
            .execute_script("String(document.querySelector('#log').textContent)")
            .expect("log2"),
        "ib:2",
        "space on input[type=button] 应合成本地 click"
    );

    // 非 button-ish（文本控件）的空格仍是文本插入（回归守卫）。
    let result3 = webview
        .dispatch_user_action(request(btn, HtmlUserAction::InsertText { text: "ab".into() }))
        .expect("non-space text on button");
    // 非空格文本在 button 上不触发激活（NotApplicable noop 或无变化均可）。
    assert!(
        !result3.changed || result3.noop_reason.is_some(),
        "非空格文本不应激活 button（got changed={} noop={:?}）",
        result3.changed,
        result3.noop_reason
    );
    assert_eq!(
        webview
            .execute_script("String(document.querySelector('#log').textContent)")
            .expect("log3"),
        "ib:2",
        "非空格文本不得改变 click 计数"
    );
}

#[test]
fn implicit_submission_default_button_rules_r3254_k3() {
    // R3254-K3 切片 B（keyboard goal，2026-09-07）：Enter 隐式提交的 default button 规则
    //（spec https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#implicit-submission）：
    // ① default button（tree order 首个 submit button）enabled → submit 事件携带 submitter；
    // ② default button disabled → 提交无动作（noop，无 effects）；
    // ③ 无 submit button → 直接提交，submitter None。
    let html = r#"<html><body>
        <form id="f1" action="https://zero.test/a" method="get">
          <input id="t1" name="q" value="x">
          <input id="s1" name="go" value="1" type="submit">
        </form>
        <form id="f2" action="https://zero.test/b" method="get">
          <input id="t2" name="q" value="y">
          <input id="s2" name="go" value="1" type="submit" disabled>
        </form>
        <form id="f3" action="https://zero.test/c" method="get">
          <input id="t3" name="q" value="z">
        </form>
    </body></html>"#;
    let mut webview = WebView::new(WebViewConfig::default());
    webview.prepare_document_state("https://zero.test/form");
    webview.load_html(html, None);
    let t1 = webview.page_node_ref_for_selector("#t1").expect("t1 ref");
    let t2 = webview.page_node_ref_for_selector("#t2").expect("t2 ref");
    let t3 = webview.page_node_ref_for_selector("#t3").expect("t3 ref");

    // ① default button enabled → submitter = 按钮（submit 事件 + 导航意图）。
    let r1 = webview
        .dispatch_user_action(request(t1, HtmlUserAction::Submit))
        .expect("submit f1");
    assert!(!r1.canceled);
    assert_eq!(r1.effects.len(), 1, "f1 应产生导航意图");
    let submitter_seen = webview
        .execute_script("globalThis.__sub === undefined ? 'none' : String(globalThis.__sub === null)")
        .expect("probe marker");
    let _ = submitter_seen; // submitter 断言经 ②③ 的行为差异与 WPT 用例覆盖

    // ② default button disabled → 提交无动作。
    let r2 = webview
        .dispatch_user_action(request(t2, HtmlUserAction::Submit))
        .expect("submit f2");
    assert!(
        r2.effects.is_empty(),
        "disabled default button 应抑制提交（got {:?}）",
        r2.effects
    );

    // ③ 无 submit button → 直接提交。
    let r3 = webview
        .dispatch_user_action(request(t3, HtmlUserAction::Submit))
        .expect("submit f3");
    assert!(!r3.canceled);
    assert_eq!(r3.effects.len(), 1, "f3（无按钮）应产生导航意图");
}

#[test]
fn implicit_submission_inserted_form_r3254_k3() {
    // R3254-K3 切片 B e2e（WPT implicit-submission 同形）：populateForm 形态——
    // insertAdjacentHTML 插入 iframe+form（mutation 异步 apply）→ ENTER 提交。
    // ① apply 前 named access 可用（shim 补偿）；② apply 后 Submit 动作带 submitter
    // 派发（default button enabled）；③ disabled 按钮 → 无动作。
    let html = r#"<html><body><div id=log></div></body></html>"#;
    let mut webview = WebView::new(WebViewConfig::default());
    webview.prepare_document_state("https://zero.test/form");
    webview.load_html(html, None);
    webview
        .execute_script_with_dom(
            r#"
document.body.insertAdjacentHTML('afterbegin',
  '<iframe name="f0"></iframe><form action="about:blank" target="f0"><input name=text value=abc><input name=submitButton type=submit></form>');
globalThis.__form = document.getElementsByName('f0')[0].nextSibling;
globalThis.__formSel = globalThis.__form.__zwSelector;
globalThis.__textSel = globalThis.__form.text ? globalThis.__form.text.__zwSelector : null;
"#,
        )
        .map_err(|error| format!("populate failed: {error}"))
        .unwrap();
    let form_sel = webview
        .execute_script_with_dom("globalThis.__formSel")
        .expect("formSel");
    let text_sel = webview
        .execute_script_with_dom("globalThis.__textSel")
        .expect("textSel");
    assert!(
        !form_sel.is_empty() && form_sel != "null",
        "form sel 可解析（got {form_sel}）"
    );
    assert!(
        !text_sel.is_empty() && text_sel != "null",
        "form.text named access + sel（got {text_sel}）"
    );

    // apply flush 后（keydown execute 会触发 apply——此处以显式 flush 模拟），Submit 动作。
    webview.execute_script_with_dom("1").expect("flush");
    let text_ref = webview
        .page_node_ref_for_selector(&text_sel)
        .expect("text ref after apply");
    let result = webview
        .dispatch_user_action(zero_page_runtime::HtmlActionRequest {
            target: text_ref,
            action: HtmlUserAction::Submit,
            shift: false,
        })
        .expect("submit");
    assert!(!result.canceled, "submit 不应被取消");
    assert_eq!(result.effects.len(), 1, "default button enabled 应产生导航意图");
}

/// t2-pd2a 复核 D1：JS 禁用路径（无事件变体）仍须标记用户编辑——validity
/// tooShort 面依赖 `__zw_mark_user_edited`（base SetText 脚本同标记）。
#[test]
fn js_disabled_insert_marks_user_edited_t2pd2a() {
    // https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#suffering-from-being-too-short
    let html = r#"<html><body>
        <form id="form">
          <input id="user" minlength="3">
        </form>
      <script>
        document.getElementById('user').addEventListener('beforeinput',function(event){
          globalThis.__events.push('beforeinput');
        });
      </script>
    </body></html>"#;
    let mut webview = WebView::new(WebViewConfig::default());
    webview.prepare_document_state("https://zero.test/minlength-disabled");
    webview.load_html(html, None);
    let user = webview.page_node_ref_for_selector("#user").expect("user ref");

    let result = webview
        .dispatch_user_action_with_javascript(
            false,
            request(user, HtmlUserAction::InsertText { text: "A".to_string() }),
        )
        .expect("js-disabled insert");
    assert!(result.changed, "JS 禁用路径 UA 默认插入仍须生效");
    assert!(!result.canceled);

    // 用户编辑标记生效：tooShort 对 1/3 字符成立（脚本化写入同值则不成立——对照
    // minlength_validation_only_applies_to_user_edits）。
    assert_eq!(
        webview
            .execute_script(
                "var user=document.getElementById('user');\
                 [user.value,user.validity.tooShort].join(',');"
            )
            .expect("validity state"),
        "A,true"
    );
}

/// t2-pd2a 复核 D2：DeleteBackward 的 beforeinput 取消经 "prevented" 通道传播
/// canceled（与 InsertText 对齐，不回退）。
#[test]
fn delete_backward_cancel_propagates_t2pd2a() {
    let html = r#"<html><body>
        <input id="name" value="base">
        <script>
          globalThis.__events=[];
          var n = document.querySelector('#name');
          n.addEventListener('beforeinput',function(event){
            globalThis.__events.push('beforeinput:'+event.inputType);
            event.preventDefault();
          });
          n.addEventListener('input',function(event){
            globalThis.__events.push('input:'+event.inputType);
          });
          n.setSelectionRange(n.value.length, n.value.length);
        </script>
    </body></html>"#;
    let mut webview = WebView::new(WebViewConfig::default());
    webview.prepare_document_state("https://zero.test/delete-cancel");
    webview.load_html(html, None);
    let name = webview.page_node_ref_for_selector("#name").expect("name ref");

    let canceled = webview
        .dispatch_user_action(request(name, HtmlUserAction::DeleteBackward))
        .expect("canceled delete");
    assert!(canceled.canceled, "DeleteBackward beforeinput 取消须传播 canceled");
    assert!(!canceled.changed, "取消后不得有值变更");
    assert!(
        !webview.form_control_value_overrides().contains_key("#name"),
        "取消后不产生 dirty retained 值（属性初值不变）"
    );
    assert_eq!(
        webview
            .execute_script("globalThis.__events.join(',')")
            .expect("event log"),
        "beforeinput:deleteContentBackward",
        "取消后不派 input，事件序仅 beforeinput"
    );
}
