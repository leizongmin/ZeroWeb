//! 安全上下文 — 统一的资源加载安全决策门面。
//!
//! 在资源加载前统一执行 HSTS 升级、混合内容阻止和 CSP 检查。
//! WebView 和引擎通过 `SecurityContext` 做出安全的资源加载决策。

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::csp::ContentSecurityPolicy;
use crate::hsts::HstsStore;
use crate::mixed_content::{MixedContentStatus, check_mixed_content, is_mixed_content, upgrade_to_https};
use crate::origin::Origin;

/// 资源加载安全检查结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceCheckResult {
    /// 允许加载，使用原始 URL。
    Allow,
    /// 允许加载，但 URL 已被安全升级（如 HSTS HTTP→HTTPS）。
    Upgraded(String),
    /// 阻止加载（混合内容、CSP 违规等）。
    Blocked(String),
}

/// 跨所有者共享的 HSTS 存储句柄。
///
/// 真浏览器把 HSTS 态作为 per-profile 全局状态（RFC6797：动态注册对后续
/// 所有到该 host 的连接生效）；多进程 fetch 管线借该句柄让普通 tab 共享
/// 同一份动态注册，无痕 tab 保持独立存储。
pub type SharedHstsStore = Arc<Mutex<HstsStore>>;

/// 安全上下文 — 在资源加载前统一执行安全检查。
///
/// 组合了：
/// - **HSTS 存储**：自动将 HTTP 请求升级为 HTTPS
/// - **混合内容检测**：阻止/升级 HTTPS 页面上的 HTTP 资源
/// - **页面源跟踪**：跟踪当前页面源用于安全决策
///
/// 使用方式：
/// ```ignore
/// let mut ctx = SecurityContext::new();
/// ctx.set_page_origin(&page_url);
/// match ctx.check_resource_url(&resource_url, "script") {
///     ResourceCheckResult::Allow => { /* 加载 */ }
///     ResourceCheckResult::Upgraded(https_url) => { /* 使用 https_url 加载 */ }
///     ResourceCheckResult::Blocked(reason) => { /* 拒绝加载 */ }
/// }
/// ```
#[derive(Debug, Clone)]
pub struct SecurityContext {
    /// HSTS 策略存储（共享句柄——默认独享；多进程普通 tab 经
    /// [`SecurityContext::share_hsts_store`] 接入全局注册面）。
    hsts_store: SharedHstsStore,
    /// 当前页面源。
    page_origin: Option<Origin>,
    /// 文档级 CSP 政策集（security-hardening M2-s1）——meta 装配面（响应头装配后续
    /// 切片接入）。每个条目 = (解析政策, 原始政策串)；多政策并集：任一阻止即阻止
    ///（spec CSP3 §multiple-policies）。
    enforced_csp: Vec<(ContentSecurityPolicy, String)>,
}

/// CSP 违规描述（security-hardening M2-s1）：script 检查点阻止时的最小上报面，
/// 供宿主构造 `SecurityPolicyViolationEvent`（effectiveDirective/blockedURI/
/// originalPolicy 为 WPT securitypolicyviolation corpus 主断言字段）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CspViolation {
    /// 实际生效的指令名（如 "script-src" / "default-src"）。
    pub effective_directive: String,
    /// 被阻止的资源 URL；内联脚本为 "inline"。
    pub blocked_uri: String,
    /// 被违反的原始政策串。
    pub original_policy: String,
}

/// frame-src 阻止面的 blockedURI 序列化（刀fscheck）——navigation 面按 origin
/// 序列化形上报（scheme://host[:port]，default port 剥除；解析失败回落原 URL；
/// 非 http(s) 仅 scheme 名）——chromium oracle 定谳形（见 [`SecurityContext::
/// check_frame`] 注）。
fn frame_blocked_uri(resolved_url: &str) -> String {
    if resolved_url.starts_with("http://") || resolved_url.starts_with("https://") {
        match crate::origin::Origin::parse(resolved_url) {
            Ok(o) => {
                let default_port = match o.scheme.as_str() {
                    "https" => 443,
                    "http" => 80,
                    _ => 0,
                };
                if o.port != 0 && o.port != default_port {
                    format!("{}://{}:{}", o.scheme, o.host, o.port)
                } else {
                    format!("{}://{}", o.scheme, o.host)
                }
            }
            Err(_) => resolved_url.to_string(),
        }
    } else {
        resolved_url.split(':').next().unwrap_or_default().to_string()
    }
}

impl SecurityContext {
    /// 创建新的安全上下文。
    pub fn new() -> Self {
        let mut ctx = Self {
            hsts_store: Arc::new(Mutex::new(HstsStore::new())),
            page_origin: None,
            enforced_csp: Vec::new(),
        };
        ctx.load_preload_list();
        ctx
    }

    /// 装配文档级 CSP 政策集（security-hardening M2-s1）。
    ///
    /// 整组替换（导航/文档换代语义——meta 装配按文档重建）。`policy_strings` 为
    /// 原始政策串（meta content 值），解析失败的串跳过（spec：无效政策仅忽略该条）。
    pub fn set_document_csp(&mut self, policy_strings: &[String]) {
        self.enforced_csp = policy_strings
            .iter()
            .map(|s| (ContentSecurityPolicy::parse(s), s.clone()))
            .collect();
    }

    /// 清空文档级 CSP（导航到无政策文档时调用）。
    pub fn clear_document_csp(&mut self) {
        self.enforced_csp.clear();
    }

    /// 当前是否持有文档级 CSP 政策。
    pub fn has_document_csp(&self) -> bool {
        !self.enforced_csp.is_empty()
    }

    /// script 元素检查点（security-hardening M2-s1）。
    ///
    /// 多政策并集语义：任一政策阻止即返回该政策的 [`CspViolation`]；全部放行返回
    /// `None`。无文档级 CSP → 放行。
    ///
    /// - `nonce`：script 元素 nonce 属性值（不含 'nonce-' 前缀）；nonce 有效即放行
    ///   （spec：source list 中出现 nonce 源时，携带匹配 nonce 的元素不受 list 限制）。
    /// - `inline_hash`：内联脚本内容的 hash 源值（[`script_hash_sha256_base64`] 产出，
    ///   不含 'sha256-' 前缀）；外链脚本传 `None`。hash 匹配即放行（spec
    ///   §source-list-hash-matching）。
    /// - `resolved_url`：外链脚本解析后的绝对 URL；内联脚本传 `None`。
    /// - `parser_inserted`：脚本是否解析器插入（HTML parser / document.write 形
    ///   `true`；createElement('script') 等脚本 API 创建 `false`）。仅 strict-dynamic
    ///   分支消费。
    /// - `creator_trusted`：创建者脚本被允许执行（当前正在运行的经典脚本——
    ///   `document.currentScript` 非空）。仅 strict-dynamic 分支消费。
    ///
    /// 刀sdprop（wptfyi-network DC-2）：strict-dynamic 信任传播——政策 script 元素
    /// 面（script-src-elem → script-src → default-src）含 `'strict-dynamic'` 时源
    /// 表达式丢弃（spec §strict-dynamic-usage）：nonce/hash 之外，仅「非解析器插入
    /// 且创建者脚本被允许执行」的脚本放行（appendChild 传播）；'self'/host 源/
    /// 'unsafe-inline' 一律被忽略。逐政策独立判定（double-policy 语料：传播放行
    /// 政策 1 不抵消 nonce-only 政策 2 的阻断）。
    /// https://w3c.github.io/webappsec-csp/#strict-dynamic-usage
    /// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
    pub fn check_script(
        &self,
        nonce: Option<&str>,
        inline_hash: Option<&str>,
        resolved_url: Option<&str>,
        parser_inserted: bool,
        creator_trusted: bool,
    ) -> Option<CspViolation> {
        self.check_script_hashes(
            nonce,
            inline_hash.as_slice(),
            resolved_url,
            parser_inserted,
            creator_trusted,
        )
    }

    /// 多 hash 候选变体（刀cspwild-hashalg）——语义同 [`Self::check_script`]，
    /// inline hash 判定按候选列表任一命中放行（CSP3 §match-list-of-hashes）；
    /// 外链候选作 integrity 放行道（刀sridom：全部命中政策 hash 源放行，否则
    /// 回落 URL 源匹配）。
    /// https://w3c.github.io/webappsec-csp/#inline-behaviors-allowed
    /// https://w3c.github.io/webappsec-csp/#match-element-to-source-list
    pub fn check_script_hashes(
        &self,
        nonce: Option<&str>,
        inline_hashes: &[&str],
        resolved_url: Option<&str>,
        parser_inserted: bool,
        creator_trusted: bool,
    ) -> Option<CspViolation> {
        self.check_script_in(
            &self.enforced_csp,
            nonce,
            inline_hashes,
            resolved_url,
            parser_inserted,
            creator_trusted,
        )
    }

    /// 刀cspreport（wptfyi-network blob-url 继承族）：即席政策面 script 检查点
    /// ——判定链与文档级通道逐字同构，政策源换透传列表（blob/data 载荷文档
    /// 政策容器继承落 shim 槽、宿主主窗通道无该政策，jsnav3
    /// `__zwCspJsUrlAllowed` 即席解析先例同构；`__zwCspInlineScriptAllowed`
    /// 第 5 wire 参透传消费）。`policies` 条目 = (解析政策, 原始政策串)，同
    /// [`Self::enforced_csp`] 形。
    pub fn check_script_in(
        &self,
        policies: &[(ContentSecurityPolicy, String)],
        nonce: Option<&str>,
        inline_hashes: &[&str],
        resolved_url: Option<&str>,
        parser_inserted: bool,
        creator_trusted: bool,
    ) -> Option<CspViolation> {
        for (policy, original) in policies {
            if policy.is_script_strict_dynamic() {
                // nonce/hash 判定同走元素面 elem 链（显式 script-src-elem 首取，
                // script-src 不叠加——attr-elem 语料单政策双指令形）。候选任一
                // hash 命中即放行（同 match-list-of-hashes 并集语义）；空候选
                // 保持 hash=None 形 nonce 直配语义。
                let allowed = if inline_hashes.is_empty() {
                    policy.is_inline_allowed_in_elem_chain(nonce, None)
                } else {
                    inline_hashes
                        .iter()
                        .any(|h| policy.is_inline_allowed_in_elem_chain(nonce, Some(h)))
                } || (!parser_inserted && creator_trusted);
                if !allowed {
                    return Some(CspViolation {
                        effective_directive: policy.effective_script_directive().to_string(),
                        blocked_uri: resolved_url.unwrap_or("inline").to_string(),
                        original_policy: original.clone(),
                    });
                }
                continue;
            }
            let allowed = match resolved_url {
                Some(url) => {
                    // 外链：nonce 匹配不受源清单限制；integrity 放行道（刀sridom，
                    // CSP3 §match-element-to-source-list——元素 integrity 元数据
                    // 全部 parsed hash 命中政策 hash 源时放行、无须 URL 源匹配；
                    // 部分命中/空候选回落 URL 检查——crossorigin-allowed-host 语料
                    // 判据：integrity 失配不夺 URL 在场放行）；否则走
                    // script-src-elem URL 源匹配。
                    // https://w3c.github.io/webappsec-csp/#match-element-to-source-list
                    nonce.is_some_and(|n| policy.is_inline_script_allowed(Some(n), None))
                        || (!inline_hashes.is_empty()
                            && inline_hashes
                                .iter()
                                .all(|h| policy.is_inline_allowed_in_elem_chain(None, Some(h))))
                        || policy.is_script_element_allowed(url, self.page_origin.as_ref())
                }
                // 内联：nonce/hash/unsafe-inline 任一命中即放行（spec inline 判定）。
                None => policy.is_inline_script_allowed_hashes(nonce, inline_hashes),
            };
            if !allowed {
                return Some(CspViolation {
                    effective_directive: policy.effective_script_directive().to_string(),
                    blocked_uri: resolved_url.unwrap_or("inline").to_string(),
                    original_policy: original.clone(),
                });
            }
        }
        None
    }

    /// 刀rpscr（wptfyi-network report-only 静态 script 门）：RO 政策面 script 检查点
    /// ——判定链与 [`Self::check_script_in`] 逐字同构（透传复用），政策源换 RO meta
    /// 快照：`ro_policies` 为 raw 政策串列表（webview 从 delivery_html 提取，
    /// [`extract_meta_csp_report_only_policies`] 同源），逐条 parse 后走
    /// [`Self::check_script_in`] 首违规即返（img/frame RO 判定先例
    /// [`Self::check_image_report_only_with_meta_policies`] 同形）。调用方在
    /// enforce 放行后判定；违规仅上报不执法，disposition='report' 派发由调用方
    /// 负责（CSP3 §report-violation）。
    /// https://www.w3.org/TR/CSP3/#report-only
    pub fn check_script_report_only_with_meta_policies(
        &self,
        ro_policies: &[String],
        nonce: Option<&str>,
        inline_hashes: &[&str],
        resolved_url: Option<&str>,
        parser_inserted: bool,
        creator_trusted: bool,
    ) -> Option<CspViolation> {
        let parsed: Vec<(ContentSecurityPolicy, String)> = ro_policies
            .iter()
            .filter(|raw| !raw.is_empty())
            .map(|raw| (ContentSecurityPolicy::parse(raw), raw.clone()))
            .collect();
        self.check_script_in(
            &parsed,
            nonce,
            inline_hashes,
            resolved_url,
            parser_inserted,
            creator_trusted,
        )
    }

    /// image 检查点（security-hardening M2-s2）。
    ///
    /// 多政策并集语义同 [`Self::check_script`]：任一政策阻止即返回该政策的
    /// [`CspViolation`]。`resolved_url` 为解析后的绝对 URL（data: URI 原样）。
    pub fn check_image(&self, resolved_url: &str) -> Option<CspViolation> {
        for (policy, original) in &self.enforced_csp {
            if !policy.is_image_allowed(resolved_url, self.page_origin.as_ref()) {
                return Some(CspViolation {
                    effective_directive: policy.effective_image_directive().to_string(),
                    blocked_uri: resolved_url.to_string(),
                    original_policy: original.clone(),
                });
            }
        }
        None
    }

    /// img-src 检查＋运行期 meta 政策并集（刀xo-pageshow，wptfyi-network）——本地
    /// scheme 帧（blob/data/srcdoc）文档自有 `<meta http-equiv>` 政策（CSP 继承
    /// 语料 hop2 形：payload 携 meta img-src 'none' 即该帧生效策略）在宿主
    /// `enforced_csp` 交付快照之外（CSP3 §meta-element：meta 插入即解析生效），
    /// shim settle 臂扫描现行帧 meta 政策随回调传入，此处逐条 parse 并入并集判
    ///（任一阻止即阻止；快照政策照判——并集语义同
    /// [`Self::check_frame_with_meta_policies`]）。
    ///
    /// `own_only`（刀jspoltgt，wptfyi-network inheritance-from-initiator）：
    /// 自有容器帧（网络交付/javascript: 完成值保留 target 政策容器）置 true
    /// 跳过宿主 `enforced_csp` 前置判——CSP3 策略容器语义：非本地 scheme 帧
    /// 容器自带，顶页政策不外溢（CSP3 §policy-containers；shim 刀docwfr
    /// 「顶页政策不得外溢到网络帧」同一意图的宿主侧收口）。
    /// https://www.w3.org/TR/CSP3/#meta-element
    pub fn check_image_with_meta_policies(
        &self,
        resolved_url: &str,
        meta_policies: &[String],
        own_only: bool,
    ) -> Option<CspViolation> {
        if !own_only && let Some(v) = self.check_image(resolved_url) {
            return Some(v);
        }
        let origin = self.page_origin.as_ref();
        for raw in meta_policies {
            if raw.is_empty() {
                continue;
            }
            let policy = ContentSecurityPolicy::parse(raw);
            if !policy.is_image_allowed(resolved_url, origin) {
                return Some(CspViolation {
                    effective_directive: policy.effective_image_directive().to_string(),
                    blocked_uri: resolved_url.to_string(),
                    original_policy: raw.clone(),
                });
            }
        }
        None
    }

    /// object/embed（object-src）检查＋运行期 meta 政策并集（刀xo-objspv，
    /// wptfyi-network object-src blocked 簇——主窗静态 object/embed settle 扫描
    /// 臂专用；meta 政策并集语义同 [`Self::check_image_with_meta_policies`]：
    /// 任一阻止即阻止，violation 取命中政策的命中指令）。
    /// https://www.w3.org/TR/CSP3/#directive-object-src
    pub fn check_object_with_meta_policies(
        &self,
        resolved_url: &str,
        meta_policies: &[String],
    ) -> Option<CspViolation> {
        for (policy, original) in &self.enforced_csp {
            if !policy.is_object_allowed(resolved_url, self.page_origin.as_ref()) {
                return Some(CspViolation {
                    effective_directive: policy.effective_object_directive().to_string(),
                    blocked_uri: resolved_url.to_string(),
                    original_policy: original.clone(),
                });
            }
        }
        let origin = self.page_origin.as_ref();
        for raw in meta_policies {
            if raw.is_empty() {
                continue;
            }
            let policy = ContentSecurityPolicy::parse(raw);
            if !policy.is_object_allowed(resolved_url, origin) {
                return Some(CspViolation {
                    effective_directive: policy.effective_object_directive().to_string(),
                    blocked_uri: resolved_url.to_string(),
                    original_policy: raw.clone(),
                });
            }
        }
        None
    }

    /// object/embed 空 URL 判定＋meta 政策并集（刀xo-objspv，Chromium 形——空
    /// url 只被全拦形源列表拦，blockedURI 恒空串；判定语义见
    /// [`ContentSecurityPolicy::object_empty_url_blocked_directive`]，政策并集
    /// 语义同 [`Self::check_object_with_meta_policies`]）。
    pub fn check_object_empty_url_with_meta_policies(&self, meta_policies: &[String]) -> Option<CspViolation> {
        for (policy, original) in &self.enforced_csp {
            if let Some(dir) = policy.object_empty_url_blocked_directive() {
                return Some(CspViolation {
                    effective_directive: dir.to_string(),
                    blocked_uri: String::new(),
                    original_policy: original.clone(),
                });
            }
        }
        for raw in meta_policies {
            if raw.is_empty() {
                continue;
            }
            let policy = ContentSecurityPolicy::parse(raw);
            if let Some(dir) = policy.object_empty_url_blocked_directive() {
                return Some(CspViolation {
                    effective_directive: dir.to_string(),
                    blocked_uri: String::new(),
                    original_policy: raw.clone(),
                });
            }
        }
        None
    }

    /// img-src report-only 判定（刀uir-imgro，wptfyi-network
    /// img-src-redirect-upgrade-reporting 簇——sidecar
    /// `Content-Security-Policy-Report-Only` 经 meta 转注入（runner 载荷通道），
    /// RO 政策对 img 请求 URL 做**与 enforce 同构的判定**但不阻止装载——返回
    /// 首个违规政策的 violation 供 shim 以 disposition='report' 派发
    ///（CSP3 §report-violation：RO 政策违规只上报不执法）。RO 列表独立判——
    /// 不与 enforce 快照混并（同 [`Self::check_frame_report_only_with_meta_policies`]
    /// 口径）。重定向 hop 臂携原始 request URL 作 blockedURI 上报（语义收口在
    /// 宿主回调第 4 参 report override，shim 逐跳传入）。
    /// https://www.w3.org/TR/CSP3/#report-only
    pub fn check_image_report_only_with_meta_policies(
        &self,
        resolved_url: &str,
        ro_policies: &[String],
    ) -> Option<CspViolation> {
        let origin = self.page_origin.as_ref();
        for raw in ro_policies {
            if raw.is_empty() {
                continue;
            }
            let policy = ContentSecurityPolicy::parse(raw);
            if !policy.is_image_allowed(resolved_url, origin) {
                return Some(CspViolation {
                    effective_directive: policy.effective_image_directive().to_string(),
                    blocked_uri: resolved_url.to_string(),
                    original_policy: raw.clone(),
                });
            }
        }
        None
    }

    /// base-uri 检查点（刀baseuri）——`<base href>` 文档基 URL 车道。
    ///
    /// 多政策并集语义同 [`Self::check_image`]。`base-uri` 不回退 default-src
    ///（[`CspPolicy::is_base_uri_allowed`] 无指令即放行）；blockedURI 为候选基
    /// URL 解析后绝对形（语料 base-uri-deny 断言 `https://www2.wpt.test:8000/` 全形）。
    /// https://www.w3.org/TR/CSP3/#directive-base-uri
    pub fn check_base_uri(&self, resolved_url: &str) -> Option<CspViolation> {
        for (policy, original) in &self.enforced_csp {
            if !policy.is_base_uri_allowed(resolved_url, self.page_origin.as_ref()) {
                return Some(CspViolation {
                    effective_directive: "base-uri".to_string(),
                    blocked_uri: resolved_url.to_string(),
                    original_policy: original.clone(),
                });
            }
        }
        None
    }

    /// style 元素检查点（security-hardening M2-s3）。
    ///
    /// 多政策并集语义同 [`Self::check_script`]。inline `<style>`：`nonce` 为元素
    /// nonce 属性值、`inline_hash` 为内容 sha256-base64（[`script_hash_sha256_base64`]
    /// 产出——hash 算法族同源）、外链 URL 传 `resolved_url`；`unsafe-inline` /
    /// nonce / hash 任一命中即放行，外链走 style-src-elem 源匹配。
    pub fn check_style(
        &self,
        nonce: Option<&str>,
        inline_hash: Option<&str>,
        resolved_url: Option<&str>,
    ) -> Option<CspViolation> {
        for (policy, original) in &self.enforced_csp {
            let allowed = match resolved_url {
                Some(url) => {
                    // 刀rpcsp-ss：URL 臂 nonce 放行改 elem 面（link sheet = 元素加载
                    // 身份——style-src nonce 源放行，nonce-allowed 语料判据）。
                    nonce.is_some_and(|n| policy.is_style_elem_inline_allowed(Some(n), None))
                        || policy.is_style_element_allowed(url, self.page_origin.as_ref())
                }
                // 刀rpcsp-ss：inline 臂改 elem 链（style-src-elem → style-src →
                // default-src——`style-src-elem 'none'` 无 style-src 页旧形假放行）。
                None => policy.is_style_elem_inline_allowed(nonce, inline_hash),
            };
            if !allowed {
                return Some(CspViolation {
                    effective_directive: policy.effective_style_directive().to_string(),
                    blocked_uri: resolved_url.unwrap_or("inline").to_string(),
                    original_policy: original.clone(),
                });
            }
        }
        None
    }

    /// style 属性检查点（刀rpcsp-ss）——parse 期 `style="..."` 门（attr 面）。
    ///
    /// 复用 [`CspPolicy::is_style_attr_allowed`]（回退链 style-src-attr → style-src
    /// → default-src；attr 值 hash 需 'unsafe-hashes' 源——调用方按 CSP3 §6.6.2.6
    /// 传属性值原文 sha256（unsafe-hashes/style_attribute_allowed 语料判据：hash +
    /// 'unsafe-hashes' 在场放行，缺一即 block））；blockedURI 恒 "inline"（Chromium
    /// 对齐——attr 违规无 URL 源）。
    /// https://w3c.github.io/webappsec-csp/#directive-style-src-attr
    pub fn check_style_attr(&self, attr_hash: Option<&str>) -> Option<CspViolation> {
        for (policy, original) in &self.enforced_csp {
            if !policy.is_style_attr_allowed(None, attr_hash) {
                return Some(CspViolation {
                    effective_directive: policy.effective_style_attr_directive().to_string(),
                    blocked_uri: "inline".to_string(),
                    original_policy: original.clone(),
                });
            }
        }
        None
    }

    /// style 元素检查点——多算法 hash 族形态（security-hardening M2-s3）。
    ///
    /// 与 [`Self::check_style`] 同语义，但 inline 判定对 `inline_hashes` 中**任一**
    /// hash 源命中即放行（sha256/sha384/sha512 并立——spec
    /// §source-list-hash-matching；style-src-hash-allowed corpus 一政策各算法一枚
    /// 对应不同元素内容）。
    pub fn check_style_hashes(
        &self,
        nonce: Option<&str>,
        inline_hashes: &[String],
        resolved_url: Option<&str>,
    ) -> Option<CspViolation> {
        for (policy, original) in &self.enforced_csp {
            let allowed = match resolved_url {
                // 刀rpcsp-ss：两臂均改 elem 链（语义同 check_style 注记）。
                Some(url) => {
                    nonce.is_some_and(|n| policy.is_style_elem_inline_allowed(Some(n), None))
                        || policy.is_style_element_allowed(url, self.page_origin.as_ref())
                }
                None => {
                    policy.is_style_elem_inline_allowed(nonce, None)
                        || inline_hashes
                            .iter()
                            .any(|h| policy.is_style_elem_inline_allowed(None, Some(h)))
                }
            };
            if !allowed {
                return Some(CspViolation {
                    effective_directive: policy.effective_style_directive().to_string(),
                    blocked_uri: resolved_url.unwrap_or("inline").to_string(),
                    original_policy: original.clone(),
                });
            }
        }
        None
    }

    /// connect-src 检查点（security-hardening M2-s5）——fetch/XHR/beacon/eventsource
    /// 统一桥（shim fetch → `__zw_fetch`）。
    ///
    /// 指令口径：显式 connect-src 上报 "connect-src"（connect 面无 -elem 子分——
    /// corpus 断言裸 connect-src），仅 default-src 回退时上报 "default-src"。
    pub fn check_connect(&self, resolved_url: &str) -> Option<CspViolation> {
        for (policy, original) in &self.enforced_csp {
            // 无 connect-src 且无 default-src → 无政策约束放行。
            if !policy.has_directive("connect-src") && !policy.has_directive("default-src") {
                continue;
            }
            if !policy.is_connect_allowed(resolved_url, self.page_origin.as_ref()) {
                return Some(CspViolation {
                    effective_directive: if policy.has_directive("connect-src") {
                        "connect-src".to_string()
                    } else {
                        "default-src".to_string()
                    },
                    blocked_uri: resolved_url.to_string(),
                    original_policy: original.clone(),
                });
            }
        }
        None
    }

    /// prefetch 检查点（wptfyi-network 刀prefetch-union）——`<link rel=prefetch>`
    /// 取回门。语义与常规 fetch 门不同（resource-hints 语料全簇判据＋本地
    /// chromium oracle 佐证 evidence/xmsp19/oracle-pf/）：
    /// 1. 并集臂——任一政策的任一显式 fetch 指令允许该 URL → 放行（跨政策并
    ///    集；conflicting-permissive 页 policy1 img-src * 压过 policy2 img-src
    ///    'none'，chromium pf-d 同证）。指令集见 csp.rs
    ///    [`ContentSecurityPolicy::is_prefetch_union_allowed`]。
    /// 2. 兜底臂——并集臂未命中时逐政策走 connect-src/default-src 标准判定，
    ///    任一政策阻止即拦（blocked-by-default 族、blocked-multiple 页 policy1
    ///    default-src 'unsafe-inline' 拦过 policy2 default-src 'self'，chromium
    ///    pf-e 同证）。
    ///
    /// 上报口径同 [`Self::check_connect`]（显式 connect-src → "connect-src"，
    /// 否则 "default-src"）；并集臂命中放行无 violation 面。
    pub fn check_prefetch(&self, resolved_url: &str) -> Option<CspViolation> {
        for (policy, _) in &self.enforced_csp {
            if policy.is_prefetch_union_allowed(resolved_url, self.page_origin.as_ref()) {
                return None;
            }
        }
        for (policy, original) in &self.enforced_csp {
            // 无 connect-src 且无 default-src → 无政策约束放行。
            if !policy.has_directive("connect-src") && !policy.has_directive("default-src") {
                continue;
            }
            if !policy.is_connect_allowed(resolved_url, self.page_origin.as_ref()) {
                return Some(CspViolation {
                    effective_directive: if policy.has_directive("connect-src") {
                        "connect-src".to_string()
                    } else {
                        "default-src".to_string()
                    },
                    blocked_uri: resolved_url.to_string(),
                    original_policy: original.clone(),
                });
            }
        }
        None
    }

    /// media 检查点（刀rpcsp-media）——<audio>/<video>/<track> 资源装载门。
    ///
    /// 多政策并集语义同 [`Self::check_script`]：任一政策阻止即返回该政策的
    /// [`CspViolation`]。指令口径：显式 media-src 上报 "media-src"，仅 default-src
    /// 回退时上报 "default-src"。blockedURI 按 CSP3 §6.7.2「report the violation」
    /// 形：http(s) 请求上报完整 URL，非 http(s) scheme（data:/blob: 等）仅上报
    /// scheme 名（media-src 语料 blockedURI 断言 data/blob 裸 scheme 面）。
    pub fn check_media(&self, resolved_url: &str) -> Option<CspViolation> {
        for (policy, original) in &self.enforced_csp {
            // 无 media-src 且无 default-src → 无政策约束放行。
            if !policy.has_directive("media-src") && !policy.has_directive("default-src") {
                continue;
            }
            if !policy.is_media_allowed(resolved_url, self.page_origin.as_ref()) {
                // CSP3 §6.7.2：violation 的 blockedURI——http(s) 请求上报完整 URL，
                // 其余 scheme 仅上报 scheme 名（去冒号）。
                // https://www.w3.org/TR/CSP3/#report-violation
                let blocked_uri = if resolved_url.starts_with("http://") || resolved_url.starts_with("https://") {
                    resolved_url.to_string()
                } else {
                    resolved_url.split(':').next().unwrap_or_default().to_string()
                };
                return Some(CspViolation {
                    effective_directive: if policy.has_directive("media-src") {
                        "media-src".to_string()
                    } else {
                        "default-src".to_string()
                    },
                    blocked_uri,
                    original_policy: original.clone(),
                });
            }
        }
        None
    }

    /// frame-src 单政策判定通用形（刀fscheck/fsredirect：enforce 快照、enforce
    /// meta、report-only 三判定面共用）。无 frame-src/child-src/default-src 的
    /// 政策不约束返回 None（源匹配回退序 frame-src → child-src → default-src 见
    /// [`ContentSecurityPolicy::is_frame_allowed`]）；blockedURI 为 **origin 序列化
    /// 形**（scheme://host[:port]，default port 剥除；local scheme 仅 scheme 名）——
    /// chromium oracle 定谳（2026-12-24，headless file: 页 frame-src 政策 blocked
    /// 帧实测 blockedURI=`https://www1.wpt.test:8444` 无 path，语料
    /// frame-src-blocked-path-matching 案 2/3 断言同形）。
    /// https://www.w3.org/TR/CSP3/#directive-frame-src
    fn frame_violation_for_policy(
        policy: &ContentSecurityPolicy,
        original: &str,
        resolved_url: &str,
        origin: Option<&Origin>,
    ) -> Option<CspViolation> {
        if !policy.has_directive("frame-src")
            && !policy.has_directive("child-src")
            && !policy.has_directive("default-src")
        {
            return None;
        }
        if !policy.is_frame_allowed(resolved_url, origin) {
            return Some(CspViolation {
                effective_directive: if policy.has_directive("frame-src") {
                    "frame-src".to_string()
                } else if policy.has_directive("child-src") {
                    "child-src".to_string()
                } else {
                    "default-src".to_string()
                },
                blocked_uri: frame_blocked_uri(resolved_url),
                original_policy: original.to_string(),
            });
        }
        None
    }

    /// frame-src 导航检查点（刀fscheck，wptfyi-network）——子 navigable 装载车道
    ///（iframe/frame 元素 src 引发的导航；shim `_zwLoadIframeEntry` 臂经宿主回调
    /// `__zwCspFrameSrcCheck` 调本检查）。
    ///
    /// 多政策并集语义同 [`Self::check_media`]。
    /// https://www.w3.org/TR/CSP3/#directive-frame-src
    pub fn check_frame(&self, resolved_url: &str) -> Option<CspViolation> {
        for (policy, original) in &self.enforced_csp {
            if let Some(v) = Self::frame_violation_for_policy(policy, original, resolved_url, self.page_origin.as_ref())
            {
                return Some(v);
            }
        }
        None
    }

    /// frame-src 检查＋运行期 meta 政策并集（刀fscheck：`frame-src-same-document-meta`
    /// 语料面——动态插入 head 的 `<meta http-equiv>` 政策在宿主 `enforced_csp`
    /// 交付时快照之外（CSP3 §meta-element：meta 插入即解析生效），shim 检查臂
    /// 扫描现行 meta 政策随回调传入，此处逐条 parse 并入并集判——任一阻止即
    /// 阻止；快照政策先行照判（多政策并集语义同 [`Self::check_frame`]）。
    /// https://www.w3.org/TR/CSP3/#meta-element
    pub fn check_frame_with_meta_policies(&self, resolved_url: &str, meta_policies: &[String]) -> Option<CspViolation> {
        if let Some(v) = self.check_frame(resolved_url) {
            return Some(v);
        }
        let origin = self.page_origin.as_ref();
        for raw in meta_policies {
            if raw.is_empty() {
                continue;
            }
            if let Some(v) =
                Self::frame_violation_for_policy(&ContentSecurityPolicy::parse(raw), raw, resolved_url, origin)
            {
                return Some(v);
            }
        }
        None
    }

    /// frame-src report-only 判定（刀fsredirect：`frame-src-redirect.html` 语料面——
    /// sidecar `Content-Security-Policy-Report-Only` 经 meta 转注入（runner 载荷
    /// 通道），RO 政策对导航 URL 做**与 enforce 同构的并集判定**但不阻止装载——
    /// 返回首个阻止政策的 violation 供 shim 以 disposition='report' 派发
    ///（CSP3 §report-violation：RO 政策违规只上报不执法）。RO 列表独立判——
    /// 不与 enforce 快照/meta 混并（两政策面 disposition 不同，violation 各自
    /// 持自己的 originalPolicy）。
    /// https://www.w3.org/TR/CSP3/#report-only
    pub fn check_frame_report_only_with_meta_policies(
        &self,
        resolved_url: &str,
        ro_policies: &[String],
    ) -> Option<CspViolation> {
        let origin = self.page_origin.as_ref();
        for raw in ro_policies {
            if raw.is_empty() {
                continue;
            }
            if let Some(v) =
                Self::frame_violation_for_policy(&ContentSecurityPolicy::parse(raw), raw, resolved_url, origin)
            {
                return Some(v);
            }
        }
        None
    }

    /// eval 面（security-hardening M2-s6）：多政策并集语义——**任一政策禁止 eval
    /// 即禁止**（spec：eval 需全部政策允许）。全部允许 → None，否则返回首个禁止
    /// 政策的 [`CspViolation`]（blockedURI="eval" 口径，effectiveDirective 为该政策
    /// 的 script-src/default-src——eval 面无 -elem 子分）。
    /// 刀rpcsp-tt2（wptfyi-network（二十六）根 B）：'trusted-types-eval' 豁免——
    /// TT 执法页（任一 enforced 政策含 require-trusted-types-for 'script'），含
    /// 'trusted-types-eval' 表达式的政策不判 eval-blocked：串编译经 TT 门（shim
    /// 侧 default policy 转换）后放行，host 快照免位＝Function Proxy 半边不装、
    /// eval 决策回调恒 '0'。非执法页（'trusted-types-eval' 单独在场）不豁免——
    /// 语料 script-src-trusted_types_eval_without/report_only 双页判据面。
    /// https://w3c.github.io/webappsec-trusted-types/dist/spec/#eval-dom
    pub fn eval_violation(&self) -> Option<CspViolation> {
        let tt_enforced = self.enforced_csp.iter().any(|(p, _)| p.is_tt_script_required());
        for (policy, original) in &self.enforced_csp {
            if !policy.is_eval_allowed() && !(tt_enforced && policy.has_trusted_types_eval()) {
                return Some(CspViolation {
                    effective_directive: if policy.has_directive("script-src") {
                        "script-src".to_string()
                    } else {
                        "default-src".to_string()
                    },
                    blocked_uri: "eval".to_string(),
                    original_policy: original.clone(),
                });
            }
        }
        None
    }

    /// script 属性面检查点（security-hardening M2-s7）——onclick 等内联事件处理器
    ///（shim 处理器求值统一桥，eval/Function 包装的 attr 放行语义）。
    ///
    /// `handler_code` 为处理器内容**原文**（spec：hash 对属性值逐字节计算，不 trim）。
    /// unsafe-hashes / unsafe-inline / nonce 语义经 [`ContentSecurityPolicy::
    /// is_script_attr_allowed`]。指令面：显式 script-src-attr / script-src 上报
    /// "script-src-attr"，仅 default-src 回退时上报 "default-src"。
    pub fn check_script_attr(&self, handler_code: &str) -> Option<CspViolation> {
        let hash = crate::csp::script_hash_sha256_base64(handler_code);
        for (policy, original) in &self.enforced_csp {
            // 无 script-src-attr 且无 script-src 且无 default-src → 无政策约束放行。
            if !policy.has_directive("script-src-attr")
                && !policy.has_directive("script-src")
                && !policy.has_directive("default-src")
            {
                continue;
            }
            if !policy.is_script_attr_allowed(None, Some(&hash)) {
                return Some(CspViolation {
                    effective_directive: policy.effective_script_attr_directive().to_string(),
                    blocked_uri: "inline".to_string(),
                    original_policy: original.clone(),
                });
            }
        }
        None
    }

    /// javascript: URL 导航检查点（刀rpjsnav）。
    ///
    /// 多政策并集语义同 [`Self::check_script`]：任一政策阻止即返回该政策的
    /// [`CspViolation`]；无文档级 CSP → 放行。`url` 为 javascript: URL 串**原文**
    /// （hash 输入＝整条 URL 含 scheme 前缀——语料判据 'sha256-l0Wx...' =
    /// sha256("javascript:navigated();")）；`unsafe-inline`/`'unsafe-hashes'`+hash
    /// 语义经 [`ContentSecurityPolicy::is_javascript_url_allowed`]（nonce 不适用
    /// 导航面）。blockedURI 恒 "inline"（导航型 inline 判定无 URL 源——语料断言
    /// `blockedURI === 'inline'`）；directive 上报 [`ContentSecurityPolicy::
    /// effective_script_directive`]（script-src-elem 口径——语料断言面）。
    /// https://w3c.github.io/webappsec-csp/#should-block-inline
    pub fn check_javascript_url(&self, url: &str) -> Option<CspViolation> {
        let hash = crate::csp::script_hash_sha256_base64(url);
        for (policy, original) in &self.enforced_csp {
            if !policy.is_javascript_url_allowed(Some(&hash)) {
                return Some(CspViolation {
                    effective_directive: policy.effective_script_directive().to_string(),
                    blocked_uri: "inline".to_string(),
                    original_policy: original.clone(),
                });
            }
        }
        None
    }

    /// 设置当前页面源（用于混合内容检测和 CSP）。
    pub fn set_page_origin(&mut self, url: &str) {
        self.page_origin = Origin::parse(url).ok();
    }

    /// 获取当前页面源的引用。
    pub fn page_origin(&self) -> Option<&Origin> {
        self.page_origin.as_ref()
    }

    /// 清除页面源（导航到新页面时调用）。
    pub fn clear_page_origin(&mut self) {
        self.page_origin = None;
    }

    /// 从响应头注册 HSTS 策略。
    ///
    /// 在收到 HTTPS 响应时调用，解析 `Strict-Transport-Security` 头并注册。
    /// 返回 `true` 表示成功解析并注册。
    pub fn register_hsts(&mut self, host: &str, header_value: &str) -> bool {
        self.hsts().register_from_header(host, header_value)
    }

    /// 清理过期的 HSTS 记录。
    pub fn cleanup_hsts(&mut self) -> usize {
        self.hsts().cleanup_expired()
    }

    /// 检查资源 URL 是否可以安全加载。
    ///
    /// 执行以下检查（按顺序）：
    /// 1. HSTS 升级 — 如果目标域名在 HSTS 存储中，HTTP→HTTPS
    /// 2. 混合内容检测 — 如果页面源是 HTTPS，检查资源是否为 HTTP
    ///    - Blockable 类型（script/style/connect/font 等）→ 阻止
    ///    - OptionallyBlockable 类型（img/audio/video 等）→ 自动升级
    ///
    /// `url` 为资源 URL。
    /// `resource_type` 为资源类型（如 "script", "img", "style", "connect", "font", "media"）。
    pub fn check_resource_url(&mut self, url: &str, resource_type: &str) -> ResourceCheckResult {
        // 阶段 1: HSTS 升级
        if let Some(upgraded) = self.hsts().should_upgrade(url) {
            // HSTS 升级：HTTP → HTTPS
            // 升级后继续检查混合内容（使用升级后的 URL）
            return self.check_mixed_content_stage(&upgraded, resource_type, true);
        }

        // 阶段 2: 混合内容检测
        self.check_mixed_content_stage(url, resource_type, false)
    }

    /// 混合内容检查阶段。
    fn check_mixed_content_stage(&self, url: &str, resource_type: &str, already_upgraded: bool) -> ResourceCheckResult {
        let Some(ref page_origin) = self.page_origin else {
            // 无页面源，无法判断混合内容，允许加载
            if already_upgraded {
                return ResourceCheckResult::Upgraded(url.to_string());
            }
            return ResourceCheckResult::Allow;
        };

        // 如果页面不是 HTTPS，无需检查混合内容
        if !page_origin.is_secure() {
            if already_upgraded {
                return ResourceCheckResult::Upgraded(url.to_string());
            }
            return ResourceCheckResult::Allow;
        }

        // 检查是否为混合内容
        if !is_mixed_content(page_origin, url) {
            if already_upgraded {
                return ResourceCheckResult::Upgraded(url.to_string());
            }
            return ResourceCheckResult::Allow;
        }

        // 是混合内容 — 根据类型决定处理方式
        let status = check_mixed_content(page_origin, url, resource_type);
        match status {
            MixedContentStatus::Blockable => ResourceCheckResult::Blocked(format!(
                "Mixed content blocked: {resource_type} resource {url} on secure page"
            )),
            MixedContentStatus::OptionallyBlockable => {
                // 可升级类型 — 自动升级为 HTTPS
                if let Some(upgraded) = upgrade_to_https(url) {
                    // 混合内容自动升级
                    ResourceCheckResult::Upgraded(upgraded)
                } else {
                    // 无法升级（不应发生，因为已经确认是 http:// 开头）
                    ResourceCheckResult::Blocked(format!("Mixed content: cannot upgrade {url}"))
                }
            }
            MixedContentStatus::NotMixedContent => {
                // is_mixed_content 返回 true 但 check_mixed_content 返回 NotMixedContent
                // 不应发生，但安全起见允许
                if already_upgraded {
                    return ResourceCheckResult::Upgraded(url.to_string());
                }
                ResourceCheckResult::Allow
            }
        }
    }

    /// 加载 HSTS 预加载列表（常见域名）。
    ///
    /// 这些域名的 HSTS 策略被内置到浏览器中，
    /// 不需要等待首次 HTTPS 响应头即可自动升级。
    fn load_preload_list(&mut self) {
        let preload_entries: &[(&str, u64, bool)] = &[
            // 主要 CDN 和云服务
            ("cloudflare.com", 31536000, true),
            ("amazonaws.com", 31536000, false),
            ("googleapis.com", 31536000, true),
            ("github.com", 31536000, true),
            ("githubusercontent.com", 31536000, false),
            // 主要社交媒体和通信
            ("facebook.com", 31536000, true),
            ("twitter.com", 31536000, true),
            ("x.com", 31536000, true),
            ("linkedin.com", 31536000, true),
            ("reddit.com", 31536000, true),
            ("discord.com", 31536000, true),
            ("slack.com", 31536000, true),
            ("telegram.org", 31536000, true),
            ("whatsapp.com", 31536000, true),
            // 主要搜索引擎和工具
            ("google.com", 31536000, true),
            ("google.co.jp", 31536000, true),
            ("google.co.uk", 31536000, true),
            ("bing.com", 31536000, true),
            ("duckduckgo.com", 31536000, true),
            ("wikipedia.org", 31536000, true),
            ("mozilla.org", 31536000, true),
            // 主要开发平台
            ("npmjs.com", 31536000, true),
            ("pypi.org", 31536000, true),
            ("crates.io", 31536000, true),
            ("stackoverflow.com", 31536000, true),
            ("gitlab.com", 31536000, true),
            ("bitbucket.org", 31536000, true),
            // 主要云和 SaaS
            ("microsoft.com", 31536000, true),
            ("apple.com", 31536000, true),
            ("amazon.com", 31536000, true),
            ("azure.com", 31536000, true),
            ("digitalocean.com", 31536000, true),
            ("heroku.com", 31536000, true),
            ("vercel.com", 31536000, true),
            ("netlify.com", 31536000, true),
            ("cloudfront.net", 31536000, true),
            ("fastly.net", 31536000, true),
            // 安全和身份
            ("letsencrypt.org", 31536000, true),
            ("github.io", 31536000, true),
            ("pages.dev", 31536000, true),
        ];

        for &(host, max_age, include_subdomains) in preload_entries {
            self.hsts().register(
                host,
                crate::hsts::HstsDirective {
                    max_age,
                    include_subdomains,
                    // 预加载策略：使用 u64::MAX 使其永不过期
                    // （与运行时注册的 HSTS 策略不同，预加载策略由浏览器厂商管理）
                    registered_at: u64::MAX - max_age,
                },
            );
        }
    }

    /// 返回 HSTS 存储的策略数量（含预加载）。
    pub fn hsts_count(&self) -> usize {
        self.hsts().len()
    }

    /// 锁定 HSTS 存储。锁毒化仅在持锁线程 panic 时发生，存储为纯内存
    /// 映射、操作无中间态，恢复继续（`into_inner`）优于放大失败。
    fn hsts(&self) -> MutexGuard<'_, HstsStore> {
        self.hsts_store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 返回共享 HSTS 存储句柄（首个普通 tab 捕获为全局面用）。
    pub fn hsts_store_handle(&self) -> SharedHstsStore {
        Arc::clone(&self.hsts_store)
    }

    /// 接入外部共享 HSTS 存储（后续普通 tab 加入全局注册面）。
    pub fn share_hsts_store(&mut self, shared: SharedHstsStore) {
        self.hsts_store = shared;
    }

    /// 脱离共享存储，回到独立存储并重新播种预加载列表。
    ///
    /// 无痕切换面：转入无痕的 tab 不得再读写全局注册（注册随无痕会话丢弃）。
    pub fn detach_hsts_store(&mut self) {
        self.hsts_store = Arc::new(Mutex::new(HstsStore::new()));
        self.load_preload_list();
    }
}

impl Default for SecurityContext {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_allow_http_page_http_resource() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("http://example.com");
        let result = ctx.check_resource_url("http://cdn.com/script.js", "script");
        assert_eq!(result, ResourceCheckResult::Allow);
    }

    #[test]
    fn test_allow_https_page_https_resource() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://example.com");
        let result = ctx.check_resource_url("https://cdn.com/script.js", "script");
        assert_eq!(result, ResourceCheckResult::Allow);
    }

    #[test]
    fn test_block_mixed_content_script() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://example.com");
        let result = ctx.check_resource_url("http://evil.com/script.js", "script");
        assert!(matches!(result, ResourceCheckResult::Blocked(_)));
    }

    #[test]
    fn test_upgrade_mixed_content_img() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://example.com");
        let result = ctx.check_resource_url("http://cdn.com/photo.jpg", "img");
        assert_eq!(
            result,
            ResourceCheckResult::Upgraded("https://cdn.com/photo.jpg".to_string())
        );
    }

    #[test]
    fn test_hsts_preload_upgrade() {
        let mut ctx = SecurityContext::new();
        // github.com 在预加载列表中
        let result = ctx.check_resource_url("http://github.com/user/repo", "script");
        // HSTS 升级 + HTTPS 页面源缺失 = Upgraded（无混合内容检查）
        assert!(matches!(result, ResourceCheckResult::Upgraded(_)));
        if let ResourceCheckResult::Upgraded(url) = result {
            assert!(url.starts_with("https://"));
        }
    }

    #[test]
    fn test_hsts_preload_with_mixed_content() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://example.com");
        // github.com 在预加载列表中，HTTP URL 先被 HSTS 升级
        let result = ctx.check_resource_url("http://github.com/file.js", "script");
        // HSTS 升级为 HTTPS → 不再是混合内容
        assert!(matches!(result, ResourceCheckResult::Upgraded(_)));
    }

    #[test]
    fn test_no_page_origin_allows_all() {
        let mut ctx = SecurityContext::new();
        let result = ctx.check_resource_url("http://anything.com/resource", "script");
        // 无页面源时，非 HSTS 域名允许加载
        assert_eq!(result, ResourceCheckResult::Allow);
    }

    #[test]
    fn test_block_mixed_content_style() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://example.com");
        let result = ctx.check_resource_url("http://cdn.com/style.css", "style");
        assert!(matches!(result, ResourceCheckResult::Blocked(_)));
    }

    #[test]
    fn test_block_mixed_content_connect() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://example.com");
        let result = ctx.check_resource_url("http://api.com/data", "connect");
        assert!(matches!(result, ResourceCheckResult::Blocked(_)));
    }

    #[test]
    fn test_upgrade_mixed_content_audio() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://example.com");
        let result = ctx.check_resource_url("http://cdn.com/audio.mp3", "audio");
        assert_eq!(
            result,
            ResourceCheckResult::Upgraded("https://cdn.com/audio.mp3".to_string())
        );
    }

    #[test]
    fn test_upgrade_mixed_content_video() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://example.com");
        let result = ctx.check_resource_url("http://cdn.com/video.mp4", "video");
        assert_eq!(
            result,
            ResourceCheckResult::Upgraded("https://cdn.com/video.mp4".to_string())
        );
    }

    #[test]
    fn test_register_hsts_from_header() {
        let mut ctx = SecurityContext::new();
        assert!(ctx.register_hsts("custom.com", "max-age=31536000"));
        // 现在 HTTP URL 应该被升级
        let result = ctx.check_resource_url("http://custom.com/page", "script");
        assert!(matches!(result, ResourceCheckResult::Upgraded(_)));
    }

    #[test]
    fn test_preload_list_loaded() {
        let ctx = SecurityContext::new();
        // 预加载列表包含 40+ 条目
        assert!(ctx.hsts_count() > 30);
    }

    #[test]
    fn test_clear_page_origin() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://example.com");
        assert!(ctx.page_origin().is_some());
        ctx.clear_page_origin();
        assert!(ctx.page_origin().is_none());
    }

    #[test]
    fn test_data_uri_not_blocked() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://example.com");
        let result = ctx.check_resource_url("data:text/html,<h1>Hi</h1>", "script");
        assert_eq!(result, ResourceCheckResult::Allow);
    }

    #[test]
    fn test_blob_uri_not_blocked() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://example.com");
        let result = ctx.check_resource_url("blob:https://example.com/abc", "script");
        assert_eq!(result, ResourceCheckResult::Allow);
    }

    #[test]
    fn test_relative_url_not_blocked() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://example.com");
        let result = ctx.check_resource_url("scripts/app.js", "script");
        assert_eq!(result, ResourceCheckResult::Allow);
    }

    #[test]
    fn test_cleanup_hsts() {
        let mut ctx = SecurityContext::new();
        let cleaned = ctx.cleanup_hsts();
        // 预加载策略的 registered_at=0，不过期（max-age 很大）
        assert_eq!(cleaned, 0);
    }

    #[test]
    fn test_mixed_content_blocked_reason_message() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://secure.com");
        let result = ctx.check_resource_url("http://evil.com/steal.js", "script");
        if let ResourceCheckResult::Blocked(reason) = result {
            assert!(reason.contains("script"));
            assert!(reason.contains("http://evil.com/steal.js"));
            assert!(reason.contains("secure page"));
        } else {
            panic!("Expected Blocked, got {result:?}");
        }
    }

    #[test]
    fn test_hsts_subdomain_upgrade() {
        let mut ctx = SecurityContext::new();
        // cloudflare.com 在预加载列表中且 includeSubDomains
        let result = ctx.check_resource_url("http://cdn.cloudflare.com/resource", "script");
        assert!(matches!(result, ResourceCheckResult::Upgraded(ref url) if url.starts_with("https://")));
    }

    #[test]
    fn test_mixed_content_font_blocked() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://example.com");
        let result = ctx.check_resource_url("http://cdn.com/font.woff2", "font");
        assert!(matches!(result, ResourceCheckResult::Blocked(_)));
    }

    #[test]
    fn test_mixed_content_iframe_blocked() {
        let mut ctx = SecurityContext::new();
        ctx.set_page_origin("https://example.com");
        let result = ctx.check_resource_url("http://other.com/embed", "iframe");
        assert!(matches!(result, ResourceCheckResult::Blocked(_)));
    }

    #[test]
    fn test_default_impl() {
        let ctx = SecurityContext::default();
        assert!(ctx.page_origin.is_none());
        assert!(ctx.hsts_count() > 0);
    }

    #[test]
    fn test_non_preloaded_http_allowed_without_origin() {
        let mut ctx = SecurityContext::new();
        let result = ctx.check_resource_url("http://unknown-site.com/page", "script");
        assert_eq!(result, ResourceCheckResult::Allow);
    }
}
