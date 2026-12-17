//! 刀k401（wptfyi-dom sanitizer-in-adoption-agency）：AAA 幻影/重定向表 parse-time
//! 修复 Rust 侧钉测——纯解析链（html5ever-local 重定向表＋AA sanitizer 钩子），
//! 不经 JS 桥。用例与 EXP 全部机械取自语料 .sub.dat（上游 chrome/firefox/safari
//! 全绿＝规范形），块号与 docs/goal/wptfyi-dom/evidence/k401-aaa-builder-aa/ 一致。
use html5ever::tree_builder::{SanUnwrapCfg, SanUnwrapTarget};
use markup5ever::LocalName;
use zero_dom::{NodeKind, parse_html_fragment_with_scripting, parse_html_fragment_with_scripting_materialized};

fn cfg_bare(names: &[&str]) -> SanUnwrapCfg {
    SanUnwrapCfg {
        targets: names
            .iter()
            .map(|n| SanUnwrapTarget {
                ns: None,
                local: LocalName::from(*n),
            })
            .collect(),
    }
}

/// 片段顶层形状串（root > html 包裹 > 子树形状，语料 .sub.dat 管道形逐行转写）。
fn shape(html: &str, unwrap: Option<SanUnwrapCfg>) -> String {
    let doc = parse_html_fragment_with_scripting(html, "http://www.w3.org/1999/xhtml", "div", true, false, unwrap);
    let root = doc.root();
    let html_wrap = doc
        .child_nodes(root)
        .into_iter()
        .find(|&c| matches!(doc.get(c).map(|n| &n.kind), Some(NodeKind::Element(_))))
        .expect("html wrapper");
    let mut out = Vec::new();
    walk(&doc, html_wrap, 0, &mut out);
    out.join(" ~ ")
}

/// 刀k401：materialized 变体同形钉——引擎写链（`replace_inner_html_unsafe`）消费
/// 的是 [`parse_html_fragment_with_scripting_materialized`] 产物，物化臂须与裸
/// 解析形状逐字节恒等（DSR 物化不扰动 light 子序）。
fn shape_materialized(html: &str, unwrap: Option<SanUnwrapCfg>) -> String {
    let doc = parse_html_fragment_with_scripting_materialized(
        html,
        "http://www.w3.org/1999/xhtml",
        "div",
        true,
        false,
        unwrap,
    );
    let root = doc.root();
    let html_wrap = doc
        .child_nodes(root)
        .into_iter()
        .find(|&c| matches!(doc.get(c).map(|n| &n.kind), Some(NodeKind::Element(_))))
        .expect("html wrapper");
    let mut out = Vec::new();
    walk(&doc, html_wrap, 0, &mut out);
    out.join(" ~ ")
}

fn walk(doc: &zero_dom::Document, id: zero_dom::NodeId, d: usize, out: &mut Vec<String>) {
    for c in doc.child_nodes(id) {
        let pad = "  ".repeat(d);
        match doc.get(c).map(|n| &n.kind) {
            Some(NodeKind::Element(el)) => {
                out.push(format!("{pad}<{}>", el.local_name()));
                walk(doc, c, d + 1, out);
            }
            Some(NodeKind::Text(t)) => out.push(format!("{pad}\"{}\"", t.content)),
            Some(NodeKind::Comment(cm)) => out.push(format!("{pad}<!--{}-->", cm.content)),
            Some(other) => out.push(format!("{pad}#{other:?}")),
            None => {}
        }
    }
}

const CASES: &[(&str, &[&str], &str)] = &[
    ("<b><div>Text</b>", &["div"], "<b> ~   \"Text\" ~ <b>"), // dat 块 7
    (
        "<b><em><div>Text</b>after",
        &["div"],
        "<b> ~   <em> ~     \"Text\" ~ <em> ~   <b> ~   \"after\"",
    ), // dat 块 13
    (
        "<b><em><s><div>Text</b>after</div>more",
        &["div", "s"],
        "<b> ~   <em> ~     \"Text\" ~ <em> ~   <b> ~   \"aftermore\"",
    ), // dat 块 14
    (
        "<b><em><u><div>Text</b>after",
        &["div"],
        "<b> ~   <em> ~     <u> ~       \"Text\" ~ <em> ~   <u> ~     <b> ~     \"after\"",
    ), // dat 块 15
    (
        "<b><u><em><div>Text</b>after",
        &["div", "em"],
        "<b> ~   <u> ~     \"Text\" ~ <u> ~   <b> ~   \"after\"",
    ), // dat 块 16
    (
        "<b><div><section>Text</b>after",
        &["div", "section"],
        "<b> ~   \"Text\" ~ <b> ~ <b> ~ \"after\"",
    ), // dat 块 19
    (
        "<b><em><div>Text</b>after</div>more",
        &["div"],
        "<b> ~   <em> ~     \"Text\" ~ <em> ~   <b> ~   \"aftermore\"",
    ), // dat 块 21
    (
        "<table><b><div>x</b>y",
        &["div"],
        "<b> ~   \"x\" ~ <b> ~ \"y\" ~ <table>",
    ), // dat 块 30
    (
        "<b><i><div>Text</b>after",
        &["i", "div"],
        "<b> ~   \"Text\" ~ <b> ~ \"after\"",
    ), // dat 块 44
    (
        "<b><u><em><div>Text</b>after</div>more",
        &["div", "em"],
        "<b> ~   <u> ~     \"Text\" ~ <u> ~   <b> ~   \"aftermore\"",
    ), // dat 块 46
    (
        "<table><b><div>x</b><input type=\"hidden\">",
        &["div"],
        "<b> ~   \"x\" ~ <b> ~ <input> ~ <table>",
    ), // dat 块 48
    (
        "<article><b><i><section><div><div><div><div><div><div><div><div>x</b>y</article>z",
        &[],
        "<article> ~   <b> ~     <i> ~   <i> ~     <section> ~       <b> ~       <div> ~         <b> ~         <div> ~           <b> ~           <div> ~             <b> ~             <div> ~               <b> ~               <div> ~                 <b> ~                 <div> ~                   <b> ~                   <div> ~                     <b> ~                       <div> ~                         \"xy\" ~ <i> ~   <b> ~     \"z\"",
    ), // dat 块 49（plain article 形，AAA 标准重构）
    (
        "<article><b><i><section><div><div><div><div><div><div><div><div>x</b>y</article>z",
        &["section"],
        "<article> ~   <b> ~     <i> ~   <i> ~     <b> ~     <div> ~       <b> ~       <div> ~         <b> ~         <div> ~           <b> ~           <div> ~             <b> ~             <div> ~               <b> ~               <div> ~                 <b> ~                 <div> ~                   <b> ~                     <div> ~                       \"xy\" ~ <i> ~   <b> ~     \"z\"",
    ), // dat 块 50（rWC section，bookmark 移动翻转表序＝testcase #50）
    (
        "<table><b><i><div>x</b>y</div><span>z</span>",
        &["i", "div"],
        "<b> ~   \"x\" ~ <b> ~ \"y\" ~ <span> ~   \"z\" ~ <table>",
    ), // dat 块 55
];

#[test]
fn k401_aaa_shapes_match_corpus() {
    let mut failures = Vec::new();
    for (input, targets, exp) in CASES {
        let got = shape(input, Some(cfg_bare(targets)));
        if got != *exp {
            failures.push(format!("dat 块输入 {input:?}\n  EXP: {exp}\n  GOT: {got}",));
        }
    }
    if !failures.is_empty() {
        panic!("{} / {} 形状失配\n{}", failures.len(), CASES.len(), failures.join("\n"));
    }
}

#[test]
fn k401_aaa_shapes_materialized_identical() {
    let mut failures = Vec::new();
    for (input, targets, exp) in CASES {
        let got = shape_materialized(input, Some(cfg_bare(targets)));
        if got != *exp {
            failures.push(format!("dat 块输入 {input:?}\n  EXP: {exp}\n  GOT: {got}",));
        }
    }
    if !failures.is_empty() {
        panic!(
            "{} / {} materialized 形状失配\n{}",
            failures.len(),
            CASES.len(),
            failures.join("\n")
        );
    }
}
