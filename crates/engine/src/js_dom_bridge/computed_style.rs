//! getComputedStyle 计算与序列化——把 [`zero_style_system::ComputedStyle`] 的单属性序列化为
//! CSS 字符串（kebab-case 属性名）。从 `js_dom_bridge` 拆出（R2709）以控制主文件行数。
//!
//! 覆盖：display/position/visibility/opacity + 颜色族（color/background-color/border-*-color/outline-color/caret-color/accent-color）+ 长度族 + 关键字/枚举族 + font-family/复合族
//! + Transforms 全簇 + contain + filter + will-change + clip-path + content + background 簇（position/size/repeat/attachment/clip/origin）+ Box Alignment 簇（align-items/self、justify-content/items/self、align-content）+ CSS Text 换行/断词（word-break/overflow-wrap/hyphens/line-break/text-wrap/text-align-last）+ vertical-align/unicode-bidi/empty-cells/resize/appearance + box-decoration-break/scrollbar-*/touch-action + outline-offset/break-before·after·inside + grid-auto-flow/container-type·name/tab-size + border-spacing/list-style-image/font-size-adjust + border-image-source/object-position/quotes；未覆盖属性返 ''。

use std::collections::HashMap;

use zero_css_parser::values::parse_basic_shape::{
    BorderRadiusValue, geometry_box_keyword, path_to_css, rect_to_css, shape_to_css_computed, xywh_to_css,
};
use zero_css_parser::values::{
    AlignmentValue, AnimationCompositionValue, AnimationDirectionValue, AnimationFillModeValue,
    AnimationPlayStateValue, AnimationRangeShape, AnimationRangeSide, BackgroundEdge, BoxSizingValue, CalcContext,
    CalcExpr, CalcMixItem, CalcMixWeight, CalcOp, ClearValue, ClipPathRadius, ClipPathValue, ColorFunctionSpec,
    ColorHueMethod, ColorInterpolation, ColorInterpolationSpace, ColorMixSpace, ColorValue, ConicGradient,
    ContentListItem, FlexDirectionValue, FlexWrapParsed, FloatValue, FontStyleValue, FontWeightValue,
    GradientColorStop, GradientDirection, LengthValue, ListStylePositionValue, ListStyleTypeValue, OverflowValue,
    PolygonFillRule, PositionValue, RadialGradient, RadialShape, RadialSize, RcsAlpha, RcsChannel, RelativeColorFunc,
    StepPosition, TimingFunctionValue, TransformFunction, TransformValue, UnaryMathOp, VisibilityValue,
    eval_calc_with_context, parse_animation_range_side, parse_calc, parse_length, range_offset_elides,
};
use zero_dom::{Document, NodeId, NodeKind, parse_html};
use zero_style_system::{
    AccentColorComputedValue, AlignContentValue, AppearanceComputedValue, BackfaceVisibilityValue,
    BackgroundAttachmentComputedValue, BackgroundClipComputedValue, BackgroundImageComputedValue,
    BackgroundOriginComputedValue, BackgroundPositionComputedValue, BackgroundRepeatComputedValue,
    BackgroundSizeComputedValue, BgSizeComponentComputed, BorderCollapseValue, BorderImageOutsetComputedComponent,
    BorderImageOutsetComputedValue, BorderImageRepeatComputedMode, BorderImageRepeatComputedValue,
    BorderImageSliceComputedComponent, BorderImageSliceComputedValue, BorderImageSourceComputedValue,
    BorderImageWidthComputedComponent, BorderImageWidthComputedValue, BorderSpacingComputedValue, BorderStyleValue,
    BoxDecorationBreakValue, BoxShadowComputedValue, BreakInsideValue, BreakValue, CaptionSideValue,
    CaretColorComputedValue, CaretShapeComputedValue, ColumnCountComputedValue, ColumnFillComputedValue,
    ColumnHeightComputedValue, ColumnSpanComputedValue, ColumnWidthComputedValue, ColumnWrapComputedValue,
    ComputedStyle, ContainComputedValue, ContainerType, ContentComputedValue, ContentVisibilityValue,
    CounterActionValue, CursorValue, DirectionValue, EmptyCellsComputedValue, FilterComputedValue, FlexBasisValue,
    FontFeatureSettingsValue, FontKerningValue, FontOpticalSizingValue, FontSizeAdjustBasis, FontSizeAdjustMetric,
    FontSizeAdjustValue, FontVariantAlternatesValue, FontVariantCapsValue, FontVariantEastAsianValue,
    FontVariantNumericValue, FontVariantPositionValue, FontVariationSettingsValue, GridAutoFlowValue, GridLineValue,
    HyphenateCharacterValue, HyphenateLimitCharsValue, HyphensComputedValue, ImageRenderingValue, IsolationValue,
    JustifyItemsValue, JustifySelfValue, LineBreakValue, LineHeightValue, ListStyleImageComputedValue,
    MaskClipComputedValue, MaskCompositeComputedValue, MaskGeometryBoxComputedValue, MaskModeComputedValue,
    MixBlendModeComputedValue, ObjectFitComputedValue, OffsetPositionValue, OffsetRotateValue, OutlineStyleValue,
    OverflowWrapValue, PageBreakValue, PointerEventsValue, QuotesComputedValue, ResizeValue, ScrollPadding,
    ScrollbarGutterComputedValue, ScrollbarWidthComputedValue, ShapeOutsideComputedValue, StyleSystem, TabSizeValue,
    TableLayoutValue, TextAlignLastValue, TextAlignValue, TextDecorationLineValue, TextDecorationStyleValue,
    TextDecorationThicknessValue, TextEmphasisPositionValue, TextEmphasisStyleValue, TextGroupAlignValue,
    TextJustifyValue, TextOverflowValue, TextShadowComputedValue, TextTransformValue, TouchActionValue,
    TransformStyleValue, UnicodeBidiValue, UserSelectValue, VerticalAlignValue, WillChangeValue, WordBreakValue,
    WritingModeValue, ZIndexValue,
};

use super::{
    DomMutation, apply_remove_style, apply_style_property, computed_style_cache::chase_gcs_id_rename,
    computed_style_cache::record_gcs_id_rename, find_by_selector,
};

/// `getComputedStyle(el).getPropertyValue(prop)` 的 host 实现：解析 html → 收集 `<style>`（+
/// color-scheme meta）→ 计算样式（UA 默认 builtin via `ua_default_display`，故 `<div>` 等的
/// display 无须外链 UA stylesheet）→ 序列化查询属性。供 `__zw_get_computed_style` 回调 → shim
/// `getComputedStyle`。
///
/// **覆盖范围**：`display`/`position`/`visibility`/`opacity`（visibility/hidden 检查 + position
/// 查询主导用例）+ 颜色族（color/background-color/border-*-color/outline-color）。其余属性返 ''。
///
/// **限制**：外链 `<link>` CSS 不在 dom_html snapshot 内（snapshot 限制，同 gBCR）。**每次调用
/// 重跑 parse+cascade**——作为无缓存的参考实现；生产回调 `__zw_get_computed_style` 用
/// [`compute_document_styles`] + [`lookup_computed_property`] 配 per-snapshot 缓存复用 (doc, styles)。
pub fn computed_style_property(html: &str, selector: &str, prop: &str) -> String {
    let (doc, styles) = compute_document_styles(html);
    lookup_computed_property(&doc, &styles, selector, prop)
}

/// k210：quirks 感知变体——与 [`computed_style_property`] 同管线，但解析后按
/// `markup` 头部 DOCTYPE 推导并设置文档 quirks 模式（[`zero_dom::quirks_mode_from_markup`]）。
/// 供 iframe-doc gCS 重放通道（`__zw_iframe_computed_style` 第 5 参）：M-world iframe
/// 子文档由 shim 写入流/srcdoc markup 独立重放解析，quirks 语料的差分断言依赖重放
/// 解析与 live 文档同模式（主路径 `parse_html` 恒 NoQuirks，推导只能由调用方补旗标）。
/// `markup` 空串（about:blank 形）→ NoQuirks，与旧行为一致。
pub fn computed_style_property_with_mode(html: &str, selector: &str, prop: &str, markup: &str) -> String {
    computed_style_property_with_mode_and_css(html, selector, prop, markup, "")
}

/// 同 [`computed_style_property_with_mode`]，额外注入外部样式表文本（iframe 子文档
/// 外链 `<link rel=stylesheet>` 的取回结果）；让 iframe 作用域 gCS 读取外链规则。
pub fn computed_style_property_with_mode_and_css(
    html: &str,
    selector: &str,
    prop: &str,
    markup: &str,
    css: &str,
) -> String {
    let mut doc = parse_html(html);
    doc.set_quirks_mode(zero_dom::quirks_mode_from_markup(markup));
    let (styles, _) = compute_styles_for_doc(&doc, css);
    lookup_computed_property(&doc, &styles, selector, prop)
}

/// 解析 html 并计算全文档样式，返回 `(Document, NodeId→ComputedStyle)`。供 getComputedStyle
/// 回调的 per-snapshot 缓存：html 未变时复用此结果，避免每次属性查询重跑 parse+cascade
/// （O(文档) + O(规则×节点)）。viewport 取 pending 视图布局 viewport 真值
///（g49：[`super::computed_style_cache::gcs_viewport_dims`]，未接线回落 1280×800）。
pub fn compute_document_styles(html: &str) -> (Document, HashMap<NodeId, ComputedStyle>) {
    let doc = parse_html(html);
    // 纯快照路径：外部 CSS 恒空串（无 ambient 状态——WPT/测试语义不变；页面快照路径
    // 走 with_cached_document_styles → css 变体显式注入）。
    let (styles, _) = compute_styles_for_doc(&doc, "");
    (doc, styles)
}

thread_local! {
    /// t-g2b impl-005：跨代持久 [`StyleSystem`] 实例槽。旧实现每代 `StyleSystem::new()`
    /// 冷启动，CascadeCache（声明组合→级联结果缓存）每代清零；`:has()` 页任何非空
    /// changed 代都走全文档 compute，每元素 cascade 匹配全部付冷缓存常数（真站成本
    /// 主项）。实例持久化后 CascadeCache 跨代/跨文档命中——语义安全由键完整性保证：
    /// 键为六源声明组合完整比对（不含 NodeId、不含代数，样式表变化本身就在键里；
    /// style-system CascadeCache 文档注释「跨帧/跨文档保留正确」）；环境态每 compute
    /// 入口重推导/重置（registered_properties/font_feature_values 无条件重建、
    /// document_color_scheme_dark 每入口重扫、root metrics 重置、set_viewport 每入口
    /// 调用）。`clear_generation_cache` 同步清槽：页面导航/沙盒重注册复位冷启动。
    pub(super) static PERSISTED_STYLE_SYSTEM: std::cell::RefCell<Option<StyleSystem>> = const { std::cell::RefCell::new(None) };
}

/// 取走持久实例（槽空则冷启动新实例）。调用方 compute 完成后须经 [`stash_style_system`]
/// 归还——两函数在每次 compute 调用边界成对，handle 视图/代际槽交替调用安全。
pub(super) fn take_persisted_style_system() -> StyleSystem {
    PERSISTED_STYLE_SYSTEM
        .with(|slot| slot.borrow_mut().take())
        .unwrap_or_default()
}

/// 归还 compute 完成的 [`StyleSystem`] 实例（保留 CascadeCache 等跨代缓存）。
pub(super) fn stash_style_system(sys: StyleSystem) {
    PERSISTED_STYLE_SYSTEM.with(|slot| *slot.borrow_mut() = Some(sys));
}

/// [`compute_document_styles`] 的共享尾部：收集 `<style>` 表并计算样式（viewport 取
/// pending 视图布局 viewport 真值，g49 前恒 1280×800）。
/// 供纯快照路径与 inline-style override 路径复用。`css` = 外部样式表文本（P9-9：与布局
/// 管线同源注入；纯路径传空串）。返回 `(styles, sheets)`——sheets 随级联一并产出，供
/// 代际槽缓存复用（全量兜底免二次 parse）。s161：handle 视图（动态元素 gCS 通道，
/// [`super::computed_style_cache::computed_style_by_handle`]）共用。
pub(super) fn compute_styles_for_doc(
    doc: &Document,
    css: &str,
) -> (HashMap<NodeId, ComputedStyle>, Vec<zero_css_parser::Stylesheet>) {
    let (styles, sheets, _) = compute_styles_for_doc_full(doc, css);
    (styles, sheets)
}

/// 同 [`compute_styles_for_doc`] 但一并返回 shadow 作用域表与样式表列表，供 handle 视图槽
/// 保存并在链式增量重算时复用。
pub(super) fn compute_styles_for_doc_full(
    doc: &Document,
    css: &str,
) -> (
    HashMap<NodeId, ComputedStyle>,
    Vec<zero_css_parser::Stylesheet>,
    Vec<zero_style_system::ShadowScopeStylesheets>,
) {
    // t-g2b impl-010：级联段细分诊断（ZW_INNERTEXT_STAGE_MS 门控，OnceLock 边界
    // 快照）。g30 live 定谳 cascade 段 6.6-7.5s 为主项、css_bytes=6.6MB（本地 3.4MB
    // 档 debug 23s 复现）——细分 memo（external sheet 命中克隆/未命中解析+克隆）/
    // collect（<style> 收集+合并）/ match（persisted StyleSystem 全量级联）三段。
    static CS_DIAG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let diag = CS_DIAG.get_or_init(|| std::env::var("ZW_INNERTEXT_STAGE_MS").is_ok());
    let t_all = std::time::Instant::now();
    // 设 viewport（length/% 解析需要）。g49：pending 视图布局 viewport 真值——与渲染
    // 管线/shim innerWidth 同源，未接线宿主回落 1280×800（gcs_viewport_dims）。
    let (vw, vh) = super::computed_style_cache::gcs_viewport_dims();
    // 外部表经记忆化（R5107）：全量兜底路径每代重建，同 css 文本免重复 parse。
    let parsed = super::computed_style_cache::memoized_external_sheet(css);
    let t_memo = t_all.elapsed();
    let sheets = crate::pipeline::collect_stylesheets_with_parsed_external(doc, css, parsed, (vw, vh));
    let t_collect = t_all.elapsed() - t_memo;
    // impl-005：持久实例（暖 CascadeCache 跨代命中）替代每代冷启动。
    let mut sys = take_persisted_style_system();
    sys.set_viewport(vw, vh);
    // impl-010 keyed skip: css fingerprint epoch note -- external css text change
    // (folded with sheet count) clears the skip table (rule-set epoch).
    let uh_fp = {
        let mut h: u64 = 0xcbf2_1b31_9936_2625;
        for b in css.as_bytes() {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        h ^ (sheets.len() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
    };
    sys.uh_note_css_epoch(uh_fp);
    // 刀 L1-measure：当前全量级联的 css epoch 指纹发布（布局侧 measure 内容缓存的
    // css 分量键——css 文本变更 ⇒ epoch 变更 ⇒ 缓存键失效，字体等级联产物变更无
    // 损覆盖）。
    zero_style_system::LAST_CASCADE_CSS_EPOCH.store(uh_fp, std::sync::atomic::Ordering::Relaxed);
    // 刀 L-a：全量级联 → 布局侧子树哈希缓存整体重建语义发布（增量维护的全量臂）。
    zero_style_system::publish_cascade_changed_full();
    // s168（html-semantics M2）：shadow 作用域在场 → per-scope 全量级联（CSS
    // Scoping：shadow 表只作用本树）。k131：scopes 全集 = 外链条目 + 文档 shadow
    // 树内联 `<style>`（[`collect_all_shadow_scopes`]）——此前只接外链条目，
    // declarative 内联表在判读面整体缺位。无 shadow 树 `compute_styles` 逐位一致
    // ——纯 light 页零开销。本函数是静态/handle 视图/全量兜底三通道共汇点，一处
    // 融合全覆盖。
    let shadow_entries = super::computed_style_cache::active_shadow_css_entries();
    let t0 = std::time::Instant::now();
    let scopes = crate::pipeline::collect_all_shadow_scopes(doc, &shadow_entries, css);
    let styles = if scopes.is_empty() {
        sys.compute_styles(doc, &sheets)
    } else {
        sys.compute_styles_with_shadow(doc, &sheets, &scopes)
    };
    let t_match = t0.elapsed();
    // k157：shadow 作用域 @keyframes 喂入 cssa 咨询面（注册站字面化）——
    // 断点1 gCS 面：shadow `<style>` 只入级联 scopes，文档级 sheets 喂点
    //（computed_style_cache note_stylesheets 三处）不含 shadow keyframes →
    // `--anim` 名不在 cssa CLOCK → 声明式动画对 shadow 元素咨询 None 全回落
    // 级联（function-shadow-animations 判据页三键根因）。compute 后置＝
    // scope_fn_tables/custom_functions 双表新鲜（style-system lib.rs gather
    // 站）；逐 scope 字面化（tree-scoped 函数遮蔽文档同名 decoy）后注册。
    // 静态/handle 视图/全量兜底三通道共汇本函数（s168）——一处喂入全覆盖。
    // 渲染管线 clock 喂点不在本刀域（FIXME(k157+)：管线渲染 stamping 面）。
    // <https://drafts.csswg.org/css-shadow-1/#css-tree-scoped-reference>
    if !scopes.is_empty() {
        let media_ctx = zero_css_parser::media_query::MediaContext::new(vw, vh);
        // tree-scoped 同名 keyframes 合并（css-shadow-1 §css-tree-scoped-name）：
        // cssa registry 全局单名——多 scope 同名规则按块序对齐做**声明并集**
        //（各 scope 值已按本 scope 函数表字面化，并集后逐属性值正确；同名同
        // 属性冲突 last-wins；块数不等不合并回退 last-wins）。判据页三 shadow
        // 同名 --anim 属性集互异（width／--length／--untyped），无并集则单名
        // 注册互相覆盖＝仅末位 scope 属性集存活（solo 实证）。FIXME(k157+)：
        // per-scope 采样站装链求值宽刀（同名同属性冲突的真树名语义）。
        let mut merged: Vec<zero_css_parser::ast::KeyframesRule> = Vec::new();
        for scope in &scopes {
            for rule in crate::pipeline::flatten_conditional_rules(&scope.sheets, &media_ctx) {
                if let zero_css_parser::ast::Rule::Keyframes(mut kf) = rule {
                    sys.literalize_keyframes_rule(doc, Some(scope.root), &mut kf);
                    if let Some(base) = merged.iter_mut().find(|m| m.name == kf.name)
                        && base.keyframes.len() == kf.keyframes.len()
                    {
                        for (b, s) in base.keyframes.iter_mut().zip(kf.keyframes.iter()) {
                            b.declarations.extend(s.declarations.iter().cloned());
                        }
                        continue;
                    }
                    merged.push(kf);
                }
            }
        }
        if !merged.is_empty() {
            super::cssa_registry::note_keyframes_literalized(&merged);
        }
    }
    stash_style_system(sys);
    if *diag {
        let line = format!(
            "[innertext-stage] cascade memo_ms={} collect_ms={} match_ms={} sheets={} total_ms={}",
            t_memo.as_millis(),
            t_collect.as_millis(),
            t_match.as_millis(),
            sheets.len(),
            t_all.elapsed().as_millis()
        );
        eprintln!("{}", line);
        // renderer stderr 由宿主管道消费、不转发 browser stderr（实测）——补文件面
        // ZW_INNERTEXT_STAGE_FILE=<path> 供真页装载窗级联细分采集（阶段 3 归因）。
        if let Ok(path) = std::env::var("ZW_INNERTEXT_STAGE_FILE")
            && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
        {
            use std::io::Write;
            let _ = writeln!(f, "{}", line);
        }
    }
    (styles, sheets, scopes)
}

/// handle 视图链式追加时复用上一代 `styles` 做变更子树级联（样式表集未变、
/// 无 shadow 作用域由调用方保证）。
pub(super) fn compute_styles_for_doc_incremental(
    doc: &Document,
    sheets: &[zero_css_parser::Stylesheet],
    changed: &[NodeId],
    styles: &mut HashMap<NodeId, ComputedStyle>,
) {
    let (vw, vh) = super::computed_style_cache::gcs_viewport_dims();
    let mut sys = take_persisted_style_system();
    sys.set_viewport(vw, vh);
    sys.compute_styles_incremental_cached(doc, sheets, changed, styles);
    stash_style_system(sys);
}

/// t-g2b R6：innerText 批量样式记录流——子树全元素 display/visibility 一次宿主
/// 往返（baidu `query_all_tagged_list_doc` 同型：O(n) 逐元素宿主读出循环，learning
/// #26 trap 域成本）。与 `__zw_get_computed_style` 消费**同一** (doc, styles) 源与
/// 同一序列化函数，且镜像其四层覆盖 consult（query_style_override → js_anim →
/// transition → cssa，含 transition before-change style 观测登记）——批量值与逐元素
/// 查询在级联与动画/过渡覆盖面上逐位一致。记录 `sel\x1fdisplay\x1fvisibility\x1fwhite-space\x1ftext-transform`、
/// `|` 连接（两分隔符均不出现在
/// 引擎生成的唯一选择器中——query_all_tagged 同约定）。white-space/text-transform
/// 两列为刀94/95（CSS white-space 折叠 / text-transform 变换，main 侧 innerText
/// 管线）融合扩展：收集器 white-space/text-transform 生效值判定消费 computed
///（级联含继承），批量命中对象须携带同源端值——同一 gcs_consult 四层覆盖链
///（inline style override 站生效）。sibling 上下文传 None：仅
/// left/top/right/bottom 的 calc 树计数消费 sibling（CSS Values 5 §tree-counting），
/// display/visibility 无依赖。限定 light 子树：ShadowRoot 不属宿主 childNodes
///（DOM §4.2 attachShadow），template 内容不属 light 树（HTML §4.12 template
/// contents），两者不下行；synthetic 伪元素替身不属文档树（CSS Pseudo-Elements
/// §1），跳过。style 缺失/元素不可寻址（detached）的记录以空 display/visibility
/// 发出——shim 侧按「无法判定 → 保守包含」同语义消费。
///
/// t-g2b impl-009：`ctx` 供循环内 [`super::unique_selector_for_node_cached`]——
/// 无 memo 版唯一性门每元素 `query_selector_all` 全文档扫描是 O(n²)（8.5k 元素页
/// 单次调用秒级，g28 live 定谳 5.9-6.5s 主项）；cached 变体 DocUniqIndex 每代一次
/// O(n) 走查 + O(1) 门查 + (视图代, node) memo，v16/t-p126 worker handle 物化通道
/// 同型先例。bulk 遍历内 doc 与代际恒定 ⇒ ctx 五元组稳定，memo/索引键有效；输出
/// 与无 memo 版逐位一致（part94 三形态 parity 钉面 + p115 画像 wire_len 断言）。
pub(super) fn innertext_bulk_styles_doc(
    doc: &Document,
    styles: &std::collections::HashMap<NodeId, ComputedStyle>,
    root_sel: &str,
    ctx: crate::js_dom_bridge::UniqSelCtx,
) -> String {
    let Some(root) = super::find_by_selector(doc, root_sel) else {
        return String::new();
    };
    let mut out = String::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        let Some(data) = doc.get(node) else { continue };
        if data.synthetic {
            continue;
        }
        let NodeKind::Element(el) = &data.kind else {
            // ShadowRoot / DocumentFragment（template contents 等）不下行——非 light 子树。
            continue;
        };
        if el.local_name() == "template" {
            continue;
        }
        let sel = super::unique_selector_for_node_cached(doc, ctx, node).unwrap_or_default();
        if !sel.is_empty() {
            // 逐元素 gCS 四层 consult 镜像（`__zw_get_computed_style` 顶部
            // query_style_override → cache-hit/miss 臂 js_anim → transition → cssa
            // → 级联 serialize，callbacks.rs 同序）：任一覆盖命中即整体替代该属性，
            // 与逐元素查询逐位一致（动画/过渡进行中 display/visibility 批量值 =
            // 插值覆盖值，非级联端值）。sibling 传 None：本通道仅 display/visibility，
            // 无 calc tree-counting 消费（CSS Values 5 §tree-counting 仅 left/top/
            // right/bottom 分支）。cssa 传父 computed（'inherit' 端点解析源，miss 臂
            // 同款——批量基样式来自共享汇点即「新算基样式」语义）。
            // OPTIMIZATION: 借用而非克隆父 computed——子树逐元素克隆整个
            // ComputedStyle 是可测开销（g22 live 短批量调用 +36%），共享借用
            // 与下方 styles.get(&node) 同域共存（learning #10 大对象优先借用）。
            let parent_style = doc.parent_node(node).and_then(|pid| styles.get(&pid));
            let gcs_consult =
                |sel: &str, prop: &str, style: &ComputedStyle, parent: Option<&ComputedStyle>| -> Option<String> {
                    if let Some(v) = super::computed_style_cache::query_style_override(sel, prop) {
                        return Some(v);
                    }
                    if let Some(v) = super::js_anim_registry::query_override_for_sel(sel, prop, style, parent, None) {
                        return Some(v);
                    }
                    if let Some(v) = super::transition_registry::query_override_for_sel(sel, prop, style, None) {
                        return Some(v);
                    }
                    if let Some(v) = super::cssa_registry::query_override_for_sel(sel, prop, style, parent, None) {
                        return Some(v);
                    }
                    None
                };
            let (display, visibility, white_space, text_transform) =
                styles
                    .get(&node)
                    .map_or((String::new(), String::new(), String::new(), String::new()), |style| {
                        // transition before-change style 观测链——与逐元素 miss 臂同序同源
                        //（每元素一次、prop 无关；css-transitions §2）：bulk 读与 base 上
                        // innerText 逐元素 gCS 遍历产生同一登记序列，后续过渡的前值观测
                        // 不因批量通道缺席。
                        if let Some(prev) =
                            super::transition_registry::peek_last_style(super::transition_registry::World::Gen, &sel)
                        {
                            super::transition_registry::register_from_style_change_with_styles(
                                super::transition_registry::World::Gen,
                                &sel,
                                &prev,
                                style,
                                doc,
                                node,
                                styles,
                            );
                        }
                        super::transition_registry::store_last_style(
                            super::transition_registry::World::Gen,
                            &sel,
                            style,
                        );
                        (
                            gcs_consult(&sel, "display", style, parent_style)
                                .unwrap_or_else(|| serialize_computed_property_with_sibling(style, "display", None)),
                            gcs_consult(&sel, "visibility", style, parent_style)
                                .unwrap_or_else(|| serialize_computed_property_with_sibling(style, "visibility", None)),
                            // 刀94/95 融合扩展（见函数头注）：white-space / text-transform 端值
                            // 同链 consult——不可动画属性，覆盖面实际只 query_style_override
                            //（inline style 变更后批量值同步）与级联端值两臂在位。
                            gcs_consult(&sel, "white-space", style, parent_style).unwrap_or_else(|| {
                                serialize_computed_property_with_sibling(style, "white-space", None)
                            }),
                            gcs_consult(&sel, "text-transform", style, parent_style).unwrap_or_else(|| {
                                serialize_computed_property_with_sibling(style, "text-transform", None)
                            }),
                        )
                    });
            if !out.is_empty() {
                out.push('|');
            }
            out.push_str(&sel);
            out.push('\x1f');
            out.push_str(&display);
            out.push('\x1f');
            out.push_str(&visibility);
            out.push('\x1f');
            out.push_str(&white_space);
            out.push('\x1f');
            out.push_str(&text_transform);
        }
        for &child in &data.children {
            stack.push(child);
        }
    }
    out
}

/// R3030：把 `mutations` 中影响元素 inline `style` 的子集顺序应用到 parsed `doc` 的匹配节点，
/// 使 getComputedStyle 在 render apply 前（snapshot 仍 stale）即反映脚本内的 inline style 变更。
///
/// 覆盖四类 mutation（与 render 路径 `apply_dom_mutations` 语义一致）：`SetStyle`/`RemoveStyle`
///（per-property 增删）+ `SetAttr`/`RemoveAttr` 且 name 归一为 `style`（`el.style.cssText=` 整体替换）。
/// **latest-wins 由顺序 apply 自然实现**——后 apply 覆盖先 apply（merge_style_property 按 prop_key
/// 去重、SetAttr style 整体覆盖），与 render 路径同序列应用结果逐位一致。handle-based 变体
///（`SetStyleOnHandle` 等）跳过：其 handle 元素未 append 前不在 snapshot 内，`find_by_selector`
/// 不命中 → 无效果，与 gCS 仅对 live-DOM 元素（有 selector）查询的契约一致。
/// 返回本次实际 apply 到的 `NodeId` 列表（含重复；调用方去重后作增量 cascade 的
/// 变更集）。四类 apply 均幂等（同 prop/attr 重复 apply 结果不变）——对已 apply 过
/// 旧批次的 doc 重放累积队列安全，latest-wins 由顺序 apply 保持。
///
/// 刀k436：id 改名追链——章键（`__zwSelector` 冻结形）在本代际内恒定，同批前序或
/// 跨调用前序的 SetAttr(id) 落盘后元素 canonical sel 已换 `#新id`，后续同章键
/// attr/style 突变直查落空 → 静默 skip（authoritative applier 的 R45 批内追链 +
/// s80 跨批 journal 在本增量通道的对偶缺口；id-attribute「CSS association is via
/// the new ID」第二案 second-rename suffix 丢失根因）。直查 miss 时沿
/// [`super::computed_style_cache::chase_gcs_id_rename`] 追链；SetAttr(id) 落盘即
/// 记账（推导与 authoritative 侧一致：新键 = `#新值`）。
pub(super) fn apply_inline_style_overrides(doc: &mut Document, mutations: &[DomMutation]) -> Vec<NodeId> {
    let mut changed = Vec::new();
    for m in mutations {
        match m {
            DomMutation::SetStyle {
                selector,
                property,
                value,
            } => {
                if let Some(node) = find_by_selector(doc, selector).or_else(|| chase_gcs_id_rename(doc, selector)) {
                    apply_style_property(doc, node, property, value);
                    changed.push(node);
                }
            }
            DomMutation::RemoveStyle { selector, property } => {
                if let Some(node) = find_by_selector(doc, selector).or_else(|| chase_gcs_id_rename(doc, selector)) {
                    apply_remove_style(doc, node, property);
                    changed.push(node);
                }
            }
            // R34xx：SetAttr/RemoveAttr 泛化应用（含 style——canvas setAttribute('width',
            // '100.999') 后 getComputedStyle 须读到新属性：2d.canvas.host.size.attributes.
            // setAttribute.*；旧仅 style 属性应用，canvas 固有尺寸读 stale 快照 50px）。
            DomMutation::SetAttr { selector, name, value } => {
                if let Some(node) = find_by_selector(doc, selector).or_else(|| chase_gcs_id_rename(doc, selector)) {
                    doc.set_attribute(node, name, value);
                    // 刀k436：id 落盘记账（空值=注销不记；新键同旧键不记——直查已命中）。
                    if name.eq_ignore_ascii_case("id") && !value.is_empty() {
                        record_gcs_id_rename(selector, &format!("#{value}"));
                    }
                    changed.push(node);
                }
            }
            DomMutation::RemoveAttr { selector, name } => {
                if let Some(node) = find_by_selector(doc, selector).or_else(|| chase_gcs_id_rename(doc, selector)) {
                    doc.remove_attribute(node, name);
                    changed.push(node);
                }
            }
            _ => {}
        }
    }
    changed
}

/// R3030：`compute_document_styles` 的动态 inline-style override 变体——parse snapshot 后先把
/// pending inline style mutation 顺序 apply 到 parsed doc，再 cascade。闭合 getComputedStyle
/// 读 stale snapshot 的「动态样式正确性」缺口：`el.style.color='red'; getComputedStyle(el).color`
/// 旧返快照旧值（render apply 前），现返经完整 cascade 的计算值（`rgb(255, 0, 0)`），与真实浏览器
/// getComputedStyle 返 computed-value 语义一致（length/em/rem/vw 经 style-system 解析为 px，
/// %/auto 保留为计算值——同 [`serialize_computed_property`] 既有 documented 限制）。
pub fn compute_document_styles_with_inline_overrides(
    html: &str,
    mutations: &[DomMutation],
) -> (Document, HashMap<NodeId, ComputedStyle>) {
    let (doc, styles, _) = compute_document_styles_with_inline_overrides_css(html, mutations, "");
    (doc, styles)
}

/// P9-9：上函数的外部 CSS 注入变体（代际缓存全量兜底专用）——`css` = 当前代外部
/// 样式表文本（[`super::computed_style_cache::active_external_css`]），与布局管线
/// `session.css` 同源。返回 sheets 供代际槽随 (doc, styles) 一并缓存（免二次 parse）。
pub(super) fn compute_document_styles_with_inline_overrides_css(
    html: &str,
    mutations: &[DomMutation],
    css: &str,
) -> (
    Document,
    HashMap<NodeId, ComputedStyle>,
    Vec<zero_css_parser::Stylesheet>,
) {
    // t-g2b impl-010：换代臂分段诊断——ZW_INNERTEXT_STAGE_MS 门控（OnceLock 边界
    // 快照，learning #9 稳定开关禁热路径逐次 getenv），行为零变化；g30 live 分段
    // 归因后按需保留为诊断设施或摘除。
    static STAGE_DIAG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let diag = STAGE_DIAG.get_or_init(|| std::env::var("ZW_INNERTEXT_STAGE_MS").is_ok());
    let t_all = std::time::Instant::now();
    let mut doc = parse_html(html);
    let t_parse = t_all.elapsed();
    // s165：树/文本级变异并入权威 applier 全量重放（旧 attr/style 四类子集对动态
    // 插入/移除失明——meta color-scheme 语料 insert/remove 钉死）。队列契约：快照
    // html 未含 pending 队列效果（drain 时重序列化换代、队列清空重长），故全队列
    // 重放无重复插入；handle 链批内自洽，跨批引用同 handle 视图边界（miss 跳过）。
    // Err = 批内失配（已 apply 前缀保留），视图近似不掩盖真 bug。
    let mut nodes: HashMap<String, NodeId> = HashMap::new();
    // 刀k436：全量重放批内 id 改名 journal 并入槽 journal——R45 批内追链保本批
    // 可解析，批内 s80 记账（链键 = R45 改写后键，追链逐跳重验）供后续增量 suffix
    // 同章键突变追链（重建后 suffix 落空面）。
    let mut k436_renames: HashMap<String, String> = HashMap::new();
    super::apply_dom_mutations_view(&mut doc, mutations, &mut nodes, Some(&mut k436_renames));
    super::computed_style_cache::merge_gcs_id_renames(k436_renames);
    let t_apply = t_all.elapsed() - t_parse;
    let t0 = std::time::Instant::now();
    let (mut styles, sheets) = compute_styles_for_doc(&doc, css);
    let t_cascade = t0.elapsed();
    apply_intrinsic_size_overrides(&doc, &mut styles);
    if *diag {
        eprintln!(
            "[innertext-stage] full parse_ms={} apply_ms={} cascade_ms={} total_ms={} nodes={} muts={} css_bytes={}",
            t_parse.as_millis(),
            t_apply.as_millis(),
            t_cascade.as_millis(),
            t_all.elapsed().as_millis(),
            doc.node_count(),
            mutations.len(),
            css.len()
        );
    }
    (doc, styles, sheets)
}

/// R34xx + media-elements M3 扩批 XXXVII：canvas/video 固有尺寸 → 计算样式 auto 侧
/// 覆盖。全量与增量（t6）两路共用；仅覆盖仍为 auto 的侧，幂等可重复执行。
pub(super) fn apply_intrinsic_size_overrides(doc: &Document, styles: &mut HashMap<NodeId, ComputedStyle>) {
    // R34xx：canvas 固有尺寸（width/height 内容属性，rules for parsing non-negative
    // integers 前导数字）→ 计算样式 auto 侧覆盖——getComputedStyle(canvas).width ===
    // "100px"（2d.canvas.host.size.attributes.parse.*：'100.999' → 100、'0x100' → 0、
    // '100e1' → 100；无属性 → 300/150）。与 layout 的 replaced sizing 同源语义。
    for canvas_id in doc.get_elements_by_tag_name("canvas") {
        if let Some(style) = styles.get_mut(&canvas_id) {
            if matches!(style.width, LengthValue::Auto)
                && let Some(w) = parse_nonnegative_int_attr(doc.get_attribute(canvas_id, "width"))
            {
                style.width = LengthValue::Px(w.into());
            }
            if matches!(style.height, LengthValue::Auto)
                && let Some(h) = parse_nonnegative_int_attr(doc.get_attribute(canvas_id, "height"))
            {
                style.height = LengthValue::Px(h.into());
            }
        }
    }
    // media-elements M3 扩批 XXXVII：video 固有尺寸面（HTML §4.8.11 video 尺寸属性 +
    // css-images-3 §5.1 default object size 300×150——Chromium getComputedStyle(video)
    // 形态：双 auto → 300×150；width 属性单给 → height 落 default 150；height 单给 →
    // width 落 default 300；显式 CSS 尺寸不覆盖）。与 canvas 分支同形——静态属性面；
    // 解码后真值（loadedmetadata 后的 320×240 等）不走此路径（computed-style 路径无
    // img_intrinsic 解码尺寸源）。
    // 刀k456：属性解析换 dimension 语义（rendering.html#maps-to-the-dimension-property
    // 计分面——`200.25` → 200.25px、`200%` → 200%、`+200`/`-0` 等非法形态回落缺省
    // 300×150）。valid 形态下 presentational hint（author origin）先压本旁路，此臂
    // 只补 hint 未覆盖面。canvas 分支不动（2d.host.size.attributes.parse 钉面 =
    // rules for parsing non-negative integers 语义）。
    for video_id in doc.get_elements_by_tag_name("video") {
        if let Some(style) = styles.get_mut(&video_id) {
            let w_attr = matches!(style.width, LengthValue::Auto)
                .then(|| {
                    doc.get_attribute(video_id, "width")
                        .and_then(|v| zero_style_system::parse_html_dimension(&v))
                })
                .flatten();
            let h_attr = matches!(style.height, LengthValue::Auto)
                .then(|| {
                    doc.get_attribute(video_id, "height")
                        .and_then(|v| zero_style_system::parse_html_dimension(&v))
                })
                .flatten();
            if let Some((w, pct)) = w_attr {
                style.width = if pct {
                    LengthValue::Percentage(w)
                } else {
                    LengthValue::Px(w)
                };
            }
            if let Some((h, pct)) = h_attr {
                style.height = if pct {
                    LengthValue::Percentage(h)
                } else {
                    LengthValue::Px(h)
                };
            }
            // default object size：仅补仍为 auto 的维（任一属性缺席/非法 → 该维落 300/150）。
            if matches!(style.width, LengthValue::Auto) {
                style.width = LengthValue::Px(300.0);
            }
            if matches!(style.height, LengthValue::Auto) {
                style.height = LengthValue::Px(150.0);
            }
        }
    }
}

/// R34xx：非负整数解析（spec "rules for parsing non-negative integers"：可选前导
/// '+'，前导 ASCII 数字，余忽略；空 → None。'100.999' → 100、'0x100' → 0、
/// '+100' → 100、'100e1' → 100）。
fn parse_nonnegative_int_attr(attr: Option<String>) -> Option<f32> {
    let binding = attr?;
    let s = binding.trim();
    let s = s.strip_prefix('+').unwrap_or(s);
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<f32>().ok()
}

/// 在已计算的 `(doc, styles)` 上按选择器查询单个属性并序列化。缓存命中路径仅此步
/// （find_by_selector + HashMap lookup + serialize，O(节点)）。
pub fn lookup_computed_property(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    selector: &str,
    prop: &str,
) -> String {
    let Some(node) = find_by_selector(doc, selector) else {
        return String::new();
    };
    let Some(style) = styles.get(&node) else {
        return String::new();
    };
    serialize_computed_property_with_sibling(style, prop, Some(zero_style_system::sibling_position(doc, node)))
}

// k383⑭ bin 指纹（gCS display 串棱消费＝grid-lanes 域回读原词；#[used] 防 DCE）。
#[used]
#[allow(dead_code)]
static K38314_GCS_LANES_FACE: [u8; 26] = *b"ZW-K38314-GCS-LANES-ARM-01";

/// 把 [`ComputedStyle`] 的单个属性序列化为 CSS 字符串（kebab-case 属性名）。覆盖：
/// display/position/visibility/opacity + 颜色族（color/background-color/border-*-color/outline-color）
/// + 长度族（width/height/min-max/margin/padding/border-*-width/border-*-radius/outline-width/
///   font-size/top/right/bottom/left/gap/letter-spacing/word-spacing/text-indent 等，经
///   [`length_to_css`]）+ 关键字/枚举族（float/clear/box-sizing/overflow-x·y/text-align/
///   white-space/font-weight/font-style/line-height/z-index/cursor/text-transform/text-overflow/
///   direction/border-collapse/table-layout/caption-side/border-*-style/outline-style）+ 复合/列表族
///   （font-family/flex-direction/wrap/justify-content/align-items/align-self/writing-mode/object-fit/
///   isolation/mix-blend-mode/pointer-events/user-select/list-style-type·position）+ 数值族
///   （flex-grow/flex-shrink/order/flex-basis/aspect-ratio）+ Transforms（transform 函数列表 /
///   transform-origin 两长度 / transform-style / backface-visibility / perspective /
///   perspective-origin）+ contain（关键字 / 位掩码组合）+ filter（函数列表）+ will-change（列表）
///   + clip-path（basic-shape 函数）+ content（生成内容）+ background 簇（position/size/repeat 多层）。未覆盖属性返 ''。
///
/// **长度族返回计算值**（非 used 值）：`compute_styles` 已把 em/rem/vw/vh/非 % calc 解析为 Px，
/// 故 px 指定值与 real browser getComputedStyle 精确一致；百分比/auto 保留为 `N%`/`auto`
///（real browser 对 width/height/margin 等 geometric 属性返 used 值——需 layout 解析百分比，
/// 此处无 layout 故返计算值；对 font-size/border-radius/gap/letter-spacing 等非 geometric 属性
/// 与 real browser 一致）。
pub fn serialize_computed_property(style: &ComputedStyle, prop: &str) -> String {
    serialize_computed_property_with_sibling(style, prop, None)
}

/// [`serialize_computed_property`] sibling ctx 变体（CSS Values 5 §tree-counting，
/// g19）：inset 槽含 sibling-index()/sibling-count() 叶的 Calc 树以注入 ctx 求值
/// 串化——tree-counting 页 `left: calc(10% + 100px * sibling-index())` →
/// k133（CSSOM-1 §dom-window-getcomputedstyle 第二参）：伪元素计算样式读取——
/// 从 originating element 的伪元素存储槽取对应伪样式并 serialize 属性。
/// k136：`::first-line`/`::first-letter` 存储槽接线（此前 None 本体回落）＋异种
/// 槽表（`other_pseudos`，exact-key 查表——`highlight(name)` 函数形按全形键，
/// 实参不匹配 = 槽 miss 本体回落）。槽存在但调用方指定的属性未实现序列化时由
/// 既有 serialize 路径裁决。
/// `pseudo` 为归一化小写名（不带冒号前缀）。
pub fn serialize_pseudo_element_property(
    style: &ComputedStyle,
    pseudo: &str,
    prop: &str,
    sibling: Option<(u64, u64)>,
) -> Option<String> {
    let ps = match pseudo {
        "before" => style.before_pseudo.as_deref(),
        "after" => style.after_pseudo.as_deref(),
        "marker" => style.marker_pseudo.as_deref(),
        "placeholder" => style.placeholder_pseudo.as_deref(),
        "selection" => style.selection_pseudo.as_deref(),
        // k136：first-line/first-letter 存储槽（style-system compute helpers；
        // part 通道 k136 plumbing 后 `::part(x)::first-line` 形可存）。
        "first-line" => style.first_line_pseudo.as_deref(),
        "first-letter" => style.first_letter_pseudo.as_deref(),
        // k136：异种槽表 exact-key 查表（键归一形同 style-system 检索键——静态名
        // 裸键、`highlight(name)` 全形；miss = 本体回落，css-pseudo-4 §2 无规则
        // 伪元素读形与 originating 元素一致）。
        other => style
            .other_pseudos
            .as_deref()
            .and_then(|slots| slots.iter().find(|(k, _)| k.as_ref() == other))
            .map(|(_, s)| s.as_ref()),
    };
    // 槽 miss（伪元素无匹配规则/未触发计算）→ originating 元素自身计算值：
    // css-pseudo-4 §2 伪元素样式依 originating element 上下文成立，无规则时 gCS
    // 第二参读形与元素自身一致（Chrome 同形）。k133 判读回退对齐：values 域
    // attr-pseudo-elem-invalidation/random-computed 第三参读形键依赖此宽容面
    //（旧 shim 丢弃第三参＝恒元素自身）。k136 异种槽表 miss 同口径（本体回落）。
    Some(match ps {
        Some(slot) => serialize_computed_property_with_sibling(slot, prop, sibling),
        None => serialize_computed_property_with_sibling(style, prop, sibling),
    })
}

/// k136（CSSOM-1 §dom-window-getcomputedstyle 第二参归一 × css-pseudo-4
/// §highlight-selectors）：gCS 第二参归一——legacy 单冒号双冒号同剥（cssom-1
/// 参数归一口径，k133 既有），名单内名直通；`highlight(<arg>)` 函数形按实参
/// 归一（trim 外围空白＋CSS escape 解码＋小写）产出全形检索键（与 style-system
/// 页扫描检索键同形——读形 `::highlight( n\61me )` → 检索键 `highlight(name)`，
/// getComputedStyle-pseudo-with-argument 五别名形 driving）。名单外/残缺形
/// → None（调用方按无第三参处理＝本体回落；`length` 断言面 shim 侧恒 0，
/// 非法形语义空洞等价）。高亮名大小写：解析器 Functional 臂实参 ascii_lowercase
/// 归一（同口径），读形同步小写——真实浏览器 case-sensitive（FIXME 近似，解析
/// 侧既有口径）。
pub fn normalize_pseudo_element_arg(raw: &str) -> Option<String> {
    let lc = raw.to_ascii_lowercase();
    let name = lc.strip_prefix("::").or_else(|| lc.strip_prefix(':')).unwrap_or(&lc);
    match name {
        "before"
        | "after"
        | "marker"
        | "placeholder"
        | "selection"
        | "first-line"
        | "first-letter"
        | "backdrop"
        | "details-content"
        | "file-selector-button"
        | "grammar-error"
        | "search-text"
        | "spelling-error"
        | "target-text" => Some(name.to_string()),
        n if n.starts_with("highlight(") => {
            // CSSOM API 语法容忍无闭合括号（`::highlight(name\t` 可解析形，
            // getComputedStyle-pseudo-with-argument parsable 名单）；实参须为
            // <ident-name>（css-pseudo-4 §highlight-selectors——`::highlight(1)`/
            // `::highlight($)` nonParsable 名单钉面，非 ident 实参拒）。
            let inner = n.strip_prefix("highlight(")?;
            let inner = inner.strip_suffix(')').unwrap_or(inner);
            let trimmed = inner.trim();
            if trimmed.is_empty() {
                return None;
            }
            // CSS escape 解码（CSS Syntax §4.3.7，tokenizer 既有算法）——读形
            // `\61 ` 实参别名与规则侧解码 ident 同值（getComputedStyle-pseudo-
            // with-argument `n\61me` 形）。
            let decoded = zero_css_parser::Tokenizer::css_unescape(trimmed);
            let d = decoded.trim();
            if is_pseudo_arg_ident(d) {
                Some(format!("highlight({d})"))
            } else {
                None
            }
        }
        n if n.starts_with("picker(") => {
            // k509：`::picker(select)`（css-select-6 §picker；规则侧解析层实参已
            // 限定 `select`，is_functional_pseudo_element_arg_valid）。读形容忍无
            // 闭合括号（highlight 形同型）；检索键 `picker(select)` 与规则侧
            // other_pseudo_key 产出同形。实参非 `select` → None（非法形按无第三
            // 参处理＝本体回落）。
            let inner = n.strip_prefix("picker(")?;
            let inner = inner.strip_suffix(')').unwrap_or(inner);
            let d = inner.trim();
            (d == "select").then(|| "picker(select)".to_string())
        }
        _ => None,
    }
}

/// highlight 实参 `<ident-name>` 校验（CSS Syntax §4.3.3 ident 生产式最小面）：
/// 首字符 ident-start（字母/`_`/`-`/非 ASCII），余字符 ident-char（字母数字/
/// `_`/`-`/非 ASCII）。语义与 css-parser tokenizer `is_ident_start`/
/// `is_ident_char` 同源（私有关联函数不跨 crate 复用，此处最小本地镜像）；
/// 不复用本文件 [`is_css_ident`](font-family 引号判据)——该判据 ASCII-only
///（非 ASCII 字体名恒引号是既有序列化行为），highlight 实参须放行非 ASCII。
fn is_pseudo_arg_ident(s: &str) -> bool {
    let is_start = |c: char| c.is_ascii_alphabetic() || c == '_' || c == '-' || !c.is_ascii();
    let is_char = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-' || !c.is_ascii();
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if is_start(c) => {}
        _ => return false,
    }
    chars.all(is_char)
}

/// `calc(10% + 200px)`（#test 序 2）断言驱动。主通道 Calc 求值无 sibling ctx
/// fail-soft ''，其余形态委托主通道零漂移。`sibling` 由调用方（cache/gcs 线程，
/// 有 doc+node 上下文）经 [`zero_style_system::sibling_position`] 计算。
/// <https://drafts.csswg.org/css-values-5/#tree-counting>
pub fn serialize_computed_property_with_sibling(
    style: &ComputedStyle,
    prop: &str,
    sibling: Option<(u64, u64)>,
) -> String {
    if let Some((ordinal, count)) = sibling {
        let lv = match prop.trim().to_ascii_lowercase().as_str() {
            "left" => Some(&style.left),
            "top" => Some(&style.top),
            "right" => Some(&style.right),
            "bottom" => Some(&style.bottom),
            _ => None,
        };
        if let Some(LengthValue::Calc(expr)) = lv
            && zero_css_parser::values::calc_expr_has_tree_counting(expr)
        {
            let font_size_px = match &style.font_size {
                LengthValue::Px(v) => *v,
                _ => 16.0,
            };
            return calc_computed_to_css(expr, font_size_px, Some((ordinal, count))).unwrap_or_default();
        }
    }
    // k240：sibling 穿线不限于 inset 臂——`--` 注册属性计算面（RegCtx）同
    // ctx 消费（值含 tree-counting 叶才参与，其余零漂移）。
    serialize_computed_property_impl(style, prop, sibling)
}

/// JS `getComputedStyle` 读面串化（k239 分通道刀）。transform 属性 resolved
/// value 返 matrix 串（css-transforms-1：computed transform 为矩阵；Chromium
/// gCS().transform 口径——testTransformValuesCloseTo/assert_interpolation 期望
/// 侧同形驱动）；其余属性与全部内部通道（transition 端点捕获
/// [`super::transition_registry`]、animation underlying
///（animation.rs `generic_underlying_value`））经共享串化器维持函数列表
/// canonical——matrix 形端点会把 transition 插值推入 atan2 分解通道（角度回绕
/// ＋分量舍入），k239 电池 transf 103 P2F 根因即此。
/// <https://drafts.csswg.org/css-transforms-1/#serialization-of-transform>
pub(crate) fn serialize_gcs_property_with_sibling(
    style: &ComputedStyle,
    prop: &str,
    sibling: Option<(u64, u64)>,
) -> String {
    if prop.trim().eq_ignore_ascii_case("transform") {
        return transform_matrix_to_css(&style.transform);
    }
    serialize_computed_property_with_sibling(style, prop, sibling)
}

/// 动画/过渡咨询串的 gCS 读面 matrix 升形（k239 分通道刀补面）。咨询串来自
/// 插值引擎函数列表 canonical（animation.rs transform 插值臂输出）；活动过渡/
/// 动画下 Chromium gCS().transform 读数同为 resolved matrix——CSS Transitions
/// 咨询 override 直出函数列表串会与期望侧（静态声明经
/// [`serialize_gcs_property_with_sibling`] matrix face）断言不等。解析失败
///（离散切换字面等）回落原串。
/// <https://drafts.csswg.org/css-transforms-1/#serialization-of-transform>
pub(crate) fn gcs_face_transform_override(prop: &str, consult: Option<String>) -> Option<String> {
    let s = consult?;
    if !prop.trim().eq_ignore_ascii_case("transform") {
        return Some(s);
    }
    match zero_css_parser::values::parse_transform(&s) {
        Some(tv) => Some(transform_matrix_to_css(&tv)),
        None => Some(s),
    }
}

/// 未注册且链上无声明的 custom 名序列化哨兵（NUL 前缀防与合法计算值碰撞）。
/// part01 gCS 代理两读面翻译：索引访问 → `undefined`、getPropertyValue →
/// `''`（CSSOM gCS 对象对缺失 custom 名无属性——Chrome/Firefox 同形；
/// random-computed P14 `test_random_equals(computedValue, undefined)` 钉面）。
pub(crate) const ZW_CUSTOM_ABSENT: &str = "\u{0}zw-absent";

/// CSS Logical Properties 长手 → 当前 writing-mode/direction 下的物理长手名。
/// 供 gCS 读面把逻辑属性解析到物理槽（CSSOM resolved value）。
fn logical_physical_property_name(style: &ComputedStyle, prop: &str) -> Option<String> {
    let rtl = matches!(style.direction, DirectionValue::Rtl);
    let (bs, be, is, ie) = match style.writing_mode {
        WritingModeValue::HorizontalTb => (
            "top",
            "bottom",
            if rtl { "right" } else { "left" },
            if rtl { "left" } else { "right" },
        ),
        WritingModeValue::VerticalRl => (
            "right",
            "left",
            if rtl { "bottom" } else { "top" },
            if rtl { "top" } else { "bottom" },
        ),
        WritingModeValue::VerticalLr => (
            "left",
            "right",
            if rtl { "bottom" } else { "top" },
            if rtl { "top" } else { "bottom" },
        ),
    };
    let (family, axis, end) = match prop {
        "margin-block-start" => ("margin", 0, false),
        "margin-block-end" => ("margin", 0, true),
        "margin-inline-start" => ("margin", 1, false),
        "margin-inline-end" => ("margin", 1, true),
        "padding-block-start" => ("padding", 0, false),
        "padding-block-end" => ("padding", 0, true),
        "padding-inline-start" => ("padding", 1, false),
        "padding-inline-end" => ("padding", 1, true),
        "inset-block-start" => ("inset", 0, false),
        "inset-block-end" => ("inset", 0, true),
        "inset-inline-start" => ("inset", 1, false),
        "inset-inline-end" => ("inset", 1, true),
        "border-block-start-width" => ("border-width", 0, false),
        "border-block-end-width" => ("border-width", 0, true),
        "border-inline-start-width" => ("border-width", 1, false),
        "border-inline-end-width" => ("border-width", 1, true),
        "border-block-start-style" => ("border-style", 0, false),
        "border-block-end-style" => ("border-style", 0, true),
        "border-inline-start-style" => ("border-style", 1, false),
        "border-inline-end-style" => ("border-style", 1, true),
        "border-block-start-color" => ("border-color", 0, false),
        "border-block-end-color" => ("border-color", 0, true),
        "border-inline-start-color" => ("border-color", 1, false),
        "border-inline-end-color" => ("border-color", 1, true),
        _ => return None,
    };
    let side = match (axis, end) {
        (0, false) => bs,
        (0, true) => be,
        (_, false) => is,
        (_, true) => ie,
    };
    Some(match family {
        "margin" | "padding" => format!("{family}-{side}"),
        "inset" => side.to_string(),
        "border-width" | "border-style" | "border-color" => {
            let kind = &family["border-".len()..];
            format!("border-{side}-{kind}")
        }
        _ => return None,
    })
}

/// [`serialize_computed_property`] 主实现（sibling 变体委托兜底）。
fn serialize_computed_property_impl(style: &ComputedStyle, prop: &str, sibling: Option<(u64, u64)>) -> String {
    // css-variables-1：自定义属性名 case-sensitive（禁 lowercase 归一），且不经
    // kebab 属性分支——计算值 = 指定 token 流经 var() 完整替换（使用点上下文 =
    // 元素自身 custom_properties；环检测 resolve_var 既有）。未声明返 ''（同标准属性）。
    let raw_name = prop.trim();
    if raw_name.starts_with("--") {
        // wptfyi-css css-properties-values-api-1 刀（2026-11-17）：CSS.registerProperty
        // 注册属性按 syntax 分型串化（'green'+<color> → 'rgb(0, 128, 0)'）+ 未声明
        // initial 兜底（§3 computation/computed-value-time）。var() 替换先行
        // （css-variables-1 使用点解析），解析结果再入分型串化。未注册名落既有路径。
        // <https://drafts.css-houdini.org/css-properties-values-api-1/#compute-the-value>
        // 刀 ATP-R2（2026-11-19）：计算 ctx（真视口/lh）+ 替换视图（注册名以计算值
        // 参与替换/未声明注入 initial 计算形）接入两端分支——未注册 `--x` 消费
        // `var(--reg)` 亦读计算值（"Font-relative units are absolutized when
        // substituting" 等锚定）。
        let font_size_px = match &style.font_size {
            LengthValue::Px(v) => *v,
            _ => 16.0,
        };
        let ctx = super::registered_properties::RegCtx {
            font_size_px,
            line_height_px: line_height_px_of(&style.line_height, font_size_px),
            // k240：静态 gCS 读面 tree-counting ctx（`--num: sibling-index()`
            // 注册属性按元素兄弟序求值；serialize_computed_property 无 sibling
            // 通道传 None 维持 fail-closed）。
            sibling,
        };
        if super::registered_properties::registration_known(raw_name) {
            // k288：universal syntax 注册属性 IACVT（invalid at computed-value
            // time——style-system k288 站标记旁表）→ guaranteed-invalid '' 直读
            //（var-reference-registered-properties-cycles test4-c/test5 判例：
            // 「无声明值→initial」兜底仅 typed 域，universal 的 initial-value
            // 不救 IACVT）。
            // <https://drafts.css-houdini.org/css-properties-values-api-1/#compute-the-value>
            if style.typed_invalid_custom_props.iter().any(|n| n == raw_name)
                && super::registered_properties::registration_is_universal(raw_name)
            {
                return String::new();
            }
            // k286：typed 分型失败（invalid at computed-value time）标记名表键
            // 已被 typed 站裁除——直读经既有 computed_value「无声明值→initial」
            // 兜底＝registered-property-cssom 判例「'banana' 仍算 initial
            // '0px'」（registered 属性自身计算值永不落 guaranteed-invalid）。
            // 消费端 face 见下方 unregistered 臂替换视图剔除。
            // <https://drafts.css-houdini.org/css-properties-values-api-1/#registering-custom-properties>
            return super::registered_properties::computed_value(raw_name, &style.custom_properties, ctx)
                .unwrap_or_default();
        }
        // DF-2（R5114 返修）：环引用/未定义无 fallback → resolve_var_checked 返 None =
        // css-variables-1 guaranteed-invalid，序列化为空串（Chrome 同）。常规属性路径
        // 维持 resolve_var 现状（invalid → 初始/继承值）。
        // γ4（css-properties-values-api）：未注册且链上无声明的 custom 名 → 哨兵
        // ZW_CUSTOM_ABSENT（part01 gCS 代理翻译：索引访问 → undefined、
        // getPropertyValue → ''——CSSOM gCS 对象对缺失 custom 名无属性，Chrome/
        // Firefox 同形；random-computed P14 `test_random_equals(computedValue,
        // undefined)` 钉面）。已声明的环引用 invalid 维持 ''（DF-2 面）。
        return style.custom_properties.get(raw_name).map_or_else(
            || ZW_CUSTOM_ABSENT.to_string(),
            |v| {
                // k286：替换视图剔除分型失败标记名——消费端 var() 对 invalid
                // registered 属性替换失败传播 IACVT（guaranteed-invalid 序列化
                // ''＝var-reference-registered-properties 判例「invalid 声明的
                // registered 属性被未注册消费端引用得空串」；视图 absent→
                // initial 注入不适用）。registered 消费端经上方 computed_value
                // 内部视图不受此剔除扰——FIXME(k286+): registered 消费端引用
                // invalid registered 名应得自身 initial 而非对方 initial（语料
                // 未观测，现形注入对方 initial）。
                let mut view = super::registered_properties::substitution_view(&style.custom_properties, ctx);
                for n in &style.typed_invalid_custom_props {
                    view.remove(n);
                }
                zero_style_system::resolve_var_checked(v, &view).unwrap_or_default()
            },
        );
    }
    let mut p = raw_name.to_ascii_lowercase();
    // CSS Values 5 §9.3：random() % 叶不可解析的计算值保留形（`random(fixed
    // <R>, ...)`）直读——typed 字段未承载（compute 期 apply oracle 拒 raw 形），
    // 本表是唯一观察面。每元素独立（seed 含元素标识）。
    // <https://drafts.csswg.org/css-values-5/#random-evaluating>
    if let Some(echo) = style.random_computed.get(&p) {
        return echo.clone();
    }
    // 刀 k38352（wptfyi-css，2026-12-20）：stroke-color 读点专用臂——槽值
    // （原文/插值 rgb() 串）解析为色后 resolve currentcolor 再 color_to_css
    // 计算形（harness 颜色比较通道与 WPT 期望「computed 色形」双依赖：语料
    // from:'initial' at(0) 期望 'rgba(0, 0, 0, 0)' 即 initial transparent
    // 计算形直证、currentcolor 端点须解析元素自身 color）。缺席态回
    // transparent 计算形（fill-stroke §stroke-color Initial: transparent）。
    // 插值 tick 写达串（rgba(...) 计算形）parse 往返恒等零漂移。
    // <https://drafts.fxtf.org/fill-stroke/#stroke-color>
    if p == "stroke-color" {
        return match style
            .keyword_extras
            .get(p.as_str())
            .and_then(|v| zero_css_parser::values::parse_color_with_scheme(v, style.color_scheme_dark))
        {
            Some(c) => color_to_css(&crate::resolve_color_current(&c, &style.color)),
            None => color_to_css(&crate::resolve_color_current(
                &zero_css_parser::values::ColorValue::Transparent,
                &style.color,
            )),
        };
    }
    // 刀 k38351（wptfyi-css，2026-12-20）：keyword_extras 通用回读——存有值
    // echo canonical 串（apply 求值臂落槽）；缺席回各属性 initial 关键字
    //（link-parameters 无初值形落既有裸 '' 尾形）。CT/ANIM/WAAPI 咨询串化
    //（canonicalize 往返）与本公共读面同臂——离散翻转值经 apply 落槽后
    // round-trip 成功。
    if let Some(v) = style.keyword_extras.get(p.as_str()) {
        return v.clone();
    }
    if let Some(init) = zero_style_system::property::keyword_extras::keyword_extra_initial(&p) {
        return init.to_string();
    }
    // 元素自身计算 color，作 currentColor 解析上下文（color 属性本身则 currentColor→自解析）。
    // CSS Logical Properties：gCS 以物理属性读面回显逻辑长手（CSSOM resolved value
    // ——padding-block-start 等与对应物理侧同值；未映射则逻辑属性读回空串）。
    // <https://drafts.csswg.org/css-logical-1/#logical-dimensional-properties>
    if let Some(alias) = logical_physical_property_name(style, &p) {
        p = alias;
    }
    let element_color = &style.color;
    // 元素 font-size（resolve 阶段已为 Px）供长度族兜底解析残余相对单位（em/rem/vw 等）。
    let font_size_px = match &style.font_size {
        LengthValue::Px(v) => *v,
        _ => 16.0,
    };
    let length = |lv: &LengthValue| length_to_css(lv, font_size_px);
    match p.as_str() {
        // css-display-3 §serialization canonical 串（k238）：单词变体直映＋组合
        // Canonical 捕获原串；单值 flow 折叠 `block`（display 值无继承、无布局期
        // 折叠——计算值串即声明 canonical 形）。k383⑭：grid-lanes 域串棱优先
        // （css-grid-3 值 gCS 回读原词 `grid-lanes`/`inline-grid-lanes`/
        // `inline grid-lanes`——枚举层以 Grid 近似，串保真走串棱字段；块化已
        // 在 cascade 期完成，此处纯消费）。
        "display" => style
            .display_lanes_canonical
            .as_deref()
            .map(str::to_string)
            .unwrap_or_else(|| style.display.canonical_str().to_string()),
        "position" => position_value_str(&style.position),
        "visibility" => visibility_value_str(&style.visibility),
        "opacity" => {
            // CSS Values 4 §10.12 Range Checking：顶层计算 NaN computed 侧
            // censor-to-zero（r2320 individual transform 同规约先例）——
            // `opacity: calc(round(1,0))` computed 期望 '0'（WPT
            // round-mod-rem-serialize NaN 组）。
            let o = if style.opacity.is_nan() { 0.0 } else { style.opacity };
            // 整数 opacity 打印无小数点（"1"/"0"），与 real browser getComputedStyle 一致。
            if o == o.trunc() {
                format!("{}", o as i32)
            } else {
                format!("{o}")
            }
        }
        "color" => color_computed_to_css(&style.color, element_color),
        // color-scheme：decl 承载 computed 值串（显式声明存 CSSOM 规范形；无声明后代
        // 经继承链承父 computed 值——Inherited: yes，输出父值即继承语义；仅根/链首
        // 未声明（含 meta color-scheme——meta 只入 used-scheme fallback 不改 computed
        // 属性，语料 assert gCS(root).colorScheme === 'normal' 钉死）返初始值 'normal'
        //（css-color-adjust-1 https://drafts.csswg.org/css-color-adjust-1/#color-scheme-prop ）。
        "color-scheme" => style.color_scheme_decl.clone().unwrap_or_else(|| "normal".to_string()),
        "background-color" => color_computed_to_css(&style.background_color, element_color),
        // ── fill / stroke（R4280/R5187 SVG2 presentation 色值）── gCS 读出面（此前
        // 读数缺位：system-color-compute getPropertyValue("fill"/"stroke") 返 ''，
        // specified/inherited 同空串 assert_not_equals 失败）。None = 未声明未继承 →
        // SVG2 初始值 fill 黑 / stroke none。FIXME: `none` 声明存储为 Transparent
        //（apply.rs R4280 臂），与作者显式 transparent 在此同串 "rgba(0, 0, 0, 0)"
        //——区分需存储层新变体，语料未钉，暂记。
        "fill" => match &style.fill {
            Some(c) => color_to_css(&crate::resolve_color_current(c, element_color)),
            None => "rgb(0, 0, 0)".to_string(),
        },
        "stroke" => match &style.stroke {
            Some(c) => color_to_css(&crate::resolve_color_current(c, element_color)),
            None => "none".to_string(),
        },
        // ── background 简写（R2757）── 各 longhand 早覆（image/position/size/repeat/attachment/clip/origin）；
        // 简写恒完整规范形重组（无省略），Chromium 150 oracle 锚定。单层正确（多层受 ZW 单值存储限）。
        "background" => background_shorthand_to_css(style, element_color, font_size_px),
        "border-top-color" => color_to_css(&crate::resolve_color_current(&style.border_top_color, element_color)),
        "border-right-color" => color_to_css(&crate::resolve_color_current(&style.border_right_color, element_color)),
        "border-bottom-color" => color_to_css(&crate::resolve_color_current(&style.border_bottom_color, element_color)),
        "border-left-color" => color_to_css(&crate::resolve_color_current(&style.border_left_color, element_color)),
        // ── border-color 简写 gCS 读出 ── 四边聚合（此前读数缺位返 ''，
        // system-color-consistency 页 getPropertyValue("border-color") 空串经
        // computed-testcommon `if (!computed) computed = specified` 回落为字面
        // 关键词致 ButtonBorder 桶 8F）。序列化按 CSSOM 简写最短形去重：l==r 时
        // b==t 且 r==t → 1 值，b==t → 2 值「top right」，否则 3 值；l≠r → 4 值
        //（top right bottom left 序）。各边独立 currentcolor 解析（与 longhand
        // 臂同通道）。
        // https://drafts.csswg.org/css-color-4/#css-system-colors
        // https://drafts.csswg.org/cssom-1/#serialize-a-css-value
        "border-color" => {
            let sides = [
                color_to_css(&crate::resolve_color_current(&style.border_top_color, element_color)),
                color_to_css(&crate::resolve_color_current(&style.border_right_color, element_color)),
                color_to_css(&crate::resolve_color_current(&style.border_bottom_color, element_color)),
                color_to_css(&crate::resolve_color_current(&style.border_left_color, element_color)),
            ];
            if sides[3] == sides[1] {
                if sides[2] == sides[0] {
                    if sides[1] == sides[0] {
                        sides[0].clone()
                    } else {
                        format!("{} {}", sides[0], sides[1])
                    }
                } else {
                    format!("{} {} {}", sides[0], sides[1], sides[2])
                }
            } else {
                sides.join(" ")
            }
        }
        "outline-color" => color_to_css(&crate::resolve_color_current(&style.outline_color, element_color)),
        // ── 长度族（计算值；resolve_computed_style 已把主要相对单位解析为 Px）──
        "width" => {
            // 刀⑫（css-sizing-4 §funcdef-width-stretch）：承载槽优先（min-width
            // 臂同构——计算值保留 stretch(内参) 声明形）。
            if let Some(inner) = style.stretch_size_slots.as_ref().and_then(|s| s.width.as_deref()) {
                return stretch_computed_to_css(inner, font_size_px);
            }
            length(&style.width)
        }
        "height" => {
            // 刀⑫：承载槽优先（width 臂同构）。
            if let Some(inner) = style.stretch_size_slots.as_ref().and_then(|s| s.height.as_deref()) {
                return stretch_computed_to_css(inner, font_size_px);
            }
            length(&style.height)
        }
        // k184：calc-size 承载槽 echo 优先（计算值保留声明形，cssom-1 min/max
        // 非 resolved 特例），槽空回落 typed 槽串化零漂移。
        "min-width" => {
            // 刀 STRETCH-FUNC（css-sizing-4 §funcdef-width-stretch）：stretch()
            // 承载槽优先——计算值 = 内参 font-relative 解析后 wrapper 回显
            //（'calc(10px + 0.5em)'→'20px'、% 项保留形；sizing_length_to_css
            // 复用 [0,∞) 负钳与 % 保留口径）。
            if let Some(inner) = style.stretch_size_slots.as_ref().and_then(|s| s.min_width.as_deref()) {
                return stretch_computed_to_css(inner, font_size_px);
            }
            let slot = style.calc_size_slots.as_ref().and_then(|s| s.min_width.as_deref());
            sizing_computed_with_slot(slot, &style.min_width, false, font_size_px)
        }
        "min-height" => {
            // 刀 STRETCH-FUNC：承载槽优先（min-width 臂同构）。
            if let Some(inner) = style.stretch_size_slots.as_ref().and_then(|s| s.min_height.as_deref()) {
                return stretch_computed_to_css(inner, font_size_px);
            }
            let slot = style.calc_size_slots.as_ref().and_then(|s| s.min_height.as_deref());
            sizing_computed_with_slot(slot, &style.min_height, false, font_size_px)
        }
        // G1A marker（电池 FM 门）＋css-values-5 §interpolate-size 计算值
        // 回读（存储站在 style-system，非继承）。
        // https://drafts.csswg.org/css-values-5/#interpolate-size
        "interpolate-size" => style.interpolate_size.as_str().to_string(),
        // KA2-FACE max-none-identity: css-sizing-3 §5.2 max-* 无 auto 计算值
        //（computed ∈ none/length/%/min-content/max-content/fit-content）——
        // 槽内 Auto 变体（级联 none 声明写入径）computed 语境归一 none；
        // min-* auto 保 "auto"（§5.1）。
        "max-width" => {
            // 刀 STRETCH-FUNC：承载槽优先（min-width 臂同构）。
            if let Some(inner) = style.stretch_size_slots.as_ref().and_then(|s| s.max_width.as_deref()) {
                return stretch_computed_to_css(inner, font_size_px);
            }
            let slot = style.calc_size_slots.as_ref().and_then(|s| s.max_width.as_deref());
            sizing_computed_with_slot(slot, &style.max_width, true, font_size_px)
        }
        "max-height" => {
            // 刀 STRETCH-FUNC：承载槽优先（min-width 臂同构）。
            if let Some(inner) = style.stretch_size_slots.as_ref().and_then(|s| s.max_height.as_deref()) {
                return stretch_computed_to_css(inner, font_size_px);
            }
            let slot = style.calc_size_slots.as_ref().and_then(|s| s.max_height.as_deref());
            sizing_computed_with_slot(slot, &style.max_height, true, font_size_px)
        }
        "margin-top" => length(&style.margin_top),
        "margin-right" => length(&style.margin_right),
        "margin-bottom" => length(&style.margin_bottom),
        "margin-left" => length(&style.margin_left),
        "padding-top" => length(&style.padding_top),
        "padding-right" => length(&style.padding_right),
        "padding-bottom" => length(&style.padding_bottom),
        "padding-left" => length(&style.padding_left),
        // ── margin / padding 简写（R2748）── longhand 早覆（line 145-152）；复用 box_4_to_css 做
        // CSSOM 4 值最小化（同 R2738 border-radius：全等→1 值 / top==bottom&&right==left→2 值 / ...）。
        "margin" => box_4_to_css(
            &style.margin_top,
            &style.margin_right,
            &style.margin_bottom,
            &style.margin_left,
            font_size_px,
        ),
        "padding" => box_4_to_css(
            &style.padding_top,
            &style.padding_right,
            &style.padding_bottom,
            &style.padding_left,
            font_size_px,
        ),
        "border-top-width" => border_width_to_css(&style.border_top_width, &style.border_top_style, font_size_px),
        "border-right-width" => border_width_to_css(&style.border_right_width, &style.border_right_style, font_size_px),
        "border-bottom-width" => {
            border_width_to_css(&style.border_bottom_width, &style.border_bottom_style, font_size_px)
        }
        "border-left-width" => border_width_to_css(&style.border_left_width, &style.border_left_style, font_size_px),
        // 刀 k38349（wptfyi-css，2026-12-19）：border-width 简写 gCS 读出臂
        // k166 已在（下方 border 簇区，四边聚合＋CSSOM 最短形）——本刀补齐的是
        // strict/lenient 插值臂＋apply 写臂（k166 读臂缺席论勘形有误，重复臂已
        // 摘除；死简写三通道登记端点/合成读出同串化器，格式一致由构造保证）。
        // 刀 k38388 slice-3（wptfyi-css，2026-12-22）：radius 四长手读点走
        // 域内串化——动画跨型产物 Calc 混合形输出 px 先序 `calc(Npx + M%)`
        // （css-backgrounds-3 §3.6 computed；语料页锚 at(0) 'calc(10px + 0%)'
        // 零 % 项保留、at(-0.3) 'calc(13px + -30%)' 负 % 项加号形；length 族
        // [`calc_computed_to_css`] % 先序/零项丢弃 canonical 与本域镜像不同，
        // 仅本四读点使用）。纯值槽（Px/Percentage）零扰动原路。
        "border-top-left-radius" => radius_len_to_css(&style.border_top_left_radius, font_size_px),
        "border-top-right-radius" => radius_len_to_css(&style.border_top_right_radius, font_size_px),
        "border-bottom-right-radius" => radius_len_to_css(&style.border_bottom_right_radius, font_size_px),
        "border-bottom-left-radius" => radius_len_to_css(&style.border_bottom_left_radius, font_size_px),
        // ── 刀 CS-1（css-borders-4 §corner-shaping）：corner 族 computed 串化 ──
        // shape 全折叠 superellipse 数值形（round=se(1)/scoop=se(-1)/bevel=se(0)/
        // squircle=se(2)/square=se(infinity)/notch=se(-infinity)——语料
        // corner-shape-computed 全表锚）；pair/mega radius 等值单写 + 全零组
        // 'normal' 塌缩；mega 四组全等→单组折叠、否则 4 组全保留（语料
        // corner-computed :133 'normal'→'normal' 与 :152 显式尾 'normal' 组
        // 保留两形锚定——逐组串化与缺省不可分，不做声明性截断）。
        "corner-top-left-shape" | "corner-start-start-shape" => corner_kind_computed(&style.corner_shape.corner(0)),
        "corner-top-right-shape" | "corner-start-end-shape" => corner_kind_computed(&style.corner_shape.corner(1)),
        "corner-bottom-right-shape" | "corner-end-end-shape" => corner_kind_computed(&style.corner_shape.corner(2)),
        "corner-bottom-left-shape" | "corner-end-start-shape" => corner_kind_computed(&style.corner_shape.corner(3)),
        "corner-shape" => {
            let s = [
                corner_kind_computed(&style.corner_shape.corner(0)),
                corner_kind_computed(&style.corner_shape.corner(1)),
                corner_kind_computed(&style.corner_shape.corner(2)),
                corner_kind_computed(&style.corner_shape.corner(3)),
            ];
            corner_shape_fold(&s[0], &s[1], &s[2], &s[3])
        }
        "corner-top-shape" | "corner-block-start-shape" => corner_pair_join(
            corner_kind_computed(&style.corner_shape.corner(0)),
            corner_kind_computed(&style.corner_shape.corner(1)),
        ),
        "corner-right-shape" | "corner-inline-end-shape" => corner_pair_join(
            corner_kind_computed(&style.corner_shape.corner(1)),
            corner_kind_computed(&style.corner_shape.corner(2)),
        ),
        "corner-bottom-shape" | "corner-block-end-shape" => corner_pair_join(
            corner_kind_computed(&style.corner_shape.corner(3)),
            corner_kind_computed(&style.corner_shape.corner(2)),
        ),
        "corner-left-shape" | "corner-inline-start-shape" => corner_pair_join(
            corner_kind_computed(&style.corner_shape.corner(0)),
            corner_kind_computed(&style.corner_shape.corner(3)),
        ),
        "corner-top-left" | "corner-start-start" => corner_group_computed(style, 0, font_size_px),
        "corner-top-right" | "corner-start-end" => corner_group_computed(style, 1, font_size_px),
        "corner-bottom-right" | "corner-end-end" => corner_group_computed(style, 2, font_size_px),
        "corner-bottom-left" | "corner-end-start" => corner_group_computed(style, 3, font_size_px),
        "corner-top" | "corner-block-start" => corner_group_join2(style, 0, 1, font_size_px),
        "corner-right" => corner_group_join2(style, 1, 2, font_size_px),
        "corner-bottom" => corner_group_join2(style, 3, 2, font_size_px),
        "corner-left" | "corner-inline-start" => corner_group_join2(style, 0, 3, font_size_px),
        "corner-inline-end" => corner_group_join2(style, 1, 2, font_size_px),
        "corner" => {
            let g: Vec<String> = (0..4).map(|k| corner_group_computed(style, k, font_size_px)).collect();
            // 组折叠与 shape 侧 corner_shape_fold 同规（4 同→1 / TL=BR&&TR=BL→2 /
            // TR=BL→3 / 异→4——语料 computed :133 单组、:140 ABAB 2 组、
            // :141 ABCB 3 组、:147/:152 异值 4 组四锚）。
            if g[0] == g[1] && g[1] == g[2] && g[2] == g[3] {
                g[0].clone()
            } else if g[0] == g[2] && g[1] == g[3] {
                format!("{} / {}", g[0], g[1])
            } else if g[1] == g[3] {
                format!("{} / {} / {}", g[0], g[1], g[2])
            } else {
                g.join(" / ")
            }
        }
        // outline-width：real browser getComputedStyle 返 computed 值（medium→3px），
        // 与 border-width 不同——outline-width 的 used 值不因 outline-style:none 归零
        // （outline 不绘制但宽度保留）。旧实现误套 border-width 的 none→0px 规则致 default
        // 返 "0px" 与 Chromium "3px" diverge（R2754 oracle 核实）。正宽 used 取整同
        // border-width（floor＋(0,1) 钳 1px——k166 border-width-rounding oracle；
        // none 归零门不套，medium 3px floor 恒等不受扰）。
        "outline-width" => match &style.outline_width {
            LengthValue::Px(v) => floor_used_width_to_css(*v),
            other => length(other),
        },
        "font-size" => length(&style.font_size),
        "top" => length(&style.top),
        "right" => length(&style.right),
        "bottom" => length(&style.bottom),
        "left" => length(&style.left),
        // ── inset 简写（R2760）── top/right/bottom/left longhand 早覆；简写 CSSOM 4 值最小化
        // （复用 box_4_to_css，同 margin/padding/border-radius）。Chromium 150 oracle：`inset:10px`→"10px"。
        "inset" => box_4_to_css(&style.top, &style.right, &style.bottom, &style.left, font_size_px),
        // ── gap 简写修正 ── gap 是 row-gap/column-gap 简写（CSS Box Alignment 3）。
        // 旧实现仅读 legacy `style.gap`（= shorthand 首值 = row-gap），致 `gap: 5px 10px`
        // 丢 column-gap 返 "5px"（real browser 返 "5px 10px"）。改用 longhand 字段做
        // 2 值最小化（row==col→单值，否则 "row col"），与 box_4_to_css 同 CSSOM 思路。
        "gap" => {
            let rg = length(&style.row_gap);
            let cg = length(&style.column_gap);
            if rg == cg { rg } else { format!("{rg} {cg}") }
        }
        "row-gap" => length(&style.row_gap),
        "column-gap" => {
            if matches!(style.column_gap, LengthValue::Auto) {
                "normal".to_string()
            } else {
                length(&style.column_gap)
            }
        }
        // letter-spacing：Chromium 150 oracle 把 0 值（默认 / normal / 显式 0/0px）恒归一为 "normal"
        //（normal 与 0 在 layout 等价；ZW parse 已把 normal→Px(0.0)，故 Px(0.0)→"normal" 精确对齐）。
        // 非 0 长度才返 "Npx"。word-spacing 不归一（恒 "0px"）。
        "letter-spacing" => letter_spacing_to_css(&style.letter_spacing, font_size_px),
        "word-spacing" => length(&style.word_spacing),
        "text-indent" => {
            // k38364：关键字槽串化（css-text-3 §text-indent）——长度分量走
            // 既有 length_to_css，关键字 canonical 尾（hanging 前 each-line 后）
            // 由 TextIndentValue::keyword_suffix 单源。
            format!(
                "{}{}",
                length(&style.text_indent.length),
                style.text_indent.keyword_suffix()
            )
        }
        // ── 关键字/枚举族 ──
        "float" => float_value_str(&style.float),
        "clear" => clear_value_str(&style.clear),
        "box-sizing" => box_sizing_str(&style.box_sizing),
        "overflow-x" => overflow_value_str(&style.overflow_x),
        "overflow-y" => overflow_value_str(&style.overflow_y),
        // ── overflow 简写（R2745）── overflow-x/y longhand 早覆；x==y→单值，否则 "x y"（CSS Overflow 3）。
        "overflow" => {
            let x = overflow_value_str(&style.overflow_x);
            let y = overflow_value_str(&style.overflow_y);
            if x == y { x } else { format!("{x} {y}") }
        }
        // ── scroll-margin-* / scroll-padding-* / mask-mode（R2746）── scroll-snap 边距 + 遮罩模式。
        "scroll-margin-top" => format_num(style.scroll_margin_top as f64, "px"),
        "scroll-margin-right" => format_num(style.scroll_margin_right as f64, "px"),
        "scroll-margin-bottom" => format_num(style.scroll_margin_bottom as f64, "px"),
        "scroll-margin-left" => format_num(style.scroll_margin_left as f64, "px"),
        "scroll-padding-top" => scroll_padding_to_css(&style.scroll_padding_top),
        "scroll-padding-right" => scroll_padding_to_css(&style.scroll_padding_right),
        "scroll-padding-bottom" => scroll_padding_to_css(&style.scroll_padding_bottom),
        "scroll-padding-left" => scroll_padding_to_css(&style.scroll_padding_left),
        "mask-mode" => mask_mode_str(&style.mask_mode),
        // ── background-image / mask-image（R2747）── Vec<BackgroundImageComputedValue>。
        // None/Url 逐层序列化（url("u")，同 list-style-image）；任一 Gradient 层→''（gradient 全序列化
        // 是多 helper 子工程 defer，避免混合层产生错列表）；空列表→none（初值）。
        "background-image" => image_layer_list_to_css(&style.background_image, element_color, font_size_px),
        "mask-image" => image_layer_list_to_css(&style.mask_image, element_color, font_size_px),
        // mask 简写（css-masking-1 §3.10）：单层 image 形直通 mask-image 层串化
        //（chrome 单层仅 image 非初值时输出短形）；组合形/多层串化
        // FIXME(mask-shorthand-serialize)。
        "mask" => image_layer_list_to_css(&style.mask_image, element_color, font_size_px),
        // css-masking-1 §5.3–5.6 六长手：position/size/repeat 与 background 同构
        //（同 computed 类型，复用其串化）；clip/origin/composite 为 masking 侧
        // 枚举（fill/stroke/view-box/no-clip/compositing-operator）。
        // https://drafts.fxtf.org/css-masking-1/#masking
        "mask-position" => background_position_to_css(&style.mask_position, font_size_px),
        "mask-size" => background_size_to_css(&style.mask_size),
        "mask-repeat" => background_repeat_to_css(&style.mask_repeat),
        "mask-clip" => mask_clip_to_css(&style.mask_clip),
        "mask-origin" => mask_origin_to_css(&style.mask_origin),
        "mask-composite" => mask_composite_to_css(&style.mask_composite),
        "text-align" => text_align_str(&style.text_align),
        // 刀 k38365：white-space computed 串化单源换三长手槽派生（css-text-4
        // §white-space-property——specified 与 computed 同一 canonical 单源；
        // legacy 枚举槽由 apply 臂派生保持布局语义，串化面弃用）。三长手
        // computed = as specified（单关键字 canonical）。
        // https://drafts.csswg.org/css-text-4/#white-space-collapse
        "white-space" => zero_style_system::property::serialize_white_space_shorthand(
            &style.white_space_collapse,
            &style.text_wrap_mode,
            &style.white_space_trim,
        ),
        "white-space-collapse" => {
            zero_style_system::property::serialize_white_space_collapse(&style.white_space_collapse)
        }
        "text-wrap-mode" => zero_style_system::property::serialize_text_wrap_mode(&style.text_wrap_mode),
        "white-space-trim" => zero_style_system::property::serialize_white_space_trim(&style.white_space_trim),
        // k38368：text-autospace canonical 串化（css-text-4 §8——组件序
        // alpha→numeric→punctuation、插入关键字殿后；此前通道零臂＝computed
        // 页 got ""）。text-autospace-size computed 通道解算裸数（页 oracle
        // `calc(1 / 4)`→`"0.25"`；specified 壳形走 [`tas_decl_normalize`]）。
        "text-autospace" => zero_style_system::property::serialize_text_autospace(&style.text_autospace),
        "text-autospace-size" => {
            zero_style_system::property::serialize_text_autospace_size_computed(&style.text_autospace_size)
        }
        // k38370：text-spacing 族 canonical 串化（css-text-4 §9.3/§9.4——trim
        // 先序、normal 分量省略、none 别名折叠；此前通道零臂＝computed 页
        // got ""）。text-spacing 简写无独立槽：由 (text-spacing-trim,
        // text-autospace) 双长手槽派生 fold（真简写语义——单独改 autospace
        // 长手后简写派生值随之）。
        "text-spacing-trim" => zero_style_system::property::serialize_text_spacing_trim(&style.text_spacing_trim),
        "text-spacing" => {
            let spacing = zero_style_system::property::TextSpacingShorthandValue {
                trim: style.text_spacing_trim,
                autospace: style.text_autospace,
            };
            zero_style_system::property::serialize_text_spacing(&spacing)
        }
        // 刀 k38373：D2 三新属性 gCS 通道（此前通道零臂＝computed 页 got ""）。
        // wrap-inside 单关键字 as-specified；hanging-punctuation 声明 token 序
        // 回显（valid 页 oracle 语义）；text-fit computed 串化省略 initial 分量
        // consistent（css-text-5 computed.html oracle）。
        "wrap-inside" => zero_style_system::property::serialize_wrap_inside(style.wrap_inside),
        "hanging-punctuation" => zero_style_system::property::serialize_hanging_punctuation(&style.hanging_punctuation),
        "text-fit" => zero_style_system::property::serialize_text_fit_computed(&style.text_fit),
        "font-weight" => font_weight_str(&style.font_weight),
        "font-style" => font_style_str(&style.font_style),
        "font-stretch" | "font-width" => format_num(style.font_stretch as f64, "%"),
        "font-kerning" => match style.font_kerning {
            FontKerningValue::Auto => "auto".to_string(),
            FontKerningValue::Normal => "normal".to_string(),
            FontKerningValue::None => "none".to_string(),
        },
        "font-optical-sizing" => match style.font_optical_sizing {
            FontOpticalSizingValue::Auto => "auto".to_string(),
            FontOpticalSizingValue::None => "none".to_string(),
        },
        "font-variation-settings" => match &style.font_variation_settings {
            FontVariationSettingsValue::Normal => "normal".to_string(),
            FontVariationSettingsValue::Settings(settings) => settings_computed_join(
                settings
                    .iter()
                    .map(|setting| {
                        (
                            setting.tag,
                            format!(
                                "\"{}\" {}",
                                String::from_utf8_lossy(&setting.tag),
                                format_num(setting.value as f64, "")
                            ),
                        )
                    })
                    .collect(),
            ),
        },
        // font-feature-settings longhand gCS 回显（css-fonts-4
        // §font-feature-settings-prop 序列化 `"tag" <integer>` 列表）——此前
        // 无回显臂恒空串，math 整数位（font-property-unit-cycles `"tnum"
        // calc(…)` 10 腿）parseFloat 恒 NaN。
        "font-feature-settings" => match &style.font_feature_settings {
            FontFeatureSettingsValue::Normal => "normal".to_string(),
            FontFeatureSettingsValue::Features(features) => settings_computed_join(
                features
                    .iter()
                    // css-fonts-4 #font-feature-settings-prop：`on` = 隐式整数 1，
                    // 计算值串化省略（非 1 显式保留）。
                    .map(|setting| {
                        let rendered = if setting.value == 1 {
                            format!("\"{}\"", String::from_utf8_lossy(&setting.tag))
                        } else {
                            format!("\"{}\" {}", String::from_utf8_lossy(&setting.tag), setting.value)
                        };
                        (setting.tag, rendered)
                    })
                    .collect(),
            ),
        },
        "font-variant-alternates" => font_variant_alternates_str(&style.font_variant_alternates),
        "line-height" => line_height_str(&style.line_height, font_size_px),
        "z-index" => z_index_str(&style.z_index),
        "cursor" => cursor_str(&style.cursor),
        "text-transform" => text_transform_str(&style.text_transform),
        "text-overflow" => text_overflow_str(&style.text_overflow),
        // ── text-decoration 簇 longhand（R2754）── 4 longhand 早有 storage（types.rs），
        // 补 getComputedStyle 序列化：line（多 flag 组合，规范序 underline overline
        // line-through，空→none）/ style（5 关键字）/ color（currentcolor 解析）/
        // thickness（auto/from-font/length）。简写 text-decoration 重组 defer（CSSOM
        // 简写规则待 oracle 核实）。
        "text-decoration-line" => text_decoration_line_to_css(&style.text_decoration_line),
        "text-decoration-style" => text_decoration_style_str(&style.text_decoration_style),
        "text-decoration-color" => color_to_css(&crate::resolve_color_current(
            &style.text_decoration_color,
            element_color,
        )),
        "text-decoration-thickness" => text_decoration_thickness_to_css(&style.text_decoration_thickness, font_size_px),
        // ── text-underline-offset（R2762）── CSS Text Decoration 4 §2.5，下划线偏移。Auto→auto；Length→px。
        "text-underline-offset" => text_underline_offset_to_css(&style.text_underline_offset, font_size_px),
        // ── text-emphasis 簇（R2763）── CJK 文本强调。style（char→keyword 逆映射）/ color（currentcolor→rgb）/
        // position（over/under + left，省默认 right）longhand + 简写（style + color）。Chromium 150 oracle 锚定。
        "text-emphasis-style" => text_emphasis_style_to_css(&style.text_emphasis_style),
        "text-emphasis-color" => color_to_css(&crate::resolve_color_current(&style.text_emphasis_color, element_color)),
        "text-emphasis-position" => text_emphasis_position_to_css(&style.text_emphasis_position),
        "text-emphasis" => format!(
            "{} {}",
            text_emphasis_style_to_css(&style.text_emphasis_style),
            color_to_css(&crate::resolve_color_current(&style.text_emphasis_color, element_color)),
        ),
        // ── text-decoration 简写（R2755）── 4 longhand 早覆（上方）；简写 CSSOM 重组
        // （line=none→"none"；否则 line/thickness/style/color 省初值），Chromium 150 oracle 锚定。
        "text-decoration" => text_decoration_shorthand_to_css(style, element_color, font_size_px),
        "direction" => direction_str(&style.direction),
        "border-collapse" => border_collapse_str(&style.border_collapse),
        "table-layout" => table_layout_str(&style.table_layout),
        "caption-side" => caption_side_str(&style.caption_side),
        "border-top-style" => border_style_str(&style.border_top_style),
        "border-right-style" => border_style_str(&style.border_right_style),
        "border-bottom-style" => border_style_str(&style.border_bottom_style),
        "border-left-style" => border_style_str(&style.border_left_style),
        // ── border-style 简写 gCS 读出 ── 四边聚合（此前读数缺位返 ''，
        // nested-query-containers 页 cs.borderStyle 空串 32F——display/border
        // 规则链与 @container 求值全通，唯聚合读数缺位）。序列化同 border-color
        // 聚合通道：CSSOM 简写最短形去重 l==r 时 b==t 且 r==t → 1 值，b==t →
        // 2 值「top right」，否则 3 值；l≠r → 4 值（top right bottom left 序）。
        // https://drafts.csswg.org/cssom-1/#serialize-a-css-value
        "border-style" => {
            let sides = [
                border_style_str(&style.border_top_style),
                border_style_str(&style.border_right_style),
                border_style_str(&style.border_bottom_style),
                border_style_str(&style.border_left_style),
            ];
            if sides[3] == sides[1] {
                if sides[2] == sides[0] {
                    if sides[1] == sides[0] {
                        sides[0].clone()
                    } else {
                        format!("{} {}", sides[0], sides[1])
                    }
                } else {
                    format!("{} {} {}", sides[0], sides[1], sides[2])
                }
            } else {
                sides.join(" ")
            }
        }
        "outline-style" => outline_style_str(&style.outline_style),
        // ── 复合枚举/列表族（R2710）──
        "font-family" => font_family_to_css(&style.font_family),
        // ── font 简写（R2761）── style/weight/stretch/size/line-height/family CSSOM 重组。
        "font" => font_shorthand_to_css(style, font_size_px),
        "flex-direction" => flex_direction_str(&style.flex_direction),
        // 刀 k38414/k38416（css-flexbox-2 §5.2）：balance 修饰随 computed 值透出。
        // CSSOM 串化按最短形（cssom-1 §serialize-a-css-value 惯例＋Chromium oracle
        // 实证）：balance 蕴含 wrap，wrap 分量为初值时省略——`balance`/`wrap balance`
        // →"balance"、`wrap-reverse balance`→"wrap-reverse balance"；`nowrap balance`
        // 文法非法（nowrap 不在 || 组内），apply 期整值丢弃落初值 "nowrap"。
        "flex-wrap" => FlexWrapParsed {
            wrap: style.flex_wrap.clone(),
            balance: style.flex_wrap_balanced,
        }
        .to_css_shortest(),
        // 刀 k38414（css-flexbox-2 §6.1）：flex-line-count 计算值 = 指定整数。
        "flex-line-count" => style.flex_line_count.to_string(),
        "justify-content" => alignment_str(&style.justify_content),
        "align-items" => alignment_str(&style.align_items),
        "align-self" => alignment_str(&style.align_self),
        "writing-mode" => writing_mode_str(&style.writing_mode),
        "object-fit" => object_fit_str(&style.object_fit),
        "scroll-behavior" => match style.scroll_behavior {
            zero_style_system::ScrollBehaviorValue::Auto => "auto".to_string(),
            zero_style_system::ScrollBehaviorValue::Smooth => "smooth".to_string(),
        },
        "isolation" => isolation_str(&style.isolation),
        // overlay（CSS Position 4）：computed 值关键字 none/auto（top layer 成员标记，
        // dialog:modal UA 注入见 style-system lib.rs s377 块）。
        // https://drafts.csswg.org/css-position-4/#overlay
        "overlay" => match style.overlay {
            zero_style_system::OverlayValue::None => "none".to_string(),
            zero_style_system::OverlayValue::Auto => "auto".to_string(),
        },
        "mix-blend-mode" => mix_blend_mode_str(&style.mix_blend_mode),
        "pointer-events" => pointer_events_str(&style.pointer_events),
        "user-select" => user_select_str(&style.user_select),
        "list-style-type" => list_style_type_str(&style.list_style_type),
        "list-style-position" => list_style_position_str(&style.list_style_position),
        // ── list-style 简写（R2755）── position/image/type longhand 早覆；简写恒 3 段 "position image type"。
        "list-style" => list_style_shorthand_to_css(style),
        // ── 数值/special 族（R2711）──
        "flex-grow" => format_num(style.flex_grow, ""),
        "flex-shrink" => format_num(style.flex_shrink, ""),
        "order" => style.order.to_string(),
        // css-math-3 §math-depth：computed <integer> 裸整数串（random wrapper 键
        // test_random_shared_by_property 走 `[property]` 与 getPropertyValue 两路，
        // 同表驱动）。<https://drafts.csswg.org/css-math-3/#propdef-math-depth>
        "math-depth" => style.math_depth.to_string(),
        "math-style" => match style.math_style {
            zero_style_system::MathStyleValue::Normal => "normal".to_string(),
            zero_style_system::MathStyleValue::Compact => "compact".to_string(),
        },
        // css-view-transitions-1 §view-transition-name-prop：computed ident 串
        //（ident() 拼接产物已按 CSSOM serialize 转义存槽；'none' 字面态直返）。
        // <https://drafts.csswg.org/css-view-transitions/#view-transition-name-prop>
        "view-transition-name" => style.view_transition_name.clone(),
        // css-fonts-4 §font-palette-prop（kc5r94 刀）：字段原文回显（keyword/
        // --dashed-ident/palette-mix 折叠形；% 叶 random 保留形由 :390
        // random_computed 表前置查询承接，不落字段）。
        // <https://drafts.csswg.org/css-fonts-4/#font-palette-prop>
        "font-palette" => style.font_palette.clone(),
        // css-scroll-animations-1 §animation-timeline：列表 canonical 串化
        //（view() 内 em/calc 长度按 font-size 求值——computed 页
        // `view(2em calc(1% + 1em))` → `view(32px calc(1% + 16px))`）。
        // <https://drafts.csswg.org/css-scroll-animations-1/#animation-timeline>
        "animation-timeline" => {
            let resolver = |tok: &str| animation_range_offset_computed(tok, font_size_px);
            zero_css_parser::values::parse_scroll_timeline::animation_timeline_computed_css(
                &style.animation_timeline,
                &resolver,
            )
        }
        "scroll-timeline-name" => string_list_to_css(&style.scroll_timeline_name, "none"),
        "scroll-timeline-axis" => string_list_to_css(&style.scroll_timeline_axis, "block"),
        "view-timeline-name" => string_list_to_css(&style.view_timeline_name, "none"),
        "view-timeline-axis" => string_list_to_css(&style.view_timeline_axis, "block"),
        "view-timeline-inset" => {
            let resolver = |tok: &str| animation_range_offset_computed(tok, font_size_px);
            zero_css_parser::values::parse_scroll_timeline::view_timeline_inset_computed_css(
                &style.view_timeline_inset.join(", "),
                &resolver,
            )
        }
        "timeline-scope" => string_list_to_css(&style.timeline_scope, "none"),
        "scroll-timeline" => {
            let names: Vec<String> = if style.scroll_timeline_name.is_empty() {
                vec!["none".to_string()]
            } else {
                style.scroll_timeline_name.clone()
            };
            let axes: Vec<String> = if style.scroll_timeline_axis.is_empty() {
                vec!["block".to_string()]
            } else {
                style.scroll_timeline_axis.clone()
            };
            zero_css_parser::values::parse_scroll_timeline::serialize_scroll_timeline_shorthand(&names, &axes)
        }
        "view-timeline" => {
            let names: Vec<String> = if style.view_timeline_name.is_empty() {
                vec!["none".to_string()]
            } else {
                style.view_timeline_name.clone()
            };
            let axes: Vec<String> = if style.view_timeline_axis.is_empty() {
                vec!["block".to_string()]
            } else {
                style.view_timeline_axis.clone()
            };
            let resolver = |tok: &str| animation_range_offset_computed(tok, font_size_px);
            let insets: Vec<String> = if style.view_timeline_inset.is_empty() {
                vec!["auto".to_string()]
            } else {
                style
                    .view_timeline_inset
                    .iter()
                    .map(|seg| {
                        zero_css_parser::values::parse_scroll_timeline::view_timeline_inset_computed_css(seg, &resolver)
                    })
                    .collect()
            };
            zero_css_parser::values::parse_scroll_timeline::serialize_view_timeline_shorthand(&names, &axes, &insets)
        }
        "flex-basis" => flex_basis_str(&style.flex_basis, font_size_px),
        // ── flex / flex-flow 简写（R2754）── flex="<grow> <shrink> <basis>"（恒 3 段）；
        // flex-flow="<direction> <wrap>"（恒 2 段，wrap 分量按 k38416 最短形——
        // Chromium oracle：`column wrap balance`→"column balance"、`balance`→"row
        // balance"、direction/wrap 初值段均恒发）。Chromium oracle 锚定（flex:1→"1 1 0%"）。
        "flex" => flex_shorthand_to_css(&style.flex_basis, font_size_px, style.flex_grow, style.flex_shrink),
        "flex-flow" => format!(
            "{} {}",
            flex_direction_str(&style.flex_direction),
            FlexWrapParsed {
                wrap: style.flex_wrap.clone(),
                balance: style.flex_wrap_balanced,
            }
            .to_css_shortest()
        ),
        "aspect-ratio" => aspect_ratio_str(style.aspect_ratio, style.aspect_ratio_wh, style.aspect_ratio_auto),
        // ── transform（R2715）── CSS Transforms L1/L2 计算值 = 函数列表（Chromium 返 resolved matrix，diverge）。
        // k239：共享串化器维持函数列表 canonical——transition 端点捕获
        //（transition_registry）与 animation underlying（animation.rs
        // generic_underlying_value）复用本串化器；matrix 形端点会把 transition
        // 插值推入 atan2 分解通道（角度回绕＋分量舍入）。JS gCS 读面 matrix
        // 分通道见 [`serialize_gcs_property_with_sibling`]。
        "transform" => transform_to_css(&style.transform),
        // ── individual transforms（R4201）── rotate/translate/scale 计算值发射；缺臂曾致
        // math 函数值 parse 成功但 getComputedStyle 返缺省（WPT values-trig computed 面全红根因）。
        "rotate" => individual_opt_to_css(style.individual_rotate.as_ref()),
        "translate" => individual_opt_to_css(style.individual_translate.as_ref()),
        "scale" => individual_opt_to_css(style.individual_scale.as_ref()),
        // ── CSS Motion Path offset 簇（css-motion-1；wptfyi-css offset-* 刀）──
        // 计算值发射（缺臂即 gCS 读缺省——individual 先例同教训）；distance font
        // 相对长度已在 apply 期绝对化，此处直接序列化；path 原文存储透传。
        "offset-path" => style.offset_path.clone().unwrap_or_else(|| "none".to_string()),
        "offset-distance" => match style.offset_distance.as_ref() {
            Some(lv) => length_to_css(lv, font_size_px),
            None => "0px".to_string(),
        },
        "offset-rotate" => offset_rotate_to_css(style.offset_rotate.as_ref()),
        "offset-anchor" => match &style.offset_anchor {
            Some((x, y)) => format!("{} {}", length_to_css(x, font_size_px), length_to_css(y, font_size_px)),
            None => "auto".to_string(),
        },
        // `offset-position`（css-motion-1 §offset-position，初始 normal）：关键字形
        // 直串；<position> 对经 position_len_to_css（零 % 项 calc 折叠 +
        // length_to_css canonical 化同通道）。
        "offset-position" => match style.offset_position.as_ref() {
            Some(OffsetPositionValue::Normal) => "normal".to_string(),
            Some(OffsetPositionValue::Auto) => "auto".to_string(),
            Some(OffsetPositionValue::Position(x, y)) => {
                format!(
                    "{} {}",
                    position_len_to_css(x, font_size_px),
                    position_len_to_css(y, font_size_px)
                )
            }
            None => "normal".to_string(),
        },
        // ── transform-origin（R2716；k281 z 分量三值形）── 2/3 LengthValue 经
        // length_to_css，空格连接（z None 省略第三分量）。
        "transform-origin" => transform_origin_to_css(
            &style.transform_origin_x,
            &style.transform_origin_y,
            style.transform_origin_z.as_ref(),
            font_size_px,
        ),
        // ── contain（R2717）── CSS Containment L1/L2 计算值（关键字 / 位掩码组合）。
        "contain" => contain_to_css(&style.contain),
        // ── filter（R2718）── CSS Filter Effects 函数列表（空 Vec / None → none）。
        "filter" => filter_to_css(&style.filter, element_color),
        // ── backdrop-filter（R2762）── 与 filter 同 FilterComputedValue 列表，复用 filter_to_css
        // （空→none，Chromium oracle 一致）。glass/frosted 效果高频查询。
        "backdrop-filter" => filter_to_css(&style.backdrop_filter, element_color),
        // ── 3D Transforms 簇（R2719）── transform-style / backface-visibility 枚举 + perspective /
        // perspective-origin（与 transform / transform-origin 同族，完成 3D transform 簇）。
        "transform-style" => transform_style_str(&style.transform_style),
        "backface-visibility" => backface_visibility_str(&style.backface_visibility),
        "perspective" => perspective_to_css(&style.perspective, font_size_px),
        "perspective-origin" => format!(
            "{} {}",
            length_to_css(&style.perspective_origin_x, font_size_px),
            length_to_css(&style.perspective_origin_y, font_size_px)
        ),
        // ── will-change（R2720）── CSS Will Change 列表（空 Vec / Auto → auto）。
        "will-change" => will_change_to_css(&style.will_change),
        // ── clip-path（R2721）── CSS Masking basic-shape 函数（none / inset / circle / ellipse / polygon）。
        "clip" => clip_rect_to_css(&style.clip, font_size_px),
        "clip-path" => clip_path_to_css(&style.clip_path, font_size_px),
        // clip-rule：css-masking-1 §the-clip-rule 关键字计算值（`nonzero |
        // evenodd`，初值 nonzero；driving: clip-rule-computed 2 子测 +
        // clip-rule-no-interpolation 端点期望对账——期望侧同为引擎静态 apply
        // 本串化器，字面恒等）。
        // https://drafts.fxtf.org/css-masking-1/#the-clip-rule
        "clip-rule" => style.clip_rule.as_css_str().to_string(),
        // ── SVG presentation 属性（k277，SVG 2 Appendix M）──无 typed 槽子集：
        // 指定值承载表直读（4.5 后 resolved 值），miss 回初始值串
        //（variable-presentation-attribute default 判据面）；stroke-width 走
        // typed 槽（apply 期 parse_stroke_width 已承载，% 保形序列化）。
        // <https://drafts.fxtf.org/svg2/attendee.html#presentation-attributes>
        "alignment-baseline" => svg_presentation_or_initial(style, &p, "baseline"),
        "baseline-shift" => svg_presentation_or_initial(style, &p, "baseline"),
        "color-interpolation-filters" => svg_presentation_or_initial(style, &p, ""),
        "dominant-baseline" => svg_presentation_or_initial(style, &p, "auto"),
        "fill-opacity" => svg_presentation_or_initial(style, &p, "1"),
        "fill-rule" => svg_presentation_or_initial(style, &p, "nonzero"),
        "flood-color" => svg_presentation_or_initial(style, &p, ""),
        "flood-opacity" => svg_presentation_or_initial(style, &p, "1"),
        "glyph-orientation-vertical" => svg_presentation_or_initial(style, &p, "auto"),
        "kerning" => svg_presentation_or_initial(style, &p, "auto"),
        "lighting-color" => svg_presentation_or_initial(style, &p, ""),
        "stop-color" => svg_presentation_or_initial(style, &p, ""),
        "stop-opacity" => svg_presentation_or_initial(style, &p, "1"),
        "stroke-dasharray" => svg_presentation_or_initial(style, &p, "none"),
        "stroke-dashoffset" => svg_presentation_or_initial(style, &p, "0px"),
        "stroke-linecap" => svg_presentation_or_initial(style, &p, "butt"),
        "stroke-linejoin" => svg_presentation_or_initial(style, &p, "miter"),
        "stroke-miterlimit" => svg_presentation_or_initial(style, &p, "4"),
        "stroke-opacity" => svg_presentation_or_initial(style, &p, "1"),
        "text-anchor" => svg_presentation_or_initial(style, &p, "start"),
        "stroke-width" => length_to_css(&style.stroke_width, font_size_px),
        // css-shapes-1 §shape-outside：同 basic-shape 族串化器 + 裸 <shape-box>。
        "shape-outside" => shape_outside_to_css(&style.shape_outside, font_size_px),
        // css-shapes-1 §shape-margin-property：非负 length-percentage computed
        // 串化（em/物理单位 apply 期折 px、% 保形、Calc 静态项按字号求值 +
        // 负钳 0——语料 computed 页 `calc(10px + 0.5em)` → `30px`、
        // `calc(10px - 0.5em)` → `0px`）。
        "shape-margin" => shape_margin_to_css(&style.shape_margin, font_size_px),
        // css-shapes-1 §shape-image-threshold-property：number 直出（apply 期
        // 已钳 [0,1] 且 pct 折算 /100；f64 Display 最短形整数省尾——语料期望
        // `0`/`0.5`/`1`）。
        "shape-image-threshold" => style.shape_image_threshold.to_string(),
        // ── content（R2722）── CSS Generated Content（::before/::after 生成内容，多 component value）。
        "content" => content_to_css(&style.content, element_color, font_size_px),
        // ── background-position（R2724）── CSS Backgrounds <bg-position># 多层（逗号分隔）。
        "background-position" => background_position_to_css(&style.background_position, font_size_px),
        // ── background-position-x / -y（刀 A1d，css-backgrounds-4 §2.4）──单轴
        // longhand 计算值 = 各层轴分量投影（层列表与 background_position 同源
        // ——R5185/A1d patch 模型；空层表 = 未建模态回 ''）。
        "background-position-x" | "background-position-y" => {
            use BackgroundPositionComputedValue as P;
            let horizontal = p == "background-position-x";
            if style.background_position.is_empty() {
                String::new()
            } else {
                style
                    .background_position
                    .iter()
                    .map(|layer| {
                        let (x, y): (&P, &P) = match layer {
                            P::TwoValue(h, v) => (h, v),
                            P::Center => (&P::Center, &P::Center),
                            P::Left | P::Right => (layer, &P::Center),
                            P::Top | P::Bottom => (&P::Center, layer),
                            P::Length(_) | P::Percent(_) => (layer, &P::Center),
                            P::Calc(_) => (layer, &P::Center),
                            P::EdgeOffset(edge, _) => {
                                if matches!(
                                    edge,
                                    BackgroundEdge::Left
                                        | BackgroundEdge::Right
                                        | BackgroundEdge::XStart
                                        | BackgroundEdge::XEnd
                                ) {
                                    (layer, &P::Center)
                                } else {
                                    (&P::Center, layer)
                                }
                            }
                        };
                        bg_position_axis_to_css(if horizontal { x } else { y }, font_size_px)
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }
        // ── background-size / background-repeat（R2725）── CSS Backgrounds 多层（逗号分隔）。
        "background-size" => background_size_to_css(&style.background_size),
        "background-repeat" => background_repeat_to_css(&style.background_repeat),
        // ── background-attachment / clip / origin（R2726）── CSS Backgrounds 单值 box-model 枚举。
        "background-attachment" => background_attachment_to_css(&style.background_attachment),
        "background-clip" => background_clip_list_to_css(&style.background_clip),
        "background-origin" => background_origin_to_css(&style.background_origin),
        // ── align-content / justify-items / justify-self（R2727）── CSS Box Alignment 单值枚举
        // （补齐 align-items/align-self/justify-content R2710 后的 alignment 簇缺口）。
        "align-content" => align_content_to_css(&style.align_content),
        "justify-items" => justify_items_to_css(&style.justify_items),
        "justify-self" => justify_self_to_css(&style.justify_self),
        // ── place-content / place-items / place-self 简写（R2758）── align+justify longhand 早覆；
        // 简写 CSSOM 2 值最小化（align==justify→单值，否则 "align justify"），Chromium 150 oracle 锚定。
        "place-content" => place_2value_min(
            &align_content_to_css(&style.align_content),
            &alignment_str(&style.justify_content),
        ),
        "place-items" => place_2value_min(
            &alignment_str(&style.align_items),
            &justify_items_to_css(&style.justify_items),
        ),
        "place-self" => place_2value_min(
            &alignment_str(&style.align_self),
            &justify_self_to_css(&style.justify_self),
        ),
        // ── word-break / overflow-wrap / hyphens / line-break（R2728）── CSS Text 换行/断词单值枚举。
        "word-break" => word_break_to_css(&style.word_break),
        "overflow-wrap" => overflow_wrap_to_css(&style.overflow_wrap),
        // 刀 k38373：word-wrap＝overflow-wrap 别名 gCS 臂（同槽读、legacy 名回显
        // 语义与 CSS Text 3 §6.2 一致——值串同 overflow-wrap）。
        "word-wrap" => overflow_wrap_to_css(&style.overflow_wrap),
        // 刀 k38373：text-align-all gCS 臂（css-text-4 §text-align-all-property；
        // inheritance.html「initial start／inherits」runtime 面——复用 TextAlignValue
        // 串化单源）。
        "text-align-all" => text_align_str(&style.text_align_all),
        // 刀 k38373：text-group-align gCS 臂（css-text-4 #text-group-align-property
        // 单关键字六值小写回显；registry/inherit/apply_advanced 面均在库，本臂补齐
        // 串化终点）。
        "text-group-align" => text_group_align_to_css(&style.text_group_align),
        "hyphens" => hyphens_to_css(&style.hyphens),
        "line-break" => line_break_to_css(&style.line_break),
        // ── CSS Text 断字族（wptfyi-css 刀 TEXT-INTERP，css-text-3 §5.3 /
        // css-text-4 §5.4/§5.5/§6）── gCS 支持面＝插值语料 from/to 值支持门。
        "text-justify" => text_justify_to_css(&style.text_justify),
        "hyphenate-limit-chars" => hyphenate_limit_chars_to_css(&style.hyphenate_limit_chars),
        "hyphenate-character" => hyphenate_character_to_css(&style.hyphenate_character),
        // ── vertical-align / unicode-bidi / empty-cells（R2729）── 单值关键字枚举。
        "vertical-align" => vertical_align_to_css(&style.vertical_align, font_size_px),
        "unicode-bidi" => unicode_bidi_to_css(&style.unicode_bidi),
        "empty-cells" => empty_cells_to_css(&style.empty_cells),
        // ── caret-color / accent-color（R2730）── CSS UI 颜色（auto | <color>，复用 R2705 颜色解析）。
        "caret-color" => caret_color_to_css(&style.caret_color, element_color),
        // ── caret-shape（R5383）── CSS UI caret 形状（css-ui-4 §5.2.3 关键字枚举）。
        "caret-shape" => caret_shape_to_css(&style.caret_shape),
        "accent-color" => accent_color_to_css(&style.accent_color, element_color),
        // ── text-wrap / text-align-last / resize / appearance（R2731）── 单值关键字枚举。
        // 刀 k38371：text-wrap 简写 computed 串化换 mode/style 双长手槽派生
        //（css-text-4 §text-wrap-property——canonical 序 mode 前 style 后、双
        // 初值分量省略、全初值折叠 `wrap`；legacy 枚举像仅布局消费面，序列化
        // 不再经它——"nowrap balance" 双非初值形 legacy 槽表达不了）。与写面
        // validate/shim 展开·重组同一序列化单源。
        // https://drafts.csswg.org/css-text-4/#text-wrap-property
        "text-wrap" => {
            zero_style_system::property::serialize_text_wrap_shorthand(&style.text_wrap_mode, &style.text_wrap_style)
        }
        // 刀 k38371：text-wrap-style 长手 computed 串化（css-text-4 §text-wrap-style）。
        "text-wrap-style" => zero_style_system::property::serialize_text_wrap_style(&style.text_wrap_style),
        // CSS Inline Layout 3 §4.1-4.3: text-box-trim / text-box-edge / text-box.
        // https://drafts.csswg.org/css-inline-3/#text-box-trim
        "text-box-trim" => style.text_box_trim.as_css_str().to_string(),
        "text-box-edge" => style.text_box_edge.to_css_string(),
        "text-box" => {
            zero_style_system::property::serialize_text_box_shorthand(style.text_box_trim, style.text_box_edge)
        }
        "text-align-last" => text_align_last_to_css(&style.text_align_last),
        "resize" => resize_to_css(&style.resize),
        // 刀 APC（css-ui-4 §appearance-switching aliasing）：'-webkit-appearance'
        // 别名 computed 读聚合 canonical appearance 串——gCS WebkitAppearance/
        // webkitAppearance/getPropertyValue('-webkit-appearance') 三形同值
        //（appearance-cssom-001 computed 组钉面）。
        "appearance" | "-webkit-appearance" => appearance_to_css(&style.appearance),
        // ── box-decoration-break / scrollbar-* / touch-action（R2732）── 容器交互/UI 单值枚举。
        "box-decoration-break" => box_decoration_break_to_css(&style.box_decoration_break),
        "scrollbar-width" => scrollbar_width_to_css(&style.scrollbar_width),
        "scrollbar-gutter" => scrollbar_gutter_to_css(&style.scrollbar_gutter),
        "touch-action" => touch_action_to_css(&style.touch_action),
        // ── outline-offset / break-*（R2733）── 补齐 outline 簇 + CSS Fragmentation 簇。
        "outline-offset" => length(&style.outline_offset),
        "break-before" => break_value_to_css(&style.break_before),
        "break-after" => break_value_to_css(&style.break_after),
        "break-inside" => break_inside_to_css(&style.break_inside),
        "page-break-before" => page_break_value_to_css(&style.page_break_before),
        "page-break-after" => page_break_value_to_css(&style.page_break_after),
        "page-break-inside" => page_break_value_to_css(&style.page_break_inside),
        // ── grid-auto-flow / container-type·name / tab-size（R2734）── Grid 簇起 + Containment 簇。
        "grid-auto-flow" => grid_auto_flow_to_css(&style.grid_auto_flow),
        "container-type" => container_type_to_css(&style.container_type),
        "container-name" => match &style.container_name {
            None => "none".to_string(),
            Some(n) => n.clone(),
        },
        "tab-size" => tab_size_to_css(&style.tab_size, font_size_px),
        // ── border-spacing / list-style-image / font-size-adjust（R2735）── 补齐 table/list/font 簇。
        "border-spacing" => border_spacing_to_css(&style.border_spacing),
        "list-style-image" => list_style_image_to_css(&style.list_style_image, element_color, font_size_px),
        "font-size-adjust" => font_size_adjust_to_css(&style.font_size_adjust),
        // ── border-image-source / object-position / quotes（R2736）── 简单枚举收尾。
        // border-image-source：None/Url，复用 R2735 list-style-image 的 url() 引号模式。
        "border-image-source" => border_image_source_to_css(&style.border_image_source, element_color, font_size_px),
        // ── border-image 简写（R2765）── source/slice/width/outset/repeat 5 子分量 CSSOM 重组。
        // Chromium 150 oracle：source==none→整值 "none"；否则恒全量 "<source> <slice> / <width> / <outset> <repeat>"。
        "border-image" => border_image_shorthand_to_css(style, element_color, font_size_px),
        // ── border-image 切片族 longhand（R2764）── slice/width/outset 4 值最小化 + repeat 2 值。
        // CSS Border Image §3，Chromium 150 oracle 锚定（slice 默认 100% 修 Percent，paint-neutral）。
        "border-image-slice" => border_image_slice_to_css(&style.border_image_slice),
        "border-image-width" => border_image_width_to_css(&style.border_image_width),
        "border-image-outset" => border_image_outset_to_css(&style.border_image_outset),
        "border-image-repeat" => border_image_repeat_to_css(&style.border_image_repeat),
        // ── mask-border 族（css-masking-1 §3.4–3.9）── 类型与 border-image 同构，
        // 复用同一串化函数（box4 最小化折叠 R2764 Chromium oracle 同款）。
        "mask-border-source" => border_image_source_to_css(&style.mask_border_source, element_color, font_size_px),
        "mask-border-slice" => border_image_slice_to_css(&style.mask_border_slice),
        "mask-border-width" => border_image_width_to_css(&style.mask_border_width),
        "mask-border-outset" => border_image_outset_to_css(&style.mask_border_outset),
        "mask-border-repeat" => border_image_repeat_to_css(&style.mask_border_repeat),
        "mask-border" => mask_border_shorthand_to_css(style, element_color, font_size_px),
        // object-position：单 <position>，复用 R2724 background-position 的逐层序列化（默认 Center→50% 50%）。
        "object-position" => bg_position_layer_to_css(&style.object_position, font_size_px),
        // quotes：None/Auto/Pairs（auto 初值；pairs→空格分隔双引号串，复用 css_string_to_css 转义）。
        "quotes" => quotes_to_css(&style.quotes),
        // ── CSS Multi-column 簇（R2737）── column-gap 已覆（R2707 length 族）；补 rule/count/width/fill/span。
        // css-gaps-1 列表模型：width/style 走列表串化（单段平值保 multicol 串化零漂移）。
        "column-rule-width" => rule_width_list_to_gcs_computed(&style.column_rule_width, font_size_px, false),
        "column-rule-style" => rule_style_list_to_gcs(&style.column_rule_style),
        "column-rule-color" => rule_color_list_to_gcs_computed(&style.column_rule_color, element_color),
        // css-gaps-1 §column-row-rule-{color,width,style}：row 三属性同文法列表串化。
        "row-rule-color" => rule_color_list_to_gcs_computed(&style.row_rule_color, element_color),
        "row-rule-width" => rule_width_list_to_gcs_computed(&style.row_rule_width, font_size_px, true),
        "row-rule-style" => rule_style_list_to_gcs(&style.row_rule_style),
        "column-count" => column_count_to_css(&style.column_count),
        "column-width" => column_width_to_css(&style.column_width, font_size_px),
        // css-multicol-2 §4.2 column-height 串化（auto | 绝对长度 px）。
        "column-height" => column_height_to_css(&style.column_height, font_size_px),
        "column-fill" => column_fill_str(&style.column_fill),
        "column-span" => column_span_str(&style.column_span),
        // css-multicol-2 #cwr column-wrap 串化（kc5r84 wrap 链闭账臂①）：缺臂时
        // gCS 恒 '' → discrete-no-interpolation 42 键 vacuous Pass、reset 页 gCS
        // assert 恒败。
        "column-wrap" => column_wrap_str(&style.column_wrap),
        // ── columns / column-rule 简写（R2755）── longhand 早覆（上方）；简写 CSSOM 重组
        // （columns 省 auto / column-rule 省 none style），Chromium 150 oracle 锚定。
        "columns" => columns_shorthand_to_css(
            &style.column_width,
            &style.column_count,
            &style.column_height,
            font_size_px,
        ),
        "column-rule" => column_rule_shorthand_to_css(
            &style.column_rule_width,
            &style.column_rule_style,
            &style.column_rule_color,
            element_color,
            font_size_px,
        ),
        // rule-color 简写 gCS（css-gaps-1 §rule-shorthand-properties）：row/column
        // 计算串化全等 → 该值（简写经 inline 写入时双 longhand 同值）；否则简写
        // 串化省略空串（Chrome shorthand serialization 同口径）。
        "rule-color" => {
            let r = rule_color_list_to_gcs_computed(&style.row_rule_color, element_color);
            let c = rule_color_list_to_gcs_computed(&style.column_rule_color, element_color);
            if r == c { r } else { String::new() }
        }
        // rule-width / rule-style 简写 gCS：row/column 串化全等 → 该值（rule-color 臂同口径）。
        "rule-width" => {
            let r = rule_width_list_to_gcs_computed(&style.row_rule_width, font_size_px, true);
            let c = rule_width_list_to_gcs_computed(&style.column_rule_width, font_size_px, false);
            if r == c { r } else { String::new() }
        }
        "rule-style" => {
            let r = rule_style_list_to_gcs(&style.row_rule_style);
            let c = rule_style_list_to_gcs(&style.column_rule_style);
            if r == c { r } else { String::new() }
        }
        // row-rule / rule 简写 gCS：row-rule 重组 row 轴三 longhand；rule 先核
        // row/column 两轴重组全等再取值（rule-color 臂同口径）。
        "row-rule" => gap_rule_recomb_to_css(
            &style.row_rule_width,
            &style.row_rule_style,
            &style.row_rule_color,
            element_color,
            font_size_px,
        ),
        "rule" => {
            let r = gap_rule_recomb_to_css(
                &style.row_rule_width,
                &style.row_rule_style,
                &style.row_rule_color,
                element_color,
                font_size_px,
            );
            let c = gap_rule_recomb_to_css(
                &style.column_rule_width,
                &style.column_rule_style,
                &style.column_rule_color,
                element_color,
                font_size_px,
            );
            if r == c { r } else { String::new() }
        }
        // ── rule-inset 8 longhand（css-gaps-1 §inset）── 槽值 computed 串化
        //（overlap-join 保关键字；LP em/vmin→px、纯 px calc 求值、% /含 % calc
        // 保形——engine length_to_css 单源）。
        // https://drafts.csswg.org/css-gaps-1/#inset
        "column-rule-inset-cap-start" => {
            rule_inset_component_to_gcs_computed(&style.column_rule_inset_cap_start, font_size_px)
        }
        "column-rule-inset-cap-end" => {
            rule_inset_component_to_gcs_computed(&style.column_rule_inset_cap_end, font_size_px)
        }
        "column-rule-inset-junction-start" => {
            rule_inset_component_to_gcs_computed(&style.column_rule_inset_junction_start, font_size_px)
        }
        "column-rule-inset-junction-end" => {
            rule_inset_component_to_gcs_computed(&style.column_rule_inset_junction_end, font_size_px)
        }
        "row-rule-inset-cap-start" => {
            rule_inset_component_to_gcs_computed(&style.row_rule_inset_cap_start, font_size_px)
        }
        "row-rule-inset-cap-end" => rule_inset_component_to_gcs_computed(&style.row_rule_inset_cap_end, font_size_px),
        "row-rule-inset-junction-start" => {
            rule_inset_component_to_gcs_computed(&style.row_rule_inset_junction_start, font_size_px)
        }
        "row-rule-inset-junction-end" => {
            rule_inset_component_to_gcs_computed(&style.row_rule_inset_junction_end, font_size_px)
        }
        // rule-inset 简写族 gCS（css-gaps-1 §inset canonical 形）：四槽全等 →
        // 单值；否则恒 "cap-start cap-end / junction-start junction-end"（侧内
        // 等值不折叠——语料 valid/computed 页钉）。双侧简写轴重组：轴内对重组
        // （等值塌缩）后双轴全等 → 该值，否则空串（rule-color 简写臂同口径）。
        "rule-inset" => {
            // 全值简写（8 longhand）跨轴等值模型（bidirectional-shorthands 页钉）：
            // column/row 各轴四槽重组后双轴全等 → 该值，否则空串（rule-inset-cap
            // 臂同口径——target2 col≠row gCS 期望 ''）。
            let c = rule_inset_quad_recomb_to_gcs(
                &style.column_rule_inset_cap_start,
                &style.column_rule_inset_cap_end,
                &style.column_rule_inset_junction_start,
                &style.column_rule_inset_junction_end,
                font_size_px,
            );
            let r = rule_inset_quad_recomb_to_gcs(
                &style.row_rule_inset_cap_start,
                &style.row_rule_inset_cap_end,
                &style.row_rule_inset_junction_start,
                &style.row_rule_inset_junction_end,
                font_size_px,
            );
            if c == r { c } else { String::new() }
        }
        "column-rule-inset" => rule_inset_quad_recomb_to_gcs(
            &style.column_rule_inset_cap_start,
            &style.column_rule_inset_cap_end,
            &style.column_rule_inset_junction_start,
            &style.column_rule_inset_junction_end,
            font_size_px,
        ),
        "row-rule-inset" => rule_inset_quad_recomb_to_gcs(
            &style.row_rule_inset_cap_start,
            &style.row_rule_inset_cap_end,
            &style.row_rule_inset_junction_start,
            &style.row_rule_inset_junction_end,
            font_size_px,
        ),
        "rule-inset-cap" => {
            let c = rule_inset_pair_recomb_to_gcs(
                &style.column_rule_inset_cap_start,
                &style.column_rule_inset_cap_end,
                font_size_px,
            );
            let r = rule_inset_pair_recomb_to_gcs(
                &style.row_rule_inset_cap_start,
                &style.row_rule_inset_cap_end,
                font_size_px,
            );
            if c == r { c } else { String::new() }
        }
        "column-rule-inset-cap" => rule_inset_pair_recomb_to_gcs(
            &style.column_rule_inset_cap_start,
            &style.column_rule_inset_cap_end,
            font_size_px,
        ),
        "row-rule-inset-cap" => rule_inset_pair_recomb_to_gcs(
            &style.row_rule_inset_cap_start,
            &style.row_rule_inset_cap_end,
            font_size_px,
        ),
        "rule-inset-junction" => {
            let c = rule_inset_pair_recomb_to_gcs(
                &style.column_rule_inset_junction_start,
                &style.column_rule_inset_junction_end,
                font_size_px,
            );
            let r = rule_inset_pair_recomb_to_gcs(
                &style.row_rule_inset_junction_start,
                &style.row_rule_inset_junction_end,
                font_size_px,
            );
            if c == r { c } else { String::new() }
        }
        "column-rule-inset-junction" => rule_inset_pair_recomb_to_gcs(
            &style.column_rule_inset_junction_start,
            &style.column_rule_inset_junction_end,
            font_size_px,
        ),
        "row-rule-inset-junction" => rule_inset_pair_recomb_to_gcs(
            &style.row_rule_inset_junction_start,
            &style.row_rule_inset_junction_end,
            font_size_px,
        ),
        "rule-inset-start" => {
            let c = rule_inset_pair_recomb_to_gcs(
                &style.column_rule_inset_cap_start,
                &style.column_rule_inset_junction_start,
                font_size_px,
            );
            let r = rule_inset_pair_recomb_to_gcs(
                &style.row_rule_inset_cap_start,
                &style.row_rule_inset_junction_start,
                font_size_px,
            );
            if c == r { c } else { String::new() }
        }
        "column-rule-inset-start" => rule_inset_pair_recomb_to_gcs(
            &style.column_rule_inset_cap_start,
            &style.column_rule_inset_junction_start,
            font_size_px,
        ),
        "row-rule-inset-start" => rule_inset_pair_recomb_to_gcs(
            &style.row_rule_inset_cap_start,
            &style.row_rule_inset_junction_start,
            font_size_px,
        ),
        "rule-inset-end" => {
            let c = rule_inset_pair_recomb_to_gcs(
                &style.column_rule_inset_cap_end,
                &style.column_rule_inset_junction_end,
                font_size_px,
            );
            let r = rule_inset_pair_recomb_to_gcs(
                &style.row_rule_inset_cap_end,
                &style.row_rule_inset_junction_end,
                font_size_px,
            );
            if c == r { c } else { String::new() }
        }
        "column-rule-inset-end" => rule_inset_pair_recomb_to_gcs(
            &style.column_rule_inset_cap_end,
            &style.column_rule_inset_junction_end,
            font_size_px,
        ),
        "row-rule-inset-end" => rule_inset_pair_recomb_to_gcs(
            &style.row_rule_inset_cap_end,
            &style.row_rule_inset_junction_end,
            font_size_px,
        ),
        // ── font-variant-numeric / image-rendering（R2737）── 单值关键字枚举（残余纯枚举收尾）。
        "font-variant-numeric" => font_variant_numeric_str(&style.font_variant_numeric),
        "image-rendering" => image_rendering_str(&style.image_rendering),
        // ── border-radius 簇（R2738）── 4 角 longhand 早覆（line 156-159 经 length 闭包）；
        // 此处补简写：复用 box_4_to_css 的 CSSOM 4 值最小化（全等→1 值 / TL==BR&&TR==BL→2 值 / BL==TR→3 值）。
        "border-radius" => box_4_to_css(
            &style.border_top_left_radius,
            &style.border_top_right_radius,
            &style.border_bottom_right_radius,
            &style.border_bottom_left_radius,
            font_size_px,
        ),
        // ── border 简写簇（R2754）── per-side 简写 "<width> <style> <color>"（width 经
        // none/hidden→0px used 规则，复用 border_width_to_css）；全边 border 仅当 4 边 width/style/color
        // 序列化全等时返单边值，否则 ''（Chromium oracle：border-top:1px;border-bottom:2px → border=""）。
        "border-top" => border_side_shorthand(
            &style.border_top_width,
            &style.border_top_style,
            &style.border_top_color,
            element_color,
            font_size_px,
        ),
        "border-right" => border_side_shorthand(
            &style.border_right_width,
            &style.border_right_style,
            &style.border_right_color,
            element_color,
            font_size_px,
        ),
        "border-bottom" => border_side_shorthand(
            &style.border_bottom_width,
            &style.border_bottom_style,
            &style.border_bottom_color,
            element_color,
            font_size_px,
        ),
        "border-left" => border_side_shorthand(
            &style.border_left_width,
            &style.border_left_style,
            &style.border_left_color,
            element_color,
            font_size_px,
        ),
        "border" => border_shorthand(style, element_color, font_size_px),
        // ── border-width 简写 gCS 读出（k166）── 四边聚合（此前读数缺位返 ''，
        // border-width-rounding 页 borderWidth 空串 11F）。各边 used 值经
        // [`border_width_to_css`]（none/hidden 归零＋正宽 floor 取整钳 1px）；
        // 序列化同 border-color 聚合通道：CSSOM 简写最短形去重（1/2/3/4 值）。
        // https://drafts.csswg.org/cssom-1/#serialize-a-css-value
        "border-width" => {
            let sides = [
                border_width_to_css(&style.border_top_width, &style.border_top_style, font_size_px),
                border_width_to_css(&style.border_right_width, &style.border_right_style, font_size_px),
                border_width_to_css(&style.border_bottom_width, &style.border_bottom_style, font_size_px),
                border_width_to_css(&style.border_left_width, &style.border_left_style, font_size_px),
            ];
            if sides[3] == sides[1] {
                if sides[2] == sides[0] {
                    if sides[1] == sides[0] {
                        sides[0].clone()
                    } else {
                        format!("{} {}", sides[0], sides[1])
                    }
                } else {
                    format!("{} {} {}", sides[0], sides[1], sides[2])
                }
            } else {
                sides.join(" ")
            }
        }
        // ── outline 简写（R2754）── "<color> <style> <width>"（与 border 的 width-style-color
        // 顺序相反！恒 3 段含 none/0px；Chromium oracle：default "rgb(0,0,0) none 3px"）。
        "outline" => format!(
            "{} {} {}",
            color_to_css(&crate::resolve_color_current(&style.outline_color, element_color)),
            outline_style_str(&style.outline_style),
            length(&style.outline_width),
        ),
        // ── box-shadow / text-shadow（R2739）── 多阴影列表，空→none。
        // Chromium/WPT 格式：color 在前（解析 rgb/rgba）+ 全长度（box-shadow 4 长 + inset 末；text-shadow 3 长）。
        "box-shadow" => box_shadow_to_css(&style.box_shadow, element_color),
        "text-shadow" => text_shadow_to_css(&style.text_shadow, element_color),
        // ── Grid 轨道簇（R2740）── Option<String> 存原始 specified 值（apply.rs 未展开 repeat()，
        // 故 repeat() diverge Chromium 展开，pre-existing 解析限制；非 repeat 的固定/fr/minmax 一致）。
        // grid-template-* 初始 none；grid-auto-* 初始 auto（CSS Grid §6.1/§6.4）。
        // k383⑦（css-grid-1 §7.2.5 computed track list）：resolved 值特例通道
        // （grid_resolved_for_selector used/⑥ 塌缩臂）之外的 computed 回落臂，
        // 轨道串按元素字号解析 font 相对长度（em→px；%/fr/线名原样）。
        // k383⑧（css-values-3 calc computed + track-breadth 禁负）：无 % 平铺
        // calc 体折叠单一 px（负和钳 0px）；含 %/嵌套维持 raw（% used 值域
        // taffy calc_resolver 混型挂账切⑨）。grid-auto-* computed「as
        // specified」同通道接线（css-grid-1 §6.4）。
        "grid-template-columns" => style
            .grid_template_columns
            .as_deref()
            .map(|v| super::computed_style_cache::resolve_track_list_font_relative(v, font_size_px))
            .unwrap_or_else(|| "none".to_string()),
        "grid-template-rows" => style
            .grid_template_rows
            .as_deref()
            .map(|v| super::computed_style_cache::resolve_track_list_font_relative(v, font_size_px))
            .unwrap_or_else(|| "none".to_string()),
        "grid-template-areas" => opt_css_string(&style.grid_template_areas, "none"),
        // ── grid-template 简写（R2766）── rows/columns/areas 三 longhand（Option<String> 原始串）重组。
        // Chromium 150 oracle：全 none→"none"；areas==none→"<rows> / <cols>"；areas!=none→引号区域与行尺寸
        // 逐行交错 + " / " + cols（area 数 != 行尺寸数 → "" 空串，Chromium 同样不可序列化）。
        "grid-template" => grid_template_shorthand_to_css(style),
        "grid-auto-columns" => style
            .grid_auto_columns
            .as_deref()
            .map(|v| super::computed_style_cache::resolve_track_list_font_relative(v, font_size_px))
            .unwrap_or_else(|| "auto".to_string()),
        "grid-auto-rows" => style
            .grid_auto_rows
            .as_deref()
            .map(|v| super::computed_style_cache::resolve_track_list_font_relative(v, font_size_px))
            .unwrap_or_else(|| "auto".to_string()),
        // ── grid 线定位 longhand + 简写（R2759）── grid-column/row-start/end longhand + grid-column/row/area
        // 简写（CSSOM 最小化），Chromium 150 oracle 锚定。
        "grid-column-start" => grid_line_to_css(&style.grid_column_start),
        "grid-column-end" => grid_line_to_css(&style.grid_column_end),
        "grid-row-start" => grid_line_to_css(&style.grid_row_start),
        "grid-row-end" => grid_line_to_css(&style.grid_row_end),
        "grid-column" => grid_line_pair_to_css(&style.grid_column_start, &style.grid_column_end),
        "grid-row" => grid_line_pair_to_css(&style.grid_row_start, &style.grid_row_end),
        "grid-area" => grid_area_to_css(style),
        // ── CSS Grid Lanes 属性族（刀 GRID-LANES-REGISTER）──
        // direction computed canonical（'row track-reverse fill-reverse' →
        // 'row fill-reverse track-reverse'，direction-computed 页 11 案钉）；
        // None = 初始 column。
        "grid-lanes-direction" => style
            .grid_lanes_direction
            .as_deref()
            .and_then(zero_style_system::property::canonical_grid_lanes_direction)
            .unwrap_or_else(|| "column".to_string()),
        "grid-lanes-pack" => style.grid_lanes_pack.clone().unwrap_or_else(|| "normal".to_string()),
        "fit-tolerance" => grid_lanes_tolerance_to_css(&style.fit_tolerance, font_size_px),
        "flow-tolerance" => grid_lanes_tolerance_to_css(&style.flow_tolerance, font_size_px),
        // grid-lanes 简写 gCS 重组走 [`grid_lanes_shorthand_to_css`]（四
        // longhand 通道与 quickjs 回落形见该函数注记）。
        "grid-lanes" => grid_lanes_shorthand_to_css(style),
        // ── containment 簇（R2741）── content-visibility（3 关键字，初值 visible）+
        // contain-intrinsic-width/height（Option<LengthValue>，None→none，CSS Sizing 4 初值
        // none；KC-4：auto 旗标回显 `auto <len>` 前缀）。
        "content-visibility" => content_visibility_str(&style.content_visibility),
        "contain-intrinsic-width" => cis_axis_to_css(
            &style.contain_intrinsic_width,
            style.contain_intrinsic_width_auto,
            font_size_px,
        ),
        "contain-intrinsic-height" => cis_axis_to_css(
            &style.contain_intrinsic_height,
            style.contain_intrinsic_height_auto,
            font_size_px,
        ),
        // KC-4（css-sizing-4 §8）：简写聚合臂——双轴 computed 序列化，相等折叠单轴
        //（`5px 5px`→"5px"、`auto 1px auto 1px`→"auto 1px"），不等按 width height 展开
        //（`1px auto 1px`→"1px auto 1px"）。FIXME: 垂直书写模式未做 block/inline 轴交换。
        "contain-intrinsic-size" => {
            let w = cis_axis_to_css(
                &style.contain_intrinsic_width,
                style.contain_intrinsic_width_auto,
                font_size_px,
            );
            let h = cis_axis_to_css(
                &style.contain_intrinsic_height,
                style.contain_intrinsic_height_auto,
                font_size_px,
            );
            if w == h { w } else { format!("{w} {h}") }
        }
        // ── counter-increment / counter-reset / counter-set（R2742）──
        // Vec<CounterActionValue>，空→none；否则空格分隔 `name integer` 列表
        //（value=None 时取默认：increment=1 / reset・set=0——css-lists-3
        // counter-set `<integer>?` 省略按 0，对齐 Chromium gCS 序列化）。
        "counter-increment" => counter_action_to_css(&style.counter_increment, 1),
        "counter-reset" => counter_action_to_css(&style.counter_reset, 0),
        "counter-set" => counter_action_to_css(&style.counter_set, 0),
        // ── transition/animation 簇（R2743）── 列表属性，逗号分隔；空→各 CSS 初值。
        // timing-function（含 steps() 位置歧义）defer 到后续轮核实，本轮不含。
        "transition-property" => string_list_to_css(&style.transition_property, "all"),
        "transition-duration" => time_list_to_css(&style.transition_duration, "0s", true),
        "transition-delay" => time_list_to_css(&style.transition_delay, "0s", false),
        // https://drafts.csswg.org/css-transitions-2/#transition-behavior-property
        "transition-behavior" => string_list_to_css(&style.transition_behavior, "normal"),
        "animation-name" => string_list_to_css(&style.animation_name, "none"),
        "animation-duration" => time_list_to_css(&style.animation_duration, "0s", true),
        // css-animations-1 legacy alias（k108 刀池 alias 刀）：-webkit-animation-delay
        // 别名读回与标准名同值（random() 种子 canonical 化后两读恒等）。
        "animation-delay" | "-webkit-animation-delay" => time_list_to_css(&style.animation_delay, "0s", false),
        "animation-iteration-count" => iter_count_list_to_css(&style.animation_iteration_count),
        "animation-direction" => enum_list_to_css(&style.animation_direction, "normal", animation_direction_str),
        "animation-fill-mode" => enum_list_to_css(&style.animation_fill_mode, "none", animation_fill_mode_str),
        // css-animations-2 §animation-composition：空列表回落初始 replace。
        "animation-composition" => enum_list_to_css(&style.animation_composition, "replace", animation_composition_str),
        "animation-play-state" => enum_list_to_css(&style.animation_play_state, "running", animation_play_state_str),
        // css-scroll-animations-1 §view-timelines-ranges：animation-range 侧槽
        // computed——存储 canonical 指定段逐段变换（偏移经 length_to_css：
        // em 等相对单位 resolve px、calc 同族折叠去壳、% 保留）+ 变换后侧别
        // 省略重判；空槽回落初值 normal。
        "animation-range-start" => {
            animation_range_computed_to_css(&style.animation_range_start, AnimationRangeSide::Start, font_size_px)
        }
        "animation-range-end" => {
            animation_range_computed_to_css(&style.animation_range_end, AnimationRangeSide::End, font_size_px)
        }
        "timeline-trigger-active-range-start" => trigger_range_computed_to_css(
            &style.timeline_trigger_active_range_start,
            AnimationRangeSide::Start,
            true,
            font_size_px,
        ),
        "timeline-trigger-active-range-end" => trigger_range_computed_to_css(
            &style.timeline_trigger_active_range_end,
            AnimationRangeSide::End,
            true,
            font_size_px,
        ),
        "timeline-trigger-activation-range-start" => trigger_range_computed_to_css(
            &style.timeline_trigger_activation_range_start,
            AnimationRangeSide::Start,
            false,
            font_size_px,
        ),
        "timeline-trigger-activation-range-end" => trigger_range_computed_to_css(
            &style.timeline_trigger_activation_range_end,
            AnimationRangeSide::End,
            false,
            font_size_px,
        ),
        "timeline-trigger-name" => string_list_to_css(&style.timeline_trigger_name, "none"),
        "timeline-trigger-source" => string_list_to_css(&style.timeline_trigger_source, "auto"),
        "trigger-scope" => string_list_to_css(&style.trigger_scope, "none"),
        "animation-trigger" => string_list_to_css(&style.animation_trigger, "none"),
        "timeline-trigger-active-range" => trigger_range_computed_shorthand(
            &style.timeline_trigger_active_range_start,
            &style.timeline_trigger_active_range_end,
            true,
            font_size_px,
        ),
        "timeline-trigger-activation-range" => trigger_range_computed_shorthand(
            &style.timeline_trigger_activation_range_start,
            &style.timeline_trigger_activation_range_end,
            false,
            font_size_px,
        ),
        "timeline-trigger" => timeline_trigger_computed_to_css(style, font_size_px),
        // ── transition/animation-timing-function（R2744）── Vec<TimingFunctionValue>，空→ease（初值）。
        "transition-timing-function" => {
            enum_list_to_css(&style.transition_timing_function, "ease", timing_function_to_css)
        }
        "animation-timing-function" => {
            enum_list_to_css(&style.animation_timing_function, "ease", timing_function_to_css)
        }
        // ── transition / animation 简写（R2756）── longhand 早覆（上方列表族）；简写 CSSOM 重组
        // （逐索引 zip 等长列表，省初值，逗号连接），Chromium 150 oracle 锚定。
        "transition" => transition_shorthand_to_css(style),
        "animation" => animation_shorthand_to_css(style),
        // ── CSS Anchor Positioning（css-anchor-position-1）anchor 族五长手 ──
        // computed = as-specified 恒等折叠（初始值/槽位折叠单点见
        // anchor_family_computed_to_css——shim plain 臂同源）。刀 ANCHOR-INTERP：
        // canonicalize（js_anim/cssa/过渡咨询共享）apply+串化往返与过渡端点捕获
        // 依赖本面——此前默认 '' 使往返恒等 None（咨询恒回落级联）、端点空串拒
        // 登记（AD 过渡不启动）。
        // https://drafts.csswg.org/css-anchor-position-1/
        "anchor-name" | "position-anchor" | "position-try-order" | "position-try-fallbacks" | "position-area" => {
            anchor_family_computed_to_css(style, prop)
        }
        _ => String::new(),
    }
}

/// anchor 族五长手 gCS 串化（css-anchor-position-1，刀 ANCHOR-INTERP）：
/// computed = as-specified 恒等折叠——初始值/文法归一单点
/// dom_bindings::anchor_props::computed_value（shim plain 臂
/// __zw_anchor_computed 同源）；position-area 槽位折叠单点
/// dom_bindings::position_area::computed_value（part01c plain 臂同源）。
/// canonicalize（js_anim/cssa/过渡咨询共享）apply+串化往返与过渡端点捕获
/// 依赖本面——此前默认 '' 使往返恒等 None（咨询恒回落级联）、端点空串拒
/// 登记（AD 过渡不启动）。
/// https://drafts.csswg.org/css-anchor-position-1/
fn anchor_family_computed_to_css(style: &ComputedStyle, prop: &str) -> String {
    #[cfg(feature = "v8")]
    {
        match prop {
            "anchor-name" => crate::dom_bindings::anchor_props::computed_value(
                "anchor-name",
                style.anchor_name.as_deref().unwrap_or(""),
            ),
            "position-anchor" => crate::dom_bindings::anchor_props::computed_value(
                "position-anchor",
                style.position_anchor.as_deref().unwrap_or(""),
            ),
            "position-try-order" => crate::dom_bindings::anchor_props::computed_value(
                "position-try-order",
                style.position_try_order.as_deref().unwrap_or(""),
            ),
            "position-try-fallbacks" => crate::dom_bindings::anchor_props::computed_value(
                "position-try-fallbacks",
                style.position_try_fallbacks.as_deref().unwrap_or(""),
            ),
            // position-area 初始值 none（css-anchor-position-1
            // §position-area-property computed value: none）——
            // position_area::computed_value 无空声明初始值映射（'' 直落原样），
            // 空槽在此归一，保 canonicalize 往返对显式 none 形恒等
            //（ser0=ser1="none" → None 回落 echo）。
            "position-area" if style.position_area.as_deref().is_none_or(|v| v.trim().is_empty()) => "none".to_string(),
            "position-area" => {
                crate::dom_bindings::position_area::computed_value(style.position_area.as_deref().unwrap_or_default())
            }
            _ => String::new(),
        }
    }
    // FIXME: quickjs 通道 anchor 族 gCS 串化未镜像 dom_bindings（DC-7 双引擎
    // 对等挂账），暂回落空串（本刀前尾门行为；js_dom_bridge decl_supported
    // grid 臂 cfg 成对先例同款）。
    #[cfg(not(feature = "v8"))]
    {
        let _ = (style, prop);
        String::new()
    }
}

/// animation-range 侧槽 computed 串化（css-scroll-animations-1
/// §view-timelines-ranges + §animation-range-start/end computed 值）：
/// 逐段偏移经 [`length_to_css`]（css-values-4 §8.5/§10.11——em 等相对单位
/// resolve px、calc 同族折叠去壳、% 保留），变换后重判侧别省略（start
/// 0%/end 100%——指定面 canonical 已省过一次，calc 折叠出新阈值形时
/// 二次命中，如 'calc(10% - 10%)'→'calc(0%)'→'0%'→省）；裸偏移不省
///（computed 页证据 '0%' 保留）；不可变换偏移 fail-soft 保原文。
/// 空槽 → 初值 normal。
fn timeline_trigger_computed_to_css(style: &ComputedStyle, font_size_px: f64) -> String {
    if style.timeline_trigger_name.is_empty()
        && style.timeline_trigger_source.is_empty()
        && style.timeline_trigger_activation_range_start.is_empty()
        && style.timeline_trigger_activation_range_end.is_empty()
        && style.timeline_trigger_active_range_start.is_empty()
        && style.timeline_trigger_active_range_end.is_empty()
    {
        return "none".to_string();
    }
    if style.timeline_trigger_name.is_empty()
        || style.timeline_trigger_source.is_empty()
        || style.timeline_trigger_activation_range_start.is_empty()
        || style.timeline_trigger_activation_range_end.is_empty()
        || style.timeline_trigger_active_range_start.is_empty()
        || style.timeline_trigger_active_range_end.is_empty()
    {
        return String::new();
    }
    let act_starts: Vec<String> = style
        .timeline_trigger_activation_range_start
        .iter()
        .map(|seg| animation_range_computed_to_css(std::slice::from_ref(seg), AnimationRangeSide::Start, font_size_px))
        .collect();
    let act_ends: Vec<String> = style
        .timeline_trigger_activation_range_end
        .iter()
        .map(|seg| animation_range_computed_to_css(std::slice::from_ref(seg), AnimationRangeSide::End, font_size_px))
        .collect();
    let active_starts: Vec<String> = style
        .timeline_trigger_active_range_start
        .iter()
        .map(|seg| animation_range_computed_to_css(std::slice::from_ref(seg), AnimationRangeSide::Start, font_size_px))
        .collect();
    let active_ends: Vec<String> = style
        .timeline_trigger_active_range_end
        .iter()
        .map(|seg| animation_range_computed_to_css(std::slice::from_ref(seg), AnimationRangeSide::End, font_size_px))
        .collect();
    zero_css_parser::values::serialize_timeline_trigger_shorthand(
        &style.timeline_trigger_name,
        &style.timeline_trigger_source,
        &act_starts,
        &act_ends,
        &active_starts,
        &active_ends,
    )
    .unwrap_or_default()
}

fn trigger_range_computed_shorthand(starts: &[String], ends: &[String], allow_auto: bool, font_size_px: f64) -> String {
    let default_value = if allow_auto { "auto" } else { "normal" };
    let start_segs: Vec<String> = if starts.is_empty() {
        vec![default_value.to_string()]
    } else if starts.len() == 1 && starts[0] == "auto" {
        vec!["auto".to_string()]
    } else {
        starts
            .iter()
            .map(|seg| {
                animation_range_computed_to_css(std::slice::from_ref(seg), AnimationRangeSide::Start, font_size_px)
            })
            .collect()
    };
    let end_segs: Vec<String> = if ends.is_empty() {
        vec![default_value.to_string()]
    } else if ends.len() == 1 && ends[0] == "auto" {
        vec!["auto".to_string()]
    } else {
        ends.iter()
            .map(|seg| {
                animation_range_computed_to_css(std::slice::from_ref(seg), AnimationRangeSide::End, font_size_px)
            })
            .collect()
    };
    zero_css_parser::values::serialize_trigger_range_shorthand(&start_segs, &end_segs, allow_auto)
}

fn trigger_range_computed_to_css(
    segs: &[String],
    side: AnimationRangeSide,
    allow_auto: bool,
    font_size_px: f64,
) -> String {
    if segs.is_empty() {
        return if allow_auto {
            "auto".to_string()
        } else {
            "normal".to_string()
        };
    }
    if segs.len() == 1 && segs[0] == "auto" {
        return "auto".to_string();
    }
    animation_range_computed_to_css(segs, side, font_size_px)
}

fn animation_range_computed_to_css(segs: &[String], side: AnimationRangeSide, font_size_px: f64) -> String {
    if segs.is_empty() {
        return "normal".to_string();
    }
    let mut out: Vec<String> = Vec::with_capacity(segs.len());
    for seg in segs {
        let Some(items) = parse_animation_range_side(seg, side) else {
            out.push(seg.clone());
            continue;
        };
        for item in items {
            match item.shape {
                AnimationRangeShape::Normal => out.push("normal".to_string()),
                AnimationRangeShape::Name(name, None) => out.push(name.as_str().to_string()),
                AnimationRangeShape::Name(name, Some(off)) => {
                    let computed = animation_range_offset_computed(&off, font_size_px);
                    if range_offset_elides(&computed, side) {
                        out.push(name.as_str().to_string());
                    } else {
                        out.push(format!("{} {}", name.as_str(), computed));
                    }
                }
                AnimationRangeShape::Offset(off) => out.push(animation_range_offset_computed(&off, font_size_px)),
            }
        }
    }
    out.join(", ")
}

/// animation-range 偏移 computed 变换：calc 形（face A canonical 恒带壳）
/// 走 [`parse_calc`]→[`LengthValue::Calc`]，其余走 [`parse_length`]（px/%/
/// em 等单位原子）；序列化经 [`length_to_css`]（% 保留、calc 同族折叠
/// 去壳、相对单位按 font-size resolve）。任一步不识别 → 保原文。
fn animation_range_offset_computed(off: &str, font_size_px: f64) -> String {
    let lv = if off.starts_with("calc(") {
        parse_calc(off).map(|expr| LengthValue::Calc(Box::new(expr)))
    } else {
        parse_length(off)
    };
    match lv {
        Some(lv) => {
            let s = length_to_css(&lv, font_size_px);
            if s.is_empty() { off.to_string() } else { s }
        }
        None => off.to_string(),
    }
}

/// 把解析后的 [`Color`]（render-foundation，u8 通道）序列化为 CSS 颜色串。不透明 →
/// `rgb(r, g, b)`；含透明度 → `rgba(r, g, b, a)`（a 为 0-1 小数，对齐 real browser
/// ——alpha 用最短十进制 roundtrip 形（Chrome 计算值序列化口径；u8 无法精确保存
/// 0.5*255=127.5，3 位四舍五入曾读 'rgba(0, 0, 255, 0.502)'，editing/run 值命令
/// 语料 forecolor qV 面实证；复用 canvas serialize_alpha 同一算法）。
pub(crate) fn color_to_css(c: &zero_render_foundation::color::Color) -> String {
    if c.a == 255 {
        format!("rgb({}, {}, {})", c.r, c.g, c.b)
    } else {
        format!(
            "rgba({}, {}, {}, {})",
            c.r,
            c.g,
            c.b,
            super::canvas::serialize_alpha(c.a)
        )
    }
}

/// color/background-color gCS 串化（css-color-4 §computed）：现代色形——
/// color() srgb 站/相对色 rgb 输出/color-mix in srgb——保 `color(srgb f64)`
/// canonical 形不坍缩 legacy u8（paint 臂注释同规约「computed 序列化保真由
/// computed_style 读原始变体」，本函数是其消费实现；f64 核
/// [`crate::paint::color`] mix_srgb_f64/resolve_relative_color_rgb_f64 不量化，
/// 键② 25.5/255=0.1 精确形依赖）。其余变体（Rgba/Named/Hsla/Transparent/
/// CurrentColor/非 srgb 空间）经 resolve_color_current 走既有 rgb/rgba u8
/// 串化零漂移。driving: random-computed 键②/键③——station 替换产物
/// concrete 色形落级联后计算值面唯一观察口。
/// <https://drafts.csswg.org/css-color-4/#computed-colors>
fn color_computed_to_css(c: &ColorValue, element_color: &ColorValue) -> String {
    match c {
        // 刀 k38434：动画 canonical 插值产物 ColorFunction(oklab) 保自形回读
        //（css-color-4 §serializing-oklab-oklch：L/a/b number 形 6 位有效数字
        // 去尾零、alpha<1 附 ` / A`）。该空间仅产自动画插值写槽（静态 color()
        // 语法白名单无 oklab，css-color-4 §9.1 预定义站集），故 echo 自形零
        // 既有面扰动。
        // <https://drafts.csswg.org/css-color-4/#serializing-oklab-oklch>
        ColorValue::ColorFunction(f) if f.space.as_ref() == "oklab" => {
            let mut s = format!(
                "oklab({} {} {})",
                format_num(f.comps[0], ""),
                format_num(f.comps[1], ""),
                format_num(f.comps[2], "")
            );
            if f.alpha < 1.0 {
                s.push_str(&format!(" / {}", format_num(f.alpha, "")));
            }
            s
        }
        ColorValue::ColorFunction(f) if f.space.as_ref() == "srgb" => color_function_to_css(f),
        ColorValue::Mix(spec) if spec.space == ColorMixSpace::Srgb => {
            let colors: Vec<zero_render_foundation::color::Color> = spec
                .sides
                .iter()
                .map(|s| crate::resolve_color_current(&s.color, element_color))
                .collect();
            let pcts: Vec<Option<f64>> = spec.sides.iter().map(|s| s.percentage).collect();
            color_srgb_form_to_css(crate::mix_srgb_f64(&colors, &pcts))
        }
        // 刀k38440：color-mix(in lch) host 通道 computed 保自形（css-color-5
        // §color-mix：mix 输出插值空间函数形，Chromium computed 口径
        // `lch(L C H / A)`）。作者样式表声明对 computed-color shim 不可见，仅本
        // 臂可及（driving: nested-color-mix-with-currentcolor——child inherit
        // 未解析 Mix 按自身 currentColor 重解析后两侧全黑 → `lch(0 0 none)`）。
        // 插值核 [`crate::mix_lch_f64`]（L/C alpha 预乘、无彩色 hue 功耗 none、
        // none carry + 位置权重顺序折返，与 shim `_zwCCResolveMix` 同规）。
        // 其余插值空间（oklch/lab/oklab/xyz/srgb-linear/hsl）host 形式缺口挂账。
        // <https://drafts.csswg.org/css-color-5/#color-mix>
        ColorValue::Mix(spec) if spec.space == ColorMixSpace::Lch => {
            let (l, c, h, alpha) = crate::mix_lch_f64(spec, element_color);
            lch_form_to_css(l, c, h, alpha)
        }
        ColorValue::RelativeColor(spec) if spec.func == RelativeColorFunc::Rgb => {
            let origin = crate::resolve_color_current(&spec.origin, element_color);
            color_srgb_form_to_css(crate::resolve_relative_color_rgb_f64(spec, origin))
        }
        // css-color-5 §relative-colors：`color(from <origin> srgb …)` 输出形 computed 保
        // color(srgb f64) canonical（srgb 为 0-1 恒等空间：Ref 通道 = origin 通道/255，
        // Num 通道 0-1 直取，无往返量化——legacy rgb 输出走既有 Rgb 臂）。alpha f64
        // 直取（Num 0-1 不经 u8 量化；paint 臂 resolve_rcs_alpha ×255 量化供渲染）。
        // driving: color-mix-variadic-computed-integration relative-color-origin 行。
        // <https://drafts.csswg.org/css-color-5/#relative-colors>
        ColorValue::RelativeColor(spec)
            if spec.func == RelativeColorFunc::Color && spec.space.as_deref() == Some("srgb") =>
        {
            let origin = crate::resolve_color_current(&spec.origin, element_color);
            let chans = [
                f64::from(origin.r) / 255.0,
                f64::from(origin.g) / 255.0,
                f64::from(origin.b) / 255.0,
            ];
            let pick = |i: usize| match spec.channels[i] {
                RcsChannel::Ref(r) => chans[r as usize],
                RcsChannel::Num(v) => v,
                RcsChannel::None => 0.0,
            };
            let alpha = match spec.alpha {
                RcsAlpha::Origin => f64::from(origin.a) / 255.0,
                RcsAlpha::Num(v) => v.clamp(0.0, 1.0),
                RcsAlpha::None => 0.0,
            };
            color_srgb_form_to_css([
                pick(0).clamp(0.0, 1.0) * 255.0,
                pick(1).clamp(0.0, 1.0) * 255.0,
                pick(2).clamp(0.0, 1.0) * 255.0,
                alpha,
            ])
        }
        _ => color_to_css(&crate::resolve_color_current(c, element_color)),
    }
}

/// [r,g,b (0-255), a (0-1)] → `color(srgb R G B[ / A])`（format_num 最短十
/// 进制，Chromium computed 口径同 [`color_function_to_css`]；alpha∈[0,1) 在
/// 括号内附 ` / A`——css-color-4 §serializing-color。刀k38438 前落在括号外，
/// 既有语料无 alpha<1 经此路故未暴露）。
/// <https://drafts.csswg.org/css-color-4/#serializing-color>
fn color_srgb_form_to_css(m: [f64; 4]) -> String {
    let mut s = format!(
        "color(srgb {} {} {}",
        format_num(m[0] / 255.0, ""),
        format_num(m[1] / 255.0, ""),
        format_num(m[2] / 255.0, "")
    );
    if m[3] < 1.0 {
        s.push_str(&format!(" / {}", format_num(m[3], "")));
    }
    s.push(')');
    s
}

/// color-mix(in lch) 插值产物 → `lch(L C H[ / A])` computed 形（css-color-4
/// §serializing-lab-lch 现代语法 + Chromium computed 口径，刀k38440；与
/// computed-color shim `_zwCCSerialLab`/`_zwCCAlphaStr` 同规）：三通道 8 位有效
/// 数字去尾零（镜像 shim `_zwCCNum`，与既有 [`format_num`] 6 位口径不同——
/// lab 族 computed 断言面 8 位 round-trip 锚）、hue None 保形 `none`（无彩色
/// 侧功耗规则，[`crate::mix_lch_f64`]）、alpha ≥1 省略 / ≤0 `0` / 其余 8 位。
/// driving: nested-color-mix-with-currentcolor（host 通道）。
/// <https://drafts.csswg.org/css-color-4/#serializing-lab-lch>
fn lch_form_to_css(l: f64, c: f64, h: Option<f64>, alpha: f64) -> String {
    let hue = h.map_or_else(|| "none".to_string(), format_num_8sig);
    let mut s = format!("lch({} {} {}", format_num_8sig(l), format_num_8sig(c), hue);
    if alpha >= 1.0 {
        s.push(')');
    } else if alpha <= 0.0 {
        s.push_str(" / 0)");
    } else {
        s.push_str(&format!(" / {})", format_num_8sig(alpha)));
    }
    s
}

/// 8 位有效数字去尾零（css-color-4 number serialization；镜像 shim `_zwCCNum`
/// `toPrecision(8)`——`0.1`→`0.1`、`100`→`100`、`25`→`25`）。与 [`format_num`]
/// 的 6 位口径（css-values-4 number serialization，长度族）分治：lab 族
/// computed 断言面按 8 位 round-trip 锚。调用域 L/C/hue/alpha 均 |v|<1e8，
/// 无科学计数到达路径（同 [`format_num`] 大数量级口径 FIXME 挂账）。
pub(crate) fn format_num_8sig(v: f64) -> String {
    if v == 0.0 {
        return "0".to_string();
    }
    let decimals = (7 - v.abs().log10().floor() as i32).max(0);
    let f = 10f64.powi(decimals);
    let r = (v * f).round() / f;
    if r == r.trunc() {
        return format!("{}", r as i64);
    }
    let d = (7 - r.abs().log10().floor() as i32).max(0) as usize;
    format!("{:.*}", d, r)
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

/// caret-color：CSS UI 光标颜色（auto | <color>）。Auto→auto（CSS UI 4 初值，Chromium 返 auto）；
/// Color→经 [`crate::resolve_color_current`] 解析 currentcolor 后 rgb/rgba（复用 R2705 颜色路径）；
/// 两值形式→空格连接两值序列化（css-ui-4 §5.2.2）。
fn caret_color_to_css(c: &CaretColorComputedValue, element_color: &ColorValue) -> String {
    match c {
        CaretColorComputedValue::Auto => "auto".to_string(),
        CaretColorComputedValue::Color(col) => color_to_css(&crate::resolve_color_current(col, element_color)),
        CaretColorComputedValue::TwoValue(a, b) => format!(
            "{} {}",
            caret_color_to_css(a, element_color),
            caret_color_to_css(b, element_color)
        ),
    }
}

/// caret-shape：CSS UI caret 形状（css-ui-4 §5.2.3，auto | bar | block | underscore）。
fn caret_shape_to_css(s: &CaretShapeComputedValue) -> String {
    match s {
        CaretShapeComputedValue::Auto => "auto".to_string(),
        CaretShapeComputedValue::Bar => "bar".to_string(),
        CaretShapeComputedValue::Block => "block".to_string(),
        CaretShapeComputedValue::Underscore => "underscore".to_string(),
    }
}

/// accent-color：CSS UI 表单控件强调色（auto | <color>）。Auto→auto；Color→rgb/rgba（复用 R2705）。
fn accent_color_to_css(a: &AccentColorComputedValue, element_color: &ColorValue) -> String {
    match a {
        AccentColorComputedValue::Auto => "auto".to_string(),
        AccentColorComputedValue::Color(col) => color_to_css(&crate::resolve_color_current(col, element_color)),
    }
}

/// text-align-last：CSS Text 最后一行对齐单值序列化。初值 auto。
fn text_align_last_to_css(t: &TextAlignLastValue) -> String {
    match t {
        TextAlignLastValue::Auto => "auto",
        TextAlignLastValue::Start => "start",
        TextAlignLastValue::End => "end",
        TextAlignLastValue::Left => "left",
        TextAlignLastValue::Right => "right",
        TextAlignLastValue::Center => "center",
        TextAlignLastValue::Justify => "justify",
        // match-parent 静态回显（css-text-3 §6.2；computed 页
        // test_computed_value("text-align-last","match-parent") echo 闭环——
        // 父语义解析在 layout resolve_text_align_last 消费，gCS 面保枚举串，
        // 刀 k38374）。
        TextAlignLastValue::MatchParent => "match-parent",
    }
    .to_string()
}

/// resize：CSS UI 可调整尺寸单值序列化。初值 none。
fn resize_to_css(r: &ResizeValue) -> String {
    match r {
        ResizeValue::None => "none",
        ResizeValue::Both => "both",
        ResizeValue::Horizontal => "horizontal",
        ResizeValue::Vertical => "vertical",
        ResizeValue::Block => "block",
        ResizeValue::Inline => "inline",
    }
    .to_string()
}

/// appearance：CSS Basic UI 控件外观单值序列化。CamelCase→kebab-case。初值 auto。
fn appearance_to_css(a: &AppearanceComputedValue) -> String {
    match a {
        AppearanceComputedValue::None => "none",
        AppearanceComputedValue::Auto => "auto",
        AppearanceComputedValue::Button => "button",
        AppearanceComputedValue::Checkbox => "checkbox",
        AppearanceComputedValue::Listbox => "listbox",
        AppearanceComputedValue::Menulist => "menulist",
        AppearanceComputedValue::MenulistButton => "menulist-button",
        AppearanceComputedValue::Meter => "meter",
        AppearanceComputedValue::ProgressBar => "progress-bar",
        AppearanceComputedValue::PushButton => "push-button",
        AppearanceComputedValue::Radio => "radio",
        AppearanceComputedValue::Searchfield => "searchfield",
        AppearanceComputedValue::SliderHorizontal => "slider-horizontal",
        AppearanceComputedValue::SquareButton => "square-button",
        AppearanceComputedValue::Textarea => "textarea",
        AppearanceComputedValue::Textfield => "textfield",
        // HTML § customizable select：base appearance 关键字 gCS echo（支持检测门）。
        AppearanceComputedValue::BaseSelect => "base-select",
    }
    .to_string()
}

/// box-decoration-break：CSS Box 装饰断行单值序列化。初值 slice。
fn box_decoration_break_to_css(b: &BoxDecorationBreakValue) -> String {
    match b {
        BoxDecorationBreakValue::Slice => "slice",
        BoxDecorationBreakValue::Clone => "clone",
    }
    .to_string()
}

/// scrollbar-width：CSS Scrollbars 单值序列化。初值 auto（CSS 规范；ZeroWeb 一致）。
fn scrollbar_width_to_css(s: &ScrollbarWidthComputedValue) -> String {
    match s {
        ScrollbarWidthComputedValue::Auto => "auto",
        ScrollbarWidthComputedValue::Thin => "thin",
        ScrollbarWidthComputedValue::None => "none",
    }
    .to_string()
}

/// scrollbar-gutter：CSS Overflow 4 单值序列化。初值 auto；StableBothEdges→`stable both-edges`。
fn scrollbar_gutter_to_css(s: &ScrollbarGutterComputedValue) -> String {
    match s {
        ScrollbarGutterComputedValue::Auto => "auto",
        ScrollbarGutterComputedValue::Stable => "stable",
        ScrollbarGutterComputedValue::StableBothEdges => "stable both-edges",
    }
    .to_string()
}

/// touch-action：CSS Pointer Events 单值序列化。初值 auto；PanXPanY→`pan-x pan-y`（空格分隔）。
fn touch_action_to_css(t: &TouchActionValue) -> String {
    match t {
        TouchActionValue::Auto => "auto",
        TouchActionValue::None => "none",
        TouchActionValue::PanX => "pan-x",
        TouchActionValue::PanY => "pan-y",
        TouchActionValue::PanXPanY => "pan-x pan-y",
        TouchActionValue::Manipulation => "manipulation",
    }
    .to_string()
}

/// CSS2 page-break-before/after/inside 单值序列化。
fn page_break_value_to_css(b: &PageBreakValue) -> String {
    match b {
        PageBreakValue::Auto => "auto",
        PageBreakValue::Always => "always",
        PageBreakValue::Avoid => "avoid",
        PageBreakValue::Left => "left",
        PageBreakValue::Right => "right",
    }
    .to_string()
}

/// break-before / break-after：CSS Fragmentation 单值序列化（共享 [`BreakValue`]）。
/// 初值 auto。CamelCase→kebab：AvoidPage→avoid-page、AvoidColumn→avoid-column。
fn break_value_to_css(b: &BreakValue) -> String {
    match b {
        BreakValue::Auto => "auto",
        BreakValue::Avoid => "avoid",
        BreakValue::Column => "column",
        BreakValue::Page => "page",
        BreakValue::AvoidPage => "avoid-page",
        BreakValue::AvoidColumn => "avoid-column",
        BreakValue::Region => "region",
        BreakValue::Left => "left",
        BreakValue::Right => "right",
        BreakValue::Recto => "recto",
        BreakValue::Verso => "verso",
    }
    .to_string()
}

/// break-inside：CSS Fragmentation 单值序列化。初值 auto。
fn break_inside_to_css(b: &BreakInsideValue) -> String {
    match b {
        BreakInsideValue::Auto => "auto",
        BreakInsideValue::Avoid => "avoid",
        BreakInsideValue::AvoidPage => "avoid-page",
        BreakInsideValue::AvoidColumn => "avoid-column",
        BreakInsideValue::AvoidRegion => "avoid-region",
    }
    .to_string()
}

/// grid-auto-flow：CSS Grid 自动放置算法单值序列化。初值 row；dense 组合为多词值。
/// 简写序列化规则（CSS Grid §3.5.3）：`row dense` 组合序列化为 `dense`——row 关键字
/// 仅在与 dense 同书时被省略（`column dense` 全保）；语料 grid-auto-flow 锚定。
fn grid_auto_flow_to_css(g: &GridAutoFlowValue) -> String {
    match g {
        GridAutoFlowValue::Row => "row",
        GridAutoFlowValue::Column => "column",
        GridAutoFlowValue::RowDense => "dense",
        GridAutoFlowValue::ColumnDense => "column dense",
    }
    .to_string()
}

/// container-type：CSS Containment 容器类型单值序列化。初值 normal。
fn container_type_to_css(c: &ContainerType) -> String {
    match c {
        ContainerType::Normal => "normal",
        ContainerType::Size => "size",
        ContainerType::InlineSize => "inline-size",
    }
    .to_string()
}

/// tab-size：CSS Text 制表符宽度。Number→无单位整数；Length→经 [`length_to_css`] px。
/// 初值 Number(8) → `8`（CSS 规范初值 8，Chromium getComputedStyle 返 `8`）。
fn tab_size_to_css(t: &TabSizeValue, font_size_px: f64) -> String {
    match t {
        TabSizeValue::Number(n) => format!("{n}"),
        TabSizeValue::Length(lv) => length_to_css(lv, font_size_px),
    }
}

/// border-spacing：CSS Table 单元格间距。两个 px 值；水平==垂直时 Chromium 返单值 `Xpx`，
/// 否则 `Xpx Ypx`。初值 0px。**补齐 table 簇**（table-layout/caption-side/border-collapse/empty-cells）。
fn border_spacing_to_css(s: &BorderSpacingComputedValue) -> String {
    let h = format_num(s.horizontal as f64, "px");
    if s.horizontal == s.vertical {
        h
    } else {
        format!("{} {}", h, format_num(s.vertical as f64, "px"))
    }
}

/// list-style-image：CSS List 列表标记图。None→none；Url(s)→`url("<s>")`（对齐 Chromium 引号形式）。
/// **补齐 list-style 簇**（type/position 已覆，+image）。g46/R5596：ImageSet 走
/// background 同款 image-set computed 串化（css-images-4 #image-set-notation）。
fn list_style_image_to_css(i: &ListStyleImageComputedValue, element_color: &ColorValue, font_size_px: f64) -> String {
    match i {
        ListStyleImageComputedValue::None => "none".to_string(),
        // light-dark() 支内 none 的 computed 展开（css-color-5 #valdef-light-dark-none）。
        ListStyleImageComputedValue::TransparentImage => "image(rgba(0, 0, 0, 0))".to_string(),
        ListStyleImageComputedValue::Url(u) => format!("url(\"{u}\")"),
        ListStyleImageComputedValue::ImageSet(is) => image_set_to_css(is, element_color, font_size_px),
    }
}

/// `font-size-adjust` 的 computed serialization。刀 k324：默认 metric
/// ex-height 省略前缀（css-fonts-5 #font-size-adjust-prop 单值形默认 basis；
/// WPT parsing font-size-adjust-computed 钉形「default basis 'ex-height'
/// omitted from serialization」——`ex-height 0.5` → `0.5`、`cap-height 0.8`
/// 保前缀）。结构体 metric 槽不动（渲染消费 [`crate::text_metrics`] 按
/// None→ExHeight 同默认，串化仅字面形）。
fn font_size_adjust_to_css(f: &FontSizeAdjustValue) -> String {
    match f {
        FontSizeAdjustValue::None => "none".to_string(),
        FontSizeAdjustValue::Adjust { metric, basis } => {
            let metric = metric.and_then(|metric| match metric {
                FontSizeAdjustMetric::ExHeight => None,
                FontSizeAdjustMetric::CapHeight => Some("cap-height "),
                FontSizeAdjustMetric::ChWidth => Some("ch-width "),
                FontSizeAdjustMetric::IcWidth => Some("ic-width "),
                FontSizeAdjustMetric::IcHeight => Some("ic-height "),
            });
            let basis = match basis {
                FontSizeAdjustBasis::Number(value) => format_num(*value, ""),
                FontSizeAdjustBasis::FromFont => "from-font".to_string(),
                // 刀k326：延迟 calc 形 fail-closed 保原文（计算值解析不可决时）。
                FontSizeAdjustBasis::Calc(raw) => raw.clone(),
            };
            format!("{}{basis}", metric.unwrap_or_default())
        }
    }
}

/// border-image-source：CSS Border Image 源图。None→none；Url(s)→`url("<s>")`（复用 R2735
/// list-style-image 的引号形式，对齐 Chromium）。补齐 border-image 子簇（slice/width/repeat/outset
/// 仍残余，需 track-list/数值序列化）。
fn border_image_source_to_css(
    s: &BorderImageSourceComputedValue,
    element_color: &ColorValue,
    font_size_px: f64,
) -> String {
    use zero_css_parser::values::GradientValue;
    match s {
        BorderImageSourceComputedValue::None => "none".to_string(),
        // light-dark() 支内 none 的 computed 展开（css-color-5 #valdef-light-dark-none）。
        BorderImageSourceComputedValue::TransparentImage => "image(rgba(0, 0, 0, 0))".to_string(),
        BorderImageSourceComputedValue::Url(u) => format!("url(\"{u}\")"),
        BorderImageSourceComputedValue::Gradient(GradientValue::Linear(g)) => {
            linear_gradient_to_css(g, element_color, font_size_px)
        }
        BorderImageSourceComputedValue::Gradient(GradientValue::Radial(g)) => {
            radial_gradient_to_css(g, element_color, font_size_px)
        }
        BorderImageSourceComputedValue::Gradient(GradientValue::Conic(g)) => {
            conic_gradient_to_css(g, element_color, font_size_px)
        }
        // R5024：filter() 图像函数——`filter(<image>, <filter-list>?)`；列表空省略
        // 第二参（filter-effects-1 #funcdef-filter 语法，与 R5021 背景/R5022 content 同式）。
        BorderImageSourceComputedValue::Filtered { image, filters } => {
            let inner = border_image_source_to_css(image, element_color, font_size_px);
            if filters.is_empty() {
                format!("filter({inner})")
            } else {
                let list = filters
                    .iter()
                    .map(|f| filter_function_to_css(f, element_color))
                    .collect::<Vec<_>>()
                    .join(" ");
                format!("filter({inner}, {list})")
            }
        }
    }
}

/// 4 值 CSSOM 最小化（字符串版，供 border-image slice/width/outset 复用）：
/// 全等→1 / top==bottom&&right==left→2 / right==left→3 / 否则 4。
pub(crate) fn box4_str_min(top: &str, right: &str, bottom: &str, left: &str) -> String {
    if top == right && right == bottom && bottom == left {
        top.to_string()
    } else if top == bottom && right == left {
        format!("{top} {right}")
    } else if right == left {
        format!("{top} {right} {bottom}")
    } else {
        format!("{top} {right} {bottom} {left}")
    }
}

/// border-image-slice：CSS Border Image §3.2。Number→`n` / Percent→`n%`；4 值最小化；fill 真→末尾 ` fill`。
/// Chromium 150 oracle：默认→`"100%"`、`10 20 30 40`→`"10 20 30 40"`、`10% fill`→`"10% fill"`。
fn border_image_slice_to_css(s: &BorderImageSliceComputedValue) -> String {
    let cmp = |c: &BorderImageSliceComputedComponent| match c {
        BorderImageSliceComputedComponent::Number(n) => format_num(*n as f64, ""),
        BorderImageSliceComputedComponent::Percent(n) => format_num(*n as f64, "%"),
    };
    let mut out = box4_str_min(&cmp(&s.top), &cmp(&s.right), &cmp(&s.bottom), &cmp(&s.left));
    if s.fill {
        out.push_str(" fill");
    }
    out
}

/// border-image-width：Auto→`auto` / Number→`n` / Length→px / Percent→`n%`；4 值最小化。
/// Chromium 150 oracle：默认→`"1"`、`10px 20px`→`"10px 20px"`、`auto`→`"auto"`。
fn border_image_width_to_css(w: &BorderImageWidthComputedValue) -> String {
    let cmp = |c: &BorderImageWidthComputedComponent| match c {
        BorderImageWidthComputedComponent::Auto => "auto".to_string(),
        BorderImageWidthComputedComponent::Number(n) => format_num(*n as f64, ""),
        BorderImageWidthComputedComponent::Length(px) => format_num(*px as f64, "px"),
        BorderImageWidthComputedComponent::Percent(n) => format_num(*n as f64, "%"),
    };
    box4_str_min(&cmp(&w.top), &cmp(&w.right), &cmp(&w.bottom), &cmp(&w.left))
}

/// border-image-outset：Number→`n` / Length→px；4 值最小化。Chromium 150 oracle：默认→`"0"`、`5px 10px`→`"5px 10px"`。
fn border_image_outset_to_css(o: &BorderImageOutsetComputedValue) -> String {
    let cmp = |c: &BorderImageOutsetComputedComponent| match c {
        BorderImageOutsetComputedComponent::Number(n) => format_num(*n as f64, ""),
        BorderImageOutsetComputedComponent::Length(px) => format_num(*px as f64, "px"),
    };
    box4_str_min(&cmp(&o.top), &cmp(&o.right), &cmp(&o.bottom), &cmp(&o.left))
}

/// border-image-repeat：水平/垂直；stretch/repeat/round/space。相等→单值，否则 `"horizontal vertical"`。
/// Chromium 150 oracle：默认→`"stretch"`、`round repeat`→`"round repeat"`。
fn border_image_repeat_mode_str(m: &BorderImageRepeatComputedMode) -> &'static str {
    match m {
        BorderImageRepeatComputedMode::Stretch => "stretch",
        BorderImageRepeatComputedMode::Repeat => "repeat",
        BorderImageRepeatComputedMode::Round => "round",
        BorderImageRepeatComputedMode::Space => "space",
    }
}

fn border_image_repeat_to_css(r: &BorderImageRepeatComputedValue) -> String {
    let h = border_image_repeat_mode_str(&r.horizontal);
    let v = border_image_repeat_mode_str(&r.vertical);
    if h == v { h.to_string() } else { format!("{h} {v}") }
}

/// `border-image` 简写：5 子分量 CSSOM 重组。Chromium 150 oracle 锚定：
/// `border-image-source==none` → 整值 `"none"`（不论其余子分量是否非初值）；
/// 否则恒全量 `"<source> <slice> / <width> / <outset> <repeat>"`（不省初值，width/outset 各独占一个 `/`）。
/// 复用 4 切片族 longhand 序列化（slice/width/outset/repeat）+ source 序列化。
fn border_image_shorthand_to_css(style: &ComputedStyle, element_color: &ColorValue, font_size_px: f64) -> String {
    if matches!(style.border_image_source, BorderImageSourceComputedValue::None) {
        return "none".to_string();
    }
    format!(
        "{} {} / {} / {} {}",
        border_image_source_to_css(&style.border_image_source, element_color, font_size_px),
        border_image_slice_to_css(&style.border_image_slice),
        border_image_width_to_css(&style.border_image_width),
        border_image_outset_to_css(&style.border_image_outset),
        border_image_repeat_to_css(&style.border_image_repeat),
    )
}

/// `mask-border` 简写：css-masking-1 §3.4 重组，同构复用 border-image 简写口径
/// （source==none → 整值 "none"；否则全量 `"source slice / width / outset repeat"`）。
fn mask_border_shorthand_to_css(style: &ComputedStyle, element_color: &ColorValue, font_size_px: f64) -> String {
    if matches!(style.mask_border_source, BorderImageSourceComputedValue::None) {
        return "none".to_string();
    }
    format!(
        "{} {} / {} / {} {}",
        border_image_source_to_css(&style.mask_border_source, element_color, font_size_px),
        border_image_slice_to_css(&style.mask_border_slice),
        border_image_width_to_css(&style.mask_border_width),
        border_image_outset_to_css(&style.mask_border_outset),
        border_image_repeat_to_css(&style.mask_border_repeat),
    )
}

/// quotes：CSS Generated Content 引号。None→none；Auto（初值）→auto；Pairs→逐对开/闭串空格分隔
/// 双引号化（复用 [`css_string_to_css`] 转义 `\`/`"`/换行），对齐 Chromium getComputedStyle
///（`quotes: "«" "»" "‹" "›"` → `"«" "»" "‹" "›"`）。
fn quotes_to_css(q: &QuotesComputedValue) -> String {
    match q {
        QuotesComputedValue::None => "none".to_string(),
        QuotesComputedValue::Auto => "auto".to_string(),
        QuotesComputedValue::Pairs(pairs) => pairs
            .iter()
            .flat_map(|(open, close)| [css_string_to_css(open), css_string_to_css(close)])
            .collect::<Vec<_>>()
            .join(" "),
    }
}

// ── CSS Multi-column 簇（R2737）──────────────────────────────────────────
// column-gap 已由 length 族（R2707）覆盖；此处补 rule-width/style/color + count/width/fill/span。

/// column-rule-width 标量串化：CSS Multi-column 分隔线宽度。Medium/Thin/Thick→对齐 Chromium used px
///（3px/1px/5px，CSS Border 的常规 UA 初始值）；Length→px（经 length_to_css）。**column-rule-width 的
/// computed 值独立于 column-rule-style**——Chromium 对 style=none/hidden 仍返 medium→3px（R2755 oracle
/// 核实），与 border-width 的 none/hidden→used 0px 语义**不同**（R2737 曾误套 border-width 规则致 diverge）。
fn column_rule_width_to_css(w: &zero_css_parser::values::ColumnRuleWidthValue, font_size_px: f64) -> String {
    match w {
        zero_css_parser::values::ColumnRuleWidthValue::Medium => "3px".to_string(),
        zero_css_parser::values::ColumnRuleWidthValue::Thin => "1px".to_string(),
        zero_css_parser::values::ColumnRuleWidthValue::Thick => "5px".to_string(),
        zero_css_parser::values::ColumnRuleWidthValue::Length(l) => length_to_css(l, font_size_px),
    }
}

/// rule-width 列表 computed 串化（css-gaps-1 §column-row-rule-width）：单段
/// 平宽走既有标量路径（multicol 纯宽声明串化零漂移）；列表/重复形结构串化
///（逐段 resolve，repeat/auto/calc 计数保形折叠，css-parser 单点）。
/// pub(crate)：animation 隐式边界帧 underlying 补键同源复用。
/// https://drafts.csswg.org/css-gaps-1/#column-row-rule-width
pub(crate) fn rule_width_list_to_gcs(
    segments: &[zero_css_parser::values::RuleWidthSegment],
    font_size_px: f64,
) -> String {
    if let Some(w) = zero_css_parser::values::rule_width_list_single_width(segments) {
        return column_rule_width_to_css(w, font_size_px);
    }
    zero_css_parser::values::rule_width_list_to_css(segments, &|w| column_rule_width_to_css(w, font_size_px))
        .unwrap_or_default()
}

/// rule-width 列表 computed 串化（gCS 读面专用，css-gaps-1 §column-row-rule-width）：
/// **静态 computed 值 repeat 结构保形**（gap-decorations-{width,color}-computed
/// 解析页钉；"Repeaters should expand" 仅属过渡/动画插值输出臂——端点插值器
/// split 展开有限 repeat，registry eased==1 rule 族回落臂输出展开形）。
/// 本变体=列表项与 row 单值 px 取整（corpus 字面量钉：列表项 `22.5px`→`22px`、
/// row 单值 `58.5px`→`58px`——column 单值小数保形，css-multicol
/// column-rule-width-interpolation 页 `8.1px` 铁锚）。
/// 指定值面（inline CSSOM 简写重组等）沿用 [`rule_width_list_to_gcs`] 原样。
// https://drafts.csswg.org/css-gaps-1/#column-row-rule-width
fn rule_width_list_to_gcs_computed(
    segments: &[zero_css_parser::values::RuleWidthSegment],
    font_size_px: f64,
    is_row: bool,
) -> String {
    if let Some(w) = zero_css_parser::values::rule_width_list_single_width(segments) {
        if is_row && let zero_css_parser::values::ColumnRuleWidthValue::Length(LengthValue::Px(p)) = w {
            return format!("{}px", p.trunc());
        }
        return column_rule_width_to_css(w, font_size_px);
    }
    zero_css_parser::values::rule_width_list_to_css(segments, &|w| {
        if let zero_css_parser::values::ColumnRuleWidthValue::Length(LengthValue::Px(p)) = w {
            format!("{}px", p.trunc())
        } else {
            column_rule_width_to_css(w, font_size_px)
        }
    })
    .unwrap_or_default()
}

/// rule-color 列表 computed 串化（gCS 读面专用）：静态 computed 值 repeat 结构
/// 保形（同 [`rule_width_list_to_gcs_computed`] 头注口径——展开仅属插值输出）；
/// 色值串化走 [`rule_color_list_to_gcs`]（rgba 舍入既有）。当前与本函数同构
/// （色值无 px 取整面），独立成点保 computed 指定两面分叉位。
fn rule_color_list_to_gcs_computed(
    segments: &[zero_css_parser::values::RuleColorSegment],
    element_color: &ColorValue,
) -> String {
    rule_color_list_to_gcs(segments, element_color)
}

// ── css-gaps-1 §inset：rule-inset 槽 gCS computed 串化 ────────────────────

/// 单槽 computed 串化：overlap-join 保关键字；LP 经 [`length_to_css`] 单源
///（em/vmin 等相对单位按字号/视口解析 px、纯 px calc 静态求值、% /含 % calc
/// 保形——语料 computed 页 font 40px `0.5em`→`20px`、`calc(10px + 0.5em)`→
/// `30px`、`calc(25% + 10px)` 保形钉）。
/// https://drafts.csswg.org/css-gaps-1/#inset
fn rule_inset_component_to_gcs_computed(c: &zero_css_parser::values::RuleInsetComponent, font_size_px: f64) -> String {
    match c {
        zero_css_parser::values::RuleInsetComponent::OverlapJoin => "overlap-join".to_string(),
        zero_css_parser::values::RuleInsetComponent::Length(lv) => length_to_css(lv, font_size_px),
    }
}

/// 四槽 computed 重组（canonical 形）：四槽串化全等 → 单值；否则恒
/// `cap-start cap-end / junction-start junction-end`（侧内等值不折叠，
/// 语料 `10px / 20px` → `10px 10px / 20px 20px` 钉）。
fn rule_inset_quad_recomb_to_gcs(
    cap_start: &zero_css_parser::values::RuleInsetComponent,
    cap_end: &zero_css_parser::values::RuleInsetComponent,
    junction_start: &zero_css_parser::values::RuleInsetComponent,
    junction_end: &zero_css_parser::values::RuleInsetComponent,
    font_size_px: f64,
) -> String {
    let cs = rule_inset_component_to_gcs_computed(cap_start, font_size_px);
    let ce = rule_inset_component_to_gcs_computed(cap_end, font_size_px);
    let js = rule_inset_component_to_gcs_computed(junction_start, font_size_px);
    let je = rule_inset_component_to_gcs_computed(junction_end, font_size_px);
    if cs == ce && ce == js && js == je {
        return cs;
    }
    format!("{cs} {ce} / {js} {je}")
}

/// 槽对 computed 重组（cap/junction/start/end 简写轴内）：等值 → 单值；
/// 否则 `start end`。
fn rule_inset_pair_recomb_to_gcs(
    a: &zero_css_parser::values::RuleInsetComponent,
    b: &zero_css_parser::values::RuleInsetComponent,
    font_size_px: f64,
) -> String {
    let sa = rule_inset_component_to_gcs_computed(a, font_size_px);
    let sb = rule_inset_component_to_gcs_computed(b, font_size_px);
    if sa == sb { sa } else { format!("{sa} {sb}") }
}

/// rule-style 列表 computed 串化（css-gaps-1 §column-row-rule-style）：单段
/// 平样式走既有关键字路径；列表/重复形结构串化。
fn rule_style_list_to_gcs(segments: &[zero_css_parser::values::RuleStyleSegment]) -> String {
    if let Some(s) = zero_css_parser::values::rule_style_list_single_style(segments) {
        return column_rule_style_str(s);
    }
    zero_css_parser::values::rule_style_list_to_css(segments).unwrap_or_default()
}

/// 三维度列表结构对齐判定（css-gaps-1 简写重组前置门，csswg-drafts#12201）：
/// 段数相等；逐段三维度同为 Plain，或同为 Repeat 且计数（折叠口径，
/// `repeat(calc(5 + 3),…)` ≡ `repeat(8,…)`）与循环体长度全等。
/// pub(crate)：inline CSSOM（css_style_declaration 读面重组）同规则复用。
/// https://drafts.csswg.org/css-gaps-1/#rule-shorthand-properties
pub(crate) fn gap_rule_lists_aligned(
    width: &[zero_css_parser::values::RuleWidthSegment],
    style_val: &[zero_css_parser::values::RuleStyleSegment],
    color: &[zero_css_parser::values::RuleColorSegment],
) -> bool {
    if width.len() != style_val.len() || width.len() != color.len() {
        return false;
    }
    for i in 0..width.len() {
        match (&width[i], &style_val[i], &color[i]) {
            (
                zero_css_parser::values::RuleWidthSegment::Plain(..),
                zero_css_parser::values::RuleStyleSegment::Plain(..),
                zero_css_parser::values::RuleColorSegment::Plain(..),
            ) => {}
            (
                zero_css_parser::values::RuleWidthSegment::Repeat { count, widths },
                zero_css_parser::values::RuleStyleSegment::Repeat { count: sc, styles },
                zero_css_parser::values::RuleColorSegment::Repeat { count: cc, colors },
            ) => {
                let head = |c: &zero_css_parser::values::RuleRepeatCount| c.to_css_head().unwrap_or_default();
                if head(count) != head(sc)
                    || head(count) != head(cc)
                    || widths.len() != styles.len()
                    || widths.len() != colors.len()
                {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

/// row-rule/rule 简写重组（css-gaps-1 §rule-shorthand-properties computed
/// 形）：width/style/color 三维度列表逐段 zip，段内 `width style(!none)
/// color` 空格拼接；repeat 结构保形（段循环体逐项拼接，WPT computed 页
/// `repeat(auto, 5px solid rgb(0, 0, 255))` 恒等钉）。三 longhand 结构
/// 不齐（longhand 各自覆写后）→ 简写空串（csswg#12201，非平铺）。
/// https://drafts.csswg.org/css-gaps-1/#rule-shorthand-properties
fn gap_rule_recomb_to_css(
    width: &[zero_css_parser::values::RuleWidthSegment],
    style_val: &[zero_css_parser::values::RuleStyleSegment],
    color: &[zero_css_parser::values::RuleColorSegment],
    element_color: &ColorValue,
    font_size_px: f64,
) -> String {
    if !gap_rule_lists_aligned(width, style_val, color) {
        // 结构失配：三 longhand 无法恒等重组 → 简写空串（csswg#12201；
        // WPT from-longhands 页 row 侧 6 钉——Plain/Repeat 混段、计数不齐、
        // 循环体长度不齐均空串）。
        return String::new();
    }
    let style_item = |s: &zero_css_parser::values::RuleStyleSegment| -> Option<String> {
        let single = zero_css_parser::values::rule_style_list_single_style(std::slice::from_ref(s));
        let first = single.or_else(|| zero_css_parser::values::rule_style_list_first_style(std::slice::from_ref(s)));
        match first {
            Some(zero_css_parser::values::ColumnRuleStyleValue::None) | None => None,
            Some(_) => Some(rule_style_list_to_gcs(std::slice::from_ref(s))),
        }
    };
    let color_item = |c: &zero_css_parser::values::RuleColorSegment| -> String {
        rule_color_list_to_gcs(std::slice::from_ref(c), element_color)
    };
    let width_item = |w: &zero_css_parser::values::RuleWidthSegment| -> String {
        rule_width_list_to_gcs(std::slice::from_ref(w), font_size_px)
    };
    let mut parts = Vec::with_capacity(width.len());
    for (w, (s, c)) in width.iter().zip(style_val.iter().zip(color.iter())) {
        match (w, s, c) {
            (
                zero_css_parser::values::RuleWidthSegment::Repeat { count, widths },
                zero_css_parser::values::RuleStyleSegment::Repeat { count: sc, styles },
                zero_css_parser::values::RuleColorSegment::Repeat { count: cc, colors },
            ) if {
                // 计数折叠口径（前置门已保证三维度可对齐；此处防 Calc/N
                // 结构异形混段误入平值臂）。
                let head = |c: &zero_css_parser::values::RuleRepeatCount| c.to_css_head().unwrap_or_default();
                head(sc) == head(cc) && head(count) == head(sc)
            } =>
            {
                // repeat 体逐项 `w s c` 拼接（体长取宽度维，style/color 截断对齐）。
                let items: Vec<String> = widths
                    .iter()
                    .enumerate()
                    .map(|(i, wi)| {
                        let mut item = column_rule_width_to_css(wi, font_size_px);
                        if let Some(sv) = styles
                            .get(i)
                            .filter(|sv| !matches!(sv, zero_css_parser::values::ColumnRuleStyleValue::None))
                        {
                            item.push(' ');
                            item.push_str(&column_rule_style_str(sv));
                        }
                        if let Some(cv) = colors.get(i) {
                            item.push(' ');
                            item.push_str(&color_to_css(&crate::resolve_color_current(cv, element_color)));
                        }
                        item
                    })
                    .collect();
                match count.to_css_head() {
                    Some(head) => parts.push(format!("repeat({}, {})", head, items.join(", "))),
                    None => return String::new(),
                }
            }
            _ => {
                let mut item = width_item(w);
                if let Some(sv) = style_item(s) {
                    item.push(' ');
                    item.push_str(&sv);
                }
                item.push(' ');
                item.push_str(&color_item(c));
                parts.push(item);
            }
        }
    }
    parts.join(", ")
}

/// column-rule-style：CSS Multi-column 分隔线样式（10 关键字，同 border-style 语义；css-gaps-1
/// 列表模型下计算字段直接携带 css-parser [`ColumnRuleStyleValue`]）。
fn column_rule_style_str(s: &zero_css_parser::values::ColumnRuleStyleValue) -> String {
    zero_css_parser::values::line_style_str(s).to_string()
}

/// column-count：CSS Multi-column 列数。Auto→auto；Number(n)→无单位正整数（对齐 Chromium）。
fn column_count_to_css(c: &ColumnCountComputedValue) -> String {
    match c {
        ColumnCountComputedValue::Auto => "auto".to_string(),
        ColumnCountComputedValue::Number(n) => n.to_string(),
    }
}

/// column-width：CSS Multi-column 列宽。Auto→auto；Length→px（经 length_to_css 解析残余相对单位）。
fn column_width_to_css(w: &ColumnWidthComputedValue, font_size_px: f64) -> String {
    match w {
        ColumnWidthComputedValue::Auto => "auto".to_string(),
        ColumnWidthComputedValue::Length(l) => length_to_css(l, font_size_px),
    }
}

/// column-height：css-multicol-2 §4.2 列块向高。Auto→auto；Length→px（同 width 通道）。
fn column_height_to_css(h: &ColumnHeightComputedValue, font_size_px: f64) -> String {
    match h {
        ColumnHeightComputedValue::Auto => "auto".to_string(),
        ColumnHeightComputedValue::Length(l) => length_to_css(l, font_size_px),
    }
}

/// column-fill：CSS Multi-column 列填充。Balance（初值）/Auto（对齐 Chromium）。
fn column_fill_str(f: &ColumnFillComputedValue) -> String {
    match f {
        ColumnFillComputedValue::Balance => "balance",
        ColumnFillComputedValue::Auto => "auto",
    }
    .to_string()
}

/// column-span：CSS Multi-column 列跨越。None（初值）/All（对齐 Chromium）。
fn column_span_str(s: &ColumnSpanComputedValue) -> String {
    match s {
        ColumnSpanComputedValue::None => "none",
        ColumnSpanComputedValue::All => "all",
    }
    .to_string()
}

/// column-wrap：css-multicol-2 #cwr 列溢出换行。Auto（初值）/Wrap/Nowrap（与
/// apply_advanced 静态臂同词表）。
fn column_wrap_str(w: &ColumnWrapComputedValue) -> String {
    match w {
        ColumnWrapComputedValue::Auto => "auto",
        ColumnWrapComputedValue::Wrap => "wrap",
        ColumnWrapComputedValue::Nowrap => "nowrap",
    }
    .to_string()
}

// ── CSS Multi-column / Lists / Text-decoration 简写（R2755）─────────────────
// 复用上方 longhand helper 做 CSSOM 重组；oracle 锚定本地 Chromium 150（见
// docs/learnings/patterns/2026-08/2026-08-05-local-chromium-getcomputedstyle-oracle.md）。

/// `columns` 简写：`[ <'column-width'> || <'column-count'> ] [ / <'column-height'> ]?`
/// （CSS Multicol + css-multicol-2 §4.5）。CSSOM 序列化：width/count auto 各自省略，
/// 全 auto→`"auto"`；column-height 非 auto 时 slash 段恒显（`"W / H"`/`"W N / H"`/
/// `"N / H"`/`"auto / H"`），height auto 时整体省略。WPT columns-computed 语料锚定
/// （font-size 40px）：`auto / 2.5em`→`"auto / 100px"`、`0.25em 2 / 2.5em`→
/// `"10px 2 / 100px"`、`2 / 2.5em`→`"2 / 100px"`、`auto / auto`→`"auto"`。
/// Chromium oracle（R2755）：`columns:200px 4`→`"200px 4"`、`columns:5`→`"5"`、
/// `columns:12em`→`"192px"`（width 解析，count auto 省）、默认→`"auto"`。
fn columns_shorthand_to_css(
    width: &ColumnWidthComputedValue,
    count: &ColumnCountComputedValue,
    height: &ColumnHeightComputedValue,
    font_size_px: f64,
) -> String {
    let w_auto = matches!(width, ColumnWidthComputedValue::Auto);
    let c_auto = matches!(count, ColumnCountComputedValue::Auto);
    let h = column_height_to_css(height, font_size_px);
    let width_count = match (w_auto, c_auto) {
        (false, false) => {
            format!(
                "{} {}",
                column_width_to_css(width, font_size_px),
                column_count_to_css(count)
            )
        }
        (false, true) => column_width_to_css(width, font_size_px),
        (true, false) => column_count_to_css(count),
        (true, true) => "auto".to_string(),
    };
    if matches!(height, ColumnHeightComputedValue::Auto) {
        width_count
    } else {
        format!("{} / {}", width_count, h)
    }
}

/// `column-rule` 简写：`width || style || color`。CSSOM 序列化：**style=none 时省略**（hidden 保留），
/// width 恒显（独立于 style，见 [`column_rule_width_to_css`]），color 恒显。Chromium oracle：
/// `column-rule:thick double red`→`"5px double rgb(255, 0, 0)"`、默认→`"3px rgb(0, 0,0)"`（style none 省）。
fn column_rule_shorthand_to_css(
    width: &[zero_css_parser::values::RuleWidthSegment],
    style_val: &[zero_css_parser::values::RuleStyleSegment],
    color: &[zero_css_parser::values::RuleColorSegment],
    element_color: &ColorValue,
    font_size_px: f64,
) -> String {
    if !gap_rule_lists_aligned(width, style_val, color) {
        // css-gaps-1 列表模型：三 longhand 结构不齐 → 简写空串（csswg#12201，
        // WPT from-longhands 页 column 侧 6 钉；单段 multicol 形恒对齐，
        // R2755 oracle 串化不受影响）。
        return String::new();
    }
    let mut parts = vec![rule_width_list_to_gcs(width, font_size_px)];
    if !matches!(
        zero_css_parser::values::rule_style_list_first_style(style_val),
        Some(zero_css_parser::values::ColumnRuleStyleValue::None) | None
    ) {
        parts.push(rule_style_list_to_gcs(style_val));
    }
    parts.push(rule_color_list_to_gcs(color, element_color));
    parts.join(" ")
}

/// rule-color 列表 computed 串化（css-gaps-1 §column-row-rule-color）：单段平色
/// 走既有 color_to_css 解析路径（multicol 纯色声明串化零漂移）；列表/重复形
/// 结构串化（逐段 resolve，repeat/auto/calc 计数保形折叠，css-parser 单点）。
/// https://drafts.csswg.org/css-gaps-1/#column-row-rule-color
fn rule_color_list_to_gcs(
    segments: &[zero_css_parser::values::RuleColorSegment],
    element_color: &ColorValue,
) -> String {
    if let Some(c) = zero_css_parser::values::rule_color_list_single_color(segments) {
        return color_to_css(&crate::resolve_color_current(c, element_color));
    }
    zero_css_parser::values::rule_color_list_to_css(segments, &|c: &ColorValue| {
        color_to_css(&crate::resolve_color_current(c, element_color))
    })
    .unwrap_or_default()
}

/// `list-style` 简写：`position || image || type`（CSS Lists）。CSSOM 序列化恒 3 段 `"position image type"`。
/// Chromium oracle：默认→`"outside none disc"`、`list-style:square inside`→`"inside none square"`。
fn list_style_shorthand_to_css(style: &ComputedStyle) -> String {
    // image-set 选项渐变支串化需元素 font-size（em 残余单位兜底；同主路径口径）。
    let font_size_px = match &style.font_size {
        LengthValue::Px(v) => *v,
        _ => 16.0,
    };
    format!(
        "{} {} {}",
        list_style_position_str(&style.list_style_position),
        list_style_image_to_css(&style.list_style_image, &style.color, font_size_px),
        list_style_type_str(&style.list_style_type),
    )
}

/// `text-decoration` 简写：`line || style || color || thickness`（CSS Text Decoration）。CSSOM 序列化
/// （Chromium oracle）：line=none→整值 `"none"`；否则顺序 `"line [thickness if !auto] [style if !solid]
/// [color if !currentcolor]"`。`text-decoration:underline overline wavy green 3px`→
/// `"underline overline 3px wavy rgb(0, 128, 0)"`；color 仅当显式色（非 currentcolor 关键字）才显。
fn text_decoration_shorthand_to_css(style: &ComputedStyle, element_color: &ColorValue, font_size_px: f64) -> String {
    let line = text_decoration_line_to_css(&style.text_decoration_line);
    if line == "none" {
        return "none".to_string();
    }
    let mut parts = vec![line];
    let thickness = text_decoration_thickness_to_css(&style.text_decoration_thickness, font_size_px);
    if thickness != "auto" {
        parts.push(thickness);
    }
    let style_str = text_decoration_style_str(&style.text_decoration_style);
    if style_str != "solid" {
        parts.push(style_str);
    }
    if !matches!(style.text_decoration_color, ColorValue::CurrentColor) {
        parts.push(color_to_css(&crate::resolve_color_current(
            &style.text_decoration_color,
            element_color,
        )));
    }
    parts.join(" ")
}

/// font-variant-numeric：CSS Fonts 数字变体（9 关键字单值，对齐 Chromium 单值场景）。
/// **已知限制**：CSS 允许空格组合多值（如 `lining-nums tabular-nums`），ZeroWeb computed 值为
/// 单 enum 仅保留一个变体，故多值输入 diverge（pre-existing 解析限制，非本序列化引入）。
fn font_variant_numeric_str(v: &FontVariantNumericValue) -> String {
    match v {
        FontVariantNumericValue::Normal => "normal",
        FontVariantNumericValue::Ordinal => "ordinal",
        FontVariantNumericValue::SlashedZero => "slashed-zero",
        FontVariantNumericValue::LiningNums => "lining-nums",
        FontVariantNumericValue::OldstyleNums => "oldstyle-nums",
        FontVariantNumericValue::ProportionalNums => "proportional-nums",
        FontVariantNumericValue::TabularNums => "tabular-nums",
        FontVariantNumericValue::DiagonalFractions => "diagonal-fractions",
        FontVariantNumericValue::StackedFractions => "stacked-fractions",
    }
    .to_string()
}

fn font_variant_alternates_str(value: &FontVariantAlternatesValue) -> String {
    let FontVariantAlternatesValue::Values(value) = value else {
        return "normal".to_string();
    };
    let mut parts = Vec::new();
    if value.historical_forms {
        parts.push("historical-forms".to_string());
    }
    if let Some(name) = &value.stylistic {
        parts.push(format!("stylistic({name})"));
    }
    if !value.styleset.is_empty() {
        parts.push(format!("styleset({})", value.styleset.join(", ")));
    }
    if !value.character_variant.is_empty() {
        parts.push(format!("character-variant({})", value.character_variant.join(", ")));
    }
    if let Some(name) = &value.swash {
        parts.push(format!("swash({name})"));
    }
    if let Some(name) = &value.ornaments {
        parts.push(format!("ornaments({name})"));
    }
    if let Some(name) = &value.annotation {
        parts.push(format!("annotation({name})"));
    }
    parts.join(" ")
}

/// image-rendering：CSS Images 图像缩放算法（5 关键字，对齐 Chromium auto/pixelated/crisp-edges；
/// smooth/high-quality 为非标准值，ZeroWeb computed 保留 specified 关键字）。
fn image_rendering_str(r: &ImageRenderingValue) -> String {
    match r {
        ImageRenderingValue::Auto => "auto",
        ImageRenderingValue::Smooth => "smooth",
        ImageRenderingValue::HighQuality => "high-quality",
        ImageRenderingValue::Pixelated => "pixelated",
        ImageRenderingValue::CrispEdges => "crisp-edges",
    }
    .to_string()
}

/// 把数值序列化为带后缀的 CSS 量（对齐 real browser getComputedStyle 数值串）。
/// Chromium 侧数值串为 6 位有效数字、去尾零（CSSOM serialize decimal 精度口径，
/// 语料驱动：css-shapes computed 页 `50pt`→`66.6667px`、`1pt`→`1.33333px`——
/// 旧千分位 `66.667px`/`1.333px` 与 oracle 串不等）；整数无小数点
/// （`16px`/`50%`/`0px`）。6 位有效舍入同时抑制 f64 累积噪声（如 em 解析
/// `1.2 * 16 = 19.200000000000003` → `19.2px`）。≥1e6 数量级保留全整数位
/// （语料无大数量级驱动，FIXME: %.6g 科学计数口径挂账）。
pub(crate) fn format_num(v: f64, suffix: &str) -> String {
    let r = if v == 0.0 || !v.is_finite() {
        v
    } else {
        let decimals = (5 - v.abs().log10().floor() as i32).max(0);
        let f = 10f64.powi(decimals);
        (v * f).round() / f
    };
    if r == r.trunc() {
        format!("{}{}", r as i64, suffix)
    } else {
        let decimals = (5 - r.abs().log10().floor() as i32).max(0) as usize;
        format!("{:.*}", decimals, r)
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
            + suffix
    }
}

/// 把已计算的 [`LengthValue`] 序列化为 CSS 字符串（getComputedStyle 长度族）。
///
/// `compute_styles` 经 `resolve_computed_style` 已把主要字段的 em/rem/vw/vh/vmin/vmax/ch/非 % calc
/// 解析为 `Px`；此处对残余相对单位（resolve 未覆盖的字段如 text-indent 的 em）用 `font_size_px`
/// 兜底解析为 px。百分比/auto/关键字保留为计算值（`N%`/`auto`/`min-content`/…）；含 % 的 calc
/// 无容器尺寸无法解析为绝对值 → ''。
/// letter-spacing：Chromium 150 oracle 把 0 值（默认 / `normal` / 显式 `0`/`0px`）恒归一为
/// `"normal"`（normal 与 0 在 layout 等价）。ZW parse 已把 `normal`→`Px(0.0)`，故此处
/// `Px(0.0)`→`"normal"` 精确对齐；非 0 长度走 [`length_to_css`]。
fn letter_spacing_to_css(lv: &LengthValue, font_size_px: f64) -> String {
    if *lv == LengthValue::Px(0.0) {
        "normal".to_string()
    } else {
        length_to_css(lv, font_size_px)
    }
}

/// offset-rotate 计算值串（css-motion-1 §offset-rotate：auto | reverse |
/// <angle> | [auto || reverse] <angle>；角度 deg 整数化输出——apply 期归 deg
/// 存 f64）。刀 MOTION-1：reverse 复合形折叠为规范 auto 形 `auto (N+180)deg`
///（WPT 语料 block10-12 端点 echo 钉）；乱序复合/calc/非 deg 单位 Verbatim
/// 保作者原文回显（语料 `100grad auto`/`auto calc(...)` 端点钉）。
fn offset_rotate_to_css(v: Option<&OffsetRotateValue>) -> String {
    match v {
        None | Some(OffsetRotateValue::Auto) => "auto".to_string(),
        Some(OffsetRotateValue::Reverse) => "reverse".to_string(),
        Some(OffsetRotateValue::Angle(deg)) => format_num(*deg, "deg"),
        Some(OffsetRotateValue::AutoAngle(deg)) => format!("auto {}", format_num(*deg, "deg")),
        Some(OffsetRotateValue::ReverseAngle(deg)) => {
            format!("auto {}", format_num(deg + 180.0, "deg"))
        }
        Some(OffsetRotateValue::Verbatim(raw)) => raw.to_string(),
    }
}

// LP computed 串化（css-values-4 §8.5 computed <length-percentage>）。
// pub(crate)：animation underlying 补键（rule-inset 槽）同源复用。
// ── 刀 CS-1（css-borders-4 §corner-shaping）：corner 族 computed 助手 ──

/// CornerShapeKind → computed superellipse 数值形（关键字全折叠——语料
/// corner-shape-computed 全表锚定；-0 归一同 CSSOM 数字串化口径）。
fn corner_kind_computed(kind: &zero_css_parser::values::CornerShapeKind) -> String {
    use zero_css_parser::values::CornerShapeKind as K;
    match kind {
        K::Round => "superellipse(1)".into(),
        K::Bevel => "superellipse(0)".into(),
        K::Scoop => "superellipse(-1)".into(),
        K::Notch => "superellipse(-infinity)".into(),
        K::Square => "superellipse(infinity)".into(),
        K::Superellipse(k) => {
            let k = if *k == 0.0 { 0.0 } else { *k };
            if k == f64::INFINITY {
                "superellipse(infinity)".into()
            } else if k == f64::NEG_INFINITY {
                "superellipse(-infinity)".into()
            } else {
                format!("superellipse({k})")
            }
        }
    }
}

/// 单角组 computed：radius 双轴（等值单写）+ shape se 形；radius 全零 → 整组
/// 'normal' 塌缩（语料 '0px round'→'normal'/'round 0%'→'normal'）。
fn corner_group_computed(style: &ComputedStyle, k: usize, font_size_px: f64) -> String {
    let rxs = [
        &style.border_top_left_radius,
        &style.border_top_right_radius,
        &style.border_bottom_right_radius,
        &style.border_bottom_left_radius,
    ];
    let rx = rxs[k];
    let ry = style
        .border_radius_y
        .as_ref()
        .map(|s| s[k].clone())
        .unwrap_or_else(|| rx.clone());
    let is_zero = |lv: &LengthValue| match lv {
        // % 无几何上下文不解析，直接零值判定；其余单位归一 px 后判定
        // （语料 'round 0rem'→'normal'——Rem(0)/Em(0) 同塌缩）
        LengthValue::Percentage(v) => *v == 0.0,
        other => {
            let (vw, vh) = super::computed_style_cache::gcs_viewport_dims();
            zero_style_system::resolve_length(other, font_size_px, Some(vw), Some(vh)) == 0.0
        }
    };
    if is_zero(rx) && is_zero(&ry) {
        return "normal".to_string();
    }
    let srx = length_to_css(rx, font_size_px);
    let sry = length_to_css(&ry, font_size_px);
    let radius = if srx == sry { srx } else { format!("{srx} {sry}") };
    format!("{radius} {}", corner_kind_computed(&style.corner_shape.corner(k)))
}

/// 双角 shape computed 连接（等值塌缩单值——edge shape 简写）。
fn corner_pair_join(a: String, b: String) -> String {
    if a == b { a } else { format!("{a} {b}") }
}

/// corner-shape 4 角读面折叠（1-4 值 canonical 短形：4 同→1、ABAB→2、
/// [A,B,C,B]→3、余 4）——css-parser `fold_corner_shape_list` 同语义引擎侧镜像
///（私有单源不跨 crate 导出，两端以语料向量锚定同形）。computed 串化站与
/// dom_bindings 写面站（css_style_declaration.rs）同 crate 复用；原置于
/// v8-gated dom_bindings 致 no-v8 构建断（bc8fb7bbe 引入），移本站两站共用。
pub(crate) fn corner_shape_fold(tl: &str, tr: &str, br: &str, bl: &str) -> String {
    if tl == tr && tr == br && br == bl {
        return tl.into();
    }
    if tl == br && tr == bl {
        return format!("{tl} {tr}");
    }
    if tr == bl {
        return format!("{tl} {tr} {br}");
    }
    format!("{tl} {tr} {br} {bl}")
}

/// 双角组 computed 连接（pair 边简写，' / ' 组间；两角等值→单组折叠——
/// 语料 'corner-top: 0px round'→'normal' 单组锚）。
fn corner_group_join2(style: &ComputedStyle, a: usize, b: usize, font_size_px: f64) -> String {
    let ga = corner_group_computed(style, a, font_size_px);
    let gb = corner_group_computed(style, b, font_size_px);
    if ga == gb { ga } else { format!("{ga} / {gb}") }
}

/// LP computed 串化（css-values-4 §8.5 computed <length-percentage>）。
/// pub(crate)：animation underlying 补键（rule-inset 槽）同源复用。
pub(crate) fn length_to_css(lv: &LengthValue, font_size_px: f64) -> String {
    match lv {
        LengthValue::Px(v) => format_num(*v, "px"),
        LengthValue::Percentage(v) => format_num(*v, "%"),
        LengthValue::Auto => "auto".to_string(),
        LengthValue::MinContent => "min-content".to_string(),
        LengthValue::MaxContent => "max-content".to_string(),
        // css-sizing-3 §5.2 fit-content(<length-percentage>)：gCS computed 串化
        // 保参量形（% 内参保留 / 纯绝对内参已由 cascade resolve 为 px——
        // computed.rs resolve_length_field R3925）；此前整串丢参量
        // "fit-content"（css-sizing parsing/min-*-computed 页 2F/页根因）。
        LengthValue::FitContent(inner) => {
            format!("fit-content({})", length_to_css(inner, font_size_px))
        }
        // 含 % 的 calc：computed 通道 canonical 化（css-values-4 §10.11——静态项
        // 求值 + % 项保留）；不可 canonical 化 → ''（fail-soft，与既有行为一致）。
        // geometric used 通道 % 需 layout 解析（模块头 in-master 限制），该桶挂账。
        LengthValue::Calc(expr) => calc_computed_to_css(expr, font_size_px, None).unwrap_or_default(),
        // em/rem/vw/vh/vmin/vmax/ch：兜底解析残余相对单位为 px。
        other => {
            let (vw, vh) = super::computed_style_cache::gcs_viewport_dims();
            format_num(
                zero_style_system::resolve_length(other, font_size_px, Some(vw), Some(vh)),
                "px",
            )
        }
    }
}

/// offset-position 分量串化（k338 face2d）：零 % 项 calc 折叠裸 px——
/// css-values-4 §9.6 computed `<position>` Chromium 口径（computed 页
/// `top 10px right -20%`→`120% 10px` 裸折叠侧证；interpolation 页 Transitions
/// at(0) 期望侧 gCS('left calc(0% + 480px) …') 须与静态裸形恒等）。仅本属性
/// 域折叠；length 族零 % 项保留 canon（offset-distance 钉形）不动。% 项非零
/// 或项化 fail-closed（min/max 含 % 等）走 [`length_to_css`] 既有通道。
fn position_len_to_css(lv: &LengthValue, font_size_px: f64) -> String {
    if let LengthValue::Calc(expr) = lv {
        let (gcs_vw, gcs_vh) = super::computed_style_cache::gcs_viewport_dims();
        let ctx = CalcContext {
            font_size: Some(font_size_px),
            root_font_size: Some(16.0),
            viewport_width: Some(gcs_vw),
            viewport_height: Some(gcs_vh),
            x_height: Some(font_size_px * 0.8),
            ch_width: Some(font_size_px),
            sibling_ordinal: None,
            sibling_count: None,
            ..Default::default()
        };
        if let Some(terms) = calc_terms(expr, &ctx) {
            let pct_sum: f64 = terms
                .iter()
                .filter_map(|t| match *t {
                    CompTerm::Pct(v) => Some(v),
                    CompTerm::Px(_) => None,
                })
                .sum();
            // 仅在确有 px 项时折叠（calc(0%) 孤 % 项维持 % 保留形）。
            if pct_sum == 0.0 && terms.iter().any(|t| matches!(t, CompTerm::Px(_))) {
                let px_terms: Vec<CompTerm> = terms.into_iter().filter(|t| matches!(t, CompTerm::Px(_))).collect();
                return format_calc_terms_impl(&px_terms, false);
            }
        }
    }
    length_to_css(lv, font_size_px)
}

/// 刀 k38388 slice-3：border-*-radius 域内长度串化——Calc 混合形项化提取
/// px/% 双系数后输出 px 先序 `calc(Npx + M%)` 形（css-backgrounds-3 §3.6
/// computed；语料 border-radius 页锚 at(0) 'calc(10px + 0%)' 零 % 项保留、
/// at(-0.3) 'calc(13px + -30%)' 负 % 项加号形——[`calc_computed_to_css`]
/// length 族 % 先序/零项丢弃 canonical 与本域镜像不同）。非 Calc 槽/项化
/// 失败原路 [`length_to_css`]（静态纯值零扰动）。
fn radius_len_to_css(lv: &LengthValue, font_size_px: f64) -> String {
    if let LengthValue::Calc(expr) = lv {
        let (gcs_vw, gcs_vh) = super::computed_style_cache::gcs_viewport_dims();
        let ctx = CalcContext {
            font_size: Some(font_size_px),
            root_font_size: Some(16.0),
            viewport_width: Some(gcs_vw),
            viewport_height: Some(gcs_vh),
            x_height: Some(font_size_px * 0.8),
            ch_width: Some(font_size_px),
            sibling_ordinal: None,
            sibling_count: None,
            ..Default::default()
        };
        if let Some(terms) = calc_terms(expr, &ctx) {
            let px: f64 = terms
                .iter()
                .filter_map(|t| match *t {
                    CompTerm::Px(v) => Some(v),
                    _ => None,
                })
                .sum();
            let pct: f64 = terms
                .iter()
                .filter_map(|t| match *t {
                    CompTerm::Pct(v) => Some(v),
                    _ => None,
                })
                .sum();
            if terms.iter().all(|t| matches!(t, CompTerm::Px(_) | CompTerm::Pct(_))) {
                return format!("calc({}px + {}%)", format_num(px, ""), format_num(pct, ""));
            }
        }
    }
    length_to_css(lv, font_size_px)
}

/// computed 通道 CalcExpr → CSS 串（css-values-4 §10.11 computed canonical 口径）。
///
/// Chrome gCS length 族 computed：静态可求值子树按 font/viewport 基准求值为 px
/// （无 parent_length——桥层无 layout，geometric used 通道 % 解析挂账）；% 项
/// 保留：单项解包 `N%`、与静态项混合保 canonical `calc(...)`——零 px 项丢弃、
/// 零 % 项保留（语料实证 `calc(10% + 0px)` computed → `10%` 而
/// `calc(0% + 10px)` 原样保留）；calc-mix() 全零字面权重塌缩取首项单位族
/// （语料页 FIXME「混族 matches the first item」）。不可 canonical 化
/// （Expr 权重/未知函数值项/乘除含 % 树）→ `None`。
///
/// `sibling`：源元素 `(兄弟序, 兄弟总数)`（CSS Values 5 §tree-counting），
/// sibling-index()/sibling-count() 叶随注入求值；None fail-closed（主通道
/// [`length_to_css`] 探测/无 DOM 视图口径）。
pub(super) fn calc_computed_to_css(expr: &CalcExpr, font_size_px: f64, sibling: Option<(u64, u64)>) -> Option<String> {
    let (gcs_vw, gcs_vh) = super::computed_style_cache::gcs_viewport_dims();
    let ctx = CalcContext {
        font_size: Some(font_size_px),
        root_font_size: Some(16.0),
        viewport_width: Some(gcs_vw),
        viewport_height: Some(gcs_vh),
        // 静态度量兜底（同 style-system `resolve_length_inner` ex 0.8 / ch 1.0
        // Ahem-oriented 口径）：桥层无字体度量，不填则 Ex/Ch 静态叶 eval None
        // → 整串 `''`（css-shapes computed 页 `calc(70ex)`→`896px` 驱动；
        // css-values-4 §5.1.1 ex=x-height、§5.1.2 ch='0' advance，Ahem 两度量
        // 分别 0.8em/1em）。
        x_height: Some(font_size_px * 0.8),
        ch_width: Some(font_size_px),
        sibling_ordinal: sibling.map(|(o, _)| o),
        sibling_count: sibling.map(|(_, c)| c),
        ..Default::default()
    };
    // ① 全静态（无 % 叶——全零权重 % 值 Mix 的 eval_mix 标量 0 会抹掉单位族，
    // % 族语义必须走 ② 保留）：整体求值为 px。
    if !calc_has_percentage_leaf(expr)
        && let Some(v) = eval_calc_with_context(expr, &ctx)
    {
        return Some(format_num(v, "px"));
    }
    // ①′ 多参（≥2 实参）min()/max() 含 %：形保留（css-values-4 §10.8
    // computed——实参逐个走本函数求值（静态叶→px、% 叶保留），函数名与实参序
    // 原样输出；全静态多参已由 ① 塌缩为极值 px 不进本臂）。此前多参含 % 项化
    // fail-closed → `''`（validity 写面 gCS 空串根因，minmax-length-percent-
    // serialize `min(20px, 10%)` text-indent/margin-left 写入 24F 驱动）。
    // 单实参 min/max 按规范应坍缩为实参简化形（css-values-4 §8.6 calc 简化，
    // `max(1%)`→`1%`、`max(1px + 1%)`→`calc(...)`），但 b0 单实参面（computed
    // 页 30+2 案 used-value 等价、serialize 页坍缩形 5 案）走既有径恒等——
    // 本刀不触碰（len>=2 门），坍缩留后续刀。r5 实证：无门时单实参进本臂
    // 33 P2F。
    if let CalcExpr::Min(args) | CalcExpr::Max(args) = expr
        && args.len() >= 2
        && calc_has_percentage_leaf(expr)
    {
        let mut outs = Vec::with_capacity(args.len());
        for a in args {
            outs.push(match a {
                // 嵌套数学函数节点递归全式串化（保函数形）。
                CalcExpr::Min(_) | CalcExpr::Max(_) | CalcExpr::Clamp { .. } => {
                    calc_computed_to_css(a, font_size_px, sibling)?
                }
                // 和差树/叶实参：无 calc() 壳内联 canonical 和串（css-values-4
                // §10.8——min/max 实参即简化和串，包 calc() 壳非 canonical；
                // minmax-length-percent-serialize `min(10% + 30px, 5% + 80px)`
                // computed 钉面）。
                _ => format_calc_terms_impl(&calc_terms(a, &ctx)?, false),
            });
        }
        let name = if matches!(expr, CalcExpr::Min(_)) { "min" } else { "max" };
        return Some(format!("{}({})", name, outs.join(", ")));
    }
    // ② 含 % 项：加法脊项化 → canonical 序拼装（% 项殿前、同族项合并——
    // css-values-4 §10.7.1 同型项相加；`calc(min(10% + 1px) + max(1em + 10%)
    // + min(10% + 20px))` 展开后合并为 `calc(30% + 37px)` 钉面）。
    let terms = calc_terms(expr, &ctx)?;
    Some(format_calc_terms_impl(&terms, true))
}

/// 项化 canonical 组装（css-values-4 §10.7.1）：% 项殿前、同族项相加合并、
/// 零 px 项丢弃（% 项含 0 保留——`calc(0% + 10px)` → `calc(0% + 10px)` 语料
/// 既有锚）；单项解包裸形（`10%`/`16px`）、多项 `wrap` 套 calc() 壳（顶层
/// 包装形；min/max 实参内联裸形）；全空项 → "0px"。无 % 叶树不产 % 项。
fn format_calc_terms_impl(terms: &[CompTerm], wrap: bool) -> String {
    let mut has_pct = false;
    let mut pct_sum = 0.0_f64;
    let mut px_sum = 0.0_f64;
    for t in terms {
        match *t {
            CompTerm::Pct(v) => {
                has_pct = true;
                pct_sum += v;
            }
            CompTerm::Px(v) => px_sum += v,
        }
    }
    let mut parts: Vec<(f64, &'static str)> = Vec::with_capacity(2);
    if has_pct {
        parts.push((pct_sum, "%"));
    }
    if px_sum != 0.0 {
        parts.push((px_sum, "px"));
    }
    match parts.len() {
        0 => "0px".to_string(),
        1 => format_num(parts[0].0, parts[0].1),
        _ => {
            let mut s = String::new();
            for (i, (v, u)) in parts.iter().enumerate() {
                if i == 0 {
                    s.push_str(&format_num(*v, u));
                } else if *v >= 0.0 {
                    s.push_str(&format!(" + {}", format_num(*v, u)));
                } else {
                    s.push_str(&format!(" - {}", format_num(-v, u)));
                }
            }
            if wrap { format!("calc({})", s) } else { s }
        }
    }
}

/// 项化中间表示：百分比项（computed 保留）与静态 px 项。
#[derive(Debug, Clone, Copy)]
enum CompTerm {
    Pct(f64),
    Px(f64),
}

/// 加法脊项化：Add/Subtract 展平（符号沿 Subtract 右臂传播）；静态子树求值
/// 为 px 项；`%` 叶保留为 % 项；calc-mix() 字面权重面求值/全零塌缩；标量乘除
/// 分配项化（k233e）；其余（Expr 权重、未知函数值项、非折叠 min/max/clamp 含
/// %、非标量乘除）→ None。
fn calc_terms(expr: &CalcExpr, ctx: &CalcContext) -> Option<Vec<CompTerm>> {
    match expr {
        CalcExpr::BinaryOp(l, CalcOp::Add, r) => {
            let mut t = calc_terms(l, ctx)?;
            t.extend(calc_terms(r, ctx)?);
            Some(t)
        }
        CalcExpr::BinaryOp(l, CalcOp::Subtract, r) => {
            let mut t = calc_terms(l, ctx)?;
            t.extend(calc_terms(r, ctx)?.into_iter().map(neg_term));
            Some(t)
        }
        // 刀 k233e（wptfyi-css，2026-12-02）：标量乘除分配项化——css-values-4
        // §10.7.1 calc 简化（<length-percentage> 和差树 × <number> 逐项分配
        // 缩放；÷ 同型除数门）。此前含 % 乘除树落兜底臂 fail-closed → gCS 空
        //（calc-interpolation text-indent 期望侧嵌套组合形
        // calc(((50% - 25px) * 0.75) + ((100% - 10px) * 0.25)) 20F——写面与
        // 平坦/括号和形通道全通，唯序列化项化缺口）。标量侧判据
        // calc_expr_is_number（§10.5 型别表 <number>，长度/角度/% 叶非标量）；
        // 非标量形/除零/非有限标量恒等兜底臂原语义。嵌套乘树经 calc_terms
        // 递归展开（解析期 MAX_CALC_DEPTH 界内）。
        // https://drafts.csswg.org/css-values-4/#calc-simplification
        CalcExpr::BinaryOp(l, CalcOp::Multiply, r) => {
            let (scalar, inner) = if zero_css_parser::values::calc_expr_is_number(l) {
                (l, r)
            } else if zero_css_parser::values::calc_expr_is_number(r) {
                (r, l)
            } else {
                return static_or_pct_fallback(expr, ctx);
            };
            let s = eval_calc_with_context(scalar, ctx)?;
            scale_terms(calc_terms(inner, ctx)?, s)
        }
        CalcExpr::BinaryOp(l, CalcOp::Divide, r) => {
            if !zero_css_parser::values::calc_expr_is_number(r) {
                return static_or_pct_fallback(expr, ctx);
            }
            let s = eval_calc_with_context(r, ctx)?;
            if !s.is_finite() || s == 0.0 {
                return static_or_pct_fallback(expr, ctx);
            }
            scale_terms(calc_terms(l, ctx)?, 1.0 / s)
        }
        CalcExpr::Length(LengthValue::Percentage(v)) => Some(vec![CompTerm::Pct(*v)]),
        // min()/max() 单参恒等（css-values-4 §10.4：min(A) ≡ A、max(A) ≡ A）——
        // 塌缩为该参数的项化（minmax-length-percent-computed `min(1px + 1%)`
        // used-value 配对驱动）；多参含 % 不项化（语料无驱动，fail-closed）。
        CalcExpr::Min(args) | CalcExpr::Max(args) if args.len() == 1 => calc_terms(&args[0], ctx),
        // abs(A) = |A|（css-values-4 §10.7；hypot(A) 单参形 parse 期已塌缩为
        // Abs，hypot-pow-sqrt-computed 配对驱动）：项全非负时 |Σ| = Σ 塌缩为
        // 项化；可能为负 → fail-closed（|Σ| 不可加法项化）。
        CalcExpr::UnaryOp(UnaryMathOp::Abs, inner) => {
            let t = calc_terms(inner, ctx)?;
            if t.iter()
                .all(|v| matches!(v, CompTerm::Pct(x) | CompTerm::Px(x) if *x >= 0.0))
            {
                Some(t)
            } else {
                None
            }
        }
        CalcExpr::Mix(items) => mix_terms(items, ctx),
        _ => {
            // 静态子树（不含 %）→ px 项；含 % 的其他复合形不项化。
            if calc_has_percentage_leaf(expr) {
                None
            } else {
                eval_calc_with_context(expr, ctx).map(|v| vec![CompTerm::Px(v)])
            }
        }
    }
}

fn neg_term(t: CompTerm) -> CompTerm {
    match t {
        CompTerm::Pct(v) => CompTerm::Pct(-v),
        CompTerm::Px(v) => CompTerm::Px(-v),
    }
}

/// k233e：乘除兜底（非标量形/除零/非有限标量）——恒等原兜底臂语义
///（静态子树 → px 项；含 % 复合形 fail-closed）。
fn static_or_pct_fallback(expr: &CalcExpr, ctx: &CalcContext) -> Option<Vec<CompTerm>> {
    if calc_has_percentage_leaf(expr) {
        None
    } else {
        eval_calc_with_context(expr, ctx).map(|v| vec![CompTerm::Px(v)])
    }
}

/// k233e：标量缩放项表（非有限标量 fail-closed → 整串空，原兜底等价）。
fn scale_terms(terms: Vec<CompTerm>, s: f64) -> Option<Vec<CompTerm>> {
    if !s.is_finite() {
        return None;
    }
    Some(
        terms
            .into_iter()
            .map(|t| match t {
                CompTerm::Pct(v) => CompTerm::Pct(v * s),
                CompTerm::Px(v) => CompTerm::Px(v * s),
            })
            .collect(),
    )
}

/// 子树是否含 `%` 叶（桥层本地 walker——css-parser 的
/// `expr_has_percentage_leaf` 为 pub(crate) 不出 crate）。
fn calc_has_percentage_leaf(expr: &CalcExpr) -> bool {
    match expr {
        CalcExpr::Length(LengthValue::Percentage(_)) => true,
        CalcExpr::BinaryOp(l, _, r) => calc_has_percentage_leaf(l) || calc_has_percentage_leaf(r),
        CalcExpr::Min(v) | CalcExpr::Max(v) => v.iter().any(calc_has_percentage_leaf),
        CalcExpr::Clamp { min, val, max } => {
            calc_has_percentage_leaf(min) || calc_has_percentage_leaf(val) || calc_has_percentage_leaf(max)
        }
        CalcExpr::UnaryOp(_, a) => calc_has_percentage_leaf(a),
        CalcExpr::BinaryMathOp(_, a, b) => calc_has_percentage_leaf(a) || calc_has_percentage_leaf(b),
        CalcExpr::Mix(items) => items.iter().any(|it| calc_has_percentage_leaf(&it.value)),
        _ => false,
    }
}

/// 取表达式左先序首维叶（全零塌缩单位族判定用；`5px * sibling-index()` 形
/// 取乘法左臂 px 叶——零权重塌缩不求值，函数叶忽略）。
fn first_dim_leaf(expr: &CalcExpr) -> Option<LengthValue> {
    match expr {
        CalcExpr::Length(lv) => match lv {
            LengthValue::Percentage(_) | LengthValue::Px(_) => Some(lv.clone()),
            _ => None,
        },
        CalcExpr::BinaryOp(l, _, r) => first_dim_leaf(l).or_else(|| first_dim_leaf(r)),
        CalcExpr::Min(v) | CalcExpr::Max(v) => v.iter().find_map(first_dim_leaf),
        CalcExpr::Clamp { val, .. } => first_dim_leaf(val),
        _ => None,
    }
}

/// calc-mix() 项化（字面权重面，css-values-5 §10.5）：有效权重（clamp
/// [0,100] + 缺失填充 max(0,100-Σ)/n）全为零 → 塌缩取首项单位族；否则
/// 同族值项按公式 Σ(vᵢ·wᵢ)/max(Σ,100) 求值（全 % 值项产 % 项——%
/// 无 parent_length 不可走整体求值，此处按 % 口径直算；全静态 px 值项
/// 产 px 项）。Expr 权重（sibling-index 桶）/混族非零权重（语料 FIXME
/// 在册 undefined）→ None。
fn mix_terms(items: &[CalcMixItem], ctx: &CalcContext) -> Option<Vec<CompTerm>> {
    // 权重面：字面 clamp [0,100]；缺失按公式 max(0,100-Σ字面)/n 原位填充
    // （对齐 css-parser eval_mix；Expr 权重形挂 sibling-index 桶，本刀不展开）。
    let slots: Vec<Option<f64>> = items
        .iter()
        .map(|it| match it.weight {
            Some(CalcMixWeight::Literal(p)) => Some(p.clamp(0.0, 100.0)),
            _ => None,
        })
        .collect();
    let literal_total: f64 = slots.iter().filter_map(|x| *x).sum();
    let missing = slots.iter().filter(|x| x.is_none()).count();
    let fill = (100.0 - literal_total).max(0.0) / missing.max(1) as f64;
    let w: Vec<f64> = slots.into_iter().map(|x| x.unwrap_or(fill)).collect();
    let total: f64 = w.iter().sum();
    // 全零塌缩：首项单位族（% 叶 → 0%；px 维叶 → 0px；无数维叶 → None）。
    if total <= 0.0 {
        return match first_dim_leaf(&items[0].value) {
            Some(LengthValue::Percentage(_)) => Some(vec![CompTerm::Pct(0.0)]),
            Some(_) => Some(vec![CompTerm::Px(0.0)]),
            None => None,
        };
    }
    let div = total.max(100.0);
    let mut pct_sum = 0.0;
    let mut px_sum = 0.0;
    let mut pct_seen = false;
    let mut px_seen = false;
    for (it, wi) in items.iter().zip(w.iter()) {
        if *wi == 0.0 {
            continue;
        }
        match it.value {
            CalcExpr::Length(LengthValue::Percentage(v)) => {
                pct_seen = true;
                pct_sum += v * wi;
            }
            _ => {
                px_seen = true;
                px_sum += eval_calc_with_context(&it.value, ctx)? * wi;
            }
        }
    }
    if pct_seen && px_seen {
        return None;
    }
    if pct_seen {
        Some(vec![CompTerm::Pct(pct_sum / div)])
    } else {
        Some(vec![CompTerm::Px(px_sum / div)])
    }
}

/// 序列化 `border-*-width` 的计算值。real browser getComputedStyle 对 border-width 返 used 值：
/// `border-style: none/hidden` → `"0px"`（ZeroWeb computed 值保留 specified 宽度供 inherit，
/// 见 `computed.rs` csswg #2768 注；gCS 须对齐 Chromium 的 used 行为，故 none/hidden 归零）。
/// used 值取整：正宽 floor 到整数 device px，(0,1) 域钳 min 1px——0.1px→"1px"、1.5px→"1px"、
/// 2.999px→"2px"、0px 保持 "0px"（css-backgrounds-3 §border-width；border-width-rounding
/// 页全表 Chromium oracle 锚，k166）。
fn border_width_to_css(width: &LengthValue, style: &BorderStyleValue, font_size_px: f64) -> String {
    match style {
        BorderStyleValue::None | BorderStyleValue::Hidden => "0px".to_string(),
        _ => match width {
            LengthValue::Px(v) => floor_used_width_to_css(*v),
            other => length_to_css(other, font_size_px),
        },
    }
}

/// border/outline 宽 used 值取整串化：正宽 floor 整数 px、(0,1) 域钳 min 1px、
/// ≤0 归 "0px"（k166——border-width-rounding 页 oracle：可见样式下 0.1px→"1px"／
/// 1.5px→"1px"／2.999px→"2px"／0px→"0px"）。outline 同取整但不套 none→0px 门
///（R2754 oracle：outline 宽不因 style:none 归零）。
fn floor_used_width_to_css(v: f64) -> String {
    if v <= 0.0 {
        return "0px".to_string();
    }
    let floored = v.floor();
    format_num(if floored < 1.0 { 1.0 } else { floored }, "px")
}

/// 序列化 `min-width`/`min-height`/`max-width`/`max-height` 的计算值。
/// ZeroWeb 用 `Px(f64::INFINITY)` 表示 max-* initial 值 `none`（见
/// `default_impl.rs`），real browser getComputedStyle 对 max-size:none 返 `"none"`。
/// css-sizing-3 §5.1/§5.2 min/max 非负域：calc() 可语法合法产生负结果
/// （`calc(10px - 0.5em)`），computed 通道静态可求值负结果钳 0px（WPT
/// parsing/min-*-computed 期望口径）；含 % 项保留 calc 形不钳（钳制需
/// layout 基准，挂账 used 期）。
fn sizing_length_to_css(lv: &LengthValue, font_size_px: f64) -> String {
    match lv {
        LengthValue::Px(v) if v.is_infinite() => "none".to_string(),
        LengthValue::Px(v) if *v < 0.0 => "0px".to_string(),
        LengthValue::Calc(expr) => match calc_computed_to_css(expr, font_size_px, None) {
            // 纯静态负结果钳 0px；canonical 串含 '%' 即 % 项保留形，不钳。
            Some(s) if !s.contains('%') && s.starts_with('-') => "0px".to_string(),
            other => other.unwrap_or_default(),
        },
        other => length_to_css(other, font_size_px),
    }
}

/// 刀 STRETCH-FUNC（css-sizing-4 §funcdef-width-stretch）：`stretch(<lp>)`
/// 承载槽计算值串化——内参走 [`sizing_length_to_css`]（px 词面/静态 calc
/// font-relative 解析、% 项保留形、[0,∞) 负结果钳 0px——页锚
/// 'stretch(calc(10px + 0.5em))'→'stretch(20px)' @font-size:20px、
/// 'stretch(calc(10% + 40px))' 保 calc 形）后 wrapper 回显。内参解析失败
///（写门已裁，防御面）回落原文 echo。
/// <https://drafts.csswg.org/css-sizing-4/#funcdef-width-stretch>
fn stretch_computed_to_css(inner: &str, font_size_px: f64) -> String {
    let resolved = zero_css_parser::values::parse_length(inner)
        .or_else(|| {
            zero_css_parser::values::parse_math_function(inner)
                .map(|expr| zero_css_parser::values::LengthValue::Calc(Box::new(expr)))
        })
        .map(|lv| sizing_length_to_css(&lv, font_size_px))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| inner.to_string());
    format!("stretch({resolved})")
}

/// min/max 尺寸槽计算值串化（k184，css-values-5 §8 × cssom-1）：calc-size()
/// 非 definite 形经写面承载槽捕获（style-system calc_size_slot_capture），
/// 计算值 = 承载原文 echo（min/max 不在 cssom-1 §resolved value 特例集——
/// width/height 走 used px，本四属性计算值保留声明形）。槽空回落 typed 槽
/// 既有串化零漂移。
/// https://drafts.csswg.org/css-values-5/#calc-size
/// https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-width-height
fn sizing_computed_with_slot(slot: Option<&str>, typed: &LengthValue, max_norm: bool, font_size_px: f64) -> String {
    if let Some(raw) = slot {
        return raw.to_string();
    }
    // 刀k305：裸 stretch 关键字计算值字面回显（css-sizing-3 §5.2——min/max 四
    // 属性非 cssom-1 §resolved value 特例集，gCS 回计算值关键字形，Chrome 同
    // 形；上游对齐锚 interpolate-size-*-interpolation 页 no-interpolation 块
    // expected 侧读形）。塌数值形为 width/height used 值域专属（resolve_length
    // Stretch→available 尺寸，cssom-1 特例），本四属性不入该域。注册端
    // transition 端点捕获同源受益（Stretch 槽塌 "0px" 曾把数值↔stretch 对伪造
    // 成纯数值对拒登记——k184 修订注同病理）。
    if matches!(typed, zero_css_parser::values::LengthValue::Stretch) {
        return "stretch".to_string();
    }
    let s = if max_norm {
        sizing_length_to_css(&max_size_computed_norm(typed), font_size_px)
    } else {
        sizing_length_to_css(typed, font_size_px)
    };
    // R5508 裸 fit-content（apply 层 FitContent(100%) 别名存储）gCS 回显裸关键字
    //（css-sizing-3 §5.2 propdef；Chrome 同形——k184 消费链（interpolate-size
    // 组合对 underlying 重建）需要裸关键字形）。显式 `fit-content(100%)` 拼写与
    // 裸关键字收敛于同存储（R5508），回显同形；corpus 无 min/max 轴
    // fit-content(100%) 回显断言页（width 轴唯一依赖页走 used-px 域不触本臂）。
    // https://drafts.csswg.org/css-sizing-3/#valdef-width-fit-content
    if s == "fit-content(100%)" {
        "fit-content".to_string()
    } else {
        s
    }
}

// KA2-FACE max-none-identity
/// G1A 刀电池 A/B 烙印（b0 剥 face 时随父版消失；零引用，`#[used]` 保证
/// rodata 携带——判别只认代码字面 ASCII，KA2_FACE_MARKER 先例）。
#[used]
static INTERPOLATE_SIZE_G1A_BRIDGE_MARKER: &str = "INTERPOLATE-SIZE storage";

/// MATHFN-LENPERC 刀电池 A/B 烙印（computed min/max 形保留臂；b0 剥 face 时
/// 随父版消失；零引用，`#[used]` 保证 rodata 携带，勿 deref）。
#[used]
static MATHFN_LENPERC_BRIDGE_MARKER: &str = "MATHFN-LENPERC computed min-max form";

/// 刀k305 电池臂指纹（b0 剥 face 时随父版消失；零引用，`#[used]` 保证
/// rodata 携带，勿 deref）。
#[used]
static K305_STRETCH_ECHO_MARKER: &str = "ZW-K305-MINSIZE-STRETCH-ECHO!";

/// 刀 CSINTERP-KA2：max-* 计算值 Auto 归一（css-sizing-3 §5.2）——max-* 无
/// auto 计算值，槽内 Auto（级联 none 声明写入径）按 none 槽表示归一
///（`Px(INFINITY)`，串化经 [`sizing_length_to_css`] 出 "none"）。
fn max_size_computed_norm(lv: &LengthValue) -> LengthValue {
    match lv {
        LengthValue::Auto => LengthValue::Px(f64::INFINITY),
        other => other.clone(),
    }
}

fn position_value_str(p: &PositionValue) -> String {
    match p {
        PositionValue::Static => "static",
        PositionValue::Relative => "relative",
        PositionValue::Absolute => "absolute",
        PositionValue::Fixed => "fixed",
        PositionValue::Sticky => "sticky",
    }
    .to_string()
}

fn visibility_value_str(v: &VisibilityValue) -> String {
    match v {
        VisibilityValue::Visible => "visible",
        VisibilityValue::Hidden => "hidden",
        VisibilityValue::Collapse => "collapse",
    }
    .to_string()
}

// ── getComputedStyle 关键字/枚举族序列化（R2708）── 多为 variant→kebab-case 关键字直映。

fn float_value_str(f: &FloatValue) -> String {
    match f {
        FloatValue::None => "none",
        FloatValue::Left => "left",
        FloatValue::Right => "right",
        FloatValue::InlineStart => "inline-start",
        FloatValue::InlineEnd => "inline-end",
    }
    .to_string()
}

fn clear_value_str(c: &ClearValue) -> String {
    match c {
        ClearValue::None => "none",
        ClearValue::Left => "left",
        ClearValue::Right => "right",
        ClearValue::Both => "both",
        ClearValue::InlineStart => "inline-start",
        ClearValue::InlineEnd => "inline-end",
    }
    .to_string()
}

fn overflow_value_str(o: &OverflowValue) -> String {
    match o {
        OverflowValue::Visible => "visible",
        OverflowValue::Hidden => "hidden",
        OverflowValue::Scroll => "scroll",
        OverflowValue::Auto => "auto",
        OverflowValue::Clip => "clip",
    }
    .to_string()
}

fn box_sizing_str(b: &BoxSizingValue) -> String {
    match b {
        BoxSizingValue::ContentBox => "content-box",
        BoxSizingValue::BorderBox => "border-box",
    }
    .to_string()
}

fn text_align_str(a: &TextAlignValue) -> String {
    match a {
        TextAlignValue::Left => "left",
        TextAlignValue::Right => "right",
        TextAlignValue::Center => "center",
        TextAlignValue::WebkitCenter => "-webkit-center",
        TextAlignValue::Justify => "justify",
        TextAlignValue::JustifyAll => "justify-all",
        TextAlignValue::Start => "start",
        TextAlignValue::End => "end",
        TextAlignValue::MatchParent => "match-parent",
    }
    .to_string()
}

/// 刀 k38373：text-group-align 单关键字六值小写串化（css-text-4
/// #text-group-align-property；gCS echo 终点——写面 echo 走 shim kd 通道）。
fn text_group_align_to_css(v: &TextGroupAlignValue) -> String {
    match v {
        TextGroupAlignValue::None => "none",
        TextGroupAlignValue::Start => "start",
        TextGroupAlignValue::End => "end",
        TextGroupAlignValue::Left => "left",
        TextGroupAlignValue::Right => "right",
        TextGroupAlignValue::Center => "center",
    }
    .to_string()
}

/// real browser getComputedStyle 把 font-weight 序列化为绝对值（normal=400、bold=700）。
/// `bolder`/`lighter` 已在 style-system computed 阶段按父链解析；对应分支仅作防御性回退。
fn font_weight_str(w: &FontWeightValue) -> String {
    match w {
        FontWeightValue::Absolute(n) => n.to_string(),
        FontWeightValue::Normal => "400".to_string(),
        FontWeightValue::Bold => "700".to_string(),
        FontWeightValue::Bolder => "bolder".to_string(),
        FontWeightValue::Lighter => "lighter".to_string(),
    }
}

fn font_style_str(s: &FontStyleValue) -> String {
    match s {
        FontStyleValue::Normal => "normal".to_string(),
        FontStyleValue::Italic => "italic".to_string(),
        FontStyleValue::Oblique(None) => "oblique".to_string(),
        FontStyleValue::Oblique(Some(deg)) => format!("oblique {deg}deg"),
    }
}

/// css-fonts-4 settings 类属性（font-feature-settings / font-variation-settings）
/// computed 规范形（ffs/fvs 回显共享）：同 tag 右值胜出去重 + tag 字节序升序
/// 排序。判据源（上游页注记）："duplicate values should be removed, keeping
/// the rightmost occurrence" / "values should be sorted alphabetically by tag"。
/// <https://drafts.csswg.org/css-fonts-4/#font-feature-settings-prop>
fn settings_computed_join(items: Vec<([u8; 4], String)>) -> String {
    let mut deduped: Vec<([u8; 4], String)> = Vec::with_capacity(items.len());
    for (tag, rendered) in items {
        match deduped.iter_mut().find(|(t, _)| *t == tag) {
            Some(slot) => slot.1 = rendered,
            None => deduped.push((tag, rendered)),
        }
    }
    deduped.sort_by_key(|x| x.0);
    deduped
        .into_iter()
        .map(|(_, rendered)| rendered)
        .collect::<Vec<_>>()
        .join(", ")
}

/// line-height：normal→`normal`；number→解析为 used px（`font-size × number`，对齐 Chromium
/// getComputedStyle 返 used 值，R2761 修旧返无单位数 diverge）；Length→px。
fn line_height_str(lh: &LineHeightValue, font_size_px: f64) -> String {
    match lh {
        LineHeightValue::Normal => "normal".to_string(),
        LineHeightValue::Number(n) => format_num(font_size_px * *n, "px"),
        LineHeightValue::Length(lv) => length_to_css(lv, font_size_px),
    }
}

/// 注册属性 lh 原子折算基准（刀 ATP-R2——`10lh`@line-height:20px → 200px 锚定）。
/// Normal UA 近似 font×1.2 FIXME(regprop-lh-normal)：无 layout 字形度量，corpus
/// 目标面仅显式长度行高锚定；Number 按 [`line_height_str`] 同口径折 px，Length
/// 经 resolve_length（真视口）折算。
fn line_height_px_of(lh: &LineHeightValue, font_size_px: f64) -> f64 {
    match lh {
        LineHeightValue::Normal => font_size_px * 1.2,
        LineHeightValue::Number(n) => font_size_px * *n,
        LineHeightValue::Length(lv) => {
            let (vw, vh) = super::computed_style_cache::gcs_viewport_dims();
            zero_style_system::resolve_length(lv, font_size_px, Some(vw), Some(vh))
        }
    }
}

fn z_index_str(z: &ZIndexValue) -> String {
    match z {
        ZIndexValue::Auto => "auto".to_string(),
        ZIndexValue::Integer(n) => n.to_string(),
    }
}

/// k277：SVG presentation 属性 gCS 暴露——指定值承载表命中回原文（var 已替换
/// 的 specified 形），miss 回初始值串（variable-presentation-attribute default
/// 判据面）。
/// <https://drafts.fxtf.org/svg2/attendee.html#presentation-attributes>
fn svg_presentation_or_initial(style: &ComputedStyle, prop: &str, initial: &str) -> String {
    style
        .svg_presentation_decl
        .get(prop)
        .cloned()
        .unwrap_or_else(|| initial.to_string())
}

fn cursor_str(c: &CursorValue) -> String {
    match c {
        CursorValue::Auto => "auto",
        CursorValue::Default => "default",
        CursorValue::Pointer => "pointer",
        CursorValue::Move => "move",
        CursorValue::Text => "text",
        CursorValue::Wait => "wait",
        CursorValue::Crosshair => "crosshair",
        CursorValue::Help => "help",
        CursorValue::NotAllowed => "not-allowed",
        CursorValue::Grab => "grab",
        CursorValue::Grabbing => "grabbing",
        CursorValue::ColResize => "col-resize",
        CursorValue::RowResize => "row-resize",
        CursorValue::NsResize => "ns-resize",
        CursorValue::EwResize => "ew-resize",
        // k277：单向/角向调整族恒等串化（CSS UI 4 §cursor）。
        CursorValue::NResize => "n-resize",
        CursorValue::SResize => "s-resize",
        CursorValue::EResize => "e-resize",
        CursorValue::WResize => "w-resize",
        CursorValue::NeResize => "ne-resize",
        CursorValue::NwResize => "nw-resize",
        CursorValue::SeResize => "se-resize",
        CursorValue::SwResize => "sw-resize",
        CursorValue::None => "none",
        CursorValue::Progress => "progress",
        CursorValue::Cell => "cell",
        CursorValue::Copy => "copy",
        CursorValue::Alias => "alias",
        CursorValue::AllScroll => "all-scroll",
        CursorValue::ZoomIn => "zoom-in",
        CursorValue::ZoomOut => "zoom-out",
    }
    .to_string()
}

fn text_transform_str(t: &TextTransformValue) -> String {
    // R4381：序列化收敛到 style-system `to_css_string`（组合值按文法序连接）。
    t.to_css_string()
}

/// `text-decoration-line`：多 flag 组合（CSS Text Decoration §3.1）。规范序
/// `underline overline line-through`，空（含 obsolete blink）→ `none`。对齐 Chromium
/// getComputedStyle（`text-decoration: overline underline` → `text-decoration-line` 重组为
/// `underline overline`）。
fn text_decoration_line_to_css(l: &TextDecorationLineValue) -> String {
    let mut parts = Vec::new();
    if l.underline {
        parts.push("underline");
    }
    if l.overline {
        parts.push("overline");
    }
    if l.line_through {
        parts.push("line-through");
    }
    if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join(" ")
    }
}

/// `text-decoration-style`：5 关键字（CSS Text Decoration §3.2，初值 solid）。
fn text_decoration_style_str(s: &TextDecorationStyleValue) -> String {
    match s {
        TextDecorationStyleValue::Solid => "solid",
        TextDecorationStyleValue::Double => "double",
        TextDecorationStyleValue::Dotted => "dotted",
        TextDecorationStyleValue::Dashed => "dashed",
        TextDecorationStyleValue::Wavy => "wavy",
    }
    .to_string()
}

/// `text-decoration-thickness`（CSS Text Decoration 4 §2.3）：auto/from-font 或长度百分比。
fn text_decoration_thickness_to_css(t: &TextDecorationThicknessValue, font_size_px: f64) -> String {
    match t {
        TextDecorationThicknessValue::Auto => "auto".to_string(),
        TextDecorationThicknessValue::Length(lv) => length_to_css(lv, font_size_px),
    }
}

/// text-underline-offset：CSS Text Decoration 4 §2.5。Auto→`auto`；Length→px（经 length_to_css
/// 解析残余相对单位）。Chromium 150 oracle：`3px`→`"3px"`、默认→`"auto"`。
fn text_underline_offset_to_css(o: &zero_css_parser::values::TextUnderlineOffsetValue, font_size_px: f64) -> String {
    use zero_css_parser::values::TextUnderlineOffsetValue as T;
    match o {
        T::Auto => "auto".to_string(),
        T::Length(lv) => length_to_css(lv, font_size_px),
    }
}

/// text-emphasis-style：ZW 存解析后的标记 char（`TextEmphasisStyleValue::Char`），序列化时**逆映射**
/// 回 CSS keyword 形（`parse_text_emphasis_style` 用标准 CSS 字符，见 parse_misc.rs:530）。
/// filled 省略（初值），open 显；非 10 个标准字符→`<string>` 引号化。Chromium 150 oracle：
/// `dot`→`"dot"`、`open circle`→`"open circle"`、`sesame`→`"sesame"`、`"*"`→`"\"*\""`、默认→`"none"`。
fn text_emphasis_style_to_css(s: &TextEmphasisStyleValue) -> String {
    match s {
        TextEmphasisStyleValue::None => "none".to_string(),
        TextEmphasisStyleValue::Char(c) => match *c {
            '\u{2022}' => "dot".to_string(),                // • filled dot
            '\u{25E6}' => "open dot".to_string(),           // ◦
            '\u{25CF}' => "circle".to_string(),             // ● filled circle
            '\u{25CB}' => "open circle".to_string(),        // ○
            '\u{25C9}' => "double-circle".to_string(),      // ◉ filled
            '\u{25CE}' => "open double-circle".to_string(), // ◎
            '\u{25B2}' => "triangle".to_string(),           // ▲ filled
            '\u{25B3}' => "open triangle".to_string(),      // △
            '\u{FE45}' => "sesame".to_string(),             // ﹅ filled
            '\u{FE46}' => "open sesame".to_string(),        // ﹆
            other => css_string_to_css(&other.to_string()), // <string>（非标准字符）
        },
    }
}

/// text-emphasis-position：CSS Text Decoration 3 §3.2。over/under 恒显；left 显（right 初值省）。
/// Chromium 150 oracle：默认 over right→`"over"`、`under left`→`"under left"`。
fn text_emphasis_position_to_css(p: &TextEmphasisPositionValue) -> String {
    match p {
        TextEmphasisPositionValue::OverRight => "over",
        TextEmphasisPositionValue::OverLeft => "over left",
        TextEmphasisPositionValue::UnderRight => "under",
        TextEmphasisPositionValue::UnderLeft => "under left",
    }
    .to_string()
}

fn text_overflow_str(t: &TextOverflowValue) -> String {
    match t {
        TextOverflowValue::Clip => "clip".to_string(),
        TextOverflowValue::Ellipsis => "ellipsis".to_string(),
        TextOverflowValue::String(s) => s.clone(),
    }
}

fn direction_str(d: &DirectionValue) -> String {
    match d {
        DirectionValue::Ltr => "ltr",
        DirectionValue::Rtl => "rtl",
    }
    .to_string()
}

fn border_collapse_str(b: &BorderCollapseValue) -> String {
    match b {
        BorderCollapseValue::Separate => "separate",
        BorderCollapseValue::Collapse => "collapse",
    }
    .to_string()
}

fn table_layout_str(t: &TableLayoutValue) -> String {
    match t {
        TableLayoutValue::Auto => "auto",
        TableLayoutValue::Fixed => "fixed",
    }
    .to_string()
}

fn caption_side_str(c: &CaptionSideValue) -> String {
    match c {
        CaptionSideValue::Top => "top",
        CaptionSideValue::Bottom => "bottom",
    }
    .to_string()
}

fn border_style_str(s: &BorderStyleValue) -> String {
    match s {
        BorderStyleValue::None => "none",
        BorderStyleValue::Hidden => "hidden",
        BorderStyleValue::Dotted => "dotted",
        BorderStyleValue::Dashed => "dashed",
        BorderStyleValue::Solid => "solid",
        BorderStyleValue::Double => "double",
        BorderStyleValue::Groove => "groove",
        BorderStyleValue::Ridge => "ridge",
        BorderStyleValue::Inset => "inset",
        BorderStyleValue::Outset => "outset",
    }
    .to_string()
}

fn outline_style_str(s: &OutlineStyleValue) -> String {
    match s {
        OutlineStyleValue::None => "none",
        OutlineStyleValue::Dotted => "dotted",
        OutlineStyleValue::Dashed => "dashed",
        OutlineStyleValue::Solid => "solid",
        OutlineStyleValue::Double => "double",
        OutlineStyleValue::Groove => "groove",
        OutlineStyleValue::Ridge => "ridge",
        OutlineStyleValue::Inset => "inset",
        OutlineStyleValue::Outset => "outset",
        OutlineStyleValue::Auto => "auto",
    }
    .to_string()
}

// ── 复合枚举/列表族序列化（R2710）──

/// font-family：逗号分隔，每个族名按 CSS ident 规则决定是否加引号（对齐 Chromium：
/// `"Helvetica Neue", Arial, sans-serif`）。空 Vec → ''（UA 默认字体未入 computed）。
fn font_family_to_css(families: &[String]) -> String {
    families
        .iter()
        .map(|f| {
            let bare = f.trim_matches('"').trim_matches('\'');
            quote_font_family(bare)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `font` 简写：CSS Fonts。CSSOM 序列化 `<style> <variant> <weight> <stretch> <size>[/<line-height>]
/// <family>`，省初值（style normal / weight 400 / line-height normal）。Chromium 150 oracle：
/// `font:italic bold 14px/1.5 Arial`→`"italic 700 14px / 21px Arial"`、默认→`"16px \"Times New Roman\""`。
fn font_shorthand_to_css(style: &ComputedStyle, font_size_px: f64) -> String {
    // 刀 N 三期（css-fonts-4 §font-prop serialization-prevention，computed 面）：
    // 简写不可表达的长手计算值 → font 计算串恒空（WPT
    // font-shorthand-serialization-prevention computed 半边驱动；css-wide
    // keyword 覆写经 computed 解析已归位，无关键字形态可拦）。
    if style.font_size_adjust != FontSizeAdjustValue::None
        || style.font_kerning != FontKerningValue::Auto
        || style.font_optical_sizing != FontOpticalSizingValue::Auto
        || style.font_variant_ligatures.common.is_some()
        || style.font_variant_ligatures.discretionary.is_some()
        || style.font_variant_ligatures.historical.is_some()
        || style.font_variant_ligatures.contextual.is_some()
        || style.font_variant_position != FontVariantPositionValue::Normal
        || style.font_variant_numeric != FontVariantNumericValue::Normal
        || style.font_variant_alternates != FontVariantAlternatesValue::Normal
        || style.font_variant_east_asian != FontVariantEastAsianValue::Normal
        || style.font_feature_settings != FontFeatureSettingsValue::Normal
        || style.font_variation_settings != FontVariationSettingsValue::Normal
    {
        return String::new();
    }
    let mut parts = Vec::new();
    let fs = font_style_str(&style.font_style);
    if fs != "normal" {
        parts.push(fs);
    }
    // 刀 N：font-variant 位（css-fonts-4 §font-prop 简写语法 <font-variant-css21>；
    // small-caps 形计算串化保留——font-computed.html canonical 驱动）。
    // 刀 N 三期：位超 CSS2 子集（all-small-caps 等简写不可表达）→ 整串防逐出。
    if style.font_variant_caps != FontVariantCapsValue::Normal {
        if style.font_variant_caps != FontVariantCapsValue::SmallCaps {
            return String::new();
        }
        parts.push(font_variant_caps_str(&style.font_variant_caps));
    }
    let fw = font_weight_str(&style.font_weight);
    if fw != "400" {
        parts.push(fw);
    }
    // 刀 N：stretch 关键字 canonical 形（css-fonts-4 §font-width-prop 关键字
    // ↔百分比映射反查——`parse_font_stretch` 同表单源）。刀 N 三期：表外
    // 百分比（95% 等）简写位不可表达 → 整串防逐出（% 保形臂撤——
    // serialization-prevention computed 面 95% 拒串化驱动）。
    if (style.font_stretch - 100.0).abs() > f32::EPSILON {
        if !matches!(
            style.font_stretch,
            p if (p - 50.0).abs() < 0.01
                || (p - 62.5).abs() < 0.01
                || (p - 75.0).abs() < 0.01
                || (p - 87.5).abs() < 0.01
                || (p - 112.5).abs() < 0.01
                || (p - 125.0).abs() < 0.01
                || (p - 150.0).abs() < 0.01
                || (p - 200.0).abs() < 0.01
        ) {
            return String::new();
        }
        parts.push(font_stretch_keyword_str(style.font_stretch));
    }
    // size 恒显；line-height 非 normal 显作 "size / lh"。
    let size = length_to_css(&style.font_size, font_size_px);
    let lh = line_height_str(&style.line_height, font_size_px);
    if lh != "normal" {
        parts.push(format!("{size} / {lh}"));
    } else {
        parts.push(size);
    }
    // 刀 N：简写 family 位多 ident 序列免引号（css-fonts-4 <family-name> =
    // <custom-ident>+；font-computed.html canonical 以原文 verbatim 驱动）。
    // 单 ident/需引号名维持既有 quote_font_family 判别。
    let family = style
        .font_family
        .iter()
        .map(|f| {
            let bare = f.trim_matches('"').trim_matches('\'');
            if bare.split_ascii_whitespace().all(is_css_ident) && !bare.is_empty() {
                bare.to_string()
            } else {
                quote_font_family(bare)
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    parts.push(family);
    parts.join(" ")
}

/// 刀 N：font-variant-caps 计算值串化（css-fonts-4 §font-variant-caps-prop；
/// 简写位仅 <font-variant-css21>，全值域串化供 gCS 长手/未来扩展共用）。
fn font_variant_caps_str(v: &FontVariantCapsValue) -> String {
    match v {
        FontVariantCapsValue::Normal => "normal".to_string(),
        FontVariantCapsValue::SmallCaps => "small-caps".to_string(),
        FontVariantCapsValue::AllSmallCaps => "all-small-caps".to_string(),
        FontVariantCapsValue::PetiteCaps => "petite-caps".to_string(),
        FontVariantCapsValue::AllPetiteCaps => "all-petite-caps".to_string(),
        FontVariantCapsValue::Unicase => "unicase".to_string(),
        FontVariantCapsValue::TitlingCaps => "titling-caps".to_string(),
    }
}

/// 刀 N：font-stretch 百分比 → 关键字 canonical（css-fonts-4 §font-width-prop
/// 映射反查，[`zero_css_parser::values::parse_font_stretch`] 同表；表外值保 %）。
fn font_stretch_keyword_str(pct: f32) -> String {
    match pct {
        p if (p - 50.0).abs() < 0.01 => "ultra-condensed".to_string(),
        p if (p - 62.5).abs() < 0.01 => "extra-condensed".to_string(),
        p if (p - 75.0).abs() < 0.01 => "condensed".to_string(),
        p if (p - 87.5).abs() < 0.01 => "semi-condensed".to_string(),
        p if (p - 112.5).abs() < 0.01 => "semi-expanded".to_string(),
        p if (p - 125.0).abs() < 0.01 => "expanded".to_string(),
        p if (p - 150.0).abs() < 0.01 => "extra-expanded".to_string(),
        p if (p - 200.0).abs() < 0.01 => "ultra-expanded".to_string(),
        p => format_num(p as f64, "%"),
    }
}

/// 族名是合法 CSS 标识符（非空、首字符非数字/`-数字`、仅 ident 字符）→ 不引号；否则双引号
///（转义内嵌 `"`、`\`）。对齐 real browser 的 font-family 序列化。
fn quote_font_family(name: &str) -> String {
    if is_css_ident(name) {
        name.to_string()
    } else {
        let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    }
}

/// 判断字符串是否为合法 CSS 标识符（font-family 不引号条件）。非空；首字符为字母/下划线/
/// 连字符（但非 `-` 后跟数字，如 `-1`）；其余字符为字母/数字/`-`/`_`。
fn is_css_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    // 首字符：字母/_；或 `-` 后非数字（CSS：`-` 须后跟 ident 字符，不能直接跟数字）。
    let first_ok = first.is_ascii_alphabetic()
        || first == '_'
        || (first == '-' && !matches!(chars.clone().next(), Some(c) if c.is_ascii_digit()));
    first_ok && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn flex_direction_str(d: &FlexDirectionValue) -> String {
    match d {
        FlexDirectionValue::Row => "row",
        FlexDirectionValue::RowReverse => "row-reverse",
        FlexDirectionValue::Column => "column",
        FlexDirectionValue::ColumnReverse => "column-reverse",
    }
    .to_string()
}

/// justify-content / align-items / align-self 共用（CSS Box Align 3）。
fn alignment_str(a: &AlignmentValue) -> String {
    match a {
        AlignmentValue::Auto => "auto",
        AlignmentValue::Normal => "normal",
        // 刀 k366（css-align-3 §3.3/§5.2.1 计算值：flex-start→flow-start、
        // flex-end→flow-end——WPT css-align 计算值语料以此代规范化，
        // contentPosition/selfPosition computed classes 钉面）。
        AlignmentValue::FlexStart => "flow-start",
        AlignmentValue::FlexEnd => "flow-end",
        AlignmentValue::Center => "center",
        AlignmentValue::SpaceBetween => "space-between",
        AlignmentValue::SpaceAround => "space-around",
        AlignmentValue::SpaceEvenly => "space-evenly",
        AlignmentValue::Stretch => "stretch",
        AlignmentValue::Start => "start",
        AlignmentValue::End => "end",
        // css-align-3 §3.4/§5.3：computed value = as specified（R6918 新关键字）。
        AlignmentValue::SelfStart => "self-start",
        AlignmentValue::SelfEnd => "self-end",
        AlignmentValue::Left => "left",
        AlignmentValue::Right => "right",
        AlignmentValue::Baseline => "baseline",
        AlignmentValue::LastBaseline => "last baseline",
        // R5401（css-align-3 §overflow-values）：computed value = as specified。
        AlignmentValue::SafeStart => "safe start",
        AlignmentValue::SafeEnd => "safe end",
        AlignmentValue::SafeFlexStart => "safe flow-start",
        AlignmentValue::SafeFlexEnd => "safe flow-end",
        AlignmentValue::SafeCenter => "safe center",
        // 刀 k366：overflow 修饰全形（as specified，css-align-computed 钉面）。
        AlignmentValue::SafeNormal => "safe normal",
        AlignmentValue::UnsafeNormal => "unsafe normal",
        AlignmentValue::UnsafeEnd => "unsafe end",
        AlignmentValue::UnsafeCenter => "unsafe center",
        AlignmentValue::UnsafeFlexStart => "unsafe flow-start",
        AlignmentValue::UnsafeFlexEnd => "unsafe flow-end",
        AlignmentValue::SafeSelfEnd => "safe self-end",
        AlignmentValue::SafeLeft => "safe left",
        AlignmentValue::UnsafeLeft => "unsafe left",
        AlignmentValue::UnsafeRight => "unsafe right",
    }
    .to_string()
}

fn writing_mode_str(w: &WritingModeValue) -> String {
    match w {
        WritingModeValue::HorizontalTb => "horizontal-tb",
        WritingModeValue::VerticalRl => "vertical-rl",
        WritingModeValue::VerticalLr => "vertical-lr",
    }
    .to_string()
}

fn object_fit_str(o: &ObjectFitComputedValue) -> String {
    match o {
        ObjectFitComputedValue::Fill => "fill",
        ObjectFitComputedValue::Contain => "contain",
        ObjectFitComputedValue::Cover => "cover",
        ObjectFitComputedValue::None => "none",
        ObjectFitComputedValue::ScaleDown => "scale-down",
    }
    .to_string()
}

fn isolation_str(i: &IsolationValue) -> String {
    match i {
        IsolationValue::Auto => "auto",
        IsolationValue::Isolate => "isolate",
    }
    .to_string()
}

fn mix_blend_mode_str(m: &MixBlendModeComputedValue) -> String {
    match m {
        MixBlendModeComputedValue::Normal => "normal",
        MixBlendModeComputedValue::Multiply => "multiply",
        MixBlendModeComputedValue::Screen => "screen",
        MixBlendModeComputedValue::Overlay => "overlay",
        MixBlendModeComputedValue::Darken => "darken",
        MixBlendModeComputedValue::Lighten => "lighten",
        MixBlendModeComputedValue::ColorDodge => "color-dodge",
        MixBlendModeComputedValue::ColorBurn => "color-burn",
        MixBlendModeComputedValue::HardLight => "hard-light",
        MixBlendModeComputedValue::SoftLight => "soft-light",
        MixBlendModeComputedValue::Difference => "difference",
        MixBlendModeComputedValue::Exclusion => "exclusion",
        MixBlendModeComputedValue::Hue => "hue",
        MixBlendModeComputedValue::Saturation => "saturation",
        MixBlendModeComputedValue::Color => "color",
        MixBlendModeComputedValue::Luminosity => "luminosity",
    }
    .to_string()
}

fn pointer_events_str(p: &PointerEventsValue) -> String {
    match p {
        PointerEventsValue::Auto => "auto",
        PointerEventsValue::BoundingBox => "bounding-box",
        PointerEventsValue::None => "none",
        PointerEventsValue::VisiblePainted => "visiblePainted",
        PointerEventsValue::VisibleFill => "visibleFill",
        PointerEventsValue::VisibleStroke => "visibleStroke",
        PointerEventsValue::Visible => "visible",
        PointerEventsValue::Painted => "painted",
        PointerEventsValue::Fill => "fill",
        PointerEventsValue::Stroke => "stroke",
        PointerEventsValue::All => "all",
        PointerEventsValue::Inherit => "inherit",
    }
    .to_string()
}

fn user_select_str(u: &UserSelectValue) -> String {
    match u {
        UserSelectValue::Auto => "auto",
        UserSelectValue::Text => "text",
        UserSelectValue::None => "none",
        UserSelectValue::All => "all",
        UserSelectValue::Contain => "contain",
    }
    .to_string()
}

/// list-style-type：~28 builtin 关键字 + Custom(name)（`@counter-style` 名，不引号）+
/// String(s)（`<string>` 标记，双引号）。对齐 Chromium getComputedStyle 序列化。
fn list_style_type_str(t: &ListStyleTypeValue) -> String {
    match t {
        ListStyleTypeValue::Disc => "disc".into(),
        ListStyleTypeValue::Circle => "circle".into(),
        ListStyleTypeValue::Square => "square".into(),
        ListStyleTypeValue::Decimal => "decimal".into(),
        ListStyleTypeValue::DecimalLeadingZero => "decimal-leading-zero".into(),
        ListStyleTypeValue::LowerRoman => "lower-roman".into(),
        ListStyleTypeValue::UpperRoman => "upper-roman".into(),
        ListStyleTypeValue::LowerAlpha => "lower-alpha".into(),
        ListStyleTypeValue::UpperAlpha => "upper-alpha".into(),
        ListStyleTypeValue::LowerGreek => "lower-greek".into(),
        ListStyleTypeValue::Persian => "persian".into(),
        ListStyleTypeValue::Armenian => "armenian".into(),
        ListStyleTypeValue::LowerArmenian => "lower-armenian".into(),
        ListStyleTypeValue::Georgian => "georgian".into(),
        ListStyleTypeValue::Hebrew => "hebrew".into(),
        ListStyleTypeValue::ArabicIndic => "arabic-indic".into(),
        ListStyleTypeValue::Devanagari => "devanagari".into(),
        ListStyleTypeValue::Bengali => "bengali".into(),
        ListStyleTypeValue::Gujarati => "gujarati".into(),
        ListStyleTypeValue::Gurmukhi => "gurmukhi".into(),
        ListStyleTypeValue::Kannada => "kannada".into(),
        ListStyleTypeValue::Malayalam => "malayalam".into(),
        ListStyleTypeValue::Tamil => "tamil".into(),
        ListStyleTypeValue::Oriya => "oriya".into(),
        ListStyleTypeValue::Mongolian => "mongolian".into(),
        ListStyleTypeValue::Tibetan => "tibetan".into(),
        ListStyleTypeValue::Thai => "thai".into(),
        ListStyleTypeValue::Telugu => "telugu".into(),
        ListStyleTypeValue::Lao => "lao".into(),
        ListStyleTypeValue::Khmer => "khmer".into(),
        ListStyleTypeValue::Myanmar => "myanmar".into(),
        ListStyleTypeValue::CjkDecimal => "cjk-decimal".into(),
        ListStyleTypeValue::EthiopicNumeric => "ethiopic-numeric".into(),
        // R3835：§6.2 limited CJK/日/韩预定义序列化。
        ListStyleTypeValue::JapaneseInformal => "japanese-informal".into(),
        ListStyleTypeValue::JapaneseFormal => "japanese-formal".into(),
        ListStyleTypeValue::SimpChineseInformal => "simp-chinese-informal".into(),
        ListStyleTypeValue::SimpChineseFormal => "simp-chinese-formal".into(),
        ListStyleTypeValue::TradChineseInformal => "trad-chinese-informal".into(),
        ListStyleTypeValue::TradChineseFormal => "trad-chinese-formal".into(),
        ListStyleTypeValue::KoreanHangulFormal => "korean-hangul-formal".into(),
        ListStyleTypeValue::KoreanHanjaInformal => "korean-hanja-informal".into(),
        ListStyleTypeValue::KoreanHanjaFormal => "korean-hanja-formal".into(),
        ListStyleTypeValue::CjkEarthlyBranch => "cjk-earthly-branch".into(),
        ListStyleTypeValue::CjkHeavenlyStem => "cjk-heavenly-stem".into(),
        ListStyleTypeValue::Hiragana => "hiragana".into(),
        ListStyleTypeValue::HiraganaIroha => "hiragana-iroha".into(),
        ListStyleTypeValue::Katakana => "katakana".into(),
        ListStyleTypeValue::KatakanaIroha => "katakana-iroha".into(),
        ListStyleTypeValue::DisclosureOpen => "disclosure-open".into(),
        ListStyleTypeValue::DisclosureClosed => "disclosure-closed".into(),
        ListStyleTypeValue::None => "none".into(),
        ListStyleTypeValue::Custom(name) => name.clone(),
        ListStyleTypeValue::String(s) => {
            let escaped = s.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"{escaped}\"")
        }
    }
}

fn list_style_position_str(p: &ListStylePositionValue) -> String {
    match p {
        ListStylePositionValue::Outside => "outside",
        ListStylePositionValue::Inside => "inside",
    }
    .to_string()
}

// ── 数值/special 族序列化（R2711）──

/// flex-basis：auto/content/length（em 已在 resolve 阶段转 Px）。
fn flex_basis_str(b: &FlexBasisValue, font_size_px: f64) -> String {
    match b {
        FlexBasisValue::Auto => "auto".to_string(),
        FlexBasisValue::Content => "content".to_string(),
        FlexBasisValue::Length(lv) => {
            // css-flexbox-1 §7.2：flex-basis 负值非法——literal 形 parse 期拒
            //（flex_basis_length_is_valid `v >= 0`），calc 静态负值 parse 期
            // 不可裁决 → computed 钳 0（Chromium oracle：WPT flex-basis-computed
            // `calc(10px - 0.5em)` → `0px`、flex-computed `calc(-10em)` → `0px`
            // 钉面）。% 形无解析基准不钳（负 % used 面在 layout 钳）。
            // k38444 rebase 修复：37b6313fa（他流 perf 笔）曾塌缩本臂为裸
            // length_to_css 丢 k38443 钳 0 面（census 既有 P 回归险），冲突解
            // 保 k38443 语义全集。
            let mut s = length_to_css(lv, font_size_px);
            // R5508 裸 fit-content（apply 层 FitContent(100%) 别名存储，k203
            // 镜像）gCS 回显裸关键字（css-sizing-3 §5.2；Chrome 同形——
            // sizing_computed_with_slot 同款塌缩；真 `fit-content(100%)` 拼写
            // 与裸关键字收敛同存储，回显同形）。
            if s == "fit-content(100%)" {
                s = "fit-content".to_string();
            }
            if s.starts_with('-') && s.ends_with("px") {
                "0px".to_string()
            } else {
                s
            }
        }
        // k38444（css-sizing-4 §funcdef-width-stretch）：stretch(<lp>) 函数式
        // computed 保留函数壳、内参绝对化（resolve 阶段 calc/相对单位已 px 化
        // ——WPT flex-basis-stretch-function `stretch(10px)` → `stretch(10px)`、
        // `stretch(20%)` → `stretch(20%)`、`stretch(calc(10px + 0.5em))`
        // font 20px → `stretch(20px)` 钉面）。
        FlexBasisValue::StretchFn(lv) => format!("stretch({})", length_to_css(lv, font_size_px)),
    }
}

/// aspect-ratio：解析声明带分量原形 (w, h) → `w / h`（含 auto → `auto w / h`）
/// 保形串化——Chrome 计算值返原形（css-sizing-4 §serialize-a-ratio：
/// `"16 / 9"`／bare `2` 返 `"2 / 1"`；kc5r100 刀 β 落分量存储，random-computed
/// `3 / 9` 钉面，旧合并形 `1.7778 / 1` diverge 消解）；动画插值车道无分量
///（合并值）→ `x / 1` 规范形（`0.25 / 1`，刀 FAM-F 形不变）；None → `auto`。
fn aspect_ratio_str(ratio: Option<f32>, wh: Option<(f32, f32)>, auto: bool) -> String {
    let prefix = if auto { "auto " } else { "" };
    match (wh, ratio) {
        (Some((w, h)), _) => {
            format!("{prefix}{} / {}", format_num(w as f64, ""), format_num(h as f64, ""))
        }
        (None, None) => "auto".to_string(),
        (None, Some(r)) => format!("{prefix}{} / 1", format_num(r as f64, "")),
    }
}

/// transform gCS matrix 串化（k239：wptfyi-css calc-angle-values 27F／
/// calc-infinity-nan-computed rotate 15F 的 `testTransformValuesCloseTo` helper
/// 全族驱动——helper 对 gCS `transform` 串剥 `matrix(` 壳拆分量 approx equals）。
///
/// Chromium `getComputedStyle().transform` 对非 none 值返 **resolved matrix**
///（css-transforms-1 #transform-property computed value）；gCS 读面与其对齐，独立
/// 入口不共用 [`transform_to_css`]——动画 keyframe underlying 序列化维持函数列表
/// 口径不动（k233 动画域解耦，gCS 读面与 keyframe 串化分通道）。
///
/// 2D 矩阵乘积口径与渲染侧 `paint/transform.rs` 分解一致：translate 百分比在
/// computed 级不解析（无 border-box 参照）→ 0；非有限分量钳 0（css-values-4 §10.10：
/// transform 非有限值按 0 参与矩阵化——WPT `rotate(calc(infinity * 1deg))` ==
/// `rotate(0deg)` oracle）。真 3D 形（rotate3d/perspective/不可投影 matrix3d）无
/// 投影语义，回落函数列表（维持既有行为）。
/// <https://drafts.csswg.org/css-transforms-1/#transform-property>
fn transform_matrix_to_css(t: &TransformValue) -> String {
    match t {
        TransformValue::None => "none".to_string(),
        TransformValue::List(fns) => {
            // k38406：含 3D 函数的列表先走整列表 4×4 连乘 + 2D 投影可逆性判别
            //（[`transform_matrix_face_composed`]）；纯 2D 列表 / % 混合回落维持
            // 函数级 2D 乘积口径（[`transform_list_matrix_2d`]）。
            if let Some(s) = transform_matrix_face_composed(fns) {
                s
            } else {
                match transform_list_matrix_2d(fns) {
                    Some([a, b, c, d, e, f]) => format!(
                        "matrix({}, {}, {}, {}, {}, {})",
                        css_matrix_num(a),
                        css_matrix_num(b),
                        css_matrix_num(c),
                        css_matrix_num(d),
                        css_matrix_num(e),
                        css_matrix_num(f),
                    ),
                    None => fns.iter().map(transform_function_to_css).collect::<Vec<_>>().join(" "),
                }
            }
        }
    }
}

/// 3D 变换函数集合（css-transforms-2 §3D transform functions）：gCS matrix face
/// 需整列表 4×4 连乘的函数（[`transform_matrix_face_composed`] 分流判定）。
/// % 混合形（`TranslateMixed` 族）不入集合——无 4×4 语义，维持旧链回落。
fn is_3d_transform_function(f: &TransformFunction) -> bool {
    // scaleZ 不入集合：diag(1,1,sz) 对 x/y 2D 投影恒等（R3832 恒等臂），
    // 入集合会把纯 2D 列表误入 4×4 全精度域（css-transforms-1 scaleZ 2D 投影）。
    matches!(
        f,
        TransformFunction::RotateX(_)
            | TransformFunction::RotateY(_)
            | TransformFunction::Rotate3d(_, _, _, _)
            | TransformFunction::Translate3d(_, _, _)
            | TransformFunction::Scale3d(_, _, _)
            | TransformFunction::Matrix3d(_)
            | TransformFunction::Perspective(_)
    )
}

/// k38406：含 3D 函数的 transform 列表 gCS matrix face——整列表 4×4 连乘后按
/// **2D 投影可逆性**判别输出形（css-transforms-1 #transform-property resolved
/// value；Chromium 观测：rotateX(60deg) → `matrix(1, 0, 0, 0.5, 0, 0)`、
/// rotateX(90deg) → `matrix3d(...)`）。w 行恒定且投影 det 非零 → 六元组
/// `matrix(...)`（z 行列分量降维丢弃）；透视面（w 行非恒定）或奇异投影
///（如 rotateX(90)，det=cos90→0）→ `matrix3d(...)` 全展开。
///
/// 纯 2D 列表返 None 不入本链（函数级 2D 乘积 [`transform_list_matrix_2d`]
/// 口径不动，零漂移）；任一函数无 4×4 语义（% 混合形与 3D 函数同列表）→
/// None 落回旧链。旧链的 rotateX/rotateY 函数级投影臂仍作 % 混合回落可达，
/// 但纯 3D 列表不再经它（A2 膜 61F 根因：函数级投影把 `[rotateX(20),
/// rotateX(40)]` 乘成 cos20·cos40，列表级连乘 R(20)·R(40)=R(60) 才是规范语义）。
fn transform_matrix_face_composed(fns: &[TransformFunction]) -> Option<String> {
    if !fns.iter().any(is_3d_transform_function) {
        return None;
    }
    let flat = crate::animation::transform_compose::list_matrix4_flat(fns)?;
    // Only matrices truly representable as a 2D affine transform can be
    // projected to matrix(); any non-zero z row/column or perspective component
    // must stay matrix3d (rotateX/rotateY/rotate3d etc.).
    let eps = 1e-12;
    let is_2d_compatible = flat[2].abs() < eps
        && flat[3].abs() < eps
        && flat[6].abs() < eps
        && flat[7].abs() < eps
        && flat[8].abs() < eps
        && flat[9].abs() < eps
        && (flat[10] - 1.0).abs() < eps
        && flat[11].abs() < eps
        && flat[14].abs() < eps
        && (flat[15] - 1.0).abs() < eps;
    // 投影六元组取法与 [`crate::paint::transform::matrix3d_2d_projection`] 同：
    //(a, b, c, d, e, f) = (M11, M21, M12, M22, tx, ty)（列主序 flat 下标 0/1/4/5/12/13）。
    let (a, b, c, d, e, f) = (flat[0], flat[1], flat[4], flat[5], flat[12], flat[13]);
    if is_2d_compatible {
        Some(format!(
            "matrix({}, {}, {}, {}, {}, {})",
            css_matrix_num(a),
            css_matrix_num(b),
            css_matrix_num(c),
            css_matrix_num(d),
            css_matrix_num(e),
            css_matrix_num(f),
        ))
    } else {
        Some(transform_function_to_css(&TransformFunction::Matrix3d(Box::new(flat))))
    }
}

/// matrix 分量数字串：`-0` 归 `0`（f64 相等比较覆盖）；Rust f64 Display 即最短
/// 往返表示，与 JS `Number.prototype.toString`（Chromium matrix 分量格式）同形。
fn css_matrix_num(v: f64) -> String {
    let v = if v == 0.0 { 0.0 } else { v };
    format!("{}", v)
}

/// 非有限分量钳 0（css-values-4 §10.10 transform 通道口径，见 [`transform_matrix_to_css`]）。
fn finite_or_zero(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

/// 角度/轴分量 canonical 量化（k239 补面）：format_num 6 位有效往返。插值/动画
/// 咨询串出同一条 canonical（`interpolate_transform_value` 经 [`transform_to_css`]
/// format_num 输出），gCS matrix face 三角函数输入须对齐同一量化角——store 全精度
/// 角与 consult 量化角差 ~0.004°，tan 在大角 sec²≈21 放大越 roundNumbers(2) 比较
/// 边界（r2 电池 transf 12 P2F＝skewX/skewY 17.5rad 系：静态 tan(17.5rad) 与
/// 升形 tan(1002.68deg) 分道）。非有限入参原样返（保持 [`finite_or_zero`] 0 化）。
fn css_quant(v: f64) -> f64 {
    if !v.is_finite() {
        return v;
    }
    format_num(v, "").parse::<f64>().unwrap_or(v)
}

/// 函数列表 → 2D 矩阵乘积（行主序 `[a, b, c, d, e, f]`）。含真 3D 形返 None。
///
/// 各函数 2D 分解与渲染侧 `paint/transform.rs` 逐函数分解同口径（rotateX/rotateY
/// 的轴投影、translate3d 丢 z、scale3d/scaleZ 的 2D 形）；`Rotate3d`/`Perspective`
/// 渲染侧为恒等近似、无独立矩阵语义，返 None 回落。k239 起角度/轴分量经
/// [`css_quant`] canonical 量化（口径见该函数）；`pub(crate)` 复用于
/// animation/transform_interp 异种 2D matrix 插值回退。
pub(crate) fn transform_list_matrix_2d(fns: &[TransformFunction]) -> Option<[f64; 6]> {
    let (mut a, mut b, mut c, mut d, mut e, mut f) = (1.0_f64, 0.0, 0.0, 1.0, 0.0, 0.0);
    for func in fns {
        let (fa, fb, fc, fd, ftx, fty) = match func {
            TransformFunction::Translate(dx, dy) => (1.0, 0.0, 0.0, 1.0, finite_or_zero(*dx), finite_or_zero(*dy)),
            TransformFunction::TranslateMixed(tx, txp, ty, typ) => (
                1.0,
                0.0,
                0.0,
                1.0,
                if *txp { 0.0 } else { finite_or_zero(*tx) },
                if *typ { 0.0 } else { finite_or_zero(*ty) },
            ),
            // k38358r2：translate 属性混合 % 三值形 2D 投影（z 分量不入 2D 矩阵）。
            TransformFunction::Translate3dMixed(tx, txp, ty, typ, _tz) => (
                1.0,
                0.0,
                0.0,
                1.0,
                if *txp { 0.0 } else { finite_or_zero(*tx) },
                if *typ { 0.0 } else { finite_or_zero(*ty) },
            ),
            // k38408：translate 属性 calc 混合槽 2D 投影（px 项直入，% 项无
            // rect 不可绝对化 → 0 同 TranslateMixed % 语义；z 分量不入）。
            TransformFunction::TranslateCalc(tpx, _tpc, tpy, _typc, _tz) => {
                (1.0, 0.0, 0.0, 1.0, finite_or_zero(*tpx), finite_or_zero(*tpy))
            }
            TransformFunction::TranslateXMixed(tx, txp) => {
                (1.0, 0.0, 0.0, 1.0, if *txp { 0.0 } else { finite_or_zero(*tx) }, 0.0)
            }
            TransformFunction::TranslateYMixed(ty, typ) => {
                (1.0, 0.0, 0.0, 1.0, 0.0, if *typ { 0.0 } else { finite_or_zero(*ty) })
            }
            TransformFunction::TranslateX(dx) => (1.0, 0.0, 0.0, 1.0, finite_or_zero(*dx), 0.0),
            TransformFunction::TranslateY(dy) => (1.0, 0.0, 0.0, 1.0, 0.0, finite_or_zero(*dy)),
            TransformFunction::Rotate(deg) | TransformFunction::RotateZ(deg) => {
                let rad = css_quant(finite_or_zero(*deg)).to_radians();
                (rad.cos(), rad.sin(), -rad.sin(), rad.cos(), 0.0, 0.0)
            }
            TransformFunction::Scale(sx, sy) => {
                let sy = sy.unwrap_or(*sx);
                (finite_or_zero(*sx), 0.0, 0.0, finite_or_zero(sy), 0.0, 0.0)
            }
            TransformFunction::ScaleX(sx) => (finite_or_zero(*sx), 0.0, 0.0, 1.0, 0.0, 0.0),
            TransformFunction::ScaleY(sy) => (1.0, 0.0, 0.0, finite_or_zero(*sy), 0.0, 0.0),
            // scaleZ 的 2D 投影恒等（渲染侧 R3832 同口径）。
            TransformFunction::ScaleZ(_) => (1.0, 0.0, 0.0, 1.0, 0.0, 0.0),
            TransformFunction::Skew(ax, ay) => {
                // css-transforms-1 §skew：skew(ax, ay) = matrix(1, tan(ay),
                // tan(ax), 1)（独立双轴剪切，d 恒 1；skewX·skewY 的交叉项仅在
                // 两个独立函数组合时由矩阵连乘产生）。
                let tan_ax = css_quant(finite_or_zero(*ax)).to_radians().tan();
                let tan_ay = ay
                    .map(|v| css_quant(finite_or_zero(v)).to_radians().tan())
                    .unwrap_or(0.0);
                (1.0, tan_ay, tan_ax, 1.0, 0.0, 0.0)
            }
            // rotateX/rotateY 轴投影（渲染侧 R3833 同口径：rotX(θ) → scaleY 投影形）。
            TransformFunction::RotateX(deg) => {
                let cos = css_quant(finite_or_zero(*deg)).to_radians().cos();
                (1.0, 0.0, 0.0, cos, 0.0, 0.0)
            }
            TransformFunction::RotateY(deg) => {
                let cos = css_quant(finite_or_zero(*deg)).to_radians().cos();
                (cos, 0.0, 0.0, 1.0, 0.0, 0.0)
            }
            TransformFunction::Translate3d(dx, dy, _) => (1.0, 0.0, 0.0, 1.0, finite_or_zero(*dx), finite_or_zero(*dy)),
            TransformFunction::Scale3d(sx, sy, _) => (finite_or_zero(*sx), 0.0, 0.0, finite_or_zero(*sy), 0.0, 0.0),
            TransformFunction::Matrix(ma, mb, mc, md, me, mf) => (
                finite_or_zero(*ma),
                finite_or_zero(*mb),
                finite_or_zero(*mc),
                finite_or_zero(*md),
                finite_or_zero(*me),
                finite_or_zero(*mf),
            ),
            // R5191：matrix3d 2D 投影形展开；真 3D 形投影失败回落。
            TransformFunction::Matrix3d(m) => {
                let (ma, mb, mc, md, me, mf) = crate::paint::transform::matrix3d_2d_projection(m)?;
                (ma, mb, mc, md, me, mf)
            }
            TransformFunction::Rotate3d(_, _, _, _) | TransformFunction::Perspective(_) => return None,
        };

        // 矩阵右乘：current = current * func（与渲染侧乘序一致）。
        let new_a = a * fa + c * fb;
        let new_b = b * fa + d * fb;
        let new_c = a * fc + c * fd;
        let new_d = b * fc + d * fd;
        let new_e = a * ftx + c * fty + e;
        let new_f = b * ftx + d * fty + f;
        a = new_a;
        b = new_b;
        c = new_c;
        d = new_d;
        e = new_e;
        f = new_f;
    }
    Some([a, b, c, d, e, f])
}

/// transform：按 CSS Transforms L1/L2 计算值序列化为**函数列表**（none / 空格分隔函数）。
///
/// **已知 diverge**：Chromium getComputedStyle 对非 none transform 返 **resolved matrix**
///（`matrix(...)` / `matrix3d(...)`）；CSS 规范（L1/L2）+ Firefox 返函数列表（长度解析为 px、
/// 百分比保留——border-box 相对，须 layout 故保 `%`）。ZeroWeb 返函数列表（spec-correct）。
/// R5191：`pub(crate)` 供动画 keyframe underlying 序列化复用（css-animations-1
/// §keyframes 隐式边界帧 = underlying value；animation.rs `underlying_cascade_value`）。
pub(crate) fn transform_to_css(t: &TransformValue) -> String {
    match t {
        TransformValue::None => "none".to_string(),
        TransformValue::List(fns) => fns.iter().map(transform_function_to_css).collect::<Vec<_>>().join(" "),
    }
}

/// transform-origin：按 CSS Transforms L1 计算值序列化为两/三个长度（空格连接）。
///
/// 存储为 `transform_origin_x`/`transform_origin_y` 两个 `LengthValue`（＋k281
/// `transform_origin_z: Option<LengthValue>` 三值形 z `<length>` 位），默认均为
/// `50%`（即关键字 `center` 的计算值）。经 [`length_to_css`]：px 指定值精确、
/// 百分比保留为 `N%`；z 有声明时追加第三分量（静态回落路径——box 解析 echo
/// 见 [`super::computed_style_perspective_origin`] 同族门集）。
///
/// **已知 diverge（同 transform / width·height used-value）**：Chromium getComputedStyle 对
/// transform-origin 返 **used** 值（border-box 中心绝对 px，如 `100px 50px`）；CSS 规范 + Firefox
/// 返**计算值**（百分比/指定 px）。本静态串化返计算值（spec-correct）；k281 起
/// echo 门集（perspective-origin 同族）在非 inline/none 盒上解析为 used px——
/// 与 Chromium 一致（css-transforms parsing/transform-origin-computed 23 断言页
/// 仲裁）。
fn transform_origin_to_css(x: &LengthValue, y: &LengthValue, z: Option<&LengthValue>, font_size_px: f64) -> String {
    let mut out = format!("{} {}", length_to_css(x, font_size_px), length_to_css(y, font_size_px));
    if let Some(zv) = z {
        out.push(' ');
        out.push_str(&length_to_css(zv, font_size_px));
    }
    out
}

/// contain：按 CSS Containment L1/L2 计算值序列化。
///
/// `None`/`Strict`/`Content`/`Size`/`Layout`/`Style`/`Paint` → 对应关键字（`strict`/`content`
/// 保留 shorthand 不展开，与 Chromium getComputedStyle 一致）；`Custom(u8)` 位掩码按 spec 语法序
///（`size || layout || paint || style`）解码为空格分隔关键字列表。空位掩码→`none`（防御性，
/// parser 正常不产 Custom(0)）。
fn contain_to_css(c: &ContainComputedValue) -> String {
    use ContainComputedValue as C;
    match c {
        C::None => "none".to_string(),
        C::Strict => "strict".to_string(),
        C::Content => "content".to_string(),
        C::Size => "size".to_string(),
        C::Layout => "layout".to_string(),
        C::Style => "style".to_string(),
        C::Paint => "paint".to_string(),
        C::InlineSize => "inline-size".to_string(),
        C::Custom(flags) => {
            let mut parts: Vec<&str> = Vec::new();
            if (flags & C::FLAG_SIZE) != 0 {
                parts.push("size");
            }
            if (flags & C::FLAG_LAYOUT) != 0 {
                parts.push("layout");
            }
            if (flags & C::FLAG_PAINT) != 0 {
                parts.push("paint");
            }
            if (flags & C::FLAG_STYLE) != 0 {
                parts.push("style");
            }
            if (flags & C::FLAG_INLINE_SIZE) != 0 {
                parts.push("inline-size");
            }
            if parts.is_empty() {
                "none".to_string()
            } else {
                parts.join(" ")
            }
        }
    }
}

/// filter：按 CSS Filter Effects 计算值序列化为**函数列表**（none / 空格分隔函数）。
///
/// 空 `Vec`（= `filter: none`，见 `parse_filter_list`）→ `none`；否则各函数空格连接。
/// 长度函数 `blur` 为 px；数值函数（brightness/contrast/...）无单位；`hue-rotate` 为 `deg`；
/// `drop-shadow` 颜色经 [`crate::resolve_color_current`] 解析（currentcolor→元素计算 color）后串行化。
fn filter_to_css(filters: &[FilterComputedValue], element_color: &ColorValue) -> String {
    if filters.is_empty() {
        return "none".to_string();
    }
    filters
        .iter()
        .map(|f| filter_function_to_css(f, element_color))
        .collect::<Vec<_>>()
        .join(" ")
}

/// 序列化单个 [`FilterComputedValue`] 函数。
fn filter_function_to_css(f: &FilterComputedValue, element_color: &ColorValue) -> String {
    use FilterComputedValue as F;
    match f {
        F::None => "none".to_string(),
        F::Blur(n) => format!("blur({})", format_num(*n as f64, "px")),
        F::Brightness(n) => format!("brightness({})", format_num(*n as f64, "")),
        F::Contrast(n) => format!("contrast({})", format_num(*n as f64, "")),
        F::Grayscale(n) => format!("grayscale({})", format_num(*n as f64, "")),
        F::HueRotate(n) => format!("hue-rotate({}deg)", format_num(*n as f64, "")),
        F::Invert(n) => format!("invert({})", format_num(*n as f64, "")),
        F::Opacity(n) => format!("opacity({})", format_num(*n as f64, "")),
        F::Saturate(n) => format!("saturate({})", format_num(*n as f64, "")),
        F::Sepia(n) => format!("sepia({})", format_num(*n as f64, "")),
        F::DropShadow(x, y, blur, color) => format!(
            // 计算值串化 color 前置（上游 Chrome 形：`drop-shadow(rgb(0, 128, 0)
            // 100px 0px 0px)`，drop-shadow-currentcolor-inheritance 语料钉面；
            // kc5r100 刀 β P07——旧序 color 尾置 random-computed 等值断言误红）。
            "drop-shadow({} {} {} {})",
            color_to_css(&crate::resolve_color_current(color, element_color)),
            format_num(*x as f64, "px"),
            format_num(*y as f64, "px"),
            format_num(*blur as f64, "px"),
        ),
        // R4273：url() 引用计算值串化为带引号形（cssom-1 serialization）。
        F::Url(r) => {
            let escaped = r.replace('\\', "\\\\").replace('"', "\\\"");
            format!("url(\"{escaped}\")")
        }
    }
}

/// transform-style：CSS Transforms 2 计算值（flat / preserve-3d）。
fn transform_style_str(t: &TransformStyleValue) -> String {
    match t {
        TransformStyleValue::Flat => "flat",
        TransformStyleValue::Preserve3d => "preserve-3d",
    }
    .to_string()
}

/// backface-visibility：CSS Transforms 2 计算值（visible / hidden）。
fn backface_visibility_str(b: &BackfaceVisibilityValue) -> String {
    match b {
        BackfaceVisibilityValue::Visible => "visible",
        BackfaceVisibilityValue::Hidden => "hidden",
    }
    .to_string()
}

/// perspective：CSS Transforms 2 计算值。ZeroWeb 用 `Px(0.0)` 表示 initial 值 `none`
///（见 `default_impl.rs` / `apply` 的 `none→Px(0.0)`），real browser getComputedStyle 对
/// perspective:none 返 `"none"`（对齐 [`sizing_length_to_css`] 的 INFINITY→none 模式）。
fn perspective_to_css(lv: &LengthValue, font_size_px: f64) -> String {
    match lv {
        LengthValue::Px(v) if *v == 0.0 => "none".to_string(),
        _ => length_to_css(lv, font_size_px),
    }
}

/// will-change：CSS Will Change 计算值。空 `Vec`（默认 + `will-change: auto`，见
/// `parse_will_change_list`）→ `auto`；否则按逗号列表序列化（`scroll-position` / `contents` /
/// 自定义属性名原样）。
fn will_change_to_css(list: &[WillChangeValue]) -> String {
    if list.is_empty() {
        return "auto".to_string();
    }
    // https://drafts.csswg.org/css-will-change-1/#will-change
    list.iter()
        .map(|v| match v {
            WillChangeValue::Auto => "auto",
            WillChangeValue::ScrollPosition => "scroll-position",
            WillChangeValue::Contents => "contents",
            WillChangeValue::Custom(s) => s.as_str(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// clip-path：按 CSS Masking 计算值序列化 basic-shape 函数。
///
/// `None`→`none`；`inset()` 四内缩按 box 简写折叠（1/2/3/4 值，同 margin 语法）+ 可选 `round`；
/// `circle()`/`ellipse()` 半径 + 可选 ` at <pos>`；`polygon()` 填充规则（仅 evenodd 输出）+ 逗号分隔顶点。
/// 长度经 [`length_to_css`]；半径关键字 closest-side/farthest-side 原样。
pub(crate) fn clip_path_to_css(c: &ClipPathValue, font_size_px: f64) -> String {
    use ClipPathValue as C;
    match c {
        C::None => "none".to_string(),
        C::Inset {
            top,
            right,
            bottom,
            left,
            round,
        } => {
            let mut inner = box_4_to_css(top, right, bottom, left, font_size_px);
            if let Some(r) = round {
                inner.push_str(&format!(" round {}", border_radius_computed_to_css(r, font_size_px)));
            }
            format!("inset({inner})")
        }
        C::Circle { radius, position } => {
            // css-shapes-1 computed 串形省缺省分量：缺省半径 closest-side
            // 省略（chrome computed 语料 oracle：`circle(at 800px 50%)`
            // 形；显式半径与非缺省关键字保留）。
            let mut inner = match radius {
                ClipPathRadius::ClosestSide => String::new(),
                other => clip_path_radius_to_css(other, font_size_px),
            };
            if let Some((x, y)) = position {
                // 缺省半径省略后 inner 为空——分隔符不能是 ` at` 的前导空格
                //（否则产出 `circle( at …)` 非法串形，circle-004 computed
                // 语料 390F 单一根因）。
                let sep = if inner.is_empty() { "" } else { " " };
                inner.push_str(&format!(
                    "{sep}at {} {}",
                    length_to_css(x, font_size_px),
                    length_to_css(y, font_size_px)
                ));
            }
            format!("circle({inner})")
        }
        C::Ellipse { rx, ry, position } => {
            // 双轴同缺省（closest-side closest-side）整体省略；单侧非缺省
            // 形保双半径（省一值破坏 rx ry 位置文法）。
            let both_default = matches!(rx, ClipPathRadius::ClosestSide) && matches!(ry, ClipPathRadius::ClosestSide);
            let mut inner = if both_default {
                String::new()
            } else {
                format!(
                    "{} {}",
                    clip_path_radius_to_css(rx, font_size_px),
                    clip_path_radius_to_css(ry, font_size_px)
                )
            };
            if let Some((x, y)) = position {
                // 同 circle 臂：空 inner 前导分隔符禁带空格。
                let sep = if inner.is_empty() { "" } else { " " };
                inner.push_str(&format!(
                    "{sep}at {} {}",
                    length_to_css(x, font_size_px),
                    length_to_css(y, font_size_px)
                ));
            }
            format!("ellipse({inner})")
        }
        C::Polygon { fill_rule, points } => {
            let pts = points
                .iter()
                .map(|(x, y)| format!("{} {}", length_to_css(x, font_size_px), length_to_css(y, font_size_px)))
                .collect::<Vec<_>>()
                .join(", ");
            match fill_rule {
                PolygonFillRule::NonZero => format!("polygon({pts})"),
                PolygonFillRule::EvenOdd => format!("polygon(evenodd, {pts})"),
            }
        }
        // shape()/path()/rect()/xywh()：css-shapes-2 四兄弟走 css-parser
        // canonical 串化。shape() 走 computed 级（位置关键字折 %、rotate 归
        // deg——chrome computed 串形语料钉面）；path()/rect()/xywh() 声明级
        // verbatim（path data 无单位、rect/xywh computed 折算后置挂账）。
        C::Shape(s) => shape_to_css_computed(s),
        C::Path(p) => path_to_css(p),
        C::Rect(r) => rect_to_css(r),
        C::Xywh(x) => xywh_to_css(x),
        // 刀 GBX：`[ <basic-shape> || <geometry-box> ]` 组合与裸 box
        // （css-masking-1 §the-clip-path）——非缺省盒保形后缀，default
        // border-box 省略（geometry-box 插值语料 computed oracle 钉面：
        // `circle(30px) content-box` 保形、`shape(...) border-box` 省略）。
        C::WithBox { shape, geometry } => {
            let core = match shape.as_deref() {
                Some(s) => clip_path_to_css(s, font_size_px),
                None => zero_css_parser::values::parse_basic_shape::geometry_box_keyword(geometry).to_string(),
            };
            if shape.is_some()
                && matches!(
                    geometry,
                    zero_css_parser::values::parse_extended_visual::MaskGeometryBoxValue::BorderBox
                )
            {
                core
            } else {
                format!(
                    "{core} {}",
                    zero_css_parser::values::parse_basic_shape::geometry_box_keyword(geometry)
                )
            }
        }
        // <clip-source> = <url>（css-masking-1 §the-clip-path computed value:
        // as specified）——括号内原文回显（引号形态保真；离散插值语料
        // `url("abc")` 计算面带引号钉面）。
        C::Url(s) => format!("url({s})"),
    }
}

/// shape-outside `<basic-shape>` 计算值串化：rect()/xywh() 折算等价 inset()
/// （css-shapes-1 §basic-shape-interpolation computed value 定义——右/下缘
/// 自左上角起算补差 `100% − v`；折算 fail-soft 回落 verbatim，既有挂账形）；
/// `<shape-box>` 后缀恒保形（border-box 也不省略——shape-outside-interpolation
/// .html 期望钉面，与 [`clip_path_to_css`] WithBox 臂 default 省略语义分叉）。
fn shape_outside_basic_shape_to_css(c: &ClipPathValue, font_size_px: f64) -> String {
    match c {
        // css-shapes-1 <url> image: computed serialization uses quoted url().
        ClipPathValue::Url(s) => {
            let t = s.trim();
            let raw = if t.len() >= 2
                && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
            {
                &t[1..t.len() - 1]
            } else {
                t
            };
            format!("url(\"{}\")", raw.replace('\\', "\\\\").replace('"', "\\\""))
        }
        ClipPathValue::Rect(_) | ClipPathValue::Xywh(_) => match crate::animation::clip_interp::rect_xywh_to_inset(c) {
            Some(i) => clip_path_to_css(&i, font_size_px),
            None => clip_path_to_css(c, font_size_px),
        },
        ClipPathValue::WithBox {
            shape: Some(s),
            geometry,
        } => format!(
            "{} {}",
            shape_outside_basic_shape_to_css(s, font_size_px),
            geometry_box_keyword(geometry)
        ),
        other => clip_path_to_css(other, font_size_px),
    }
}

/// CSS clip: `auto` | `rect(top, right, bottom, left)` with `<length>|auto` parts.
fn clip_rect_to_css(v: &zero_css_parser::values::ClipRectValue, font_size_px: f64) -> String {
    use zero_css_parser::values::{ClipRectValue, LengthValue};
    match v {
        ClipRectValue::Auto => "auto".to_string(),
        ClipRectValue::Rect(t, r, b, l) => {
            let one = |lv: &LengthValue| match lv {
                LengthValue::Auto => "auto".to_string(),
                other => length_to_css(other, font_size_px),
            };
            format!("rect({}, {}, {}, {})", one(t), one(r), one(b), one(l))
        }
    }
}

/// shape-outside 计算值串化（css-shapes-1 §shape-outside）：`<basic-shape>`
/// 走 shape-outside 语义串化（rect/xywh 折算 + 盒后缀恒保形，见
/// [`shape_outside_basic_shape_to_css`]）；裸 `<shape-box>` 即关键字原文；
/// none → `none`。
pub(crate) fn shape_outside_to_css(v: &ShapeOutsideComputedValue, font_size_px: f64) -> String {
    match v {
        ShapeOutsideComputedValue::None => "none".to_string(),
        ShapeOutsideComputedValue::Shape(c) => shape_outside_basic_shape_to_css(c, font_size_px),
        ShapeOutsideComputedValue::Box(k) => k.as_css_str().to_string(),
    }
}

/// shape-margin 计算值串化（css-shapes-1 §shape-margin-property）：通用
/// [`length_to_css`]（Calc 静态项按字号求值、% 保形）+ 非负钳（spec「clamped
/// to be non-negative」；apply 站已钳字面负值，此处钳 Calc 求值负结果与
/// 兜底形——语料 computed 页 `calc(10px - 0.5em)` → `0px`）。
pub(crate) fn shape_margin_to_css(v: &LengthValue, font_size_px: f64) -> String {
    match v {
        LengthValue::Calc(_) => {
            let s = length_to_css(v, font_size_px);
            // Calc 静态求值出纯 px 串时负值钳 0px；含 % 项串保留（% 项 used
            // 值依赖 layout，负号钳制语义挂账，语料未及）。
            if s.strip_suffix("px")
                .and_then(|num| num.parse::<f64>().ok())
                .filter(|n| n.is_finite())
                .filter(|n| *n < 0.0)
                .is_some()
            {
                return "0px".to_string();
            }
            s
        }
        other => length_to_css(other, font_size_px),
    }
}

/// 序列化 clip-path 半径（circle/ellipse）。具体长度经 [`length_to_css`]；关键字原样。
fn clip_path_radius_to_css(r: &ClipPathRadius, font_size_px: f64) -> String {
    match r {
        ClipPathRadius::Length(lv) => length_to_css(lv, font_size_px),
        ClipPathRadius::ClosestSide => "closest-side".to_string(),
        ClipPathRadius::FarthestSide => "farthest-side".to_string(),
        ClipPathRadius::ClosestCorner => "closest-corner".to_string(),
        ClipPathRadius::FarthestCorner => "farthest-corner".to_string(),
    }
}

/// inset() `round` 组 computed 串化（css-shapes-1 computed 串形 × css-backgrounds-3
/// §border-radius 简写最小化——与 [`box_4_to_css`] 同折叠式：全等→1、对角
/// 等值→2、左右等值→3、否则 4；v 组与 h 组序列化等值时省略（css-backgrounds-3
/// §border-radius computed 简写折叠——`round 10px / 10px` computed 为
/// `round 10px`；WPT shape-outside-inset-002/003 `lhs == rhs` 臂期望无 slash 形，
/// battery 窗 REGRESSED 定谳）。语料钉面：shape-outside-inset-003 简写保形
/// （`round 5px 10px` → `round 5px 10px`）、shape-outside-shape-001 4 值非可缩形
/// 全展开。
fn border_radius_computed_to_css(r: &BorderRadiusValue, font_size_px: f64) -> String {
    let group = |vals: &[LengthValue; 4]| -> String {
        let s: Vec<String> = vals.iter().map(|v| length_to_css(v, font_size_px)).collect();
        if s[0] == s[1] && s[1] == s[2] && s[2] == s[3] {
            s[0].clone()
        } else if s[0] == s[2] && s[1] == s[3] {
            format!("{} {}", s[0], s[1])
        } else if s[1] == s[3] {
            format!("{} {} {}", s[0], s[1], s[2])
        } else {
            s.join(" ")
        }
    };
    let mut out = group(&r.h);
    if let Some(v) = &r.v {
        let v_str = group(v);
        if v_str != out {
            out.push_str(" / ");
            out.push_str(&v_str);
        }
    }
    out
}

/// 把 4 个 box 维度（top right bottom left，如 inset 内缩 / margin）序列化为 CSS box 简写：
/// 全等→1 值；top==bottom && left==right→2 值；left==right→3 值；否则 4 值（同 margin 语法）。
/// 比较按序列化后的字符串（等价 LengthValue 必序列化等价）。
fn box_4_to_css(
    top: &LengthValue,
    right: &LengthValue,
    bottom: &LengthValue,
    left: &LengthValue,
    font_size_px: f64,
) -> String {
    let t = length_to_css(top, font_size_px);
    let r = length_to_css(right, font_size_px);
    let b = length_to_css(bottom, font_size_px);
    let l = length_to_css(left, font_size_px);
    if t == r && r == b && b == l {
        t
    } else if t == b && r == l {
        format!("{t} {r}")
    } else if r == l {
        format!("{t} {r} {b}")
    } else {
        format!("{t} {r} {b} {l}")
    }
}

/// `flex` 简写序列化：`"<grow> <shrink> <basis>"`（CSS Flexbox §7.1，恒 3 段）。
/// 对齐 Chromium getComputedStyle（`flex: 2 1 50px`→`"2 1 50px"` / `flex: 1`→`"1 1 0%"` /
/// default→`"0 1 auto"`）。basis 经 [`flex_basis_str`]（Auto/content/length/percentage）。
fn flex_shorthand_to_css(basis: &FlexBasisValue, font_size_px: f64, grow: f64, shrink: f64) -> String {
    format!(
        "{} {} {}",
        format_num(grow, ""),
        format_num(shrink, ""),
        flex_basis_str(basis, font_size_px)
    )
}

/// 单边 border 简写（border-top/right/bottom/left）：`"<width> <style> <color>"`。
/// width 经 [`border_width_to_css`]（border-style:none/hidden→used "0px"，对齐 Chromium）；
/// color 经 currentcolor 解析。Chromium oracle：`border-top: 3px dashed blue`→`"3px dashed rgb(0,0,255)"`。
fn border_side_shorthand(
    width: &LengthValue,
    style_val: &BorderStyleValue,
    color: &ColorValue,
    element_color: &ColorValue,
    font_size_px: f64,
) -> String {
    format!(
        "{} {} {}",
        border_width_to_css(width, style_val, font_size_px),
        border_style_str(style_val),
        color_to_css(&crate::resolve_color_current(color, element_color)),
    )
}

/// `border` 全边简写：仅当 4 边的 width/style/color 序列化串全等时返该串，否则 `""`
/// （CSSOM：longhand 不一致时简写不可序列化；Chromium oracle：border-top:1px + border-bottom:2px
/// → `border=""`，border:3px dashed blue → `"3px dashed rgb(0,0,255)"`）。
fn border_shorthand(style: &ComputedStyle, element_color: &ColorValue, font_size_px: f64) -> String {
    let top = border_side_shorthand(
        &style.border_top_width,
        &style.border_top_style,
        &style.border_top_color,
        element_color,
        font_size_px,
    );
    let right = border_side_shorthand(
        &style.border_right_width,
        &style.border_right_style,
        &style.border_right_color,
        element_color,
        font_size_px,
    );
    let bottom = border_side_shorthand(
        &style.border_bottom_width,
        &style.border_bottom_style,
        &style.border_bottom_color,
        element_color,
        font_size_px,
    );
    let left = border_side_shorthand(
        &style.border_left_width,
        &style.border_left_style,
        &style.border_left_color,
        element_color,
        font_size_px,
    );
    if top == right && right == bottom && bottom == left {
        top
    } else {
        String::new()
    }
}

/// transition/animation 列表族通用序列化：空列表→`default`（各 CSS 初值），否则逗号分隔。
/// 对齐 Chromium getComputedStyle（`transition-property: margin, padding` → `margin, padding`）。
fn string_list_to_css(list: &[String], default: &str) -> String {
    if list.is_empty() {
        default.to_string()
    } else {
        list.join(", ")
    }
}

/// 时间列表（transition/animation duration·delay，f64 秒）：空→`default`（`0s`），
/// 否则逗号分隔 `Ns`（整数无小数点 `2s` / 小数去尾零 `0.3s`，经 [`format_num`]）。
/// computed 期 censor（css-values-4 §10.6/§10.12，calc-infinity-nan-computed
/// 驱动）：NaN 两族均钳 0（`animation-duration: calc(NaN * 1s)` → `0s`，
/// format_num 对 NaN 直通 "NaN" 输出不钳）；`non_negative` 槽（duration 族
/// `[0s,∞)`）负值钳 0。±∞ 保留（format_num i64 饱和覆盖 ≥1e6 断言面）。
fn time_list_to_css(list: &[f64], default: &str, non_negative: bool) -> String {
    if list.is_empty() {
        default.to_string()
    } else {
        list.iter()
            .map(|t| {
                let t = if t.is_nan() || (non_negative && *t < 0.0) {
                    0.0
                } else {
                    *t
                };
                format_num(t, "s")
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// animation-iteration-count 列表（`Vec<Option<f64>>`）：空→`1`（CSS 初值）；
/// None→`infinite`，Some(n)→无后缀数（整数 `2` / 小数 `2.5`）。
fn iter_count_list_to_css(list: &[Option<f64>]) -> String {
    if list.is_empty() {
        "1".to_string()
    } else {
        list.iter()
            .map(|c| match c {
                None => "infinite".to_string(),
                Some(n) => format_num(*n, ""),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// transition/animation 枚举列表（direction/fill-mode/play-state）通用序列化：
/// 空→`default`（CSS 初值），否则逐元素经 `f` 映射关键字后逗号分隔。
fn enum_list_to_css<T>(list: &[T], default: &str, f: impl Fn(&T) -> String) -> String {
    if list.is_empty() {
        default.to_string()
    } else {
        list.iter().map(f).collect::<Vec<_>>().join(", ")
    }
}

/// `background` 简写：CSS Backgrounds 3。CSSOM 序列化恒为完整规范形（**无省略**）：
/// `"<color> <image> <repeat> <attachment> <position> / <size> <origin> <clip>"`。
/// Chromium 150 oracle：默认→`"rgba(0, 0, 0, 0) none repeat scroll 0% 0% / auto padding-box border-box"`；
/// origin/clip 即使相等也恒双显（`content-box content-box`）。复用各 longhand 序列化重组。
/// **已知限制**：ZW 对 attachment/clip/origin 存单值（非多层 Vec），故**多层** background 无法
/// 正确 round-trip（单层正确；多层 longhand 亦单值，diverge 一致）。
fn background_shorthand_to_css(style: &ComputedStyle, element_color: &ColorValue, font_size_px: f64) -> String {
    let color = color_to_css(&crate::resolve_color_current(&style.background_color, element_color));
    let image = image_layer_list_to_css(&style.background_image, element_color, font_size_px);
    // Vec 族 longhand 空 Vec 时返 ''，用 CSS 初值兜底（default_impl 实际已填充，防御极端路径）。
    let repeat = {
        let s = background_repeat_to_css(&style.background_repeat);
        if s.is_empty() { "repeat".to_string() } else { s }
    };
    let attachment = background_attachment_to_css(&style.background_attachment);
    let position = {
        let s = background_position_to_css(&style.background_position, 16.0);
        if s.is_empty() { "0% 0%".to_string() } else { s }
    };
    let size = {
        let s = background_size_to_css(&style.background_size);
        if s.is_empty() { "auto".to_string() } else { s }
    };
    let origin = background_origin_to_css(&style.background_origin);
    let clip = background_clip_list_to_css(&style.background_clip);
    format!("{color} {image} {repeat} {attachment} {position} / {size} {origin} {clip}")
}

/// `transition` 简写：`<single-transition>#`（CSS Transitions）。CSSOM 序列化（Chromium 150 oracle）：
/// 每条目 = property / duration / timing-function / delay / behavior，各 longhand 省初值
/// （delay 非初值时 duration 位强制输出 `0s`——两位 `<time>` 消歧，否则单 `1s`
/// 会重解析为 duration）；property=all 仅在其余 longhand 全初值时显（避免空串）。
/// `transition:margin 2s ease-in 1s`→`"margin 2s ease-in 1s"`；
/// 默认（空列表）→`"all"`；`transition:none`→`"none"`。5 longhand 列表等长（`expand_transition`
/// 保证），逐索引 zip 后逗号连接；behavior 非初值（`allow-discrete`）按文法序尾附。
/// <https://drafts.csswg.org/css-transitions-2/#transition shorthand>
fn transition_shorthand_to_css(style: &ComputedStyle) -> String {
    // 五 longhand 列表可不等长（如仅设 transition-delay——computed 列表相互独立），
    // 按最长列表逐索引 zip，缺位取各 longhand 初值（css-transitions-1 §2 longhand
    // 定义 + §serializing-shorthand-values）。
    let n = style
        .transition_property
        .len()
        .max(style.transition_duration.len())
        .max(style.transition_timing_function.len())
        .max(style.transition_delay.len())
        .max(style.transition_behavior.len());
    if n == 0 {
        return "all".to_string();
    }
    (0..n)
        .map(|i| {
            let prop = style.transition_property.get(i).map(String::as_str).unwrap_or("all");
            let dur = format_num(style.transition_duration.get(i).copied().unwrap_or(0.0), "s");
            let tf = style
                .transition_timing_function
                .get(i)
                .map(timing_function_to_css)
                .unwrap_or_else(|| "ease".to_string());
            let delay = format_num(style.transition_delay.get(i).copied().unwrap_or(0.0), "s");
            let behavior = style.transition_behavior.get(i).map(String::as_str).unwrap_or("normal");
            let all_rest_initial = dur == "0s" && tf == "ease" && delay == "0s" && behavior == "normal";
            let mut parts = Vec::new();
            if prop != "all" || all_rest_initial {
                parts.push(prop.to_string());
            }
            // delay 非初值时 duration 位强制（0s）：<time> 位序消歧
            // <https://drafts.csswg.org/css-transitions-1/#serializing-shorthand-values>
            if dur != "0s" || delay != "0s" {
                parts.push(dur);
            }
            if tf != "ease" {
                parts.push(tf);
            }
            if delay != "0s" {
                parts.push(delay);
            }
            if behavior != "normal" {
                parts.push(behavior.to_string());
            }
            parts.join(" ")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `animation` 简写：`<single-animation>#`（CSS Animations）。CSSOM 序列化（Chromium 150 oracle）：
/// 每条目顺序 duration / timing-function / delay / iteration-count / direction / fill-mode /
/// play-state / name，各 longhand 省初值（0s/ease/0s/1/normal/none/running/none）；全初值→`"none"`。
/// `animation:bounce 2s linear infinite alternate`→`"2s linear infinite alternate bounce"`。
/// 8 longhand 列表等长（`expand_animation` 保证），逐索引 zip 后逗号连接。
/// **已知 diverge**：`animation: bounce 0s`（显式 0s duration）Chromium 返 `"0s bounce"`，但 ZW
/// computed duration=0s 与 `animation: bounce`（省略 duration）不可区分→均返 `"bounce"`（罕见病理输入，
/// 同 R2754/R2755 谱「computed 不追踪 specified-ness」，记录不阻塞）。
fn animation_shorthand_to_css(style: &ComputedStyle) -> String {
    // css-animations-2：animation 简写不包含/不能表示非初值 animation-timeline
    // 与 animation-range-{start,end}；任一非初值时简写序列化为空串。
    let range_initial =
        |segs: &[String]| segs.is_empty() || (segs.len() == 1 && segs[0].trim().eq_ignore_ascii_case("normal"));
    if !style.animation_timeline.trim().eq_ignore_ascii_case("auto")
        || !range_initial(&style.animation_range_start)
        || !range_initial(&style.animation_range_end)
    {
        return String::new();
    }
    let n = style.animation_name.len();
    if n == 0 {
        return "none".to_string();
    }
    (0..n)
        .map(|i| {
            let name = style.animation_name[i].as_str();
            let dur = format_num(style.animation_duration.get(i).copied().unwrap_or(0.0), "s");
            let tf = style
                .animation_timing_function
                .get(i)
                .map(timing_function_to_css)
                .unwrap_or_else(|| "ease".to_string());
            let delay = format_num(style.animation_delay.get(i).copied().unwrap_or(0.0), "s");
            let iter = match style.animation_iteration_count.get(i) {
                None => "1".to_string(),
                Some(None) => "infinite".to_string(),
                Some(Some(v)) => format_num(*v, ""),
            };
            let dir = style
                .animation_direction
                .get(i)
                .map(animation_direction_str)
                .unwrap_or_else(|| "normal".to_string());
            let fill = style
                .animation_fill_mode
                .get(i)
                .map(animation_fill_mode_str)
                .unwrap_or_else(|| "none".to_string());
            let play = style
                .animation_play_state
                .get(i)
                .map(animation_play_state_str)
                .unwrap_or_else(|| "running".to_string());
            let mut parts = Vec::new();
            if dur != "0s" || delay != "0s" {
                parts.push(dur);
            }
            if tf != "ease" {
                parts.push(tf);
            }
            if delay != "0s" {
                parts.push(delay);
            }
            if iter != "1" {
                parts.push(iter);
            }
            if dir != "normal" {
                parts.push(dir);
            }
            if fill != "none" {
                parts.push(fill);
            }
            if play != "running" {
                parts.push(play);
            }
            if name != "none" {
                parts.push(name.to_string());
            }
            if parts.is_empty() {
                "none".to_string()
            } else {
                parts.join(" ")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// animation-direction：CSS Animations 方向（normal/reverse/alternate/alternate-reverse）。
fn animation_direction_str(d: &AnimationDirectionValue) -> String {
    match d {
        AnimationDirectionValue::Normal => "normal",
        AnimationDirectionValue::Reverse => "reverse",
        AnimationDirectionValue::Alternate => "alternate",
        AnimationDirectionValue::AlternateReverse => "alternate-reverse",
    }
    .to_string()
}

/// animation-fill-mode：CSS Animations 填充模式（none/forwards/backwards/both）。
fn animation_fill_mode_str(m: &AnimationFillModeValue) -> String {
    match m {
        AnimationFillModeValue::None => "none",
        AnimationFillModeValue::Forwards => "forwards",
        AnimationFillModeValue::Backwards => "backwards",
        AnimationFillModeValue::Both => "both",
    }
    .to_string()
}

/// animation-composition：CSS Animations 合成操作（replace/add/accumulate，
/// css-animations-2）。
fn animation_composition_str(m: &AnimationCompositionValue) -> String {
    match m {
        AnimationCompositionValue::Replace => "replace",
        AnimationCompositionValue::Add => "add",
        AnimationCompositionValue::Accumulate => "accumulate",
    }
    .to_string()
}

/// animation-play-state：CSS Animations 播放状态（running/paused）。
fn animation_play_state_str(s: &AnimationPlayStateValue) -> String {
    match s {
        AnimationPlayStateValue::Running => "running",
        AnimationPlayStateValue::Paused => "paused",
    }
    .to_string()
}

/// transition/animation-timing-function：CSS Easing 单个缓动函数序列化。
///
/// 关键字（ease/linear/ease-in/out/in-out）+ step-start/end 对齐 Chromium（保 keyword 不展开为
/// cubic-bezier）；`cubic-bezier(a,b,c,d)` 4 数逗号分隔。`steps(n, pos)` 按 CSS Easing 1 §4：
/// 默认位置 End 省略（`steps(n)`）、Start→`start`/End→`end`（legacy canonical）、Both→`jump-both`、
/// None→`jump-none`。**待 Chromium A/B 核实**（Web 核实本轮被网络阻断，steps 位置 canonical 化为
/// spec-aligned 最佳推断；若 Chromium 显式含 `end` 或用 `jump-*` 别名，后续轮按 oracle 修正）。
fn timing_function_to_css(tf: &TimingFunctionValue) -> String {
    match tf {
        TimingFunctionValue::Ease => "ease".to_string(),
        TimingFunctionValue::Linear => "linear".to_string(),
        TimingFunctionValue::EaseIn => "ease-in".to_string(),
        TimingFunctionValue::EaseOut => "ease-out".to_string(),
        TimingFunctionValue::EaseInOut => "ease-in-out".to_string(),
        TimingFunctionValue::StepStart => "step-start".to_string(),
        TimingFunctionValue::StepEnd => "step-end".to_string(),
        TimingFunctionValue::CubicBezier(a, b, c, d) => format!(
            "cubic-bezier({}, {}, {}, {})",
            format_num(*a, ""),
            format_num(*b, ""),
            format_num(*c, ""),
            format_num(*d, "")
        ),
        TimingFunctionValue::Steps(n, pos) => match pos {
            None | Some(StepPosition::End) => format!("steps({n})"),
            Some(StepPosition::Start) => format!("steps({n}, start)"),
            Some(StepPosition::Both) => format!("steps({n}, jump-both)"),
            Some(StepPosition::None) => format!("steps({n}, jump-none)"),
        },
        TimingFunctionValue::LinearEasing(stops) => {
            let parts: Vec<String> = stops
                .iter()
                .map(|(inp, out)| format!("{} {}%", format_num(*out, ""), format_num(*inp * 100.0, "")))
                .collect();
            format!("linear({})", parts.join(", "))
        }
    }
}

/// scroll-padding-top/right/bottom/left：CSS Scroll Snap padding（`ScrollPadding`）。
/// Auto→`auto`（初值）；Length(v)→`Npx`（f32→f64 经 [`format_num`]）。
fn scroll_padding_to_css(p: &ScrollPadding) -> String {
    match p {
        ScrollPadding::Auto => "auto".to_string(),
        ScrollPadding::Length(v) => format_num(*v as f64, "px"),
    }
}

/// background-image / mask-image：CSS 图层列表（`Vec<BackgroundImageComputedValue>`）。
/// 空列表→`none`（初值）；None/Url 逐层序列化（`url("u")`，同 [`list_style_image_to_css`]），
/// linear/radial/conic-gradient 层各经对应 helper 序列化。多层逗号分隔。
fn image_layer_list_to_css(
    layers: &[BackgroundImageComputedValue],
    element_color: &ColorValue,
    font_size_px: f64,
) -> String {
    use zero_css_parser::values::GradientValue;
    if layers.is_empty() {
        return "none".to_string();
    }
    layers
        .iter()
        .map(|l| match l {
            BackgroundImageComputedValue::None => "none".to_string(),
            // light-dark() 支内 none 的 computed 展开（css-color-5
            // #valdef-light-dark-none）：透明图像序列化，区别于顶层 none。
            BackgroundImageComputedValue::TransparentImage => "image(rgba(0, 0, 0, 0))".to_string(),
            BackgroundImageComputedValue::Url(u) => format!("url(\"{u}\")"),
            // css-values-5 §request-url-modifiers：计算值保留已知修饰符
            //（字母序 canonical、未知丢弃、url 串恒引号形）——computed 页
            // test_computed_value 读回等值断言。
            BackgroundImageComputedValue::UrlWithModifiers(u, mods) => {
                format!("url(\"{u}\"{})", zero_css_parser::canonical_url_modifier_list(mods))
            }
            BackgroundImageComputedValue::Gradient(GradientValue::Linear(g)) => {
                linear_gradient_to_css(g, element_color, font_size_px)
            }
            BackgroundImageComputedValue::Gradient(GradientValue::Radial(g)) => {
                radial_gradient_to_css(g, element_color, font_size_px)
            }
            BackgroundImageComputedValue::Gradient(GradientValue::Conic(g)) => {
                conic_gradient_to_css(g, element_color, font_size_px)
            }
            // R5021：filter() 图像函数——`filter(<image>, <filter-list>?)`；列表空省略
            // 第二参（filter-effects-1 #funcdef-filter 语法）。
            BackgroundImageComputedValue::Filtered { image, filters } => {
                let inner = image_layer_list_to_css(std::slice::from_ref(image), element_color, font_size_px);
                if filters.is_empty() {
                    format!("filter({inner})")
                } else {
                    let list = filters
                        .iter()
                        .map(|f| filter_function_to_css(f, element_color))
                        .collect::<Vec<_>>()
                        .join(" ");
                    format!("filter({inner}, {list})")
                }
            }
            // g45：image-set()——分辨率全归一 dppx（css-images-4 #image-set-unused
            // computed oracle：`1x`→`1dppx`、`48dpi`→`0.5dppx`、`2400dpcm`→
            // `63.5dppx`）、url 引号化、type() 重引号置后。
            BackgroundImageComputedValue::ImageSet(is) => image_set_to_css(is, element_color, font_size_px),
            // cross-fade()（css-images-4 §cross-fade-function）：双实参逐层串化
            //（computed 域——branch 展开后 Url/TransparentImage/Gradient/ImageSet
            // 皆可达），百分比原文保形（无像素混合计算面；`-webkit-` 别名 parse
            // 期已剥除，computed 恒落标准形）。
            BackgroundImageComputedValue::CrossFade { first, second, pct } => format!(
                "cross-fade({}, {}, {})",
                image_layer_list_to_css(std::slice::from_ref(first), element_color, font_size_px),
                image_layer_list_to_css(std::slice::from_ref(second), element_color, font_size_px),
                pct
            ),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// image-set() computed 串化（css-images-4 §image-set-nota）：选项图像（url
/// 引号化/渐变 computed 串化）+ 分辨率归一 dppx（明文 x/dppx 恒等、dpi ÷96、
/// dpcm ×2.54/96——css-values-4 §6.4 仓库既定约定；缺省补 `1dppx`；calc 字面
/// 树折叠值同基发射，非折叠形 FIXME: 保原文——语料未驱动静态不可折叠 calc 的
/// computed 面）+ type() 重引号置后。
fn image_set_to_css(
    is: &zero_css_parser::values::ImageSetValue,
    element_color: &ColorValue,
    font_size_px: f64,
) -> String {
    let mut out = String::from("image-set(");
    for (idx, opt) in is.options.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        out.push_str(&image_set_option_to_css(opt, element_color, font_size_px));
    }
    out.push(')');
    out
}

/// image-set() 单选项 computed 串化。
fn image_set_option_to_css(
    opt: &zero_css_parser::values::ImageSetOptionValue,
    element_color: &ColorValue,
    font_size_px: f64,
) -> String {
    use zero_css_parser::values::{BackgroundImageValue, GradientValue, ImageSetResolution};
    let mut out = match &*opt.image {
        BackgroundImageValue::Url(u) => format!("url(\"{u}\")"),
        // css-values-5：image-set 槽带修饰符 url 同 canonical 口径（未知丢弃）
        BackgroundImageValue::UrlWithModifiers(u, mods) => {
            format!("url(\"{u}\"{})", zero_css_parser::canonical_url_modifier_list(mods))
        }
        BackgroundImageValue::Gradient(GradientValue::Linear(g)) => {
            linear_gradient_to_css(g, element_color, font_size_px)
        }
        BackgroundImageValue::Gradient(GradientValue::Radial(g)) => {
            radial_gradient_to_css(g, element_color, font_size_px)
        }
        BackgroundImageValue::Gradient(GradientValue::Conic(g)) => {
            conic_gradient_to_css(g, element_color, font_size_px)
        }
        // cross-fade() 选项图像（css-images-4 §cross-fade-function；branch 展开后
        // 声明域 Url/Gradient/ImageSet/CrossFade 可达）——实参递归声明域串化。
        BackgroundImageValue::CrossFade { first, second, pct } => format!(
            "cross-fade({}, {}, {})",
            background_image_decl_image_to_css(first, element_color, font_size_px),
            background_image_decl_image_to_css(second, element_color, font_size_px),
            pct
        ),
        // 选项图像文法 parse 期已限 url/字符串/渐变，防御臂保穷尽。
        _ => "none".to_string(),
    };
    let dppx = match &opt.resolution {
        None => 1.0,
        Some(ImageSetResolution::Plain { dppx, .. }) => *dppx,
        Some(ImageSetResolution::Calc { text, folded_dppx, .. }) => match folded_dppx {
            Some(n) => *n,
            None => {
                // 静态不可折叠 calc：computed 期原文保形（FIXME: 容器上下文
                // 求值归 computed-value 期刀）。
                out.push(' ');
                out.push_str(text);
                if let Some(mime) = &opt.mime {
                    out.push_str(" type(\"");
                    out.push_str(mime);
                    out.push_str("\")");
                }
                return out;
            }
        },
    };
    // 负分辨率计算值钳 0（css-values-4 §6.4：`<resolution>` 无负值——WPT
    // image-set-computed oracle `calc(-1 * 1x)` → `0dppx`；字面负值 parse 期
    // 已拒，此处仅收 calc 折叠负值）。
    let dppx = dppx.max(0.0);
    out.push(' ');
    out.push_str(&zero_css_parser::values::format_resolution_dppx(dppx));
    if let Some(mime) = &opt.mime {
        out.push_str(" type(\"");
        out.push_str(mime);
        out.push_str("\")");
    }
    out
}

/// background-image 声明 AST 域图像函数串化（image-set 选项图像 / cross-fade
/// 实参内层消费——这两处 computed 形直通声明 AST）：url 引号化/渐变 computed
/// 形/嵌套 image-set 与 cross-fade 递归。
fn background_image_decl_image_to_css(
    v: &zero_css_parser::values::BackgroundImageValue,
    element_color: &ColorValue,
    font_size_px: f64,
) -> String {
    use zero_css_parser::values::{BackgroundImageValue, GradientValue};
    match v {
        BackgroundImageValue::Url(u) => format!("url(\"{u}\")"),
        BackgroundImageValue::UrlWithModifiers(u, mods) => {
            format!("url(\"{u}\"{})", zero_css_parser::canonical_url_modifier_list(mods))
        }
        BackgroundImageValue::Gradient(GradientValue::Linear(g)) => {
            linear_gradient_to_css(g, element_color, font_size_px)
        }
        BackgroundImageValue::Gradient(GradientValue::Radial(g)) => {
            radial_gradient_to_css(g, element_color, font_size_px)
        }
        BackgroundImageValue::Gradient(GradientValue::Conic(g)) => {
            conic_gradient_to_css(g, element_color, font_size_px)
        }
        BackgroundImageValue::ImageSet(is) => image_set_to_css(is, element_color, font_size_px),
        BackgroundImageValue::CrossFade { first, second, pct } => format!(
            "cross-fade({}, {}, {})",
            background_image_decl_image_to_css(first, element_color, font_size_px),
            background_image_decl_image_to_css(second, element_color, font_size_px),
            pct
        ),
        // light-dark 支选支展开后不可达；支内 None 保留声明域 None
        //（expand_image_branches_decl FIXME——语料未驱动）。
        _ => "none".to_string(),
    }
}

/// linear-gradient / repeating-linear-gradient：CSS Images 线性渐变 computed 序列化
/// （css-images-4
/// [§serializing-gradients](https://drafts.csswg.org/css-images-4/#serializing-gradients)
/// ，对齐 Chromium）。g42 起解析期带 as-written 配置（`specified`）的渐变走
/// [`gradient_specified_prefix`] 骨架：配置头 canonical 原序（`to right bottom`
/// 角词序保真）+ canonical `in <method>`（冗省/别名/hue 缺省）+ computed 色标；
/// 程序化构造（specified None）回退模型枚举路径。
fn linear_gradient_to_css(
    g: &zero_css_parser::values::LinearGradient,
    element_color: &ColorValue,
    font_size_px: f64,
) -> String {
    let prefix = if g.repeating {
        "repeating-linear-gradient"
    } else {
        "linear-gradient"
    };
    if let Some(parts) = &g.specified {
        // computed 头部 as-written：角词序保真（WPT oracle `to right bottom` 不重排
        // 为 `to bottom right`）、角度文本保真；linear 头部文法无长度分量，无单位解析。
        return gradient_specified_to_css(
            prefix,
            parts.head.as_deref(),
            parts.method.as_deref(),
            &g.stops,
            element_color,
            font_size_px,
        );
    }
    let mut parts: Vec<String> = Vec::new();
    match g.direction {
        GradientDirection::ToBottom => {} // 初值，省略
        GradientDirection::ToTop => parts.push("to top".to_string()),
        GradientDirection::ToLeft => parts.push("to left".to_string()),
        GradientDirection::ToRight => parts.push("to right".to_string()),
        GradientDirection::ToTopLeft => parts.push("to top left".to_string()),
        GradientDirection::ToTopRight => parts.push("to top right".to_string()),
        GradientDirection::ToBottomLeft => parts.push("to bottom left".to_string()),
        GradientDirection::ToBottomRight => parts.push("to bottom right".to_string()),
        GradientDirection::Angle(a) => parts.push(format!("{}deg", format_num(a, ""))),
    }
    if g.interpolation.space != ColorInterpolationSpace::Srgb {
        parts.push(color_interpolation_to_css(&g.interpolation));
    }
    for s in &g.stops {
        parts.push(color_stop_to_css(s, element_color, font_size_px));
    }
    format!("{}({})", prefix, parts.join(", "))
}

/// radial-gradient / repeating-radial-gradient：CSS Images 径向渐变 computed 序列化。
/// g42 起解析期带 as-written 配置（`specified`）的渐变走 [`gradient_specified_to_css`]
/// 骨架（配置头经 [`radial_computed_head`]：size 单位归一、at 位置模型化）；程序化
/// 构造回退下述模型枚举路径。
/// 规则锚定 WPT `background-image-computed`/`gradient-position-computed` oracle：
/// - 默认 `<ellipse> <farthest-corner> at center` 全省略 → `radial-gradient(stops)`
/// - `circle`（默认 size）保留；非默认 size 关键字（closest-side 等）保留；`circle <kw>` 双保留
/// - 显式半径 `Length(r)` → `r`（circle 关键字省略）；ellipse 双长度 ZeroWeb 仅存单 length（解析限制）
/// - 非默认 position → `at <X> <Y>`（center/top/bottom/left/right 解析期已归一为 50%/0%/100%）
fn radial_gradient_to_css(g: &RadialGradient, element_color: &ColorValue, font_size_px: f64) -> String {
    let prefix = if g.repeating {
        "repeating-radial-gradient"
    } else {
        "radial-gradient"
    };
    if let Some(parts) = &g.specified {
        return gradient_specified_to_css(
            prefix,
            parts
                .head
                .as_deref()
                .map(|h| radial_computed_head(h, &g.position_x, &g.position_y, font_size_px))
                .as_deref(),
            parts.method.as_deref(),
            &g.stops,
            element_color,
            font_size_px,
        );
    }
    // config 组件：shape/size + position 空格连接（同 oracle「circle at 25% 40%」）。
    let mut config_inner: Vec<String> = Vec::new();
    match (&g.shape, &g.size) {
        (RadialShape::Ellipse, RadialSize::FarthestCorner) => {} // 默认，省略
        (RadialShape::Circle, RadialSize::FarthestCorner) => config_inner.push("circle".to_string()),
        (_, RadialSize::ClosestSide) => config_inner.push(radial_size_str(&g.size, &g.shape)),
        (_, RadialSize::FarthestSide) => config_inner.push(radial_size_str(&g.size, &g.shape)),
        (_, RadialSize::ClosestCorner) => config_inner.push(radial_size_str(&g.size, &g.shape)),
        (_, RadialSize::Length(l)) => config_inner.push(length_to_css(l, font_size_px)),
    }
    if !is_center(&g.position_x, &g.position_y) {
        config_inner.push(format!(
            "at {} {}",
            length_to_css(&g.position_x, font_size_px),
            length_to_css(&g.position_y, font_size_px)
        ));
    }
    let mut parts: Vec<String> = Vec::new();
    let config = config_inner.join(" ");
    if !config.is_empty() {
        parts.push(config);
    }
    if g.interpolation.space != ColorInterpolationSpace::Srgb {
        parts.push(color_interpolation_to_css(&g.interpolation));
    }
    for s in &g.stops {
        parts.push(color_stop_to_css(s, element_color, font_size_px));
    }
    format!("{}({})", prefix, parts.join(", "))
}

/// radial size 关键字 + 形状组合：`circle farthest-side` / `farthest-side`（ellipse 默认形状省略）。
fn radial_size_str(size: &RadialSize, shape: &RadialShape) -> String {
    let kw = match size {
        RadialSize::ClosestSide => "closest-side",
        RadialSize::FarthestSide => "farthest-side",
        RadialSize::ClosestCorner => "closest-corner",
        _ => "",
    };
    match shape {
        RadialShape::Circle => format!("circle {kw}"),
        RadialShape::Ellipse => kw.to_string(),
    }
}

/// conic-gradient / repeating-conic-gradient：CSS Images 锥向渐变 computed 序列化。
/// g42 起解析期带 as-written 配置（`specified`）的渐变走 [`gradient_specified_to_css`]
/// 骨架（配置头经 [`conic_computed_head`]）；程序化构造回退下述模型枚举路径
///（spec-aligned，无 WPT conic computed oracle，待 Chromium A/B 核实）。
/// `<prefix>([from <angle>]? [at <pos>]?, stops)`：默认 from 0deg + at center 全省略；
/// 非默认 from→`from <deg>deg`、position→`at <X> <Y>`。
fn conic_gradient_to_css(g: &ConicGradient, element_color: &ColorValue, font_size_px: f64) -> String {
    let prefix = if g.repeating {
        "repeating-conic-gradient"
    } else {
        "conic-gradient"
    };
    if let Some(parts) = &g.specified {
        return gradient_specified_to_css(
            prefix,
            parts
                .head
                .as_deref()
                .map(|h| conic_computed_head(h, g.from_angle, &g.position_x, &g.position_y, font_size_px))
                .as_deref(),
            parts.method.as_deref(),
            &g.stops,
            element_color,
            font_size_px,
        );
    }
    let mut config_inner: Vec<String> = Vec::new();
    if g.from_angle != 0.0 {
        config_inner.push(format!("from {}deg", format_num(g.from_angle, "")));
    }
    if !is_center(&g.position_x, &g.position_y) {
        config_inner.push(format!(
            "at {} {}",
            length_to_css(&g.position_x, font_size_px),
            length_to_css(&g.position_y, font_size_px)
        ));
    }
    let mut parts: Vec<String> = Vec::new();
    let config = config_inner.join(" ");
    if !config.is_empty() {
        parts.push(config);
    }
    if g.interpolation.space != ColorInterpolationSpace::Srgb {
        parts.push(color_interpolation_to_css(&g.interpolation));
    }
    for s in &g.stops {
        parts.push(color_stop_to_css(s, element_color, font_size_px));
    }
    format!("{}({})", prefix, parts.join(", "))
}

/// position 是否为默认 center（50% 50%）。解析期 center→`Percentage(50.0)`。
fn is_center(x: &LengthValue, y: &LengthValue) -> bool {
    matches!(x, LengthValue::Percentage(v) if *v == 50.0) && matches!(y, LengthValue::Percentage(v) if *v == 50.0)
}

/// 渐变色标：`<color>[ <position>]`（color 经 currentcolor 解析为 rgb/rgba；pos 经 length_to_css）。
/// g42：`color()` 预定义空间站直接 canonical 串化（css-color-4 §9.1 computed 值
/// 不坍缩 legacy rgb；分量是数字字面量与 currentColor 无关，无需解析上下文）。
fn color_stop_to_css(s: &GradientColorStop, element_color: &ColorValue, font_size_px: f64) -> String {
    let color = match &s.color {
        ColorValue::ColorFunction(f) => color_function_to_css(f),
        _ => color_to_css(&crate::resolve_color_current(&s.color, element_color)),
    };
    match &s.position {
        None => color,
        Some(pos) => format!("{} {}", color, length_to_css(pos, font_size_px)),
    }
}

/// `color()` canonical 串化（css-color-4 §9.1）：`color(<space> <c0> <c1> <c2>)`，
/// alpha∈[0,1) 附 ` / <a>`；分量/alpha 按最短十进制（Chromium computed 口径：
/// 1→`1`、0.5→`0.5`，同 [`format_num`]）。FIXME: `none` 分量保真 defer
///（parse 期 none→0，css-color none-components 语料归 color 刀）。
fn color_function_to_css(f: &ColorFunctionSpec) -> String {
    let mut s = format!(
        "color({} {} {} {})",
        f.space,
        format_num(f.comps[0], ""),
        format_num(f.comps[1], ""),
        format_num(f.comps[2], "")
    );
    if f.alpha < 1.0 {
        s.push_str(&format!(" / {}", format_num(f.alpha, "")));
    }
    s
}

/// 渐变 computed 序列化公共骨架（css-images-4 §serializing-gradients）：canonical
/// 配置头（调用方按渐变型别经 computed 头 helper 求得，非 as-written 盲拷）+
/// canonical `in <method>`（冗省判定 [`gradient_method_redundant_default`]）+
/// computed 色标段（legacy 色→rgb()、`color()` 站保真）。`<配置>[ <method>][, <stop>, ...]`。
fn gradient_specified_to_css(
    prefix: &str,
    head: Option<&str>,
    method: Option<&str>,
    stops: &[GradientColorStop],
    element_color: &ColorValue,
    font_size_px: f64,
) -> String {
    let mut out = String::from(prefix);
    out.push('(');
    let mut emitted = false;
    // 空头（size/位置段全缺省省略后 radial_computed_head 返 ""）按无头处理，
    // 防方法附着/分隔符吃进前导空格。
    if let Some(h) = head.filter(|h| !h.is_empty()) {
        out.push_str(h);
        emitted = true;
    }
    if let Some(m) = method
        && !gradient_method_redundant_default(m, stops)
    {
        if emitted {
            out.push(' ');
        }
        out.push_str(m);
        emitted = true;
    }
    let body = stops
        .iter()
        .map(|s| color_stop_to_css(s, element_color, font_size_px))
        .collect::<Vec<_>>()
        .join(", ");
    if emitted && !body.is_empty() {
        out.push_str(", ");
    }
    out.push_str(&body);
    out.push(')');
    out
}

/// computed 通道方法冗省（css-images-4
/// [#gradient-color-interpolation](https://drafts.csswg.org/css-images-4/#gradient-color-interpolation)
/// ，与 declared 通道 serialize_gradient::method_is_redundant_default 同则）：
/// 显式色相法恒非缺省；空间 ==（站含 predefined `color()` → oklab，否则 srgb）
/// 时整子句省略。driving oracle：`50px in oklab` + `color(srgb…)` 站 → 省略。
fn gradient_method_redundant_default(method: &str, stops: &[GradientColorStop]) -> bool {
    let mut words = method.split_whitespace();
    if words.next() != Some("in") {
        return false;
    }
    let Some(space) = words.next() else {
        return false;
    };
    if words.next().is_some() {
        return false; // 显式 hue 法恒非缺省
    }
    let default = if stops.iter().any(|s| matches!(s.color, ColorValue::ColorFunction(_))) {
        "oklab"
    } else {
        "srgb"
    };
    space == default
}

/// radial computed 配置头（css-images-4 §serializing-gradients computed 通道；
/// WPT gradient-interpolation-method-computed specifiers oracle）：`ellipse` 双
/// 长度形 parse 期已剥离；size 段 token 级解析（长度 → [`length_to_css`] 单位归一
/// `40em`→`640px`、`50%` 保留，关键字 passthrough）+ `at` 位置段模型化
/// （`at right center`→`at 100% 50%`、4-token 缘偏移对关键字剥离 →
/// `at left 10px top 50em`→`at 10px 800px`）。缺省 center 位置省略（R2751
/// 口径：显式 `at center` computed 同样缺省省略）。
fn radial_computed_head(head: &str, pos_x: &LengthValue, pos_y: &LengthValue, font_size_px: f64) -> String {
    let (size_text, at_text) = if let Some(rest) = head.strip_prefix("at ") {
        ("", Some(rest))
    } else if let Some((s, p)) = head.split_once(" at ") {
        (s, Some(p))
    } else {
        (head, None)
    };
    let mut parts: Vec<String> = Vec::new();
    let size = size_text
        .split_whitespace()
        .map(|t| match parse_length(t) {
            Some(lv) => length_to_css(&lv, font_size_px),
            None => t.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ");
    if !size.is_empty() {
        parts.push(size);
    }
    if at_text.is_some() && !is_center(pos_x, pos_y) {
        parts.push(format!(
            "at {} {}",
            length_to_css(pos_x, font_size_px),
            length_to_css(pos_y, font_size_px)
        ));
    }
    parts.join(" ")
}

/// conic computed 配置头：`from <angle>` 段按模型角度（`0.5turn` 等归一 deg；
/// 缺省 0deg 省略，R2751 口径）+ `at` 位置段同 [`radial_computed_head`]（head
/// 无对应段或位置为缺省 center 时不发射）。
fn conic_computed_head(
    head: &str,
    from_angle: f64,
    pos_x: &LengthValue,
    pos_y: &LengthValue,
    font_size_px: f64,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if head.starts_with("from ") && from_angle != 0.0 {
        parts.push(format!("from {}deg", format_num(from_angle, "")));
    }
    if (head.starts_with("at ") || head.contains(" at ")) && !is_center(pos_x, pos_y) {
        parts.push(format!(
            "at {} {}",
            length_to_css(pos_x, font_size_px),
            length_to_css(pos_y, font_size_px)
        ));
    }
    parts.join(" ")
}

/// 渐变颜色插值（CSS Color 4 `in <colorspace> [<hue-method>]`）。极坐标
///（Lch/Oklch/Hsl/Hwb，css-color-4 §12.2）且 hue 非默认 Shorter 时附 hue-method；
/// 否则仅 `in <space>`。hsl/hwb/xyz-d50/xyz-d65 为 g42 模型身份（渲染仍回退
/// Srgb，R2288），computed 序列化按 canonical 词形发射。
fn color_interpolation_to_css(ci: &ColorInterpolation) -> String {
    let space = match ci.space {
        ColorInterpolationSpace::Srgb => "srgb",
        ColorInterpolationSpace::SrgbLinear => "srgb-linear",
        ColorInterpolationSpace::Lab => "lab",
        ColorInterpolationSpace::Oklab => "oklab",
        ColorInterpolationSpace::Lch => "lch",
        ColorInterpolationSpace::Oklch => "oklch",
        ColorInterpolationSpace::Hsl => "hsl",
        ColorInterpolationSpace::Hwb => "hwb",
        ColorInterpolationSpace::XyzD50 => "xyz-d50",
        ColorInterpolationSpace::XyzD65 => "xyz-d65",
    };
    let polar = matches!(
        ci.space,
        ColorInterpolationSpace::Lch
            | ColorInterpolationSpace::Oklch
            | ColorInterpolationSpace::Hsl
            | ColorInterpolationSpace::Hwb
    );
    if polar && ci.hue != ColorHueMethod::Shorter {
        let hue = match ci.hue {
            ColorHueMethod::Shorter => "shorter hue",
            ColorHueMethod::Longer => "longer hue",
            ColorHueMethod::Increasing => "increasing hue",
            ColorHueMethod::Decreasing => "decreasing hue",
        };
        format!("in {space} {hue}")
    } else {
        format!("in {space}")
    }
}

/// mask-mode：CSS Masking 遮罩模式（alpha/luminance/match-source，初值 match-source）。
fn mask_mode_str(m: &MaskModeComputedValue) -> String {
    match m {
        MaskModeComputedValue::Alpha => "alpha",
        MaskModeComputedValue::Luminance => "luminance",
        MaskModeComputedValue::MatchSource => "match-source",
    }
    .to_string()
}

/// counter-increment / counter-reset：CSS Lists 计数器操作（`Vec<CounterActionValue>`）。
/// 空列表→`none`；否则空格分隔 `name integer` 列表（对齐 Chromium；`value=None` 取 `default`
/// —— increment 默认 1 / reset 默认 0）。多计数器空格连接（非逗号，同 CSS Lists §4.1）。
/// `reversed` 位序列化 `reversed(name) integer` 形（css-lists-3 §counter-reset）。
fn counter_action_to_css(actions: &[CounterActionValue], default: i64) -> String {
    if actions.is_empty() {
        return "none".to_string();
    }
    actions
        .iter()
        .map(|a| {
            if a.reversed {
                format!("reversed({}) {}", a.name, a.value.unwrap_or(default))
            } else {
                format!("{} {}", a.name, a.value.unwrap_or(default))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// content-visibility：CSS Containment 2 可见性（Visible/Hidden/Auto，初值 visible）。
fn content_visibility_str(v: &ContentVisibilityValue) -> String {
    match v {
        ContentVisibilityValue::Visible => "visible",
        ContentVisibilityValue::Hidden => "hidden",
        ContentVisibilityValue::Auto => "auto",
    }
    .to_string()
}

/// 把 `Option<LengthValue>`（contain-intrinsic-width/height 等）序列化：None→`none`（初值），
/// Some→经 [`length_to_css`] 解析为 px（含残余相对单位兜底）。
fn opt_length_to_css(lv: &Option<LengthValue>, font_size_px: f64) -> String {
    match lv {
        None => "none".to_string(),
        Some(l) => length_to_css(l, font_size_px),
    }
}

/// contain-intrinsic 单轴 computed 序列化：auto 旗标回显 `auto <len>` 前缀
///（css-sizing-4 §8，computed 值保留 auto 关键字）；None→"none"。
fn cis_axis_to_css(lv: &Option<LengthValue>, auto: bool, font_size_px: f64) -> String {
    let body = opt_length_to_css(lv, font_size_px);
    if auto { format!("auto {body}") } else { body }
}

/// 把 `Option<String>`（grid-template-* / grid-auto-* 等存原始 specified 串的字段）序列化为 CSS：
/// `Some(s)`→原样返回；`None`→`default`（grid-template-*/areas 初值 `none`，grid-auto-* 初值 `auto`）。
/// **已知限制**：存的是 specified 原文，`repeat()` 不展开（Chromium getComputedStyle 展开）—— pre-existing
/// 解析层限制（apply.rs 直接 `value.to_string()`），非 repeat 的固定/fr/minmax 轨道与 Chromium 一致。
fn opt_css_string(s: &Option<String>, default: &str) -> String {
    s.clone().unwrap_or_else(|| default.to_string())
}

/// `grid-template` 简写：rows/columns/areas 三 longhand（`Option<String>` 存原始 specified 串）重组。
/// Chromium 150 oracle 锚定：
/// - 全 none → `"none"`；
/// - areas==none → `"<rows> / <cols>"`（rows/cols 各自可为 `none`，如仅设列时 `none / 1fr 1fr`）；
/// - areas!=none → 把引号区域串逐行交错进行尺寸：`"<area0> <size0> <area1> <size1> ... / <cols>"`，
///   且仅当 area 数 == 行尺寸数可重组（Chromium 对不等数同样返 `""` 空串不可序列化）。
///
/// fit-tolerance / flow-tolerance computed 串化（刀 GRID-LANES-REGISTER，
/// fit/flow-tolerance-computed 页钉面）：normal/infinite 恒等；calc 形经
/// [`calc_computed_to_css`] 静态求值（em/ex 按 font 解 px）——纯静态结果钳
/// [0,∞)（'calc(-0.5em + 10px)' @40px → '-10px' → '0px'；'calc(0.5em +
/// 10px)' → '30px'），含 % 项的 canonical 保留符号形按写入原文回放
///（'calc(20% + 10px)' 恒等——canonical 串化可能重排项序，钉面按写入形）；
/// plain 形走 [`length_to_css`]（'10px'/'20%' 恒等，相对单位解 px）。
fn grid_lanes_tolerance_to_css(value: &Option<String>, font_size_px: f64) -> String {
    let Some(v) = value.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return "normal".to_string();
    };
    if v.eq_ignore_ascii_case("normal") || v.eq_ignore_ascii_case("infinite") {
        return v.to_ascii_lowercase();
    }
    // calc 形（parse_length 不吃 calc，独立 parse_calc 臂——style-system
    // parse_grid_lanes_tolerance 同型判别，存储面恒合法，fail-soft 保形）。
    if let Some(expr) = parse_calc(v) {
        let Some(s) = calc_computed_to_css(&expr, font_size_px, None) else {
            return v.to_string();
        };
        if s.contains('%') {
            return v.to_string();
        }
        if let Some(n) = s.strip_suffix("px").and_then(|x| x.parse::<f64>().ok())
            && n < 0.0
        {
            return "0px".to_string();
        }
        return s;
    }
    match parse_length(v) {
        Some(lv) => length_to_css(&lv, font_size_px),
        None => v.to_string(),
    }
}

// grid-lanes 简写 gCS 重组（serialization 页 gCS.gridLanes 通道）：四
// longhand 字段重组，全缺省兜底 'column'（computed 无缺席语义）；
// computed 通道 direction 先行 canonical fill-first（specified 保序在
// reconstruct 核心，gCS.direction-computed 页钉同源）。
fn grid_lanes_shorthand_to_css(style: &ComputedStyle) -> String {
    #[cfg(feature = "v8")]
    {
        crate::dom_bindings::grid_lanes_cssom::reconstruct_grid_lanes_shorthand(
            style.grid_template_areas.as_deref(),
            style.grid_template_rows.as_deref(),
            style.grid_template_columns.as_deref(),
            style
                .grid_lanes_direction
                .as_deref()
                .and_then(zero_style_system::property::canonical_grid_lanes_direction)
                .as_deref(),
        )
        .unwrap_or_else(|| "column".to_string())
    }
    // FIXME: quickjs 通道 grid-lanes gCS 重组未镜像 dom_bindings（DC-7
    // 双引擎对等挂账），暂回落初值 'column'（reconstruct unwrap_or_else
    // 兜底同形；js_dom_bridge decl_supported grid-lanes 臂同款）。
    #[cfg(not(feature = "v8"))]
    {
        let _ = style;
        "column".to_string()
    }
}

fn grid_template_shorthand_to_css(style: &ComputedStyle) -> String {
    let rows = style.grid_template_rows.as_deref();
    let cols = style.grid_template_columns.as_deref();
    let areas = style.grid_template_areas.as_deref();
    if rows.is_none() && cols.is_none() && areas.is_none() {
        return "none".to_string();
    }
    let rows_str = rows.unwrap_or("none");
    let cols_str = cols.unwrap_or("none");
    let rows_part = match areas {
        None => rows_str.to_string(),
        Some(a) => match interleave_grid_template_areas(a, rows_str) {
            Some(s) => s,
            // area 数 != 行尺寸数：Chromium 同样不可序列化，返空串（同未实现 fallback）。
            None => return String::new(),
        },
    };
    format!("{rows_part} / {cols_str}")
}

/// 把 grid-template-areas（`"a a" "b b"`，引号串空格连接）拆为带引号的 area 串列表。
fn split_grid_area_strings(areas: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quote = false;
    for ch in areas.chars() {
        if ch == '"' {
            in_quote = !in_quote;
            current.push(ch);
            if !in_quote {
                tokens.push(std::mem::take(&mut current));
            }
        } else if in_quote {
            current.push(ch);
        }
    }
    tokens
}

/// 交错 grid-template-areas 与 grid-template-rows：area 数 == 行尺寸数时返
/// `"<area0> <size0> <area1> <size1> ..."`，否则 `None`（不可重组）。
fn interleave_grid_template_areas(areas: &str, rows: &str) -> Option<String> {
    let area_tokens = split_grid_area_strings(areas);
    let sizes: Vec<&str> = rows.split_whitespace().collect();
    if area_tokens.is_empty() || area_tokens.len() != sizes.len() {
        return None;
    }
    let mut parts: Vec<String> = Vec::with_capacity(area_tokens.len() * 2);
    for (a, s) in area_tokens.iter().zip(sizes.iter()) {
        parts.push(a.clone());
        parts.push((*s).to_string());
    }
    Some(parts.join(" "))
}

/// box-shadow：CSS Box Shadow 计算值序列化。空列表→`none`；否则每个阴影按 Chromium/WPT
/// 格式 `<color> <ox>px <oy>px <blur>px <spread>px [inset]`（color 在前经 currentcolor 解析，
/// 4 长度全含即使为 0，inset 在末），多阴影逗号分隔。格式锚定 WPT box-shadow-interpolation/
/// composition 的 `expect` 串（如 `rgb(100,100,100) 10px 20px 30px 40px inset`）。
fn box_shadow_to_css(shadows: &[BoxShadowComputedValue], element_color: &ColorValue) -> String {
    if shadows.is_empty() {
        return "none".to_string();
    }
    shadows
        .iter()
        .map(|s| {
            // 刀 k38388 slice-1b：color() 函数形 gCS 序列化保真（css-color-4 §9.1
            // computed 值不坍缩 legacy rgb，color 属性臂同口径）——CT 登记端点
            // 串保 color( 形，插值臂 OKLab 分流可达；非 ColorFunction 仍经
            // currentcolor 解析（既有 rgb/命名形序列化零扰动）。
            // <https://drafts.csswg.org/css-color-4/#serializing-color-protocol>
            let color = match &s.color {
                ColorValue::ColorFunction(f) => color_function_to_css(f),
                _ => color_to_css(&crate::resolve_color_current(&s.color, element_color)),
            };
            let inset = if s.inset { " inset" } else { "" };
            format!(
                "{color} {} {} {} {}{inset}",
                format_num(s.offset_x as f64, "px"),
                format_num(s.offset_y as f64, "px"),
                format_num(s.blur_radius as f64, "px"),
                format_num(s.spread_radius as f64, "px"),
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// text-shadow：CSS Text Shadow 计算值序列化。空列表→`none`；否则每个阴影按 Chromium/WPT
/// 格式 `<color> <ox>px <oy>px <blur>px`（color 在前经 currentcolor 解析，3 长度全含即使为 0，
/// 无 spread/inset——text-shadow spec 无此二者），多阴影逗号分隔。格式与 box-shadow 对齐。
fn text_shadow_to_css(shadows: &[TextShadowComputedValue], element_color: &ColorValue) -> String {
    if shadows.is_empty() {
        return "none".to_string();
    }
    shadows
        .iter()
        .map(|s| {
            let color = color_to_css(&crate::resolve_color_current(&s.color, element_color));
            format!(
                "{color} {} {} {}",
                format_num(s.offset_x as f64, "px"),
                format_num(s.offset_y as f64, "px"),
                format_num(s.blur_radius as f64, "px"),
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// content：按 CSS Generated Content 计算值序列化（::before/::after 生成内容）。
///
/// `Normal`/`None`→关键字；`String`→CSS 双引号串（[`css_string_to_css`]）；`Attr`→`attr(name)`；
/// `Counter`/`Counters`→计数器函数；`Url`→`url(...)`；`List`→多 component value 空格连接。
fn content_to_css(c: &ContentComputedValue, element_color: &ColorValue, font_size_px: f64) -> String {
    use ContentComputedValue as C;
    use zero_css_parser::values::GradientValue;
    match c {
        C::Normal => "normal".to_string(),
        C::None => "none".to_string(),
        C::String(s) => css_string_to_css(s),
        C::Attr(name) => format!("attr({name})"),
        C::Counter { name, style } => counter_fn_to_css(name, style.as_deref()),
        C::Counters { name, separator, style } => counters_fn_to_css(name, separator, style.as_deref()),
        // cssom-1 §serializing url：computed url 引号形（`url("…")`——对齐
        // Chromium；light-dark-image 语料 content 支 computed 锚）。
        C::Url(u) => format!("url(\"{u}\")"),
        // light-dark() 支内 none 的 computed 展开（css-color-5 #valdef-light-dark-none）。
        C::TransparentImage => "image(rgba(0, 0, 0, 0))".to_string(),
        // R4045：渐变 content 序列化——复用 background-image 既有 linear/radial/conic 序列化
        //（CSS Images 口径，对齐 Chromium）。
        C::Gradient(GradientValue::Linear(g)) => linear_gradient_to_css(g, element_color, font_size_px),
        C::Gradient(GradientValue::Radial(g)) => radial_gradient_to_css(g, element_color, font_size_px),
        C::Gradient(GradientValue::Conic(g)) => conic_gradient_to_css(g, element_color, font_size_px),
        // g46：image-set computed 串化复用 background-image 同一实现点（分辨率
        // 归一 dppx、url 引号化、渐变 computed 形——css-content-3 `<image>` 域）。
        C::ImageSet(is) => image_set_to_css(is, element_color, font_size_px),
        C::List(items) => items.iter().map(content_list_item_to_css).collect::<Vec<_>>().join(" "),
        // R5022：filter() 图像函数——`filter(<image>, <filter-list>?)`；列表空省略第二参。
        C::Filtered { image, filters } => {
            let inner = content_to_css(image, element_color, font_size_px);
            if filters.is_empty() {
                format!("filter({inner})")
            } else {
                let list = filters
                    .iter()
                    .map(|f| filter_function_to_css(f, element_color))
                    .collect::<Vec<_>>()
                    .join(" ");
                format!("filter({inner}, {list})")
            }
        }
    }
}

/// 序列化 content 多 component value 序列的单项 [`ContentListItem`]（Str/Counter/Counters
/// 及 R5237 的 url/attr/引号关键字项）。
fn content_list_item_to_css(item: &ContentListItem) -> String {
    use ContentListItem as I;
    match item {
        I::Str(s) => css_string_to_css(s),
        I::Counter { name, style } => counter_fn_to_css(name, style.as_deref()),
        I::Counters { name, separator, style } => counters_fn_to_css(name, separator, style.as_deref()),
        I::Url(url) => format!("url({url})"),
        I::Attr(name) => format!("attr({name})"),
        // CSS2 §12.4 引号关键字按原样序列化。
        I::OpenQuote => "open-quote".to_string(),
        I::CloseQuote => "close-quote".to_string(),
        I::NoOpenQuote => "no-open-quote".to_string(),
        I::NoCloseQuote => "no-close-quote".to_string(),
    }
}

/// `counter(name[, style])` 函数序列化。
fn counter_fn_to_css(name: &str, style: Option<&str>) -> String {
    match style {
        Some(s) => format!("counter({name}, {s})"),
        None => format!("counter({name})"),
    }
}

/// `counters(name, "sep"[, style])` 函数序列化（separator 经 CSS 引号串化）。
fn counters_fn_to_css(name: &str, separator: &str, style: Option<&str>) -> String {
    let sep = css_string_to_css(separator);
    match style {
        Some(s) => format!("counters({name}, {sep}, {s})"),
        None => format!("counters({name}, {sep})"),
    }
}

/// 把字符串字面量序列化为 CSS 双引号串：转义 `\` / `"` / 换行（CSS escape `\A `）。
fn css_string_to_css(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\A "),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// background-position：CSS Backgrounds `<bg-position>#` 多层序列化（逗号分隔层）。
///
/// 关键字解析为百分比（center 50% / left 0% / right 100% / top 0% / bottom 100%），对齐 Chromium
/// getComputedStyle（WPT background-computed.html）；单关键字/单长度按轴展开（缺省轴 = center 50%）。
fn background_position_to_css(layers: &[BackgroundPositionComputedValue], font_size_px: f64) -> String {
    if layers.is_empty() {
        return String::new();
    }
    layers
        .iter()
        .map(|l| bg_position_layer_to_css(l, font_size_px))
        .collect::<Vec<_>>()
        .join(", ")
}

/// 序列化单层 `<bg-position>`。单值按轴展开（缺省轴 center 50%）；TwoValue 两轴；EdgeOffset 边缘+偏移。
fn bg_position_layer_to_css(p: &BackgroundPositionComputedValue, font_size_px: f64) -> String {
    use BackgroundPositionComputedValue as P;
    match p {
        // 单关键字：按轴展开（水平关键字→垂直 center 50%；垂直关键字→水平 center 50%）。
        P::Center => "50% 50%".to_string(),
        P::Left => "0% 50%".to_string(),
        P::Right => "100% 50%".to_string(),
        P::Top => "50% 0%".to_string(),
        P::Bottom => "50% 100%".to_string(),
        // 单长度/百分比：水平 = 值，垂直缺省 center 50%。
        P::Length(f) => format!("{} 50%", format_num(*f as f64, "px")),
        P::Percent(f) => format!("{} 50%", format_num(*f as f64, "%")),
        // % calc：canonical 串化（css-values-4 §10.11——% 项保留、零 px 项丢弃；
        // 刀 A1d：query 通道 canonicalize 往返靠此臂出混合形，''回退仅余
        // 不可 canonical 化树）。
        P::Calc(expr) => calc_computed_to_css(expr, font_size_px, None).unwrap_or_default(),
        P::TwoValue(h, v) => format!(
            "{} {}",
            bg_position_axis_to_css(h, font_size_px),
            bg_position_axis_to_css(v, font_size_px)
        ),
        // 单缘偏移对（单轴形）：折算同 axis 口径 + 缺省轴补 center（g47）。
        P::EdgeOffset(edge, offset) => {
            let axis = bg_position_axis_to_css(&P::EdgeOffset(*edge, offset.clone()), font_size_px);
            if matches!(
                edge,
                BackgroundEdge::Left | BackgroundEdge::Right | BackgroundEdge::XStart | BackgroundEdge::XEnd
            ) {
                format!("{} 50%", axis)
            } else {
                format!("50% {}", axis)
            }
        }
    }
}

/// 序列化 `<bg-position>` 单轴值（关键字→% / Length→px / Percent→% / 缘偏移对折算）。
/// TwoValue 不应出现于轴位（防御空串）。
fn bg_position_axis_to_css(v: &BackgroundPositionComputedValue, font_size_px: f64) -> String {
    use BackgroundPositionComputedValue as P;
    match v {
        P::Center => "50%".to_string(),
        P::Left => "0%".to_string(),
        P::Right => "100%".to_string(),
        P::Top => "0%".to_string(),
        P::Bottom => "100%".to_string(),
        P::Length(f) => format_num(*f as f64, "px"),
        P::Percent(f) => format_num(*f as f64, "%"),
        // 刀 A1d：% calc canonical 串化（同 layer 臂口径——query 通道
        // canonicalize 往返出混合形依赖此臂）。
        P::Calc(expr) => calc_computed_to_css(expr, font_size_px, None).unwrap_or_default(),
        // g47（object-position-computed / background-position-computed 语料双向钉，
        // 两面共用同一 computed 折算模型）：缘偏移对折算——left/top 缘 = 偏移本身
        //（`left 5%`→`5%`）；right/bottom 缘按 100−x 折算，百分比数值化
        //（`right 30%`→`70%`、`bottom right 19%`→`81%`），px 长度保 calc 形，
        // 负偏移翻转为加法形（`right -18px`→`calc(100% + 18px)`，css-backgrounds
        // background-position-computed `top 17px right -18px` 案钉）。
        // Length 在 apply 期已 resolve 为 Px，此处必为 px。
        P::EdgeOffset(side, offset) => match side {
            BackgroundEdge::Left
            | BackgroundEdge::Top
            // g47：逻辑缘防御臂（apply 期已物化为物理缘，正常不达）
            | BackgroundEdge::XStart
            | BackgroundEdge::YStart => bg_position_axis_to_css(offset, font_size_px),
            BackgroundEdge::Right
            | BackgroundEdge::Bottom
            | BackgroundEdge::XEnd
            | BackgroundEdge::YEnd => match offset.as_ref() {
                P::Percent(p) => format_num((100.0 - *p) as f64, "%"),
                P::Length(px) if *px < 0.0 => {
                    format!("calc(100% + {})", format_num(-*px as f64, "px"))
                }
                P::Length(px) => format!("calc(100% - {})", format_num(*px as f64, "px")),
                // FIXME: calc 偏移的缘折算（calc(100% - <calc>) 嵌套）无语料钉，暂空
                _ => String::new(),
            },
        },
        // 防御：轴位不应嵌套 TwoValue。
        P::TwoValue(..) => String::new(),
    }
}

/// background-size：CSS Backgrounds `<bg-size>#` 多层序列化（逗号分隔）。
/// Auto/Cover/Contain→关键字；Length→px；Percent→%。
/// R2878：background-size 两值语法单维分量序列化（auto / <length>px / <percent>%）。
fn bg_size_component_to_css(c: &BgSizeComponentComputed) -> String {
    match c {
        BgSizeComponentComputed::Auto => "auto".to_string(),
        BgSizeComponentComputed::Length(f) => format_num(*f as f64, "px"),
        BgSizeComponentComputed::Percent(f) => format_num(*f as f64, "%"),
        // R3753：% calc 无容器尺寸不可解析（非 % calc 已 resolve）→ ''（同 position Calc）。
        BgSizeComponentComputed::Calc(_) => String::new(),
    }
}

fn background_size_to_css(layers: &[BackgroundSizeComputedValue]) -> String {
    if layers.is_empty() {
        return String::new();
    }
    layers
        .iter()
        .map(|s| match s {
            BackgroundSizeComputedValue::Auto => "auto".to_string(),
            BackgroundSizeComputedValue::Cover => "cover".to_string(),
            BackgroundSizeComputedValue::Contain => "contain".to_string(),
            BackgroundSizeComputedValue::Length(f) => format_num(*f as f64, "px"),
            BackgroundSizeComputedValue::Percent(f) => format_num(*f as f64, "%"),
            // R3753：% calc 无容器尺寸不可解析（非 % calc 已 resolve）→ ''。
            BackgroundSizeComputedValue::Calc(_) => String::new(),
            // R2878：两值语法序列化（`<w> <h>`，auto/length/percent/math 每维）。
            BackgroundSizeComputedValue::TwoValue(cw, ch) => {
                format!("{} {}", bg_size_component_to_css(cw), bg_size_component_to_css(ch))
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// background-repeat：CSS Backgrounds `<repeat-style>#` 多层序列化（逗号分隔）。
fn background_repeat_to_css(layers: &[BackgroundRepeatComputedValue]) -> String {
    if layers.is_empty() {
        return String::new();
    }
    layers
        .iter()
        .map(|r| -> String {
            // R3926：two-keyword 形式按 x y 序列化。
            let kw = |v: &BackgroundRepeatComputedValue| match v {
                BackgroundRepeatComputedValue::Repeat => "repeat",
                BackgroundRepeatComputedValue::RepeatX => "repeat-x",
                BackgroundRepeatComputedValue::RepeatY => "repeat-y",
                BackgroundRepeatComputedValue::NoRepeat => "no-repeat",
                BackgroundRepeatComputedValue::Space => "space",
                BackgroundRepeatComputedValue::Round => "round",
                BackgroundRepeatComputedValue::TwoValue(_, _) => "repeat",
            };
            match r {
                BackgroundRepeatComputedValue::Repeat => "repeat".to_string(),
                BackgroundRepeatComputedValue::RepeatX => "repeat-x".to_string(),
                BackgroundRepeatComputedValue::RepeatY => "repeat-y".to_string(),
                BackgroundRepeatComputedValue::NoRepeat => "no-repeat".to_string(),
                BackgroundRepeatComputedValue::Space => "space".to_string(),
                BackgroundRepeatComputedValue::Round => "round".to_string(),
                BackgroundRepeatComputedValue::TwoValue(x, y) => format!("{} {}", kw(x), kw(y)),
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// background-attachment：CSS Backgrounds `<attachment>#` 序列化。
/// Scroll/Fixed/Local → scroll/fixed/local；R4350 多图层 Vec 逗号连接。
fn background_attachment_to_css(a: &[BackgroundAttachmentComputedValue]) -> String {
    a.iter()
        .map(|v| match v {
            BackgroundAttachmentComputedValue::Scroll => "scroll",
            BackgroundAttachmentComputedValue::Fixed => "fixed",
            BackgroundAttachmentComputedValue::Local => "local",
        })
        .collect::<Vec<&str>>()
        .join(", ")
}

/// background-clip：CSS Backgrounds `<visual-box>` 单值序列化。
/// border-box/padding-box/content-box/text。ZeroWeb 存单值（非多层 Vec）。
fn background_clip_to_css(c: &BackgroundClipComputedValue) -> String {
    match c {
        BackgroundClipComputedValue::BorderBox => "border-box",
        BackgroundClipComputedValue::PaddingBox => "padding-box",
        BackgroundClipComputedValue::ContentBox => "content-box",
        BackgroundClipComputedValue::Text => "text",
        BackgroundClipComputedValue::BorderArea => "border-area",
    }
    .to_string()
}

/// R4528：逐层 clip 序列化（逗号列表；单层 = 单值，序列化不变）。
fn background_clip_list_to_css(clips: &[BackgroundClipComputedValue]) -> String {
    clips.iter().map(background_clip_to_css).collect::<Vec<_>>().join(", ")
}

/// background-origin：CSS Backgrounds `<geometry-box>` 单值序列化。
/// padding-box/border-box/content-box。ZeroWeb 存单值（非多层 Vec）。
fn background_origin_to_css(o: &BackgroundOriginComputedValue) -> String {
    match o {
        BackgroundOriginComputedValue::PaddingBox => "padding-box",
        BackgroundOriginComputedValue::BorderBox => "border-box",
        BackgroundOriginComputedValue::ContentBox => "content-box",
    }
    .to_string()
}

/// mask-clip 层列表串化（css-masking-1 §5.4）：`<geometry-box> | no-clip`
/// 逗号 join；空列表 → ''。
fn mask_clip_to_css(layers: &[MaskClipComputedValue]) -> String {
    if layers.is_empty() {
        return String::new();
    }
    layers
        .iter()
        .map(|l| match l {
            MaskClipComputedValue::Box(b) => mask_geometry_box_to_css(b).to_string(),
            MaskClipComputedValue::NoClip => "no-clip".to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// mask-origin 层列表串化（css-masking-1 §5.5）。
fn mask_origin_to_css(layers: &[MaskGeometryBoxComputedValue]) -> String {
    if layers.is_empty() {
        return String::new();
    }
    layers
        .iter()
        .map(|b| mask_geometry_box_to_css(b).to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// masking 侧 `<geometry-box>` 串化（含 SVG 几何盒三形——CSS Shapes 版无）。
fn mask_geometry_box_to_css(v: &MaskGeometryBoxComputedValue) -> &'static str {
    match v {
        MaskGeometryBoxComputedValue::BorderBox => "border-box",
        MaskGeometryBoxComputedValue::PaddingBox => "padding-box",
        MaskGeometryBoxComputedValue::ContentBox => "content-box",
        MaskGeometryBoxComputedValue::MarginBox => "margin-box",
        MaskGeometryBoxComputedValue::FillBox => "fill-box",
        MaskGeometryBoxComputedValue::StrokeBox => "stroke-box",
        MaskGeometryBoxComputedValue::ViewBox => "view-box",
    }
}

/// mask-composite 层列表串化（css-masking-1 §5.6 `<compositing-operator>`）。
fn mask_composite_to_css(layers: &[MaskCompositeComputedValue]) -> String {
    if layers.is_empty() {
        return String::new();
    }
    layers
        .iter()
        .map(|v| match v {
            MaskCompositeComputedValue::Add => "add",
            MaskCompositeComputedValue::Subtract => "subtract",
            MaskCompositeComputedValue::Intersect => "intersect",
            MaskCompositeComputedValue::Exclude => "exclude",
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// align-content：CSS Box Alignment `<content-distribution>` 单值序列化。
/// Chromium getComputedStyle 初值 = normal（CSS Align 3）。ZeroWeb computed 默认 Normal。
fn align_content_to_css(a: &AlignContentValue) -> String {
    match a {
        AlignContentValue::Auto => "auto",
        AlignContentValue::Normal => "normal",
        AlignContentValue::Start => "start",
        AlignContentValue::End => "end",
        // 刀 k366（css-align-3 §3.3 计算值：flex-start→flow-start、flex-end→flow-end
        // ——WPT css-align 计算值语料钉面；布局语义域不变，仅串化形）。
        AlignContentValue::FlexStart => "flow-start",
        AlignContentValue::FlexEnd => "flow-end",
        AlignContentValue::Center => "center",
        AlignContentValue::Stretch => "stretch",
        AlignContentValue::Baseline => "baseline",
        // 刀 k366：last baseline 保形（css-align-3 §4.1，as specified）。
        AlignContentValue::LastBaseline => "last baseline",
        AlignContentValue::SpaceBetween => "space-between",
        AlignContentValue::SpaceAround => "space-around",
        AlignContentValue::SpaceEvenly => "space-evenly",
        // R5401（css-align-3 §overflow-values）：computed value = as specified
        //（safe flex-start/flex-end 保留位置语义，见 apply_advanced R5401 注）。
        AlignContentValue::SafeStart => "safe start",
        AlignContentValue::SafeEnd => "safe end",
        AlignContentValue::SafeFlexStart => "safe flow-start",
        AlignContentValue::SafeFlexEnd => "safe flow-end",
        AlignContentValue::SafeCenter => "safe center",
        // R5583：unsafe 修饰 computed value = as specified。
        AlignContentValue::UnsafeCenter => "unsafe center",
        AlignContentValue::UnsafeEnd => "unsafe end",
        // 刀 k366：unsafe flow 形（as specified，k366 新变体）。
        AlignContentValue::UnsafeFlexStart => "unsafe flow-start",
        AlignContentValue::UnsafeFlexEnd => "unsafe flow-end",
    }
    .to_string()
}

/// justify-items：CSS Box Alignment 单值序列化。初值 = normal（CSS Align 3）。
fn justify_items_to_css(j: &JustifyItemsValue) -> String {
    match j {
        JustifyItemsValue::Auto => "auto",
        JustifyItemsValue::Normal => "normal",
        JustifyItemsValue::Start => "start",
        JustifyItemsValue::End => "end",
        JustifyItemsValue::Center => "center",
        JustifyItemsValue::Stretch => "stretch",
        JustifyItemsValue::Baseline => "baseline",
        JustifyItemsValue::Left => "left",
        JustifyItemsValue::Right => "right",
        // 刀 k366：全词汇（css-align-3 §5.2.2 computed value = as specified；
        // flex-*→flow-* 规范化同 alignment_str；legacy 组保形——computed 页
        // `legacy left` 钉面；`legacy` 单独→`normal` 钉面）。
        JustifyItemsValue::SelfStart => "self-start",
        JustifyItemsValue::SelfEnd => "self-end",
        JustifyItemsValue::FlexStart => "flow-start",
        JustifyItemsValue::FlexEnd => "flow-end",
        JustifyItemsValue::LastBaseline => "last baseline",
        JustifyItemsValue::Legacy => "normal",
        JustifyItemsValue::LegacyLeft => "legacy left",
        JustifyItemsValue::LegacyCenter => "legacy center",
        JustifyItemsValue::LegacyRight => "legacy right",
        JustifyItemsValue::SafeStart => "safe start",
        JustifyItemsValue::SafeEnd => "safe end",
        JustifyItemsValue::SafeCenter => "safe center",
        JustifyItemsValue::SafeFlexStart => "safe flow-start",
        JustifyItemsValue::SafeFlexEnd => "safe flow-end",
        JustifyItemsValue::SafeNormal => "safe normal",
        JustifyItemsValue::UnsafeNormal => "unsafe normal",
        JustifyItemsValue::SafeSelfEnd => "safe self-end",
        JustifyItemsValue::UnsafeCenter => "unsafe center",
        JustifyItemsValue::UnsafeFlexStart => "unsafe flow-start",
        JustifyItemsValue::UnsafeFlexEnd => "unsafe flow-end",
        JustifyItemsValue::SafeLeft => "safe left",
        JustifyItemsValue::UnsafeLeft => "unsafe left",
        JustifyItemsValue::UnsafeRight => "unsafe right",
    }
    .to_string()
}

/// justify-self：CSS Box Alignment 单值序列化。初值 = auto（CSS Align 3）。
fn justify_self_to_css(j: &JustifySelfValue) -> String {
    match j {
        JustifySelfValue::Auto => "auto",
        JustifySelfValue::Normal => "normal",
        JustifySelfValue::Start => "start",
        JustifySelfValue::End => "end",
        JustifySelfValue::Center => "center",
        JustifySelfValue::Stretch => "stretch",
        JustifySelfValue::Baseline => "baseline",
        JustifySelfValue::Left => "left",
        JustifySelfValue::Right => "right",
        // 刀 k366：全词汇（css-align-3 §5.2.3 computed value = as specified，
        // 同 justify-items 臂、无 legacy 组）。
        JustifySelfValue::SelfStart => "self-start",
        JustifySelfValue::SelfEnd => "self-end",
        JustifySelfValue::FlexStart => "flow-start",
        JustifySelfValue::FlexEnd => "flow-end",
        JustifySelfValue::LastBaseline => "last baseline",
        JustifySelfValue::SafeStart => "safe start",
        JustifySelfValue::SafeEnd => "safe end",
        JustifySelfValue::SafeCenter => "safe center",
        JustifySelfValue::SafeFlexStart => "safe flow-start",
        JustifySelfValue::SafeFlexEnd => "safe flow-end",
        JustifySelfValue::SafeNormal => "safe normal",
        JustifySelfValue::UnsafeNormal => "unsafe normal",
        JustifySelfValue::SafeSelfEnd => "safe self-end",
        JustifySelfValue::UnsafeCenter => "unsafe center",
        JustifySelfValue::UnsafeFlexStart => "unsafe flow-start",
        JustifySelfValue::UnsafeFlexEnd => "unsafe flow-end",
        JustifySelfValue::SafeLeft => "safe left",
        JustifySelfValue::UnsafeLeft => "unsafe left",
        JustifySelfValue::UnsafeRight => "unsafe right",
    }
    .to_string()
}

/// `place-content` / `place-items` / `place-self` 简写 CSSOM 2 值最小化（CSS Box Alignment）：
/// align==justify→单值，否则 `"align justify"`。Chromium 150 oracle：`place-content:center start`→
/// `"center start"`、`place-self:center`→`"center"`（单值设两轴同值）。
/// **已知 diverge（pre-existing，记录不阻塞）**：place-content/items 默认值受 ZW 的 justify-content
/// 默认 FlexStart / align-items 默认 Stretch 影响（ZW 默认 vs Chromium normal）——根因为 layout-coupled
/// 默认值，非本序列化引入；显式设置的值（含单值同值）序列化正确。
fn place_2value_min(align: &str, justify: &str) -> String {
    if align == justify {
        align.to_string()
    } else {
        format!("{align} {justify}")
    }
}

/// `<grid-line>` 单值序列化（grid-column/row-start/end longhand + grid-area 分量）：
/// Auto→`auto`、Line(n)→`n`（负数 from-end）、Span(n)→`span n`、Name(s)→`s`。
/// Chromium 150 oracle：`2`/`span 2`/`main`/`auto`。
fn grid_line_to_css(line: &GridLineValue) -> String {
    // custom-ident canonical 串化走 style-system 单源（数字首字符十六进制
    // 转义＋空格，cssom-1 §serialize-an-identifier——WPT grid-area 页
    // computed `\31 st` 严格锚）。
    use zero_style_system::property::grid_line::grid_ident_escape;
    match line {
        GridLineValue::Auto => "auto".to_string(),
        GridLineValue::Line { line, name } => match name {
            // [<integer> && <custom-ident>?] canonical：整数在前（css-grid-2 §7.1，
            // 对齐 grid_cssom::grid_line_canonical 的 LineName 形）。
            Some(name) => format!("{line} {}", grid_ident_escape(name)),
            None => line.to_string(),
        },
        // [ span && <integer>? && <custom-ident>? ] canonical：span 前缀 + 整数 + 命名线序。
        GridLineValue::Span { count, name } => {
            let mut out = String::from("span");
            if let Some(c) = count {
                out.push(' ');
                out.push_str(&c.to_string());
            }
            if let Some(n) = name {
                out.push(' ');
                out.push_str(&grid_ident_escape(n));
            }
            out
        }
        GridLineValue::Name(s) => grid_ident_escape(s),
    }
}

/// grid-column / grid-row 简写（start / end 2 值最小化）。Chromium 150 oracle：
/// start==end→单值；否则 end==auto 且 start 非 custom-ident(Name)→单值 start；否则 `"start / end"`。
/// `grid-column:2`→`"2"`、`grid-column:main`→`"main / auto"`（Name 保留 auto end 避歧义）。
fn grid_line_pair_to_css(start: &GridLineValue, end: &GridLineValue) -> String {
    let s = grid_line_to_css(start);
    let e = grid_line_to_css(end);
    if s == e || (e == "auto" && !matches!(start, GridLineValue::Name(_))) {
        s
    } else {
        format!("{s} / {e}")
    }
}

/// grid-area 简写（row-start / column-start / row-end / column-end 4 槽 trailing-drop 最小化）。
/// Chromium 150 oracle 规则：① 四值全等→单值；② 否则从末尾 drop 可省槽——ce 可省 iff ce==auto 且
/// cs 非 Name，re 可省 iff（ce 已省）且 re==auto 且 rs 非 Name，cs 可省 iff（re 已省）且
/// cs==auto（单值形——WPT grid-area-computed `span 2 i / auto / auto / auto`→`span 2 i` 锚，
/// 与 specified 面 grid_cssom::grid_area_canonical 的 cs_droppable 同规则）。
/// `grid-area:1/1/3/3`→`"1 / 1 / 3 / 3"`、`grid-area:2/3`→`"2 / 3"`、`grid-area:header`→`"header"`、
/// `grid-column-start:main`（cs=Name）→grid-area=`"auto / main / auto / auto"`（Name 阻止 ce 省）。
fn grid_area_to_css(style: &ComputedStyle) -> String {
    let rs = grid_line_to_css(&style.grid_row_start);
    let cs = grid_line_to_css(&style.grid_column_start);
    let re = grid_line_to_css(&style.grid_row_end);
    let ce = grid_line_to_css(&style.grid_column_end);
    if rs == cs && cs == re && re == ce {
        return rs;
    }
    let mut slots = vec![rs.clone(), cs.clone(), re.clone(), ce];
    let cs_is_name = matches!(style.grid_column_start, GridLineValue::Name(_));
    let rs_is_name = matches!(style.grid_row_start, GridLineValue::Name(_));
    // ce（slot 3）可省 iff ce==auto 且 cs 非 Name。
    if slots[3] == "auto" && !cs_is_name {
        slots.truncate(3);
        // re（现末尾）可省 iff re==auto 且 rs 非 Name。
        if slots[2] == "auto" && !rs_is_name {
            slots.truncate(2);
            // cs（现末尾）可省 iff cs==auto（单值形；Name 已在上游阻断）。
            if slots[1] == "auto" {
                slots.truncate(1);
            }
        }
    }
    slots.join(" / ")
}

/// word-break：CSS Text `<word-break>` 单值序列化。初值 normal。
fn word_break_to_css(w: &WordBreakValue) -> String {
    match w {
        WordBreakValue::Normal => "normal",
        WordBreakValue::BreakAll => "break-all",
        WordBreakValue::KeepAll => "keep-all",
        WordBreakValue::Manual => "manual",
        WordBreakValue::AutoPhrase => "auto-phrase",
        WordBreakValue::BreakWord => "break-word",
    }
    .to_string()
}

/// text-justify：CSS Text 4 §6 单值序列化。初值 auto。
fn text_justify_to_css(v: &TextJustifyValue) -> String {
    match v {
        TextJustifyValue::Auto => "auto",
        TextJustifyValue::None => "none",
        TextJustifyValue::InterWord => "inter-word",
        TextJustifyValue::InterCharacter => "inter-character",
        TextJustifyValue::Distribute => "distribute",
    }
    .to_string()
}

/// hyphenate-limit-chars：CSS Text 4 §5.4 序列化——auto 关键字直通（none 非
/// ED 文法形，刀 k38372 删其变体）；槽形走
/// [`zero_style_system::property::types::hyphenate_limit_slots_to_css`]
/// 丢尾 canonical（缺失槽 auto、槽 3 auto|0 不 emit；插值语料 oracle 形）。
fn hyphenate_limit_chars_to_css(v: &HyphenateLimitCharsValue) -> String {
    match v {
        HyphenateLimitCharsValue::Auto => "auto".to_string(),
        HyphenateLimitCharsValue::Integers(slots) => {
            zero_style_system::property::types::hyphenate_limit_slots_to_css(slots)
        }
    }
}

/// hyphenate-character：CSS Text 4 §5.5 序列化——auto 直通；<string> 按双引号
/// 串再序列化（css-values-3 §7.1 serialize a string，复用 content/quotes 同款
/// 转义通道）。初值 auto。
fn hyphenate_character_to_css(v: &HyphenateCharacterValue) -> String {
    match v {
        HyphenateCharacterValue::Auto => "auto".to_string(),
        HyphenateCharacterValue::Str(s) => css_string_to_css(s),
    }
}

/// overflow-wrap：CSS Text `<overflow-wrap>` 单值序列化。初值 normal。
fn overflow_wrap_to_css(w: &OverflowWrapValue) -> String {
    match w {
        OverflowWrapValue::Normal => "normal",
        OverflowWrapValue::BreakWord => "break-word",
        OverflowWrapValue::Anywhere => "anywhere",
    }
    .to_string()
}

/// hyphens：CSS Text 单值序列化。初值 manual（css-text-4 §hyphens-property；
/// 刀 M4-a 前为 None diverge）。<https://drafts.csswg.org/css-text-4/#hyphens-property>
fn hyphens_to_css(h: &HyphensComputedValue) -> String {
    match h {
        HyphensComputedValue::None => "none",
        HyphensComputedValue::Manual => "manual",
        HyphensComputedValue::Auto => "auto",
    }
    .to_string()
}

/// line-break：CSS Text 单值序列化。初值 auto。
fn line_break_to_css(l: &LineBreakValue) -> String {
    match l {
        LineBreakValue::Auto => "auto",
        LineBreakValue::Loose => "loose",
        LineBreakValue::Normal => "normal",
        LineBreakValue::Strict => "strict",
        LineBreakValue::Anywhere => "anywhere",
    }
    .to_string()
}

/// vertical-align：CSS 行内/表格单元格垂直对齐单值序列化。初值 baseline。
/// g50 清偿既有 diverge（曾注「enum 仅关键字、length 形解析层丢弃」）：CSS 2.1
/// propdef 允许 `<length-percentage>`（css2 visudet
/// <https://www.w3.org/TR/CSS2/visudet.html#propdef-vertical-align>），computed
/// 按 [`length_to_css`] 口径——长度绝对化为 px（viewport 取 gcs_viewport_dims
/// 真值）、百分比保持原形（对齐 Chromium oracle `50%`）。
fn vertical_align_to_css(v: &VerticalAlignValue, font_size_px: f64) -> String {
    match v {
        VerticalAlignValue::Baseline => "baseline",
        VerticalAlignValue::Top => "top",
        VerticalAlignValue::Middle => "middle",
        VerticalAlignValue::Bottom => "bottom",
        VerticalAlignValue::TextTop => "text-top",
        VerticalAlignValue::TextBottom => "text-bottom",
        VerticalAlignValue::Sub => "sub",
        VerticalAlignValue::Super => "super",
        VerticalAlignValue::Length(lv) => return length_to_css(lv, font_size_px),
    }
    .to_string()
}

/// unicode-bidi：CSS Writing Modes 双向文本算法单值序列化。初值 normal。
fn unicode_bidi_to_css(u: &UnicodeBidiValue) -> String {
    match u {
        UnicodeBidiValue::Normal => "normal",
        UnicodeBidiValue::Embed => "embed",
        UnicodeBidiValue::Isolate => "isolate",
        UnicodeBidiValue::BidiOverride => "bidi-override",
        UnicodeBidiValue::IsolateOverride => "isolate-override",
        UnicodeBidiValue::Plaintext => "plaintext",
    }
    .to_string()
}

/// empty-cells：CSS 表格空单元格边框单值序列化。初值 show。
fn empty_cells_to_css(e: &EmptyCellsComputedValue) -> String {
    match e {
        EmptyCellsComputedValue::Show => "show",
        EmptyCellsComputedValue::Hide => "hide",
    }
    .to_string()
}

/// individual transform 属性（css-transforms-2 §individual-transforms）计算值序列化：
/// computed = as specified——rotate 轴形 `x|y <angle>`、`<number>{3} <angle>`；translate
/// 单值省略 Y=0（% 经 mixed_len 保真）；scale 单值（parse 已把 `2` 归一
/// `Scale(2, Some(2))`，arity 丢失 → sy==sx 回退单值形态，FIXME: 渲染等价启发，
/// `scale: 2 2` 会序列化为 `2`）。individual 文法不产生的变体回落函数形。
pub(crate) fn individual_transform_to_css(f: &TransformFunction) -> String {
    use TransformFunction as Tf;
    // CSS Values 4 §10.12 Range Checking：顶层计算 NaN 结果不外泄，computed 值侧
    // 规约为零（"censored into a zero value"；±∞ clamp 到上下文允许范围，individual
    // transform 数值域无界不 clamp）。WPT sin-cos-tan-serialize NaN 组 computed/
    // used 断言 computed(scale, NaN) === computed(scale, "0") 驱动（2026-11-11 r2320）。
    let n = |v: &f64| if v.is_nan() { 0.0 } else { *v };
    match f {
        Tf::RotateZ(deg) => format!("{}deg", format_num(n(deg), "")),
        Tf::RotateX(deg) => format!("x {}deg", format_num(n(deg), "")),
        Tf::RotateY(deg) => format!("y {}deg", format_num(n(deg), "")),
        // k38358r2r2（css-transforms-2 #rotate-property computed 序列化）：轴归一化
        // 后输出——rotate-interpolation 语料期望形（`1 -2.5 3.64 100deg` 折叠/
        // 动画输出同为归一轴 `0.22 -0.55 0.8 …`）；z 平行轴回落裸 angle（与
        // RotateZ 存储回显同形，纯 angle 对 echo 恒等）。**已知偏差挂账**：Chrome
        // 静态通道保声明轴原形（rotate-parsing-computed `100 200 300 400grad` →
        // `100 200 300 360deg`、`0 0 0 …` → 原样），本引擎归一——gen5 A/B 实证
        // 两形互斥（raw 保形 +2 parsing 键但翻掉 22 个归一自洽 tick 键；归一净
        // +18），按通过率口径取归一；Chrome 真形切换须与 tick 侧归一撤销同刀。
        Tf::Rotate3d(x, y, z, angle) => {
            let len = (n(x) * n(x) + n(y) * n(y) + n(z) * n(z)).sqrt();
            let (x, y, z) = if len > 1e-9 {
                (n(x) / len, n(y) / len, n(z) / len)
            } else {
                (0.0, 0.0, 1.0)
            };
            if (1.0 - z.abs()).abs() < 1e-9 {
                format!("{}deg", format_num(n(angle), ""))
            } else if (x.abs() - 1.0).abs() < 1e-9 && y.abs() < 1e-9 && z.abs() < 1e-9 {
                format!("x {}deg", format_num(n(angle), ""))
            } else if (y.abs() - 1.0).abs() < 1e-9 && x.abs() < 1e-9 && z.abs() < 1e-9 {
                format!("y {}deg", format_num(n(angle), ""))
            } else {
                format!(
                    "{} {} {} {}deg",
                    format_num(x, ""),
                    format_num(y, ""),
                    format_num(z, ""),
                    format_num(n(angle), "")
                )
            }
        }
        Tf::Translate(tx, ty) => {
            if n(ty) == 0.0 {
                format_num(n(tx), "px")
            } else {
                format!("{} {}", format_num(n(tx), "px"), format_num(n(ty), "px"))
            }
        }
        // k38358r2：translate 属性 3 值形 canonical（尾 0 折叠：z=0 → 2 值形）。
        Tf::Translate3d(tx, ty, tz) => {
            if n(tz) == 0.0 {
                if n(ty) == 0.0 {
                    format_num(n(tx), "px")
                } else {
                    format!("{} {}", format_num(n(tx), "px"), format_num(n(ty), "px"))
                }
            } else {
                format!(
                    "{} {} {}",
                    format_num(n(tx), "px"),
                    format_num(n(ty), "px"),
                    format_num(n(tz), "px")
                )
            }
        }
        Tf::TranslateMixed(tx, txp, ty, typ) => {
            if n(ty) == 0.0 && !*typ {
                mixed_len(n(tx), *txp)
            } else {
                format!("{} {}", mixed_len(n(tx), *txp), mixed_len(n(ty), *typ))
            }
        }
        // k38358r2：translate 属性混合 % 三值形 canonical（尾 0 折叠；z 槽 px）。
        Tf::Translate3dMixed(tx, txp, ty, typ, tz) => {
            if n(tz) == 0.0 {
                if n(ty) == 0.0 && !*typ {
                    mixed_len(n(tx), *txp)
                } else {
                    format!("{} {}", mixed_len(n(tx), *txp), mixed_len(n(ty), *typ))
                }
            } else {
                format!(
                    "{} {} {}",
                    mixed_len(n(tx), *txp),
                    mixed_len(n(ty), *typ),
                    format_num(n(tz), "px")
                )
            }
        }
        // k38408：translate 属性 calc 混合槽 canonical（lp_len 零项折叠纯 px/%，
        // 混合形 calc 双项；尾 0 折叠同 Translate3dMixed）。
        Tf::TranslateCalc(tpx, tpc, tpy, typc, tz) => {
            if n(tz) == 0.0 {
                if n(tpy) == 0.0 && n(typc) == 0.0 {
                    lp_len(n(tpx), n(tpc))
                } else {
                    format!("{} {}", lp_len(n(tpx), n(tpc)), lp_len(n(tpy), n(typc)))
                }
            } else {
                format!(
                    "{} {} {}",
                    lp_len(n(tpx), n(tpc)),
                    lp_len(n(tpy), n(typc)),
                    format_num(n(tz), "px")
                )
            }
        }
        Tf::Scale(sx, sy) => match sy {
            Some(sy) if n(sy) != n(sx) => {
                format!("{} {}", format_num(n(sx), ""), format_num(n(sy), ""))
            }
            _ => format_num(n(sx), ""),
        },
        // k38358r2r2（css-transforms-2 #scale-property computed 序列化冗余规则，
        // 静态与插值共用）：z≠1 → 三元；z==1 且 y≠x → 二元；否则一元——
        // `100 100 1` → `100`（scale-parsing-computed 语料）、插值 (2,1,1) →
        // `2 1`（`[26 17 9]→[2 1]` at(1)）、(1.5,1,1) → `1.5 1`
        //（scale-composition replace 端点）。此前「尾 1 值折叠」把 y==1 一并
        // 吃掉（got `1.5`/`2`，34+5 P2F 勘形定谳）。
        Tf::Scale3d(sx, sy, sz) => {
            let (sx, sy, sz) = (n(sx), n(sy), n(sz));
            if sz != 1.0 {
                format!("{} {} {}", format_num(sx, ""), format_num(sy, ""), format_num(sz, ""))
            } else if sy != sx {
                format!("{} {}", format_num(sx, ""), format_num(sy, ""))
            } else {
                format_num(sx, "")
            }
        }
        other => transform_function_to_css(other),
    }
}

/// individual transform 属性初值 none（[`ComputedStyle`] 的 `individual_*` 为
/// `Option`）→ `none`；有值走 [`individual_transform_to_css`]。
fn individual_opt_to_css(v: Option<&TransformFunction>) -> String {
    v.map_or_else(|| "none".to_string(), individual_transform_to_css)
}

/// 序列化单个 [`TransformFunction`]。translate 类长度为 px（混合百分比分支保 `%`）；rotate/skew
/// 角度为 `deg`；scale 系数无单位；matrix 6 分量无单位。
pub(crate) fn transform_function_to_css(f: &TransformFunction) -> String {
    use TransformFunction as Tf;
    match f {
        Tf::Translate(tx, ty) => {
            format!("translate({}, {})", format_num(*tx, "px"), format_num(*ty, "px"))
        }
        Tf::TranslateMixed(tx, txp, ty, typ) => {
            format!("translate({}, {})", mixed_len(*tx, *txp), mixed_len(*ty, *typ))
        }
        Tf::TranslateXMixed(v, pct) => format!("translateX({})", mixed_len(*v, *pct)),
        Tf::TranslateYMixed(v, pct) => format!("translateY({})", mixed_len(*v, *pct)),
        Tf::TranslateX(v) => format!("translateX({})", format_num(*v, "px")),
        Tf::TranslateY(v) => format!("translateY({})", format_num(*v, "px")),
        Tf::Rotate(deg) => format!("rotate({}deg)", format_num(*deg, "")),
        Tf::Scale(sx, sy) => match sy {
            Some(sy) => format!("scale({}, {})", format_num(*sx, ""), format_num(*sy, "")),
            None => format!("scale({})", format_num(*sx, "")),
        },
        Tf::ScaleX(sx) => format!("scaleX({})", format_num(*sx, "")),
        Tf::ScaleY(sy) => format!("scaleY({})", format_num(*sy, "")),
        Tf::ScaleZ(sz) => format!("scaleZ({})", format_num(*sz, "")),
        Tf::Skew(ax, ay) => match ay {
            Some(ay) => format!("skew({}deg, {}deg)", format_num(*ax, ""), format_num(*ay, "")),
            None => format!("skew({}deg)", format_num(*ax, "")),
        },
        Tf::RotateX(deg) => format!("rotateX({}deg)", format_num(*deg, "")),
        Tf::RotateY(deg) => format!("rotateY({}deg)", format_num(*deg, "")),
        Tf::RotateZ(deg) => format!("rotateZ({}deg)", format_num(*deg, "")),
        Tf::Translate3d(tx, ty, tz) => format!(
            "translate3d({}, {}, {})",
            format_num(*tx, "px"),
            format_num(*ty, "px"),
            format_num(*tz, "px")
        ),
        Tf::Scale3d(sx, sy, sz) => format!(
            "scale3d({}, {}, {})",
            format_num(*sx, ""),
            format_num(*sy, ""),
            format_num(*sz, "")
        ),
        // k38358r2：translate 属性混合 % 三值形不进函数列表；穷尽臂按 translate3d
        // 形序列化（xy 保 %，z px）。
        Tf::Translate3dMixed(tx, txp, ty, typ, tz) => format!(
            "translate3d({}, {}, {})",
            mixed_len(*tx, *txp),
            mixed_len(*ty, *typ),
            format_num(*tz, "px")
        ),
        // k38408：translate 属性 calc 混合槽不进函数列表；穷尽臂同 Translate3dMixed
        // 先例按 translate3d 形序列化（xy lp_len 双项保真，z px）。
        Tf::TranslateCalc(tpx, tpc, tpy, typc, tz) => format!(
            "translate3d({}, {}, {})",
            lp_len(*tpx, *tpc),
            lp_len(*tpy, *typc),
            format_num(*tz, "px")
        ),
        // k38358r2：perspective(none) 承载 +∞（倒数插值恒等），函数面串化回 none。
        Tf::Perspective(d) if d.is_infinite() => "perspective(none)".to_string(),
        Tf::Rotate3d(x, y, z, angle) => format!(
            "rotate3d({}, {}, {}, {}deg)",
            format_num(*x, ""),
            format_num(*y, ""),
            format_num(*z, ""),
            format_num(*angle, "")
        ),
        // k38358r2r3（css-transforms-2 §perspective-property + csswg-drafts#413/#6320，
        // 与 apply_advanced 静态臂同规则）：显式 <1px（含 0px）computed clamp 到 1px，
        // 仍建立透视上下文——插值产出与静态声明同过此门（verify-reftests
        // `perspective(0.1px)↔同值` at(0.5) 期望 1px、got 0.1px P2F 勘形定谳：
        // oracle 参考元素静态 gCS 已钳，tick 产出走函数列表通道原样串化）。
        Tf::Perspective(len) => {
            let len = if *len < 1.0 { 1.0 } else { *len };
            format!("perspective({})", format_num(len, "px"))
        }
        Tf::Matrix(a, b, c, d, e, f) => format!(
            "matrix({}, {}, {}, {}, {}, {})",
            format_num(*a, ""),
            format_num(*b, ""),
            format_num(*c, ""),
            format_num(*d, ""),
            format_num(*e, ""),
            format_num(*f, "")
        ),
        // R5191（css-transforms-2 §funcdef-matrix3d）：列主序 a1..a16 逗号+空格序列。
        Tf::Matrix3d(m) => {
            let parts: Vec<String> = m.iter().map(|v| format_num(*v, "")).collect();
            format!("matrix3d({})", parts.join(", "))
        }
    }
}

/// translate 类混合长度：`is_pct` → `N%`，否则 `Npx`。
fn mixed_len(v: f64, is_pct: bool) -> String {
    if is_pct {
        format_num(v, "%")
    } else {
        format_num(v, "px")
    }
}

/// translate 属性 calc 槽 length-percentage 串化（k38408）：零项折叠纯 px/%
///（css-values-4 §10.11 computed canonical 零项丢弃语义）；混合形
/// `calc(Apx ± B%)`（engine 插值臂 animation::render_lp_terms 同形，双方经
/// parse→存→gCS 往返同构）。
fn lp_len(px: f64, pct: f64) -> String {
    if pct == 0.0 {
        return format_num(px, "px");
    }
    if px == 0.0 {
        return format_num(pct, "%");
    }
    let sign = if pct < 0.0 { " - " } else { " + " };
    format!("calc({}{}{})", format_num(px, "px"), sign, format_num(pct.abs(), "%"))
}

#[cfg(test)]
mod animation_range_computed_tests {
    //! css-scroll-animations-1 §view-timelines-ranges：animation-range-start/end
    //! computed 串化钉测（css-animations/parsing animation-range-*-computed 页
    //! 断言形逐条对映——em→px、calc 同族折叠去壳、混族保壳、侧别省略重判、
    //! 裸偏移不省、空槽回落 normal）。

    use super::animation_range_computed_to_css;
    use zero_css_parser::values::AnimationRangeSide;

    #[test]
    fn start_side_computed() {
        // 指定面已省略形直传；em→px（页基准 1em=10px）。
        let f = |segs: &[&str], font: f64| -> String {
            let owned: Vec<String> = segs.iter().map(|s| s.to_string()).collect();
            animation_range_computed_to_css(&owned, AnimationRangeSide::Start, font)
        };
        assert_eq!(f(&["cover"], 10.0), "cover");
        assert_eq!(f(&["cover 0%"], 10.0), "cover");
        assert_eq!(f(&["cover 100%"], 10.0), "cover 100%");
        assert_eq!(f(&["entry 1em"], 10.0), "entry 10px");
        assert_eq!(f(&["entry 42px"], 10.0), "entry 42px");
        // calc 同族折叠去壳：'calc(41% + 1%)'→'42%'；'calc(1em + 10px)'→'20px'。
        assert_eq!(f(&["exit calc(41% + 1%)"], 10.0), "exit 42%");
        assert_eq!(f(&["exit calc(1em + 10px)"], 10.0), "exit 20px");
        // 混族保壳：'calc(10% + 10px)' 原样（percent-first canonical 直传）。
        assert_eq!(f(&["contain calc(10% + 10px)"], 10.0), "contain calc(10% + 10px)");
        // 折叠出新阈值形二次省略：'calc(10% - 10%)' 指定 canonical 'calc(0%)'
        // → computed '0%' → start 侧省略。
        assert_eq!(f(&["entry calc(10% - 10%)"], 10.0), "entry");
        // 裸偏移不省略；逐段列表 + 段内省略。
        assert_eq!(f(&["0%"], 10.0), "0%");
        assert_eq!(f(&["0px"], 10.0), "0px");
        assert_eq!(
            f(&["exit 1%", "cover 2%", "contain 0%"], 10.0),
            "exit 1%, cover 2%, contain"
        );
        assert_eq!(f(&[], 10.0), "normal");
    }

    #[test]
    fn end_side_computed() {
        let f = |segs: &[&str], font: f64| -> String {
            let owned: Vec<String> = segs.iter().map(|s| s.to_string()).collect();
            animation_range_computed_to_css(&owned, AnimationRangeSide::End, font)
        };
        // end 侧省略 100%；0% 不省（仅 start 侧阈值）。
        assert_eq!(f(&["contain 100%"], 10.0), "contain");
        assert_eq!(f(&["cover 42%"], 10.0), "cover 42%");
        assert_eq!(
            f(&["exit 1%", "cover 2%", "contain 100%"], 10.0),
            "exit 1%, cover 2%, contain"
        );
        assert_eq!(f(&["cover 0%"], 10.0), "cover 0%");
        assert_eq!(f(&[], 10.0), "normal");
    }
}

#[cfg(test)]
mod r5401_safe_overflow_serialization_tests {
    //! R5401（css-align-3 §overflow-values）：safe 修饰的 computed value 序列化
    //! = as specified（`safe center` 不折算），`place-content` 简写序列化同源。

    use super::{align_content_to_css, alignment_str};
    use zero_css_parser::values::AlignmentValue;
    use zero_style_system::AlignContentValue;

    #[test]
    fn safe_overflow_position_serializes_as_specified() {
        assert_eq!(alignment_str(&AlignmentValue::SafeCenter), "safe center");
        // 刀 k366：flex 系串化 flow-*（css-align-3 §3.3 计算值规范化）。
        assert_eq!(alignment_str(&AlignmentValue::SafeFlexEnd), "safe flow-end");
        assert_eq!(alignment_str(&AlignmentValue::SafeFlexStart), "safe flow-start");
        assert_eq!(alignment_str(&AlignmentValue::SafeStart), "safe start");
        assert_eq!(alignment_str(&AlignmentValue::SafeEnd), "safe end");
        // unsafe 前缀解析期丢弃（Unsafe 为默认）→ 序列化裸关键字。
        assert_eq!(alignment_str(&AlignmentValue::Center), "center");
        assert_eq!(align_content_to_css(&AlignContentValue::SafeFlexEnd), "safe flow-end");
        assert_eq!(align_content_to_css(&AlignContentValue::SafeStart), "safe start");
    }

    /// 刀 k366：计算值通道全词汇钉测（css-align computed 语料钉面——flex→flow
    /// 规范化、overflow as-specified、last baseline 保形、legacy 组 justify-items 专属）。
    #[test]
    fn k366_full_vocabulary_computed_serialization() {
        // flow-* 规范化（contentPosition/selfPosition computed classes）。
        assert_eq!(alignment_str(&AlignmentValue::FlexStart), "flow-start");
        assert_eq!(alignment_str(&AlignmentValue::FlexEnd), "flow-end");
        // overflow 修饰新变体 as specified。
        assert_eq!(alignment_str(&AlignmentValue::SafeNormal), "safe normal");
        assert_eq!(alignment_str(&AlignmentValue::UnsafeNormal), "unsafe normal");
        assert_eq!(alignment_str(&AlignmentValue::UnsafeEnd), "unsafe end");
        assert_eq!(alignment_str(&AlignmentValue::UnsafeCenter), "unsafe center");
        assert_eq!(alignment_str(&AlignmentValue::UnsafeFlexStart), "unsafe flow-start");
        assert_eq!(alignment_str(&AlignmentValue::UnsafeFlexEnd), "unsafe flow-end");
        assert_eq!(alignment_str(&AlignmentValue::SafeSelfEnd), "safe self-end");
        assert_eq!(alignment_str(&AlignmentValue::SafeLeft), "safe left");
        assert_eq!(alignment_str(&AlignmentValue::UnsafeLeft), "unsafe left");
        assert_eq!(alignment_str(&AlignmentValue::UnsafeRight), "unsafe right");
        // align-content：last baseline 保形＋unsafe flow 形。
        assert_eq!(align_content_to_css(&AlignContentValue::LastBaseline), "last baseline");
        assert_eq!(align_content_to_css(&AlignContentValue::FlexStart), "flow-start");
        assert_eq!(
            align_content_to_css(&AlignContentValue::UnsafeFlexEnd),
            "unsafe flow-end"
        );
    }
}

#[cfg(test)]
mod r4201_individual_transform_serialization_tests {
    //! R4201（css-transforms-2 §individual-transforms）：rotate/translate/scale 计算值
    //! 发射序列化——computed = as specified（WPT values-trig computed 面驱动，
    //! `acos-asin-atan-atan2-computed.html` 24 子测试依赖本发射臂）。

    use super::{individual_opt_to_css, individual_transform_to_css, time_list_to_css};
    use zero_css_parser::values::TransformFunction as Tf;

    #[test]
    fn rotate_computes_as_specified() {
        assert_eq!(individual_transform_to_css(&Tf::RotateZ(45.0)), "45deg");
        // 零角不省单位（acos(1) → 0deg 的等价断言面）。
        assert_eq!(individual_transform_to_css(&Tf::RotateZ(0.0)), "0deg");
        assert_eq!(individual_transform_to_css(&Tf::RotateX(30.0)), "x 30deg");
        assert_eq!(individual_transform_to_css(&Tf::RotateY(-15.5)), "y -15.5deg");
        // k38358 A/B 定谳（rotate-interpolation 22 归一自洽 tick 键 vs rotate-parsing
        // 2 raw 键，净 +18 取归一）：rotate3d 计算值发射归一轴。Chrome 静态通道保
        // 声明轴原形（raw）——切换须与 tick 侧归一撤销同刀（已知偏差挂账）。
        assert_eq!(
            individual_transform_to_css(&Tf::Rotate3d(1.0, 2.0, 3.0, 60.0)),
            "0.267261 0.534522 0.801784 60deg"
        );
        // individual 文法不产生的变体回落函数形。
        assert_eq!(individual_transform_to_css(&Tf::Rotate(45.0)), "rotate(45deg)");
        assert_eq!(individual_opt_to_css(None), "none");
    }

    #[test]
    fn translate_computes_single_value_when_ty_zero() {
        assert_eq!(individual_transform_to_css(&Tf::Translate(10.0, 0.0)), "10px");
        assert_eq!(individual_transform_to_css(&Tf::Translate(10.0, 20.0)), "10px 20px");
        // 单值 % 形（TranslateMixed(tx, pct, 0, false)）保 % 且省零 Y。
        assert_eq!(
            individual_transform_to_css(&Tf::TranslateMixed(10.0, true, 0.0, false)),
            "10%"
        );
        assert_eq!(
            individual_transform_to_css(&Tf::TranslateMixed(10.0, false, 20.0, true)),
            "10px 20%"
        );
    }

    #[test]
    fn scale_computes_single_value_when_factors_equal() {
        // parse 把 `scale: 2` 归一 Scale(2, Some(2))——sy==sx 回退单值形态。
        assert_eq!(individual_transform_to_css(&Tf::Scale(2.0, Some(2.0))), "2");
        assert_eq!(individual_transform_to_css(&Tf::Scale(2.0, Some(3.0))), "2 3");
        assert_eq!(individual_transform_to_css(&Tf::Scale(0.5, None)), "0.5");
    }

    #[test]
    fn individual_transform_censors_nan_at_computed() {
        // CSS Values 4 §10.12：顶层计算 NaN 结果 computed 侧规约为零——
        // `scale: calc(sin(infinity))` 与 `scale: 0` computed 串一致（WPT
        // sin-cos-tan-serialize NaN 组 computed/used 断言）。
        assert_eq!(individual_transform_to_css(&Tf::Scale(f64::NAN, Some(f64::NAN))), "0");
        // NaN≠NaN 不可穿透单值形判断：规约后才比较 sy==sx（NaN 与 0 都规约 0）。
        assert_eq!(individual_transform_to_css(&Tf::Scale(f64::NAN, Some(0.0))), "0");
        assert_eq!(individual_transform_to_css(&Tf::Scale(f64::NAN, Some(2.0))), "0 2");
        assert_eq!(individual_transform_to_css(&Tf::RotateZ(f64::NAN)), "0deg");
        assert_eq!(individual_transform_to_css(&Tf::Translate(f64::NAN, 20.0)), "0px 20px");
    }

    #[test]
    fn time_list_censors_nan_and_negative_duration_at_computed() {
        // css-values-4 §10.6/§10.12（calc-infinity-nan-computed 驱动）：
        // duration 族 `[0s,∞)` NaN 与负值均钳 0；delay 族仅 NaN 钨（负 delay
        // 合法）；±∞ 保留（format_num 饱和覆盖 ≥1e6 断言面）。
        assert_eq!(time_list_to_css(&[f64::NAN, 2.0], "0s", true), "0s, 2s");
        assert_eq!(time_list_to_css(&[-1.5, f64::NAN], "0s", true), "0s, 0s");
        assert_eq!(time_list_to_css(&[-1.5, f64::NAN], "0s", false), "-1.5s, 0s");
        assert_eq!(time_list_to_css(&[f64::INFINITY], "0s", true), "9223372036854775807s");
        // 空列表回退 default 零漂移。
        assert_eq!(time_list_to_css(&[], "0s", true), "0s");
    }
}

#[cfg(test)]
mod computed_calc_serialize_tests {
    //! css-values-4 §10.11 / CSS Values 5 §10.5 computed 通道 calc/calc-mix
    //! 串化（`length_to_css` Calc 臂）：静态项求值、% 项保留 canonical
    //! （零 px 项丢弃、零 % 项保留）、全零字面权重塌缩取首项单位族。
    //! 语料驱动：calc-mix-serialize.tentative / calc-mix-computed.tentative
    //! （挂账 43F 桶 Tier 1 面；width used %-形挂 layout 桶不在本面）。

    use super::{aspect_ratio_str, calc_computed_to_css, filter_function_to_css, format_num, length_to_css};
    use zero_css_parser::values::{
        CalcExpr, CalcMixItem, CalcMixWeight, CalcOp, LengthValue, TreeCountingFn, UnaryMathOp,
    };
    use zero_style_system::FilterComputedValue;

    fn px(v: f64) -> CalcExpr {
        CalcExpr::Length(LengthValue::Px(v))
    }
    fn pct(v: f64) -> CalcExpr {
        CalcExpr::Length(LengthValue::Percentage(v))
    }
    fn em(v: f64) -> CalcExpr {
        CalcExpr::Length(LengthValue::Em(v))
    }
    fn add(l: CalcExpr, r: CalcExpr) -> CalcExpr {
        CalcExpr::BinaryOp(Box::new(l), CalcOp::Add, Box::new(r))
    }
    fn mix(items: Vec<(CalcExpr, Option<f64>)>) -> CalcExpr {
        CalcExpr::Mix(
            items
                .into_iter()
                .map(|(value, w)| CalcMixItem {
                    value,
                    raw: "".into(),
                    weight: w.map(CalcMixWeight::Literal),
                })
                .collect(),
        )
    }
    fn calc(items: CalcExpr) -> LengthValue {
        LengthValue::Calc(Box::new(items))
    }

    #[test]
    fn static_mix_resolves_to_px_with_font() {
        // calc-mix(10em 50%, 30px 50%) @font-size:10px → 65px。
        assert_eq!(
            length_to_css(&calc(mix(vec![(em(10.0), Some(50.0)), (px(30.0), Some(50.0))])), 10.0),
            "65px"
        );
        // calc-mix(10px 75%, 3em 75%) @10px → (75·10 + 75·30)/150 = 20px。
        assert_eq!(
            length_to_css(&calc(mix(vec![(px(10.0), Some(75.0)), (em(3.0), Some(75.0))])), 10.0),
            "20px"
        );
    }

    #[test]
    fn zero_weight_collapse_takes_first_item_family() {
        // % 首项：0% 保留（text-indent computed 口径）。
        assert_eq!(length_to_css(&calc(mix(vec![(pct(1.0), Some(0.0))])), 16.0), "0%");
        // px 首项：塌缩 0px。
        assert_eq!(length_to_css(&calc(mix(vec![(px(1.0), Some(0.0))])), 16.0), "0px");
        // 三项全零 + 末项值含 %（未知函数值项同机制——塌缩只读首项）。
        assert_eq!(
            length_to_css(
                &calc(mix(vec![
                    (px(1.0), Some(0.0)),
                    (px(3.0), Some(0.0)),
                    (add(px(5.0), pct(5.0)), Some(0.0)),
                ])),
                16.0
            ),
            "0px"
        );
    }

    #[test]
    fn percentage_terms_survive_in_canonical_sum() {
        // calc(10px + calc-mix(1% 0%, 3px 0%)) → calc(0% + 10px)（零 % 项保留）。
        assert_eq!(
            length_to_css(
                &calc(add(px(10.0), mix(vec![(pct(1.0), Some(0.0)), (px(3.0), Some(0.0))]))),
                16.0
            ),
            "calc(0% + 10px)"
        );
        // calc(10% + calc-mix(1px 0%, 3% 0%)) → 10%（零 px 项丢弃、单项解包）。
        assert_eq!(
            length_to_css(
                &calc(add(pct(10.0), mix(vec![(px(1.0), Some(0.0)), (pct(3.0), Some(0.0))]))),
                16.0
            ),
            "10%"
        );
        // calc(10px + calc-mix(1px 0%, 3% 0%)) → 10px。
        assert_eq!(
            length_to_css(
                &calc(add(px(10.0), mix(vec![(px(1.0), Some(0.0)), (pct(3.0), Some(0.0))]))),
                16.0
            ),
            "10px"
        );
    }

    #[test]
    fn percent_value_mix_weighted_sum_keeps_percent() {
        // calc(10px + calc-mix(10% 50%, 30% 50%)) → calc(20% + 10px)。
        assert_eq!(
            length_to_css(
                &calc(add(
                    px(10.0),
                    mix(vec![(pct(10.0), Some(50.0)), (pct(30.0), Some(50.0))])
                )),
                16.0
            ),
            "calc(20% + 10px)"
        );
    }

    #[test]
    fn non_canonicalizable_bails_to_empty() {
        // 值项含 tree-counting 叶（sibling 桶，桥层无 DOM 视图 eval None）
        // + 非零权重 → ''（sibling 桶另刀接 DOM 注入）。
        assert_eq!(
            calc_computed_to_css(
                &mix(vec![
                    (CalcExpr::TreeCounting(TreeCountingFn::SiblingIndex), Some(50.0)),
                    (px(3.0), Some(50.0)),
                ]),
                16.0,
                None
            ),
            None
        );
        // 混族非零权重（语料 FIXME undefined）→ ''。
        assert_eq!(
            length_to_css(&calc(mix(vec![(pct(1.0), Some(50.0)), (px(3.0), Some(50.0))])), 16.0),
            ""
        );
    }

    #[test]
    fn min_max_single_arg_collapses_to_argument_terms() {
        // css-values-4 §10.4 min(A) ≡ A、max(A) ≡ A：used-value 配对
        // minmax-length-percent-computed `min(1px + 1%)` ≡ `calc(1px + 1%)`
        // → 同串 canonical calc(1% + 1px)。
        assert_eq!(
            length_to_css(&calc(CalcExpr::Min(vec![add(px(1.0), pct(1.0))])), 16.0),
            "calc(1% + 1px)"
        );
        assert_eq!(
            length_to_css(&calc(CalcExpr::Max(vec![add(px(96.0), pct(1.0))])), 16.0),
            "calc(1% + 96px)"
        );
        // 多参含 % 不项化：MATHFN-LENPERC v3 起 min/max 形保留（css-values-4
        // computed 期 % 不可解析的 math 表达式保形输出，语料无驱动）。
        assert_eq!(
            length_to_css(&calc(CalcExpr::Min(vec![px(1.5), pct(10.0)])), 16.0),
            "min(1.5px, 10%)"
        );
    }

    #[test]
    fn min_max_args_serialize_without_calc_wrapper() {
        // css-values-4 §10.8：min/max 实参为简化和串，无 calc() 壳（k237）。
        // minmax-length-percent-serialize `min(10% + 30px, 5em + 5%)` computed
        // = `min(10% + 30px, 5% + 80px)`（em 按 font 16px 绝对化、实参内 % 殿前
        // 排序），包壳形 `min(calc(10% + 30px), …)` 为旧缺陷形。
        assert_eq!(
            length_to_css(
                &calc(CalcExpr::Min(vec![add(pct(10.0), px(30.0)), add(em(5.0), pct(5.0))])),
                16.0
            ),
            "min(10% + 30px, 5% + 80px)"
        );
        assert_eq!(
            length_to_css(
                &calc(CalcExpr::Max(vec![add(pct(10.0), px(30.0)), add(em(5.0), pct(5.0))])),
                16.0
            ),
            "max(10% + 30px, 5% + 80px)"
        );
    }

    #[test]
    fn same_family_terms_merge_in_computed() {
        // css-values-4 §10.7.1 同型项相加合并（k237）：单参 min/max 解包展开
        // 后和项合并——calc(min(10% + 1px) + max(1em + 10%) + min(10% + 20px))
        // = 30% + (1 + 16 + 20)px → `calc(30% + 37px)` 钉面。
        let expr = add(
            add(
                CalcExpr::Min(vec![add(pct(10.0), px(1.0))]),
                CalcExpr::Max(vec![add(em(1.0), pct(10.0))]),
            ),
            CalcExpr::Min(vec![add(pct(10.0), px(20.0))]),
        );
        assert_eq!(length_to_css(&calc(expr), 16.0), "calc(30% + 37px)");
        // 零 px 项合并丢弃 / 零 % 项保留（既有语料锚在新组装下恒等）。
        assert_eq!(length_to_css(&calc(add(pct(10.0), px(0.0))), 16.0), "10%");
        assert_eq!(length_to_css(&calc(add(pct(0.0), px(10.0))), 16.0), "calc(0% + 10px)");
    }

    #[test]
    fn calc_static_ex_ch_leaves_resolve_to_px() {
        // 桥层 CalcContext 静态度量兜底（ex 0.8em / ch 1em，Ahem 口径）——
        // 未填则 Ex/Ch 静态叶 eval None → 整串 `''`。css-shapes computed 页
        // `calc(70ex)`→`896px` 驱动（css-values-4 §5.1.1 ex=x-height、
        // §5.1.2 ch='0' advance，Ahem 两度量分别 0.8em/1em）。
        assert_eq!(
            calc_computed_to_css(&CalcExpr::Length(LengthValue::Ex(70.0)), 16.0, None),
            Some("896px".to_string())
        );
        assert_eq!(
            length_to_css(&calc(add(CalcExpr::Length(LengthValue::Ch(10.0)), px(1.0))), 16.0),
            "161px"
        );
    }

    #[test]
    fn format_num_six_significant_digits() {
        // Chromium 6 位有效数字去尾零（CSSOM serialize decimal 精度口径）：
        // css-shapes computed 页 `50pt`→`66.6667px`、`1pt`→`1.33333px`；
        // 1234.5678 落 `1234.57px`；≤3 位小数形旧新同串（19.2/16/0.5）。
        assert_eq!(format_num(66.666_666_66, "px"), "66.6667px");
        assert_eq!(format_num(4.0 / 3.0, "px"), "1.33333px");
        assert_eq!(format_num(1234.5678, "px"), "1234.57px");
        assert_eq!(format_num(19.200_000_000_000_003, "px"), "19.2px");
        assert_eq!(format_num(16.0, "px"), "16px");
        assert_eq!(format_num(0.5, "%"), "0.5%");
        assert_eq!(format_num(0.0, "px"), "0px");
    }

    #[test]
    fn aspect_ratio_str_component_and_merged_forms() {
        // kc5r100 刀 β P06：解析声明分量原形保形串化（`3 / 9` 钉面；Chrome
        // `16 / 9` 形，css-sizing-4 §serialize-a-ratio）；插值车道无分量回落
        // `r / 1` 规范形（刀 FAM-F `0.25 / 1` 形不变）；None → `auto`。
        assert_eq!(aspect_ratio_str(Some(3.0 / 9.0), Some((3.0, 9.0)), false), "3 / 9");
        assert_eq!(aspect_ratio_str(Some(3.0 / 9.0), Some((3.0, 9.0)), true), "auto 3 / 9");
        assert_eq!(aspect_ratio_str(Some(2.0), Some((2.0, 1.0)), false), "2 / 1");
        // 合并值无分量（插值采样产物）→ 旧规范形零漂移。
        assert_eq!(aspect_ratio_str(Some(0.25), None, false), "0.25 / 1");
        assert_eq!(aspect_ratio_str(Some(1.5), None, true), "auto 1.5 / 1");
        assert_eq!(aspect_ratio_str(None, None, true), "auto");
        assert_eq!(aspect_ratio_str(None, None, false), "auto");
        // 刀 k209（css-sizing-4 computed 值 + aspect-ratio-computed 语料 4F）：
        // 零分量退化比 wh 槽保形串化（apply 侧 aspect_ratio=None 布局槽不进
        // 本函数 ratio 参数——wh 首臂直接命中分量原形）。
        assert_eq!(aspect_ratio_str(None, Some((0.0, 9.0)), false), "0 / 9");
        assert_eq!(aspect_ratio_str(None, Some((16.0, 0.0)), false), "16 / 0");
        assert_eq!(aspect_ratio_str(None, Some((0.0, 1.0)), true), "auto 0 / 1");
    }

    #[test]
    fn drop_shadow_filter_color_first_serialization() {
        // kc5r100 刀 β P07：计算值串化 color 前置（上游 Chrome 形，random-computed
        // `drop-shadow(rgb(0, 0, 0) 3px 6px 9px)` 等值断言钉面）。
        use zero_css_parser::values::ColorValue;
        let f = FilterComputedValue::DropShadow(3.0, 6.0, 9.0, ColorValue::CurrentColor);
        let element = ColorValue::Rgba(0, 0, 0, 255);
        assert_eq!(
            filter_function_to_css(&f, &element),
            "drop-shadow(rgb(0, 0, 0) 3px 6px 9px)"
        );
    }

    #[test]
    fn abs_nonneg_terms_collapse_negative_bails() {
        // hypot(A) 单参形 parse 塌缩为 Abs（css-parser）：abs(0% + 772.333px)
        // → calc(0% + 772.333px)（hypot-pow-sqrt-computed 配对驱动）。
        assert_eq!(
            calc_computed_to_css(
                &CalcExpr::UnaryOp(UnaryMathOp::Abs, Box::new(add(pct(0.0), px(772.333)))),
                16.0,
                None
            ),
            Some("calc(0% + 772.333px)".to_string())
        );
        // 含负项 |Σ| ≠ Σ → fail-closed None。
        assert_eq!(
            calc_computed_to_css(
                &CalcExpr::UnaryOp(UnaryMathOp::Abs, Box::new(add(px(10.0), pct(-30.0)))),
                16.0,
                None
            ),
            None
        );
    }
}

#[cfg(test)]
mod k324_font_size_adjust_serialize_tests {
    //! 刀 k324：font-size-adjust computed 条件裸串化（css-fonts-5
    //! #font-size-adjust-prop 单值形默认 basis ex-height，串化省略默认 metric）。
    //! oracle 取自 tests/wpt-runner/wpt-data/css/css-fonts/parsing/
    //! font-size-adjust-computed.html 钉形：`ex-height 0.5` → `0.5`（注释
    //! 「default basis 'ex-height' omitted from serialization」）、`cap-height 0.8`
    //! 保前缀。结构体 metric 槽不动（渲染消费 None→ExHeight 同默认）。

    use super::font_size_adjust_to_css;
    use zero_style_system::{FontSizeAdjustBasis, FontSizeAdjustMetric, FontSizeAdjustValue};

    #[test]
    fn default_metric_elided_non_default_kept() {
        // 单值形（metric 省略）与显式 ex-height 同串——默认 basis 不出现。
        let bare = FontSizeAdjustValue::Adjust {
            metric: None,
            basis: FontSizeAdjustBasis::Number(0.5),
        };
        let ex = FontSizeAdjustValue::Adjust {
            metric: Some(FontSizeAdjustMetric::ExHeight),
            basis: FontSizeAdjustBasis::Number(0.5),
        };
        assert_eq!(font_size_adjust_to_css(&bare), "0.5");
        assert_eq!(font_size_adjust_to_css(&ex), "0.5");
        // 非默认 metric 保前缀（语料 `cap-height 0.8` 钉面）。
        let cap = FontSizeAdjustValue::Adjust {
            metric: Some(FontSizeAdjustMetric::CapHeight),
            basis: FontSizeAdjustBasis::Number(0.8),
        };
        assert_eq!(font_size_adjust_to_css(&cap), "cap-height 0.8");
        let ic = FontSizeAdjustValue::Adjust {
            metric: Some(FontSizeAdjustMetric::IcWidth),
            basis: FontSizeAdjustBasis::Number(1.0),
        };
        assert_eq!(font_size_adjust_to_css(&ic), "ic-width 1");
    }

    #[test]
    fn from_font_and_none_forms_unchanged() {
        // from-font（未解析字体度量时）与 none 形零漂移。
        let from_font = FontSizeAdjustValue::Adjust {
            metric: None,
            basis: FontSizeAdjustBasis::FromFont,
        };
        assert_eq!(font_size_adjust_to_css(&from_font), "from-font");
        assert_eq!(font_size_adjust_to_css(&FontSizeAdjustValue::None), "none");
    }
}

#[cfg(test)]
mod g42_gradient_computed_serialize_tests {
    //! css-images-4 §serializing-gradients computed 通道串化（g42，driving:
    //! gradient-interpolation-method-computed 881F 面）。oracle 全部取自
    //! tests/wpt-runner/wpt-data/css/css-images/parsing/gradient-interpolation-
    //! method-computed.html 期望表：linear 角词序保真（`to right bottom` 不重排）、
    //! radial size 单位归一（`40em`→`640px`）、位置模型化（`at right center`→
    //! `at 100% 50%`、`at left 10px top 50em`→`at 10px 800px`）、`color()` 站保真、
    //! 方法冗省（legacy 站 srgb / 预定义站 oklab）、xyz→xyz-d65 别名、shorter hue
    //! 缺省省略。

    use super::{conic_gradient_to_css, linear_gradient_to_css, radial_gradient_to_css};
    use zero_css_parser::values::{ColorValue, GradientValue, parse_gradient};

    /// 语料 driver：parse → 型别派发 → computed 串化（font_size 16px 基准，
    /// element_color 占位——语料站无 currentcolor/相对色，不经该路径）。
    fn computed_gradient(input: &str) -> String {
        let ec = ColorValue::Rgba(0, 0, 0, 255);
        match parse_gradient(input).expect("input must parse") {
            GradientValue::Linear(g) => linear_gradient_to_css(&g, &ec, 16.0),
            GradientValue::Radial(g) => radial_gradient_to_css(&g, &ec, 16.0),
            GradientValue::Conic(g) => conic_gradient_to_css(&g, &ec, 16.0),
        }
    }

    #[test]
    fn g48_position_computed_keyword_folding() {
        // g48：`at` 位置 computed 折算（oracle:
        // gradient-position-computed.html）——1 值缺省轴补 center（`10%` →
        // `10% 50%`）、裸垂直关键字轴向归位（`top` → `50% 0%`）、4 值缘偏移对
        // right/bottom 100−x 折算（`right 30% top 60px` → `70% 60px`）、缺省
        // center-center 省略 at 段。
        assert_eq!(
            computed_gradient("radial-gradient(at 10%, red, blue)"),
            "radial-gradient(at 10% 50%, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("radial-gradient(at top, red, blue)"),
            "radial-gradient(at 50% 0%, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("radial-gradient(at 40px top, red, blue)"),
            "radial-gradient(at 40px 0%, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("radial-gradient(at right 30% top 60px, red, blue)"),
            "radial-gradient(at 70% 60px, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("radial-gradient(at bottom 10% right 20%, red, blue)"),
            "radial-gradient(at 80% 90%, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("radial-gradient(at center, red, blue)"),
            "radial-gradient(rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        // conic 同面：双裸关键字换轴重排后折算（`top left` → `0% 0%`）。
        assert_eq!(
            computed_gradient("conic-gradient(at top left, red, blue)"),
            "conic-gradient(at 0% 0%, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("conic-gradient(at bottom, red, blue)"),
            "conic-gradient(at 50% 100%, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
    }

    #[test]
    fn linear_head_passthrough_and_stops() {
        // specifiers oracle：角度与角词序 as-written；legacy 站 computed → rgb()。
        assert_eq!(
            computed_gradient("linear-gradient(30deg, red, blue)"),
            "linear-gradient(30deg, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("linear-gradient(to right bottom, red, blue)"),
            "linear-gradient(to right bottom, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        // `color()` 预定义站保真（css-color-4 §9.1 computed 不坍缩 legacy rgb）。
        assert_eq!(
            computed_gradient("linear-gradient(30deg, color(srgb 1 0 0), blue)"),
            "linear-gradient(30deg, color(srgb 1 0 0), rgb(0, 0, 255))"
        );
        // 角词序保真 + color() 站。
        assert_eq!(
            computed_gradient("linear-gradient(to right bottom, color(srgb 1 0 0), blue)"),
            "linear-gradient(to right bottom, color(srgb 1 0 0), rgb(0, 0, 255))"
        );
    }

    #[test]
    fn linear_method_attachment_and_redundancy() {
        // 方法附着头后（`in` 后置空格附着）；lab 恒非缺省。
        assert_eq!(
            computed_gradient("linear-gradient(in lab, red, blue)"),
            "linear-gradient(in lab, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("linear-gradient(30deg in oklab, red, blue)"),
            "linear-gradient(30deg in oklab, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("linear-gradient(to right bottom in srgb-linear, red, blue)"),
            "linear-gradient(to right bottom in srgb-linear, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        // 冗省：legacy 站 `in srgb` 省略 / 预定义站 `in oklab` 省略 / 预定义站
        // `in srgb` 非缺省保留。
        assert_eq!(
            computed_gradient("linear-gradient(in srgb, red, blue)"),
            "linear-gradient(rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("linear-gradient(30deg in srgb, red, blue)"),
            "linear-gradient(30deg, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("linear-gradient(in oklab, color(srgb 1 0 0), blue)"),
            "linear-gradient(color(srgb 1 0 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("linear-gradient(in srgb, color(srgb 1 0 0), blue)"),
            "linear-gradient(in srgb, color(srgb 1 0 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("linear-gradient(30deg in oklab, color(srgb 1 0 0), blue)"),
            "linear-gradient(30deg, color(srgb 1 0 0), rgb(0, 0, 255))"
        );
    }

    #[test]
    fn linear_method_canonical_forms() {
        // xyz 别名展开；hsl 模型身份保留；shorter hue 缺省省略 / longer 保留。
        assert_eq!(
            computed_gradient("linear-gradient(in xyz, red, blue)"),
            "linear-gradient(in xyz-d65, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("linear-gradient(in hsl, red, blue)"),
            "linear-gradient(in hsl, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("linear-gradient(in hsl shorter hue, red, blue)"),
            "linear-gradient(in hsl, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("linear-gradient(in hsl longer hue, red, blue)"),
            "linear-gradient(in hsl longer hue, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("linear-gradient(in hwb increasing hue, red, blue)"),
            "linear-gradient(in hwb increasing hue, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
    }

    #[test]
    fn radial_size_unit_resolution_and_position_model() {
        // size-only 纯长度；ellipse 双长度省略形状 + em 归一（16px 基准 40em=640px）。
        assert_eq!(
            computed_gradient("radial-gradient(50px, red, blue)"),
            "radial-gradient(50px, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("radial-gradient(ellipse 50% 40em, red, blue)"),
            "radial-gradient(50% 640px, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        // 位置模型化：关键字对 → %；4-token 缘偏移对关键字剥离 + em 归一。
        assert_eq!(
            computed_gradient("radial-gradient(at right center, color(srgb 1 0 0), blue)"),
            "radial-gradient(at 100% 50%, color(srgb 1 0 0), rgb(0, 0, 255))"
        );
        // 方法附着与冗省（size-only 头 + method 组合）。
        assert_eq!(
            computed_gradient("radial-gradient(50px in lab, red, blue)"),
            "radial-gradient(50px in lab, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("radial-gradient(50px in srgb, red, blue)"),
            "radial-gradient(50px, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("radial-gradient(50px in oklab, color(srgb 1 0 0), blue)"),
            "radial-gradient(50px, color(srgb 1 0 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("radial-gradient(in oklab, color(srgb 1 0 0), blue)"),
            "radial-gradient(color(srgb 1 0 0), rgb(0, 0, 255))"
        );
    }

    #[test]
    fn conic_from_angle_and_position_pairs() {
        // from 角度保真；4-token 位对模型化（关键字剥离 + em 归一）。
        assert_eq!(
            computed_gradient("conic-gradient(from 30deg, red, blue)"),
            "conic-gradient(from 30deg, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("conic-gradient(at left 10px top 50em, red, blue)"),
            "conic-gradient(at 10px 800px, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("conic-gradient(from 30deg in srgb-linear, red, blue)"),
            "conic-gradient(from 30deg in srgb-linear, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("conic-gradient(in oklab, color(srgb 1 0 0), blue)"),
            "conic-gradient(color(srgb 1 0 0), rgb(0, 0, 255))"
        );
        // 无配置纯站形不发射缺省 from/at。
        assert_eq!(
            computed_gradient("conic-gradient(red, blue)"),
            "conic-gradient(rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        // 缺省形省略（R2751 getComputedStyle 口径）：`from 0deg` / `at center`。
        assert_eq!(
            computed_gradient("conic-gradient(from 0deg, red, blue)"),
            "conic-gradient(rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("radial-gradient(at center, red, blue)"),
            "radial-gradient(rgb(255, 0, 0), rgb(0, 0, 255))"
        );
    }

    #[test]
    fn radial_legacy_config_forms_r2751_parity() {
        // part04 getComputedStyle 既有 oracle 形（g42 computed 头 helper 与模型
        // 路径同口径）：关键字 size 保形、circle 附非缺省位、circle 半径、
        // farthest-side 关键字。
        assert_eq!(
            computed_gradient("radial-gradient(farthest-side, red, blue)"),
            "radial-gradient(farthest-side, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        assert_eq!(
            computed_gradient("radial-gradient(circle at 25% 40%, red, blue)"),
            "radial-gradient(circle at 25% 40%, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
        // circle + 显式半径 → 半径（ending shape 由单长度隐含，`circle` 缺省省略，
        // 与 parse 期 canonicalize_radial_head / part04 computed oracle 同口径）。
        assert_eq!(
            computed_gradient("radial-gradient(circle 50px, red, blue)"),
            "radial-gradient(50px, rgb(255, 0, 0), rgb(0, 0, 255))"
        );
    }
}

#[cfg(test)]
mod g47_position_computed_fold_tests {
    //! `<position>` 缘偏移对 computed 折算（g47，driving: object-position-computed
    //! 3F 面）。oracle 取自 tests/wpt-runner/wpt-data/css/css-images/parsing/
    //! object-position-computed.html：双缘偏移对 right/bottom 缘按 100−x 折算
    //!（% 数值化、px 保 calc 形），left/top 缘偏移原样。

    use super::bg_position_layer_to_css;
    use zero_css_parser::values::BackgroundEdge;
    use zero_style_system::BackgroundPositionComputedValue as P;

    fn two(h: P, v: P) -> P {
        P::TwoValue(Box::new(h), Box::new(v))
    }

    #[test]
    fn right_bottom_percent_folds_numerically() {
        // `right 30% top 60px` → `70% 60px`；`right 20% bottom 10%` → `80% 90%`。
        assert_eq!(
            bg_position_layer_to_css(
                &two(
                    P::EdgeOffset(BackgroundEdge::Right, Box::new(P::Percent(30.0))),
                    P::EdgeOffset(BackgroundEdge::Top, Box::new(P::Length(60.0))),
                ),
                16.0
            ),
            "70% 60px"
        );
        assert_eq!(
            bg_position_layer_to_css(
                &two(
                    P::EdgeOffset(BackgroundEdge::Right, Box::new(P::Percent(20.0))),
                    P::EdgeOffset(BackgroundEdge::Bottom, Box::new(P::Percent(10.0))),
                ),
                16.0
            ),
            "80% 90%"
        );
    }

    #[test]
    fn right_bottom_px_folds_to_calc() {
        // `right 20px bottom 10px` → `calc(100% - 20px) calc(100% - 10px)`。
        assert_eq!(
            bg_position_layer_to_css(
                &two(
                    P::EdgeOffset(BackgroundEdge::Right, Box::new(P::Length(20.0))),
                    P::EdgeOffset(BackgroundEdge::Bottom, Box::new(P::Length(10.0))),
                ),
                16.0
            ),
            "calc(100% - 20px) calc(100% - 10px)"
        );
    }

    #[test]
    fn negative_offset_folds_to_addition_calc() {
        // 负偏移翻转加法形：`top 17px right -18px` → `calc(100% + 18px) 17px`
        //（css-backgrounds/parsing/background-position-computed 案钉，bg 面同
        // 一折算模型）。
        assert_eq!(
            bg_position_layer_to_css(
                &two(
                    P::EdgeOffset(BackgroundEdge::Right, Box::new(P::Length(-18.0))),
                    P::EdgeOffset(BackgroundEdge::Top, Box::new(P::Length(17.0))),
                ),
                16.0
            ),
            "calc(100% + 18px) 17px"
        );
    }

    #[test]
    fn left_top_edges_keep_offset() {
        // left/top 缘 = 偏移本身；单 EdgeOffset 顶层（单轴对形）同折算口径。
        assert_eq!(
            bg_position_layer_to_css(&P::EdgeOffset(BackgroundEdge::Left, Box::new(P::Length(5.0))), 16.0),
            "5px 50%"
        );
        assert_eq!(
            bg_position_layer_to_css(&P::EdgeOffset(BackgroundEdge::Top, Box::new(P::Percent(25.0))), 16.0),
            "50% 25%"
        );
    }
}

#[cfg(test)]
mod g45_image_set_computed_serialize_tests {
    //! image-set() computed 串化（g45，driving: image-set-computed 36F 面）。
    //! oracle 全部取自 tests/wpt-runner/wpt-data/css/css-images/image-set/
    //! image-set-computed.sub.html 期望表：分辨率全归一 dppx（`1x`→`1dppx`、
    //! `48dpi`→`0.5dppx`、`2400dpcm`→`63.5dppx`——css-values-4 §6.4 ×2.54/96
    //! 仓库既定约定）、url 引号化、字符串图像 url 化、渐变站 computed rgb()、
    //! type() 重引号置后、`-webkit-` 别名 parse 期剥除。

    use super::image_set_to_css;
    use zero_css_parser::values::{BackgroundImageValue, ColorValue, parse_background_image};

    fn computed_image_set(input: &str) -> String {
        let ec = ColorValue::Rgba(0, 0, 0, 255);
        match parse_background_image(input).expect("input must parse") {
            BackgroundImageValue::ImageSet(is) => image_set_to_css(&is, &ec, 16.0),
            _ => panic!("not image-set: {input}"),
        }
    }

    #[test]
    fn resolution_normalizes_to_dppx() {
        // 1x/2x/3.5x → dppx 恒等值；dpi ÷96；dpcm ×2.54/96（语料 oracle 形）。
        assert_eq!(
            computed_image_set("image-set(url(http://{{host}}/example.png) 1x)"),
            "image-set(url(\"http://{{host}}/example.png\") 1dppx)"
        );
        assert_eq!(
            computed_image_set("image-set(url(http://{{host}}/example.png) 48dpi)"),
            "image-set(url(\"http://{{host}}/example.png\") 0.5dppx)"
        );
        assert_eq!(
            computed_image_set(
                "image-set(url(http://{{host}}/example.png) 2400dpcm, 'http://{{host}}/example.png' 2x)"
            ),
            "image-set(url(\"http://{{host}}/example.png\") 63.5dppx, url(\"http://{{host}}/example.png\") 2dppx)"
        );
        assert_eq!(
            computed_image_set(
                "image-set('http://{{host}}/example.jpeg' 240dpi, url(http://{{host}}/example.png) 3.5x)"
            ),
            "image-set(url(\"http://{{host}}/example.jpeg\") 2.5dppx, url(\"http://{{host}}/example.png\") 3.5dppx)"
        );
        // 已 dppx 形恒等回放。
        assert_eq!(
            computed_image_set("image-set(url(\"http://{{host}}/example.png\") 1dppx)"),
            "image-set(url(\"http://{{host}}/example.png\") 1dppx)"
        );
    }

    #[test]
    fn gradient_and_type_and_webkit_alias() {
        // 渐变选项：computed 站 rgb() 展开（g42 computed 串化复用）。
        assert_eq!(
            computed_image_set("image-set(linear-gradient(black, white) 1x)"),
            "image-set(linear-gradient(rgb(0, 0, 0), rgb(255, 255, 255)) 1dppx)"
        );
        // type()：重引号双引号 + 置分辨率后。
        assert_eq!(
            computed_image_set("image-set(url(http://{{host}}/example.png) 1x type('image/png'))"),
            "image-set(url(\"http://{{host}}/example.png\") 1dppx type(\"image/png\"))"
        );
        // `-webkit-` 别名：parse 期剥除，computed 恒标准形。
        assert_eq!(
            computed_image_set("-webkit-image-set(url(http://{{host}}/example.png) 1x)"),
            "image-set(url(\"http://{{host}}/example.png\") 1dppx)"
        );
    }

    #[test]
    fn negative_calc_resolution_clamps_to_zero() {
        // g46：负分辨率计算值钳 0（css-values-4 §6.4 无负 <resolution>；WPT
        // image-set-computed oracle `calc(-1 * 1x)` → `0dppx`）。
        assert_eq!(
            computed_image_set("image-set(url(http://{{host}}/example.png) calc(-1 * 1x))"),
            "image-set(url(\"http://{{host}}/example.png\") 0dppx)"
        );
        // canonical 存储形（`calc(-1dppx)`，g46 保族重写后回读可解析）同钳 0。
        assert_eq!(
            computed_image_set("image-set(url(\"http://{{host}}/example.png\") calc(-1dppx))"),
            "image-set(url(\"http://{{host}}/example.png\") 0dppx)"
        );
    }
}

#[cfg(test)]
mod g46_content_image_set_tests {
    //! content×image-set 支持门与 computed 串化（g46，driving: image-set-computed
    //! content 2F）。oracle 取自 image-set-computed.sub.html:66。

    use super::content_to_css;
    use zero_css_parser::values::ColorValue;
    use zero_css_parser::values::{parse_content, parse_extended_visual::parse_image_set_value};
    use zero_style_system::property::types::ContentComputedValue;

    #[test]
    fn content_image_set_computed_serializes() {
        let is = parse_image_set_value(
            "image-set(url('http://{{host}}/example.png') 192dpi, linear-gradient(black, white) 1x)",
        )
        .expect("content image-set must parse");
        let computed = content_to_css(
            &ContentComputedValue::ImageSet(is),
            &ColorValue::Rgba(0, 0, 0, 255),
            16.0,
        );
        assert_eq!(
            computed,
            "image-set(url(\"http://{{host}}/example.png\") 2dppx, linear-gradient(rgb(0, 0, 0), rgb(255, 255, 255)) 1dppx)"
        );
        // parse_content 与单实现点同源（支持门即此臂）。
        assert!(matches!(
            parse_content("image-set(url(a.png) 1x)"),
            Some(zero_css_parser::values::ContentValue::ImageSet(_))
        ));
    }
}

#[cfg(test)]
mod rule_list_computed_tests {
    //! css-gaps-1 computed 值域钉（wptfyi-css 刀 C）：静态 computed repeat 结构
    //! 保形 + 列表项/row 单值 px 取整、column 单值小数保形。driving:
    //! gap-decorations-{width,color}-computed 解析页（保形）+
    //! rule-{width,color}-interpolation-{repeaters,multiple-values} 页字面量（取整）。

    use super::{rule_color_list_to_gcs_computed, rule_width_list_to_gcs_computed};
    use zero_css_parser::values::{ColorValue, parse_rule_color_list, parse_rule_width_list};

    #[test]
    fn repeat_preserves_structure_in_computed() {
        let segs = parse_rule_width_list("10px, repeat(2, 20px, 20px), 20px").expect("parse");
        assert_eq!(
            rule_width_list_to_gcs_computed(&segs, 16.0, true),
            "10px, repeat(2, 20px, 20px), 20px",
            "有限 repeat 静态 computed 保形（解析页钉）"
        );
        let auto = parse_rule_width_list("repeat(auto, 20px, 20px)").expect("parse");
        assert_eq!(
            rule_width_list_to_gcs_computed(&auto, 16.0, false),
            "repeat(auto, 20px, 20px)",
            "auto 保形不展开"
        );
    }

    #[test]
    fn list_items_truncate_px() {
        let segs = parse_rule_width_list("7.5px, 22.5px, 30px").expect("parse");
        assert_eq!(
            rule_width_list_to_gcs_computed(&segs, 16.0, false),
            "7px, 22px, 30px",
            "列表项 px 取整"
        );
    }

    #[test]
    fn single_value_row_truncates_column_preserves() {
        let segs = parse_rule_width_list("22.5px").expect("parse");
        assert_eq!(
            rule_width_list_to_gcs_computed(&segs, 16.0, true),
            "22px",
            "row 单值取整"
        );
        assert_eq!(
            rule_width_list_to_gcs_computed(&segs, 16.0, false),
            "22.5px",
            "column 单值小数保形（multicol 铁锚）"
        );
    }

    #[test]
    fn color_repeat_preserves_structure() {
        let segs = parse_rule_color_list("red, repeat(2, black, black), blue").expect("parse");
        assert_eq!(
            rule_color_list_to_gcs_computed(&segs, &ColorValue::Rgba(0, 0, 0, 255)),
            "rgb(255, 0, 0), repeat(2, rgb(0, 0, 0), rgb(0, 0, 0)), rgb(0, 0, 255)",
            "静态 computed repeat 保形（解析页钉）"
        );
    }
}

#[cfg(test)]
mod rule_inset_gcs_serialization_tests {
    //! wptfyi-css css-gaps 刀 D（css-gaps-1 §inset）：rule-inset 槽 gCS computed
    //! 串化与简写重组钉面（语料 rule-inset-computed / valid 页 oracle 形）。

    use super::{rule_inset_component_to_gcs_computed, rule_inset_pair_recomb_to_gcs, rule_inset_quad_recomb_to_gcs};
    use zero_css_parser::values::{LengthValue, RuleInsetComponent};

    #[test]
    fn component_computed_resolves_relative_units() {
        // computed 页钉（font 40px）：em 解析 px、% 保形、calc 纯 px 求值、
        // overlap-join 保关键字。
        assert_eq!(
            rule_inset_component_to_gcs_computed(&RuleInsetComponent::Length(LengthValue::Em(0.5)), 40.0),
            "20px"
        );
        assert_eq!(
            rule_inset_component_to_gcs_computed(&RuleInsetComponent::Length(LengthValue::Percentage(5.0)), 16.0),
            "5%"
        );
        assert_eq!(
            rule_inset_component_to_gcs_computed(&RuleInsetComponent::Length(LengthValue::Px(10.0)), 16.0),
            "10px"
        );
        assert_eq!(
            rule_inset_component_to_gcs_computed(&RuleInsetComponent::OverlapJoin, 16.0),
            "overlap-join"
        );
    }

    #[test]
    fn quad_recomb_collapses_all_equal_and_keeps_full_form() {
        let px = |v: f64| RuleInsetComponent::Length(LengthValue::Px(v));
        // 全等塌缩（valid 页 `-20px` → `-20px`、全 keyword → `overlap-join`）。
        let oj = RuleInsetComponent::OverlapJoin;
        assert_eq!(
            rule_inset_quad_recomb_to_gcs(&px(-20.0), &px(-20.0), &px(-20.0), &px(-20.0), 16.0),
            "-20px"
        );
        assert_eq!(rule_inset_quad_recomb_to_gcs(&oj, &oj, &oj, &oj, 16.0), "overlap-join");
        // 侧内等值不折叠（valid 页 `10px / 20px` → `10px 10px / 20px 20px`）。
        assert_eq!(
            rule_inset_quad_recomb_to_gcs(&px(10.0), &px(10.0), &px(20.0), &px(20.0), 16.0),
            "10px 10px / 20px 20px"
        );
        // 全形（`10px 20px` → `10px 20px / 10px 20px`）。
        assert_eq!(
            rule_inset_quad_recomb_to_gcs(&px(10.0), &px(20.0), &px(10.0), &px(20.0), 16.0),
            "10px 20px / 10px 20px"
        );
    }

    #[test]
    fn pair_recomb_collapses_equal_pair() {
        let px = |v: f64| RuleInsetComponent::Length(LengthValue::Px(v));
        assert_eq!(rule_inset_pair_recomb_to_gcs(&px(10.0), &px(10.0), 16.0), "10px");
        assert_eq!(rule_inset_pair_recomb_to_gcs(&px(10.0), &px(20.0), 16.0), "10px 20px");
    }

    #[test]
    fn rule_inset_full_shorthand_cross_axis_equality() {
        // bidirectional-shorthands 页钉（target1/target2）：全值简写 `rule-inset`
        // gCS 跨轴等值模型——column/row 四槽重组全等 → 该值（全等塌缩保形），
        // col≠row → 空串（不能从 longhand 重组）。
        use super::serialize_computed_property;
        use zero_style_system::property::ComputedStyle;
        let px = |v: f64| RuleInsetComponent::Length(LengthValue::Px(v));
        let mut st = ComputedStyle::default();
        // target1：col = row = (10,5,10,5) → `10px 5px / 10px 5px`。
        st.column_rule_inset_cap_start = px(10.0);
        st.column_rule_inset_cap_end = px(5.0);
        st.column_rule_inset_junction_start = px(10.0);
        st.column_rule_inset_junction_end = px(5.0);
        st.row_rule_inset_cap_start = px(10.0);
        st.row_rule_inset_cap_end = px(5.0);
        st.row_rule_inset_junction_start = px(10.0);
        st.row_rule_inset_junction_end = px(5.0);
        assert_eq!(serialize_computed_property(&st, "rule-inset"), "10px 5px / 10px 5px");
        // target2：col=(5,15,25,35) ≠ row=(10,20,30,40) → `''`。
        st.column_rule_inset_cap_start = px(5.0);
        st.column_rule_inset_cap_end = px(15.0);
        st.column_rule_inset_junction_start = px(25.0);
        st.column_rule_inset_junction_end = px(35.0);
        st.row_rule_inset_cap_start = px(10.0);
        st.row_rule_inset_cap_end = px(20.0);
        st.row_rule_inset_junction_start = px(30.0);
        st.row_rule_inset_junction_end = px(40.0);
        assert_eq!(serialize_computed_property(&st, "rule-inset"), "");
        // 全 8 槽等值 → 单值塌缩。
        let mut st = ComputedStyle::default();
        st.column_rule_inset_cap_start = px(10.0);
        st.column_rule_inset_cap_end = px(10.0);
        st.column_rule_inset_junction_start = px(10.0);
        st.column_rule_inset_junction_end = px(10.0);
        st.row_rule_inset_cap_start = px(10.0);
        st.row_rule_inset_cap_end = px(10.0);
        st.row_rule_inset_junction_start = px(10.0);
        st.row_rule_inset_junction_end = px(10.0);
        assert_eq!(serialize_computed_property(&st, "rule-inset"), "10px");
    }
}

#[cfg(test)]
mod k239_transform_matrix_gcs_tests {
    //! k239 gCS transform matrix 串化钉面（wptfyi-css calc-angle-values /
    //! calc-infinity-nan-computed helper oracle 形：matrix 壳分量 approx equals）。

    use super::transform_matrix_to_css;
    use zero_css_parser::values::TransformFunction;

    #[test]
    fn none_and_identity_and_translate() {
        // none 恒等；translate(10px, 20px) 平移分量直入 e/f（WPT helper 页基础形）。
        assert_eq!(
            transform_matrix_to_css(&zero_css_parser::values::TransformValue::None),
            "none"
        );
        let lst = |fs: Vec<TransformFunction>| zero_css_parser::values::TransformValue::List(fs);
        assert_eq!(
            transform_matrix_to_css(&lst(vec![TransformFunction::Translate(10.0, 20.0)])),
            "matrix(1, 0, 0, 1, 10, 20)"
        );
        // rotate(0deg) = 单位旋转。
        assert_eq!(
            transform_matrix_to_css(&lst(vec![TransformFunction::Rotate(0.0)])),
            "matrix(1, 0, 0, 1, 0, 0)"
        );
    }

    #[test]
    fn skew_angle_canonical_quantized_matrix_face() {
        // k239 补面：matrix face 三角输入经 css_quant（format_num 6 位往返）与
        // 插值咨询串同角——store 全精度角 1002.6761414789406°（skewX(17.5rad) 经
        // 57.29577951308232 转 deg）与 consult 量化角 1002.68° 在 tan/sec²≈21 放大
        // 下差 1.4e-3 越 roundNumbers(2) 比较边界（r2 电池 transf skew 12 P2F 根因：
        // 静态 tan(17.5rad)=-4.445981 vs 升形 tan(1002.68deg)=-4.444583）。
        let tv = zero_css_parser::values::parse_transform("skew(1002.6761414789406deg)").expect("parse deg");
        let fns = match &tv {
            zero_css_parser::values::TransformValue::List(f) => f.as_slice(),
            _ => unreachable!("skew parses to list"),
        };
        let m = super::transform_list_matrix_2d(fns).expect("2d");
        let expect_c = (1002.68f64).to_radians().tan();
        assert_eq!(m[2], expect_c, "c = tan(quantized canonical deg)");
        let tv2 = zero_css_parser::values::parse_transform("skewX(17.5rad)").expect("parse rad");
        let fns2 = match &tv2 {
            zero_css_parser::values::TransformValue::List(f) => f.as_slice(),
            _ => unreachable!("skewX parses to list"),
        };
        let m2 = super::transform_list_matrix_2d(fns2).expect("2d rad");
        assert_eq!(m2[2], expect_c, "rad 声明量化后同角同 tan");
    }

    #[test]
    fn rotate_quarter_precision_and_scale() {
        // rotate(90deg)：cos/sin f64 误差在 1e-16 量级（helper epsilon 1e-4 面内）。
        let lst = |fs: Vec<TransformFunction>| zero_css_parser::values::TransformValue::List(fs);
        let s = transform_matrix_to_css(&lst(vec![TransformFunction::Rotate(90.0)]));
        let inner = s
            .strip_prefix("matrix(")
            .and_then(|r| r.strip_suffix(')'))
            .expect("matrix shell");
        let parts: Vec<f64> = inner.split(", ").map(|p| p.parse::<f64>().expect("number")).collect();
        assert_eq!(parts.len(), 6);
        assert!((parts[0] - 0.0).abs() < 1e-12, "a={}", parts[0]);
        assert!((parts[1] - 1.0).abs() < 1e-12, "b={}", parts[1]);
        assert!((parts[2] + 1.0).abs() < 1e-12, "c={}", parts[2]);
        assert!((parts[3] - 0.0).abs() < 1e-12, "d={}", parts[3]);
        // rotate(45deg) 后接 translate(5px, 0)：乘序 current*func——平移随旋转转。
        let s = transform_matrix_to_css(&lst(vec![
            TransformFunction::Rotate(45.0),
            TransformFunction::Translate(5.0, 0.0),
        ]));
        let inner = s
            .strip_prefix("matrix(")
            .and_then(|r| r.strip_suffix(')'))
            .expect("shell");
        let p: Vec<f64> = inner.split(", ").map(|x| x.parse::<f64>().unwrap()).collect();
        assert!(
            (p[4] - 5.0_f64 * (std::f64::consts::FRAC_1_SQRT_2)).abs() < 1e-12,
            "e={}",
            p[4]
        );
        assert!(
            (p[5] - 5.0_f64 * (std::f64::consts::FRAC_1_SQRT_2)).abs() < 1e-12,
            "f={}",
            p[5]
        );
    }

    #[test]
    fn nonfinite_angle_clamps_to_zero_and_pct_translate_zero() {
        // css-values-4 §10.10 transform 非有限钳 0：rotate(∞deg) == rotate(0deg)
        //（calc-infinity-nan-computed oracle）；% translate computed 级不解析 → 0。
        let lst = |fs: Vec<TransformFunction>| zero_css_parser::values::TransformValue::List(fs);
        assert_eq!(
            transform_matrix_to_css(&lst(vec![TransformFunction::Rotate(f64::INFINITY)])),
            "matrix(1, 0, 0, 1, 0, 0)"
        );
        assert_eq!(
            transform_matrix_to_css(&lst(vec![TransformFunction::Rotate(f64::NAN)])),
            "matrix(1, 0, 0, 1, 0, 0)"
        );
        assert_eq!(
            transform_matrix_to_css(&lst(vec![TransformFunction::TranslateMixed(50.0, true, 0.0, false)])),
            "matrix(1, 0, 0, 1, 0, 0)"
        );
        // Rotation around the X axis retains its full 3D matrix.
        let s = transform_matrix_to_css(&lst(vec![TransformFunction::Rotate3d(1.0, 0.0, 0.0, 45.0)]));
        let inner = s
            .strip_prefix("matrix3d(")
            .and_then(|r| r.strip_suffix(')'))
            .expect("matrix3d shell");
        let p: Vec<f64> = inner.split(", ").map(|x| x.parse::<f64>().expect("number")).collect();
        let diagonal = (45.0_f64).to_radians().cos();
        assert_eq!(p.len(), 16, "{s}");
        assert!((p[5] - diagonal).abs() < 1e-6, "M22=cos45: {}", p[5]);
        assert!((p[6] - diagonal).abs() < 1e-6, "M32=sin45: {}", p[6]);
        assert!((p[9] + diagonal).abs() < 1e-6, "M23=-sin45: {}", p[9]);
    }

    /// k38406 A2 膜钉测：含 3D 函数列表 gCS matrix face 走整列表 4×4 连乘投影
    ///（css-transforms-1 #transform-property resolved value）。函数级 2D 投影旧
    /// 口径把 `[rotateX(20), rotateX(40)]` 乘成 d=cos20·cos40=0.7198；列表级
    /// 连乘 R(20)·R(40)=R(60) 投影 d=cos60=0.5（compositing census 61F 根因）。
    #[test]
    fn gcs_matrix_face_3d_list_composes_list_level_matrix() {
        let lst = |fs: Vec<TransformFunction>| zero_css_parser::values::TransformValue::List(fs);
        let parts = |s: &str| -> Vec<f64> {
            s.strip_prefix("matrix3d(")
                .and_then(|r| r.strip_suffix(')'))
                .expect("matrix3d shell")
                .split(", ")
                .map(|p| p.parse::<f64>().expect("number"))
                .collect()
        };
        let p = parts(&transform_matrix_to_css(&lst(vec![
            TransformFunction::RotateX(20.0),
            TransformFunction::RotateX(40.0),
        ])));
        assert_eq!(p.len(), 16, "3D rotateX 列表保持 matrix3d 形: {p:?}");
        assert!(
            (p[5] - (60.0_f64).to_radians().cos()).abs() < 1e-12,
            "M22=cos(60): {}",
            p[5]
        );
        // 异轴混合列表也走列表级：R_x(20)·R_y(40) 的 M21=sin20·sin40。
        let p = parts(&transform_matrix_to_css(&lst(vec![
            TransformFunction::RotateX(20.0),
            TransformFunction::RotateY(40.0),
        ])));
        let expect_b = (20.0_f64).to_radians().sin() * (40.0_f64).to_radians().sin();
        assert!((p[1] - expect_b).abs() < 1e-5, "b=M21 列表级连乘: {}", p[1]);
        assert!((p[5] - (20.0_f64).to_radians().cos()).abs() < 1e-5, "M22: {}", p[5]);
    }

    /// k38406 X 膜钉测：奇异投影降不出可逆 2D（rotateX(90) det=cos90→0）与透视
    /// 面（w 行非恒定）保持 `matrix3d(...)` 全展开（Chromium 观测：underlying
    /// [rotateX(90deg)] add translate 序列 expected matrix3d，got matrix 26F 根因）。
    #[test]
    fn gcs_matrix_face_singular_or_perspective_keeps_matrix3d() {
        let lst = |fs: Vec<TransformFunction>| zero_css_parser::values::TransformValue::List(fs);
        // rotateX(90)：投影 (1,0,0,cos90→0) det≈6e-17 判奇异 → matrix3d 全展开
        //（m22≈0、m23=−1、m32=+1 列主序 flat 位 a6/a7/a10）。
        let s = transform_matrix_to_css(&lst(vec![TransformFunction::RotateX(90.0)]));
        let inner = s
            .strip_prefix("matrix3d(")
            .and_then(|r| r.strip_suffix(')'))
            .expect("matrix3d shell");
        let p: Vec<f64> = inner.split(", ").map(|x| x.parse::<f64>().expect("number")).collect();
        assert_eq!(p.len(), 16, "{s}");
        assert!(p[5].abs() < 1e-12, "a6=M21=cos90≈0: {}", p[5]);
        assert!((p[6] - 1.0).abs() < 1e-12, "a7=M31=sin90: {}", p[6]);
        assert!((p[9] + 1.0).abs() < 1e-12, "a10=M22=−sin90: {}", p[9]);
        // perspective：w 行非恒定 → matrix3d。
        let s = transform_matrix_to_css(&lst(vec![TransformFunction::Perspective(10.0)]));
        assert!(s.starts_with("matrix3d("), "透视面保持 3D 形: {s}");
    }

    /// k38406 零漂移钉测：R5191 可投影 matrix3d 列表新链与旧链同值
    //（transform3d-matrix3d-002 oracle：scaleZ/z 平移投影丢弃后与 ref 一致）。
    #[test]
    fn gcs_matrix_face_r5191_proactable_matrix3d_unchanged() {
        let lst = |fs: Vec<TransformFunction>| zero_css_parser::values::TransformValue::List(fs);
        let s = transform_matrix_to_css(&lst(vec![TransformFunction::Matrix3d(Box::new([
            1.0, 0.0, 0.0, 0.0, //
            0.0, 2.0, 0.0, 0.0, //
            0.0, 0.0, 3.0, 0.0, //
            4.0, 5.0, 6.0, 1.0,
        ]))]));
        let inner = s
            .strip_prefix("matrix3d(")
            .and_then(|r| r.strip_suffix(')'))
            .expect("matrix3d shell");
        let p: Vec<f64> = inner.split(", ").map(|x| x.parse::<f64>().expect("number")).collect();
        assert_eq!(
            p,
            vec![
                1.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 3.0, 0.0, 4.0, 5.0, 6.0, 1.0
            ]
        );
    }
}

#[cfg(test)]
mod quirks_mode_gcs_tests {
    //! k210b（wptfyi-dom quirks 腿回退修复）：重放通道 quirks 模式宿主端钉测——
    //! unitless border-width 三模式行为对映 WPT quirks/unitless-length 差分形
    //!（quirks=1px 收编；no-quirks/limited 拒收回落 medium=3px）。探针页
    //! quirks/zz-k210-gcs.html 同判据（判读字节随本测试锚定）。

    use super::computed_style_property_with_mode;

    // 长手形判据：quirks 简写展开（`border-width:1` 四臂 rect 展开）在
    // style-system `expand_shorthands` 严格 `parse_length` 校验处丢弃——quirks 旗标
    // 未进简写臂（渲染流域写面，wptfyi-dom s10k18x 协作挂账），本钉测只锚宿主端
    // 重放通道的 quirks 长手契约（WPT 语料 longhand 单值子测的判读基础）。
    const CSS: &str = "#test{border-style:solid;position:relative;border-top-width:1;}#ref{border-style:solid;position:relative;border-top-width:1px;}";

    /// 重放 html（`_zwMOuterHtml` 序列化形——恒无 doctype）与 shim 源流 markup
    ///（`_zwMarkup` 形——模式推导唯一输入）在此分离：`markup` 不入解析，只定模式。
    fn set_style_and_query(markup: &str) -> String {
        let html = format!(
            "<html><head><style id=style>{}</style></head><body><div id=test></div><div id=ref></div></body></html>",
            CSS
        );
        computed_style_property_with_mode(&html, "html > body > div:nth-child(1)", "border-top-width", markup)
    }

    #[test]
    fn quirks_unitless_length_accepted() {
        // 无 doctype 非空流（quirks iframe `document.write` 写入流形）→ Quirks：
        // unitless 长手 border-top-width 收编 = 1px。
        let markup = format!("<style id=style>{}</style><div id=test></div><div id=ref></div>", CSS);
        assert_eq!(set_style_and_query(&markup), "1px");
    }

    #[test]
    fn no_quirks_unitless_rejected() {
        assert_eq!(set_style_and_query("<!DOCTYPE html>"), "3px");
    }

    #[test]
    fn limited_quirks_unitless_rejected() {
        assert_eq!(
            set_style_and_query(
                "<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01 Transitional//EN\" \"http://www.w3.org/TR/html4/loose.dtd\">"
            ),
            "3px"
        );
    }

    #[test]
    fn empty_markup_about_blank_no_quirks() {
        // 空 markup = about:blank 语义 → NoQuirks（strict），与 k210 旧行为一致。
        assert_eq!(set_style_and_query(""), "3px");
    }
}

// ── 刀 STRETCH-FUNC (k376)：stretch() 计算值串化钉测 ────────────────────
// 期望形取 css-sizing/parsing/stretch-function.html 计算值四锚（target
// font-size:20px）：px 词面 echo、% 保留、% 涉 calc 保形、纯静态 calc
// font-relative 解析折叠；内参解析失败防御 echo（写门已裁面）。
#[cfg(test)]
mod k376_stretch_computed_serialize_tests {
    use super::stretch_computed_to_css;

    #[test]
    fn page_anchor_forms() {
        assert_eq!(stretch_computed_to_css("10px", 20.0), "stretch(10px)");
        assert_eq!(stretch_computed_to_css("20%", 20.0), "stretch(20%)");
        assert_eq!(
            stretch_computed_to_css("calc(10% + 40px)", 20.0),
            "stretch(calc(10% + 40px))"
        );
        // em font-relative 解析折叠（0.5em@20px → calc 纯 px 折 20px）。
        assert_eq!(stretch_computed_to_css("calc(10px + 0.5em)", 20.0), "stretch(20px)");
    }

    #[test]
    fn defensive_echo_on_parse_failure() {
        assert_eq!(stretch_computed_to_css("nonsense", 16.0), "stretch(nonsense)");
    }
}

/// 刀k383⑭（wptfyi-css，2026-12-16）：gCS display 串棱消费钉测——grid-lanes 域
/// 值 gCS 回读原词（css-grid-3 §grid-lanes-containers，WPT tentative
/// display-computed 6 canon 键锚），非 lanes 域走枚举 canonical 视图不变。
/// 块化（float/position 触发）已在 style-system cascade 期完成，此处纯消费。
#[cfg(test)]
mod k38314_display_lanes_gcs_tests {
    use super::serialize_computed_property;
    use zero_css_parser::values::DisplayValue;
    use zero_style_system::ComputedStyle;

    #[test]
    fn lanes_string_takes_precedence_over_enum_view() {
        let mut st = ComputedStyle::default();
        st.display = DisplayValue::Grid;
        st.display_lanes_canonical = Some("grid-lanes".into());
        assert_eq!(serialize_computed_property(&st, "display"), "grid-lanes");

        st.display_lanes_canonical = Some("inline-grid-lanes".into());
        assert_eq!(serialize_computed_property(&st, "display"), "inline-grid-lanes");

        st.display_lanes_canonical = Some("inline grid-lanes".into());
        assert_eq!(serialize_computed_property(&st, "display"), "inline grid-lanes");

        // 块化后的串棱形态（cascade 期同步块化产物）。
        st.display_lanes_canonical = Some("grid-lanes".into());
        assert_eq!(serialize_computed_property(&st, "display"), "grid-lanes");
    }

    #[test]
    fn non_lanes_falls_back_to_enum_canonical() {
        // 串棱 None（非 lanes 域）：既有枚举视图零漂移。
        let mut st = ComputedStyle::default();
        st.display = DisplayValue::InlineTable;
        assert_eq!(serialize_computed_property(&st, "display"), "inline-table");

        st.display = DisplayValue::Canonical("block ruby".into());
        assert_eq!(serialize_computed_property(&st, "display"), "block ruby");

        st.display = DisplayValue::Grid;
        assert_eq!(serialize_computed_property(&st, "display"), "grid");
    }
}

#[cfg(test)]
mod k38351_keyword_extras_gcs_tests {
    //! 刀 k38351 钉测：keyword_extras 通用槽位 gCS 串化往返（apply 求值臂落槽
    //! →公共读面 echo；缺席回各属性 initial 关键字；canonical 规范拼写）。
    //! 文法表层钉见 style-system/property/keyword_extras.rs。

    use super::serialize_computed_property;
    use zero_style_system::ComputedStyle;
    use zero_style_system::property::apply::apply_property_value;

    #[test]
    fn applied_value_round_trips_and_absent_falls_to_initial() {
        let mut st = ComputedStyle::default();
        // 落槽值 echo canonical 串。
        assert!(apply_property_value(&mut st, "text-underline-position", "left under"));
        assert_eq!(
            serialize_computed_property(&st, "text-underline-position"),
            "under left"
        );
        assert!(apply_property_value(&mut st, "dominant-baseline", "Middle"));
        assert_eq!(serialize_computed_property(&st, "dominant-baseline"), "middle");
        // canonical 规范拼写（filter-effects-1 大小写敏感关键字）。
        assert!(apply_property_value(&mut st, "color-interpolation-filters", "srgb"));
        assert_eq!(serialize_computed_property(&st, "color-interpolation-filters"), "sRGB");
        // 缺席槽位回 initial 关键字。
        let fresh = ComputedStyle::default();
        assert_eq!(serialize_computed_property(&fresh, "text-underline-position"), "auto");
        assert_eq!(serialize_computed_property(&fresh, "alignment-baseline"), "baseline");
        assert_eq!(serialize_computed_property(&fresh, "forced-color-adjust"), "auto");
        // 拒收值槽位不动、回读仍前值（k177 委托臂同契约）。
        assert!(!apply_property_value(&mut st, "dominant-baseline", "bogus"));
        assert_eq!(serialize_computed_property(&st, "dominant-baseline"), "middle");
    }

    /// 刀 k38352 钉测：数值族槽位往返＋stroke-color 计算形读点（initial
    /// transparent 计算形 rgba(0, 0, 0, 0)、applied 关键字色出 rgb() 计算形、
    /// 整数/zoom/百分比槽值 echo）。
    #[test]
    fn k38352_numeric_family_gcs_roundtrip() {
        let mut st = ComputedStyle::default();
        // 整数/zoom/百分比槽值 echo canonical 串。
        assert!(apply_property_value(&mut st, "orphans", "20"));
        assert_eq!(serialize_computed_property(&st, "orphans"), "20");
        assert!(apply_property_value(&mut st, "zoom", "100%"));
        assert_eq!(serialize_computed_property(&st, "zoom"), "1");
        assert!(apply_property_value(&mut st, "zoom", "0.5"));
        assert_eq!(serialize_computed_property(&st, "zoom"), "0.5");
        assert!(apply_property_value(&mut st, "text-size-adjust", "50%"));
        assert_eq!(serialize_computed_property(&st, "text-size-adjust"), "50%");
        assert!(apply_property_value(&mut st, "hyphenate-limit-lines", "no-limit"));
        assert_eq!(serialize_computed_property(&st, "hyphenate-limit-lines"), "no-limit");
        // 缺席槽位回 initial 形（zoom gCS 形即 number 1，语料 from:'initial'
        // at(0) 期望钉）。
        let fresh = ComputedStyle::default();
        assert_eq!(serialize_computed_property(&fresh, "orphans"), "2");
        assert_eq!(serialize_computed_property(&fresh, "zoom"), "1");
        assert_eq!(serialize_computed_property(&fresh, "text-size-adjust"), "auto");
        // stroke-color：applied 关键字色出计算形 rgb()（harness 颜色比较通道
        // 与 WPT 期望双依赖）；缺席回 initial transparent 计算形。
        assert!(apply_property_value(&mut st, "stroke-color", "green"));
        assert_eq!(serialize_computed_property(&st, "stroke-color"), "rgb(0, 128, 0)");
        let fresh2 = ComputedStyle::default();
        assert_eq!(serialize_computed_property(&fresh2, "stroke-color"), "rgba(0, 0, 0, 0)");
        // 插值写达 rgba() 计算串往返（tick 通道 apply→读点恒等零漂移）。
        assert!(apply_property_value(&mut st, "stroke-color", "rgba(0, 128, 0, 0.3)"));
        assert_eq!(serialize_computed_property(&st, "stroke-color"), "rgba(0, 128, 0, 0.3)");
    }
}

#[cfg(test)]
mod k38440_mix_lch_host_tests {
    //! 刀k38440：color-mix(in lch) host 通道 computed 保自形钉测（Chromium
    //! oracle 锚）。作者样式表声明对 computed-color shim 不可见，仅 host 臂
    //! `color_computed_to_css` 可及（driving: nested-color-mix-with-currentcolor）。

    use super::color_computed_to_css;
    use zero_css_parser::values::{ColorValue, parse_color};

    const BLACK: ColorValue = ColorValue::Rgba(0, 0, 0, 255);

    fn mix_css(decl: &str) -> String {
        let parsed = parse_color(decl).expect("mix 声明应可解析");
        color_computed_to_css(&parsed, &BLACK)
    }

    #[test]
    fn nested_currentcolor_resolves_black_hue_none() {
        // 语料 driving 行：parent bg=color-mix(in lch, color-mix(in lch, black,
        // currentColor), black)、child inherit + color:black——未解析 Mix 各侧
        // 按元素色（black）重解析后两侧全黑 → `lch(0 0 none)`（hue 全 none）。
        let parsed = parse_color("color-mix(in lch, color-mix(in lch, black, currentColor), black)").unwrap();
        assert_eq!(color_computed_to_css(&parsed, &BLACK), "lch(0 0 none)");
    }

    #[test]
    fn achromatic_half_fold_matches_corpus() {
        // 语料锚：mix(in lch, lab(50 0 0), black) → 'lch(25 0 none)'（无彩色
        // 侧 hue 功耗置 none）。
        assert_eq!(mix_css("color-mix(in lch, lab(50 0 0), black)"), "lch(25 0 none)");
    }

    #[test]
    fn red_black_keeps_hue_with_8sig_channels() {
        // mix(in lch, red, black)：red LCH 对半（L≈27.15/C≈53.45/h≈40.86），
        // hue 非功耗保留 8 位数字形、alpha=1 省略。
        let out = mix_css("color-mix(in lch, red, black)");
        assert!(out.starts_with("lch("), "自形输出实得 {out}");
        assert!(!out.contains("none"), "red 侧 hue 非 none 实得 {out}");
        let body = &out[4..out.len() - 1];
        let mut chans = body.split(' ');
        let l: f64 = chans.next().unwrap().parse().unwrap();
        let c: f64 = chans.next().unwrap().parse().unwrap();
        let h: f64 = chans.next().unwrap().parse().unwrap();
        assert!((l - 27.145).abs() < 0.02, "L≈27.15 实得 {l}");
        assert!((c - 53.45).abs() < 0.05, "C≈53.45 实得 {c}");
        assert!((h - 40.856).abs() < 0.02, "h≈40.856 实得 {h}");
        assert!(chans.next().is_none(), "alpha=1 省略 实得 {out}");
    }

    #[test]
    fn alpha_half_emitted_in_slash_form() {
        // mix(in lch, red, rgb(255 0 0 / 50%))：alpha 均权 ≈0.751 → ` / 0.75…`。
        let out = mix_css("color-mix(in lch, red, rgb(255 0 0 / 50%))");
        assert!(out.contains(" / "), "alpha<1 括号内斜杠形 实得 {out}");
    }
}
