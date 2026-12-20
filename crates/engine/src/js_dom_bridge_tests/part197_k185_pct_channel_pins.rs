// wptfyi-css 刀 k185 常驻钉测（2026-11-30）：sizing composition % 通道——
// ① min/max 声明形通道独立 lerp（cssom-1 min/max gCS=计算值；css-values-4
//    §type-checking 合成先于插值，px/% 通道各自插值）：端点为注册期预合成形
//    （compose_animation_value LP 臂已把 underlying 折入双端），u 不重加
//    （k183 H-T1 预合成双计同源教训）。页锚 min-width-composition
//    [10%]⊕[100px→20%] 五点（canonical % 先序）
//    calc(4% + 130px)/calc(10% + 100px)/calc(20% + 50px)/30%/calc(40% - 50px)；
// ② width/height used 域 u=Some % 对整值解析（组件分别折叠域外：% 基非线性
//    ＋u 组件化双计，solo got 150px vs 整值解析 75px 实证）——通道 lerp 出
//    插值声明形后整值布局折叠，= expected 元素 inline setProperty＋gCS 同链
//    同源；u=None % 对（插值页 js_anim lane）保持组件 px 折叠（纯 % 端点
//    整值解析线性，F2P 面）；
// ③ 防线：u=None 声明域回落、kw⊕% 对、纯数值对回落不变。
// https://drafts.csswg.org/css-values-4/#calc-notation
// https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-width-height
// （include! 共享模块作用域：compute_document_styles/find_by_selector/
//   fold_sizing_pair_px/serialize_sizing_symbolic_pair 均由 part186/193/196
//   use 块提供，不重复导入。）

/// css-sizing 组合页形（无 interpolate-size——% 臂不依赖 allow-keywords 的
/// 门序钉）：#t 静态 min-width 声明，取 ComputedStyle。
fn k185_style_no_allow() -> zero_style_system::ComputedStyle {
    let html = "<html><head><style>#t{min-width:100px}</style></head>\
<body><div id=t></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    styles.get(&nid).unwrap().clone()
}

#[test]
fn test_k185_pct_mixed_channel_declaration_lerp() {
    // 页锚五点：min-width [10%]⊕[100px→20%] 注册期预合成端点形。
    let style = k185_style_no_allow();
    let ser = |eased: f64, u: Option<&str>| {
        serialize_sizing_symbolic_pair(
            "min-width",
            "calc(100px + 10%)",
            "30%",
            eased,
            true,
            &style,
            u,
        )
    };
    assert_eq!(ser(-0.3, Some("10%")).as_deref(), Some("calc(4% + 130px)"), "外插通道独立");
    assert_eq!(ser(0.0, Some("10%")).as_deref(), Some("calc(10% + 100px)"), "at 0 = U⊕from");
    assert_eq!(ser(0.5, Some("10%")).as_deref(), Some("calc(20% + 50px)"), "中程双通道");
    assert_eq!(ser(1.0, Some("10%")).as_deref(), Some("30%"), "px 通道归零同单位归约");
    assert_eq!(ser(1.5, Some("10%")).as_deref(), Some("calc(40% - 50px)"), "声明形保留负 px 项");
    // 预合成对 u 不重加（双计防线）：u 变形输出恒等。
    assert_eq!(ser(1.0, Some("50%")).as_deref(), Some("30%"), "预合成 u 不重加");
    assert_eq!(ser(1.0, None).as_deref(), None, "u=None 声明域回落");
}

#[test]
fn test_k185_pct_channel_fallback_and_gates() {
    let style = k185_style_no_allow();
    let ser = |f: &str, t: &str, eased: f64, u: Option<&str>| {
        serialize_sizing_symbolic_pair("min-width", f, t, eased, true, &style, u)
    };
    // u=None % 对（插值页）→ 既有回落不变（u 门）。
    assert_eq!(ser("10%", "50%", 0.5, None), None, "插值页 % 对回落");
    // kw⊕% 对（u 在场）→ from 非 LP 解析拒 → 回落。
    assert_eq!(ser("min-content", "10%", 0.5, Some("10%")), None, "kw⊕% 对回落");
    // 纯数值对 u=None → Plain/Plain 臂 None（既有通道域）。
    assert_eq!(ser("100px", "200px", 0.5, None), None, "纯数值对回落");
    // 纯数值对 u=px（% 通道全零）→ 不入 % 臂 → Plain/Plain None（tick/override
    // 通道既有增益面保持原路）。
    assert_eq!(ser("100px", "200px", 0.5, Some("50px")), None, "px-only u 不劫持");
    // width/height 不入本核（resolved used px 域既有门）。
    assert_eq!(
        serialize_sizing_symbolic_pair("width", "100px", "20%", 0.5, true, &style, Some("10%")),
        None,
        "width 出域"
    );
}

#[test]
fn test_k185_pct_fold_used_px_channel() {
    // width used 域：.p 200px 含块 → 20%=40px、10%=20px。
    let html = "<html><head><style>.p{width:200px}</style></head>\
<body><div class=p><div id=t></div></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let fold = |from: &str, to: &str, eased: f64, u: Option<&str>| {
        fold_sizing_pair_px(&doc, nid, &styles, "width", from, to, eased, u)
    };
    // u=Some % 对 → 整值解析分支：通道 lerp 出插值声明形后整值布局折叠
    //（= expected 元素 inline setProperty＋gCS 同链同源）。.p 200px 含块：
    // 20%=40px、30%=60px、calc(130px + 4%)=138px。
    assert_eq!(fold("100px", "20%", 0.0, Some("10%")).as_deref(), Some("100px"), "整值 at 0 = from 折叠");
    assert_eq!(fold("100px", "20%", 1.0, Some("10%")).as_deref(), Some("40px"), "整值 at 1 = to 折叠");
    assert_eq!(
        fold("calc(100px + 10%)", "30%", -0.3, Some("10%")).as_deref(),
        Some("138px"),
        "预合成对页锚外插整值（130px + 4%×200）"
    );
    assert_eq!(
        fold("calc(100px + 10%)", "30%", 1.0, Some("nonsense-value")).as_deref(),
        Some("60px"),
        "u 形无关（预合成语义，at 1 = 30%×200）"
    );
    // u=None % 对（插值页 js_anim lane）→ px 折叠保持（纯 % 端点整值解析线性，
    // F2P 面零扰动）：20%=40px → lerp(100,40,0.5)=70。
    assert_eq!(fold("100px", "20%", 0.5, None).as_deref(), Some("70px"), "插值页 px 折叠保持");
    assert_eq!(fold("100px", "20%", 1.25, None).as_deref(), Some("25px"), "超程线性外插");
}

