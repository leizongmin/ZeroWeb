//! R5396 的回退开关用例独占测试进程，避免并行测试共享环境变量。

use zero_dom::NodeId;
use zero_engine::{Painter, RenderPipeline};
use zero_layout_engine::LayoutBox;
use zero_style_system::StyleSystem;

fn find_box(node: &LayoutBox, id: NodeId) -> Option<&LayoutBox> {
    if node.node_id == Some(id) {
        return Some(node);
    }
    node.children.iter().find_map(|child| find_box(child, id))
}

#[test]
fn kill_switch_restores_pre_fix_text_loss() {
    // 本二进制只有这一个测试，且尚未启动渲染。
    unsafe { std::env::set_var("ZW_UNBOXED_INLINE_TEXT", "0") };
    let html = r##"<body style="margin:0"><div id="host" style="font-family:Ahem;font-size:20px;font-weight:600"><a id="wrapper" href="#"><span style="display:inline-block;width:16px;height:16px"></span><span style="font-weight:400">repo /</span> agent</a></div></body>"##;
    let doc = zero_dom::parse_html_query_view(html);
    let styles = StyleSystem::new().compute_styles(&doc, &[]);
    let host = doc.get_element_by_id("host").unwrap();
    let wrapper = doc.get_element_by_id("wrapper").unwrap();
    let mut pipeline = RenderPipeline::new(400.0, 300.0);
    pipeline.render_html(html, "");
    let mut host_box = find_box(&pipeline.layout().unwrap().root, host).unwrap().clone();
    assert!(host_box.inline_nested_atomic_nodes.contains(&wrapper));
    // 只验证文本绘制入口。布局若为交互保留了包装盒，移除它并保留原子的布局结果。
    if let Some(index) = host_box
        .children
        .iter()
        .position(|child| child.node_id == Some(wrapper))
    {
        let wrapper_box = host_box.children.remove(index);
        host_box.children.splice(index..index, wrapper_box.children);
    }
    let mut painter = Painter::new();
    painter.paint_text(&host_box, 0.0, 0.0, &styles[&host], Some(&doc), Some(&styles));
    assert!(
        painter.primitives().glyphs.is_empty(),
        "开关关闭时应跳过无直接文本的容器"
    );
}
