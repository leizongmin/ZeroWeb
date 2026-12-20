// wptfyi-css 刀 k183 常驻钉测（2026-11-30）：sizing composition-add 关键字
// 类型代数（css-values-5 §interpolate-size 合成面 × css-values-4 §8.5.6
// type(V0)≠type(V1) 离散翻转）——
// ① WAAPI lane：U 数值⊕auto 连续（W-T1 width-composition T1）、
//    U 数值⊕fit-content→auto 异型离散（W-T2 T2）、U=max-content⊕数值→auto
//    异型离散（W-T3 T3，U-kw+A-kw 异型→U 忽略 V=A 裸）；
// ② CSSA lane：U=fit-content⊕数值对连续（H-T1，预合成已含 U 透传）、
//    U=fit-content⊕min-content→200px 异型离散（H-T2）；
// ③ 防线：无 allow-keywords 页 kw 涉入组合对 fold None（离散拒收保持）、
//    u None 时改写恒等（k180/k182 插值页零漂移）。
// https://drafts.csswg.org/css-values-4/#type-checking
// https://drafts.csswg.org/css-values-5/#interpolate-size

use crate::js_dom_bridge::computed_style_cache::{compose_rewrite_pair, fold_sizing_pair_for_selector};
use crate::js_dom_bridge::cssa_registry;
use zero_css_parser::values::AnimationCompositionValue;

// 页面形（css-values calc-size/*-composition-animated.html 镜像）：.p 200×100
// 容器，#t 尺寸由静态声明给出，::before 撑出内容盒（fit-content/min-content
// 基＝页面 100×50 内容尺寸）。
const K183_PAGE_HEAD: &str = "<style>:root{interpolate-size:allow-keywords}.p{width:200px;height:100px}\
#t::before{display:block;content:\"\";width:100px;height:50px}</style>";

#[test]
fn test_k183_waapi_underlying_num_plus_auto_continuous() {
    // W-T1（width-composition t=0.25/0.5/0.75 underlying 100px）：U=100px ⊕
    // (100px→auto) ⇒ 预合成 from=200px、to=auto 经 rule4 合成
    // calc-size(auto, size + 100px)，同型 Length 对连续 lerp(200,300)。
    let html = format!(
        "<html><head>{K183_PAGE_HEAD}<style>.p > #t{{width:100px}}</style></head>\
<body><div class=p><div id=t></div></div></body></html>"
    );
    let (doc, styles) = compute_document_styles(&html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let style = styles.get(&nid).unwrap().clone();
    let id = js_anim_registry::register(
        None,
        Some("__k183w1"),
        r#"{"comp":"add","und":{"width":"100px"},"dur":100000,"easing":"linear","kf":[
            {"o":0,"p":{"width":"100px"}},{"o":1,"p":{"width":"auto"}}]}"#,
    );
    assert!(id > 0, "register 受理");
    let pin = |at_ms: &str| {
        js_anim_registry::seek(id, at_ms);
        let (f, t, eased, u) =
            js_anim_registry::query_sizing_interp_pair_for_handle("__k183w1", "width")
                .expect("u 在场对放行");
        assert_eq!(u.as_deref(), Some("100px"), "state u 留存");
        let (f2, t2, eased2, ue) = compose_rewrite_pair("width", &f, &t, eased, u.as_deref(), &style);
        fold_sizing_pair_px(&doc, nid, &styles, "width", &f2, &t2, eased2, ue.as_deref()).expect("合成形折叠受理")
    };
    assert_eq!(pin("25000"), "225px", "eased 0.25 lerp(200,300)");
    assert_eq!(pin("50000"), "250px", "中程 250px");
    assert_eq!(pin("75000"), "275px", "eased 0.75");
}

#[test]
fn test_k183_waapi_num_plus_fit_content_auto_discrete() {
    // W-T2（width-composition t=0.25/0.75）：U=100px ⊕ (fit-content→auto)
    // 异型对（Length vs KwFit/KwAuto）⇒ 离散翻转：t<0.5 取 V0 折叠
    // fit-content(100px)+U=200px；t≥0.5 取 V1 auto+U=300px。
    let html = format!(
        "<html><head>{K183_PAGE_HEAD}<style>.p > #t{{width:100px}}</style></head>\
<body><div class=p><div id=t><div style=\"width:100px;height:50px\"></div></div></div></body></html>"
    );
    let (doc, styles) = compute_document_styles(&html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let style = styles.get(&nid).unwrap().clone();
    let id = js_anim_registry::register(
        None,
        Some("__k183w2"),
        r#"{"comp":"add","und":{"width":"100px"},"dur":100000,"easing":"linear","kf":[
            {"o":0,"p":{"width":"fit-content"}},{"o":1,"p":{"width":"auto"}}]}"#,
    );
    assert!(id > 0, "register 受理");
    let pin = |at_ms: &str| {
        js_anim_registry::seek(id, at_ms);
        let (f, t, eased, u) =
            js_anim_registry::query_sizing_interp_pair_for_handle("__k183w2", "width")
                .expect("u 在场对放行");
        let (f2, t2, eased2, ue) = compose_rewrite_pair("width", &f, &t, eased, u.as_deref(), &style);
        fold_sizing_pair_px(&doc, nid, &styles, "width", &f2, &t2, eased2, ue.as_deref()).expect("折叠受理")
    };
    assert_eq!(pin("25000"), "200px", "t<0.5 取 V0 fit-content+100=200");
    assert_eq!(pin("50000"), "300px", "t=0.5 归 V1 侧");
    assert_eq!(pin("75000"), "300px", "t≥0.5 取 V1 auto+100=300");
}

#[test]
fn test_k183_waapi_kw_underlying_plus_num_to_auto_discrete() {
    // W-T3（width-composition t=0.25/0.75，页面注释 max-content underlying is
    // ignored）：U=max-content ⊕ (200px→auto) 异型 kw 对 ⇒ U 忽略、V=A 裸：
    // t<0.5 取 V0=300px（200+U 预合成）；t≥0.5 取 V1=auto 折叠 200px。
    let html = format!(
        "<html><head>{K183_PAGE_HEAD}<style>.p > #t{{width:max-content}}</style></head>\
<body><div class=p><div id=t></div></div></body></html>"
    );
    let (doc, styles) = compute_document_styles(&html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let style = styles.get(&nid).unwrap().clone();
    let id = js_anim_registry::register(
        None,
        Some("__k183w3"),
        r#"{"comp":"add","und":{"width":"100px"},"dur":100000,"easing":"linear","kf":[
            {"o":0,"p":{"width":"200px"}},{"o":1,"p":{"width":"auto"}}]}"#,
    );
    assert!(id > 0, "register 受理");
    let pin = |at_ms: &str| {
        js_anim_registry::seek(id, at_ms);
        let (f, t, eased, u) =
            js_anim_registry::query_sizing_interp_pair_for_handle("__k183w3", "width")
                .expect("u 在场对放行");
        let (f2, t2, eased2, ue) = compose_rewrite_pair("width", &f, &t, eased, u.as_deref(), &style);
        fold_sizing_pair_px(&doc, nid, &styles, "width", &f2, &t2, eased2, ue.as_deref()).expect("折叠受理")
    };
    assert_eq!(pin("25000"), "300px", "t<0.5 取 V0=300px");
    assert_eq!(pin("50000"), "200px", "t=0.5 归 V1 auto 折叠 200px");
    assert_eq!(pin("75000"), "200px", "t≥0.5 取 V1=200px");
}

// CSSA pin 公共装配：@keyframes 入 clock、#t style 补 animation-* 字段。
const K183_H1_KF: &str = "@keyframes k183h1{from{height:100px}to{height:200px}}";
const K183_H2_KF: &str = "@keyframes k183h2{from{height:min-content}to{height:200px}}";

fn k183_cssa_style(
    styles: &std::collections::HashMap<zero_dom::NodeId, zero_style_system::ComputedStyle>,
    nid: zero_dom::NodeId,
    kf_name: &str,
    delay: f64,
) -> zero_style_system::ComputedStyle {
    let mut st = styles.get(&nid).unwrap().clone();
    st.animation_name = vec![kf_name.to_string()];
    st.animation_duration = vec![100.0];
    st.animation_delay = vec![delay];
    st.animation_timing_function = vec![zero_css_parser::values::TimingFunctionValue::Linear];
    st.animation_fill_mode = vec![zero_css_parser::values::AnimationFillModeValue::Forwards];
    st.animation_composition = vec![AnimationCompositionValue::Add];
    st
}

#[test]
fn test_k183_cssa_num_pair_with_kw_underlying_continuous() {
    // H-T1：CSSA @keyframes 100px→200px @p=0.5，U=fit-content（级联保形）⇒
    // 双端可解析（预合成受理域）⇒ 透传 Length 对 lerp(150,250)=200px。
    let html = format!(
        "<html><head>{K183_PAGE_HEAD}<style>{K183_H1_KF}.p > #t{{height:fit-content;\
animation:k183h1 100s -50s linear forwards add}}</style></head>\
<body><div class=p><div id=t></div></div></body></html>"
    );
    cssa_registry::note_keyframes_literalized(&[k157_extract_keyframes(K183_H1_KF)]);
    let (doc, styles) = compute_document_styles(&html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let st = k183_cssa_style(&styles, nid, "k183h1", -50.0);
    let px = fold_sizing_pair_for_selector("#t", "height", &st, &html, 0, 0, Vec::new, false)
        .expect("H-T1 组合对折叠受理");
    assert_eq!(px, "200px", "预合成 lerp(150,250,0.5)");
}

#[test]
fn test_k183_cssa_kw_min_content_to_num_discrete() {
    // H-T2：U=fit-content ⊕ (min-content→200px) 异型对 ⇒ V0 裸 min-content
    // 离散翻转：t=0.4 折叠 min-content=50px；t=0.6 取 V1 fit-content+200=250px。
    let html = format!(
        "<html><head>{K183_PAGE_HEAD}<style>{K183_H2_KF}.p > #t{{height:fit-content;\
animation:k183h2 100s -40s linear forwards add}}</style></head>\
<body><div class=p><div id=t></div></div></body></html>"
    );
    cssa_registry::note_keyframes_literalized(&[k157_extract_keyframes(K183_H2_KF)]);
    let (doc, styles) = compute_document_styles(&html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let st = k183_cssa_style(&styles, nid, "k183h2", -40.0);
    let px = fold_sizing_pair_for_selector("#t", "height", &st, &html, 0, 0, Vec::new, false)
        .expect("H-T2 组合对折叠受理");
    assert_eq!(px, "50px", "t=0.4<0.5 取 V0 min-content 折叠 50px");
}

#[test]
fn test_k183_no_allow_keywords_rejects_kw_composite_pair() {
    // 防线（W-T3 形去 allow-keywords）：rule1 改写后 V1 留裸 auto 端点，kw
    // 涉入组合对出折叠域（css-values-4 §8.5.6 + interpolate-size 门；k182
    // 多列防线保持）。calc-size 承载改写形（W-T2/H-T*）不受此门限——合法
    // calc-size 值动画无需 allow-keywords。
    let html = "<html><head><style>.p{width:200px}.p > #t{width:max-content}</style></head>\
<body><div class=p><div id=t></div></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let style = styles.get(&nid).unwrap().clone();
    let id = js_anim_registry::register(
        None,
        Some("__k183g1"),
        r#"{"comp":"add","und":{"width":"100px"},"dur":100000,"easing":"linear","kf":[
            {"o":0,"p":{"width":"200px"}},{"o":1,"p":{"width":"auto"}}]}"#,
    );
    assert!(id > 0, "register 受理");
    js_anim_registry::seek(id, "75000");
    let (f, t, eased, u) =
        js_anim_registry::query_sizing_interp_pair_for_handle("__k183g1", "width")
            .expect("u 在场对放行");
    let (f2, t2, eased2, ue) = compose_rewrite_pair("width", &f, &t, eased, u.as_deref(), &style);
    assert_eq!(t2, "auto", "rule1 U 忽略 V=A 裸端点");
    assert!(!is_fold_pair_domain(&f2, &t2, &style), "无 allow-keywords 裸 kw 端点出域");
    assert!(
        fold_sizing_pair_px(&doc, nid, &styles, "width", &f2, &t2, eased2, ue.as_deref()).is_none(),
        "fold 拒收回落级联"
    );
}

#[test]
fn test_k183_no_allow_underlying_num_plus_auto_discrete_flip() {
    // css-sizing/animation/height-composition.html 实证语义（无 allow-keywords）：
    // U=100px ⊕ add[100px→auto] ⇒ V1 合成不受理 → underlying 忽略 → 裸 auto
    //（rule4 no-allow 形）；与 V0（预合成 Length）异型 ⇒ 离散翻转 eased 钳。
    // fold 层契约 = None（裸 kw 域门拒收）→ 回落 cssa tick 离散通道
    //（200px|auto 值证据由 css-sizing 电池臂承载）。修复前此形被
    // calc-size 合成连续 lerp(200,175)。
    let html = "<html><head><style>.p{height:200px}.p > #t{height:100px}\
#t::before{display:block;content:\"\";height:75px}</style></head>\
<body><div class=p><div id=t></div></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let style = styles.get(&nid).unwrap().clone();
    let id = js_anim_registry::register(
        None,
        Some("__k183g2"),
        r#"{"comp":"add","und":{"height":"100px"},"dur":100000,"easing":"linear","kf":[
            {"o":0,"p":{"height":"100px"}},{"o":1,"p":{"height":"auto"}}]}"#,
    );
    assert!(id > 0, "register 受理");
    js_anim_registry::seek(id, "75000");
    let (f, t, eased, u) =
        js_anim_registry::query_sizing_interp_pair_for_handle("__k183g2", "height")
            .expect("u 在场对放行");
    assert_eq!(t, "auto", "端点原样注册");
    let (f2, t2, eased2, ue) = compose_rewrite_pair("height", &f, &t, eased, u.as_deref(), &style);
    assert_eq!(t2, "auto", "rule4 no-allow：合成不受理 V=A 裸");
    assert!((eased2 - 1.0).abs() < 1e-9, "异型对离散钳到 V1 侧");
    assert!(
        fold_sizing_pair_px(&doc, nid, &styles, "height", &f2, &t2, eased2, ue.as_deref()).is_none(),
        "裸 kw 对无 allow-keywords 出域（回落 tick 离散）"
    );
}

#[test]
fn test_k183_rewrite_passthrough_without_underlying() {
    // 防线：u=None（k180/k182 插值页无合成面）⇒ compose_rewrite_pair 恒等
    // 透传（eased 原样、端点零漂移）。
    let (doc, styles) = compute_document_styles("<html><body><div id=t></div></body></html>");
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let style = styles.get(&nid).unwrap().clone();
    let (f, t, e, _) = compose_rewrite_pair("width", "100px", "200px", 0.37, None, &style);
    assert_eq!(
        (f.as_str(), t.as_str(), (e * 1000.0).round() / 1000.0),
        ("100px", "200px", 0.37)
    );
    let (f, t, e, _) =
        compose_rewrite_pair("width", "calc-size(min-content, size)", "auto", 1.25, None, &style);
    assert_eq!(f, "calc-size(min-content, size)");
    assert_eq!(t, "auto");
    assert!((e - 1.25).abs() < 1e-9, "超程 eased 透传");
}
