//! R4443 钉：quirks body-fills-html——quirks 模式 html/body auto 高 fills ICB。
//!
//! chrome oracle 三案定谳（/tmp/zw-p4443/，2026-12-05，headless
//! getBoundingClientRect @600 窗）：裸 quirks 页 html/body h=482=ICB；内容超高页
//! h=600＝max(内容高, ICB)（min-height:100% 等价语义）；standards 页（`<!DOCTYPE
//! html>`）h=40=内容高——taffy shrink 现状已对，不进臂。
//!
//! 仅终值改写：子 y 链不动（body 内容带顶对齐恒成立）；`height:100%` 链解析域
//! 不受扰（探针实证 quirks 页 html/body 100% 已按 ICB 解析）；显式 height 用户
//! 指定不扰；vertical 根不进臂（R5498 根帧转置 definite 已恒 ICB 高）。
//! kill-switch：`ZW_QUIRKS_BODY_FILL=0` 回退（OnceLock 进程级，见
//! quirks_body_fill.rs；回退值裸根 40 由探针 /tmp/zw-p4443/probe-kill.log 存证）。

use zero_dom::{Document, NodeKind};
use zero_layout_engine::types::LayoutBox;
use zero_layout_engine::{LayoutEngine, LayoutResult};

fn find_by_id<'a>(b: &'a LayoutBox, id: &str, doc: &Document) -> Option<&'a LayoutBox> {
    if b.node_id
        .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
    {
        return Some(b);
    }
    for c in &b.children {
        if let Some(f) = find_by_id(c, id, doc) {
            return Some(f);
        }
    }
    None
}

fn local_name(b: &LayoutBox, doc: &Document) -> String {
    b.node_id
        .and_then(|nid| doc.get(nid))
        .and_then(|n| match &n.kind {
            NodeKind::Element(e) => Some(e.local_name().to_string()),
            _ => None,
        })
        .unwrap_or_default()
}

fn compute(html: &str) -> (Document, LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(780.0_f64, 493.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(780.0, 493.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

fn assert_h(b: &LayoutBox, tag: &str, h: f32) {
    assert!((b.height - h).abs() < 0.5, "{tag} height {} != {h}", b.height);
}

/// ① 裸 quirks 页：html/body auto 高 fills ICB（493）；div 内容带顶对齐 y 链不动。
#[test]
fn r4443_quirks_bare_fills_icb() {
    let (doc, r) = compute(
        r#"<html style="margin:0"><body id="bd" style="margin:0"><div style="width:30px;height:40px;background:#eee"></div></body></html>"#,
    );
    assert_eq!(local_name(&r.root, &doc), "html");
    assert_h(&r.root, "quirks html", 493.0);
    let body = find_by_id(&r.root, "bd", &doc).expect("body 盒在");
    assert_h(body, "quirks body", 493.0);
    assert!((body.y - 0.0).abs() < 0.5, "body y {} != 0", body.y);
    // body 首子 div 内容带仍顶对齐（fill 只改盒终值，不推子 y）。
    let d = &body.children[0];
    assert!((d.height - 40.0).abs() < 0.5, "div height {} != 40", d.height);
}

/// ② 内容超高页：fill 是 max(内容高, ICB) 语义——600 > 493 不缩不扩。
#[test]
fn r4443_quirks_taller_than_icb_untouched() {
    let (doc, r) = compute(
        r#"<html style="margin:0"><body id="bd" style="margin:0"><div style="width:30px;height:600px"></div></body></html>"#,
    );
    assert_h(&r.root, "tall html", 600.0);
    let body = find_by_id(&r.root, "bd", &doc).expect("body 盒在");
    assert_h(body, "tall body", 600.0);
}

/// ③ standards 页（`<!DOCTYPE html>`）：不进臂——html/body 保持内容高 40。
#[test]
fn r4443_standards_not_filled() {
    let (doc, r) = compute(
        r#"<!DOCTYPE html><html style="margin:0"><body id="bd" style="margin:0"><div style="width:30px;height:40px"></div></body></html>"#,
    );
    assert_eq!(local_name(&r.root, &doc), "html");
    assert_h(&r.root, "standards html", 40.0);
    let body = find_by_id(&r.root, "bd", &doc).expect("body 盒在");
    assert_h(body, "standards body", 40.0);
}

/// ④ 显式 height 不扰：quirks 页 html/body `height:100px` 用户指定保持 100。
#[test]
fn r4443_quirks_explicit_height_untouched() {
    let (doc, r) = compute(
        r#"<html style="margin:0;height:100px"><body id="bd" style="margin:0;height:100px"><div style="width:30px;height:40px"></div></body></html>"#,
    );
    assert_h(&r.root, "explicit html", 100.0);
    let body = find_by_id(&r.root, "bd", &doc).expect("body 盒在");
    assert_h(body, "explicit body", 100.0);
}

/// ⑤ `height:100%` 链不受扰（解析域既有 ICB 口径）：html/body 493、div 50%→247。
#[test]
fn r4443_quirks_percent_chain_unchanged() {
    let (doc, r) = compute(
        r#"<html style="margin:0;height:100%"><body id="bd" style="margin:0;height:100%"><div id="d" style="width:30px;height:50%"></div></body></html>"#,
    );
    assert_h(&r.root, "pct html", 493.0);
    let body = find_by_id(&r.root, "bd", &doc).expect("body 盒在");
    assert_h(body, "pct body", 493.0);
    let d = find_by_id(&r.root, "d", &doc).expect("div 盒在");
    assert_h(d, "pct div", 247.0);
}

/// ⑥ vertical 根不进臂（htb 窄域 gate）：quirks vlr 裸页根 h 仍 493（R5498 转置
/// definite 域已对，R4443 无第二改写面）。
#[test]
fn r4443_quirks_vertical_root_untouched_by_htb_arm() {
    let (doc, r) = compute(
        r#"<html style="margin:0;writing-mode:vertical-rl"><body style="margin:0"><div style="width:30px;height:40px"></div></body></html>"#,
    );
    assert_eq!(local_name(&r.root, &doc), "html");
    assert_h(&r.root, "vlr quirks root", 493.0);
}

/// ⑦（R4444）显式 `calc-size(auto, size)` 声明不 fill：style.height 槽保持级联
/// 原样 Auto 但计算值是 calc-size 形非 auto（css-values-5 §8 保形进 computed；
/// WPT calc-size-no-body-height-quirk-001 同形——body 底边贴文本＝内容高 40）。
/// html 无声明仍真 auto fill ICB（背景透明不影响 ref 像素比较）。
#[test]
fn r4444_quirks_calc_size_height_not_filled() {
    let (doc, r) = compute(
        r#"<html style="margin:0"><body id="bd" style="margin:0;height:calc-size(auto, size)"><div style="width:30px;height:40px"></div></body></html>"#,
    );
    assert_h(&r.root, "calc-size html", 493.0);
    let body = find_by_id(&r.root, "bd", &doc).expect("body 盒在");
    assert_h(body, "calc-size body", 40.0);
}
