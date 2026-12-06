// wptfyi-css 刀 k314 诊断钉测（2026-12-06）：calc-size-interpolation-expansion
// 页 transition 流复刻——定位登记/pair/fold/k314 串化断点。页面参数逐字：
// transition all 1.0s linear + transitionProperty + delay -0.75s。
// https://drafts.csswg.org/css-sizing-4/#interpolate-calc-size

// include! 共享模块作用域：compute_document_styles / fold_sizing_pair_for_selector
// 由 part195 等前序 include! 引入（本文件不含 use，随宿主模块作用域解析）。

#[test]
fn test_k314_diag_page_case1_transition_flow() {
    // 页 case1：height auto → calc-size(any, 0px)，t=0.75。
    let html = "<html><head><style>#parent{height:200px}</style></head>\
<body><div id=parent><div id=test></div></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let nid = crate::find_by_selector(&doc, "#test").expect("目标元素在树");
    let prev = styles.get(&nid).cloned().expect("start 态样式在");
    // start 态：height=auto（页面 e.style.height = 'auto' 后 computed）
    assert_eq!(
        format!("{:?}", prev.height),
        "Auto",
        "start 态 height=auto（页面 discard 读前态）"
    );
    // new 态：height=calc-size(any, 0px)（inline 写 end 后）——模拟 apply。
    let mut new = prev.clone();
    assert!(
        zero_style_system::property::apply::apply_property_value(&mut new, "height", "calc-size(any, 0px)"),
        "end 值 apply 受理"
    );
    // 页面 transition 声明形（computed 字段直填——shim 等价）。
    use zero_css_parser::values::TimingFunctionValue;
    new.transition_property = vec!["height".to_string()];
    new.transition_duration = vec![1.0];
    new.transition_delay = vec![-0.75];
    new.transition_timing_function = vec![TimingFunctionValue::Linear];

    crate::js_dom_bridge::transition_registry::clear_all();
    let reg = crate::js_dom_bridge::transition_registry::register_from_style_change(
        crate::js_dom_bridge::transition_registry::World::Gen,
        "#test",
        &prev,
        &new,
        &doc,
        nid,
    );
    println!("K314-DIAG register={reg}");
    let pair = crate::js_dom_bridge::transition_registry::query_sizing_interp_pair_for_sel("#test", "height");
    println!("K314-DIAG pair={pair:?}");
    let (f, t, eased, u) = pair.expect("case1 对应入 pair 域（登记＋open interval）");
    assert_eq!(f, "auto");
    assert_eq!(t, "calc-size(any, 0px)");
    // k314 量子守卫域：登记与查询同读点，raw ε 抖动被首帧量子钳 0 →
    // progress＝-delay/duration 精确（css-transitions §starting-of-transitions）。
    assert!(
        (eased - 0.75).abs() < 5e-2,
        "eased=0.75（delay -0.75/dur 1.0，容差盖调度抖动）"
    );
    // fold 现状（k187 pin 同形）：auto⊕any 基连续 → px。
    let fold = fold_sizing_pair_px(&doc, nid, &styles, "height", &f, &t, eased, u.as_deref());
    println!("K314-DIAG fold={fold:?}");
    // k314 串化（刀后通道）：期望页 expected 串。
    let sym = crate::animation::calc_size_interp::interpolate_pair(&f, &t, eased);
    println!("K314-DIAG k314={sym:?}");
    assert_eq!(sym.as_deref(), Some("calc-size(auto, 0px + (0.25 * size))"));
    crate::js_dom_bridge::transition_registry::clear_all();
}

#[test]
fn test_k314_diag_page_case2_nested_flow() {
    // 页 case2：height 0px → calc-size(calc-size(min-content, size + 20px), 2 * size)
    //——嵌套基延迟形（k314 DEFER 臂主锚）。
    let end = "calc-size(calc-size(min-content, size + 20px), 2 * size)";
    let html = "<html><head><style>#parent{height:200px}</style></head>\
<body><div id=parent><div id=test></div></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let nid = crate::find_by_selector(&doc, "#test").expect("目标元素在树");
    // 页 case2 start=0px inline——prev/new 皆取 0px 态（镜像页 before-change）。
    let mut prev = styles.get(&nid).cloned().expect("start 态样式在");
    assert!(
        zero_style_system::property::apply::apply_property_value(&mut prev, "height", "0px"),
        "start 0px apply"
    );
    let mut new = prev.clone();
    assert!(
        zero_style_system::property::apply::apply_property_value(&mut new, "height", end),
        "end 值 apply 受理"
    );
    use zero_css_parser::values::TimingFunctionValue;
    new.transition_property = vec!["height".to_string()];
    new.transition_duration = vec![1.0];
    new.transition_delay = vec![-0.75];
    new.transition_timing_function = vec![TimingFunctionValue::Linear];

    crate::js_dom_bridge::transition_registry::clear_all();
    let reg = crate::js_dom_bridge::transition_registry::register_from_style_change(
        crate::js_dom_bridge::transition_registry::World::Gen,
        "#test",
        &prev,
        &new,
        &doc,
        nid,
    );
    // k314 登记门扩域后嵌套基对（k186 深嵌套离散形）规范连续 → 放行。
    assert!(reg, "case2 嵌套基对 k314 探针 Some → 登记放行");
    let pair = crate::js_dom_bridge::transition_registry::query_sizing_interp_pair_for_sel("#test", "height");
    let (f, t, eased, _u) = pair.expect("case2 入 pair 域（登记＋open interval）");
    assert_eq!(f, "0px");
    assert_eq!(t, end);
    assert!(
        (eased - 0.75).abs() < 5e-2,
        "eased=0.75（delay -0.75/dur 1.0，容差盖调度抖动）"
    );
    let fold = fold_sizing_pair_px(&doc, nid, &styles, "height", &f, &t, eased, None);
    println!("K314-DIAG2 fold={fold:?}");
    let sym = crate::animation::calc_size_interp::interpolate_pair("0px", end, 0.75);
    println!("K314-DIAG2 k314={sym:?}");
    assert_eq!(
        sym.as_deref(),
        Some("calc-size(calc-size(min-content, 20px + size), 0px + (1.5 * size))")
    );
    crate::js_dom_bridge::transition_registry::clear_all();
}

#[test]
fn test_k314_diag_inline_transition_field_expansion() {
    // K314-DIAG3：inline CSSOM 写序列字段终态（gen20 直呼 trace 定谳：活页
    // duration 由 style-attr→cascade 层 expand_transition 展开，CSSOM 写面无
    // transition 简写臂——缺口文档化钉）。
    let (doc, styles) = compute_document_styles(
        "<html><head><style>#parent{height:200px}</style></head>\
         <body><div id=parent><div id=test></div></div></body></html>",
    );
    let nid = crate::find_by_selector(&doc, "#test").expect("目标元素在树");
    let mut st = styles.get(&nid).cloned().expect("初始样式在");
    // 页 helper 写序逐字：transition 简写 → transitionProperty → transitionDelay。
    // FIXME(cssom-transition-shorthand): CSSOM 写面（apply_property_value）无
    // `transition` 简写臂（仅长手 transition-property/-duration/-delay/
    // -timing-function，apply.rs :3382/:3515/:3535）——活页简写展开在
    // style-attr→cascade 层（shorthand/transition.rs expand_transition），
    // 本钉按现缺口反向断言（gen20 直呼 trace 定谳 apply 返回 false）；补简写
    // 臂时本断言随之翻正。
    assert!(
        !zero_style_system::property::apply::apply_property_value(&mut st, "transition", "all 1.0s linear"),
        "transition 简写 CSSOM 写面未受理（缺口文档化，FIXME cssom-transition-shorthand）"
    );
    assert!(
        zero_style_system::property::apply::apply_property_value(&mut st, "transition-duration", "1.0s"),
        "transitionDuration 长手受理（活页 duration 来源＝cascade 展开，本钉以长手补齐）"
    );
    assert!(
        zero_style_system::property::apply::apply_property_value(&mut st, "transition-property", "height"),
        "transitionProperty 受理"
    );
    assert!(
        zero_style_system::property::apply::apply_property_value(&mut st, "transition-delay", "-0.75s"),
        "transitionDelay 受理"
    );
    println!(
        "K314-DIAG3 after-longhands prop={:?} dur={:?} del={:?} tf={:?}",
        st.transition_property, st.transition_duration, st.transition_delay, st.transition_timing_function
    );
    // 门判据：duration 非空且 >0（register duration<=0 早退防线上）。
    assert!(
        st.transition_duration.first().is_some_and(|d| *d > 0.0),
        "duration 非空正数（长手补齐）"
    );
    assert_eq!(st.transition_property.first().map(String::as_str), Some("height"));
    assert!(st.transition_delay.first().is_some_and(|d| *d < 0.0));
    crate::js_dom_bridge::transition_registry::clear_all();
}
