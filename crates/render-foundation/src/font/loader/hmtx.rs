use super::{FontLoader, FontSource};
use hashbrown::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// hmtx 字符测量缓存键：完整字体链 + 字号 bits + 字符。
type HmtxCacheKey = (Arc<[u32]>, u32, char);
type HmtxGroupKey = (Arc<[u32]>, u32);

#[derive(Default)]
pub(super) struct HmtxCacheState {
    flat: HashMap<HmtxCacheKey, f32>,
    grouped: HashMap<HmtxGroupKey, HashMap<char, f32>>,
    grouped_entries: usize,
}

impl HmtxCacheState {
    fn clear(&mut self) {
        self.flat.clear();
        self.grouped.clear();
        self.grouped_entries = 0;
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.flat.len() + self.grouped_entries
    }

    #[cfg(test)]
    fn is_empty(&self) -> bool {
        self.flat.is_empty() && self.grouped_entries == 0
    }
}

pub(super) type HmtxCache = Arc<Mutex<HmtxCacheState>>;

impl FontLoader {
    /// 批量测量整段文本的 hmtx advance（无 shaping 上下文）。
    ///
    /// 与 rustybuzz 的 `unshaped_advance_x` 同源（同一 hmtx 表 × size/upem）。
    /// hmtx advance 可逐字符相加，因此缓存字符而不是完整文本，使不同 run 可共享
    /// 重复字符，同时避免为每次测量分配文本 `String`。
    pub fn measure_text_hmtx(&self, font_ids: &[u32], text: &str, font_size: f32) -> f32 {
        if font_size <= 0.0 || text.is_empty() {
            return 0.0;
        }

        let mut chain = font_ids.to_vec();
        for &id in &self.fallback_chain {
            if !chain.contains(&id) {
                chain.push(id);
            }
        }
        if !character_cache_enabled() {
            return text
                .chars()
                .map(|ch| measure_hmtx_char(self, &chain, ch, font_size))
                .sum();
        }
        let mut cache = self.hmtx_cache.lock().expect("hmtx cache poisoned");
        if grouped_cache_enabled() {
            if cache.grouped_entries >= HMTX_CACHE_MAX {
                cache.grouped.clear();
                cache.grouped_entries = 0;
            }
            let chain_key: Arc<[u32]> = chain.into();
            let HmtxCacheState {
                grouped,
                grouped_entries,
                ..
            } = &mut *cache;
            let widths = grouped.entry((chain_key.clone(), font_size.to_bits())).or_default();
            return text
                .chars()
                .map(|ch| {
                    if let Some(&width) = widths.get(&ch) {
                        return width;
                    }
                    let width = measure_hmtx_char(self, &chain_key, ch, font_size);
                    if *grouped_entries < HMTX_CACHE_MAX {
                        widths.insert(ch, width);
                        *grouped_entries += 1;
                    }
                    width
                })
                .sum();
        }
        let chain_key: Arc<[u32]> = chain.clone().into();
        text.chars()
            .map(|ch| {
                let key = (Arc::clone(&chain_key), font_size.to_bits(), ch);
                if let Some(&width) = cache.flat.get(&key) {
                    return width;
                }
                let width = measure_hmtx_char(self, &chain, ch, font_size);
                if cache.flat.len() >= HMTX_CACHE_MAX {
                    cache.flat.clear();
                }
                cache.flat.insert(key, width);
                width
            })
            .sum()
    }

    pub(super) fn clear_hmtx_cache(&self) {
        self.hmtx_cache.lock().expect("hmtx cache poisoned").clear();
    }

    /// hmtx 测量缓存常驻字节估算（T79 账外域仪拍：env 门测量读数，非行为路径）。
    ///
    /// 口径：flat/grouped 两表 hashbrown 槽位容量（槽位数 × 单键值对
    /// size_of）与键内 face 链 `Arc<[u32]>` 目标缓冲之和（按指针地址去重
    /// ——同字号各链独立分配、克隆共享）。thread_local face 缓存（每线程
    /// ≤16 face）不入本读数——dump 线程读不到线程本地存储。估算服务域级
    /// 归因（MB 量级排序），非 allocator 级精确核算。
    pub fn hmtx_cache_bytes(&self) -> u64 {
        fn slot_bytes<K, V>(m: &HashMap<K, V>) -> u64 {
            (std::mem::size_of::<K>()
                .saturating_add(std::mem::size_of::<V>())
                .saturating_mul(m.capacity())) as u64
        }
        let cache = self.hmtx_cache.lock().unwrap_or_else(|e| e.into_inner());
        let mut total = slot_bytes(&cache.flat);
        for inner in cache.grouped.values() {
            total = total.saturating_add(slot_bytes(inner));
        }
        total = total.saturating_add(slot_bytes(&cache.grouped));
        // 键内 face 链 Arc 目标缓冲（len × 4B + 头部）：跨 flat/grouped 去重。
        let mut chains: Vec<*const [u32]> = Vec::new();
        for key in cache
            .flat
            .keys()
            .map(|k| &k.0)
            .chain(cache.grouped.keys().map(|k| &k.0))
        {
            let ptr = Arc::as_ptr(key);
            if chains.iter().all(|seen| !std::ptr::eq(*seen, ptr)) {
                chains.push(ptr);
                total = total.saturating_add(key.len() as u64 * 4);
            }
        }
        total
    }
}

/// hmtx 测量用的 face 缓存：ttf_parser::Face 借用 `bytes`，条目内 Arc 保活字节
/// （T101：Owned 堆份或 mmap 文件映射，均随 Arc 存活）。
struct HmtxCachedFace {
    _bytes: Arc<FontSource>,
    face: rustybuzz::ttf_parser::Face<'static>,
}

thread_local! {
    static HMTX_FACE_CACHE: std::cell::RefCell<std::collections::HashMap<u64, HmtxCachedFace>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

const HMTX_FACE_CACHE_MAX: usize = 16;
const HMTX_CACHE_MAX: usize = 4096;

fn character_cache_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_HMTX_CHAR_CACHE").as_deref() != Ok("0"))
}

fn grouped_cache_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_HMTX_GROUPED_CACHE").as_deref() != Ok("0"))
}

fn measure_hmtx_char(loader: &FontLoader, font_ids: &[u32], ch: char, size: f32) -> f32 {
    HMTX_FACE_CACHE.with(|cache_cell| {
        let mut cache = cache_cell.borrow_mut();
        for &font_id in font_ids {
            let Some(&key) = loader.font_instance_ids.get(&font_id) else {
                continue;
            };
            if cache.contains_key(&key) {
                continue;
            }
            if cache.len() >= HMTX_FACE_CACHE_MAX {
                cache.clear();
            }
            let Some(bytes) = loader.font_data.get(&font_id).cloned() else {
                continue;
            };
            // SAFETY: Face 借用 bytes；同一缓存条目持有 Arc，Face 会先于 bytes drop。
            let slice: &[u8] = &bytes;
            let static_bytes: &'static [u8] = unsafe { std::mem::transmute(slice) };
            let Ok(face) = rustybuzz::ttf_parser::Face::parse(static_bytes, loader.face_index(font_id)) else {
                continue;
            };
            cache.insert(key, HmtxCachedFace { _bytes: bytes, face });
        }

        font_ids
            .iter()
            .filter(|&&font_id| loader.font_allows_code_point(font_id, ch))
            .find_map(|&font_id| {
                let cached = cache.get(loader.font_instance_ids.get(&font_id)?)?;
                let upem = f32::from(cached.face.units_per_em());
                if upem <= 0.0 {
                    return None;
                }
                let glyph_id = cached.face.glyph_index(ch)?;
                let advance = f32::from(cached.face.glyph_hor_advance(glyph_id)?);
                Some(advance * size / upem)
            })
            .unwrap_or(size * 0.5)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATO_TTF: &[u8] = include_bytes!("../../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");

    #[test]
    fn character_cache_reuses_widths_across_runs() {
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(LATO_TTF).expect("register bundled Lato font");
        loader.measure_text_hmtx(&[font_id], "AB", 16.0);
        assert_eq!(loader.hmtx_cache.lock().unwrap().len(), 2);
        loader.measure_text_hmtx(&[font_id], "BA", 16.0);
        assert_eq!(
            loader.hmtx_cache.lock().unwrap().len(),
            2,
            "reordered text should reuse per-character widths"
        );
    }

    #[test]
    fn grouped_character_cache_stays_within_entry_limit() {
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(LATO_TTF).expect("register bundled Lato font");
        let text: String = (0..=HMTX_CACHE_MAX as u32).filter_map(char::from_u32).collect();
        loader.measure_text_hmtx(&[font_id], &text, 16.0);
        assert!(loader.hmtx_cache.lock().unwrap().len() <= HMTX_CACHE_MAX);
    }

    #[test]
    fn fallback_and_unicode_range_changes_clear_character_cache() {
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(LATO_TTF).expect("register bundled Lato font");
        loader.measure_text_hmtx(&[font_id], "A", 16.0);
        loader.set_fallback_chain(vec![font_id]);
        assert!(loader.hmtx_cache.lock().unwrap().is_empty());

        loader.measure_text_hmtx(&[font_id], "A", 16.0);
        loader.register_unicode_ranges(font_id, vec![(0x41, 0x5A)]);
        assert!(loader.hmtx_cache.lock().unwrap().is_empty());
    }

    #[test]
    fn face_cache_uses_font_instance_identity() {
        HMTX_FACE_CACHE.with(|cache| cache.borrow_mut().clear());

        let mut loader = FontLoader::new();
        let font_id = loader.load_font(LATO_TTF).expect("register bundled Lato font");
        let duplicate = loader.duplicate();
        loader.measure_text_hmtx(&[font_id], "first run", 16.0);
        duplicate.measure_text_hmtx(&[font_id], "duplicate run", 16.0);
        HMTX_FACE_CACHE.with(|cache| {
            assert_eq!(
                cache.borrow().len(),
                1,
                "duplicate loader should reuse the same font instance"
            );
        });

        let mut independent = FontLoader::new();
        let independent_id = independent.load_font(LATO_TTF).expect("register independent Lato font");
        independent.measure_text_hmtx(&[independent_id], "independent run", 16.0);
        HMTX_FACE_CACHE.with(|cache| {
            assert_eq!(
                cache.borrow().len(),
                2,
                "independent loader should use a distinct font instance"
            );
        });
    }

    #[test]
    fn measurement_matches_shaping_unshaped_advance() {
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(LATO_TTF).expect("register bundled Lato font");
        for text in ["Hello world", "AVATAR", "The quick brown fox"] {
            let measured = loader.measure_text_hmtx(&[font_id], text, 16.0);
            let shaped = crate::font::TextShaper::new(&loader, Some(crate::primitive::FontId(font_id)))
                .shape_single_line(text, 16.0);
            let unshaped: f32 = shaped.iter().map(|glyph| glyph.unshaped_advance_x).sum();
            let tolerance = text.chars().count() as f32 / 64.0 + 0.01;
            assert!(
                (measured - unshaped).abs() <= tolerance,
                "hmtx({measured:.3}) differs from shaping unshaped({unshaped:.3}): {text:?}"
            );
        }
    }

    #[cfg(feature = "freetype-raster")]
    #[test]
    fn freetype_measurement_matches_shaping_after_no_hinting() {
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(LATO_TTF).expect("register bundled Lato font");
        for text in ["Hello", "WELCOME", "AVATAR", "The quick brown fox"] {
            let measured: f32 = text.chars().map(|ch| loader.measure_advance(font_id, ch, 16.0)).sum();
            let shaped = crate::font::TextShaper::new(&loader, Some(crate::primitive::FontId(font_id)))
                .shape_single_line(text, 16.0);
            let unshaped: f32 = shaped.iter().map(|glyph| glyph.unshaped_advance_x).sum();
            let tolerance = text.chars().count() as f32 / 64.0 + 0.01;
            assert!(
                (measured - unshaped).abs() <= tolerance,
                "measure({measured:.3}) differs from shaping hmtx({unshaped:.3}), tolerance {tolerance:.3}: {text:?}"
            );
        }
    }
}

#[cfg(test)]
mod t79_cache_readings_tests {
    use super::*;

    const LATO_TTF: &[u8] = include_bytes!("../../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");

    /// hmtx 缓存字节读数：测量后为正且与既有条目数读数同向。
    #[test]
    fn hmtx_cache_bytes_positive_after_measure() {
        let mut loader = FontLoader::new();
        let font_id = loader.load_font(LATO_TTF).expect("register bundled Lato font");
        assert_eq!(loader.hmtx_cache_bytes(), 0);
        loader.measure_text_hmtx(&[font_id], "AB", 16.0);
        let bytes = loader.hmtx_cache_bytes();
        assert!(bytes > 0, "cached widths should report bytes, got {bytes}");
        loader.set_fallback_chain(vec![font_id]);
        assert!(loader.hmtx_cache.lock().unwrap().is_empty());
        assert!(loader.hmtx_cache_bytes() < bytes, "clear releases cached key data");
    }
}
