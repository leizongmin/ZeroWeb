//! rk520g 刀⑪d 钉测（CSS2 §10.5 % 链 + css-values-4 calc + §17.5.3 表 % 高）：
//! standards 模式表 percentage height 对 definite CB content 高解析，余量分配到行
//!（§17.5.3「表高大于 Σ 行高时分配到行」）——self-source ref 页同构链
//! html height:100%（ICB 恒 definite）→ body calc(100%−16px) → 584 → 表 height:25%
//! = 146 带（ortho-htb-alongside-vrl-floats-006-ref 作者注释 25%×584=146 设计）。
//! 修前：calc(%) 不解析（body 塌内容高）+ 表 % 无 CB 语境（resolve_table_used_length
//! None 直返）→ 行不展开，ref PNG 带塌 ~18px 内容行。
//!
//! §10.5 门：CB 不明确（auto div）时表 % 高维持内容高；definite px 链（div
//! height:300px）下 50% 表行展开到 150。quirks 模式表 % 高走 legacy min-height
//! 语义（style-system quirks 规则），不入本刀射程。

/// 布局 inline HTML 并取指定 id 盒（视口 800×600，生产默认路径）。
fn rk520g_box(html: &str, css: &str, id: &str) -> crate::types::LayoutBox {
    let doc = zero_dom::parse_html(html);
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = crate::engine::LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let dom_id = doc.get_element_by_id(id).expect("目标元素应存在");
    find_box(&result.root, dom_id).expect("目标盒应存在")
}

fn find_box(root: &crate::types::LayoutBox, id: zero_dom::NodeId) -> Option<crate::types::LayoutBox> {
    let mut stack = vec![root.clone()];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(id) {
            return Some(b);
        }
        stack.extend(b.children.iter().cloned());
    }
    None
}

const REF_CHAIN_HTML: &str = r#"<!DOCTYPE html>
<html id="htm"><head></head><body id="bdy">
<table id="t1"><col></col><col width="100"></col>
  <tr><td></td><td style="background-color: fuchsia;">&nbsp;</td></tr>
</table>
<table id="t2"><col></col><col width="100"></col>
  <tr><td></td><td style="background-color: blue;">&nbsp;</td></tr>
</table>
</body></html>"#;

const REF_CHAIN_CSS: &str = r#"
html { height: 100%; }
body { height: calc(100% - 16px); }
table { border-spacing: 0px; height: 25%; margin: 0px; width: 100%; }
td { padding: 0px; }
"#;

#[test]
fn rk520g_ref_chain_pct_resolves_and_rows_expand() {
    // 链根：html 100% × ICB 600 → 600；body calc(100%−16px) → 584（刀⑪d calc 臂）。
    // 修前 body 塌 620（calc % 不解析，taffy 自算值滞留）。
    let htm = rk520g_box(REF_CHAIN_HTML, REF_CHAIN_CSS, "htm");
    assert!(
        (htm.height - 600.0).abs() < 0.5,
        "htm 高＝600（100% × ICB），实测 {}",
        htm.height
    );
    let body = rk520g_box(REF_CHAIN_HTML, REF_CHAIN_CSS, "bdy");
    assert!(
        (body.height - 584.0).abs() < 0.5,
        "body 高＝584（calc(100%−16px) × 600），实测 {}",
        body.height
    );
    // 表：25% × 584 = 146（§17.5.3），行展开吃满表高（单 auto 行），cell 背景
    // 满带（006-ref fuchsia/blue 带同构）。第二表堆在 y=146。
    let t1 = rk520g_box(REF_CHAIN_HTML, REF_CHAIN_CSS, "t1");
    assert!(
        (t1.height - 146.0).abs() < 0.5,
        "表高＝146（25% × 584），实测 {}",
        t1.height
    );
    let t2 = rk520g_box(REF_CHAIN_HTML, REF_CHAIN_CSS, "t2");
    assert!(
        (t2.height - 146.0).abs() < 0.5 && (t2.y - 146.0).abs() < 0.5,
        "第二表 y=146 h=146，实测 y={} h={}",
        t2.y,
        t2.height
    );
}

#[test]
fn rk520g_indefinite_cb_table_pct_stays_content() {
    // §10.5 门：auto 高 div 下表 % 高 indefinite → 维持内容行高（修前同值，
    // 防后验内容高当 CB 的污染——k215 门语义）。
    let html = r#"<!DOCTYPE html>
<html><head></head><body>
<div id="cb"><table id="t" style="height: 50%; width: 100px;"><tr><td>&nbsp;</td></tr></table></div>
</body></html>"#;
    let t = rk520g_box(html, "", "t");
    assert!(
        t.height < 40.0,
        "auto CB 下表 % 高不定，应维持内容行高（<40），实测 {}",
        t.height
    );
}

#[test]
fn rk520g_definite_px_cb_table_pct_rows_expand() {
    // definite px 链：div height:300px → 表 50% = 150，行展开吃满（k173 正常
    // cell 拉伸到行高）。修前表盒 taffy 150 但行停内容高 ~20（bg 只画 20）。
    let html = r#"<!DOCTYPE html>
<html><head></head><body>
<div id="cb" style="height: 300px;">
  <table id="t" style="height: 50%; width: 100px;"><tr><td id="cell" style="background: blue;">&nbsp;</td></tr></table>
</div>
</body></html>"#;
    let t = rk520g_box(html, "", "t");
    assert!(
        (t.height - 150.0).abs() < 0.5,
        "表高＝150（50% × 300），实测 {}",
        t.height
    );
    let cell = rk520g_box(html, "", "cell");
    assert!(
        (cell.height - 150.0).abs() < 0.5,
        "cell 拉伸到行高 150，实测 {}",
        cell.height
    );
}
