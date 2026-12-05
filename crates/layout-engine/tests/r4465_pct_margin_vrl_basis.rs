//! R4465：竖排包含块 margin/padding 百分比基刀（css-writing-modes-3 §7.2 /
//! css-logical-1 §5.1）——包含块书写模式为竖排（inline 轴＝物理高）时，物理四侧
//! margin/padding 百分比按包含块 content-box 物理高解析（htb 默认＝宽，CSS2
//! §10.3.3）。
//!
//! chrome oracle（/tmp/zw-p4443/pmprobe/ 2026-12-05，chrome 157 --headless=new
//! --virtual-time-budget=3000 --dump-dom data-r 法，800×600）：vrl outer
//! height:160 内 mt/ml/pt 25% 全解 40（=25%×160），非旧 ICB 宽基 200。
//! 真案 percent-margin-vrl-004 全盒 rect 与 chrome 逐位吻合（outer 8,50,206,165
//! / foo 111,73 / bar 61,142）。
//!
//! 残差挂账（本刀域外，见 run.md）：ml25 kid 的 block-end margin（物理 left）
//! 被塌穿 pass 归到父 margin-top（chrome kid y=0，ZW y=40，修复前同形 200）；
//! pt25 kid 显式 height:50 被拉伸为 content 160（chrome border-box 90，ZW 200）。
use zero_dom::Document;
use zero_layout_engine::LayoutResult;
use zero_style_system::StyleSystem;

/// 按 id 找盒的视口绝对 rect（x/y/w/h）——自根累加偏移（含 frame）。
fn rect_of(doc: &Document, id: &str, r: &LayoutResult) -> (f32, f32, f32, f32) {
    fn walk(
        b: &zero_layout_engine::types::LayoutBox,
        off_x: f32,
        off_y: f32,
        doc: &Document,
        id: &str,
        out: &mut Option<(f32, f32, f32, f32)>,
    ) {
        let ax = off_x + b.x;
        let ay = off_y + b.y;
        if out.is_none()
            && b.node_id
                .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
        {
            *out = Some((ax, ay, b.width, b.height));
        }
        let child_off_x = ax + b.padding_left + b.border_left;
        let child_off_y = ay + b.padding_top + b.border_top;
        for c in &b.children {
            walk(c, child_off_x, child_off_y, doc, id, out);
        }
    }
    let mut out = None;
    walk(&r.root, 0.0, 0.0, doc, id, &mut out);
    out.unwrap_or_else(|| panic!("box {id} 不在树"))
}

fn compute(html: &str) -> LayoutResult {
    let doc: Document = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    engine.compute(&doc, &styles)
}

/// 真案钉：percent-margin-vrl-004 同形 DOM（body UA margin 8 + p 16 塌穿链），
/// chrome oracle 逐位真值——vrl outer 内百分比 margin 按物理高 160 解析
///（foo mt 12.5%=20 / mr 31.25%=50；bar mt 55.625%=89 / ml 31.25%=50），
/// restack 后 RTL 列序与容器 extent＝chrome。
#[test]
fn r4465_pm004_real_case_matches_chrome() {
    // 样式内联（StyleSystem::compute_styles 不读 <style> author 表；同 r4464 工艺）。
    let html = r#"<html><body>
<p>Test passes if there are 2 <strong>identical</strong> blue rectangles.</p>
<div id="outer" style="background-color:blue;border-top:3px solid blue;border-right:3px solid blue;border-bottom:2px solid blue;border-left:3px solid blue;height:160px;writing-mode:vertical-rl"><div id="foo" style="background-color:yellow;height:50px;width:50px;margin-bottom:0%;margin-left:0%;margin-right:31.25%;margin-top:12.5%"></div><div id="bar" style="background-color:yellow;height:50px;width:50px;margin-bottom:0%;margin-left:31.25%;margin-right:0%;margin-top:55.625%"></div></div>
</body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    // chrome（window-size 800×600）：outer rect (8,50,206,165)、foo (111,73)、
    // bar (61,142)。foo/bar 互为镜像列位（RTL 列序），margin 值含 p/UA 链无关。
    let outer = rect_of(&doc, "outer", &r);
    assert!(
        (outer.0 - 8.0).abs() < 0.5 && (outer.1 - 50.0).abs() < 0.5,
        "outer pos {:?} != chrome (8,50)",
        outer
    );
    assert!(
        (outer.2 - 206.0).abs() < 0.5 && (outer.3 - 165.0).abs() < 0.5,
        "outer size {:?} != chrome 206×165（3+50+50+50+3 列 Σ＋3+160+2 行）",
        outer
    );
    let foo = rect_of(&doc, "foo", &r);
    assert!(
        (foo.0 - 111.0).abs() < 0.5 && (foo.1 - 73.0).abs() < 0.5,
        "foo pos {:?} != chrome (111,73)（mt 12.5%×160=20：50+3+20=73）",
        foo
    );
    let bar = rect_of(&doc, "bar", &r);
    assert!(
        (bar.0 - 61.0).abs() < 0.5 && (bar.1 - 142.0).abs() < 0.5,
        "bar pos {:?} != chrome (61,142)（mt 55.625%×160=89：53+89=142）",
        bar
    );
}

/// 探针钉 mt25：vrl outer height:160，kid margin-top 25% → 物理 40（chrome kid
/// rect (0,40)；旧基＝ICB 宽 800 → 200）。容器 extent 50（单列 shrink）。
#[test]
fn r4465_mt25_resolves_on_cb_height() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="height:160px;writing-mode:vertical-rl;background:#eee"><div id="k" style="width:50px;height:50px;background:blue;margin-top:25%"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);
    let kid = rect_of(&doc, "k", &r);
    assert!(
        (kid.0 - 0.0).abs() < 0.5 && (kid.1 - 40.0).abs() < 0.5,
        "mt25 kid {:?} != chrome (0,40)（25%×160=40，非宽基 200）",
        kid
    );
}

/// 探针钉 ml25：vrl outer，kid margin-left 25% → 物理 40；容器 shrink extent
/// 90（=40+50，R4440 正交单子臂经本刀放闸后接管）。kid x=40 与 chrome 一致；
/// y 残差（40 vs chrome 0）系塌穿 pass 侧别映射旧账，不钉。
#[test]
fn r4465_ml25_resolves_on_cb_height() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="height:160px;writing-mode:vertical-rl;background:#eee"><div id="k" style="width:50px;height:50px;background:blue;margin-left:25%"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);
    let kid = rect_of(&doc, "k", &r);
    assert!(
        (kid.0 - 40.0).abs() < 0.5,
        "ml25 kid x {:?} != chrome 40（25%×160=40，非宽基 200）",
        kid
    );
    let outer = rect_of(&doc, "o", &r);
    assert!(
        (outer.2 - 90.0).abs() < 0.5,
        "ml25 outer w {:?} != chrome 90（kid margin-box 40+50）",
        outer
    );
}

/// 探针钉 pt25：vrl outer，kid padding-top 25% → 物理 40，kid border-box 原位
/// (0,0)（chrome 真值）；容器 extent 50。kid 高度残差（content 被 fill 为 160）
/// 系 §7.1 行内 extent 域旧账，不钉。
#[test]
fn r4465_pt25_resolves_on_cb_height() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="height:160px;writing-mode:vertical-rl;background:#eee"><div id="k" style="width:50px;height:50px;background:blue;padding-top:25%"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);
    let kid = rect_of(&doc, "k", &r);
    assert!(
        (kid.0 - 0.0).abs() < 0.5 && (kid.1 - 0.0).abs() < 0.5,
        "pt25 kid {:?} != chrome (0,0)（padding 不推 border-box；pt 25%×160=40）",
        kid
    );
}

/// htb noop 控制：同 mt25 DOM 去掉 writing-mode → 百分比基维持 CSS2 §10.3.3
/// 宽基（25%×800=200，父_first 子顶 margin 塌穿归父）。基臂不得扰动 htb 域。
#[test]
fn r4465_htb_control_basis_unchanged() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="height:160px;background:#eee"><div id="k" style="width:50px;height:50px;background:blue;margin-top:25%"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);
    let kid = rect_of(&doc, "k", &r);
    assert!(
        (kid.0 - 0.0).abs() < 0.5 && (kid.1 - 200.0).abs() < 0.5,
        "htb 控制 kid {:?} 应 (0,200)（25%×800 宽基语义不变）",
        kid
    );
}
