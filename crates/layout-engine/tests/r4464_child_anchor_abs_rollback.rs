//! R4464：子锚/根锚位移对视口-CB abs 盒的双计回退＋根 extent shrink 锚右 re-domain。
//!
//! 病理链（background-position-vrl-018/020/022，chrome oracle
//! /tmp/zw-p4443/absprobe4437/ 两形探针 2026-12-05）：
//! 1. R4437 normalize 把 vrl/vlr 根盒 auto 宽填满 ICB → taffy shrink 丢弃、
//!    anchor_vrl_root_box delta 恒 0（R5455 abs 回退死）、根盒背景错位（018 红
//!    条落 0..100 裸露）。chrome 定谳：vrl 根 auto 块轴 extent = shrink-to-fit
//!    锚右（HTML=720x0x60x493@780，contents/normal body 两形同值），inline 轴
//!    （物理高）才 fill ICB。本刀移除填满臂，根 shrink 交 taffy＋根锚＋R5455。
//! 2. 11.5 视口重解析按锚定**前**的静态父链原点落位（taffy 交换帧块流 LR 语义
//!    首子贴 content 左缘），R4429/R4438 子锚把静态父移 delta 后 paint walk 沿
//!    静态链累加把 delta 再计入 abs 子终位 → 双计（018 绿条 abs 854 = 435 body
//!    终位 + pre-anchor 存值 419；chrome 427）。本刀新增子锚位移回退
//!    `rollback_icb_abspos_x_after_child_anchor`（R5455 根锚回退链上推广）。
//! 3. anchor 链 `.max(0.0)` 钳制破坏「子锚链 abs 位 = 根锚 delta S 无关」恒等式
//!    （R4437 形 d2 chrome 721：钳 726 / 无钳 721），两对称臂移除。
//!
//! 断言口径：abs_x helper 按 paint/dump walk 累计（abs = parent_abs + padding +
//! border + b.x）——视口绝对坐标即 reftest 可观察量。
use zero_dom::Document;
use zero_layout_engine::types::LayoutBox;
use zero_layout_engine::{LayoutEngine, LayoutResult};

fn compute(html: &str) -> (Document, LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

/// 视口绝对 x（paint walk 累计口径）。
fn abs_x(b: &LayoutBox, doc: &Document, id: &str) -> f32 {
    fn walk(b: &LayoutBox, off_x: f32, doc: &Document, id: &str, out: &mut Option<f32>) {
        let ax = off_x + b.x;
        if out.is_none()
            && b.node_id
                .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
        {
            *out = Some(ax);
        }
        let child_off = ax + b.padding_left + b.border_left;
        for c in &b.children {
            walk(c, child_off, doc, id, out);
        }
    }
    let mut out = None;
    walk(b, 0.0, doc, id, &mut out);
    out.unwrap_or_else(|| panic!("box {id} 不在树"))
}

fn assert_close(label: &str, got: f32, want: f32) {
    assert!((got - want).abs() < 0.5, "{label}: got {got}, want {want}");
}

/// ① 018 形（UA body margin 显式化）：html vrl（无宽）> body margin 8 > 流内
/// 块 357×17 + abs 绿罩 right:273 top:0 100×100%。根 shrink = body margin-box
/// 373 锚右 427；红条（根盒背景物理 left）427..527 恰被绿罩覆盖＝案设计「no
/// red」。chrome oracle（800 折算）：html 427x0x373、body 435x8x357、green 427。
#[test]
fn r4464_vrl_root_shrink_anchor_and_abs_rollback() {
    let (doc, r) = compute(
        r#"<html id="rt" style="writing-mode:vertical-rl;background:red"><body id="bd" style="margin:8px"><div id="fl" style="width:357px;height:17px;background:navy"></div><div id="gn" style="position:absolute;right:273px;top:0;width:100px;height:100%;background:green"></div></body></html>"#,
    );
    assert_close("root w（shrink = body margin-box）", r.root.width, 373.0);
    assert_close("root abs x（锚右）", abs_x(&r.root, &doc, "rt"), 427.0);
    assert_close(
        "body abs x（margin 后贴根 content 右缘）",
        abs_x(&r.root, &doc, "bd"),
        435.0,
    );
    assert_close("流内块 abs x", abs_x(&r.root, &doc, "fl"), 435.0);
    assert_close("绿罩 abs x（双计回退＝427）", abs_x(&r.root, &doc, "gn"), 427.0);
}

/// ② htb noop 控制：同形 htb——根 fill 800、绿罩 11.5 视口解析 427（静态父链
/// 原点 = ICB 原点恰巧正确，无锚定无回退）。
#[test]
fn r4464_htb_page_untouched() {
    let (doc, r) = compute(
        r#"<html id="rt"><body id="bd" style="margin:8px"><div id="gn" style="position:absolute;right:273px;top:0;width:100px;height:100%;background:green"></div></body></html>"#,
    );
    assert_close("htb 根 w（fill）", r.root.width, 800.0);
    assert_close("htb 绿罩 abs x", abs_x(&r.root, &doc, "gn"), 427.0);
    assert_close("htb body abs x", abs_x(&r.root, &doc, "bd"), 8.0);
}

/// ③ margin:0 探针形（chrome 定谳 /tmp/zw-p4443/absprobe4437/absonly.xhtml
/// 800×600：HTML=800x0x**0**x513、BODY=800x0x0x513、gn 427）：无流内子 → 根
/// shrink 0（viv extent Σ 流内子宽）、右锚 800；绿罩 11.5 解析 427（body 静态
/// 链原点 0）＋根锚 delta 800 回退 → 存值 −373、累计 427。
#[test]
fn r4464_vrl_zero_margin_probe_shape() {
    let (doc, r) = compute(
        r#"<html id="rt" style="writing-mode:vertical-rl"><body id="bd" style="margin:0"><div id="gn" style="position:absolute;right:273px;top:0;width:100px;height:100px;background:green"></div></body></html>"#,
    );
    assert_close("root w（无流内子 shrink 0）", r.root.width, 0.0);
    assert_close("root abs x（右锚）", abs_x(&r.root, &doc, "rt"), 800.0);
    assert_close("body abs x", abs_x(&r.root, &doc, "bd"), 800.0);
    assert_close("绿罩 abs x", abs_x(&r.root, &doc, "gn"), 427.0);
}

/// ④ vlr 对称：根 shrink 0 左锚（vlr 块流左起无根锚位移），绿罩 427（11.5 对
/// 静态父链原点 0 解析即正确，无回退）。
#[test]
fn r4464_vlr_root_shrink_left_anchor() {
    let (doc, r) = compute(
        r#"<html id="rt" style="writing-mode:vertical-lr"><body id="bd" style="margin:0"><div id="gn" style="position:absolute;right:273px;top:0;width:100px;height:100px;background:green"></div></body></html>"#,
    );
    assert_close("vlr root w（shrink 0）", r.root.width, 0.0);
    assert_close("vlr root abs x（左锚）", abs_x(&r.root, &doc, "rt"), 0.0);
    assert_close("vlr body abs x", abs_x(&r.root, &doc, "bd"), 0.0);
    assert_close("vlr 绿罩 abs x", abs_x(&r.root, &doc, "gn"), 427.0);
}

/// ⑤ 组合形（根锚 delta 600 ＋ 子锚 delta 100 双双非零，两回退复合）：html vrl >
/// body display:contents > d1{100², 内含 abs 绿罩 right:50} + d2{100²}。根
/// shrink 200@600；d1 taffy 0 → 锚 100（dx 100，R4464 子锚回退）；根锚 dx 600
///（R5455 回退）。绿罩 11.5 解析 650（d1 taffy 原点 0），回退 650−100−600 =
/// −50，累计 600+100−50 = 650 = chrome（右缘贴 800−50）。d2 局部 0 → abs 600。
#[test]
fn r4464_root_and_child_anchor_rollbacks_compose() {
    let (doc, r) = compute(
        r#"<html id="rt" style="writing-mode:vertical-rl"><body style="display:contents;margin:0"><div id="d1" style="width:100px;height:100px;background:#eee"><div id="gn" style="position:absolute;right:50px;top:0;width:100px;height:100px;background:green"></div></div><div id="d2" style="width:100px;height:100px;background:#ccc"></div></body></html>"#,
    );
    assert_close("root w", r.root.width, 200.0);
    assert_close("root abs x", abs_x(&r.root, &doc, "rt"), 600.0);
    assert_close("d1 abs x（锚后右列）", abs_x(&r.root, &doc, "d1"), 700.0);
    assert_close("d2 abs x（左列）", abs_x(&r.root, &doc, "d2"), 600.0);
    assert_close("绿罩 abs x（两回退复合）", abs_x(&r.root, &doc, "gn"), 650.0);
}
