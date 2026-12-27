//! HTML presentational-attributes → CSS hints 测试（body/text/link bgcolor、table
//! border/cellpadding、td/th/tr bgcolor、font color/face、hr size/noshade/width/align、
//! center、img align 等）。
//!
//! R1695 从 lib.rs 内联 mod 抽到独立文件（lib.rs 减负，2116→<2000，CLAUDE.md §5）。
//! 体原为 `mod presentational_hint_tests { use super::*; ... }`，`use super::*` 保留
//!（子模块可访问父私有项），内容字节一致。
use super::*;
use zero_dom::parse_html;

#[test]
fn body_bgcolor_maps_to_background_color() {
    let doc = parse_html("<body bgcolor=\"#FFFFCC\"><p>x</p></body>");
    let body = doc.get_elements_by_tag_name("body")[0];
    let hints = collect_presentational_hints(&doc, body);
    assert!(
        hints.iter().any(|(p, v)| p == "background-color" && v == "#FFFFCC"),
        "hints: {hints:?}"
    );
}

#[test]
fn table_border_and_cell_padding_map_to_css() {
    let doc = parse_html("<table border=\"1\" cellpadding=\"6\"><tr><td>Layer</td></tr></table>");
    let table = doc.get_elements_by_tag_name("table")[0];
    let td = doc.get_elements_by_tag_name("td")[0];
    let table_hints = collect_presentational_hints(&doc, table);
    assert!(
        table_hints.iter().any(|(p, v)| p == "border" && v.contains("1px")),
        "table hints: {table_hints:?}"
    );
    let td_hints = collect_presentational_hints(&doc, td);
    assert!(
        td_hints.iter().any(|(p, v)| p == "padding" && v == "6px"),
        "td hints: {td_hints:?}"
    );
    assert!(
        td_hints.iter().any(|(p, _)| p == "border"),
        "td should inherit table border hint"
    );
}

#[test]
fn presentational_px_hints_reject_non_finite_attributes() {
    let doc = parse_html(
        "<table cellspacing=\"Infinity\" cellpadding=\"Infinity\"><tr><td>Layer</td></tr></table>\
         <hr size=\"Infinitypx\" noshade>",
    );
    let table = doc.get_elements_by_tag_name("table")[0];
    let td = doc.get_elements_by_tag_name("td")[0];
    let hr = doc.get_elements_by_tag_name("hr")[0];

    let table_hints = collect_presentational_hints(&doc, table);
    assert!(
        !table_hints.iter().any(|(p, _)| p == "border-spacing"),
        "non-finite cellspacing should not emit border-spacing: {table_hints:?}"
    );

    let td_hints = collect_presentational_hints(&doc, td);
    assert!(
        !td_hints.iter().any(|(p, _)| p == "padding"),
        "non-finite cellpadding should not emit padding: {td_hints:?}"
    );

    let hr_hints = collect_presentational_hints(&doc, hr);
    assert!(
        !hr_hints.iter().any(|(p, _)| p == "border-width"),
        "non-finite hr size should not emit border-width: {hr_hints:?}"
    );
}

/// R1716：`<table align>` 表现提示（HTML4 §11.2.4 / chromium UA）。
/// center → margin-left/right:auto；left/right → float:left/right。
#[test]
fn table_align_attr_maps_to_margin_or_float() {
    let doc = parse_html(
        "<table align=\"center\"></table>\
         <table align=\"left\"></table>\
         <table align=\"right\"></table>\
         <table align=\"bogus\"></table>",
    );
    let tables = doc.get_elements_by_tag_name("table");

    let center = collect_presentational_hints(&doc, tables[0]);
    assert!(
        center.iter().any(|(p, v)| p == "margin-left" && v == "auto")
            && center.iter().any(|(p, v)| p == "margin-right" && v == "auto"),
        "align=center → margin auto: {center:?}"
    );
    assert!(
        !center.iter().any(|(p, _)| p == "float"),
        "align=center should not float: {center:?}"
    );

    let left = collect_presentational_hints(&doc, tables[1]);
    assert!(
        left.iter().any(|(p, v)| p == "float" && v == "left"),
        "align=left → float:left: {left:?}"
    );

    let right = collect_presentational_hints(&doc, tables[2]);
    assert!(
        right.iter().any(|(p, v)| p == "float" && v == "right"),
        "align=right → float:right: {right:?}"
    );

    let bad = collect_presentational_hints(&doc, tables[3]);
    assert!(
        !bad.iter().any(|(p, _)| p == "float") && !bad.iter().any(|(p, _)| p == "margin-left"),
        "bogus align should emit no hint: {bad:?}"
    );
}

#[test]
fn anchor_ua_uses_body_link_color() {
    let doc = parse_html("<body LINK=\"#0000EE\"><a href=\"#\">x</a></body>");
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let a_id = doc.get_elements_by_tag_name("a")[0];
    let style = styles.get(&a_id).expect("anchor styled");
    assert!(
        matches!(&style.color, zero_css_parser::values::ColorValue::Rgba(0, 0, 238, _)),
        "link color {:?}",
        style.color
    );
}

#[test]
fn tr_bgcolor_applies_to_cells_not_row() {
    let doc = parse_html("<table><tr bgcolor=\"#CCCCCC\"><th>Layer</th><td>x</td></tr></table>");
    let tr = doc.get_elements_by_tag_name("tr")[0];
    let th = doc.get_elements_by_tag_name("th")[0];
    let tr_hints = collect_presentational_hints(&doc, tr);
    assert!(
        !tr_hints.iter().any(|(p, _)| p == "background-color"),
        "tr should not get row-wide bgcolor: {tr_hints:?}"
    );
    let th_hints = collect_presentational_hints(&doc, th);
    assert!(
        th_hints.iter().any(|(p, v)| p == "background-color" && v == "#CCCCCC"),
        "th hints: {th_hints:?}"
    );
}

/// R1715：`<td valign>` → vertical-align 表现提示（top/middle/bottom/baseline）。
#[test]
fn td_valign_attr_maps_to_vertical_align_hint() {
    let doc = parse_html(
        "<table><tr>\
         <td valign=\"top\">a</td>\
         <td valign=\"middle\">b</td>\
         <td valign=\"bottom\">c</td>\
         <td valign=\"baseline\">d</td>\
         <td valign=\"center\">e</td>\
         <td valign=\"texttop\">f</td>\
         <td valign=\"bogus\">g</td>\
         </tr></table>",
    );
    let tds = doc.get_elements_by_tag_name("td");
    let expected = ["top", "middle", "bottom", "baseline", "middle", "text-top"];
    for (i, want) in expected.iter().enumerate() {
        let hints = collect_presentational_hints(&doc, tds[i]);
        assert!(
            hints.iter().any(|(p, v)| p == "vertical-align" && v == *want),
            "td[{}] valign should map to vertical-align:{} , got {hints:?}",
            i,
            want
        );
    }
    // 非法 valign 值不应产生 vertical-align 提示。
    let bad = collect_presentational_hints(&doc, tds[6]);
    assert!(
        !bad.iter().any(|(p, _)| p == "vertical-align"),
        "bogus valign should not emit vertical-align: {bad:?}"
    );
}

/// R1715：`<tr valign>` 传播到无自身 valign 的单元格；td 自身 valign 优先。
#[test]
fn tr_valign_propagates_and_td_override() {
    let doc = parse_html(
        "<table><tr valign=\"bottom\">\
         <td>inherited</td>\
         <td valign=\"top\">override</td>\
         </tr></table>",
    );
    let tr = doc.get_elements_by_tag_name("tr")[0];
    // tr 自身不产生 vertical-align 提示（行级 valign 只向单元格传播）。
    let tr_hints = collect_presentational_hints(&doc, tr);
    assert!(
        !tr_hints.iter().any(|(p, _)| p == "vertical-align"),
        "tr should not get its own vertical-align: {tr_hints:?}"
    );
    let tds = doc.get_elements_by_tag_name("td");
    let inh = collect_presentational_hints(&doc, tds[0]);
    assert!(
        inh.iter().any(|(p, v)| p == "vertical-align" && v == "bottom"),
        "td should inherit tr valign=bottom: {inh:?}"
    );
    let ovr = collect_presentational_hints(&doc, tds[1]);
    assert!(
        ovr.iter().any(|(p, v)| p == "vertical-align" && v == "top"),
        "td own valign should override tr: {ovr:?}"
    );
}

#[test]
fn bold_tag_gets_font_weight_from_ua() {
    let doc = parse_html("<p><b>bold</b></p>");
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let b_id = doc.get_elements_by_tag_name("b")[0];
    let style = styles.get(&b_id).expect("b styled");
    assert!(matches!(
        style.font_weight,
        zero_css_parser::values::FontWeightValue::Bold
    ));
}

/// R1690：块级元素的 UA 默认 margin（chromium UA 样式表）。ZW 此前无 → blockquote/dd/figure
/// 无缩进。钉死 blockquote/figure margin 1em 40px、dl 1em 0、dd margin-left 40px。
#[test]
fn blockquote_dd_figure_dl_get_ua_margins() {
    use zero_css_parser::values::LengthValue;
    let doc = parse_html("<body><blockquote>q</blockquote><dl><dt>t</dt><dd>d</dd></dl><figure>f</figure></body>");
    let mut system = StyleSystem::new();
    system.set_viewport(800.0, 600.0);
    let styles = system.compute_styles(&doc, &[]);
    let em = 16.0; // 默认 font-size 16px
    let check = |tag: &str, mt: f64, mr: f64, mb: f64, ml: f64| {
        let id = doc.get_elements_by_tag_name(tag)[0];
        let s = styles.get(&id).unwrap_or_else(|| panic!("{tag} styled"));
        assert!(
            matches!(s.margin_top, LengthValue::Px(v) if (v - mt).abs() < 0.5),
            "<{tag}> margin-top should be {mt}, got {:?}",
            s.margin_top
        );
        assert!(
            matches!(s.margin_right, LengthValue::Px(v) if (v - mr).abs() < 0.5),
            "<{tag}> margin-right should be {mr}, got {:?}",
            s.margin_right
        );
        assert!(
            matches!(s.margin_bottom, LengthValue::Px(v) if (v - mb).abs() < 0.5),
            "<{tag}> margin-bottom should be {mb}, got {:?}",
            s.margin_bottom
        );
        assert!(
            matches!(s.margin_left, LengthValue::Px(v) if (v - ml).abs() < 0.5),
            "<{tag}> margin-left should be {ml}, got {:?}",
            s.margin_left
        );
    };
    // 1em = 16px（默认 font-size）。
    check("blockquote", em, 40.0, em, 40.0);
    check("figure", em, 40.0, em, 40.0);
    check("dl", em, 0.0, em, 0.0);
    check("dd", 0.0, 0.0, 0.0, 40.0);
}

/// R1691/R1697：短语元素 UA font-style/text-decoration 默认（≡ i/em，chromium UA）。
/// address/cite/var/dfn → italic；u|ins → underline；s/del/strike → line-through。
#[test]
fn phrase_elements_get_ua_italic_and_decoration() {
    use crate::property::types::TextDecorationLineValue;
    use zero_css_parser::values::FontStyleValue;
    let doc = parse_html(
        "<body><address>a</address><cite>c</cite><var>v</var><dfn>d</dfn>\
             <u>u</u><ins>i</ins><s>s</s><del>x</del><strike>k</strike></body>",
    );
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    for tag in ["address", "cite", "var", "dfn"] {
        let id = doc.get_elements_by_tag_name(tag)[0];
        let s = styles.get(&id).unwrap_or_else(|| panic!("{tag} styled"));
        assert!(
            matches!(s.font_style, FontStyleValue::Italic),
            "<{tag}> should be italic from UA, got {:?}",
            s.font_style
        );
    }
    // R1697：ins 与 u 同组 underline（chromium UA `u, ins { text-decoration: underline }`）。
    for tag in ["u", "ins"] {
        let id = doc.get_elements_by_tag_name(tag)[0];
        let s = styles.get(&id).unwrap_or_else(|| panic!("{tag} styled"));
        assert!(
            matches!(
                s.text_decoration_line,
                TextDecorationLineValue {
                    underline: true,
                    overline: false,
                    line_through: false
                }
            ),
            "<{tag}> should be underline from UA, got {:?}",
            s.text_decoration_line
        );
    }
    for tag in ["s", "del", "strike"] {
        let id = doc.get_elements_by_tag_name(tag)[0];
        let s = styles.get(&id).unwrap_or_else(|| panic!("{tag} styled"));
        assert!(
            matches!(
                s.text_decoration_line,
                TextDecorationLineValue {
                    underline: false,
                    overline: false,
                    line_through: true
                }
            ),
            "<{tag}> should be line-through from UA"
        );
    }
}

/// R1692：small/sub/sup UA font-size/vertical-align（chromium smaller≈0.83em）。
#[test]
fn small_sub_sup_get_ua_font_size_and_vertical_align() {
    use crate::property::types::VerticalAlignValue;
    use zero_css_parser::values::LengthValue;
    let doc = parse_html("<body><small>s</small><sub>b</sub><sup>p</sup></body>");
    let mut system = StyleSystem::new();
    system.set_viewport(800.0, 600.0);
    let styles = system.compute_styles(&doc, &[]);
    // 0.83em × 默认 16px ≈ 13.28px。
    for tag in ["small", "sub", "sup"] {
        let id = doc.get_elements_by_tag_name(tag)[0];
        let s = styles.get(&id).unwrap_or_else(|| panic!("{tag} styled"));
        assert!(
            matches!(s.font_size, LengthValue::Px(v) if (v - 13.28).abs() < 1.0),
            "<{tag}> font-size should be ~13.28 (0.83em×16), got {:?}",
            s.font_size
        );
    }
    let sub = styles.get(&doc.get_elements_by_tag_name("sub")[0]).unwrap();
    assert!(
        matches!(sub.vertical_align, VerticalAlignValue::Sub),
        "<sub> should be vertical-align:sub"
    );
    let sup = styles.get(&doc.get_elements_by_tag_name("sup")[0]).unwrap();
    assert!(
        matches!(sup.vertical_align, VerticalAlignValue::Super),
        "<sup> should be vertical-align:super"
    );
}

/// R1714：`<big>` UA font-size:1.2em（chromium UA `larger` ≈1.2em，≡ small 0.83em 对称对）。
#[test]
fn big_gets_ua_font_size_larger() {
    use zero_css_parser::values::LengthValue;
    let doc = parse_html("<body><big>big</big></body>");
    let mut system = StyleSystem::new();
    system.set_viewport(800.0, 600.0);
    let styles = system.compute_styles(&doc, &[]);
    let id = doc.get_elements_by_tag_name("big")[0];
    let s = styles.get(&id).expect("big styled");
    // 1.2em × 默认 16px = 19.2px。
    assert!(
        matches!(s.font_size, LengthValue::Px(v) if (v - 19.2).abs() < 1.0),
        "<big> font-size should be ~19.2 (1.2em×16), got {:?}",
        s.font_size
    );
}

/// R1693：code/kbd/samp/tt → font-family:monospace（chromium UA）。
#[test]
fn code_family_gets_monospace_from_ua() {
    let doc = parse_html("<body><code>c</code><kbd>k</kbd><samp>s</samp><tt>t</tt></body>");
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    for tag in ["code", "kbd", "samp", "tt"] {
        let id = doc.get_elements_by_tag_name(tag)[0];
        let s = styles.get(&id).unwrap_or_else(|| panic!("{tag} styled"));
        assert!(
            s.font_family.iter().any(|f| f.eq_ignore_ascii_case("monospace")),
            "<{tag}> font-family should contain monospace from UA, got {:?}",
            s.font_family
        );
    }
}

/// R1698：caption → UA text-align:center（chromium UA `caption { text-align: center }`）。
/// caption-side 上下定位由 layout 独立处理（R1653），此处只验默认水平居中。
#[test]
fn caption_gets_text_align_center_from_ua() {
    use crate::property::types::TextAlignValue;
    let doc = parse_html("<body><table><caption>t</caption><tr><td>x</td></tr></table></body>");
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let cap = styles
        .get(&doc.get_elements_by_tag_name("caption")[0])
        .expect("caption styled");
    assert!(
        matches!(cap.text_align, TextAlignValue::Center),
        "<caption> should be text-align:center from UA, got {:?}",
        cap.text_align
    );
}

/// R1699：ul/ol → UA list-style-type（chromium UA `ul{disc}` / `ol{decimal}`）。
/// list-style-type 继承、CSS initial=Disc，故 ul 隐式 Disc 正确；但 ol 旧也继承 Disc
/// → 渲染圆点而非序号（BUG）。li 经继承得父 list-style-type（ul 下 li=Disc / ol 下 li=Decimal）。
#[test]
fn ul_ol_get_list_style_type_from_ua_and_inherit_to_li() {
    use zero_css_parser::values::ListStyleTypeValue;
    let doc = parse_html("<body><ul><li>u</li></ul><ol><li>o</li></ol></body>");
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let ul = styles.get(&doc.get_elements_by_tag_name("ul")[0]).expect("ul styled");
    assert!(
        matches!(ul.list_style_type, ListStyleTypeValue::Disc),
        "<ul> list-style-type should be Disc, got {:?}",
        ul.list_style_type
    );
    let ol = styles.get(&doc.get_elements_by_tag_name("ol")[0]).expect("ol styled");
    assert!(
        matches!(ol.list_style_type, ListStyleTypeValue::Decimal),
        "<ol> list-style-type should be Decimal (not inherited Disc), got {:?}",
        ol.list_style_type
    );
    // li 继承父 list-style-type：ul 下 li=Disc，ol 下 li=Decimal。
    let li_in_ul = styles
        .get(&doc.get_elements_by_tag_name("li")[0])
        .expect("li in ul styled");
    assert!(
        matches!(li_in_ul.list_style_type, ListStyleTypeValue::Disc),
        "<li> in <ul> should inherit Disc, got {:?}",
        li_in_ul.list_style_type
    );
    let li_in_ol = styles
        .get(&doc.get_elements_by_tag_name("li")[1])
        .expect("li in ol styled");
    assert!(
        matches!(li_in_ol.list_style_type, ListStyleTypeValue::Decimal),
        "<li> in <ol> should inherit Decimal, got {:?}",
        li_in_ol.list_style_type
    );
}

/// R1700：HTML4 `<ol/ul/li type>` 属性 → list-style-type（CSS2 App D 表现提示）。
/// ol type: 1/a/A/i/I → decimal/lower-alpha/upper-alpha/lower-roman/upper-roman；
/// ul type: disc/circle/square；li type 覆盖父 list-style-type。
#[test]
fn list_type_attr_maps_to_list_style_type_hint() {
    use zero_css_parser::values::ListStyleTypeValue;
    let doc = parse_html(
        "<body>\
<ol type=\"A\"><li>a</li></ol>\
<ol type=\"i\"><li>r</li></ol>\
<ul type=\"circle\"><li>c</li></ul>\
<ol><li type=\"a\">alpha-li</li></ol>",
    );
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let ol_a = styles.get(&doc.get_elements_by_tag_name("ol")[0]).unwrap();
    assert!(
        matches!(ol_a.list_style_type, ListStyleTypeValue::UpperAlpha),
        "<ol type=A> → UpperAlpha, got {:?}",
        ol_a.list_style_type
    );
    let ol_i = styles.get(&doc.get_elements_by_tag_name("ol")[1]).unwrap();
    assert!(
        matches!(ol_i.list_style_type, ListStyleTypeValue::LowerRoman),
        "<ol type=i> → LowerRoman, got {:?}",
        ol_i.list_style_type
    );
    let ul_c = styles.get(&doc.get_elements_by_tag_name("ul")[0]).unwrap();
    assert!(
        matches!(ul_c.list_style_type, ListStyleTypeValue::Circle),
        "<ul type=circle> → Circle, got {:?}",
        ul_c.list_style_type
    );
    // li type 覆盖父 ol（默认 decimal）：li[type=a] → LowerAlpha。
    let li_alpha = styles.get(&doc.get_elements_by_tag_name("li")[3]).unwrap();
    assert!(
        matches!(li_alpha.list_style_type, ListStyleTypeValue::LowerAlpha),
        "<li type=a> overrides parent → LowerAlpha, got {:?}",
        li_alpha.list_style_type
    );
}

/// R1710：HTML4 `<img border=N>` → border:Npx solid（CSS2 App D §13.7.3）。
/// 隔离实测 border 单独 net 改善（fixture 24 0.79%→0.71%）；hspace/vspace defer。
#[test]
fn img_border_attr_maps_to_border_hint() {
    use zero_css_parser::values::LengthValue;
    let doc = parse_html("<body><img src=\"x\" border=\"3\"></body>");
    let body_img = doc.get_elements_by_tag_name("img")[0];
    let hints = collect_presentational_hints(&doc, body_img);
    assert!(
        hints.iter().any(|(p, v)| p == "border" && v == "3px solid"),
        "<img border=3> → border:3px solid, got hints: {hints:?}"
    );
    // border="0" 不加边框（HTML4 border=0 显式抑制，img 默认无边框故 no-op）。
    let doc0 = parse_html("<body><img src=\"x\" border=\"0\"></body>");
    let img0 = doc0.get_elements_by_tag_name("img")[0];
    let hints0 = collect_presentational_hints(&doc0, img0);
    assert!(
        !hints0.iter().any(|(p, _)| p == "border"),
        "<img border=0> should not add border hint, got: {hints0:?}"
    );
    // computed: border=3 → border-top-width 3px solid。
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let img = styles.get(&body_img).expect("img styled");
    assert!(
        matches!(img.border_top_width, LengthValue::Px(v) if (v - 3.0).abs() < 0.01),
        "border=3 → border-top-width 3px, got {:?}",
        img.border_top_width
    );
}

/// s396：HTML rendering #attr-dimensions——object/embed width/height 内容属性映射
/// dimension 属性 hint（object-attributes 与 embed-dimension 钉面 100px/50px）。
#[test]
fn object_embed_width_height_attrs_map_to_dimension_hints() {
    let doc = parse_html("<body><object data=\"x\" width=\"100\" height=\"50\"></object></body>");
    let obj = doc.get_elements_by_tag_name("object")[0];
    let hints = collect_presentational_hints(&doc, obj);
    assert!(
        hints.iter().any(|(p, v)| p == "width" && v == "100px"),
        "object width=100 → width:100px, got hints: {hints:?}"
    );
    assert!(
        hints.iter().any(|(p, v)| p == "height" && v == "50px"),
        "object height=50 → height:50px, got hints: {hints:?}"
    );
    let doc2 = parse_html("<body><embed src=\"x\" width=\"100\" height=\"100\"></body>");
    let emb = doc2.get_elements_by_tag_name("embed")[0];
    let hints2 = collect_presentational_hints(&doc2, emb);
    assert!(
        hints2.iter().any(|(p, v)| p == "width" && v == "100px")
            && hints2.iter().any(|(p, v)| p == "height" && v == "100px"),
        "embed width/height=100 → 100px hints, got: {hints2:?}"
    );
    // 百分比透传（img 同口径）；无属性零 hint。
    let doc3 = parse_html("<body><object width=\"50%\"></object></body>");
    let obj3 = doc3.get_elements_by_tag_name("object")[0];
    let hints3 = collect_presentational_hints(&doc3, obj3);
    assert!(
        hints3.iter().any(|(p, v)| p == "width" && v == "50%") && hints3.len() == 1,
        "object width=50% → width:50% only, got: {hints3:?}"
    );
}

#[test]
fn heading_gets_ua_font_size_and_weight() {
    let doc = parse_html("<body><h1>Title</h1><h2>Section</h2></body>");
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let h1_id = doc.get_elements_by_tag_name("h1")[0];
    let h2_id = doc.get_elements_by_tag_name("h2")[0];
    let h1 = styles.get(&h1_id).expect("h1 styled");
    let h2 = styles.get(&h2_id).expect("h2 styled");
    assert_eq!(h1.font_size, zero_css_parser::values::LengthValue::Px(32.0));
    assert_eq!(h2.font_size, zero_css_parser::values::LengthValue::Px(24.0));
    assert!(matches!(h1.font_weight, zero_css_parser::values::FontWeightValue::Bold));
}

/// `<pre>`/`<xmp>`/`<listing>`/`<plaintext>` 必须从 UA 样式表继承 `white-space: pre`
/// （HTML 渲染规范）。R1658：ZW default_impl white_space 默认 Normal，pre-family 此前折叠
/// 空白/换行（真 bug）；css-text 全 1644 oracle A/B net-0（零回归）+ legacy fixture 26/35
/// 小幅改善（whitespace 保真）。monospace 字体独立 A/B 切片（font-wall 高方差）。
#[test]
fn pre_family_gets_white_space_pre_from_ua() {
    let doc = parse_html("<body><pre>p</pre><xmp>x</xmp><listing>l</listing><plaintext>t</plaintext></body>");
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    for tag in ["pre", "xmp", "listing", "plaintext"] {
        let id = doc.get_elements_by_tag_name(tag)[0];
        let style = styles.get(&id).unwrap_or_else(|| panic!("{tag} styled"));
        assert!(
            matches!(style.white_space, WhiteSpaceValue::Pre),
            "<{tag}> should inherit white-space:pre from UA stylesheet, got {:?}",
            style.white_space
        );
    }
}

/// R1685：`<mark>` 高亮文本，HTML 渲染规范 UA `mark { background-color: yellow; color: black }`。
/// ZW 默认无 → <mark> 渲成普通 inline（无高亮）。本测试钉死 UA 注入的黄底黑字。
#[test]
fn mark_gets_yellow_bg_black_color_from_ua() {
    use zero_css_parser::values::ColorValue;
    let doc = parse_html("<body><mark>hi</mark></body>");
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let id = doc.get_elements_by_tag_name("mark")[0];
    let style = styles.get(&id).expect("mark styled");
    assert!(
        matches!(style.background_color, ColorValue::Rgba(255, 255, 0, 255)),
        "<mark> should get background-color:#ffff00 from UA, got {:?}",
        style.background_color
    );
    assert!(
        matches!(style.color, ColorValue::Rgba(0, 0, 0, 255)),
        "<mark> should get color:black from UA, got {:?}",
        style.color
    );
}

/// R1659：`<input>` 是 void inline-block（无子节点），缺固有尺寸时 ZW 把 auto 宽度当全容器宽
///（fixture 37 实测 784×6）致 `<label>` 换行重叠。本测试钉死 UA 按类型注入的固有 width/height：
/// 文本类按 `size` 属性（默认 20）估宽 + 24px 内容高；checkbox/radio 固定 13px 方框；
/// submit/reset/button 按 `value` 字符数估宽。select/textarea 仍 width:auto（按内容测宽）。
#[test]
fn input_gets_intrinsic_sizing_from_ua_by_type() {
    use zero_css_parser::values::LengthValue;
    let doc = parse_html(
        "<body>\
             <input type=\"text\" value=\"Alice\">\
             <input type=\"password\">\
             <input size=\"10\">\
             <input type=\"checkbox\">\
             <input type=\"radio\">\
             <input type=\"submit\" value=\"Send\">\
             <input type=\"reset\" value=\"Clear\">\
             <select><option>x</option></select>\
             <textarea>t</textarea>\
             </body>",
    );
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let inputs = doc.get_elements_by_tag_name("input");
    // 文本类（type=text/password）：默认 size=20 → R5050 字体相对 20*ch(8)+8 = 168px
    //（默认 16px serif ch_width≈0.5em），height 24px。
    for &i in &inputs[0..2] {
        let s = styles.get(&i).expect("text input styled");
        assert!(
            matches!(s.width, LengthValue::Px(w) if (164.0..=172.0).contains(&w)),
            "text input default-size width ~168px, got {:?}",
            s.width
        );
        assert!(
            matches!(s.height, LengthValue::Px(24.0)),
            "text input content height 24px, got {:?}",
            s.height
        );
    }
    // 显式 size=10（无 type → 文本类）→ 10*8+8 = 88px（窄于默认 20）。
    let sized = styles.get(&inputs[2]).expect("size=10 input styled");
    assert!(
        matches!(sized.width, LengthValue::Px(w) if (84.0..=92.0).contains(&w)),
        "size=10 input width ~88px, got {:?}",
        sized.width
    );
    // checkbox / radio：固定 13px 方框。
    for (index, &i) in inputs[3..5].iter().enumerate() {
        let s = styles.get(&i).expect("check input styled");
        assert!(
            matches!(s.width, LengthValue::Px(13.0)),
            "checkbox/radio width 13px, got {:?}",
            s.width
        );
        assert!(
            matches!(s.height, LengthValue::Px(13.0)),
            "checkbox/radio height 13px, got {:?}",
            s.height
        );
        assert!(matches!(
            s.box_sizing,
            zero_css_parser::values::BoxSizingValue::BorderBox
        ));
        assert!(matches!(s.padding_left, LengthValue::Px(0.0)));
        assert!(matches!(s.border_left_width, LengthValue::Px(0.0)));
        assert!(matches!(
            (&s.appearance, index),
            (AppearanceComputedValue::Checkbox, 0) | (AppearanceComputedValue::Radio, 1)
        ));
    }
    // submit value="Send"（4 字符）→ 4*7+14 = 42px；reset value="Clear"（5）→ 49px。
    let submit = styles.get(&inputs[5]).expect("submit styled");
    assert!(
        matches!(submit.width, LengthValue::Px(w) if (38.0..=48.0).contains(&w)),
        "submit value=Send width ~42px, got {:?}",
        submit.width
    );
    let reset = styles.get(&inputs[6]).expect("reset styled");
    assert!(
        matches!(reset.width, LengthValue::Px(w) if (45.0..=55.0).contains(&w)),
        "reset value=Clear width ~49px, got {:?}",
        reset.width
    );
    // textarea：自 R1681 起按 cols（默认 20）/rows（默认 2）注入 UA 固有尺寸；R5050
    // 起字体相对（16px serif ch≈8px）。
    // <textarea>t</textarea>（无 cols/rows）→ width=20×8+8≈168px / height=2×19.2≈38px。
    let textarea_id = doc.get_elements_by_tag_name("textarea")[0];
    let ts = styles.get(&textarea_id).expect("textarea styled");
    assert!(
        matches!(ts.width, LengthValue::Px(w) if (164.0..=172.0).contains(&w)),
        "textarea default cols=20 width ~168px, got {:?}",
        ts.width
    );
    assert!(
        matches!(ts.height, LengthValue::Px(h) if (34.0..=42.0).contains(&h)),
        "textarea default rows=2 height ~38px, got {:?}",
        ts.height
    );
}

#[test]
fn textarea_uses_cols_rows_intrinsic_size() {
    // R1681：cols/rows 属性驱动 UA 固有尺寸（≡ R1659 input size 谱系）；R5050 起字体
    // 相对（16px serif ch≈8px，row≈19.2px）。
    // cols=10 rows=4 → width=10×8+8≈88px / height=4×19.2≈77px。
    use zero_css_parser::values::LengthValue;
    let doc = parse_html("<body><textarea cols=\"10\" rows=\"4\">txt</textarea></body>");
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let ta = doc.get_elements_by_tag_name("textarea")[0];
    let s = styles.get(&ta).expect("textarea styled");
    assert!(
        matches!(s.width, LengthValue::Px(w) if (84.0..=92.0).contains(&w)),
        "textarea cols=10 width ~88px, got {:?}",
        s.width
    );
    assert!(
        matches!(s.height, LengthValue::Px(h) if (70.0..=82.0).contains(&h)),
        "textarea rows=4 height ~77px, got {:?}",
        s.height
    );
}

#[test]
fn form_control_intrinsic_sizing_rejects_non_finite_attributes() {
    use zero_css_parser::values::LengthValue;
    let doc = parse_html(
        "<body>\
             <input size=\"Infinity\">\
             <textarea cols=\"Infinity\" rows=\"Infinity\">txt</textarea>\
             </body>",
    );
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);

    let input = doc.get_elements_by_tag_name("input")[0];
    let input_style = styles.get(&input).expect("input styled");
    assert!(
        matches!(input_style.width, LengthValue::Px(w) if (164.0..=172.0).contains(&w)),
        "non-finite input size should fall back to default size=20 width ~168px, got {:?}",
        input_style.width
    );

    let textarea = doc.get_elements_by_tag_name("textarea")[0];
    let textarea_style = styles.get(&textarea).expect("textarea styled");
    assert!(
        matches!(textarea_style.width, LengthValue::Px(w) if (164.0..=172.0).contains(&w)),
        "non-finite textarea cols should fall back to default cols=20 width ~168px, got {:?}",
        textarea_style.width
    );
    assert!(
        matches!(textarea_style.height, LengthValue::Px(h) if (34.0..=42.0).contains(&h)),
        "non-finite textarea rows should fall back to default rows=2 height ~38px, got {:?}",
        textarea_style.height
    );
}

#[test]
fn select_suppresses_options_and_gets_intrinsic_width() {
    // R1679：option/optgroup UA display:none（ZW_SELECT_SUPPRESS_OPTIONS default-on）+ select
    // 固有宽 = 最宽 option 标签宽 + chrome。本测试跑在 default env（feature on）下。
    use zero_css_parser::values::{DisplayValue, LengthValue};
    assert_eq!(
        ua_default_display("option"),
        Some(DisplayValue::None),
        "option suppressed to display:none (R1679)"
    );
    assert_eq!(
        ua_default_display("optgroup"),
        Some(DisplayValue::None),
        "optgroup suppressed to display:none (R1679)"
    );

    // 两个 option：5 字符 "Volvo"（selected）+ 8 字符 "Mercedes"（最宽，决定宽）。
    let doc = parse_html(
        "<body>\
             <select>\
             <option value=\"v\" selected>Volvo</option>\
             <option value=\"m\">Mercedes</option>\
             </select>\
             </body>",
    );
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let select = doc.get_elements_by_tag_name("select")[0];
    let s = styles.get(&select).expect("select styled");
    // 8 字符 × 7 + 24 chrome = 80px（允许 ±10 容差）。
    assert!(
        matches!(s.width, LengthValue::Px(w) if (70.0..=90.0).contains(&w)),
        "select width = widest option (Mercedes 8ch) ×7 + chrome ≈80px, got {:?}",
        s.width
    );
    // option 子应 display:none。
    for opt in doc.get_elements_by_tag_name("option") {
        let os = styles.get(&opt).expect("option styled");
        assert_eq!(os.display, DisplayValue::None, "option {opt:?} display:none");
    }
}

#[test]
fn select_intrinsic_width_uses_label_attribute() {
    // R1679：option `label` 属性优先于 text content，optgroup 内 option 也计入。
    let doc = parse_html(
        "<body>\
             <select>\
             <optgroup label=\"Swedish\">\
             <option label=\"Volvo-car\">v</option>\
             </optgroup>\
             <option>Short</option>\
             </select>\
             </body>",
    );
    let select = doc.get_elements_by_tag_name("select")[0];
    // 最宽标签 "Volvo-car"（9 字符）× 7 + 24 chrome = 87px。
    let w = select_intrinsic_width(&doc, select);
    assert!(
        (77.0..=97.0).contains(&w),
        "select intrinsic width uses widest option label (Volvo-car 9ch), got {w}"
    );
}

#[test]
fn font_element_presentational_hints() {
    let doc = parse_html("<font color=\"#990000\" face=\"Arial, Times New Roman\" size=\"5\">txt</font>");
    let font = doc.get_elements_by_tag_name("font")[0];
    let hints = collect_presentational_hints(&doc, font);
    assert!(
        hints.iter().any(|(p, v)| p == "color" && v == "#990000"),
        "font color: {hints:?}"
    );
    assert!(
        hints
            .iter()
            .any(|(p, v)| p == "font-family" && v.contains("Arial") && v.contains("\"Times New Roman\"")),
        "font face (quoted multi-word): {hints:?}"
    );
    // SIZE 映射为 em 倍数（HTML5 §10.4 七级字号，size 5 = 1.5em）。
    assert!(
        hints.iter().any(|(p, v)| p == "font-size" && v == "1.5em"),
        "font size mapping: {hints:?}"
    );
}

#[test]
fn center_element_text_align_hint() {
    let doc = parse_html("<center><p>x</p></center>");
    let center = doc.get_elements_by_tag_name("center")[0];
    let hints = collect_presentational_hints(&doc, center);
    assert!(
        hints.iter().any(|(p, v)| p == "text-align" && v == "-webkit-center"),
        "center text-align hint: {hints:?}"
    );
}

/// `<center>` 的 `-webkit-center` 只居中块/行内内容；table 系元素继承时重置为
/// start（Hacker News `<center><table>` 单元格不得整屏居中），作者 `center` 仍继承。
#[test]
fn center_element_webkit_center_resets_at_tables_but_author_center_inherits() {
    use crate::property::TextAlignValue;

    let doc = parse_html(
        "<center><p id=p>x</p><table id=t><tr><td id=c>x</td></tr></table></center>\
         <div style=\"text-align:center\"><table><tr><td id=a>x</td></tr></table></div>",
    );
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let by_id = |id: &str| doc.get_element_by_id(id).expect(id);
    assert_eq!(styles[&by_id("p")].text_align, TextAlignValue::WebkitCenter);
    assert_eq!(styles[&by_id("t")].text_align, TextAlignValue::Start);
    assert_eq!(styles[&by_id("c")].text_align, TextAlignValue::Start);
    assert_eq!(
        styles[&by_id("a")].text_align,
        TextAlignValue::Center,
        "author text-align:center still inherits into table cells"
    );
}

#[test]
fn font_size_mapping_matches_html5_scale() {
    // 七级绝对字号（HTML5 §10.4 非线性刻度，基准 3 = 1.0em）
    assert_eq!(html_font_size_to_em("1"), Some(0.63));
    assert_eq!(html_font_size_to_em("2"), Some(0.82));
    assert_eq!(html_font_size_to_em("3"), Some(1.0));
    assert_eq!(html_font_size_to_em("4"), Some(1.13));
    assert_eq!(html_font_size_to_em("5"), Some(1.5));
    assert_eq!(html_font_size_to_em("6"), Some(2.0));
    assert_eq!(html_font_size_to_em("7"), Some(3.0));
    // 相对值从基准 3 解析
    assert_eq!(html_font_size_to_em("+2"), Some(1.5)); // 3+2=5
    assert_eq!(html_font_size_to_em("-1"), Some(0.82)); // 3-1=2
    assert_eq!(html_font_size_to_em("9"), None); // 超范围
}

/// R4054（SVG2 §7.2 + css-contain-1 §3）：`<svg width/height>` 纯数字属性映射为
/// CSS width/height px presentational hints——svg 尺寸属性是 CSS 声明（非固有尺寸），
/// contain:size 只抑制 content-based（auto）尺寸（contain-size-replaced-002：旧实现
/// attr 只进 layout 层 attr sizing，converter 的 contain 臂读 computed Auto → 折 0）。
#[test]
fn svg_width_height_attrs_map_to_px_hints() {
    let doc = parse_html(r#"<svg width="100" viewBox="0 0 50 50"><rect width="50" height="50"/></svg>"#);
    let svg = doc.get_elements_by_tag_name("svg")[0];
    let hints = collect_presentational_hints(&doc, svg);
    assert!(
        hints.iter().any(|(p, v)| p == "width" && v == "100px"),
        "svg width hint: {hints:?}"
    );
    // 本测 svg 无 height 属性 → 不产生 height hint
    assert!(
        !hints.iter().any(|(p, _)| p == "height"),
        "svg 无 height 属性不应有 height hint: {hints:?}"
    );
}

/// R5198（SVG2 Appendix M presentation attributes）：SVG 命名空间元素 `font-size`
/// 属性映射 CSS font-size hint——`<filter font-size="10px">` 是其 region 长度
/// `width="1em"` 的 em 解析语境（filter-region-units-001）。无单位数值按 SVG2
/// 用户单位译为 px；HTML 命名空间元素不受影响。
#[test]
fn svg_font_size_attr_maps_to_hint() {
    let doc = parse_html(
        r#"<html><body><svg width="0" height="0"><filter id="f" font-size="10px" width="1em"><feFlood/></filter></svg><div font-size="12px">x</div></body></html>"#,
    );
    let filter = doc.get_element_by_id("f").expect("filter");
    let hints = collect_presentational_hints(&doc, filter);
    assert!(
        hints.iter().any(|(p, v)| p == "font-size" && v == "10px"),
        "filter font-size attr 应映射 hint: {hints:?}"
    );
    // 无单位数值 → 用户单位 → px。
    let doc2 = parse_html(r#"<svg><text font-size="14">x</text></svg>"#);
    let text = doc2.get_elements_by_tag_name("text")[0];
    let hints2 = collect_presentational_hints(&doc2, text);
    assert!(
        hints2.iter().any(|(p, v)| p == "font-size" && v == "14px"),
        "无单位 font-size 应译 px: {hints2:?}"
    );
    // HTML 命名空间元素（div）不映射——presentation attr 按 namespace 归属。
    let div = doc.get_elements_by_tag_name("div")[0];
    let hints3 = collect_presentational_hints(&doc, div);
    assert!(
        !hints3.iter().any(|(p, _)| p == "font-size"),
        "HTML 命名空间 font-size 属性不应映射: {hints3:?}"
    );
}

/// R5197（SVG2 §7.2 geometry properties：width/height = <length-percentage> | auto）：
/// % attr 透传为 CSS % hint（chromium 同模型——svg-intrinsic-size-005 以「CSS % 侧
/// 与 attr % 侧恒等」构造）。abspos % attr 高仍由 R4018 sizing 臂覆写（门已改判
/// Auto | Percentage 双收，r4018 锚 50% × 192 = 96 维持）；负 % 非法不产 hint。
#[test]
fn svg_percentage_size_attrs_map_to_percent_hints() {
    let doc = parse_html(r#"<svg width="50%" height="50%"><rect width="10" height="10"/></svg>"#);
    let svg = doc.get_elements_by_tag_name("svg")[0];
    let hints = collect_presentational_hints(&doc, svg);
    assert!(
        hints.iter().any(|(p, v)| p == "width" && v == "50%"),
        "svg % width attr 应映射 50% hint: {hints:?}"
    );
    assert!(
        hints.iter().any(|(p, v)| p == "height" && v == "50%"),
        "svg % height attr 应映射 50% hint: {hints:?}"
    );
    // 负 % 非法（SVG2 值域非负）→ 不产 hint。
    let doc_neg = parse_html(r#"<svg width="-10%" height="30%"><rect width="10" height="10"/></svg>"#);
    let svg_neg = doc_neg.get_elements_by_tag_name("svg")[0];
    let hints_neg = collect_presentational_hints(&doc_neg, svg_neg);
    assert!(
        !hints_neg.iter().any(|(p, _)| p == "width"),
        "负 % width 不应产生 hint: {hints_neg:?}"
    );
    assert!(
        hints_neg.iter().any(|(p, v)| p == "height" && v == "30%"),
        "height 30% 应正常映射: {hints_neg:?}"
    );
}

/// R5000（SVG2 §7.2）：`width="100px"`（px 后缀）同为 CSS 长度——与纯数字同映射
/// px hint。旧过滤只收纯数字，px 后缀被丢 → computed Auto → R4000 ratio-only 隐式 100%。
#[test]
fn svg_width_px_suffix_maps_to_px_hint() {
    let doc = parse_html(r#"<svg width="100px" viewBox="0 0 50 50"><rect width="50" height="50"/></svg>"#);
    let svg = doc.get_elements_by_tag_name("svg")[0];
    let hints = collect_presentational_hints(&doc, svg);
    assert!(
        hints.iter().any(|(p, v)| p == "width" && v == "100px"),
        "px-suffixed width attr should map to width:100px hint, got {hints:?}"
    );
}

/// R5049（css-sizing-4 §4.2 transferred size suggestion × R1679 UA width 兜底）：
/// select 带 CSS aspect-ratio + definite content-box height + 作者未声明 width 时，
/// UA width 兜底是显式宽度不参与比传送——改写为 max(height×ratio, 自动内容地板)。
/// select-element-001 三子态：空 option / min-width:0 / min-width:auto 长文本。
#[test]
fn select_aspect_ratio_transfers_from_definite_height() {
    use zero_css_parser::values::LengthValue;

    // 公共形态：height:50px + aspect-ratio:1/1；三子态 width 期望（内容宽）：
    // ①空 option → 传送 50（地板 chrome 24 不敌）②min-width:0 → 50（地板清除）
    // ③min-width:auto + 25 字符 → 内容地板 25×7+24=199 胜传送 50。
    let doc = parse_html(
        r#"<body>
             <select style="height:50px; aspect-ratio:1/1"><option value=""></option></select>
             <select style="height:50px; aspect-ratio:1/1; min-width:0px"><option>The long text is selected</option></select>
             <select style="height:50px; aspect-ratio:1/1"><option>The long text is selected</option></select>
           </body>"#,
    );
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let selects = doc.get_elements_by_tag_name("select");
    assert_eq!(selects.len(), 3, "three selects");
    let widths: Vec<f64> = selects
        .iter()
        .map(|&id| match styles.get(&id).map(|s| s.width.clone()) {
            Some(LengthValue::Px(w)) => w,
            other => panic!("select width should be Px, got {other:?}"),
        })
        .collect();
    assert!(
        (widths[0] - 50.0).abs() < 0.5,
        "① empty option: transferred 50 wins over chrome floor, got {}",
        widths[0]
    );
    assert!(
        (widths[1] - 50.0).abs() < 0.5,
        "② author min-width:0 clears content floor → transferred 50, got {}",
        widths[1]
    );
    assert!(
        (widths[2] - 199.0).abs() < 2.0,
        "③ min-width:auto content floor (25ch×7+24=199) beats transferred 50, got {}",
        widths[2]
    );

    // 作者 width 已声明：显式 width 胜传送（CSS2 §10.4），保持作者值。
    let doc2 = parse_html(
        r#"<body><select style="width:120px; height:50px; aspect-ratio:1/1"><option value=""></option></select></body>"#,
    );
    let mut system2 = StyleSystem::new();
    let styles2 = system2.compute_styles(&doc2, &[]);
    let sel2 = doc2.get_elements_by_tag_name("select")[0];
    assert!(
        matches!(styles2.get(&sel2).map(|s| s.width.clone()), Some(LengthValue::Px(w)) if (w - 120.0).abs() < 0.5),
        "author width wins over transfer, got {:?}",
        styles2.get(&sel2).map(|s| s.width.clone())
    );

    // 无 ratio：R1679 原径不动（UA width 兜底 = 最宽 option + chrome）。
    let doc3 = parse_html(r#"<body><select style="height:50px"><option value=""></option></select></body>"#);
    let mut system3 = StyleSystem::new();
    let styles3 = system3.compute_styles(&doc3, &[]);
    let sel3 = doc3.get_elements_by_tag_name("select")[0];
    assert!(
        matches!(styles3.get(&sel3).map(|s| s.width.clone()), Some(LengthValue::Px(w)) if (w - 24.0).abs() < 0.5),
        "no ratio → R1679 chrome-only fallback 24, got {:?}",
        styles3.get(&sel3).map(|s| s.width.clone())
    );
}

/// R5050（css-sizing-3 §6 form-control intrinsic × R1659/R1681 字体相对升级）：
/// input/textarea content 关键字翻译 + size/cols/rows 字体相对（ch_width×font_size /
/// font_size×1.2）。driving: max-content-input-001（font:20px monospace）。
#[test]
fn form_control_keyword_and_font_relative_intrinsic() {
    use zero_css_parser::values::LengthValue;

    // input width:max-content = value 字符 advance（无 chrome，与作者 11ch 同口径）；
    // height:max-content = 单行行高 fs×1.2。
    let doc = parse_html(
        r#"<body>
           <input style="font:20px monospace; width:max-content; height:max-content" value="sample text"></body>"#,
    );
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let input = doc.get_elements_by_tag_name("input")[0];
    let s = styles.get(&input).expect("input styled");
    let metrics = system.font_relative_metrics_for(&s.font_family);
    let ch_px = (metrics.map(|m| m.ch_width).unwrap_or(0.5) as f32) * 20.0;
    assert!(
        matches!(s.width, LengthValue::Px(w) if (w as f32 - 11.0 * ch_px).abs() < 1.0),
        "input width:max-content = 11 chars × ch({ch_px}px), got {:?}",
        s.width
    );
    assert!(
        matches!(s.height, LengthValue::Px(h) if (h as f32 - 24.0).abs() < 0.5),
        "input height:max-content = 20×1.2 = 24, got {:?}",
        s.height
    );

    // textarea：width:max-content = 最宽逻辑行×ch + 8（≡ cols 口径）；height:max-content =
    // 逻辑行数×fs×1.2；无作者的 cols/rows 轴字体相对（cols=27 → 27ch+8，rows=7 → 7×24）。
    let doc2 = parse_html(
        r#"<body>
           <textarea rows=3 cols=12 style="font:20px monospace; width:max-content; height:max-content">sample text 1 sample text 1
sample text 2 sample text 2</textarea>
           <textarea rows=7 cols=27 style="font:20px monospace"></textarea></body>"#,
    );
    let mut system2 = StyleSystem::new();
    let styles2 = system2.compute_styles(&doc2, &[]);
    let tas = doc2.get_elements_by_tag_name("textarea");
    let t0 = styles2.get(&tas[0]).expect("t0 styled");
    assert!(
        matches!(t0.width, LengthValue::Px(w) if (w as f32 - 27.0 * ch_px - 8.0).abs() < 1.0),
        "textarea width:max-content = 27ch + 8 chrome, got {:?}",
        t0.width
    );
    assert!(
        matches!(t0.height, LengthValue::Px(h) if (h as f32 - 2.0 * 24.0).abs() < 0.5),
        "textarea height:max-content = 2 logical lines × 24, got {:?}",
        t0.height
    );
    let t1 = styles2.get(&tas[1]).expect("t1 styled");
    assert!(
        matches!(t1.width, LengthValue::Px(w) if (w as f32 - 27.0 * ch_px - 8.0).abs() < 1.0),
        "textarea cols=27 width font-relative = 27ch + 8, got {:?}",
        t1.width
    );
    assert!(
        matches!(t1.height, LengthValue::Px(h) if (h as f32 - 7.0 * 24.0).abs() < 0.5),
        "textarea rows=7 height font-relative = 7×24, got {:?}",
        t1.height
    );

    // 作者 definite 值胜出：显式 width/height 不被改写。
    let doc3 = parse_html(r#"<body><textarea rows=7 cols=27 style="width:120px; height:50px"></textarea></body>"#);
    let mut system3 = StyleSystem::new();
    let styles3 = system3.compute_styles(&doc3, &[]);
    let t2 = styles3
        .get(&doc3.get_elements_by_tag_name("textarea")[0])
        .expect("t2 styled");
    assert!(
        matches!(t2.width, LengthValue::Px(w) if (w - 120.0).abs() < 0.5)
            && matches!(t2.height, LengthValue::Px(h) if (h - 50.0).abs() < 0.5),
        "author definite width/height win, got {:?}/{:?}",
        t2.width,
        t2.height
    );
}

/// R5050/R5049 作者声明门按 canonical 槽位判定（width/height + 逻辑 inline-size/
/// block-size，css-logical-1 §2.2）：作者 logical sizing 声明已在级联胜出物理槽位，
/// 固有合成不得覆写。driving: css-sizing stretch-min-inline-size-001（input/textarea
/// 作者 inline-size:0 被合成 168 覆写，got 178）。
#[test]
fn form_control_logical_sizing_author_declaration_wins() {
    use zero_css_parser::values::LengthValue;

    // input 作者 inline-size:0 → width 恒 Px(0)（R5050 合成 20ch+8≈168 不得覆写）。
    let doc = parse_html(r#"<body><input style="inline-size: 0"></body>"#);
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let s = styles
        .get(&doc.get_elements_by_tag_name("input")[0])
        .expect("input styled");
    assert!(
        matches!(s.width, LengthValue::Px(0.0)),
        "author inline-size:0 wins over R5050 synthesis, got {:?}",
        s.width
    );

    // textarea 作者 inline-size:0 + block-size:20px → 双轴均保持作者值
    //（R5050 cols/rows 合成 168/38.4 不得覆写任一轴）。
    let doc2 = parse_html(r#"<body><textarea style="inline-size: 0; block-size: 20px"></textarea></body>"#);
    let mut system2 = StyleSystem::new();
    let styles2 = system2.compute_styles(&doc2, &[]);
    let t = styles2
        .get(&doc2.get_elements_by_tag_name("textarea")[0])
        .expect("textarea styled");
    assert!(
        matches!(t.width, LengthValue::Px(0.0)) && matches!(t.height, LengthValue::Px(20.0)),
        "author inline-size/block-size win on textarea, got {:?}/{:?}",
        t.width,
        t.height
    );

    // select 作者 inline-size:55px（definite）→ R5049 传送/固有改写不得介入。
    let doc3 = parse_html(r#"<body><select style="inline-size: 55px"><option>x</option></select></body>"#);
    let mut system3 = StyleSystem::new();
    let styles3 = system3.compute_styles(&doc3, &[]);
    let sel = styles3
        .get(&doc3.get_elements_by_tag_name("select")[0])
        .expect("select styled");
    assert!(
        matches!(sel.width, LengthValue::Px(w) if (w - 55.0).abs() < 0.5),
        "author inline-size:55px wins over R5049 rewrite, got {:?}",
        sel.width
    );

    // 物理名形为回归锁：作者 width/height 字面声明行为不变（既有通路）。
    let doc4 = parse_html(r#"<body><input style="width: 0; height: 30px"></body>"#);
    let mut system4 = StyleSystem::new();
    let styles4 = system4.compute_styles(&doc4, &[]);
    let s4 = styles4
        .get(&doc4.get_elements_by_tag_name("input")[0])
        .expect("input4 styled");
    assert!(
        matches!(s4.width, LengthValue::Px(0.0)) && matches!(s4.height, LengthValue::Px(30.0)),
        "author physical width/height keep winning, got {:?}/{:?}",
        s4.width,
        s4.height
    );
}

/// R5051（css-pseudo-4 §4 placeholder-pseudo）：`::placeholder` 作者 color 存 owner
/// `placeholder_pseudo`（≡ R3867 ::marker 门——color 未变不存）。驱动:
/// placeholder-input-number（mismatch 关系，占位文本作者色 vs notref 蓝须可区分）。
#[test]
fn placeholder_pseudo_color_stored_on_text_inputs() {
    use zero_css_parser::values::ColorValue;

    let doc = parse_html(
        r#"<body>
             <input id="a" type="number" placeholder="Placeholder">
             <input id="b" placeholder="No rules">
             <input id="c" type="checkbox" placeholder="x">
             <textarea placeholder="t"></textarea>
           </body>"#,
    );
    // 经 stylesheet 注入 ::placeholder 规则（inline style 无法表达伪元素选择器）。
    let css = zero_css_parser::parser::Parser::parse_stylesheet(
        "#a::placeholder { color: green } #c::placeholder { color: red } textarea::placeholder { color: blue }",
    );
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[css]);
    let by_id = |id: &str| {
        doc.get_elements_by_tag_name("input")
            .iter()
            .copied()
            .find(|&e| doc.get_attribute(e, "id").as_deref() == Some(id))
            .expect("input")
    };
    // ① number 输入：作者绿 → 存储（与元素色不同）。
    let a = styles.get(&by_id("a")).expect("a styled");
    assert!(
        matches!(&a.placeholder_pseudo, Some(p) if matches!(&p.color, ColorValue::Rgba(0, 128, 0, _))),
        "::placeholder color should be stored on number input, got {:?}",
        a.placeholder_pseudo
    );
    // ② 无 ::placeholder 规则 → 不存。
    let b = styles.get(&by_id("b")).expect("b styled");
    assert!(
        b.placeholder_pseudo.is_none(),
        "no ::placeholder rule → no storage, got {:?}",
        b.placeholder_pseudo
    );
    // ③ checkbox：非占位宿主（类型集门）→ 即使有规则也不存。
    let c = styles.get(&by_id("c")).expect("c styled");
    assert!(
        c.placeholder_pseudo.is_none(),
        "checkbox is not a placeholder host, got {:?}",
        c.placeholder_pseudo
    );
    // ④ textarea：宿主，blue 存储。
    let ta = styles
        .get(&doc.get_elements_by_tag_name("textarea")[0])
        .expect("textarea styled");
    assert!(
        matches!(&ta.placeholder_pseudo, Some(p) if matches!(&p.color, ColorValue::Rgba(0, 0, 255, _))),
        "textarea ::placeholder color stored, got {:?}",
        ta.placeholder_pseudo
    );
}

/// R5052（css-pseudo-4 §highlight-selectors）：`::selection` 作者 color/background-color
/// 存 owner `selection_pseudo`（≡ R5051 ::placeholder 门——均未变不存）。驱动:
/// selection-input-011/textarea-011（select() 全选 + ::selection 黄底绿字）。
#[test]
fn selection_pseudo_stored_on_text_inputs() {
    use zero_css_parser::values::ColorValue;

    let doc = parse_html(
        r#"<body>
             <input id="a" type="text" value="Selected Text">
             <input id="b" value="No rules">
             <input id="c" type="checkbox" value="x">
             <input id="d" type="password" value="pw">
             <textarea>Selected Selected </textarea>
           </body>"#,
    );
    let css = zero_css_parser::parser::Parser::parse_stylesheet(
        "#a::selection { background-color: yellow; color: green } #c::selection { color: red } textarea::selection { background-color: yellow; color: green }",
    );
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[css]);
    let by_id = |id: &str| {
        doc.get_elements_by_tag_name("input")
            .iter()
            .copied()
            .find(|&e| doc.get_attribute(e, "id").as_deref() == Some(id))
            .expect("input")
    };
    // ① text 输入：黄底绿字均与元素默认不同 → 存储。
    let a = styles.get(&by_id("a")).expect("a styled");
    assert!(
        matches!(&a.selection_pseudo, Some(p) if matches!(&p.color, ColorValue::Rgba(0, 128, 0, _))),
        "::selection should be stored on text input, got {:?}",
        a.selection_pseudo
    );
    // ② 无 ::selection 规则 → 不存（UA 默认高亮色未实现，零新红）。
    let b = styles.get(&by_id("b")).expect("b styled");
    assert!(
        b.selection_pseudo.is_none(),
        "no ::selection rule → no storage, got {:?}",
        b.selection_pseudo
    );
    // ③ checkbox：非文本控件（类型集门）→ 即使有规则也不存。
    let c = styles.get(&by_id("c")).expect("c styled");
    assert!(
        c.selection_pseudo.is_none(),
        "checkbox is not a selection host, got {:?}",
        c.selection_pseudo
    );
    // ④ password：bullet 映射选区歧义，paint 不消费 → 不存。
    let d = styles.get(&by_id("d")).expect("d styled");
    assert!(
        d.selection_pseudo.is_none(),
        "password is not a selection host, got {:?}",
        d.selection_pseudo
    );
    // ⑤ textarea：宿主，green 存储。
    let ta = styles
        .get(&doc.get_elements_by_tag_name("textarea")[0])
        .expect("textarea styled");
    assert!(
        matches!(&ta.selection_pseudo, Some(p) if matches!(&p.color, ColorValue::Rgba(0, 128, 0, _))),
        "textarea ::selection color stored, got {:?}",
        ta.selection_pseudo
    );
}

/// DF-1 回归钉（merge 审查，css-cascade-5 §layer）：@layer 内 `::selection` 规则
/// 须穿透层叠层页扫描（`stylesheet_has_selection_rules` 与 `stylesheet_has_pseudo_rules`
/// 总门曾漏 Rule::Layer 递归 → 旗标误 false → 整块伪挂载跳过 → selection_pseudo 不存）。
#[test]
fn selection_pseudo_inside_layer_block() {
    use zero_css_parser::values::ColorValue;

    let doc = parse_html(r#"<body><input id="a" type="text" value="Selected Text"></body>"#);
    let css = zero_css_parser::parser::Parser::parse_stylesheet("@layer L { #a::selection { color: green } }");
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[css]);
    let a = &doc.get_elements_by_tag_name("input")[0];
    let st = styles.get(a).expect("input styled");
    assert!(
        matches!(&st.selection_pseudo, Some(p) if matches!(&p.color, ColorValue::Rgba(0, 128, 0, _))),
        "@layer 内 ::selection 应存储 selection_pseudo，got {:?}",
        st.selection_pseudo
    );
}

/// R5065（css-pseudo-4 §highlight-styling）：::selection 规则只改动非 bg/color 高亮
/// 属性（text-decoration 族）时，UA 默认高亮表面入种子——bg=Highlight、color=
/// HighlightText（active-selection-014 同构）。作者声明 color/bg（含显式同值）与
/// 无有效声明（invalid/empty 规则）均不种子（corpus 锁定行为保持）。
#[test]
fn r5065_selection_default_highlight_seeded_for_decoration_only_rules() {
    use zero_css_parser::values::ColorValue;

    let doc = parse_html(
        r#"<body>
             <div id="t" class="hl">Selected Text</div>
             <div id="u" class="cl">Colored</div>
             <div id="v" class="iv">Invalid</div>
           </body>"#,
    );
    let css = zero_css_parser::parser::Parser::parse_stylesheet(
        "#t::selection { text-decoration: underline } #u::selection { color: green } #v::selection { foo: bar }",
    );
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[css]);
    let by_id = |id: &str| {
        doc.get_elements_by_tag_name("div")
            .iter()
            .copied()
            .find(|&e| doc.get_attribute(e, "id").as_deref() == Some(id))
            .expect("div")
    };
    // ① decoration-only：种子 Highlight/HighlightText 并存储。
    let t = styles.get(&by_id("t")).expect("t styled");
    assert!(
        matches!(&t.selection_pseudo, Some(p)
            if matches!(&p.background_color, ColorValue::Rgba(51, 153, 255, _))
                && matches!(&p.color, ColorValue::Rgba(255, 255, 255, _))),
        "decoration-only ::selection 应种子 UA 默认高亮色，got {:?}",
        t.selection_pseudo
    );
    // ② 作者声明 color → 不种子（作者值保留）。
    let u = styles.get(&by_id("u")).expect("u styled");
    assert!(
        matches!(&u.selection_pseudo, Some(p) if matches!(&p.color, ColorValue::Rgba(0, 128, 0, _))),
        "作者 color 应保留，got {:?}",
        u.selection_pseudo
    );
    // ③ 无有效声明（invalid property）→ 不种子（旧模型零表面保持）。
    let v = styles.get(&by_id("v")).expect("v styled");
    assert!(
        v.selection_pseudo.is_none(),
        "invalid ::selection 规则不存储，got {:?}",
        v.selection_pseudo
    );
}

/// R5284：legacy `rules=groups` 表现提示（WHATWG §15.3.3）。表 hidden/collapse +
/// 行/列组 1px solid；作者规则以更高特异性覆盖单侧（rules-groups reftest 的
/// `#a > * { border-block-start: none }` 语义：单侧压掉、另一侧组边界仍在）；
/// rules 其余值与无 rules 表不产出提示。
#[test]
fn table_rules_groups_attr_maps_to_group_border_hints() {
    // ① 表级 hidden/collapse；行组 block 轴；列组 inline 轴。
    let doc = parse_html(
        "<table rules=groups><colgroup></colgroup><thead><tr><td>h</td></tr></thead>\
         <tbody><tr><td>b</td></tr></tbody><tfoot><tr><td>f</td></tr></tfoot></table>",
    );
    let table_hints = collect_presentational_hints(&doc, doc.get_elements_by_tag_name("table")[0]);
    assert!(
        table_hints.iter().any(|(p, v)| p == "border-style" && v == "hidden")
            && table_hints
                .iter()
                .any(|(p, v)| p == "border-collapse" && v == "collapse"),
        "table rules=groups → hidden/collapse: {table_hints:?}"
    );
    let thead_hints = collect_presentational_hints(&doc, doc.get_elements_by_tag_name("thead")[0]);
    assert!(
        thead_hints.iter().any(|(p, v)| p == "border-block-width" && v == "1px")
            && thead_hints
                .iter()
                .any(|(p, v)| p == "border-block-style" && v == "solid"),
        "行组 → block 轴组边框提示: {thead_hints:?}"
    );
    let cg_hints = collect_presentational_hints(&doc, doc.get_elements_by_tag_name("colgroup")[0]);
    assert!(
        cg_hints.iter().any(|(p, v)| p == "border-inline-width" && v == "1px")
            && cg_hints.iter().any(|(p, v)| p == "border-inline-style" && v == "solid"),
        "列组 → inline 轴组边框提示: {cg_hints:?}"
    );

    // ② 非 groups 值（未实现）与无 rules 表：零提示（维持现状）。
    let doc2 = parse_html(
        "<table rules=none><tbody><tr><td>x</td></tr></tbody></table>\
         <table><tbody><tr><td>y</td></tr></tbody></table>",
    );
    for t in doc2.get_elements_by_tag_name("table") {
        let h = collect_presentational_hints(&doc2, t);
        assert!(
            !h.iter().any(|(p, _)| p == "border-style" || p == "border-collapse"),
            "rules={:?} 不产出组提示: {h:?}",
            doc2.get_attribute(t, "rules")
        );
    }

    // ③ 端到端：作者单侧覆盖（特异性 > 提示 (0,0,0)），另一侧保留 1px solid；
    // 逻辑长手按 writing-mode 映射物理边（horizontal-tb：block-start→top）。
    let doc3 = parse_html("<table id=a rules=groups><thead><tr><td>h</td></tr></thead></table>");
    let css = zero_css_parser::parser::Parser::parse_stylesheet("#a > * { border-block-start: none; }");
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc3, &[css]);
    let s = styles
        .get(&doc3.get_elements_by_tag_name("thead")[0])
        .expect("thead styled");
    assert!(
        matches!(s.border_top_style, BorderStyleValue::None),
        "作者 border-block-start:none 压掉提示，got {:?}",
        s.border_top_style
    );
    assert!(
        matches!(s.border_bottom_style, BorderStyleValue::Solid)
            && matches!(s.border_bottom_width, zero_css_parser::values::LengthValue::Px(w) if w == 1.0),
        "block-end 提示保留 1px solid，got {:?} {:?}",
        s.border_bottom_style,
        s.border_bottom_width
    );
}

/// CHMETRIC 探针（转正）：set_font_metric_map 注入后
/// generic 族 ch 宽度必须按真实 '0' advance 比率解析（css-values-4 §5.1.2），
/// 不落 1em 兜底——css-values line-break-ch-unit 97F 的 style 侧机制钉。
#[test]
fn chmetric_probe_metric_map_drives_ch_width() {
    use std::collections::HashMap;

    use zero_css_parser::values::LengthValue;

    let doc = parse_html(r#"<body><div style="font-family: monospace; font-size: 10px; width: 3ch"></div></body>"#);
    let mut system = StyleSystem::new();
    let mut map = HashMap::new();
    map.insert(
        "monospace".to_string(),
        crate::computed::FontRelativeMetrics {
            ex_height: 0.5,
            cap_height: 0.7,
            ch_width: 0.5,
            ic_width: 1.0,
            ic_height: 1.0,
            size_adjust: 1.0,
        },
    );
    system.set_font_metric_map(&map);
    let styles = system.compute_styles(&doc, &[]);
    let div = doc.get_elements_by_tag_name("div")[0];
    let s = styles.get(&div).expect("div styled");
    let lookup = system.font_relative_metrics_for(&s.font_family);
    assert!(
        matches!(lookup, Some(ref m) if m.ch_width == 0.5),
        "font_relative_metrics_for({:?}) should hit monospace map entry, got {:?}",
        s.font_family,
        lookup
    );
    assert!(
        matches!(s.width, LengthValue::Px(w) if (w - 15.0).abs() < 1e-6),
        "width: 3ch @10px monospace(ch=0.5) must resolve to 15px, got {:?}",
        s.width
    );
}

// 刀k456（wptfyi-html rendering 计分面）：dimension 属性解析 spec 钉面——
// dimension-attributes.html 16 valid + 21 invalid 值形逐形对齐（`200in` → 200px、
// `200 %` → 200px、`200%abc` → 200%、`.5`/`+200` 非法）与「ignoring zero」面
// （table width、td width/height 的 0 值回落缺省）。
// https://html.spec.whatwg.org/multipage/rendering.html#maps-to-the-dimension-property
#[test]
fn dimension_attr_valid_forms() {
    let cases = [
        ("200", Some((200.0, false))),
        ("   00523   ", Some((523.0, false))),
        ("200.25", Some((200.25, false))),
        ("200.", Some((200.0, false))),
        ("200in", Some((200.0, false))),
        ("200.25in", Some((200.25, false))),
        ("200 %", Some((200.0, false))),
        ("200 abc", Some((200.0, false))),
        ("200%", Some((200.0, true))),
        ("200%abc", Some((200.0, true))),
        ("200.25%", Some((200.25, true))),
        ("200.%", Some((200.0, true))),
        ("20.25e2", Some((20.25, false))),
        ("20.25E2", Some((20.25, false))),
    ];
    for (input, expected) in cases {
        assert_eq!(parse_html_dimension(input), expected, "input {input:?}");
    }
}

#[test]
fn dimension_attr_invalid_forms_rejected() {
    for input in [
        "-0",
        "-0%",
        "-200",
        "-200px",
        "   -200",
        "+-200",
        "-+200",
        "-200%",
        "+200",
        "   +200in    ",
        "+200%",
        "+0",
        "+0%",
        ".",
        ".%",
        ".x",
        ".5",
        ".5%",
        "",
    ] {
        assert_eq!(parse_html_dimension(input), None, "input {input:?}");
    }
}

#[test]
fn dimension_attr_ignoring_zero_drops_zero_values() {
    assert_eq!(html_length_attr("0"), Some("0px".to_string()));
    assert_eq!(html_length_attr("0%"), Some("0%".to_string()));
    assert_eq!(html_length_attr("0px"), Some("0px".to_string()));
    assert_eq!(html_length_attr_ignoring_zero("0"), None);
    assert_eq!(html_length_attr_ignoring_zero("0%"), None);
    assert_eq!(html_length_attr_ignoring_zero("0px"), None);
    assert_eq!(html_length_attr_ignoring_zero("200%"), Some("200%".to_string()));
}

#[test]
fn iframe_video_input_marquee_get_dimension_hints() {
    let doc = parse_html(
        "<div style=\"display:none\"><iframe width=\"200in\"></iframe><video height=\"200%\"></video>\
         <input type=\"image\" width=\"200\" hspace=\"5\"><marquee width=\"20.25e2\"></marquee></div>",
    );
    let iframe = doc.get_elements_by_tag_name("iframe")[0];
    let hints = collect_presentational_hints(&doc, iframe);
    assert!(
        hints.iter().any(|(p, v)| p == "width" && v == "200px"),
        "iframe hints: {hints:?}"
    );
    // % 形不发 hint（R115 iframe 占位管道直读 % 属性——svg-in-iframe-percentage
    // placeholder 净负实证）。
    let doc_pct = parse_html("<div style=\"display:none\"><iframe height=\"100%\"></iframe></div>");
    let iframe_pct = doc_pct.get_elements_by_tag_name("iframe")[0];
    let hints_pct = collect_presentational_hints(&doc_pct, iframe_pct);
    assert!(
        !hints_pct.iter().any(|(p, _)| p == "height"),
        "iframe % height must not hint: {hints_pct:?}"
    );
    let video = doc.get_elements_by_tag_name("video")[0];
    let hints = collect_presentational_hints(&doc, video);
    assert!(
        hints.iter().any(|(p, v)| p == "height" && v == "200%"),
        "video hints: {hints:?}"
    );
    let input = doc.get_elements_by_tag_name("input")[0];
    let hints = collect_presentational_hints(&doc, input);
    assert!(
        hints.iter().any(|(p, v)| p == "width" && v == "200px"),
        "input width hint: {hints:?}"
    );
    assert!(
        hints.iter().any(|(p, v)| p == "margin-left" && v == "5px"),
        "input hspace hint: {hints:?}"
    );
    let marquee = doc.get_elements_by_tag_name("marquee")[0];
    let hints = collect_presentational_hints(&doc, marquee);
    assert!(
        hints.iter().any(|(p, v)| p == "width" && v == "20.25px"),
        "marquee hints: {hints:?}"
    );
}

#[test]
fn plain_input_keeps_no_dimension_hints() {
    // 非 image 型 input 不吃 width/height/hspace dimension 面。
    let doc = parse_html("<div style=\"display:none\"><input type=\"text\" width=\"200\"></div>");
    let input = doc.get_elements_by_tag_name("input")[0];
    let hints = collect_presentational_hints(&doc, input);
    assert!(!hints.iter().any(|(p, _)| p == "width"), "hints: {hints:?}");
}

#[test]
fn table_and_td_ignore_zero_dimension_values() {
    let doc = parse_html(
        "<div style=\"display:none\"><table width=\"0\" height=\"0\"><tr><td width=\"0\">x</td></tr></table></div>",
    );
    let table = doc.get_elements_by_tag_name("table")[0];
    let hints = collect_presentational_hints(&doc, table);
    assert!(
        !hints.iter().any(|(p, _)| p == "width"),
        "table width=0 must be ignored: {hints:?}"
    );
    assert!(
        hints.iter().any(|(p, v)| p == "height" && v == "0px"),
        "table height keep-zero: {hints:?}"
    );
    let td = doc.get_elements_by_tag_name("td")[0];
    let hints = collect_presentational_hints(&doc, td);
    assert!(
        !hints.iter().any(|(p, _)| p == "width"),
        "td width=0 must be ignored: {hints:?}"
    );
}

#[test]
fn col_and_tr_get_dimension_hints() {
    let doc = parse_html(
        "<div style=\"display:none\"><table><col width=\"1007\"><tr height=\"200\"><td>x</td></tr></table></div>",
    );
    let col = doc.get_elements_by_tag_name("col")[0];
    let hints = collect_presentational_hints(&doc, col);
    assert!(
        hints.iter().any(|(p, v)| p == "width" && v == "1007px"),
        "col hints: {hints:?}"
    );
    let tr = doc.get_elements_by_tag_name("tr")[0];
    let hints = collect_presentational_hints(&doc, tr);
    assert!(
        hints.iter().any(|(p, v)| p == "height" && v == "200px"),
        "tr hints: {hints:?}"
    );
}

// ── 刀k457：lists 表现提示（type 分.tag 细分＋start/value/reversed 计数器）──

#[test]
fn list_type_attr_split_by_tag() {
    // ol 仅序数类型（大小写敏感）；标记类型不映射（html.spec preshints 无 ol[type=disc]）。
    let doc = parse_html(
        "<div style=\"display:none\"><ol type=\"a\"></ol><ol type=\"A\"></ol><ol type=\"disc\"></ol>\
         <ul type=\"NONE\"></ul><ul type=\"Disc\"></ul><ul type=\"1\"></ul>\
         <li type=\"1\"></li><li type=\"SQUARE\"></li><li type=\"a\"></li></div>",
    );
    let ols = doc.get_elements_by_tag_name("ol");
    let hints = collect_presentational_hints(&doc, ols[0]);
    assert!(
        hints.iter().any(|(p, v)| p == "list-style-type" && v == "lower-alpha"),
        "ol a: {hints:?}"
    );
    let hints = collect_presentational_hints(&doc, ols[1]);
    assert!(
        hints.iter().any(|(p, v)| p == "list-style-type" && v == "upper-alpha"),
        "ol A: {hints:?}"
    );
    let hints = collect_presentational_hints(&doc, ols[2]);
    assert!(
        !hints.iter().any(|(p, _)| p == "list-style-type"),
        "ol disc must not hint: {hints:?}"
    );
    let uls = doc.get_elements_by_tag_name("ul");
    let hints = collect_presentational_hints(&doc, uls[0]);
    assert!(
        hints.iter().any(|(p, v)| p == "list-style-type" && v == "none"),
        "ul NONE: {hints:?}"
    );
    let hints = collect_presentational_hints(&doc, uls[1]);
    assert!(
        hints.iter().any(|(p, v)| p == "list-style-type" && v == "disc"),
        "ul Disc: {hints:?}"
    );
    let hints = collect_presentational_hints(&doc, uls[2]);
    assert!(
        !hints.iter().any(|(p, _)| p == "list-style-type"),
        "ul 1 must not hint: {hints:?}"
    );
    let lis = doc.get_elements_by_tag_name("li");
    let hints = collect_presentational_hints(&doc, lis[0]);
    assert!(
        hints.iter().any(|(p, v)| p == "list-style-type" && v == "decimal"),
        "li 1: {hints:?}"
    );
    let hints = collect_presentational_hints(&doc, lis[1]);
    assert!(
        hints.iter().any(|(p, v)| p == "list-style-type" && v == "square"),
        "li SQUARE: {hints:?}"
    );
    let hints = collect_presentational_hints(&doc, lis[2]);
    assert!(
        hints.iter().any(|(p, v)| p == "list-style-type" && v == "lower-alpha"),
        "li a: {hints:?}"
    );
}

#[test]
fn ol_start_value_reversed_counter_preshints() {
    let doc = parse_html(
        "<div style=\"display:none\"><ol start=\"10\"></ol><ol start=\"10xyz\"></ol><ol start=\"10e10\"></ol>\
         <ol reversed></ol><ol reversed start=\"20\"></ol><ol reversed start=\"20xyz\"></ol>\
         <li value=\"10\"></li><li value=\"10xyz\"></li></div>",
    );
    let ols = doc.get_elements_by_tag_name("ol");
    for (i, expected) in ["list-item 9", "list-item 9", "list-item 9"].iter().enumerate() {
        let hints = collect_presentational_hints(&doc, ols[i]);
        assert!(
            hints.iter().any(|(p, v)| p == "counter-reset" && v == expected),
            "ol[{i}] start preshint: {hints:?}"
        );
    }
    let hints = collect_presentational_hints(&doc, ols[3]);
    assert!(
        hints
            .iter()
            .any(|(p, v)| p == "counter-reset" && v == "reversed(list-item) 0"),
        "ol reversed: {hints:?}"
    );
    let hints = collect_presentational_hints(&doc, ols[4]);
    assert!(
        hints
            .iter()
            .any(|(p, v)| p == "counter-reset" && v == "reversed(list-item) 21"),
        "ol reversed start=20: {hints:?}"
    );
    let hints = collect_presentational_hints(&doc, ols[5]);
    assert!(
        hints
            .iter()
            .any(|(p, v)| p == "counter-reset" && v == "reversed(list-item) 21"),
        "ol reversed start=20xyz: {hints:?}"
    );
    let lis = doc.get_elements_by_tag_name("li");
    let hints = collect_presentational_hints(&doc, lis[0]);
    assert!(
        hints.iter().any(|(p, v)| p == "counter-set" && v == "list-item 10"),
        "li value: {hints:?}"
    );
    let hints = collect_presentational_hints(&doc, lis[1]);
    assert!(
        hints.iter().any(|(p, v)| p == "counter-set" && v == "list-item 10"),
        "li value xyz: {hints:?}"
    );
}

#[test]
fn html_signed_int_prefix_forms() {
    let cases = [
        ("10", Some(10)),
        ("  10  ", Some(10)),
        ("10xyz", Some(10)),
        ("10e10", Some(10)),
        ("-5", Some(-5)),
        ("+7", Some(7)),
        ("", None),
        ("xyz", None),
        ("-", None),
    ];
    for (input, expected) in cases {
        assert_eq!(html_signed_int_prefix(input), expected, "input {input:?}");
    }
}

#[test]
fn mathml_presentational_attributes_and_ua_styles() {
    use zero_css_parser::values::{ColorValue, LengthValue};
    let doc = parse_html(
        "<body><div style='color: blue'><math style='writing-mode: vertical-rl'>\
         <mi id='mi' mathcolor='green' mathbackground='lightblue' mathsize='20px' mathvariant='normal'>x</mi>\
         <mi id='mi2'>y</mi>\
         <mrow id='mrow' scriptlevel='2'></mrow>\
         <mprescripts id='mp'></mprescripts><merror id='me'></merror><a id='ma'></a>\
         <mfrac id='mf'><mrow></mrow><mrow></mrow></mfrac>\
         <munderover id='muo'><mrow></mrow><mrow></mrow><mrow></mrow></munderover>\
         <msqrt id='ms'></msqrt>\
         <mspace id='msp' width='3' height='2px' depth='1px'></mspace>\
         <mo id='mo' lspace='5px' rspace='6px'></mo></math></div></body>",
    );
    let mut system = StyleSystem::new();
    let styles = system.compute_styles(&doc, &[]);
    let by_id = |id: &str| doc.get_element_by_id(id).expect(id);
    let math = doc.get_elements_by_tag_name("math")[0];
    let mi = &styles[&by_id("mi")];
    assert!(
        matches!(mi.color, ColorValue::Rgba(0, 128, 0, _)),
        "mathcolor: {:?}",
        mi.color
    );
    assert_eq!(mi.background_color, ColorValue::Rgba(173, 216, 230, 255));
    assert_eq!(mi.font_size, LengthValue::Px(20.0));
    assert_eq!(mi.text_transform, TextTransformValue::None);
    assert_eq!(mi.math_style, MathStyleValue::Compact);
    assert_eq!(mi.writing_mode, WritingModeValue::HorizontalTb);
    let mi2 = &styles[&by_id("mi2")];
    assert_eq!(mi2.text_transform, TextTransformValue::MathAuto);
    let mrow = &styles[&by_id("mrow")];
    assert_eq!(mrow.math_depth, 2);
    let mp = &styles[&by_id("mp")];
    assert_eq!(mp.math_depth, 1);
    let me = &styles[&by_id("me")];
    assert_eq!(me.background_color, ColorValue::Rgba(255, 255, 224, 255));
    let ma = &styles[&by_id("ma")];
    assert!(
        matches!(ma.color, ColorValue::Rgba(0, 0, 255, _)),
        "MathML a inherits blue, not link color: {:?}",
        ma.color
    );
    assert_eq!(styles[&math].math_style, MathStyleValue::Compact);
    let mf = &styles[&by_id("mf")];
    assert_eq!(mf.display, zero_css_parser::values::DisplayValue::InlineFlex);
    assert_eq!(mf.flex_direction, zero_css_parser::values::FlexDirectionValue::Column);
    let muo = &styles[&by_id("muo")];
    assert_eq!(muo.display, zero_css_parser::values::DisplayValue::InlineFlex);
    assert_eq!(muo.flex_direction, zero_css_parser::values::FlexDirectionValue::Column);
    let ms = &styles[&by_id("ms")];
    assert_eq!(ms.padding_left, LengthValue::Px(10.0));
    assert_eq!(ms.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox);
    let msp = &styles[&by_id("msp")];
    assert_eq!(msp.width, LengthValue::Px(3.0));
    assert_eq!(msp.height, LengthValue::Px(3.0), "mspace height+depth 合计为 3px");
    let mo = &styles[&by_id("mo")];
    assert_eq!(mo.padding_left, LengthValue::Px(5.0));
    assert_eq!(mo.padding_right, LengthValue::Px(6.0));
}
