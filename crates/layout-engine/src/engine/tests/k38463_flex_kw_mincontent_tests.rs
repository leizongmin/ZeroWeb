//! K38463（[css-flexbox-1 §9.9.1](https://drafts.csswg.org/css-flexbox-1/#intrinsic-main-sizes)
//! × [§9.9.2](https://drafts.csswg.org/css-flexbox-1/#intrinsic-cross-sizes)
//! × [css-sizing-3 §5.2](https://drafts.csswg.org/css-sizing-3/#min-content)）：
//! flex 容器 min-content 关键字测量分派钉测——三臂消费面：
//! 1. sizing walk 宽轴 `min_intrinsic`（min/max-width:min-content 关键字目标）：旧 gate
//!    `(is_block || is_inline_block)` 不含 flex → kw floor/cap 退化 max-content 近似
//!    （flex-container-min-content-002 `.flex.min` row floor 测成 180 应 80、column
//!    测成 95 应 45；`.flex.max` max-width:min-content cap 同病）。
//! 2. shrink-to-fit 臂（float_positioning `shrink_inline_blocks_to_content` k201
//!    width:min-content 分支）：inline-flex 被 `block_min_content_width` 通用走查
//!    打回（`.flex` row nowrap 2-item 测成 45 应 80——通用走查漏 §9.9.1.1-9.9.1.3
//!    fraction/wrap 机制，taffy 已按 sizing walk 正确布局 80）。
//! 3. 块轴 height 关键字臂（`apply_block_axis_content_sizing` row 容器分派）：
//!    postprocess R4012「子 max bottom」口径对 row 容器循环失效——align-items:stretch
//!    把 item 拉到未钳容器内容高（.flex.max row 实测 item h=200=容器 ch），
//!    max-height:min-content cap 永不触发（210 应 70/130）；column 向不拉伸，
//!    R4012 已正确（census 直证），本臂只接管 row 方向。
//!
//! chromium oracle＝flex-container-min-content-002.tentative.html：容器/item 5px
//! border，item font 25px/1 两词文本（窄语境折两行）——row nowrap min-content 宽
//! = 2×35+10 = 80 高 70；row wrap min = 最大 item 贡献 35+10 = 45（wrap 早退）；
//! column min = widest item 35+10 = 45。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use std::collections::HashMap;
use zero_dom::NodeId;
use zero_style_system::StyleSystem;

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

fn compute(css: &str, html: &str, target_id: &str) -> (f32, f32) {
    let doc = zero_dom::parse_html(html);
    let stylesheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let target = doc.get_element_by_id(target_id).expect("target element");
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute_with_img_sizes(&doc, &styles, HashMap::new(), HashMap::new());
    find_box(&result.root, target).expect("target box found")
}

const BOX_ITEM_CSS: &str = "#box { display: inline-flex; vertical-align: top; border: 5px solid magenta; } #box > div { font: 25px/1 Ahem; border: 5px solid cyan; }";

/// 开关串行闸：宽轴臂（env_cache 线程局部快照）与块轴臂同读
/// `ZW_FLEX_KW_MINCONTENT`，std::env 是进程级共享——kill-switch 测试写值期间
/// 其余并行用例会读瞬态 0。委托 k38461 文件的单例锁（各文件 static 会分裂成
/// 多锁，实测邻文件用例被 kill-switch 窗口污染，k38462 同形委托）。
fn env_guard() -> std::sync::MutexGuard<'static, ()> {
    super::k38461_flex_item_stretch_cross_cb_tests::env_guard()
}

/// inline-flex `width:min-content` row nowrap 2-item（shrink 臂分派钉）：
/// 应 80×70（通用走查 max(子 min-content)+frame = 45 伪迹）。
#[test]
fn k38463_inline_flex_width_mincontent_shrink_dispatch() {
    let _env = env_guard();
    let css = format!("{BOX_ITEM_CSS} #box {{ width: min-content; height: min-content; }}");
    let html = r#"<html><body style="margin:0"><div id="box" style="flex-flow: row nowrap"><div style="width: auto">X X</div><div style="width: auto">X X</div></div></body></html>"#;
    let (w, h) = compute(&css, html, "box");
    assert!(
        (w - 80.0).abs() < 1.0,
        "k38463: inline-flex width:min-content 应分派 flex 测量 80，got {w}"
    );
    assert!(
        (h - 70.0).abs() < 1.0,
        "k38463: 高应 70（item 两行 60+border 10），got {h}"
    );
}

/// `width:0 + min-width:min-content` row nowrap（sizing walk floor 分派钉）：
/// 应 floor 到 80（max-content 近似伪迹 180）。
#[test]
fn k38463_flex_min_width_kw_floor_true_mincontent() {
    let _env = env_guard();
    let css = format!("{BOX_ITEM_CSS} #box {{ width: 0; min-width: min-content; height: min-content; }}");
    let html = r#"<html><body style="margin:0"><div id="box" style="flex-flow: row nowrap"><div style="width: auto">X X</div><div style="width: auto">X X</div></div></body></html>"#;
    let (w, _h) = compute(&css, html, "box");
    assert!(
        (w - 80.0).abs() < 1.0,
        "k38463: min-width:min-content floor 应真 min-content 80，got {w}"
    );
}

/// `width:200px + max-width:min-content` row nowrap（cap 臂分派钉）：
/// 应 cap 到 80（max-content 近似伪迹 180）。
#[test]
fn k38463_flex_max_width_kw_cap_true_mincontent() {
    let _env = env_guard();
    let css = format!("{BOX_ITEM_CSS} #box {{ width: 200px; max-width: min-content; height: min-content; }}");
    let html = r#"<html><body style="margin:0"><div id="box" style="flex-flow: row nowrap"><div style="width: auto">X X</div><div style="width: auto">X X</div></div></body></html>"#;
    let (w, _h) = compute(&css, html, "box");
    assert!(
        (w - 80.0).abs() < 1.0,
        "k38463: max-width:min-content cap 应真 min-content 80，got {w}"
    );
}

/// column nowrap `min-width:min-content`：应 widest item 35+10 = 45（列分派钉，
/// max-content 近似伪迹 95）。
#[test]
fn k38463_flex_column_min_width_kw_floor() {
    let _env = env_guard();
    let css = format!("{BOX_ITEM_CSS} #box {{ width: 0; min-width: min-content; height: min-content; }}");
    let html = r#"<html><body style="margin:0"><div id="box" style="flex-flow: column nowrap"><div style="width: auto">X X</div><div style="width: auto">X X</div></div></body></html>"#;
    let (w, _h) = compute(&css, html, "box");
    assert!(
        (w - 45.0).abs() < 1.0,
        "k38463: column min-width:min-content 应 widest item 45，got {w}"
    );
}

/// row wrap `min-width:min-content`：应最大 item 贡献 35+10 = 45（§9.9.1.1 wrap
/// 早退钉，max-content Σ 伪迹 180）。
#[test]
fn k38463_flex_row_wrap_min_width_kw_floor() {
    let _env = env_guard();
    let css = format!("{BOX_ITEM_CSS} #box {{ width: 0; min-width: min-content; height: min-content; }}");
    let html = r#"<html><body style="margin:0"><div id="box" style="flex-flow: row wrap"><div style="width: auto">X X</div><div style="width: auto">X X</div></div></body></html>"#;
    let (w, _h) = compute(&css, html, "box");
    assert!(
        (w - 45.0).abs() < 1.0,
        "k38463: row wrap min-width:min-content 应最大 item 贡献 45，got {w}"
    );
}

/// `max-height:min-content` row nowrap 2-item cap（块轴臂主钉，.flex.max 形）：
/// 应 80×70——R4012 子 max bottom 口径被 stretch 循环污染（item h=200=未钳容器
/// ch），本臂按 §9.9.2 未拉伸假想交叉测 cap 60+10=70（旧 210）。
#[test]
fn k38463_flex_max_height_kw_cap_row_nowrap() {
    let _env = env_guard();
    let css = format!(
        "{BOX_ITEM_CSS} #box {{ width: 200px; height: 200px; max-width: min-content; max-height: min-content; }}"
    );
    let html = r#"<html><body style="margin:0"><div id="box" style="flex-flow: row nowrap"><div style="width: auto">X X</div><div style="width: auto">X X</div></div></body></html>"#;
    let (w, h) = compute(&css, html, "box");
    assert!(
        (w - 80.0).abs() < 1.0 && (h - 70.0).abs() < 1.0,
        "k38463: row nowrap max-height:min-content cap 应 80×70，got {w}×{h}"
    );
}

/// `max-height:min-content` row wrap 2-item cap：应 45×130（两线各 60 Σ 120+10，
/// 旧 210）。
#[test]
fn k38463_flex_max_height_kw_cap_row_wrap() {
    let _env = env_guard();
    let css = format!(
        "{BOX_ITEM_CSS} #box {{ width: 200px; height: 200px; max-width: min-content; max-height: min-content; }}"
    );
    let html = r#"<html><body style="margin:0"><div id="box" style="flex-flow: row wrap"><div style="width: auto">X X</div><div style="width: auto">X X</div></div></body></html>"#;
    let (w, h) = compute(&css, html, "box");
    assert!(
        (w - 45.0).abs() < 1.0 && (h - 130.0).abs() < 1.0,
        "k38463: row wrap max-height:min-content cap 应 45×130，got {w}×{h}"
    );
}

/// `height:0 + min-height:min-content` row nowrap floor（.flex.min 形，块轴臂
/// min 侧钉）：应 80×70（旧链 R4012 postprocess floor 同值，本臂前置同解）。
#[test]
fn k38463_flex_min_height_kw_floor_row_nowrap() {
    let _env = env_guard();
    let css =
        format!("{BOX_ITEM_CSS} #box {{ width: 0; min-width: min-content; height: 0; min-height: min-content; }}");
    let html = r#"<html><body style="margin:0"><div id="box" style="flex-flow: row nowrap"><div style="width: auto">X X</div><div style="width: auto">X X</div></div></body></html>"#;
    let (w, h) = compute(&css, html, "box");
    assert!(
        (w - 80.0).abs() < 1.0 && (h - 70.0).abs() < 1.0,
        "k38463: row nowrap min-height:min-content floor 应 80×70，got {w}×{h}"
    );
}

/// column 向 `max-height:min-content` cap：R4012 既有链已正确（item 主轴竖排不
/// 拉伸），本臂不接管——防回归钉（旧 210？否：column 向 R4012 cap 一直生效）。
#[test]
fn k38463_flex_max_height_kw_cap_column_r4012_baseline() {
    let _env = env_guard();
    let css = format!(
        "{BOX_ITEM_CSS} #box {{ width: 200px; height: 200px; max-width: min-content; max-height: min-content; }}"
    );
    let html = r#"<html><body style="margin:0"><div id="box" style="flex-flow: column nowrap"><div style="width: auto">X X</div><div style="width: auto">X X</div></div></body></html>"#;
    let (w, h) = compute(&css, html, "box");
    assert!(
        (w - 45.0).abs() < 1.0 && (h - 130.0).abs() < 1.0,
        "k38463: column max-height:min-content 应维持 R4012 链 45×130，got {w}×{h}"
    );
}

/// kill-switch `ZW_FLEX_KW_MINCONTENT=0`：三臂（宽轴 sizing walk / shrink 分派 /
/// 块轴 height 臂）整体旁路，row .flex.max 回落未钳高 210。
/// env_cache 是线程局部一次性快照——在**新线程**内设值并计算，避免读污染本测试
/// 进程内其他线程已缓存的开关态；进程级 env 写入靠全文件用例共持 [`env_guard`] 串行。
#[test]
fn k38463_kill_switch_restores_uncapped_height() {
    let _env = env_guard();
    let handle = std::thread::spawn(|| {
        // SAFETY: 锁内同步设置/读取；专用线程，无并发读者。
        unsafe {
            std::env::set_var("ZW_FLEX_KW_MINCONTENT", "0");
        }
        let css = format!(
            "{BOX_ITEM_CSS} #box {{ width: 200px; height: 200px; max-width: min-content; max-height: min-content; }}"
        );
        let html = r#"<html><body style="margin:0"><div id="box" style="flex-flow: row nowrap"><div style="width: auto">X X</div><div style="width: auto">X X</div></div></body></html>"#;
        let dims = compute(&css, html, "box");
        unsafe {
            std::env::remove_var("ZW_FLEX_KW_MINCONTENT");
        }
        dims
    });
    let (w, h) = handle.join().expect("kill-switch thread");
    assert!(
        (w - 180.0).abs() < 1.0 && (h - 210.0).abs() < 1.0,
        "k38463: kill-switch 下应回落 max-content 近似宽 180＋未钳高 210，got {w}×{h}"
    );
}
