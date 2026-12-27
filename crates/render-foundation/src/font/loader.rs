//! 字体加载器 — 使用 fontdue 加载和管理字体

use crate::font::{FontDesc, FontError, GlyphBitmap};
use hashbrown::{HashMap, HashSet};
use shaping::ShapeCache;
use std::sync::{Arc, OnceLock};

mod fallback_metrics;
mod hmtx;
mod metrics;
pub use metrics::InitialLetterGlyphMetrics;
mod release;
mod shaping;
mod unicode_range;

#[cfg(feature = "freetype-raster")]
mod freetype_raster;

/// 字体原始数据来源：堆拷贝（`fs::read` / webfont 解码产物）或字体文件只读映射。
///
/// T101：映射变体让大型系统字体（如 NotoSansCJK ttc ~40MiB）驻留为 file-backed
/// 干净页——随页缓存跨进程共享、内存压力下内核可直接回收（不写 swap），不再占
/// anon 堆。face 解析 / shaping / 度量等消费面均走 `&[u8]`，语义不变。
/// 注意：文件被原地覆写（非 rename 替换）后续访问会 SIGBUS；标准字体管理器走
/// rename 替换，旧 inode 映射继续有效，风险接受。
pub enum FontSource {
    /// 堆内拷贝。
    Owned(Vec<u8>),
    /// 字体文件只读映射（drop 即 unmap）。
    Mapped(memmap2::Mmap),
}

impl AsRef<[u8]> for FontSource {
    fn as_ref(&self) -> &[u8] {
        match self {
            FontSource::Owned(data) => data.as_ref(),
            FontSource::Mapped(mmap) => mmap.as_ref(),
        }
    }
}

impl std::ops::Deref for FontSource {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.as_ref()
    }
}

impl FontSource {
    fn as_slice(&self) -> &[u8] {
        self.as_ref()
    }
}

/// 字体加载器 — 管理字体集合
pub struct FontLoader {
    /// 按需解析的 fontdue 实例；常规 shaping/FreeType 路径只读 `font_data`，不展开全量 glyph 轮廓。
    fonts: HashMap<u32, Arc<OnceLock<Result<fontdue::Font, String>>>>,
    /// 字体原始字节数据（供 rustybuzz / freetype-raster 使用；Arc 共享同上）
    font_data: HashMap<u32, Arc<FontSource>>,
    /// TTC/OTC collection face index；普通单字体文件为 0。
    face_indices: HashMap<u32, u32>,
    /// 下一个字体 ID
    next_id: u32,
    /// 字体 ID 对应的进程唯一实例 ID；duplicate 保留，后续新字体重新分配。
    font_instance_ids: HashMap<u32, u64>,
    /// `@font-face font-feature-settings` 提供的 face 级默认 feature。
    font_features: HashMap<u32, Vec<crate::font::OpenTypeFeature>>,
    /// `@font-face font-variation-settings` 提供的 face 级默认 axis 坐标。
    font_variations: HashMap<u32, Vec<crate::font::OpenTypeVariation>>,
    /// `@font-face unicode-range` 提供的 face 级闭区间；缺项表示 unrestricted。
    font_unicode_ranges: HashMap<u32, Vec<(u32, u32)>>,
    /// `@font-face size-adjust` 提供的 face 级字号缩放因子。
    font_size_adjustments: HashMap<u32, f32>,
    /// 字体族到 ID 的映射
    family_map: HashMap<String, Vec<u32>>,
    /// 由 `@font-face` 声明注册的 alias 名称。
    family_aliases: HashSet<String>,
    /// 回退字体链（CJK、Emoji 等），在主字体缺字时使用
    fallback_chain: Vec<u32>,
    /// 预注册位图 glyph（font_id, glyph_id, size_bits）→ 光栅结果
    bitmap_glyphs: HashMap<(u32, u32, u32), GlyphBitmap>,
    /// Ahem 测试字体 ID（WPT 标准测试字体，每个字符渲染为完美填充方块）
    ahem_font_id: Option<u32>,
    /// 有界 shaping 缓存（font_instance_id, size_bits, direction, features, text）。
    ///
    /// duplicate 共享 base 字体缓存；后续 `@font-face` 即使复用相同 font_id，也因
    /// instance ID 不同而隔离。
    shape_cache: ShapeCache,
    /// 有界 hmtx 批量测量缓存（ZRG-2026-08-15 修复 A）。
    hmtx_cache: hmtx::HmtxCache,
    /// R4374/R4376：回退链垂直度量缓存——per-font `(font_id, size_bits)` →
    /// `line_metrics_full` 三元组 + `(primary_id, char)` → 实际使用字体。per-char
    /// `font_has_glyph`（Face+cmap 解析）在 CJK 长文逐 run 调用下开销放大
    /// （bench-gate page/medium/layout_ms ×2 实证）。失效点与 shape/hmtx 缓存同门
    /// （字体卸载/unicode-range 重注册/set_fallback_chain 后重查）。
    fallback_metrics_cache: fallback_metrics::FallbackMetricsCache,
}

impl FontLoader {
    /// 创建空的字体加载器
    pub fn new() -> Self {
        Self {
            fonts: HashMap::new(),
            font_data: HashMap::new(),
            face_indices: HashMap::new(),
            next_id: 0,
            font_instance_ids: HashMap::new(),
            font_features: HashMap::new(),
            font_variations: HashMap::new(),
            font_unicode_ranges: HashMap::new(),
            font_size_adjustments: HashMap::new(),
            family_map: HashMap::new(),
            family_aliases: HashSet::new(),
            fallback_chain: Vec::new(),
            bitmap_glyphs: HashMap::new(),
            ahem_font_id: None,
            shape_cache: Arc::new(std::sync::Mutex::new(HashMap::new())),
            hmtx_cache: hmtx::HmtxCache::default(),
            fallback_metrics_cache: fallback_metrics::FallbackMetricsCache::default(),
        }
    }

    /// 复制字体注册表；原始字节与已按需解析的 fontdue 实例通过 Arc 共享。
    ///
    /// 用途：复用 base 字体集（系统 + CJK + Ahem）构造 fresh loader 追加
    /// `@font-face` 自定义字体。未使用的字体保持未解析；已解析实例不会重复解析。
    pub fn duplicate(&self) -> Self {
        Self {
            fonts: self.fonts.clone(),
            font_data: self.font_data.clone(),
            face_indices: self.face_indices.clone(),
            next_id: self.next_id,
            font_instance_ids: self.font_instance_ids.clone(),
            font_features: self.font_features.clone(),
            font_variations: self.font_variations.clone(),
            font_unicode_ranges: self.font_unicode_ranges.clone(),
            font_size_adjustments: self.font_size_adjustments.clone(),
            family_map: self.family_map.clone(),
            family_aliases: self.family_aliases.clone(),
            fallback_chain: self.fallback_chain.clone(),
            bitmap_glyphs: self.bitmap_glyphs.clone(),
            ahem_font_id: self.ahem_font_id,
            shape_cache: self.shape_cache.clone(),
            hmtx_cache: hmtx::HmtxCache::default(),
            fallback_metrics_cache: fallback_metrics::FallbackMetricsCache::default(),
        }
    }

    /// 注册预光栅化的位图 glyph（如图标 atlas），按 `(font_id, glyph_id, size_px)` 查找。
    pub fn register_bitmap_glyph(&mut self, font_id: u32, glyph_id: u32, size_px: f32, bitmap: GlyphBitmap) {
        self.bitmap_glyphs
            .insert((font_id, glyph_id, size_px.to_bits()), bitmap);
    }

    /// 是否已注册指定位图 glyph。
    pub fn has_bitmap_glyph(&self, font_id: u32, glyph_id: u32, size_px: f32) -> bool {
        self.bitmap_glyphs.contains_key(&(font_id, glyph_id, size_px.to_bits()))
    }

    /// 清除已注册的位图 glyph（导航换页时丢弃旧 favicon）。
    pub fn clear_bitmap_glyph(&mut self, font_id: u32, glyph_id: u32, size_px: f32) {
        self.bitmap_glyphs.remove(&(font_id, glyph_id, size_px.to_bits()));
    }

    /// T13 S7：当前 shaping 缓存条目数（导航换页内存探针读取）。
    /// T13 R4 DEF-F1：poisoned 锁内数据仍有效，照常读数（与仓内容忍模式一致）。
    pub fn shape_cache_len(&self) -> usize {
        self.shape_cache.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// 字体域常驻字节估算（T78 域账面仪拍：env 门测量读数，非行为路径）。
    ///
    /// 口径：`font_data` 原始字节缓冲（`Arc` 共享——`duplicate()` 产物与原
    /// loader 共享同一批缓冲，调用方只对主 loader 读数一次即可避免重复计数）
    /// + 预注册位图 glyph 像素。shaping/hmtx 等有界缓存不入本读数（另域）。
    pub fn font_data_bytes(&self) -> usize {
        let data: usize = self.font_data.values().map(|arc| arc.len()).sum();
        let bitmaps: usize = self.bitmap_glyphs.values().map(|b| b.data.len()).sum();
        data + bitmaps
    }

    /// 设置回退字体链（按优先级排序）
    pub fn set_fallback_chain(&mut self, ids: Vec<u32>) {
        self.fallback_chain = ids;
        self.clear_fallback_metrics_cache();
        self.shape_cache.lock().expect("shape cache poisoned").clear();
        self.clear_hmtx_cache();
    }

    /// 获取回退字体链
    pub fn fallback_chain(&self) -> &[u32] {
        &self.fallback_chain
    }

    /// 检查指定字体 ID 是否为 Ahem 测试字体。
    pub fn is_ahem(&self, font_id: u32) -> bool {
        self.ahem_font_id == Some(font_id)
    }

    /// 从字节数据加载字体
    ///
    /// 自动识别 WOFF / WOFF2 容器并先解码为 sfnt，再登记轻量字体元数据。
    /// `.ttf` / `.otf` 裸 sfnt 直接加载。
    pub fn load_font(&mut self, data: &[u8]) -> Result<u32, FontError> {
        self.load_font_at_index(data, 0)
    }

    /// 从 TTC/OTC collection 的指定 face 加载字体。
    pub fn load_font_at_index(&mut self, data: &[u8], face_index: u32) -> Result<u32, FontError> {
        // Decode supported webfont containers. Decode failure falls through to the sfnt
        // validator, which returns the existing ParseFailed error at the trust boundary.
        let decoded = decode_webfont_container(data);
        let bytes: &[u8] = decoded.as_deref().unwrap_or(data);
        self.register_parsed_face(bytes, face_index, None)
    }

    /// 从已就位的字体数据源加载（T101：系统字体 mmap 路径免整份堆拷贝）。
    ///
    /// 与 [`Self::load_font_at_index`] 同一 face 校验/登记流程；数据源按 `Arc`
    /// 原样入账（webfont 容器解码不适用，调用方保证已是 sfnt）。
    pub fn load_font_source_at_index(&mut self, source: Arc<FontSource>, face_index: u32) -> Result<u32, FontError> {
        // 提前 clone：share 检查 miss 时由 reuse 接管 source，40MiB 级 mmap 不经
        // to_vec 即注册。bytes 借用本地 source，与 &mut self 无借用冲突。
        let reuse = Some(Arc::clone(&source));
        self.register_parsed_face(source.as_ref(), face_index, reuse)
    }

    /// face 校验＋元数据登记的公共路径；`reuse` 为 share 检查 miss 时的兜底数据源。
    fn register_parsed_face(
        &mut self,
        bytes: &[u8],
        face_index: u32,
        reuse: Option<Arc<FontSource>>,
    ) -> Result<u32, FontError> {
        rustybuzz::ttf_parser::Face::parse(bytes, face_index)
            .map_err(|error| FontError::ParseFailed(error.to_string()))?;

        let id = self.next_id;
        self.next_id += 1;
        static NEXT_FONT_INSTANCE_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let instance_id = NEXT_FONT_INSTANCE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.font_instance_ids.insert(id, instance_id);

        // 从字体字节中提取字体族名称（fontdue 不暴露 name 表）。
        // WOFF 解码后的 sfnt 含 name 表，解析路径与裸 sfnt 一致。
        // R4373：ttcf collection face 感知——每 face 独立 name 表。
        if let Some(name) = parse_font_family_name_at(bytes, face_index) {
            // 检测 Ahem 测试字体
            if name.eq_ignore_ascii_case("Ahem") {
                self.ahem_font_id = Some(id);
            }
            self.family_map.entry(name).or_default().push(id);
        }

        // OPTIMIZATION: fontdue 会在 `from_bytes` 中展开 face 的全部 glyph 轮廓；大型
        // CJK/Emoji 字体单 face 可占数百 MB。这里只登记空槽，纯 Rust 回退真正需要时再解析。
        self.fonts.insert(id, Arc::new(OnceLock::new()));
        // R4377：同一 collection（如 NotoSansCJK-Regular.ttc face 0+7，font/system.rs
        // 回退+monospace 双载）复用既有 Arc 缓冲——旧实现每 face `to_vec()` 一份全量
        // 拷贝（19.5 MB ×2/进程）。字体数据注册后只读，共享即正确语义；len 相等才逐
        // 字节比对，线性扫描仅发生在注册期，成本可忽略。
        // T101：share miss 时优先接管 `reuse`（mmap 源免 to_vec），`&[u8]` 路径
        // （webfont/测试）才落到堆拷贝。
        let shared = self
            .font_data
            .values()
            .find(|existing| existing.len() == bytes.len() && existing.as_slice() == bytes)
            .cloned()
            .or(reuse)
            .unwrap_or_else(|| Arc::new(FontSource::Owned(bytes.to_vec())));
        self.font_data.insert(id, shared);
        self.face_indices.insert(id, face_index);
        Ok(id)
    }

    /// 注册字体族别名（`@font-face` 的 `font-family` 描述符 → 已加载字体 ID）。
    ///
    /// `load_font` 按字体内部 name 表注册族名；但 CSS `@font-face` 创建的族名是
    /// 声明值（可能与字体内部名不同）。此方法把声明族名映射到已加载的 font_id，
    /// 使 `build_font_resolver` 能按 `@font-face` 声明族名匹配。
    pub fn register_family_alias(&mut self, alias: &str, font_id: u32) {
        self.family_map.entry(alias.to_string()).or_default().push(font_id);
        self.family_aliases.insert(alias.to_string());
    }

    /// 把尚未安装的平台族名映射到已加载 face，不记为 `@font-face` alias。
    ///
    /// Chrome/Linux 会把缺失的 `"Segoe UI"` 交给 fontconfig，本环境落到 Noto Sans。
    /// 平台替身必须留在系统字体路径：若走 [`Self::register_family_alias`]，metric map
    /// 会把它标成 webfont，dormant 行高度量也会误开。
    /// 仅 Linux/Android 编译进产物（见 [`Self::register_unavailable_family_substitutes`]），
    /// Windows/macOS 目标下无调用方。
    #[cfg_attr(any(target_os = "windows", target_os = "macos"), allow(dead_code))]
    fn register_platform_family_alias(&mut self, alias: &str, font_id: u32) {
        let ids = self.family_map.entry(alias.to_string()).or_default();
        if !ids.contains(&font_id) {
            ids.push(font_id);
        }
    }

    /// 缺失族名按本机已加载目标族补齐 Regular/Bold face。
    ///
    /// 目标族未加载、或替身族已经作为真实字体出现时保持原样。
    #[cfg_attr(any(target_os = "windows", target_os = "macos"), allow(dead_code))]
    fn alias_missing_family_to_loaded(&mut self, missing: &str, target: &str) {
        if self.family_map.contains_key(missing) {
            return;
        }
        let Some(ids) = self.family_map.get(target).cloned() else {
            return;
        };
        for id in ids {
            self.register_platform_family_alias(missing, id);
        }
    }

    /// Linux：未安装的 `"Segoe UI"` 接到已加载的 Noto Sans，对齐 fontconfig/Chrome。
    pub fn register_unavailable_family_substitutes(&mut self) {
        #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
        {
            self.alias_missing_family_to_loaded("Segoe UI", "Noto Sans");
        }
    }

    /// 根据 ID 获取 fontdue 字体；首次调用时才展开该 face 的 glyph 轮廓。
    pub fn get(&self, id: u32) -> Option<&fontdue::Font> {
        self.fontdue_font(id).ok()
    }

    fn fontdue_font(&self, id: u32) -> Result<&fontdue::Font, FontError> {
        let slot = self
            .fonts
            .get(&id)
            .ok_or_else(|| FontError::NotFound(format!("font_id={id}")))?;
        let data = self
            .font_data
            .get(&id)
            .ok_or_else(|| FontError::NotFound(format!("font_id={id}")))?;
        slot.get_or_init(|| {
            fontdue::Font::from_bytes(
                data.as_slice(),
                fontdue::FontSettings {
                    collection_index: self.face_index(id),
                    ..fontdue::FontSettings::default()
                },
            )
            .map_err(str::to_string)
        })
        .as_ref()
        .map_err(|error| FontError::ParseFailed(error.clone()))
    }

    fn font_has_glyph(&self, font_id: u32, code_point: char) -> bool {
        if self.ahem_font_id == Some(font_id) && is_ahem_disclosure_triangle(code_point) {
            return true;
        }
        self.font_data
            .get(&font_id)
            .and_then(|data| rustybuzz::ttf_parser::Face::parse(data, self.face_index(font_id)).ok())
            .and_then(|face| face.glyph_index(code_point))
            .is_some_and(|glyph_id| glyph_id.0 != 0)
    }

    #[cfg(test)]
    pub(crate) fn parsed_fontdue_count(&self) -> usize {
        self.fonts.values().filter(|slot| slot.get().is_some()).count()
    }

    /// 获取字体原始字节数据（供 rustybuzz 等 shaping 引擎使用）。
    pub fn get_font_data(&self, id: u32) -> Option<&[u8]> {
        self.font_data.get(&id).map(|v| v.as_ref().as_slice())
    }

    /// 返回字体实例在 TTC/OTC collection 中的 face index。
    pub fn face_index(&self, id: u32) -> u32 {
        self.face_indices.get(&id).copied().unwrap_or(0)
    }

    /// 根据字体描述查找最佳匹配字体 ID
    pub fn find(&self, desc: &FontDesc) -> Option<u32> {
        self.family_map.get(&desc.family).and_then(|ids| ids.first().copied())
    }

    /// 构建 CSS font-family 查找表。
    ///
    /// 返回 `family_name → font_id` 的映射，供 Painter 解析 CSS font-family 使用。
    /// 同时注册通用字体族别名（sans-serif / serif / monospace）映射到已加载的实际字体。
    pub fn build_font_resolver(&self) -> std::collections::HashMap<String, u32> {
        let mut resolver = std::collections::HashMap::new();
        let expose_alias_faces = std::env::var("ZW_FONT_UNICODE_RANGE_FACES").as_deref() != Ok("0");

        // 已知字体族名 → ID（Regular face）
        for (name, ids) in &self.family_map {
            if let Some(&id) = ids.first() {
                resolver.insert(name.clone(), id);
            }
            if expose_alias_faces && self.family_aliases.contains(name) {
                for (index, &id) in ids.iter().enumerate() {
                    resolver.insert(format!("{name}:face={index}"), id);
                }
            }
        }

        // 同一族名的第二个 face 视为 Bold（如 Arial + Arial Bold）
        for (name, ids) in &self.family_map {
            if !self.family_aliases.contains(name)
                && let Some(&bold_id) = ids.get(1)
            {
                resolver.insert(format!("{name}:700"), bold_id);
            }
        }

        // 如果只有 0-1 个字体，通用族映射没有意义
        if self.fonts.is_empty() {
            return resolver;
        }

        // 默认字体 = 第一个加载的字体（ID 0）
        let default_id = 0u32;

        // 通用字体族别名映射
        // R1263：Liberation Sans 优先——chromium 的 sans-serif 默认 "Arial" → fontconfig
        // → Liberation Sans（同 initial/serif → "Times New Roman" → LiberationSerif 谱系，R1259）。
        // 旧序 DejaVu Sans 首位致 sans-serif→DejaVuSans（≠ CHR Liberation Sans）font-wall
        //（welcome.html 用 sans-serif 故受影响）。R631 测 NotoSansCJK（fontconfig "sans-serif" 错）
        // zero change 被 fallback 失效；LiberationSans（"Arial" 真实匹配）是正确字体。
        let sans_names = ["Liberation Sans", "DejaVu Sans", "Arial", "Helvetica", "Noto Sans"];
        let serif_names = [
            "DejaVu Serif",
            "Liberation Serif",
            "Times New Roman",
            "Georgia",
            "Noto Serif",
        ];
        // R4373：monospace → "Noto Sans Mono CJK SC" 优先——chromium 的 fixed 字体 =
        // fontconfig monospace 别名（fc-match monospace → NotoSansMonoCJK，ch = 0.5em），
        // 旧序 DejaVu Sans Mono（ch = 0.602em）致 monospace 文本比 chromium 宽 ~20%
        //（ws-break-spaces-applies-to-001 实测：4ch 盒 chromium 63px vs ZW 76px）。
        // R1263 sans-serif 同理先例。face 在 NotoSansCJK-Regular.ttc 内（CJK 回退已加载）。
        let mono_names = [
            "Noto Sans Mono CJK SC",
            "DejaVu Sans Mono",
            "Liberation Mono",
            "Courier New",
            "monospace",
        ];

        // sans-serif
        let sans_id = self.resolve_generic_family(&sans_names).unwrap_or(default_id);
        resolver.insert("sans-serif".to_string(), sans_id);
        // R3993：generic bold face 取**实际解析到的 sans 族的第二 face**（同族 Regular+Bold
        // 同 nameID1 注册，bold 加载后 ids.get(1)=Bold），而非「Arial 或任意族的第二 face」
        //——旧任意族回退会把无关族（如仅一个 face 的族取到别族唯一 face）甚至 regular 当
        // bold；Liberation Sans 环境下旧逻辑命中不到 Arial → 任意族扫描常空 → bold 请求
        // 全部落到 regular face（`<b>`/font-weight:bold 不渲染，R3993 probe 实证）。
        let sans_bold_id = self
            .bold_face_of_same_family(sans_id)
            .or_else(|| self.family_map.get("Arial").and_then(|ids| ids.get(1).copied()))
            .or_else(|| self.family_map.values().find_map(|ids| ids.get(1).copied()))
            .unwrap_or(sans_id);
        resolver.insert("sans-serif:700".to_string(), sans_bold_id);

        // serif
        let serif_id = self.resolve_generic_family(&serif_names).unwrap_or(default_id);
        resolver.insert("serif".to_string(), serif_id);
        // R3993：serif:700 同 sans-serif:700 语义（Liberation Serif Bold / Times New Roman Bold）。
        let serif_bold_id = self.bold_face_of_same_family(serif_id).unwrap_or(serif_id);
        resolver.insert("serif:700".to_string(), serif_bold_id);

        // monospace
        let mono_id = self.resolve_generic_family(&mono_names).unwrap_or(default_id);
        resolver.insert("monospace".to_string(), mono_id);
        // P9-D2（R5072，CSS Fonts 4 §5.2 weight 匹配在族内 face 集上进行）：mono 族
        // 常仅一个 face（Noto Sans Mono CJK SC），w700 须族内回退到唯一 face。:700
        // 语义跟随解析结果族：mono_id 命中专属 mono 族时取该族 Bold（无 Bold 则自
        // 身）；generic 关键字全落空（mono_id = default）时取 default 族自身谱系的
        // Bold/自身——不套用 R3993 sans 链的「任意族第二 face」兜底（那才会把不相干
        // 的 sans bold 塞给 monospace）。
        resolver.insert(
            "monospace:700".to_string(),
            self.bold_face_of_same_family(mono_id).unwrap_or(mono_id),
        );

        // cursive / fantasy / system-ui → 暂映射到 sans-serif
        if std::env::var("ZW_RESOLVER_TRACE").is_ok() {
            eprintln!(
                "[ZW_RESOLVER] monospace_id={mono_id} serif_id={serif_id} sans_id={sans_id} mono_cjk_in_map={} mono_cjk_keys={:?}",
                self.family_map.contains_key("Noto Sans Mono CJK SC"),
                self.family_map
                    .keys()
                    .filter(|k| k.contains("Mono"))
                    .collect::<Vec<_>>()
            );
        }
        resolver.insert("cursive".to_string(), sans_id);
        resolver.insert("cursive".to_string(), sans_id);
        resolver.insert("fantasy".to_string(), sans_id);
        resolver.insert("system-ui".to_string(), sans_id);
        // P9-D2（R5072）：三族与 sans-serif 同族，w700 共用 sans-serif:700 值（R3993
        // 链）——缺 :700 键时 resolve_font_face 的 [":700",""] 查找直接落 regular face
        //（probe2 B1：system-ui w700 渲染 regular；GitHub system-ui 栈粗体标题细体）。
        resolver.insert("cursive:700".to_string(), sans_bold_id);
        resolver.insert("fantasy:700".to_string(), sans_bold_id);
        resolver.insert("system-ui:700".to_string(), sans_bold_id);

        resolver
    }

    /// 在已加载字体中查找匹配通用族名的最佳字体。
    fn resolve_generic_family(&self, candidates: &[&str]) -> Option<u32> {
        for name in candidates {
            if let Some(ids) = self.family_map.get(*name) {
                return ids.first().copied();
            }
        }
        None
    }

    /// R3993：给定 face id，找其同族的 Bold face（family_map 中同族第二 face）。
    ///
    /// 生产 `load_platform_fonts` / reftest loader 加载 Bold TTF 时 nameID1 与 Regular
    /// 同族（"Liberation Sans" + "LiberationSans-Bold.ttf" → 同 "Liberation Sans"），
    /// 同族 ids = [regular, bold]，第二 face 即 Bold。face 不属于任何已知族 → None。
    fn bold_face_of_same_family(&self, face_id: u32) -> Option<u32> {
        self.family_map
            .values()
            .find(|ids| ids.first() == Some(&face_id) && ids.len() > 1)
            .and_then(|ids| ids.get(1).copied())
    }

    /// 渲染指定字符的 glyph
    pub fn rasterize_glyph(&self, font_id: u32, code_point: char, size: f32) -> Result<GlyphBitmap, FontError> {
        self.rasterize_glyph_with_variations(font_id, code_point, size, &[])
    }

    /// 使用指定 OpenType axis 坐标渲染字符 glyph。
    pub fn rasterize_glyph_with_variations(
        &self,
        font_id: u32,
        code_point: char,
        size: f32,
        variations: &[crate::font::OpenTypeVariation],
    ) -> Result<GlyphBitmap, FontError> {
        // Ahem 特殊处理：渲染为完美填充方块，匹配 Chrome/Skia 的渲染结果
        if self.ahem_font_id == Some(font_id) && !code_point.is_whitespace() {
            return self.rasterize_ahem_glyph(font_id, code_point, size);
        }
        let variations = self.resolved_font_variations(font_id, variations);

        // Phase 2（freetype-raster feature）：非-Ahem 字形优先 FreeType 光栅化
        //（chromium Linux 同栈），失败回退 fontdue。feature 关时不编译，走纯 fontdue。
        #[cfg(feature = "freetype-raster")]
        if let Some(bytes) = self.font_data.get(&font_id) {
            match freetype_raster::rasterize(bytes, self.face_index(font_id), code_point, size, &variations) {
                Ok(bitmap) => return Ok(bitmap),
                Err(error) if !variations.is_empty() => return Err(error),
                Err(_) => {}
            }
        }
        #[cfg(not(feature = "freetype-raster"))]
        if !variations.is_empty() {
            return Err(FontError::ParseFailed(
                "variation-aware rasterization requires freetype-raster".into(),
            ));
        }
        // FreeType 失败（字形缺失等）→ 回退 fontdue 路径（下方 fontdue 代码）。

        let font = self.fontdue_font(font_id)?;

        let (metrics, bitmap) = font.rasterize(code_point, size);

        Ok(GlyphBitmap {
            data: bitmap,
            width: metrics.width as u16,
            height: metrics.height as u16,
            x_offset: metrics.xmin as i16,
            y_offset: metrics.ymin as i16,
            advance: metrics.advance_width,
        })
    }

    /// 按字体内部 OpenType glyph index 光栅化整形后的字形。
    ///
    /// 本路径不做字体回退：glyph index 只在产生它的字体 face 内有意义，调用方
    /// 必须同时携带对应的 `font_id`。
    pub fn rasterize_glyph_index(&self, font_id: u32, glyph_index: u16, size: f32) -> Result<GlyphBitmap, FontError> {
        self.rasterize_glyph_index_with_variations(font_id, glyph_index, size, &[])
    }

    /// 使用指定 OpenType axis 坐标渲染字体内部 glyph index。
    pub fn rasterize_glyph_index_with_variations(
        &self,
        font_id: u32,
        glyph_index: u16,
        size: f32,
        variations: &[crate::font::OpenTypeVariation],
    ) -> Result<GlyphBitmap, FontError> {
        let variations = self.resolved_font_variations(font_id, variations);
        if let Some(bytes) = self.font_data.get(&font_id)
            && let Ok(face) = rustybuzz::ttf_parser::Face::parse(bytes, self.face_index(font_id))
            && glyph_index >= face.number_of_glyphs()
        {
            return Err(FontError::GlyphNotFound {
                font_id,
                glyph_id: u32::from(glyph_index),
            });
        }

        #[cfg(feature = "freetype-raster")]
        if let Some(bytes) = self.font_data.get(&font_id) {
            match freetype_raster::rasterize_indexed(bytes, self.face_index(font_id), glyph_index, size, &variations) {
                Ok(bitmap) => return Ok(bitmap),
                Err(error) if !variations.is_empty() => return Err(error),
                Err(_) => {}
            }
        }
        #[cfg(not(feature = "freetype-raster"))]
        if !variations.is_empty() {
            return Err(FontError::ParseFailed(
                "variation-aware rasterization requires freetype-raster".into(),
            ));
        }

        let font = self.fontdue_font(font_id)?;
        let (metrics, bitmap) = font.rasterize_indexed(glyph_index, size);
        Ok(GlyphBitmap {
            data: bitmap,
            width: metrics.width as u16,
            height: metrics.height as u16,
            x_offset: metrics.xmin as i16,
            y_offset: metrics.ymin as i16,
            advance: metrics.advance_width,
        })
    }

    /// Ahem 字体特殊光栅化：生成完美填充方块。
    ///
    /// Ahem 是 WPT 标准测试字体，每个字符应渲染为边长 = font_size 的实心方块。
    /// fontdue 的光栅化结果与 Skia（Chrome）存在差异，直接生成方块可确保像素级对齐。
    ///
    /// Ahem 度量（W3C 官方字体，upem=1000）：ascent = 0.8em、descent = 0.2em；
    /// 字形方块跨骑基线 [baseline − 0.8em, baseline + 0.2em]（Skia 同）。坐标约定
    /// `y_offset = bitmap_top − height`（见下方 freetype 端到端测试注释）下
    /// `y_offset = −(ascent + size)`。
    fn rasterize_ahem_glyph(&self, font_id: u32, code_point: char, size: f32) -> Result<GlyphBitmap, FontError> {
        let font = self.fontdue_font(font_id)?;

        // 使用字体的实际 ascent 来计算垂直偏移
        let line_metrics = font
            .horizontal_line_metrics(size)
            .ok_or_else(|| FontError::NotFound(format!("font_id={font_id}")))?;

        let ascent = line_metrics.ascent;
        // 方块尺寸：取 ascent 向上取整，确保覆盖完整的 em 方块
        let w = size.ceil() as u16;
        let h = size.ceil() as u16;

        if let Some(data) = ahem_disclosure_triangle_bitmap(code_point, w, h) {
            return Ok(GlyphBitmap {
                data,
                width: w,
                height: h,
                x_offset: 0,
                y_offset: ahem_square_y_offset(ascent, h),
                advance: size,
            });
        }
        // R4115（default-on；`ZW_AHEM_REAL_OUTLINE=0` kill）：按真实字形轮廓光栅化。
        // 旧「全部完美方块」（2026-06 4748552c9）对含降部字形（p/q/y/g/j 等，真实轮廓
        // = 降部小方块）错误——chromium（Skia）按真实轮廓渲染（units-003 ref PNG +
        // fontdue 轮廓探针双实证：Ahem 'p' = 0.2em 降部方块，旧渲全 em 方块）。真实
        // 轮廓全盒字形（大写/数字等）与合成方块像素同形（Ahem 轮廓全轴对齐矩形无 AA
        // 差异）。A/B（全量 16814）：corpus 14542→14547（+5），diff 质量 −94pp（46 案
        // 改善 sum −104 / 9 案定价 sum +10，text-overflow-ellipsis ×2 0→3.3/1.7 为
        // 最大定价项已记账）。
        if std::env::var("ZW_AHEM_REAL_OUTLINE").as_deref() != Ok("0") {
            let (metrics, bitmap) = font.rasterize(code_point, size);
            return Ok(GlyphBitmap {
                data: bitmap,
                width: metrics.width as u16,
                height: metrics.height as u16,
                x_offset: metrics.xmin as i16,
                y_offset: metrics.ymin as i16,
                advance: metrics.advance_width,
            });
        }

        // 检查字体是否实际包含该字符；若不含则回退到 fontdue 渲染
        if !font.has_glyph(code_point) {
            let (metrics, bitmap) = font.rasterize(code_point, size);
            return Ok(GlyphBitmap {
                data: bitmap,
                width: metrics.width as u16,
                height: metrics.height as u16,
                x_offset: metrics.xmin as i16,
                y_offset: metrics.ymin as i16,
                advance: metrics.advance_width,
            });
        }

        // 全部像素完全不透明
        let data = vec![255u8; (w as usize) * (h as usize)];

        Ok(GlyphBitmap {
            data,
            width: w,
            height: h,
            x_offset: 0,
            y_offset: ahem_square_y_offset(ascent, h),
            advance: size,
        })
    }

    /// 构建字形查找链：primary + 去重后的回退链（primary 缺失字形时按序尝试）。
    fn lookup_chain(&self, primary_id: u32) -> Vec<u32> {
        let mut chain = Vec::with_capacity(1 + self.fallback_chain.len());
        // Renderer-local webfont IDs are not necessarily present in the
        // compositor's independent font loader.  Start with the requested
        // face when it exists; otherwise use the platform primary face before
        // trying the ordinary fallback chain, so text remains visible while a
        // transferable webfont resource is unavailable.
        // https://drafts.csswg.org/css-fonts-4/#font-matching-algorithm
        if self.fonts.contains_key(&primary_id) {
            chain.push(primary_id);
        } else if self.fonts.contains_key(&0) {
            chain.push(0);
        }
        for &id in &self.fallback_chain {
            if !chain.contains(&id) {
                chain.push(id);
            }
        }
        chain
    }

    /// 按有序 CSS face 列表与系统回退链解析字符字体，不触发光栅化。
    /// 在预构建的 fallback 链上解析字符字体（shaper 批量扫描复用同一 chain，
    /// 避免逐 grapheme 重建去重——中文长文逐字扫描下 O(graphemes × chain) 分配）。
    pub(crate) fn resolve_font_for_code_point_in_chain(&self, chain: &[u32], code_point: char) -> Option<u32> {
        chain.iter().copied().find(|font_id| {
            self.font_allows_code_point(*font_id, code_point)
                && (code_point.is_whitespace() || self.font_has_glyph(*font_id, code_point))
        })
    }

    /// 在主字体及回退链中渲染 glyph，返回实际使用的字体 ID
    pub fn rasterize_glyph_with_fallback(
        &self,
        primary_id: u32,
        code_point: char,
        size: f32,
    ) -> Result<(u32, GlyphBitmap), FontError> {
        self.rasterize_glyph_with_fallback_and_variations(primary_id, code_point, size, &[])
    }

    /// 在主字体及回退链中使用指定 OpenType axis 坐标渲染 glyph。
    pub fn rasterize_glyph_with_fallback_and_variations(
        &self,
        primary_id: u32,
        code_point: char,
        size: f32,
        variations: &[crate::font::OpenTypeVariation],
    ) -> Result<(u32, GlyphBitmap), FontError> {
        if variations.is_empty()
            && self
                .font_variations
                .get(&primary_id)
                .is_none_or(|descriptor| descriptor.is_empty())
            && self.font_allows_code_point(primary_id, code_point)
            && let Some(bitmap) = self.bitmap_glyphs.get(&(primary_id, code_point as u32, size.to_bits()))
        {
            return Ok((primary_id, bitmap.clone()));
        }

        let chain = self.lookup_chain(primary_id);

        for font_id in chain {
            if !self.font_allows_code_point(font_id, code_point) {
                continue;
            }
            if !self.fonts.contains_key(&font_id) {
                continue;
            }
            // 主字体缺字时会 rasterize .notdef 方块；须先检查字体是否包含该字符
            if !code_point.is_whitespace() && !self.font_has_glyph(font_id, code_point) {
                continue;
            }
            let bitmap = self.rasterize_glyph_with_variations(font_id, code_point, size, variations)?;
            if Self::glyph_has_coverage(code_point, &bitmap) {
                return Ok((font_id, bitmap));
            }
        }

        Err(FontError::GlyphNotFound {
            font_id: primary_id,
            glyph_id: code_point as u32,
        })
    }

    /// 获取水平排版行 metrics：`(ascent, descent)`，其中 `descent` 通常为负值。
    pub fn line_metrics(&self, font_id: u32, size: f32) -> Option<(f32, f32)> {
        self.line_metrics_full(font_id, size)
            .map(|(ascent, descent, _)| (ascent, descent))
    }

    /// 获取水平排版行 metrics 含 `line_gap`：`(ascent, descent, line_gap)`。
    ///
    /// `line_gap` 是字体的行间距（OS/2 sTypoLineGap / hhea lineGap）。chromium 与
    /// fontdue 的 `line-height:normal` = `ascent − descent + line_gap`（按字号缩放）。
    ///
    /// **接通状态（R2202 核对 2026-07-29；R2393 复核 2026-08-01）**：`line-height:normal`
    /// 经 `resolve_normal_line_height` 在 provider=Some 时已走真实 `ascent − descent + line_gap`
    /// ——**reftest runner 已接通**（`reftest.rs:568` 调 `set_font_metric_map`），
    /// **生产 webview/renderer dormant 接通**（env `ZW_PERFONT_LINEHEIGHT=1` 激活，默认关）。
    /// **R2393 实证生产激活 = net 负，保持 dormant**（welcome 英文 +0.44pp 恶化；morning 中文
    /// 零变化——全显式 line-height 无 normal 行，「CJK lever」假设证伪）→ **勿再以 font-metric
    /// 生产激活为 lever**（证据 `evidence/font-metric-activation-ab-2026-08-01.md`）。IFC
    /// `strut_ascent` / `half-leading` 仍用 `0.8·fs` / `1.2` 近似（R759 仅修 Ahem 为 1.0）——
    /// R834 实证单点改 strut_ascent 反退 welcome，须与 IFC strut/half-leading 真实化打包（深结构
    /// R834 谱系）。本方法供上述 line-height:normal 真实度量路径消费此前被 [`line_metrics`]
    /// 丢弃的 `line_gap`。
    pub fn line_metrics_full(&self, font_id: u32, size: f32) -> Option<(f32, f32, f32)> {
        let data = self.font_data.get(&font_id)?;
        let face = rustybuzz::ttf_parser::Face::parse(data, self.face_index(font_id)).ok()?;
        let units_per_em = f32::from(face.units_per_em());
        if units_per_em <= 0.0 {
            return None;
        }
        let scale = size / units_per_em;
        Some((
            f32::from(face.ascender()) * scale,
            f32::from(face.descender()) * scale,
            f32::from(face.line_gap()) * scale,
        ))
    }

    /// run 文本 per-char 回退链**实际使用字体**的行度量 max（px）。
    ///
    /// 逐字符沿 `lookup_chain` 解析实际字体（与 advance/光栅化同源判定，见
    /// [`Self::resolve_font_for_code_point_in_chain`]），取各字体
    /// [`Self::line_metrics_full`] 的 ascent/descent 最大值，返回
    /// `(ascent, descent)`。R4383 起 descent 为**符号化**值
    /// （Skia/FreeType 语义 `D = −descender_raw`）：常规字体（hhea descender 负）
    /// 为正幅长；非规范正值 descender 字体（如 Revalia）为负——行盒 = ascent +
    /// descent 随 Skia 语义收缩。空文本/无可用字体返回 `None`。
    ///
    /// 语义（R4374）：CSS2 §10.8.1 行盒 leading 按 inline box 各自字体度量分布——
    /// chromium 行盒 ascent/descent 取行内字形实际使用的各字体的度量 max，CJK 回退
    /// 字体（NotoSansCJK hhea ascent+descent ≈ 1.448em）高于主字体（DejaVu 1.164em）
    /// 时撑开行盒（16px CJK 行距 24px vs 主字体 strut 19px，tis-004 oracle 帧实测）。
    /// ZW 旧行盒只用主字体 strut 度量 → CJK 行偏矮。消费门禁 `ZW_FALLBACK_LINE_METRICS`。
    pub fn fallback_text_line_metrics(&self, primary_id: Option<u32>, text: &str, size: f32) -> Option<(f32, f32)> {
        let font_ids: Vec<u32> = primary_id.into_iter().collect();
        self.fallback_text_line_metrics_with_font_ids(&font_ids, text, size)
    }

    /// R4378：同 [`Self::fallback_text_line_metrics`]，但链头为**有序 CSS face 列表**
    /// （元素 `font-family` 解析序，与 advance 路径 `measure_text_with_fonts` 同源），
    /// global fallback chain 追加其后。
    ///
    /// 多 `@font-face` + unicode-range 页面（content-height-004 谱）垂直度量必须按
    /// CSS 序解析：`high-a-only, deep-b-only` 的 'b' 应落到 deep-b-only（元素声明的
    /// 第二 face），而非 global chain 的 DejaVu/CJK——错链解析会引入错误的（偏大）
    /// 度量撑开行盒（content-height-004 oracle 翻红实证）。
    pub fn fallback_text_line_metrics_with_font_ids(
        &self,
        font_ids: &[u32],
        text: &str,
        size: f32,
    ) -> Option<(f32, f32)> {
        // 链 = 有序 CSS face 列表 + global fallback（去重）。
        let mut chain: Vec<u32> = font_ids.to_vec();
        for &id in &self.fallback_chain {
            if !chain.contains(&id) {
                chain.push(id);
            }
        }
        if chain.is_empty() && self.fonts.contains_key(&0) {
            chain.push(0);
        }
        // 收集实际使用字体 id 去重后再查度量——per-font 度量与 per-char 链解析均经
        // fallback_metrics 缓存（Face+cmap 重解析在 CJK 长文逐 run 调用下开销放大，
        // bench-gate page/medium/layout_ms ×2 实证）。链 Arc 化供缓存键复用（同页
        // 同族列表的 run 共享）。
        let chain: std::sync::Arc<[u32]> = chain.into();
        let mut used: Vec<u32> = Vec::new();
        for ch in text.chars() {
            if let Some(font_id) = self.fallback_metrics_char_font(&chain, ch)
                && !used.contains(&font_id)
            {
                used.push(font_id);
            }
        }
        // 「真回退」窄化实验（R4374 A/B）已证伪回退：oracle +7/+10 vs 全量 +12/+13
        // （hyphens +5 等真收益被误杀），corpus 仅 +1 回收——按 chromium 实际使用
        // 字体度量全量语义保留。
        // R4383（符号化 descent，Skia/FreeType 语义 D = −descender_raw 可负）：
        // 旧 `max(0, −descent)` 起始 0 把**非规范正值 descender 字体**（Revalia hhea
        // descender = +382）的 descent 钳 0 → 纯该字体行盒 = ascent only（52.39）
        // vs chromium = ascent + D_signed = 43.07（content-height-004 probe 定谳）。
        // 改按「used 字体集内取 max、不钳非负」——常规字体（descender 负）−descent
        // 为正、逐字节不变；仅正值 descender 字体行盒按 Skia 语义收缩。驱动:
        // WPT CSS2/visudet content-height-001/002/003。
        let mut max = (0.0_f32, f32::NEG_INFINITY);
        let mut found = false;
        for font_id in used {
            if let Some((ascent, descent, _)) = self.fallback_metrics_per_font(font_id, size) {
                max.0 = max.0.max(ascent);
                max.1 = max.1.max(-descent);
                found = true;
            }
        }
        found.then_some(max)
    }

    /// 测量字符 advance 宽度（含回退）
    pub fn measure_advance(&self, primary_id: u32, code_point: char, size: f32) -> f32 {
        self.measure_advance_with_variations(primary_id, code_point, size, &[])
    }

    /// 测量指定 OpenType axis vector 下的字符 advance 宽度（含回退）；语义同
    /// [`Self::measure_advance`]，供可变字体按字号选择光学尺寸等调用方与光栅化同源。
    pub fn measure_advance_with_variations(
        &self,
        primary_id: u32,
        code_point: char,
        size: f32,
        variations: &[crate::font::OpenTypeVariation],
    ) -> f32 {
        if variations.is_empty()
            && self.font_allows_code_point(primary_id, code_point)
            && let Some(bitmap) = self.bitmap_glyphs.get(&(primary_id, code_point as u32, size.to_bits()))
        {
            return bitmap.advance;
        }
        if self.ahem_font_id == Some(primary_id) && is_ahem_disclosure_triangle(code_point) {
            return size;
        }
        // 快路径：轻量测量（不产位图）——CJK 页每帧 paint 对每个 (字符, 字号)
        // 测量一次，旧实现走 rasterize_glyph_with_fallback 连位图一起光栅化
        // （每字形数十微秒）。advance 必须与光栅化路径同源，否则布局宽度漂移：
        // - freetype-raster（默认 feature）：FreeType load_glyph 读 advance
        //   （26.6 定点，与绘制光栅化完全一致）
        // - 纯 fontdue：metrics（纯几何，不产位图）
        // 仅当 advance > 0 时提前返回；零宽字形等 edge case 回退旧路径，覆盖
        // 语义（glyph_has_coverage 位图判定）与旧版完全一致。
        let chain = self.lookup_chain(primary_id);
        for font_id in chain {
            if !self.font_allows_code_point(font_id, code_point) {
                continue;
            }
            if !self.fonts.contains_key(&font_id) {
                continue;
            }
            // 与 rasterize_glyph_with_fallback 相同的缺字检查（空白字符跳过——
            // 空白在任意字体都视为可用，由 advance 决定实际宽度）
            if !code_point.is_whitespace() && !self.font_has_glyph(font_id, code_point) {
                continue;
            }
            #[cfg(feature = "freetype-raster")]
            if let Some(bytes) = self.font_data.get(&font_id) {
                let resolved = self.resolved_font_variations(font_id, variations);
                if let Ok(advance) =
                    freetype_raster::measure_advance(bytes, self.face_index(font_id), code_point, size, &resolved)
                    && advance > 0.0
                {
                    return advance;
                }
            }
            #[cfg(not(feature = "freetype-raster"))]
            {
                let font = match self.fontdue_font(font_id) {
                    Ok(font) => font,
                    Err(_) => continue,
                };
                let metrics = font.metrics(code_point, size);
                if metrics.advance_width > 0.0 {
                    return metrics.advance_width;
                }
            }
        }
        // 回退：零宽字形等边缘 case 走原光栅化路径（coverage 语义一致）
        self.rasterize_glyph_with_fallback_and_variations(primary_id, code_point, size, variations)
            .map(|(_, bitmap)| bitmap.advance)
            .unwrap_or(size * 0.5)
    }

    /// 解析字符在主字体及回退链中的实际字体 ID（不触发光栅化）。
    pub fn resolve_font_id(&self, primary_id: u32, code_point: char) -> u32 {
        let chain = self.lookup_chain(primary_id);
        self.resolve_font_for_code_point_in_chain(&chain, code_point)
            .unwrap_or(primary_id)
    }

    /// 查询字体指定 OpenType variation axis 的设计坐标范围 `(min, default, max)`；
    /// 字体不存在或不含该轴时返回 `None`。
    pub fn font_variation_axis_range(&self, font_id: u32, tag: [u8; 4]) -> Option<(f32, f32, f32)> {
        let data = self.font_data.get(&font_id)?;
        let face = rustybuzz::ttf_parser::Face::parse(data, self.face_index(font_id)).ok()?;
        face.variation_axes()
            .into_iter()
            .find(|axis| axis.tag.to_bytes() == tag)
            .map(|axis| (axis.min_value, axis.def_value, axis.max_value))
    }

    fn glyph_has_coverage(code_point: char, bitmap: &GlyphBitmap) -> bool {
        if code_point.is_whitespace() {
            return bitmap.advance > 0.0;
        }
        bitmap.width > 0 && bitmap.height > 0
    }

    /// 已加载字体数量
    pub fn len(&self) -> usize {
        self.fonts.len()
    }

    /// 是否为空
    pub fn is_empty(&self) -> bool {
        self.fonts.is_empty()
    }
}

fn is_ahem_disclosure_triangle(code_point: char) -> bool {
    matches!(code_point, '\u{25B8}' | '\u{25C2}' | '\u{25BE}' | '\u{25B4}')
}

/// Ahem 方块的 `y_offset`（坐标约定 `y_offset = bitmap_top − height`，基线系）。
///
/// raster 落位 `top = glyph.y − y_offset − height`（glyph.y = 基线）。Ahem 方块跨骑基线：
/// 顶 = baseline − ascent（0.8em）、底 = baseline + descent（0.2em），故
/// `y_offset = −(height − ascent)`（= fontdue `metrics.ymin`，descendant 侧露出 0.2em）。
/// 旧实现 `−ascent` 使位图整体上移 0.2em（方块落在 [baseline − 1.0em, baseline]，
/// test/ref 双侧同移致自源 reftest 互相抵消，仅 blocks-020 等「方块须对齐盒边」案暴露
/// 红/绿错位）。
fn ahem_square_y_offset(ascent: f32, height: u16) -> i16 {
    -((height as f32 - ascent).round() as i16)
}

fn ahem_disclosure_triangle_bitmap(code_point: char, width: u16, height: u16) -> Option<Vec<u8>> {
    if !is_ahem_disclosure_triangle(code_point) {
        return None;
    }
    let w = usize::from(width);
    let h = usize::from(height);
    let mut data = vec![0u8; w.saturating_mul(h)];
    if w == 0 || h == 0 {
        return Some(data);
    }
    let max_x = (w - 1) as f32;
    let max_y = (h - 1) as f32;
    for y in 0..h {
        for x in 0..w {
            let xf = x as f32;
            let yf = y as f32;
            let inside = match code_point {
                '\u{25B8}' => xf <= max_x - (yf - max_y * 0.5).abs(),
                '\u{25C2}' => xf >= (yf - max_y * 0.5).abs(),
                '\u{25BE}' => yf <= max_y - (xf - max_x * 0.5).abs(),
                '\u{25B4}' => yf >= (xf - max_x * 0.5).abs(),
                _ => false,
            };
            if inside {
                data[y * w + x] = 255;
            }
        }
    }
    Some(data)
}

impl Default for FontLoader {
    fn default() -> Self {
        Self::new()
    }
}

/// WOFF / WOFF2 容器解码；非容器或解码失败返回 `None`（回落 sfnt 校验路径，
/// 由 face 解析给出既有 ParseFailed 信任边界错误）。
fn decode_webfont_container(data: &[u8]) -> Option<Vec<u8>> {
    if crate::font::woff::is_woff(data) {
        crate::font::woff::decode_woff(data)
    } else if crate::font::woff::is_woff2(data) && std::env::var("ZW_WOFF2").as_deref() != Ok("0") {
        crate::font::woff::decode_woff2(data)
    } else {
        None
    }
}

/// 从 OpenType/TrueType 字体字节中解析字体族名称。
///
/// 解析 `name` 表（nameID=1）获取 Font Family Name。
/// 优先使用 Windows 平台（platformID=3, encodingID=1, UTF-16BE），
/// 回退到 Macintosh 平台（platformID=1, encodingID=0, ASCII）。
/// R4373：ttcf（font collection）感知的 name 表解析——SuperOTC（NotoSansCJK
/// 系列 .ttc）每 face 独立 name 表，旧实现把 collection 头当 sfnt 读致族名
/// 解析恒 None（face 不入 family_map → 通用族别名映射 miss，如 monospace →
/// "Noto Sans Mono CJK SC"）。`face_index` 越界回落 face 0。
pub(crate) fn parse_font_family_name_at(data: &[u8], face_index: u32) -> Option<String> {
    parse_font_name_at(data, face_index, 1)
}

/// 从 OpenType/TrueType 字体字节中解析 PostScript 名称（`name` 表 nameID=6）。
///
/// 用于从 TTC collection 中按名称定位目标 face（如 PingFangSC-Regular），不依赖
/// collection 内 face 的排列顺序。
#[cfg(target_os = "macos")]
pub(crate) fn parse_font_postscript_name_at(data: &[u8], face_index: u32) -> Option<String> {
    parse_font_name_at(data, face_index, 6)
}

fn parse_font_name_at(data: &[u8], face_index: u32, wanted_name_id: u16) -> Option<String> {
    // R4373：TTC 规范特性——collection 内各 face 的表 offset 为**文件绝对**（非
    // face 相对），故 name 表切片须回到原始全文件数据；face 目录本身 face 相对。
    let full = data;
    let mut data = data;
    // ttcf 头：tag(4) version(4) numFonts(4) offsets[numFonts](4 each)
    if data.len() >= 12 && &data[0..4] == b"ttcf" {
        let num_fonts = u32_from_be(data, 8)? as usize;
        if num_fonts == 0 {
            return None;
        }
        let index = face_index as usize;
        let pick = if index < num_fonts { index } else { 0 };
        let face_offset = u32_from_be(data, 12 + pick * 4)? as usize;
        data = data.get(face_offset..)?;
    }
    // OpenType 文件头：offset table
    // 0-3: sfVersion (0x00010000 = TrueType, 'OTTO' = CFF)
    // 4-5: numTables
    // 6-11: searchRange, entrySelector, rangeShift
    if data.len() < 12 {
        return None;
    }
    let num_tables = u16_from_be(data, 4)? as usize;

    // 表记录从偏移 12 开始，每条 16 字节
    let records_start = 12;
    let records_end = records_start + num_tables * 16;
    if records_end > data.len() {
        return None;
    }

    // 查找 'name' 表
    let mut name_offset = None;
    let mut name_length = None;
    for i in 0..num_tables {
        let rec = records_start + i * 16;
        let tag = &data[rec..rec + 4];
        if tag == b"name" {
            name_offset = Some(u32_from_be(data, rec + 8)? as usize);
            name_length = Some(u32_from_be(data, rec + 12)? as usize);
            break;
        }
    }

    let name_off = name_offset?;
    let name_len = name_length?;
    if name_off + name_len > full.len() {
        return None;
    }
    let table = &full[name_off..name_off + name_len];
    if table.len() < 6 {
        return None;
    }

    let _format = u16_from_be_slice(table, 0)?;
    let count = u16_from_be_slice(table, 2)? as usize;
    let string_offset = u16_from_be_slice(table, 4)? as usize;

    // 遍历 name records，寻找最佳匹配
    // 优先级：Windows (3,1) > Mac (1,0)
    let mut win_name: Option<String> = None;
    let mut mac_name: Option<String> = None;

    for i in 0..count {
        let rec = 6 + i * 12;
        if rec + 12 > table.len() {
            break;
        }
        let platform_id = u16_from_be_slice(table, rec)?;
        let encoding_id = u16_from_be_slice(table, rec + 2)?;
        let _lang_id = u16_from_be_slice(table, rec + 4)?;
        let name_id = u16_from_be_slice(table, rec + 6)?;
        let str_len = u16_from_be_slice(table, rec + 8)? as usize;
        let str_off = u16_from_be_slice(table, rec + 10)? as usize;

        // nameID 1 = Font Family Name；6 = PostScript Name
        if name_id != wanted_name_id {
            continue;
        }

        let abs_str_start = string_offset + str_off;
        let abs_str_end = abs_str_start + str_len;
        if abs_str_end > table.len() {
            continue;
        }
        let str_data = &table[abs_str_start..abs_str_end];

        if platform_id == 3 && encoding_id == 1 {
            // Windows Unicode BMP (UTF-16BE)
            win_name = decode_utf16be(str_data);
        } else if platform_id == 1 && encoding_id == 0 {
            // Macintosh Roman (ASCII-like)
            mac_name = String::from_utf8(str_data.to_vec()).ok();
        }
    }

    // 优先 Windows，回退 Mac
    win_name.or(mac_name)
}

/// 从大端序字节切片中读取 u16。
fn u16_from_be_slice(data: &[u8], offset: usize) -> Option<u16> {
    if offset + 2 > data.len() {
        return None;
    }
    Some(u16::from_be_bytes([data[offset], data[offset + 1]]))
}

/// 从大端序字节切片中读取 u16（绝对偏移）。
fn u16_from_be(data: &[u8], offset: usize) -> Option<u16> {
    u16_from_be_slice(data, offset)
}

/// 从大端序字节切片中读取 u32。
fn u32_from_be(data: &[u8], offset: usize) -> Option<u32> {
    if offset + 4 > data.len() {
        return None;
    }
    Some(u32::from_be_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ]))
}

/// 解码 UTF-16BE 字节为 String。
fn decode_utf16be(data: &[u8]) -> Option<String> {
    if !data.len().is_multiple_of(2) {
        return None;
    }
    let chars: Vec<u16> = (0..data.len())
        .step_by(2)
        .map(|i| u16::from_be_bytes([data[i], data[i + 1]]))
        .collect();
    String::from_utf16(&chars).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R3856 Ahem em-box 落位契约：方块跨骑基线 [baseline − 0.8em, baseline + 0.2em]
    ///（Skia/chromium 同）。坐标约定 `y_offset = bitmap_top − height`，raster 落位
    /// `top = glyph.y − y_offset − height`（glyph.y = 基线）。driving：blocks-020/021/022
    /// ——旧 `−ascent` 让方块整体高 0.2em（[b−1.0em, b]），test/ref 双侧同移致自源 reftest
    /// 互相抵消，仅「方块须精确对齐盒边」案（绿色 XXX 须盖满 300×100 红色 outer）暴露。
    #[test]
    fn ahem_square_y_offset_places_bitmap_across_baseline() {
        // Ahem upem=1000：ascent 0.8em。size=100px → h=100、ascent=80。
        for (size, ascent) in [(100.0_f32, 80.0_f32), (20.0, 16.0), (16.0, 12.8)] {
            let h = size.ceil() as u16;
            let y_offset = ahem_square_y_offset(ascent, h);
            let baseline = 1000.0_f32;
            let top = baseline - y_offset as f32 - f32::from(h);
            let bottom = top + f32::from(h);
            assert!(
                (top - (baseline - ascent)).abs() <= 1.0,
                "size={size}: bitmap top 应 = baseline − ascent（{:.1}），实际 {top}",
                baseline - ascent
            );
            assert!(
                (bottom - (baseline + (size - ascent))).abs() <= 1.0,
                "size={size}: bitmap bottom 应 = baseline + descent（{:.1}），实际 {bottom}",
                baseline + (size - ascent)
            );
        }
    }

    /// 查找一个可用的系统字体文件
    fn find_system_font() -> Option<std::path::PathBuf> {
        let candidates = [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
        ];
        for path in &candidates {
            if std::path::Path::new(path).exists() {
                return Some(std::path::PathBuf::from(path));
            }
        }
        None
    }

    /// Phase 2（`freetype-raster` feature）：FreeType 光栅化路径端到端 + 坐标约定守卫。
    ///
    /// 用 bundled Ahem.ttf（WPT 标准方块字体）调 `freetype_raster::rasterize`，
    /// 断言位图非空 + 尺寸 ≈ font_size（Ahem 方块）+ y_offset = bitmap_top − height
    /// 约定成立（y_offset 在 [−height, 0] 区间，位图顶在 baseline 上方）。仅 feature 开时编译。
    #[cfg(feature = "freetype-raster")]
    #[test]
    fn freetype_rasterize_ahem_glyph_end_to_end() {
        // loader.rs 在 crates/render-foundation/src/font/，4 级 .. 回 workspace 根。
        const AHEM_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Ahem.ttf");
        let bm = freetype_raster::rasterize(&Arc::new(FontSource::Owned(AHEM_TTF.to_vec())), 0, 'X', 20.0, &[])
            .expect("FreeType should rasterize Ahem 'X' @20px");
        // Ahem 方块：位图非空，宽高 ≈ 20px（FreeType @20px 实测 20×20，A4）。
        assert!(
            bm.width > 0 && bm.height > 0,
            "non-empty bitmap, got {}x{}",
            bm.width,
            bm.height
        );
        assert!(
            (bm.width as i32 - 20).abs() <= 1 && (bm.height as i32 - 20).abs() <= 1,
            "Ahem @20px ≈ 20x20, got {}x{}",
            bm.width,
            bm.height
        );
        // 坐标约定：y_offset = bitmap_top − height。Ahem 方块顶 ≈ ascent（~16px @20px），
        // 故 y_offset ≈ 16 − 20 = −4 ± 容差。负值表示位图顶在 baseline 上方。
        assert!(
            (-(bm.height as i16)..=0).contains(&bm.y_offset),
            "y_offset in [-height, 0], got {}",
            bm.y_offset
        );
        // advance ≈ font_size（Ahem 等宽 = em）。
        assert!((bm.advance - 20.0).abs() < 2.0, "Ahem advance ≈ 20, got {}", bm.advance);
    }

    /// R1950 诊断：grid-fitted slot advance（当前 ZW，glyph.advance().x/64）vs
    /// linearHoriAdvance（chromium/Skia 用于 text layout，unhinted scaled）。
    /// 验假设：linearHoriAdvance ≈ chromium 0.797×fs，slot advance（hinted）≈0.833×fs。
    /// 跳过若系统无 LiberationSerif。
    #[test]
    #[cfg(feature = "freetype-raster")]
    fn diag_linear_vs_gridfitted_advance() {
        let path = "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf";
        let data = match std::fs::read(path) {
            Ok(d) => d,
            Err(_) => {
                eprintln!("diag: LiberationSerif not found at {path}, skip");
                return;
            }
        };
        let lib = freetype::Library::init().expect("FT init");
        let face = lib.new_memory_face2(data, 0).expect("FT face");
        let size = 16.0_f64;
        face.set_char_size((size * 64.0) as isize, (size * 64.0) as isize, 0, 0)
            .expect("FT set_char_size");
        eprintln!("diag: char gridfitted(×fs) linear(×fs)  [chromium m≈0.797×fs]");
        for ch in ['m', 'i', 'W', 'n', 'o', 'a', 'l'] {
            let idx = match face.get_char_index(ch as usize) {
                Some(i) => i,
                None => continue,
            };
            face.load_glyph(idx, freetype::face::LoadFlag::DEFAULT)
                .expect("FT load_glyph");
            let slot = face.glyph();
            let gridfitted = slot.advance().x as f64 / 64.0;
            let linear = slot.linear_hori_advance() as f64 / 65536.0;
            eprintln!(
                "diag:  {ch:?}  {gf:.4} ({gfr:.4}×fs)   {lin:.4} ({linr:.4}×fs)",
                gf = gridfitted,
                gfr = gridfitted / size,
                lin = linear,
                linr = linear / size,
            );
        }
    }

    /// 加载系统字体数据（如果可用）
    fn load_system_font_data() -> Option<Vec<u8>> {
        let path = find_system_font()?;
        std::fs::read(path).ok()
    }

    /// R3993：generic bold face 解析必须取**实际解析到的 sans 族的同族第二 face**。
    ///
    /// 旧逻辑 `family_map.get("Arial").get(1)` 在无 Arial 环境（Linux Liberation Sans
    /// 谱系）落到「任意族的第二 face」或 fallback regular——`sans-serif:700` 请求渲染
    /// regular 字形（`<b>` / font-weight:bold 不生效）。系统无 Liberation Sans 时跳过。
    #[test]
    fn r3993_generic_bold_resolves_to_same_family_second_face() {
        let Some(data) = std::fs::read("/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf").ok() else {
            eprintln!("r3993: Liberation Sans not found, skip");
            return;
        };
        let Some(bold) = std::fs::read("/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf").ok() else {
            eprintln!("r3993: Liberation Sans Bold not found, skip");
            return;
        };
        let mut loader = FontLoader::new();
        let regular_id = loader.load_font(&data).expect("load Liberation Sans");
        loader.load_font(&bold).expect("load Liberation Sans Bold");

        let resolver = loader.build_font_resolver();
        let sans_bold = resolver
            .get("sans-serif:700")
            .copied()
            .expect("sans-serif:700 registered");
        assert_ne!(
            sans_bold, regular_id,
            "R3993: sans-serif:700 must resolve to the bold face, not the regular face"
        );
        // serif:700 同语义：实际解析到的 serif 族的第二 face（无 serif face 加载时
        // serif 回落 default sans——此时同族第二 face 仍非 regular，亦合规）。
        let serif = resolver.get("serif").copied().expect("serif registered");
        assert_ne!(
            resolver.get("serif:700"),
            Some(&regular_id),
            "R3993: serif:700 must not resolve to the sans regular face"
        );
        assert!(resolver.contains_key("serif:700") && serif != u32::MAX);
    }

    /// P9-D2（R5072）：system-ui/cursive/fantasy 与 sans-serif 共用 :700 face；
    /// monospace:700 族内回退（无同族 Bold 时 = 自身，不得跨族取 sans bold）。
    /// 手工加载 Liberation R+B 构造确定性环境（无字体时跳过，同 R3993 口径）。
    #[test]
    fn p9d2_generic_and_system_ui_bold_aliases_registered() {
        let Some(data) = std::fs::read("/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf").ok() else {
            eprintln!("p9d2: Liberation Sans not found, skip");
            return;
        };
        let Some(bold) = std::fs::read("/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf").ok() else {
            eprintln!("p9d2: Liberation Sans Bold not found, skip");
            return;
        };
        let mut loader = FontLoader::new();
        loader.load_font(&data).expect("load Liberation Sans");
        loader.load_font(&bold).expect("load Liberation Sans Bold");
        let resolver = loader.build_font_resolver();

        let sans_bold = resolver
            .get("sans-serif:700")
            .copied()
            .expect("sans-serif:700 registered");
        for family in ["system-ui", "cursive", "fantasy"] {
            let key = format!("{family}:700");
            assert_eq!(
                resolver.get(&key),
                Some(&sans_bold),
                "P9-D2: {key} must share the sans-serif:700 face (same family), got {:?}",
                resolver.get(&key)
            );
        }

        // 单 face mono 族（DejaVu Sans Mono，不载其 Bold）：monospace:700 =
        // monospace 自身——族内回退，禁止跨族取「任意族第二 face」（sans bold）。
        // 注：mono 关键字解析不到任何清单族时落 default face，此时「解析族」的
        // bold face 即正确答案（族语义跟随解析结果，不跟随关键字）。
        let Some(mono_data) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf").ok() else {
            eprintln!("p9d2: DejaVu Sans Mono not found, skip mono assertion");
            return;
        };
        loader.load_font(&mono_data).expect("load DejaVu Sans Mono");
        let resolver = loader.build_font_resolver();
        let mono = resolver.get("DejaVu Sans Mono").copied().expect("mono face registered");
        assert_eq!(
            resolver.get("monospace"),
            Some(&mono),
            "P9-D2: monospace must resolve to the loaded mono face"
        );
        assert_eq!(
            resolver.get("monospace:700"),
            Some(&mono),
            "P9-D2: monospace:700 must stay within the mono family when no mono Bold face exists"
        );
    }

    #[test]
    fn test_font_loader_empty() {
        let loader = FontLoader::new();
        assert!(loader.is_empty());
        assert_eq!(loader.len(), 0);
    }

    #[test]
    fn test_font_desc_normal() {
        let desc = FontDesc::normal("Arial");
        assert_eq!(desc.family, "Arial");
        assert_eq!(desc.weight, 400);
        assert!(!desc.italic);
    }

    #[test]
    fn test_font_desc_bold() {
        let desc = FontDesc::bold("Arial");
        assert_eq!(desc.weight, 700);
    }

    #[test]
    fn test_font_loader_get_nonexistent() {
        let loader = FontLoader::new();
        assert!(loader.get(999).is_none());
    }

    #[test]
    fn font_registration_and_normal_render_path_keep_fontdue_lazy() {
        const LATO_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(LATO_TTF).expect("register bundled Lato font");

        assert_eq!(
            loader.parsed_fontdue_count(),
            0,
            "registration must not expand glyph outlines"
        );
        assert!(loader.build_font_resolver().contains_key("sans-serif"));
        assert!(loader.line_metrics_full(font_id, 16.0).is_some());
        assert!(loader.shape_text_cached(font_id, "Hello", 16.0).is_some());
        assert!(loader.rasterize_glyph(font_id, 'H', 16.0).is_ok());
        #[cfg(feature = "freetype-raster")]
        assert_eq!(
            loader.parsed_fontdue_count(),
            0,
            "ttf-parser/rustybuzz/FreeType production paths must stay lightweight"
        );
        #[cfg(not(feature = "freetype-raster"))]
        assert_eq!(
            loader.parsed_fontdue_count(),
            1,
            "the pure Rust raster fallback should parse fontdue only on first use"
        );

        assert!(
            loader.get(font_id).is_some(),
            "legacy fontdue API remains available on demand"
        );
        assert_eq!(loader.parsed_fontdue_count(), 1);
    }

    #[test]
    fn test_font_loader_rasterize_nonexistent() {
        let loader = FontLoader::new();
        let result = loader.rasterize_glyph(999, 'A', 16.0);
        assert!(result.is_err());
    }

    #[test]
    fn test_rasterize_glyph_index_matches_code_point() {
        const LATO_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(LATO_TTF).expect("should load bundled Lato font");
        let glyph_index = loader
            .get(font_id)
            .expect("font should remain loaded")
            .lookup_glyph_index('A');

        let by_code_point = loader.rasterize_glyph(font_id, 'A', 16.0).expect("code point raster");
        let by_index = loader
            .rasterize_glyph_index(font_id, glyph_index, 16.0)
            .expect("indexed raster");

        assert_eq!(by_index.data, by_code_point.data);
        assert_eq!(by_index.width, by_code_point.width);
        assert_eq!(by_index.height, by_code_point.height);
        assert_eq!(by_index.x_offset, by_code_point.x_offset);
        assert_eq!(by_index.y_offset, by_code_point.y_offset);
        assert_eq!(by_index.advance, by_code_point.advance);
    }

    #[test]
    fn rasterize_glyph_index_rejects_out_of_range_index() {
        const LATO_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(LATO_TTF).expect("load bundled Lato");

        assert!(matches!(
            loader.rasterize_glyph_index(font_id, u16::MAX, 16.0),
            Err(FontError::GlyphNotFound {
                font_id: rejected_font,
                glyph_id
            }) if rejected_font == font_id && glyph_id == u32::from(u16::MAX)
        ));
    }

    #[test]
    fn shape_cache_reuses_base_font_results_across_duplicates() {
        const LATO_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");
        const AHEM_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Ahem.ttf");
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(LATO_TTF).expect("should load bundled Lato font");

        let first = loader.shape_text_cached(font_id, "AV", 16.0).expect("first shape");
        let second = loader.shape_text_cached(font_id, "AV", 16.0).expect("cached shape");
        assert_eq!(first.len(), second.len());
        assert_eq!(
            first.iter().map(|glyph| glyph.glyph_id).collect::<Vec<_>>(),
            second.iter().map(|glyph| glyph.glyph_id).collect::<Vec<_>>()
        );
        assert_eq!(loader.shape_cache.lock().expect("shape cache").len(), 1);

        let mut duplicate = loader.duplicate();
        assert_eq!(
            duplicate.shape_cache.lock().expect("duplicate shape cache").len(),
            1,
            "duplicate loaders should reuse stable base-font shaping entries"
        );
        assert_eq!(
            duplicate.font_instance_ids.get(&font_id),
            loader.font_instance_ids.get(&font_id)
        );

        let left_id = loader.load_font(AHEM_TTF).expect("left appended font");
        let right_id = duplicate.load_font(AHEM_TTF).expect("right appended font");
        assert_eq!(left_id, right_id, "duplicates reuse the same numeric font ID");
        assert_ne!(
            loader.font_instance_ids.get(&left_id),
            duplicate.font_instance_ids.get(&right_id),
            "new fonts in separate duplicates require distinct cache identities"
        );
    }

    #[cfg(feature = "freetype-raster")]
    #[test]
    fn variable_axis_changes_freetype_outline_and_resets_to_default() {
        const ROBOTO_EXTREMO: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/RobotoExtremo-VF.subset.ttf");

        let mut loader = FontLoader::new();
        let font_id = loader
            .load_font(ROBOTO_EXTREMO)
            .expect("load RobotoExtremo variable font");
        let glyph_index = loader.get(font_id).expect("loaded font").lookup_glyph_index('e');
        let default_before = loader
            .rasterize_glyph_index(font_id, glyph_index, 64.0)
            .expect("rasterize default instance");
        let condensed = loader
            .rasterize_glyph_index_with_variations(
                font_id,
                glyph_index,
                64.0,
                &[crate::font::OpenTypeVariation::new(*b"wdth", 75.0)],
            )
            .expect("rasterize condensed instance");
        let expanded = loader
            .rasterize_glyph_index_with_variations(
                font_id,
                glyph_index,
                64.0,
                &[crate::font::OpenTypeVariation::new(*b"wdth", 125.0)],
            )
            .expect("rasterize expanded instance");
        let default_after = loader
            .rasterize_glyph_index(font_id, glyph_index, 64.0)
            .expect("reset to default instance");

        assert_ne!(
            (condensed.width, condensed.x_offset, condensed.advance, &condensed.data),
            (expanded.width, expanded.x_offset, expanded.advance, &expanded.data),
            "wdth axis must change the rasterized glyph"
        );
        assert_eq!(default_after.width, default_before.width);
        assert_eq!(default_after.height, default_before.height);
        assert_eq!(default_after.x_offset, default_before.x_offset);
        assert_eq!(default_after.y_offset, default_before.y_offset);
        assert_eq!(default_after.advance, default_before.advance);
        assert_eq!(default_after.data, default_before.data);
    }

    #[test]
    fn shape_cache_separates_text_direction() {
        const LATO_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(LATO_TTF).expect("should load bundled Lato font");

        let ltr = loader
            .shape_text_cached_with_direction(font_id, "ABC", 16.0, crate::font::TextDirection::LeftToRight)
            .expect("LTR shape");
        let rtl = loader
            .shape_text_cached_with_direction(font_id, "ABC", 16.0, crate::font::TextDirection::RightToLeft)
            .expect("RTL shape");

        assert_eq!(ltr.iter().map(|glyph| glyph.cluster).collect::<Vec<_>>(), vec![0, 1, 2]);
        assert_eq!(rtl.iter().map(|glyph| glyph.cluster).collect::<Vec<_>>(), vec![2, 1, 0]);
        assert_eq!(loader.shape_cache.lock().expect("shape cache").len(), 2);
    }

    #[test]
    fn shape_cache_separates_open_type_features() {
        const LATO_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(LATO_TTF).expect("should load bundled Lato font");

        let enabled = loader
            .shape_text_cached_with_features(
                font_id,
                "fi",
                16.0,
                crate::font::TextDirection::LeftToRight,
                &[crate::font::OpenTypeFeature::new(*b"liga", 1)],
            )
            .expect("liga enabled shape");
        let disabled = loader
            .shape_text_cached_with_features(
                font_id,
                "fi",
                16.0,
                crate::font::TextDirection::LeftToRight,
                &[crate::font::OpenTypeFeature::new(*b"liga", 0)],
            )
            .expect("liga disabled shape");

        assert_eq!(enabled.len(), 1);
        assert_eq!(disabled.len(), 2);
        assert_eq!(loader.shape_cache.lock().expect("shape cache").len(), 2);
    }

    #[test]
    fn caller_features_override_font_face_defaults() {
        const LATO_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(LATO_TTF).expect("should load bundled Lato font");
        loader.register_font_features(font_id, vec![crate::font::OpenTypeFeature::new(*b"liga", 0)]);

        let face_default = loader
            .shape_text_cached_with_features(font_id, "fi", 16.0, crate::font::TextDirection::LeftToRight, &[])
            .expect("face default shape");
        let caller_override = loader
            .shape_text_cached_with_features(
                font_id,
                "fi",
                16.0,
                crate::font::TextDirection::LeftToRight,
                &[crate::font::OpenTypeFeature::new(*b"liga", 1)],
            )
            .expect("caller override shape");

        assert_eq!(face_default.len(), 2);
        assert_eq!(caller_override.len(), 1);
    }

    #[test]
    fn test_font_loader_find_nonexistent() {
        let loader = FontLoader::new();
        let desc = FontDesc::normal("NonExistent");
        assert!(loader.find(&desc).is_none());
    }

    /// 加载真实字体文件并验证光栅化输出
    ///
    /// 使用系统 DejaVu 字体验证 fontdue 集成能正确解码字体、
    /// 光栅化 glyph 并生成有效的位图数据。
    #[test]
    fn test_font_loader_with_real_font() {
        let font_data = match load_system_font_data() {
            Some(data) => data,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };

        let mut loader = FontLoader::new();
        let font_id = loader.load_font(&font_data).expect("should load system font");
        assert_eq!(loader.len(), 1);

        // Verify the font can be retrieved
        assert!(loader.get(font_id).is_some());

        // Rasterize 'A' at 16px
        let result = loader.rasterize_glyph(font_id, 'A', 16.0);
        assert!(result.is_ok(), "should rasterize 'A' glyph");

        let bitmap = result.unwrap();
        // Verify bitmap dimensions are reasonable
        assert!(bitmap.width > 0, "width should be > 0, got {}", bitmap.width);
        assert!(bitmap.height > 0, "height should be > 0, got {}", bitmap.height);
        // Verify bitmap data size matches dimensions
        assert_eq!(
            bitmap.data.len(),
            bitmap.width as usize * bitmap.height as usize,
            "bitmap data size should match width * height"
        );
        // Verify advance width is positive
        assert!(
            bitmap.advance > 0.0,
            "advance width should be > 0, got {}",
            bitmap.advance
        );

        // Verify bitmap contains non-zero pixels (the glyph is actually rendered)
        let non_zero_count = bitmap.data.iter().filter(|&&b| b > 0).count();
        assert!(non_zero_count > 0, "bitmap should contain non-zero pixels for 'A'");
    }

    /// R846 Phase A Phase 1：`line_metrics_full` 暴露此前被 `line_metrics` 丢弃的
    /// `line_gap`。验证对真实字体返回 `(ascent, descent, line_gap)` 三元组，且与
    /// `line_metrics` 的 ascent/descent 一致（line_metrics_full 是其超集）。
    #[test]
    fn test_line_metrics_full_exposes_line_gap() {
        let font_data = match load_system_font_data() {
            Some(d) => d,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(&font_data).expect("should load system font");

        let size = 16.0_f32;
        let (asc, desc, line_gap) = loader
            .line_metrics_full(font_id, size)
            .expect("line_metrics_full should return metrics for loaded font");
        // ascent 为正、descent 为负（fontdue 约定）。
        assert!(asc > 0.0, "ascent should be positive, got {asc}");
        assert!(desc <= 0.0, "descent should be <= 0, got {desc}");

        // 与 line_metrics 的一致性：ascent/descent 必须相同（line_metrics_full 是超集）。
        let (asc2, desc2) = loader
            .line_metrics(font_id, size)
            .expect("line_metrics should return metrics");
        assert!((asc - asc2).abs() < 1e-4, "ascent mismatch: {asc} vs {asc2}");
        assert!((desc - desc2).abs() < 1e-4, "descent mismatch: {desc} vs {desc2}");

        // line_gap 有限（不同字体可能为 0，但不应为 NaN）。
        assert!(line_gap.is_finite(), "line_gap should be finite, got {line_gap}");
    }

    /// R4374：`fallback_text_line_metrics` 按 per-char 回退链取实际使用字体度量 max。
    ///
    /// 主字体 DejaVu Sans（a+d≈1.164em）+ 回退 NotoSansCJK（a+d≈1.448em）：
    /// - CJK 文本（主字体缺字形）→ 回退字体度量撑开（ascent > 1.0·size）；
    /// - Latin 文本（主字体全覆盖）→ 主字体自身度量（unrestricted 语义，与 chromium
    ///   「行内字形实际使用字体」一致；strut 侧由 `ZW_FALLBACK_LINE_METRICS` 消费门
    ///   与 R834 谱系打包处理）；
    /// - 空文本 → None。
    #[test]
    fn r4374_fallback_text_line_metrics_uses_fallback_font() {
        let Some(dejavu) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf").ok() else {
            eprintln!("r4374: DejaVuSans not found, skip");
            return;
        };
        let Some(notocjk) = std::fs::read("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc").ok() else {
            eprintln!("r4374: NotoSansCJK not found, skip");
            return;
        };
        let mut loader = FontLoader::new();
        let primary = loader.load_font(&dejavu).expect("load DejaVuSans");
        let cjk = loader.load_font(&notocjk).expect("load NotoSansCJK");
        loader.set_fallback_chain(vec![cjk]);

        let size = 16.0_f32;
        // CJK：主字体缺 あ 字形 → 实际使用 NotoSansCJK（ascent≈1.16em > DejaVu 0.928em）
        let (a_cjk, d_cjk) = loader
            .fallback_text_line_metrics(Some(primary), "\u{3042}", size)
            .expect("CJK char must resolve via fallback chain");
        assert!(
            a_cjk > size,
            "fallback (NotoSansCJK) ascent should exceed 1.0em (18.56 @16px), got {a_cjk}"
        );
        assert!(d_cjk > 0.0, "descent magnitude should be positive, got {d_cjk}");
        // 与 CJK 字体自身 line_metrics_full 同源
        let (a_ref, d_ref, _) = loader.line_metrics_full(cjk, size).expect("cjk metrics");
        assert!(
            (a_cjk - a_ref).abs() < 1e-4,
            "max ascent should equal fallback font ascent"
        );

        // Latin：主字体全覆盖 → 主字体自身度量（unrestricted）
        let (a_lat, _) = loader
            .fallback_text_line_metrics(Some(primary), "abc", size)
            .expect("latin text resolves to primary");
        let (a_pri, _, _) = loader.line_metrics_full(primary, size).expect("primary metrics");
        assert!(
            (a_lat - a_pri).abs() < 1e-4,
            "latin max ascent should equal primary ascent"
        );

        // 空文本 → None
        assert!(loader.fallback_text_line_metrics(Some(primary), "", size).is_none());
    }

    /// R4377 落地守卫（ZRG-2026-09-16-01）：同一 collection 多 face 加载必须共享
    /// 同一份底层字节缓冲，不得每 face 各持一份全量拷贝——NotoSansCJK-Regular.ttc
    /// （~19.5 MB）face 0+7 双载（font/system.rs 回退 + monospace）旧实现每进程
    /// 多占 ~19.5 MiB。字体数据注册后只读，`Arc` 共享即正确语义。
    #[test]
    fn r4377_collection_faces_share_one_data_buffer() {
        let Ok(ttc) = std::fs::read("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc") else {
            eprintln!("r4377: NotoSansCJK-Regular.ttc not found, skip");
            return;
        };
        let mut loader = FontLoader::new();
        let face0 = loader.load_font_at_index(&ttc, 0).expect("load collection face 0");
        let face7 = loader.load_font_at_index(&ttc, 7).expect("load collection face 7");
        assert_ne!(face0, face7, "each face gets a distinct font id");

        let (Some(d0), Some(d7)) = (loader.font_data.get(&face0), loader.font_data.get(&face7)) else {
            panic!("both faces must have registered data");
        };
        assert!(
            Arc::ptr_eq(d0, d7),
            "faces of the same collection must share one Arc buffer, not per-face copies"
        );
        // 共享缓冲下 face 元数据保持独立：face index 各自记录。
        assert_eq!(loader.face_index(face0), 0);
        assert_eq!(loader.face_index(face7), 7);
    }

    /// 测试不同大小的光栅化产生不同尺寸的 glyph
    #[test]
    fn test_font_loader_rasterize_different_sizes() {
        let font_data = match load_system_font_data() {
            Some(data) => data,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };

        let mut loader = FontLoader::new();
        let font_id = loader.load_font(&font_data).expect("should load");

        let small = loader.rasterize_glyph(font_id, 'M', 12.0).unwrap();
        let large = loader.rasterize_glyph(font_id, 'M', 32.0).unwrap();

        // Larger font size should generally produce larger or equal bitmaps
        let small_area = small.width as u32 * small.height as u32;
        let large_area = large.width as u32 * large.height as u32;
        assert!(
            large_area >= small_area,
            "larger font size should produce >= bitmap area: {large_area} vs {small_area}"
        );

        // Advance width should scale proportionally
        assert!(
            large.advance > small.advance,
            "large advance ({}) should > small advance ({})",
            large.advance,
            small.advance
        );
    }

    /// 测试加载无效字节会返回解析错误
    #[test]
    fn test_font_loader_invalid_bytes() {
        let mut loader = FontLoader::new();
        let result = loader.load_font(&[0xFF, 0xFE, 0xFD, 0xFC]);
        assert!(result.is_err());
    }

    /// 测试重复加载同一字体会分配不同 ID
    #[test]
    fn test_font_loader_duplicate_loads() {
        let font_data = match load_system_font_data() {
            Some(data) => data,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };

        let mut loader = FontLoader::new();
        let id1 = loader.load_font(&font_data).unwrap();
        let id2 = loader.load_font(&font_data).unwrap();
        assert_ne!(id1, id2, "each load should get a unique ID");
        assert_eq!(loader.len(), 2);
    }

    /// 测试多个不同字符的光栅化
    #[test]
    fn test_font_loader_rasterize_multiple_chars() {
        let font_data = match load_system_font_data() {
            Some(data) => data,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };

        let mut loader = FontLoader::new();
        let font_id = loader.load_font(&font_data).expect("should load");

        // Rasterize several characters and verify they all produce valid bitmaps
        for ch in ['A', 'z', '0', ' ', '!'] {
            let result = loader.rasterize_glyph(font_id, ch, 20.0);
            assert!(result.is_ok(), "should rasterize '{}'", ch);
            let bitmap = result.unwrap();
            assert_eq!(
                bitmap.data.len(),
                bitmap.width as usize * bitmap.height as usize,
                "bitmap data size mismatch for '{}'",
                ch
            );
            assert!(
                bitmap.advance >= 0.0,
                "advance should be >= 0 for '{}', got {}",
                ch,
                bitmap.advance
            );
        }
    }

    /// 测试 glyph 偏移量属性
    #[test]
    fn test_font_loader_glyph_offsets() {
        let font_data = match load_system_font_data() {
            Some(data) => data,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };

        let mut loader = FontLoader::new();
        let font_id = loader.load_font(&font_data).expect("should load");

        let bitmap = loader.rasterize_glyph(font_id, 'g', 16.0).unwrap();
        // 'g' typically has a negative y_offset (descender)
        // Just verify the offset values are within reasonable bounds
        assert!(
            bitmap.x_offset.abs() < 100,
            "x_offset should be reasonable, got {}",
            bitmap.x_offset
        );
        assert!(
            bitmap.y_offset.abs() < 100,
            "y_offset should be reasonable, got {}",
            bitmap.y_offset
        );
    }

    #[test]
    fn test_font_loader_default() {
        let loader = FontLoader::default();
        assert!(loader.is_empty());
    }

    #[test]
    fn test_font_desc_normal_default_weight() {
        let desc = FontDesc::normal("TestFont");
        assert_eq!(desc.weight, 400);
        assert!(!desc.italic);
        assert_eq!(desc.family, "TestFont");
    }

    #[test]
    fn test_font_desc_bold_weight() {
        let desc = FontDesc::bold("TestFont");
        assert_eq!(desc.weight, 700);
        assert!(!desc.italic);
    }

    #[test]
    fn test_font_desc_custom() {
        let desc = FontDesc {
            family: "Serif".to_string(),
            weight: 300,
            italic: true,
        };
        assert_eq!(desc.weight, 300);
        assert!(desc.italic);
    }

    /// 测试加载空字节数据返回错误
    ///
    /// 空的 &[u8] 不是有效字体，load_font 应返回 ParseFailed 错误。
    #[test]
    fn test_font_loader_empty_data() {
        let mut loader = FontLoader::new();
        let result = loader.load_font(&[]);
        assert!(result.is_err(), "空数据应返回错误");
    }

    /// 测试字体 ID 单调递增
    ///
    /// 连续加载多个字体会分配 0, 1, 2... 的递增 ID。
    #[test]
    fn test_font_loader_id_monotonically_increases() {
        let font_data = match load_system_font_data() {
            Some(data) => data,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };

        let mut loader = FontLoader::new();
        let id0 = loader.load_font(&font_data).unwrap();
        let id1 = loader.load_font(&font_data).unwrap();
        let id2 = loader.load_font(&font_data).unwrap();
        assert_eq!(id0, 0);
        assert_eq!(id1, 1);
        assert_eq!(id2, 2);
        assert!(id0 < id1 && id1 < id2, "字体 ID 应严格递增");
    }

    /// 测试加载非常短（但非空）的无效数据
    ///
    /// 仅 1 字节的数据不是有效字体格式。
    #[test]
    fn test_font_loader_single_byte_data() {
        let mut loader = FontLoader::new();
        let result = loader.load_font(&[0x00]);
        assert!(result.is_err(), "单字节数据应返回解析错误");
    }

    /// 测试光栅化控制字符不 panic
    ///
    /// 光栅化 NULL 字符（U+0000）等控制字符应返回有效结果或至少不崩溃。
    #[test]
    fn test_font_loader_rasterize_control_char() {
        let font_data = match load_system_font_data() {
            Some(data) => data,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };

        let mut loader = FontLoader::new();
        let font_id = loader.load_font(&font_data).expect("should load");

        // NULL 字符
        let result = loader.rasterize_glyph(font_id, '\0', 16.0);
        // fontdue 应能处理，即使结果可能是空的 glyph
        assert!(result.is_ok(), "光栅化 NULL 字符不应失败");
    }

    /// 测试字体加载器的内存管理
    #[test]
    fn test_font_loader_memory_usage() {
        let font_data = match load_system_font_data() {
            Some(data) => data,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };

        let mut loader = FontLoader::new();

        // 加载多个字体
        for i in 0..5 {
            let font_id = loader.load_font(&font_data).expect("should load");
            assert_eq!(font_id, i);
        }

        // 验证数量
        assert_eq!(loader.len(), 5);
        assert!(!loader.is_empty());

        // 清理所有字体
        // 注意：没有直接的卸载方法，这是测试真实场景
    }

    /// 测试不同字符的 advance 宽度
    #[test]
    fn test_font_loader_rasterize_advance_width() {
        let font_data = match load_system_font_data() {
            Some(data) => data,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };

        let mut loader = FontLoader::new();
        let font_id = loader.load_font(&font_data).expect("should load");

        // 空格字符
        let space = loader.rasterize_glyph(font_id, ' ', 16.0).unwrap();
        assert!(space.advance >= 0.0);
        assert!(space.width == 0 || space.advance > 0.0);

        // 宽字符 'W' vs 窄字符 'i'
        let w = loader.rasterize_glyph(font_id, 'W', 16.0).unwrap();
        let i = loader.rasterize_glyph(font_id, 'i', 16.0).unwrap();

        // 'W' 通常比 'i' 宽
        assert!(w.advance >= i.advance);
    }

    /// 测试字体查找功能
    #[test]
    fn test_font_loader_find_by_family() {
        let font_data = match load_system_font_data() {
            Some(data) => data,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };

        let mut loader = FontLoader::new();
        let _font_id = loader.load_font(&font_data).expect("should load");

        // 测试查找
        let desc = FontDesc::normal("Arial"); // 可能不匹配，但测试 API
        let found_id = loader.find(&desc);

        // 由于 get_font_family_name 总是返回 None，find 总是返回 None
        assert!(found_id.is_none());
    }

    /// 测试字体 ID 重用（通过重复加载模拟）
    #[test]
    fn test_font_loader_id_sequence() {
        let font_data = match load_system_font_data() {
            Some(data) => data,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };

        let mut loader = FontLoader::new();

        // 加载多个字体验证 ID 分配
        let ids: Vec<u32> = (0..10)
            .map(|_| loader.load_font(&font_data).expect("should load"))
            .collect();

        // 验证 ID 是连续的
        for (i, &id) in ids.iter().enumerate() {
            assert_eq!(id, i as u32);
        }

        // 验证不重复
        let unique_ids: std::collections::HashSet<u32> = ids.iter().cloned().collect();
        assert_eq!(unique_ids.len(), 10);
    }

    /// 测试 rasterize_glyph 对无效 font_id 的处理
    #[test]
    fn test_font_loader_invalid_font_id() {
        let loader = FontLoader::new();

        // 尝试获取不存在的字体
        let result = loader.get(999999);
        assert!(result.is_none());

        // 尝试渲染不存在的字体
        let result = loader.rasterize_glyph(999999, 'A', 16.0);
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), crate::font::FontError::NotFound(_)));
    }

    /// 测试字体加载器的空状态
    #[test]
    fn test_font_loader_state_operations() {
        let loader = FontLoader::new();

        // 初始状态
        assert!(loader.is_empty());
        assert_eq!(loader.len(), 0);

        // 验证无 font_id 的行为
        assert!(loader.get(0).is_none());
        assert!(loader.find(&FontDesc::normal("Test")).is_none());
    }

    /// 测试字体描述符的等价性
    #[test]
    fn test_font_desc_equality() {
        let desc1 = FontDesc::normal("Arial");
        let desc2 = FontDesc {
            family: "Arial".to_string(),
            weight: 400,
            italic: false,
        };
        assert_eq!(desc1, desc2);

        let desc3 = FontDesc::bold("Arial");
        assert_ne!(desc1, desc3);

        let desc4 = FontDesc::italic("Arial");
        assert_ne!(desc1, desc4);
    }

    /// 测试字体描述符的字符串表示
    #[test]
    fn test_font_desc_string_display() {
        let desc = FontDesc::bold("Arial");
        assert_eq!(desc.family, "Arial");
        assert_eq!(desc.weight, 700);
        assert!(!desc.italic);

        let desc = FontDesc::italic("Times New Roman");
        assert_eq!(desc.family, "Times New Roman");
        assert_eq!(desc.weight, 400);
        assert!(desc.italic);
    }

    /// 测试字体加载器的容量处理
    #[test]
    fn test_font_loader_large_dataset() {
        let font_data = match load_system_font_data() {
            Some(data) => data,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };

        let mut loader = FontLoader::new();

        // 加载多个副本来测试大量数据处理
        for i in 0..20 {
            let font_id = loader.load_font(&font_data).expect("should load");
            assert_eq!(font_id, i);

            // 验证每个字体都能正常渲染
            let result = loader.rasterize_glyph(font_id, 'A', 16.0);
            assert!(result.is_ok());
        }

        assert_eq!(loader.len(), 20);
        assert!(!loader.is_empty());
    }

    /// 测试字体加载器的边界条件
    #[test]
    fn test_font_loader_edge_cases() {
        let font_data = match load_system_font_data() {
            Some(data) => data,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };

        let mut loader = FontLoader::new();

        // 测试极大字体尺寸
        let font_id = loader.load_font(&font_data).expect("should load");
        let result = loader.rasterize_glyph(font_id, 'A', 1000.0);
        assert!(result.is_ok());

        // 测试极小字体尺寸
        let result = loader.rasterize_glyph(font_id, 'A', 1.0);
        assert!(result.is_ok());
    }

    /// 测试 fallback 跳过主字体的 .notdef 方块
    #[test]
    fn test_fallback_skips_primary_missing_glyph() {
        let primary_data = match load_system_font_data() {
            Some(data) => data,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };
        let cjk_path = "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc";
        let cjk_data = match std::fs::read(cjk_path) {
            Ok(data) => data,
            Err(_) => {
                eprintln!("skipping: no NotoSansCJK at {cjk_path}");
                return;
            }
        };

        let mut loader = FontLoader::new();
        let primary = loader.load_font(&primary_data).unwrap();
        let cjk = loader.load_font(&cjk_data).unwrap();
        loader.set_fallback_chain(vec![cjk]);

        let primary_font = loader.get(primary).unwrap();
        assert!(!primary_font.has_glyph('中'));

        let (resolved, _) = loader.rasterize_glyph_with_fallback(primary, '中', 20.0).unwrap();
        assert_eq!(resolved, cjk);
    }

    /// 测试字体描述符的权重转换
    #[test]
    fn test_font_desc_weight_conversions() {
        // 测试标准权重
        let normal = FontDesc::normal("Test");
        assert_eq!(normal.weight, 400);

        let bold = FontDesc::bold("Test");
        assert_eq!(bold.weight, 700);

        // 测试自定义权重
        let custom = FontDesc::new("Test", 300, false);
        assert_eq!(custom.weight, 300);

        let custom_bold = FontDesc::new("Test", 800, true);
        assert_eq!(custom_bold.weight, 800);
        assert!(custom_bold.italic);
    }

    /// Ahem 字体辅助：加载 Ahem.ttf 并返回 (FontLoader, font_id)
    fn load_ahem() -> Option<(FontLoader, u32)> {
        let data = include_bytes!("../../../../tests/wpt-runner/fonts/Ahem.ttf");
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(data).ok()?;
        Some((loader, font_id))
    }

    /// 测试 Ahem 字体检测
    ///
    /// 加载 Ahem.ttf 后 is_ahem 应返回 true，系统字体应返回 false。
    #[test]
    fn test_ahem_font_detection() {
        let (loader, ahem_id) = match load_ahem() {
            Some(v) => v,
            None => {
                eprintln!("skipping: Ahem.ttf not found");
                return;
            }
        };
        assert!(loader.is_ahem(ahem_id), "Ahem font ID should be detected");
        // load_ahem 是全新 loader——Ahem 是首个字体（id=0）且 ahem_font_id=0；
        // "id 0 非 Ahem" 的旧假设仅当 loader 先加载过其他字体时成立。改用真实
        // 非 Ahem 字体验证不误判（test-guard --compile-first 直接跑测试二进制、
        // cwd=workspace 根使 Ahem.ttf 可达，首次暴露此假设缺陷，2026-08-15）。
        assert!(!loader.is_ahem(999), "nonexistent font should not be Ahem");
    }

    /// 测试 Ahem 大写字形按真实轮廓渲染为 em 级方块（R4115）。
    ///
    /// Ahem 的 'X'（大写，真实轮廓 = 全 em 轴对齐方块）应渲染为 ≈font_size 见方
    /// 的不透明位图（±1 光栅化取整）；advance = font_size。
    #[test]
    fn test_ahem_uppercase_is_full_box() {
        let (loader, ahem_id) = match load_ahem() {
            Some(v) => v,
            None => {
                eprintln!("skipping: Ahem.ttf not found");
                return;
            }
        };

        for &size in &[10.0f32, 16.0, 20.0, 32.0, 50.0] {
            let bitmap = loader.rasterize_glyph(ahem_id, 'X', size).unwrap();
            let expected = size.ceil() as u16;
            assert_eq!(
                bitmap.width, expected,
                "Ahem 'X' at size={size}: width should be {expected}, got {}",
                bitmap.width
            );
            assert!(
                (bitmap.height as f32 - size).abs() <= 1.0,
                "Ahem 'X' at size={size}: height should be ≈{expected} (±1 rasterization), got {}",
                bitmap.height
            );
            // 平均不透明度应接近全覆盖（全盒轮廓；小尺寸光栅化边缘有 AA）
            let mean_alpha = bitmap.data.iter().map(|&a| a as u32).sum::<u32>() as f32 / bitmap.data.len() as f32;
            assert!(
                mean_alpha >= 240.0,
                "Ahem 'X' at size={size}: should be ≈fully covered (mean alpha {mean_alpha})"
            );
            // advance 应等于 font_size
            assert!(
                (bitmap.advance - size).abs() < 0.01,
                "Ahem advance should be {size}, got {}",
                bitmap.advance
            );
        }
    }

    /// 测试 Ahem 降部字形按真实轮廓渲染（R4115，chromium 对齐）。
    ///
    /// Ahem 'p' 真实轮廓 = 基线下降部小方块（0.2em 高，fontdue 探针实证
    /// ymin=-0.2em height=0.2em），chromium（Skia）按真实轮廓渲染（units-003 ref）。
    /// 旧合成「全 em 方块」对降部字形错误。
    #[test]
    fn test_ahem_descender_glyph_real_outline() {
        let (loader, ahem_id) = match load_ahem() {
            Some(v) => v,
            None => {
                eprintln!("skipping: Ahem.ttf not found");
                return;
            }
        };

        let size = 50.0f32;
        let bitmap = loader.rasterize_glyph(ahem_id, 'p', size).unwrap();
        // 降部方块高 ≈ 0.2em = 10px（±1 光栅化）
        assert!(
            (bitmap.height as f32 - size * 0.2).abs() <= 1.5,
            "Ahem 'p' descender box height should be ≈0.2em={}, got {}",
            size * 0.2,
            bitmap.height
        );
        // y_offset = 降部（负，基线下方）
        assert!(
            bitmap.y_offset < 0,
            "Ahem 'p' descender box should sit below baseline (y_offset<0), got {}",
            bitmap.y_offset
        );
        // advance 不变 = font_size
        assert!(
            (bitmap.advance - size).abs() < 0.01,
            "Ahem advance should be {size}, got {}",
            bitmap.advance
        );
    }

    /// 测试 Ahem 非降部字符渲染为全 em 方块（x 高度/大写/数字/符号，R4115 后仍全盒）。
    ///
    /// Ahem 真实轮廓中 'z'/'0'/'!' 等为全 em 轴对齐方块（'p' 等降部除外，见
    /// [`test_ahem_descender_glyph_real_outline`]）。
    #[test]
    fn test_ahem_non_descender_chars_are_squares() {
        let (loader, ahem_id) = match load_ahem() {
            Some(v) => v,
            None => {
                eprintln!("skipping: Ahem.ttf not found");
                return;
            }
        };

        let size = 20.0f32;
        for ch in ['A', 'z', '0', '!', 'X', 'M'] {
            let bitmap = loader.rasterize_glyph(ahem_id, ch, size).unwrap();
            assert_eq!(bitmap.width, size.ceil() as u16, "Ahem '{ch}' width mismatch");
            assert_eq!(bitmap.height, size.ceil() as u16, "Ahem '{ch}' height mismatch");
            assert!(
                bitmap.data.iter().all(|&a| a == 255),
                "Ahem '{ch}' should be fully opaque"
            );
        }
    }

    /// 测试 Ahem 字体 advance 宽度通过 measure_advance 返回
    #[test]
    fn test_ahem_measure_advance() {
        let (loader, ahem_id) = match load_ahem() {
            Some(v) => v,
            None => {
                eprintln!("skipping: Ahem.ttf not found");
                return;
            }
        };

        for &size in &[12.0f32, 20.0, 48.0] {
            let advance = loader.measure_advance(ahem_id, 'X', size);
            assert!(
                (advance - size).abs() < 0.01,
                "measure_advance should return {size}, got {advance}"
            );
        }
    }

    #[test]
    fn test_ahem_disclosure_triangles_are_em_sized() {
        let (loader, ahem_id) = match load_ahem() {
            Some(v) => v,
            None => {
                eprintln!("skipping: Ahem.ttf not found");
                return;
            }
        };

        let size = 20.0f32;
        for ch in ['\u{25B8}', '\u{25C2}', '\u{25BE}', '\u{25B4}'] {
            let bitmap = loader.rasterize_glyph(ahem_id, ch, size).unwrap();
            assert_eq!(bitmap.width, 20);
            assert_eq!(bitmap.height, 20);
            assert!(
                (bitmap.advance - size).abs() < 0.01,
                "Ahem disclosure triangle advance should be {size}, got {}",
                bitmap.advance
            );
            assert!(
                bitmap.data.contains(&255),
                "Ahem disclosure triangle should have opaque pixels"
            );
            assert!(
                bitmap.data.contains(&0),
                "Ahem disclosure triangle should not be a solid square"
            );
            let advance = loader.measure_advance(ahem_id, ch, size);
            assert!(
                (advance - size).abs() < 0.01,
                "Ahem disclosure triangle measure_advance should be {size}, got {advance}"
            );
        }
    }

    /// 诊断：量化 layout-engine `estimate_char_width` 启发式（字母 0.55×fs、数字 0.5、
    /// 标点 0.4、空格 0.25）与真实系统字体 advance（measure_advance）的系统性误差。
    ///
    /// 目的：为 advance-width plumbing（R221 识别的 183-case 系统性噪声桶）提供数据依据。
    /// 仅打印（--nocapture），不断言——反映真实字体度量分布。
    #[test]
    fn diag_advance_vs_estimate_systematic_error() {
        let font_data = match load_system_font_data() {
            Some(d) => d,
            None => {
                eprintln!("skipping: no system font found");
                return;
            }
        };
        let mut loader = FontLoader::new();
        let font_id = match loader.load_font(&font_data) {
            Ok(id) => id,
            Err(e) => {
                eprintln!("skipping: font load failed: {e}");
                return;
            }
        };
        let size = 16.0f32;
        // (字符, estimate 启发式倍数)
        let samples: &[(char, f32)] = &[
            ('W', 0.55),
            ('i', 0.55),
            ('m', 0.55),
            ('l', 0.55),
            ('A', 0.55),
            ('5', 0.5),
            ('0', 0.5),
            ('.', 0.4),
            (',', 0.4),
            (' ', 0.25),
            ('t', 0.55),
            ('f', 0.55),
            ('H', 0.55),
        ];
        eprintln!("\n=== advance (real vs estimate) at {size}px, font_id={font_id} ===");
        eprintln!("char | real_adv | real_ratio | est_ratio | err%");
        let mut sum_real = 0.0f32;
        let mut sum_est = 0.0f32;
        for &(ch, est_ratio) in samples {
            let real = loader.measure_advance(font_id, ch, size);
            let real_ratio = real / size;
            let est = size * est_ratio;
            let err = if real > 0.0 { 100.0 * (est - real) / real } else { 0.0 };
            eprintln!("  {ch}  | {real:7.2} | {real_ratio:.3}      | {est_ratio:.3}     | {err:+6.1}%");
            sum_real += real;
            sum_est += est;
        }
        let total_err = if sum_real > 0.0 {
            100.0 * (sum_est - sum_real) / sum_real
        } else {
            0.0
        };
        eprintln!("sum: real={sum_real:.2} est={sum_est:.2} total_err={total_err:+.1}%");
    }
}

// ── CJK 栅格化性能探针（临时诊断，2026-08-07）──
// 修复（2026-08-08）：模块内无条件引用 freetype_raster——quickjs 矩阵
//（--no-default-features，render CPU 测试步骤）编译失败。gate 整个探针模块。
#[cfg(test)]
#[cfg(feature = "freetype-raster")]
mod cjk_raster_probe {
    use super::*;
    use std::time::Instant;

    fn load_system_cjk_font() -> Option<Vec<u8>> {
        for path in [
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
        ] {
            if let Ok(bytes) = std::fs::read(path) {
                return Some(bytes);
            }
        }
        None
    }

    #[test]
    fn cjk_raster_cost_probe() {
        let Some(bytes) = load_system_cjk_font() else {
            eprintln!("无系统 CJK 字体，跳过");
            return;
        };
        eprintln!("CJK 字体: {} KB", bytes.len() / 1024);
        let chars = ['测', '中', '文', '字', '体', '栅', '格', '化', '优', '化'];
        let size = 16.0f32;

        // fontdue
        let font = fontdue::Font::from_bytes(bytes.clone(), fontdue::FontSettings::default()).expect("fontdue");
        let mut total = 0.0f64;
        for _ in 0..50 {
            let t = Instant::now();
            for &c in &chars {
                let _ = font.rasterize(c, size);
            }
            total += t.elapsed().as_secs_f64();
        }
        eprintln!("fontdue: {:.3} ms/字", total / 50.0 / chars.len() as f64 * 1000.0);

        // freetype_raster（face 缓存生效验证：前 3 次含首次解析 vs 后 47 次命中缓存）
        let bytes = Arc::new(FontSource::Owned(bytes));
        let mut first_total = 0.0f64;
        let mut rest_total = 0.0f64;
        let mut ok = 0;
        for i in 0..50 {
            let t = Instant::now();
            for &c in &chars {
                if freetype_raster::rasterize(&bytes, 0, c, size, &[]).is_ok() {
                    ok += 1;
                }
            }
            let d = t.elapsed().as_secs_f64();
            if i < 3 {
                first_total += d;
            } else {
                rest_total += d;
            }
        }
        eprintln!(
            "freetype_raster: 前 3 次 {:.3} ms/字，后 47 次 {:.3} ms/字 (成功 {}/{})",
            first_total / 3.0 / chars.len() as f64 * 1000.0,
            rest_total / 47.0 / chars.len() as f64 * 1000.0,
            ok,
            50 * chars.len()
        );
    }
}

#[cfg(test)]
mod r4373_tests {
    use super::*;

    #[test]
    fn ttcf_family_name_resolves_per_face() {
        let data = std::fs::read("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc");
        let Ok(data) = data else {
            return; // 无该字体环境跳过
        };
        assert_eq!(
            parse_font_family_name_at(&data, 7).as_deref(),
            Some("Noto Sans Mono CJK SC")
        );
        assert_eq!(parse_font_family_name_at(&data, 0).as_deref(), Some("Noto Sans CJK JP"));
    }
}

#[cfg(test)]
mod r4373_debug {
    use super::*;

    #[test]
    fn debug_ttcf_offsets() {
        let data = std::fs::read("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc").expect("ttc");
        assert_eq!(&data[0..4], b"ttcf");
        let num = u32_from_be(&data, 8).expect("num") as usize;
        println!("numFonts={num}");
        let off = u32_from_be(&data, 12 + 7 * 4).expect("off7") as usize;
        println!("face7 offset={off} sfnt tag={:?}", &data[off..off + 4]);
        let nt = u16_from_be(&data, off + 4).expect("numtab") as usize;
        println!("face7 numTables={nt}");
        for t in 0..nt {
            let rec = off + 12 + t * 16;
            let tag = &data[rec..rec + 4];
            if tag == b"name" {
                let no = u32_from_be(&data, rec + 8).expect("nameoff") as usize;
                let nl = u32_from_be(&data, rec + 12).expect("namelen") as usize;
                println!("name table off-in-face={no} len={nl}");
                let parsed = parse_font_family_name_at(&data, 7);
                println!("parsed family: {parsed:?}");
            }
        }
    }
}
