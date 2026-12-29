use zero_webview::{WebView, WebViewConfig};

#[test]
fn append_reports_the_previous_child_and_preserves_pending_order() {
    let mut webview = WebView::new(WebViewConfig {
        width: 800,
        height: 600,
        ..Default::default()
    });
    webview.load_html("<!doctype html><div id='host'>seed<i id='tail'>tail</i></div>", None);
    let result = webview
        .execute_script(
            r#"
        var host = document.getElementById('host');
        var observer = new MutationObserver(function () {});
        observer.observe(host, {childList: true});
        var first = document.createElement('b');
        first.id = 'first';
        host.appendChild(first);
        var fragment = document.createDocumentFragment();
        var second = document.createElement('b');
        var third = document.createElement('b');
        second.id = 'second';
        third.id = 'third';
        fragment.appendChild(second);
        fragment.appendChild(third);
        host.appendChild(fragment);
        var records = observer.takeRecords();
        JSON.stringify({
          previous: records.map(function (record) { return record.previousSibling && record.previousSibling.id; }),
          next: records.map(function (record) { return record.nextSibling === null; }),
          order: Array.from(host.children, function (child) { return child.id; }),
          added: records.map(function (record) {
            return Array.from(record.addedNodes, function (child) { return child.id; });
          })
        })
    "#,
        )
        .unwrap();
    assert_eq!(
        result,
        r#"{"previous":["tail","first"],"next":[true,true],"order":["tail","first","second","third"],"added":[["first"],["second","third"]]}"#,
    );
}
