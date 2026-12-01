// 刀121（wptfyi-dom s10k141 翻转窗，2026-12-02）钉面：document 级 qS/qSA 的
// pending SetInnerHtml stale 命中过滤。
//
// 背景：`innerHTML=` 以 SIH 入 journal、apply 在脚本批间落地；窗口内
// with_query_view_doc 的 live_ok 谓词只数 InsertAdjacentHtml（R57 重放面排除
// SIH——R3029 removedNodes 读旧子依赖该排除）→ 查询直读 apply 前旧树：
// qS 命中上一代子树（runner corpus ElementInternals-setFormValue.html 第
// 3/4/5 轮 trap 翻转、qSA 新旧双计 form0=2，zz-k121a-qsroute-probe 52 dump
// 实证）。刀121b 在 `__zw_query_match_sih`/`__zw_query_all_sih` **变体**回调
// 剔除被替换旧子树命中 → host miss → shim pending plain 臂（R51c/R145/
// R3902b）以本地解析视图回退——与页面 innerHTML 本地视图同代同身份（k120
// plain face 提交管线直达）。分派门：setter 管道旗标 `__zwSihLocalView`
// （本钉 ② 重写走 setter 即置旗）——journal 直接埋 SIH 的宿主 harness 态
// 无本地回退面，走原回调保持 spec 语义（part21 r155 定谳）。
//
// 本钉守护（宿主 execute 面，语料页同几何：form 为重写容器**顶层**子代）：
// ① 基线（无 pending 窗口）qS 命中旧树；② 重写后 qS 指**新一代**（stale 旧
// form 剔除）；③ qSA 单计（新旧双计消除）；④ SIH 目标容器自身查询不被过滤
// （innerHTML= 替换的是子代，容器本体仍有效命中）；⑤ 无关子树零变化；
// ⑥ 二次重写（latest-wins 窗）qS 仍指最新代。
// 边界保持（不在本钉域）：定位读通道 R3029（removedNodes.tagName 读旧子）、
// R47（remove 后 querySelector 仍命中）各自既有钉面守护。
//
// spec：
// https://dom.spec.whatwg.org/#dom-parentnode-queryselector
// https://dom.spec.whatwg.org/#dom-parentnode-queryselectorall
// https://dom.spec.whatwg.org/#dom-element-innerhtml

#[test]
fn query_sih_stale_filter_k121() {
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
        "<html><body><div id=\"c\"><form action=\"/old\" id=\"f0\"><input name=\"a\" value=\"1\"></form></div><div id=\"keep\"><b></b></div></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("https://zero.test/k121".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    let out = sandbox
        .execute(
            "var parts = [];\
             try {(function () {\
             // ① 基线：无 pending 时直读旧树（apply 游标未推进、窗口空）。
             var f0 = document.querySelector('form');\
             parts.push('base:' + (f0 ? f0.getAttribute('action') : 'null'));\
             // ② innerHTML 重写 #c（SIH pending 窗口开）——语料页同几何：form
             // 为重写片段**顶层**子代（R145/R5331 槽锚放行域）。
             var c = document.getElementById('c');\
             c.innerHTML = '<form action=\"/new\"><input name=\"a\" value=\"2\"></form>';\
             // ③ qS：stale 旧 form 剔除 → host miss → pending plain 回落新一代。
             var f1 = document.querySelector('form');\
             parts.push('qs:' + (f1 ? f1.getAttribute('action') : 'null'));\
             // ④ qSA：新旧双计消除（翻转窗 form0=2 形态 → 单计新代）。
             var all = document.querySelectorAll('form');\
             parts.push('qsa:' + all.length + ':' + (all[0] ? all[0].getAttribute('action') : '-'));\
             // ⑤ SIH 目标容器自身不被过滤（innerHTML= 替换的是子代）。
             parts.push('ct:' + (document.querySelector('#c') ? 'ok' : 'null'));\
             // ⑥ 无关子树零变化（过滤面仅 SIH 目标子树）。
             parts.push('kp:' + (document.querySelector('#keep') ? 'ok' : 'null'));\
             // ⑦ 二次重写（latest-wins 窗）：双 SIH 同选择器，qS 仍指最新代。
             c.innerHTML = '<form action=\"/newest\"></form>';\
             var f2 = document.querySelector('form');\
             parts.push('qs2:' + (f2 ? f2.getAttribute('action') : 'null'));\
             })(); } catch (fatal121) {\
               parts.push('FATAL:' + (fatal121 && fatal121.message) + ':' + String(fatal121 && fatal121.stack).slice(0, 160));\
             }\
             parts.join('|')",
        )
        .unwrap()
        .value;

    let segs: Vec<&str> = out.split('|').collect();
    assert_eq!(segs.len(), 6, "钉面段数: {}", out);
    assert_eq!(segs[0], "base:/old", "① 基线（无 pending）命中旧树: {}", segs[0]);
    assert_eq!(
        segs[1], "qs:/new",
        "② 重写后 qS 指新一代（stale 旧 form 剔除 → pending plain 回落）: {}",
        segs[1]
    );
    assert_eq!(segs[2], "qsa:1:/new", "③ qSA 单计新代（双计消除）: {}", segs[2]);
    assert_eq!(segs[3], "ct:ok", "④ SIH 目标容器自身不被过滤: {}", segs[3]);
    assert_eq!(segs[4], "kp:ok", "⑤ 无关子树零变化: {}", segs[4]);
    assert_eq!(
        segs[5], "qs2:/newest",
        "⑥ 二次重写 latest-wins 窗 qS 指最新代: {}",
        segs[5]
    );
}
