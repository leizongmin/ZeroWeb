//! R6918 钉测：水平域 flex abspos 全 auto inset 子静态位对齐族勘形刀。
//! 语料 css-flexbox-1/abspos/{align-self,justify-content}-00{1..8}＋rtl-00{1..4}
//! ＋vertWM-00{1..4}（css-flexbox-1 §4.1 唯一 item 求位；css-align-3 §5.3
//! start/end=flow-relative、left/right=物理边；§3.4 self-*按子自身 WM/direction；
//! css-writing-modes-3 §6.1 垂直行内基方向 rtl 反转；css-flexbox-1 §8.5
//! last baseline 基线共享不可行→flex-end 回退）。
//! HTB 侧断言 taffy abspos 臂（无 border/padding 容器，坐标即内容盒原点偏移）；
//! vertWM 侧断言 R6915 postprocess 通道（与 r6917 同形：border 1px＋padding
//! 1px 2px，want 坐标已含补偿，容器 content big 16×10／small 4×2、子 8×6）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;

fn layout(html: &str, css: &str) -> (zero_dom::Document, crate::engine::LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    (doc, result)
}

fn find_box(root: &LayoutBox, node_id: zero_dom::NodeId) -> Option<&LayoutBox> {
    let mut stack = vec![root];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(node_id) {
            return Some(b);
        }
        stack.extend(b.children.iter());
    }
    None
}

/// HTB 形：无 border/padding flex 容器（CB 本体）＋单 abspos 子。
/// `child_css` 追加子声明（align-self / direction / writing-mode）。
#[allow(clippy::too_many_arguments)]
fn assert_htb(
    flow: &str,
    jc: &str,
    ai: &str,
    child_css: &str,
    container_css: &str,
    want_x: f32,
    want_y: f32,
    what: &str,
) {
    let html = r#"<html><head></head><body>
<div id="c"><div id="a"></div></div>
</body></html>"#;
    let css = format!(
        "body {{ margin: 0; }}\n#c {{ display: flex; position: relative; flex-flow: {flow}; justify-content: {jc}; align-items: {ai}; width: 16px; height: 10px; {container_css} }}\n#a {{ position: absolute; width: 8px; height: 6px; {child_css} }}"
    );
    let (doc, result) = layout(html, &css);
    let node = doc
        .get_element_by_id("a")
        .unwrap_or_else(|| panic!("{what}: 子元素应存在"));
    let b = find_box(&result.root, node).unwrap_or_else(|| panic!("{what}: 子盒应存在"));
    assert!(
        (b.x - want_x).abs() < 0.5 && (b.y - want_y).abs() < 0.5,
        "{what}: 期望 ({want_x},{want_y})，实际 ({},{})",
        b.x,
        b.y
    );
}

/// vertWM 形：与 r6917 同构（writing-mode:{wm}、border 1px、padding 1px 2px）。
#[allow(clippy::too_many_arguments)]
fn assert_vertwm(
    wm: &str,
    flow: &str,
    jc: &str,
    ai: &str,
    child_css: &str,
    cw: f32,
    ch: f32,
    want_x: f32,
    want_y: f32,
    what: &str,
) {
    let html = r#"<html><head></head><body>
<div id="c"><div id="a"></div></div>
</body></html>"#;
    let css = format!(
        "body {{ margin: 0; }}\n#c {{ display: flex; position: relative; flex-flow: {flow}; writing-mode: {wm}; justify-content: {jc}; align-items: {ai}; padding: 1px 2px; border: 1px solid black; width: {cw}px; height: {ch}px; }}\n#a {{ position: absolute; width: 8px; height: 6px; {child_css} }}"
    );
    let (doc, result) = layout(html, &css);
    let node = doc
        .get_element_by_id("a")
        .unwrap_or_else(|| panic!("{what}: 子元素应存在"));
    let b = find_box(&result.root, node).unwrap_or_else(|| panic!("{what}: 子盒应存在"));
    assert!(
        (b.x - want_x).abs() < 0.5 && (b.y - want_y).abs() < 0.5,
        "{what}: 期望 ({want_x},{want_y})，实际 ({},{})",
        b.x,
        b.y
    );
}

// ===== align-self-002 形：row wrap-reverse，start/end/baseline 不随翻边 =====
#[test]
fn r6918_row_wrap_reverse_start_unflipped() {
    // 语料 002：start data-offset-y=1 ⇒ y=0（flow 起点＝顶，不翻）
    assert_htb(
        "row wrap-reverse",
        "normal",
        "normal",
        "align-self: start",
        "",
        0.0,
        0.0,
        "row wrap-reverse start",
    );
}
#[test]
fn r6918_row_wrap_reverse_end_unflipped() {
    // end→交叉正向终点＝底 y=10−6=4（不翻）
    assert_htb(
        "row wrap-reverse",
        "normal",
        "normal",
        "align-self: end",
        "",
        0.0,
        4.0,
        "row wrap-reverse end",
    );
}
#[test]
fn r6918_row_wrap_reverse_baseline_unflipped() {
    // baseline 不可行回退 start＝顶
    assert_htb(
        "row wrap-reverse",
        "normal",
        "normal",
        "align-self: baseline",
        "",
        0.0,
        0.0,
        "row wrap-reverse baseline",
    );
}
#[test]
fn r6918_row_wrap_reverse_flex_start_flipped() {
    // flex-start=flex-relative：wrap-reverse 翻后交叉起点＝底 y=4（语料 002）
    assert_htb(
        "row wrap-reverse",
        "normal",
        "normal",
        "align-self: flex-start",
        "",
        0.0,
        4.0,
        "row wrap-reverse flex-start",
    );
}
#[test]
fn r6918_row_wrap_reverse_flex_end_flipped() {
    // flex-end 翻后交叉终点＝顶 y=0
    assert_htb(
        "row wrap-reverse",
        "normal",
        "normal",
        "align-self: flex-end",
        "",
        0.0,
        0.0,
        "row wrap-reverse flex-end",
    );
}

// ===== align-self-001 形：row nowrap 新关键字 =====
#[test]
fn r6918_row_self_start() {
    // 交叉轴垂直=子块轴（htb 上→下）：self-start=顶
    assert_htb(
        "row",
        "normal",
        "normal",
        "align-self: self-start",
        "",
        0.0,
        0.0,
        "row self-start",
    );
}
#[test]
fn r6918_row_self_end() {
    assert_htb(
        "row",
        "normal",
        "normal",
        "align-self: self-end",
        "",
        0.0,
        4.0,
        "row self-end",
    );
}
#[test]
fn r6918_row_last_baseline_falls_back_end() {
    // css-flexbox-1 §8.5＋css-align-3 §5.3：last baseline 不可行→**容器
    // flow-relative end**（taffy End 臂，非 FlexEnd——见 wrap-reverse 钉测）
    assert_htb(
        "row",
        "normal",
        "normal",
        "align-self: last baseline",
        "",
        0.0,
        4.0,
        "row last baseline",
    );
}
#[test]
fn r6918_row_wrap_reverse_last_baseline_unflipped() {
    // 语料 002/004：wrap-reverse 下 last baseline→交叉 flow 终点=底 y=4
    //（FlexEnd 映射会翻到顶 y=0——b8 首代残红 8 cell 定谳后改 End 映射）
    assert_htb(
        "row wrap-reverse",
        "normal",
        "normal",
        "align-self: last baseline",
        "",
        0.0,
        4.0,
        "row wrap-reverse last baseline",
    );
}
#[test]
fn r6918_colrev_wrap_reverse_last_baseline_unflipped() {
    // 语料 006/008：column-reverse wrap-reverse 下 last baseline→行内终点=右
    // x=8；主轴 column-reverse flex-start=底（offset-y=5⇒y=4）
    assert_htb(
        "column-reverse wrap-reverse",
        "normal",
        "normal",
        "align-self: last baseline",
        "",
        8.0,
        4.0,
        "col-reverse wrap-reverse last baseline",
    );
}

// ===== justify-content-003/004 形：row-reverse flow-relative start/end＋物理 left/right =====
#[test]
fn r6918_row_reverse_jc_start_flow_left() {
    // 语料 003：start→左（容器行内起点，非 flex 主起点=右）
    assert_htb(
        "row-reverse",
        "start",
        "normal",
        "",
        "",
        0.0,
        0.0,
        "row-reverse jc start",
    );
}
#[test]
fn r6918_row_reverse_jc_end_flow_right() {
    assert_htb("row-reverse", "end", "normal", "", "", 8.0, 0.0, "row-reverse jc end");
}
#[test]
fn r6918_row_reverse_jc_left_physical() {
    // left=物理左（row 与 row-reverse 同）
    assert_htb("row-reverse", "left", "normal", "", "", 0.0, 0.0, "row-reverse jc left");
}
#[test]
fn r6918_row_reverse_jc_right_physical() {
    assert_htb(
        "row-reverse",
        "right",
        "normal",
        "",
        "",
        8.0,
        0.0,
        "row-reverse jc right",
    );
}

// ===== justify-content-rtl-001 形：rtl 行容器 =====
#[test]
fn r6918_rtl_row_jc_start_right() {
    // rtl 行内起点=右缘
    assert_htb(
        "row",
        "start",
        "normal",
        "",
        "direction: rtl;",
        8.0,
        0.0,
        "rtl row jc start",
    );
}
#[test]
fn r6918_rtl_row_jc_end_left() {
    assert_htb(
        "row",
        "end",
        "normal",
        "",
        "direction: rtl;",
        0.0,
        0.0,
        "rtl row jc end",
    );
}
#[test]
fn r6918_rtl_row_jc_left_physical_left() {
    // left=物理左，与 direction 无关（语料 rtl-001 left→左缘）
    assert_htb(
        "row",
        "left",
        "normal",
        "",
        "direction: rtl;",
        0.0,
        0.0,
        "rtl row jc left",
    );
}

// ===== align-self-005 形：column self-*（交叉轴水平=子行内轴） =====
#[test]
fn r6918_column_self_start_left() {
    assert_htb(
        "column",
        "normal",
        "normal",
        "align-self: self-start",
        "",
        0.0,
        0.0,
        "column self-start",
    );
}
#[test]
fn r6918_column_self_end_right() {
    assert_htb(
        "column",
        "normal",
        "normal",
        "align-self: self-end",
        "",
        8.0,
        0.0,
        "column self-end",
    );
}

// ===== align-self-rtl-003/004 形：rtl 列容器 self-*按子自身 direction =====
#[test]
fn r6918_rtl_col_child_rtl_self_start_right() {
    // 子继承容器 rtl：行内起点=右（语料 rtl-003）
    assert_htb(
        "column",
        "normal",
        "normal",
        "align-self: self-start",
        "direction: rtl;",
        8.0,
        0.0,
        "rtl col inherit self-start",
    );
}
#[test]
fn r6918_rtl_col_child_ltr_self_start_left() {
    // 子 direction:ltr：行内起点=左（语料 rtl-004——self-*与容器无关）
    assert_htb(
        "column",
        "normal",
        "normal",
        "align-self: self-start; direction: ltr;",
        "direction: rtl;",
        0.0,
        0.0,
        "rtl col ltr self-start",
    );
}
#[test]
fn r6918_rtl_col_child_ltr_self_end_right() {
    assert_htb(
        "column",
        "normal",
        "normal",
        "align-self: self-end; direction: ltr;",
        "direction: rtl;",
        8.0,
        0.0,
        "rtl col ltr self-end",
    );
}
#[test]
fn r6918_rtl_col_child_rtl_self_end_left() {
    assert_htb(
        "column",
        "normal",
        "normal",
        "align-self: self-end",
        "direction: rtl;",
        0.0,
        0.0,
        "rtl col inherit self-end",
    );
}
#[test]
fn r6918_rtl_col_start_inline_right() {
    // start=容器交叉轴行内起点：rtl 列=右
    assert_htb(
        "column",
        "normal",
        "normal",
        "align-self: start",
        "direction: rtl;",
        8.0,
        0.0,
        "rtl col start",
    );
}

// ===== justify-content-005 形：垂直主轴 left/right 按 start 回退 =====
#[test]
fn r6918_column_jc_left_falls_back_top() {
    assert_htb("column", "left", "normal", "", "", 0.0, 0.0, "column jc left");
}
#[test]
fn r6918_column_jc_right_also_top() {
    // 语料 005..008：right 亦落块轴起点（顶）
    assert_htb("column", "right", "normal", "", "", 0.0, 0.0, "column jc right");
}

// ===== vertWM helper 侧（R6915 通道）：§3.4 子 WM/direction 解析 =====
#[test]
fn r6918_vrl_row_self_start_child_vrl() {
    // vertWM-001：子继承 vrl，交叉水平=子块轴（rl 右→左）→self-start=右
    assert_vertwm(
        "vertical-rl",
        "row",
        "normal",
        "normal",
        "align-self: self-start;",
        16.0,
        10.0,
        8.0,
        0.0,
        "vrl row self-start vrl child",
    );
}
#[test]
fn r6918_vrl_row_self_end_child_vrl() {
    // 语料 001 self-end：子块终点=左 x=0
    assert_vertwm(
        "vertical-rl",
        "row",
        "normal",
        "normal",
        "align-self: self-end;",
        16.0,
        10.0,
        0.0,
        0.0,
        "vrl row self-end vrl child",
    );
}
#[test]
fn r6918_vrl_row_self_start_child_htb() {
    // vertWM-002：子 htb，交叉水平=子行内轴（ltr 左→右）→self-start=左
    assert_vertwm(
        "vertical-rl",
        "row",
        "normal",
        "normal",
        "align-self: self-start; writing-mode: horizontal-tb;",
        16.0,
        10.0,
        0.0,
        0.0,
        "vrl row self-start htb child",
    );
}
#[test]
fn r6918_vrl_col_self_end_child_vrl() {
    // vertWM-003：column，交叉垂直=子行内轴（vrl ltr 上→下）→self-end=底
    assert_vertwm(
        "vertical-rl",
        "column",
        "normal",
        "normal",
        "align-self: self-end;",
        16.0,
        10.0,
        8.0,
        4.0,
        "vrl col self-end vrl child",
    );
}
#[test]
fn r6918_vrl_col_self_start_child_vlr_rtl() {
    // vertWM-004：子 vertical-lr＋direction:rtl——行内基方向反转为下→上
    //（css-writing-modes-3 §6.1）→self-start=底 y=4
    assert_vertwm(
        "vertical-rl",
        "column",
        "normal",
        "normal",
        "align-self: self-start; writing-mode: vertical-lr; direction: rtl;",
        16.0,
        10.0,
        8.0,
        4.0,
        "vrl col self-start vlr rtl child",
    );
}

// ===== vertWM helper 侧：justify left/right 物理映射 =====
#[test]
fn r6918_vrl_row_jc_left_inline_start_top() {
    // vertWM-001：物理垂直主轴 left→行内起点=顶 y=0
    assert_vertwm(
        "vertical-rl",
        "row",
        "left",
        "normal",
        "",
        16.0,
        10.0,
        8.0,
        0.0,
        "vrl row jc left",
    );
}
#[test]
fn r6918_vrl_row_jc_right_inline_end_bottom() {
    // 语料 vertWM-001 right→BOTTOM（=main_end）y=4
    assert_vertwm(
        "vertical-rl",
        "row",
        "right",
        "normal",
        "",
        16.0,
        10.0,
        8.0,
        4.0,
        "vrl row jc right",
    );
}
#[test]
fn r6918_vrl_col_jc_left_physical() {
    // vertWM-002：水平主轴（块轴 rl）left=物理左 x=0
    assert_vertwm(
        "vertical-rl",
        "column",
        "left",
        "normal",
        "",
        16.0,
        10.0,
        0.0,
        0.0,
        "vrl col jc left",
    );
}
#[test]
fn r6918_vrl_col_jc_right_physical() {
    assert_vertwm(
        "vertical-rl",
        "column",
        "right",
        "normal",
        "",
        16.0,
        10.0,
        8.0,
        0.0,
        "vrl col jc right",
    );
}

// ===== vertWM helper 侧：wrap-reverse flow 快照（start/end 不翻、flex 族翻） =====
#[test]
fn r6918_vrl_row_wrap_reverse_start_unflipped() {
    // row vrl 正向交叉起点=右；wrap-reverse 后 start 仍=右（flow-relative）
    assert_vertwm(
        "vertical-rl",
        "row wrap-reverse",
        "normal",
        "normal",
        "align-self: start;",
        16.0,
        10.0,
        8.0,
        0.0,
        "vrl row wrap-reverse start",
    );
}
#[test]
fn r6918_vrl_row_wrap_reverse_end_unflipped() {
    // end=交叉正向终点=左，不随翻边
    assert_vertwm(
        "vertical-rl",
        "row wrap-reverse",
        "normal",
        "normal",
        "align-self: end;",
        16.0,
        10.0,
        0.0,
        0.0,
        "vrl row wrap-reverse end",
    );
}
#[test]
fn r6918_vrl_row_wrap_reverse_flex_start_flipped() {
    // flex-start=flex-relative：翻后交叉起点=左 x=0
    assert_vertwm(
        "vertical-rl",
        "row wrap-reverse",
        "normal",
        "normal",
        "align-self: flex-start;",
        16.0,
        10.0,
        0.0,
        0.0,
        "vrl wrap-reverse flex-start",
    );
}
#[test]
fn r6918_vrl_row_wrap_reverse_flex_end_flipped() {
    // flex-end 翻后交叉终点=右 x=8
    assert_vertwm(
        "vertical-rl",
        "row wrap-reverse",
        "normal",
        "normal",
        "align-self: flex-end;",
        16.0,
        10.0,
        8.0,
        0.0,
        "vrl wrap-reverse flex-end",
    );
}
