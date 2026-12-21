// Auto-generated test file — split from style-system/lib.rs
use super::super::*;

use zero_css_parser::ast::{
    ComplexSelector, CompoundSelector, Declaration, Rule, Selector, StyleRule, SubclassSelector, TypeSelector,
};
use zero_css_parser::values::{ColorValue, DisplayValue, LengthValue, OverflowValue};
use zero_dom::{Document, NodeId};

/// 创建测试 DOM：html > body > div#main > p.text
fn make_test_dom() -> (Document, NodeId, NodeId, NodeId, NodeId) {
    let mut doc = Document::new();
    let root = doc.root();

    let html = doc.create_element("html");
    doc.append_child(root, html).unwrap();

    let body = doc.create_element("body");
    doc.append_child(html, body).unwrap();

    let div = doc.create_element("div");
    doc.set_attribute(div, "id", "main");
    doc.append_child(body, div).unwrap();

    let p = doc.create_element("p");
    doc.set_attribute(p, "class", "text");
    doc.append_child(div, p).unwrap();

    (doc, html, body, div, p)
}

fn make_tag_selector(tag: &str) -> Selector {
    Selector {
        complex: ComplexSelector {
            parts: vec![(
                CompoundSelector {
                    type_selector: Some(TypeSelector::Tag(tag.to_string())),
                    subclass_selectors: vec![],
                },
                None,
            )],
        },
    }
}

#[test]
fn test_style_system_new() {
    let sys = StyleSystem::new();
    assert!(sys.custom_properties.is_empty());
}

#[test]
fn test_compute_styles_empty() {
    let (doc, _html, _body, _div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();
    let stylesheets = vec![];
    let styles = sys.compute_styles(&doc, &stylesheets);
    // 应该有 html, body, div, p 四个元素的样式
    assert!(styles.len() >= 4);
}

#[test]
fn test_compute_styles_with_rules() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![Declaration {
                property: "color".to_string(),
                value: "red".to_string(),
                important: false,
            }],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div 应该有样式");
    assert_eq!(div_style.color, ColorValue::Rgba(255, 0, 0, 255));
}

#[test]
fn test_compute_styles_inheritance() {
    let (doc, _html, _body, _div, p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![Declaration {
                property: "color".to_string(),
                value: "blue".to_string(),
                important: false,
            }],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let p_style = styles.get(&p).expect("p 应该有样式");
    // p 应该继承 div 的 color
    assert_eq!(p_style.color, ColorValue::Rgba(0, 0, 255, 255));
}

#[test]
fn test_compute_element_style() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![Declaration {
                property: "display".to_string(),
                value: "flex".to_string(),
                important: false,
            }],
            apply_expanded: false,
        })],
    }];

    let style = sys.compute_element_style(&doc, div, &stylesheets, None);
    assert_eq!(style.display, DisplayValue::Flex);
}

#[test]
fn test_compute_styles_with_class_selector() {
    let (doc, _html, _body, _div, p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let class_sel = Selector {
        complex: ComplexSelector {
            parts: vec![(
                CompoundSelector {
                    type_selector: None,
                    subclass_selectors: vec![SubclassSelector::Class("text".to_string())],
                },
                None,
            )],
        },
    };

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![class_sel],
            declarations: vec![Declaration {
                property: "font-size".to_string(),
                value: "20px".to_string(),
                important: false,
            }],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let p_style = styles.get(&p).expect("p 应该有样式");
    assert_eq!(p_style.font_size, LengthValue::Px(20.0));
}

#[test]
fn test_compute_styles_specificity() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let tag_sel = make_tag_selector("div");
    let id_sel = Selector {
        complex: ComplexSelector {
            parts: vec![(
                CompoundSelector {
                    type_selector: None,
                    subclass_selectors: vec![SubclassSelector::Id("main".to_string())],
                },
                None,
            )],
        },
    };

    // tag 选择器设置 color: red
    // id 选择器设置 color: blue
    // id 选择器特异性更高，应该胜出
    let stylesheets = vec![Stylesheet {
        rules: vec![
            Rule::Style(StyleRule {
                selectors: vec![tag_sel],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "red".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            }),
            Rule::Style(StyleRule {
                selectors: vec![id_sel],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "blue".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            }),
        ],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div 应该有样式");
    assert_eq!(div_style.color, ColorValue::Rgba(0, 0, 255, 255));
}

#[test]
fn test_set_viewport() {
    let mut sys = StyleSystem::new();
    sys.set_viewport(1920.0, 1080.0);
    assert_eq!(sys.viewport_width, Some(1920.0));
    assert_eq!(sys.viewport_height, Some(1080.0));
}

#[test]
fn test_default_style_system() {
    let sys = StyleSystem::default();
    assert!(sys.custom_properties.is_empty());
}

#[test]
fn test_ua_default_margins_expand_shorthand() {
    let (doc, _html, body, _div, p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let styles = sys.compute_styles(&doc, &[]);
    let body_style = styles.get(&body).expect("body should have UA style");
    let p_style = styles.get(&p).expect("p should have UA style");

    assert_eq!(body_style.margin_top, LengthValue::Px(8.0));
    assert_eq!(body_style.margin_right, LengthValue::Px(8.0));
    assert_eq!(body_style.margin_bottom, LengthValue::Px(8.0));
    assert_eq!(body_style.margin_left, LengthValue::Px(8.0));

    assert_eq!(p_style.margin_top, LengthValue::Px(16.0));
    assert_eq!(p_style.margin_right, LengthValue::Px(0.0));
    assert_eq!(p_style.margin_bottom, LengthValue::Px(16.0));
    assert_eq!(p_style.margin_left, LengthValue::Px(0.0));
}

// ── 简写属性端到端测试 ──

#[test]
fn test_shorthand_margin_in_style_computation() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![Declaration {
                property: "margin".to_string(),
                value: "10px 20px".to_string(),
                important: false,
            }],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.margin_top, LengthValue::Px(10.0));
    assert_eq!(div_style.margin_right, LengthValue::Px(20.0));
    assert_eq!(div_style.margin_bottom, LengthValue::Px(10.0));
    assert_eq!(div_style.margin_left, LengthValue::Px(20.0));
}

#[test]
fn test_shorthand_padding_in_style_computation() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![Declaration {
                property: "padding".to_string(),
                value: "5px".to_string(),
                important: false,
            }],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.padding_top, LengthValue::Px(5.0));
    assert_eq!(div_style.padding_right, LengthValue::Px(5.0));
    assert_eq!(div_style.padding_bottom, LengthValue::Px(5.0));
    assert_eq!(div_style.padding_left, LengthValue::Px(5.0));
}

#[test]
fn test_shorthand_border_in_style_computation() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![Declaration {
                property: "border".to_string(),
                value: "1px solid red".to_string(),
                important: false,
            }],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.border_top_width, LengthValue::Px(1.0));
    assert_eq!(div_style.border_right_width, LengthValue::Px(1.0));
    assert_eq!(div_style.border_bottom_width, LengthValue::Px(1.0));
    assert_eq!(div_style.border_left_width, LengthValue::Px(1.0));
    assert_eq!(div_style.border_top_style, property::BorderStyleValue::Solid);
    assert_eq!(div_style.border_top_color, ColorValue::Rgba(255, 0, 0, 255));
}

#[test]
/// R2356: longhand 关键字大小写不敏感（CSS Syntax §：所有关键字大小写不敏感）。
/// 覆盖 parse.rs 多个此前大小写敏感的 match 解析器：border-style/text-align/white-space/cursor。
fn test_longhand_keyword_case_insensitive() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let declarations = vec![
        Declaration {
            property: "border-top-style".to_string(),
            value: "SOLID".to_string(),
            important: false,
        },
        Declaration {
            property: "text-align".to_string(),
            value: "CENTER".to_string(),
            important: false,
        },
        Declaration {
            property: "white-space".to_string(),
            value: "NOWRAP".to_string(),
            important: false,
        },
        Declaration {
            property: "cursor".to_string(),
            value: "POINTER".to_string(),
            important: false,
        },
        Declaration {
            property: "transform-style".to_string(),
            value: "PRESERVE-3D".to_string(),
            important: false,
        },
        Declaration {
            property: "backface-visibility".to_string(),
            value: "HIDDEN".to_string(),
            important: false,
        },
    ];
    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations,
            apply_expanded: false,
        })],
    }];
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(
        div_style.border_top_style,
        property::BorderStyleValue::Solid,
        "border-top-style: SOLID 应识别为 Solid"
    );
    assert_eq!(
        div_style.text_align,
        property::TextAlignValue::Center,
        "text-align: CENTER"
    );
    assert_eq!(
        div_style.white_space,
        property::WhiteSpaceValue::Nowrap,
        "white-space: NOWRAP"
    );
    assert_eq!(div_style.cursor, property::CursorValue::Pointer, "cursor: POINTER");
    assert_eq!(
        div_style.transform_style,
        property::TransformStyleValue::Preserve3d,
        "transform-style: PRESERVE-3D"
    );
    assert_eq!(
        div_style.backface_visibility,
        property::BackfaceVisibilityValue::Hidden,
        "backface-visibility: HIDDEN"
    );
}

#[test]
/// R2357: 枚举关键字大小写不敏感——cascade.rs `is_invalid_enum_value` 用 css-parser
/// parse_* 判合法性，大小写敏感会把 `display: FLEX`/`position: ABSOLUTE` 等误判非法
/// 并在级联时丢弃（回退默认）。验证全大写枚举值能通过级联并应用。
fn test_enum_keyword_case_insensitive_not_dropped() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let declarations = vec![
        Declaration {
            property: "display".to_string(),
            value: "FLEX".to_string(),
            important: false,
        },
        Declaration {
            property: "position".to_string(),
            value: "ABSOLUTE".to_string(),
            important: false,
        },
        Declaration {
            property: "flex-direction".to_string(),
            value: "COLUMN".to_string(),
            important: false,
        },
        Declaration {
            property: "visibility".to_string(),
            value: "HIDDEN".to_string(),
            important: false,
        },
    ];
    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations,
            apply_expanded: false,
        })],
    }];
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    // display: FLEX 不应被级联当非法丢弃（默认是 Block/Inline）
    assert_eq!(div_style.display, DisplayValue::Flex, "display: FLEX");
    assert_eq!(
        div_style.position,
        property::PositionValue::Absolute,
        "position: ABSOLUTE"
    );
    assert_eq!(
        div_style.flex_direction,
        property::FlexDirectionValue::Column,
        "flex-direction: COLUMN"
    );
    assert_eq!(
        div_style.visibility,
        property::VisibilityValue::Hidden,
        "visibility: HIDDEN"
    );
}

#[test]
/// k313: column-count math 形级联放行（css-values-4 §10.5 顶层 math function
/// 可用于 <integer [1,∞]> 文法位）——is_invalid_enum_value 早投门曾按纯 u32
/// 文法把 calc 形整条级联误丢（progress-computed column-count 链 gcs=auto、
/// probe6 D4 calc(2*3) 同死；style-system apply 臂 k312 已绿，误投在早投层）。
/// 三语义分账：字面非法 -1 维持 parse-drop（R2066——前值 4 幸存）；math 值域
/// 外 calc(-1) 级联放行但 apply 求值不生效（引擎 apply 失败路径保持既有字段
/// 值，前值 4 幸存）；math 合法 calc(2 * 3) 落 Number(6)。
fn test_column_count_math_form_cascade_gate() {
    // 字面非法 parse-drop：column-count:4 后跟 -1，4 幸存（R2066 原语义）。
    let (doc, _html, _body, div, _p) = make_test_dom();
    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![
                Declaration {
                    property: "column-count".to_string(),
                    value: "4".to_string(),
                    important: false,
                },
                Declaration {
                    property: "column-count".to_string(),
                    value: "-1".to_string(),
                    important: false,
                },
            ],
            apply_expanded: false,
        })],
    }];
    let styles = StyleSystem::new().compute_styles(&doc, &stylesheets);
    let s = styles.get(&div).expect("div should have style");
    assert_eq!(
        s.column_count,
        crate::property::types::ColumnCountComputedValue::Number(4),
        "literal -1 parse-drops, earlier 4 survives"
    );

    // math 值域外：calc(-1) 级联放行但 apply 求值 v<1 不生效——引擎 apply 失败
    // 路径保持既有字段值，前值 4 幸存（spec 严格 IACVT 前值不复活属全引擎
    // apply 失败路径同族偏差，非本刀范围；钉面按引擎实证合同）。
    let (doc, _html, _body, div, _p) = make_test_dom();
    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![
                Declaration {
                    property: "column-count".to_string(),
                    value: "4".to_string(),
                    important: false,
                },
                Declaration {
                    property: "column-count".to_string(),
                    value: "calc(-1)".to_string(),
                    important: false,
                },
            ],
            apply_expanded: false,
        })],
    }];
    let styles = StyleSystem::new().compute_styles(&doc, &stylesheets);
    let s = styles.get(&div).expect("div should have style");
    assert_eq!(
        s.column_count,
        crate::property::types::ColumnCountComputedValue::Number(4),
        "calc(-1) out-of-range no-ops, earlier 4 survives (apply-failure keeps prior)"
    );

    // math 合法：calc(2 * 3) 级联放行 + apply 求值落 Number(6)。
    let (doc, _html, _body, div, _p) = make_test_dom();
    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![Declaration {
                property: "column-count".to_string(),
                value: "calc(2 * 3)".to_string(),
                important: false,
            }],
            apply_expanded: false,
        })],
    }];
    let styles = StyleSystem::new().compute_styles(&doc, &stylesheets);
    let s = styles.get(&div).expect("div should have style");
    assert_eq!(
        s.column_count,
        crate::property::types::ColumnCountComputedValue::Number(6),
        "calc(2 * 3) cascades through and applies"
    );
}

#[test]
fn test_shorthand_overflow_in_style_computation() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![Declaration {
                property: "overflow".to_string(),
                value: "hidden".to_string(),
                important: false,
            }],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.overflow_x, OverflowValue::Hidden);
    assert_eq!(div_style.overflow_y, OverflowValue::Hidden);
}

#[test]
fn test_shorthand_border_radius_in_style_computation() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![Declaration {
                property: "border-radius".to_string(),
                value: "5px 10px".to_string(),
                important: false,
            }],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.border_top_left_radius, LengthValue::Px(5.0));
    assert_eq!(div_style.border_top_right_radius, LengthValue::Px(10.0));
    assert_eq!(div_style.border_bottom_right_radius, LengthValue::Px(5.0));
    assert_eq!(div_style.border_bottom_left_radius, LengthValue::Px(10.0));
}

#[test]
fn test_shorthand_margin_with_longhand_override() {
    // margin 简写设置后，后面的 longhand 应该覆盖
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![
                Declaration {
                    property: "margin".to_string(),
                    value: "10px".to_string(),
                    important: false,
                },
                Declaration {
                    property: "margin-top".to_string(),
                    value: "20px".to_string(),
                    important: false,
                },
            ],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    // margin-top 被 longhand 覆盖为 20px
    assert_eq!(div_style.margin_top, LengthValue::Px(20.0));
    // 其他边保持 10px
    assert_eq!(div_style.margin_right, LengthValue::Px(10.0));
}

// ── 媒体查询端到端测试 ──

#[test]
fn test_media_query_applies_when_condition_matches() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();
    sys.set_viewport(1024.0, 768.0); // 宽屏

    // @media (min-width: 600px) { div { color: red; } }
    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::At(zero_css_parser::ast::AtRule {
            name: "media".to_string(),
            prelude: "(min-width: 600px)".to_string(),
            body: zero_css_parser::ast::AtRuleBody::Block(vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "red".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })]),
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.color, ColorValue::Rgba(255, 0, 0, 255));
}

#[test]
fn test_media_query_skips_when_condition_fails() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();
    sys.set_viewport(400.0, 300.0); // 窄屏

    // @media (min-width: 600px) { div { color: red; } }
    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::At(zero_css_parser::ast::AtRule {
            name: "media".to_string(),
            prelude: "(min-width: 600px)".to_string(),
            body: zero_css_parser::ast::AtRuleBody::Block(vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "red".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })]),
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    // 条件不满足，color 保持默认黑色
    assert_eq!(div_style.color, ColorValue::Rgba(0, 0, 0, 255));
}

#[test]
fn test_media_print_not_applied_in_screen_mode() {
    // R1981：默认渲染媒体 = Screen，`@media print` 规则不应生效（CSS §7）。
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0); // 默认 Screen（不调 set_media_type）。

    // @media print { div { color: red; } }
    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::At(zero_css_parser::ast::AtRule {
            name: "media".to_string(),
            prelude: "print".to_string(),
            body: zero_css_parser::ast::AtRuleBody::Block(vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "red".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })]),
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    // Screen 模式下 @media print 不应用，color 保持默认黑色。
    assert_eq!(div_style.color, ColorValue::Rgba(0, 0, 0, 255));
}

#[test]
fn test_media_print_applied_in_print_mode() {
    // R1981：set_media_type(Print) 后，`@media print` 规则生效，`@media screen` 规则失效。
    let (doc, _html, _body, div, p) = make_test_dom();
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    sys.set_media_type(zero_css_parser::media_query::MediaType::Print);

    // @media print { div { color: red; } }  —— Print 模式应生效
    // @media screen { p { color: blue; } }  —— Print 模式应失效（screen != print）
    let stylesheets = vec![Stylesheet {
        rules: vec![
            Rule::At(zero_css_parser::ast::AtRule {
                name: "media".to_string(),
                prelude: "print".to_string(),
                body: zero_css_parser::ast::AtRuleBody::Block(vec![Rule::Style(StyleRule {
                    selectors: vec![make_tag_selector("div")],
                    declarations: vec![Declaration {
                        property: "color".to_string(),
                        value: "red".to_string(),
                        important: false,
                    }],
                    apply_expanded: false,
                })]),
            }),
            Rule::At(zero_css_parser::ast::AtRule {
                name: "media".to_string(),
                prelude: "screen".to_string(),
                body: zero_css_parser::ast::AtRuleBody::Block(vec![Rule::Style(StyleRule {
                    selectors: vec![make_tag_selector("p")],
                    declarations: vec![Declaration {
                        property: "color".to_string(),
                        value: "blue".to_string(),
                        important: false,
                    }],
                    apply_expanded: false,
                })]),
            }),
        ],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    let p_style = styles.get(&p).expect("p should have style");
    // @media print 生效：div color = red。
    assert_eq!(div_style.color, ColorValue::Rgba(255, 0, 0, 255));
    // @media screen 失效：p 未被设为 blue。p 是 div 的子元素，color 继承自 div 的 red
    // （若 @media screen 生效，p 应为 blue；此处为 red 证明 screen 规则未应用）。
    assert_eq!(p_style.color, ColorValue::Rgba(255, 0, 0, 255));
}

#[test]
fn test_media_query_with_regular_rules() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);

    // 正常规则 + @media 规则
    let stylesheets = vec![Stylesheet {
        rules: vec![
            // 基础样式
            Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "blue".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            }),
            // 响应式样式
            Rule::At(zero_css_parser::ast::AtRule {
                name: "media".to_string(),
                prelude: "(min-width: 600px)".to_string(),
                body: zero_css_parser::ast::AtRuleBody::Block(vec![Rule::Style(StyleRule {
                    selectors: vec![make_tag_selector("div")],
                    declarations: vec![Declaration {
                        property: "margin-top".to_string(),
                        value: "20px".to_string(),
                        important: false,
                    }],
                    apply_expanded: false,
                })]),
            }),
        ],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    // 基础样式应用
    assert_eq!(div_style.color, ColorValue::Rgba(0, 0, 255, 255));
    // @media 条件满足，响应式样式也应用
    assert_eq!(div_style.margin_top, LengthValue::Px(20.0));
}

#[test]
fn test_media_query_no_viewport_skips() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();
    // 不设置视口

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::At(zero_css_parser::ast::AtRule {
            name: "media".to_string(),
            prelude: "(min-width: 600px)".to_string(),
            body: zero_css_parser::ast::AtRuleBody::Block(vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "red".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })]),
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    // 没有视口信息，@media 不应用
    assert_eq!(div_style.color, ColorValue::Rgba(0, 0, 0, 255));
}

// ── @supports 端到端测试 ──

#[test]
fn test_supports_applies_when_condition_met() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: zero_css_parser::ast::SupportsCondition::Property("display".to_string(), "grid".to_string()),
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "display".to_string(),
                    value: "grid".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.display, DisplayValue::Grid);
}

#[test]
fn test_supports_transform_origin_spaced_math_lengths() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: zero_css_parser::ast::SupportsCondition::Property(
                "transform-origin".to_string(),
                "calc(10px + 5px) min(20%, 30%)".to_string(),
            ),
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "red".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.color, ColorValue::Rgba(255, 0, 0, 255));
}

#[test]
fn test_supports_transform_origin_rejects_unclosed_math_length() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: zero_css_parser::ast::SupportsCondition::Property(
                "transform-origin".to_string(),
                "calc(10px + 5px 20px".to_string(),
            ),
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "red".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.color, ColorValue::Rgba(0, 0, 0, 255));
}

#[test]
fn test_supports_gap_spaced_math_lengths() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: zero_css_parser::ast::SupportsCondition::Property(
                "gap".to_string(),
                "calc(1px + 2px) min(10%, 20%)".to_string(),
            ),
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "display".to_string(),
                    value: "grid".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.display, DisplayValue::Grid);
}

#[test]
fn test_supports_gap_rejects_unclosed_math_length() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: zero_css_parser::ast::SupportsCondition::Property(
                "gap".to_string(),
                "calc(1px + 2px 4px".to_string(),
            ),
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "display".to_string(),
                    value: "grid".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.display, DisplayValue::Block);
}

#[test]
fn test_supports_skips_when_condition_not_met() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: zero_css_parser::ast::SupportsCondition::Property(
                "display".to_string(),
                "unknown-value".to_string(),
            ),
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "red".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.color, ColorValue::Rgba(0, 0, 0, 255));
}

#[test]
fn test_supports_not_condition() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: zero_css_parser::ast::SupportsCondition::Not(Box::new(
                zero_css_parser::ast::SupportsCondition::Property("display".to_string(), "grid".to_string()),
            )),
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "red".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.color, ColorValue::Rgba(0, 0, 0, 255));
}

#[test]
fn test_supports_and_condition() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: zero_css_parser::ast::SupportsCondition::And(vec![
                zero_css_parser::ast::SupportsCondition::Property("display".to_string(), "flex".to_string()),
                zero_css_parser::ast::SupportsCondition::Property("color".to_string(), "blue".to_string()),
            ]),
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "green".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.color, ColorValue::Rgba(0, 128, 0, 255));
}

#[test]
fn test_supports_or_condition() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: zero_css_parser::ast::SupportsCondition::Or(vec![
                zero_css_parser::ast::SupportsCondition::Property("display".to_string(), "unknown".to_string()),
                zero_css_parser::ast::SupportsCondition::Property("display".to_string(), "flex".to_string()),
            ]),
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "red".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.color, ColorValue::Rgba(255, 0, 0, 255));
}

#[test]
fn test_supports_with_regular_rules() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![
            Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "blue".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            }),
            Rule::Supports(zero_css_parser::ast::SupportsRule {
                condition: zero_css_parser::ast::SupportsCondition::Property("display".to_string(), "grid".to_string()),
                rules: vec![Rule::Style(StyleRule {
                    selectors: vec![make_tag_selector("div")],
                    declarations: vec![Declaration {
                        property: "margin-top".to_string(),
                        value: "20px".to_string(),
                        important: false,
                    }],
                    apply_expanded: false,
                })],
            }),
        ],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.color, ColorValue::Rgba(0, 0, 255, 255));
    assert_eq!(div_style.margin_top, LengthValue::Px(20.0));
}

// ── @supports selector() 端到端测试 ──

/// 测试 selector() 基本用法：有效的选择器应返回 true。
#[test]
fn test_supports_selector_basic() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    // @supports selector(div > .class) { div { color: red; } }
    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: zero_css_parser::ast::SupportsCondition::Selector("div > .class".to_string()),
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "red".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(
        div_style.color,
        ColorValue::Rgba(255, 0, 0, 255),
        "selector(div > .class) 应该评估为 true，颜色应为红色"
    );
}

/// 测试 selector() 复杂伪类：有效的 :is() 选择器应返回 true。
#[test]
fn test_supports_selector_complex() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    // @supports selector(:is(div, span)) { div { color: green; } }
    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: zero_css_parser::ast::SupportsCondition::Selector(":is(div, span)".to_string()),
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "green".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(
        div_style.color,
        ColorValue::Rgba(0, 128, 0, 255),
        "selector(:is(div, span)) 应该评估为 true，颜色应为绿色"
    );
}

/// 测试 selector() 无效选择器应返回 false。
#[test]
fn test_supports_selector_invalid() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    // @supports selector(>>>invalid) { div { color: red; } }
    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: zero_css_parser::ast::SupportsCondition::Selector(">>>invalid".to_string()),
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "red".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(
        div_style.color,
        ColorValue::Rgba(0, 0, 0, 255),
        "selector(>>>invalid) 应该评估为 false，不应应用红色"
    );
}

/// R3879：selector() 对未知伪元素须报不支持（CSS Conditional §11）。
///
/// css-parser 容错解析把 `-` 前缀伪元素（含假名 `::-webkit-unknown-pseudo`）放行，
/// 旧逻辑「解析成功即支持」使 `not selector(::-webkit-unknown-pseudo)` 误判 false
/// （chrome：未知伪元素不支持 → not() = true）。driving: at-supports-selector-003。
#[test]
fn test_supports_selector_unknown_pseudo_element() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    // @supports not selector(::-webkit-unknown-pseudo) { div { color: green; } }
    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: zero_css_parser::ast::SupportsCondition::Not(Box::new(
                zero_css_parser::ast::SupportsCondition::Selector("::-webkit-unknown-pseudo".to_string()),
            )),
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "green".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(
        div_style.color,
        ColorValue::Rgba(0, 128, 0, 255),
        "not selector(未知伪元素) 应该评估为 true，颜色应为绿色"
    );
}

/// R3879：selector() 顶层逗号（选择器列表）语法非法 → false；括号内逗号（`:is(a, b)`）
/// 与已知伪类/伪元素（chrome 接受面）→ true。
#[test]
fn test_supports_selector_list_and_known_names() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let make = |cond: zero_css_parser::ast::SupportsCondition| Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: cond,
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "green".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    };
    use zero_css_parser::ast::SupportsCondition as C;

    // selector(div, div)：顶层逗号 → false。
    let styles = sys.compute_styles(&doc, std::slice::from_ref(&make(C::Selector("div, div".to_string()))));
    assert_eq!(
        styles.get(&div).expect("div").color,
        ColorValue::Rgba(0, 0, 0, 255),
        "selector(div, div) 选择器列表应该评估为 false"
    );

    // selector(:is(div, span))：括号内逗号合法 → true。
    let styles = sys.compute_styles(
        &doc,
        std::slice::from_ref(&make(C::Selector(":is(div, span)".to_string()))),
    );
    assert_eq!(
        styles.get(&div).expect("div").color,
        ColorValue::Rgba(0, 128, 0, 255),
        "selector(:is(div, span)) 应该评估为 true"
    );

    // selector(a:link.class#ident)：chrome 接受的复合选择器（动态态伪类 :link）→ true。
    let styles = sys.compute_styles(
        &doc,
        std::slice::from_ref(&make(C::Selector("a:link.class#ident".to_string()))),
    );
    assert_eq!(
        styles.get(&div).expect("div").color,
        ColorValue::Rgba(0, 128, 0, 255),
        "selector(a:link.class#ident) 应该评估为 true"
    );
}

/// 测试 selector() 在完整规则中的端到端应用。
#[test]
fn test_supports_selector_in_rule() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    // @supports selector(p) { div { color: red; } }
    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Supports(zero_css_parser::ast::SupportsRule {
            condition: zero_css_parser::ast::SupportsCondition::Selector("p".to_string()),
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![make_tag_selector("div")],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "red".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(
        div_style.color,
        ColorValue::Rgba(255, 0, 0, 255),
        "selector(p) 应该评估为 true，div 颜色应为红色"
    );
}

// ── Grid 属性端到端测试 ──

#[test]
fn test_grid_template_columns_end_to_end() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![
                Declaration {
                    property: "display".to_string(),
                    value: "grid".to_string(),
                    important: false,
                },
                Declaration {
                    property: "grid-template-columns".to_string(),
                    value: "100px 1fr auto".to_string(),
                    important: false,
                },
            ],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.display, DisplayValue::Grid);
    assert_eq!(div_style.grid_template_columns, Some("100px 1fr auto".to_string()));
}

#[test]
fn test_grid_template_rows_end_to_end() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![
                Declaration {
                    property: "display".to_string(),
                    value: "grid".to_string(),
                    important: false,
                },
                Declaration {
                    property: "grid-template-rows".to_string(),
                    value: "50px 1fr".to_string(),
                    important: false,
                },
            ],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.display, DisplayValue::Grid);
    assert_eq!(div_style.grid_template_rows, Some("50px 1fr".to_string()));
}

#[test]
fn test_grid_auto_flow_end_to_end() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![
                Declaration {
                    property: "display".to_string(),
                    value: "grid".to_string(),
                    important: false,
                },
                Declaration {
                    property: "grid-auto-flow".to_string(),
                    value: "column dense".to_string(),
                    important: false,
                },
            ],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.display, DisplayValue::Grid);
    assert_eq!(div_style.grid_auto_flow, property::GridAutoFlowValue::ColumnDense);
}

#[test]
fn test_grid_combined_properties_end_to_end() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![
                Declaration {
                    property: "display".to_string(),
                    value: "grid".to_string(),
                    important: false,
                },
                Declaration {
                    property: "grid-template-columns".to_string(),
                    value: "1fr 1fr".to_string(),
                    important: false,
                },
                Declaration {
                    property: "grid-template-rows".to_string(),
                    value: "auto".to_string(),
                    important: false,
                },
                Declaration {
                    property: "grid-auto-flow".to_string(),
                    value: "row".to_string(),
                    important: false,
                },
                Declaration {
                    property: "gap".to_string(),
                    value: "10px".to_string(),
                    important: false,
                },
            ],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.display, DisplayValue::Grid);
    assert_eq!(div_style.grid_template_columns, Some("1fr 1fr".to_string()));
    assert_eq!(div_style.grid_template_rows, Some("auto".to_string()));
    assert_eq!(div_style.grid_auto_flow, property::GridAutoFlowValue::Row);
    assert_eq!(div_style.gap, LengthValue::Px(10.0));
}

#[test]
fn test_grid_unset_uses_initial() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![
                Declaration {
                    property: "display".to_string(),
                    value: "grid".to_string(),
                    important: false,
                },
                Declaration {
                    property: "grid-auto-flow".to_string(),
                    value: "unset".to_string(),
                    important: false,
                },
            ],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    // grid-auto-flow is not inherited, unset = initial = Row
    assert_eq!(div_style.grid_auto_flow, property::GridAutoFlowValue::Row);
}

#[test]
fn test_grid_default_values_no_css() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![];
    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div should have style");
    assert_eq!(div_style.grid_template_columns, None);
    assert_eq!(div_style.grid_template_rows, None);
    assert_eq!(div_style.grid_auto_flow, property::GridAutoFlowValue::Row);
    assert_eq!(div_style.grid_column_start, property::GridLineValue::Auto);
    assert_eq!(div_style.grid_column_end, property::GridLineValue::Auto);
    assert_eq!(div_style.grid_row_start, property::GridLineValue::Auto);
    assert_eq!(div_style.grid_row_end, property::GridLineValue::Auto);
    assert_eq!(div_style.grid_auto_rows, None);
    assert_eq!(div_style.grid_auto_columns, None);
}

/// R3849：CSS Display 3 §2.6——根元素上 `display: contents` **computes to block**
///（根元素必有主盒）。driving: WPT display-contents-root-background。
#[test]
fn test_root_display_contents_blockifies_to_block() {
    let mut doc = Document::new();
    let root = doc.root();
    let html = doc.create_element("html");
    doc.append_child(root, html).unwrap();
    let body = doc.create_element("body");
    doc.append_child(html, body).unwrap();
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("html")],
            declarations: vec![Declaration {
                property: "display".to_string(),
                value: "contents".to_string(),
                important: false,
            }],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let html_style = styles.get(&html).expect("html 应该有样式");
    assert_eq!(html_style.display, DisplayValue::Block);
}

/// R3849 对照：非根元素上 `display: contents` 保持 contents。
#[test]
fn test_non_root_display_contents_stays_contents() {
    let (doc, html, body, div, _p) = make_test_dom();
    let _ = html;
    let mut sys = StyleSystem::new();

    let stylesheets = vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: vec![Declaration {
                property: "display".to_string(),
                value: "contents".to_string(),
                important: false,
            }],
            apply_expanded: false,
        })],
    }];

    let styles = sys.compute_styles(&doc, &stylesheets);
    let div_style = styles.get(&div).expect("div 应该有样式");
    assert_eq!(div_style.display, DisplayValue::Contents);
}

/// css-values-4 §attr security：`--s: attr(href)` 替换产物经 var() 进入取
/// URL 属性（background-image）→ 整条声明丢弃（IACVT 回落初值 none）。
/// 驱动：WPT css-values attr-security-animation/transition/universal-selector
/// 三页 `image-set(var(--s))` 链（g45 image-set 文法位放行后暴露）。
/// <https://drafts.csswg.org/css-values-4/#attr-security>
#[test]
fn test_attr_taint_via_custom_property_drops_url_target() {
    let (mut doc, _html, _body, div, _p) = make_test_dom();
    doc.set_attribute(div, "href", "https://does-not-exist.test/404.png");
    let mut sys = StyleSystem::new();

    let decls = |property: &str, value: &str| Declaration {
        property: property.to_string(),
        value: value.to_string(),
        important: false,
    };
    let rules = |declarations: Vec<Declaration>| Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations,
            apply_expanded: false,
        })],
    };

    let style = sys.compute_element_style(
        &doc,
        div,
        &[rules(vec![
            decls("--s", "attr(href)"),
            decls("background-image", "image-set(var(--s))"),
        ])],
        None,
    );
    assert!(
        style.background_image.is_empty(),
        "attr() 污染经自定义项传播的 background-image 声明应整条丢弃，实际 {:?}",
        style.background_image
    );

    // 负钉：未引用污染项的取 URL 属性不受牵连。
    let style2 = sys.compute_element_style(
        &doc,
        div,
        &[rules(vec![
            decls("--s", "attr(href)"),
            decls("background-image", "linear-gradient(red)"),
        ])],
        None,
    );
    assert!(
        !style2.background_image.is_empty(),
        "未引用污染项的 background-image 不应被丢弃，实际 {:?}",
        style2.background_image
    );
}

#[test]
/// mask 简写 reset 级联语义（css-masking-1 §3.10）：先设 mask 长手与
/// mask-border-* 五长手非初值，再设 mask 简写——expand_mask 的 13 声明在
/// 源序后位（position 更大），级联胜出 = 全部长手回初值（驱动页：
/// css/css-masking/mask-shorthand-subproperties-reset.html）。
/// https://drafts.fxtf.org/css-masking/#the-mask
fn test_mask_shorthand_reset_cascade_wins() {
    use crate::cascade::{CascadeOrder, CascadedDeclaration, Origin, cascade};
    // 18 声明照 cascade 真实 expand 输出序（5 显式长手 + mask 展开 13）
    let d: Vec<(String, String)> = vec![
        ("mask-border-outset".into(), "10px 20px 30px 40px".into()),
        ("mask-border-repeat".into(), "round space".into()),
        ("mask-border-slice".into(), "1 2 3 4 fill".into()),
        ("mask-border-source".into(), "url(\"#mask-border\")".into()),
        ("mask-border-width".into(), "10px 20px 30px 40px".into()),
        ("mask-image".into(), "url(\"#mask\")".into()),
        ("mask-mode".into(), "match-source".into()),
        ("mask-position".into(), "0% 0%".into()),
        ("mask-size".into(), "auto".into()),
        ("mask-repeat".into(), "repeat".into()),
        ("mask-origin".into(), "border-box".into()),
        ("mask-clip".into(), "border-box".into()),
        ("mask-composite".into(), "add".into()),
        ("mask-border-source".into(), "none".into()),
        ("mask-border-slice".into(), "0".into()),
        ("mask-border-width".into(), "auto".into()),
        ("mask-border-outset".into(), "0".into()),
        ("mask-border-repeat".into(), "stretch".into()),
    ];
    let decls: Vec<CascadedDeclaration> = d
        .iter()
        .enumerate()
        .map(|(i, (p, v))| CascadedDeclaration {
            property: p.as_str(),
            value: v.as_str(),
            order: CascadeOrder::new(Origin::Author, None, (1, 0, 0), i, false),
        })
        .collect();
    let result = cascade(decls, false);
    // 五 mask-border reset 胜出（初值串）
    assert_eq!(result.get("mask-border-outset").map(String::as_str), Some("0"));
    assert_eq!(result.get("mask-border-repeat").map(String::as_str), Some("stretch"));
    assert_eq!(result.get("mask-border-slice").map(String::as_str), Some("0"));
    assert_eq!(result.get("mask-border-source").map(String::as_str), Some("none"));
    assert_eq!(result.get("mask-border-width").map(String::as_str), Some("auto"));
    // mask-image 同胜（简写自身展开值保形）
    assert_eq!(result.get("mask-image").map(String::as_str), Some("url(\"#mask\")"));
}

// ── 刀k383⑭（wptfyi-css，2026-12-16）：grid-lanes 串棱＋blockification 通道 ──
// (a) 串棱存取：display grid-lanes 域值形串保真入 display_lanes_canonical（css-grid-3
//     §grid-lanes-containers），非 lanes 域恒 None；(b) cascade 期块化（CSS2 §9.7 /
//     css-display-3 §2.7）：float≠none 或 position absolute/fixed 触发，枚举与串棱
//     同步块化。表域以 WPT css-display/parsing/display-computed displayValues 锚。

/// k383⑭ helper：tag 选择器单规则样式表（声明按序展开）。
fn k38314_sheet(decls: &[(&str, &str)]) -> Vec<Stylesheet> {
    vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: decls
                .iter()
                .map(|(p, v)| Declaration {
                    property: p.to_string(),
                    value: v.to_string(),
                    important: false,
                })
                .collect(),
            apply_expanded: false,
        })],
    }]
}

#[test]
fn k38314_lanes_string_fidelity_applies() {
    // grid-lanes 域三形串棱 Some、枚举 Grid 直映（布局分派不动）；串形保真：
    // 单词/组合两词/单词 legacy 各回原词。
    for (value, expected) in [
        ("grid-lanes", "grid-lanes"),
        ("inline-grid-lanes", "inline-grid-lanes"),
        ("inline grid-lanes", "inline grid-lanes"),
        ("block grid-lanes", "grid-lanes"),
    ] {
        let (doc, _html, _body, div, _p) = make_test_dom();
        let mut sys = StyleSystem::new();
        let styles = sys.compute_styles(&doc, &k38314_sheet(&[("display", value)]));
        let st = styles.get(&div).expect("div 应有样式");
        assert_eq!(st.display, DisplayValue::Grid, "display: {value} 枚举应近似 Grid");
        assert_eq!(
            st.display_lanes_canonical.as_deref(),
            Some(expected),
            "display: {value} 串棱应保 {expected}"
        );
    }
}

#[test]
fn k38314_non_lanes_display_keeps_slot_none() {
    // 非 lanes 域恒 None（串棱只为 grid-lanes 串保真而生，不承载全值串）。
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &k38314_sheet(&[("display", "block")]));
    let st = styles.get(&div).expect("div 应有样式");
    assert_eq!(st.display, DisplayValue::Block);
    assert_eq!(st.display_lanes_canonical, None);
}

#[test]
fn k38314_float_blockifies_lanes_string_and_position_triggers_table() {
    // float 触发：inline 形串棱块化 `grid-lanes`（css-grid-3：无 inline lanes
    // 语义，浮动语境块化）；block 形原样。position absolute 触发：inline-table
    // → table（§2.7 position 半区，此前 cascade 表只查 float）。
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(
        &doc,
        &k38314_sheet(&[("float", "left"), ("display", "inline-grid-lanes")]),
    );
    let st = styles.get(&div).expect("div 应有样式");
    assert_eq!(st.display, DisplayValue::Grid);
    assert_eq!(st.display_lanes_canonical.as_deref(), Some("grid-lanes"));

    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(
        &doc,
        &k38314_sheet(&[("position", "absolute"), ("display", "inline-table")]),
    );
    let st = styles.get(&div).expect("div 应有样式");
    assert_eq!(st.display, DisplayValue::Table);
    assert_eq!(st.display_lanes_canonical, None);
}

#[test]
fn k38314_blockify_table_invariants() {
    // 不变域钉面：list-item 浮动保持（CSS2 §9.7 无 list-item 臂）；float 的
    // block 形 lanes 串棱原样；position static 无触发（inline-table 保持）。
    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &k38314_sheet(&[("float", "right"), ("display", "list-item")]));
    let st = styles.get(&div).expect("div 应有样式");
    assert_eq!(st.display, DisplayValue::ListItem);

    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &k38314_sheet(&[("float", "right"), ("display", "grid-lanes")]));
    let st = styles.get(&div).expect("div 应有样式");
    assert_eq!(st.display, DisplayValue::Grid);
    assert_eq!(st.display_lanes_canonical.as_deref(), Some("grid-lanes"));

    let (doc, _html, _body, div, _p) = make_test_dom();
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &k38314_sheet(&[("display", "inline-table")]));
    let st = styles.get(&div).expect("div 应有样式");
    assert_eq!(st.display, DisplayValue::InlineTable);
}

// ── 刀 k38371（wptfyi-css，2026-12-21）：text/white-space 家族同块多键定序 ──
// text-wrap-mode 槽被 text-wrap 与 white-space 双简写共享（css-text-4
// §text-wrap-property/§white-space-property），级联胜者 map 迭代序不定时
// 同块 `{text-wrap:…; white-space:…}` 应用顺序随进程翻硬币——主循环后按
// CascadeOrder 升序重应用家族键胜者（源序语义：后声明胜共享槽）。

/// k38371 helper：tag 选择器单规则样式表（声明按源序展开）。
fn k38371_sheet(decls: &[(&str, &str)]) -> Vec<Stylesheet> {
    vec![Stylesheet {
        rules: vec![Rule::Style(StyleRule {
            selectors: vec![make_tag_selector("div")],
            declarations: decls
                .iter()
                .map(|(p, v)| Declaration {
                    property: p.to_string(),
                    value: v.to_string(),
                    important: false,
                })
                .collect(),
            apply_expanded: false,
        })],
    }]
}

#[test]
fn k38371_tw_ws_family_same_block_source_order_wins() {
    use crate::property::{TextWrapModeValue, TextWrapStyleValue, serialize_text_wrap_shorthand};
    // 40 轮 × 每次 compute 独立 HashMap 实例（RandomState 每实例重播种）——
    // 覆盖胜者 map 迭代序分布，钉死「源序后位胜共享槽」。
    for round in 0..40 {
        // 源序：white-space 后位 → 复位 mode 分量（style=balance 保持）→ "balance"。
        {
            let (doc, _html, _body, div, _p) = make_test_dom();
            let mut sys = StyleSystem::new();
            let styles = sys.compute_styles(
                &doc,
                &k38371_sheet(&[("text-wrap", "nowrap balance"), ("white-space", "normal")]),
            );
            let st = styles.get(&div).expect("div 应有样式");
            assert_eq!(
                (st.text_wrap_mode, st.text_wrap_style),
                (TextWrapModeValue::Wrap, TextWrapStyleValue::Balance),
                "round {round}: ws 后位应复位 mode 保持 style"
            );
            assert_eq!(
                serialize_text_wrap_shorthand(&st.text_wrap_mode, &st.text_wrap_style),
                "balance",
                "round {round}: canonical 序列化"
            );
        }
        // 源序：text-wrap 后位 → tw 胜 mode（ws 的 collapse/trim 槽各落各值）。
        {
            let (doc, _html, _body, div, _p) = make_test_dom();
            let mut sys = StyleSystem::new();
            let styles = sys.compute_styles(
                &doc,
                &k38371_sheet(&[("white-space", "normal"), ("text-wrap", "nowrap balance")]),
            );
            let st = styles.get(&div).expect("div 应有样式");
            assert_eq!(
                (st.text_wrap_mode, st.text_wrap_style),
                (TextWrapModeValue::Nowrap, TextWrapStyleValue::Balance),
                "round {round}: tw 后位应胜共享 mode 槽"
            );
            assert_eq!(
                serialize_text_wrap_shorthand(&st.text_wrap_mode, &st.text_wrap_style),
                "nowrap balance",
                "round {round}: canonical 序列化"
            );
        }
        // 长手同块（text-wrap + white-space-collapse 无共享槽）——顺序无关钉形。
        {
            let (doc, _html, _body, div, _p) = make_test_dom();
            let mut sys = StyleSystem::new();
            let styles = sys.compute_styles(
                &doc,
                &k38371_sheet(&[("text-wrap", "nowrap balance"), ("white-space-collapse", "preserve")]),
            );
            let st = styles.get(&div).expect("div 应有样式");
            assert_eq!(
                serialize_text_wrap_shorthand(&st.text_wrap_mode, &st.text_wrap_style),
                "nowrap balance",
                "round {round}: 无共享槽长手不扰动 tw 双槽"
            );
        }
    }
}

// 刀 k38371：mode 共享槽归属哨钉形（css-text-4 §white-space-property
// §text-wrap-property）。text-wrap 简写 verbatim 入级联表（无 cascade 展开
// 面），子简写声明的 mode 分量不得被 white-space 填充的父 mode 回填覆盖。

/// k38371 helper：div 父 + p 子双规则样式表（父子声明各按源序展开）。
fn k38371_parent_child_sheet(parent_decls: &[(&str, &str)], child_decls: &[(&str, &str)]) -> Vec<Stylesheet> {
    let rule = |tag: &str, decls: &[(&str, &str)]| -> Rule {
        Rule::Style(StyleRule {
            selectors: vec![make_tag_selector(tag)],
            declarations: decls
                .iter()
                .map(|(p, v)| Declaration {
                    property: p.to_string(),
                    value: v.to_string(),
                    important: false,
                })
                .collect(),
            apply_expanded: false,
        })
    };
    vec![Stylesheet {
        rules: vec![rule("div", parent_decls), rule("p", child_decls)],
    }]
}

#[test]
fn k38371_tw_reset_survives_ws_mode_backfill() {
    use crate::property::{TextWrapModeValue, TextWrapStyleValue, serialize_text_wrap_shorthand};
    // inheritance.html「Property text-wrap inherits」P2F 钉形：父 nowrap、子
    // `text-wrap: initial`（简写 reset）——子 mode 由自身声明拥有，white-space
    // 填充只继承 collapse、不得回填父 mode（单键级联表、路径确定，单轮完备）。
    {
        let (doc, _html, _body, div, p) = make_test_dom();
        let mut sys = StyleSystem::new();
        let styles = sys.compute_styles(
            &doc,
            &k38371_parent_child_sheet(&[("text-wrap", "nowrap")], &[("text-wrap", "initial")]),
        );
        let ps = styles.get(&div).expect("父 div 应有样式");
        assert_eq!(
            (ps.text_wrap_mode, ps.text_wrap_style),
            (TextWrapModeValue::Nowrap, TextWrapStyleValue::Auto),
            "父 nowrap 声明落双槽"
        );
        let cs = styles.get(&p).expect("子 p 应有样式");
        assert_eq!(
            (cs.text_wrap_mode, cs.text_wrap_style),
            (TextWrapModeValue::Wrap, TextWrapStyleValue::Auto),
            "子 initial 复位双槽不被白空间填充回填"
        );
        assert_eq!(
            serialize_text_wrap_shorthand(&cs.text_wrap_mode, &cs.text_wrap_style),
            "wrap",
            "子 canonical 序列化"
        );
    }
    // 对称侧钉形：父 nowrap balance、子 white-space: normal（verbatim 入表
    // 路径）——mode 保子 ws 声明分量（wrap）、style 仍继承父 balance。
    {
        let (doc, _html, _body, _div, p) = make_test_dom();
        let mut sys = StyleSystem::new();
        let styles = sys.compute_styles(
            &doc,
            &k38371_parent_child_sheet(&[("text-wrap", "nowrap balance")], &[("white-space", "normal")]),
        );
        let cs = styles.get(&p).expect("子 p 应有样式");
        assert_eq!(
            serialize_text_wrap_shorthand(&cs.text_wrap_mode, &cs.text_wrap_style),
            "balance",
            "子 mode 保 ws 分量、style 继承父"
        );
    }
}
