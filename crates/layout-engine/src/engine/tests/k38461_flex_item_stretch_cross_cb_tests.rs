//! K38461（[css-flexbox-1 §9.4](https://drafts.csswg.org/css-flexbox-1/#algo-cross-items)
//! definite item cross × [§9.9.2](https://drafts.csswg.org/css-flexbox-1/#intrinsic-cross-sizes)
//! flex base size that depends on cross size）：row/row-reverse **nowrap** definite-cross
//! 容器的 height:auto item 经 align-self:stretch 拉得 definite cross（laid 高），对后代
//! 百分比高度是明确包含块——postprocess R695 walk 以 stretched-item 旗标重算
//! content-box definite 供子链，并对替换元素后代按固有比传送 auto 宽。
//!
//! chromium oracle＝flex-basis-013.html：inline-flex 50×50 容器、item(min-width/height:0)、
//! canvas attr 5×5（`display:block; height:100%`）→ canvas 高 100%×50、宽按 1:1 比传
//! 送 50 → item 内容 50×50、flex base 50（旧链 canvas % 塌 attr 固有 5×5 → base 5）。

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

fn row_case(basis: &str) -> (f32, f32) {
    let css = ".container { display: inline-flex; width: 50px; height: 50px; } .container canvas { display: block; height: 100%; }";
    let html = format!(
        r#"<html><body style="margin:0"><div class="container"><div id="item" style="flex-basis: {}; min-width:0;min-height:0"><canvas width="5" height="5"></canvas></div></div></body></html>"#,
        basis
    );
    compute(css, &html, "item")
}

/// 开关串行闸：R695 臂（env_cache 线程局部快照）与 calc_size 让位臂（裸
/// `std::env::var`）都读 `ZW_FLEX_ITEM_STRETCH_CROSS_CB`，而 std::env 是进程级
/// 共享——kill-switch 测试写值期间其余用例并行计算会读到瞬态 0（实测 auto 用例
/// 被污染回 5×50）。k38461+k38462 两文件全部用例共持这一把锁串行（文件各自
/// static 会分裂成两锁，实测邻文件用例被 kill-switch 窗口污染）。
pub(super) fn env_guard() -> std::sync::MutexGuard<'static, ()> {
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner())
}

/// row + `flex-basis: auto`：item 拉伸 cross 50 为 definite → canvas height:100%=50、
/// 宽比传送 50 → flex base 50（旧链塌 5×5）。
#[test]
fn k38461_row_stretch_cross_defines_descendant_pct_height() {
    let _env = env_guard();
    let (w, h) = row_case("auto");
    assert!(
        (w - 50.0).abs() < 1.0 && (h - 50.0).abs() < 1.0,
        "k38461: row definite cross 应经 canvas % 高+比传送定 base 50×50，got {w}×{h}"
    );
}

/// row + intrinsic 关键字 basis（min-content，容器 2-10 同族）：同链 base 50。
#[test]
fn k38461_row_min_content_basis_uses_stretched_cross() {
    let _env = env_guard();
    let (w, h) = row_case("min-content");
    assert!(
        (w - 50.0).abs() < 1.0 && (h - 50.0).abs() < 1.0,
        "k38461: min-content base 应同链 50×50，got {w}×{h}"
    );
}

/// row + 其余 intrinsic 关键字 basis（content/max-content/fit-content，容器
/// 3-10 同族）：同一让位链，base 全取拉伸 cross 传导的内容宽 50。
#[test]
fn k38461_row_keyword_basis_family_uses_stretched_cross() {
    let _env = env_guard();
    for basis in ["content", "max-content", "fit-content"] {
        let (w, h) = row_case(basis);
        assert!(
            (w - 50.0).abs() < 1.0 && (h - 50.0).abs() < 1.0,
            "k38461: {basis} base 应同链 50×50，got {w}×{h}"
        );
    }
}

/// row definite-cross 容器 + intrinsic 关键字 basis + **无** % 高后代
///（chromium oracle＝flex-basis-intrinsics-001 面一：75×75 flexbox、两个
/// 50×50 float 子、`flex-basis:min-content; flex-shrink:0` → 期望 50）：
/// base 不依赖 cross——R695 不改写 auto、calc_size 不让位，px 解析保留。
#[test]
fn k38461_no_pct_descendant_keeps_calc_size_resolution() {
    let _env = env_guard();
    let css =
        ".flexbox { display: flex; width: 75px; height: 75px; } .child { float: left; width: 50px; height: 50px; }";
    let html = r#"<html><body style="margin:0"><div class="flexbox"><div id="item" style="flex-basis: min-content; min-width:0;min-height:0;flex-shrink:0"><div class="child"></div><div class="child"></div></div></div></body></html>"#;
    let (w, h) = compute(css, html, "item");
    assert!(
        (w - 50.0).abs() < 1.0 && (h - 100.0).abs() < 1.0,
        "k38461: 无 % 后代关键字基应保留 calc_size 解析宽 50；高=线 cross 100（两 float 竖排，§9.4 溢出容器 75），got {w}×{h}"
    );
}

/// kill-switch `ZW_FLEX_ITEM_STRETCH_CROSS_CB=0`：R695 臂与 calc_size 让位臂
/// 整体旁路，回落旧链塌 5×5。
/// env_cache 是线程局部一次性快照——在**新线程**内设值并计算，避免读污染本测试
/// 进程内其他线程已缓存的开关态；进程级 env 写入靠三用例共持 [`env_guard`] 串行。
#[test]
fn k38461_kill_switch_restores_legacy_collapse() {
    let _env = env_guard();
    let handle = std::thread::spawn(|| {
        // SAFETY: 锁内同步设置/读取；专用线程，无并发读者。
        unsafe {
            std::env::set_var("ZW_FLEX_ITEM_STRETCH_CROSS_CB", "0");
        }
        let (w, _h) = row_case("auto");
        unsafe {
            std::env::remove_var("ZW_FLEX_ITEM_STRETCH_CROSS_CB");
        }
        w
    });
    let w = handle.join().expect("kill-switch thread");
    assert!(
        (w - 5.0).abs() < 1.0,
        "k38461: kill-switch 下应回落 attr 固有宽 5，got {w}"
    );
}
