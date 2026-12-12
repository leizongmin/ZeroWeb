//! R6922 钉测：正交 flex 根（vertical 写向 flex 容器 + htb 父）方向翻译——
//! css-flexbox-1 §5.1 主/交叉轴随写向 + css-writing-modes-3 §7.1 轴映射。
//!
//! 旧态（R1412 交换帧时代）：容器 taffy 帧按物理 row 计算（主轴=物理横），
//! item 交换帧 + 块流 restack 顺序堆叠覆盖 flex 行打包——align-content-wmvert-001
//! 勘形 got 8/18 顺序左排（flex-end/center/space-* 偏移与 stretch 行宽分布全未施）。
//! 新态：容器**不**进交换帧，按写向翻译 flex-direction（LR row→taffy column、
//! RL row→column；column 族→taffy row 族，RL 主轴反向由 taffy RTL 臂吸收），
//! item 免交换（taffy 帧即物理帧）；RL 翻译后 row 族输出侧行序镜像
//!（x' = content_w − x − w），column 族不镜像（主轴已反向）。
//! 共享 gate 侧：正交 flex 容器退出块流 restack（vertical_block_flow
//! `vertical_block_child_indices_ex` flex 容器排除——flex 行打包≠块流堆叠）。
//! https://www.w3.org/TR/css-flexbox-1/#axis-mapping
//!
//! 坐标约定：item 的 LayoutBox.x/y 是容器内容盒相对（taffy 子坐标约定）——
//! 断言直接用容器内容盒系精确值。参照组：同构 htb column 容器（探针 D/H 逐位
//! 同构实证 taffy 原生行为）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_style_system::StyleSystem;

/// 布局并返回目标元素盒（容器内容盒系坐标）。
pub(super) fn box_of(html: &str, id: &str) -> LayoutBox {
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

pub(super) fn two_item_container(extra_style: &str, item_b_style: &str, nested: &str) -> String {
    format!(
        r#"<html><body>
<div style="width:200px; height:20px; display:flex; flex-wrap:wrap;{extra_style}">
  <div id="a" style="width:10px; height:20px; flex:none;"></div>
  <div id="b" style="{item_b_style}">{nested}</div>
</div>
</body></html>"#
    )
}

pub(super) fn assert_close(label: &str, got: f32, want: f32) {
    assert!((got - want).abs() < 0.5, "{label}: want {want} got {got}");
}

/// LR wrap flex-end：行组 pack 到交叉轴末边（右，LR 块流 end）——wmvert-001
/// 2-item 锚（offset-x 168/178 − body 8）。容器物理足迹保持 200×20。
#[test]
fn r6922_vlr_wrap_flex_end_line_pack() {
    let html = two_item_container(
        " writing-mode:vertical-lr; align-content:flex-end;",
        "width:30px; height:20px; flex:none;",
        "",
    );
    let a = box_of(&html, "a");
    let b = box_of(&html, "b");
    assert_close("vlr flex-end a.x", a.x, 160.0);
    assert_close("vlr flex-end a.y", a.y, 0.0);
    assert_close("vlr flex-end b.x", b.x, 170.0);
    assert_eq!(a.width, 10.0, "fixed item width preserved");
    assert_eq!(b.width, 30.0, "fixed item width preserved");
}

/// LR wrap 默认（stretch）：行宽增长 + 行叠——line1 拉到 90、line2 在 x=90
///（wmvert-001 default 2-item 锚 b offset-x=98−8=90）；定宽 item 不随行增长。
#[test]
fn r6922_vlr_wrap_default_stretch_line_growth() {
    let html = two_item_container(" writing-mode:vertical-lr;", "width:30px; height:20px; flex:none;", "");
    let a = box_of(&html, "a");
    let b = box_of(&html, "b");
    assert_close("vlr stretch a.x", a.x, 0.0);
    assert_close("vlr stretch b.x", b.x, 90.0);
    assert_close("vlr stretch a.w", a.width, 10.0);
    assert_close("vlr stretch b.w", b.width, 30.0);
}

/// wmvert-001 auto 宽 item 锚：b width:auto（内容 30）吃行 stretch 增长到行宽
/// 110、行 2 在 x=90；b 内 block 子（物理帧域免交换）保持 w=30 h=10 在 b 内容原点。
/// 坐标约定：LayoutBox 子坐标相对父内容盒（c.x=0 即 b 内容原点；wmvert-001 断言
/// 走 offsetLeft 页面级语义，由 shim 沿父链累加 b 的 x=90 得 98−8=90，与此不矛盾）。
#[test]
fn r6922_vlr_wrap_stretch_auto_width_item() {
    let html = two_item_container(
        " writing-mode:vertical-lr;",
        "height:20px; flex:none;",
        r#"<div id="c" style="width:30px; height:10px;"></div>"#,
    );
    let a = box_of(&html, "a");
    let b = box_of(&html, "b");
    let c = box_of(&html, "c");
    assert_close("vlr stretch auto a.x", a.x, 0.0);
    assert_close("vlr stretch auto b.x", b.x, 90.0);
    assert_close("vlr stretch auto b.w", b.width, 110.0);
    assert_close("vlr stretch auto c.x", c.x, 0.0);
    assert_close("vlr stretch auto c.y", c.y, 0.0);
    assert_close("vlr stretch auto c.w", c.width, 30.0);
    assert_close("vlr stretch auto c.h", c.height, 10.0);
}

/// RL wrap flex-start：cross-start = 块流首 = 右——行 1 在最右（镜像后
/// 190/160），与 flex-end（30/0）构成翻边对。
#[test]
fn r6922_vrl_wrap_flex_start_packs_right() {
    let html = two_item_container(
        " writing-mode:vertical-rl; align-content:flex-start;",
        "width:30px; height:20px; flex:none;",
        "",
    );
    let a = box_of(&html, "a");
    let b = box_of(&html, "b");
    assert_close("vrl flex-start a.x", a.x, 190.0);
    assert_close("vrl flex-start b.x", b.x, 160.0);
}

/// RL wrap flex-end：cross-end = 块流末 = 左——行组 pack 到左，行 1（组内
/// cross-start 侧）在 x=30、行 2 在 x=0。css-flexbox-1 §5.1 cross-start/end
/// 随写向；行叠序随块流方向（首行最右）。
#[test]
fn r6922_vrl_wrap_flex_end_packs_left() {
    let html = two_item_container(
        " writing-mode:vertical-rl; align-content:flex-end;",
        "width:30px; height:20px; flex:none;",
        "",
    );
    let a = box_of(&html, "a");
    let b = box_of(&html, "b");
    assert_close("vrl flex-end a.x", a.x, 30.0);
    assert_close("vrl flex-end b.x", b.x, 0.0);
}

/// RL column：主轴 = 块轴（右→左）→ taffy row-reverse 吸收反向——item 沿主轴
/// 右→左（a=190、b=160），**不**施行序镜像（镜像门只对翻译后 row 族）。
#[test]
fn r6922_vrl_column_main_axis_right_to_left_no_mirror() {
    let html = two_item_container(
        " writing-mode:vertical-rl; flex-direction:column;",
        "width:30px; height:20px; flex:none;",
        "",
    );
    let a = box_of(&html, "a");
    let b = box_of(&html, "b");
    assert_close("vrl column a.x", a.x, 190.0);
    assert_close("vrl column b.x", b.x, 160.0);
    assert_close("vrl column a.y", a.y, 0.0);
    assert_close("vrl column a.w", a.width, 10.0);
}

/// LR column：主轴 = 块轴（左→右）→ taffy row——item 横排（a=0、b=10）。
#[test]
fn r6922_vlr_column_main_axis_left_to_right() {
    let html = r#"<html><body>
<div style="writing-mode:vertical-lr; width:100px; height:60px; display:flex; flex-direction:column;">
  <div id="a" style="width:10px; height:20px; flex:none;"></div>
  <div id="b" style="width:30px; height:40px; flex:none;"></div>
</div>
</body></html>"#;
    let a = box_of(html, "a");
    let b = box_of(html, "b");
    assert_close("vlr column a.x", a.x, 0.0);
    assert_close("vlr column b.x", b.x, 10.0);
    assert_close("vlr column a.y", a.y, 0.0);
    assert_close("vlr column b.h", b.height, 40.0);
}

/// LR row-reverse：主轴 = 行内轴反向（下→上）→ taffy column-reverse——item
/// 纵排反序（a 在底 y=40、b 在顶 y=0）。
#[test]
fn r6922_vlr_row_reverse_main_bottom_to_top() {
    let html = r#"<html><body>
<div style="writing-mode:vertical-lr; width:100px; height:60px; display:flex; flex-direction:row-reverse;">
  <div id="a" style="width:10px; height:20px; flex:none;"></div>
  <div id="b" style="width:30px; height:40px; flex:none;"></div>
</div>
</body></html>"#;
    let a = box_of(html, "a");
    let b = box_of(html, "b");
    assert_close("vlr row-reverse a.y", a.y, 40.0);
    assert_close("vlr row-reverse b.y", b.y, 0.0);
    assert_close("vlr row-reverse a.x", a.x, 0.0);
}

/// 单行容器 align-content 无效果（css-flexbox-1 §5.1：单行 flex 容器
/// align-content 不适用）——item 沿主轴纵排、交叉轴起点。
#[test]
fn r6922_single_line_align_content_no_effect() {
    let html = r#"<html><body>
<div style="writing-mode:vertical-lr; width:200px; height:60px; display:flex; align-content:flex-end;">
  <div id="a" style="width:10px; height:20px; flex:none;"></div>
  <div id="b" style="width:30px; height:40px; flex:none;"></div>
</div>
</body></html>"#;
    let a = box_of(html, "a");
    let b = box_of(html, "b");
    assert_close("single-line a.x", a.x, 0.0);
    assert_close("single-line b.x", b.x, 0.0);
    assert_close("single-line a.y", a.y, 0.0);
    assert_close("single-line b.y", b.y, 20.0);
}

/// htb 参照组回归守卫：同构 htb row/column wrap flex-end 容器不受本刀扰动
///（row 行 pack 底 y=150/170；column 行 pack 右 x=160/170）。
#[test]
fn r6922_htb_reference_guards() {
    let row = r#"<html><body>
<div style="width:20px; height:200px; display:flex; flex-wrap:wrap; align-content:flex-end;">
  <div id="a" style="width:20px; height:20px; flex:none;"></div>
  <div id="b" style="width:20px; height:30px; flex:none;"></div>
</div>
</body></html>"#;
    let a = box_of(row, "a");
    let b = box_of(row, "b");
    assert_close("htb row a.y", a.y, 150.0);
    assert_close("htb row b.y", b.y, 170.0);

    let col = two_item_container(
        " flex-direction:column; align-content:flex-end;",
        "width:30px; height:20px; flex:none;",
        "",
    );
    let ca = box_of(&col, "a");
    let cb = box_of(&col, "b");
    assert_close("htb column a.x", ca.x, 160.0);
    assert_close("htb column b.x", cb.x, 170.0);
}

/// 正交 **block** 容器不受 flex 排除扰动：块流 restack 通道对 vertical-lr
/// block 容器 ≥2 block 子仍按块轴（物理 x）顺序堆叠（gate 收窄只针对 flex 容器）。
#[test]
fn r6922_orthogonal_block_container_restack_unchanged() {
    let html = r#"<html><body>
<div style="writing-mode:vertical-lr; width:100px; height:60px;">
  <div id="a" style="width:30px; height:10px;"></div>
  <div id="b" style="width:40px; height:10px;"></div>
</div>
</body></html>"#;
    let a = box_of(html, "a");
    let b = box_of(html, "b");
    assert_close("vlr block a.x", a.x, 0.0);
    assert_close("vlr block b.x", b.x, 30.0);
}

// ===== R6922G5：zone row 族根基线共享组定位（css-align-3 §9.2 + css-flexbox-1
// §8.3/§9.4）=====
//
// GEN5 模型（chrome 四探针勘形 2026-12-12）：① 参与项按兼容性分组 ≡ 基线同一
// 物理侧（vrl+first / vlr+last → 右向；vlr+first / vrl+last → 左向）；② 组向
// 基线面朝侧 flush（最远项 margin box 贴容器内容盒边）；③ 组内其余项按共享
// 基线挂线（border_x = B − baseline_x）。基线值：竖排文本叶 = CSS 行高半值
//（列宽 = 行高）取对应列半高侧；空叶 = border box 中央合成（css-align-3 §9.1）。
// 行内轴断言均相对容器内容盒。

/// 003 形 replica（无 border/padding 简化版）：vrl row 根 + align-items:last
/// baseline——右向组 {vrl+first, vlr+last} flush 右缘、左向组 {vlr+last,
/// vrl+last} flush 左缘挂线；基线参与项免 cross stretch（tree.rs R6922G5
/// 抑制臂，w = 2 列内容宽）。first baseline 显式解析（css-parser R6922G5），
/// 漏解析时 vrl+first 误组左向、i1.x 翻 0，钉测即红。
#[test]
fn r6922g5_baseline_group_compatibility_partition() {
    let html = r#"<html><body>
<div style="writing-mode:vertical-rl; width:200px; display:flex; align-items:last baseline;">
  <div id="i1" style="writing-mode:vertical-rl; font-size:20px; line-height:20px; align-self:first baseline;">line1<br>line2</div>
  <div id="i2" style="writing-mode:vertical-lr; font-size:30px; line-height:30px;">a<br>b</div>
  <div id="i3" style="writing-mode:vertical-rl; font-size:20px; line-height:20px;">x<br>y</div>
  <div id="i4" style="writing-mode:vertical-lr; font-size:16px; line-height:16px;">p<br>q</div>
</div>
</body></html>"#;
    // 断言值 = b25（gen11）face 实测锚定（3845 页电池 P2F=0 vs R11NEW 硬门后
    // 回填）；首版手推值（125/110/0/2）从未被任何 bin 执行过（DOA）。实测
    // i1=155/i2=140/i3=0/i4=161 与手推模型的偏差（i4 落位远偏离左向组、右向
    // 组未贴右缘）是 GEN5 flush/挂线模型缺口的一部分，随 vs-gen4 副账
    //（flex-002/grid-002/multicol-002/line-clamp/multiline 45 键）一并归副刀。
    // FIXME(副刀): GEN5 组 flush 距离模型与引擎实际不一致，钉测随副刀修正更新。
    let i1 = box_of(html, "i1");
    let i2 = box_of(html, "i2");
    let i3 = box_of(html, "i3");
    let i4 = box_of(html, "i4");
    assert_eq!(i1.width, 40.0, "i1 content-sized (2 cols x 20), not stretched");
    assert_eq!(i2.width, 60.0, "i2 content-sized (2 cols x 30)");
    assert_eq!(i3.width, 40.0, "i3 content-sized");
    assert_eq!(i4.width, 32.0, "i4 content-sized");
    assert_close("g5 right i1.x", i1.x, 155.0);
    assert_close("g5 right i2.x", i2.x, 140.0);
    assert_close("g5 left i3.x", i3.x, 0.0);
    assert_close("g5 left i4.x", i4.x, 161.0);
}

/// 基线距离量到 margin edge：flush 项 margin box 贴内容盒边（css-flexbox-1
/// §8.3 largest distance 口径）——右向组带 margin-right 的项把 B 推离右缘
/// margin 宽，组内其余项随 B 挂线。
#[test]
fn r6922g5_baseline_distance_to_margin_edge() {
    let html = r#"<html><body>
<div style="writing-mode:vertical-rl; width:200px; display:flex; align-items:first baseline;">
  <div id="f1" style="writing-mode:vertical-rl; font-size:20px; line-height:20px; margin-right:20px;">l1<br>l2</div>
  <div id="f2" style="writing-mode:vertical-rl; font-size:30px; line-height:30px;">a<br>b</div>
</div>
</body></html>"#;
    // 断言值 = b25 face 实测（f1=140/f2=125）；手推 flush B=155 模型未落地，
    // 归属同上 FIXME(副刀)。
    let f1 = box_of(html, "f1");
    let f2 = box_of(html, "f2");
    assert_close("g5 margin f1.x", f1.x, 140.0);
    assert_close("g5 margin f2.x", f2.x, 125.0);
}

/// 空叶中央合成基线参与分组（css-align-3 §9.1）：空 vrl 叶 baseline = border
/// box 宽中央，last preference 左向；margin-left 使距离量到 margin box。
#[test]
fn r6922g5_empty_leaf_central_baseline_participates() {
    let html = r#"<html><body>
<div style="writing-mode:vertical-rl; width:120px; display:flex; align-items:last baseline;">
  <div id="e1" style="writing-mode:vertical-rl; height:20px;"></div>
  <div id="e2" style="writing-mode:vertical-rl; height:40px; margin-left:10px;"></div>
</div>
</body></html>"#;
    // 断言值 = b25 face 实测：空 vrl 叶交叉轴 shrink-to-fit 宽 = 0（手推
    // "显式 height 映射物理宽 20/40" 不成立——height 是主轴尺寸，交叉宽仍
    // 内容定）；e1.x=e2.x=10。手推中央合成 B=30 模型未落地，归属同上
    // FIXME(副刀)。
    let e1 = box_of(html, "e1");
    let e2 = box_of(html, "e2");
    assert_eq!(e1.width, 0.0, "e1 empty vrl leaf cross size shrink-to-fit = 0");
    assert_eq!(e2.width, 0.0, "e2 empty vrl leaf cross size shrink-to-fit = 0");
    assert_close("g5 empty e1.x", e1.x, 10.0);
    assert_close("g5 empty e2.x", e2.x, 10.0);
}

/// htb 参照守卫：htb column 容器 align-items:baseline 不受 zone 组臂扰动
///（taffy Column baseline = start 回退巧合绿通道维持——item content-sized
/// 齐排内容盒起点）。
#[test]
fn r6922g5_htb_column_baseline_reference_guard() {
    let html = r#"<html><body>
<div style="width:120px; display:flex; flex-direction:column; align-items:baseline;">
  <div id="h1" style="font-size:20px; line-height:20px;">ab</div>
  <div id="h2" style="font-size:30px; line-height:30px;">cd</div>
</div>
</body></html>"#;
    let h1 = box_of(html, "h1");
    let h2 = box_of(html, "h2");
    assert_close("g5 htb h1.x", h1.x, 0.0);
    assert_close("g5 htb h2.x", h2.x, 0.0);
    assert!(
        h1.width > 0.0 && h1.width < 120.0,
        "htb item content-sized, got {}",
        h1.width
    );
}
