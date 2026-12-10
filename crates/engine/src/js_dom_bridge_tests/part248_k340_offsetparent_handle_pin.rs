// js_dom_bridge 测试切片 248。本文件经 `js_dom_bridge_tests.rs` 的 `include!` 并入同一模块，
// 与前序切片共享模块作用域（generate_js_dom_shim / register_dom_callbacks / DomMutation 等）。

/// k340 钉测（同日 diag 定谳刀改造；diag 通道普查输出存档
/// `.acceptance/wptfyi-css/k340/diag5.log`，孪生门页 V1-V3 三臂同代 gen bin
/// b7018a19a 实证先行）：offsetParent handle-only 链解析。k339 定谳 script-created
/// 树 `_zwOffsetParentSel` selector 走链首 hop 恒 miss 落 body（css-flexbox
/// abspos/position-absolute-012/013 整页 P→0 机制根因）；修复面＝走链经
/// `_parentNodeFor`＋R51 反链二次探返元素 wrapper＋`_zwOffsetGcs` 双通道 gCS
/// （part04/part05）。五臂锚定规范行为：
/// https://drafts.csswg.org/cssom-view-1/#dom-htmlelement-offsetparent
/// （positioned 祖先命中且 wrapper 身份稳定）、
/// https://drafts.csswg.org/cssom-view-1/#dom-htmlelement-offsettop
/// （offsetTop/Left 相对 offsetParent padding edge 取整）、fixed 无 CB 建立者
/// 返 null、无 positioned 祖先回落 body、parsed 静态链零漂移。
#[test]
fn test_k340_offsetparent_handle_chain_pin() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    crate::js_dom_bridge::publish_mut_applied_cursor(0);
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(Vec::new()));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        // 静态 parsed 链（零漂移臂）：relpos>flexbox>abspos 纯标记，与 script 臂同构。
        "<html><head><style>.relpos{position:relative}.flexbox{display:flex;width:600px;height:50px}.abspos{position:absolute;width:20px;height:20px}</style></head><body><div class=\"relpos\" id=\"srel\"><div class=\"flexbox\"><div class=\"abspos\" id=\"sabs\"></div></div></div></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://example.com/page".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    crate::js_dom_bridge::set_pending_layout_viewport(800, 600);
    register_dom_callbacks(
        &mut sandbox,
        &mutations,
        &dom_html,
        &page_url,
        &canvas_registry,
        None,
    );

    // script-created 流（013 页同构）：class 链 / inline-style 链 / fixed 臂 / body 回落臂。
    sandbox
        .execute(
            "var bRel=document.createElement('div');bRel.className='relpos';document.body.appendChild(bRel); \
             var bFlex=document.createElement('div');bFlex.className='flexbox';bRel.appendChild(bFlex); \
             var bAbs=document.createElement('div');bAbs.className='abspos';bFlex.appendChild(bAbs); \
             var iRel=document.createElement('div');document.body.appendChild(iRel);iRel.setAttribute('style','position:relative'); \
             var iFlex=document.createElement('div');iFlex.className='flexbox';iRel.appendChild(iFlex); \
             var iAbs=document.createElement('div');iAbs.className='abspos';iFlex.appendChild(iAbs); \
             var fRel=document.createElement('div');fRel.className='relpos';document.body.appendChild(fRel); \
             var fAbs=document.createElement('div');fAbs.className='abspos';fRel.appendChild(fAbs);fAbs.setAttribute('style','position:fixed'); \
             var p0=document.createElement('div');p0.className='abspos';document.body.appendChild(p0);",
        )
        .unwrap();

    // 臂 1：handle 通道 gCS 级联真值（修复通道前提——走链对 handle-only 祖先的
    // position 判定依赖此通道）。
    let v = sandbox
        .execute("__zw_get_computed_style_by_handle(bRel.__zwHandle, 'position')")
        .unwrap()
        .value;
    assert_eq!(v, "relative", "handle 通道 gCS 必须解析 .relpos 规则 position:relative");

    // 臂 2：script-created class 链——offsetParent 命中 relpos 且 wrapper 身份恒等
    //（页面 face 代理稳定性），offsetTop/Left 相对 relpos padding edge。
    for (expr, want, msg) in [
        ("String(bAbs.offsetParent === bRel)", "true", "offsetParent 必须恒等 bRel wrapper"),
        ("String(bAbs.offsetTop)", "0", "offsetTop 相对 relpos 应为 0"),
        ("String(bAbs.offsetLeft)", "0", "offsetLeft 相对 relpos 应为 0"),
    ] {
        let v = sandbox.execute(expr).unwrap().value;
        assert_eq!(v, want, "{msg}");
    }

    // 臂 3：script-created inline-style 链——级联 inline 声明同样命中。
    let v = sandbox.execute("String(iAbs.offsetParent === iRel)").unwrap().value;
    assert_eq!(v, "true", "inline-style 链 offsetParent 必须恒等 iRel");
    let v = sandbox.execute("String(iAbs.offsetTop)").unwrap().value;
    assert_eq!(v, "0", "inline-style 链 offsetTop 应为 0");

    // 臂 4：fixed 无 CB 建立者——offsetParent 为 null（fRel relative 非 fixed 的 CB）。
    let v = sandbox.execute("String(fAbs.offsetParent)").unwrap().value;
    assert_eq!(v, "null", "fixed 元素无 CB 建立者时 offsetParent 必须为 null");

    // 臂 5：parsed 静态链零漂移——修后 parsed 树走链语义与修复前一致（身份+偏移）。
    let v = sandbox
        .execute("var se=document.getElementById('srel'),sa=document.getElementById('sabs'); String(sa.offsetParent === se)")
        .unwrap()
        .value;
    assert_eq!(v, "true", "parsed 静态链 offsetParent 必须恒等 #srel");
    let v = sandbox.execute("String(document.getElementById('sabs').offsetTop)").unwrap().value;
    assert_eq!(v, "0", "parsed 静态链 offsetTop 应为 0");

    // 臂 6：无 positioned 祖先——回落 body（tagName 锚定，不绑 body wrapper 单例身份）。
    let v = sandbox
        .execute("p0.offsetParent ? p0.offsetParent.tagName : 'null'")
        .unwrap()
        .value;
    assert_eq!(v, "BODY", "无 positioned 祖先时 offsetParent 必须回落 body");
}
