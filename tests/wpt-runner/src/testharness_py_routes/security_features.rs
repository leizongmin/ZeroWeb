//! gen 生成簇端点族——`common/security-features/subresource/*.py` 14 端点（上游
//! pin `315976933` `subresource.py` `respond()` 1:1 移植，wptfyi-network goal
//! DC-2 分片一）。三段式预处理全端点共用：①`?redirection=` 服务端 301（剥
//! redirection 参数防环）；②`?action=` stash 动作（put/purge/check-scheme/take，
//! path 恒 `/mixed-content` 命名空间；take 回 `allowed`/`blocked`/`upgraded` 判据
//! JSON）；③payload（按端点类型模板/头回显，恒 ACAC `*` + no-store 族缓存头）。
//! 单进程语义等价：stash = 进程内 key→value map（案级构建、案内键自清）——
//! 「服务端是否观察到请求」由 fetch 桥是否 dispatch 到该路由承载，客户端
//! （CSP/mixed-content 拒绝）不产生 dispatch → take 判 blocked。
//! 协议蓝图逐字节解码见 goal evidence 档「gen 协议解码」节。

use super::*;

/// gen 端点族案级 stash——`(path, key)` → stash 值（上游 wptserve server.stash
/// 的 (path,key) 双键命名空间；gen 页 announce/purge/take 恒 `path=/mixed-content`，
/// image/font/svg/stylesheet 的 `?id=` 报告面以端点自身路径为命名空间）。
/// per-case 构建、案内键自清、跨案零泄漏（PyEndpointCtx/ScriptRouteCtx 两通道
/// 同一 Arc——script.py purge 在 script fetcher 臂发生，announce/take 在 fetch
/// 桥臂发生）。
pub(crate) type SecurityFeaturesStash = std::sync::Arc<std::sync::Mutex<HashMap<String, String>>>;

/// stash 双键命名空间键（`\u{1f}` 分隔——fetch.rs redirect.py stash 键同款惯例，
/// path/key 均不含该控制符）。
fn stash_key(path: &str, key: &str) -> String {
    format!("{path}\u{1f}{key}")
}

fn stash_take(stash: &SecurityFeaturesStash, path: &str, key: &str) -> Option<String> {
    stash.lock().ok().and_then(|mut s| s.remove(&stash_key(path, key)))
}

fn stash_put(stash: &SecurityFeaturesStash, path: &str, key: &str, value: &str) {
    if let Ok(mut s) = stash.lock() {
        s.insert(stash_key(path, key), value.to_string());
    }
}

/// `create_url` 移植（上游 `subresource.py`）——按 redirection 模式求重定向目标：
/// - `keep-scheme`：同 URL 仅剥 redirection 参数；
/// - `swap-scheme`：scheme 翻转（上游字面：https→http、其余→https）且端口恒取
///   https 口（8444，`{{ports[https][0]}}` 替换值同源）；
/// - `downgrade`：https→http / wss→ws（上游 ValueError 面——http/ws 请求非法），
///   端口恒取原 scheme 测试口（http://host:8444 形——UIR 升级判据：
///   升级后恰落 https://host:8444）；wss 口取 ws fixture 端口；
/// - `keep-origin`：netloc 不变（同 keep-scheme 净效果）；
/// - `swap-origin`：netloc `www1.` 前缀互换。
/// query 按原样保留、仅剥 `redirection`（或 `query_parameter_to_remove`）参数——
/// 上游 parse_qsl+urlencode 往返对 gen 语料的简单 token 参数等价（不重编码）。
fn secfeat_redirect_target(req_url: &str, redirection: &str, remove_param: &str) -> Result<String, String> {
    let (base, query) = req_url.split_once('?').unwrap_or((req_url, ""));
    let (scheme, after_scheme) = base
        .split_once("://")
        .ok_or_else(|| format!("invalid endpoint url: {req_url}"))?;
    let (netloc, path) = after_scheme.split_once('/').unwrap_or((after_scheme, ""));
    let stripped_query: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let name = pair.split('=').next().unwrap_or(pair);
            name != remove_param && !pair.is_empty()
        })
        .collect();
    let rebuild = |scheme: &str, netloc: &str| -> String {
        let mut url = format!("{scheme}://{netloc}/{path}");
        if !stripped_query.is_empty() {
            url.push('?');
            url.push_str(&stripped_query.join("&"));
        }
        url
    };
    match redirection {
        "keep-scheme" | "keep-origin" => Ok(rebuild(scheme, netloc)),
        "swap-scheme" => {
            let host = netloc.split(':').next().unwrap_or(netloc);
            // 上游恒取 https 口（"Always use the HTTPS port to allow testing
            // upgrades correctly"）。
            let flipped = if scheme == "https" { "http" } else { "https" };
            Ok(rebuild(flipped, &format!("{host}:8444")))
        }
        "downgrade" => {
            let host = netloc.split(':').next().unwrap_or(netloc);
            match scheme {
                // 端口取原 scheme 测试口：https→8444（升 http://host:8444，UIR
                // 升级后恰回 https://host:8444）；wss→ws fixture 口。
                "https" => Ok(rebuild("http", &format!("{host}:8444"))),
                "wss" => {
                    let port = crate::ws_fixture::fixture_wss_port();
                    Ok(rebuild("ws", &format!("{host}:{port}")))
                }
                other => Err(format!("Downgrade redirection: Invalid scheme '{other}'")),
            }
        }
        "swap-origin" => {
            const PREFIX: &str = "www1.";
            let swapped = if let Some(rest) = netloc.strip_prefix(PREFIX) {
                rest.to_string()
            } else {
                format!("{PREFIX}{netloc}")
            };
            Ok(rebuild(scheme, &swapped))
        }
        other => Err(format!("Invalid redirection type '{other}'")),
    }
}

/// 请求头 JSON 回显（上游 `respond()` server_data：dict name→标量或列表，
/// `json.dumps(indent=4)`）——compact 序列化（indent 为版式差异；消费侧
/// referrer/mixed gen 均 JSON.parse 后按键读取，无文本断言面）。
fn headers_json(req: &zero_engine::fetch_bridge::FetchRequest) -> String {
    let mut map = serde_json::Map::new();
    for (name, value) in &req.headers {
        match map.entry(name.clone()) {
            serde_json::map::Entry::Occupied(mut occupied) => {
                // 上游 len(val)>1 → 数组（同名头列表语义）。
                let current = occupied.get_mut();
                if !current.is_array() {
                    let previous = current.take();
                    *current = serde_json::Value::Array(vec![previous]);
                }
                if let serde_json::Value::Array(array) = current {
                    array.push(serde_json::Value::String(value.clone()));
                }
            }
            serde_json::map::Entry::Vacant(vacant) => {
                vacant.insert(serde_json::Value::String(value.clone()));
            }
        }
    }
    serde_json::Value::Object(map).to_string()
}

/// take 判据 JSON——value `None`（purge 已清 = 请求到达）/`"upgraded"`/guid
/// （testUrl 未到达 = blocked）三分支（上游 `preprocess_stash_action` take 臂）。
fn take_json(value: Option<String>) -> String {
    let status = match value.as_deref() {
        Some("upgraded") => "upgraded",
        None => "allowed",
        Some(_) => "blocked",
    };
    let result = value
        .map(|v| serde_json::Value::String(v))
        .unwrap_or(serde_json::Value::Null);
    format!("{{\"status\": \"{}\", \"result\": {}}}", status, result)
}

fn respond_payload(
    req: &zero_engine::fetch_bridge::FetchRequest,
    content_type: &str,
    cache_control: &str,
    body: Vec<u8>,
    additional_headers: Vec<(String, String)>,
) -> Result<zero_engine::fetch_bridge::FetchResponse, String> {
    let mut headers: Vec<(String, String)> = vec![
        ("access-control-allow-origin".into(), "*".into()),
        ("content-type".into(), content_type.into()),
        ("cache-control".into(), cache_control.into()),
    ];
    headers.extend(additional_headers);
    wpt_add_fetch_metadata(&mut headers, req, 200);
    let body_text = String::from_utf8_lossy(&body).into_owned();
    Ok(zero_engine::fetch_bridge::FetchResponse {
        status: 200,
        status_text: wpt_status_text(200).to_string(),
        headers,
        body: body_text,
        body_bytes: Some(body),
    })
}

/// stash action JSON 响应（上游 put/take 臂：200 + `text/javascript` +
/// `no-cache; must-revalidate`）。
fn stash_response(
    req: &zero_engine::fetch_bridge::FetchRequest,
    body: String,
) -> Result<zero_engine::fetch_bridge::FetchResponse, String> {
    respond_payload(
        req,
        "text/javascript",
        "no-cache; must-revalidate",
        body.into_bytes(),
        Vec::new(),
    )
}

/// 端点模板读取（上游 `get_template`：subresource/template/ 下按 basename）。
fn read_template(root: &std::path::Path, basename: &str) -> Result<String, String> {
    let path = root
        .join("common/security-features/subresource/template")
        .join(basename);
    std::fs::read_to_string(&path).map_err(|e| format!("template read failed: {} ({e})", path.display()))
}

/// `encode_string_as_bmp_image` 移植——字符串 UTF-8 字节 → 1 byte = 3 像素
/// （每比特 ×255 展开 RGB 三元组，末比特补 0）→ 正方形 BMP（黑底，行序自底
/// 向上 + 4 字节行对齐填充）。断言消费面不读像素（判据走 stash），保真移植
/// 为后续图像解码面留通道。
fn encode_string_as_bmp_image(data: &str) -> Vec<u8> {
    let int_to_bytes = |number: usize| -> [u8; 4] {
        [
            (number & 0xFF) as u8,
            ((number >> 8) & 0xFF) as u8,
            ((number >> 16) & 0xFF) as u8,
            ((number >> 24) & 0xFF) as u8,
        ]
    };
    let mut color_data: Vec<[u8; 3]> = Vec::new();
    for byte in data.as_bytes() {
        // 上游 '{0:08b}' 逐比特展开 ×255 → 每字节 3 像素（末位补 0 通道）。
        let bits = [
            (byte >> 7) & 1,
            (byte >> 6) & 1,
            (byte >> 5) & 1,
            (byte >> 4) & 1,
            (byte >> 3) & 1,
            (byte >> 2) & 1,
            (byte >> 1) & 1,
            byte & 1,
        ];
        color_data.push([bits[0] * 255, bits[1] * 255, bits[2] * 255]);
        color_data.push([bits[3] * 255, bits[4] * 255, bits[5] * 255]);
        color_data.push([bits[6] * 255, bits[7] * 255, 0]);
    }
    // OPTIMIZATION: 上游 Image 预分配 3*w*h 全零矩形再 putdata 稀疏写——直接按
    // 行序展开同一布局，像素结果逐字节相同。
    let num_pixels = color_data.len();
    let size = (num_pixels as f64).sqrt().ceil() as usize;
    let (width, height) = (size.max(1), size.max(1));
    let mut img = vec![0u8; 3 * width * height];
    for (i, pixel) in color_data.iter().enumerate() {
        img[i * 3..i * 3 + 3].copy_from_slice(&pixel.iter().rev().copied().collect::<Vec<u8>>());
    }
    let filesize = 54 + 3 * width * height;
    let mut out = Vec::with_capacity(filesize);
    // 14 字节文件头 + 40 字节信息头（上游字面）。
    out.extend_from_slice(&[b'B', b'M']);
    out.extend_from_slice(&int_to_bytes(filesize));
    out.extend_from_slice(&[0, 0, 0, 0, 54, 0, 0, 0]);
    out.extend_from_slice(&int_to_bytes(40));
    out.extend_from_slice(&int_to_bytes(width));
    out.extend_from_slice(&int_to_bytes(height));
    out.extend_from_slice(&[1, 0, 24]);
    out.extend_from_slice(&[0u8; 25]);
    let pad = (4 - (width * 3) % 4) % 4;
    for row in (0..height).rev() {
        let offset = row * width * 3;
        out.extend_from_slice(&img[offset..offset + width * 3]);
        out.extend(std::iter::repeat_n(0u8, pad));
    }
    out
}

/// font.py 内嵌 ttf 载荷（上游 base64 常量逐字）。
const FONT_TTF_BASE64: &str = "AAEAAAANAIAAAwBQRkZUTU6u6MkAAAXcAAAAHE9TLzJWYWQKAAABWAAAAFZjbWFw\
AA8D7wAAAcAAAAFCY3Z0IAAhAnkAAAMEAAAABGdhc3D//wADAAAF1AAAAAhnbHlm\
CC6aTwAAAxQAAACMaGVhZO8ooBcAAADcAAAANmhoZWEIkAV9AAABFAAAACRobXR4\
EZQAhQAAAbAAAAAQbG9jYQBwAFQAAAMIAAAACm1heHAASQA9AAABOAAAACBuYW1l\
ehAVOgAAA6AAAAIHcG9zdP+uADUAAAWoAAAAKgABAAAAAQAAMhPyuV8PPPUACwPo\
AAAAAMU4Lm0AAAAAxTgubQAh/5wFeAK8AAAACAACAAAAAAAAAAEAAAK8/5wAWgXc\
AAAAAAV4AAEAAAAAAAAAAAAAAAAAAAAEAAEAAAAEAAwAAwAAAAAAAgAAAAEAAQAA\
AEAALgAAAAAAAQXcAfQABQAAAooCvAAAAIwCigK8AAAB4AAxAQIAAAIABgkAAAAA\
AAAAAAABAAAAAAAAAAAAAAAAUGZFZABAAEEAQQMg/zgAWgK8AGQAAAABAAAAAAAA\
BdwAIQAAAAAF3AAABdwAZAAAAAMAAAADAAAAHAABAAAAAAA8AAMAAQAAABwABAAg\
AAAABAAEAAEAAABB//8AAABB////wgABAAAAAAAAAQYAAAEAAAAAAAAAAQIAAAAC\
AAAAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\
AAAAAwAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\
AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\
AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\
AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\
AAAAAAAhAnkAAAAqACoAKgBGAAAAAgAhAAABKgKaAAMABwAusQEALzyyBwQA7TKx\
BgXcPLIDAgDtMgCxAwAvPLIFBADtMrIHBgH8PLIBAgDtMjMRIREnMxEjIQEJ6MfH\
Apr9ZiECWAAAAwBk/5wFeAK8AAMABwALAAABNSEVATUhFQE1IRUB9AH0/UQDhPu0\
BRQB9MjI/tTIyP7UyMgAAAAAAA4ArgABAAAAAAAAACYATgABAAAAAAABAAUAgQAB\
AAAAAAACAAYAlQABAAAAAAADACEA4AABAAAAAAAEAAUBDgABAAAAAAAFABABNgAB\
AAAAAAAGAAUBUwADAAEECQAAAEwAAAADAAEECQABAAoAdQADAAEECQACAAwAhwAD\
AAEECQADAEIAnAADAAEECQAEAAoBAgADAAEECQAFACABFAADAAEECQAGAAoBRwBD\
AG8AcAB5AHIAaQBnAGgAdAAgACgAYwApACAAMgAwADAAOAAgAE0AbwB6AGkAbABs\
AGEAIABDAG8AcgBwAG8AcgBhAHQAaQBvAG4AAENvcHlyaWdodCAoYykgMjAwOCBN\
b3ppbGxhIENvcnBvcmF0aW9uAABNAGEAcgBrAEEAAE1hcmtBAABNAGUAZABpAHUA\
bQAATWVkaXVtAABGAG8AbgB0AEYAbwByAGcAZQAgADIALgAwACAAOgAgAE0AYQBy\
AGsAQQAgADoAIAA1AC0AMQAxAC0AMgAwADAAOAAARm9udEZvcmdlIDIuMCA6IE1h\
cmtBIDogNS0xMS0yMDA4AABNAGEAcgBrAEEAAE1hcmtBAABWAGUAcgBzAGkAbwBu\
ACAAMAAwADEALgAwADAAMAAgAABWZXJzaW9uIDAwMS4wMDAgAABNAGEAcgBrAEEA\
AE1hcmtBAAAAAgAAAAAAAP+DADIAAAABAAAAAAAAAAAAAAAAAAAAAAAEAAAAAQAC\
ACQAAAAAAAH//wACAAAAAQAAAADEPovuAAAAAMU4Lm0AAAAAxTgubQ==";

/// static-import.py `contentSecurityPolicy` 参数 → CSP 头值映射（上游
/// `get_csp_value` 逐字）。
fn get_csp_value(value: &str) -> Result<String, String> {
    match value {
        "script-src-wildcard" => Ok("script-src * 'unsafe-inline'".into()),
        "script-src-self" => Ok("script-src 'self' 'unsafe-inline'".into()),
        "script-src-none" => Ok("script-src 'none'".into()),
        "worker-src-wildcard" => Ok("worker-src *".into()),
        "worker-src-self" => Ok("worker-src 'self'".into()),
        "worker-src-none" => Ok("worker-src 'none'".into()),
        other => Err(format!("Invalid delivery_value: {other}")),
    }
}

/// 14 端点路由臂——注册表行 [`route_security_features`] 的共享体：redirection
/// 预处理 → stash action 预处理 → payload 三段式（上游 `respond()` 臂序）。
fn respond(
    ctx: &PyEndpointCtx,
    clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Result<zero_engine::fetch_bridge::FetchResponse, String> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let request_scheme = req.url.split("://").next().unwrap_or("http").to_string();

    // ① redirection 预处理（no-redirect/缺席直落 payload；未知值上游
    // ValueError → 500 面，以 Err 交付网络错误语义）。
    if let Some(redirection) = wpt_query_value(query, "redirection") {
        if redirection != "no-redirect" {
            let target = secfeat_redirect_target(&req.url, &redirection, "redirection")?;
            let mut headers: Vec<(String, String)> = vec![
                ("access-control-allow-origin".into(), "*".into()),
                ("location".into(), target),
            ];
            wpt_add_fetch_metadata(&mut headers, req, 301);
            return Ok(zero_engine::fetch_bridge::FetchResponse {
                status: 301,
                status_text: wpt_status_text(301).to_string(),
                headers,
                body: String::new(),
                body_bytes: Some(Vec::new()),
            });
        }
    }

    // ② stash action 预处理（put/purge/check-scheme/take；path 缺席 = 请求
    // 路径本身——image/font/svg/stylesheet 的 `?id=` 报告面命名空间）。
    if let Some(action) = wpt_query_value(query, "action") {
        let key =
            wpt_query_value(query, "key").ok_or_else(|| format!("security-features action missing key: {clean}"))?;
        let path = wpt_query_value(query, "path").unwrap_or_else(|| format!("/{clean}"));
        match action.as_str() {
            "put" => {
                let value = wpt_query_value(query, "value").unwrap_or_default();
                stash_take(&ctx.secfeat_stash, &path, &key);
                stash_put(&ctx.secfeat_stash, &path, &key, &value);
                return stash_response(req, format!("{{\"status\": \"success\", \"result\": \"{key}\"}}"));
            }
            "purge" => {
                stash_take(&ctx.secfeat_stash, &path, &key);
                // 取走后落穿 payload（= 真实子资源请求到达并服役）。
            }
            "check-scheme" => {
                if request_scheme == "https" || request_scheme == "wss" {
                    stash_take(&ctx.secfeat_stash, &path, &key);
                    stash_put(&ctx.secfeat_stash, &path, &key, "upgraded");
                }
                // 落穿 payload。
            }
            "take" => {
                let value = stash_take(&ctx.secfeat_stash, &path, &key);
                return stash_response(req, take_json(value));
            }
            // 未知 action 落穿 payload（上游 return False 臂序）。
            _ => {}
        }
    }

    // ③ payload（按端点类型；恒 ACAC `*` + 各自缓存头）。
    let headers = headers_json(req);
    let file = clean.rsplit('/').next().unwrap_or(clean);
    match file {
        // xhr.py：JSON 头回显（application/json + no-store）。
        "xhr.py" => respond_payload(
            req,
            "application/json",
            "no-store",
            format!("{{\"headers\": {headers}}}").into_bytes(),
            Vec::new(),
        ),
        "script.py" | "worker.py" | "shared-worker.py" => {
            let template = match file {
                "script.py" => "script.js.template",
                "worker.py" => "worker.js.template",
                _ => "shared-worker.js.template",
            };
            let body = read_template(&ctx.root, template)?.replace("%(headers)s", &headers);
            respond_payload(
                req,
                "application/javascript",
                "no-cache; must-revalidate",
                body.into_bytes(),
                Vec::new(),
            )
        }
        "document.py" => {
            let body = read_template(&ctx.root, "document.html.template")?.replace("%(headers)s", &headers);
            respond_payload(
                req,
                "text/html",
                "no-cache; must-revalidate",
                body.into_bytes(),
                Vec::new(),
            )
        }
        "empty.py" => respond_payload(req, "text/plain", "no-cache; must-revalidate", Vec::new(), Vec::new()),
        "static-import.py" => {
            let import_url = wpt_query_value(query, "import_url").unwrap_or_default();
            let body = read_template(&ctx.root, "static-import.js.template")?.replace("%(import_url)s", &import_url);
            let mut additional = Vec::new();
            if let Some(csp) = wpt_query_value(query, "contentSecurityPolicy") {
                additional.push(("Content-Security-Policy".into(), get_csp_value(&csp)?));
            }
            respond_payload(
                req,
                "application/javascript",
                "no-cache; must-revalidate",
                body.into_bytes(),
                additional,
            )
        }
        "image.py" => {
            let data = format!("{{\"headers\": {headers}}}");
            let report = wpt_query_value(query, "report-headers").is_some();
            if report {
                let id = wpt_query_value(query, "id").unwrap_or_default();
                let value = stash_take(&ctx.secfeat_stash, &format!("/{clean}"), &id);
                return respond_payload(
                    req,
                    "application/json",
                    "no-cache; must-revalidate",
                    value.unwrap_or_else(|| "null".into()).into_bytes(),
                    Vec::new(),
                );
            }
            if let Some(id) = wpt_query_value(query, "id") {
                stash_put(&ctx.secfeat_stash, &format!("/{clean}"), &id, &data);
            }
            respond_payload(
                req,
                "image/bmp",
                "no-cache; must-revalidate",
                encode_string_as_bmp_image(&data),
                Vec::new(),
            )
        }
        "font.py" => {
            let data = format!("{{\"headers\": {headers}}}");
            let report = wpt_query_value(query, "report-headers").is_some();
            if report {
                let id = wpt_query_value(query, "id").unwrap_or_default();
                let value = stash_take(&ctx.secfeat_stash, &format!("/{clean}"), &id);
                return respond_payload(
                    req,
                    "application/json",
                    "no-cache; must-revalidate",
                    value.unwrap_or_else(|| "null".into()).into_bytes(),
                    Vec::new(),
                );
            }
            if let Some(id) = wpt_query_value(query, "id") {
                stash_put(&ctx.secfeat_stash, &format!("/{clean}"), &id, &data);
            }
            use base64::Engine as _;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(FONT_TTF_BASE64)
                .map_err(|e| format!("font payload decode failed: {e}"))?;
            respond_payload(
                req,
                "application/x-font-truetype",
                "no-cache; must-revalidate",
                bytes,
                Vec::new(),
            )
        }
        "stylesheet.py" => {
            let data = format!("{{\"headers\": {headers}}}");
            let report = wpt_query_value(query, "report-headers").is_some();
            let mut additional = vec![("Referrer-Policy".into(), "unsafe-url".into())];
            if let Some(rp) = wpt_query_value(query, "referrer-policy") {
                additional[0].1 = rp;
            }
            if report {
                let id = wpt_query_value(query, "id").unwrap_or_default();
                let value = stash_take(&ctx.secfeat_stash, &format!("/{clean}"), &id);
                return respond_payload(
                    req,
                    "application/json",
                    "no-cache; must-revalidate",
                    value.unwrap_or_else(|| "null".into()).into_bytes(),
                    additional,
                );
            }
            let id = wpt_query_value(query, "id").unwrap_or_default();
            if !id.is_empty() {
                stash_put(&ctx.secfeat_stash, &format!("/{clean}"), &id, &data);
            }
            let body = if wpt_query_value(query, "import-rule").is_some() {
                // @import 臂：swap-origin 目标（剥 import-rule 参数）。
                let target = secfeat_redirect_target(&req.url, "swap-origin", "import-rule")?;
                format!("@import url('{target}');")
            } else {
                let kind = wpt_query_value(query, "type").unwrap_or_else(|| "image".into());
                match kind.as_str() {
                    "image" => read_template(&ctx.root, "image.css.template")?.replace("%(id)s", &id),
                    "font" => read_template(&ctx.root, "font.css.template")?.replace("%(id)s", &id),
                    "svg" => {
                        let property = wpt_query_value(query, "property").unwrap_or_default();
                        read_template(&ctx.root, "svg.css.template")?
                            .replace("%(id)s", &id)
                            .replace("%(property)s", &property)
                    }
                    "stylesheet-only" => String::new(),
                    other => return Err(format!("security-features stylesheet type: {other}")),
                }
            };
            respond_payload(
                req,
                "text/css",
                "no-cache; must-revalidate",
                body.into_bytes(),
                additional,
            )
        }
        "svg.py" => {
            let data = format!("{{\"headers\": {headers}}}");
            let report = wpt_query_value(query, "report-headers").is_some();
            if report {
                let id = wpt_query_value(query, "id").unwrap_or_default();
                let value = stash_take(&ctx.secfeat_stash, &format!("/{clean}"), &id);
                return respond_payload(
                    req,
                    "application/json",
                    "no-cache; must-revalidate",
                    value.unwrap_or_else(|| "null".into()).into_bytes(),
                    Vec::new(),
                );
            }
            let id = wpt_query_value(query, "id").unwrap_or_default();
            if !id.is_empty() {
                stash_take(&ctx.secfeat_stash, &format!("/{clean}"), &id);
                stash_put(&ctx.secfeat_stash, &format!("/{clean}"), &id, &data);
            }
            let body = if wpt_query_value(query, "embedded-svg").is_some() {
                let property = wpt_query_value(query, "property").unwrap_or_default();
                read_template(&ctx.root, "svg.embedded.template")?
                    .replace("%(id)s", &id)
                    .replace("%(property)s", &property)
            } else {
                "<svg xmlns='http://www.w3.org/2000/svg'></svg>".to_string()
            };
            respond_payload(
                req,
                "image/svg+xml",
                "no-cache; must-revalidate",
                body.into_bytes(),
                Vec::new(),
            )
        }
        // audio/video：语料媒体文件字节直供（上游 doc_root 相对路径同构）；
        // 裁剪树未含媒体文件时按文件缺失交付网络错误（media gen 导入批补语料）。
        "audio.py" => {
            // FIXME(wptfyi-network DC-2 media 批)：webaudio sin_440Hz wav 落盘后
            // 与上游逐字节对齐；当前裁剪树不含该文件。
            let bytes = std::fs::read(ctx.root.join("webaudio/resources/sin_440Hz_-6dBFS_1s.wav"))
                .map_err(|e| format!("audio payload unavailable: {e}"))?;
            respond_payload(req, "audio/wav", "no-cache; must-revalidate", bytes, Vec::new())
        }
        "video.py" => {
            // FIXME(wptfyi-network DC-2 media 批)：media/movie_5.webm 同上。
            let bytes = std::fs::read(ctx.root.join("media/movie_5.webm"))
                .map_err(|e| format!("video payload unavailable: {e}"))?;
            respond_payload(req, "video/webm", "no-cache; must-revalidate", bytes, Vec::new())
        }
        // referrer.py 非 respond() 形端点（上游字面：无 stash/redirection，
        // Referer 头 JS 赋值回体）。
        "referrer.py" => {
            let referer = req
                .headers
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case("referer"))
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            respond_payload(
                req,
                "text/javascript",
                "no-cache; must-revalidate",
                format!("window.referrer = '{referer}'").into_bytes(),
                Vec::new(),
            )
        }
        other => Err(format!("security-features endpoint not routed: {other}")),
    }
}

/// 注册表臂——14 端点全等表行（mod.rs `py_routes` 尾部注册）。OPTIONS preflight
/// 落 blanket 臂（表序在前），gen 语料无自定义头 preflight 面；其余方法上游
/// wptserve 不设方法门，GET 语义即可承载。
pub(crate) fn route_security_features(
    ctx: &PyEndpointCtx,
    clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    Some(respond(ctx, clean, path_part, req))
}

/// script fetcher 臂——script-tag/dedicated-worker 形 gen 页经 `<script src>`/
/// 模块通道取回 `script.py`（fetcher 契约仅源码体，无 status/headers 通道）：
/// redirection 就地跟随一次（上游 301→浏览器重请求同构；engine 对重定向链
/// 逐 URL 的 CSP 复核缺席——swap-scheme 等重定向面判据按首跳 URL，FIXME 挂
/// engine 重定向 CSP 刀）；purge/check-scheme 与 fetch 桥臂同一 stash（案级
/// Arc 共享）。fetcher 契约无请求头，payload headers JSON 以空对象承载
///（script-tag 判据走 stash 非载荷；FIXME(worker 管道批) worker 形态载荷头回显）。
pub(crate) fn secfeat_script_arm(
    stash: &SecurityFeaturesStash,
    root: &std::path::Path,
    src: &str,
) -> Option<Result<String, String>> {
    let query = src.split('?').nth(1).unwrap_or("");
    let has_action = wpt_query_value(query, "action").is_some();
    let has_redirection = wpt_query_value(query, "redirection").is_some();
    if !has_action && !has_redirection {
        return None;
    }
    Some((|| {
        // ① redirection 就地跟随一次（重定向目标剥 redirection 参数——上游
        // 301 location 语义；目标 URL 仅用于 check-scheme scheme 判定与
        // static-import 臂目标回填）。
        let mut effective_url = src.to_string();
        if let Some(redirection) = wpt_query_value(query, "redirection")
            && redirection != "no-redirect"
        {
            effective_url = secfeat_redirect_target(&src, &redirection, "redirection")?;
        }
        let effective_query = effective_url.split('?').nth(1).unwrap_or("");
        let effective_scheme = effective_url.split("://").next().unwrap_or("http").to_string();

        // ② stash action（put/take 在本通道无消费面——assert/announce 恒 XHR；
        // purge/check-scheme 落穿 payload）。
        if let Some(action) = wpt_query_value(effective_query, "action") {
            let key = wpt_query_value(effective_query, "key")
                .ok_or_else(|| format!("security-features action missing key: {src}"))?;
            let path = wpt_query_value(effective_query, "path").unwrap_or_else(|| "/mixed-content".into());
            match action.as_str() {
                "purge" => {
                    stash_take(stash, &path, &key);
                }
                "check-scheme" => {
                    if effective_scheme == "https" || effective_scheme == "wss" {
                        stash_take(stash, &path, &key);
                        stash_put(stash, &path, &key, "upgraded");
                    }
                }
                _ => {}
            }
        }

        // ③ payload——script.py 模板体（script-tag 判据走 stash，载荷头以空
        // 对象承载）；static-import.py 交付 import 语句体（模块图对绝对
        // import_url 的续解析归 script fetcher 常规链）。
        let file = effective_url
            .split('?')
            .next()
            .unwrap_or(&effective_url)
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string();
        match file.as_str() {
            "static-import.py" => {
                let import_url = wpt_query_value(query, "import_url").unwrap_or_default();
                Ok(read_template(root, "static-import.js.template")?.replace("%(import_url)s", &import_url))
            }
            _ => Ok(read_template(root, "script.js.template")?.replace("%(headers)s", "{}")),
        }
    })())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corpus_root() -> std::path::PathBuf {
        // 单测 CWD 随 cargo 调用形态漂移（workspace 根/包根两态）——清单目录锚定。
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wpt-data")
    }

    fn test_ctx() -> (PyEndpointCtx, SecurityFeaturesStash) {
        let stash: SecurityFeaturesStash = std::sync::Arc::default();
        let ctx = PyEndpointCtx {
            root: corpus_root(),
            serve_custom_stash: std::sync::Arc::default(),
            cred_cookies: std::sync::Arc::default(),
            beacon_stash: std::sync::Arc::default(),
            link_sheet_stash: std::sync::Arc::default(),
            alt_no_store_switch: std::sync::Arc::new(std::sync::Mutex::new(false)),
            img_and_stash: std::sync::Arc::default(),
            get_set_cookie_stash: std::sync::Arc::default(),
            es_cookie_stash: std::sync::Arc::default(),
            speculative_stash: std::sync::Arc::default(),
            query_encoding_stash: std::sync::Arc::default(),
            vary_value_override: std::sync::Arc::new(std::sync::Mutex::new(None)),
            cache_py_stash: std::sync::Arc::default(),
            http_cache_py_stash: std::sync::Arc::default(),
            secfeat_stash: std::sync::Arc::clone(&stash),
            case_cache: std::sync::Arc::new(std::sync::Mutex::new(zero_net::HttpCache::new())),
        };
        (ctx, stash)
    }

    fn get_request(url: &str) -> zero_engine::fetch_bridge::FetchRequest {
        zero_engine::fetch_bridge::FetchRequest {
            url: url.into(),
            method: "GET".into(),
            headers: vec![("referer".into(), "https://wpt.test/page".into())],
            body: None,
            body_bytes: None,
            credentials: None,
            mode: None,
            redirect: None,
            cache: None,
        }
    }

    fn hit(ctx: &PyEndpointCtx, url: &str) -> zero_engine::fetch_bridge::FetchResponse {
        let path_part = url.split("://").nth(1).unwrap().split_once('/').unwrap().1.to_string();
        let clean = path_part.split('?').next().unwrap().to_string();
        let req = get_request(url);
        respond(ctx, &clean, &path_part, &req).expect("respond ok")
    }

    // put→purge→take 生命周期：purge 后 take 判 allowed（请求到达判据）。
    #[test]
    fn stash_purge_take_lifecycle_allowed() {
        let (ctx, _stash) = test_ctx();
        let put = hit(
            &ctx,
            "https://wpt.test:8444/common/security-features/subresource/xhr.py?action=put&value=guid-1&key=k1&path=%2Fmixed-content",
        );
        assert_eq!(put.status, 200);
        assert_eq!(put.body, "{\"status\": \"success\", \"result\": \"k1\"}");
        let take_before = hit(
            &ctx,
            "https://wpt.test:8444/common/security-features/subresource/xhr.py?action=take&key=k1&path=%2Fmixed-content",
        );
        assert_eq!(take_before.body, "{\"status\": \"blocked\", \"result\": \"guid-1\"}");
        hit(
            &ctx,
            "https://wpt.test:8444/common/security-features/subresource/script.py?action=purge&key=k1&path=%2Fmixed-content",
        );
        let take_after = hit(
            &ctx,
            "https://wpt.test:8444/common/security-features/subresource/xhr.py?action=take&key=k1&path=%2Fmixed-content",
        );
        assert_eq!(take_after.body, "{\"status\": \"allowed\", \"result\": null}");
    }

    // check-scheme：https 请求置 upgraded；take 判 upgraded（UIR 升级判据）。
    #[test]
    fn stash_check_scheme_upgraded_on_https() {
        let (ctx, _stash) = test_ctx();
        hit(
            &ctx,
            "https://wpt.test:8444/common/security-features/subresource/xhr.py?action=put&value=g&key=k2&path=%2Fmixed-content",
        );
        hit(
            &ctx,
            "https://wpt.test:8444/common/security-features/subresource/script.py?action=check-scheme&key=k2&path=%2Fmixed-content",
        );
        let take = hit(
            &ctx,
            "https://wpt.test:8444/common/security-features/subresource/xhr.py?action=take&key=k2&path=%2Fmixed-content",
        );
        assert_eq!(take.body, "{\"status\": \"upgraded\", \"result\": \"upgraded\"}");
    }

    // redirection 301：swap-scheme 翻 scheme 恒取 https 口 + 剥 redirection 参数；
    // downgrade https→http:8444（UIR 判据形）；swap-origin www1. 前缀互换。
    #[test]
    fn redirection_target_shapes() {
        let target = |redirection: &str, url: &str| secfeat_redirect_target(url, redirection, "redirection").unwrap();
        assert_eq!(
            target(
                "swap-scheme",
                "https://wpt.test:8444/x.py?redirection=swap-scheme&action=purge&key=k"
            ),
            "http://wpt.test:8444/x.py?action=purge&key=k"
        );
        assert_eq!(
            target(
                "downgrade",
                "https://wpt.test:8444/x.py?redirection=downgrade&action=purge&key=k"
            ),
            "http://wpt.test:8444/x.py?action=purge&key=k"
        );
        assert_eq!(
            target(
                "swap-origin",
                "https://wpt.test:8444/x.py?redirection=swap-origin&key=k"
            ),
            "https://www1.wpt.test:8444/x.py?key=k"
        );
        assert_eq!(
            target(
                "swap-origin",
                "https://www1.wpt.test:8444/x.py?redirection=swap-origin&key=k"
            ),
            "https://wpt.test:8444/x.py?key=k"
        );
        assert_eq!(
            target(
                "keep-scheme",
                "https://wpt.test:8444/x.py?redirection=keep-scheme&key=k"
            ),
            "https://wpt.test:8444/x.py?key=k"
        );
        assert!(secfeat_redirect_target("http://wpt.test:8000/x.py", "downgrade", "redirection").is_err());
    }

    // 301 响应面：ACAO * + location + 空体。
    #[test]
    fn redirection_response_shape() {
        let (ctx, _stash) = test_ctx();
        let resp = hit(
            &ctx,
            "https://wpt.test:8444/common/security-features/subresource/xhr.py?redirection=swap-origin&action=purge&key=k&path=%2Fmixed-content",
        );
        assert_eq!(resp.status, 301);
        assert_eq!(
            resp.headers
                .iter()
                .find(|(n, _)| n == "location")
                .map(|(_, v)| v.as_str()),
            Some(
                "https://www1.wpt.test:8444/common/security-features/subresource/xhr.py?action=purge&key=k&path=%2Fmixed-content"
            )
        );
    }

    // image.py：id 记账 + BMP 载荷（BM 头 + 行序布局）；report-headers 取走回 JSON。
    #[test]
    fn image_report_headers_roundtrip() {
        let (ctx, _stash) = test_ctx();
        let base = "https://wpt.test:8444/common/security-features/subresource/image.py";
        let served = hit(&ctx, &format!("{base}?action=purge&key=k&id=rep-1"));
        assert_eq!(served.status, 200);
        assert_eq!(
            served
                .headers
                .iter()
                .find(|(n, _)| n == "content-type")
                .map(|(_, v)| v.as_str()),
            Some("image/bmp")
        );
        let bytes = served.body_bytes.expect("bmp bytes");
        assert_eq!(&bytes[..2], b"BM");
        let report = hit(&ctx, &format!("{base}?action=purge&key=k&id=rep-1&report-headers=1"));
        assert!(report.body.contains("\"headers\""));
        // take 语义：报告面取走后二次取回为 null。
        let again = hit(&ctx, &format!("{base}?action=purge&key=k&id=rep-1&report-headers=1"));
        assert_eq!(again.body, "null");
    }

    // script fetcher 臂：purge 落同一 stash（fetch 桥 put 后 script 臂 purge、
    // fetch 桥 take 判 allowed）；无 action/redirection 查询不接管（s124 stub 面）。
    #[test]
    fn script_arm_purge_shares_stash() {
        let (ctx, stash) = test_ctx();
        hit(
            &ctx,
            "https://wpt.test:8444/common/security-features/subresource/xhr.py?action=put&value=guid-2&key=k3&path=%2Fmixed-content",
        );
        let arm = secfeat_script_arm(
            &stash,
            corpus_root().as_path(),
            "https://wpt.test:8444/common/security-features/subresource/script.py?action=purge&key=k3&path=%2Fmixed-content",
        )
        .expect("arm takes over for action query");
        assert!(arm.is_ok());
        let take = hit(
            &ctx,
            "https://wpt.test:8444/common/security-features/subresource/xhr.py?action=take&key=k3&path=%2Fmixed-content",
        );
        assert_eq!(take.body, "{\"status\": \"allowed\", \"result\": null}");
        assert!(
            secfeat_script_arm(
                &stash,
                corpus_root().as_path(),
                "https://wpt.test:8444/common/security-features/subresource/script.py"
            )
            .is_none()
        );
    }

    // referrer.py 非 respond() 形：Referer 头 JS 赋值回体（上游字面）。
    #[test]
    fn referrer_endpoint_plain() {
        let (ctx, _stash) = test_ctx();
        let resp = hit(
            &ctx,
            "https://wpt.test:8444/common/security-features/subresource/referrer.py",
        );
        assert!(resp.body.starts_with("window.referrer = 'https://wpt.test/page'"));
    }
}
