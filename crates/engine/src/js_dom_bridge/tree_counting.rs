//! tree-counting 值串求值器（wptfyi-css k240，2026-12-02）。
//!
//! css-values-5 §tree-counting：sibling-index()/sibling-count() 在
//! computed-value time 按源元素兄弟序/兄弟总数求值。注册自定义属性读面的
//! 分型求值在 [`super::registered_properties`] 各 TypeKind 臂内（strict
//! 解析器叶臂 + computed 通道 sibling ctx）；本模块服务**任意属性形**的
//! 字符串预折——动画 tick 关键帧端点与咨询串在进入各属性插值臂/canonicalize
//! apply 前，把含叶 calc() span 折单族字面量（`calc(2s * sibling-index())`→
//! `6s`）、混合族 span 保壳拼叶值、裸函数形拼序数：
//!
//! - `scale: 0.7 calc(0.2 * sibling-index())` → `0.7 0.6`
//! - `rotate: x calc(10deg * sibling-index())` → `x 30deg`
//! - `font-variation-settings: "wght" sibling-index()` → `"wght" 3`
//! - `palette-mix(in lch, --A calc(5% * sibling-index()), --B 80%)` → 叶折 %
//!
//! 求值失败的 span 保持原文（fail-closed，零回归方向）；无 sibling 记号返
//! None（调用方原串透传，O(1) 门）。
//!
//! <https://drafts.csswg.org/css-values-5/#tree-counting>

/// 值串级 tree-counting 求值：折字面量成功返回新串；无叶/无 ctx/叶不可解析
/// 返 None（调用方 `unwrap_or` 原串——失败不丢值）。
pub(crate) fn resolve_tree_counting_str(value: &str, sibling: Option<(u64, u64)>) -> Option<String> {
    if !value.contains("sibling-") {
        return None;
    }
    let (ord, cnt) = sibling?;
    let b = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0usize;
    let mut changed = false;
    while i < b.len() {
        // calc( span（ci；前导 ident 边界守卫——`foocalc(` 不误入）。含叶 span
        // 优先整 span 注册门求值折单族字面量；混合族（strict 单族门拒）保壳
        // 拼叶值交下游 calc 机制按族折算。
        if is_calc_span_start(b, i) {
            let Some(end) = match_close_paren(b, i + 4) else {
                out.push(b[i]);
                i += 1;
                continue;
            };
            let span = &value[i..=end];
            let inner = &value[i + 5..end];
            if inner.contains("sibling-") {
                if let Some(lit) = super::registered_properties::calc_eval_strict(span, sibling).and_then(atom_literal)
                {
                    out.extend_from_slice(lit.as_bytes());
                } else {
                    out.extend_from_slice(b"calc(");
                    out.extend_from_slice(splice_sibling_leaves(inner, ord, cnt).as_bytes());
                    out.push(b')');
                }
                i = end + 1;
                changed = true;
                continue;
            }
            out.extend_from_slice(span.as_bytes());
            i = end + 1;
            continue;
        }
        // 裸 tree-counting 函数形（calc span 外——`"wght" sibling-index()`）。
        if let Some((lit, next)) = bare_fn_literal(b, i, ord, cnt) {
            out.extend_from_slice(lit.as_bytes());
            i = next;
            changed = true;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    if !changed {
        // 记号在场但无一处消费（畸形形）→ 原串透传。
        return None;
    }
    String::from_utf8(out).ok()
}

/// 求值原子 → css 字面量（`6s`/`90deg`/`150%`/`0.6`/`30px`/`3dppx`）；混合族
/// None（走保壳拼叶路径）。格式复用 [`super::computed_style::format_num`]
/// （5 位有效数舍入——`0.2*3`→`0.6` 而非 f64 满尾）。
fn atom_literal(a: super::registered_properties::CalcAtom) -> Option<String> {
    use super::registered_properties::CalcAtom;
    let f = super::computed_style::format_num;
    Some(match a {
        CalcAtom::Num(n) => f(n, ""),
        CalcAtom::Len(n) => f(n, "px"),
        CalcAtom::Pct(n) => f(n, "%"),
        CalcAtom::Angle(d) => f(d, "deg"),
        CalcAtom::Time(s) => f(s, "s"),
        CalcAtom::Res(r) => f(r, "dppx"),
        CalcAtom::MixedLenPct(..) => return None,
    })
}

/// `calc(` span 起点（ci + ident 边界——前导字节非 ident 字符）。
fn is_calc_span_start(b: &[u8], i: usize) -> bool {
    if i + 5 > b.len() || !b[i..i + 4].eq_ignore_ascii_case(b"calc") || b[i + 4] != b'(' {
        return false;
    }
    i == 0 || !is_ident_byte(b[i - 1])
}

/// 裸 `sibling-index(`/`sibling-count(` 形 → (序数/总数字面量, 消费终界)。
/// ident 边界守卫同 [`is_calc_span_start`]。
fn bare_fn_literal(b: &[u8], i: usize, ord: u64, cnt: u64) -> Option<(String, usize)> {
    let val = if b[i..].len() >= 13 && b[i..i + 13].eq_ignore_ascii_case(b"sibling-index") {
        ord
    } else if b[i..].len() >= 13 && b[i..i + 13].eq_ignore_ascii_case(b"sibling-count") {
        cnt
    } else {
        return None;
    };
    if i > 0 && is_ident_byte(b[i - 1]) {
        return None;
    }
    let mut j = i + 13;
    while j < b.len() && (b[j] as char).is_whitespace() {
        j += 1;
    }
    if b.get(j) != Some(&b'(') {
        return None;
    }
    let end = match_close_paren(b, j)?;
    Some((val.to_string(), end + 1))
}

/// span 内叶值拼接（保 calc 壳）：`sibling-index()`/`sibling-count()`（ci、
/// 允许函数内空白）→ 序数/总数十进制。混合族 span 交下游 calc 机制按族折算。
fn splice_sibling_leaves(inner: &str, ord: u64, cnt: u64) -> String {
    let b = inner.as_bytes();
    let mut out = String::with_capacity(inner.len());
    let mut i = 0usize;
    while i < b.len() {
        if let Some((lit, next)) = bare_fn_literal(b, i, ord, cnt) {
            out.push_str(&lit);
            i = next;
            continue;
        }
        // ascii 单字节直推；非 ascii 起始字节按 UTF-8 字符边界成段推（值串
        // 恒为 str 切片，多字节序列完整）。
        let ch_len = utf8_len(b[i]);
        let end = (i + ch_len).min(b.len());
        out.push_str(&inner[i..end]);
        i = end;
    }
    out
}

fn is_ident_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || c == b'%' || c >= 0x80
}

/// 自 open 位（`(`）起括号深度匹配，返回配对 `)` 位。
fn match_close_paren(b: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (k, &c) in b.iter().enumerate().skip(open) {
        match c {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

/// 首字节 UTF-8 序列长度（0b0xxxxxxx=1、0b110xxxxx=2、0b1110xxxx=3、0b11110xxx=4）。
fn utf8_len(b: u8) -> usize {
    match b {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIB: Option<(u64, u64)> = Some((3, 10));

    #[test]
    fn no_token_is_none() {
        assert_eq!(resolve_tree_counting_str("6s", SIB), None);
        assert_eq!(resolve_tree_counting_str("0.7 0.6", SIB), None);
    }

    #[test]
    fn bare_forms() {
        assert_eq!(resolve_tree_counting_str("sibling-index()", SIB), Some("3".into()));
        assert_eq!(resolve_tree_counting_str("sibling-count()", SIB), Some("10".into()));
        assert_eq!(
            resolve_tree_counting_str("\"wght\" sibling-index()", SIB),
            Some("\"wght\" 3".into())
        );
    }

    #[test]
    fn single_kind_calc_spans() {
        assert_eq!(
            resolve_tree_counting_str("calc(2s * sibling-index())", SIB),
            Some("6s".into())
        );
        assert_eq!(
            resolve_tree_counting_str("x calc(10deg * sibling-index())", SIB),
            Some("x 30deg".into())
        );
        assert_eq!(
            resolve_tree_counting_str("0.7 calc(0.2 * sibling-index())", SIB),
            Some("0.7 0.6".into())
        );
        assert_eq!(
            resolve_tree_counting_str("calc(50% * sibling-index())", SIB),
            Some("150%".into())
        );
        assert_eq!(
            resolve_tree_counting_str("translateX(calc(10px * sibling-index()))", SIB),
            Some("translateX(30px)".into())
        );
        assert_eq!(
            resolve_tree_counting_str("calc(100px * sibling-count())", SIB),
            Some("1000px".into())
        );
    }

    #[test]
    fn mixed_kind_span_keeps_shell_splices_leaves() {
        // len+% 混合族 strict 单族门拒 → 保壳拼叶，下游 calc 通道按族折算。
        assert_eq!(
            resolve_tree_counting_str("calc((sibling-index() * 8px) + (sibling-count() * 5%))", SIB),
            Some("calc((3 * 8px) + (10 * 5%))".into())
        );
    }

    #[test]
    fn palette_mix_inner_span() {
        assert_eq!(
            resolve_tree_counting_str("palette-mix(in lch, --A calc(5% * sibling-index()), --B 80%)", SIB),
            Some("palette-mix(in lch, --A 15%, --B 80%)".into())
        );
    }

    #[test]
    fn no_ctx_fail_closed() {
        assert_eq!(resolve_tree_counting_str("calc(2s * sibling-index())", None), None);
        assert_eq!(resolve_tree_counting_str("sibling-index()", None), None);
    }

    #[test]
    fn ident_boundary_guard() {
        // ident 尾部拼形不误入（`sibsibling-index(` 非 tree-counting 记号）。
        assert_eq!(resolve_tree_counting_str("sibsibling-index(3)", SIB), None);
    }

    #[test]
    fn strict_evaluator_sibling_leaves_and_bare_forms() {
        // k240 注册门求值器叶臂 Pin（css-values-5 §tree-counting）：含叶 calc
        // 折原子、裸函数全值形 number 原子；无 DOM 视图（None ctx）恒拒——
        // 注册校验通道（strict_scalar）与计算通道分权锚定。
        use super::super::registered_properties::{CalcAtom, calc_eval_strict};
        assert_eq!(
            calc_eval_strict("calc(2s * sibling-index())", Some((3, 10))),
            Some(CalcAtom::Time(6.0))
        );
        assert_eq!(
            calc_eval_strict("calc(10deg * sibling-index())", Some((3, 10))),
            Some(CalcAtom::Angle(30.0))
        );
        assert_eq!(
            calc_eval_strict("calc(sibling-count() * 5%)", Some((3, 10))),
            Some(CalcAtom::Pct(50.0))
        );
        assert_eq!(
            calc_eval_strict("calc(100px * sibling-count())", Some((3, 10))),
            Some(CalcAtom::Len(1000.0))
        );
        assert_eq!(
            calc_eval_strict("sibling-index()", Some((3, 10))),
            Some(CalcAtom::Num(3.0))
        );
        assert_eq!(calc_eval_strict("sibling-index()", None), None);
        assert_eq!(calc_eval_strict("calc(2s * sibling-index())", None), None);
        // 型别失配 fail-closed：time 槽收 number 叶原子不匹配（回归门——
        // number 不借叶臂混入 time/angle 族）。
        assert_eq!(calc_eval_strict("calc(1s + sibling-index())", Some((3, 10))), None);
    }

    #[test]
    fn malformed_outer_shell_still_downstream_rejected() {
        // 外壳括号不配对（非法 css）不阻叶拼接——本通道只做字面替换，合法性
        // 交下游 parse 裁决（值串不丢，非法形照旧被拒）。
        assert_eq!(
            resolve_tree_counting_str("calc(2s * sibling-index()", SIB),
            Some("calc(2s * 3".into())
        );
    }
}
