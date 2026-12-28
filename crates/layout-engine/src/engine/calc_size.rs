//! calc-size() 非 definite 值布局期解析 pass（css-values-5 §8 `calc-size()`）。
//!
//! S2b intrinsic 刀的 layout-engine 半边：style-system 写面把 intrinsic 关键词
//! /`%`/嵌套 indefinite basis 的 `size` 词元形声明原文承载进
//! [`ComputedStyle::calc_size_slots`]（写面 [`calc_size_slot_capture`]），本 pass
//! 在首趟布局后的 sizing pass 组消费——basis 表→px（min/max-content 用
//! intrinsic_sizing 既有测量、fit-content 公式、stretch/%/auto 依父 content
//! 轴长）、sum 内 `size` 叶代换 basis px、`parse_calc`+`CalcContext` 数学求值，
//! 恒 px 写 taffy 尺寸（flex_basis/size/min_size/max_size）后统一重跑。
//!
//! 与 R54xx `apply_flex_item_base_authority` 的次序：本 pass 在其后——base
//! authority 门读 CSS `FlexBasisValue::Auto`（calc-size 原文 parse 失败保持
//! Auto），若先行会以 content 基准覆写本 pass 的解析 basis；后行则本 pass
//! 写入胜出（slot 形声明优先级高于 auto-base 权威修正）。
//!
//! kill-switch：`ZW_CALC_SIZE_BASIS=0` 整 pass 跳过（回退现行为）；
//! `ZW_CALC_SIZE_FLEX_WRAP_FREEZE=0` 仅关 flex 主轴 wrap 单行冻结（H2 刀）。

use super::*;

/// 电池 FACE-MARKER（代码字面 ASCII，b0 剥 face 后 binary 0 命中/b1 命中；
/// 与 style-system 写面捕获侧同串——双臂判别只看 0/非 0）。
#[used]
static CALC_SIZE_S2B_LAYOUT_MARKER: &str = "CALCSIZE-S2 basis-resolve";

/// H 刀 FACE-MARKER（高度轴 intrinsic 测量机器，b0 剥 face 0 命中/b1 命中；
/// ASCII 代码字面——FACE-MARKER 必须代码字面 ASCII 教训）。
#[used]
static H_KNIFE_HEIGHT_MARKER: &str = "HKNIFE-H block-content-height";

/// H2 刀 FACE-MARKER（flex 主轴 wrap 单行冻结，b0 剥 face 0 命中/b1 命中；
/// ASCII 代码字面——FACE-MARKER 必须代码字面 ASCII 教训）。
#[used]
static H2_KNIFE_WRAP_FREEZE_MARKER: &str = "H2KNIFE flex-main-wrap-freeze";

/// k230 FACE-MARKER（flex-basis intrinsic basis 群刀：内容基/bare 关键字槽/
/// auto 链/纯文本内容高，b0 剥 face 0 命中/b1 命中；ASCII 代码字面）。
#[used]
static K230_FB_INTRINSIC_MARKER: &str = "K230FB fb-intrinsic-basis";

/// 栈帧：盒 + 父 content-box 轴长（inline/block）+ 父级样式（flex 主轴判定）。
type Frame<'a> = (&'a LayoutBox, f32, f32, Option<&'a ComputedStyle>);

impl LayoutEngine {
    /// calc-size 承载槽布局期解析（css-values-5 §8 `calc-size()`，S2b）。
    ///
    /// 首趟布局后走 LayoutBox 树：节点样式带 calc_size_slots 时逐槽解析
    /// basis→px、sum 代换求值，写 taffy 对应尺寸字段（后声明胜出已由写面
    /// 清位口径保证槽新鲜）。abspos/fixed 盒跳过（abspos 尺寸链另有 §10.3.x
    /// 修正 pass，basis 语境不同）。返回是否有节点被修改（调用方并入
    /// sizing pass 组统一重跑）。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_calc_size_basis_resolution(
        taffy_tree: &mut TaffyTree<NodeId>,
        root: &LayoutBox,
        dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        doc: &Document,
        provider: Option<&crate::inline::FontMetricProviderHandle>,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        if std::env::var("ZW_CALC_SIZE_BASIS").as_deref() == Ok("0") {
            return false;
        }
        let mut changed = false;
        let mut stack: Vec<Frame> = vec![(root, root.width.max(0.0), viewport_height.max(0.0), None)];
        while let Some((b, cb_w, cb_h, parent_style)) = stack.pop() {
            let inline_frame = b.padding_left + b.padding_right + b.border_left + b.border_right;
            let block_frame = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
            let child_cb_w = (b.width - inline_frame).max(0.0);
            let child_cb_h = (b.height - block_frame).max(0.0);
            let my_style = b.node_id.and_then(|id| styles.get(&id));
            stack.extend(b.children.iter().map(|c| (c, child_cb_w, child_cb_h, my_style)));
            // abspos/fixed 盒跳过（尺寸链另有专 pass；basis 语境不同）
            if b.is_absolute || b.is_fixed {
                continue;
            }
            let Some(id) = b.node_id else { continue };
            let Some(s) = styles.get(&id) else { continue };
            let Some(slots) = s.calc_size_slots.as_ref() else {
                continue;
            };
            let Some(&tid) = dom_to_taffy.get(&id) else { continue };
            let Ok(mut st) = taffy_tree.style(tid).cloned() else {
                continue;
            };
            // sum/basis 内 % 与 em 的求值语境：em 用本元素字号；% 依解析轴
            // 父 content 长度（width/min/max-width/flex-basis row = cb_w，
            // height/min/max-height/flex-basis column = cb_h）。
            let font_px = zero_style_system::computed::resolve_length(&s.font_size, 16.0, None, None);
            // flex-basis 主轴：父 flex column/reverse-column 主轴 = block（cb_h）
            let flex_main_cb_h = parent_style.is_some_and(|ps| {
                matches!(
                    ps.display,
                    zero_css_parser::values::DisplayValue::Flex | zero_css_parser::values::DisplayValue::InlineFlex
                ) && matches!(
                    ps.flex_direction,
                    zero_css_parser::values::FlexDirectionValue::Column
                        | zero_css_parser::values::FlexDirectionValue::ColumnReverse
                )
            });
            // k230：父是否 flex 容器（auto 主轴 size 槽的 flex item 语义臂）。
            let parent_is_flex = parent_style.is_some_and(|ps| {
                matches!(
                    ps.display,
                    zero_css_parser::values::DisplayValue::Flex | zero_css_parser::values::DisplayValue::InlineFlex
                )
            });
            let mut touched = false;
            let set = |px: f32, slot: SlotField, st: &mut taffy::style::Style| {
                let dim = taffy::style::Dimension::length(px);
                match slot {
                    SlotField::FlexBasis => st.flex_basis = dim,
                    SlotField::SizeW => st.size.width = dim,
                    SlotField::SizeH => {
                        st.size.height = dim;
                        // H2 刀（flex 主轴 wrap 单行冻结，css-values-5 §8 ×
                        // css-flexbox-1 §9.9.1）：calc-size() 主尺寸在
                        // available main size 判定语境不定形 ⇒ 换行不可发
                        // 生（全 item 单行）；taffy 把本 pass 写入的
                        // definite 主尺寸直接当换行空间，列向 wrap 容器会
                        // 假换行（calc-size-flex-008：min(size,100px) 定尺
                        // 100 → 60+60 假两行 ✗2.08%；不定形语义应为单行
                        // ＋行内依最终 definite 高收缩 50/50）。行向容器
                        // 换行空间来自父级可用宽度，与本写入正交不受影响。
                        if flex_main_wrap_freeze(s) {
                            st.flex_wrap = taffy::style::FlexWrap::NoWrap;
                        }
                    }
                    SlotField::MinW => st.min_size.width = dim,
                    SlotField::MinH => st.min_size.height = dim,
                    SlotField::MaxW => st.max_size.width = dim,
                    SlotField::MaxH => st.max_size.height = dim,
                }
            };
            // k230：size 槽先于 flex-basis 槽解析（槽链 `calc-size(auto,…)×
            // calc-size(auto,…)`：basis auto 臂读已解析主轴尺寸属性）。
            for (raw, field, axis_h) in [
                (slots.width.as_ref(), SlotField::SizeW, false),
                (slots.height.as_ref(), SlotField::SizeH, true),
                (slots.min_width.as_ref(), SlotField::MinW, false),
                (slots.min_height.as_ref(), SlotField::MinH, true),
                (slots.max_width.as_ref(), SlotField::MaxW, false),
                (slots.max_height.as_ref(), SlotField::MaxH, true),
                (slots.flex_basis.as_ref(), SlotField::FlexBasis, flex_main_cb_h),
            ] {
                let Some(raw) = raw else { continue };
                let cb = if axis_h { cb_h } else { cb_w };
                // flex-basis 槽 auto 臂的「已解析主轴尺寸属性」：st.size 主轴当前值
                //（size 槽先行已写或 converter 落的 definite 声明）。taffy
                // Dimension 为 CompactLength 新类型（k180 同款 tag 判 Length＋
                // value() 取值）。
                let resolved_main = if field == SlotField::FlexBasis {
                    let main_dim = if axis_h { st.size.height } else { st.size.width };
                    (main_dim.tag() == taffy::style::Dimension::length(0.0).tag()).then(|| main_dim.value())
                } else {
                    None
                };
                // 刀㉑b（css-flexbox-1 §7.2.2 flex-basis:content behaves as auto ＋
                // §9.2.2.B transferred base）：replaced 叶 item 的 content 基槽——taffy
                // 固有比在场且交叉 definite（声明定值，或 cross auto-stretchy＋容器定值
                // ＝§9.4 stretch 目标）时，base = transferred（cross × ratio）非 inline
                // 内容测量。k230 `basis_w_in_own_dimension` 对替换元素量 attr 内容宽
                //（canvas width=20 → 20），写 flex_basis=length(20) 定值基反超 R1364
                // 已写的 transferred size.main=6.67（determine_flex_base_size
                // `flex_basis.or(main_size)` 定值基优先）→ 首趟 24 终局（probe
                // content=24 / auto=11 分岔实证；auto 基无槽走 R1364 正确路径）。
                // 镜像 R1364 门组：R3862 cross auto margin 让路（item 不被 stretch）、
                // R4996 align 非拉伸让路（cross 停内容尺寸，容器 cross 推 main 即错）、
                // R5332 border-box 容器 cross 折 content、cross padding 非零保守让路
                //（transfer 基准偏移）。仅裸 `content`（§7.2.2 behaves-as-auto 语义源）；
                // max/min-content 保持 §9.2.2.E 关键字口径。kill-switch
                // `ZW_FLEX_BASIS_SLOT_TRANSFER=0`（pass 内单读）。
                if field == SlotField::FlexBasis
                    && raw.trim().eq_ignore_ascii_case("content")
                    && std::env::var("ZW_FLEX_BASIS_SLOT_TRANSFER").as_deref() != Ok("0")
                    && parent_is_flex
                    && b.is_replaced
                    && b.children.is_empty()
                    && let Some(ratio) = st.aspect_ratio
                    && ratio > 0.0
                    && let Some(ps) = parent_style
                {
                    let cross_auto_margin = if axis_h {
                        matches!(s.margin_left, LengthValue::Auto) || matches!(s.margin_right, LengthValue::Auto)
                    } else {
                        matches!(s.margin_top, LengthValue::Auto) || matches!(s.margin_bottom, LengthValue::Auto)
                    };
                    let cross_css_auto = if axis_h {
                        matches!(s.width, LengthValue::Auto)
                    } else {
                        matches!(s.height, LengthValue::Auto)
                    };
                    let (cross_declared, parent_cross) = if axis_h {
                        (
                            super::sizing::resolve_sizing_definite_real_length(&s.width, s),
                            super::sizing::resolve_sizing_definite_real_length(&ps.width, ps),
                        )
                    } else {
                        (
                            super::sizing::resolve_sizing_definite_real_length(&s.height, s),
                            super::sizing::resolve_sizing_definite_real_length(&ps.height, ps),
                        )
                    };
                    // R4996（css-flexbox-1 §9.4 align-self）：容器 cross 可替换的前提是
                    // item 将被拉伸（self stretch / auto×容器拉伸族）。
                    let stretchy = matches!(s.align_self, zero_css_parser::values::AlignmentValue::Stretch)
                        || matches!(s.align_self, zero_css_parser::values::AlignmentValue::Auto)
                            && matches!(
                                ps.align_items,
                                zero_css_parser::values::AlignmentValue::Auto
                                    | zero_css_parser::values::AlignmentValue::Normal
                                    | zero_css_parser::values::AlignmentValue::Stretch
                            );
                    // R5332（css-flexbox-1 §4.5/§9.4）：stretch 目标 = 容器 content box
                    // cross——border-box 容器 CSS 尺寸含 frame 须折算。与 R1364 臂同款
                    // `ZW_FLEX_TRANSFERRED_CONTENT_CROSS` 开关（两路径口径不分岔）。
                    let content_cross_enabled =
                        std::env::var("ZW_FLEX_TRANSFERRED_CONTENT_CROSS").as_deref() != Ok("0");
                    let parent_cross_content = parent_cross.map(|v| {
                        if content_cross_enabled
                            && matches!(
                                ps.box_sizing,
                                zero_style_system::property::types::BoxSizingValue::BorderBox
                            )
                        {
                            let frame = if axis_h {
                                crate::tree::frame_width(ps)
                            } else {
                                crate::tree::frame_size(ps).1
                            };
                            (v - frame).max(0.0)
                        } else {
                            v
                        }
                    });
                    let cross_px = if let Some(cd) = cross_declared {
                        Some(cd)
                    } else if cross_css_auto && !cross_auto_margin && stretchy {
                        parent_cross_content
                    } else {
                        None
                    };
                    if let Some(cross_px) = cross_px
                        && cross_px > 0.5
                    {
                        // taffy ratio = width/height。column（main=height）：transfer =
                        // cross / ratio；row（main=width）：cross × ratio（R4991 同式）。
                        let transferred = if axis_h { cross_px / ratio } else { cross_px * ratio };
                        set(transferred.max(0.5), field, &mut st);
                        touched = true;
                        continue;
                    }
                }
                // k38461（css-flexbox-1 §9.9.2 flex base size depends on cross
                // size × §9.4 definite item cross）：row nowrap definite-cross
                // 容器的 stretchy height:auto item，裸 intrinsic 关键字 base 已由
                // R695 stretched-item 臂改写 taffy auto 基（测量期 % 高后代已代写
                // definite cross＋比传送宽，taffy 内容基即正确）——此处若仍按
                // intrinsic 测量写回 px，会以 attr 固有值覆写 auto 基
                //（flex-basis-013 keyword 族 canvas 塌 5×5 → base 5 实录）。
                // 同域让位：跳过 flex_basis 槽解析。域门与 R695 四段同表（容器
                // row/nowrap/align-items 拉伸族＋cross definite＋item height:auto/
                // align-self 拉伸族＋laid cross 正）；column 主轴 basis=block 内容
                // 高测量不含 % 传导 FIXME 挂账。仅裸关键字（写面 k230 capture
                // 口径）。kill-switch 与 R695 同总闸 `ZW_FLEX_ITEM_STRETCH_CROSS_CB`。
                if field == SlotField::FlexBasis
                    && !axis_h
                    && std::env::var("ZW_FLEX_ITEM_STRETCH_CROSS_CB").as_deref() != Ok("0")
                    && parent_is_flex
                    && let Some(ps) = parent_style
                    && matches!(
                        ps.flex_direction,
                        zero_css_parser::values::FlexDirectionValue::Row
                            | zero_css_parser::values::FlexDirectionValue::RowReverse
                    )
                    && matches!(ps.flex_wrap, zero_css_parser::values::FlexWrapValue::Nowrap)
                    && matches!(
                        ps.align_items,
                        zero_css_parser::values::AlignmentValue::Auto
                            | zero_css_parser::values::AlignmentValue::Normal
                            | zero_css_parser::values::AlignmentValue::Stretch
                    )
                    && matches!(s.height, LengthValue::Auto)
                    && matches!(
                        s.align_self,
                        zero_css_parser::values::AlignmentValue::Auto
                            | zero_css_parser::values::AlignmentValue::Normal
                            | zero_css_parser::values::AlignmentValue::Stretch
                    )
                    && super::sizing::resolve_sizing_definite_real_length(&ps.height, ps).is_some()
                    && cb_h > 0.5
                    && b.height > 0.5
                    && matches!(raw.as_ref(), "min-content" | "max-content" | "fit-content" | "content")
                    // k38461 census 回归收窄（flex-basis-intrinsics-001 3F 实录）：
                    // 让位域＝子树含 % 高声明后代（base 真依赖 cross）——无 % 后代
                    // 时 px 解析本就正确，跳过反而以 taffy auto 内容测量覆盖
                    //（float 子 100 vs min-content 50）。
                    && super::sizing::subtree_has_pct_height(b, styles)
                {
                    continue;
                }
                // k38462（css-flexbox-1 §9.2/§9.9.2 列向镜像）：column nowrap
                // definite-cross（＝宽）容器的 stretchy height:auto item，裸关键字
                // base 已由 R695 列向臂改写 taffy auto 基（taffy 首趟 % 宽后代原生
                // 解析成功，auto 基内容测量即正确）——axis_h intrinsic 内容高测量
                // 不含 % 传导，写回 px 会以塌 0/attr 值覆写（探针 keyword 全族
                // 50×0 实录）。同域让位。收窄同 row 面：仅子树含 % 宽声明后代
                //（R5368 helper 复用）。kill-switch 同总闸。
                if field == SlotField::FlexBasis
                    && axis_h
                    && std::env::var("ZW_FLEX_ITEM_STRETCH_CROSS_CB").as_deref() != Ok("0")
                    && parent_is_flex
                    && let Some(ps) = parent_style
                    && matches!(
                        ps.flex_direction,
                        zero_css_parser::values::FlexDirectionValue::Column
                            | zero_css_parser::values::FlexDirectionValue::ColumnReverse
                    )
                    && matches!(ps.flex_wrap, zero_css_parser::values::FlexWrapValue::Nowrap)
                    && matches!(
                        ps.align_items,
                        zero_css_parser::values::AlignmentValue::Auto
                            | zero_css_parser::values::AlignmentValue::Normal
                            | zero_css_parser::values::AlignmentValue::Stretch
                    )
                    && matches!(s.height, LengthValue::Auto)
                    && matches!(
                        s.align_self,
                        zero_css_parser::values::AlignmentValue::Auto
                            | zero_css_parser::values::AlignmentValue::Normal
                            | zero_css_parser::values::AlignmentValue::Stretch
                    )
                    && super::sizing::resolve_sizing_definite_real_length(&ps.width, ps).is_some()
                    && cb_w > 0.5
                    && b.width > 0.5
                    && matches!(raw.as_ref(), "min-content" | "max-content" | "fit-content" | "content")
                    && super::sizing::subtree_has_cyclic_pct_width(b, styles)
                {
                    continue;
                }
                let resolved = resolve_slot_px(
                    b,
                    doc,
                    styles,
                    s,
                    raw,
                    cb,
                    font_px,
                    axis_h,
                    field == SlotField::FlexBasis,
                    parent_cb_definite_h(parent_style, font_px),
                    parent_is_flex,
                    resolved_main,
                    provider,
                    viewport_width as f64,
                    viewport_height as f64,
                );
                let Some(px) = resolved else { continue };
                set(px, field, &mut st);
                touched = true;
            }
            if touched {
                let _ = taffy_tree.set_style(tid, st.clone());
                let _ = taffy_tree.mark_dirty(tid);
                changed = true;
            }
        }
        changed
    }
}

/// taffy 尺寸字段槽位（写面物理属性名一一对应）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SlotField {
    FlexBasis,
    SizeW,
    SizeH,
    MinW,
    MinH,
    MaxW,
    MaxH,
}

/// 单槽解析：basis 表→px ＋ sum `size` 代换 ＋ 数学求值（§8 used-value 期）。
///
/// 任一步不可解（intrinsic 高度无测量机器、% basis 无父长语境等）返回
/// None——该槽保持现行为（fail-closed 零漂移），不做近似。
#[allow(clippy::too_many_arguments)]
fn resolve_slot_px(
    b: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    s: &ComputedStyle,
    raw: &str,
    cb: f32,
    font_px: f64,
    axis_h: bool,
    is_flex_basis_slot: bool,
    parent_cb_definite: bool,
    parent_is_flex: bool,
    resolved_main: Option<f32>,
    provider: Option<&crate::inline::FontMetricProviderHandle>,
    vw: f64,
    vh: f64,
) -> Option<f32> {
    // k230：裸 intrinsic 关键字槽（style-system 写面 k230 capture，css-flexbox-1
    // §7.1.1 intrinsic basis）——整值即 basis，sum = `size` 恒等（§8 槽机制复用；
    // converter 关键字塌 length(0) 行为保留为解析失败回落）。
    let (basis, sum) = if raw.starts_with("calc-size(") {
        zero_style_system::calc_size_parts(raw)?
    } else {
        (raw.to_ascii_lowercase(), "size".to_string())
    };
    let basis_px = resolve_basis_px(
        b,
        doc,
        styles,
        s,
        &basis,
        cb,
        font_px,
        axis_h,
        is_flex_basis_slot,
        parent_cb_definite,
        parent_is_flex,
        resolved_main,
        provider,
        vw,
        vh,
    )?;
    // H 刀（高度轴 % 语境）：父高 indefinite 时 sum 内 % 解析 0
    //（css-values-5 §calc-size；auto 容器 `calc-size(any, 31%)` 期望
    // 0px 实证）——旧径以首趟布局内容高近似语境（31% × 内容 10px = 3px
    // 伪值）。basis % 形既有 None 守卫不动（`calc-size(31%, size)` auto
    // 容器回落 auto 行为＝期望 10px）。
    let sum_cb = if axis_h && !parent_cb_definite { 0.0 } else { cb };
    eval_sum_px(&sum, basis_px, sum_cb, font_px, vw, vh)
}

/// calc-size basis 表→px（css-values-5 §8 `<calc-size-basis>`）。
///
/// - 嵌套 calc-size basis（唯一合法函数形）：内层先解——内层 basis 表解析
///   ＋内层 sum `size` 代换取 px，作为外层 basis px（§8 内层嵌套先求值）。
/// - `any` = 0；`stretch` = 父 content 轴长；`fit-content` =
///   min(max-content, max(min-content, 父 content))（css-sizing-3 fit-content
///   公式，arg = 100% ≡ 父 content）；`min-content`/`max-content`/`content`
///   = intrinsic_sizing 既有测量（宽度轴）；高度轴＝block_content_height
///   内容高测量（H 刀，css-sizing-3 intrinsic block-size；1521 b1r 实证
///   宽度测量代高度翻 P2F——禁宽度代高）。
/// - `auto`：本轴声明 definite px（css-flexbox §flex-basis:auto = 主轴尺寸
///   属性，height 槽/column flex-basis 读 height 声明）；flex-basis 槽无
///   definite 声明落 max-content 测量（automatic main size 近似）；width
///   槽 block 盒 = stretch-fit＝父 content 宽（css-sizing-3 §5.3），其余
///   盒型 shrink-to-fit（fit-content 公式）；height 槽无 definite 声明
///   走 block_content_height 内容高测量（H 刀）。
/// - `<length-percentage>`：parse 后经 `CalcContext` 求值（%/em/ch 等语境
///   齐全，负 basis 已被写面文法门拒收，此处双保险钳非负）；高度轴且父
///   高度 indefinite 的 % 形 fail-closed None（§8 不可解 % 使整个
///   calc-size indefinite → 回落属性自动行为，即 b0 现行为——防
///   auto-container 页形以错值覆写致 P2F）。
#[allow(clippy::too_many_arguments)]
fn resolve_basis_px(
    b: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    s: &ComputedStyle,
    basis: &str,
    cb: f32,
    font_px: f64,
    axis_h: bool,
    is_flex_basis_slot: bool,
    parent_cb_definite: bool,
    parent_is_flex: bool,
    resolved_main: Option<f32>,
    provider: Option<&crate::inline::FontMetricProviderHandle>,
    vw: f64,
    vh: f64,
) -> Option<f32> {
    let lb = basis.trim();
    // k299：width 轴 own-dimension 换算的 frame（border+padding 左右和）。
    let frame_w = b.padding_left + b.padding_right + b.border_left + b.border_right;
    if lb.starts_with("calc-size(") {
        let (inner_basis, inner_sum) = zero_style_system::calc_size_parts(lb)?;
        let inner_px = resolve_basis_px(
            b,
            doc,
            styles,
            s,
            &inner_basis,
            cb,
            font_px,
            axis_h,
            is_flex_basis_slot,
            parent_cb_definite,
            parent_is_flex,
            resolved_main,
            provider,
            vw,
            vh,
        )?;
        return eval_sum_px(&inner_sum, inner_px, cb, font_px, vw, vh);
    }
    match lb {
        "any" => Some(0.0),
        "stretch" => Some(cb.max(0.0)),
        // k230（css-values-5 §8 + css-sizing-3 §5.1）：calc-size basis 的 intrinsic
        // 关键词＝**本盒内容基**内在尺寸（content-only，不含自身 specified 宽抬升）
        // ——「specified 宽主导」base 是 intrinsic *contribution*（容器语境子盒贡献）
        // 口径，basis 语境下会把 declared width 当测量值（电池 flex-basis 页
        // width:125px 在效时 max-content 测 125＝×1.2→150 根因）。**分域**：
        // 仅 flex-basis 槽走内容基（css-flexbox-1 §7.1.1 intrinsic flex-basis
        // ＝flex 项内容基语境）；width/min/max 槽保旧 contribution 口径——
        // 插值页 calc-size-width-interpolation 元素无 specified 宽、依赖
        // ::before 伪元素子贡献（200px 父/100px 子），content-only 变体丢
        // 子贡献测 0 → 52 案 P2F（REDLINE 电池实证），width 槽须旧径。
        "max-content" | "content" if !axis_h => {
            // k299：basis 关键词 = intrinsic **size**（css-sizing-3 §3，content-based，
            // 不含自身 specified width）——contribution 口径会把 declared width 当
            // 测量（box-sizing 页 max-width 案 declared 200→400 应 content 7×2=14
            // 实证），width/min/max 槽与 flex-basis 槽同走 content-only 族＋
            // box-sizing 同口径换算（automatic size 语境，box-sizing 页
            // border-box 19/content-box 7 对照）。
            Some(basis_w_in_own_dimension(
                crate::intrinsic_sizing::box_content_max_width_content_only(b, doc, styles),
                s,
                frame_w,
            ))
        }
        "min-content" if !axis_h => {
            // k299：同上——content-only 基＋box-sizing 同口径。
            Some(basis_w_in_own_dimension(
                crate::intrinsic_sizing::block_min_content_width_content_only(b, doc, styles),
                s,
                frame_w,
            ))
        }
        "fit-content" if !axis_h => {
            // k299：content-only 基 fit-content 公式＋box-sizing 同口径换算。
            let min_c = crate::intrinsic_sizing::block_min_content_width_content_only(b, doc, styles);
            let max_c = crate::intrinsic_sizing::box_content_max_width_content_only(b, doc, styles);
            Some(basis_w_in_own_dimension(max_c.min(min_c.max(cb.max(0.0))), s, frame_w))
        }
        // H 刀（高度轴 intrinsic 测量机器）：块容器 intrinsic block-size＝
        // 流内块子高和（css-sizing-3 #intrinsic-sizes-_block）；fit-content
        // v1 塌缩内容高（分片语境 FIXME 随 fragmentation 刀扩）。
        "max-content" | "content" | "min-content" | "fit-content" if axis_h => {
            let content = block_content_height(b, doc, styles, provider, font_px)?;
            let frame = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
            Some(basis_h_in_own_dimension(content, s, frame))
        }
        "auto" => {
            // 本轴声明 definite px（auto basis = 主轴尺寸属性语义）。
            let decl = if axis_h { &s.height } else { &s.width };
            if let Some(px) = declared_len_px(decl, font_px) {
                return Some(px.max(0.0) as f32);
            }
            // k230（css-flexbox-1 §7.1.1/§9.9）：flex-basis 槽 auto＝automatic
            // main size——先取已解析主轴尺寸属性（size 槽先行解析，槽链
            // `calc-size(auto,…)×calc-size(auto,…)`；st.size 主轴 definite
            // Length 即声明或槽值），无则内容基测量（row＝content-only
            // max-content，§5.1 basis 语境；column＝内容高测量——旧径宽度轴
            // block_max_content_width 代主轴高度＝错轴，列页 auto 族根因）。
            if is_flex_basis_slot {
                if let Some(main_px) = resolved_main {
                    return Some(main_px.max(0.0));
                }
                if axis_h {
                    let content = block_content_height(b, doc, styles, provider, font_px)?;
                    let frame = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
                    return Some(basis_h_in_own_dimension(content, s, frame));
                }
                return Some(crate::intrinsic_sizing::box_content_max_width_content_only(
                    b, doc, styles,
                ));
            }
            if axis_h {
                // H 刀：块 auto 高＝内容高测量（css-sizing-3 §5.3 auto
                // block-size content-based；基按 box-sizing 语义维——
                // box-sizing 页 border-box 19px 锚）。
                let content = block_content_height(b, doc, styles, provider, font_px)?;
                let frame = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
                return Some(basis_h_in_own_dimension(content, s, frame));
            }
            // k230：flex item 主轴 size 槽 auto＝内容基（css-flexbox-1 §9.9
            // automatic main size 非 stretch-fit——旧径 Block→cb 把 flex item
            // 拉满容器宽，width 槽页 `calc-size(auto,×1.5)` got 755=500×1.5 根因；
            // 非 flex 父语境 Block→cb stretch-fit 语义保留）。
            if parent_is_flex && matches!(s.display, zero_css_parser::values::DisplayValue::Block) {
                return Some(crate::intrinsic_sizing::box_content_max_width_content_only(
                    b, doc, styles,
                ));
            }
            // width 槽 block 盒 auto = stretch-fit＝父 content 宽（css-sizing-3
            // §5.3 stretch-fit），inline-block/浮动 = shrink-to-fit（fit-content
            // 公式）；height 槽无 definite 声明 fail-closed None（块高度 auto
            // 依内容流，无测量机器——见上 FIXME，回落 b0 现行为防错值 P2F）。
            if matches!(s.display, zero_css_parser::values::DisplayValue::Block) {
                return Some(cb.max(0.0));
            }
            let min_c = crate::intrinsic_sizing::block_min_content_width(b, doc, styles);
            let max_c = crate::intrinsic_sizing::block_max_content_width(b, doc, styles);
            // k299：shrink-to-fit automatic size 与 box-sizing 同口径（box-sizing 页
            // inline-block auto basis border 19/content 7 实证）。
            Some(basis_w_in_own_dimension(max_c.min(min_c.max(cb.max(0.0))), s, frame_w))
        }
        _ => {
            if axis_h && !parent_cb_definite && lb.contains('%') {
                return None;
            }
            let expr = zero_css_parser::values::parse_calc(&format!("calc({lb})"))?;
            let ctx = zero_css_parser::values::CalcContext {
                parent_length: Some(cb as f64),
                font_size: Some(font_px),
                viewport_width: Some(vw),
                viewport_height: Some(vh),
                ..Default::default()
            };
            let px = zero_css_parser::values::eval_calc_with_context(&expr, &ctx)?;
            (px.is_finite() && px >= 0.0).then_some(px as f32)
        }
    }
}

/// width 声明 definite px 读取（auto basis 臂）：关键字/`%`/Calc 混合面
/// None（Calc 混合 % 需容器语境，declared 读法只收可静态解析的定长）。
fn declared_len_px(v: &zero_css_parser::values::LengthValue, font_px: f64) -> Option<f64> {
    match v {
        LengthValue::Auto
        | LengthValue::Percentage(_)
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::FitContent(_)
        | LengthValue::Stretch
        | LengthValue::Calc(_) => None,
        other => {
            let px = zero_style_system::computed::resolve_length(other, font_px, None, None);
            (px.is_finite() && px >= 0.0).then_some(px)
        }
    }
}

/// H 刀：块容器内容高测量（css-sizing-3 #intrinsic-sizes-_block）——流内
/// 块级子盒 border-box 高累加。definite px 子直读（box-sizing 语义维）；
/// auto 子递归内容和＋自身 frame；inline 级/浮动/含 calc-size 槽子/匿名盒
/// v1 fail-closed None（无行盒机器不近似；1521 b1r 实证宽度代高翻 P2F——
/// 禁宽度代高）。子 margin v1 不计（collapse 未建模，靶面无 margin 形）。
fn block_content_height(
    b: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    provider: Option<&crate::inline::FontMetricProviderHandle>,
    font_px: f64,
) -> Option<f32> {
    let mut total = 0.0f32;
    for child in &b.children {
        if child.is_absolute || child.is_fixed {
            continue;
        }
        let cid = child.node_id?;
        let cs = styles.get(&cid)?;
        if matches!(cs.display, zero_css_parser::values::DisplayValue::None) {
            continue;
        }
        if matches!(
            cs.position,
            zero_css_parser::values::PositionValue::Absolute | zero_css_parser::values::PositionValue::Fixed
        ) {
            continue;
        }
        if !matches!(cs.display, zero_css_parser::values::DisplayValue::Block)
            || cs.float != zero_css_parser::values::FloatValue::None
            || cs.calc_size_slots.is_some()
        {
            // inline 级原子盒/浮动/calc-size 槽子：v1 无机器，fail-closed。
            return None;
        }
        let frame = child.padding_top + child.padding_bottom + child.border_top + child.border_bottom;
        let h = if let Some(px) = declared_len_px(&cs.height, font_px) {
            if matches!(cs.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox) {
                // border-box 声明即 border-box 高（frame 不足钳底 frame）。
                (px as f32).max(frame)
            } else {
                px as f32 + frame
            }
        } else {
            block_content_height(child, doc, styles, provider, font_px)? + frame
        };
        total += h;
    }
    // k230（css-sizing-3 §5.2 intrinsic block-size）：纯文本盒（R4355 首趟
    // 盒树无裸文本盒 → children 空 → 旧径和 = Some(0)）——intrinsic 内容高
    // = **自然行盒高**（U1b `resolve_font_metrics_with_provider` 同源数学：
    // Ahem 1.0 比率/provider 真实度量/Number/Length 臂全同首趟行盒）。**非
    // laid content_height**——声明 height 在效时该值被抬升（探针实证
    // height:50px 声明 → basis=50×1.6+23=103≠55 声明值污染），intrinsic 语境
    // 须脱离声明值。单行近似（FIXME: 多行文本行数未建模，语料现形单词短文
    // 本）。空/纯空白文本 = 无行盒 = 0。
    if b.children.is_empty() {
        let sid = b.node_id?;
        let has_text = doc.get(sid).is_some_and(|n| {
            n.children.iter().any(|cid| {
                doc.get(*cid)
                    .is_some_and(|c| matches!(&c.kind, zero_dom::NodeKind::Text(t) if !t.content.trim().is_empty()))
            })
        });
        if !has_text {
            return Some(0.0);
        }
        let s = styles.get(&sid)?;
        let (_, line_h) = crate::inline::resolve_font_metrics_with_provider(Some(s), provider);
        return Some(line_h.max(0.0));
    }
    Some(total)
}

/// H 刀：基值换算到属性 box-sizing 语义维（css-values-5 §calc-size basis
/// 按对应 sizing 属性同法解析；box-sizing 页 border-box `calc-size(auto,
/// size)` 期望 19px＝内容 7＋frame 12 实证基含 frame；intrinsic 关键词同
/// 规则——fit-content border-box 期望 38px＝19×2）。content-box 维原样。
fn basis_h_in_own_dimension(content: f32, s: &ComputedStyle, frame: f32) -> f32 {
    if matches!(s.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox) {
        (content + frame).max(0.0)
    } else {
        content.max(0.0)
    }
}

/// k299（css-values-5 §calc-size × css-sizing-3 §5.3 automatic size）：width 轴
/// basis 与 box-sizing 同口径——contribution 测量为 border-box 口径（含自身
/// frame），content-box 元素换算 content 口径（−frame 钳 0）；border-box 保持。
/// box-sizing 页实证：inline-block auto basis content-box 7 / border-box 19
///（`calc-size(auto, size * 2)` expected 14/38）；height 轴同构
/// [`basis_h_in_own_dimension`] 已分口径（height 页 15P 对照锚）。插值页
/// contribution 锚无 frame（±0 恒等不扰）。
fn basis_w_in_own_dimension(border_box: f32, s: &ComputedStyle, frame: f32) -> f32 {
    if matches!(s.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox) {
        border_box.max(0.0)
    } else {
        (border_box - frame).max(0.0)
    }
}

/// k299（css-values-5 §calc-size）：承载槽 shrink 期重解析——postprocess
/// inline-block 收缩目标的 min/max 钳制源。pass 期解析已 set 进 taffy
/// min/max_size，但 taffy 对交叉轴拉伸无 min 收钳方向，auto 收缩发生在
/// shrink walk（float_positioning::shrink_inline_blocks_to_content），
/// 须重解。统一产出 **content 口径**（收缩目标域，border-box 元素 −frame
/// 换算）。需包含块宽/视口宽的 basis 形（stretch/%/fit-content/viewport
/// 单位）fail-closed None＝不钳（回落既有内容收缩，§8 indefinite 回落
/// 属性自动行为）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_slot_px_for_shrink(
    b: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    s: &ComputedStyle,
    raw: &str,
    font_px: f64,
) -> Option<f32> {
    let lb = raw.trim();
    let probe = zero_style_system::calc_size_parts(lb)
        .map(|(basis, _)| basis.trim().to_string())
        .unwrap_or_else(|| lb.to_string());
    let needs_ctx = probe == "stretch"
        || probe == "fit-content"
        || probe.contains('%')
        || probe.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| {
            matches!(
                t,
                "vw" | "vh" | "vmin" | "vmax" | "svw" | "svh" | "lvw" | "lvh" | "dvw" | "dvh" | "vi" | "vb"
            )
        });
    if needs_ctx {
        return None;
    }
    let px = resolve_basis_px(
        b, doc, styles, s, lb, 0.0, font_px, false, false, true, false, None, None, 0.0, 0.0,
    )?;
    let frame = b.padding_left + b.padding_right + b.border_left + b.border_right;
    if matches!(s.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox) {
        Some((px - frame).max(0.0))
    } else {
        Some(px.max(0.0))
    }
}

/// H2 刀：flex 主轴 wrap 容器 height 槽 calc-size 写入的单行冻结判定
/// （css-values-5 §8 `calc-size()` × css-flexbox-1 §9.9.1）。列向 wrap
/// flex 容器 = 主轴换行空间来自自身 definite 高，calc-size 派生的定尺须
/// 冻结单行（换行不定形语义）；行向容器换行空间来自父级可用宽，不冻结。
/// kill-switch：`ZW_CALC_SIZE_FLEX_WRAP_FREEZE=0` 关闭（回退 H 刀行为）。
fn flex_main_wrap_freeze(s: &ComputedStyle) -> bool {
    if std::env::var("ZW_CALC_SIZE_FLEX_WRAP_FREEZE").as_deref() == Ok("0") {
        return false;
    }
    use zero_css_parser::values::{DisplayValue, FlexDirectionValue, FlexWrapValue};
    matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex)
        && matches!(
            s.flex_direction,
            FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
        )
        && !matches!(s.flex_wrap, FlexWrapValue::Nowrap)
}

/// 父高度 definite 性（高度轴 % basis 语境）：父样式 height 可静态解析
/// 定长 = definite；auto/`%`/关键字/Calc 混合 = indefinite。根（无父样式）
/// 按 definite 处理（保守保增益，不额外 fail-close）。
fn parent_cb_definite_h(parent_style: Option<&ComputedStyle>, font_px: f64) -> bool {
    parent_style.is_none_or(|ps| declared_len_px(&ps.height, font_px).is_some())
}

/// sum 求值：`size` 叶代换 basis px（style-system 单源 ident 边界扫描）→
/// `parse_calc` → `CalcContext`（% = 父 content、em = 本元素字号）→ px。
/// 尺寸槽负值钳 0（§8 sum 可负、尺寸属性取 0）。
fn eval_sum_px(sum: &str, basis_px: f32, cb: f32, font_px: f64, vw: f64, vh: f64) -> Option<f32> {
    let patched = zero_style_system::calc_size_substitute_size(sum, basis_px as f64);
    let expr = zero_css_parser::values::parse_calc(&format!("calc({patched})"))?;
    let ctx = zero_css_parser::values::CalcContext {
        parent_length: Some(cb as f64),
        font_size: Some(font_px),
        viewport_width: Some(vw),
        viewport_height: Some(vh),
        ..Default::default()
    };
    let px = zero_css_parser::values::eval_calc_with_context(&expr, &ctx)?;
    (px.is_finite()).then_some((px.max(0.0)) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    // §8 basis 表六形＋sum 代换端到端算术钉（页面真值表：
    // calc-size-flex-basis-on-row.html，Ahem 30ch=600/20ch=400/容器 500px）
    #[test]
    fn s2b_sum_eval_px_forms() {
        // px basis：calc-size(83px, size * 3) → 249
        assert_eq!(eval_sum_px("size * 3", 83.0, 500.0, 16.0, 800.0, 600.0), Some(249.0));
        // stretch basis：size/2 - 10% → 500/2 - 50 = 200
        assert_eq!(
            eval_sum_px("size / 2 - 10%", 500.0, 500.0, 16.0, 800.0, 600.0),
            Some(200.0)
        );
        // fit-content basis：size/4 + 30px → 500/4 + 30 = 155
        assert_eq!(
            eval_sum_px("size / 4 + 30px", 500.0, 500.0, 16.0, 800.0, 600.0),
            Some(155.0)
        );
        // % 对容器：31% × 500 = 155
        assert_eq!(eval_sum_px("31%", 0.0, 500.0, 16.0, 800.0, 600.0), Some(155.0));
        // em 对字号：15em × 20px = 300
        assert_eq!(eval_sum_px("15em", 0.0, 500.0, 20.0, 800.0, 600.0), Some(300.0));
        // 负值钳 0
        assert_eq!(eval_sum_px("size - 1000px", 83.0, 500.0, 16.0, 800.0, 600.0), Some(0.0));
    }

    #[test]
    fn s2b_substitute_size_leaf_boundaries() {
        // ident 边界不误伤：font-size/min-size 不代换；--size 自定义属性形
        // 依写面口径不展开（ident 连段含 -- 前缀整体保留）。
        let patched = zero_style_system::calc_size_substitute_size("size * font-size", 83.0);
        assert_eq!(patched, "83px * font-size");
        let patched = zero_style_system::calc_size_substitute_size("min-size + size", 40.0);
        assert_eq!(patched, "min-size + 40px");
    }

    // H 刀：基值 box-sizing 语义维换算（box-sizing 页 19px 锚）。
    #[test]
    fn h_knife_basis_own_dimension() {
        let mut s = ComputedStyle::default();
        s.box_sizing = zero_css_parser::values::BoxSizingValue::ContentBox;
        // content-box：内容高原样。
        assert_eq!(basis_h_in_own_dimension(7.0, &s, 12.0), 7.0);
        s.box_sizing = zero_css_parser::values::BoxSizingValue::BorderBox;
        // border-box：内容高＋frame（19px 锚）。
        assert_eq!(basis_h_in_own_dimension(7.0, &s, 12.0), 19.0);
    }

    #[test]
    fn s2b_parts_split_nested() {
        let (basis, sum) =
            zero_style_system::calc_size_parts("calc-size(calc-size(min-content, 30px), size * 10)").unwrap();
        assert_eq!(basis, "calc-size(min-content, 30px)");
        assert_eq!(sum, "size * 10");
    }

    // H2 刀：列向 wrap flex 容器 height 槽冻结单行判定（calc-size-flex-008
    // 驱动形；row 向/nowrap/非 flex 容器不冻结——换行空间来源正交）。
    #[test]
    fn h2_flex_main_wrap_freeze_gate() {
        use zero_css_parser::values::{DisplayValue, FlexDirectionValue, FlexWrapValue};
        let mut s = ComputedStyle::default();
        s.display = DisplayValue::Flex;
        s.flex_direction = FlexDirectionValue::Column;
        s.flex_wrap = FlexWrapValue::Wrap;
        // 列向 wrap flex：冻结（驱动案 calc-size-flex-008 形）。
        assert!(flex_main_wrap_freeze(&s));
        s.flex_wrap = FlexWrapValue::WrapReverse;
        // wrap-reverse 同语义（换行空间同源）。
        assert!(flex_main_wrap_freeze(&s));
        s.flex_wrap = FlexWrapValue::Nowrap;
        // nowrap 本就单行，无需冻结。
        assert!(!flex_main_wrap_freeze(&s));
        s.flex_wrap = FlexWrapValue::Wrap;
        s.flex_direction = FlexDirectionValue::Row;
        // 行向：换行空间来自父级可用宽，冻结无意义。
        assert!(!flex_main_wrap_freeze(&s));
        s.flex_direction = FlexDirectionValue::Column;
        s.display = DisplayValue::Block;
        // 非 flex 容器：无 flex 行概念。
        assert!(!flex_main_wrap_freeze(&s));
    }

    // k230 端到端钉：flex-basis 槽四机制（内容基/bare 关键字/auto 链/纯文本
    // 内容高）＋旧行为锚。回退字体机制级（行高显式定值保确定性），Ahem 绝对
    // 值域由电池键级 recon 收账。
    fn k230_flex_target_size(container_css: &str, target_css: &str, body_inner: &str) -> (f32, f32) {
        let css = format!(
            "#container {{ display: flex; font-size: 20px; line-height: 20px; {} }}\n\
             #target {{ flex-grow: 0; flex-shrink: 0; {} }}",
            container_css, target_css
        );
        let html = format!(
            "<html><head><style>{css}</style></head><body>\
             <div id=\"container\"><div id=\"target\">{body_inner}</div></div></body></html>"
        );
        let doc = zero_dom::parse_html(&html);
        let sheet = zero_css_parser::Parser::parse_stylesheet(&css);
        let mut sys = zero_style_system::StyleSystem::new();
        sys.set_viewport(800.0, 600.0);
        let styles = sys.compute_styles(&doc, &[sheet]);
        let mut engine = LayoutEngine::new(800.0, 600.0);
        let result = engine.compute(&doc, &styles);
        let mut stack: Vec<&LayoutBox> = vec![&result.root];
        while let Some(b) = stack.pop() {
            if let Some(nid) = b.node_id
                && doc.get(nid).is_some_and(|n| {
                    matches!(
                        &n.kind,
                        zero_dom::NodeKind::Element(e)
                            if e.get_attribute("id").as_deref() == Some("target")
                    )
                })
            {
                return (b.width, b.height);
            }
            stack.extend(&b.children);
        }
        panic!("k230 pin: target 未命中");
    }

    #[test]
    fn k230_flex_basis_max_content_uses_content_not_declared_width() {
        // css-sizing-3 §5.1：basis 语境 intrinsic 关键词＝**内容基**——width:
        // 125px 声明在效时 max-content 基不读声明值（电池 got 150=125×1.2 根因
        // 钉）。子盒 20px 定宽 → 内容 max 20 → ×1.2 = 24。
        let (w, _) = k230_flex_target_size(
            "width: 500px;",
            "width: 125px; flex-basis: calc-size(max-content, size * 1.2);",
            "<div style=\"width: 20px; height: 7px;\"></div>",
        );
        assert!((w - 24.0).abs() < 0.5, "got {w}");
    }

    #[test]
    fn k230_flex_basis_bare_keyword_slot() {
        // css-flexbox-1 §7.1.1：裸 min-content basis 经写面捕获槽（converter
        // 关键字塌 length(0) 不再落 0）——内容 min 20。
        let (w, _) = k230_flex_target_size(
            "width: 500px;",
            "width: 125px; flex-basis: min-content;",
            "<div style=\"width: 20px; height: 7px;\"></div>",
        );
        assert!((w - 20.0).abs() < 0.5, "got {w}");
    }

    #[test]
    fn k230_flex_basis_auto_chain_reads_resolved_size_slot() {
        // css-flexbox-1 §9.9：auto basis＝已解析主轴尺寸属性——size 槽先行解析
        // 后 basis auto 链读其值（w=20×1.5=30 → fb=30+14=44；电池 row
        // calc-size(auto,×1.5)×calc-size(auto,+14px) 键同构）。
        let (w, _) = k230_flex_target_size(
            "width: 500px;",
            "width: calc-size(auto, size * 1.5); flex-basis: calc-size(auto, size + 14px);",
            "<div style=\"width: 20px; height: 7px;\"></div>",
        );
        assert!((w - 44.0).abs() < 0.5, "got {w}");
    }

    #[test]
    fn k230_flex_basis_content_text_only_content_height() {
        // css-sizing-3 §5.2：纯文本盒（R4355 首趟盒树无裸文本盒）intrinsic 内
        // 容高＝首趟行盒内容高（行高 20px 显式定值）——basis 0 化不再塌（电池
        // 列页 ×sum 全零根因钉）：20×1.6+23 = 55。
        let (_, h) = k230_flex_target_size(
            "flex-direction: column; height: 200px;",
            "height: 50px; flex-basis: calc-size(content, size * 1.6 + 23px);",
            "hello",
        );
        assert!((h - 55.0).abs() < 0.5, "got {h}");
    }

    #[test]
    fn k230_flex_basis_stretch_regression_anchor() {
        // 旧行为锚：stretch basis/2-10% 于 500px 容器 = 200（k230 前已绿，
        // 内容基臂不波及 stretch）。
        let (w, _) = k230_flex_target_size(
            "width: 500px;",
            "width: 125px; flex-basis: calc-size(stretch, size / 2 - 10%);",
            "<div style=\"width: 20px; height: 7px;\"></div>",
        );
        assert!((w - 200.0).abs() < 0.5, "got {w}");
    }
}
