//! rk503c7 竖排 synth 路径 abspos 钉测（CSS2 §10.3.7 × writing-modes-3 §7.1 交换帧）：
//! OOF span 带内容但父 IFC 无其 fragment（abspos 子树不入父 IFC）→ R4430 合成臂
//! 原本只有静态位、无内容测量，物理 height 滞留 taffy 满槽 320：
//! - rtl 全 auto（vrl-008 簇 12 案）：R5504 镜像式 sy_start − h 在 h=满槽时塌 0，
//!   收缩后 160−80=80；y/h 双错即 80×320 红条带（25600px 差=5.33%）。
//! - over-constrained（vrl-214 簇 4 案）：R4430 x 臂原困在 found-fragment 门内不可达，
//!   提升后 x=CB−right−width=80，加 shrink 后 (80,160,80,80)。
//! - top:1em 半 auto（vrl-044/048）：taffy 解 y=80 正确，synth R1550 同型臂补 shrink。
//! 全 family（abs-pos-non-replaced，4 书写模式 × 256 案）reftest 16F→0F 实证。

#[test]
fn rk503c7_vrl_rtl_all_auto_shrink_mirror() {
    // vrl-008 形：CB vrl+rtl，span top/bottom/height 全 auto，内容 'X'（Ahem 80）。
    let (s, _) = rk503c7_layout(
        r#"<div id="cb" style="position:relative; width:320px; height:320px; direction:rtl; writing-mode:vertical-rl; font:80px/1 Ahem; color:transparent">1 2 34<span id="s" style="position:absolute; top:auto; bottom:auto; height:auto">X</span></div>"#,
    );
    // 静态位 sy_start=160（"34" 列尾），height shrink 80，解 top=320−160−80=80。
    assert_eq!(
        (s.x, s.y, s.width, s.height),
        (160.0, 80.0, 80.0, 80.0),
        "vrl rtl 全 auto：shrink 后 R5504 镜像 = 视觉起点 80"
    );
}

#[test]
fn rk503c7_vrl_over_constrained_x_solve() {
    // vrl-214 形：span left/right:2em + width:1em（x 域超定），y 域全 auto。
    let (s, _) = rk503c7_layout(
        r#"<div id="cb" style="position:relative; width:320px; height:320px; writing-mode:vertical-rl; font:80px/1 Ahem; color:transparent">1 2 34<span id="s" style="position:absolute; left:2em; right:2em; width:1em">X</span></div>"#,
    );
    // §7.1 交换 §10.6.4 忽略 left：x=320−160−80=80；y=静态 160，h shrink 80。
    assert_eq!(
        (s.x, s.y, s.width, s.height),
        (80.0, 160.0, 80.0, 80.0),
        "vrl over-constrained：x 臂 synth 路径可达 + 内容收缩"
    );
}

#[test]
fn rk503c7_vrl_top_em_shrink() {
    // vrl-044 形：top:1em 非 auto（taffy 解 y=80），bottom/height auto → synth
    // R1550 同型臂只补 x=静态列 160，shrink 由刀⑦ helper 补齐。
    let (s, _) = rk503c7_layout(
        r#"<div id="cb" style="position:relative; width:320px; height:320px; direction:rtl; writing-mode:vertical-rl; font:80px/1 Ahem; color:transparent">1 2 34<span id="s" style="position:absolute; top:1em; bottom:auto; height:auto">X</span></div>"#,
    );
    assert_eq!(
        (s.x, s.y, s.width, s.height),
        (160.0, 80.0, 80.0, 80.0),
        "vrl top:1em：y=taffy 解 80，h=内容 80"
    );
}

fn rk503c7_layout(html: &str) -> (crate::types::LayoutBox, crate::types::LayoutBox) {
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
    let s = doc
        .get_element_by_id("s")
        .and_then(|id| find(&result.root, id))
        .expect("abspos span 盒应存在");
    let root = (*result.root).clone();
    (s, root)
}
