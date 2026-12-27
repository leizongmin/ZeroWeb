//! k38456 kill-switch 负证：`ZW_COLUMN_HBASELINE_SYNTH=0` 还原 legacy 组锚
//! 选择（is_wrap_reverse && ROW_WRAPREV_BASELINE_FLIP）——rtl column wrap
//! 不入翻转臂、落 taffy START 臂经 k38446 镜像（基线组 y 45/50 ＋ 15/20）；
//! wrap-reverse 落 k38453 END 臂（基线组 y 0/0 ＋ 30/30）。镜像臂本身无独立
//! 开关（与 R6922 flex 镜像同族、census 全域判据）。

use zero_layout_engine::{LayoutEngine, LayoutResult};

const CSS: &str = r#"
.fb { position: relative; display: flex; max-width: 600px; align-content: flex-start; background: grey; }
.vrl { writing-mode: vertical-rl; }
.rtl { direction: rtl; }
.colwrap { flex-flow: column wrap; }
.colwraprev { flex-flow: column wrap-reverse; }
.w70 { width: 70px; }
.it { flex: 1 10px; height: 10px; }
.fs { align-self: flex-start; }
.fc { align-self: center; }
.fe { align-self: flex-end; }
.base { align-self: baseline; }
.mis5 { margin-inline-start: 5px; }
.st { align-self: stretch; height: auto; }
.w30 { height: 30px; align-self: flex-start; }
"#;

const ITEMS: &str = r#"<div class="it fs" id="i1"></div>
<div class="it fc" id="i2"></div>
<div class="it fe" id="i3"></div>
<div class="it base" id="i4"></div>
<div class="it base mis5" id="i5"></div>
<div class="it st" id="i6"></div>
<div class="it w30" id="i7"></div>
<div class="it fs" id="i8"></div>
<div class="it fc" id="i9"></div>
<div class="it fe" id="i10"></div>
<div class="it base" id="i11"></div>
<div class="it base mis5" id="i12"></div>
<div class="it st" id="i13"></div>
<div class="it w30" id="i14"></div>"#;

fn flex_column(extra_class: &str) -> (LayoutResult, zero_dom::Document) {
    let full = format!(
        r#"<html><head><style>{}</style></head><body style="margin:0"><div class="fb w70 {}" id="fb">{}</div></body></html>"#,
        CSS, extra_class, ITEMS
    );
    let doc = zero_dom::parse_html(&full);
    let sheet = zero_css_parser::Parser::parse_stylesheet(CSS);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result: LayoutResult = engine.compute(&doc, &styles);
    (result, doc)
}

fn find_box<'a>(r: &'a LayoutResult, doc: &zero_dom::Document, id: &str) -> &'a zero_layout_engine::types::LayoutBox {
    fn walk<'a>(
        b: &'a zero_layout_engine::types::LayoutBox,
        id: &str,
        doc: &zero_dom::Document,
    ) -> Option<&'a zero_layout_engine::types::LayoutBox> {
        if b.node_id
            .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
        {
            return Some(b);
        }
        b.children.iter().find_map(|c| walk(c, id, doc))
    }
    walk(&r.root, id, doc).unwrap_or_else(|| panic!("#{id} 在树"))
}

fn assert_y(r: &LayoutResult, doc: &zero_dom::Document, id: &str, y: f32) {
    let b = find_box(r, doc, id);
    assert!((b.y - y).abs() <= 0.5, "#{id} 应 y={y}，got {}", b.y);
}

#[test]
fn kill_switch_restores_legacy_anchor_selection() {
    // 独立 bin 进程内设开关（Rust 2024 unsafe set_var，LazyLock 首读前生效）。
    unsafe { std::env::set_var("ZW_COLUMN_HBASELINE_SYNTH", "0") };
    // wrap（23 同形）：legacy START 臂 + k38446 镜像。
    let (r, doc) = flex_column("vrl rtl colwrap");
    assert_y(&r, &doc, "i1", 50.0);
    assert_y(&r, &doc, "i4", 45.0);
    assert_y(&r, &doc, "i5", 45.0);
    assert_y(&r, &doc, "i11", 15.0);
    assert_y(&r, &doc, "i12", 15.0);
    // wrap-reverse（24 同形）：legacy k38453 END 臂。
    let (r2, doc2) = flex_column("vrl rtl colwraprev");
    assert_y(&r2, &doc2, "i4", 0.0);
    assert_y(&r2, &doc2, "i5", 0.0);
    assert_y(&r2, &doc2, "i11", 30.0);
    assert_y(&r2, &doc2, "i12", 30.0);
}
