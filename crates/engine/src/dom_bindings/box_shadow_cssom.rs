//! box-shadow 写面 CSSOM 门（wptfyi-css k38420 css-backgrounds F-B/F-C 计分面）。
//!
//! `__zw_style_shorthand_expand` 分派臂——box-shadow 单属性门。css-backgrounds-3
//! §box-shadow 无长手族：自身占声明位（Chromium/Blink 槽模型——与 background/
//! border 简写展开落长手不同，臂返自名 (名,值) 单对）。严格文法＋canonical
//! 串化单源 css-parser [`box_shadow_specified_canonical`]（% 全拒/长度单连跑/
//! 负 blur 裸值拒 calc 豁免/色首 inset 尾/裸 0 → 0px）。
//!
//! 契约（宿主 hub 通用约定，flex-flow 臂同型）：
//! - 空值 → 自名清键对（remove 语义——CSSOM 空串删除，cssom-1 §set property）。
//! - var() / 整值 CSS-wide → 空串让位（简写名 raw 存储，级联 resolve 臂解析
//!   ——background 臂同口径）。
//! - 非法值 → 自名清键对（invalid setter 语义：声明不落/既存清除，不走通用
//!   raw 存储路径——`test_invalid_value` getPropertyValue=="" 判官通道；此前
//!   无臂原文透传落库＝box-shadow-invalid 61F＋box-shadow-valid 29F 根因）。
//! - 合法值 → 自名 canonical 对（getter 回读 canonical 串，round-trip 不动点）。
//!
//! 零渲染扰动：render/computed 应用通道仍走宽松版 `parse_box_shadow_list`
//!（canonical 形在其文法域内）；级联 style attribute 解析通道本刀不接
//!（WPT 判官页仅走 element.style 写面）。零 DOM 状态（纯函数）。
//!
//! https://drafts.csswg.org/css-backgrounds-3/#box-shadow

use zero_css_parser::values::box_shadow_decl::box_shadow_specified_canonical;

/// CSS-wide 关键字集合（css-cascade-5 wide-keywords + `default` 别名——
/// background/border 臂同口径）。
const CSS_WIDE_KEYWORDS: [&str; 6] = ["initial", "inherit", "unset", "revert", "revert-layer", "default"];

/// 写面：`box-shadow` 单属性 (名,值) 对 JSON（宿主 hub 返 longhand-pair 形——
/// 单名自槽模型即单对；shim 各写站按对逐名落库/滤除）。
pub(crate) fn box_shadow_shorthand_expand_json(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        // remove 语义：自名清键对。
        return serde_json::to_string(&[("box-shadow", "")]).unwrap_or_default();
    }
    // var()（css-variables-1 §3 parse 期恒有效）与整值 CSS-wide（cascade 语义）
    // gate 让位：简写名 raw 存储，读面 raw 回显。
    if value.contains("var(") || CSS_WIDE_KEYWORDS.iter().any(|k| value.eq_ignore_ascii_case(k)) {
        return String::new();
    }
    // dark 恒 false：写面无元素上下文，系统色仅接受判定、token 原文透传。
    let canon = box_shadow_specified_canonical(value, false);
    let pairs: [(&str, &str); 1] = match &canon {
        Some(s) => [("box-shadow", s.as_str())],
        None => [("box-shadow", "")],
    };
    serde_json::to_string(&pairs).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::box_shadow_shorthand_expand_json as expand;

    #[test]
    fn empty_value_returns_self_clear_pair() {
        assert_eq!(expand(""), r#"[["box-shadow",""]]"#);
        assert_eq!(expand("  "), r#"[["box-shadow",""]]"#);
    }

    #[test]
    fn csswide_and_var_yield_to_raw_storage() {
        // 空串让位：shim 回落通用写路径（简写名 raw 存储）。
        assert_eq!(expand("inherit"), "");
        assert_eq!(expand("INITIAL"), "");
        assert_eq!(expand("revert-layer"), "");
        assert_eq!(expand("1px 1px var(--shadow)"), "");
    }

    #[test]
    fn invalid_value_returns_clear_pair() {
        assert_eq!(expand("1% 2%"), r#"[["box-shadow",""]]"#);
        assert_eq!(expand("auto"), r#"[["box-shadow",""]]"#);
        assert_eq!(expand("1px"), r#"[["box-shadow",""]]"#);
        assert_eq!(expand("1px 1px -1px"), r#"[["box-shadow",""]]"#);
    }

    #[test]
    fn valid_value_returns_canonical_pair() {
        assert_eq!(expand("none"), r#"[["box-shadow","none"]]"#);
        assert_eq!(expand("4px 4px green"), r#"[["box-shadow","green 4px 4px"]]"#);
        assert_eq!(expand("inset 4px -4px 0"), r#"[["box-shadow","4px -4px 0px inset"]]"#);
        assert_eq!(
            expand("inset 1px -2px, -3px 4px red"),
            r#"[["box-shadow","1px -2px inset, red -3px 4px"]]"#
        );
    }
}
