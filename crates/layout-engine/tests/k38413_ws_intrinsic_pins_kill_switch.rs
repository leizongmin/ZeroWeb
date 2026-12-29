//! k38413 kill-switch 负证：四开关 `=0` 逐臂回退旧语义。
//! - `ZW_WS_BREAKSPACES_MEASURE_PRESERVE=0`：纯空白 break-spaces 盒空叶 0 宽；
//! - `ZW_WS_HANG_EXTENT_EXCLUDE=0`：悬挂越界空白计入测量宽；
//! - `ZW_WS_BREAKSPACES_SPACE_GLUE=0`：preserve 分词空格独立成词（断点在空格前）；
//! - `ZW_WS_PSEUDO_FLATTEN_WS=0`：flatten run \A 按宿主继承折叠（nowrap 丢断行）。
//!
//! 每个开关在独立子进程启动前设置，避免并行用例抢先初始化其他开关的 LazyLock。

use zero_layout_engine::{LayoutEngine, LayoutResult};

type StyleMap = std::collections::HashMap<zero_dom::NodeId, zero_style_system::ComputedStyle>;
type InjectFn = dyn Fn(&mut zero_dom::Document, &mut StyleMap);

fn with_disabled_switch(test: &str, variable: &str, check: impl FnOnce()) {
    if std::env::var(variable).as_deref() == Ok("0") {
        check();
        return;
    }

    let output = std::process::Command::new(std::env::current_exe().expect("测试程序路径"))
        .args(["--exact", test])
        .env(variable, "0")
        .output()
        .expect("启动独立开关测试进程");
    assert!(
        output.status.success(),
        "{test} ({variable}=0) failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

fn layout_with_styles(inner: &str, inject: Option<&InjectFn>) -> (LayoutResult, zero_dom::Document) {
    let html = format!(r#"<html><body style="margin:0">{}</body>"#, inner);
    let mut doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let mut styles = sys.compute_styles(&doc, &[]);
    if let Some(f) = inject {
        f(&mut doc, &mut styles);
    }
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result: LayoutResult = engine.compute(&doc, &styles);
    (result, doc)
}

fn find_width_height(r: &LayoutResult, doc: &zero_dom::Document, id: &str) -> (f32, f32) {
    fn walk<'a>(
        b: &'a zero_layout_engine::types::LayoutBox,
        id: &str,
        doc: &zero_dom::Document,
    ) -> Option<&'a zero_layout_engine::types::LayoutBox> {
        if b.node_id
            .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
        {
            return Some(b);
        }
        b.children.iter().find_map(|c| walk(c, id, doc))
    }
    let b = walk(&r.root, id, doc).unwrap_or_else(|| panic!("#{id} 在树"));
    (b.width, b.height)
}

#[test]
fn kill_switch_a_breakspaces_measure_preserve() {
    with_disabled_switch(
        stringify!(kill_switch_a_breakspaces_measure_preserve),
        "ZW_WS_BREAKSPACES_MEASURE_PRESERVE",
        check_breakspaces_measure_preserve,
    );
}

fn check_breakspaces_measure_preserve() {
    let (r, doc) = layout_with_styles(
        r#"<div style="float:left;width:0;font:10px/1 Ahem"><div id="a" style="display:inline-block;white-space:break-spaces"> </div></div>"#,
        None,
    );
    let (w, _) = find_width_height(&r, &doc, "a");
    assert!((w - 0.0).abs() <= 0.5, "开关 A=0：空叶 0 宽（旧语义），got {w}");
}

#[test]
fn kill_switch_b_hang_extent_exclude() {
    with_disabled_switch(
        stringify!(kill_switch_b_hang_extent_exclude),
        "ZW_WS_HANG_EXTENT_EXCLUDE",
        check_hang_extent_exclude,
    );
}

fn check_hang_extent_exclude() {
    let (r, doc) = layout_with_styles(
        r#"<div style="float:left;width:0;font:10px/1 Ahem"><div id="a" style="display:inline-block;white-space:pre-wrap"> </div></div>"#,
        None,
    );
    let (w, _) = find_width_height(&r, &doc, "a");
    assert!(
        (w - 10.0).abs() <= 0.5,
        "开关 B=0：悬挂空格计 min-content（旧语义 10），got {w}"
    );
}

#[test]
fn kill_switch_c_breakspaces_space_glue() {
    with_disabled_switch(
        stringify!(kill_switch_c_breakspaces_space_glue),
        "ZW_WS_BREAKSPACES_SPACE_GLUE",
        check_breakspaces_space_glue,
    );
}

fn check_breakspaces_space_glue() {
    let (r, doc) = layout_with_styles(
        r#"<div style="float:left;width:0;font:10px/1 Ahem"><div id="a" style="display:inline-block;white-space:break-spaces">X É</div></div>"#,
        None,
    );
    let (w, _) = find_width_height(&r, &doc, "a");
    assert!(
        (w - 10.0).abs() <= 0.5,
        "开关 C=0：空格独立词形断点在前（旧语义 10），got {w}"
    );
}

#[test]
fn kill_switch_e_pseudo_flatten_ws() {
    with_disabled_switch(
        stringify!(kill_switch_e_pseudo_flatten_ws),
        "ZW_WS_PSEUDO_FLATTEN_WS",
        check_pseudo_flatten_ws,
    );
}

fn check_pseudo_flatten_ws() {
    let inject = |doc: &mut zero_dom::Document, styles: &mut StyleMap| {
        fn find_xbr(doc: &zero_dom::Document, id: zero_dom::NodeId) -> Option<zero_dom::NodeId> {
            if let Some(node) = doc.get(id) {
                if matches!(&node.kind, zero_dom::NodeKind::Element(e) if e.name.local == *"x-br") {
                    return Some(id);
                }
                for c in doc.child_nodes(id) {
                    if let Some(hit) = find_xbr(doc, c) {
                        return Some(hit);
                    }
                }
            }
            None
        }
        let xbr = find_xbr(doc, doc.root()).expect("x-br 在树");
        let nl = doc.create_text_node("\n");
        let _ = doc.append_child(xbr, nl);
        let pseudo_style = zero_style_system::ComputedStyle {
            white_space: zero_style_system::WhiteSpaceValue::PreLine,
            ..Default::default()
        };
        styles.insert(nl, pseudo_style);
    };
    let (r, doc) = layout_with_styles(
        r#"<div style="float:left;width:0;font:10px/1 Ahem"><div id="t" style="display:inline-block;white-space:nowrap">X <x-br></x-br>É</div></div>"#,
        Some(&inject),
    );
    let (_, h) = find_width_height(&r, &doc, "t");
    assert!(
        (h - 10.0).abs() <= 0.5,
        "开关 E=0：\\A 按容器 nowrap 折叠单行（旧语义 H10），got {h}"
    );
}
