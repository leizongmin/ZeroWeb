// wptfyi-css 刀 k182 常驻钉测（2026-11-30）：sizing 端点对折叠域二刀——
// ① interpolate-size:allow-keywords 裸 sizing 关键字端点连续 lerp（css-values-5
//    §interpolate-size；族谱实证 exp=lerp(端点静态折叠值) 连续形）；
// ② 默认样式（无 allow-keywords）bare 关键字对离散拒收保持（css-values-4
//    §8.5.6 防线——multicol P2F 方向）；
// ③ 非内嵌基单层 calc-size 静态字面解析可行域（基 ∈ {any, px 字面} × 表达式
//    ∈ {纯 px 字面, `size` 字面}；css-values-5 §8.2）与拒收域（any+size 项/
//    复杂表达式/嵌套）。
// https://drafts.csswg.org/css-values-5/#interpolate-size
// （include! 共享模块作用域：compute_document_styles/fold_sizing_pair_px/
//   find_by_selector 由 part193 use 块提供，不重复导入。）

#[test]
fn test_k182_allow_keywords_bare_keyword_pair_lerp() {
    // auto→calc-size(auto,size*2) 连续 lerp（端点静态折叠 100px/200px）；
    // clamp/超程外插与 r74 折叠核同式。
    let html = "<html><head><style>#t{interpolate-size:allow-keywords}</style></head>\
                <body><div id=\"t\"><div style=\"height:100px\"></div></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let fold = |from: &str, to: &str, eased: f64| {
        fold_sizing_pair_px(&doc, nid, &styles, "height", from, to, eased, None)
    };
    assert_eq!(
        fold("auto", "calc-size(auto, size * 2)", 0.0).as_deref(),
        Some("100px"),
        "eased 0 → from 端静态折叠"
    );
    assert_eq!(
        fold("auto", "calc-size(auto, size * 2)", 0.5).as_deref(),
        Some("150px"),
        "中程 lerp"
    );
    assert_eq!(
        fold("auto", "calc-size(auto, size * 2)", 1.25).as_deref(),
        Some("225px"),
        "超程外插"
    );
    assert!(
        fold("stretch", "calc-size(stretch, size * 2)", 0.5).is_some(),
        "stretch 端点对 allow-keywords 域受理（引擎布局链解析）"
    );
    // kw × 纯 LP 混形对（interpolate-size 插值页族形）同域连续。
    assert_eq!(
        fold("auto", "10px", 0.5).as_deref(),
        Some("55px"),
        "auto→10px 连续 lerp"
    );
}

#[test]
fn test_k182_default_style_bare_keyword_rejected() {
    // 默认样式（interpolate-size 非 allow-keywords）bare 关键字端点保持拒收
    //（k180 门① 防线：连续 lerp from 塌 0 供错值序）。
    let html = "<html><body><div id=\"t\"><div style=\"height:100px\"></div></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let fold = |from: &str, to: &str| {
        fold_sizing_pair_px(&doc, nid, &styles, "height", from, to, 0.5, None)
    };
    assert!(
        fold("auto", "calc-size(auto, size * 2)").is_none(),
        "默认样式 bare kw 端点拒（spec 离散）"
    );
    assert!(fold("100px", "auto").is_none(), "bare kw 对侧拒");
}

#[test]
fn test_k182_interpolate_size_inherits_from_ancestor() {
    // css-values-5 §interpolate-size Inherited: yes：祖先声明、后代未级联时
    // 折叠门按 allow-keywords 受理（calc-size animation 页 `:root` 声明形）。
    let html = "<html><head><style>:root{interpolate-size:allow-keywords}</style></head>\
                <body><div id=\"t\"><div style=\"height:100px\"></div></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    assert_eq!(
        fold_sizing_pair_px(&doc, nid, &styles, "height", "auto", "calc-size(auto, size * 2)", 0.5, None).as_deref(),
        Some("150px"),
        "祖先 allow-keywords 经隐式继承到达折叠门"
    );
    // 显式 `inherit` 关键字同口径拷父。
    let html_inherit = "<html><head><style>:root{interpolate-size:allow-keywords}\
                        #t{interpolate-size:inherit}</style></head>\
                        <body><div id=\"t\"><div style=\"height:100px\"></div></div></body></html>";
    let (doc2, styles2) = compute_document_styles(html_inherit);
    let nid2 = find_by_selector(&doc2, "#t").expect("目标元素在树");
    assert_eq!(
        fold_sizing_pair_px(&doc2, nid2, &styles2, "height", "auto", "calc-size(auto, size * 2)", 0.5, None).as_deref(),
        Some("150px"),
        "显式 inherit 关键字拷父链值"
    );
    // 元素自身声明覆盖继承（级联胜者优先）。
    let html_override = "<html><head><style>:root{interpolate-size:allow-keywords}\
                         #t{interpolate-size:numeric-only}</style></head>\
                         <body><div id=\"t\"><div style=\"height:100px\"></div></div></body></html>";
    let (doc3, styles3) = compute_document_styles(html_override);
    let nid3 = find_by_selector(&doc3, "#t").expect("目标元素在树");
    assert!(
        fold_sizing_pair_px(&doc3, nid3, &styles3, "height", "auto", "calc-size(auto, size * 2)", 0.5, None).is_none(),
        "自身 numeric-only 覆盖祖先 allow-keywords（离散拒收保持）"
    );
}

#[test]
fn test_k182_non_intrinsic_basis_literal_resolution() {
    let html = "<html><body><div id=\"t\"><div style=\"height:100px\"></div></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let fold = |from: &str, to: &str| {
        fold_sizing_pair_px(&doc, nid, &styles, "height", from, to, 0.5, None)
    };
    // any 基纯字面表达式（与基无关）× 纯 px 字面：lerp(50,100,.5)=75px。
    assert_eq!(
        fold("calc-size(any, 50px)", "100px").as_deref(),
        Some("75px"),
        "any 基字面解析放行"
    );
    // px 基：`size` 字面表达式代入基值 lerp(200,37,.5)=118.5px；纯字面表达式
    // 与基无关。
    assert_eq!(
        fold("calc-size(37px, 200px)", "calc-size(37px, size)").as_deref(),
        Some("118.5px"),
        "px 基 size 字面代入"
    );
    // any 基 + size 项：不解析 → None 回落级联（css-values-5 §8.2）。
    assert!(
        fold("calc-size(any, 50px)", "calc-size(any, size * 2)").is_none(),
        "any+size 项拒"
    );
    // 复杂表达式（size * 2 型）拒——canonicalize 字面域同界。
    assert!(fold("calc-size(50px, size * 2)", "100px").is_none(), "复杂表达式拒");
    // fit-content() 函数基拒（布局依赖，非字面域）。
    assert!(
        fold("calc-size(fit-content(20px), size)", "100px").is_none(),
        "fit-content() 基拒"
    );
}
