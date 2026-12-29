// wptfyi-css 刀 k184 常驻钉测（2026-11-30）：min/max 尺寸符号插值串化——
// ① 静态承载槽 echo：min/max calc-size 非 definite 形 gCS 计算值保形
//    （cssom-1 min/max 非 resolved 特例，css-values-5 §8 承载槽）；
// ② 组合连续（allow-keywords）：同基 sym⊕sym `(Npx + size) * <1-e>` 项序、
//    sym⊕plain from 项序（`calc-size(fit-content, 100px + (0.5 * (100px + size)))`
//    max-width arm1 页锚）；
// ③ 离散翻转：异基符号对端点静态形，合成端 px 前置
//    `calc-size(max-content, 100px + size)`、裸 kw 原样；
// ④ 插值页（无 underlying）常量项序 `<M*e>px + size * <1-e>`；
// ⑤ 防线：纯数值对/无 allow-keywords 页回落既有通道（None）。
// https://drafts.csswg.org/css-values-5/#calc-size
// https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-width-height
// （include! 共享模块作用域：compute_document_styles/fold_sizing_pair_for_selector/
//   find_by_selector/k157_extract_keyframes 由 part186/193 use 块提供。）

// （cssa_registry/js_anim_registry/AnimationCompositionValue/
//   compute_document_styles/find_by_selector/k157_extract_keyframes/
//   ComputedStyle 均由 part186/193/195 use 块提供，不重复导入。）
use crate::js_dom_bridge::computed_style::serialize_computed_property;
use crate::js_dom_bridge::computed_style_cache::serialize_sizing_symbolic_pair;

// 页面形（interpolate-size-{max,min}-*-composition.html 镜像）：.p 200×100
// 容器，#t 静态尺寸声明，::before 撑出内容盒（fit-content 基＝100 宽/50 高）。
const K184_PAGE_HEAD: &str = "<style>:root{interpolate-size:allow-keywords}.p{width:200px;height:100px}\
#t::before{display:block;content:\"\";width:100px;height:50px}</style>";

#[test]
fn test_k184_static_calc_size_slot_echo() {
    // 静态 min/max calc-size 非 definite 形 → gCS 计算值 = 承载原文 echo
    //（写面捕获小写 trim 形；页期望串全小写零漂移）。
    let html = "<html><head><style>:root{interpolate-size:allow-keywords}\
#t{max-width:calc-size(FIT-CONTENT, 100px + size);\
min-height:calc-size(fit-content, (100px + size) * 0.5 + (200px + size) * 0.5)}</style></head>\
<body><div id=t></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let style = styles.get(&nid).unwrap().clone();
    assert_eq!(
        serialize_computed_property(&style, "max-width"),
        "calc-size(fit-content, 100px + size)",
        "max-width 承载原文 echo（小写归一）"
    );
    assert_eq!(
        serialize_computed_property(&style, "min-height"),
        "calc-size(fit-content, (100px + size) * 0.5 + (200px + size) * 0.5)",
        "min-height 多项 sum echo"
    );
    // 槽外属性零漂移：typed 槽串化保持（#t 未声明 min-width → initial auto）。
    assert_eq!(serialize_computed_property(&style, "min-width"), "auto");
}

/// WAAPI min/max 组合对公共装配：注册 → seek → 重写 → 符号串化。
fn k184_waapi_symbolic(
    handle: &str,
    prop: &str,
    und: &str,
    kf_from: &str,
    kf_to: &str,
    at_ms: &str,
    style: &zero_style_system::ComputedStyle,
    composed: bool,
) -> Option<String> {
    let spec = format!(
        r#"{{"comp":"add","und":{{{}}},"dur":100000,"easing":"linear","kf":[
            {{"o":0,"p":{{{}}}}},{{"o":1,"p":{{{}}}}}]}}"#,
        und, kf_from, kf_to
    );
    let id = js_anim_registry::register(None, Some(handle), &spec);
    assert!(id > 0, "register 受理");
    js_anim_registry::seek(id, at_ms);
    let (f, t, eased, u) = js_anim_registry::query_sizing_interp_pair_for_handle(handle, prop)
        .expect("u 在场对放行");
    assert_eq!(u.is_some(), composed, "合成面在场性");
    let (f, t, eased, u) = compose_rewrite_pair(prop, &f, &t, eased, u.as_deref(), style);
    serialize_sizing_symbolic_pair(prop, &f, &t, eased, composed, style, None)
}

#[test]
fn test_k184_composed_sym_plain_lerp_forms() {
    // max-width arm1 页锚（t=0.5）：U=100px ⊕ (100px→fit-content) ⇒ V0=200px
    // 预合成 Plain、V1=rule4 合成 Sym(fit,100) ⇒ `100px + (100px + size) * 0.5`。
    // 级联声明 = harness test_composition 的 underlying inline style 同构。
    let html = format!(
        "<html><head>{K184_PAGE_HEAD}<style>.p > #t{{width:100px;max-width:100px;\
min-width:100px}}</style></head>\
<body><div class=p><div id=t></div></div></body></html>"
    );
    let (doc, styles) = compute_document_styles(&html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let style = styles.get(&nid).unwrap().clone();
    let got = k184_waapi_symbolic(
        "__k184w1",
        "max-width",
        r#""max-width":"100px""#,
        r#""max-width":"100px""#,
        r#""max-width":"fit-content""#,
        "50000",
        &style,
        true,
    );
    assert_eq!(
        got.as_deref(),
        Some("calc-size(fit-content, 100px + (0.5 * (100px + size)))"),
        "plain⊕sym from 项序（max-width arm1 at 0.5 页锚）"
    );
    // min-width arm1 页锚（t=0.5）：U=100px ⊕ (max-content→100px) ⇒
    // V0=rule4 合成 Sym(max,100)、V1=200px 预合成 ⇒ `(0.5 * (100px + size)) + 100px`。
    let got = k184_waapi_symbolic(
        "__k184w2",
        "min-width",
        r#""min-width":"100px""#,
        r#""min-width":"max-content""#,
        r#""min-width":"100px""#,
        "50000",
        &style,
        true,
    );
    assert_eq!(
        got.as_deref(),
        Some("calc-size(max-content, (0.5 * (100px + size)) + 100px)"),
        "sym⊕plain from 项序（min-width arm1 at 0.5 页锚）"
    );
    // t=0.25/0.75 系数面（min-width arm1 at 0.25 页锚 ≈ `(0.75 * (100px + size)) + 50px`）。
    let got = k184_waapi_symbolic(
        "__k184w3",
        "min-width",
        r#""min-width":"100px""#,
        r#""min-width":"max-content""#,
        r#""min-width":"100px""#,
        "25000",
        &style,
        true,
    );
    assert_eq!(
        got.as_deref(),
        Some("calc-size(max-content, (0.75 * (100px + size)) + 50px)"),
        "eased 0.25 系数折叠"
    );
    let _ = (&doc, &nid);
}

#[test]
fn test_k184_discrete_flip_static_forms() {
    // max-width arm2 页锚：U=100px ⊕ (fit-content→max-content) 双 kw 异基 ⇒
    // 符号基离散：t<0.5 `fit-content`、t≥0.5 `max-content`。级联含各 arm
    // underlying（max-width:100px / min-width:max-content / max-height:fit-content）。
    let html = format!(
        "<html><head>{K184_PAGE_HEAD}<style>.p > #t{{width:100px;max-width:100px;\
min-width:max-content;max-height:fit-content}}</style></head>\
<body><div class=p><div id=t></div></div></body></html>"
    );
    let (doc, styles) = compute_document_styles(&html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let style = styles.get(&nid).unwrap().clone();
    let got = k184_waapi_symbolic(
        "__k184d1",
        "max-width",
        r#""max-width":"100px""#,
        r#""max-width":"fit-content""#,
        r#""max-width":"max-content""#,
        "25000",
        &style,
        true,
    );
    assert_eq!(
        got.as_deref(),
        Some("calc-size(fit-content, 100px + size)"),
        "t<0.5 取 V0 合成静态形（px 前置，arm2 页锚）"
    );
    let got = k184_waapi_symbolic(
        "__k184d2",
        "max-width",
        r#""max-width":"100px""#,
        r#""max-width":"fit-content""#,
        r#""max-width":"max-content""#,
        "75000",
        &style,
        true,
    );
    assert_eq!(
        got.as_deref(),
        Some("calc-size(max-content, 100px + size)"),
        "t≥0.5 取 V1 合成静态形（px 前置，arm2 页锚）"
    );
    // min-width arm3 页锚：U=max-content ⊕ (100px→min-content) ⇒ V0=rule3 合成
    // Sym(max,100)、V1=rule1 裸 min-content：t<0.5 px 前置合成静态形、t≥0.5 裸 kw。
    let got = k184_waapi_symbolic(
        "__k184d3",
        "min-width",
        r#""min-width":"max-content""#,
        r#""min-width":"100px""#,
        r#""min-width":"min-content""#,
        "25000",
        &style,
        true,
    );
    assert_eq!(
        got.as_deref(),
        Some("calc-size(max-content, 100px + size)"),
        "合成端 px 前置静态形（arm3 at<0.5 页锚）"
    );
    let got = k184_waapi_symbolic(
        "__k184d4",
        "min-width",
        r#""min-width":"max-content""#,
        r#""min-width":"100px""#,
        r#""min-width":"min-content""#,
        "75000",
        &style,
        true,
    );
    assert_eq!(got.as_deref(), Some("min-content"), "t≥0.5 裸 kw");
    // max-height arm2 页锚：U=fit-content ⊕ (min-content→200px) ⇒ V0 裸
    // min-content、V1 合成 Sym(fit,200)：t≥0.5 `calc-size(fit-content, 200px + size)`。
    let got = k184_waapi_symbolic(
        "__k184d5",
        "max-height",
        r#""max-height":"fit-content""#,
        r#""max-height":"min-content""#,
        r#""max-height":"200px""#,
        "75000",
        &style,
        true,
    );
    assert_eq!(
        got.as_deref(),
        Some("calc-size(fit-content, 200px + size)"),
        "V1 合成端 px 前置（max-height arm2 页锚）"
    );
    let _ = (&doc, &nid);
}

// CSSA pin：@keyframes + animation-* 字段（k183_cssa_style 同构，prop 形参化）。
fn k184_cssa_style(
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
fn test_k184_composed_sym_sym_same_basis_lerp() {
    // min-height arm1 页锚（t=0.25/0.75）：U=fit-content ⊕ (100px→200px) ⇒
    // rule3 双侧合成 Sym(fit,100)/Sym(fit,200) 同基连续
    // `(100px + size) * <1-e> + (200px + size) * <e>`。
    let kf = "@keyframes k184h1{from{min-height:100px}to{min-height:200px}}";
    let html = format!(
        "<html><head>{K184_PAGE_HEAD}<style>{kf}.p > #t{{min-height:fit-content;\
animation:k184h1 100s -25s linear forwards add}}</style></head>\
<body><div class=p><div id=t></div></div></body></html>"
    );
    cssa_registry::note_keyframes_literalized(&[k157_extract_keyframes(kf)]);
    let (doc, styles) = compute_document_styles(&html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let st = k184_cssa_style(&styles, nid, "k184h1", -25.0);
    let px = fold_sizing_pair_for_selector("#t", "min-height", &st, &html, 0, 0, Vec::new, false)
        .expect("同基符号对串化受理");
    assert_eq!(
        px,
        "calc-size(fit-content, (0.75 * (100px + size)) + (0.25 * (200px + size)))",
        "sym⊕sym 同基连续（min-height arm1 形，eased 0.25）"
    );
}

#[test]
fn test_k184_plain_interpolation_const_first_form() {
    // 插值页（无 underlying）形：bare kw ⊕ plain px 常量项序
    // `calc-size(kw, <M*e>px + size * <1-e>)`——interpolate-size-max-width-
    // interpolation 页锚 `calc-size(fit-content, 15px + (0.7 * size))`（eased 0.3）。
    let html = format!(
        "<html><head>{K184_PAGE_HEAD}<style>.p > #t{{width:100px}}</style></head>\
<body><div class=p><div id=t></div></div></body></html>"
    );
    let (doc, styles) = compute_document_styles(&html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let style = styles.get(&nid).unwrap().clone();
    // from fit-content to 50px @ eased 0.3：const=15px、size*0.7。
    let spec = r#"{"comp":"replace","dur":100000,"easing":"linear","kf":[
        {"o":0,"p":{"max-width":"fit-content"}},{"o":1,"p":{"max-width":"50px"}}]}"#;
    let id = js_anim_registry::register(None, Some("__k184p1"), spec);
    assert!(id > 0, "register 受理");
    js_anim_registry::seek(id, "30000");
    let (f, t, eased, u) = js_anim_registry::query_sizing_interp_pair_for_handle("__k184p1", "max-width")
        .expect("kw⊕LP 对放行");
    assert!(u.is_none(), "无合成面");
    let got = serialize_sizing_symbolic_pair("max-width", &f, &t, eased, false, &style, None);
    assert_eq!(
        got.as_deref(),
        Some("calc-size(fit-content, 15px + (0.7 * size))"),
        "插值页常量项序（eased 0.3 页锚）"
    );
    // 反向（neutral from 150px → fit-content）@ eased 0.5：const=75px、size*0.5。
    let spec = r#"{"comp":"replace","dur":100000,"easing":"linear","kf":[
        {"o":0,"p":{"max-width":"150px"}},{"o":1,"p":{"max-width":"fit-content"}}]}"#;
    let id = js_anim_registry::register(None, Some("__k184p2"), spec);
    assert!(id > 0, "register 受理");
    js_anim_registry::seek(id, "50000");
    let (f, t, eased, u) = js_anim_registry::query_sizing_interp_pair_for_handle("__k184p2", "max-width")
        .expect("LP⊕kw 对放行");
    let got = serialize_sizing_symbolic_pair("max-width", &f, &t, eased, false, &style, None);
    assert_eq!(
        got.as_deref(),
        Some("calc-size(fit-content, 75px + (0.5 * size))"),
        "plain⊕sym 插值页形（const=150*0.5）"
    );
    let _ = (&doc, &nid);
}

#[test]
fn test_k184_declines_fall_through() {
    // 防线①：纯数值对（css-sizing min/max 页域）→ None 回落 override 通道。
    // 防线②：无 allow-keywords 页（kw 涉入对）→ None（css-sizing 离散保持）。
    // 防线③：width/height 出域（k180/k183 折叠通道域）。
    let html_allow = format!(
        "<html><head>{K184_PAGE_HEAD}<style>.p > #t{{width:100px;min-width:100px}}</style></head>\
<body><div class=p><div id=t></div></div></body></html>"
    );
    let (doc, styles) = compute_document_styles(&html_allow);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let style = styles.get(&nid).unwrap().clone();
    assert_eq!(
        serialize_sizing_symbolic_pair("min-width", "100px", "200px", 0.5, true, &style, None),
        None,
        "纯数值对回落既有通道"
    );
    let html_no_allow = "<html><head><style>.p > #t{min-width:100px}</style></head>\
<body><div class=p><div id=t></div></div></body></html>";
    let (doc2, styles2) = compute_document_styles(html_no_allow);
    let nid2 = find_by_selector(&doc2, "#t").expect("目标元素在树");
    let style2 = styles2.get(&nid2).unwrap().clone();
    assert_eq!(
        serialize_sizing_symbolic_pair("min-width", "min-content", "200px", 0.5, true, &style2, None),
        None,
        "无 allow-keywords 出域"
    );
    assert_eq!(
        serialize_sizing_symbolic_pair("width", "fit-content", "200px", 0.5, true, &style, None),
        None,
        "width/height 出域（resolved used px 域）"
    );
    assert_eq!(
        serialize_sizing_symbolic_pair("min-width", "min-content", "10%", 0.5, true, &style, None),
        None,
        "% 端点出域（u=None 插值页既有通道；组合面 % 通道见 k185 part197）"
    );
    let _ = (&doc, &nid, &styles);
}

/// k184 插值页形钉（interpolate-size-min-width-interpolation.html 镜像，2026-11-30
/// 电池族 A/B/C/D 全谱）：replace 插值（无 underlying，composed=false）直呼串化。
#[test]
fn test_k184_interpolation_page_shapes() {
    let html = format!(
        "<html><head>{K184_PAGE_HEAD}<style>.p > #t{{width:100px;min-width:100px}}</style></head>\
<body><div class=p><div id=t></div></div></body></html>"
    );
    let (doc, styles) = compute_document_styles(&html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let style = styles.get(&nid).unwrap().clone();
    // 族 A：auto 基连续（css-values-4 calc-size basis 文法含 auto）——
    // `from [initial] to [20px]` at 0.3 → `calc-size(auto, 6px + (0.7 * size))`。
    assert_eq!(
        serialize_sizing_symbolic_pair("min-width", "auto", "20px", 0.3, false, &style, None).as_deref(),
        Some("calc-size(auto, 6px + (0.7 * size))"),
        "族 A：auto⊕plain 连续符号形（常量项序）"
    );
    // 族 A 外插臂 at -0.3：`calc-size(auto, -6px + (1.3 * size))`（系数不钳）。
    assert_eq!(
        serialize_sizing_symbolic_pair("min-width", "auto", "20px", -0.3, false, &style, None).as_deref(),
        Some("calc-size(auto, -6px + (1.3 * size))"),
        "族 A：外插负 at 系数直拼"
    );
    // 族 B：`from neutral(0px) to [stretch]` at -0.3 → `calc-size(stretch, 0px + size * -0.3)`。
    assert_eq!(
        serialize_sizing_symbolic_pair("min-width", "0px", "stretch", -0.3, false, &style, None).as_deref(),
        Some("calc-size(stretch, 0px + size * -0.3)"),
        "族 B：plain(0)⊕sym 至 neutral 页形"
    );
    // 族 C：`from [fit-content] to neutral(10px)` at 0.3 → `calc-size(fit-content, 3px + (0.7 * size))`。
    assert_eq!(
        serialize_sizing_symbolic_pair("min-width", "fit-content", "10px", 0.3, false, &style, None).as_deref(),
        Some("calc-size(fit-content, 3px + (0.7 * size))"),
        "族 C：sym⊕plain(10) 常量项序"
    );
    // 族 D：异基裸对离散翻转 at 0.3 → from 端点裸串（`from [auto] to [max-content]`）。
    assert_eq!(
        serialize_sizing_symbolic_pair("min-width", "auto", "max-content", 0.3, false, &style, None).as_deref(),
        Some("auto"),
        "族 D：异基裸对离散端点静态"
    );
    let _ = (&doc, &nid, &styles);
}

// ── 刀k305：裸 stretch 关键字计算值字面回显（css-sizing-3 §5.2）──
// min/max 四属性非 cssom-1 resolved 特例集，gCS 回计算值关键字形（Chrome 同形，
// interpolate-size-*-interpolation 页 no-interpolation 块 expected 侧锚）；
// width/height used 值域塌形保持（resolve_length Stretch→available/0 尺寸域）。
#[test]
fn test_k305_min_max_stretch_keyword_echo() {
    let html = "<html><head><style>:root{interpolate-size:allow-keywords}\
#mw{min-width:stretch}#mh{min-height:stretch}#xw{max-width:stretch}#xh{max-height:stretch}\
#w{width:stretch}#h{height:stretch}</style></head>\
<body><div id=mw></div><div id=mh></div><div id=xw></div><div id=xh></div>\
<div id=w></div><div id=h></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let echo = |sel: &str, prop: &str| -> String {
        let nid = find_by_selector(&doc, sel).expect("目标元素在树");
        serialize_computed_property(styles.get(&nid).unwrap(), prop)
    };
    // min/max 四属性：关键字形回显。
    assert_eq!(echo("#mw", "min-width"), "stretch", "min-width stretch 字面");
    assert_eq!(echo("#mh", "min-height"), "stretch", "min-height stretch 字面");
    assert_eq!(echo("#xw", "max-width"), "stretch", "max-width stretch 字面");
    assert_eq!(echo("#xh", "max-height"), "stretch", "max-height stretch 字面");
    // width/height：used 值域塌形保持（used 值解析域，非字面）。
    let w = echo("#w", "width");
    let h = echo("#h", "height");
    assert!(w.ends_with("px"), "width stretch used 形保持（got {w}）");
    assert!(h.ends_with("px") || h == "0px", "height stretch used 形保持（got {h}）");
    // 符号串化域端点解析消费端零漂移：k184 族 B 形保持。
    let nid = find_by_selector(&doc, "#mw").expect("目标元素在树");
    let style = styles.get(&nid).unwrap().clone();
    assert_eq!(
        serialize_sizing_symbolic_pair("min-width", "0px", "stretch", 0.3, false, &style, None).as_deref(),
        Some("calc-size(stretch, 0px + (0.3 * size))"),
        "族 B 消费端形零漂移"
    );
}
