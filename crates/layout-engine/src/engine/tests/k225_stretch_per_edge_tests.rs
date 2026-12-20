//! 刀 k225：stretch 块轴 per-edge margin 视零真值钉（css-sizing-4 §5.2/§5.3 +
//! csswg #11044/#13260）。driving: WPT css-sizing/stretch/block-height-004/005/007/
//! 011 残 21F 勘形——按端视零（CB 物理端装饰判）、BFC 认定补 flow-root、视零域
//! height 本体 frame 扣除、竖排 height 物理轴臂。四缺口逐钉。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use std::sync::Arc;
use zero_dom::NodeKind;
use zero_style_system::StyleSystem;

fn find_id<'a>(doc: &zero_dom::Document, root: &'a LayoutBox, id: &str) -> Option<&'a LayoutBox> {
    let mut stack: Vec<&LayoutBox> = vec![root];
    while let Some(b) = stack.pop() {
        let hit = b
            .node_id
            .and_then(|nid| doc.get(nid))
            .map(|n| {
                matches!(
                    &n.kind,
                    NodeKind::Element(e) if e.get_attribute("id").as_deref() == Some(id)
                )
            })
            .unwrap_or(false);
        if hit {
            return Some(b);
        }
        stack.extend(&b.children);
    }
    None
}

fn layout(body: &str) -> (zero_dom::Document, LayoutBox) {
    let html = format!("<!DOCTYPE html>\n<body>{body}</body>");
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    (doc, Arc::try_unwrap(result.root).unwrap_or_else(|arc| (*arc).clone()))
}

/// per-edge（#11044 案 6 形）：CB 仅 border-bottom（无顶装饰非 BFC）→ top margin
/// 折叠穿入视零、bottom 计入——stretch 盒 = 100 − 10 = 90（border-box，3px 边框
/// 已含内）。旧全扣形解 80。
#[test]
fn k225_per_edge_bottom_border_only() {
    let (doc, root) = layout(
        r#"<div style="width:100px;height:100px;border-bottom:5px solid blue;">
  <div id="inner" style="height:stretch;margin:10px;border:3px solid brown;"></div>
</div>"#,
    );
    let inner = find_id(&doc, &root, "inner").expect("inner box");
    assert!(
        (inner.height - 90.0).abs() < 0.5,
        "only bottom margin counted, got {}",
        inner.height
    );
}

/// 视零域 frame 扣除（#11044 案 1 形）：CB 无装饰非 BFC → 两端 margin 视零、
/// margin-box = CB content 100 → border-box 100（content 94 = 100 − 3px×2）。
/// 旧 sizing 臂 content=cbh → border-box 106 顶过头。
#[test]
fn k225_undecorated_frame_subtracted() {
    let (doc, root) = layout(
        r#"<div style="width:100px;height:100px;position:relative;">
  <div id="inner" style="height:stretch;margin:10px;border:3px solid magenta;"></div>
</div>"#,
    );
    let inner = find_id(&doc, &root, "inner").expect("inner box");
    assert!(
        (inner.height - 100.0).abs() < 0.5,
        "margin treated as zero, border-box = cb, got {}",
        inner.height
    );
}

/// BFC 认定补 flow-root（#11044 案 8 形）：outer display:flow-root 是 BFC root
///（CSS Display 3）→ 两端 margin 计入——stretch 盒 = 100 − 20 = 80。旧判定漏
/// FlowRoot → 整段跳过解 106。
#[test]
fn k225_flow_root_cb_counts_both() {
    let (doc, root) = layout(
        r#"<div style="width:100px;height:100px;display:flow-root;">
  <div id="inner" style="height:stretch;margin:10px;border:3px solid orange;"></div>
  <div></div>
</div>"#,
    );
    let inner = find_id(&doc, &root, "inner").expect("inner box");
    assert!(
        (inner.height - 80.0).abs() < 0.5,
        "flow-root CB counts both margins, got {}",
        inner.height
    );
}

/// 竖排物理轴臂（#13260 案 5 形）：vertical-rl 盒 height:stretch = 物理高，视零
/// 按 CB 物理顶/底边判——CB 仅 border-top（5px）→ mt 1 计入、mb 5 折叠穿出视零
/// → 50 − 1 = 49。旧垂直 return 域无修正解 50。
#[test]
fn k225_vertical_border_top_counts_mt() {
    let (doc, root) = layout(
        r#"<div style="width:50px;height:50px;border-top:5px solid;">
  <div id="child" style="writing-mode:vertical-rl;width:20px;height:stretch;margin:1px 3px 5px 7px;">1</div>
</div>"#,
    );
    let child = find_id(&doc, &root, "child").expect("child box");
    assert!(
        (child.height - 49.0).abs() < 0.5,
        "vertical height:stretch counts only top margin, got {}",
        child.height
    );
}

/// 双端装饰全扣（#13260 案 1 形＝block-height-011 border 组）：CB border 全边
/// → 两端 margin 计入——stretch 盒 = 100 − 25×2 = 50。锁存 decorated per-edge
/// 端双计入形。
#[test]
fn k225_decorated_both_ends_full() {
    let (doc, root) = layout(
        r#"<div style="width:100px;height:100px;margin:25px;border:3px solid;">
  <div id="test" style="margin:25px;height:stretch;"></div>
</div>"#,
    );
    let test = find_id(&doc, &root, "test").expect("test box");
    assert!(
        (test.height - 50.0).abs() < 0.5,
        "decorated CB counts both margins, got {}",
        test.height
    );
}
