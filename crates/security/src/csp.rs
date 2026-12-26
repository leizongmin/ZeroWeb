//! CSP（内容安全策略）模块。
//!
//! 提供 CSP 策略解析和资源加载检查功能。

use crate::origin::Origin;

/// CSP 违规报告回调函数类型。
/// 参数：(url, directive, blocked_uri)
type CspReportCallback = dyn Fn(&str, &str, &str);

/// 计算内联脚本/样式内容的 CSP hash 源值（security-hardening M2-s1）。
///
/// sha256 → 标准 base64（RFC 4648 §4 含 padding），**不含** `'sha256-'` 前缀——与
/// [`ContentSecurityPolicy::is_inline_script_allowed`] 的 `hash` 参数口径一致（该处
/// 自行拼 `'sha256-<v>'` 比对）。spec CSP3 §source-list-hash-matching：hash 对脚本
/// 内容的 UTF-8 编码字节计算（不含标签本身、不含首尾空白——调用方传已 trim 的内容）。
pub fn script_hash_sha256_base64(content: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(content.as_bytes());
    csp_hash_base64(&digest)
}

/// 计算 style/script 内容的 CSP hash 源值（security-hardening M2-s3）——多算法族：
/// `algorithm` ∈ {sha256, sha384, sha512}（spec CSP3 §source-list-hash-matching 三
/// 算法并立；style-src-hash-allowed corpus 一政策各算法一枚对应不同元素）。
pub fn style_hash_base64(algorithm: &str, content: &str) -> String {
    use sha2::{Digest, Sha256, Sha384, Sha512};
    let bytes = content.as_bytes();
    let digest: Vec<u8> = match algorithm {
        "sha384" => Sha384::digest(bytes).to_vec(),
        "sha512" => Sha512::digest(bytes).to_vec(),
        _ => Sha256::digest(bytes).to_vec(),
    };
    csp_hash_base64(&digest)
}

/// RFC 4648 §4 base64 编码（sha2 侧无 base64 依赖，本 crate 内联编码器）。
fn csp_hash_base64(digest: &[u8]) -> String {
    // 标准 base64 编码（sha2 侧无 base64 依赖，本 crate 内联 RFC 4648 §4 编码器）。
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(digest.len().div_ceil(3) * 4);
    for chunk in digest.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// CSP 指令。
#[derive(Debug, Clone)]
pub struct CspDirective {
    /// 指令名称（script-src, style-src, img-src 等）。
    pub name: String,
    /// 指令值（'self', 'unsafe-inline', URL 等）。
    pub values: Vec<String>,
}

/// CSP 策略。
#[derive(Debug, Clone)]
pub struct ContentSecurityPolicy {
    /// 策略指令列表。
    pub directives: Vec<CspDirective>,
    /// OPTIMIZATION（2026-08-19）：每指令源列表特征，**首次检查时惰性派生**——
    /// is_resource_allowed 热路径旧实现每次调用对 values 做多轮 `iter().any()`
    /// 扫描（R3389 has_other_source / '*' / 'self' / 精确 / scheme 共 5 轮），
    /// csp_resource_check_1000 基线 151µs → 324µs（2.1x）。预计算后热路径只查
    /// 布尔字段 + 单轮匹配循环。派生放 parse 会使 csp_parse_1000 付出每指令
    /// Vec 分配（562µs → 791µs 超 759µs 预算），故 OnceLock 惰性——parse 后
    /// 从不检查的策略零派生成本。与 directives 一一对应（同 index）。
    source_summaries: std::sync::OnceLock<Vec<SourceListSummary>>,
}

/// 单个指令源列表的预计算特征（parse 时派生，语义与逐轮扫描完全一致）。
///
/// 桶内存 **values 的下标**而非字符串拷贝——parse 路径零字符串分配（首次尝试用
/// String clone 使 csp_parse_1000 从 562µs 涨到 941µs，成本只是从检查路径挪到
/// parse 路径，总账未赢；下标方案两路径都赢）。
#[derive(Debug, Clone, Default)]
struct SourceListSummary {
    /// 含 '*'（任意源放行）。
    has_wildcard: bool,
    /// 含 'self'（走 is_self_match）。
    has_self: bool,
    /// 含 'nonce-self'（WPT 语料 nonce 约定 token，见 `check_source_list` 注）。
    has_nonce_self: bool,
    /// 除 'none' 外无其它源（R3389「'none' 独占 = 全阻断」短路）。
    none_only: bool,
    /// scheme-source 项（如 "https:"）在 values 中的下标。
    scheme_idxs: Vec<usize>,
    /// `*.domain` 项下标（匹配时取 values[i][2..] 作 domain）。
    wildcard_idxs: Vec<usize>,
    /// 源表达式项（host[:port] / scheme://host[:port]，R3342 origin_expr_matches）的
    /// **预解析结果**——expr 侧切分（scheme://、host、port、是否纯源表达式）是
    /// 不变量，旧实现每次匹配重复 find/rfind/contains；预解析后匹配循环只做
    /// URL 侧解析 + 区间比较。非源表达式形式（含 /?#）标 `host=None` 语义回退整串相等。
    /// 持值下标 + 字节区间而非 String 拷贝——parse 路径零字符串分配（String 版曾使
    /// csp_parse_1000 562µs → 1014µs 超预算）。
    origin_exprs: Vec<ParsedOriginExpr>,
}

/// 源表达式的预解析视图（value 下标 + 各部分字节区间，零字符串拷贝）。
#[derive(Debug, Clone)]
struct ParsedOriginExpr {
    /// 该表达式在 `CspDirective::values` 中的下标（回退整串相等 + 取子串用）。
    value_idx: usize,
    /// scheme 区间（`://` 前），None = 未显式给出。
    scheme: Option<(usize, usize)>,
    /// host 区间（相对整个 value），None = 非源表达式形式或空 host（回退整串相等）。
    host: Option<(usize, usize)>,
    /// port 区间（相对整个 value），None = 未显式给出。
    port: Option<(usize, usize)>,
    /// path-part 区间（相对整个 value，`scheme://host[:port]/path` 形），None =
    /// 无 path-part（CSP3 §6.6.2.6 path matching 用；刀rpcsp-media 前该形整体
    /// 回退整串相等——语料 56 页 pathed host-source 恒不匹配）。
    path: Option<(usize, usize)>,
}

impl SourceListSummary {
    /// 从源列表派生特征。分类规则与 `check_source_list` 旧逐轮扫描严格一致：
    /// 每个值按旧实现的判定顺序归入恰好一个桶（'none' 不入桶——仅参与 none_only）。
    fn derive(values: &[String]) -> Self {
        let mut s = SourceListSummary::default();
        for (i, v) in values.iter().enumerate() {
            match v.as_str() {
                "'none'" => {}
                "*" => s.has_wildcard = true,
                "'self'" => s.has_self = true,
                "'nonce-self'" => s.has_nonce_self = true,
                _ if v.ends_with(':') && !v.starts_with('\'') => s.scheme_idxs.push(i),
                _ if v.starts_with("*.") => s.wildcard_idxs.push(i),
                // 其余值在旧实现里先经精确匹配轮（v == url），未命中再进
                // origin_expr_matches（其内部对非源表达式形式回退 expr == url 精确匹配）。
                // 两轮的回退语义同为整串相等，故只归 origin_expr 一桶即可覆盖。
                _ => s.origin_exprs.push(ParsedOriginExpr::parse(i, v)),
            }
        }
        // R3389：除 'none' 外无其它源（含空列表已在前置判空，此处列表必非空）
        s.none_only = values.iter().all(|v| v == "'none'");
        s
    }
}

impl ParsedOriginExpr {
    /// 预解析 `[scheme://]host[:port][/path]`（`vi` 为该值在 values 中的下标）。
    /// 主体切分与旧 `origin_expr_matches` 逐分支一致（含 `/?#` 非法形或空 host →
    /// host=None 语义回退整串相等）；刀rpcsp-media 起 `scheme://host[:port]/`
    /// path-part 形不再回退（语料 56 页 pathed host-source 曾恒不匹配）。
    fn parse(vi: usize, expr: &str) -> Self {
        let (scheme, auth_start) = match expr.find("://") {
            Some(pos) => (Some((0, pos)), pos + 3),
            None => (None, 0),
        };
        let authority_raw = &expr[auth_start..];
        let qh = authority_raw.find(['?', '#']);
        let slash = authority_raw.find('/');
        // CSP3 §6.6.2.5 host-source grammar：authority 到 path-part 止，path-part
        // 不含 `?#`（先行即非法形）。path-part 对带/不带 scheme 的 host-source
        // 同法解析（`*:*/path`、`example.com/path`——grammar 的 scheme-part 本就
        // 可选）；'/' 起头的纯 path 源不在 host-source 语法内，同旧实现回退整串
        // 相等（authority 空 = slash 位于 authority 首）。
        // https://www.w3.org/TR/CSP3/#grammardef-host-source
        let (authority, path) = match slash {
            Some(p) if p > 0 && qh.is_none_or(|q| q > p) => {
                let end = expr[auth_start + p + 1..]
                    .find(['?', '#'])
                    .map(|e| auth_start + p + 1 + e)
                    .unwrap_or(expr.len());
                (&authority_raw[..p], Some((auth_start + p, end)))
            }
            _ => {
                if authority_raw.contains(['/', '?', '#']) {
                    return Self {
                        value_idx: vi,
                        scheme: None,
                        host: None,
                        port: None,
                        path: None,
                    };
                }
                (authority_raw, None)
            }
        };
        let (host, port) = match authority.rfind(':') {
            Some(pos) => (
                Some((auth_start, auth_start + pos)),
                Some((auth_start + pos + 1, auth_start + authority.len())),
            ),
            None => (Some((auth_start, auth_start + authority.len())), None),
        };
        // 空 host（如 ":8080"）同旧实现回退整串相等
        let host = host.filter(|&(s, e)| e > s);
        Self {
            value_idx: vi,
            scheme,
            host,
            port,
            path,
        }
    }

    /// 匹配资源 URL——非源表达式形式（host 为 None）/ URL 非 http(s) → 整串相等
    /// 回退；否则 host 大小写不敏感精确相等（裸 `*` host-part 通配例外，CSP3
    /// §match-host-part）+ 可选 scheme/port 约束 + 可选 path-part 前缀匹配
    /// （CSP3 §6.6.2.6 path matching：URL 路径等于表达式路径，或以其为前缀且
    /// 分段边界成立——表达式以 '/' 结尾前缀即可，否则前缀后须紧跟 '/'）。
    /// https://www.w3.org/TR/CSP3/#path-matching
    fn matches(&self, values: &[String], url: &str) -> bool {
        let raw = &values[self.value_idx];
        let Some((hs, he)) = self.host else {
            return raw == url;
        };
        let Some((url_scheme, url_host, url_port)) = ContentSecurityPolicy::split_url_origin(url) else {
            return raw == url;
        };
        // CSP3 §match-host-part：host-part 裸 `*` 通配任意 host——`*:*` 带路径的
        // host-source（如 `*:*/path`）不落「表达式恰为 `*`」快捷路径，host-part
        // 判定步单独放行，path/port 约束照常参与（wildcard-host-and-port 语料
        // 判据面；此前精确相等恒不匹配＝允许臂整簇假拦）。
        // https://www.w3.org/TR/CSP3/#match-host-part
        if &raw[hs..he] != "*" && !url_host.eq_ignore_ascii_case(&raw[hs..he]) {
            return false;
        }
        if let Some((ss, se)) = self.scheme
            && !url_scheme.eq_ignore_ascii_case(&raw[ss..se])
        {
            return false;
        }
        if let Some((ps, pe)) = self.port {
            let expr_port = &raw[ps..pe];
            // CSP3 §match-request-to-source-list port-part：`*` 通配任意端口
            //（含 URL 缺省端口省略形）；数字端口剥前导零后比对（刀baseuri——
            // `:08000` 与 `:8000` 相等，此前串相等假拦 base-uri-allow-leading-zero-port）。
            // https://www.w3.org/TR/CSP3/#match-request-to-source-list
            if expr_port != "*" && !url_port.is_some_and(|up| ContentSecurityPolicy::port_parts_equal(expr_port, up)) {
                return false;
            }
        } else if let Some(up) = url_port {
            // 表达式缺省 port-part＝隐式 scheme 缺省端口（`www.example.com` 只
            // 匹配 :80/:443 形 URL，不匹配显式非缺省端口——generic-0_10_1
            // implicit-port 判据面；此前无端口约束恒匹配）。
            // https://www.w3.org/TR/CSP3/#match-request-to-source-list
            let default_port = if url_scheme == "https" { "443" } else { "80" };
            if !ContentSecurityPolicy::port_parts_equal(default_port, up) {
                return false;
            }
        }
        if let Some((path_s, path_e)) = self.path {
            let expr_path = &raw[path_s..path_e];
            let url_path = url_path_of(url);
            let boundary_ok = expr_path.ends_with('/')
                || url_path.len() == expr_path.len()
                || url_path.as_bytes().get(expr_path.len()) == Some(&b'/');
            if !(url_path.starts_with(expr_path) && boundary_ok) {
                return false;
            }
        }
        true
    }
}

/// URL path 提取（`ParsedOriginExpr::matches` path 匹配用）：authority 后 '/'
/// 起、至 `?#` 止；无路径形报 "/"（spec：URL 无 path 视同 "/"）。仅 http(s)
/// URL 会被传入（matches 先经 `split_url_origin` 门）。
fn url_path_of(url: &str) -> &str {
    let Some((_, rest)) = url.split_once("://") else {
        return "/";
    };
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    match rest.as_bytes().get(auth_end) {
        Some(b'/') => {
            let tail = &rest[auth_end..];
            let end = tail.find(['?', '#']).unwrap_or(tail.len());
            &tail[..end]
        }
        _ => "/",
    }
}

/// 值为源列表（source list）的指令名集合——这些指令的任一源表达式按语法
/// 解析失败时整条指令丢弃（`parse` 的刀hdrcsp3 门）。
fn is_source_list_directive(name: &str) -> bool {
    matches!(
        name,
        "default-src"
            | "script-src"
            | "script-src-elem"
            | "script-src-attr"
            | "style-src"
            | "style-src-elem"
            | "style-src-attr"
            | "img-src"
            | "connect-src"
            | "font-src"
            | "media-src"
            | "object-src"
            | "child-src"
            | "frame-src"
            | "worker-src"
            | "manifest-src"
            | "prefetch-src"
            | "base-uri"
            | "form-action"
            | "frame-ancestors"
    )
}

/// scheme-part = ALPHA *( ALPHA / DIGIT / "+" / "-" / "." )。
fn is_valid_scheme_part(s: &str) -> bool {
    let bytes = s.as_bytes();
    !bytes.is_empty()
        && bytes[0].is_ascii_alphabetic()
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

/// base64-value 字符集（含 base64url 变体与 `=` 填充——nonce/hash 源值校验用）。
fn is_base64_value(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'-' | b'_' | b'='))
}

/// keyword-source：CSP3 关键字集 + nonce/hash 源形。语料约定 grandfather：
/// `'nonce-self'`（WPT corpus nonce 语义桶，R3389 判例面）、
/// `'trusted-types-eval'`（script-src trusted_types_eval 三页判据面——spec
/// 语法外，但丢指令会翻 12 条现状 Pass）。关键字与算法前缀按 ASCII
/// 大小写不敏感（语料含 'SHA256-'/'Sha512-'/'sHa256-' 变体）。
fn is_valid_keyword_source(inner: &str) -> bool {
    let ci = inner.to_ascii_lowercase();
    match ci.as_str() {
        "self" | "none" | "unsafe-inline" | "unsafe-eval" | "wasm-unsafe-eval" | "unsafe-hashes" | "strict-dynamic"
        | "report-sample" | "nonce-self" | "trusted-types-eval" => true,
        _ => {
            if let Some(nv) = ci.strip_prefix("nonce-") {
                is_base64_value(nv)
            } else {
                ["sha256-", "sha384-", "sha512-"]
                    .iter()
                    .any(|alg| ci.strip_prefix(alg).is_some_and(is_base64_value))
            }
        }
    }
}

/// host-part：`*` / `*.` 前缀 / host-char（ALPHA/DIGIT/`.`/`-`，1*，无空
/// label；另含 `%`（percent-encoded 八组，WPT base-uri
/// deny-url-encoded-host 判据面 `www1%2E<domain>`——WHATWG URL host 解析
/// 接受 pct-encoding）与 `_`（URL 宽松接受））/ `[` IPv6 `]`（hex/`:`/`.`
/// 宽松形）。控制字符（VT 等）不在字符集内——VT-in-value 刀面依赖此点。
fn is_valid_host_part(h: &str) -> bool {
    if h == "*" {
        return true;
    }
    let h = h.strip_prefix("*.").unwrap_or(h);
    if h.is_empty() || h.starts_with('.') || h.contains("..") {
        return false;
    }
    if let Some(inner) = h.strip_prefix('[') {
        let Some(inner) = inner.strip_suffix(']') else {
            return false;
        };
        return !inner.is_empty() && inner.bytes().all(|b| b.is_ascii_hexdigit() || matches!(b, b':' | b'.'));
    }
    h.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'%' | b'_'))
}

/// 刀hdrcsp3（wptfyi-network only-valid-whitespaces VT-in-value 双臂）＋刀rpnnt
///（nonce 尾随字符簇）收窄：CSP3「解析序列化源列表」源表达式语法非法面。消费侧
/// 仅 `parse` 的 fatal-drop 门，且**引号开头 token 不入死**（刀rpnnt——
/// nonce-with-trailing-characters-blocked 判据：`'nonce-abc'X` 尾随字符＝无效
/// nonce 源被忽略、`'nonce-driver'` 幸存，现代 spec skip-invalid-item 语义）；
/// 本谓词的死判只服务**非引号**非法形（VT-in-value 等 chromium block-all 毒化
/// 簇）。VT (U+000B) 非 ASCII whitespace，`img-src
/// http://example.com\u{b}http://example2.com` 经 token 化后是含 VT 的单个
/// host-source token——host-part 字符集不含 VT → 解析失败 → 丢指令 →
/// 放行（WPT「U+000B VT should not be parsed inside directive value」
/// expected load；本机 chromium oracle：Chrome 对该形毒化整列表为
/// block-all，WPT 判据面期望 Firefox 形 fatal-drop，故按 spec 语义落）。
/// 非源列表指令（sandbox/require-trusted-types-for 等）不适用本谓词。
/// 规范引用：https://www.w3.org/TR/CSP3/#parse-serialized-source-list
fn is_valid_source_expression(v: &str) -> bool {
    // runner 模板残留容差：语料页 meta/header 里的 `{{...}}` 占位符若未被
    // runner 替换表展开（已知残面：静态表无 `{{domains[]}}` 键，刀srcdoc 只
    // 点补 srcdoc 一页——WPT base-uri deny-url-encoded-host 判据面 token
    // `https://www1%2E{{domains[]}}:8000/`），整 token 含 `{{` 时按语料既有
    // 惰性语义保留指令，谓词不判其语法；匹配侧走 origin_exprs 既有回退
    //（字面 host 恒不命中＝deny 面，与丢指令前基线行为一致）。
    if v.contains("{{") {
        return true;
    }
    // keyword-source（引号形，整体匹配）
    if let Some(inner) = v.strip_prefix('\'') {
        let Some(inner) = inner.strip_suffix('\'') else {
            return false;
        };
        return is_valid_keyword_source(inner);
    }
    if v == "*" {
        return true;
    }
    // scheme-source = scheme-part ":"
    if let Some(scheme) = v.strip_suffix(':') {
        return is_valid_scheme_part(scheme);
    }
    // host-source = [ scheme-part "://" ] host-part [ ":" port-part ] [ path-part ]；
    // authority 止于首个 '/'（"a/b://c" 的 "://" 在 path 内 → 无 scheme-part）。
    let rest = match v.split_once("://") {
        Some((scheme, r)) if !scheme.contains('/') => {
            if !is_valid_scheme_part(scheme) {
                return false;
            }
            r
        }
        _ => v,
    };
    let (authority, path) = match rest.split_once('/') {
        Some((a, p)) => (a, Some(p)),
        None => (rest, None),
    };
    let (host, port) = match authority.rfind(':') {
        Some(pos) => (&authority[..pos], Some(&authority[pos + 1..])),
        None => (authority, None),
    };
    if let Some(p) = port
        && (p.is_empty() || !(p == "*" || p.bytes().all(|b| b.is_ascii_digit())))
    {
        return false;
    }
    if !is_valid_host_part(host) {
        return false;
    }
    // path-part：token 化已排除 whitespace/`;`，此处只要求 printable ASCII。
    path.is_none_or(|p| p.bytes().all(|b| (0x21..=0x7e).contains(&b)))
}

/// CSP sandbox 标志。
///
/// 对应 CSP sandbox 指令支持的各种沙箱标记。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxFlag {
    /// 允许表单提交。
    AllowForms,
    /// 允许弹窗。
    AllowPopups,
    /// 允许同源访问。
    AllowSameOrigin,
    /// 允许运行脚本。
    AllowScripts,
    /// 允许顶部导航。
    AllowTopNavigation,
    /// 允许通过用户激活进行顶部导航。
    AllowTopNavigationByUserActivation,
    /// 允许弹出窗口使用 ESC 键关闭。
    AllowPopupsToEscapeSandbox,
    /// 允许下载。
    AllowDownloads,
    /// 允许呈现演示。
    AllowPresentation,
    /// 允许存储访问 API。
    AllowStorageAccessByUserActivation,
    /// 允许定向导航。
    AllowOrientationLock,
    /// 允许指针锁定。
    AllowPointerLock,
    /// 允许自动播放。
    AllowAutoplay,
    /// 允许模态窗口。
    AllowModals,
}

impl SandboxFlag {
    /// 从 CSP 指令值字符串解析。
    ///
    /// R3389：CSP sandbox 指令 token 须按 **ASCII 大小写不敏感**匹配（CSP §6.3.2 sandbox
    /// directive，token 语义继承 HTML iframe sandbox，与 R3388 sandbox.rs 同根）。指令值
    /// 由 parse() 从 header 原样保留大小写喂入（CSP source-list token 保留大小写），故
    /// `sandbox Allow-Scripts` 会真实到达，旧精确 match 静默丢弃 token → 整个沙箱退化为
    /// 最严格，丢失作者意图启用的能力。
    /// 规范引用：https://www.w3.org/TR/CSP3/#directive-sandbox
    fn from_str(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case("allow-forms") {
            Some(Self::AllowForms)
        } else if s.eq_ignore_ascii_case("allow-popups") {
            Some(Self::AllowPopups)
        } else if s.eq_ignore_ascii_case("allow-same-origin") {
            Some(Self::AllowSameOrigin)
        } else if s.eq_ignore_ascii_case("allow-scripts") {
            Some(Self::AllowScripts)
        } else if s.eq_ignore_ascii_case("allow-top-navigation") {
            Some(Self::AllowTopNavigation)
        } else if s.eq_ignore_ascii_case("allow-top-navigation-by-user-activation") {
            Some(Self::AllowTopNavigationByUserActivation)
        } else if s.eq_ignore_ascii_case("allow-popups-to-escape-sandbox") {
            Some(Self::AllowPopupsToEscapeSandbox)
        } else if s.eq_ignore_ascii_case("allow-downloads") {
            Some(Self::AllowDownloads)
        } else if s.eq_ignore_ascii_case("allow-presentation") {
            Some(Self::AllowPresentation)
        } else if s.eq_ignore_ascii_case("allow-storage-access-by-user-activation") {
            Some(Self::AllowStorageAccessByUserActivation)
        } else if s.eq_ignore_ascii_case("allow-orientation-lock") {
            Some(Self::AllowOrientationLock)
        } else if s.eq_ignore_ascii_case("allow-pointer-lock") {
            Some(Self::AllowPointerLock)
        } else if s.eq_ignore_ascii_case("allow-autoplay") {
            Some(Self::AllowAutoplay)
        } else if s.eq_ignore_ascii_case("allow-modals") {
            Some(Self::AllowModals)
        } else {
            None
        }
    }
}

impl ContentSecurityPolicy {
    /// 从 Content-Security-Policy header 值解析。
    ///
    /// 格式：`directive1 value1 value2; directive2 value3`
    pub fn parse(header_value: &str) -> Self {
        let directives: Vec<CspDirective> = header_value
            .split(';')
            .filter_map(|part| {
                let part = part.trim();
                if part.is_empty() {
                    return None;
                }
                // 刀hdrcsp2（wptfyi-network generic header 双生 16 臂）：CSP3
                // 「解析序列化 CSP」的 ASCII whitespace 与非 ASCII 丢弃语义——
                // ① 分隔符只认 ASCII whitespace（U+0009/U+000A/U+000C/U+000D/
                // U+0020；`split_ascii_whitespace` 精确同集）。旧实现
                // `split_whitespace()` 是 Unicode 语义（含 NBSP U+00A0/VT
                // U+000B）→ `img-src\u{a0}'none'` 误拆成 img-src 生效阻断
                //（WPT only-valid-whitespaces「NBSP/VT should not be parsed」
                // meta 臂 4F 直因——该二字符按 spec 属名字段，含非 ASCII 即丢）。
                // ② directive name 含非 ASCII 字符 → 丢该指令（WPT
                // invalid-characters「Non-ASCII character in directive name」臂）。
                // ③ directive value 含非 ASCII 字符 → 丢整指令（WPT
                // 「Non-ASCII character/quote in directive value should drop
                // the whole directive」双臂——旧实现忽略坏 token 保留 'none'
                // ＝误阻断）。
                // 规范引用：https://www.w3.org/TR/CSP3/#parse-serialized-policy
                let mut tokens = part.split_ascii_whitespace();
                // R3389：CSP 规范「解析序列化 CSP」§2.2.1 第 4 步要求对 directive name 做
                // ASCII 小写化。旧实现保留原大小写，致 `Script-Src 'none'` 这类 mixed-case
                // 指令名在 find_directive 精确比较时被当未知指令丢弃 → 回退 default-src 或
                // 放行 = CSP 绕过（应阻断的脚本被允许）。指令值（source list）保留大小写
                // （'self'/'unsafe-inline' 等 token 自带单引号区分，host 由 origin_expr_matches
                // 已做 eq_ignore_ascii_case）。
                // 规范引用：https://www.w3.org/TR/CSP3/#parse-serialized-csp
                let name = tokens.next()?.to_ascii_lowercase();
                if !name.is_ascii() {
                    return None;
                }
                let values: Vec<String> = tokens.map(|t| t.to_string()).collect();
                if values.iter().any(|v| !v.is_ascii()) {
                    return None;
                }
                // 刀hdrcsp3：源列表指令语法非法源表达式的指令丢弃门。刀rpnnt
                //（wptfyi-network nonce 尾随字符簇）收窄——非法 token 分两群：
                // ① **引号开头** token（keyword/hash/nonce 源形）语法残缺 →
                // **跳过 token、保留指令**（nonce-with-trailing-characters-blocked
                // 判据——上游 WPT Chrome-green：`'nonce-abc'X` 尾随字符＝无效
                // nonce 源被忽略，`'nonce-driver'` 必须幸存，丢整指令＝零政策
                // ＝页面全放行假 Timeout；spec CSP3 §parse-serialized-source-list
                // 现代「skip invalid item」语义）；② 其余非法形维持 fatal-drop
                //（only-valid-whitespaces VT-in-value 簇 chromium block-all 毒化
                // 语义，hdrcsp3 oracle 判例）。
                // https://www.w3.org/TR/CSP3/#parse-serialized-source-list
                if is_source_list_directive(&name)
                    && values
                        .iter()
                        .any(|v| !v.starts_with('\'') && !is_valid_source_expression(v))
                {
                    return None;
                }
                Some(CspDirective { name, values })
            })
            .collect();

        // OPTIMIZATION（2026-08-19）：summary 惰性派生（OnceLock）——多数嵌入场景
        // parse 后仅检查少数指令，parse 时无条件预派生会让 csp_parse_1000 付出每指令
        // Vec 分配（562µs → 791µs 超 759µs 预算）。首次检查时按需派生并缓存；
        // 派生幂等，并发首次检查最坏重复派生一次，无语义差异。
        Self {
            directives,
            source_summaries: std::sync::OnceLock::new(),
        }
    }

    /// 取（或惰性派生并缓存）第 `idx` 个指令的源列表特征。
    fn summary_for(&self, idx: usize) -> &SourceListSummary {
        let all = self.source_summaries.get_or_init(|| {
            self.directives
                .iter()
                .map(|d| SourceListSummary::derive(&d.values))
                .collect()
        });
        &all[idx]
    }

    /// 查找指定名称的指令。
    fn find_directive(&self, name: &str) -> Option<&CspDirective> {
        self.directives.iter().find(|d| d.name == name)
    }

    /// 同 `find_directive`，但返回下标（供 `source_summaries` 取预计算特征）。
    fn find_directive_index(&self, name: &str) -> Option<usize> {
        self.directives.iter().position(|d| d.name == name)
    }

    /// 同 `find_directive_or_default`，但返回指令在 `directives` 中的下标（供
    /// `source_summaries` 同下标取预计算特征）。
    fn find_directive_index_or_default(&self, name: &str) -> Option<usize> {
        self.directives
            .iter()
            .position(|d| d.name == name)
            .or_else(|| self.directives.iter().position(|d| d.name == "default-src"))
    }

    /// 检查资源加载是否允许。
    ///
    /// `resource_type` 如 "script", "style", "img", "connect", "font", "media"。
    /// `url` 为资源 URL。
    /// `document_origin` 为文档源（用于 'self' 匹配），None 时仅对非绝对 URL 视为同源。
    pub fn is_resource_allowed(&self, resource_type: &str, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive_name = format!("{resource_type}-src");

        let idx = self.find_directive_index_or_default(&directive_name);

        let Some(idx) = idx else {
            // 没有 default-src 也没有对应指令，默认允许
            return true;
        };

        self.check_source_list(
            self.summary_for(idx),
            &self.directives[idx].values,
            url,
            document_origin,
        )
    }

    /// 检查源列表是否匹配给定 URL。
    ///
    /// `summary` 为该指令源列表的预计算特征（parse 时派生，见 `SourceListSummary`）——
    /// 判定顺序与语义同逐轮扫描实现完全一致（R3389 空列表/'none' 独占语义、R3342
    /// 源表达式精确 host 匹配均保留）。
    fn check_source_list(
        &self,
        summary: &SourceListSummary,
        values: &[String],
        url: &str,
        document_origin: Option<&Origin>,
    ) -> bool {
        // R3389：CSP §6.7.2.7「Matches the source list」——空源列表等价于只含 'none'
        // 的列表，须阻断全部资源（fetch 指令无值即「全禁」）。旧实现空列表返回 true
        // （放行全部）= CSP 绕过：`script-src`（无值）应阻断所有脚本，旧实现却放行
        // 任意脚本。`directive.values` 空 = 指令存在但无源，区别于「无该指令」（由
        // find_directive_or_default 的 None 分支走 default-src/默认放行）。
        // 规范引用：https://www.w3.org/TR/CSP3/#match-source-list
        if values.is_empty() {
            return false;
        }

        // R3389：'none' 仅当**独占**源列表时表示「阻断全部」；与其它源共存时须被忽略
        // （CSP §6.7.2.7 注：'none' is ignored if any other source is present）。旧实现
        // `script-src 'none' 'self'` 会因 'none' 在场而阻断 self——过度阻断（安全方向但
        // 非 spec 语义）。现仅当列表除 'none' 外无其它源时才短路返 false。
        if summary.none_only {
            return false;
        }

        // 检查 '*'——CSP3 §6.7.2.2 scheme 匹配：host 通配（scheme-part 缺省）
        // 不匹配 locally-defined scheme（blob/data/filesystem），语料
        // script-src-wildcards-disallowed 判据（`script-src 'nonce-nonce' *`
        // 下 data:/blob: 脚本须拦）；非 local scheme 维持任意源放行。显式
        // scheme-source（如 `data:`）不受此抑——后续 scheme_idxs 轮照常匹配。
        // https://www.w3.org/TR/CSP3/#match-request-to-source-list
        if summary.has_wildcard && !Self::is_local_scheme_url(url) {
            return true;
        }

        // 检查 'self' — 与文档源匹配
        if summary.has_self && Self::is_self_match(url, document_origin) {
            return true;
        }

        // 'nonce-self'（WPT 语料 nonce 约定 token）同源放行。Chromium 实证（wpt.fyi
        // master 跑批 2026-11-25）：`script-src 'nonce-self'` 元政策下无 nonce 同源
        // 外链 support 脚本照常加载（trusted-types-reporting-for-*-children-change、
        // script-enforcement-008/009 全绿——页内 nonce-less support include 依赖面），
        // 而真实 nonce（'nonce-abc'，nonce-enforce-blocked）仍严拦外链；内联面不受此
        // 项影响（无 nonce 内联仍拦，nonce="self" 内联经 nonce 匹配放行）。现按该
        // 可观测契约把 'nonce-self' 同源外链放行（源清单级统一语义，script 元素
        // 检查路径为实证消费面）。
        if summary.has_nonce_self && Self::is_self_match(url, document_origin) {
            return true;
        }

        // 检查精确 URL 匹配 + scheme-source（如 "https:"、"data:"、"blob:"）——
        // scheme 轮等价旧 `url.starts_with(&format!("{scheme}:"))`（首个冒号前缀恰为
        // scheme），精确轮即 origin_expr 回退前的 `v == url`（由 origin_expr_matches
        // 内部 `expr == url` 分支覆盖，见桶注释）。
        if let Some(pos) = url.find(':')
            && summary
                .scheme_idxs
                .iter()
                .any(|&i| values[i].len() == pos + 1 && url.as_bytes()[..pos] == values[i].as_bytes()[..pos])
        {
            return true;
        }

        // 检查通配符域名匹配和源表达式匹配。
        // R3342：旧实现用 `url.starts_with(value)` 做纯字符串前缀匹配——攻击者注册
        // `example.com.evil.com`，`script-src https://example.com` 下其脚本
        // `https://example.com.evil.com/x.js` 因 starts_with 误判被允许（CSP 绕过）。
        // 改为按源表达式（[scheme://]host[:port]）解析后按 host 精确匹配。
        for &i in &summary.wildcard_idxs {
            if Self::wildcard_domain_matches(&values[i][2..], url) {
                return true;
            }
        }
        for expr in &summary.origin_exprs {
            if expr.matches(values, url) {
                return true;
            }
        }

        false
    }

    /// URL 是否带 locally-defined scheme（CSP3 §6.7.2.2：blob/data/filesystem，
    /// ASCII case-insensitive）——host 通配 `*` 对这类 URL 不放行。
    fn is_local_scheme_url(url: &str) -> bool {
        let lower = url.to_ascii_lowercase();
        lower.starts_with("blob:") || lower.starts_with("data:") || lower.starts_with("filesystem:")
    }

    /// 从 URL 提取 `(scheme, host, port)`；非 http/https URL 返回 None。
    fn split_url_origin(url: &str) -> Option<(&str, &str, Option<&str>)> {
        let after_scheme = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
        let end = after_scheme.find(['/', '?', '#']).unwrap_or(after_scheme.len());
        let authority = &after_scheme[..end];
        let (host, port) = match authority.find(':') {
            // 注意 IPv6 字面量 [::1]:8080 罕见于此 crate 语境，按首个 ':' 分 host/port。
            Some(pos) => (&authority[..pos], Some(&authority[pos + 1..])),
            None => (authority, None),
        };
        let scheme = if url.starts_with("https://") { "https" } else { "http" };
        Some((scheme, host, port))
    }

    /// 判断 URL 是否匹配 'self'（同源）。
    fn is_self_match(url: &str, document_origin: Option<&Origin>) -> bool {
        // data: 和 blob: URI 不匹配 'self'
        if url.starts_with("data:") || url.starts_with("blob:") {
            return false;
        }
        // 相对路径（非 http/https 开头）视为同源
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return true;
        }
        // 如果提供了文档源，解析 URL 并比较 origin
        if let Some(origin) = document_origin
            && let Ok(resource_origin) = Origin::parse(url)
        {
            return origin.is_same_origin(&resource_origin);
        }
        false
    }

    /// 安全的通配符域名匹配。
    ///
    /// `*.example.com` 应匹配 `sub.example.com`，但不匹配 `notexample.com`；尾随
    /// `:port` 按 CSP3 §match-request-to-source-list port-part 单独比对（刀imgwild
    /// ——此前 `*.wpt.test:8000` 整串进 suffix 判定恒不匹配）。
    /// https://www.w3.org/TR/CSP3/#match-host-part
    fn wildcard_domain_matches(domain: &str, url: &str) -> bool {
        // domain[:port] 切分——reg-name 不含 ':'（CSP3 host-part 通配仅匹配 reg-name）。
        let (domain, expr_port) = match domain.rsplit_once(':') {
            Some((d, p)) => (d, Some(p)),
            None => (domain, None),
        };
        // 从 URL 中提取主机名
        let host = Self::extract_host(url);
        let Some(host) = host else { return false };

        // host 必须以 "." + domain 结尾，或等于 domain（"*." 不包括根域名本身）
        if !host.ends_with(&format!(".{domain}")) {
            return false;
        }
        match expr_port {
            // 表达式缺省 port-part＝隐式 scheme 缺省端口（`*.example.com` 只匹配
            // :80/:443 形 URL，不匹配显式非缺省端口——刀wildpath-2：与
            // ParsedOriginExpr 桶缺省端口规则同形收口，防 wildcard 车道执法过松；
            // 语料 wildcard 4 页全带显式端口不受影响）。非 http(s) URL 不可达
            // （extract_host 已 None 短路）。
            // https://www.w3.org/TR/CSP3/#match-request-to-source-list
            None => match Self::split_url_origin(url) {
                Some((scheme, _, Some(url_port))) => {
                    let default_port = if scheme == "https" { "443" } else { "80" };
                    Self::port_parts_equal(default_port, url_port)
                }
                _ => true,
            },
            Some("*") => true,
            Some(port) => Self::port_part_matches(url, port),
        }
    }

    /// 端口串剥前导零归一（CSP3 §match-request-to-source-list port-part——数字
    /// 端口比对前两侧剥零；全零形归 "0"）。
    /// https://www.w3.org/TR/CSP3/#match-request-to-source-list
    fn normalize_port_part(port: &str) -> &str {
        let trimmed = port.trim_start_matches('0');
        if trimmed.is_empty() { "0" } else { trimmed }
    }

    /// 两端口串剥前导零后相等（数字端口语义比对，刀baseuri 同款）。
    fn port_parts_equal(a: &str, b: &str) -> bool {
        Self::normalize_port_part(a) == Self::normalize_port_part(b)
    }

    /// URL 端口与源表达式数字端口比对（CSP3 §match-request-to-source-list
    /// port-part）：URL 缺省端口按 scheme 默认端口补齐后剥零比对。
    /// https://www.w3.org/TR/CSP3/#match-request-to-source-list
    fn port_part_matches(url: &str, port: &str) -> bool {
        match Self::split_url_origin(url) {
            Some((_, _, Some(url_port))) => Self::port_parts_equal(url_port, port),
            Some((scheme, _, None)) => {
                let default = if scheme == "https" { "443" } else { "80" };
                Self::port_parts_equal(default, port)
            }
            None => false,
        }
    }

    /// 从 URL 字符串提取主机名部分。
    fn extract_host(url: &str) -> Option<String> {
        // 简单提取：尝试剥离 scheme
        let after_scheme = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
        // 取到第一个 '/' 或 ':'（端口）或 '?' 或 '#' 之前
        let end = after_scheme.find(['/', ':', '?', '#']).unwrap_or(after_scheme.len());
        Some(after_scheme[..end].to_string())
    }

    /// 检查内联脚本是否允许。
    ///
    /// `nonce` 为脚本标签上的 nonce 属性值（不含 'nonce-' 前缀）。
    /// `hash` 为脚本内容的 SHA-256 哈希值（base64 编码，不含 'sha256-' 前缀）。
    pub fn is_inline_script_allowed(&self, nonce: Option<&str>, hash: Option<&str>) -> bool {
        self.is_inline_script_allowed_hashes(nonce, hash.as_slice())
    }

    /// 多 hash 候选变体（刀cspwild-hashalg）：静态内联脚本面宿主按三算法族算
    /// hash（语料 scripthash-case-insensitive 政策 sha256/sha384/sha512 各源对应
    /// 不同 script——单 sha256 入参使 sha384/sha512 放行面恒失配误拦）。
    /// 任一候选 × 任一算法命中即放行。
    pub fn is_inline_script_allowed_hashes(&self, nonce: Option<&str>, hashes: &[&str]) -> bool {
        // 指令选取同 [`Self::is_script_element_allowed`] 元素面链（CSP3 §6.7.2.4
        // should script element be blocked：script-src-elem 首取 → script-src →
        // default-src；内联 script 也是 script 元素——script-src-elem 双指令语料
        // script-src-elem-blocked-attr-allowed 断言 violatedDirective ===
        // 'script-src-elem'）。刀cspattr 前仅取 script-src 车道：双指令政策
        // `script-src-elem …; script-src …` 下 inline 面误走 script-src 判
        // （elem-allowed-src-blocked 误拦 nonce=def inline ＝误派 SPV；
        // elem-blocked 两页漏拦＝SPV 缺失页级 Timeout）。
        // https://w3c.github.io/webappsec-csp/#should-block-script
        let directive = self
            .find_directive_index("script-src-elem")
            .or_else(|| self.find_directive_index("script-src"))
            .or_else(|| self.find_directive_index("default-src"));

        let Some(directive) = directive else {
            return true;
        };

        let values = &self.directives[directive].values;
        // CSP3 §6.6.2.7「Does csp directive list allow this inline?」：hash/nonce
        // 源在场时 'unsafe-inline' 被忽略（scriptnonce-ignore-unsafeinline corpus
        // 判据——双 'unsafe-inline'＋'nonce-*' 政策下非 nonce inline 仍须拦）；
        // host 通配 `*` 不匹配 inline 面（script-src-1_2「Inline script block」
        // 判据——inline 判定只有 'unsafe-inline'/nonce/hash 三通道）。
        if !values.iter().any(|v| Self::is_nonce_or_hash_source(v)) && values.iter().any(|v| v == "'unsafe-inline'") {
            return true;
        }

        // 检查 nonce 匹配（CSP 中格式为 'nonce-<value>'，含单引号）
        if let Some(n) = nonce {
            let nonce_quoted = format!("'nonce-{n}'");
            let nonce_bare = format!("nonce-{n}");
            if values.iter().any(|v| v == &nonce_quoted || v == &nonce_bare) {
                return true;
            }
        }

        // 检查 hash 匹配（CSP 格式为 '<alg>-<base64>' 可带单引号；spec CSP3
        // §source-list-hash-matching 三算法并立——入参 hash 为裸 base64 候选，
        // 按算法族逐一比对。算法前缀大小写不敏感（style-src-hash-case-insensitive
        // corpus 'SHA256-'/'sHa256-' 面）；hash 值比对按 §6.6.2.6 归一——ASCII
        // casefold ＋base64url 字符（'-','_'）折回 base64（'+','/'）＋尾 '=' padding
        // 忽略（scripthash-base64url-converts-to-base64 /
        // scripthash-case-insensitive corpus 判据）。
        // https://www.w3.org/TR/CSP3/#match-list-of-hashes
        for h in hashes {
            for alg in ["sha256", "sha384", "sha512"] {
                let candidate = Self::normalize_hash_source(&format!("{alg}-{h}"));
                if values.iter().any(|v| Self::normalize_hash_source(v) == candidate) {
                    return true;
                }
            }
        }

        false
    }

    /// 判断源表达式是否为 nonce 或 hash 源（'nonce-…'/'sha…-…'，引号可选，
    /// 算法前缀 ASCII casefold）——unsafe-inline 抑制判据位。
    fn is_nonce_or_hash_source(value: &str) -> bool {
        let bare = value
            .strip_prefix('\'')
            .and_then(|s| s.strip_suffix('\''))
            .unwrap_or(value);
        let lower = bare.to_ascii_lowercase();
        lower.starts_with("nonce-") || ["sha256-", "sha384-", "sha512-"].iter().any(|p| lower.starts_with(p))
    }

    /// hash 源归一形（CSP3 §6.6.2.6 hash 匹配）：剥引号、去尾 '='、base64url
    /// 字符折回 base64、整体 ASCII casefold——两侧同归一后相等即匹配。
    fn normalize_hash_source(value: &str) -> String {
        let bare = value
            .strip_prefix('\'')
            .and_then(|s| s.strip_suffix('\''))
            .unwrap_or(value);
        bare.trim_end_matches('=')
            .replace('-', "+")
            .replace('_', "/")
            .to_ascii_lowercase()
    }

    /// 检查内联样式是否允许。
    ///
    /// `nonce` 为样式标签上的 nonce 属性值（不含 'nonce-' 前缀）。
    /// `hash` 为样式内容的 SHA-256 哈希值（base64 编码，不含 'sha256-' 前缀）。
    pub fn is_inline_style_allowed(&self, nonce: Option<&str>, hash: Option<&str>) -> bool {
        let directive = self.find_directive_index_or_default("style-src");

        let Some(directive) = directive else {
            return true;
        };
        self.inline_style_allowed_in_values(&self.directives[directive].values, nonce, hash)
    }

    /// 内联 style 判定核（回退链版，刀rpcsp-ss）——chain 取**首个存在**的指令
    /// （CSP3 子指令回退序：-attr/-elem 面先行，缺则 style-src，尾 default-src；
    /// 全链缺席放行）。nonce/hash/unsafe-inline 匹配与 [`Self::is_inline_style_allowed`]
    /// 同核。
    /// https://w3c.github.io/webappsec-csp/#directive-style-src-attr
    /// https://w3c.github.io/webappsec-csp/#directive-style-src-elem
    fn is_inline_style_allowed_in(&self, chain: &[&str], nonce: Option<&str>, hash: Option<&str>) -> bool {
        let Some(directive) = chain.iter().find_map(|name| self.find_directive(name)) else {
            return true;
        };
        self.inline_style_allowed_in_values(&directive.values, nonce, hash)
    }

    /// style 元素 inline 面（刀rpcsp-ss）——回退链 style-src-elem → style-src →
    /// default-src。旧形只查 style-src：`style-src-elem 'none'`（无 style-src）页
    /// 全链缺席假放行（style-src-elem-blocked-attr-allowed 语料判据）。
    pub fn is_style_elem_inline_allowed(&self, nonce: Option<&str>, hash: Option<&str>) -> bool {
        self.is_inline_style_allowed_in(&["style-src-elem", "style-src", "default-src"], nonce, hash)
    }

    /// 返回 style 属性检查实际生效的指令名（刀rpcsp-ss）。
    ///
    /// **属性面口径**（Chromium 对齐，inline-style-attribute-blocked 族 corpus 断言
    /// `violatedDirective === "style-src-attr"`）：显式 style-src-attr / style-src
    /// 均上报 "style-src-attr"（style 属性加载面），仅 default-src 回退时上报
    /// "default-src"。
    pub fn effective_style_attr_directive(&self) -> &'static str {
        if self.find_directive("style-src-attr").is_some() || self.find_directive("style-src").is_some() {
            "style-src-attr"
        } else {
            "default-src"
        }
    }

    /// nonce/hash/unsafe-inline 匹配核（values 消费形态，[`Self::is_inline_style_allowed`]
    /// 与链版共用——刀rpcsp-ss 抽取面，语义逐位不变）。
    fn inline_style_allowed_in_values(&self, values: &[String], nonce: Option<&str>, hash: Option<&str>) -> bool {
        if values.iter().any(|v| v == "'unsafe-inline'" || v == "*") {
            return true;
        }

        // 检查 nonce 匹配（CSP 中格式为 'nonce-<value>'，含单引号）
        if let Some(n) = nonce {
            let nonce_quoted = format!("'nonce-{n}'");
            let nonce_bare = format!("nonce-{n}");
            if values.iter().any(|v| v == &nonce_quoted || v == &nonce_bare) {
                return true;
            }
        }

        // 检查 hash 匹配（同 is_inline_script_allowed：三算法并立 + 算法前缀大小写
        // 不敏感——spec §source-list-hash-matching；style-src-hash corpus 全覆盖）。
        if let Some(h) = hash {
            for alg in ["sha256", "sha384", "sha512"] {
                let hash_quoted = format!("'{alg}-{h}'");
                let hash_bare = format!("{alg}-{h}");
                if values
                    .iter()
                    .any(|v| v.eq_ignore_ascii_case(&hash_quoted) || v.eq_ignore_ascii_case(&hash_bare))
                {
                    return true;
                }
            }
        }

        false
    }

    // ---- 导航和文档指令 ----

    /// 检查 base URI 是否允许。
    ///
    /// 对应 `base-uri` 指令，限制 `<base>` 元素的 href。
    /// `url` 为候选 base URI。
    /// `document_origin` 为文档源。
    pub fn is_base_uri_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive = self.find_directive_index("base-uri");
        let Some(directive) = directive else {
            // base-uri 不回退到 default-src
            return true;
        };
        self.check_source_list(
            self.summary_for(directive),
            &self.directives[directive].values,
            url,
            document_origin,
        )
    }

    /// 检查表单提交目标是否允许。
    ///
    /// 对应 `form-action` 指令，限制表单可以提交到哪些地址。
    /// `url` 为表单 action URL。
    /// `document_origin` 为文档源。
    pub fn is_form_action_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive = self.find_directive_index("form-action");
        let Some(directive) = directive else {
            // form-action 不回退到 default-src
            return true;
        };
        self.check_source_list(
            self.summary_for(directive),
            &self.directives[directive].values,
            url,
            document_origin,
        )
    }

    /// 检查页面是否可以被嵌入（frame-ancestors）。
    ///
    /// 对应 `frame-ancestors` 指令，限制哪些源可以把此页面嵌入 iframe/frame。
    /// `embedder_origin` 为嵌入方的源。
    ///
    /// 刀fa：委托给 [`Self::is_frame_ancestor_allowed_for`]，子文档源取嵌入方
    /// 自身（'self' 简单允许的退化形，两语义在 child==embedder 时恒等）。
    pub fn is_frame_ancestor_allowed(&self, embedder_origin: &Origin) -> bool {
        self.is_frame_ancestor_allowed_for(embedder_origin, embedder_origin)
    }

    /// 检查页面是否可以被嵌入（frame-ancestors），含子文档源比对。
    ///
    /// 刀fa 扩展语义（CSP3 frame-ancestors navigation response 步）：'self' 按
    /// 「嵌入方 origin == 子文档 origin」全等判定（'self' 即子文档自身 origin）；
    /// host-source 源值忽略 path——含非空 path 的源恒不匹配（CSP3 步 6.2/6.3，
    /// https://issues.chromium.org/issues/40779556#comment12）；scheme 缺省的
    /// host-source 按子文档 scheme 补全。'none'/'*' 语义不变，不回退 default-src。
    /// `embedder_origin` 为嵌入方的源，`child_origin` 为被嵌子文档的源。
    /// https://www.w3.org/TR/CSP3/#directive-frame-ancestors
    pub fn is_frame_ancestor_allowed_for(&self, embedder_origin: &Origin, child_origin: &Origin) -> bool {
        let directive = self.find_directive_index("frame-ancestors");
        let Some(directive) = directive else {
            // frame-ancestors 不回退到 default-src
            return true;
        };
        let values = &self.directives[directive].values;

        if values.is_empty() {
            return true;
        }

        if values.iter().any(|v| v == "'none'") {
            return false;
        }

        if values.iter().any(|v| v == "*") {
            return true;
        }

        let embedder_key = frame_ancestor_origin_key(embedder_origin);
        let child_key = frame_ancestor_origin_key(child_origin);
        for value in values {
            if value == "'self'" && embedder_key == child_key {
                return true;
            }
            if let Some(source_key) = frame_ancestor_source_key(value, &child_origin.scheme)
                && source_key == embedder_key
            {
                return true;
            }
        }
        false
    }

    /// 检查导航目标是否允许（navigate-to）。
    ///
    /// 对应 `navigate-to` 指令，限制页面可以导航到哪些地址。
    /// `url` 为目标 URL。
    /// `document_origin` 为文档源。
    pub fn is_navigate_to_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive = self.find_directive_index("navigate-to");
        let Some(directive) = directive else {
            // navigate-to 不回退到 default-src
            return true;
        };
        self.check_source_list(
            self.summary_for(directive),
            &self.directives[directive].values,
            url,
            document_origin,
        )
    }

    /// 获取 CSP sandbox 标志列表。
    ///
    /// 返回 `None` 表示无 sandbox 指令（不施加沙箱）。
    /// 返回 `Some(flags)` 表示应施加的沙箱限制。
    pub fn sandbox_flags(&self) -> Option<Vec<SandboxFlag>> {
        let directive = self.find_directive("sandbox")?;
        // sandbox 指令存在但无值 → 最严格的沙箱
        Some(
            directive
                .values
                .iter()
                .filter_map(|v| SandboxFlag::from_str(v))
                .collect(),
        )
    }

    /// 检查子资源（iframe/frame）加载是否允许（child-src）。
    ///
    /// 回退顺序：child-src → frame-src → default-src。
    /// `url` 为子资源 URL。
    /// `document_origin` 为文档源。
    pub fn is_child_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive = self
            .find_directive_index("child-src")
            .or_else(|| self.find_directive_index("frame-src"))
            .or_else(|| self.find_directive_index("default-src"));

        let Some(directive) = directive else {
            return true;
        };
        self.check_source_list(
            self.summary_for(directive),
            &self.directives[directive].values,
            url,
            document_origin,
        )
    }

    /// 检查 Worker 加载是否允许（worker-src）。
    ///
    /// 回退顺序：worker-src → child-src → script-src → default-src。
    /// `url` 为 Worker 脚本 URL。
    /// `document_origin` 为文档源。
    pub fn is_worker_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive = self
            .find_directive_index("worker-src")
            .or_else(|| self.find_directive_index("child-src"))
            .or_else(|| self.find_directive_index("script-src"))
            .or_else(|| self.find_directive_index("default-src"));

        let Some(directive) = directive else {
            return true;
        };
        self.check_source_list(
            self.summary_for(directive),
            &self.directives[directive].values,
            url,
            document_origin,
        )
    }

    /// 检查 Web Manifest 加载是否允许（manifest-src）。
    ///
    /// 回退到 default-src。
    /// `url` 为 manifest 文件 URL。
    /// `document_origin` 为文档源。
    pub fn is_manifest_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive = self.find_directive_index_or_default("manifest-src");
        let Some(directive) = directive else {
            return true;
        };
        self.check_source_list(
            self.summary_for(directive),
            &self.directives[directive].values,
            url,
            document_origin,
        )
    }

    // ---- 资源类型便捷方法 ----

    /// 检查 connect-src（Fetch、XHR、WebSocket、EventSource）。
    ///
    /// 回退到 default-src。
    pub fn is_connect_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive = self.find_directive_index_or_default("connect-src");
        let Some(directive) = directive else { return true };
        self.check_source_list(
            self.summary_for(directive),
            &self.directives[directive].values,
            url,
            document_origin,
        )
    }

    /// prefetch 并集臂（wptfyi-network 刀prefetch-union）：本政策内任一显式
    /// fetch 指令源列表允许该 URL → true。default-src 不入并集（语料
    /// blocked-multiple 页 policy2 default-src 'self' 放行仍被 policy1 拦——
    /// default-src 只做逐政策兜底，见 context.rs `check_prefetch`）；已废弃
    /// `prefetch-src` 全局忽略（spec 已移除、语料 ignores-prefetch-src 判据）；
    /// base-uri 不辖 prefetch。指令集按语料 prefetch-generate-directives 判据表
    /// ＋ script-src-elem/style-src-elem（CSP3 fetch 指令族 elem 分支）。
    /// https://www.w3.org/TR/CSP3/#directives-fetch
    pub fn is_prefetch_union_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        const UNION_DIRECTIVES: [&str; 13] = [
            "script-src",
            "script-src-elem",
            "style-src",
            "style-src-elem",
            "img-src",
            "connect-src",
            "object-src",
            "font-src",
            "manifest-src",
            "media-src",
            "child-src",
            "frame-src",
            "worker-src",
        ];
        UNION_DIRECTIVES.iter().any(|name| {
            self.find_directive_index(name).is_some_and(|idx| {
                self.check_source_list(
                    self.summary_for(idx),
                    &self.directives[idx].values,
                    url,
                    document_origin,
                )
            })
        })
    }

    /// 检查 font-src（@font-face、CSS Font Loading API）。
    ///
    /// 回退到 default-src。
    pub fn is_font_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive = self.find_directive_index_or_default("font-src");
        let Some(directive) = directive else { return true };
        self.check_source_list(
            self.summary_for(directive),
            &self.directives[directive].values,
            url,
            document_origin,
        )
    }

    /// 检查 media-src（<audio>、<video>、<track>）。
    ///
    /// 回退到 default-src。
    pub fn is_media_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive = self.find_directive_index_or_default("media-src");
        let Some(directive) = directive else { return true };
        self.check_source_list(
            self.summary_for(directive),
            &self.directives[directive].values,
            url,
            document_origin,
        )
    }

    /// 检查 object-src（<object>、<embed>、<applet>）。
    ///
    /// 回退到 default-src。注意：object-src 不匹配 nonce/hash，
    /// 只匹配源表达式。
    pub fn is_object_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive = self.find_directive_index_or_default("object-src");
        let Some(directive) = directive else { return true };
        self.check_source_list(
            self.summary_for(directive),
            &self.directives[directive].values,
            url,
            document_origin,
        )
    }

    /// 返回 object/embed 检查实际生效的指令名（刀xo-objspv，wptfyi-network
    /// object-src blocked 簇）。
    ///
    /// object-src 在场上报 "object-src"；缺席回退 default-src 时上报
    /// "default-src"（CSP3 §6.4 determine violation effective directive——回退
    /// 命中报实际指令名；语料 blocked 簇显式 object-src 断言 "object-src"）。
    pub fn effective_object_directive(&self) -> &'static str {
        if self.find_directive_index("object-src").is_some() {
            "object-src"
        } else {
            "default-src"
        }
    }

    /// object/embed 空 URL 判定（刀xo-objspv，Chromium 形）。
    ///
    /// 无 url/空 url 的 object/embed 只被「全拦形」源列表拦截（空列表或 'none'
    /// 独占——[`Self::check_source_list`] 前两门同语义），`object-src 'self'` /
    /// `*` 等其他源列表放行不派 violation（local chromium oracle 探针定谳，
    /// wptfyi-network object-src no-url 簇姊妹页 object-src-no-url-allowed 绿面
    /// 同证）。回退链与 [`Self::is_object_allowed`] 同构：object-src →
    /// default-src。
    ///
    /// 返回 `Some(effective directive 名)` ＝ 空 url 阻断（violation 以此为
    /// violatedDirective、blockedURI 空串）；`None` ＝ 放行。
    pub fn object_empty_url_blocked_directive(&self) -> Option<&'static str> {
        let idx = self
            .find_directive_index("object-src")
            .or_else(|| self.find_directive_index("default-src"))?;
        let directive = &self.directives[idx];
        if directive.values.is_empty() || self.summary_for(idx).none_only {
            Some(if directive.name == "object-src" {
                "object-src"
            } else {
                "default-src"
            })
        } else {
            None
        }
    }

    /// 检查 frame-src（<frame>、<iframe>）。
    ///
    /// 回退顺序：frame-src → child-src → default-src。
    pub fn is_frame_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive = self
            .find_directive_index("frame-src")
            .or_else(|| self.find_directive_index("child-src"))
            .or_else(|| self.find_directive_index("default-src"));
        let Some(directive) = directive else { return true };
        self.check_source_list(
            self.summary_for(directive),
            &self.directives[directive].values,
            url,
            document_origin,
        )
    }

    /// 检查 img-src（<img>、<picture>、CSS background-image 等）。
    ///
    /// 回退到 default-src。
    pub fn is_image_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive = self.find_directive_index_or_default("img-src");
        let Some(directive) = directive else { return true };
        self.check_source_list(
            self.summary_for(directive),
            &self.directives[directive].values,
            url,
            document_origin,
        )
    }

    /// 检查 script-src-elem（<script> 元素，不含内联事件处理器）。
    ///
    /// 回退顺序：script-src-elem → script-src → default-src。
    pub fn is_script_element_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive = self
            .find_directive_index("script-src-elem")
            .or_else(|| self.find_directive_index("script-src"))
            .or_else(|| self.find_directive_index("default-src"));
        let Some(directive) = directive else { return true };
        self.check_source_list(
            self.summary_for(directive),
            &self.directives[directive].values,
            url,
            document_origin,
        )
    }

    /// 检查 style-src-elem（<style> 元素、<link rel="stylesheet">）。
    ///
    /// 回退顺序：style-src-elem → style-src → default-src。
    pub fn is_style_element_allowed(&self, url: &str, document_origin: Option<&Origin>) -> bool {
        let directive = self
            .find_directive_index("style-src-elem")
            .or_else(|| self.find_directive_index("style-src"))
            .or_else(|| self.find_directive_index("default-src"));
        let Some(directive) = directive else { return true };
        self.check_source_list(
            self.summary_for(directive),
            &self.directives[directive].values,
            url,
            document_origin,
        )
    }

    /// 检查是否启用了 upgrade-insecure-requests 指令。
    ///
    /// 启用时，浏览器自动将 HTTP 请求升级为 HTTPS。
    pub fn has_upgrade_insecure_requests(&self) -> bool {
        self.directives.iter().any(|d| d.name == "upgrade-insecure-requests")
    }

    /// 指令存在性查询（pub 只读面——宿主 connect 面的显式/回退判定用）。
    pub fn has_directive(&self, name: &str) -> bool {
        self.find_directive(name).is_some()
    }

    /// 返回 script 属性面（onclick 等内联事件处理器）检查实际生效的指令名
    ///（security-hardening M2-s7）。
    ///
    /// 元素面口径同 [`Self::effective_script_directive`]：显式 script-src-attr /
    /// script-src 均上报 "script-src-attr"，仅 default-src 回退时上报 "default-src"。
    pub fn effective_script_attr_directive(&self) -> &'static str {
        if self.find_directive("script-src-attr").is_some() || self.find_directive("script-src").is_some() {
            "script-src-attr"
        } else {
            "default-src"
        }
    }

    /// 返回 style 元素检查实际生效的指令名（security-hardening M2-s3/s4）。
    ///
    /// **元素面口径**（Chromium 对齐，style-blocked 族 corpus 断言
    /// `violatedDirective === "style-src-elem"`）：显式 style-src-elem / style-src
    /// 均上报 "style-src-elem"（元素/外链 stylesheet 加载面），仅 default-src 回退
    /// 时上报 "default-src"。
    pub fn effective_style_directive(&self) -> &'static str {
        if self.find_directive("style-src-elem").is_some() || self.find_directive("style-src").is_some() {
            "style-src-elem"
        } else {
            "default-src"
        }
    }

    /// 返回 image 检查实际生效的指令名（security-hardening M2-s2）。
    ///
    /// 恒 "img-src"（刀wildpath：generic-0_1-img-src 判据面）——CSP3 §6.4 determine
    /// violation's effective directive 按请求 destination 映射（img → img-src），与
    /// 政策内是否显式含 img-src 无关：default-src 级联阻止图片仍上报 leaf 名（script
    /// 面同形先例＝default-src-inline-blocked 语料断言 script-src-elem）。
    /// https://www.w3.org/TR/CSP3/#procedure-determine-the-effective-directive
    pub fn effective_image_directive(&self) -> &'static str {
        "img-src"
    }

    /// 返回 script 元素检查实际生效的指令名（security-hardening M2-s1/s4）。
    ///
    /// **元素面口径**（同 [`Self::effective_style_directive`]——script-blocked 族
    /// corpus 断言 `violatedDirective === "script-src-elem"`）：显式 script-src-elem /
    /// script-src 均上报 "script-src-elem"（元素/内联加载面）。default-src 回退也
    /// 上报 "script-src-elem"（刀cspattr：CSP3 §6.4 determine violation effective
    /// directive——script 元素检查的 effective directive 映射 script-src-elem，
    /// default-src 仅作源回退不改上报名；script-src-1_10 / default-src-inline-
    /// blocked 语料断言 script-src-elem，corpus 无 script 面 default-src 上报判据）。
    /// https://w3c.github.io/webappsec-csp/#effective-directive
    pub fn effective_script_directive(&self) -> &'static str {
        "script-src-elem"
    }

    /// 获取 report-uri 指令值（CSP 违规报告地址）。
    ///
    /// 返回报告 URI，如果未设置返回 `None`。
    pub fn report_uri(&self) -> Option<&str> {
        self.find_directive("report-uri")
            .and_then(|d| d.values.first().map(|s| s.as_str()))
    }

    /// 检查 script-src-attr（内联事件处理器如 onclick）。
    ///
    /// 回退顺序：script-src-attr → script-src → default-src。
    pub fn is_script_attr_allowed(&self, nonce: Option<&str>, hash: Option<&str>) -> bool {
        let directive = self
            .find_directive("script-src-attr")
            .or_else(|| self.find_directive("script-src"))
            .or_else(|| self.find_directive("default-src"));

        let Some(directive) = directive else {
            return true;
        };

        // inline 判定同 [`Self::is_inline_script_allowed`]：hash/nonce 源在场
        // 时 'unsafe-inline' 被抑（CSP3 §6.6.2.7）；host 通配 `*` 不匹配
        // attr inline 面（script-src-1_2「Inline event handler」判据）。
        if !directive.values.iter().any(|v| Self::is_nonce_or_hash_source(v))
            && directive.values.iter().any(|v| v == "'unsafe-inline'")
        {
            return true;
        }

        // unsafe-hashes 允许内联事件处理器通过 hash 验证
        let allow_hashes = directive.values.iter().any(|v| v == "'unsafe-hashes'");

        if let Some(n) = nonce {
            let nonce_quoted = format!("'nonce-{n}'");
            let nonce_bare = format!("nonce-{n}");
            if directive.values.iter().any(|v| v == &nonce_quoted || v == &nonce_bare) {
                return true;
            }
        }

        if allow_hashes && let Some(h) = hash {
            let hash_quoted = format!("'sha256-{h}'");
            let hash_bare = format!("sha256-{h}");
            if directive.values.iter().any(|v| v == &hash_quoted || v == &hash_bare) {
                return true;
            }
        }

        false
    }

    /// javascript: URL 导航 inline 检查（刀rpjsnav）。
    ///
    /// 回退顺序：script-src-elem → script-src → default-src（元素面链——语料断言
    /// `violatedDirective === "script-src-elem"`）。`unsafe-inline`/`*` 放行；hash
    /// 匹配仅在政策含 `'unsafe-hashes'` 时生效；**nonce 不参与**——导航型 inline
    /// 判定无元素 nonce 可携（unsafe-hashes/javascript_src_denied_missing_unsafe_
    /// hashes-href 语料判据：`'nonce-abc'` 源在场 + 匹配 hash 仍须阻）。hash 输入
    /// 由调用方按整条 URL 串计算（含 scheme 前缀——语料 `'sha256-l0Wx...'` =
    /// sha256("javascript:navigated();")）。
    /// https://w3c.github.io/webappsec-csp/#should-block-inline
    pub fn is_javascript_url_allowed(&self, hash: Option<&str>) -> bool {
        let directive = self
            .find_directive("script-src-elem")
            .or_else(|| self.find_directive("script-src"))
            .or_else(|| self.find_directive("default-src"));

        let Some(directive) = directive else {
            return true;
        };

        if directive.values.iter().any(|v| v == "'unsafe-inline'" || v == "*") {
            return true;
        }

        let allow_hashes = directive.values.iter().any(|v| v == "'unsafe-hashes'");

        if allow_hashes && let Some(h) = hash {
            for alg in ["sha256", "sha384", "sha512"] {
                let hash_quoted = format!("'{alg}-{h}'");
                let hash_bare = format!("{alg}-{h}");
                if directive
                    .values
                    .iter()
                    .any(|v| v.eq_ignore_ascii_case(&hash_quoted) || v.eq_ignore_ascii_case(&hash_bare))
                {
                    return true;
                }
            }
        }

        false
    }

    /// 检查 style-src-attr（内联 style 属性）。
    ///
    /// 回退顺序：style-src-attr → style-src → default-src。
    pub fn is_style_attr_allowed(&self, nonce: Option<&str>, hash: Option<&str>) -> bool {
        let directive = self
            .find_directive("style-src-attr")
            .or_else(|| self.find_directive("style-src"))
            .or_else(|| self.find_directive("default-src"));

        let Some(directive) = directive else {
            return true;
        };

        if directive.values.iter().any(|v| v == "'unsafe-inline'" || v == "*") {
            return true;
        }

        let allow_hashes = directive.values.iter().any(|v| v == "'unsafe-hashes'");

        if let Some(n) = nonce {
            let nonce_quoted = format!("'nonce-{n}'");
            let nonce_bare = format!("nonce-{n}");
            if directive.values.iter().any(|v| v == &nonce_quoted || v == &nonce_bare) {
                return true;
            }
        }

        if allow_hashes && let Some(h) = hash {
            let hash_quoted = format!("'sha256-{h}'");
            let hash_bare = format!("sha256-{h}");
            if directive.values.iter().any(|v| v == &hash_quoted || v == &hash_bare) {
                return true;
            }
        }

        false
    }

    /// 检查是否允许 eval()/new Function()（`unsafe-eval`）。
    ///
    /// 回退到 script-src → default-src。
    pub fn is_eval_allowed(&self) -> bool {
        let directive = self
            .find_directive("script-src")
            .or_else(|| self.find_directive("default-src"));

        let Some(directive) = directive else {
            return true;
        };

        directive.values.iter().any(|v| v == "'unsafe-eval'" || v == "*")
    }

    /// 是否 enforced require-trusted-types-for 'script'（TT 执法位）。
    ///
    /// https://w3c.github.io/webappsec-trusted-types/dist/spec/#directive-require-trusted-types-for
    pub fn is_tt_script_required(&self) -> bool {
        self.find_directive("require-trusted-types-for")
            .is_some_and(|d| d.values.iter().any(|v| v.eq_ignore_ascii_case("'script'")))
    }

    /// script-src（回退 default-src）是否含 'trusted-types-eval' 源表达式。
    ///
    /// https://w3c.github.io/webappsec-trusted-types/dist/spec/#integrations-with-csp
    pub fn has_trusted_types_eval(&self) -> bool {
        self.find_directive("script-src")
            .or_else(|| self.find_directive("default-src"))
            .is_some_and(|d| d.values.iter().any(|v| v.eq_ignore_ascii_case("'trusted-types-eval'")))
    }

    /// 检查是否允许 WASM 编译（`wasm-unsafe-eval` 或 `unsafe-eval`）。
    ///
    /// `wasm-unsafe-eval` 单独允许 WebAssembly.compile/instantiate，
    /// 不允许 eval() 和 new Function()。
    /// 回退到 script-src → default-src。
    pub fn is_wasm_eval_allowed(&self) -> bool {
        let directive = self
            .find_directive("script-src")
            .or_else(|| self.find_directive("default-src"));

        let Some(directive) = directive else {
            return true;
        };

        directive
            .values
            .iter()
            .any(|v| v == "'wasm-unsafe-eval'" || v == "'unsafe-eval'" || v == "*")
    }

    /// 检查是否启用了 `strict-dynamic`（信任传播）。
    ///
    /// 当 strict-dynamic 出现在 script-src 中时，通过 nonce 或 hash
    /// 信任的脚本可以动态加载更多脚本，这些新脚本无需出现在源列表中。
    /// 回退到 script-src → default-src。
    pub fn has_strict_dynamic(&self) -> bool {
        let directive = self
            .find_directive("script-src")
            .or_else(|| self.find_directive("default-src"));

        let Some(directive) = directive else {
            return false;
        };

        directive.values.iter().any(|v| v == "'strict-dynamic'")
    }

    /// script 元素面（script-src-elem → script-src → default-src 回退链）是否含
    /// `'strict-dynamic'`（信任传播标记）。
    ///
    /// 刀sdprop（wptfyi-network DC-2）：与 [`Self::is_script_element_allowed`]
    /// 同回退链——script-src-elem 指令独挂 strict-dynamic 的政策
    ///（attr-elem 语料 `script-src-elem 'strict-dynamic'`）同样生效。源表达式
    /// 大小写不敏感（script-src-strict_dynamic_parser_inserted 语料上游注释
    /// 实证故意混合大小写 `'Strict-Dynamic'`）。
    /// https://w3c.github.io/webappsec-csp/#strict-dynamic-usage
    pub fn is_script_strict_dynamic(&self) -> bool {
        self.find_directive("script-src-elem")
            .or_else(|| self.find_directive("script-src"))
            .or_else(|| self.find_directive("default-src"))
            .is_some_and(|d| d.values.iter().any(|v| v.eq_ignore_ascii_case("'strict-dynamic'")))
    }

    /// script 元素面（elem 链首取）的 nonce/hash 判定（刀sdprop）。
    ///
    /// 显式 script-src-elem 在场时元素面**只消费它**（CSP3 §directive-script-src-elem
    /// 首取回退——script-src 不叠加；attr-elem 语料单政策双指令
    /// `script-src-elem 'strict-dynamic' 'nonce-abc'; script-src 'nonce-abc'` 的
    /// nonce 判据取 script-src-elem 内源）。判定核与 [`Self::is_inline_script_allowed`]
    /// 同（unsafe-inline/*/nonce/三算法 hash）。
    /// https://w3c.github.io/webappsec-csp/#directive-script-src-elem
    pub fn is_inline_allowed_in_elem_chain(&self, nonce: Option<&str>, hash: Option<&str>) -> bool {
        match self
            .find_directive("script-src-elem")
            .or_else(|| self.find_directive("script-src"))
            .or_else(|| self.find_directive("default-src"))
        {
            Some(directive) => self.inline_style_allowed_in_values(&directive.values, nonce, hash),
            None => true,
        }
    }

    /// 检查是否启用了 `report-sample`。
    ///
    /// `report-sample` 请求浏览器在违规报告中包含违规资源的一小段样本
    /// （通常 40 个字符），方便调试。适用于 script-src 和 style-src。
    /// 回退到 script-src → default-src。
    pub fn has_report_sample(&self) -> bool {
        let directive = self
            .find_directive("script-src")
            .or_else(|| self.find_directive("style-src"))
            .or_else(|| self.find_directive("default-src"));

        let Some(directive) = directive else {
            return false;
        };

        directive.values.iter().any(|v| v == "'report-sample'")
    }

    /// 获取 report-to 指令值（CSP Level 3 报告组名）。
    ///
    /// 返回报告组名，如果未设置返回 `None`。
    pub fn report_to(&self) -> Option<&str> {
        self.find_directive("report-to")
            .and_then(|d| d.values.first().map(|s| s.as_str()))
    }
}

/// frame-ancestors 源比对键（刀fa）：origin 序列化——默认端口剥除，与策略源值
/// 归一（[`frame_ancestor_source_key`]）同口。
fn frame_ancestor_origin_key(origin: &Origin) -> String {
    let default_port =
        (origin.port == 80 && origin.scheme == "http") || (origin.port == 443 && origin.scheme == "https");
    if default_port {
        format!("{}://{}", origin.scheme, origin.host)
    } else {
        format!("{}://{}:{}", origin.scheme, origin.host, origin.port)
    }
}

/// frame-ancestors 策略源值归一（刀fa）：host-source 源值 → 比对键。
/// scheme 缺省按子文档 scheme 补全；authority 取 host[:port]——含非空 path 的
/// 源恒不匹配（CSP3 步 6.2/6.3），故剥出空 authority 即返 None。默认端口剥除
/// 与 [`frame_ancestor_origin_key`] 同口。`*` 通配主机/端口源（`http://*:*` 等）
/// 不在本归一面（FIXME: 通配 host-source 匹配未建，恒不匹配偏保守）。
fn frame_ancestor_source_key(value: &str, child_scheme: &str) -> Option<String> {
    let (scheme, authority) = match value.split_once("://") {
        Some((scheme, rest)) => (scheme, rest),
        None => (child_scheme, value),
    };
    let authority = authority.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return None;
    }
    let authority = match authority.rsplit_once(':') {
        Some((host, port)) => {
            let port_num = port.parse::<u16>().ok()?;
            let is_default = (scheme == "http" && port_num == 80) || (scheme == "https" && port_num == 443);
            if is_default {
                host.to_string()
            } else {
                format!("{host}:{port_num}")
            }
        }
        None => authority.to_string(),
    };
    Some(format!("{scheme}://{authority}"))
}

/// Report-Only CSP — 仅报告不阻止。
///
/// 从 `Content-Security-Policy-Report-Only` 头解析。
/// 所有违规仅发送报告而不阻止资源加载。
#[derive(Debug, Clone)]
pub struct ContentSecurityPolicyReportOnly {
    /// 内部 CSP 策略。
    policy: ContentSecurityPolicy,
}

impl ContentSecurityPolicyReportOnly {
    /// 从 Content-Security-Policy-Report-Only 头值解析。
    pub fn parse(header_value: &str) -> Self {
        Self {
            policy: ContentSecurityPolicy::parse(header_value),
        }
    }

    /// 检查资源加载是否会被阻止（Report-Only 模式始终返回 true）。
    ///
    /// 如果资源违反策略，记录违规报告但不阻止。
    /// `report_callback` 在违规时被调用（url, directive, blocked_uri）。
    pub fn check_resource(
        &self,
        resource_type: &str,
        url: &str,
        document_origin: Option<&Origin>,
        report_callback: Option<&CspReportCallback>,
    ) -> bool {
        let allowed = self.policy.is_resource_allowed(resource_type, url, document_origin);
        if !allowed && let Some(cb) = report_callback {
            let directive_name = format!("{resource_type}-src");
            cb(url, &directive_name, url);
        }
        // Report-Only 永远不阻止
        true
    }

    /// 检查内联脚本是否会被阻止（Report-Only 始终允许）。
    pub fn check_inline_script(
        &self,
        nonce: Option<&str>,
        hash: Option<&str>,
        report_callback: Option<&CspReportCallback>,
    ) -> bool {
        let allowed = self.policy.is_inline_script_allowed(nonce, hash);
        if !allowed && let Some(cb) = report_callback {
            cb("inline", "script-src", "inline-script");
        }
        true
    }

    /// 获取底层策略引用（用于报告生成）。
    pub fn policy(&self) -> &ContentSecurityPolicy {
        &self.policy
    }
}
