//! Worklets WPT 端点族（`worklets/resources/*.py`）。
//!
//! 上游脚本：set-cookie.py / credentials.py / referrer-checker.py。
//! runner 无 wptserve Python 执行面，按上游语义等价仿真。

use super::*;

fn header_value<'a>(req: &'a zero_engine::fetch_bridge::FetchRequest, name: &str) -> Option<&'a str> {
    req.headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn request_source_origin(req: &zero_engine::fetch_bridge::FetchRequest) -> String {
    if let Some(origin) = header_value(req, "origin").filter(|value| !value.is_empty()) {
        return origin.to_string();
    }
    req.url
        .split_once("://")
        .map(|(scheme, rest)| {
            let authority = rest.split('/').next().unwrap_or("");
            format!("{scheme}://{authority}")
        })
        .unwrap_or_default()
}

fn cookie_value(req: &zero_engine::fetch_bridge::FetchRequest, name: &str) -> Option<String> {
    let raw = header_value(req, "cookie")?;
    for part in raw.split(';') {
        let part = part.trim();
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        if k.trim() == name {
            return Some(v.trim().to_string());
        }
    }
    None
}

/// `worklets/resources/set-cookie.py`：Set-Cookie + 反射 Origin 的 ACAO + ACAC。
pub(crate) fn route_worklets_set_cookie_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let name = wpt_query_value(query, "name").unwrap_or_default();
    let value = wpt_query_value(query, "value").unwrap_or_default();
    let source_origin = request_source_origin(req);
    let mut headers = Vec::new();
    if !name.is_empty() {
        headers.push(("set-cookie".into(), format!("{name}={value}")));
    }
    headers.push(("access-control-allow-origin".into(), source_origin));
    headers.push(("access-control-allow-credentials".into(), "true".into()));
    headers.push(("content-type".into(), "text/javascript".into()));
    wpt_add_fetch_metadata(&mut headers, req, 200);
    Some(Ok(zero_engine::fetch_bridge::FetchResponse {
        status: 200,
        status_text: wpt_status_text(200).to_string(),
        headers,
        body: String::new(),
        body_bytes: Some(Vec::new()),
    }))
}

/// `worklets/resources/credentials.py`：校验请求 Cookie 是否等于查询 `value`。
pub(crate) fn route_worklets_credentials_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let expected = wpt_query_value(query, "value");
    let cookie = cookie_value(req, "cookieName");
    let matched = cookie == expected;
    let status = if matched { 200 } else { 404 };
    let source_origin = request_source_origin(req);
    let mut headers = Vec::new();
    headers.push(("content-type".into(), "text/javascript".into()));
    headers.push(("access-control-allow-origin".into(), source_origin));
    headers.push(("access-control-allow-credentials".into(), "true".into()));
    wpt_add_fetch_metadata(&mut headers, req, status);
    Some(Ok(zero_engine::fetch_bridge::FetchResponse {
        status,
        status_text: wpt_status_text(status).to_string(),
        headers,
        body: String::new(),
        body_bytes: Some(Vec::new()),
    }))
}

/// `worklets/resources/referrer-checker.py`：按 Referer 头匹配预期 referrer。
pub(crate) fn route_worklets_referrer_checker_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let referrer_policy = wpt_query_value(query, "referrer_policy").unwrap_or_default();
    let expected_referrer = wpt_query_value(query, "expected_referrer").unwrap_or_default();
    let referrer = header_value(req, "referer")
        .or_else(|| header_value(req, "referrer"))
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("")
        .to_string();
    let known_policy = matches!(referrer_policy.as_str(), "no-referrer" | "origin" | "same-origin");
    let status = if known_policy && referrer == expected_referrer {
        200
    } else {
        404
    };
    let mut headers = Vec::new();
    headers.push(("content-type".into(), "text/javascript".into()));
    headers.push(("access-control-allow-origin".into(), "*".into()));
    wpt_add_fetch_metadata(&mut headers, req, status);
    Some(Ok(zero_engine::fetch_bridge::FetchResponse {
        status,
        status_text: wpt_status_text(status).to_string(),
        headers,
        body: String::new(),
        body_bytes: Some(Vec::new()),
    }))
}
