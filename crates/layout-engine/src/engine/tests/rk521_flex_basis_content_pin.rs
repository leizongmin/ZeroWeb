//! rk521 刀㉑ 探针（css-flexbox-1 §7.2.2 flex-basis:content + §9.2.2.B）：content 基
//! item 的主轴 size property 视为 auto——声明 width（column 时 height）不钉主轴，
//! flex base size 取 max-content。converter 把 Content 映射 auto 丢语义（taffy 无
//! content keyword），tree build 域门 htb 父 flex 容器清主轴 size 槽，taffy
//! determine_flex_base_size 的 `flex_basis.or(main_size)` 双 None 落 §9.2.2.E
//! max-content 测量。WPT flexbox-flex-basis-content-001a/b 容器 2 锚形
//!（声明 main size 0/40/20/10/8px 全忽略）。
//!
//! 注意：本文件断言在 unit 环境**不区分**修复前后（runner 环境的声明宽钉面经
//! 树建后 pass 重写，unit 裸 engine 不复现；A/B 实证双态同绿）——真守护是常驻
//! WPT reftest flexbox-flex-basis-content-001a/b。此处仅 pin 转换契约的 spec
//! 行为（content 基 → 主轴槽清 → 内容基 base）。

/// 布局 inline HTML 并取指定 id 盒（视口 800×600；rk519 同构）。
fn rk521_box(html: &str, css: &str, id: &str) -> crate::types::LayoutBox {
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

/// row 容器内 `flex-basis:content; width:8px` 文本叶 item（001a 容器 2 锚形）：声明
/// width 须被忽略，base 取文本 max-content（~78 > 8）——旧径 converter Content→auto
/// 且 width 槽保留 length(8)，base=8。文本叶即语料案人群（非替换无树建期覆写）。
#[test]
fn rk521_row_content_basis_ignores_declared_main_width() {
    let item = rk521_box(
        r#"<body><div class="container"><div id="item">aaaaaa bbbbbb</div></div></body>"#,
        r#"
        .container { display: flex; width: 200px; height: 50px; }
        #item { flex-basis: content; flex-shrink: 0; min-width: 0; width: 8px; font: 10px sans-serif; }
        "#,
        "item",
    );
    assert!(
        item.width > 20.0,
        "flex-basis:content 的 item 声明 width:8px 应被忽略，base 取文本 max-content（>20），got {}",
        item.width
    );
}

/// column 容器镜像：`flex-basis:content; height:8px` 文本叶 item 的声明 height 不钉
/// 主轴，base 取行盒高（10px 字行高 > 8.5）——旧径 base=8。
#[test]
fn rk521_column_content_basis_ignores_declared_main_height() {
    let item = rk521_box(
        r#"<body><div class="container"><div id="item">x</div></div></body>"#,
        r#"
        .container { display: flex; flex-direction: column; width: 50px; height: 200px; }
        #item { flex-basis: content; flex-shrink: 0; min-height: 0; height: 8px; font: 10px sans-serif; }
        "#,
        "item",
    );
    assert!(
        item.height > 8.5,
        "flex-basis:content 的 item 声明 height:8px 应被忽略，base 取行盒高（>8.5），got {}",
        item.height
    );
}
