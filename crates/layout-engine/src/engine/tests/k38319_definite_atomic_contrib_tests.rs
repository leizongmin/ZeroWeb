//! 刀 k383⑲：hoisted atomic item 定宽原子声明贡献钉（css-sizing-3 §5.2
//! intrinsic contribution + css-flexbox-1 §4.1 flex base size）。
//! driving: flex-align-baseline-flex-001 残 6F——row flex item（width auto）含
//! 定宽空 inline-block 子（span width:1em），measure 闭包契约只报纯内容宽
//!（R4008：MaxContent 不回填显式 width），apply_hoisted_atomic_item_main_size
//! 原子表测 0 → content_width=0 → Length(0) 毒化写回 taffy style → 后续
//! compute flex basis 走 definite 0 单行不断行。修法：定宽原子优先声明贡献
//!（box_sizing 换算 outer 口径），无声明宽原子维持 measure 回退。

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

/// 定宽空 inline-block 子贡献 = 声明尺寸：row wrap 容器 50px 下两项各 30px
/// 贡献折两行（修前两项 Length(0) 单行 y=0）。
#[test]
fn k38319_definite_inline_block_wraps() {
    let html = r#"<div style="display:flex;flex-wrap:wrap;width:50px">
      <div id="a"><span style="display:inline-block;width:30px;height:30px"></span></div>
      <div id="b"><span style="display:inline-block;width:30px;height:30px"></span></div>
    </div>"#;
    let (doc, root) = layout(html);
    let a = find_id(&doc, &root, "a").expect("item a");
    let b = find_id(&doc, &root, "b").expect("item b");
    assert!((a.width - 30.0).abs() < 0.5, "item a width 30 got {}", a.width);
    assert!((b.width - 30.0).abs() < 0.5, "item b width 30 got {}", b.width);
    assert!(b.y >= 29.0, "item b wraps to line 2 (y≈30) got y={}", b.y);
}

/// WPT flex-001 同形：width:1em 声明随自身 font-size 解析（20px→20 / 30px→30）。
#[test]
fn k38319_em_definite_contribution_resolves_font_size() {
    let html = r#"<div style="display:flex;width:100px">
      <div id="i" style="font-size:20px"><span style="display:inline-block;width:1em;height:1em"></span></div>
      <div id="j" style="font-size:30px"><span style="display:inline-block;width:1em;height:1em"></span></div>
    </div>"#;
    let (doc, root) = layout(html);
    let i = find_id(&doc, &root, "i").expect("item i");
    let j = find_id(&doc, &root, "j").expect("item j");
    assert!((i.width - 20.0).abs() < 0.5, "item i width 20 got {}", i.width);
    assert!((j.width - 30.0).abs() < 0.5, "item j width 30 got {}", j.width);
}

/// border-box 定宽原子：contribution = 声明 border-box 尺寸（frame 换算不外加）。
#[test]
fn k38319_border_box_definite_contribution() {
    let html = r#"<div style="display:flex;width:100px">
      <div id="k"><span style="display:inline-block;box-sizing:border-box;width:24px;height:10px;border:3px solid;padding:2px"></span></div>
    </div>"#;
    let (doc, root) = layout(html);
    let k = find_id(&doc, &root, "k").expect("item k");
    assert!(
        (k.width - 24.0).abs() < 0.5,
        "border-box span contribution 24 got {}",
        k.width
    );
}

/// 无声明宽原子维持 measure 回退（t-zchip 文本贡献家族回归守卫）：Ahem 20px
/// "XXX" 内容宽 60，与修前一致。
#[test]
fn k38319_auto_atom_measured_fallback() {
    let html = r#"<div style="display:inline-flex;width:200px">
      <div id="m"><span style="display:inline-block;font:20px/1 Ahem">XXX</span></div>
    </div>"#;
    let (doc, root) = layout(html);
    let m = find_id(&doc, &root, "m").expect("item m");
    assert!(
        (m.width - 60.0).abs() < 0.5,
        "Ahem XXX content contribution 60 got {}",
        m.width
    );
}
