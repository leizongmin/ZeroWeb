//! 刀k400（wptfyi-dom sanitizer-api sethtml-tree-construction）：parse-time rwc
//! 路由面 Rust 侧隔离钉测——纯解析链（html5ever-local R1 插入路由＋DomBuilder R2
//! pop splice），不经 JS 桥。tc88/87 形状按语料 .sub.dat 期望（wptfyi-cache s=O
//! 上游全绿＝规范形）。
use html5ever::tree_builder::{SanUnwrapCfg, SanUnwrapTarget};
use markup5ever::LocalName;
use zero_dom::{NodeKind, parse_html_fragment_with_scripting};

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

/// 片段顶层形状串（root > html 包裹 > 子树形状，语料 .sub.dat 管道形近似）。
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

#[test]
fn k400_tc88_routed_source_order() {
    // EXP（.dat block 88）：tbody 在前、x 在后（路由形，非 foster 形）。
    let got = shape("<table><tr><td>y</td></tr>x</table>", Some(cfg_bare(&["table"])));
    assert_eq!(
        got, "<tbody> ~   <tr> ~     <td> ~       \"y\" ~ \"x\"",
        "tc88 引擎路由形"
    );
}

#[test]
fn k400_tc87_empty_target_keeps_foster() {
    // EXP（.dat block 87）：x 在前（空目标保 foster），tbody 次之（post-parse
    // splice——EOF 未闭合目标同样在终树 splice 面摘除，pop 挂点漏盖路径已闭合）。
    let got = shape("<table>x<tr><td>y", Some(cfg_bare(&["table"])));
    assert_eq!(
        got, "\"x\" ~ <tbody> ~   <tr> ~     <td> ~       \"y\"",
        "tc87 foster＋表尾 splice"
    );
}

#[test]
fn k400_p1_b_unwrap() {
    // P1 最小信号：b pop splice（显式闭合）。
    let got = shape("<b>hi</b>", Some(cfg_bare(&["b"])));
    assert_eq!(got, "\"hi\"", "b unwrap 纯文本");
}

#[test]
fn k400_tc28_adoption_tbody_foster_kept() {
    // EXP（adoption-agency .dat block 28，rwc[tbody]）：foster 锚点 table 幸存
    //（非 target）→ foster 保位（滞留守卫），空 tbody splice 摘除。误路由形
    // `[b, table[div…]]`（div 滞留幸存表内）为守卫前探针 P4 实证。
    let got = shape("<table><tbody><b><div>x</b>y", Some(cfg_bare(&["tbody"])));
    assert_eq!(
        got, "<b> ~ <div> ~   <b> ~     \"x\" ~   \"y\" ~ <table>",
        "tc28 foster 锚点幸存＝保 foster 位"
    );
}
