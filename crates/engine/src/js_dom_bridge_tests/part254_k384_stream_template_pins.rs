// 刀k384（wptfyi-dom，2026-12-14，stream-html-unsafe 残 2F）：模板接收者流写
// 落位全机常驻钉。缺陷面：①流容器路由 contents 视图后 `_r145SelKids` 缺槽
// 回落共享宿主 registry 列——视图 own appendChild 产物落 `_handleChildren`，
// 宿主 childNodes 融合读双现流内容（「nothing is inserted into the template
// itself」expected 0 got 2）；②'html' 位清容只清 contents 列，宿主 light 子
//（innerHTML= 预置解析物）残留（「existing template contents are replaced」
// 断言面）；③写拒 conversion 错误（Symbol/toString throw，无 parser-abort 标）
// 恒走 k348 全回滚清掉已落位内容（「abort() while a write that aborts the
// parser is in flight」innerHTML 期望 `<p>a</p>`）。修复（part04＋part15）：
// 缺槽独立建册＋清容段 template 宿主侧有界清＋RejectAbort 反演（conversion
// 错误轻中止，pendingSrcScript 全回滚臂保留＝D6 五拒绝案断言面不变）。
// 共落勘误：part15 ②③两 hunk 经 k384b 提交 55b295cad 共落入库（同文件在飞
// 并发吞并，勘误归账见 master）；本提交携 part04 ①分槽面＋本钉（回填常驻
// 覆盖）。判读 dp 电池 k384 增量＝+3P/−3F（unsafe 2＋stream-html 模板替换 1）。
// WPT 上游 stream-html-unsafe 18 子测为判读通道（语料 gitignored，本钉为
// 常驻回归门）。
// https://html.spec.whatwg.org/#html-streaming-methods
// https://html.spec.whatwg.org/multipage/scripting.html#the-template-element

/// 刀k384 钉共用沙箱装配（同 part252 k383_sandbox 形制）。
macro_rules! k384_sandbox {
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
        let page_url = Arc::new(Mutex::new("https://zero.test/k384".to_string()));
        let canvas_registry = Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
        sandbox
    }};
}

/// ①模板接收者流写落位（语料「streamHTMLUnsafe into a template」三断言同源）：
/// 宿主 childNodes 空＋contents 持流产物＋既有 contents 被替换。async IIFE 形
///（part10 先例：execute 泵 microtask，write 落定后再读全局）。
#[test]
fn stream_template_faces_k384() {
    let mut sandbox = k384_sandbox!();
    sandbox
        .execute(
            "(async function(){\
               var el = document.createElement('template');\
               el.innerHTML = 'before';\
               var w = el.streamHTMLUnsafe().getWriter();\
               await w.write('<div id=added>A</div>');\
               globalThis.__r384a = [\
                 String(el.childNodes.length),\
                 el.content.getElementById('added') ? el.content.getElementById('added').textContent : 'no-div',\
                 String(el.content.textContent),\
               ].join('|');\
             })();",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r384a").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "0", "宿主 childNodes 恒空（流产物不入模板本位）: {}", parts[0]);
    assert_eq!(parts[1], "A", "contents 持流写 div（textContent A）: {}", parts[1]);
    assert_eq!(parts[2], "A", "既有 contents 被替换（innerHTML 预置物不残留）: {}", parts[2]);
}

/// ②写拒 conversion 错误轻中止（语料「abort() while a write that aborts the
/// parser is in flight」同源）：`<p>a</p>` 已落位内容在写拒＋abort 链后存活。
#[test]
fn stream_reject_light_abort_keeps_content_k384() {
    let mut sandbox = k384_sandbox!();
    sandbox
        .execute(
            "(async function(){\
               var el = document.createElement('div');\
               var w = el.streamHTMLUnsafe().getWriter();\
               await w.write('<p>a</p>');\
               var rej = '', closedRej = '';\
               var wp = w.write(Symbol('bad'));\
               var ap = w.abort('aborted');\
               try { await wp; rej = 'no-reject'; }\
               catch (e) { rej = (e instanceof TypeError) ? 'typeerror' : 'other:' + typeof e; }\
               try { await ap; } catch (e) { rej += '|abort-threw'; }\
               try { await w.closed; } catch (e) { closedRej = String(e); }\
               globalThis.__r384b = [rej, closedRej, String(el.innerHTML)].join('|');\
             })();",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r384b").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "typeerror", "conversion 错误写拒为 TypeError: {}", parts[0]);
    assert_eq!(parts[1], "aborted", "abort() 后 writer.closed 拒因 aborted: {}", parts[1]);
    assert_eq!(parts[2], "<p>a</p>", "已落位内容存活（轻中止不清容）: {}", parts[2]);
}

/// ③contents 独立槽持久（R5002 M3 门＋k280 分槽面）：content.appendChild 产物
/// 跨读稳定、宿主 childNodes 不受染——独立建册不得回退就地活数组持久性。
#[test]
fn template_content_slot_persistence_k384() {
    let mut sandbox = k384_sandbox!();
    sandbox
        .execute(
            "var t = document.createElement('template');\
             t.content.appendChild(document.createElement('div'));\
             var first = t.content.childNodes.length;\
             var second = t.content.childNodes.length;\
             globalThis.__r384c = [\
               String(first),\
               String(second),\
               t.content.firstChild ? t.content.firstChild.nodeName : 'no-fc',\
               String(t.childNodes.length),\
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r384c").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "content.appendChild 首读持 1: {}", parts[0]);
    assert_eq!(parts[1], "1", "二读稳定（就地活数组非临时列表）: {}", parts[1]);
    assert_eq!(parts[2], "DIV", "firstChild 派生正确: {}", parts[2]);
    assert_eq!(parts[3], "0", "宿主 childNodes 不受 contents append 染: {}", parts[3]);
}
