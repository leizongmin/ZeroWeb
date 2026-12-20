//! 刀 k236：abspos AR 传递宽 frame 双计修真值钉（css-sizing-4 §5.2 transferred
//! size）。R5951 契约修正——`aspect_ratio_transferred_width` 改返 content-scale，
//! 调用方恰加一次水平 frame；R4987 臂①/臂③ floor（border-box）换算 content
//! 口径再比较。abspos-aspect-ratio-border.html 六案 got = expected + 2×frame
//!（t1 +600/t3 +320/t4 +200/t5 +80；t6 frame=0 免疫）全谱归位。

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

/// 断言 id 盒 offset 尺寸（border-box 口径，对齐 WPT 页 offsetWidth/offsetHeight）。
fn assert_dims(doc: &zero_dom::Document, root: &LayoutBox, id: &str, w: f32, h: f32, ctx: &str) {
    let b = find_id(doc, root, id).unwrap_or_else(|| panic!("{ctx}: box #{id}"));
    assert!(
        (b.width - w).abs() < 0.5 && (b.height - h).abs() < 0.5,
        "{ctx}: #{id} expect {w}x{h}, got {}x{}",
        b.width,
        b.height
    );
}

/// t1 主形（WPT abspos-aspect-ratio-border.html case 1）：content-box＋border 150
/// ＋height:100px＋ratio 1/1 → 传递 content 100 + frame 300 = 400。旧径 floor
/// 双计 frame → 定宽 1000。
#[test]
fn r5951_ar_border_abspos_square() {
    let html = r#"<div style="position:relative;width:800px;height:600px"><div id="t" style="position:absolute;height:100px;aspect-ratio:1/1;border:150px solid"></div></div>"#;
    let (doc, root) = layout(html);
    assert_dims(&doc, &root, "t", 400.0, 400.0, "t1 border square");
}

/// t2 形（case 2）：padding 150 同 frame 300 形——传递 content 100 + 300 = 400。
#[test]
fn r5951_ar_padding_abspos_square() {
    let html = r#"<div style="position:relative;width:800px;height:600px"><div id="t" style="position:absolute;height:100px;aspect-ratio:1/1;padding:150px"></div></div>"#;
    let (doc, root) = layout(html);
    assert_dims(&doc, &root, "t", 400.0, 400.0, "t2 padding square");
}

/// t3 形（case 3）：border 50 + padding 30 ＝ frame 160，content 80 → 240。
#[test]
fn r5951_ar_border_padding_abspos_square() {
    let html = r#"<div style="position:relative;width:800px;height:600px"><div id="t" style="position:absolute;height:80px;aspect-ratio:1/1;border:50px solid;padding:30px"></div></div>"#;
    let (doc, root) = layout(html);
    assert_dims(&doc, &root, "t", 240.0, 240.0, "t3 border+padding square");
}

/// t4 形（case 4）：ratio 2/1＋border 50——传递 content 200 + 100 = 300×200。
#[test]
fn r5951_ar_ratio2_border_abspos() {
    let html = r#"<div style="position:relative;width:800px;height:600px"><div id="t" style="position:absolute;height:100px;aspect-ratio:2/1;border:50px solid"></div></div>"#;
    let (doc, root) = layout(html);
    assert_dims(&doc, &root, "t", 300.0, 200.0, "t4 ratio2 border");
}

/// t5 形（case 5）：box-sizing:border-box＋border 20——传递作用于 border box
///（100×100），content = 100 − 40 = 60，落盒 100×100。旧径 floor（bb 100 + frame
/// 40 双计）→ 定宽 180。
#[test]
fn r5951_ar_borderbox_abspos_square() {
    let html = r#"<div style="position:relative;width:800px;height:600px"><div id="t" style="position:absolute;height:100px;aspect-ratio:1/1;border:20px solid;box-sizing:border-box"></div></div>"#;
    let (doc, root) = layout(html);
    assert_dims(&doc, &root, "t", 100.0, 100.0, "t5 border-box square");
}

/// t6 形（case 6）：frame=0 免疫守卫——传递 100 恒等（新旧径同值）。
#[test]
fn r5951_ar_no_frame_abspos_square() {
    let html = r#"<div style="position:relative;width:800px;height:600px"><div id="t" style="position:absolute;height:100px;aspect-ratio:1/1"></div></div>"#;
    let (doc, root) = layout(html);
    assert_dims(&doc, &root, "t", 100.0, 100.0, "t6 no-frame square");
}

/// 非(abspos)路径守卫：float 叶盒 AR 传递（R5042 intrinsic-size-003 同族，带
/// frame）经 block_intrinsic_width_ex 叶分支 + `inner + frame` 尾部——契约修正
/// 后恰一次 frame（400 而非双计 700）。
#[test]
fn r5951_ar_float_leaf_no_double_frame() {
    let html = r#"<div style="position:relative;width:800px;height:600px"><div id="t" style="float:left;height:100px;aspect-ratio:1/1;border:150px solid"></div></div>"#;
    let (doc, root) = layout(html);
    assert_dims(&doc, &root, "t", 400.0, 400.0, "float leaf transfer");
}

/// 013 形内容地板保留（automatic minimum 胜传递）：臂① floor 换算 content 口径
/// 后仍以内容宽胜出——#t border 5（frame_h 10）＋子 div width:200px → floor
/// content 200 > 传递 50 → 落盒 210（= 200 + 10，恰一次 frame；旧径单位错配
/// 220 = floor bb 210 + 10 双计）。
#[test]
fn r5951_ar_floor_content_wide_child() {
    let html = r#"<div style="position:relative;width:800px;height:600px"><div id="t" style="position:absolute;height:50px;aspect-ratio:1/1;border:5px solid"><div style="width:200px;height:10px"></div></div></div>"#;
    let (doc, root) = layout(html);
    assert_dims(&doc, &root, "t", 210.0, 60.0, "floor content wide child");
}
