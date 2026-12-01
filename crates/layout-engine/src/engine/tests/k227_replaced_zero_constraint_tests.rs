//! 刀 k227：替换元素约束零消解真值钉（css-sizing-4 §4.1 + CSS2 §10.4 min 胜 max）。
//! driving: WPT css-sizing/aspect-ratio/replaced-element-043 残 27F 勘形——零
//! preferred/cap 槽形 attr 固有兜底（15）抢在 transferred 0 前；min×零-cap 混合形
//! 需「钳＋两步单向消解＋每步重钳」（min 胜 max）。零形窄臂四组逐钉＋绿守卫。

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

fn canvas(body: &str, style: &str) -> String {
    format!(r#"<canvas id="c" width="15" height="15" style="aspect-ratio:2;{style}"></canvas>{body}"#)
}

/// 零 preferred 宽（043 canvas 1 形）：width:0 绑 w=0 → transferred h=0；旧解
/// attr 兜底 15×15（gate 挡臂＋taffy 零 transferred 失守）。
#[test]
fn k227_zero_pref_width() {
    let (doc, root) = layout(&canvas("", "width:0"));
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        c.width < 0.5 && c.height < 0.5,
        "width:0 forces 0x0 via transfer, got {}x{}",
        c.width,
        c.height
    );
}

/// 零 preferred 高（043 canvas 7 形）：height:0px 绑 h=0 → transferred w=0。
#[test]
fn k227_zero_pref_height() {
    let (doc, root) = layout(&canvas("", "height:0px"));
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        c.width < 0.5 && c.height < 0.5,
        "height:0 forces 0x0 via transfer, got {}x{}",
        c.width,
        c.height
    );
}

/// 零 cap 宽（043 canvas 25 形）：max-width:0 钳 w=0 → 消解传 h=0。
#[test]
fn k227_zero_cap_width() {
    let (doc, root) = layout(&canvas("", "max-width:0px"));
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        c.width < 0.5 && c.height < 0.5,
        "max-width:0 clamps w and transfers h, got {}x{}",
        c.width,
        c.height
    );
}

/// 零 cap 高（043 canvas 31 形）：max-height:0 钳 h=0 → 消解传 w=0；旧解 h=1
///（taffy cap 零地板）w=15。
#[test]
fn k227_zero_cap_height() {
    let (doc, root) = layout(&canvas("", "max-height:0px"));
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        c.width < 0.5 && c.height < 0.5,
        "max-height:0 clamps h and transfers w, got {}x{}",
        c.width,
        c.height
    );
}

/// B 组（043 canvas 85 形）：min-width:20px × max-height:0px → (20, 0)——min 胜
/// max（CSS2 §10.4）：h 零消解回传 w=0 被重钳 floor 20 拉回。通用臂双向回传不
/// 重钳对轴 floor 会解 (0,0)。
#[test]
fn k227_min_floor_beats_zero_cap_h() {
    let (doc, root) = layout(&canvas("", "min-width:20px;max-height:0px"));
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        (c.width - 20.0).abs() < 0.5 && c.height < 0.5,
        "min-width floor survives zero cap-h transfer, got {}x{}",
        c.width,
        c.height
    );
}

/// C 组（043 canvas 112 形）：max-width:0px × min-height:15px → (0, 15)——w 零
/// 绑后传 h=0 被 min-height floor 拉回 15，回传 w=30 被 cap 0 重钳回 0。通用臂
/// 双向回传震荡会解 (30,15)。
#[test]
fn k227_min_h_beats_zero_cap_w() {
    let (doc, root) = layout(&canvas("", "max-width:0px;min-height:15px"));
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        c.width < 0.5 && (c.height - 15.0).abs() < 0.5,
        "min-height floor survives zero cap-w transfer, got {}x{}",
        c.width,
        c.height
    );
}

/// D 组（043 canvas 151 形）：max-width:10px × max-height:0px → (0, 0)——双 cap
/// 链式消解（w=10 → h=5 → h 零钳 → w 回 0 被 cap 10 重钳）。
#[test]
fn k227_double_cap_zero() {
    let (doc, root) = layout(&canvas("", "max-width:10px;max-height:0px"));
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        c.width < 0.5 && c.height < 0.5,
        "double cap resolves to 0x0, got {}x{}",
        c.width,
        c.height
    );
}

/// 绿守卫（043 canvas 1 左邻 min-width 段首案）：min-width:0px＝初始值无约束 →
/// attr 兜底 15×8（15/2=7.5 ceil）不变——gate 排 min 槽，零形窄臂静默。
#[test]
fn k227_min_zero_only_guard() {
    let (doc, root) = layout(&canvas("", "min-width:0px"));
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        (c.width - 15.0).abs() < 0.5 && (c.height - 8.0).abs() < 0.5,
        "min-width:0 is a no-op, attr fallback 15x8 stays, got {}x{}",
        c.width,
        c.height
    );
}
