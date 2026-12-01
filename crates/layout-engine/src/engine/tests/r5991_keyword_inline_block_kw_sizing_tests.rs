//! k201（css-sizing-3 §5.1 min-content used 值 / §5.3 关键字 sizing）：inline-block
//! `width: min-content` / `width: max-content` / `min-width: min-content` 的真值 sizing。
//!
//! 缺陷机制（双面）：① walk 面——inline-block 不在 mincontent_block/测量分支 admission
//! 内，converter 把 `width: min-content` 折算 length(0.0)（无 CB 可析），taffy 叶
//! known=0 塌 frame；② 回写面——`shrink_inline_blocks_to_content` R4389 臂对全部
//! content 关键字盒按 max-content 近似（box_content_max_width）双向回写，把 walk/taffy
//! 已写入的真 min-content 打回近似值（驱动页 30/70/110 → 70/150/230）。
//!
//! 修复：① sizing walk admission 扩 inline-block（排除 flex/grid item 与 replaced），
//! 真值经 taffy known_dimensions 传导；② 回写臂对 `width: min-content` 盒换
//! intrinsic_sizing::block_min_content_width 真测量（border-box 口径，测得 ≤0 退化旧
//! 近似——空内容语义由 R4033/R4406 carve-out 管界），max-content 保持近似路径。
//!
//! 驱动案：corpus css-sizing keyword-sizes-on-inline-block（width:min-content 三案
//! exp 30/70/110＝min-content+frame；修复后 solo 23F→2F）。锚全用定宽原子子 +
//! 可断空白，min-content＝最长不可断片＝定宽，字体无关。
//!
//! 谱系：R4389（IB 收缩回写 max-content 近似）、R4149/R4151（宽轴关键字约束）、
//! R5507/R5508（min/max-width 裸 fit-content 公式域，block 域）、R5036
//!（fit-content(L)/min-content 测量口径）、R5178（IB 本径不经 taffy min_size）、
//! R4033/R4406（空 IB frame 塌 carve-out）。本钉收 width/min-width 内容关键字 ×
//! inline-block 域（walk 真值 + 回写真测量 + taffy 地板）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_dom::NodeId;

fn find_box(root: &LayoutBox, node_id: NodeId) -> Option<f32> {
    let mut stack = vec![root];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(node_id) {
            return Some(b.width);
        }
        stack.extend(b.children.iter());
    }
    None
}

fn layout(html: &str) -> (zero_dom::Document, crate::engine::LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    (doc, result)
}

/// 30px 原子子 + 可断空白 + 50px 原子子：min-content＝50（最长不可断片），
/// max-content＝30+空白+50（空白宽字体相关，只作不等式锚）。
const TWO_SPANS: &str =
    "<span style=\"display:inline-block; width:30px\"></span> <span style=\"display:inline-block; width:50px\"></span>";

/// 主判例（驱动页 width:min-content 同构，frame=0）：IB `width:min-content` used
/// 值＝真 min-content 50（修复前 R4389 写 max-content 近似 ≈85，converter 直折
/// 0 路径则塌更小）。
#[test]
fn r5991_min_content_used_value_exact() {
    let html = format!(
        r#"<html><body style="margin:0"><div style="display:inline-block; width:min-content">{TWO_SPANS}</div></body></html>"#
    );
    let (doc, result) = layout(&html);
    let ibs = doc.get_elements_by_tag_name("div");
    let id = *ibs.first().expect("inline-block div");
    let w = find_box(&result.root, id).expect("inline-block box");
    assert!(
        (w - 50.0).abs() < 0.5,
        "k201: width:min-content 的 inline-block used 值应＝真 min-content 50，实际 {w}"
    );
}

/// frame 变体（驱动页 exp70 同构：50 内容 + border 3×2 + padding 2×2＝frame 10）：
/// border-box used＝60。min-content 测量为 border-box 口径（min_w−frame 后回加）。
#[test]
fn r5991_min_content_frame_border_box_exact() {
    let html = format!(
        r#"<html><body style="margin:0"><div style="display:inline-block; width:min-content; border:3px solid; padding:2px">{TWO_SPANS}</div></body></html>"#
    );
    let (doc, result) = layout(&html);
    let ibs = doc.get_elements_by_tag_name("div");
    let id = *ibs.first().expect("inline-block div");
    let w = find_box(&result.root, id).expect("inline-block box");
    assert!(
        (w - 60.0).abs() < 0.5,
        "k201: width:min-content + frame 10 的 border-box used 值应＝60，实际 {w}"
    );
}

/// max-content 保持不变式：同内容 `width:max-content` 孪生盒必须严格大于
/// min-content 孪生盒（空白可断 ⇒ max > min；R4389 近似路径保留，不回归为塌缩）。
#[test]
fn r5991_max_content_strictly_above_min_twin() {
    let html = format!(
        r#"<html><body style="margin:0"><div>
<div style="display:inline-block; width:min-content">{TWO_SPANS}</div>
<div style="display:inline-block; width:max-content">{TWO_SPANS}</div>
</div></body></html>"#
    );
    let (doc, result) = layout(&html);
    let ibs = doc.get_elements_by_tag_name("div");
    assert!(ibs.len() >= 3, "应有 wrapper＋两个 inline-block");
    let w_min = find_box(&result.root, ibs[1]).expect("min twin");
    let w_max = find_box(&result.root, ibs[2]).expect("max twin");
    assert!((w_min - 50.0).abs() < 0.5, "min 孪生应＝50，实际 {w_min}");
    assert!(
        w_max > w_min + 1.0,
        "max 孪生应严格大于 min 孪生（可断空白 ⇒ max-content 更宽）：min={w_min} max={w_max}"
    );
}

/// wave-1 taffy 地板：`width:0px + min-width:min-content` 的 inline-block——min
/// 关键字经约束槽传导为 taffy min_size 地板，50 胜过声明宽 0（修复前 min 关键字
/// 不进 IB admission，地板整体丢失）。
#[test]
fn r5991_min_width_keyword_floor_via_taffy() {
    let html = format!(
        r#"<html><body style="margin:0"><div style="display:inline-block; width:0px; min-width:min-content">{TWO_SPANS}</div></body></html>"#
    );
    let (doc, result) = layout(&html);
    let ibs = doc.get_elements_by_tag_name("div");
    let id = *ibs.first().expect("inline-block div");
    let w = find_box(&result.root, id).expect("inline-block box");
    assert!(
        (w - 50.0).abs() < 0.5,
        "k201: min-width:min-content 应经 taffy 地板胜过 width:0px，used＝50，实际 {w}"
    );
}

/// 无 available-space cap 不变式（css-sizing-3 §5.1：min-content used 值忽略可用
/// 空间）：窄 wrapper 40px 内 `width:min-content` 单 60px 原子子（min＝max＝60），
/// used 应 60 溢出 wrapper，不被塌到 0 或 cap 到 40。
#[test]
fn r5991_min_content_ignores_available_space() {
    let html = r#"<html><body style="margin:0"><div style="width:40px">
<div style="display:inline-block; width:min-content"><span style="display:inline-block; width:60px"></span></div>
</div></body></html>"#;
    let (doc, result) = layout(html);
    let ibs = doc.get_elements_by_tag_name("div");
    let id = ibs[1];
    let w = find_box(&result.root, id).expect("inline-block box");
    assert!(
        (w - 60.0).abs() < 0.5,
        "k201: min-content used 值应忽略可用空间＝60（不得塌 0 或 cap 40），实际 {w}"
    );
}
