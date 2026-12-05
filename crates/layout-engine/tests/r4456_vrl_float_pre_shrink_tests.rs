//! R4456：htb 父内 vertical-rl float 的 shrink-to-fit 前置臂——先于 step 5 float 定位。
//!
//! spec（css-writing-modes-3 §7.1／CSS2 §10.3.5 shrink-to-fit）：htb 容器内 vrl
//! float 无显式 width 时，块轴跨度 = Σ 子列宽 + 纵向 frame（auto 收缩）。旧链
//! R5368 域门把 vertical float 排除在 shrink-to-fit 之外，float 以 taffy 转置全宽
//! 进入 step 5 earliest-fit，被判「放不下」逐个下探 = x 全同、y 阶梯堆叠；5.5
//! shrink_vertical_blocks_to_content 事后缩宽但无人重锚（chrome oracle
//! /tmp/zw-p4443/oracle-float/vrl006.html，2026-12-05：横向 +x 累积、y 齐平）。
//!
//! 修码：`shrink_vrl_floats_pre_position`（float_positioning.rs，管线 5a.1b）——
//! width-write-only 前置臂（自带 extent 计算＋finite 守卫；不复用
//! shrink_vertical_blocks_to_content，其 R4194 右锚平移遇 vrl float NaN border
//! junk 会把子 x 全污染成 NaN——挂账域）。域门收 VerticalRl 且非 sideways；
//! kill-switch `ZW_VRL_FLOAT_STF_PRE=0`（见 r4456_vrl_float_pre_shrink_kill_switch.rs）。
//! 注：vrl float 子列 h=inf／border NaN 为 taffy 转置未映射侧既有 junk（旧码同在），
//! 不属本刀，挂账。

use zero_layout_engine::{LayoutEngine, LayoutResult};

fn compute(html: &str) -> (zero_dom::Document, LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

fn floats<'a>(
    b: &'a zero_layout_engine::types::LayoutBox,
    doc: &zero_dom::Document,
) -> Vec<&'a zero_layout_engine::types::LayoutBox> {
    let mut hit = Vec::new();
    if b.node_id
        .is_some_and(|nid| doc.get_attribute(nid, "class").as_deref() == Some("f"))
    {
        hit.push(b);
    }
    for c in &b.children {
        hit.extend(floats(c, doc));
    }
    hit
}

fn assert_close(label: &str, got: f32, want: f32) {
    assert!((got - want).abs() < 0.5, "{label}: got {got}, want {want}");
}

const COL: &str = r#"<div style="width:20px;height:120px;background:navy"></div>"#;

/// ① oracle 形（float 显式 width:100，oracle vrl006.html 前三个 float）：definite
/// width 不入 Σ 臂（显式值权威）——既有正确形零扰动。chrome 真值 border-box 外宽
/// 120（显式 content 100 + 左框 20），earliest-fit 以外宽步进 x=0/120/240/360、
/// y 齐平（oracle f0..f3 = 0x0x120x160 … 360x0x140x160）。
#[test]
fn r4456_explicit_width_float_noop_control() {
    let float = format!(
        r#"<div class="f" style="float:left;writing-mode:vertical-rl;width:100px;border-top:20px solid blue;border-left:20px solid blue;border-bottom:20px solid blue">{COL}{COL}{COL}{COL}</div>"#
    );
    let html = format!(r#"<html><body style="margin:0">{f}{f}{f}{f}</body></html>"#, f = float);
    let (_doc, r) = compute(&html);
    let fs = floats(&r.root, &_doc);
    assert_eq!(fs.len(), 4, "4 个 float 在树");
    for (i, f) in fs.iter().enumerate() {
        assert_close(&format!("f{i} x (外宽 120 累积)"), f.x, 120.0 * i as f32);
        assert_close(&format!("f{i} y (齐平)"), f.y, 0.0);
        assert_close(&format!("f{i} w (border-box 100+左框 20)"), f.width, 120.0);
    }
}

/// ② 真案形（vrl-006：float 无 width、子列块 div）：Σ 口径臂收宽 100（Σ 列宽 80 +
/// frame 20），step 5 earliest-fit 横向放置 x=0/100/200/300、y 齐平；float 内子列
/// 右→左（vrl 列序）60/40/20/0。
#[test]
fn r4456_auto_width_float_shrinks_then_progresses() {
    let float = |cols: &str| {
        format!(
            r#"<div class="f" style="float:left;writing-mode:vertical-rl;border-top:20px solid blue;border-left:20px solid blue;border-bottom:20px solid blue">{cols}</div>"#
        )
    };
    let html = format!(
        r#"<html><body style="margin:0">{}{}{}{}</body></html>"#,
        float(&COL.repeat(4)),
        float(&COL.repeat(4)),
        float(&COL.repeat(4)),
        float(&COL.repeat(4)),
    );
    let (_doc, r) = compute(&html);
    let fs = floats(&r.root, &_doc);
    assert_eq!(fs.len(), 4, "4 个 float 在树");
    for (i, f) in fs.iter().enumerate() {
        assert_close(&format!("f{i} w (前置收缩 80+20)"), f.width, 100.0);
        assert_close(&format!("f{i} x (+100 累积)"), f.x, 100.0 * i as f32);
        assert_close(&format!("f{i} y (齐平不阶梯)"), f.y, 0.0);
        // vrl 列序右→左：子 x = 60/40/20/0（内容宽 80 − 自宽 20 − 已占列）。
        for (j, c) in f.children.iter().enumerate() {
            assert_close(&format!("f{i} col{j} x (右→左)"), c.x, 60.0 - 20.0 * j as f32);
        }
    }
}

/// ③ 真案文本形（NaN frame 域）：wpt 真案 vrl-006 的树形（float 无 width、子列为
/// 文本块）下 taffy 转置把 LayoutBox 的 border/padding 字段污染成 NaN（SIGMA2 插桩
/// 实证 pl+pr+bl+br=NaN → preferred=NaN.max(0)=0 → used=0 恒不写、y 阶梯保留）——
/// Σ 臂 frame 须从 ComputedStyle 取（计算值恒 finite，style none/hidden → 0）。
/// 行高 20px（font-size:20px + line-height:20px）→ 子列宽 20 ×4 = Σ 80，收宽
/// 100（80+左框 20）、earliest-fit 横向步进 x=100i、y 齐平。旧链（kill-switch 或
/// 无臂）此形下 x 步进 40 或 y 阶梯，均与本断言失配。
#[test]
fn r4456_text_columns_float_style_frame() {
    let col = r#"<div>eeee&nbsp;&nbsp;</div>"#;
    let float = |cols: &str| {
        format!(
            r#"<div class="f" style="float:left;writing-mode:vertical-rl;font-size:20px;line-height:20px;border-top:20px solid blue;border-left:20px solid blue;border-bottom:20px solid blue">{cols}</div>"#
        )
    };
    let html = format!(
        r#"<html><body style="margin:0">{}{}{}{}</body></html>"#,
        float(&col.repeat(4)),
        float(&col.repeat(4)),
        float(&col.repeat(4)),
        float(&col.repeat(4)),
    );
    let (_doc, r) = compute(&html);
    let fs = floats(&r.root, &_doc);
    assert_eq!(fs.len(), 4, "4 个 float 在树");
    for (i, f) in fs.iter().enumerate() {
        assert_close(&format!("f{i} w (Σ 行高列 80+左框 20)"), f.width, 100.0);
        assert_close(&format!("f{i} x (+100 累积)"), f.x, 100.0 * i as f32);
        assert_close(&format!("f{i} y (齐平)"), f.y, 0.0);
    }
}
