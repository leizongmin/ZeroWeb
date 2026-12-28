//! py 端点路由底座（46 号 runner-net-infra M3 框架化）——fetch handler 闭包体
//! 自 testharness.rs 整体迁出的底座切片：案级 12 项 stash/状态收敛
//! [`PyEndpointCtx`]，分派入口 [`dispatch`]。臂序（先命中先返回）与行为
//! 逐字节保持（全量 A/B 门禁，见 goal 基线归因档）。注册表化（保序
//! `PyRoute` 表 + 端点注册项）按族分批落账：本切片先承载迁出体，后续
//! 批次把 `if` 臂逐族转注册项并迁四 fetcher 闭包臂（蓝图见 py 普查档 §三）。
//!
//! handler 按端点族分文件：[`site`]（站点/先例）、[`xhr`]、[`xhr_endpoints`]（
//! xhr 端点缺口族 21 臂，wptfyi-network DC-2 刀xhr-ep）、[`fetch`]、[`es`]、
//! [`misc`]、[`security_features`]（gen 生成簇 14 端点族，wptfyi-network DC-2
//! 分片一）——本文件只留底座（类型/表/分派），子模块经 glob use 反供表项。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub(crate) use crate::testharness::{
    CachePyStash, CredentialCookieStash, HARNESS_LOADED_TAIL_CALL, HARNESS_REPORTER_SOURCE, ServeCustomResponseStash,
    WPT_TOKEN_STASH, ZW_ONE_PX_PNG, ZW_S288_404_PNG, ZW_S295_BLUE_10, ZW_S295_GREEN_100,
    apply_harness_completion_patch, apply_wpt_substitutions_for_page, es_status_reconnect_response,
    inline_local_scripts_with_anchor, serve_interactions_stylesheet, sniff_document_encoding, wpt_add_fetch_metadata,
    wpt_apply_get_query_substitutions, wpt_apply_header_or_default_substitutions, wpt_cache_py_fixture,
    wpt_load_error_events_response, wpt_pipe_headers, wpt_pipe_status, wpt_pipe_trickle_delay, wpt_query_value,
    wpt_query_value_bytes, wpt_sidecar_headers, wpt_static_resource_headers, wpt_status_text, wpt_url_path,
};
// 47 号 http-cache goal M3：fetch/http-cache 端点族 stash 类型回供构建点
//（testharness.rs PyEndpointCtx 构建处显式注记用）。
pub(crate) use http_cache::HttpCachePyStash;

mod cookies_net;
// 刀cspreport（wptfyi-network）：CSP 违规 report 端点族——
// `/reporting/resources/report.py`（语料 report-uri / checkReport retrieve 臂）。
mod csp_report;
mod es;
mod fetch;
mod fetch_security;
mod fsmall;
mod http_cache;
mod metadata_net;
mod misc;
mod range_endpoints;
mod security_features;
mod site;
mod worklets;
mod xhr;
mod xhr_endpoints;
use cookies_net::*;
// 刀cspreport（wptfyi-network）：CSP 违规 report 端点族 handler 与 stash 类型
//（mod.rs 注册项 + PyEndpointCtx 字段 + testharness.rs 构建点消费）。
pub(crate) use csp_report::CspReportStash;
use csp_report::route_csp_report_py;
use es::*;
use fetch::*;
use fetch_security::*;
use fsmall::*;
use http_cache::*;
use metadata_net::*;
use misc::*;
use range_endpoints::*;
use security_features::*;
use site::*;
use worklets::*;
use xhr::*;
use xhr_endpoints::*;
// 刀nosniff-corp：script 分表 js.py/worker.py 臂共用的 body 派生与图片解码
// 通道臂回供（testharness.rs script 臂区 / wpt_data_image_fetcher 消费）。
pub(crate) use fetch_security::{fetchsec_image_arm, fetchsec_js_body};
// wptfyi-network DC-2 blob-url-inherits：嵌套文档 testdriver 文件臂 JS 体——
// script fetcher 通道（testharness.rs script 臂区）与网络 fetch 臂同体复用。
pub(crate) use misc::resources_testdriver_stub_js;
// 刀k323：refresh-with-svg.py SVG 体常量回供（testharness.rs img 通道臂消费，
// py 臂 route_refresh_subresource_py 同源）。
pub(crate) use site::REFRESH_WITH_SVG_BODY;
// wptfyi-network DC-2 分片一：gen 端点族 stash 类型与 script fetcher 臂回供
//（testharness.rs PyEndpointCtx/ScriptRouteCtx 构建点与字段共用）；刀mixed-3
// 回供进程级单例与 ws fixture `/stash_responder` 臂（testharness.rs 案 runner
// 克隆点 + ws_fixture.rs 握手段）。
pub(crate) use security_features::{
    SecurityFeaturesStash, global_stash, secfeat_image_arm, secfeat_script_arm, secfeat_ws_stash_action,
};
// wptfyi-network DC-2 刀fetch-metadata：metadata 端点族 stash 类型回供构建点
//（testharness.rs PyEndpointCtx 构建处 + security_features.rs test 包装）。
pub(crate) use metadata_net::MetadataStash;
// 刀range-shard（wptfyi-network DC-2 fetch/api 余量分片二刀）：range 端点族
// stash 类型回供构建点（testharness.rs PyEndpointCtx 构建处）。
pub(crate) use range_endpoints::RangeStash;

/// fetch handler 案级上下文——原闭包捕获的 12 项 per-case 状态收敛；各表
/// 语义注释随原声明保留在 testharness.rs 构建点（handler per-case 构建、
/// 案内键自清、跨案零泄漏）。
pub(crate) struct PyEndpointCtx {
    pub(crate) root: PathBuf,
    pub(crate) serve_custom_stash: ServeCustomResponseStash,
    pub(crate) cred_cookies: CredentialCookieStash,
    pub(crate) beacon_stash: Arc<Mutex<HashMap<String, String>>>,
    pub(crate) link_sheet_stash: Arc<Mutex<HashMap<String, u32>>>,
    pub(crate) alt_no_store_switch: Arc<Mutex<bool>>,
    pub(crate) img_and_stash: Arc<Mutex<HashMap<String, u32>>>,
    pub(crate) get_set_cookie_stash: Arc<Mutex<std::collections::BTreeMap<String, (String, bool)>>>,
    pub(crate) es_cookie_stash: Arc<Mutex<std::collections::BTreeMap<String, String>>>,
    // wptfyi-html 批十二：speculative-parsing stash.py 端点（put 覆写 / take 取走
    // 清空——上游 wptserve server.stash 语义；键 = token() uuid）。per-case 构建、
    // 案内键自清，语义注记见构建点（testharness.rs wpt_data_fetch_handler_with_stash）。
    pub(crate) speculative_stash: Arc<Mutex<HashMap<String, String>>>,
    // wptfyi-html 批十三：query-encoding 资源面 stash.py 端点（`?id=` uuid 键 →
    // put 记录的 q 原文；put 覆写、take 取走清空——上游 wptserve server.stash
    // 语义）。per-case 构建、案内键自清、跨案零泄漏，语义注记见构建点
    //（testharness.rs wpt_data_fetch_handler_with_stash）。
    pub(crate) query_encoding_stash: Arc<Mutex<HashMap<String, String>>>,
    pub(crate) vary_value_override: Arc<Mutex<Option<String>>>,
    pub(crate) cache_py_stash: CachePyStash,
    // 47 号 http-cache goal M3：fetch/http-cache 语料端点（resources/http-cache.py
    // 状态机）的案级观察 stash（uuid → 请求态序列；take/put-back = remove/insert，
    // dispatch=state 与 test 分支首步取走。per-case 构建、案内键自清、跨案零泄漏，
    // 与 cache_py_stash 同款）。
    pub(crate) http_cache_py_stash: HttpCachePyStash,
    // wptfyi-network DC-2 分片一：gen 生成簇端点族（common/security-features/
    // subresource/*.py）案级 stash——`(path, key)` → 值，announce/purge/take 恒
    // path=/mixed-content；与 script fetcher 臂共享同一 Arc（script.py purge 在
    // `<script src>` 通道发生，announce/take 在 fetch 桥 xhr.py 通道发生）。
    // per-case 构建、案内键自清、跨案零泄漏；语义注记见 security_features.rs。
    pub(crate) secfeat_stash: SecurityFeaturesStash,
    // wptfyi-network DC-2 刀fetch-metadata：fetch/metadata/resources/ 端点族
    //（record-headers.py / record-header.py）案级 stash（uuid → 记录头 JSON；
    // put 首写胜出、retrieve/take 取走清空——上游 wptserve server.stash 语义
    // 1:1。per-case 构建、案内键自清、跨案零泄漏，语义注记见
    // testharness_py_routes::metadata_net）。
    pub(crate) metadata_stash: MetadataStash,
    // 刀cspreport（wptfyi-network）：CSP 违规 report 端点族（
    // /reporting/resources/report.py）案级 stash——reportID uuid 键 → csp-report
    // JSON 体列表；put append / retrieve take。投递臂 = shim SPV 派发点
    // __zw_fetch POST（report-uri 通道），retrieve 臂 = checkReport XHR。
    // per-case 构建、案内键自清、跨案零泄漏，语义注记见 csp_report.rs。
    pub(crate) report_stash: CspReportStash,
    // 刀range-shard：fetch/range/resources/ 端点族（long-wav.py / stash-take.py
    // 两臂共享）案级 stash（uuid 键 → 值；take/put = remove/insert——上游
    // wptserve server.stash `/fetch/range/` path 域语义 1:1。per-case 构建、
    // 案内键自清、跨案零泄漏，语义注记见 testharness_py_routes::range_endpoints）。
    pub(crate) range_stash: RangeStash,
    #[allow(dead_code)]
    // 与外层 wpt_cache_py_wrapped_handler 共享同一 Arc（包裹器承载缓存语义；dispatch 内 cache.py 臂直调 fixture）——切片对齐保留
    pub(crate) case_cache: Arc<Mutex<zero_net::HttpCache>>,
}

/// py 端点路由匹配谓词——沿既有臂口径（py 普查档 §三：路径全等；
/// 目录+文件名后缀、裸后缀与复合谓词按臂原条件 1:1 引入）。
pub(crate) enum PyRouteMatch {
    /// 路径全等（归一后 clean；空串 = 站点根）。
    Exact(&'static str),
    /// 路径全等多臂 OR（同族多端点共享 handler）。
    Exacts(&'static [&'static str]),
    /// 目录前缀 + 单文件名后缀。
    DirSuffix { dir: &'static str, suffix: &'static str },
    /// 目录前缀 + 多文件名后缀任一（原 `starts_with && (ends_with || …)` 臂）。
    DirSuffixes {
        dir: &'static str,
        suffixes: &'static [&'static str],
    },
    /// 裸文件名后缀（任意目录——原无前缀条件的 ends_with 臂）。
    Suffix(&'static str),
    /// 复合谓词（fn 指针——原组合条件臂）。
    Custom(PyPredicate),
}

impl PyRouteMatch {
    fn test(&self, clean: &str, req: &zero_engine::fetch_bridge::FetchRequest) -> bool {
        match self {
            Self::Exact(path) => clean == *path,
            Self::Exacts(paths) => paths.contains(&clean),
            Self::DirSuffix { dir, suffix } => clean.starts_with(dir) && clean.ends_with(suffix),
            Self::DirSuffixes { dir, suffixes } => {
                clean.starts_with(dir) && suffixes.iter().any(|s| clean.ends_with(s))
            }
            Self::Suffix(suffix) => clean.ends_with(suffix),
            Self::Custom(pred) => pred(clean, req),
        }
    }
}

/// 路由处理器签名——ctx 案级状态 + clean（归一路径，无 query）+
/// path_part（归一路径，含 query）+ 原请求；`Some` = 终答（Ok/Err
/// 均交付），`None` = 未命中，落穿下一臂（承载既有臂内条件不返回
/// 即续链语义）。
pub(crate) type PyRouteHandler = fn(
    &PyEndpointCtx,
    &str,
    &str,
    &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>>;

/// 复合谓词签名（clean + 请求；纯函数，静态表内联不可表达时用）。
pub(crate) type PyPredicate = fn(&str, &zero_engine::fetch_bridge::FetchRequest) -> bool;

/// py 端点路由注册项（py 普查档 §三蓝图）——保序注册表行；表序 =
/// 既有 if 链臂序（先命中先返回），新端点 = 注册项声明。
pub(crate) struct PyRoute {
    pub(crate) matches: PyRouteMatch,
    pub(crate) handle: PyRouteHandler,
}

/// 保序注册表——首批迁入 dispatch 链头 12 条全等匹配臂（切片二，
/// 行为逐字节保持）；后续批次按臂序前缀推进注册项直至 84 臂全量
/// 迁入。
fn py_routes() -> &'static [PyRoute] {
    &[
        PyRoute {
            matches: PyRouteMatch::Exact(""),
            handle: route_root_page,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/api/request/resources/cache.py"),
            handle: route_cache_py,
        },
        // 47 号 http-cache goal M3 语料导入：fetch/http-cache 端点族（须先于
        // 尾部非 GET 405 门——invalidate/post-patch 语料的 PUT/DELETE 直达）。
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/http-cache/resources/http-cache.py"),
            handle: route_http_cache_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exacts(&[
                "fetch/http-cache/resources/cached_pragma_rand.py",
                "fetch/http-cache/resources/cached_pragma_immutable_rand.py",
            ]),
            handle: route_cached_pragma_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("cookies/resources/set-cookie.py"),
            handle: route_set_cookie,
        },
        // cookies sidecar 预置刀（wptfyi-network DC-2）——cookies/resources/
        // 传输回执端点族（活引用集 list.py/echo-json.py；cookie.py 随
        // httpCookieTest iframe 漏斗定谳摘除；刀面收窄与传输腿注记见
        // cookies_net.rs 模块头）。set.py 随 fetch 车道 Cookie 附着刀入册
        //（set_prefixed_cookie_via_http_test 置位/清理通道）。
        PyRoute {
            matches: PyRouteMatch::Exact("cookies/resources/list.py"),
            handle: route_cookies_list_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("cookies/resources/echo-json.py"),
            handle: route_cookies_echo_json_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("cookies/resources/set.py"),
            handle: route_cookies_set_py,
        },
        // wptfyi-network DC-2 iframe 漏斗刀——cookie.py 复活（httpCookieTest 置位
        // 通道；语义注记见 cookies_net.rs route_cookies_cookie_py）。
        PyRoute {
            matches: PyRouteMatch::Exact("cookies/resources/cookie.py"),
            handle: route_cookies_cookie_py,
        },
        // wptfyi-network DC-2 iframe 漏斗刀——/resources/testdriver(-vendor).js
        // 嵌套文档文件臂（顶层页走 TESTDRIVER_STUB 标签替换不经本臂；嵌套面
        // 语义注记见 misc.rs route_resources_testdriver_stub）。
        PyRoute {
            matches: PyRouteMatch::Exacts(&["resources/testdriver.js", "resources/testdriver-vendor.js"]),
            handle: route_resources_testdriver_stub,
        },
        PyRoute {
            matches: PyRouteMatch::Custom(|clean, _| {
                clean == "cookiestore/resources/cookie_helper.py"
                    || clean.starts_with("cookiestore/resources/cookie_helper.py/")
            }),
            handle: route_cookiestore_cookie_helper_py,
        },
        // 刀fetch-metadata（wptfyi-network DC-2 fetch/api 余量分片首刀）——
        // fetch/metadata/resources/ 端点族（活引用集 record-headers.py/echo-as
        // -json.py/record-header.py；键前缀响应形与暂缓臂记账见 metadata_net.rs
        // 模块头）。
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/metadata/resources/record-headers.py"),
            handle: route_metadata_record_headers_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/metadata/resources/record-header.py"),
            handle: route_metadata_record_header_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/metadata/resources/echo-as-json.py"),
            handle: route_metadata_echo_as_json_py,
        },
        // 刀nosniff-corp（wptfyi-network DC-2 fetch/api 余量分片次刀）——fetch/
        // nosniff + fetch/cross-origin-resource-policy 端点族（门消费臂在 engine
        // shim；worker/importScripts 页走 script 分表臂，不在本表）。nosniff.py
        // 原始头注入（status 220 + `?nosniff=` \r\n 多行头）须在静态回退臂前——
        // .py 静态读会泄漏 Python 源。语义注记与上游对照见 fetch_security.rs
        // 模块头。
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/nosniff/resources/nosniff.py"),
            handle: route_fetchsec_nosniff_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/nosniff/resources/js.py"),
            handle: route_fetchsec_js_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/nosniff/resources/css.py"),
            handle: route_fetchsec_css_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/nosniff/resources/image.py"),
            handle: route_fetchsec_nosniff_image_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/cross-origin-resource-policy/resources/hello.py"),
            handle: route_fetchsec_corp_hello_py,
        },
        // 刀evframe（wptfyi-network DC-2 unsafe-eval iframe 面）：帧装载页自带
        // CSP 响应头交付（eval-in-iframe.html 的 iframe-in-iframe / parent-in-
        // iframe 判据面——此前 .py 原文经静态兜底臂服出、CSP 头缺席）。
        PyRoute {
            matches: PyRouteMatch::Exact("content-security-policy/unsafe-eval/support/echo-eval-with-policy.py"),
            handle: route_fetchsec_echo_eval_policy_py,
        },
        // 刀304csp（wptfyi-network 304-response 簇）：帧装载页 CSP 头交付 +
        // 条件重验近似（304-response-should-update-csp 200/304 两臂——首见序
        // 判定与缓存体重放注记见 fetch_security.rs 臂文档）。
        PyRoute {
            matches: PyRouteMatch::Exact("content-security-policy/generic/support/304-response.py"),
            handle: route_fetchsec_csp_304_response_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/cross-origin-resource-policy/resources/script.py"),
            handle: route_fetchsec_corp_script_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/cross-origin-resource-policy/resources/image.py"),
            handle: route_fetchsec_corp_image_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/cross-origin-resource-policy/resources/redirect.py"),
            handle: route_fetchsec_corp_redirect_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("FileAPI/file/resources/echo-content-escaped.py"),
            handle: route_echo_content_escaped,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("html/semantics/document-metadata/the-link-element/stylesheet.py"),
            handle: route_link_element_stylesheet,
        },
        PyRoute {
            matches: PyRouteMatch::Exact(
                "html/semantics/document-metadata/interactions-of-styling-and-scripting/stylesheet.py",
            ),
            handle: route_interactions_stylesheet,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("html/semantics/scripting-1/the-script-element/serve-custom-response.py"),
            handle: route_serve_custom_response,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("html/semantics/document-metadata/the-link-element/resources/css.py"),
            handle: route_link_css_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact(
                "html/semantics/embedded-content/the-img-element/resources/referrer-checker-img.py",
            ),
            handle: route_referrer_checker_img,
        },
        PyRoute {
            matches: PyRouteMatch::Exact(
                "html/semantics/embedded-content/the-img-element/404-response-with-actual-image-data.py",
            ),
            handle: route_404_response_with_image,
        },
        PyRoute {
            matches: PyRouteMatch::Exact(
                "html/semantics/embedded-content/the-img-element/resources/image-alternate-no-store.py",
            ),
            handle: route_image_alternate_no_store,
        },
        PyRoute {
            matches: PyRouteMatch::Exact(
                "html/semantics/embedded-content/the-img-element/resources/image-and-stash.py",
            ),
            handle: route_image_and_stash,
        },
        PyRoute {
            matches: PyRouteMatch::Exacts(&[
                "beacon/resources/inspect-header.py",
                "beacon/resources/content-type-and-body.py",
                "beacon/resources/url-echo.py",
            ]),
            handle: route_beacon_inspect_header,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("service-workers/service-worker/resources/fetch-with-body-worker.py"),
            handle: route_fetch_with_body_worker,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/upload.py",
            },
            handle: route_xhr_upload,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/form.py",
            },
            handle: route_xhr_form,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/echo-content-type.py",
            },
            handle: route_xhr_echo_content_type,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffixes {
                dir: "fetch/api/resources/",
                suffixes: &["/echo-content.py", "/echo-content.h2.py"],
            },
            handle: route_fetch_echo_content,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/access-control-origin-header.py",
            },
            handle: route_xhr_access_control_origin_header,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/over-1-meg.txt",
            },
            handle: route_xhr_over_1_meg,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/access-control-basic-allow-star.py",
            },
            handle: route_xhr_basic_allow_star,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffixes {
                dir: "xhr/",
                suffixes: &[
                    "/access-control-basic-allow.py",
                    "/access-control-basic-allow-no-credentials.py",
                ],
            },
            handle: route_xhr_basic_allow,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/redirect-cors.py",
            },
            handle: route_xhr_redirect_cors,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "fetch/api/resources/",
                suffix: "/redirect.py",
            },
            handle: route_fetch_redirect,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/api/resources/redirect-empty-location.py"),
            handle: route_fetch_redirect_empty_location,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/api/resources/method.py"),
            handle: route_fetch_method,
        },
        // 刀block-mime：fetch/api/resources/script-with-header.py 端点臂（上游 7 行
        // handler 1:1——block-mime-as-script 动态 classic 臂取回面，fetch 通道）。
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/api/resources/script-with-header.py"),
            handle: route_script_with_header,
        },
        PyRoute {
            matches: PyRouteMatch::Custom(pred_xhr_authentication),
            handle: route_xhr_authentication,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/image.gif",
            },
            handle: route_xhr_image_gif,
        },
        // 刀xhr-dec：压缩回显端点（response-data-gzip/deflate 判据页）——仅 xhr/
        // 语料引用（全库 grep 实证），DirSuffix 窄域；POST 可达（语料同步 XHR
        // POST），置于尾部非 GET 405 门之前。
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/gzip.py",
            },
            handle: route_xhr_gzip_py,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/zlib.py",
            },
            handle: route_xhr_zlib_py,
        },
        PyRoute {
            matches: PyRouteMatch::Suffix("/echo-headers.py"),
            handle: route_echo_headers,
        },
        PyRoute {
            matches: PyRouteMatch::Suffix("/delay.py"),
            handle: route_delay,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/trickle.py"),
            handle: route_xhr_trickle,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/top.txt"),
            handle: route_xhr_top_txt,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/access-control-basic-put-allow.py",
            },
            handle: route_xhr_basic_put_allow,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/reset-token.py",
            },
            handle: route_xhr_reset_token,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffixes {
                dir: "xhr/",
                suffixes: &[
                    "/access-control-basic-preflight-cache.py",
                    "/access-control-basic-preflight-cache-timeout.py",
                    "/access-control-basic-preflight-cache-invalidation.py",
                ],
            },
            handle: route_xhr_preflight_cache,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffixes {
                dir: "xhr/",
                suffixes: &[
                    "/access-control-preflight-request-header-returns-origin.py",
                    "/access-control-preflight-request-allow-headers-returns-star.py",
                ],
            },
            handle: route_xhr_preflight_returns,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/headers.py",
            },
            handle: route_xhr_headers,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/chunked.py",
            },
            handle: route_xhr_chunked,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/parse-headers.py",
            },
            handle: route_xhr_parse_headers,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/access-control-basic-cors-safelisted-response-headers.py",
            },
            handle: route_xhr_safelisted_response_headers,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/access-control-basic-cors-safelisted-request-headers.py",
            },
            handle: route_xhr_safelisted_request_headers,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/no-custom-header-on-preflight.py",
            },
            handle: route_xhr_no_custom_header_on_preflight,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/access-control-preflight-request-header-lowercase.py",
            },
            handle: route_xhr_preflight_header_lowercase,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/access-control-preflight-request-header-sorted.py",
            },
            handle: route_xhr_preflight_header_sorted,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/access-control-preflight-request-headers-origin.py",
            },
            handle: route_xhr_preflight_headers_origin,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/access-control-preflight-request-invalid-status.py",
            },
            handle: route_xhr_preflight_invalid_status,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/echo-content-cors.py",
            },
            handle: route_xhr_echo_content_cors,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/api/resources/authentication.py"),
            handle: route_fetch_authentication,
        },
        PyRoute {
            matches: PyRouteMatch::Suffix("/dump-authorization-header.py"),
            handle: route_dump_authorization_header,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/corsenabled.py",
            },
            handle: route_xhr_corsenabled,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/redirect.py",
            },
            handle: route_xhr_redirect,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/well-formed.xml",
            },
            handle: route_xhr_well_formed_xml,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/pass.txt",
            },
            handle: route_xhr_pass_txt,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: "/content.py",
            },
            handle: route_xhr_content,
        },
        PyRoute {
            matches: PyRouteMatch::Custom(pred_status_py),
            handle: route_status_py,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "eventsource/",
                suffix: "/message.py",
            },
            handle: route_es_message,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "eventsource/",
                suffix: "/message2.py",
            },
            handle: route_es_message2,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "eventsource/",
                suffix: "/last-event-id.py",
            },
            handle: route_es_last_event_id,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "eventsource/",
                suffix: ".event_stream",
            },
            handle: route_es_event_stream,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "eventsource/",
                suffix: "/reconnect-fail.py",
            },
            handle: route_es_reconnect_fail,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "eventsource/",
                suffix: "/status-reconnect.py",
            },
            handle: route_es_status_reconnect,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "eventsource/",
                suffix: "/last-event-id2.py",
            },
            handle: route_es_last_event_id2,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "eventsource/",
                suffix: "/cors-cookie.py",
            },
            handle: route_es_cors_cookie,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("html/semantics/scripting-1/the-script-element/module-fetch-tester.py"),
            handle: route_module_fetch_tester,
        },
        PyRoute {
            // s383（html-semantics M2 切片 383）：script-crossorigin-network 车道——
            // 上游 1:1 移植（Origin 回显 CORS 三头 / OPTIONS 空体 / Cookie milk 判
            // included 体 / text/javascript）；cookie 送达面由 shim Cookie 头附加承载。
            matches: PyRouteMatch::Exact("html/semantics/scripting-1/the-script-element/resources/cross-origin.py"),
            handle: route_cross_origin_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/get-set-cookie.py"),
            handle: route_get_set_cookie,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "xhr/",
                suffix: ".asis",
            },
            handle: route_xhr_asis,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "eventsource/",
                suffix: "/cors.py",
            },
            handle: route_es_cors,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/api/resources/clean-stash.py"),
            handle: route_clean_stash,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/api/resources/preflight.py"),
            handle: route_preflight,
        },
        PyRoute {
            matches: PyRouteMatch::Exact(
                "html/semantics/forms/form-submission-target/resources/form-target-request-header-helper.py",
            ),
            handle: route_form_target_request_header,
        },
        // wptfyi-network DC-2 刀xhr-ep：xhr 端点缺口族 21 臂（上游
        // https://github.com/web-platform-tests/wpt/blob/3159769/xhr/resources/
        // <name>.py 1:1，语义注记见 xhr_endpoints.rs；gzip/zlib 两压缩端点暂缓
        // 挂 FIXME）。置于非 GET 兜底门之前——auth-basic OPTIONS/PUT、conditional
        // OPTIONS、echo-method POST、header-user-agent OPTIONS、preflight 状态机
        // OPTIONS 判据流需非 GET 可达。
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/accept.py"),
            handle: route_xhr_ep_accept,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/requri.py"),
            handle: route_xhr_ep_requri,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/conditional.py"),
            handle: route_xhr_ep_conditional,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/echo-method.py"),
            handle: route_xhr_ep_echo_method,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/header-user-agent.py"),
            handle: route_xhr_ep_header_user_agent,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/access-control-allow-lists.py"),
            handle: route_xhr_ep_allow_lists,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/access-control-auth-basic.py"),
            handle: route_xhr_ep_auth_basic,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/access-control-basic-denied.py"),
            handle: route_xhr_ep_basic_denied,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/access-control-basic-options-not-supported.py"),
            handle: route_xhr_ep_options_not_supported,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/access-control-allow-with-body.py"),
            handle: route_xhr_ep_allow_with_body,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/access-control-cookie.py"),
            handle: route_xhr_ep_control_cookie,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/access-control-preflight-denied.py"),
            handle: route_xhr_ep_preflight_denied,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/access-control-preflight-request-must-not-contain-cookie.py"),
            handle: route_xhr_ep_preflight_no_cookie,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/last-modified.py"),
            handle: route_xhr_ep_last_modified,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/invalid-utf8-html.py"),
            handle: route_xhr_ep_invalid_utf8_html,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/img-utf8-html.py"),
            handle: route_xhr_ep_img_utf8_html,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/win-1252-html.py"),
            handle: route_xhr_ep_win_1252_html,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/win-1252-xml.py"),
            handle: route_xhr_ep_win_1252_xml,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/shift-jis-html.py"),
            handle: route_xhr_ep_shift_jis_html,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/empty-div-utf8-html.py"),
            handle: route_xhr_ep_empty_div_utf8_html,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("xhr/resources/infinite-redirects.py"),
            handle: route_xhr_ep_infinite_redirects,
        },
        // 刀range-shard（wptfyi-network DC-2 fetch/api 余量分片二刀）——fetch/
        // range/resources/ 端点族五臂（上游
        // https://github.com/web-platform-tests/wpt/blob/3159769/fetch/range/
        // resources/<name>.py 1:1，语义注记见 range_endpoints.rs；partial-text
        // .py 仅 SW 页消费——源筛排除，记账不移植）。置于非 GET 兜底门之前——
        // long-wav OPTIONS 404 "Preflight not accepted" 预检拒绝判据流需非 GET
        // 可达；其余端点上游无方法门。
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "fetch/range/",
                suffix: "/long-wav.py",
            },
            handle: route_range_long_wav,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "fetch/range/",
                suffix: "/stash-take.py",
            },
            handle: route_range_stash_take,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "fetch/range/",
                suffix: "/partial-script.py",
            },
            handle: route_range_partial_script,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "fetch/range/",
                suffix: "/video-with-range.py",
            },
            handle: route_range_video_with_range,
        },
        PyRoute {
            matches: PyRouteMatch::DirSuffix {
                dir: "fetch/range/",
                suffix: "/video-with-aged-proxy-cache.py",
            },
            handle: route_range_video_aged_proxy,
        },
        // 刀fsmall（fetch 小块七块导入预勘刀，2026-12-13）：h1 裸响应 / CL / CT /
        // origin 端点族——语料与语义注记见 fsmall.rs 模块头。origin 族 POST 判据
        // （redirect-and-stash 308 链 fetch POST / referrer-policy 表单 POST）
        // 须先于非 GET 兜底门可达，故置于门之前（上游 wptserve 端点无方法门）。
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/h1-parsing/resources/message.py"),
            handle: route_h1_message_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/h1-parsing/resources/status-code.py"),
            handle: route_h1_status_code_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/content-length/resources/content-length.py"),
            handle: route_content_length_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/content-type/resources/content-type.py"),
            handle: route_content_type_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/origin/resources/redirect-and-stash.py"),
            handle: route_origin_redirect_and_stash_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/origin/resources/referrer-policy.py"),
            handle: route_origin_referrer_policy_py,
        },
        // 刀k134（wptfyi-network referrer 残面）：generic/resources/referrer.py
        // 异路径双端点——sandboxed-iframe main-resource 导航消费（HTML 形 +
        // `<p id=referrer>` 回显 + postMessage 回 parent，ACAO * 同上游）。与
        // common/security-features/subresource/referrer.py（script src 消费，
        // security_features.rs basename 臂）同名异形不互串。语料树同名静态文件
        // 在场（helper 资源不摘）——缺臂时导航请求落 static 读库交付 python
        // 源码＝帧文档 xml 化（probe7 dbg 判谳）。
        PyRoute {
            matches: PyRouteMatch::Exact("referrer-policy/generic/resources/referrer.py"),
            handle: route_referrer_generic_py,
        },
        // 刀k138（wptfyi-network refresh-* 3T）：generic/resources/refresh-policy.py
        // 刷新导航载体端点——Refresh 响应头（url 参数）+ Referrer-Policy 头
        //（policy 参数恒发）。缺臂时 static 读库交付 python 源码＝帧文档字面
        // python（referrer.py 导航消费同判），refresh-* 三页 18 子测 pending
        // 根因之一。
        PyRoute {
            matches: PyRouteMatch::Exact("referrer-policy/generic/resources/refresh-policy.py"),
            handle: route_refresh_policy_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/h1-parsing/resources/script-with-0x00-in-header.py"),
            handle: route_h1_script_nul_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/h1-parsing/resources/document-with-0x00-in-header.py"),
            handle: route_h1_document_nul_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/content-encoding/gzip/resources/bad-gzip-body.py"),
            handle: route_bad_gzip_body_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/content-encoding/br/resources/bad-br-body.py"),
            handle: route_bad_br_body_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("resource-timing/resources/gzip_xml.py"),
            handle: route_gzip_xml_py,
        },
        // 刀127（wptfyi-network rt body-size 簇）：transferSize parity 臂——wire
        // 逻辑垫 300（上游观测契约），语义注记见 route_red_png。
        PyRoute {
            matches: PyRouteMatch::Exact("images/red.png"),
            handle: route_red_png,
        },
        // 刀cspreport（wptfyi-network）：CSP 违规 report 端点（inheritance/
        // object-src 簇 report-uri 投递臂 POST——shim SPV 派发点 __zw_fetch 直通；
        // checkReport retrieve_report XHR GET）。置于非 GET 405 门之前（put 臂
        // POST 可达），语义注记见 csp_report.rs。
        PyRoute {
            matches: PyRouteMatch::Exact("reporting/resources/report.py"),
            handle: route_csp_report_py,
        },
        PyRoute {
            matches: PyRouteMatch::Custom(pred_method_gate_non_get),
            handle: route_method_not_supported,
        },
        PyRoute {
            matches: PyRouteMatch::Custom(pred_method_options),
            handle: route_options_blanket,
        },
        PyRoute {
            matches: PyRouteMatch::Suffix("/inspect-headers.py"),
            handle: route_inspect_headers,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("fetch/api/resources/trickle.py"),
            handle: route_fetch_trickle,
        },
        PyRoute {
            matches: PyRouteMatch::Suffix("/bad-chunk-encoding.py"),
            handle: route_bad_chunk_encoding,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("common/redirect.py"),
            handle: route_common_redirect,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("dom/nodes/encoding.py"),
            handle: route_dom_encoding,
        },
        // 刀k591（wptfyi-html）：partial-updates chunked-html.py 静态等价——
        // template src 消费面唯一 .py 端点（语料树唯一同名，裸后缀匹配安全）；
        // 语义注记见 misc::route_dpu_chunked_html_py。
        PyRoute {
            matches: PyRouteMatch::Suffix("/chunked-html.py"),
            handle: route_dpu_chunked_html_py,
        },
        PyRoute {
            // wptfyi-runtime DC-2 encoding iframe 面：charset 端点族（unsupported
            // label 嗅探面 + single-byte supported label 传输面）。
            matches: PyRouteMatch::Exacts(&[
                "encoding/resources/text-plain-charset.py",
                "encoding/resources/text-html-meta-charset.py",
            ]),
            handle: route_encoding_charset,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("service-workers/cache-storage/resources/vary.py"),
            handle: route_sw_vary,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("service-workers/cache-storage/resources/fetch-status.py"),
            handle: route_sw_fetch_status,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("service-workers/service-worker/resources/cors-approved.txt"),
            handle: route_sw_cors_approved,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("service-workers/service-worker/resources/cors-denied.txt"),
            handle: route_sw_cors_denied,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("service-workers/cache-storage/resources/redirect.py"),
            handle: route_sw_cache_redirect,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("common/blank.html"),
            handle: route_blank_html,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("websockets/security/check.py"),
            handle: route_ws_security_check,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("html/syntax/xmldecl/support/trickle.py"),
            handle: route_xmldecl_trickle,
        },
        PyRoute {
            matches: PyRouteMatch::Exact(
                "html/semantics/scripting-1/the-script-element/resources/load-error-events.py",
            ),
            handle: route_load_error_events,
        },
        // wptfyi-html 批十二：speculative-parsing 族两端点（63 脚本头注释——put/take
        // stash 语义 + slow.py stall 脚本即返）。
        PyRoute {
            matches: PyRouteMatch::Exact("html/syntax/speculative-parsing/resources/stash.py"),
            handle: route_speculative_stash,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("common/slow.py"),
            handle: route_slow_py,
        },
        // wptfyi-html 批十三：query-encoding 族四端点（resolve-url.js 资源/编码
        // 面备料——resource.py 多型资源回显、blank.py 编码空页、stash.py q 原文
        // 回读、css-tmpl.py 编码样式表模板）。
        PyRoute {
            matches: PyRouteMatch::Exact(
                "html/infrastructure/urls/resolving-urls/query-encoding/resources/resource.py",
            ),
            handle: route_query_encoding_resource,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("html/infrastructure/urls/resolving-urls/query-encoding/resources/blank.py"),
            handle: route_query_encoding_blank,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("html/infrastructure/urls/resolving-urls/query-encoding/resources/stash.py"),
            handle: route_query_encoding_stash,
        },
        // 刀wildpath（wptfyi-network DC-2）：CSP support resource.py——上游恒
        // ACAO `*` JSON 端点（wildcard-host-and-port 三源 cors 臂依赖；臂注见
        // misc::route_csp_support_resource）。
        PyRoute {
            matches: PyRouteMatch::Exact("content-security-policy/support/resource.py"),
            handle: route_csp_support_resource,
        },
        PyRoute {
            matches: PyRouteMatch::Exact(
                "html/infrastructure/urls/resolving-urls/query-encoding/resources/css-tmpl.py",
            ),
            handle: route_query_encoding_css_tmpl,
        },
        // wptfyi-network DC-2 分片一：gen 生成簇端点族（common/security-features/
        // subresource/*.py 14 端点，上游 subresource.py respond() 1:1——
        // redirection/stash/payload 三段式）。OPTIONS preflight 落前方 blanket 臂
        //（gen 语料无自定义头 preflight 面）；表序在非 GET 兜底门之后，但非 GET
        // 门谓词豁免本族（上游 wptserve 端点无方法门，sendBeacon POST 判据流
        // empty.py 经 respond()，mixed gen 语料 beacon 面）。
        PyRoute {
            matches: PyRouteMatch::Exacts(&[
                "common/security-features/subresource/audio.py",
                // 刀rpframe（wptfyi-network DC-2 iframe/srcdoc 源上下文）：scope/
                // document.py 帧源上下文页（gen iframe/srcdoc 族的帧 src/srcdoc
                // 内容交付——policyDeliveries meta/http-rp 双通道，臂注见
                // security_features.rs document.py 臂）。与 subresource/document.py
                //（a-tag/iframe-tag 判据导航回显端点）异路径同名，缺此行帧加载
                // 落静态兜底读回 .py 源码（帧无 postMessage 监听 = 全 pending）。
                "common/security-features/scope/document.py",
                // 刀mx-wdata：scope/worker.py——invokeFromWorker data: wrapper 页侧
                // fetch(workerUrl)→btoa→data: worker 通道（此前静态兜底 python 源
                // ＝worker 解析错全臂 blocked；臂注见 security_features.rs 分流）。
                "common/security-features/scope/worker.py",
                "common/security-features/subresource/document.py",
                "common/security-features/subresource/empty.py",
                "common/security-features/subresource/font.py",
                "common/security-features/subresource/image.py",
                "common/security-features/subresource/referrer.py",
                "common/security-features/subresource/script.py",
                "common/security-features/subresource/shared-worker.py",
                "common/security-features/subresource/static-import.py",
                "common/security-features/subresource/stylesheet.py",
                "common/security-features/subresource/svg.py",
                "common/security-features/subresource/video.py",
                "common/security-features/subresource/worker.py",
                "common/security-features/subresource/xhr.py",
            ]),
            handle: route_security_features,
        },
        // 刀k271：unhandled-promise-rejections 跨域面端点（support/promise-access-control.py
        // 上游 1:1——application/javascript 恒定 MIME、allow!=false 时 ACAO *；
        // 语义注记见 misc.rs route_promise_access_control）。动态 classic 脚本
        // 请求恒 GET，置于非 GET 兜底门之后可达。
        PyRoute {
            matches: PyRouteMatch::Exact(
                "html/webappapis/scripting/processing-model-2/unhandled-promise-rejections/support/promise-access-control.py",
            ),
            handle: route_promise_access_control,
        },
        // 刀k323：refresh subresource 端点族（refresh.py/refresh-with-svg.py——
        // subresource.any.js「Refresh 头不导航」判据；语义注记见 site.rs
        // route_refresh_subresource_py，SVG 体常量 REFRESH_WITH_SVG_BODY 回供
        // testharness.rs img 通道臂）。
        PyRoute {
            matches: PyRouteMatch::Exacts(&[
                "html/browsers/browsing-the-web/navigating-across-documents/refresh/resources/refresh.py",
                "html/browsers/browsing-the-web/navigating-across-documents/refresh/resources/refresh-with-svg.py",
            ]),
            handle: route_refresh_subresource_py,
        },
        // Worklets 端点族（worklets/resources/*.py；addModule 模块 fetch 的
        // 凭据/CORS/referrer 判据面）。
        PyRoute {
            matches: PyRouteMatch::Exact("worklets/resources/set-cookie.py"),
            handle: route_worklets_set_cookie_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("worklets/resources/credentials.py"),
            handle: route_worklets_credentials_py,
        },
        PyRoute {
            matches: PyRouteMatch::Exact("worklets/resources/referrer-checker.py"),
            handle: route_worklets_referrer_checker_py,
        },
    ]
}

/// fetch handler 分派入口——原闭包体逐字节迁出（testharness.rs 原位只剩
/// ctx 构建 + 本调用）；臂序/行为不变，后续批次在本文件内逐族转注册项。
/// 刀xhr-dec（wptfyi-network 2026-12-13）：py 端点响应 Content-Encoding 透明解码
/// 层——UA 网络层语义（xhr.spec send 步骤 12 响应体流经 content 解码；HTTP
/// content coding gzip/deflate 膨胀）。收口点 = 注册表臂返回后（覆盖全部 py
/// 端点）；CE 头唯一来源 = 刀xhr-dec 两压缩端点 + image.gif pipe=gzip，既有
/// 响应零 CE 头——本层对存量面零改动（零 P2F）。头保持原样：CE 与压缩 CL
/// 可见（response-data-gzip 判据面断言 getResponseHeader('content-encoding')
/// 与 CL < 原文长），仅 body 膨胀；解码失败（截断/魔数不符）保原体不吞错。
/// 刀fsmall：br 臂（brotli 直依赖，锁树 8.0.4 经 zero-net reqwest features 在树）
/// ＋ 失败面升级——bad-gzip/bad-br 判据 = fetch resolve 但消费拒 TypeError（spec
/// 解码失败 = body 传输错误面），保原体外附加 `x-zero-body-error-after` 消费拒绝
/// 标记头（shim _takeHeaderValue 剥离 + _zwConsumeBodyBytes 拒 TypeError；既有
/// M5-S9 mid-body network error 通道零 shim 改动）。
/// 刀fsmall：响应头名/值含 NUL → 网络错误（fetch spec HTTP-network fetch 头解析
/// failure → network error——fetch reject TypeError；script/iframe 元素车道经宿主
/// Err → `__zw_fetch_error:` wire tag → 元素 error / 不装载，0x00 判据四腿之
/// script/frame 两腿）。py 臂与静态臂统一咽喉（fstatic 独立 `xhr.rs` asis 臂不
/// 经此——xhr 判据面既有宽松语义零变化）。
/// https://fetch.spec.whatwg.org/#http-network-fetch
/// https://fetch.spec.whatwg.org/#concept-header-list-decode-split
fn wpt_nul_header_gate(
    resp: zero_engine::fetch_bridge::FetchResponse,
) -> Result<zero_engine::fetch_bridge::FetchResponse, String> {
    for (name, value) in &resp.headers {
        if name.contains('\0') || value.contains('\0') {
            return Err("header-value-nul".into());
        }
    }
    Ok(resp)
}

fn wpt_decode_content_encoding(
    mut resp: zero_engine::fetch_bridge::FetchResponse,
) -> zero_engine::fetch_bridge::FetchResponse {
    let encoding = resp
        .headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-encoding"))
        .map(|(_, v)| v.trim().to_ascii_lowercase());
    match encoding.as_deref() {
        Some(enc) if wpt_ce_is_supported(enc) => {}
        _ => return resp,
    }
    let wire = resp
        .body_bytes
        .take()
        .unwrap_or_else(|| std::mem::take(&mut resp.body).into_bytes());
    match wpt_ce_decode_core(encoding.as_deref().unwrap_or(""), &wire) {
        Some(decoded) => {
            resp.body = String::from_utf8_lossy(&decoded).into_owned();
            resp.body_bytes = Some(decoded);
        }
        None => {
            // 解码失败保原体 + 消费拒绝标记（fetch spec：body 解码错误 = network error
            // 面——resolve 后消费族同拒 TypeError；bad-gzip-body/bad-br-body 判据形）。
            // body 同步 lossy 回填（serialize_response 对 UTF-8 body_bytes 落 body
            // 字段——wire 序列化契约 FetchResponse::body 为 lossy 文本回退，清空会伪
            // 空体）。
            resp.body = String::from_utf8_lossy(&wire).into_owned();
            resp.body_bytes = Some(wire);
            resp.headers.push(("x-zero-body-error-after".into(), "0".into()));
        }
    }
    resp
}

/// CE 编码支持判定（gzip/deflate/br——刀fsmall 加 br）。
fn wpt_ce_is_supported(encoding: &str) -> bool {
    matches!(encoding, "gzip" | "deflate" | "br")
}

/// CE 解码核心——成功返解码字节、失败返 None（截断/魔数不符）。py 臂与静态臂共用。
fn wpt_ce_decode_core(encoding: &str, wire: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut decoded = Vec::new();
    match encoding {
        "gzip" => {
            flate2::read::GzDecoder::new(wire).read_to_end(&mut decoded).ok()?;
        }
        "br" => {
            // brotli::Decompressor 流式读（标准流接口，in/out buffer 40KiB 同
            // 上游示例量级；截断/魔数不符 → read Err）。
            brotli::Decompressor::new(wire, 40 * 1024)
                .read_to_end(&mut decoded)
                .ok()?;
        }
        _ => {
            flate2::read::ZlibDecoder::new(wire).read_to_end(&mut decoded).ok()?;
        }
    }
    Some(decoded)
}

/// 刀fsmall：静态臂 Content-Encoding 透明解码（`.headers` sidecar CE——
/// fetch/content-encoding foo.*.gz|br / big.text.gz|br 语料面；py 臂
/// [`wpt_decode_content_encoding`] 同语义收口）。解码失败同形保原体 + 追加
/// `x-zero-body-error-after` 消费拒绝标记头（headers 就地追加）。
fn wpt_static_ce_decode(headers: &mut Vec<(String, String)>, bytes: Vec<u8>) -> Vec<u8> {
    let encoding = headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-encoding"))
        .map(|(_, v)| v.trim().to_ascii_lowercase());
    match encoding.as_deref() {
        Some(enc) if wpt_ce_is_supported(enc) => {}
        _ => return bytes,
    }
    match wpt_ce_decode_core(encoding.as_deref().unwrap_or(""), &bytes) {
        Some(decoded) => decoded,
        None => {
            headers.push(("x-zero-body-error-after".into(), "0".into()));
            bytes
        }
    }
}

pub(crate) fn dispatch(
    ctx: &PyEndpointCtx,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Result<zero_engine::fetch_bridge::FetchResponse, String> {
    let root = &ctx.root;
    let path_part = wpt_url_path(&req.url);
    let path_part = path_part.strip_prefix('/').unwrap_or(path_part);
    // net-api M4-S23：路径点段归一（上游 wptserve/URL 语义——`/a/../b` 即 `/b`。
    // cors 域以 `dirname(page)/../resources/x.py` 形态构造端点 URL——不归一则
    // fixture 分支失配（clean 带 `cors/..`），静态读库才由文件系统隐式归一）。
    let (raw_path, path_query) = path_part.split_once('?').unwrap_or((path_part, ""));
    let mut norm_segments: Vec<&str> = Vec::new();
    for segment in raw_path.split(['?', '#']).next().unwrap_or(raw_path).split('/') {
        match segment {
            ".." => {
                norm_segments.pop();
            }
            "." => {}
            s => norm_segments.push(s),
        }
    }
    let path_part = if path_query.is_empty() {
        norm_segments.join("/")
    } else {
        format!("{}?{}", norm_segments.join("/"), path_query)
    };
    let clean = path_part.split(['?', '#']).next().unwrap_or(&path_part);
    // M3 切片二：保序注册表分发（py 普查档 §三蓝图）——注册表承载已迁移
    // 臂（表序 = 既有臂序，先命中先返回）；其后为未迁移残链（既有 if
    // 臂序不变），后续批次按臂序前缀推进直至 84 臂全量迁入。handler
    // 返 None = 落穿下一臂。
    for route in py_routes() {
        if !route.matches.test(clean, req) {
            continue;
        }
        if let Some(result) = (route.handle)(ctx, clean, &path_part, req) {
            // 刀xhr-dec：响应 Content-Encoding 透明解码收口（UA 网络层语义——
            // 上游 wptserve 端点发压缩体，浏览器 decode 前透明膨胀）。头保持
            // 原样（CE/压缩 CL 可见——response-data-gzip 判据面），仅体替换。
            return result.map(wpt_decode_content_encoding).and_then(wpt_nul_header_gate);
        }
    }

    // WPT `web-animations/resources/xhr-doc.py` 是 wptserve 动态 HTML 端点：
    // 静态文件内容是 Python handler 源码，不能作为 XHR document 响应；按 handler
    // 语义返回固定 HTML 文档。
    if clean == "web-animations/resources/xhr-doc.py" {
        let body = "<!doctype html><div id=test></div>";
        return Ok(zero_engine::fetch_bridge::FetchResponse {
            status: 200,
            status_text: "OK".to_string(),
            headers: vec![("content-type".into(), "text/html;charset=utf-8".into())],
            body: body.to_string(),
            body_bytes: Some(body.as_bytes().to_vec()),
        });
    }

    match std::fs::read(root.join(clean)) {
        Ok(bytes) => {
            // 刀fsmall：`.asis` 裸响应（wptserve 原样回读裸 HTTP 字节）→ H1 解析
            // 层——解析失败 Err(String) = network error（fetch reject TypeError，
            // fetch/h1-parsing 判据面）；语义见 fsmall.rs parse_raw_h1_response。
            if clean.ends_with(".asis") {
                return parse_raw_h1_response(&bytes);
            }
            let query = path_part.split_once('?').map(|(_, query)| query).unwrap_or("");
            let mut headers = wpt_pipe_headers(query);
            let default_headers = wpt_static_resource_headers(clean);
            // 同名头去重保首项（pipe 优先）：pipe 头与默认 MIME 并存时页面
            // Headers.get 按 HTTP 组合语义逗号拼接（`a, a`）——wasm-compat M3
            // streaming 面 contenttype 整值判定探针实证误挂；与 CT 解析侧
            // 「首项胜出」同向。
            for (name, value) in default_headers {
                if !headers.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name)) {
                    headers.push((name, value));
                }
            }
            // wptserve `.headers` sidecar 语义（net-api-compat-v3 M3 升全量头）：
            // content-type 覆盖默认 MIME（wpt_static_resource_headers）——替换而非
            // 追加（重复 content-type 头在 CT 解析侧首项胜出，保留单头不变量）；
            // 其余头（cors-top.txt.headers ACAO `*` 等）absent 时追加——同名去重
            // 保首项（pipe 头优先，与上方 default_headers 并存序同向）。
            for (sidecar_name, sidecar_value) in wpt_sidecar_headers(root, clean) {
                // 刀fa（wptfyi-network frame-ancestors）：sidecar 头值按请求查询串
                // 做 `{{GET[name]}}` 替换（wptserve `.headers` per-request 模板语义，
                // 与 .html/.sub.* 体替换同函数）——frame-ancestors.sub.html.sub.headers
                // 的 `Content-Security-Policy: frame-ancestors {{GET[policy]}}` 此前
                // 字面残留，帧响应 CSP 头恒无效政策。
                // 刀cspreport（wptfyi-network blob-url 继承族）：替换面补全集静态
                // 表（host/ports/location 层——inheritance navigate-self-to-blob.
                // html.sub.headers 的 report-uri `http://{{host}}:{{ports[http][0]}}/…`
                // 此前字面残留 → SPV report 投递 URL 非法）。按请求自身 scheme/
                // authority/path（wptserve per-request 语义，与 .sub.html 臂同构）。
                let sidecar_value = if sidecar_value.contains("{{") {
                    let ss_scheme = req.url.split("://").next().unwrap_or("https");
                    let ss_authority = req
                        .url
                        .split_once("://")
                        .map(|(_, rest)| rest.split('/').next().unwrap_or("wpt.test"))
                        .unwrap_or("wpt.test");
                    let substituted =
                        apply_wpt_substitutions_for_page(&sidecar_value, ss_scheme, ss_authority, &format!("/{clean}"));
                    wpt_apply_get_query_substitutions(substituted, query)
                } else {
                    sidecar_value
                };
                if sidecar_name.eq_ignore_ascii_case("content-type") {
                    headers.retain(|(n, _)| !n.eq_ignore_ascii_case("content-type"));
                    headers.push((sidecar_name, sidecar_value));
                } else if !headers.iter().any(|(n, _)| n.eq_ignore_ascii_case(&sidecar_name)) {
                    headers.push((sidecar_name, sidecar_value));
                }
            }
            if clean == "service-workers/cache-storage/resources/simple.txt"
                && wpt_query_value(query, "zw-filtered").as_deref() == Some("cors")
            {
                headers.push(("Access-Control-Allow-Origin".into(), "*".into()));
            }
            // 刀fsmall：静态臂 CE 透明解码（sidecar CE gzip/deflate/br——头保持
            // 原样，仅体膨胀；失败保原体 + 消费拒绝标记头）。头表既定后执行，
            // CT 覆盖/追加序不受影响。
            let bytes = wpt_static_ce_decode(&mut headers, bytes);
            let status = wpt_pipe_status(query).unwrap_or(200);
            wpt_add_fetch_metadata(&mut headers, req, status);
            // net-api M5-S1：`.sub.js` 服务端替换（上游 wptserve 对 .sub 文件做
            // 全集替换的语义；script fetcher 通道 M4-S22 已对齐——websockets/
            // *.html 案经 fetch 通道读 constants.sub.js，缺此则 SCHEME_DOMAIN_PORT
            // 带 '{{ports[ws][0]}}' 字面量 → Invalid URL）。
            let bytes = if clean == "resources/testharness.js" {
                // html-semantics M2 s98：write 注入 harness 的完成探测接线——
                // document.write 写入的 `<script src="/resources/testharness.js">`
                // （execution-timing/102 全家桶形）经本通道取回，此前拿到 RAW 副本：
                // 无 `__zw_mark_harness_loaded`/`__zw_harness_state` 完成探测钩子，
                // 且新文档无生命周期脚本补调（document.open 后 load 事件不重发）→
                // test_environment.all_loaded 恒 false → 末测 done 后不 complete →
                // runner 探针等满超时（hook=undefined/state=null 伪 Timeout）。
                // 此处服务与静态内联路径同款补丁源（apply_harness_completion_patch）
                // 并自带 eval 尾自调——任一装载路径拿到同一接线面。
                let patched = apply_harness_completion_patch(String::from_utf8_lossy(&bytes).into_owned());
                let mut with_tail = patched;
                with_tail.push_str(HARNESS_LOADED_TAIL_CALL);
                with_tail.into_bytes()
            } else if clean == "resources/testharnessreport.js" {
                // s98 同面：上游 testharnessreport.js 是裸 loader（无 runner 装配），
                // write 注入副本经其注册的 completion 回调到不了探针全局。服务
                // reporter 快照（setup({output:false}) + GLOBAL shim +
                // __zw_harness_results/__zw_harness_complete 装配），与静态路径
                // prepare_harness_html 移除 report 标签内联 reporter 等价。
                HARNESS_REPORTER_SOURCE.as_bytes().to_vec()
            } else if clean.ends_with(".sub.js") || clean.ends_with(".sub.html") || clean.ends_with(".sub.css") {
                // 刀83（wptfyi-dom）：.sub.html 服务端替换（上游 wptserve 对 .sub.*
                // 文件做全集替换，M5-S1 .sub.js 先例）——incumbent 链 subframe 页
                // `document.domain="{{host}}"` 与嵌套 iframe src `{{location[...]}}/
                // {{domains[www2]}}` token 此前字面残留，链二跳即断。location 层按
                // **请求自身** URL 上下文取值（上游 per-request 语义——subframe 的
                // {{location[path]}} 是 subframe 路径非顶层页路径）。
                // 刀rpcsp-ss3：.sub.css 并入全集（上游同语义）——style-src
                // style-src-import.sub.css 的 @import 目标 `{{domains[www1]}}:
                // {{ports[http][0]}}` 字面残留使 shim `new URL` 抛异常被吞
                // → imports 空 → @import CSP 门零触发（imported-style-blocked
                // SPV 缺失根因，dyn16 探针判例）。
                let frame_scheme = req.url.split("://").next().unwrap_or("https");
                let frame_authority = req
                    .url
                    .split_once("://")
                    .map(|(_, rest)| rest.split('/').next().unwrap_or("wpt.test"))
                    .unwrap_or("wpt.test");
                let frame_path = wpt_url_path(&req.url);
                // 刀k369（wptfyi-dom）：.sub.js/.sub.html 按请求查询串 `{{GET[name]}}`
                // 替换——slow.sub.js（stream-html-parser-blocking-script 夹具）以
                // `{{GET[id]}}`/`{{GET[tag]}}` 模板驱动事件域（id 缺省恒推 events），
                // 字面残留使脚本事件恒空＝blocked 矩阵全假红。GET 替换先例＝.html
                // fetch 通道（下方同函数 wpt_apply_get_query_substitutions 臂）。
                let sub_page = apply_wpt_substitutions_for_page(
                    &String::from_utf8_lossy(&bytes),
                    frame_scheme,
                    frame_authority,
                    frame_path,
                );
                // 刀k138（wptfyi-network refresh-* 3T）：`{{header_or_default(name,
                // default)}}` 请求头模板（上游 wptserve per-request 注入语义）——
                // refresh-* 判据页 referrer-info.sub.html 以 `{{header_or_default(
                // referer, )}}` 回显刷新导航 Referer（k135 Face B flags.headersWire
                // 通道），缺席＝字面 token → postMessage 断言恒失。
                let sub_page = wpt_apply_header_or_default_substitutions(sub_page, req);
                wpt_apply_get_query_substitutions(sub_page, query).into_bytes()
            } else {
                bytes
            };
            // R3254-E2 切片 6（editing goal，2026-09-07）：**iframe 文档的相对
            // src 脚本内联**——shim iframe 装载（R115 runInlineScripts）只执行
            // inline `<script>`，外部 src 脚本被跳过（无同步 fetch 通道），iframe
            // 内 `var`/函数面缺失（selection/test-iframe.html 依赖 common.js 的
            // setupRangeTests——deleteFromDocument/getSelection iframe 簇根因）。
            // 主文档面 runner 已有 inline_local_scripts 预处理；此处对 fetch 通道
            // 返回的 .html 同样内联相对 src（绝对/`/resources/` 保留原标签）。
            // html-syntax（2026-10-20）：非 UTF-8 文档字节保真——XHR document
            // 响应的 charset 嗅探/解码消费原始字节（html/syntax/charset 22 案
            // 断言 windows-1251 等遗留编码字节面）；from_utf8_lossy 把裸字节
            // 改写为 EF BF BD，信息先于 JS 侧 TextDecoder 损失。合法 UTF-8 时
            // 维持内联路径（往返恒等）；非 UTF-8 时跳过内联、原字节直供（上游
            // charset 语料为纯标记、无相对 src 脚本；FIXME: 非 UTF-8 文档的
            // 相对脚本内联待字节级 tokenizer）。
            let body = if clean.ends_with(".html") {
                match std::str::from_utf8(&bytes) {
                    Ok(html) => {
                        // encoding-legacy-mb DC-2（2026-10-28）：合法 UTF-8 字节 +
                        // 非 UTF-8 声明 → serve 侧按声明解码。iso-2022-jp 语料
                        // 7-bit clean（字节合法 UTF-8 ≠ UTF-8 内容），plain wire
                        // 侧 shim 嗅探只落 characterSet 元数据、正文不重解码
                        //（spec encoding sniffing 的 change-encoding-and-restart
                        // 步缺失）→ 文档族字面转义全败。解码走文档管道
                        //（decode_document_bytes：BOM > meta 预扫描 > UTF-8，
                        // DC-1 read_corpus_to_string 同语义）。例外：replacement
                        // 编码（iso-2022-kr bogo 声明，xmldecl replacement.htm
                        // 支持页）不解——replacement 解码恒 U+FFFD 毁页，维持
                        // 字面 + shim characterSet 元数据面（2026-10-20
                        // html-syntax 既定行为）。UTF-8/无声明语料恒等零变化；
                        // 非 UTF-8 字节走 Err 分支（`__zw_bytes:` wire 字节保真，
                        // XHR document/iframe bytes 面零变化）。
                        // https://html.spec.whatwg.org/multipage/parsing.html#encoding-sniffing-algorithm
                        let html = match sniff_document_encoding(html) {
                            Some(name) if name != "UTF-8" && name != "replacement" => {
                                zero_dom::decode_document_bytes(&bytes)
                            }
                            _ => html.to_string(),
                        };
                        // navigation-compat M3-S4（wptserve 模板面）：fetch 通道
                        // .html 按该请求查询串做 `{{GET[name]}}` 替换——上游
                        // wptserve 对每请求资源注入（replace-before-load 族
                        // code-injector.html?code=<enc js> 载体；主文档通道
                        // run_testharness_html_inner 已替换，iframe 子文档此前拿
                        // 字面量 → 注入脚本语法错误，自导航从未发生）。替换先于
                        // 脚本内联（注入代码须进提取出的 script 源）。
                        let substituted = wpt_apply_get_query_substitutions(html, query);
                        // 刀fa3：内联臂锚 = 请求自身（per-request location 语境——
                        // 中页 www1:8081 服务时其 helper SAMEORIGIN = www1:8081，
                        // 页锚谓词只知顶页 case 名）。
                        let fa_scheme = req.url.split("://").next().unwrap_or("http");
                        let fa_authority = req
                            .url
                            .split_once("://")
                            .map(|(_, rest)| rest.split('/').next().unwrap_or("wpt.test"))
                            .unwrap_or("wpt.test");
                        let inlined = inline_local_scripts_with_anchor(
                            &substituted,
                            root,
                            clean,
                            sniff_document_encoding(&substituted).as_deref(),
                            Some((fa_scheme, fa_authority)),
                        );
                        let inlined_bytes = inlined.clone().into_bytes();
                        (inlined_bytes, inlined)
                    }
                    Err(_) => (bytes.clone(), String::from_utf8_lossy(&bytes).into_owned()),
                }
            } else {
                (bytes.clone(), String::from_utf8_lossy(&bytes).into_owned())
            };
            // 刀k370（wptfyi-dom，2026-12-14）：静态臂通用 `?pipe=trickle(dN)`
            // 支持（hold-then-send，语义见 wpt_pipe_trickle_delay 文档）——
            // domparsing stream-html 外链族 slow.sub.js?pipe=trickle(d0.1–0.5)
            // 窗口断言的共同前置；此前仅 xhr/fetch/xmldecl 三条专用 trickle.py
            // 路由有延迟语义，静态臂 pipe= 只认 header(...)/status(...)
            //（site.rs:496 在册 trickle pipe 不可复现）。
            // 刀k371 勘误：k370 原注「handler 与页面泵解耦」不成立——runner
            // 同步 fetch 契约下本 handler 运行在页面 JS 线程上，sleep 冻结
            // 整个页面泵（k371 探针实测 fetch/text/step_timeout 全部同步
            // 冻结），30s 案预算被 hold 窗吃尽 → blocking-script 页 6 子测
            // 挂起。JS fetch() 车道（FetchRequest.js_lane，id __zwfid:）改由
            // shim part01 setTimeout 非阻塞 hold 承担延迟（单份、页面计时器
            // 照常泵送），本臂 sleep 收窄到非 JS 车道（XHR/track/导航直呼
            // __zw_fetch，无包装器前置延迟，行为与 k370 形态一致）。
            let trickle_delay = wpt_pipe_trickle_delay(query);
            if !trickle_delay.is_zero() && !req.js_lane {
                std::thread::sleep(trickle_delay);
            }
            wpt_nul_header_gate(zero_engine::fetch_bridge::FetchResponse {
                status,
                status_text: wpt_status_text(status).to_string(),
                headers,
                body: body.1,
                body_bytes: Some(body.0),
            })
        }
        Err(_e) => {
            if clean.starts_with("service-workers/service-worker/resources/") && clean.ends_with(".html") {
                let status = 404;
                let mut headers = vec![("content-type".into(), "text/html".into())];
                wpt_add_fetch_metadata(&mut headers, req, status);
                return Ok(zero_engine::fetch_bridge::FetchResponse {
                    status,
                    status_text: wpt_status_text(status).to_string(),
                    headers,
                    body: String::new(),
                    body_bytes: Some(Vec::new()),
                });
            }
            // net-api M4-S20：文件缺失 → 404 响应（HTTP 语义——缺文件非网络错误；
            // responseurl.html「404 response has proper responseURL」面）。
            let mut headers404: Vec<(String, String)> = Vec::new();
            headers404.push(("content-type".into(), "text/plain".into()));
            wpt_add_fetch_metadata(&mut headers404, req, 404);
            Ok(zero_engine::fetch_bridge::FetchResponse {
                status: 404,
                status_text: "Not Found".to_string(),
                headers: headers404,
                body: String::new(),
                body_bytes: Some(Vec::new()),
            })
        }
    }
}
