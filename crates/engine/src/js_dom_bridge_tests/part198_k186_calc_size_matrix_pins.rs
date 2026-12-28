// wptfyi-css 刀 k186 常驻钉测（2026-11-30）：calc-size() 插值兼容矩阵（wpt.fyi
// css-values calc-size-width/height-interpolation 双页 723F 域全面整值化）——
// ① 替换式解析（css-values-5 §8.2：expr 以 size := basis 解析值求值，调整式
//    替换非叠加）：% 基、size*2/size/2 复合表达式（本地求值器）、嵌套基递归；
// ② 兼容矩阵（双页证据归纳）：kw⊕calc-size 无 interpolate-size 前置——同基/
//    any 连续、异基/definite 基离散 px 翻转 {t<0.5→from-px, t≥0.5→to-px}
//    （方向不对称：calc-size(px 基)→kw 连续、kw→calc-size(px 基) 与 % 基
//    双向离散）；calc⊕calc Any↔任意/Definite⊕Definite/同基连续、跨类离散；
//    嵌套基类别＝内层递归、深度>10 离散（csswg #10369）；plain⊕calc 连续；
// ③ inherit 端点父 used px 折叠（css-cascade-4 §inheritance）；
// ④ half-down 整数化输出＝静态 used-value 串通道同形（x.5 族根因修复）；
// ⑤ 防线：bare⊕bare/kw⊕plain(no-allow) None 保持、u_px 离散叠加语义、% 基
//    不定（含块轴 auto）fold None 回落静态恒终值；
// ⑥ transition 无 start 门控：fold 域离散对无 allow-discrete 拒登记（gCS 回
//    落静态终值）、有 allow-discrete 出 pair 域翻转交 echo、连续对登记维持。
// https://drafts.csswg.org/css-values-5/#calc-size
// （include! 共享模块作用域：compute_document_styles/fold_sizing_pair_px/
//   is_fold_pair_domain/find_by_selector/ComputedStyle 由 part193 use 块提供，
//   不重复导入。）

// height 主题 fixture：.p 200px 高含块；#t 高 min-content/max-content/fit-
// content/auto = 100px（子块 100px）、stretch = 200px（fill 父高）——
// 基值确定性（width 轴 min-content 折叠为 fill 域，非本钉主题）。
const K186_PAGE: &str = "<html><head><style>.p{height:200px}</style></head>\
<body><div class=p><div id=t><i style=\"display:block;height:100px\"></i></div></div></body></html>";

#[test]
fn test_k186_domain_gate_matrix() {
    // 域门扩臂（is_fold_pair_domain，plain 样式）：kw⊕calc-size 双向入域、
    // calc-size 全形入域、plain⊕calc 入域；bare⊕bare/kw⊕plain 保持出域。
    let plain = ComputedStyle::default();
    assert!(
        is_fold_pair_domain("min-content", "calc-size(80px, size)", &plain),
        "kw⊕calc-size definite 基入域"
    );
    assert!(
        is_fold_pair_domain("calc-size(auto, size)", "min-content", &plain),
        "calc-size⊕kw 对称入域"
    );
    assert!(
        is_fold_pair_domain("30%", "calc-size(40px, size)", &plain),
        "plain %⊕calc-size 入域"
    );
    assert!(
        is_fold_pair_domain(
            "calc-size(calc-size(stretch, size / 2), size)",
            "calc-size(stretch, size)",
            &plain
        ),
        "嵌套基入域（类别递归交 fold 矩阵）"
    );
    assert!(
        !is_fold_pair_domain("min-content", "max-content", &plain),
        "bare⊕bare 出域保持"
    );
    assert!(
        !is_fold_pair_domain("min-content", "100px", &plain),
        "kw⊕plain no-allow 出域保持（multicol P2F 防线）"
    );
}

#[test]
fn test_k186_kw_calc_size_matrix() {
    let (doc, styles) = compute_document_styles(K186_PAGE);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let fold = |from: &str, to: &str, eased: f64, u: Option<&str>| {
        fold_sizing_pair_px(&doc, nid, &styles, "height", from, to, eased, u)
    };
    // 同基连续：lerp(min-content 100, size+100px=200, 0.5) = 150px（无
    // interpolate-size:allow-keywords 前置）。
    assert_eq!(
        fold("min-content", "calc-size(min-content, size + 100px)", 0.5, None).as_deref(),
        Some("150px"),
        "kw⊕同基连续"
    );
    // any 基连续：lerp(100, 50, 0.5) = 75px。
    assert_eq!(
        fold("min-content", "calc-size(any, 50px)", 0.5, None).as_deref(),
        Some("75px"),
        "kw⊕any 基连续"
    );
    // definite 基离散翻转：t<0.5 → from-px 100px；t≥0.5（含边界）→ to-px 80px。
    assert_eq!(
        fold("min-content", "calc-size(80px, size)", 0.25, None).as_deref(),
        Some("100px"),
        "definite 基离散 from-px"
    );
    assert_eq!(
        fold("min-content", "calc-size(80px, size)", 0.5, None).as_deref(),
        Some("80px"),
        "definite 基离散边界 to-px"
    );
    // 异基离散：min-content⊕stretch → t≥0.5 → to-px（stretch 基折叠 200px）。
    assert_eq!(
        fold("min-content", "calc-size(stretch, size)", 0.75, None).as_deref(),
        Some("200px"),
        "异基离散 to-px"
    );
}

#[test]
fn test_k186_calc_calc_matrix() {
    let (doc, styles) = compute_document_styles(K186_PAGE);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let fold = |from: &str, to: &str, eased: f64, u: Option<&str>| {
        fold_sizing_pair_px(&doc, nid, &styles, "height", from, to, eased, u)
    };
    // Any⊕Any 连续：lerp(30, 90, 0.5) = 60px。
    assert_eq!(
        fold("calc-size(any, 30px)", "calc-size(any, 90px)", 0.5, None).as_deref(),
        Some("60px"),
        "Any⊕Any 连续"
    );
    // Definite⊕Definite 连续（% 基替换式解析 + 本地求值器）：lerp(100, 80,
    // 0.5) = 90px。
    assert_eq!(
        fold("calc-size(50%, size)", "calc-size(80px, size)", 0.5, None).as_deref(),
        Some("90px"),
        "% 基替换式解析 100px × definite 连续"
    );
    // 同基关键字连续：lerp(100, 120, 0.5) = 110px。
    assert_eq!(
        fold("calc-size(min-content, size)", "calc-size(min-content, size + 20px)", 0.5, None)
            .as_deref(),
        Some("110px"),
        "Kw⊕Kw 同基连续"
    );
    // 异基关键字离散：at(0.25) → from-px 100px。
    assert_eq!(
        fold("calc-size(min-content, size)", "calc-size(stretch, size)", 0.25, None).as_deref(),
        Some("100px"),
        "Kw⊕Kw 异基离散 from-px"
    );
    // 方向不对称（页尾双锚）：calc-size(px 基)→kw 连续——lerp(50, 100, 0.5) =
    // 75px（页锚 calc-size(50px,size)→min-content 期望 50/75/100）；反向
    // kw→calc-size(px 基) 离散（test_k186_kw_calc_size_matrix definite 钉）、
    // % 基双向离散（页锚 50%→min-content no_interpolation）。
    assert_eq!(
        fold("calc-size(50px, size)", "calc-size(min-content, size)", 0.5, None).as_deref(),
        Some("75px"),
        "px 基⊕Kw 连续（方向不对称）"
    );
    // 深嵌套离散（csswg #10369 展开深度上限 UA-defined，阈值 10；页锚 20 层
    // no_interpolation、3 层连续——上方嵌套钉即浅层连续臂）：>10 层嵌套基
    // → 离散翻转 {t<0.5→from 100px, t≥0.5→to 300px}。
    let mut deep = "auto".to_string();
    for _ in 0..12 {
        deep = format!("calc-size({}, size / 2 + size / 2)", deep);
    }
    assert_eq!(
        fold(&deep, "calc-size(auto, size * 3)", 0.25, None).as_deref(),
        Some("100px"),
        "深嵌套离散 from-px"
    );
    assert_eq!(
        fold(&deep, "calc-size(auto, size * 3)", 0.75, None).as_deref(),
        Some("300px"),
        "深嵌套离散 to-px"
    );
    // % 叶 cb 直算无中间取整（gen9 solo 152px 家族根因钉）：12.5%×300 = 37.5
    // 中间值不取整，×4 = 150px（自身 rect 叶路径 38×4=152 错形；S2b 静态
    // 承载槽同值页锚 calc-size(12.5%, size*4) 期望 150px）。
    let page300 = "<html><head><style>.p{height:300px}</style></head>\
<body><div class=p><div id=t><i style=\"display:block;height:100px\"></i></div></div></body></html>";
    let (doc300, styles300) = compute_document_styles(page300);
    let nid300 = find_by_selector(&doc300, "#t").expect("目标元素在树");
    assert_eq!(
        fold_sizing_pair_px(
            &doc300,
            nid300,
            &styles300,
            "height",
            "calc-size(calc-size(auto, size / 2), size * 2)",
            "calc-size(12.5%, size * 4)",
            1.0,
            None
        )
        .as_deref(),
        Some("150px"),
        "% 叶 cb 直算 150px（无中间取整）"
    );
    // 嵌套基类别递归＝内层类别（stretch）：内层 size/2=100px → 外层 100px；
    // 对侧 200px → 连续 lerp = 150px。
    assert_eq!(
        fold(
            "calc-size(calc-size(stretch, size / 2), size)",
            "calc-size(stretch, size)",
            0.5,
            None
        )
        .as_deref(),
        Some("150px"),
        "嵌套基类别递归连续"
    );
    // 复合表达式求值器（页锚形）：size*2 + 3% + 17px，size:=37px、3%×200=6px
    // → 74+6+17 = 97px；对侧 200px → lerp = 148.5px → half-down 148px。
    assert_eq!(
        fold("calc-size(37px, 200px)", "calc-size(37px, size * 2 + 3% + 17px)", 1.0, None)
            .as_deref(),
        Some("97px"),
        "复合表达式乘除求值（页锚形）"
    );
    assert_eq!(
        fold("calc-size(37px, 200px)", "calc-size(37px, size * 2 + 3% + 17px)", 0.75, None)
            .as_deref(),
        Some("122.75px"),
        "复合表达式端点 lerp（lerp(200,97,.75)=122.75——3bb155512 后亚像素保留）"
    );
}

#[test]
fn test_k186_plain_calc_and_inherit_arm() {
    let (doc, styles) = compute_document_styles(K186_PAGE);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let fold = |from: &str, to: &str, eased: f64, u: Option<&str>| {
        fold_sizing_pair_px(&doc, nid, &styles, "height", from, to, eased, u)
    };
    // plain % ⊕ calc-size definite：连续 lerp(60, 40, 0.5) = 50px。
    assert_eq!(
        fold("30%", "calc-size(40px, size)", 0.5, None).as_deref(),
        Some("50px"),
        "plain⊕calc 连续"
    );
    // inherit 端点父 used px：.p 200px 高 → lerp(200, 50, eased)。
    assert_eq!(
        fold("inherit", "50px", 0.0, None).as_deref(),
        Some("200px"),
        "inherit 端点 = 父 used px（at 0）"
    );
    assert_eq!(
        fold("inherit", "50px", 1.0, None).as_deref(),
        Some("50px"),
        "inherit 端点连续（at 1）"
    );
    assert_eq!(
        fold("inherit", "50px", 0.5, None).as_deref(),
        Some("125px"),
        "inherit 连续 lerp 中程"
    );
    // calc-size⊕inherit 对称入域连续：lerp(80, 200, 0.5) = 140px。
    assert_eq!(
        fold("calc-size(80px, size)", "inherit", 0.5, None).as_deref(),
        Some("140px"),
        "calc-size⊕inherit 连续"
    );
}

#[test]
fn test_k186_half_down_and_discrete_u_stacking() {
    let (doc, styles) = compute_document_styles(K186_PAGE);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let fold = |from: &str, to: &str, eased: f64, u: Option<&str>| {
        fold_sizing_pair_px(&doc, nid, &styles, "height", from, to, eased, u)
    };
    // 亚像素保留（f32 布局噪声免疫量化）：5px→25% 中程 = calc(2.5px +
    // 12.5%) = 2.5 + 25 = 27.5 → "27.5px"（3bb155512 后 LayoutUnit 量化形，
    // x.5 精确格保留；0.125/2.5 二进制精确形防布局 f32 噪声翻面）。
    assert_eq!(
        fold("5px", "25%", 0.5, None).as_deref(),
        Some("27.5px"),
        "% 通道亚像素保留"
    );
    // 离散 u_px 叠加：U=100px ⊕ min-content→80px definite 基离散 at(0.25)
    // → 100px + from-px 100px = 200px（k183 组合离散 U⊕端点值语义）。
    assert_eq!(
        fold("min-content", "calc-size(80px, size)", 0.25, Some("100px")).as_deref(),
        Some("200px"),
        "离散 u_px 常数叠加"
    );
    // 连续 u_px 叠加：10 + lerp(30, 90, 0.5) = 70px。
    assert_eq!(
        fold("calc-size(any, 30px)", "calc-size(any, 90px)", 0.5, Some("10px")).as_deref(),
        Some("70px"),
        "连续 u_px 常数叠加"
    );
    // 防线：bare⊕bare None、kw⊕plain(no-allow) None（fold 直呼同域门）。
    assert!(
        fold("min-content", "max-content", 0.5, None).is_none(),
        "bare⊕bare fold None 保持"
    );
    assert!(
        fold("min-content", "100px", 0.5, None).is_none(),
        "kw⊕plain no-allow fold None 保持"
    );
}

#[test]
fn test_k186_pct_indefinite_cb_fold_none() {
    // % 基不定（含块轴 auto）→ fold None 回落静态通道（页锚 no-parent-height
    // 块：calc-size(20%/60%, size) 与 calc-size(50px,size)→calc-size(60%,size)
    // 全 at 点期望终值 100px——不定 % 对不可插值；有定父高同对连续 lerp，
    // 见 test_k186_calc_calc_matrix % 基钉）。
    let page = "<html><body><div id=\"p\"><div id=\"t\">\
<i style=\"display:block;height:100px\"></i></div></div></body></html>";
    let (doc, styles) = compute_document_styles(page);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let fold = |from: &str, to: &str, eased: f64| {
        fold_sizing_pair_px(&doc, nid, &styles, "height", from, to, eased, None)
    };
    assert!(
        fold("50px", "calc-size(60%, size)", 0.5).is_none(),
        "% 基不定 fold None（页锚 50px→60% 恒终值）"
    );
    assert!(
        fold("calc-size(20%, size)", "calc-size(60%, size)", 0.5).is_none(),
        "双 % 基不定 fold None（页锚 20%→60% 恒终值）"
    );
}

#[test]
fn test_k186_transition_discrete_pair_gating() {
    // k186 transition 无 start 语义钉（css-transitions §starting-of-transitions）：
    // fold 域离散对（max-content⊕calc-size(stretch 基) 异基 kw）无
    // transition-behavior:allow-discrete → 拒登记＝pair 咨询 None＝gCS 回落
    // 静态终值（calc-size 双页 no_interpolation 块 transition lanes 恒终值
    // 实证）；有 allow-discrete → width/height discrete 条目入 pair 域（k187：
    // 旧 echo 翻转对 calc-size 端点串 canonicalize 落空＝恒终值红根，翻转改交
    // 消费端 [`fold_sizing_pair_px`] ③ 端点解析）。连续对（any 基）维持 pair
    // 咨询两臂同登。
    use crate::js_dom_bridge::transition_registry::{
        clear_all, query_sizing_interp_pair_for_sel, register_from_style_change, World,
    };
    use zero_css_parser::values::TimingFunctionValue;
    use zero_dom::parse_html;
    let html = r#"<html><body><div id="t"></div></body></html>"#;
    let doc = parse_html(html);
    let nid = crate::find_by_selector(&doc, "#t").expect("target");
    let make_pair = |allow: bool, to_any: bool| {
        let mut prev = zero_style_system::ComputedStyle::default();
        prev.height = zero_css_parser::values::LengthValue::MaxContent;
        let mut new = prev.clone();
        new.calc_size_slots.get_or_insert_with(Box::default).height = Some(
            if to_any {
                "calc-size(any, 50px)".into()
            } else {
                "calc-size(stretch, size)".into()
            },
        );
        new.transition_property = vec!["height".to_string()];
        if allow {
            new.transition_behavior = vec!["allow-discrete".to_string()];
        }
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        new.transition_timing_function = vec![TimingFunctionValue::Linear];
        (prev, new)
    };
    clear_all();
    let (prev, new) = make_pair(false, false);
    register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
    assert!(
        query_sizing_interp_pair_for_sel("#t", "height").is_none(),
        "离散对无 allow-discrete 拒登记（恒终值语义）"
    );
    clear_all();
    let (prev, new) = make_pair(true, false);
    register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
    // k187 W3：width/height AD 离散条目入 pair 域，端点原串交消费端 fold ③
    // 异基离散折叠（钉见 test_k186_kw_calc_size_matrix）。
    let pair = query_sizing_interp_pair_for_sel("#t", "height");
    assert!(
        matches!(pair, Some((ref f, ref t, _, _)) if f == "max-content" && t == "calc-size(stretch, size)"),
        "AD 离散条目入 pair 域（k187 W3），got {pair:?}"
    );
    clear_all();
    let (prev, new) = make_pair(false, true);
    register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
    let pair = query_sizing_interp_pair_for_sel("#t", "height");
    assert!(
        matches!(pair, Some((ref f, _, _, _)) if f == "max-content"),
        "连续对（any 基）登记维持 pair 咨询，got {pair:?}"
    );
    clear_all();
}

#[test]
fn test_k314_kw_to_calc_size_px_basis_no_transition_without_allow_discrete() {
    // calc-size-{width,height}-interpolation no_interpolation 块：裸 sizing 关键字
    // → calc-size(<px> 基, size) 属离散对（css-sizing-4 §interpolate-calc-size
    // 方向不对称：calc-size(px)→kw 连续，kw→calc-size(px) 离散）。无
    // transition-behavior:allow-discrete 时不得登记过渡（值立即取终态 to），
    // 此前 k314 代数探针 `interpolate_pair` 把 px 基视作 any 放行，导致登记为
    // 离散条目并在 at<0.5 回读 from（auto=100px 而非 to=50px）。
    use crate::js_dom_bridge::transition_registry::{
        clear_all, query_sizing_interp_pair_for_sel, register_from_style_change, World,
    };
    use zero_css_parser::values::{LengthValue, TimingFunctionValue};
    use zero_dom::parse_html;
    let html = r#"<html><body><div id="t"></div></body></html>"#;
    let doc = parse_html(html);
    let nid = crate::find_by_selector(&doc, "#t").expect("target");
    let make_pair = |allow: bool| {
        let mut prev = zero_style_system::ComputedStyle::default();
        prev.height = LengthValue::Auto;
        let mut new = prev.clone();
        new.calc_size_slots.get_or_insert_with(Box::default).height =
            Some("calc-size(50px, size)".into());
        new.transition_property = vec!["height".to_string()];
        if allow {
            new.transition_behavior = vec!["allow-discrete".to_string()];
        }
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        new.transition_timing_function = vec![TimingFunctionValue::Linear];
        (prev, new)
    };
    clear_all();
    let (prev, new) = make_pair(false);
    register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
    assert!(
        query_sizing_interp_pair_for_sel("#t", "height").is_none(),
        "kw→calc-size(px 基) 无 allow-discrete 拒登记（no_interpolation 立即取 to）"
    );
    clear_all();
    let (prev, new) = make_pair(true);
    register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
    let pair = query_sizing_interp_pair_for_sel("#t", "height");
    assert!(
        matches!(pair, Some((ref f, ref t, _, _)) if f == "auto" && t == "calc-size(50px, size)"),
        "allow-discrete 离散条目入 pair 域，got {pair:?}"
    );
    clear_all();
}
