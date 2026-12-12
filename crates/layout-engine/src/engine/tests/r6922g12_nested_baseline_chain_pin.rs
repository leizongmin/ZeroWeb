//! R6922G12KV4：竖排 flex 基线组嵌套容器合成链钉测。
//!
//! chrome 实证锚（csswg-drafts#7660 flex-align-baseline-overflow-003 六变体
//! 12/12 联立，gen12 knife v4 电池 F2P[b27]=+15/P2F=0 硬门 PASS）：
//! - 行内叶链（空 inline-block span 行列，`has_any_text=false` 且链上无块级子）：
//!   基线 = 首/末 span 的物理水平位 + span 半宽，**不钳位**（chrome V4/V6
//!   plain bx=30 > w=20 照用——行盒基线可出 border box）；
//! - 嵌套容器合成链（块级 div 包 span，链上出现过块级子）：沿 taffy 树前进量
//!   合成，钳位 `[0, w−ml−mr]`（V5/V6 +200 联立实证上界 = item w 130 − ml 10
//!   − mr 10 = 110）；
//! - 块级子前进量只取 taffy `location.x`——y 是 cross 位（V1 探针 div x=15/y=15
//!   实证，x+y 会双计 +15 使 inner bx 45≠30）。
//!
//! 断言换算：WPT `offsetLeft = 布局树 x + 10`（target margin-block 10，gen12
//! v2 Pass 键实证锚定）。样式全内联（单测 helper 不解析 `<style>` 表，同
//! r6922_orthogonal_flex_translation_pin 口径）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_style_system::StyleSystem;

/// 布局并返回目标元素盒（容器内容盒系坐标）——同 r6922_orthogonal_flex_
/// translation_pin 的 helper（兄弟钉测各自内联，不跨文件共享）。
fn box_of(html: &str, id: &str) -> LayoutBox {
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let target = doc.get_element_by_id(id).expect("node exists");
    let mut stack: Vec<&LayoutBox> = vec![result.root.as_ref()];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(target) {
            return b.clone();
        }
        stack.extend(b.children.iter());
    }
    panic!("box for {id} not found");
}

fn assert_close(label: &str, got: f32, want: f32) {
    assert!((got - want).abs() < 0.5, "{label}: want {want} got {got}");
}

/// target/inner/span 样式内联化（复刻 overflow-003 页 `<style>` 表——
/// `span { display:inline-block; width:1em; height:1em }` 的 1em 随父 fs）。
fn page(inner_align: &str, inner_div_style: &str) -> String {
    format!(
        r#"<html><body>
<div id="t" style="display:flex; line-height:0; font-size:20px; inline-size:300px; padding:10px; border:solid 3px; writing-mode:vertical-lr; align-items:{inner_align};">
  <div id="plain"><span style="display:inline-block; width:1em; height:1em;"></span><br><span style="display:inline-block; width:1em; height:1em;"></span></div>
  <div id="inner" style="overflow:hidden; inline-size:100px; block-size:80px; margin:10px; border:solid 5px; padding:10px; font-size:30px;">
    <div style="{inner_div_style}"><span style="display:inline-block; width:1em; height:1em;"></span><br><span style="display:inline-block; width:1em; height:1em;"></span></div>
  </div>
</div>
</body></html>"#
    )
}

/// V1 形态：vlr 容器 first baseline，plain（span 行列）+ inner（块级 div 包 span）。
/// chrome offsetLeft：plain 40 → x=30、inner 20 → x=10。
/// 组 B = max(ml+bx) = max(0+10, 10+30) = 40（inner 合成链 bx = 15+0+15 = 30）。
#[test]
fn r6922g12kv4_vlr_span_chain_and_nested_chain_v1() {
    let html = page("first baseline", "");
    let plain = box_of(&html, "plain");
    let inner = box_of(&html, "inner");
    assert_close("V1 plain x", plain.x, 30.0);
    assert_close("V1 inner x", inner.x, 10.0);
}

/// V4 形态：inner 内层 div `margin-block-start: -200px`——合成链 bx 原值
/// −140 出下界 → 钳 0 → 组 B = max(0+30, 10+0) = 30 → plain x=0（offset 10）、
/// inner x=30（offset 40）。plain 行内叶链 bx=30 > w=20 不钳（钳位豁免锚）。
#[test]
fn r6922g12kv4_vlr_chain_clamp_floor_and_plain_unclamped_v4() {
    let html = page("last baseline", "margin-block-start:-200px;");
    let plain = box_of(&html, "plain");
    let inner = box_of(&html, "inner");
    assert_close("V4 plain x", plain.x, 0.0);
    assert_close("V4 inner x", inner.x, 30.0);
}

/// V5 形态：inner 内层 div `margin-block-start: 200px`——合成链 bx 原值 230
/// 出上界 → 钳 `w−ml−mr` = 130−10−10 = 110 → 组 B = max(0+10, 10+110) = 120
/// → plain x=110（offset 120）、inner x=10（offset 20）。
#[test]
fn r6922g12kv4_vlr_chain_clamp_ceiling_v5() {
    let html = page("first baseline", "margin-block-start:200px;");
    let plain = box_of(&html, "plain");
    let inner = box_of(&html, "inner");
    assert_close("V5 plain x", plain.x, 110.0);
    assert_close("V5 inner x", inner.x, 10.0);
}
