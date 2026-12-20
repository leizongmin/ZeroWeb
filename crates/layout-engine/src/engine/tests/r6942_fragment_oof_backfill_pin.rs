//! R6942 钉测：R109 匿名片段内嵌套块级化 OOF 的锚＋盒回填（css-position-3
//! §static-position × css-multicol-1 §column-span）。k383㊴ 勘形双断链：
//! ①⑭ display 块化后行内 wrapper 内嵌套 abs img 无盒（R109 block_mixed 拆分
//! 建 taffy 匿名叶无子树，R4944 提升谓词只收 inline-level 原子）②multicol
//! 宿主片段盒借宿主 is_multicol 旗被 compute_final 早退吞掉锚 merge。本钉
//! 复刻 WPT css-multicol/abspos-in-inline-containing-block-after-spanner.html
//! 无 insets 形：multicol + spanner + 行内 relative 容器内显式尺寸 abs img。
//! 断言两道：img 盒存在（修复前整树无盒，expect panic——钉回填 pass）；
//! img 盒 x 字段 == 64.0＝行内流假想位（外 spacer 30 + 词间空格 4 + 内
//! spacer 30，锚随嵌套项并回父 IFC 流、R5166 锚 walk 在 region 盒归零消费；
//! 修复前锚表空 x=0——钉 multicol 早退豁免）。y 由锚 walk current_y 承载、
//! 依赖列分配行模型，不入本钉（region 局部 y=20 见勘形 dump）。
//! insets 形为挂账缺口（勘形：inset 通道未挂，几何落 region 原点，靠命中
//! 自洽过测），不入本钉。

use crate::engine::LayoutEngine;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

const CSS: &str = "body{margin:0}\
.multicol{position:relative;columns:2;column-gap:0;width:400px;line-height:20px}\
.spacer{display:inline-block;width:30px;height:10px}\
.spanner{column-span:all;height:30px}\
.image{position:absolute;width:20px;height:20px}";

const HTML_HEAD: &str = "<!DOCTYPE html><html><head><style>";
const HTML_BODY: &str = "</style></head><body>\
<div class=\"multicol\"><span class=\"spacer\"></span><br><span class=\"spacer\"></span><br>\
<div class=\"spanner\"></div><span class=\"spacer\"></span><br><span class=\"spacer\"></span><br>\
<span class=\"spacer\"></span> <span style=\"position: relative\"><span class=\"spacer\"></span>\
<img class=\"image\"></span></div></body></html>";

#[test]
fn r6942_fragment_oof_backfill_abs_img_boxed_at_inline_anchor_x() {
    let html = format!("{HTML_HEAD}{CSS}{HTML_BODY}");
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[Parser::parse_stylesheet(CSS)]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    // 单遍 DFS：找 img 的 LayoutBox（字段直读 x/y＝父内容盒相对）。
    let mut img_box: Option<&crate::types::LayoutBox> = None;
    let mut stack: Vec<&crate::types::LayoutBox> = vec![result.root.as_ref()];
    while let Some(b) = stack.pop() {
        if let Some(id) = b.node_id {
            let is_img = doc
                .get(id)
                .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name() == "img"));
            if is_img {
                img_box = Some(b);
            }
        }
        for c in b.children.iter().rev() {
            stack.push(c);
        }
    }
    let img = img_box.expect("abs img 必须有 LayoutBox（R6942 回填 pass 产出——修复前整树无盒）");
    assert_eq!(
        img.x, 64.0,
        "abs img 静态位必须落在行内流假想位 x=64（外 spacer 30 + 词间空格 4 + 内 \
         spacer 30；修复前 multicol 片段盒锚表空，x 恒 0）"
    );
    assert_eq!(img.width, 20.0, "显式 width:20px");
}
