//! Paint 文本整形的受限接入与旧逐字符回退。

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;
use std::sync::Arc;
use unicode_bidi::{BidiClass, bidi_class};
use zero_css_parser::values::{DisplayValue, LengthValue};
use zero_dom::{Document, NodeId, NodeKind};
use zero_layout_engine::{InlineFormattingContext, LayoutBox, TextFragmentSource};
use zero_render_foundation::font::{OpenTypeFeature, ShapedGlyph, TextDirection};
use zero_render_foundation::primitive::{FontId, GlyphSource};
use zero_style_system::ComputedStyle;

pub(super) struct ResolvedTextNodeFonts {
    pub(super) primary: HashMap<NodeId, zero_render_foundation::primitive::FontId>,
    pub(super) shaping: HashMap<NodeId, Vec<u32>>,
    pub(super) italic: HashMap<NodeId, bool>,
}

pub(super) fn collect_atomic_inline_sizes(
    layout: &LayoutBox,
    styles: Option<&HashMap<NodeId, ComputedStyle>>,
) -> HashMap<NodeId, (f32, f32)> {
    fn visit(
        layout: &LayoutBox,
        styles: Option<&HashMap<NodeId, ComputedStyle>>,
        sizes: &mut HashMap<NodeId, (f32, f32)>,
    ) {
        if let Some(node_id) = layout.node_id
            && layout.width > 0.0
            && layout.height > 0.0
            && styles.and_then(|styles| styles.get(&node_id)).is_some_and(|style| {
                matches!(
                    style.display,
                    DisplayValue::InlineBlock
                        | DisplayValue::InlineFlex
                        | DisplayValue::InlineGrid
                        | DisplayValue::InlineTable
                )
            })
        {
            sizes.insert(node_id, (layout.width, layout.height));
        }
        for child in &layout.children {
            visit(child, styles, sizes);
        }
    }

    let mut sizes = HashMap::new();
    visit(layout, styles, &mut sizes);
    sizes
}

impl super::super::Painter {
    /// 根据 CSS family/weight/style/stretch 解析主 face。
    pub(crate) fn resolve_font_id(
        &self,
        font_family: &[String],
        font_weight: &zero_css_parser::values::FontWeightValue,
        font_style: &zero_css_parser::values::types::FontStyleValue,
        font_stretch: f32,
    ) -> (FontId, bool) {
        use zero_css_parser::values::FontWeightValue;
        use zero_css_parser::values::types::FontStyleValue;

        let want_bold = matches!(font_weight, FontWeightValue::Bold | FontWeightValue::Bolder)
            || matches!(font_weight, FontWeightValue::Absolute(weight) if *weight >= 600);
        let want_italic = matches!(font_style, FontStyleValue::Italic | FontStyleValue::Oblique(_));
        // OPTIMIZATION（2026-08-19）：结果 memoize（见 Painter::font_id_cache 注释）。
        // 键用「原始 family 列表 + bool×2 + stretch 位串」——完整保留解析输入，
        // 不做语义归并（避免与下方解析逻辑产生等价类偏差）。
        let oblique_angle = match font_style {
            FontStyleValue::Oblique(Some(deg)) => deg.to_bits(),
            _ => 0,
        };
        let cache_key = (
            font_family.to_vec(),
            want_bold as u8,
            want_italic as u8,
            (font_stretch.to_bits(), oblique_angle),
        );
        if let Some(hit) = self.font_id_cache.borrow().get(&cache_key) {
            return (FontId(hit.0), hit.1);
        }
        let resolved = self.resolve_font_id_uncached(font_family, want_bold, want_italic, font_stretch);
        self.font_id_cache
            .borrow_mut()
            .insert(cache_key, (resolved.0.0, resolved.1));
        resolved
    }

    /// `resolve_font_id` 的未缓存实现（原逻辑原样保留）。
    fn resolve_font_id_uncached(
        &self,
        font_family: &[String],
        want_bold: bool,
        want_italic: bool,
        font_stretch: f32,
    ) -> (FontId, bool) {
        // R4365：空 font-family（UA initial）→ serif（chromium initial = Times New
        // Roman → fontconfig Liberation Serif；layout 侧 resolve_font_ids_for_style
        // 同步改）。旧穿透臂直接跳 sans-serif（→Liberation Sans），与 R1259 把
        // Liberation Serif 装为 FontId(0) 的 initial-font 意图相悖（R4364 定量：
        // oracle 页首税中位 0.66%/页）。
        if font_family.is_empty()
            && let Some(resolved) = zero_render_foundation::font::resolve_font_face(
                &self.font_resolver_lower,
                "serif",
                want_bold,
                want_italic,
                font_stretch,
            )
        {
            return (FontId(resolved.0), resolved.1);
        }
        // serif face 缺失时继续走下方 sans-serif 臂（浏览器 platform 集可能无 serif）。
        for family in font_family {
            let is_quoted = family.starts_with('"') || family.starts_with('\'');
            let name = family.trim_matches('"').trim_matches('\'');
            // https://drafts.csswg.org/css-fonts-4/#family-name-value
            if is_quoted && zero_render_foundation::font::is_generic_family_keyword(name) {
                // R3249-F：quoted generic 名不落 generic 映射（quoted-generic-ignored
                // reftest）。css-fonts-4 #descdef-font-family 允许 quoted 创建与
                // keyword 同名字体——alias 以带引号键注册（webview load_page_font_faces
                // 与 generic 映射基础键隔离），判据键 `{quoted}:face=0` 存在时按
                // 带引号名查表命中 alias face；缺失（无注册/face 键开关关）维持
                // skip 落后续 family。
                // https://drafts.csswg.org/css-fonts-4/#descdef-font-family
                let alias_key = format!("\"{name}\":face=0");
                if !self.font_resolver_lower.contains_key(&alias_key) {
                    continue;
                }
                let quoted_name = format!("\"{name}\"");
                if let Some((id, resolved_italic)) = zero_render_foundation::font::resolve_font_face(
                    &self.font_resolver_lower,
                    &quoted_name.to_ascii_lowercase(),
                    want_bold,
                    want_italic,
                    font_stretch,
                ) {
                    return (FontId(id), resolved_italic);
                }
                continue;
            }
            if let Some((id, resolved_italic)) = zero_render_foundation::font::resolve_font_face(
                &self.font_resolver_lower,
                &name.to_ascii_lowercase(),
                want_bold,
                want_italic,
                font_stretch,
            ) {
                return (FontId(id), resolved_italic);
            }
        }
        if let Some((id, resolved_italic)) = zero_render_foundation::font::resolve_font_face(
            &self.font_resolver_lower,
            "sans-serif",
            want_bold,
            want_italic,
            font_stretch,
        ) {
            return (FontId(id), resolved_italic);
        }
        (FontId(0), false)
    }

    pub(crate) fn resolve_style_font_id(&self, font_family: &[String], style: &ComputedStyle) -> (FontId, bool) {
        self.resolve_font_id(font_family, &style.font_weight, &style.font_style, style.font_stretch)
    }

    /// 按 CSS `font-family` 顺序解析可用 face ID，供 shaping fallback 使用。
    ///
    /// OPTIMIZATION（2026-10-27）：结果 memoize——同页样式大量重复（同 font-family/
    /// weight/style），paint 每文本片段经 `fragment_shaping_font_ids` 调用一次；不可解析
    /// family 走 `available_widths` 全表扫描（face_match.rs，每键 lowercase 分配），
    /// cnblogs styled 帧 2913 次调用 ≈38ms/帧（T17 emit 分解探针实测）。解析是纯函数
    ///（family 列表 × weight × style × stretch → face ID 序），同键必得同序；镜像
    /// `font_id_cache`（单 face 版，2026-08-19）的键与失效模型（painter 每帧新建，
    /// 帧内字体注册表不变）。返回克隆：调用方会对返回值 retain/insert/truncate。
    /// RefCell：热循环常处于 `&mut self.primitives` 借用区，缓存须经 &self 访问。
    pub(crate) fn resolve_font_ids(
        &self,
        font_family: &[String],
        font_weight: &zero_css_parser::values::FontWeightValue,
        font_style: &zero_css_parser::values::types::FontStyleValue,
        font_stretch: f32,
    ) -> Vec<u32> {
        use zero_css_parser::values::FontWeightValue;
        use zero_css_parser::values::types::FontStyleValue;
        let want_bold = matches!(font_weight, FontWeightValue::Bold | FontWeightValue::Bolder)
            || matches!(font_weight, FontWeightValue::Absolute(weight) if *weight >= 600);
        let want_italic = matches!(font_style, FontStyleValue::Italic | FontStyleValue::Oblique(_));
        let oblique_angle = match font_style {
            FontStyleValue::Oblique(Some(deg)) => deg.to_bits(),
            _ => 0,
        };
        let cache_key = (
            font_family.to_vec(),
            want_bold as u8,
            want_italic as u8,
            (font_stretch.to_bits(), oblique_angle),
        );
        if let Some(hit) = self.font_ids_cache.borrow().get(&cache_key) {
            return hit.clone();
        }
        let resolved = zero_layout_engine::font_resolution::resolve_font_ids_for_style(
            &self.font_resolver,
            font_family,
            font_weight,
            font_style,
            font_stretch,
        );
        self.font_ids_cache.borrow_mut().insert(cache_key, resolved.clone());
        resolved
    }

    pub(crate) fn resolve_style_font_ids(&self, font_family: &[String], style: &ComputedStyle) -> Vec<u32> {
        self.resolve_font_ids(font_family, &style.font_weight, &style.font_style, style.font_stretch)
    }

    pub(super) fn resolve_text_node_fonts(
        &self,
        box_node: &zero_layout_engine::LayoutBox,
        style: &ComputedStyle,
        doc: Option<&Document>,
        styles: Option<&HashMap<NodeId, ComputedStyle>>,
    ) -> ResolvedTextNodeFonts {
        let mut primary = HashMap::with_capacity(box_node.text_node_font_families.len());
        let mut shaping = HashMap::with_capacity(box_node.text_node_font_families.len());
        let mut italic = HashMap::with_capacity(box_node.text_node_font_families.len());
        for (&node_id, families) in &box_node.text_node_font_families {
            // owner 元素自身已声明 face（如 `<b>`/`<strong>` 的 bold）时按 owner
            // computed style 解析字体，而非一律套容器 style——否则 paint Path B
            // IFC 用 regular face 宽度排 bold 文本，后续 inline 起点左偏。
            // <https://drafts.csswg.org/css-fonts-4/#font-matching-algorithm>
            let owner_id = if styles.is_some_and(|m| m.contains_key(&node_id))
                || doc.is_some_and(|d| d.get(node_id).is_some_and(|n| matches!(n.kind, NodeKind::Element(_))))
            {
                Some(node_id)
            } else {
                doc.and_then(|d| d.parent_node(node_id))
            };
            let owner_style = styles
                .and_then(|m| owner_id.and_then(|oid| m.get(&oid)))
                .unwrap_or(style);
            let (font_id, resolved_italic) = self.resolve_style_font_id(families, owner_style);
            primary.insert(node_id, font_id);
            shaping.insert(node_id, self.resolve_style_font_ids(families, owner_style));
            italic.insert(node_id, resolved_italic);
        }
        // T2 丢字形修复（2026-10-13）：非 stored 盒（paint Path B 重跑 IFC）的直系文本
        // 节点不在 text_node_font_families（该 map 由 layout stored 路径
        // store_font_sizes_from_ifc 填充）→ run 字体解析落 initial_font_id()（R4365
        // serif 优先），与 layout 按盒 style 解析的 face 分歧（Liberation Serif vs Sans
        // advance 差 ~8%）：片段宽 serif、字形推进 sans，词间空格被墨宽吞掉
        //（welcome tagline "cross-platformbrowserbuilt" 实证）。R4558 直系文本 font-size
        // 播种同型缺口——以盒自身 style.font_family（weight-aware，空 family 语义
        // R4365 serif 优先）为缺失的直系文本节点补齐三张解析表；不覆盖已有键。
        if let (Some(doc), Some(box_id)) = (doc, box_node.node_id) {
            for child in doc.child_nodes(box_id) {
                let is_text = doc
                    .get(child)
                    .is_some_and(|node| matches!(&node.kind, NodeKind::Text(_)));
                if is_text && !primary.contains_key(&child) {
                    let (font_id, resolved_italic) = self.resolve_style_font_id(&style.font_family, style);
                    primary.insert(child, font_id);
                    shaping.insert(child, self.resolve_style_font_ids(&style.font_family, style));
                    italic.insert(child, resolved_italic);
                }
            }
            // Path B 的 **element 分支**（collect_items flatten run）按 owner 元素 id 查
            // font ids（shaping_font_id_for_style(Some(elem_id))）——文本节点键须补挂
            // owner 元素键（R3778 ws_overrides / R4374 glyph_verticals 双键同型）；
            // 否则元素 run 落 initial_font_id()（serif）与 layout 分歧。
            let owner_links: Vec<(NodeId, NodeId)> = primary
                .keys()
                .filter_map(|&text_node| {
                    let owner = doc.parent_node(text_node)?;
                    let is_element = doc
                        .get(owner)
                        .is_some_and(|node| matches!(&node.kind, NodeKind::Element(_)));
                    (is_element && !primary.contains_key(&owner)).then_some((text_node, owner))
                })
                .collect();
            for (text_node, owner) in owner_links {
                if let Some(&font_id) = primary.get(&text_node) {
                    primary.insert(owner, font_id);
                }
                if let Some(font_ids) = shaping.get(&text_node) {
                    shaping.insert(owner, std::clone::Clone::clone(font_ids));
                }
                if let Some(&resolved_italic) = italic.get(&text_node) {
                    italic.insert(owner, resolved_italic);
                }
            }
        }
        ResolvedTextNodeFonts {
            primary,
            shaping,
            italic,
        }
    }

    pub(super) fn fragment_shaping_font_ids(
        &self,
        owner_style: Option<&ComputedStyle>,
        stored_font_ids: Option<&[u32]>,
        fragment_font_id: zero_render_foundation::primitive::FontId,
    ) -> Vec<u32> {
        let mut font_ids = owner_style.map_or_else(
            || stored_font_ids.map_or_else(|| vec![fragment_font_id.0], <[u32]>::to_vec),
            |owner| self.resolve_style_font_ids(&owner.font_family, owner),
        );
        if font_ids.first() != Some(&fragment_font_id.0) {
            font_ids.retain(|font_id| *font_id != fragment_font_id.0);
            font_ids.insert(0, fragment_font_id.0);
        }
        // R3243-F 曾默认开（`!= "0"`）：fallback 多 face shaping 每帧全量重排
        // （perf-gate morning paint 回归）；改回显式 opt-in（R3243-F 之前语义）。
        if !preserve_font_fallback_faces(&font_ids, &self.generic_font_ids) {
            font_ids.truncate(1);
        }
        font_ids
    }
}

fn preserve_font_fallback_faces(font_ids: &[u32], generic_font_ids: &HashSet<u32>) -> bool {
    // https://drafts.csswg.org/css-fonts-4/#font-matching-algorithm
    // OPTIMIZATION: keep R3243's single-face path for generic/system text, but
    // preserve explicit author faces so missing glyphs can continue down the
    // declared family list without reopening the CJK product perf regression.
    preserve_font_fallback_faces_with_policy(
        shaped_fallback_enabled(),
        author_font_fallback_enabled(),
        font_ids.len() > 1 && font_ids.iter().all(|font_id| !generic_font_ids.contains(font_id)),
    )
}

fn preserve_font_fallback_faces_with_policy(
    global_fallback: bool,
    author_fallback: bool,
    all_faces_are_author_faces: bool,
) -> bool {
    global_fallback || author_fallback && all_faces_are_author_faces
}

pub(super) fn fragment_font_size_adjustment(
    owner_style: Option<&ComputedStyle>,
    stored: Option<&zero_style_system::FontSizeAdjustValue>,
    fallback: &zero_style_system::FontSizeAdjustValue,
    author_face: bool,
) -> zero_render_foundation::font::FontSizeAdjustment {
    let adjustment = crate::text_metrics::font_size_adjustment(
        owner_style
            .map(|style| &style.font_size_adjust)
            .or(stored)
            .unwrap_or(fallback),
    );
    if preserve_font_fallback_faces_with_policy(shaped_fallback_enabled(), author_font_fallback_enabled(), author_face)
    {
        adjustment
    } else {
        zero_render_foundation::font::FontSizeAdjustment::None
    }
}

pub(super) fn font_size_adjustment_active(adjustment: zero_render_foundation::font::FontSizeAdjustment) -> bool {
    !matches!(adjustment, zero_render_foundation::font::FontSizeAdjustment::None)
}

fn shaped_text_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_SHAPED_TEXT").as_deref() != Ok("0"))
}

fn indexed_glyph_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_SHAPED_GLYPH_INDEX").as_deref() != Ok("0"))
}

fn shaped_positioning_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_SHAPED_POSITIONING").as_deref() == Ok("1"))
}

fn shaped_advance_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| shaped_positioning_enabled() || std::env::var("ZW_SHAPED_ADVANCE").as_deref() != Ok("0"))
}

fn shaped_offsets_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| shaped_positioning_enabled() || std::env::var("ZW_SHAPED_OFFSETS").as_deref() != Ok("0"))
}

fn shaped_complex_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_SHAPED_COMPLEX").as_deref() != Ok("0"))
}

fn shaped_rtl_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_SHAPED_RTL").as_deref() != Ok("0"))
}

pub(super) fn shaped_uba_rtl_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_SHAPED_UBA_RTL").as_deref() != Ok("0"))
}

fn shaped_advance_trace_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_SHAPED_ADVANCE_TRACE").as_deref() == Ok("1"))
}

fn shaped_generic_paint_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_SHAPED_GENERIC_PAINT").as_deref() != Ok("0"))
}

fn shaped_fallback_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    crate::text_metrics::paint_env_value(crate::text_metrics::paint_env_snapshot_enabled(), &ENABLED, || {
        std::env::var("ZW_SHAPED_FALLBACK").as_deref() == Ok("1")
    })
}

fn author_font_fallback_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    crate::text_metrics::paint_env_value(crate::text_metrics::paint_env_snapshot_enabled(), &ENABLED, || {
        std::env::var("ZW_AUTHOR_FONT_FALLBACK").as_deref() != Ok("0")
    })
}

fn shaped_layout_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    crate::text_metrics::paint_env_value(crate::text_metrics::paint_env_snapshot_enabled(), &ENABLED, || {
        std::env::var("ZW_SHAPED_LAYOUT").as_deref() == Ok("1")
    })
}

fn author_shaped_layout_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    crate::text_metrics::paint_env_value(crate::text_metrics::paint_env_snapshot_enabled(), &ENABLED, || {
        std::env::var("ZW_AUTHOR_SHAPED_LAYOUT").as_deref() != Ok("0")
    })
}

fn adjusted_generic_advance_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    crate::text_metrics::paint_env_value(crate::text_metrics::paint_env_snapshot_enabled(), &ENABLED, || {
        std::env::var("ZW_SHAPED_ADJUSTED_GENERIC_ADVANCE").as_deref() != Ok("0")
    })
}

fn shaped_advance_policy(generic_font: bool, size_adjusted: bool, adjusted_generic_enabled: bool) -> bool {
    !generic_font || size_adjusted && adjusted_generic_enabled
}

pub(super) fn fragment_shaped_advance_eligible(
    generic_font: bool,
    size_adjust: zero_render_foundation::font::FontSizeAdjustment,
) -> bool {
    shaped_advance_policy(
        generic_font,
        font_size_adjustment_active(size_adjust),
        adjusted_generic_advance_enabled(),
    )
}

pub(super) fn configure_paint_ifc_advance<S: BuildHasher>(
    mut context: InlineFormattingContext,
    doc: &Document,
    styles: Option<&HashMap<NodeId, ComputedStyle>>,
    text_node_font_ids: &HashMap<NodeId, FontId>,
    text_node_shaping_font_ids: &HashMap<NodeId, Vec<u32>>,
    text_node_font_size_adjust: &HashMap<NodeId, zero_style_system::FontSizeAdjustValue, S>,
    generic_font_ids: &HashSet<u32>,
) -> InlineFormattingContext {
    let shaped_layout = shaped_layout_enabled();
    let author_shaped_layout = author_shaped_layout_enabled();
    // T2：run 字体解析映射（不过滤 generic）——须在 shaping 早退之前挂载：
    // ZW_SHAPED_TEXT=0 / 双门关时 run 字体身份仍须与 layout 同源（见 IFC 字段文档）。
    context = context.with_run_font_id_overrides(std::rc::Rc::new(text_node_shaping_font_ids.clone()));
    if std::env::var("ZW_SHAPED_TEXT").as_deref() == Ok("0") || !shaped_layout && !author_shaped_layout {
        return context;
    }
    // Keep generic/system text on the established estimate path; only explicit
    // author faces need layout and paint to share their resolved face advances.
    let author_only = author_shaped_layout && !shaped_layout;
    let mut primary_ids: HashMap<NodeId, u32> = text_node_font_ids
        .iter()
        .filter_map(|(&text_node, &font_id)| {
            let parent_id = doc.parent_node(text_node)?;
            let owner = styles?.get(&parent_id)?;
            const GENERIC_FAMILIES: [&str; 6] = ["sans-serif", "serif", "monospace", "cursive", "fantasy", "system-ui"];
            let no_spacing = matches!(owner.letter_spacing, LengthValue::Px(v) if v == 0.0)
                && matches!(owner.word_spacing, LengthValue::Px(v) if v == 0.0)
                && !matches!(owner.letter_spacing, LengthValue::Percentage(p) if p != 0.0)
                && !matches!(owner.word_spacing, LengthValue::Percentage(p) if p != 0.0);
            let declared_generic = owner.font_family.iter().any(|family| {
                GENERIC_FAMILIES
                    .iter()
                    .any(|generic| family.eq_ignore_ascii_case(generic))
            });
            let eligible = matches!(owner.direction, zero_style_system::DirectionValue::Ltr)
                && matches!(owner.writing_mode, zero_style_system::WritingModeValue::HorizontalTb)
                && no_spacing
                && declared_generic
                && generic_font_ids.contains(&font_id.0)
                && !owner
                    .font_family
                    .iter()
                    .any(|family| family.trim_matches('"').eq_ignore_ascii_case("Ahem"))
                && !doc.get(parent_id).is_some_and(
                    |node| matches!(&node.kind, NodeKind::Element(element) if element.local_name() == "ruby"),
                );
            eligible.then_some((parent_id, font_id.0))
        })
        .collect();
    for (&node_id, size_adjust) in text_node_font_size_adjust {
        if matches!(size_adjust, zero_style_system::FontSizeAdjustValue::None) {
            continue;
        }
        let Some(&font_id) = text_node_font_ids.get(&node_id) else {
            continue;
        };
        let owner_id = if doc
            .get(node_id)
            .is_some_and(|node| matches!(node.kind, NodeKind::Element(_)))
        {
            node_id
        } else if let Some(parent_id) = doc.parent_node(node_id) {
            parent_id
        } else {
            continue;
        };
        primary_ids.entry(owner_id).or_insert(font_id.0);
    }
    if author_only {
        primary_ids.clear();
    }
    let mut shaping_ids = if !shaped_fallback_enabled() {
        text_node_shaping_font_ids.clone()
    } else {
        HashMap::new()
    };
    if author_only {
        shaping_ids.retain(|_, font_ids| {
            !font_ids.is_empty() && font_ids.iter().all(|font_id| !generic_font_ids.contains(font_id))
        });
    }
    let mut size_adjust: HashMap<NodeId, zero_style_system::FontSizeAdjustValue> = if !shaped_fallback_enabled() {
        text_node_font_size_adjust
            .iter()
            .map(|(&node_id, value)| (node_id, value.clone()))
            .collect()
    } else {
        HashMap::new()
    };
    if author_only {
        size_adjust.retain(|node_id, _| shaping_ids.contains_key(node_id));
    }
    context
        .with_font_id_overrides(std::rc::Rc::new(primary_ids))
        .with_font_ids_overrides(std::rc::Rc::new(shaping_ids))
        .with_font_size_adjust_overrides(std::rc::Rc::new(size_adjust))
        .with_advance_source(std::rc::Rc::new(crate::text_metrics::ShapedAdvanceSource::new(
            generic_font_ids.clone(),
        )))
}

/// 同一 shaping 输入的三种 advance，用于与 fragment/paint 宽度对账。
pub(super) struct FragmentAdvanceTrace {
    pub(super) layout_estimate: f32,
    pub(super) unshaped: f32,
    pub(super) shaped: f32,
    pub(super) resolved_font_ids: Vec<u32>,
    pub(super) resolved_font_sizes: Vec<f32>,
    pub(super) size_adjust: zero_render_foundation::font::FontSizeAdjustment,
}

pub(super) struct FragmentPaintWidths {
    pub(super) fragment: f32,
    pub(super) legacy: f32,
    pub(super) consumed: f32,
    /// T2 丢字形排查（2026-10-13）：片段布局起点 x——相邻片段间隙 =
    /// x(N+1) − x(N) − fragment(N)，用于区分布局丢空格与 paint 超出。
    pub(super) fragment_x: f32,
}

impl FragmentAdvanceTrace {
    pub(super) fn emit(self, path: &'static str, font_id: u32, font_size: f32, text: &str, paint: FragmentPaintWidths) {
        tracing::info!(
            target: "zero_engine::shaped_advance",
            path,
            font_id,
            font_size,
            text = ?text,
            layout_estimate = self.layout_estimate,
            unshaped = self.unshaped,
            shaped = self.shaped,
            resolved_font_ids = ?self.resolved_font_ids,
            resolved_font_sizes = ?self.resolved_font_sizes,
            size_adjust = ?self.size_adjust,
            fragment_width = paint.fragment,
            fragment_x = paint.fragment_x,
            legacy_paint = paint.legacy,
            paint_consumed = paint.consumed,
            "ZW_SHAPED_ADVANCE_TRACE"
        );
    }
}

/// Paint 循环消费的单个字形。
pub(super) struct FragmentGlyph {
    pub(super) code_point: char,
    pub(super) font_id: Option<zero_render_foundation::primitive::FontId>,
    pub(super) font_size: Option<f32>,
    pub(super) font_glyph_index: Option<u16>,
    pub(super) source: Option<GlyphSource>,
    pub(super) x_offset: f32,
    pub(super) y_offset: f32,
    pub(super) advance_x: Option<f32>,
}

/// 整形结果或零分配的旧逐字符迭代器。
pub(super) enum FragmentGlyphs<'a> {
    Shaped {
        glyphs: std::vec::IntoIter<ShapedGlyph>,
        sources: std::vec::IntoIter<Option<GlyphSource>>,
        indexed: bool,
        advanced: bool,
        offset: bool,
    },
    Legacy(std::str::Chars<'a>),
}

/// 可安全交给单方向 shaper 的逻辑文本片段。
pub(super) struct LogicalFragmentSource<'a> {
    text: &'a str,
    source_text: Arc<str>,
    source_start: u32,
}

pub(super) fn fragment_shape_direction(
    source: Option<&TextFragmentSource>,
    style_direction: TextDirection,
    uba_rtl_enabled: bool,
    text: &str,
) -> TextDirection {
    // https://www.w3.org/TR/css-writing-modes-3/#bidi-algo
    if uba_rtl_enabled && source.and_then(TextFragmentSource::uniform_resolved_rtl) == Some(true) {
        return TextDirection::RightToLeft;
    }
    // UBA 偶 level LTR 呈现臂：RTL 基方向下纯强 L/EN/AN 内容经 X 系列＋N1/N2 解析为
    // 纯偶 level（无 R/AL 参与即无奇 level 段），呈现序 = 逻辑序——按 CSS direction
    // 兜底走 RTL shaping 会整串反转字形。布局层已按 R3837 identity 存逻辑序（chromium
    // 探针 floats-placement-vertical-001a p3/dir=rtl「HelloKitty」单元 LTR 呈现右对齐
    // 实证），本臂只修 shaping 兜底残留反转面。含 R/AL、bidi 控制码或纯中性片段不适用
    //（中性随段基 level 1，镜像/方向语义维持 legacy 兜底）；`ZW_SHAPED_UBA_RTL=0`
    // 与上方 Some(true) 臂同开关整体回退。
    // https://unicode.org/reports/tr9/#L2
    if uba_rtl_enabled && style_direction == TextDirection::RightToLeft && single_ltr_script(text) {
        return TextDirection::LeftToRight;
    }
    style_direction
}

/// 纯 LTR 呈现内容判定：≥1 强 L/EN/AN 字符且无 R/AL 与 bidi 控制码——RTL 段基下
/// 经 UBA 解析为纯偶 level（LTR 呈现序）。与 `single_rtl_script` 互斥（两者皆
/// false = 混合/中性/控制码域，维持 style 兜底）。
fn single_ltr_script(text: &str) -> bool {
    let mut has_ltr = false;
    for ch in text.chars() {
        match bidi_class(ch) {
            BidiClass::L | BidiClass::EN | BidiClass::AN => has_ltr = true,
            BidiClass::R | BidiClass::AL => return false,
            BidiClass::LRE
            | BidiClass::RLE
            | BidiClass::LRO
            | BidiClass::RLO
            | BidiClass::LRI
            | BidiClass::RLI
            | BidiClass::FSI
            | BidiClass::PDI
            | BidiClass::PDF => return false,
            _ => {}
        }
    }
    has_ltr
}

/// 从布局片段恢复 RTL logical shaping 输入。
pub(super) fn logical_fragment_source(
    source: Option<&TextFragmentSource>,
    direction: TextDirection,
    text_transform_none: bool,
) -> Option<LogicalFragmentSource<'_>> {
    if direction != TextDirection::RightToLeft || !text_transform_none {
        return None;
    }
    let source = source?;
    let range = source.logical_range()?;
    let text = source.text.get(range.clone())?;
    if !single_rtl_script(text) {
        return None;
    }
    Some(LogicalFragmentSource {
        text,
        source_text: source.text.clone(),
        source_start: u32::try_from(range.start).ok()?,
    })
}

fn single_rtl_script(text: &str) -> bool {
    let mut has_rtl = false;
    for ch in text.chars() {
        match bidi_class(ch) {
            BidiClass::R | BidiClass::AL => has_rtl = true,
            BidiClass::L
            | BidiClass::EN
            | BidiClass::AN
            | BidiClass::LRE
            | BidiClass::RLE
            | BidiClass::LRO
            | BidiClass::RLO
            | BidiClass::LRI
            | BidiClass::RLI
            | BidiClass::FSI
            | BidiClass::PDI
            | BidiClass::PDF => return false,
            _ => {}
        }
    }
    has_rtl
}

fn set_feature(features: &mut Vec<OpenTypeFeature>, tag: [u8; 4], value: u32) {
    if let Some(feature) = features.iter_mut().find(|feature| feature.tag == tag) {
        feature.value = value;
    } else {
        features.push(OpenTypeFeature::new(tag, value));
    }
}

/// 按 CSS Fonts feature precedence 生成元素级 caller overrides。
///
/// Face defaults 由 FontLoader 在更低优先级合并；此处顺序为
/// font-variant → letter-spacing → font-feature-settings。
/// https://drafts.csswg.org/css-fonts-4/#feature-precedence
pub(super) fn style_open_type_features(style: &zero_style_system::ComputedStyle) -> Vec<OpenTypeFeature> {
    let mut features = Vec::new();
    // https://drafts.csswg.org/css-fonts-4/#font-kerning-prop
    use zero_style_system::FontKerningValue;
    match style.font_kerning {
        FontKerningValue::Auto => {}
        FontKerningValue::Normal => {
            let tag = if style.writing_mode.is_vertical_block_flow() {
                *b"vkrn"
            } else {
                *b"kern"
            };
            set_feature(&mut features, tag, 1);
        }
        FontKerningValue::None => {
            set_feature(&mut features, *b"kern", 0);
            set_feature(&mut features, *b"vkrn", 0);
        }
    }

    let ligatures = style.font_variant_ligatures;
    if let Some(enabled) = ligatures.common {
        set_feature(&mut features, *b"liga", enabled as u32);
        set_feature(&mut features, *b"clig", enabled as u32);
    }
    if let Some(enabled) = ligatures.discretionary {
        set_feature(&mut features, *b"dlig", enabled as u32);
    }
    if let Some(enabled) = ligatures.historical {
        set_feature(&mut features, *b"hlig", enabled as u32);
    }
    if let Some(enabled) = ligatures.contextual {
        set_feature(&mut features, *b"calt", enabled as u32);
    }

    // https://drafts.csswg.org/css-fonts-4/#feature-precedence
    // Only non-zero letter-spacing suppresses ligatures; explicit `0em` does not.
    // R4228：percentage 0% 同 0px（非零百分比按非零间距处理）。
    let has_nonzero_spacing = match style.letter_spacing {
        zero_style_system::LengthValue::Px(v) => v.abs() > f64::EPSILON,
        zero_style_system::LengthValue::Percentage(p) => p != 0.0,
        _ => !style.letter_spacing_normal,
    };
    if has_nonzero_spacing {
        set_feature(&mut features, *b"liga", 0);
        set_feature(&mut features, *b"clig", 0);
    }

    // https://drafts.csswg.org/css-fonts-4/#font-variant-numeric-prop
    use zero_style_system::FontVariantNumericValue;
    match &style.font_variant_numeric {
        FontVariantNumericValue::Normal => {}
        FontVariantNumericValue::Ordinal => set_feature(&mut features, *b"ordn", 1),
        FontVariantNumericValue::SlashedZero => set_feature(&mut features, *b"zero", 1),
        FontVariantNumericValue::LiningNums => set_feature(&mut features, *b"lnum", 1),
        FontVariantNumericValue::OldstyleNums => set_feature(&mut features, *b"onum", 1),
        FontVariantNumericValue::ProportionalNums => set_feature(&mut features, *b"pnum", 1),
        FontVariantNumericValue::TabularNums => set_feature(&mut features, *b"tnum", 1),
        FontVariantNumericValue::DiagonalFractions => set_feature(&mut features, *b"frac", 1),
        FontVariantNumericValue::StackedFractions => set_feature(&mut features, *b"afrc", 1),
    }

    // https://drafts.csswg.org/css-fonts-4/#font-variant-caps-prop
    use zero_style_system::FontVariantCapsValue;
    match style.font_variant_caps {
        FontVariantCapsValue::Normal => {}
        FontVariantCapsValue::SmallCaps => set_feature(&mut features, *b"smcp", 1),
        FontVariantCapsValue::AllSmallCaps => {
            set_feature(&mut features, *b"smcp", 1);
            set_feature(&mut features, *b"c2sc", 1);
        }
        FontVariantCapsValue::PetiteCaps => set_feature(&mut features, *b"pcap", 1),
        FontVariantCapsValue::AllPetiteCaps => {
            set_feature(&mut features, *b"pcap", 1);
            set_feature(&mut features, *b"c2pc", 1);
        }
        FontVariantCapsValue::Unicase => set_feature(&mut features, *b"unic", 1),
        FontVariantCapsValue::TitlingCaps => set_feature(&mut features, *b"titl", 1),
    }

    // https://drafts.csswg.org/css-fonts-4/#font-variant-east-asian-prop
    use zero_style_system::FontVariantEastAsianValue;
    match style.font_variant_east_asian {
        FontVariantEastAsianValue::Normal => {}
        FontVariantEastAsianValue::Jis78 => set_feature(&mut features, *b"jp78", 1),
        FontVariantEastAsianValue::Jis83 => set_feature(&mut features, *b"jp83", 1),
        FontVariantEastAsianValue::Jis90 => set_feature(&mut features, *b"jp90", 1),
        FontVariantEastAsianValue::Jis04 => set_feature(&mut features, *b"jp04", 1),
        FontVariantEastAsianValue::Simplified => set_feature(&mut features, *b"smpl", 1),
        FontVariantEastAsianValue::Traditional => set_feature(&mut features, *b"trad", 1),
        FontVariantEastAsianValue::FullWidth => set_feature(&mut features, *b"fwid", 1),
        FontVariantEastAsianValue::ProportionalWidth => set_feature(&mut features, *b"pwid", 1),
        FontVariantEastAsianValue::Ruby => set_feature(&mut features, *b"ruby", 1),
    }

    // https://drafts.csswg.org/css-fonts-4/#font-variant-position-prop
    use zero_style_system::FontVariantPositionValue;
    match style.font_variant_position {
        FontVariantPositionValue::Normal => {}
        FontVariantPositionValue::Sub => set_feature(&mut features, *b"subs", 1),
        FontVariantPositionValue::Super => set_feature(&mut features, *b"sups", 1),
    }

    // https://drafts.csswg.org/css-fonts-4/#font-variant-alternates-prop
    for setting in &style.font_variant_alternates_features {
        set_feature(&mut features, setting.tag, setting.value);
    }

    if let zero_style_system::FontFeatureSettingsValue::Features(settings) = &style.font_feature_settings {
        for setting in settings {
            set_feature(&mut features, setting.tag, setting.value);
        }
    }
    features
}

impl Iterator for FragmentGlyphs<'_> {
    type Item = FragmentGlyph;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Shaped {
                glyphs,
                sources,
                indexed,
                advanced,
                offset,
            } => {
                let glyph = glyphs.next()?;
                Some(FragmentGlyph {
                    code_point: glyph.code_point,
                    font_id: Some(glyph.font_id),
                    font_size: Some(glyph.font_size),
                    font_glyph_index: (*indexed).then(|| u16::try_from(glyph.glyph_id).ok()).flatten(),
                    source: sources.next().flatten(),
                    x_offset: if *offset { glyph.x_offset } else { 0.0 },
                    y_offset: if *offset { glyph.y_offset } else { 0.0 },
                    advance_x: (*advanced).then_some(glyph.advance_x),
                })
            }
            Self::Legacy(chars) => Some(FragmentGlyph {
                code_point: chars.next()?,
                font_id: None,
                font_size: None,
                font_glyph_index: None,
                source: None,
                x_offset: 0.0,
                y_offset: 0.0,
                advance_x: None,
            }),
        }
    }
}

/// 返回受限 shaping 结果；未启用、不满足边界或 cluster 非一一映射时回退旧路径。
///
/// https://www.w3.org/TR/css-text-3/#text-shaping
pub(super) fn fragment_glyphs<'a>(
    font_ids: &[u32],
    text: &'a str,
    font_size: f32,
    eligible: bool,
    direction: TextDirection,
    advance_eligible: bool,
    logical_source: Option<LogicalFragmentSource<'a>>,
    features: &[OpenTypeFeature],
    variations: &[zero_render_foundation::font::OpenTypeVariation],
    size_adjust: zero_render_foundation::font::FontSizeAdjustment,
) -> FragmentGlyphs<'a> {
    if font_ids.is_empty() {
        return FragmentGlyphs::Legacy(text.chars());
    }
    let complex_enabled = complex_run_enabled(
        direction,
        logical_source.is_some(),
        shaped_complex_enabled(),
        shaped_rtl_enabled(),
    );
    let shape_direction = effective_shape_direction(direction, complex_enabled);
    let logical_source = logical_source.filter(|_| complex_enabled && direction == TextDirection::RightToLeft);
    let shaping_text = logical_source.as_ref().map_or(text, |source| source.text);
    if eligible
        && shaped_text_enabled()
        && (direction != TextDirection::RightToLeft || complex_enabled)
        && let Some(mut glyphs) = crate::shape_text_for_paint(
            font_ids,
            shaping_text,
            font_size,
            shape_direction,
            features,
            variations,
            size_adjust,
        )
    {
        let Some(complex_mapping) = mapping_mode(shaping_text, &glyphs, complex_enabled) else {
            return FragmentGlyphs::Legacy(text.chars());
        };
        let simple_mapping = !complex_mapping;
        let indexed = indexed_glyph_enabled();
        if complex_mapping && !indexed {
            return FragmentGlyphs::Legacy(text.chars());
        }
        let offsets_enabled = shaped_offsets_enabled();
        if simple_mapping
            && crate::text_metrics::source_mapping_requires_offsets(shaping_text, &glyphs)
            && !offsets_enabled
        {
            return FragmentGlyphs::Legacy(text.chars());
        }
        let sources = if let Some(source) = logical_source {
            glyph_sources_in_run(
                shaping_text,
                &glyphs,
                complex_mapping,
                source.source_text,
                source.source_start,
            )
        } else {
            glyph_sources(shaping_text, &glyphs, complex_mapping)
        };
        let Some(sources) = sources else {
            return FragmentGlyphs::Legacy(text.chars());
        };
        let adjusted_glyph_size = crate::text_metrics::glyph_sizes_adjusted(font_size, &glyphs);
        let advance_eligible = advance_eligible || adjusted_glyph_size;
        let generic_contextual = simple_mapping && !advance_eligible && shaped_generic_paint_enabled();
        if generic_contextual {
            for glyph in &mut glyphs {
                // ZRG-2026-08-15：paint_base 按字形实际字体测量（glyph.font_id），
                // 保证与 shaping 同源——此前用 primary 字体测，webfont 字距错乱。
                let paint_base =
                    crate::measure_char_for_font(glyph.font_id.0, glyph.code_point, glyph.font_size, false);
                glyph.advance_x = crate::text_metrics::paint_base_with_contextual_delta(
                    paint_base,
                    glyph.advance_x,
                    glyph.unshaped_advance_x,
                );
            }
        }
        return FragmentGlyphs::Shaped {
            glyphs: glyphs.into_iter(),
            sources: sources.into_iter(),
            indexed,
            advanced: complex_mapping
                || generic_contextual
                || shaped_advance_enabled() && (advance_eligible || shaped_positioning_enabled()),
            offset: complex_mapping || offsets_enabled,
        };
    }
    FragmentGlyphs::Legacy(text.chars())
}

pub(super) fn fragment_advance_trace(
    font_ids: &[u32],
    text: &str,
    font_size: f32,
    direction: TextDirection,
    logical_source: Option<&LogicalFragmentSource<'_>>,
    features: &[OpenTypeFeature],
    variations: &[zero_render_foundation::font::OpenTypeVariation],
    size_adjust: zero_render_foundation::font::FontSizeAdjustment,
) -> Option<FragmentAdvanceTrace> {
    if !shaped_advance_trace_enabled() {
        return None;
    }
    let complex_enabled = complex_run_enabled(
        direction,
        logical_source.is_some(),
        shaped_complex_enabled(),
        shaped_rtl_enabled(),
    );
    let shape_direction = effective_shape_direction(direction, complex_enabled);
    let shaping_text = logical_source.map_or(text, |source| source.text);
    let glyphs = crate::shape_text_for_paint(
        font_ids,
        shaping_text,
        font_size,
        shape_direction,
        features,
        variations,
        size_adjust,
    )?;
    Some(advance_trace_from_glyphs(shaping_text, font_size, &glyphs, size_adjust))
}

fn advance_trace_from_glyphs(
    text: &str,
    font_size: f32,
    glyphs: &[ShapedGlyph],
    size_adjust: zero_render_foundation::font::FontSizeAdjustment,
) -> FragmentAdvanceTrace {
    let mut resolved_font_ids = Vec::new();
    let mut resolved_font_sizes = Vec::new();
    for glyph in glyphs {
        if !resolved_font_ids.contains(&glyph.font_id.0) {
            resolved_font_ids.push(glyph.font_id.0);
        }
        if !resolved_font_sizes.contains(&glyph.font_size) {
            resolved_font_sizes.push(glyph.font_size);
        }
    }
    FragmentAdvanceTrace {
        layout_estimate: text
            .chars()
            .map(|ch| crate::text_metrics::layout_estimate_char_width(ch, font_size, false))
            .sum(),
        unshaped: glyphs.iter().map(|glyph| glyph.unshaped_advance_x).sum(),
        shaped: glyphs.iter().map(|glyph| glyph.advance_x).sum(),
        resolved_font_ids,
        resolved_font_sizes,
        size_adjust,
    }
}

fn complex_run_enabled(
    direction: TextDirection,
    has_logical_source: bool,
    complex_enabled: bool,
    rtl_enabled: bool,
) -> bool {
    complex_enabled || rtl_enabled && has_logical_source && direction == TextDirection::RightToLeft
}

fn effective_shape_direction(direction: TextDirection, complex_enabled: bool) -> TextDirection {
    if complex_enabled {
        direction
    } else {
        TextDirection::Auto
    }
}

fn mapping_mode(text: &str, glyphs: &[ShapedGlyph], allow_complex: bool) -> Option<bool> {
    if crate::text_metrics::one_to_one_source_mapping(text, glyphs) {
        Some(false)
    } else if allow_complex && source_clusters_valid(text, glyphs) {
        Some(true)
    } else {
        None
    }
}

fn source_clusters_valid(text: &str, glyphs: &[ShapedGlyph]) -> bool {
    let Ok(text_len) = u32::try_from(text.len()) else {
        return false;
    };
    !glyphs.is_empty()
        && glyphs.iter().any(|glyph| glyph.cluster == 0)
        && glyphs.iter().all(|glyph| {
            glyph.glyph_id > 0
                && u16::try_from(glyph.glyph_id).is_ok()
                && glyph.cluster < text_len
                && text.is_char_boundary(glyph.cluster as usize)
        })
}

pub(super) fn glyph_sources(
    text: &str,
    glyphs: &[ShapedGlyph],
    all_clusters: bool,
) -> Option<Vec<Option<GlyphSource>>> {
    glyph_sources_in_run(text, glyphs, all_clusters, Arc::from(text), 0)
}

fn glyph_sources_in_run(
    text: &str,
    glyphs: &[ShapedGlyph],
    all_clusters: bool,
    source_text: Arc<str>,
    source_start: u32,
) -> Option<Vec<Option<GlyphSource>>> {
    if !all_clusters && !crate::text_metrics::source_mapping_requires_offsets(text, glyphs) {
        return Some(vec![None; glyphs.len()]);
    }
    if !source_clusters_valid(text, glyphs) {
        return None;
    }
    let text_len = u32::try_from(text.len()).ok()?;
    let source_end = source_start.checked_add(text_len)?;
    if source_text.get(source_start as usize..source_end as usize) != Some(text) {
        return None;
    }
    let mut starts: Vec<u32> = glyphs.iter().map(|glyph| glyph.cluster).collect();
    starts.sort_unstable();
    starts.dedup();
    let mut cluster_counts = HashMap::new();
    for glyph in glyphs {
        *cluster_counts.entry(glyph.cluster).or_insert(0usize) += 1;
    }
    Some(
        glyphs
            .iter()
            .map(|glyph| {
                let end = starts
                    .iter()
                    .copied()
                    .find(|start| *start > glyph.cluster)
                    .unwrap_or(text_len);
                GlyphSource::new(
                    source_text.clone(),
                    source_start.checked_add(glyph.cluster)?,
                    source_start.checked_add(end)?,
                )
                .filter(|source| {
                    all_clusters || cluster_counts[&glyph.cluster] > 1 || source.as_str().chars().nth(1).is_some()
                })
            })
            .collect(),
    )
}

/// 判断是否为须绘制占位框的非空白 Cc 控制字符。
pub(super) fn is_cc_control_char(ch: char) -> bool {
    let cp = ch as u32;
    // R3892：FF U+000C 非 newline、不可折叠 → 亦须可见占位（与 layout 侧
    // is_cc_control_visible 同表；control-chars-00C 驱动）。
    ((cp <= 0x1F) || (0x7F..=0x9F).contains(&cp)) && !matches!(cp, 0x09 | 0x0A | 0x0D)
}

/// R3868：`::first-letter` 首字母单元的 P*（Unicode 标点类）判定——css-pseudo-4
/// 「first typographic letter unit = 前导 P* + 首字母 + 后随 P*（除 Ps/Pd）」。
/// 无 unicode-general-category 依赖，按常用标点块的范围近似：
/// ASCII 标点、Latin-1 补充标点、General Punctuation（U+2010–U+205E，含 Pc/Pd/Ps/Pe/Pi/Pf/Po）、
/// Aegean 词分隔符（U+10100–U+10102，driving test 用例）等。范围外标点暂不吸收（FIXME：
/// 需全量 Unicode category 数据源）。
pub(super) fn is_first_letter_punct(ch: char) -> bool {
    matches!(ch,
        // ASCII：! " ' , . : ; ? 与括号/方括号/花括号/连接符
        '!' | '"' | '\'' | ',' | '.' | ':' | ';' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '_' | '-' | '/' | '\\'
        // Latin-1 补充：¡ § ¶ · ¿ 与 guillemets « »（Pi/Pf）
        | '\u{00A1}' | '\u{00A7}' | '\u{00B6}' | '\u{00B7}' | '\u{00AB}' | '\u{00BB}' | '\u{00BF}'
        // General Punctuation：U+2010–U+2027（Pd/Ps/Pe/Pi/Pf/Po：–—―‘’“”†‡•… 等）
        | '\u{2010}'..='\u{2027}'
        // U+2030–U+205E（‰ ′ ″ ‹›※ 单双注音连接符 U+203F/U+2040 等 Po/Pc）
        | '\u{2030}'..='\u{205E}'
        // Aegean word separators（Po，css-pseudo-4 driving 用例）
        | '\u{10100}'..='\u{10102}'
    )
}

/// R3868：Zs 类排版空格中「非词分隔符」的判定——css-pseudo-4 assert：
/// trailing 方向词分隔符（U+0020 / U+00A0）终止吸收；其他排版空格（emsp 等
/// U+2000–U+200A、U+205F、U+3000、U+1680）仅在与后随可吸收标点相邻时桥接。
/// leading 方向所有排版空格均吸收（«&nbsp;T → « nbsp T 全入）。
pub(super) fn is_first_letter_word_separator(ch: char) -> bool {
    matches!(ch, ' ' | '\u{00A0}')
}

/// R3868：非词分隔符排版空格（Zs 其余成员的常用块近似）。
pub(super) fn is_first_letter_typographic_space(ch: char) -> bool {
    matches!(
        ch,
        '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

/// R3868：`::first-letter` 在单个文本片段内应吸收的字符数（css-pseudo-4
/// #first-letter-pseudo 的同片段近似）：
/// 1. **leading**：自片段首起，吸收所有 P* 与排版空格，直到（并含）首个字母；
/// 2. **trailing**：首字母之后继续吸收 P*，但排除 Ps（开括号）与 Pd（连破折号）；
///    词分隔符（空格/nbsp）终止吸收；非词分隔符排版空格仅当其后紧随可吸收标点时桥接吸收。
///
/// 片段不含字母时返回 0（无首字母，不覆色）。跨片段簇（如折叠后标点落入后续片段）
/// 为已知近似（FIXME：需 IFC 级跨片段状态）。
/// R3871：荷兰语 ij/IJ 双字母组（digraph）扩展——css-pseudo-4 + selectors-3：
/// `lang="nl*"` 语境下 `ij` 视作单个首字母单元（driving: first-letter-digraph，
/// 「both I and J are green」）。非 nl 语境或首两字母非 ij/IJ 时与基础版一致。
pub(crate) fn first_letter_cluster_len_digraph(text: &str, dutch_digraph: bool) -> usize {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return 0;
    }
    // css-pseudo-4「typographic letter unit」= 字母/音节文字/表意文字 + 数字。
    let is_letter = |c: char| (c.is_alphabetic() || c.is_numeric()) && !is_first_letter_punct(c);
    // leading：跳过 P* 与排版空格
    let mut i = 0;
    while i < chars.len()
        && (is_first_letter_punct(chars[i])
            || is_first_letter_word_separator(chars[i])
            || is_first_letter_typographic_space(chars[i]))
    {
        i += 1;
    }
    // 无字母（片段全是标点/空格）→ 无首字母（后续片段另判）
    if i >= chars.len() || !is_letter(chars[i]) {
        return 0;
    }
    // 含首字母
    i += 1;
    // R3871：荷兰语 ij/IJ 双字母组——首字母为 i/I 且次字母为 j/J 时再吞一个字母
    //（大小写各自成对：ij、IJ、Ij？spec 用例只含 ij/IJ——严格小配对）。
    if dutch_digraph
        && i < chars.len()
        && matches!(chars[i - 1], 'i' | 'I')
        && matches!(chars[i], 'j' | 'J')
        && chars[i - 1].is_uppercase() == chars[i].is_uppercase()
    {
        i += 1;
    }
    // trailing：吸收 P*（除 Ps/Pd）；词分隔符终止；其他排版空格桥接（须后随可吸收标点才连同吸收）
    let trailing_absorbable = |c: char| is_first_letter_punct(c) && !is_first_letter_open_or_dash(c);
    while i < chars.len() {
        let c = chars[i];
        if trailing_absorbable(c) {
            i += 1;
        } else if is_first_letter_typographic_space(c) && i + 1 < chars.len() && trailing_absorbable(chars[i + 1]) {
            i += 2;
        } else {
            break;
        }
    }
    i
}

/// R3868：Ps（开括号类）与 Pd（连破折号类）——trailing 方向不吸收的 P* 子类。
/// （leading 方向全部吸收：`–Test` 的 – 属于首字母单元。）
fn is_first_letter_open_or_dash(ch: char) -> bool {
    matches!(
        ch,
        '(' | '[' | '{'
        | '\u{FF08}' | '\u{FF3B}' | '\u{FF5B}' | '\u{207D}' | '\u{208D}'
        // Pd：- – — ― 与 U+2010–U+2015 连字符/破折号块
        | '-' | '\u{2010}'..='\u{2015}'
    )
}

pub(super) fn paint_ifc_baseline_offset(fragment_height: f32) -> f32 {
    fragment_height
}

#[cfg(test)]
mod first_letter_cluster_tests {
    use super::*;

    /// 纯字母片段：簇 = 首字母自身。
    #[test]
    fn test_bare_letter() {
        assert_eq!(first_letter_cluster_len_digraph("Test", false), 1);
    }

    /// R3871：荷兰语 ij/IJ 双字母组——digraph 开启时吞两字母，关闭时只吞 I。
    #[test]
    fn test_dutch_digraph() {
        assert_eq!(first_letter_cluster_len_digraph("IJsselmeer", true), 2);
        assert_eq!(first_letter_cluster_len_digraph("ijsselmeer", true), 2);
        assert_eq!(first_letter_cluster_len_digraph("\u{201C}IJsselmeer\u{201D}", true), 3);
        // 非 nl 语境：只有 I 绿
        assert_eq!(first_letter_cluster_len_digraph("IJsselmeer", false), 1);
        // nl 语境但非 ij 开头：只吞 1
        assert_eq!(first_letter_cluster_len_digraph("Jssel", true), 1);
        // 大小写不配对（Ij）不吞
        assert_eq!(first_letter_cluster_len_digraph("Ijsselmeer", true), 1);
    }

    /// css-pseudo-4 driving 用例 first-letter-trailing-punctuation 各行的同片段簇：
    /// 前导 P*（含 Ps/Pd）+ 字母 + 后随 P*（除 Ps/Pd），词分隔符 trailing 终止。
    #[test]
    fn test_trailing_punctuation_cases() {
        // (T)est → (T)
        assert_eq!(first_letter_cluster_len_digraph("(T)est", false), 3);
        // “T”est → “T”
        assert_eq!(first_letter_cluster_len_digraph("\u{201C}T\u{201D}est", false), 3);
        // _T_est → _T_
        assert_eq!(first_letter_cluster_len_digraph("_T_est", false), 3);
        // –Test → –T（leading Pd 吸收）
        assert_eq!(first_letter_cluster_len_digraph("\u{2013}Test", false), 2);
        // T(rail → T（trailing Ps 不吸收）
        assert_eq!(first_letter_cluster_len_digraph("T(rail", false), 1);
        // T–rail → T（trailing Pd 不吸收）
        assert_eq!(first_letter_cluster_len_digraph("T\u{2013}rail", false), 1);
        // «nbspTnbsp»est → «nbspT（leading 空格吸收；trailing nbsp 终止）
        assert_eq!(
            first_letter_cluster_len_digraph("\u{00AB}\u{00A0}T\u{00A0}\u{00BB}est", false),
            3
        );
        // U+10100T U+10100 est（Aegean Po）→ 全簇
        assert_eq!(first_letter_cluster_len_digraph("\u{10100}T\u{10100}est", false), 3);
        // T&emsp;.est（同片段形态）→ T+emsp+. 桥接
        assert_eq!(first_letter_cluster_len_digraph("T\u{2003}.est", false), 3);
        // T.&emsp;est → T.（末标点后单独空格不吸收）
        assert_eq!(first_letter_cluster_len_digraph("T.\u{2003}est", false), 2);
    }

    /// 片段无字母（全标点/空格）→ 0（无首字母，不覆色）。
    #[test]
    fn test_no_letter_returns_zero() {
        assert_eq!(first_letter_cluster_len_digraph("(\" — ", false), 0);
        assert_eq!(first_letter_cluster_len_digraph("", false), 0);
        // 数字不是字母：纯数字片段按「非标点非空格」视作字母单元起点（含自身）
        assert_eq!(first_letter_cluster_len_digraph("123", false), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zero_render_foundation::primitive::FontId;

    fn glyph() -> ShapedGlyph {
        ShapedGlyph {
            glyph_id: 7,
            font_id: FontId(1),
            font_size: 16.0,
            advance_x: 8.0,
            unshaped_advance_x: 9.0,
            x_offset: 2.0,
            y_offset: 3.0,
            cluster: 0,
            code_point: 'A',
        }
    }

    #[test]
    fn shaped_advance_and_offsets_are_independent() {
        let mut offsets_only = FragmentGlyphs::Shaped {
            glyphs: vec![glyph()].into_iter(),
            sources: vec![None].into_iter(),
            indexed: true,
            advanced: false,
            offset: true,
        };
        let offset = offsets_only.next().expect("offset glyph");
        assert_eq!(offset.advance_x, None);
        assert_eq!((offset.x_offset, offset.y_offset), (2.0, 3.0));

        let mut advance_only = FragmentGlyphs::Shaped {
            glyphs: vec![glyph()].into_iter(),
            sources: vec![None].into_iter(),
            indexed: true,
            advanced: true,
            offset: false,
        };
        let advance = advance_only.next().expect("advance glyph");
        assert_eq!(advance.advance_x, Some(8.0));
        assert_eq!((advance.x_offset, advance.y_offset), (0.0, 0.0));
    }

    #[test]
    fn shaped_fragment_preserves_resolved_font_id() {
        let mut resolved = glyph();
        resolved.font_id = FontId(9);
        let mut glyphs = FragmentGlyphs::Shaped {
            glyphs: vec![resolved].into_iter(),
            sources: vec![None].into_iter(),
            indexed: true,
            advanced: false,
            offset: false,
        };

        assert_eq!(glyphs.next().expect("resolved glyph").font_id, Some(FontId(9)));
    }

    #[test]
    fn advance_trace_compares_estimated_unshaped_and_shaped_widths() {
        let mut first = glyph();
        first.advance_x = 8.5;
        let mut second = glyph();
        second.code_point = 'V';
        second.advance_x = 8.0;

        let trace = advance_trace_from_glyphs(
            "AV",
            16.0,
            &[first, second],
            zero_render_foundation::font::FontSizeAdjustment::None,
        );

        assert_eq!(trace.layout_estimate, 17.6);
        assert_eq!(trace.unshaped, 18.0);
        assert_eq!(trace.shaped, 16.5);
    }

    #[test]
    fn contextual_glyph_deltas_sum_to_the_contextual_fragment_width() {
        let paint_bases = [10.0, 11.0];
        let shaped = [9.5, 10.25];
        let unshaped = [10.0, 10.5];
        let glyph_width: f32 = paint_bases
            .iter()
            .zip(shaped)
            .zip(unshaped)
            .map(|((&base, shaped), unshaped)| {
                crate::text_metrics::paint_base_with_contextual_delta(base, shaped, unshaped)
            })
            .sum();

        assert_eq!(
            glyph_width,
            crate::text_metrics::paint_base_with_contextual_delta(21.0, 19.75, 20.5)
        );
    }

    #[test]
    fn adjusted_generic_font_uses_shaped_advance_policy() {
        assert!(shaped_advance_policy(false, false, false));
        assert!(!shaped_advance_policy(true, false, true));
        assert!(!shaped_advance_policy(true, true, false));
        assert!(shaped_advance_policy(true, true, true));
    }

    #[test]
    fn rtl_gate_only_enables_runs_with_logical_source() {
        assert!(!complex_run_enabled(TextDirection::RightToLeft, true, false, false));
        assert!(complex_run_enabled(TextDirection::RightToLeft, true, false, true));
        assert!(!complex_run_enabled(TextDirection::RightToLeft, false, false, true));
        assert!(!complex_run_enabled(TextDirection::LeftToRight, true, false, true));
        assert!(complex_run_enabled(TextDirection::LeftToRight, false, true, false));
    }

    #[test]
    fn uba_rtl_gate_overrides_ltr_style_only_for_uniform_rtl_fragment() {
        let rtl = TextFragmentSource {
            text: Arc::<str>::from("aאבb"),
            visual_to_logical: vec![Some(3..5), Some(1..3)],
            visual_is_rtl: vec![true, true],
            visual_levels: Vec::new(),
        };
        assert_eq!(
            fragment_shape_direction(Some(&rtl), TextDirection::LeftToRight, false, "aאבb"),
            TextDirection::LeftToRight
        );
        assert_eq!(
            fragment_shape_direction(Some(&rtl), TextDirection::LeftToRight, true, "aאבb"),
            TextDirection::RightToLeft
        );
        let logical = logical_fragment_source(
            Some(&rtl),
            fragment_shape_direction(Some(&rtl), TextDirection::LeftToRight, true, "aאבb"),
            true,
        )
        .expect("uniform RTL fragment in LTR container");
        assert_eq!(logical.text, "אב");

        let mixed = TextFragmentSource {
            text: Arc::<str>::from("aאב"),
            visual_to_logical: vec![Some(0..1), Some(3..5), Some(1..3)],
            visual_is_rtl: vec![false, true, true],
            visual_levels: Vec::new(),
        };
        assert_eq!(
            fragment_shape_direction(Some(&mixed), TextDirection::LeftToRight, true, "aאב"),
            TextDirection::LeftToRight
        );
    }

    /// R5494（UBA 偶 level LTR 呈现臂）：RTL style 兜底域中纯强 L/EN/AN 内容翻 LTR
    /// shaping——dir=rtl 容器 Latin/数字不再整串反转（floats-placement-vertical-001a
    /// p3/dir=rtl chromium「HelloKitty」LTR 呈现右对齐 oracle 实证）。R/AL、bidi 控制
    /// 码、纯中性片段与 LTR style 域维持 legacy 兜底。
    #[test]
    fn rtl_style_fallback_flips_pure_ltr_presentation_content_only() {
        // 纯 L / EN → LTR 呈现（偶 level）
        assert_eq!(
            fragment_shape_direction(None, TextDirection::RightToLeft, true, "Hello"),
            TextDirection::LeftToRight
        );
        assert_eq!(
            fragment_shape_direction(None, TextDirection::RightToLeft, true, "Hello123"),
            TextDirection::LeftToRight
        );
        // R/AL 在场 → legacy 兜底（RTL）
        assert_eq!(
            fragment_shape_direction(None, TextDirection::RightToLeft, true, "שלום"),
            TextDirection::RightToLeft
        );
        // 混合 L+R → legacy 兜底（整段 level 混合域）
        assert_eq!(
            fragment_shape_direction(None, TextDirection::RightToLeft, true, "a·bש"),
            TextDirection::RightToLeft
        );
        // 纯中性（无强类/数字）→ 段基 level 1 域，legacy 兜底
        assert_eq!(
            fragment_shape_direction(None, TextDirection::RightToLeft, true, "···"),
            TextDirection::RightToLeft
        );
        // bidi 控制码在场 → 作用域域，legacy 兜底
        assert_eq!(
            fragment_shape_direction(None, TextDirection::RightToLeft, true, "\u{202E}ab"),
            TextDirection::RightToLeft
        );
        // LTR style 域不受新臂影响
        assert_eq!(
            fragment_shape_direction(None, TextDirection::LeftToRight, true, "Hello"),
            TextDirection::LeftToRight
        );
    }

    #[test]
    fn style_features_follow_variant_spacing_and_explicit_precedence() {
        let mut style = zero_style_system::ComputedStyle::default();
        style.font_variant_ligatures.common = Some(true);
        assert_eq!(
            style_open_type_features(&style),
            vec![OpenTypeFeature::new(*b"liga", 1), OpenTypeFeature::new(*b"clig", 1),]
        );

        // letter-spacing: 0em — explicit zero does NOT suppress ligatures
        style.letter_spacing_normal = false;
        style.letter_spacing = zero_style_system::LengthValue::Px(0.0);
        assert_eq!(
            style_open_type_features(&style),
            vec![OpenTypeFeature::new(*b"liga", 1), OpenTypeFeature::new(*b"clig", 1),]
        );

        // letter-spacing: 0.1em — non-zero DOES suppress ligatures
        style.letter_spacing = zero_style_system::LengthValue::Px(3.2);
        assert_eq!(
            style_open_type_features(&style),
            vec![OpenTypeFeature::new(*b"liga", 0), OpenTypeFeature::new(*b"clig", 0),]
        );

        // font-feature-settings: 'liga' on — highest priority, re-enables
        style.font_feature_settings =
            zero_style_system::FontFeatureSettingsValue::Features(vec![zero_style_system::FontFeatureSetting {
                tag: *b"liga",
                value: 1,
            }]);
        assert_eq!(
            style_open_type_features(&style),
            vec![OpenTypeFeature::new(*b"liga", 1), OpenTypeFeature::new(*b"clig", 0),]
        );

        style.font_feature_settings = zero_style_system::FontFeatureSettingsValue::Normal;
        style.font_variant_ligatures = zero_style_system::FontVariantLigaturesValue::default();
        style.letter_spacing_normal = true;
        style.letter_spacing = zero_style_system::LengthValue::Px(0.0);
        style.font_variant_alternates_features = vec![zero_style_system::FontFeatureSetting {
            tag: *b"hist",
            value: 1,
        }];
        assert_eq!(
            style_open_type_features(&style),
            vec![OpenTypeFeature::new(*b"hist", 1)]
        );
    }

    #[test]
    fn author_faces_preserve_fallback_without_enabling_global_fallback() {
        assert!(!preserve_font_fallback_faces_with_policy(false, true, false));
        assert!(preserve_font_fallback_faces_with_policy(false, true, true));
        assert!(!preserve_font_fallback_faces_with_policy(false, false, true));
        assert!(preserve_font_fallback_faces_with_policy(true, false, false));
    }

    #[test]
    fn style_features_map_font_kerning_by_writing_mode_and_allow_explicit_override() {
        let mut style = zero_style_system::ComputedStyle {
            font_kerning: zero_style_system::FontKerningValue::Normal,
            ..Default::default()
        };
        assert_eq!(
            style_open_type_features(&style),
            vec![OpenTypeFeature::new(*b"kern", 1)]
        );

        style.writing_mode = zero_style_system::WritingModeValue::VerticalRl;
        assert_eq!(
            style_open_type_features(&style),
            vec![OpenTypeFeature::new(*b"vkrn", 1)]
        );

        style.font_kerning = zero_style_system::FontKerningValue::None;
        style.font_feature_settings =
            zero_style_system::FontFeatureSettingsValue::Features(vec![zero_style_system::FontFeatureSetting {
                tag: *b"vkrn",
                value: 1,
            }]);
        assert_eq!(
            style_open_type_features(&style),
            vec![OpenTypeFeature::new(*b"kern", 0), OpenTypeFeature::new(*b"vkrn", 1),]
        );
    }

    #[test]
    fn explicit_feature_settings_override_resolved_alternates() {
        let style = zero_style_system::ComputedStyle {
            font_variant_alternates_features: vec![
                zero_style_system::FontFeatureSetting {
                    tag: *b"salt",
                    value: 2,
                },
                zero_style_system::FontFeatureSetting {
                    tag: *b"ss03",
                    value: 1,
                },
            ],
            font_feature_settings: zero_style_system::FontFeatureSettingsValue::Features(vec![
                zero_style_system::FontFeatureSetting {
                    tag: *b"salt",
                    value: 0,
                },
            ]),
            ..Default::default()
        };
        assert_eq!(
            style_open_type_features(&style),
            vec![OpenTypeFeature::new(*b"salt", 0), OpenTypeFeature::new(*b"ss03", 1),]
        );
    }

    #[test]
    fn glyph_sources_share_utf8_cluster_ranges_within_one_text_run() {
        let mut base = glyph();
        base.code_point = 'A';
        let mut mark = glyph();
        mark.code_point = '\u{301}';
        let mut trailing = glyph();
        trailing.code_point = 'B';
        trailing.cluster = 3;

        let sources = glyph_sources("A\u{301}B", &[base, mark, trailing], false).expect("valid sources");
        let base = sources[0].as_ref().expect("base source");
        let mark = sources[1].as_ref().expect("mark source");

        assert_eq!(base.as_str(), "A\u{301}");
        assert!(base.same_cluster(mark));
        assert!(sources[2].is_none());
    }

    #[test]
    fn logical_fragment_source_requires_rtl_without_text_transform() {
        let text = Arc::<str>::from("xאבגy");
        let source = TextFragmentSource {
            text: text.clone(),
            visual_to_logical: vec![Some(5..7), Some(3..5), Some(1..3)],
            visual_is_rtl: vec![true, true, true],
            visual_levels: Vec::new(),
        };
        let logical =
            logical_fragment_source(Some(&source), TextDirection::RightToLeft, true).expect("contiguous RTL source");
        assert_eq!(logical.text, "אבג");
        assert_eq!(logical.source_start, 1);
        assert!(Arc::ptr_eq(&logical.source_text, &text));
        assert!(logical_fragment_source(Some(&source), TextDirection::LeftToRight, true).is_none());
        assert!(logical_fragment_source(Some(&source), TextDirection::RightToLeft, false).is_none());
    }

    #[test]
    fn logical_fragment_source_rejects_mixed_mapping() {
        let source = TextFragmentSource {
            text: Arc::<str>::from("aאב"),
            visual_to_logical: vec![Some(0..1), Some(3..5), Some(1..3)],
            visual_is_rtl: vec![false, true, true],
            visual_levels: Vec::new(),
        };
        assert!(logical_fragment_source(Some(&source), TextDirection::RightToLeft, true).is_none());

        let monotonic_mixed = TextFragmentSource {
            text: Arc::<str>::from("aאב"),
            visual_to_logical: vec![Some(3..5), Some(1..3), Some(0..1)],
            visual_is_rtl: vec![true, true, true],
            visual_levels: Vec::new(),
        };
        assert!(logical_fragment_source(Some(&monotonic_mixed), TextDirection::RightToLeft, true).is_none());
    }

    #[test]
    fn complex_glyph_sources_cover_ligature_and_decreasing_clusters() {
        assert_eq!(
            effective_shape_direction(TextDirection::RightToLeft, false),
            TextDirection::Auto
        );
        assert_eq!(
            effective_shape_direction(TextDirection::RightToLeft, true),
            TextDirection::RightToLeft
        );
        let mut ligature = glyph();
        ligature.code_point = 'f';
        assert!(source_clusters_valid("fi", &[ligature.clone()]));
        assert_eq!(mapping_mode("fi", &[ligature.clone()], false), None);
        assert_eq!(mapping_mode("fi", &[ligature.clone()], true), Some(true));
        let ligature_sources = glyph_sources("fi", &[ligature], true).expect("ligature sources");
        assert_eq!(ligature_sources[0].as_ref().expect("ligature source").as_str(), "fi");

        let mut gimel = glyph();
        gimel.cluster = 4;
        gimel.code_point = 'ג';
        let mut bet = glyph();
        bet.cluster = 2;
        bet.code_point = 'ב';
        let mut alef = glyph();
        alef.code_point = 'א';
        let rtl = [gimel, bet, alef];
        assert!(source_clusters_valid("אבג", &rtl));
        let sources = glyph_sources("אבג", &rtl, true).expect("RTL sources");
        assert_eq!(sources[0].as_ref().expect("gimel source").as_str(), "ג");
        assert_eq!(sources[1].as_ref().expect("bet source").as_str(), "ב");
        assert_eq!(sources[2].as_ref().expect("alef source").as_str(), "א");

        let full_run = Arc::<str>::from("xאבגy");
        let sources = glyph_sources_in_run("אבג", &rtl, true, full_run.clone(), 1).expect("full-run RTL sources");
        let gimel = sources[0].as_ref().expect("gimel full-run source");
        assert_eq!((gimel.start, gimel.end), (5, 7));
        assert!(Arc::ptr_eq(&gimel.text, &full_run));
        assert!(sources.iter().flatten().all(|source| source.same_text_run(gimel)));
        assert!(glyph_sources_in_run("אבג", &rtl, true, full_run, 0).is_none());
    }

    #[test]
    fn complex_glyph_sources_reject_non_boundary_cluster() {
        let mut invalid = glyph();
        invalid.cluster = 1;
        assert!(!source_clusters_valid("אב", &[invalid]));
    }

    #[test]
    fn paint_ifc_offset_places_glyph_at_fragment_baseline() {
        assert_eq!(paint_ifc_baseline_offset(24.0), 24.0);
        assert_eq!(paint_ifc_baseline_offset(48.0), 48.0);
    }

    /// T2 丢字形修复回归（2026-10-13）：非 stored 盒（paint Path B）的直系文本节点
    /// 须从盒 style 播种字体解析（文本节点键 + owner 元素键），不得落
    /// `initial_font_id()`（serif 优先）与 layout 解析分歧。
    #[test]
    fn path_b_seeds_direct_text_fonts_for_text_node_and_owner_keys() {
        use crate::paint::painter::Painter;

        let mut doc = zero_dom::Document::new();
        let elem = doc.create_element("div");
        let text = doc.create_text_node("hello world");
        doc.append_child(elem, text).expect("append text node");

        let mut painter = Painter::new();
        let resolver = HashMap::from([("sans-serif".to_string(), 0u32), ("serif".to_string(), 3u32)]);
        painter.font_resolver = resolver.clone();
        painter.font_resolver_lower = resolver;
        painter.generic_font_ids = HashSet::from([0]);

        let mut style = ComputedStyle::default();
        style.font_family = vec!["sans-serif".to_string()];

        let box_node = LayoutBox {
            node_id: Some(elem),
            ..Default::default()
        };

        let resolved = painter.resolve_text_node_fonts(&box_node, &style, Some(&doc), None);
        assert_eq!(resolved.primary.get(&text), Some(&FontId(0)), "直系文本节点键");
        assert_eq!(resolved.shaping.get(&text), Some(&vec![0]));
        assert_eq!(
            resolved.primary.get(&elem),
            Some(&FontId(0)),
            "owner 元素键（element 分支）"
        );
        assert_eq!(resolved.shaping.get(&elem), Some(&vec![0]));
    }

    /// 逐节点字体分辨率须按 owner 元素自身 computed style（font-weight）选 face：
    /// paint Path B IFC 排粗体 inline 文本时不得套用容器 regular face 宽度
    /// （HN header `<b class=hnname><a>Hacker News</a></b>` 紧凑重叠根因）。
    #[test]
    fn resolve_text_node_fonts_uses_owner_weight_instead_of_container_style() {
        use crate::paint::painter::Painter;
        use zero_css_parser::values::FontWeightValue;

        let mut doc = zero_dom::Document::new();
        let root = doc.root();
        let owner = doc.create_element("b");
        doc.append_child(root, owner).expect("append owner");
        let text = doc.create_text_node("Hacker News");
        doc.append_child(owner, text).expect("append text");

        let mut painter = Painter::new();
        let resolver = HashMap::from([("Verdana".to_string(), 4u32), ("Verdana:700".to_string(), 5u32)]);
        painter.font_resolver = resolver.clone();
        painter.font_resolver_lower = resolver;
        painter.generic_font_ids = HashSet::new();

        let mut container_style = ComputedStyle::default();
        container_style.font_family = vec!["Verdana".to_string()];
        container_style.font_weight = FontWeightValue::Normal;
        let mut owner_style = container_style.clone();
        owner_style.font_weight = FontWeightValue::Bold;
        let styles = HashMap::from([(owner, owner_style)]);

        let mut box_node = LayoutBox {
            node_id: Some(root),
            ..Default::default()
        };
        box_node
            .text_node_font_families
            .insert(owner, vec!["Verdana".to_string()]);

        let resolved = painter.resolve_text_node_fonts(&box_node, &container_style, Some(&doc), Some(&styles));
        assert_eq!(
            resolved.primary.get(&owner),
            Some(&FontId(5)),
            "owner element key uses bold face"
        );
        assert_eq!(resolved.shaping.get(&owner), Some(&vec![5]));
    }

    /// T2 丢字形修复回归（2026-10-13）：author-only 策略把 generic 条目从
    /// `font_ids_overrides`（shaping 用）滤掉时，run 字体解析专用映射
    /// `run_font_id_overrides` 必须保留——否则 Path B generic run 落 serif 兜底，
    /// 与 layout 度量分歧（welcome 词间空格被吞根因）。
    #[test]
    fn configure_keeps_generic_run_fonts_while_filtering_shaping_ids() {
        use crate::paint::painter::Painter;

        let doc = zero_dom::Document::new();
        let node = zero_dom::NodeId::default();
        let mut painter = Painter::new();
        let resolver = HashMap::from([("sans-serif".to_string(), 0u32), ("serif".to_string(), 3u32)]);
        painter.font_resolver = resolver.clone();
        painter.font_resolver_lower = resolver;
        painter.generic_font_ids = HashSet::from([0]);

        let shaping: HashMap<zero_dom::NodeId, Vec<u32>> = HashMap::from([(node, vec![0])]);
        let primary: HashMap<zero_dom::NodeId, FontId> = HashMap::from([(node, FontId(0))]);
        let configured = configure_paint_ifc_advance::<std::collections::hash_map::RandomState>(
            InlineFormattingContext::new(100.0),
            &doc,
            None,
            &primary,
            &shaping,
            &HashMap::new(),
            &painter.generic_font_ids,
        );
        assert!(
            configured.font_ids_overrides.get(&node).is_none(),
            "author_only 应从 shaping 映射滤掉 generic 条目"
        );
        assert_eq!(
            configured.run_font_id_overrides.get(&node),
            Some(&vec![0]),
            "run 字体解析映射必须保留 generic 条目"
        );
    }

    /// T17 memoize 回归（2026-10-27）：`resolve_font_ids` 结果缓存必须键含完整
    /// 解析输入（weight/style 变体不得串键），且返回值是克隆——调用方改写返回值
    /// （fragment_shaping_font_ids 会 retain/insert/truncate）不得污染缓存。
    #[test]
    fn memoized_font_ids_keys_are_independent_and_results_cloned() {
        use crate::paint::painter::Painter;
        use zero_css_parser::values::FontWeightValue;
        use zero_css_parser::values::types::FontStyleValue;

        let mut painter = Painter::new();
        let resolver = HashMap::from([
            ("DemoSerif".to_string(), 7u32),
            ("DemoSerif:700".to_string(), 8u32),
            ("DemoSans".to_string(), 9u32),
        ]);
        painter.font_resolver = resolver.clone();
        painter.font_resolver_lower = resolver;

        let serif = vec!["DemoSerif".to_string()];
        let normal = painter.resolve_font_ids(&serif, &FontWeightValue::Normal, &FontStyleValue::Normal, 100.0);
        let bold = painter.resolve_font_ids(&serif, &FontWeightValue::Bold, &FontStyleValue::Normal, 100.0);
        assert_eq!(normal, vec![7], "normal face");
        assert_eq!(bold, vec![8], "bold face——同 family 不同 weight 不得串键");

        // 缓存命中路径（同键二次调用）结果一致。
        let normal_again = painter.resolve_font_ids(&serif, &FontWeightValue::Normal, &FontStyleValue::Normal, 100.0);
        assert_eq!(normal_again, vec![7]);

        // 返回值克隆独立性：调用方改写返回值（如同生产路径 truncate）不得污染缓存。
        let mut mutated = painter.resolve_font_ids(&serif, &FontWeightValue::Normal, &FontStyleValue::Normal, 100.0);
        mutated.clear();
        mutated.push(9999);
        let after_mutation = painter.resolve_font_ids(&serif, &FontWeightValue::Normal, &FontStyleValue::Normal, 100.0);
        assert_eq!(after_mutation, vec![7], "改写返回值不得污染缓存");

        // fragment_shaping_font_ids 生产式改写（insert 到首位 + truncate）后，
        // 同 owner 二次解析仍稳定。
        let mut style = ComputedStyle::default();
        style.font_family = serif;
        let owner_fams = style.font_family.clone();
        let first = painter.resolve_font_ids(&owner_fams, &style.font_weight, &style.font_style, style.font_stretch);
        let shaped_first = painter.fragment_shaping_font_ids(Some(&style), None, FontId(9));
        let shaped_second = painter.fragment_shaping_font_ids(Some(&style), None, FontId(9));
        assert_eq!(shaped_first, shaped_second);
        assert_eq!(first, vec![7]);
    }

    /// 替换字体表后，主 face、fallback 列表及先前未匹配字体的缓存必须失效。
    #[test]
    fn replacing_font_resolver_invalidates_font_caches() {
        use crate::paint::painter::Painter;

        let mut painter = Painter::new();
        painter.set_font_resolver(HashMap::from([
            ("Primary".to_string(), 7),
            ("Secondary".to_string(), 9),
            ("sans-serif".to_string(), 3),
            ("serif".to_string(), 3),
        ]));
        let mut style = ComputedStyle::default();
        style.font_family = vec!["primary".to_string(), "Secondary".to_string()];
        let mut pending_style = ComputedStyle::default();
        pending_style.font_family = vec!["Pending".to_string()];

        // 先填充两种缓存，包括尚未注册字体的 generic 回退结果。
        assert_eq!(
            painter.resolve_style_font_id(&style.font_family, &style),
            (FontId(7), false)
        );
        assert_eq!(painter.resolve_style_font_ids(&style.font_family, &style), vec![7, 9]);
        assert_eq!(
            painter.resolve_style_font_id(&pending_style.font_family, &pending_style),
            (FontId(3), false)
        );
        assert_eq!(
            painter.resolve_style_font_ids(&pending_style.font_family, &pending_style),
            vec![3]
        );

        painter.set_font_resolver(HashMap::from([
            ("Primary".to_string(), 17),
            ("Secondary".to_string(), 19),
            ("Pending".to_string(), 23),
        ]));
        assert_eq!(painter.resolve_style_font_ids(&style.font_family, &style), vec![17, 19]);
        assert_eq!(
            painter.resolve_style_font_id(&style.font_family, &style),
            (FontId(17), false)
        );
        assert_eq!(
            painter.resolve_style_font_ids(&pending_style.font_family, &pending_style),
            vec![23]
        );
        assert_eq!(
            painter.resolve_style_font_id(&pending_style.font_family, &pending_style),
            (FontId(23), false)
        );

        // 移除全部字体后，不得继续返回上一张字体表的 ID。
        painter.set_font_resolver(HashMap::new());
        assert_eq!(painter.resolve_style_font_ids(&style.font_family, &style), vec![0]);
        assert_eq!(
            painter.resolve_style_font_id(&style.font_family, &style),
            (FontId(0), false)
        );
    }
}
