//! CSS 级联顺序最小复现（刀㊼）：同一选择器重复声明时，**后声明覆盖先声明**是
//! CSS 级联的基本规则（Equal specificity → later wins）。morning.work 真实
//! 页面实报：站点 CSS 先 `.item-date{float:left}` 后 `.item-date{float:none}`
//! ——我们的引擎套用了前者（日期浮左、条目紧凑 34-48px），Chrome 套用后者
//! （堆叠、条目 150+px）——页面高度差一倍的根因。

use zero_webview::WebView;

#[test]
fn css_cascade_later_rule_wins_float() {
    let html = r#"<html><head><style>
.item-date { float: left; width: 120px; }
.item-date { float: none; }
</style></head><body>
<div class="item-date" id="d">DATE</div>
</body></html>"#;
    let mut wv = WebView::new(zero_webview::webview::WebViewConfig::default());
    wv.load_html(&html, None);
    let computed = wv
        .execute_script("getComputedStyle(document.getElementById('d')).float")
        .expect("execute");
    println!("computed float = {computed}（期望 none——后声明覆盖先声明）");
    assert_eq!(
        computed, "none",
        "CSS 级联：同特异性后声明必须覆盖先声明（later rule wins）"
    );
}
