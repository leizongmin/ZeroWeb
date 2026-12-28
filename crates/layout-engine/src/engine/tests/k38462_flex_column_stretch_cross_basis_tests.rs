//! K38462（[css-flexbox-1 §9.2](https://drafts.csswg.org/css-flexbox-1/#algo-main-container)
//! base 依赖 cross 的列向镜像 × [§9.9.2](https://drafts.csswg.org/css-flexbox-1/#intrinsic-cross-sizes)）：
//! column/column-reverse **nowrap** definite-cross（＝宽）容器的 stretchy height:auto item，
//! 裸 intrinsic 关键字 flex-basis（content/min/max/fit-content）经 converter 塌 length(0)
//! （R181c）→ taffy 不测量、条目塌 0 高；R695 列向臂改写 taffy auto 基（taffy 首趟已把
//! % 宽后代解析到拉伸线宽，auto 基内容测量即正确），calc_size axis_h 让位臂同步跳槽。
//!
//! chromium oracle＝flex-basis-013.html column 面（容器 11-20）：50×50 容器 +
//! item(min-width/height:0，stretch-size 案另有 `width:stretch`) + canvas attr 5×5
//! （`display:block; width:100%`）→ canvas 宽 100%×50、高按 1:1 比传送 50 → item
//! 内容 50×50、flex base 50（旧链 keyword 族塌 50×0）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use std::collections::HashMap;
use zero_dom::NodeId;
use zero_style_system::StyleSystem;

fn find_box(root: &LayoutBox, node_id: NodeId) -> Option<(f32, f32)> {
    let mut stack: Vec<&LayoutBox> = vec![root];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(node_id) {
            return Some((b.width, b.height));
        }
        for c in &b.children {
            stack.push(c);
        }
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

fn column_case(basis: &str, stretch: &str) -> (f32, f32) {
    let css = ".container { display: inline-flex; width: 50px; height: 50px; flex-direction: column; } .container canvas { display: block; width: 100%; } .stretch-size { width: stretch; }";
    let html = format!(
        r#"<html><body style="margin:0"><div class="container"><div id="item" class="item {}" style="flex-basis: {}; min-width:0;min-height:0"><canvas width="5" height="5"></canvas></div></div></body></html>"#,
        stretch, basis
    );
    compute(css, &html, "item")
}

/// 开关串行闸：同 k38461 钉测——R695 臂（env_cache 线程局部快照）与 calc_size
/// 让位臂（裸 `std::env::var`）都读 `ZW_FLEX_ITEM_STRETCH_CROSS_CB`，进程级
/// env 写入期其余并行用例会读瞬态值。委托 k38461 文件的单例锁（两文件用例
/// 全局串行；文件各自 static 会分裂成两锁，实测邻文件用例被污染）。
fn env_guard() -> std::sync::MutexGuard<'static, ()> {
    super::k38461_flex_item_stretch_cross_cb_tests::env_guard()
}

/// column + `flex-basis: auto`（容器 11/16 形）：taffy 原生 % 宽解析＋比传送——
/// 引擎树本就绿（页读 5＝桥读数伪影非引擎红），钉守防回归。
#[test]
fn k38462_column_auto_basis_resolves_through_stretched_cross() {
    let _env = env_guard();
    for stretch in ["", "stretch-size"] {
        let (w, h) = column_case("auto", stretch);
        assert!(
            (w - 50.0).abs() < 1.0 && (h - 50.0).abs() < 1.0,
            "k38462: column auto 基（{stretch}）应 50×50，got {w}×{h}"
        );
    }
}

/// column + `flex-basis: min-content`（容器 13/18 形）：R695 列向臂改写 auto 基
/// ＋calc_size axis_h 让位 → base 经拉伸 cross 传导 50。
#[test]
fn k38462_column_min_content_basis_uses_stretched_cross() {
    let _env = env_guard();
    for stretch in ["", "stretch-size"] {
        let (w, h) = column_case("min-content", stretch);
        assert!(
            (w - 50.0).abs() < 1.0 && (h - 50.0).abs() < 1.0,
            "k38462: column min-content 基（{stretch}）应 50×50，got {w}×{h}"
        );
    }
}

/// column + 其余 intrinsic 关键字 basis（容器 12/14/15/17/19/20 同族）。
#[test]
fn k38462_column_keyword_basis_family_uses_stretched_cross() {
    let _env = env_guard();
    for basis in ["content", "max-content", "fit-content"] {
        let (w, h) = column_case(basis, "");
        assert!(
            (w - 50.0).abs() < 1.0 && (h - 50.0).abs() < 1.0,
            "k38462: column {basis} 基应 50×50，got {w}×{h}"
        );
    }
}

/// kill-switch `ZW_FLEX_ITEM_STRETCH_CROSS_CB=0`：R695 列向臂与 calc_size axis_h
/// 让位臂整体旁路，回落 converter 塌 0 链（条目塌 0 高）。
/// env_cache 线程局部一次性快照——新线程内设值并计算；进程级 env 写入由共持
/// [`env_guard`] 串行。
#[test]
fn k38462_kill_switch_restores_legacy_column_collapse() {
    let _env = env_guard();
    let handle = std::thread::spawn(|| {
        // SAFETY: 锁内同步设置/读取；专用线程，无并发读者。
        unsafe {
            std::env::set_var("ZW_FLEX_ITEM_STRETCH_CROSS_CB", "0");
        }
        let (w, h) = column_case("min-content", "");
        unsafe {
            std::env::remove_var("ZW_FLEX_ITEM_STRETCH_CROSS_CB");
        }
        (w, h)
    });
    let (w, h) = handle.join().expect("kill-switch thread");
    assert!(
        (w - 50.0).abs() < 1.0 && h.abs() < 1.0,
        "k38462: kill-switch 下 column keyword 基应回落塌 0 高，got {w}×{h}"
    );
}
