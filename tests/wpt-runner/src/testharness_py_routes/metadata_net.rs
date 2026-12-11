//! fetch/metadata/resources/ 端点族——wptfyi-network DC-2 fetch/api 余量分片首刀
//! （刀fetch-metadata，runner-confined 形）。上游 1:1 语义移植（wptserve handler
//! 不在语料——按语料内上游脚本逐条仿真）。
//!
//! 活引用集（刀面分片记账）：`record-headers.py`（generated/ 元素族 + fetch 页经
//! helper.sub.js makeRequestURL/retrieve 全量走）、`echo-as-json.py`（fetch/
//! fetch-preflight/trailing-dot 三 .any.js）、`record-header.py`（style.https.sub
//! .html 经 helper.js validate_expectations——slice 1 唯一消费页；键前缀响应形
//! style/track/script/text/worker/worklet/serviceworker/xslt/embed/object 文本体
//! 全数移植，image/redirect/audio/video/font/sharedworker 二进制媒体体不供给——
//! 元素臂未入 slice 1 运行面，FIXME 随元素臂回撤补媒体文件）。三臂共享案级
//! `metadata_stash`（uuid 键 → 记录 JSON；put 首写胜出——上游 stash.put 对已存
//! 键抛 KeyError 保首记录，retrieve/take 取走清空语义 1:1；键内部化为原始
//! query 值——上游 md5(query[key]) 哈希是 wptserve server.stash 全局键域防撞
//! 形态，runner 案级 stash 案内唯一无碰撞）。handler per-case 构建同
//! beacon_stash 先例，案内键自清、跨案零泄漏。
//!
//! 暂缓臂（活引用面与引擎面缺口同域，随排除面回撤补）：`redirect-stashed.py`
//!（redirect/ 目录 + window-open 编排）、`header-link.py`（Link 响应头预载面）、
//! `post-to-owner.py`（unload beacon 跨窗面）、`echo-as-script.py`（script-json
//! module 面）。
//!
//! 上游脚本参考（语料内，wpt pin 315976933870）：
//!   fetch/metadata/resources/record-headers.py / record-header.py /
//!   echo-as-json.py / helper.js / helper.sub.js

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::*;

/// 案级 metadata stash（uuid 键 → 记录头 JSON；record-headers.py 与 record-header
/// .py 两臂共享——上游 wptserve server.stash 同一 server 级 stash 同形，键为
/// uuid 无碰撞）。per-case 构建、案内键自清、跨案零泄漏，语义注记见构建点。
pub(crate) type MetadataStash = Arc<Mutex<HashMap<String, String>>>;

/// 头名查值（大小写不敏感首现值；缺省空串——record-header.py 四字段 JSON 的
/// 缺省面）。上游 `request.headers.get(name, b"")` / isomorphic_decode 同形。
fn metadata_header_value(req: &zero_engine::fetch_bridge::FetchRequest, name: &str) -> String {
    req.headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

/// 请求头 dict → JSON 体（`{"name": ["v1", "v2"], ...}`——上游 json.dumps
/// (bytes_to_strings(request.headers)) 的 name → [values] 数组形；generated
/// https 页 `assert_array_equals(headers[...], [...])` 断言前提）。serde_json
/// 组装（头值含引号/反斜杠时合法转义——上游 json.dumps 同语义；键序无断言面）。
fn metadata_headers_json(req: &zero_engine::fetch_bridge::FetchRequest) -> String {
    let mut dict: Vec<(String, Vec<String>)> = Vec::new();
    for (name, value) in &req.headers {
        let key = name.to_ascii_lowercase();
        if let Some(entry) = dict.iter_mut().find(|(n, _)| *n == key) {
            entry.1.push(value.clone());
        } else {
            dict.push((key, vec![value.clone()]));
        }
    }
    let mut object = serde_json::Map::new();
    for (name, values) in dict {
        object.insert(
            name,
            serde_json::Value::Array(values.into_iter().map(serde_json::Value::String).collect()),
        );
    }
    serde_json::Value::Object(object).to_string()
}

/// 响应构造（cookies_json_response 同形——X-Zero-* 元头 + status_text 对齐；
/// 本模块自有副本——cookies_net 帮手为模块私有，跨族不引）。
fn metadata_json_response(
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

/// 记录/回读臂回应基底——ACAO `*` + no-store 族（上游两 record 端点 record 分支
/// 同款响应头；`mime` 参数覆盖 Content-Type、`body` 参数作体——record-headers.py
/// 尾段 1:1）。
fn metadata_record_response(
    req: &zero_engine::fetch_bridge::FetchRequest,
    query: &str,
    body: &str,
) -> zero_engine::fetch_bridge::FetchResponse {
    let mut headers: Vec<(String, String)> = vec![
        ("Access-Control-Allow-Origin".into(), "*".into()),
        ("Cache-Control".into(), "no-cache, no-store, must-revalidate".into()),
        ("Pragma".into(), "no-cache".into()),
        ("Expires".into(), "0".into()),
    ];
    if let Some(mime) = wpt_query_value(query, "mime") {
        headers.push(("Content-Type".into(), mime));
    }
    metadata_json_response(req, 200, headers, body)
}

/// `fetch/metadata/resources/record-headers.py` 臂——generated/ 元素族端点
///（helper.sub.js makeRequestURL `/fetch/metadata/resources/record-headers.py
/// ?key=<uuid>` 记录、`?retrieve&key=<uuid>` 回读）。记录分支 stash 首写胜出 +
/// 全请求头 dict JSON；retrieve 分支 take 取走清空（上游 stash.take 1:1），缺
/// 记录返 204 空头空体（上游 `(204, [], b'')`——helper retrieve 200 门抛错面），
/// 命中返 200 空头 + 记录体（上游 `(200, [], recorded_headers)` 同形）。
/// `requireOPTIONS` 参数 + 非 OPTIONS 方法 → 空回应（上游 CORS preflight 误记
/// 录防门 1:1）。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/fetch/metadata/resources/record-headers.py
pub(crate) fn route_metadata_record_headers_py(
    ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    // 上游 `if b'requireOPTIONS' in request.GET and request.method != b'OPTIONS':
    // return`——裸 return 空回应（无 CORS 头，200 空体）。
    if wpt_query_value(query, "requireOPTIONS").is_some() && req.method != "OPTIONS" {
        return Some(Ok(zero_engine::fetch_bridge::FetchResponse {
            status: 200,
            status_text: wpt_status_text(200).to_string(),
            headers: Vec::new(),
            body: String::new(),
            body_bytes: Some(Vec::new()),
        }));
    }
    let Some(key) = wpt_query_value(query, "key").filter(|k| !k.is_empty()) else {
        return Some(Ok(metadata_record_response(req, query, "")));
    };
    let mut stash = match ctx.metadata_stash.lock() {
        Ok(s) => s,
        Err(_) => return Some(Ok(metadata_record_response(req, query, ""))),
    };
    if wpt_query_value(query, "retrieve").is_some() {
        return Some(Ok(match stash.remove(&key) {
            Some(recorded) => {
                let mut headers: Vec<(String, String)> = Vec::new();
                wpt_add_fetch_metadata(&mut headers, req, 200);
                zero_engine::fetch_bridge::FetchResponse {
                    status: 200,
                    status_text: wpt_status_text(200).to_string(),
                    headers,
                    body: recorded,
                    body_bytes: None,
                }
            }
            None => zero_engine::fetch_bridge::FetchResponse {
                status: 204,
                status_text: wpt_status_text(204).to_string(),
                headers: Vec::new(),
                body: String::new(),
                body_bytes: Some(Vec::new()),
            },
        }));
    }
    let json = metadata_headers_json(req);
    stash.entry(key).or_insert(json);
    drop(stash);
    // 上游 record 分支尾 `return request.GET.first(b"body", b"")`——响应体 = body
    // 查询参数（缺省空）。元素臂 script 页借 mime+body 参数把记录端点当脚本
    // 载荷源（空体脚本 onload 面）——此前恒空体已合空 body 缺省，带参页依赖
    // 本读取。
    let body_param = wpt_query_value(query, "body").unwrap_or_default();
    Some(Ok(metadata_record_response(req, query, &body_param)))
}

/// `fetch/metadata/resources/record-header.py` 臂——顶层页端点（style.https.sub
/// .html `?file=<key>` 记录 + helper.js validate_expectations
/// `?retrieve=true&file=<key>` 回读）。记录分支只存 sec-fetch-{dest,mode,site,
/// user} 四头 JSON（缺省空串）首写胜出；响应按键前缀形塑（上游键前缀表——
/// style→text/css "div { }"、track→"WEBVTT"、script/worker/worklet/
/// serviceworker→JS、embed/object→"<html>EMBED!</html>"、text→空体 text/plain、
/// xslt→XSLT 文本）。retrieve 缺记录回 `"No header has been recorded"` 文本
///（helper assert_not_equals 断言面 1:1）。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/fetch/metadata/resources/record-header.py
pub(crate) fn route_metadata_record_header_py(
    ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let Some(key) = wpt_query_value(query, "file").filter(|k| !k.is_empty()) else {
        return Some(Ok(metadata_record_response(req, query, "")));
    };
    let mut stash = match ctx.metadata_stash.lock() {
        Ok(s) => s,
        Err(_) => return Some(Ok(metadata_record_response(req, query, ""))),
    };
    if wpt_query_value(query, "retrieve").is_some() {
        // 上游裸 write_status(200) + body（无 CORS 头；Connection: close 由
        // runner 通道自理）——命中回记录、缺录回固定文本。
        let body = stash
            .remove(&key)
            .unwrap_or_else(|| "No header has been recorded".to_string());
        let mut headers: Vec<(String, String)> = Vec::new();
        wpt_add_fetch_metadata(&mut headers, req, 200);
        return Some(Ok(zero_engine::fetch_bridge::FetchResponse {
            status: 200,
            status_text: wpt_status_text(200).to_string(),
            headers,
            body,
            body_bytes: None,
        }));
    }
    let json = format!(
        "{{\"dest\": \"{}\", \"mode\": \"{}\", \"site\": \"{}\", \"user\": \"{}\"}}",
        metadata_header_value(req, "sec-fetch-dest"),
        metadata_header_value(req, "sec-fetch-mode"),
        metadata_header_value(req, "sec-fetch-site"),
        metadata_header_value(req, "sec-fetch-user"),
    );
    stash.entry(key.clone()).or_insert(json);
    // 键前缀响应形塑（上游 record 分支尾段——CT + 体按键前缀；style 系 slice 1
    // 唯一活引用面，其余文本前缀随元素臂回撤启用）。
    let mut headers: Vec<(String, String)> = Vec::new();
    let body: &str = if key.starts_with("style") {
        headers.push(("Content-Type".into(), "text/css".into()));
        "div { }"
    } else if key.starts_with("track") {
        "WEBVTT"
    } else if key.starts_with("script") || key.starts_with("worker") || key.starts_with("serviceworker") {
        headers.push(("Content-Type".into(), "application/javascript".into()));
        if key.starts_with("worker") {
            "self.postMessage('loaded');"
        } else {
            "void 0;"
        }
    } else if key.starts_with("worklet") {
        headers.push(("Content-Type".into(), "application/javascript".into()));
        ""
    } else if key.starts_with("embed") || key.starts_with("object") {
        headers.push(("Content-Type".into(), "text/html".into()));
        "<html>EMBED!</html>"
    } else if key.starts_with("text") {
        headers.push(("Content-Type".into(), "text/plain".into()));
        ""
    } else if key.starts_with("xslt") {
        headers.push(("Content-Type".into(), "text/xsl".into()));
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xsl:stylesheet xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\" version=\"1.0\">\n  <xsl:template match=\"@*|node()\">\n    <xsl:copy>\n      <xsl:apply-templates select=\"@*|node()\"/>\n    </xsl:copy>\n  </xsl:template>\n</xsl:stylesheet>"
    } else {
        // FIXME: image/redirect/audio/video/font/sharedworker 前缀——媒体文件体
        //（media/1x1-green.png 等）不供给，仅记录语义保持；元素臂回撤时补。
        ""
    };
    drop(stash);
    Some(Ok(metadata_record_response(req, query, body)))
}

/// `fetch/metadata/resources/echo-as-json.py` 臂——fetch .any.js 族端点（响应体
/// 即 sec-fetch 四头 JSON，无需 stash）。OPTIONS 预检臂：`sec-fetch-mode` 非
/// `cors` → 403 "Failed"（上游 1:1）；cors → ACAM/ACAH `*`。非 OPTIONS 臂 ACAO
/// 反射请求 Origin（无 Origin 不发——上游条件性 ACAO 同形）。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/fetch/metadata/resources/echo-as-json.py
pub(crate) fn route_metadata_echo_as_json_py(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let header_of = |name: &str| -> Option<String> {
        req.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    };
    let mut headers: Vec<(String, String)> = vec![
        ("Content-Type".into(), "application/json".into()),
        ("Access-Control-Allow-Credentials".into(), "true".into()),
    ];
    if let Some(o) = header_of("origin") {
        headers.push(("Access-Control-Allow-Origin".into(), o));
    }
    if req.method == "OPTIONS" {
        if header_of("sec-fetch-mode").as_deref() != Some("cors") {
            return Some(Ok(zero_engine::fetch_bridge::FetchResponse {
                status: 403,
                status_text: wpt_status_text(403).to_string(),
                headers,
                body: "Failed".to_string(),
                body_bytes: Some(b"Failed".to_vec()),
            }));
        }
        headers.push(("Access-Control-Allow-Methods".into(), "*".into()));
        headers.push(("Access-Control-Allow-Headers".into(), "*".into()));
        return Some(Ok(metadata_json_response(req, 200, headers, "")));
    }
    let body = format!(
        "{{\"dest\": \"{}\", \"mode\": \"{}\", \"site\": \"{}\", \"user\": \"{}\"}}",
        metadata_header_value(req, "sec-fetch-dest"),
        metadata_header_value(req, "sec-fetch-mode"),
        metadata_header_value(req, "sec-fetch-site"),
        metadata_header_value(req, "sec-fetch-user"),
    );
    Some(Ok(metadata_json_response(req, 200, headers, &body)))
}
