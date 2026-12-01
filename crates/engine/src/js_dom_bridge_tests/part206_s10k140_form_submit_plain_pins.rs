// 刀120（wptfyi-dom s10k140）钉面：plain 世界 form.submit() 提交管线。
//
// 背景：runner corpus 页文档树为 plain 世界产物（无 sel/handle，diag 实证
// proto=HTMLElement），FORM IDL 面由 k117d plain 工厂 own property 安装
//（elements/length/reset）——submit 此前缺席，ElementInternals-setFormValue
// 54F 簇全数死于 `$(...).submit is not a function`。
//
// 本钉守护（宿主 execute 面，无网络桥——iframe 导航臂不可在此复现）：
// ① submit 方法存在（plain FORM arm own property）；② construct-entry-list
// FACE internals 条目（string／File+filename 覆盖／FormData 展开且 name 属性
// 忽略／null 清除／空 FormData 零条目／无 name 不贡献／disabled 不贡献）；
// ③ USV scrub（lone surrogate → U+FFFD）；④ submit 事件跳过（spec submit()
// 通道无步 5）；⑤ constructing entry list flag 重入短路。
// named frame 导航＋location.search 序列化面由 WPT 常驻语料
// custom-elements/form-associated/ElementInternals-setFormValue.html 与
// form-disabled-callback.html submit 行守护（runner 有网络桥）。
//
// spec：
// https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#dom-form-submit
// https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#constructing-the-entry-list

#[test]
fn form_submit_plain_face_k120() {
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
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("https://zero.test/k120".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    let out = sandbox
        .execute(
            "var parts = [];\
             try {(function () {\
             class K120CE extends HTMLElement {\
               static get formAssociated() { return true; }\
               constructor() { super(); this.internals_ = this.attachInternals(); }\
             }\
             customElements.define('k120-ce', K120CE);\
             // ① 方法存在（plain FORM arm）＋reset 仍在（k117d 面不回退）。
             document.body.innerHTML = '<form id=\"f1\"></form>';\
             var f1 = document.getElementById('f1');\
             parts.push('m:' + (typeof f1.submit === 'function' && typeof f1.reset === 'function')\
               + ':ai' + typeof document.createElement('div').attachInternals);\
             // 选择器缺陷定谳记录（2026-12-02）：HEAD 上 document qS 对重写片段
             // 产物回落门 miss（matches('#b1 form') 命中而 querySelector 空）——
             // 刀121 已收口 pending SIH stale 命中面（part207 钉）；嵌套产物回落
             // 门归 k121b 挂账（见 run120 内 FIXME），此处不钉。
             // run：装载 markup → 挂 formdata 捕获（entries 序列化）→ setup → submit()。
             // gotP：shim pair store 原形（File 条目第三元 filename 覆盖面——\
             // FormData.get 只返 value 本体，覆盖只经 pair store 可观测）。
             function run120(markup, setup) {\
               document.body.innerHTML = '<div id=\"box120\">' + markup + '</div>';\
               // FIXME(k121b): 重写片段**嵌套**产物（form 在容器内层 div 下）的
               // pending 回落门 miss——querySelector 空（matches('#b1 form') 命中
               // 而 R145/R5331 槽锚爬升不含内层产物，HEAD zz-k120-sel-probe 实
               // 证）。刀121 已收口顶层产物 stale 命中面（part207 钉）；本嵌套面
               // 另行挂账，此处维持 qSA 形态。
               var form = document.querySelectorAll('form')[0];\
               if (!form) {\
                 return { got: 'TREE:kids' + document.body.children.length\
                   + ':qf' + document.querySelectorAll('form').length\
                   + ':html:' + document.body.innerHTML.slice(0, 80), gotP: null, submitFired: false };\
               }\
               var got = null, gotP = null, submitFired = false;\
               form.addEventListener('submit', function () { submitFired = true; });\
               form.addEventListener('formdata', function (ev) {\
                 var out = [];\
                 var it = ev.formData.entries();\
                 var r = it.next();\
                 while (!r.done) { out.push(r.value[0] + '=' + r.value[1]); r = it.next(); }\
                 got = out.join('&');\
                 try {\
                   gotP = ev.formData._p.map(function (e) {\
                     return e[0] + '~' + (e[1] instanceof Blob ? 'File:' + e[1].name : String(e[1]))\
                       + '~' + (e[2] === undefined ? '-' : String(e[2]));\
                   }).join(';');\
                 } catch (e120p) { gotP = 'PERR'; }\
               });\
               if (setup) setup(form);\
               try { form.submit(); } catch (e120s) { got = 'THROW:' + (e120s && e120s.message); }\
               return { got: got, gotP: gotP, submitFired: submitFired };\
             }\
             // ② 基础：input + CE string 条目（tree order：input 先、CE 后）。
             var r2 = run120('<form action=\"/x\"><input name=\"a\" value=\"b\"><k120-ce name=\"ce\"></k120-ce></form>',\
               function (form) { form.querySelector('k120-ce').internals_.setFormValue('cv'); });\
             parts.push('e:' + r2.got + ':se' + r2.submitFired);\
             // ③ 无 name CE 不贡献。
             var r3 = run120('<form action=\"/x\"><input name=\"a\" value=\"b\"><k120-ce></k120-ce></form>',\
               function (form) { form.querySelector('k120-ce').internals_.setFormValue('x'); });\
             parts.push('n:' + r3.got);\
             // ④ null 清除（setter delete 面）。
             var r4 = run120('<form action=\"/x\"><input name=\"a\" value=\"b\"><k120-ce name=\"ce\"></k120-ce></form>',\
               function (form) { form.querySelector('k120-ce').internals_.setFormValue(null); });\
             parts.push('z:' + r4.got);\
             // ⑤ 空 FormData 零条目。
             var r5 = run120('<form action=\"/x\"><input name=\"a\" value=\"b\"><k120-ce name=\"ce\"></k120-ce></form>',\
               function (form) { form.querySelector('k120-ce').internals_.setFormValue(new FormData()); });\
             parts.push('fe:' + r5.got);\
             // ⑥ FormData 展开多条目（name 属性被忽略——ce 名不出现在条目）。
             var r6 = run120('<form action=\"/x\"><input name=\"a\" value=\"b\"><k120-ce name=\"ce\"></k120-ce></form>',\
               function (form) {\
                 var fd = new FormData(); fd.append('k1', 'v1'); fd.append('k2', 'v2');\
                 form.querySelector('k120-ce').internals_.setFormValue(fd);\
               });\
             parts.push('fd:' + r6.got);\
             // ⑦ USV scrub（lone surrogate → U+FFFD，pair 保真）。
             var r7 = run120('<form action=\"/x\"><k120-ce name=\"ce\"></k120-ce></form>',\
               function (form) { form.querySelector('k120-ce').internals_.setFormValue('abc\\uDC00\\uD800def'); });\
             parts.push('u:' + r7.got);\
             // ⑧ File 状态：条目值 File 本体＋filename 第二参覆盖（e[2]）。
             var r8 = run120('<form action=\"/x\"><k120-ce name=\"ce\"></k120-ce></form>',\
               function (form) {\
                 var file = new File(['x'], 'file.txt');\
                 form.querySelector('k120-ce').internals_.setFormValue(file, 'test_file.txt');\
               });\
             parts.push('f:' + r8.gotP);\
             // ⑨ disabled CE 不贡献（form-disabled-callback submit 行同判据）。
             var r9 = run120('<form action=\"/x\"><input name=\"a\" value=\"b\"><k120-ce name=\"d\" disabled></k120-ce></form>',\
               function (form) { form.querySelector('k120-ce').internals_.setFormValue('dv'); });\
             parts.push('d:' + r9.got);\
             // ⑩ constructing flag 重入短路：formdata handler 内 form.submit()
             // 不重派（内层 return；外层 entry list 保持）。
             var reFires = 0;\
             document.body.innerHTML = '<div id=\"box120r\"><form id=\"fr\"><input name=\"a\" value=\"b\"></form></div>';\
             var formR = document.getElementById('fr');\
             formR.addEventListener('formdata', function (ev) {\
               reFires++;\
               if (reFires === 1) { try { formR.submit(); } catch (eR) {} }\
             });\
             formR.submit();\
             parts.push('re:' + reFires);\
             })(); } catch (fatal120) {\
               parts.push('FATAL:' + (fatal120 && fatal120.message) + ':' + String(fatal120 && fatal120.stack).slice(0, 160));\
             }\
             parts.join('|')",
        )
        .unwrap()
        .value;

    let segs: Vec<&str> = out.split('|').collect();
    assert_eq!(segs.len(), 10, "钉面段数: {}", out);
    assert!(
        segs[0].starts_with("m:true"),
        "① submit 方法存在且 reset 仍在: {}",
        segs[0]
    );
    assert_eq!(segs[1], "e:a=b&ce=cv:sefalse", "② 条目序＋submit 事件跳过: {}", segs[1]);
    assert_eq!(segs[2], "n:a=b", "③ 无 name CE 零条目: {}", segs[2]);
    assert_eq!(segs[3], "z:a=b", "④ setFormValue(null) 清除: {}", segs[3]);
    assert_eq!(segs[4], "fe:a=b", "⑤ 空 FormData 零条目: {}", segs[4]);
    assert_eq!(segs[5], "fd:a=b&k1=v1&k2=v2", "⑥ FormData 展开 name 忽略: {}", segs[5]);
    assert_eq!(
        segs[6],
        "u:ce=abc\u{FFFD}\u{FFFD}def",
        "⑦ USV lone surrogate → U+FFFD: {}",
        segs[6]
    );
    assert_eq!(
        segs[7], "f:ce~File:file.txt~test_file.txt",
        "⑧ File 条目＋filename 覆盖（pair store e[2]）: {}",
        segs[7]
    );
    assert_eq!(segs[8], "d:a=b", "⑨ disabled CE 零条目: {}", segs[8]);
    assert_eq!(segs[9], "re:1", "⑩ constructing flag 内层 submit 短路: {}", segs[9]);
}
