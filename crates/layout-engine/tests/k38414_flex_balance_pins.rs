//! k38414（css-flexbox-2 §5.2/§6.1/§9.3/§9.7）flex-wrap: balance＋flex-line-count
//! 钉测：
//! - P1 核心平衡：100px 容器 4×25px → 2+2 划分（§9.7 SSE 最小）；
//! - P2 行数下限＋平局：flex-line-count: 2 强制 2 行，等 SSE 取 line 1 多项
//!   （§9.7 tie-break：[100,100][100] 非对称解）；
//! - P3 行数钳制：flex-line-count: 10000 → 钳至 item 数（§9.3）；
//! - P4 nowrap balance：§5.2 nowrap＝单行，balance 不消费（converter 离场门）；
//! - P5 非 balance 容器 flex-line-count 无行数效应（§6.1 仅 balance 消费）；
//! - P6 balance-005 语义锚：gap 10 十项 [20×4,100,20×3,10,70] → [2,2,1,3,2]
//!   划分（行尺寸含 gap 物理行宽——ref 像素已证，item-sum-only 解为异形）；
//! - P7 列向：flex-line-count: 2 列平衡（definite 主轴）。
//!
//! 根域：WPT css-flexbox/balance 29F（k38413-reftest-final 基线）；kill-switch
//! 负证见同目录 `k38414_flex_balance_pins_kill_switch.rs`。

use zero_layout_engine::{LayoutEngine, LayoutResult};

fn layout(inner: &str) -> (LayoutResult, zero_dom::Document) {
    let html = format!(r#"<html><body style="margin:0">{}</body>"#, inner);
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result: LayoutResult = engine.compute(&doc, &styles);
    (result, doc)
}

fn find_box<'a>(r: &'a LayoutResult, doc: &zero_dom::Document, id: &str) -> &'a zero_layout_engine::types::LayoutBox {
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
    walk(&r.root, id, doc).unwrap_or_else(|| panic!("#{id} 在树"))
}

fn assert_xywh(r: &LayoutResult, doc: &zero_dom::Document, id: &str, x: f32, y: f32, w: f32, h: f32) {
    let b = find_box(r, doc, id);
    assert!(
        (b.x - x).abs() <= 0.5 && (b.y - y).abs() <= 0.5 && (b.width - w).abs() <= 0.5 && (b.height - h).abs() <= 0.5,
        "#{id} 应 ({x},{y}) {w}×{h}，got ({},{}) {}×{}",
        b.x,
        b.y,
        b.width,
        b.height
    );
}

fn items(n: usize, w: u32, h: u32) -> String {
    (0..n)
        .map(|i| format!(r#"<div id="i{}" style="width:{w}px;height:{h}px"></div>"#, i + 1))
        .collect()
}

/// P1：§9.7 SSE 最小划分——100px 容器 gap 10，4×25px（贪心行数 2：130>100），
/// 平衡划分 [25,25][25,25]（行 y=0/35，容器高 60）。
#[test]
fn p1_balance_two_plus_two() {
    let (r, doc) = layout(&format!(
        r#"<div id="c" style="display:flex;flex-wrap:balance;width:100px;gap:10px">{}</div>"#,
        items(4, 25, 25)
    ));
    assert_xywh(&r, &doc, "c", 0.0, 0.0, 100.0, 60.0);
    assert_xywh(&r, &doc, "i1", 0.0, 0.0, 25.0, 25.0);
    assert_xywh(&r, &doc, "i3", 0.0, 35.0, 25.0, 25.0);
    assert_xywh(&r, &doc, "i4", 35.0, 35.0, 25.0, 25.0);
}

/// P2：flex-line-count: 2 行数下限＋§9.7 平局——300px 容器 3×100px，贪心 1 行，
/// N=2，等 SSE 双解取 line 1 多项 → [100,100][100]（修复前单行：i3 y=0）。
#[test]
fn p2_line_count_floor_and_start_bias() {
    let (r, doc) = layout(&format!(
        r#"<div id="c" style="display:flex;flex-wrap:balance;flex-line-count:2;width:300px">{}</div>"#,
        items(3, 100, 25)
    ));
    assert_xywh(&r, &doc, "c", 0.0, 0.0, 300.0, 50.0);
    assert_xywh(&r, &doc, "i2", 100.0, 0.0, 100.0, 25.0);
    assert_xywh(&r, &doc, "i3", 0.0, 25.0, 100.0, 25.0);
}

/// P3：§9.3 钳制——flex-line-count: 10000 → min(item 数)=3 行。
#[test]
fn p3_line_count_clamped_to_items() {
    let (r, doc) = layout(&format!(
        r#"<div id="c" style="display:flex;flex-wrap:balance;flex-line-count:10000;width:300px">{}</div>"#,
        items(3, 100, 25)
    ));
    assert_xywh(&r, &doc, "c", 0.0, 0.0, 300.0, 75.0);
    assert_xywh(&r, &doc, "i2", 0.0, 25.0, 100.0, 25.0);
    assert_xywh(&r, &doc, "i3", 0.0, 50.0, 100.0, 25.0);
}

/// P4：§5.2 nowrap balance——nowrap 分量为准，单行（converter 离场门：balance 不入
/// taffy；修复前 nowrap+shrink 假绿域）。
#[test]
fn p4_nowrap_balance_stays_single_line() {
    let (r, doc) = layout(&format!(
        r#"<div id="c" style="display:flex;flex-wrap:nowrap balance;width:100px">{}</div>"#,
        items(4, 25, 25)
    ));
    assert_xywh(&r, &doc, "c", 0.0, 0.0, 100.0, 25.0);
    assert_xywh(&r, &doc, "i4", 75.0, 0.0, 25.0, 25.0);
}

/// P5：§6.1 非 balance 容器 flex-line-count 无行数效应——wrap 贪心 1 行（300px 恰容
/// 3×100px）保持单行。
#[test]
fn p5_line_count_inert_without_balance() {
    let (r, doc) = layout(&format!(
        r#"<div id="c" style="display:flex;flex-wrap:wrap;flex-line-count:2;width:300px">{}</div>"#,
        items(3, 100, 25)
    ));
    assert_xywh(&r, &doc, "c", 0.0, 0.0, 300.0, 25.0);
    assert_xywh(&r, &doc, "i3", 200.0, 0.0, 100.0, 25.0);
}

/// P6：balance-005 语义锚——100px 容器 gap 10px 十项 [20,20,20,20,100,20,20,20,10,70]
/// → 划分 [2,2,1,3,2]（行尺寸 = Σitem＋行内 gap 物理行宽；ref 像素证），行 y =
/// 0/35/70/105/140，容器高 5×25＋4×10=165。
#[test]
fn p6_gap_physical_line_size_partition() {
    let widths = [20, 20, 20, 20, 100, 20, 20, 20, 10, 70];
    let html: String = widths
        .iter()
        .enumerate()
        .map(|(i, w)| format!(r#"<div id="i{}" style="width:{w}px;height:25px"></div>"#, i + 1))
        .collect();
    let (r, doc) = layout(&format!(
        r#"<div id="c" style="display:flex;flex-wrap:balance;width:100px;gap:10px">{html}</div>"#
    ));
    assert_xywh(&r, &doc, "c", 0.0, 0.0, 100.0, 165.0);
    assert_xywh(&r, &doc, "i2", 30.0, 0.0, 20.0, 25.0);
    assert_xywh(&r, &doc, "i3", 0.0, 35.0, 20.0, 25.0);
    assert_xywh(&r, &doc, "i5", 0.0, 70.0, 100.0, 25.0);
    assert_xywh(&r, &doc, "i8", 60.0, 105.0, 20.0, 25.0);
    assert_xywh(&r, &doc, "i9", 0.0, 140.0, 10.0, 25.0);
    assert_xywh(&r, &doc, "i10", 20.0, 140.0, 70.0, 25.0);
}

/// P7：列向 flex-line-count: 2——200px 高 definite 主轴，4 项 50px 贪心 1 列，
/// N=2 平衡 → 双列各 2 项（i3 过列 x=50）。
#[test]
fn p7_column_direction_balance() {
    let (r, doc) = layout(&format!(
        r#"<div id="c" style="display:flex;flex-direction:column;flex-wrap:balance;flex-line-count:2;width:100px;height:200px">{}</div>"#,
        items(4, 50, 50)
    ));
    assert_xywh(&r, &doc, "i2", 0.0, 50.0, 50.0, 50.0);
    assert_xywh(&r, &doc, "i3", 50.0, 0.0, 50.0, 50.0);
    assert_xywh(&r, &doc, "i4", 50.0, 50.0, 50.0, 50.0);
}

/// P8（balance-line-count-intrinsic-001 语义）：行容器 max-content 主尺寸 =
/// flex-line-count 平衡划分后最大线宽——inline-flex 3×40px gap 20，N=2 →
/// [40,40][40] → 容器 max-content = 40+20+40 = 100（修复前单行 160）。
#[test]
fn p8_row_max_content_balanced() {
    let (r, doc) = layout(
        r#"<p style="margin:0"><div id="c" style="display:inline-flex;flex-wrap:balance;flex-line-count:2;gap:20px;height:100px"><div id="i1" style="width:40px;height:40px"></div><div id="i2" style="width:40px;height:40px"></div><div id="i3" style="width:40px;height:40px"></div></div></p>"#,
    );
    assert_xywh(&r, &doc, "c", 0.0, 0.0, 100.0, 100.0);
    assert_xywh(&r, &doc, "i3", 0.0, 60.0, 40.0, 40.0);
}

/// P9（balance-line-count-intrinsic-007 语义）：列容器 max-content cross 尺寸 =
/// 按主轴（高）平衡划分后 Σ(每列最大 cross)＋cross gap——3 项 40 宽、高 [80,40,40]
/// gap 20，N=2 → 划分 [80][40,40]（SSE 0）→ cross = 40+20+40 = 100（修复前单列 40）。
#[test]
fn p9_column_max_content_balanced() {
    let (r, doc) = layout(
        r#"<p style="margin:0"><div id="c" style="display:inline-flex;flex-direction:column;flex-wrap:balance;flex-line-count:2;gap:20px"><div id="i1" style="width:40px;height:80px"></div><div id="i2" style="width:40px;height:40px"></div><div id="i3" style="width:40px;height:40px"></div></div></p>"#,
    );
    assert_xywh(&r, &doc, "c", 0.0, 0.0, 100.0, 100.0);
    assert_xywh(&r, &doc, "i2", 60.0, 0.0, 40.0, 40.0);
    assert_xywh(&r, &doc, "i3", 60.0, 60.0, 40.0, 40.0);
}
