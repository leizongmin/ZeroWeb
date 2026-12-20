//! query.rs 覆盖率补充测试：parse_simple_selector 和通过 Document API 测试匹配。

use crate::*;

// ═══════════════════════════════════════════════════════════════════════
// parse_simple_selector — 错误和边界情况
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_parse_empty_id_selector() {
    assert!(parse_simple_selector("div#").is_none());
}

#[test]
fn test_parse_empty_class_selector() {
    assert!(parse_simple_selector("div.").is_none());
}

#[test]
fn test_parse_unclosed_bracket() {
    // R157（js-dom M4）：改为 WPT Selectors-API 宽容语义——浏览器对截断属性段
    // 自动补 `]`（`#a [align="center"` 在 WPT validSelectors expect 命中），
    // 故 `[attr` 解析为 Exists 而非 None。严格 CSS 的非法判定在
    // selector_is_valid 词法层（`selector_lexically_valid`）保留（裸 `]` / `(` 不配对仍拒）。
    let sel = parse_simple_selector("[attr");
    assert!(sel.is_some(), "truncated attr auto-closes per Selectors-API leniency");
}

#[test]
fn test_parse_unrecognized_char_after_attribute() {
    // 属性选择器后跟普通文本 → 无法识别的选择器部分 → 返回 None
    assert!(parse_simple_selector("div[attr]unknown").is_none());
}

#[test]
fn test_parse_attribute_tilde_equals() {
    let sel = parse_simple_selector("[data-x~=foo]").unwrap();
    let attr = sel.attribute.unwrap();
    assert_eq!(attr.name, "data-x");
    assert!(matches!(attr.matcher, AttributeMatcher::Includes(v) if v == "foo"));
}

#[test]
fn test_parse_attribute_with_spaces() {
    let sel = parse_simple_selector("[ data-x = bar ]").unwrap();
    let attr = sel.attribute.unwrap();
    assert_eq!(attr.name, "data-x");
    assert!(matches!(attr.matcher, AttributeMatcher::Exact(v) if v == "bar"));
}

#[test]
fn test_parse_attribute_css3_operators() {
    // 四个 CSS3 子串/连字符运算符。
    let mk = |sel: &str| parse_simple_selector(sel).unwrap().attribute.unwrap();
    assert!(matches!(
        mk("[href^=https]").matcher,
        AttributeMatcher::Prefix(v) if v == "https"
    ));
    assert!(matches!(
        mk("[href$=pdf]").matcher,
        AttributeMatcher::Suffix(v) if v == "pdf"
    ));
    assert!(matches!(
        mk("[class*=icon]").matcher,
        AttributeMatcher::Substring(v) if v == "icon"
    ));
    assert!(matches!(
        mk("[lang|=en]").matcher,
        AttributeMatcher::DashMatch(v) if v == "en"
    ));
    // 带引号值应去引号（双引号 / 单引号）。
    assert!(matches!(
        mk("[href^=\"https\"]").matcher,
        AttributeMatcher::Prefix(v) if v == "https"
    ));
    assert!(matches!(
        mk("[data-x^='x-']").matcher,
        AttributeMatcher::Prefix(v) if v == "x-"
    ));
    // 两字符运算符须先于单字符 `=`：`^=` 不能被拆成 Exact(name 含 `^`)。
    let a = mk("[a^=b]");
    assert_eq!(a.name, "a");
    assert!(matches!(a.matcher, AttributeMatcher::Prefix(v) if v == "b"));
}

#[test]
fn test_parse_combined_with_attribute() {
    let sel = parse_simple_selector("div#id.cls[data-x=val]").unwrap();
    assert_eq!(sel.tag.as_deref(), Some("div"));
    assert_eq!(sel.id.as_deref(), Some("id"));
    assert_eq!(sel.classes, vec!["cls"]);
    let attr = sel.attribute.unwrap();
    assert_eq!(attr.name, "data-x");
}

#[test]
fn test_parse_tag_only() {
    let sel = parse_simple_selector("span").unwrap();
    assert_eq!(sel.tag.as_deref(), Some("span"));
    assert!(sel.id.is_none());
    assert!(sel.classes.is_empty());
    assert!(sel.attribute.is_none());
}

#[test]
fn test_parse_id_then_class_then_attribute() {
    let sel = parse_simple_selector("#myid.myclass[data-test]").unwrap();
    assert!(sel.tag.is_none());
    assert_eq!(sel.id.as_deref(), Some("myid"));
    assert_eq!(sel.classes, vec!["myclass"]);
    assert!(sel.attribute.is_some());
}

#[test]
fn test_parse_tag_then_class() {
    let sel = parse_simple_selector("div.myclass").unwrap();
    assert_eq!(sel.tag.as_deref(), Some("div"));
    assert_eq!(sel.classes, vec!["myclass"]);
}

#[test]
fn test_parse_tag_then_id() {
    let sel = parse_simple_selector("div#myid").unwrap();
    assert_eq!(sel.tag.as_deref(), Some("div"));
    assert_eq!(sel.id.as_deref(), Some("myid"));
}

#[test]
fn test_parse_class_then_id() {
    let sel = parse_simple_selector(".cls#id").unwrap();
    assert!(sel.tag.is_none());
    assert_eq!(sel.classes, vec!["cls"]);
    assert_eq!(sel.id.as_deref(), Some("id"));
}

#[test]
fn test_parse_class_then_attribute() {
    let sel = parse_simple_selector(".cls[data-x]").unwrap();
    assert!(sel.tag.is_none());
    assert_eq!(sel.classes, vec!["cls"]);
    assert!(sel.attribute.is_some());
}

#[test]
fn test_parse_id_then_attribute() {
    let sel = parse_simple_selector("#id[data-x=val]").unwrap();
    assert!(sel.tag.is_none());
    assert_eq!(sel.id.as_deref(), Some("id"));
    let attr = sel.attribute.unwrap();
    assert!(matches!(attr.matcher, AttributeMatcher::Exact(v) if v == "val"));
}

// ═══════════════════════════════════════════════════════════════════════
// SimpleSelector::matches — 通过 Document.query_selector 间接测试
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_query_selector_tag_match() {
    let mut doc = Document::new();
    let div = doc.create_element("div");
    let span = doc.create_element("span");
    doc.append_child(doc.root(), div).unwrap();
    doc.append_child(doc.root(), span).unwrap();
    assert_eq!(doc.query_selector(doc.root(), "div"), Some(div));
    assert_eq!(doc.query_selector(doc.root(), "span"), Some(span));
}

#[test]
fn test_query_selector_tag_case_insensitive() {
    let mut doc = Document::new();
    let div = doc.create_element("div");
    doc.append_child(doc.root(), div).unwrap();
    assert_eq!(doc.query_selector(doc.root(), "DIV"), Some(div));
}

#[test]
fn test_query_selector_tag_no_match() {
    let mut doc = Document::new();
    let div = doc.create_element("div");
    doc.append_child(doc.root(), div).unwrap();
    assert_eq!(doc.query_selector(doc.root(), "span"), None);
}

#[test]
fn test_query_selector_id_match() {
    let mut doc = Document::new();
    let el = doc.create_element("div");
    doc.set_attribute(el, "id", "main");
    doc.append_child(doc.root(), el).unwrap();
    assert_eq!(doc.query_selector(doc.root(), "#main"), Some(el));
}

#[test]
fn test_query_selector_id_no_match() {
    let mut doc = Document::new();
    let el = doc.create_element("div");
    doc.set_attribute(el, "id", "other");
    doc.append_child(doc.root(), el).unwrap();
    assert_eq!(doc.query_selector(doc.root(), "#main"), None);
}

#[test]
fn test_query_selector_id_missing() {
    let mut doc = Document::new();
    let el = doc.create_element("div");
    doc.append_child(doc.root(), el).unwrap();
    assert_eq!(doc.query_selector(doc.root(), "#main"), None);
}

#[test]
fn test_query_selector_class_match() {
    let mut doc = Document::new();
    let el = doc.create_element("div");
    doc.set_attribute(el, "class", "active");
    doc.append_child(doc.root(), el).unwrap();
    assert_eq!(doc.query_selector(doc.root(), ".active"), Some(el));
}

#[test]
fn test_query_selector_class_no_match() {
    let mut doc = Document::new();
    let el = doc.create_element("div");
    doc.set_attribute(el, "class", "inactive");
    doc.append_child(doc.root(), el).unwrap();
    assert_eq!(doc.query_selector(doc.root(), ".active"), None);
}

#[test]
fn test_query_selector_class_missing() {
    let mut doc = Document::new();
    let el = doc.create_element("div");
    doc.append_child(doc.root(), el).unwrap();
    assert_eq!(doc.query_selector(doc.root(), ".active"), None);
}

#[test]
fn test_query_selector_multiple_classes() {
    let mut doc = Document::new();
    let el = doc.create_element("div");
    doc.set_attribute(el, "class", "a b c");
    doc.append_child(doc.root(), el).unwrap();
    assert_eq!(doc.query_selector(doc.root(), ".a.b"), Some(el));
    // 缺少 b 类
    assert_eq!(doc.query_selector(doc.root(), ".a.x"), None);
}

#[test]
fn test_query_selector_attribute_exists() {
    let mut doc = Document::new();
    let el = doc.create_element("div");
    doc.set_attribute(el, "data-x", "val");
    doc.append_child(doc.root(), el).unwrap();
    assert_eq!(doc.query_selector(doc.root(), "[data-x]"), Some(el));
    assert_eq!(doc.query_selector(doc.root(), "[data-y]"), None);
}

#[test]
fn test_query_selector_attribute_exact() {
    let mut doc = Document::new();
    let el = doc.create_element("input");
    doc.set_attribute(el, "type", "text");
    doc.append_child(doc.root(), el).unwrap();
    assert_eq!(doc.query_selector(doc.root(), "[type=text]"), Some(el));
    assert_eq!(doc.query_selector(doc.root(), "[type=password]"), None);
}

#[test]
fn test_query_selector_attribute_includes() {
    let mut doc = Document::new();
    let el = doc.create_element("div");
    doc.set_attribute(el, "data", "foo bar baz");
    doc.append_child(doc.root(), el).unwrap();
    assert_eq!(doc.query_selector(doc.root(), "[data~=bar]"), Some(el));
    assert_eq!(doc.query_selector(doc.root(), "[data~=qux]"), None);
}

#[test]
fn test_query_selector_combined_tag_id_class() {
    let mut doc = Document::new();
    let el = doc.create_element("div");
    doc.set_attribute(el, "id", "main");
    doc.set_attribute(el, "class", "active");
    doc.set_attribute(el, "data-x", "val");
    doc.append_child(doc.root(), el).unwrap();
    assert_eq!(doc.query_selector(doc.root(), "div#main.active[data-x]"), Some(el));
}

#[test]
fn test_query_selector_combined_wrong_tag() {
    let mut doc = Document::new();
    let el = doc.create_element("span");
    doc.set_attribute(el, "id", "main");
    doc.set_attribute(el, "class", "active");
    doc.append_child(doc.root(), el).unwrap();
    assert_eq!(doc.query_selector(doc.root(), "div#main.active"), None);
}

#[test]
fn test_query_selector_combined_missing_class() {
    let mut doc = Document::new();
    let el = doc.create_element("div");
    doc.set_attribute(el, "id", "main");
    doc.append_child(doc.root(), el).unwrap();
    assert_eq!(doc.query_selector(doc.root(), "div#main.active"), None);
}

#[test]
fn test_query_selector_all_multiple_matches() {
    let mut doc = Document::new();
    let el1 = doc.create_element("div");
    let el2 = doc.create_element("div");
    let el3 = doc.create_element("span");
    doc.append_child(doc.root(), el1).unwrap();
    doc.append_child(doc.root(), el2).unwrap();
    doc.append_child(doc.root(), el3).unwrap();
    let results = doc.query_selector_all(doc.root(), "div");
    assert_eq!(results.len(), 2);
}

#[test]
fn test_query_selector_all_no_matches() {
    let mut doc = Document::new();
    let el = doc.create_element("div");
    doc.append_child(doc.root(), el).unwrap();
    let results = doc.query_selector_all(doc.root(), "span");
    assert!(results.is_empty());
}

#[test]
fn test_query_selector_invalid_selector() {
    let mut doc = Document::new();
    let el = doc.create_element("div");
    doc.append_child(doc.root(), el).unwrap();
    assert_eq!(doc.query_selector(doc.root(), ""), None);
    assert_eq!(doc.query_selector(doc.root(), "div#"), None);
}

// ═══════════════════════════════════════════════════════════════════════
// R145：template contents 对 light-DOM 查询不可见（spec HTML §4.7.4——contents 在
// inert DocumentFragment，非 template 元素的文档树后代；ZW 解析器暂内联为 template
// 子，查询遍历等效排除）。
// https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_query_skips_template_contents_r145() {
    let doc = parse_html("<html><body><template><p>IN</p></template><p>OUT</p></body></html>");
    let root = doc.root();
    // 纯 tag 查询命中 template 外的 p（template 内解析产物不可见）。
    let hit = doc.query_selector(root, "p").expect("p outside template found");
    let html = doc.outer_html(hit);
    assert_eq!(html, "<p>OUT</p>");
    // querySelectorAll 同语义：仅 1 个（不含 template 内）。
    assert_eq!(doc.query_selector_all(root, "p").len(), 1);
    // template 元素自身可命中（opacity 只挡子树）。
    assert!(doc.query_selector(root, "template").is_some());
}

#[test]
fn test_query_explicit_template_addressing_r145() {
    // WC-M2 收敛：contents 真实化后 template 内解析产物在 contents fragment（不在文档树），
    // **任何** light-DOM 查询（含显式 template 段组合链）都不可达——spec：contents 不是
    // template 元素的文档树后代；shim 的 template.content 子代理走 contents 数据源
    //（host `template_contents_children`），不再依赖结构路径直查。
    let doc = parse_html("<html><body><template><p>IN</p></template></body></html>");
    let root = doc.root();
    assert_eq!(doc.query_selector(root, "body > template > p"), None);
    assert!(doc.query_selector_all(root, "template p").is_empty());
    // contents 内容仍可经 template_contents API 直达（fragment children）。
    let tmpl = doc.query_selector(root, "template").expect("template found");
    let contents = doc.template_contents(tmpl).expect("contents fragment");
    assert_eq!(doc.child_nodes(contents).len(), 1);
    assert_eq!(doc.text_content(contents).as_deref(), Some("IN"));
}

#[test]
fn test_query_skips_nested_template_contents_r145() {
    let doc = parse_html("<html><body><template><div><span>X</span></div></template><span>Y</span></body></html>");
    let root = doc.root();
    // 嵌套 template 子树整体不可见。
    let hit = doc.query_selector(root, "span").expect("span outside template");
    assert_eq!(doc.text_content(hit).as_deref(), Some("Y"));
    // div（只存在于 template 内）light-DOM 查询不可见。
    assert!(doc.query_selector(root, "div").is_none());
}

// R153（js-dom M4）：`:invalid` 的 spec 三类匹配（HTML `selector-invalid`）——② form 是
// ≥1 无效候选的 form owner；③ fieldset 拥有 ≥1 无效候选后代（祖先形态；候选自身形态
// 既有测试已覆盖）。WPT Element-closest `test11.closest(':invalid')` 期望 fieldset。
#[test]
fn test_invalid_selector_form_fieldset_ancestors_r153() {
    let mut doc = crate::Document::new();
    let root = doc.root();

    // form > fieldset > input[required]（空 value = 无效候选）。
    let form = doc.create_element("form");
    let fieldset = doc.create_element("fieldset");
    let req_empty = doc.create_element("input");
    doc.set_attribute(req_empty, "required", "");
    doc.append_child(fieldset, req_empty).unwrap();
    doc.append_child(form, fieldset).unwrap();
    doc.append_child(root, form).unwrap();

    // ① 候选自身。
    assert!(doc.matches(req_empty, ":invalid"), "required 空 input 应匹配 :invalid");
    // ③ fieldset 祖先形态（任意后代）。
    assert!(
        doc.matches(fieldset, ":invalid"),
        "含无效候选后代的 fieldset 应匹配 :invalid"
    );
    // ② form 祖先形态（form owner 关系——候选的最近 form 祖先是它）。
    assert!(doc.matches(form, ":invalid"), "无效候选的 form owner 应匹配 :invalid");

    // 无效候选移除后 fieldset/form 失效（无无效后代）。
    let valid_input = doc.create_element("input");
    doc.set_attribute(valid_input, "required", "");
    doc.set_attribute(valid_input, "value", "x");
    doc.replace_child(fieldset, valid_input, req_empty).unwrap();
    assert!(
        !doc.matches(fieldset, ":invalid"),
        "后代全部有效后 fieldset 不匹配 :invalid"
    );
    assert!(!doc.matches(form, ":invalid"), "后代全部有效后 form 不匹配 :invalid");

    // 非 form/fieldset 祖先（div 内无效候选）不匹配 :invalid（spec 仅两类祖先形态）。
    let div = doc.create_element("div");
    let req_empty2 = doc.create_element("input");
    doc.set_attribute(req_empty2, "required", "");
    doc.append_child(div, req_empty2).unwrap();
    doc.append_child(root, div).unwrap();
    assert!(
        !doc.matches(div, ":invalid"),
        "div 不匹配 :invalid（spec 仅 form/fieldset 祖先形态）"
    );

    // :valid 祖先形态与 :invalid 互补（spec selector-valid ②③，HTML §4.10.20）：
    // fieldset 无无效候选后代、form 非任何无效候选的 form owner 即匹配。
    // （本测试原钉「仅 candidates」读法，已被刀179 勘误臂校正——见
    // document::validation `is_valid_element` 模块注释与 wptfyi-html 刀179。）
    assert!(doc.matches(fieldset, ":valid"), "后代全部有效的 fieldset 应匹配 :valid");
    assert!(doc.matches(form, ":valid"), "仅有效候选的 form owner 应匹配 :valid");
}

// 诊断（B2 切片 2）：`dl + dl > dt` 链在文档级 qSA 的匹配行为——WPT
// input-events getTargetRanges 语料页面 `querySelector("P + p > b")`/
// `querySelector("dl + dl > dt")` 崩 firstChild-null 的引擎侧复现。
#[test]
fn diag_chain_sibling_match() {
    let doc = parse_html("<html><body><dl><dt>a</dt></dl><dl><dt>b</dt></dl></body></html>");
    let root = doc.root();
    let hits = doc.query_selector_all(root, "dl + dl > dt");
    println!("dl + dl > dt hits: {}", hits.len());
    assert_eq!(hits.len(), 1, "dl + dl > dt 应命中第二个 dl 的 dt");

    let doc2 = parse_html("<html><body><p><b>x</b></p><p><b>y</b></p></body></html>");
    let root2 = doc2.root();
    assert_eq!(doc2.query_selector_all(root2, "p + p").len(), 1, "p + p 应命中第二个 p");
    assert_eq!(doc2.query_selector_all(root2, "p + p > b").len(), 1, "p + p > b 应命中");
    // 大写类型选择器（HTML 文档 ASCII 大小写不敏感，selectors-4 §6.1）。
    assert_eq!(doc2.query_selector_all(root2, "P").len(), 2, "大写 P 应匹配两个 p");
    assert_eq!(
        doc2.query_selector_all(root2, "P + p > b").len(),
        1,
        "大写 P + p > b 应命中"
    );

    // 子树根作用域（find_by_selector('div') → 编辑宿主 div 为根的元素级查询——
    // WPT 语料 gEditor.querySelector 的宿主消费面）。
    let doc3 =
        parse_html("<html><body><div contenteditable><dl><dt>a</dt></dl><dl><dt>b</dt></dl></div></body></html>");
    let root3 = doc3.root();
    let div_root = doc3.query_selector(root3, "body > div").expect("编辑宿主 div 应可定位");
    assert_eq!(
        doc3.query_selector_all(div_root, "dt").len(),
        2,
        "子树根 dt 简单形应命中 2"
    );
    assert_eq!(
        doc3.query_selector_all(div_root, "dl + dl > dt").len(),
        1,
        "子树根链形应命中 1"
    );
    let p_root = doc2.query_selector(root2, "body > p").expect("p 应可定位");
    assert_eq!(doc2.query_selector_all(p_root, "b").len(), 1, "子树根 b 应命中");
}
