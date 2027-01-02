//! 绝对/固定定位后处理（abspos post-processing）。
//!
//! R831 从 `engine.rs` 抽出（2000 行规则）：5 个自包含的定位后处理函数，
//! 在 taffy 布局完成后对 `position: absolute/fixed` 元素的 LayoutBox 树做坐标修正
//!（fixed→视口相对、absolute 百分比→视口、abspos 根 CB 解析等）。零私有 helper
//! 依赖（仅用 LayoutBox + LengthValue），经 engine.rs 的 `use abspos::*` 调用
//!（18 处 call site 不变）。纯移动，零行为变化。

use std::collections::HashMap;
use std::sync::LazyLock;

use zero_css_parser::values::{AlignmentValue, LengthValue};
use zero_dom::NodeId;
use zero_style_system::ComputedStyle;
use zero_style_system::property::types::JustifySelfValue;

use crate::types::{GridGapGeometry, LayoutBox};

use super::postprocess::abspos_spec_cb_ctx;

/// R5465 kill-switch：abspos inset calc() 百分比基准求值（`ZW_ABSPOS_CALC_INSET=0`
/// 回退塌缩旧行为）。LazyLock 进程级读一次（递归 pass 热路径不逐节点读 env）。
static CALC_INSET_ENABLED: LazyLock<bool> =
    LazyLock::new(|| std::env::var("ZW_ABSPOS_CALC_INSET").as_deref() != Ok("0"));

/// R1227：abspos/fixed 百分比尺寸（`width`/`height: %`）按 CB 重解析为 border-box +
/// content 一对值。
///
/// `LayoutBox.width`/`height` 是 **border-box**（taffy `layout.size` 语义，见
/// engine.rs extract_layout）。CSS `width:%` 对 content-box 指 **content**、对
/// border-box 指 **border-box**。故 content-box 须 `border-box = content + border`，
/// border-box 直接用。`content_*` 同步重算防 taffy 按「错误 CB」（静态父）解析后陈旧。
///
/// 修 abspos-containing-block-initial-009e/009f（body abspos `width:50%` + `border:10px`
/// 旧渲 border-box 400 而非 420——旧代码把 `%` 当 border-box 丢 border 调整）。
fn resolve_abspos_pct(
    pct: f32,
    cb_size: f32,
    border_a: f32,
    border_b: f32,
    padding_a: f32,
    padding_b: f32,
    is_border_box: bool,
) -> (f32, f32) {
    let resolved = pct / 100.0 * cb_size;
    let border_box = if is_border_box {
        resolved
    } else {
        resolved + border_a + border_b
    };
    let content = (border_box - border_a - border_b - padding_a - padding_b).max(0.0);
    (border_box, content)
}

/// R5376（CSS2 §10.3.7 约束方程 margin 侧）：`left`/`width`/`right` 全 definite 时，
/// auto margin-left 按方程求解——单 auto（ml）解 `ml = CB − left − right − mr − bb`；
/// 双 auto（ml+mr）均分 `slack/2`，负 slack → ltr 侧 ml=0（右缘吸收，既有口径）。
/// 返回 None = 不入臂，调用方回退「auto/百分比 margin 当 0」旧口径：
/// - `width:auto`（§10.3.7 shrink-to-fit 臂未实现，方程基准不稳）；
/// - `right:auto`（右缘吸收域，ml 与 x 无关）；
/// - ml 本身非 auto（definite margin 走既有口径）。
///
/// driving：abspos-non-replaced-width-margin-000「only ml auto」组（53 应 496——
/// auto 当 0 落过约束左锚）。`child.width` 为 border-box（模块头注），即方程的
/// width+border+padding 项。
/// R5378（CSS2 §10.3.8）：replaced 的 `width:auto` used width = 内在宽（taffy 已实测
/// 到 `child.width`）——方程基准 definite，非 shrink-to-fit 域；非 replaced 维持 None。
fn solved_auto_margin_left(style: &ComputedStyle, cb_width: f32, left_px: f32, child: &LayoutBox) -> Option<f32> {
    use zero_css_parser::values::LengthValue;
    if !matches!(style.margin_left, LengthValue::Auto)
        || (matches!(style.width, LengthValue::Auto) && !child.is_replaced)
    {
        return None;
    }
    let right_px = resolve_abspos_calc_inset(&style.right, &style.font_size, cb_width, cb_width, 0.0)?;
    let mr_px = resolve_abspos_real_length(&style.margin_right, &style.font_size, cb_width, 0.0).unwrap_or(0.0);
    let slack = cb_width - left_px - right_px - mr_px - child.width;
    if matches!(style.margin_right, LengthValue::Auto) {
        Some(if slack >= 0.0 { slack / 2.0 } else { 0.0 })
    } else {
        Some(slack)
    }
}

/// R5377（CSS2 §10.3.7 过约束臂）：rtl CB 的「nothing-auto」组（left/margins/width/
/// right 全 definite）与「双 auto margin 负 slack」组——方程不可满足 → 忽略 `left`、
/// 按 right 边锚定：盒 border 缘 x（相对 CB 原点）= `CB − right − mr − 盒宽`（ltr 忽略
/// `right` = 既有恒左锚口径）。auto margin 被方程精确解的组（R5376 单 auto、双 auto 正
/// slack）方程成立，不属过约束 → None 维持左锚。taffy 直挂同语义（R5372 直挂 rtl 双锚
/// pin 470 对齐）。`child.width` 为 border-box（模块头注）。
/// INSETS-V3（css-position-3 §abspos-non-replaced width:auto 解负形）：width:auto 非
/// replaced 时方程解 width 负、钳 0 后定和≠CB → 同属过约束选边；正/零 slack 维持左锚
///（inset-stretch 域）。driving：getComputedStyle-insets-absolute/fixed rtl 变体
///「Percentages absolutize the computed value when overconstrained」（四边 100%）。
/// R5378（CSS2 §10.3.8）：replaced 的 `width:auto` used width = 内在宽（taffy 已实测
/// 到 `child.width`）——全 definite inset 下方程过约束照常选边；非 replaced 维持
/// inset-stretch 域 None（driving：abspos-replaced-width-margin-000 adir 组）。
fn rtl_overconstrained_right_anchor(
    style: &ComputedStyle,
    cb_width: f32,
    left_px: f32,
    child: &LayoutBox,
) -> Option<f32> {
    use zero_css_parser::values::LengthValue;
    if matches!(style.width, LengthValue::Auto) && !child.is_replaced {
        // width:auto 非 replaced：方程解 width = CB−left−margins−right，负解钳 0 后
        // 三件定和≠CB → 过约束（css-position-3 §abspos-non-replaced），rtl CB 忽略
        // left 按 right 锚（盒右缘 = CB−right−mr；width 取 stretch 臂实际值——
        // x+w 恒 = CB−right−mr 保 right used 正确）。正/零 slack 方程成立维持左锚
        //（inset-stretch 域既有口径）。
        let right_px = resolve_abspos_inset_px(&style.right, &style.font_size, cb_width, cb_width, 0.0)?;
        let ml_px = resolve_abspos_real_length(&style.margin_left, &style.font_size, cb_width, 0.0).unwrap_or(0.0);
        let mr_px = resolve_abspos_real_length(&style.margin_right, &style.font_size, cb_width, 0.0).unwrap_or(0.0);
        if cb_width - left_px - ml_px - mr_px - right_px < 0.0 {
            return Some(cb_width - right_px - mr_px - child.width);
        }
        return None;
    }
    let right_px = resolve_abspos_calc_inset(&style.right, &style.font_size, cb_width, cb_width, 0.0)?;
    let ml_auto = matches!(style.margin_left, LengthValue::Auto);
    let mr_auto = matches!(style.margin_right, LengthValue::Auto);
    // 过约束组：双 definite margin（方程由 left 侧硬凑）；双 auto 负 slack（归零后仍
    // 不可满足）。单 auto 已被 R5376 精确解 → 不入臂。
    let over_constrained = if ml_auto && mr_auto {
        cb_width - left_px - right_px - child.width < 0.0
    } else {
        !ml_auto && !mr_auto
    };
    if !over_constrained {
        return None;
    }
    let mr_px = resolve_abspos_real_length(&style.margin_right, &style.font_size, cb_width, 0.0).unwrap_or(0.0);
    Some(cb_width - right_px - mr_px - child.width)
}

pub(super) fn resolve_abspos_real_length(
    value: &zero_css_parser::values::LengthValue,
    font_size: &zero_css_parser::values::LengthValue,
    viewport_width: f32,
    viewport_height: f32,
) -> Option<f32> {
    use zero_css_parser::values::LengthValue;
    match value {
        LengthValue::Auto
        | LengthValue::Percentage(_)
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::FitContent(_) => None,
        other => {
            let font_size_px = zero_style_system::computed::resolve_length(
                font_size,
                16.0,
                Some(viewport_width as f64),
                Some(viewport_height as f64),
            );
            Some(zero_style_system::computed::resolve_length(
                other,
                font_size_px,
                Some(viewport_width as f64),
                Some(viewport_height as f64),
            ) as f32)
        }
    }
}

/// R5465（CSS2 §10.1 ICB + css-values-4 calc 百分比基准）：abspos inset `calc()`
/// 含百分比时按 CB 对应轴尺寸求值。旧路径 `resolve_length` 构造 CalcContext 无
/// `parent_length` 基准 → calc 内百分比不可解析 → 整式塌缩 `unwrap_or(0.0)`
///（sizing-orthog-htb-in-vrl-007 ref 臂 `left: calc(100% - 136px - 400px - 136px)`
/// 落 x=0 而非 128；`max-width: calc(50% + 10px)` 同病塌缩为 0 触发错误钳制）。
/// 计算值阶段转换器对含 % calc 保留信号不解析（style-system converter 的
/// `Calc if calc_contains_percentage` 臂），布局侧按已知 CB 基准消费——本 helper
/// 即该消费点。`basis` = 调用方按属性轴传入的 CB 尺寸（水平 inset → CB 宽、
/// 垂直 inset → CB 高；CSS2 §10.1 viewport-CB 时即视口对应轴）。非 Calc 值与
/// kill-switch `ZW_ABSPOS_CALC_INSET=0` 回退走 `resolve_abspos_real_length` 旧口径。
fn resolve_abspos_calc_inset(
    value: &zero_css_parser::values::LengthValue,
    font_size: &zero_css_parser::values::LengthValue,
    basis: f32,
    viewport_width: f32,
    viewport_height: f32,
) -> Option<f32> {
    use zero_css_parser::values::{CalcContext, LengthValue};
    let LengthValue::Calc(expr) = value else {
        return resolve_abspos_real_length(value, font_size, viewport_width, viewport_height);
    };
    if !*CALC_INSET_ENABLED {
        return resolve_abspos_real_length(value, font_size, viewport_width, viewport_height);
    }
    let font_size_px = zero_style_system::computed::resolve_length(
        font_size,
        zero_style_system::computed::ROOT_FONT_SIZE,
        Some(viewport_width as f64),
        Some(viewport_height as f64),
    );
    let ctx = CalcContext {
        parent_length: Some(basis as f64),
        font_size: Some(font_size_px),
        root_font_size: Some(zero_style_system::computed::ROOT_FONT_SIZE),
        viewport_width: Some(viewport_width as f64),
        viewport_height: Some(viewport_height as f64),
        ..Default::default()
    };
    zero_css_parser::values::eval_calc_with_context(expr, &ctx).map(|v| v as f32)
}

/// stretch 臂 inset 统一解析（Px|Calc|Percentage→Some(px)）：Percentage 按 `basis`
///（CB 对应轴尺寸）解析，Calc/%-calc 委托 [`resolve_abspos_calc_inset`]（R5465 同
/// parent_length 基）。CSS2 §10.3.7/§10.6.4：auto 尺寸 + 双侧 definite inset 的
/// stretch 中，% inset 的 definite 性与 px 同权（cb − top − bottom）。
/// https://drafts.csswg.org/css2/#abs-pos-len-width
fn resolve_abspos_inset_px(
    value: &zero_css_parser::values::LengthValue,
    font_size: &zero_css_parser::values::LengthValue,
    basis: f32,
    viewport_width: f32,
    viewport_height: f32,
) -> Option<f32> {
    if let zero_css_parser::values::LengthValue::Percentage(p) = value {
        return Some(*p as f32 / 100.0 * basis);
    }
    resolve_abspos_calc_inset(value, font_size, basis, viewport_width, viewport_height)
}

/// R4122（csswg #10544 + css-position-3）：本元素是否为 fixed 后代的 containment
/// 包含块——layout/paint containment（含 strict/content）使元素成为 absolute/fixed
/// 后代的包含块（R3902 同款谓词的 containment 臂）。**不含** container-type 隐含的
/// containment：csswg #10544 决议（driving: css-conditional/container-queries
/// no-layout-containment-fixedpos，测试标题「fixed elements should propagate from a
/// container-type subtree」）——container-type 查询容器**不**捕获 position:fixed 后代，
/// fixed 继续向上传播到下一个真实 containment 祖先。table 内部盒 / inline 排除臂与
/// R3902 is_abspos_cb 同表。
pub(super) fn is_fixed_cb_containment(s: &ComputedStyle) -> bool {
    (s.contain.has_layout() || s.contain.has_paint())
        && !matches!(
            s.display,
            zero_css_parser::values::DisplayValue::TableRow
                | zero_css_parser::values::DisplayValue::TableColumn
                | zero_css_parser::values::DisplayValue::TableColumnGroup
                | zero_css_parser::values::DisplayValue::TableRowGroup
                | zero_css_parser::values::DisplayValue::TableHeaderGroup
                | zero_css_parser::values::DisplayValue::TableFooterGroup
                | zero_css_parser::values::DisplayValue::Inline
                | zero_css_parser::values::DisplayValue::Contents
                | zero_css_parser::values::DisplayValue::None
        )
}

/// R4295（filter-effects-1 §3 / filter-effects-2 #BackdropFilterProperty / CSS Transforms
/// §3 / css-will-change §3）：非 none 的 `filter`/`backdrop-filter`/`transform`/
/// `perspective`，及 will-change 提示这些属性，使元素成为 absolute/fixed 后代的包含块
///（同 positioned 祖先语义）。driving: backdrop-filter-containing-block（backdrop-filter
/// 容器捕获 fixed/absolute 子）、filter-cb-abspos-inline-001/002/003（filter/perspective
/// 的 inline span）、同测试 ref 页 will-change:transform。
pub(crate) fn creates_cb_for_abspos_descendants(s: &ComputedStyle) -> bool {
    !s.filter.is_empty()
        || !s.backdrop_filter.is_empty()
        || !matches!(s.transform, zero_css_parser::values::TransformValue::None)
        || !matches!(s.perspective, zero_css_parser::values::LengthValue::Px(0.0))
        || s.will_change.iter().any(|w| {
            matches!(
                w,
                zero_style_system::WillChangeValue::Custom(c)
                    if matches!(c.as_str(), "transform" | "perspective" | "filter" | "backdrop-filter")
            )
        })
}

/// fixed 后代 CB 判定（树遍历点用）：containment（R4122/csswg #10544）∪ 视觉 CB
///（R4295）。根元素检查点（engine.rs step 4/11.6 的 root_under_containment）保持
/// containment-only——filter-effects-1 §3 根元素例外（root 的 CB 本就是 ICB）。
pub(crate) fn is_fixed_cb_ancestor(s: &ComputedStyle) -> bool {
    is_fixed_cb_containment(s) || creates_cb_for_abspos_descendants(s)
}

/// 递归调整 fixed 定位元素的坐标为视口相对。
///
/// taffy 将 `position: fixed` 当作 `absolute` 处理，坐标是相对于包含块的。
/// 此函数在布局完成后遍历布局树，将 fixed 元素的坐标加上祖先累积偏移，
/// 使其变为相对于视口的绝对坐标。
///
/// R4122：`under_containment_cb` 沿树向下传递「祖先链上存在 containment 包含块」——
/// 其 CB 为该 containment 祖先而非视口（csswg #10544），本 pass 的「扣除祖先偏移 →
/// 视口相对」改写不得触达（box.x/y 保留树相对坐标，由 paint 链正常累加得 CB 内位置），
/// 且偏移累积不再归零（fixed 在页面空间内的子树照常从其位置累加）。
pub(super) fn adjust_fixed_to_viewport(
    box_node: &mut LayoutBox,
    parent_offset_x: f32,
    parent_offset_y: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
    under_containment_cb: bool,
) {
    let gated = under_containment_cb && box_node.is_fixed;
    if box_node.is_fixed && !gated {
        // R324：fixed 元素须视口相对。taffy 0.7 把 fixed 当 absolute 处理（containing
        // block = 最近 positioned 祖先），故 box.x/y 编码的是相对该祖先的 left/top。
        // 视口相对 = 同一 left/top 数值但相对视口 → 需从累积祖先偏移中【扣除】
        //（而非旧实现的「加上」——旧实现仅在 parent_offset==0 时碰巧正确，对有偏移
        // positioned 祖先的 fixed 会 over-correct，如 fixed-inside-relative-ancestor）。
        // R1874：四 inset 全 auto 的 fixed，位置应为静态位置（§10.3.7/§10.6.4），
        // taffy 已置其于静态坐标（视口正确），扣除祖先偏移反将其误移到 (0,0)，故跳过。
        // R2084 dim-aware：per-dim 判定（旧单一 fixed_insets_all_auto 过粗）。仅当该维有
        // explicit inset（即 !fixed_{x,y}_insets_all_auto）才扣该维偏移；该维全 auto 的
        // fixed 静态位置已是视口正确，扣除会误零化（partial-auto 如 top:auto+left:10px：
        // x 维 left explicit→扣 x✓，y 维 top/bottom 全 auto→不扣 y✓，保静态 y）。
        if !box_node.fixed_x_insets_all_auto {
            box_node.x -= parent_offset_x;
        }
        if !box_node.fixed_y_insets_all_auto {
            box_node.y -= parent_offset_y;
        }
    }

    let offset_x = if box_node.is_fixed && !gated {
        0.0
    } else {
        parent_offset_x + box_node.x
    };
    let offset_y = if box_node.is_fixed && !gated {
        0.0
    } else {
        parent_offset_y + box_node.y
    };

    for child in &mut box_node.children {
        let child_under = under_containment_cb
            || child
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(is_fixed_cb_ancestor);
        adjust_fixed_to_viewport(child, offset_x, offset_y, styles, child_under);
    }
}

/// CSS Position 3 §staticpos-rect：top-layer 盒（显示中 popover / 模态 dialog /
/// `overlay: auto`）的静态位置矩形为初始包含块（ICB，即视口），而非其 DOM 流内位置。
///
/// 在所有流内与垂直书写模式重定位 pass（含 `apply_vertical_block_flow`）之后运行，
/// 按 `:root` 的 `writing-mode` / `writing_mode_sideways_lr` / `direction` 确定 ICB 的
/// `(block-start, inline-start)` 角，仅对 `is_fixed` 且对应轴 inset 全为 `auto` 的
/// top-layer 盒写入视口相对静态坐标。
///
/// https://drafts.csswg.org/css-position-3/#staticpos-rect
pub(super) fn adjust_top_layer_icb_static_position(
    root: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    viewport_width: f32,
    viewport_height: f32,
) {
    use zero_style_system::WritingModeValue;
    use zero_style_system::property::types::{DirectionValue, OverlayValue};

    // 确定 ICB 书写模式与方向（取根元素 `:root` 的计算样式）。
    let root_style = root.node_id.and_then(|id| styles.get(&id));
    let (wm, sideways_lr, is_rtl) = root_style.map_or((WritingModeValue::HorizontalTb, false, false), |s| {
        (
            s.writing_mode.clone(),
            s.writing_mode_sideways_lr,
            matches!(s.direction, DirectionValue::Rtl),
        )
    });

    // 按 CSS Writing Modes 4 物理映射求 ICB 的 (block-start, inline-start) 物理角：
    // - horizontal-tb: block-start=top, inline-start=left(ltr)/right(rtl)
    // - vertical-rl / sideways-rl: block-start=right, inline-start=top(ltr)/bottom(rtl)
    // - vertical-lr: block-start=left, inline-start=top(ltr)/bottom(rtl)
    // - sideways-lr: block-start=left, inline-start=bottom(ltr)/top(rtl)
    let x_at_right = match wm {
        WritingModeValue::HorizontalTb => is_rtl,
        WritingModeValue::VerticalRl => true,
        WritingModeValue::VerticalLr => false,
    };
    let y_at_bottom = match wm {
        WritingModeValue::HorizontalTb => false,
        WritingModeValue::VerticalRl => is_rtl,
        WritingModeValue::VerticalLr => {
            if sideways_lr {
                !is_rtl
            } else {
                is_rtl
            }
        }
    };

    struct IcbStaticCtx<'a> {
        doc: &'a zero_dom::Document,
        styles: &'a HashMap<NodeId, ComputedStyle>,
        viewport_width: f32,
        viewport_height: f32,
        x_at_right: bool,
        y_at_bottom: bool,
    }

    fn walk(box_node: &mut LayoutBox, parent_content_x: f32, parent_content_y: f32, ctx: &IcbStaticCtx<'_>) {
        let is_top_layer = box_node.is_fixed
            && box_node.node_id.is_some_and(|id| {
                ctx.doc.is_popover_showing(id)
                    || ctx.doc.is_modal_dialog(id)
                    || ctx.doc.get_attribute(id, "popover").is_some()
                    || ctx.styles.get(&id).is_some_and(|s| s.overlay == OverlayValue::Auto)
            });
        if is_top_layer && (box_node.fixed_x_insets_all_auto || box_node.fixed_y_insets_all_auto) {
            if box_node.fixed_x_insets_all_auto {
                let target_vx = if ctx.x_at_right {
                    (ctx.viewport_width - box_node.width).max(0.0)
                } else {
                    0.0
                };
                box_node.x = target_vx - parent_content_x;
            }
            if box_node.fixed_y_insets_all_auto {
                let target_vy = if ctx.y_at_bottom {
                    (ctx.viewport_height - box_node.height).max(0.0)
                } else {
                    0.0
                };
                box_node.y = target_vy - parent_content_y;
            }
        }

        let next_content_x = parent_content_x + box_node.x + box_node.border_left + box_node.padding_left;
        let next_content_y = parent_content_y + box_node.y + box_node.border_top + box_node.padding_top;
        for child in &mut box_node.children {
            walk(child, next_content_x, next_content_y, ctx);
        }
    }

    let ctx = IcbStaticCtx {
        doc,
        styles,
        viewport_width,
        viewport_height,
        x_at_right,
        y_at_bottom,
    };
    walk(root, 0.0, 0.0, &ctx);
}

/// 将没有 positioned ancestor 的 absolute 元素修正为相对于初始包含块。
///
/// 仅对 `position:absolute` 且路径上不存在 `position != static` 祖先的元素生效。
/// 这避免 body 的外边距或静态祖先的偏移被重复计入 abs-pos 元素坐标。
///
/// 注意：此功能当前导致多个回归，暂不启用。
#[allow(dead_code)]
pub(super) fn adjust_absolute_to_initial_containing_block(
    box_node: &mut LayoutBox,
    current_content_origin_x: f32,
    current_content_origin_y: f32,
    viewport_width: f32,
    viewport_height: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
    has_positioned_ancestor: bool,
) {
    let child_has_positioned_ancestor = has_positioned_ancestor || box_node.is_abspos_cb;

    for child in &mut box_node.children {
        // 使用 child_has_positioned_ancestor 而非 has_positioned_ancestor，
        // 因为当前节点自身（如 position:relative）也是 positioned ancestor。
        if child.is_absolute && !child_has_positioned_ancestor {
            child.x -= current_content_origin_x;
            child.y -= current_content_origin_y;

            if let Some(style) = child.node_id.and_then(|node_id| styles.get(&node_id)) {
                if matches!(style.width, zero_css_parser::values::LengthValue::Auto) {
                    child.width += (viewport_width - box_node.content_width).max(0.0);
                }
                if matches!(style.height, zero_css_parser::values::LengthValue::Auto) {
                    child.height += (viewport_height - box_node.content_height).max(0.0);
                }
            }
        }

        let child_content_origin_x = current_content_origin_x + box_node.border_left + box_node.padding_left + child.x;
        let child_content_origin_y = current_content_origin_y + box_node.border_top + box_node.padding_top + child.y;
        adjust_absolute_to_initial_containing_block(
            child,
            child_content_origin_x,
            child_content_origin_y,
            viewport_width,
            viewport_height,
            styles,
            child_has_positioned_ancestor || child.is_absolute,
        );
    }
}

/// 修正无 positioned ancestor 的 absolute 元素的**百分比** inset 与尺寸。
///
/// CSS 2.1 §10.1：absolute 元素无 positioned ancestor 时，containing block 是
/// 初始包含块（视口）。但 taffy 用静态父作为 containing block，导致 `width:50%`、
/// `left:50%` 等百分比按父宽度（而非视口宽度）解析。
///
/// 本函数**只重解析百分比**（Length/Percent::Auto 不动），避免历史上
/// `adjust_absolute_to_initial_containing_block` 因同时调整 x/y 偏移和 auto 宽高
/// 导致的回归（static-inside-inline-block、background-329 等）。
///
/// 坐标系：LayoutBox.x/y 相对父内容盒原点。paint 链逐层累加得到视口绝对坐标。
/// `current_content_origin_x/y` 是当前盒内容盒原点的视口绝对坐标。
#[allow(clippy::too_many_arguments)]
pub(super) fn adjust_absolute_pct_to_viewport(
    box_node: &mut LayoutBox,
    current_content_origin_x: f32,
    current_content_origin_y: f32,
    viewport_width: f32,
    viewport_height: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
    has_positioned_ancestor: bool,
    under_containment_cb: bool,
) {
    use zero_css_parser::values::LengthValue;
    let child_has_positioned_ancestor = has_positioned_ancestor || box_node.is_abspos_cb;
    // R4122：本节点自身为 containment 包含块 → 其下 fixed 后代的 CB 是它而非视口。
    // R4295：视觉 CB（filter/backdrop-filter/transform/perspective/will-change）同表。
    let child_under_containment = under_containment_cb
        || box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(is_fixed_cb_ancestor);

    for child in &mut box_node.children {
        // R1308：fixed 元素 CB 恒为视口（CSS §10.1），其 inset/百分比应恒对视口解析
        //（同 absolute-no-positioned-ancestor 路径）。旧 gate 仅 is_absolute，致
        // `position:fixed + bottom:0` 不解析 bottom（盒落视口顶外 abs_y=-height 而非视口底）。
        // kill-switch ZW_FIXED_INSET=0 回退（仅 absolute）。
        // R4122：fixed 的祖先链上有 containment 包含块时（csswg #10544），CB 是该祖先
        // 而非视口 → 本视口重解析臂不触（几何由 stretch pass 的 containment 臂按 CB 解析）。
        let is_abs_viewport_cb = child.is_absolute && !child_has_positioned_ancestor;
        let is_fixed_cb =
            child.is_fixed && std::env::var("ZW_FIXED_INSET").as_deref() != Ok("0") && !child_under_containment;
        if (is_abs_viewport_cb || is_fixed_cb)
            && let Some(style) = child.node_id.and_then(|node_id| styles.get(&node_id))
        {
            // R880：`current_content_origin_x/y` 是父盒（box_node）的 **border-box**
            // 视口原点（见下方递归 line：传给子的是 border-box origin），而子盒的
            // `child.x/y` 是相对父盒 **content box**（= border-box + border + padding）
            // 的偏移（taffy 约定）。viewport-CB abspos 的目标视口坐标须转回父 content
            // 相对坐标，故减父 content origin（非 border-box origin）——否则当 CB 链含
            // border/padding 时位置偏移（abspos-containing-block-010：body border+padding
            // 1em 致 abspos div 落 (32,32) 而非视口 (0,0)）。无 border/padding 的 CB 链
            // 二者相等，行为不变（R98/R872 测试均 borderless CB 故此前未暴露）。
            let parent_content_origin_x = current_content_origin_x + box_node.border_left + box_node.padding_left;
            let parent_content_origin_y = current_content_origin_y + box_node.border_top + box_node.padding_top;
            // 仅当 width 为百分比时按视口重解析。R1227：box-sizing 感知（content-box
            // 须加 border），见 resolve_abspos_pct。
            if let LengthValue::Percentage(p) = &style.width {
                let is_bb = matches!(style.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox);
                let (w, cw) = resolve_abspos_pct(
                    *p as f32,
                    viewport_width,
                    child.border_left,
                    child.border_right,
                    child.padding_left,
                    child.padding_right,
                    is_bb,
                );
                child.width = w;
                child.content_width = cw;
            }
            if let LengthValue::Percentage(p) = &style.height {
                let is_bb = matches!(style.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox);
                let (h, ch) = resolve_abspos_pct(
                    *p as f32,
                    viewport_height,
                    child.border_top,
                    child.border_bottom,
                    child.padding_top,
                    child.padding_bottom,
                    is_bb,
                );
                child.height = h;
                child.content_height = ch;
            }
            // auto 尺寸 + 全长度 inset → stretch（CSS §10.3.18 / §10.6.4，仅非替换）。
            // 仅当 left+right（或 top+bottom）均为长度且尺寸为 auto 时按视口 CB
            // stretch；与历史 adjust_absolute_to_initial_containing_block 的「无条件
            // 扩张 auto 宽高」（width += viewport - content，致 static-inside-inline-block
            // / background-329 回归）不同——本块严格匹配 spec 的「双 inset 才 stretch」，
            // 不动 x/y（位置已由下方 Px left/top 块设好）。`!is_replaced` 仅守卫本块：
            // §10.3.8 替换元素 auto 尺寸按固有尺寸解析（非 stretch），但 §10.1.4 的
            // viewport-CB 定位与百分比尺寸对替换/非替换同等适用，故守卫不扩到整分支
            // （避免误关 R98 位置/百分比尺寸解析，致替换 abspos 定位回退）。
            if matches!(style.width, LengthValue::Auto)
                && !child.is_replaced
                && let (Some(left), Some(right)) = (
                    resolve_abspos_calc_inset(
                        &style.left,
                        &style.font_size,
                        viewport_width,
                        viewport_width,
                        viewport_height,
                    ),
                    resolve_abspos_calc_inset(
                        &style.right,
                        &style.font_size,
                        viewport_width,
                        viewport_width,
                        viewport_height,
                    ),
                )
            {
                child.width = (viewport_width - left - right).max(0.0);
            }
            if matches!(style.height, LengthValue::Auto)
                && !child.is_replaced
                && let (Some(top), Some(bottom)) = (
                    resolve_abspos_calc_inset(
                        &style.top,
                        &style.font_size,
                        viewport_height,
                        viewport_width,
                        viewport_height,
                    ),
                    resolve_abspos_calc_inset(
                        &style.bottom,
                        &style.font_size,
                        viewport_height,
                        viewport_width,
                        viewport_height,
                    ),
                )
            {
                child.height = (viewport_height - top - bottom).max(0.0);
            }
            // left/top 百分比：目标视口绝对坐标 = p/100 * viewport，转回父 content 相对坐标
            if let LengthValue::Percentage(p) = &style.left {
                let target_viewport_x = *p as f32 / 100.0 * viewport_width;
                child.x = target_viewport_x - parent_content_origin_x;
            }
            if let LengthValue::Percentage(p) = &style.top {
                let target_viewport_y = *p as f32 / 100.0 * viewport_height;
                child.y = target_viewport_y - parent_content_origin_y;
            }
            // left/top 为真实长度时：CSS 2.1 §10.1 规定无 positioned ancestor 的
            // absolute 元素以初始包含块（视口）为 containing block。taffy 用静态父
            // 作 containing block，导致 top:118px 解析为静态父相对坐标。此处把目标
            // 视口坐标（= used length）转回父 content 相对坐标，与百分比路径同机制（不调整
            // auto 宽高，避免历史上 auto 宽高扩张导致的回归）。
            // R4047：margin 计入定位方程（CSS2 §10.3.7：left + margin-left 定盒缘）——
            // taffy 0.7 对视口-CB（顶层）absolute item 的 location 不含 margin（nested-CB
            // 含），containing-block-008 div1 margin:50px + top:0 应落 y=50 实测 y=0。
            // margin auto/百分比不计（auto margin 另有 R2062 居中；% margin 相对 CB 宽）。
            // R5376：例外——left/width/right 全 definite 时 auto ml 按方程求解（helper
            // 文档）；width:auto / right:auto / 非 auto margin 回退当 0 旧口径。
            if let Some(px) = resolve_abspos_calc_inset(
                &style.left,
                &style.font_size,
                viewport_width,
                viewport_width,
                viewport_height,
            ) {
                let ml = solved_auto_margin_left(style, viewport_width, px, child).unwrap_or_else(|| {
                    resolve_abspos_real_length(&style.margin_left, &style.font_size, viewport_width, viewport_height)
                        .unwrap_or(0.0)
                });
                child.x = px + ml - parent_content_origin_x;
            }
            if let Some(px) = resolve_abspos_calc_inset(
                &style.top,
                &style.font_size,
                viewport_height,
                viewport_width,
                viewport_height,
            ) {
                let mt =
                    resolve_abspos_real_length(&style.margin_top, &style.font_size, viewport_width, viewport_height)
                        .unwrap_or(0.0);
                child.y = px + mt - parent_content_origin_y;
            }
            // right/bottom 为长度且 left/top 为 auto 时：CSS 2.1 §10.1 无 positioned
            // ancestor 的 absolute 元素 CB=视口。left:auto + right:Px → 右边对齐视口
            // 右缘，由已解析的 width 反解 left（§10.3.18 rule 2）：
            // target_x = viewport_w - right - width。须在 width/height 解析后执行
            // （上方百分比/auto-stretch 块已设好 child.width/height）。left/top 已为
            // Px 时由上方块处理；双 inset 全 Px 的 over-constrained（LTR）忽略 right。
            // right/bottom 百分比仅当对应尺寸为 auto 时才影响位置，当前不处理。
            if matches!(style.left, LengthValue::Auto)
                && let Some(right) = resolve_abspos_calc_inset(
                    &style.right,
                    &style.font_size,
                    viewport_width,
                    viewport_width,
                    viewport_height,
                )
            {
                // R4047：margin-right 计入方程（盒右缘 = 视口右 - right - margin-right）
                let mr =
                    resolve_abspos_real_length(&style.margin_right, &style.font_size, viewport_width, viewport_height)
                        .unwrap_or(0.0);
                let target_viewport_x = viewport_width - right - mr - child.width;
                child.x = target_viewport_x - parent_content_origin_x;
            }
            if matches!(style.top, LengthValue::Auto)
                && let Some(bottom) = resolve_abspos_calc_inset(
                    &style.bottom,
                    &style.font_size,
                    viewport_height,
                    viewport_width,
                    viewport_height,
                )
            {
                // R4047：margin-bottom 计入方程（盒下缘 = 视口下 - bottom - margin-bottom）
                let mb =
                    resolve_abspos_real_length(&style.margin_bottom, &style.font_size, viewport_width, viewport_height)
                        .unwrap_or(0.0);
                let target_viewport_y = viewport_height - bottom - mb - child.height;
                child.y = target_viewport_y - parent_content_origin_y;
            }
            // §10.3.7：width:auto + 全长度 left+right 填满后，max-width 钳制，再把
            // over-constrained 方程的 leftover 重分配到 auto-margin（abspos 无 positioned
            // 祖先时 CB=viewport）。taffy 0.7 不钳 abspos inset-fill 宽。须在 width
            // stretch + left/right 定位之后执行（覆盖上方 x 定位）。target_viewport_x
            // 转回父 content 相对坐标（与上方各块同机制）。
            if matches!(style.width, LengthValue::Auto)
                && let (Some(left), Some(right), Some(mw)) = (
                    resolve_abspos_calc_inset(
                        &style.left,
                        &style.font_size,
                        viewport_width,
                        viewport_width,
                        viewport_height,
                    ),
                    resolve_abspos_calc_inset(
                        &style.right,
                        &style.font_size,
                        viewport_width,
                        viewport_width,
                        viewport_height,
                    ),
                    resolve_abspos_calc_inset(
                        &style.max_width,
                        &style.font_size,
                        viewport_width,
                        viewport_width,
                        viewport_height,
                    ),
                )
                && child.width > mw + 0.5
            {
                let leftover = (viewport_width - left - right - mw).max(0.0);
                let ml_auto = matches!(style.margin_left, LengthValue::Auto);
                let mr_auto = matches!(style.margin_right, LengthValue::Auto);
                let target_viewport_x = if ml_auto && mr_auto {
                    // 两侧 auto → 居中
                    let m = leftover / 2.0;
                    child.margin_left = m;
                    child.margin_right = m;
                    left + m
                } else if ml_auto {
                    // 仅 margin-left auto → 吸收 leftover（右对齐）
                    child.margin_left = leftover;
                    left + leftover
                } else if mr_auto {
                    // 仅 margin-right auto → x 留在 left（左对齐）
                    child.margin_right = leftover;
                    left
                } else {
                    // 无 auto margin，over-constrained → 忽略 right，x=left
                    left
                };
                child.width = mw;
                child.content_width =
                    (mw - child.border_left - child.border_right - child.padding_left - child.padding_right).max(0.0);
                child.x = target_viewport_x - parent_content_origin_x;
            }
        }

        // 递归：用（可能已修改的）child 位置计算其内容盒原点
        let child_content_origin_x = current_content_origin_x + box_node.border_left + box_node.padding_left + child.x;
        let child_content_origin_y = current_content_origin_y + box_node.border_top + box_node.padding_top + child.y;
        adjust_absolute_pct_to_viewport(
            child,
            child_content_origin_x,
            child_content_origin_y,
            viewport_width,
            viewport_height,
            styles,
            child_has_positioned_ancestor || child.is_absolute,
            child_under_containment
                || child
                    .node_id
                    .and_then(|id| styles.get(&id))
                    .is_some_and(is_fixed_cb_ancestor),
        );
    }
}

/// 刀⑩（CSS 2.1 §10.1 + css-values-4 §8.5，R5465 姊妹臂）：无 positioned 祖先的
/// absolute/fixed 子 `width/height: calc(<含 %>)` 的视口-CB（ICB）全式求值。
///
/// 病理：converter 对含 % calc 只认扁平 `P%±Npx`（[`crate::converter::
/// extract_calc_percentage`]），嵌套形塌 taffy `Dimension` 0；随后 5a.1.5
/// apply_calc_size_adjustments 对 abspos 子无 CB 基（该 walk 不可见 positioned
/// 祖先）回退自宽基 → `%×0 + px 偏移` junk（sizing-orthog-htb-in-vlr-013 ref 臂
/// `table{position:absolute; width:calc(52px + 100% + 52px)}` 塌 104，应 904）。
/// 扁平形 taffy 按**静态父**基解析百分比（taffy 无 CB 链概念），父 ≠ CB（body
/// 宽 904 ≠ ICB 800）时 % 部分同错。本臂按 §10.1 视口 CB 以 R5465 同款
/// `parent_length` 基全式求值覆写（box-sizing 感知，R1227 同式）；须先于 step 8
/// 表布局消费 `table_box.content_width`。裸 Percentage 保持 11.5 既有臂（零行为
/// 变化）；replaced 子域维持 abspos_sizing 终局 CB 臂；nested-CB 域的尺寸基须
/// 布局后方知，此处不触（FIXME 案驱动另切片）。
///
/// 调用时机：5a.1.5 calc 修正之后、float 定位与表布局之前。kill-switch
/// `ZW_ABSPOS_CALC_PCT_SIZE=0`；fixed 臂随 `ZW_FIXED_INSET` 门（11.5 同口径）。
pub(super) fn resolve_abspos_calc_pct_size_against_viewport(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    viewport_width: f32,
    viewport_height: f32,
    has_positioned_ancestor: bool,
    under_containment_cb: bool,
) {
    static CALC_PCT_SIZE_ON: LazyLock<bool> =
        LazyLock::new(|| std::env::var("ZW_ABSPOS_CALC_PCT_SIZE").as_deref() != Ok("0"));
    if !*CALC_PCT_SIZE_ON {
        return;
    }
    let fixed_inset_on = std::env::var("ZW_FIXED_INSET").as_deref() != Ok("0");
    let child_has_positioned_ancestor = has_positioned_ancestor || box_node.is_abspos_cb;
    let child_under_containment = under_containment_cb
        || box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(is_fixed_cb_ancestor);
    for child in &mut box_node.children {
        let is_viewport_cb = (child.is_absolute && !child_has_positioned_ancestor)
            || (child.is_fixed && fixed_inset_on && !child_under_containment);
        if is_viewport_cb
            && !child.is_replaced
            && let Some(style) = child.node_id.and_then(|node_id| styles.get(&node_id))
        {
            // width：Calc 含 % → 视口宽基全式求值（R1227：content-box 声明值为
            // content 宽，border-box 加框；resolve_abspos_pct 同式）。
            if let LengthValue::Calc(expr) = &style.width
                && crate::converter::calc_expr_contains_percentage(expr)
                && let Some(px) = resolve_abspos_calc_inset(
                    &style.width,
                    &style.font_size,
                    viewport_width,
                    viewport_width,
                    viewport_height,
                )
            {
                let is_bb = matches!(
                    style.box_sizing,
                    zero_style_system::property::types::BoxSizingValue::BorderBox
                );
                let borders = child.border_left + child.border_right;
                let border_box = if is_bb { px } else { px + borders };
                child.width = border_box;
                child.content_width = (border_box - borders - child.padding_left - child.padding_right).max(0.0);
            }
            // height：对称臂（视口高基）。
            if let LengthValue::Calc(expr) = &style.height
                && crate::converter::calc_expr_contains_percentage(expr)
                && let Some(px) = resolve_abspos_calc_inset(
                    &style.height,
                    &style.font_size,
                    viewport_height,
                    viewport_width,
                    viewport_height,
                )
            {
                let is_bb = matches!(
                    style.box_sizing,
                    zero_style_system::property::types::BoxSizingValue::BorderBox
                );
                let borders = child.border_top + child.border_bottom;
                let border_box = if is_bb { px } else { px + borders };
                child.height = border_box;
                child.content_height = (border_box - borders - child.padding_top - child.padding_bottom).max(0.0);
            }
        }
        resolve_abspos_calc_pct_size_against_viewport(
            child,
            styles,
            viewport_width,
            viewport_height,
            child_has_positioned_ancestor || child.is_absolute,
            child_under_containment
                || child
                    .node_id
                    .and_then(|id| styles.get(&id))
                    .is_some_and(is_fixed_cb_ancestor),
        );
    }
}

/// 对 position:fixed 元素的全-inset stretch 尺寸后处理（CSS §10.3.18 / §10.6.4）。
///
/// fixed 元素的 containing block 是视口。当 top+bottom 均为长度且 height:auto 时，
/// height = viewport_h - top - bottom；left+right 均为长度且 width:auto 时，
/// width = viewport_w - left - right。taffy 0.7 把 fixed 当 absolute 处理
/// （CB=最近 positioned 祖先），尺寸按该祖先而非视口 stretch，导致全-inset fixed
/// 元素尺寸不足（典型：全 0 inset 应覆盖视口却塌缩为内容固有尺寸）。
///
/// 仅处理 fixed（CB=视口无条件已知，零位置风险——位置已由 adjust_fixed_to_viewport
/// 修正）。不处理 absolute（CB=positioned 祖先，layout 后方知；历史
/// adjust_absolute_to_initial_containing_block 同调 auto 宽高致多回归故禁用）。
/// R1139：root 元素自身 abspos/fixed 的全-inset stretch 在本函数之外（见
/// [`stretch_root_abspos_to_viewport`]），因本函数只递归 `box_node.children`，
/// root 自身（无父）不被触。
///
/// R4122：`under_containment_cb` 沿树向下传递「祖先链上存在 containment 包含块」
///（csswg #10544：layout/paint containment 祖先捕获 fixed 后代为其 CB；container-type
/// 不捕获）。gated fixed 的 auto + 全长度 inset stretch / 百分比尺寸改按该 containment
/// 祖先的 **padding-box**（进入子树时捕获为 `cb_w`/`cb_h`）解析，非视口。
pub(super) fn stretch_fixed_to_viewport_size(
    box_node: &mut LayoutBox,
    viewport_width: f32,
    viewport_height: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
    under_containment_cb: bool,
    cb: Option<(f32, f32)>,
) {
    use zero_css_parser::values::LengthValue;
    // R4122：本节点自身为 containment 包含块 → 其 padding-box 成为子树内 fixed 的最近 CB
    //（嵌套 containment 取最近：子帧捕获覆盖传入值）。
    let self_cb: Option<(f32, f32)> = if under_containment_cb {
        cb
    } else {
        box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .filter(|s| is_fixed_cb_ancestor(s))
            .map(|_| {
                (
                    (box_node.width - box_node.border_left - box_node.border_right).max(0.0),
                    (box_node.height - box_node.border_top - box_node.border_bottom).max(0.0),
                )
            })
    };
    let child_under = under_containment_cb || self_cb.is_some();
    for child in &mut box_node.children {
        let gated = child_under && child.is_fixed;
        if child.is_fixed
            && let Some(style) = child.node_id.and_then(|nid| styles.get(&nid))
        {
            // R4122：containment-CB 下按该 CB 尺寸解析；视口语义仅保留给真视口-CB fixed。
            // child 的 CB = 父链最近 containment 祖先的 padding-box（self_cb 所在帧捕获）。
            let (cb_w, cb_h) = if gated {
                self_cb.unwrap_or((viewport_width, viewport_height))
            } else {
                (viewport_width, viewport_height)
            };
            // height: auto + 全长度 top+bottom → stretch。
            // CSSOM-INSETS v2 census 根因①②：inset 解析走 resolve_abspos_inset_px
            //（% 按 CB 轴解析；Calc 接 R5465 parent_length 基——旧 resolve_abspos_real_length
            // 对 % 返 None 跳过、对 calc 塌 0 撑满 CB）。
            if matches!(style.height, LengthValue::Auto)
                && let (Some(top), Some(bottom)) = (
                    resolve_abspos_inset_px(&style.top, &style.font_size, cb_h, cb_w, cb_h),
                    resolve_abspos_inset_px(&style.bottom, &style.font_size, cb_h, cb_w, cb_h),
                )
            {
                child.height = (cb_h - top - bottom).max(0.0);
            }
            // width: auto + 全长度 left+right → stretch
            if matches!(style.width, LengthValue::Auto)
                && let (Some(left), Some(right)) = (
                    resolve_abspos_inset_px(&style.left, &style.font_size, cb_w, cb_w, cb_h),
                    resolve_abspos_inset_px(&style.right, &style.font_size, cb_w, cb_w, cb_h),
                )
            {
                child.width = (cb_w - left - right).max(0.0);
            }
            // 百分比尺寸：fixed 的 CB 恒为视口（CSS §10.1），百分比相对视口解析。
            // taffy 按 positioned 祖先解析（如 body CB），此处按视口重算。R1227：box-sizing
            // 感知（content-box 须加 border），见 resolve_abspos_pct。
            // R4122：containment-CB 下按 CB 尺寸解析。
            if let LengthValue::Percentage(p) = &style.height {
                let is_bb = matches!(style.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox);
                let (h, ch) = resolve_abspos_pct(
                    *p as f32,
                    cb_h,
                    child.border_top,
                    child.border_bottom,
                    child.padding_top,
                    child.padding_bottom,
                    is_bb,
                );
                child.height = h;
                child.content_height = ch;
            }
            if let LengthValue::Percentage(p) = &style.width {
                let is_bb = matches!(style.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox);
                let (w, cw) = resolve_abspos_pct(
                    *p as f32,
                    cb_w,
                    child.border_left,
                    child.border_right,
                    child.padding_left,
                    child.padding_right,
                    is_bb,
                );
                child.width = w;
                child.content_width = cw;
            }
        }
        // R4122：向下传递最近 containment CB 尺寸（本帧捕获则用本帧值；否则透传传入值）。
        stretch_fixed_to_viewport_size(child, viewport_width, viewport_height, styles, child_under, self_cb);
    }
}

/// R1139：root 元素自身 `position:absolute`/`fixed` + 全长度 inset + auto 尺寸的 stretch
/// 后处理（CSS §10.3.18 / §10.6.4）。root 元素的 CB = initial containing block（视口）。
///
/// [`stretch_fixed_to_viewport_size`] 只递归 `box_node.children`，root 自身（LayoutBox 树
/// 顶层、无父）不被触；且历史 absolute stretch 被禁用（CB=positioned 祖先，layout 后方知，
/// 同调 auto 宽高致回归）。但**root 元素自身** abspos/fixed 的 CB 恒为视口（与 fixed 同语义），
/// stretch 安全——`position-{absolute,fixed}-root-element-{flex,grid}` 4 案（html root 全
/// inset，应 stretch 到视口减 inset，旧实现 height 塌缩到内容 ~65px ≠ 应 530px，diff 4.46%）。
///
/// 仅处理 root 自身（gated `is_absolute || is_fixed`），全长度 inset + auto 尺寸时 stretch；
/// 位置（x/y）按 left/top inset 设（CB 原点 = 视口 0,0）。非 abspos/fixed root 零影响。
pub(super) fn stretch_root_abspos_to_viewport(
    root: &mut LayoutBox,
    viewport_width: f32,
    viewport_height: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    use zero_css_parser::values::LengthValue;
    if !(root.is_absolute || root.is_fixed) {
        return;
    }
    let Some(style) = root.node_id.and_then(|nid| styles.get(&nid)) else {
        return;
    };
    // 位置：root CB 原点 = 视口 (0,0)，left/top real length → 绝对坐标。
    if let Some(left) = resolve_abspos_real_length(&style.left, &style.font_size, viewport_width, viewport_height) {
        root.x = left;
    }
    if let Some(top) = resolve_abspos_real_length(&style.top, &style.font_size, viewport_width, viewport_height) {
        root.y = top;
    }
    // 尺寸 stretch：auto + 全长度对边 inset → viewport - inset（§10.3.18/§10.6.4）。
    if matches!(style.width, LengthValue::Auto)
        && let (Some(left), Some(right)) = (
            resolve_abspos_real_length(&style.left, &style.font_size, viewport_width, viewport_height),
            resolve_abspos_real_length(&style.right, &style.font_size, viewport_width, viewport_height),
        )
    {
        root.width = (viewport_width - left - right).max(0.0);
        let pb = root.padding_left + root.padding_right + root.border_left + root.border_right;
        root.content_width = (root.width - pb).max(0.0);
    }
    if matches!(style.height, LengthValue::Auto)
        && let (Some(top), Some(bottom)) = (
            resolve_abspos_real_length(&style.top, &style.font_size, viewport_width, viewport_height),
            resolve_abspos_real_length(&style.bottom, &style.font_size, viewport_width, viewport_height),
        )
    {
        root.height = (viewport_height - top - bottom).max(0.0);
        let pb = root.padding_top + root.padding_bottom + root.border_top + root.border_bottom;
        root.content_height = (root.height - pb).max(0.0);
    }
}

/// 对「containing block = 根元素（positioned root）」的 abspos 元素按根 padding-box
/// 重解析百分比尺寸与 Px/百分比 inset 位置（CSS §10.1.2/§10.3.18/§10.6.4）。
///
/// taffy 0.7 的 root quirk：当根元素（如 `<html style="position:relative">`）是 abspos
/// 后代的最近 positioned 祖先时，taffy 不把根当作 CB，而是误用静态父（如 body），
/// 致 abspos 百分比尺寸按父宽度解析、位置偏移（abspos-containing-block-005/006 实证，
/// 对照 bottom-offset-percentage-001 的**非根** positioned 祖先 `#div1` taffy 正确）。
/// 与 R123（根 relative inset 不应用）同属 taffy root quirk 谱系。本 pass 在 extract 后
/// 按根 padding-box 补解析。
///
/// 仅处理「最近 positioned 祖先 = 根」的 abspos（`nearest_pos_ancestor_is_root`）：
/// 非根 positioned 祖先（如 `#div1`）由 taffy 正确处理，本 pass 通过递归把
/// `nearest_pos_ancestor_is_root` 在遇到任何非根 positioned 元素时置 false，不介入。
#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_abspos_against_root_cb(
    box_node: &mut LayoutBox,
    current_box_origin_x: f32,
    current_box_origin_y: f32,
    cb_origin_x: f32,
    cb_origin_y: f32,
    cb_width: f32,
    cb_height: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
    nearest_pos_ancestor_is_root: bool,
    cb_is_rtl: bool,
) {
    use zero_css_parser::values::LengthValue;
    for child in &mut box_node.children {
        if child.is_absolute
            && nearest_pos_ancestor_is_root
            && let Some(style) = child.node_id.and_then(|nid| styles.get(&nid))
        {
            // 百分比尺寸：相对根 padding-box（CB）。R1227：box-sizing 感知（content-box
            // 须加 border），见 resolve_abspos_pct。
            if let LengthValue::Percentage(p) = &style.width {
                let is_bb = matches!(style.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox);
                let (w, cw) = resolve_abspos_pct(
                    *p as f32,
                    cb_width,
                    child.border_left,
                    child.border_right,
                    child.padding_left,
                    child.padding_right,
                    is_bb,
                );
                child.width = w;
                child.content_width = cw;
            }
            if let LengthValue::Percentage(p) = &style.height {
                let is_bb = matches!(style.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox);
                let (h, ch) = resolve_abspos_pct(
                    *p as f32,
                    cb_height,
                    child.border_top,
                    child.border_bottom,
                    child.padding_top,
                    child.padding_bottom,
                    is_bb,
                );
                child.height = h;
                child.content_height = ch;
            }
            // auto 尺寸 + 全长度 inset → stretch（§10.3.18/§10.6.4，仅非替换）。
            // CSSOM-INSETS v2 census 根因①②：inset 解析走 resolve_abspos_inset_px
            //（% 按 CB 轴解析；Calc 接 R5465 parent_length 基），与 nested-CB pass 同臂。
            if matches!(style.width, LengthValue::Auto)
                && !child.is_replaced
                && let (Some(left), Some(right)) = (
                    resolve_abspos_inset_px(&style.left, &style.font_size, cb_width, cb_width, cb_height),
                    resolve_abspos_inset_px(&style.right, &style.font_size, cb_width, cb_width, cb_height),
                )
            {
                child.width = (cb_width - left - right).max(0.0);
            }
            if matches!(style.height, LengthValue::Auto)
                && !child.is_replaced
                && let (Some(top), Some(bottom)) = (
                    resolve_abspos_inset_px(&style.top, &style.font_size, cb_height, cb_width, cb_height),
                    resolve_abspos_inset_px(&style.bottom, &style.font_size, cb_height, cb_width, cb_height),
                )
            {
                child.height = (cb_height - top - bottom).max(0.0);
            }
            // left/top 百分比：目标视口绝对坐标 = cb_origin + p% * cb，转回父相对坐标
            if let LengthValue::Percentage(p) = &style.left {
                let target_x = cb_origin_x + *p as f32 / 100.0 * cb_width;
                child.x = target_x - current_box_origin_x - box_node.border_left - box_node.padding_left;
            }
            if let LengthValue::Percentage(p) = &style.top {
                let target_y = cb_origin_y + *p as f32 / 100.0 * cb_height;
                child.y = target_y - current_box_origin_y - box_node.border_top - box_node.padding_top;
            }
            // left/top real length：目标视口绝对坐标 = cb_origin + used length + 对应 margin
            //（CSS2 §10.3.7/§10.6.4 定位方程：left + margin-left（top + margin-top）定盒缘；
            // taffy 0.7 对根级 absolute item 的 location 不含 margin（nested-CB 含），导致
            // root-CB abspos 的 margin 丢失——containing-block-008 div1 margin:50px + top:0
            // 应落 y=50 实测 y=0）。margin auto/百分比不计（auto margin 另有 R2062 居中）。
            let margin_left_px =
                resolve_abspos_real_length(&style.margin_left, &style.font_size, cb_width, cb_height).unwrap_or(0.0);
            let margin_top_px =
                resolve_abspos_real_length(&style.margin_top, &style.font_size, cb_width, cb_height).unwrap_or(0.0);
            // calc/% inset 定位臂同接线（v2 census 根因②，与 nested-CB pass 同臂；
            // INSETS-V3：% 值走 inset_px 统一解析，使 R5377 rtl 过约束选边覆盖 % 形）。
            if let Some(px) = resolve_abspos_inset_px(&style.left, &style.font_size, cb_width, cb_width, cb_height) {
                // R5376（CSS2 §10.3.7）：left/width/right 全 definite 时 auto ml 按方程求解
                //（helper 文档）；width:auto / right:auto / 非 auto margin 回退旧口径。
                let ml_used = solved_auto_margin_left(style, cb_width, px, child).unwrap_or(margin_left_px);
                // R5377（CSS2 §10.3.7 过约束）：rtl CB 忽略 left、按 right 边锚定（ltr
                // 忽略 right = 左锚既有口径；helper 文档）。
                let x_rel = if cb_is_rtl {
                    rtl_overconstrained_right_anchor(style, cb_width, px, child)
                } else {
                    None
                }
                .unwrap_or(px + ml_used);
                child.x = cb_origin_x + x_rel - current_box_origin_x - box_node.border_left - box_node.padding_left;
            }
            if let Some(px) = resolve_abspos_calc_inset(&style.top, &style.font_size, cb_height, cb_width, cb_height) {
                child.y = cb_origin_y + px + margin_top_px
                    - current_box_origin_y
                    - box_node.border_top
                    - box_node.padding_top;
            }
            // right/bottom real length 且 left/top 为 auto：右/下边对齐 CB 右/下缘（§10.3.18
            // rule 2），margin-right/margin-bottom 同须计入方程（盒右缘 = CB 右 - right -
            // margin-right）
            if matches!(style.left, LengthValue::Auto)
                && let Some(right) =
                    resolve_abspos_calc_inset(&style.right, &style.font_size, cb_width, cb_width, cb_height)
            {
                let margin_right_px =
                    resolve_abspos_real_length(&style.margin_right, &style.font_size, cb_width, cb_height)
                        .unwrap_or(0.0);
                let target_x = cb_origin_x + cb_width - right - margin_right_px - child.width;
                child.x = target_x - current_box_origin_x - box_node.border_left - box_node.padding_left;
            }
            if matches!(style.top, LengthValue::Auto)
                && let Some(bottom) =
                    resolve_abspos_calc_inset(&style.bottom, &style.font_size, cb_height, cb_width, cb_height)
            {
                let margin_bottom_px =
                    resolve_abspos_real_length(&style.margin_bottom, &style.font_size, cb_width, cb_height)
                        .unwrap_or(0.0);
                let target_y = cb_origin_y + cb_height - bottom - margin_bottom_px - child.height;
                child.y = target_y - current_box_origin_y - box_node.border_top - box_node.padding_top;
            }
        }

        // 递归：遇到非根 positioned 元素时，其后代的最近 positioned 祖先不再是根 → false
        let child_nearest_is_root = if child.is_abspos_cb {
            false
        } else {
            nearest_pos_ancestor_is_root
        };
        let child_box_origin_x = current_box_origin_x + box_node.border_left + box_node.padding_left + child.x;
        let child_box_origin_y = current_box_origin_y + box_node.border_top + box_node.padding_top + child.y;
        resolve_abspos_against_root_cb(
            child,
            child_box_origin_x,
            child_box_origin_y,
            cb_origin_x,
            cb_origin_y,
            cb_width,
            cb_height,
            styles,
            child_nearest_is_root,
            cb_is_rtl,
        );
    }
}

/// R3858：abspos 最近 positioned 祖先为**非根**元素时的 inset 重解析（CSS §10.1.2）。
///
/// taffy 0.7 把 absolute 子的 inset 相对其**静态父**解析；当 static 中间层隔在 abspos
/// 与最近 positioned 祖先之间时（如 `div.relative > div > p > span{position:absolute;
/// bottom:0}`），CB 应为 positioned 祖先的 padding-box，taffy 却按静态父（p）解析——
/// `bottom:0` 落到 p 底而非 positioned 祖先底（driving：inline-replaced-width-015 的
/// 绿色覆盖 span 落 y=166.6 而非 216.6，红 img 露出）。
///
/// R-k500（css-grid-1 §9.1）：positioned grid 容器 CB 上下文——absolute 后代的 CB
/// 按**自身** grid-placement 属性求 grid area rect（§9.1：CB 生成自 grid 容器时
/// CB = 对应 grid area；auto 线 = padding 缘）。descent 进入 positioned grid 容器时
/// 捕获，resolution 对每个 absolute 后代消费（placement 全 auto 时求出即原 CB，
/// 恒等零变化）。轨道几何复用 R5600 [`GridGapGeometry`]（taffy DetailedGridInfo，
/// content origin 系）。仅 direction Ltr 且水平块流容器建 ctx——rtl 线序镜像与
/// 竖排轴交换未实现（FIXME 挂账，维持旧 padding-box 口径）。
#[derive(Clone, Copy)]
struct GridCbCtx<'a> {
    /// grid 容器轨道几何（content origin 系：track 0 起点 = 0，含 gutter）。
    geo: &'a GridGapGeometry,
    /// 容器 padding-left/top：content origin → padding-box 坐标折算（CB 元组基准
    /// 为 padding 盒）。
    pad_left: f32,
    pad_top: f32,
}

/// `<grid-line>` 的 definite 正数无名线（§8.3）：裸 `<integer>`（1-based）。命名线/
/// span/负数线未实现——按 auto（§9.1：非存在线亦作 auto），FIXME 挂账。
fn grid_cb_definite_line(v: &zero_style_system::property::types::GridLineValue) -> Option<u16> {
    match v {
        zero_style_system::property::types::GridLineValue::Line { line, name: None } if *line > 0 => Some(*line as u16),
        _ => None,
    }
}

/// §9.1 grid area CB rect：definite 正数线 → 容器轨道偏移（content origin + padding
/// 折回 padding-box 系）；auto 线 → padding 盒对应缘（§9.1 注：auto 特殊线即 padding
/// 缘，缺省 CB）。线冲突 §8.3.1：双 definite 且 start 在 end 之后则交换、相等去 end。
/// 返回 (origin_x, origin_y, width, height)；placement 全 auto 时与原 CB 恒等。
fn grid_cb_area_rect(
    ctx: &GridCbCtx,
    style: &ComputedStyle,
    cb_origin_x: f32,
    cb_origin_y: f32,
    cb_width: f32,
    cb_height: f32,
) -> (f32, f32, f32, f32) {
    // §8.3.1 Grid Placement Conflict Handling。
    let mut cs = grid_cb_definite_line(&style.grid_column_start);
    let mut ce = grid_cb_definite_line(&style.grid_column_end);
    match (cs, ce) {
        (Some(s), Some(e)) if s > e => {
            std::mem::swap(&mut cs, &mut ce);
        }
        (Some(_), Some(_)) if cs == ce => ce = None,
        _ => {}
    }
    let mut rs = grid_cb_definite_line(&style.grid_row_start);
    let mut re = grid_cb_definite_line(&style.grid_row_end);
    match (rs, re) {
        (Some(s), Some(e)) if s > e => {
            std::mem::swap(&mut rs, &mut re);
        }
        (Some(_), Some(_)) if rs == re => re = None,
        _ => {}
    }
    // 单轴 CB 区间（§8.3 线语义）：线 l（1-based）对 N 条轨道——l ≤ N 为轨道 l 起点
    // starts[l−1]；l = N+1 为末线 = 轨道 N 终点 ends[N−1]；l > N+1 为非存在线作 auto
    //（§9.1）→ padding 盒对应缘（0 / cb_span）。ends[k] 是轨道 k+1 的终点（= 线 k+2
    // 位置），不得按线索引直取——曾致 end 线整体晚一轨（WPT pgd (1,2) 期望 140 实测 440）
    // 且末线漏判非存在（(3,auto) 期望 530 实测 25）。
    let axis = |s: Option<u16>, e: Option<u16>, starts: &[f32], ends: &[f32], pad: f32, cb_span: f32| -> (f32, f32) {
        fn line_pos(l: u16, starts: &[f32], ends: &[f32], pad: f32) -> Option<f32> {
            let n = starts.len();
            let l = l as usize;
            if n == 0 {
                None
            } else if l <= n {
                Some(pad + starts[l - 1])
            } else if l == n + 1 {
                Some(pad + ends[n - 1])
            } else {
                None
            }
        }
        let x0 = s.map_or(0.0, |l| line_pos(l, starts, ends, pad).unwrap_or(0.0));
        let x1 = e.map_or(cb_span, |l| line_pos(l, starts, ends, pad).unwrap_or(cb_span));
        (x0, (x1 - x0).max(0.0))
    };
    let (dx0, dw) = axis(
        cs,
        ce,
        &ctx.geo.column_starts,
        &ctx.geo.column_ends,
        ctx.pad_left,
        cb_width,
    );
    let (dy0, dh) = axis(rs, re, &ctx.geo.row_starts, &ctx.geo.row_ends, ctx.pad_top, cb_height);
    (cb_origin_x + dx0, cb_origin_y + dy0, dw, dh)
}

/// 机制与 `resolve_abspos_against_root_cb` 同谱系：递归携带最近 positioned 祖先的
/// padding-box（origin + size + direction，R5377——§10.3.7 过约束按 CB direction 选
/// 边）；对「直接父非 positioned」的 absolute 子重解析
/// left/top/right/bottom + 百分比尺寸，再转回父 content 相对坐标。直接父即 positioned
/// 祖先的（taffy 已正确，inline-replaced-width-014 `top:0` 直连场景）不触，防回归。
/// 根 positioned 场景由 11.7 root-CB 专项 pass 处理——本 pass 仅在根非 positioned 时
/// 启用（engine.rs 调用点 gate），避免双应用。视口 CB（无 positioned 祖先）由 11.5
/// `adjust_absolute_pct_to_viewport` 处理，cb=None 不触。
///
/// R-k500：`grid_cbs` 携带 positioned grid 容器的轨道几何（dom NodeId →
/// [`GridGapGeometry`]，engine.rs 11.7a 调用点经 R5600 收集器预取）——CB 生成自
/// grid 容器时 absolute 后代按 grid-placement 求 grid area rect；None 维持纯
/// padding-box 口径（§9.1 全 auto/非 grid 域）。
///
/// kill-switch `ZW_ABSPOS_NESTED_CB=0` 回退整 pass、`ZW_ABSPOS_GRID_AREA_CB=0` 单独
/// 回退 grid-area CB 臂（入口单次读取，避免逐节点 env 查询——bench-gate
/// block_layout_1000_elements 曾因递归内每层 env::var 读取 ~40% 回归）。
pub(super) fn resolve_abspos_against_nested_cb(
    box_node: &mut LayoutBox,
    current_box_origin_x: f32,
    current_box_origin_y: f32,
    cb: Option<(f32, f32, f32, f32, bool, bool)>,
    styles: &HashMap<NodeId, ComputedStyle>,
    grid_cbs: Option<&HashMap<NodeId, GridGapGeometry>>,
) {
    let enabled = std::env::var("ZW_ABSPOS_NESTED_CB").as_deref() != Ok("0");
    let grid_area_enabled = std::env::var("ZW_ABSPOS_GRID_AREA_CB").as_deref() != Ok("0");
    resolve_abspos_against_nested_cb_inner(
        box_node,
        current_box_origin_x,
        current_box_origin_y,
        cb,
        None,
        if enabled && grid_area_enabled { grid_cbs } else { None },
        styles,
        enabled,
    );
}

/// R4017（CSS2 §10.3.7 static position）：block-level abspos 元素 top/bottom 均 auto
/// 时的垂直静态位置重算。
///
/// taffy 对「前驱 in-flow 兄弟高度在布局期随后续 pass 增长」的 abspos 静态位用**过期值**
/// （absolute-replaced-width-037 族探针实证：两行 `<p>` h=37.2 的兄弟，abspos 静态位
/// 却按单行 18.6 算——static_position 在 sibling 尺寸增长前定格）。spec：静态位置 =
/// 假设 position:static 时盒的位置，即前 in-flow 兄弟的 **margin-edge bottom**
///（含 margin 折叠 max(prev_mb, my_mt)）。
///
/// 修：每容器内对（top/bottom CSS 均 auto 的 absolute 直接子），取其**前一个 in-flow
/// block-level 兄弟**的 `y + height + max(mb, mt)` 重算 y（兄弟坐标即本容器 content 坐标，
/// abspos 子 taffy 输出同基）。等价时与 taffy 值一致（幂等），仅修正过期场景。
/// gate 保守：无前 in-flow block 兄弟（首子/行内语境）不碰（行盒内静态位是另一域）；
/// fixed 原不在此域（CB=视口，adjust_fixed_to_viewport 处理）——R6941 起水平块流
/// 容器内纳入（top/bottom 均 auto 的静态位域与 abs 同式；explicit inset 维仍由
/// R1874 per-dim 扣除通道接管，本公式 per-child top/bottom Auto 门天然不重叠）；
/// 垂直容器 fixed 由 10.5 垂直块流臂接管（块轴=物理 x，本 y 公式错轴）。
///
/// rk503c3（css-grid-2 §10.2 With a Grid Container as Parent）：grid 容器直接子的
/// 静态位＝「唯一 grid item」位于 **content edges** 围合的 grid area——不是块流的
/// 兄弟流组合值，也不含 taffy §11.2 auto margin 吸收（positioned-grid-items-024
/// 实证：taffy (50,50) 吸收 + 块流臂 y=100，期望 (0,0)；探针 A 实证 padding 容器
/// taffy 落 padding-box 原点 −pad）。域门：容器 Grid/InlineGrid + 水平 tb + ltr +
/// 子 grid-placement 四 longhand 全 auto（definite 落位域由 taffy 落位区对齐承接，
/// grid-abspos-staticpos-* 族 16 案全绿实证不动）+ self-alignment 落 start 组。
/// 公式（content 原点系）：y = margin_top、x = margin_left——CSS2 §10.3.7：inset
/// auto 域 auto margin 取 0 不吸收 free space；definite margin = margin-edge 静态位
/// 再加偏移（探针 C 实证 taffy 同值幂等）；margin Percentage 域不介入（taffy %
/// margin 解析语义不在此复刻）。钉测：rk503c3_grid_abspos_static_pin。
pub(super) fn fix_abspos_static_position(box_node: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    use zero_css_parser::values::DisplayValue;
    use zero_css_parser::values::LengthValue;
    use zero_style_system::property::types::DirectionValue;

    // 先收集（static-position, 目标 y），再统一写回——避免借用冲突。
    let mut fixes: Vec<(usize, f32)> = Vec::new();
    // rk503c3 grid 臂 x 轴写回（content 原点系，与 fixes 同两阶段避免借用冲突）。
    let mut fixes_x: Vec<(usize, f32)> = Vec::new();
    // R6919（css-flexbox-1 §4.1 #abspos-items × CSS2 §10.3.7）：flex 容器的 abspos
    // 子静态位＝「唯一 flex item」位（taffy abspos 域，R6913/R6918 链），不适用下方
    // 「前 in-flow block 兄弟 margin-box 底」块流公式——position-absolute-002 容器
    // 2..9 实证：公式把 abspos 子写到前一 in-flow 兄弟主轴末端（offsetTop got
    // 60/20/100/70/50 ≠ spec 40/0/80/0/80）。非 flex 容器（块流/table）维持本 pass
    // 既有修复域。
    let box_is_flex = box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|cs| {
        matches!(
            cs.display,
            zero_css_parser::values::DisplayValue::Flex | zero_css_parser::values::DisplayValue::InlineFlex
        )
    });
    // rk503c3 grid 臂域门：容器 Grid/InlineGrid + 水平 tb + ltr（竖排/rtl 静态位域
    // 轴向镜像由 taffy/R3905 既有链承接，FIXME 挂账扩域）。
    let box_style = box_node.node_id.and_then(|id| styles.get(&id));
    let (box_is_grid, box_is_htb, box_is_ltr) = box_style.map_or((false, false, false), |cs| {
        (
            matches!(cs.display, DisplayValue::Grid | DisplayValue::InlineGrid),
            matches!(box_node.writing_mode, zero_style_system::WritingModeValue::HorizontalTb),
            matches!(cs.direction, DirectionValue::Ltr),
        )
    });
    for (idx, child) in box_node.children.iter().enumerate() {
        // R6941：fixed 纳入（⑭ 前两 pass 的 abs-only 门在块化域把 fixed 静态位
        // 全域留白——探针实证 fixed inner 恒 taffy 原点 (0,0)，同结构 abs inner
        // (0,20)）。垂直容器不适用本 y 公式（块轴=物理 x，由 10.5 垂直块流臂
        // 接管），fixed 加 horizontal-tb 容器门；abs 维持既有全域行为不动。
        if !(child.is_absolute || child.is_fixed) || box_is_flex {
            continue;
        }
        if child.is_fixed && !matches!(box_node.writing_mode, zero_style_system::WritingModeValue::HorizontalTb) {
            continue;
        }
        let Some(style) = child.node_id.and_then(|id| styles.get(&id)) else {
            continue;
        };
        // R5139：列流映射 OOF（multicol/oof_static.rs）的垂直静态位已按列流改写为
        // 映射位，不再是「前 in-flow 兄弟 margin-box 底」流组合值——重算会回退映射
        //（abspos-autopos-contained-by-viewport-001 实证：y 70.6 被回写 170.6）。
        // 前移至 grid 臂前——映射域对两臂同门。
        if child.oof_static_mapped {
            continue;
        }
        // CSS Grid 2 §10.2 (https://www.w3.org/TR/css-grid-2/#static-position) &
        // CSS Box Alignment 3 §align-abspos (https://drafts.csswg.org/css-align-3/#align-abspos):
        // grid 容器直接 abspos 子的静态位位于容器 content box（全 auto 落位）或对应
        // grid area（definite 落位），绝不落入下方「前 in-flow 块兄弟底边」块流堆叠公式
        //（grid-items-relative-positioned-containing-block-001..006 实证：definite grid-area
        // 子曾穿透到块流臂被覆写 y=100）。
        // 全 auto 落位下按有效 align-self/align-items 与 justify-self/justify-items
        // 在容器 content box 内求 start / center / end 静态位。
        if box_is_grid {
            if box_is_htb && box_is_ltr && grid_placement_all_auto(style) {
                if matches!(style.top, LengthValue::Auto) && matches!(style.bottom, LengthValue::Auto) {
                    let eff_align = if matches!(style.align_self, AlignmentValue::Auto) {
                        box_style.map(|bs| &bs.align_items).unwrap_or(&AlignmentValue::Normal)
                    } else {
                        &style.align_self
                    };
                    if let Some(dy) = grid_static_aligned_offset(
                        grid_static_align_kind(eff_align),
                        box_node.content_height,
                        child.height,
                        &style.margin_top,
                        &style.margin_bottom,
                        &style.font_size,
                    ) {
                        fixes.push((idx, dy));
                    }
                }
                if matches!(style.left, LengthValue::Auto) && matches!(style.right, LengthValue::Auto) {
                    let justify_kind = if matches!(style.justify_self, JustifySelfValue::Auto) {
                        box_style
                            .map(|bs| grid_static_justify_items_kind(&bs.justify_items))
                            .unwrap_or(Some(GridStaticAlignKind::Start))
                    } else {
                        grid_static_justify_self_kind(&style.justify_self)
                    };
                    if let Some(dx) = grid_static_aligned_offset(
                        justify_kind,
                        box_node.content_width,
                        child.width,
                        &style.margin_left,
                        &style.margin_right,
                        &style.font_size,
                    ) {
                        fixes_x.push((idx, dx));
                    }
                }
            }
            continue;
        }
        if !matches!(style.top, LengthValue::Auto) || !matches!(style.bottom, LengthValue::Auto) {
            continue;
        }
        // R4017 gate：abspos 自带 margin-top 非零时不介入——taffy absolute 布局对 static
        // 另加 margin.top，其非零 mt 折叠语义有自己的处理链（multicol-spanner-007 翻红
        // 实证：mt:60 的 abspos 被本公式重算后 diff 变差）；本轮修复面（037 族）mt 均 0。
        if resolve_abspos_real_length(&style.margin_top, &style.font_size, 0.0, 0.0).unwrap_or(0.0) > 0.5 {
            continue;
        }
        // 前一个 in-flow block-level 兄弟。
        let Some(prev) = box_node.children[..idx]
            .iter()
            .rev()
            .find(|c| c.is_block_level && !c.is_absolute && !c.is_fixed)
        else {
            // R5017（css-tables §17.5.3 × css-position-3 §static-position）：无前 in-flow
            // 兄弟且容器为 table-cell 时，静态位 = valign 后的内容流原点——cell 的 in-flow
            // 内容经 vertical-align 居中/沉底后，假设 static 的盒落在流原点（padding box
            // 顶 + valign 位移）。chromium 空内容 cell（middle）静态位 = content 顶 +50，
            // abspos translate 后绿块恰盖红（position-absolute-dynamic-static-position-
            // table-cell 实证：taffy 静态位滞留 cell 顶；table.rs 期的 valign 位移会被
            // taffy absolute 覆写，故在本 post-pass 补）。
            if let Some(cell_node_id) = box_node.node_id
                && let Some(cell_style) = styles.get(&cell_node_id)
                && cell_style.display == zero_css_parser::values::DisplayValue::TableCell
            {
                // 与 table.rs valign 同口径：仅 in-flow 子计入内容高。
                let in_flow_h: f32 = box_node
                    .children
                    .iter()
                    .filter(|c| !c.is_absolute && !c.is_fixed)
                    .map(|c| c.height + c.margin_top + c.margin_bottom)
                    .sum();
                let available = box_node.content_height - in_flow_h;
                if available > 0.0 {
                    let dy = match cell_style.vertical_align {
                        zero_css_parser::values::VerticalAlignValue::Middle => available / 2.0,
                        zero_css_parser::values::VerticalAlignValue::Bottom
                        | zero_css_parser::values::VerticalAlignValue::TextBottom => available,
                        _ => 0.0,
                    };
                    if dy > 0.0 {
                        let pad_top = box_node.padding_top;
                        fixes.push((idx, pad_top + dy));
                    }
                }
            }
            continue;
        };
        // margin 折叠：max(prev mb, my mt)（Px/长度解析，% margin 对 abspos 静态位记 0）。
        let my_mt = resolve_abspos_real_length(&style.margin_top, &style.font_size, 0.0, 0.0).unwrap_or(0.0);
        let prev_mb = prev
            .node_id
            .and_then(|id| styles.get(&id))
            .and_then(|s| resolve_abspos_real_length(&s.margin_bottom, &s.font_size, 0.0, 0.0))
            .unwrap_or(0.0);
        let collapsed = prev_mb.max(my_mt);
        fixes.push((idx, prev.y + prev.height + collapsed));
    }
    for (idx, y) in fixes {
        box_node.children[idx].y = y;
    }
    for (idx, x) in fixes_x {
        box_node.children[idx].x = x;
    }
    for child in &mut box_node.children {
        // R4017 gate（A/B 实证）：容器子树含 float 时不介入——float 语境的 abspos 静态位
        // 由 float 避让参与（position-absolute-dynamic-static-position-floats-001/004、
        // multicol-spanner-007 翻红实证），简单「前 block 兄弟 margin-box 底」公式不适用。
        if !subtree_has_float(child) {
            fix_abspos_static_position(child, styles);
        }
    }
}

/// rk503c3：子 grid-placement 四 longhand（row/col start/end）全 auto——全 auto
/// 落位域才走 content-edge 静态位；definite 落位（grid-area 等）由 taffy 落位区
/// 对齐承接（grid-abspos-staticpos-* 族 16 案全绿，不动）。
pub(super) fn grid_placement_all_auto(style: &ComputedStyle) -> bool {
    use zero_style_system::property::types::GridLineValue;
    matches!(style.grid_row_start, GridLineValue::Auto)
        && matches!(style.grid_row_end, GridLineValue::Auto)
        && matches!(style.grid_column_start, GridLineValue::Auto)
        && matches!(style.grid_column_end, GridLineValue::Auto)
}

#[derive(Clone, Copy)]
enum GridStaticAlignKind {
    Start,
    Center { safe: bool },
    End { safe: bool },
}

/// CSS Box Alignment 3 §align-abspos + CSS Grid 2 §10.2：将有效块轴对齐关键字归类为
/// content box 内的 start / center / end。
fn grid_static_align_kind(v: &AlignmentValue) -> Option<GridStaticAlignKind> {
    match v {
        AlignmentValue::Auto
        | AlignmentValue::Normal
        | AlignmentValue::SafeNormal
        | AlignmentValue::UnsafeNormal
        | AlignmentValue::Stretch
        | AlignmentValue::Start
        | AlignmentValue::SafeStart
        | AlignmentValue::FlexStart
        | AlignmentValue::SafeFlexStart
        | AlignmentValue::UnsafeFlexStart
        | AlignmentValue::SelfStart
        | AlignmentValue::Baseline => Some(GridStaticAlignKind::Start),
        AlignmentValue::Center | AlignmentValue::UnsafeCenter => Some(GridStaticAlignKind::Center { safe: false }),
        AlignmentValue::SafeCenter => Some(GridStaticAlignKind::Center { safe: true }),
        AlignmentValue::End
        | AlignmentValue::UnsafeEnd
        | AlignmentValue::FlexEnd
        | AlignmentValue::UnsafeFlexEnd
        | AlignmentValue::SelfEnd
        | AlignmentValue::LastBaseline => Some(GridStaticAlignKind::End { safe: false }),
        AlignmentValue::SafeEnd | AlignmentValue::SafeFlexEnd | AlignmentValue::SafeSelfEnd => {
            Some(GridStaticAlignKind::End { safe: true })
        }
        _ => None,
    }
}

/// CSS Box Alignment 3 §align-abspos：justify-self（水平 LTR）归类。
fn grid_static_justify_self_kind(v: &JustifySelfValue) -> Option<GridStaticAlignKind> {
    match v {
        JustifySelfValue::Auto
        | JustifySelfValue::Normal
        | JustifySelfValue::SafeNormal
        | JustifySelfValue::UnsafeNormal
        | JustifySelfValue::Stretch
        | JustifySelfValue::Start
        | JustifySelfValue::SafeStart
        | JustifySelfValue::FlexStart
        | JustifySelfValue::SafeFlexStart
        | JustifySelfValue::UnsafeFlexStart
        | JustifySelfValue::SelfStart
        | JustifySelfValue::Left
        | JustifySelfValue::SafeLeft
        | JustifySelfValue::UnsafeLeft
        | JustifySelfValue::Baseline => Some(GridStaticAlignKind::Start),
        JustifySelfValue::Center | JustifySelfValue::UnsafeCenter => Some(GridStaticAlignKind::Center { safe: false }),
        JustifySelfValue::SafeCenter => Some(GridStaticAlignKind::Center { safe: true }),
        JustifySelfValue::End
        | JustifySelfValue::FlexEnd
        | JustifySelfValue::UnsafeFlexEnd
        | JustifySelfValue::SelfEnd
        | JustifySelfValue::Right
        | JustifySelfValue::UnsafeRight
        | JustifySelfValue::LastBaseline => Some(GridStaticAlignKind::End { safe: false }),
        JustifySelfValue::SafeEnd | JustifySelfValue::SafeFlexEnd | JustifySelfValue::SafeSelfEnd => {
            Some(GridStaticAlignKind::End { safe: true })
        }
    }
}

/// CSS Box Alignment 3 §align-abspos：justify-items（水平 LTR）归类。
fn grid_static_justify_items_kind(
    v: &zero_style_system::property::types::JustifyItemsValue,
) -> Option<GridStaticAlignKind> {
    use zero_style_system::property::types::JustifyItemsValue;
    match v {
        JustifyItemsValue::Auto
        | JustifyItemsValue::Normal
        | JustifyItemsValue::SafeNormal
        | JustifyItemsValue::UnsafeNormal
        | JustifyItemsValue::Legacy
        | JustifyItemsValue::Stretch
        | JustifyItemsValue::Start
        | JustifyItemsValue::SafeStart
        | JustifyItemsValue::FlexStart
        | JustifyItemsValue::SafeFlexStart
        | JustifyItemsValue::UnsafeFlexStart
        | JustifyItemsValue::SelfStart
        | JustifyItemsValue::Left
        | JustifyItemsValue::SafeLeft
        | JustifyItemsValue::UnsafeLeft
        | JustifyItemsValue::LegacyLeft
        | JustifyItemsValue::Baseline => Some(GridStaticAlignKind::Start),
        JustifyItemsValue::Center | JustifyItemsValue::UnsafeCenter | JustifyItemsValue::LegacyCenter => {
            Some(GridStaticAlignKind::Center { safe: false })
        }
        JustifyItemsValue::SafeCenter => Some(GridStaticAlignKind::Center { safe: true }),
        JustifyItemsValue::End
        | JustifyItemsValue::FlexEnd
        | JustifyItemsValue::UnsafeFlexEnd
        | JustifyItemsValue::SelfEnd
        | JustifyItemsValue::Right
        | JustifyItemsValue::UnsafeRight
        | JustifyItemsValue::LegacyRight
        | JustifyItemsValue::LastBaseline => Some(GridStaticAlignKind::End { safe: false }),
        JustifyItemsValue::SafeEnd | JustifyItemsValue::SafeFlexEnd | JustifyItemsValue::SafeSelfEnd => {
            Some(GridStaticAlignKind::End { safe: true })
        }
    }
}

/// 在 grid 容器 content box 内按对齐方式计算静态位（相对 content box 原点）。
fn grid_static_aligned_offset(
    kind: Option<GridStaticAlignKind>,
    container_content_size: f32,
    child_size: f32,
    margin_start: &LengthValue,
    margin_end: &LengthValue,
    font_size: &LengthValue,
) -> Option<f32> {
    let kind = kind?;
    let ms = grid_static_margin_offset(margin_start, font_size)?;
    match kind {
        GridStaticAlignKind::Start => Some(ms),
        GridStaticAlignKind::Center { safe } => {
            let me = grid_static_margin_offset(margin_end, font_size)?;
            let free = container_content_size - (child_size + ms + me);
            let offset = if safe { (free / 2.0).max(0.0) } else { free / 2.0 };
            Some(offset + ms)
        }
        GridStaticAlignKind::End { safe } => {
            let me = grid_static_margin_offset(margin_end, font_size)?;
            let free = container_content_size - (child_size + ms + me);
            let offset = if safe { free.max(0.0) } else { free };
            Some(offset + ms)
        }
    }
}

/// rk503c3：margin 偏移（CSS2 §10.3.7 inset auto 域 auto margin 取 0）——
/// Percentage/关键字 margin 不复刻 taffy % 解析，返回 None 该轴跳过；definite
/// margin 用 abspos 既有长度解析（探针 C 实证与 taffy 现值幂等）。
fn grid_static_margin_offset(value: &LengthValue, font_size: &LengthValue) -> Option<f32> {
    match value {
        LengthValue::Auto => Some(0.0),
        LengthValue::Percentage(_) | LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_) => {
            None
        }
        other => resolve_abspos_real_length(other, font_size, 0.0, 0.0),
    }
}

/// R4155b：直挂 abspos（parent 即 CB）的 `width/height: stretch` 收尾——taffy 直接
/// 管理 CB=parent 的 abspos，converter Stretch→auto 后走进 replaced attr 回退
///（positioned-replaced-2：canvas `width:stretch; height:stretch; top:50; left:50`
/// 在 150×150 CB 内应 100×100，旧 0×0）。语义（css-sizing-4 §6.2）：stretch =
/// 可用空间填充——inset 一侧 definite 时 = cb − definite inset；双侧 auto =
/// 静态位置到对侧缘（由 nested-CB pass 的 margin 链臂处理，此处补直接子）。
pub(super) fn stretch_abspos_direct_cb(box_node: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    if std::env::var("ZW_ABSPOS_STRETCH").as_deref() == Ok("0") {
        return;
    }
    fn walk(box_node: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
        use zero_css_parser::values::LengthValue;
        // R-k191 门一：本 pass 语义是「parent 即 CB」（直挂 abspos）——box_node 非
        // positioned 时其 abspos 子的 spec CB 在别处（嵌套形：positioned 祖先隔
        // static 中间层，或 ICB），按本盒尺寸套公式会把 static 父当 CB 覆写错值
        //（stretch-inline-size-002 系：.cb(relative) > div.vlr(static) > .test(abspos)，
        // wrapper 宽 50 被当 CB → 恒 45/50 覆写，嵌套域归
        // apply_abspos_stretch_fit_adjustments（5a.1.7，声明计算 CB）所有）。
        let parent_positioned = box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|cs| !matches!(cs.position, zero_css_parser::values::PositionValue::Static));
        let cb_w = (box_node.width - box_node.border_left - box_node.border_right).max(0.0);
        let cb_h = (box_node.height - box_node.border_top - box_node.border_bottom).max(0.0);
        let mut changed = false;
        for child in &mut box_node.children {
            if !(child.is_absolute || child.is_fixed) {
                continue;
            }
            let Some(style) = child.node_id.and_then(|nid| styles.get(&nid)) else {
                continue;
            };
            // R-k191 门二：垂直书写子跳过——style.width/height 槽是逻辑值
            //（width 槽 = inline-size，垂直盒的物理轴 = 高度轴），本 pass 按物理轴
            // 直写会写错轴；垂直子的两轴 stretch 由 5a.1.7 声明驱动 walk
            //（apply_abspos_stretch_fit_adjustments）按元素 WM 映射物理轴处理。
            if parent_positioned && style.writing_mode.is_vertical_block_flow() {
                continue;
            }
            if !parent_positioned {
                // 嵌套/static 父域：stretch 修正不在本 pass 职责内（门一注）。
                continue;
            }
            // css-sizing-4 §6.2 / CSS2 §10.3.7：abspos stretch 端 margin-box 填充
            // CB padding-box——width 求值须扣自身 inline 轴 margin
            //（stretch-alias-inline-size-001：inset-inline:0 期望 55=padding-box
            // 60−margin 5，旧 60 恒差 15 形）。
            let ml_px = resolve_abspos_real_length(&style.margin_left, &style.font_size, cb_w, cb_h).unwrap_or(0.0);
            let mr_px = resolve_abspos_real_length(&style.margin_right, &style.font_size, cb_w, cb_h).unwrap_or(0.0);
            if matches!(style.width, LengthValue::Stretch)
                && (resolve_abspos_real_length(&style.left, &style.font_size, cb_w, cb_h).is_some()
                    || resolve_abspos_real_length(&style.right, &style.font_size, cb_w, cb_h).is_some())
            {
                // inset 至少一侧 definite——stretch = cb − left − right − margins
                //（auto inset = 0；inset:50px 双侧 definite 时 200−50−50=100）。
                // R-k204 frame 防线（css-sizing-4 #stretch-negative「stretch sizes
                // can't result in a negative content size」）：inset 推过 CB 远缘时
                // 填充解为负，border-box 下限 = 自身 frame（5a.1.7 R-k191 臂
                // `.max(frame)` 同式）。旧 `.max(0.0)` 清零整个 border-box（got 0）
                // 且 content 清零令下游 5a.1.7 的 frame 反推恒 0、target 恒 0——
                // stretch-inline-size-001 inset 55px 行期望 10 = frame 实证。
                let frame_w = child.border_left + child.border_right + child.padding_left + child.padding_right;
                let left_px = resolve_abspos_real_length(&style.left, &style.font_size, cb_w, cb_h).unwrap_or(0.0);
                let right_px = resolve_abspos_real_length(&style.right, &style.font_size, cb_w, cb_h).unwrap_or(0.0);
                let new_w = (cb_w - left_px - right_px - ml_px - mr_px).max(frame_w);
                if (child.width - new_w).abs() > 0.5 {
                    if std::env::var("R4155_TRACE").is_ok() {
                        eprintln!("[r4155b] W child={:?} {}->{}", child.node_id, child.width, new_w);
                    }
                    // right definite（left auto）时盒右缘对齐 CB 右缘−right——w 变化后
                    // x 回移 delta 保位右缘（taffy 按旧 w 定位；H 轴 bottom-definite
                    // y 回移同镜像）。R-k192：本 pass 前置于 5a.1.7 后，中态端边保位
                    // 是 5a.1.7 端侧 inset `x += old − target` 不变式的链上前提。
                    if matches!(style.left, LengthValue::Auto)
                        && resolve_abspos_real_length(&style.right, &style.font_size, cb_w, cb_h).is_some()
                    {
                        child.x -= new_w - child.width;
                    }
                    child.width = new_w;
                    child.content_width =
                        (new_w - child.border_left - child.border_right - child.padding_left - child.padding_right)
                            .max(0.0);
                    changed = true;
                }
            }
            // css-sizing-4 §6.2：双侧 auto inset + stretch = 静态位置伸到 CB
            // padding-box 远端（margin-box 填充）——stretch-alias-inline-size-001
            // auto inset 期望 50=（padding-box 远端 62−静态 x 7−margin 5），
            // 旧实现不介入塌自身盒（got 10）。child.x/y 已由 taffy 静态位求解。
            if matches!(style.width, LengthValue::Stretch)
                && resolve_abspos_real_length(&style.left, &style.font_size, cb_w, cb_h).is_none()
                && resolve_abspos_real_length(&style.right, &style.font_size, cb_w, cb_h).is_none()
            {
                let far_edge_x = box_node.x + box_node.border_left + cb_w;
                let new_w = (far_edge_x - child.x - ml_px - mr_px).max(0.0);
                if (child.width - new_w).abs() > 0.5 && new_w > 0.5 {
                    if std::env::var("R4155_TRACE").is_ok() {
                        eprintln!("[r4155b] W-static child={:?} {}->{}", child.node_id, child.width, new_w);
                    }
                    child.width = new_w;
                    child.content_width =
                        (new_w - child.border_left - child.border_right - child.padding_left - child.padding_right)
                            .max(0.0);
                    changed = true;
                }
            }
            let mt_px = resolve_abspos_real_length(&style.margin_top, &style.font_size, cb_w, cb_h).unwrap_or(0.0);
            let mb_px = resolve_abspos_real_length(&style.margin_bottom, &style.font_size, cb_w, cb_h).unwrap_or(0.0);
            if matches!(style.height, LengthValue::Stretch)
                && (resolve_abspos_real_length(&style.top, &style.font_size, cb_w, cb_h).is_some()
                    || resolve_abspos_real_length(&style.bottom, &style.font_size, cb_w, cb_h).is_some())
            {
                let top_px = resolve_abspos_real_length(&style.top, &style.font_size, cb_w, cb_h).unwrap_or(0.0);
                let bottom_px = resolve_abspos_real_length(&style.bottom, &style.font_size, cb_w, cb_h).unwrap_or(0.0);
                // R-k204 frame 防线同 width 侧（#stretch-negative；旧 `.max(0.0)`
                // 清零 border-box 并毒化 5a.1.7 frame 反推）。
                let frame_h = child.border_top + child.border_bottom + child.padding_top + child.padding_bottom;
                let new_h = (cb_h - top_px - bottom_px - mt_px - mb_px).max(frame_h);
                if (child.height - new_h).abs() > 0.5 {
                    if std::env::var("R4155_TRACE").is_ok() {
                        eprintln!("[r4155b] H child={:?} {}->{}", child.node_id, child.height, new_h);
                    }
                    // bottom definite（top auto）时盒底对齐 cb_bottom−bottom——h 变化后
                    // y 须回移 delta（taffy 按旧 h 定位；abspos-2 h 0→100 应上移 100）。
                    if matches!(style.top, LengthValue::Auto)
                        && resolve_abspos_real_length(&style.bottom, &style.font_size, cb_w, cb_h).is_some()
                    {
                        child.y -= new_h - child.height;
                    }
                    child.height = new_h;
                    child.content_height =
                        (new_h - child.border_top - child.border_bottom - child.padding_top - child.padding_bottom)
                            .max(0.0);
                    changed = true;
                }
            }
            // 垂直轴 auto inset + stretch：静态 y 伸到 CB padding-box 底缘（margin-box）。
            if matches!(style.height, LengthValue::Stretch)
                && resolve_abspos_real_length(&style.top, &style.font_size, cb_w, cb_h).is_none()
                && resolve_abspos_real_length(&style.bottom, &style.font_size, cb_w, cb_h).is_none()
            {
                let far_edge_y = box_node.y + box_node.border_top + cb_h;
                let new_h = (far_edge_y - child.y - mt_px - mb_px).max(0.0);
                if (child.height - new_h).abs() > 0.5 && new_h > 0.5 {
                    if std::env::var("R4155_TRACE").is_ok() {
                        eprintln!(
                            "[r4155b] H-static child={:?} {}->{}",
                            child.node_id, child.height, new_h
                        );
                    }
                    child.height = new_h;
                    child.content_height =
                        (new_h - child.border_top - child.border_bottom - child.padding_top - child.padding_bottom)
                            .max(0.0);
                    changed = true;
                }
            }
        }
        changed
    }
    // 自顶向下：parent 先定型（taffy 输出已终态，此处只读尺寸），再处理其 abspos 子。
    fn rec(box_node: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
        walk(box_node, styles);
        for child in &mut box_node.children {
            rec(child, styles);
        }
    }
    rec(box_node, styles);
}

/// k267 face 判别字面（电池 FM 门 rodata 探针，`#[used]` 防链接裁除——先例
/// GLBREAK_FACE_MARKER）。
#[used]
static K267_DIRECT_CALC_INSET_FACE: &str = "ZW-K267-DIRECT-CALC-INSET-FACE1";

/// k267（css-values-4 §8.1.2 calc 混合单位 + CSS2 §10.3.7/§10.6.4 定位方程）：直挂
/// abspos（parent 即 CB）的**含 % calc inset** 定位重解析。
///
/// converter `convert_length_to_lpa` Calc 臂只保留 % 项（taffy LengthPercentageAuto
/// 无 px+% 混合表示，R4136 margin 同谱系），直父 positioned 场景 taffy 直解 inset
/// 丢 px 偏移——`left: calc(50% - 25px)` 渲染为纯 50%（zzz-k267 探针：50px CB
/// got 25px 应 0px）。视口-CB（R5465）/根-CB（11.7）/隔层 nested-CB（R3858）三域
/// 已有 [`resolve_abspos_calc_inset`] 全式求值，唯直挂域缺口；本 pass 补齐（R4155b
/// `stretch_abspos_direct_cb` 直挂同域先例）。margin 方程（R5376）/rtl 过约束
/// （R5377）镜像 nested-CB pass 臂。
///
/// 域门（零漂移面）：仅 absolute（fixed 走视口/fixed-CB 链既有 pass）；仅对应轴
/// inset 为含 % Calc 时重写该轴——px/裸 %/auto inset taffy 直解已正确（zzz-k267
/// bare-% 臂实证），不动；多列映射子跳过（oof_static_mapped，R5139 同门）。
/// FIXME: `width:auto` + 双侧 calc-% inset 的 stretch 尺寸域同丢 px 偏移，本刀不触
///（corpus calc-interpolation target 定宽不触；taffy 直解 % 域既有行为保持）。
///
/// kill-switch `ZW_ABSPOS_DIRECT_CALC_INSET=0` 回退（入口读一次，bench-gate
/// 递归热路径不逐节点 env 查询——R5465 同款）。
pub(super) fn reposition_abspos_direct_cb_calc_insets(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    viewport_width: f32,
    viewport_height: f32,
) {
    fn walk(
        box_node: &mut LayoutBox,
        current_box_origin_x: f32,
        current_box_origin_y: f32,
        styles: &HashMap<NodeId, ComputedStyle>,
        viewport_width: f32,
        viewport_height: f32,
    ) {
        use zero_css_parser::values::LengthValue;
        let box_is_cb = box_node.is_abspos_cb;
        // R5377：CB direction 取本盒（§10.3.7 过约束按 CB direction 选边）。
        let cb_is_rtl = box_node
            .node_id
            .and_then(|nid| styles.get(&nid))
            .is_some_and(|s| matches!(s.direction, zero_style_system::property::types::DirectionValue::Rtl));
        // CB padding-box（nested-CB pass 递归同式：origin=border-box 原点+border，
        // 尺寸=width−双边框）。
        let cb_origin_x = current_box_origin_x + box_node.border_left;
        let cb_origin_y = current_box_origin_y + box_node.border_top;
        let cb_width = (box_node.width - box_node.border_left - box_node.border_right).max(0.0);
        let cb_height = (box_node.height - box_node.border_top - box_node.border_bottom).max(0.0);
        for child in &mut box_node.children {
            if box_is_cb
                && child.is_absolute
                && !child.oof_static_mapped
                && let Some(style) = child.node_id.and_then(|nid| styles.get(&nid))
            {
                // k267 域门：对应轴 inset 为含 % Calc 才重写该轴（px/裸 % taffy 直解
                // 已正确，零漂移）。
                let pct_calc = |v: &LengthValue| matches!(v, LengthValue::Calc(e) if crate::converter::calc_expr_contains_percentage(e));
                if pct_calc(&style.left) {
                    // CSS2 §10.3.7 定位方程镜像 nested-CB pass 臂（margin 方程 R5376 /
                    // rtl 过约束 R5377 同款）。
                    if let Some(px) = resolve_abspos_calc_inset(
                        &style.left,
                        &style.font_size,
                        cb_width,
                        viewport_width,
                        viewport_height,
                    ) {
                        let ml_px =
                            resolve_abspos_real_length(&style.margin_left, &style.font_size, cb_width, cb_height)
                                .unwrap_or(0.0);
                        let ml_used = solved_auto_margin_left(style, cb_width, px, child).unwrap_or(ml_px);
                        let x_rel = if cb_is_rtl {
                            rtl_overconstrained_right_anchor(style, cb_width, px, child)
                        } else {
                            None
                        }
                        .unwrap_or(px + ml_used);
                        child.x =
                            cb_origin_x + x_rel - current_box_origin_x - box_node.border_left - box_node.padding_left;
                    }
                } else if pct_calc(&style.right) && matches!(style.left, LengthValue::Auto) {
                    // 右缘锚（§10.3.18 rule 2）镜像 nested-CB pass 臂：盒右缘 = CB 右
                    // − right − margin-right。
                    if let Some(right_px) = resolve_abspos_calc_inset(
                        &style.right,
                        &style.font_size,
                        cb_width,
                        viewport_width,
                        viewport_height,
                    ) {
                        let mr_px =
                            resolve_abspos_real_length(&style.margin_right, &style.font_size, cb_width, cb_height)
                                .unwrap_or(0.0);
                        let target_x = cb_origin_x + cb_width - right_px - mr_px - child.width;
                        child.x = target_x - current_box_origin_x - box_node.border_left - box_node.padding_left;
                    }
                }
                if pct_calc(&style.top) {
                    // CSS2 §10.6.4 同方程（垂直轴无 rtl 选边；nested-CB pass 同构）。
                    if let Some(px) = resolve_abspos_calc_inset(
                        &style.top,
                        &style.font_size,
                        cb_height,
                        viewport_width,
                        viewport_height,
                    ) {
                        let mt_px =
                            resolve_abspos_real_length(&style.margin_top, &style.font_size, cb_width, cb_height)
                                .unwrap_or(0.0);
                        child.y = cb_origin_y + px + mt_px
                            - current_box_origin_y
                            - box_node.border_top
                            - box_node.padding_top;
                    }
                } else if pct_calc(&style.bottom) && matches!(style.top, LengthValue::Auto) {
                    // 下缘锚（§10.3.18 rule 2）镜像 nested-CB pass 臂。
                    if let Some(bottom_px) = resolve_abspos_calc_inset(
                        &style.bottom,
                        &style.font_size,
                        cb_height,
                        viewport_width,
                        viewport_height,
                    ) {
                        let mb_px =
                            resolve_abspos_real_length(&style.margin_bottom, &style.font_size, cb_width, cb_height)
                                .unwrap_or(0.0);
                        let target_y = cb_origin_y + cb_height - bottom_px - mb_px - child.height;
                        child.y = target_y - current_box_origin_y - box_node.border_top - box_node.padding_top;
                    }
                }
            }
            // 递归原点累积（nested-CB pass 同式：child 坐标相对本盒 content）。
            let child_box_origin_x = current_box_origin_x + box_node.border_left + box_node.padding_left + child.x;
            let child_box_origin_y = current_box_origin_y + box_node.border_top + box_node.padding_top + child.y;
            walk(
                child,
                child_box_origin_x,
                child_box_origin_y,
                styles,
                viewport_width,
                viewport_height,
            );
        }
    }
    if std::env::var("ZW_ABSPOS_DIRECT_CALC_INSET").as_deref() == Ok("0") {
        return;
    }
    walk(box_node, 0.0, 0.0, styles, viewport_width, viewport_height);
}

/// 子树是否含 float 盒（R3929 同款谓词语义——float 参与 static position/可用宽计算）。
pub(super) fn subtree_has_float(b: &LayoutBox) -> bool {
    if b.float != zero_css_parser::values::FloatValue::None {
        return true;
    }
    b.children.iter().any(subtree_has_float)
}

// 参数为几何元组/映射束（_inner_m 同款 allow 先例），打包反失可读性。
#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_abspos_against_nested_cb_inner(
    box_node: &mut LayoutBox,
    current_box_origin_x: f32,
    current_box_origin_y: f32,
    cb: Option<(f32, f32, f32, f32, bool, bool)>,
    fixed_cb: Option<(f32, f32, f32, f32, bool, bool)>,
    grid_cbs: Option<&HashMap<NodeId, GridGapGeometry>>,
    styles: &HashMap<NodeId, ComputedStyle>,
    enabled: bool,
) {
    resolve_abspos_against_nested_cb_inner_m(
        box_node,
        current_box_origin_x,
        current_box_origin_y,
        (0.0, 0.0),
        cb,
        fixed_cb,
        grid_cbs,
        None,
        styles,
        enabled,
    )
}

/// R4155：带 margin 链的变体——current_box_origin 累积只含 border/padding/x（margin
/// 在盒外），静态位置语义（css-sizing §static position）须含祖先 margin；margin 链仅
/// Stretch 臂消费（其余 inset 算术保持既有口径防回归）。
// CSSOM-INSETS v2 加 fixed_cb 后 8/7 越 clippy 阈（canvas crate 同型 walk fn 同款
// allow 先例）——参数为几何元组束，打包反失可读性，allow 为最小面。
#[allow(clippy::too_many_arguments)]
fn resolve_abspos_against_nested_cb_inner_m(
    box_node: &mut LayoutBox,
    current_box_origin_x: f32,
    current_box_origin_y: f32,
    margin_chain: (f32, f32),
    cb: Option<(f32, f32, f32, f32, bool, bool)>,
    fixed_cb: Option<(f32, f32, f32, f32, bool, bool)>,
    grid_cbs: Option<&HashMap<NodeId, GridGapGeometry>>,
    grid_cb: Option<&GridCbCtx>,
    styles: &HashMap<NodeId, ComputedStyle>,
    enabled: bool,
) {
    let (margin_chain_x, margin_chain_y) = margin_chain;
    use zero_css_parser::values::LengthValue;
    if !enabled {
        return;
    }
    let box_is_positioned = box_node.is_abspos_cb;
    // CSSOM-INSETS v2（census 根因④）：本盒是否 fixed-CB（transform/filter/containment
    //）——fixed 直挂子 taffy 基=本盒 padding 盒恰 CB 不触；更深 static 包装层子按
    // 本盒 padding 盒（下传 child_fixed_cb）重解析。
    let box_self_is_fixed_cb = box_node
        .node_id
        .and_then(|nid| styles.get(&nid))
        .is_some_and(is_fixed_cb_ancestor);
    // R4408：**inline CB** 直接子重解析臂（实验态 ZW_MIXED_BARE_TEXT=1 同门，随门开走
    // default）——taffy 对 abs 子的 CB 解析发生在**第一趟**，而 inline CB 盒（span[relative]
    // 等）在 taffy 后还会收缩（R372/IFC shrink 仅作用于 inline 族；块级盒 taffy 宽即终值
    // 无过期问题），直接子的 taffy 值基于过期拉伸宽（slice-inline-fragmentation-002：
    // span[relative] 176，其 abs div taffy 按 784 stretch = 789 实证）。
    // 首轮无差别重解析实测 −20（34 案翻红）：块级 CB 的 taffy 基与 walk CB 基在 margin
    // 链/盒形上并不重合，重算反而打掉正确值——收窄为仅 inline CB（过期域恰为 inline 族），
    // 块级 CB 维持旧跳过。重解析公式从 cb+insets 重算。
    let direct_cb_reresolve = std::env::var("ZW_MIXED_BARE_TEXT").as_deref() != Ok("0")
        && box_node
            .node_id
            .and_then(|nid| styles.get(&nid))
            .is_some_and(|s| matches!(s.display, zero_css_parser::values::DisplayValue::Inline));
    for child in &mut box_node.children {
        // 仅当已有 positioned 祖先 CB 时重解析；default 下本盒即 CB（直接子场景）维持
        // 旧跳过（taffy 基解析）。R3902：box_is_positioned 实为 is_abspos_cb——
        // contain:layout/paint 盒同样是 CB，其间层不再被视为「static 中间层」。
        // CSSOM-INSETS v2（2026-11-22 census 根因④）：fixed 子按 **fixed-CB 链**
        //（[`is_fixed_cb_ancestor`]＝transform/filter/containment，CSS §10.1/CSS
        // Transforms §3——positioned 非 transformed 祖先不停 fixed）重解析；直挂
        // fixed-CB 的维持旧跳过（taffy 基=父 padding 盒恰 CB，探针直挂 spec-perfect）。
        // absolute 与 fixed 各取本类 CB（本盒为 fixed-CB 时 fixed 直挂不触）；
        // fixed_cb=None（链上无 fixed-CB）不触——视口链 fixed 由 11.5/11.6 视口 pass
        // 与 adjust_fixed_to_viewport 承接，防双应用。
        let child_cb_ctx = if child.is_absolute {
            if direct_cb_reresolve || !box_is_positioned {
                cb
            } else {
                None
            }
        } else if child.is_fixed {
            if box_self_is_fixed_cb { None } else { fixed_cb }
        } else {
            None
        };
        if let Some((cb_origin_x, cb_origin_y, cb_width, cb_height, cb_is_rtl, cb_spec_all_px)) = child_cb_ctx
            && (child.is_absolute || child.is_fixed)
            && let Some(style) = child.node_id.and_then(|nid| styles.get(&nid))
        {
            // R-k500（css-grid-1 §9.1）：CB 生成自 grid 容器时，absolute 后代 CB 按
            // grid-placement 属性求 grid area rect（definite 正数线 → 轨道偏移，auto
            // 线 → padding 缘；§8.3.1 冲突处理）。仅 absolute：fixed 走 fixed-CB 链
            //（transform/filter/containment）域不同不触。placement 全 auto 时求出即
            // 原 padding-box CB（恒等）。
            let (cb_origin_x, cb_origin_y, cb_width, cb_height) = if child.is_absolute {
                grid_cb
                    .map(|g| grid_cb_area_rect(g, style, cb_origin_x, cb_origin_y, cb_width, cb_height))
                    .unwrap_or((cb_origin_x, cb_origin_y, cb_width, cb_height))
            } else {
                (cb_origin_x, cb_origin_y, cb_width, cb_height)
            };
            // 百分比尺寸：相对 CB（R1227 box-sizing 感知，同 root-CB pass）。
            if let LengthValue::Percentage(p) = &style.width {
                let is_bb = matches!(style.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox);
                let (w, cw) = resolve_abspos_pct(
                    *p as f32,
                    cb_width,
                    child.border_left,
                    child.border_right,
                    child.padding_left,
                    child.padding_right,
                    is_bb,
                );
                child.width = w;
                child.content_width = cw;
            }
            if let LengthValue::Percentage(p) = &style.height {
                let is_bb = matches!(style.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox);
                let (h, ch) = resolve_abspos_pct(
                    *p as f32,
                    cb_height,
                    child.border_top,
                    child.border_bottom,
                    child.padding_top,
                    child.padding_bottom,
                    is_bb,
                );
                child.height = h;
                child.content_height = ch;
            }
            // auto 尺寸 + 全长度 inset → stretch（§10.3.18/§10.6.4，仅非替换）。
            // CSSOM-INSETS v2 census 根因①②：inset 解析走 resolve_abspos_inset_px
            //（% 按 CB 轴解析——旧 resolve_abspos_real_length 对 Percentage 返 None
            // 整臂跳过，taffy 静父基尺寸漏出；Calc 同臂接 R5465 基）。
            if matches!(style.width, LengthValue::Auto)
                && !child.is_replaced
                && let (Some(left), Some(right)) = (
                    resolve_abspos_inset_px(&style.left, &style.font_size, cb_width, cb_width, cb_height),
                    resolve_abspos_inset_px(&style.right, &style.font_size, cb_width, cb_width, cb_height),
                )
            {
                child.width = (cb_width - left - right).max(0.0);
                child.content_width =
                    (child.width - child.border_left - child.border_right - child.padding_left - child.padding_right)
                        .max(0.0);
            }
            if matches!(style.height, LengthValue::Auto)
                && !child.is_replaced
                && let (Some(top), Some(bottom)) = (
                    resolve_abspos_inset_px(&style.top, &style.font_size, cb_height, cb_width, cb_height),
                    resolve_abspos_inset_px(&style.bottom, &style.font_size, cb_height, cb_width, cb_height),
                )
            {
                child.height = (cb_height - top - bottom).max(0.0);
                child.content_height =
                    (child.height - child.border_top - child.border_bottom - child.padding_top - child.padding_bottom)
                        .max(0.0);
            }
            // left/top（% 或长度）：目标视口绝对坐标 = cb_origin + inset，转回父相对坐标。
            if let LengthValue::Percentage(p) = &style.left {
                child.x = cb_origin_x + *p as f32 / 100.0 * cb_width
                    - current_box_origin_x
                    - box_node.border_left
                    - box_node.padding_left;
            }
            if let LengthValue::Percentage(p) = &style.top {
                child.y = cb_origin_y + *p as f32 / 100.0 * cb_height
                    - current_box_origin_y
                    - box_node.border_top
                    - box_node.padding_top;
            }
            // 长度 inset 定位方程计入对应 margin（CSS2 §10.3.7/§10.6.4：盒 margin 缘 =
            // cb_origin + inset，边盒位再 + margin；同 root-CB pass），auto/百分比 margin
            // 不计。旧写点丢 margin——abspos-non-replaced-width-margin-000 实证：ltr 锚
            // 丢 +ml（53 应 70）、right 锚丢 −mr（515 应 496）。
            let margin_left_px =
                resolve_abspos_real_length(&style.margin_left, &style.font_size, cb_width, cb_height).unwrap_or(0.0);
            let margin_top_px =
                resolve_abspos_real_length(&style.margin_top, &style.font_size, cb_width, cb_height).unwrap_or(0.0);
            // calc/% inset 定位臂同接线（v2 census 根因②：旧 resolve_abspos_real_length
            // Calc 无 parent_length 基塌 0，left 锚误落 CB 左缘；INSETS-V3：% 值走
            // inset_px 统一解析，使 R5377 rtl 过约束选边覆盖 % 形）。
            if let Some(px) = resolve_abspos_inset_px(&style.left, &style.font_size, cb_width, cb_width, cb_height) {
                // R5376（CSS2 §10.3.7）：left/width/right 全 definite 时 auto ml 按方程求解
                //（helper 文档）；width:auto / right:auto / 非 auto margin 回退旧口径。
                let ml_used = solved_auto_margin_left(style, cb_width, px, child).unwrap_or(margin_left_px);
                // R5377（CSS2 §10.3.7 过约束）：rtl CB 忽略 left、按 right 边锚定（ltr
                // 忽略 right = 左锚既有口径；helper 文档）。
                let x_rel = if cb_is_rtl {
                    rtl_overconstrained_right_anchor(style, cb_width, px, child)
                } else {
                    None
                }
                .unwrap_or(px + ml_used);
                child.x = cb_origin_x + x_rel - current_box_origin_x - box_node.border_left - box_node.padding_left;
            }
            if let Some(px) = resolve_abspos_calc_inset(&style.top, &style.font_size, cb_height, cb_width, cb_height) {
                child.y = cb_origin_y + px + margin_top_px
                    - current_box_origin_y
                    - box_node.border_top
                    - box_node.padding_top;
            }
            // right/bottom 且 left/top 为 auto：右/下边对齐 CB 右/下缘（§10.3.18 rule 2），
            // 对应 margin 同计入方程（盒右缘 = CB 右 − right − margin-right）。
            if matches!(style.left, LengthValue::Auto)
                && let Some(right) =
                    resolve_abspos_calc_inset(&style.right, &style.font_size, cb_width, cb_width, cb_height)
            {
                let margin_right_px =
                    resolve_abspos_real_length(&style.margin_right, &style.font_size, cb_width, cb_height)
                        .unwrap_or(0.0);
                let target_x = cb_origin_x + cb_width - right - margin_right_px - child.width;
                child.x = target_x - current_box_origin_x - box_node.border_left - box_node.padding_left;
            }
            if matches!(style.top, LengthValue::Auto)
                && let Some(bottom) =
                    resolve_abspos_calc_inset(&style.bottom, &style.font_size, cb_height, cb_width, cb_height)
            {
                let margin_bottom_px =
                    resolve_abspos_real_length(&style.margin_bottom, &style.font_size, cb_width, cb_height)
                        .unwrap_or(0.0);
                let target_y = cb_origin_y + cb_height - bottom - margin_bottom_px - child.height;
                child.y = target_y - current_box_origin_y - box_node.border_top - box_node.padding_top;
            }
            // R4155（css-sizing-4 §6.2 stretch）：abspos 的 `width/height: stretch`——
            // 尺寸 = 从**静态位置**到 CB 对侧缘的可用空间（insets 全 auto 时静态位置
            // 即盒位）。converter 把 Stretch 映射 auto（taffy 无 stretch 关键字），taffy
            // 后此处补解：positioned-replaced-1/2 canvas `width:stretch; height:stretch`
            // 在 150×150 CB 内静态位 (50,50) → 100×100（旧 0×0——replaced 的 auto-size
            // stretch 臂被 `!is_replaced` 排除，converter 又塌 attr 50×25 为 0）。
            // R-k191 域 gate：CB 声明全 Px 时 5a.1.7（apply_abspos_stretch_arm）已按
            // css-sizing-4 约束式（CB padding-box − inset − 两物理 margin，含 CB
            // border 静态位修正）写过——本臂静态口径少扣 margin/end 侧、WM 盲，让位防覆写
            //（stretch-inline-size-003：55 被覆写为 43）。fixed_cb 链恒 false（fixed
            // 不在 5a.1.7 域，保留本臂）。
            if matches!(style.width, LengthValue::Stretch)
                && matches!(style.left, LengthValue::Auto)
                && matches!(style.right, LengthValue::Auto)
                && !cb_spec_all_px
            {
                let child_abs_x = current_box_origin_x
                    + margin_chain_x
                    + box_node.border_left
                    + box_node.padding_left
                    + child.margin_left
                    + child.x;
                let static_offset = child_abs_x - cb_origin_x;
                let new_w = (cb_width - static_offset).max(0.0);
                if (child.width - new_w).abs() > 0.5 {
                    child.width = new_w;
                    child.content_width =
                        (new_w - child.border_left - child.border_right - child.padding_left - child.padding_right)
                            .max(0.0);
                }
            }
            if matches!(style.height, LengthValue::Stretch)
                && matches!(style.top, LengthValue::Auto)
                && matches!(style.bottom, LengthValue::Auto)
                && !cb_spec_all_px
            {
                let child_abs_y = current_box_origin_y
                    + margin_chain_y
                    + box_node.border_top
                    + box_node.padding_top
                    + child.margin_top
                    + child.y;
                let static_offset = child_abs_y - cb_origin_y;
                let new_h = (cb_height - static_offset).max(0.0);
                if (child.height - new_h).abs() > 0.5 {
                    child.height = new_h;
                    child.content_height =
                        (new_h - child.border_top - child.border_bottom - child.padding_top - child.padding_bottom)
                            .max(0.0);
                }
            }
        }

        // 递归：positioned 子成为其后代的最近 positioned 祖先（padding-box = border-box
        // 内缘）；否则继承当前 CB。child 坐标是相对本盒 content 的偏移。
        let child_box_origin_x = current_box_origin_x + box_node.border_left + box_node.padding_left + child.x;
        let child_box_origin_y = current_box_origin_y + box_node.border_top + box_node.padding_top + child.y;
        let child_cb = if child.is_abspos_cb {
            // R5377：CB direction 随 cb 元组穿线（§10.3.7 过约束按 CB direction 选边；
            // positioned 子即其后代 CB）。
            let child_cb_is_rtl = child
                .node_id
                .and_then(|nid| styles.get(&nid))
                .is_some_and(|s| matches!(s.direction, zero_style_system::property::types::DirectionValue::Rtl));
            // R-k191 域标记：CB 声明全 Px → 5a.1.7 已按声明精确重解 stretch，本 walk
            // 的 R4155 静态臂须让位（gate 见 stretch 臂注）。
            let child_cb_spec_all_px = child
                .node_id
                .and_then(|nid| styles.get(&nid))
                .and_then(abspos_spec_cb_ctx)
                .is_some();
            Some((
                child_box_origin_x + child.border_left,
                child_box_origin_y + child.border_top,
                (child.width - child.border_left - child.border_right).max(0.0),
                (child.height - child.border_top - child.border_bottom).max(0.0),
                child_cb_is_rtl,
                child_cb_spec_all_px,
            ))
        } else {
            cb
        };
        // R-k500：本子为 positioned grid 容器 → 捕获 §9.1 grid-CB 上下文（轨道几何 +
        // padding；direction Ltr 且水平块流才建，rtl 线序镜像/竖排轴 FIXME 维持旧
        // 口径）。非 positioned 子继承当前 ctx（CB 盒未变）；positioned 非 grid 容器
        // 查表落空 → None（其 padding 盒为子树 CB）。
        let child_grid_cb = if child.is_abspos_cb {
            grid_cbs
                .and_then(|m| child.node_id.and_then(|nid| m.get(&nid)))
                .and_then(|geo| {
                    child.node_id.and_then(|nid| styles.get(&nid)).and_then(|s| {
                        let native_axis = !s.writing_mode.is_vertical_block_flow()
                            && matches!(s.direction, zero_style_system::property::types::DirectionValue::Ltr);
                        native_axis.then_some(GridCbCtx {
                            geo,
                            pad_left: child.padding_left,
                            pad_top: child.padding_top,
                        })
                    })
                })
        } else {
            grid_cb.copied()
        };
        // fixed-CB 链（census 根因④）：本盒为 fixed-CB → 其 padding 盒成为子树内
        // fixed 后代的 CB（origin=本盒 border-box 原点+border，尺寸=padding 盒，
        // direction 取本盒——R5377 同款 rtl 穿线）；否则继承传入 fixed_cb。域标记恒
        // false：fixed 不在 5a.1.7 域（is_fixed 排除），R4155 臂保留。
        let child_fixed_cb = if box_self_is_fixed_cb {
            let is_rtl = box_node
                .node_id
                .and_then(|nid| styles.get(&nid))
                .is_some_and(|s| matches!(s.direction, zero_style_system::property::types::DirectionValue::Rtl));
            Some((
                current_box_origin_x + box_node.border_left,
                current_box_origin_y + box_node.border_top,
                (box_node.width - box_node.border_left - box_node.border_right).max(0.0),
                (box_node.height - box_node.border_top - box_node.border_bottom).max(0.0),
                is_rtl,
                false,
            ))
        } else {
            fixed_cb
        };
        resolve_abspos_against_nested_cb_inner_m(
            child,
            child_box_origin_x,
            child_box_origin_y,
            (margin_chain_x + child.margin_left, margin_chain_y + child.margin_top),
            child_cb,
            child_fixed_cb,
            grid_cbs,
            child_grid_cb.as_ref(),
            styles,
            enabled,
        );
    }
}

/// R5166（css-position-3 §static-position + css-text-3 line-breaking-019）：行内流 OOF
/// 元素的静态位锚定。
///
/// taffy 对 absolute 子只给 **block-flow cursor** 静态位（block.rs：content_box_left +
/// 当前块 y 游标）——行内语境下锚落在错误行（行尾源的锚 y = 下一行顶）且 x 恒内容盒
/// 左缘（line-breaking-019 探针：inline 流 abs span 落 (0,0)/(0,32)，应在文本后行内位）。
/// 本 pass 按断行层记录的行内流位（collect 期 `OofAnchor` 条目 → IFC
/// `oof_static_positions` → FinalInlineContext 汇聚）覆盖 x/y。
///
/// 坐标系：锚位 = **记录容器内容盒坐标**（IFC 行内光标系）；absolute 盒 LayoutBox x/y
/// = 盒树父内容盒坐标（`fix_abspos_static_position` / nested-CB pass 同款写入口径）。
/// OOF 盒树父常是 inline wrapper（019 的 `b>span.abs`），故沿盒树下行累计
/// 「容器内容原点 → 当前盒内容原点」偏移，锚位按偏移折算回父内容坐标
///（child.x = 锚位 − 偏移 + margin）。纯树内几何换算，与 CB positioning 无关
///（静态位是流内位，inset 全 auto 时不参与 CB 方程）。
///
/// gate：
/// - 仅 absolute（fixed CB=视口，`adjust_fixed_to_viewport` 域，静态位语义不同）；
/// - left+right 全 auto 才改 x、top+bottom 全 auto 才改 y（definite inset 的静态位不
///   参与求解方程，§10.3.7）；
/// - 非 multicol 列流映射盒（R5139 `oof_static_mapped` 的映射位优先）；
/// - y 覆盖仅 margin_top ≤ 0.5（镜像 R4017 保守门：taffy 对 static 另加 margin 的处理
///   链不明，非零 mt 场景不动）。
///
/// margin：x 加 `margin_left`（§10.3.7 静态位为 margin-box 位；019 ref 的 div>.before
/// `margin-left:2px` 对齐语义依赖）。
/// R5432（css-overflow-4 §block-ellipsis × CSS2 §10.3.8）：clamp 容器几何同步——
/// 含元素子的 abspos 盒是 taffy branch（无 measure 函数，R5236 D2 记录的同款结构性
/// 盲区），高度取子原子贡献、inset 锚定用早期测量，**均不感知 clamp cap**（cap 是
/// 容器 IFC 层截断，compute_final 才落存储行盒）。block-ellipsis-018 实证三源互不
/// 一致：存储行 strut 25 正确，盒高 43.65（taffy MaxContent 期单行 generic 比率）、
/// 锚 y=26（taffy 定位期 pre-clamp 两行总高），渐变红区露底。本 pass 在
/// compute_final 之后读存储行盒收口：盒高 = clamp 后行盒底（+frame）；abspos
/// `top:auto + bottom:definite` 且 CB = 直接 positioned 父时按 §10.3.8 方程重锚定
/// y（CB padding-box 语义，§10.1）。门极窄：仅 stored 路径（`inline_layout` 非空）、
/// abspos 非 fixed、height auto、top auto、bottom 定长、直接父 positioned；
/// in-flow／跨块／无存储行盒形态不入（既有簇语义逐字节不变）。
/// kill-switch `ZW_CLAMP_GEOMETRY_SYNC=0` 回退。
pub(super) fn sync_clamped_abspos_geometry(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    if std::env::var("ZW_CLAMP_GEOMETRY_SYNC").as_deref() == Ok("0") {
        return;
    }
    sync_clamped_abspos_geometry_walk(root, styles);
}

fn sync_clamped_abspos_geometry_walk(box_node: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    use zero_css_parser::values::LengthValue;
    use zero_css_parser::values::PositionValue;

    // 本盒是否 positioned（直接子 abspos 的 CB）——与 apply_abspos_shrink_to_fit_width
    // 的 child_is_cb 同判据（is_abspos_cb 短路 + style 侧兜底）。
    let is_cb = box_node.is_abspos_cb
        || box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
            matches!(
                s.position,
                PositionValue::Relative | PositionValue::Absolute | PositionValue::Fixed
            )
        });
    if is_cb {
        // 两阶段收集/写回（同 fix_abspos_static_position：避免 children 借用冲突）。
        let mut fixes: Vec<(usize, f32, f32)> = Vec::new();
        for (idx, child) in box_node.children.iter().enumerate() {
            if !child.is_absolute
                || child.is_fixed
                || child.oof_static_mapped
                || !child.line_clamp_clamped
                || child.inline_layout.is_none()
            {
                continue;
            }
            let Some(style) = child.node_id.and_then(|id| styles.get(&id)) else {
                continue;
            };
            // top:auto + bottom 定长（bottom:0 与 % 均入）；definite top / auto bottom
            // 是静态位/stretch 域，不触。height:auto（作者高度压过 clamp 内容）。
            if !matches!(style.top, LengthValue::Auto)
                || !matches!(style.height, LengthValue::Auto)
                || matches!(style.bottom, LengthValue::Auto)
            {
                continue;
            }
            // clamp 后行盒底（内容系）：行 y 累计堆叠，末行底 = 行盒和（float 推压
            // gap 行形态 max 同值）。
            let Some(lines) = &child.inline_layout else { continue };
            let ifc_bottom = lines.iter().map(|l| l.y + l.height).fold(0.0_f32, f32::max);
            if ifc_bottom <= 0.0 {
                continue;
            }
            let frame_v = child.padding_top + child.padding_bottom + child.border_top + child.border_bottom;
            let new_height = ifc_bottom + frame_v;
            // §10.3.8 方程（CB padding-box）：盒下缘 = CB padding-box 底 − bottom
            // − margin-bottom；y（树坐标 = 父 content 系）再剥父 border/padding 顶距。
            let Some(bottom_px) =
                resolve_abspos_real_length(&style.bottom, &style.font_size, box_node.width, box_node.height)
            else {
                continue;
            };
            let margin_bottom_px =
                resolve_abspos_real_length(&style.margin_bottom, &style.font_size, box_node.width, box_node.height)
                    .unwrap_or(0.0);
            let cb_padbox_bottom = box_node.height - box_node.border_bottom - box_node.padding_bottom;
            let new_y = cb_padbox_bottom
                - bottom_px
                - margin_bottom_px
                - new_height
                - box_node.border_top
                - box_node.padding_top;
            fixes.push((idx, new_y, new_height));
        }
        for (idx, y, height) in fixes {
            let child = &mut box_node.children[idx];
            child.y = y;
            child.height = height;
            child.content_height =
                height - child.padding_top - child.padding_bottom - child.border_top - child.border_bottom;
        }
    }
    for child in box_node.children.iter_mut() {
        sync_clamped_abspos_geometry_walk(child, styles);
    }
}

pub(super) fn fix_abspos_inline_static_position(
    root: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    anchors: &crate::NodeIdMap<(NodeId, f32, f32)>,
) {
    if anchors.is_empty() {
        return;
    }
    // 有锚记录的容器集（坐标系帧来源）。
    let anchor_containers: crate::NodeIdSet = anchors.values().map(|(c, _, _)| *c).collect();
    fix_abspos_inline_static_position_walk(root, styles, anchors, &anchor_containers, None);
}

/// `frame` = Some((容器 id, dx, dy))：dx/dy = 当前盒内容原点 − 容器内容原点
///（容器内容坐标 → 当前盒内容坐标换算取负）。下行累计口径：子内容原点 = 父内容
/// 原点 + child.x + child.border + child.padding（child.x 为父内容盒相对，不含
/// margin）——**流基**：路径上 relative inline wrapper 的已施加 inset 扣除
///（R5315，见 walk 内注释），与锚的断行期未偏移坐标同基。None = 不在任何锚容器子树内。
fn fix_abspos_inline_static_position_walk(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    anchors: &crate::NodeIdMap<(NodeId, f32, f32)>,
    anchor_containers: &crate::NodeIdSet,
    frame: Option<(NodeId, f32, f32)>,
) {
    use zero_css_parser::values::LengthValue;

    // R5379：本盒为锚容器时预折算各 absolute 直接子的混合容器块流偏移（不可变
    // 借用先行结束，避让下方 children.iter_mut()；非锚容器空表零开销）。
    let block_stream_offsets: crate::NodeIdMap<f32> = match box_node.node_id {
        Some(id) if anchor_containers.contains(&id) => box_node
            .children
            .iter()
            .filter(|c| c.is_absolute && !c.is_fixed)
            .map(|c| {
                (
                    c.node_id.unwrap(),
                    hybrid_block_stream_offset(box_node, styles, c.node_id),
                )
            })
            .collect(),
        _ => crate::NodeIdMap::default(),
    };

    for child in box_node.children.iter_mut() {
        if child.is_absolute && !child.is_fixed && !child.oof_static_mapped {
            let Some(style) = child.node_id.and_then(|id| styles.get(&id)) else {
                continue;
            };
            let x_all_auto = matches!(style.left, LengthValue::Auto) && matches!(style.right, LengthValue::Auto);
            let y_all_auto = matches!(style.top, LengthValue::Auto) && matches!(style.bottom, LengthValue::Auto);
            if (x_all_auto || y_all_auto)
                && let (Some((container, dx, dy)), Some(&(anchor_container, ax, ay))) =
                    (frame, child.node_id.and_then(|id| anchors.get(&id)))
                && anchor_container == container
            {
                // R5414（CSS2 §10.3.7 static position x 域）：块级 abspos 静态位 x =
                // 容器内容缘（块流 cursor，taffy 默认 content_box_left 已对）——行内
                // 光标锚是 inline-level 假想盒语义（R5166 line-breaking-019 域）。
                // block-in-inline 单 IFC 模型（§9.2.1.1）phantom 行把行内游标 x 灌进
                // 锚记录（abspos-007：块级 abspos x=136 应 8，与后续 in-flow 块兄弟
                // 落位错位、红条整面露出），本门剥除该覆写。s426 declared-inline
                // 例外：假想盒仍处行内流（§9.7），光标锚保留——与 R5227 pass 的
                // declared-inline 豁免门镜像（fix_abspos_static_after_inline_content）。
                if x_all_auto
                    && (!child.is_block_level
                        || (style.display_blockified_from_inline_level
                            && crate::inline::oof_anchor_declared_inline_enabled()))
                {
                    let ml = resolve_abspos_real_length(&style.margin_left, &style.font_size, 0.0, 0.0).unwrap_or(0.0);
                    // R5224（CSS2 §10.3.7 static position × css-position-3 §4.1）：rtl 容器
                    // 行首锚镜像——锚 x 是行构建期 LTR 物理光标（行内镜像/对齐前推进值），
                    // rtl 行首的假想盒 inline-start 贴**行右缘**、向 inline-end 延伸
                    //（chromium 探针 a1/a3：盒右缘 = 行右缘，margin-box 右缘对齐）。
                    // 仅镜像「锚容器即本盒」（dx=0、content 宽直取）的行首锚
                    //（ax≈容器内容左缘）；行中锚的物理映射需最终行几何（原始光标≠物理位，
                    // chromium a2 自身即非单点映射），维持旧行为。
                    let rtl_line_start = Some(anchor_container) == box_node.node_id
                        && styles.get(&anchor_container).is_some_and(|s| {
                            matches!(s.direction, zero_style_system::property::types::DirectionValue::Rtl)
                                && matches!(s.writing_mode, zero_style_system::WritingModeValue::HorizontalTb)
                        })
                        && (ax - dx).abs() <= 0.5;
                    if rtl_line_start {
                        let mr =
                            resolve_abspos_real_length(&style.margin_right, &style.font_size, 0.0, 0.0).unwrap_or(0.0);
                        child.x = box_node.content_width - mr - child.width;
                    } else {
                        child.x = ax - dx + ml;
                    }
                }
                if y_all_auto
                    && resolve_abspos_real_length(&style.margin_top, &style.font_size, 0.0, 0.0)
                        .unwrap_or(0.0)
                        .abs()
                        <= 0.5
                {
                    let mut y = ay - dy;
                    // R5379（CSS2 §10.3.7 static position）：混合容器 IFC 锚 y 块流偏移
                    // ——断行层锚是 IFC 局部系行顶（current_y 0 基），容器混有前驱
                    // in-flow 块级子时 IFC 宿主位 = 前驱块流底（taffy 块流），锚 y 须
                    // 加偏移（WPT remove-block-between-inline-and-abspos：绿块 50 高
                    // 前驱，锚 y 0 应 50）。仅锚元素为容器直接子（box_node 即锚容器）
                    // 才折算；嵌套 wrapper 形态与 inline 段穿插形态属 block-in-inline
                    // 深域维持现状。竖排流行进轴非 y，不适用。
                    if box_node.node_id == Some(anchor_container)
                        && !styles
                            .get(&anchor_container)
                            .is_some_and(|s| s.writing_mode.is_vertical_block_flow())
                    {
                        y += child
                            .node_id
                            .and_then(|id| block_stream_offsets.get(&id).copied())
                            .unwrap_or(0.0);
                    }
                    child.y = y;
                }
            }
        }
        // 子帧：子自身是有锚记录的容器 → 新帧（偏移归零）；否则路径偏移累计。
        let child_frame = if child.node_id.is_some_and(|id| anchor_containers.contains(&id)) {
            Some((child.node_id.unwrap(), 0.0, 0.0))
        } else {
            // R5315：锚 x/y 是断行期**未施加 relative 偏移**的行内流坐标，而本累计遍历
            // 的盒 x/y 已含 relative inset（display:inline 由 taffy 单次施加、inline-block/
            // replaced 由 R5054 臂单次施加）。中间 relative inline wrapper（abspos-inline-008
            // 的 span left:-100px）若按位移后 x 累计，`ax − dx` 把 −100 反号成 +100 二次
            // 施加 → 静态位右偏 |inset|。累计改取**流基**：减去该盒已施加的 inset
            //（`resolve_relative_inset` 仅 Px——非 Px inset 两臂施加口径本就分裂，维持旧行为）。
            let rel_offset = child
                .node_id
                .and_then(|id| styles.get(&id))
                .filter(|s| {
                    matches!(s.position, zero_css_parser::values::PositionValue::Relative)
                        && matches!(
                            s.display,
                            zero_css_parser::values::DisplayValue::Inline
                                | zero_css_parser::values::DisplayValue::InlineBlock
                        )
                })
                .map(|_| super::postprocess::resolve_relative_inset(child, styles))
                .unwrap_or((0.0, 0.0));
            frame.map(|(c, dx, dy)| {
                (
                    c,
                    dx + child.x - rel_offset.0 + child.border_left + child.padding_left,
                    dy + child.y - rel_offset.1 + child.border_top + child.padding_top,
                )
            })
        };
        fix_abspos_inline_static_position_walk(child, styles, anchors, anchor_containers, child_frame);
    }
}

/// R5379：混合容器 IFC 锚的块流偏移——锚盒在容器直接子中的位置之前、全部在
/// 其之后的 in-flow block 级直接子为空（inline 段无穿插）时，返回前驱块级子的
/// 最大块流底（border-box 底，容器内容系）；否则返回 0（纯 inline 容器原点 =
/// 容器顶，偏移零；穿插/前驱带正 margin-bottom 的形态属深域不折算）。
/// 块级判定按 styles display 非 inline 家族，OOF/float 子脱流不计。
fn hybrid_block_stream_offset(
    box_node: &LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    anchor_id: Option<NodeId>,
) -> f32 {
    use zero_css_parser::values::DisplayValue;
    use zero_css_parser::values::FloatValue;
    let Some(anchor_id) = anchor_id else {
        return 0.0;
    };
    let Some(anchor_idx) = box_node.children.iter().position(|c| c.node_id == Some(anchor_id)) else {
        return 0.0;
    };
    let block_bottom = |c: &LayoutBox| -> Option<f32> {
        if c.is_absolute || c.is_fixed {
            return None;
        }
        let id = c.node_id?;
        let style = styles.get(&id)?;
        if !matches!(style.float, FloatValue::None) {
            return None;
        }
        if matches!(
            style.display,
            DisplayValue::Inline
                | DisplayValue::InlineBlock
                | DisplayValue::InlineFlex
                | DisplayValue::InlineGrid
                | DisplayValue::InlineTable
        ) {
            return None;
        }
        // 前驱带正 mb 的块流间隔受塌穿链影响（taffy 口径 vs border-box 底分叉），
        // 深域不折算（本案驱动案前驱无 margin）。
        if matches!(style.margin_bottom, zero_css_parser::values::LengthValue::Px(v) if v > 0.5) {
            return None;
        }
        Some(c.y + c.height)
    };
    let mut offset: Option<f32> = None;
    for (i, c) in box_node.children.iter().enumerate() {
        if let Some(bottom) = block_bottom(c) {
            if i < anchor_idx {
                offset = Some(offset.map_or(bottom, |o| o.max(bottom)));
            } else if i > anchor_idx {
                // 锚后仍有块级子 = inline 段穿插（[inline][block][inline]），IFC
                // 行堆叠与块流已脱节，属 block-in-inline 深域维持现状。
                return 0.0;
            }
        }
    }
    offset.unwrap_or(0.0)
}

/// R5227（CSS2 §10.3.7 static position × §9.2.1.1）：块容器行内内容之后的块级
/// abspos 垂直静态位。
///
/// OOF 子不触发 §9.2.1.1 匿名块拆分（chromium 探针
/// inline-non-replaced-height-002 / all-prop-002 实证：拆分会改变行盒宿主几何
/// 与绘制层序），容器维持单 IFC——此时 top/bottom 全 auto 的 block-level abspos
/// 子的静态位 = 前驱 in-flow 内容之后（css-position-3 §static-position）；前驱
/// 为行内内容时即容器 IFC 末行底（chromium 探针 between-float-and-text /
/// divD 形态：nbsp/X 行高 20 → abspos rel_y=20）。
///
/// R4017（`fix_abspos_static_position`）的块级前驱臂已覆盖「前驱为 in-flow
/// block 兄弟盒」域；本 pass 只收其不碰的行内前驱域——无前 in-flow block 级
/// 兄弟盒 + 容器记录了 IFC 末行底 + DOM 序存在在流前驱。须在 compute_final
/// 之后跑（标量由 finalization 记录；不读 `inline_layout`——存储门会拒存非
/// pure-Ahem 无 float 容器，且扩门会翻转 paint use_stored 路径）。
///
/// gate（全部满足才写 y）：
/// - absolute 且非 fixed、非 R5139 列流映射（同 R5166 门）；
/// - top+bottom 全 auto；margin_top ≤ 0.5（镜像 R4017/R5166 保守门）；
/// - 无前 in-flow block-level 兄弟盒（有则属 R4017 域，不重复写）；
/// - DOM 前驱含在流内容：preserved 文本（可折叠空白不算——源码缩进不产生
///   行盒）或 in-flow 元素；OOF 前驱不算（不产生流内容）。
///
/// 坐标系：标量 `oof_static_line_bottom` 为容器内容盒坐标，absolute 子
/// LayoutBox y 同基（R4017 同款写入口径），直接写 `child.y = 末行底`。
pub(super) fn fix_abspos_static_after_inline_content(
    root: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    fix_abspos_static_after_inline_content_walk(root, doc, styles);
}

fn fix_abspos_static_after_inline_content_walk(
    box_node: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    use zero_css_parser::values::LengthValue;

    // IFC 末行底（容器内容坐标，compute_final 期随宿 abspos 容器记录的标量，
    // 不依赖 inline_layout 存储——paint 路径零扰动）。None = 容器无行盒，本 pass 不适用。
    // R5414（css-position-3 §static-position × CSS2 §9.2.1.1）：块级 abspos 静态位锚
    // 改取容器 laid content extent（taffy 内容底）——R5227 标量 = max(行底) 含 **OOF
    // 自身幻影行**（block-in-inline 单 IFC 模型给 OOF 子独立行；abspos-007：文本行底
    // 16 + 幻影行底 36 → 标量 36，真静态位 = 前驱在流内容底 16＝后续 in-flow 兄弟
    // control 的 taffy 落位），绿块下移 20px 与 control 错位、红条整面露出。content
    // extent 与 in-flow 兄弟落位同源（taffy 块游标），自洽覆盖；锚后尚有行内容的形态
    // 标量本就 max 越界，content extent 不劣化。float 子例外（R5414 邻域回归归因）：
    // float 不生成行盒，标量只见行游标（between-float-and-text：行底 20＝float 落位，
    // 精确锚），content extent 却含 float 底（220）→ 容器含 float 子时维持标量。
    // kill-switch `ZW_R5227_CONTENT_EXTENT=0` 回退行底标量（OFF 精确回退由 corpus
    // A/B 双窗覆盖）。
    static CONTENT_EXTENT_ANCHOR: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let content_extent_anchor =
        *CONTENT_EXTENT_ANCHOR.get_or_init(|| std::env::var("ZW_R5227_CONTENT_EXTENT").as_deref() != Ok("0"));
    let line_bottom = box_node.oof_static_line_bottom;
    if let Some(recorded) = line_bottom {
        let has_float_child = box_node
            .children
            .iter()
            .any(|c| !matches!(c.float, zero_css_parser::values::FloatValue::None));
        let line_bottom = if content_extent_anchor && !has_float_child {
            box_node.content_height
        } else {
            recorded
        };
        // 两阶段收集/写回（同 R4017：避免 children 借用冲突）。
        let mut fixes: Vec<(usize, f32)> = Vec::new();
        for (idx, child) in box_node.children.iter().enumerate() {
            // R6941：fixed 纳入——⑭ 块化后 fixed 块级 OOF 的「行内内容后继」静态位
            // 域与本 pass 完全同形（同门链 top/bottom auto＋margin＋无前驱块级盒＋
            // DOM 在流前驱），此前 abs-only 门把该域留白（探针 fixed inner 恒
            // taffy 原点，同形 abs inner y=20）。R4017/R5166/本 pass 三重排除中
            // 本 pass 是该形唯一正确 owner（须 stored 行盒/compute_final 后）。
            if !(child.is_absolute || child.is_fixed) || child.oof_static_mapped {
                continue;
            }
            // 仅 block-level abspos（§10.3.7 假想块盒域）。inline-level abspos 的行内
            // 静态位 = 行内光标锚（R5166 域，行顶语义），行底锚不得越界覆写。
            if !child.is_block_level {
                continue;
            }
            // 竖排块流行进轴为水平（行底语义不适用 y 写入），维持 R5166/竖排既有链。
            if box_node.writing_mode.is_vertical_block_flow() {
                continue;
            }
            let Some(style) = child.node_id.and_then(|id| styles.get(&id)) else {
                continue;
            };
            // s426：display 声明 inline-level 的 abs（§9.7 块化标记）静态位 =
            // 行内光标锚（R5166 域，css-position-3 §4.1.1 × CSS2 §10.3.7「假想
            // position:static」：position:static 时 display 不块化，假想盒仍在行内
            // 流），块流行底锚不得越界覆写 R5166 落位。fixed 不入本排除（R5166
            // 不消费 fixed 锚，其视口包含块域仍归 R6941/R5227）。回退门与 collect
            // 发锚臂同一 kill-switch（`ZW_OOF_ANCHOR_DECLARED_INLINE=0`）。
            if child.is_absolute
                && style.display_blockified_from_inline_level
                && crate::inline::oof_anchor_declared_inline_enabled()
            {
                continue;
            }
            if !matches!(style.top, LengthValue::Auto) || !matches!(style.bottom, LengthValue::Auto) {
                continue;
            }
            if resolve_abspos_real_length(&style.margin_top, &style.font_size, 0.0, 0.0)
                .unwrap_or(0.0)
                .abs()
                > 0.5
            {
                continue;
            }
            // 有前 in-flow block-level 兄弟盒 → R4017 域（前驱盒 margin-box 底）。
            if box_node.children[..idx]
                .iter()
                .any(|c| c.is_block_level && !c.is_absolute && !c.is_fixed)
            {
                continue;
            }
            // DOM 序在流前驱判定（preserved 文本或 in-flow 元素）。abspos 节点须
            // 真挂在本容器 DOM 下（拆分/匿名包装树的错挂保守跳过）。
            let Some(container_id) = box_node.node_id else {
                continue;
            };
            let Some(abs_id) = child.node_id else {
                continue;
            };
            let has_in_flow_pred = doc
                .child_nodes(container_id)
                .iter()
                .take_while(|&&sib| sib != abs_id)
                .any(|&sib| match doc.get(sib).map(|n| &n.kind) {
                    Some(zero_dom::NodeKind::Text(t)) => crate::inline::has_preserved_content(&t.content),
                    Some(zero_dom::NodeKind::Element(_)) => styles.get(&sib).is_some_and(|s| {
                        !matches!(
                            s.display,
                            zero_css_parser::values::DisplayValue::None
                                | zero_css_parser::values::DisplayValue::Contents
                        ) && !crate::inline_block_split::is_out_of_flow(s)
                    }),
                    _ => false,
                });
            if has_in_flow_pred {
                fixes.push((idx, line_bottom));
            }
        }
        for (idx, y) in fixes {
            box_node.children[idx].y = y;
        }
    }
    for child in box_node.children.iter_mut() {
        fix_abspos_static_after_inline_content_walk(child, doc, styles);
    }
}

#[cfg(test)]
mod top_layer_icb_tests {
    use super::*;
    use zero_style_system::WritingModeValue;
    use zero_style_system::property::types::DirectionValue;

    #[test]
    fn test_top_layer_icb_static_position_all_writing_modes() {
        let cases = [
            (WritingModeValue::HorizontalTb, false, DirectionValue::Ltr, 0.0, 0.0),
            (WritingModeValue::HorizontalTb, false, DirectionValue::Rtl, 700.0, 0.0),
            (WritingModeValue::VerticalLr, false, DirectionValue::Ltr, 0.0, 0.0),
            (WritingModeValue::VerticalLr, false, DirectionValue::Rtl, 0.0, 500.0),
            (WritingModeValue::VerticalRl, false, DirectionValue::Ltr, 700.0, 0.0),
            (WritingModeValue::VerticalRl, false, DirectionValue::Rtl, 700.0, 500.0),
            (WritingModeValue::VerticalLr, true, DirectionValue::Ltr, 0.0, 500.0),
            (WritingModeValue::VerticalLr, true, DirectionValue::Rtl, 0.0, 0.0),
        ];

        for (wm, slr, dir, expected_x, expected_y) in cases {
            let mut doc = zero_dom::Document::new();
            let html = doc.create_element("html");
            let pop = doc.create_element("div");
            doc.set_attribute(pop, "popover", "");

            let mut styles = HashMap::new();
            let mut root_style = ComputedStyle::default();
            root_style.writing_mode = wm.clone();
            root_style.writing_mode_sideways_lr = slr;
            root_style.direction = dir;
            styles.insert(html, root_style);

            let mut pop_box = LayoutBox::default();
            pop_box.node_id = Some(pop);
            pop_box.x = 50.0;
            pop_box.y = 100.0;
            pop_box.width = 100.0;
            pop_box.height = 100.0;
            pop_box.is_fixed = true;
            pop_box.fixed_x_insets_all_auto = true;
            pop_box.fixed_y_insets_all_auto = true;

            let mut root = LayoutBox::default();
            root.node_id = Some(html);
            root.x = if matches!(wm, WritingModeValue::VerticalRl) {
                700.0
            } else {
                0.0
            };
            root.width = 100.0;
            root.height = 600.0;
            root.children.push(pop_box);

            adjust_top_layer_icb_static_position(&mut root, &doc, &styles, 800.0, 600.0);

            let abs_x = root.x + root.children[0].x;
            let abs_y = root.y + root.children[0].y;
            assert!(
                (abs_x - expected_x).abs() < 0.01 && (abs_y - expected_y).abs() < 0.01,
                "wm={wm:?} slr={slr} expected=({expected_x},{expected_y}) got=({abs_x},{abs_y})"
            );
        }
    }
}
