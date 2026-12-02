//! k177 探针：inline `inherit` 关键字在非继承属性上的折叠——CT 过渡 from 端
//! 塌初值（flex-grow-interpolation `inherit→2` 全通道 got 插值自 0）的层级定位。
//! 若本测试绿＝cascade/inheritance 层正确，缺口在 runner before-change 锚或 shim
//! gCS 缓存；若红＝style-system 折叠缺陷（inherit_property 或 resolve_keyword）。

use zero_dom::parse_html;
use zero_style_system::StyleSystem;

#[test]
fn r5518_inline_inherit_resolves_parent_value() {
    let html = r#"<div style="flex-grow: 3">
    <div id="t" style="flex-grow: inherit"></div>
  </div>
</div>"#;
    let doc = parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    // 找 #t 的 computed flex-grow
    let mut found = None;
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        if let Some(n) = doc.get(id) {
            if let zero_dom::NodeKind::Element(e) = &n.kind {
                let is_target = e.local_name() == "div"
                    && e.attributes
                        .iter()
                        .any(|a| a.name.local.as_ref() == "id" && a.value.as_ref() == "t");
                if is_target {
                    found = Some(id);
                    break;
                }
            }
        }
        let mut c = doc.first_child(id);
        while let Some(x) = c {
            stack.push(x);
            c = doc.next_sibling(x);
        }
    }
    let id = found.expect("target not found");
    let cs = styles.get(&id).expect("no computed style");
    assert!(
        (cs.flex_grow - 3.0).abs() < 1e-6,
        "inline flex-grow:inherit should fold to parent 3.0, got {}",
        cs.flex_grow
    );
}

/// 父值 sanity：inline `flex-grow: 3` 在父元素上是否真落 3（inherit 塌 0 的
/// 另一解释＝父槽位本身 0，inherit 拷贝正确）。
#[test]
fn r5518_parent_inline_flex_grow_applies() {
    let html = r#"<div id="p" style="flex-grow: 3">
    <div id="t"></div>
  </div>
</div>"#;
    let doc = parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut found = std::collections::HashMap::new();
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        if let Some(zero_dom::NodeKind::Element(e)) = doc.get(id).map(|n| &n.kind) {
            for a in &e.attributes {
                if a.name.local.as_ref() == "id" {
                    found.insert(a.value.to_string(), id);
                }
            }
        }
        let mut c = doc.first_child(id);
        while let Some(x) = c {
            stack.push(x);
            c = doc.next_sibling(x);
        }
    }
    let pid = found.get("p").copied().expect("parent not found");
    let tid = found.get("t").copied().expect("target not found");
    let p = styles.get(&pid).expect("no parent style");
    let t = styles.get(&tid).expect("no target style");
    assert!(
        (p.flex_grow - 3.0).abs() < 1e-6,
        "parent inline flex-grow:3 should be 3.0, got {}",
        p.flex_grow
    );
    assert!(
        (t.flex_grow - 0.0).abs() < 1e-6,
        "target undeclared (non-inherited) should be initial 0, got {}",
        t.flex_grow
    );
}

#[test]
fn r5518_inline_inherit_flex_basis_resolves_parent_value() {
    let html = r#"<div style="flex-basis: 3%">
    <div id="t" style="flex-basis: inherit"></div>
  </div>
</div>"#;
    let doc = parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut found = None;
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        if let Some(n) = doc.get(id) {
            if let zero_dom::NodeKind::Element(e) = &n.kind {
                let is_target = e.local_name() == "div"
                    && e.attributes
                        .iter()
                        .any(|a| a.name.local.as_ref() == "id" && a.value.as_ref() == "t");
                if is_target {
                    found = Some(id);
                    break;
                }
            }
        }
        let mut c = doc.first_child(id);
        while let Some(x) = c {
            stack.push(x);
            c = doc.next_sibling(x);
        }
    }
    let id = found.expect("target not found");
    let cs = styles.get(&id).expect("no computed style");
    let s = format!("{:?}", cs.flex_basis);
    assert!(
        s.contains("Percent") && s.contains("3"),
        "inline flex-basis:inherit should fold to parent 3%, got {s}"
    );
}
