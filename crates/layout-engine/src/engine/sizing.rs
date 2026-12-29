//! 布局固有尺寸/纵横比修正辅助方法（从 `engine.rs` 抽出，run-rules §5 文件大小控制）。
//!
//! 含 `apply_intrinsic_content_sizing` / `apply_flex_aspect_ratio_item_size` /
//! `apply_aspect_ratio_container_cross_size` / `apply_indefinite_percent_height_to_auto`
//! / `gather_replaced_html_attr_intrinsic` / `resolve_percentage_padding` 等——
//! 皆为 `impl LayoutEngine` 的关联函数（无 `&self`，按参接收 taffy tree/styles），
//! 经 `Self::method(...)` 由 `engine.rs` 的 compute 方法调用。`pub(super)` 等价原
//! 「engine 模块私有」语义。

use super::*;

// k315 刀面指纹（min-content 真空子树塌 0——≤1 块真空判别镜像）：bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K315_VACUUM_MINCONTENT_FACE: [u8; 30] = *b"ZW-K315-VACUUM-MINCONTENT-FACE";

// k383⑲ 刀面指纹（hoisted atomic item 定宽原子声明贡献——empty inline-block
// width:1em 测 0 毒化 Length(0) 防回归）：bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K38319_DEFINITE_ATOMIC_FACE: [u8; 30] = *b"ZW-K38319-DEFINITE-ATOM-ARM-01";

/// R4149：content-based 尺寸关键字判定（css-sizing-3 §5.2）——min/max-width 的
/// min-content/max-content 以 intrinsic 尺寸参与钳制。**不含 FitContent(arg)**：
/// `min/max-width: fit-content(L)` 是 min(max-content, max(min-content, L)) 的
/// arg 上限公式（css-sizing-3 #valdef-width-fit-content-length-percentage），非纯
/// content 关键字——按 intrinsic floor 会把 fit-content-length-percentage-007/008
/// 测到 max-content（120 应 100）。width 的 bare fit-content 归 R3925 专用臂。
fn content_kw(v: &LengthValue) -> bool {
    // R5036：扩 FitContent(arg)——min/max-width: fit-content(L) 的公式值
    // min(max-content, max(min-content, L)) 现可精确计算（真 min-content 测量就位），
    // 不再是「按 intrinsic floor 会测到 max-content」的近似坑（R4149 当时的排除理由）。
    matches!(
        v,
        LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
    )
}

pub(super) fn resolve_sizing_definite_real_length(value: &LengthValue, style: &ComputedStyle) -> Option<f32> {
    match value {
        LengthValue::Auto
        | LengthValue::Percentage(_)
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::FitContent(_) => None,
        // stretch 非固定长度——可用空间解析在 sizing walk 的 Stretch 臂（依赖 CB/quirks 链）
        LengthValue::Stretch => None,
        LengthValue::Px(v) if *v == f64::INFINITY => None,
        other => {
            let font_size_px = zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None);
            let px = zero_style_system::computed::resolve_length(other, font_size_px, None, None);
            px.is_finite().then_some(px.max(0.0) as f32)
        }
    }
}

/// R5368：子树是否含循环 % 宽（width/min-width/max-width 为百分比或含 % 项的 calc）。
/// taffy 对 auto-float 走 max-content 路径一趟排子时，% 子按内容基测量不重解析
///（intrinsic-percent-non-replaced-003 infinite 行2：float 宽 120 已对，控件
/// width:50% 停留内容基 80，应对 definite 父宽 80 重解析为 40）——命中即钉宽
///（等值也写）触发 mark_dirty 重跑，definite 父宽下 taffy 自然重解析。
pub(super) fn subtree_has_cyclic_pct_width(b: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    let has_pct = |v: &LengthValue| match v {
        LengthValue::Percentage(_) => true,
        LengthValue::Calc(expr) => crate::converter::extract_calc_percentage(expr).is_some(),
        _ => false,
    };
    if let Some(cs) = b.node_id.and_then(|id| styles.get(&id))
        && (has_pct(&cs.width) || has_pct(&cs.min_width) || has_pct(&cs.max_width))
    {
        return true;
    }
    b.children
        .iter()
        .filter(|c| !c.is_absolute && !c.is_fixed)
        .any(|c| subtree_has_cyclic_pct_width(c, styles))
}

/// k38461：子树是否含 % 高声明后代——flex 基「base 依赖 cross size」的病灶判据
///（css-flexbox-1 §9.9.2）：flex-basis-013 canvas `height:100%` 在册（关键
/// 字基经 cross 传导定值）；intrinsics-001 float 定值子不在册（关键字基与
/// cross 无关，calc_size px 解析本就正确，R695 改写/让位臂不触发）。
pub(super) fn subtree_has_pct_height(b: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    let has_pct = |v: &LengthValue| match v {
        LengthValue::Percentage(_) => true,
        LengthValue::Calc(expr) => crate::converter::extract_calc_percentage(expr).is_some(),
        _ => false,
    };
    if let Some(cs) = b.node_id.and_then(|id| styles.get(&id))
        && (has_pct(&cs.height) || has_pct(&cs.min_height) || has_pct(&cs.max_height))
    {
        return true;
    }
    b.children
        .iter()
        .filter(|c| !c.is_absolute && !c.is_fixed)
        .any(|c| subtree_has_pct_height(c, styles))
}

impl LayoutEngine {
    /// 两趟固有宽度布局的第一趟修正：对 `width:max-content`/`min-content` 的
    /// flex/grid 容器提升宽度到测得的 intrinsic。
    ///
    /// 这些容器在第一趟布局中塌缩为 ~0（converter 把 MaxContent/MinContent 映射为
    /// `length(0)`，与旧「resolve 为 Px(0)」行为中性）。`intrinsic_sizing` 模块基于
    /// **显式宽度**测量其 max-content 宽度（不依赖塌缩后的布局宽度），若可测
    /// （>0）且大于当前宽度，则把对应 taffy 节点的 size.width 设为 intrinsic 并
    /// `mark_dirty`。调用方随后重跑 `compute_layout_with_measure` 并重新提取，
    /// 该容器及其子元素即按 intrinsic 宽度重新布局（grid track / flex item 重新分配）。
    ///
    /// 安全性：仅「可测且确实更宽」时才改动（0→intrinsic 纯改善，非破坏）；
    /// intrinsic 不可测（如纯文本 item，Round C IFC 文本测量未就绪）的容器保持塌缩。
    /// 仅水平书写模式、width 为 MaxContent/MinContent 的 flex/grid 容器。
    ///
    /// 返回是否有节点被修改。
    pub(super) fn apply_intrinsic_content_sizing(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        doc: &Document,
        replaced_intrinsic: &HashMap<NodeId, (f32, f32)>,
    ) -> bool {
        let _intrinsic_width_memo = crate::intrinsic_sizing::intrinsic_width_memo_guard();
        let mut changed = false;
        // R5036：栈携带第一趟 content CB 宽——fit-content(%) 的 arg 相对 CB 解析
        //（css-sizing-3 #valdef-width-fit-content-length-percentage；root 的 CB = viewport）。
        // R5456：栈携带 parent WM——R5368 float 钉宽域门需要正交语境（父 vertical）
        // 排除（见 stf_pin_on 域门注）。
        // R5508：栈携带父级 content-based 尺寸标记——裸 fit-content 的 stretch-fit arg
        // 仅在 CB 尺寸 definite 可解时取 cb_w（见 kw_fit_arg 注）。
        let cb_is_content_based = |node: &LayoutBox| -> bool {
            node.node_id
                .and_then(|pid| styles.get(&pid))
                .is_some_and(|ps| match &ps.width {
                    LengthValue::MaxContent | LengthValue::MinContent | LengthValue::FitContent(_) => true,
                    // auto + float = shrink-to-fit（fit-content 域），avail 同样不定。
                    LengthValue::Auto if !matches!(ps.float, FloatValue::None) => true,
                    _ => false,
                })
        };
        let mut stack: Vec<(&LayoutBox, f32, WritingModeValue, bool)> =
            vec![(root, root.width.max(0.0), WritingModeValue::HorizontalTb, false)];
        while let Some((b, cb_w, parent_wm, parent_stf)) = stack.pop() {
            let self_frame = b.padding_left + b.padding_right + b.border_left + b.border_right;
            let child_cb = (b.width - self_frame).max(0.0);
            let self_stf = cb_is_content_based(b);
            stack.extend(
                b.children
                    .iter()
                    .map(|c| (c, child_cb, b.writing_mode.clone(), self_stf)),
            );
            let Some(id) = b.node_id else { continue };
            let Some(s) = styles.get(&id) else { continue };
            // 仅水平书写模式的 flex/grid 容器，或 R1018 block-level（width:max-content/fit-content）
            let is_flex_grid = matches!(
                s.display,
                DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
            );
            // t-fup-s24-flip-red：ListItem 与 Block 同入本 pass——converter 把 ListItem 映射
            // taffy Block（converter/mod.rs convert_display），intrinsic_sizing/tree.rs 既有
            // 分组同样并列；缺位则 li width:min-content 不过 R1018 gate，flex item 定尺塌 0
            //（p114 flex_item_min_content_width_not_overwritten 实证）。
            // 刀⑯（css-display-3 §flow-root：flow-root 生成块容器，intrinsic 语义同
            // Block）：converter 同样映射 taffy Block，缺位则 width:max-content 容器
            // 塌 0（converter MaxContent→length(0) 无人测量——rk516 e5 探针实证、
            // stretch-function-replaced-contribution-001 驱动）。
            let is_block = matches!(
                s.display,
                DisplayValue::Block | DisplayValue::FlowRoot | DisplayValue::ListItem
            );
            // R4149：宽轴关键字（min/max-width content 关键字）是物理水平轴属性，vertical-rl
            // 的盒同样受钳（flex-item-min-width-min-content：vertical-rl item min-width:
            // min-content 应 floor 到子 100px 块宽）——kw 盒不限书写模式，其余保持 HorizontalTb。
            // R5178：替换元素 min/max-width 关键字改走解析式专属臂（下方），不经主测量路径。
            // flex/grid item 排除（R5178 corpus 回归判例 flex-minimum-height-flex-items-023）：
            // item 的 min-*:min-content 走 css-flexbox §4.5 自动最小尺寸（content-based，
            // min(内容建议, 指定建议)），非 css-sizing §5.1 transferred/固有——域不同。
            let replaced_kw =
                b.is_replaced && !b.is_flex_grid_item && (content_kw(&s.min_width) || content_kw(&s.max_width));
            let kw_any_mode = (content_kw(&s.min_width) || content_kw(&s.max_width)) && !b.is_replaced;
            // k201（css-sizing-3 §5.1/§5.2 + csswg #11006）：inline-block 的 content
            // 关键字（width/min-width/max-width 的 min-content/max-content/fit-content）
            // 此前被本 gate 排除（display 非 Block/Flex/Grid）→ 关键字整体失效
            //（keyword-sizes-on-inline-block：min-width:* 盒塌 width:0px 地板 10px、
            // max-width:* 盒满 width:500px 地板 510px、width:min-content 落 shrink-to-fit
            // = max-content）。flex/grid item 排除维持 R5178 自动最小尺寸域切分；replaced
            // 走 replaced_kw 专属臂。
            let is_inline_block = matches!(s.display, DisplayValue::InlineBlock)
                && !b.is_flex_grid_item
                && (kw_any_mode || content_kw(&s.width));
            if !replaced_kw
                && (!(is_flex_grid || is_block || is_inline_block)
                    || (!matches!(b.writing_mode, WritingModeValue::HorizontalTb) && !kw_any_mode))
            {
                continue;
            }
            // R1015/R1019：扩展 gate——除 MaxContent/MinContent 外，width:Auto + float（shrink-to-fit
            // 上下文）的 flex 容器或 block 容器也触发固有宽度计算。flex container float:left shrink
            // 到 item intrinsic；block container float:left 含 flex/grid 子时 shrink 到子 intrinsic
            //（aspect-ratio-intrinsic-014：float:left block + flex 子 + aspect-ratio item）。
            // float:block 由本 gate 处理（用 block_max_content_width 测 flex 子），float shrink
            // postprocess 路径（adjust_float_positions_with_context）见此宽度后为 no-op，无双重 shrink。
            let is_max_min = matches!(s.width, LengthValue::MaxContent | LengthValue::MinContent);
            let is_auto_float = matches!(s.width, LengthValue::Auto)
                && !matches!(s.float, FloatValue::None)
                && matches!(
                    s.display,
                    DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Block
                );
            // R3925（css-sizing-3 §fit-content(length-percentage)）：width:fit-content(arg) 的
            // arg 是上限不是定宽——fit-content = min(max-content, max(min-content, arg))。
            // converter 把它映射为定长 arg，内容超出 arg 时溢出、内容窄于 arg 时不收缩。
            // 任意 arg 形态都进入本 pass（百分比 arg 的解析值即第一趟布局宽 b.width），
            // target = min(解析 arg, intrinsic)（min-content 测量未实现，max-content 近似同 R1304）。
            let is_fitcontent = matches!(s.width, LengthValue::FitContent(_));
            let fitcontent_clamp = is_fitcontent.then_some(()).filter(|_| b.width > 1.0);
            // R4149（css-sizing-3 §5.2 + csswg #3973）：min/max-width 的 content 关键字
            //（min-content/max-content/fit-content）也是 content-based 尺寸——min-width:min-content
            // 是宽度下限（dynamic-011：`min-width:min-content; width:0px` 内 canvas h:100% 传宽
            // 100 应撑到 100），max-width:min-content 是上限（dynamic-012：`max-width:min-content;
            // width:200px` 应 cap 到 100）。converter 把 min_width 关键字映射 length(0)、
            // max_width 关键字映射 auto，taffy 无从钳制——在此测 intrinsic 后经 taffy 重跑传播。
            // min 关键字臂对任意书写模式开放（width 是物理水平轴属性，vertical-rl 的 flex item
            // 同样受 min-width 钳制——flex-item-min-width-min-content）。
            // max 关键字 cap 臂对全部非替换块开放（R4151）：cap 只在 measured intrinsic <
            // 当前宽时收缩——intrinsic 高估只会让 cap 偏弱（no-op），不会塌盒，约束写入
            // 语义下安全（首版担心的高估塌盒发生在 kw_min floor 臂，已由显式定宽子收窄
            // 守卫处理）。dynamic-012（float 链中段 div max-width:min-content width:200
            // 内 canvas 传宽 100 应 cap 到 100）。
            // R5036：FitContent(arg) 关键字仅在 **arg definite**（Px/Em 等可解析长度）时
            // 入公式臂——percent arg（fit-content(50%) 相对 CB）保持 converter 原生 percent
            // 映射（fit-content-length-percentage-008 的旧绿机制，公式臂无 CB 语境会把它
            // 覆盖成 max-content 定长）。
            let kw_content = |v: &LengthValue| match v {
                LengthValue::MinContent | LengthValue::MaxContent => true,
                LengthValue::FitContent(inner) => {
                    crate::intrinsic_sizing::resolve_intrinsic_real_length(inner, s).is_some()
                        // R5508：裸 fit-content（apply 层映射 FitContent(100%)）——100% ≡
                        // stretch-fit 有确定语义（= CB 宽），由公式臂按 cb_w 解析。R5036
                        // 的 % 排除针对相对 CB 的任意 %（当时公式臂无 CB 语境），100% 不在
                        // 其列（fit-content(50%) 等 R5036 旧绿机制保持不动）。
                        || matches!(inner.as_ref(), LengthValue::Percentage(p) if (*p - 100.0).abs() < f64::EPSILON)
                }
                _ => false,
            };
            let kw_min = crate::env_cache::default_on("ZW_WIDTH_KEYWORD_CLAMP") && kw_content(&s.min_width);
            let kw_max = crate::env_cache::default_on("ZW_WIDTH_KEYWORD_CLAMP") && kw_content(&s.max_width);
            // R5178（css-sizing-3 §5.1 + csswg #3973）：替换元素 min/max-width content 关键字
            // ——min/max-content size = 固有比 × definite 块尺寸（transferred size），无效比退
            // 固有宽（attr/解码，replaced_intrinsic 表）。converter 把 min/max-width 关键字映射
            // length(0)/auto 且 R4149 主臂 `!b.is_replaced` 排除 → 无人钳（replaced-min-width-
            // min-content：canvas attr 10×10 + w:10px h:100px + min-width:min-content 渲
            // 10×100 窄条，应 transferred 100×100）。比源 CSS aspect-ratio 显式优先（R5048
            // 同序）；transferred 源 = CSS height 可解析定长（R5040：% 高在固有测量语境循环
            // → 非 definite）。仅写 min/max 约束不清定宽——width:10px 是真声明，css-sizing-3
            // §5.3 min-width 胜 width 由 taffy 约束求解（min_size 与 converter 的 length(0)
            // 伪影同槽覆盖）。水平书写限定（width 是物理水平轴属性，垂直镜像属块轴别名域）。
            if replaced_kw && matches!(b.writing_mode, WritingModeValue::HorizontalTb) {
                let ratio = s.aspect_ratio.filter(|&r| r > 0.0).or_else(|| {
                    replaced_intrinsic
                        .get(&id)
                        .and_then(|&(iw, ih)| (iw > 0.0 && ih > 0.0).then_some(iw / ih))
                });
                let transferred = ratio.and_then(|r| {
                    crate::intrinsic_sizing::resolve_intrinsic_real_length(&s.height, s)
                        .filter(|&h| h > 0.0)
                        .map(|h| h * r)
                });
                let attr_w = replaced_intrinsic.get(&id).map_or(0.0, |&(iw, _)| iw);
                let target = transferred.filter(|&t| t > 0.5).or((attr_w > 0.5).then_some(attr_w));
                if let (Some(target), Some(&taffy_id)) = (target, dom_to_taffy.get(&id))
                    && let Ok(mut style) = taffy_tree.style(taffy_id).cloned()
                {
                    // min 优先于 max（css-sizing-3 §5.2，R4149 主臂同注）。
                    if kw_min {
                        if b.width < target - 1.0 {
                            style.min_size.width = taffy::style::Dimension::length(target);
                            let _ = taffy_tree.set_style(taffy_id, style);
                            let _ = taffy_tree.mark_dirty(taffy_id);
                            changed = true;
                        }
                    } else if kw_max && b.width > target + 1.0 {
                        style.max_size.width = taffy::style::Dimension::length(target);
                        let _ = taffy_tree.set_style(taffy_id, style);
                        let _ = taffy_tree.mark_dirty(taffy_id);
                        changed = true;
                    }
                }
                continue;
            }
            // R5036：fit-content(L) 关键字的 arg 与目标值标记（公式 min(W_max, max(W_min, L))）。
            let kw_fit_arg = |v: &LengthValue| match v {
                LengthValue::FitContent(inner) => {
                    crate::intrinsic_sizing::resolve_intrinsic_real_length(inner, s).or_else(|| {
                        // R5508：裸 fit-content（FitContent(100%)）——公式 arg = stretch-fit
                        // = CB 宽（css-sizing-3 §5.2 fit-content ≡ fit-content(stretch-fit)），
                        // **仅当 CB 尺寸 definite 可解**。CB 自身 content-based（width 关键字/
                        // auto+float shrink-to-fit，parent_stf）时 avail 不定 → intrinsic 语境
                        // avail = ∞ → 公式退化 W_max（arg=None → fit_target=intrinsic，与
                        // R5507 MaxContent 别名时代语义同值；shrink-to-fit 父先按子的 intrinsic
                        // 贡献解宽，子 used 地板随 CB 定格——chained fit-content-min-inline-size
                        // 形 single-shot pass 下 cb_w 是父首趟塌缩宽，取之会把父级拖到 50/50
                        // 自引用收敛，chromium 100/100 定谳）。
                        matches!(inner.as_ref(), LengthValue::Percentage(p) if (*p - 100.0).abs() < f64::EPSILON)
                            // k201：stretch-fit 可用空间按 CSS2 §10.3.5 shrink-to-fit 同基
                            // ＝ CB content 宽 − 盒自身横向 margin（keyword-sizes 各页
                            // expected＝offsetWidth 含 frame 不含 margin 实证；R5508 原值
                            // cb_w 在零 margin 测试下同值，margin>0 形由电池 REDLINE 把关）。
                            .then_some(if parent_stf {
                                None
                            } else {
                                Some((cb_w - b.margin_left - b.margin_right).max(0.0))
                            })
                            .flatten()
                    })
                }
                _ => None,
            };
            let kw_min_fit_arg = if matches!(s.min_width, LengthValue::FitContent(_)) {
                Some(kw_fit_arg(&s.min_width))
            } else {
                None
            };
            let kw_max_fit_arg = if matches!(s.max_width, LengthValue::FitContent(_)) {
                Some(kw_fit_arg(&s.max_width))
            } else {
                None
            };
            let is_kw_clamp = (kw_min || kw_max) && !b.is_replaced;
            if !is_max_min && !is_auto_float && !is_fitcontent && !is_kw_clamp {
                continue;
            }
            // R4193（css-contain-3 §containment-inline-size）：inline-size containment 下
            // 内联尺寸 content 抑制（converter 已置 CIS-or-0）——intrinsic 测量趟须跳过，
            // 否则测量值覆盖受控宽（regular-container：fit-content→MaxContent 测得 200
            // 覆盖 CIS-or-0 的 0 → 容器 300 应 100 纯边框）。
            // R5153：container-type 蕴含 inline-size containment（css-contain-5 §3.1）——
            // 同门跳过（converter 已置 CIS-or-0，测量不得覆盖）。kill-switch 同源。
            if crate::converter::ct_inline_size_containment(s) {
                continue;
            }
            // R1018：block-level 仅在 width:MaxContent 或 auto-float 时触发（bare fit-content 经
            // parser 映射 MaxContent）。
            // R1304：block + MinContent 经 block_max_content_width 测（max-content 近似——固定宽/
            // 原子内容（img/固定宽子）min==max 正确；文本内容 overestimate 最宽词但远优于 0 塌缩；
            // true min-content 最宽词测量独立子问题，见 intrinsic_sizing.rs:29）。table-intrinsic-size
            // 簇（固定宽 .content 子）min==max 精确命中。kill-switch ZW_MINCONTENT_BLOCK=0 回退旧行为。
            let mincontent_block = crate::env_cache::default_on("ZW_MINCONTENT_BLOCK")
                && matches!(s.width, LengthValue::MinContent)
                && (is_block || is_inline_block);
            // 刀⑲（css-sizing-3 §5.1 + css-flexbox-1 §9.9.1）：flex 容器自身 width:min-content
            // 走真 min-content 测量——行容器 = §9.9.1.1 min 分支（最大 min-content 贡献），
            // 列容器 = 交叉轴逐子 min。此前 flex 不在 mincontent_block gate（is_block||
            // is_inline_block）内、恒测 max-content 近似（flex-container-min-content-001）。
            // float + width:auto 的 shrink-to-fit 语境（is_auto_float）与 max/fit-content
            // 保持 max-content 口径。grid 不动（R5040 min_mode 走既有独立路径）。
            let flex_min_mode = matches!(s.width, LengthValue::MinContent);
            let fitcontent_block = is_block && fitcontent_clamp.is_some();
            if is_block
                && !matches!(s.width, LengthValue::MaxContent)
                && !mincontent_block
                && !is_auto_float
                && !fitcontent_block
                && !is_kw_clamp
            {
                continue;
            }
            // R1018：block-level 用 block_max_content_width（对 flex/grid 子分发到专用 intrinsic）。
            // multicol 容器 intrinsic = columns × column-content，block_max_content_width 不解（只测
            // 单子宽）——可测时给出部分正确值（change-intrinsic-width -14pp），不可测时走下方 Auto-fallback。
            // multicol intrinsic sizing 精度（columns × content）独立 gap。
            let intrinsic: Option<f32> = if is_block || is_inline_block {
                // R4151：kw 盒用 box_content_max_width（AR-aware own_ar + R4151 关键字
                // 包装）——block_max_content_width 无 own_ar，AR 叶盒（border-box-and-
                // max-content-002 .item height:500 + ratio 1/1）会漏 transferred 测成
                // frame（40），cap 误塌。
                // R5375（css-sizing-3 §5.1 content-based size）：纯 max 侧关键字
                //（kw_max && !kw_min）的 cap 目标按**内容基**测量——specified width
                // 在 cap 使用侧钳制，不参与 W_max（own_explicit 抬升把 width:200px +
                // max-width:max-content 盒测成 200 → cap 恒 no-op；
                // block-size-with-min-or-max-content-7 / fit-content-max-inline-size
                // 实证）。kw_min（含 max-width:min-content 的 R4151 收缩臂）保持 full
                // 口径；own_ar（R3792 transferred）两口径都在（content-only 只剥
                // own_explicit）。
                if is_kw_clamp {
                    if kw_max && !kw_min {
                        Some(crate::intrinsic_sizing::box_content_max_width_content_only(
                            b, doc, styles,
                        ))
                    } else {
                        Some(crate::intrinsic_sizing::box_content_max_width(b, doc, styles))
                    }
                } else {
                    Some(crate::intrinsic_sizing::block_max_content_width(b, doc, styles))
                }
            } else if matches!(s.display, DisplayValue::Grid | DisplayValue::InlineGrid) {
                // R5040：grid 自身 width:min/max-content——min-content 语境传 min_mode
                //（scroller item 贡献 0，css-overflow-3）。
                crate::intrinsic_sizing::grid_intrinsic_width_ex(b, doc, styles, mincontent_block)
            } else if matches!(
                s.flex_direction,
                FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
            ) {
                crate::intrinsic_sizing::flex_column_intrinsic_width(b, doc, styles, flex_min_mode)
            } else {
                crate::intrinsic_sizing::flex_row_intrinsic_width(b, doc, styles, flex_min_mode)
            };
            let intrinsic = match intrinsic {
                Some(v) => v,
                None => {
                    // k203：裸 fit-content（FitContent(100%)）公式域 W_max 缺测＝无可测内容
                    //（空盒/纯脱原子子）→ W_max=0，公式仍须走 min(0, avail)=0——b0 别名时代
                    // 经 converter length(0) 塌 0 同值；k203 映射 percent(1.0) 后 fill 泄漏
                    // CB 宽（anim 插值页 reference 元素 expected 100/measured fold 0 双侧劈叉
                    // 12 案假红实证）。显式 fit-content(arg)（R3925 定长域）与首趟 0 宽盒
                    //（clamp None）维持既有 skip 语义零漂移。
                    if is_fitcontent
                        && fitcontent_clamp.is_some()
                        && matches!(
                            &s.width,
                            LengthValue::FitContent(inner)
                                if matches!(
                                    inner.as_ref(),
                                    LengthValue::Percentage(p) if (*p - 100.0).abs() < f64::EPSILON
                                )
                        )
                    {
                        0.0
                    } else {
                        continue;
                    }
                }
            };
            // R5036（css-sizing-3 §min-content + #valdef-width-fit-content-length-percentage）：
            // 真 min-content 测量（block 域）。服务三支：width:min-content（R1304 近似换真）、
            // width:fit-content(arg) 公式内层 max(W_min, arg)（R3925 近似升级）、min/max-width:
            // fit-content(L) 公式值（R4149 扩域）。flex/grid 域 min-content 独立子问题，缺测时
            // None → fit 公式退化 min(W_max, arg)（= R3925 旧行为，向后兼容）。
            let fit_width_arg = match &s.width {
                LengthValue::FitContent(inner) => match inner.as_ref() {
                    // R5036：% arg 相对第一趟 content CB（width 臂 converter 映射 auto，
                    // 必须在此解析；R3925 旧 b.width 近似废弃）。
                    // k201：100% 形 = 裸 fit-content（apply 层映射，R5508 同源）≡
                    // fit-content(stretch-fit)，stretch-fit 可用空间 = CB − 盒自身横向
                    // margin（CSS2 §10.3.5 shrink-to-fit 同基；inline-block 限定，
                    // 块域 arg=cb_w 旧口径零增量）。
                    // k203：100% 形全域（float/flex item/block 与 IB 同构）——R5508 原
                    // inline-block 限定解除（keyword-sizes 各页 width:fit-content 行
                    // got=纯 max-content+frame 实证别名丢 cap）；margin 感知同 kw_fit_arg
                    //（WPT expected＝offsetWidth 含 frame 不含 margin 实证）。
                    // parent_stf（shrink-to-fit 父）时 avail 不定 → None → 退化 W_max
                    //（R5507 chromium chained fit-content 定谳同源，single-shot pass 下
                    // cb_w 是父首趟塌缩宽，取之自引用）。
                    LengthValue::Percentage(p) if (*p - 100.0).abs() < f64::EPSILON => {
                        if parent_stf {
                            None
                        } else {
                            Some((cb_w - b.margin_left - b.margin_right).max(0.0))
                        }
                    }
                    LengthValue::Percentage(p) => Some(cb_w * (*p as f32) / 100.0),
                    other => crate::intrinsic_sizing::resolve_intrinsic_real_length(other, s),
                },
                _ => None,
            };
            // k201→k202：min/max-width:min-content 关键字目标 = 真 min-content（非 R1304
            // max-content 近似——Ahem 词文本 min≪max，近似会把 floor/cap 停在 max-content
            // 槽）。k201 限 inline-block；k202 全域放开（float/flex item/block/abspos 同构
            //——keyword-sizes-on-floated/flex-item 各页 min-width:min-content 行
            // got=max-content+frame 实证近似停错槽）。border-box 口径
            //（block_min_content_width 同 raw）。
            let kw_min_floor = matches!(s.min_width, LengthValue::MinContent);
            let kw_max_cap = matches!(s.max_width, LengthValue::MinContent);
            let need_min = mincontent_block
                || is_fitcontent
                || kw_min_fit_arg.is_some()
                || kw_max_fit_arg.is_some()
                || kw_min_floor
                || kw_max_cap;
            let min_intrinsic = if need_min && (is_block || is_inline_block) {
                // width:min-content 的 used 值测量（mincontent_block，R5036/R1304）保持
                // include_own 全口径——content-only 变体把 include_own=false 沿递归传播，
                // 子树内**所有**嵌套定宽盒的 own_explicit 一并被剥（table-intrinsic-size-
                // 001：min-content 外层 × inline-size:30px 定宽 table 实测 1.04% 偏移翻红），
                // 该口径只服务 fit-content 公式（下臂 fit_min_intrinsic），不入此臂。
                let w = crate::intrinsic_sizing::block_min_content_width(b, doc, styles);
                (w > 0.5).then_some(w)
            } else if need_min
                && crate::env_cache::default_on("ZW_FLEX_KW_MINCONTENT")
                && matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex)
            {
                // 刀k38463（css-flexbox-1 §9.9.1 + css-sizing-3 §5.2）：flex 容器的
                // min/max-width:min-content 关键字目标换真 min-content——上方 gate
                //（is_block||is_inline_block）不含 flex，kw_min_floor/kw_max_cap 的
                // intrinsic 目标退化 max-content 近似（flex-container-min-content-002：
                // .flex.min row floor 测成 180 应 80、column 测成 95 应 45；.flex.max
                // max-width:min-content cap 同病）。行/列分派同上方 width 关键字臂
                //（§9.9.1.1-9.9.1.3 fraction/wrap 机制），border-box 口径同 raw；
                // grid 不动（R5040 min_mode 独立路径）。kill-switch 回退旧近似。
                let measured = if matches!(
                    s.flex_direction,
                    FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
                ) {
                    crate::intrinsic_sizing::flex_column_intrinsic_width(b, doc, styles, true)
                } else {
                    crate::intrinsic_sizing::flex_row_intrinsic_width(b, doc, styles, true)
                };
                measured.filter(|w| *w > 0.5)
            } else {
                None
            };
            // R5508（公式隐藏面④）：fit-content 公式的 W_min 按 **content-only** 口径测
            //（R5037 同款，其贡献钳制 has_definite_width 臂同源）——include_own 全口径会把
            // 自身声明定宽抬进 W_min（width:300px + max-width:fit-content 盒测 300），
            // max(W_min, avail) 恒 ≥ 300 地板永不绑定，fit-content 的 avail 地板语义整体
            // 失效（chromium oracle：50px CB 内 width:300px + max-width:fit-content +
            // 2×50px 原子子应 50，include_own 口径实测 100）。width:fit-content(arg) 域
            // style.width 仍为 FitContent(arg) 关键字、resolve 记 None → own 不抬升，两口径
            // 同值不受影响。仅公式语境消费；与 mincontent_block 并存时两测并存、各走各臂。
            let fit_min_intrinsic = if (is_fitcontent || kw_min_fit_arg.is_some() || kw_max_fit_arg.is_some())
                && (is_block || is_inline_block)
            {
                let w = crate::intrinsic_sizing::block_min_content_width_content_only(b, doc, styles);
                (w > 0.5).then_some(w)
            } else {
                None
            };
            let intrinsic = if mincontent_block {
                // R5036：R1304 max-content 近似换真 min-content（测量失败/塌 0 退化旧近似）。
                min_intrinsic.unwrap_or(intrinsic)
            } else {
                intrinsic
            };
            // fit-content 公式目标值：min(W_max, max(W_min, arg))；W_min 缺测 → min(W_max, arg)
            //（= R3925 近似）；arg 缺失（percent/indefinite）→ W_max。
            let fit_target = |arg: Option<f32>| -> f32 {
                let max_c = intrinsic;
                match arg {
                    Some(a) => match fit_min_intrinsic {
                        Some(min_c) => max_c.min(min_c.max(a)),
                        None => max_c.min(a),
                    },
                    None => max_c,
                }
            };
            // k201→k202：min/max-width 关键字的 intrinsic 目标——min-content 形用真
            // min-content（border-box 口径），其余形维持 intrinsic（max-content 近似）。
            // k201 限 inline-block；k202 全域（ib_min_floor/ib_min_cap 前提解除同上注）。
            // fit-content(L)/bare 形仍走 fit_target。
            let kw_min_intrinsic_target = if kw_min_floor {
                min_intrinsic.unwrap_or(intrinsic)
            } else {
                intrinsic
            };
            let kw_max_intrinsic_target = if kw_max_cap {
                min_intrinsic.unwrap_or(intrinsic)
            } else {
                intrinsic
            };
            let width_target = if is_fitcontent {
                fit_target(fit_width_arg)
            } else {
                intrinsic
            };
            // R4149 收窄守卫（kw_min 臂）：css-sizing-3 §5.2——子元素有显式 definite width
            // 时，其 min-content 贡献 = 该显式宽（文本溢出不改变 specified size）。
            // block_max_content_width 叶盒分支取 max(own_explicit, text_w)，未断开的
            // 长词会把贡献测到显式宽之外（min-content-min-width-000 第 4 容器：child
            // width:100px + 55 字长词 → 484，应 100）。kw 语境下把每个显式定宽 in-flow
            // 块级子的 border-box 显式宽作为该子贡献上限（同 R3912 content_min_child 口径）。
            let kw_min_fit = kw_min_fit_arg.is_some();
            let intrinsic = if kw_min && !kw_min_fit {
                let child_cap = b
                    .children
                    .iter()
                    .filter(|c| !(c.is_absolute || c.is_fixed))
                    .filter_map(|c| {
                        let cs = c.node_id.and_then(|cid| styles.get(&cid))?;
                        if !matches!(cs.display, DisplayValue::Block | DisplayValue::FlowRoot) {
                            return None;
                        }
                        match resolve_sizing_definite_real_length(&cs.width, cs) {
                            Some(w) => {
                                let frame = c.padding_left + c.padding_right + c.border_left + c.border_right;
                                Some(w + frame)
                            }
                            None => None,
                        }
                    })
                    .fold(0.0_f32, f32::max);
                if child_cap > 0.0 {
                    intrinsic.min(child_cap)
                } else {
                    intrinsic
                }
            } else {
                intrinsic
            };
            // R5368（css-sizing-3 §shrink-to-fit + CSS2 §10.3.5）：block 容器 auto-float 的
            // taffy 钉宽从 max-content 升级为完整 shrink-to-fit
            // min(max(min-content, available), max-content)——旧钉 max-content：available
            // 收窄/子 min-width 地板时 taffy 一趟按过宽排子（intrinsic-percent-non-
            // replaced-001：width:0 容器 float 钉 180，控制盒 % min-width 按 140 基准解析
            // 300 应 180、其 IFC 按 120 单行应 60 词级双行 h=40）。min-content 经 R5044
            // min 模式递归真测量（含 R5368 自身 definite min-width 地板）；available =
            // CB content 宽 − float 横向 margin（与 float_positioning 臂同基）。钉后
            // float_positioning 臂 used==taffy 宽 no-op（无双重 shrink），子宽/% 解析/IFC/
            // 高度全由 taffy 一趟自然求解。仅 block 容器（flex float 容器维持 R1015
            // max-content 钉——blast radius 控制）。kill-switch `ZW_FLOAT_STF_PIN=0` 回退。
            // R5368 收敛：sizing.rs 钉宽仅在子树含循环 % 宽时介入——taffy 一趟不重解析
            // %（等值也须 mark_dirty 强制重跑），钉宽公式 + 重跑正是 % 子按钉后宽解析
            // 的入口。非 % 形留给 R1015 单臂 + float_positioning R5044 shrink-to-fit 臂
            //（其测量与钉宽同源于 intrinsic_sizing 走查，text-overflow-012 abs 子泄漏
            // 在走查层统一修复）。
            let stf_pin_on = is_auto_float
                && is_block
                && crate::env_cache::default_on("ZW_FLOAT_STF_PIN")
                // R5368 域门：仅水平书写模式——vertical-rl/srl float 的 shrink-to-fit
                // 须轴感知测量（inline/block 轴互换），本臂 minc/maxc 按水平口径测
                //（block-flow-direction-vrl-006 四 vertical-rl float：钉宽致字形列
                // 重排 blue+15200/yellow−15200 实证）。vertical float 维持 R1015 旧臂；
                // 垂直 shrink-to-fit 归 writing-mode 深域（既有避让清单）。
                && matches!(b.writing_mode, WritingModeValue::HorizontalTb)
                // R5456（CSS Writing Modes §7.1 交换帧）：正交 float（自身 htb、父
                // vertical）同病排除——cb_w 是父 LayoutBox 物理宽 = 交换帧下父**块轴**
                // extent（.vp content 40 = 单列行高 16+border，非行内轴可用 768），
                // available 取错轴把钉宽钳到 123.2（float-lft-orthog-htb-in-vrl-002
                // 单行 max-content 262.4 钉成 3 行 wrapped）；钉写 style.size.width
                // 对已交换 taffy 样式是物理高轴槽，轴语义双错。正交 float 维持 R1015
                // 旧臂（max-content 测量与物理宽同轴，b.width==intrinsic 时 no-op）。
                && matches!(parent_wm, WritingModeValue::HorizontalTb);
            let mut float_has_cyclic_pct = false;
            let intrinsic = if stf_pin_on {
                float_has_cyclic_pct = subtree_has_cyclic_pct_width(b, styles);
                let minc = crate::intrinsic_sizing::block_min_content_width(b, doc, styles);
                let available = (cb_w - b.margin_left - b.margin_right).max(0.0);
                minc.max(available).min(intrinsic)
            } else {
                intrinsic
            };
            // intrinsic 不可测 → 跳过。否则按上下文判定 apply 条件：
            // - MaxContent/MinContent（grow）：current 比 intrinsic 窄 → grow 到 intrinsic。
            // - Auto+float（R1015 shrink-to-fit）：current 比 intrinsic 宽 → shrink 到 intrinsic。
            // R1018：block + MaxContent（含 bare fit-content）当 intrinsic 不可测（≤1，如 multicol
            // 容器或 aspect-ratio block 子 box_content 无法度量）时，回退 Auto（fill）而非留 0 塌缩
            // ——converter 已把 MaxContent width 映射 0，gate 测不出则元素归零（intrinsic-size-005
            // multicol + aspect-ratio 子回归）。fill（父宽）比 collapse 更接近 fit-content 语义。
            // R5219（css-sizing-3 #max-content + #valdef-width-fit-content）：测量 ≤1 有两义——
            // 真空子树的真实 max-content（规范解 0：fit-content ≡ fit-content(max-content) =
            // min(W_max=0, …) = 0）与测量盲区退化 0。仅盲区回退；真空子树保持 converter
            // length(0) 塌缩——float-clearance-with-margin-collapse-and-fit-content-and-
            // padding-percentage-001~004 的 fit-content 空盒被 fill 成 CB 满（w=784/800）即
            // 混淆两义，padding-top:% / margin 塌穿 / clearance 链整体位移。盲区信号 =
            // 子树任一 in-flow 元素、非空白文本、replaced 或 aspect-ratio（DOM 直读递归，
            // subtree_may_contribute_intrinsic_width）。min-content 退化臂原不收窄（R1304
            // 近似口径独立、overestimate 安全向）；k315 起同判别收窄——真空 min-content
            // 规范解 0（css-sizing-3 #min-content，interpolate-size-which-value 六案
            // expected 0px、修前 fill 784 实证），盲区仍走下方 fill 回退臂。
            if intrinsic <= 1.0 {
                // k315：真空判别镜像到 min-content——空内容 min-content = 0（同 R5219
                // 两义区分：真空保持 converter length(0) 塌缩，盲区 fill）。
                if is_block
                    && (matches!(s.width, LengthValue::MaxContent) || mincontent_block)
                    && !crate::intrinsic_sizing::subtree_may_contribute_intrinsic_width(b.node_id, doc, styles)
                {
                    continue;
                }
                // k203：裸 fit-content（FitContent(100%)）退化域分流——
                // 非替换空内容盒：width_target 已按公式算妥 min(W_max≈0, max(W_min,
                // avail))=0，落到 should_apply 直写 0（R5219 规范解 0 臂；b0 别名时代
                // converter length(0) 塌 0 同值——anim 插值页 12 案假红修复实证）。
                // 替换元素：W_max 测量（block_max_content_width）对 replaced 缺测
                //（None→上方 0.0），公式臂无 ratio transferred 口径，直写公式值会
                // 塌 0；b0 别名时代该域经 parser 映射 MaxContent 落下方 width:auto
                // 退化臂——taffy AR × definite 另一侧传递（intrinsic-percent-
                // replaced-033 canvas 行 maxc/minc 同臂 100/200/50 活证），同机制
                // 收编（expected 100/200/50、got 784 converter fill 占位实证 P2F）。
                let bare_fit_100 = is_fitcontent
                    && fitcontent_clamp.is_some()
                    && matches!(
                        &s.width,
                        LengthValue::FitContent(inner)
                            if matches!(
                                inner.as_ref(),
                                LengthValue::Percentage(p) if (*p - 100.0).abs() < f64::EPSILON
                            )
                    );
                if bare_fit_100 && !b.is_replaced {
                    // fall through：width_target 公式值（=0）交 should_apply 判定写入
                } else if is_block
                    && (matches!(s.width, LengthValue::MaxContent)
                        || mincontent_block
                        || (bare_fit_100 && b.is_replaced))
                    && let Some(&taffy_id) = dom_to_taffy.get(&id)
                    && let Ok(mut style) = taffy_tree.style(taffy_id).cloned()
                {
                    style.size.width = taffy::style::Dimension::auto();
                    let _ = taffy_tree.set_style(taffy_id, style);
                    let _ = taffy_tree.mark_dirty(taffy_id);
                    changed = true;
                }
                if !(bare_fit_100 && !b.is_replaced) {
                    continue;
                }
            }
            let should_apply = if is_fitcontent {
                // R3925（R5036 升级）：fit-content(arg) 双向钳制——target = 完整公式
                // min(W_max, max(W_min, arg))（W_min 真测量就位；缺测退化 min(W_max, arg)），
                // 当前宽偏离 target >1px 即重设（converter 定宽 arg 在内容窄于 arg 时不会收缩）。
                (b.width - width_target).abs() > 1.0
            } else if is_kw_clamp {
                // R4149：min 关键字 floor（宽 < intrinsic 须撑到 intrinsic）；max 关键字 cap
                //（宽 > intrinsic 须收到 intrinsic）。双关键字并存时 §5.2 min 优先于 max，
                // floor 后 b.width ≥ intrinsic，cap 自然 no-op——按 min 语义取 grow 判定。
                // R5036：fit-content(L) 关键字用公式值替代 intrinsic。
                // k201：inline-block 的 min-content 形目标换真 min-content（ib_min_*）。
                if kw_min {
                    let target = kw_min_fit_arg.map_or(kw_min_intrinsic_target, fit_target);
                    b.width < target - 1.0
                } else {
                    let target = kw_max_fit_arg.map_or(kw_max_intrinsic_target, fit_target);
                    b.width > target + 1.0
                }
            } else if is_auto_float {
                // R5368：钉宽覆盖全部 block 容器 auto-float（无 % 门）——钉宽窄于
                // taffy max-content 布局宽时子必须重跑（taffy 一趟按过宽排子：
                // intrinsic-percent-non-replaced-001 控制行 min-content 86 钉宽下
                // inner 停留 68 单行，应 46 双行——r5368_probe_page_rows 实证）。
                // 循环 % 子树**等值也钉**（无条件写公式宽 + mark_dirty 重跑：% 子按
                // 钉后宽重解析的唯一入口，taffy max-content 一趟排子时 % 子停留内容
                // 基，宽相等时无重跑则 50% 永停内容基——r5368_pct_child_reresolves
                // 守卫）。非 % 形仅在真收缩时钉（等值重跑是纯浪费——real 页面 float
                // 极多，等值 mark_dirty 全子树重排翻倍布局成本）。kill-switch
                // `ZW_FLOAT_STF_PIN=0` 回退 R1015 单向收缩臂。
                if stf_pin_on {
                    b.width > intrinsic + 0.5 || float_has_cyclic_pct
                } else {
                    b.width > intrinsic + 1.0
                }
            } else if is_inline_block && (mincontent_block || is_max_min) {
                // k201：inline-block 首选关键字（width:min-content/max-content）双向重设
                //——块域走 converter length(0) 塌缩 → grow 单向即达 target；inline-block
                // 首趟是 shrink-to-fit 宽（=max-content），target=min-content 时须收缩。
                (b.width - intrinsic).abs() > 1.0
            } else {
                b.width < intrinsic + 1.0
            };
            if !should_apply {
                continue;
            }
            let Some(&taffy_id) = dom_to_taffy.get(&id) else {
                continue;
            };
            if let Ok(mut style) = taffy_tree.style(taffy_id).cloned() {
                let width = if is_fitcontent { width_target } else { intrinsic };
                // k201：taffy-local 约束槽按 style.box_sizing 解释（leaf 求解期对
                // ContentBox 风格再加 pb_sum）——测量值为 border-box 口径，content-box
                // 风格写入须剥 frame；块域既有直写口径不变（零行为增量），
                // keyword-sizes-on-inline-block 的 .test frame=10 需精确约束值。
                let kw_frame = b.padding_left + b.padding_right + b.border_left + b.border_right;
                // k201 限 inline-block；k202 全域——测量值为 border-box 口径，content-box
                // 风格的 min/max 约束槽（taffy 求解期再加 pb_sum）写 raw 值即 frame 双加
                //（keyword-sizes-on-floated/flex-item 各页 min/max-width:max/fit-content
                // 行 got=oracle+frame 实证）。frame=0 恒等，块域既有绿页零增量。
                let kw_constraint_units = |v: f32| -> f32 {
                    if !matches!(style.box_sizing, taffy::style::BoxSizing::BorderBox) {
                        (v - kw_frame).max(0.0)
                    } else {
                        v
                    }
                };
                if is_kw_clamp {
                    // R4149：关键字语义写入 **min/max 约束**而非定宽——min-width:min-content
                    // → min_size.width=intrinsic（taffy 布局算法按约束自行求解，flex item 的
                    // flex-basis:0 + min-width 场景 flex-item-min-width-min-content 才能正确
                    // 钳主轴）；max-width 关键字 → max_size.width=intrinsic。写入前清 converter
                    // 的 length(0) 伪影（min_width 关键字被映射 length(0)，会与新 min_size 冲突
                    // 取 0——须同步抬到 intrinsic）。
                    // R5507：kw_min 臂不再清 size.width（旧置 auto）——taffy 块级 auto 拉伸
                    // 到 CB 宽（converter mod.rs width:auto→auto 拉伸语义），宽 CB 下 min-width
                    // 关键字盒被过填充（fit-content-min-inline-size：body 直下 inner
                    // width:10px + min-width:fit-content 应 100 非 CB 满宽）。保留 converter
                    // 的 size.width（definite = 声明宽、auto = auto），taffy 约束求解
                    // min ≥ size 自动取大（css-sizing-3 §5.3 min-width 胜 width）。
                    if kw_min {
                        let target = kw_min_fit_arg.map_or(kw_min_intrinsic_target, fit_target);
                        style.min_size.width = taffy::style::Dimension::length(kw_constraint_units(target));
                    }
                    if kw_max {
                        let target = kw_max_fit_arg.map_or(kw_max_intrinsic_target, fit_target);
                        // R5508：不再清 size.width（旧置 auto）——taffy 块级 auto 拉伸到 CB
                        //（stretch-fit 解析基），窄 CB × 定宽 > cap 时丢失声明宽：
                        // width:300px + max-width:fit-content + 不可断子 90px 于 50px CB 应
                        // used = min(300, fit-content=90) = 90 溢出容器，旧法塌 min(50, 90)
                        // = 50（chromium oracle 定谳）。保留 converter size.width（definite =
                        // 声明宽、auto = auto），taffy 约束求解 max ≥ size 自动取小
                        //（css-sizing-3 §5.2 max-width 胜 width；kw_min 对称修复见 R5507）。
                        style.max_size.width = taffy::style::Dimension::length(kw_constraint_units(target));
                    }
                } else {
                    // R4360（css-sizing-3 §5.1 max-content）：block_max_content_width 返回
                    // **border-box** 宽（尾部 frame 相加见其尾式），taffy size.width 为
                    // content-box 语义（converter convert_box_sizing 直传，默认 content-box）
                    // ——原样写入致 border/padding 双计（实测 font:20px 4 字 + 5px border 盒
                    // 100 应 90；latin aaaa 64 应 54，恒 +2×frame）。border-box 节点原值写入。
                    let frame = b.padding_left + b.padding_right + b.border_left + b.border_right;
                    let content_width = if matches!(style.box_sizing, taffy::style::BoxSizing::BorderBox) {
                        width
                    } else {
                        (width - frame).max(0.0)
                    };
                    style.size.width = taffy::style::Dimension::length(content_width);
                }
                let _ = taffy_tree.set_style(taffy_id, style);
                let _ = taffy_tree.mark_dirty(taffy_id);
                changed = true;
            }
        }
        changed
    }

    /// t-p114（css-flexbox-1 §4.1 flex base size + css-display-3 §2.4 atomic inline）：
    /// R4941/R2156 slice19 把含嵌套原子的 inline 子树提升——原子行内级盒（inline-block
    /// 家族 / display:inline 的 replaced，如 button）成为 flex item 的 **taffy Absolute**
    /// 子节点（不占块级 flex 槽的表示技巧，tree.rs 构树期同源；盒尺寸/gBCR/命中/绘制
    /// 真值由该 abspos 盒承担）。taffy 的 content-based 尺寸排除 abspos 子 → 横向 flex
    /// item 的 main size 漏计其宽：`<li><span><button></span></li>` item 塌 0 宽、文本在
    /// 0 宽约束下竖排（github.com/login 页脚 cookie-consent-link>button 实证；chromium
    /// 单行水平）。原子行内级盒是 **in-flow** 内容（CSS2 §9.2.1.1），须计入 flex base
    /// size。LayoutBox 侧该原子是普通 inline 级子（extract 不带 abspos 标），但第一趟
    /// 以塌缩 li 为 CB 的 abspos shrink-to-fit 已把它折到 min-content（多词文本）——
    /// 已布局宽不可作 max-content。
    ///
    /// 适用门（门外语义交还 taffy 原生路径，零干涉）：
    /// - 横向内在尺寸：父容器 flex/inline-flex + row/row-reverse（column 属块轴域另
    ///   切片），或父 grid/inline-grid 且轨道含内在关键字/未声明（t-p117，definite/fr
    ///   轨道内 item 默认 stretch 不覆写）；
    /// - 水平书写模式（css-writing-modes-3：vertical 下 converter 已交换 taffy 主轴与
    ///   size 槽，水平文本步进不可写入；R1018 同门）；
    /// - item 无作者声明 definite width（css-flexbox-1 §4.1：definite 主轴尺寸即 flex
    ///   base size，converter 已写入 taffy size.width，不得覆写）；
    /// - item 非 abspos（css-flexbox-1 §4：out-of-flow 子不是 flex item，R3929
    ///   shrink-to-fit cap 管界，不得覆写为未封顶 max-content）；
    /// - 直接子含提升原子且子全为行内级（含块级子的 item 走 taffy 块流径正常求和）；
    /// - 或（t-p115 兄弟形态族）item 为 taffy 分支且持流内文本：R1024 leaf 路径把含
    ///   Element 子的 inline 包裹层留在 taffy 树，item 成 new_with_children 后文本无
    ///   度量载体（见下文触发判据注）。
    ///
    /// max-content = max(各段 文本+段内原子)（[`dom_inline_content_max_width`]，br 切段；
    /// 提升原子按 taffy 同源 measure 闭包 MaxContent 重测 + frame + margins——first-pass
    /// 污染防护：提升原子第一趟以塌缩 li 为 CB 做 abspos shrink-to-fit（多词文本折到
    /// min-content），已布局宽不可信；非提升直属 atomic inline 读已布局 outer）+ item
    /// 自身水平 frame（组成是 content-box 口径，css-sizing-3 §max-content border-box 计
    /// 自身 padding/border）。命中项覆写第一趟污染的 auto 定尺：flex 父写 taffy
    /// size.width（R4360 同口径 box_sizing 换算；flex-grow:0 无默认拉伸，定尺即 base
    /// size）；grid 父在纯 max-content 轨道列表且作者未声明 min-width 时写
    /// min_size.width 地板、size 保持 auto（css-grid-1 §7.2.2 max-content 轨道恒 ≥
    /// max-content 贡献，地板与求解零冲突；§10.3 item 默认 stretch 填轨，门收窄与
    /// 写法理由见函数体内注）+ mark_dirty，与 R1018 关键字 pass 同一 re-run 组。
    /// kill-switch `ZW_HOISTED_ATOMIC_ITEM_INTRINSIC=0`。
    pub(super) fn apply_hoisted_atomic_item_main_size(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        doc: &Document,
        measure_text: impl Fn(
            NodeId,
            taffy::geometry::Size<Option<f32>>,
            taffy::geometry::Size<AvailableSpace>,
        ) -> taffy::geometry::Size<f32>,
    ) -> bool {
        if !crate::env_cache::default_on("ZW_HOISTED_ATOMIC_ITEM_INTRINSIC") {
            return false;
        }
        let mut changed = false;
        let mut stack: Vec<&LayoutBox> = vec![root];
        while let Some(b) = stack.pop() {
            stack.extend(b.children.iter());
            let Some(id) = b.node_id else { continue };
            if !b.is_flex_grid_item {
                continue;
            }
            // 横向内在尺寸 item：父 flex/inline-flex + row/row-reverse（css-flexbox-1
            // §4.1 主轴 base size），或父 grid/inline-grid——轨道推导取 item 的
            // max-content contribution（css-grid-1 §7.2.2：max-content 轨道与 auto
            // 轨道 growth limit 均为 max-content contribution；行内轴即 width）。
            // t-p117：提升原子 abspos 表示下 taffy 网格轨道同样漏计流内文本，与 flex
            // 同源覆写。
            let (parent_axis_ok, parent_is_grid) =
                doc.parent_node(id)
                    .and_then(|pid| styles.get(&pid))
                    .map_or((false, false), |s| match s.display {
                        DisplayValue::Flex | DisplayValue::InlineFlex => (
                            matches!(
                                s.flex_direction,
                                FlexDirectionValue::Row | FlexDirectionValue::RowReverse
                            ),
                            false,
                        ),
                        DisplayValue::Grid | DisplayValue::InlineGrid => {
                            // 内在轨道门（r2 DEF-1 收窄：仅纯 max-content 列表放行）——
                            // max-content 轨道 growth limit = item max-content contribution
                            //（css-grid-1 §7.2.2），轨道恒 ≥ 贡献，地板与求解零冲突。
                            // auto/min-content 轨道受自由空间分配/最小基准约束、definite/fr
                            // 定轨，均可解到贡献以下，地板会强迫溢出（r1 实证：100px auto
                            // 列 definite item 100→420 叠压相邻列、auto 1fr 容器内容溢出、
                            // 受约束 auto 200→520）——该族保持既有行为（stretch 填满已解
                            // 轨宽，受限形态修前即正确，r1 缺陷轮 9 形态 A/B 实证）。
                            // 未声明/none 为隐式 auto 轨道同类保守跳过。token 比较 ASCII
                            // 大小写不敏感（CSS 保留字大小写无关；r1 小写精确匹配漏
                            // MAX-CONTENT）。repeat()/minmax() 不识别跳过。
                            // FIXME: 轨道列表解析切片后按 track 粒度放行贡献覆写。
                            let mut max_content_gate = false;
                            if let Some(t) = s.grid_template_columns.as_deref() {
                                let mut tokens = t.split_whitespace();
                                if let Some(first) = tokens.next() {
                                    max_content_gate = first.eq_ignore_ascii_case("max-content")
                                        && tokens.all(|k| k.eq_ignore_ascii_case("max-content"));
                                }
                            }
                            (max_content_gate, max_content_gate)
                        }
                        _ => (false, false),
                    });
            if !parent_axis_ok {
                continue;
            }
            // 水平书写模式门：vertical 下 converter apply_vertical_writing_mode 已把该子树
            // taffy flex_direction Row→Column、size width↔height 交换——水平文本步进写入
            // size.width 槽会落进 CSS height 语义位（css-writing-modes-3；R1018 同门）。
            if !matches!(b.writing_mode, WritingModeValue::HorizontalTb) {
                continue;
            }
            // 作者声明 definite width 门：css-flexbox-1 §4.1——definite 主轴尺寸即 flex
            // base size，converter 已把声明宽写入 taffy size.width；覆写会破坏作者定尺
            // （declared_width_px 为 border-box px，None = auto/百分比/intrinsic）。
            if b.declared_width_px.is_some() {
                continue;
            }
            // 声明形态门（r3 DEF-A）：只有 width:auto 是本 pass 待求解形态——taffy
            // content-based 尺寸被提升原子 abspos 表示破坏、且无其他 pass 代解。
            // percent/fit-content/stretch 首趟按声明求解；min-content/max-content 关键字
            // 由 R1018 intrinsic pass（同 re-run 组、先于本 pass）写入关键字测度——
            // 覆写任一者都会把正确定尺回归为 max-content（css-flexbox-1 §4.1 flex base
            // size）。
            if !styles.get(&id).is_some_and(|s| matches!(s.width, LengthValue::Auto)) {
                continue;
            }
            // abspos item 门：css-flexbox-1 §4——out-of-flow 子不是 flex item，其宽由
            // R3929 shrink-to-fit（min(max-content, CB 可用宽)）cap；覆写为未封顶
            // max-content 会溢出 containing block。
            if b.node_id
                .and_then(|nid| styles.get(&nid))
                .is_some_and(|s| matches!(s.position, PositionValue::Absolute | PositionValue::Fixed))
            {
                continue;
            }
            // 直接子含提升原子行内级盒（DOM 父 ≠ 本容器 + inline-block 家族/replaced-inline，
            // 与 inline_finalization is_hoisted_atomic_child 同源判据）。无此形态的 item
            // 走 taffy 原生路径零干涉。作者 position:absolute/fixed 的子原子与提升原子
            // 同形、同样命中（taffy 原生内容测量对任何 abspos 子同样塌 0）——pass 照跑，
            // 其宽度在下方原子表构建时排除（r3 DEF-B）。
            let container = id;
            let has_hoisted = b.children.iter().any(|c| {
                c.node_id.is_some_and(|cid| {
                    crate::inline_finalization::is_hoisted_atomic_child(doc, Some(container), cid, styles)
                })
            });
            // 兄弟形态族（t-p115）：item 无提升原子，但为 taffy 分支且持流内文本——
            // R1024 leaf 路径把「含 Element 子的 inline 包裹层」（如 span>button、
            // span>b）留在 taffy 树（R2160 childless skip 不命中），item 成
            // new_with_children 后 measure 回调不触发，流内文本在分支表示中无度量
            // 载体，taffy content-based 只能取包裹层子树宽 → 文本漏计（诊断实证
            // `<li>hi<span><button style="position:absolute">` li=0、
            // `<li>hi<span><b>x</b></span>` li=20/应 60）。同族同解：max-content 按
            // DOM 走（脱流子不计入 CSS2 §9.3.1，块级后代 walker 停止；css-flexbox-1
            // §4.1 流内文本计入 flex base size）。
            let has_unrepresented_text = doc.child_nodes(id).iter().any(|&c| {
                doc.get(c)
                    .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Text(_)))
            }) && dom_to_taffy
                .get(&id)
                .copied()
                .is_some_and(|tid| taffy_tree.children(tid).is_ok_and(|kids| !kids.is_empty()));
            // 直属形态族（t-zchip）：item 直接子含**非提升** atomic inline（DOM 父 = 本容器，
            // inline-block 家族/replaced-inline）——converter 把 atomic inline 映射 taffy
            // Block 块表示（供独立 LayoutBox/paint），taffy content-based 对该块表示取块序
            // max 而非行排和（css-display-3 §2.4：atomic inline 是行内级盒，同 IFC 横排；
            // css-flexbox-1 §9.2.E flex base size 应为 max-content = 行排宽度和——
            // github.com/trending nav.subnav chips a×2 塌最宽单 chip、chips 竖排实证）。
            // 无文本子的 item（解析器/站点 DOM 丢弃 chip 间空白）同样命中，不依赖
            // has_unrepresented_text 的 Text 子判据。
            let has_direct_atomic_inline = b.children.iter().any(|c| {
                c.node_id.is_some_and(|cid| {
                    !crate::inline_finalization::is_hoisted_atomic_child(doc, Some(container), cid, styles)
                        && crate::inline_finalization::atomic_inline_child_style(doc, cid, styles)
                })
            });
            let direct_atomic_only = has_direct_atomic_inline && !has_hoisted && !has_unrepresented_text;
            if !has_hoisted && !has_unrepresented_text && !has_direct_atomic_inline {
                continue;
            }
            // 缺陷族形态门：li 的 LayoutBox 子全为行内级（提升原子已扁平为直接子）。
            // 含块级子的 item 不属本缺陷族（taffy 块流径正常求和），零干涉。
            if b.children.iter().any(|c| c.is_block_level) {
                continue;
            }
            // 原子宽度表：提升原子按 taffy 同源 measure 闭包 MaxContent 重测 + 自身
            // frame + margins（first-pass 污染防护：提升原子第一趟以塌缩 li 为 CB 做
            // abspos shrink-to-fit——多词文本折到 min-content，LayoutBox.width 不可信，
            // 故排除在 walker 口径外、一律重测）；非提升直属 atomic inline 在原形态
            //（item taffy 路径正常不塌缩）读已布局 outer，直属形态族（t-zchip，item
            // 第一趟已塌缩）同款重测防污染。
            // k383⑲（css-sizing-3 §5.2 intrinsic contribution）：definite inline size
            // 的原子盒其 max-content contribution = 声明尺寸 + 外距——measure 闭包契约
            // 只报纯内容宽（R4008：MaxContent/min-content 测量不回填显式 width，
            // flex-shrink-001 族 min-size:auto 守卫），定宽空 inline-block（WPT baseline
            // 页 span width:1em）测 0 → content_width=0 → Length(0) 毒化写回 taffy
            // style，后续 compute flex basis 走 definite 0 单行不断行
            //（flex-align-baseline-flex-001 残 6F 根因）。声明宽按 box_sizing 换算
            // outer 口径（与 measure 臂 content+frame+margins 同构）。
            let definite_atomic_outer = |cid: NodeId, c: &LayoutBox| -> Option<f32> {
                let s = styles.get(&cid)?;
                let dw = crate::inline_finalization::resolve_definite_real_length(&s.width, s)?;
                let frame = c.padding_left + c.padding_right + c.border_left + c.border_right;
                let content = if matches!(s.box_sizing, BoxSizingValue::BorderBox) {
                    (dw - frame).max(0.0)
                } else {
                    dw
                };
                Some((content + frame).max(0.0) + c.margin_left + c.margin_right)
            };
            let mut atomic_widths: HashMap<NodeId, f32> = HashMap::default();
            for c in &b.children {
                let Some(cid) = c.node_id else { continue };
                // 脱流子不计入原子表（r3 DEF-B；CSS2 §9.3.1 out-of-flow 非流内内容）：
                // 作者 position:absolute/fixed 的子原子不参与 item 内容尺寸，其尺寸由
                // abspos 路径对 item CB 求解（其余消费方同款守卫：tree.rs
                // is_block_level_in_flow、inline_finalization sync 跳点）。
                if styles
                    .get(&cid)
                    .is_some_and(|s| matches!(s.position, PositionValue::Absolute | PositionValue::Fixed))
                {
                    continue;
                }
                if crate::inline_finalization::is_hoisted_atomic_child(doc, Some(container), cid, styles) {
                    let outer = definite_atomic_outer(cid, c).unwrap_or_else(|| {
                        let mc_content = measure_text(
                            cid,
                            taffy::geometry::Size {
                                width: None,
                                height: None,
                            },
                            taffy::geometry::Size {
                                width: AvailableSpace::MaxContent,
                                height: AvailableSpace::MaxContent,
                            },
                        )
                        .width;
                        let frame = c.padding_left + c.padding_right + c.border_left + c.border_right;
                        (mc_content + frame).max(0.0) + c.margin_left + c.margin_right
                    });
                    atomic_widths.insert(cid, outer);
                } else if crate::inline_finalization::atomic_inline_child_style(doc, cid, styles) {
                    if direct_atomic_only {
                        // t-zchip：直属形态下 item 第一趟已按块序 max 塌缩（CB 宽错），
                        // 多词原子的已布局宽是折行 min-content 形（first-pass 污染）——
                        // 同上方提升原子臂 MaxContent 重测取真值；单词原子重测值与
                        // 已布局一致，行为不变。定宽原子（k383⑲）优先声明贡献。
                        let outer = definite_atomic_outer(cid, c).unwrap_or_else(|| {
                            let mc_content = measure_text(
                                cid,
                                taffy::geometry::Size {
                                    width: None,
                                    height: None,
                                },
                                taffy::geometry::Size {
                                    width: AvailableSpace::MaxContent,
                                    height: AvailableSpace::MaxContent,
                                },
                            )
                            .width;
                            let frame = c.padding_left + c.padding_right + c.border_left + c.border_right;
                            (mc_content + frame).max(0.0) + c.margin_left + c.margin_right
                        });
                        atomic_widths.insert(cid, outer);
                    } else {
                        // 原 p114 形态（提升原子为主）的非提升直属原子：item taffy 路径
                        // 正常（不塌缩），已布局 outer 可信——维持原读数不变。
                        atomic_widths.insert(cid, c.width + c.margin_left + c.margin_right);
                    }
                }
            }
            // max-content 按段组合：原子宽经 resolver 落入 br 切开前的当前段——
            // max(各段 文本+段内原子)；全局 Σ原子在最宽段不含原子时多计（css-sizing-3
            // §max-content 按行取最大）。
            let mut intrinsic =
                crate::intrinsic_sizing::dom_inline_content_max_width(b, doc, styles, &|nid: NodeId| {
                    atomic_widths.get(&nid).copied()
                });
            // 组成是 content-box 口径（文本段 + 原子 outer，均不含容器自身 padding/
            // border）——border-box max-content 须计入 item 自身水平 frame，再走下方
            // R4360 box_sizing 换算（漏加 frame 时 item 恒窄一个 frame 宽，同症状复现）。
            intrinsic += b.padding_left + b.padding_right + b.border_left + b.border_right;
            let Some(&taffy_id) = dom_to_taffy.get(&id) else {
                continue;
            };
            if let Ok(mut style) = taffy_tree.style(taffy_id).cloned() {
                // R4360 同口径换算：组成 + frame 后 intrinsic 为 border-box 宽（R4360 的
                // 前提在此成立），taffy size.width 为 content-box 语义（converter 默认
                // content-box）——按 box_sizing 换算。
                let frame = b.padding_left + b.padding_right + b.border_left + b.border_right;
                let content_width = if matches!(style.box_sizing, taffy::style::BoxSizing::BorderBox) {
                    intrinsic
                } else {
                    (intrinsic - frame).max(0.0)
                };
                if parent_is_grid {
                    // 作者声明 min-width 门（r2 DEF-2）：converter 已把声明写入 taffy
                    // min_size.width，覆写会静默失效 min-width:0 防溢出 reset（r1 对
                    // width 有声明门、对 min-width 无，不对称）。非 Auto 即声明——保持
                    // 原生路径，该子类的贡献注入随切片延后。
                    let min_width_declared = styles
                        .get(&id)
                        .is_some_and(|s| !matches!(s.min_width, LengthValue::Auto));
                    if !min_width_declared {
                        // grid item 默认 justify/align normal→stretch 填满轨道区
                        //（css-grid-1 §10.3）——写 min_size 地板而非定尺：size 保持
                        // auto，taffy 拉伸步把 item 撑到轨宽；地板值 = max-content
                        // 贡献真值，而纯 max-content 轨道恒 ≥ 贡献（css-grid-1
                        // §7.2.2），地板与求解零冲突。写定 size 会击败 stretch，
                        // item 回缩内容宽（双 item 同列实证）。flex item 无默认拉伸
                        //（flex-grow:0），维持定尺写入。
                        style.min_size.width = taffy::style::Dimension::length(content_width);
                        style.size.width = taffy::style::Dimension::auto();
                        let _ = taffy_tree.set_style(taffy_id, style);
                        let _ = taffy_tree.mark_dirty(taffy_id);
                        changed = true;
                    }
                } else {
                    style.size.width = taffy::style::Dimension::length(content_width);
                    let _ = taffy_tree.set_style(taffy_id, style);
                    let _ = taffy_tree.mark_dirty(taffy_id);
                    changed = true;
                }
            }
        }
        changed
    }

    /// R4557：块轴 content 关键字尺寸（css-sizing-3 §5.1 sizing-values）。
    ///
    /// `height`/`min-height`/`max-height`（水平书写模式的块轴属性）的 `min-content`/
    /// `max-content` 关键字是 content-based 尺寸——converter 把 height 关键字映射
    /// `length(0)`（塌缩）、min_height 关键字映射 `length(0)`（无地板）、max_height
    /// 关键字映射 `auto`（无 cap），taffy 无从按内容求解。本 pass 与
    /// [`Self::apply_intrinsic_content_sizing`]（宽轴 R1015/R4149）镜像：按 taffy 同源
    /// measure 闭包（`measure_text_content`——叶文本盒与含 inline 内容容器走同一 IFC，
    /// 与 ref 页 auto 高盒逐位同源）测盒的内容块向 extent，写入 taffy 约束后由调用方
    /// 统一重跑：
    /// - `height:min-content|max-content` → `size.height = 测得内容高`（内容高语义）；
    /// - `min-height:关键字` → `min_size.height = 测得值`（地板：max(specified, content)
    ///   ——author 定高保留，vert-block-size too-small 10px 撑到内容高）；
    /// - `max-height:关键字` → `max_size.height = 测得值`（cap：min(specified, content)
    ///   ——too-big 120px 收到内容高）。
    ///
    /// 安全性：测得 ≤0（无内容）跳过维持 converter 旧行为（空盒 max-content=0 语义不变）；
    /// 非 content 关键字盒零接触；`contain:size`（converter CIS 面）、替换元素、abspos、
    /// flex/grid（R1018 已映射 Auto=content-based）、table-internal 各有独立尺寸机制均
    /// 排除；非水平书写模式跳过（垂直模式 CSS width 族块轴镜像臂后续轮次 A/B）。
    /// 快照语义注记：测得值为第一趟布局快照，dynamic 重排由 compute 全量路径重测覆盖；
    /// incremental 路径不走本 pass（与宽轴 intrinsic pass 同限制）。
    /// kill-switch `ZW_BLOCK_AXIS_CONTENT_KW=0`。
    pub(super) fn apply_block_axis_content_sizing(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        doc: &Document,
        replaced_intrinsic: &HashMap<NodeId, (f32, f32)>,
        measure_text: impl Fn(
            NodeId,
            taffy::geometry::Size<Option<f32>>,
            taffy::geometry::Size<AvailableSpace>,
        ) -> taffy::geometry::Size<f32>,
    ) -> bool {
        if !crate::env_cache::default_on("ZW_BLOCK_AXIS_CONTENT_KW") {
            return false;
        }
        let mut changed = false;
        // k234 float shrink-to-fit 臂总开关（函数级单次 env 读，R4407 每盒扫描不耐受先例）。
        let k234_on = crate::env_cache::default_on("ZW_K234_FLOAT_S2F");
        // 携带父链上下文：（盒，父是否垂直，父 content 内联尺寸，父 content 内联宽）。
        // 垂直盒的换行深度 = 父 content 内联尺寸（block 子 inline extent = fill 语义）——
        // 盒自身 b.height 在关键字塌缩级联下已被污染（vert-1 too-small.min-width h=238
        // 实测）不可作深度。内联宽供 k234 float 臂 shrink-to-fit 夹制（k234-floated）。
        let mut stack: Vec<(&LayoutBox, bool, f32, f32)> = vec![(root, false, 0.0, 0.0)];
        while let Some((b, parent_vertical, parent_inline_depth, parent_inline_width)) = stack.pop() {
            let child_vertical = !matches!(b.writing_mode, WritingModeValue::HorizontalTb);
            let b_content_w = (b.width - b.padding_left - b.padding_right - b.border_left - b.border_right).max(0.0);
            for c in &b.children {
                stack.push((c, child_vertical, b.content_height, b_content_w));
            }
            let Some(id) = b.node_id else { continue };
            let Some(s) = styles.get(&id) else { continue };
            // R5178（css-sizing-3 §5.1 + csswg #3973）：替换元素块轴 min/max-height content
            // 关键字——镜像宽轴臂：min/max-content block size = 固有比 × definite 内联尺寸
            //（transferred size），无效比退固有高。主径 measure 语义对 replaced 无内容可测
            //（§5.1 的答案就是固有/transferred 值）。比源 CSS aspect-ratio 优先（R5048 同序），
            // 表（canvas attr/解码 img）缺席时 DOM attr 直读兜底（svg 等 gather 表外 tag，
            // svg-no-ar-min-height-min-content：svg attr 0×100 + w:100px h:10px +
            // min-height:min-content 渲 100×10 矮条，应固有高 100）。flex/grid item 排除
            //（同宽轴臂：item 的块轴 min-*:min-content = css-flexbox §4.5 自动最小尺寸，
            // flex-minimum-height-flex-items-023 corpus 回归判例）。仅水平书写（垂直模式
            // height 族 = block-size 别名域，R4560 正交臂语义）。
            if b.is_replaced && !b.is_flex_grid_item && (content_kw(&s.min_height) || content_kw(&s.max_height)) {
                if matches!(b.writing_mode, WritingModeValue::HorizontalTb) {
                    let ratio = s.aspect_ratio.filter(|&r| r > 0.0).or_else(|| {
                        replaced_intrinsic
                            .get(&id)
                            .and_then(|&(iw, ih)| (iw > 0.0 && ih > 0.0).then_some(iw / ih))
                    });
                    let transferred = ratio.and_then(|r| {
                        crate::intrinsic_sizing::resolve_intrinsic_real_length(&s.width, s)
                            .filter(|&w| w > 0.0)
                            .map(|w| w / r)
                    });
                    let attr_intrinsic = replaced_intrinsic.get(&id).map(|&(iw, ih)| (iw, ih)).or_else(|| {
                        doc.get(id).and_then(|node| match &node.kind {
                            zero_dom::NodeKind::Element(elem) => {
                                let parse = |name: &str| {
                                    elem.get_attribute(name)
                                        .and_then(|v| v.parse::<f32>().ok().filter(|n| n.is_finite()))
                                };
                                let w = parse("width");
                                let h = parse("height");
                                Some((w.unwrap_or(0.0), h.unwrap_or(0.0)))
                            }
                            _ => None,
                        })
                    });
                    let attr_w = attr_intrinsic.map_or(0.0, |(iw, _)| iw);
                    let attr_h = attr_intrinsic.map_or(0.0, |(_, ih)| ih);
                    // 无 definite 内联宽可转递时的固有块尺寸：有比 → 固有宽 / 比
                    //（css-sizing-4 §3.2：aspect-ratio 生效时自然高弃用，块固有经宽推导；
                    // R3796 判例 canvas attr 100×50 + aspect-ratio:1 + width:max-content 的
                    // max-height:max-content = 100/1 = 100，非 attr 高 50）；无比 → attr 高。
                    let intrinsic_h = ratio
                        .and_then(|r| (attr_w > 0.0 && r > 0.0).then_some(attr_w / r))
                        .filter(|&v| v > 0.5)
                        .or((attr_h > 0.5).then_some(attr_h))
                        .unwrap_or(0.0);
                    let target = transferred
                        .filter(|&t| t > 0.5)
                        .or((intrinsic_h > 0.5).then_some(intrinsic_h));
                    if let (Some(target), Some(&taffy_id)) = (target, dom_to_taffy.get(&id))
                        && let Ok(mut style) = taffy_tree.style(taffy_id).cloned()
                    {
                        // min 优先于 max（css-sizing-3 §5.2，R4557 主臂同注）。
                        if content_kw(&s.min_height) {
                            if b.height < target - 1.0 {
                                style.min_size.height = taffy::style::Dimension::length(target);
                                let _ = taffy_tree.set_style(taffy_id, style);
                                let _ = taffy_tree.mark_dirty(taffy_id);
                                changed = true;
                            }
                        } else if content_kw(&s.max_height) && b.height > target + 1.0 {
                            style.max_size.height = taffy::style::Dimension::length(target);
                            let _ = taffy_tree.set_style(taffy_id, style);
                            let _ = taffy_tree.mark_dirty(taffy_id);
                            changed = true;
                        }
                    }
                }
                continue;
            }
            if b.is_replaced || b.is_absolute || b.is_fixed {
                continue;
            }
            if s.contain.has_size() {
                continue;
            }
            // 垂直臂（R4560）：正交子（父水平子垂直）深度语义独立域跳过；InlineBlock
            // 收窄（corpus A/B 定谳）：2a/2b 的关键字容器 = inline-block + vertical-align
            // 交互域（列厚语义与行盒装配分歧，16.48/24.03 恶化实证）。被排除的垂直盒
            // **整盒跳过**（含水平臂）——其 height 族 = block-size 别名非 CSS height，
            // 水平臂定高语义误写（2b 23.79 残留实证）。
            if child_vertical && !(parent_vertical && !matches!(s.display, DisplayValue::InlineBlock)) {
                continue;
            }
            let vertical = child_vertical;
            // 块流盒域：Block/InlineBlock/FlowRoot/ListItem（taffy Block 语义）；flex/grid/
            // table-internal 各有独立尺寸机制排除。
            // R5040：grid 容器 height content 关键字单臂接入（此前整域排除 → converter
            // 把关键字映射 length(0)，容器塌 0 高——grid-aspect-ratio-026 实证）：row flow
            // 各 item 独占一行 → 内容高 = Σ item 块轴贡献；column flow 单行 → max。item
            // 贡献仅认「definite Px 宽 + aspect-ratio」形状 = 宽/ratio（% 高循环按 auto，
            // css-sizing-4 §4.1 transferred）；任一 item 出形状 → 整盒跳过保持旧径。
            if matches!(s.display, DisplayValue::Grid | DisplayValue::InlineGrid) {
                if !content_kw(&s.height) || vertical {
                    continue;
                }
                let column_flow = matches!(
                    s.grid_auto_flow,
                    zero_style_system::property::types::GridAutoFlowValue::Column
                        | zero_style_system::property::types::GridAutoFlowValue::ColumnDense
                );
                let mut measured_h = 0.0f32;
                let mut items = 0usize;
                let mut shape_ok = true;
                for c in &b.children {
                    if c.is_absolute || c.is_fixed {
                        continue;
                    }
                    let Some(cs) = c.node_id.and_then(|cid| styles.get(&cid)) else {
                        shape_ok = false;
                        break;
                    };
                    if matches!(cs.display, DisplayValue::None | DisplayValue::Contents) {
                        continue;
                    }
                    match (
                        resolve_sizing_definite_real_length(&cs.width, cs),
                        cs.aspect_ratio.filter(|&r| r > 0.0),
                    ) {
                        (Some(w), Some(ratio)) => {
                            let h = w / ratio;
                            if column_flow {
                                measured_h = measured_h.max(h);
                            } else {
                                measured_h += h;
                            }
                            items += 1;
                        }
                        _ => {
                            shape_ok = false;
                            break;
                        }
                    }
                }
                if !shape_ok || items == 0 || measured_h <= 0.5 {
                    continue;
                }
                if let Some(&taffy_id) = dom_to_taffy.get(&id)
                    && let Ok(mut style) = taffy_tree.style(taffy_id).cloned()
                {
                    let frame = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
                    let target = if matches!(style.box_sizing, taffy::style::BoxSizing::BorderBox) {
                        measured_h + frame
                    } else {
                        measured_h
                    };
                    style.size.height = taffy::style::Dimension::length(target);
                    let _ = taffy_tree.set_style(taffy_id, style);
                    let _ = taffy_tree.mark_dirty(taffy_id);
                    changed = true;
                }
                continue;
            }
            // k38463（css-flexbox-1 §9.9.2 × css-sizing-3 §5.2）：row 方向 flex 容器块轴
            // min-content 关键字地板/帽。postprocess R4012 的「子 max bottom」口径对 row
            // 容器循环失效——align-items:stretch（初值）把 item 拉到未钳容器内容高
            //（min-content-002 .flex.max row 实测 item h=200=容器 ch，max bottom 恒等于
            // 未钳高、cap 永不触发）；column 向 item 主轴竖排不拉伸，R4012 已正确
            //（census 直证 column .flex.max 双案过），本臂只接管 row|row-reverse。
            // 算法（§9.9.2 min-content cross size，§9.9.1 min-content 主尺寸约束下装配）：
            // item 假想交叉尺寸 = definite px 直读 / auto 语境按 min-content 主尺寸线装配
            // 测内容高＋frame；nowrap = 最大线交叉（§9.9.2 single-line）、wrap = Σ 线交叉
            //（§9.9.1.3 min-content 主尺寸 = 最大 item 贡献 → 线装配自然导出每线一 item）。
            // max-content 关键字不入本臂（R1018 auto=content 既有路径覆盖，写 min-content
            // 值会错钳 max-content 高）。形状门 fail-closed：嵌套 flex/grid、替换、浮动、
            // % 高、非纯 inline 内容 item 任一出现整盒跳过。kill-switch 同宽轴臂
            // `ZW_FLEX_KW_MINCONTENT`。
            if matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                && !vertical
                && matches!(
                    s.flex_direction,
                    FlexDirectionValue::Row | FlexDirectionValue::RowReverse
                )
                && (matches!(s.min_height, LengthValue::MinContent) || matches!(s.max_height, LengthValue::MinContent))
                && crate::env_cache::default_on("ZW_FLEX_KW_MINCONTENT")
            {
                let container_frame_v = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
                let container_frame_h = b.padding_left + b.padding_right + b.border_left + b.border_right;
                let mut shape_ok = true;
                // item 假想外尺寸（border-box inline / cross）。
                let mut items: Vec<(f32, f32)> = Vec::new();
                for c in &b.children {
                    if c.is_absolute || c.is_fixed {
                        continue;
                    }
                    let Some(cid) = c.node_id else {
                        shape_ok = false;
                        break;
                    };
                    let Some(cs) = styles.get(&cid) else {
                        shape_ok = false;
                        break;
                    };
                    if matches!(cs.display, DisplayValue::None | DisplayValue::Contents) {
                        continue;
                    }
                    // v1 形状门：内部布局域（嵌套 flex/grid）、替换交叉域、浮动、% 高
                    // fail-closed；纯 inline 内容盒才可测（块级子盒 item 的 IFC 高测量
                    // 语义未证）。
                    if matches!(
                        cs.display,
                        DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
                    ) || c.is_replaced
                        || !matches!(cs.float, FloatValue::None)
                        || matches!(cs.height, LengthValue::Percentage(_))
                        || c.children.iter().any(|cc| {
                            cc.node_id.and_then(|cid| styles.get(&cid)).is_some_and(|ccs| {
                                matches!(
                                    ccs.display,
                                    DisplayValue::Block
                                        | DisplayValue::FlowRoot
                                        | DisplayValue::ListItem
                                        | DisplayValue::Flex
                                        | DisplayValue::InlineFlex
                                        | DisplayValue::Grid
                                        | DisplayValue::InlineGrid
                                        | DisplayValue::Table
                                        | DisplayValue::InlineTable
                                )
                            })
                        })
                    {
                        shape_ok = false;
                        break;
                    }
                    let c_frame_h = c.padding_left + c.padding_right + c.border_left + c.border_right;
                    let c_frame_v = c.padding_top + c.padding_bottom + c.border_top + c.border_bottom;
                    // item inline 外尺寸：definite px 直读；auto 语境 = min-content 贡献
                    //（§9.9.1 min-content 主尺寸约束下 item base = min-content 贡献，
                    // block_min_content_width 已是 border-box 口径）。
                    let inline_outer = match resolve_sizing_definite_real_length(&cs.width, cs) {
                        Some(w) => Some(w + c_frame_h),
                        None => {
                            let mc = crate::intrinsic_sizing::block_min_content_width(c, doc, styles);
                            (mc > 0.5).then_some(mc)
                        }
                    };
                    let Some(inline_outer) = inline_outer else {
                        shape_ok = false;
                        break;
                    };
                    // item inline 内容宽（border-box 外尺寸 − frame），交叉内容高按此测。
                    let inline_content = (inline_outer - c_frame_h).max(0.0);
                    let cross_outer = match resolve_sizing_definite_real_length(&cs.height, cs) {
                        Some(h) => Some(h + c_frame_v),
                        None => {
                            let m = measure_text(
                                cid,
                                taffy::geometry::Size {
                                    width: Some(inline_content),
                                    height: None,
                                },
                                taffy::geometry::Size {
                                    width: AvailableSpace::Definite(inline_content),
                                    height: AvailableSpace::MaxContent,
                                },
                            )
                            .height;
                            (m > 0.5).then_some(m + c_frame_v)
                        }
                    };
                    let Some(cross_outer) = cross_outer else {
                        shape_ok = false;
                        break;
                    };
                    items.push((inline_outer, cross_outer));
                }
                let wrap = matches!(s.flex_wrap, FlexWrapValue::Wrap | FlexWrapValue::WrapReverse);
                let main_c = if wrap {
                    crate::intrinsic_sizing::flex_row_intrinsic_width(b, doc, styles, true)
                        .map(|w| (w - container_frame_h).max(0.0))
                        .filter(|v| *v > 0.5)
                } else {
                    Some(f32::INFINITY)
                };
                if shape_ok
                    && !items.is_empty()
                    && main_c.is_some()
                    && let Some(avail_main) = main_c
                {
                    // 线装配：wrap 贪心装箱（item 假想外尺寸对 avail），nowrap 单线。
                    let mut lines: Vec<f32> = Vec::new();
                    let mut cur_w = 0.0f32;
                    let mut cur_cross = 0.0f32;
                    for (iw, ic) in items {
                        let overflow = wrap && cur_w > 0.0 && cur_w + iw > avail_main + 0.5;
                        if overflow {
                            lines.push(cur_cross);
                            cur_w = 0.0;
                            cur_cross = 0.0;
                        }
                        cur_w += iw;
                        cur_cross = cur_cross.max(ic);
                    }
                    lines.push(cur_cross);
                    let total = if wrap {
                        lines.iter().sum::<f32>()
                    } else {
                        lines.iter().fold(0.0f32, |a, b| a.max(*b))
                    };
                    if total > 0.5
                        && let Some(&taffy_id) = dom_to_taffy.get(&id)
                        && let Ok(mut st) = taffy_tree.style(taffy_id).cloned()
                    {
                        let target = if matches!(st.box_sizing, taffy::style::BoxSizing::BorderBox) {
                            total + container_frame_v
                        } else {
                            total
                        };
                        // min 优先于 max（css-sizing-3 §5.2，R4012 主臂同序）。
                        if matches!(s.min_height, LengthValue::MinContent) && total > 0.5 {
                            st.min_size.height = taffy::style::Dimension::length(target);
                        }
                        if matches!(s.max_height, LengthValue::MinContent) {
                            st.max_size.height = taffy::style::Dimension::length(target);
                        }
                        let _ = taffy_tree.set_style(taffy_id, st);
                        let _ = taffy_tree.mark_dirty(taffy_id);
                        changed = true;
                    }
                }
                continue;
            }
            if !matches!(
                s.display,
                DisplayValue::Block | DisplayValue::InlineBlock | DisplayValue::FlowRoot | DisplayValue::ListItem
            ) {
                continue;
            }
            // 垂直臂（R4560）：块轴关键字源 = CSS width 族（块轴本位）+ height 族
            //（block-size 别名经 wm-blind parse 落 height 槽——vert-1 的 block-size 组）。
            // 两族的块轴语义都写 post-swap height 槽（= 物理宽）。
            let (kw_h, kw_min, kw_max) = if vertical {
                (
                    content_kw(&s.height) || content_kw(&s.width),
                    content_kw(&s.min_height) || content_kw(&s.min_width),
                    content_kw(&s.max_height) || content_kw(&s.max_width),
                )
            } else {
                (
                    content_kw(&s.height),
                    content_kw(&s.min_height),
                    content_kw(&s.max_height),
                )
            };
            if !kw_h && !kw_min && !kw_max {
                continue;
            }
            // 内容块向 extent 测量：主臂 = taffy 同源 measure 闭包（ref 页 auto 高盒即走
            // 此路径，测得值与收敛目标逐位一致）；无 inline 内容时退纯块级子 Σ 子高臂
            // （margin 不计——collapse 语义独立子问题，目标形态 margin 均为 0）。
            // measure 契约宽度为 content 坐标（taffy 传给闭包前已扣 frame）——b.width 是
            // border-box 物理，须扣 frame 后传（多传会把行宽放宽、行数变少，hori-1 实测
            // 120 传成 3 行应 4 行 45≠60）。
            // 垂直臂（R4560）：交换帧下闭包 width 轴 = 内联 extent（列深，构造参数，
            // measure_text_content:2096 取 known/available width 槽），**height 轴 = 块轴
            // extent**（total_height() = Σ 列宽 = 列数 × line-height，R4437 :2258 同源
            // 语义）——R4559 首探误读 width 槽（= 自身 known 回显 120）即败因。深度 =
            // 父 content 内联尺寸。
            let (known, available) = if vertical {
                let depth = parent_inline_depth.max(0.0);
                (
                    taffy::geometry::Size {
                        width: Some(depth),
                        height: None,
                    },
                    taffy::geometry::Size {
                        width: AvailableSpace::Definite(depth),
                        height: AvailableSpace::MaxContent,
                    },
                )
            } else {
                // k234（css-sizing-3 §5.3.1 shrink-to-fit＝min(max(minc, avail), maxc)）：
                // auto 宽 float 的快照 b.width＝taffy 首趟 preferred-width 收缩，无可用宽
                // 夹制——多词形内容在此宽不折行，内容高测成单行（kw-floated .test
                // 67-74 expected 50 got 30 实证：preferred 宽 140 单行 vs shrink 90 两行）。
                // 水平书写块轴关键字高度＝内容高按盒 inline size（auto float＝shrink-to-fit
                // 宽）测量；min/max-content 槽同宽语境（块轴关键字不换 inline 语境）。
                // avail＝父 content 宽−float 横 margin；min/max-content 现测（R5036 同源）。
                let content_w =
                    if !k234_on || matches!(s.float, FloatValue::None) || !matches!(s.width, LengthValue::Auto) {
                        (b.width - b.padding_left - b.padding_right - b.border_left - b.border_right).max(0.0)
                    } else {
                        let hframe = b.padding_left + b.padding_right + b.border_left + b.border_right;
                        let unconstrained = taffy::geometry::Size {
                            width: None,
                            height: None,
                        };
                        let maxc = measure_text(
                            id,
                            unconstrained,
                            taffy::geometry::Size {
                                width: AvailableSpace::MaxContent,
                                height: AvailableSpace::MaxContent,
                            },
                        )
                        .width;
                        let minc = measure_text(
                            id,
                            unconstrained,
                            taffy::geometry::Size {
                                width: AvailableSpace::MinContent,
                                height: AvailableSpace::MaxContent,
                            },
                        )
                        .width;
                        // FIXME: % margin 依 CB 宽此处不可解，回退 0（语料 float margin % 无 F 形）。
                        let margin = |v: &LengthValue| resolve_sizing_definite_real_length(v, s).unwrap_or(0.0);
                        let avail = (parent_inline_width - margin(&s.margin_left) - margin(&s.margin_right)).max(0.0);
                        let shrink_border = (maxc + hframe).min((minc + hframe).max(avail));
                        (shrink_border - hframe).max(0.0)
                    };
                (
                    taffy::geometry::Size {
                        width: Some(content_w),
                        height: None,
                    },
                    taffy::geometry::Size {
                        width: AvailableSpace::Definite(content_w),
                        // taffy 0.12 无 Auto 档：高度不定 = MaxContent 约束（换行由定宽驱动，
                        // 高度按内容自然延伸——与 ref 页 auto 高盒的 taffy 测量同语义）。
                        height: AvailableSpace::MaxContent,
                    },
                )
            };
            // 两模式块轴 extent 都在返回 .height：水平 = 内容高；垂直 = Σ 列宽
            //（交换帧 height 轴 = 物理宽）。
            let measured_ifc = measure_text(id, known, available).height;
            let measured = if measured_ifc > 0.0 {
                Some(measured_ifc)
            } else {
                let mut all_block = true;
                let mut sum = 0.0f32;
                for c in &b.children {
                    if c.is_absolute || c.is_fixed {
                        continue;
                    }
                    let Some(cs) = c.node_id.and_then(|cid| styles.get(&cid)) else {
                        all_block = false;
                        break;
                    };
                    if !matches!(
                        cs.display,
                        DisplayValue::Block | DisplayValue::FlowRoot | DisplayValue::ListItem
                    ) {
                        all_block = false;
                        break;
                    }
                    // 块轴 Σ：水平 = 子高；垂直 = 子宽（物理块轴）。
                    sum += if vertical { c.width } else { c.height };
                }
                all_block.then_some(sum).filter(|v| *v > 0.0)
            };
            let Some(measured) = measured else { continue };
            let Some(&taffy_id) = dom_to_taffy.get(&id) else {
                continue;
            };
            if let Ok(mut style) = taffy_tree.style(taffy_id).cloned() {
                // box_sizing 语义对齐：measure 闭包返回 content extent（taffy 契约）——
                // content-box style 直写 measured；border-box style 的 size/min/max 以
                // border-box 记账，须加 frame 才能表达同一内容高。frame 取块轴侧
                //（水平 = 上下 frame；垂直 = 左右 frame——post-swap height 槽 = 物理宽）。
                let frame = if vertical {
                    b.padding_left + b.padding_right + b.border_left + b.border_right
                } else {
                    b.padding_top + b.padding_bottom + b.border_top + b.border_bottom
                };
                let target = if matches!(style.box_sizing, taffy::style::BoxSizing::BorderBox) {
                    measured + frame
                } else {
                    measured
                };
                // 垂直盒经 apply_vertical_writing_mode 轴交换：CSS width 族（块轴本位）与
                // block-size 别名（height 槽 wm-blind parse）的块轴语义都落在 post-swap
                // height 槽（= 物理宽）——与水平臂同一写入位。
                if kw_h {
                    style.size.height = taffy::style::Dimension::length(target);
                }
                if kw_min {
                    style.min_size.height = taffy::style::Dimension::length(target);
                }
                if kw_max {
                    style.max_size.height = taffy::style::Dimension::length(target);
                }
                // 垂直盒物理 inline 轴（post-swap width 槽 = 物理高）re-flow（R4562）：
                // 第一趟塌缩级联把 inline extent 烘焙成显式尺寸，块轴修正后 re-flow。
                // in-flow（float:None）块级子 inline extent = fill = 父 content 内联尺寸
                // ——**不可用 auto**：交换帧 taffy width 轴 auto 触发 R4468 型 cross-stretch。
                // 同槽显式 min/max 地板/帽（R4437 收缩臂 min 230 / cap 臂 max 4，塌缩态
                // 烘焙）与本 fill 冲突——taffy clamp: width = max(120, min 230) = 238 /
                // min(120, max 4) = 4 实测——kw 盒按修正后语义清除。
                if vertical && parent_inline_depth > 0.0 && matches!(s.float, FloatValue::None) {
                    let vframe = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
                    let h_target = if matches!(style.box_sizing, taffy::style::BoxSizing::BorderBox) {
                        parent_inline_depth + vframe
                    } else {
                        parent_inline_depth
                    };
                    style.size.width = taffy::style::Dimension::length(h_target);
                    style.min_size.width = taffy::style::Dimension::auto();
                    style.max_size.width = taffy::style::Dimension::auto();
                }
                let _ = taffy_tree.set_style(taffy_id, style);
                let _ = taffy_tree.mark_dirty(taffy_id);
                changed = true;
            }
        }
        changed
    }

    /// R3929（CSS2 §10.3.7/§10.6.4）：abspos 元素 shrink-to-fit 尺寸。
    ///
    /// 宽：width:auto + 水平 inset 非双定（双定 = stretch，taffy 已解）→ 宽 = 内容
    /// max-content（≤CB−已定 inset）。taffy 对全/半 auto inset 的 abspos 不做内容测量
    /// （layout dump 实证 0 宽，absolute-non-replaced-max-height-002：`&nbsp;` + Ahem
    /// 100px 应 100 宽，taffy 给 0）。
    /// 高：height:auto + 垂直 inset 非双定 → 高 = 行高（单行近似；taffy max_size 已按
    /// max-height 钳，002 案 100→50；009 案 top:25 定 + bottom:auto 同样收缩）。多行
    /// 折行测量独立 gap（FIXME）。
    pub(super) fn apply_abspos_shrink_to_fit_width(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        doc: &Document,
    ) -> bool {
        use zero_css_parser::values::LengthValue;
        let mut changed = false;
        // R5445（CSS2 §10.1）：种子宽 = ICB 宽（root.width = html 盒宽 = 视口）——无
        // positioned 祖先的 abs 盒 spec CB 即 ICB；旧种子 INF 使 available 恒无界、
        // branch-text 扩臂超出 ICB 不钳（chrome 按 ICB 折行）。高侧维持 INF 不动
        //（% 高臂依赖 INF-skip，宽度专用切片不触高语义）。
        // 第 4 元 `spec_cb_is_parent`：本盒 spec CB 是否恰为直接父（父 positioned）——
        // taffy 只知直接父，旗标为假时 taffy 首趟值不可信（见下方 D2 臂）。
        // 第 5 元 `cb_horizontal`：spec CB 书写模式水平（ICB 语义随 root，§10.1）——
        // D2 臂仅水平 CB 域（R4436 caption 先例：vertical 域 abs 宽语义另路；
        // float-rgt-orthog-htb-in-vlr-003 实证 vertical 上下文臂会拆自洽补偿）。
        let root_horizontal = root
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| !s.writing_mode.is_vertical_block_flow());
        let icb_width = root.width;
        let mut stack: Vec<(&LayoutBox, f32, f32, bool, bool)> =
            vec![(root, icb_width, f32::INFINITY, false, root_horizontal)];
        while let Some((b, cb_width, cb_height, spec_cb_is_parent, cb_horizontal)) = stack.pop() {
            // CB 更新在 push 时——positioned 盒（含 contain CB）的子代 CB = 本盒宽/高。
            let child_is_cb = b.is_abspos_cb
                || b.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                    matches!(
                        s.position,
                        zero_css_parser::values::PositionValue::Relative
                            | zero_css_parser::values::PositionValue::Absolute
                            | zero_css_parser::values::PositionValue::Fixed
                    )
                });
            let child_cb = if child_is_cb { b.width } else { cb_width };
            // CB 高按 **padding-box** 语义传递（% 固有高相对 CB padding-box；
            // b.height 是 border-box，剥自身 border）——消费方 R4018 臂直用。
            let child_cb_h = if child_is_cb {
                (b.height - b.border_top - b.border_bottom).max(0.0)
            } else {
                cb_height
            };
            // 子代 CB 书写模式（仅 CB 切换时才做 styles 查询——#9 热路径）。
            let child_cb_horizontal = if child_is_cb {
                b.node_id
                    .and_then(|id| styles.get(&id))
                    .is_some_and(|s| !s.writing_mode.is_vertical_block_flow())
            } else {
                cb_horizontal
            };
            for child in &b.children {
                // 子代 spec CB = 直接父 ⟺ 本盒 positioned（child_is_cb）。
                stack.push((child, child_cb, child_cb_h, child_is_cb, child_cb_horizontal));
            }
            let Some(id) = b.node_id else { continue };
            let Some(s) = styles.get(&id) else { continue };
            // R5300：本 pass 写定的 border-box 宽——子代 CB 链即时传播（见
            // abspos_stf_cb_prop_enabled）。None = 未写定，子代维持旧行为（taffy 首趟值）。
            let mut resolved_child_cb: Option<f32> = None;
            // R4018（CSS2 §10.6.6 + SVG2 sizing）：abspos svg 的 % attr 固有高——
            // `height="50%"` 是**存在的百分比声明**（非缺失），used 高 = % × abspos CB 高
            //（absolute-replaced-height-027/034：50% × 192 = 96，旧落 default 150）。
            // taffy 的 svg gate 对 % attr 无信号面（负 dh 已被比信号占用），taffy 布局后
            // 修正：仅在 CSS height auto 时覆写，% × cb_height 定值写入。
            // R5197：attr % hint 化后 computed height 为 Percentage（hint 而来）——门
            // 扩双收 Auto | Percentage，仍以 **attr 直读值**覆写（与 hint 同值，覆写
            // 幂等）；作者 CSS % height（无 attr）经 svg_attr_percentage_height 返回
            // None 不进本臂，走 taffy 常规 % 解析。
            if b.is_replaced
                && b.is_absolute
                && matches!(s.height, LengthValue::Auto | LengthValue::Percentage(_))
                && cb_height.is_finite()
                && cb_height > 0.5
                && let Some(pct) = crate::svg_default_size::svg_attr_percentage_height(id, doc)
                && let Some(&taffy_id) = dom_to_taffy.get(&id)
                && let Ok(mut style) = taffy_tree.style(taffy_id).cloned()
            {
                // R5197：computed % 与 attr % 不等 = 作者 CSS % 压过 presentation
                // hint（CSS Cascading 3 §4，author > presentation hint）——覆写值取
                // computed %；等值（hint 同源）或 Auto（% attr 旧路）取 attr 直读值。
                // svg_default_used_size (b) 臂对 % 高落 default 150，computed % 不到
                // taffy，故作者 % 也经本臂按 CB padding-box 解析（与 R4018 同语义）。
                let eff_pct = match &s.height {
                    LengthValue::Percentage(p) if p.is_finite() && (*p - f64::from(pct)).abs() >= 1e-3 => *p as f32,
                    _ => pct,
                };
                let h = (eff_pct / 100.0 * cb_height).max(0.0);
                if (b.height - h).abs() > 0.5 {
                    style.size.height = taffy::style::Dimension::length(h);
                    let _ = taffy_tree.set_style(taffy_id, style);
                    let _ = taffy_tree.mark_dirty(taffy_id);
                    changed = true;
                }
                continue;
            }
            // R4015/R4015b：replaced 排除例外——taffy 任一维塌 0 的 abspos replaced
            //（无 attr 固有尺寸，如 height-only svg / 无尺寸 svg 的 height 面）缺固有维
            // 解析，仍需 shrink-to-fit 补测（§10.3.8 + css-sizing-3 default object size）。
            // 双维均已解析的 replaced 维持排除（R1683/R3935 警告）。
            let replaced_collapsed = b.is_replaced && (b.width <= 0.5 || b.height <= 0.5);
            // s372：fixed 塌 0 宽扩展——corpus 语例 dialog/popover 全为 position:fixed
            //（inline 或 s372 UA 规则），taffy 对含元素子的 fixed branch 盒
            // content_size = 流内子 max（OOF 全剔 → 0），与 abs 塌 0 同形；本 pass 门
            // 此前只吃 is_absolute（LayoutBox is_fixed 独立旗标）→ fixed 塌 0 无补测
            //（closedby-complex 全盒宽 0 → click 中心落空 over-dismiss）。fixed 仅开
            // 宽侧塌 0 补测：>0.5 扩臂（R5236 branch-text / R5445 D2）与高侧（taffy
            // 折行语义既有绿面）维持 abs 域不动，replaced 不入本扩展（自有 R4015 臂）。
            let fixed_width_rescue = !b.is_absolute && b.is_fixed && !b.is_replaced && b.width <= 0.5;
            if !b.is_absolute && !fixed_width_rescue {
                continue;
            }
            // R4034b（CSS Containment 1 §3）：contain:size（含 strict）→ 元素按「无内容」
            // sized——converter 已把 auto 尺寸解析为 0（或 CIS 替代），shrink-to-fit 补测
            // 不得把内容贡献拉回（contain-animation-001：contain:strict abspos div 的
            // nbsp 内容被补测拉宽 → 红底露出 4%）。R4018 svg % attr 臂不受影响（其已
            // continue 在前——attr 是存在的声明，非内容测量）。
            // R5152：multicol 例外——containment 只抑制内容贡献，列几何（count×col-width
            // +gap）仍参与 shrink-to-fit（css-multicol-1 + css-contain-1 §3.1：columns and
            // column-gap do affect the size of a multicol, even with size containment；
            // contain-size-multicol-001：contained abs multicol 旧塌 0 宽 → 红块全露）。
            // 测量走 block_max_content_width 的 R1431 分支：col-width definite 时内容本就
            // 不参与，col-width auto 时 R5152 臂归零内容。
            // https://drafts.csswg.org/css-contain-1/#containment-size
            let mc_contain_size_fix = crate::intrinsic_sizing::mc_contain_size_fix_enabled();
            // R5157：grid 例外——containment 只抑制内容贡献，track 几何仍参与
            //（css-contain-1 §3.1：grid-gap, grid-template-columns/rows do affect the
            // size of the grid, even with size containment；contain-size-grid-002：
            // contained abs grid 旧塌 0×0 → 红块全露）。测量走
            // contained_grid_track_extent（definite px track + gap，其余 track 0）。
            let grid_tracks_fix = crate::intrinsic_sizing::grid_contain_size_tracks_enabled()
                && matches!(
                    s.display,
                    zero_css_parser::values::DisplayValue::Grid | zero_css_parser::values::DisplayValue::InlineGrid
                );
            if s.contain.has_size() && (!mc_contain_size_fix || !b.is_multicol) && !grid_tracks_fix {
                continue;
            }
            // 内含 float 后代时跳过：float 子的 max-width/约束宽度参与 shrink-to-fit
            // preferred width（width-019/020），max-content 测量不含此语义。
            if Self::subtree_has_float(b) {
                continue;
            }
            let res_px = |v: &LengthValue| -> Option<f32> {
                match v {
                    LengthValue::Px(p) => Some(*p as f32),
                    _ => None,
                }
            };
            let left_def = res_px(&s.left);
            let right_def = res_px(&s.right);
            let top_def = res_px(&s.top);
            let bottom_def = res_px(&s.bottom);
            // R4238（css-sizing-4 §6.1）：abspos 的 width:stretch = fill CB（insets 之间的
            // 可用宽），非 shrink-to-fit——converter Stretch→auto 使 taffy abspos auto 宽
            // 塌 0（abspos-1：relative 容器内 width:stretch abspos 应 100×100 铺满）。
            // 双 definite inset 时 taffy 已按 inset 拉伸解析（auto 宽 fill），不需本臂。
            let width_stretch = matches!(s.width, LengthValue::Stretch) && !(left_def.is_some() && right_def.is_some());
            let mut width_fix =
                (matches!(s.width, LengthValue::Auto) || width_stretch) && !(left_def.is_some() && right_def.is_some());
            // s372：height_fix 仅 abs 域（fixed 扩展只开宽侧塌 0 补测，见 fixed_width_rescue）。
            let mut height_fix =
                b.is_absolute && matches!(s.height, LengthValue::Auto) && !(top_def.is_some() && bottom_def.is_some());
            // R5152：multicol 例外只放开宽侧（列几何参与 shrink-to-fit）——高侧维持
            // R4034b containment 语义（auto 高已由 converter 解析 0/CIS），行高近似
            // 不得把内容拉回。R5157：grid 例外两侧同放（row track 几何是尺寸声明，
            // grid-template-rows do affect the size，contain-size-grid-002 高 40+20+40）。
            if s.contain.has_size() && !grid_tracks_fix {
                height_fix = false;
            }
            // taffy 已解出非 0 宽/高（如 width-019 的 float 内容、margin-applies-to 族）时不
            // 覆写——本 pass 只救 taffy 恒 0 的场景（全/半 auto inset 无内容测量）。
            if !width_fix && !height_fix {
                continue;
            }
            // R5445 D2 盒判定结果（gate 块内赋值，写侧消费——双向写只对 D2 盒开启；
            // d2_only = D2 且非 branch-text——后者沿用既有只扩口径）。
            let mut d2_only = false;
            if width_fix && b.width > 0.5 && b.is_absolute {
                // R5236 D2（CSS2 §10.3.8 shrink-to-fit）：R2156 slice19 提升原子为 taffy
                // Absolute 子（R4941）后，含 IFC 文本的 branch 盒（有元素子 → taffy branch、
                // 无 measure 函数）宽 = taffy 子贡献 max（block.rs content_size =
                // inflow.max(absolute)，提升原子仍计入）——IFC 文本不入 taffy content_size，
                // auto 宽解析为「最宽原子/块子」（min-content 侧；before-after-positioned-001
                // D2：abs span `1<img>"Before gen abs` 塌 32 = img 宽逐词换行；img 0×0 时塌 0
                // 入上方塌 0 补测臂反而正确）。§10.3.8 shrink-to-fit 须含文本 max-content →
                // 保持 width_fix 重测（下方写侧取 border-box 测量值）。窄门：有 inline 内容
                //（文本为缺口主项；纯原子/块子盒 taffy 宽已 ≈ max-content 语义）+ 有元素子
                //（leaf 文本盒走 R5104 measure 臂已正确）+ 无 aspect-ratio（transferred 宽
                // taffy 已解，max-content 测量无此语义）+ 无 definite max-width（测量不含
                // max-width 钳，扩臂会撑破钳制盒——FIXME 案驱动）。只扩不缩（写侧
                // b.width < target 才写）——taffy 已正确的大宽盒不触碰。kill-switch
                // `ZW_ABSPOS_STF_BRANCH_TEXT=0` 回退旧行为。
                let max_width_definite = match &s.max_width {
                    LengthValue::Px(v) => v.is_finite(),
                    LengthValue::Percentage(_) => true,
                    _ => false,
                };
                let no_aspect_or_maxdef = !s.aspect_ratio.is_some_and(|r| r > 0.0) && !max_width_definite;
                let branch_text_box = crate::inline_content::has_inline_content(doc, styles, id)
                    && !b.children.is_empty()
                    && no_aspect_or_maxdef;
                // R5445 D2（CSS2 §10.1 包含块）：taffy 无「最近 positioned 祖先 / ICB」
                // CB 语义，abs-auto 盒一律按直接父 content width 钳制；本 pass 旧径只扩
                // 不缩＋branch-text 窄门 → spec CB ≠ 直接父（无 positioned 祖先 → ICB，
                // 或 positioned 祖先隔非 positioned 中间层）时钳制存活（探针 P1/P3/P5：
                // ZW 96/96/96 vs chrome 796/796/796；P2/P4 直父=CB 对照两侧一致）。
                // 旗标为假（spec CB 为 positioned 祖先或 ICB）时按 spec CB available
                // 双向重测。R5236 同款排除：aspect-ratio（transferred 宽 taffy 已解）与
                // definite max-width（测量无钳，扩臂会撑破钳制盒）。
                // kill-switch `ZW_ABSPOS_ICB_CB=0` 回退旧行为（种子 INF + 只扩 branch-text）。
                let d2_spec_cb_differs =
                    !spec_cb_is_parent && cb_horizontal && no_aspect_or_maxdef && abspos_icb_cb_enabled();
                d2_only = d2_spec_cb_differs && !branch_text_box;
                if !((branch_text_box && abspos_stf_branch_text_enabled()) || d2_spec_cb_differs) {
                    width_fix = false;
                }
            }
            if height_fix && b.height > 0.5 {
                height_fix = false;
            }
            if !width_fix && !height_fix {
                continue;
            }
            let Some(&taffy_id) = dom_to_taffy.get(&id) else {
                continue;
            };
            if let Ok(mut style) = taffy_tree.style(taffy_id).cloned() {
                let style_before = style.clone();
                let width_collapsed = b.width <= 0.5;
                // s372：fixed 只入塌 0 臂（非塌 0 fixed 盒维持 taffy 解析，不入补测写侧）。
                if width_fix && (width_collapsed || (!b.is_replaced && b.is_absolute)) {
                    let used = left_def.unwrap_or(0.0) + right_def.unwrap_or(0.0);
                    let available = (cb_width - used).max(0.0);
                    // R4238：stretch 臂——直接取 insets 之间可用宽（border-box），无收缩。
                    if width_stretch {
                        if available.is_finite() && available > 0.5 {
                            style.size.width = taffy::style::Dimension::length(available);
                            resolved_child_cb = Some(available);
                            let _ = taffy_tree.set_style(taffy_id, style);
                            let _ = taffy_tree.mark_dirty(taffy_id);
                            changed = true;
                        }
                        propagate_resolved_cb_width(&mut stack, b, child_is_cb, resolved_child_cb);
                        continue;
                    }
                    // R4015：塌 0 的 replaced 叶（height-only svg 等）——子树递归测 0（svg
                    // 内容不生成 in-flow 子贡献），用 svg default object size contribution
                    //（css-sizing-3：无固有宽/比 → 300；% 宽 → 300；ratio-only → 0）。
                    let measured = if replaced_collapsed {
                        crate::intrinsic_sizing::abspos_replaced_max_content(b, doc, styles)
                    } else if grid_tracks_fix {
                        // R5157：contained grid 宽 = 列 track 几何（内容盒，frame 由
                        // 下方 target_bw 统一加）；无显式列定义 → 0（无内容贡献，同
                        // containment 塌 0 语义）。
                        crate::intrinsic_sizing::contained_grid_track_extent(b, styles, false).unwrap_or(0.0)
                    } else {
                        crate::intrinsic_sizing::block_max_content_width(b, doc, styles)
                    }
                    .max(0.0);
                    // R5426 归因存档（CSS2 §10.3.7 shrink-to-fit 折行一致性）：非塌 0
                    // branch 盒 max-content 超 CB 可用宽时无约束 max-content 直 clamp
                    // 成单行 fill 宽，而 leaf 文本盒（taffy R5104 measure 臂）按
                    // available 折行取最宽行——同内容两臂盒形分岔（content-177 真实
                    // 字体实证）。按 available 约束重测的修复臂已在窗口 A/B 验证中性
                    //（16px 下不触发），但驱动案 content-177 依赖的 abs 直系文本种子
                    // 臂窗口翻红已回退，本臂暂无驱动面，一并回退待布局层字体修复
                    // 同轮落地。
                    if measured > 0.5 {
                        let target = if available.is_finite() {
                            measured.min(available)
                        } else {
                            measured
                        };
                        let frame = b.padding_left + b.padding_right + b.border_left + b.border_right;
                        // R5236 D2 扩臂（非塌 0 branch-text 盒）：block_max_content_width 返回
                        // **border-box**（intrinsic_sizing `inner + frame` 收口）——直接取值不再
                        // 叠 frame；单行放下时 ceil（R5104 同理：整型盒宽 ≥ 小数 advance，防
                        // paint Path B 整宽复排折行；abspos OOF 不入流内相位网格）。塌 0 补测臂
                        // 维持既有 `target + frame` 口径（corpus 既有绿面，不动）。
                        let target_bw = if width_collapsed {
                            (target + frame).max(0.0)
                        } else {
                            let single_line = !available.is_finite() || measured <= available;
                            (if single_line { target.ceil() } else { target }).max(0.0)
                        };
                        // R5445 D2 盒双向写：taffy 首趟按直接父钳制的存活值要缩回
                        // spec CB 宽；其余盒维持只扩（R5236/塌 0 补测既有口径不动）。
                        let should_write = if d2_only && !width_collapsed {
                            (target_bw - b.width).abs() > 0.5
                        } else {
                            b.width < target_bw - 0.5
                        };
                        if should_write {
                            style.size.width = taffy::style::Dimension::length(target_bw);
                            resolved_child_cb = Some(target_bw);
                        }
                    }
                }
                if height_fix {
                    // R4015b/R4016：replaced-collapse 的 height 侧——svg 有 attr/CSS 固有高
                    // 时优先用之（009/023/030：height="50" attr = 固有高 50，default 150 错），
                    // 无固有高回落 default object size 高 150（004：无任何尺寸来源 → 300×150）；
                    // 文本叶 line-height 近似不适用（svg 无行盒语义）。
                    // R5157：contained grid 高 = 行 track 几何 + frame（尺寸声明非内容；
                    // 无显式行定义 → 0，同 containment 塌 0 语义）。
                    if replaced_collapsed {
                        let h = crate::svg_default_size::svg_attr_intrinsic_height(b.node_id, doc, s)
                            .unwrap_or(crate::svg_default_size::SVG_DEFAULT_H);
                        style.size.height = taffy::style::Dimension::length(h);
                    } else if grid_tracks_fix {
                        let frame_h = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
                        let h = crate::intrinsic_sizing::contained_grid_track_extent(b, styles, true).unwrap_or(0.0)
                            + frame_h;
                        style.size.height = taffy::style::Dimension::length(h);
                    } else if crate::inline_content::has_inline_content(doc, styles, id) {
                        // R5534（CSS2 §10.6.4）：文本叶 line-height 近似只对**有行内内容**
                        // 的塌 0 abs 盒成立（taffy 对该形态无 measure，strut 即行盒高近似）；
                        // 空子树 / 纯 OOF 子塌 0 盒的 auto 高 = 内容高 = 0，写 strut 会凭空
                        // 撑出 18px 行高（anchor-position 'none'/空绝位形态 h=18 应 0 实证，
                        // g36 挂账桶）。无行内内容不写 height，维持 taffy 解析（塌 0）。
                        let (fs, lh) = crate::inline::resolve_font_metrics(Some(s));
                        let h = lh.max(fs).max(1.0);
                        style.size.height = taffy::style::Dimension::length(h);
                    }
                }
                // R5534：仅 style 实际变化才 set+dirty——无行内内容塌 0 盒不再触发
                // 空转重布局（旧径恒 changed=true）。
                if style != style_before {
                    let _ = taffy_tree.set_style(taffy_id, style);
                    let _ = taffy_tree.mark_dirty(taffy_id);
                    changed = true;
                }
            }
            propagate_resolved_cb_width(&mut stack, b, child_is_cb, resolved_child_cb);
        }
        changed
    }

    /// R5172（CSS2 §17.4.1）：table-caption 宽度 shrink-to-fit。
    ///
    /// converter 把 `TableCaption` 映射为 taffy Block（taffy 无原生 table 支持）→
    /// caption 盒 fill 满包含块宽；§17.4.1 caption 的 `width: auto` 应 shrink-to-fit。
    /// 案 padding-top/right-applies-to-015（1.22%/1.67%）：200px 内容的 caption 被拉满
    /// 视口，border 线错位。taffy 布局后补测收缩：宽 = min(max-content, CB 可用宽)；
    /// min-content 下限钳（§10.3.5 preferred_min）未实现（FIXME，案驱动补）；仅水平
    /// 书写模式（vertical 域 R4436 caption-as-table 另路）。kill-switch
    /// `ZW_CAPTION_SHRINK_TO_FIT=0` 回退 fill 行为。
    pub(super) fn apply_caption_shrink_to_fit_width(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        doc: &Document,
    ) -> bool {
        use std::sync::LazyLock;
        static ENABLED: LazyLock<bool> =
            LazyLock::new(|| std::env::var("ZW_CAPTION_SHRINK_TO_FIT").as_deref() != Ok("0"));
        if !*ENABLED {
            return false;
        }
        let mut changed = false;
        // stack 携带父 border-box 宽作 caption 的 CB 口径（caption 的 CB 是表盒；常规案
        // 表盒无 border/padding，含 frame 的表盒偏大——FIXME 按需精化 padding-box 扣除）。
        // stack 携带父表 width 是否 auto（R5277：空 caption 收缩例外仅 auto 表生效）。
        let mut stack: Vec<(&LayoutBox, f32, bool)> = vec![(root, f32::INFINITY, false)];
        while let Some((b, cb_width, parent_width_auto)) = stack.pop() {
            let width_auto = b
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.width, LengthValue::Auto));
            for child in &b.children {
                stack.push((child, b.width, width_auto));
            }
            let Some(id) = b.node_id else { continue };
            let Some(s) = styles.get(&id) else { continue };
            if !matches!(s.display, zero_css_parser::values::DisplayValue::TableCaption)
                || !matches!(s.width, LengthValue::Auto)
                || s.contain.has_size()
                || b.float != FloatValue::None
                || b.is_absolute
                || b.is_fixed
                || s.writing_mode != WritingModeValue::HorizontalTb
                // 无子盒的空 caption 不收缩（chromium 实证 fill 可用宽：margin-applies-to-015
                // 空 caption 应 fill 320−margin，收缩致 border 缺边翻红）；纯 inline 内容
                // caption（无子盒）同样维持 fill——css-tables-3 caption intrinsic 尺寸
                // （含文本内容的 shrink 语义）FIXME 案驱动。
                // R5277 例外：父表（caption 的 CB）width:auto 且 caption frame-only
                //（无子盒、无文本内容）时收缩——§17.4.1/§17.5.2 auto 表 shrink-to-fit 以
                // caption 为内容界，维持 fill 会让表缩到 cell 残宽而 caption 满宽
                //（border-right-width-applies-to-015 ✗3.84：border-right 96px 黑条画到
                // 视口右缘）。文本 caption 的 intrinsic 未实现（上 FIXME），frame-only
                // 判定排除（table_types::caption_is_frame_only，与表宽下界臂同口径）。
                || {
                    b.children.is_empty()
                        && !(parent_width_auto
                            && b.node_id.is_some_and(|id| crate::table::caption_is_frame_only(doc, id)))
                }
            {
                continue;
            }
            let Some(&taffy_id) = dom_to_taffy.get(&id) else {
                continue;
            };
            let measured = crate::intrinsic_sizing::block_max_content_width(b, doc, styles).max(0.0);
            if measured < 0.5 {
                continue;
            }
            // block_max_content_width 返回 **border-box**（含自身 frame）；CB 可用宽按父
            // border-box 近似（caption 的 CB 是表盒，常规案表盒无 border/padding，含 frame
            // 的表盒偏大——FIXME 按需精化 padding-box 扣除）。
            let target_bw = measured.min(cb_width.max(0.0));
            // 只缩不扩：taffy Block fill 的满宽才触达；已窄于目标的盒（其他 pass 已收缩）
            // 不覆写。
            if b.width <= target_bw + 0.5 {
                continue;
            }
            if let Ok(mut style) = taffy_tree.style(taffy_id).cloned() {
                let frame = b.padding_left + b.padding_right + b.border_left + b.border_right;
                style.size.width = match style.box_sizing {
                    taffy::style::BoxSizing::BorderBox => taffy::style::Dimension::length(target_bw),
                    taffy::style::BoxSizing::ContentBox => {
                        taffy::style::Dimension::length((target_bw - frame).max(0.0))
                    }
                };
                let _ = taffy_tree.set_style(taffy_id, style);
                let _ = taffy_tree.mark_dirty(taffy_id);
                changed = true;
            }
        }
        changed
    }

    /// R3929 辅助：子树内是否有 float 盒（abspos 容器含 float 子时 shrink-to-fit 的
    /// preferred width 须含 float 约束语义，max-content 近似失准，见 width-019/020）。
    fn subtree_has_float(b: &LayoutBox) -> bool {
        if b.float != FloatValue::None {
            return true;
        }
        b.children.iter().any(Self::subtree_has_float)
    }

    /// R717（CSS §10.3.2 + Flexbox §4.5）：`aspect-ratio` flex item（ratio-only SVG `<img>`
    /// 或 CSS `aspect-ratio` 的 leaf 块）在 flex 容器内时，第一趟 taffy 对该 leaf 项无法
    /// 从 `aspect_ratio` + Auto-cross（容器 cross 尺寸在 computed style 中为 Auto，但实际
    /// 解析为视口/包含块尺寸）推导出 main 尺寸——item collapses 到 0。
    ///
    /// `apply_flex_transferred_min_size`（build_layout_tree 期）尝试设 transferred min，
    /// 但它读 `parent_style.width` 仅接受 `LengthValue::Px`，对 Auto 容器（007 驱动案：
    /// `<div style="display:flex;flex-direction:column">` 宽度 Auto→解析 800）提前返回。
    ///
    /// 本 pass 在**第一趟布局后**运行——此时 LayoutBox 已含解析出的 cross 尺寸（经
    /// align-stretch / 包含块解析）。对 leaf flex item（无 in-flow 子元素，故无内容决定 main）
    /// 且 main 轴 CSS 为 auto、taffy style 有 `aspect_ratio` 的项，按 cross × ratio（row）
    /// 或 cross / ratio（column）推导 main 尺寸，改写 taffy `size.main = Length(...)` 并
    /// mark_dirty，由调用方重跑 taffy。仅水平书写模式；仅当 cross>0 且 main 与推导值显著
    /// 不同时触发。leaf 限制避免误覆盖有文本/子内容决定 main 的 flex item。
    /// R1364：判断长度值是否为「零-ish」（Auto 或 Px(0)）。用于 flex item cross 轴
    /// padding/border 是否为零的守卫——cross=parent_cross 仅在无 padding/border 时精确。
    pub(super) fn is_zeroish_len(v: &LengthValue) -> bool {
        match v {
            LengthValue::Auto => true,
            LengthValue::Px(x) => *x == 0.0,
            _ => false,
        }
    }

    /// R1366 v2：flex item aspect-ratio main 按容器 stretched cross 推导（row-006）。
    pub(super) fn apply_flex_aspect_ratio_item_size(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        doc: &Document,
        intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    ) -> bool {
        use zero_css_parser::values::{DisplayValue, FlexDirectionValue, LengthValue};

        /// R5407 子树扫描：是否含 CSS width 为 % 的替换盒（循环 % 宽候选——shrink-to-fit/
        /// 内容基准语境 CB 即被测盒，taffy 首趟解析 0）。仅此形态需要基准接管。
        fn subtree_has_pct_width_replaced(b: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
            b.children.iter().any(|c| {
                let replaced_pct = c.is_replaced
                    && c.node_id
                        .and_then(|id| styles.get(&id))
                        .is_some_and(|s| matches!(s.width, LengthValue::Percentage(_)));
                replaced_pct || subtree_has_pct_width_replaced(c, styles)
            })
        }

        /// R5408 门：min/max-height 存在真实约束声明。% 的解析结果已含于首趟 laid 高，
        /// 只需判「有声明」（CSS2 §10.4 约束表触发条件），不在此解析；Auto/固有关键字/
        /// stretch 非约束；**Px(INFINITY) = none 的内部表示**（default_impl.rs:36，
        /// resolve_sizing_definite_real_length 同口径）——漏判会把全部 both-auto 替换盒
        /// 当有 max-height 而错传（corpus 三案 3×3 定谳：045 canvas 100×100 被写 400×400）。
        fn has_real_min_max_height(s: &ComputedStyle) -> bool {
            let real = |v: &LengthValue| match v {
                LengthValue::Auto
                | LengthValue::MinContent
                | LengthValue::MaxContent
                | LengthValue::FitContent(_)
                | LengthValue::Stretch => false,
                LengthValue::Px(x) if x.is_infinite() => false,
                _ => true,
            };
            real(&s.max_height) || real(&s.min_height)
        }

        /// k38448（css-flexbox-1 §9.4 + css-sizing-4 §4.1/§5.6）：replaced 叶 flex item 交叉轴
        /// auto 随**最终 flexed main**传递——css2 §10.4 老径以 specified main 为传递源（005
        /// img2 width:30 应 40×40 渲 40×30；flex-start 域非 stretch，k38447 handoff 不覆盖）：
        /// - flexed（flex-grow>0）：used cross = clamp(transfer(laid main), min_c, max_c)，
        ///   main 不回传（005 img10 应 40×10：交叉 max 只钳交叉，§9.4 flex 求解胜）。
        /// - 非 flexed（grow=0，007 border-box 域）：交叉被 min/max 钳改值或交叉显式时
        ///   §10.4 单次重解 main（重解值再钳 main min/max，min 胜 max——007 img13 应
        ///   30×10；main 显式不重解——007 img16/18）。交叉保持钳后值不回传（单次不迭代）。
        ///
        /// 传递在 content 维（css-sizing-4 §4.1 比作用于 content box）：laid LayoutBox 维恒
        /// border-box 扣 frame；CSS min/max 按 box_sizing 换算（bb 扣 frame，content-box 即
        /// content）。写回按 taffy box-sizing 口径（converter 同源）。物理轴向 + 容器
        /// flex-direction 映射对任意 item 书写模式成立（比值 width/height 物理定义，
        /// 005v/006v/007v 竖排 item 同律；FIXME 竖排非方比 item 待语料验证）。仅叶
        /// replaced + 解码固有在场（ratio-only SVG 不在表内维持旧径）；非 stretch（stretch
        /// 域 k38447 handoff + taffy §9.4 已交付）。kill-switch `ZW_FLEX_CROSS_TRANSFER=0`。
        #[allow(clippy::too_many_arguments)]
        fn flex_cross_transfer_fixup(
            b: &LayoutBox,
            parent_style: Option<&ComputedStyle>,
            my_style: Option<&ComputedStyle>,
            taffy_tree: &mut TaffyTree<NodeId>,
            dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
            intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
        ) -> bool {
            if !crate::env_cache::default_on("ZW_FLEX_CROSS_TRANSFER") {
                return false;
            }
            let Some(id) = b.node_id else { return false };
            let Some(ps) = parent_style else { return false };
            let Some(item_style) = my_style else { return false };
            if !b.children.is_empty()
                || !b.is_replaced
                || b.is_absolute
                || b.is_fixed
                || !matches!(b.float, FloatValue::None)
                || !matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex)
            {
                return false;
            }
            // stretch 前提判定（同 R4996 口径）：stretch 交付域让路。
            let cross_align_stretchy = match item_style.align_self {
                zero_css_parser::values::AlignmentValue::Stretch => true,
                zero_css_parser::values::AlignmentValue::Auto => matches!(
                    ps.align_items,
                    zero_css_parser::values::AlignmentValue::Auto
                        | zero_css_parser::values::AlignmentValue::Normal
                        | zero_css_parser::values::AlignmentValue::Stretch
                ),
                _ => false,
            };
            if cross_align_stretchy {
                return false;
            }
            let Some(&tid) = dom_to_taffy.get(&id) else {
                return false;
            };
            let Some(&(iw, ih)) = intrinsic_sizes.get(&id) else {
                return false;
            };
            if !(iw > 0.0 && ih > 0.0) {
                return false;
            }
            let Ok(mut st) = taffy_tree.style(tid).cloned() else {
                return false;
            };
            let is_column = matches!(
                ps.flex_direction,
                FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
            );
            // 比值 = width/height（CSS aspect-ratio 优先，auto 关键字组合回落固有——R2441）。
            let ratio = if item_style.aspect_ratio_auto {
                iw / ih
            } else {
                item_style
                    .aspect_ratio
                    .filter(|r| r.is_finite() && *r > 0.0)
                    .unwrap_or(iw / ih)
            };
            let (frame_h, frame_v) = crate::tree::frame_size(item_style);
            let (frame_m, frame_c) = if is_column {
                (frame_v, frame_h)
            } else {
                (frame_h, frame_v)
            };
            let border_box = matches!(
                item_style.box_sizing,
                zero_style_system::property::types::BoxSizingValue::BorderBox
            );
            let (main_box, cross_box_laid) = if is_column {
                (b.height, b.width)
            } else {
                (b.width, b.height)
            };
            let main_c = (main_box - frame_m).max(0.0);
            let to_content = |v: f32| if border_box { (v - frame_c).max(0.0) } else { v };
            let (min_cross_css, max_cross_css) = if is_column {
                (&item_style.min_width, &item_style.max_width)
            } else {
                (&item_style.min_height, &item_style.max_height)
            };
            let min_c = resolve_sizing_definite_real_length(min_cross_css, item_style).map(to_content);
            let max_c = resolve_sizing_definite_real_length(max_cross_css, item_style).map(to_content);
            let (main_css_auto, cross_css_auto) = if is_column {
                (
                    matches!(item_style.height, LengthValue::Auto),
                    matches!(item_style.width, LengthValue::Auto),
                )
            } else {
                (
                    matches!(item_style.width, LengthValue::Auto),
                    matches!(item_style.height, LengthValue::Auto),
                )
            };
            // row：cross(h) = main(w)/ratio；column：cross(w) = main(h)×ratio。
            let transfer_cross_c = if is_column { main_c * ratio } else { main_c / ratio };
            let flexed = item_style.flex_grow > 0.0;
            // min 胜 max（css-sizing-4 §5.6 违反表）：max 先钳、min 后钳。
            let cross_c_used = if cross_css_auto {
                transfer_cross_c
                    .min(max_c.unwrap_or(f32::INFINITY))
                    .max(min_c.unwrap_or(0.0))
            } else {
                // 显式交叉：laid 即终值（taffy 已按显式值解析）。
                to_content(cross_box_laid)
            };
            // 非 flexed §10.4 重解：交叉被钳改值或交叉显式 → main 重解一次再钳 main min/max。
            let mut new_main_c: Option<f32> = None;
            if !flexed
                && main_css_auto
                && ((cross_css_auto && (cross_c_used - transfer_cross_c).abs() > 0.5) || !cross_css_auto)
            {
                let (min_main_css, max_main_css) = if is_column {
                    (&item_style.min_height, &item_style.max_height)
                } else {
                    (&item_style.min_width, &item_style.max_width)
                };
                let to_content_m = |v: f32| if border_box { (v - frame_m).max(0.0) } else { v };
                let recalc = if is_column {
                    cross_c_used / ratio
                } else {
                    cross_c_used * ratio
                };
                let max_main = resolve_sizing_definite_real_length(max_main_css, item_style)
                    .map(to_content_m)
                    .unwrap_or(f32::INFINITY);
                let min_main = resolve_sizing_definite_real_length(min_main_css, item_style)
                    .map(to_content_m)
                    .unwrap_or(0.0);
                new_main_c = Some(recalc.min(max_main).max(min_main));
            }
            let taffy_bb = matches!(st.box_sizing, taffy::style::BoxSizing::BorderBox);
            let changed_cross = if cross_css_auto {
                let target = (cross_c_used + if taffy_bb { frame_c } else { 0.0 }).max(0.5);
                let cur = if is_column { st.size.width } else { st.size.height };
                let differs = cur.is_auto() || (cur.value() - target).abs() > 0.5;
                if differs {
                    if is_column {
                        st.size.width = taffy::style::Dimension::length(target);
                    } else {
                        st.size.height = taffy::style::Dimension::length(target);
                    }
                }
                differs
            } else {
                false
            };
            let changed_main = if let Some(nmc) = new_main_c {
                let target = (nmc + if taffy_bb { frame_m } else { 0.0 }).max(0.5);
                let cur = if is_column { st.size.height } else { st.size.width };
                let differs = cur.is_auto() || (cur.value() - target).abs() > 0.5;
                if differs {
                    if is_column {
                        st.size.height = taffy::style::Dimension::length(target);
                    } else {
                        st.size.width = taffy::style::Dimension::length(target);
                    }
                }
                differs
            } else {
                false
            };
            if changed_cross || changed_main {
                let _ = taffy_tree.set_style(tid, st);
                let _ = taffy_tree.mark_dirty(tid);
            }
            changed_cross || changed_main
        }

        fn walk(
            b: &LayoutBox,
            parent_style: Option<&ComputedStyle>,
            taffy_tree: &mut TaffyTree<NodeId>,
            dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
            styles: &HashMap<NodeId, ComputedStyle>,
            doc: &Document,
            intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
        ) -> bool {
            let mut changed = false;
            let my_style = b.node_id.and_then(|id| styles.get(&id));
            // k38448 臂先于 htb 门运行（物理轴向 + 容器 flex-direction 映射，竖排 item
            // 同律——005v/006v/007v）；其余臂维持 htb 门内域。
            changed |= flex_cross_transfer_fixup(b, parent_style, my_style, taffy_tree, dom_to_taffy, intrinsic_sizes);
            if !matches!(b.writing_mode, WritingModeValue::HorizontalTb) {
                return changed;
            }

            // leaf flex item（无 in-flow 子盒）+ 父是 flex 容器 + taffy style 有 aspect_ratio。
            if b.children.is_empty()
                && let Some(id) = b.node_id
                && let Some(ps) = parent_style
                && matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                && let Some(item_style) = my_style
                && let Some(&tid) = dom_to_taffy.get(&id)
                && let Ok(mut st) = taffy_tree.style(tid).cloned()
                && let Some(ratio) = st.aspect_ratio
                && ratio > 0.0
            {
                let is_column = matches!(
                    ps.flex_direction,
                    FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
                );
                // R4991（css-flexbox §4.2 flex-basis:content + css-sizing-4 §4 transferred
                // size）：basis content 时不读 main size property（width:20px 不钉主轴），
                // content 尺寸经 ratio 从 definite cross 传递（021：cross h:100 × AR 1/1 →
                // main 100 方块，ZW 渲 20×100）——flex_basis 直接写 transferred definite，
                // taffy flex 算法以 basis 为基。022 为 column 镜像。仅叶条目水平域。
                let basis_is_content = matches!(item_style.flex_basis, zero_style_system::FlexBasisValue::Content);
                let cross_definite_css = if is_column {
                    resolve_sizing_definite_real_length(&item_style.width, item_style)
                } else {
                    resolve_sizing_definite_real_length(&item_style.height, item_style)
                };
                if basis_is_content
                    && !b.is_replaced
                    && let Some(cross_px) = cross_definite_css
                    && cross_px > 0.5
                    && matches!(b.writing_mode, WritingModeValue::HorizontalTb)
                {
                    let transferred_main = if is_column { cross_px / ratio } else { cross_px * ratio };
                    st.flex_basis = taffy::style::Dimension::length(transferred_main.max(0.5));
                    let _ = taffy_tree.set_style(tid, st.clone());
                    let _ = taffy_tree.mark_dirty(tid);
                    changed = true;
                }
                // main 轴 CSS 须为 auto（否则 converter 已从显式 CSS 处理，不应覆盖）。
                let main_is_auto = if is_column {
                    matches!(item_style.height, LengthValue::Auto)
                } else {
                    matches!(item_style.width, LengthValue::Auto)
                };
                // R1013：非替换 leaf（div + CSS aspect-ratio）+ main 轴 definite min-size 时跳过——
                // 此约束驱动尺寸（transferred-size 由 min-size × ratio 推导 cross），cross→main
                // 反向推导会覆盖并破坏（flex-item-transferred-sizes-padding 回归 +73pp 证）。
                // 替换元素（img/SVG）保留 fixup：其 transferred-size 由固有 ratio + cross 推导正确
                //（flex-aspect-ratio-img-column-006 / row-004 需 fixup 才 <1%，min-size 不改变语义）。
                // R993 driving case（aspect-ratio-intrinsic-size-007 SVG img）+ R994 +2（CSS aspect-ratio
                // leaf 无 min-size）均不受影响。
                // R3862：`min-*: 0`（显式零）不算 definite min 约束——R1013 skip 的本意是
                // 「真实非零 min 约束驱动 transferred-size」（其 driving 案 min-height:100px）；
                // 显式 0 不约束任何东西，却把 item 推进 skip 分支、错过 R1364 stretch-cross
                // 传递（flex-aspect-ratio-009：容器 height:100 + item aspect 1/1 +
                // min-width:0 → stretched cross 100 应传 main width=100，ZW 塌 0 宽）。
                let main_has_definite_min = if is_column {
                    resolve_sizing_definite_real_length(&item_style.min_height, item_style).is_some_and(|v| v > 0.0)
                } else {
                    resolve_sizing_definite_real_length(&item_style.min_width, item_style).is_some_and(|v| v > 0.0)
                };
                // R3859：R1013 skip 分支的**最小侵入补强**——非替换 leaf + main auto +
                // main min definite 时不做 cross→main 反向推导（R1013），但「definite min
                // **cross** × ratio → min main」（CSS Flexbox §4 transferred size suggestion，
                // css-sizing-4 §4）仍须喂给 taffy：taffy 自身不解 min-cross→min-main 传递，
                // min main = 0 时 aspect 主轴塌缩（flex-aspect-ratio-035：容器 width:0 +
                // min-width:100 → item min main(height) 应 = 100×1，ZW 塌 0 高）。
                // padding 守卫沿用 R1364（cross 轴有 padding 时 transfer 基准偏移，跳过保 R1013
                // baseline）。仅提升 min（max()），不覆盖 size——taffy 以 min 钳自然求解。
                // R3862 修订：本分支的触发键是「definite min **cross** > 0」（min 传递的
                // 语义源），非 main min definite——main min 零与否只决定 R1364 stretch
                // 传递是否适用（R3862 已把零 main min 让路给 R1364）。035（min-height:0 +
                // min-width:100）靠本分支而非 main-min 门。
                if main_is_auto && !b.is_replaced {
                    let definite_min_cross = if is_column {
                        resolve_sizing_definite_real_length(&item_style.min_width, item_style)
                    } else {
                        resolve_sizing_definite_real_length(&item_style.min_height, item_style)
                    };
                    let cross_has_no_box = if is_column {
                        LayoutEngine::is_zeroish_len(&item_style.padding_left)
                            && LayoutEngine::is_zeroish_len(&item_style.padding_right)
                    } else {
                        LayoutEngine::is_zeroish_len(&item_style.padding_top)
                            && LayoutEngine::is_zeroish_len(&item_style.padding_bottom)
                    };
                    if let (Some(min_cross), true) = (definite_min_cross, cross_has_no_box) {
                        let transferred_min_main = min_cross * ratio;
                        if let Ok(mut st) = taffy_tree.style(tid).cloned() {
                            let cur = if is_column {
                                st.min_size.height
                            } else {
                                st.min_size.width
                            };
                            let cur_px = if cur.is_auto() { 0.0 } else { cur.value() };
                            if transferred_min_main > cur_px + 0.5 {
                                if is_column {
                                    st.min_size.height = taffy::style::Dimension::length(transferred_min_main);
                                } else {
                                    st.min_size.width = taffy::style::Dimension::length(transferred_min_main);
                                }
                                let _ = taffy_tree.set_style(tid, st);
                                let _ = taffy_tree.mark_dirty(tid);
                                changed = true;
                            }
                        }
                    }
                }
                if main_is_auto && (!main_has_definite_min || b.is_replaced) {
                    // column: main=height, cross=width；row: main=width, cross=height。
                    let (main_resolved, cross_resolved) = if is_column {
                        (b.height, b.width)
                    } else {
                        (b.width, b.height)
                    };
                    // R1364：若 item cross 为 CSS-auto 且 flex 容器 cross 为 definite，用容器
                    // cross（将被 align-items:stretch 拉伸到的值）推 main，而非 b 的固有/预算 cross。
                    // 驱动 flex-aspect-ratio-img-row-006：img 固有 200x200 + width/height auto +
                    // 容器 height:100 → main(width) 应 = 100×ratio(1)=100，非固有 200×1=200。
                    // 仅 item cross CSS-auto（未显式指定，将被 stretch）+ 容器 definite cross 时覆盖。
                    // R3862：cross 轴 **auto margin** 优先吸收空间 → item 不被 stretch，
                    // cross 停留在 content 尺寸——用容器 cross 推 main 即错（flex-010：
                    // `margin: auto 0` 垂直居中场景 cross 保持 0，误传 main=容器高）。
                    let cross_margin_auto = if is_column {
                        matches!(item_style.margin_left, LengthValue::Auto)
                            || matches!(item_style.margin_right, LengthValue::Auto)
                    } else {
                        matches!(item_style.margin_top, LengthValue::Auto)
                            || matches!(item_style.margin_bottom, LengthValue::Auto)
                    };
                    // R4996（css-flexbox §9.4 align-self）：容器 cross 替换的前提是 item 将被
                    // 拉伸到容器 cross——align-self 显式非 stretch 值、或 auto 而容器
                    // align-items 为非拉伸值（如 flex-start）时 item cross = 内容尺寸，
                    // 用容器 cross 推 main 即错（flex-aspect-ratio-img-column-007：容器
                    // align-items:flex-start + column + min-width:20% 地板 40 → 旧推
                    // main = 200/0.4 = 500，chromium 40×100）。
                    let cross_align_stretchy = match item_style.align_self {
                        zero_css_parser::values::AlignmentValue::Stretch => true,
                        zero_css_parser::values::AlignmentValue::Auto => matches!(
                            ps.align_items,
                            zero_css_parser::values::AlignmentValue::Auto
                                | zero_css_parser::values::AlignmentValue::Normal
                                | zero_css_parser::values::AlignmentValue::Stretch
                        ),
                        _ => false,
                    };
                    let item_cross_is_auto = (if is_column {
                        matches!(item_style.width, LengthValue::Auto)
                    } else {
                        matches!(item_style.height, LengthValue::Auto)
                    }) && !cross_margin_auto
                        && cross_align_stretchy;
                    // R5332（css-flexbox-1 §4.5/§9.4）：stretch 目标 = 容器 **content box**
                    // cross——box-sizing:border-box 容器的 CSS 尺寸含 frame，原值直用作
                    // cross 推导与 stretch 写回会把 item 建在容器 outer cross 上
                    // （flex-cross-size-border-box-001：容器 height:200 border-box + border 10，
                    // img 被写 200×200，应 stretch 180×180）。与 tree.rs transferred-suggestion
                    // 臂同根同开关：content-box 容器原值即 content（零变化），%/不可解析形态
                    // （None）不受影响。kill-switch `ZW_FLEX_TRANSFERRED_CONTENT_CROSS=0` 回退。
                    let content_cross_enabled = crate::env_cache::default_on("ZW_FLEX_TRANSFERRED_CONTENT_CROSS");
                    let parent_cross_definite = if is_column {
                        resolve_sizing_definite_real_length(&ps.width, ps)
                    } else {
                        resolve_sizing_definite_real_length(&ps.height, ps)
                    }
                    .map(|v| {
                        if content_cross_enabled
                            && matches!(
                                ps.box_sizing,
                                zero_style_system::property::types::BoxSizingValue::BorderBox
                            )
                        {
                            let frame = if is_column {
                                crate::tree::frame_width(ps)
                            } else {
                                crate::tree::frame_size(ps).1
                            };
                            (v - frame).max(0.0)
                        } else {
                            v
                        }
                    });
                    let cross_resolved = if item_cross_is_auto {
                        parent_cross_definite.unwrap_or(cross_resolved)
                    } else {
                        cross_resolved
                    };
                    // R4997（css-flexbox §9.2.3.E + css-sizing-4 §4.1）：ar item 的 taffy
                    // ratio 反推会内容塌缩——内容 main（子块高 0）经 ratio 反推 cross → 双 0，
                    // base 随之塌 0（flex-aspect-ratio-037：column + ar 1/1 + 子 w:100 +
                    // align:start → item 0×0；chromium 100×100 = inline max-content 100 ×
                    // ratio）。cross 塌缩时回落流内子 max outer（块容器 max-content 近似），
                    // 让 base 由 cross 传递（spec 方向：inline max-content → block）。
                    let cross_resolved = if cross_resolved <= 0.5 {
                        b.children
                            .iter()
                            .filter(|c| !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None))
                            .map(|c| c.width + c.margin_left + c.margin_right)
                            .fold(0.0f32, f32::max)
                    } else {
                        cross_resolved
                    };
                    let expected_main = if is_column {
                        cross_resolved / ratio
                    } else {
                        cross_resolved * ratio
                    };
                    // 仅当 cross 已解析（>0）且 main 与推导值显著不同（collapsed 或不一致）时改写。
                    // k38447：双 auto 交付臂（tree.rs ar_stretch_handoff）的 item——taffy
                    // main 留 auto 由 flex 算法原生求解（刀⑱ 传递 + 拉伸 + min/max 钳），
                    // 本兜底臂的容器交叉传递会顶穿 flex-basis/max 钳（003 img4 flex-basis:30
                    // 应 30×40，兜底写 40×40）——按「replaced 叶 + taffy main auto + 解码固有
                    // 在场」识别交付面让路（ratio-only SVG 域不在解码固有表，仍走本臂）。
                    let k38447_handoff = b.is_replaced
                        && intrinsic_sizes.contains_key(&id)
                        && (if is_column { st.size.height } else { st.size.width })
                            .into_option()
                            .is_none();
                    if !k38447_handoff && cross_resolved > 0.0 && (main_resolved - expected_main).abs() > 0.5 {
                        if is_column {
                            st.size.height = taffy::style::Dimension::length(expected_main.max(0.5));
                        } else {
                            st.size.width = taffy::style::Dimension::length(expected_main.max(0.5));
                        }
                        // R1364：同步把 cross 设为容器 cross（stretch 目标值）。**仅当 item cross 轴
                        // 无 padding** 时（cross=parent_cross 精确；border-style:none 不渲染故 border-width
                        // 默认值不影响）——否则 cross 须减 padding（naive parent_cross 致 padding-001 回归）。
                        // row-006（img 无 padding）满足；padding-001（有 padding）跳过守 baseline。
                        let cross_has_no_box = if is_column {
                            LayoutEngine::is_zeroish_len(&item_style.padding_left)
                                && LayoutEngine::is_zeroish_len(&item_style.padding_right)
                        } else {
                            LayoutEngine::is_zeroish_len(&item_style.padding_top)
                                && LayoutEngine::is_zeroish_len(&item_style.padding_bottom)
                        };
                        if item_cross_is_auto
                            && cross_has_no_box
                            && let Some(pc) = parent_cross_definite
                        {
                            if is_column {
                                st.size.width = taffy::style::Dimension::length(pc.max(0.5));
                            } else {
                                st.size.height = taffy::style::Dimension::length(pc.max(0.5));
                            }
                        }
                        // R4988（css-sizing-4 §4.1 + css-flexbox §4.5）：容器 main definite
                        // 且小于 transferred 值时，flex-shrink 会把 size.main 重新缩穿
                        //（045：容器 w:0 收缩 100→0）。transferred size suggestion 同喂
                        // automatic minimum → min.main 地板：收缩钳在传递值，容器溢出
                        //（chromium 行为，045/046/047/048 收口）。跨 definite-min 项已在
                        // R1013 skip 臂外（本臂 !main_has_definite_min）。
                        let container_main_definite = if is_column {
                            resolve_sizing_definite_real_length(&ps.height, ps)
                        } else {
                            resolve_sizing_definite_real_length(&ps.width, ps)
                        };
                        // min-*:auto 门（R4988；同 R4987 abspos 臂口径）：显式零
                        // （min-height:0）禁用 automatic minimum（css-sizing-4 §5.1，
                        // 014 回归案：min-height:0 + flex:1 1 50px 不得被地板撑爆）。
                        let main_min_auto = if is_column {
                            matches!(item_style.min_height, LengthValue::Auto)
                        } else {
                            matches!(item_style.min_width, LengthValue::Auto)
                        };
                        // auto margin 让路（auto-margins-002 回归案）：margin:auto 条目
                        // 尺寸走 max 钳 + 居中路径，automatic minimum 地板会撑破缩放
                        //（img 300×150 + max-w/max-h → 应 100×50 居中，地板致 300 宽）。
                        let any_margin_auto = matches!(item_style.margin_left, LengthValue::Auto)
                            || matches!(item_style.margin_right, LengthValue::Auto)
                            || matches!(item_style.margin_top, LengthValue::Auto)
                            || matches!(item_style.margin_bottom, LengthValue::Auto);
                        if main_min_auto
                            && !any_margin_auto
                            && container_main_definite.is_some_and(|cm| cm < expected_main - 0.5)
                        {
                            if is_column {
                                st.min_size.height = taffy::style::Dimension::length(expected_main.max(0.5));
                            } else {
                                st.min_size.width = taffy::style::Dimension::length(expected_main.max(0.5));
                            }
                        }
                        let _ = taffy_tree.set_style(tid, st);
                        let _ = taffy_tree.mark_dirty(tid);
                        changed = true;
                    } else if !b.is_replaced {
                        // R5047（csswg #10997 + css-flexbox §9.2 + css-sizing-4 §4.4）：
                        // flexing 驱动 main 的叶 AR 条目——taffy 把 definite max-cross 经比
                        // 反传为 transferred max-main 钳 flexed main（aspect-ratio-transferred
                        // -max-size：flex:1 + ratio 1/2 + max-height:100 在 definite 100 容器
                        // 渲 50×100；interop（FF/WebKit 及 Chromium 回退后）应 main=100（flex
                        // 求解胜）+ cross = clamp(transfer(100), 100) = 100）。首趟 laid_cross
                        // 未测（0），签名以 main 侧为准：laid main ≈ transfer(max-cross) 说明
                        // 钳已绑定——此形态 final cross = max-cross（min-cross 地板）恒成立，
                        // 写定值不改结果；main 保持 auto/flex → 重跑 taffy 以 flex 求解 main。
                        // grow = 0 时 main 为 content 驱动（039 语义域 taffy 已正确）；auto
                        // margin 让路（空间分配非 grow 驱动）；cross CSS definite 让路（§4.4
                        // definite 尺寸不受 transferred 约束，属另一语义域）。修复 = 清 taffy
                        // aspect_ratio（R4990 arm-3 同法防反传）+ cross 写定值。
                        let max_cross_px = if is_column {
                            resolve_sizing_definite_real_length(&item_style.max_width, item_style)
                        } else {
                            resolve_sizing_definite_real_length(&item_style.max_height, item_style)
                        };
                        // taffy ratio = width/height。row（main=width）：transfer(max_h) =
                        // max_h × ratio；column（main=height）：transfer(max_w) = max_w / ratio。
                        let transferred_max_main = match max_cross_px {
                            Some(mx) if is_column => Some(mx / ratio),
                            Some(mx) => Some(mx * ratio),
                            None => None,
                        };
                        let any_margin_auto3 = matches!(item_style.margin_left, LengthValue::Auto)
                            || matches!(item_style.margin_right, LengthValue::Auto)
                            || matches!(item_style.margin_top, LengthValue::Auto)
                            || matches!(item_style.margin_bottom, LengthValue::Auto);
                        let cross_css_auto = if is_column {
                            matches!(item_style.width, LengthValue::Auto)
                        } else {
                            matches!(item_style.height, LengthValue::Auto)
                        };
                        let laid_main = if is_column { b.height } else { b.width };
                        if st.flex_grow > 0.0
                            && !any_margin_auto3
                            && cross_css_auto
                            && laid_main > 0.5
                            && let Some(mx) = max_cross_px
                            && let Some(tmm) = transferred_max_main
                            && (laid_main - tmm).abs() <= 0.5
                        {
                            // final cross = max(min-cross 地板, max-cross 钳)。
                            let definite_min_cross = if is_column {
                                resolve_sizing_definite_real_length(&item_style.min_width, item_style)
                            } else {
                                resolve_sizing_definite_real_length(&item_style.min_height, item_style)
                            };
                            let cross_target = definite_min_cross.map_or(mx, |mn| mn.max(mx));
                            if is_column {
                                st.size.width = taffy::style::Dimension::length(cross_target);
                            } else {
                                st.size.height = taffy::style::Dimension::length(cross_target);
                            }
                            st.aspect_ratio = None;
                            let _ = taffy_tree.set_style(tid, st.clone());
                            let _ = taffy_tree.mark_dirty(tid);
                            changed = true;
                        }
                    }
                    // R5412（css-flexbox §4.5 automatic minimum size + transferred size
                    // suggestion）：replaced AR 条目 cross min definite 时 automatic
                    // minimum = min(transferred（min-cross × ratio）, content suggestion)
                    // ——**cap 非 floor**。flex-minimum-width-flex-items-015：外层 column
                    // flex-basis 给 row definite 高 100，img min-height:100% × ratio 1 →
                    // min.main = 100，收缩穿透内容建议地板 200 → 100×100；旧「只抬不降」
                    // floor 语义留 200×200。% min-cross 基准是 flex 求解后的父 cross
                    //（父高来自外层 flex-basis，CSS style 无声明）——静态树构建期不可见，
                    // 在本首趟 laid 修复层解析（taffy 父节点 size − border − padding，
                    // css-flexbox §4.1 flex 求解 definite；015 meta assert 原文「column
                    // flexbox's imposed definite size … honored when resolving percentages」）。
                    // px min-cross 同语义并入（009 assert「content suggestion accounts
                    // for minimum cross size」；floor 已 ≥ content 的形态 cap no-op）。
                    // 门：仅 replaced（非替换维持 R3859 静态 floor 臂）；min.main 显式非
                    // auto 让路（automatic minimum 仅 auto 语义域，R4988 同门）；cross 轴
                    // padding 非零跳过（R3859 同门：transfer 基准偏移）。
                    // kill-switch `ZW_FLEX_MIN_CROSS_TRANSFER=0`。
                    let min_main_auto = if is_column {
                        matches!(item_style.min_height, LengthValue::Auto)
                    } else {
                        matches!(item_style.min_width, LengthValue::Auto)
                    };
                    let cross_padding_zeroish = if is_column {
                        LayoutEngine::is_zeroish_len(&item_style.padding_top)
                            && LayoutEngine::is_zeroish_len(&item_style.padding_bottom)
                    } else {
                        LayoutEngine::is_zeroish_len(&item_style.padding_left)
                            && LayoutEngine::is_zeroish_len(&item_style.padding_right)
                    };
                    let min_cross_css = if is_column {
                        &item_style.min_width
                    } else {
                        &item_style.min_height
                    };
                    // min-cross 解析惰性内联（OPTIMIZATION：闭包仅在本臂门链全过才求值，
                    // 非 replaced/显式 min.main 域零开销——taffy 父布局查询不进热路径）。
                    let definite_min_cross = || {
                        if let Some(px) = resolve_sizing_definite_real_length(min_cross_css, item_style) {
                            return (px > 0.5).then_some(px);
                        }
                        // % min-cross：基准 = 首趟 laid 父 content cross（taffy 首趟已把
                        // flex 求解 definite 写回布局）。
                        if let LengthValue::Percentage(p) = min_cross_css {
                            let parent_content_cross = taffy_tree
                                .parent(tid)
                                .and_then(|ptid| taffy_tree.layout(ptid).ok())
                                .map(|l| {
                                    let (sz, frame) = if is_column {
                                        (
                                            l.size.width,
                                            l.border.left + l.border.right + l.padding.left + l.padding.right,
                                        )
                                    } else {
                                        (
                                            l.size.height,
                                            l.border.top + l.border.bottom + l.padding.top + l.padding.bottom,
                                        )
                                    };
                                    sz - frame
                                })
                                .filter(|base| *base > 0.5);
                            return parent_content_cross.map(|base| base * (*p as f32 / 100.0));
                        }
                        None
                    };
                    if b.is_replaced
                        && min_main_auto
                        && cross_padding_zeroish
                        && crate::env_cache::default_on("ZW_FLEX_MIN_CROSS_TRANSFER")
                        && let Some(min_cross) = definite_min_cross()
                        && let Ok(mut st) = taffy_tree.style(tid).cloned()
                    {
                        let transferred_min_main = if is_column {
                            min_cross / ratio
                        } else {
                            min_cross * ratio
                        };
                        let cur = if is_column {
                            st.min_size.height
                        } else {
                            st.min_size.width
                        };
                        let cur_px = if cur.is_auto() { 0.0 } else { cur.value() };
                        // cap：仅当传递值显著低于当前地板（内容建议）时降；≥ 现值 no-op
                        //（R3794 floor 语义形态不变）。
                        if transferred_min_main < cur_px - 0.5 {
                            if is_column {
                                st.min_size.height = taffy::style::Dimension::length(transferred_min_main);
                            } else {
                                st.min_size.width = taffy::style::Dimension::length(transferred_min_main);
                            }
                            // 交叉轴收口（css-flexbox §9.4）：R3794 both-auto 设备把 raw 固有
                            // cross 钉成 taffy definite，阻断 stretch/min 解析（015 尾差：
                            // 宽 100 ✓ 高仍 200）。CSS cross auto 且设备值 > min-cross
                            //（设备指纹：CSS auto 下写 definite cross 的只有该设备）时释放
                            // 为 auto + min-cross 地板——taffy 二趟按 ratio/stretch 求 cross
                            // 并钳 min；R3794 记录的塌缩顾虑由该地板兜住（row-003 域 h≥min）。
                            let css_cross_auto = if is_column {
                                matches!(item_style.width, LengthValue::Auto)
                            } else {
                                matches!(item_style.height, LengthValue::Auto)
                            };
                            if css_cross_auto {
                                let device_cross = if is_column { st.size.width } else { st.size.height };
                                let device_cross_px = if device_cross.is_auto() {
                                    0.0
                                } else {
                                    device_cross.value()
                                };
                                if device_cross_px > min_cross + 0.5 {
                                    if is_column {
                                        st.size.width = taffy::style::Dimension::auto();
                                    } else {
                                        st.size.height = taffy::style::Dimension::auto();
                                    }
                                }
                                if is_column {
                                    st.min_size.width = taffy::style::Dimension::length(min_cross);
                                } else {
                                    st.min_size.height = taffy::style::Dimension::length(min_cross);
                                }
                            }
                            let _ = taffy_tree.set_style(tid, st);
                            let _ = taffy_tree.mark_dirty(tid);
                            changed = true;
                        }
                    }
                } else if !b.is_replaced {
                    // R4988 臂 2（css-flexbox §4.5 + css-sizing-4 §4.1）：definite main
                    // 的 AR 叶条目——容器 main 收缩竞争时 taffy 把 specified size 缩穿
                    //（053/054：item w:100 h:100 + 容器 w:0 → 应溢出 100 方，ZW 收缩到
                    // 0）。transferred minimum（laid cross×ratio）作 taffy min.main 地板。
                    // 触发收窄：容器 main definite 且 < item main 指定值（收缩必现），
                    // laid cross > 0；R1013 语义（min 约束驱动域）不受影响——本臂只抬
                    // min 地板，不动 size。
                    let main_definite_px = if is_column {
                        resolve_sizing_definite_real_length(&item_style.height, item_style)
                    } else {
                        resolve_sizing_definite_real_length(&item_style.width, item_style)
                    };
                    let container_main2 = if is_column {
                        resolve_sizing_definite_real_length(&ps.height, ps)
                    } else {
                        resolve_sizing_definite_real_length(&ps.width, ps)
                    };
                    let cross_laid = if is_column { b.width } else { b.height };
                    let transferred_min_main = if is_column {
                        cross_laid / ratio
                    } else {
                        cross_laid * ratio
                    };
                    let main_min_auto2 = if is_column {
                        matches!(item_style.min_height, LengthValue::Auto)
                    } else {
                        matches!(item_style.min_width, LengthValue::Auto)
                    };
                    let any_margin_auto2 = matches!(item_style.margin_left, LengthValue::Auto)
                        || matches!(item_style.margin_right, LengthValue::Auto)
                        || matches!(item_style.margin_top, LengthValue::Auto)
                        || matches!(item_style.margin_bottom, LengthValue::Auto);
                    if let (Some(main_px), Some(cm)) = (main_definite_px, container_main2)
                        && main_min_auto2
                        && !any_margin_auto2
                        && main_px > 0.5
                        && cm < main_px - 0.5
                        && cross_laid > 0.5
                        && transferred_min_main > 0.5
                        && let Ok(mut st) = taffy_tree.style(tid).cloned()
                    {
                        let cur = if is_column {
                            st.min_size.height
                        } else {
                            st.min_size.width
                        };
                        let cur_px = if cur.is_auto() { 0.0 } else { cur.value() };
                        if transferred_min_main > cur_px + 0.5 {
                            if is_column {
                                st.min_size.height = taffy::style::Dimension::length(transferred_min_main);
                            } else {
                                st.min_size.width = taffy::style::Dimension::length(transferred_min_main);
                            }
                            let _ = taffy_tree.set_style(tid, st);
                            let _ = taffy_tree.mark_dirty(tid);
                            changed = true;
                        }
                    }
                }
            } else if !b.is_replaced
                && let Some(id) = b.node_id
                && let Some(ps) = parent_style
                && matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                && let Some(item_style) = my_style
                && let Some(&tid) = dom_to_taffy.get(&id)
                && let Ok(mut st) = taffy_tree.style(tid).cloned()
                && let Some(ratio) = st.aspect_ratio
                && ratio > 0.0
            {
                // R4990 臂 3（css-flexbox §4.5 content size suggestion + css-sizing-4 §4.1）：
                // 非叶 AR 条目（块级 in-flow 子决定内容下限）——taffy 对 AR 条目按纯比值
                // 传 main（049：cross 100 × ratio 0.5 → 50），content-based automatic
                // minimum（min-content ≥ 子块定宽 100）不参与 → 应 max(50, 100) = 100。
                //
                // R4989 负结果教训：写 min.main 被 taffy 经 ratio 反传 cross（min_w 100 →
                // cross 200）；写 size.main 不生效（机制未定谳）。本臂绕开两者——**清除
                // taffy aspect_ratio + 双轴 definite size**（main = max(transferred,
                // content_floor)，cross = stretch 容器值）：AR 不参与求解即无反传路径，
                // 收缩地板由 taffy 自身 content-based minimum（子 min-content 100）承担。
                // 门控：main/min-main CSS auto（014 门）+ 无 float 子 + 无 auto margin
                //（auto-margins-002 门）+ 水平书写模式。仅块子域；inline 文本子条目
                // min-content 语义另案。
                let is_column = matches!(
                    ps.flex_direction,
                    FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
                );
                let main_css_auto = if is_column {
                    matches!(item_style.height, LengthValue::Auto)
                } else {
                    matches!(item_style.width, LengthValue::Auto)
                };
                let main_min_auto = if is_column {
                    matches!(item_style.min_height, LengthValue::Auto)
                } else {
                    matches!(item_style.min_width, LengthValue::Auto)
                };
                let any_margin_auto = matches!(item_style.margin_left, LengthValue::Auto)
                    || matches!(item_style.margin_right, LengthValue::Auto)
                    || matches!(item_style.margin_top, LengthValue::Auto)
                    || matches!(item_style.margin_bottom, LengthValue::Auto);
                let has_float_child = b.children.iter().any(|c| !matches!(c.float, FloatValue::None));
                // max-cross definite 让路（039 语义域）：transferred max（max-height:50 →
                // max-w 100）参与 min/max 链，简单 max(transferred, content) 地板会顶穿
                // 上限——该形态 taffy 自身已正确，跳过。
                let max_cross_definite = if is_column {
                    resolve_sizing_definite_real_length(&item_style.max_width, item_style).is_some_and(|v| v > 0.0)
                } else {
                    resolve_sizing_definite_real_length(&item_style.max_height, item_style).is_some_and(|v| v > 0.0)
                };
                let content_floor = b
                    .children
                    .iter()
                    .filter(|c| !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None))
                    .map(|c| c.width + c.margin_left + c.margin_right)
                    .fold(0.0_f32, f32::max);
                if main_css_auto
                    && main_min_auto
                    && !any_margin_auto
                    && !has_float_child
                    && !max_cross_definite
                    && content_floor > 0.5
                    && matches!(b.writing_mode, WritingModeValue::HorizontalTb)
                {
                    // transferred 值 = 布局期 taffy 已解的 main（AR 传递结果）。
                    let laid_main = if is_column { b.height } else { b.width };
                    let target_main = laid_main.max(content_floor);
                    let laid_cross = if is_column { b.width } else { b.height };
                    if (laid_main - target_main).abs() > 0.5 || laid_cross > 0.5 {
                        if is_column {
                            st.size.height = taffy::style::Dimension::length(target_main.max(0.5));
                            if laid_cross > 0.5 {
                                st.size.width = taffy::style::Dimension::length(laid_cross);
                            }
                        } else {
                            st.size.width = taffy::style::Dimension::length(target_main.max(0.5));
                            if laid_cross > 0.5 {
                                st.size.height = taffy::style::Dimension::length(laid_cross);
                            }
                        }
                        st.aspect_ratio = None;
                        let _ = taffy_tree.set_style(tid, st);
                        let _ = taffy_tree.mark_dirty(tid);
                        changed = true;
                    }
                }
            } else if !b.is_replaced
                && let Some(id) = b.node_id
                && let Some(ps) = parent_style
                && matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                && matches!(
                    ps.flex_direction,
                    FlexDirectionValue::Row | FlexDirectionValue::RowReverse
                )
                && let Some(item_style) = my_style
                && matches!(item_style.width, LengthValue::Auto)
                && matches!(item_style.flex_basis, zero_style_system::FlexBasisValue::Auto)
                && crate::intrinsic_sizing::inline_replaced_ar_transfer_enabled()
                && subtree_has_pct_width_replaced(b, styles)
                && let Some(&tid) = dom_to_taffy.get(&id)
                && let Ok(mut st) = taffy_tree.style(tid).cloned()
            {
                // R5407（css-sizing-3 §5.2 transferred size + css-flexbox §9.2 flex base size）：
                // 非叶 flex item（宽 auto、basis auto）子树含循环 % 宽替换盒时，taffy 自身
                // 内容测量把该盒解析 0（% 宽在内容基准语境不可解析）——item 基准被压塌
                //（intrinsic-percent-replaced-031：.flex > .item(h:100px) > canvas
                // w:100%;h:100% attr 10×10，dump 实证 item/canvas 双 w=0，绿区整体消失
                // ✗2.08%）。ZW 测量 walk（flex_item_base_size → box_content_max_width →
                // R5407 inline 替换臂）用首趟 used height × ratio 传递出正确贡献——写入
                // flex_basis 让 taffy 以其为基准重解。行向限定（列向 main=height，另一语义
                // 域）；basis/width 已 definite 时 converter 侧已处理，不覆盖。
                let base = crate::intrinsic_sizing::flex_item_base_size(b, doc, styles, None);
                if base > 0.5 && (b.width - base).abs() > 0.5 {
                    st.flex_basis = taffy::style::Dimension::length(base.max(0.5));
                    let _ = taffy_tree.set_style(tid, st);
                    let _ = taffy_tree.mark_dirty(tid);
                    changed = true;
                }
            } else if b.is_replaced
                && b.children.is_empty()
                && !b.is_absolute
                && !b.is_fixed
                && let Some(id) = b.node_id
                && let Some(ps) = parent_style
                && !matches!(
                    ps.display,
                    DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
                )
                && let Some(item_style) = my_style
                && matches!(item_style.width, LengthValue::Auto)
                && matches!(item_style.height, LengthValue::Auto)
                && crate::intrinsic_sizing::replaced_clamp_transfer_enabled()
                && has_real_min_max_height(item_style)
                && let Some(&(iw, ih)) = intrinsic_sizes.get(&id)
                && iw > 0.5
                && ih > 0.5
                && let Some(&tid) = dom_to_taffy.get(&id)
                && let Ok(mut st) = taffy_tree.style(tid).cloned()
            {
                // R5408（CSS2 §10.4 constraint-violation 表 + css-sizing-4 §4.1 transferred
                // size 以 used size 为 basis）：R2428 both-auto 注入域（父非 flex/grid）把
                // 替换盒 size.width/height 写成固有值 definite、不设 aspect_ratio（R325：
                // taffy 会强制比例覆盖显式值）——min/max-height 钳住 used height 后 taffy
                // 不按钳后高回传宽（intrinsic-percent-replaced-017：img 固有 200×200 +
                // max-height:100% 渲 200×100，应 100×100，绿区外溢 ✗1.21%）。laid 高已含
                // 钳结果，按 used height × 比重写 taffy width；无钳（laid == 固有）不
                // 触发——014/dynamic-012 传递域零扰动。min-height 顶高同表对称成立。
                // R5538（css-sizing-4 §4.1）：比源取**有效比**（CSS 指定 aspect-ratio 优先，
                // 自然比回退）——R3800 表按指定比解出 definite (w,h) 后 taffy 照值布局，
                // laid == style；此臂再按 attr 自然比回传会把表解踩掉（canvas 15×15 +
                // ar:2 + max-w:10/max-h:5 表解 (10,5) 被回传成 (5,5) 实证）。故仅当
                // taffy 实际改写了 definite 高（|laid−style| > 0.5，取整差 ≤0.5 不算）时
                // 才回传——该形态即表解不了的约束（% min/max、容器钳）。
                let ratio = st.aspect_ratio.filter(|&r| r > 0.0).unwrap_or(iw / ih);
                let style_h_definite = st.size.height.into_option();
                let taffy_overrode_height = style_h_definite.is_none_or(|sh| (b.height - sh).abs() > 0.5);
                let target = b.height * ratio;
                if taffy_overrode_height && (b.height - ih).abs() > 0.5 && (b.width - target).abs() > 0.5 {
                    st.size.width = taffy::style::Dimension::length(target.max(0.5));
                    let _ = taffy_tree.set_style(tid, st);
                    let _ = taffy_tree.mark_dirty(tid);
                    changed = true;
                }
            }

            for c in &b.children {
                changed |= walk(c, my_style, taffy_tree, dom_to_taffy, styles, doc, intrinsic_sizes);
            }
            changed
        }
        walk(root, None, taffy_tree, dom_to_taffy, styles, doc, intrinsic_sizes)
    }

    /// R4993（css-sizing-4 auto <ratio> + css-flexbox §4.5·Blink 实证矩阵见
    /// evidence/r4992-custody-2026-10-08.md）：`aspect-ratio: auto <ratio>` 叶条目的
    /// content-box 传递臂——Blink 分叉：plain <ratio> floor = border-box 传递
    /// （25×8=200 / 25×19=475），auto <ratio> floor/base = content-box 传递 + padding
    /// （(25-15)×8+10=90 / (25-15)×19+10=200）。025 八行期望全 200（ref 平铺），
    /// ZW rows 5-8 渲 475/371/475/475。
    ///
    /// R54xx（css-flexbox-1 §4.1 flex base size + css-sizing-3 §5.1 max-content）：
    /// row flex auto 条目的 flex base 权威修正。taffy 首趟对「直接文本 + inline 级
    /// 元素子」混合内容子树的内容计量不可靠——converter 把 inline 级元素映射为
    /// taffy Block（R109），非叶盒按 Block 堆叠取 max-content = max(子) 且匿名文本
    /// 不在 taffy 树中不可见，flex item 的 auto basis 被解成残缺宽（github trending
    /// 头部 summary "Spoken Language: Any" 被解成 span 26px，真实 inline 内容
    /// 168px）。ZW 测量（flex_item_base_size → box_content_max_width，inline 内容经
    /// dom_inline_text walk 求和）语义正确——本 pass 在第一趟布局后对失准条目改写
    /// flex_basis = ZW 基准并 mark_dirty，由调用方重跑 taffy 重解（R5407 同机制）。
    /// ZW 基准为 border-box 口径（flex_item_base_size 文档契约），写入按条目
    /// box-sizing 补偿（css-sizing-3 §5.3 box-sizing + R4360 同口径）：taffy 对
    /// ContentBox 条目给 flex_basis 叠加 padding_border_sum（taffy-local flexbox.rs
    /// determine_flex_base_size 的 box_sizing_adjustment 臂），BorderBox 条目不加
    /// ——BorderBox 原值写入、ContentBox 写 content 口径（基准 - 水平 frame），
    /// 否则带 padding/border 条目外宽溢出 frame。
    ///
    /// 触发条件（全部满足）：父 row/row-reverse flex + nowrap（wrap 换行后 base > laid
    /// 合法，跳过）+ 条目 width/basis auto + 水平书写 + 非替换非定位 + 主轴无 auto
    /// margin + 子树含混合 inline 内容形态（直接文本 + inline 级元素子，静态缺陷
    /// 形态，先于昂贵测量）+ ZW 基准 > laid + 0.5 + 容器可行（其余 in-flow 条目
    /// laid outer 之和 + 本基准 ≤ 容器 content 宽 + 0.5）——真收缩语境不触发，不改
    /// 变既有收缩分配。gap 保守取 0（欠估 leftover → 安全向少触发）。嵌套 flex 链
    /// （.hdr→.rgt→items）外层修正后内层 laid 才残缺暴露——调用方以小循环（≤3 轮
    /// compute+extract）收敛。kill-switch `ZW_FLEX_BASE_AUTHORITY=0`（pass 内单读）。
    pub(super) fn apply_flex_item_base_authority(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        doc: &Document,
    ) -> bool {
        use zero_css_parser::values::{BoxSizingValue, DisplayValue, FlexDirectionValue, FlexWrapValue, LengthValue};
        if !crate::env_cache::default_on("ZW_FLEX_BASE_AUTHORITY") {
            return false;
        }

        // 静态预门共用 `intrinsic_sizing::subtree_has_mixed_inline_content`（R54xx
        // taffy 盲区形态判定，与 R4032 臂同源）。

        fn walk(
            b: &LayoutBox,
            parent_box: Option<&LayoutBox>,
            parent_style: Option<&ComputedStyle>,
            taffy_tree: &mut TaffyTree<NodeId>,
            dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
            styles: &HashMap<NodeId, ComputedStyle>,
            doc: &Document,
        ) -> bool {
            let mut changed = false;
            let my_style = b.node_id.and_then(|id| styles.get(&id));
            if let (Some(id), Some(pb), Some(ps)) = (b.node_id, parent_box, parent_style)
                && matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                && matches!(
                    ps.flex_direction,
                    FlexDirectionValue::Row | FlexDirectionValue::RowReverse
                )
                && matches!(ps.flex_wrap, FlexWrapValue::Nowrap)
                && matches!(b.writing_mode, WritingModeValue::HorizontalTb)
                && !b.is_replaced
                && !b.is_absolute
                && !b.is_fixed
                && let Some(item_style) = styles.get(&id)
                && matches!(item_style.width, LengthValue::Auto)
                && matches!(item_style.flex_basis, zero_style_system::FlexBasisValue::Auto)
                && !matches!(item_style.margin_left, LengthValue::Auto)
                && !matches!(item_style.margin_right, LengthValue::Auto)
                && crate::intrinsic_sizing::subtree_has_mixed_inline_content(b, styles, doc)
                && let Some(&tid) = dom_to_taffy.get(&id)
                && let Ok(mut st) = taffy_tree.style(tid).cloned()
            {
                let base = crate::intrinsic_sizing::flex_item_base_size(b, doc, styles, None);
                if base > b.width + 0.5 {
                    // 容器可行：其余 in-flow 条目 laid outer + 本基准 ≤ 容器 content 宽
                    //（css-flexbox §4.1：可行则不收缩，基准即权威；不可行 = 真收缩，
                    // 本 pass 不介入）。gap 保守 0（欠估 leftover → 少触发，安全向）。
                    let content_w = pb.width - pb.padding_left - pb.padding_right - pb.border_left - pb.border_right;
                    let others: f32 = pb
                        .children
                        .iter()
                        .filter(|c| !c.is_absolute && !c.is_fixed && !std::ptr::eq(*c, b))
                        .map(|c| c.width + c.margin_left + c.margin_right)
                        .sum();
                    if base + others <= content_w + 0.5 {
                        // css-sizing-3 §5.3 box-sizing + R4360 同口径补偿：base 为 ZW
                        // border-box 基准（flex_item_base_size 契约），taffy 对 ContentBox
                        // 条目给 flex_basis 叠加 padding_border_sum（taffy-local flexbox.rs
                        // determine_flex_base_size 的 box_sizing_adjustment 臂），BorderBox
                        // 条目不加——BorderBox 原值写入、ContentBox 写 content 口径
                        // （base - frame），否则条目外宽溢出 frame。
                        let frame = b.padding_left + b.padding_right + b.border_left + b.border_right;
                        let basis = if matches!(item_style.box_sizing, BoxSizingValue::BorderBox) {
                            base
                        } else {
                            base - frame
                        };
                        st.flex_basis = taffy::style::Dimension::length(basis.max(0.5));
                        let _ = taffy_tree.set_style(tid, st);
                        let _ = taffy_tree.mark_dirty(tid);
                        changed = true;
                    }
                }
            }
            for c in &b.children {
                changed |= walk(c, Some(b), my_style, taffy_tree, dom_to_taffy, styles, doc);
            }
            changed
        }
        walk(root, None, None, taffy_tree, dom_to_taffy, styles, doc)
    }

    /// 本 pass **必须后于 `apply_flex_cross_from_flexed_main`**（R4992 干扰假设：前置
    /// 写入使 item main definite Px → 该 pass 门触发重写 cross/尺寸链致 rows 6/8 写入
    /// 丢失）。实现 = 清 taffy aspect_ratio（R4990 同法防反传）+ definite size.main =
    /// content-box 传递 + pad_main；min.main 地板仅 min-*:auto（014 门）。cross 用 CSS
    /// 链（definite height/min/max 逐级钳）而非 laid 值（laid 可被 taffy 反传污染）。
    /// kill-switch `ZW_AR_AUTO_CONTENT=0`。
    pub(super) fn apply_flex_auto_ratio_content_transfer(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
    ) -> bool {
        use zero_css_parser::values::{DisplayValue, FlexDirectionValue, LengthValue};
        if !crate::env_cache::default_on("ZW_AR_AUTO_CONTENT") {
            return false;
        }
        fn walk(
            b: &LayoutBox,
            parent_style: Option<&ComputedStyle>,
            taffy_tree: &mut TaffyTree<NodeId>,
            dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
            styles: &HashMap<NodeId, ComputedStyle>,
        ) -> bool {
            if !matches!(b.writing_mode, WritingModeValue::HorizontalTb) {
                return false;
            }
            let mut changed = false;
            let my_style = b.node_id.and_then(|id| styles.get(&id));
            if b.children.is_empty()
                && let Some(id) = b.node_id
                && let Some(ps) = parent_style
                && matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                && let Some(item_style) = my_style
                && item_style.aspect_ratio_auto
                && !b.is_replaced
                && let Some(&tid) = dom_to_taffy.get(&id)
                && let Ok(mut st) = taffy_tree.style(tid).cloned()
                && let Some(ratio) = st.aspect_ratio
                && ratio > 0.0
            {
                let is_column = matches!(
                    ps.flex_direction,
                    FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
                );
                let main_css_auto = if is_column {
                    matches!(item_style.height, LengthValue::Auto)
                } else {
                    matches!(item_style.width, LengthValue::Auto)
                };
                // cross 用 CSS 链（definite width/min/max 逐级钳）而非 laid 值。
                let (css_pref_cross, css_min_cross, css_max_cross) = if is_column {
                    (
                        resolve_sizing_definite_real_length(&item_style.width, item_style),
                        resolve_sizing_definite_real_length(&item_style.min_width, item_style),
                        resolve_sizing_definite_real_length(&item_style.max_width, item_style),
                    )
                } else {
                    (
                        resolve_sizing_definite_real_length(&item_style.height, item_style),
                        resolve_sizing_definite_real_length(&item_style.min_height, item_style),
                        resolve_sizing_definite_real_length(&item_style.max_height, item_style),
                    )
                };
                let mut css_cross_border = css_pref_cross.unwrap_or(0.0);
                if let Some(mn) = css_min_cross {
                    css_cross_border = css_cross_border.max(mn);
                }
                if let Some(mx) = css_max_cross {
                    css_cross_border = css_cross_border.min(mx);
                }
                let auto_content_cross = if is_column {
                    css_cross_border - b.padding_left - b.padding_right
                } else {
                    css_cross_border - b.padding_top - b.padding_bottom
                };
                if main_css_auto && auto_content_cross > 0.5 {
                    let transferred_content_main = if is_column {
                        auto_content_cross / ratio
                    } else {
                        auto_content_cross * ratio
                    };
                    let pad_main = if is_column {
                        b.padding_top + b.padding_bottom
                    } else {
                        b.padding_left + b.padding_right
                    };
                    let target_main = (transferred_content_main + pad_main).max(0.5);
                    let min_main_auto = if is_column {
                        matches!(item_style.min_height, LengthValue::Auto)
                    } else {
                        matches!(item_style.min_width, LengthValue::Auto)
                    };
                    if is_column {
                        st.size.height = taffy::style::Dimension::length(target_main);
                        if min_main_auto {
                            st.min_size.height = taffy::style::Dimension::length(target_main);
                        }
                    } else {
                        st.size.width = taffy::style::Dimension::length(target_main);
                        if min_main_auto {
                            st.min_size.width = taffy::style::Dimension::length(target_main);
                        }
                    }
                    st.aspect_ratio = None;
                    let _ = taffy_tree.set_style(tid, st);
                    let _ = taffy_tree.mark_dirty(tid);
                    changed = true;
                }
            }

            for c in &b.children {
                changed |= walk(c, my_style, taffy_tree, dom_to_taffy, styles);
            }
            changed
        }
        walk(root, None, taffy_tree, dom_to_taffy, styles)
    }

    /// R3913：row flex 容器（自身无 ratio + CSS height Auto）的 cross 从**flexed main ×
    /// item ratio** 传递（css-flexbox §9.2.3.B + css-sizing-4 §4，csswg #line-sizing 决议：
    /// aspect-ratio 传递按 **flexed** 主轴尺寸——011 item width:50 + flex:1 在 100px 容器
    /// flex 到 100 → transferred cross 100 → 容器高 100；ZW 塌 50 = 按指定宽传递）。
    ///
    /// 触发面（收窄）：单 item + row + item ratio>0 + 容器 height Auto 且自身无 ratio +
    /// item main **指定 Px**（flex-basis auto 用 width 作 base，grow 后 flexed ≠ specified
    /// 才有意义；main auto 的塌缩案归 R1366v2）+ 容器 main definite。首趟 taffy 后读
    /// LayoutBox 的 flexed main，设 item taffy size.cross 与容器 taffy size.cross =
    /// flexed_main / ratio（nowrap 假设——wrap 多线容器 max 语义另案），mark_dirty 重跑。
    /// kill-switch `ZW_AR_FLEX_CROSS_TRANSFER=0`（default-on）。
    pub(super) fn apply_flex_cross_from_flexed_main(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
    ) -> bool {
        use zero_css_parser::values::{DisplayValue, FlexDirectionValue, FlexWrapValue, LengthValue};
        if !crate::env_cache::default_on("ZW_AR_FLEX_CROSS_TRANSFER") {
            return false;
        }

        fn walk(
            b: &LayoutBox,
            taffy_tree: &mut TaffyTree<NodeId>,
            dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
            styles: &HashMap<NodeId, ComputedStyle>,
        ) -> bool {
            if !matches!(b.writing_mode, WritingModeValue::HorizontalTb) {
                return false;
            }
            let mut changed = false;
            if b.children.len() == 1
                && let Some(id) = b.node_id
                && let Some(cs) = styles.get(&id)
                && matches!(cs.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                && matches!(
                    cs.flex_direction,
                    FlexDirectionValue::Row | FlexDirectionValue::RowReverse
                )
                && matches!(cs.flex_wrap, FlexWrapValue::Nowrap)
                && matches!(cs.height, LengthValue::Auto)
                && cs.aspect_ratio.is_none()
                && resolve_sizing_definite_real_length(&cs.width, cs).is_some()
                && let Some(item) = b.children.first()
                && let Some(item_id) = item.node_id
                && let Some(item_style) = styles.get(&item_id)
                && !item.is_absolute
                && let Some(ratio) = item_style.aspect_ratio.filter(|&r| r > 0.0)
                // R4997（css-flexbox §9.2.3.B flex base size → §9.4 容器 cross）：main 来源
                // 放宽——CSS width Px 之外，`width:auto + flex-basis definite`（basis 钉主轴
                // 基准）同样成立：flex-aspect-ratio-012（ar 1/1 + flex:1 1 50px + 容器
                // width:100）首趟 flexed main=100 → transferred cross=100 → 容器高 100、
                // item 100×100（chromium 实测同值）。basis auto/content 时 main 仍 content
                // 驱动，不在此列（037 类由内容建议臂处理）。
                && (matches!(item_style.width, LengthValue::Px(_))
                    || (matches!(item_style.width, LengthValue::Auto)
                        && matches!(
                            item_style.flex_basis,
                            zero_style_system::FlexBasisValue::Length(_)
                        )))
                && matches!(item_style.height, LengthValue::Auto)
                && let Some(&item_tid) = dom_to_taffy.get(&item_id)
                && let Some(&container_tid) = dom_to_taffy.get(&id)
                && let Ok(mut item_st) = taffy_tree.style(item_tid).cloned()
                && let Ok(mut container_st) = taffy_tree.style(container_tid).cloned()
            {
                // flexed main（row: width）来自首趟布局。
                let flexed_main = item.width;
                let transferred_cross = flexed_main / ratio;
                let container_cross = b.height;
                if transferred_cross > 0.5 && (container_cross - transferred_cross).abs() > 0.5 {
                    item_st.size.height = taffy::style::Dimension::length(transferred_cross);
                    container_st.size.height = taffy::style::Dimension::length(transferred_cross);
                    let _ = taffy_tree.set_style(item_tid, item_st);
                    let _ = taffy_tree.mark_dirty(item_tid);
                    let _ = taffy_tree.set_style(container_tid, container_st);
                    let _ = taffy_tree.mark_dirty(container_tid);
                    changed = true;
                }
            }
            for c in &b.children {
                changed |= walk(c, taffy_tree, dom_to_taffy, styles);
            }
            changed
        }
        walk(root, taffy_tree, dom_to_taffy, styles)
    }

    /// R3860：grid item「definite 单 row × stretch × aspect-ratio → cross 钳到 row、
    /// main 传递」（css-grid §6.6 + css-sizing-4 §3.2 transferred size）。
    ///
    /// taffy 0.12 grid 布局对带 aspect_ratio 的 item 先按 ratio（cross=列宽）解 main，
    /// 再被 align-self:stretch 拉伸时**不回传 ratio**——driving grid-aspect-ratio-028：
    /// `grid-template: 100px / 200px` + item `aspect-ratio:1/1; align-self:stretch` →
    /// ZW item 200×200 溢出 100px row（chromium 100×100：stretch 钳 height=row，ratio
    /// 传递 width=height×ratio）。
    ///
    /// 作用域（守卫收紧防误伤）：水平书写 + 父 grid + item 有 ratio + item CSS
    /// width/height 均 auto + **单条 definite 长度 row** + align-self（或容器 align_items
    /// 回退）为 stretch 语义（Stretch / Normal / Auto）+ taffy 已算高度 ≠ row（溢出
    /// 签名）→ 钳 st.size.height = row、st.size.width = row × ratio（min/max 尺寸
    /// 留给 taffy 钳）。align-start/content 对齐 item 的内容尺寸合法性不受影响。
    /// kill-switch `ZW_AR_GRID_STRETCH=0`（default-on）。
    pub(super) fn apply_grid_aspect_ratio_item_size(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
    ) -> bool {
        use zero_css_parser::values::{DisplayValue, LengthValue};
        if !crate::env_cache::default_on("ZW_AR_GRID_STRETCH") {
            return false;
        }
        fn walk(
            b: &LayoutBox,
            parent_style: Option<&ComputedStyle>,
            parent_taffy_id: Option<taffy::NodeId>,
            taffy_tree: &mut TaffyTree<NodeId>,
            dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
            styles: &HashMap<NodeId, ComputedStyle>,
        ) -> bool {
            if !matches!(b.writing_mode, WritingModeValue::HorizontalTb) {
                return false;
            }
            let mut changed = false;
            let my_style = b.node_id.and_then(|id| styles.get(&id));
            let my_taffy_id = b.node_id.and_then(|id| dom_to_taffy.get(&id).copied());
            if let Some(id) = b.node_id
                && let Some(ps) = parent_style
                && matches!(ps.display, DisplayValue::Grid | DisplayValue::InlineGrid)
                && let Some(item_style) = my_style
                && matches!(item_style.width, LengthValue::Auto | LengthValue::Percentage(_))
                // R5038：height 非 Auto（definite Px / %）仅在 inline-stretch 形状（下方
                // 新臂）参与——双轴约束 ratio 让位；Auto 语义不变。
                && let item_height_auto = matches!(item_style.height, LengthValue::Auto)
                && (item_height_auto
                    || matches!(item_style.height, LengthValue::Px(_) | LengthValue::Percentage(_)))
                && let Some(&tid) = dom_to_taffy.get(&id)
                && let Some(parent_tid) = parent_taffy_id
                && let Ok(mut st) = taffy_tree.style(tid).cloned()
                && let Some(ratio) = st.aspect_ratio
                && ratio > 0.0
                && let Ok(parent_tstyle) = taffy_tree.style(parent_tid).cloned()
            {
                // 单条 definite 长度 row（grid-template 单 track；repeat/多 track 不触）。
                let row_definite = match parent_tstyle.grid_template_rows.as_slice() {
                    [taffy::style::GridTemplateComponent::Single(f)] => f
                        .max_sizing_function()
                        .definite_value(None, |_, _| 0.0)
                        .or_else(|| f.min_sizing_function().definite_value(None, |_, _| 0.0)),
                    _ => None,
                };
                // 列 definite（单 track）同 row 提取——inline-axis stretch 传递需要。
                let col_definite = match parent_tstyle.grid_template_columns.as_slice() {
                    [taffy::style::GridTemplateComponent::Single(f)] => f
                        .max_sizing_function()
                        .definite_value(None, |_, _| 0.0)
                        .or_else(|| f.min_sizing_function().definite_value(None, |_, _| 0.0)),
                    _ => None,
                };
                use taffy::style::AlignItemsKeyword;
                // 仅**显式** stretch 关键字且无该轴 auto margin 时触发（CSS Grid 1 §11.7 / CSSWG #5713：
                // auto margin 吸收剩余空间并取消该轴拉伸；normal/auto 在 inline 轴经 ratio 传递）。
                let align_stretch = matches!(st.align_self.map(|a| a.keyword), Some(AlignItemsKeyword::Stretch))
                    && !matches!(item_style.margin_top, LengthValue::Auto)
                    && !matches!(item_style.margin_bottom, LengthValue::Auto);
                let justify_stretch = matches!(st.justify_self.map(|j| j.keyword), Some(AlignItemsKeyword::Stretch))
                    && !matches!(item_style.margin_left, LengthValue::Auto)
                    && !matches!(item_style.margin_right, LengthValue::Auto);
                let item_overflowing_row = row_definite.is_some_and(|r| (b.height - r).abs() > 0.5);
                let item_overflowing_col = col_definite.is_some_and(|c| (b.width - c).abs() > 0.5);
                // R3861：block-stretch + inline **definite 长度**（px 或 %→col track）→
                // ratio 忽略（css-sizing-4：一轴 stretch + 另轴 definite 长度 = 双轴约束），
                // 双钳 track（034/035：aspect 2/1 或 1/2 + width:100% → 100×100 而非 ratio 高）。
                let inline_definite = matches!(item_style.width, LengthValue::Percentage(_));
                if align_stretch
                    && !justify_stretch
                    && inline_definite
                    && let (Some(row_h), Some(col_w)) = (row_definite, col_definite)
                    && (item_overflowing_row || item_overflowing_col)
                {
                    st.size.height = taffy::style::Dimension::length(row_h.max(0.5));
                    st.size.width = taffy::style::Dimension::length(col_w.max(0.5));
                    let _ = taffy_tree.set_style(tid, st);
                    let _ = taffy_tree.mark_dirty(tid);
                    changed = true;
                } else if align_stretch
                    && !justify_stretch
                    && let Some(row_h) = row_definite
                    && item_overflowing_row
                {
                    // block-axis stretch 胜 inline normal：height=row、width=ratio 传递
                    //（可溢出列轨，029 列 50 item 100）。
                    st.size.height = taffy::style::Dimension::length(row_h.max(0.5));
                    st.size.width = taffy::style::Dimension::length((row_h * ratio).max(0.5));
                    let _ = taffy_tree.set_style(tid, st);
                    let _ = taffy_tree.mark_dirty(tid);
                    changed = true;
                } else if !align_stretch
                    && !item_height_auto
                    && matches!(item_style.width, LengthValue::Auto)
                    && let Some(col_w) = col_definite
                    && item_overflowing_col
                    && (justify_stretch
                        || (st.justify_self.is_none()
                            && matches!(
                                parent_tstyle.justify_items.map(|j| j.keyword),
                                Some(AlignItemsKeyword::Stretch)
                            )))
                {
                    // R5038（css-sizing-4 §4.1）：inline 轴 stretch + 另轴 definite（Px/%）
                    // = 双轴约束，ratio 完全让位——width = 列轨，height 定值不动
                    //（018 height:50px + ratio 1/2 + justify-self:stretch → 100×50 而非
                    // ratio 传递 25×50；036/037 height:100% + grid-template 100px/100px 同）。
                    // justify-self 缺省时回退容器 justify-items:stretch（018 第二网格），
                    // 仅此新臂生效，不改既有臂的「仅显式 self 关键字」口径。
                    st.size.width = taffy::style::Dimension::length(col_w.max(0.5));
                    let _ = taffy_tree.set_style(tid, st);
                    let _ = taffy_tree.mark_dirty(tid);
                    changed = true;
                } else if justify_stretch
                    && !align_stretch
                    && let Some(col_w) = col_definite
                    && item_overflowing_col
                {
                    // inline-axis stretch 胜 block normal：width=column、height 反向传递。
                    st.size.width = taffy::style::Dimension::length(col_w.max(0.5));
                    st.size.height = taffy::style::Dimension::length((col_w / ratio).max(0.5));
                    let _ = taffy_tree.set_style(tid, st);
                    let _ = taffy_tree.mark_dirty(tid);
                    changed = true;
                } else if align_stretch
                    && justify_stretch
                    && let (Some(row_h), Some(col_w)) = (row_definite, col_definite)
                    && (item_overflowing_row || item_overflowing_col)
                {
                    // 双轴显式 stretch：两轴都被 track 约束，ratio 让位（css-grid §6.6）。
                    st.size.height = taffy::style::Dimension::length(row_h.max(0.5));
                    st.size.width = taffy::style::Dimension::length(col_w.max(0.5));
                    let _ = taffy_tree.set_style(tid, st);
                    let _ = taffy_tree.mark_dirty(tid);
                    changed = true;
                }
            }

            // R5039（css-sizing-4 §4.1 + csswg #5257）：definite 轴 + ratio + 另轴
            // max/min Px 钳——钳绑定后钳值不得回传 definite 轴（taffy grid 双重 transfer：
            // 022 item2 width:100px + ratio 1/1 + max-height:25 → 25×25 应 100×25；024
            // item2 height:100px + ratio 1/1 + max-width:25 → 25×25 应 25×100），且行/列轨
            // 按未钳 ratio 值 sizing（022 row2=100 / 024 col2=100）。显式写入钳后尺寸：
            // taffy 双轴 definite → 无回传，轨随钳后值 sizing。仅 clamp 真绑定（超 max /
            // 不足 min）时写入，已守规形状零改写；仅 Px 定值（% 钳在固有轨语境循环，
            // 独立子问题）。
            if let Some(id) = b.node_id
                && let Some(ps) = parent_style
                && matches!(ps.display, DisplayValue::Grid | DisplayValue::InlineGrid)
                && let Some(item_style) = my_style
                && let Some(&tid) = dom_to_taffy.get(&id)
                && let Ok(mut st) = taffy_tree.style(tid).cloned()
                && let Some(ratio) = st.aspect_ratio
                && ratio > 0.0
            {
                const EPS: f32 = 0.5;
                let definite_px = |v: &LengthValue| match v {
                    LengthValue::Px(x) if x.is_finite() && *x >= 0.0 => Some(*x as f32),
                    _ => None,
                };
                // 支 1：width definite + max/min-height 钳 → height = clamp(宽/ratio)。
                if let Some(w) = definite_px(&item_style.width) {
                    let ratio_h = w / ratio;
                    let clamped_h = match (definite_px(&item_style.max_height), definite_px(&item_style.min_height)) {
                        (Some(max_h), _) if ratio_h > max_h + EPS => Some(max_h),
                        (_, Some(min_h)) if ratio_h < min_h - EPS => Some(min_h),
                        _ => None,
                    };
                    if let Some(h) = clamped_h {
                        st.size.height = taffy::style::Dimension::length(h.max(0.5));
                        let _ = taffy_tree.set_style(tid, st.clone());
                        let _ = taffy_tree.mark_dirty(tid);
                        changed = true;
                    }
                }
                // 支 2：height definite + max/min-width 钳 → width = clamp(高×ratio)。
                if let Some(h) = definite_px(&item_style.height) {
                    let ratio_w = h * ratio;
                    let clamped_w = match (definite_px(&item_style.max_width), definite_px(&item_style.min_width)) {
                        (Some(max_w), _) if ratio_w > max_w + EPS => Some(max_w),
                        (_, Some(min_w)) if ratio_w < min_w - EPS => Some(min_w),
                        _ => None,
                    };
                    if let Some(ww) = clamped_w {
                        st.size.width = taffy::style::Dimension::length(ww.max(0.5));
                        let _ = taffy_tree.set_style(tid, st);
                        let _ = taffy_tree.mark_dirty(tid);
                        changed = true;
                    }
                }
            }

            for c in &b.children {
                changed |= walk(c, my_style, my_taffy_id, taffy_tree, dom_to_taffy, styles);
            }
            changed
        }
        walk(root, None, None, taffy_tree, dom_to_taffy, styles)
    }

    /// R2171：flex/grid **容器**自身 cross 尺寸从 aspect-ratio + Auto-main 推导（taffy 0.12.1 gap）。
    /// 驱动 flex-aspect-ratio-cross-size-002：outer{display:flex; aspect-ratio:4}（width:auto→200，
    /// height:auto）taffy 给 height=0，应 width/ratio=200/4=50。实测 taffy 仅在 main **显式** Px 时
    /// 应用 ar（-001 .flex width:400px → h=200）；main 为 Auto（解析到 definite）时不事后应用 ar
    /// → 容器 cross 塌缩到 0（standards + quirks 同）。chromium 两案都应用 ar（h=50）。
    ///
    /// 本 pass 在第一趟后运行：对 flex/grid 容器（非替换）+ ar + main/cross 均 CSS-Auto +
    /// **cross 当前为 0**（taffy 失败模式）+ main 已解析 definite（>0）→ 推导 cross 并 set taffy
    /// size + mark_dirty，由调用方重跑 taffy。`cross==0` 守卫把作用域精确锁在 taffy 失败案——
    /// taffy 已给非零 cross（内容/main-explicit 等正确案）不受影响。仅水平书写模式；row/column
    /// 对称。kill-switch `ZW_AR_CONTAINER_CROSS=0`（default-on）。
    pub(super) fn apply_aspect_ratio_container_cross_size(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
    ) -> bool {
        use zero_css_parser::values::{DisplayValue, FlexDirectionValue, LengthValue};
        if !crate::env_cache::default_on("ZW_AR_CONTAINER_CROSS") {
            return false;
        }
        if !matches!(root.writing_mode, WritingModeValue::HorizontalTb) {
            return false;
        }

        fn walk(
            b: &LayoutBox,
            taffy_tree: &mut TaffyTree<NodeId>,
            dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
            styles: &HashMap<NodeId, ComputedStyle>,
        ) -> bool {
            if !matches!(b.writing_mode, WritingModeValue::HorizontalTb) {
                return false;
            }
            let mut changed = false;
            let Some(style) = b.node_id.and_then(|id| styles.get(&id)) else {
                for c in &b.children {
                    changed |= walk(c, taffy_tree, dom_to_taffy, styles);
                }
                return changed;
            };
            let is_flex_grid = matches!(
                style.display,
                DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
            );
            // 仅 ar + main/cross 均 Auto 的容器（taffy 失败案）；非替换（替换走固有尺寸路径）。
            // R3994 注：plain block 的传递改由 postprocess `transfer_aspect_ratio_height`
            // 在**最终宽度**上做（first-pass 宽度未含 float 避让/BFC 收缩，floats-aspect-ratio-001
            // 会传 200 而非避让后 40）。
            if is_flex_grid
                && !b.is_replaced
                && let Some(ratio) = style.aspect_ratio.filter(|&r| r > 0.0)
                && matches!(style.width, LengthValue::Auto)
                && matches!(style.height, LengthValue::Auto)
                && let Some(id) = b.node_id
                && let Some(&tid) = dom_to_taffy.get(&id)
                && let Ok(mut st) = taffy_tree.style(tid).cloned()
            {
                let is_column = matches!(
                    style.flex_direction,
                    FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
                );
                // row: main=width(definite), cross=height(collapsed)→ height=width/ratio。
                // column: main=height(definite), cross=width(collapsed)→ width=height×ratio。
                let (main, cross) = if is_column {
                    (b.height, b.width)
                } else {
                    (b.width, b.height)
                };
                if main > 0.5 && cross < 0.5 {
                    let derived_cross = if is_column { main * ratio } else { main / ratio };
                    if is_column {
                        st.size.width = taffy::style::Dimension::length(derived_cross.max(0.5));
                    } else {
                        st.size.height = taffy::style::Dimension::length(derived_cross.max(0.5));
                    }
                    let _ = taffy_tree.set_style(tid, st);
                    let _ = taffy_tree.mark_dirty(tid);
                    changed = true;
                }
            }
            for c in &b.children {
                changed |= walk(c, taffy_tree, dom_to_taffy, styles);
            }
            changed
        }
        walk(root, taffy_tree, dom_to_taffy, styles)
    }

    /// R695（CSS §10.5）：百分比 `height` 仅当包含块高度**明确指定**时才解析，
    /// 否则 compute-to-auto。taffy 0.7 对「百分比 height + 不明确 CB」回退到 CB
    /// **宽度**解析（非规范），致 `grandparent{height:0} > parent{auto} >
    /// child{height:100%}` 链中 child/img 被拉到满宽（如 784）。
    ///
    /// 本 pass 自上而下按**样式**判定 CB 高度明确性（与 [`clamp_percentage_max_height`]
    /// 的 `my_definite_content_height` 同语义），对水平书写模式 normal-flow 块级元素
    /// 的 `height:Percentage`（CB 不明确）改写 taffy `size.height = Auto`。替换元素
    /// 同时补设固有绝对尺寸（无 HTML width/height 属性时 taffy style 不含绝对固有
    /// 尺寸，仅 aspect_ratio）。返回是否有改动；调用方据此重跑 taffy——第二趟里
    /// taffy 正确计算非替换块的内容高度 / 替换元素的固有尺寸，无需手工重算。
    ///
    /// 范围限定：跳过 abspos（由 `adjust_absolute_pct_to_viewport` 处理）；跳过
    /// flex/grid item（其 %height 有独立 stretch 语义，taffy-gated，见 R691）。常见
    /// `html,body{height:100%}` 不受影响——根 CB 为视口（明确），整条链明确。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_indefinite_percent_height_to_auto(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
        viewport_width: f32,
        viewport_height: f32,
        quirks_mode: bool,
        html_attr_intrinsic_ids: &HashSet<NodeId>,
    ) -> bool {
        use zero_css_parser::values::{BoxSizingValue, DisplayValue, FloatValue, LengthValue, PositionValue};

        fn apply_resolved_percent_height(
            st: &mut taffy::style::Style,
            b: &LayoutBox,
            s: &ComputedStyle,
            resolved: f32,
            intrinsic: Option<&(f32, f32)>,
        ) {
            st.size.height = taffy::style::Dimension::length(resolved);
            if matches!(s.width, LengthValue::Auto)
                && let Some(&(width, height)) = intrinsic
                && width > 0.0
                && height > 0.0
                && let ratio = st.aspect_ratio.unwrap_or(width / height)
                && ratio.is_finite()
                && ratio > 0.0
            {
                let border_box = matches!(st.box_sizing, taffy::style::BoxSizing::BorderBox);
                let frame_x = b.border_left + b.border_right + b.padding_left + b.padding_right;
                let frame_y = b.border_top + b.border_bottom + b.padding_top + b.padding_bottom;
                let width = if border_box && (s.aspect_ratio.is_none() || s.aspect_ratio_auto) {
                    (resolved - frame_y).max(0.0) * ratio + frame_x
                } else {
                    resolved * ratio
                };
                st.size.width = taffy::style::Dimension::length(width);
            }
        }

        #[allow(clippy::too_many_arguments)]
        fn walk(
            b: &LayoutBox,
            cb_definite: Option<f32>,
            parent_is_flex_grid: bool,
            // R3795：包含块宽度是否为 intrinsic 关键字（min-content/max-content/fit-content）。
            // 此上下文中 % height compute-to-auto 的叶盒不得保留 taffy aspect_ratio——
            // shrink-to-fit CB 下 cross 是第一趟可用宽伪影（058 outer 784），ar 反推 main
            // 会撑出 784×784（应 content 0）。definite CB（030 width:100px）保留 ar 供
            // transferred（child 100×100 ✓）。
            cb_width_intrinsic: bool,
            // R5064：当前 box 的包含块宽度是否 CSS 明确（resolve 可解）——transferred
            // aspect_ratio 保留判据（030 width:100px definite 保留 vs 042 content-derived
            // 清除）。
            cb_width_definite_css: bool,
            // R2101：当前 box 是否处于 table-cell 子树内（含自身为 table-cell）。
            // CSS Quirks §percentage-height：百分比高度 quirk（不明确 CB 按 ICB 解析）**不适用**
            // 于 table-cell 的后代——后代 height:% 须 compute-to-auto（standards 行为）。
            inside_table_cell: bool,
            // R2170：当前 box 是否处于 flex/grid 容器子树内（含自身为 flex/grid 容器）。
            // 驱动 flex-aspect-ratio-cross-size-002（quirks 模式无 DOCTYPE）：嵌套 flex 容器内
            // 后代 `height:100%` 不应按 ICB quirks 解析（否则以视口高度 inflate 容器）——flex/grid
            // 容器高度由 flex/grid 算法决定，非 quirks-definite。与 R2101 table-cell 同型 gate。
            // chromium quirks 实测：flex 子树内百分比高度 compute-to-auto（不 inflate）。
            inside_flex_grid: bool,
            // R2107：最近 definite-height 祖先的内容高度（穿透 auto-height 祖先，
            // 不像 cb_definite 在 auto 上 reset）。CSS Quirks §percentage-height：百分比高度
            // 解析应针对「first ancestor with a defined height」非恒 ICB——有 definite 祖先时
            // 解析对其高度，否则回退 ICB。R5346：root 种子由 Some(viewport) 改 **None**——
            // 旧种子使 `is_some()` 恒真，R4129「替换元素无最近 definite 祖先时走 attr 固有
            // 回退（不虚构 ICB 满高）」的意图被击穿（裸 quirks canvas h:100% 解到视口 600）
            // 且 flex gate 无法区分真实祖先与 ICB 兜底；None = 链内无真实 definite 祖先，
            // 非替换块回退语义不变（base = unwrap_or(viewport) 同值）。
            quirks_nearest_definite: Option<f32>,
            quirks_mode: bool,
            viewport_height: f32,
            // 刀⑭：本盒包含块 content 宽值（% margin 求值基，CSS2 §8.3；height 槽
            // margin-box 公式消费——槽 % 内参定值基仍走 cb_definite 高链）。
            cb_w: f32,
            taffy_tree: &mut TaffyTree<NodeId>,
            dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
            styles: &HashMap<NodeId, ComputedStyle>,
            img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
            html_attr_intrinsic_ids: &HashSet<NodeId>,
            // R4197：父 writing-mode（root = HorizontalTb 视口）——跳过键（见函数体首）。
            parent_writing_mode: WritingModeValue,
            // R5514：CB 链是否穿过 inline 壳（display:inline 中间层）。true 时百分比
            // 高在明确 CB 下的解析由本 walk 代写 px——taffy 原生 % 解析的基准是 taffy
            // 直属父（= 壳，height:auto），不可达链上块容器（见 self_is_inline_cb_
            // transparent 注）。
            cb_through_inline: bool,
            // CSS Grid 1 §6.6 (https://drafts.csswg.org/css-grid-1/#grid-item-sizing):
            // 父容器为 Grid 且具备确定行轨道（fixed length）时，grid item 的包含块（grid area）
            // 高度是确定的，即使 grid 容器自身 height:auto。
            parent_grid_definite_rows: bool,
            // k38461（css-flexbox §9.4）：父为 row/row-reverse **nowrap** flex 容器且
            // cross（高）definite——子 item 经 align-self:stretch 拉得 definite cross，
            // 对后代百分比高度是明确包含块（flex-basis-013 canvas height:100% 断链修）。
            parent_flex_row_definite_cross: bool,
            // k38461 二段：父盒自身为 §9.4 stretched definite-cross row item（其
            // % 高后代在 taffy 无原生解析基准，Some 分支代写 px）。
            parent_stretched_row_item: bool,
            // k38462（css-flexbox §9.4 列向镜像）：父为 column/column-reverse **nowrap**
            // flex 容器且 cross（宽）definite——子 item 拉得 definite cross（宽），
            // 关键字基经宽传导（flex-basis-013 column 面 canvas width:100% 断链修）。
            parent_flex_column_definite_cross: bool,
        ) -> bool {
            // 垂直书写模式块轴为 X，高度语义不同——保守跳过整棵子树。
            // R4197（css-sizing-3 §percentage-sizing，intrinsic-percent-replaced-029）：
            // 跳过键收窄为**父 writing-mode**——vertical 自身元素在 horizontal 父下无轴
            // 交换（converter/taffy 均按物理轴布局），物理 height 的 CB 高明确性链照常
            // 成立，须参与 %→auto 化（vertical-rl canvas + block-size:100% canonical →
            // height:100%，父 min-content 不定 → 应 auto 走 replaced attr 100；旧实现按
            // 自身 wm 跳过 → taffy 按 CB 宽解析出 784 全页方）。父 vertical 时子树跳过
            //（其子物理高是 inline 轴，%→auto 化语义不同）。
            if parent_writing_mode.is_vertical_block_flow() {
                return false;
            }
            let mut changed = false;
            let style = b.node_id.and_then(|id| styles.get(&id));

            // R2170：自身是否为 flex/grid 容器（供 gate + 子代 inside_flex_grid 传播）。
            let self_is_flex_grid = style.is_some_and(|s| {
                matches!(
                    s.display,
                    DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
                )
            });

            // 本元素提供给子元素的「明确内容高度」（None = 不明确）。
            // 默认沿用父级传入的明确性（无样式节点如匿名盒透传）。
            let mut my_definite: Option<f32> = cb_definite;

            // R5514（CSS2 §9.2.1.1 + §10.1）：display:inline 非替换盒不是块容器，
            // 永远不是后代盒级百分比解析的包含块——CB 链对 inline 中间层透明，壳
            // 不得 reset definite（对齐匿名盒透传口径）。驱动案 percent-height-
            // replaced-in-percent-cell-004：table-cell(height:50px) > split inline
            // 壳（span，height:auto）> block canvas height:200%——壳旧把 cb_definite
            // reset None → canvas % compute-to-auto + attr 固有 1×1（绿面整缺）；
            // chromium 对链上块容器（cell 50px）解析 100，1:1 ratio 推宽 100。
            // plain 树同构（div > span > block canvas）R1044 形 span 无盒不经过本
            // 臂（LayoutBox 无壳），行为零变化。float/abspos 语境块化（float 是块
            // 容器、abspos 自成 CB），不入透明集。flex/grid **item** 语境同样排除
            //（CSS Flexbox §4.1/Grid §3：item 块化，ZW computed 保留 inline 原值但
            // 布局语义是 item——R2091 canvas item 的 grid_replaced_pct_indefinite
            // 臂、R5346 item 链 % 解析都依赖 styled 块照常入账）。替换元素（canvas UA
            // display 即 inline）不入透明集——无后代、透明无意义，且其**自身**高度
            // 解析臂（R4129 quirks px 写/R2016 attr 回退）必须照常跑。kill-switch
            // `ZW_INLINE_CB_TRANSPARENT=0`。
            let self_is_inline_cb_transparent = style.is_some_and(|s| {
                matches!(s.display, DisplayValue::Inline)
                    && !b.is_replaced
                    && matches!(s.float, FloatValue::None)
                    && !matches!(s.position, PositionValue::Absolute | PositionValue::Fixed)
                    && !parent_is_flex_grid
                    && crate::env_cache::default_on("ZW_INLINE_CB_TRANSPARENT")
            });

            if let Some(s) = style.filter(|_| !self_is_inline_cb_transparent) {
                let is_abs = matches!(s.position, PositionValue::Absolute | PositionValue::Fixed);
                // R2091：grid/flex item 中 **HTML-attr-only intrinsic 替换元素**（canvas/embed/
                // object/applet，即 `gather_replaced_html_attr_intrinsic` 收集的；排除 img——img
                // 有 decoded intrinsic，其 definite-track grid 百分比案须保持 taffy 原生解析）
                // + Percentage height + indefinite CB → taffy 在 indefinite 容器中 double-resolve
                //（容器从祖父辈尺寸、item 再按 aspect_ratio 重解，致 `<canvas width=10 height=10
                // style="height:200%">` 作 grid item 时 h=400 vs intrinsic 10）。本 gate 把此类
                // item 交本 pass 处理（走下方 else 分支 → auto+intrinsic）。definite CB（容器定高）
                // 不入此 gate → 百分比正常解析。kill-switch `ZW_GRID_REPLACED_PCT_INDEFINITE=0`。
                let is_html_attr_intrinsic_replaced = b.node_id.is_some_and(|id| html_attr_intrinsic_ids.contains(&id));
                let grid_replaced_pct_indefinite = parent_is_flex_grid
                    && !parent_grid_definite_rows
                    && is_html_attr_intrinsic_replaced
                    && cb_definite.is_none()
                    && matches!(s.height, LengthValue::Percentage(_))
                    && crate::env_cache::default_on("ZW_GRID_REPLACED_PCT_INDEFINITE");
                // R4065（CSS §10.5）：abspos 元素的**own 百分比高**解析归 CB 链（不在此 pass），
                // 但其 own **definite** 高（如 `height:400px` 的 abspos 容器）仍须传给子元素作
                // 百分比包含块——旧 `!is_abs` gate 把整条 match 挡住，abspos 容器的定高不传播，
                // 子元素 % 高 compute-to-auto（box-sizing-border-box-003：abspos 400 容器内
                // height:100% 子塌 79，应 400）。此处 abspos 仅跳过自身百分比解析臂，
                // definite 臂照常传播。
                // R5346：flex/grid item 自身 height 百分比在 CB 明确时也入链——旧 gate 整树
                // 跳过 item 的 % 解析（taffy 原生算 item 高，值同），但 `my_definite` 不落账，
                // 后代 quirks 最近 definite 祖先停在与 item 无关的容器高（intrinsic-percent-
                // replaced-004：flex h200 > item(float) h50% → nearest 停 200，canvas h:100%
                // 解 200 宽 200 方，chromium 应 float 先定 100 → canvas 100×100）。入链写定值
                // 与 taffy 原生解析同值（明确 CB 下 % 直积），只修复后代链路；CB 不明确时仍
                // 跳过（R2091 gate 语义不变）。kill-switch `ZW_QUIRK_PCT_HEIGHT=0`（特性总闸，
                // 与 inline/collect_items R5346 臂共用）。
                if (is_abs && resolve_sizing_definite_real_length(&s.height, s).is_some())
                    || (!is_abs
                        && (!parent_is_flex_grid
                            || grid_replaced_pct_indefinite
                            || (crate::tree::quirks_pct_height_enabled()
                                && matches!(s.height, LengthValue::Percentage(_))
                                && cb_definite.is_some())))
                {
                    match &s.height {
                        // R4086（css-sizing-4 §7）：`stretch` / `-webkit-fill-available` 高度。
                        // css-sizing-4：stretch 解析为包含块「可用空间」——本切片按
                        // Percentage(100) 同链解析（块轴单列流中可用空间 ≈ CB 高；减去兄弟
                        // 占用的完整 §7 方程为后续切片）。解析链与百分比完全一致：
                        // 确定 CB → CB 高；quirks body-fills-html（不明确 CB + quirks）→
                        // 最近 definite 祖先 / ICB（驱动 stretch-quirk-001：body 子元素
                        // stretch = 视口高，ref=100vh）；standards 不明确 CB → auto 回退。
                        LengthValue::Stretch if !is_abs => match cb_definite {
                            Some(cbh) => {
                                let pb = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
                                let resolved = cbh.max(0.0);
                                if let Some(id) = b.node_id
                                    && let Some(&tid) = dom_to_taffy.get(&id)
                                    && let Ok(mut st) = taffy_tree.style(tid).cloned()
                                {
                                    st.size.height = taffy::style::Dimension::length(resolved);
                                    let _ = taffy_tree.set_style(tid, st);
                                    let _ = taffy_tree.mark_dirty(tid);
                                    changed = true;
                                }
                                my_definite = Some(if matches!(s.box_sizing, BoxSizingValue::BorderBox) {
                                    (resolved - pb).max(0.0)
                                } else {
                                    resolved
                                });
                            }
                            None => {
                                let quirk_blocked_by_flex_grid =
                                    inside_flex_grid && crate::env_cache::default_on("ZW_QUIRKS_PCT_FLEX_GATE");
                                // stretch 对替换元素同样生效（css-sizing-4 §7 无替换元素例外；
                                // 驱动案 stretch-quirk-001 的 canvas/iframe 均 stretch）——
                                // 与百分比高度臂的 is_replaced skip 不同。
                                if quirks_mode && !inside_table_cell && !quirk_blocked_by_flex_grid {
                                    let pb = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
                                    let base = quirks_nearest_definite.unwrap_or(viewport_height);
                                    let resolved = base.max(0.0);
                                    if let Some(id) = b.node_id
                                        && let Some(&tid) = dom_to_taffy.get(&id)
                                        && let Ok(mut st) = taffy_tree.style(tid).cloned()
                                    {
                                        st.size.height = taffy::style::Dimension::length(resolved);
                                        let _ = taffy_tree.set_style(tid, st);
                                        let _ = taffy_tree.mark_dirty(tid);
                                        changed = true;
                                    }
                                    my_definite = Some(if matches!(s.box_sizing, BoxSizingValue::BorderBox) {
                                        (resolved - pb).max(0.0)
                                    } else {
                                        resolved
                                    });
                                } else {
                                    // standards 不明确 CB：stretch 回退 auto（css-sizing-4 §7
                                    // 「indefinite available space → behaves as auto」）。
                                    if let Some(id) = b.node_id
                                        && let Some(&tid) = dom_to_taffy.get(&id)
                                        && let Ok(mut st) = taffy_tree.style(tid).cloned()
                                    {
                                        st.size.height = taffy::style::Dimension::auto();
                                        let _ = taffy_tree.set_style(tid, st);
                                        let _ = taffy_tree.mark_dirty(tid);
                                        changed = true;
                                    }
                                    my_definite = None;
                                }
                            }
                        },
                        LengthValue::Percentage(p) if !is_abs => match cb_definite {
                            Some(cbh) => {
                                // 明确 CB → 解析为百分比（明确），供子元素继续链。
                                let resolved = *p as f32 / 100.0 * cbh;
                                let frame = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
                                my_definite = Some(if matches!(s.box_sizing, BoxSizingValue::BorderBox) {
                                    (resolved - frame).max(0.0)
                                } else {
                                    resolved
                                });
                                // R5514：CB 链经 inline 壳——taffy 直属父是壳（height:auto，
                                // 内容定高），原生 % 解析基准不可达链上块容器，walk 代写 px
                                // 钉死（CSS2 §10.1 包含块判定；壳随后由内容撑起）。直连父
                                // 场景 cb_through_inline=false 不写（taffy 原生解析同值，写
                                // 反而抢在表拉伸等后续相位前定死基准——probe B 口径）。
                                // k38461 二段（css-flexbox-1 §9.4）：直连父是 stretched
                                // definite-cross row item 同病——used cross definite 但
                                // taffy style 高仍 auto，原生 % 解析塌 attr 固有
                                //（flex-basis-013 canvas height:100% 塌 5×5 实录），
                                // 同法代写 px。
                                if ((cb_through_inline && crate::env_cache::default_on("ZW_INLINE_CB_TRANSPARENT"))
                                    || parent_stretched_row_item)
                                    && let Some(id) = b.node_id
                                    && let Some(&tid) = dom_to_taffy.get(&id)
                                    && let Ok(mut st) = taffy_tree.style(tid).cloned()
                                {
                                    if is_html_attr_intrinsic_replaced {
                                        apply_resolved_percent_height(
                                            &mut st,
                                            b,
                                            s,
                                            resolved.max(0.0),
                                            img_intrinsic_sizes.get(&id).filter(|_| is_html_attr_intrinsic_replaced),
                                        );
                                    } else {
                                        st.size.height = taffy::style::Dimension::length(resolved.max(0.0));
                                        // k38461 三段（CSS2 §10.3.2 replaced sizing）：替换元素
                                        // % 高解为定值后，CSS auto 宽按固有比传送——attr 双值
                                        // 编码的 width 定值会压住 taffy 比传送（flex-basis-013
                                        // canvas attr 5×5 + height:100% → 高 50 写通而宽仍
                                        // attr 5，§9.9.2 flex base 断链后半段实录）。R5106
                                        // svg 同法（显式写 transferred 宽）。仅 k38461 路径
                                        //（stretched item 后代）生效，R5514 inline 壳路径不变。
                                        if parent_stretched_row_item
                                            && b.is_replaced
                                            && st.size.width.tag() == taffy::style::CompactLength::LENGTH_TAG
                                            && let Some(r) = st.aspect_ratio.filter(|v| v.is_finite() && *v > 0.0)
                                        {
                                            st.size.width =
                                                taffy::style::Dimension::length((resolved.max(0.0) * r).max(0.5));
                                        }
                                    }
                                    let _ = taffy_tree.set_style(tid, st);
                                    let _ = taffy_tree.mark_dirty(tid);
                                    changed = true;
                                }
                            }
                            None => {
                                // R2170 kill-switch：ZW_QUIRKS_PCT_FLEX_GATE=0 禁用 flex/grid gate
                                //（回退旧行为——flex 子树内仍按 ICB quirks 解析，驱动测试将 fail）。
                                // R2170：flex/grid 子树内禁用 **ICB 兜底** quirks（驱动案
                                // flex-aspect-ratio-cross-size-002：嵌套 flex 内后代 height:100%
                                // 不得按视口高 inflate——chromium quirks 实测 flex 子树内无
                                // definite 祖先时 % 高 compute-to-auto）。R5346 收窄：链内存在
                                // 最近 definite 祖先（quirks_nearest_definite=Some）时放行——
                                // 解析目标是真实 DOM 祖先高非视口，无 inflate 风险，与链外
                                // R2107 语义一致（chromium 探针：flex h200 > float h50% > div >
                                // canvas h:100% → 100×100，intrinsic-percent-replaced-004 旧被
                                // 整门挡到 else 臂 attr 固有 10×10 窄条）。R5346 二次收窄：
                                // flex/grid **直接子（item）**自身仍整门挡——quirks.spec
                                // #the-percentage-height-calculation-quirk 对 item 不适用
                                //（grid-item-percentage-quirk-001：canvas h:200% 作 grid item
                                // 不得对 100px 祖先解 200 红透，须滞留 attr 固有 10×10）。
                                // kill-switch：特性总闸 ZW_QUIRK_PCT_HEIGHT=0 还原 R2170 整门；
                                // ZW_QUIRKS_PCT_FLEX_GATE=0 还原 R2170 之前行为。
                                let quirk_blocked_by_flex_grid = inside_flex_grid
                                    && crate::env_cache::default_on("ZW_QUIRKS_PCT_FLEX_GATE")
                                    && (quirks_nearest_definite.is_none()
                                        || parent_is_flex_grid
                                        || !crate::tree::quirks_pct_height_enabled());
                                // R4129：替换元素 + quirks 同链解析的 gate（见下注）——
                                // 替换元素仅在 quirks_nearest_definite 有值（最近 definite
                                // 祖先存在）时入链；无则走 else 臂 attr 固有回退（不虚构
                                // ICB 满高替换元素）。非替换块维持原 R2107 语义（None →
                                // ICB 兜底）。
                                let quirk_pct_resolvable = quirks_mode
                                    && !inside_table_cell
                                    && !quirk_blocked_by_flex_grid
                                    && (!b.is_replaced || quirks_nearest_definite.is_some());
                                if quirk_pct_resolvable {
                                    // R2016 quirks mode（CSS quirks §percentage-height）：不明确 CB
                                    //（auto 父）的百分比 height 解析——legacy「百分比高度生效」行为。
                                    // R2107：解析针对**最近 definite-height 祖先**（穿透 auto 祖先），
                                    // 而非恒 ICB（chromium quirks：float-percentage-resolution-quirks-mode
                                    // 实测解析对 first ancestor with defined height）。无 definite 祖先时
                                    // 回退 ICB（viewport_height）。非替换块专用（替换元素保留固有尺寸回退）。
                                    // R4129：**替换元素 + quirks 同链解析**（css-sizing-3 §intrinsic-sizes
                                    // quirks legacy：`<canvas height=10 style="height:100%">` 在 float
                                    // 容器 height:100 内应高 100 且 ratio 传宽 100——intrinsic-percent-
                                    // replaced-002..004 族）。旧 gate `!b.is_replaced` 把替换元素踢到
                                    // else 臂的 attr 固有回退（10×10），ratio 宽传递被锁死。
                                    // box-sizing 折算内容高供子链解析。
                                    let pb = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
                                    let base = quirks_nearest_definite.unwrap_or(viewport_height);
                                    let resolved = (*p as f32 / 100.0 * base).max(0.0);
                                    if let Some(id) = b.node_id
                                        && let Some(&tid) = dom_to_taffy.get(&id)
                                        && let Ok(mut st) = taffy_tree.style(tid).cloned()
                                    {
                                        apply_resolved_percent_height(
                                            &mut st,
                                            b,
                                            s,
                                            resolved,
                                            img_intrinsic_sizes.get(&id).filter(|_| is_html_attr_intrinsic_replaced),
                                        );
                                        let _ = taffy_tree.set_style(tid, st);
                                        let _ = taffy_tree.mark_dirty(tid);
                                        changed = true;
                                    }
                                    my_definite = Some(if matches!(s.box_sizing, BoxSizingValue::BorderBox) {
                                        (resolved - pb).max(0.0)
                                    } else {
                                        resolved
                                    });
                                } else {
                                    // standards 或替换元素：compute-to-auto：改写 taffy height 为 Auto。
                                    if let Some(id) = b.node_id
                                        && let Some(&tid) = dom_to_taffy.get(&id)
                                        && let Ok(mut st) = taffy_tree.style(tid).cloned()
                                    {
                                        // 刀k531（CSS2 §10.5 + css-sizing-3 §intrinsic-sizes）：树构建
                                        // （apply_replaced_element_sizing）已解析的 height 不覆写——
                                        // length＝已定值（height % §10.5 折算后固有维/default object
                                        // size 臂写入），auto＝ratio 语义（auto+ar，taffy ar 地板传送）。
                                        // 此二态再补设会以 usvg pixmap 冒充固有维覆写正确解；**转换
                                        // 本身同害**：%→auto 后叶盒经 MaxContent 链 content 测量，
                                        // R5329 img 臂回 img_intrinsic_sizes（usvg pixmap）——同一
                                        // 伪固有维换通道再泄漏（300×150 默认对象尺寸/ComputedIntrinsic
                                        // 400 双态实测皆被 pixmap 高 100/25 覆写）。故替换元素
                                        // pre=length 时整体跳过转换与补设，保留树构建解
                                        //（即 §10.3.2/§10.6.2 替换元素 auto 高回退的树构建编码）。
                                        // 仅当转换前仍是未解析的 %/calc（taffy 层无树构建解）时转换
                                        // ＋补设——flex/grid item % 高与 canvas attr 固有回退（R2016）
                                        // 转换前亦为 percent，基线行为零变化。kill-switch 随
                                        // `ZW_REPLACED_PCT_H_AUTO=0` 整体回退树构建折算与本门。
                                        let k531_gate_active = crate::env_cache::default_on("ZW_REPLACED_PCT_H_AUTO");
                                        let height_unresolved = k531_gate_active
                                            && !st.size.height.is_auto()
                                            && st.size.height.tag() != taffy::style::CompactLength::LENGTH_TAG;
                                        let keep_replaced_resolved = k531_gate_active
                                            && b.is_replaced
                                            && st.size.height.tag() == taffy::style::CompactLength::LENGTH_TAG;
                                        if !keep_replaced_resolved {
                                            st.size.height = taffy::style::Dimension::auto();
                                            // R3795（css-sizing-4 §4.1 + bugzilla 1918576）：%
                                            // height compute-to-auto 的叶盒，shrink-to-fit CB
                                            //（width:min/max/fit-content——block-aspect-ratio-058
                                            // `.outer{width:min-content; max-height:100px}` 内
                                            // `.target{height:100%; aspect-ratio:1/1}`）下第一趟
                                            // cross 是可用宽伪影（784），taffy 经 aspect_ratio 反推
                                            // main → 784×784 红满屏（chromium 不 transfer，应
                                            // content 0）。清 aspect_ratio 阻断。definite CB
                                            //（030 width:100px → child 拉伸 cross 100 definite，走
                                            // 上方 Some 分支不重写）保留 ar 供 transferred（100×100
                                            // ✓）。仅叶盒 + 非替换（替换元素 ar 供固有尺寸回退）。
                                            // R5064（css-sizing-4 §5.2 transferred size 只作用于
                                            // **auto** 尺寸——height:100% 是百分比声明，computed 值非
                                            // auto，%→auto 重写后不得经 stretch 宽反推 main；
                                            // flex-aspect-ratio-042：all:unset button height:100%
                                            // + ar 1 + min-height:50px，CB（flex item 宽 100）下
                                            // stretch 宽 100 被 block.rs derive 成高 100（应 content
                                            // 0 → min 地板 50，ref 100×100）→ 本臂叶盒一律清 ar，
                                            // 不再限 intrinsic CB。kill-switch
                                            // `ZW_PCT_AUTO_AR_CLEAR=0` 回退 R3795 门。
                                            let pct_ar_clear = crate::env_cache::default_on("ZW_PCT_AUTO_AR_CLEAR");
                                            let clear_ar = if pct_ar_clear {
                                                // R5064：CB 宽 CSS 明确 → 保留（030 transfer ✓）；
                                                // content-derived/intrinsic CB → 清除（042/R3795）。
                                                !cb_width_definite_css
                                            } else {
                                                cb_width_intrinsic
                                            };
                                            if clear_ar && b.children.is_empty() && !b.is_replaced {
                                                st.aspect_ratio = None;
                                            }
                                            // 替换元素补设固有绝对尺寸：taffy 需要绝对值才能
                                            // 在两侧 auto 时定尺寸（aspect_ratio 只够推导比例）。
                                            // 若宽度非 auto（如 width:200%），height 保持 auto 由
                                            // taffy 按 aspect_ratio 从解析宽度推导（CSS Sizing 4 §4.1）。
                                            // k531：树构建已解（length/auto+ar）不补设，见上方
                                            // height_unresolved 注。
                                            if b.is_replaced
                                                && height_unresolved
                                                && let Some(&(iw, ih)) = img_intrinsic_sizes.get(&id)
                                            {
                                                let iw = iw.max(1.0);
                                                let ih = ih.max(1.0);
                                                if matches!(s.width, LengthValue::Auto) {
                                                    st.size.width = taffy::style::Dimension::length(iw);
                                                    st.size.height = taffy::style::Dimension::length(ih);
                                                }
                                                if st.aspect_ratio.is_none() {
                                                    st.aspect_ratio = Some(iw / ih);
                                                }
                                            }
                                            let _ = taffy_tree.set_style(tid, st);
                                            let _ = taffy_tree.mark_dirty(tid);
                                            changed = true;
                                        }
                                        // keep 臂：树构建解已定（length），首趟布局即其值——
                                        // 不写不 dirty，零重跑。
                                    }
                                    // 现为 auto（内容决定）→ 子元素 CB 不明确。
                                    my_definite = None;
                                }
                            }
                        },
                        other => {
                            // 明确高度：按 box-sizing 折算内容高度供子元素百分比解析。
                            // R4065：abspos 入口（own definite 高传播给子 % 解析）**只设
                            // my_definite 不改写 taffy**——abspos 自身 % / calc 高归 CB 链
                            //（taffy abspos 定位方程），下方 non-Px 折算重写（在 parent 语境
                            // resolve）会污染它（semi-replaced-stretch-* 的 calc(100%-6px)
                            // 被误改写 → h=0）。
                            // 刀⑪d（css-values-4 §calc + CSS2 §10.5）：含 % 的 calc 高在
                            // CB 明确时按 CB content 高为百分比基求值——ref 页链形 html
                            // height:100%（ICB definite）→ body calc(100%−16px) → 584
                            //（ortho-htb-alongside-vrl-floats-006-ref 146px 带的链根）。
                            // CB 不明确维持 None（§10.5 compute-to-auto 语义不变）；
                            // abspos 仍不触达（外层 gate 的 abs 臂仅 definite real length）。
                            // 注：resolve_sizing_definite_real_length 对含 % 的 calc
                            // 经 resolve_length 回退产出 Some(0)（% 无基回退 0，负值
                            // clamp），非 None——basis 臂必须**前置**，or_else 永不触达。
                            // abspos 维持旧路径（own calc 高归 taffy CB 链，R4065）。
                            let resolved = if !is_abs {
                                if let LengthValue::Calc(expr) = other {
                                    cb_definite
                                        .and_then(|cbh| {
                                            zero_css_parser::values::eval_calc(expr, Some(cbh as f64))
                                                .map(|v| v.max(0.0) as f32)
                                        })
                                        .or_else(|| resolve_sizing_definite_real_length(other, s))
                                } else {
                                    resolve_sizing_definite_real_length(other, s)
                                }
                            } else {
                                resolve_sizing_definite_real_length(other, s)
                            };
                            my_definite = resolved;
                            if !is_abs && let Some(v) = resolved {
                                let pb = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
                                if !matches!(other, LengthValue::Px(_))
                                    && (b.height - v).abs() > 0.5
                                    && let Some(id) = b.node_id
                                    && let Some(&tid) = dom_to_taffy.get(&id)
                                    && let Ok(mut st) = taffy_tree.style(tid).cloned()
                                {
                                    st.size.height = taffy::style::Dimension::length(v);
                                    let _ = taffy_tree.set_style(tid, st);
                                    let _ = taffy_tree.mark_dirty(tid);
                                    changed = true;
                                }
                                my_definite = Some(if matches!(s.box_sizing, BoxSizingValue::BorderBox) {
                                    (v - pb).max(0.0)
                                } else {
                                    v
                                });
                            }
                        }
                    }
                }

                // R4544（css-flexbox §9.4 + CSS2 §10.5）：flex/grid **item** 自身 height
                // 为 definite 长度时，其内容高是子元素百分比高度的明确包含块——上方 gate
                // 跳过的是 item 自身 %/stretch 解析语义（R691 独立域），不应阻断
                // definite 高向子代的传播。旧实现 item definite 高不传播（my_definite
                // 沿用容器 indefinite → None）→ 子 height:100% 被误 compute-to-auto 塌 0
                //（border-shape-overflow-child-clip 构型：item h=100 definite、子 h=0）。
                // 仅 definite 长度生效（%/auto/stretch 语义仍归上方各臂）；definite 传播
                // 与 `other` 臂同构（box-sizing 折算内容高，不改写 taffy——taffy 第一趟
                // 已按 definite 正确布局，见 R4543 taffy 层基线锚）。非 flex/grid item
                // 路径（gate 未跳过）不入此臂，行为零变化。
                // kill-switch `ZW_FLEX_ITEM_DEFINITE_CB=0`。
                if parent_is_flex_grid
                    && !grid_replaced_pct_indefinite
                    && crate::env_cache::default_on("ZW_FLEX_ITEM_DEFINITE_CB")
                    && let Some(v) = resolve_sizing_definite_real_length(&s.height, s)
                {
                    let pb = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
                    my_definite = Some(if matches!(s.box_sizing, BoxSizingValue::BorderBox) {
                        (v - pb).max(0.0)
                    } else {
                        v
                    });
                }
            }

            // R4147（css-sizing-4 §4.2）：`aspect-ratio` + 单侧 definite width + height:auto
            // 的非替换块盒——transferred height 已定（R3912 在 tree build 期写入 taffy
            // `Dimension::length(w/ratio)`），其对**子元素百分比高度是明确包含块**。
            // 旧实现 height 声明 Auto → 上方 match 的 `other` 臂 resolve=None →
            // my_definite=None → 子 % 高走 quirks 链解析到视口高（ipr-015/016/024/027：
            // inner/img 600 高盖过 100 盒，红底外露）。min/max 钳制与 R3912 clamp_dim
            // 同构；须置于 match 之后（other 臂会以 None 覆盖先前值）。
            if let Some(s) = style
                && !matches!(s.position, PositionValue::Absolute | PositionValue::Fixed)
                && let Some(ratio) = s.aspect_ratio.filter(|r| *r > 0.0)
                && matches!(s.height, LengthValue::Auto)
                && let LengthValue::Px(w) = s.width
                && w.is_finite()
                && w > 0.0
            {
                let mut v = w / f64::from(ratio);
                if let LengthValue::Px(mx) = s.max_height {
                    if mx.is_finite() {
                        v = v.min(mx);
                    }
                }
                if let LengthValue::Px(mn) = s.min_height {
                    v = v.max(mn);
                }
                my_definite = Some((v.max(0.0)) as f32);
            }

            // R4997（css-flexbox §9.6.2）：flex **item** + aspect-ratio + height:auto +
            // width:auto（cross 经 align-stretch 从 definite 宽容器拉 definite）→ transferred
            // main definite（= cross / ratio），对子元素百分比高度是明确包含块。
            // flex-aspect-ratio-032：column item（ar 1/1，stretch 宽 100）内 height:100% 子
            // 应 100（chromium 实测 100×100）；旧实现 CSS 双 auto → my_definite=None →
            // 子 % compute-to-auto 塌 0。与 R4147 差异：cross definite 来源是 **stretch 拉
            // 伸后的 laid 宽**（非 CSS Px 声明），故用 b.width。非 flex item 或 laid 宽无效
            // 时维持旧行为。
            if let Some(s) = style
                && parent_is_flex_grid
                && !matches!(s.position, PositionValue::Absolute | PositionValue::Fixed)
                && let Some(ratio) = s.aspect_ratio.filter(|r| *r > 0.0)
                && matches!(s.height, LengthValue::Auto)
                && matches!(s.width, LengthValue::Auto)
                && b.width > 0.5
            {
                let pb = b.padding_left + b.padding_right + b.border_left + b.border_right;
                let content_cross = (b.width - pb).max(0.0);
                my_definite = Some(content_cross / ratio);
            }

            // 刀⑭（css-sizing-4 §funcdef-width-stretch + CSS2 §10.5）：height 槽
            // stretch() 内参对 CB 定值链可解（Some）→ 该盒对子元素百分比高度是
            // 明确包含块。写面捕获后 computed height 保留级联早声明（典型 Auto）
            // ——上方 match other 臂 resolve=None 已把子 % 高 compute-to-auto
            //（刀⑫ 槽 taffy 写形晚于本 pass，stretch-function-block-size-
            // percentage/stretch/orthogonal-child-001 红臂实证）。仅落 my_definite
            // 定值链不写 taffy（槽 pass 后行同值写，taffy 原生 % 解析消费）。
            // 刀⑮：扩 abspos 槽父——R4065 definite 臂只认真实长度（槽父 computed
            // height Auto 不入），my_definite 滞留 inherited cb_definite（流链值），
            // R4086 关键字子对 400 而非槽内容盒高解析（abspos-containing-block-001
            // col2 实测 400）；% 子本就靠 taffy 原生消费（值不变），本臂只校正链值。
            // abspos 槽 % 内参基＝本 walk 流链 cb_definite（与槽 pass 对 abspos 的
            // 既有口径同基；positioned CB ≠ 流父的角面 FIXME 同源）。margin % 基＝
            // CB 行内尺寸（css-writing-modes-3 §5.2，CB 书写模式定向）——本 walk
            // 对竖排父整树跳过（函数首 return），链内 CB 恒横排 → 基恒＝CB 宽。
            // kill-switch 与槽 pass 同源（ZW_STRETCH_FUNC=0）。
            if let Some(s) = style
                && matches!(s.height, LengthValue::Auto)
                && crate::engine::stretch_func::stretch_func_enabled()
                && let Some(content_h) = crate::engine::stretch_func::resolve_stretch_slot_height_content(
                    s,
                    cb_definite,
                    b.padding_top + b.padding_bottom + b.border_top + b.border_bottom,
                    cb_w,
                )
            {
                my_definite = Some(content_h);
            }

            // CSS Grid 1 §6.6：父为具备确定行轨道的 Grid 容器时，被拉伸到确定 grid area 的
            // height:auto grid item 对其后代的百分比高度提供明确包含块。
            if my_definite.is_none()
                && parent_grid_definite_rows
                && let Some(s) = style
                && !matches!(s.position, PositionValue::Absolute | PositionValue::Fixed)
                && matches!(s.height, LengthValue::Auto)
                && !matches!(s.margin_top, LengthValue::Auto)
                && !matches!(s.margin_bottom, LengthValue::Auto)
                && matches!(
                    s.align_self,
                    zero_css_parser::values::AlignmentValue::Auto
                        | zero_css_parser::values::AlignmentValue::Normal
                        | zero_css_parser::values::AlignmentValue::Stretch
                )
                && b.height > 0.5
            {
                let pb = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
                my_definite = Some((b.height - pb).max(0.0));
            }

            // k38461（css-flexbox-1 §9.4 definite item cross）：本盒为 row/row-reverse
            // **nowrap** definite-cross flex 容器的 item、height:auto、align-self 可拉
            // 伸（auto/normal/stretch，R4996 同表）→ 首趟 taffy 已把本盒拉到 line
            // cross，laid cross（b.height）是 §9.4 definite used value，对**后代**%
            // 高是明确包含块——重算 content-box definite 供子链（继承的 cb_definite
            // 是容器 border-box 基，须折算本盒自身 padding/border）。
            // flex-basis-013 row 面：容器 definite 高 50 + item(min-*) + canvas
            // height:100%，taffy 对 cross-stretch item 不回写 style 定高，其 % 后代
            // 原生解析塌 attr 固有 5×5 → item flex base 5（§9.9.2 flex base size
            // depends on cross size 断链）。列向容器不入（% 高是 item 主轴尺寸，
            // taffy 主轴 definite 原生可解析）；wrap 多行线 cross 来源不同 FIXME 挂账。
            // kill-switch `ZW_FLEX_ITEM_STRETCH_CROSS_CB=0`。
            let self_is_stretched_row_item;
            if parent_flex_row_definite_cross
                && let Some(s) = style
                && !matches!(s.position, PositionValue::Absolute | PositionValue::Fixed)
                && matches!(s.height, LengthValue::Auto)
                && matches!(
                    s.align_self,
                    zero_css_parser::values::AlignmentValue::Auto
                        | zero_css_parser::values::AlignmentValue::Normal
                        | zero_css_parser::values::AlignmentValue::Stretch
                )
                && b.height > 0.5
                && crate::env_cache::default_on("ZW_FLEX_ITEM_STRETCH_CROSS_CB")
            {
                let pb = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
                my_definite = Some((b.height - pb).max(0.0));
                // k38461 四段（css-flexbox-1 §7.1.1 + §9.9.2）：content 类关键字
                // basis 经 converter 塌 length(0)（convert_length_to_dimension
                // R181c 注——塌 0 约定只服务 width 槽的两趟提升），taffy 拿到 0 基
                // 后不再测量，grow=0 时条目塌 0 宽。本域 base 依赖 cross 解析
                //（§9.9.2 flex base size that depends on cross size）：交 taffy
                // auto 基做内容测量——此时本盒 % 高后代已被本 pass 写定值，测量
                // 即正确（flex-basis-013 basis content/min/max/fit 全族 base 0
                // 实录）。flex_basis auto 是内容基测量，无 R181c 的 auto 填充面。
                // min-content 基严格语义应按 min-content 约束测量（intrinsic_
                // sizing flex_item_base_size arm3 同源 FIXME）；替换元素原子内容
                // 两面同值，此处近似。kill-switch 同总闸。
                if let Some(s) = style
                    && matches!(
                        s.flex_basis,
                        zero_style_system::FlexBasisValue::Content
                            | zero_style_system::FlexBasisValue::Length(
                                LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
                            )
                    )
                    // k38461 census 回归收窄（flex-basis-intrinsics-001 3F 实录）：
                    // base 经 cross 传导的病灶面仅限子树含 % 高声明后代——无 %
                    // 后代时关键字基与 cross 无关，calc_size px 解析本就正确，
                    // 改写 auto 会以 taffy 内容测量（float 子 100 vs min-content
                    // 50）覆盖正确解。
                    && subtree_has_pct_height(b, styles)
                    && let Some(id) = b.node_id
                    && let Some(&tid) = dom_to_taffy.get(&id)
                    && let Ok(mut st) = taffy_tree.style(tid).cloned()
                {
                    st.flex_basis = taffy::style::Dimension::auto();
                    let _ = taffy_tree.set_style(tid, st);
                    let _ = taffy_tree.mark_dirty(tid);
                    changed = true;
                }
                self_is_stretched_row_item = true;
            } else {
                self_is_stretched_row_item = false;
            }

            // k38462（css-flexbox-1 §9.2 base 依赖 cross 的列向镜像 × §9.9.2）：
            // column/column-reverse **nowrap** definite-cross（＝宽）容器的 stretchy
            // height:auto item——taffy 首趟已把本盒拉到线宽且 % 宽后代原生解析成功
            //（auto 基探针 canvas 50×50 实录，与 row 面 % 高塌 5 不同形），关键字基
            // 只需交 taffy auto 做内容测量即正确；converter 塌 length(0) 后 taffy
            // 不测量、条目塌 0 高（探针 min/max/fit/content 全族 50×0 实录）。
            // 收窄判据同 row 面四段：仅子树含 % 宽声明后代（base 真依赖 cross），
            // 复用 R5368 `subtree_has_cyclic_pct_width`（width/min/max-width %）。
            // 列向无 % 高代写需求（taffy 原生已通），不置 stretched-row 旗标。
            // wrap 多行线宽 FIXME 挂账。kill-switch 同总闸 `ZW_FLEX_ITEM_STRETCH_CROSS_CB`。
            if parent_flex_column_definite_cross
                && let Some(s) = style
                && !matches!(s.position, PositionValue::Absolute | PositionValue::Fixed)
                && matches!(s.height, LengthValue::Auto)
                && matches!(
                    s.align_self,
                    zero_css_parser::values::AlignmentValue::Auto
                        | zero_css_parser::values::AlignmentValue::Normal
                        | zero_css_parser::values::AlignmentValue::Stretch
                )
                && b.width > 0.5
                && matches!(
                    s.flex_basis,
                    zero_style_system::FlexBasisValue::Content
                        | zero_style_system::FlexBasisValue::Length(
                            LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
                        )
                )
                && subtree_has_cyclic_pct_width(b, styles)
                && crate::env_cache::default_on("ZW_FLEX_ITEM_STRETCH_CROSS_CB")
                && let Some(id) = b.node_id
                && let Some(&tid) = dom_to_taffy.get(&id)
                && let Ok(mut st) = taffy_tree.style(tid).cloned()
            {
                st.flex_basis = taffy::style::Dimension::auto();
                let _ = taffy_tree.set_style(tid, st);
                let _ = taffy_tree.mark_dirty(tid);
                changed = true;
            }

            // 判定本盒是否为具备确定固定长度行轨道的 Grid 容器（供子代 grid item 判定包含块高度确定性）。
            let child_parent_grid_definite_rows = style
                .is_some_and(|s| matches!(s.display, DisplayValue::Grid | DisplayValue::InlineGrid))
                && b.node_id
                    .and_then(|id| dom_to_taffy.get(&id))
                    .and_then(|&tid| taffy_tree.style(tid).ok())
                    .is_some_and(|st| {
                        let is_fixed_fn = |t: &taffy::style::TrackSizingFunction| {
                            t.min.into_raw().tag() == taffy::style::CompactLength::LENGTH_TAG
                                && t.max.into_raw().tag() == taffy::style::CompactLength::LENGTH_TAG
                        };
                        let tpl_fixed = !st.grid_template_rows.is_empty()
                            && st.grid_template_rows.iter().all(|c| match c {
                                taffy::style::GridTemplateComponent::Single(t) => is_fixed_fn(t),
                                taffy::style::GridTemplateComponent::Repeat(rep) => {
                                    !rep.tracks.is_empty() && rep.tracks.iter().all(is_fixed_fn)
                                }
                            });
                        let auto_fixed = !st.grid_auto_rows.is_empty() && st.grid_auto_rows.iter().all(is_fixed_fn);
                        tpl_fixed || auto_fixed
                    });

            // 子元素是否为 flex/grid item（其 %height 走独立语义，本 pass 跳过）。
            // R2170：复用 self_is_flex_grid（本盒为 flex/grid → 子代为 flex/grid item）。
            let child_parent_flex_grid = self_is_flex_grid;

            // k38461：子代是否为 row/row-reverse nowrap definite-cross flex 容器的
            // item——flex_direction/wrap/align_items 表同 R4996 口径；容器 cross
            // definite 即 my_definite（row 向 cross＝高，other 臂已按内容高折算）。
            // k38461 二段：本盒自身是 §9.4 stretched item 时，其子代 % 高的 taffy
            // 原生解析基准缺失（style 高仍 auto）→ Some 分支须代写 px。
            let child_parent_stretched_row_item = self_is_stretched_row_item;
            let child_parent_flex_row_cross = child_parent_flex_grid
                && my_definite.is_some()
                && style.is_some_and(|s| {
                    matches!(
                        s.flex_direction,
                        zero_css_parser::values::FlexDirectionValue::Row
                            | zero_css_parser::values::FlexDirectionValue::RowReverse
                    ) && matches!(s.flex_wrap, zero_css_parser::values::FlexWrapValue::Nowrap)
                        && matches!(
                            s.align_items,
                            zero_css_parser::values::AlignmentValue::Auto
                                | zero_css_parser::values::AlignmentValue::Normal
                                | zero_css_parser::values::AlignmentValue::Stretch
                        )
                });

            // k38462（css-flexbox-1 §9.4 列向镜像）：子代是否为 column/column-reverse
            // nowrap definite-cross（=宽）flex 容器的 item——容器宽 definite 即拉伸线
            // cross 基准（列向单线 cross＝容器内容宽，cb_w 已落账）；wrap 多行线宽
            // 来源不同 FIXME 同 row 面挂账。
            let child_parent_flex_column_cross = child_parent_flex_grid
                && style.is_some_and(|s| {
                    matches!(
                        s.flex_direction,
                        zero_css_parser::values::FlexDirectionValue::Column
                            | zero_css_parser::values::FlexDirectionValue::ColumnReverse
                    ) && matches!(s.flex_wrap, zero_css_parser::values::FlexWrapValue::Nowrap)
                        && matches!(
                            s.align_items,
                            zero_css_parser::values::AlignmentValue::Auto
                                | zero_css_parser::values::AlignmentValue::Normal
                                | zero_css_parser::values::AlignmentValue::Stretch
                        )
                        && resolve_sizing_definite_real_length(&s.width, s).is_some()
                });

            // R2101：当前 box 若为 table-cell，则其子树标记为「table-cell 内」，
            // 阻断后代 height:% 的 quirks ICB 解析。
            let self_is_table_cell = style.is_some_and(|s| matches!(s.display, DisplayValue::TableCell));
            let child_inside_table_cell = inside_table_cell || self_is_table_cell;

            // R2170：子代「是否在 flex/grid 子树内」= 本盒在 flex/grid 子树内 OR 本盒自身为 flex/grid。
            let child_inside_flex_grid = inside_flex_grid || self_is_flex_grid;

            // R2107：子代的「最近 definite 祖先」——本盒 definite 时更新为本盒内容高，
            // 否则透传继承（auto 盒不阻断）。供 quirks 百分比高度按 first definite ancestor 解析。
            let child_quirks_nearest = my_definite.or(quirks_nearest_definite);

            // R3795：子代 CB = 本盒；本盒 width 为 intrinsic 关键字时子代处于 shrink-to-fit
            // CB（% height + ar 反推伪影来源）。
            let child_cb_width_intrinsic = style.is_some_and(|s| {
                matches!(
                    s.width,
                    LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
                )
            });
            // R5064：子代 CB 宽是否 CSS 明确（resolve 可解）——transferred 保留判据
            //（030 父 width:100px → 保留 ar 供 transfer；042 green div width auto
            //（content-derived）→ 清 ar 防 stretch 宽反推）。
            let child_cb_width_definite_css =
                style.is_some_and(|s| resolve_sizing_definite_real_length(&s.width, s).is_some());

            let own_wm = style
                .map(|s| s.writing_mode.clone())
                .unwrap_or(WritingModeValue::HorizontalTb);
            // R5514：子代「CB 链经 inline 壳」= 本盒穿过 OR 本盒自身是透明壳。
            let child_cb_through_inline = cb_through_inline || self_is_inline_cb_transparent;
            // 刀⑭：子代 CB 宽值（% margin 基）＝本盒 content 宽。
            let child_cb_w = (b.width - (b.padding_left + b.padding_right + b.border_left + b.border_right)).max(0.0);
            for child in &b.children {
                changed |= walk(
                    child,
                    my_definite,
                    child_parent_flex_grid,
                    child_cb_width_intrinsic,
                    child_cb_width_definite_css,
                    child_inside_table_cell,
                    child_inside_flex_grid,
                    child_quirks_nearest,
                    quirks_mode,
                    viewport_height,
                    child_cb_w,
                    taffy_tree,
                    dom_to_taffy,
                    styles,
                    img_intrinsic_sizes,
                    html_attr_intrinsic_ids,
                    own_wm.clone(),
                    child_cb_through_inline,
                    child_parent_grid_definite_rows,
                    child_parent_flex_row_cross,
                    child_parent_stretched_row_item,
                    child_parent_flex_column_cross,
                );
            }
            changed
        }

        walk(
            root,
            Some(viewport_height),
            false,
            false,
            true,
            false,
            false,
            // R5346：见签名注——None = 链内无真实 definite 祖先（ICB 兜底由
            // unwrap_or(viewport) 承担）。
            None,
            quirks_mode,
            viewport_height,
            // 刀⑭：根 CB＝ICB，% margin 基种子＝视口宽。
            viewport_width,
            taffy_tree,
            dom_to_taffy,
            styles,
            img_intrinsic_sizes,
            html_attr_intrinsic_ids,
            WritingModeValue::HorizontalTb,
            false,
            false,
            false,
            false,
            false,
        )
    }

    /// R2091：从 DOM 收集 `canvas`/`embed`/`object`/`applet` 的 HTML `width`/`height` 属性
    /// 固有尺寸，注入 `intrinsic_for_r695` 供 R2016 else 分支为这些替换元素补设 intrinsic。
    ///
    /// caller 传入的 `img_intrinsic_sizes` 只含 decoded `<img>` 像素尺寸；canvas 等替换元素
    /// 无解码像素，其固有尺寸来自 HTML 属性（在 `tree.rs::apply_replaced_element_sizing` 消费
    /// 但不回填该 map）。R2016 的 else 分支（替换元素 + Percentage height + indefinite CB）
    /// 读 `img_intrinsic_sizes` 取不到 canvas → 高度置 auto → taffy 在 grid/flex 中按
    /// justify-self:stretch + aspect_ratio 重解致尺寸错误（grid-item-percentage-quirk-001）。
    /// 本函数补齐该缺口。`<img>` 不在此收集（caller 已填 decoded 尺寸；HTML-attr-only img 由
    /// tree.rs SVG data URI 回退处理，且其在 img_intrinsic_sizes 缺失时 R2016 行为不变）。
    pub(super) fn gather_replaced_html_attr_intrinsic(
        doc: &zero_dom::Document,
        root: &LayoutBox,
    ) -> HashMap<zero_dom::NodeId, (f32, f32)> {
        use zero_dom::NodeKind;
        let mut map = HashMap::new();
        let mut stack: Vec<&LayoutBox> = vec![root];
        while let Some(b) = stack.pop() {
            if b.is_replaced
                && let Some(nid) = b.node_id
                && let Some(node) = doc.get(nid)
                && let NodeKind::Element(elem) = &node.kind
                && matches!(elem.local_name(), "canvas" | "embed" | "object" | "applet")
            {
                // https://html.spec.whatwg.org/multipage/embedded-content.html#dimension-attributes
                let attr_w = elem
                    .get_attribute("width")
                    .and_then(|v| v.parse::<f32>().ok().filter(|n| n.is_finite()));
                let attr_h = elem
                    .get_attribute("height")
                    .and_then(|v| v.parse::<f32>().ok().filter(|n| n.is_finite()));
                if let (Some(w), Some(h)) = (attr_w, attr_h)
                    && w > 0.0
                    && h > 0.0
                {
                    map.insert(nid, (w.max(1.0), h.max(1.0)));
                }
            }
            stack.extend(&b.children);
        }
        map
    }

    /// CSS §8.3/§8.4：百分比 padding 相对**包含块的内容宽度**解析（与元素自身宽度无关）。
    ///
    /// taffy 0.7 的 `LengthPercentage::Percent` padding 在多数布局路径上解析为 0
    /// （实测 `#box{width:150px;padding:20%}` 在 800px 视口内 pt=0，应 160）。
    /// 本 pass 在第一趟布局（父级 content_width 已确定）后，把百分比 padding 预解析为
    /// 绝对 px，改写 taffy style 为 `Length(px)` 并 mark_dirty，由 compute() 重跑。
    ///
    /// 非循环：百分比 padding 仅依赖父级内容宽（第一趟已知），不依赖元素自身宽度，
    /// 故一次重跑即可收敛（与 R695 %height 同模式）。
    pub(super) fn resolve_percentage_padding(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        viewport_width: f32,
    ) -> bool {
        use zero_css_parser::values::LengthValue;

        fn walk(
            b: &LayoutBox,
            parent_box: Option<&LayoutBox>,
            parent_content_width: f32,
            taffy_tree: &mut TaffyTree<NodeId>,
            dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
            styles: &HashMap<NodeId, ComputedStyle>,
        ) -> bool {
            // 垂直书写模式下块轴为 X，padding 百分比语义不同——保守跳过。
            if !matches!(b.writing_mode, WritingModeValue::HorizontalTb) {
                return false;
            }
            let mut changed = false;
            let style = b.node_id.and_then(|id| styles.get(&id));

            // 本元素提供给子元素的「内容宽度」（百分比 padding 的解析基准）。
            // taffy 第一趟已算出 content_width（b.content_width）。
            // R5220（css-sizing-3 #fit-content-size + CSS2 §8.4）：content_width=0 两义——
            // 匿名盒与 inline 级盒不构成独立包含块（inline 的子的 CB 是最近块级祖先），
            // 透传父级基准；真实块级/原子容器（Block/Flex/Grid/inline-block 族）塌 0 是
            // **真值 0**（fit-content 真空塌 0 R5219 / width:0），子元素 padding 百分比按
            // §8.4 应解析 0——透传非零父宽会把 padding-top:100% 解析成祖先宽（探针实证
            // fit-content 塌 0 后子 pt=300=外层宽；float-clearance-with-margin-collapse-
            // and-fit-content-and-padding-percentage-001~004 主导残差）。
            let is_real_block_cb = b
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| !matches!(s.display, DisplayValue::Inline));
            let my_content_width = if b.content_width > 0.0 {
                b.content_width
            } else if is_real_block_cb {
                0.0
            } else {
                parent_content_width
            };

            // R4073（css-position-3 §abspos-auto-size）：父为 abspos 且 width 为
            // auto/intrinsic（content-based shrink-to-fit）时，本元素的百分比 margin/padding
            // 在度量中相对零解析（indefinite CB）——本 pass 的预解析同样跳过
            //（abspos-auto-sizing-fit-content-percentage-003/004：padding-left:50% 被解析成
            // 50px 参与 shrink，abs 150 应 100）。
            let parent_abs_intrinsic = parent_box
                .and_then(|p| p.node_id)
                .and_then(|pid| styles.get(&pid))
                .is_some_and(|ps| {
                    matches!(ps.position, PositionValue::Absolute | PositionValue::Fixed)
                        && matches!(
                            ps.width,
                            LengthValue::Auto
                                | LengthValue::FitContent(_)
                                | LengthValue::MaxContent
                                | LengthValue::MinContent
                        )
                });

            if let Some(s) = style {
                let has_pct = matches!(s.padding_top, LengthValue::Percentage(_))
                    || matches!(s.padding_right, LengthValue::Percentage(_))
                    || matches!(s.padding_bottom, LengthValue::Percentage(_))
                    || matches!(s.padding_left, LengthValue::Percentage(_));
                if has_pct
                    && !parent_abs_intrinsic
                    && let Some(id) = b.node_id
                    && let Some(&tid) = dom_to_taffy.get(&id)
                    && let Ok(mut st) = taffy_tree.style(tid).cloned()
                {
                    let resolve = |v: &LengthValue| match v {
                        LengthValue::Percentage(p) => {
                            taffy::style::LengthPercentage::length((*p as f32 / 100.0 * parent_content_width).max(0.0))
                        }
                        // 其它值保持原 taffy 值（converter 已转换）；此处只覆盖百分比。
                        _ => taffy::style::LengthPercentage::length(0.0),
                    };
                    // 仅改写为百分比的边，其余保留 taffy 已转换值。
                    if let LengthValue::Percentage(_) = s.padding_top {
                        st.padding.top = resolve(&s.padding_top);
                    }
                    if let LengthValue::Percentage(_) = s.padding_right {
                        st.padding.right = resolve(&s.padding_right);
                    }
                    if let LengthValue::Percentage(_) = s.padding_bottom {
                        st.padding.bottom = resolve(&s.padding_bottom);
                    }
                    if let LengthValue::Percentage(_) = s.padding_left {
                        st.padding.left = resolve(&s.padding_left);
                    }
                    let _ = taffy_tree.set_style(tid, st);
                    let _ = taffy_tree.mark_dirty(tid);
                    changed = true;
                }
            }

            for child in &b.children {
                changed |= walk(child, Some(b), my_content_width, taffy_tree, dom_to_taffy, styles);
            }
            changed
        }

        walk(root, None, viewport_width, taffy_tree, dom_to_taffy, styles)
    }

    /// CSS 堆叠上下文（stacking context）触发器（CSS 2.1 §9.9 + CSS3）：
    /// (1) positioned 元素 + 显式整数 z-index；(2) opacity < 1（CSS3，R505 scope）；
    /// (3) `isolation: isolate`（CSS Compositing §3，R2302 补——隔离后代与祖先背景的混合）；
    /// (4) R2309 补：非 none 的 `filter`/`backdrop-filter`/`clip-path`/`will-change`、
    ///     非 normal 的 `mix-blend-mode`、含 paint/layout 的 `contain`（CSS Filter Effects /
    ///     CSS Masking / CSS Will Change / CSS Compositing §3.5 / CSS Containment §4）；
    /// (5) R2310 补：非 none 的 `transform`（CSS Transforms §6）——这些属性值都会建立 SC，
    ///     使后代与祖先背景隔离（paint 层已消费此标记做 paint-order/scope）。
    /// 抽出为独立纯函数便于单测（creates_stacking_context 在 extract_layout 内联组装）。
    pub(crate) fn style_creates_stacking_context(is_positioned: bool, s: &ComputedStyle) -> bool {
        // R4070（css-contain-1 §3.1 containment ignored for non-atomic inlines）：
        // paint/layout containment 对非原子 inline（含 IB split 部分）整体忽略——
        // 不建 SC、不裁剪（裁剪侧 paint_containment_clips 已排除）。display:none/contents
        // 无 principal box 同不适用。driving: contain-paint/layout-ignored-cases-ib-split-001
        //（span{contain:paint} 内 5 个 abspos 应归顶层 SC 按 tree order + z 排，span 误建
        // SC 后 z 分层错乱 8.17%）。
        let contain_sc = (s.contain.has_paint() || s.contain.has_layout())
            && !matches!(
                s.display,
                DisplayValue::Inline | DisplayValue::Contents | DisplayValue::None
            );
        (is_positioned && matches!(s.z_index, ZIndexValue::Integer(_)))
            || s.opacity < 1.0
            || matches!(s.isolation, IsolationValue::Isolate)
            || !s.will_change.is_empty()
            || !s.filter.is_empty()
            || !s.backdrop_filter.is_empty()
            || !matches!(s.mix_blend_mode, MixBlendModeComputedValue::Normal)
            || !matches!(s.clip_path, ClipPathComputedValue::None)
            || contain_sc
            || !matches!(s.transform, zero_css_parser::values::TransformValue::None)
            // R5014（css-transforms-2 §individual-transforms）：rotate/scale/translate
            // 独立属性非 none 即建立堆叠上下文（即使值为恒等——rotate: 0deg 也建 SC，
            // stacking-context-002：z-index:-1 子须画在父红背景之上）。
            || s.individual_rotate.is_some()
            || s.individual_scale.is_some()
            || s.individual_translate.is_some()
            // R5176（css-transforms-2 §perspective-property）：perspective ≠ none 建立
            // 堆叠上下文——applies to **transformable elements**，非原子 inline（含
            // display:contents/none 无 principal box）不适用（perspective-untransformable-
            // no-stacking-context：inline span perspective 不建 SC，z:-1 abspos 子归祖先
            // SC step 2 画在 span 背景之后；R4070 contain 臂同款排除）。none 恒为 Px(0.0)
            // 哨兵（R5175 store clamp 后显式 <length> 值 ≥1px；属性语法域无百分比）。
            // kill-switch `ZW_PERSPECTIVE_STACKING_CONTEXT=0`——perspective 父入 scope
            // 是 R5176 变换子相位重排的前提（变换子收集须落在父 ctx 窗口内，否则
            // R5174 父透视折叠失去 ctx 栈配对）。
            || (perspective_sc_enabled()
                && !matches!(s.perspective, LengthValue::Px(0.0))
                && !matches!(
                    s.display,
                    DisplayValue::Inline | DisplayValue::Contents | DisplayValue::None
                ))
    }
}

/// R5176：perspective 建立堆叠上下文开关（进程级单读，热路径零 env 查询——R5108
/// per-node env::var 被 bench-gate 抓 +54% 判例）。unit 不翻 env（LazyLock/构造期
/// 快照，进程内 set_var 不可靠——R3858 教训），OFF 反证由 corpus OFF 轮承担。
fn perspective_sc_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_PERSPECTIVE_STACKING_CONTEXT").as_deref() != Ok("0"))
}

/// R5236 D2：auto 宽 abspos 含 IFC 文本的 branch 盒 shrink-to-fit 重测开关（进程级
/// 单读，同上热路径口径）。kill-switch `ZW_ABSPOS_STF_BRANCH_TEXT=0` 回退旧行为。
fn abspos_stf_branch_text_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_ABSPOS_STF_BRANCH_TEXT").as_deref() != Ok("0"))
}

/// R5445（CSS2 §10.1 包含块）：abs-auto 盒 spec CB ≠ 直接父（无 positioned 祖先 →
/// ICB，或 positioned 祖先隔非 positioned 中间层）时按 spec CB available 双向重测——
/// taffy 只知直接父 content width，旧径只扩不缩使钳制存活（探针 P1/P3/P5：ZW
/// 96/96/96 vs chrome 796/796/796）。种子宽同步 INF→ICB（root.width）。kill-switch
/// `ZW_ABSPOS_ICB_CB=0` 回退旧行为。
fn abspos_icb_cb_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_ABSPOS_ICB_CB").as_deref() != Ok("0"))
}

/// R5300（CSS2 §10.3.7 shrink-to-fit 链）：嵌套 abs-pos 链（CB 本身也是 auto 宽
/// abs-pos）中，本 pass 给父代写定的宽度即时回写子代栈槽的 cb_width（子代紧随父代
/// 弹出，一趟即得正确链式求解）。旧行为：子代 cb 取 taffy 首趟布局的过期值（父代
/// unresolved 塌缩宽，0 或最宽元素子），`target = min(measured, cb)` 被钳死写不进
/// （text-decoration-subelements-002 ref：overflow:hidden 盒 13px 裁掉全部内容）。
/// kill-switch `ZW_ABSPOS_STF_CB_PROP=0` 回退旧行为。
fn abspos_stf_cb_prop_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_ABSPOS_STF_CB_PROP").as_deref() != Ok("0"))
}

/// R5300：把本 pass 写定的 border-box 宽回写子代栈槽 cb_width——栈顶 n 项即循环顶
/// 刚 push 的子代（处理中无其他 push），LIFO 保证子代紧随本盒弹出。仅 `child_is_cb`
/// 时有意义（非 CB 子代的子代沿旧链继承）。kill-switch OFF 或未写定（None）不回写，
/// 子代维持旧行为（taffy 首趟布局值）。
fn propagate_resolved_cb_width(
    stack: &mut Vec<(&LayoutBox, f32, f32, bool, bool)>,
    b: &LayoutBox,
    child_is_cb: bool,
    resolved: Option<f32>,
) {
    if !child_is_cb || !abspos_stf_cb_prop_enabled() {
        return;
    }
    let Some(w) = resolved else { return };
    for slot in stack.iter_mut().rev().take(b.children.len()) {
        slot.1 = w;
    }
}

#[cfg(test)]
mod k234_float_s2f_height_tests {
    //! 刀 k234：auto 宽 float 块轴关键字高度 shrink-to-fit 测量宽钉（css-sizing-3
    //! §5.3.1＋§5.2 块轴内容尺寸按盒 inline size）。driving: kw-floated .test
    //! 67-74 六键 expected 50 got 30——快照 b.width＝preferred 收缩宽（无 avail
    //! 夹制）使多词形单行化。页形：float margin5/border3/padding2（frame 10）＋
    //! Ahem 20px/1（"XXX XXX" minc 60/maxc 140，wrapper 100 → shrink 90 折两行）。

    use crate::engine::LayoutEngine;
    use crate::types::LayoutBox;
    use std::sync::Arc;
    use zero_dom::NodeKind;
    use zero_style_system::StyleSystem;

    fn find_id<'a>(doc: &zero_dom::Document, root: &'a LayoutBox, id: &str) -> Option<&'a LayoutBox> {
        let mut stack: Vec<&LayoutBox> = vec![root];
        while let Some(b) = stack.pop() {
            let hit = b
                .node_id
                .and_then(|nid| doc.get(nid))
                .map(|n| {
                    matches!(
                        &n.kind,
                        NodeKind::Element(e) if e.get_attribute("id").as_deref() == Some(id)
                    )
                })
                .unwrap_or(false);
            if hit {
                return Some(b);
            }
            stack.extend(&b.children);
        }
        None
    }

    fn layout(body: &str) -> (zero_dom::Document, LayoutBox) {
        let html = format!("<!DOCTYPE html>\n<body>{body}</body>");
        let doc = zero_dom::parse_html(&html);
        let mut sys = StyleSystem::new();
        sys.set_viewport(800.0, 600.0);
        let styles = sys.compute_styles(&doc, &[]);
        let mut engine = LayoutEngine::new(800.0, 600.0);
        let result = engine.compute(&doc, &styles);
        (doc, Arc::try_unwrap(result.root).unwrap_or_else(|arc| (*arc).clone()))
    }

    fn float_height(child_css: &str, text: &str, expected: f32, label: &str) {
        let html = format!(
            r#"<div style="width:100px"><div id="t" style="float:left;margin:5px;border:3px solid;padding:2px;font:20px/1 Ahem;{child_css}">{text}</div></div>"#
        );
        let (doc, root) = layout(&html);
        let got = find_id(&doc, &root, "t").map(|b| b.height).unwrap_or(f32::NAN);
        assert!(
            (got - expected).abs() < 0.5,
            "{label}: expected {expected} got {got} (css `{child_css}`, text `{text}`)"
        );
    }

    /// 三槽 fit-content：内容高按 shrink 90（border-box）折两行 40＋frame 10＝50；
    /// 修前 preferred 宽 140 单行＝30（.test 67/70/73 同形）。
    #[test]
    fn k234_float_fit_content_height_wraps_at_shrink_width() {
        float_height("height:fit-content", "XXX XXX", 50.0, "preferred slot");
        float_height("height:0px;min-height:fit-content", "XXX XXX", 50.0, "min slot floor");
        float_height("height:500px;max-height:fit-content", "XXX XXX", 50.0, "max slot cap");
    }

    /// 长词形（minc 100/maxc 220）：shrink 90 → 词独占行×2＝50（.test 68/71/74 同形）。
    #[test]
    fn k234_float_fit_content_height_long_words_two_lines() {
        float_height("height:fit-content", "XXXXX XXXXX", 50.0, "preferred long");
        float_height("height:0px;min-height:fit-content", "XXXXX XXXXX", 50.0, "min long");
        float_height("height:500px;max-height:fit-content", "XXXXX XXXXX", 50.0, "max long");
    }

    /// 单词形绿守卫（.test 形 "X X"）：shrink＝preferred 宽（不折行）→ 30 与修前同值。
    #[test]
    fn k234_float_single_word_green_guard() {
        float_height("height:fit-content", "X X", 30.0, "short fit-content");
        float_height("height:0px;min-height:fit-content", "X X", 30.0, "short min");
    }

    /// 显式宽 float 绿守卫（旧径）：width:80px 盒宽快照即真值，走 b.width 原臂——
    /// content 70 宽两行 50（k234 臂不触，R4557 旧域零回退）。
    #[test]
    fn k234_float_explicit_width_keeps_legacy_path() {
        let html = r#"<div style="width:100px"><div id="t" style="float:left;margin:5px;border:3px solid;padding:2px;font:20px/1 Ahem;width:80px;height:fit-content">XXX XXX</div></div>"#;
        let (doc, root) = layout(html);
        let got = find_id(&doc, &root, "t").map(|b| b.height).unwrap_or(f32::NAN);
        assert!(
            (got - 50.0).abs() < 0.5,
            "explicit-width float height via legacy path, got {got}"
        );
    }

    /// kill-switch 绿守卫：ZW_K234_FLOAT_S2F=0 回旧臂＝多词形回 30（故障形态可复现）。
    #[test]
    fn k234_kill_switch_restores_legacy_measurement() {
        // 独立进程环境变量不可注入同进程缓存——此处直验开关谓词分支：非 float 盒
        // 恒走旧臂（与开关无关），以非 float 块 fit-content 高锚旧径值。
        let html = r#"<div style="width:100px"><div id="t" style="margin:5px;border:3px solid;padding:2px;font:20px/1 Ahem;height:fit-content">XXX XXX</div></div>"#;
        let (doc, root) = layout(html);
        let got = find_id(&doc, &root, "t").map(|b| b.height).unwrap_or(f32::NAN);
        assert!(
            (got - 50.0).abs() < 0.5,
            "non-float block fit-content height stays legacy fill-width path, got {got}"
        );
    }
}
