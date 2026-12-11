//! XMLHttpRequest 端点缺口族——wptfyi-network DC-2 刀xhr-ep（2026-12-12）：余量预勘
//! （evidence/2026-12-11-xhr-cookies-ws-recon.md）列出的 22 未移植端点 1:1 注册臂。
//! 全通道基线 taxonomy 与移植判读（evidence/2026-12-12-knife-xhr-endpoints.md）
//! 实证 29 页 56 子测为端点门控失败（页请求未注册端点 → dispatch 落穿静态读 →
//! 404 空体，跨源面 CORS 判据失败 → Failed to fetch）。上游源逐字对照
//! https://github.com/web-platform-tests/wpt/blob/3159769/xhr/resources/<name>.py。
//! 暂缓两压缩端点：gzip.py/zlib.py 需要 deflate 压缩依赖 + fetch 桥
//! Content-Encoding 解码（响应解不出即恒真败，移植零收益），FIXME 挂 runner
//! 解码刀面。

use super::*;

/// 端点族共用响应装配——头拼装后统一补 fetch metadata（与既有臂同款不变量）。
fn ep_response(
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

/// 端点族共用请求头读取（首个命中值；大小写不敏感）。
fn ep_req_header(req: &zero_engine::fetch_bridge::FetchRequest, name: &str) -> Option<String> {
    req.headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.clone())
}

/// 端点族共用 Origin 回显（无 Origin 头回空串——与既有 CORS 臂口径一致）。
fn ep_origin(req: &zero_engine::fetch_bridge::FetchRequest) -> String {
    ep_req_header(req, "origin").unwrap_or_default()
}

/// 端点族共用 Cookie 解析（`Cookie` 头 `name=value; …` 序列；上游 request.cookies）。
fn ep_cookies(req: &zero_engine::fetch_bridge::FetchRequest) -> Vec<(String, String)> {
    ep_req_header(req, "cookie")
        .unwrap_or_default()
        .split(';')
        .filter_map(|pair| {
            let (name, value) = pair.trim().split_once('=')?;
            Some((name.trim().to_string(), value.trim().to_string()))
        })
        .collect()
}

/// accept.py——Content-Type text/plain + 体 = 请求 `Accept` 头原文（缺席 "NO"）。
pub(crate) fn route_xhr_ep_accept(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let accept = ep_req_header(req, "accept").unwrap_or_else(|| "NO".to_string());
    let headers = vec![("content-type".into(), "text/plain".into())];
    Some(Ok(ep_response(req, 200, "OK", headers, accept.into_bytes())))
}

/// requri.py——`?full` 回完整请求 URL，否则回路径含 query（wptserve
/// `request_path` 语义）。open-url-fragment 断言 `requri.py?help=$` 尾形态。
pub(crate) fn route_xhr_ep_requri(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let body = if wpt_query_value(query, "full").is_some() {
        req.url.clone()
    } else {
        path_part.to_string()
    };
    let headers = vec![("content-type".into(), "text/plain".into())];
    Some(Ok(ep_response(req, 200, "OK", headers, body.into_bytes())))
}

/// conditional.py——条件请求判据：OPTIONS preflight 回 `ACAO *` + `ACAH:
/// IF-NONE-MATCH`；`?tag=` → ETag `"tag"`、`?date=` → Last-Modified；`If-None-Match`
/// == tag 或 `If-Modified-Since` == date → 304（自定义 reason "SUPERCOOL"）；
/// 否则 200 text/plain "MAYBE NOT"（`?cors` 缺席时补 `ACAO *`）。
pub(crate) fn route_xhr_ep_conditional(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let tag = wpt_query_value(query, "tag");
    let date = wpt_query_value(query, "date");
    let cors = wpt_query_value(query, "cors").is_some();
    if req.method == "OPTIONS" {
        let headers = vec![
            ("access-control-allow-origin".into(), "*".into()),
            ("access-control-allow-headers".into(), "IF-NONE-MATCH".into()),
        ];
        return Some(Ok(ep_response(req, 200, "OK", headers, Vec::new())));
    }
    let mut headers: Vec<(String, String)> = Vec::new();
    if let Some(tag) = &tag {
        headers.push(("etag".into(), format!("\"{tag}\"")));
    } else if let Some(date) = &date {
        headers.push(("last-modified".into(), date.clone()));
    }
    if cors {
        headers.push(("access-control-allow-origin".into(), "*".into()));
    }
    let match_tag = ep_req_header(req, "if-none-match").is_some_and(|m| Some(m) == tag);
    let match_date = ep_req_header(req, "if-modified-since").is_some_and(|m| Some(m) == date);
    if match_tag || match_date {
        return Some(Ok(ep_response(req, 304, "SUPERCOOL", headers, Vec::new())));
    }
    if !cors {
        headers.push(("access-control-allow-origin".into(), "*".into()));
    }
    headers.push(("content-type".into(), "text/plain".into()));
    Some(Ok(ep_response(req, 200, "OK", headers, b"MAYBE NOT".to_vec())))
}

/// echo-method.py——体 = 请求方法原文（text/plain）。上游注释的「头与体同包发送」
/// 分包面为真实传输层语义，进程内 runner 无对应可测面。
pub(crate) fn route_xhr_ep_echo_method(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let headers = vec![("content-type".into(), "text/plain".into())];
    Some(Ok(ep_response(
        req,
        200,
        "OK",
        headers,
        req.method.clone().into_bytes(),
    )))
}

/// header-user-agent.py——`ACAO *` + `Max-Age 0` + `ACAH x-test`；OPTIONS 且无
/// `User-Agent` → 400；否则有 `User-Agent` → "PASS"，缺席 → 400 FAIL。
pub(crate) fn route_xhr_ep_header_user_agent(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let headers = vec![
        ("access-control-allow-origin".into(), "*".into()),
        ("access-control-max-age".into(), "0".into()),
        ("access-control-allow-headers".into(), "x-test".into()),
    ];
    let ua = ep_req_header(req, "user-agent").is_some_and(|v| !v.is_empty());
    if req.method == "OPTIONS" {
        if ua {
            return Some(Ok(ep_response(req, 200, "OK", headers, Vec::new())));
        }
        return Some(Ok(ep_response(
            req,
            400,
            "Bad Request",
            headers,
            b"FAIL: User-Agent header missing in preflight request.".to_vec(),
        )));
    }
    if ua {
        return Some(Ok(ep_response(req, 200, "OK", headers, b"PASS".to_vec())));
    }
    Some(Ok(ep_response(
        req,
        400,
        "Bad Request",
        headers,
        b"FAIL: User-Agent header missing in request".to_vec(),
    )))
}

/// access-control-allow-lists.py——`?origin/headers/methods` 任一在场即回显对应
/// CORS 头；体 = 全请求头 JSON（重复头取首值，上游 dict(headers) 折叠语义）。
pub(crate) fn route_xhr_ep_allow_lists(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut headers: Vec<(String, String)> = Vec::new();
    if let Some(origin) = wpt_query_value(query, "origin") {
        headers.push(("access-control-allow-origin".into(), origin));
    }
    if let Some(allow_headers) = wpt_query_value(query, "headers") {
        headers.push(("access-control-allow-headers".into(), allow_headers));
    }
    if let Some(methods) = wpt_query_value(query, "methods") {
        headers.push(("access-control-allow-methods".into(), methods));
    }
    headers.push(("content-type".into(), "text/plain".into()));
    let mut map = serde_json::Map::new();
    for (name, value) in &req.headers {
        map.entry(name.as_str())
            .or_insert(serde_json::Value::String(value.clone()));
    }
    let body = serde_json::Value::Object(map).to_string().into_bytes();
    Some(Ok(ep_response(req, 200, "OK", headers, body)))
}

/// access-control-auth-basic.py——CORS Basic 认证判据：恒 `no-store`、ACAO origin
/// 与 `ACAC true`；OPTIONS 回 `ACAM: PUT`；否则 Basic 凭据用户名缺席或不等于
/// `?uid` 时回 401 与 `WWW-Authenticate: Basic realm='Test Realm/Cross Origin'`
/// 及体 "Authentication cancelled"；匹配回体 "User: u, Password: p"。
pub(crate) fn route_xhr_ep_auth_basic(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let uid = wpt_query_value(query, "uid");
    let mut headers = vec![
        ("cache-control".into(), "no-store".into()),
        ("access-control-allow-origin".into(), ep_origin(req)),
        ("access-control-allow-credentials".into(), "true".into()),
    ];
    if req.method == "OPTIONS" {
        headers.push(("access-control-allow-methods".into(), "PUT".into()));
        return Some(Ok(ep_response(req, 200, "OK", headers, Vec::new())));
    }
    let credentials = ep_req_header(req, "authorization").and_then(|v| {
        let b64 = v.strip_prefix("Basic ").or_else(|| v.strip_prefix("basic "))?;
        use base64::Engine as _;
        let decoded = base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()?;
        let (user, pass) = String::from_utf8_lossy(&decoded)
            .split_once(':')
            .map(|(u, p)| (u.to_string(), p.to_string()))?;
        Some((user, pass))
    });
    let authorized = matches!(
        (&credentials, &uid),
        (Some((user, _)), Some(uid)) if user == uid
    );
    if !authorized {
        headers.push((
            "www-authenticate".into(),
            "Basic realm='Test Realm/Cross Origin'".into(),
        ));
        return Some(Ok(ep_response(
            req,
            401,
            "Unauthorized",
            headers,
            b"Authentication cancelled".to_vec(),
        )));
    }
    let (user, pass) = credentials.expect("authorized 判据已保证 Some");
    let body = format!("User: {user}, Password: {pass}");
    headers.push(("content-type".into(), "text/plain".into()));
    Some(Ok(ep_response(req, 200, "OK", headers, body.into_bytes())))
}

/// access-control-basic-denied.py——无 ACAO 的拒绝端点：`no-store` + text/plain +
/// 体 "FAIL: Cross-domain access allowed."（跨源 XHR 判据应读失败）。
pub(crate) fn route_xhr_ep_basic_denied(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let headers = vec![
        ("cache-control".into(), "no-store".into()),
        ("content-type".into(), "text/plain".into()),
    ];
    Some(Ok(ep_response(
        req,
        200,
        "OK",
        headers,
        b"FAIL: Cross-domain access allowed.".to_vec(),
    )))
}

/// access-control-basic-options-not-supported.py——`no-store` 恒置；非 OPTIONS：
/// 有 Origin → `ACAC true` + ACAO origin（200），缺席 → 500；OPTIONS → 400
/// （preflight 不被支持判据）。
pub(crate) fn route_xhr_ep_options_not_supported(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let mut headers: Vec<(String, String)> = Vec::new();
    headers.push(("cache-control".into(), "no-store".into()));
    if req.method != "OPTIONS" {
        if let Some(origin) = ep_req_header(req, "origin") {
            headers.push(("access-control-allow-credentials".into(), "true".into()));
            headers.push(("access-control-allow-origin".into(), origin));
            return Some(Ok(ep_response(req, 200, "OK", headers, Vec::new())));
        }
        return Some(Ok(ep_response(req, 500, "Internal Server Error", headers, Vec::new())));
    }
    Some(Ok(ep_response(req, 400, "Bad Request", headers, Vec::new())))
}

/// access-control-allow-with-body.py——固定 CORS 头集（ACAH X-Requested-With、
/// Max-Age 0、`ACAO *`、`ACAM *`、`Vary: Accept-Encoding`、text/plain）+ 体 "PASS"
/// （preflight 通过判据要求响应有体可读）。
pub(crate) fn route_xhr_ep_allow_with_body(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let headers = vec![
        ("cache-control".into(), "no-store".into()),
        ("access-control-allow-headers".into(), "X-Requested-With".into()),
        ("access-control-max-age".into(), "0".into()),
        ("access-control-allow-origin".into(), "*".into()),
        ("access-control-allow-methods".into(), "*".into()),
        ("vary".into(), "Accept-Encoding".into()),
        ("content-type".into(), "text/plain".into()),
    ];
    Some(Ok(ep_response(req, 200, "OK", headers, b"PASS".to_vec())))
}

/// access-control-cookie.py——`?cookie_name` 判据端点：恒 `no-store` + ACAO origin
/// + `ACAC true`；请求所带全部 cookie 逐个回 `Set-Cookie: <name>=deleted;
/// expires=<昨日>`（上游 expires=-1day）；`cookie_name` 在场则补 `Set-Cookie:
/// <name>=COOKIE; expires=<明日>`。
pub(crate) fn route_xhr_ep_control_cookie(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let cookie_name = wpt_query_value(query, "cookie_name").unwrap_or_default();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut headers = vec![
        ("cache-control".into(), "no-store".into()),
        ("access-control-allow-origin".into(), ep_origin(req)),
        ("access-control-allow-credentials".into(), "true".into()),
    ];
    for (name, _) in ep_cookies(req) {
        headers.push((
            "set-cookie".into(),
            format!(
                "{name}=deleted; expires={}",
                super::http_cache::http_date_from_unix(now - 86_400)
            ),
        ));
    }
    if !cookie_name.is_empty() {
        headers.push((
            "set-cookie".into(),
            format!(
                "{cookie_name}=COOKIE; expires={}",
                super::http_cache::http_date_from_unix(now + 86_400)
            ),
        ));
    }
    Some(Ok(ep_response(req, 200, "OK", headers, Vec::new())))
}

/// access-control-preflight-denied.py——token 状态机判据端点（server.stash 语义，
/// [`WPT_TOKEN_STASH`] 承载；take = 破坏性读、put = 覆写，与上游 take/put 对齐）：
/// 恒 `no-store` + ACAO origin + `Max-Age 1`。`command=reset`（GET）→ 状态清空回
/// "Server state reset"（非 GET → 400 Invalid Method）；Uninitialized 态 OPTIONS →
/// 体 "This request should not be displayed." + 状态置 Denied（UA 判据应因缺
/// ACAM 拒发实际请求）；Denied 态 GET+`command=complete` → 状态清空回 "Request
/// successfully blocked."，否则状态置 Deny Ignored + 400 "FAIL: The request was
/// not denied."；Deny Ignored 态 → 清空 + 400 "FAIL: Deny Ignored"；余态清空 +
/// 400 "FAIL: Unknown Error."。
pub(crate) fn route_xhr_ep_preflight_denied(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    // 上游 token = request.GET.first(b"token", None)；缺席时 stash 键空串
    //（wptserve stash 对 None token 抛错回 500——语料判据页恒带 token，
    // 此臂仅兜底形态）。
    let token = wpt_query_value(query, "token").unwrap_or_default();
    let command = wpt_query_value(query, "command");
    let state = {
        let mut stash = match WPT_TOKEN_STASH.lock() {
            Ok(s) => s,
            Err(_) => {
                return Some(Err("preflight-denied stash poisoned".to_string()));
            }
        };
        stash.remove(&token).unwrap_or_default()
    };
    let state = if state.is_empty() {
        "Uninitialized"
    } else {
        state.as_str()
    };
    let headers = vec![
        ("cache-control".into(), "no-store".into()),
        ("access-control-allow-origin".into(), ep_origin(req)),
        ("access-control-max-age".into(), "1".into()),
    ];
    let put_state = |value: &str| {
        if let Ok(mut stash) = WPT_TOKEN_STASH.lock() {
            stash.insert(token.clone(), value.to_string());
        }
    };
    let fail = |headers: Vec<(String, String)>, message: &str, put: Option<&str>| {
        if let Some(value) = put {
            put_state(value);
        }
        ep_response(
            req,
            400,
            "Bad Request",
            headers,
            format!("FAIL: {message}").into_bytes(),
        )
    };
    if command.as_deref() == Some("reset") {
        if req.method == "GET" {
            put_state("");
            return Some(Ok(ep_response(req, 200, "OK", headers, b"Server state reset".to_vec())));
        }
        return Some(Ok(fail(headers, "Invalid Method.", Some(""))));
    }
    match state {
        "Uninitialized" => {
            if req.method == "OPTIONS" {
                put_state("Denied");
                return Some(Ok(ep_response(
                    req,
                    200,
                    "OK",
                    headers,
                    b"This request should not be displayed.".to_vec(),
                )));
            }
            Some(Ok(fail(headers, state, Some(""))))
        }
        "Denied" => {
            if req.method == "GET" && command.as_deref() == Some("complete") {
                put_state("");
                return Some(Ok(ep_response(
                    req,
                    200,
                    "OK",
                    headers,
                    b"Request successfully blocked.".to_vec(),
                )));
            }
            Some(Ok(fail(headers, "The request was not denied.", Some("Deny Ignored"))))
        }
        "Deny Ignored" => Some(Ok(fail(headers, state, Some("")))),
        _ => Some(Ok(fail(headers, "Unknown Error.", Some("")))),
    }
}

/// access-control-preflight-request-must-not-contain-cookie.py——preflight 载 cookie
/// 判据：OPTIONS 且带 cookie `foo` → 400；否则 `no-store` + ACAO origin + `ACAC
/// true` + `ACAH: X-Proprietary-Header` + `Connection: close`，带 cookie `foo` 时
/// 体回其值。
pub(crate) fn route_xhr_ep_preflight_no_cookie(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let cookie_foo = ep_cookies(req)
        .into_iter()
        .find(|(name, _)| name == "foo")
        .map(|(_, value)| value);
    if req.method == "OPTIONS" && cookie_foo.is_some() {
        return Some(Ok(ep_response(req, 400, "Bad Request", Vec::new(), Vec::new())));
    }
    let headers = vec![
        ("cache-control".into(), "no-store".into()),
        ("access-control-allow-origin".into(), ep_origin(req)),
        ("access-control-allow-credentials".into(), "true".into()),
        ("access-control-allow-headers".into(), "X-Proprietary-Header".into()),
        ("connection".into(), "close".into()),
    ];
    let body = cookie_foo.unwrap_or_default().into_bytes();
    Some(Ok(ep_response(req, 200, "OK", headers, body)))
}

/// last-modified.py——体 = `xhr/resources/well-formed.xml`（语料盘上文件），
/// `Last-Modified` = 该文件 mtime 的 IMF-fixdate（复用 [`super::http_cache::
/// http_date_from_unix`]），`Content-Type: application/xml`。
pub(crate) fn route_xhr_ep_last_modified(
    ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let source = ctx.root.join("xhr/resources/well-formed.xml");
    let bytes = match std::fs::read(&source) {
        Ok(bytes) => bytes,
        Err(e) => return Some(Err(format!("well-formed.xml read: {e}"))),
    };
    let mtime_secs = match std::fs::metadata(&source).and_then(|m| m.modified()) {
        Ok(modified) => modified
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0),
        Err(_) => 0,
    };
    let headers = vec![
        (
            "last-modified".into(),
            super::http_cache::http_date_from_unix(mtime_secs),
        ),
        ("content-type".into(), "application/xml".into()),
    ];
    Some(Ok(ep_response(req, 200, "OK", headers, bytes)))
}

// 六 charset/字节体腿端点——固定 `Content-Type` + 固定字节体（[`ep_response`]
// body_bytes 承载非 UTF-8 体）：invalid-utf8-html.py（utf-8 + `\xff`）、
// img-utf8-html.py（utf-8 + `<img>foo`）、win-1252-html.py（windows-1252 +
// `chr(0xff)`）、win-1252-xml.py（application/xml;windows-1252 + `<\xff/>`）、
// shift-jis-html.py（shift-jis + 片假名テスト字节 83 65 83 58 83 67）、
// empty-div-utf8-html.py（utf-8 + DOCTYPE/div）。

/// invalid-utf8-html.py。
pub(crate) fn route_xhr_ep_invalid_utf8_html(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let headers = vec![("content-type".into(), "text/html;charset=utf-8".into())];
    Some(Ok(ep_response(req, 200, "OK", headers, vec![0xff])))
}

/// img-utf8-html.py。
pub(crate) fn route_xhr_ep_img_utf8_html(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let headers = vec![("content-type".into(), "text/html;charset=utf-8".into())];
    Some(Ok(ep_response(req, 200, "OK", headers, b"<img>foo".to_vec())))
}

/// win-1252-html.py。
pub(crate) fn route_xhr_ep_win_1252_html(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let headers = vec![("content-type".into(), "text/html;charset=windows-1252".into())];
    Some(Ok(ep_response(req, 200, "OK", headers, vec![0xff])))
}

/// win-1252-xml.py。
pub(crate) fn route_xhr_ep_win_1252_xml(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let headers = vec![("content-type".into(), "application/xml;charset=windows-1252".into())];
    Some(Ok(ep_response(req, 200, "OK", headers, b"<\xff/>".to_vec())))
}

/// shift-jis-html.py——片假名テスト（"test"）Shift-JIS 字节。
pub(crate) fn route_xhr_ep_shift_jis_html(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let headers = vec![("content-type".into(), "text/html;charset=shift-jis".into())];
    Some(Ok(ep_response(
        req,
        200,
        "OK",
        headers,
        vec![0x83, 0x65, 0x83, 0x58, 0x83, 0x67],
    )))
}

/// empty-div-utf8-html.py。
pub(crate) fn route_xhr_ep_empty_div_utf8_html(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let headers = vec![("content-type".into(), "text/html;charset=utf-8".into())];
    Some(Ok(ep_response(
        req,
        200,
        "OK",
        headers,
        b"<!DOCTYPE html><div></div>".to_vec(),
    )))
}

/// infinite-redirects.py——自指重定向环判据（引擎重定向上限终答网络错误）：
/// `Location` = `scheme://netloc/path?page={page}&type={type}&mix={mix}`；`?page=
/// alternate` → default（否则 alternate）；`?type=301` → 301（否则 302）；
/// `?mix=1` 翻转 type。响应状态恒 301（上游 `return 301` 恒定，type 仅入
/// Location 内容）+ `Cache-Control: no-cache` + `Pragma: no-cache` + 体
/// "Hello guest. You have been redirected to <new_location>"。
pub(crate) fn route_xhr_ep_infinite_redirects(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = req.url.split_once('?').map(|(_, q)| q).unwrap_or("");
    let page = if wpt_query_value(query, "page").as_deref() == Some("alternate") {
        "default"
    } else {
        "alternate"
    };
    let mut redirect_type = if wpt_query_value(query, "type").as_deref() == Some("301") {
        "301"
    } else {
        "302"
    };
    let mix = if wpt_query_value(query, "mix").as_deref() == Some("1") {
        redirect_type = if redirect_type == "301" { "302" } else { "301" };
        "1"
    } else {
        "0"
    };
    // scheme://netloc/path（无 query）——上游 url_parts 三元组拼接。
    let no_query = req.url.split('?').next().unwrap_or(req.url.as_str());
    let base = no_query.to_string();
    let new_location = format!("{base}?page={page}&type={redirect_type}&mix={mix}");
    let headers = vec![
        ("cache-control".into(), "no-cache".into()),
        ("pragma".into(), "no-cache".into()),
        ("location".into(), new_location.clone()),
        ("content-type".into(), "text/plain".into()),
    ];
    let body = format!("Hello guest. You have been redirected to {new_location}");
    Some(Ok(ep_response(
        req,
        301,
        "Moved Permanently",
        headers,
        body.into_bytes(),
    )))
}

// gzip.py / zlib.py——FIXME: 压缩端点暂缓（wptfyi-network DC-2 刀xhr-ep 收账）：
// 响应需真实 deflate 压缩（runner 无 flate2 类依赖）且判据页断言 UA 侧
// Content-Encoding 解码回显（fetch 桥无解码层）——两层缺位时移植恒真败零收益。
// 解码刀面（fetch 桥 Content-Encoding gzip/deflate + 压缩依赖引入）另立后补臂。
