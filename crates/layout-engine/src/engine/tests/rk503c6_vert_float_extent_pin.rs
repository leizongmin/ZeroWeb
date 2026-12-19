//! rk503c6 刀⑥钉测（css-writing-modes-3 §7.1 交换帧 + CSS2 §9.5 float shrink-to-fit）：
//! 竖排纯文本 float 盒物理高 = 行内轴 extent（最深列深），不塌列宽槽。
//!
//! 背景（R-k503 簇④d，相位二分实证链）：taffy 帧已正确 (10×30) → float walk
//! `recompute_bfc_auto_height` 无元素子 fold 初始 0.0 塌高（float_positioning.rs，
//! htb 域由 compute_final 的 htb 语义回填补偿）→ `compute_final_inline_layouts`
//! 非 viv 竖排臂以 `total_height()`（Σ 列宽＝物理宽槽）回填 height 槽（轴错置
//! 10）。刀⑥把 R4428 viv 臂的行内 extent 公式扩面到全部 vertical 域（htb 父
//! 正交域 12.0a2 reverse fold 不达 float）。htb 对照锁定共享回填链不回归。

#[test]
fn rk503c6_htb_pure_text_float_parity() {
    let html =
        r#"<html><body style="margin:0"><div id="f" style="font: 10px/1 Ahem; float: left;">XXX</div></body></html>"#;
    let (f, _) = rk503c6_layout_float(html);
    // htb 对照：宽 = shrink-to-fit 行宽 30，高 = 行高 10（共享回填链旧行为锁定）。
    assert_eq!(
        (f.x, f.y, f.width, f.height),
        (0.0, 0.0, 30.0, 10.0),
        "htb float (30,10) 旧行为"
    );
}

#[test]
fn rk503c6_vlr_pure_text_float_inline_extent() {
    let html = r#"<html><body style="margin:0"><div id="f" style="font: 10px/1 Ahem; float: left; writing-mode: vertical-lr;">XXX</div></body></html>"#;
    let (f, _) = rk503c6_layout_float(html);
    // 列宽槽 10（block 轴宽）＋行内 extent 30（3 字形 × 10px 深度）＝物理高。
    assert_eq!(
        (f.x, f.y, f.width, f.height),
        (0.0, 0.0, 10.0, 30.0),
        "vlr float 物理高 = 行内 extent"
    );
}

#[test]
fn rk503c6_vrl_pure_text_float_inline_extent() {
    let html = r#"<html><body style="margin:0"><div id="f" style="font: 10px/1 Ahem; float: left; writing-mode: vertical-rl;">XXX</div></body></html>"#;
    let (f, _) = rk503c6_layout_float(html);
    // vrl/vlr 镜像同形（镜像由 direction:rtl 驱动，非 writing-mode 侧别）。
    assert_eq!(
        (f.x, f.y, f.width, f.height),
        (0.0, 0.0, 10.0, 30.0),
        "vrl float 物理高 = 行内 extent"
    );
}

fn rk503c6_layout_float(html: &'static str) -> (crate::types::LayoutBox, crate::types::LayoutBox) {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = crate::engine::LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    fn find(root: &crate::types::LayoutBox, id: zero_dom::NodeId) -> Option<crate::types::LayoutBox> {
        let mut stack = vec![root.clone()];
        while let Some(b) = stack.pop() {
            if b.node_id == Some(id) {
                return Some(b);
            }
            stack.extend(b.children.iter().cloned());
        }
        None
    }
    let f = doc
        .get_element_by_id("f")
        .and_then(|id| find(&result.root, id))
        .expect("float 盒应存在");
    let root = (*result.root).clone();
    (f, root)
}
