// wptfyi-css 刀 k383⑮ 常驻钉测（2026-12-16）：getComputedStyle grid-template-*
// subgrid 声明值 resolved 通道的正交书写模式物理轴映射（css-grid-2 §grid-lines
// 列沿块轴/行沿行内轴随书写模式；css-writing-modes-3 §orthogonal-flows 双方块
// 流方向不同 ⇒ 本/父轴互换；css-grid-2 #subgrids 线号与放置按 subgrid 自身书写
// 模式）。映射后 lanes 轴判定与 span 读取同步换父网格放置轴（css-grid-1
// §grid-item-placement 放置恒指父网格轴）。
// 证据：.acceptance/wptfyi-css/k38315（row/column auto-fill-006 两页 21F 全翻 P，
// recon 五硬门全绿）。
// https://drafts.csswg.org/css-grid-2/#subgrids

#[test]
fn test_k38315_orthosubgrid_physical_axis_pins() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    crate::js_dom_bridge::publish_mut_applied_cursor(0);
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <div id=\"p1\" style=\"display:grid-lanes;grid-template-rows:20px 20px 20px 20px 20px 20px\">\
         <div id=\"o1\" style=\"display:grid;writing-mode:vertical-lr;grid-row:2 / span 4;grid-template-columns:subgrid [] [] repeat(auto-fill, [x]) [] [x]\"></div>\
         <div id=\"c1\" style=\"display:grid;grid-row:2 / span 4;grid-template-columns:subgrid [] [] repeat(auto-fill, [x]) [] [x]\"></div>\
         <div id=\"o4\" style=\"display:grid;writing-mode:vertical-lr;grid-row:2 / span 4;grid-template-rows:subgrid [] [] repeat(auto-fill, [x]) [] [x]\"></div>\
         </div>\
         <div id=\"p3\" style=\"display:grid-lanes;grid-template-columns:20px 20px 20px 20px 20px 20px\">\
         <div id=\"o3\" style=\"display:grid;writing-mode:vertical-lr;grid-column:2 / span 4;grid-template-rows:subgrid [x] [x] repeat(auto-fill, [x]) [] []\"></div>\
         </div>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    crate::js_dom_bridge::set_pending_layout_viewport(800, 600);
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    let gcs = |sandbox: &mut V8Sandbox, id: &str, prop: &str| -> String {
        sandbox
            .execute(&format!(
                "getComputedStyle(document.querySelector('#{id}')).getPropertyValue('{prop}')"
            ))
            .unwrap()
            .value
    };

    // 正交互换：子 vertical-lr 查 columns → 映射父 rows lanes 轴；span 取父
    // 轴放置 grid-row span 4（展开算术：fixed 4 组＋auto-fill 补 1＝span+1
    // ＝5 组，css-grid-2 §7.2.3.2 span 已足回落 0 之反例形）。
    assert_eq!(
        gcs(&mut sandbox, "o1", "grid-template-columns"),
        "subgrid [] [] [x] [] [x]",
        "正交子查 columns 映射父 rows lanes 轴展开"
    );
    // 平行控制：无 writing-mode 走 k380 轴名直配 → 父 columns 无 template → none。
    assert_eq!(
        gcs(&mut sandbox, "c1", "grid-template-columns"),
        "none",
        "平行轴直配 lanes 判定不漂移（控制臂）"
    );
    // 正交 column 变体：子 vertical-lr 查 rows → 映射父 columns lanes 轴；
    // span 取 grid-column span 4（column-006 t14 形）。
    assert_eq!(
        gcs(&mut sandbox, "o3", "grid-template-rows"),
        "subgrid [x] [x] [x] [] []",
        "正交子查 rows 映射父 columns lanes 轴展开"
    );
    // 正交映射轴 standalone：映射到父未声明轴 → none（⑮ 映射后 none 臂）。
    assert_eq!(
        gcs(&mut sandbox, "o4", "grid-template-rows"),
        "none",
        "正交映射 standalone 轴 none"
    );
}
