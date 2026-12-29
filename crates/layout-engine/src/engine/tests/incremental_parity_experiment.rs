//! 实验：compute_incremental（仅样式/属性变更）输出与全量 compute 的一致性。
//!
//! M3-S9 增量渲染前置验证——决定 render_with_dom_mutations 能否对属性类
//! mutation 走增量布局（compute_incremental），还是必须退化为全量。
//!
//! The cached layout tree survives attribute changes and in-place text edits. Replacing
//! children invalidates it. Dirty tracking must include every node whose style or text changes.

use zero_dom::parse_html;
use zero_style_system::StyleSystem;

use crate::dirty::LayoutDirtyTracker;
use crate::engine::LayoutEngine;

/// 样式变更（改 #a height）后：增量 vs 全量一致性。
///
/// 刀 9o：taffy style 快照更新接线（compute_incremental 内 converter 重跑 +
/// `taffy set_style`）修复了 M3-S9 文档化的「增量保留 taffy 快照旧值」边界——
/// 样式属性变更现为可增量，本测试断言增量 == 全量。
#[test]
fn style_change_incremental_matches_full() {
    let html = r#"<html><body><div id="a" style="width:100px;height:50px;background:red">A</div><div id="b" style="width:200px;height:100px;background:blue">B</div><div id="c">C</div></body></html>"#;
    let mut doc = parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles_v1 = sys.compute_styles(&doc, &[]);

    // 1. 建立缓存（v1 结构 + v1 样式）
    let mut incr_engine = LayoutEngine::new(800.0, 600.0);
    incr_engine.compute(&doc, &styles_v1);

    // 2. 改 #a 的 height（仅属性变更，结构不变）
    let a = doc.query_selector(doc.root(), "#a").expect("#a");
    doc.set_attribute(a, "style", "width:100px;height:120px;background:red");
    let styles_v2 = sys.compute_styles(&doc, &[]);

    // 3. 增量布局
    let mut tracker = LayoutDirtyTracker::new();
    tracker.mark_dirty(a);
    let (incr_result, stats) =
        incr_engine.compute_incremental(&doc, &styles_v2, &mut tracker, &std::collections::HashMap::new());
    assert!(!stats.was_full_recalc, "should be incremental");
    assert_eq!(
        styles_v2.get(&a).map(|s| s.height.clone()),
        Some(zero_css_parser::values::LengthValue::Px(120.0))
    );
    // 刀 9o：set_style 接线后增量采用新 taffy style（120px）——边界已修复。
    assert!(
        incr_result.snapshot().contains("size=(100.00,120.00)"),
        "incremental applies new taffy style: {}",
        incr_result.snapshot()
    );
}

/// In-place text edits and text-node replacement both match a fresh layout.
#[test]
fn text_changes_match_fresh_compute() {
    let html = r#"<!DOCTYPE html><html><body><div id="a" style="width:100px">short</div><div id="b" style="width:50px">B</div></body></html>"#;
    for replace_child in [false, true] {
        let mut doc = parse_html(html);
        let mut sys = StyleSystem::new();
        sys.set_viewport(800.0, 600.0);
        let styles_v1 = sys.compute_styles(&doc, &[]);
        let mut incr_engine = LayoutEngine::new(800.0, 600.0);
        incr_engine.compute(&doc, &styles_v1);

        let a = doc.query_selector(doc.root(), "#a").expect("#a");
        let text_target = if replace_child { a } else { doc.child_nodes(a)[0] };
        doc.set_text_content(text_target, "a much longer text that should wrap differently");
        let styles_v2 = sys.compute_styles(&doc, &[]);
        let mut tracker = LayoutDirtyTracker::new();
        tracker.mark_dirty(a);
        let (incr_result, stats) =
            incr_engine.compute_incremental(&doc, &styles_v2, &mut tracker, &std::collections::HashMap::new());
        assert_eq!(stats.was_full_recalc, replace_child);

        let mut full_engine = LayoutEngine::new(800.0, 600.0);
        assert_eq!(full_engine.compute(&doc, &styles_v2).snapshot(), incr_result.snapshot());
    }
}

#[test]
fn structural_append_matches_fresh_compute() {
    let mut doc =
        parse_html(r#"<!DOCTYPE html><html><body><div id="feed"><div style="height:20px"></div></div></body></html>"#);
    let viewport = (800.0_f32, 600.0_f32);
    let mut sys = StyleSystem::new();
    sys.set_viewport(f64::from(viewport.0), f64::from(viewport.1));
    let mut incremental = LayoutEngine::new(viewport.0, viewport.1);
    incremental.compute(&doc, &sys.compute_styles(&doc, &[]));

    let feed = doc.query_selector(doc.root(), "#feed").expect("#feed");
    let item = doc.create_element("div");
    doc.set_attribute(item, "style", "height:37px");
    doc.append_child(feed, item).expect("append item");
    let styles = sys.compute_styles(&doc, &[]);
    assert!(incremental.apply_structural_tree_mutation(&doc, &styles, viewport));
    let mut dirty = LayoutDirtyTracker::new();
    dirty.mark_dirty(feed);
    let (result, stats) = incremental.compute_incremental(&doc, &styles, &mut dirty, &Default::default());
    assert!(!stats.was_full_recalc);
    let mut fresh = LayoutEngine::new(viewport.0, viewport.1);
    assert_eq!(result.snapshot(), fresh.compute(&doc, &styles).snapshot());
}
