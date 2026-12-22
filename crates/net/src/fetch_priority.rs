//! Fetch 优先级 — 对齐 [`zero_engine::preload::LoadPriority`] 语义。

/// 资源 fetch 优先级（数值越大越优先）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FetchPriority(u8);

impl FetchPriority {
    /// 最低（prefetch / idle）。
    pub const IDLE: Self = Self(0);
    /// 低。
    pub const LOW: Self = Self(1);
    /// 默认子资源。
    pub const MEDIUM: Self = Self(2);
    /// preload / 关键子资源。
    pub const HIGH: Self = Self(3);
    /// 主文档、blocking CSS。
    pub const CRITICAL: Self = Self(4);

    /// 从 IPC / 内部 meta 数值解析（clamp 0–4）。
    pub fn from_u8(v: u8) -> Self {
        Self(v.min(4))
    }

    /// 按资源类型推断默认优先级。
    pub fn infer(resource_type: &str) -> Self {
        match resource_type {
            "document" => Self::CRITICAL,
            "style" | "stylesheet" => Self::CRITICAL,
            "script" => Self::HIGH,
            "font" => Self::HIGH,
            "image" | "img" | "media" => Self::MEDIUM,
            "prefetch" => Self::LOW,
            "preconnect" | "dns-prefetch" => Self::IDLE,
            _ => Self::MEDIUM,
        }
    }

    /// 将本地优先级映射为 RFC 9218 `Priority` header 值。
    // https://www.rfc-editor.org/rfc/rfc9218.html#section-4.1
    pub fn rfc9218_header_value(self) -> &'static str {
        match self {
            Self::CRITICAL => "u=0",
            Self::HIGH => "u=1",
            Self::MEDIUM => "u=3",
            Self::LOW => "u=5",
            Self::IDLE => "u=7, i",
            _ => "u=3",
        }
    }

    /// 从 [`FetchParams`](zero_protocol::message::FetchParams) 的自定义头解析。
    pub fn from_fetch_headers(headers: &[(String, String)], url: &str) -> (Self, &'static str) {
        let mut resource_type = "";
        let mut priority = None;
        for (k, v) in headers {
            if k.eq_ignore_ascii_case("x-zero-resource-type") {
                resource_type = match v.as_str() {
                    "document" => "document",
                    "style" | "stylesheet" => "style",
                    "script" => "script",
                    "font" => "font",
                    "image" | "img" => "image",
                    "media" => "media",
                    "prefetch" => "prefetch",
                    _ => "other",
                };
            }
            if k.eq_ignore_ascii_case("x-zero-priority")
                && let Ok(n) = v.parse::<u8>()
            {
                priority = Some(Self::from_u8(n));
            }
        }
        let rt = if resource_type.is_empty() {
            infer_resource_type_from_url(url)
        } else {
            resource_type
        };
        let pri = priority.unwrap_or_else(|| Self::infer(rt));
        (pri, rt)
    }
}

/// 从 URL 路径推断资源类型（无显式 hint 时的兜底）。
///
/// URL 推断本无标准（fetch metadata 不定义 URL→类型映射，浏览器以请求发起方
/// destination 为准，如 https://fetch.spec.whatwg.org/#concept-request-destination），
/// 本函数只按扩展名识别确定性的子资源类型；无法识别时兜底 `"other"` 而非
/// `"document"`——document 身份只能由导航请求显式携带的 `x-zero-resource-type`
/// 头声明（renderer `AsyncFetchHost::fetch_document` 注入）。若兜底 document，
/// 任何无扩展名子资源/资源 hint（dns-prefetch、preconnect）的 2xx 完成都会被
/// fetch_proxy 打上 document 印章，renderer 据此污染 document_url 翻转地址栏
/// （P11：juejin 页面 dns-prefetch `https://p2-jj.byteimg.com/` 合成 204 劫持）。
pub fn infer_resource_type_from_url(url: &str) -> &'static str {
    // RFC 3986：fragment（`#...`）不属于 path，且查询串（`?...`）也不参与扩展名；
    // 二者都先剥离，避免 `app.js#frag` 因 `#frag` 后缀被误判为其他类型。
    let no_frag = url.split('#').next().unwrap_or(url);
    let path = no_frag
        .split('?')
        .next()
        .unwrap_or(no_frag)
        .rsplit('/')
        .next()
        .unwrap_or("");
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".css") {
        "style"
    } else if lower.ends_with(".js") || lower.ends_with(".mjs") {
        "script"
    } else if lower.ends_with(".woff2")
        || lower.ends_with(".woff")
        || lower.ends_with(".ttf")
        || lower.ends_with(".otf")
    {
        "font"
    } else if lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".gif")
        || lower.ends_with(".webp")
        || lower.ends_with(".svg")
        || lower.ends_with(".avif")
        || lower.ends_with(".bmp")
        || lower.ends_with(".ico")
    {
        "image"
    } else if lower.ends_with(".mp4")
        || lower.ends_with(".webm")
        || lower.ends_with(".mp3")
        || lower.ends_with(".ogg")
        || lower.ends_with(".wav")
        || lower.ends_with(".m4a")
        || lower.ends_with(".m3u8")
    {
        "media"
    } else {
        "other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infer_css_is_critical() {
        assert_eq!(FetchPriority::infer("style"), FetchPriority::CRITICAL);
    }

    #[test]
    fn parse_custom_headers() {
        let headers = vec![
            ("X-Zero-Resource-Type".into(), "script".into()),
            ("X-Zero-Priority".into(), "3".into()),
        ];
        let (p, rt) = FetchPriority::from_fetch_headers(&headers, "https://x/a.js");
        assert_eq!(rt, "script");
        assert_eq!(p, FetchPriority::HIGH);
    }

    #[test]
    fn rfc9218_header_values_are_deterministic() {
        assert_eq!(FetchPriority::CRITICAL.rfc9218_header_value(), "u=0");
        assert_eq!(FetchPriority::HIGH.rfc9218_header_value(), "u=1");
        assert_eq!(FetchPriority::MEDIUM.rfc9218_header_value(), "u=3");
        assert_eq!(FetchPriority::LOW.rfc9218_header_value(), "u=5");
        assert_eq!(FetchPriority::IDLE.rfc9218_header_value(), "u=7, i");
    }

    // ── R3384：infer_resource_type_from_url 测试加固 + fragment 修复回归 ──

    #[test]
    fn infer_resource_type_recognizes_media_and_avif() {
        assert_eq!(infer_resource_type_from_url("https://x/a.AVIF"), "image");
        assert_eq!(infer_resource_type_from_url("https://x/v.mp4?x=1"), "media");
        let headers = vec![("X-Zero-Resource-Type".into(), "media".into())];
        let (priority, rt) = FetchPriority::from_fetch_headers(&headers, "https://x/v");
        assert_eq!(rt, "media");
        assert_eq!(priority, FetchPriority::MEDIUM);
    }

    #[test]
    fn infer_resource_type_extensions_case_insensitive() {
        assert_eq!(infer_resource_type_from_url("https://x/A.CSS"), "style");
        assert_eq!(infer_resource_type_from_url("https://x/A.Js"), "script");
        assert_eq!(infer_resource_type_from_url("https://x/x.WOFF2"), "font");
        assert_eq!(infer_resource_type_from_url("https://x/IMG.PNG"), "image");
    }

    #[test]
    fn infer_resource_type_query_string_ignored() {
        assert_eq!(infer_resource_type_from_url("https://x/a.js?v=2"), "script");
        assert_eq!(infer_resource_type_from_url("https://x/a.css?cache=bust"), "style");
    }

    /// R3384 回归锁定：fragment（#frag）须被剥离，否则 `app.js#frag` 因
    /// 后缀 `.js#frag` 不匹配 `.js` 被误判为 document（修复前确证 bug）。
    #[test]
    fn infer_resource_type_fragment_stripped_r3384() {
        assert_eq!(infer_resource_type_from_url("https://x/app.js#frag"), "script");
        assert_eq!(infer_resource_type_from_url("https://x/a.css#section"), "style");
        assert_eq!(infer_resource_type_from_url("https://x/a.js?b=1#frag"), "script");
        assert_eq!(infer_resource_type_from_url("https://x/pic.png#"), "image");
    }

    #[test]
    fn infer_resource_type_trailing_slash_is_other() {
        // P11 回归钉：目录/根路径等无扩展名 URL 兜底 "other"，不得兜底 "document"——
        // 否则 dns-prefetch/preconnect 等 hint 的 2xx 完成会被打上 document 印章，
        // renderer 采信后污染 document_url 翻转地址栏（juejin p2-jj.byteimg.com 实证）。
        // document 身份由导航请求显式头声明，见 from_fetch_headers。
        assert_eq!(infer_resource_type_from_url("https://x/"), "other");
        assert_eq!(infer_resource_type_from_url("https://x/dir/"), "other");
    }

    #[test]
    fn infer_resource_type_extension_less_basename_is_other() {
        // 邻近变体：无扩展名 basename（重定向落点常见形态）与带 query 无扩展名。
        assert_eq!(infer_resource_type_from_url("https://x/redirect-target"), "other");
        assert_eq!(infer_resource_type_from_url("https://x/beacon?n=1"), "other");
        assert_eq!(infer_resource_type_from_url("data:text/html,hello"), "other");
    }

    #[test]
    fn explicit_document_header_is_not_overridden_by_inference() {
        // 导航请求显式携带 document 头（AsyncFetchHost::fetch_document 注入），
        // 无扩展名 URL 不得被推断改写——document_url 消费契约依赖该显式性。
        let headers = vec![("X-Zero-Resource-Type".into(), "document".into())];
        let (priority, rt) = FetchPriority::from_fetch_headers(&headers, "https://x/");
        assert_eq!(rt, "document");
        assert_eq!(priority, FetchPriority::CRITICAL);
        // 无 hint 时同一 URL 兜底 other（MEDIUM 默认），不再冒充 document 优先级。
        let (priority, rt) = FetchPriority::from_fetch_headers(&[], "https://x/");
        assert_eq!(rt, "other");
        assert_eq!(priority, FetchPriority::MEDIUM);
    }
}
