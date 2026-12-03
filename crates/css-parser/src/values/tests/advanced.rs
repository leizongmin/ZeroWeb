// Auto-generated test file — split from values.rs
use super::super::*;

#[test]
fn test_parse_tab_size_invalid() {
    assert_eq!(parse_tab_size("-1"), None);
    assert_eq!(parse_tab_size("abc"), None);
    assert_eq!(parse_tab_size(""), None);
    assert_eq!(parse_tab_size("-1px"), None);
    assert_eq!(parse_tab_size("-0.5em"), None);
    assert_eq!(parse_tab_size("50%"), None);
    assert_eq!(parse_tab_size("thin"), None);
    assert_eq!(parse_tab_size("min-content"), None);
    assert_eq!(parse_tab_size("infpx"), None);
    assert_eq!(parse_tab_size("NaNpx"), None);
    assert_eq!(parse_tab_size("1e999px"), None);
}

// ═══════════════════════════════════════════════════════════════════
// 边界条件/错误路径边缘测试
// ═══════════════════════════════════════════════════════════════════

/// 测试 eval_calc 除以零按 IEEE 产出 +∞（CSS Values 4 §10.6）
#[test]
fn test_eval_calc_divide_by_zero() {
    let expr = parse_calc("calc(10px / 0)").unwrap();
    let result = eval_calc(&expr, None);
    assert_eq!(result, Some(f64::INFINITY));
}

/// 测试 parse_length 边界条件：负值、零值、无单位非零、科学计数法
#[test]
fn test_parse_length_boundary_conditions() {
    // 负值应正常解析
    assert_eq!(parse_length("-10px"), Some(LengthValue::Px(-10.0)));
    assert_eq!(parse_length("-5em"), Some(LengthValue::Em(-5.0)));
    // 零值（无单位）应解析为 Px(0.0)
    assert_eq!(parse_length("0"), Some(LengthValue::Px(0.0)));
    // 非零无单位值应返回 None
    assert_eq!(parse_length("5"), None);
    // 未知单位应返回 None
    assert_eq!(parse_length("10abc"), None);
    // 百分比零值
    assert_eq!(parse_length("0%"), Some(LengthValue::Percentage(0.0)));
    // 负百分比
    assert_eq!(parse_length("-50%"), Some(LengthValue::Percentage(-50.0)));
    // 科学计数法解析
    assert_eq!(parse_length("1e2px"), Some(LengthValue::Px(100.0)));
    assert_eq!(parse_length("1e999px"), None);
    assert_eq!(parse_length("1e307in"), None);
}

#[test]
fn test_parse_text_decoration_thickness_rejects_negative_length() {
    assert_eq!(
        parse_text_decoration_thickness("2px"),
        Some(TextDecorationThicknessValue::Length(LengthValue::Px(2.0)))
    );
    assert_eq!(
        parse_text_decoration_thickness("4em"),
        Some(TextDecorationThicknessValue::Length(LengthValue::Em(4.0)))
    );
    assert_eq!(
        parse_text_decoration_thickness("100%"),
        Some(TextDecorationThicknessValue::Length(LengthValue::Percentage(100.0)))
    );
    assert!(matches!(
        parse_text_decoration_thickness("calc(1em)"),
        Some(TextDecorationThicknessValue::Length(LengthValue::Calc(_)))
    ));
    assert_eq!(parse_text_decoration_thickness("-1px"), None);
    assert_eq!(parse_text_decoration_thickness("-1%"), None);
    assert_eq!(parse_text_decoration_thickness("thin"), None);
    assert_eq!(parse_text_decoration_thickness("min-content"), None);
    assert_eq!(parse_text_decoration_thickness("fit-content(10px)"), None);
    assert_eq!(parse_text_decoration_thickness("infpx"), None);
    assert_eq!(parse_text_decoration_thickness("NaNpx"), None);
}

#[test]
fn test_font_settings_accept_quoted_tag_commas() {
    assert_eq!(
        parse_font_feature_settings("'a,b,' off, \"k,e,\" 2"),
        Some(FontFeatureSettingsValue::Features(vec![
            FontFeatureSetting {
                tag: *b"a,b,",
                value: 0,
            },
            FontFeatureSetting {
                tag: *b"k,e,",
                value: 2,
            },
        ]))
    );
    assert_eq!(
        parse_font_variation_settings("'w,g,' 600.7, \"s,l,\" -12"),
        Some(FontVariationSettingsValue::Settings(vec![
            FontVariationSetting {
                tag: *b"w,g,",
                value: 600.7,
            },
            FontVariationSetting {
                tag: *b"s,l,",
                value: -12.0,
            },
        ]))
    );

    assert!(parse_font_feature_settings("'liga',").is_none());
    assert!(parse_font_feature_settings(",'liga'").is_none());
    assert!(parse_font_feature_settings("'liga, 1").is_none());
    assert!(parse_font_variation_settings("'wght' 1,").is_none());
    assert!(parse_font_variation_settings(",'wght' 1").is_none());
    assert!(parse_font_variation_settings("'wght, 1").is_none());
}

/// k263（css-values-4 §10.5 math 函数可入 settings 数值/坐标位）：顶层感知
/// split——math 形内嵌函数实参逗号（`atan2(1em, 1px)`）非项分隔，font 基
/// 给定时整值可解析；顶层逗号分隔语义不回归。
/// <https://drafts.csswg.org/css-fonts-4/#font-feature-settings-prop>
#[test]
fn k263_font_settings_math_suffix_top_level_comma() {
    // math 整数位（font 基 16px：atan2(1em, 1px) → tan → 16.000…4 → round 16）。
    assert_eq!(
        parse_font_feature_settings_with_font(r#""tnum" calc(1 * tan(atan2(1em, 1px)))"#, Some(16.0)),
        Some(FontFeatureSettingsValue::Features(vec![FontFeatureSetting {
            tag: *b"tnum",
            value: 16,
        }]))
    );
    // variation 坐标位（f32 承载，不取整；eval f64→f32 就近——容差断言）。
    let fvs = parse_font_variation_settings_with_font(r#""xhgt" calc(1 * tan(atan2(1em, 1px)))"#, Some(16.0))
        .expect("fvs math suffix must parse with font basis");
    let FontVariationSettingsValue::Settings(axes) = fvs else {
        panic!("expected settings, got {fvs:?}");
    };
    assert_eq!(axes.len(), 1);
    assert_eq!(axes[0].tag, *b"xhgt");
    assert!((axes[0].value - 16.0).abs() < 1e-3, "got {}", axes[0].value);
    // 顶层逗号仍分隔多项（math 项＋字面项混排）。
    assert_eq!(
        parse_font_feature_settings_with_font(r#""tnum" calc(1 * tan(atan2(1em, 1px))), "liga""#, Some(16.0)),
        Some(FontFeatureSettingsValue::Features(vec![
            FontFeatureSetting {
                tag: *b"tnum",
                value: 16,
            },
            FontFeatureSetting {
                tag: *b"liga",
                value: 1,
            },
        ]))
    );
    // None 基保持纯字面域（math 位不可求值 → 整值 None）。
    assert!(parse_font_feature_settings(r#""tnum" calc(1 * tan(atan2(1em, 1px)))"#).is_none());
}

/// 测试 parse_color 边界条件：无效十六进制长度、超出范围的 rgb 分量、空 hwb
#[test]
fn test_parse_color_edge_cases() {
    // 无效十六进制长度（2、5、7 位）应返回 None
    assert_eq!(parse_color("#12"), None);
    assert_eq!(parse_color("#12345"), None);
    assert_eq!(parse_color("#1234567"), None);
    // 仅 # 号应返回 None
    assert_eq!(parse_color("#"), None);
    // rgb 超出范围的分量（>255）应被 clamp
    let result = parse_color("rgb(300, -10, 128)");
    assert!(result.is_some());
    match result {
        Some(ColorValue::Rgba(r, g, b, _)) => {
            assert_eq!(r, 255); // 300 被钳制到 255
            assert_eq!(g, 0); // -10 被钳制到 0
            assert_eq!(b, 128);
        }
        _ => panic!("expected Rgba"),
    }
    // rgb 只有 2 个分量应返回 None
    assert_eq!(parse_color("rgb(255, 0)"), None);
    // hwb() 无效格式（缺少参数）应返回 None
    assert_eq!(parse_color("hwb(120 50%)"), None);
}

/// 测试 parse_opacity 边界条件：0、1、超出范围值、百分比边界
#[test]
fn test_parse_opacity_boundary() {
    // 0.0 和 1.0 边界
    assert_eq!(parse_opacity("0"), Some(0.0));
    assert_eq!(parse_opacity("1"), Some(1.0));
    assert_eq!(parse_opacity("0.0"), Some(0.0));
    assert_eq!(parse_opacity("1.0"), Some(1.0));
    // 超出范围值应被 clamp
    assert_eq!(parse_opacity("-0.5"), Some(0.0));
    assert_eq!(parse_opacity("2.0"), Some(1.0));
    // 百分比边界
    assert_eq!(parse_opacity("0%"), Some(0.0));
    assert_eq!(parse_opacity("100%"), Some(1.0));
    assert_eq!(parse_opacity("150%"), Some(1.0));
    assert_eq!(parse_opacity("-10%"), Some(0.0));
    // 非法输入
    assert_eq!(parse_opacity("abc"), None);
    assert_eq!(parse_opacity(""), None);
    assert_eq!(parse_opacity("inf"), None);
    assert_eq!(parse_opacity("-inf"), None);
    assert_eq!(parse_opacity("NaN"), None);
    assert_eq!(parse_opacity("inf%"), None);
}

/// 测试 parse_var 边界条件：空名称、回退值为空、嵌套 var
#[test]
fn test_parse_var_edge_cases() {
    // 基本解析带回退值
    let result = parse_var("var(--color, red)").unwrap();
    assert_eq!(result.name, "--color");
    assert_eq!(result.fallback, Some("red".to_string()));
    // 仅名称，无回退
    let result = parse_var("var(--spacing)").unwrap();
    assert_eq!(result.name, "--spacing");
    assert_eq!(result.fallback, None);
    // 不以 var( 开头应返回 None
    assert_eq!(parse_var("calc(10px)"), None);
    // 空字符串应返回 None
    assert_eq!(parse_var(""), None);
    // 缺少右括号应返回 None
    assert_eq!(parse_var("var(--color"), None);
    // CSS Variables: var() 的第一个参数必须是 custom property name（--*）。
    assert_eq!(parse_var("var(color, red)"), None);
    assert_eq!(parse_var("var(, red)"), None);
    assert_eq!(parse_var("var(--color blue, red)"), None);
    assert_eq!(parse_var("var(--color(), red)"), None);
    // CSS Values §4：函数名大小写不敏感（VAR/Var ≡ var）；自定义属性名大小写敏感（保持原样）。
    let result = parse_var("VAR(--color, red)").unwrap();
    assert_eq!(result.name, "--color");
    assert_eq!(result.fallback, Some("red".to_string()));
    let result = parse_var("Var(--MIXED-Case)").unwrap();
    assert_eq!(result.name, "--MIXED-Case");
}

// ── break-inside 测试 ──

#[test]
fn test_parse_break_inside_valid() {
    assert_eq!(parse_break_inside("auto"), Some(BreakInsideValue::Auto));
    assert_eq!(parse_break_inside("avoid"), Some(BreakInsideValue::Avoid));
    assert_eq!(parse_break_inside("avoid-page"), Some(BreakInsideValue::AvoidPage));
    assert_eq!(parse_break_inside("avoid-column"), Some(BreakInsideValue::AvoidColumn));
}

#[test]
fn test_parse_break_inside_case_insensitive() {
    assert_eq!(parse_break_inside("AVOID"), Some(BreakInsideValue::Avoid));
    assert_eq!(parse_break_inside("  Avoid-Page  "), Some(BreakInsideValue::AvoidPage));
}

#[test]
fn test_parse_break_inside_invalid() {
    assert_eq!(parse_break_inside("column"), None);
    assert_eq!(parse_break_inside("page"), None);
    assert_eq!(parse_break_inside("invalid"), None);
    assert_eq!(parse_break_inside(""), None);
}

// ── break-before / break-after 测试 ──

#[test]
fn test_parse_break_before_valid() {
    assert_eq!(parse_break_before("auto"), Some(BreakValue::Auto));
    assert_eq!(parse_break_before("avoid"), Some(BreakValue::Avoid));
    assert_eq!(parse_break_before("column"), Some(BreakValue::Column));
    assert_eq!(parse_break_before("page"), Some(BreakValue::Page));
    assert_eq!(parse_break_before("avoid-page"), Some(BreakValue::AvoidPage));
    assert_eq!(parse_break_before("avoid-column"), Some(BreakValue::AvoidColumn));
}

#[test]
fn test_parse_break_after_valid() {
    assert_eq!(parse_break_after("auto"), Some(BreakValue::Auto));
    assert_eq!(parse_break_after("avoid"), Some(BreakValue::Avoid));
    assert_eq!(parse_break_after("column"), Some(BreakValue::Column));
    assert_eq!(parse_break_after("page"), Some(BreakValue::Page));
    assert_eq!(parse_break_after("avoid-page"), Some(BreakValue::AvoidPage));
    assert_eq!(parse_break_after("avoid-column"), Some(BreakValue::AvoidColumn));
}

#[test]
fn test_parse_break_before_after_invalid() {
    assert_eq!(parse_break_before("always"), None);
    assert_eq!(parse_break_before("invalid"), None);
    // css-break-3 §property-index：left/right/recto/verso 是 break-after 合法值
    //（parse_layout 富文法为活实现——旧 parse_basic 文法期望过期钉修正）。
    // https://drafts.csswg.org/css-break-3/#break-values
    assert_eq!(parse_break_after("left"), Some(BreakValue::Left));
    assert_eq!(parse_break_after(""), None);
}

// ── column-rule-width 测试 ──

#[test]
fn test_parse_column_rule_width_keywords() {
    assert_eq!(parse_column_rule_width("medium"), Some(ColumnRuleWidthValue::Medium));
    assert_eq!(parse_column_rule_width("thin"), Some(ColumnRuleWidthValue::Thin));
    assert_eq!(parse_column_rule_width("thick"), Some(ColumnRuleWidthValue::Thick));
}

#[test]
fn test_parse_column_rule_width_length() {
    assert_eq!(
        parse_column_rule_width("2px"),
        Some(ColumnRuleWidthValue::Length(LengthValue::Px(2.0)))
    );
    assert_eq!(
        parse_column_rule_width("0.5em"),
        Some(ColumnRuleWidthValue::Length(LengthValue::Em(0.5)))
    );
}

#[test]
fn test_parse_column_rule_width_invalid() {
    assert_eq!(parse_column_rule_width("invalid"), None);
    assert_eq!(parse_column_rule_width(""), None);
    assert_eq!(parse_column_rule_width("-1px"), None);
    assert_eq!(parse_column_rule_width("-0.5em"), None);
}

#[test]
fn test_parse_column_width_invalid_consumer_grammar() {
    assert_eq!(parse_column_width("-1px"), None);
    assert_eq!(parse_column_width("-0.5em"), None);
    assert_eq!(parse_column_width("50%"), None);
    assert_eq!(parse_column_width("thin"), None);
    assert_eq!(parse_column_width("min-content"), None);
}

// ── column-rule-style 测试 ──

#[test]
fn test_parse_column_rule_style_all_values() {
    assert_eq!(parse_column_rule_style("none"), Some(ColumnRuleStyleValue::None));
    assert_eq!(parse_column_rule_style("hidden"), Some(ColumnRuleStyleValue::Hidden));
    assert_eq!(parse_column_rule_style("dotted"), Some(ColumnRuleStyleValue::Dotted));
    assert_eq!(parse_column_rule_style("dashed"), Some(ColumnRuleStyleValue::Dashed));
    assert_eq!(parse_column_rule_style("solid"), Some(ColumnRuleStyleValue::Solid));
    assert_eq!(parse_column_rule_style("double"), Some(ColumnRuleStyleValue::Double));
    assert_eq!(parse_column_rule_style("groove"), Some(ColumnRuleStyleValue::Groove));
    assert_eq!(parse_column_rule_style("ridge"), Some(ColumnRuleStyleValue::Ridge));
    assert_eq!(parse_column_rule_style("inset"), Some(ColumnRuleStyleValue::Inset));
    assert_eq!(parse_column_rule_style("outset"), Some(ColumnRuleStyleValue::Outset));
}

#[test]
fn test_parse_column_rule_style_case_insensitive() {
    assert_eq!(parse_column_rule_style("SOLID"), Some(ColumnRuleStyleValue::Solid));
    assert_eq!(
        parse_column_rule_style("  Dotted  "),
        Some(ColumnRuleStyleValue::Dotted)
    );
}

#[test]
fn test_parse_column_rule_style_invalid() {
    assert_eq!(parse_column_rule_style("invalid"), None);
    assert_eq!(parse_column_rule_style(""), None);
}

// ── Appearance 测试 ──

#[test]
fn test_parse_appearance_none() {
    assert_eq!(parse_appearance("none"), Some(AppearanceValue::None));
}

#[test]
fn test_parse_appearance_auto() {
    assert_eq!(parse_appearance("auto"), Some(AppearanceValue::Auto));
}

#[test]
fn test_parse_appearance_widgets() {
    assert_eq!(parse_appearance("button"), Some(AppearanceValue::Button));
    assert_eq!(parse_appearance("checkbox"), Some(AppearanceValue::Checkbox));
    assert_eq!(parse_appearance("listbox"), Some(AppearanceValue::Listbox));
    assert_eq!(parse_appearance("menulist"), Some(AppearanceValue::Menulist));
    assert_eq!(parse_appearance("meter"), Some(AppearanceValue::Meter));
    assert_eq!(parse_appearance("progress-bar"), Some(AppearanceValue::ProgressBar));
    assert_eq!(parse_appearance("push-button"), Some(AppearanceValue::PushButton));
    assert_eq!(parse_appearance("radio"), Some(AppearanceValue::Radio));
    assert_eq!(parse_appearance("searchfield"), Some(AppearanceValue::Searchfield));
    assert_eq!(
        parse_appearance("slider-horizontal"),
        Some(AppearanceValue::SliderHorizontal)
    );
    assert_eq!(parse_appearance("square-button"), Some(AppearanceValue::SquareButton));
    assert_eq!(parse_appearance("textarea"), Some(AppearanceValue::Textarea));
    assert_eq!(parse_appearance("textfield"), Some(AppearanceValue::Textfield));
}

#[test]
fn test_parse_appearance_case_insensitive() {
    assert_eq!(parse_appearance("NONE"), Some(AppearanceValue::None));
    assert_eq!(parse_appearance("  Auto  "), Some(AppearanceValue::Auto));
    assert_eq!(parse_appearance("BUTTON"), Some(AppearanceValue::Button));
}

#[test]
fn test_parse_appearance_invalid() {
    assert_eq!(parse_appearance("invalid"), None);
    assert_eq!(parse_appearance(""), None);
}

// ── AccentColor 测试 ──

#[test]
fn test_parse_accent_color_auto() {
    assert_eq!(parse_accent_color("auto"), Some(AccentColorValue::Auto));
}

#[test]
fn test_parse_accent_color_named() {
    assert_eq!(
        parse_accent_color("red"),
        Some(AccentColorValue::Color(ColorValue::Rgba(255, 0, 0, 255)))
    );
    assert_eq!(
        parse_accent_color("blue"),
        Some(AccentColorValue::Color(ColorValue::Rgba(0, 0, 255, 255)))
    );
}

#[test]
fn test_parse_accent_color_hex() {
    assert_eq!(
        parse_accent_color("#ff0000"),
        Some(AccentColorValue::Color(ColorValue::Rgba(255, 0, 0, 255)))
    );
    assert_eq!(
        parse_accent_color("#0f0"),
        Some(AccentColorValue::Color(ColorValue::Rgba(0, 255, 0, 255)))
    );
}

#[test]
fn test_parse_accent_color_rgb() {
    let result = parse_accent_color("rgb(100, 200, 50)");
    assert!(result.is_some());
    match result.unwrap() {
        AccentColorValue::Color(ColorValue::Rgba(r, g, b, a)) => {
            assert_eq!(r, 100);
            assert_eq!(g, 200);
            assert_eq!(b, 50);
            assert_eq!(a, 255);
        }
        _ => panic!("expected Color variant"),
    }
}

#[test]
fn test_parse_accent_color_invalid() {
    assert_eq!(parse_accent_color("not-a-color"), None);
    assert_eq!(parse_accent_color(""), None);
}

// ── CaretColor 测试 ──

#[test]
fn test_parse_caret_color_auto() {
    assert_eq!(parse_caret_color("auto", false), Some(CaretColorValue::Auto));
}

#[test]
fn test_parse_caret_color_named() {
    assert_eq!(
        parse_caret_color("green", false),
        Some(CaretColorValue::Color(ColorValue::Rgba(0, 128, 0, 255)))
    );
}

#[test]
fn test_parse_caret_color_hex() {
    assert_eq!(
        parse_caret_color("#abcdef", false),
        Some(CaretColorValue::Color(ColorValue::Rgba(0xAB, 0xCD, 0xEF, 255)))
    );
}

#[test]
fn test_parse_caret_color_transparent() {
    assert_eq!(
        parse_caret_color("transparent", false),
        Some(CaretColorValue::Color(ColorValue::Transparent))
    );
}

#[test]
fn test_parse_caret_color_invalid() {
    assert_eq!(parse_caret_color("not-a-color", false), None);
    assert_eq!(parse_caret_color("", false), None);
}

// ── caret-color 两值形式（css-ui-4 §5.2.2，R5383）──

#[test]
fn test_parse_caret_color_two_value() {
    assert_eq!(
        parse_caret_color("black white", false),
        Some(CaretColorValue::TwoValue(
            Box::new(CaretColorValue::Color(ColorValue::Rgba(0, 0, 0, 255))),
            Box::new(CaretColorValue::Color(ColorValue::Rgba(255, 255, 255, 255)))
        ))
    );
}

#[test]
fn test_parse_caret_color_two_value_auto_forms() {
    // 第一值 auto（caret-color: auto white）与第二值 auto（black auto）均合法。
    assert_eq!(
        parse_caret_color("auto white", false),
        Some(CaretColorValue::TwoValue(
            Box::new(CaretColorValue::Auto),
            Box::new(CaretColorValue::Color(ColorValue::Rgba(255, 255, 255, 255)))
        ))
    );
    assert_eq!(
        parse_caret_color("black auto", false),
        Some(CaretColorValue::TwoValue(
            Box::new(CaretColorValue::Color(ColorValue::Rgba(0, 0, 0, 255))),
            Box::new(CaretColorValue::Auto)
        ))
    );
}

#[test]
fn test_parse_caret_color_two_value_invalid() {
    // 三值非法；第二值非颜色/auto 非法。
    assert_eq!(parse_caret_color("red green blue", false), None);
    assert_eq!(parse_caret_color("red bogus", false), None);
}

// ── caret-shape（css-ui-4 §5.2.3，R5383）──

#[test]
fn test_parse_caret_shape_all_values() {
    assert_eq!(parse_caret_shape("auto"), Some(CaretShapeValue::Auto));
    assert_eq!(parse_caret_shape("bar"), Some(CaretShapeValue::Bar));
    assert_eq!(parse_caret_shape("block"), Some(CaretShapeValue::Block));
    assert_eq!(parse_caret_shape("underscore"), Some(CaretShapeValue::Underscore));
    // 大小写不敏感（CSS 关键字 ASCII case-insensitive）。
    assert_eq!(parse_caret_shape("BLOCK"), Some(CaretShapeValue::Block));
}

#[test]
fn test_parse_caret_shape_invalid() {
    assert_eq!(parse_caret_shape("none"), None);
    assert_eq!(parse_caret_shape(""), None);
    assert_eq!(parse_caret_shape("block bar"), None);
}

// ── MixBlendMode 测试 ──

#[test]
fn test_parse_mix_blend_mode_normal() {
    assert_eq!(parse_mix_blend_mode("normal"), Some(MixBlendModeValue::Normal));
}

#[test]
fn test_parse_mix_blend_mode_all_values() {
    assert_eq!(parse_mix_blend_mode("multiply"), Some(MixBlendModeValue::Multiply));
    assert_eq!(parse_mix_blend_mode("screen"), Some(MixBlendModeValue::Screen));
    assert_eq!(parse_mix_blend_mode("overlay"), Some(MixBlendModeValue::Overlay));
    assert_eq!(parse_mix_blend_mode("darken"), Some(MixBlendModeValue::Darken));
    assert_eq!(parse_mix_blend_mode("lighten"), Some(MixBlendModeValue::Lighten));
    assert_eq!(parse_mix_blend_mode("color-dodge"), Some(MixBlendModeValue::ColorDodge));
    assert_eq!(parse_mix_blend_mode("color-burn"), Some(MixBlendModeValue::ColorBurn));
    assert_eq!(parse_mix_blend_mode("hard-light"), Some(MixBlendModeValue::HardLight));
    assert_eq!(parse_mix_blend_mode("soft-light"), Some(MixBlendModeValue::SoftLight));
    assert_eq!(parse_mix_blend_mode("difference"), Some(MixBlendModeValue::Difference));
    assert_eq!(parse_mix_blend_mode("exclusion"), Some(MixBlendModeValue::Exclusion));
    assert_eq!(parse_mix_blend_mode("hue"), Some(MixBlendModeValue::Hue));
    assert_eq!(parse_mix_blend_mode("saturation"), Some(MixBlendModeValue::Saturation));
    assert_eq!(parse_mix_blend_mode("color"), Some(MixBlendModeValue::Color));
    assert_eq!(parse_mix_blend_mode("luminosity"), Some(MixBlendModeValue::Luminosity));
}

#[test]
fn test_parse_mix_blend_mode_case_insensitive() {
    assert_eq!(parse_mix_blend_mode("NORMAL"), Some(MixBlendModeValue::Normal));
    assert_eq!(parse_mix_blend_mode("  Multiply  "), Some(MixBlendModeValue::Multiply));
    assert_eq!(parse_mix_blend_mode("COLOR-DODGE"), Some(MixBlendModeValue::ColorDodge));
}

#[test]
fn test_parse_mix_blend_mode_invalid() {
    assert_eq!(parse_mix_blend_mode("invalid"), None);
    assert_eq!(parse_mix_blend_mode(""), None);
    assert_eq!(parse_mix_blend_mode("inherit"), None);
}

// ── ScrollbarWidth 测试 ──

#[test]
fn test_parse_scrollbar_width_auto() {
    assert_eq!(parse_scrollbar_width("auto"), Some(ScrollbarWidthValue::Auto));
}

#[test]
fn test_parse_scrollbar_width_thin() {
    assert_eq!(parse_scrollbar_width("thin"), Some(ScrollbarWidthValue::Thin));
}

#[test]
fn test_parse_scrollbar_width_none() {
    assert_eq!(parse_scrollbar_width("none"), Some(ScrollbarWidthValue::None));
}

#[test]
fn test_parse_scrollbar_width_case_insensitive() {
    assert_eq!(parse_scrollbar_width("AUTO"), Some(ScrollbarWidthValue::Auto));
    assert_eq!(parse_scrollbar_width("  Thin  "), Some(ScrollbarWidthValue::Thin));
    assert_eq!(parse_scrollbar_width("NONE"), Some(ScrollbarWidthValue::None));
}

#[test]
fn test_parse_scrollbar_width_invalid() {
    assert_eq!(parse_scrollbar_width("thick"), None);
    assert_eq!(parse_scrollbar_width(""), None);
}

// ── ScrollbarGutter 测试 ──

#[test]
fn test_parse_scrollbar_gutter_auto() {
    assert_eq!(parse_scrollbar_gutter("auto"), Some(ScrollbarGutterValue::Auto));
}

#[test]
fn test_parse_scrollbar_gutter_stable() {
    assert_eq!(parse_scrollbar_gutter("stable"), Some(ScrollbarGutterValue::Stable));
}

#[test]
fn test_parse_scrollbar_gutter_stable_both_edges() {
    assert_eq!(
        parse_scrollbar_gutter("stable both-edges"),
        Some(ScrollbarGutterValue::StableBothEdges)
    );
}

#[test]
fn test_parse_scrollbar_gutter_case_insensitive() {
    assert_eq!(parse_scrollbar_gutter("AUTO"), Some(ScrollbarGutterValue::Auto));
    assert_eq!(parse_scrollbar_gutter("  Stable  "), Some(ScrollbarGutterValue::Stable));
    assert_eq!(
        parse_scrollbar_gutter("STABLE BOTH-EDGES"),
        Some(ScrollbarGutterValue::StableBothEdges)
    );
}

#[test]
fn test_parse_scrollbar_gutter_invalid() {
    assert_eq!(parse_scrollbar_gutter("both"), None);
    assert_eq!(parse_scrollbar_gutter("both-edges"), None);
    assert_eq!(parse_scrollbar_gutter(""), None);
    assert_eq!(parse_scrollbar_gutter("invalid"), None);
}

// ── text-wrap 解析测试 ──

#[test]
fn test_parse_text_wrap_wrap() {
    assert_eq!(parse_text_wrap("wrap"), Some(TextWrapValue::Wrap));
}

#[test]
fn test_parse_text_wrap_nowrap() {
    assert_eq!(parse_text_wrap("nowrap"), Some(TextWrapValue::Nowrap));
}

#[test]
fn test_parse_text_wrap_balance() {
    assert_eq!(parse_text_wrap("balance"), Some(TextWrapValue::Balance));
}

#[test]
fn test_parse_text_wrap_pretty() {
    assert_eq!(parse_text_wrap("pretty"), Some(TextWrapValue::Pretty));
}

#[test]
fn test_parse_text_wrap_stable() {
    assert_eq!(parse_text_wrap("stable"), Some(TextWrapValue::Stable));
}

#[test]
fn test_parse_text_wrap_case_insensitive() {
    assert_eq!(parse_text_wrap("Wrap"), Some(TextWrapValue::Wrap));
    assert_eq!(parse_text_wrap("NOWRAP"), Some(TextWrapValue::Nowrap));
    assert_eq!(parse_text_wrap("Balance"), Some(TextWrapValue::Balance));
}

#[test]
fn test_parse_text_wrap_invalid() {
    assert_eq!(parse_text_wrap("invalid"), None);
    assert_eq!(parse_text_wrap(""), None);
    assert_eq!(parse_text_wrap("auto"), None);
}

// ── hyphens 解析测试 ──

#[test]
fn test_parse_hyphens_none() {
    assert_eq!(parse_hyphens("none"), Some(HyphensValue::None));
}

#[test]
fn test_parse_hyphens_manual() {
    assert_eq!(parse_hyphens("manual"), Some(HyphensValue::Manual));
}

#[test]
fn test_parse_hyphens_auto() {
    assert_eq!(parse_hyphens("auto"), Some(HyphensValue::Auto));
}

#[test]
fn test_parse_hyphens_case_insensitive() {
    assert_eq!(parse_hyphens("None"), Some(HyphensValue::None));
    assert_eq!(parse_hyphens("MANUAL"), Some(HyphensValue::Manual));
    assert_eq!(parse_hyphens("Auto"), Some(HyphensValue::Auto));
}

#[test]
fn test_parse_hyphens_invalid() {
    assert_eq!(parse_hyphens("invalid"), None);
    assert_eq!(parse_hyphens(""), None);
    assert_eq!(parse_hyphens("all"), None);
}

// ── line-clamp 解析测试 ──

#[test]
fn test_parse_line_clamp_none() {
    assert_eq!(parse_line_clamp("none"), Some(LineClampValue::None));
}

#[test]
fn test_parse_line_clamp_count() {
    assert_eq!(parse_line_clamp("3"), Some(LineClampValue::Count(3)));
    assert_eq!(parse_line_clamp("1"), Some(LineClampValue::Count(1)));
    assert_eq!(parse_line_clamp("10"), Some(LineClampValue::Count(10)));
}

#[test]
fn test_parse_line_clamp_case_insensitive() {
    assert_eq!(parse_line_clamp("None"), Some(LineClampValue::None));
    assert_eq!(parse_line_clamp("NONE"), Some(LineClampValue::None));
}

#[test]
fn test_parse_line_clamp_invalid() {
    assert_eq!(parse_line_clamp("0"), None);
    assert_eq!(parse_line_clamp("-1"), None);
    assert_eq!(parse_line_clamp("1.5"), None);
    assert_eq!(parse_line_clamp(""), None);
}

/// R3766：`line-clamp: auto` 合法（css-overflow-4），ASCII 大小写不敏感。
#[test]
fn test_parse_line_clamp_auto() {
    assert_eq!(parse_line_clamp("auto"), Some(LineClampValue::Auto));
    assert_eq!(parse_line_clamp("AUTO"), Some(LineClampValue::Auto));
}

// ── background-image 解析测试 ──

#[test]
fn test_parse_background_image_none() {
    assert_eq!(parse_background_image("none"), Some(BackgroundImageValue::None));
}

#[test]
fn test_parse_background_image_url() {
    assert_eq!(
        parse_background_image("url(image.png)"),
        Some(BackgroundImageValue::Url("image.png".to_string()))
    );
}

#[test]
fn test_parse_background_image_url_quoted() {
    assert_eq!(
        parse_background_image("url(\"image.png\")"),
        Some(BackgroundImageValue::Url("image.png".to_string()))
    );
    assert_eq!(
        parse_background_image("url('image.png')"),
        Some(BackgroundImageValue::Url("image.png".to_string()))
    );
    assert_eq!(
        parse_background_image("url(\"my image.png\")"),
        Some(BackgroundImageValue::Url("my image.png".to_string()))
    );
}

// R5021：filter(<image>, <filter-value-list>?) 图像函数（filter-effects-1
// #FilterCSSImageValue）——顶层逗号分参（渐变内逗号不越级）、image 递归、
// filter 列表复用 filter 属性语法。
#[test]
fn test_parse_background_image_filter_function() {
    use crate::values::FilterValue;
    // 渐变 + 单滤镜（filter-function-linear-gradient 案形态）
    match parse_background_image("filter(linear-gradient(red, orange), invert(1))") {
        Some(BackgroundImageValue::Filtered { image, filters }) => {
            assert_eq!(
                *image,
                BackgroundImageValue::Gradient(parse_gradient("linear-gradient(red, orange)").unwrap())
            );
            assert_eq!(filters, vec![FilterValue::Invert(1.0)]);
        }
        other => panic!("filter() image function not parsed: {other:?}"),
    }
    // 嵌套滤镜参数内的空格（drop-shadow 四参）+ 多滤镜列表
    match parse_background_image("filter(url(a.png), drop-shadow(50px 0 0 green) blur(2px))") {
        Some(BackgroundImageValue::Filtered { image, filters }) => {
            assert_eq!(*image, BackgroundImageValue::Url("a.png".to_string()));
            assert_eq!(filters.len(), 2);
        }
        other => panic!("multi-filter list not parsed: {other:?}"),
    }
    // 单参形态 filter(<image>)：无滤镜
    match parse_background_image("filter(linear-gradient(red, blue))") {
        Some(BackgroundImageValue::Filtered { image, filters }) => {
            assert!(matches!(*image, BackgroundImageValue::Gradient(_)));
            assert!(filters.is_empty());
        }
        other => panic!("single-arg filter() not parsed: {other:?}"),
    }
    // <image> 不含 none；大小写不敏感
    assert_eq!(parse_background_image("filter(none, invert(1))"), None);
    assert!(matches!(
        parse_background_image("FILTER(linear-gradient(red, blue), invert(0.5))"),
        Some(BackgroundImageValue::Filtered { .. })
    ));
}

// R5022：content 的 filter() 图像函数——content 接受 <image>，filter() 为其函数形态
//（filter-effects-1 #FilterCSSImageValue；内层限 url/gradient/filter）。
#[test]
fn test_parse_content_filter_function() {
    use crate::values::ContentValue;
    // url 内层 + drop-shadow（filter-function-001 案形态）
    match parse_content("filter(url(resources/green.png), drop-shadow(50px 0 0 green))") {
        Some(ContentValue::Filtered { image, filters }) => {
            assert_eq!(*image, ContentValue::Url("resources/green.png".to_string()));
            assert_eq!(filters.len(), 1);
        }
        other => panic!("content filter() url-inner not parsed: {other:?}"),
    }
    // 非图像内层拒收（counter 非 <image>）
    assert_eq!(parse_content("filter(counter(c), invert(1))"), None);
    // 大小写不敏感
    assert!(matches!(
        parse_content("FILTER(url(a.png), blur(2px))"),
        Some(ContentValue::Filtered { .. })
    ));
}

// R5024：border-image-source 的 filter() 图像函数（filter-effects-1
// #FilterCSSImageValue）——内层递归走 border-image-source 语法（url/gradient/filter）。
#[test]
fn test_parse_border_image_source_filter_function() {
    use crate::values::FilterValue;
    // url 内层 + drop-shadow（filter-function-002 border-image 案形态）
    match parse_border_image_source("filter(url(resources/green.png), drop-shadow(50px 0 0 green))") {
        Some(BorderImageSourceValue::Filtered { image, filters }) => {
            assert_eq!(*image, BorderImageSourceValue::Url("resources/green.png".to_string()));
            match filters[..] {
                [FilterValue::DropShadow(x, y, blur, _)] => {
                    assert_eq!((x, y, blur), (50.0, 0.0, 0.0));
                }
                ref other => panic!("expected single drop-shadow, got {other:?}"),
            }
        }
        other => panic!("border-image filter() not parsed: {other:?}"),
    }
    // 渐变内层（逗号不越级）+ 单参形态无滤镜
    assert!(matches!(
        parse_border_image_source("filter(linear-gradient(red, orange), invert(1))"),
        Some(BorderImageSourceValue::Filtered { .. })
    ));
    match parse_border_image_source("filter(url(a.png))") {
        Some(BorderImageSourceValue::Filtered { image, filters }) => {
            assert_eq!(*image, BorderImageSourceValue::Url("a.png".to_string()));
            assert!(filters.is_empty());
        }
        other => panic!("single-arg border-image filter() not parsed: {other:?}"),
    }
    // <image> 不含 none；非图像函数拒收
    assert_eq!(parse_border_image_source("filter(none, invert(1))"), None);
    assert_eq!(parse_border_image_source("filter(invalid)"), None);
}

#[test]
fn test_parse_background_image_url_with_path() {
    assert_eq!(
        parse_background_image("url(/path/to/image.png)"),
        Some(BackgroundImageValue::Url("/path/to/image.png".to_string()))
    );
}

#[test]
fn test_parse_background_image_case_insensitive() {
    assert_eq!(parse_background_image("NONE"), Some(BackgroundImageValue::None));
    assert_eq!(parse_background_image("None"), Some(BackgroundImageValue::None));
}

#[test]
fn test_parse_background_image_invalid() {
    assert_eq!(parse_background_image(""), None);
    assert_eq!(parse_background_image("invalid"), None);
    assert_eq!(parse_background_image("url()"), None);
    assert_eq!(parse_background_image("url(my image.png)"), None);
    // css-values-5 §request-url-modifiers：尾随 ident＝unknown 修饰符
    // 容忍剥离，合法（css-values-4 时代整条拒）。
    assert!(parse_background_image("url(\"image.png\" extra)").is_some());
    assert!(parse_background_image("url('image.png' extra)").is_some());
    assert_eq!(parse_background_image("url(\"image.png)"), None);
    // 无引号含引号内文（css-syntax url-token 字符集违例）仍拒。
    assert_eq!(parse_background_image("url(image\".png)"), None);
    // 无引号带修饰符（css-values-4：unquoted url 不能接受修饰符）拒。
    assert_eq!(parse_background_image("url(image.png extra)"), None);
}

// ── background-position 解析测试 ──

#[test]
fn test_parse_background_position_keywords() {
    assert_eq!(
        parse_background_position("center"),
        Some(BackgroundPositionValue::Center)
    );
    assert_eq!(parse_background_position("left"), Some(BackgroundPositionValue::Left));
    assert_eq!(parse_background_position("right"), Some(BackgroundPositionValue::Right));
    assert_eq!(parse_background_position("top"), Some(BackgroundPositionValue::Top));
    assert_eq!(
        parse_background_position("bottom"),
        Some(BackgroundPositionValue::Bottom)
    );
}

#[test]
fn test_parse_background_position_percent() {
    assert_eq!(
        parse_background_position("50%"),
        Some(BackgroundPositionValue::Percent(50.0))
    );
    assert_eq!(
        parse_background_position("0%"),
        Some(BackgroundPositionValue::Percent(0.0))
    );
    assert_eq!(
        parse_background_position("100%"),
        Some(BackgroundPositionValue::Percent(100.0))
    );
}

#[test]
fn test_parse_background_position_length() {
    assert_eq!(
        parse_background_position("10px"),
        Some(BackgroundPositionValue::Length(LengthValue::Px(10.0)))
    );
    assert_eq!(
        parse_background_position("0px"),
        Some(BackgroundPositionValue::Length(LengthValue::Px(0.0)))
    );
    // R1417：em/rem/ex 等相对单位此前被拒（parse_length 返回 Em/Rem，旧 Length(f32) 仅匹配
    // Px），现保留 LengthValue 供 style-system apply 按 font-size 解析。
    assert_eq!(
        parse_background_position("-0em"),
        Some(BackgroundPositionValue::Length(LengthValue::Em(0.0)))
    );
    assert_eq!(
        parse_background_position("2em"),
        Some(BackgroundPositionValue::Length(LengthValue::Em(2.0)))
    );
    assert_eq!(
        parse_background_position("1ex"),
        Some(BackgroundPositionValue::Length(LengthValue::Ex(1.0)))
    );
    assert_eq!(
        parse_background_position("2rch"),
        Some(BackgroundPositionValue::Length(LengthValue::Rch(2.0)))
    );
    assert_eq!(
        parse_background_position("-10px"),
        Some(BackgroundPositionValue::Length(LengthValue::Px(-10.0)))
    );
}

#[test]
fn test_parse_background_position_rejects_invalid_length_grammar() {
    for value in [
        "thin",
        "medium",
        "thick",
        "auto",
        "min-content",
        "fit-content",
        "infpx",
        "NaNpx",
        "left thin",
        "right infpx top",
    ] {
        assert_eq!(parse_background_position(value), None, "{value} should be rejected");
    }
}

#[test]
fn test_parse_background_position_two_values() {
    let result = parse_background_position("left top");
    assert!(result.is_some());
    if let Some(BackgroundPositionValue::TwoValue(h, v)) = result {
        assert_eq!(*h, BackgroundPositionValue::Left);
        assert_eq!(*v, BackgroundPositionValue::Top);
    } else {
        panic!("Expected TwoValue");
    }
}

#[test]
fn test_parse_background_position_two_values_mixed() {
    let result = parse_background_position("center 50%");
    assert!(result.is_some());
    if let Some(BackgroundPositionValue::TwoValue(h, v)) = result {
        assert_eq!(*h, BackgroundPositionValue::Center);
        assert_eq!(*v, BackgroundPositionValue::Percent(50.0));
    } else {
        panic!("Expected TwoValue");
    }
}

#[test]
fn test_parse_background_position_case_insensitive() {
    assert_eq!(
        parse_background_position("Center"),
        Some(BackgroundPositionValue::Center)
    );
    assert_eq!(parse_background_position("LEFT"), Some(BackgroundPositionValue::Left));
}

#[test]
fn test_parse_background_position_invalid() {
    assert_eq!(parse_background_position(""), None);
    assert_eq!(parse_background_position("invalid"), None);
}

// ── g47：`<position>` 分面文法（css-values-5 §4.2 + csswg#2140 后行为）——
// bg 面（<bg-position> 宽容）与严格面（object-position / 渐变 at）分治 ──

#[test]
fn test_parse_background_position_vertical_keyword_leading_offset_rejected() {
    // 两值形：垂直关键字在前 + 偏移在后（#2140 弃形；两文法同拒——
    // `<bg-position>` arm2 首槽亦不含垂直关键字）
    assert_eq!(parse_background_position("top 0px"), None);
    assert_eq!(parse_background_position("bottom 10%"), None);
    assert_eq!(parse_position_strict("top 0px"), None);
    assert_eq!(parse_position_strict("bottom 10%"), None);
}

#[test]
fn test_parse_position_strict_offset_pair_all_or_nothing() {
    // 严格 <position> 面：无 3 值形 + 偏移对 all-or-nothing——裸边缘关键字或
    // center 与偏移对混用全拒（object-position-invalid 语料钉）
    assert_eq!(parse_position_strict("left 4px top"), None);
    assert_eq!(parse_position_strict("right top 5px"), None);
    assert_eq!(parse_position_strict("bottom 7% left"), None);
    assert_eq!(parse_position_strict("bottom right 8%"), None);
    assert_eq!(parse_position_strict("center left 1px"), None);
    assert_eq!(parse_position_strict("center top 2px"), None);
    assert_eq!(parse_position_strict("right 3% center"), None);
    assert_eq!(parse_position_strict("bottom 6% center"), None);
    // 合法对照：双偏移对（`right 20% bottom 10%`）与双裸关键字序重排维持
    assert!(parse_position_strict("right 20% bottom 10%").is_some());
    assert!(parse_position_strict("left 25px bottom 75%").is_some());
    assert!(parse_position_strict("center left").is_some());
    assert!(parse_position_strict("top left").is_some());
}

#[test]
fn test_parse_background_position_permissive_face_mixed_forms() {
    // g47 分面回归锚：bg 面（css-backgrounds-3 `<bg-position>`）混搭形合法——
    // background-position-valid.html / R2478 reftest 双向实钉（Chrome 通过）。
    assert!(parse_background_position("left 50px center").is_some());
    assert!(parse_background_position("right 11% bottom").is_some());
    assert!(parse_background_position("right top 14%").is_some());
    assert!(parse_background_position("center top 8px").is_some());
    assert!(parse_background_position("bottom 16% left").is_some());
    assert!(parse_background_position("top 17px right 18px").is_some());
    // 逻辑关键字属 <position>（css-values-5 §4.2），bg 面拒收
    assert_eq!(parse_background_position("x-start"), None);
    assert_eq!(parse_background_position("y-end 10px"), None);
    assert_eq!(parse_background_position("left 10px y-start 20%"), None);
    // 严格面收录逻辑关键字（position-valid.tentative.html 语料钉：
    // `x-start`、`left 10px y-start 20%`、`10px y-end` 均 valid）
    assert!(parse_position_strict("x-start").is_some());
    assert!(parse_position_strict("left 10px y-start 20%").is_some());
    assert!(parse_position_strict("10px y-end").is_some());
    // `y-end 10px` 同 `bottom 10%` 弃形（垂直缘前导偏移，invalid 语料钉）两文法同拒
    assert_eq!(parse_position_strict("y-end 10px"), None);
}

// ── background-repeat 解析测试 ──

#[test]
fn test_parse_background_repeat_values() {
    assert_eq!(parse_background_repeat("repeat"), Some(BackgroundRepeatValue::Repeat));
    assert_eq!(
        parse_background_repeat("repeat-x"),
        Some(BackgroundRepeatValue::RepeatX)
    );
    assert_eq!(
        parse_background_repeat("repeat-y"),
        Some(BackgroundRepeatValue::RepeatY)
    );
    assert_eq!(
        parse_background_repeat("no-repeat"),
        Some(BackgroundRepeatValue::NoRepeat)
    );
    assert_eq!(parse_background_repeat("space"), Some(BackgroundRepeatValue::Space));
    assert_eq!(parse_background_repeat("round"), Some(BackgroundRepeatValue::Round));
}

#[test]
fn test_parse_background_repeat_case_insensitive() {
    assert_eq!(parse_background_repeat("REPEAT"), Some(BackgroundRepeatValue::Repeat));
    assert_eq!(
        parse_background_repeat("No-Repeat"),
        Some(BackgroundRepeatValue::NoRepeat)
    );
    assert_eq!(
        parse_background_repeat("REPEAT-X"),
        Some(BackgroundRepeatValue::RepeatX)
    );
}

#[test]
fn test_parse_background_repeat_invalid() {
    assert_eq!(parse_background_repeat(""), None);
    assert_eq!(parse_background_repeat("invalid"), None);
    assert_eq!(parse_background_repeat("repeat z"), None);
}

// R3926（CSS Backgrounds §3.4 two-keyword `<repeat-style> <repeat-style>`）。
#[test]
fn test_parse_background_repeat_two_keyword() {
    use BackgroundRepeatValue as V;
    // x 轴 = 第一关键字、y 轴 = 第二关键字。
    assert_eq!(
        parse_background_repeat("repeat round"),
        Some(V::TwoValue(Box::new(V::Repeat), Box::new(V::Round)))
    );
    assert_eq!(
        parse_background_repeat("no-repeat space"),
        Some(V::TwoValue(Box::new(V::NoRepeat), Box::new(V::Space)))
    );
    // 相同两关键字归一为单值变体（spec：单关键字设置两轴）。
    assert_eq!(parse_background_repeat("round round"), Some(V::Round));
    assert_eq!(parse_background_repeat("space space"), Some(V::Space));
    // repeat-x/repeat-y 是单值简写，不参与组合。
    assert_eq!(parse_background_repeat("repeat-x round"), None);
    assert_eq!(parse_background_repeat("round repeat-y"), None);
    // 三关键字非法。
    assert_eq!(parse_background_repeat("repeat round space"), None);
}

// ── background-size 解析测试 ──

#[test]
fn test_parse_background_size_keywords() {
    assert_eq!(parse_background_size("auto"), Some(BackgroundSizeValue::Auto));
    assert_eq!(parse_background_size("cover"), Some(BackgroundSizeValue::Cover));
    assert_eq!(parse_background_size("contain"), Some(BackgroundSizeValue::Contain));
}

#[test]
fn test_parse_background_size_length() {
    assert_eq!(parse_background_size("100px"), Some(BackgroundSizeValue::Length(100.0)));
    assert_eq!(parse_background_size("1.5em"), Some(BackgroundSizeValue::Length(1.5)));
    assert_eq!(parse_background_size("2rem"), Some(BackgroundSizeValue::Length(2.0)));
    assert_eq!(parse_background_size("1vh"), Some(BackgroundSizeValue::Length(1.0)));
    assert_eq!(parse_background_size("2ch"), Some(BackgroundSizeValue::Length(2.0)));
    assert_eq!(
        parse_background_size("1vh 2ch"),
        Some(BackgroundSizeValue::TwoValue(
            BgSizeComponent::Length(1.0),
            BgSizeComponent::Length(2.0)
        ))
    );
}

#[test]
fn test_parse_background_size_percent() {
    assert_eq!(parse_background_size("50%"), Some(BackgroundSizeValue::Percent(50.0)));
    assert_eq!(parse_background_size("100%"), Some(BackgroundSizeValue::Percent(100.0)));
}

#[test]
fn test_parse_background_size_case_insensitive() {
    assert_eq!(parse_background_size("AUTO"), Some(BackgroundSizeValue::Auto));
    assert_eq!(parse_background_size("Cover"), Some(BackgroundSizeValue::Cover));
    assert_eq!(parse_background_size("CONTAIN"), Some(BackgroundSizeValue::Contain));
}

#[test]
fn test_parse_background_size_invalid() {
    assert_eq!(parse_background_size(""), None);
    assert_eq!(parse_background_size("invalid"), None);
    assert_eq!(parse_background_size("-1px"), None);
    assert_eq!(parse_background_size("-50%"), None);
    assert_eq!(parse_background_size("thin"), None);
    assert_eq!(parse_background_size("auto -1px"), None);
    assert_eq!(parse_background_size("100% thin"), None);
}

// ── background-attachment 解析测试 ──

#[test]
fn test_parse_background_attachment_values() {
    assert_eq!(
        parse_background_attachment("scroll"),
        Some(BackgroundAttachmentValue::Scroll)
    );
    assert_eq!(
        parse_background_attachment("fixed"),
        Some(BackgroundAttachmentValue::Fixed)
    );
    assert_eq!(
        parse_background_attachment("local"),
        Some(BackgroundAttachmentValue::Local)
    );
}

#[test]
fn test_parse_background_attachment_case_insensitive() {
    assert_eq!(
        parse_background_attachment("SCROLL"),
        Some(BackgroundAttachmentValue::Scroll)
    );
    assert_eq!(
        parse_background_attachment("Fixed"),
        Some(BackgroundAttachmentValue::Fixed)
    );
    assert_eq!(
        parse_background_attachment("LOCAL"),
        Some(BackgroundAttachmentValue::Local)
    );
}

#[test]
fn test_parse_background_attachment_invalid() {
    assert_eq!(parse_background_attachment(""), None);
    assert_eq!(parse_background_attachment("invalid"), None);
    assert_eq!(parse_background_attachment("scroll fixed"), None);
}

// ── parse_background_clip ──

#[test]
fn test_parse_background_clip_values() {
    assert_eq!(
        parse_background_clip("border-box"),
        Some(BackgroundClipValue::BorderBox)
    );
    assert_eq!(
        parse_background_clip("padding-box"),
        Some(BackgroundClipValue::PaddingBox)
    );
    assert_eq!(
        parse_background_clip("content-box"),
        Some(BackgroundClipValue::ContentBox)
    );
    assert_eq!(parse_background_clip("text"), Some(BackgroundClipValue::Text));
}

#[test]
fn test_parse_background_clip_case_insensitive() {
    assert_eq!(
        parse_background_clip("BORDER-BOX"),
        Some(BackgroundClipValue::BorderBox)
    );
    assert_eq!(
        parse_background_clip("Padding-Box"),
        Some(BackgroundClipValue::PaddingBox)
    );
    assert_eq!(
        parse_background_clip("CONTENT-BOX"),
        Some(BackgroundClipValue::ContentBox)
    );
    assert_eq!(parse_background_clip("TEXT"), Some(BackgroundClipValue::Text));
}

#[test]
fn test_parse_background_clip_invalid() {
    assert_eq!(parse_background_clip(""), None);
    assert_eq!(parse_background_clip("invalid"), None);
    assert_eq!(parse_background_clip("border-box padding-box"), None);
}

// ── parse_background_origin ──

#[test]
fn test_parse_background_origin_values() {
    assert_eq!(
        parse_background_origin("padding-box"),
        Some(BackgroundOriginValue::PaddingBox)
    );
    assert_eq!(
        parse_background_origin("border-box"),
        Some(BackgroundOriginValue::BorderBox)
    );
    assert_eq!(
        parse_background_origin("content-box"),
        Some(BackgroundOriginValue::ContentBox)
    );
}

#[test]
fn test_parse_background_origin_case_insensitive() {
    assert_eq!(
        parse_background_origin("PADDING-BOX"),
        Some(BackgroundOriginValue::PaddingBox)
    );
    assert_eq!(
        parse_background_origin("Border-Box"),
        Some(BackgroundOriginValue::BorderBox)
    );
    assert_eq!(
        parse_background_origin("CONTENT-BOX"),
        Some(BackgroundOriginValue::ContentBox)
    );
}

#[test]
fn test_parse_background_origin_invalid() {
    assert_eq!(parse_background_origin(""), None);
    assert_eq!(parse_background_origin("invalid"), None);
    assert_eq!(parse_background_origin("text"), None);
    assert_eq!(parse_background_origin("padding-box border-box"), None);
}

// ── border-image-source ──

#[test]
fn test_parse_border_image_source_none() {
    let v = parse_border_image_source("none").unwrap();
    assert_eq!(v, BorderImageSourceValue::None);
}

#[test]
fn test_parse_border_image_source_url() {
    let v = parse_border_image_source("url(border.png)").unwrap();
    assert_eq!(v, BorderImageSourceValue::Url("border.png".to_string()));
}

#[test]
fn test_parse_border_image_source_url_quoted() {
    let v = parse_border_image_source("url('border.png')").unwrap();
    assert_eq!(v, BorderImageSourceValue::Url("border.png".to_string()));
    let v = parse_border_image_source("url(\"border image.png\")").unwrap();
    assert_eq!(v, BorderImageSourceValue::Url("border image.png".to_string()));
}

#[test]
fn test_parse_border_image_source_invalid() {
    assert_eq!(parse_border_image_source("invalid"), None);
    assert_eq!(parse_border_image_source("url()"), None);
    assert_eq!(parse_border_image_source(""), None);
    assert_eq!(parse_border_image_source("url(border image.png)"), None);
    assert_eq!(parse_border_image_source("url(\"border.png\" extra)"), None);
    assert_eq!(parse_border_image_source("url(border\".png)"), None);
}

// ── border-image-slice ──

#[test]
fn test_parse_border_image_slice_single_number() {
    let v = parse_border_image_slice("50").unwrap();
    assert_eq!(v.top, BorderImageSliceComponent::Number(50.0));
    assert_eq!(v.right, BorderImageSliceComponent::Number(50.0));
    assert_eq!(v.bottom, BorderImageSliceComponent::Number(50.0));
    assert_eq!(v.left, BorderImageSliceComponent::Number(50.0));
    assert!(!v.fill);
}

#[test]
fn test_parse_border_image_slice_percent() {
    let v = parse_border_image_slice("30%").unwrap();
    assert_eq!(v.top, BorderImageSliceComponent::Percent(30.0));
    assert_eq!(v.right, BorderImageSliceComponent::Percent(30.0));
}

#[test]
fn test_parse_border_image_slice_four_values() {
    let v = parse_border_image_slice("10 20 30 40").unwrap();
    assert_eq!(v.top, BorderImageSliceComponent::Number(10.0));
    assert_eq!(v.right, BorderImageSliceComponent::Number(20.0));
    assert_eq!(v.bottom, BorderImageSliceComponent::Number(30.0));
    assert_eq!(v.left, BorderImageSliceComponent::Number(40.0));
}

#[test]
fn test_parse_border_image_slice_fill() {
    let v = parse_border_image_slice("25 fill").unwrap();
    assert!(v.fill);
    assert_eq!(v.top, BorderImageSliceComponent::Number(25.0));
}

#[test]
fn test_parse_border_image_slice_fill_prefix() {
    let v = parse_border_image_slice("fill 10 20 30 40").unwrap();
    assert!(v.fill);
    assert_eq!(v.top, BorderImageSliceComponent::Number(10.0));
    assert_eq!(v.left, BorderImageSliceComponent::Number(40.0));
}

#[test]
fn test_parse_border_image_slice_invalid() {
    assert_eq!(parse_border_image_slice(""), None);
    assert_eq!(parse_border_image_slice("-5"), None);
    assert_eq!(parse_border_image_slice("inf"), None);
    assert_eq!(parse_border_image_slice("NaN"), None);
    assert_eq!(parse_border_image_slice("inf%"), None);
    assert_eq!(parse_border_image_slice("1 2 3 4 5"), None);
    assert_eq!(parse_border_image_slice("fill fill 10"), None);
}

// ── border-image-width ──

#[test]
fn test_parse_border_image_width_auto() {
    let v = parse_border_image_width("auto").unwrap();
    assert_eq!(v.top, BorderImageWidthComponent::Auto);
    assert_eq!(v.right, BorderImageWidthComponent::Auto);
}

#[test]
fn test_parse_border_image_width_number() {
    let v = parse_border_image_width("3").unwrap();
    assert_eq!(v.top, BorderImageWidthComponent::Number(3.0));
}

#[test]
fn test_parse_border_image_width_px() {
    let v = parse_border_image_width("10px").unwrap();
    assert_eq!(v.top, BorderImageWidthComponent::Length(LengthValue::Px(10.0)));
}

#[test]
fn test_parse_border_image_width_length_units() {
    let v = parse_border_image_width("1vh 2ch").unwrap();
    assert_eq!(v.top, BorderImageWidthComponent::Length(LengthValue::Vh(1.0)));
    assert_eq!(v.right, BorderImageWidthComponent::Length(LengthValue::Ch(2.0)));
}

#[test]
fn test_parse_border_image_width_percent() {
    let v = parse_border_image_width("25%").unwrap();
    assert_eq!(v.top, BorderImageWidthComponent::Percent(25.0));
}

#[test]
fn test_parse_border_image_width_four_values() {
    let v = parse_border_image_width("1 2 3 4").unwrap();
    assert_eq!(v.top, BorderImageWidthComponent::Number(1.0));
    assert_eq!(v.right, BorderImageWidthComponent::Number(2.0));
    assert_eq!(v.bottom, BorderImageWidthComponent::Number(3.0));
    assert_eq!(v.left, BorderImageWidthComponent::Number(4.0));
}

#[test]
fn test_parse_border_image_width_invalid() {
    assert_eq!(parse_border_image_width(""), None);
    assert_eq!(parse_border_image_width("-1"), None);
    assert_eq!(parse_border_image_width("-1px"), None);
    assert_eq!(parse_border_image_width("1px -2em"), None);
    assert_eq!(parse_border_image_width("inf"), None);
    assert_eq!(parse_border_image_width("NaN"), None);
    assert_eq!(parse_border_image_width("inf%"), None);
    assert_eq!(parse_border_image_width("infpx"), None);
    assert_eq!(parse_border_image_width("NaNpx"), None);
    assert_eq!(parse_border_image_width("1 2 3 4 5"), None);
}

// ── border-image-repeat ──

#[test]
fn test_parse_border_image_repeat_stretch() {
    let v = parse_border_image_repeat("stretch").unwrap();
    assert_eq!(v.horizontal, BorderImageRepeatMode::Stretch);
    assert_eq!(v.vertical, BorderImageRepeatMode::Stretch);
}

#[test]
fn test_parse_border_image_repeat_repeat() {
    let v = parse_border_image_repeat("repeat").unwrap();
    assert_eq!(v.horizontal, BorderImageRepeatMode::Repeat);
    assert_eq!(v.vertical, BorderImageRepeatMode::Repeat);
}

#[test]
fn test_parse_border_image_repeat_round() {
    let v = parse_border_image_repeat("round").unwrap();
    assert_eq!(v.horizontal, BorderImageRepeatMode::Round);
    assert_eq!(v.vertical, BorderImageRepeatMode::Round);
}

#[test]
fn test_parse_border_image_repeat_space() {
    let v = parse_border_image_repeat("space").unwrap();
    assert_eq!(v.horizontal, BorderImageRepeatMode::Space);
    assert_eq!(v.vertical, BorderImageRepeatMode::Space);
}

#[test]
fn test_parse_border_image_repeat_two_values() {
    let v = parse_border_image_repeat("repeat round").unwrap();
    assert_eq!(v.horizontal, BorderImageRepeatMode::Repeat);
    assert_eq!(v.vertical, BorderImageRepeatMode::Round);
}

#[test]
fn test_parse_border_image_repeat_invalid() {
    assert_eq!(parse_border_image_repeat(""), None);
    assert_eq!(parse_border_image_repeat("invalid"), None);
    assert_eq!(parse_border_image_repeat("stretch repeat round"), None);
}

// ── border-image-outset ──

#[test]
fn test_parse_border_image_outset_number() {
    let v = parse_border_image_outset("2").unwrap();
    assert_eq!(v.top, BorderImageOutsetComponent::Number(2.0));
    assert_eq!(v.right, BorderImageOutsetComponent::Number(2.0));
}

#[test]
fn test_parse_border_image_outset_px() {
    let v = parse_border_image_outset("10px").unwrap();
    assert_eq!(v.top, BorderImageOutsetComponent::Length(LengthValue::Px(10.0)));
}

#[test]
fn test_parse_border_image_outset_length_units() {
    let v = parse_border_image_outset("1vh 2ch").unwrap();
    assert_eq!(v.top, BorderImageOutsetComponent::Length(LengthValue::Vh(1.0)));
    assert_eq!(v.right, BorderImageOutsetComponent::Length(LengthValue::Ch(2.0)));
}

#[test]
fn test_parse_border_image_outset_four_values() {
    let v = parse_border_image_outset("1px 2 3px 4").unwrap();
    assert_eq!(v.top, BorderImageOutsetComponent::Length(LengthValue::Px(1.0)));
    assert_eq!(v.right, BorderImageOutsetComponent::Number(2.0));
    assert_eq!(v.bottom, BorderImageOutsetComponent::Length(LengthValue::Px(3.0)));
    assert_eq!(v.left, BorderImageOutsetComponent::Number(4.0));
}

#[test]
fn test_parse_border_image_outset_invalid() {
    assert_eq!(parse_border_image_outset(""), None);
    assert_eq!(parse_border_image_outset("-1"), None);
    assert_eq!(parse_border_image_outset("-1px"), None);
    assert_eq!(parse_border_image_outset("1px -2em"), None);
    assert_eq!(parse_border_image_outset("inf"), None);
    assert_eq!(parse_border_image_outset("NaN"), None);
    assert_eq!(parse_border_image_outset("infpx"), None);
    assert_eq!(parse_border_image_outset("NaNpx"), None);
    assert_eq!(parse_border_image_outset("1 2 3 4 5"), None);
}

// ═══════════════════════════════════════════════════════════════════
// 边缘测试补充
// ═══════════════════════════════════════════════════════════════════

/// 测试 parse_border_image_slice 混合百分比与数字值
/// 验证百分比值和纯数字值可以在同一声明中共存
#[test]
fn test_parse_border_image_slice_mixed_percent_and_number() {
    let v = parse_border_image_slice("10% 20 30% 40").unwrap();
    assert_eq!(v.top, BorderImageSliceComponent::Percent(10.0));
    assert_eq!(v.right, BorderImageSliceComponent::Number(20.0));
    assert_eq!(v.bottom, BorderImageSliceComponent::Percent(30.0));
    assert_eq!(v.left, BorderImageSliceComponent::Number(40.0));
    assert!(!v.fill);
}

/// 测试 parse_background_position 两值组合（left center）
/// 验证水平关键字 + 垂直关键字的组合正确解析为 TwoValue
#[test]
fn test_parse_background_position_left_center() {
    let result = parse_background_position("left center").unwrap();
    match result {
        BackgroundPositionValue::TwoValue(h, v) => {
            assert_eq!(*h, BackgroundPositionValue::Left);
            assert_eq!(*v, BackgroundPositionValue::Center);
        }
        _ => panic!("应为 TwoValue，实际得到 {result:?}"),
    }
}

/// 测试 parse_contain 的 "strict" 值
/// 根据 CSS 规范，strict 等价于 "size layout style paint" 四个值的组合
#[test]
fn test_parse_contain_strict() {
    let result = parse_contain("strict").unwrap();
    assert_eq!(result, ContainValue::Strict);

    // 同时验证显式写出 "size layout style paint" 等价的 Custom 标志
    let explicit = parse_contain("size layout style paint").unwrap();
    match explicit {
        ContainValue::Custom(flags) => {
            let strict_flags = ContainValue::FLAG_SIZE
                | ContainValue::FLAG_LAYOUT
                | ContainValue::FLAG_STYLE
                | ContainValue::FLAG_PAINT;
            assert_eq!(flags, strict_flags);
        }
        _ => panic!("应为 Custom，实际得到 {explicit:?}"),
    }
}

/// 测试 parse_filter 解析多个 filter 函数
/// parse_filter 每次解析单个函数，此处验证 blur、brightness、sepia 三种函数均能正确解析
#[test]
fn test_parse_filter_multiple_functions() {
    // blur(5px)
    assert_eq!(parse_filter("blur(5px)"), Some(FilterValue::Blur(5.0)));
    // brightness(1.5)
    assert_eq!(parse_filter("brightness(1.5)"), Some(FilterValue::Brightness(1.5)));
    // sepia(80%)
    assert_eq!(parse_filter("sepia(80%)"), Some(FilterValue::Sepia(0.8)));
    // hue-rotate(90deg)
    assert_eq!(parse_filter("hue-rotate(90deg)"), Some(FilterValue::HueRotate(90.0)));
}

#[test]
fn test_parse_filter_accepts_length_units() {
    assert_eq!(parse_filter("blur(1vh)"), Some(FilterValue::Blur(1.0)));
    assert_eq!(parse_filter("blur(2ch)"), Some(FilterValue::Blur(2.0)));
    assert!(parse_filter("blur(1%)").is_none());
    assert!(parse_filter("blur(thin)").is_none());

    match parse_filter("drop-shadow(1vh 2ch 3vmin red)") {
        Some(FilterValue::DropShadow(x, y, blur, color)) => {
            assert_eq!(x, 1.0);
            assert_eq!(y, 2.0);
            assert_eq!(blur, 3.0);
            assert_eq!(color, ColorValue::Rgba(255, 0, 0, 255));
        }
        other => panic!("应为 DropShadow，实际得到 {other:?}"),
    }
    assert!(parse_filter("drop-shadow(1vh 2ch -3vmin red)").is_none());
}

/// 测试 parse_text_shadow 仅有颜色无模糊半径的情况
/// 格式 "2px 3px red"：offset-x + offset-y + color，blur 默认为 0
#[test]
fn test_parse_text_shadow_color_only_no_blur() {
    let result = parse_text_shadow("2px 3px red", false).unwrap();
    assert_eq!(result.offset_x, LengthValue::Px(2.0));
    assert_eq!(result.offset_y, LengthValue::Px(3.0));
    assert_eq!(result.blur_radius, LengthValue::Px(0.0));
    assert_eq!(result.color, ColorValue::Rgba(255, 0, 0, 255));
}

/// 测试 text-shadow / box-shadow 省略颜色时默认 currentColor
/// （CSS Backgrounds §7.1 `<shadow>`：省略颜色 = currentColor；
///  CSS Text Decoration §3：text-shadow 同语义，省略颜色取元素 `color`）。
/// driving: R2364 — 此前默认黑色，致 `color: red; text-shadow: 2px 2px` 渲染黑阴影而非红。
#[test]
fn test_parse_shadow_omitted_color_defaults_to_currentcolor() {
    // text-shadow 无颜色
    let ts = parse_text_shadow("2px 3px", false).unwrap();
    assert_eq!(
        ts.color,
        ColorValue::CurrentColor,
        "text-shadow 省略颜色应默认 currentColor"
    );
    // text-shadow 有 blur 无颜色
    let ts_blur = parse_text_shadow("2px 3px 4px", false).unwrap();
    assert_eq!(ts_blur.color, ColorValue::CurrentColor);
    // box-shadow 无颜色
    let bs = parse_box_shadow("2px 3px", false).unwrap();
    assert_eq!(
        bs.color,
        ColorValue::CurrentColor,
        "box-shadow 省略颜色应默认 currentColor"
    );
    // box-shadow 有 blur/spread 无颜色
    let bs_full = parse_box_shadow("2px 3px 4px 5px", false).unwrap();
    assert_eq!(bs_full.color, ColorValue::CurrentColor);
    // 显式颜色仍保留（不被默认覆盖）
    assert_eq!(
        parse_text_shadow("2px 3px red", false).unwrap().color,
        ColorValue::Rgba(255, 0, 0, 255)
    );
    assert_eq!(
        parse_box_shadow("2px 3px red", false).unwrap().color,
        ColorValue::Rgba(255, 0, 0, 255)
    );
}

// ── list-style-image ──

#[test]
fn test_parse_list_style_image_none() {
    assert_eq!(parse_list_style_image("none"), Some(ListStyleImageValue::None));
}

#[test]
fn test_parse_list_style_image_url() {
    let v = parse_list_style_image("url(marker.png)").unwrap();
    assert_eq!(v, ListStyleImageValue::Url("marker.png".to_string()));
}

#[test]
fn test_parse_list_style_image_quoted() {
    let v = parse_list_style_image("url('star.gif')").unwrap();
    assert_eq!(v, ListStyleImageValue::Url("star.gif".to_string()));
    let v = parse_list_style_image("url(\"my marker.png\")").unwrap();
    assert_eq!(v, ListStyleImageValue::Url("my marker.png".to_string()));
}

#[test]
fn test_parse_list_style_image_invalid() {
    assert_eq!(parse_list_style_image("invalid"), None);
    assert_eq!(parse_list_style_image(""), None);
    assert_eq!(parse_list_style_image("url()"), None);
    assert_eq!(parse_list_style_image("url(my marker.png)"), None);
    assert_eq!(parse_list_style_image("url(\"marker.png\" extra)"), None);
    assert_eq!(parse_list_style_image("url(marker\".png)"), None);
}

// ═══════════════════════════════════════════════════════════════════
// 边缘测试补充（round 21）
// ═══════════════════════════════════════════════════════════════════

/// 测试 parse_list_style_image 双引号 URL
/// 验证 url("bullet.png") 格式能正确剥离双引号并提取 URL
#[test]
fn test_parse_list_style_image_double_quoted_url() {
    let v = parse_list_style_image("url(\"bullet.png\")").unwrap();
    assert_eq!(v, ListStyleImageValue::Url("bullet.png".to_string()));
}

/// 测试 parse_border_image_source 大写 "NONE"（大小写不敏感）
/// CSS 属性值关键字应忽略大小写，NONE / none / None 均应解析为 None
#[test]
fn test_parse_border_image_source_case_insensitive_none() {
    assert_eq!(parse_border_image_source("NONE"), Some(BorderImageSourceValue::None));
    assert_eq!(parse_border_image_source("None"), Some(BorderImageSourceValue::None));
    assert_eq!(parse_border_image_source("NoNe"), Some(BorderImageSourceValue::None));
}

/// 测试 parse_background_repeat 全部 6 个枚举值
/// 逐一验证 repeat / repeat-x / repeat-y / no-repeat / space / round 都能正确解析
#[test]
fn test_parse_background_repeat_all_values() {
    assert_eq!(parse_background_repeat("repeat"), Some(BackgroundRepeatValue::Repeat));
    assert_eq!(
        parse_background_repeat("repeat-x"),
        Some(BackgroundRepeatValue::RepeatX)
    );
    assert_eq!(
        parse_background_repeat("repeat-y"),
        Some(BackgroundRepeatValue::RepeatY)
    );
    assert_eq!(
        parse_background_repeat("no-repeat"),
        Some(BackgroundRepeatValue::NoRepeat)
    );
    assert_eq!(parse_background_repeat("space"), Some(BackgroundRepeatValue::Space));
    assert_eq!(parse_background_repeat("round"), Some(BackgroundRepeatValue::Round));
}

/// 测试 parse_filter 的 drop-shadow 函数
/// 验证 drop-shadow(2px 3px 4px red) 能正确解析为 DropShadow 变体，
/// 其中包含 x/y/blur 偏移和命名颜色。
/// R2485：CSS `<length>` 须带单位（px）；改前裸 f32::parse 仅接受 unitless 数字（非法 CSS）。
#[test]
fn test_parse_filter_drop_shadow() {
    let result = parse_filter("drop-shadow(2px 3px 4px red)");
    match result {
        Some(FilterValue::DropShadow(x, y, blur, color)) => {
            assert_eq!(x, 2.0);
            assert_eq!(y, 3.0);
            assert_eq!(blur, 4.0);
            assert_eq!(color, ColorValue::Rgba(255, 0, 0, 255));
        }
        _ => panic!("应为 DropShadow，实际得到 {result:?}"),
    }
}

/// 测试 parse_box_shadow 颜色在开头时的拒绝行为
/// 输入 "red 5px 10px" 将颜色放在首位。R2477：CSS Backgrounds §7.1
/// `<inset>? && <length>{2,4} && <color>?` 的 `&&` 允许颜色任意位置 → 合法，
/// 解析为 ox=5 oy=10 color=red（改前按固定下标 parts[0]=length 致整条丢）。
#[test]
fn test_parse_box_shadow_color_at_start() {
    let s = parse_box_shadow("red 5px 10px", false).expect("color-first 合法应解析");
    assert!(matches!(s.color, ColorValue::Rgba(255, 0, 0, _)));
    assert_eq!(s.offset_x, LengthValue::Px(5.0));
    assert_eq!(s.offset_y, LengthValue::Px(10.0));
}

/// R4137（CSS Backgrounds §7.1）：`none` 只能作为 box-shadow/text-shadow 的
/// **完整值**出现——与 <shadow># 列表混排（`red 0px 0px, none`）整条非法，
/// 解析返回 None（声明被忽略，前一条合法声明生效）。
/// driving: WPT css-backgrounds box-shadow-invalid-001（none 混排 ×5 全非法）。
#[test]
fn test_r4137_shadow_none_in_list_rejected() {
    // box-shadow：none 混排 → None；纯列表 → 正常解析
    assert_eq!(parse_box_shadow_list("red 0px -100px, none, blue 1px 1px", false), None);
    assert_eq!(parse_box_shadow_list("none, red 0px -100px", false), None);
    let list = parse_box_shadow_list("red 0px -100px, blue 1px 1px", false).expect("纯列表合法");
    assert_eq!(list.len(), 2);
    // none 单独 → 空列表（合法）
    assert_eq!(parse_box_shadow_list("none", false), Some(Vec::new()));
    // text-shadow 同语义
    assert_eq!(parse_text_shadow_list("red 0px 0px, none", false), None);
    assert_eq!(parse_text_shadow_list("none", false), Some(Vec::new()));
    let tl = parse_text_shadow_list("red 1px 1px, blue 2px 2px", false).expect("纯列表合法");
    assert_eq!(tl.len(), 2);
}

/// R4138（CSS Backgrounds §7.1）：box-shadow/text-shadow 长度槽接受 calc()/
/// min()/max()/clamp() 数学函数（→ `LengthValue::Calc` 延迟求值）。blur/spread
/// 的非负约束对 calc 取 px 分量符号（`calc(3em - 12px)` px 分量为负 → blur
/// 非法）；偏移量允许负。
/// driving: WPT css-backgrounds box-shadow-calc（calc(1em+10px) 等三槽）。
#[test]
fn test_r4138_shadow_calc_lengths() {
    // 完整驱动案形态（offset×2 + blur 全 calc）
    let s =
        parse_box_shadow("calc(1em + 10px) calc(2em + 11px) calc(3em + 12px) black", false).expect("calc 三槽应解析");
    assert!(matches!(s.offset_x, LengthValue::Calc(_)));
    assert!(matches!(s.offset_y, LengthValue::Calc(_)));
    assert!(matches!(s.blur_radius, LengthValue::Calc(_)));
    // spread 槽 calc 同样合法
    assert!(parse_box_shadow("10px 20px 30px calc(3em + 12px) black", false).is_some());
    // blur 的 calc px 分量为负 → 非法（blur/spread 非负约束）
    assert_eq!(parse_box_shadow("10px 20px calc(3em - 12px) black", false), None);
    // text-shadow blur 槽同语义
    assert!(parse_text_shadow("10px 20px calc(3em + 12px)", false).is_some());
}

// ── empty-cells ──

#[test]
fn test_parse_empty_cells_show() {
    assert_eq!(parse_empty_cells("show"), Some(EmptyCellsValue::Show));
}

#[test]
fn test_parse_empty_cells_hide() {
    assert_eq!(parse_empty_cells("hide"), Some(EmptyCellsValue::Hide));
}

#[test]
fn test_parse_empty_cells_case_insensitive() {
    assert_eq!(parse_empty_cells("SHOW"), Some(EmptyCellsValue::Show));
    assert_eq!(parse_empty_cells("Hide"), Some(EmptyCellsValue::Hide));
}

#[test]
fn test_parse_empty_cells_invalid() {
    assert_eq!(parse_empty_cells("invalid"), None);
    assert_eq!(parse_empty_cells(""), None);
}

// ── border-spacing ──

#[test]
fn test_parse_border_spacing_single_value() {
    let v = parse_border_spacing("2px").unwrap();
    assert_eq!(v.horizontal, LengthValue::Px(2.0));
    assert_eq!(v.vertical, LengthValue::Px(2.0));
}

#[test]
fn test_parse_border_spacing_two_values() {
    let v = parse_border_spacing("2px 4px").unwrap();
    assert_eq!(v.horizontal, LengthValue::Px(2.0));
    assert_eq!(v.vertical, LengthValue::Px(4.0));
}

#[test]
fn test_parse_border_spacing_em() {
    let v = parse_border_spacing("1em").unwrap();
    assert_eq!(v.horizontal, LengthValue::Em(1.0));
}

#[test]
fn test_parse_border_spacing_invalid() {
    assert_eq!(parse_border_spacing(""), None);
    assert_eq!(parse_border_spacing("invalid"), None);
    assert_eq!(parse_border_spacing("1px 2px 3px"), None);
    assert_eq!(parse_border_spacing("10%"), None);
    assert_eq!(parse_border_spacing("thin"), None);
    assert_eq!(parse_border_spacing("auto"), None);
    assert_eq!(parse_border_spacing("min-content"), None);
    assert_eq!(parse_border_spacing("infpx"), None);
    assert_eq!(parse_border_spacing("NaNpx"), None);
}

// ═══════════════════════════════════════════════════════════════════
// 边缘测试补充（round 22）
// ═══════════════════════════════════════════════════════════════════

/// 测试 parse_empty_cells 两个有效值的全面断言
/// 同时验证 show 和 hide 都能正确解析，包含前后空白
#[test]
fn test_parse_empty_cells_both_values_with_whitespace() {
    assert_eq!(parse_empty_cells("  show  "), Some(EmptyCellsValue::Show));
    assert_eq!(parse_empty_cells("\thide\t"), Some(EmptyCellsValue::Hide));
}

/// 测试 parse_border_spacing 单值（rem 单位）
/// 单值时 vertical 应等于 horizontal，验证 rem 单位正确解析
#[test]
fn test_parse_border_spacing_single_rem() {
    let v = parse_border_spacing("0.5rem").unwrap();
    assert_eq!(v.horizontal, LengthValue::Rem(0.5));
    assert_eq!(v.vertical, LengthValue::Rem(0.5));
}

/// 测试 parse_border_spacing 双值（混合单位 em + px）
/// 水平和垂直可以使用不同单位
#[test]
fn test_parse_border_spacing_mixed_units() {
    let v = parse_border_spacing("1em 8px").unwrap();
    assert_eq!(v.horizontal, LengthValue::Em(1.0));
    assert_eq!(v.vertical, LengthValue::Px(8.0));
}

/// 测试 parse_border_spacing 负值
/// CSS 规范要求 border-spacing 不接受负值。
#[test]
fn test_parse_border_spacing_negative_value() {
    assert_eq!(parse_border_spacing("-2px"), None);
    assert_eq!(parse_border_spacing("2px -4px"), None);
}

/// 测试 parse_list_style_image URL 中包含空格
/// URL 未加引号但含有空格时不是合法 url-token；quoted string payload 保留空格。
#[test]
fn test_parse_list_style_image_url_with_spaces() {
    assert_eq!(parse_list_style_image("url(my image.png)"), None);
    let v = parse_list_style_image("url(\"my image.png\")").unwrap();
    assert_eq!(v, ListStyleImageValue::Url("my image.png".to_string()));
}

// ── counter-set 解析测试 ──

#[test]
fn test_parse_counter_set_none() {
    assert_eq!(parse_counter_set("none"), Some(CounterSetValue::None));
}

#[test]
fn test_parse_counter_set_name_value() {
    let v = parse_counter_set("section 5").unwrap();
    match v {
        CounterSetValue::Actions(actions) => {
            assert_eq!(actions.len(), 1);
            assert_eq!(actions[0].name, "section");
            assert_eq!(actions[0].value, Some(5));
        }
        _ => panic!("expected Actions"),
    }
}

#[test]
fn test_parse_counter_set_invalid() {
    assert_eq!(parse_counter_set(""), None);
}

// ── light-dark() 图像上下文解析测试（css-color-5 §funcdef-light-dark，
// wptfyi-css light-dark-image 语料锚）──

#[test]
fn test_parse_background_image_light_dark() {
    // 双 url 支。
    assert_eq!(
        parse_background_image("light-dark(url('light.png'), url('dark.png'))"),
        Some(BackgroundImageValue::LightDark {
            light: Box::new(BackgroundImageValue::Url("light.png".to_string())),
            dark: Box::new(BackgroundImageValue::Url("dark.png".to_string())),
        })
    );
    // 支内 none 合法（computed 期展开 image(transparent)）。
    assert_eq!(
        parse_background_image("light-dark(none, url('dark.png'))"),
        Some(BackgroundImageValue::LightDark {
            light: Box::new(BackgroundImageValue::None),
            dark: Box::new(BackgroundImageValue::Url("dark.png".to_string())),
        })
    );
    // 渐变支 + 嵌套 light-dark 递归。
    assert!(matches!(
        parse_background_image("light-dark(linear-gradient(red, blue), url('dark.png'))"),
        Some(BackgroundImageValue::LightDark { .. })
    ));
    assert!(matches!(
        parse_background_image("light-dark(light-dark(url('a.png'), url('b.png')), url('c.png'))"),
        Some(BackgroundImageValue::LightDark { .. })
    ));
    // 函数名大小写不敏感。
    assert!(matches!(
        parse_background_image("LIGHT-DARK(url(a), url(b))"),
        Some(BackgroundImageValue::LightDark { .. })
    ));
}

#[test]
fn test_parse_background_image_light_dark_invalid() {
    // 颜色不是 image：named 色/色值函数支拒绝。
    assert_eq!(parse_background_image("light-dark(red, green)"), None);
    assert_eq!(parse_background_image("light-dark(url(a.png), red)"), None);
    assert_eq!(parse_background_image("light-dark(rgb(0, 0, 0), url(a.png))"), None);
    // arity：0/1/3 参拒绝。
    assert_eq!(parse_background_image("light-dark()"), None);
    assert_eq!(parse_background_image("light-dark(url(a.png))"), None);
    assert_eq!(
        parse_background_image("light-dark(url(a.png), url(b.png), url(c.png))"),
        None
    );
    // 空格分隔双值（无顶层逗号）与空参段拒绝。
    assert_eq!(parse_background_image("light-dark(url(a.png) url(b.png))"), None);
    assert_eq!(parse_background_image("light-dark(url(a.png),,url(b.png))"), None);
    assert_eq!(parse_background_image("light-dark(url(a.png), )"), None);
}

#[test]
fn test_parse_list_style_border_image_light_dark() {
    // list-style-image 同构（支域 none/url）。
    assert_eq!(
        parse_list_style_image("light-dark(url('l.png'), url('d.png'))"),
        Some(ListStyleImageValue::LightDark {
            light: Box::new(ListStyleImageValue::Url("l.png".to_string())),
            dark: Box::new(ListStyleImageValue::Url("d.png".to_string())),
        })
    );
    assert_eq!(parse_list_style_image("light-dark(none, red)"), None);
    // border-image-source 同构（支域 url/gradient/filter）。
    assert!(matches!(
        parse_border_image_source("light-dark(linear-gradient(red, blue), url('d.png'))"),
        Some(BorderImageSourceValue::LightDark { .. })
    ));
    assert_eq!(parse_border_image_source("light-dark(red, url(a.png))"), None);
}
