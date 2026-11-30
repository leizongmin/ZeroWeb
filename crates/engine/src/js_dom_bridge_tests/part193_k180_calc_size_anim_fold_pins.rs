// wptfyi-css 刀 k180 常驻钉测（2026-11-30）：calc-size() 尺寸动画折叠域
//（css-values-5 §8 calc-size 计算值保留原文、使用值期解析 × 端点对 consult
// 折叠 lerp）——
// ① [`is_fold_pair_domain`] 域门矩阵：% 端点排除、calc-size 涉入放行、裸
//    关键字涉入需 interpolate-size:allow-keywords、纯 LP 对 false（flip 通道域）；
// ② WAAPI lane 端点对 consult（register+seek+query）：calc-size 端点对放行
//    （k180 前「纯 LP 对跳过收窄」把 calc-size( 形误视作 tick 已受理恒 None）、
//    bezier 超程 eased 原样透出（css-easing-1 §easing-functions：输出可越
//    (0,1)，k180 前开区间门拒）；
// ③ [`fold_sizing_pair_px`] 双端布局折叠：`calc-size(min-content, 0 * size)`
//    端点折叠 0px（BFC 内容回填守卫——S2b 写定的 used 高不被子内容底边撑
//    回）、size 端点折叠内容高、eased 加权 lerp 中程/超程外插/负值钳 0。
// https://drafts.csswg.org/css-values-5/#calc-size

use crate::js_dom_bridge::computed_style::compute_document_styles;
use crate::js_dom_bridge::computed_style_cache::{fold_sizing_pair_px, is_fold_pair_domain};
use crate::js_dom_bridge::find_by_selector;
use crate::js_dom_bridge::js_anim_registry;
use crate::js_dom_bridge::js_anim_registry::canonicalize;
use zero_style_system::ComputedStyle;
use zero_style_system::property::InterpolateSize;


#[test]
fn test_k180_fold_pair_domain_gates() {
    let plain = ComputedStyle::default();
    let allow_kw = ComputedStyle {
        interpolate_size: InterpolateSize::AllowKeywords,
        ..Default::default()
    };
    // ① calc-size 涉入对放行（任一端 calc-size( 形；相对端 LP/kw 均可）。
    assert!(is_fold_pair_domain(
        "calc-size(min-content, 0 * size)",
        "calc-size(min-content, size)",
        &plain
    ));
    assert!(is_fold_pair_domain("0px", "calc-size(auto, size)", &plain));
    // ② calc-size × 裸关键字：k186 域门扩臂——css-values-5 §8 插值不前置
    //    interpolate-size（同基/any 连续、异基离散在 fold 内判，页证据矩阵）；
    //    ⊕plain LP 对仍需 allow-keywords（multicol P2F 防线保留）。
    assert!(is_fold_pair_domain("calc-size(auto, size)", "min-content", &plain));
    assert!(is_fold_pair_domain(
        "calc-size(auto, size)",
        "min-content",
        &allow_kw
    ));
    // ③ 纯 LP 对 false（引擎 tick 插值域，pair lane 不收窄接手）。
    assert!(!is_fold_pair_domain("100px", "200px", &plain));
    // ④ 裸关键字 × 裸关键字 false（k178 单值折叠/flip 通道域，非端点对域）。
    assert!(!is_fold_pair_domain("min-content", "max-content", &allow_kw));
    // ⑤ % 端点域（k185 语义翻转：plain LP % 对入折叠域——width/height used
    // 域布局折叠核 %→used px；k180 时域外静态终值，组合页 % 对电池实证后翻）。
    // k186：calc-size % 基对入域（替换式解析器承接，Definite⊕Definite 连续）。
    assert!(is_fold_pair_domain("20%", "60%", &plain));
    assert!(is_fold_pair_domain(
        "calc-size(20%, size)",
        "calc-size(60%, size)",
        &plain
    ));
}

#[test]
fn test_k180_jsanim_calc_size_pair_consult_eased_overreach() {
    // WAAPI lane：calc-size 端点对 + 超程 bezier（y1=y2=1.5，x 对称 0.5/0.5
    // ⇒ eased(0.5)=1.25）——pre-k180 双门（纯 LP 收窄＋eased 开区间）恒 None。
    let id = js_anim_registry::register(
        None,
        Some("__k180p"),
        r#"{"dur":100000,"easing":"cubic-bezier(0.5, 1.5, 0.5, 1.5)","kf":[
            {"o":0,"p":{"height":"calc-size(min-content, 0 * size)"}},
            {"o":1,"p":{"height":"calc-size(min-content, size)"}}]}"#,
    );
    assert!(id > 0, "register 受理（calc-size 端点已出 shim 不登记门）");
    js_anim_registry::seek(id, "50000"); // currentTime 50s / dur 100s → progress 0.5
    let (from, to, eased, _u) = js_anim_registry::query_sizing_interp_pair_for_handle("__k180p", "height")
        .expect("fold 域端点对 consult 放行");
    assert_eq!(from, "calc-size(min-content, 0 * size)");
    assert_eq!(to, "calc-size(min-content, size)");
    assert!(
        (eased - 1.25).abs() < 1e-6,
        "bezier 超程 eased=1.25 原样透出，got={eased}"
    );
}

#[test]
fn test_k180_fold_sizing_pair_px_layout_lerp() {
    // 目标元素含 40px 高子块 → min-content 基 size=40px：
    // `0 * size` 端点折叠 0px（修复前 BFC 内容回填把 0px 撑回子底边 40px）、
    // `size` 端点折叠 40px；eased 加权 lerp + 负值钳 0 + 超程外插。
    let html = "<html><body><div id=\"t\"><div style=\"height:40px\"></div></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let fold = |from: &str, to: &str, eased: f64| {
        fold_sizing_pair_px(&doc, nid, &styles, "height", from, to, eased, None)
    };
    let from = "calc-size(min-content, 0 * size)";
    let to = "calc-size(min-content, size)";
    // eased 0 → from 端折叠（回填守卫钉：0px 不被内容高覆写）。
    assert_eq!(fold(from, to, 0.0).as_deref(), Some("0px"), "0*size 端点=0px");
    // eased 1 → to 端折叠（min-content 基 size=40px）。
    assert_eq!(fold(from, to, 1.0).as_deref(), Some("40px"), "size 端点=40px");
    // 中程 lerp。
    assert_eq!(fold(from, to, 0.5).as_deref(), Some("20px"), "eased 0.5=20px");
    // 负向外插钳 0（css-sizing-3 尺寸负值非法）。
    assert_eq!(fold(from, to, -0.25).as_deref(), Some("0px"), "负钳 0");
    // 超程线性外插（css-easing-1 输出越界由 lerp 承接）。
    assert_eq!(fold(from, to, 1.25).as_deref(), Some("50px"), "超程 50px");
}

#[test]
fn test_k180_fold_consumer_discrete_flip_and_nested_resolution() {
    // k180 双腿电池定谳钉（2026-11-30；k182 域扩、k186 矩阵/递归解析语义更新）：
    // ① bare sizing 关键字⊕plain LP 默认样式拒收保持（css-values-4 §8.5.6
    //    multicol P2F 防线）；⊕calc-size 对 k186 入域——definite 基离散翻转
    //    {t<0.5→from-px, t≥0.5→to-px}、any 基连续（页证据矩阵，无
    //    interpolate-size 前置）。
    // ② 嵌套 calc-size——k186 替换式解析器递归承接（size := 内层总解析值，
    //    20 层嵌套块页实证；k180 blanket None 拒收被本刀证伪取代）。
    // ③ any 基纯字面/LP 基 `size` 字面表达式——k182 起静态字面解析放行；
    //    any+size 项仍拒（part194 覆盖）。
    let html = "<html><body><div id=\"t\"><div style=\"height:100px\"></div></div></body></html>";
    let (doc, styles) = compute_document_styles(html);
    let nid = find_by_selector(&doc, "#t").expect("目标元素在树");
    let fold = |from: &str, to: &str, eased: f64| {
        fold_sizing_pair_px(&doc, nid, &styles, "height", from, to, eased, None)
    };
    // ① definite 基离散翻转（auto 端点静态折叠 100px）：
    assert_eq!(
        fold("auto", "calc-size(50px, size)", 0.25).as_deref(),
        Some("100px"),
        "离散 t<0.5 → from-px"
    );
    assert_eq!(
        fold("auto", "calc-size(50px, size)", 0.75).as_deref(),
        Some("50px"),
        "离散 t≥0.5 → to-px"
    );
    // any 基连续：lerp(100, 50, 0.5) = 75px。
    assert_eq!(
        fold("auto", "calc-size(any, 50px)", 0.5).as_deref(),
        Some("75px"),
        "any 基连续 lerp（无 interpolate-size 前置）"
    );
    assert_eq!(
        fold("calc-size(any, 50px)", "calc-size(auto, size * 2)", 0.5).as_deref(),
        Some("125px"),
        "any 基纯字面 50px × 内嵌基折叠 200px：k182 字面解析放行 lerp"
    );
    // ② Definite(px 基)⊕Kw 跨类连续（k186 方向不对称页锚修正：页尾
    //    calc-size(50px,size)→min-content 期望 50/75/100 连续——k186 一轮的
    //    离散钉被页尾块证伪，k182 时代 lerp 形归位）：at(0.5) =
    //    lerp(20, 100, 0.5) = 60px（min-content 基折叠 100px）。
    assert_eq!(
        fold("calc-size(20px, size)", "calc-size(min-content, size)", 0.5).as_deref(),
        Some("60px"),
        "Definite(px)⊕Kw 连续 lerp"
    );
    // ② 嵌套递归解析：内层 calc-size(auto, size/2)=50px → 外层 size:=50px
    //    → 100px；对侧 calc-size(auto, size)=100px → lerp=100px。
    assert_eq!(
        fold(
            "calc-size(calc-size(auto, size / 2), size * 2)",
            "calc-size(auto, size)",
            0.5
        )
        .as_deref(),
        Some("100px"),
        "嵌套 from 端递归解析（k186）"
    );
    // 内层 calc-size(any, 150px)=150px → 外层 size:=150px → 300px；
    // lerp(50, 300, 0.5) = 175px。
    assert_eq!(
        fold(
            "calc-size(any, 50px)",
            "calc-size(calc-size(any, 150px), size * 2)",
            0.5
        )
        .as_deref(),
        Some("175px"),
        "嵌套 to 端递归解析（k186）"
    );
}

#[test]
fn test_k180_canonicalize_gates_calc_size_forms() {
    // k180 r7 精修钉（r2/r3 电池 + 切片 r4/r5/r6 家族账六证，2026-11-30）：
    // calc-size apply+串化可信域 = 单层 + 基 ∈ {any, px/% 字面} + 表达式 ∈
    // {`size` 字面, 纯字面}；kw 基（切片 36 条 stretch→calc-size(auto,size)
    // got 0px/50px）、复杂表达式（r5 WAAPI at(1) 碎片串）、嵌套形（r2 嵌套族
    // PF=22）一律 None 回落级联静态。普通 px 值串化往返不受影响。
    let base = ComputedStyle::default();
    assert!(
        canonicalize("height", "calc-size(any, 50px)", &base, None).is_some(),
        "any 基纯字面表达式受理"
    );
    assert!(
        canonicalize("width", "calc-size(50px, size)", &base, None).is_some(),
        "LP 基 + size 字面表达式受理（b0 实证 50px）"
    );
    assert!(
        canonicalize("width", "calc-size(37px, size * 2 + 3% + 17px)", &base, None).is_none(),
        "复杂表达式拒（串化碎片串，r5 WAAPI 臂实证）"
    );
    assert!(
        canonicalize("height", "calc-size(any, size * 2)", &base, None).is_none(),
        "any 基含 size 项拒"
    );
    assert!(
        canonicalize("height", "calc-size(auto, size * 2)", &base, None).is_none(),
        "kw 基单层拒回落级联"
    );
    assert!(
        canonicalize("height", "calc-size(calc-size(any, 50px), size)", &base, None).is_none(),
        "嵌套形拒回落级联"
    );
    assert!(
        canonicalize("height", "150px", &base, None).is_some(),
        "普通 px 值照常串化往返"
    );
}
