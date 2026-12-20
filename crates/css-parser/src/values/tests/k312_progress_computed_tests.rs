// k312 progress() computed 收官钉测（progress-computed 语料 8F 桶驱动）：
// 混族 % progress 保留门真值表 + 富基准（root/lh）number 槽求值六链判例 +
// opacity/scale 写面真值形。
use crate::values::*;

/// 六链树（progress-computed L48-53 共用前缀）：
/// `progress(sign(1001em - 10lh * progress(100px, 2rex, 10ex)) * N em, 2rem, 12em)`
/// 页面语境 font=10px、:root=10px、used lh=12px（Normal 1.2×10）：
/// 内层 progress(100px, 2rex=10, 10ex=50) = 2.25 → 钳 1；
/// sign(10010 − 120) = 1；outer (10N − 20)/(120 − 20) 钳 1（N ≥ 10 时）。
const SIX_CHAIN: &str = "calc(progress(sign(1001em - 10lh * progress(100px, 2rex, 10ex)) * 20em, 2rem, 12em) * 10)";

#[test]
fn k312_calc_progress_mixed_family_truth_table() {
    // 混族（% 与 px 混）→ 需属性真实基准 → true（style-system 保留门）。
    let mixed = parse_math_function("calc(progress(50%, 0px, 100px) * 10px)").unwrap();
    assert!(calc_progress_mixed_family(&mixed));
    // 全 % 族 → 符号解基准无关 → false（既有符号臂不保留）。
    let all_pct = parse_math_function("progress(abs(5%), hypot(3%, 4%), 10%)").unwrap();
    assert!(!calc_progress_mixed_family(&all_pct));
    // 纯 px 族（无 %）→ computed 期富基准可解 → false。
    let px_only = parse_math_function("progress(100px, 2rex, 10ex)").unwrap();
    assert!(!calc_progress_mixed_family(&px_only));
    // 混族 in min()/和差树（P7/Q3 形）——顶层探测经实参下降。
    let nested = parse_math_function("calc(min(progress(50%, 0px, 100px) * 10px, 30px))").unwrap();
    assert!(calc_progress_mixed_family(&nested));
    // 非 progress 树 → false。
    let no_progress = parse_math_function("calc(50% + 10px)").unwrap();
    assert!(!calc_progress_mixed_family(&no_progress));
}

#[test]
fn k312_eval_number_with_font_metrics_six_chain() {
    let expr = parse_math_function(SIX_CHAIN).unwrap();
    // 旧径（root 真值缺）→ lh 叶仍 fail-closed 整树 None（写面拒形保真）。
    // 富基准（font 10 / root 10 / lh 12）→ sign +1、outer 钳 1 ×10 → 10。
    let v = eval_number_with_font_metrics(&expr, Some(10.0), Some(10.0), Some(12.0), None);
    assert_eq!(v, Some(10.0), "六链富基准应 10");
}

#[test]
fn k312_eval_number_with_font_metrics_none_keeps_legacy() {
    let expr = parse_math_function("calc(2rem + 1px)").unwrap();
    // root None → 16px 旧口径 byte 同形（32 + 1）。
    assert_eq!(
        eval_number_with_font_metrics(&expr, Some(10.0), None, None, None),
        Some(33.0)
    );
    // root 真值 10 → 21。
    assert_eq!(
        eval_number_with_font_metrics(&expr, Some(10.0), Some(10.0), None, None),
        Some(21.0)
    );
    // k312 rex 镜像钉：root None → 初始根字号 16 口径（rex=8）→ 2rex+1=17；
    // root 真值 10 → rex=5 → 2rex+1=11（rem fallback 镜像同形判例，
    // progress-computed scale 链 2rex 实参叶驱动）。
    let rex_expr = parse_math_function("calc(2rex + 1px)").unwrap();
    assert_eq!(
        eval_number_with_font_metrics(&rex_expr, Some(10.0), None, None, None),
        Some(17.0)
    );
    assert_eq!(
        eval_number_with_font_metrics(&rex_expr, Some(10.0), Some(10.0), None, None),
        Some(11.0)
    );
}

#[test]
fn k312_parse_opacity_with_metrics_six_chain() {
    // L48 判例：/2 形应 0.4（旧径 eval_calc(None) 求值 0 入库）。
    let v = parse_opacity_with_metrics(
        "calc(progress(sign(1001em - 10lh * progress(100px, 2rex, 10ex)) * 10em, 2rem, 12em) / 2)",
        None,
        Some(10.0),
        Some(10.0),
        Some(12.0),
    );
    assert_eq!(v, Some(0.4));
}

#[test]
fn k312_parse_individual_scale_with_metrics_six_chain() {
    // L53 判例：scale 链应 2（旧径 root=16 烘焙＋无 lh/rex 整条拒）。
    let f = parse_individual_scale_with_metrics(
        "calc(progress(sign(1001em - 10lh * progress(100px, 2rex, 10ex)) * 20em, 2rem, 12em) * 2)",
        Some(10.0),
        Some(10.0),
        Some(12.0),
        None,
    );
    assert_eq!(f, Some(TransformFunction::Scale(2.0, Some(2.0))));
}

#[test]
fn k312_parse_individual_scale_legacy_delegate_unchanged() {
    // 既有通道零漂（r2280 面）：None metrics 委托 + 旧三参入口同形。
    assert!(parse_individual_scale("round(1.4)", None, None).is_some());
    assert!(parse_individual_scale("calc(10px)", None, None).is_none());
    assert!(parse_individual_scale("hypot(1px, 2px)", None, None).is_none());
}
