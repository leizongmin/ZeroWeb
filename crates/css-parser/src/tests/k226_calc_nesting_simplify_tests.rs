//! k226 calc 嵌套简化钉面：decl 分派补 left 槽（calc-nesting-002 left 槽
//! 语料驱动）＋乘积×和差树常数因子分配律（css-values-4 §10.5 简化——
//! `calc(300px - 1 * (0% + 100px))` → `calc(0% + 200px)`；opaque 节点
//! bail 保乘积形）。

use crate::values::fold_decl_specified;

#[test]
fn k226_left_slot_nesting_simplify_corpus() {
    // calc-nesting-002 语料 12 形全矩阵（嵌套 calc 展开、EOF 容错形、
    // 分配律、% 排前、min opaque 透传）。
    let corpus = [
        ("calc(20px + calc(80px))", "calc(100px)"),
        ("calc(calc(100px))", "calc(100px)"),
        // 页面专测 EOF 容错（css-syntax §5.4.12 函数 EOF 恢复）。
        ("calc(calc(2) * calc(50px)", "calc(100px)"),
        ("calc(calc(150px*2/3)", "calc(100px)"),
        ("calc(calc(2 * calc(calc(3)) + 4) * 10px)", "calc(100px)"),
        ("calc(50px + calc(40%))", "calc(40% + 50px)"),
        ("calc(calc(300px - 1 * (0% + 100px)))", "calc(0% + 200px)"),
        ("calc(calc(300px - (0% + 100px) * 1))", "calc(0% + 200px)"),
        ("calc(calc(300px - (0% + 100px) * -1))", "calc(0% + 400px)"),
        ("calc(calc(300px - -1 * (0% + 100px)))", "calc(0% + 400px)"),
        ("calc(calc(300px - 1 * (0% - 100px)))", "calc(0% + 400px)"),
        // 页面「simplification with nested sum」真形：负系数乘积分配回和
        //（±1 系数节点项符号由和项 ± 发射承载）。
        ("calc(0px - 1 * (min(20%, 20px) - 10px))", "calc(10px - min(20%, 20px))"),
    ];
    for (input, want) in corpus {
        assert_eq!(
            fold_decl_specified("left", input).as_deref(),
            Some(want),
            "left {input:?}"
        );
    }
}

#[test]
fn k226_left_slot_non_math_verbatim() {
    // 非 math 函数值 None 保留原文（inline store 零漂移）。
    assert_eq!(fold_decl_specified("left", "auto"), None);
    assert_eq!(fold_decl_specified("left", "10px"), None);
    assert_eq!(fold_decl_specified("left", "50%"), None);
    // number 式无长度叶不折叠（<length-percentage> 槽型别门）。
    assert_eq!(fold_decl_specified("left", "calc(5)"), None);
}

#[test]
fn k226_distribution_bails_on_opaque_nodes() {
    // anchor 叶树分配失败回落乘积形（anchor-parse-valid
    // `calc((anchor(…) + anchor(…)) / 2)` 钉面保持）。
    assert_eq!(
        fold_decl_specified("top", "calc((anchor(--a start) + anchor(--b end)) / 2)").as_deref(),
        Some("calc(0.5 * (anchor(--a start) + anchor(--b end)))")
    );
    // min opaque 节点乘积形（|coeff| ≠ 1 节点项无 ± 承载——分配 bail 回落
    // 乘积形；group 内标量前置排序）。
    assert_eq!(
        fold_decl_specified("margin-left", "calc(2 * (min(20%, 20px) + 1px))").as_deref(),
        Some("calc(2 * (1px + min(20%, 20px)))")
    );
    // ±1 系数节点分配：group 内标量随符号入项（`1px` 反号 `-1px`）、节点
    // 负号殿后发射（零锚 `0px` 不落项）。
    assert_eq!(
        fold_decl_specified("margin-left", "calc(0px - 1 * (min(20%, 20px) + 1px))").as_deref(),
        Some("calc(-1px - min(20%, 20px))")
    );
}

#[test]
fn k226_sibling_whitespace_normalization_unchanged() {
    // sibling 树串化经 fold_math_specified tree-counting 臂承接，行为不变。
    assert_eq!(
        fold_decl_specified("left", "calc(1px * sibling-index( ))").as_deref(),
        Some("calc(1px * sibling-index())")
    );
    // 纯标量和差树分配后 % 排前（维序 canonical）。
    assert_eq!(
        fold_decl_specified("left", "calc(1 * (30px + 1em))").as_deref(),
        Some("calc(1em + 30px)")
    );
}
