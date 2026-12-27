//! k38455 kill-switch 负证：`ZW_COLUMN_HBASELINE_SYNTH=0` 逐字节还原无 vrl
//! 合成臂行为——taffy 侧 baseline 落 legacy 默认臂（列容器 baseline 视作
//! flex-start 位），v-rl 镜像后基线组回 taffy 行起点镜像位（线 1 50/50、
//! 线 2 20/20，非本刀面 45/45/15/15）。engine 侧 G15 vrl 跳过无独立开关
//!（与 R6922 flex 镜像臂同族、census 全域判据）。

use zero_layout_engine::{LayoutEngine, LayoutResult};

const CSS: &str = r#"
.fb { position: relative; display: flex; width: 60px; height: 70px; align-content: flex-start; background: grey; }
.vrl { writing-mode: vertical-rl; }
.rowwrap { flex-flow: row wrap; }
.it { flex: 1 10px; width: 10px; }
.fstart { align-self: flex-start; }
.fcenter { align-self: center; }
.fend { align-self: flex-end; }
.base { align-self: baseline; }
.mbs5 { margin-block-start: 5px; }
.st { align-self: stretch; width: auto; }
.w30 { width: 30px; align-self: flex-start; }
"#;

const ITEMS: &str = r#"<div class="it fstart" id="i1"></div>
<div class="it fcenter" id="i2"></div>
<div class="it fend" id="i3"></div>
<div class="it base" id="i4"></div>
<div class="it base mbs5" id="i5"></div>
<div class="it st" id="i6"></div>
<div class="it w30" id="i7"></div>
<div class="it fstart" id="i8"></div>
<div class="it fcenter" id="i9"></div>
<div class="it fend" id="i10"></div>
<div class="it base" id="i11"></div>
<div class="it base mbs5" id="i12"></div>
<div class="it st" id="i13"></div>
<div class="it w30" id="i14"></div>"#;

fn flex_row() -> (LayoutResult, zero_dom::Document) {
    let full = format!(
        r#"<html><head><style>{}</style></head><body style="margin:0"><div class="fb vrl rowwrap" id="fb">{}</div></body></html>"#,
        CSS, ITEMS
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

fn assert_x(r: &LayoutResult, doc: &zero_dom::Document, id: &str, x: f32) {
    let b = find_box(r, doc, id);
    assert!((b.x - x).abs() <= 0.5, "#{id} 应 x={x}，got {}", b.x);
}

#[test]
fn kill_switch_restores_legacy_baseline_position() {
    // 独立 bin 进程内设开关（Rust 2024 unsafe set_var，LazyLock 首读前生效）。
    unsafe { std::env::set_var("ZW_COLUMN_HBASELINE_SYNTH", "0") };
    let (r, doc) = flex_row();
    assert_x(&r, &doc, "i4", 50.0);
    assert_x(&r, &doc, "i5", 50.0);
    assert_x(&r, &doc, "i11", 20.0);
    assert_x(&r, &doc, "i12", 20.0);
}
