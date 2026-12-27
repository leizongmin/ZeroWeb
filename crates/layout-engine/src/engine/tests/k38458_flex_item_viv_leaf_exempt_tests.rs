//! k38458 钉测：竖排 flex 根 item 豁免 viv 叶 quirk 域——orthog_mixed_block_extent
//! 域 A/B 的 flex/grid item 门。
//!
//! 病理（R6922 翻译根 × 多行 wrap × auto 高 item）：orthog_mixed_extent_walk 把
//! 竖排容器内的 item 按 2¹⁷ oracle 域 A 处置（父 htb→vertical 边界下「裸文本 auto
//! 叶 chrome 塌 0」quirk，m1-m10 面是**块容器**子），把 taffy §9.4 stretch 值 30
//! 覆写成 0——multiline-align-self 21-24/29-32/37-40/45-48 十六案统一签名
//! 「height expected 30 but got 0」。item 的 auto 交叉尺寸由容器 css-flexbox-1
//! §9.4 布局裁决，不入 viv 叶域（与同 walk 域 2 的 parent_flex_grid 门同构）。
//! https://www.w3.org/TR/css-flexbox-1/#cross-sizing
//!
//! 夹具（inline 样式，同 multiline-align-self 37 案缩形）：v-lr column wrap 容器
//! width:70px（height auto），item 主轴基 10px → 7 项/线两线；每线一枚 height:30px
//! 锚定行交叉尺寸，stretch item（height auto）应拉伸到行高 30。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_style_system::StyleSystem;

/// 布局并返回目标元素盒（容器内容盒系坐标，同 r6922 pin 家族约定）。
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

/// v-lr column wrap 两线夹具（7+2）：`wm` 选择 vertical-lr / vertical-rl。
/// 行 1 = 6×h10 + hi(h30)（主轴 7×10=70 恰满线），行 2 = st(stretch) + hi2(h30)。
fn two_line_fixture(wm: &str, st_extra: &str) -> String {
    let filler = r#"<div style="flex:none; width:10px; height:10px;"></div>"#.repeat(6);
    format!(
        r#"<html><body style="margin:0">
<div style="position:relative; display:flex; width:70px; writing-mode:{wm}; flex-flow:column wrap; align-content:flex-start;">
{filler}<div id="hi" style="flex:none; width:10px; height:30px;"></div>
<div id="st" style="flex:none; width:10px; align-self:stretch;{st_extra}"></div>
<div id="hi2" style="flex:none; width:10px; height:30px;"></div>
</div>
</body></html>"#
    )
}

/// v-lr：stretch item 拉到行高 30（病理前域 A 塌 0），行叠 y=0/30，容器足迹
/// 70×60（两行交叉尺寸 30 各）。
#[test]
fn k38458_vlr_column_wrap_stretch_item_not_viv_collapsed() {
    let html = two_line_fixture("vertical-lr", "");
    let hi = box_of(&html, "hi");
    let st = box_of(&html, "st");
    let hi2 = box_of(&html, "hi2");
    assert_close("vlr hi.h", hi.height, 30.0);
    assert_close("vlr hi.y", hi.y, 0.0);
    assert_close("vlr st.h", st.height, 30.0);
    assert_close("vlr st.y", st.y, 30.0);
    assert_close("vlr st.w", st.width, 10.0);
    assert_close("vlr hi2.h", hi2.height, 30.0);
    assert_close("vlr hi2.y", hi2.y, 30.0);
}

/// v-rl：同夹具走 RL 翻译根（RowReverse + extract RL 行序镜像）——镜像臂只动
/// x，stretch 高同面不受 viv 域影响。
#[test]
fn k38458_vrl_column_wrap_stretch_item_not_viv_collapsed() {
    let html = two_line_fixture("vertical-rl", "");
    let st = box_of(&html, "st");
    let hi2 = box_of(&html, "hi2");
    assert_close("vrl st.h", st.height, 30.0);
    assert_close("vrl st.y", st.y, 30.0);
    assert_close("vrl hi2.h", hi2.height, 30.0);
    assert_close("vrl hi2.y", hi2.y, 30.0);
}

/// 域 B 面：含 inline-level 子的 stretch item 同样豁免——IFC 深度 heal
///（m8 chrome 20×29.33）只适用块容器叶，item 高恒 §9.4 行高拉伸。
#[test]
fn k38458_vlr_column_wrap_inline_child_stretch_item_exempt() {
    let html = two_line_fixture(
        "vertical-lr",
        r#"<span style="display:inline-block; width:6px; height:14px;"></span>"#,
    );
    let st = box_of(&html, "st");
    assert_close("vlr inline-child st.h", st.height, 30.0);
    assert_close("vlr inline-child st.y", st.y, 30.0);
}
