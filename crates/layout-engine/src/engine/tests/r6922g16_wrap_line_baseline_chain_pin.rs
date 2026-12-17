//! R6922G16：竖排嵌套 wrap 容器基线链行界锚定钉测。
//!
//! chrome 实证锚 = flex-align-baseline-flex-002 全页 24 target verbatim
//! 内联化（single body 同构：margin-inline/position:relative/兄弟堆叠
//! 全保留；⑳b gen20b 账 40P/8F 基线）：嵌套 wrap 容器 ≥2 行时链选子按
//! taffy 未翻译帧几何行界——行 = 交叉轴区间重叠分组（taffy 交叉原点 =
//! CSS cross-start，wrap-reverse 首行落 cross-end 已编码在坐标里）；行内
//! first/last = 主轴最小/最大坐标项（G13 reverse 语义同一规则）。first
//! 基线链取 cross-start 侧行、last 取 cross-end 侧行（css-flexbox-1
//! §8.5 首/末 flex 行）。行盲旧码反向变体塌向正向锚：t11 got 23 = t10
//! 正向 last 锚位、t12 got 60 = t9 正向 first 锚位（x = want − 10）。
//!
//! 断言换算：WPT `offsetLeft = 布局树 x + 10`（target padding 10）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_style_system::StyleSystem;

/// 布局并返回目标元素盒（容器内容盒系坐标）——兄弟钉测各自内联，不跨文件共享。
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

/// offsetLeft 整数语义（CSSOM View §6：offsetLeft 返回取整边缘；runner 渲染
/// 路径经 round_layout 同口径）——钉测取整后比对，容差 0.5 吸收半像素取整界。
fn assert_close(label: &str, got: f32, want: f32) {
    let got = got.round();
    assert!((got - want).abs() < 0.5, "{label}: want {want} got {got}");
}

/// flex-002 全页内联化：24 target 同 body（style 表展开为逐 target 内联属性，
/// span 1em×1em inline-block 与页 `<style>` 表同值）
fn page() -> String {
    let span = r#"<span style="display:inline-block; width:1em; height:1em;"></span>"#;
    let mut b = String::from("<html><body>");
    b.push_str(r#"
<div id="t1" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:first baseline;">
<div id="t1_plain" data-offset-x="40">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div id="t1_inner" style="display:flex; border:solid 5px; padding:10px; " data-offset-x="10">
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t2" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:last baseline;">
<div id="t2_plain" data-offset-x="30">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div id="t2_inner" style="display:flex; border:solid 5px; padding:10px; " data-offset-x="10">
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t3" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:first baseline;">
<div id="t3_plain" data-offset-x="30">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t3_inner" style="display:flex; border:solid 5px; padding:10px; flex-direction: row-reverse;" data-offset-x="10">
<div style="font-size: 10px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t4" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:last baseline;">
<div id="t4_plain" data-offset-x="40">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t4_inner" style="display:flex; border:solid 5px; padding:10px; flex-direction: row-reverse;" data-offset-x="10">
<div style="font-size: 10px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t5" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:first baseline;">
<div id="t5_plain" data-offset-x="50">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div id="t5_inner" style="display:flex; border:solid 5px; padding:10px; flex-direction: column;" data-offset-x="10">
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t6" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:last baseline;">
<div id="t6_plain" data-offset-x="30">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div id="t6_inner" style="display:flex; border:solid 5px; padding:10px; flex-direction: column;" data-offset-x="10">
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t7" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:first baseline;">
<div id="t7_plain" data-offset-x="40">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t7_inner" style="display:flex; border:solid 5px; padding:10px; flex-direction: column-reverse;" data-offset-x="10">
<div style="font-size: 10px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t8" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:last baseline;">
<div id="t8_plain" data-offset-x="20">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t8_inner" style="display:flex; border:solid 5px; padding:10px; flex-direction: column-reverse;" data-offset-x="10">
<div style="font-size: 10px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t9" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:first baseline;">
<div id="t9_plain" data-offset-x="70">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t9_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap; inline-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t10" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:last baseline;">
<div id="t10_plain" data-offset-x="33">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t10_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap; inline-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t11" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:first baseline;">
<div id="t11_plain" data-offset-x="65">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t11_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap; flex-direction: row-reverse; inline-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t12" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:last baseline;">
<div id="t12_plain" data-offset-x="45">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t12_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap; flex-direction: row-reverse; inline-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t13" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:first baseline;">
<div id="t13_plain" data-offset-x="55">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t13_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap; flex-direction: column; block-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t14" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:last baseline;">
<div id="t14_plain" data-offset-x="38">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t14_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap; flex-direction: column; block-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t15" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:first baseline;">
<div id="t15_plain" data-offset-x="50">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t15_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap; flex-direction: column-reverse; block-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t16" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:last baseline;">
<div id="t16_plain" data-offset-x="20">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t16_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap; flex-direction: column-reverse; block-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t17" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:first baseline;">
<div id="t17_plain" data-offset-x="75">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t17_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap-reverse; inline-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t18" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:last baseline;">
<div id="t18_plain" data-offset-x="30">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t18_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap-reverse; inline-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t19" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:first baseline;">
<div id="t19_plain" data-offset-x="63">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t19_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap-reverse; flex-direction: row-reverse; inline-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t20" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:last baseline;">
<div id="t20_plain" data-offset-x="35">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t20_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap-reverse; flex-direction: row-reverse; inline-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t21" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:first baseline;">
<div id="t21_plain" data-offset-x="60">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t21_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap-reverse; flex-direction: column; block-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t22" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:last baseline;">
<div id="t22_plain" data-offset-x="30">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t22_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap-reverse; flex-direction: column; block-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t23" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:first baseline;">
<div id="t23_plain" data-offset-x="43">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t23_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap-reverse; flex-direction: column-reverse; block-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str(r#"
<div id="t24" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-inline:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:last baseline;">
<div id="t24_plain" data-offset-x="25">"#);
    b.push_str(span);
    b.push_str(r#"
</div>
<div id="t24_inner" style="display:flex; border:solid 5px; padding:10px; flex-wrap: wrap-reverse; flex-direction: column-reverse; block-size: 50px;" data-offset-x="10">
<div style="font-size: 20px;">"#);
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 30px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 10px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
<div style="font-size: 35px;">"#,
    );
    b.push_str(span);
    b.push_str(
        r#"
</div>
</div>
</div>"#,
    );
    b.push_str("</body></html>");
    b
}

/// 全 24 probe x 断言（want − 10）。t11/12/15/16/17/18/21/22 = ⑳b 账 8
/// 红键（行盲旧码 got 见上）；其余 16 键 = 旧绿守卫（行界臂引入后不得位移）。
#[test]
fn r6922g16_all_24_probe_anchors() {
    let html = page();
    assert_close("t1 plain x", box_of(&html, "t1_plain").x, 30.0);
    assert_close("t2 plain x", box_of(&html, "t2_plain").x, 20.0);
    assert_close("t3 plain x", box_of(&html, "t3_plain").x, 20.0);
    assert_close("t4 plain x", box_of(&html, "t4_plain").x, 30.0);
    assert_close("t5 plain x", box_of(&html, "t5_plain").x, 40.0);
    assert_close("t6 plain x", box_of(&html, "t6_plain").x, 20.0);
    assert_close("t7 plain x", box_of(&html, "t7_plain").x, 30.0);
    assert_close("t8 plain x", box_of(&html, "t8_plain").x, 10.0);
    assert_close("t9 plain x", box_of(&html, "t9_plain").x, 60.0);
    assert_close("t10 plain x", box_of(&html, "t10_plain").x, 23.0);
    assert_close("t11 plain x", box_of(&html, "t11_plain").x, 55.0);
    assert_close("t12 plain x", box_of(&html, "t12_plain").x, 35.0);
    assert_close("t13 plain x", box_of(&html, "t13_plain").x, 45.0);
    assert_close("t14 plain x", box_of(&html, "t14_plain").x, 28.0);
    assert_close("t15 plain x", box_of(&html, "t15_plain").x, 40.0);
    assert_close("t16 plain x", box_of(&html, "t16_plain").x, 10.0);
    assert_close("t17 plain x", box_of(&html, "t17_plain").x, 65.0);
    assert_close("t18 plain x", box_of(&html, "t18_plain").x, 20.0);
    assert_close("t19 plain x", box_of(&html, "t19_plain").x, 53.0);
    assert_close("t20 plain x", box_of(&html, "t20_plain").x, 25.0);
    assert_close("t21 plain x", box_of(&html, "t21_plain").x, 50.0);
    assert_close("t22 plain x", box_of(&html, "t22_plain").x, 20.0);
    assert_close("t23 plain x", box_of(&html, "t23_plain").x, 33.0);
    assert_close("t24 plain x", box_of(&html, "t24_plain").x, 15.0);
}

/// inner 参与位守卫：inner 恒为组内最深锚，B−bx_inner = 0（offset 10）
/// 在行界臂引入后维持（spot：正向/反向/wrap-reverse 各一）。
#[test]
fn r6922g16_inner_anchor_at_zero() {
    let html = page();
    assert_close("t9 inner x", box_of(&html, "t9_inner").x, 0.0);
    assert_close("t11 inner x", box_of(&html, "t11_inner").x, 0.0);
    assert_close("t17 inner x", box_of(&html, "t17_inner").x, 0.0);
    assert_close("t21 inner x", box_of(&html, "t21_inner").x, 0.0);
}

/// flex-004 全页内联化（R6922G16B 修复锚 = chrome 实证 16P 基线）：8 target
/// verbatim，三件联立——(1) zone margin 槽位交换（margin-block → taffy 交叉
/// 轴，wrap 分区 3 行→2 行：§8.5 主轴 fit 140 计账不含 margin）；(2) 链减
/// kid_mbs 删除（位移已体现在 kid 交叉位 y 内）；(3) 行内选取基线参与项
/// 优先（§8.5 步骤 1/2：first 集取行内 align-self first baseline 参与项，
/// 无则 last baseline；last 集反转）。6 项 fs10/30/50/60/40/20，fs30/fs40
/// 带 margin-block:10px + align-self first|last baseline；.inner
/// inline-size:140px + flex-wrap:wrap|wrap-reverse；probe span 20×20
///（target font-size 20px 继承）。页 span outline 为 paint-only 不入布局
/// 断言，随 flex-002 fixture 惯例省略。
fn page_f004() -> String {
    let span = r#"<span style="display:inline-block; width:1em; height:1em;"></span>"#;
    // (id, align-items, flex-wrap, align-self 风味, probe want)
    let variants = [
        ("f4t1", "first baseline", "wrap", "first baseline", 110.0),
        ("f4t2", "first baseline", "wrap", "last baseline", 110.0),
        ("f4t3", "first baseline", "wrap-reverse", "first baseline", 105.0),
        ("f4t4", "first baseline", "wrap-reverse", "last baseline", 105.0),
        ("f4t5", "last baseline", "wrap", "first baseline", 45.0),
        ("f4t6", "last baseline", "wrap", "last baseline", 45.0),
        ("f4t7", "last baseline", "wrap-reverse", "first baseline", 40.0),
        ("f4t8", "last baseline", "wrap-reverse", "last baseline", 40.0),
    ];
    let mut b = String::from("<html><body>");
    for (id, align, wrap, flavor, want) in variants {
        b.push_str(&format!(
            r#"<div id="{id}" style="display:flex; position:relative; line-height:0; font-size:20px; inline-size:200px; margin-block:10px; padding:10px; border:solid 3px; writing-mode:vertical-rl; align-items:{align};">
<div id="{id}_probe" data-offset-x="{want}">{span}</div>
<div id="{id}_inner" style="display:flex; border:solid 5px; padding:10px; gap:10px; inline-size:140px; flex-wrap:{wrap};" data-offset-x="10">
<div style="font-size: 10px;">{span}</div>
<div style="font-size: 30px; margin-block: 10px; align-self: {flavor};">{span}</div>
<div style="font-size: 50px;">{span}</div>
<div style="font-size: 60px;">{span}</div>
<div style="font-size: 40px; margin-block: 10px; align-self: {flavor};">{span}</div>
<div style="font-size: 20px;">{span}</div>
</div>
</div>"#,
        ));
    }
    b.push_str("</body></html>");
    b
}

/// flex-004 全 8 probe x 断言（want − 10 = target padding 10）。修复前残
/// 6F（行内 min/max 主轴锚 + margin 主轴占位 3 行分区 → wrap-reverse 与
/// margin 变体塌错行）；修复后 8/8：t1/t2=100（fs30@首行 y=25=15+10
/// margin.top，链 110）、t3/t4=95（wrap-reverse 首行 = fs40 行，链 105）、
/// t5/t6=35（末行 fs40 y=85，链 45）、t7/t8=30（wrap-reverse 末行 fs30
/// y=95，链 40）。
#[test]
fn r6922g16b_f004_all_8_probe_anchors() {
    let html = page_f004();
    assert_close("f4t1 probe x", box_of(&html, "f4t1_probe").x, 100.0);
    assert_close("f4t2 probe x", box_of(&html, "f4t2_probe").x, 100.0);
    assert_close("f4t3 probe x", box_of(&html, "f4t3_probe").x, 95.0);
    assert_close("f4t4 probe x", box_of(&html, "f4t4_probe").x, 95.0);
    assert_close("f4t5 probe x", box_of(&html, "f4t5_probe").x, 35.0);
    assert_close("f4t6 probe x", box_of(&html, "f4t6_probe").x, 35.0);
    assert_close("f4t7 probe x", box_of(&html, "f4t7_probe").x, 30.0);
    assert_close("f4t8 probe x", box_of(&html, "f4t8_probe").x, 30.0);
}

/// flex-004 inner 参与位守卫（data-offset-x=10 → x 0；spot 正向/
/// wrap-reverse × first/last 集各一）。
#[test]
fn r6922g16b_f004_inner_anchor_at_zero() {
    let html = page_f004();
    assert_close("f4t1 inner x", box_of(&html, "f4t1_inner").x, 0.0);
    assert_close("f4t3 inner x", box_of(&html, "f4t3_inner").x, 0.0);
    assert_close("f4t5 inner x", box_of(&html, "f4t5_inner").x, 0.0);
    assert_close("f4t7 inner x", box_of(&html, "f4t7_inner").x, 0.0);
}
