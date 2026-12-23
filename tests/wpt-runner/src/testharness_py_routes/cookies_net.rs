//! cookies/resources/ 端点族——wptfyi-network DC-2 cookies sidecar 预置刀
//! （runner-confined 形）。上游 1:1 语义移植（pin
//! 315976933870b34d6ea30e3f6643403edae678ba，wptserve handler 不在语料——按上游
//! 脚本逐条仿真）。
//!
//! 刀面注记（活引用集证据：扫描子目录＋helper 链 grep）：本通道活端点——
//! `list.py`/`echo-json.py`（传输回执面：domain-attribute-* 断言腿、
//! secure/set-from-* 回执腿）与 `set.py`（fetch 车道 Cookie 附着刀入册，
//! `set_prefixed_cookie_via_http_test` 置位/清理通道）。`cookie.py`
//! （`httpCookieTest` 置位通道）随该 helper 的 iframe 漏斗定谳摘除（消费页面
//! 维持标记性 Fail，无活调用——臂体与 fetch Set-Cookie 消费链解码见 evidence，
//! 挂 iframe 漏斗刀复活）。其余上游端点（set-cookie.py、drop*、setSameSite*、
//! setSecure/dropSecure、redirectWithCORSHeaders、imgIfMatch、postToParent、
//! list-cookies-for-script）在当前扫描面无活引用（调用页全在 iframe-skip/
//! Non-secure/samesite 排除域），不移植；后续排除面回撤（recon ③ samesite
//! 可执行子集）按需补臂。s338 既有 `cookies/resources/set-cookie.py` 臂
//! （site.rs）不动——调用方与上游 path 参数契约本就分叉，两调用面无交集。
//!
//! 传输腿现状（fetch 车道 Cookie 附着刀落地，2026-12-12）：请求侧附着＝part01
//! s383 判据推广（credentials include 或同源，`_zwCookieHeaderForUrl` jar 检索）；
//! 响应侧消费＝part01 settle `_zwConsumeResponseSetCookie`（Set-Cookie 经
//! getSetCookie 特例入页域 jar，`_zwCookieSetFromWs` 协议门 wss 合成）。回执
//! 端点按请求 Cookie 头应答——断言「不该发送」与「应发送」两腿皆真判。
//! SameSite 读取上下文未建模（jar 不存属性面，samesite/ 目录排除维持）；
//! redirect 中跳消费未接线（挂 httpRedirectCookieTest iframe 漏斗面）。

use super::*;

/// 上游 `helpers.setNoCacheAndCORSHeaders` 1:1——CT application/json＋ACAC true＋
/// ACAO Origin 反射（缺 origin → `*`）＋Cache-Control no-cache＋Expires
///（Fri, 01 Jan 1990 00:00:00 GMT）。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/cookies/resources/helpers.py
fn cookies_cors_json_headers(req: &zero_engine::fetch_bridge::FetchRequest) -> Vec<(String, String)> {
    let origin = req
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("origin"))
        .map(|(_, value)| value.clone())
        .unwrap_or_else(|| "*".to_string());
    vec![
        ("content-type".into(), "application/json".into()),
        ("access-control-allow-credentials".into(), "true".into()),
        ("access-control-allow-origin".into(), origin),
        ("cache-control".into(), "no-cache".into()),
        ("expires".into(), "Fri, 01 Jan 1990 00:00:00 GMT".into()),
    ]
}

fn cookies_json_response(
    req: &zero_engine::fetch_bridge::FetchRequest,
    status: u16,
    mut headers: Vec<(String, String)>,
    body: &str,
) -> zero_engine::fetch_bridge::FetchResponse {
    wpt_add_fetch_metadata(&mut headers, req, status);
    zero_engine::fetch_bridge::FetchResponse {
        status,
        status_text: wpt_status_text(status).to_string(),
        headers,
        body: body.to_string(),
        body_bytes: Some(body.as_bytes().to_vec()),
    }
}

/// `cookies/resources/list.py` 臂——请求 Cookie 头回显 JSON dict（值=裸值，
/// 同名后者覆盖——上游 readCookies clobber 注释 1:1；wptserve SimpleCookie
/// 不做 percent 解码，jar 值原样回显）。请求侧 Cookie 附着未接线（见模块头
/// 注记）→ 页面 fetch 到本端点头空表 `{}`。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/cookies/resources/list.py
pub(crate) fn route_cookies_list_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let headers = cookies_cors_json_headers(req);
    // 保首现键序、同名后值覆盖（readCookies `cookies[key] = cookie.value` 语义）。
    let mut cookies: Vec<(String, String)> = Vec::new();
    for (header_name, header_value) in &req.headers {
        if !header_name.eq_ignore_ascii_case("cookie") {
            continue;
        }
        for pair in header_value.split(';') {
            let pair = pair.trim();
            let Some((key, value)) = pair.split_once('=') else {
                continue;
            };
            let key = key.trim().to_string();
            if key.is_empty() {
                continue;
            }
            if let Some(existing) = cookies.iter_mut().find(|(name, _)| *name == key) {
                existing.1 = value.to_string();
            } else {
                cookies.push((key, value.to_string()));
            }
        }
    }
    let mut object = serde_json::Map::new();
    for (key, value) in cookies {
        object.insert(key, serde_json::Value::String(value));
    }
    let body = serde_json::Value::Object(object).to_string();
    Some(Ok(cookies_json_response(req, 200, headers, &body)))
}

/// `cookies/resources/echo-json.py` 臂——请求 Cookie 回显，值=完整
/// `"name=value"` 对（上游 `"%s": "%s"` 对 Morsel str 全对插值，secure/
/// set-from-* 页 `j[name] == "name=value"` 断言面）；get_list 多值 = 同键
/// 重复条目逐对输出（JSON 重复键页侧 parse 后者胜——上游字节形态 1:1）。
/// 头集只 CT/ACAC/ACAO（无 no-cache/Expires——与 setNoCacheAndCORSHeaders
/// 有意差异，上游原文如此）。值不转义逐字插值（上游 %s 同形——语料值无
/// 引号/反斜杠，畸形值面与上游一致产出非严格 JSON）。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/cookies/resources/echo-json.py
pub(crate) fn route_cookies_echo_json_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let mut headers: Vec<(String, String)> = Vec::new();
    headers.push(("content-type".into(), "application/json".into()));
    headers.push(("access-control-allow-credentials".into(), "true".into()));
    if let Some((_, origin)) = req.headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("origin")) {
        headers.push(("access-control-allow-origin".into(), origin.clone()));
    }
    let mut values: Vec<String> = Vec::new();
    for (header_name, header_value) in &req.headers {
        if !header_name.eq_ignore_ascii_case("cookie") {
            continue;
        }
        for pair in header_value.split(';') {
            let pair = pair.trim();
            if pair.is_empty() || !pair.contains('=') {
                continue;
            }
            let key = pair.split('=').next().unwrap_or("").trim();
            if key.is_empty() {
                continue;
            }
            values.push(format!("\"{key}\": \"{pair}\""));
        }
    }
    let body = format!("{{ {} }}", values.join(","));
    Some(Ok(cookies_json_response(req, 200, headers, &body)))
}

/// `cookies/resources/set.py` 臂——query 原文 percent 解码后作 `Set-Cookie` 回应
/// （上游 `unquote(request.url_parts.query)` 1:1——cookie 串可含空格（`Expires`
/// 属性日期）须解码；wptserve `unquote` 不转 `+`，`percent_decode_str` 同形），
/// 体 `{"success": true}` 逐字节镜像。消费腿＝shim settle `_zwConsumeResponseSetCookie`
/// 将响应 Set-Cookie 入页域 jar（part01 cookies 传输刀，viaHttpApi 存储）。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/cookies/resources/set.py
pub(crate) fn route_cookies_set_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, query)| query).unwrap_or("");
    let query = query.split('#').next().unwrap_or(query);
    let cookie = percent_encoding::percent_decode_str(query)
        .decode_utf8_lossy()
        .to_string();
    let mut headers = cookies_cors_json_headers(req);
    headers.push(("Set-Cookie".into(), cookie));
    Some(Ok(cookies_json_response(req, 200, headers, "{\"success\": true}")))
}

/// `cookiestore/resources/cookie_helper.py` 臂——WPT Cookie Store HTTP 往返辅助端点：
/// - `GET`：回显请求 `Cookie` 头为 `cookie=<urlencoded>`；
/// - `POST`：解析 query/form 中的 `set-cookie=` 参数，附带 `Set-Cookie` 响应头并
///   回显 `set-cookie=<urlencoded>`（CRLF 分隔）。
///
/// https://github.com/web-platform-tests/wpt/blob/c154e12b61/cookiestore/resources/cookie_helper.py
pub(crate) fn route_cookiestore_cookie_helper_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let query = query.split('#').next().unwrap_or(query);
    let mut combined = query.to_string();
    if req.method.eq_ignore_ascii_case("POST")
        && let Some(ref body_str) = req.body
        && !body_str.is_empty()
    {
        if !combined.is_empty() {
            combined.push('&');
        }
        combined.push_str(body_str);
    }
    let mut charset = "utf-8".to_string();
    let mut set_cookies: Vec<String> = Vec::new();
    for pair in combined.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let key = percent_encoding::percent_decode_str(&k.replace('+', " "))
            .decode_utf8_lossy()
            .to_string();
        let val = percent_encoding::percent_decode_str(&v.replace('+', " "))
            .decode_utf8_lossy()
            .to_string();
        if key == "charset" && !val.is_empty() {
            charset = val.to_ascii_lowercase();
        } else if key == "set-cookie" {
            set_cookies.push(val);
        }
    }
    // Python `urllib.parse.quote(s, '')` 对齐：RFC 3986 unreserved（A-Za-z0-9-_.~）不编码。
    const PY_QUOTE_SET: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'~');
    let mut headers: Vec<(String, String)> = vec![("content-type".into(), format!("text/plain; charset={charset}"))];
    let mut lines: Vec<String> = Vec::new();
    if req.method.eq_ignore_ascii_case("POST") {
        for sc in set_cookies {
            let enc = percent_encoding::utf8_percent_encode(&sc, PY_QUOTE_SET).to_string();
            headers.push(("Set-Cookie".into(), sc));
            lines.push(format!("set-cookie={enc}"));
        }
    } else if let Some((_, cookie_val)) = req.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case("cookie")) {
        let enc = percent_encoding::utf8_percent_encode(cookie_val, PY_QUOTE_SET).to_string();
        lines.push(format!("cookie={enc}"));
    }
    let body = lines.join("\r\n");
    headers.push(("content-length".into(), body.len().to_string()));
    Some(Ok(cookies_json_response(req, 200, headers, &body)))
}

/// `cookies/resources/cookie.py` 臂——`httpCookieTest` 置位通道（上游 1:1；随
/// wptfyi-network DC-2 iframe 漏斗刀入册，摘除前账见模块头注记）。`?set=<json>`：
/// JSON string 或 array → 每条一枚 `Set-Cookie` 头（raw 管道无属性改写）；
/// `?location=<url>`：追加 `Location` 返 302 体 `{"redirect": true}`；两臂可并存
/// （Set-Cookie 头先于 Location——上游 append 序）；缺省 200 体
/// `{"success": true}`。底座头 `setNoCacheAndCORSHeaders`＝
/// [`cookies_cors_json_headers`] 1:1。query 解析＝wptserve `parse_qsl` 语义：
/// raw 串先按 `&`/`;` 分对（docstring 注明的分号分裂面）、`+`→空格、再逐值
/// percent 解码；语料侧 helper 经 encodeURIComponent+JSON.stringify 全转义，
/// 两序对合法值等价，按上游序取。json.loads 失败＝非字符串/数组元素同判——
/// 上游 500 形走 Err 网络错误腿（调用方 catch 臂可见，不静默缺头）。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/cookies/resources/cookie.py
pub(crate) fn route_cookies_cookie_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let query = query.split('#').next().unwrap_or(query);
    let mut set_value: Option<String> = None;
    let mut location_value: Option<String> = None;
    for pair in query.split(['&', ';']) {
        let (key, raw) = pair.split_once('=').unwrap_or((pair, ""));
        let value = percent_encoding::percent_decode_str(&raw.replace('+', " "))
            .decode_utf8_lossy()
            .to_string();
        match key {
            "set" => set_value = Some(value),
            "location" => location_value = Some(value),
            _ => {}
        }
    }
    let mut headers = cookies_cors_json_headers(req);
    if let Some(set_param) = set_value {
        let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&set_param) else {
            return Some(Err("cookie.py: set param is not valid JSON".into()));
        };
        let mut cookies: Vec<String> = Vec::new();
        match parsed {
            serde_json::Value::Array(items) => {
                for item in items {
                    let Some(cookie) = item.as_str() else {
                        return Some(Err("cookie.py: set array contains non-string item".into()));
                    };
                    cookies.push(cookie.to_string());
                }
            }
            serde_json::Value::String(single) => cookies.push(single),
            _ => return Some(Err("cookie.py: set param is not a JSON string or array".into())),
        }
        for cookie in cookies {
            headers.push(("Set-Cookie".into(), cookie));
        }
    }
    if let Some(location) = location_value {
        headers.push(("Location".into(), location));
        return Some(Ok(cookies_json_response(req, 302, headers, "{\"redirect\": true}")));
    }
    Some(Ok(cookies_json_response(req, 200, headers, "{\"success\": true}")))
}
