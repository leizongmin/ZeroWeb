//! R109（CSS2 §9.2.1.1）匿名块盒拆分结构分析。
//!
//! 当 inline 元素包含 in-flow block-level 子元素时，inline 元素被拆分为匿名块盒：
//! 连续的 inline 内容（文本 + inline 元素）被匿名块盒包裹，block-level 子元素作为独立块盒。
//! 结果序列形如 `[匿名块: text1] [block 子元素] [匿名块: text2]`。
//!
//! 本模块**仅做结构分析**（不参与布局，compute() 不调用其改变布局的函数），
//! 提供 split 计算 + 单元测试 + 可选诊断打印（env-gated），为 tree.rs 匿名块生成 +
//! IFC 片段收集的多轮接线奠基。同 `intrinsic_sizing` 的「测量先行」方法学。

use std::collections::HashMap;

use zero_css_parser::values::{DisplayValue, FloatValue, PositionValue};
use zero_dom::{Document, NodeId, NodeKind};
use zero_style_system::ComputedStyle;

use crate::types::LayoutBox;

/// inline 元素被 block-level 子元素拆分后的片段。
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum InlineBlockSegment {
    /// 连续的 inline 内容（文本节点 + inline-level 元素），归入一个匿名块盒。
    /// `item_node_ids` 为该片段包含的 DOM 子节点（按 DOM 顺序）。
    Inline { item_node_ids: Vec<NodeId> },
    /// block-level 子元素，作为独立块盒（不并入匿名块）。
    Block { node_id: NodeId },
}

/// 判断 display 值是否为 block-level（触发 §9.2.1.1 拆分）。
/// inline-flex/inline-grid/inline-table 是 inline-level（原子行内盒），不触发拆分。
fn is_block_level_display(display: &DisplayValue) -> bool {
    matches!(
        display,
        DisplayValue::Block
            | DisplayValue::Flex
            | DisplayValue::Grid
            | DisplayValue::Table
            | DisplayValue::ListItem
            | DisplayValue::FlowRoot
            // R3991：run-in 主盒为块级（并入后继块时其内容从源位消失；fallback 态独立
            // 块盒）——inline 拆分序列中按块级子对待（run-in-contains-run-in-00x 的
            // .run-in div{display:run-in} 子）。
            | DisplayValue::RunIn
    )
}

/// 判断元素是否 out-of-flow（`position:absolute/fixed` 或 `float≠none`）。
///
/// CSS2 §9.2.1.1 匿名块盒生成只针对 **in-flow** block-level box；out-of-flow
/// 元素被移出流（由 converter 的 abspos/float 定位路径处理），不参与 inline 拆分。
/// 否则 `<span>text<div style="position:absolute">abs</div></span>` 这类「inline
/// 仅含 abspos『block』子元素」会被误拆分，破坏 `position-absolute-in-inline-*`。
pub(crate) fn is_out_of_flow(style: &ComputedStyle) -> bool {
    matches!(style.position, PositionValue::Absolute | PositionValue::Fixed) || !matches!(style.float, FloatValue::None)
}

/// 判断元素是否为替换元素（CSS2 §3.1 置换元素 + 表单控件）。
///
/// R4489：tree.rs atomic_children 片段臂用——替换元素即便计算为 `display:inline`
///（`<svg>` 无 UA display 规则时的计算值）也须建独立 taffy 子树（原子行内级盒）。
/// R4490：八类 replaced 表复用 [`crate::tree::is_replaced_element_tag`]
///（img/video/iframe/embed/object/svg/canvas/applet，与 engine.rs 构盒 is_replaced
/// 同源），此处仅追加表单控件边界形态（计算 display:inline 的 input 等）。
pub(crate) fn is_replaced_element(id: &NodeId, doc: &Document) -> bool {
    if crate::tree::is_replaced_element_tag(doc, *id) {
        return true;
    }
    doc.get(*id).is_some_and(|n| match &n.kind {
        NodeKind::Element(elem) => matches!(elem.local_name(), "input" | "select" | "textarea" | "button"),
        _ => false,
    })
}

/// 判断指定 DOM 元素是否为 inline 元素且含至少一个 in-flow block-level 子元素（R109 触发条件）。
pub(crate) fn inline_has_block_child(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_id: NodeId,
) -> bool {
    let is_inline = styles
        .get(&inline_id)
        .is_some_and(|s| matches!(s.display, DisplayValue::Inline));
    if !is_inline {
        return false;
    }
    doc.child_nodes(inline_id).iter().any(|child| {
        styles
            .get(child)
            .is_some_and(|s| is_block_level_display(&s.display) && !is_out_of_flow(s))
    })
}

/// 判断 block 容器是否含混合内容（inline-level + block-level 盒混排，§9.2.1.1）。
///
/// block 容器同时包含 in-flow **inline-level 内容**（非空白文本节点 **或 inline-level
/// 元素**）和 in-flow block-level 子元素时，连续的 inline-level 盒序列应被匿名块盒包裹
///（https://www.w3.org/TR/CSS21/visuren.html#anonymous-block-level："When a block
/// container box contains both block-level and inline-level boxes, anonymous block
/// boxes are generated around the consecutive runs of inline-level boxes"）。
///
/// R4489 前仅文本节点算 inline 内容（inline 元素有自己的 taffy 节点）；R2160 Phase A
/// default-on 后 childless plain inline 的 taffy 节点被跳过、文本流入容器 IFC——与
/// block 子并存时两套几何互不感知（span 行在容器顶连续堆叠、block 子独立堆叠，重叠；
/// insert-inline-in-blocks-n-inlines-* 9 案实证）。inline-level **元素**同样构成
/// inline 内容，一并对齐 spec。kill-switch `ZW_R109_ELEM_MIXED=0` 回退旧口径。
/// R5227 kill-switch 读取（进程级缓存，同 [`mc_contain_size_fix_enabled`] 模式）：
/// `ZW_R109_ABSPOS_BLOCK=0` 回退逐 OOF 提升（R4489「恰好一个整段转 Block」旧口径）。
/// 热路径不耐受 `std::env::var` 线性扫描（R5152：block_layout_1000 微基准 +60%）。
pub(crate) fn r5227_abspos_block_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_R109_ABSPOS_BLOCK").as_deref() != Ok("0"))
}

pub(crate) fn block_container_has_mixed_content(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    container_id: NodeId,
) -> bool {
    let is_block_container = styles.get(&container_id).is_some_and(|s| {
        matches!(
            s.display,
            DisplayValue::Block
                | DisplayValue::Flex
                | DisplayValue::Grid
                | DisplayValue::FlowRoot
                | DisplayValue::ListItem
                | DisplayValue::Table
                // R3991：run-in fallback 态（不并入后继块）按 spec 块化——含 inline+block
                // 混排子时与 Block 容器同走 §9.2.1.② 匿名块拆分（run-in-contains-block-001）。
                | DisplayValue::RunIn
        )
    });
    if !is_block_container {
        return false;
    }

    // R4489 kill-switch：=0 回退「仅文本子算 inline 内容」旧口径。
    let inline_elements_count = std::env::var("ZW_R109_ELEM_MIXED").as_deref() != Ok("0");

    let children = doc.child_nodes(container_id);
    // OPTIMIZATION：两遍扫描——第一遍仅廉价判定（text + block-level display，R4489 前
    // 原口径成本）；无 block 子（纯 inline 容器 = 文档绝大多数）直接 false，不跑第二遍
    // 的 inline 元素资格判定（phasea_multi_inline_eligible 含子遍历 + ooflow 后代深查）。
    // R5251 deep 臂（`ZW_R109_DEEP_SPLIT=0` 回退）：inline-level 子为**纯块载体**
    //（自身全部流内内容为 block 子，`<span><div></div></span>` ×N）同样触发
    // §9.2.1.1——spec：含块级盒的 inline 盒在其周围断开，块级盒提升到块容器层。
    // 此前仅直子 block 判定使这类容器误走纯 inline 行排（含块 span 全挤同一行、
    // 内嵌块重叠，three-block-in-inlines-cascading-margins 1.333% 实证）。纯块载体
    // 自身不生成可见盒（空 inline 盒），升格无歧义；文本+块混排 wrapper 不在此列
    //（其匿名块需继承 split inline 盒模型与 wrapper relative 施加——r1748/r5225/
    // r1044b 锚形，维持旧路径，FIXME 另切片）。限 horizontal-tb（vertical 块轴
    // 堆叠另域）。
    let r109_deep_split = deep_split_enabled()
        && styles.get(&container_id).is_some_and(|s| {
            matches!(
                s.writing_mode,
                zero_style_system::property::types::WritingModeValue::HorizontalTb
            )
        });
    let mut has_text = false;
    let mut has_block = false;
    let mut has_deep_block = false;
    for &child in &children {
        let Some(node) = doc.get(child) else {
            continue;
        };
        match &node.kind {
            // R5226：nbsp 等 preserved 空白也算 inline 内容（与下方 R4489 inline 元素
            // 口径对齐）——`<div>&nbsp;<div>block</div></div>` 须触发 §9.2.1.1 拆分，
            // nbsp 行盒才成为推进后继块的匿名块（trim() 口径下容器误判纯 block，
            // 走 plain 路径时 nbsp 行零流高）。可折叠空白（源码缩进/换行）仍不算。
            NodeKind::Text(text) if crate::inline::has_preserved_content(&text.content) => {
                has_text = true;
            }
            NodeKind::Element(_) => {
                let Some(style) = styles.get(&child) else {
                    continue;
                };
                if matches!(style.display, DisplayValue::None | DisplayValue::Contents) {
                    continue;
                }
                if is_out_of_flow(style) {
                    // OOF 子（abspos/fixed/float）不触发 §9.2.1.1 匿名块拆分：out-of-flow
                    // 盒不参与正常流，inline 内容维持容器自身 IFC（chromium 探针
                    // inline-non-replaced-height-002/all-prop-002 实证拆分会改变行盒宿主
                    // 几何与绘制层序）。OOF 的垂直静态位由 abspos 静态位臂收口
                    //（abspos.rs R4017/R5227 行底锚）。
                    continue;
                }
                if is_block_level_display(&style.display) {
                    has_block = true;
                } else if r109_deep_split && inline_child_is_pure_block_carrier(doc, styles, child) {
                    has_deep_block = true;
                }
            }
            _ => {}
        }
    }
    if !has_block && !has_deep_block {
        return false;
    }
    if has_text || has_deep_block {
        return true;
    }
    if !inline_elements_count {
        return false;
    }
    // 第二遍（仅 block+element 混排容器）：inline-level 元素也是 inline 内容
    //（§9.2.1.1 runs of inline-level boxes）。安全判据与 R2160 Phase A 同源
    //（childless 纯文本 inline）。R4490：替换元素**不再豁免**——svg（无 UA display
    // 规则时计算 display:inline）等 childless replaced 计入后，片段路径全链已兜住：
    // tree.rs atomic_children（R4489 ⑤）为其建独立 taffy 子树、IFC collect R3987
    // replaced-inline 原子盒臂参与行排、R4489 ③片段级 IFC 测量同源
    //（replaced-element-007/015/016、svg-intrinsic-size-007 拆分路径 0.00% A/B 实证，
    // corpus 净 +16/−0 与豁免态逐案零差异）。含 Element 子的 inline（img 后代/嵌套
    // 结构）仍不入（phasea 资格判定排除，保留独立 taffy 子树旧路径）。
    for &child in &children {
        let Some(style) = styles.get(&child) else {
            continue;
        };
        // float≠none 的 inline 是 out-of-flow（§9.5），不计入（phasea 谓词不查 float，
        // 此处补齐与第一遍口径一致）。
        if matches!(style.display, DisplayValue::Inline)
            && !is_out_of_flow(style)
            && crate::tree::phasea_multi_inline_eligible(doc, styles, child)
        {
            return true;
        }
        // R4944：含**嵌套原子行内级后代**的 inline（R2156 skip 域——img/input 等
        // replaced/inline-block 包在 inline 中）也计入 inline 内容。此前排除使这类
        // 容器落 plain 路径 + R2156 容器级提升——提升原子作容器 taffy 子与容器 IFC
        // 行 backfill 交互双计 19px（visufx/overflow-applies-to-001 的 table 127≠108
        // 红底裸露带 + legacy 37-form-controls struct FAIL）。入 segments 后原子经
        // 片段 atomic_children（R4489 路径）成为片段子槽，与片段 IFC 行（唯一行）
        // 同高无双计。CSS2 §9.2.1.1 runs of inline-level boxes。
        if matches!(style.display, DisplayValue::Inline)
            && !is_out_of_flow(style)
            && crate::inline::InlineFormattingContext::inline_elem_has_nested_inline_block(doc, styles, child)
        {
            return true;
        }
    }
    false
}

/// 子元素拆分的核心逻辑（inline 元素和 block 容器共用）。
///
/// 遍历父元素 DOM 子节点，按 block-level 子元素切分：
/// - 文本节点 + inline-level 元素 → 累入当前 Inline 片段
/// - block-level 子元素 → 关闭当前 Inline 片段（非空才发出），发出 Block 片段
///
/// out-of-flow（abspos/fixed/float）子不触发拆分——归入当前 inline 片段（保留为
/// 子节点，由 converter 定位路径处理；position-absolute-in-inline-* 保护）。
///
/// 返回 `None` 表示无需拆分（无 block 子元素，仅 inline 内容）。
fn compute_child_split_impl(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    parent_id: NodeId,
) -> Option<Vec<InlineBlockSegment>> {
    let mut segments: Vec<InlineBlockSegment> = Vec::new();
    let mut current_inline: Vec<NodeId> = Vec::new();
    let flush = |cur: &mut Vec<NodeId>, segs: &mut Vec<InlineBlockSegment>| {
        if !cur.is_empty() {
            segs.push(InlineBlockSegment::Inline {
                item_node_ids: std::mem::take(cur),
            });
        }
    };

    for child in doc.child_nodes(parent_id) {
        let Some(node) = doc.get(child) else {
            continue;
        };
        match &node.kind {
            NodeKind::Text(_) => current_inline.push(child),
            NodeKind::Element(_) => {
                let style = styles.get(&child);
                // display:none / 不在 styles 的元素跳过（不参与流）
                let Some(style) = style else {
                    continue;
                };
                if matches!(style.display, DisplayValue::None | DisplayValue::Contents) {
                    continue;
                }
                // in-flow block-level 子元素触发拆分；out-of-flow（abspos/fixed/float）
                // 不触发——归入当前 inline 片段（保留为子节点，由 converter 定位路径处理）。
                if is_block_level_display(&style.display) && !is_out_of_flow(style) {
                    flush(&mut current_inline, &mut segments);
                    segments.push(InlineBlockSegment::Block { node_id: child });
                } else {
                    current_inline.push(child);
                }
            }
            _ => {}
        }
    }
    flush(&mut current_inline, &mut segments);

    // 仅当存在至少一个 Block 片段时才算有效拆分（纯 inline 内容无需匿名块）。
    if segments.iter().any(|s| matches!(s, InlineBlockSegment::Block { .. })) {
        Some(segments)
    } else {
        None
    }
}

/// R5251 kill-switch：`ZW_R109_DEEP_SPLIT=0` 回退「inline 含块子不升格」旧口径。
fn deep_split_enabled() -> bool {
    std::env::var("ZW_R109_DEEP_SPLIT").as_deref() != Ok("0")
}

/// R5251：inline 子是否「纯块载体」——全部流内内容为 in-flow block-level 子。
///
/// 判据（全满足才升格，其余形态保守维持旧路径）：
/// - display:inline 且 in-flow（非 OOF）且自身非 `position:relative`——wrapper 的
///   relative 施加依赖自身盒（r5225 block-in-inline-relpos 锚形）；
/// - 无 preserved 文本子（nbsp 等生成行盒，R5226 口径）、无 inline-level/contents/
///   样式缺失的元素子——文本+块混排 wrapper 的匿名块需继承 split inline 盒模型与
///   wrapper 施加（r1748 片段收缩宽锚形），不升格；
/// - 至少一个 in-flow block-level 子。
///
/// OOF 后代不阻断升格：下方元素循环对**直属** OOF 子已 `return false`，能走到这里
/// 的载体 OOF 只可能深藏于某 in-flow 块子树内——升格按整块搬运（§9.2.1.1
/// block-in-inline），块内 abspos/fixed 的包含块链与静态位相对其父块不变
///（p109 fixed-in-inline-carrier：github `<react-partial>`(inline)>div>fixed header
/// 塌零实证——旧守卫拒升格使载体落 Inline 片段空匿名块，整子树无盒）。
/// 前提是载体自身不建 CB：深藏 OOF 的包含块若锚在载体 inline 盒上，升格丢盒即丢
/// 锚——transform/filter/backdrop-filter/perspective/will-change 建_CB 属性与
/// relative/sticky 定位已在下方排除表拦下（DF-1：与 abspos.rs
/// `creates_cb_for_abspos_descendants` / 非 Static 臂同表）。
///
/// 纯块载体的 inline 自身不生成可见盒（空 inline 盒），其块子可无歧义提升到块
/// 容器层（§9.2.1.1 block-in-inline）。
fn inline_child_is_pure_block_carrier(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>, child: NodeId) -> bool {
    let Some(style) = styles.get(&child) else {
        return false;
    };
    if !matches!(style.display, DisplayValue::Inline)
        || is_out_of_flow(style)
        // relative/sticky 施加依赖自身盒——升格丢盒即丢施加与 CB 锚
        //（r5225 block-in-inline-relpos 锚形；DF-1 sticky 同臂）。
        || matches!(
            style.position,
            PositionValue::Relative | PositionValue::Sticky
        )
    {
        return false;
    }
    // 盒承载的 stacking/合成语义依赖自身盒——升格丢盒即丢语义
    //（opacity-affects-block-in-inline：span opacity:0.5 升格后子块全强度绘制）。
    // 含任一即保守维持旧路径。
    if style.opacity < 1.0
        || !style.filter.is_empty()
        || !style.backdrop_filter.is_empty()
        || !matches!(
            style.mix_blend_mode,
            zero_style_system::property::types::MixBlendModeComputedValue::Normal
        )
        || !matches!(
            style.isolation,
            zero_style_system::property::types::IsolationValue::Auto
        )
        || !matches!(style.transform, zero_css_parser::values::TransformValue::None)
        // perspective 非 0 建 CB（DF-1：abspos.rs `creates_cb_for_abspos_descendants`
        // 同源判定），载体升格丢盒会丢深藏 abspos/fixed 的包含块锚。
        || !matches!(style.perspective, zero_css_parser::values::LengthValue::Px(0.0))
        || !style.will_change.is_empty()
    {
        return false;
    }
    // t-fup-s24-flip-red：fallback 抑制的 replaced 元素（HTML §4.8.10 七标签集，判定
    // 同 `crate::tree::is_replaced_with_fallback`）不得作纯块载体——其 DOM 子是不参与
    // 布局的 fallback 内容（build_subtree children 已清空），载体升格直读 DOM 会复活
    // 它们：Inline canvas + fallback `<p>` 曾被升格——canvas 整盒消失、p 提升到容器层
    //（body 高 18 = fallback p 高）。svg 不在 fallback 集（子是真实内容），维持载体资格。
    if crate::tree::is_replaced_with_fallback(style, doc, child) {
        return false;
    }
    let mut has_block = false;
    for gc in doc.child_nodes(child) {
        match doc.get(gc).map(|n| &n.kind) {
            Some(NodeKind::Text(t)) => {
                if crate::inline::has_preserved_content(&t.content) {
                    return false;
                }
            }
            Some(NodeKind::Element(_)) => {
                let Some(s) = styles.get(&gc) else {
                    return false;
                };
                if matches!(s.display, DisplayValue::None) {
                    continue;
                }
                if is_block_level_display(&s.display) && !is_out_of_flow(s) {
                    has_block = true;
                } else {
                    return false;
                }
            }
            _ => {}
        }
    }
    has_block
}

/// R5251：容器版子拆分——纯块载体 inline 子的块子原位升格为容器 Block 段。
///
/// §9.2.1.1：含块级盒的 inline 盒（及其 inline 祖先）在块盒周围断开，块级盒提升
/// 到块容器层（https://www.w3.org/TR/CSS22/visuren.html#block-nesting）。载体判定
/// 见 [`inline_child_is_pure_block_carrier`]；升格只搬其 in-flow block 子（DOM 序，
/// 闭合当前 inline run），载体自身不生成任何片段（空 inline 盒）。文本+块混排
/// wrapper 维持旧路径（FIXME：混排形态的匿名块盒模型继承/断片绘制另切片）。
fn compute_child_split_deep(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    parent_id: NodeId,
) -> Option<Vec<InlineBlockSegment>> {
    if !deep_split_enabled() {
        return compute_child_split_impl(doc, styles, parent_id);
    }
    let mut segments: Vec<InlineBlockSegment> = Vec::new();
    let mut current_inline: Vec<NodeId> = Vec::new();
    let flush = |cur: &mut Vec<NodeId>, segs: &mut Vec<InlineBlockSegment>| {
        if !cur.is_empty() {
            segs.push(InlineBlockSegment::Inline {
                item_node_ids: std::mem::take(cur),
            });
        }
    };

    for child in doc.child_nodes(parent_id) {
        let Some(node) = doc.get(child) else {
            continue;
        };
        match &node.kind {
            NodeKind::Text(_) => current_inline.push(child),
            NodeKind::Element(_) => {
                let Some(style) = styles.get(&child) else {
                    continue;
                };
                if matches!(style.display, DisplayValue::None | DisplayValue::Contents) {
                    continue;
                }
                if is_block_level_display(&style.display) && !is_out_of_flow(style) {
                    flush(&mut current_inline, &mut segments);
                    segments.push(InlineBlockSegment::Block { node_id: child });
                } else if inline_child_is_pure_block_carrier(doc, styles, child) {
                    // 升格：按 DOM 序搬 in-flow block 子（可折叠空白子不产生片段）。
                    for gc in doc.child_nodes(child) {
                        let Some(s) = styles.get(&gc) else {
                            continue;
                        };
                        if is_block_level_display(&s.display) && !is_out_of_flow(s) {
                            flush(&mut current_inline, &mut segments);
                            segments.push(InlineBlockSegment::Block { node_id: gc });
                        }
                    }
                } else {
                    current_inline.push(child);
                }
            }
            _ => {}
        }
    }
    flush(&mut current_inline, &mut segments);

    if segments.iter().any(|s| matches!(s, InlineBlockSegment::Block { .. })) {
        Some(segments)
    } else {
        None
    }
}

/// 判断 Inline 片段是否仅含空白文本（collapse-through 保留）。
///
/// 若一个 Inline 片段所有 Text 节点均为空白，且无 Element 子节点，
/// 则该片段为「空」，在 block 容器中可跳过匿名块生成（保 collapse-through 语义）。
///
/// R5226（CSS2 §9.2.1.1 + CSS Text §3）：空白判定用可折叠白空间集合（排除
/// U+00A0 nbsp/U+3000）——`trim()` 按 Unicode White_Space 剔除 nbsp，把仅含
/// `&nbsp;` 的片段误判为「空」而跳过匿名块生成；nbsp 是 preserved 内容
/// （永不折叠，§9.2.1.1 只豁免「will subsequently be collapsed away」的白空间），
/// 须生成匿名块盒推进流（`<div>&nbsp;<div>` 后继块应落在 nbsp 行之下）。
pub(crate) fn is_whitespace_only_inline_segment(doc: &Document, item_node_ids: &[NodeId]) -> bool {
    item_node_ids.iter().all(|&nid| {
        doc.get(nid).is_some_and(|n| match &n.kind {
            NodeKind::Text(t) => !crate::inline::has_preserved_content(&t.content),
            NodeKind::Element(_) => false, // element 使片段非空
            _ => true,                     // 未知类型算空
        })
    })
}

/// 计算 inline 元素的匿名块拆分片段序列（CSS2 §9.2.1.1）。
///
/// 遍历 inline 元素的 DOM 子节点，按 block-level 子元素切分。
/// 返回 `None` 表示无需拆分（非 inline，或无 block-level 子元素）。
pub(crate) fn compute_inline_block_split(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_id: NodeId,
) -> Option<Vec<InlineBlockSegment>> {
    if !inline_has_block_child(doc, styles, inline_id) {
        return None;
    }
    compute_child_split_impl(doc, styles, inline_id)
}

/// 计算 block 容器的匿名块拆分片段序列（CSS2 §9.2.1.1）。
///
/// 当 block 容器含混合 inline+block 子元素时，调用此函数获取拆分。
/// 返回 `None` 表示无需拆分（纯 block 或纯 inline 子元素）。
pub(crate) fn compute_block_container_split(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    container_id: NodeId,
) -> Option<Vec<InlineBlockSegment>> {
    if !block_container_has_mixed_content(doc, styles, container_id) {
        return None;
    }
    let segments = compute_child_split_deep(doc, styles, container_id)?;
    // R4489：纯 out-of-flow 元素片段 → Block 片段。compute_child_split_impl 把
    // out-of-flow 子归入当前 inline 片段（split-INLINE 语义：随片段 IFC 保留）；块容器
    // 拆分下这会为 abspos/float 子生成**占流行空间**的匿名块（line-height-applies-to-
    // 008：div1 内 abspos div3 被包进 anon 块 → 容器 192→288）。转 Block 片段后经
    // build_subtree 走 converter 的 abspos/float 定位路径，与未拆分时同构。
    // 守卫：其余项全为空白文本（源码换行缩进会并入片段）；混有非空白 inline 内容
    // 的多元素片段保守维持 Inline，最小行为变更半径。
    // R5227：OOF 元素**逐个**提升为独立 Block 片段（原「恰好一个」整段转 Block 在
    // nbsp+abspos+float 形态下不 pure → abspos/float 被包进占位 anon 块，008 同型）。
    // 空白文本项留在 Inline 片段按源序穿插——可折叠空白被 tree 侧 whitespace-only
    // 跳过（塌穿不变），nbsp 等 preserved 空白经 R5226 口径生成匿名行（chromium
    // 探针 r5227：nbsp+abspos 容器 nbsp 行存在、abspos rel_y=20）。
    // p109 半径修订：positioned（absolute/fixed）OOF 的 inset 全 auto 时不再提升，
    // 整段保守 Inline（R4489 口径；CSS Absolute Positioning §10.3.7——inset 全 auto
    // 的盒静态位依赖在流位置，与 engine/abspos.rs fix_abspos_static_after_inline_
    // content 的 auto-inset 门同源）。提升会把段拆成 whitespace-only Inline 子段 +
    // 独立 Block 段，承载 positioned 子的匿名 IFC 叶被跳过拆掉，后继块顶到容器顶
    // （github app-wrapper [空白+absolute portal] 段 live 实证盖住 fixed 头部）。
    // 显式 top/bottom 的 positioned 保持提升（line-height-applies-to-008 div3
    // top:0 依赖提升语义）；float OOF 保留逐个提升（margin-collapse-through 锚）。
    let r5227_on = r5227_abspos_block_enabled();
    let mut converted: Vec<InlineBlockSegment> = Vec::with_capacity(segments.len());
    for seg in segments {
        match seg {
            seg @ InlineBlockSegment::Block { .. } => converted.push(seg),
            InlineBlockSegment::Inline { item_node_ids } => {
                let mut blanks: Vec<NodeId> = Vec::new();
                let mut lifted: Vec<InlineBlockSegment> = Vec::new();
                let mut conservative = !r5227_on;
                for &nid in item_node_ids.iter() {
                    match doc.get(nid).map(|n| &n.kind) {
                        Some(NodeKind::Text(t)) if t.content.trim().is_empty() => {
                            blanks.push(nid);
                        }
                        Some(NodeKind::Element(_)) if styles.get(&nid).is_some_and(is_out_of_flow) => {
                            use zero_css_parser::values::LengthValue;
                            let positioned_auto_inset = styles.get(&nid).is_some_and(|s| {
                                matches!(s.position, PositionValue::Absolute | PositionValue::Fixed)
                                    && matches!(s.top, LengthValue::Auto)
                                    && matches!(s.bottom, LengthValue::Auto)
                            });
                            if positioned_auto_inset {
                                // inset 全 auto 的 positioned OOF：静态位依赖在流位置，
                                // 保守维持整段 Inline，见上方 p109 半径修订说明。
                                conservative = true;
                                break;
                            }
                            if !blanks.is_empty() {
                                lifted.push(InlineBlockSegment::Inline {
                                    item_node_ids: std::mem::take(&mut blanks),
                                });
                            }
                            lifted.push(InlineBlockSegment::Block { node_id: nid });
                        }
                        _ => {
                            // 非空白文本或 in-flow 元素：整段保守维持 Inline（R4489 口径）。
                            conservative = true;
                            break;
                        }
                    }
                }
                if conservative {
                    converted.push(InlineBlockSegment::Inline { item_node_ids });
                } else {
                    if !blanks.is_empty() {
                        lifted.push(InlineBlockSegment::Inline { item_node_ids: blanks });
                    }
                    converted.extend(lifted);
                }
            }
        }
    }
    Some(converted)
}

/// R4437：竖排容器 contents unbox 扩展开关（进程级单读，R5346 教训——per-node
/// env::var 违 bench 热路径预算，R5108）。`ZW_CONTENTS_UNBOX_VERT=0` 回 R1043
/// 保守域：竖排容器下 contents 子不穿透，经 R3848 虚拟盒臂建为**无子匿名叶**
///（元素子树整体丢弃病理——探针 2026-12-05 p{vrl}>c{contents}(d1..d3) 实证
/// c w=0 无子、d1..d3 盒树缺席；chrome oracle /tmp/zw-oracle4437/ contents
/// 透明 C 0×0、D 值与 R4435 案 A 逐位同）。
pub(crate) fn contents_unbox_vert_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ZW_CONTENTS_UNBOX_VERT").as_deref() != Ok("0"))
}

/// R3847：block 流容器对 `display: contents` 子元素的「穿透（unbox）」判定——
/// tree 侧 `build_subtree`（tree.rs collect_block_flow_items）、IFC 侧
/// `collect_inline_items`、paint 侧 `has_direct_paintable_text` 三处共用同一谓词，
/// 保证「contents 元素有无自己的盒」与「容器 IFC 是否收集其子级内容」判定一致，
/// 防双绘（R3846 试验教训：tree gate ON 时 IFC 也递归 → 同一文本两处渲染）。
///
/// 谓词 = 容器无**非空白直接文本子** 且 非 R109 mixed（inline 含 block 子 / block 容器
/// 文本+块混排）。R109 mixed 时 inline_block_split 层旧已跳过 contents（提升的块子不在
/// 拆分序列），穿透反而丢子。R4437 起竖排容器随 [`contents_unbox_vert_enabled`]
/// 扩展穿透（chrome contents 语义与书写模式无关，css-display-3 §2.3）；扩展前
/// vertical 域维持 R1043 旧行为。
pub fn block_flow_contents_unbox_on(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    container_id: NodeId,
) -> bool {
    use zero_style_system::property::types::WritingModeValue;
    if !contents_unbox_vert_enabled()
        && styles.get(&container_id).is_some_and(|s| {
            matches!(
                s.writing_mode,
                WritingModeValue::VerticalRl | WritingModeValue::VerticalLr
            )
        })
    {
        return false;
    }
    let has_direct_text_child = doc.child_nodes(container_id).iter().any(|&c| {
        doc.get(c).is_some_and(|n| {
            // R5226：与上方 block_container_has_mixed_content 的文本口径同源（nbsp =
            // preserved 内容）——R3847 要求 tree/IFC/paint 三处「容器有无文本」判定
            // 一致（paint 侧 R5055 已修），分叉 = 双绘或丢绘。
            matches!(
                &n.kind,
                NodeKind::Text(t) if crate::inline::has_preserved_content(&t.content)
            )
        })
    });
    if has_direct_text_child {
        return false;
    }
    !(inline_has_block_child(doc, styles, container_id) || block_container_has_mixed_content(doc, styles, container_id))
}

/// 诊断：遍历布局树，对 R109 触发元素（inline 含 block 子元素）打印其拆分片段。
/// **仅 eprintln，不改变任何布局状态**。env `R109_DBG=1` 启用。
pub(crate) fn debug_dump_inline_block_splits(
    root: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    fn walk(b: &LayoutBox, doc: &Document, styles: &HashMap<NodeId, ComputedStyle>) {
        if let Some(id) = b.node_id
            && let Some(segs) = compute_inline_block_split(doc, styles, id)
        {
            let summary: Vec<String> = segs
                .iter()
                .map(|s| match s {
                    InlineBlockSegment::Inline { item_node_ids } => {
                        format!("Inline({} items)", item_node_ids.len())
                    }
                    InlineBlockSegment::Block { node_id } => {
                        format!("Block(node={:?})", node_id)
                    }
                })
                .collect();
            eprintln!("R109_DBG: inline node={:?} split = [{}]", id, summary.join(", "));
        }
        for c in &b.children {
            walk(c, doc, styles);
        }
    }
    walk(root, doc, styles);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 在 DOM 树中按 id 属性查找元素 NodeId。
    fn find_node_by_id(id: &str, doc: &Document, node: NodeId) -> Option<NodeId> {
        if let Some(n) = doc.get(node)
            && let NodeKind::Element(e) = &n.kind
            && e.get_attribute("id").as_deref() == Some(id)
        {
            return Some(node);
        }
        for &c in &doc.get(node).map(|n| n.children.clone()).unwrap_or_default() {
            if let Some(found) = find_node_by_id(id, doc, c) {
                return Some(found);
            }
        }
        None
    }

    /// 解析 HTML、计算样式、定位目标元素，返回其拆分片段（若有）。
    fn split_for(html: &str, target_id: &str) -> Option<Vec<InlineBlockSegment>> {
        let doc = zero_dom::parse_html(html);
        let mut sys = zero_style_system::StyleSystem::new();
        sys.set_viewport(800.0, 600.0);
        let styles = sys.compute_styles(&doc, &[]);
        let root = doc.root();
        let target = find_node_by_id(target_id, &doc, root)?;
        compute_inline_block_split(&doc, &styles, target)
    }

    #[test]
    fn test_single_block_child_splits_three_ways() {
        // inline-box-001 结构：inline #div1 含 "First line" + block div + "Last line"。
        let html = r#"<html><body>
          <div id="div1" style="display:inline">
            First line
            <div>Filler Text</div>
            Last line
          </div>
        </body></html>"#;
        let segs = split_for(html, "div1").expect("inline with block child should split");
        // 期望 3 片段：Inline(2 items: text+text), Block, 但实际 text 节点数取决于 DOM 解析
        // 至少应含一个 Block 片段 + 前后各一个 Inline 片段。
        let block_count = segs
            .iter()
            .filter(|s| matches!(s, InlineBlockSegment::Block { .. }))
            .count();
        assert_eq!(block_count, 1, "expected exactly 1 block segment, got {:?}", segs);
        // 第一个片段应是 Inline（First line 文本），最后一个也应是 Inline（Last line 文本）
        assert!(
            matches!(segs.first(), Some(InlineBlockSegment::Inline { .. })),
            "first segment should be Inline, got {:?}",
            segs.first()
        );
        assert!(
            matches!(segs.last(), Some(InlineBlockSegment::Inline { .. })),
            "last segment should be Inline, got {:?}",
            segs.last()
        );
        // 中间片段应是 Block
        assert!(
            matches!(segs.get(1), Some(InlineBlockSegment::Block { .. })),
            "middle segment should be Block, got {:?}",
            segs.get(1)
        );
    }

    #[test]
    fn test_pure_inline_no_split() {
        // 无 block 子元素的 inline 不拆分。
        let html = r#"<html><body>
          <div id="s" style="display:inline">just text <span>more</span></div>
        </body></html>"#;
        assert!(split_for(html, "s").is_none(), "pure inline should not split");
    }

    #[test]
    fn test_block_container_not_triggered() {
        // block 元素（非 inline）不触发 R109 拆分（即使含 block 子元素）。
        let html = r#"<html><body>
          <div id="b" style="display:block"><div>child</div></div>
        </body></html>"#;
        assert!(
            split_for(html, "b").is_none(),
            "block container should not trigger R109"
        );
    }

    #[test]
    fn test_leading_block_no_empty_inline() {
        // block 子元素在首位时，不应产生空前导 Inline 片段。
        let html = r#"<html><body>
          <div id="i" style="display:inline"><div>block first</div>trailing text</div>
        </body></html>"#;
        let segs = split_for(html, "i").expect("should split");
        // 首片段应是 Block（非空 Inline）
        assert!(
            matches!(segs.first(), Some(InlineBlockSegment::Block { .. })),
            "leading block should produce Block as first segment, got {:?}",
            segs.first()
        );
        assert_eq!(segs.len(), 2, "expected Block + trailing Inline, got {:?}", segs);
    }

    #[test]
    fn test_out_of_flow_child_does_not_trigger_split() {
        // CSS2 §9.2.1.1：out-of-flow（abspos/fixed/float）子元素不触发 inline 拆分。
        // <span>text<div abs>abs</div>more</span> 不应被拆分（修复 position-absolute-in-inline 回归）。
        let html = r#"<html><body>
          <div id="s" style="display:inline">
            before
            <div style="position:absolute">abs</div>
            <div style="float:left">flt</div>
            after
          </div>
        </body></html>"#;
        assert!(
            split_for(html, "s").is_none(),
            "out-of-flow-only children must not trigger R109 split"
        );
    }

    #[test]
    fn test_in_flow_block_alongside_out_of_flow_still_splits() {
        // 混合：in-flow block + abspos。in-flow block 触发拆分；abspos 归入 inline 片段。
        let html = r#"<html><body>
          <div id="s" style="display:inline">
            text
            <div>in-flow block</div>
            <div style="position:absolute">abs</div>
          </div>
        </body></html>"#;
        let segs = split_for(html, "s").expect("in-flow block should trigger split");
        let block_count = segs
            .iter()
            .filter(|s| matches!(s, InlineBlockSegment::Block { .. }))
            .count();
        // 只 in-flow block 发出 Block 片段；abspos 不发（归入 Inline 片段）
        assert_eq!(
            block_count, 1,
            "only in-flow block should emit Block segment, got {:?}",
            segs
        );
    }

    // ── block container mixed content tests ──

    /// 解析 HTML 并检测 block 容器是否含混合内容。
    fn has_mixed(html: &str, target_id: &str) -> bool {
        let doc = zero_dom::parse_html(html);
        let mut sys = zero_style_system::StyleSystem::new();
        sys.set_viewport(800.0, 600.0);
        let styles = sys.compute_styles(&doc, &[]);
        let root = doc.root();
        let target = find_node_by_id(target_id, &doc, root).expect("target not found");
        block_container_has_mixed_content(&doc, &styles, target)
    }

    /// 解析 HTML 并获取 block 容器的匿名块拆分片段。
    fn split_block(html: &str, target_id: &str) -> Option<Vec<InlineBlockSegment>> {
        let doc = zero_dom::parse_html(html);
        let mut sys = zero_style_system::StyleSystem::new();
        sys.set_viewport(800.0, 600.0);
        let styles = sys.compute_styles(&doc, &[]);
        let root = doc.root();
        let target = find_node_by_id(target_id, &doc, root)?;
        compute_block_container_split(&doc, &styles, target)
    }

    #[test]
    fn test_block_container_mixed_content_detected() {
        // margin-collapse-101 模式：div.b 含 div.red (block) + "B" (text)
        let html = r#"<html><body>
          <div id="b"><div></div>B</div>
        </body></html>"#;
        assert!(
            has_mixed(html, "b"),
            "block with block child + text should detect mixed"
        );
    }

    #[test]
    fn test_block_container_only_block_not_mixed() {
        // 纯 block 子元素——无混合内容
        let html = r#"<html><body>
          <div id="b"><div>A</div><div>B</div></div>
        </body></html>"#;
        assert!(
            !has_mixed(html, "b"),
            "block with only block children should not be mixed"
        );
    }

    #[test]
    fn test_block_container_only_text_not_mixed() {
        // 纯文本子元素——无混合内容
        let html = r#"<html><body>
          <div id="b">Hello World</div>
        </body></html>"#;
        assert!(!has_mixed(html, "b"), "block with only text should not be mixed");
    }

    #[test]
    fn test_block_container_whitespace_only_not_mixed() {
        // 空白文本不算 inline 内容
        let html = r#"<html><body>
          <div id="b">
            <div>X</div>
          </div>
        </body></html>"#;
        assert!(
            !has_mixed(html, "b"),
            "whitespace-only text + block should not trigger mixed"
        );
    }

    #[test]
    fn test_block_container_inline_element_and_block_mixed() {
        // R4489：inline **元素**子 + block 子混排（无裸文本子）也是混合内容
        //（§9.2.1.1 runs of inline-level boxes）——insert-inline-in-blocks-n-inlines-*
        // 形态：span 元素子夹 block 子，文本子全为空白。
        let html = r#"<html><body>
          <div id="b"><span>a</span>
          <span>b</span><div>block</div><span>c</span></div>
        </body></html>"#;
        assert!(
            has_mixed(html, "b"),
            "inline element + block children (whitespace text only) should detect mixed"
        );
        // 拆分应产出 2 个 Inline 片段（[span,span,ws] / [span]）+ 1 个 Block 片段。
        let segs = split_block(html, "b").expect("mixed block should split");
        let block_count = segs
            .iter()
            .filter(|s| matches!(s, InlineBlockSegment::Block { .. }))
            .count();
        let inline_count = segs
            .iter()
            .filter(|s| matches!(s, InlineBlockSegment::Inline { .. }))
            .count();
        assert_eq!(block_count, 1, "expected exactly 1 block segment");
        assert_eq!(inline_count, 2, "expected exactly 2 inline segments");
    }

    #[test]
    fn test_block_container_mixed_splits_correctly() {
        // div.b 含 div.red (block) + "B" (text) → 应产出一个 Inline + 一个 Block 片段
        let html = r#"<html><body>
          <div id="b"><div class="red"></div>B</div>
        </body></html>"#;
        let segs = split_block(html, "b").expect("mixed block should split");
        let block_count = segs
            .iter()
            .filter(|s| matches!(s, InlineBlockSegment::Block { .. }))
            .count();
        assert_eq!(block_count, 1, "expected exactly 1 block segment");
        let inline_count = segs
            .iter()
            .filter(|s| matches!(s, InlineBlockSegment::Inline { .. }))
            .count();
        assert_eq!(inline_count, 1, "expected exactly 1 inline segment ('B' text)");
    }

    #[test]
    fn test_block_container_out_of_flow_ignored() {
        // abspos 子元素不触发混合检测——OOF 盒不参与正常流，inline 内容维持容器
        // 自身 IFC（§9.2.1.1 匿名块只为 in-flow block-level 盒生成；chromium 探针
        // inline-non-replaced-height-002/all-prop-002 实证拆分会扰动行盒宿主几何
        // 与绘制层序）。OOF 垂直静态位由 abspos.rs R5227 行底锚 pass 收口。
        let html = r#"<html><body>
          <div id="b">text<div style="position:absolute">abs</div></div>
          <div id="b2"><div style="position:absolute">abs</div></div>
        </body></html>"#;
        assert!(
            !has_mixed(html, "b"),
            "out-of-flow child should not trigger mixed detection"
        );
        assert!(!has_mixed(html, "b2"), "OOF-only container should not be mixed");
    }

    #[test]
    fn test_is_whitespace_only_segment() {
        // 空白文本 → whitespace-only
        let doc = zero_dom::parse_html("<html><body><div>  </div></body></html>");
        let all_nodes: Vec<NodeId> = {
            let root = doc.root();
            let body = doc.child_nodes(root)[0];
            let div = doc.child_nodes(body)[0];
            doc.child_nodes(div)
        };
        // html5ever may or may not create separate text child nodes for div content.
        // If children exist, verify whitespace-only detection works.
        if !all_nodes.is_empty() {
            assert!(is_whitespace_only_inline_segment(&doc, &all_nodes));
        }

        // Non-whitespace text → verified via split_block test below
        // Element child → verified via split_block test below
    }

    #[test]
    fn test_ooflow_only_segment_becomes_block_segment() {
        // R4489 + R5227（p109 半径修订）：line-height-applies-to-008 形态——block
        // 容器拆分中 inset 全 auto 的 positioned abspos 子**不再**提升为独立 Block
        // 片段（github app-wrapper live 实证：[空白+positioned] 段提升后
        // whitespace-only Inline 子段被 tree 侧跳过、承载 positioned 子的匿名 IFC
        // 叶消失，后继块顶到容器顶盖住 fixed 头部）。positioned 子随段留 Inline 叶
        // （可折叠空白塌穿、不占流空间——「不生成占流空间匿名块」语义不变；008 页
        // div3 显式 top 的提升语义由下方 explicit-top 测试钉住）。
        let html = r#"<html><body>
          <div id="b">
            <div class="box">a</div>
            <span style="line-height:1in">x</span>
            <div class="box">c</div>
            <div id="abs" style="position:absolute">z</div>
          </div>
        </body></html>"#;
        let segs = split_block(html, "b").expect("should split");
        let block_count = segs
            .iter()
            .filter(|s| matches!(s, InlineBlockSegment::Block { .. }))
            .count();
        assert_eq!(
            block_count, 2,
            "only in-flow blocks lift; auto-inset abs must stay in the Inline segment, got {:?}",
            segs
        );
        let last = segs.last().expect("should have trailing segment");
        assert!(
            matches!(last, InlineBlockSegment::Inline { .. }),
            "trailing [ws+abs] segment should stay Inline (abs hosted in the IFC leaf), got {last:?}"
        );
    }

    #[test]
    fn test_explicit_top_positioned_still_lifts() {
        // fix4 边界：显式 top 的 positioned OOF 不触发保守（008 div3 top:0 依赖
        // 提升语义；与 engine/abspos.rs auto-inset 门同源——inset 非全 auto 的盒
        // 静态位不依赖在流位置）。
        let html = r#"<html><body>
          <div id="b">
            <div class="box">a</div>
            &nbsp;
            <div id="abs1" style="position:absolute; top:0">p</div>
          </div>
        </body></html>"#;
        let segs = split_block(html, "b").expect("should split");
        let block_count = segs
            .iter()
            .filter(|s| matches!(s, InlineBlockSegment::Block { .. }))
            .count();
        assert_eq!(
            block_count, 2,
            "explicit-top positioned abs must still lift to its own Block segment, got {:?}",
            segs
        );
    }

    #[test]
    fn test_multi_oof_segment_stays_inline() {
        // inset 全 auto 的 positioned OOF（absolute/fixed）段保守维持整段 Inline
        // （github app-wrapper 锚形 [空白 + positioned]）——逐个提升会把段拆成
        // whitespace-only Inline 子段 + 独立 Block 段，承载 positioned 子的匿名
        // IFC 叶被 tree 侧跳过拆掉，后继块顶到容器顶盖住 fixed 头部（live 实证）。
        let html = r#"<html><body>
          <div id="b">
            <div class="box">a</div>
            &nbsp;
            <div id="abs1" style="position:absolute">p</div>
            <div id="fix1" style="position:fixed">q</div>
          </div>
        </body></html>"#;
        let segs = split_block(html, "b").expect("should split");
        let block_count = segs
            .iter()
            .filter(|s| matches!(s, InlineBlockSegment::Block { .. }))
            .count();
        assert_eq!(
            block_count, 1,
            "multi-OOF auto-inset inline segment must stay Inline (only .box lifts), got {:?}",
            segs
        );
    }

    #[test]
    fn test_single_positioned_oof_segment_stays_inline() {
        // 边界对照：恰好一个 positioned OOF 也保守维持 Inline（github app-wrapper
        // 真实段即 [空白+1×absolute portal]，单 OOF 提升同样拆掉叶）。
        let html = r#"<html><body>
          <div id="b">
            <div class="box">a</div>
            &nbsp;
            <div id="abs1" style="position:absolute">p</div>
          </div>
        </body></html>"#;
        let segs = split_block(html, "b").expect("should split");
        let block_count = segs
            .iter()
            .filter(|s| matches!(s, InlineBlockSegment::Block { .. }))
            .count();
        assert_eq!(
            block_count, 1,
            "single auto-inset positioned OOF segment should stay Inline (only .box lifts), got {:?}",
            segs
        );
    }

    #[test]
    fn test_multi_float_oof_segment_still_lifts() {
        // float OOF 不计入 positioned 保守触发（R5227 逐个提升语义保留）——
        // block-in-inline-margin-collapses-through-multiple-floats 锚形：float 留在
        // whitespace-only IFC 会改变 margin 穿透几何，基线行为是逐个提升。
        let html = r#"<html><body>
          <div id="b">
            <div class="box">a</div>
            &nbsp;
            <div style="float:left">p</div>
            <div style="float:right">q</div>
          </div>
        </body></html>"#;
        let segs = split_block(html, "b").expect("should split");
        let block_count = segs
            .iter()
            .filter(|s| matches!(s, InlineBlockSegment::Block { .. }))
            .count();
        assert_eq!(
            block_count, 3,
            "floats should keep lifting individually (box + float-a + float-b), got {:?}",
            segs
        );
    }

    #[test]
    fn test_pure_block_carrier_with_deep_oof_descendant_promotes() {
        // p109（github marketing header 塌零最小形）：纯块载体的 OOF 后代深藏于
        // in-flow 块子树内——直属 OOF 子已在元素循环 return false，能到子树检查的
        // OOF 必随整块提升搬运，包含块/静态位锚不丢，不阻断升格。旧守卫拒升格使
        // 载体落 Inline 片段空匿名块，fixed header 整子树无盒（h=0）。
        let html = r#"<html><body>
          <div id="b">
            <x-p><div id="c1"></div></x-p>
            <x-p><div id="c2"><header style="position:fixed">bar</header></div></x-p>
          </div>
        </body></html>"#;
        let segs = split_block(html, "b").expect("should split");
        let blocks: Vec<_> = segs
            .iter()
            .filter_map(|s| match s {
                InlineBlockSegment::Block { node_id } => Some(*node_id),
                _ => None,
            })
            .collect();
        assert_eq!(
            blocks.len(),
            2,
            "both carriers' block children should lift, got {:?}",
            segs
        );
        // c2（含 fixed 后代）必须在块段里（而非 Inline 片段空匿名块）。
        let doc = zero_dom::parse_html(html);
        let c2 = find_node_by_id("c2", &doc, doc.root()).expect("c2");
        assert!(
            blocks.contains(&c2),
            "c2 must lift as Block segment despite fixed descendant, got {:?}",
            segs
        );
    }

    #[test]
    fn test_carrier_cb_anchor_properties_stay_conservative() {
        // DF-1（非作者复核收口新放开窄组合）：载体自身建 CB（perspective 非 0，
        // abspos.rs creates_cb_for_abspos_descendants 同源）或 sticky 定位时，
        // 深藏 abspos/fixed 的包含块锚依赖载体自身盒——升格丢盒即丢锚，
        // 必须保守维持旧路径（不升格）。
        for attr in ["style=\"perspective:100px\"", "style=\"position:sticky;top:0\""] {
            let html = format!(
                r#"<html><body>
                  <div id="b">
                    <x-p {a}><div id="c2"><header style="position:fixed">bar</header></div></x-p>
                  </div>
                </body></html>"#,
                a = attr
            );
            // 保守路径两种形态都合法：整段 Inline（Some）或无有效拆分（None，
            // 纯 inline 口径）——共同点是没有任何 Block 段（即未升格）。
            let segs = split_block(&html, "b");
            let has_block = segs
                .as_ref()
                .is_some_and(|s| s.iter().any(|s| matches!(s, InlineBlockSegment::Block { .. })));
            assert!(!has_block, "carrier with {attr} must NOT promote, got {segs:?}");
        }
    }
}
