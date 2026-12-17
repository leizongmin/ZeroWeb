// 刀k425（wptfyi-html，2026-12-17）：ancestor revealing algorithm 常驻钉（红态＝任一
// 段期望串失配）。四段（WPT editing/the-hidden-attribute 对账定谳）：
// ① 基本揭示＋冒泡序（fragment-navigation reveals-all-parents 形）：#child 导航 →
//    hid/par 双 beforematch（child 不触发——气泡只上行）、双 hidden 移除、child 不动；
// ② 快照先行（beforematch-infinite-loop 形）：h1 handler 移 h1 入 h2，快照集只含
//    h1 → fired1 true / fired2 false / h1 揭示 / h2 保持 hidden；
// ③ abort（beforematch-attribute-removal-001 形）：details 展开→beforematch（a1.open
//    已真、hidden 字符串态未移）→ a1 气泡达 a2（e.target===a1）→ handler 内
//    a1.hidden = true → 算法中止（a2 自身事件不派、a3 details 不开、toggle 不派）；
// ④ R5253 target 本体 closed details 保留（回归门——reveal 只覆盖祖先 slot 面）。
// https://html.spec.whatwg.org/multipage/interaction.html#ancestor-revealing-algorithm

#[cfg(feature = "script-runtime")]
#[test]
fn k425_beforematch_reveal_pins() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, SandboxConfig, V8Sandbox};

    adopt_reset_for_new_page();
    let dom_html = Arc::new(Mutex::new(
        "<!doctype html><html><body><div id=k425par hidden=until-found><div id=k425hid hidden=until-found><div id=k425child>c</div></div></div><div id=k425h1 hidden=until-found><div id=k425h1child>x</div></div><div id=k425h2 hidden=until-found>h2</div><details id=k425a3><div id=k425a2 hidden=until-found><details id=k425a1 hidden=until-found><div id=k425a1child>y</div></details></div></details><details id=k425d4><div id=k425d4c>z</div></details></body></html>".to_string(),
    ));
    let mutations = Arc::new(Mutex::new(Vec::<DomMutation>::new()));
    let page_url = Arc::new(Mutex::new("https://example.test/k425".to_string()));
    let canvas_reg = Arc::new(Mutex::new(CanvasRegistry::default()));

    let mut sandbox = V8Sandbox::with_config(SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_reg, None);
    sandbox.execute(generate_js_dom_shim()).unwrap();

    let out = sandbox
        .execute(
            r#"
            (function() {
              var out = [];
              var doc = document;
              // ① 基本揭示＋冒泡序
              var par = doc.getElementById('k425par');
              var hid = doc.getElementById('k425hid');
              var child = doc.getElementById('k425child');
              var fired = { par: false, hid: false, child: false };
              par.addEventListener('beforematch', function () { fired.par = true; });
              hid.addEventListener('beforematch', function () { fired.hid = true; });
              child.addEventListener('beforematch', function () { fired.child = true; });
              location.hash = '#k425child';
              out.push('basic:' + fired.par + ':' + fired.hid + ':' + fired.child
                + ':' + par.hasAttribute('hidden') + ':' + hid.hasAttribute('hidden')
                + ':' + child.hasAttribute('hidden'));
              // ② 快照先行（handler 内移 h1 入 h2）
              var h1 = doc.getElementById('k425h1');
              var h2 = doc.getElementById('k425h2');
              var fired1 = false;
              var fired2 = false;
              h1.addEventListener('beforematch', function () { fired1 = true; h2.appendChild(h1); });
              h2.addEventListener('beforematch', function () { fired2 = true; });
              location.hash = '#k425h1child';
              out.push('snap:' + fired1 + ':' + fired2 + ':' + h1.hasAttribute('hidden')
                + ':' + h2.hasAttribute('hidden'));
              // ③ abort（handler 改 hidden → 算法中止）
              var a1 = doc.getElementById('k425a1');
              var a2 = doc.getElementById('k425a2');
              var a3 = doc.getElementById('k425a3');
              var r = { openDuring: null, hiddenDuring: null, bubbleTargetA1: false,
                ownFired: false, toggled: false };
              a1.addEventListener('beforematch', function () {
                r.openDuring = a1.open;
                r.hiddenDuring = String(a1.hidden);
                a2.addEventListener('beforematch', function (e) {
                  if (e.target === a1) r.bubbleTargetA1 = true;
                  a1.hidden = true;
                }, { once: true });
              }, { once: true });
              a2.addEventListener('beforematch', function (e) { if (e.target === a2) r.ownFired = true; });
              a3.addEventListener('toggle', function () { r.toggled = true; });
              location.hash = '#k425a1child';
              out.push('abort:' + r.openDuring + ':' + r.hiddenDuring + ':' + r.bubbleTargetA1
                + ':' + r.ownFired + ':' + r.toggled + ':' + a3.hasAttribute('open')
                + ':' + String(a2.hidden));
              // ④ R5253 target 本体 closed details 保留
              var d4 = doc.getElementById('k425d4');
              location.hash = '#k425d4';
              out.push('det:' + d4.hasAttribute('open'));
              return out.join('|');
            })()
            "#,
        )
        .unwrap();
    assert_eq!(
        out.value,
        "basic:true:true:false:false:false:false\
         |snap:true:false:false:true\
         |abort:true:until-found:true:false:false:false:until-found\
         |det:true"
    );
    adopt_reset_for_new_page();
}
