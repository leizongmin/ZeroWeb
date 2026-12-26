//! ident() 函数文法与求值（CSS Values 5 §ident）。
//!
//! arbitrary substitution function：写面只验外壳 `ident( <declaration-value> )`
//!（[`ident_call_outer_args`] + [`ident_declaration_value_valid`]），computed
//! 期按 `<ident-arg>+` 拼接求值（[`eval_ident_concat`]）。integer 位（含 math
//! 函数形）求值由调用方注入 sibling/font 上下文。消费属性 view-transition-name
//!（wptfyi-css kc5r93 刀）直连；后续 ident() 消费属性刀复用。
//! FIXME: ident token 转义序列（`\` 形）与非 ASCII（>U+007F）词法未实现——
//! 语料面（ident-function-parsing/computed）只测 ASCII 无转义形。
//! <https://drafts.csswg.org/css-values-5/#ident>

/// 值形是否为 `ident( <args> )` 全值形（平衡括号定位，string token 内 `)` 不
/// 误剥）；返回参数原文（首尾空白保留——外壳文法不规范化）。空参 `ident()`/
/// `ident( )` 返回 None（`<declaration-value>` 非空）。
pub(crate) fn ident_call_outer_args(value: &str) -> Option<&str> {
    let rest = value.strip_prefix("ident(")?;
    let bytes = rest.as_bytes();
    let mut depth = 1usize;
    let mut i = 0;
    let mut in_string: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_string {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                in_string = None;
            }
        } else if b == b'"' || b == b'\'' {
            in_string = Some(b);
        } else if b == b'(' {
            depth += 1;
        } else if b == b')' {
            depth -= 1;
            if depth == 0 {
                // 必须恰在串尾（尾随内容 = 非 ident() 全值形，落裸 custom-ident
                // 臂裁决）；参数须非空。
                return if i + 1 == bytes.len() && !rest[..i].trim().is_empty() {
                    Some(&rest[..i])
                } else {
                    None
                };
            }
        }
        i += 1;
    }
    None
}

/// 外壳 `<declaration-value>` 文法：顶层无逗号、无 `{}` 块（string token 内
/// 豁免）。ident-arg 外形有效性（`ident(5px)` 等）不在此判——解析时恒收，
/// computed 期 apply 臂裁决（round-trip as specified）。
pub(crate) fn ident_declaration_value_valid(inner: &str) -> bool {
    let bytes = inner.as_bytes();
    let mut i = 0;
    let mut depth = 0i32;
    let mut in_string: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_string {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                in_string = None;
            }
        } else if b == b'"' || b == b'\'' {
            in_string = Some(b);
        } else if b == b'(' {
            depth += 1;
        } else if b == b')' {
            depth -= 1;
        } else if depth == 0 && (b == b',' || b == b'{') {
            return false;
        }
        i += 1;
    }
    true
}

/// 裸 `<custom-ident>` token 文法最小面：首字符 `[a-zA-Z_-]`（`-` 后跟 digit
/// 是 number 非 ident），尾随 `[a-zA-Z0-9_-]`。FIXME: `\` 转义与非 ASCII 未实现。
pub(crate) fn is_custom_ident_token(s: &str) -> bool {
    let b = s.as_bytes();
    if b.is_empty() {
        return false;
    }
    let first = b[0];
    if !(first.is_ascii_alphabetic() || first == b'_' || first == b'-') {
        return false;
    }
    if first == b'-' && b.len() >= 2 && b[1].is_ascii_digit() {
        return false;
    }
    b[1..]
        .iter()
        .all(|&c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

/// `ident( <ident-arg>+ )` 求值：参数原文（首尾空白保留）按 token 序列拼接——
/// string 去引号、custom-ident/dashed-ident 原文、`<integer>` 字面或 math
/// 函数形（求值见 [`crate::property::parse::eval_int_math_value`]）。非
/// `<ident-arg>+`（5px/rgb()/{}/空参）返回 None = computed 无效（消费属性
/// IACVT）。
pub(crate) fn eval_ident_concat(inner: &str, sibling: Option<(u64, u64)>, font_px: Option<f64>) -> Option<String> {
    let mut out = String::new();
    let bytes = inner.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            // string token：闭合引号定位（`\"` 转义 FIXME 简化——扫描不过转义）。
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j] != b {
                j += 1;
            }
            if j >= bytes.len() {
                return None;
            }
            out.push_str(&inner[start..j]);
            i = j + 1;
        } else if b == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
            // dashed-ident：`--` 前缀词（css-syntax ident token；`-- myident`
            // 的 `--` 落此臂拼入）。
            let end = take_ident_run(bytes, i);
            out.push_str(&inner[i..end]);
            i = end;
        } else if b == b'-' || b == b'+' || b.is_ascii_digit() {
            // <integer> 字面或 math 函数形：取平衡 token 整体求值；`5px`
            //（number 非法形）两路皆败 → None。
            let end = take_balanced_token(bytes, i);
            let tok = inner[i..end].trim();
            let v = tok
                .parse::<i64>()
                .ok()
                .or_else(|| super::parse::eval_int_math_value(tok, sibling, font_px, None, None, None))?; // k252 探针面 rem 基 16px 约定＋k253 容器基 None;
            out.push_str(&v.to_string());
            i = end;
        } else if b.is_ascii_alphabetic() || b == b'_' {
            // ident 起点：平衡 token（ident + 可选括号体）。函数形（`rgb(...)`）
            // 交 eval_int_math_value 尝试（`calc(1 + 2)` 系）；非 math 函数
            // （rgb() 等）→ None；纯 ident 拼入。
            let end = take_balanced_token(bytes, i);
            let tok = &inner[i..end];
            if tok.contains('(') {
                let v = super::parse::eval_int_math_value(tok, sibling, font_px, None, None, None)?; // k252 探针面 rem 基 16px 约定＋k253 容器基 None
                out.push_str(&v.to_string());
            } else {
                out.push_str(tok);
            }
            i = end;
        } else {
            // `,`、`{`、`%` 等非 <ident-arg> token → computed 无效。
            return None;
        }
    }
    if out.is_empty() {
        return None;
    }
    Some(serialize_custom_ident(&out))
}

/// 电池 FACE-MARKER（代码字面 ASCII，b0 剥 face 后 binary 0 命中/b1 1 命中）。
#[used]
pub static K279_FACE: &[u8] = b"zw-k279-ident-substitution\n";

/// 值是否含词边界 `ident(` 调用（ASCII 大小写不敏感粗扫；string token 内词
/// 不触发——转义感知跳越）。词边界同 [`crate::has_substitution_fn_call`]
///（前邻 ident 续字符者属更长 ident，`xident(` 不识别）。
pub(crate) fn has_ident_call(value: &str) -> bool {
    // OPTIMIZATION: 逐字节 ASCII 大小写不敏感匹配，避免每声明值一次
    // to_ascii_lowercase 的整串分配（compute 期每元素多属性调用）。
    let b = value.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'"' || b[i] == b'\'' {
            // string token 跳越（转义感知；EOF 截断按残形终止）。
            let q = b[i];
            i += 1;
            while i < b.len() {
                if b[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if b[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if b.get(i..i + 6)
            .is_some_and(|window| window.eq_ignore_ascii_case(b"ident("))
        {
            let ok_prev = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'-' || b[i - 1] == b'_');
            if ok_prev {
                return true;
            }
            i += 6;
            continue;
        }
        i += 1;
    }
    false
}

/// ident() 替换站（CSS Values 5 §ident：arbitrary substitution function，
/// computed-value time 求值）。扫描值内全部词边界 `ident(...)` 调用（平衡
/// 括号定位、string token 内不误剥），实参先递归替换嵌套 ident()，再经
/// [`eval_ident_concat`] 按 `<ident-arg>+` 拼接求值并原位拼接产物；非
/// `<ident-arg>+` 实参（`ident(5px)`/`ident(rgb(1,2,3))`）→ `None`＝
/// computed 无效（消费侧 IACVT）。string token 原文透传（内含 `ident(` 词
/// 非调用）；无调用值恒等返回（Some 零分配语义由调用方借用物保障——此处
/// 统一分配，调用面为 var 求值站已分配文本）。`sibling`/`font_px` 透传
/// [`eval_ident_concat`]（`<integer>` 实参 math 形求值）；残缺调用（括号
/// 不配平）按词假阳原文透传——下游 apply 对残形拒收 IACVT，不在此挂死。
/// 递归深度限 16（`ident(ident(...))` 深嵌套防线；产物文本再含 ident( 词
/// 的病态循环形由深度耗尽收口 None）。
/// <https://drafts.csswg.org/css-values-5/#ident>
pub(crate) fn substitute_ident_calls(value: &str, sibling: Option<(u64, u64)>, font_px: Option<f64>) -> Option<String> {
    substitute_ident_calls_depth(value, sibling, font_px, 0)
}

fn substitute_ident_calls_depth(
    value: &str,
    sibling: Option<(u64, u64)>,
    font_px: Option<f64>,
    depth: usize,
) -> Option<String> {
    if !has_ident_call(value) {
        return Some(value.to_string());
    }
    if depth > 16 {
        return None;
    }
    let lower = value.to_ascii_lowercase();
    let lb = lower.as_bytes();
    let b = value.as_bytes();
    let mut out = String::new();
    let mut last = 0usize;
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'"' || b[i] == b'\'' {
            // string token 原文透传（转义感知扫描；EOF 截断按残形透传）。
            let mut j = i + 1;
            while j < b.len() {
                if b[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if b[j] == b[i] {
                    break;
                }
                j += 1;
            }
            let end = (j + 1).min(b.len());
            i = end;
            continue;
        }
        if lb[i..].starts_with(b"ident(")
            && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'-' || b[i - 1] == b'_'))
        {
            // 平衡括号定位（string 感知——实参位 string token 内 `)` 不误剥）。
            let mut depth_paren = 1i32;
            let mut j = i + 6;
            let mut balanced = false;
            while j < b.len() {
                if b[j] == b'"' || b[j] == b'\'' {
                    let q = b[j];
                    j += 1;
                    while j < b.len() {
                        if b[j] == b'\\' {
                            j += 2;
                            continue;
                        }
                        if b[j] == q {
                            break;
                        }
                        j += 1;
                    }
                } else if b[j] == b'(' {
                    depth_paren += 1;
                } else if b[j] == b')' {
                    depth_paren -= 1;
                    if depth_paren == 0 {
                        balanced = true;
                        break;
                    }
                }
                j += 1;
            }
            if balanced {
                let inner = &value[i + 6..j];
                let resolved = substitute_ident_calls_depth(inner, sibling, font_px, depth + 1)?;
                let product = eval_ident_concat(&resolved, sibling, font_px)?;
                out.push_str(&value[last..i]);
                out.push_str(&product);
                last = j + 1;
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&value[last..]);
    Some(out)
}

/// CSSOM serialize an identifier（数字开头形）：首字符 digit → `\` + 两位小写
/// hex + 空格（`33 myident` → `\33 myident`）。FIXME: 完整转义规则（中间
/// digit、非 ASCII、控制字符）未实现——语料面只测数字开头形。
/// <https://drafts.csswg.org/cssom/#serialize-an-identifier>
fn serialize_custom_ident(s: &str) -> String {
    if let Some(&b) = s.as_bytes().first() {
        if b.is_ascii_digit() {
            return format!("\\{:02x} {}", b, &s[1..]);
        }
    }
    s.to_string()
}

/// ident 词素终点（`[a-zA-Z0-9_-]` run，dashed-ident 同文法）。
fn take_ident_run(bytes: &[u8], start: usize) -> usize {
    let mut j = start;
    while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_' || bytes[j] == b'-') {
        j += 1;
    }
    j
}

/// 平衡 token 终点：ident 词素后若跟 `(` 则括号体深度配对（string 不出现于
/// math token——FIXME 简化），否则词素自身。
fn take_balanced_token(bytes: &[u8], start: usize) -> usize {
    let mut j = take_ident_run(bytes, start);
    if j < bytes.len() && bytes[j] == b'(' {
        let mut depth = 0i32;
        while j < bytes.len() {
            match bytes[j] {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return j + 1;
                    }
                }
                _ => {}
            }
            j += 1;
        }
    }
    j
}

/// [`serialize_custom_ident`] 自产形的裸值入口（CSSOM serialize an identifier
/// 数字开头形的反向通道）：`\` + 1-6 hex + 空白 + `[\w-]*`。round-trip 链
/// 二次赋值（computed-testcommon：`setProperty('')` 后重赋 serialized 串
/// `\\33 myident`）依赖此形可写。存原样（再序列化恒等）。FIXME: 完整
/// css-syntax escape 词法（中间转义/非 ASCII/EOF 形）未实现。
pub(crate) fn is_serialized_ident_form(s: &str) -> bool {
    let b = s.as_bytes();
    if b.first() != Some(&b'\\') {
        return false;
    }
    let mut j = 1;
    let mut n = 0;
    while j < b.len() && n < 6 && b[j].is_ascii_hexdigit() {
        j += 1;
        n += 1;
    }
    if n == 0 {
        return false;
    }
    if j < b.len() && b[j] == b' ' {
        j += 1;
    }
    b[j..]
        .iter()
        .all(|&c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

/// 列表属性（animation-timeline / scroll-timeline-name / view-timeline-name /
/// timeline-scope）的 ident() 项求值：逐顶层逗号项，若为全值 `ident(...)`
/// 则按 computed 期 `<ident-arg>+` 求值拼接；否则保留原文。
pub(crate) fn resolve_ident_list_items(
    value: &str,
    sibling: Option<(u64, u64)>,
    font_px: Option<f64>,
) -> Option<String> {
    let segs = zero_css_parser::values::split_top_level_commas(value)?;
    let mut out = Vec::with_capacity(segs.len());
    for seg in segs {
        let t = seg.trim();
        if t.is_empty() {
            return None;
        }
        if let Some(inner) = ident_call_outer_args(t) {
            out.push(eval_ident_concat(inner, sibling, font_px)?);
        } else if t.to_ascii_lowercase().contains("ident(") {
            return None;
        } else {
            out.push(t.to_string());
        }
    }
    Some(out.join(", "))
}

/// 写面文法校验占位：合法全值 ident() 项替换为 `--zwident`，供 timeline 列表
/// 文法 parser 校验形状；非法 ident 外壳/混排返回 None。
pub(crate) fn timeline_list_ident_placeholders(value: &str) -> Option<String> {
    let segs = zero_css_parser::values::split_top_level_commas(value)?;
    let mut out = Vec::with_capacity(segs.len());
    for seg in segs {
        let t = seg.trim();
        if t.is_empty() {
            return None;
        }
        if let Some(inner) = ident_call_outer_args(t) {
            if !ident_declaration_value_valid(inner) {
                return None;
            }
            out.push("--zwident".to_string());
        } else if t.to_ascii_lowercase().contains("ident(") {
            return None;
        } else {
            out.push(t.to_string());
        }
    }
    Some(out.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cascade::{Origin, cascade};
    use std::collections::HashMap;

    #[test]
    fn k279_has_ident_call_word_boundary() {
        assert!(has_ident_call("ident(\"a\")"));
        assert!(has_ident_call("IDENT(\"a\")"));
        assert!(has_ident_call("10px ident(\"a\")"));
        // 词假阳：前邻 ident 续字符属更长 ident。
        assert!(!has_ident_call("xident(\"a\")"));
        assert!(!has_ident_call("--ident(\")\""));
        // string token 内词不触发。
        assert!(!has_ident_call("content: \"ident(\""));
        assert!(!has_ident_call("plain"));
    }

    #[test]
    fn k279_substitute_concat_and_nested() {
        assert_eq!(
            substitute_ident_calls("ident(\"my\" \"name\")", None, None).as_deref(),
            Some("myname")
        );
        // 嵌套 ident()：内层先替换再外层拼接（ident-function-substitution
        //「ident() in the ident() argument」）。
        assert_eq!(
            substitute_ident_calls("ident(ident(\"my\") ident(\"name\"))", None, None).as_deref(),
            Some("myname")
        );
        // <integer> 字面与 math 形（§ident <ident-arg>+）。
        assert_eq!(
            substitute_ident_calls("ident(\"vtl-\" 3)", None, None).as_deref(),
            Some("vtl-3")
        );
        assert_eq!(
            substitute_ident_calls("ident(\"--prop\" calc(1 + 2))", None, None).as_deref(),
            Some("--prop3")
        );
        // 无调用值恒等。
        assert_eq!(substitute_ident_calls("10px", None, None).as_deref(), Some("10px"));
        // string token 内 ident( 词透传。
        assert_eq!(
            substitute_ident_calls("\"ident(\" ident(\"a\")", None, None).as_deref(),
            Some("\"ident(\" a")
        );
    }

    #[test]
    fn k279_substitute_invalid_args_iacvt() {
        // 非 <ident-arg>+ → None＝computed 无效（gCS ''/apply unset 同观测）。
        assert_eq!(substitute_ident_calls("ident(5px)", None, None), None);
        assert_eq!(substitute_ident_calls("ident(rgb(1, 2, 3))", None, None), None);
        // 裸 tree-counting：ctx 在场求值、缺席 fail-closed（ident() <integer>
        // 实参位 §tree-counting math 形）。
        assert_eq!(
            substitute_ident_calls("ident(\"vtl-\" sibling-index())", Some((3, 3)), None).as_deref(),
            Some("vtl-3")
        );
        assert_eq!(
            substitute_ident_calls("ident(\"vtl-\" sibling-index())", None, None),
            None
        );
    }

    #[test]
    fn k279_substitute_unbalanced_residue_passthrough() {
        // 残缺调用（括号不配平）＝词假阳原文透传（下游 apply 拒收 IACVT）。
        assert_eq!(
            substitute_ident_calls("ident(\"a\"", None, None).as_deref(),
            Some("ident(\"a\"")
        );
    }

    #[test]
    fn k279_resolve_var_checked_ident_substituted_on_custom() {
        // var-ident-function「ident() is substituted on custom properties」。
        let mut table = HashMap::new();
        table.insert("--unparsed".to_string(), "ident(\"x\")".to_string());
        assert_eq!(
            crate::computed::resolve_var_checked("ident(\"x\")", &table).as_deref(),
            Some("x")
        );
        // var() 实参代入后 ident 求值（substitution「var() in the ident() argument」）。
        table.insert("--part".to_string(), "\"name\"".to_string());
        table.insert("--result".to_string(), "ident(\"my\" var(--part))".to_string());
        assert_eq!(
            crate::computed::resolve_var_checked("ident(\"my\" var(--part))", &table).as_deref(),
            Some("myname")
        );
        // 非 <ident-arg>+ → None（gCS ''）。
        assert_eq!(crate::computed::resolve_var_checked("ident(5px)", &table), None);
    }

    #[test]
    fn k279_resolve_var_checked_cycle_through_ident_argument() {
        // 实参环（substitution「a cycle through the ident() argument」既有绿
        // 面保持）：唯一声明自引，var 环检测先行＝guaranteed-invalid。
        let mut table = HashMap::new();
        table.insert("--result".to_string(), "ident(\"x\" var(--result))".to_string());
        assert_eq!(
            crate::computed::resolve_var_checked("ident(\"x\" var(--result))", &table),
            None
        );
    }

    #[test]
    fn k279_resolve_var_checked_ident_builds_var_name() {
        // var-ident-function「Referencing a custom property with ident()」＋
        // substitution「ident() building the var() name argument」：名字实参
        // ident 求值后再按名解析。
        let mut table = HashMap::new();
        table.insert("--myprop3".to_string(), "PASS".to_string());
        assert_eq!(
            crate::computed::resolve_var_checked("var(ident(\"--myprop\" calc(3 * sign(1em - 1px))), FAIL2)", &table)
                .as_deref(),
            Some("PASS")
        );
        table.insert(
            "--myname".to_string(),
            "url(\"https://example.test/x.png\")".to_string(),
        );
        assert_eq!(
            crate::computed::resolve_var_checked("var(ident(\"--\" \"myname\"))", &table).as_deref(),
            Some("url(\"https://example.test/x.png\")")
        );
        // 名求值产物非 <custom-property-name> → fallback 胜／无 fallback None
        //（var-ident-function 既有 3 绿面保持）。
        assert_eq!(
            crate::computed::resolve_var_checked("var(ident(\"nodash\"), PASS)", &table).as_deref(),
            Some("PASS")
        );
        assert_eq!(
            crate::computed::resolve_var_checked("var(ident(\"nodash\"))", &table),
            None
        );
    }

    #[test]
    fn k279_cascade_gate_defers_full_value_ident_form() {
        // 级联门：全值 ident() 形延迟 compute 期（胜者保留）；求值交
        // resolve_var 站——ident-function-substitution「ident() substituting
        // a value the property does not accept」unset 钉面前置。
        let mk = |v: &'static str, pos: usize| crate::cascade::CascadedDeclaration {
            property: "width",
            value: v,
            order: crate::cascade::CascadeOrder::new(Origin::Author, None, (0, 0, 1), pos, false),
        };
        let decls = vec![mk("10px", 0), mk("ident(\"wid\" \"th\")", 1)];
        let result = cascade(decls, false);
        assert_eq!(result.get("width"), Some(&"ident(\"wid\" \"th\")".to_string()));
    }

    #[test]
    fn k279_eval_int_math_bare_tree_counting() {
        // eval_int_math_value 裸 tree-counting 桥（此前 NAMES 缺口整槽拒）。
        assert_eq!(
            crate::property::parse::eval_int_math_value("sibling-index()", Some((3, 3)), Some(16.0), None, None, None),
            Some(3)
        );
        assert_eq!(
            crate::property::parse::eval_int_math_value("sibling-count()", Some((3, 3)), Some(16.0), None, None, None),
            Some(3)
        );
        // 缺席 fail-closed；calc 包裹形既有通道不受扰。
        assert_eq!(
            crate::property::parse::eval_int_math_value("sibling-index()", None, Some(16.0), None, None, None),
            None
        );
        assert_eq!(
            crate::property::parse::eval_int_math_value(
                "calc(sibling-index() * 2)",
                Some((3, 3)),
                Some(16.0),
                None,
                None,
                None
            ),
            Some(6)
        );
    }
}
