//! R5471：正交流 sizing 钉（css-writing-modes-3 §7.3 orthogonal-auto＋
//! CSS2 §8.3 margin % 基）——WPT sizing-orthogonal-percentage-margin-001..008
//! 全族案体同构（class→id、余逐字节同构：border thick、Ahem 字号、案体
//! 文本、body 默认 margin）。
//!
//! 病理（修复前）：R5462 % margin 按 0 解析（全族 margin:10% 全错）；
//! orthog_reverse_extent_child 行内轴无 fit-content 约束（自由值 575/1150
//! 不按 htb 父物理 content 高断列）。规则：% 基=CB 自身 wm 的行内尺寸
//! （htb→物理宽、vertical→物理高）；正交流元素行内轴可用尺寸=CB 该物理
//! 向 content 尺寸−行内轴 margins；约束域盒行内尺寸=约束值本体（IFC 断列
//! 末列溢出余量不入盒）。案注释自固化真值免 chrome oracle。
//!
//! kill-switch：修① `ZW_ORTHO_BLOCK_STF=0`、修② `ZW_ORTHO_REVERSE_EXTENT=0`
//! ——见 r5471_orthogonal_sizing_kill.rs。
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
        let cx = ax + b.padding_left + b.border_left;
        let cy = ay + b.padding_top + b.border_top;
        for c in &b.children {
            walk(c, cx, cy, doc, id, out);
        }
    }
    let mut out = None;
    walk(&r.root, 0.0, 0.0, doc, id, &mut out);
    out.unwrap_or_else(|| panic!("box {id} 不在树"))
}

fn compute(html: &str) -> (Document, LayoutResult) {
    let doc: Document = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

/// 钉 x/w/h（案注释真值＋release runner 案体 dump 实证；y 随 <p> 行不钉）。
fn assert_xwh(doc: &Document, r: &LayoutResult, id: &str, x: f32, w: f32, h: f32) {
    let (ax, _ay, aw, ah) = rect_of(doc, id, r);
    assert!(
        (ax - x).abs() < 0.5 && (aw - w).abs() < 0.5 && (ah - h).abs() < 0.5,
        "{id}: x={ax} w={aw} h={ah}，案真值 x={x} w={w} h={h}"
    );
}

/// 钉 x/w（案注释真值；h 属水平 IFC 断行粒度挂账域不钉）。
fn assert_xw(doc: &Document, r: &LayoutResult, id: &str, x: f32, w: f32) {
    let (ax, _ay, aw, _ah) = rect_of(doc, id, r);
    assert!(
        (ax - x).abs() < 0.5 && (aw - w).abs() < 0.5,
        "{id}: x={ax} w={aw}，案真值 x={x} w={w}"
    );
}

/// 案体公共骨架：container＋element（wm 各案注入）。`body` 默认 margin 8＋
/// container border thick 5＝x 基 13。`text` 各案注入（见各测注释）。
fn case_html(container_wm: &str, box_wh: (&str, &str), elem_wm: &str, font_px: u32, text: &str) -> String {
    let (w, h) = box_wh;
    format!(
        r#"<html><body><p>The test passes if it has the same visual effect as reference.</p><div id="container" style="background:cyan;border:solid thick;height:{h};width:{w};{container_wm}"><div id="element" style="background:magenta;font:{font_px}px/1 Ahem;margin:10%;{elem_wm}">{text}</div></div></body></html>"#
    )
}

/// 001/002（htb 容器 500×200、vlr/vrl 元素 25px）：% 基=容器 inline=宽
/// 500→50；元素行内轴=物理高 200−100=100、块轴宽=50+25 列+50=125、x=13+50。
/// h=100 同时是修②约束域（行内轴可用即约束）盒值。竖排几何（列宽=行高=
/// 字号、约束高）与字形无关——案体文本保留。
#[test]
fn c001_002_vertical_in_htb_500x200() {
    for wm in ["vertical-lr", "vertical-rl"] {
        let html = case_html(
            "",
            ("500px", "200px"),
            &format!("writing-mode:{wm}"),
            25,
            "XX X X X XX X X XX X XX",
        );
        let (doc, r) = compute(&html);
        assert_xwh(&doc, &r, "element", 63.0, 125.0, 100.0);
    }
}

/// 003/004（vlr/vrl 容器 200h×500w、htb 元素 50px 无显式尺寸）：% 基=
/// 容器 inline=物理高 200→20；元素行内轴=物理宽 500−40=460（修① STF 臂
/// available 约束）、x=13+20。案体文本依赖 Ahem max-content（23×50=1150>
/// 约束 460）触发 STF=约束；测试进程无 @font-face、回退字体 maxc<460 时
/// STF=内容宽同为正确行为——改用 60 短词（maxc 回退字体恒>460、minc=单词
/// 小），同构触发 `stf=min(maxc, max(minc, available))`=available 修复面。
/// h 为断行行数×行高（回退字体行高/行数异，字形域不钉）。
#[test]
fn c003_004_htb_in_vertical_200h_500w() {
    for wm in ["vertical-lr", "vertical-rl"] {
        let text = "X ".repeat(60);
        let html = case_html(
            &format!("writing-mode:{wm}"),
            ("500px", "200px"),
            "writing-mode:horizontal-tb",
            50,
            text.trim_end(),
        );
        let (doc, r) = compute(&html);
        assert_xw(&doc, &r, "element", 33.0, 460.0);
    }
}

/// 005/006（htb 容器 200w×500h、vlr/vrl 元素 50px 无显式尺寸）：% 基=
/// 容器 inline=宽 200→20；元素行内轴=物理高 500−40=460（修②约束域盒值
/// ＝约束本体，修复前 1150）、块轴宽=20+50+20=150、x=13+20。竖排几何
/// 与字形无关——案体文本保留。
#[test]
fn c005_006_vertical_in_htb_200w_500h() {
    for wm in ["vertical-lr", "vertical-rl"] {
        let html = case_html(
            "",
            ("200px", "500px"),
            &format!("writing-mode:{wm}"),
            50,
            "XX X X X XX X X XX X XX",
        );
        let (doc, r) = compute(&html);
        assert_xwh(&doc, &r, "element", 33.0, 150.0, 460.0);
    }
}

/// 007/008（vlr/vrl 容器 200w×500h、htb 元素 25px 无显式尺寸）：% 基=
/// 容器 inline=物理高 500→50；元素行内轴=物理宽 200−100=100（修① STF
/// available 约束）、x=13+50。同 003/004：60 短词使 maxc 恒>约束 100，
/// STF=available；h 为断行粒度挂账域不钉。
#[test]
fn c007_008_htb_in_vertical_200w_500h() {
    for wm in ["vertical-lr", "vertical-rl"] {
        let text = "X ".repeat(60);
        let html = case_html(
            &format!("writing-mode:{wm}"),
            ("200px", "500px"),
            "writing-mode:horizontal-tb",
            25,
            text.trim_end(),
        );
        let (doc, r) = compute(&html);
        assert_xw(&doc, &r, "element", 63.0, 100.0);
    }
}
