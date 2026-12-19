//! rk520 刀⑨ 正交子行内轴自约束钉测（css-writing-modes-3 §7.3.1/§7.3.2
//! orthogonal-auto，available-size-021/022 缩形矩阵）：htb 链内 vrl aside
//! height:auto 的物理高（行内轴）——CB 块尺寸 definite 即其值（无 ICB 钳，
//! 720 → 630）；indefinite 走 fallback 三取最小（CB inner max/min 钳、最近
//! 祖先 scrollport 内高或其 min/max 钳 ICB 基、ICB 行内尺寸 600）。
//! 盒 border-box = 可用 − 行内轴 margin（mt 30 + mb 60 或 60+60）；content
//! = border-box − frame_v（padding 30×2 + border 4×2 = 68）。

/// 布局 inline HTML 并取指定 id 盒的 (border-box 高, content 高)。
fn rk520_phys_heights(html: &str, id: &str) -> (f32, f32) {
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
    (b.height, b.content_height)
}

/// 竖排 aside 公共形：定宽 30、frame_v 68、超长文本（intrinsic ≫ 600）。
/// 混排 `<em>` 元素子入文（R5471 纯文本叶门外的域）。
const RK520_ASIDE: &str = "writing-mode:vertical-rl; width:30px; overflow:hidden; \
     margin:30px 0 60px; padding:30px 0; border:solid 4px silver";
const RK520_TEXT: &str = "orthogonal available inline size clamp probe long text ";

fn rk520_page(div_style: &str, article_style: &str) -> String {
    format!(
        r#"<article style="{article_style}"><div style="contain:layout size; width:38px; {div_style}"><aside id="t" style="{RK520_ASIDE}">{t}<em>em ph</em>{t}</aside></div></article>"#,
        t = RK520_TEXT.repeat(12),
    )
}

#[test]
fn rk520_definite_cb_binds_no_icb_clamp() {
    // 021 .fixed-parent 形：div 定高 300 → 盒 210/142（CB definite 即约束）。
    let (h, ch) = rk520_phys_heights(&rk520_page("height:300px", ""), "t");
    assert_eq!(
        (h, ch),
        (210.0, 142.0),
        "div 定高 300：盒 = 300−30−60 = 210，content = 210−68 = 142"
    );
}

#[test]
fn rk520_definite_cb_larger_than_icb_unclamped() {
    // 021 .large-parent 形：div 定高 720 → 630/562，**无 ICB 钳**（§7.3.2
    // stretch-fit 用 CB definite 值本体，fallback/ICB 钳只属 indefinite 域）。
    let (h, ch) = rk520_phys_heights(&rk520_page("height:720px", ""), "t");
    assert_eq!(
        (h, ch),
        (630.0, 562.0),
        "div 定高 720：盒 = 720−90 = 630 不被 ICB 600 钳"
    );
}

#[test]
fn rk520_cb_minmax_fallback() {
    // 021 .max-parent 形：div auto + min180/max300 → fallback① = max(300,180) = 300。
    let (h, ch) = rk520_phys_heights(&rk520_page("min-height:180px; max-height:300px", ""), "t");
    assert_eq!(
        (h, ch),
        (210.0, 142.0),
        "div min180/max300：fallback = max(180,300) = 300 → 盒 210"
    );
}

#[test]
fn rk520_cb_min_over_max_fallback() {
    // 021 .min-max-parent 形：div auto + min300/max180 → min 胜 max → 300。
    let (h, ch) = rk520_phys_heights(&rk520_page("min-height:300px; max-height:180px", ""), "t");
    assert_eq!(
        (h, ch),
        (210.0, 142.0),
        "div min300/max180：max 被 min 地板 → 300 → 盒 210"
    );
}

#[test]
fn rk520_cb_minmax_icb_clamp() {
    // 021 .min-large-parent 形：div auto + min720/max180 → fallback① = 720，
    // 被 ICB 600 钳（§7.3.1 三取最小）→ 盒 510/442。
    let (h, ch) = rk520_phys_heights(&rk520_page("min-height:720px; max-height:180px", ""), "t");
    assert_eq!(
        (h, ch),
        (510.0, 442.0),
        "div min720/max180：fallback = min(720, ICB 600) = 600 → 盒 510"
    );
}

#[test]
fn rk520_ancestor_constraints_ignored_icb_only() {
    // 021 .auto 形：min/max/height 全在 article（祖先），div 无约束 →
    // 只取 containing block（div）与 ICB，祖先不传导（§7.3.1 fallback②③）。
    let (h, ch) = rk520_phys_heights(&rk520_page("", "min-height:240px; height:180px; max-height:120px"), "t");
    assert_eq!(
        (h, ch),
        (510.0, 442.0),
        "article 有约束 div 无：fallback = ICB 600 → 盒 510，祖先不传导"
    );
}

#[test]
fn rk520_scrollport_definite_binds() {
    // 022 .fixed 形：article 定高 300 overflow:hidden（scrollport fixed 300）
    // → fallback② = 300（022 aside margin 4em 0 → 120）→ 盒 180/112。
    let html = format!(
        r#"<article style="overflow:hidden; height:300px"><div style="contain:layout size; width:38px"><aside id="t" style="writing-mode:vertical-rl; width:30px; overflow:hidden; margin:60px 0; padding:30px 0; border:solid 4px silver">{t}</aside></div></article>"#,
        t = RK520_TEXT.repeat(12),
    );
    let (h, ch) = rk520_phys_heights(&html, "t");
    assert_eq!(
        (h, ch),
        (180.0, 112.0),
        "article scrollport 定高 300：盒 = 300−120 = 180"
    );
}

#[test]
fn rk520_scrollport_larger_than_icb_clamped() {
    // 022 .large-parent 形：article 定高 720 scrollport → fallback② = 720 仍被
    // ICB 600 钳 → 盒 480/412。
    let html = format!(
        r#"<article style="overflow:hidden; height:720px"><div style="contain:layout size; width:38px"><aside id="t" style="writing-mode:vertical-rl; width:30px; overflow:hidden; margin:60px 0; padding:30px 0; border:solid 4px silver">{t}</aside></div></article>"#,
        t = RK520_TEXT.repeat(12),
    );
    let (h, ch) = rk520_phys_heights(&html, "t");
    assert_eq!(
        (h, ch),
        (480.0, 412.0),
        "article scrollport 720：fallback = min(720, ICB 600) = 600 → 盒 480"
    );
}

#[test]
fn rk520_scrollport_minmax_clamp() {
    // 022 .max-parent 形：article auto + min180/max300 scrollport →
    // capped/floored ICB 基 = clamp(600, 180, 300) = 300 → 盒 180/112。
    let html = format!(
        r#"<article style="overflow:hidden; min-height:180px; max-height:300px"><div style="contain:layout size; width:38px"><aside id="t" style="writing-mode:vertical-rl; width:30px; overflow:hidden; margin:60px 0; padding:30px 0; border:solid 4px silver">{t}</aside></div></article>"#,
        t = RK520_TEXT.repeat(12),
    );
    let (h, ch) = rk520_phys_heights(&html, "t");
    assert_eq!(
        (h, ch),
        (180.0, 112.0),
        "article scrollport min180/max300：clamp(600,180,300) = 300 → 盒 180"
    );
}

#[test]
fn rk520_scrollport_min_floor() {
    // 022 .auto 形：article auto + min180 scrollport → floored ICB = max(600,180)
    // = 600 → 盒 480/412。
    let html = format!(
        r#"<article style="overflow:hidden; min-height:180px"><div style="contain:layout size; width:38px"><aside id="t" style="writing-mode:vertical-rl; width:30px; overflow:hidden; margin:60px 0; padding:30px 0; border:solid 4px silver">{t}</aside></div></article>"#,
        t = RK520_TEXT.repeat(12),
    );
    let (h, ch) = rk520_phys_heights(&html, "t");
    assert_eq!(
        (h, ch),
        (480.0, 412.0),
        "article scrollport min180：ICB 600 地板不变 → 盒 480"
    );
}
