//! morning.work article：`pre > code { display:block } > span` 在 IFC 回填长高后，
//! 后续块级兄弟须保留折叠后的 margin，不能贴到 `pre` 的 border 底。
//! CSS2 §8.3.1 相邻块级正 margin 折叠；长高位移见 `shift_siblings_after_ifc_grow`。

use super::*;
use zero_style_system::StyleSystem;

fn layout_html(html: &str) -> (zero_dom::Document, crate::LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    (doc, result)
}

fn find_id<'a>(id: &str, doc: &zero_dom::Document, b: &'a LayoutBox) -> Option<&'a LayoutBox> {
    if let Some(nid) = b.node_id
        && let Some(n) = doc.get(nid)
        && let zero_dom::NodeKind::Element(elem) = &n.kind
        && elem.get_attribute("id").as_deref() == Some(id)
    {
        return Some(b);
    }
    b.children.iter().find_map(|c| find_id(id, doc, c))
}

#[test]
fn pre_block_code_span_keeps_following_paragraph_margin() {
    let html = r##"<html><body style="margin:0;font:16px/18px sans-serif">
      <pre id="pre" style="margin:0"><code style="display:block"><span>hello</span>
world</code></pre>
      <p id="after" style="margin:16px 0">AFTER</p>
    </body></html>"##;
    let (doc, result) = layout_html(html);
    let pre = find_id("pre", &doc, &result.root).expect("pre");
    let after = find_id("after", &doc, &result.root).expect("after");
    let gap = after.y - (pre.y + pre.height);
    assert!(
        (gap - 16.0).abs() < 1.0,
        "p margin-top 应保留在 pre 长高之后，gap={gap} pre.y={} pre.h={} p.y={}",
        pre.y,
        pre.height,
        after.y
    );
}

#[test]
fn grown_block_keeps_collapsed_margin_before_flex_sibling() {
    // 文章页同构：`pre > code{display:block} > span` 把 article 撑高后，
    // 后续 `#footer { display:flex }` 须保留 article 的 margin-bottom。
    let html = r##"<html><body style="margin:0;font:16px/18px sans-serif">
      <article id="article" style="margin:0 0 64px 0">
        <pre id="pre" style="margin:0"><code style="display:block"><span>hello</span>
world</code></pre>
      </article>
      <div id="footer" style="display:flex"><div>L</div><div>R</div></div>
    </body></html>"##;
    let (doc, result) = layout_html(html);
    let article = find_id("article", &doc, &result.root).expect("article");
    let footer = find_id("footer", &doc, &result.root).expect("footer");
    let gap = footer.y - (article.y + article.height);
    assert!(
        (gap - 64.0).abs() < 1.5,
        "article margin-bottom 应保留在后续 flex 兄弟之前，gap={gap} article.y={} article.h={} footer.y={}",
        article.y,
        article.height,
        footer.y
    );
}
