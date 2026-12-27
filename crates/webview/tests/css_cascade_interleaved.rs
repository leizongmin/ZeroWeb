//! CSS 级联顺序最小复现（刀㊼）：同选择器重复声明时后声明覆盖先声明——
//! **含交错规则场景**（真实页面：两条 .item-date 规则中间隔十几个其他规则，
//! 真机实报引擎套用了较早的 float:left 而非较晚的 float:none）。

use zero_webview::WebView;

#[test]
fn css_cascade_interleaved_rules_later_wins() {
    // 交错形态：两条 .a 规则中间隔 .b/.c 规则（真实站点 CSS 的典型形态）
    let html = r#"<html><head><style>
.item-date { float: left; width: 120px; }
.item-title { margin: 0; }
.item-info { font-size: 80%; color: #888; }
.item-date { float: none; width: inherit; }
.item-link { font-size: 80%; }
</style></head><body>
<div class="item-date" id="d">DATE</div>
<div class="item-title">T</div>
<div class="item-info">I</div>
<div class="item-link">L</div>
</body></html>"#;
    let mut wv = WebView::new(zero_webview::webview::WebViewConfig::default());
    wv.load_html(&html, None);
    let computed = wv
        .execute_script("getComputedStyle(document.getElementById('d')).float")
        .expect("execute");
    println!("交错规则 computed float = {computed}（期望 none）");

    // 相邻形态（对照）：后声明覆盖先声明
    let html2 = r#"<html><head><style>
.x { float: left; }
.x { float: none; }
</style></head><body><div class="x" id="x">X</div></body></html>"#;
    let mut wv2 = WebView::new(zero_webview::webview::WebViewConfig::default());
    wv2.load_html(&html2, None);
    let adjacent = wv2
        .execute_script("getComputedStyle(document.getElementById('x')).float")
        .expect("execute");
    println!("相邻规则 computed float = {adjacent}（期望 none）");

    assert_eq!(
        computed, "none",
        "CSS 级联：交错规则下同特异性后声明必须覆盖先声明"
    );
    assert_eq!(
        adjacent, "none",
        "CSS 级联：相邻规则下后声明必须覆盖先声明"
    );
}
