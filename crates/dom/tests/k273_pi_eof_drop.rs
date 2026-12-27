//! K273 钉测：EOF 截断的处理指令按现行 HTML 规范（tokenizer 13.2.5.72–76）丢弃节点。
//! 上游 html5ever 0.38.0 无处理指令 tokenizer 状态，`<?` 一律落 bogus comment 且 EOF
//! 时发射注释；本仓经 crates/html5ever-local 补丁在 bogus comment 的 EOF 臂上按所处
//! 处理指令子状态分类：open/target/after-target/data/questionable 态 →
//! eof-in-processing-instruction，节点忽略；非法/禁用 target 已转换回 bogus comment
//! → 照旧发射。语料面：html5lib PI.dat/tests1.dat 7 个失败案（期望骨架）。

use zero_dom::{NodeKind, parse_html};

/// 顶层注释串：解析后 Document 直接子节点中的注释内容序列。
fn top_level_comments(html: &str) -> Vec<String> {
    let doc = parse_html(html);
    doc.child_nodes(doc.root())
        .into_iter()
        .filter_map(|c| doc.get(c))
        .filter_map(|n| match &n.kind {
            NodeKind::Comment(d) => Some(d.content.clone()),
            _ => None,
        })
        .collect()
}

/// body 内注释串。
fn body_comments(html: &str) -> Vec<String> {
    let doc = parse_html(html);
    let body = doc.query_selector(doc.root(), "body").expect("body");
    doc.child_nodes(body)
        .into_iter()
        .filter_map(|c| doc.get(c))
        .filter_map(|n| match &n.kind {
            NodeKind::Comment(d) => Some(d.content.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn eof_truncated_pi_is_dropped() {
    // https://html.spec.whatwg.org/multipage/parsing.html#eof-in-processing-instruction
    assert!(top_level_comments("<?").is_empty());
    assert!(body_comments("<body><?").is_empty());
    assert!(body_comments("<body><?start").is_empty());
    assert!(body_comments("<body><?start?").is_empty());
    assert!(body_comments("<body><?start ").is_empty());
    assert!(body_comments("<body><?start data").is_empty());
    assert!(body_comments("<body><?start ? ?").is_empty());
}

#[test]
fn pi_invalid_target_conversions_emit_comment() {
    // 非法 target 字符（invalid-processing-instruction-target）与禁用 target
    // （disallowed-processing-instruction-target，xml/xml-stylesheet ASCII ci）
    // 在 EOF 前已转换回 bogus comment → 发射注释；钉住与上游一致的旧行为不回归。
    assert_eq!(top_level_comments("<?xml version"), vec!["?xml version".to_string()]);
    assert_eq!(top_level_comments("<? "), vec!["? ".to_string()]);
    assert_eq!(top_level_comments("<?#"), vec!["?#".to_string()]);
    assert_eq!(top_level_comments("<?a$"), vec!["?a$".to_string()]);
}

#[test]
fn non_pi_bogus_comment_paths_unchanged() {
    // 非 PI 来源的 bogus comment（end-tag-open、markup-declaration-open）不受补丁影响。
    assert_eq!(top_level_comments("<!"), vec!["".to_string()]);
    assert_eq!(top_level_comments("<!--x-->"), vec!["x".to_string()]);
    assert_eq!(top_level_comments("</?x"), vec!["?x".to_string()]);
}

#[test]
fn terminated_pi_still_treated_as_comment() {
    // 已终止（带 >）的 `<?…>` 行为不变：DOM 层为注释；PI 视图由 shim 层负责。
    let doc = parse_html("<html><body><?a>b</body></html>");
    let body = doc.query_selector(doc.root(), "body").expect("body");
    let comments: Vec<String> = doc
        .child_nodes(body)
        .into_iter()
        .filter_map(|c| doc.get(c))
        .filter_map(|n| match &n.kind {
            NodeKind::Comment(d) => Some(d.content.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(comments, vec!["?a".to_string()]);
}

#[test]
fn pi_terminated_by_lone_gt_emits_per_current_spec() {
    // 刀k583：现行规范 PI data/questionable 态的 `>` 臂均为「发射当前 PI token」——
    // 孤立 `>` 即终结，不再吞至 `?>`（旧草稿「只在 `?>` 终止」语义已废弃；Chrome
    // 实测同形 `<?foo bar>` → pi:foo:bar，见常驻钉面 html/syntax/parsing/
    // processing-instruction-parsing.html tokenizer states 用例）。已推入注释数据的
    // 尾 `?` 保留不剥（bogus comment 等价形与 html5lib 骨架一致）。
    // https://html.spec.whatwg.org/multipage/parsing.html#processing-instruction-data-state
    assert_eq!(
        body_comments("<body><?start a=\">\"?>tail</body>"),
        vec!["?start a=\"".to_string()]
    );
    assert_eq!(
        body_comments("<body><?start name=\"p\">tail</body>"),
        vec!["?start name=\"p\"".to_string()]
    );
    assert_eq!(
        body_comments("<body><?marker?>tail</body>"),
        vec!["?marker?".to_string()]
    );
    // 禁用 target 回退 bogus comment：在首个 `>` 终止（不再等待 `?>`）。
    assert_eq!(
        top_level_comments("<?xml version=\"1.0\"?>tail"),
        vec!["?xml version=\"1.0\"?".to_string()]
    );
}
