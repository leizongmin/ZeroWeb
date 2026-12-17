// 刀k422（wptfyi-html，2026-12-17）：编辑域反射簇常驻钉（红态＝任一段期望串失配）。
// 语义五族（WPT chrome 对账定谳，钉测取代表性子集）：
// ① contentEditable 枚举 setter 规范化（contenteditable-enumerated-ascii-case-
//    insensitive.html 24 断言形）：ASCII-CI 关键字归一存小写、'inherit' → 移除属性、
//    非法（'foobar'/'falſe' U+017F/'plaıntext-only' U+0131）→ SyntaxError（'' 为
//    合法空串关键字 → true 态）；
//    getter plaintext-only 态 → "plaintext-only"（旧误 'inherit'）。
// ② isContentEditable（user-interaction-editing-* 形）：plaintext-only → true；
//    父 contenteditable=true → 子 true；移除属性 → false；designMode 'on' → true。
// ③ autocapitalize（autocapitalize.html 形）：getter 返状态关键字（'on'→'sentences'、
//    'off'→'none'、invalid→'sentences'、''→''、缺省→''）；form-associated 六标签
//    缺省继承 form owner（parent 与 form= 属性两路）；img 非继承 → ''；刀k424
//    补 own-'' 继承矩阵（继承型 own '' 视同缺失续链）。
// ④ autocorrect（autocorrection.html 形）：setter ToBoolean → 'on'/'off'；getter
//    boolean（ASCII-CI 'off'→false、''/非法→true、缺省→true）；input
//    password/email/url 恒 false；form 'off' 继承 → false；img 非继承 → true。
// ⑤ spellcheck 默认/继承（spellcheck-default-behavior.html 形）：password false-by-
//    default、textarea/text-input true-by-default、editing-host true-by-default、
//    祖先链 inherit（invalid 续走不即停）。
// ⑥ hidden until-found 字符串态（hidden-idl.html 形）：'UNTIL-FOUND' 归一存
//    'until-found' 且 getter 返字符串；U+0131 非命中 → boolean true；falsy → 移除
//    （刀k423 补 sel/handle 双 face setAttribute 残留毒序 falsy 清理＝getAttribute
//    null）。
// https://html.spec.whatwg.org/multipage/interaction.html#attr-contenteditable

#[cfg(feature = "script-runtime")]
#[test]
fn k422_editing_reflection_pins() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, SandboxConfig, V8Sandbox};

    adopt_reset_for_new_page();
    let dom_html = Arc::new(Mutex::new(
        "<!doctype html><html><body><div id=rp422 contenteditable=true accesskey=w>x</div><div id=rq422>y</div><div id=hd423>z</div></body></html>".to_string(),
    ));
    let mutations = Arc::new(Mutex::new(Vec::<DomMutation>::new()));
    let page_url = Arc::new(Mutex::new("https://example.test/k422".to_string()));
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
              function th(fn) { try { return fn(); } catch (e) { return 'THROW:' + (e && e.name); } }
              // ① contentEditable setter 规范化 + getter plaintext-only
              var e1 = doc.createElement('div');
              e1.contentEditable = 'TRUE';
              out.push('ce-true:' + e1.contentEditable + ':' + e1.getAttribute('contenteditable'));
              var e2 = doc.createElement('div');
              e2.contentEditable = 'FALSE';
              out.push('ce-false:' + e2.contentEditable + ':' + e2.getAttribute('contenteditable'));
              var e3 = doc.createElement('div');
              e3.contentEditable = 'INHERIT';
              out.push('ce-inherit:' + JSON.stringify(e3.getAttribute('contenteditable')));
              var e4 = doc.createElement('div');
              e4.contentEditable = 'PLAINTEXT-ONLY';
              out.push('ce-pto:' + e4.contentEditable + ':' + e4.getAttribute('contenteditable'));
              e4.setAttribute('contenteditable', 'Plaintext-Only');
              out.push('ce-get-pto:' + e4.contentEditable);
              e4.setAttribute('contenteditable', 'foo');
              out.push('ce-get-invalid:' + e4.contentEditable);
              out.push('ce-throw:' + th(function () { e4.contentEditable = 'foobar'; })
                + ':' + th(function () { e4.contentEditable = 'falſe'; })
                + ':' + th(function () { e4.contentEditable = 'plaıntext-only'; }));
              e4.contentEditable = '';
              out.push('ce-empty:' + e4.contentEditable + ':' + JSON.stringify(e4.getAttribute('contenteditable')));
              // ② isContentEditable
              var e5 = doc.createElement('div');
              e5.setAttribute('contenteditable', 'plaintext-only');
              out.push('ice-pto:' + e5.isContentEditable);
              var e6 = doc.createElement('div');
              e6.contentEditable = 'true';
              var e6c = doc.createElement('span');
              e6.appendChild(e6c);
              var iceChild = e6c.isContentEditable;
              e6.removeAttribute('contenteditable');
              out.push('ice-walk:' + iceChild + ':' + e6c.isContentEditable + ':' + e6.isContentEditable);
              var e7 = doc.createElement('div');
              e7.setAttribute('contenteditable', 'false');
              out.push('ice-false:' + e7.isContentEditable);
              var e8 = doc.createElement('span');
              doc.body.appendChild(e8);
              var dmOff = e8.isContentEditable;
              doc.designMode = 'on';
              var dmOn = e8.isContentEditable;
              doc.designMode = 'off';
              out.push('ice-dm:' + dmOff + ':' + dmOn);
              // ③ autocapitalize
              var a1 = doc.createElement('div');
              a1.autocapitalize = 'on';
              out.push('ac-on:' + a1.autocapitalize + ':' + a1.getAttribute('autocapitalize'));
              a1.autocapitalize = 'off';
              out.push('ac-off:' + a1.autocapitalize);
              out.push('ac-missing:' + doc.createElement('div').autocapitalize);
              a1.autocapitalize = '';
              out.push('ac-empty:' + JSON.stringify(a1.autocapitalize) + ':' + JSON.stringify(a1.getAttribute('autocapitalize')));
              a1.autocapitalize = 'foo';
              out.push('ac-invalid:' + a1.autocapitalize + ':' + a1.getAttribute('autocapitalize'));
              a1.setAttribute('autocapitalize', 'NoNe');
              var acCiAttr = a1.getAttribute('autocapitalize');
              a1.autocapitalize = 'WORDS';
              out.push('ac-ci:' + a1.autocapitalize + ':' + acCiAttr + ':' + a1.getAttribute('autocapitalize'));
              var af = doc.createElement('form');
              af.id = 'af422';
              af.setAttribute('autocapitalize', 'on');
              doc.body.appendChild(af);
              var ai1 = doc.createElement('input');
              af.appendChild(ai1);
              var ai2 = doc.createElement('input');
              ai2.setAttribute('form', 'af422');
              doc.body.appendChild(ai2);
              var aimg = doc.createElement('img');
              af.appendChild(aimg);
              var acInh1 = ai1.autocapitalize;
              var acInh2 = ai2.autocapitalize;
              var acImg = aimg.autocapitalize;
              af.removeAttribute('autocapitalize');
              var acInhNone = ai1.autocapitalize;
              af.setAttribute('autocapitalize', 'on');
              out.push('ac-form:' + acInh1 + ':' + acInh2 + ':' + acImg + ':' + acInhNone);
              af.parentNode.removeChild(af);
              ai2.parentNode.removeChild(ai2);
              // 刀k424：autocapitalize own-'' 继承矩阵（k423 回滚重落）——继承型
              // own '' 视同缺失续走链：form on→'sentences'、words→'words'、invalid
              // →'sentences' 停继承、form 缺属性→''；非继承 img own ''→''。
              var af24 = doc.createElement('form');
              af24.id = 'af424';
              af24.setAttribute('autocapitalize', 'on');
              doc.body.appendChild(af24);
              var ai24 = doc.createElement('input');
              ai24.setAttribute('autocapitalize', '');
              af24.appendChild(ai24);
              var ac24a = ai24.autocapitalize;
              af24.setAttribute('autocapitalize', 'words');
              var ac24b = ai24.autocapitalize;
              af24.setAttribute('autocapitalize', 'foo');
              var ac24c = ai24.autocapitalize;
              af24.removeAttribute('autocapitalize');
              var ac24d = ai24.autocapitalize;
              af24.parentNode.removeChild(af24);
              var aimg24 = doc.createElement('img');
              aimg24.setAttribute('autocapitalize', '');
              out.push('ac-inh-empty:' + ac24a + ':' + ac24b + ':' + ac24c + ':' + ac24d + ':' + aimg24.autocapitalize);
              // ④ autocorrect
              var r1 = doc.createElement('div');
              r1.autocorrect = true;
              out.push('acr-true:' + r1.autocorrect + ':' + r1.getAttribute('autocorrect'));
              r1.autocorrect = 'hello';
              out.push('acr-str:' + r1.autocorrect + ':' + r1.getAttribute('autocorrect'));
              r1.autocorrect = false;
              out.push('acr-false:' + r1.autocorrect + ':' + r1.getAttribute('autocorrect'));
              r1.autocorrect = 0;
              out.push('acr-zero:' + r1.autocorrect + ':' + r1.getAttribute('autocorrect'));
              r1.setAttribute('autocorrect', 'OFF');
              var rAttrOff = r1.autocorrect;
              r1.setAttribute('autocorrect', 'invalid_value');
              var rAttrInv = r1.autocorrect;
              r1.setAttribute('autocorrect', '');
              out.push('acr-attr:' + rAttrOff + ':' + rAttrInv + ':' + r1.autocorrect);
              out.push('acr-missing:' + doc.createElement('div').autocorrect);
              var rf = doc.createElement('form');
              rf.id = 'rf422';
              rf.setAttribute('autocorrect', 'off');
              doc.body.appendChild(rf);
              var ri1 = doc.createElement('input');
              rf.appendChild(ri1);
              var rpw = doc.createElement('input');
              rpw.setAttribute('type', 'password');
              rf.appendChild(rpw);
              var rtx = doc.createElement('input');
              rtx.setAttribute('type', 'text');
              rf.appendChild(rtx);
              var rimg = doc.createElement('img');
              rf.appendChild(rimg);
              var rInh = ri1.autocorrect;
              var rPw = rpw.autocorrect;
              var rTx = rtx.autocorrect;
              var rImg = rimg.autocorrect;
              rf.setAttribute('autocorrect', 'on');
              var rPwOn = rpw.autocorrect;
              var rTxOn = rtx.autocorrect;
              rf.removeAttribute('autocorrect');
              out.push('acr-form:' + rInh + ':' + rPw + ':' + rTx + ':' + rImg + ':' + rPwOn + ':' + rTxOn);
              rf.parentNode.removeChild(rf);
              // ⑤ spellcheck 默认/继承
              var sf = doc.createElement('div');
              sf.setAttribute('spellcheck', 'false');
              doc.body.appendChild(sf);
              var spw = doc.createElement('input');
              spw.setAttribute('type', 'password');
              sf.appendChild(spw);
              var sta = doc.createElement('textarea');
              sf.appendChild(sta);
              var stx = doc.createElement('input');
              stx.setAttribute('type', 'text');
              sf.appendChild(stx);
              var smid = doc.createElement('div');
              sf.appendChild(smid);
              var sspan = doc.createElement('span');
              smid.appendChild(sspan);
              var shost = doc.createElement('div');
              shost.setAttribute('contenteditable', 'true');
              sf.appendChild(shost);
              var shostSpan = doc.createElement('span');
              shost.appendChild(shostSpan);
              var sgarb = doc.createElement('div');
              sgarb.setAttribute('spellcheck', 'garbage');
              sf.appendChild(sgarb);
              var sgarbSpan = doc.createElement('span');
              sgarb.appendChild(sgarbSpan);
              var scPw = spw.spellcheck;
              var scTa = sta.spellcheck;
              var scTx = stx.spellcheck;
              var scSpan = sspan.spellcheck;
              var scHost = shostSpan.spellcheck;
              var scGarb = sgarbSpan.spellcheck;
              sf.parentNode.removeChild(sf);
              var st2 = doc.createElement('div');
              st2.setAttribute('spellcheck', 'true');
              doc.body.appendChild(st2);
              var spw2 = doc.createElement('input');
              spw2.setAttribute('type', 'password');
              st2.appendChild(spw2);
              var scPwTrue = spw2.spellcheck;
              st2.parentNode.removeChild(st2);
              out.push('sc:' + scPw + ':' + scTa + ':' + scTx + ':' + scSpan + ':' + scHost + ':' + scGarb + ':' + scPwTrue);
              // ⑥ hidden until-found 字符串态
              var h1 = doc.createElement('div');
              h1.hidden = 'until-found';
              out.push('h-uf:' + h1.hidden + ':' + h1.getAttribute('hidden'));
              h1.hidden = 'UNTIL-FOUND';
              var hCiAttr = h1.getAttribute('hidden');
              h1.setAttribute('hidden', 'untıl-found');
              var hNa = h1.hidden;
              h1.hidden = false;
              out.push('h-ci:' + hCiAttr + ':' + hNa + ':' + JSON.stringify(h1.getAttribute('hidden')) + ':' + h1.hidden);
              // r2806 exact fixture repro (parsed elements)
              var rp = doc.getElementById('rp422');
              var rq = doc.getElementById('rq422');
              rp.contentEditable = 'true';
              var r1a = rp.contentEditable;
              rq.contentEditable = 'true';
              var rqa = rq.contentEditable;
              var rqi = rq.isContentEditable;
              rq.contentEditable = 'false';
              var r2a = rq.contentEditable;
              var r2t = rq.getAttribute('contenteditable');
              var r2i = rq.isContentEditable;
              out.push('r2806:' + r1a + ':' + rqa + ':' + rqi + ':' + r2a + ':' + r2t + ':' + r2i);
              // 刀k423：hidden falsy sel-face 实例层清理（setAttribute 残留毒序）
              var hz = doc.getElementById('hd423');
              hz.setAttribute('hidden', 'foo');
              hz.hidden = null;
              out.push('h-falsy:' + JSON.stringify(hz.getAttribute('hidden')) + ':' + hz.hasAttribute('hidden'));
              var hc = doc.createElement('div');
              hc.setAttribute('hidden', 'foo');
              hc.hidden = 0;
              out.push('h-falsy-h:' + JSON.stringify(hc.getAttribute('hidden')));
              return out.join('|');
            })()
            "#,
        )
        .unwrap();
    assert_eq!(
        out.value,
        "ce-true:true:true|ce-false:false:false|ce-inherit:null|ce-pto:plaintext-only:plaintext-only\
         |ce-get-pto:plaintext-only|ce-get-invalid:inherit\
         |ce-throw:THROW:SyntaxError:THROW:SyntaxError:THROW:SyntaxError\
         |ce-empty:true:\"\"\
         |ice-pto:true|ice-walk:true:false:false|ice-false:false|ice-dm:false:true\
         |ac-on:sentences:on|ac-off:none|ac-missing:|ac-empty:\"\":\"\"|ac-invalid:sentences:foo\
         |ac-ci:words:NoNe:WORDS|ac-form:sentences:sentences::\
         |ac-inh-empty:sentences:words:sentences::\
         |acr-true:true:on|acr-str:true:on|acr-false:false:off|acr-zero:false:off\
         |acr-attr:false:true:true|acr-missing:true\
         |acr-form:false:false:false:true:false:true\
         |sc:false:true:true:false:true:false:false\
         |h-uf:until-found:until-found|h-ci:until-found:true:null:false\
         |r2806:true:true:true:false:false:false\
         |h-falsy:null:false|h-falsy-h:null"
    );
    adopt_reset_for_new_page();
}
