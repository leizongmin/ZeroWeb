//! float 布局下沉（float-drop）行为验证（刀㊼ 2026-12-28）。
//!
//! morning.work 真实页面结构：`.item-date` 浮动 + `.item-main` 浮动——窄视口
//! （361-393 CSS）下浮动+后续内容放不下时应**下沉**到浮动元素下方（CSS float
//! 规范），条目高度才会与 Chrome 一致。真机实报：我们的渲染每篇 ~76px（压缩）
//! vs Chrome ~150-175px——怀疑 float-drop 未实现或行为不符。

use zero_webview::WebView;

const FLOAT_PAGE: &str = r##"<!DOCTYPE html>
<html><head><meta charset="utf-8"><style>
body { margin: 0; font: 16px serif; }
.item-date { float: left; width: 120px; padding: 4px; background: #eee; }
.item-main { margin-left: 20px; }
li { list-style: none; margin: 20px 0; border-top: 1px solid #ddd; clear: both; }
</style></head><body>
<ul>
<li class="item">
  <div class="item-date">2024-01-01</div>
  <div class="item-main"><a href="https://example.com/long-title-test">这是文章标题会换行的测试条目内容比较长一些</a></div>
</li>
</ul>
</body></html>"##;

#[test]
fn float_drop_behavior_at_narrow_viewport() {
    let mut wv = WebView::new(zero_webview::webview::WebViewConfig::default());
    // 393 CSS 宽（Android 真机视口）——120px 浮动 + 20px 边距 + 长内容：
    // Chrome 行为 = 内容放不下时**下沉**到浮动元素下方（条目变高 ~150px+）
    wv.load_html(FLOAT_PAGE, None);
    let li_h = wv
        .execute_script(
            "Math.round(document.querySelector('li.item').getBoundingClientRect().height)",
        )
        .expect("li height");
    let main_top = wv
        .execute_script(
            "Math.round(document.querySelector('.item-main').getBoundingClientRect().top)",
        )
        .expect("main top");
    let date_bottom = wv
        .execute_script(
            "Math.round(document.querySelector('.item-date').getBoundingClientRect().bottom)",
        )
        .expect("date bottom");
    println!("li_h={li_h} main_top={main_top} date_bottom={date_bottom}");
    println!(
        "判定：main_top 应 ≥ date_bottom（内容下沉到浮动元素下方，Chrome 行为）；\
         若 main_top < date_bottom = 内容与浮动并排挤压（float-drop 未实现/不符）"
    );
}
