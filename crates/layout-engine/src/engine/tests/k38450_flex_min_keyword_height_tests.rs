//! K38450（[css-sizing-4 §5](https://drafts.csswg.org/css-sizing-4/#intrinsic-sizing) +
//! [css-flexbox §4.5](https://drafts.csswg.org/css-flexbox/#min-size-auto)）：块轴 min 侧
//! `min-height: min-content / max-content` 的 taffy 槽映射钉测。converter 旧塌缩
//! `MinContent|MaxContent → length(0)` 由块布局两趟固有宽度测量只在**宽度轴**补偿，
//! height 轴无对应提升臂——嵌套 column flex 容器（`flex-basis:0` item）显式 keyword
//! 地板塌 0，外层不随内容生长。修复＝块轴 keyword 映射 auto()（flex/grid item 与
//! auto 同槽走 taffy 自动最小机制；kill-switch `ZW_MIN_H_KEYWORD_CONTENT=0`）。
//!
//! 驱动案 `css/css-flexbox/flex-minimum-height-flex-items-031`：census 基线
//! 4492P/453F → WIP 4540P/405F，该页全族 48F→0F（mh=auto 24P 基线即过），
//! P→F 0（2026-12-27）。chromium oracle＝inner 内容高 100（2×50px 子）+4 border。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use std::collections::HashMap;
use zero_dom::NodeId;
use zero_style_system::StyleSystem;

/// 在布局树中查找指定 DOM NodeId 的盒尺寸 (width, height)。
fn find_box(root: &LayoutBox, node_id: NodeId) -> Option<(f32, f32)> {
    let mut stack = vec![root];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(node_id) {
            return Some((b.width, b.height));
        }
        stack.extend(b.children.iter());
    }
    None
}

/// 驱动结构：outer inline-flex column（1px border）→ inner flex column
///（`flex-basis:0 + min-height:<keyword>`，2px border）→ 两个 50px 定高子。
fn nested_column_flex_html(min_height_keyword: &str) -> String {
    format!(
        r#"<html><body style="margin:0">
<div id="outer" style="display:inline-flex; flex-direction:column; border:1px solid black;">
  <div id="inner" style="display:flex; flex-direction:column; flex-basis:0px; min-height:{kw}; border:2px solid cyan;">
    <div style="height:50px;"></div>
    <div style="height:50px;"></div>
  </div>
</div>
</body></html>"#,
        kw = min_height_keyword
    )
}

/// 嵌套 column flex：inner `flex-basis:0 + min-height:min-content` 应地板内在内容
/// 高 100（+4 border＝104 border-box；LayoutBox 高口径若不含 border 则 100，容差
/// 内同判）。旧塌缩臂 inner 高 ≈0（min floor 0 + flex base 0）。
#[test]
fn k38450_nested_flex_min_height_min_content_floors_at_content() {
    let html = nested_column_flex_html("min-content");
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let inner = doc.get_element_by_id("inner").expect("inner");
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute_with_img_sizes(&doc, &styles, HashMap::new(), HashMap::new());
    let (_w, h) = find_box(&result.root, inner).expect("inner box found");
    assert!(
        (h - 104.0).abs() < 8.0,
        "k38450: min-height:min-content 应地板内容 100（+4 border），got {h}"
    );
}

/// 同构 `min-height:max-content`：单行 column 容器 min-content＝max-content，
/// 期望同 104。旧塌缩臂同 ≈0。
#[test]
fn k38450_nested_flex_min_height_max_content_floors_at_content() {
    let html = nested_column_flex_html("max-content");
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let inner = doc.get_element_by_id("inner").expect("inner");
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute_with_img_sizes(&doc, &styles, HashMap::new(), HashMap::new());
    let (_w, h) = find_box(&result.root, inner).expect("inner box found");
    assert!(
        (h - 104.0).abs() < 8.0,
        "k38450: min-height:max-content 应地板内容 100（+4 border），got {h}"
    );
}
