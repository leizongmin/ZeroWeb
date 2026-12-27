//! HTTP 响应缓存。
//!
//! 内存热缓存 + 可选磁盘持久层（对齐浏览器 memory cache / disk cache）。

use std::collections::HashMap;
use std::time::Instant;

use crate::cache_key::{cache_lookup_key, cache_store_key, strip_url_fragment};
use crate::cache_policy::{
    CacheStoreMode, RequestCacheControl, parse_cache_control, parse_request_cache_control, storable_mode,
    vary_field_changed, vary_header_value,
};
use crate::disk_cache::DiskHttpCache;
use crate::private_mode::private_browsing_enabled;
use crate::request::HttpResponse;

/// Default maximum total body size of the in-memory HTTP cache.
///
/// T79 降档 50→16MB：fetch 字节求和实证五站旅程 cache 填充上界 ~24MB（内存层
/// 双写 body 克隆，orig 空壳不填充=C1 纯增量桶），16MB cap 于 C1 判据窗回收
/// ~8.5MB；单页载入突发由 cap 界住，跨代收缩仍走 [`HTTP_CACHE_NAV_SHRINK_BYTES`]，
/// 磁盘层兜底回源。
const DEFAULT_HTTP_CACHE_MAX_BYTES: usize = 16 * 1024 * 1024;

/// T13 S6：导航落定内存缓存收缩预算。共享 default 缓存常驻 ≤50MB 是 renderer C2
/// 构成项（设计卡 §1-#8）；每代导航落定收缩至 8MB 释放跨站旧条目，磁盘层兜底回源。
pub const HTTP_CACHE_NAV_SHRINK_BYTES: usize = 8 * 1024 * 1024;

/// 缓存查找结果。
#[derive(Debug, Clone)]
pub enum CacheLookup {
    /// 新鲜命中，可直接使用。
    Hit(CachedResponse),
    /// 过期但可再验证（已附带条件请求头）。
    Revalidate {
        /// 缓存中的旧响应（含 body）。
        cached: CachedResponse,
        /// 应附加到条件 GET 的请求头。
        conditional_headers: Vec<(String, String)>,
    },
    /// 未命中。
    Miss,
}

/// Range 语义视图结果（[`HttpCache::range_view`]——仅内存层部分语义；
/// `None` 时调用方沿用既有 [`CacheLookup`] 分派）。
#[derive(Debug)]
pub enum RangeOutcome {
    /// 缓存可完整服务请求范围——合成 206（体切片 + Content-Range，
    /// 新鲜条目；stale/仅再验证条目不在本视图内）。
    Slice(CachedResponse),
    /// 部分条目 + 无 Range 请求——已知范围之外有缺口，需以
    /// `Range: bytes=<missing_from>-` 回源补全（语料 completes-it 判据）。
    CompleteFrom {
        /// 已知范围末端（完整资源偏移）——补全请求的 range 起始。
        missing_from: u64,
    },
}

/// 缓存条目（内存层）。
#[derive(Debug, Clone)]
struct CacheEntry {
    body: Vec<u8>,
    headers: Vec<(String, String)>,
    status_code: u16,
    url: String,
    resource_base: String,
    stored_at: Instant,
    ttl_secs: Option<u64>,
    /// RFC 9111 §4.2.3——响应接收时的「初始年龄」（秒），freshness 检查 `resident_time + initial_age <= ttl`。
    /// 新鲜 put 时从响应的 Age/Date 头算出；磁盘→内存提升时为 0（年龄已并入 `ttl_secs`=剩余新鲜期）。
    initial_age_secs: u64,
    revalidate_only: bool,
    must_revalidate: bool,
    vary: Option<String>,
    etag: Option<String>,
    last_modified: Option<String>,
    /// RFC 9111 §3.1/§6.1 部分内容记账（206 + 可解析 Content-Range 时置位）。
    partial: Option<PartialSpan>,
    #[allow(dead_code)]
    is_shared: bool,
}

/// 部分内容条目的跨度记账（http-cache partial 语料判据面）。
#[derive(Debug, Clone)]
struct PartialSpan {
    /// 存储体首字节在完整资源中的偏移（Content-Range first-byte-pos）。
    start: u64,
    /// 完整资源总长（Content-Range complete-length；`*` → None）。
    total: Option<u64>,
    /// 产生本条目的请求 `Range` 头原值——同值复请求按原条目整体回放
    /// （语料 stores-partial-and-reuses 判据：bytes=-5 存储后 bytes=-5 复用）。
    request_range: Option<String>,
}

/// HTTP 响应缓存（内存 + 可选磁盘）。
///
/// - 内存层：LRU，默认 1000 条 / 50MB
/// - 磁盘层：[`DiskHttpCache`]，跨会话保留；通过 [`Self::open_persistent`] 启用
#[derive(Debug)]
pub struct HttpCache {
    entries: HashMap<String, CacheEntry>,
    lru_order: Vec<String>,
    resource_index: HashMap<String, Vec<String>>,
    disk_index_loaded: bool,
    max_entries: usize,
    max_bytes: usize,
    disk: Option<DiskHttpCache>,
}

impl Default for HttpCache {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpCache {
    /// 创建新的 HTTP 缓存，使用默认配置。
    ///
    /// 默认配置：最大 1000 条目，最大总大小 50MB。
    pub fn new() -> Self {
        Self::with_config(1000, DEFAULT_HTTP_CACHE_MAX_BYTES)
    }

    /// 创建指定配置的 HTTP 缓存。
    pub fn with_config(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            lru_order: Vec::new(),
            resource_index: HashMap::new(),
            disk_index_loaded: false,
            max_entries,
            max_bytes,
            disk: None,
        }
    }

    /// 打开带磁盘持久层的缓存（浏览器默认路径；隐私模式仅内存）。
    pub fn open_persistent() -> Self {
        Self::open_persistent_at(crate::disk_cache::default_cache_dir())
    }

    /// 打开指定磁盘目录中的持久 HTTP 缓存。
    pub fn open_persistent_at(root: impl AsRef<std::path::Path>) -> Self {
        let mut cache = Self::new();
        if private_browsing_enabled() {
            tracing::info!("private browsing: HTTP disk cache disabled");
            return cache;
        }
        match DiskHttpCache::open(root) {
            Ok(disk) => {
                cache.disk = Some(disk);
            }
            Err(e) => tracing::warn!("HTTP disk cache unavailable: {e}"),
        }
        cache
    }

    pub(crate) fn open_persistent_partition(root: &std::path::Path, partition: &str) -> Self {
        let mut cache = Self::new();
        if private_browsing_enabled() {
            return cache;
        }
        match DiskHttpCache::open_for_partition(root, partition) {
            Ok(disk) => cache.disk = Some(disk),
            Err(e) => tracing::warn!("HTTP disk cache unavailable for partition: {e}"),
        }
        cache
    }

    pub(crate) fn persistent_root(&self) -> Option<std::path::PathBuf> {
        self.disk.as_ref().map(|disk| disk.root().to_path_buf())
    }

    /// 查找缓存（新鲜命中 / 需再验证 / 未命中）。
    pub fn lookup(&mut self, url: &str, request_headers: &[(String, String)]) -> CacheLookup {
        self.lookup_with_request_policy(url, request_headers, &parse_request_cache_control(request_headers))
    }

    /// 查找缓存，并应用请求侧 `Cache-Control` 的复用限制。
    pub(crate) fn lookup_with_request_policy(
        &mut self,
        url: &str,
        request_headers: &[(String, String)],
        policy: &RequestCacheControl,
    ) -> CacheLookup {
        self.ensure_disk_index();
        let base = strip_url_fragment(url);
        if let Some(keys) = self.resource_index.get(&base).cloned() {
            for key in keys {
                let vary = self.vary_for_key(&key);
                let candidate = cache_lookup_key(&base, request_headers, vary.as_deref());
                if candidate == key {
                    let lookup = self.lookup_key(&key, policy);
                    if !matches!(lookup, CacheLookup::Miss) {
                        return lookup;
                    }
                }
            }
        }
        // No-Vary-Search 等价类扫描（draft-ietf-httpbis-no-vary-search §6/§7——
        // RFC 9111 §4 的 presented-target-URI 匹配被「equivalent modulo URL variation
        // config」替换）：条目键注册在无 query 基座下，用条目自带的 config 对本请求
        // 查询串取规范形式，再连同 Vary 后缀整体比对。
        // OPTIMIZATION: 仅精确键 miss 且 URL 可解析基座时才扫描 resource_index 的
        // 无 query 桶（浏览器规模下同基座条目个位数）。
        if let Some(qbase) = crate::no_vary_search::queryless_base(url)
            && let Some(keys) = self.resource_index.get(&qbase).cloned()
        {
            for key in keys {
                let Some(candidate) = self.nvs_candidate_key(&key, url, request_headers) else {
                    continue;
                };
                let lookup = self.lookup_key(&candidate, policy);
                if !matches!(lookup, CacheLookup::Miss) {
                    return lookup;
                }
            }
        }
        self.lookup_key(&base, policy)
    }

    /// 由 NVS 自描述键构造本请求对应的候选键；与本请求不等价（规范 query 不同或
    /// Vary 后缀不同）时返回 `None`。
    fn nvs_candidate_key(&self, stored_key: &str, url: &str, request_headers: &[(String, String)]) -> Option<String> {
        let (qbase, config, _) = crate::no_vary_search::split_nvs_key(stored_key)?;
        let query = crate::no_vary_search::query_of(url);
        let canonical = crate::no_vary_search::canonical_query(query.as_deref(), &config)?;
        let vary = self.vary_for_key(stored_key);
        let vary_suffix = cache_lookup_key("", request_headers, vary.as_deref());
        let candidate = format!(
            "{qbase}{}{}{}{canonical}{vary_suffix}",
            crate::no_vary_search::NVS_KEY_MARKER,
            crate::no_vary_search::encode_config(&config),
            crate::no_vary_search::CQ_KEY_MARKER,
        );
        (candidate == stored_key).then_some(candidate)
    }

    /// 内存层键解析（精确索引 + NVS 等价类扫描，与 [`Self::lookup_with_request_policy`]
    /// 同键序）——部分内容视图 [`Self::range_view`] 的定位前缀。
    fn find_entry_key(&self, url: &str, request_headers: &[(String, String)]) -> Option<String> {
        let base = strip_url_fragment(url);
        if let Some(keys) = self.resource_index.get(&base) {
            for key in keys {
                let vary = self.vary_for_key(key);
                let candidate = cache_lookup_key(&base, request_headers, vary.as_deref());
                if candidate == *key && self.entries.contains_key(key) {
                    return Some(key.clone());
                }
            }
        }
        if let Some(qbase) = crate::no_vary_search::queryless_base(url)
            && let Some(keys) = self.resource_index.get(&qbase)
        {
            for key in keys {
                if let Some(candidate) = self.nvs_candidate_key(key, url, request_headers)
                    && self.entries.contains_key(&candidate)
                {
                    return Some(candidate);
                }
            }
        }
        None
    }

    /// Range 语义视图（RFC 9111 §3.1/§6.1 部分内容——runner fetch 通道消费；
    /// 内存层新鲜条目限定）。
    ///
    /// 切片解析按「已知范围」模型 `[start, start + body.len())`：语料 partial 判据
    /// （bytes=6- → 已知范围尾、bytes=-1 → 已知范围末字节）按此模型闭合——
    /// Content-Range 的 complete-length 仅用于 Content-Range 合成与缺口定位。
    /// 返回 `None` 时调用方沿用既有 [`CacheLookup`] 分派（原样回放/条件再验证/
    /// 网络透传）：stale、仅再验证（pragma/no-cache 形）、同值 Range 复请求
    /// （部分条目 exact-replay 判据）、多段/不可解析/越界 Range 均落 `None`。
    pub fn range_view(&mut self, url: &str, request_headers: &[(String, String)]) -> Option<RangeOutcome> {
        let key = self.find_entry_key(url, request_headers)?;
        let entry = self.entries.get(&key)?;
        let Some(ttl) = entry.ttl_secs else {
            return None;
        };
        if entry.revalidate_only || current_age_secs(entry.stored_at.elapsed(), entry.initial_age_secs) > ttl {
            return None;
        }
        let span = entry.partial.clone();
        let range_header = request_headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("range"))
            .map(|(_, value)| value.as_str());
        let Some(spec) = range_header else {
            // 无 Range 请求 + 部分条目 → 缺口回源补全（完整条目 → None 走既有 Hit）。
            let partial = span.as_ref()?;
            let missing_from = partial.start + entry.body.len() as u64;
            return Some(RangeOutcome::CompleteFrom { missing_from });
        };
        // 同值 Range 复请求：部分条目按存储原形整体回放（fetch 通道 exact-replay
        // 判据——206 形与 Content-Range 沿存储原值，SRC 不动）。
        if let Some(partial) = &span
            && partial.request_range.as_deref() == Some(spec)
        {
            return None;
        }
        let parsed = parse_byte_range_spec(spec)?;
        let start = span.as_ref().map(|partial| partial.start).unwrap_or(0);
        let extent = start + entry.body.len() as u64;
        let (first, last) = match parsed {
            // RFC 9110 §15.3.6.1——last-byte-pos 超范围按已知范围截断（非错误）。
            ByteRangeSpec::FromTo(a, b) => {
                let last = b.min(extent.saturating_sub(1));
                if a >= extent {
                    return None;
                }
                (a, last)
            }
            ByteRangeSpec::From(a) => {
                if a >= extent {
                    return None;
                }
                (a, extent.saturating_sub(1))
            }
            // suffix-byte-range-spec 按已知范围末尾取段。
            ByteRangeSpec::Suffix(n) => {
                if n == 0 {
                    return None;
                }
                (extent.saturating_sub(n.min(extent)), extent.saturating_sub(1))
            }
        };
        // 部分条目仅服务落已知范围内的请求（越界缺口 → None 透传既有分派）。
        if first < start {
            return None;
        }
        let off_first = (first - start) as usize;
        let off_last = (last - start) as usize;
        if off_last >= entry.body.len() {
            return None;
        }
        let sliced = entry.body[off_first..=off_last].to_vec();
        // Content-Range complete-length：部分条目取声明的 total（缺省 `*`）；
        // 完整条目的体即全长。
        let total = match &span {
            Some(partial) => partial.total,
            None => Some(entry.body.len() as u64),
        };
        let total = total.map(|total| total.to_string()).unwrap_or_else(|| "*".to_string());
        let mut headers: Vec<(String, String)> = entry
            .headers
            .iter()
            .filter(|(name, _)| {
                !name.eq_ignore_ascii_case("content-length") && !name.eq_ignore_ascii_case("content-range")
            })
            .cloned()
            .collect();
        headers.push(("Content-Range".into(), format!("bytes {first}-{last}/{total}")));
        Some(RangeOutcome::Slice(CachedResponse {
            body: sliced,
            headers,
            status_code: 206,
            url: entry.url.clone(),
            etag: entry.etag.clone(),
            last_modified: entry.last_modified.clone(),
        }))
    }

    fn lookup_key(&mut self, key: &str, policy: &RequestCacheControl) -> CacheLookup {
        if let Some(lookup) = self.lookup_memory(key, policy) {
            return lookup;
        }
        let Some(disk) = self.disk.as_mut() else {
            return CacheLookup::Miss;
        };
        let Some(hit) = disk.read(key) else {
            return CacheLookup::Miss;
        };
        let cached = cached_from_disk_hit(&hit);
        if hit.revalidate_only {
            if is_revalidatable(&hit.etag, &hit.last_modified) {
                tracing::info!(url = %key, "HTTP disk cache revalidate-only");
                return CacheLookup::Revalidate {
                    conditional_headers: conditional_from_validators(&hit.etag, &hit.last_modified),
                    cached,
                };
            }
            let _ = disk.remove(key);
            return CacheLookup::Miss;
        }
        if hit.fresh_for_secs > 0 && request_accepts_fresh(policy, hit.fresh_for_secs, 0) {
            tracing::info!(url = %key, "HTTP disk cache hit");
            self.insert_memory_from_hit(key, &cached, hit);
            return CacheLookup::Hit(cached);
        }
        let must_revalidate = parse_cache_control(&HttpResponse {
            status_code: hit.status_code,
            headers: hit.headers.clone(),
            body: Vec::new(),
            url: hit.resource_url.clone().unwrap_or_else(|| hit.url.clone()),
            redirect_count: 0,
        })
        .must_revalidate;
        if request_accepts_stale(policy, must_revalidate, hit.fresh_for_secs) {
            return CacheLookup::Hit(cached);
        }
        if is_revalidatable(&hit.etag, &hit.last_modified) {
            tracing::info!(url = %key, "HTTP disk cache stale, revalidate");
            return CacheLookup::Revalidate {
                conditional_headers: conditional_from_validators(&hit.etag, &hit.last_modified),
                cached,
            };
        }
        let _ = disk.remove(key);
        CacheLookup::Miss
    }

    /// 304 Not Modified — 刷新新鲜期并返回缓存 body。
    pub fn not_modified(
        &mut self,
        url: &str,
        request_headers: &[(String, String)],
        response: &HttpResponse,
    ) -> Option<CachedResponse> {
        let key = self.resolve_lookup_key(url, request_headers)?;
        if let Some(entry) = self.entries.get(&key) {
            let stored_vary = entry.vary.clone();
            let mut cached = CachedResponse {
                body: entry.body.clone(),
                headers: entry.headers.clone(),
                status_code: entry.status_code,
                url: entry.url.clone(),
                etag: entry.etag.clone(),
                last_modified: entry.last_modified.clone(),
            };
            if parse_cache_control(response).no_store {
                merge_not_modified_metadata(&mut cached, response);
                self.remove(&key);
                tracing::info!(url = %key, "HTTP cache 304 no-store invalidated entry");
                return Some(cached);
            }
            let updated_vary = vary_header_value(response);
            if vary_field_changed(stored_vary.as_deref(), updated_vary.as_deref()) {
                merge_not_modified_metadata(&mut cached, response);
                self.remove(&key);
                tracing::info!(url = %key, "HTTP cache 304 Vary changed, invalidated entry");
                return Some(cached);
            }
            if let Some(e) = self.entries.get_mut(&key) {
                // RFC 9111 §4.3.4——304 的头字段/验证器更新**不要求 304 自身可存**
                // （验证响应语义：带验证器但无可存依据的 304——如裸 `Cache-Control:
                // no-cache`——仍须更新存储条目）。新鲜期/年龄元数据仅在 304 具备
                // 可存依据时刷新，否则沿用原条目（存储响应的新鲜度按更新后的头取）。
                if let Some(mode) = storable_mode(response) {
                    e.stored_at = Instant::now();
                    match mode {
                        CacheStoreMode::Fresh(ttl) => {
                            e.ttl_secs = Some(ttl);
                            e.revalidate_only = false;
                        }
                        CacheStoreMode::RevalidateOnly => {
                            e.ttl_secs = Some(0);
                            e.revalidate_only = true;
                        }
                    }
                    // R3233：304 可携新 Age/Date（CDN 重报）→ 重算 initial_age（与 R3231/R3232 头并入一致）。
                    e.initial_age_secs = crate::cache_policy::compute_initial_age(response);
                    e.must_revalidate = parse_cache_control(response).must_revalidate;
                }
                merge_304_headers(&mut e.headers, response);
                if let Some(etag) = response.header("etag") {
                    e.etag = Some(etag.to_string());
                }
                if let Some(last_modified) = response.header("last-modified") {
                    e.last_modified = Some(last_modified.to_string());
                }
                merge_not_modified_metadata(&mut cached, response);
            }
            if let Some(disk) = self.disk.as_mut() {
                let _ = disk.refresh_not_modified(&key, response);
            }
            tracing::info!(url = %key, "HTTP cache 304 revalidated");
            return Some(cached);
        }
        let disk_hit = self.disk.as_mut().and_then(|disk| disk.read(&key));
        if let Some(hit) = disk_hit {
            let mut cached = cached_from_disk_hit(&hit);
            if parse_cache_control(response).no_store {
                merge_not_modified_metadata(&mut cached, response);
                if let Some(disk) = self.disk.as_mut() {
                    let _ = disk.remove(&key);
                }
                tracing::info!(url = %key, "HTTP disk cache 304 no-store invalidated entry");
                return Some(cached);
            }
            let updated_vary = vary_header_value(response);
            if vary_field_changed(hit.vary.as_deref(), updated_vary.as_deref()) {
                merge_not_modified_metadata(&mut cached, response);
                if let Some(disk) = self.disk.as_mut() {
                    let _ = disk.remove(&key);
                }
                let resource_base = strip_url_fragment(hit.resource_url.as_deref().unwrap_or(&hit.url));
                self.unregister_resource_key(&resource_base, &key);
                tracing::info!(url = %key, "HTTP disk cache 304 Vary changed, invalidated entry");
                return Some(cached);
            }
            if self
                .disk
                .as_mut()
                .is_some_and(|disk| disk.refresh_not_modified(&key, response))
            {
                merge_not_modified_metadata(&mut cached, response);
                if let Some(refreshed_hit) = self.disk.as_mut().and_then(|disk| disk.read(&key)) {
                    self.insert_memory_from_hit(&key, &cached, refreshed_hit);
                }
                tracing::info!(url = %key, "HTTP disk cache 304 revalidated");
                return Some(cached);
            }
        }
        None
    }

    /// 尝试从缓存获取新鲜响应（兼容旧 API）。
    pub fn get(&mut self, url: &str) -> Option<CachedResponse> {
        match self.lookup(url, &[]) {
            CacheLookup::Hit(r) => Some(r),
            _ => None,
        }
    }
    fn lookup_memory(&mut self, key: &str, policy: &RequestCacheControl) -> Option<CacheLookup> {
        let entry = self.entries.get(key)?;
        let cached = CachedResponse {
            body: entry.body.clone(),
            headers: entry.headers.clone(),
            status_code: entry.status_code,
            url: entry.url.clone(),
            etag: entry.etag.clone(),
            last_modified: entry.last_modified.clone(),
        };
        if entry.revalidate_only {
            if is_revalidatable(&entry.etag, &entry.last_modified) {
                return Some(CacheLookup::Revalidate {
                    conditional_headers: conditional_from_validators(&entry.etag, &entry.last_modified),
                    cached,
                });
            }
            self.remove(key);
            return None;
        }
        let age = current_age_secs(entry.stored_at.elapsed(), entry.initial_age_secs);
        let fresh = entry.ttl_secs.is_some_and(|ttl| {
            // R3233：RFC 9111 §4.2.4——`current_age = initial_age + resident_time`，新鲜 ⇔ `current_age < lifetime`。
            // R3371：用 u64 saturating_add 计算 current_age（秒），避免 `Duration + Duration` 在
            // `initial_age_secs == u64::MAX`（来自恶意/畸形 `Age:` 头）时溢出 panic。
            age <= ttl && request_accepts_fresh(policy, ttl, age)
        });
        if fresh {
            self.promote(key);
            return Some(CacheLookup::Hit(cached));
        }
        if let Some(ttl) = entry.ttl_secs
            && request_accepts_stale(policy, entry.must_revalidate, age.saturating_sub(ttl))
        {
            return Some(CacheLookup::Hit(cached));
        }
        if is_revalidatable(&entry.etag, &entry.last_modified) {
            return Some(CacheLookup::Revalidate {
                conditional_headers: conditional_from_validators(&entry.etag, &entry.last_modified),
                cached,
            });
        }
        self.remove(key);
        None
    }

    fn insert_memory_from_hit(&mut self, key: &str, cached: &CachedResponse, disk: crate::disk_cache::DiskCacheHit) {
        if (disk.fresh_for_secs == 0 && !disk.revalidate_only) || self.max_entries == 0 {
            return;
        }
        let cc = parse_cache_control(&HttpResponse {
            status_code: cached.status_code,
            headers: cached.headers.clone(),
            body: vec![],
            url: cached.url.clone(),
            redirect_count: 0,
        });
        self.evict_if_needed(cached.body.len());
        if self.entries.contains_key(key) {
            self.remove(key);
        }
        let resource_base = strip_url_fragment(&cached.url);
        self.entries.insert(
            key.to_string(),
            CacheEntry {
                body: cached.body.clone(),
                headers: cached.headers.clone(),
                status_code: cached.status_code,
                url: cached.url.clone(),
                resource_base: resource_base.clone(),
                stored_at: Instant::now(),
                ttl_secs: if disk.revalidate_only {
                    Some(0)
                } else {
                    Some(disk.fresh_for_secs)
                },
                // R3233：磁盘→内存提升时年龄已并入 ttl_secs（= fresh_for_secs 剩余新鲜期），故 initial_age=0。
                initial_age_secs: 0,
                revalidate_only: disk.revalidate_only,
                must_revalidate: cc.must_revalidate,
                vary: disk.vary.clone(),
                etag: cached.etag.clone(),
                last_modified: cached.last_modified.clone(),
                // 部分内容不落盘（RFC 9111 §3.1，put_key 同门）——提升条目无 partial 记账。
                partial: None,
                is_shared: cc.public,
            },
        );
        self.lru_order.push(key.to_string());
        self.register_resource_key(&resource_base, key);
    }

    /// 检查是否有有效的缓存条目（不提升 LRU 顺序）。
    pub fn contains(&self, url: &str) -> bool {
        if let Some(entry) = self.entries.get(url)
            && let Some(ttl) = entry.ttl_secs
        {
            // R3233：与 lookup_memory 同——freshness 计入 initial_age（Age/Date 头）。
            // R3371：同 lookup 新鲜度检查——用 u64 saturating_add 避免 `Duration + Duration` 溢出 panic。
            return current_age_secs(entry.stored_at.elapsed(), entry.initial_age_secs) <= ttl;
        }
        false
    }

    /// 存储响应到缓存（自动计算 cache key）。
    pub fn put(&mut self, url: &str, response: &HttpResponse) -> bool {
        self.put_with_headers(url, &[], response)
    }

    /// 存储响应到缓存（含请求头以构造 Vary cache key）。
    ///
    /// No-Vary-Search（draft-ietf-httpbis-no-vary-search §7）：响应声明**非常规**
    /// variation config 时，条目按「无 query 基座 + 规范查询串」等价类自描述键存取
    /// （键内嵌 config 编码与规范 query，磁盘层无需另存）；默认/缺失/非法配置沿用
    /// 原始 URL 精确键。
    pub fn put_with_headers(
        &mut self,
        url: &str,
        request_headers: &[(String, String)],
        response: &HttpResponse,
    ) -> bool {
        if let Some(config) = response
            .header("no-vary-search")
            .and_then(crate::no_vary_search::parse_no_vary_search)
            .filter(|config| !config.is_default())
            && let Some(qbase) = crate::no_vary_search::queryless_base(url)
        {
            let query = crate::no_vary_search::query_of(url);
            let canonical = crate::no_vary_search::canonical_query(query.as_deref(), &config).unwrap_or_default();
            let vary = vary_header_value(response);
            // vary 后缀复用 cache_lookup_key 的空 base 形态（结果恰为 `\0vary=…` 或空）。
            let vary_suffix = cache_lookup_key("", request_headers, vary.as_deref());
            let key = format!(
                "{qbase}{}{}{}{canonical}{vary_suffix}",
                crate::no_vary_search::NVS_KEY_MARKER,
                crate::no_vary_search::encode_config(&config),
                crate::no_vary_search::CQ_KEY_MARKER,
            );
            return self.put_key(&key, request_headers, response);
        }
        let key = cache_store_key(url, request_headers, response);
        self.put_key(&key, request_headers, response)
    }

    fn put_key(&mut self, key: &str, request_headers: &[(String, String)], response: &HttpResponse) -> bool {
        let mode = match storable_mode(response) {
            Some(m) => m,
            None => return false,
        };
        let (ttl_secs, revalidate_only) = match mode {
            CacheStoreMode::Fresh(ttl) => (Some(ttl), false),
            CacheStoreMode::RevalidateOnly => (Some(0), true),
        };
        let cc = parse_cache_control(response);
        let etag = response.header("etag").map(|s| s.to_string());
        let last_modified = response.header("last-modified").map(|s| s.to_string());
        let resource_url = response.url.clone();
        // NVS 自描述键注册到无 query 基座（等价类扫描面，与 lookup/invalidate 一致）；
        // 普通键注册到完整 URL（现有精确/变体扫描）。
        let resource_base = crate::no_vary_search::split_nvs_key(key)
            .map(|(qbase, _, _)| qbase)
            .unwrap_or_else(|| strip_url_fragment(&resource_url));
        let vary = vary_header_value(response);
        let partial = parse_partial_span(response, request_headers);

        if self.max_entries > 0 {
            self.evict_if_needed(response.body.len());
            if self.entries.contains_key(key) {
                self.remove(key);
            }
            self.entries.insert(
                key.to_string(),
                CacheEntry {
                    body: response.body.clone(),
                    headers: response.headers.clone(),
                    status_code: response.status_code,
                    url: resource_url.clone(),
                    resource_base: resource_base.clone(),
                    stored_at: Instant::now(),
                    ttl_secs,
                    // R3233：新鲜 put 从响应的 Age/Date 头算 initial_age（§4.2.3）。
                    initial_age_secs: crate::cache_policy::compute_initial_age(response),
                    revalidate_only,
                    must_revalidate: cc.must_revalidate,
                    vary: vary.clone(),
                    etag: etag.clone(),
                    last_modified: last_modified.clone(),
                    partial,
                    is_shared: cc.public,
                },
            );
            self.lru_order.push(key.to_string());
            self.register_resource_key(&resource_base, key);
        }

        let mut stored = self.entries.contains_key(key);
        // RFC 9111 §3.1——不支持 Range 语义的持久层 MUST NOT 存部分内容
        // （resource_loader 直发臂同门：206 不落盘）；内存条目承载 partial
        // 记账供 [`Self::range_view`] 切片/补全视图。
        if self.entries.get(key).is_none_or(|entry| entry.partial.is_none())
            && let Some(disk) = self.disk.as_mut()
        {
            stored |= disk.put(key, response);
        }
        stored
    }

    /// 移除缓存条目。
    pub fn remove(&mut self, url: &str) -> bool {
        let resource_base = self.entries.get(url).map(|e| e.resource_base.clone());
        if let Some(base) = resource_base {
            self.unregister_resource_key(&base, url);
        }
        let mem = if self.entries.remove(url).is_some() {
            self.lru_order.retain(|u| u != url);
            true
        } else {
            false
        };
        let disk = self.disk.as_mut().is_some_and(|d| d.remove(url));
        mem || disk
    }

    /// 使目标 URI 的全部 `Vary` 变体失效。
    ///
    /// https://www.rfc-editor.org/rfc/rfc9111#section-4.4
    pub fn invalidate(&mut self, url: &str) -> bool {
        self.ensure_disk_index();
        let base = strip_url_fragment(url);
        let keys = self.resource_index.get(&base).cloned().unwrap_or_else(|| vec![base]);
        let mut removed = false;
        for key in keys {
            removed |= self.remove(&key);
        }
        // §4.4 目标 URI 等价类（No-Vary-Search）：规范 query 等价的 NVS 条目一并
        // 失效（与 lookup 同一匹配规则；Vary 维度不参与失效判定——失效覆盖全部变体）。
        if let Some(qbase) = crate::no_vary_search::queryless_base(url)
            && let Some(keys) = self.resource_index.get(&qbase).cloned()
        {
            for key in keys {
                let Some((_, config, stored_canonical)) = crate::no_vary_search::split_nvs_key(&key) else {
                    continue;
                };
                let query = crate::no_vary_search::query_of(url);
                if crate::no_vary_search::canonical_query(query.as_deref(), &config).as_deref()
                    == Some(stored_canonical.as_str())
                {
                    removed |= self.remove(&key);
                }
            }
        }
        removed
    }

    /// 清空内存与磁盘缓存。
    pub fn clear(&mut self) {
        self.entries.clear();
        self.lru_order.clear();
        self.resource_index.clear();
        self.disk_index_loaded = false;
        if let Some(disk) = self.disk.as_mut() {
            let _ = disk.clear();
        }
    }

    /// 返回缓存条目数。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 返回缓存是否为空。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 返回缓存总字节数。
    pub fn total_bytes(&self) -> usize {
        self.entries.values().map(|e| e.body.len()).sum()
    }

    /// T13 S6：内存层收缩至预算内（LRU 尾淘汰），导航落定调用。
    ///
    /// 仅收缩内存层——磁盘层是 cache-by-design 持久面（[`Self::open_persistent`]），
    /// 不随导航回收，内存 miss 回源磁盘兜底。返回淘汰条目数。
    pub fn shrink_to_bytes(&mut self, budget_bytes: usize) -> usize {
        let mut evicted = 0usize;
        while self.total_bytes() > budget_bytes {
            let Some(oldest) = self.lru_order.first().cloned() else {
                break;
            };
            if !self.remove_memory_only(&oldest) {
                break;
            }
            evicted += 1;
        }
        evicted
    }

    /// 仅移除内存层条目（[`Self::remove`] 的内存子集，磁盘层保留）。
    fn remove_memory_only(&mut self, url: &str) -> bool {
        let resource_base = self.entries.get(url).map(|e| e.resource_base.clone());
        if let Some(base) = resource_base {
            self.unregister_resource_key(&base, url);
        }
        let removed = self.entries.remove(url).is_some();
        if removed {
            self.lru_order.retain(|u| u != url);
        }
        removed
    }

    /// 为条件请求生成请求头。
    ///
    /// 如果缓存中有该 URL 的条目，返回 If-None-Match 和/或 If-Modified-Since 头。
    pub fn conditional_headers(&self, url: &str) -> Vec<(String, String)> {
        self.conditional_headers_with_request(url, &[])
    }

    /// 为条件请求生成请求头（含 Vary 维度）。
    pub fn conditional_headers_with_request(
        &self,
        url: &str,
        request_headers: &[(String, String)],
    ) -> Vec<(String, String)> {
        let Some(key) = self.resolve_lookup_key_readonly(url, request_headers) else {
            return Vec::new();
        };
        let mut headers = Vec::new();
        if let Some(entry) = self.entries.get(&key) {
            if let Some(ref etag) = entry.etag {
                headers.push(("If-None-Match".to_string(), etag.clone()));
            }
            if let Some(ref lm) = entry.last_modified {
                headers.push(("If-Modified-Since".to_string(), lm.clone()));
            }
            return headers;
        }
        if let Some(disk) = &self.disk {
            return disk.conditional_headers(&key);
        }
        headers
    }

    /// 磁盘缓存占用（无磁盘层时为 0）。
    pub fn disk_bytes(&self) -> u64 {
        self.disk.as_ref().map(DiskHttpCache::total_bytes).unwrap_or(0)
    }

    /// 提升 LRU 顺序。
    fn promote(&mut self, url: &str) {
        self.lru_order.retain(|u| u != url);
        self.lru_order.push(url.to_string());
    }

    /// 如果需要，淘汰最旧的条目。
    fn evict_if_needed(&mut self, incoming_bytes: usize) {
        // 淘汰直到有足够空间
        while self.entries.len() >= self.max_entries
            || (self.total_bytes() + incoming_bytes > self.max_bytes && !self.lru_order.is_empty())
        {
            if let Some(oldest_url) = self.lru_order.first().cloned() {
                self.remove(&oldest_url);
            } else {
                break;
            }
        }
    }

    fn ensure_disk_index(&mut self) {
        if self.disk_index_loaded {
            return;
        }
        if let Some(disk) = self.disk.as_ref() {
            for entry in disk.list_index_entries() {
                if let Some(resource_url) = entry.resource_url {
                    // NVS 自描述键与内存 put 一致注册到无 query 基座（等价类扫描才可见）。
                    let base = crate::no_vary_search::split_nvs_key(&entry.key)
                        .map(|(qbase, _, _)| qbase)
                        .unwrap_or_else(|| strip_url_fragment(&resource_url));
                    self.register_resource_key(&base, &entry.key);
                }
            }
        }
        self.disk_index_loaded = true;
    }

    fn resolve_lookup_key(&self, url: &str, request_headers: &[(String, String)]) -> Option<String> {
        self.resolve_lookup_key_readonly(url, request_headers)
    }

    fn resolve_lookup_key_readonly(&self, url: &str, request_headers: &[(String, String)]) -> Option<String> {
        let base = strip_url_fragment(url);
        if let Some(keys) = self.resource_index.get(&base) {
            for key in keys {
                let vary = self.vary_for_key(key);
                let candidate = cache_lookup_key(&base, request_headers, vary.as_deref());
                if &candidate == key {
                    return Some(key.clone());
                }
            }
        }
        // NVS 等价类（304 更新/条件头须命中同一自描述键，见 lookup 同名扫描）。
        if let Some(qbase) = crate::no_vary_search::queryless_base(url)
            && let Some(keys) = self.resource_index.get(&qbase)
        {
            for key in keys {
                if let Some(candidate) = self.nvs_candidate_key(key, url, request_headers) {
                    return Some(candidate);
                }
            }
        }
        Some(base)
    }

    fn vary_for_key(&self, key: &str) -> Option<String> {
        if let Some(entry) = self.entries.get(key) {
            return entry.vary.clone();
        }
        self.disk.as_ref()?.entry_vary(key)
    }

    fn register_resource_key(&mut self, resource_base: &str, key: &str) {
        let keys = self.resource_index.entry(resource_base.to_string()).or_default();
        if !keys.iter().any(|k| k == key) {
            keys.push(key.to_string());
        }
    }

    fn unregister_resource_key(&mut self, resource_base: &str, key: &str) {
        if let Some(keys) = self.resource_index.get_mut(resource_base) {
            keys.retain(|k| k != key);
            if keys.is_empty() {
                self.resource_index.remove(resource_base);
            }
        }
    }
}

/// 缓存命中返回的响应。
#[derive(Debug, Clone)]
pub struct CachedResponse {
    /// 响应体。
    pub body: Vec<u8>,
    /// 响应头。
    pub headers: Vec<(String, String)>,
    /// HTTP 状态码。
    pub status_code: u16,
    /// 最终 URL。
    pub url: String,
    /// ETag 值。
    pub etag: Option<String>,
    /// Last-Modified 值。
    pub last_modified: Option<String>,
}

impl CachedResponse {
    /// 转换为 HttpResponse。
    pub fn into_response(self) -> HttpResponse {
        HttpResponse {
            status_code: self.status_code,
            headers: self.headers,
            body: self.body,
            url: self.url,
            redirect_count: 0,
        }
    }
}

fn cached_from_disk_hit(hit: &crate::disk_cache::DiskCacheHit) -> CachedResponse {
    CachedResponse {
        body: hit.body.clone(),
        headers: hit.headers.clone(),
        status_code: hit.status_code,
        url: hit.resource_url.clone().unwrap_or_else(|| hit.url.clone()),
        etag: hit.etag.clone(),
        last_modified: hit.last_modified.clone(),
    }
}

fn is_revalidatable(etag: &Option<String>, last_modified: &Option<String>) -> bool {
    etag.is_some() || last_modified.is_some()
}

/// RFC 9111 §4.2.4——`current_age = initial_age + resident_time`（秒）。
///
/// R3371：用 `u64::saturating_add` 而非 `Duration + Duration`。`initial_age_secs` 来自响应的
/// `Age` 头（信任边界输入，远端可控），可被恶意/畸形服务器设为 `u64::MAX`；`Duration` 的 `+`
/// 在溢出时 **panic**（core/src/time.rs:1257），而 `saturating_add` 溢出到 `u64::MAX`——
/// 后者天然表示「已远超任何 TTL → 不新鲜」，符合语义且不 panic。
/// 单一 byte-range-spec 解析结果（RFC 9110 §15.3.6.1）。
#[derive(Debug)]
enum ByteRangeSpec {
    /// `bytes=a-b`（闭区间）。
    FromTo(u64, u64),
    /// `bytes=a-`（缺 last-byte-pos）。
    From(u64),
    /// `bytes=-n`（suffix）。
    Suffix(u64),
}

/// 解析 Range 头为单一 byte-range-spec：非 `bytes` 单位 / 多段 / 不可解析 /
/// 首段非法 → `None`（调用方透传网络既有分派）。
fn parse_byte_range_spec(value: &str) -> Option<ByteRangeSpec> {
    let (unit, spec) = value.split_once('=')?;
    if !unit.trim().eq_ignore_ascii_case("bytes") {
        return None;
    }
    let spec = spec.trim();
    if spec.is_empty() || spec.contains(',') {
        return None;
    }
    if let Some(suffix) = spec.strip_prefix('-') {
        return suffix.trim().parse::<u64>().ok().map(ByteRangeSpec::Suffix);
    }
    let (first, last) = spec.split_once('-')?;
    let first = first.trim().parse::<u64>().ok()?;
    match last.trim() {
        "" => Some(ByteRangeSpec::From(first)),
        last => last
            .trim()
            .parse::<u64>()
            .ok()
            .map(|last| ByteRangeSpec::FromTo(first, last)),
    }
}

/// 206 响应的部分内容记账解析（Content-Range `bytes <first>-<last>/<total>`）——
/// 跨度以实际 body 长度为准（语料数据 Content-Range end 与 body 长度不一致时
/// 按「已知范围 start+body.len()」闭合切片判据），非 206 / Content-Range 不可
/// 解析 → None。
fn parse_partial_span(response: &HttpResponse, request_headers: &[(String, String)]) -> Option<PartialSpan> {
    if response.status_code != 206 {
        return None;
    }
    let value = response.header("content-range")?;
    let rest = value.trim().strip_prefix("bytes")?.trim();
    let (range_part, total_part) = rest.split_once('/')?;
    let first = range_part.split('-').next()?.trim().parse::<u64>().ok()?;
    let total = match total_part.trim() {
        "*" => None,
        total => total.parse::<u64>().ok(),
    };
    let request_range = request_headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("range"))
        .map(|(_, value)| value.clone());
    Some(PartialSpan {
        start: first,
        total,
        request_range,
    })
}

fn current_age_secs(resident: std::time::Duration, initial_age_secs: u64) -> u64 {
    initial_age_secs.saturating_add(resident.as_secs())
}

fn request_accepts_fresh(policy: &RequestCacheControl, ttl_secs: u64, current_age_secs: u64) -> bool {
    if policy.no_cache {
        return false;
    }
    if policy.max_age.is_some_and(|max_age| current_age_secs > max_age) {
        return false;
    }
    policy
        .min_fresh
        .is_none_or(|min_fresh| ttl_secs.saturating_sub(current_age_secs) >= min_fresh)
}

fn request_accepts_stale(policy: &RequestCacheControl, must_revalidate: bool, stale_secs: u64) -> bool {
    if must_revalidate || policy.no_cache {
        return false;
    }
    matches!(policy.max_stale, Some(None)) || matches!(policy.max_stale, Some(Some(limit)) if stale_secs <= limit)
}

/// 用 304 响应的元数据字段更新 header 列表（RFC 9111 §4.3.4——同名替换，缺则追加；name 大小写不敏感）。
fn merge_header(headers: &mut Vec<(String, String)>, name: &str, value: &str) {
    for (n, v) in headers.iter_mut() {
        if n.eq_ignore_ascii_case(name) {
            *v = value.to_string();
            return;
        }
    }
    headers.push((name.to_string(), value.to_string()));
}

fn merge_304_headers(headers: &mut Vec<(String, String)>, response: &HttpResponse) {
    // RFC 9111 §4.3.4 → §3.2——304 的每个字段替换式并入存储响应（同名替换、缺则
    // 追加；name 大小写不敏感），例外仅——
    // - §3.1 存储例外：`Connection` 及其列举字段、逐跳语义字段（RFC 9110 §7.6.1）、
    //   代理字段 Proxy-Authenticate/Proxy-Authorization；
    // - `Content-Length`：MUST NOT 更新（§3.2 明列；「Content-* 前缀不是省略信号」
    //   ——304-update 语料的 Content-Test-Header 必须并入）；
    // - `Content-Range` / `Trailer`：自动处理并移除的字段（MAY 略；本实现不支持
    //   Range，不并入）。
    // https://www.rfc-editor.org/rfc/rfc9111#section-3.2
    let hop_by_hop = hop_by_hop_fields(response);
    let mut merged_vary = false;
    for (name, value) in &response.headers {
        let lower = name.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "content-length"
                | "content-range"
                | "trailer"
                | "connection"
                | "keep-alive"
                | "proxy-connection"
                | "transfer-encoding"
                | "upgrade"
                | "te"
                | "proxy-authenticate"
                | "proxy-authorization"
        ) || hop_by_hop.contains(&lower)
        {
            continue;
        }
        if lower == "vary" {
            if merged_vary {
                continue;
            }
            merged_vary = true;
            // Vary 是列表字段，可能按重复行到达——合并值单次写入，防止返回响应
            // 保留陈旧维度。
            if let Some(combined) = vary_header_value(response) {
                headers.retain(|(name, _)| !name.eq_ignore_ascii_case("vary"));
                headers.push(("vary".to_string(), combined));
            }
            continue;
        }
        merge_header(headers, &lower, value);
    }
}

/// `Connection` 头列举的逐跳字段名（小写，RFC 9110 §7.6.1）。
fn hop_by_hop_fields(response: &HttpResponse) -> Vec<String> {
    response
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("connection"))
        .flat_map(|(_, value)| value.split(','))
        .map(|field| field.trim().to_ascii_lowercase())
        .filter(|field| !field.is_empty())
        .collect()
}

fn merge_not_modified_metadata(cached: &mut CachedResponse, response: &HttpResponse) {
    if let Some(etag) = response.header("etag") {
        cached.etag = Some(etag.to_string());
    }
    if let Some(last_modified) = response.header("last-modified") {
        cached.last_modified = Some(last_modified.to_string());
    }
    merge_304_headers(&mut cached.headers, response);
}

fn conditional_from_validators(etag: &Option<String>, last_modified: &Option<String>) -> Vec<(String, String)> {
    let mut headers = Vec::new();
    if let Some(e) = etag {
        headers.push(("If-None-Match".to_string(), e.clone()));
    }
    if let Some(lm) = last_modified {
        headers.push(("If-Modified-Since".to_string(), lm.clone()));
    }
    headers
}

/// 全局共享 HTTP 缓存（性能门禁优化 S6，2026-08-08）。
///
/// webview（主文档缓存）、fetch_proxy（renderer IPC 路径）、net_pool（进程内
/// async 路径）共用同一份缓存——此前三处各自独立/缺失，同一 URL 在不同路径
/// 反复走网络。持久化对齐原 webview/fetch_proxy 的 `open_persistent` 行为。
pub fn shared_http_cache() -> std::sync::Arc<std::sync::Mutex<HttpCache>> {
    static CACHE: std::sync::OnceLock<std::sync::Arc<std::sync::Mutex<HttpCache>>> = std::sync::OnceLock::new();
    CACHE
        .get_or_init(|| std::sync::Arc::new(std::sync::Mutex::new(HttpCache::open_persistent())))
        .clone()
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::HttpResponse;

    fn make_response(status: u16, body: &[u8], headers: Vec<(&str, &str)>) -> HttpResponse {
        HttpResponse {
            status_code: status,
            headers: headers
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            body: body.to_vec(),
            url: "https://example.com/test".to_string(),
            redirect_count: 0,
        }
    }

    #[test]
    fn test_cache_new() {
        let cache = HttpCache::new();
        assert_eq!(cache.len(), 0);
        assert!(cache.is_empty());
    }

    // ── 部分内容 Range 视图（RFC 9111 §3.1——http-cache partial 语料判据矩阵）──

    fn req_headers(pairs: Vec<(&str, &str)>) -> Vec<(String, String)> {
        pairs.into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn slice_parts(outcome: Option<RangeOutcome>) -> (u16, Vec<u8>, String) {
        match outcome {
            Some(RangeOutcome::Slice(cached)) => {
                let content_range = cached
                    .headers
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case("content-range"))
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default();
                (cached.status_code, cached.body, content_range)
            }
            other => panic!("want Slice, got {other:?}"),
        }
    }

    /// 存入语料 stores-partial 形（206 bytes 4-9/10 body "01234"）。
    fn put_partial(cache: &mut HttpCache, content_range: &str, with_range: bool) {
        let resp = make_response(
            206,
            b"01234",
            vec![("cache-control", "max-age=3600"), ("content-range", content_range)],
        );
        let rh = req_headers(if with_range {
            vec![("Range", "bytes=-5")]
        } else {
            vec![]
        });
        assert!(cache.put_with_headers("https://example.com/test", &rh, &resp));
    }

    #[test]
    fn partial_same_range_replays_verbatim() {
        // face 1：bytes=-5 存储后同值复请求 → None（既有 Hit 原样回放）。
        let mut cache = HttpCache::new();
        put_partial(&mut cache, "bytes 4-9/10", true);
        assert!(
            cache
                .range_view("https://example.com/test", &req_headers(vec![("Range", "bytes=-5")]))
                .is_none()
        );
    }

    #[test]
    fn complete_entry_serves_smaller_ranges() {
        // faces 2-4：完整条目 bytes=0-1 / bytes=1- / bytes=-1 → 206 切片，体即全长。
        let mut cache = HttpCache::new();
        let resp = make_response(200, b"0123456789A", vec![("cache-control", "max-age=3600")]);
        assert!(cache.put_with_headers("https://example.com/test", &[], &resp));
        let (status, body, cr) =
            slice_parts(cache.range_view("https://example.com/test", &req_headers(vec![("Range", "bytes=0-1")])));
        assert_eq!(
            (status, body.as_slice(), cr.as_str()),
            (206, b"01".as_slice(), "bytes 0-1/11")
        );
        let (_, body, cr) =
            slice_parts(cache.range_view("https://example.com/test", &req_headers(vec![("Range", "bytes=1-")])));
        assert_eq!(
            (body.as_slice(), cr.as_str()),
            (b"123456789A".as_slice(), "bytes 1-10/11")
        );
        let (_, body, cr) =
            slice_parts(cache.range_view("https://example.com/test", &req_headers(vec![("Range", "bytes=-1")])));
        assert_eq!((body.as_slice(), cr.as_str()), (b"A".as_slice(), "bytes 10-10/11"));
    }

    #[test]
    fn partial_entry_serves_in_span_ranges() {
        // faces 6-8：部分条目 [4,9) 内 bytes=6-8 / bytes=6- / bytes=-1 → 切片。
        let mut cache = HttpCache::new();
        put_partial(&mut cache, "bytes 4-9/10", true);
        let (status, body, cr) =
            slice_parts(cache.range_view("https://example.com/test", &req_headers(vec![("Range", "bytes=6-8")])));
        assert_eq!(
            (status, body.as_slice(), cr.as_str()),
            (206, b"234".as_slice(), "bytes 6-8/10")
        );
        let (_, body, cr) =
            slice_parts(cache.range_view("https://example.com/test", &req_headers(vec![("Range", "bytes=6-")])));
        assert_eq!((body.as_slice(), cr.as_str()), (b"234".as_slice(), "bytes 6-8/10"));
        let (_, body, cr) =
            slice_parts(cache.range_view("https://example.com/test", &req_headers(vec![("Range", "bytes=-1")])));
        assert_eq!((body.as_slice(), cr.as_str()), (b"4".as_slice(), "bytes 8-8/10"));
    }

    #[test]
    fn partial_entry_plain_get_needs_completion() {
        // face 9：bytes 0-4/10 存储后无 Range GET → CompleteFrom{5}。
        let mut cache = HttpCache::new();
        put_partial(&mut cache, "bytes 0-4/10", true);
        match cache.range_view("https://example.com/test", &[]) {
            Some(RangeOutcome::CompleteFrom { missing_from }) => assert_eq!(missing_from, 5),
            other => panic!("want CompleteFrom, got {other:?}"),
        }
    }

    #[test]
    fn unsatisfiable_and_multi_range_pass_through() {
        // 多段 / 非 bytes 单位 / 越界首偏移 → None（网络透传既有分派）。
        let mut cache = HttpCache::new();
        let resp = make_response(200, b"01234567890", vec![("cache-control", "max-age=3600")]);
        assert!(cache.put_with_headers("https://example.com/test", &[], &resp));
        for spec in ["bytes=0-1,3-4", "items=0-1", "bytes=99-", "bytes=abc", ""] {
            assert!(
                cache
                    .range_view("https://example.com/test", &req_headers(vec![("Range", spec)]))
                    .is_none(),
                "spec {spec:?} should pass through"
            );
        }
    }

    #[test]
    fn revalidate_only_and_stale_entries_bypass_range_view() {
        // pragma/no-cache 降级条目（仅再验证）与 stale 条目 → None（条件再验证臂）。
        let mut cache = HttpCache::new();
        put_partial(&mut cache, "bytes 4-9/10", false);
        // 复写为仅再验证形态（pragma-no-cache 语料同面：降级由 storable_mode 产生）。
        let pragma_resp = make_response(
            206,
            b"01234",
            vec![
                ("cache-control", "max-age=3600, public"),
                ("content-range", "bytes 4-9/10"),
                ("pragma", "no-cache"),
            ],
        );
        assert!(cache.put_with_headers(
            "https://example.com/test",
            &req_headers(vec![("Range", "bytes=-5")]),
            &pragma_resp
        ));
        assert!(
            cache
                .range_view("https://example.com/test", &req_headers(vec![("Range", "bytes=6-8")]))
                .is_none()
        );
        let _ = cache; // revalidate_only 分支覆盖完成
    }

    #[test]
    fn test_cache_put_get() {
        let mut cache = HttpCache::new();
        let resp = make_response(200, b"hello", vec![("cache-control", "max-age=60")]);
        assert!(cache.put("https://example.com/test", &resp));
        assert_eq!(cache.len(), 1);

        let cached = cache.get("https://example.com/test").unwrap();
        assert_eq!(cached.body, b"hello");
        assert_eq!(cached.status_code, 200);
    }

    #[test]
    fn test_cache_no_store() {
        let mut cache = HttpCache::new();
        let resp = make_response(200, b"hello", vec![("cache-control", "no-store")]);
        assert!(!cache.put("https://example.com/test", &resp));
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn test_cache_miss() {
        let mut cache = HttpCache::new();
        assert!(cache.get("https://example.com/notexist").is_none());
    }

    #[test]
    fn test_cache_remove() {
        let mut cache = HttpCache::new();
        let resp = make_response(200, b"hello", vec![("cache-control", "max-age=60")]);
        cache.put("https://example.com/test", &resp);
        assert!(cache.remove("https://example.com/test"));
        assert!(cache.get("https://example.com/test").is_none());
    }

    #[test]
    fn test_cache_clear() {
        let mut cache = HttpCache::new();
        let resp = make_response(200, b"hello", vec![("cache-control", "max-age=60")]);
        cache.put("https://example.com/a", &resp);
        cache.put("https://example.com/b", &resp);
        cache.clear();
        assert_eq!(cache.len(), 0);
    }

    /// T13 S6：shrink_to_bytes LRU 尾淘汰至预算内，promote 过的条目存活。
    #[test]
    fn t13_shrink_to_bytes_evicts_lru_tail() {
        let mut cache = HttpCache::new();
        cache.put(
            "https://example.com/a",
            &make_response(200, b"aaaa", vec![("cache-control", "max-age=60")]),
        );
        cache.put(
            "https://example.com/b",
            &make_response(200, b"bb", vec![("cache-control", "max-age=60")]),
        );
        cache.put(
            "https://example.com/c",
            &make_response(200, b"ccc", vec![("cache-control", "max-age=60")]),
        );
        assert_eq!(cache.total_bytes(), 9);
        // 命中最旧条目提升 LRU 序（尾变为 b、c）。
        assert!(matches!(
            cache.lookup("https://example.com/a", &[]),
            CacheLookup::Hit(_)
        ));
        let evicted = cache.shrink_to_bytes(4);
        assert_eq!(evicted, 2, "LRU 尾 b、c 先淘汰（a 已 promote）");
        assert!(cache.total_bytes() <= 4);
        assert!(cache.contains("https://example.com/a"), "promote 过的条目存活");
        assert!(!cache.contains("https://example.com/b"));
        assert!(!cache.contains("https://example.com/c"));
        // 预算内零淘汰；空缓存零淘汰。
        assert_eq!(cache.shrink_to_bytes(8 * 1024 * 1024), 0);
        let mut empty = HttpCache::new();
        assert_eq!(empty.shrink_to_bytes(0), 0);
    }

    /// T13 S6：收缩只动内存层——磁盘条目保留（cache-by-design 持久面，miss 回源兜底）。
    #[test]
    fn t13_shrink_keeps_disk_layer() {
        let root = std::env::temp_dir().join(format!("zw-t13-shrink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("temp cache dir");
        let disk_bytes = {
            let mut cache = HttpCache::open_persistent_at(&root);
            cache.put(
                "https://example.com/a",
                &make_response(200, b"aaaa", vec![("cache-control", "max-age=60")]),
            );
            cache.put(
                "https://example.com/b",
                &make_response(200, b"bb", vec![("cache-control", "max-age=60")]),
            );
            let before = cache.disk_bytes();
            assert!(before > 0, "磁盘层应已落盘");
            cache.shrink_to_bytes(0);
            assert_eq!(cache.len(), 0, "内存层清空");
            assert_eq!(cache.disk_bytes(), before, "磁盘层不随收缩删除");
            before
        };
        // 重开验证磁盘条目仍在（独立实例读同一目录）。
        let reopened = HttpCache::open_persistent_at(&root);
        assert!(reopened.disk_bytes() >= disk_bytes - 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_cache_max_age() {
        let mut cache = HttpCache::new();
        let resp = make_response(200, b"hello", vec![("cache-control", "max-age=3600")]);
        assert!(cache.put("https://example.com/test", &resp));
        assert!(cache.contains("https://example.com/test"));
    }

    #[test]
    fn test_cache_no_cache_directive() {
        let mut cache = HttpCache::new();
        let resp = make_response(200, b"hello", vec![("cache-control", "no-cache"), ("etag", "\"abc\"")]);
        assert!(cache.put("https://example.com/test", &resp));
        match cache.lookup("https://example.com/test", &[]) {
            CacheLookup::Revalidate { .. } => {}
            other => panic!("expected revalidate-only lookup, got {other:?}"),
        }
        assert!(cache.get("https://example.com/test").is_none());
    }

    #[test]
    fn test_cache_vary_multi_field() {
        let mut cache = HttpCache::new();
        let req = vec![
            ("Accept-Encoding".into(), "gzip".into()),
            ("Accept-Language".into(), "en".into()),
        ];
        let resp = HttpResponse {
            status_code: 200,
            headers: vec![
                ("Cache-Control".into(), "max-age=60".into()),
                ("Vary".into(), "Accept-Encoding, Accept-Language".into()),
            ],
            body: b"vary-body".to_vec(),
            url: "https://example.com/vary".into(),
            redirect_count: 0,
        };
        assert!(cache.put_with_headers("https://example.com/vary", &req, &resp));
        let hit = cache.lookup("https://example.com/vary", &req);
        assert!(matches!(hit, CacheLookup::Hit(_)));
        let wrong_lang = vec![
            ("Accept-Encoding".into(), "gzip".into()),
            ("Accept-Language".into(), "fr".into()),
        ];
        assert!(matches!(
            cache.lookup("https://example.com/vary", &wrong_lang),
            CacheLookup::Miss
        ));
    }

    #[test]
    fn test_cache_etag() {
        let mut cache = HttpCache::new();
        let resp = make_response(
            200,
            b"hello",
            vec![("cache-control", "max-age=60"), ("etag", "\"abc123\"")],
        );
        cache.put("https://example.com/test", &resp);
        let cached = cache.get("https://example.com/test").unwrap();
        assert_eq!(cached.etag, Some("\"abc123\"".to_string()));
    }

    /// R3231：304 Not Modified 须并入 304 的元数据 header（RFC 9111 §4.3.4）——
    /// 旧 not_modified 仅更 etag/last_modified 便捷字段，headers Vec 保留旧 Cache-Control/etag，
    /// 致返回调用方（JS response.headers）+ 内存持久化的头为旧值。
    #[test]
    fn test_cache_304_merges_metadata_headers_r3231() {
        let mut cache = HttpCache::new();
        // 存 200：Cache-Control: max-age=60 + ETag "v1" + 旧 Expires。
        let resp = make_response(
            200,
            b"hello",
            vec![
                ("cache-control", "max-age=60"),
                ("etag", "\"v1\""),
                ("expires", "Wed, 21 Oct 2015 07:28:00 GMT"),
            ],
        );
        cache.put("https://example.com/test", &resp);

        // 304 携新 Cache-Control: max-age=300 + ETag "v2"。
        let not_mod = make_response(304, b"", vec![("cache-control", "max-age=300"), ("etag", "\"v2\"")]);
        let cached = cache
            .not_modified("https://example.com/test", &[], &not_mod)
            .expect("304 须刷新缓存条目");

        let header_val = |name: &str| {
            cached
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str())
        };
        // R3231：返回的 headers 须反映 304 的元数据（旧 max-age=60 / "v1" 被替换）。
        assert_eq!(
            header_val("cache-control"),
            Some("max-age=300"),
            "304 的 Cache-Control 须并入 headers"
        );
        assert_eq!(header_val("etag"), Some("\"v2\""), "304 的 ETag 须并入 headers");
        assert_eq!(cached.etag, Some("\"v2\"".to_string()), "etag 便捷字段亦更新");
        // body + status 仍为缓存的 200（304 仅 revalidate，不替换 body）。
        assert_eq!(cached.body, b"hello");
        assert_eq!(cached.status_code, 200);
    }

    #[test]
    fn memory_304_refreshes_validators_for_the_next_request() {
        let mut cache = HttpCache::new();
        let url = "https://example.com/rotating-validator";
        let original = make_response(
            200,
            b"body",
            vec![
                ("cache-control", "no-cache"),
                ("etag", "\"v1\""),
                ("last-modified", "Wed, 21 Oct 2015 07:28:00 GMT"),
            ],
        );
        assert!(cache.put(url, &original));
        assert_eq!(
            cache.conditional_headers(url),
            vec![
                ("If-None-Match".to_string(), "\"v1\"".to_string()),
                (
                    "If-Modified-Since".to_string(),
                    "Wed, 21 Oct 2015 07:28:00 GMT".to_string(),
                ),
            ]
        );

        let not_modified = make_response(
            304,
            b"",
            vec![
                ("cache-control", "no-cache"),
                ("etag", "\"v2\""),
                ("last-modified", "Thu, 22 Oct 2015 07:28:00 GMT"),
            ],
        );
        let validated = cache
            .not_modified(url, &[], &not_modified)
            .expect("304 must reuse the stored representation");
        assert_eq!(validated.body, b"body");
        assert_eq!(validated.etag.as_deref(), Some("\"v2\""));
        assert_eq!(
            cache.conditional_headers(url),
            vec![
                ("If-None-Match".to_string(), "\"v2\"".to_string()),
                (
                    "If-Modified-Since".to_string(),
                    "Thu, 22 Oct 2015 07:28:00 GMT".to_string(),
                ),
            ],
            "later revalidation must use validators returned by the 304"
        );
    }

    #[test]
    fn disk_304_promotion_uses_refreshed_validators() {
        let dir = std::env::temp_dir().join(format!(
            "zero-http-cache-304-promoted-validators-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let url = "https://example.com/disk-rotating-validator";
        let original = make_response(
            200,
            b"disk body",
            vec![
                ("cache-control", "no-cache"),
                ("etag", "\"v1\""),
                ("last-modified", "Wed, 21 Oct 2015 07:28:00 GMT"),
            ],
        );
        {
            let mut writer = HttpCache::open_persistent_at(&dir);
            assert!(writer.put(url, &original));
        }

        let mut reopened = HttpCache::open_persistent_at(&dir);
        assert!(matches!(reopened.lookup(url, &[]), CacheLookup::Revalidate { .. }));
        let not_modified = make_response(
            304,
            b"",
            vec![
                ("cache-control", "no-cache"),
                ("etag", "\"v2\""),
                ("last-modified", "Thu, 22 Oct 2015 07:28:00 GMT"),
            ],
        );
        let validated = reopened
            .not_modified(url, &[], &not_modified)
            .expect("304 must reuse the disk representation");
        assert_eq!(validated.body, b"disk body");
        assert_eq!(validated.etag.as_deref(), Some("\"v2\""));
        assert_eq!(
            reopened.conditional_headers(url),
            vec![
                ("If-None-Match".to_string(), "\"v2\"".to_string()),
                (
                    "If-Modified-Since".to_string(),
                    "Thu, 22 Oct 2015 07:28:00 GMT".to_string(),
                ),
            ],
            "disk-only revalidation promoted into memory must use updated validators"
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cache_304_vary_change_invalidates_old_memory_variant() {
        let mut cache = HttpCache::new();
        let url = "https://example.com/language";
        let english = [("Accept-Language".into(), "en".into())];
        let french = [("Accept-Language".into(), "fr".into())];
        let original = make_response(
            200,
            b"english body",
            vec![("cache-control", "no-cache"), ("etag", "\"shared\"")],
        );
        assert!(cache.put_with_headers(url, &english, &original));

        let not_modified = make_response(
            304,
            b"",
            vec![
                ("cache-control", "max-age=60"),
                ("etag", "\"shared\""),
                ("vary", "Accept-Language"),
            ],
        );
        let validated = cache
            .not_modified(url, &english, &not_modified)
            .expect("304 uses the stored representation for this request");
        assert_eq!(validated.body, b"english body");
        assert!(
            validated
                .headers
                .iter()
                .any(|(name, value)| name.eq_ignore_ascii_case("vary") && value == "Accept-Language")
        );

        assert!(matches!(cache.lookup(url, &english), CacheLookup::Miss));
        assert!(matches!(cache.lookup(url, &french), CacheLookup::Miss));
    }

    #[test]
    fn cache_304_repeated_vary_lines_invalidate_old_memory_key() {
        let mut cache = HttpCache::new();
        let url = "https://example.com/encoded-language";
        let english_gzip = vec![
            ("Accept-Language".into(), "en".into()),
            ("Accept-Encoding".into(), "gzip".into()),
        ];
        let english_br = vec![
            ("Accept-Language".into(), "en".into()),
            ("Accept-Encoding".into(), "br".into()),
        ];
        let mut original = make_response(
            200,
            b"english gzip representation",
            vec![
                ("cache-control", "no-cache"),
                ("etag", "\"shared\""),
                ("vary", "Accept-Language"),
            ],
        );
        original.url = url.to_string();
        assert!(cache.put_with_headers(url, &english_gzip, &original));

        let mut not_modified = make_response(
            304,
            b"",
            vec![
                ("cache-control", "max-age=60"),
                ("etag", "\"shared\""),
                ("vary", "Accept-Language"),
                ("Vary", "Accept-Encoding"),
            ],
        );
        not_modified.url = url.to_string();
        let validated = cache
            .not_modified(url, &english_gzip, &not_modified)
            .expect("the in-flight validated request may use its cached body");
        assert_eq!(validated.body, b"english gzip representation");
        let vary_headers = validated
            .headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("vary"))
            .map(|(_, value)| value.as_str())
            .collect::<Vec<_>>();
        assert_eq!(vary_headers, ["Accept-Language, Accept-Encoding"]);

        assert!(matches!(cache.lookup(url, &english_gzip), CacheLookup::Miss));
        assert!(matches!(cache.lookup(url, &english_br), CacheLookup::Miss));
    }

    #[test]
    fn cache_304_vary_change_invalidates_persistent_variant() {
        let dir = std::env::temp_dir().join(format!(
            "zero-http-cache-vary-304-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let url = "https://example.com/language";
        let english = [("Accept-Language".into(), "en".into())];
        let french = [("Accept-Language".into(), "fr".into())];
        {
            let mut cache = HttpCache::open_persistent_at(&dir);
            let original = make_response(
                200,
                b"english body",
                vec![("cache-control", "no-cache"), ("etag", "\"shared\"")],
            );
            assert!(cache.put_with_headers(url, &english, &original));
        }

        let mut reopened = HttpCache::open_persistent_at(&dir);
        assert!(matches!(reopened.lookup(url, &english), CacheLookup::Revalidate { .. }));
        let not_modified = make_response(
            304,
            b"",
            vec![
                ("cache-control", "max-age=60"),
                ("etag", "\"shared\""),
                ("vary", "Accept-Language"),
            ],
        );
        let validated = reopened
            .not_modified(url, &english, &not_modified)
            .expect("304 uses the stored representation for this request");
        assert_eq!(validated.body, b"english body");
        assert!(matches!(reopened.lookup(url, &french), CacheLookup::Miss));
        drop(reopened);

        let mut disk = DiskHttpCache::open(&dir).unwrap();
        assert!(disk.read(url).is_none(), "changed Vary must remove the old disk key");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cache_304_repeated_vary_lines_invalidate_old_persistent_key() {
        let dir = std::env::temp_dir().join(format!(
            "zero-http-cache-repeated-vary-304-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let url = "https://example.com/encoded-language";
        let english_gzip = vec![
            ("Accept-Language".into(), "en".into()),
            ("Accept-Encoding".into(), "gzip".into()),
        ];
        let english_br = vec![
            ("Accept-Language".into(), "en".into()),
            ("Accept-Encoding".into(), "br".into()),
        ];
        let mut original = make_response(
            200,
            b"english gzip representation",
            vec![
                ("cache-control", "no-cache"),
                ("etag", "\"shared\""),
                ("vary", "Accept-Language"),
            ],
        );
        original.url = url.to_string();
        let old_key = cache_store_key(url, &english_gzip, &original);
        {
            let mut cache = HttpCache::open_persistent_at(&dir);
            assert!(cache.put_with_headers(url, &english_gzip, &original));
        }

        let mut reopened = HttpCache::open_persistent_at(&dir);
        assert!(matches!(
            reopened.lookup(url, &english_gzip),
            CacheLookup::Revalidate { .. }
        ));
        let mut not_modified = make_response(
            304,
            b"",
            vec![
                ("cache-control", "max-age=60"),
                ("etag", "\"shared\""),
                ("vary", "Accept-Language"),
                ("Vary", "Accept-Encoding"),
            ],
        );
        not_modified.url = url.to_string();
        let validated = reopened
            .not_modified(url, &english_gzip, &not_modified)
            .expect("the in-flight validated request may use its cached body");
        assert_eq!(validated.body, b"english gzip representation");
        assert!(matches!(reopened.lookup(url, &english_br), CacheLookup::Miss));
        drop(reopened);

        let mut disk = DiskHttpCache::open(&dir).unwrap();
        assert!(
            disk.read(&old_key).is_none(),
            "old key must not ignore the new Vary dimension"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn test_cache_304_no_store_returns_body_and_invalidates_entry() {
        let mut cache = HttpCache::new();
        let url = "https://example.com/no-store.js";
        let original = make_response(
            200,
            b"validated body",
            vec![("cache-control", "max-age=3600"), ("etag", "\"v1\"")],
        );
        assert!(cache.put(url, &original));

        let not_modified = make_response(304, b"", vec![("cache-control", "no-store")]);
        let cached = cache
            .not_modified(url, &[], &not_modified)
            .expect("304 should use the stored body for this request");

        assert_eq!(cached.body, b"validated body");
        assert!(
            cached
                .headers
                .iter()
                .any(|(name, value)| name.eq_ignore_ascii_case("cache-control") && value == "no-store")
        );
        assert!(matches!(cache.lookup(url, &[]), CacheLookup::Miss));
    }

    /// R3233：RFC 9111 §4.2.3——响应的 `Age` 头（CDN/共享缓存上报）须计入新鲜度：
    /// `current_age = initial_age + resident_time`，`fresh ⇔ current_age < lifetime`。
    /// 旧实现忽略 Age，把 CDN 已存活 N 秒的响应当全新鲜 → 可能服务过期内容。
    #[test]
    fn test_cache_age_header_reduces_freshness_r3233() {
        let mut cache = HttpCache::new();
        // Age(150) > max-age(100) → 接收时 current_age=150 已过期 → 须 Revalidate（有 ETag）。
        let aged = make_response(
            200,
            b"cdn",
            vec![("cache-control", "max-age=100"), ("age", "150"), ("etag", "\"v1\"")],
        );
        assert!(cache.put("https://example.com/aged", &aged));
        match cache.lookup("https://example.com/aged", &[]) {
            CacheLookup::Revalidate { .. } => {}
            other => panic!("Age>max-age 须判过期→Revalidate，got {other:?}"),
        }
        // 对照：无 Age，max-age=100 → 立即查为 Hit（resident_time≈0 < 100）。
        let fresh = make_response(
            200,
            b"fresh",
            vec![("cache-control", "max-age=100"), ("etag", "\"v1\"")],
        );
        assert!(cache.put("https://example.com/fresh", &fresh));
        match cache.lookup("https://example.com/fresh", &[]) {
            CacheLookup::Hit(_) => {}
            other => panic!("无 Age 的 max-age=100 须 Hit，got {other:?}"),
        }
    }

    /// R3233：RFC 9111 §4.2.3 apparent_age——`Date` 头在远过去表明响应早已在源站生成（过期）。
    #[test]
    fn test_cache_date_apparent_age_r3233() {
        let mut cache = HttpCache::new();
        let stale = make_response(
            200,
            b"old",
            vec![
                ("cache-control", "max-age=100"),
                ("date", "Wed, 21 Oct 2015 07:28:00 GMT"),
                ("etag", "\"v1\""),
            ],
        );
        assert!(cache.put("https://example.com/date-stale", &stale));
        match cache.lookup("https://example.com/date-stale", &[]) {
            CacheLookup::Revalidate { .. } => {}
            other => panic!("远过去 Date 的 apparent_age 须判过期→Revalidate，got {other:?}"),
        }
    }

    #[test]
    fn test_cache_conditional_headers() {
        let mut cache = HttpCache::new();
        let resp = make_response(
            200,
            b"hello",
            vec![
                ("cache-control", "max-age=60"),
                ("etag", "\"abc\""),
                ("last-modified", "Wed, 21 Oct 2015 07:28:00 GMT"),
            ],
        );
        cache.put("https://example.com/test", &resp);

        let headers = cache.conditional_headers("https://example.com/test");
        assert!(headers.iter().any(|(k, v)| k == "If-None-Match" && v == "\"abc\""));
        assert!(headers.iter().any(|(k, _)| k == "If-Modified-Since"));
    }

    #[test]
    fn test_cache_lru_eviction() {
        let mut cache = HttpCache::with_config(3, 1024 * 1024);
        let resp = make_response(200, b"a", vec![("cache-control", "max-age=60")]);

        cache.put("https://a.com", &resp);
        cache.put("https://b.com", &resp);
        cache.put("https://c.com", &resp);
        assert_eq!(cache.len(), 3);

        // 插入第 4 个应淘汰第 1 个
        cache.put("https://d.com", &resp);
        assert_eq!(cache.len(), 3);
        assert!(cache.get("https://a.com").is_none());
        assert!(cache.get("https://d.com").is_some());
    }

    #[test]
    fn test_cache_lru_promote() {
        let mut cache = HttpCache::with_config(3, 1024 * 1024);
        let resp = make_response(200, b"a", vec![("cache-control", "max-age=60")]);

        cache.put("https://a.com", &resp);
        cache.put("https://b.com", &resp);
        cache.put("https://c.com", &resp);

        // 访问 a，提升其 LRU 顺序
        cache.get("https://a.com");

        // 插入 d 应淘汰 b（现在是最旧的）
        cache.put("https://d.com", &resp);
        assert!(cache.get("https://a.com").is_some()); // a 被提升，不应被淘汰
        assert!(cache.get("https://b.com").is_none()); // b 应被淘汰
    }

    #[test]
    fn test_cache_total_bytes() {
        let mut cache = HttpCache::new();
        let resp = make_response(200, b"12345", vec![("cache-control", "max-age=60")]);
        cache.put("https://a.com", &resp);
        cache.put("https://b.com", &resp);
        assert_eq!(cache.total_bytes(), 10);
    }

    #[test]
    fn test_cache_byte_limit_eviction() {
        let mut cache = HttpCache::with_config(100, 10); // 只有 10 字节空间
        let resp = make_response(200, b"12345678", vec![("cache-control", "max-age=60")]); // 8 字节
        cache.put("https://a.com", &resp);
        assert_eq!(cache.len(), 1);

        // 插入第二个 8 字节条目（需要 16 字节，但上限 10）
        // 应淘汰第一个
        cache.put("https://b.com", &resp);
        assert!(cache.get("https://a.com").is_none());
        assert!(cache.get("https://b.com").is_some());
    }

    #[test]
    fn test_cache_non_cacheable_status() {
        // RFC 9111 §3（http-cache goal M3）——显式新鲜度（max-age）在场时任意 final
        // 状态可存（status 语料 fresh-500 腿）；无可存依据的状态不存。
        let mut cache = HttpCache::new();
        let explicit = make_response(500, b"error", vec![("cache-control", "max-age=60")]);
        assert!(cache.put("https://example.com/explicit", &explicit));
        let mut cache = HttpCache::new();
        let bare = make_response(500, b"error", vec![]);
        assert!(!cache.put("https://example.com/test", &bare));
    }

    #[test]
    fn test_cache_expires_header() {
        let mut cache = HttpCache::new();
        // 无 Cache-Control，使用 Expires
        let resp = make_response(200, b"hello", vec![("expires", "Sun, 06 Nov 2099 08:49:37 GMT")]);
        assert!(cache.put("https://example.com/test", &resp));
        assert!(cache.get("https://example.com/test").is_some());
    }

    #[test]
    fn test_cache_contains() {
        let mut cache = HttpCache::new();
        assert!(!cache.contains("https://example.com/test"));
        let resp = make_response(200, b"hello", vec![("cache-control", "max-age=60")]);
        cache.put("https://example.com/test", &resp);
        assert!(cache.contains("https://example.com/test"));
    }

    #[test]
    fn test_cache_update_overwrites() {
        let mut cache = HttpCache::new();
        let resp1 = make_response(200, b"old", vec![("cache-control", "max-age=60")]);
        cache.put("https://example.com/test", &resp1);

        let resp2 = make_response(200, b"new", vec![("cache-control", "max-age=60")]);
        cache.put("https://example.com/test", &resp2);

        let cached = cache.get("https://example.com/test").unwrap();
        assert_eq!(cached.body, b"new");
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn test_parse_http_date() {
        let ts = crate::cookie::parse_expires_date("Sun, 06 Nov 1994 08:49:37 GMT").unwrap();
        assert!(ts > 0, "应返回有效的 Unix 时间戳");
    }

    #[test]
    fn test_cached_response_into_response() {
        let cached = CachedResponse {
            body: vec![1, 2, 3],
            headers: vec![("content-type".to_string(), "text/html".to_string())],
            status_code: 200,
            url: "https://example.com".to_string(),
            etag: None,
            last_modified: None,
        };
        let resp = cached.into_response();
        assert_eq!(resp.body, vec![1, 2, 3]);
        assert_eq!(resp.status_code, 200);
    }

    #[test]
    fn test_cache_no_cache_control_no_ttl() {
        let mut cache = HttpCache::new();
        // 无 Cache-Control 也无 Expires，不应缓存
        let resp = make_response(200, b"hello", vec![]);
        assert!(!cache.put("https://example.com/test", &resp));
    }

    #[test]
    fn test_cache_s_maxage_ignored_by_private_cache_r3392() {
        // R3392：s-maxage 仅对共享缓存生效（RFC 9111 §4.2.1）；浏览器为私有缓存，须忽略 s-maxage。
        // 仅 s-maxage（无 max-age/Expires/validator）→ 私有缓存不可存（无新鲜期来源）。
        let mut cache = HttpCache::new();
        let resp = make_response(200, b"hello", vec![("cache-control", "s-maxage=3600")]);
        assert!(
            !cache.put("https://example.com/test", &resp),
            "仅 s-maxage（无 max-age）的响应在私有浏览器缓存中不可存"
        );
        assert!(cache.get("https://example.com/test").is_none());

        // s-maxage + max-age → 私有缓存须用 max-age（忽略 s-maxage）。
        let mut cache2 = HttpCache::new();
        let resp2 = make_response(200, b"hi", vec![("cache-control", "s-maxage=3600, max-age=60")]);
        assert!(cache2.put("https://example.com/test", &resp2));
        // 命中 → 用 max-age=60 新鲜期（非 s-maxage=3600）；此处仅验可存 + 命中（新鲜期内）。
        assert_eq!(cache2.get("https://example.com/test").unwrap().body, b"hi");
    }

    #[test]
    fn test_cache_must_revalidate_still_caches() {
        // must-revalidate 允许缓存但在过期后必须重新验证
        let mut cache = HttpCache::new();
        let resp = make_response(200, b"hello", vec![("cache-control", "max-age=60, must-revalidate")]);
        assert!(cache.put("https://example.com/test", &resp));
        assert!(cache.get("https://example.com/test").is_some());
    }

    #[test]
    fn test_cache_private_still_caches() {
        // 私有缓存在浏览器端是允许的
        let mut cache = HttpCache::new();
        let resp = make_response(200, b"private data", vec![("cache-control", "private, max-age=60")]);
        assert!(cache.put("https://example.com/test", &resp));
    }

    #[test]
    fn test_cache_different_urls_independent() {
        let mut cache = HttpCache::new();
        let resp_a = make_response(200, b"page a", vec![("cache-control", "max-age=60")]);
        let resp_b = make_response(200, b"page b", vec![("cache-control", "max-age=60")]);
        cache.put("https://a.com/page", &resp_a);
        cache.put("https://b.com/page", &resp_b);
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.get("https://a.com/page").unwrap().body, b"page a");
        assert_eq!(cache.get("https://b.com/page").unwrap().body, b"page b");
    }

    #[test]
    fn test_cache_remove_nonexistent() {
        let mut cache = HttpCache::new();
        assert!(!cache.remove("https://example.com/notexist"));
    }

    #[test]
    fn test_cache_default() {
        let cache = HttpCache::default();
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn test_cache_zero_max_entries() {
        let mut cache = HttpCache::with_config(0, 1024);
        let resp = make_response(200, b"hello", vec![("cache-control", "max-age=60")]);
        // max_entries=0 时不应缓存任何条目
        assert!(!cache.put("https://example.com/test", &resp));
    }

    #[test]
    fn test_cache_multiple_etag_last_modified() {
        let mut cache = HttpCache::new();
        let resp = make_response(
            200,
            b"hello",
            vec![
                ("cache-control", "max-age=60"),
                ("etag", "\"v2\""),
                ("last-modified", "Thu, 01 Jan 2026 00:00:00 GMT"),
            ],
        );
        cache.put("https://example.com/test", &resp);
        let headers = cache.conditional_headers("https://example.com/test");
        assert_eq!(headers.len(), 2);
        let etag_header = headers.iter().find(|(k, _)| k == "If-None-Match").unwrap();
        assert_eq!(etag_header.1, "\"v2\"");
    }

    #[test]
    fn test_conditional_headers_no_entry() {
        let cache = HttpCache::new();
        let headers = cache.conditional_headers("https://example.com/notexist");
        assert!(headers.is_empty());
    }

    #[test]
    fn test_cacheable_status_codes() {
        // 200, 203, 204, 206, 300, 301, 302, 304, 307, 308, 404, 405, 410, 414, 501
        let cacheable = [200, 203, 204, 300, 301, 302, 304, 307, 308, 404, 410];
        let mut cache = HttpCache::new();
        for status in cacheable {
            let resp = make_response(status, b"body", vec![("cache-control", "max-age=60")]);
            assert!(
                cache.put(&format!("https://example.com/{status}"), &resp),
                "status {status} should be cacheable"
            );
        }
        assert_eq!(cache.len(), cacheable.len());
    }

    #[test]
    fn test_non_cacheable_status_codes() {
        // RFC 9111 §3（http-cache goal M3）——无可存依据（无 public/private/Expires/
        // max-age，状态码亦非启发式可缓存集）的 final 状态不存；同样的状态带显式
        // `max-age` 则可存（status 语料 fresh 腿语义）。
        let non_cacheable_without_basis = [201, 205, 400, 403, 500, 502, 503];
        let mut cache = HttpCache::new();
        for status in non_cacheable_without_basis {
            let resp = make_response(status, b"body", vec![]);
            assert!(
                !cache.put(&format!("https://example.com/{status}"), &resp),
                "status {status} without storage basis should not be cacheable"
            );
        }
        assert_eq!(cache.len(), 0);
        for status in non_cacheable_without_basis {
            let mut cache = HttpCache::new();
            let resp = make_response(status, b"body", vec![("cache-control", "max-age=60")]);
            assert!(
                cache.put(&format!("https://example.com/{status}"), &resp),
                "status {status} with explicit max-age should be storable"
            );
        }
    }

    #[test]
    fn test_cache_parse_cache_control_case_insensitive() {
        let mut cache = HttpCache::new();
        let resp = make_response(200, b"hello", vec![("Cache-Control", "Max-Age=60")]);
        assert!(cache.put("https://example.com/test", &resp));
    }

    #[test]
    fn test_tiered_disk_promotes_to_memory() {
        use crate::disk_cache::DiskHttpCache;
        use std::fs;

        let dir = std::env::temp_dir().join(format!("zero-tiered-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut cache = HttpCache::with_config(100, 50 * 1024 * 1024);
        cache.disk = DiskHttpCache::open(&dir).ok();

        let url = "https://example.com/tier.js";
        let resp = make_response(200, b"tiered", vec![("cache-control", "max-age=600")]);
        assert!(cache.put(url, &resp));
        cache.entries.clear();
        cache.lru_order.clear();

        let hit = cache.get(url).expect("disk hit promotes");
        assert_eq!(hit.body, b"tiered");
        assert!(cache.entries.contains_key(url), "应回填内存层");
        let _ = fs::remove_dir_all(dir);
    }

    // ── R3371：Age 头巨值致 current_age Duration 加法溢出 panic ──

    #[test]
    // R3371：响应带 `Age: <u64::MAX>`（恶意/畸形，远端可控信任边界）+ 可缓存（max-age=100）
    // → put 时 `initial_age_secs = u64::MAX` → 后续 lookup 新鲜度检查
    // `stored_at.elapsed() + Duration::from_secs(u64::MAX)` 旧实现 **溢出 panic**
    // （core/src/time.rs:1257）。修复后用 `u64::saturating_add` → current_age=u64::MAX，
    // 大于 ttl=100 → 判为不新鲜（stale），不 panic。
    // 端到端复现：修复前此测 panic（overflow when adding durations）；修复后 lookup 不 panic。
    fn huge_age_header_does_not_panic_on_lookup_r3371() {
        let mut cache = HttpCache::with_config(10, 1024 * 1024);
        let url = "https://example.com/aged.js";
        let resp = make_response(
            200,
            b"x",
            vec![("cache-control", "max-age=100"), ("age", &u64::MAX.to_string())],
        );
        assert!(cache.put(url, &resp), "应作为 Fresh 存入");

        // 关键：lookup 不得 panic。修复前在此 overflow-panic（overflow when adding durations）。
        let lookup = cache.lookup(url, &[]);
        // current_age = u64::MAX + resident > ttl=100 → 不新鲜。无 validator → Miss（条目被移除）。
        assert!(
            !matches!(lookup, crate::CacheLookup::Hit(_)),
            "Age=u64::MAX 的响应不应判为新鲜 Hit"
        );
    }

    #[test]
    /// R3371：`current_age_secs` 在 `initial_age_secs == u64::MAX` 时 saturating 不 panic。
    fn current_age_secs_saturates_on_huge_initial_age_r3371() {
        use std::time::Duration;
        // 任意 resident + u64::MAX → u64::MAX（不 panic，不回绕）
        assert_eq!(current_age_secs(Duration::from_secs(5), u64::MAX), u64::MAX);
        assert_eq!(current_age_secs(Duration::from_secs(0), u64::MAX), u64::MAX);
        // 正常值正确相加
        assert_eq!(current_age_secs(Duration::from_secs(30), 100), 130);
        // resident 的亚秒部分被 as_secs 截断
        assert_eq!(current_age_secs(Duration::from_millis(999), 100), 100);
    }

    #[test]
    fn request_max_age_and_min_fresh_force_revalidation() {
        let mut cache = HttpCache::new();
        let url = "https://example.com/constrained.js";
        let response = make_response(
            200,
            b"cached",
            vec![("cache-control", "max-age=60"), ("age", "30"), ("etag", "\"v1\"")],
        );
        assert!(cache.put(url, &response));

        assert!(matches!(
            cache.lookup(url, &[("Cache-Control".into(), "max-age=10".into())]),
            CacheLookup::Revalidate { .. }
        ));
        assert!(matches!(
            cache.lookup(url, &[("Cache-Control".into(), "min-fresh=31".into())]),
            CacheLookup::Revalidate { .. }
        ));
    }

    #[test]
    fn max_stale_never_overrides_must_revalidate() {
        let url = "https://example.com/stale.css";
        let stale = make_response(200, b"cached", vec![("cache-control", "max-age=1"), ("age", "2")]);
        let mut cache = HttpCache::new();
        assert!(cache.put(url, &stale));
        assert!(matches!(
            cache.lookup(url, &[("Cache-Control".into(), "max-stale".into())]),
            CacheLookup::Hit(_)
        ));

        let must_revalidate = make_response(
            200,
            b"cached",
            vec![("cache-control", "max-age=1, must-revalidate"), ("age", "2")],
        );
        let mut cache = HttpCache::new();
        assert!(cache.put(url, &must_revalidate));
        assert!(matches!(
            cache.lookup(url, &[("Cache-Control".into(), "max-stale".into())]),
            CacheLookup::Miss
        ));
    }

    // ── No-Vary-Search 等价类缓存键（draft-ietf-httpbis-no-vary-search §6/§7，
    //    http-cache goal M3，语料 no-vary-search.tentative 13 腿的语义蒸馏）──

    fn response_at(url: &str, status: u16, headers: Vec<(&str, &str)>) -> HttpResponse {
        HttpResponse {
            status_code: status,
            headers: headers
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            body: b"body".to_vec(),
            url: url.to_string(),
            redirect_count: 0,
        }
    }

    fn header_value_of<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
        headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn nvs_wildcard_except_merges_query_variants_into_one_entry() {
        // 语料 leg 1：wildcard no-vary + except(dispatch uuid)——参数差异同条目，
        // uuid 差异（跨测试隔离）不同条目。
        let mut cache = HttpCache::new();
        let url = "https://x.test/a?dispatch=d&uuid=u1&a=1&b=2";
        cache.put(
            url,
            &response_at(
                url,
                200,
                vec![
                    ("cache-control", "max-age=10000"),
                    ("no-vary-search", "params, except=(\"dispatch\" \"uuid\")"),
                ],
            ),
        );
        assert!(matches!(
            cache.lookup("https://x.test/a?dispatch=d&uuid=u1", &[]),
            CacheLookup::Hit(_)
        ));
        assert!(matches!(
            cache.lookup("https://x.test/a?dispatch=d&uuid=u1&a=9", &[]),
            CacheLookup::Hit(_)
        ));
        assert!(matches!(
            cache.lookup("https://x.test/a?dispatch=d&uuid=u2", &[]),
            CacheLookup::Miss
        ));
    }

    #[test]
    fn nvs_key_order_makes_reordering_equivalent() {
        // 语料 leg 3/4：key-order 下顺序不敏感；键集/值差异仍不等价。
        let mut cache = HttpCache::new();
        let url = "https://x.test/a?a=1&b=2";
        cache.put(
            url,
            &response_at(
                url,
                200,
                vec![("cache-control", "max-age=10000"), ("no-vary-search", "key-order")],
            ),
        );
        assert!(matches!(
            cache.lookup("https://x.test/a?b=2&a=1", &[]),
            CacheLookup::Hit(_)
        ));
        assert!(matches!(cache.lookup("https://x.test/a?b=2", &[]), CacheLookup::Miss));
        assert!(matches!(
            cache.lookup("https://x.test/a?a=2&b=2", &[]),
            CacheLookup::Miss
        ));
    }

    #[test]
    fn nvs_named_params_ignores_only_listed_keys() {
        // 语料 leg 5/6：params=("a")——a 差异同条目，b 差异不同条目。
        let mut cache = HttpCache::new();
        let url = "https://x.test/a?a=1&b=2";
        cache.put(
            url,
            &response_at(
                url,
                200,
                vec![("cache-control", "max-age=10000"), ("no-vary-search", "params=(\"a\")")],
            ),
        );
        assert!(matches!(
            cache.lookup("https://x.test/a?a=99&b=2", &[]),
            CacheLookup::Hit(_)
        ));
        assert!(matches!(
            cache.lookup("https://x.test/a?a=1&b=99", &[]),
            CacheLookup::Miss
        ));
    }

    #[test]
    fn nvs_invalid_config_falls_back_to_exact_match() {
        // 语料 leg 2/12/13：无 NVS（ground truth 顺序敏感）与非法配置（params 列表
        // + except、单独 except）均精确匹配。
        let mut cache = HttpCache::new();
        let url = "https://x.test/a?a=1&b=2";
        cache.put(url, &response_at(url, 200, vec![("cache-control", "max-age=10000")]));
        assert!(matches!(
            cache.lookup("https://x.test/a?b=2&a=1", &[]),
            CacheLookup::Miss
        ));

        let mut cache = HttpCache::new();
        let url = "https://x.test/a?a=1";
        cache.put(
            url,
            &response_at(
                url,
                200,
                vec![
                    ("cache-control", "max-age=10000"),
                    ("no-vary-search", "params=(\"a\"), except=(\"b\")"),
                ],
            ),
        );
        assert!(matches!(cache.lookup("https://x.test/a?a=2", &[]), CacheLookup::Miss));
    }

    #[test]
    fn nvs_invalidate_covers_equivalent_target_uris() {
        // §4.4——失效按目标 URI 等价类覆盖 NVS 条目。
        let mut cache = HttpCache::new();
        let url = "https://x.test/a?a=1&b=2";
        cache.put(
            url,
            &response_at(
                url,
                200,
                vec![("cache-control", "max-age=10000"), ("no-vary-search", "params=(\"a\")")],
            ),
        );
        assert!(cache.invalidate("https://x.test/a?a=7&b=2"));
        assert!(matches!(
            cache.lookup("https://x.test/a?a=1&b=2", &[]),
            CacheLookup::Miss
        ));
    }

    #[test]
    fn nvs_revalidation_hits_the_same_self_describing_key() {
        // 304 再验证须命中同一 NVS 键（resolve_lookup_key 等价类扫描）。
        let mut cache = HttpCache::new();
        let url = "https://x.test/a?a=1&b=2";
        cache.put(
            url,
            &response_at(
                url,
                200,
                vec![
                    ("cache-control", "max-age=0"),
                    ("etag", "\"v1\""),
                    ("no-vary-search", "key-order"),
                ],
            ),
        );
        let conditional = cache.conditional_headers_with_request("https://x.test/a?b=2&a=1", &[]);
        assert_eq!(conditional, vec![("If-None-Match".to_string(), "\"v1\"".to_string())]);
        let not_modified = response_at("https://x.test/a?a=1&b=2", 304, vec![("etag", "\"v1\"")]);
        assert!(
            cache
                .not_modified("https://x.test/a?b=2&a=1", &[], &not_modified)
                .is_some()
        );
    }

    // ── RFC 9111 §3.2 304 头更新泛化（http-cache goal M3 304-update 语料）──

    #[test]
    fn merge_304_updates_all_fields_except_9111_exemptions() {
        let mut cache = HttpCache::new();
        let url = "https://example.com/test";
        cache.put(
            url,
            &make_response(
                200,
                b"abcde",
                vec![
                    ("cache-control", "max-age=1"),
                    ("content-length", "5"),
                    ("test-header", "A"),
                ],
            ),
        );
        let not_modified = make_response(
            304,
            b"",
            vec![
                ("cache-control", "max-age=60"),
                ("test-header", "B"),
                ("content-test-header", "new"),
                ("content-length", "0"),
                ("connection", "x-hop-by-hop"),
                ("x-hop-by-hop", "dropped"),
                ("age", "7"),
            ],
        );
        let cached = cache.not_modified(url, &[], &not_modified).expect("304 须命中缓存条目");
        // §3.2——「Content-* 前缀不是省略信号」：304-update 语料的 Content-Test-Header。
        assert_eq!(header_value_of(&cached.headers, "test-header"), Some("B"));
        assert_eq!(header_value_of(&cached.headers, "content-test-header"), Some("new"));
        // §3.2——Content-Length MUST NOT 更新。
        assert_eq!(header_value_of(&cached.headers, "content-length"), Some("5"));
        // §3.1——Connection 及其列举字段不并入。
        assert_eq!(header_value_of(&cached.headers, "connection"), None);
        assert_eq!(header_value_of(&cached.headers, "x-hop-by-hop"), None);
        // 其余字段替换式更新。
        assert_eq!(header_value_of(&cached.headers, "cache-control"), Some("max-age=60"));
        // 存储条目本体同步更新（304-update 语料断言「returned AND stored」）。
        assert!(matches!(cache.lookup(url, &[]), CacheLookup::Hit(_)));
        let entry = &cache.entries[&url.to_string()];
        assert_eq!(header_value_of(&entry.headers, "content-test-header"), Some("new"));
        assert_eq!(header_value_of(&entry.headers, "content-length"), Some("5"));
        assert_eq!(entry.ttl_secs, Some(60));
    }
}
