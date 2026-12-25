// wptfyi-css 刀 k187 常驻钉测（2026-11-30）：calc-size transition 端点捕获
// 四件修复（wpt.fyi css-values calc-size-width/height-interpolation 双页
// transition lanes 139-144F 域）——
// ① W1a definite calc-size 形（sum 无 `size` 词元）声明原文承载槽（apply 侧
//    单测在 style-system；此处钉端到端：槽捕获 → before-change 端点保持
//    calc-size 形 → 入 k186 折叠域连续 lerp，页锚 height [auto]→
//    [calc-size(any,50px)] 80 案恒终值红根）；
// ② W1b fit-content 基同基承接（共享 parse_length 把 width/height 裸
//    `fit-content` 映射 MaxContent——R1018 layout trigger 等价、声明关键字在
//    ComputedStyle 层不可恢复，同值同过渡；页锚 [fit-content]→
//    [calc-size(fit-content,size*2)] 连续 16 CT 案）；
// ③ W2 裸 % 端点父轴 auto（含块轴不定）动画期解析 0px（Chrome crbug
//    40339056 页锚；definite 父轴维持 parent-used 换算零漂移）；
// ④ W3 width/height allow-discrete 离散条目入 pair 域（翻转交消费端
//    [`fold_sizing_pair_px`] ③ 端点解析；min/max 维持 k184 出域）；
// ⑤ W4 1e-9 epsilon 折断先于 half-down 取整（bezier 外推 eased 噪声把
//    22.5 抬成 22.500000000000007 → 半界翻转 23px；createEasing b=(8y-1)/6
//    链精确 double 复现钉）。
// https://drafts.csswg.org/css-values-5/#calc-size
// https://drafts.csswg.org/css-transitions-2/#transition-behavior-property
// （include! 共享模块作用域：compute_document_styles/fold_sizing_pair_px/
//   find_by_selector 由 part193 use 块提供，不重复导入。）

// height 主题 fixture 同 part198（.p 300px 供 stretch 基 600px 端点、auto
// 变体去 .p 高度；#t 内容块 100px）。
const K187_PAGE300: &str = "<html><head><style>.p{height:300px}</style></head>\
<body><div class=p><div id=t><i style=\"display:block;height:100px\"></i></div></div></body></html>";

#[test]
fn test_k187_definite_calc_size_slot_end_to_end() {
    // W1a：definite calc-size 声明 → 槽原文捕获 → transition 端点保持
    // calc-size 形入域连续（旧形塌 plain "50px" → 裸 kw⊕plain 出域拒登记
    // ＝恒终值）。P1 页锚：auto(100px)⊕any(50px) lerp 0.75 = 62.5 → 62px。
    use crate::js_dom_bridge::transition_registry::{
        clear_all, query_sizing_interp_pair_for_sel, register_from_style_change, World,
    };
    use zero_css_parser::values::TimingFunctionValue;
    let html = "<html><head><style>#t{height:calc-size(any,50px)}</style></head>\
<body><div id=\"t\"><i style=\"display:block;height:100px\"></i></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let nid = crate::find_by_selector(&doc, "#t").expect("目标元素在树");
    let mut new = styles.get(&nid).cloned().expect("现态样式在");
    // 槽捕获在先（apply 侧契约，style-system 单测同钉）。
    assert!(
        new.calc_size_slots.as_ref().is_some_and(|s| s.height.is_some()),
        "definite calc-size 形槽原文捕获（k187 W1a）"
    );
    let prev = zero_style_system::ComputedStyle::default();
    new.transition_property = vec!["height".to_string()];
    new.transition_duration = vec![100.0];
    new.transition_delay = vec![-50.0];
    new.transition_timing_function = vec![TimingFunctionValue::Linear];
    clear_all();
    register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
    let pair = query_sizing_interp_pair_for_sel("#t", "height");
    let (from, to, eased, _) = pair.expect("calc-size 形端点入 pair 域（k187 W1a）");
    assert_eq!(from, "auto", "before-change 端点裸 kw 捕获");
    let fold = |e: f64| {
        fold_sizing_pair_px(&doc, nid, &styles, "height", &from, &to, e, None)
    };
    assert_eq!(fold(0.0).as_deref(), Some("100px"), "连续 lerp at 0 = from used px");
    assert_eq!(fold(0.75).as_deref(), Some("62.5px"), "P1 页锚 lerp(100,50,.75)=62.5（3bb155512 后亚像素保留）");
    assert_eq!(fold(1.0).as_deref(), Some("50px"), "连续 lerp at 1 = to px");
    assert!((eased - 0.5).abs() < 1.0, "eased 中程捕获（delay -50s/duration 100s）");
    clear_all();
}

#[test]
fn test_k187_fit_content_same_basis_continuous() {
    // W1b：R1018 塌缩下 max-content 端点与 fit-content 基为同一 computed 值
    // ——同基判定承接连续（P3 页锚 lerp(100, 200, 0.75) = 175px）；异基对
    // （min-content⊕fit-content 基）不落承接臂（KEYWORD_PAIRS no-interp
    // 保持离散）。
    let (doc, styles) = compute_document_styles(K187_PAGE300);
    let nid = crate::find_by_selector(&doc, "#t").expect("目标元素在树");
    assert_eq!(
        fold_sizing_pair_px(
            &doc,
            nid,
            &styles,
            "height",
            "fit-content",
            "calc-size(fit-content, size * 2)",
            0.75,
            None
        )
        .as_deref(),
        Some("175px"),
        "fit-content⊕同基连续（P3 页锚）"
    );
    // 判据直钉（k187 承接臂 + 对称 + 异基负臂）。
    use crate::js_dom_bridge::computed_style_cache::sizing_pair_interp_continuous;
    assert!(sizing_pair_interp_continuous(
        "fit-content",
        "calc-size(fit-content, size * 2)"
    ));
    assert!(sizing_pair_interp_continuous(
        "calc-size(fit-content, size * 2)",
        "fit-content"
    ));
    assert!(!sizing_pair_interp_continuous(
        "min-content",
        "calc-size(fit-content, size * 2)"
    ));
}

#[test]
fn test_k187_bare_pct_auto_parent_zero() {
    // W2：裸 % 端点父轴 auto（块轴不定）动画期解析 0px（crbug 40339056
    // 页锚：height [calc-size(auto,size*2)]→[50%] 期望 250/50/0px）；definite
    // 父轴维持 parent-used 换算（lerp(200, 100, 0.75) = 125px）零漂移。
    let page_auto = "<html><body><div class=\"p\"><div id=\"t\">\
<i style=\"display:block;height:100px\"></i></div></div></body></html>";
    let (doc, styles) = compute_document_styles(page_auto);
    let nid = crate::find_by_selector(&doc, "#t").expect("目标元素在树");
    let fold = |e: f64| {
        fold_sizing_pair_px(&doc, nid, &styles, "height", "calc-size(auto, size * 2)", "50%", e, None)
    };
    assert_eq!(fold(-0.25).as_deref(), Some("250px"), "auto 父轴外推 lerp(200,0,-.25)");
    assert_eq!(fold(0.75).as_deref(), Some("50px"), "auto 父轴 lerp(200,0,.75)");
    assert_eq!(fold(1.0).as_deref(), Some("0px"), "裸 % 端点 auto 父轴 0px（W2）");
    let (doc2, styles2) = compute_document_styles(K187_PAGE300);
    let nid2 = crate::find_by_selector(&doc2, "#t").expect("目标元素在树");
    assert_eq!(
        fold_sizing_pair_px(
            &doc2,
            nid2,
            &styles2,
            "height",
            "calc-size(auto, size * 2)",
            "50%",
            0.75,
            None
        )
        .as_deref(),
        Some("162.5px"),
        "definite 父轴 parent-used 换算零漂移（lerp(200, 150, .75)＝162.5）"
    );
}

#[test]
fn test_k187_discrete_width_height_pair_domain() {
    // W3：width/height AD 离散条目入 pair 域（P5 页锚形
    // [calc-size(auto,size)]→[calc-size(50%,size)]，注册期 % 基不定判离散），
    // 翻转交消费端 fold ③ 端点解析；min-width 维持 k184 出域（符号串化塌缩
    // 防线）。
    use crate::js_dom_bridge::transition_registry::{
        clear_all, query_sizing_interp_pair_for_sel, register_from_style_change, World,
    };
    use zero_css_parser::values::TimingFunctionValue;
    use zero_dom::parse_html;
    let html = r#"<html><body><div id="t"></div></body></html>"#;
    let doc = parse_html(html);
    let nid = crate::find_by_selector(&doc, "#t").expect("target");
    let mk = |prop: &str, field: fn(&mut Box<zero_style_system::property::CalcSizeSlots>)| {
        let mut prev = zero_style_system::ComputedStyle::default();
        let mut new = prev.clone();
        field(new.calc_size_slots.get_or_insert_with(Box::default));
        new.transition_property = vec![prop.to_string()];
        new.transition_behavior = vec!["allow-discrete".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        new.transition_timing_function = vec![TimingFunctionValue::Linear];
        (prev, new)
    };
    // height AD 离散条目 → pair 域（k187 W3）。
    clear_all();
    let set_height = |s: &mut Box<zero_style_system::property::CalcSizeSlots>| {
        s.height = Some("calc-size(50%, size)".into());
    };
    let (prev, new) = mk("height", set_height);
    register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
    let pair = query_sizing_interp_pair_for_sel("#t", "height");
    assert!(
        matches!(pair, Some((_, ref t, _, _)) if t == "calc-size(50%, size)"),
        "width/height AD 离散条目入 pair 域（k187 W3），got {pair:?}"
    );
    // min-width 同形维持出域（k184 符号串化塌缩防线不动）。
    clear_all();
    let set_min = |s: &mut Box<zero_style_system::property::CalcSizeSlots>| {
        s.min_width = Some("calc-size(50%, size)".into());
    };
    let (prev, new) = mk("min-width", set_min);
    register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
    assert!(
        query_sizing_interp_pair_for_sel("#t", "min-width").is_none(),
        "min/max AD 离散条目出 pair 域保持（k184）"
    );
    clear_all();
}

#[test]
fn test_k187_half_down_epsilon_fold() {
    // W4：bezier 外推 eased 噪声折断先于 half-down——createEasing b=(8y-1)/6
    // 链 at=-0.05 的精确 double eased = -0.04999999999999999，lerp(50, 600,
    // eased) = 22.500000000000007：旧序（raw half-down）半界翻转 23px，新序
    // （1e-9 折断 → x.5 → half-down）22px（P6 页锚 22.5px→22）。精确 -0.05
    // 臂同形基锚（half-down x.5 → x）。
    let (doc, styles) = compute_document_styles(K187_PAGE300);
    let nid = crate::find_by_selector(&doc, "#t").expect("目标元素在树");
    let fold = |e: f64| {
        fold_sizing_pair_px(
            &doc,
            nid,
            &styles,
            "height",
            "calc-size(any, 50px)",
            "calc-size(stretch, size * 2)",
            e,
            None
        )
    };
    assert_eq!(fold(0.0).as_deref(), Some("50px"), "外推基锚 at 0");
    assert_eq!(
        fold(-0.04999999999999999).as_deref(),
        Some("22.5px"),
        "eased 噪声 22.500000000000007 量化归 22.5 格（1/64 格吸收噪声）"
    );
    assert_eq!(fold(-0.05).as_deref(), Some("22.5px"), "精确 x.5 亚像素格保留");
}
