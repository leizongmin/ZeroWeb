//! R5467 缺陷 2 主判例：反向正交域（父 htb → 子 vertical-rl）块级竖排子 auto 物理
//! 宽 = 自身 IFC Σ 列宽（CSS Writing Modes §7.1 orthogonal flows）。
//!
//! 病理（chrome headless oracle 三角定谳，2026-12-04）：正交交换帧对反向边无测量
//! 臂——11.11 viv 臂限定父 vertical、11.12 stf 臂只 fire 竖排父下的 htb 子，竖排 p
//! 物理宽停留 taffy 塌值 0。oracle 实测：单行 p w=20（行高 1.25×16）、三行 <br>
//! 分行 p w=60＝Σ 列宽模型；dx=0＝块流起始贴左无锚整。修复臂
//! `orthog_reverse_block_extent`（engine 步 12.0，compute_final 后）以自身 IFC
//! 重测补宽；宽度断言与 advance 源无关（= 行高 × 行数，单测 estimate 域同真值）。
//! kill-switch `ZW_ORTHO_REVERSE_EXTENT=0` 见同族 kill_switch bin。

use zero_layout_engine::LayoutEngine;
use zero_layout_engine::types::LayoutBox;

fn find_by_id<'a>(b: &'a LayoutBox, id: &str, doc: &zero_dom::Document) -> Option<&'a LayoutBox> {
    if b.node_id
        .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
    {
        return Some(b);
    }
    for c in &b.children {
        if let Some(f) = find_by_id(c, id, doc) {
            return Some(f);
        }
    }
    None
}

/// 单行竖排 p：物理宽 = 1 × 行高 = 20（oracle w=20 h=106.609；h 为 extent
/// advance 域不钉）。
#[test]
fn reverse_orthog_single_line_width_is_line_height() {
    let html = r#"<html><body style="font-size:16px;line-height:1.25;margin:0"><table id="t" style="border-spacing:0;padding:0;width:200px"><tr><td id="c" style="padding:0"><p id="p1" style="writing-mode:vertical-rl;margin:1em 0">Sentence&nbsp;before.</p></td></tr></table></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let p = find_by_id(&r.root, "p1", &doc).expect("竖排 p 在树");
    assert!(
        (p.width - 20.0).abs() < 0.5,
        "竖排 p 物理宽应 = 1 × 行高（1.25×16=20，oracle 同值），实得 {}",
        p.width
    );
    assert!(
        (p.content_width - 20.0).abs() < 0.5,
        "竖排 p 内容宽 = Σ 列宽 = 20，实得 {}",
        p.content_width
    );
    // 块流起始贴左（oracle dx=0）：盒 x 不随补宽移动。
    assert!(p.x.abs() < 0.5, "竖排 p 块流起始贴左（x 不锚整），实得 {}", p.x);
}

/// 三行 <br> 分行竖排 p：物理宽 = 3 × 行高 = 60（oracle w=60 h=41.312）。
#[test]
fn reverse_orthog_three_lines_width_is_line_height_sum() {
    let html = r#"<html><body style="font-size:16px;line-height:1.25;margin:0"><table id="t2" style="border-spacing:0;padding:0;width:200px"><tr><td id="c2" style="padding:0"><p id="p2" style="writing-mode:vertical-rl;margin:1em 0">One.<br>Two.<br>Three.</p></td></tr></table></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let p = find_by_id(&r.root, "p2", &doc).expect("三行竖排 p 在树");
    assert!(
        (p.width - 60.0).abs() < 0.5,
        "三行竖排 p 物理宽应 = 3 × 行高 = 60（oracle 同值），实得 {}",
        p.width
    );
}
