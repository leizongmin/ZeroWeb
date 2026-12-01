// k229（CSSOM View §update the style and layout steps）钉测：class 属性族同 turn
// 几何读现算——classList.add 经 shim `_classListProxy.write` → `__zw_set_attr(sel,
// 'class', v)` 收敛为 SetAttr class 入 DomMutation 队列（通道探针 k229-chan-probe
// 实证：runner getElementById 返回 shim proxy，native 世界不经手），s423 pending
// 视图门原只认 inline style 族 → class 变更同 turn rect 读落渲染后快照＝写前值
//（css-sizing stretch block-height-011 cases 1-4 expected 50 got 100 根因）。
// 本刀撤门族别限制（窗口非空即现算）——视图重放走与 drain 同一权威 applier
// （bug 同源）＋D2 无门臂全族重放生产先例。v2 补 LRS 排除臂（电池仲裁实证
// auto-005/008 确定性翻正）：view 内 content-visibility:hidden 目标回落快照臂
// （快照＝上个渲染布局＝last remembered size 语义，s437 img 排除同形）。五钉：
// ①无 pending → 快照快路径零扰动；②classList.add 同 turn offsetHeight 读现算
// 真值（.cb 得 border → margin 计入：100 − 25 − 25 = 50）；③结构窗
// （createElement+append）同 turn 现算——重放后视图含新元素，读真值 50；
// ④class＋data-* 混合窗（checkLayout 页 script 序 verbatim）门开现算 50；
// ⑤cv:hidden 目标排除现算视图回落快照（LRS 语义 100 而非现算 0）。测试形制沿
// part115 s423 配方（applied 游标归零 + pending 视图 viewport 设定 + gBCR/id
// 通道直读；querySelector class 选择器在最小环境无宿主播种视图，不走）。
// https://drafts.csswg.org/cssom-view/#ref-for-update-the-style-and-layout
// 注意：include! 共享模块命名空间（part98 范式）——类型一律 inline 全路径，不写 use。

#[test]
fn k229_class_mutation_fresh_rect_e2e() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    // 全局游标归零（并行测试共享全局——本测试的 pending 判定依赖 applied=0 起点）。
    crate::js_dom_bridge::publish_mut_applied_cursor(0);

    // WPT block-height-011 case 1 verbatim（inline-block group＋简单父 CB；省略
    // span 包裹变体 cases 2-4——同一 border 算术域）＋.test 加 id（shim offset
    // 通道走 id 身份直读）。
    let html = "<html><head><style>\
.group { display: inline-block; vertical-align: top; }\
.group > .cb { width: 100px; height: 100px; margin: 25px; }\
.group.border > .cb { border: solid; }\
.group.outline > .cb { outline: solid; }\
.test { margin: 25px; height: stretch; background: cyan; }\
</style></head><body>\
<div class=\"group\" id=\"g\"><div class=\"cb\"><div class=\"test\" id=\"t\"></div></div></div>\
</body></html>";

    // 快照 = 「上次 render」真值：初始（无 border 类）布局生产同款填表。
    let stale_doc = zero_dom::parse_html(html);
    let (stale_styles, _) = compute_styles_for_doc(&stale_doc, "");
    let mut engine = zero_layout_engine::LayoutEngine::new(1280.0, 800.0);
    let layout = engine.compute(&stale_doc, &stale_styles);
    let cache = crate::hit_test::HitTestCache::from_document(&stale_doc, &layout.root, &stale_styles);
    let snapshot = crate::rect_bridge::new_layout_rect_snapshot();
    cache.fill_layout_rect_snapshot(&snapshot);
    crate::js_dom_bridge::set_pending_layout_viewport(1280, 800);

    let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(html.to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, Some(&snapshot));

    // 读高 helper：IIFE 包裹（裸 member 表达式在本 harness 曾现瞬态 null——共享树
    // 并发窗产物；IIFE 形经诊断跑实证稳定）。
    let read_h = |sandbox: &mut V8Sandbox| -> String {
        sandbox
            .execute(
                "(function(){ var el = document.getElementById('t'); \
                 return el ? String(el.offsetHeight) : 'NULL'; })()",
            )
            .unwrap()
            .value
    };

    // 钉①：无 pending → 门关 → 快照快路径（100＝写前态，s423 旧行为零扰动）。
    assert_eq!(read_h(&mut sandbox), "100", "无 pending 应走快照快路径（100）");

    // 钉②：classList.add（shim proxy → queue SetAttr class）→ 同 turn
    // offsetHeight 读现算真值（.cb 得 border → 非 view-zero 域，margin 计入：
    // 100 − 25 − 25 = 50；WPT 真形，drain 后探针已证全管线产出 50）。
    sandbox
        .execute("document.getElementById('g').classList.add('border')")
        .unwrap();
    assert_eq!(read_h(&mut sandbox), "50", "class 写后同 turn 读应现算（50）");
    // 同 pending 窗二读 O(1) 槽命中（值恒等）。
    assert_eq!(read_h(&mut sandbox), "50", "同 pending 窗二读应槽命中恒等（50）");

    // 钉③：结构性变更（createElement+appendChild → Create/Append 族）入 pending
    // 窗 → 门全开（族别限制撤除）→ 视图重放含新元素 → 同 turn 现算真值（50，
    // 与 drain 后真值等值——权威 applier bug 同源）。（textContent 形不可用：
    // shim 本地视图即刻抹子元素，#t 随之不可解析——DOM 语义非门行为。）
    sandbox
        .execute(
            "var d = document.createElement('div'); d.id = 'extra'; \
             document.getElementById('g').appendChild(d);",
        )
        .unwrap();
    assert_eq!(
        read_h(&mut sandbox),
        "50",
        "结构窗应同 turn 现算真值（50）"
    );
}

/// 钉④（checkLayout 真形）：check-layout-th 页 script 序恒为 `classList.add` →
/// `dataset.expectedHeight =` → 读——class＋data-* 混合窗必须保持门开（k229-arm-probe
/// 实证：纯 class 窗读链全 50 新鲜，data-* 入窗曾把门关死回快照 100——011 四案
/// runner 不翻的直接根因）。attr 族门放宽后混合窗现算 50。
#[test]
fn k229_class_data_attr_mixed_window_e2e() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    crate::js_dom_bridge::publish_mut_applied_cursor(0);

    let html = "<html><head><style>\
.group { display: inline-block; vertical-align: top; }\
.group > .cb { width: 100px; height: 100px; margin: 25px; }\
.group.border > .cb { border: solid; }\
.test { margin: 25px; height: stretch; background: cyan; }\
</style></head><body>\
<div class=\"group\" id=\"g\"><div class=\"cb\"><div class=\"test\" id=\"t\"></div></div></div>\
</body></html>";

    let stale_doc = zero_dom::parse_html(html);
    let (stale_styles, _) = compute_styles_for_doc(&stale_doc, "");
    let mut engine = zero_layout_engine::LayoutEngine::new(1280.0, 800.0);
    let layout = engine.compute(&stale_doc, &stale_styles);
    let cache = crate::hit_test::HitTestCache::from_document(&stale_doc, &layout.root, &stale_styles);
    let snapshot = crate::rect_bridge::new_layout_rect_snapshot();
    cache.fill_layout_rect_snapshot(&snapshot);
    crate::js_dom_bridge::set_pending_layout_viewport(1280, 800);

    let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(html.to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, Some(&snapshot));

    // checkLayout 页 script 序 verbatim（add → dataset 写 → 读）。
    sandbox
        .execute(
            "document.getElementById('g').classList.add('border'); \
             document.getElementById('t').dataset.expectedHeight = '50';",
        )
        .unwrap();
    let got = sandbox
        .execute(
            "(function(){ var el = document.getElementById('t'); \
             return el ? String(el.offsetHeight) : 'NULL'; })()",
        )
        .unwrap()
        .value;
    assert_eq!(got, "50", "class＋data-* 混合窗应保持门开同 turn 现算（50）");
}

/// 钉⑤（k229 v2 LRS 排除臂）：cv:hidden 目标在 pending 窗内不进现算视图——
/// skipped 元素规格几何＝last remembered size（上个渲染记录），视图 re-parse 无
/// 上渲染状态，回落快照臂（快照＝上个渲染布局＝LRS 语义；s437 img 排除同形）。
/// 判别：无规则时现算给 0（cv hidden 无 cis 兜底），有规则走快照 100（写前态）。
/// https://drafts.csswg.org/css-sizing-4/#last-remembered
#[test]
fn k229_cv_hidden_last_remembered_fallback_e2e() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    crate::js_dom_bridge::publish_mut_applied_cursor(0);

    let html = "<html><head><style>\
.group { display: inline-block; vertical-align: top; }\
.group > .cb { width: 100px; height: 100px; margin: 25px; }\
.group.cvh > .cb { content-visibility: hidden; }\
.test { margin: 25px; height: stretch; background: cyan; }\
</style></head><body>\
<div class=\"group\" id=\"g\"><div class=\"cb\"><div class=\"test\" id=\"t\"></div></div></div>\
</body></html>";

    let stale_doc = zero_dom::parse_html(html);
    let (stale_styles, _) = compute_styles_for_doc(&stale_doc, "");
    let mut engine = zero_layout_engine::LayoutEngine::new(1280.0, 800.0);
    let layout = engine.compute(&stale_doc, &stale_styles);
    let cache = crate::hit_test::HitTestCache::from_document(&stale_doc, &layout.root, &stale_styles);
    let snapshot = crate::rect_bridge::new_layout_rect_snapshot();
    cache.fill_layout_rect_snapshot(&snapshot);
    crate::js_dom_bridge::set_pending_layout_viewport(1280, 800);

    let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(html.to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, Some(&snapshot));

    // class 写（attr 族）开 pending 窗 → 视图内 #t 所在 .cb cv:hidden → 排除臂
    // 回落快照 → 100（LRS 语义）而非现算 0。
    sandbox
        .execute("document.getElementById('g').classList.add('cvh')")
        .unwrap();
    let got = sandbox
        .execute(
            "(function(){ var el = document.getElementById('t'); \
             return el ? String(el.offsetHeight) : 'NULL'; })()",
        )
        .unwrap()
        .value;
    assert_eq!(
        got, "100",
        "cv:hidden 目标应排除现算视图回落快照（LRS 语义 100）"
    );
}
