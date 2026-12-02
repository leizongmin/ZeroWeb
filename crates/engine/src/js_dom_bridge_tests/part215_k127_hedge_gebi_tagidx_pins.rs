// 刀127（wptfyi-dom s10k152）：pending 变异面四鲸修复常驻回归钉面。
//
// 背景见 docs/goal/wptfyi-dom/evidence/2026-12-02-s10k152-knife127-range-mutations-timeout.md：
// Range-mutations-dataChange/replaceData 双页整页 Timeout 的 shim 侧根因是
// pending 变异簿记的 O(E) 行为（E=页生命周期内变异条目数）随测试数线性放大。
// 本文件钉四项修复的可观察契约：
//
// 1. 消零印记（_zwHCDeadSet）生命周期——pendingAdded 条目随 removeChild 剔除并
//    盖印记，adjust 循环头 O(1) 快筛跳过死条目；重挂（revival）解除印记并恢复
//    索引登记。若印记泄漏（重挂不清除），后续 adjust 会错误跳过活条目——钉
//    「二次移除时 Range 仍被正确调整」防线。
// 2. tag 索引（_zwPendByTag）挂载翻转——detached 容器先登记（无索引）、随容器
//    整体挂载时子孙 in-doc 翻转必须补登（R145 查询命中）；移除后摘除。若在
//    `!has` 分支内登记，整体挂载形态假 miss。
// 3. gEBI 快道——[id="…"] 选择器化主查 + 引号转义 + 非法选择器字符枚举兜底，
//    重复 id 按树序取首（DOM 标准 getElementById 语义）。
//    https://dom.spec.whatwg.org/#ref-for-dom-nonelementparentnode-getelementbyid
// 4. qSA/qSA 全扫与印记跳过共存——印记条目不出现在查询结果（R161 全扫臂）。
//    https://dom.spec.whatwg.org/#dom-parentnode-queryselectorall

/// 钉 1：消零印记生命周期——(a) 首次移除按 DOM 标准调整 Range 边界到前父；
/// (b) 重挂后新建 Range 在二次移除时仍被正确调整（印记已解除，快筛不误杀）；
/// (c) 印记条目不复活查询（无复活路径下不可见）。
/// 断言翻转：印记未随重挂解除 → (b) Range 容器保持原文本节点（adjust 被跳）。
#[test]
fn hedge_dead_stamp_revival_adjust_k127() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};

    let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://zero.test/k127hedge".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__probe0 = 'setup-ok';\
             try {(function () {\
             var host = document.createElement('div');\
             var t1 = document.createTextNode('abcdef');\
             host.appendChild(t1);\
             document.body.appendChild(host);\
             var t2 = document.createTextNode('uvwxyz');\
             document.body.appendChild(t2);\
             /* 挂载后建 Range（容器在文档内） */\
             var r1 = document.createRange();\
             r1.setStart(t1, 2); r1.setEnd(t1, 4);\
             /* (a) 首次移除：host 是 body 首子（index 0），边界按标准调整到 body */\
             document.body.removeChild(host);\
             globalThis.__a1c = String(r1.startContainer === document.body);\
             globalThis.__a1o = String(r1.startOffset) + ':' + String(r1.endOffset);\
             /* (b) 重挂（印记解除）→ 新 Range → 二次移除仍须调整 */\
             document.body.appendChild(host);\
             var r3 = document.createRange();\
             r3.setStart(t1, 1); r3.setEnd(t1, 5);\
             document.body.removeChild(host);\
             globalThis.__b1c = String(r3.startContainer === document.body);\
             globalThis.__b1o = String(r3.startOffset) + ':' + String(r3.endOffset);\
             /* (c) 印记面：移除的子树不出现在文档查询 */\
             globalThis.__c1 = String(document.body.contains(t1));\
             /* 存活 Range 不受邻域移除牵连：t2 的 Range 全程在文档内 */\
             var r2 = document.createRange();\
             r2.setStart(t2, 1); r2.setEnd(t2, 3);\
             document.body.removeChild(t2);\
             globalThis.__d1c = String(r2.startContainer === document.body);\
             globalThis.__d1o = String(r2.startOffset) + ':' + String(r2.endOffset);\
             })(); } catch (fatalK127) {\
               globalThis.__fatal = 'FATAL:' + (fatalK127 && fatalK127.message) + ':' + String(fatalK127 && fatalK127.stack).slice(0, 200);\
             }\
             globalThis.__tail = 'end-reached';",
        )
        .unwrap();

    assert_eq!(
        sandbox.execute("globalThis.__probe0").unwrap().value,
        "setup-ok",
        "环境自检：globalThis 跨 execute 写读通（undefined＝持久化/上下文面问题）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__tail").unwrap().value,
        "end-reached",
        "脚本尾可达（undefined＝脚本中途终止且无 JS 可见异常）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__fatal || 'none'").unwrap().value,
        "none",
        "钉面脚本运行时异常网（先修此再判钉语义）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__a1c").unwrap().value,
        "true",
        "(a) 首次移除 Range 容器调整到 body（DOM 标准 remove 调整）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__a1o").unwrap().value,
        "0:0",
        "(a) 双边界坍缩到 (body, host 首子 index 0)（DOM 标准 remove 调整）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__b1c").unwrap().value,
        "true",
        "(b) 重挂解除印记后二次移除仍正确调整（快筛不误杀活条目）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__b1o").unwrap().value,
        "1:1",
        "(b) 双边界坍缩到 (body, host 此时 index 1)（重挂在末尾）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__c1").unwrap().value,
        "false",
        "(c) 移除子树不在文档内（印记后不可见）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__d1c").unwrap().value,
        "true",
        "(d) 邻域移除同样调整到 body"
    );
    assert_eq!(
        sandbox.execute("globalThis.__d1o").unwrap().value,
        "0:0",
        "(d) 双边界坍缩到 (body, t2 index 0)（host 重挂后 t2 为首子）"
    );
}

/// 钉 2：tag 索引挂载翻转——detached 容器先入 pending、整体挂载后子孙按 in-doc
/// 翻转补登索引；移除摘除；重挂再补登。gEBTN（R145 索引臂）与 qSA（R161 全扫臂，
/// 含 detached 命中面语义不同，只钉 in-doc 面）结果一致。
/// 断言翻转：索引登记被 `!has` 分支挡住（只在未 live 分支登记）→ (b) 整体挂载
/// 形态 gEBTN 假 miss。
#[test]
fn tag_index_attach_flip_k127() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};

    let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://zero.test/k127tagidx".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__probe0 = 'setup-ok';\
             try {(function () {\
             function colHas(col, nd) {\
               for (var i = 0; i < col.length; i++) if (col[i] === nd) return true;\
               return false;\
             }\
             var wrap = document.createElement('div');\
             var p1 = document.createElement('p');\
             wrap.appendChild(p1);\
             var sp1 = document.createElement('span');\
             wrap.appendChild(sp1);\
             /* (a) detached 容器整体不可见（in-doc 门） */\
             globalThis.__a1 = String(colHas(document.getElementsByTagName('p'), p1));\
             /* (b) 整体挂载 → 子孙 in-doc 翻转补登 → gEBTN 命中 */\
             document.body.appendChild(wrap);\
             globalThis.__b1 = String(colHas(document.getElementsByTagName('p'), p1));\
             globalThis.__b2 = String(colHas(document.getElementsByTagName('span'), sp1));\
             globalThis.__b3 = String(colHas(document.querySelectorAll('p'), p1));\
             /* (c) 移除摘除 */\
             document.body.removeChild(wrap);\
             globalThis.__c1 = String(colHas(document.getElementsByTagName('p'), p1));\
             globalThis.__c2 = String(colHas(document.querySelectorAll('p'), p1));\
             /* (d) 重挂再补登（索引与印记同步复活） */\
             document.body.appendChild(wrap);\
             globalThis.__d1 = String(colHas(document.getElementsByTagName('p'), p1));\
             /* (e) HTML 文档 tag 名大小写不敏感（tagName 归一复验） */\
             var pUpper = document.createElement('P');\
             document.body.appendChild(pUpper);\
             globalThis.__e1 = String(colHas(document.getElementsByTagName('p'), pUpper));\
             })(); } catch (fatalK127) {\
               globalThis.__fatal = 'FATAL:' + (fatalK127 && fatalK127.message) + ':' + String(fatalK127 && fatalK127.stack).slice(0, 200);\
             }\
             globalThis.__tail = 'end-reached';",
        )
        .unwrap();

    assert_eq!(
        sandbox.execute("globalThis.__probe0").unwrap().value,
        "setup-ok",
        "环境自检：globalThis 跨 execute 写读通（undefined＝持久化/上下文面问题）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__tail").unwrap().value,
        "end-reached",
        "脚本尾可达（undefined＝脚本中途终止且无 JS 可见异常）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__fatal || 'none'").unwrap().value,
        "none",
        "钉面脚本运行时异常网（先修此再判钉语义）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__a1").unwrap().value,
        "false",
        "(a) detached 容器子孙不在 gEBTN（in-doc 门）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__b1").unwrap().value,
        "true",
        "(b) 整体挂载后 gEBTN 命中（索引翻转补登）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__b2").unwrap().value,
        "true",
        "(b) span 同臂命中"
    );
    assert_eq!(
        sandbox.execute("globalThis.__b3").unwrap().value,
        "true",
        "(b) qSA in-doc 面同真"
    );
    assert_eq!(
        sandbox.execute("globalThis.__c1").unwrap().value,
        "false",
        "(c) 移除后 gEBTN 摘除"
    );
    assert_eq!(
        sandbox.execute("globalThis.__c2").unwrap().value,
        "false",
        "(c) qSA 同步摘除"
    );
    assert_eq!(
        sandbox.execute("globalThis.__d1").unwrap().value,
        "true",
        "(d) 重挂索引复活"
    );
    assert_eq!(
        sandbox.execute("globalThis.__e1").unwrap().value,
        "true",
        "(e) gEBTN('p') 命中 createElement('P')（HTML 大小写不敏感）"
    );
}

/// 钉 3：gEBI 快道——(a) 未挂载元素不可见（in-tree 门）＋挂载入队后同 turn 查得；
/// (b) 含引号 id 经
/// [id="…"] 转义主查命中；(c) 非法选择器字符 id 走枚举兜底命中；(d) 重复 id
/// 按树序取首；(e) 移除后不再命中。
/// 断言翻转：转义或兜底臂缺失 → (b)/(c) null（异常被吞后返回 null）。
#[test]
fn gebi_fastpath_selection_k127() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};

    let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://zero.test/k127gebi".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__probe0 = 'setup-ok';\
             try {(function () {\
             var a = document.createElement('p');\
             a.id = 'k127gA';\
             /* (a) pending（未挂载）查得 */\
             globalThis.__a1 = String(document.getElementById('k127gA') === a);\
             document.body.appendChild(a);\
             globalThis.__a2 = String(document.getElementById('k127gA') === a);\
             /* (b) 引号 id：选择器化需转义 */\
             var b = document.createElement('p');\
             b.setAttribute('id', 'k127\\\"gB');\
             document.body.appendChild(b);\
             globalThis.__b1 = String(document.getElementById('k127\\\"gB') === b);\
             /* (c) 非法选择器字符 id：枚举兜底 */\
             var c = document.createElement('p');\
             c.setAttribute('id', 'k127:g*C');\
             document.body.appendChild(c);\
             globalThis.__c1 = String(document.getElementById('k127:g*C') === c);\
             /* (d) 重复 id 树序取首：d2 先挂载 */\
             var d1 = document.createElement('p'); d1.id = 'k127dup';\
             var d2 = document.createElement('p'); d2.id = 'k127dup';\
             document.body.appendChild(d2);\
             document.body.appendChild(d1);\
             globalThis.__d1 = String(document.getElementById('k127dup') === d2);\
             /* (e) 移除摘除 */\
             document.body.removeChild(d1);\
             globalThis.__e1 = String(document.getElementById('k127dup') === d2);\
             document.body.removeChild(d2);\
             globalThis.__e2 = String(document.getElementById('k127dup'));\
             })(); } catch (fatalK127) {\
               globalThis.__fatal = 'FATAL:' + (fatalK127 && fatalK127.message) + ':' + String(fatalK127 && fatalK127.stack).slice(0, 200);\
             }\
             globalThis.__tail = 'end-reached';",
        )
        .unwrap();

    assert_eq!(
        sandbox.execute("globalThis.__probe0").unwrap().value,
        "setup-ok",
        "环境自检：globalThis 跨 execute 写读通（undefined＝持久化/上下文面问题）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__tail").unwrap().value,
        "end-reached",
        "脚本尾可达（undefined＝脚本中途终止且无 JS 可见异常）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__fatal || 'none'").unwrap().value,
        "none",
        "钉面脚本运行时异常网（先修此再判钉语义）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__a1").unwrap().value,
        "false",
        "(a) 未挂载元素不在树中不可见（spec getElementById 只搜树中节点，R125 in-doc 门）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__a2").unwrap().value,
        "true",
        "(a) appendChild 入队后同 turn 查得（pending-id 索引 sync-view 面）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__b1").unwrap().value,
        "true",
        "(b) 引号 id 转义主查命中"
    );
    assert_eq!(
        sandbox.execute("globalThis.__c1").unwrap().value,
        "true",
        "(c) 非法选择器字符枚举兜底命中"
    );
    assert_eq!(
        sandbox.execute("globalThis.__d1").unwrap().value,
        "true",
        "(d) 重复 id 树序取首（d2 先挂载）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__e1").unwrap().value,
        "true",
        "(e) 移除后取余下元素"
    );
    assert_eq!(
        sandbox.execute("globalThis.__e2").unwrap().value,
        "null",
        "(e) 全部移除后 null"
    );
}

/// 钉 4（刀127.1）：innerHTML 解析产物**深层** id 同 turn gEBI 可见。刀127 把 gEBI
/// 主查从嵌套 querySelector（R3902b 全 pending 扫带 R5331 锚点放行＝深层解析 id
/// 唯一可达臂）换 base-only `__zw_query_match`（视图 doc 不应用 SetInnerHtml）后，
/// `pending` 子树扫臂的 in-doc 门须放行无身份解析条目（`_zwPendingNodeInDoc`：
/// 顶层槽锚＋深层 parentNode 链爬升）。k120 form_submit_plain_face_k120 ⑩ 段
/// `body.innerHTML` 后 `getElementById('fr')` null 的常驻回归面（探针定谳
/// A-deep=false / B-top=true / C-comp=true，anchor 基线 fbcd5e546 绿＝k127 引入）。
/// 断言翻转：门未接爬升 → (a) 深层 id null；顶层 (b) 走 pendingEarly 槽臂不受影响；
/// (d) detached 容器深层 id 不可见＝R125 in-doc 语义不被爬升泄漏。
#[test]
fn gebi_innerhtml_deep_id_visibility_k127() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};

    let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://zero.test/k127deepid".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__probe0 = 'setup-ok';\
             try {(function () {\
             document.body.innerHTML = '<div id=\"k127dpbox\"><form id=\"k127dpfr\"><input></form></div>';\
             globalThis.__a1 = String(document.getElementById('k127dpfr') !== null);\
             globalThis.__a2 = String(document.getElementById('k127dpbox') !== null);\
             globalThis.__b1 = String(document.querySelector('[id=\"k127dpfr\"]') !== null);\
             var dEl = document.createElement('div');\
             dEl.innerHTML = '<p id=\"k127dpdet\">x</p>';\
             globalThis.__d1 = String(document.getElementById('k127dpdet') === null);\
             })(); } catch (fatalK127) {\
               globalThis.__fatal = 'FATAL:' + (fatalK127 && fatalK127.message) + ':' + String(fatalK127 && fatalK127.stack).slice(0, 200);\
             }\
             globalThis.__tail = 'end-reached';",
        )
        .unwrap();

    assert_eq!(
        sandbox.execute("globalThis.__probe0").unwrap().value,
        "setup-ok",
        "环境自检：globalThis 跨 execute 写读通（undefined＝持久化/上下文面问题）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__tail").unwrap().value,
        "end-reached",
        "脚本尾可达（undefined＝脚本中途终止且无 JS 可见异常）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__fatal || 'none'").unwrap().value,
        "none",
        "钉面脚本运行时异常网（先修此再判钉语义）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__a1").unwrap().value,
        "true",
        "(a) innerHTML 深层 id 同 turn gEBI 查得（pending 子树扫臂爬升门）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__a2").unwrap().value,
        "true",
        "(b) innerHTML 顶层 id 同 turn gEBI 查得（pendingEarly 槽臂既有面）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__b1").unwrap().value,
        "true",
        "(c) innerHTML 深层 id querySelector 复合形查得（R3902b 既有臂）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__d1").unwrap().value,
        "true",
        "(d) detached 容器深层 id 不可见（R125 in-doc 门不被爬升泄漏）"
    );
}

/// 钉 5：sel 路径（无 handle 容器）innerHTML 嵌套 id 同 turn 可见性——k121b 挂账收口验证。
///
/// 背景：innerHTML setter 按**容器 proxy 是否持有 handle** 分派（part04 :17585）：
/// handle 路径经 `__zw_set_inner_html_handle` 物化（钉 4 面，k127.1 已修）；
/// sel 路径（detached/未 bind 容器，如 `document.createElement('div')`）走
/// `__zw_set_inner_html(sel,…)` 队列形——不物化，深层 id 同 turn 可见性全押
/// `_ihAdded` 解析本地视图＋pending 兜底链（byId 索引臂对 sel 路径未登记、
/// pending 子树扫臂 k127.1 已接 `_zwPendingNodeInDoc` 爬升门）。
/// 历史：k121b 挂账（part206 FIXME）记 qS 嵌套产物回落门 miss（R145/R5331
/// 槽锚爬升不含内层产物，zz-k120-sel-probe 实证）——刀127.2 收口＝查询侧
/// `_zwPendingDeepFind` 深层递归扫（part06 模块级 helper；qS R51c `#id` 臂、
/// R145 纯 tag 臂索引 miss 后兜底＋QSA R161 tag 臂合并，`_zwPendingNodeInDoc`
/// 门＋墓碑跳过与 gEBI findPendingId 子树扫臂同语义）。仍挂账：后代复合形
/// `querySelector('A B')` 无 pending 回落臂（R3902b 预门要 `[`）。
/// https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#dom-innerhtml
/// https://dom.spec.whatwg.org/#ref-for-dom-getelementbyid（in-tree 语义）
#[test]
fn gebi_sih_selpath_deep_id_k127() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};

    let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://zero.test/k127selpath".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__probe0 = 'setup-ok';\
             try {(function () {\
             var sel1 = document.createElement('div');\
             sel1.innerHTML = '<div id=\"k127spw\"><form id=\"k127spfr\"><input name=\"a\" value=\"b\"></form></div>';\
             globalThis.__t0 = String(document.getElementById('k127spfr') === null);\
             document.body.appendChild(sel1);\
             globalThis.__s1 = String(document.getElementById('k127spfr') !== null);\
             globalThis.__s2 = String(document.getElementById('k127spw') !== null);\
             globalThis.__s3 = String(document.querySelector('form') !== null);\
             globalThis.__s4 = String(document.querySelector('#k127spw form') !== null);\
             globalThis.__s5 = String(document.querySelectorAll('form').length >= 1);\
             })(); } catch (fatalK127) {\
               globalThis.__fatal = 'FATAL:' + (fatalK127 && fatalK127.message) + ':' + String(fatalK127 && fatalK127.stack).slice(0, 200);\
             }\
             globalThis.__tail = 'end-reached';",
        )
        .unwrap();

    assert_eq!(
        sandbox.execute("globalThis.__probe0").unwrap().value,
        "setup-ok",
        "环境自检：globalThis 跨 execute 写读通（undefined＝持久化/上下文面问题）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__tail").unwrap().value,
        "end-reached",
        "脚本尾可达（undefined＝脚本中途终止且无 JS 可见异常）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__fatal || 'none'").unwrap().value,
        "none",
        "钉面脚本运行时异常网（先修此再判钉语义）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__t0").unwrap().value,
        "true",
        "(t) append 前 detached 容器深层 id 不可见（R125 in-tree 门，钉 4 (d) 同款）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__s1").unwrap().value,
        "true",
        "(a) sel 路径容器挂载后深层 id 同 turn gEBI 查得（k121b 挂账核心面）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__s2").unwrap().value,
        "true",
        "(b) sel 路径中层嵌套 id 同 turn gEBI 查得"
    );
    assert_eq!(
        sandbox.execute("globalThis.__s3").unwrap().value,
        "true",
        "(c) sel 路径嵌套产物 querySelector 查得（k121b 原挂账回落门）"
    );
    // (d) 复合后代形 querySelector('#k127spw form') 维持挂账：qS pending 回落链
    // 只接 #id/纯 tag/含 [ 单 compound 三形态，后代复合（'A B'）无臂（R3902b
    // 预门要 '['）——不钉未承诺行为，收口时补臂改钉。
    assert_eq!(
        sandbox.execute("globalThis.__s5").unwrap().value,
        "true",
        "(e) sel 路径嵌套产物 querySelectorAll 计得（k120 钉维持形态）"
    );
}
