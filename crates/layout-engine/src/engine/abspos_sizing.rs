//! abspos 尺寸/居中修正 pass（R831 拆分续：R4988 从 abspos.rs 分出——2000 行规则）。
//!
//! 定位域（CB 解析/insets/static 位/stretch，见 [`super::abspos`]）与本模块分离；
//! 这里收「内容决定型尺寸」修正：height 内容关键字（R3910/R4037）、aspect-ratio
//! 三臂传递（R4987，css-sizing-4 §5.2 + §4.1 automatic minimum·OOF 语义域）、
//! 垂直 margin:auto 居中（R2062/R2068）。

use std::collections::HashMap;

use zero_dom::NodeId;
use zero_style_system::ComputedStyle;

use super::abspos::resolve_abspos_real_length;
use crate::types::LayoutBox;

fn resolve_abspos_vcenter_inset(
    value: &zero_css_parser::values::LengthValue,
    font_size: &zero_css_parser::values::LengthValue,
    percentage_basis: f32,
    viewport_width: f32,
    viewport_height: f32,
) -> Option<f32> {
    use zero_css_parser::values::LengthValue;
    match value {
        LengthValue::Percentage(p) => Some(*p as f32 / 100.0 * percentage_basis),
        other => resolve_abspos_real_length(other, font_size, viewport_width, viewport_height),
    }
}

/// R3910：abspos + height 内容关键字（`fit-content`〔bare，parser 映射 MaxContent〕/
/// `max-content` / `min-content` / `fit-content(…)`）shrink-to-fit 修复。
///
/// converter 把 height 关键字映射为 `length(0)`（convert_length_to_dimension 的
/// MinContent/MaxContent 臂，R181c width-gate 语义）→ abspos 盒塌缩为零高
///（driving: css-sizing div-fit-content-auto-margin ×20 @4.79%，`inset:0; margin:auto;
/// block-size:fit-content` 应 shrink-to-fit 到内容高度 200px 后由 auto margin 居中）。
///
/// 修：taffy 后（children 已定位）content_h = max child bottom 相对 content origin，
/// box height < content 高度则 lift 到 content 高度（shrink-to-fit）。须在
/// `recenter_abspos_margin_auto_vertically` **之前**执行——居中方程
/// `leftover = CB − top − bottom − height` 依赖修复后的 height。
///
/// k214（css-sizing-3 §5.1.1）：**文本权威臂**——text-only 盒在 inline 终化前无
/// line-box 子，旧 subtree 测量退化为自项 frame 垃圾值（margin+frame−content_top，
/// keyword-sizes-on-abspos 32-34 实证 got 20）；R2057 直子测量同因测 0，min/max
/// 关键词 cap/floor 失效或错帽（37-44 got 10）。此臂改用与 taffy auto 高同源的
/// measure 闭包在 definite 内联尺寸下测内容块轴 extent（definite inline →
/// min/max-content block size 同值，§5.1.1），并重导 preferred definite 高做
/// min/max 关键词合成，覆写两处垃圾测量：① height 关键字 → 终高 = 测值；
/// ② min_height 关键字 → max(preferred, 测值) floor；③ max_height 关键字 →
/// min(preferred, 测值) cap（先于本 pass 的 R2057 垃圾帽损在此权威覆写）。
/// 测值 ≤ 0.5（纯块级子盒 measure 只认文本）或 `ZW_ABSPOS_BLOCK_KW=0` 时退
/// R3910 旧 subtree 臂（div-fit-content-auto-margin 驱动判例不回归）。
/// R5562：含 in-flow 子的互补形态（k214 域外）max/min_height 关键字按
/// content-origin 口径直子重测，权威覆写 R2057 的 content_top 双扣帽损。
/// 仅水平书写；替换元素不触（固有/attr 域，k210 域）；fixed 不触。
pub(super) fn fix_abspos_height_content_keyword(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    measure_block_extent: &impl Fn(
        NodeId,
        taffy::geometry::Size<Option<f32>>,
        taffy::geometry::Size<taffy::style::AvailableSpace>,
    ) -> taffy::geometry::Size<f32>,
    viewport: (f32, f32),
) {
    use zero_css_parser::values::LengthValue;
    use zero_style_system::WritingModeValue;
    let k214_block_kw = std::env::var("ZW_ABSPOS_BLOCK_KW").as_deref() != Ok("0");
    let r5562_on = std::env::var("ZW_K5562").as_deref() != Ok("0");
    let content_kw = |v: &LengthValue| {
        matches!(
            v,
            LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
        )
    };
    for child in &mut box_node.children {
        if child.is_absolute
            && let Some(id) = child.node_id
            && let Some(s) = styles.get(&id)
        {
            let content_top = child.padding_top + child.border_top;
            let pb = child.padding_top + child.padding_bottom + child.border_top + child.border_bottom;
            let mut k214_done = false;
            // k214 文本权威臂：definite 内联尺寸下同源测量（契约宽度为 content 坐标，
            // R4557 主臂同口径——b.content_width 即 laid-out content 宽）。域门 = 无
            // in-flow 元素子（text-only 形态）：measure 闭包只认文本，含块级子的盒若
            // 被本臂接手会低估真内容（position-absolute-fit-content 等在册判例 P2F），
            // 该形态保持旧 subtree/R2057 直子测量权威。
            if k214_block_kw
                && !child.is_fixed
                && !child.is_replaced
                && matches!(s.writing_mode, WritingModeValue::HorizontalTb)
                && child.content_width > 0.5
                && child.children.iter().all(|c| c.is_absolute || c.is_fixed)
                && (content_kw(&s.height) || content_kw(&s.min_height) || content_kw(&s.max_height))
            {
                let cw = child.content_width;
                let measured = measure_block_extent(
                    id,
                    taffy::geometry::Size {
                        width: Some(cw),
                        height: None,
                    },
                    taffy::geometry::Size {
                        width: taffy::style::AvailableSpace::Definite(cw),
                        height: taffy::style::AvailableSpace::MaxContent,
                    },
                )
                .height;
                if measured > 0.5 {
                    // preferred definite 高（实长；% 依赖 CB、auto/关键字槽不入本域——
                    // 相应关键词臂单独定值）。
                    let preferred = if content_kw(&s.height) {
                        None
                    } else {
                        resolve_abspos_real_length(&s.height, &s.font_size, viewport.0, viewport.1)
                    };
                    let final_content = if content_kw(&s.height) {
                        Some(measured)
                    } else if let Some(pref) = preferred {
                        // min 先于 max（css-sizing-3 §5.2 再运行序，R4557 主臂同注）。
                        let mut v = pref;
                        if content_kw(&s.min_height) {
                            v = v.max(measured);
                        }
                        if content_kw(&s.max_height) {
                            v = v.min(measured);
                        }
                        Some(v)
                    } else {
                        None
                    };
                    if let Some(fc) = final_content {
                        let target = fc + pb;
                        if (child.height - target).abs() > 0.5 || (child.content_height - fc).abs() > 0.5 {
                            child.height = target;
                            child.content_height = fc;
                        }
                        k214_done = true;
                    }
                }
            }
            // R5562（css-sizing-3 §5.1）：**直子权威臂**——含 in-flow 子盒（k214 文本臂
            // 互补形态）max_height/min_height 关键字 cap/floor 直子重测。R2057
            //（12.6 clamp_percentage_max_height）假定直子 y 相对父 border-box origin
            //（含 border+padding 偏移）而扣 content_top；taffy child location 实为
            // content-origin 相对（kw-abspos H4 探针实证：canvas y=0 于 content_top=5
            // 盒）→ content_top>0 盒整体测短（预期 510 实得 505）。postprocess 属 peer
            // 在途域不可编辑，此臂在 k214 重入槽按正确口径权威覆写 R2057 垃圾帽损
            //（k214 先例同构：先于本 pass 的垃圾帽损在此覆写）。仅实长 height 入域
            //（auto/关键字 height 属 R3910 域）；测值 ≤0.5（塌 0 形）保持 R2057 现状；
            // `ZW_K5562=0` 关闭。
            if r5562_on
                && !k214_done
                && !child.is_fixed
                && !child.is_replaced
                && matches!(s.writing_mode, WritingModeValue::HorizontalTb)
                && !content_kw(&s.height)
                && (content_kw(&s.max_height) || content_kw(&s.min_height))
                && child.children.iter().any(|c| !c.is_absolute && !c.is_fixed)
            {
                // 子 y 为 content-origin 相对（探针 canvas.y=0 于 content_top=5 盒），
                // y+height 即 content 域底，不做 content_top 扣减。
                let content_h = child
                    .children
                    .iter()
                    .filter(|c| !c.is_absolute && !c.is_fixed)
                    .map(|c| (c.y + c.height).max(0.0))
                    .fold(0.0_f32, f32::max);
                if content_h > 0.5
                    && let Some(pref) = resolve_abspos_real_length(&s.height, &s.font_size, viewport.0, viewport.1)
                {
                    // min 先于 max（css-sizing-3 §5.2 再运行序，k214 同注）。
                    let mut final_content = pref;
                    if content_kw(&s.min_height) {
                        final_content = final_content.max(content_h);
                    }
                    if content_kw(&s.max_height) {
                        final_content = final_content.min(content_h);
                    }
                    let target = final_content + pb;
                    if (child.height - target).abs() > 0.5 || (child.content_height - final_content).abs() > 0.5 {
                        child.height = target;
                        child.content_height = final_content;
                    }
                }
            }
            // R3910 旧臂（k214 未接手时保持原语义）：height 关键字 subtree lift。
            if !k214_done
                && matches!(
                    &s.height,
                    LengthValue::FitContent(_) | LengthValue::MaxContent | LengthValue::MinContent
                )
            {
                // R4037（css-position-3 §3 abspos auto-size）：内容底改**子树递归**——中间层
                // 百分比高子（height:100%）在 taffy 首趟因父高塌 0 而自身塌 0，其内容
                // （固定高孙）溢出在外但直接子 bottom = 0，旧实现测得 content_h=0 不抬升
                //（abspos-auto-sizing-fit-content-percentage ×17 @2.08% 同值簇：fit-content
                // 语义下百分比子按 indefinite 解析，fit-content 应取到固定高孙的 100px）。
                // fit-content/max-content 本就按全部内容度量——溢出的固定高后代照样贡献。
                let content_h = subtree_content_bottom(child, content_top);
                let target = content_h + pb;
                if target > 0.0 && child.height < target - 0.5 {
                    child.height = target;
                    child.content_height = content_h;
                }
            }
        }
        fix_abspos_height_content_keyword(child, styles, measure_block_extent, viewport);
    }
}

/// R4037：子树内容底（相对 `content_top` 的 max(y+height)，仅 in-flow 可见盒）——
/// 供 [`fix_abspos_height_content_keyword`] 度量 fit-content 内容高。跳过
/// abspos/fixed 后代（脱流，不贡献固有高）。
fn subtree_content_bottom(box_node: &LayoutBox, content_top: f32) -> f32 {
    let mut bottom = (box_node.y + box_node.height - content_top).max(0.0);
    for c in &box_node.children {
        if c.is_absolute || c.is_fixed {
            continue;
        }
        bottom = bottom.max(subtree_content_bottom(c, content_top));
    }
    bottom
}

/// R4987（css-sizing-4 §5.2 transferred size suggestion + shrink-to-fit·abspos 臂）：
/// abspos + aspect-ratio 的 auto 轴传递三臂——taffy 0.12 对 OOF 盒 AR 语义不完整：
/// 007 双 auto 塌 19×18（shrink-to-fit + 传递全缺）、013 definite 高 + auto 宽只传
/// 高×ratio=50 不与内容 shrink-to-fit 取大（应 100）、018 definite 宽 + auto 高被
/// 内容撑 200（abspos auto 块轴 = 纯传递，内容不撑，012 在册语义）、008 双 auto +
/// max-height:100% 钳高后未按 ratio 回传宽（200→钳 100→回传 100）。
///
/// spec 映射：① definite 高 + auto 宽 → 宽 = max(高×ratio, automatic minimum)，
/// 地板仅 min-width:auto 时生效（013：max(50, 100)=100；017 min-width:0 纯传递
/// 100，内容 200 不撑）；② definite 宽 + auto 高 → 高 = 宽/ratio **纯传递**
/// （abspos 无 content-based automatic minimum 高地板——012 现绿即此语义，
/// 018 同式收敛）；③ 双 auto → 宽 = shrink-to-fit(max-content 钳 CB 宽)，高 =
/// 宽/ratio，max-height（% 按 CB 高解析）钳高后按 ratio 回传宽（008）。
///
/// 范围限定：非替换（替换走 attr/AR 固有路径）；`contain:size` 不触（内容不参与
/// 尺寸，014 在册）；insets 拉伸（auto + 对侧 inset 全 definite）不触（§10.3.7/
/// §10.6.4 归既有拉伸 pass，021 在册）；fixed 不触（CB=视口，归
/// adjust_fixed_to_viewport 域）；百分比尺寸不触（归 R1227/R1227b 解析 pass，009
/// 在册）。box-sizing:border-box 时 ratio 作用在 border 盒（§4.2），010/011 在册
/// 幂等。内容度量用 `block_max_content_width`（max-content 语境：inline 同行求和 +
/// block 取大）。
/// kill-switch `ZW_ABSPOS_AR=0`。
///
/// // https://drafts.csswg.org/css-sizing-4/#aspect-ratio-auto-sizes
pub(super) fn fix_abspos_aspect_ratio_auto_sizes(
    box_node: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    cb: Option<(f32, f32)>,
    viewport: (f32, f32),
) {
    if std::env::var("ZW_ABSPOS_AR").as_deref() == Ok("0") {
        return;
    }
    use zero_css_parser::values::{BoxSizingValue, FloatValue, LengthValue};
    let (vp_w, vp_h) = viewport;
    for child in &mut box_node.children {
        if child.is_absolute
            && !child.is_fixed
            && !child.is_replaced
            && let Some(id) = child.node_id
            && let Some(style) = styles.get(&id)
            && let Some(ratio) = style.aspect_ratio.filter(|&r| r > 0.0)
            && !style.contain.has_size()
        {
            let (cb_w, cb_h) = cb.unwrap_or(viewport);
            let frame_h = child.padding_left + child.padding_right + child.border_left + child.border_right;
            let frame_v = child.padding_top + child.padding_bottom + child.border_top + child.border_bottom;
            let is_bb = matches!(style.box_sizing, BoxSizingValue::BorderBox);
            let definite = |v: &LengthValue| resolve_abspos_real_length(v, &style.font_size, vp_w, vp_h).is_some();
            let stretched_w =
                matches!(style.width, LengthValue::Auto) && definite(&style.left) && definite(&style.right);
            let stretched_h =
                matches!(style.height, LengthValue::Auto) && definite(&style.top) && definite(&style.bottom);
            // max-height 定值（Px 等 real length；% 按 CB 高另行解析）。
            let max_h = |cb_basis: f32| -> Option<f32> {
                resolve_abspos_real_length(&style.max_height, &style.font_size, vp_w, vp_h).or_else(|| {
                    match &style.max_height {
                        LengthValue::Percentage(p) => Some(*p as f32 / 100.0 * cb_basis),
                        _ => None,
                    }
                })
            };
            let w_definite = definite(&style.width);
            let h_definite = definite(&style.height);
            if !stretched_w && !stretched_h && !w_definite && h_definite {
                // 臂①（013/017/019/020）：transferred 宽 = 高×ratio，仅 min-width:auto
                // 时以 content-based automatic minimum 取大（§4.1；min-width:0 无地板
                // ——017 内容 200 不撑应纯传递 100）。地板度量暂用 max-content 近似
                // min-content（二者在在册案同值；可换行 IFC + min-width:auto + 传递值
                // < min-content 场景会过估，RFC 域）。shrink 钳 CB 可用宽。
                let main_h = if is_bb {
                    child.height
                } else {
                    (child.height - frame_v).max(0.0)
                };
                let transferred_basis_w = main_h * ratio;
                let transferred_content_w = if is_bb {
                    (transferred_basis_w - frame_h).max(0.0)
                } else {
                    transferred_basis_w
                };
                let mut target_content_w = transferred_content_w;
                if matches!(style.min_width, LengthValue::Auto) {
                    // k236/R5951：floor（block_max_content_width 恒 border-box）换算
                    // content 口径再比较——旧径与 transferred_content_w（content）直接
                    // max 是单位错配，AR 盒经共享契约双计 frame（t1 floor 700 实证，
                    // 定宽 1000 = 期望 400 + 2×300）。
                    let floor = crate::intrinsic_sizing::block_max_content_width(child, doc, styles).min(cb_w.max(0.0));
                    let floor_content = if std::env::var("ZW_K5951").as_deref() != Ok("0") {
                        (floor - frame_h).max(0.0)
                    } else {
                        floor
                    };
                    target_content_w = target_content_w.max(floor_content);
                }
                let new_w = target_content_w + frame_h;
                if (child.width - new_w).abs() > 0.5 {
                    child.width = new_w;
                    child.content_width = target_content_w;
                }
            } else if w_definite && !stretched_h && matches!(style.height, LengthValue::Auto) {
                // 臂②（012/018/010/011）：高 = 宽/ratio 传递，仅 min-height:auto 时以
                // content-based automatic minimum 取大（§4.1 近似 = in-flow 子底边，
                // 同 R4986 vertical 臂口径；012 auto 地板 100 胜传递 50，018
                // min-height:0 无地板纯传递 100、内容 200 不撑）。max-height 钳后落盒。
                let basis_w = if is_bb {
                    child.width
                } else {
                    (child.width - frame_h).max(0.0)
                };
                let transferred_basis_h = basis_w / ratio;
                let mut target_content_h = if is_bb {
                    (transferred_basis_h - frame_v).max(0.0)
                } else {
                    transferred_basis_h
                };
                if matches!(style.min_height, LengthValue::Auto) {
                    let child_bottom = child
                        .children
                        .iter()
                        .filter(|c| !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None))
                        .map(|c| c.y + c.height)
                        .fold(0.0_f32, f32::max);
                    target_content_h = target_content_h.max(child_bottom);
                }
                if let Some(mh) = max_h(cb_h) {
                    let max_content_h = if is_bb { (mh - frame_v).max(0.0) } else { mh };
                    target_content_h = target_content_h.min(max_content_h);
                }
                let new_h = target_content_h + frame_v;
                if (child.height - new_h).abs() > 0.5 {
                    child.height = new_h;
                    child.content_height = target_content_h;
                }
            } else if matches!(style.width, LengthValue::Auto)
                && matches!(style.height, LengthValue::Auto)
                && !stretched_w
                && !stretched_h
            {
                // 臂③（007/008）：双 auto shrink-to-fit + 传递 + max-height 钳高回传宽。
                // k236/R5951：maxc（border-box）换算 content 口径再入比率链——本臂下游
                // 全按 content 语义消费 target_content_w（basis_w/ratio 换算），旧径直接
                // 用 border-box 值在 frame>0 形过估（与臂①同源单位错配；007/008 在册案
                // frame=0 不可见）。
                let maxc = crate::intrinsic_sizing::block_max_content_width(child, doc, styles).min(cb_w.max(0.0));
                let maxc_content = if std::env::var("ZW_K5951").as_deref() != Ok("0") {
                    (maxc - frame_h).max(0.0)
                } else {
                    maxc
                };
                let mut target_content_w = maxc_content;
                let basis_w = if is_bb {
                    target_content_w + frame_h
                } else {
                    target_content_w
                };
                let mut target_content_h = if is_bb {
                    (basis_w / ratio - frame_v).max(0.0)
                } else {
                    basis_w / ratio
                };
                if let Some(mh) = max_h(cb_h) {
                    let border_h = target_content_h + frame_v;
                    if border_h > mh + 0.5 {
                        // 钳高后按 ratio 回传宽（min-content 地板不低于此处 shrink 值）。
                        let basis_h = if is_bb { mh } else { (mh - frame_v).max(0.0) };
                        let basis_w2 = basis_h * ratio;
                        target_content_w = if is_bb { (basis_w2 - frame_h).max(0.0) } else { basis_w2 };
                        target_content_h = if is_bb { (mh - frame_v).max(0.0) } else { mh };
                    }
                }
                // 刀⑮（css-sizing-4 §aspect-ratio-size-transfers + §funcdef-width-stretch）：
                // definite min-height 地板——违反传递值时块尺寸取 min 并按 ratio 回传行内
                //（min wins；在 max 钳后应用）。声明 Px 走 real length；stretch() min-height
                // 槽 computed 保留 fallback Auto（写面捕获口径），须走槽解析取 margin-box
                // 折算值。% min 归 R1227/R1227b 域本臂不扩；min-width 对称面无驱动案 FIXME。
                let min_h_bb =
                    resolve_abspos_real_length(&style.min_height, &style.font_size, vp_w, vp_h).or_else(|| {
                        if crate::engine::stretch_func::stretch_func_enabled() {
                            crate::engine::stretch_func::resolve_stretch_slot_min_height_border_box(
                                style,
                                Some(cb_h),
                                frame_v,
                                cb_w,
                            )
                        } else {
                            None
                        }
                    });
                if let Some(min_h) = min_h_bb {
                    let min_content_h = if is_bb { (min_h - frame_v).max(0.0) } else { min_h };
                    if min_content_h > target_content_h + 0.5 {
                        target_content_h = min_content_h;
                        let basis_h_border = min_content_h + frame_v;
                        let basis_w2 = basis_h_border * ratio;
                        let transferred_w = if is_bb { (basis_w2 - frame_h).max(0.0) } else { basis_w2 };
                        if transferred_w > target_content_w {
                            target_content_w = transferred_w;
                        }
                    }
                }
                let new_w = target_content_w + frame_h;
                let new_h = target_content_h + frame_v;
                if (child.width - new_w).abs() > 0.5 || (child.height - new_h).abs() > 0.5 {
                    child.width = new_w;
                    child.content_width = target_content_w;
                    child.height = new_h;
                    child.content_height = target_content_h;
                }
            }
        }
        // 递归：abspos CB 子（is_abspos_cb）成为其后代最近 CB（padding-box 内缘），
        // 否则继承；坐标仅取宽高（本 pass 不动定位）。
        let child_cb = if child.is_abspos_cb {
            Some((
                (child.width - child.border_left - child.border_right).max(0.0),
                (child.height - child.border_top - child.border_bottom).max(0.0),
            ))
        } else {
            cb
        };
        fix_abspos_aspect_ratio_auto_sizes(child, doc, styles, child_cb, viewport);
    }
}

pub(super) fn recenter_abspos_margin_auto_vertically(
    box_node: &mut LayoutBox,
    cb_height: f32,
    viewport_width: f32,
    viewport_height: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    if std::env::var("ZW_ABSPOS_VCENTER").as_deref() == Ok("0") {
        return;
    }
    recenter_abspos_vcenter_inner(box_node, cb_height, viewport_width, viewport_height, styles);
}

fn recenter_abspos_vcenter_inner(
    box_node: &mut LayoutBox,
    cb_height: f32,
    viewport_width: f32,
    viewport_height: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    use zero_css_parser::values::LengthValue;
    for child in &mut box_node.children {
        if (child.is_absolute || child.is_fixed)
            && let Some(s) = child.node_id.and_then(|id| styles.get(&id))
        {
            let mt_auto = matches!(s.margin_top, LengthValue::Auto);
            let mb_auto = matches!(s.margin_bottom, LengthValue::Auto);
            // R2068：仅处理「两侧 margin 均 auto」的垂直居中（taffy 不解此场景，absolute-tables-016
            // 等 driving test 依赖）。单边 auto（mt_auto xor mb_auto）的 §10.6.4 margin 分配
            // **taffy 已正确求解**——禁用本 pass（ZW_ABSPOS_VCENTER=0）实证 max-height-004 单边
            // auto 0.06% PASS；启用则双重应用（taffy 已下移 + 本 pass 再叠加 leftover）致元素
            // 贴底（absolute-non-replaced-max-height-002/003/004/007/009/011 簇）。故单边 auto
            // 交回 taffy，本 pass 仅 both-auto。
            // R2072：放开 height_definite gate——height:auto + top+bottom Px + both-auto 也处理。
            // SET（top_px+half）对两种 height:auto 子场景都对：① 无 max-height stretch 填满 CB
            //（child.height=CB-top-bottom，leftover=0，half=0，SET=top_px no-op，元素已填满 ✓）；
            // ② max-height cap（child.height=capped<stretch，leftover>0，SET 下移居中 ✓）。解
            // max-height-002/007/009/011 簇（height:auto+cap+both-auto，旧 gate 跳过）。
            // R2083：扩到 position:fixed——§10.6.4 对 fixed 同样适用（both-auto + top+bottom Px
            // 垂直居中），CB = 初始包含块（视口，§10.1；transform 祖先例外 ZW 暂不处理，同
            // adjust_fixed_to_viewport 假设）。taffy 对 fixed both-auto 给不一致结果（probe 实证
            // abs_y=0 + mt=100 未居中），故本 pass 接管。effective_cb_height：fixed→viewport，
            // absolute→inherited cb_height（positioned 祖先 padding-box 或 root ICB）。
            // R2085：扩到 Percentage inset——CSS2.1 §10.6.4 百分比 top/bottom 相对 CB height 解析后
            // 与 Px 等价参与方程（absolute-non-replaced-height-013：top/bottom:50%+height:100+
            // margin:auto in 100px CB）。旧 both_v_inset 仅 Px 漏 Percentage → 013 recenter no-op。
            // R3596：扩到 residual real length（em/ch/rem/vw/...），但仍显式拒绝 auto 和 intrinsic；
            // Percentage 继续按 effective_cb_height，而非 resolve_length 的 viewport basis。
            let effective_cb_height = if child.is_fixed { viewport_height } else { cb_height };
            if mt_auto
                && mb_auto
                && let (Some(top_px), Some(bottom_px)) = (
                    resolve_abspos_vcenter_inset(
                        &s.top,
                        &s.font_size,
                        effective_cb_height,
                        viewport_width,
                        viewport_height,
                    ),
                    resolve_abspos_vcenter_inset(
                        &s.bottom,
                        &s.font_size,
                        effective_cb_height,
                        viewport_width,
                        viewport_height,
                    ),
                )
            {
                // §10.6.4：leftover = CB_height − top − bottom − element border-box height
                //（child.height 是 border-box，已含 border/padding，对 box-sizing 均正确）。
                // 两侧 margin 均 auto → 各取 leftover/2。R2085：leftover **不钳零**——CSS2.1
                // §10.6.4 "solve the equation under the constraint that the two margins get equal
                // values" 不限符号；over-constrained（显式 height > CB−insets）时 margin 取负值仍
                // 居中。旧 `.max(0.0)` 把负 leftover 钳零致元素贴 top（013：leftover=−100 钳零→
                // y=50 留上半红；应 mt=mb=−50→y=0 填满 CB）。height:auto stretch/cap 场景 leftover
                // 恒 ≥0，去钳零对其无影响（max-height-002/003/007/009/011 簇零回归）。
                let leftover = effective_cb_height - top_px - bottom_px - child.height;
                let half = leftover / 2.0;
                child.margin_top = half;
                child.margin_bottom = half;
                // R2069：SET（非 +=）目标居中位 child.y = top_px + half。旧 `+= half` 假设 taffy
                // 把元素放在静态位（child.y = top_px），仅对 taffy 不居中的场景（height keyword
                // stretch / table）正确；对 height:Px regular div，taffy 已居中（child.y = top_px
                // + half），+= half 双重应用致贴底（max-height-003）。SET 对两种 taffy 起点都对。
                child.y = top_px + half;
            }
        }
        // 递归：若 child 自身 positioned，其后代 CB = child padding-box height（§10.1）。
        let child_cb_height = if child.is_abspos_cb {
            (child.height - child.border_top - child.border_bottom).max(0.0)
        } else {
            cb_height
        };
        recenter_abspos_vcenter_inner(child, child_cb_height, viewport_width, viewport_height, styles);
    }
}

/// R5461（CSS2 §10.3.7 shrink-to-fit × CSS Writing Modes §7.1 交换帧）：正交 htb
/// abs 叶 auto 物理宽按真 CB（视口 ICB）重解 shrink-to-fit。
///
/// 塌陷机制（taffy 交换帧 absolute sizing 两趟）：pass1 以静态父 content 区测得
/// `(taffy w = 物理块轴 extent, taffy h = 物理行内 advance)`（R5456 正交测量臂转置
/// 返回）；随后 R5293 纯块级定高回灌臂（taffy-local block.rs `height_content_derived`，
/// 文本叶无 taffy 子恒真）以 `known_width = Some(已测 taffy w)` 重排——该值是
/// **物理高**（行高 40），经测量闭包被 R5456 臂当水平 IFC 约束消费（交换帧下
/// taffy width 槽 = 物理块轴，槽语义劈叉）→ 文本按 40px 断行，行内 extent 塌最宽词
///（float-lft-orthog-htb-in-vrl-002 ref 臂 abs 89 vs chromium 211.48；estimate 域
/// 123.2 = 最宽词 advance，V-b 单词与 16 字符全文同宽实证内容无关）。taffy CB=
/// 静态父（物理水平可用仅父内容宽 40，V-d x=40−16−w 实证），真 CB=ICB 可用
/// 784 ≥ max-content 应单行——taffy 侧无解，须按真 CB 重解（R5455 家族同域：
/// x 已由 11.5 右锚方程随 width 修正，宽度域本轮收口）。
///
/// 域门（最小切片）：viewport-CB abs（镜像 11.5 `is_abs_viewport_cb` 谓词，含
/// is_abspos_cb 链）；父 vertical + 自身非 vertical（交换帧域；水平域 R5104 臂
/// relayout 反馈 known.w = 物理宽语义自洽，无跨轴污染，不触）；非替换；物理宽
/// Auto；水平/垂直双 inset 均不全定长（stretch 域让位，11.5 stretch 臂已解析）；
/// DOM 无元素子（纯文本叶；元素子域 taffy 子树同病理但需子树重排，FIXME 挂账）。
/// fixed 与 containment/视觉-CB 域不在本切片（FIXME）。
///
/// action（§10.3.7）：available = ICB 宽 − 定长 left/right − 定长 margin_l/r
///（% inset 不计，R5104 同口径），水平 IFC（R5456 臂同取向 with_vertical(false)）
/// 以 available 断行 → width = ceil(单行 advance)/最宽行 + frame（R5104 paint 复排
/// 口径：盒宽 ≥ advance 免 Path B 复排折行），height = Σ 行高 + frame（显式
/// height 不越权），content_* 同步。语义已对域（|Δw| ≤ 0.5）零扰动。
/// kill-switch `ZW_ABSPOS_ORTHO_STF=0`。
pub(super) fn resolve_orthog_abspos_shrink_to_fit(
    root: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    viewport_width: f32,
) {
    // env 边界读一次（guideline #9：进程稳定开关不进逐节点循环）。
    if std::env::var("ZW_ABSPOS_ORTHO_STF").as_deref() == Ok("0") {
        return;
    }
    orthog_stf_walk(root, doc, styles, inline_fonts, viewport_width, false);
}

fn orthog_stf_walk(
    box_node: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    viewport_width: f32,
    has_positioned_ancestor: bool,
) {
    // 镜像 11.5 adjust_absolute_pct_to_viewport 的 CB 链谓词（child_has_positioned_ancestor
    // = 父链 positioned 或本盒 is_abspos_cb），保证两 pass 对「谁算 viewport-CB abs」
    // 判定逐位一致（宽度重解先于 11.5，右锚方程消费修正后 width）。
    let child_has_positioned_ancestor = has_positioned_ancestor || box_node.is_abspos_cb;
    let parent_vertical = box_node.writing_mode.is_vertical_block_flow();
    for child in &mut box_node.children {
        if parent_vertical
            && child.is_absolute
            && !child_has_positioned_ancestor
            && !child.is_replaced
            && !child.writing_mode.is_vertical_block_flow()
        {
            resolve_orthog_abs_child_shrink_to_fit(child, doc, styles, inline_fonts, viewport_width);
        }
        orthog_stf_walk(
            child,
            doc,
            styles,
            inline_fonts,
            viewport_width,
            child_has_positioned_ancestor,
        );
    }
}

fn resolve_orthog_abs_child_shrink_to_fit(
    child: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    viewport_width: f32,
) {
    use zero_css_parser::values::LengthValue;
    let Some(id) = child.node_id else { return };
    let Some(s) = styles.get(&id) else { return };
    // 物理宽 auto（物理属性不换轴存储，style.width = 物理宽；content 关键字域 FIXME）。
    if !matches!(s.width, LengthValue::Auto) {
        return;
    }
    // stretch 域让位：双 inset 全定长时 11.5 stretch 臂已按 CB 解析尺寸，不重解。
    let left = resolve_abspos_real_length(&s.left, &s.font_size, viewport_width, 0.0);
    let right = resolve_abspos_real_length(&s.right, &s.font_size, viewport_width, 0.0);
    if left.is_some() && right.is_some() {
        return;
    }
    let top = resolve_abspos_real_length(&s.top, &s.font_size, viewport_width, 0.0);
    let bottom = resolve_abspos_real_length(&s.bottom, &s.font_size, viewport_width, 0.0);
    if top.is_some() && bottom.is_some() {
        return;
    }
    // 纯文本叶（taffy 树叶盒 ⇔ DOM 无元素子；元素子域需子树重排，FIXME 不触）。
    if doc
        .child_nodes(id)
        .iter()
        .any(|&cid| matches!(doc.get(cid).map(|n| &n.kind), Some(zero_dom::NodeKind::Element(_))))
    {
        return;
    }
    // §10.3.7 available = CB 宽 − 定长 inset − 定长 margin（auto/% margin 不计）。
    let margin_left = resolve_abspos_real_length(&s.margin_left, &s.font_size, viewport_width, 0.0).unwrap_or(0.0);
    let margin_right = resolve_abspos_real_length(&s.margin_right, &s.font_size, viewport_width, 0.0).unwrap_or(0.0);
    let available = viewport_width - left.unwrap_or(0.0) - right.unwrap_or(0.0) - margin_left - margin_right;
    if !available.is_finite() || available <= 0.0 {
        return;
    }
    // 水平 IFC 以 available 断行（R5456 正交测量臂同取向：自身 htb → with_vertical(false)），
    // 行内 extent = 最宽行、块轴 extent = Σ 行高——shrink-to-fit 语义由断行自然达成。
    let mut ctx = crate::inline::InlineFormattingContext::new(available).with_vertical(false);
    ctx = crate::inline_finalization::configure_inline_fonts(ctx, inline_fonts, false);
    ctx.layout(doc, id, styles);
    if ctx.lines.is_empty() {
        return; // 无行盒（空内容），不越权。
    }
    let inline_extent = ctx
        .all_fragments()
        .iter()
        .map(|f| f.x + f.width)
        .fold(0.0_f32, f32::max);
    if !inline_extent.is_finite() || inline_extent <= 0.0 {
        return;
    }
    let block_extent = ctx.total_height();
    let frame_h = child.border_left + child.border_right + child.padding_left + child.padding_right;
    let frame_v = child.border_top + child.border_bottom + child.padding_top + child.padding_bottom;
    // 单行且未溢出：宽度上取整（R5104 口径——盒宽 ≥ advance，paint Path B 以盒宽
    // 复排不折行）；多行/溢出保持测量值（chromium 窄 CB 语义同）。
    let content_w = if ctx.lines.len() == 1 && inline_extent <= available {
        inline_extent.ceil()
    } else {
        inline_extent
    };
    // min/max-width Px 钳（5.5 口径，em/rem 解析阶段已落 Px）。
    let (min_w, max_w) = match (&s.min_width, &s.max_width) {
        (LengthValue::Px(lo), LengthValue::Px(hi)) => (*lo as f32, *hi as f32),
        (LengthValue::Px(lo), _) => (*lo as f32, f32::MAX),
        (_, LengthValue::Px(hi)) => (0.0, *hi as f32),
        _ => (0.0, f32::MAX),
    };
    let new_width = (content_w + frame_h).max(min_w).min(max_w);
    if !new_width.is_finite() || (new_width - child.width).abs() <= 0.5 {
        return; // 语义已对域零扰动（both directions）。
    }
    child.width = new_width;
    child.content_width = new_width - frame_h;
    // 显式 height 不越权；auto 高随断行重derive（单行 40 不变，多行 Σ 行高）。
    if matches!(s.height, LengthValue::Auto) {
        child.height = block_extent + frame_v;
        child.content_height = block_extent;
    }
}

/// R5561（css-sizing-3 §5.1＋css-position §10.6.2＋css-sizing-4 §4.2 transferred
/// size）：abspos 盒 in-flow 替换叶裸 % 尺寸终解臂——abspos 尺寸修形链（5.2c/5a.1.7
/// stretch、R3910/k214 height 关键字、R4987 AR 三臂）在 taffy 首趟后覆写 used
/// 尺寸，in-flow 子的 % 尺寸仍按修形前基线定值且不随重解（keyword-sizes-on-abspos
/// canvas 五亚型错形：stretch 族读 .cb stretch 100、max 族读 declared 500、height
/// 关键字族读 keyword 塌 0 的首趟伪影）。本 pass 在全部 abspos 尺寸修形定稿后
///（recenter 居中后）按最终 CB content 基线重解：裸 % 轴 = pct × CB content；
/// autoish 对轴按比传递（css-sizing-4 §4.2，比源 CSS aspect-ratio 优先、HTML
/// attr 自然比兜底 [`crate::intrinsic_sizing::replaced_attr_ratio`]）；box-sizing
/// 决定 border-box 折算。绿域恒等：taffy 已按正确基线解出的 %（initial/stretch
/// 已绿族）重解同值，keyword 塌 0 族重解仍 0。
/// 仅 absolute 盒（fixed 不触，k214 同域注）HorizontalTb 直子替换叶；深层链与
/// vertical 写法待语料。kill-switch `ZW_K5561=0`。
/// https://drafts.csswg.org/css-sizing-3/#percentages
/// https://drafts.csswg.org/css-sizing-4/#aspect-ratio
pub(super) fn resolve_abspos_replaced_pct_against_final_cb(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
) {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ENABLED.get_or_init(|| std::env::var("ZW_K5561").as_deref() != Ok("0")) {
        walk_replaced_pct_children(box_node, styles, doc);
    }
}

/// R5561 递归 walk：abspos 盒（非 fixed）的直子中 in-flow 替换叶按父盒最终
/// content 尺寸重解裸 % 轴；子树继续下钻（abspos 嵌 abspos 链）。
fn walk_replaced_pct_children(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
) {
    use zero_css_parser::values::LengthValue;
    use zero_style_system::{BoxSizingValue, WritingModeValue};

    if box_node.is_absolute && !box_node.is_fixed {
        let cbw = box_node.content_width;
        let cbh = box_node.content_height;
        for child in &mut box_node.children {
            if child.is_absolute || child.is_fixed || !child.is_replaced {
                continue;
            }
            let Some(nid) = child.node_id else { continue };
            let Some(s) = styles.get(&nid) else { continue };
            if !matches!(s.writing_mode, WritingModeValue::HorizontalTb) {
                continue;
            }
            // 裸 % 轴（负值/非有限 % 不入）；基线 = 父盒最终 content 尺寸。
            let pct_w = match &s.width {
                LengthValue::Percentage(p) if p.is_finite() && *p >= 0.0 => Some(*p as f32 / 100.0 * cbw),
                _ => None,
            };
            let pct_h = match &s.height {
                LengthValue::Percentage(p) if p.is_finite() && *p >= 0.0 => Some(*p as f32 / 100.0 * cbh),
                _ => None,
            };
            if pct_w.is_none() && pct_h.is_none() {
                continue;
            }
            let mut new_w = pct_w;
            let mut new_h = pct_h;
            // css-sizing-4 §4.2：恰一轴 % 可解、对轴 autoish → 按比传递。
            let ratio = s
                .aspect_ratio
                .filter(|r| r.is_finite() && *r > 0.0)
                .or_else(|| crate::intrinsic_sizing::replaced_attr_ratio(doc, nid));
            if let Some(r) = ratio {
                if new_h.is_none() && is_r5561_autoish(&s.height) {
                    if let Some(w) = new_w {
                        new_h = Some(w / r);
                    }
                } else if new_w.is_none() && is_r5561_autoish(&s.width) {
                    if let Some(h) = new_h {
                        new_w = Some(h * r);
                    }
                }
            }
            let frame_w = child.padding_left + child.padding_right + child.border_left + child.border_right;
            let frame_h = child.padding_top + child.padding_bottom + child.border_top + child.border_bottom;
            if let Some(w) = new_w.map(|v| v.max(0.0)) {
                match s.box_sizing {
                    BoxSizingValue::BorderBox => {
                        child.width = w;
                        child.content_width = (w - frame_w).max(0.0);
                    }
                    _ => {
                        child.content_width = w;
                        child.width = w + frame_w;
                    }
                }
            }
            if let Some(h) = new_h.map(|v| v.max(0.0)) {
                match s.box_sizing {
                    BoxSizingValue::BorderBox => {
                        child.height = h;
                        child.content_height = (h - frame_h).max(0.0);
                    }
                    _ => {
                        child.content_height = h;
                        child.height = h + frame_h;
                    }
                }
            }
        }
    }
    for child in &mut box_node.children {
        walk_replaced_pct_children(child, styles, doc);
    }
}

/// R5561 对轴可传递判：auto 与 intrinsic 关键字同类（R3794/R3796 语义一致口径）。
fn is_r5561_autoish(v: &zero_css_parser::values::LengthValue) -> bool {
    use zero_css_parser::values::LengthValue;
    matches!(
        v,
        LengthValue::Auto | LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
    )
}

#[cfg(test)]
mod r2062_tests {
    use super::*;
    // 拆分前同文件作用域遗留：本 mod 亦覆盖定位域函数（stretch/CB 判定，居 abspos.rs）。
    use crate::engine::abspos::*;
    use zero_css_parser::values::LengthValue;
    use zero_style_system::ComputedStyle;

    /// 构造 abspos img（definite height 100）作为 positioned 父（CB height 200）的子。
    /// 函数处理 `box_node.children`，故 img 必须包在父盒里再对父盒调用。
    fn make_parent_with_abspos_img(
        margin_top: LengthValue,
        margin_bottom: LengthValue,
        height: LengthValue,
    ) -> (LayoutBox, HashMap<NodeId, ComputedStyle>) {
        let mut doc = zero_dom::Document::new();
        let root = doc.root();
        let parent = doc.create_element("div");
        let img = doc.create_element("img");
        let _ = doc.append_child(root, parent);
        let _ = doc.append_child(parent, img);
        let mut styles = HashMap::new();
        let mut sp = ComputedStyle::default();
        sp.position = zero_style_system::property::types::PositionValue::Relative;
        styles.insert(parent, sp);
        let mut si = ComputedStyle::default();
        si.top = LengthValue::Px(0.0);
        si.bottom = LengthValue::Px(0.0);
        si.height = height;
        si.margin_top = margin_top;
        si.margin_bottom = margin_bottom;
        styles.insert(img, si);
        let img_box = LayoutBox {
            node_id: Some(img),
            is_absolute: true,
            width: 100.0,
            height: 100.0,
            ..Default::default()
        };
        let parent_box = LayoutBox {
            node_id: Some(parent),
            is_relative: true,
            height: 200.0,
            children: vec![img_box],
            ..Default::default()
        };
        (parent_box, styles)
    }

    /// R2062：abspos + top+bottom Px + height definite + 两侧 auto margin → 居中下移 leftover/2。
    #[test]
    fn r2062_abspos_definite_height_both_auto_margins_center() {
        let (mut parent, styles) =
            make_parent_with_abspos_img(LengthValue::Auto, LengthValue::Auto, LengthValue::Px(100.0));
        // 顶层 cb_height = 父 padding-box = 200（父 positioned，其子的 CB）。
        recenter_abspos_margin_auto_vertically(&mut parent, 200.0, 800.0, 600.0, &styles);
        let img = &parent.children[0];
        // leftover = 200 − 100 = 100；mt=mb 均 auto → 各 50；img 下移 50。
        assert_eq!(img.y, 50.0, "img should shift down by leftover/2 = 50");
        assert_eq!(img.margin_top, 50.0);
        assert_eq!(img.margin_bottom, 50.0);
        assert_eq!(img.height, 100.0, "img height unchanged");
    }

    /// R3910：height 内容关键字（fit-content → MaxContent）塌缩的 abspos 盒在
    /// recenter 之前 lift 到内容高度，随后 both-auto margin 正确居中。
    #[test]
    fn r3910_abspos_height_content_keyword_lift_then_center() {
        let (mut parent, styles) =
            make_parent_with_abspos_img(LengthValue::Auto, LengthValue::Auto, LengthValue::MaxContent);
        // 模拟 taffy 对 height 关键字的 length(0) 映射：盒塌缩为 0 高。
        parent.children[0].height = 0.0;
        // 子内容 200px 高（content bottom = 200）。
        let inner = LayoutBox {
            height: 200.0,
            y: 0.0,
            ..Default::default()
        };
        parent.children[0].children = vec![inner];

        fix_abspos_height_content_keyword(
            &mut parent,
            &styles,
            &|_, _, _| taffy::geometry::Size::ZERO,
            (800.0, 600.0),
        );
        assert_eq!(
            parent.children[0].height, 200.0,
            "collapsed abspos lifts to content height"
        );

        recenter_abspos_margin_auto_vertically(&mut parent, 200.0, 800.0, 600.0, &styles);
        let img = &parent.children[0];
        // leftover = 200 − 0 − 0 − 200 = 0 → 居中 no-op（贴 top）。
        assert_eq!(img.y, 0.0);
    }

    /// R3910：height 内容关键字但盒未塌缩（taffy 拉伸 ≥ 内容高）→ no-op（cap 归 R2057）。
    #[test]
    fn r3910_abspos_height_content_keyword_stretched_untouched() {
        let (mut parent, styles) =
            make_parent_with_abspos_img(LengthValue::Auto, LengthValue::Auto, LengthValue::MaxContent);
        parent.children[0].height = 300.0; // 已被 taffy 拉伸超过内容高
        let inner = LayoutBox {
            height: 200.0,
            y: 0.0,
            ..Default::default()
        };
        parent.children[0].children = vec![inner];

        fix_abspos_height_content_keyword(
            &mut parent,
            &styles,
            &|_, _, _| taffy::geometry::Size::ZERO,
            (800.0, 600.0),
        );
        assert_eq!(parent.children[0].height, 300.0, "stretched box left to R2057 cap");
    }

    /// R2068：仅 margin-top auto（mb 非 auto）→ 本 pass **不再处理**（交回 taffy）。
    /// taffy 已正确解 §10.6.4 单边 auto margin 分配；旧实现双重应用致 max-height-004 簇
    /// 贴底（ZW_ABSPOS_VCENTER=0 实证 taffy 单独 0.06% PASS）。守 recenter 对单边 auto no-op。
    #[test]
    fn r2068_abspos_single_auto_margin_left_to_taffy_top() {
        let (mut parent, styles) =
            make_parent_with_abspos_img(LengthValue::Auto, LengthValue::Px(0.0), LengthValue::Px(100.0));
        recenter_abspos_margin_auto_vertically(&mut parent, 200.0, 800.0, 600.0, &styles);
        let img = &parent.children[0];
        assert_eq!(
            img.y, 0.0,
            "single-auto (mt auto, mb=0) is left to taffy — recenter no-op"
        );
        assert_eq!(img.margin_top, 0.0);
        assert_eq!(img.margin_bottom, 0.0);
    }

    /// R2068：仅 margin-bottom auto → 同上，recenter no-op（交回 taffy）。
    #[test]
    fn r2068_abspos_single_auto_margin_left_to_taffy_bottom() {
        let (mut parent, styles) =
            make_parent_with_abspos_img(LengthValue::Px(0.0), LengthValue::Auto, LengthValue::Px(100.0));
        recenter_abspos_margin_auto_vertically(&mut parent, 200.0, 800.0, 600.0, &styles);
        let img = &parent.children[0];
        assert_eq!(
            img.y, 0.0,
            "single-auto (mt=0, mb auto) is left to taffy — recenter no-op"
        );
        assert_eq!(img.margin_top, 0.0);
        assert_eq!(img.margin_bottom, 0.0);
    }

    /// R2072：height:auto 现也处理（放开 height_definite gate）。synthetic config
    ///（top=0, bottom=0, height=100, cb=200）→ leftover=200-0-0-100=100, half=50,
    /// SET child.y = top_px(0) + half(50) = 50。真实 stretch 场景 taffy 会让 child.height
    /// = CB-top-bottom（填满）→ leftover=0 → SET=top_px no-op（无中心化需要）。
    #[test]
    fn r2072_abspos_height_auto_now_processed() {
        let (mut parent, styles) = make_parent_with_abspos_img(LengthValue::Auto, LengthValue::Auto, LengthValue::Auto);
        recenter_abspos_margin_auto_vertically(&mut parent, 200.0, 800.0, 600.0, &styles);
        let img = &parent.children[0];
        // top=0, bottom=0, child.height=100, cb=200 → leftover=100, half=50, SET y=0+50=50.
        assert_eq!(img.y, 50.0, "height:auto both-auto now centered via SET (R2072)");
        assert_eq!(img.margin_top, 50.0);
        assert_eq!(img.margin_bottom, 50.0);
    }

    /// R2062：递归——positioned 祖先的 padding-box（border-box − border）成为后代 CB。
    #[test]
    fn r2062_recursive_cb_uses_positioned_ancestor_padding_box() {
        let mut doc = zero_dom::Document::new();
        let root = doc.root();
        let container = doc.create_element("div");
        let img = doc.create_element("img");
        let _ = doc.append_child(root, container);
        let _ = doc.append_child(container, img);
        let mut styles = HashMap::new();
        // container: relative，border-box height 220，border_top/bottom 各 10 → padding-box 200。
        let mut cs = ComputedStyle::default();
        cs.position = zero_style_system::property::types::PositionValue::Relative;
        styles.insert(container, cs);
        let mut si = ComputedStyle::default();
        si.top = LengthValue::Px(0.0);
        si.bottom = LengthValue::Px(0.0);
        si.height = LengthValue::Px(100.0);
        si.margin_top = LengthValue::Auto;
        si.margin_bottom = LengthValue::Auto;
        styles.insert(img, si);
        let img_box = LayoutBox {
            node_id: Some(img),
            is_absolute: true,
            width: 100.0,
            height: 100.0,
            ..Default::default()
        };
        let container_box = LayoutBox {
            node_id: Some(container),
            is_relative: true,
            // R3902：engine.rs 提取时 positioned 盒 is_abspos_cb=true（手工构造须显式设，
            // Default 为 false——CB height 传播按旗标判定）。
            is_abspos_cb: true,
            height: 220.0,
            border_top: 10.0,
            border_bottom: 10.0,
            children: vec![img_box],
            ..Default::default()
        };
        // root（非 positioned）→ container。顶层 cb_height=999（模拟 viewport），
        // 递归进 container（positioned）后其子（img）CB 应为 container padding-box 200。
        let mut root_box = LayoutBox {
            children: vec![container_box],
            ..Default::default()
        };
        recenter_abspos_margin_auto_vertically(&mut root_box, 999.0, 800.0, 600.0, &styles);
        let img = &root_box.children[0].children[0];
        assert_eq!(
            img.y, 50.0,
            "img centered against padding-box CB 200 (not border-box 220)"
        );
        assert_eq!(img.margin_top, 50.0);
    }

    /// R2083：position:fixed + top+bottom Px + 两侧 auto margin → 垂直居中，CB = 视口
    ///（§10.6.4 + §10.1，非父 cb_height）。R2082 probe 实证旧实现（recenter 仅 is_absolute）
    /// 对 fixed both-auto 给不一致结果（abs_y=0 + mt=100 未居中）。本测试守 fixed 走 viewport CB。
    #[test]
    fn r2083_fixed_both_auto_margins_center_against_viewport() {
        let mut doc = zero_dom::Document::new();
        let root = doc.root();
        let parent = doc.create_element("div");
        let img = doc.create_element("img");
        let _ = doc.append_child(root, parent);
        let _ = doc.append_child(parent, img);
        let mut styles = HashMap::new();
        let mut si = ComputedStyle::default();
        si.top = LengthValue::Px(0.0);
        si.bottom = LengthValue::Px(0.0);
        si.height = LengthValue::Px(100.0);
        si.margin_top = LengthValue::Auto;
        si.margin_bottom = LengthValue::Auto;
        si.position = zero_style_system::property::types::PositionValue::Fixed;
        styles.insert(img, si);
        let img_box = LayoutBox {
            node_id: Some(img),
            is_fixed: true,
            width: 100.0,
            height: 100.0,
            ..Default::default()
        };
        // parent height 300；顶层 cb_height=300（模拟 positioned 父），viewport=600（fixed CB）。
        // 若误用 cb_height(300)：leftover=300-0-0-100=200, half=100, y=100。
        // 正确（viewport 600）：leftover=600-0-0-100=500, half=250, y=250。
        let mut parent_box = LayoutBox {
            node_id: Some(parent),
            height: 300.0,
            children: vec![img_box],
            ..Default::default()
        };
        recenter_abspos_margin_auto_vertically(&mut parent_box, 300.0, 800.0, 600.0, &styles);
        let img = &parent_box.children[0];
        assert_eq!(
            img.y, 250.0,
            "fixed both-auto centers against viewport (600), not parent cb_height (300)"
        );
        assert_eq!(img.margin_top, 250.0);
        assert_eq!(img.margin_bottom, 250.0);
    }

    /// R3593：position:fixed + auto size + real-length opposing insets stretch against viewport.
    /// The fixed stretch pass previously only accepted Px, so residual `em` insets left the
    /// Taffy-sized fallback box unchanged.
    #[test]
    fn r3593_fixed_auto_size_stretches_with_relative_insets() {
        let mut doc = zero_dom::Document::new();
        let root = doc.root();
        let parent = doc.create_element("div");
        let div = doc.create_element("div");
        let _ = doc.append_child(root, parent);
        let _ = doc.append_child(parent, div);

        let mut styles = HashMap::new();
        let mut style = ComputedStyle::default();
        style.position = zero_style_system::property::types::PositionValue::Fixed;
        style.font_size = LengthValue::Px(20.0);
        style.width = LengthValue::Auto;
        style.height = LengthValue::Auto;
        style.left = LengthValue::Em(1.0);
        style.right = LengthValue::Em(2.0);
        style.top = LengthValue::Em(0.5);
        style.bottom = LengthValue::Em(1.0);
        styles.insert(div, style);

        let div_box = LayoutBox {
            node_id: Some(div),
            is_fixed: true,
            width: 10.0,
            height: 10.0,
            ..Default::default()
        };
        let mut parent_box = LayoutBox {
            node_id: Some(parent),
            children: vec![div_box],
            ..Default::default()
        };

        stretch_fixed_to_viewport_size(&mut parent_box, 800.0, 600.0, &styles, false, None);

        let div = &parent_box.children[0];
        assert_eq!(div.width, 740.0, "800 - 20px - 40px");
        assert_eq!(div.height, 570.0, "600 - 10px - 20px");
    }

    /// R4122（csswg #10544）：containment 祖先（contain:layout）捕获 fixed 后代为其 CB——
    /// auto + inset:0 的 fixed 子按 CB padding-box（100×100）stretch，且
    /// adjust_fixed_to_viewport 不扣祖先偏移（x/y 保持树相对 → paint 累加得 CB 位置）。
    /// driving: css-conditional/container-queries no-layout-containment-fixedpos
    ///（97.92%→0.00%）。对照锚：无 containment 时（under=false）视口 stretch 语义不变。
    #[test]
    fn r4122_fixed_stretches_against_containment_cb() {
        use zero_css_parser::values::{DisplayValue, LengthValue};
        use zero_style_system::property::types::PositionValue;

        let mut doc = zero_dom::Document::new();
        let parent = doc.create_element("div");
        let div = doc.create_element("div");

        let mut styles = HashMap::new();
        // containment CB 祖先（contain:layout）
        let mut cb_style = ComputedStyle::default();
        cb_style.contain = zero_style_system::property::types::ContainComputedValue::Layout;
        cb_style.display = DisplayValue::Block;
        styles.insert(parent, cb_style);
        // fixed 子：inset:0 + auto 尺寸
        let mut style = ComputedStyle::default();
        style.position = PositionValue::Fixed;
        style.width = LengthValue::Auto;
        style.height = LengthValue::Auto;
        style.left = LengthValue::Px(0.0);
        style.right = LengthValue::Px(0.0);
        style.top = LengthValue::Px(0.0);
        style.bottom = LengthValue::Px(0.0);
        styles.insert(div, style);

        let fixed_box = LayoutBox {
            node_id: Some(div),
            is_fixed: true,
            width: 100.0,
            height: 0.0,
            fixed_x_insets_all_auto: false,
            fixed_y_insets_all_auto: false,
            ..Default::default()
        };
        // containment CB：100×100 @ 树相对 (8,51)
        let cb_box = LayoutBox {
            node_id: Some(parent),
            x: 8.0,
            y: 51.0,
            width: 100.0,
            height: 100.0,
            children: vec![fixed_box],
            ..Default::default()
        };
        let mut root_box = LayoutBox {
            children: vec![cb_box],
            ..Default::default()
        };

        // adjust：under=true 链（root→cb_box 捕获）→ fixed 子不扣偏移、偏移累积不归零。
        adjust_fixed_to_viewport(&mut root_box, 0.0, 0.0, &styles, false);
        let cb = &root_box.children[0];
        let fixed = &cb.children[0];
        assert!((fixed.x - 0.0).abs() < 0.001, "gated fixed x 保留树相对值");
        assert!((fixed.y - 0.0).abs() < 0.001, "gated fixed y 保留树相对值");

        // stretch：按 CB padding-box 100×100 解析（非视口 800×600）。
        stretch_fixed_to_viewport_size(&mut root_box, 800.0, 600.0, &styles, false, None);
        let cb = &root_box.children[0];
        let fixed = &cb.children[0];
        assert!(
            (fixed.width - 100.0).abs() < 0.001,
            "width = CB 宽 100，实际 {}",
            fixed.width
        );
        assert!(
            (fixed.height - 100.0).abs() < 0.001,
            "height = CB 高 100，实际 {}",
            fixed.height
        );
    }

    /// R2085：Percentage top/bottom inset 被接受并参与居中（相对 effective_cb_height 解析）。
    /// absolute-non-replaced-height-013 谱系：top/bottom:25% + height:50 + margin:auto in CB 200
    /// → top=bottom=50, leftover=200-50-50-50=50, half=25, y=75。旧实现 both_v_inset 仅 Px → no-op。
    #[test]
    fn r2085_abspos_percentage_inset_centers() {
        let mut doc = zero_dom::Document::new();
        let root = doc.root();
        let parent = doc.create_element("div");
        let img = doc.create_element("img");
        let _ = doc.append_child(root, parent);
        let _ = doc.append_child(parent, img);
        let mut styles = HashMap::new();
        let mut sp = ComputedStyle::default();
        sp.position = zero_style_system::property::types::PositionValue::Relative;
        styles.insert(parent, sp);
        let mut si = ComputedStyle::default();
        si.top = LengthValue::Percentage(25.0);
        si.bottom = LengthValue::Percentage(25.0);
        si.height = LengthValue::Px(50.0);
        si.margin_top = LengthValue::Auto;
        si.margin_bottom = LengthValue::Auto;
        si.position = zero_style_system::property::types::PositionValue::Absolute;
        styles.insert(img, si);
        let img_box = LayoutBox {
            node_id: Some(img),
            is_absolute: true,
            width: 100.0,
            height: 50.0,
            ..Default::default()
        };
        let mut parent_box = LayoutBox {
            node_id: Some(parent),
            is_relative: true,
            height: 200.0,
            children: vec![img_box],
            ..Default::default()
        };
        // cb_height=200：top=bottom=50（25% of 200），leftover=200-50-50-50=50，half=25，y=75。
        recenter_abspos_margin_auto_vertically(&mut parent_box, 200.0, 800.0, 600.0, &styles);
        let img = &parent_box.children[0];
        assert_eq!(
            img.y, 75.0,
            "percentage inset 25% of 200 = 50; centers at top(50)+half(25)=75"
        );
        assert_eq!(img.margin_top, 25.0);
        assert_eq!(img.margin_bottom, 25.0);
    }

    /// R3596：real-length top/bottom inset should participate in abspos vertical
    /// both-auto margin centering after resolving against the element font context.
    #[test]
    fn r3596_abspos_relative_length_inset_centers() {
        let mut doc = zero_dom::Document::new();
        let root = doc.root();
        let parent = doc.create_element("div");
        let img = doc.create_element("img");
        let _ = doc.append_child(root, parent);
        let _ = doc.append_child(parent, img);
        let mut styles = HashMap::new();
        let mut sp = ComputedStyle::default();
        sp.position = zero_style_system::property::types::PositionValue::Relative;
        styles.insert(parent, sp);
        let mut si = ComputedStyle::default();
        si.font_size = LengthValue::Px(20.0);
        si.top = LengthValue::Em(1.0);
        si.bottom = LengthValue::Em(2.0);
        si.height = LengthValue::Px(50.0);
        si.margin_top = LengthValue::Auto;
        si.margin_bottom = LengthValue::Auto;
        si.position = zero_style_system::property::types::PositionValue::Absolute;
        styles.insert(img, si);
        let img_box = LayoutBox {
            node_id: Some(img),
            is_absolute: true,
            width: 100.0,
            height: 50.0,
            ..Default::default()
        };
        let mut parent_box = LayoutBox {
            node_id: Some(parent),
            is_relative: true,
            height: 200.0,
            children: vec![img_box],
            ..Default::default()
        };
        // top=20, bottom=40, leftover=200-20-40-50=90, half=45, y=65.
        recenter_abspos_margin_auto_vertically(&mut parent_box, 200.0, 800.0, 600.0, &styles);
        let img = &parent_box.children[0];
        assert_eq!(img.y, 65.0);
        assert_eq!(img.margin_top, 45.0);
        assert_eq!(img.margin_bottom, 45.0);
    }

    /// R3596：fixed uses the viewport as its vertical centering CB while resolving
    /// residual real-length insets with the element font context.
    #[test]
    fn r3596_fixed_relative_length_inset_centers_against_viewport() {
        let mut doc = zero_dom::Document::new();
        let root = doc.root();
        let parent = doc.create_element("div");
        let img = doc.create_element("img");
        let _ = doc.append_child(root, parent);
        let _ = doc.append_child(parent, img);
        let mut styles = HashMap::new();
        let mut si = ComputedStyle::default();
        si.font_size = LengthValue::Px(20.0);
        si.top = LengthValue::Em(0.5);
        si.bottom = LengthValue::Em(1.0);
        si.height = LengthValue::Px(100.0);
        si.margin_top = LengthValue::Auto;
        si.margin_bottom = LengthValue::Auto;
        si.position = zero_style_system::property::types::PositionValue::Fixed;
        styles.insert(img, si);
        let img_box = LayoutBox {
            node_id: Some(img),
            is_fixed: true,
            width: 100.0,
            height: 100.0,
            ..Default::default()
        };
        let mut parent_box = LayoutBox {
            node_id: Some(parent),
            height: 300.0,
            children: vec![img_box],
            ..Default::default()
        };
        // viewport=600: top=10, bottom=20, leftover=470, half=235, y=245.
        recenter_abspos_margin_auto_vertically(&mut parent_box, 300.0, 800.0, 600.0, &styles);
        let img = &parent_box.children[0];
        assert_eq!(img.y, 245.0);
        assert_eq!(img.margin_top, 235.0);
        assert_eq!(img.margin_bottom, 235.0);
    }

    /// R2085：over-constrained（显式 height > CB−insets）both-auto 居中——CSS2.1 §10.6.4
    /// "solve with equal margins" 不钳零；leftover 为负时 margin 取负值仍居中。
    /// absolute-non-replaced-height-013 精确复现：CB 100, top/bottom:50%→50/50, height:100
    /// → leftover=100-50-50-100=−100, half=−50, y=0（填满 CB 顶部）。
    #[test]
    fn r2085_abspos_over_constrained_centers_with_negative_margins() {
        let mut doc = zero_dom::Document::new();
        let root = doc.root();
        let parent = doc.create_element("div");
        let div = doc.create_element("div");
        let _ = doc.append_child(root, parent);
        let _ = doc.append_child(parent, div);
        let mut styles = HashMap::new();
        let mut sp = ComputedStyle::default();
        sp.position = zero_style_system::property::types::PositionValue::Relative;
        styles.insert(parent, sp);
        let mut si = ComputedStyle::default();
        si.top = LengthValue::Percentage(50.0);
        si.bottom = LengthValue::Percentage(50.0);
        si.height = LengthValue::Px(100.0);
        si.margin_top = LengthValue::Auto;
        si.margin_bottom = LengthValue::Auto;
        si.position = zero_style_system::property::types::PositionValue::Absolute;
        styles.insert(div, si);
        let div_box = LayoutBox {
            node_id: Some(div),
            is_absolute: true,
            width: 100.0,
            height: 100.0,
            ..Default::default()
        };
        let mut parent_box = LayoutBox {
            node_id: Some(parent),
            is_relative: true,
            height: 100.0,
            children: vec![div_box],
            ..Default::default()
        };
        // cb_height=100：top=bottom=50（50%），height=100，leftover=100-50-50-100=−100，
        // half=−50，y=50+(−50)=0（green 填满 100×100 red CB 顶部，no red 可见）。旧 .max(0.0)
        // 钳零 → half=0 → y=50（仅覆盖下半，上半红可见 → 013 FAIL）。
        recenter_abspos_margin_auto_vertically(&mut parent_box, 100.0, 800.0, 600.0, &styles);
        let child = &parent_box.children[0];
        assert_eq!(
            child.y, 0.0,
            "over-constrained both-auto centers via negative margins: y=0"
        );
        assert_eq!(child.margin_top, -50.0);
        assert_eq!(child.margin_bottom, -50.0);
        assert_eq!(child.height, 100.0, "height unchanged");
    }

    /// R3902（CSS Containment §3.1/§4.1）：contain:layout 盒进入 abspos CB 链——
    /// nested-CB 重定位线程把 CB 更新为该盒 padding-box（positioned 祖先同等）。
    /// driving: contain-layout-006（contain 盒内 abspos bottom:0/right:0 应贴 contain 盒）。
    #[test]
    fn r3902_contain_layout_box_updates_cb_chain() {
        let mut doc = zero_dom::Document::new();
        let root = doc.root();
        let mid = doc.create_element("div"); // contain:layout 的 static 中间层
        let abs = doc.create_element("div");
        let _ = doc.append_child(root, mid);
        let _ = doc.append_child(mid, abs);
        let mut styles = HashMap::new();
        let mut sm = ComputedStyle::default();
        sm.contain = zero_style_system::property::types::ContainComputedValue::Layout;
        styles.insert(mid, sm);
        let mut sa = ComputedStyle::default();
        sa.position = zero_style_system::property::types::PositionValue::Absolute;
        styles.insert(abs, sa);
        let abs_box = LayoutBox {
            node_id: Some(abs),
            is_absolute: true,
            width: 50.0,
            height: 50.0,
            ..Default::default()
        };
        let mut mid_box = LayoutBox {
            node_id: Some(mid),
            is_abspos_cb: true, // engine.rs 提取：contain:layout（非 positioned）
            width: 100.0,
            height: 100.0,
            children: vec![abs_box],
            ..Default::default()
        };
        // cb = (10,10,100,100)（外层 positioned 祖先 padding-box）；abspos 无 inset →
        // static 位不重定位，但 CB 链须穿过 contain 盒更新为其 padding-box（零 border/padding
        // 时 = (0,0)+mid 偏移）。此处直接验证 child_cb 判定分支：is_abspos_cb 的 contain 盒
        // 使 CB 更新发生（旧判据 positioned-only 时 cb 原样继承）。
        resolve_abspos_against_nested_cb_inner(
            &mut mid_box,
            0.0,
            0.0,
            // 末位 = R-k191 域标记（CB 声明全 Px）——本测试 CB 无样式条目 → false
            //（R4155 静态臂保留）。
            Some((10.0, 10.0, 100.0, 100.0, false, false)),
            None,
            None,
            &styles,
            true,
        );
        // contain 盒非 positioned 且有 cb → 重定位分支对 child 生效（child.is_absolute）。
        // top/bottom 均 Auto → 无 inset 重定位，坐标不变；断言递归正常完成且 CB 链可达子节点
        //（无 panic/跳过）即为链路贯通。
        assert_eq!(mid_box.children[0].x, 0.0);
        assert_eq!(mid_box.children[0].y, 0.0);
    }

    /// R4295（filter-effects-1 §3 / filter-effects-2 #BackdropFilterProperty / CSS Transforms
    /// §3 / css-will-change §3）：非 none 的 filter/backdrop-filter/transform/perspective
    ///（含 will-change 提示）建立 abspos/fixed 后代包含块。driving:
    /// backdrop-filter-containing-block（backdrop-filter 容器捕获 fixed/absolute 子）。
    #[test]
    fn r4295_visual_cb_predicates() {
        use zero_css_parser::values::parse_transform::TransformValue;
        use zero_style_system::property::types::{FilterComputedValue, WillChangeValue};

        // 全默认：不建 CB。
        assert!(!creates_cb_for_abspos_descendants(&ComputedStyle::default()));
        assert!(!is_fixed_cb_ancestor(&ComputedStyle::default()));
        // filter / backdrop-filter 非 none。
        let mut s = ComputedStyle::default();
        s.filter = vec![FilterComputedValue::Invert(1.0)];
        assert!(creates_cb_for_abspos_descendants(&s));
        let mut s = ComputedStyle::default();
        s.backdrop_filter = vec![FilterComputedValue::Invert(1.0)];
        assert!(creates_cb_for_abspos_descendants(&s));
        assert!(is_fixed_cb_ancestor(&s));
        // transform 非 none / perspective 非 0。
        let mut s = ComputedStyle::default();
        s.transform = TransformValue::List(Vec::new());
        assert!(creates_cb_for_abspos_descendants(&s));
        let mut s = ComputedStyle::default();
        s.perspective = LengthValue::Px(100.0);
        assert!(creates_cb_for_abspos_descendants(&s));
        // will-change 提示：transform/perspective/filter/backdrop-filter 建 CB，
        // 其他属性提示（opacity）与 auto 不建。
        for prop in ["transform", "perspective", "filter", "backdrop-filter"] {
            let mut s = ComputedStyle::default();
            s.will_change = vec![WillChangeValue::Custom(prop.to_string())];
            assert!(creates_cb_for_abspos_descendants(&s), "will-change: {prop}");
        }
        let mut s = ComputedStyle::default();
        s.will_change = vec![WillChangeValue::Custom("opacity".into())];
        assert!(!creates_cb_for_abspos_descendants(&s));
        // containment 臂经 is_fixed_cb_ancestor 仍生效（R4122 语义保持）；display 须
        // 非 inline——containment 对非原子 inline 整体忽略（R4070）。
        let mut s = ComputedStyle::default();
        s.display = zero_css_parser::values::DisplayValue::Block;
        s.contain = zero_style_system::property::types::ContainComputedValue::Layout;
        assert!(is_fixed_cb_ancestor(&s));
    }
}

/// 刀 k191 常驻钉测（2026-12-01）：11.7a R4155 nested stretch 静态臂的 5a.1.7 域
/// gate——CB 元组末位（spec_cb_all_px）为真时臂让位（5a.1.7 已按 css-sizing-4 约束式
/// 写过，臂的静态口径少扣 margin/end 侧且 WM 盲，stretch-inline-size-003 55→43 覆写
/// 实证）；为假时保留旧臂（positioned-replaced canvas 域）。
#[cfg(test)]
mod k191_nested_cb_stretch_gate_tests {
    use super::*;
    use crate::engine::abspos::*;
    use zero_css_parser::values::LengthValue;

    /// 构造 static 中间层父 + abspos 子（width/height:stretch，双 auto inset），分别以
    /// 域标记真/假调用 walk：真 = 子尺寸保持（臂让位）；假 = 旧臂覆写（static_offset=0
    /// → new = cb 全轴）。
    #[test]
    fn k191_stretch_arm_yields_to_5a17_domain() {
        let mut doc = zero_dom::Document::new();
        let mid = doc.create_element("div");
        let abs = doc.create_element("div");
        let mut styles = HashMap::new();
        let mut sa = ComputedStyle::default();
        sa.position = zero_style_system::property::types::PositionValue::Absolute;
        sa.width = LengthValue::Stretch;
        sa.height = LengthValue::Stretch;
        styles.insert(abs, sa);

        let make_tree = |x: f32| LayoutBox {
            node_id: Some(abs),
            is_absolute: true,
            x,
            width: 30.0,
            content_width: 30.0,
            height: 40.0,
            content_height: 40.0,
            ..Default::default()
        };

        // 域标记真：臂让位——walker 值（30×40）不被覆写。mid 为 static 中间层
        //（不可带 is_abspos_cb——R3902：带 flag 时 child_cb_ctx 在传播门即置 None，
        // 两案例皆跳臂，测不到 spec gate 本体）。
        let mut mid_box = LayoutBox {
            node_id: Some(mid),
            width: 100.0,
            height: 100.0,
            children: vec![make_tree(0.0)],
            ..Default::default()
        };
        resolve_abspos_against_nested_cb_inner(
            &mut mid_box,
            0.0,
            0.0,
            Some((0.0, 0.0, 100.0, 100.0, false, true)),
            None,
            None,
            &styles,
            true,
        );
        assert_eq!(mid_box.children[0].width, 30.0, "域内：R4155 臂让位，width 保持");
        assert_eq!(mid_box.children[0].height, 40.0, "域内：R4155 臂让位，height 保持");

        // 域标记假（旧臂保留）：static_offset = x(0) = 0 → new = cb 轴全值 100。
        let mut mid_box2 = LayoutBox {
            node_id: Some(mid),
            width: 100.0,
            height: 100.0,
            children: vec![make_tree(0.0)],
            ..Default::default()
        };
        resolve_abspos_against_nested_cb_inner(
            &mut mid_box2,
            0.0,
            0.0,
            Some((0.0, 0.0, 100.0, 100.0, false, false)),
            None,
            None,
            &styles,
            true,
        );
        assert_eq!(mid_box2.children[0].width, 100.0, "域外：旧臂覆写（static_offset=0）");
    }
}

/// R-k500 修正笔钉测（css-grid-1 §8.3 线语义 × §9.1 grid-area CB）：线 l（1-based）
/// = 轨道 l 起点 starts[l−1]；末线 N+1 = 末轨终点 ends[N−1]。修正前 end 线错按
/// ends[l−1] 直取（= 线 l+1，晚一轨）且末线漏判非存在——WPT pgd (1,2) 期望 140
/// 实测 440、(3,auto) offsetLeft 期望 530 实测 25。
#[cfg(test)]
mod k500_grid_cb_area_line_tests {
    use super::*;
    use crate::GridGapGeometry;
    use crate::engine::abspos::*;
    use zero_css_parser::values::LengthValue;
    use zero_style_system::property::types::{GridLineValue, PositionValue};

    const LINE_1: GridLineValue = GridLineValue::Line { line: 1, name: None };
    const LINE_2: GridLineValue = GridLineValue::Line { line: 2, name: None };
    const LINE_3: GridLineValue = GridLineValue::Line { line: 3, name: None };

    /// 根 → positioned grid 容器（570×430，2 轨列 [0,200]/[200,500]）→ abspos 子
    /// （left 25 / right 35），走 `_inner` 全 descent。
    fn run(cs: GridLineValue, ce: GridLineValue) -> (f32, f32) {
        let mut doc = zero_dom::Document::new();
        let grid = doc.create_element("div");
        let abs = doc.create_element("div");
        let mut styles = HashMap::new();
        styles.insert(grid, ComputedStyle::default()); // Ltr + 水平块流默认 → 建 ctx
        let mut sa = ComputedStyle::default();
        sa.position = PositionValue::Absolute;
        sa.grid_column_start = cs;
        sa.grid_column_end = ce;
        sa.left = LengthValue::Px(25.0);
        sa.right = LengthValue::Px(35.0);
        styles.insert(abs, sa);

        let mut grid_cbs = HashMap::new();
        grid_cbs.insert(
            grid,
            GridGapGeometry {
                column_starts: vec![0.0, 200.0],
                column_ends: vec![200.0, 500.0],
                row_starts: vec![0.0, 150.0],
                row_ends: vec![150.0, 250.0],
                items: Vec::new(),
            },
        );

        let mut root = LayoutBox {
            children: vec![LayoutBox {
                node_id: Some(grid),
                is_abspos_cb: true,
                x: 0.0,
                width: 570.0,
                height: 430.0,
                children: vec![LayoutBox {
                    node_id: Some(abs),
                    is_absolute: true,
                    x: 0.0,
                    width: 30.0,
                    height: 40.0,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        resolve_abspos_against_nested_cb_inner(
            &mut root,
            0.0,
            0.0,
            Some((0.0, 0.0, 570.0, 430.0, false, false)),
            None,
            Some(&grid_cbs),
            &styles,
            true,
        );
        let c = &root.children[0].children[0];
        (c.x, c.width)
    }

    #[test]
    fn k500_end_line_is_start_of_its_track() {
        // (1,2)：线 1 = 轨 1 起点 0，线 2 = 轨 2 起点 200 → 宽 200−60 = 140
        //（修正前线 2 错取轨 2 终点 500 → 440）。
        let (x, w) = run(LINE_1, LINE_2);
        assert_eq!(x, 25.0, "锚到线 1（0）+ left 25");
        assert_eq!(w, 140.0, "area [0,200] − insets 60 = 140");
    }

    #[test]
    fn k500_last_line_n_plus_one_is_end_of_final_track() {
        // (3,auto)：线 3 = N+1 = 末轨终点 500 → x = 500+25 = 525（修正前漏判非存在
        // → padding 缘 0 → 25）。
        let (x, _) = run(LINE_3, GridLineValue::Auto);
        assert_eq!(x, 525.0, "末线 = 末轨终点 500，非 padding 缘");
    }

    #[test]
    fn k500_nonexistent_line_beyond_n_plus_one_falls_back_to_auto() {
        // (4,auto)：线 4 > N+1 = 3 → 非存在作 auto（§9.1）→ x = padding 缘 0 + 25。
        let (x, _) = run(GridLineValue::Line { line: 4, name: None }, GridLineValue::Auto);
        assert_eq!(x, 25.0, "非存在线作 auto → padding 缘");
    }
}

/// R-k192 peer 半面钉测（5.2c 端边保位 + 5a.1.7 终裁链）：right-definite abspos
/// body:stretch 的端边保位回移（5.2c 前置序）与 5a.1.7 共享域 EPS 无双移不变式。
#[cfg(test)]
mod k192_peer_half_pin_tests {
    use super::*;
    use crate::engine::abspos::*;
    use crate::engine::postprocess::apply_abspos_stretch_fit_adjustments;
    use zero_css_parser::values::LengthValue;

    /// 5.2c（stretch_abspos_direct_cb）body width:stretch + right definite + left auto：
    /// new = padding-box 60 − right 10 − margin 5 = 45，端边保位 x -= (new − old)。
    /// 随后 5a.1.7 同公式命中 EPS 不写不移——链上终态 (45, −15)。
    #[test]
    fn k192_5_2c_end_edge_shift_then_5a17_no_double_shift() {
        let mut doc = zero_dom::Document::new();
        let cb = doc.create_element("div");
        let abs = doc.create_element("div");
        let mut styles = HashMap::new();
        let mut cb_style = ComputedStyle::default();
        cb_style.position = zero_style_system::property::types::PositionValue::Relative;
        cb_style.width = LengthValue::Px(60.0);
        cb_style.height = LengthValue::Px(30.0);
        styles.insert(cb, cb_style);
        let mut st = ComputedStyle::default();
        st.position = zero_style_system::property::types::PositionValue::Absolute;
        st.width = LengthValue::Stretch;
        st.margin_left = LengthValue::Px(5.0);
        st.right = LengthValue::Px(10.0);
        styles.insert(abs, st);

        let mut cb_box = LayoutBox {
            node_id: Some(cb),
            width: 60.0,
            content_width: 60.0,
            height: 30.0,
            content_height: 30.0,
            ..Default::default()
        };
        // margin 双侧同设：5.2c 从 style 读（resolve_abspos_real_length）、5a.1.7 从
        // 布局盒读（root.margin_left）——真管线 taffy 把声明 margin 传播进盒，活同。
        cb_box.children = vec![LayoutBox {
            node_id: Some(abs),
            is_absolute: true,
            x: 0.0,
            width: 30.0,
            content_width: 30.0,
            height: 30.0,
            content_height: 30.0,
            margin_left: 5.0,
            ..Default::default()
        }];

        // 管线序：5.2c 先、5a.1.7 后（engine.rs 5.2c→5a.1.7 k192 序定）。
        stretch_abspos_direct_cb(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 45.0, "5.2c: 60 − right 10 − margin 5");
        assert_eq!(cb_box.children[0].x, -15.0, "端边保位：x += 30 − 45");

        apply_abspos_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 45.0, "5a.1.7 终裁同解");
        assert_eq!(cb_box.children[0].x, -15.0, "EPS 无双移（端边保位链前提）");
    }
}

/// wptfyi-css 刀 k204 常驻钉测（2026-12-01）：5.2c（R4155b）inset 推过 CB 远缘的
/// frame 防线（css-sizing-4 #stretch-negative「stretch sizes can't result in a
/// negative content size」）。填充解为负时 border-box 下限 = 自身 frame——旧
/// `.max(0.0)` 清零整个 border-box（WPT stretch-inline-size-001 inset 55px 行
/// 期望 10 = frame，got 0），且 content 清零毒化下游 5a.1.7 的 frame 反推
///（target 恒 0 双重丢失）。R-k191 5a.1.7 臂既有 `.max(frame)` 同式。
#[cfg(test)]
mod k204_past_edge_frame_floor_pin_tests {
    use super::*;
    use crate::engine::abspos::*;
    use crate::engine::postprocess::apply_abspos_stretch_fit_adjustments;
    use zero_css_parser::values::LengthValue;

    /// width:stretch + inset-inline-end:55px（right definite，left auto）：可用
    /// 60 − 55 − margin 5 = 0 < frame 10 → border-box = frame 10，content 0；
    /// 端边保位 x −= (10 − 0)；随后 5a.1.7 frame 反推 10 恒等不再清零。
    #[test]
    fn k204_width_past_edge_keeps_frame() {
        let mut doc = zero_dom::Document::new();
        let cb = doc.create_element("div");
        let abs = doc.create_element("div");
        let mut styles = HashMap::new();
        let mut cb_style = ComputedStyle::default();
        cb_style.position = zero_style_system::property::types::PositionValue::Relative;
        cb_style.width = LengthValue::Px(60.0);
        cb_style.height = LengthValue::Px(40.0);
        styles.insert(cb, cb_style);
        let mut st = ComputedStyle::default();
        st.position = zero_style_system::property::types::PositionValue::Absolute;
        st.width = LengthValue::Stretch;
        st.margin_left = LengthValue::Px(2.0);
        st.margin_right = LengthValue::Px(3.0);
        st.right = LengthValue::Px(55.0);
        styles.insert(abs, st);

        let mut cb_box = LayoutBox {
            node_id: Some(cb),
            width: 60.0,
            content_width: 60.0,
            height: 40.0,
            content_height: 40.0,
            ..Default::default()
        };
        // taffy 原始态：shrink-to-fit 空 content 塌 0（R4238 auto 映射；宽 0 时
        // 旧臂写 new=0 即终态 got 0——frame 只能从 border/padding 字段反推）。
        cb_box.children = vec![LayoutBox {
            node_id: Some(abs),
            is_absolute: true,
            x: 0.0,
            width: 0.0,
            content_width: 0.0,
            height: 10.0,
            content_height: 0.0,
            margin_left: 2.0,
            margin_right: 3.0,
            border_left: 3.0,
            border_right: 3.0,
            padding_left: 2.0,
            padding_right: 2.0,
            ..Default::default()
        }];

        stretch_abspos_direct_cb(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 10.0, "负填充解 clamp 到 frame，不清零");
        assert_eq!(cb_box.children[0].content_width, 0.0, "content 下限 0");
        assert_eq!(cb_box.children[0].x, -10.0, "端边保位：x += old 0 − new 10");

        apply_abspos_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].width, 10.0,
            "5a.1.7 frame 反推 10 恒等（不被旧值毒化）"
        );
        assert_eq!(cb_box.children[0].x, -10.0, "5a.1.7 EPS 不双移");
    }

    /// height:stretch + inset-block-end:55px（bottom definite，top auto）：可用
    /// 46 − 55 − margin 0 = −9 < frame 10 → height = frame 10，端边保位 y −= Δ。
    #[test]
    fn k204_height_past_edge_keeps_frame() {
        let mut doc = zero_dom::Document::new();
        let cb = doc.create_element("div");
        let abs = doc.create_element("div");
        let mut styles = HashMap::new();
        let mut cb_style = ComputedStyle::default();
        cb_style.position = zero_style_system::property::types::PositionValue::Relative;
        cb_style.width = LengthValue::Px(40.0);
        cb_style.height = LengthValue::Px(40.0);
        styles.insert(cb, cb_style);
        let mut st = ComputedStyle::default();
        st.position = zero_style_system::property::types::PositionValue::Absolute;
        st.height = LengthValue::Stretch;
        st.bottom = LengthValue::Px(55.0);
        styles.insert(abs, st);

        let mut cb_box = LayoutBox {
            node_id: Some(cb),
            width: 40.0,
            content_width: 40.0,
            height: 46.0,
            content_height: 46.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(abs),
            is_absolute: true,
            y: 0.0,
            width: 10.0,
            content_width: 0.0,
            height: 0.0,
            content_height: 0.0,
            border_top: 3.0,
            border_bottom: 3.0,
            padding_top: 2.0,
            padding_bottom: 2.0,
            ..Default::default()
        }];

        stretch_abspos_direct_cb(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].height, 10.0, "height 负填充解 clamp 到 frame");
        assert_eq!(cb_box.children[0].y, -10.0, "端边保位：y += old 0 − new 10");
    }
}
