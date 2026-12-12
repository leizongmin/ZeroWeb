//! fetch/range/resources/ 端点族——wptfyi-network DC-2 fetch/api 余量分片二刀
//! （刀range-shard，runner-confined 形）。上游 1:1 语义移植（wptserve handler
//! 不在语料——按语料内上游脚本逐条仿真，wpt pin 315976933870）。
//!
//! 活引用集（刀面分片记账）：`long-wav.py`（general.any.js 三 promise 测试 +
//! general.window.js audio 面）、`stash-take.py`（同页回读键）、
//! `partial-script.py`（general.window.js `<script>` 206 脚本面）、
//! `video-with-range.py`（non-matching-range-response.html `<video>` 面——
//! 引擎视频播放缺席，端点仍在以保语料传输语义）、`video-with-aged-proxy-cache
//! .py`（cache-revalidate 页 http-cache 再验证面）。`partial-text.py` 仅 SW 页
//!（sw.https.window.js）消费——navigator.serviceWorker 通用源筛排除，不移植
//!（记账）。
//!
//! 五臂共享案级 `range_stash`（uuid 键 → 值；take/put = remove/insert——上游
//! wptserve server.stash `/fetch/range/` path 域语义 1:1。per-case 构建、案内
//! 键自清、跨案零泄漏，同 metadata_stash 先例）。
//!
//! 上游节流差异（FIXME）：long-wav.py 尾段 `time.sleep(0.5)` 分块节流移除——
//! runner 一次性组装全 body（响应通道无流式写回语义； progressive 面 audio
//! progress 消费本属引擎媒体缺席诚实红，不受影响）。wptserve set_error 错误体
//! 形制未仿真（412 臂回固定文本——sw-416 页被源筛排除，fetch 侧仅断言状态）。
//!
//! 上游脚本参考（语料内，wpt pin 315976933870）：
//!   fetch/range/resources/long-wav.py / stash-take.py / partial-script.py /
//!   video-with-range.py / video-with-aged-proxy-cache.py

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::*;

/// 案级 range stash（long-wav.py 记录 / stash-take.py 取走共享——上游
/// wptserve server.stash 同一 server 级 stash 同形，键为 uuid 无碰撞）。
/// per-case 构建、案内键自清、跨案零泄漏，语义注记见构建点。
pub(crate) type RangeStash = Arc<Mutex<HashMap<String, String>>>;

/// 请求头查值（大小写不敏感首现值；缺省空串——上游 `request.headers.get(b'X',
/// b'')` 同形）。
fn range_header_value(req: &zero_engine::fetch_bridge::FetchRequest, name: &str) -> String {
    req.headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

/// 响应构造（fetchsec_response 同形——X-Zero-* 元头 + body_bytes 原始字节；
/// 本模块自有副本——跨族帮手模块私有，不外引）。
fn range_response(
    req: &zero_engine::fetch_bridge::FetchRequest,
    status: u16,
    mut headers: Vec<(String, String)>,
    body: Vec<u8>,
) -> zero_engine::fetch_bridge::FetchResponse {
    wpt_add_fetch_metadata(&mut headers, req, status);
    zero_engine::fetch_bridge::FetchResponse {
        status,
        status_text: wpt_status_text(status).to_string(),
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
        body_bytes: Some(body),
    }
}

/// 上游 wptserve 异常回应（handler 内 Python 异常 → 500——`int('')` ValueError
/// 等防御面；safelist 化 suffix 腿在预检层已被 404 拦截，套件内不可达）。
fn range_error_500(req: &zero_engine::fetch_bridge::FetchRequest) -> zero_engine::fetch_bridge::FetchResponse {
    range_response(req, 500, vec![("Content-Type".into(), "text/plain".into())], Vec::new())
}

/// 上游 `re.search(r'^bytes=(\d*)-(\d*)$', isomorphic_decode(range_header))`
/// 等价——`bytes=` 前缀后恰为 digits* `-` digits*（两组均可空；多 '-' 或非
/// digit 不匹配）。返回两原始数字串组。
fn range_match_bytes(value: &str) -> Option<(&str, &str)> {
    let rest = value.strip_prefix("bytes=")?;
    let (start, end) = rest.split_once('-')?;
    if !start.bytes().all(|b| b.is_ascii_digit()) || !end.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((start, end))
}

/// 上游 `int(group or 0)`——空串回落 0；其余十进制解析（前导零合法；61 位溢出
/// 上限档在套件外，落 500 防御面）。
fn range_parse_u64(raw: &str) -> Option<u64> {
    if raw.is_empty() {
        return Some(0);
    }
    raw.parse::<u64>().ok()
}

/// u64 → i64 收敛（start 可超 i64 上限的溢出面钳制——arithmetic 防御，套件内
/// 不可达）。
fn range_clamp_i64(value: u64) -> i64 {
    value.min(i64::MAX as u64) as i64
}

/// 上游 create_wav_header(8000, 8, 1, 300)——44 字节 PCM WAV 头（RIFF 尺寸域
/// u32 LE；上游 struct.pack 1:1）。
fn range_wav_header() -> Vec<u8> {
    let sample_rate: u32 = 8000;
    let bit_depth: u16 = 8;
    let channels: u16 = 1;
    let duration: u32 = 300;
    let bytes_per_sample = bit_depth / 8;
    let block_align = bytes_per_sample * channels;
    let byte_rate = sample_rate * u32::from(block_align);
    let sub_chunk_2_size = duration * byte_rate;
    let mut data = Vec::with_capacity(44);
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(36u32 + sub_chunk_2_size).to_le_bytes());
    data.extend_from_slice(b"WAVE");
    data.extend_from_slice(b"fmt ");
    data.extend_from_slice(&16u32.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&channels.to_le_bytes());
    data.extend_from_slice(&sample_rate.to_le_bytes());
    data.extend_from_slice(&byte_rate.to_le_bytes());
    data.extend_from_slice(&block_align.to_le_bytes());
    data.extend_from_slice(&bit_depth.to_le_bytes());
    data.extend_from_slice(b"data");
    data.extend_from_slice(&sub_chunk_2_size.to_le_bytes());
    data
}

/// long-wav 请求臂主体（OPTIONS 拒绝 + GET 全量/206 切片）——handler 尾段
/// 共用。
fn route_range_long_wav_serve(
    ctx: &PyEndpointCtx,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> zero_engine::fetch_bridge::FetchResponse {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let total_length: i64 = 2_400_000;
    let range_header = range_header_value(req, "Range");
    let range_match = (!range_header.is_empty())
        .then(|| range_match_bytes(&range_header))
        .flatten();

    // 上游 stash 记录段（take 清旧值 + put 记录——server.stash 语义；记录值
    // stash-take.py 回读面）。
    let stash_put = |key: &str, value: &str| {
        if let Ok(mut stash) = ctx.range_stash.lock() {
            stash.remove(key);
            stash.insert(key.to_string(), value.to_string());
        }
    };
    let range_received_key = wpt_query_value(query, "range-received-key").unwrap_or_default();
    if !range_received_key.is_empty() && !range_header.is_empty() {
        stash_put(&range_received_key, "range-header-received");
    }
    let accept_encoding_key = wpt_query_value(query, "accept-encoding-key").unwrap_or_default();
    if !accept_encoding_key.is_empty() {
        let ae = range_header_value(req, "Accept-Encoding");
        stash_put(&accept_encoding_key, &ae);
    }

    let mut headers: Vec<(String, String)> = vec![
        ("Content-Type".into(), "audio/wav".into()),
        ("Accept-Ranges".into(), "bytes".into()),
        ("Cache-Control".into(), "no-cache".into()),
        // 上游 headers.set(b'Origin' 缺省 b'')——无 Origin 时空值头 1:1。
        ("Access-Control-Allow-Origin".into(), range_header_value(req, "Origin")),
    ];
    // bytes_remaining_to_send 可为负（start 超总长——上游负 CL 头直发同形）。
    let mut bytes_remaining: i64 = total_length;
    let mut initial_write: Vec<u8> = Vec::new();
    let wav_header = range_wav_header();
    if let Some((start_raw, end_raw)) = range_match {
        let Some(start) = range_parse_u64(start_raw).map(range_clamp_i64) else {
            return range_error_500(req);
        };
        // 上游 `end = int(end) if end else 0`——空串组回落 0（`bytes=S-` 开区间）。
        let end = if end_raw.is_empty() {
            0
        } else {
            let Some(end) = range_parse_u64(end_raw).map(range_clamp_i64) else {
                return range_error_500(req);
            };
            end
        };
        bytes_remaining = if end != 0 {
            (end + 1) - start
        } else {
            total_length - start
        };
        headers.push((
            "Content-Range".into(),
            format!(
                "bytes {}-{}/{}",
                start,
                if end != 0 { end } else { total_length - 1 },
                total_length
            ),
        ));
        if let Some(tail) = wav_header.get(start as usize..) {
            initial_write = tail.to_vec();
            if bytes_remaining < initial_write.len() as i64 {
                // Python 切片 [0:n] 负 n 语义（len+n 下界钳零）——负剩余档防御。
                let take = if bytes_remaining < 0 {
                    initial_write.len() as i64 + bytes_remaining
                } else {
                    bytes_remaining
                };
                initial_write.truncate(usize::try_from(take.max(0)).unwrap_or(0));
            }
        }
    } else {
        initial_write = wav_header;
    }
    headers.push(("Content-Length".into(), format!("{}", bytes_remaining)));
    let mut body = initial_write;
    let tail = bytes_remaining - body.len() as i64;
    if tail > 0 {
        body.resize(body.len() + tail as usize, 0);
    }
    range_response(req, if range_match.is_some() { 206 } else { 200 }, headers, body)
}

/// `fetch/range/resources/long-wav.py` 臂——30 分钟静音 WAV 生成器（总长
/// 2,400,000 字节 = 8000Hz×8bit×1ch×300s÷8）。OPTIONS → 404 "Preflight not
/// accepted"（CORS 预检拒绝面——非 safe Range 腿预检判据流）。GET：恒发
/// audio/wav + Accept-Ranges bytes + Cache-Control no-cache + ACAO 回显请求
/// Origin；`range-received-key` 参数在 Range 在场时 take+put 记录；
/// `accept-encoding-key` 参数恒 take+put Accept-Encoding 头值（AE identity
/// 断言面）。Range 匹配 → 206 + Content-Range + 截断体（WAV 头 44 字节区间
/// 截取 + 零填充；上游分块节流移除见模块头 FIXME）。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/fetch/range/resources/long-wav.py
pub(crate) fn route_range_long_wav(
    ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    if req.method == "OPTIONS" {
        return Some(Ok(range_response(
            req,
            404,
            vec![("Content-Type".into(), "text/plain".into())],
            b"Preflight not accepted".to_vec(),
        )));
    }
    Some(Ok(route_range_long_wav_serve(ctx, path_part, req)))
}

/// `fetch/range/resources/stash-take.py` 臂——`@json_handler` + `stash.take
/// (key, '/fetch/range/')`（取走清空；缺录 None → JSON null）。缺 `key` 参数
/// 上游 GET.first KeyError → 500 防御面。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/fetch/range/resources/stash-take.py
pub(crate) fn route_range_stash_take(
    ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let Some(key) = wpt_query_value(query, "key") else {
        return Some(Ok(range_error_500(req)));
    };
    let value = ctx.range_stash.lock().ok().and_then(|mut stash| stash.remove(&key));
    let body = match value {
        Some(v) => serde_json::Value::String(v).to_string(),
        None => "null".to_string(),
    };
    Some(Ok(range_response(
        req,
        200,
        vec![("Content-Type".into(), "application/json".into())],
        body.into_bytes(),
    )))
}

/// 1×1 红 PNG（67 字节——上游 partial-script.py png_data 转义序列 1:1）。
const RANGE_PNG_1X1_RED: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x00, 0x03, 0x00, 0x01, 0x00, 0x18, 0xDD, 0x8D,
    0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// `fetch/range/resources/partial-script.py` 臂——partial 响应承载合法 JS/PNG
/// 体。`require-range` 参数无 Range 头 → 412（上游 set_error 错误体形制未仿真，
/// 见模块头 FIXME）；`range-not-satisfiable` → 416 + Content-Range
/// `bytes */(offset+len)`；否则 206 + `bytes P-(P+L-1)/(P+L)`（P =
/// `pretend-offset`，L = 体长）。`type=image/png` → PNG 体，否则 JS 体——
/// general.window.js `<script src>` 206 脚本面（loadScript onload →
/// scriptExecuted）。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/fetch/range/resources/partial-script.py
pub(crate) fn route_range_partial_script(
    _ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let require_range = wpt_query_value(query, "require-range").unwrap_or_default();
    let range_not_satisfiable = wpt_query_value(query, "range-not-satisfiable").unwrap_or_default();
    let content_type = wpt_query_value(query, "type").unwrap_or_else(|| "text/plain".to_string());
    let range_header = range_header_value(req, "Range");

    if !require_range.is_empty() && range_header.is_empty() {
        return Some(Ok(range_response(
            req,
            412,
            vec![("Content-Type".into(), "text/plain".into())],
            b"Range header required".to_vec(),
        )));
    }
    let to_send: Vec<u8> = if content_type == "image/png" {
        RANGE_PNG_1X1_RED.to_vec()
    } else {
        b"self.scriptExecuted = true;".to_vec()
    };
    let length = to_send.len() as i64;
    let pretend_offset: i64 = wpt_query_value(query, "pretend-offset")
        .unwrap_or_else(|| "0".to_string())
        .parse()
        .unwrap_or(0);
    let mut headers: Vec<(String, String)> = vec![
        ("Content-Type".into(), content_type),
        ("Accept-Ranges".into(), "bytes".into()),
        ("Cache-Control".into(), "no-cache".into()),
        ("Content-Length".into(), format!("{}", length)),
    ];
    if !range_not_satisfiable.is_empty() {
        headers.push(("Content-Range".into(), format!("bytes */{}", pretend_offset + length)));
        return Some(Ok(range_response(req, 416, headers, to_send)));
    }
    headers.push((
        "Content-Range".into(),
        format!(
            "bytes {}-{}/{}",
            pretend_offset,
            pretend_offset + length - 1,
            pretend_offset + length
        ),
    ));
    Some(Ok(range_response(req, 206, headers, to_send)))
}

/// 媒体文件字节（`<doc_root>/media/sine440.mp3`——video 两端点共用；缺文件 /
/// 越界读 → None 500 防御面——上游 open/getsize 异常同形）。
fn range_media_bytes(root: &std::path::Path) -> Option<Vec<u8>> {
    std::fs::read(root.join("media").join("sine440.mp3")).ok()
}

/// `fetch/range/resources/video-with-range.py` 臂——sine440.mp3 全量/206 切片，
/// 加 `rewrites` JSON 区间改写（测试按请求区间改响应区间/状态——上游 rewrite
/// 循环 1:1：request 二元组匹配（'*' 通配）后 response/status 覆写）。上游
/// `read(end)` seek-后计数读语义 1:1（体 = [start, start+min(end, total−start))；
/// CL 头恒 end−start——溢出档头体不一致为上游原样）。
///
/// https://github.com/web-platform-tests/wpt/blob/315976933870/fetch/range/resources/video-with-range.py
pub(crate) fn route_range_video_with_range(
    ctx: &PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let Some(media) = range_media_bytes(&ctx.root) else {
        return Some(Ok(range_error_500(req)));
    };
    let total_size = media.len() as i64;
    let Ok(rewrites) = serde_json::from_str::<serde_json::Value>(
        &wpt_query_value(query, "rewrites").unwrap_or_else(|| "[]".to_string()),
    ) else {
        return Some(Ok(range_error_500(req)));
    };
    let range_header = range_header_value(req, "Range");
    let groups = (!range_header.is_empty())
        .then(|| range_match_bytes(&range_header))
        .flatten();
    // start/end 为原始数字串组（None = 无 Range/不匹配——上游 None 组同形）。
    let mut start: Option<String> = groups.map(|(s, _)| s.to_string());
    let mut end: Option<String> = groups.map(|(_, e)| e.to_string());
    let mut status: i64 = if range_header.is_empty() { 200 } else { 206 };
    if let serde_json::Value::Array(items) = rewrites {
        for rewrite in items {
            let Some(obj) = rewrite.as_object() else { continue };
            let (Some(req_start), Some(req_end)) = (
                obj.get("request").and_then(|v| v.get(0)).and_then(|v| v.as_str()),
                obj.get("request").and_then(|v| v.get(1)).and_then(|v| v.as_str()),
            ) else {
                continue;
            };
            if start.as_deref() != Some(req_start) && req_start != "*" {
                continue;
            }
            if end.as_deref() != Some(req_end) && req_end != "*" {
                continue;
            }
            if let Some(resp) = obj.get("response") {
                start = resp.get(0).map(range_json_to_string);
                end = resp.get(1).map(range_json_to_string);
            }
            if let Some(v) = obj.get("status").and_then(range_json_int) {
                status = v;
            }
        }
    }
    let Some(start) = range_parse_u64(&start.unwrap_or_default()).map(range_clamp_i64) else {
        return Some(Ok(range_error_500(req)));
    };
    let Some(end) = range_parse_u64(&end.unwrap_or_default()).map(range_clamp_i64) else {
        return Some(Ok(range_error_500(req)));
    };
    let mut headers: Vec<(String, String)> = Vec::new();
    if status == 206 {
        headers.push((
            "Content-Range".into(),
            format!("bytes {}-{}/{}", start, end - 1, total_size),
        ));
        headers.push(("Accept-Ranges".into(), "bytes".into()));
    }
    headers.push(("Content-Type".into(), "audio/mp3".into()));
    headers.push(("Content-Length".into(), format!("{}", end - start)));
    headers.push(("Cache-Control".into(), "no-cache".into()));
    // 上游 seek(start) + read(end)——体 = [start, start+min(end, total−start))。
    let begin = (start as usize).min(media.len());
    let finish = start.saturating_add(end).clamp(0, total_size) as usize;
    let body = if begin < finish {
        media[begin..finish.max(begin)].to_vec()
    } else {
        Vec::new()
    };
    Some(Ok(range_response(req, status as u16, headers, body)))
}

/// rewrites JSON 值 → Python int 同形字符串（数字/数字串；`int(start or 0)`
/// 后续解析共用 range_parse_u64）。
fn range_json_to_string(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// rewrites status 值 → i64（数字或数字串；上游 `status = rewrite['status']`
/// 直赋——非数值不可达）。
fn range_json_int(value: &serde_json::Value) -> Option<i64> {
    match value {
        serde_json::Value::Number(n) => n.as_i64(),
        serde_json::Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

/// `fetch/range/resources/video-with-aged-proxy-cache.py` 臂——sine440.mp3
/// 全量 200（Age 86400 + Expires/Last-Modified + ETag `"sine440-v1"` 老化代理
/// 缓存仿真）+ If-Modified-Since/If-None-Match → 304 空体 + Range → 206。
/// 上游 Content-Range 用原始 end（非 end−1——上游原样）；体 = end+1 钳总长后
/// read(end−start)（`bytes S-E` 闭区间 E 含入体）。
/// https://github.com/web-platform-tests/wpt/blob/315976933870/fetch/range/resources/video-with-aged-proxy-cache.py
pub(crate) fn route_range_video_aged_proxy(
    ctx: &PyEndpointCtx,
    _clean: &str,
    _path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let Some(media) = range_media_bytes(&ctx.root) else {
        return Some(Ok(range_error_500(req)));
    };
    let total_size = media.len() as i64;
    let if_modified_since = range_header_value(req, "If-Modified-Since");
    let if_none_match = range_header_value(req, "If-None-Match");
    let range_header = range_header_value(req, "Range");
    let range_match = (!range_header.is_empty())
        .then(|| range_match_bytes(&range_header))
        .flatten();

    let (status, start, mut end) = if let Some((start_raw, end_raw)) = range_match {
        let Some(start) = range_parse_u64(start_raw).map(range_clamp_i64) else {
            return Some(Ok(range_error_500(req)));
        };
        let Some(end) = range_parse_u64(end_raw).map(range_clamp_i64) else {
            return Some(Ok(range_error_500(req)));
        };
        (206, start, end)
    } else if !if_modified_since.is_empty() || !if_none_match.is_empty() {
        (304, 0, 0)
    } else {
        (200, 0, total_size)
    };
    let mut headers: Vec<(String, String)> = Vec::new();
    let body: Vec<u8> = if status == 200 {
        headers.push(("Age".into(), "86400".into()));
        headers.push(("Expires".into(), "Wed, 21 Oct 2015 07:28:00 GMT".into()));
        headers.push(("Last-Modified".into(), "Wed, 21 Oct 2015 07:28:00 GMT".into()));
        headers.push(("ETag".into(), "\"sine440-v1\"".into()));
        media
    } else if status == 206 {
        // Content-Range 用原始 end（上游原样）；体按 end+1 钳总长截取。
        headers.push((
            "Content-Range".into(),
            format!("bytes {}-{}/{}", start, end, total_size),
        ));
        headers.push(("Accept-Ranges".into(), "bytes".into()));
        headers.push(("ETag".into(), "\"sine440-v1\"".into()));
        end = (end + 1).clamp(0, total_size);
        let begin = (start as usize).min(media.len());
        let finish = (end as usize).max(begin).min(media.len());
        media[begin..finish].to_vec()
    } else {
        Vec::new()
    };
    headers.push(("Content-Length".into(), format!("{}", end - start)));
    headers.push(("Content-Type".into(), "audio/mp3".into()));
    Some(Ok(range_response(req, status as u16, headers, body)))
}
