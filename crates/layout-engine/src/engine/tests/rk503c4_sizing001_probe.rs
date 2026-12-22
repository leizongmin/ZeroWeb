//! rk503c4 回归测试：grid abspos definite-placement 双臂自洽（css-grid-1 §9.2 +
//! css-grid-2 §10.2）——同 HTML 以 abspos（test 页形）与常规 item（ref 页形）两形
//! 布局，htb-ltr/htb-rtl 两变体四 item 盒逐项相等（reftest 两臂自洽契约；
//! positioned-grid-items-sizing-001 htb 两臂）。旧链两刀：
//! ① taffy align_tracks rtl 行线哨兵钉 origin——rtl 列物理翻转后首条迭代项 = 末线
//!    哨兵，轨道带右靠（justify-content free space 在带左）时哨兵应落带末缘
//!    （origin+free_space），旧值 origin 使 abspos definite 线经 columns[2l] 读到
//!    content 左缘（col2 区 [18..118] 应 [58..118]）；
//! ② R3905 rtl 流镜像覆盖 grid-area 静态位——grid 容器 definite placement 子静态位
//!    由 grid area 决定（§9.2/§10.2），§10.3.7 纯流右缘镜像不适用（col2 子 140 应 40）。
//! Chromium oracle（R-k503 探针法）两臂逐项相等；ZW fit-content 语义差（wrapped
//! longest-line 80 vs Chromium min(max-content, available) 100）两臂共享，不进契约。
//! 竖排四变体（vlr/vrl ± rtl）两臂经刀③（grid 容器 restack 排除）/刀④
//! （fix_abspos_cb_border 竖排门控）后自洽；对 Chromium 仍分歧（banding、区钳制、
//! 逻辑尺寸映射）两臂共享，FIXME 挂账不进契约。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_dom::NodeId;
use zero_style_system::StyleSystem;

fn find(root: &LayoutBox, id: NodeId) -> Option<LayoutBox> {
    let mut stack = vec![root.clone()];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(id) {
            return Some(b);
        }
        stack.extend(b.children.iter().cloned());
    }
    None
}

const GRID_BASE: &str = "display: grid; grid: 25px 50px / 100px 60px; margin: 1px 2px 3px 4px; \
padding: 6px 3px 9px 12px; border: solid; border-width: 8px 2px 4px 6px; font: 10px/1 Ahem; \
float: left; width: 200px; height: 100px;";

fn layout_items(abs: bool, grid_extra: &str) -> Vec<(f32, f32, f32, f32)> {
    let pos = if abs {
        "position: absolute; "
    } else {
        "justify-self: start; align-self: start; "
    };
    let c1 = format!(
        r#"<div id="c1" style="{pos}background-color: blue; grid-column: 1 / 2; grid-row: 1 / 2;">XXX XX X XX XXX</div>"#,
        pos = pos
    );
    let c2 = format!(
        r#"<div id="c2" style="{pos}background-color: lime; grid-column: 2 / 3; grid-row: 1 / 2;">XXX XX X XX XXX</div>"#,
        pos = pos
    );
    let c3 = format!(
        r#"<div id="c3" style="{pos}background-color: purple; grid-column: 1 / 2; grid-row: 2 / 3;">XXX XX X XX XXX</div>"#,
        pos = pos
    );
    let c4 = format!(
        r#"<div id="c4" style="{pos}background-color: orange; grid-column: 2 / 3; grid-row: 2 / 3;">XXX XX X XX XXX</div>"#,
        pos = pos
    );
    let html = format!(
        r#"<html><body style="margin:0"><div style="{grid_base} {grid_extra} {pos_attr}">{c1}{c2}{c3}{c4}</div></body></html>"#,
        grid_base = GRID_BASE,
        grid_extra = grid_extra,
        pos_attr = if abs { "position: relative;" } else { "" },
    );
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    ["c1", "c2", "c3", "c4"]
        .iter()
        .filter_map(|c| doc.get_element_by_id(c))
        .filter_map(|id| find(&result.root, id))
        .map(|b| (b.x, b.y, b.width, b.height))
        .collect()
}

/// 双臂逐项相等断言（content 相对系，±0.5）。
fn assert_arm_parity(grid_extra: &str, expected: &[(f32, f32, f32, f32)]) {
    let abs_arm = layout_items(true, grid_extra);
    let reg_arm = layout_items(false, grid_extra);
    assert_eq!(abs_arm.len(), 4, "abspos 臂应得 4 item 盒，实际 {abs_arm:?}");
    assert_eq!(reg_arm.len(), 4, "常规臂应得 4 item 盒，实际 {reg_arm:?}");
    for (i, ((ax, ay, aw, ah), (rx, ry, rw, rh))) in abs_arm.iter().zip(reg_arm.iter()).enumerate() {
        assert!(
            (ax - rx).abs() < 0.5 && (ay - ry).abs() < 0.5 && (aw - rw).abs() < 0.5 && (ah - rh).abs() < 0.5,
            "变体 [{grid_extra}] item{i} 两臂分歧：abspos ({ax},{ay},{aw},{ah}) vs 常规 ({rx},{ry},{rw},{rh})"
        );
    }
    for (i, ((ex, ey, ew, eh), (ax, ay, aw, ah))) in expected.iter().zip(abs_arm.iter()).enumerate() {
        assert!(
            (ex - ax).abs() < 0.5 && (ey - ay).abs() < 0.5 && (ew - aw).abs() < 0.5 && (eh - ah).abs() < 0.5,
            "变体 [{grid_extra}] item{i} 期望 ({ex},{ey},{ew},{eh})，实测 ({ax},{ay},{aw},{ah})"
        );
    }
}

/// htb-ltr：col1 区 [0..100] fit-content 80×20（3 行 20 高），col2 区 [100..160]
/// 60×30；行带 y 0/25。两臂同值（V1 基线域，改动前后恒绿守卫）。
#[test]
fn rk503c4_sizing001_htb_ltr_arm_parity() {
    assert_arm_parity(
        "",
        &[
            (0.0, 0.0, 80.0, 20.0),
            (100.0, 0.0, 60.0, 30.0),
            (0.0, 25.0, 80.0, 20.0),
            (100.0, 25.0, 60.0, 30.0),
        ],
    );
}

/// htb-rtl：列线镜像（col1 区物理 [120..200] 右带，col2 区 [40..100]），两臂逐项
/// 相等。预修复：abspos 臂 G/O 塌 (120,0,80,20)/B 同位（taffy 哨兵 origin + R3905
/// 流镜像双覆写）。
#[test]
fn rk503c4_sizing001_htb_rtl_arm_parity() {
    assert_arm_parity(
        "direction: rtl;",
        &[
            (120.0, 0.0, 80.0, 20.0),
            (40.0, 0.0, 60.0, 30.0),
            (120.0, 25.0, 80.0, 20.0),
            (40.0, 25.0, 60.0, 30.0),
        ],
    );
}

/// 竖排变体两臂奇偶断言（content 相对系，±0.5）：x/y/width 逐项钉值，height 仅断
/// 两臂相等——rtl 变体两臂高 1000000＝竖排+rtl 文本测量 NaN→钳制伪影（rk503c4b
/// 归因 (A) inline 测量独立簇挂账），不冻结钳制常数。
fn assert_vertical_arm_parity(grid_extra: &str, expected: &[(f32, f32, f32)]) {
    let abs_arm = layout_items(true, grid_extra);
    let reg_arm = layout_items(false, grid_extra);
    assert_eq!(abs_arm.len(), 4, "abspos 臂应得 4 item 盒，实际 {abs_arm:?}");
    assert_eq!(reg_arm.len(), 4, "常规臂应得 4 item 盒，实际 {reg_arm:?}");
    for (i, ((ax, ay, aw, ah), (rx, ry, rw, rh))) in abs_arm.iter().zip(reg_arm.iter()).enumerate() {
        assert!(
            (ax - rx).abs() < 0.5 && (ay - ry).abs() < 0.5 && (aw - rw).abs() < 0.5 && (ah - rh).abs() < 0.5,
            "变体 [{grid_extra}] item{i} 两臂分歧：abspos ({ax},{ay},{aw},{ah}) vs 常规 ({rx},{ry},{rw},{rh})"
        );
    }
    for (i, ((ex, ey, ew), (ax, ay, aw, _ah))) in expected.iter().zip(abs_arm.iter()).enumerate() {
        assert!(
            (ex - ax).abs() < 0.5 && (ey - ay).abs() < 0.5 && (ew - aw).abs() < 0.5,
            "变体 [{grid_extra}] item{i} 期望 ({ex},{ey},{ew})，实测 ({ax},{ay},{aw})"
        );
    }
}

/// 竖排两臂自洽基带（rk503c4b 刀③/刀④ 钉测；2026-12-23 勘验刀按 k38391
/// 27030d84a own-vertical grid 空间轴转置后实测刷新，双跑恒等）：四变体 item
/// x/y/width 两臂同值。当前共享 quirk 值（对 Chromium 分歧挂账）：inline 带
/// x 18/43＝物理水平 inset（border-left 6+padding-left 12，行带 +25），块带
/// y 14/114＝物理竖直 inset（border-top 8+padding-top 6）——旧带 x 14/39
/// （转置竖直 inset 直出）随转置 de-quirk 消失；width 10＝max-content 未按区
/// 钳（归因 (B)）。仅守两臂自洽（reftest 契约），Chromium 契约值不进断言。
#[test]
fn rk503c4_sizing001_vlr_ltr_arm_parity() {
    assert_vertical_arm_parity(
        "writing-mode: vertical-lr;",
        &[
            (18.0, 14.0, 10.0),
            (18.0, 114.0, 10.0),
            (43.0, 14.0, 10.0),
            (43.0, 114.0, 10.0),
        ],
    );
}

#[test]
fn rk503c4_sizing001_vlr_rtl_arm_parity() {
    assert_vertical_arm_parity(
        "writing-mode: vertical-lr; direction: rtl;",
        &[
            (18.0, 94.0, 10.0),
            (18.0, -16.0, 10.0),
            (43.0, 94.0, 10.0),
            (43.0, -16.0, 10.0),
        ],
    );
}

#[test]
fn rk503c4_sizing001_vrl_ltr_arm_parity() {
    assert_vertical_arm_parity(
        "writing-mode: vertical-rl;",
        &[
            (18.0, 14.0, 10.0),
            (18.0, 114.0, 10.0),
            (43.0, 14.0, 10.0),
            (43.0, 114.0, 10.0),
        ],
    );
}

#[test]
fn rk503c4_sizing001_vrl_rtl_arm_parity() {
    assert_vertical_arm_parity(
        "writing-mode: vertical-rl; direction: rtl;",
        &[
            (18.0, 14.0, 10.0),
            (18.0, -46.0, 10.0),
            (43.0, 14.0, 10.0),
            (43.0, -46.0, 10.0),
        ],
    );
}
