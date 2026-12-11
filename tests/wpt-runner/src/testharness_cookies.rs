//! Cookie 兼容 goal（cookies-compat M1 / DC-1）—— document.cookie 读写/属性/可见性
//! 语义上游 testharness window 可执行子集通道。
//!
//! 独立模块而非并入 [`crate::testharness`]（2000 行约束，testharness_webmessaging
//! 先例），经 `pub(crate)` 复用其执行底座（`run_testharness_html_inner` /
//! `apply_wpt_substitutions`），行为与既有通道一致。
//!
//! 用例由 `scripts/goals/18-cookies-compat.sh` 按需拉到 `wpt-data/cookies/`
//! （gitignored，WPT pin 315976933870b34d6ea30e3f6643403edae678ba）。运行面 = 目录
//! 扫描（web-components/webmessaging 先例，skip 规则两侧同源防漂移）+
//! [`cookies_case_skipped`] 内容规则筛减。skip 域（goal Mission 排除面 + 支撑页）
//! 见该函数文档与 fetch 脚本头注释。
//!
//! 语料形态与接线演进：cookies corpus 按「cookie 由谁写入」分层。cookies-compat
//! M1 时代 HTTP 头驱动面（`httpCookieTest` → cookie.py 服务端 Set-Cookie；*.headers
//! 服务端预置）在静态语料 runner 上不可执行，经 [`HEADER_DRIVEN_OVERRIDE`]
//! 就地转标记性 Fail（`zw-static-corpus:` 前缀记账）。wptfyi-network DC-2
//! **cookies sidecar 预置刀**（2026-12-12）回撤第一层的 **sidecar 面**：主文档
//! `.headers` 预置 Set-Cookie 注入（[`cookies_main_doc_set_cookies`] →
//! bootstrap extras 经 WS 桥存储通道预置）＋ `list.py`/`echo-json.py` 回执
//! 端点族（testharness_py_routes::cookies_net，传输回执腿诚实记账）＋
//! `domain/` 入扫描＋ secure `.https` 变体 skip 收窄——sidecar 预置面的 DOM
//! 腿转可执行（domain-attribute-*、secure/set-from-http.https）。
//!
//! `httpCookieTest` 面（cookie.py 置位通道）经 B 探针整案 30s Timeout 定谳
//! **维持标记性 Fail**：pinned helper 清理与读回深度依赖 iframe 漏斗
//! （getAndExpireCookiesForDefaultPathTest → echo-cookie.html load →
//! contentWindow.getCookies；`defaultPath=true` 默认参读回语义必须
//! path-matched iframe，DOM 车道不可替代）——fetch Set-Cookie 消费链
//! （getSetCookie → `_zwCookieSetFromWs`）与 `cookie.py` 端点臂随此面摘除，
//! 挂 iframe 漏斗刀（解码明细见 evidence）。`httpRedirectCookieTest`/
//! `set_prefixed_cookie_via_http_test` 维持标记性 Fail
//! （[`HEADER_DRIVEN_OVERRIDE`]，message 注名精确阻塞面）。
//!
//! 仍挂账的传输域（goal Mission 排除面延续记账）：请求侧 Cookie 附着是引擎面
//! （part01.js s383 现窄化 classic script 车道；页面 fetch init.headers 被 R3221
//! forbidden request-header 门拦——页面 JS 不可附着），`list.py`/`echo-json.py`
//! 回执按空 Cookie 头应答——「不该发送」断言腿真通过、「应发送」腿诚实 Fail；
//! 重定向中间跳响应头对 JS 不可见（R115 漏斗）；SameSite 传输过滤 jar 不建模
//! （jar 不存该属性）。跨源附着/redirect-hop/SameSite 三面挂账引擎刀。
//!
//! 运行环境前提差异：runner 恒 `https://wpt.test`（`isSecureContext === true`）——
//! 上游非安全上下文前提案（文件含 "Non-secure" 期望的 `.html` 非 https 变体）前提
//! 不可达，整案 skip（规则 [`cookies_case_skipped`] 显式清单）；`.https.` 变体前提
//! 满足，照常运行。

use crate::testharness::{
    HarnessStatus, HarnessSubtestResult, apply_wpt_substitutions, corpus_case_timeout, run_testharness_html_inner,
};
use crate::wpt_file_loader::read_corpus_to_string;
use std::path::Path;

/// cookies corpus 扫描子目录（goal Mission 排除面整目录不扫：`samesite/`、
/// `samesite-none-secure/`、`schemeful-same-site/`、`partitioned-cookies/`、
/// `third-party-cookies/`（SameSite/CHIPS/3PC——传输策略域）；`origin-bound-cookies/`
/// （set.py/list.py 传输验证域）。`domain/` 随 cookies sidecar 预置刀入扫描（sidecar
/// 预置 Set-Cookie 可注入；传输腿按上注记账）。helper 目录 `resources/` 不在
/// 扫描面（经 inline extras 内联）。
pub const COOKIES_TEST_SUBDIRS: &[&str] = &[
    "cookies",
    "cookies/attributes",
    "cookies/domain",
    "cookies/encoding",
    "cookies/name",
    "cookies/ordering",
    "cookies/path",
    "cookies/prefix",
    "cookies/secure",
    "cookies/size",
    "cookies/value",
];

/// corpus helper 脚本路径（inline extras 内联——外部 src 脚本提取器不加载）。
const HELPER_COOKIE_TEST: &str = "/cookies/resources/cookie-test.js";
const HELPER_COOKIE_HELPER: &str = "/cookies/resources/cookie-helper.sub.js";
const HELPER_TESTHARNESS_HELPERS: &str = "/cookies/resources/testharness-helpers.js";

/// 传输域/重定向漏斗面标记性 Fail 的精确阻塞面 message（`zw-static-corpus:`
/// 前缀＝基线分类键，不可改）。三个 helper 的阻塞面各别注名：
/// - `httpCookieTest`：**iframe 漏斗**——pinned helper 的清理与断言读回都走
///   `getAndExpireCookiesForDefaultPathTest()`（createElement iframe 载
///   echo-cookie.html → load 事件 → `contentWindow.getCookies()`）；且
///   `defaultPath=true`（默认参）读回语义必须 path-matched iframe——cookie 的
///   default-path 来自 cookie.py 请求 URI（/cookies/resources/），主文档
///   path 不匹配，DOM 车道 `document.cookie` 替代不成立（runner frame 树管道
///   既有挂账）。fetch Set-Cookie 消费面（getSetCookie → `_zwCookieSetFromWs`）
///   随此面摘除，挂 iframe 漏斗刀（消费链已解码：R3222 多值＋scheme 1:1 合成
///   连接 URL，见 evidence）。
/// - `httpRedirectCookieTest`：redirect-hop Set-Cookie 可见性（R115 漏斗中间
///   跳响应头对 JS 不可见）＋请求侧 Cookie 附着（引擎面）＋同一 iframe 漏斗
///   （读回走 getAndExpireCookiesForRedirectTest postMessage iframe 链）。
/// - `set_prefixed_cookie_via_http_test`：请求侧 Cookie 附着（置位走 set.py
///   端点、断言走 list.py 回执——两腿都需 fetch 车道 Cookie 附着，引擎面挂账；
///   页面 fetch init.headers 被 R3221 forbidden request-header 门拦）。
///
/// `set_prefixed_cookie_via_dom_test` 维持 M2 的仅 DOM 面替换（DOM 腿可执行、
/// list.py 回执腿传输域排除）。
const HEADER_DRIVEN_OVERRIDE: &str = r#"
;(function() {
  function zwSkipHeaderDriven(name, reason) {
    return promise_test(function() {
      assert_true(false, reason);
    }, name);
  }
  if (typeof window.httpCookieTest === 'function') {
    window.httpCookieTest = function(cookie, expected, name) {
      return zwSkipHeaderDriven(name, 'zw-static-corpus: httpCookieTest needs iframe funnel (echo-cookie.html cleanup + path-matched readback) — frame tree pipeline pending');
    };
  }
  if (typeof window.httpRedirectCookieTest === 'function') {
    window.httpRedirectCookieTest = function(cookie, expected, name) {
      return zwSkipHeaderDriven(name, 'zw-static-corpus: redirect-hop Set-Cookie visibility + request Cookie attach not executable (iframe funnel headers + fetch-lane attach pending engine knife)');
    };
  }
  if (typeof window.set_prefixed_cookie_via_http_test === 'function') {
    window.set_prefixed_cookie_via_http_test = function(options) {
      return zwSkipHeaderDriven(options.title, 'zw-static-corpus: transport leg needs request Cookie attach (fetch-lane attach pending engine knife)');
    };
  }
  // 混合案（cookies-compat M2，2026-10-12）：set_prefixed_cookie_via_dom_test =
  // DOM 腿（document.cookie 写入 + DOM 可见性断言——可执行）+ list.py 服务端回执腿
  // （传输域排除）。替换为**仅 DOM 面计分**版本：assert_dom_cookie 语义逐字保留
  // （含 erase 前置/清理），回执腿不执行。回执面不可执行性在 evidence /
  // wpt-suites.csv note 记账，不静默。
  if (typeof window.set_prefixed_cookie_via_dom_test === 'function') {
    window.set_prefixed_cookie_via_dom_test = function(options) {
      promise_test(function(t) {
        var name = options.prefix + "prefixtestcookie";
        erase_cookie_from_js(name, options.params);
        t.add_cleanup(function() { erase_cookie_from_js(name, options.params); });
        var value = "foo" + ++window.dom_prefix_counter;
        document.cookie = name + "=" + value + ";" + options.params;
        assert_dom_cookie(name, value, options.shouldExistInDOM);
        // pinned 老版 testharness 的 promise_test 强制返回 thenable（原 helper 的
        // credFetch 链即 thenable；DOM 面同步断言后补 resolved promise）。
        return Promise.resolve();
      }, options.title);
    };
  }
})();
"#;

/// [`COOKIES_TEST_SUBDIRS`] 用例排除规则（goal 契约排除面的 runner 侧镜像）。
/// `relative` 为 wpt-data 相对路径，`source` 为用例原文（内容规则按标记筛减）。
///
/// - 内容标记 `fetch_tests_from_window`（第二 window 测试聚合面——runner 无多
///   window 管道，webmessaging 同门槛）：attributes/domain.sub、
///   attributes/secure-non-secure
/// - 内容标记 `window.open`（第二文档面，同 iframe 门槛）：ordering/ordering.sub
/// - 内容标记 `iframe`（frame 树管道缺失，navigation-compat M3 门槛后随其重入）：
///   cookie-enabled-noncookie-frame、navigated-away、path/default、path/match
/// - 内容标记 `new WebSocket(`/`wss:`（WebSocket 握手 Set-Cookie 面——workers/
///   ws 管道域）：secure/set-from-ws、set-from-wss
/// - 内容标记 `Non-secure`（非安全上下文前提案——runner 恒 https，前提不可达）：
///   prefix 非 .https 变体（document-cookie.non-secure、__host/-secure
///   document-cookie/header 的 `.html` 变体）
/// - 显式清单 `secure/set-from-dom.sub.html`、`secure/set-from-http.sub.html`
///   （非安全上下文前提——源无 "Non-secure" 字面量：Secure cookie 于非安全来源
///   拒设/拒收前提在恒 https runner 不可达；.https 姊妹案 sidecar 注入后照常运行）
/// - 显式清单 `domain/domain-attribute-idn-host.sub.https.html`（IDN host——runner
///   host 别名集窄收 wpt.test+www1.wpt.test，testharness.rs:7188，IDN 面不可达）
/// - `.html` 不含 `testharness`（同目录无 harness 支撑页；helper 目录不在扫描面）
pub(crate) fn cookies_case_skipped(relative: &str, source: &str) -> bool {
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    if source.contains("fetch_tests_from_window")
        || source.contains("window.open")
        || source.contains("iframe")
        || source.contains("new WebSocket(")
        || source.contains("wss:")
        || source.contains("Non-secure")
    {
        return true;
    }
    matches!(
        relative,
        "cookies/secure/set-from-dom.sub.html"
            | "cookies/secure/set-from-http.sub.html"
            | "cookies/domain/domain-attribute-idn-host.sub.https.html"
    )
}

/// 主文档 `.headers` sidecar 的 Set-Cookie 行提取（cookies sidecar 预置刀）——服务端
/// 预置通道的 runner 侧承接：wptserve 对页面响应附 sidecar 全头，runner 静态
/// 语料无响应头通道，转为 bootstrap extras 在页脚本前经 WS 桥存储通道预置
/// （与 fetch 通道 `wpt_sidecar_headers` 同解析序：`[section]`/`#`/`;` 忽略、
/// `key: value`；双形 `{path}.headers` / `{path}.sub.headers` 先 `P.headers`
/// 后 `P.sub.headers`——corpus 两形并存：`*.sub.html.headers` 与
/// `*.sub.https.html.sub.headers`）。值走服务端模板替换（`{{host}}` → wpt.test）。
/// https://wptserve.readthedocs.io/en/latest/pages/handlers.html#headers-files
fn cookies_main_doc_set_cookies(wpt_root: &Path, relative: &str) -> Vec<String> {
    let mut text = match read_corpus_to_string(wpt_root.join(format!("{relative}.headers"))) {
        Ok(text) => text,
        Err(_) => match read_corpus_to_string(wpt_root.join(format!("{relative}.sub.headers"))) {
            Ok(text) => text,
            Err(_) => return Vec::new(),
        },
    };
    text = apply_wpt_substitutions(&text);
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('[') && !line.starts_with('#') && !line.starts_with(';'))
        .filter_map(|line| line.split_once(':'))
        .filter(|(key, _)| key.trim().eq_ignore_ascii_case("set-cookie"))
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect()
}

/// sidecar Set-Cookie 的 bootstrap extras 体——页脚本前经 WS 桥存储通道预置。
/// 合成连接 URL `wss://wpt.test/<relative>`（`_zwCookieSetFromWs` 协议门只收
/// ws:/wss:；页面恒 https 服务 → wss 1:1 合成；host/path 取页面归一路径，
/// default-path 由 requestPath 派生）。cookie 原文经 serde_json 转义嵌入
///（合法 JS 字面量——CTL 面 name/value 案的 \u0000 等控制字符按 JSON 转义
/// 保真穿透，jar 侧 CTL 拒收语义照常判）。
fn cookies_sidecar_bootstrap(set_cookies: &[String], relative: &str) -> String {
    let mut js = String::from(
        r#"
;(function () {
  var setFromWs = globalThis._zwCookieSetFromWs;
  if (typeof setFromWs !== 'function') return;
  var raws = ["#,
    );
    for (index, raw) in set_cookies.iter().enumerate() {
        if index > 0 {
            js.push(',');
        }
        js.push_str(&serde_json::to_string(raw).unwrap_or_else(|_| "\"\"".to_string()));
    }
    js.push_str(&format!(
        r#"];
  var synth = "wss://wpt.test/{relative}";
  for (var i = 0; i < raws.length; i++) {{
    try {{ setFromWs(raws[i], synth); }} catch (_eB) {{}}
  }}
}})();
"#
    ));
    js
}

/// bootstrap 挂靠 helper 选点——页面真实引用的 helper 标签（`replace_script_source`
/// 只原位替换，无标签 no-op）。优先序 = 页面常见引用序回退（cookie-helper.sub.js
/// → testharness-helpers.js → cookie-test.js）；全无引用的页面拿不到注入（其
/// 子测试按语义诚实 Fail，账面可见）。
fn cookies_bootstrap_anchor(source: &str, helpers: &[(&'static str, String)]) -> Option<usize> {
    for path in [HELPER_COOKIE_HELPER, HELPER_TESTHARNESS_HELPERS, HELPER_COOKIE_TEST] {
        if source.contains(path)
            && let Some(index) = helpers.iter().position(|(helper_path, _)| *helper_path == path)
        {
            return Some(index);
        }
    }
    None
}

/// Run the imported upstream cookies window subset
/// （cookies-compat goal M1 / DC-1 → wptfyi-network DC-2 cookies sidecar 预置刀）。filter
/// 按路径子串过滤（如 `prefix/`、`attributes/`——基线按面分类）。
pub fn run_cookies_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let harness_source = match read_corpus_to_string(wpt_root.join("resources/testharness.js")) {
        Ok(source) => source,
        Err(error) => {
            return vec![(
                "resources/testharness.js".to_string(),
                vec![HarnessSubtestResult {
                    name: "load testharness.js".into(),
                    status: HarnessStatus::Fail,
                    message: Some(error.to_string()),
                }],
            )];
        }
    };
    // corpus helper 源（{{host}} 等服务端模板就地替换——上游 wptserve 对 .sub.js 同
    // 语义）；缺失按 Fail 记账不静默（引用它的用例会拿到失败子测试，账面可见）。
    // 传输域标记 Fail 覆盖追加 cookie-test.js/cookie-helper.sub.js（页面引用其
    // 一根才生效；replace_script_source 原位换标签——覆盖在页内联脚本之前执行，
    // 时序与上游 helper 加载一致）。
    let mut helpers: Vec<(&'static str, String)> = Vec::new();
    for path in [HELPER_COOKIE_TEST, HELPER_COOKIE_HELPER, HELPER_TESTHARNESS_HELPERS] {
        let source = read_corpus_to_string(wpt_root.join(path.trim_start_matches('/')))
            .map(|source| apply_wpt_substitutions(&source));
        let mut source = source.unwrap_or_else(|error| format!("/* helper load failed: {error} */"));
        if path == HELPER_COOKIE_TEST || path == HELPER_COOKIE_HELPER {
            source.push_str(HEADER_DRIVEN_OVERRIDE);
        }
        helpers.push((path, source));
    }

    let mut cases = Vec::new();
    for subdir in COOKIES_TEST_SUBDIRS {
        let Ok(entries) = std::fs::read_dir(wpt_root.join(subdir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().to_string();
            // cookies corpus 全部为 .html 形态（无 .any.js/.window.js 变体）。
            if !file_name.ends_with(".html") {
                continue;
            }
            let relative = format!("{subdir}/{file_name}");
            if filter.is_some_and(|filter| !relative.contains(filter)) {
                continue;
            }
            let Ok(source) = read_corpus_to_string(&path) else {
                continue;
            };
            if cookies_case_skipped(&relative, &source) {
                continue;
            }
            // 用例源同走服务端模板替换（.sub 形态——attributes-ctl/size 案含 {{host}}）。
            let substituted = apply_wpt_substitutions(&source);
            // 预置刀 per-case extras：helper 底座克隆＋主文档 sidecar Set-Cookie
            // bootstrap 挂靠（clone 三 helper 小串/案，≈90 案成本可忽略；bootstrap
            // 仅 sidecar 存 Set-Cookie 时注入）。
            let mut case_helpers = helpers.clone();
            let set_cookies = cookies_main_doc_set_cookies(wpt_root, &relative);
            if !set_cookies.is_empty()
                && let Some(anchor) = cookies_bootstrap_anchor(&substituted, &case_helpers)
            {
                case_helpers[anchor]
                    .1
                    .push_str(&cookies_sidecar_bootstrap(&set_cookies, &relative));
            }
            let extra_refs: Vec<(&str, &str)> = case_helpers
                .iter()
                .map(|(path, source)| (*path, source.as_str()))
                .collect();
            let results = run_testharness_html_inner(
                wpt_root,
                &relative,
                &substituted,
                &harness_source,
                &extra_refs,
                corpus_case_timeout(),
            );
            cases.push((relative, results));
        }
    }
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
