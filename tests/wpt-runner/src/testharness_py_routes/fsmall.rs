//! 刀fsmall（fetch 小块七块导入预勘刀，2026-12-13）——h1 裸响应解析 + content-length
//! /content-type /origin 端点族。
//!
//! 上游 wptserve 端点经 `response.writer.write` 直写裸 HTTP 字节（绕过框架封装），
//! 浏览器的 H1 解析行为（lone CR、状态码宽容解析、CL 列表语义）即被试对象。runner
//! 通道无真 H1 层——本模块提供 `parse_raw_h1_response` 把端点构造的裸字节按 RFC 9112
//! 解析成 [`FetchResponse`]（解析失败 = network error → fetch reject TypeError）；
//! `.asis` 静态资源（wptserve 原样回读裸响应）同走该函数。语义按语料期望钉死：
//! - 行终止：裸 CR 恒 network error；CRLF 与纯 LF 各自自洽（混用 → network error）。
//!   （status-code.py 全 LF 合法；.asis 全 CRLF 合法；lone-cr.window.js 十案全拒。）
//! - 状态行：`HTTP/1.` + 1 位小数点后数字；version 后恰一个 SP（多个 → error）；
//!   status 为 1–3 位 ASCII 数字（1..=999 宽容面——"0 OK"→0、"077 77"→77；
//!   4 位/负数/0xA/C8 → error）；status 与 reason 间 SP/HTAB 串宽容（reason 含
//!   SP/HTAB 合法）；status 行出现 NUL/COLON → error。
//! - 头区：行首空白行终止；行名 token（首空白行 → error、冒号前空白 → error）；
//!   值含 NUL → error。
//! - Content-Length 列表（fetch/content-length 语料判据）：逐头逗号拆分 + OWS trim
//!   后全等字符串且全数字（1..=18 位）→ 截体至该值（体更短 → partial + 消费拒绝
//!   标记头）；全等但非数字 → 忽略头、全量体；不等/含空项 → network error。
//!
//! 本文件各端点 1:1 对齐上游 pin rev：
//! https://github.com/web-platform-tests/wpt/blob/315976933870b34d6ea30e3f6643403edae678ba

use super::*;

/// 裸 H1 解析的错误面——Err(String) 经 dispatch → `__zw_fetch_error` → fetch
/// promise reject TypeError（spec network error 语义，lone-cr/message 断言面）。
pub(crate) fn parse_raw_h1_response(bytes: &[u8]) -> Result<zero_engine::fetch_bridge::FetchResponse, String> {
    // 行终止校验仅及头区（body 为不透明载荷——identical-duplicates.asis 体尾
    // "Test.\n" 裸 LF 合法字节；裸 CR/CRLF-LF 混用判据面全在 status/头行内）。
    // 头区边界：逐 \n 行扫至 trim_cr 后空行（与下方头区解析同一行切分语义）。
    let mut head_len = bytes.len();
    {
        let mut scan = 0usize;
        while let Some(nl) = bytes[scan..].iter().position(|&b| b == b'\n').map(|p| scan + p) {
            if trim_cr(&bytes[scan..nl]).is_empty() {
                head_len = scan;
                break;
            }
            scan = nl + 1;
            if scan >= bytes.len() {
                break;
            }
        }
    }
    let head = &bytes[..head_len];
    // 裸 CR 恒 error（头区内）。
    for (i, &b) in head.iter().enumerate() {
        if b == b'\r' && head.get(i + 1) != Some(&b'\n') {
            return Err("h1: bare CR".into());
        }
    }
    // 混合终止符 error：任一 CRLF 在场时，非 CR 前缀的 LF 均 error（纯 LF 自洽）。
    let has_crlf = head.windows(2).any(|w| w == b"\r\n");
    if has_crlf {
        for (i, &b) in head.iter().enumerate() {
            if b == b'\n' && (i == 0 || head[i - 1] != b'\r') {
                return Err("h1: mixed line terminators".into());
            }
        }
    }
    let Some(first_lf) = bytes.iter().position(|&b| b == b'\n') else {
        return Err("h1: truncated status line".into());
    };
    // RFC 9112 行终止 CRLF 归一——status 行尾 \r 是终止符非 reason 内容（header 行
    // 下方 trim_cr 同构）。裸 CR 已于全输入检查拒绝（\r 非 \n 前缀 → error）。
    // https://rfc-editor.org/rfc/rfc9112#section-2.2
    let status_line = trim_cr(&bytes[..first_lf]);
    let rest = &bytes[first_lf + 1..];
    // version = "HTTP/1." + 恰 1 位数字。
    if status_line.len() < 8 || &status_line[..7] != b"HTTP/1." || !(status_line[7] as char).is_ascii_digit() {
        return Err("h1: bad HTTP version".into());
    }
    let after_ver = &status_line[8..];
    // version 与 status 之间恰一个 SP（before-num 多 SP → error；HTAB 同拒）。
    if after_ver.first() != Some(&b' ') {
        return Err("h1: missing SP after version".into());
    }
    let after_sp = &after_ver[1..];
    if after_sp.first() == Some(&b' ') || after_sp.first() == Some(&b'\t') {
        return Err("h1: extra whitespace before status".into());
    }
    if after_sp.is_empty() {
        return Err("h1: missing status code".into());
    }
    // status token：读至首个 SP/HTAB；1..=3 位 ASCII 数字（>3 位 → error）。
    let status_end = after_sp
        .iter()
        .position(|&b| b == b' ' || b == b'\t')
        .unwrap_or(after_sp.len());
    let status_tok = &after_sp[..status_end];
    if status_tok.is_empty() || status_tok.len() > 3 || !status_tok.iter().all(u8::is_ascii_digit) {
        return Err("h1: invalid status code".into());
    }
    let status: u16 = std::str::from_utf8(status_tok)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "h1: invalid status code".to_string())?;
    // reason：status 后可选；SP/HTAB 串宽容剥离；NUL/COLON 恒 error。
    let reason_bytes = &after_sp[status_end..];
    let reason = if reason_bytes.is_empty() {
        ""
    } else {
        if !reason_bytes.starts_with(b" ") && !reason_bytes.starts_with(b"\t") {
            return Err("h1: missing SP before reason".into());
        }
        let trimmed = trim_ows(reason_bytes);
        if trimmed.iter().any(|&b| b == b'\0' || b == b':') {
            return Err("h1: invalid char in reason".into());
        }
        std::str::from_utf8(trimmed).unwrap_or("")
    };
    // 头区逐行（空行终止；无空行 → 全头区空体——status-code.py 尾形态）。
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut body: &[u8] = b"";
    let mut lines = rest;
    loop {
        let line_end = lines.iter().position(|&b| b == b'\n').unwrap_or(lines.len());
        let raw_line = &lines[..line_end];
        let line = trim_cr(raw_line);
        if line.is_empty() {
            body = &lines[(line_end + 1).min(lines.len())..];
            break;
        }
        if line.first() == Some(&b' ') || line.first() == Some(&b'\t') {
            return Err("h1: whitespace before header name".into());
        }
        let Some(colon) = line.iter().position(|&b| b == b':') else {
            return Err("h1: header line missing colon".into());
        };
        let name = &line[..colon];
        if name.is_empty()
            || name.last() == Some(&b' ')
            || name.last() == Some(&b'\t')
            || name.iter().any(|&b| b == b'\0' || b == b'\t')
        {
            return Err("h1: invalid header name".into());
        }
        if line.contains(&0u8) {
            return Err("h1: NUL in header line".into());
        }
        let value = trim_ows(&line[(colon + 1).min(line.len())..]);
        headers.push((
            String::from_utf8_lossy(name).into_owned(),
            String::from_utf8_lossy(value).into_owned(),
        ));
        if line_end == lines.len() {
            break;
        }
        lines = &lines[line_end + 1..];
    }
    // Content-Length 列表语义（模块注记判据面）。
    let mut cl_items: Vec<String> = Vec::new();
    for (name, value) in &headers {
        if name.eq_ignore_ascii_case("content-length") {
            for item in value.split(',') {
                cl_items.push(item.trim().to_string());
            }
        }
    }
    let mut corrupt = false;
    if !cl_items.is_empty() {
        let first = cl_items[0].clone();
        // 空值单头 = 头缺席（语料 "Content-Length: " → 全量体；多值含空项仍
        // conflict——"30\r\n\t"/"30,"/",30" 全 network error 判据面）。
        if !(cl_items.len() == 1 && first.is_empty()) && cl_items.iter().any(|i| i.is_empty() || *i != first) {
            return Err("h1: conflicting Content-Length list".into());
        }
        // 全等且全数字（1..=18 位防溢出）→ 截体/缺体标记；非数字 → 忽略头全量体。
        if first.len() <= 18 && !first.is_empty() && first.bytes().all(|b| b.is_ascii_digit()) {
            let cl: usize = first.parse().unwrap_or(0);
            if cl > body.len() {
                // partial body + 消费拒绝（x-zero-body-error-after 既有标记头——
                // shim _takeHeaderValue 剥离 + _zwConsumeBodyBytes 拒 TypeError，
                // fetch 本体照常 resolve；too-long.window.js 断言面）。
                corrupt = true;
            } else {
                body = &body[..cl];
            }
        }
    }
    let mut out_headers = headers;
    if corrupt {
        out_headers.push(("x-zero-body-error-after".into(), "0".into()));
    }
    Ok(zero_engine::fetch_bridge::FetchResponse {
        status,
        status_text: reason.to_string(),
        headers: out_headers,
        body: String::from_utf8_lossy(body).into_owned(),
        body_bytes: Some(body.to_vec()),
    })
}

fn trim_cr(line: &[u8]) -> &[u8] {
    if line.last() == Some(&b'\r') {
        &line[..line.len() - 1]
    } else {
        line
    }
}

fn trim_ows(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|&b| b != b' ' && b != b'\t')
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|&b| b != b' ' && b != b'\t')
        .map(|p| p + 1)
        .unwrap_or(start);
    &bytes[start..end]
}

/// `fetch/h1-parsing/resources/message.py` 臂——`?message=<urlenc 裸响应字节>` 原样
/// 回读（上游 `response.writer.write(request.GET.first(b"message"))` 1:1）。
pub(crate) fn route_h1_message_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    _req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let Some(message) = wpt_query_value(query, "message") else {
        return Some(Err("h1: message.py missing message param".into()));
    };
    Some(parse_raw_h1_response(message.into_bytes().as_slice()))
}

/// `fetch/h1-parsing/resources/status-code.py` 臂——`?input=<urlenc 状态行尾段>`
/// 拼裸响应（上游 `"HTTP/1.1 " + input + "\nheader-parsing: is sad\n"` 1:1，LF 终止
/// 自洽形态）。
pub(crate) fn route_h1_status_code_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    _req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let Some(input) = wpt_query_value(query, "input") else {
        return Some(Err("h1: status-code.py missing input param".into()));
    };
    let raw = format!("HTTP/1.1 {}\nheader-parsing: is sad\n", input);
    Some(parse_raw_h1_response(raw.into_bytes().as_slice()))
}

/// `fetch/content-length/resources/content-length.py` 臂——`?length=<urlenc CL 头行>`
/// 拼裸响应 + 42 字节体（语料判据：CL 全等数字 → 截体；体短 → 消费拒绝；非数字 →
/// 全量 42；冲突/空项 → network error）。体长 42 = 语料全表基（output 42 全量面 /
/// output 30 截体面）。
pub(crate) fn route_content_length_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    _req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let Some(length) = wpt_query_value(query, "length") else {
        return Some(Err("content-length.py missing length param".into()));
    };
    let raw = format!("HTTP/1.1 200 OK\r\n{}\r\n\r\n{}", length, "a".repeat(42));
    Some(parse_raw_h1_response(raw.into_bytes().as_slice()))
}

/// `fetch/content-type/resources/content-type.py` 臂——`?value=<ct>`（重复取全）
/// 逐头 append（separate 形）或 `?single_header&` 时 `,` 联合单头（combined 形，
/// 上游 `b",".join` 1:1）；恒发 `X-Content-Type-Options: nosniff`（上游头序 1:1，
/// script.window.js 期望表全案经 fetch spec determine-nosniff MIME 门裁决）；
/// `?content=<urlenc js>` 作 UTF-8 体（语料 windows-1252 断言面 = 体字节恒 UTF-8、
/// charset 仅管解码——上游 content.encode('utf-8') 直写同形）。
pub(crate) fn route_content_type_py(
    ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let values: Vec<String> = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .filter(|(k, _)| *k == "value")
        .map(|(_, v)| percent_encoding::percent_decode_str(v).decode_utf8_lossy().to_string())
        .collect();
    let single = wpt_query_value(query, "single_header").is_some();
    let mut headers: Vec<(String, String)> = vec![("X-Content-Type-Options".into(), "nosniff".into())];
    if single {
        headers.push(("Content-Type".into(), values.join(",")));
    } else {
        for value in &values {
            headers.push(("Content-Type".into(), value.clone()));
        }
    }
    let content = wpt_query_value(query, "content").unwrap_or_default();
    let mut resp = zero_engine::fetch_bridge::FetchResponse {
        status: 200,
        status_text: wpt_status_text(200).to_string(),
        headers,
        body: content.clone(),
        body_bytes: Some(content.into_bytes()),
    };
    wpt_add_fetch_metadata(&mut resp.headers, req, 200);
    let _ = ctx;
    Some(Ok(resp))
}

/// `fetch/origin/resources/redirect-and-stash.py` 臂——非 dump：stash 逐请求 append
/// 请求 Origin 头（缺省 "no Origin header"）；`?location=` → 308 重定向（`&dummyJS`
/// 复拼——上游 1:1）；否则 CT text/html + ACAO `*` + postMessage('loaded') 页
///（form-POST 导航判据）/dummyJS JS 体。dump：stash take 清空 + JSON 数组体
///（缺记录 json.dumps(None) = "null"——上游 1:1）。stash 复用 metadata 案级仓
///（uuid 键无碰撞，语义见 MetadataStash 构建点）。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/fetch/origin/resources/redirect-and-stash.py
pub(crate) fn route_origin_redirect_and_stash_py(
    ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let Some(key) = wpt_query_value(query, "stash").filter(|k| !k.is_empty()) else {
        return Some(Err("redirect-and-stash.py missing stash param".into()));
    };
    let origin = req
        .headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("origin"))
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| "no Origin header".to_string());
    let mut stash = match ctx.metadata_stash.lock() {
        Ok(s) => s,
        Err(_) => return Some(Err("redirect-and-stash.py stash poisoned".into())),
    };
    // 上游 stash.take + append + put（dump 分支 take 后不回填 = 消费语义）。
    let mut origin_list: Vec<String> = stash
        .remove(&key)
        .and_then(|json| serde_json::from_str::<Vec<String>>(&json).ok())
        .unwrap_or_default();
    if wpt_query_value(query, "dump").is_some() {
        let body = serde_json::to_string(&origin_list).unwrap_or_else(|_| "[]".into());
        drop(stash);
        let mut headers: Vec<(String, String)> = vec![
            ("Content-Type".into(), "application/json".into()),
            ("Access-Control-Allow-Origin".into(), "*".into()),
        ];
        wpt_add_fetch_metadata(&mut headers, req, 200);
        return Some(Ok(zero_engine::fetch_bridge::FetchResponse {
            status: 200,
            status_text: wpt_status_text(200).to_string(),
            headers,
            body: body.clone(),
            body_bytes: Some(body.into_bytes()),
        }));
    }
    origin_list.push(origin);
    let _ = stash.insert(key, serde_json::to_string(&origin_list).unwrap_or_else(|_| "[]".into()));
    drop(stash);
    if let Some(location) = wpt_query_value(query, "location") {
        let mut location = location;
        if wpt_query_value(query, "dummyJS").is_some() {
            location += "&dummyJS";
        }
        let mut headers: Vec<(String, String)> = vec![("Location".into(), location)];
        wpt_add_fetch_metadata(&mut headers, req, 308);
        return Some(Ok(zero_engine::fetch_bridge::FetchResponse {
            status: 308,
            status_text: wpt_status_text(308).to_string(),
            headers,
            body: String::new(),
            body_bytes: Some(Vec::new()),
        }));
    }
    let mut headers: Vec<(String, String)> = vec![
        ("Content-Type".into(), "text/html".into()),
        ("Access-Control-Allow-Origin".into(), "*".into()),
    ];
    let body = if wpt_query_value(query, "dummyJS").is_some() {
        "console.log('dummy JS')".to_string()
    } else {
        "<meta charset=utf-8>\n<body><script>parent.postMessage('loaded','*')</script></body>".to_string()
    };
    wpt_add_fetch_metadata(&mut headers, req, 200);
    Some(Ok(zero_engine::fetch_bridge::FetchResponse {
        status: 200,
        status_text: wpt_status_text(200).to_string(),
        headers,
        body: body.clone(),
        body_bytes: Some(body.into_bytes()),
    }))
}

/// `fetch/origin/resources/referrer-policy.py` 臂——`?referrerPolicy=<label>` 响应头
/// + postMessage('action') 页（导航判据：提交表单宿主信号——上游 1:1）。
///
/// https://github.com/web-platform-tests/wpt/blob/315976933870/fetch/origin/resources/referrer-policy.py
pub(crate) fn route_origin_referrer_policy_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut headers: Vec<(String, String)> = Vec::new();
    if let Some(policy) = wpt_query_value(query, "referrerPolicy") {
        headers.push(("Referrer-Policy".into(), policy));
    }
    headers.push(("Content-Type".into(), "text/html".into()));
    let body = "<meta charset=utf-8>\n<body><script>parent.postMessage('action','*')</script></body>".to_string();
    wpt_add_fetch_metadata(&mut headers, req, 200);
    Some(Ok(zero_engine::fetch_bridge::FetchResponse {
        status: 200,
        status_text: wpt_status_text(200).to_string(),
        headers,
        body: body.clone(),
        body_bytes: Some(body.into_bytes()),
    }))
}

/// `referrer-policy/generic/resources/referrer.py` 臂——Referer 头 HTML 回显 +
/// postMessage 回 parent（上游 1:1）。sandboxed-iframe main-resource 导航消费
/// 面与 `common/security-features/subresource/referrer.py`（script src 消费
/// `window.referrer` JS 形，security_features.rs basename 臂）同名异形双端点
/// （document.py 分流先例）；须入册分发——语料树同名静态文件不摘，registry
/// 缺臂时导航请求落 static 读库交付 python 源码（帧文档 xml 化判谳见
/// zz-k134-probe7 dbg）。
///
/// https://github.com/web-platform-tests/wpt/blob/315976933870/referrer-policy/generic/resources/referrer.py
pub(crate) fn route_referrer_generic_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let referer = req
        .headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("referer"))
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    let mut headers: Vec<(String, String)> = vec![
        ("Access-Control-Allow-Origin".into(), "*".into()),
        ("Content-Type".into(), "text/html".into()),
        ("Cache-Control".into(), "no-cache; must-revalidate".into()),
    ];
    let body = format!(
        "\n    <p id=referrer>{referer}</p>\n    <script>\n      const referrer_text = referrer.textContent;\n      window.parent.postMessage(referrer_text, \"*\");\n    </script>\n    "
    );
    wpt_add_fetch_metadata(&mut headers, req, 200);
    Some(Ok(zero_engine::fetch_bridge::FetchResponse {
        status: 200,
        status_text: wpt_status_text(200).to_string(),
        headers,
        body: body.clone(),
        body_bytes: Some(body.into_bytes()),
    }))
}

/// `referrer-policy/generic/resources/refresh-policy.py` 臂——refresh-* 判据
/// 载体（上游 1:1）：GET `url` 在场 → `Refresh: 0; url=<url>` 响应头 +
/// `<!doctype html>Refreshing to <url>` 体；缺席 → "Not refreshing" 体（不发
/// Refresh）。GET `policy` → `Referrer-Policy: <policy>` 头恒发（上游 append
/// 无条件，空值亦发）。消费面＝shim 刀k138 帧响应头 Refresh 槽
///（`_zwFrameRefreshRaw` → `doc._zwRefreshHdr` → finish 尾声明式刷新调度）与
/// 刀k135 Face B 政策链 `_zwRPHttpRaw` 链节。缺臂时 static 读库交付 python
/// 源码（referrer.py 同判）。
///
/// https://github.com/web-platform-tests/wpt/blob/315976933870/referrer-policy/generic/resources/refresh-policy.py
pub(crate) fn route_refresh_policy_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let url = wpt_query_value(query, "url").unwrap_or_default();
    let policy = wpt_query_value(query, "policy").unwrap_or_default();
    let mut headers: Vec<(String, String)> = vec![("Content-Type".into(), "text/html".into())];
    if !url.is_empty() {
        headers.push(("Refresh".into(), format!("0; url={url}")));
    }
    headers.push(("Referrer-Policy".into(), policy));
    let body = if url.is_empty() {
        "<!doctype html>Not refreshing".to_string()
    } else {
        format!("<!doctype html>Refreshing to {url}")
    };
    wpt_add_fetch_metadata(&mut headers, req, 200);
    Some(Ok(zero_engine::fetch_bridge::FetchResponse {
        status: 200,
        status_text: wpt_status_text(200).to_string(),
        headers,
        body: body.clone(),
        body_bytes: Some(body.into_bytes()),
    }))
}

/// `fetch/h1-parsing/resources/script-with-0x00-in-header.py` 臂——响应头 `Custom:\0`
///（spec 头值 NUL → network error；script 通道 onerror 判据）+ text/javascript 体
///（上游 1:1——若 NUL 门缺席脚本将执行、onload 反证失败面）。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/fetch/h1-parsing/resources/script-with-0x00-in-header.py
pub(crate) fn route_h1_script_nul_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    _req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    Some(Ok(zero_engine::fetch_bridge::FetchResponse {
        status: 200,
        status_text: wpt_status_text(200).to_string(),
        headers: vec![
            ("Content-Type".into(), "text/javascript".into()),
            ("Custom".into(), "\0".into()),
        ],
        body: "var thisIsJavaScript = 0".to_string(),
        body_bytes: Some(b"var thisIsJavaScript = 0".to_vec()),
    }))
}

/// `fetch/h1-parsing/resources/document-with-0x00-in-header.py` 臂——同 NUL 头 +
/// text/html 体（frame 导航 network error 判据：frameLoaded 不置位——上游 1:1）。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/fetch/h1-parsing/resources/document-with-0x00-in-header.py
pub(crate) fn route_h1_document_nul_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    _req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    Some(Ok(zero_engine::fetch_bridge::FetchResponse {
        status: 200,
        status_text: wpt_status_text(200).to_string(),
        headers: vec![
            ("Content-Type".into(), "text/html".into()),
            ("Custom".into(), "\0".into()),
        ],
        body: "<!doctype html><script>top.frameLoaded=true</script><b>This is a document.</b>".to_string(),
        body_bytes: Some(b"<!doctype html><script>top.frameLoaded=true</script><b>This is a document.</b>".to_vec()),
    }))
}

/// `fetch/content-encoding/gzip/resources/bad-gzip-body.py` 臂——CE gzip 头 + 病体
///（上游 `headers = [(b"Content-Encoding", b"gzip")]; return headers, b"not actually
/// gzip"` 1:1）。dispatch 收口解码失败 → 保原体 + `x-zero-body-error-after` 消费
/// 拒绝标记（bad-gzip 判据：fetch resolve + 消费族拒 TypeError）。
pub(crate) fn route_bad_gzip_body_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    _req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    Some(Ok(zero_engine::fetch_bridge::FetchResponse {
        status: 200,
        status_text: wpt_status_text(200).to_string(),
        headers: vec![("Content-Encoding".into(), "gzip".into())],
        body: "not actually gzip".to_string(),
        body_bytes: Some(b"not actually gzip".to_vec()),
    }))
}

/// `fetch/content-encoding/br/resources/bad-br-body.py` 臂——同上 br 形（盘上
/// 113 字节源 1:1）。
pub(crate) fn route_bad_br_body_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    _req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    Some(Ok(zero_engine::fetch_bridge::FetchResponse {
        status: 200,
        status_text: wpt_status_text(200).to_string(),
        headers: vec![("Content-Encoding".into(), "br".into())],
        body: "not actually br".to_string(),
        body_bytes: Some(b"not actually br".to_vec()),
    }))
}
