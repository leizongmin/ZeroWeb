//! fetch 安全响应侧端点族——wptfyi-network DC-2 刀nosniff-corp（2026-12-12）：
//! fetch/nosniff（X-Content-Type-Options: nosniff MIME 门元素车道语料）与
//! fetch/cross-origin-resource-policy（CORP no-cors 门）两端点族 1:1 注册臂。
//! 上游源逐字对照 https://github.com/web-platform-tests/wpt/blob/3159769/fetch/
//! {nosniff,cross-origin-resource-policy}/resources/<name>.py。门消费侧（shim
//! determine nosniff 判定 / CORP 每跳门）在 engine part01 settleFetch 与 part03
//! script MIME 门、_zwStylesheetJudge。worker.html / importscripts.js 两 worker
//! 页走 `__zw_fetch_script` script 分表臂（route_fetchsec_script_js /
//! route_fetchsec_script_worker——handler 置 testharness.rs script 臂区，类型
//! 可见性随既有 route_script_* 同文件；runner 侧 scripty 判定 Err 即
//! NetworkError 契约，Body-only 通道不透响应头）。nosniff.py 原始头注入面（status 220 +
//! `?nosniff=` 值按 \r\n 拆多行头）与 parsing-nosniff 15 规则表逐值对账见
//! evidence/2026-12-12-knife-nosniff-corp.md。

use super::*;

/// nosniff image.py 解码面载荷——96×96 蓝色 RGB PNG（上游
/// ../../../images/blue96x96.png；image.html onload 断言 `img.width == 96`，
/// 引擎图片解码通道不经 fetch 桥，须由 wpt_data_image_fetcher 臂直供真字节）。
pub(crate) const ZW_FETCHSEC_PNG_96: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x60, 0x00, 0x00, 0x00, 0x60, 0x08, 0x02, 0x00, 0x00, 0x00, 0x6D, 0xFA, 0xE0, 0x6F, 0x00, 0x00, 0x00, 0x8A, 0x49,
    0x44, 0x41, 0x54, 0x78, 0xDA, 0xED, 0xD0, 0x31, 0x0D, 0x00, 0x00, 0x08, 0xC0, 0xB0, 0xF9, 0x37, 0x0D, 0x0E, 0x38,
    0xB9, 0x9A, 0x54, 0x41, 0xAB, 0xE1, 0xA4, 0x40, 0x90, 0x20, 0x41, 0x82, 0x04, 0x09, 0x12, 0x24, 0x08, 0x41, 0x82,
    0x04, 0x09, 0x12, 0x24, 0x48, 0x90, 0x20, 0x04, 0x09, 0x12, 0x24, 0x48, 0x90, 0x20, 0x41, 0x82, 0x50, 0x20, 0x48,
    0x90, 0x20, 0x41, 0x82, 0x04, 0x09, 0x12, 0x84, 0x20, 0x41, 0x82, 0x04, 0x09, 0x12, 0x24, 0x48, 0x10, 0x82, 0x04,
    0x09, 0x12, 0x24, 0x48, 0x90, 0x20, 0x41, 0x08, 0x12, 0x24, 0x48, 0x90, 0x20, 0x41, 0x82, 0x04, 0x09, 0x42, 0x90,
    0x20, 0x41, 0x82, 0x04, 0x09, 0x12, 0x24, 0x08, 0x41, 0x82, 0x04, 0x09, 0x12, 0x24, 0x48, 0x90, 0x20, 0x04, 0x09,
    0x12, 0x24, 0x48, 0x90, 0x20, 0x41, 0x82, 0x04, 0x21, 0x48, 0x90, 0x20, 0x41, 0x82, 0x04, 0x09, 0x12, 0x84, 0x20,
    0x41, 0x82, 0xDE, 0x2C, 0xAF, 0xE1, 0xDE, 0x0E, 0x91, 0x3E, 0x57, 0x86, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// 端点族共用响应装配（xhr_endpoints::ep_response 同形——头拼装后统一补 fetch
/// metadata）。
fn fetchsec_response(
    req: &zero_engine::fetch_bridge::FetchRequest,
    status: u16,
    status_text: &str,
    mut headers: Vec<(String, String)>,
    body: Vec<u8>,
) -> zero_engine::fetch_bridge::FetchResponse {
    wpt_add_fetch_metadata(&mut headers, req, status);
    zero_engine::fetch_bridge::FetchResponse {
        status,
        status_text: status_text.to_string(),
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
        body_bytes: Some(body),
    }
}

/// 端点族共用请求头读取（大小写不敏感，xhr_endpoints::ep_req_header 同形）。
fn fetchsec_req_header(req: &zero_engine::fetch_bridge::FetchRequest, name: &str) -> Option<String> {
    req.headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.clone())
}

/// nosniff.py——raw 响应形：status `220 YOU HAVE HAVE NO POWER HERE`（2xx 保
/// Response.ok 真——门消费臂 `!ok && status` 早退不在场）+ CT x/x + CL 22 +
/// `?nosniff=` 值按 \r\n 拆为独立头行注入（parsing-nosniff 15 规则表的多行头/
/// 空值/异名头面：`X-Content-Type-Options: nosniff\r\n…: no` 双值合并 ", " 首
/// 值语义、`Content-Type-Options: nosniff` 异名头面）。体 "// nothing to see
/// here"（22 字节）。
pub(crate) fn route_fetchsec_nosniff_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut headers = vec![
        ("Content-Type".to_string(), "x/x".to_string()),
        ("Content-Length".to_string(), "22".to_string()),
    ];
    if let Some(raw) = wpt_query_value(query, "nosniff") {
        for line in raw.split("\r\n") {
            let Some((name, value)) = line.split_once(':') else {
                continue;
            };
            // 仅剥 OWS（SP/HTAB）——\x0B/\x0C 非 HTTP whitespace，剥掉会把
            // parsing-nosniff 规则 9/10（`nosniff\x0B` 期望 nosniff=false）翻成
            // 门激活面。shim 侧 get-decode-split 同语义（part01 _zwXctoNosniff）。
            //   https://fetch.spec.whatwg.org/#concept-header-value-normalize
            let name = name.trim_matches([' ', '\t']);
            let value = value.trim_matches([' ', '\t']);
            headers.push((name.to_string(), value.to_string()));
        }
    }
    Some(Ok(fetchsec_response(
        req,
        220,
        "YOU HAVE NO POWER HERE",
        headers,
        b"// nothing to see here".to_vec(),
    )))
}

/// js.py `log('FAIL: <type>')` / `p()` 体派生（script.html 与 importscripts.js
/// 双通道共用——type 缺省上游 sentinel "Content-Type missing" 进体；outcome
/// `p` 臂换 p()）。
pub(crate) fn fetchsec_js_body(type_param: Option<&str>, outcome: &str) -> String {
    let type_val = type_param.unwrap_or("Content-Type missing");
    let tail = if outcome == "p" {
        "p()".to_string()
    } else {
        format!("log('FAIL: {type_val}')")
    };
    format!("// nothing to see here\n{tail}")
}

/// js.py——XCTO: nosniff 恒发；CT 仅 `?type=` 在场时发（`?type=` 空值发空头，
/// 门消费臂 CT 缺失/空值统一拦截面）；体按 outcome（缺省 f → FAIL log 面）。
pub(crate) fn route_fetchsec_js_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let type_param = wpt_query_value(query, "type");
    let outcome = wpt_query_value(query, "outcome").unwrap_or_else(|| "f".to_string());
    let mut headers = vec![("x-content-type-options".to_string(), "nosniff".to_string())];
    if let Some(type_val) = &type_param {
        headers.push(("content-type".to_string(), type_val.clone()));
    }
    let body = fetchsec_js_body(type_param.as_deref(), &outcome);
    Some(Ok(fetchsec_response(req, 200, "OK", headers, body.into_bytes())))
}

/// css.py——nosniff 恒发 + CT 可选 + `/* nothing to see here */` 体；
/// If-Modified-Since 在场 → 304 同头空体（Revalidated 双臂形；runner 通道不发
/// 条件头——css.py 无 Last-Modified/ETag 校验器，304 臂为保真后备）。
pub(crate) fn route_fetchsec_css_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let type_param = wpt_query_value(query, "type");
    let mut headers = vec![("x-content-type-options".to_string(), "nosniff".to_string())];
    if let Some(type_val) = &type_param {
        headers.push(("content-type".to_string(), type_val.clone()));
    }
    if fetchsec_req_header(req, "if-modified-since").is_some() {
        return Some(Ok(fetchsec_response(req, 304, "Not Modified", headers, Vec::new())));
    }
    Some(Ok(fetchsec_response(
        req,
        200,
        "OK",
        headers,
        b"/* nothing to see here */".to_vec(),
    )))
}

/// nosniff image.py——96×96 真图字节 + XCTO 恒发 + CT 可选（image.html 全臂
/// expect load + width 96——「images get always sniffed」无 MIME 门消费面）。
pub(crate) fn route_fetchsec_nosniff_image_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut headers = vec![("x-content-type-options".to_string(), "nosniff".to_string())];
    if let Some(type_val) = wpt_query_value(query, "type") {
        headers.push(("content-type".to_string(), type_val));
    }
    Some(Ok(fetchsec_response(
        req,
        200,
        "OK",
        headers,
        ZW_FETCHSEC_PNG_96.to_vec(),
    )))
}

/// corp hello.py/script.py 共头装配——CORP 头（`?corp=` 必带）+ Origin 请求头
/// 在场回 ACAO（cors 臂 CORS check 面；no-cors 臂无 Origin 头零 ACAO）。
fn fetchsec_corp_headers(req: &zero_engine::fetch_bridge::FetchRequest, query: &str) -> Vec<(String, String)> {
    let mut headers = Vec::new();
    if let Some(corp) = wpt_query_value(query, "corp") {
        headers.push(("Cross-Origin-Resource-Policy".to_string(), corp));
    }
    if let Some(origin) = fetchsec_req_header(req, "origin") {
        headers.push(("Access-Control-Allow-Origin".to_string(), origin));
    }
    headers
}

/// corp hello.py——200 + CORP/ACAO 头 + "hello" 体（fetch.any/fetch.https.any
/// 断言 `response.text() === "hello"`）。
pub(crate) fn route_fetchsec_corp_hello_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    Some(Ok(fetchsec_response(
        req,
        200,
        "OK",
        fetchsec_corp_headers(req, query),
        b"hello".to_vec(),
    )))
}

/// corp script.py——同 hello.py 头装配 + 空体（script-loads 只断言 load/error
/// 事件；无 CT 头 + script.py 无 XCTO → 门消费臂 nosniff 未断言 + CT 缺失
/// 放行面）。
pub(crate) fn route_fetchsec_corp_script_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    Some(Ok(fetchsec_response(
        req,
        200,
        "OK",
        fetchsec_corp_headers(req, query),
        Vec::new(),
    )))
}

/// corp image.py——green.png（语料盘上 100×50 PNG，87 字节）+ CORP/ACAO 头 +
/// CT 可选（image-loads 只断言事件，无 width 断言）。
pub(crate) fn route_fetchsec_corp_image_py(
    ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut headers = fetchsec_corp_headers(req, query);
    if let Some(type_val) = wpt_query_value(query, "type") {
        headers.push(("content-type".to_string(), type_val));
    }
    let body =
        std::fs::read(ctx.root.join("fetch/cross-origin-resource-policy/resources/green.png")).unwrap_or_default();
    Some(Ok(fetchsec_response(req, 200, "OK", headers, body)))
}

/// corp redirect.py——302 + Location（redirectTo 百分号解码）+ 可选 CORP 头 +
/// 空体（重定向逐跳 CORP 门「redirect 响应带头」臂消费面）。
pub(crate) fn route_fetchsec_corp_redirect_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut headers = Vec::new();
    if let Some(target) = wpt_query_value(query, "redirectTo") {
        headers.push(("Location".to_string(), target));
    }
    if let Some(corp) = wpt_query_value(query, "corp") {
        headers.push(("Cross-Origin-Resource-Policy".to_string(), corp));
    }
    Some(Ok(fetchsec_response(req, 302, "Found", headers, Vec::new())))
}

/// 图片解码通道臂（wpt_data_image_fetcher 消费，secfeat_image_arm 同位）——
/// 两 image.py 端点的解码面载荷：nosniff 臂 96×96 PNG 常量（img.width==96
/// 断言），corp 臂语料 green.png 盘上字节。路径 contains 匹配（host 无关——
/// 解码通道本就只放行 wpt.test 前缀 URL，contains 仅收敛端点面）。未命中
/// None 落穿既有 strip 链。
pub(crate) fn fetchsec_image_arm(root: &std::path::Path, url: &str) -> Option<Vec<u8>> {
    if url.contains("/fetch/nosniff/resources/image.py") {
        return Some(ZW_FETCHSEC_PNG_96.to_vec());
    }
    if url.contains("/fetch/cross-origin-resource-policy/resources/image.py") {
        return Some(
            std::fs::read(root.join("fetch/cross-origin-resource-policy/resources/green.png")).unwrap_or_default(),
        );
    }
    None
}

/// `content-security-policy/unsafe-eval/support/echo-eval-with-policy.py` 臂（刀evframe，
/// wptfyi-network DC-2 unsafe-eval iframe 面）——上游 wptserve handler 1:1
///（web-platform-tests master content-security-policy/unsafe-eval/support/
/// echo-eval-with-policy.py，2026-12-22 拉取）：`?policy=` 查询首值作
/// `Content-Security-Policy` 响应头（`request.GET.first(b"policy")` 语义）+
/// `text/html`，体 = 上游 b""" 模板原文（check_eval 三态判定 + postMessage
/// 判据面——eval-in-iframe.html 两帧装载页）。此前无专用臂：静态兜底把 .py
/// 原文当 HTML 服出（b""" 串内字面 `<script>` 块恰好执行、postMessage 可达），
/// 但 CSP 响应头缺席 → 帧 doc 无政策 → 帧 eval 门零触发（iframe-in-iframe /
/// parent-in-iframe 4F 根因）。
pub(crate) fn route_fetchsec_echo_eval_policy_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let policy = wpt_query_value(query, "policy").unwrap_or_default();
    let body: &str = "
<!DOCTYPE html>
<html>
<script>
function check_eval(context) {
  context.eval_check_variable = 0;
  try {
    id = context.eval(\"eval_check_variable + 1\");
  } catch (e) {
    if (e instanceof EvalError) {
      if (context.eval_check_variable === 0)
        return \"blocked\";
      else
        return \"EvalError exception, but eval was executed\";
    } else {
      return \"Unexpected exception: \" + e.message;
    }
  }
  return \"allowed\";
}

window.parent.postMessage({
  evalInIframe: check_eval(window),
  evalInParent: check_eval(parent),
});
</script>
</html>
";
    Some(Ok(fetchsec_response(
        req,
        200,
        "OK",
        vec![
            ("Content-Type".to_string(), "text/html".to_string()),
            ("Content-Security-Policy".to_string(), policy),
        ],
        body.as_bytes().to_vec(),
    )))
}
