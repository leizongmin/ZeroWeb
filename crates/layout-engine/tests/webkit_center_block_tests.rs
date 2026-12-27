//! `text-align: -webkit-center` 块级后代水平居中回归测试。
//!
//! Blink/WebKit 语义：`-webkit-center`（`<center>` 的 UA 值）把块级 in-flow 子盒的
//! margin box 在包含块内容盒内居中；普通 `text-align: center` 只居中行内内容；
//! 超宽子盒不产生负居中；浮动/绝对定位/匿名块片段不参与。
//!
//! <https://html.spec.whatwg.org/multipage/rendering.html#the-center-element>

use zero_style_system::StyleSystem;

fn layout_html(
    html: &str,
    viewport_width: f32,
    viewport_height: f32,
) -> (zero_dom::Document, zero_layout_engine::LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(viewport_width as f64, viewport_height as f64);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(viewport_width, viewport_height);
    let result = engine.compute(&doc, &styles);
    (doc, result)
}

fn find_id<'a>(
    id: &str,
    doc: &zero_dom::Document,
    b: &'a zero_layout_engine::LayoutBox,
) -> Option<&'a zero_layout_engine::LayoutBox> {
    if let Some(nid) = b.node_id
        && let Some(n) = doc.get(nid)
        && let zero_dom::NodeKind::Element(elem) = &n.kind
        && elem.get_attribute("id").as_deref() == Some(id)
    {
        return Some(b);
    }
    b.children.iter().find_map(|c| find_id(id, doc, c))
}

fn assert_near(actual: f32, expected: f32, what: &str) {
    assert!(
        (actual - expected).abs() < 0.5,
        "{what}: expected {expected}, got {actual}"
    );
}

#[test]
fn webkit_center_centers_block_table_and_margin_boxes() {
    let html = r#"<!doctype html><html><head><style>html,body{margin:0;padding:0}</style></head><body>
      <div id="p" style="width:400px;margin-left:9px;text-align:-webkit-center">
        <div id="plain" style="width:200px;height:10px"></div>
        <div id="margins" style="width:100px;height:10px;margin-left:10px;margin-right:20px"></div>
        <div id="frame" style="width:200px;height:10px;padding:5px;border:2px solid #000;box-sizing:content-box"></div>
        <div id="auto" style="width:100px;height:10px;margin-left:auto;margin-right:auto"></div>
        <div id="auto-left" style="width:100px;height:10px;margin-left:auto;margin-right:10px"></div>
        <div id="wide" style="width:450px;height:10px"></div>
        <table id="table" style="width:200px;margin:0"><tr><td>x</td></tr></table>
        <table id="table-margins" style="width:100px;margin-left:30px;margin-right:10px"><tr><td>x</td></tr></table>
      </div>
    </body></html>"#;
    let (doc, result) = layout_html(html, 800.0, 600.0);
    let root = &result.root;

    // 子盒 x 相对父内容盒；父内容宽 400。
    assert_near(find_id("plain", &doc, root).unwrap().x, 100.0, "plain centered");
    assert_near(find_id("margins", &doc, root).unwrap().x, 145.0, "margins included");
    // border-box = 200 + 2*5 padding + 2*2 border = 214 → (400-214)/2 = 93
    assert_near(find_id("frame", &doc, root).unwrap().x, 93.0, "border-box centered");
    let auto = find_id("auto", &doc, root).unwrap();
    assert_near(auto.x, 150.0, "auto margins centered");
    assert_near(auto.margin_left, 150.0, "auto margin-left used value");
    assert_near(
        find_id("auto-left", &doc, root).unwrap().x,
        290.0,
        "one auto margin consumes space",
    );
    assert_near(
        find_id("wide", &doc, root).unwrap().x,
        0.0,
        "overwide not negatively centered",
    );
    assert_near(find_id("table", &doc, root).unwrap().x, 100.0, "table centered");
    assert_near(
        find_id("table-margins", &doc, root).unwrap().x,
        160.0,
        "table margins included",
    );
}

#[test]
fn text_align_center_does_not_center_block_children() {
    let html = r#"<!doctype html><html><head><style>html,body{margin:0;padding:0}</style></head><body>
      <div id="p" style="width:400px;text-align:center">
        <div id="block" style="width:100px;height:10px"></div>
      </div>
    </body></html>"#;
    let (doc, result) = layout_html(html, 800.0, 600.0);
    assert_near(
        find_id("block", &doc, &result.root).unwrap().x,
        0.0,
        "center does not center blocks",
    );
}

#[test]
fn webkit_center_skips_floats_absolutes_and_anonymous_fragments() {
    let html = r#"<!doctype html><html><head><style>html,body{margin:0;padding:0}</style></head><body>
      <div id="p" style="width:400px;text-align:-webkit-center">
        <div id="float" style="float:left;width:50px;height:10px"></div>
        <div id="abs" style="position:absolute;width:100px;height:10px"></div>
        <div id="block" style="width:100px;height:10px"></div>
      </div>
    </body></html>"#;
    let (doc, result) = layout_html(html, 800.0, 600.0);
    // 浮动/绝对定位盒不居中；常规块级兄弟仍居中。
    assert_near(find_id("float", &doc, &result.root).unwrap().x, 0.0, "float untouched");
    assert_near(find_id("abs", &doc, &result.root).unwrap().x, 0.0, "absolute untouched");
    assert_near(
        find_id("block", &doc, &result.root).unwrap().x,
        150.0,
        "in-flow block centered",
    );
}

#[test]
fn center_table_uses_percent_width_and_centers_only_when_it_fits() {
    let html = r#"<!doctype html><html><head><style>html,body{margin:8px;padding:0}</style></head><body>
      <center id="center">
        <table id="hnmain" width="85%" style="min-width:796px"><tr><td>Hello</td></tr></table>
      </center>
    </body></html>"#;

    // 1200 视口：body 内容宽 1200-16=1184，表宽 85% = 1006.4，居中偏移 (1184-1006.4)/2 = 88.8。
    let (doc, wide) = layout_html(html, 1200.0, 800.0);
    let table = find_id("hnmain", &doc, &wide.root).unwrap();
    assert_near(table.width, 1006.4, "85% table width");
    assert_near(table.x, 88.8, "centered table x");

    // 800 视口：body 内容宽 784，min-width 796 超出可用宽 → 保持起始边（无负居中）。
    let (doc, narrow) = layout_html(html, 800.0, 600.0);
    let table = find_id("hnmain", &doc, &narrow.root).unwrap();
    assert_near(table.width, 796.0, "min-width table width");
    assert_near(table.x, 0.0, "overwide table stays at start edge");
}
