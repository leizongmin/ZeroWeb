//! 刀 k218：替换元素关键字尺寸解析钉（css-sizing-3 §5.2 transferred + css-sizing-4
//! §5.2 stretch-fit + csswg #11006）。driving: WPT css-sizing/keyword-sizes-on-
//! replaced-element.html（35F 勘形：stretch 解析后交叉轴比传递、definite 高下宽
//! 关键字/auto transferred、indefinite stretch 交叉钳三缺口逐钉）。
//! 页面配方镜像：.test margin:5px border:3px padding:2px（frame 10/轴）、
//! wrapper definite 200×100 / indefinite width:200px+max-height:100px。
//! 断言值＝页面 data-expected 直译，修复前应红（红＝复现目标行为）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use std::sync::Arc;
use zero_dom::NodeKind;
use zero_style_system::StyleSystem;

fn find_first(doc: &zero_dom::Document, root: &LayoutBox, tag: &str) -> Option<(f32, f32)> {
    let mut stack: Vec<&LayoutBox> = vec![root];
    while let Some(b) = stack.pop() {
        let is_target = b
            .node_id
            .and_then(|id| doc.get(id))
            .map(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name() == tag))
            .unwrap_or(false);
        if is_target {
            return Some((b.width, b.height));
        }
        stack.extend(&b.children);
    }
    None
}

fn layout(html: &str) -> (zero_dom::Document, LayoutBox) {
    let doc = zero_dom::parse_html(&format!("<!DOCTYPE html>\n{html}"));
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    (doc, Arc::try_unwrap(result.root).unwrap_or_else(|arc| (*arc).clone()))
}

/// 页面 .test 类配方（margin 5px + border 3px + padding 2px = frame 10/轴）。
const TEST: &str = "margin:5px;border:3px solid;padding:2px";
/// definite 段 wrapper（200×100）。
const CB_DEF: &str = "display:inline-block;width:200px;height:100px";
/// indefinite 段 wrapper（width 声明 + max-height＝高 indefinite）。
const CB_INDEF: &str = "display:inline-block;width:200px;max-height:100px";

// ---- B 族：definite CB 下 min/max:stretch 解析＋交叉轴比传递 ----

#[test]
fn k218_min_width_stretch_transfer_height() {
    // .test 50：w:0px + min-w:stretch → 宽拉伸 190（既有臂），高迁移 180+10=190。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_DEF}\"><canvas width=100 height=100 style=\"{TEST};width:0px;min-width:stretch\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((190.0, 190.0)));
}

#[test]
fn k218_max_width_stretch_transfer_height() {
    // .test 51：w:500px + max-w:stretch → cap 190、高迁移 190。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_DEF}\"><canvas width=100 height=100 style=\"{TEST};width:500px;max-width:stretch\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((190.0, 190.0)));
}

#[test]
fn k218_min_height_stretch_transfer_width() {
    // .test 53：h:0px + min-h:stretch → 高地板 90、宽迁移 80+10=90。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_DEF}\"><canvas width=100 height=100 style=\"{TEST};height:0px;min-height:stretch\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((90.0, 90.0)));
}

#[test]
fn k218_max_height_stretch_transfer_width() {
    // .test 54：h:500px + max-h:stretch → cap 90、宽迁移 90。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_DEF}\"><canvas width=100 height=100 style=\"{TEST};height:500px;max-height:stretch\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((90.0, 90.0)));
}

// ---- A 族：definite 块轴高下 width 关键字/auto transferred ----

#[test]
fn k218_min_content_width_definite_height() {
    // .test 5：w:min-content + h:50px → transferred 50 content → 60×60。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_DEF}\"><canvas width=100 height=100 class=\"test width height\" style=\"{TEST};width:min-content;height:50px\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((60.0, 60.0)));
}

#[test]
fn k218_fit_content_width_definite_height() {
    // .test 9：w:fit-content + h:50px → 60×60。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_DEF}\"><canvas width=100 height=100 style=\"{TEST};width:fit-content;height:50px\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((60.0, 60.0)));
}

#[test]
fn k218_max_content_width_definite_height() {
    // .test 13：w:max-content + h:50px → 60×60。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_DEF}\"><canvas width=100 height=100 style=\"{TEST};width:max-content;height:50px\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((60.0, 60.0)));
}

// ---- C 族：indefinite CB（height:stretch→auto attr 兜底＋类规则钳＋交叉） ----

#[test]
fn k218_h_stretch_indefinite_attr_fallback() {
    // .test 58：h:stretch indef → auto → attr 100 → 110×110。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_INDEF}\"><canvas width=100 height=100 style=\"{TEST};height:stretch\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((110.0, 110.0)));
}

#[test]
fn k218_min_h_stretch_indefinite_zero_floor() {
    // .test 59：min-h:stretch indef（floor 0 无操作）+ h:0px → 宽迁移 0+10=10。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_INDEF}\"><canvas width=100 height=100 style=\"{TEST};height:0px;min-height:stretch\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((10.0, 10.0)));
}

#[test]
fn k218_max_h_stretch_indefinite_no_cap() {
    // .test 60：max-h:stretch indef（无帽）+ h:500px → 宽迁移 500+10=510。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_INDEF}\"><canvas width=100 height=100 style=\"{TEST};height:500px;max-height:stretch\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((510.0, 510.0)));
}

#[test]
fn k218_h_stretch_indefinite_max_width_px() {
    // .test 61：h:stretch indef + max-w:50px → w 钳 50、h §10.4 回传 50 → 60×60。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_INDEF}\"><canvas width=100 height=100 style=\"{TEST};height:stretch;max-width:50px\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((60.0, 60.0)));
}

#[test]
fn k218_min_h_stretch_indef_min_width_px() {
    // .test 62：min-h:stretch indef + h:0px + min-w:50px → 60×10。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_INDEF}\"><canvas width=100 height=100 style=\"{TEST};height:0px;min-height:stretch;min-width:50px\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((60.0, 10.0)));
}

#[test]
fn k218_max_h_stretch_indef_max_width_px() {
    // .test 63：max-h:stretch indef + h:500px + max-w:50px → 60×510。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_INDEF}\"><canvas width=100 height=100 style=\"{TEST};height:500px;max-height:stretch;max-width:50px\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((60.0, 510.0)));
}

#[test]
fn k218_h_fit_content_indefinite() {
    // .test 67：h:fit-content indef → intrinsic 高（attr 兜底语义）→ 110×110。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_INDEF}\"><canvas width=100 height=100 style=\"{TEST};height:fit-content\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((110.0, 110.0)));
}

#[test]
fn k218_h_min_content_indefinite() {
    // .test 76：h:min-content indef → 110×110。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_INDEF}\"><canvas width=100 height=100 style=\"{TEST};height:min-content\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((110.0, 110.0)));
}

// ---- 手术 v2 锚：kw floor/cap 槽值注入＋越权修复（净 recon P2F 案型直译）----

#[test]
fn k218_min_w_kw_floor_transfer_over_px_zero() {
    // .test 21 型（页 class 注入 w:0px）：min-w:min-content floor＝transfer(h 50)＝50
    // 压过 width:0 声明 → 60×60。修复前 floor 未解析 → w=0 → got 10。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_DEF}\"><canvas width=100 height=100 style=\"{TEST};width:0px;min-width:min-content;height:50px\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((60.0, 60.0)));
}

#[test]
fn k218_min_w_kw_floor_attr_when_indef() {
    // .test 22 型（w:0 注入 + 对轴 kw indef）：水平 floor＝attr 100 → w=max(0,100)、
    // h transfer(100) → 110×110。修复前 floor 未解析 → w=0 → got 10。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_DEF}\"><canvas width=100 height=100 style=\"{TEST};width:0px;min-width:min-content;height:min-content\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((110.0, 110.0)));
}

#[test]
fn k218_max_w_kw_cap_attr_dbl_kw() {
    // .test 38 型（页 class 注入 w:500px）：max-w:min-content cap＝attr 100（对轴 kw
    // indef 不 transfer）→ w=min(500,100)=100、h transfer → 110×110。修复前 got 510。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_DEF}\"><canvas width=100 height=100 style=\"{TEST};width:500px;max-width:min-content;height:min-content\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((110.0, 110.0)));
}

#[test]
fn k218_min_h_kw_floor_attr_never_transfer() {
    // .test 68 型（页 class 注入 h:0px）：min-h:fit-content floor＝attr 恒（垂直
    // floor/cap keyword 从不 transfer）→ h=max(0,100) → 110×110。修复前 floor 未解析
    // → h=0 → w transfer 0 → got 10。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CB_DEF}\"><canvas width=100 height=100 style=\"{TEST};height:0px;min-height:fit-content\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((110.0, 110.0)));
}

#[test]
fn k218_min_h_stretch_definite_block_cb_no_attr_fallback() {
    // replaced-stretch-height-001 越权修复锚：纯 block CB（无装饰非 BFC＝margin 折
    // 叠穿出）height:200px 声明 definite——h_fit margin 视零照解 200，attr 兜底不得
    // 打回 R-k192 成果 50×50。修复前 h_fit=None → attr 兜底 50×50 覆写。
    let (doc, root) = layout(
        "<body><div style=\"width:100px;height:200px\"><canvas width=50 height=50 style=\"min-height:stretch\"></canvas></div></body>",
    );
    assert_eq!(find_first(&doc, &root, "canvas"), Some((200.0, 200.0)));
}

#[test]
fn k218_h_stretch_flex_grandparent_no_transfer_overwrite() {
    // flex-item-height-003 越权修复锚：height:stretch + width:100px，祖先 flex 容器
    // height:200px（直接父 div 无 height 声明）——transfer 不得覆写 flex line 交叉
    // 定值 200。修复前 h=transfer(100)=100 覆写 → got 100。
    let (doc, root) = layout(
        "<body><div style=\"display:flex;height:200px\"><div><canvas style=\"height:stretch;width:100px\" data-expected-height=\"200\"></canvas></div></div></body>",
    );
    assert_eq!(find_first(&doc, &root, "canvas"), Some((100.0, 200.0)));
}

// ---- 手术 v3 勘形钉：aspect-ratio-2 c17 形态（h_fit margin 扣减实证）----

#[test]
fn k218_stretch_h_fit_px_margin_subtracted() {
    // aspect-ratio-2 c17 形：canvas 30×60（ratio 0.5）+ h:stretch + CB 20×20 border1
    // + margin:1px 2px 3px 4px + w:1px + min-w:fit-content → h_fit=20−1−3=16、
    // floor=transfer(16)=8 → w=max(1,8)=8、h=16 → 8×16。
    let (doc, root) = layout(
        "<body><div style=\"width:20px;height:20px;border:1px solid black\"><canvas width=30 height=60 style=\"height:stretch;margin:1px 2px 3px 4px;width:1px;min-width:fit-content\"></canvas></div></body>",
    );
    assert_eq!(find_first(&doc, &root, "canvas"), Some((8.0, 16.0)));
}

// ---- 手术 v3 锚：percent definite 化＋attr 兜底声明比拉齐＋percent margin ----

#[test]
fn k218_pct_height_definite_kw_w_transfer() {
    // intrinsic-percent-replaced-033 c1 形：canvas 10×10 + w:max-content + h:100%
    // + CB .cb height:100px（纯 block，percent margin/height definite 化前 got 10）
    // → h=100%×100=100、w=transfer(100)=100。
    let (doc, root) = layout(
        "<body><div style=\"height:100px\"><canvas width=10 height=10 style=\"display:block;height:100%;width:max-content\" data-expected-width=\"100\"></canvas></div></body>",
    );
    assert_eq!(find_first(&doc, &root, "canvas"), Some((100.0, 100.0)));
}

#[test]
fn k218_attr_fallback_declared_ratio_lift() {
    // replaced-element-044 c2 形：canvas 50×25（attr 比 2.0）+ CSS aspect-ratio:1
    // + h:auto + w:min-content → 双 indef 兜底 w=attr 50、h=w/ratio=50（声明比拉齐，
    // 兜底原形 (50,25) 违声明比 got 25）。
    let (doc, root) = layout(
        "<body><canvas width=50 height=25 style=\"aspect-ratio:1;height:auto;width:min-content\"></canvas></body>",
    );
    assert_eq!(find_first(&doc, &root, "canvas"), Some((50.0, 50.0)));
}
