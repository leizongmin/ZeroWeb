use super::super::*;

fn decl(property: &str, value: &str) -> MatchingDecl {
    (property.to_string(), value.to_string(), false, (0, 0, 1))
}

fn decl_important(property: &str, value: &str) -> MatchingDecl {
    (property.to_string(), value.to_string(), true, (0, 0, 1))
}

// ── margin 简写测试 ──

#[test]
fn test_margin_1_value() {
    let result = expand_one("margin", "10px", false, (0, 0, 1));
    assert_eq!(result.len(), 4);
    assert_eq!(result[0].0, "margin-top");
    assert_eq!(result[0].1, "10px");
    assert_eq!(result[1].0, "margin-right");
    assert_eq!(result[1].1, "10px");
    assert_eq!(result[2].0, "margin-bottom");
    assert_eq!(result[3].0, "margin-left");
}

#[test]
fn test_margin_2_values() {
    let result = expand_one("margin", "10px 20px", false, (0, 0, 1));
    assert_eq!(result.len(), 4);
    assert_eq!(result[0], ("margin-top".into(), "10px".into(), false, (0, 0, 1)));
    assert_eq!(result[1], ("margin-right".into(), "20px".into(), false, (0, 0, 1)));
    assert_eq!(result[2], ("margin-bottom".into(), "10px".into(), false, (0, 0, 1)));
    assert_eq!(result[3], ("margin-left".into(), "20px".into(), false, (0, 0, 1)));
}

#[test]
fn test_margin_3_values() {
    let result = expand_one("margin", "10px 20px 30px", false, (0, 0, 1));
    assert_eq!(result[0], ("margin-top".into(), "10px".into(), false, (0, 0, 1)));
    assert_eq!(result[1], ("margin-right".into(), "20px".into(), false, (0, 0, 1)));
    assert_eq!(result[2], ("margin-bottom".into(), "30px".into(), false, (0, 0, 1)));
    assert_eq!(result[3], ("margin-left".into(), "20px".into(), false, (0, 0, 1)));
}

#[test]
fn test_margin_4_values() {
    let result = expand_one("margin", "10px 20px 30px 40px", false, (0, 0, 1));
    assert_eq!(result[0], ("margin-top".into(), "10px".into(), false, (0, 0, 1)));
    assert_eq!(result[1], ("margin-right".into(), "20px".into(), false, (0, 0, 1)));
    assert_eq!(result[2], ("margin-bottom".into(), "30px".into(), false, (0, 0, 1)));
    assert_eq!(result[3], ("margin-left".into(), "40px".into(), false, (0, 0, 1)));
}

#[test]
fn test_margin_shorthand_rejects_invalid_tokens() {
    assert!(expand_one("margin", "red", false, (0, 0, 1)).is_empty());
    assert!(expand_one("margin", "thin", false, (0, 0, 1)).is_empty());

    let result = expand_one("margin", "auto -1px 10% 2px", false, (0, 0, 1));
    assert_eq!(result.len(), 4);
    assert_eq!(result[0].1, "auto");
    assert_eq!(result[1].1, "-1px");
    assert_eq!(result[2].1, "10%");

    let inherit = expand_one("margin", "inherit", false, (0, 0, 1));
    assert_eq!(inherit.len(), 4);
    assert!(inherit.iter().all(|(_, value, _, _)| value == "inherit"));
}

#[test]
fn test_margin_shorthand_accepts_spaced_math_lengths() {
    let result = expand_one("margin", "calc(1px + 2px) min(10%, 20%)", false, (0, 0, 1));
    assert_eq!(result.len(), 4);
    assert_eq!(result[0].1, "calc(1px + 2px)");
    assert_eq!(result[1].1, "min(10%, 20%)");
    assert_eq!(result[2].1, "calc(1px + 2px)");
    assert_eq!(result[3].1, "min(10%, 20%)");
}

// ── padding 简写测试 ──

#[test]
fn test_padding_1_value() {
    let result = expand_one("padding", "5px", false, (0, 0, 1));
    assert_eq!(result.len(), 4);
    assert!(result.iter().all(|(_, v, _, _)| v == "5px"));
}

#[test]
fn test_padding_2_values() {
    let result = expand_one("padding", "5px 10px", false, (0, 0, 1));
    assert_eq!(result[0].1, "5px"); // top
    assert_eq!(result[1].1, "10px"); // right
    assert_eq!(result[2].1, "5px"); // bottom
    assert_eq!(result[3].1, "10px"); // left
}

#[test]
fn test_padding_shorthand_rejects_invalid_tokens() {
    assert!(expand_one("padding", "red", false, (0, 0, 1)).is_empty());
    assert!(expand_one("padding", "auto", false, (0, 0, 1)).is_empty());
    assert!(expand_one("padding", "-1px", false, (0, 0, 1)).is_empty());
    assert!(expand_one("padding", "thin", false, (0, 0, 1)).is_empty());

    let result = expand_one("padding", "10% 2px", false, (0, 0, 1));
    assert_eq!(result.len(), 4);
    assert_eq!(result[0].1, "10%");
    assert_eq!(result[1].1, "2px");

    let inherit = expand_one("padding", "inherit", false, (0, 0, 1));
    assert_eq!(inherit.len(), 4);
    assert!(inherit.iter().all(|(_, value, _, _)| value == "inherit"));
}

#[test]
fn test_padding_shorthand_accepts_spaced_math_lengths() {
    let result = expand_one("padding", "calc(1px + 2px) clamp(1px, 2px, 3px)", false, (0, 0, 1));
    assert_eq!(result.len(), 4);
    assert_eq!(result[0].1, "calc(1px + 2px)");
    assert_eq!(result[1].1, "clamp(1px, 2px, 3px)");
    assert_eq!(result[2].1, "calc(1px + 2px)");
    assert_eq!(result[3].1, "clamp(1px, 2px, 3px)");
}

#[test]
fn test_padding_shorthand_rejects_unclosed_math_length() {
    assert!(expand_one("padding", "calc(1px + 2px 4px", false, (0, 0, 1)).is_empty());
}

// ── border-width/style/color 简写测试 ──

#[test]
fn test_border_width_shorthand() {
    let result = expand_one("border-width", "1px 2px 3px 4px", false, (0, 0, 1));
    let props: Vec<&str> = result.iter().map(|(p, _, _, _)| p.as_str()).collect();
    assert_eq!(
        props,
        vec![
            "border-top-width",
            "border-right-width",
            "border-bottom-width",
            "border-left-width"
        ]
    );
    assert_eq!(result[0].1, "1px");
    assert_eq!(result[1].1, "2px");
}

#[test]
fn test_border_style_shorthand() {
    let result = expand_one("border-style", "solid dashed", false, (0, 0, 1));
    assert_eq!(result[0].1, "solid"); // top
    assert_eq!(result[1].1, "dashed"); // right
    assert_eq!(result[2].1, "solid"); // bottom
    assert_eq!(result[3].1, "dashed"); // left
}

#[test]
fn test_border_color_shorthand() {
    let result = expand_one("border-color", "red green blue yellow", false, (0, 0, 1));
    assert_eq!(result[0].1, "red");
    assert_eq!(result[1].1, "green");
    assert_eq!(result[2].1, "blue");
    assert_eq!(result[3].1, "yellow");
}

// ── border 全写测试 ──

#[test]
fn test_border_edge_quartet_rejects_invalid_tokens() {
    assert!(expand_one("border-width", "red", false, (0, 0, 1)).is_empty());
    assert!(expand_one("border-width", "-1px", false, (0, 0, 1)).is_empty());
    assert!(expand_one("border-style", "1px", false, (0, 0, 1)).is_empty());
    assert!(expand_one("border-color", "solid", false, (0, 0, 1)).is_empty());

    let result = expand_one("border-width", "thin medium thick 2px", false, (0, 0, 1));
    assert_eq!(result.len(), 4);
    assert_eq!(result[0].1, "thin");
    assert_eq!(result[3].1, "2px");

    let inherit = expand_one("border-style", "inherit", false, (0, 0, 1));
    assert_eq!(inherit.len(), 4);
    assert!(inherit.iter().all(|(_, value, _, _)| value == "inherit"));
}

#[test]
fn test_border_all() {
    let result = expand_one("border", "1px solid red", false, (0, 0, 1));
    assert_eq!(result.len(), 12); // 4 sides × 3 props

    // 验证 top 侧
    assert_eq!(result[0].0, "border-top-width");
    assert_eq!(result[0].1, "1px");
    assert_eq!(result[1].0, "border-top-style");
    assert_eq!(result[1].1, "solid");
    assert_eq!(result[2].0, "border-top-color");
    assert_eq!(result[2].1, "red");

    // 所有侧的值应相同
    for side_start in [0, 3, 6, 9] {
        assert_eq!(result[side_start].1, "1px");
        assert_eq!(result[side_start + 1].1, "solid");
        assert_eq!(result[side_start + 2].1, "red");
    }
}

/// border 简写的 rgba 颜色含逗号后空格（标准格式）必须保持完整 token。
///
/// 此前 `parse_border_shorthand` 用 `split_whitespace()` 把 `rgba(255, 0, 0, 0.3)`
/// 拆碎，颜色退化成碎片或 currentcolor（→黑）。修复后括号感知分割保留完整 rgba。
#[test]
fn test_border_all_rgba_with_spaces_keeps_color() {
    let result = expand_one("border", "6px solid rgba(255, 0, 0, 0.3)", false, (0, 0, 1));
    // border-top-color 应为完整 rgba（非碎片 / 非 currentcolor）
    assert_eq!(result[2].0, "border-top-color");
    assert_eq!(
        result[2].1, "rgba(255, 0, 0, 0.3)",
        "spaced rgba in border shorthand must stay intact (was fragmented → black)"
    );
}

#[test]
fn test_border_all_only_width() {
    let result = expand_one("border", "2px", false, (0, 0, 1));
    assert_eq!(result.len(), 12);
    assert_eq!(result[0].1, "2px"); // top-width
    assert_eq!(result[1].1, "none"); // top-style (default)
}

#[test]
fn test_border_all_only_style() {
    let result = expand_one("border", "solid", false, (0, 0, 1));
    assert_eq!(result[0].1, "medium"); // top-width (default)
    assert_eq!(result[1].1, "solid"); // top-style
}

// ── 单边 border 简写测试 ──

#[test]
fn test_border_top_shorthand() {
    let result = expand_one("border-top", "2px dashed blue", false, (0, 0, 1));
    assert_eq!(result.len(), 3);
    assert_eq!(result[0].0, "border-top-width");
    assert_eq!(result[0].1, "2px");
    assert_eq!(result[1].0, "border-top-style");
    assert_eq!(result[1].1, "dashed");
    assert_eq!(result[2].0, "border-top-color");
    assert_eq!(result[2].1, "blue");
}

#[test]
fn test_border_right_only_style() {
    let result = expand_one("border-right", "dotted", false, (0, 0, 1));
    assert_eq!(result.len(), 3);
    assert_eq!(result[0].0, "border-right-width");
    assert_eq!(result[0].1, "medium"); // 默认宽度
    assert_eq!(result[1].0, "border-right-style");
    assert_eq!(result[1].1, "dotted");
}

#[test]
fn test_border_left_color_and_width() {
    let result = expand_one("border-left", "3px green", false, (0, 0, 1));
    assert_eq!(result[0].1, "3px"); // width
    assert_eq!(result[1].1, "none"); // style (default)
    assert_eq!(result[2].1, "green"); // color
}

// ── overflow 简写测试 ──

#[test]
fn test_overflow_shorthand() {
    let result = expand_one("overflow", "hidden", false, (0, 0, 1));
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].0, "overflow-x");
    assert_eq!(result[0].1, "hidden");
    assert_eq!(result[1].0, "overflow-y");
    assert_eq!(result[1].1, "hidden");
}

#[test]
fn test_overflow_scroll() {
    let result = expand_one("overflow", "scroll", false, (0, 0, 1));
    assert!(result.iter().all(|(_, v, _, _)| v == "scroll"));
}

// ── border-radius 简写测试 ──

#[test]
fn test_border_radius_1_value() {
    let result = expand_one("border-radius", "5px", false, (0, 0, 1));
    assert_eq!(result.len(), 4);
    assert!(result.iter().all(|(_, v, _, _)| v == "5px"));
}

#[test]
fn test_border_radius_2_values() {
    let result = expand_one("border-radius", "5px 10px", false, (0, 0, 1));
    assert_eq!(result[0].1, "5px"); // top-left
    assert_eq!(result[1].1, "10px"); // top-right
    assert_eq!(result[2].1, "5px"); // bottom-right
    assert_eq!(result[3].1, "10px"); // bottom-left
}

#[test]
fn test_border_radius_rejects_invalid_tokens() {
    assert!(expand_one("border-radius", "red", false, (0, 0, 1)).is_empty());
    assert!(expand_one("border-radius", "-1px", false, (0, 0, 1)).is_empty());
    assert!(expand_one("border-radius", "thin", false, (0, 0, 1)).is_empty());
    assert!(expand_one("border-radius", "auto", false, (0, 0, 1)).is_empty());
    let result = expand_one("border-radius", "10% 2px", false, (0, 0, 1));
    assert_eq!(result.len(), 4);
    assert_eq!(result[0].1, "10%");
    assert_eq!(result[1].1, "2px");

    let inherit = expand_one("border-radius", "inherit", false, (0, 0, 1));
    assert_eq!(inherit.len(), 4);
    assert!(inherit.iter().all(|(_, value, _, _)| value == "inherit"));
}

#[test]
fn test_border_radius_4_values() {
    let result = expand_one("border-radius", "1px 2px 3px 4px", false, (0, 0, 1));
    assert_eq!(result[0].1, "1px"); // top-left
    assert_eq!(result[1].1, "2px"); // top-right
    assert_eq!(result[2].1, "3px"); // bottom-right
    assert_eq!(result[3].1, "4px"); // bottom-left
}

// ── flex 简写测试 ──

#[test]
fn test_flex_none() {
    let result = expand_one("flex", "none", false, (0, 0, 1));
    assert_eq!(result.len(), 3);
    assert_eq!(result[0], ("flex-grow".into(), "0".into(), false, (0, 0, 1)));
    assert_eq!(result[1], ("flex-shrink".into(), "0".into(), false, (0, 0, 1)));
    assert_eq!(result[2], ("flex-basis".into(), "auto".into(), false, (0, 0, 1)));
}

#[test]
fn test_flex_auto() {
    let result = expand_one("flex", "auto", false, (0, 0, 1));
    assert_eq!(result[0].1, "1"); // grow
    assert_eq!(result[1].1, "1"); // shrink
    assert_eq!(result[2].1, "auto"); // basis
}

#[test]
fn test_flex_single_value() {
    let result = expand_one("flex", "2", false, (0, 0, 1));
    assert_eq!(result[0].1, "2"); // grow
    assert_eq!(result[1].1, "1"); // shrink (default)
    assert_eq!(result[2].1, "0%"); // basis（R2754：省略 basis→0%，对齐 Chromium）
}

#[test]
fn test_flex_two_values() {
    let result = expand_one("flex", "2 1", false, (0, 0, 1));
    assert_eq!(result[0].1, "2"); // grow
    assert_eq!(result[1].1, "1"); // shrink
    assert_eq!(result[2].1, "0%"); // basis（R2754：省略 basis→0%）
}

#[test]
fn test_flex_three_values() {
    let result = expand_one("flex", "2 1 100px", false, (0, 0, 1));
    assert_eq!(result[0].1, "2"); // grow
    assert_eq!(result[1].1, "1"); // shrink
    assert_eq!(result[2].1, "100px"); // basis
}

// ── k212：三值形逐分量文法门 ──

#[test]
/// k212：`flex: 1 0 stretch` 三值展开（stretch/parsing.html :33 目标形）——
/// grow/shrink 须 <number>，basis 位经 parse_flex_basis 文法单源（k206
/// Stretch 过门臂同源，sizing 关键字识别）。
fn k212_flex_three_values_stretch_basis() {
    let result = expand_one("flex", "1 0 stretch", false, (0, 0, 1));
    assert_eq!(result.len(), 3);
    assert_eq!(result[0], ("flex-grow".into(), "1".into(), false, (0, 0, 1)));
    assert_eq!(result[1], ("flex-shrink".into(), "0".into(), false, (0, 0, 1)));
    assert_eq!(result[2], ("flex-basis".into(), "stretch".into(), false, (0, 0, 1)));
}

#[test]
/// k212：三值文法门拒收非法形——basis 槽非文法、超分量，整条简写展开返回空
///（supports 门判伪真的堵口）。k38443 注：`||` 文法下 `stretch` 是合法 basis
/// 分量（`stretch 1 2` ≡ `1 2 stretch`，原「grow 位非 number」判读随逐位式
/// 实现作废；basis-first 复合后置形由 test_expand_flex_reorder_and_basis_zero_
/// k38443 钉）。
fn k212_flex_three_values_rejects_invalid_components() {
    // basis 位非文法（首槽 number、次槽 keyword——复合被 basis 拆分，非法）。
    assert!(expand_one("flex", "1 bogus auto", false, (0, 0, 1)).is_empty());
    // basis 位非文法。
    assert!(expand_one("flex", "1 0 bogus", false, (0, 0, 1)).is_empty());
    // 超分量仍拒（文法只有三槽；第四 number 槽横跨 basis 拆复合）。
    assert!(expand_one("flex", "1 0 auto 9", false, (0, 0, 1)).is_empty());
    // 对照：合法三值形与数字/关键字基不误伤。
    assert_eq!(expand_one("flex", "1 auto", false, (0, 0, 1)).len(), 3);
    assert_eq!(expand_one("flex", "1 0%", false, (0, 0, 1)).len(), 3);
}

// ── R3750：flex spaced math basis ──

#[test]
/// R3750：`flex: 1 calc(100px + 2em)` → grow=1, shrink=1, basis=calc(...)
///（math 函数内部空白不是组件边界；CSS Flexbox §7.2 basis 接受 <length-percentage> math）。
fn r3750_flex_two_values_spaced_math_basis() {
    let result = expand_one("flex", "1 calc(100px + 2em)", false, (0, 0, 1));
    assert_eq!(result.len(), 3);
    assert_eq!(result[0].0, "flex-grow");
    assert_eq!(result[0].1, "1");
    assert_eq!(result[1].0, "flex-shrink");
    assert_eq!(result[1].1, "1");
    assert_eq!(result[2].0, "flex-basis");
    assert_eq!(result[2].1, "calc(100px + 2em)");
}

#[test]
/// R3750：`flex: 1 1 min(200px, 50%)` 三值 spaced math basis 原样透传。
fn r3750_flex_three_values_spaced_math_basis() {
    let result = expand_one("flex", "1 1 min(200px, 50%)", false, (0, 0, 1));
    assert_eq!(result.len(), 3);
    assert_eq!(result[2].1, "min(200px, 50%)");
}

#[test]
/// R3750：未闭合 math 拒绝整条简写展开；混类型 math 由 longhand apply 拒绝
///（双值位 passthrough；k212 起三值形经逐分量文法门，math 基由 parse_flex_basis
/// 类型检查放行）。
fn r3750_flex_rejects_invalid_math_basis() {
    assert!(expand_one("flex", "1 calc(100px + 2em", false, (0, 0, 1)).is_empty());

    // 混类型 math basis：展开透传，但 longhand apply 拒绝 → flex_basis 保持初值。
    let mut style = crate::ComputedStyle::default();
    let previous = style.flex_basis.clone();
    assert!(!crate::property::apply::apply_property_value(
        &mut style,
        "flex",
        "1 clamp(100px, 5, 300px)"
    ));
    assert_eq!(style.flex_basis, previous);
}

// ── inset 简写测试 ──

#[test]
fn test_inset_1_value() {
    let result = expand_one("inset", "10px", false, (0, 0, 1));
    assert_eq!(result.len(), 4);
    assert!(result.iter().all(|(_, v, _, _)| v == "10px"));
}

#[test]
fn test_inset_4_values() {
    let result = expand_one("inset", "1px 2px 3px 4px", false, (0, 0, 1));
    assert_eq!(result[0].0, "top");
    assert_eq!(result[0].1, "1px");
    assert_eq!(result[1].0, "right");
    assert_eq!(result[1].1, "2px");
    assert_eq!(result[2].0, "bottom");
    assert_eq!(result[2].1, "3px");
    assert_eq!(result[3].0, "left");
    assert_eq!(result[3].1, "4px");
}

#[test]
fn test_inset_shorthand_accepts_spaced_math_lengths() {
    let result = expand_one("inset", "calc(1px + 2px) auto", false, (0, 0, 1));
    assert_eq!(result.len(), 4);
    assert_eq!(result[0].1, "calc(1px + 2px)");
    assert_eq!(result[1].1, "auto");
    assert_eq!(result[2].1, "calc(1px + 2px)");
    assert_eq!(result[3].1, "auto");
}

#[test]
fn test_inset_shorthand_rejects_unclosed_math_length() {
    assert!(expand_one("inset", "calc(1px + 2px auto", false, (0, 0, 1)).is_empty());
}

// ── 非简写属性测试 ──

#[test]
fn test_longhand_passthrough() {
    let result = expand_one("color", "red", false, (0, 0, 1));
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].0, "color");
    assert_eq!(result[0].1, "red");
}

#[test]
fn test_display_passthrough() {
    let result = expand_one("display", "flex", false, (0, 0, 1));
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].0, "display");
}

// ── expand_shorthands 集成测试 ──

#[test]
fn test_expand_shorthands_mixed() {
    let decls = vec![
        decl("margin", "10px"),
        decl("color", "red"),
        decl("padding", "5px 10px"),
    ];
    let result = expand_shorthands(&decls);
    // margin → 4, color → 1, padding → 4
    assert_eq!(result.len(), 9);
}

#[test]
fn test_expand_preserves_important() {
    let decls = vec![decl_important("margin", "10px")];
    let result = expand_shorthands(&decls);
    assert!(result.iter().all(|(_, _, imp, _)| *imp));
}

#[test]
fn test_expand_preserves_specificity() {
    let decls = vec![("margin".to_string(), "10px".to_string(), false, (0, 1, 0))];
    let result = expand_shorthands(&decls);
    assert!(result.iter().all(|(_, _, _, spec)| *spec == (0, 1, 0)));
}

#[test]
fn test_expand_border_preserves_important() {
    let decls = vec![decl_important("border", "1px solid red")];
    let result = expand_shorthands(&decls);
    assert_eq!(result.len(), 12);
    assert!(result.iter().all(|(_, _, imp, _)| *imp));
}

#[test]
fn test_expand_flex_preserves_important() {
    let decls = vec![decl_important("flex", "auto")];
    let result = expand_shorthands(&decls);
    assert_eq!(result.len(), 3);
    assert!(result.iter().all(|(_, _, imp, _)| *imp));
}

// 从展开结果中取出 (grow, shrink, basis)。
fn flex_parts(value: &str) -> (String, String, String) {
    let result = expand_one("flex", value, false, (0, 0, 1));
    let get = |prop: &str| -> String {
        result
            .iter()
            .find(|(p, _, _, _)| p == prop)
            .map(|(_, v, _, _)| v.clone())
            .unwrap_or_default()
    };
    (get("flex-grow"), get("flex-shrink"), get("flex-basis"))
}

#[test]
fn test_expand_flex_single_number_is_grow() {
    // 纯数字单值 → grow（CSS §7.1.1，省略 basis→0%，R2754 对齐 Chromium）
    assert_eq!(flex_parts("1"), ("1".to_string(), "1".to_string(), "0%".to_string()));
    assert_eq!(
        flex_parts("2.5"),
        ("2.5".to_string(), "1".to_string(), "0%".to_string())
    );
}

#[test]
fn test_expand_flex_single_width_is_basis() {
    // 非数字单值 → basis，grow/shrink 省略补 "1"（§7.1.1；k38443 纠正旧实现
    // grow=0，Chromium oracle `flex:100px` → `1 1 100px`）
    assert_eq!(flex_parts("50%"), ("1".to_string(), "1".to_string(), "50%".to_string()));
    assert_eq!(
        flex_parts("100px"),
        ("1".to_string(), "1".to_string(), "100px".to_string())
    );
    assert_eq!(
        flex_parts("10em"),
        ("1".to_string(), "1".to_string(), "10em".to_string())
    );
}

#[test]
fn test_expand_flex_two_numbers_are_grow_shrink() {
    // 双数字 → grow/shrink，省略 basis→0%（R2754 对齐 Chromium）
    assert_eq!(flex_parts("1 2"), ("1".to_string(), "2".to_string(), "0%".to_string()));
    assert_eq!(flex_parts("0 0"), ("0".to_string(), "0".to_string(), "0%".to_string()));
}

#[test]
fn test_expand_flex_number_then_width_is_grow_basis() {
    // 双值中次值非数字 → basis，shrink 默认 1（纠正旧位置式把宽度当 shrink 的 bug）
    assert_eq!(
        flex_parts("1 100px"),
        ("1".to_string(), "1".to_string(), "100px".to_string())
    );
    assert_eq!(
        flex_parts("0 auto"),
        ("0".to_string(), "1".to_string(), "auto".to_string())
    );
    assert_eq!(
        flex_parts("1 auto"),
        ("1".to_string(), "1".to_string(), "auto".to_string())
    );
}

#[test]
fn test_expand_flex_three_values() {
    assert_eq!(
        flex_parts("2 1 100px"),
        ("2".to_string(), "1".to_string(), "100px".to_string())
    );
    assert_eq!(
        flex_parts("0 0 auto"),
        ("0".to_string(), "0".to_string(), "auto".to_string())
    );
}

/// R5562（css-values-4 §8.1 × css-flexbox-1 §7.1.1）：grow/shrink 槽 `<number>`
/// 语境合法含 math functions——`flex: calc(infinity) 0 0px`（flex-grow-009 页形）
/// 三长手不得整条丢弃（旧裸 parse 门整条拒收 → grow 回落 0，taffy R5333 ∞ 分配臂
/// 无从触发）；`calc(1px)` 非 <number> 型不过门（三值臂整条无效、单值臂落 basis）。
#[test]
fn test_expand_flex_math_number_slots_r5562() {
    // <number> 型 math 过门透传（求值与 ∞/负值语义拒绝在长手 R5333 臂）
    assert_eq!(
        flex_parts("calc(infinity) 0 0px"),
        ("calc(infinity)".to_string(), "0".to_string(), "0px".to_string())
    );
    assert_eq!(
        flex_parts("calc(1 + 2) 1 30px"),
        ("calc(1 + 2)".to_string(), "1".to_string(), "30px".to_string())
    );
    // 单值 <number> 型 math → grow 槽（歧义按型别消解，省略 basis→0%）
    assert_eq!(
        flex_parts("calc(infinity)"),
        ("calc(infinity)".to_string(), "1".to_string(), "0%".to_string())
    );
    // 非 <number> 型 math：双 basis 槽整条无效；单值臂落 basis（<width> 语境）
    assert_eq!(
        flex_parts("calc(1px) 1 0px"),
        ("".to_string(), "".to_string(), "".to_string())
    );
    assert_eq!(
        flex_parts("calc(100px)"),
        ("1".to_string(), "1".to_string(), "calc(100px)".to_string())
    );
}

/// k38443（css-flexbox-1 §7.1 `||` 组合文法）：`<'flex-grow'> <'flex-shrink'>?`
/// 原子复合位于 basis 前或后——number 槽按出现序 → grow、shrink，非 number 槽
/// 唯一 → basis；复合横跨 basis（`1 3px 2`，flex-invalid 钉面）/ 第三 number
/// 槽（`1 2 3`）/ 双 basis 槽整条无效；裸负数拒（`<number [0,∞)>`）；basis 裸
/// 零 canonical "0px"。
#[test]
fn test_expand_flex_reorder_and_basis_zero_k38443() {
    // reorder：basis 先出（WPT flex-valid `'7% 8'` → `'8 1 7%'`）
    assert_eq!(flex_parts("7% 8"), ("8".to_string(), "1".to_string(), "7%".to_string()));
    // 三值 reorder：basis-first 复合后置（WPT flex-valid `'6px 4 5'` → `'4 5 6px'`）
    assert_eq!(
        flex_parts("6px 4 5"),
        ("4".to_string(), "5".to_string(), "6px".to_string())
    );
    // basis keyword-first 同形（原 k212 逐位判读作废）
    assert_eq!(
        flex_parts("stretch 1 2"),
        ("1".to_string(), "2".to_string(), "stretch".to_string())
    );
    // basis 裸零 canonical（WPT flex-valid `'1 2 0'` → `'1 2 0px'`）
    assert_eq!(
        flex_parts("1 2 0"),
        ("1".to_string(), "2".to_string(), "0px".to_string())
    );
    // 双 basis 槽 → 整条无效（`||` 只允许一个 basis 分量）
    assert_eq!(
        flex_parts("100px auto"),
        ("".to_string(), "".to_string(), "".to_string())
    );
    // 第三 number 槽 → 整条无效
    assert_eq!(flex_parts("1 2 3"), ("".to_string(), "".to_string(), "".to_string()));
    // 复合横跨 basis → 整条无效（WPT flex-invalid `'1 3px 2'`/`'0 0px 0'` 钉面）
    assert_eq!(flex_parts("1 3px 2"), ("".to_string(), "".to_string(), "".to_string()));
    assert_eq!(flex_parts("0 0px 0"), ("".to_string(), "".to_string(), "".to_string()));
    // 裸负数拒（`<number [0,∞)>`；WPT flex-invalid `'-2'`/`'1 -1'` 钉面）
    assert_eq!(flex_parts("-2"), ("".to_string(), "".to_string(), "".to_string()));
    assert_eq!(flex_parts("1 -1"), ("".to_string(), "".to_string(), "".to_string()));
    // stretch() 函数形（css-sizing-4 §5.2 `<'width'>` 生产，k38443 文法门
    // is_flex_basis_token 臂；WPT flex-basis-stretch-function `flex: 1
    // stretch(10px)` → `'1 1 stretch(10px)'`／`stretch(10%) 2 3` reorder 形钉面；
    // 落库 raw token，FIXME(stretch-fn) 长手通道同构补臂挂账）。
    assert_eq!(
        flex_parts("1 stretch(10px)"),
        ("1".to_string(), "1".to_string(), "stretch(10px)".to_string())
    );
    assert_eq!(
        flex_parts("stretch(10%) 2 3"),
        ("2".to_string(), "3".to_string(), "stretch(10%)".to_string())
    );
    // 函数形负内参 / 非长度内参仍拒（文法门 flex_basis_length_is_valid 同门）。
    assert_eq!(
        flex_parts("1 stretch(-10px)"),
        ("".to_string(), "".to_string(), "".to_string())
    );
    assert_eq!(
        flex_parts("1 stretch(auto)"),
        ("".to_string(), "".to_string(), "".to_string())
    );
}

// ── 辅助函数测试 ──

#[test]
fn test_parse_rect_values() {
    let (t, r, b, l) = parse_rect_values("10px").unwrap();
    assert_eq!(t, "10px");
    assert_eq!(r, "10px");
    assert_eq!(b, "10px");
    assert_eq!(l, "10px");

    let (t, r, _b, _l) = parse_rect_values("10px 20px").unwrap();
    assert_eq!(t, "10px");
    assert_eq!(r, "20px");

    let (t, r, b, l) = parse_rect_values("1 2 3 4").unwrap();
    assert_eq!(t, "1");
    assert_eq!(r, "2");
    assert_eq!(b, "3");
    assert_eq!(l, "4");
}

#[test]
fn test_parse_rect_values_invalid() {
    assert!(parse_rect_values("1 2 3 4 5").is_none());
    assert!(parse_rect_values("").is_none());
}

#[test]
fn test_is_border_style_keyword() {
    assert!(is_border_style_keyword("solid"));
    assert!(is_border_style_keyword("dashed"));
    assert!(is_border_style_keyword("none"));
    assert!(!is_border_style_keyword("red"));
    assert!(!is_border_style_keyword("10px"));
}

#[test]
fn test_looks_like_length() {
    assert!(looks_like_length("10px"));
    assert!(looks_like_length("1.5em"));
    assert!(looks_like_length("6ex"));
    assert!(looks_like_length("1Q"));
    assert!(looks_like_length("0"));
    assert!(looks_like_length("thin"));
    assert!(!looks_like_length("solid"));
    assert!(!looks_like_length("red"));
    assert!(!looks_like_length("begin"));
    assert!(!looks_like_length("auto"));
    assert!(!looks_like_length("min-content"));
    assert!(!looks_like_length("fit-content(10px)"));
    // % 不算 length——border-width/outline-width 不接受百分比
    assert!(!looks_like_length("50%"));
}

#[test]
fn test_looks_like_color() {
    assert!(looks_like_color("#fff"));
    assert!(looks_like_color("rgb(255,0,0)"));
    assert!(looks_like_color("red"));
    assert!(looks_like_color("transparent"));
    assert!(!looks_like_color("10px"));
    assert!(!looks_like_color("solid"));
    assert!(!looks_like_color("begin"));
    assert!(!looks_like_color("rgbfoo"));
}

// ── 边界条件测试 ──

#[test]
fn test_empty_value() {
    let result = expand_one("margin", "", false, (0, 0, 1));
    assert!(result.is_empty()); // 0 parts → None → empty vec
}

#[test]
fn test_too_many_values() {
    let result = expand_one("margin", "1 2 3 4 5 6", false, (0, 0, 1));
    assert!(result.is_empty()); // 6 parts → None → empty vec
}

#[test]
fn test_border_shorthand_order_independent() {
    // color before width
    let result = expand_one("border", "red 1px solid", false, (0, 0, 1));
    assert_eq!(result[0].1, "1px"); // width
    assert_eq!(result[1].1, "solid"); // style
    assert_eq!(result[2].1, "red"); // color
}

#[test]
fn test_border_shorthand_rejects_ident_ending_with_length_unit() {
    let result = expand_one("border", "begin solid red", false, (0, 0, 1));
    assert!(result.is_empty());
}

#[test]
fn test_text_emphasis_shorthand_style_only() {
    // text-emphasis: circle → text-emphasis-style: circle
    let result = expand_one("text-emphasis", "circle", false, (0, 0, 1));
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].0, "text-emphasis-style");
    assert_eq!(result[0].1, "circle");
}

#[test]
fn test_text_emphasis_shorthand_expands_color() {
    // R2523：text-emphasis: filled circle red → color + style 两条 longhand
    let result = expand_one("text-emphasis", "filled circle red", false, (0, 0, 1));
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].0, "text-emphasis-color");
    assert_eq!(result[0].1, "red");
    assert_eq!(result[1].0, "text-emphasis-style");
    assert_eq!(result[1].1, "filled circle");
}

#[test]
fn test_text_emphasis_shorthand_string() {
    // text-emphasis: "*" → style: "*"（自定义字符）
    let result = expand_one("text-emphasis", "\"*\"", false, (0, 0, 1));
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].0, "text-emphasis-style");
    assert_eq!(result[0].1, "\"*\"");
}

#[test]
fn test_text_emphasis_rejects_invalid_or_duplicate_components() {
    assert!(expand_one("text-emphasis", "red sparkle", false, (0, 0, 1)).is_empty());
    assert!(expand_one("text-emphasis", "red blue circle", false, (0, 0, 1)).is_empty());
}

#[test]
fn test_text_emphasis_wide_keyword_expands_all_longhands() {
    let result = expand_one("text-emphasis", "inherit", false, (0, 0, 1));
    assert_eq!(result.len(), 2);
    assert!(
        result
            .iter()
            .any(|(property, value, _, _)| property == "text-emphasis-style" && value == "inherit")
    );
    assert!(
        result
            .iter()
            .any(|(property, value, _, _)| property == "text-emphasis-color" && value == "inherit")
    );
}

#[test]
fn test_font_variant_rejects_unknown_or_duplicate_components() {
    assert!(expand_one("font-variant", "small-caps sparkle", false, (0, 0, 1)).is_empty());
    assert!(expand_one("font-variant", "small-caps all-small-caps", false, (0, 0, 1)).is_empty());
}

#[test]
/// R2132：简写值首尾空白守卫——值字符串首尾的空白只能来自转义（consume_declaration
/// deferred-ws 已保证无首尾空白 token），应丢弃整个简写声明（与 chromium 一致：
/// 含转义首尾空白的简写值非法）。driving：escapes-014 `background:\0020red` → `" red"`。
/// 对照：普通值无首尾空白（deferred-ws）不受影响。
fn test_shorthand_boundary_whitespace_drops_declaration() {
    // 转义产生的首部空白（`\0020red` → " red"）→ 丢弃，不剥成 "red" 误应用。
    let result = expand_one("background", " red", false, (0, 0, 1));
    assert!(result.is_empty(), "leading escape-ws should drop shorthand");

    // 转义产生的尾部空白（`red\0020` → "red "）→ 丢弃。
    let result = expand_one("background", "red ", false, (0, 0, 1));
    assert!(result.is_empty(), "trailing escape-ws should drop shorthand");

    // 对照：普通简写值无首尾空白 → 正常展开。
    let result = expand_one("background", "red", false, (0, 0, 1));
    assert_eq!(result.len(), 8);
    assert_eq!(result[0].0, "background-color");
    assert_eq!(result[0].1, "red");

    // 对照：内部空白（多 token）正常切分，不受守卫影响。
    let result = expand_one("margin", "10px 20px", false, (0, 0, 1));
    assert_eq!(result.len(), 4);
    assert_eq!(result[0].1, "10px");
    assert_eq!(result[1].1, "20px");
}

// ── R2879：background 简写 gradient+color+size 拆分（R2877 重写 + R2878 size:0 渲染器）──

#[test]
fn test_background_shorthand_gradient_color_size_split() {
    // `green linear-gradient(red,red) center / 0 0` 应拆为：
    // color=green / image=gradient / position=center / size="0 0"（旧 gradient 早返回把整串当 image）。
    let result = expand_one(
        "background",
        "green linear-gradient(red, red) center / 0 0",
        false,
        (0, 0, 1),
    );
    let map: std::collections::HashMap<&str, &str> =
        result.iter().map(|(p, v, _, _)| (p.as_str(), v.as_str())).collect();
    assert_eq!(map.get("background-color"), Some(&"green"));
    assert_eq!(map.get("background-image"), Some(&"linear-gradient(red, red)"));
    assert_eq!(map.get("background-position"), Some(&"center"));
    // bare-0 token（unitless-zero）归 size 而非 color（R2878 classify_bg_token 修正）。
    assert_eq!(map.get("background-size"), Some(&"0 0"));
}

#[test]
fn test_background_shorthand_bare_gradient_alone() {
    // 纯渐变（无 color/position/size）仍正确——image=渐变，color=transparent（默认）。
    let result = expand_one("background", "linear-gradient(green, green)", false, (0, 0, 1));
    let map: std::collections::HashMap<&str, &str> =
        result.iter().map(|(p, v, _, _)| (p.as_str(), v.as_str())).collect();
    assert_eq!(map.get("background-image"), Some(&"linear-gradient(green, green)"));
    assert_eq!(map.get("background-color"), Some(&"transparent"));
}

#[test]
fn test_background_shorthand_image_function_case_insensitive() {
    let result = expand_one("background", "red URL(\"x.jpg\")", false, (0, 0, 1));
    let map: std::collections::HashMap<&str, &str> =
        result.iter().map(|(p, v, _, _)| (p.as_str(), v.as_str())).collect();
    assert_eq!(map.get("background-color"), Some(&"red"));
    assert_eq!(map.get("background-image"), Some(&"URL(\"x.jpg\")"));
}

#[test]
fn test_background_rejects_unknown_or_duplicate_color_components() {
    assert!(expand_one("background", "sparkle", false, (0, 0, 1)).is_empty());
    assert!(expand_one("background", "red blue", false, (0, 0, 1)).is_empty());
    assert!(expand_one("background", "red sparkle", false, (0, 0, 1)).is_empty());
    assert!(expand_one("background", "center / top", false, (0, 0, 1)).is_empty());
    assert!(expand_one("background", "red url(my image.png)", false, (0, 0, 1)).is_empty());
    // css-values-5 §request-url-modifiers：尾随 ident＝unknown 修饰符容忍
    // 剥离，整条合法展开（css-values-4 时代拒）。
    assert!(!expand_one("background", "center url(\"image.png\" extra)", false, (0, 0, 1)).is_empty());

    let result = expand_one(
        "background",
        "red url(img.png) center / 10px auto no-repeat",
        false,
        (0, 0, 1),
    );
    assert_eq!(result.len(), 8);
}

#[test]
fn test_background_rejects_invalid_size_and_attachment_components() {
    assert!(expand_one("background", "cover", false, (0, 0, 1)).is_empty());
    assert!(expand_one("background", "auto", false, (0, 0, 1)).is_empty());
    assert!(expand_one("background", "fixed local red", false, (0, 0, 1)).is_empty());
    assert!(expand_one("background", "center / cover contain", false, (0, 0, 1)).is_empty());
    assert!(expand_one("background", "center / 10px 20px 30px", false, (0, 0, 1)).is_empty());
    assert!(expand_one("background", "center / 10px cover", false, (0, 0, 1)).is_empty());

    let result = expand_one("background", "center / auto 10px fixed", false, (0, 0, 1));
    let map: std::collections::HashMap<&str, &str> =
        result.iter().map(|(p, v, _, _)| (p.as_str(), v.as_str())).collect();
    assert_eq!(map.get("background-size"), Some(&"auto 10px"));
    assert_eq!(map.get("background-attachment"), Some(&"fixed"));
}

// ── R3753：background 简写 math 值组件（pos-side 与 size-side）──

#[test]
/// R3753：pos-side math `background: red min(0%, 100%) no-repeat` →
/// color=red / position=min(...) / repeat（math 内部空白/逗号不是组件边界）。
fn r3753_background_pos_side_math_value() {
    let result = expand_one("background", "red min(0%, 100%) no-repeat", false, (0, 0, 1));
    let map: std::collections::HashMap<&str, &str> =
        result.iter().map(|(p, v, _, _)| (p.as_str(), v.as_str())).collect();
    assert_eq!(map.get("background-color"), Some(&"red"));
    assert_eq!(map.get("background-position"), Some(&"min(0%, 100%)"));
    assert_eq!(map.get("background-repeat"), Some(&"no-repeat"));
}

#[test]
/// R3753：size-side math `background: url("x.png") center / min(50%, 25%) no-repeat` →
/// position=center / size=min(...)（`/` 后 math 保持一体）。
fn r3753_background_size_side_math_value() {
    let result = expand_one(
        "background",
        "url(\"x.png\") center / min(50%, 25%) no-repeat",
        false,
        (0, 0, 1),
    );
    let map: std::collections::HashMap<&str, &str> =
        result.iter().map(|(p, v, _, _)| (p.as_str(), v.as_str())).collect();
    assert_eq!(map.get("background-image"), Some(&"url(\"x.png\")"));
    assert_eq!(map.get("background-position"), Some(&"center"));
    assert_eq!(map.get("background-size"), Some(&"min(50%, 25%)"));
    assert_eq!(map.get("background-repeat"), Some(&"no-repeat"));
}

#[test]
/// R3753：未闭合 math 拒绝整条声明（fail-closed 不变）。
fn r3753_background_rejects_unclosed_math() {
    assert!(expand_one("background", "red min(0%, 100% no-repeat", false, (0, 0, 1)).is_empty());
}

#[test]
/// R4350：background 简写多层（`<bg-layer>#`）展开——逐层分类 + 逐 longhand 逗号连接。
/// color 仅末层；单层路径不受影响。driving：background-attachment-margin-root-001
/// （html 双渐变层 + `background-attachment: scroll, fixed`）此前整条简写被丢弃 → 白底。
fn r4350_background_shorthand_multi_layer() {
    let result = expand_one(
        "background",
        "linear-gradient(rgba(0,255,0,0.5), rgba(0,0,255,0.5)), linear-gradient(rgba(0,0,0,1), rgba(0,0,0,1))",
        false,
        (0, 0, 1),
    );
    assert!(!result.is_empty(), "多层简写不得整条丢弃");
    let map: std::collections::HashMap<&str, &str> =
        result.iter().map(|(p, v, _, _)| (p.as_str(), v.as_str())).collect();
    let image = map.get("background-image").copied().unwrap_or_default();
    assert!(
        image.contains("linear-gradient") && image.contains(", "),
        "image 应含两层: {image:?}"
    );
    assert_eq!(map.get("background-color"), Some(&"transparent"));
    // 层内 position/size/attachment 缺省 → 逐层默认值连接。
    assert_eq!(map.get("background-repeat"), Some(&"repeat, repeat"));
    assert_eq!(map.get("background-size"), Some(&"auto, auto"));

    // 逐层 slot 连接：attachment/size 逐层。
    let result2 = expand_one(
        "background",
        "url(\"a.png\") scroll center / 50% auto no-repeat, url(\"b.png\") fixed",
        false,
        (0, 0, 1),
    );
    assert!(!result2.is_empty());
    let map2: std::collections::HashMap<&str, &str> =
        result2.iter().map(|(p, v, _, _)| (p.as_str(), v.as_str())).collect();
    assert_eq!(map2.get("background-repeat"), Some(&"no-repeat, repeat"));
    assert_eq!(map2.get("background-position"), Some(&"center, 0% 0%"));
    assert_eq!(map2.get("background-size"), Some(&"50% auto, auto"));
    // R4350 slice 2：attachment Vec 存储 → 逐层连接。
    assert_eq!(map2.get("background-attachment"), Some(&"scroll, fixed"));
    // color 仅末层：末层无 color → transparent。
    assert_eq!(map2.get("background-color"), Some(&"transparent"));
}

#[test]
/// R4350：多层简写末层 color 提取（spec：color 仅末层）。
fn r4350_background_shorthand_multi_layer_last_color() {
    let result = expand_one(
        "background",
        "url(\"a.png\") no-repeat, red url(\"b.png\")",
        false,
        (0, 0, 1),
    );
    assert!(!result.is_empty());
    let map: std::collections::HashMap<&str, &str> =
        result.iter().map(|(p, v, _, _)| (p.as_str(), v.as_str())).collect();
    assert_eq!(map.get("background-color"), Some(&"red"));
    assert_eq!(map.get("background-repeat"), Some(&"no-repeat, repeat"));
}

#[test]
/// R4574：border-radius 斜杠形式（椭圆双轴，CSS Backgrounds §5.5）——`h / v` 两侧各自
/// 1-4 值展开后逐角配对 `<h_i> <v_i>` 长hand 双值。旧实现含 '/' 整串必败零 longhand。
fn r4574_border_radius_slash_form_expands() {
    let result = expand_one("border-radius", "40px / 30px", false, (0, 0, 1));
    assert_eq!(result.len(), 4, "斜杠形式展开 4 个长hand");
    let map: std::collections::HashMap<&str, &str> =
        result.iter().map(|(p, v, _, _)| (p.as_str(), v.as_str())).collect();
    assert_eq!(map.get("border-top-left-radius"), Some(&"40px 30px"));
    assert_eq!(map.get("border-top-right-radius"), Some(&"40px 30px"));
    assert_eq!(map.get("border-bottom-right-radius"), Some(&"40px 30px"));
    assert_eq!(map.get("border-bottom-left-radius"), Some(&"40px 30px"));
}

#[test]
/// R4574：斜杠形式多值配对——h 4 值 × v 2 值按 CSS 背景简写规则角对齐
///（tl/h0 bl/h2 ← v0、tr/h1 br/h3 ← v1）。
fn r4574_border_radius_slash_multi_value_pairing() {
    let result = expand_one("border-radius", "10px 20px 30px 40px / 5px 8px", false, (0, 0, 1));
    assert_eq!(result.len(), 4);
    let map: std::collections::HashMap<&str, &str> =
        result.iter().map(|(p, v, _, _)| (p.as_str(), v.as_str())).collect();
    assert_eq!(map.get("border-top-left-radius"), Some(&"10px 5px"));
    assert_eq!(map.get("border-top-right-radius"), Some(&"20px 8px"));
    assert_eq!(map.get("border-bottom-right-radius"), Some(&"30px 5px"));
    assert_eq!(map.get("border-bottom-left-radius"), Some(&"40px 8px"));
}

#[test]
/// R4574：calc 内部斜杠不构成简写分隔符（顶层切分括号感知）。
fn r4574_border_radius_calc_slash_not_separator() {
    let result = expand_one("border-radius", "calc(40px/2)", false, (0, 0, 1));
    let map: std::collections::HashMap<&str, &str> =
        result.iter().map(|(p, v, _, _)| (p.as_str(), v.as_str())).collect();
    assert_eq!(
        map.get("border-top-left-radius"),
        Some(&"calc(40px/2)"),
        "calc 内斜杠不切分，单值全角展开"
    );
}
