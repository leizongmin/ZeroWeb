//! rk520b 刀⑨b 正交正向面钉测（css-writing-modes-3 §7.3.2 orthogonal-auto
//! 镜像臂）：竖排父下块级 htb 子 width:auto 的行内轴（物理宽）fit-content。
//! 正交交换帧对该边无测量臂，物理宽塌 taffy 转置 junk（available-size-022
//! 实测 article w＝内容块 extent 转置 0，overflow:hidden 0 宽裁剪整页空白）。
//! 全 definite（Px）宽元素子域内 min-content ≡ max-content → fit-content 恒
//! ＝ max(子 outer)。

/// 布局 inline HTML 并取指定 id 盒的 (宽, 高, content 宽)。
fn rk520b_phys_widths(html: &str, id: &str) -> (f32, f32, f32) {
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
    let dom_id = doc.get_element_by_id(id).expect("目标元素应存在");
    let b = find(&result.root, dom_id).expect("目标盒应存在");
    (b.width, b.height, b.content_width)
}

/// v-lr 容器 > htb article（scroll container 形，022 test 臂缩形）> div(38)
/// > vrl aside（定宽 30、短文本）。
fn rk520b_page(article_style: &str) -> String {
    format!(
        r#"<div style="writing-mode:vertical-lr; height:600px"><article id="a" style="writing-mode:horizontal-tb; margin-left:7.5px; {article_style}"><div style="contain:layout size; width:38px"><aside style="writing-mode:vertical-rl; width:30px; overflow:hidden">ab cd ef gh ij kl</aside></div></article></div>"#
    )
}

#[test]
fn rk520b_article_fit_content_single_definite_child() {
    // 022 test 臂缩形：article overflow:hidden，子 div 定宽 38 → article 38。
    // 修前：article w 塌转置 junk（＝div 高 0 → 0），overflow:hidden 0 宽裁剪。
    let (w, _h, cw) = rk520b_phys_widths(&rk520b_page("overflow:hidden"), "a");
    assert_eq!(
        (w, cw),
        (38.0, 38.0),
        "article fit-content＝max(子 outer)＝38（§7.3.2，definite 子域 min-content≡max-content）"
    );
}

#[test]
fn rk520b_article_fit_content_no_overflow() {
    // ref 臂形（无 overflow）：同 38——两臂同几何是像素等价前提。
    let (w, _h, _cw) = rk520b_phys_widths(&rk520b_page(""), "a");
    assert_eq!(w, 38.0, "ref 臂 article 亦 38（同镜像臂，无裁剪面）");
}

#[test]
fn rk520b_article_max_over_definite_children() {
    // 多 definite 子取 max：38 与 20+margin 5 → 38。
    let html = r#"<div style="writing-mode:vertical-lr; height:600px"><article id="a" style="writing-mode:horizontal-tb"><div style="contain:layout size; width:20px; margin-left:5px"></div><div style="contain:layout size; width:38px"></div></article></div>"#;
    let (w, _h, _cw) = rk520b_phys_widths(html, "a");
    assert_eq!(w, 38.0, "max-content＝max(20+5, 38)＝38");
}
