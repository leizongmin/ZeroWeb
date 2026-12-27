// UI 文本 helper 渲染（行 metrics / 垂直居中 / 绘制 / 测量 / 截断）。

// 从 app_render.rs 拆分以控制单文件体积，经 `include!` 文本包含进 app.rs 模块作用域，
// 与 app_render_geometry.rs / app_render_address.rs 同模式；方法保留在 `impl BrowserApp { }` 内，
// self 字段（font_id / font_loader）与 Color / GlyphDraw 等类型直接可达。

impl BrowserApp {
    /// fontdue 行 metrics；无字体时回退为 `(font_size, 0)`。
    fn ui_line_metrics(&self, font_size: f32) -> (f32, f32) {
        let Some(primary) = self.font_id else {
            return (font_size, 0.0);
        };
        self.font_loader
            .line_metrics(primary, font_size)
            .unwrap_or((font_size, 0.0))
    }

    /// 测试 helper：UI 文本行 metrics `(ascent, descent)`。
    #[cfg(test)]
    pub fn ui_line_metrics_for_test(&self, font_size: f32) -> (f32, f32) {
        self.ui_line_metrics(font_size)
    }

    /// 在给定高度内垂直居中 UI 文本，返回 `(text_top, baseline_y)`。
    fn ui_text_centered_in_height(&self, height: f32, font_size: f32) -> (f32, f32) {
        let (text_top, ascent) = self.ui_text_top_in_box(0.0, height, font_size);
        (text_top, text_top + ascent)
    }

    /// 在给定矩形高度内垂直居中 UI 文本，返回 `(text_top, ascent)`。
    fn ui_text_top_in_box(&self, box_y: f32, box_h: f32, font_size: f32) -> (f32, f32) {
        let (ascent, descent) = self.ui_line_metrics(font_size);
        let line_h = ascent - descent;
        let text_top = box_y + (box_h - line_h) / 2.0;
        (text_top, ascent)
    }

    /// UI 文本 OpenType axis：系统变量字体（macOS SFNS）按逻辑字号选择光学尺寸
    /// `opsz`（13px 界面落 SF Pro Text 端，而非默认 Display 28——后者字距偏紧，
    /// 与 macOS 系统 UI 字体宽度不一致）。无 `opsz` 轴（其他平台/静态字体）返回 None。
    fn ui_font_variations(&self, font_size: f32) -> Option<std::sync::Arc<[zero_render_foundation::font::OpenTypeVariation]>> {
        let (min, _default, max) = self.ui_opsz_axis?;
        let scale = if self.scale_factor > 0.0 { self.scale_factor } else { 1.0 };
        let logical_size = font_size / scale;
        let opsz = logical_size.clamp(min, max);
        Some(std::sync::Arc::from([zero_render_foundation::font::OpenTypeVariation::new(
            *b"opsz", opsz,
        )]))
    }

    /// UI 文本逐字符 advance（与 [`Self::ui_font_variations`] 同源）。
    fn ui_text_advance(&self, primary_id: u32, ch: char, font_size: f32) -> f32 {
        let variations = self.ui_font_variations(font_size);
        self.font_loader
            .measure_advance_with_variations(primary_id, ch, font_size, variations.as_deref().unwrap_or(&[]))
    }

    /// UI 文本整串 shape（总宽 + 逐字符 `(字符, 字体 ID, x 偏移)`），命中
    /// [`Self::ui_text_shape_cache`] 零解析。字体回退解析与 advance 按逻辑字号
    /// 应用系统可变字体光学尺寸轴，菜单/工具栏标签不变而逐帧重跑是渐入帧 scene
    /// 成本主项（T28-P37）。
    fn ui_text_shape(&self, text: &str, font_size: f32) -> UiTextShape {
        const UI_TEXT_SHAPE_CACHE_CAP: usize = 512;
        let Some(primary) = self.font_id else {
            return (0.0, Vec::new());
        };
        let variations = self.ui_font_variations(font_size);
        let variation_key = variations
            .as_deref()
            .and_then(|values| values.first())
            .map_or(0, |variation| variation.value.to_bits());
        let key = (text.to_string(), font_size.to_bits(), variation_key);
        if let Some(hit) = self.ui_text_shape_cache.borrow().get(&key) {
            return hit.clone();
        }
        let mut shape = Vec::new();
        let mut x = 0.0f32;
        for ch in text.chars() {
            let font_id = self.font_loader.resolve_font_id(primary, ch);
            shape.push((ch, font_id, x));
            x += self.ui_text_advance(primary, ch, font_size);
        }
        {
            let mut cache = self.ui_text_shape_cache.borrow_mut();
            if cache.len() >= UI_TEXT_SHAPE_CACHE_CAP {
                cache.clear();
            }
            cache.insert(key, (x, shape.clone()));
        }
        (x, shape)
    }

    /// 绘制 UI 文本（使用字体回退链和真实 advance 宽度）
    fn draw_ui_text(
        &self,
        text: &str,
        start_x: f32,
        start_y: f32,
        font_size: f32,
        color: Color,
        glyphs: &mut Vec<GlyphDraw>,
    ) {
        let Some(primary) = self.font_id else {
            return;
        };
        let (ascent, _) = self.ui_line_metrics(font_size);
        let baseline_y = start_y + ascent;
        let variations = self.ui_font_variations(font_size);
        let (_, shape) = self.ui_text_shape(text, font_size);
        for (ch, font_id, dx) in shape {
            // 仅主字体（可变 SFNS）携带光学尺寸轴；回退 CJK 字体无 opsz 轴，避免
            // 非 freetype 构建或回退 face 收到无意义 axis vector。
            let glyph_variations = if font_id == primary { variations.clone() } else { None };
            glyphs.push(GlyphDraw {
                ch,
                font_glyph_index: None,
                x: start_x + dx,
                baseline_y,
                color,
                font_id,
                font_variations: glyph_variations,
                font_size,
                rotation: 0.0,
            });
        }
    }

    /// 测量 UI 文本总宽度
    fn measure_ui_text_width(&self, text: &str, font_size: f32) -> f32 {
        self.ui_text_shape(text, font_size).0
    }

    /// 按像素宽度截断 UI 文本
    fn truncate_ui_text(&self, text: &str, max_width: f32, font_size: f32) -> String {
        let Some(primary) = self.font_id else {
            return text.to_string();
        };
        let mut result = String::new();
        let mut width = 0.0;
        let ellipsis_advance = self.ui_text_advance(primary, '…', font_size);
        for ch in text.chars() {
            let advance = self.ui_text_advance(primary, ch, font_size);
            if width + advance + ellipsis_advance > max_width && !result.is_empty() {
                result.push('…');
                break;
            }
            result.push(ch);
            width += advance;
        }
        result
    }
}

#[cfg(test)]
mod ui_text_shape_cache_tests {
    use super::*;

    /// T28-P37 R2（TV2 返修）：shape 缓存命中路径输出与未命中一致（总宽 +
    /// 逐字符 (字符, 字体 ID, x 偏移)），draw/measure 两个消费方冷热一致，
    /// size 参与键隔离（同文本不同 size 不得互串）。
    #[test]
    fn ui_text_shape_cache_hits_match_misses_and_sizes_isolate_keys() {
        let app = BrowserApp::new(RenderMode::Cpu);
        let text = "打开菜单 Open 42";
        let size = 14.0;
        let cold = app.ui_text_shape(text, size);
        assert!(!cold.1.is_empty(), "有字体时必须产出 shape");
        assert!(!app.ui_text_shape_cache.borrow().is_empty(), "首跑应写入缓存");
        let warm = app.ui_text_shape(text, size);
        assert_eq!(cold, warm, "命中输出必须与未命中一致");

        let glyph_key = |glyphs: &[GlyphDraw]| -> Vec<(char, u32, u32, u32, u32)> {
            glyphs
                .iter()
                .map(|g| {
                    (
                        g.ch,
                        g.font_id,
                        g.x.to_bits(),
                        g.baseline_y.to_bits(),
                        g.font_size.to_bits(),
                    )
                })
                .collect()
        };
        let mut cold_glyphs = Vec::new();
        let mut warm_glyphs = Vec::new();
        app.draw_ui_text(text, 3.0, 5.0, size, Color::BLACK, &mut cold_glyphs);
        app.draw_ui_text(text, 3.0, 5.0, size, Color::BLACK, &mut warm_glyphs);
        assert_eq!(glyph_key(&cold_glyphs), glyph_key(&warm_glyphs), "draw 冷热一致");
        assert!(!cold_glyphs.is_empty());
        assert_eq!(
            app.ui_text_shape(text, size).0,
            app.measure_ui_text_width(text, size),
            "measure 与 shape 总宽同源"
        );

        let other_size = app.ui_text_shape(text, 20.0);
        assert_eq!(app.ui_text_shape(text, 20.0), other_size, "同 size 命中");
        assert_eq!(app.ui_text_shape(text, size), cold, "size 键隔离，旧键不变");
    }

    /// T28-P37 R2（TV2 返修）：字体 registry 变化必须清空 shape 缓存——旧字体
    /// ID 解析与 advance 全部失效（sync_page_fonts 清空点）；清空后重算可用。
    #[test]
    fn sync_page_fonts_invalidates_ui_text_shape_cache() {
        let mut app = BrowserApp::new(RenderMode::Cpu);
        let tab = app.shell.active_tab_id().unwrap();
        app.tabs.ensure_snapshot_for_test(tab);
        let _ = app.ui_text_shape("GitHub", 14.0);
        assert!(!app.ui_text_shape_cache.borrow().is_empty(), "前置：缓存已预热");
        let font = zero_protocol::IpcFontPayload {
            font_id: 421,
            face_index: 0,
            data: include_bytes!("../../../tests/wpt-runner/fonts/Ahem.ttf").to_vec(),
        };
        app.tabs.snapshot_mut(tab).unwrap().font_payloads = vec![font];
        assert!(app.sync_page_fonts());
        assert!(
            app.ui_text_shape_cache.borrow().is_empty(),
            "registry 换代必须清空 shape 缓存"
        );
        let refreshed = app.ui_text_shape("GitHub", 14.0);
        assert!(!refreshed.1.is_empty(), "清空后重算可用");
        assert_eq!(refreshed, app.ui_text_shape("GitHub", 14.0), "重算后命中一致");
    }

    /// macOS UI 字体：SFNS 可变字体按逻辑字号取 SF Pro Text 光学尺寸（opsz 轴
    /// 下限 17，13px chrome 不应落默认 Display 28），回退 CJK 字形不带 opsz。
    #[cfg(target_os = "macos")]
    #[test]
    fn ui_text_applies_sf_optical_size_and_keeps_fallback_separate() {
        let mut app = BrowserApp::new(RenderMode::Cpu);
        let Some((min, _, max)) = app.ui_opsz_axis else {
            return;
        };
        app.scale_factor = 2.0;
        let font_size = layout::CHROME_FONT_SIZE * app.scale_factor;
        let primary = app.font_id.expect("macOS primary font");
        let expected_opsz = layout::CHROME_FONT_SIZE.clamp(min, max);
        assert!(expected_opsz < 28.0, "13px UI text must not use Display opsz=28");

        let mut glyphs = Vec::new();
        app.draw_ui_text("ZeroBrowser 新建", 0.0, 0.0, font_size, Color::BLACK, &mut glyphs);
        let latin: Vec<_> = glyphs.iter().filter(|g| "ZeroBrowser".contains(g.ch)).collect();
        assert!(!latin.is_empty());
        for glyph in &latin {
            assert_eq!(glyph.font_id, primary, "Latin UI glyphs use SFNS primary");
            let variations = glyph.font_variations.as_deref().expect("SFNS opsz variation");
            assert_eq!(variations.len(), 1);
            assert_eq!(variations[0].tag, *b"opsz");
            assert!(
                (variations[0].value - expected_opsz).abs() < 0.01,
                "opsz={} expected={expected_opsz}",
                variations[0].value
            );
        }
        let cjk: Vec<_> = glyphs.iter().filter(|g| "新建".contains(g.ch)).collect();
        assert_eq!(cjk.len(), 2);
        for glyph in &cjk {
            assert_ne!(glyph.font_id, primary, "CJK falls back to a separate face");
            assert!(glyph.font_variations.is_none(), "fallback CJK face gets no opsz axis");
        }
        // SF Pro Text 端字距宽于 Display：13px 逻辑宽应接近系统 UI 字体（~77pt），
        // 而不是 Display 默认的 ~70pt。
        let logical_width = app.measure_ui_text_width("ZeroBrowser", font_size) / app.scale_factor;
        assert!(
            (75.0..82.0).contains(&logical_width),
            "13px SF text advance width should match system UI font, got {logical_width}"
        );
    }
}
