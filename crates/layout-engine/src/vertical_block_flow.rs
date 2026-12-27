//! 垂直书写模式（vertical-rl / vertical-lr）的 native block-flow 布局算法。
//!
//! 本模块是 R1541（vertical empirical ground truth）+ R1544（设计文档）建立的
//! **vertical block-flow 模型**，经 2 个受控 chromium ground-truth 变体（V2/V3，
//! `docs/goal/rendering-compat/empirical/vertical-mode/`）验证。
//!
//! **状态：dormant（Phase 2 wiring 待定）**。当前生产路径对 vertical-rl/lr 容器的
//! block-level 子仍用 taffy 默认（horizontal-tb 垂直堆叠，R1542 实证 sizing-entangled，
//! postprocess 路三证 net-negative）。本模块编码 native block-flow 的**位置 + 容器
//! content-size 一致计算**，供 Phase 2 wiring（engine.rs block-layout 主循环的 vertical
//! 分支 + parent propagation）复用。类 R885/R1350 的 de-risking 基础设施。
//!
//! ## 模型（R1541 PIL measured）
//!
//! 对一个 `writing-mode: vertical-rl/lr` 容器的 block-level 子（DOM 序，已知各自 outer
//! width/height）：
//!
//! - **container content-width（inline-size）** = Σ child outer-width + (n−1)×gap。
//! - **container content-height（block-size）** = max child outer-height。
//! - **child 位置**（相对 container content-box top-left）：
//!   - vertical-rl：DOM 序子从右到左。child[i].x = content_width − Σ_{0..=i} width[i]
//!     − i×gap；child[i].y = 0（block-start = top）。
//!   - vertical-lr：DOM 序子从左到右。child[i].x = Σ_{0..i} width[i] + i×gap；y = 0。
//!
//! 关键：layout 期算 container content-size = Σ/max（非 taffy 的 max/Σ），父用此值 sizing，
//! 消除 postprocess 的 sizing 矛盾（R1043/R1047/R1542 net-negative 根因）。

#![allow(dead_code)]

use std::collections::{HashMap, HashSet};

use zero_css_parser::values::{DisplayValue, FloatValue, LengthValue, OverflowValue, PositionValue};
use zero_dom::NodeId;
use zero_style_system::ComputedStyle;
use zero_style_system::DirectionValue;
use zero_style_system::WritingModeValue;

use crate::types::LayoutBox;

/// 刀 VRL-STACK 电池 A/B 烙印（b0 剥 face 时随父版消失；零引用，`#[used]`
/// 保证 rodata 携带，勿 deref）——代码字面 ASCII（MOTION3 先例）。
#[used]
pub(crate) static VRL_STACK_FACE_MARKER: &str = "VRLSTACK vrl-pair-restack";

/// vertical block-flow 布局结果（container content-box 系）。
#[derive(Clone, Debug, PartialEq)]
pub struct VerticalBlockFlowLayout {
    /// 各子（DOM 序）相对 container content-box top-left 的 (x, y) 偏移。
    pub child_offsets: Vec<(f32, f32)>,
    /// container content-width（inline-size）= Σ child width + gaps。
    pub content_width: f32,
    /// container content-height（block-size）= max child height。
    pub content_height: f32,
}

/// 计算 vertical-rl/lr 容器的 native block-flow（R1541 ground truth 模型）。
///
/// - `children_outer_sizes`：各 block-level 子的 (outer-width, outer-height)，DOM 序。
/// - `writing_mode`：须为 VerticalRl 或 VerticalLr（HorizontalTb 调用方不应进入此函数）。
/// - `gap`：block-flow 方向（水平）的列间距。
pub fn compute_vertical_block_flow(
    children_outer_sizes: &[(f32, f32)],
    writing_mode: WritingModeValue,
    gap: f32,
) -> VerticalBlockFlowLayout {
    let n = children_outer_sizes.len();
    if n == 0 {
        return VerticalBlockFlowLayout {
            child_offsets: Vec::new(),
            content_width: 0.0,
            content_height: 0.0,
        };
    }
    let total_width: f32 = children_outer_sizes.iter().map(|(w, _)| *w).sum();
    let content_width = (total_width + (n as f32 - 1.0) * gap).max(0.0);
    let content_height = children_outer_sizes.iter().map(|(_, h)| *h).fold(0.0_f32, f32::max);

    let mut child_offsets = Vec::with_capacity(n);
    match writing_mode {
        WritingModeValue::VerticalRl => {
            // DOM 序从右到左：child[i].x = content_width − Σ_{0..=i} width − i×gap。
            //（R1785：sideways-rl 在 parse 时规范化为 VerticalRl，故同此分支。）
            let mut cum = 0.0_f32;
            for (i, (w, _)) in children_outer_sizes.iter().enumerate() {
                cum += w;
                let x = (content_width - cum - i as f32 * gap).max(0.0);
                child_offsets.push((x, 0.0));
            }
        }
        WritingModeValue::VerticalLr => {
            // DOM 序从左到右：child[i].x = Σ_{0..i} width + i×gap。
            let mut cum = 0.0_f32;
            for (i, (w, _)) in children_outer_sizes.iter().enumerate() {
                let x = cum + i as f32 * gap;
                child_offsets.push((x, 0.0));
                cum += w;
            }
        }
        // HorizontalTb 不应进入此函数；兜底按 vertical-lr（左到右）以避免 panic。
        WritingModeValue::HorizontalTb => {
            let mut cum = 0.0_f32;
            for (i, (w, _)) in children_outer_sizes.iter().enumerate() {
                let x = cum + i as f32 * gap;
                child_offsets.push((x, 0.0));
                cum += w;
            }
        }
    }

    VerticalBlockFlowLayout {
        child_offsets,
        content_width,
        content_height,
    }
}

/// R1544 Phase 2：vertical-rl/lr 容器的 native block-flow 后处理接线。
///
/// 对 `writing-mode:vertical-rl/lr` 容器的 block-level in-flow 子，taffy 仍按
/// horizontal-tb 垂直堆叠（R1541 V2/V3 实证：子对角排列——B2 既右移又下移，应同 y
/// 水平排列：rl 右到左 / lr 左到右）。本 pass 用 [`compute_vertical_block_flow`] 重算
/// 子位置，并把容器 block 方向的 content-size（物理 width = block-size = Σ 子宽）修正。
///
/// **安全性论证（区别 R1542 三证 net-negative 的 postprocess 路径）**：
/// - 仅重定位子 + 设容器**物理 width**（block-size）。物理 width 在 HorizontalTb 块父中
///   不传播（块子垂直堆叠，sibling 位置不依赖兄弟宽度），故无需 two-pass / mark_dirty。
/// - **不动物理 height**（inline-size）：definite 时已正确；auto 时若改需 ancestor 高度
///   传播（R1542 墙），故本 pass 不处理容器物理 height——auto-inline-size 容器的高度
///   残留（taffy 按 Σ 子高而非 max）留待后续 two-pass 演进。
/// - gate：vertical 容器 + **HorizontalTb 父** + ≥2 block-level in-flow 子（排除 abspos/
///   fixed/float/table-internal/flex/grid/multicol 子树）。
///
/// env `ZW_VERTICAL_BLOCK_FLOW`（**default-on**；`=0` 关闭 kill-switch）。R1545 全量
/// writing-modes reftest-oracle A/B 实测 **net +1**（91/784 vs 90/784，chr<1%）+ 14 大改善
///（block-flow/line-box-direction-vrl/vlr 簇 −62~−66pp）/ 0 大回归 + Σ z_vs_chr −422pp；
/// V2/V3 ground truth 像素级匹配 chromium。kill-switch 留作回退兜底。
pub fn apply_vertical_block_flow(
    root: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    icb_height: f32,
    icb_width: f32,
    root_parent_wm: &WritingModeValue,
) {
    if std::env::var("ZW_VERTICAL_BLOCK_FLOW").as_deref() == Ok("0") {
        return;
    }
    // R5498 根帧转置链收口：根父帧同源取 root_cb_wm（根 vertical 时根亦 viv 容器）；
    // 单子 viv 链（html→body→… 逐级单块子）的 block-size Σ 收口仅转置开启时放开
    //（kill-switch `ZW_ROOT_FRAME_TRANSPOSE=0` 逐字节还原旧 gate 行为）。冷路径单读。
    let single_child_viv = std::env::var("ZW_ROOT_FRAME_TRANSPOSE").as_deref() != Ok("0");
    // R4428：viv（vertical 父）放开臂——与 remeasure viv extent 臂同一实验 knob
    //（ZW_VIV_SIZING）。bottom-up 递归天然级联：子容器宽度先落定，父层 restack 用新值。
    // float 子树排除：viv 域 float 流定位（§9.5）依赖 taffy 原始几何，restack/尺寸改写
    // 打架（ortho-htb-alongside-vrl-floats-002/014、clearance-calculations-vrl-008 翻红实证）。
    // R4428 flip：default-on（A/B 净 +5 零新翻红）；`=0` kill-switch 回退。
    let viv = std::env::var("ZW_VIV_SIZING").as_deref() != Ok("0") && !viv_subtree_has_float(root);
    // R5464 vrl definite 容器列组 CB 右缘锚定开关（env 读一次，apply_inner 内不逐节点读）。
    let column_cb_anchor = std::env::var("ZW_VRL_COLUMN_CB_ANCHOR").as_deref() != Ok("0");
    // R4454 slr 链上底锚开关（env 读一次，walk 内不逐节点读——bench-gate 教训同律）。
    let slr_chain_anchor = std::env::var("ZW_SLR_CHAIN_ANCHOR").as_deref() != Ok("0");
    let mut float_width_rewritten: Vec<NodeId> = Vec::new();
    // R4464：restack/子锚合计位移基点——快照须取 **apply_inner 前**（taffy 原生
    // 位）。apply_inner 的 viv restack 先行重排根层子（c5 形 body display:contents
    // 提升双列：d1 taffy 0 → restack 100），若快照取 restack 后则 anchor 链读
    // dx=0、漏回退该 100（绿罩 abs 750 = 650 + 漏回退 100，dump-c135 实证）。
    let pre_restack_x: Vec<f32> = root.children.iter().map(|c| c.x).collect();
    apply_inner(
        root,
        styles,
        root_parent_wm,
        viv,
        &mut float_width_rewritten,
        column_cb_anchor,
        single_child_viv,
        true,
    );
    // R4464 re-domain：R4437 normalize_vertical_root_extent 的根盒填满臂移除。
    // chrome 两形探针（/tmp/zw-p4443/absprobe4437/ c4437/cbody.xhtml，2026-12-05）：
    // vrl 根 auto 块轴 extent = **shrink-to-fit 锚右**（contents 形与 normal body 形
    // 同值 HTML=720x0x60x493@780——inline 轴物理高才 fill ICB），填满 800 使
    // anchor_vrl_root_box delta 恒 0（R4455/R5455 链死）且根盒背景错位
    //（background-position-vrl-018/020/022 红条落 0..100 裸露，R5455 0.00% 收口
    // 回潮 25%→本刀前 14.50%）。根 shrink 交 taffy 原生 + anchor_vrl_root_box 锚右
    // ＋R5455 abs 回退（delta≠0 复活）。
    // R4464：子锚（R4429 vrl 右锚 / R4438 vlr 左锚）＋apply_inner viv restack 的
    // **合计**位移（本点 x − taffy 基点）对被移子子树内**视口-CB** abs/fixed 盒的
    // 等量回退（walk 在本 pass 末与 R5455 同点执行——float 重锚臂在后，其位移不
    // 入 dx、不回退，FIXME 同病域不变）。11.5 视口重解析按 12.7 前的静态父链原点
    // 落位（taffy 交换帧块流 LR 语义），位移把静态父移 delta 后 paint walk 沿静态
    // 链累加把 delta 再计入 abs 子终位 → 双计（background-position-vrl-018 绿条
    // abs 854 = 427 + 位移 427）。锚 fns 各自 gate 早退时 dx=0 自动跳过（含 htb 页
    // 零扰动）。
    anchor_vrl_root_children(root, styles);
    anchor_vlr_root_children(root, styles);
    let child_anchor_dx: Vec<f32> = root
        .children
        .iter()
        .zip(&pre_restack_x)
        .map(|(c, pre)| c.x - *pre)
        .collect();
    let vrl_anchor_dx = anchor_vrl_root_box(root, icb_width);
    anchor_slr_root_children(root, styles, icb_height);
    // R4454：slr 链上 auto 高容器块子底锚（R4444 根层臂的链上推广；extent 已终局
    // ——本 pass 在全量正交臂之后调用）。
    if slr_chain_anchor {
        anchor_slr_chain_children(root, styles, root_parent_wm);
    }
    // R5457：RL 容器孤立正交 float 块流起始（右缘）重锚。仅 RL 样式页进 walk
    //（R4460 fast-path 先例——泄漏 walk 全树，bench-gate block_layout_1000_elements
    // +36% 教训）。
    if styles
        .values()
        .any(|s| matches!(s.writing_mode, WritingModeValue::VerticalRl))
    {
        anchor_orthog_float_rl_start(root);
    }
    // R4459：vertical float（orthogonal，HorizontalTb 父）内在尺寸收缩 + 浮动缘重锚。
    fix_vertical_float_intrinsic(root, styles, &float_width_rewritten);
    // R5455：根盒右移量对视口-CB abspos 盒的等量回退（float 修正后再算，链原点终态）。
    if vrl_anchor_dx != 0.0 {
        refix_icb_abspos_x_after_vrl_anchor(root, styles, vrl_anchor_dx);
    }
    // R4464：restack＋子锚合计位移回退（与 R5455 同点：float 臂位移不纳入；
    // 两 walk 谓词同构——盒终位回退量 = 根锚 dx（全树）＋所属子树 dx，合计恰为
    // 静态链自 11.5 起的位移和）。
    for (c, dx) in root.children.iter_mut().zip(&child_anchor_dx) {
        if dx.abs() > 0.5 {
            rollback_icb_abspos_x_after_child_anchor(c, styles, *dx);
        }
    }
    // R4460：vertical inline-block 的块级子行内尺寸泄漏修正。
    // fast path：无 vertical 样式页整臂跳过（泄漏 walk 全树 + 每节点 2 次 style 查表；
    // R4217 float 在场预扫描先例——bench-gate 实测 block_layout_1000_elements +36% 根因）。
    if styles
        .values()
        .any(|s| !matches!(s.writing_mode, WritingModeValue::HorizontalTb))
    {
        fix_vertical_inline_block_child_leak(root, styles);
    }
}

/// R4460：vertical inline-block 的块级子**行内尺寸泄漏**修正。
///
/// 病理（slr-054 实证）：sideways-lr inline-block（definite 物理高 = author `height:8em`
/// = 160）的 display:block 子 span 物理高被 taffy 交换帧拉伸到 **420 = 容器物理宽**——
/// 交换帧 inline-block 路径的子 stretch 轴错位（正确值 = 容器 content_height 160，
/// CSS2 §10.6.2/§7.1 块级子行内尺寸填充包含块行内尺寸）。块容器（ul 等）子经 taffy
/// stretch 正确填充（vrl-021 li h=140 ✓），泄漏仅现于 inline-block 容器路径。
///
/// 泄漏签名（三重 gate 防误伤）：容器 vertical **inline-block**、style height definite、
/// 子 Auto 高、child.height ≈ **container.width** 且 > content_height →
/// child.height = content_height − 子纵向 frame。`ZW_VIV_SIZING` 同族 kill-switch。
fn fix_vertical_inline_block_child_leak(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    if std::env::var("ZW_VIV_SIZING").as_deref() == Ok("0") {
        return;
    }
    fn walk(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
        // 非 vertical 盒：先于 style 查表早退（wm 检查零查表开销）。
        if !b.writing_mode.is_vertical_block_flow() {
            for c in &mut b.children {
                walk(c, styles);
            }
            return;
        }
        let is_inline_block = b
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.display, DisplayValue::InlineBlock));
        let height_definite = b
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| !matches!(s.height, LengthValue::Auto));
        if is_inline_block
            && height_definite
            && b.writing_mode.is_vertical_block_flow()
            && b.width.is_finite()
            && b.content_height.is_finite()
            && b.content_height > 0.5
        {
            for c in &mut b.children {
                let child_height_auto = c
                    .node_id
                    .is_some_and(|id| styles.get(&id).is_some_and(|s| matches!(s.height, LengthValue::Auto)));
                let leaks = child_height_auto
                    && !c.is_absolute
                    && !c.is_fixed
                    && matches!(c.float, FloatValue::None)
                    && c.height.is_finite()
                    && (c.height - b.width).abs() < 0.5
                    && c.height > b.content_height + 0.5;
                if leaks {
                    // CSS2 §10.3.3 同构（转置）：行内尺寸填充 = 包含块行内 extent
                    // − 子纵向 margin；content = border-box − 纵向 frame。
                    let frame_v = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
                    let new_h = (b.content_height - c.margin_top - c.margin_bottom).max(0.0);
                    if (c.height - new_h).abs() > 0.5 {
                        c.height = new_h;
                        c.content_height = (new_h - frame_v).max(0.0);
                    }
                }
            }
        }
        for c in &mut b.children {
            walk(c, styles);
        }
    }
    walk(root, styles);
}

/// 刀⑪a（css-writing-modes-3 §5 definite inline sizes + CSS2 §10.5 块轴转置读法）：
/// vertical 容器内 **float 子**与**正交流子**（子 wm ≠ 容器 wm）的 % 物理高（即容器
/// 行内轴）解析。taffy 各 sizing/stretch 臂均排除 float 子树（R4428 打架实证），容器
/// style height auto 时行内基 indefinite → `height:75%` 塌 0
///（ortho-htb-alongside-vrl-floats 全族 float 不涂实证，006 破 5% 阈值）。
/// 本 pass 在 taffy 终局后、float 定位前，按容器**已用**行内尺寸（content_height）
/// 解析：definite 链（style height 非 Auto，ref 页 html height:100% +
/// body calc(100%−16px) 模式）float 75%×584=438、正交子 50%×584=292。
///
/// 刀⑪c **fill 链臂**（css-writing-modes-3 §8.4）：vrl body height Auto ≠ indefinite
/// ——vertical 块级盒的 height 是**行内轴**，Auto = fill 包含块行内 extent（ICB 600
/// → html 600 → body 584，taffy 交换帧 width 槽已 fill 实证）→ **used 值 definite**
/// → % 子按 fill 值解析（006 Chromium 契约 75%=438/25%=146/50%=292，ref 表格带
/// 25%×584=146 逐位同构）。fill 臂限 viv 链（父亦 vertical——帧转置 fill 才落在
/// height 槽；htb 父下正交竖排盒 auto 高 = content 尺寸非 fill，不作 % 基）且排除
/// §8.4 shrink-to-fit 容器（float/abspos/inline-block——自身 used 高 content 派生，
/// 子 % indefinite，rk503c6 float 容器判例）。刀⑪b 期「indefinite 链不入臂」门由
/// 本臂替代：旧门把 fill-definite 误判 indefinite（584 前提证伪案——ref PNG 本引擎
/// 渲、表格 % 高塌内容行；Chromium ref 带实为 146 band，见
/// docs/learnings/bugs/2026-12/2026-12-20-ref-png-contract-needs-engine-render-proof.md）。
/// 真 indefinite 域（§8.4 例外容器子树 + float 行内含量测缺位）维持 taffy 现值，
/// FIXME 行含量测案驱动。
///
/// **default-on**（刀⑪b 翻转）：定位链（[`heal_vertical_float_page_extent`] extent
/// 修复 + `layout_floats_in_vertical_container_mixed` 混树列模型）已落地；无 % 高
/// 样式页预扫描整臂跳过，非 fill 链 walk 门跳过，corpus family 态不变。
/// kill-switch `ZW_VERT_CHILD_PCT_HEIGHT=0`。
///
/// 限制：仅叶盒（子树已按 0 高布局，非叶需子树重测，FIXME 案驱动扩展）；
/// box-sizing:border-box 域 FIXME（无 corpus 驱动，现按 content-box 语义）。
/// 同 wm 流内非 float 子的 % 高不入臂（css-writing-modes 同 definite 读法，无语料
/// 压力不动）；float-less 页不入臂（调用点 page_has_float 门）。
pub(crate) fn resolve_vertical_child_pct_heights(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    if std::env::var("ZW_VERT_CHILD_PCT_HEIGHT").as_deref() == Ok("0") {
        return;
    }
    resolve_vertical_child_pct_heights_inner(root, styles);
}

/// env-free 核心（供单测直接调用，避免 set_var 在并行测试中的竞态——R4428 前例）。
pub(crate) fn resolve_vertical_child_pct_heights_inner(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    /// definite 链下行：容器行内 extent definite（style 显式或刀⑪c fill 链）时
    /// % 子按已用行内值解析（CSS2 §10.5 转置 + css-writing-modes-3 §8.4）。
    fn walk(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, definite: bool, chain_vertical: bool) {
        if definite && b.writing_mode.is_vertical_block_flow() && b.content_height.is_finite() && b.content_height > 0.5
        {
            let base = b.content_height;
            for c in &mut b.children {
                if c.is_absolute || c.is_fixed {
                    continue;
                }
                let is_float = !matches!(c.float, FloatValue::None);
                let is_orthogonal = !c.writing_mode.is_vertical_block_flow();
                if !(is_float || is_orthogonal) || !c.children.is_empty() {
                    continue;
                }
                let Some(id) = c.node_id else { continue };
                let Some(s) = styles.get(&id) else { continue };
                let LengthValue::Percentage(f) = s.height else {
                    continue;
                };
                let content = (f / 100.0 * base as f64) as f32;
                let frame_v = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
                let new_h = content + frame_v;
                if new_h.is_finite() && (c.height - new_h).abs() > 0.5 {
                    c.height = new_h;
                    c.content_height = content.max(0.0);
                }
            }
        }
        for c in &mut b.children {
            // 刀⑪c fill 链臂（css-writing-modes-3 §8.4）：viv 链内 vertical 块级盒
            // height Auto = 行内轴 fill → used 值 definite。§8.4 shrink-to-fit 例外
            //（float/abspos/inline-block）不入臂；htb 父下正交竖排盒（链断）不入臂
            //（其 height 槽 content 尺寸非 fill）。
            let style_definite = c
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| !matches!(s.height, LengthValue::Auto));
            let child_vertical = c.writing_mode.is_vertical_block_flow();
            let fill_definite = !style_definite
                && chain_vertical
                && child_vertical
                && matches!(c.float, FloatValue::None)
                && !c.is_absolute
                && !c.is_fixed
                && c.content_height.is_finite()
                && c.content_height > 0.5
                && c.node_id
                    .and_then(|id| styles.get(&id))
                    .is_some_and(|s| matches!(s.display, DisplayValue::Block));
            walk(c, styles, style_definite || fill_definite, child_vertical);
        }
    }
    // 根帧（R5498）：root vertical 时 ICB 帧转置，html height Auto = 行内 fill 600。
    let root_style = root.node_id.and_then(|id| styles.get(&id));
    let root_vertical = root.writing_mode.is_vertical_block_flow();
    let root_definite = root_style.is_some_and(|s| !matches!(s.height, LengthValue::Auto))
        || (root_vertical
            && root.content_height.is_finite()
            && root.content_height > 0.5
            && root_style.is_some_and(|s| matches!(s.display, DisplayValue::Block)));
    walk(root, styles, root_definite, root_vertical);
}

/// 刀⑪b（CSS2 §10.3.3 块轴转置）：float 页 vertical 链**块轴 extent 修复**。
/// taffy 交换帧 max-content 排除 float 子树（R4428）→ vrl 页根 extent = Σ 非 float
/// 子（ortho-htb-alongside-vrl-floats-006 实证 html 440 = p + frame；px 变体 400 =
/// 仅 float），body fill 垃圾 416——float 列模型与 paint 对位全部失真。本 pass 在
/// taffy 终局后、float 定位前重建链上块轴尺寸：
/// ① bottom-up max-content：vertical 容器 style width auto → Σ 子 margin-box 块轴
///    extent（float/正交子并入——§10.3.3 max-content 不做 float 避让精化）；
///    width 声明 definite（float 显式宽、img 替换尺寸等）直接用 taffy 现值。
/// ② top-down shrink-to-fit：width = min(max-content, 父 content − 自身 margin)
///   （§10.3.3 转置 = htb 块轴 auto 的 min(max-content, available) 同式；006 契约
///   html min(824, 800)=800、body min(824, 784)=784、p min(300, 752)=300，Chromium
///   oracle 006-ref 表格副本逐位反推）。
/// 限制：仅页含 float（调用点 page_has_float 门）+ vertical wm + width:auto 盒；
/// 写域收窄到**混合容器 + 祖先链**（`subtree_has_mixed`——直接子级 float 与流内
/// 非 float 并存的盒及其 html/body 祖先链；纯浮子树/无 float 盒不动，写域外扩把
/// text-line 零测量下推 rk503c6 float w 10→0、抢占列游标/根锚平移 float-contiguous
/// 006/008 判例）；整页门 `all_floats_resolved`（真 indefinite 页——刀⑪c fill 臂域外
///（§8.4 例外容器子树等）float 高未解，混树臂自回退，heal 单独移 junk 位破
/// 010 5.00% 贴阈判例）；float-less 页不入臂
///（available-size-022 等既有根收缩域不动，刀⑨b 定谳非必需）；
/// box-sizing:border-box 域 FIXME（无 corpus 驱动，现按 content-box 语义）。
/// kill-switch `ZW_VERT_EXTENT_HEAL=0`。
pub(crate) fn heal_vertical_float_page_extent(
    root: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    icb_width: f32,
) {
    if std::env::var("ZW_VERT_EXTENT_HEAL").as_deref() == Ok("0") {
        return;
    }
    heal_vertical_float_page_extent_inner(root, styles, icb_width);
}

/// env-free 核心（供单测直调，set_var 并行竞态前例同律——见
/// [`resolve_vertical_child_pct_heights_inner`]）。
pub(crate) fn heal_vertical_float_page_extent_inner(
    root: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    icb_width: f32,
) {
    /// bottom-up 块轴 max-content（**margin-box** extent，两臂一致——assign 侧按
    /// −margin 还原 border-box）：width auto 的 vertical 盒 = 自身 margin+frame +
    /// Σ 流内子 margin-box（float/正交并入）；definite 用 taffy 现值。
    fn max_content_block_extent(b: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> f32 {
        let definite = b
            .node_id
            .and_then(|id| styles.get(&id))
            .is_none_or(|s| !matches!(s.width, LengthValue::Auto));
        if definite {
            return b.margin_left + b.width + b.margin_right;
        }
        let mut sum =
            b.margin_left + b.margin_right + b.border_left + b.border_right + b.padding_left + b.padding_right;
        for c in &b.children {
            if c.is_absolute || c.is_fixed {
                continue;
            }
            sum += max_content_block_extent(c, styles);
        }
        sum
    }
    /// 病域门（盒级）：本盒**直接子级**流内 float 与非 float 并存（混合容器）
    /// ——混树列模型臂的消费域。
    fn direct_mixed(b: &LayoutBox) -> bool {
        let mut has_float = false;
        let mut has_inflow = false;
        for c in &b.children {
            if c.is_absolute || c.is_fixed {
                continue;
            }
            if !matches!(c.float, FloatValue::None) {
                has_float = true;
            } else {
                has_inflow = true;
            }
        }
        has_float && has_inflow
    }
    /// 子树含混合容器（含本盒）——写域（混合容器自身 + 祖先链 html/body）。
    /// float 子树内部文本不构成混树（float-contiguous 判例：body(p+div)→div(4
    /// float img) 纯浮子树，root 链误写会平移 R4455 根锚、整页错位 7.78%/6.99%）；
    /// 无 float 后代的盒 taffy 现值可信（rk503c6 判例）。
    fn subtree_has_mixed(b: &LayoutBox) -> bool {
        if direct_mixed(b) {
            return true;
        }
        b.children
            .iter()
            .any(|c| !c.is_absolute && !c.is_fixed && subtree_has_mixed(c))
    }
    /// 全局面：树内所有 float 盒高已解析（>0.5）。indefinite 链页（% 塌 0）混树
    /// 列模型臂自回退，heal 单独移 junk 位反而破 010（5.00% 贴阈判例）——整页跳过。
    fn all_floats_resolved(b: &LayoutBox) -> bool {
        for c in &b.children {
            if c.is_absolute || c.is_fixed {
                continue;
            }
            if !matches!(c.float, FloatValue::None) && c.height <= 0.5 {
                return false;
            }
            if !all_floats_resolved(c) {
                return false;
            }
        }
        true
    }
    if !subtree_has_mixed(root) || !all_floats_resolved(root) {
        return;
    }
    /// top-down shrink-to-fit：min(max-content, 父 content − 自身 margin)。
    fn assign(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, avail: f32) {
        if b.writing_mode.is_vertical_block_flow() && b.node_id.is_some() {
            let is_auto = b
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.width, LengthValue::Auto));
            if is_auto && subtree_has_mixed(b) {
                let want = max_content_block_extent(b, styles) - b.margin_left - b.margin_right;
                let new_w = want.min(avail).max(0.0);
                if new_w.is_finite() && (b.width - new_w).abs() > 0.5 {
                    let frame = b.border_left + b.border_right + b.padding_left + b.padding_right;
                    b.width = new_w;
                    b.content_width = (new_w - frame).max(0.0);
                }
            }
        }
        for c in &mut b.children {
            let child_avail = b.content_width - c.margin_left - c.margin_right;
            assign(c, styles, child_avail);
        }
    }
    assign(root, styles, icb_width);
}

/// R4455：vrl **根盒**右缘就位。
///
/// §7.1：vertical-rl 块流起于 block-start = **右缘**。根盒（html）auto 块轴尺寸
/// shrink-wrap 后 ZW 贴 x=0（视口左缘），chromium 贴右（vrl-021 ref 蓝盒 x≈372..792，
/// ZW x=8..428 实证——ul 列右到左排布已对，错在整盒位置）。根盒平移至 ICB 右缘。
/// `ZW_VIV_SIZING` 同族 kill-switch。
///
/// R4458 定谳修正：**只平移根盒自身，不平移子树**。LayoutBox.x 是相对父 content
/// 原点的坐标（paint walk / dump walk 均按 `abs = parent_abs + padding + border + b.x`
/// 累加），根盒右移后子的绝对位置随根自动右移；R4455 的全子树 translate_x 把根偏移
/// 重复计入每层子盒（vrl-002 div b.x 380→744、paint abs 752→1480 出视口，整页白屏），
/// R4455 的「+9 绿 / 8 案 28→15.75 收敛」实为**白屏页 diff 数值靠近**的假象（test 页
/// 内容全出视口 → diff = ref 内容像素占比），非几何正确。
///
/// 返回实际施加的右移量（未过锚定门 = 0.0），供 R5455
/// [`refix_icb_abspos_x_after_vrl_anchor`] 对视口-CB abspos 盒等量回退。
fn anchor_vrl_root_box(root: &mut LayoutBox, icb_width: f32) -> f32 {
    if std::env::var("ZW_VIV_SIZING").as_deref() == Ok("0") {
        return 0.0;
    }
    if root.writing_mode != WritingModeValue::VerticalRl {
        return 0.0;
    }
    let delta = icb_width - root.width;
    if delta <= 0.5 || root.x > 0.5 {
        return 0.0;
    }
    root.x += delta;
    delta
}

/// R5455：vrl 根锚定右移量对**视口-CB** abspos 盒的等量回退。
///
/// 病理（background-position-vrl-018/020/022 @12.50% 实证）：taffy 以**静态父**作
/// CB 解析 abs 子坐标（taffy 0.7 限制；% inset 已由 pass 11.5 预解析），水平模式靠
/// 「静态父链原点 = ICB 原点」恰巧落位正确；anchor_vrl_root_box 把根盒右移 delta
/// 后，paint walk 沿静态链累加把 delta 计入 abs 子终位 → **双计**（018 LAYOUT_DUMP：
/// 绿条 abs x=854 = 正确 427 + delta 427，整条出视口 → 12.50% = 100/800 全部差值）。
///
/// 修法：对静态链无 positioned 祖先的 abs/fixed 盒 `b.x -= anchor_dx`（fixed 的 CB
/// 恒为视口，同域）。**不触 positioned 祖先 CB 的 abs 盒**——其 CB 盒随 restack 同
/// 帧移动，回退会过度修正（FIXME：有驱动案再探，需按 CB 盒自身位移量回退）。
/// `ZW_VIV_SIZING` 同族 kill-switch：anchor 返回 0.0 时本 pass 不进（调用点同门）。
fn refix_icb_abspos_x_after_vrl_anchor(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, anchor_dx: f32) {
    fn walk(
        b: &mut LayoutBox,
        off_x: f32,
        positioned_ancestor: bool,
        styles: &HashMap<NodeId, ComputedStyle>,
        anchor_dx: f32,
    ) {
        let is_icb_cb = !positioned_ancestor && (b.is_absolute || b.is_fixed);
        if is_icb_cb {
            b.x -= anchor_dx;
        }
        let abs_x = off_x + b.x;
        let self_positioned = b.is_absolute
            || b.is_fixed
            || b.node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| !matches!(s.position, PositionValue::Static));
        let child_off_x = abs_x + b.padding_left + b.border_left;
        for c in &mut b.children {
            walk(
                c,
                child_off_x,
                positioned_ancestor || self_positioned,
                styles,
                anchor_dx,
            );
        }
    }
    walk(root, 0.0, false, styles, anchor_dx);
}

/// R4464：根层子**合计位移**（apply_inner viv restack ＋ R4429/R4438 子锚，自
/// taffy 基点量取）对被移子子树内**视口-CB** abs/fixed 盒的等量回退——R5455 根锚
/// 回退的链上推广。
///
/// 同病理：11.5 视口重解析（`adjust_absolute_pct_to_viewport`）按 12.7 前的静态
/// 父链原点落位（taffy 交换帧块流 LR 语义，vrl 首子贴 content 左缘），位移把静态
/// 父移 delta 后 paint walk 沿静态链累加把 delta 再计入 abs 子终位 → 双计
///（background-position-vrl-018 LAYOUT_DUMP：body taffy 位 x=8 → 锚定 435，绿条
/// abs x=854 = 435 + pre-anchor 存值 419；chrome 427。R5455 仅覆盖根锚——R4437
/// normalize 先填根使根锚 delta 恒 0；c5 形（body contents 提升双列）d1 的位移
/// 全在 apply_inner restack——快照若取 restack 后则 dx=0 漏回退，故基点在
/// apply_inner 前）。
///
/// 修法同 R5455：对静态链无 positioned 祖先的 abs/fixed 盒 `b.x -= dx`。**不触
/// positioned 祖先 CB 的 abs 盒**——其 CB 盒随锚定同帧移动，回退会过度修正。
/// 深层 viv restack（非根层容器内）/ float 重锚（R4459/R5457）位移的同病 FIXME：
/// 有驱动案再探（本臂只回退根层子合计位移）。
fn rollback_icb_abspos_x_after_child_anchor(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, dx: f32) {
    fn walk(
        b: &mut LayoutBox,
        off_x: f32,
        positioned_ancestor: bool,
        styles: &HashMap<NodeId, ComputedStyle>,
        dx: f32,
    ) {
        let is_icb_cb = !positioned_ancestor && (b.is_absolute || b.is_fixed);
        if is_icb_cb {
            b.x -= dx;
        }
        let abs_x = off_x + b.x;
        let self_positioned = b.is_absolute
            || b.is_fixed
            || b.node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| !matches!(s.position, PositionValue::Static));
        let child_off_x = abs_x + b.padding_left + b.border_left;
        for c in &mut b.children {
            walk(c, child_off_x, positioned_ancestor || self_positioned, styles, dx);
        }
    }
    walk(b, 0.0, false, styles, dx);
}

/// R4444：sideways-lr **根盒**子块底边（行内起点）锚定。
///
/// spec（css-writing-modes-3 §sideways-lr）：行内方向自下而上——根容器的块级子的
/// 行内起点 = **盒底边**（非 vlr 的顶边）。chromium 实证：slr-043 的子列渲染于
/// ICB 底部区（ref = `position:absolute; bottom:8px` 左下角版本，图案 y=412..592），
/// ZW 顶部锚定（y=8）= 整案错位（slr-043 31.50% 残差主源；R4443 字形取向层已清
/// 图案倒置）。
///
/// 锚定式：child.y = ICB 高 − child.margin_bottom − child.height（各子独立底对齐，
/// 底缘共享 ICB 底边）。仅根层（深层 sideways-lr 容器 auto 高 shrink-wrap，底/顶锚
/// 等价 no-op）；RL 根不适用（vrl 行内起点 = 顶边）。`ZW_VIV_SIZING` 同族 kill-switch。
fn anchor_slr_root_children(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, icb_height: f32) {
    if std::env::var("ZW_VIV_SIZING").as_deref() == Ok("0") {
        return;
    }
    let root_is_rtl = root
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.direction, DirectionValue::Rtl));
    // CSS Writing Modes 4：垂直块流下 inline-start 为底边当且仅当 (sideways-lr XOR rtl)。
    let inline_start_bottom =
        root.writing_mode.is_vertical_block_flow() && (root.writing_mode_sideways_lr ^ root_is_rtl);
    if !inline_start_bottom {
        return;
    }
    for c in &mut root.children {
        if c.is_absolute || c.is_fixed || !matches!(c.float, FloatValue::None) {
            continue;
        }
        let h = c.height;
        let mb = c.margin_bottom;
        let new_y = (icb_height - mb - h).max(0.0);
        if (c.y - new_y).abs() > 0.5 {
            c.y = new_y;
        }
    }
}

/// R4454：sideways-lr **链上** auto 高 slr 容器块子底边（行内起点）锚定——R4444
/// 根层臂的链上推广。
///
/// spec（css-writing-modes-3 sideways-lr）：行内方向自下而上，块级子的行内起点 =
/// 盒底边。chrome oracle（slr-066 形，/tmp/zw-p4443/oracle4453/slr66 2026-12-05）：
/// slr body（auto 高 fill）下 div definite 底对齐 content 底缘（chrome div
/// y=329=vp437−8−100）、p 同律（img 贴底）；ZW 顶锚 y=8 整案错位——R4453 fold
/// 收门后 R4444 底锚合作链断裂的暴露域（R4452 旧绿＝fold 塌 body 100＋R4444 贴
/// 底的像素巧合）。
///
/// 域：slr 容器（VerticalLr＋sideways_lr 标记）＋ style height auto ＋ ICB 链
///（祖先全 vertical——正交边界子树 extent 系 taffy junk 非行内真值，不碰）＋
/// 块级 in-flow 子。fill 真值校验：content_height ≥ Σ 子 margin-box 高（容差
/// 0.5）——legacy IFC 折列收缩容器 extent＝堆叠假象，底锚会重叠堆叠，跳过（其
/// 修复属 slr 拉伸通路另刀）。definite 高容器不入（VRL-STACK 臂 2 已锚，域不
/// 相交）。根盒不入（R4444 域）。锚定式：child.y = content_height −
/// child.margin_bottom − child.height（相对 content 顶，根层同式）。
///
/// kill-switch `ZW_SLR_CHAIN_ANCHOR=0`。
fn anchor_slr_chain_children(
    root: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    root_frame_wm: &WritingModeValue,
) {
    anchor_slr_chain_walk(root, styles, root_frame_wm.is_vertical_block_flow());
}

/// [`anchor_slr_chain_children`] 递归：child_chain = 祖先链全 vertical 且本盒帧
/// vertical（正交边界断裂点出域）。臂只落在非根层级的 slr 容器上（根层 R4444）。
fn anchor_slr_chain_walk(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, chain_vertical: bool) {
    let own_v = b
        .node_id
        .and_then(|id| styles.get(&id))
        .map(|s| s.writing_mode.is_vertical_block_flow())
        .unwrap_or_else(|| b.writing_mode.is_vertical_block_flow());
    let child_chain = chain_vertical && own_v;
    for child in &mut b.children {
        anchor_slr_chain_arm(child, styles, child_chain);
        anchor_slr_chain_walk(child, styles, child_chain);
    }
}

/// 单盒锚定臂（[`anchor_slr_chain_walk`] 逐子调用）。
fn anchor_slr_chain_arm(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, chain_vertical: bool) {
    let b_is_rtl = b
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.direction, DirectionValue::Rtl));
    let inline_start_bottom = b.writing_mode.is_vertical_block_flow() && (b.writing_mode_sideways_lr ^ b_is_rtl);
    if !chain_vertical || !inline_start_bottom || b.is_absolute || b.is_fixed || !matches!(b.float, FloatValue::None) {
        return;
    }
    let height_auto = b
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.height, LengthValue::Auto));
    if !height_auto {
        return; // definite 域归 VRL-STACK 臂 2
    }
    use zero_css_parser::values::DisplayValue;
    let block_children: Vec<usize> = b
        .children
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            !c.is_absolute
                && !c.is_fixed
                && matches!(c.float, FloatValue::None)
                // oracle 证据域仅覆盖 vertical 子——正交 htb 子行内定位另域不碰。
                && (c
                    .node_id
                    .and_then(|id| styles.get(&id))
                    .map(|s| s.writing_mode.is_vertical_block_flow())
                    .unwrap_or_else(|| c.writing_mode.is_vertical_block_flow()))
                && c.node_id
                    .and_then(|id| styles.get(&id))
                    .is_some_and(|s| {
                        matches!(s.display, DisplayValue::Block | DisplayValue::ListItem)
                    })
        })
        .map(|(i, _)| i)
        .collect();
    if block_children.is_empty() || b.content_height <= 0.0 {
        return;
    }
    // R4454b 逐子行内 extent 真值校验：slr 块级子水平并列（块轴＝水平，x 分离），
    // 不占行内 extent——早期 Σ 子 margin-box 堆叠校验是 vlr/vrl 直觉错置（p fill 形
    // Σ=684>584 挡锚实证）。逐子 h ≤ 行内 extent 才锚：fill 子（h==extent）公式自
    // 然落 y=0 无扰动，extent junk/塌缩形（子 h 超 extent）不锚。
    for &i in &block_children {
        let h = b.children[i].height + b.children[i].margin_top + b.children[i].margin_bottom;
        if h > b.content_height + 0.5 {
            continue;
        }
        let c = &mut b.children[i];
        let new_y = (b.content_height - c.margin_bottom - c.height).max(0.0);
        if (c.y - new_y).abs() > 0.5 {
            c.y = new_y;
        }
    }
}

/// R4429：vertical-rl **根盒**子块起始（右缘）锚定。
///
/// §7.1：vrl 块流自包含块右缘（block-start）起向左排列。taffy 交换帧输出
/// `物理 x = 逻辑 y`（左缘起排），html（根、父=视口 HorizontalTb、不交换）的子
/// body 收缩后贴**左**缘——chromium 贴右（vrl-002：body x=8 vs 306 实证）。
/// 本 pass 对 vrl 根盒的 block-level in-flow 子组做右缘重锚（组内相对序不变）。
/// vlr 根锚定左缘 = 现状，不适用。仅根层（深层容器 extent=Σ 已在 apply_inner
/// 收缩，锚定 no-op）。
fn anchor_vrl_root_children(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    if std::env::var("ZW_VIV_SIZING").as_deref() == Ok("0") {
        return;
    }
    if root.writing_mode != WritingModeValue::VerticalRl {
        return;
    }
    use zero_css_parser::values::DisplayValue;
    // t-fup-s24-flip-red：UA 默认 li 已翻 ListItem（converter 映射 taffy Block，与
    // 下方 R4447 判据同列），漏列则 vrl 根下 UA li 不过 block-level 判据、缺席右缘
    // 重锚组。
    let block_children: Vec<usize> = root
        .children
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            !c.is_absolute
                && !c.is_fixed
                && matches!(c.float, FloatValue::None)
                && c.node_id
                    .and_then(|id| styles.get(&id))
                    .is_some_and(|s| matches!(s.display, DisplayValue::Block | DisplayValue::ListItem))
        })
        .map(|(i, _)| i)
        .collect();
    if block_children.is_empty() {
        return;
    }
    // 组右缘起排：child.x = cursor − mr − w（cursor 自容器 content 右缘递减）。
    // R4437：相邻 block 子折叠对补偿（R4429 vrl 对 (prev.ml, next.mr) 根层同律，
    // CSS2 §8.3.1——求和口径超出折叠值部分回填 cursor；ZW_VRL_PAIR=0 回 raw Σ
    // 链，与 apply_inner/2¹⁵ 折叠族同 kill-switch）。chrome oracle
    // /tmp/zw-oracle4437/ contents-root-vrl（body display:contents 提升后根链
    // 多子）：d1.x = 780−5−30 = 745、d2.x 721（gap 4 = fold(ml3, mr4)）逐位。
    let pair_fold_on = std::env::var("ZW_VRL_PAIR").as_deref() != Ok("0");
    let mut cursor = root.content_width;
    let mut prev_ml = 0.0_f32;
    for (k, &i) in block_children.iter().enumerate() {
        let (w, ml, mr) = {
            let c = &root.children[i];
            (c.width, c.margin_left, c.margin_right)
        };
        if k > 0 && pair_fold_on {
            cursor += prev_ml + mr - crate::margin_collapse::collapse_two_margins(prev_ml, mr);
        }
        cursor -= mr;
        // R4464：去 .max(0.0) 钳——根 shrink 后子锚链位置相对 content 右缘可越出
        // content 左缘（溢出方向 = vrl 块流向左），钳制破坏「abs 定位 = 根锚 delta
        // S 无关」恒等式（R4437 形 d2 chrome 721：钳 726 / 无钳 721 逐位）。vlr 对称臂
        // 同律。
        root.children[i].x = cursor - w;
        cursor -= w + ml;
        prev_ml = ml;
    }
}

/// R4438：vertical-lr **根盒**子块起始（左缘）锚定。
///
/// §7.1：vlr 块流自包含块左缘（block-start）起向右排列。taffy 交换帧把首子
/// border-box 贴 content 左缘——首子起缘 ml 被吞（oracle d1.x 0 vs chrome 3，
/// d2 同步左移 3）。CSS2 §8.3.1：**根元素 margin 不与子折叠** → 首子起缘 ml
/// 留内部带（border-box x = ml，auto/definite 根同值——chrome definite 100
/// 四变体 d1.x 3 定谳）；相邻子物理相邻缘 max 折叠（R4435 同律）。chrome
/// oracle /tmp/zw-oracle4438/：vlr 根 × child-wm vlr/htb 同值 d1.x 3、
/// d2.x 39（= 3+30+fold(mr5, ml6)）；vrl definite 根右缘锚定（x 680 =
/// 780−100）由既有 [`anchor_vrl_root_box`] 覆盖，子链 content 局部 65/41 与
/// ZW 链算同值。R4438 期初版排除 sideways-lr 根；R4439 oracle
///（/tmp/zw-oracle4439/，headless ICB 恒 780×493——dump-dom 环境基线非 wm 特有）
/// 定谳 slr 根 x 链同律（d1.x 3/d2.x 39，y 453/463 = 既有 [`anchor_slr_root_children`]
/// 底锚 ICB 493−h 逐位同）→ 纳入。本 pass 对 vlr/slr 根盒的 block-level
/// in-flow 子做左缘链重锚。仅根层；`ZW_VIV_SIZING` 同族 kill-switch、折叠补偿随
/// ZW_VRL_PAIR（=0 回 raw Σ 签名 d2.x 44）。
fn anchor_vlr_root_children(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    if std::env::var("ZW_VIV_SIZING").as_deref() == Ok("0") {
        return;
    }
    if root.writing_mode != WritingModeValue::VerticalLr {
        return;
    }
    use zero_css_parser::values::DisplayValue;
    // block-level in-flow 判据同 [`anchor_vrl_root_children`]（t-fup-s24 li 列）。
    let block_children: Vec<usize> = root
        .children
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            !c.is_absolute
                && !c.is_fixed
                && matches!(c.float, FloatValue::None)
                && c.node_id
                    .and_then(|id| styles.get(&id))
                    .is_some_and(|s| matches!(s.display, DisplayValue::Block | DisplayValue::ListItem))
        })
        .map(|(i, _)| i)
        .collect();
    if block_children.is_empty() {
        return;
    }
    // 组左缘起排：cursor = 子 margin-box 左缘，child.x = cursor + ml（首子
    // margin-box = content 左缘 0）；相邻推进 = w + mr − fold(mr, ml) 补偿。
    let pair_fold_on = std::env::var("ZW_VRL_PAIR").as_deref() != Ok("0");
    let mut cursor = 0.0_f32;
    let mut prev_mr = 0.0_f32;
    for (k, &i) in block_children.iter().enumerate() {
        let (w, ml, mr) = {
            let c = &root.children[i];
            (c.width, c.margin_left, c.margin_right)
        };
        if k > 0 && pair_fold_on {
            cursor -= prev_mr + ml - crate::margin_collapse::collapse_two_margins(prev_mr, ml);
        }
        cursor += ml;
        // R4464：去 .max(0.0) 钳（vrl 对称臂同律——负 margin 链合法越 content 左缘，
        // 钳制破坏根锚 delta S 无关恒等式）。
        root.children[i].x = cursor;
        cursor += w + mr;
        prev_mr = mr;
    }
}

/// R5457：vertical-rl 容器内**孤立正交 float** 的块流起始（右缘）重锚。
///
/// CSS2.1 §9.5.1 float 定位 + css-writing-modes-3 #orthogonal-auto：正交 float 在
/// vertical-rl 父的块流起始位 = 容器内容盒右缘（float margin-box 右缘贴该缘，超列宽
/// 向左溢出）。chromium oracle（float-lft/rgt-orthog-htb-in-vrl-002/003 探针，
/// 800×600）：float:left [572.52..784] / float:right [554.72..784]——两方向右缘同为
/// .vp content 右缘，单列容器块流位与 float 方向无关（WPT 断言 as far to the right
/// as possible 同证）。taffy 交换帧按逻辑 y 自左起排（LR 语义）→ float:left 停留
/// 内容左缘（002 test 臂物理 x=784 右出视口实证）；float:right 因 taffy 右 float 臂
/// 已贴右缘，本臂对其恒等 no-op。in-flow 子由 R4429 [`anchor_vrl_root_children`] /
/// viv restack 右锚，float 子被 R4428 viv float 子树排除显式跳过——本臂补 float 缺口。
///
/// gate（窄门）：容器 wm=VerticalRl（LR 块流起始 = 左缘 = taffy 现状，FIXME 有驱动
/// 案再探）+ 非 float/abs/fixed/layout-container（R4475：此类容器子坐标非 content-box
/// 相对，公式口径不符）+ 恰一个流内 float 子且**无其他流内子**（ortho-htb-alongside
/// -vrl-floats 族多 float / float+流内混排容器不触，taffy 原始几何自洽域维持 R4428
/// 排除语义）+ float 子自身正交（htb；RL float 于 RL 父属 viv float 域）。
///
/// 窄门单列近似：多列容器块流位随行号向左推进，此处恒按首列右缘锚（FIXME 有驱动案
/// 再探）。祖先 extent 是否含 float 溢出（html/.vp 塌宽）= #33 slice-2 另一切片。
///
/// env `ZW_ORTHO_FLOAT_RL_ANCHOR=0` 关闭（kill-switch，default-on）。调用点
/// [`apply_vertical_block_flow`] step 12.7（anchor_slr_root_children 之后）。
pub fn anchor_orthog_float_rl_start(root: &mut LayoutBox) {
    if std::env::var("ZW_ORTHO_FLOAT_RL_ANCHOR").as_deref() == Ok("0") {
        return;
    }
    anchor_orthog_float_rl_start_walk(root);
}

fn anchor_orthog_float_rl_start_walk(b: &mut LayoutBox) {
    if let Some(i) = rl_single_orthog_float_target(b) {
        let (w, mr) = (b.children[i].width, b.children[i].margin_right);
        // 右缘锚定：float margin-box 右缘 = 容器 content 右缘；width 微差 <0.5px
        // 不动（浮点噪声阈值，同族 pass 惯例）；允许负 x = 左溢出（chromium 同形，
        // 祖先 extent 债独立切片）。
        if w.is_finite() && w > 0.5 && b.content_width.is_finite() {
            let anchored_x = b.content_width - mr - w;
            if (anchored_x - b.children[i].x).abs() > 0.5 {
                b.children[i].x = anchored_x;
            }
        }
    }
    for c in &mut b.children {
        anchor_orthog_float_rl_start_walk(c);
    }
}

/// R5457 gate 判定（纯查询，供单测钉门形）：返回应重锚的 float 子下标，门不匹配
/// 返回 None。
fn rl_single_orthog_float_target(b: &LayoutBox) -> Option<usize> {
    if b.writing_mode != WritingModeValue::VerticalRl
        || !matches!(b.float, FloatValue::None)
        || b.is_absolute
        || b.is_fixed
        || b.is_layout_container
    {
        return None;
    }
    let mut float_idx: Option<usize> = None;
    for (i, c) in b.children.iter().enumerate() {
        if c.is_absolute || c.is_fixed {
            continue;
        }
        if matches!(c.float, FloatValue::None) {
            // 有其他流内子：float+流内混排容器（float 定位域 taffy 几何自洽，R4428
            // 排除语义维持）。
            return None;
        }
        if float_idx.is_some() {
            // 第二个 float：多 float 容器（ortho-htb-alongside-vrl-floats 族）。
            return None;
        }
        float_idx = Some(i);
    }
    let i = float_idx?;
    // float 子自身正交（htb）——RL float 于 RL 父属 viv float 域（R4428）。
    if b.children[i].writing_mode.is_vertical_block_flow() {
        return None;
    }
    Some(i)
}

/// R1544 Phase 2 layout-time 两阶段 content-size 传播：第一趟 taffy 布局后，对 vertical
/// 容器（gate 同 [`apply_vertical_block_flow`]）用 [`compute_vertical_block_flow`] 算正确
/// content-size（width=Σ 子宽 / height=max 子高），把 **Auto** 维度的 taffy `style.size`
/// 改为 Length + mark_dirty，由 engine 重跑 taffy → 父级按正确 container size re-layout。
///
/// **与 postprocess（[`apply_vertical_block_flow`]）的区别 / 互补**：postprocess 仅改物理
/// width（HorizontalTb 块父中不传播），**不碰 height**（避 R1542 高度传播 net-negative 墙）。
/// 本 layout-time pass 把正确 size 喂回 taffy，让父级 re-layout 时按正确 container height
/// 定位后续 in-flow 兄弟 / sizing 自身——**解 R1545 forward 残余的 height 传播**（taffy 按
/// vertical-stack 算 container height=Σ 子高，应为 max）。子位置仍由 postprocess 在重提取
/// 后重定位（taffy 仍按 vertical-stack 排子，位置错误）。
///
/// **安全性**：仅覆盖 **Auto** 维度（`style.width/height == Auto`）。definite 维度
///（如 `height:8em`）已正确，覆盖会破坏（vrl-013 inline-block height:8em 实证）。HorizontalTb
/// 块父中 width 传播为 benign（同 postprocess）；height 经 taffy 重跑正确传播到父 content_height。
///
/// **A/B 实测（css-writing-modes reftest-oracle 784 案）**：width-only（height-set 关）+ 排除
/// float 容器 = **net +2（134→136 chr<1%）**，19 改善 / 1 小回归（vrl-011 +1.85pp，与改善案
/// vrl-012 结构同体，疑噪声）。大改善 = line-box-direction/block-flow-direction-vrl/vlr 簇
///（−13~−22pp，多案 flip 到 pass）+ percent-padding 簇（−6pp×4）。height-set（`ZW_VERTICAL_BLOCK_FLOW_HEIGHT=1`）
/// 对 float 容器（vlr-008 +12.86pp）与 auto-height inline-block（orthogonal +6~8pp）回归，故
/// **default-off**。
///
/// env `ZW_VERTICAL_BLOCK_FLOW_LAYOUT` **default-on**（`=0` kill-switch）；height-set 独立 env
/// `ZW_VERTICAL_BLOCK_FLOW_HEIGHT=1`（default-off，A/B 实测回归）。
pub fn apply_vertical_block_flow_sizing(
    taffy_tree: &mut taffy::TaffyTree<NodeId>,
    root: &LayoutBox,
    dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> bool {
    if std::env::var("ZW_VERTICAL_BLOCK_FLOW_LAYOUT").as_deref() == Ok("0") {
        return false;
    }
    let height_enabled = std::env::var("ZW_VERTICAL_BLOCK_FLOW_HEIGHT").as_deref() == Ok("1");
    // R4428：vertical-in-vertical 放开臂（default-off）。该域容器 sizing 转置
    //（物理 (w,h) = (Σ子宽, max子高) 被 taffy 交换帧反置）的 A/B 实验 knob。
    let viv_enabled = std::env::var("ZW_VIV_SIZING").as_deref() != Ok("0");
    apply_vertical_block_flow_sizing_inner(taffy_tree, root, dom_to_taffy, styles, height_enabled, viv_enabled)
}

/// env-free 核心（供单测直接调用，避免 set_var 在并行测试中的竞态）。
/// `height_enabled` 控制 height-set（实测对 float/auto-height inline-block 回归，故独立门控）。
fn apply_vertical_block_flow_sizing_inner(
    taffy_tree: &mut taffy::TaffyTree<NodeId>,
    root: &LayoutBox,
    dom_to_taffy: &HashMap<NodeId, taffy::NodeId>,
    styles: &HashMap<NodeId, ComputedStyle>,
    height_enabled: bool,
    viv_enabled: bool,
) -> bool {
    let mut changed = false;
    // 自顶向下遍历，跟踪 parent_wm（root 父 = HorizontalTb 视口）。
    let mut stack: Vec<(&LayoutBox, WritingModeValue)> = vec![(root, WritingModeValue::HorizontalTb)];
    while let Some((b, parent_wm)) = stack.pop() {
        let own_wm = b.writing_mode.clone();
        for child in &b.children {
            stack.push((child, own_wm.clone()));
        }
        // R4446：正交子 inline-size fill（css-writing-modes-3 §7.3 orthogonal 'auto'
        // sizing / CSS2.1 §10.2 行内轴类比）。orthogonal 流（容器 vertical + 父 htb）：
        // 容器自身未交换帧进 taffy（taffy width = 物理宽 = 块轴），而子经
        // apply_vertical_writing_mode 交换（taffy width = 物理高 = 行内轴）→ taffy 把子
        // auto 行内尺寸拉到容器 taffy content width（块轴）而非容器 definite 行内尺寸
        //（line-box-slr-060/vrl-019 li h=704 = 784−frame 实证，应 fill 140）。viv 域
        //（父亦 vertical，容器已交换）拉伸轴天然正确，不在本臂。fill 后子行内尺寸
        // definite → IFC 列断在正确行内尺寸上收口（R4445 收缩臂 auto-height fallback
        // 随之接手块轴宽）。仅 auto 行内尺寸子（definite/percent 另有语义）。
        if own_wm.is_vertical_block_flow()
            && matches!(parent_wm, WritingModeValue::HorizontalTb)
            && b.node_id.is_some_and(|id| {
                styles.get(&id).is_some_and(|s| {
                    // R4447：flex 容器放开——item 交叉轴 stretch（align-items:stretch 默认）
                    // 与块级 fill 同值同轴（flexbox-writing-mode-014/015 test 页 item 472 未
                    // 收缩 vs ref 122 实证）。grid 仍排除（item stretch 语义另一套，无 corpus
                    // 驱动）。R4493：**inline-block 容器放开**——R4446 时代排除系 vrl-012 系
                    // 双胞胎 +1.7~2.3pp 恶化（fill 暴露 list padding 轴向残差，挂账记档）；
                    // R4491 修 R4437 收缩臂三缺陷链后收缩语义自洽（Σ 子列宽 + frame 双向
                    // 回写），slr-054 病理实证：子 span 行内 extent 被 taffy 拉到容器块轴宽
                    // （avail 100 vs definite 行内尺寸 160，7 字文本裁成 100 → 末字形越盒
                    // 顶），fill 后子行内尺寸 = 容器 definite 行内尺寸 → 文本完整落位。
                    // definite CSS height 门维持（auto 高 shrink-to-fit 容器仍排除）。
                    !matches!(s.display, DisplayValue::Grid | DisplayValue::InlineGrid)
                        && !matches!(s.height, LengthValue::Auto)
                })
            })
            // float 子树排除：float/clear 几何自洽（clearance-calculations-vrl-008 fill
            // 翻红实证），同 viv_subtree_has_float 门形。
            && !viv_subtree_has_float(b)
        {
            let inline_size = b.content_height;
            if inline_size.is_finite() && inline_size > 0.5 {
                for c in &b.children {
                    let Some(cid) = c.node_id else { continue };
                    let Some(Some(cs)) = styles.get(&cid).map(Some) else {
                        continue;
                    };
                    // R4447：不限子自身 wm——正交 flex 容器的 htb item 同样吃 cross stretch
                    //（hl/hr span 472→122；子样式已在父 vertical 交换帧内，taffy 逻辑宽 =
                    // 物理高对两类子一致）。
                    // R6922：zone 成员（正交 flex 根 item 子树）免交换帧——taffy 逻辑宽 =
                    // 物理宽而非交换帧的物理高，本臂 fill 会把 cross 拉伸值写进物理宽槽
                    //（overflow-auto-006 div9/10 align-self:baseline want 32 got 62 实证：
                    // fill=容器 content_height 50 → item taffy 宽 50 → 52 → 容器 62）。
                    // zone 内 cross stretch 由 taffy 原生解析（无 align-self 时 item
                    // h=50 stretch 实证），baseline 项 content-sized 本就免 stretch，
                    // 整域跳过。
                    if !matches!(cs.display, DisplayValue::Block | DisplayValue::ListItem)
                        || !matches!(cs.height, LengthValue::Auto)
                        || c.is_absolute
                        || c.is_fixed
                        || !matches!(c.float, FloatValue::None)
                        || c.in_r6922_zone
                    {
                        continue;
                    }
                    let Some(&c_taffy) = dom_to_taffy.get(&cid) else {
                        continue;
                    };
                    let Ok(mut c_style) = taffy_tree.style(c_taffy).cloned() else {
                        continue;
                    };
                    if !c_style.size.width.is_auto() {
                        continue;
                    }
                    // 交换帧：taffy 逻辑宽 = 物理高（行内轴）；margin-box fill。
                    let fill = (inline_size - c.margin_top - c.margin_bottom).max(0.0);
                    if (c.height - fill).abs() <= 0.5 {
                        continue;
                    }
                    c_style.size.width = taffy::style::Dimension::length(fill);
                    if taffy_tree.set_style(c_taffy, c_style).is_ok() {
                        let _ = taffy_tree.mark_dirty(c_taffy);
                        changed = true;
                    }
                }
            }
        }
        let Some(block_indices) =
            vertical_block_child_indices_ex(b, styles, &parent_wm, viv_enabled, false, false, false)
        else {
            continue;
        };
        // 排除 float 容器：float 有自有 shrink-to-fit 宽度算法（§10.3.5），taffy 重跑强制宽度
        // 破坏 float 流定位（§9.5）——block-flow-direction-vlr-007/008 float 容器各
        // +1.97/+12.86pp 回归实证。postprocess（apply_vertical_block_flow）仍处理 float 容器
        // width（final 期，无重跑，R1545 net+1 不变）。
        if !matches!(b.float, FloatValue::None) {
            continue;
        }
        let outer_sizes: Vec<(f32, f32)> = block_indices
            .iter()
            .map(|&i| {
                let c = &b.children[i];
                (
                    c.width + c.margin_left + c.margin_right,
                    c.height + c.margin_top + c.margin_bottom,
                )
            })
            .collect();
        let layout = compute_vertical_block_flow(&outer_sizes, b.writing_mode.clone(), 0.0);
        let Some(id) = b.node_id else { continue };
        let Some(&taffy_id) = dom_to_taffy.get(&id) else {
            continue;
        };
        let Some(s) = styles.get(&id) else { continue };
        let Ok(mut style) = taffy_tree.style(taffy_id).cloned() else {
            continue;
        };
        // R4428 viv 臂：vertical 父下容器经 apply_vertical_writing_mode 交换帧进 taffy
        //（taffy logical w ↔ 物理 h、logical h ↔ 物理 w；style.size/border 同交换）。
        // 期望物理 (块轴 Σ子宽, 行内 max子高) 映射到交换帧 = size.width←物理高系、
        // size.height←物理宽系，frame 亦取物理另一轴。
        let viv = viv_enabled && parent_wm.is_vertical_block_flow();
        let (new_w, new_h, width_auto, height_auto) = if viv {
            let frame_w = b.border_top + b.border_bottom + b.padding_top + b.padding_bottom;
            let frame_h = b.border_left + b.border_right + b.padding_left + b.padding_right;
            (
                layout.content_height + frame_w,
                layout.content_width + frame_h,
                matches!(s.height, LengthValue::Auto),
                matches!(s.width, LengthValue::Auto),
            )
        } else {
            let frame_w = b.border_left + b.border_right + b.padding_left + b.padding_right;
            let frame_h = b.border_top + b.border_bottom + b.padding_top + b.padding_bottom;
            (
                layout.content_width + frame_w,
                layout.content_height + frame_h,
                matches!(s.width, LengthValue::Auto),
                matches!(s.height, LengthValue::Auto),
            )
        };
        // 仅覆盖 Auto 维度（definite 已正确）；仅在显著不同时 set（避 float 抖动）。
        let width_diff = width_auto && (new_w - if viv { b.height } else { b.width }).abs() > 0.5;
        // height-set 经 A/B 实测对 float 容器（vlr-008 +12.61pp）与 auto-height inline-block
        // 容器（orthogonal-vrl/vlr +6~8pp）回归——height 传播破坏 float 流（§9.5）/ inline-block
        // sizing。故 height-set 独立 env（default-off）；width-only 是安全基线（width 传播 benign，
        // 同 R1545 postprocess 但经 taffy 重跑解 vertical-in-vertical）。
        let height_diff = height_enabled && height_auto && (new_h - if viv { b.width } else { b.height }).abs() > 0.5;
        if width_diff {
            style.size.width = taffy::style::Dimension::length(new_w);
        }
        if height_diff {
            style.size.height = taffy::style::Dimension::length(new_h);
        }
        if width_diff || height_diff {
            let _ = taffy_tree.set_style(taffy_id, style);
            let _ = taffy_tree.mark_dirty(taffy_id);
            changed = true;
        }
    }
    changed
}

/// R1545 gate（共享）：判定一个容器是否可做 native vertical block-flow，返回其
/// block-level in-flow 子的 DOM 序索引（≥2）。`None` = gate 不通过。
///
/// 复用于 postprocess 子重定位（[`apply_inner`]）与 layout-time 两阶段 sizing
///（engine `apply_vertical_block_flow_sizing`），保证两条路径 gate 一致。
///
/// gate（每条均有 per-case A/B measured 回归实证）：
/// 1. 容器 `writing-mode` ∈ {VerticalRl, VerticalLr}；父 `writing-mode` == HorizontalTb
///    （HorizontalTb 块父中改容器物理 width 不传播——postprocess 安全性论证；
///    layout-time sizing 经 taffy 重跑解 height 传播）。
/// 2. 容器非 abspos/fixed（§10.3.7 shrink-to-fit 自有尺寸；vrl-009 +23.60pp 回归）。
/// 3. 容器非 table/table-internal（table step 8 自有算法；vlr-018/020 +5.83pp 回归）。
/// 4. ≥2 个 block-level in-flow 子（display:Block，排除 abspos/fixed/float/
///    table/flex/grid/multicol 子树）。
/// 5. 无 Percentage margin 子（§7.2 dimensional-mapping 独立缺口；vrl-004/006 +8pp 回归）。
///    R4465 后仅 postprocess 路径在 `ZW_VM_PCT_RESTACK=0`（或基臂 `ZW_VM_PCT_INLINE_BASE=0`，
///    闸放开前提＝基已修）时维持整容器跳过。
pub fn vertical_block_child_indices(
    b: &LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    parent_wm: &WritingModeValue,
) -> Option<Vec<usize>> {
    vertical_block_child_indices_ex(b, styles, parent_wm, false, false, false, false)
}

/// R4465：pct-margin 容器 restack 解除闸 kill-switch（`ZW_VM_PCT_RESTACK` default-on，
/// `=0` 回退整容器跳过）。OnceLock 纪律同 R5346（env::var 不入 per-node 热路径）。
fn vm_pct_restack_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_VM_PCT_RESTACK").as_deref() != Ok("0"))
}

/// R4428：`allow_vertical_parent` 臂（env `ZW_VIV_SIZING` default-on，`=0` kill-switch）——
/// vertical-in-vertical（vertical 父 + vertical 容器）放开。该域容器经
/// apply_vertical_writing_mode 轴交换进 taffy，消费方须按交换帧赋值
///（见 apply_vertical_block_flow_sizing_inner 的 viv 分支）；postprocess 路径
///（apply_inner）不放开——其 width 改写无 taffy 重跑传播，兄弟 x 会滞留旧值重叠。
///
/// R5498：`allow_single_child_viv`（仅 postprocess 路径传）——viv 容器（vertical 父 +
/// ZW_VIV_SIZING on + 无 float 子树）gate 放开到 **≥1** 块级子：单子链（html→body→…）
/// 的 taffy block extent 在叶被后处理重解（正交 stf R5462、inline fill 等）后滞留预解
/// junk，Σ 收口按终值子几何回写并 restack（bottom-up 级联自洽：子宽先落定，父层用
/// 新值；width_definite_keep/R5464 列锚既有守卫同臂生效）。仅 R5498 根帧转置开启时传
///（`ZW_ROOT_FRAME_TRANSPOSE=0` 逐字节还原 ≥2 gate）；layout-time sizing 路径不传
///（step 3.x Σ 仍预解值）。
pub fn vertical_block_child_indices_ex(
    b: &LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    parent_wm: &WritingModeValue,
    allow_vertical_parent: bool,
    allow_single_child_viv: bool,
    allow_single_child_orthog: bool,
    allow_pct_margin: bool,
) -> Option<Vec<usize>> {
    let is_vertical = b.writing_mode.is_vertical_block_flow();
    let viv = allow_vertical_parent && b.writing_mode.is_vertical_block_flow() && parent_wm.is_vertical_block_flow();
    if !is_vertical || (!matches!(parent_wm, WritingModeValue::HorizontalTb) && !viv) {
        return None;
    }
    if b.is_fixed {
        return None;
    }
    // R4439：vertical abs-pos 容器子流放臂——taffy 绝对定位路径不经 §7.1 轴交换语义，
    // 容器块级子沿物理 x 左起堆叠（LTR 非 RTL）、子物理高滞留容器泄漏宽、容器宽不收缩
    //（block-flow-direction-vrl-009：容器 784/子 h=784/ch=744/LTR 序 vs chromium 期望
    // 右起 RTL + 容器 ~340 实证）。gate 收窄：CSS width Auto（shrink-to-fit 语义，
    // apply_inner 宽改写才合法）+ ZW_ABSPOS_VFLOW 未关；fixed 维持排除（viewport 定位域）。
    if b.is_absolute {
        let width_auto = b
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.width, LengthValue::Auto));
        if std::env::var("ZW_ABSPOS_VFLOW").as_deref() == Ok("0") || !width_auto {
            return None;
        }
    }
    let container_is_table = b.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
        matches!(
            s.display,
            DisplayValue::Table
                | DisplayValue::InlineTable
                | DisplayValue::TableRow
                | DisplayValue::TableCell
                | DisplayValue::TableCaption
                | DisplayValue::TableColumn
                | DisplayValue::TableColumnGroup
                | DisplayValue::TableRowGroup
                | DisplayValue::TableHeaderGroup
                | DisplayValue::TableFooterGroup
        )
    });
    if container_is_table {
        // R1844：vertical-RL/sideways-RL table-cell BFC 允许 native RL block flow
        //（block-flow-direction-vrl-017 / -srl-057 等 RL table-cell 需 RL 子排列；旧 blanket
        // 排除致其子保 LR）。
        // R4441：**LR 排除解除**——R1844 时代 gate #3 measured vlr-018/020 +5.83pp 回归
        //（table step-8 与本 pass LR 冲突），R4436/R4439/R4440 落地后前提已变：全量 A/B
        // **净零翻转零回归**，vlr-018/slr-058 各 −15pp 亚阈改善（25.27%/26.43%，仍红 =
        // table-cell LR 域其余残差）。vertical table-cell（RL+LR）统一放行。
        let is_vertical_table_cell = b.writing_mode.is_vertical_block_flow()
            && b.node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.display, DisplayValue::TableCell));
        if !is_vertical_table_cell {
            return None;
        }
    }
    // R6922（css-flexbox-1 §2.1 独立格式化上下文 + §4.1 flex item 非块盒）：正交
    // flex 容器排除——子是 flex item（taffy 主/交叉轴算法 + 本刀 tree.rs R6922 物理
    // 帧方向翻译），块流 restack 会把 flex 行打包（align-content/stretch）覆盖成
    // 顺序堆叠（align-content-wmvert-001 勘形 got 8/18 顺序左排实证；RL 域恰与
    // flex-end+镜像巧合同形故此前未见）。abspos flex 容器维持既有臂（上方 R4439
    // 子流放通道 + R6915-R6918 abspos flex 静态位域），不在本排除。
    // R6922：物理帧域成员整体退出本 pass——域内 taffy 结果即物理终局（tree.rs 翻译臂
    // + extract 免 un-transpose），块流 restack/Σ 宽重算的 viv 前提「taffy 交换帧 junk
    // 须按内容重算」在域内不成立：restack 会把 flex 行打包覆盖成顺序堆叠，Σ 宽重算
    // 把 item auto cross 的 taffy stretch 值打回内容宽（探针实证 110→30）。
    if b.in_r6922_zone {
        return None;
    }
    // R6922：正交（htb 父）flex 容器排除——子是 flex item（taffy 主/交叉轴算法 +
    // tree.rs R6922 物理帧方向翻译），块流 restack 会把 flex 行打包（align-content/
    // stretch）覆盖成顺序堆叠（align-content-wmvert-001 勘形 got 8/18 顺序左排实证；
    // RL 域恰与 flex-end+镜像巧合同形故此前未见）。收窄到正交域：viv（竖父）flex
    // 容器走既有交换帧通道（R6917 系已绿），行为维持 HEAD。abspos flex 容器维持
    // 既有臂（上方 R4439 子流放通道 + R6915-R6918 abspos flex 静态位域），不在本排除。
    if !b.is_absolute
        && matches!(parent_wm, WritingModeValue::HorizontalTb)
        && b.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
            matches!(
                s.display,
                DisplayValue::Flex
                        | DisplayValue::InlineFlex
                        // rk503c4b（css-grid-1 §3.2/§8）：grid 容器同律——item 由 taffy
                        // grid 区域放置（taffy 轨道偏移经竖排适配帧映射，abspos 臂
                        // columns[2l] 直读同源），块流 restack 会把区放置覆盖成块轴
                        // 顺序堆叠（sizing-001 竖排常规臂 x=0/10/20/30 逐 item 递进
                        // 实证；R6922 flex 行打包同签名）。abspos grid 容器维持既有臂。
                        | DisplayValue::Grid
                        | DisplayValue::InlineGrid
            )
        })
    {
        return None;
    }
    // t-fup-s24-flip-red：block-level 子判据补 ListItem——UA 默认 li 已翻 ListItem
    // （converter 映射 taffy Block），漏列则 vertical 容器下 ≥2 个 UA li 全部缺席
    // 本 pass 的块轴堆叠 → 同位塌叠。
    let block_indices: Vec<usize> = b
        .children
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            if c.is_absolute || c.is_fixed || !matches!(c.float, FloatValue::None) {
                return false;
            }
            c.node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.display, DisplayValue::Block | DisplayValue::ListItem))
        })
        .map(|(i, _)| i)
        .collect();
    let any_pct_margin = block_indices.iter().any(|&i| {
        b.children[i].node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
            matches!(s.margin_left, LengthValue::Percentage(_))
                || matches!(s.margin_right, LengthValue::Percentage(_))
                || matches!(s.margin_top, LengthValue::Percentage(_))
                || matches!(s.margin_bottom, LengthValue::Percentage(_))
        })
    });
    // R4465：原「pct-margin 子 → 跳过整容器」保护闸解除（postprocess 臂）——前提
    // 是 taffy 侧百分比基已按 §7.2 修（ZW_VM_PCT_INLINE_BASE，converter 置位）：
    // 旧基（ICB 宽 800 对 160 CB）下 restack 放大会放大错值（+8pp 回归旧账），
    // 新基下 margin 值与 chrome 同源，restack 列序修复可达（percent-margin/padding
    // -vrl-004/006/002/006 D 族）。sizing 路径（:90x/:99x 调用点）仍不放开。
    // kill-switch `ZW_VM_PCT_RESTACK=0` 回退整容器跳过。
    if any_pct_margin && !allow_pct_margin {
        return None;
    }
    // R5498 单子 viv 链放开：恰好 1 个块级子（0 子 = 纯 inline 内容容器，宽度归
    // IFC 行内机制，Σ 收口会清零——r5498 V1 html w 34→16 实证后收窄）。
    let single_child_viv_ok = allow_single_child_viv && viv && block_indices.len() == 1;
    // R4440：正交（htb 父）vlr/vrl 容器单子域放开——taffy 交换帧消费对交叉轴
    // margin 偏移丢失（vlr-017 wrapper 层 overflow.x=0 vs chrome 100、
    // /tmp/zw-oracle4440b/vrl-single vrl 同律 x=100 定谳）；restack offset[0]=0
    // → x = offset + ml 回正确内部带。仅 postprocess（apply_inner）放开——sizing
    // 路径（taffy 重跑域）不放开，否则与 R5467 viv 叶塌缩域打架（r5467 三钉
    // 翻红实证）。float 子树排除同 R4428（float 流定位依赖 taffy 原始几何，
    // restack/尺寸改写打架）。kill-switch `ZW_ORTHOG_SINGLE`（default-on，=0 回
    // indices 不放开病理：正交单子 overflow.x 滞 taffy junk 0）。
    let single_child_orthog_ok = allow_single_child_orthog
        && std::env::var("ZW_ORTHOG_SINGLE").as_deref() != Ok("0")
        && matches!(parent_wm, WritingModeValue::HorizontalTb)
        && b.writing_mode.is_vertical_block_flow()
        && !viv_subtree_has_float(b)
        && block_indices.len() == 1;
    if block_indices.len() < 2 && !single_child_viv_ok && !single_child_orthog_ok {
        return None;
    }
    Some(block_indices)
}

/// R4428：viv restack 后补回的 block-level relative 物理 Px inset
///（镜像 engine/postprocess `resolve_relative_inset` 的 R716 约定；仅 Px，
/// Em/% 域归 R711 pass 另行处理）。
fn viv_relative_px_inset(box_node: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> (f32, f32) {
    use zero_css_parser::values::LengthValue;
    let Some(style) = box_node.node_id.and_then(|id| styles.get(&id)) else {
        return (0.0, 0.0);
    };
    let dx = match &style.left {
        LengthValue::Px(v) => *v as f32,
        _ => match &style.right {
            LengthValue::Px(v) => -(*v as f32),
            _ => 0.0,
        },
    };
    let dy = match &style.top {
        LengthValue::Px(v) => *v as f32,
        _ => match &style.bottom {
            LengthValue::Px(v) => -(*v as f32),
            _ => 0.0,
        },
    };
    (dx, dy)
}

/// R4428：viv 放开臂的 float 子树排除谓词（§9.5 float 流依赖 taffy 原始几何）。
fn viv_subtree_has_float(b: &LayoutBox) -> bool {
    if b.float != FloatValue::None {
        return true;
    }
    b.children.iter().any(viv_subtree_has_float)
}

/// R5469 kill-switch（default-on）：塌穿资格子（空盒）restack 对内合并。
/// =0 回退旧相邻对 Σ 模型（空盒 margin 渲染两次）。
fn vm_empty_collapse_enabled() -> bool {
    std::env::var("ZW_VM_EMPTY_COLLAPSE").as_deref() != Ok("0")
}

/// R5469：竖排块轴塌穿资格子判定（CSS 2.1 §8.3.1 第4条转置形——空盒自身
/// block-start/end margin 自邻接、collapse-through）。chrome oracle
/// /tmp/zw-p4443/e5469/ 八问（2026-12-06）定谳：纯空盒塌穿渲染一次（p1-p5/
/// p7/p8），建立 BFC 的盒不塌穿（p6 overflow:hidden 空盒 margin 对照满额
/// Σ 渲染两次、d x=32 与旧 Σ 模型同值）。资格条件：无子盒且行内轴零内容
///（无行盒）、块轴缘 frame 零（border+padding）、显式 width 非 auto 排除
///（§8.3.1 自邻接须零块轴 extent）、非 BFC 盒。abs/fixed/float 已被
/// [`vertical_block_child_indices_ex`] 排除。
fn vm_block_collapse_through_child(c: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    // 行盒记录（inline_layout）＝「有行盒」的规范信号——R5467 viv 叶文本塌 0 域
    // 的盒 extent 为 0 但行盒在（chrome 同值 20×0 却非塌穿资格，m2 探针域），
    // 仅看 content_height 会误判（r5467_orthog_viv_leaf_extent 翻红实证）。该域
    // 文本叶不留 inline_layout 记录，再以块轴终值判据收口：文本叶保行列宽
    //（font 16×lh 1.25 = 20），纯空盒块轴终值 0（r5468 钉算术 232=32+200 实证
    // 无 junk 泄漏；junk 若现＝资格误失即回旧行为，安全向）。
    if !c.children.is_empty() || c.content_height > 0.5 || c.inline_layout.is_some() || c.width > 0.5 {
        return false;
    }
    if c.border_left + c.border_right + c.padding_left + c.padding_right > 0.5 {
        return false;
    }
    if crate::margin_collapse::establishes_bfc(c) {
        return false;
    }
    use zero_css_parser::values::LengthValue;
    c.node_id
        .and_then(|id| styles.get(&id))
        .is_none_or(|s| matches!(s.width, LengthValue::Auto))
}

/// R5470：透明盒谓词——实盒但块轴 extent 0、块轴缘 frame 零、非 BFC：其自身
/// margin 链已随内层塌穿合并（chrome r6/r10 定谳：o 尾透明子 c（内层 viv 单
/// 空子已折 ml）的 trailing margin 与容器 end 边 adjoining，不按 extent 分段）。
/// 谓词只看盒终态（children 不限——内层塌穿后 extent 0 即透明），BFC 与 frame
/// 阻断同 [`vm_block_collapse_through_child`]。
fn vm_self_collapse_through(c: &LayoutBox) -> bool {
    // R5467 信号防呆（叶形）：行盒在（viv 叶 20×0 chrome 非塌穿）或行内轴有
    // 内容时 extent 0 只是叶终态（r5467_orthog_viv_leaf_extent 翻红实证）。
    // content_height 只对叶盒是塌穿信号——容器（有子盒）的 content_height 是
    // 被拉伸的行内轴 filler（chrome r 系透明容器 ch=784 实证），不阻塌穿。
    if c.inline_layout.is_some() {
        return false;
    }
    if c.children.is_empty() && c.content_height > 0.5 {
        return false;
    }
    if c.width > 0.5 {
        return false;
    }
    if c.border_left + c.border_right + c.padding_left + c.padding_right > 0.5 {
        return false;
    }
    !crate::margin_collapse::establishes_bfc(c)
}

/// R5469：塌穿资格子对内合并 restack 链走（CSS 2.1 §8.3.1 collapse-through；
/// chrome oracle /tmp/zw-p4443/e5469/ 八问 2026-12-06 定谳）。
///
/// 模型（vlr；vrl 镜像同构，leading/trailing margin 互换）：边界 bedge＝上一
/// 实盒 border-box 终缘，pending＝未解析 adjoining margin 集（前实盒 trailing
/// margin 与资格子整对列表式累积，N 路一次合并非逐盒解析）。
/// - 资格子：bb = bedge + resolve(pending ∪ {ml})——ml-offset 制（p1 e x=16、
///   p2 e x=5 非远端贴靠定谳）；边界不推进；ml+mr 入 pending（p3 双空盒 e2
///   x=30＝resolve([30,5,8]) 定谳）。
/// - 实盒：v = resolve(pending ∪ {ml})；bb = bedge + v；bedge 推进 bb+w；
///   pending 重置 [mr]。
/// - extent = bedge + resolve(pending)；迄缘迁出（width_auto gate）时改
///   fold = resolve(pending ∪ {own}) 写容器 end margin、extent 不含（p8：
///   fold = max(own 8, 前实子 mr 30, e.ml 16, e.mr 40) = 40，资格末子 extent
///   消费但 bb 仍渲染 238）。
/// - 起缘迁出资格子（p7）：bb 贴 content 缘、整对并入容器起缘 margin（臂内
///   已写 fold，走层只跳过该子）。
///
/// 负值链 N 路语义（p4：min(−10,−6,0) = −10、pairwise 会得 −16）由
/// [`crate::margin_collapse::collapse_margin_chain`] 承担。kill-switch
/// `ZW_VM_EMPTY_COLLAPSE=0`（elig 全 false 回旧相邻对路径）。
#[allow(clippy::too_many_arguments)]
fn restack_collapse_through_chain(
    b: &mut LayoutBox,
    block_indices: &[usize],
    elig: &[bool],
    mut offsets: Option<&mut [(f32, f32)]>,
    vrl: bool,
    through_first: bool,
    through_first_empty: bool,
    through_last: bool,
    through_last_empty: bool,
    transparent_tail: bool,
    own_ml: f32,
    own_mr: f32,
    origin: f32,
) -> f32 {
    // 单资格子双缘 adjoining 角已由臂 gate 挡住（起缘消费时迄缘不消费），
    // 走层无需区分实/资格末子——参数保留供签名语义完整。
    let _ = through_last_empty;
    let n = block_indices.len();
    // R5470 全空角（r1/r5/r9）：容器全部子为资格子——整盒透明塌穿，fold 集 =
    // own 起缘 margin ∪ 全部空子整对（r9 c x=40=max(2,5,6,40,1) 铁证），全部
    // 空子 bb 贴 content 缘（r1 e1/e2 x=30=c x），extent 0（c w=0）。
    let all_empty = n > 0 && through_first_empty && elig.iter().all(|&e| e);
    if all_empty {
        let mut chain = vec![if vrl { own_mr } else { own_ml }];
        for &i in block_indices {
            let c = &b.children[i];
            if vrl {
                chain.push(c.margin_right);
                chain.push(c.margin_left);
            } else {
                chain.push(c.margin_left);
                chain.push(c.margin_right);
            }
        }
        let fold = crate::margin_collapse::collapse_margin_chain(&chain);
        if vrl {
            b.margin_right = fold;
        } else {
            b.margin_left = fold;
        }
    }
    // vlr：bedge = 上一实盒 border-box 终缘（内容坐标系）；vrl：bedge = 自
    // origin（content 右缘）向左的递减距（extent/边界量 origin 无关，offsets
    // 臂才用 origin 换算 bb_right）。
    let mut bedge = 0.0_f32;
    let mut pending: Vec<f32> = Vec::new();
    // R5470 透明末子迄缘链（r6/r10）：pending_before ∪ {透明子整对}——fold 与
    // extent max 判据用（extent = max(bedge, fold)，r6 o w=100=max(30,100)）。
    let mut trans_chain: Option<Vec<f32>> = None;
    for (k, &i) in block_indices.iter().enumerate() {
        let c_ml = b.children[i].margin_left;
        let c_mr = b.children[i].margin_right;
        let c_w = b.children[i].width;
        let start_consumed = k == 0 && through_first;
        let start_consumed_empty = start_consumed && through_first_empty;
        if all_empty || (elig[k] && start_consumed_empty) {
            // 起缘消费资格子（p7）：bb 贴 content 缘、整对已并入容器起缘
            // margin（臂内写 fold；R5470 全空角由走层重写全链 fold）、pending
            // 保持——不得入实盒臂重置 pending。
            if let Some(off) = offsets.as_deref_mut() {
                off[k].0 = if vrl { origin - c_ml } else { bedge - c_ml };
            }
            // bedge 不推进（c_w 0）；ml/mr 已被起缘 fold 消费，不入 pending。
        } else if elig[k] {
            // 资格子：bb = bedge + resolve(pending ∪ {leading ml/vrl mr})；不推进。
            let lead = if vrl { c_mr } else { c_ml };
            let v = crate::margin_collapse::collapse_margin_chain(&{
                let mut v = pending.clone();
                v.push(lead);
                v
            });
            if let Some(off) = offsets.as_deref_mut() {
                off[k].0 = if vrl {
                    origin - (bedge + v) - c_ml
                } else {
                    bedge + v - c_ml
                };
            }
            // trailing 不推进边界、整对列表式入 pending（N 路语义保序无损）。
            if vrl {
                pending.push(c_mr);
                pending.push(c_ml);
            } else {
                pending.push(c_ml);
                pending.push(c_mr);
            }
        } else if start_consumed {
            // 起缘迁出实盒（R4430/R4434）：leading margin 已并入容器起缘
            // margin，bb 贴 content 缘（bb=0 / bb_right=origin）。
            if let Some(off) = offsets.as_deref_mut() {
                off[k].0 = if vrl { origin - c_w - c_ml } else { bedge - c_ml };
            }
            bedge += c_w;
            pending = vec![if vrl { c_ml } else { c_mr }];
        } else if vm_self_collapse_through(&b.children[i]) {
            // R5470 透明实盒（r10/r12 chrome 定谳）：bb/bedge 同实盒公式，但
            // trailing margin 不入后续链（r12 d 位 6＝c.mr 2 不推 d）——透明盒
            // 自身 margin 链 adjoining 不按 extent 分段，整对留给迄缘 fold
            //（末透明子）/弃置（中位，r12 o extent 206 不含 c.mr）。
            let lead = if vrl { c_mr } else { c_ml };
            let trail = if vrl { c_ml } else { c_mr };
            let v = crate::margin_collapse::collapse_margin_chain(&{
                let mut v = pending.clone();
                v.push(lead);
                v
            });
            if let Some(off) = offsets.as_deref_mut() {
                off[k].0 = if vrl {
                    origin - (bedge + v) - c_w - c_ml
                } else {
                    bedge + v - c_ml
                };
            }
            bedge += v + c_w;
            if k == n - 1 {
                let mut chain = std::mem::take(&mut pending);
                chain.push(lead);
                chain.push(trail);
                trans_chain = Some(chain);
            } else {
                pending = Vec::new();
            }
        } else {
            let lead = if vrl { c_mr } else { c_ml };
            let v = crate::margin_collapse::collapse_margin_chain(&{
                let mut v = pending.clone();
                v.push(lead);
                v
            });
            if let Some(off) = offsets.as_deref_mut() {
                off[k].0 = if vrl {
                    origin - (bedge + v) - c_w - c_ml
                } else {
                    bedge + v - c_ml
                };
            }
            bedge += v + c_w;
            pending = vec![if vrl { c_ml } else { c_mr }];
        }
    }
    if all_empty {
        return 0.0;
    }
    let mut extent_tail = crate::margin_collapse::collapse_margin_chain(&pending);
    if through_last && n > 0 {
        // 迄缘迁出：pending（含资格末子整对或实末子 trailing）并入容器 end
        // margin，extent 不含。R5469：资格末子 fold 集 = pending ∪ {own}
        //（p8 定谳）；实末子 = pending ∪ {own}（与臂内 collapse_two 同值，
        // fork 内统一由走层写）。R4430 单资格子双缘 adjoining 角（起缘已消费
        // 时 pending 缺整对）——臂 gate 已挡（end edge 不消费；全空角 chrome
        // e5469jiao r 系 2026-12-06 定谳，走层 all-empty 分支整链 fold 归起缘）。
        if !through_first_empty {
            let fold = crate::margin_collapse::collapse_margin_chain(&{
                let mut v = pending.clone();
                v.push(if vrl { own_ml } else { own_mr });
                v
            });
            if vrl {
                b.margin_left = fold;
            } else {
                b.margin_right = fold;
            }
        }
        extent_tail = 0.0;
    } else if transparent_tail && n > 0 {
        // R5470 透明末子迄缘（r6/r10/r11 chrome 定谳；父链 gate 外的子侧逻辑
        // ——透明盒 trailing 与容器 end 边 adjoining 不分同/混合链）：extent =
        // max(bedge, fold(trans_chain))（r6 o w=100=max(30,100)、r10 206、q4
        // 30）；容器自身 end margin 只入 margin 写回、不扩 extent（r8 铁证：
        // o mr:50 时 o w=6＝bedge，50 留在盒外——margin 在 border box 外）。
        let chain = trans_chain.unwrap_or_else(|| pending.clone());
        let chain_fold = crate::margin_collapse::collapse_margin_chain(&chain);
        let fold = crate::margin_collapse::collapse_margin_chain(&{
            let mut v = chain.clone();
            v.push(if vrl { own_ml } else { own_mr });
            v
        });
        if vrl {
            b.margin_left = fold;
        } else {
            b.margin_right = fold;
        }
        extent_tail = (chain_fold - bedge).max(0.0);
    }
    bedge + extent_tail
}

// R4464：is_root 上穿（根盒穿透臂 gate，CSS2 §8.3.1 根 margin 不折叠）。
#[allow(clippy::too_many_arguments)]
fn apply_inner(
    b: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    parent_wm: &WritingModeValue,
    viv: bool,
    float_width_rewritten: &mut Vec<NodeId>,
    column_cb_anchor: bool,
    allow_single_child_viv: bool,
    is_root: bool,
) {
    // 先递归子（用本盒 wm 作子父 wm），再处理本盒——自底向上。
    let own_wm = b.writing_mode.clone();
    for child in &mut b.children {
        let child_viv = viv && !viv_subtree_has_float(child);
        apply_inner(
            child,
            styles,
            &own_wm,
            child_viv,
            float_width_rewritten,
            column_cb_anchor,
            allow_single_child_viv,
            false,
        );
    }

    // R4465：postprocess 路径放开 pct-margin gate（§7.2 基已修，taffy 侧
    // ZW_VM_PCT_INLINE_BASE）。闸放开前提＝基已修：基臂关（INLINE_BASE=0）时
    // 同步回退整容器跳过，旧基＋开闸的放大错值组合不可达。
    let Some(block_indices) = vertical_block_child_indices_ex(
        b,
        styles,
        parent_wm,
        viv,
        allow_single_child_viv,
        true,
        vm_pct_restack_enabled() && crate::tree::vm_pct_inline_base_enabled(),
    ) else {
        return;
    };

    // R5469：塌穿资格子判定（空盒 margin 自邻接 collapse-through，restack 对内
    // 合并）；`ZW_VM_EMPTY_COLLAPSE=0` 时 elig 全 false——arm elig 分支与 fork
    // 一并失活，走旧相邻对路径（kill 契约＝旧路径字节恒等）。
    let elig_empty: Vec<bool> = if vm_empty_collapse_enabled() {
        block_indices
            .iter()
            .map(|&i| vm_block_collapse_through_child(&b.children[i], styles))
            .collect()
    } else {
        vec![false; block_indices.len()]
    };
    let has_elig_empty = elig_empty.iter().any(|&e| e);
    let mut through_first_empty = false;
    let mut through_last = false;
    let mut through_last_empty = false;

    // R4439：abs-pos 容器子内联填充——taffy 绝对定位路径下子物理 height（行内 extent）
    // 滞留容器泄漏宽（vrl-009 子 h=784/ch=744 vs 容器 content_height=180 实证）。
    // CSS §7.1：块级子的行内尺寸填充包含块行内尺寸——content_height := 容器
    // content_height − 子自身 frame。存 IFC 由 paint 侧 width_matches 失配自动失效重跑
    //（子 ifc_width = 新 content_height，旧存档宽度失配走 Path B）。
    if b.is_absolute {
        // fill 参照 = definite inline-size（content_height>0）；auto-height 容器
        // content_height=0 时子保持 taffy 高（shrink-to-fit 语义）。
        let fill_h = b.content_height;
        for &i in &block_indices {
            if fill_h <= 0.5 {
                break;
            }
            let c = &mut b.children[i];
            let frame_h = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
            let new_ch = (fill_h - frame_h).max(0.0);
            if (c.content_height - new_ch).abs() > 0.5 {
                c.content_height = new_ch;
                c.height = new_ch + frame_h;
            }
        }
    }

    // 各子 outer (width, height) = border-box + margin（DOM 序）。
    let outer_sizes: Vec<(f32, f32)> = block_indices
        .iter()
        .map(|&i| {
            let c = &b.children[i];
            (
                c.width + c.margin_left + c.margin_right,
                c.height + c.margin_top + c.margin_bottom,
            )
        })
        .collect();

    let mut layout = compute_vertical_block_flow(&outer_sizes, b.writing_mode.clone(), 0.0);

    // VRL-STACK 臂 1（kill-switch `ZW_VRL_PAIR=0`；wptfyi-css 刀
    // anchor-position-writing-modes-001 竖容器揭真桶）：非根 VRL 容器 restack
    // 改用 R4429 根层 chromium 实证公式（cursor 自 content 右缘：cursor -= mr;
    // x = cursor − w; cursor -= w + ml）。Σ-outer 模型的相邻间隙吃
    // (child[i].mr, child[i+1].ml) 对偶，而 VRL 块流（右到左）物理相邻对是
    // (child[i].ml, child[i+1].mr)——oracle 页 `.vrl-ltr #a2 {margin-right:-600}`
    // 组合 Σ 模型给 a2 右缘 0、正确值 600（a1 左缘 100 − (a1.ml 100 + a2.mr
    // −600) 求和）。零水平 margin 页两式数学恒等，既绿页零位移预期。
    // 基点 collapsed_extent（R4429 折叠 Σ，vrl）：auto 容器 width 重写后折叠 Σ
    // 右缘 = 新 content 右缘；definite 容器经既有 R5464 dx 整组锚 b.content_width
    // 右缘（组内间距不变语义保持）。offset 按 outer 系存（border_left − ml，下游
    // +ml 回加）。
    // R4429（CSS2 §8.3.1 相邻块轴 sibling margin 折叠，2026-12-05 chrome oracle
    // /tmp/zw-oracle4429/ 分型定谳）：collapsed extent = Σ outer − Σ 相邻对重叠
    //（overlap = ml_i + mr_{i+1} − 折叠值；折叠 = 双正 max/双负 min/异号和，
    // [`collapse_two_margins`]——旧求和口径对异号对恰等，双正/双负残留）。边
    // margin（首子 mr、末子 ml）不入对（chrome 69 案 5/30/6/20/8 逐位）；viv 与
    // orthog 同律（viv-twin 69/34/8 恒等）。vlr 镜像对已随 R4431 收口（见下）；
    // root 层链同债已随 R4437 收口（anchor_vrl_root_children 折叠补偿，根链
    // 多子域 = body display:contents 提升后）。
    let vrl_pair = std::env::var("ZW_VRL_PAIR").as_deref() != Ok("0") && b.writing_mode == WritingModeValue::VerticalRl;
    // R4431（R4429 镜像，vlr 块流折叠，2026-12-05 chrome oracle
    // /tmp/zw-oracle4431/ 五案定谳）：vlr 块流方向左→右，物理相邻对 =
    // (mr_i, ml_{i+1})，折叠同 [`collapse_two_margins`] 语义（pos-max 72 =
    // 10+30+max(5,8)+20+4、neg-neg 49 = −3+30+8+20−6 负缘溢出 x=−3 不钳、
    // three-chain 78/3/41/67 传递性逐位）。折叠 Σ 与 restack 同 vrl 臂镜像：
    // extent = Σ outer − Σ 对重叠；cursor 自 content 左缘 0 递增
    //（offset[k] = cursor，child.x = offset + ml——重定位子循环同约定）。
    // 正交域 12.0b 2¹⁵ 臂维持 Σ 读算——≥2 子容器必经 12.7，宽写回终局覆盖
    //（探针五案 p/d1/d2 逐位证实）；正交单子域 R4440 起经 single_child_orthog_ok
    // 放开（indices gate，见 vertical_block_child_indices_ex）。穿透臂 R4434 起
    // vlr 镜像在（R4440 加 BLC 门）；kill-switch 同 ZW_VRL_PAIR（=0 双向回 Σ）。
    let vlr_pair = std::env::var("ZW_VRL_PAIR").as_deref() != Ok("0") && b.writing_mode == WritingModeValue::VerticalLr;
    let mut collapsed_extent = layout.content_width;
    if vrl_pair || vlr_pair {
        for pair in block_indices.windows(2) {
            let (l, r) = (&b.children[pair[0]], &b.children[pair[1]]);
            let (a, c2) = if vlr_pair {
                (l.margin_right, r.margin_left)
            } else {
                (l.margin_left, r.margin_right)
            };
            collapsed_extent -= a + c2 - crate::margin_collapse::collapse_two_margins(a, c2);
        }
    }
    let mut group_right = layout.content_width;
    // R4430（CSS2 §8.3.1 collapse-through，viv 嵌套容器 margin 穿透，2026-12-05
    // chrome oracle /tmp/zw-oracle4430/ 八案定谳）：viv 父下的 vrl auto 容器
    //（本盒）块轴缘与首/末子缘相邻——子缘 margin 迁出本盒 border-box（extent
    // 减首子 mr/末子 ml），本盒自身 margin 与迁出值按 [`collapse_two_margins`]
    // 合并成本盒在父层的外显 margin（chrome q-own-margin-large 12/7：P
    // =max(7,5)+56+max(12,8)=75 逐位）。分缘 gate：该缘 border+padding>0 阻断
    //（q-border 3px：P=3+61+8=72，缘内子缘照旧）；父块轴必须同向 viv（正交域
    // 容器 extent 含缘——69 案 p 在 htb body 下 chrome P=69 缘不入穿透，本 gate
    // 即 69 案钉保护）。写回 LayoutBox margin 供父层 outer Σ/折叠对读真值
    //（taffy 交换帧 junk 配对 ml←首子.ml/mr←末子.mr 一并纠正）；cursor 链首子
    // 不再减 mr（迁出）。kill-switch 随 ZW_VRL_PAIR（=0 整链回 Σ，
    // q-own-margin-large 探针 P77/own 12 签名回退）。
    // R4432（CSS2 §8.3.1 分缘 size 律，2026-12-05 chrome oracle
    // /tmp/zw-oracle4432/ 三案定谳）：起缘 collapse-through 不 conditioned on
    // auto size（首子缘律——definite q-defwidth P70 = 65+5 迁出合并定谳；blocked
    // 时首子 border-box 右缘贴 content 右缘、mr 留内 q-defwidth-border D1 30 =
    // 65−5−30）；迄缘维持 width Auto 门（末子缘 height:auto 律的块轴镜像——
    // q-defwidth P45/Q40·x0 eff_ml 0 定谳，definite 溢出 q-defwidth-narrow
    // D2 −16 亦不迁）。definite 容器 cursor 链内锚 = content 右缘（content_width，
    // R4566 width_definite_keep 同域不重写），group_right 同源（column_cb_anchor
    // dx 对 definite 恒 0——三案 chrome d1/d2 无组平移定谳）。
    // R4440：BLC（overflow 任一轴非 visible）阻断父子 margin 折叠穿透（CSS2
    // §8.3.1 建立新块格式上下文的盒不与其子折叠；chrome oracle
    // /tmp/zw-oracle4440/ vlr-017 overflow:hidden nested ml 留内部带 x=200 vs
    // noblc 版穿透吞 x=100 对照定谳）。阻断时整臂不进，LayoutBox margin 保持
    // taffy 回填真值（探针 /tmp/zw-p4440/probe-zw-mb.log ml=100 实证）。
    let blc_blocks_through = b.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
        !matches!(s.overflow_x, OverflowValue::Visible) || !matches!(s.overflow_y, OverflowValue::Visible)
    });
    let width_auto = b
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.width, LengthValue::Auto));
    let mut through_first = false;
    let own_ml = b
        .node_id
        .and_then(|id| styles.get(&id))
        .map(|s| match &s.margin_left {
            LengthValue::Px(v) => *v as f32,
            _ => 0.0,
        })
        .unwrap_or(b.margin_left);
    let own_mr = b
        .node_id
        .and_then(|id| styles.get(&id))
        .map(|s| match &s.margin_right {
            LengthValue::Px(v) => *v as f32,
            _ => 0.0,
        })
        .unwrap_or(b.margin_right);
    if vrl_pair
        && !block_indices.is_empty()
        && parent_wm == &WritingModeValue::VerticalRl
        && !b.is_absolute
        && !blc_blocks_through
        // R4464：根盒不穿透（CSS2 §8.3.1 根元素 margin 不与任何盒折叠）——
        // chrome 018 形探针（absonly/d1d2 族 + c1 dump 对照，2026-12-05）：根
        // extent = body margin-box 373（body 缘 8/8 留内部带），穿透臂迁出后
        // 357 使根锚 delta 虚大 16 且 body 局部落 −8。
        && !is_root
    {
        let first_mr = b.children[block_indices[0]].margin_right;
        let last_ml = b.children[*block_indices.last().expect("非空已门")].margin_left;
        // R4432：起缘穿透不 conditioned on auto size；blocked 时写 style 真值
        //（eff = own，junk 配对同纠）。R5469：起缘子塌穿资格时 fold 集并入其
        // 整 margin 对（e5469 p7：fold = max(own 8, ml 5, mr 30) = 30 非
        // pairwise max(8,5) = 8——空盒 ml/mr 自邻接后与容器起缘同链合并，
        // [`collapse_margin_chain`] N 路语义）。
        if elig_empty[0] {
            let first_ml2 = b.children[block_indices[0]].margin_left;
            if b.border_right + b.padding_right <= 0.5 {
                b.margin_right = crate::margin_collapse::collapse_margin_chain(&[own_mr, first_mr, first_ml2]);
                through_first = true;
                through_first_empty = true;
            } else {
                b.margin_right = own_mr;
            }
        } else if b.border_right + b.padding_right <= 0.5 {
            collapsed_extent -= first_mr;
            b.margin_right = crate::margin_collapse::collapse_two_margins(own_mr, first_mr);
            through_first = true;
        } else {
            b.margin_right = own_mr;
        }
        // R4432：迄缘 width Auto 门维持；其余写 style 真值。R5469：迄缘子塌穿
        // 资格时 fold 集 = pending ∪ {整对, own}（p8：max(own 8, 前实子 mr 30,
        // e.ml 16, e.mr 40) = 40）——pending 状态在链走层，延迟到
        // [`restack_collapse_through_chain`] 写 margin＋extent 消费。起缘已
        // 消费资格子时迄缘不消费（R5469-角 chrome oracle e5469jiao r 系
        // 2026-12-06 定谳：全空角整链 fold 归起缘 margin、extent 0——r1 o w=30
        // 非 38 加法尾，走层 all-empty 分支接管）。
        if width_auto && b.border_left + b.padding_left <= 0.5 && !through_first_empty {
            let last_k = block_indices.len() - 1;
            if elig_empty[last_k] {
                through_last = true;
                through_last_empty = true;
            } else {
                collapsed_extent -= last_ml;
                b.margin_left = crate::margin_collapse::collapse_two_margins(own_ml, last_ml);
                through_last = true;
            }
        } else {
            b.margin_left = own_ml;
        }
    }
    // R4434（R4430/R4432 vlr 镜像，2026-12-05 chrome oracle /tmp/zw-oracle4434/
    // 三案定谳）：vlr 块流左→右，起缘 = 物理 LEFT（首子 ml，gate border-left，
    // 不 conditioned on auto size）、迄缘 = 物理 RIGHT（末子 mr，width Auto 门）；
    // 父须同向 vlr viv。three-level-vlr R58 = 67−first_ml 3−last_mr 6、
    // r-border-right R67（迄缘 border 阻断 eff_mr 0）逐位。
    if vlr_pair
        && !block_indices.is_empty()
        && parent_wm == &WritingModeValue::VerticalLr
        && !b.is_absolute
        && !blc_blocks_through
        // R4464：根盒不穿透（vrl 对称臂同律，§8.3.1）。
        && !is_root
    {
        let first_ml = b.children[block_indices[0]].margin_left;
        let last_mr = b.children[*block_indices.last().expect("非空已门")].margin_right;
        // R5469：起缘子塌穿资格 fold 整对（vrl 对称臂 p7 同律，物理 LEFT 缘）。
        if elig_empty[0] {
            let first_mr2 = b.children[block_indices[0]].margin_right;
            if b.border_left + b.padding_left <= 0.5 {
                b.margin_left = crate::margin_collapse::collapse_margin_chain(&[own_ml, first_ml, first_mr2]);
                through_first = true;
                through_first_empty = true;
            } else {
                b.margin_left = own_ml;
            }
        } else if b.border_left + b.padding_left <= 0.5 {
            collapsed_extent -= first_ml;
            b.margin_left = crate::margin_collapse::collapse_two_margins(own_ml, first_ml);
            through_first = true;
        } else {
            b.margin_left = own_ml;
        }
        // R5469：迄缘资格子延迟链走层（vrl 对称臂 p8 同律，物理 RIGHT 缘）；
        // 起缘已消费资格子时迄缘不消费（vrl 对称臂同律，R5469-角 e5469jiao
        // r 系定谳：全空角整链 fold 归起缘）。
        if width_auto && b.border_right + b.padding_right <= 0.5 && !through_first_empty {
            let last_k = block_indices.len() - 1;
            if elig_empty[last_k] {
                through_last = true;
                through_last_empty = true;
            } else {
                collapsed_extent -= last_mr;
                b.margin_right = crate::margin_collapse::collapse_two_margins(own_mr, last_mr);
                through_last = true;
            }
        } else {
            b.margin_right = own_mr;
        }
    }
    // R5470 透明塌穿（chrome oracle /tmp/zw-p4443/e5469jiao r 系 2026-12-06
    // 定谳）：全空子容器经内层 all-empty walk 折为 extent 0＋全链 fold 起缘
    // margin（透明盒），父层叶空盒 elig 不可见——gate 扩透明形让 walk 接管：
    // 末透明子迄缘 fold 与 extent = max(bedge, fold)（r6 o w=100 非 38 定谳）、
    // 中位透明子 trailing 不入后继链（r12 d x=6 非 8 定谳）。kill-switch 同闸
    //（=0 全 false 回旧路径字节恒等）。
    let transparent_last_k = block_indices.len().saturating_sub(1);
    let transparent_end_frame_zero = if vrl_pair {
        b.border_left + b.padding_left
    } else {
        b.border_right + b.padding_right
    } <= 0.5;
    let transparent_tail = !block_indices.is_empty()
        && vm_empty_collapse_enabled()
        && width_auto
        && transparent_end_frame_zero
        && !elig_empty[transparent_last_k]
        && vm_self_collapse_through(&b.children[block_indices[transparent_last_k]]);
    let has_transparent_any =
        vm_empty_collapse_enabled() && block_indices.iter().any(|&i| vm_self_collapse_through(&b.children[i]));
    if (has_elig_empty || transparent_tail || has_transparent_any) && (vrl_pair || vlr_pair) {
        // R5469：塌穿资格子对内合并链走（[`restack_collapse_through_chain`]，
        // chrome e5469 八问定谳）——extent 先行（vrl offsets 需 chain_origin），
        // 再写 child_offsets。其余 restack 语义（迁出 arm margin 写回、
        // column_cb_anchor、宽重写）全部复用既有下游。
        collapsed_extent = restack_collapse_through_chain(
            b,
            &block_indices,
            &elig_empty,
            None,
            vrl_pair,
            through_first,
            through_first_empty,
            through_last,
            through_last_empty,
            transparent_tail,
            own_ml,
            own_mr,
            0.0,
        );
        // R4432 内锚分 size 同律：auto = 折叠链右缘（链走 extent），definite =
        // content 右缘（盒宽不重写）。
        let chain_origin = if width_auto { collapsed_extent } else { b.content_width };
        if vrl_pair {
            group_right = chain_origin;
        }
        restack_collapse_through_chain(
            b,
            &block_indices,
            &elig_empty,
            Some(layout.child_offsets.as_mut_slice()),
            vrl_pair,
            through_first,
            through_first_empty,
            through_last,
            through_last_empty,
            transparent_tail,
            own_ml,
            own_mr,
            chain_origin,
        );
    } else if vrl_pair {
        // R4432：内锚分 size——auto 容器 = 折叠 Σ 右缘（R4429 collapsed_extent，
        // 宽度已重写自洽）；definite 容器 = content 右缘（content_width，盒宽
        // 不重写——chrome q-defwidth D1 35 = 65−30 定谳）。group_right 同源：
        // column_cb_anchor dx = content_width − group_right 对 definite 恒 0
        //（三案 chrome d1/d2 无组平移定谳）。
        let chain_origin = if width_auto { collapsed_extent } else { b.content_width };
        let mut cursor = chain_origin;
        let mut prev_ml = 0.0_f32;
        for (k, &i) in block_indices.iter().enumerate() {
            let c = &b.children[i];
            if k > 0 {
                // 相邻 outer 盒重叠 = 求和口径超出折叠值部分，整盒右移回填。
                cursor +=
                    prev_ml + c.margin_right - crate::margin_collapse::collapse_two_margins(prev_ml, c.margin_right);
            }
            prev_ml = c.margin_left;
            // R4430：首子 mr 已迁出本盒（through_first），不减。
            if !(k == 0 && through_first) {
                cursor -= c.margin_right;
            }
            layout.child_offsets[k].0 = cursor - c.width - c.margin_left;
            cursor -= c.width + c.margin_left;
        }
        group_right = chain_origin;
    } else if vlr_pair {
        // R4431：vlr 镜像 restack——块流左→右，cursor 自 content 左缘 0 递增；
        // offset[k] = cursor（outer 系左缘，重定位子循环 +ml 回加）。k>0 扣回
        // 物理相邻对 (prev.mr, c.ml) 的求和超出部分，终 cursor = collapsed_extent。
        // three-chain 逐位：offset 0/33/65 → x 3/41/67、extent 78。
        // R4434：穿透臂 vlr 镜像——首子缘迁出本盒左缘（through_first）时
        // offset[0] = −first_ml（margin-box 越过本盒左缘，border-box 归 0——
        // chrome three-level-vlr D1 local 0 定谳）。
        let mut cursor = if through_first {
            -b.children[block_indices[0]].margin_left
        } else {
            0.0_f32
        };
        let mut prev_mr = 0.0_f32;
        for (k, &i) in block_indices.iter().enumerate() {
            let c = &b.children[i];
            if k > 0 {
                cursor -=
                    prev_mr + c.margin_left - crate::margin_collapse::collapse_two_margins(prev_mr, c.margin_left);
            }
            prev_mr = c.margin_right;
            layout.child_offsets[k].0 = cursor;
            cursor += c.margin_left + c.width + c.margin_right;
        }
    }

    // VRL-STACK 臂 2（kill-switch `ZW_VRL_XY_ALIGN=0`）：交叉轴 y——vertical 子
    // 自身 rtl（含 sideways-lr 规范化形）行内起点 = 盒底（css-writing-modes-3
    // direction 逻辑映射；oracle 页 a1 vlr/vrl-rtl `{margin-bottom:200}` 组合
    // 底对齐 y=100，现行恒 mt 顶对齐给 y=0）。gate：容器 CSS height definite
    //（auto 高 content_height 系 taffy 垂直堆叠预解值非行内 extent 真值，不碰
    // ——R4566/width_definite_keep 同型门；根 html height auto 被 gate 排除，
    // 与 R4444 slr 根层锚定臂不重叠）。
    if std::env::var("ZW_VRL_XY_ALIGN").as_deref() != Ok("0")
        && b.node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| !matches!(s.height, LengthValue::Auto))
    {
        for (k, &i) in block_indices.iter().enumerate() {
            let c = &b.children[i];
            let child_inline_start_bottom = c.writing_mode.is_vertical_block_flow()
                && (c
                    .node_id
                    .and_then(|id| styles.get(&id))
                    .is_some_and(|s| matches!(s.direction, DirectionValue::Rtl))
                    ^ c.writing_mode_sideways_lr);
            if child_inline_start_bottom {
                // 行内起点 = 盒底：允许负 offset（子高 + 负 margin 超出定高容器时
                // 起点越过 content 顶，滚动溢出计入不可达侧之外的可滚动区——WPT
                // scrollWidthHeight-negative-margin-002 vertical rtl 期望 +padding）。
                let new_y = b.content_height - c.margin_bottom - c.height;
                layout.child_offsets[k].1 = new_y - c.margin_top;
            }
        }
    }

    // R5464（CSS Writing Modes §7.1 vrl 块流基位）：vrl + definite CSS 宽容器（R4566
    // width_definite_keep 判据 = restack Σ 基准与容器宽的发散域——auto 容器 extent=Σ
    // 改写自洽）列组右起基准改用容器 content 宽。vrl 块流起始 = CB 行内 start 侧 =
    // content 右缘；Σ 基准下组贴 Σ 右缘、CB 右侧露空隙（007：cb 400、Σ=440 → sb
    // [420,440] 溢出右缘 40px；chromium oracle 探针：cb 400 内 sb 右缘贴 content
    // 右缘、ob/sa 溢出向左不钳）。整组平移 dx（margin-box 基准同移，DOM 序与列距
    // 不变）；溢出向左允许负 x（compute_vertical_block_flow 的钳 0 不适用）。vlr
    // 左缘锚定与容器宽无关，镜像域不动（宽重解兄弟列重叠 FIXME 另账）。
    // kill-switch `ZW_VRL_COLUMN_CB_ANCHOR=0`。
    if column_cb_anchor
        && b.writing_mode == WritingModeValue::VerticalRl
        && b.content_width > 0.5
        && b.node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| !matches!(s.width, LengthValue::Auto))
    {
        // R4429：组右缘随折叠链（group_right；ZW_VRL_PAIR=0 兜底 Σ 链）。
        let dx = b.content_width - group_right;
        if dx.abs() > 0.5 {
            for off in &mut layout.child_offsets {
                off.0 += dx;
            }
        }
    }

    // 重定位子：offset 相对 content-box top-left；LayoutBox.x/y 相对父 content area
    //（与 multicol position_multicol_children 约定一致：child.x = col_x + margin_left）。
    for (k, &i) in block_indices.iter().enumerate() {
        let (ox, oy) = layout.child_offsets[k];
        let ml = b.children[i].margin_left;
        let mt = b.children[i].margin_top;
        b.children[i].x = ox + ml;
        b.children[i].y = oy + mt;
        // R4428 viv：restack 覆写会丢弃 taffy 已施加的 block-level relative 偏移
        //（§9.4.3 偏移不影响兄弟流位，但**自身**视觉位须保留）——流位重排后补回
        // 物理 Px inset（left 无则取 right 负向；top 无则取 bottom 负向，R716 同约定）。
        // 非 viv 既有 gate 域维持旧行为（corpus 通过，A/B 隔离）。
        if viv {
            let c = &b.children[i];
            let is_rel = c
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.position, zero_css_parser::values::PositionValue::Relative));
            if is_rel {
                let (dx, dy) = viv_relative_px_inset(c, styles);
                b.children[i].x += dx;
                b.children[i].y += dy;
            }
        }
    }

    // 修正容器物理 width（block-size）= Σ 子宽 + frame。物理 width 在 HorizontalTb 块父
    // 中不传播，安全。仅在显著变化时写（避免 float 抖动 / 无意义覆盖）。
    // R4566（CSS2 §10.3.3）：definite CSS width 容器不改写——taffy 对 definite 宽已
    // 正确落位（vert-block-size-1 容器 width:200 taffy 204），Σ 子宽改写把蓝框压缩到
    // 内容跨度（204→102，ref 蓝框 204 实证）。与 layout-time sizing 变体的 width_auto
    // 门同构（apply_vertical_block_flow_sizing_inner「仅覆盖 Auto 维度」）。
    // env ZW_VERT_DEF_WIDTH_KEEP=0 回退无条件改写（kill-switch，default-on）。
    let width_definite_keep = std::env::var("ZW_VERT_DEF_WIDTH_KEEP").as_deref() != Ok("0")
        && b.node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| !matches!(s.width, LengthValue::Auto));
    let frame_w = b.border_left + b.border_right + b.padding_left + b.padding_right;
    // R4429/R4431：宽随折叠链（collapsed_extent；ZW_VRL_PAIR=0 双向回 Σ）。
    let block_axis_extent = if vrl_pair || vlr_pair {
        collapsed_extent
    } else {
        layout.content_width
    };
    let new_width = block_axis_extent + frame_w;
    if !width_definite_keep && (new_width - b.width).abs() > 0.5 {
        b.width = new_width;
        b.content_width = block_axis_extent.max(0.0);
        // R4459：float 盒宽度被 restack 改写后，step 5 float 定位用的旧宽已失效
        //（slr-047：定位宽 20 → x=772，Σ 新宽 840 → 内容几乎全出视口）——记入
        // 改写集，供 fix_vertical_float_intrinsic 重锚浮动缘。
        if b.float != FloatValue::None
            && let Some(id) = b.node_id
        {
            float_width_rewritten.push(id);
        }
    }
}

/// R4459：vertical float（orthogonal：HorizontalTb 父）的内在尺寸收缩 + 浮动缘重锚。
///
/// 病理（slr-047/vlr-007/slr-048/054/vlr-008 实证）：sideways-lr / vertical-lr float
/// 的 auto 行内尺寸（物理高）被 taffy 交换帧测成单行行高（20，应 = 最深列深 140 + frame），
/// 子盒物理宽欠收缩（60/40，应 20/40）→ restack Σ 出超宽 float，且 step 5 float 定位
/// 用的是改写前的旧宽 → x=772 内容出视口（近白屏）。
///
/// 修复（仅触及 restack 改写过宽度的 float，绿色零接触）：
/// ①物理高 = max 块级 in-flow 子 outer 高 + 纵向 frame（§9.5 float shrink-to-fit）；
/// ②浮动缘重锚（CSS2 §9.5.1 规则 2/4/5）：float:right 的 margin box 右缘贴
/// min(包含块右缘, y 带重叠的**先前** float 兄弟 margin box 左缘)——多 float 逐个
/// 向左堆叠（slr-048 三 float P/A/S 并排）；float:left 对称贴左缘。
/// 子盒高/宽由 remeasure_inline_only_containers 的 R4459 float 子树臂先行落定。
/// `ZW_VIV_SIZING` 同族 kill-switch。
/// R5472 ①'：正交 float 行内轴 inf 塌陷 heal（block-flow-direction-vrl-006/srl-046），
/// 独立 kill-switch `ZW_ORTHO_FLOAT_STF=0`（walk 外读一次，入参直传，walk 内不逐
/// 节点读 env）。pass 级不再因 rewritten 空早退——006/046 浮子宽度 taffy 已正确
///（不入 rewritten），旧早退使全 pass 跳过；各臂 gate 自洽（①②逐 float 查
/// rewritten，①' 查 inf 谓词），恒走 walk 行为不变。
fn fix_vertical_float_intrinsic(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, rewritten: &[NodeId]) {
    if std::env::var("ZW_VIV_SIZING").as_deref() == Ok("0") {
        return;
    }
    let ortho_float_stf = std::env::var("ZW_ORTHO_FLOAT_STF").as_deref() != Ok("0");
    walk_vertical_float(
        root,
        styles,
        rewritten,
        0.0,
        0.0,
        &WritingModeValue::HorizontalTb,
        ortho_float_stf,
    );
}

/// 已放置 float 的 margin box 矩形（绝对系）：(left, right, top, bottom)。
type PlacedFloatRect = (f32, f32, f32, f32);

fn walk_vertical_float(
    b: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    rewritten: &[NodeId],
    parent_content_x: f32,
    parent_content_y: f32,
    parent_wm: &WritingModeValue,
    ortho_float_stf: bool,
) {
    let height_auto = b
        .node_id
        .is_some_and(|id| styles.get(&id).is_some_and(|s| matches!(s.height, LengthValue::Auto)));
    let float_orthogonal = matches!(parent_wm, WritingModeValue::HorizontalTb)
        && !matches!(b.float, FloatValue::None)
        && !b.is_absolute
        && !b.is_fixed
        && b.writing_mode.is_vertical_block_flow()
        && height_auto;
    if float_orthogonal && b.height.is_infinite() && ortho_float_stf {
        // ①' R5472（css-writing-modes-3 §7.3 orthogonal flows + CSS2 §10.3.5 float
        // shrink-to-fit + css-writing-modes-3 §7.1）：正交 float auto 行内轴（物理
        // 高）塌 inf 域 heal。病理（block-flow-direction-vrl-006/srl-046 实证）：
        // htb body 下 float vertical-rl BFC 根，taffy 交换帧对 CB（body 高
        // indefinite → 可用行内空间无穷）行内轴 stretch → 浮子 h=inf（蓝底贯穿
        // 全页）、块级子 h=inf 但 ch=120/140（IFC 实测列深正确）。旧 R4459 ① 因
        // rewritten.is_empty() 早退 + max_child=inf（new_h>h+0.5 恒假）双不达。
        // 修：inf 子不可作测量输入——max 用 IFC 实测 content_height（列深
        // max-content 代理）；CB block-size indefinite → 可用行内空间无穷，
        // shrink-to-fit = min(max(min-content, avail), max-content) 取 max-content。
        // 写后块级 in-flow inf 子 fill 新行内尺寸（§7.1），R1978 同步
        // inline_layout_width 保 paint Path A（stored glyphs）；finite 子不动
        //（R1972 契约）。`ZW_ORTHO_FLOAT_STF=0` 回退（浮子/子复现 h=inf）。
        let frame_v = b.border_top + b.border_bottom + b.padding_top + b.padding_bottom;
        let max_child = b
            .children
            .iter()
            .filter(|c| c.is_block_level && !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None))
            .map(|c| {
                let h = if c.height.is_finite() {
                    c.height
                } else {
                    c.content_height
                };
                if h.is_finite() {
                    h + c.margin_top + c.margin_bottom
                } else {
                    0.0
                }
            })
            .fold(0.0_f32, f32::max);
        let new_h = max_child + frame_v;
        b.content_height = (new_h - frame_v).max(0.0);
        b.height = new_h;
        let inline_content = b.content_height;
        for c in &mut b.children {
            if !c.is_block_level || c.is_absolute || c.is_fixed || !matches!(c.float, FloatValue::None) {
                continue;
            }
            if c.height.is_infinite() {
                let margins = c.margin_top + c.margin_bottom;
                let margins = if margins.is_finite() { margins } else { 0.0 };
                let box_h = (inline_content - margins).max(0.0);
                c.height = box_h;
                // taffy unbounded 域（float 内 auto 尺寸）border/padding 可输出 NaN
                // junk（engine.rs 轴交换段既有注释）——frame 非有限回退 0，不引入
                // NaN 算术污染 content_height/inline_layout_width。
                let frame_h = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
                let frame_h = if frame_h.is_finite() { frame_h } else { 0.0 };
                c.content_height = (box_h - frame_h).max(0.0);
                c.inline_layout_width = c.content_height;
            }
        }
    } else if float_orthogonal && b.node_id.is_some_and(|id| rewritten.contains(&id)) {
        // ①物理高 = max 块级 in-flow 子 outer 高 + 纵向 frame。
        let frame_v = b.border_top + b.border_bottom + b.padding_top + b.padding_bottom;
        let max_child = b
            .children
            .iter()
            .filter(|c| c.is_block_level && !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None))
            .map(|c| c.height + c.margin_top + c.margin_bottom)
            .fold(0.0_f32, f32::max);
        let new_h = max_child + frame_v;
        if new_h > b.height + 0.5 {
            b.content_height = (new_h - frame_v).max(0.0);
            b.height = new_h;
        }
    }
    // 递归子：同父 float 兄弟按 DOM 序堆叠（placed 逐个累积），每个 BFC 重置。
    let content_x = parent_content_x + b.x + b.padding_left + b.border_left;
    let content_y = parent_content_y + b.y + b.padding_top + b.border_top;
    let own_wm = b.writing_mode.clone();
    let mut placed: Vec<PlacedFloatRect> = Vec::new();
    for c in &mut b.children {
        let is_float = !matches!(c.float, FloatValue::None) && !c.is_absolute && !c.is_fixed;
        let height_auto = c
            .node_id
            .is_some_and(|id| styles.get(&id).is_some_and(|s| matches!(s.height, LengthValue::Auto)));
        if is_float
            && matches!(b.writing_mode, WritingModeValue::HorizontalTb)
            && c.writing_mode.is_vertical_block_flow()
            && height_auto
            && c.node_id.is_some_and(|id| rewritten.contains(&id))
        {
            // ②浮动缘重锚（margin box 贴缘；y 带重叠的先前 float 阻挡同向贴缘）。
            let top = content_y + c.y + c.margin_top;
            let bottom = top + c.height + c.margin_top + c.margin_bottom;
            let y_overlaps = |r: &PlacedFloatRect| top < r.3 && bottom > r.2;
            let cb_right = content_x + b.content_width;
            let cb_left = content_x;
            let new_x = match c.float {
                FloatValue::Right => {
                    let limit = placed
                        .iter()
                        .filter(|r| y_overlaps(r))
                        .map(|r| r.0)
                        .fold(cb_right, f32::min);
                    limit - c.margin_right - c.width - content_x
                }
                FloatValue::Left => {
                    let limit = placed
                        .iter()
                        .filter(|r| y_overlaps(r))
                        .map(|r| r.1)
                        .fold(cb_left, f32::max);
                    limit + c.margin_left - content_x
                }
                _ => c.x,
            };
            if (new_x - c.x).abs() > 0.5 {
                c.x = new_x;
            }
        }
        if is_float {
            let left = content_x + c.x - c.margin_left;
            let right = left + c.width + c.margin_left + c.margin_right;
            let top = content_y + c.y + c.margin_top;
            let bottom = top + c.height + c.margin_top + c.margin_bottom;
            placed.push((left, right, top, bottom));
        }
        walk_vertical_float(c, styles, rewritten, content_x, content_y, &own_wm, ortho_float_stf);
    }
}

/// R1972 vertical child inline-fill（experimental，gate `ZW_VERTICAL_CHILD_FILL` default-off）。
///
/// **与 R1965/R1968/R1970（改 *容器* height）的根本区别**：本 pass 改 *子* 的物理 height
///（= inline-size），不改容器几何。容器 height（definite inline-size，如 height:8em=180）
/// 与 width（block-size=Σ 子宽，apply_vertical_block_flow 设）都不变 → **horizontal 父兄弟
/// 定位不受影响**（容器 outer size 不变）。子 height 改在 vertical 子树内部，contained。
///
/// **修的 bug（R1971 定位）**：vertical 容器（horizontal 父）未 axis-swap 但子 swap →
/// 容器 definite inline-size（物理 height）在错误 taffy 轴 → 子物理 height=inf。本 pass 把
/// inf 子的 height 设为容器 content_height（子填满 inline 轴，CSS block 子语义）。
///
/// **gate**：vertical 容器（复用 vertical_block_child_indices）+ 容器 height **definite**
///（非 Auto，content_height 是正确 fill 值）+ content_height finite + 子 height inf。
/// 仅 inf 子（不覆盖 finite definite 子）。
pub fn apply_vertical_child_inline_fill(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    if std::env::var("ZW_VERTICAL_CHILD_FILL").as_deref() != Ok("1") {
        return;
    }
    apply_child_fill_inner(root, styles, &WritingModeValue::HorizontalTb);
}

fn apply_child_fill_inner(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, parent_wm: &WritingModeValue) {
    // 自底向上：先递归子。
    let own_wm = b.writing_mode.clone();
    for child in &mut b.children {
        apply_child_fill_inner(child, styles, &own_wm);
    }
    // 复用 vertical_block_child_indices gate（vertical 容器 + horizontal 父 + ≥2 block 子 + ...）。
    let Some(block_indices) = vertical_block_child_indices(b, styles, parent_wm) else {
        return;
    };
    // 容器 inline-size 须 definite（height 非 Auto）——否则 content_height 非正确 fill 值。
    let container_height_definite = b
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| !matches!(s.height, LengthValue::Auto));
    if !container_height_definite {
        return;
    }
    let inline_size = b.content_height;
    if !inline_size.is_finite() || inline_size <= 0.0 {
        return;
    }
    for &i in &block_indices {
        let child = &mut b.children[i];
        // 仅修 inf 子（clear bug）；finite 子（definite 或已正确）不动。
        if child.height.is_infinite() {
            let margins = child.margin_top + child.margin_bottom;
            let box_h = (inline_size - margins).max(0.0);
            child.height = box_h;
            let frame_h = child.border_top + child.border_bottom + child.padding_top + child.padding_bottom;
            child.content_height = (box_h - frame_h).max(0.0);
            // R1978 rendering-layer fix：同步 inline_layout_width = 新 content_height，使 paint
            // width_matches（paint/text.rs:605 inline_layout_width vs ifc_width=content_height）
            // 保持 Path A（stored glyphs），避 R1972 回归（改 height 致 inline_layout_width stale
            // → width_matches 失败 → Path B 重跑 IFC → glyph 发散）。R1976 证 stored glyphs 正确
            //（extent 不依赖 container_width）。
            child.inline_layout_width = child.content_height;
        }
    }
}

/// R5459 viv 域 float 子树容器行内轴 fill（gate `ZW_VIV_INLINE_FILL` default-on）。
///
/// **修的缺陷（R5459 探针矩阵定谳）**：CSS Writing Modes §7.1 块级盒 auto 行内尺寸 = fill
/// 包含块行内尺寸，float 子不阻断。taffy 交换帧对含 float 子树的 viv 容器（父亦 vertical）
/// 不 stretch——float 子不入同 BFC → float contribution sizing，容器物理 h = 流内子高 Σ
///（探针 V2 .vp h=56/ch=40、V3 h=16/ch=0；同构无 float 臂 V1/V4/V5 fill 784 ✓；chromium
/// oracle .vp h=497 = body content height 精确 fill）。塌 0 的 content_height 使垂直 IFC
/// `max_depth = container_width = 0`（break_items_into_columns:2433）→ 逐词断列
///（float-lft-orthog-htb-in-vrl-002/003 可见残差主项）。
///
/// **与相邻 fill 臂的边界**：R4446 正交域（parent htb）且显式排除 float 子树（vrl-008
/// 翻红先例）；R4439 abs 容器；R1972 inf 子。本臂 viv 域 + float 子树，finite only-grow
///（fill > current + 0.5 才 fire，不收缩既有 ≥ fill 域，inf 子不触碰）。行内轴（物理 h）
/// fill ≠ float 流几何：R5457 float 右缘锚定与 R4428 restack 依赖容器 content_width
///（block 轴），不受本臂改写影响。
///
/// **gate**：父 vertical + 自身 vertical + display Block/ListItem + height Auto + 子树含
/// float（非 float 子树已由 taffy stretch 正确 fill，不触碰）+ 非 float/abs/fixed/multicol
/// + fill finite > 0.5。
///
/// 引擎在 Final Inline Layout Pass（engine.rs compute_final_inline_layouts）之前调用，
/// 使存 IFC 直接见正确 max_depth，不依赖 paint Path B width_matches 失配重跑。
pub fn fill_viv_float_subtree_inline_axis(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    // env 读一次（guidelines #9：热路径 walk 内不逐节点读 env）。
    if std::env::var("ZW_VIV_INLINE_FILL").as_deref() == Ok("0") {
        return;
    }
    fill_viv_walk(root, styles);
}

fn fill_viv_walk(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    let own_wm = b.writing_mode.clone();
    let parent_content_height = b.content_height;
    for child in &mut b.children {
        // 自顶向下：先 fill 本层（父 content_height 已定），再递归子树级联嵌套 fill。
        fill_viv_child(child, styles, &own_wm, parent_content_height);
        fill_viv_walk(child, styles);
    }
}

fn fill_viv_child(
    c: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    parent_wm: &WritingModeValue,
    parent_content_height: f32,
) {
    if !parent_wm.is_vertical_block_flow() || !c.writing_mode.is_vertical_block_flow() {
        return; // viv 域限定；正交域归 R4446（parent htb）/R4459（正交 float 收缩）。
    }
    if c.is_multicol || c.is_absolute || c.is_fixed || !matches!(c.float, FloatValue::None) {
        return; // 脱流盒与 multicol 容器自身 shrink-to-fit，不 fill。
    }
    let Some(s) = c.node_id.and_then(|id| styles.get(&id)) else {
        return;
    };
    if !matches!(s.display, DisplayValue::Block | DisplayValue::ListItem) || !matches!(s.height, LengthValue::Auto) {
        return;
    }
    if !viv_subtree_has_float(c) {
        return; // 非 float 子树已由 taffy 交换帧 stretch 正确 fill（探针 V1/V4/V5），不触碰。
    }
    let fill = parent_content_height - c.margin_top - c.margin_bottom;
    // only-grow：不收缩既有 ≥ fill 域（body 784 ≥ html ch 203 等既有态），inf 子归 R1972。
    if !fill.is_finite() || fill <= 0.5 || fill <= c.height + 0.5 {
        return;
    }
    let frame = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
    c.height = fill;
    c.content_height = (fill - frame).max(0.0);
    // R1978 同步：paint width_matches（paint/text.rs:605）比较 inline_layout_width 与 IFC 宽
    //（= content_height），改 height 后同步避免 stored IFC 被判失配走 Path B 重跑。
    c.inline_layout_width = c.content_height;
}

/// R5460 viv 域混合内容容器（直接文本 + 脱流子）块轴 extent 补偿（gate
/// `ZW_VIV_MIXED_EXTENT` default-on）。
///
/// **修的缺陷（chromium oracle B/C 变体定谳，float-lft-orthog-htb-in-vrl-002/vlr-002）**：
/// css-writing-modes-3 §7.3 auto block-size = fit-content，混合内容容器块轴 extent =
/// max(自身 IFC Σ 列宽, Σ 流内子 margin-box extent)。taffy 交换帧对含 float 子树的容器
///（R4428 viv float 排除域）块轴给 frame-only 塌宽（探针 .vp w=16 纯边框，自身文本列 40
/// 不贡献）；纯文本容器（V1 w=56）与 float-only 容器（C 变体 16，无行盒 extent=0）taffy
/// 语义已对，本臂 only-grow 不触碰。
///
/// **gate**：父/自身 vertical + display Block/ListItem + height Auto + 子树含 float 或
/// 含 abs/fixed 子（两形态 taffy 交换帧均不给 viv 容器自身列宽贡献；reftest 双臂自洽
/// 要求驱动案 test 臂 float / ref 臂 abs 同步补偿）+ 非 float/abs/fixed/multicol + 无
/// 流内非 float 元素子（纯「inline 内容 + 脱流子」域；inline 级元素子混排需 R4469 原子
/// 注入口径，FIXME 另账）。列断深度 = content_height——须在 R5459 fill（engine.rs
/// 11.10）之后调用，auto 高容器深度已 fill 可信（塌 0 时整臂 no-op）。
///
/// **回写**：width = Σ 列宽 + block 轴 frame，content_width = Σ 列宽，only-grow；
/// vertical-rl 块流起始 = 右缘，x 左移 delta 保持块流位（R4428 viv restack 在 float
/// 子树页整体关闭，taffy 右缘锚无人重算）；vertical-lr 块流起始 = 左缘，x 不动。float
/// 子几何不在此改写：R5457 [`anchor_orthog_float_rl_start`]（apply step 12.7）按最终
/// content_width 右缘重锚，自动跟随（`anchored_x = content_width − mr − w`）。
/// 同 node_id 的 R109 inline-split 片段盒不入本臂（块子混排容器片段，其块轴语义归
/// R109/R4460 泄漏修正域，r5457 混排 gate 契约哨戒）。
pub(crate) fn viv_mixed_content_block_extent(
    root: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) {
    // env 读一次（热路径 walk 内不逐节点读 env，同 R5459 fill 惯例）。
    if std::env::var("ZW_VIV_MIXED_EXTENT").as_deref() == Ok("0") {
        return;
    }
    viv_mixed_extent_walk(root, doc, styles, inline_fonts);
}

fn viv_mixed_extent_walk(
    b: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) {
    let own_wm = b.writing_mode.clone();
    let own_id = b.node_id;
    for child in &mut b.children {
        viv_mixed_extent_child(child, doc, styles, inline_fonts, &own_wm, own_id);
        viv_mixed_extent_walk(child, doc, styles, inline_fonts);
    }
}

fn viv_mixed_extent_child(
    c: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    parent_wm: &WritingModeValue,
    parent_node_id: Option<NodeId>,
) {
    if !parent_wm.is_vertical_block_flow() || !c.writing_mode.is_vertical_block_flow() {
        return; // viv 域限定（同 R5459 fill 门）；纯 IFC 域归 R4445/R4469（5.5）。
    }
    // R109 inline-split 片段盒与宿主元素同 node_id（块子混排容器文本片段，float 嵌
    // 片段内）——其块轴语义归 R109/R4460 泄漏修正域，本臂 fire 其上将经级联改写宿主
    // 几何、破坏 R5457 混排容器 gate 契约（r5457 gate_excludes_float_with_inflow_sibling
    // 翻红实证）。真容器 node_id 恒异于父。
    if parent_node_id.is_some() && parent_node_id == c.node_id {
        return;
    }
    if c.is_multicol || c.is_absolute || c.is_fixed || !matches!(c.float, FloatValue::None) {
        return; // 脱流盒与 multicol 容器自身 shrink-to-fit，不补偿。
    }
    let Some(id) = c.node_id else {
        return;
    };
    let Some(s) = styles.get(&id) else {
        return;
    };
    if !matches!(s.display, DisplayValue::Block | DisplayValue::ListItem) || !matches!(s.height, LengthValue::Auto) {
        return;
    }
    // 物理宽 auto 限定（物理属性不换轴存储，style.width = 物理宽；逻辑 block-size 在
    // vertical 域亦落 style.width，apply.rs:184——auto 宽（含 content 关键字）才补偿，
    // 显式宽容器不越权）。min/max-width 钳制同 5.5 口径（em/rem 解析阶段已落 Px）。
    if !matches!(
        s.width,
        LengthValue::Auto | LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
    ) {
        return;
    }
    // 子树含 float 或含 abs/fixed 子：两形态 taffy 交换帧都不给 viv 容器自身列宽贡献
    //（float = R4428 viv float 排除域；abs = 交换帧 absolute sizing 域，R5455 家族）。
    // reftest 双臂自洽（DC-14）要求驱动案双臂同步归位——002 test 臂（float）与 ref 臂
    //（abs + inline span）同塌 16，须同补偿；纯文本容器（V1，无 float/abs）taffy 语义
    // 已对（56），不触碰（避免 R4445 记录的 measure-vs-taffy 分歧翻红域）。
    let has_oof_child = c.children.iter().any(|ch| ch.is_absolute || ch.is_fixed);
    if !viv_subtree_has_float(c) && !has_oof_child {
        return;
    }
    // 混合内容域：流内子仅 float。有 inline 级/块级元素子时 taffy/5.5 语义自洽，
    // 且自身列宽须原子注入对齐（R4469），不在此域。
    let has_in_flow_element_child = c
        .children
        .iter()
        .any(|ch| !ch.is_absolute && !ch.is_fixed && matches!(ch.float, FloatValue::None));
    if has_in_flow_element_child {
        return;
    }
    // 列断深度 = content_height：R5459 fill 后 auto 高容器已 fill 可信；仍塌 0/inf
    //（fill 门未 fire 的既有 ≥ 域）则跳过，不按坏深度断列。
    let depth = c.content_height;
    if !depth.is_finite() || depth <= 0.5 {
        return;
    }
    // R4463 同源真实 IFC 测量：lines.len()/列宽与 paint 同源（同 resolver + measure）。
    // float 子由 collect_items 发 FloatAnchor（断行语义同 BlockBreak，无 strut）——
    // float 文本不入本容器列宽度量（CSS2 §9.5 脱流）。
    // R4398 竖排镜像：容器 white-space 旗标传播（pre/pre-line 的 `\n` 强制断列标记
    // 由 split 按此门产出，缺传则多行 pre 塌缩单列——与终局 stored IFC 同源 resolver）。
    let mut col_ctx = crate::inline::InlineFormattingContext::new(depth)
        .with_vertical(true)
        .with_vertical_rtl(matches!(c.writing_mode, WritingModeValue::VerticalRl))
        .with_preserve_whitespace(crate::inline_finalization::resolve_preserve_for_ifc_measure(Some(s)))
        .with_break_at_newline(crate::inline_finalization::resolve_break_at_newline_for_ifc_measure(
            Some(s),
        ))
        .with_vertical_central_baselines(crate::inline_finalization::collect_vertical_central_baselines(
            c, styles,
        ));
    col_ctx = crate::inline_finalization::configure_inline_fonts(col_ctx, inline_fonts, false);
    col_ctx.layout(doc, id, styles);
    if col_ctx.lines.is_empty() {
        return; // float-only 容器无行盒（chromium C 变体 extent=0），不补偿。
    }
    let block_extent = col_ctx.total_height();
    let frame = c.border_left + c.border_right + c.padding_left + c.padding_right;
    let (min_w, max_w) = match (&s.min_width, &s.max_width) {
        (LengthValue::Px(lo), LengthValue::Px(hi)) => (*lo as f32, *hi as f32),
        (LengthValue::Px(lo), _) => (*lo as f32, f32::MAX),
        (_, LengthValue::Px(hi)) => (0.0, *hi as f32),
        _ => (0.0, f32::MAX),
    };
    let new_width = (block_extent + frame).max(min_w).min(max_w);
    if !new_width.is_finite() || new_width <= c.width + 0.5 {
        return; // only-grow：塌宽域（16）grow 回 56；语义已对域不收缩。
    }
    let delta = new_width - c.width;
    c.width = new_width;
    c.content_width = block_extent;
    // 块流起始 = 右缘（vertical-rl）：width grow 左缘左移，块流位（taffy 右缘锚）保持；
    // vertical-lr 起始 = 左缘，右缘自由伸展，x 不动。
    if c.writing_mode == WritingModeValue::VerticalRl {
        c.x -= delta;
    }
}

/// R5462（CSS Writing Modes §7.1 orthogonal-auto × css-sizing-3 shrink-to-fit）：
/// vertical 父下的**块级**正交 htb 子 auto 物理宽按 §7.1 约束重解并重排内容。
///
/// 塌陷机制（sizing-orthog-htb-in-vrl-016 ✗20.95%，正交块级旧测量路径 FIXME 域，
/// R4437/R5456 收窄先例同债）：taffy 交换帧对块级正交子的测量闭包以**父当前收缩
/// 宽**（循环首趟值：cb 内容 60/20）当子行内约束 → 文本按父宽断行，子盒宽 = 断行
/// extent + frame（100 数塌 130 vs chromium 780，短文本塌 90）；块轴 extent 塌
/// ICB 高 fill（784 vs Σ 行高 130）。§7.1：正交盒 containing block 的行内尺寸
/// indefinite（width auto 链）时 constraint = ICB 行内尺寸，inline size =
/// min(max-content, max(min-content, constraint))。
///
/// gate（最小切片）：父 vertical + 子非 vertical（正交交换帧域）；子流内非
/// float/abs/fixed/multicol + display Block/ListItem（float 域 R1015/R5368、abs 域
/// R5461、inline-block 域 R4437 各有臂，不触）；子物理宽 Auto + height Auto（显式
/// 尺寸/content 关键字 FIXME）；父 style 宽 Auto（indefinite → ICB）或 Px
///（definite → min(父 content 宽, ICB)，R5463 扩展；%/关键字 FIXME）；子 DOM 无
/// 元素子（纯文本叶，inline 元素子域 R4469 口径 FIXME）。
///
/// action：available = constraint − 子 Px 水平 margin（auto/% 不计，FIXME；constraint
/// 按 gate：indefinite → ICB、Px definite → min(父 content 宽, ICB)）；stf =
/// min(max-content, max(min-content, available))（intrinsic_sizing 同源测量）；
/// 水平 IFC 以 stf 断行 → content_width = stf、width = stf + frame（min/max-width
/// 钳 5.5 口径），content_height = Σ 行高、height = Σ 行高 + frame（compute_final
/// 空容器守卫不回写非空盒高，须本 pass 落定；存储 IFC 于步 12 以新 content_width
/// 重排，paint use_stored 的 width_matches 经 inline_layout_width 存储时同步成立）。
/// 父 vertical-rl 块流起始 = 右缘：x 左移 delta 保块流位（**按父 WM** 判向——子恒
/// htb，R5460 viv 臂按自身 WM 的判法在本域恒假）；父 vertical-lr 起始 = 左缘，x 不动。
/// 父祖先链宽度不回写（body/html 无边框背景零可见像素，与 R5460 html root sizing 链
/// 同账）；%/关键字 CB/inline 元素子/content 关键字域 FIXME 有驱动案再收。
/// kill-switch `ZW_ORTHO_BLOCK_STF=0`。
pub(crate) fn orthog_block_inline_axis_stf(
    root: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    viewport_width: f32,
) {
    // env 读一次（热路径 walk 内不逐节点读 env，同 R5459/R5460 惯例）。
    if std::env::var("ZW_ORTHO_BLOCK_STF").as_deref() == Ok("0") {
        return;
    }
    orthog_block_stf_walk(root, doc, styles, inline_fonts, viewport_width, false);
}

fn orthog_block_stf_walk(
    b: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    viewport_width: f32,
    ancestor_vertical: bool,
) {
    let in_vertical = ancestor_vertical || b.writing_mode.is_vertical_block_flow();
    let parent_node_id = b.node_id;
    for child in &mut b.children {
        if in_vertical {
            orthog_block_stf_child(
                child,
                doc,
                styles,
                inline_fonts,
                viewport_width,
                parent_node_id,
                (b.content_width, b.content_height),
            );
        }
        orthog_block_stf_walk(child, doc, styles, inline_fonts, viewport_width, in_vertical);
    }
}

fn orthog_block_stf_child(
    c: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    viewport_width: f32,
    parent_node_id: Option<NodeId>,
    parent_content: (f32, f32),
) {
    use zero_css_parser::values::LengthValue;
    if c.writing_mode.is_vertical_block_flow() {
        return; // viv 域归 R4431/R5459/R5460（§7.3 fit-content 面）。
    }
    if c.is_absolute || c.is_fixed || c.is_multicol || !matches!(c.float, FloatValue::None) {
        return; // 脱流域：float R1015/R5368、abs R5461 各有臂。
    }
    let Some(id) = c.node_id else {
        return;
    };
    let Some(s) = styles.get(&id) else {
        return;
    };
    if !matches!(s.display, DisplayValue::Block | DisplayValue::ListItem) {
        return;
    }
    // 物理宽/高均 auto（物理属性不换轴存储，style.width = 物理宽）。
    if !matches!(s.width, LengthValue::Auto) || !matches!(s.height, LengthValue::Auto) {
        return;
    }
    // §7.1 orthogonal-auto：constraint = min(available, ICB)。父 style 宽 auto =
    // CB 行内尺寸 indefinite → available = ICB；父 Px = definite → available =
    // 父 content box 宽（物理水平 = 父块方向 extent，taffy 已解 definite，探针证
    // cw 可信；sizing-orthog-htb-in-vrl-007..012 批次域）；%/关键字域 FIXME。匿名父
    //（无 node_id）保守跳过。
    let Some(ps) = parent_node_id.and_then(|pid| styles.get(&pid)) else {
        return;
    };
    let (parent_content_width, parent_content_height) = parent_content;
    let constraint_border = match &ps.width {
        LengthValue::Auto => viewport_width,
        LengthValue::Px(_) => parent_content_width.min(viewport_width),
        _ => return,
    };
    // 纯文本叶（DOM 无元素子；inline 元素子域 R4469 口径 FIXME）。
    if doc
        .child_nodes(id)
        .iter()
        .any(|&cid| matches!(doc.get(cid).map(|n| &n.kind), Some(zero_dom::NodeKind::Element(_))))
    {
        return;
    }
    // shrink-to-fit：约束落 **border-box**（WPT ref 臂 width:100vw + box-sizing:
    // border-box 定谳：正交盒 border-box = 视口宽）——available 先扣自身 frame 再与
    // content 基 intrinsic 比较：available_border = 约束 − 水平 margin。
    // R5471（css-writing-modes-3 #dimension-mapping + CSS2 §8.3）：margin % 基 =
    // **CB 行内尺寸**（逻辑）——物理 ml/mr 是 htb 子的行内轴 margin，CB htb 时基 =
    // 物理 content 宽、CB vertical 时基 = 物理 content 高（R4465 §7.2 同口径；
    // sizing-orthogonal-percentage-margin 全族 margin:10% 实证：004 容器 vrl
    // height:200 → ml/mr 20，007/008 容器 height:500 → 50）。Px 同旧；auto/其他 → 0。
    let pct_base = if ps.writing_mode.is_vertical_block_flow() {
        parent_content_height
    } else {
        parent_content_width
    };
    let resolve_margin_against_cb_inline = |value: &LengthValue, base: f32| -> f32 {
        match value {
            LengthValue::Px(v) => *v as f32,
            LengthValue::Percentage(f) => (f / 100.0 * base as f64) as f32,
            _ => 0.0,
        }
    };
    let margin_left = resolve_margin_against_cb_inline(&s.margin_left, pct_base);
    let margin_right = resolve_margin_against_cb_inline(&s.margin_right, pct_base);
    let frame_h = c.border_left + c.border_right + c.padding_left + c.padding_right;
    let available_border = constraint_border - margin_left - margin_right;
    if !available_border.is_finite() || available_border <= 0.0 {
        return;
    }
    let available = (available_border - frame_h).max(0.0);
    if available <= 0.0 {
        return;
    }
    // intrinsic_sizing 返回 **border-box 基**（inner + 自身 frame，R5368 口径——float
    // shrink-to-fit 等消费方按外宽贡献消费）；本公式以 content 基与 available（已扣
    // frame）比较，调用点剥 frame_h 防 frame 双计（R5463 判别矩阵定谳：SHORT 域
    // maxc 202 含 border 6，双计曾致 w=208 应 202）。
    let minc = (crate::intrinsic_sizing::block_min_content_width(c, doc, styles) - frame_h).max(0.0);
    let maxc = (crate::intrinsic_sizing::block_max_content_width(c, doc, styles) - frame_h).max(0.0);
    if !maxc.is_finite() || maxc <= 0.0 || !minc.is_finite() {
        return;
    }
    // stf = min(max-content, max(min-content, available))——内容基 intrinsic 与
    // available 同为 content 基（frame 已扣，回加见 new_width）。
    let stf_content = maxc.min(minc.max(available)).max(0.0);
    if !stf_content.is_finite() || stf_content <= 0.0 {
        return;
    }
    // 水平 IFC 以 stf 断行（R5461 同构：自身 htb → with_vertical(false)）。
    let mut ctx = crate::inline::InlineFormattingContext::new(stf_content).with_vertical(false);
    ctx = crate::inline_finalization::configure_inline_fonts(ctx, inline_fonts, false);
    ctx.layout(doc, id, styles);
    if ctx.lines.is_empty() {
        return; // 无行盒（空内容），不越权。
    }
    let block_extent = ctx.total_height();
    let frame_v = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
    // min/max-width Px 钳（5.5 口径，em/rem 解析阶段已落 Px）。
    let (min_w, max_w) = match (&s.min_width, &s.max_width) {
        (LengthValue::Px(lo), LengthValue::Px(hi)) => (*lo as f32, *hi as f32),
        (LengthValue::Px(lo), _) => (*lo as f32, f32::MAX),
        (_, LengthValue::Px(hi)) => (0.0, *hi as f32),
        _ => (0.0, f32::MAX),
    };
    let new_width = (stf_content + frame_h).max(min_w).min(max_w);
    let new_height = block_extent + frame_v;
    if !new_width.is_finite() || !new_height.is_finite() {
        return;
    }
    let width_changed = (new_width - c.width).abs() > 0.5;
    let height_changed = (new_height - c.height).abs() > 0.5;
    if !width_changed && !height_changed {
        return; // 语义已对域零扰动。
    }
    if width_changed {
        let delta = new_width - c.width;
        c.width = new_width;
        c.content_width = stf_content;
        // 块流起始按**父 WM** 判向（子恒 htb）：父 vertical-rl 起始 = 右缘，x 左移
        // delta 保块流位；vertical-lr 起始 = 左缘，x 不动。
        if ps.writing_mode == zero_style_system::WritingModeValue::VerticalRl {
            c.x -= delta;
        }
    }
    if height_changed {
        // compute_final 空容器守卫不回写非空盒高（inline_finalization:2512），块轴
        // extent 须本 pass 落定；存储 IFC（步 12）以新 content_width 重排后 Σ 行高
        // 与此处一致。
        c.height = new_height;
        c.content_height = block_extent;
    }
}

/// R5467 缺陷 2（CSS Writing Modes §7.1 orthogonal flows 反向域 vrl-in-htb）：
/// 水平父下的块级竖排子 auto 物理宽 = 自身 IFC Σ 列宽（行数 × 行高）。
///
/// R5467 缺陷 2⁶ 原子行内子探针（子树递归）：原子盒可藏在 inline 载体（span）内
/// ——R5467 缺陷 2⁷ 修复后 span 包裹的 img/inline-block 经 R1576 递归入 IFC，其
/// LayoutBox 是容器盒的**孙子**，直接子探针漏检致高写不触发（vspan-img h 停留 50
/// 转置伪影，2026-12-04 实证）。脱流盒（abs/fixed/float）不构成原子行内证（同臂
/// 内联探针口径）。inline-block 级 display 或 replaced 元素（R4489 表）均计。
fn subtree_has_atomic_inline_box(
    c: &LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> bool {
    for ch in &c.children {
        if ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None) {
            continue;
        }
        if let Some(nid) = ch.node_id {
            let atomic = styles.get(&nid).is_some_and(|st| {
                matches!(
                    st.display,
                    DisplayValue::InlineBlock
                        | DisplayValue::InlineFlex
                        | DisplayValue::InlineGrid
                        | DisplayValue::InlineTable
                )
            }) || crate::inline_block_split::is_replaced_element(&nid, doc);
            if atomic {
                return true;
            }
        }
        if subtree_has_atomic_inline_box(ch, doc, styles) {
            return true;
        }
    }
    false
}

/// 塌陷机制（chrome headless oracle 三角定谳，2026-12-04）：正交交换帧对**反向**
/// 边（父 htb → 子 vertical）无测量臂——11.11 viv 臂 gate 限定父 vertical、11.12
/// stf 臂只 fire 竖排父下的 htb 子，竖排 p 物理宽停留 taffy 塌值 0。oracle 实测：
/// 单行 "Sentence&nbsp;before." p w=20 h=106.609（行高 1.25×16=20）、三行 <br>
/// 分行 p w=60 h=41.312＝Σ 列宽模型；cell x=0 | p x=0 dx=0＝块流起始贴左无锚整。
///
/// gate（最小切片，viv 口径镜像）：父非 vertical + 子 vertical（反向正交边）；
/// 子流内非 float/abs/fixed/multicol + display Block/ListItem + 物理宽 Auto/
/// min-content/max-content/fit-content(L)（挂账⑤：块轴关键字 = 内容 extent
/// 双向写——关键字域 arm 外无恢复路径，taffy 塌值 0 直通终局，oracle 实证块轴
/// fit-content arg 无钳语义；显式宽/stretch FIXME）；
/// 子盒树无流内元素子（纯
/// inline 内容；inline 元素子域 R4469 口径 FIXME）；列断深度 = 自身 content_height
///（compute_final 后可信，塌 0/inf 跳过）。
///
/// action：自身 IFC（with_vertical(true)）以 content_height 为列断深度重测 →
/// width = Σ 列宽 + frame（min/max-width Px 钳同 viv 口径）；only-grow 守卫
///（塌 0 域 grow 回真值；语义已对域不收缩）。x 不锚整（oracle dx=0）。intrinsic
/// 贡献层（表列/shrink-to-fit 喂给）FIXME 另账。kill-switch
/// `ZW_ORTHO_REVERSE_EXTENT=0`。
pub(crate) fn orthog_reverse_block_extent(
    root: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    icb_inline: f32,
    unconstrained: &mut HashSet<NodeId>,
) {
    if std::env::var("ZW_ORTHO_REVERSE_EXTENT").as_deref() == Ok("0") {
        return;
    }
    orthog_reverse_extent_walk(root, doc, styles, inline_fonts, None, icb_inline, unconstrained);
}

/// 刀⑨：正交子行内轴可用空间（css-writing-modes-3 §7.3.1/§7.3.2 orthogonal-auto）。
/// CB（父）块尺寸 definite 即其值本体（stretch-fit 用 CB 值，**无 ICB 钳**——
/// 021 large-parent 720 → 630 直通）；indefinite 走 fallback 三取最小：① CB
/// inner max（fixed）被 inner min（fixed）地板、② 最近祖先 scrollport 内高
///（fixed）或其 min/max 钳 ICB 基（capped/floored 子句，022 article 形）、
/// ③ ICB 行内尺寸。
#[derive(Clone, Copy)]
enum OrthoInlineAvail {
    /// CB 块尺寸 definite（style height 定值 → used content 高，已含 min/max 钳）。
    Definite(f32),
    /// CB indefinite → fallback 候选集。
    Fallback {
        cb_min: Option<f32>,
        cb_max: Option<f32>,
        scroll: Option<OrthoScrollAvail>,
    },
}

/// 刀⑨：祖先 scrollport 行内轴约束（css-overflow-3 §2.1 非 visible 即 scroll
/// 容器；最近祖先胜——外层 scrollport 被内层覆盖）。
#[derive(Clone, Copy)]
enum OrthoScrollAvail {
    /// scrollport 内高 fixed（style height 定值 → used content 高）。
    Fixed(f32),
    /// scrollport 内高 indefinite——其 inner max/min（fixed）钳 ICB 基
    ///（§7.3.1 capped/floored 子句）。
    Clamped { min: Option<f32>, max: Option<f32> },
}

fn ortho_px_len(v: &LengthValue) -> Option<f32> {
    match v {
        LengthValue::Px(x) if x.is_finite() => Some(*x as f32),
        _ => None,
    }
}

/// fallback 三取最小（Definite 直通）。None 候选不计入；③ ICB 恒在。
fn ortho_inline_avail_value(avail: OrthoInlineAvail, icb_inline: f32) -> Option<f32> {
    match avail {
        OrthoInlineAvail::Definite(v) => Some(v),
        OrthoInlineAvail::Fallback { cb_min, cb_max, scroll } => {
            let mut best = icb_inline;
            // ① CB inner max 被 inner min 地板（§7.3.1 floored-by；min 胜 max 同
            // CSS2 §10.7 用值律）。
            match (cb_max, cb_min) {
                (Some(mx), mn) => best = best.min(mx.max(mn.unwrap_or(0.0))),
                (None, Some(mn)) => best = best.min(mn),
                (None, None) => {}
            }
            // ② 最近祖先 scrollport：fixed 即其值；indefinite 用 min/max 钳 ICB 基。
            match scroll {
                Some(OrthoScrollAvail::Fixed(v)) => best = best.min(v),
                Some(OrthoScrollAvail::Clamped { min, max }) => {
                    let base = match max {
                        Some(mx) => icb_inline.min(mx).max(min.unwrap_or(0.0)),
                        None => icb_inline.max(min.unwrap_or(0.0)),
                    };
                    best = best.min(base);
                }
                None => {}
            }
            Some(best)
        }
    }
}

/// 刀⑨ kill-switch（`ZW_ORTHO_INLINE_CLAMP=0` 关闭）。OnceLock 纪律同
/// [`ortho_vfix_enabled`]。
fn ortho_inline_clamp_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_ORTHO_INLINE_CLAMP").as_deref() != Ok("0"))
}

/// R5467 缺陷 2¹⁶（css-writing-modes-3 §7.1 viv × CSS2 §10.6.2，2026-12-05
/// chrome oracle 定谳 /tmp/zw-oracle216/）：vertical-in-vertical 容器行内轴
/// extent 塌 ICB——探针 n1：vrl→vrl→单叶 30×20 → inner 高 800（行内轴 junk
/// 直通），外层 reverse 臂（2¹⁰）读 800 直通＝2¹⁰ 时代 FIXME「外层 extent 读
/// 内层未矫盒高」精确命中。病理＝layout-time sizing 单子门不开（R5498 只给
/// postprocess 传：自顶向下 Σ 子预解 junk；本函数 walk :556 注记）＋postprocess
/// width-set 无 taffy 重跑不补高；双叶域（n2 50×40）layout-time width-set 顺带
/// 已对。oracle：n1 P/IN 30×20、nmb P/IN 30×30（2¹⁴ fold 透传）、n2 50×40。
///
/// action：bottom-up 递归（子先矫、父层读已矫值）对 viv 域容器写 extent 高
/// =max(子 y+h+mb) fold + frame_v（2¹⁰/2¹⁴ 同口径；已对域恒等零扰动——n2 案
/// 恒等写守卫）。门 = height Auto + !contain（块子分支切片同 2¹⁰，无 inline-
/// level 子）；块轴宽不触（Σ 链 layout-time/postprocess 既有臂已对）。调用点须
/// 在 orthog_reverse_block_extent 之前（外层 reverse extent 读已矫内层）。
/// kill-switch `ZW_VIV_EXTENT=0`。
pub(crate) fn orthog_viv_block_extent(
    root: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    root_frame_wm: &WritingModeValue,
) {
    if std::env::var("ZW_VIV_EXTENT").as_deref() == Ok("0") {
        return;
    }
    // R4453：根盒有效帧 = root_frame_wm，under_boundary=false 起步（同 mixed walk）。
    orthog_viv_extent_walk(root, doc, styles, inline_fonts, false, root_frame_wm, false, true);
}

#[allow(clippy::too_many_arguments)] // R4453 边界标志下穿（root_frame_wm/under_boundary/is_root）
fn orthog_viv_extent_walk(
    b: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    ancestor_vertical: bool,
    root_frame_wm: &WritingModeValue,
    under_boundary: bool,
    is_root: bool,
) {
    let in_vertical = ancestor_vertical || b.writing_mode.is_vertical_block_flow();
    // R4453：帧域信源——根盒取 root_frame_wm（principal 传播后 ICB 帧），非根取
    // 自身盒 wm（2¹⁶ 域以盒 wm 判 vertical，既有口径维持）。
    let own_frame_v = if is_root {
        root_frame_wm.is_vertical_block_flow()
    } else {
        b.writing_mode.is_vertical_block_flow()
    };
    for child in &mut b.children {
        // bottom-up：先子孙后本盒（父 extent 读子须子已矫——与 reverse walk
        // top-down 语义不同源，独立 walk 不共状态）。
        let child_style_v = child
            .node_id
            .and_then(|id| styles.get(&id))
            .map(|s| s.writing_mode.is_vertical_block_flow())
            .unwrap_or(child.writing_mode.is_vertical_block_flow());
        let child_under_boundary = under_boundary || (!own_frame_v && child_style_v);
        orthog_viv_extent_walk(
            child,
            doc,
            styles,
            inline_fonts,
            in_vertical,
            root_frame_wm,
            child_under_boundary,
            false,
        );
    }
    // R4453：fold 只服务正交边界链——ICB 根链 chrome auto 容器 fill ICB 行内
    // extent（C12：小 definite 子 100 下 outer 仍 fill 437/600，fold 收缩 100
    // 翻红），边界链 taffy 行内 extent 塌 ICB junk 仍须 fold 矫（n1 形钉）。
    if ancestor_vertical && b.writing_mode.is_vertical_block_flow() && under_boundary {
        orthog_viv_extent_child(b, doc, styles, inline_fonts);
    }
}

fn orthog_viv_extent_child(
    c: &mut LayoutBox,
    _doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    _inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) {
    use zero_css_parser::values::LengthValue;
    if c.is_absolute || c.is_fixed || c.is_multicol || !matches!(c.float, FloatValue::None) {
        return; // 脱流盒与 multicol 容器自身 shrink-to-fit，不补偿。
    }
    let Some(id) = c.node_id else {
        return;
    };
    let Some(s) = styles.get(&id) else {
        return;
    };
    if !matches!(s.display, DisplayValue::Block | DisplayValue::ListItem) {
        return;
    }
    // height Auto + containment 抑制（2¹⁰ 块子分支同门切片）；无 inline-level 子
    //（混排/原子 inline 域 bail——2⁶/IFC 重测各域，读盒会吃到转置/伪影值）。
    if !matches!(s.height, LengthValue::Auto) || s.contain.has_inline_size() || s.contain.has_size() {
        return;
    }
    let has_inline_level_child = c.children.iter().any(|ch| {
        if ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None) {
            return false;
        }
        ch.node_id.and_then(|nid| styles.get(&nid)).is_some_and(|st| {
            matches!(
                st.display,
                DisplayValue::Inline
                    | DisplayValue::InlineBlock
                    | DisplayValue::InlineFlex
                    | DisplayValue::InlineGrid
                    | DisplayValue::InlineTable
            )
        })
    });
    if has_inline_level_child {
        return;
    }
    let extent = c
        .children
        .iter()
        .filter(|ch| !(ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None)))
        .map(|ch| ch.y + ch.height + ch.margin_bottom)
        .fold(0.0_f32, f32::max);
    if extent.is_finite() && extent > 0.5 {
        let frame_v = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
        let (min_h, max_h) = match (&s.min_height, &s.max_height) {
            (LengthValue::Px(lo), LengthValue::Px(hi)) => (*lo as f32, *hi as f32),
            (LengthValue::Px(lo), _) => (*lo as f32, f32::MAX),
            (_, LengthValue::Px(hi)) => (0.0, *hi as f32),
            _ => (0.0, f32::MAX),
        };
        let new_height = (extent + frame_v).max(min_h).min(max_h);
        if (new_height - c.height).abs() > 0.5 {
            c.height = new_height;
            c.content_height = extent;
        }
    }
}

/// k38458：flex/grid item 豁免 viv 叶 quirk 域（域 A/B）kill-switch——`=0` 逐字
/// 节还原「item 入叶域」旧行为（census A/B 用；default-on，单读不逐节点常读）。
fn k38458_flex_item_viv_exempt_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_K38458_FLEX_ITEM_VIV_EXEMPT").as_deref() != Ok("0"))
}

/// R5467 缺陷 2¹⁷（css-writing-modes-3 §7.1，2026-12-05 chrome oracle 定谳
/// /tmp/zw-oracle217/）：viv 叶容器行内轴 extent 塌 ICB＋reverse 域容器行内轴
/// extent 直通。writing-mode 为 CSS 继承属性——竖排容器内未显式声明的子块
/// style wm 恒随父（vrl），本域实质＝viv 域叶容器（DBG217 walk 实证：探针
/// HTML 无显式 htb，d style wm=vrl 继承）。oracle 十案：纯文本 auto 叶塌 0
///（m2/m5 稳定 0，virtual-time 复核；min-height 钳生效 m6 20×20）；span 元素
/// 子时内容行盒撑高（m8 20×29.33，IFC 深度域）；显式 height 直通（m4/m7/m10）；
/// 显式 htb 子 shrink-to-fit 恒等（m9 96×20，上游已对）。病理＝2¹⁶ viv fold
/// extent>0.5 门对叶容器（fold=0）不写，taffy 交换帧 fill 值（m2 文本 taffy
/// 800×20）物理直通 20×800；postprocess 全 kill 定谳非臂写坏、文本子 measure
/// 返 line_height 排除 measure 源。
///
/// action（bottom-up 递归，子先矫、父层 fold 读已矫值；域判定信源＝style
/// writing_mode——盒 writing_mode 在竖排父下被下游写成父轴，不可作判据）：
/// 域 A＝parent vertical ∧ own style vrl ∧ 纯流内无块子 ∧ 无 inline-level 元素
/// 子：height Auto → 盒高置 0 再 min/max_height Px 钳（chrome auto 塌 0 语义；
/// FIXME：spec §7.1 orthogonal auto block-size 应 content-based，chrome 实测
/// 塌 0——兼容性刀追 oracle，spec 债挂账）。多块兄弟重排域 FIXME。
/// 域 B（2¹⁸）＝同域含流内 inline-level 元素子（span 扁平 run）：同源 IFC 无约束
/// 重测双写（m8 chrome 20×29.33 内容行盒撑高，与裸文本塌 0 分域）。
/// 域 C（2¹⁸）＝同域 definite height Px＋width Auto：单列宽 heal（m7 chrome
/// 20×20——显式 height 不作列断深度；ZW 测量闭包吃 known height 逐字断列 Σ360）。
/// 有块子容器归 2¹⁶ viv fold，零重叠。
/// 域 2＝parent htb ∧ own style vertical（12.0b reverse 臂同对象行内轴面补齐）：
/// 有流内 Block/ListItem 子容器 height Auto → extent=max(子 y+h+mb) fold＋
/// frame_v 双向写（0 合法——m2 p 矫 800→0、m6 p 钳 20；含文本无块子容器 bail
/// 归 IFC 列深臂不触）。调用序须在 orthog_viv_block_extent（2¹⁶）之后——域 2
/// fold 读内层 viv 已矫高；orthog_reverse_block_extent（12.0b）之前——reverse
/// 只写块轴宽不相交。kill-switch `ZW_MIXED_EXTENT=0`。
pub(crate) fn orthog_mixed_block_extent(
    root: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    viv_leaves: &mut HashSet<NodeId>,
    root_frame_wm: &WritingModeValue,
) {
    if std::env::var("ZW_MIXED_EXTENT").as_deref() == Ok("0") {
        return;
    }
    // R4453：根盒有效帧 = root_frame_wm（principal 传播 / R5498 根帧转置后的
    // ICB 帧）；under_boundary=false 起步（根不可能挂在正交边界下）。
    orthog_mixed_extent_walk(
        root,
        doc,
        styles,
        inline_fonts,
        None,
        false,
        viv_leaves,
        root_frame_wm,
        false,
    );
}

#[allow(clippy::too_many_arguments)] // R4453 边界标志下穿（root_frame_wm/under_boundary）
fn orthog_mixed_extent_walk(
    b: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    parent_style: Option<&ComputedStyle>,
    ancestor_float: bool,
    viv_leaves: &mut HashSet<NodeId>,
    root_frame_wm: &WritingModeValue,
    under_boundary: bool,
) {
    // 域判定信源＝style writing_mode（真值）；盒 writing_mode 在竖排父下被下游
    // 写成父轴（DBG217 实证：htb 子盒 wm=vrl 继承），不可作混排域判据。
    let own_style = b.node_id.and_then(|id| styles.get(&id));
    let own_style_wm = own_style
        .map(|s| s.writing_mode.clone())
        .unwrap_or_else(|| b.writing_mode.clone());
    let own_float = !matches!(b.float, FloatValue::None);
    let in_float = ancestor_float || own_float;
    // R4453：本盒有效帧域——根盒（parent_style None）取 root_frame_wm（principal
    // 传播后 ICB 帧），非根取自身 style wm；正交边界 = 帧 htb ∧ 子 style vertical。
    // style 为信源（盒 wm 在竖排父下被下游写成父轴，见上方注）。
    let own_frame_v = if parent_style.is_none() {
        root_frame_wm.is_vertical_block_flow()
    } else {
        own_style_wm.is_vertical_block_flow()
    };
    for child in &mut b.children {
        // bottom-up：先子孙后本盒（域 2 fold 读子须子已矫——域 A 置 0 在子层）。
        let child_style_v = child
            .node_id
            .and_then(|id| styles.get(&id))
            .map(|s| s.writing_mode.is_vertical_block_flow())
            .unwrap_or_else(|| child.writing_mode.is_vertical_block_flow());
        let child_under_boundary = under_boundary || (!own_frame_v && child_style_v);
        orthog_mixed_extent_walk(
            child,
            doc,
            styles,
            inline_fonts,
            own_style,
            in_float,
            viv_leaves,
            root_frame_wm,
            child_under_boundary,
        );
    }
    let Some(pstyle) = parent_style else {
        return;
    };
    let pwm_v = pstyle.writing_mode.is_vertical_block_flow();
    // css-flexbox-1 §9.4（css-grid-1 §11.5 同理）：flex/grid item 尺寸由容器布局裁
    // 决——域 2 与 viv 叶域共用的 item 豁免门（两处消费，见下）。
    let parent_flex_grid = parent_style.is_some_and(|p| {
        matches!(
            p.display,
            DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
        )
    });
    if pwm_v {
        if own_style_wm.is_vertical_block_flow() {
            // viv 叶三域分派（oracle m1-m10 /tmp/zw-oracle217/）：父 height
            // definite→子 fill 域 bail（s24 li：chrome 父 definite 400 下 li fill
            // 400 非 0）；float 子树 bail（r1964：chrome float 域 auto 高=fit-content
            // IFC 深 179.5 非 0，塌 0 域语义仅普通流）。叶内按**自身**高分派
            //（DBG218 实证：分派键误用父高时 m7 落域 A 面被门静默拒）：有块子
            // 容器归 2¹⁶ viv fold 零重叠；流内 inline-level 元素子（span 扁平
            // run）→ 域 B IFC 深度 heal（m8 chrome 20×29.33 撑高非塌 0）；
            // definite height Px 叶 → 域 C 单列宽 heal（m7 chrome 20×20）；裸
            // 文本 auto 叶维持域 A 塌 0（m2/m5/m6）。
            let parent_h_auto = matches!(pstyle.height, LengthValue::Auto);
            if parent_h_auto && !in_float {
                // R4453（chrome oracle /tmp/zw-p4443/oracle4453/，2026-12-05）：域
                // A/B/C 是**正交边界链**（htb 祖先下的 vertical 子树——oracle
                // m1-m10 全形）的 chrome quirk 域；ICB 根链（principal 传播/html
                // 显式 vertical，无 htb→vertical 边界）chrome 走 fill 正常语义：
                // C1/C6/C8 纯文本叶 fill ICB 行内 extent（视口高，内容无关）、
                // C10 span 叶 fill、C11 definite 叶按列断折行（72=4 列 vs 域 C 单
                // 列 20）、C12 auto 容器 fill；边界塌 0 仅 C3（m2 复测）复现。
                // under_boundary 门下三臂照旧（m2 形钉 r5467_orthog_viv_leaf_*），
                // ICB 根链整域 bail——viv_leaves（2¹⁹ paint 无约束集）随臂同门
                // 不入，ICB 叶 paint 列断深度 = fill 后 content_height 正常折行。
                if under_boundary {
                    let own_h_auto = own_style.is_some_and(|s| matches!(s.height, LengthValue::Auto));
                    if own_h_auto {
                        if parent_flex_grid && k38458_flex_item_viv_exempt_enabled() {
                            // css-flexbox-1 §9.4：flex/grid item 的 auto 交叉尺寸由容器
                            // 布局解析（§9.4 stretch/对齐），viv 叶 quirk 域（裸文本 auto
                            // 叶塌 0）不适用——oracle m1-m10 面是块容器子；竖排 flex 根
                            // item 的 taffy stretch 值被域 A 塌 0 实证
                            //（k38458 multiline-align-self 21-24/29-32/37-40/45-48 16F）。
                            // 域 2 的 parent_flex_grid 门同构（下方 else-if）。
                        } else if orthog_mixed_has_block_child(b, styles) {
                            // 2¹⁶ viv fold 域，零重叠。
                        } else if orthog_mixed_has_inline_level_child(b, styles) {
                            orthog_mixed_viv_leaf_inline_extent(b, doc, styles, inline_fonts, viv_leaves);
                        } else {
                            orthog_mixed_viv_leaf_auto_extent(b, styles, viv_leaves);
                        }
                    } else {
                        orthog_mixed_viv_leaf_column_width(b, doc, styles, inline_fonts, viv_leaves);
                    }
                }
            }
        }
        // own style htb（显式 horizontal-tb 子，m9/m10）＝真混排域：m10 显式尺寸
        // 恒等、m9 auto 高上游已对（shrink-to-fit 96×20）恒等 no-op。
    } else if own_style_wm.is_vertical_block_flow() {
        // css-flexbox-1 §9.4：htb 容器内 vrl item 的物理高＝交叉轴，align-items:stretch
        // （默认）自 definite 容器高取得 definite 交叉尺寸；css-grid 同理。item 尺寸由
        // 容器布局裁决，orthog_mixed_vrl_container_extent 的内容基 extent 重算不得覆写
        // ——否则 stretch 的 definite 高被空内容基塌 0
        //（wpt css-flexbox flex-item-min/max-width-min-content）。
        if !parent_flex_grid {
            orthog_mixed_vrl_container_extent(b, styles);
        }
    }
}

/// 两域共享门切片（2¹⁶ viv_child 同构）：非脱流/multicol、display Block/ListItem、
/// height Auto + containment 抑制、无流内 inline-level 元素子（m8 span 域 bail）。
fn orthog_mixed_gate<'a>(c: &LayoutBox, styles: &'a HashMap<NodeId, ComputedStyle>) -> Option<&'a ComputedStyle> {
    if c.is_absolute || c.is_fixed || c.is_multicol || !matches!(c.float, FloatValue::None) {
        return None;
    }
    let id = c.node_id?;
    let s = styles.get(&id)?;
    if !matches!(s.display, DisplayValue::Block | DisplayValue::ListItem) {
        return None;
    }
    if !matches!(s.height, LengthValue::Auto) || s.contain.has_inline_size() || s.contain.has_size() {
        return None;
    }
    let has_inline_level_child = c.children.iter().any(|ch| {
        if ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None) {
            return false;
        }
        ch.node_id.and_then(|nid| styles.get(&nid)).is_some_and(|st| {
            matches!(
                st.display,
                DisplayValue::Inline
                    | DisplayValue::InlineBlock
                    | DisplayValue::InlineFlex
                    | DisplayValue::InlineGrid
                    | DisplayValue::InlineTable
            )
        })
    });
    if has_inline_level_child {
        return None;
    }
    Some(s)
}

/// 域 A：viv 叶容器（parent vertical ∧ own style vrl ∧ 纯流内无块子 ∧ 无
/// inline-level 元素子）height Auto → 盒高置 0（chrome m2/m5 纯文本 auto 塌 0，
/// min/max_height Px 钳生效 m6 20×20）再钳。span/inline 元素子域归 2¹⁸ 域 B
///（m8 chrome 29.33 内容行盒撑高非塌 0）。有块子容器归 2¹⁶ viv fold。
fn orthog_mixed_viv_leaf_auto_extent(
    c: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    viv_leaves: &mut HashSet<NodeId>,
) {
    use zero_css_parser::values::LengthValue;
    let Some(s) = orthog_mixed_gate(c, styles) else {
        return;
    };
    if !s.writing_mode.is_vertical_block_flow() {
        return; // viv 叶域限定：style 判 own vrl（盒 wm 在竖排父下不可信）
    }
    let has_block_child = c.children.iter().any(|ch| {
        !(ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None))
            && ch
                .node_id
                .and_then(|nid| styles.get(&nid))
                .is_some_and(|st| matches!(st.display, DisplayValue::Block | DisplayValue::ListItem))
    });
    if has_block_child {
        return; // 有块子容器归 2¹⁶ viv fold 域，不重叠
    }
    // 2¹⁹：门全过＝oracle 域内 viv 叶，标记 paint IFC 列断深度不约束（chrome
    // 裸文本 auto 叶塌 0 但字形单列纵溢；ZW depth-0 重跑逐字断列横排 junk）。
    if let Some(id) = c.node_id {
        viv_leaves.insert(id);
    }
    let (min_h, max_h) = match (&s.min_height, &s.max_height) {
        (LengthValue::Px(lo), LengthValue::Px(hi)) => (*lo as f32, *hi as f32),
        (LengthValue::Px(lo), _) => (*lo as f32, f32::MAX),
        (_, LengthValue::Px(hi)) => (0.0, *hi as f32),
        _ => (0.0, f32::MAX),
    };
    let new_height = 0.0_f32.max(min_h).min(max_h);
    if (new_height - c.height).abs() > 0.5 {
        let frame_v = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
        c.height = new_height;
        c.content_height = (new_height - frame_v).max(0.0);
    }
}

/// 流内 Block/ListItem 元素子判定（匿名盒不入；2¹⁴/2¹⁶ 同构谓词抽立，域 B/C
/// 分派共用）。
fn orthog_mixed_has_block_child(c: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    c.children.iter().any(|ch| {
        !(ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None))
            && ch
                .node_id
                .and_then(|nid| styles.get(&nid))
                .is_some_and(|st| matches!(st.display, DisplayValue::Block | DisplayValue::ListItem))
    })
}

/// 流内 inline-level 元素子判定（Inline/InlineBlock/InlineFlex/InlineGrid/
/// InlineTable；脱流子不计——域 B 触发面）。
fn orthog_mixed_has_inline_level_child(c: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    c.children.iter().any(|ch| {
        !(ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None))
            && ch.node_id.and_then(|nid| styles.get(&nid)).is_some_and(|st| {
                matches!(
                    st.display,
                    DisplayValue::Inline
                        | DisplayValue::InlineBlock
                        | DisplayValue::InlineFlex
                        | DisplayValue::InlineGrid
                        | DisplayValue::InlineTable
                )
            })
    })
}

/// 域 B/C 共享测量源：viv 叶同源 IFC 无约束重测（2⁸ viv_span_heal INFINITY 单列
/// max-content 同口径：列断深度 = INFINITY 不折行）→ Some((Σ列宽, 行深))；
/// 无行盒（空内容）None 不越权。
fn orthog_mixed_viv_leaf_ifc_measure(
    c: &LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) -> Option<(f32, f32)> {
    let id = c.node_id?;
    let s = styles.get(&id)?;
    let central_baselines = crate::inline_finalization::collect_vertical_central_baselines(c, styles);
    let heal_ctx = crate::inline::InlineFormattingContext::new(f32::INFINITY)
        .with_vertical(true)
        .with_vertical_rtl(matches!(s.writing_mode, WritingModeValue::VerticalRl))
        // R4398 竖排镜像：容器 white-space 旗标传播（R4437/viv_span_heal 同口径）。
        .with_preserve_whitespace(crate::inline_finalization::resolve_preserve_for_ifc_measure(Some(s)))
        .with_break_at_newline(crate::inline_finalization::resolve_break_at_newline_for_ifc_measure(
            Some(s),
        ))
        .with_vertical_central_baselines(central_baselines);
    let mut heal_ctx = crate::inline_finalization::configure_inline_fonts(heal_ctx, inline_fonts, false);
    heal_ctx.layout(doc, id, styles);
    if heal_ctx.lines.is_empty() {
        return None;
    }
    let inline_extent = heal_ctx
        .all_fragments()
        .iter()
        .map(|f| f.y + f.height)
        .fold(0.0_f32, f32::max);
    Some((heal_ctx.total_height(), inline_extent))
}

/// 域 B（R5467 缺陷 2¹⁸，css-writing-modes-4 §7.1）：viv 叶容器含流内
/// inline-level 元素子（span 扁平 run 域）height/width Auto → 同源 IFC 无约束
/// 重测双写：宽 = Σ列宽+frame_h（单列 = line_height）、高 = 行深+frame_v。
/// chrome oracle 定谳（/tmp/zw-oracle218/ 变体）：m8 chrome 29.33 与内容无关
///——纯 latin "span" 同 29.33、纯 CJK "包裹文本" 塌 0（同裸文本域 A）＝viv
/// 叶 IFC strut quirk 域，无可跟随的 content-based oracle；ZW 取内容真值单列
/// 深度（同 2⁸ 字体度量族先例：矫真值、quirk 挂账），销 800 junk。s（span
/// 盒体行内盒定位）族挂账。
fn orthog_mixed_viv_leaf_inline_extent(
    c: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    viv_leaves: &mut HashSet<NodeId>,
) {
    use zero_css_parser::values::LengthValue;
    if c.is_absolute || c.is_fixed || c.is_multicol || !matches!(c.float, FloatValue::None) {
        return;
    }
    let Some(id) = c.node_id else {
        return;
    };
    let Some(s) = styles.get(&id) else {
        return;
    };
    if !matches!(s.display, DisplayValue::Block | DisplayValue::ListItem) {
        return;
    }
    if !matches!(s.height, LengthValue::Auto)
        || !matches!(s.width, LengthValue::Auto)
        || s.contain.has_inline_size()
        || s.contain.has_size()
    {
        return;
    }
    if !s.writing_mode.is_vertical_block_flow() {
        return; // viv 叶域限定：style 判 own vertical（盒 wm 不可信）
    }
    if orthog_mixed_has_block_child(c, styles) || !orthog_mixed_has_inline_level_child(c, styles) {
        return; // 有块子归 2¹⁶ fold；无 inline 元素子归域 A
    }
    let Some((block_extent, inline_extent)) = orthog_mixed_viv_leaf_ifc_measure(c, doc, styles, inline_fonts) else {
        return;
    };
    if !block_extent.is_finite() || !inline_extent.is_finite() || inline_extent <= 0.5 {
        return;
    }
    // 2¹⁹：门全过＝oracle 域内 viv 叶，标记 paint IFC 列断深度不约束（chrome
    // strut quirk 域；ZW 深度重跑/重放逐字断列横排 junk）。
    if let Some(id) = c.node_id {
        viv_leaves.insert(id);
    }
    let frame_h = c.border_left + c.border_right + c.padding_left + c.padding_right;
    let frame_v = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
    let (min_w, max_w) = match (&s.min_width, &s.max_width) {
        (LengthValue::Px(lo), LengthValue::Px(hi)) => (*lo as f32, *hi as f32),
        (LengthValue::Px(lo), _) => (*lo as f32, f32::MAX),
        (_, LengthValue::Px(hi)) => (0.0, *hi as f32),
        _ => (0.0, f32::MAX),
    };
    let (min_h, max_h) = match (&s.min_height, &s.max_height) {
        (LengthValue::Px(lo), LengthValue::Px(hi)) => (*lo as f32, *hi as f32),
        (LengthValue::Px(lo), _) => (*lo as f32, f32::MAX),
        (_, LengthValue::Px(hi)) => (0.0, *hi as f32),
        _ => (0.0, f32::MAX),
    };
    let new_width = (block_extent + frame_h).max(min_w).min(max_w);
    let new_height = (inline_extent + frame_v).max(min_h).min(max_h);
    if !new_width.is_finite() || !new_height.is_finite() {
        return;
    }
    if (new_width - c.width).abs() > 0.5 {
        c.width = new_width;
        c.content_width = block_extent;
    }
    if (new_height - c.height).abs() > 0.5 {
        c.height = new_height;
        c.content_height = inline_extent;
    }
}

/// 域 C（R5467 缺陷 2¹⁸）：viv 叶 definite height Px＋width Auto → 单列宽 heal
///（只写块轴宽）。chrome oracle /tmp/zw-oracle217/mixed-7：p/d 20×20——显式
/// height 不作 IFC 列断深度，文本单列不折行、行深溢出盒直通；ZW 测量闭包吃
/// known height 逐字断列 18 列 Σ360 写宽（2⁸ 同构伪影、viv 叶域变体）。高显式
/// 直通不触；行深溢出的 paint 列排布域挂账（extent 刀只矫盒面）。
fn orthog_mixed_viv_leaf_column_width(
    c: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    viv_leaves: &mut HashSet<NodeId>,
) {
    use zero_css_parser::values::LengthValue;
    if c.is_absolute || c.is_fixed || c.is_multicol || !matches!(c.float, FloatValue::None) {
        return;
    }
    let Some(id) = c.node_id else {
        return;
    };
    let Some(s) = styles.get(&id) else {
        return;
    };
    if !matches!(s.display, DisplayValue::Block | DisplayValue::ListItem) {
        return;
    }
    if !matches!(s.height, LengthValue::Px(v) if v > 0.0)
        || !matches!(s.width, LengthValue::Auto)
        || s.contain.has_inline_size()
        || s.contain.has_size()
    {
        return;
    }
    if !s.writing_mode.is_vertical_block_flow() {
        return; // viv 叶域限定：style 判 own vertical（盒 wm 不可信）
    }
    if orthog_mixed_has_block_child(c, styles) {
        return; // 有块子 definite-height 容器归 2¹⁴/2¹⁵/2¹⁶ 面，不触
    }
    let Some((block_extent, _)) = orthog_mixed_viv_leaf_ifc_measure(c, doc, styles, inline_fonts) else {
        return;
    };
    if !block_extent.is_finite() || block_extent <= 0.5 {
        return;
    }
    // 2¹⁹：门全过＝oracle 域内 viv 叶，标记 paint IFC 列断深度不约束（m7 chrome
    // 显式 height 不作列断深度、单列纵溢；ZW content_height=20 重放逐字断列）。
    if let Some(id) = c.node_id {
        viv_leaves.insert(id);
    }
    let frame_h = c.border_left + c.border_right + c.padding_left + c.padding_right;
    let (min_w, max_w) = match (&s.min_width, &s.max_width) {
        (LengthValue::Px(lo), LengthValue::Px(hi)) => (*lo as f32, *hi as f32),
        (LengthValue::Px(lo), _) => (*lo as f32, f32::MAX),
        (_, LengthValue::Px(hi)) => (0.0, *hi as f32),
        _ => (0.0, f32::MAX),
    };
    let new_width = (block_extent + frame_h).max(min_w).min(max_w);
    if !new_width.is_finite() || (new_width - c.width).abs() <= 0.5 {
        return;
    }
    c.width = new_width;
    c.content_width = block_extent;
}

/// 域 2：parent htb ∧ own vertical（reverse 域容器）行内轴 extent＝流内子
/// y+h+mb fold＋frame_v 双向写（0 合法）。
fn orthog_mixed_vrl_container_extent(c: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    use zero_css_parser::values::LengthValue;
    let Some(s) = orthog_mixed_gate(c, styles) else {
        return;
    };
    // fold 前置门：须有流内 Block/ListItem 元素子（纯文本无块子容器 bail——列深
    // 归 IFC 臂；has_block_child 查 styles display，匿名盒不入）。
    let has_block_child = c.children.iter().any(|ch| {
        !(ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None))
            && ch
                .node_id
                .and_then(|nid| styles.get(&nid))
                .is_some_and(|st| matches!(st.display, DisplayValue::Block | DisplayValue::ListItem))
    });
    if !has_block_child {
        return;
    }
    let extent = c
        .children
        .iter()
        .filter(|ch| !(ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None)))
        .map(|ch| ch.y + ch.height + ch.margin_bottom)
        .fold(0.0_f32, f32::max);
    if !extent.is_finite() {
        return;
    }
    let frame_v = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
    let (min_h, max_h) = match (&s.min_height, &s.max_height) {
        (LengthValue::Px(lo), LengthValue::Px(hi)) => (*lo as f32, *hi as f32),
        (LengthValue::Px(lo), _) => (*lo as f32, f32::MAX),
        (_, LengthValue::Px(hi)) => (0.0, *hi as f32),
        _ => (0.0, f32::MAX),
    };
    let new_height = (extent + frame_v).max(min_h).min(max_h);
    if (new_height - c.height).abs() > 0.5 {
        c.height = new_height;
        c.content_height = extent;
    }
}

#[allow(clippy::too_many_arguments)] // 刀⑨ 约束/ICB/paint 集下穿（R4453 同例）
fn orthog_reverse_extent_walk(
    b: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    scroll_in: Option<OrthoScrollAvail>,
    icb_inline: f32,
    unconstrained: &mut HashSet<NodeId>,
) {
    use zero_css_parser::values::LengthValue;
    // 刀⑨：竖排上下文逐盒判定（正交是局部父子关系，css-writing-modes-3 §7）——
    // 旧 R5471 粘性 `ancestor_vertical ||` 让 v-lr 根（available-size-021 html）
    // 把整棵 htb 中继链标成竖排域，extent_child 全程跳过、钳臂与 R5471 臂双失
    //（实测 021 行 2-6/9 aside 塌 5940 intrinsic）；htb 中继后上下文回到水平。
    let in_vertical = b.writing_mode.is_vertical_block_flow();
    // R5471：父（CB）display——行内轴 fit-content 约束只属普通块流 CB（§7.3
    // orthogonal-auto 的 available = containing block 物理向尺寸）；grid/flex/
    // table 等格式化上下文的 item extent = 轨道基/测量闭包输入（css-grid-1
    // §6.6 grid-minimum-size-grid-items 形，k172 回归定谳：grid 50×50 内竖排
    // 文本 item extent 100 进 rows 轨道基，非 CB 高 50 约束域）。
    let parent_display_block = b
        .node_id
        .and_then(|pid| styles.get(&pid))
        .is_some_and(|ps| matches!(ps.display, DisplayValue::Block | DisplayValue::ListItem));
    // 刀⑨：本盒作 CB 的行内轴可用（§7.3.1/§7.3.2）＋ scrollport 分类（最近
    // 祖先胜，css-overflow-3 §2.1 非 visible 即 scroll 容器）。
    let cb_style = b.node_id.and_then(|pid| styles.get(&pid));
    let scroll_for_children = match cb_style {
        Some(ps)
            if !matches!(ps.overflow_x, OverflowValue::Visible) || !matches!(ps.overflow_y, OverflowValue::Visible) =>
        {
            match &ps.height {
                LengthValue::Px(_) => Some(OrthoScrollAvail::Fixed(b.content_height)),
                _ => Some(OrthoScrollAvail::Clamped {
                    min: ortho_px_len(&ps.min_height),
                    max: ortho_px_len(&ps.max_height),
                }),
            }
        }
        _ => scroll_in,
    };
    let inline_avail = match cb_style.map(|ps| &ps.height) {
        Some(LengthValue::Px(_)) => OrthoInlineAvail::Definite(b.content_height),
        _ => OrthoInlineAvail::Fallback {
            cb_min: cb_style.and_then(|ps| ortho_px_len(&ps.min_height)),
            cb_max: cb_style.and_then(|ps| ortho_px_len(&ps.max_height)),
            scroll: scroll_for_children,
        },
    };
    for child in &mut b.children {
        if !in_vertical {
            // R5471：父（CB）物理 content (宽, 高) 下传——行内轴约束（§7.3）与
            // % margin 基（§8.3）都要 CB 尺寸；本盒 content 即子 CB content。
            orthog_reverse_extent_child(
                child,
                doc,
                styles,
                inline_fonts,
                (b.content_width, b.content_height),
                parent_display_block,
                inline_avail,
                icb_inline,
                unconstrained,
            );
        } else if !child.writing_mode.is_vertical_block_flow() {
            // 刀⑨b 正向面：竖排父下 htb 块级子 width:auto 的行内轴（物理宽）。
            orthog_forward_inline_fit_child(child, styles);
        }
        orthog_reverse_extent_walk(
            child,
            doc,
            styles,
            inline_fonts,
            scroll_for_children,
            icb_inline,
            unconstrained,
        );
    }
}

/// R4430 viv collapse-through 子贡献读算（12.0b 2¹⁵ 臂用；只读不写——本盒
/// LayoutBox margin 在 12.0b 时点仍是 taffy 交换帧 junk 配对，eff 侧必须走
/// style 真值）。返回 (content_extent, eff_mr, eff_ml)：extent = Σ 流内子
/// outer − Σ 相邻对折叠重叠（R4429 同式）− 首子 mr/末子 ml（分缘 gate：该缘
/// border+padding>0 不迁，q-border 3px chrome P=3+61+8=72 定谳）；eff = 本盒
/// style margin 与迁出子缘按 [`collapse_two_margins`] 合并（chrome
/// q-own-margin-large 12/7 → P75 定谳）。R4432 分缘 size 律（chrome
/// /tmp/zw-oracle4432/ 三案定谳）：起缘不 conditioned on auto size（q-defwidth
/// P70 = 65+5）；迄缘 width Auto 门（q-defwidth P45 eff_ml 0）；definite 容器
/// 盒宽不重写，贡献 border-box = ch.width（extent 侧给 content 扣 frame——
/// q-defwidth 65 / q-defwidth-border 68 定谳）。gate：流内子非空。R4433 递归
/// 穿透读算（chrome /tmp/zw-oracle4433/ 三案定谳）：竖排子容器递归取
/// (content extent, eff 对)，贡献 border-box = extent + frame，本盒 Σ/折叠/
/// 分缘迁移/effective 合并全走子 eff 对（单层 raw junk 配对致 p extent
/// 67/77/70 应 69/75/72）；非竖排（正交 htb）子维持 raw outer 既有行为。
/// R4434 wm 感知 vlr 分支（chrome /tmp/zw-oracle4434/ 三案定谳）：vlr 块流
/// 左→右——折叠对 = (prev.eff_mr, next.eff_ml)（R4431 同对）、起缘 = 物理
/// LEFT（首子 eff_ml，gate border-left）、迄缘 = 物理 RIGHT（末子 eff_mr，
/// width Auto 门）；vrl 语义严格镜像（three-level-vlr R58/Q58/P67 逐位）。
fn vrl_through_collapse_parts(ch: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> Option<(f32, f32, f32)> {
    use zero_css_parser::values::LengthValue;
    let inflow: Vec<&LayoutBox> = ch
        .children
        .iter()
        .filter(|g| !(g.is_absolute || g.is_fixed || !matches!(g.float, FloatValue::None)))
        .collect();
    if inflow.is_empty() {
        return None;
    }
    let sid = ch.node_id?;
    let s = styles.get(&sid)?;
    let width_auto = matches!(s.width, LengthValue::Auto);
    let vlr = ch.writing_mode == WritingModeValue::VerticalLr;
    // (border-box 宽, eff_mr, eff_ml)：竖排子容器递归穿透，叶/正交子 raw。
    let contrib: Vec<(f32, f32, f32)> = inflow
        .iter()
        .map(|g| {
            match if g.writing_mode.is_vertical_block_flow() {
                vrl_through_collapse_parts(g, styles)
            } else {
                None
            } {
                Some((ext, eff_mr, eff_ml)) => {
                    let frame = g.border_left + g.border_right + g.padding_left + g.padding_right;
                    (ext + frame, eff_mr, eff_ml)
                }
                None => (g.width, g.margin_right, g.margin_left),
            }
        })
        .collect();
    let mut extent: f32 = contrib.iter().map(|t| t.0 + t.1 + t.2).sum();
    if vlr {
        for pair in contrib.windows(2) {
            extent -= pair[0].1 + pair[1].2 - crate::margin_collapse::collapse_two_margins(pair[0].1, pair[1].2);
        }
    } else {
        for pair in contrib.windows(2) {
            extent -= pair[0].2 + pair[1].1 - crate::margin_collapse::collapse_two_margins(pair[0].2, pair[1].1);
        }
    }
    let px = |v: &LengthValue| match v {
        LengthValue::Px(v) => *v as f32,
        _ => 0.0,
    };
    let own_ml = px(&s.margin_left);
    let own_mr = px(&s.margin_right);
    let mut eff_mr = own_mr;
    let mut eff_ml = own_ml;
    if vlr {
        // R4434：vlr 起缘 = 物理 LEFT（首子 eff_ml），迄缘 = 物理 RIGHT（末子
        // eff_mr，width Auto 门）——§8.3.1 分缘律镜像。
        if ch.border_left + ch.padding_left <= 0.5 {
            extent -= contrib[0].2;
            eff_ml = crate::margin_collapse::collapse_two_margins(own_ml, contrib[0].2);
        }
        if width_auto && ch.border_right + ch.padding_right <= 0.5 {
            extent -= contrib[contrib.len() - 1].1;
            eff_mr = crate::margin_collapse::collapse_two_margins(own_mr, contrib[contrib.len() - 1].1);
        }
    } else {
        if ch.border_right + ch.padding_right <= 0.5 {
            extent -= contrib[0].1;
            eff_mr = crate::margin_collapse::collapse_two_margins(own_mr, contrib[0].1);
        }
        if width_auto && ch.border_left + ch.padding_left <= 0.5 {
            extent -= contrib[contrib.len() - 1].2;
            eff_ml = crate::margin_collapse::collapse_two_margins(own_ml, contrib[contrib.len() - 1].2);
        }
    }
    if !width_auto {
        let frame = ch.border_left + ch.border_right + ch.padding_left + ch.padding_right;
        return Some((ch.width - frame, eff_mr, eff_ml));
    }
    Some((extent, eff_mr, eff_ml))
}

#[allow(clippy::too_many_arguments)] // 刀⑨ CB 约束/ICB/paint 集入参（R4453 同例）
fn orthog_reverse_extent_child(
    c: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
    parent_content: (f32, f32),
    parent_display_block: bool,
    inline_avail: OrthoInlineAvail,
    icb_inline: f32,
    unconstrained: &mut HashSet<NodeId>,
) {
    use zero_css_parser::values::LengthValue;
    if !c.writing_mode.is_vertical_block_flow() {
        return; // 反向域限定：仅竖排子
    }
    if c.is_absolute || c.is_fixed || c.is_multicol || !matches!(c.float, FloatValue::None) {
        return; // 脱流盒自身 shrink-to-fit，不补偿。
    }
    let Some(id) = c.node_id else {
        return;
    };
    let Some(s) = styles.get(&id) else {
        return;
    };
    if !matches!(s.display, DisplayValue::Block | DisplayValue::ListItem) {
        return;
    }
    // 流内块级子 bail（块子嵌套 extent 递归域 FIXME）；inline 元素子放行——collect
    // 竖排不走 FLAT_CHILD_WALK（collect_items :1555），span 等经 build_flatten_run_
    // for_element 整子树扁平化成 run，与本臂 IFC 折列同源（词边界断行；D 域探针
    // 2026-12-04：span 包裹长文本终局趟 depth=20 单 run 正常折 4 列，旧门 bail 致
    // extent 停留 taffy 交换帧塌缩值 20、子内容 80 溢出裁切 = R5467 缺陷 2⁵）。
    // float/abs/fixed 子照旧不计数（float 文本脱流不入容器列宽度量，CSS2 §9.5）。
    // 匿名载体（无 node_id）保守 bail。
    let has_in_flow_block_child = c.children.iter().any(|ch| {
        if ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None) {
            return false;
        }
        match ch.node_id.and_then(|nid| styles.get(&nid)) {
            Some(st) => !matches!(
                st.display,
                DisplayValue::Inline
                    | DisplayValue::InlineBlock
                    | DisplayValue::InlineFlex
                    | DisplayValue::InlineGrid
                    | DisplayValue::InlineTable
            ),
            None => true,
        }
    });
    // 刀⑨（css-writing-modes-3 §7.3.1/§7.3.2 orthogonal-auto，available-size-021/
    // 022 + rk520 矩阵）：htb 链内 vrl aside height:auto 的行内轴（物理高）自约束
    // ——R5471 臂纯文本叶门（无元素子）与下方显式宽早退双门不触，盒行内尺寸塌
    // taffy 交换帧值（rk520 实测 junk 86/18 与 intrinsic 5347/5415 两族）。盒
    // border-box = 可用 − 行内轴 margin；content = IFC INFINITY 单列真值与可用
    //（−frame_v）取 min——junk 值不可信，恒重测；定宽 + overflow:hidden 下「单列
    // 纵溢 + 盒裁」与 ref「约束断列 + 盒裁」像素等价。paint 入 2¹⁹ 无约束列断集
    //（stored 深度同 junk 不可信；通道按 node id 域不相交：本臂反向域，2¹⁹ viv 域）。
    // gate：父普通块流 CB（Block/ListItem，R5471 同门）＋height Auto＋无流内块级子
    //（2¹⁰ extent fold 域不相交）。kill-switch `ZW_ORTHO_INLINE_CLAMP=0`。
    let clamp_avail = if ortho_inline_clamp_enabled()
        && parent_display_block
        && matches!(s.height, LengthValue::Auto)
        && !has_in_flow_block_child
    {
        ortho_inline_avail_value(inline_avail, icb_inline).filter(|v| v.is_finite() && *v > 0.5)
    } else {
        None
    };
    if let Some(avail) = clamp_avail {
        let pct_base = parent_content.0;
        let resolve_m = |value: &LengthValue| -> f32 {
            match value {
                LengthValue::Px(v) => *v as f32,
                LengthValue::Percentage(f) => (f / 100.0 * pct_base as f64) as f32,
                _ => 0.0,
            }
        };
        let avail_border = avail - resolve_m(&s.margin_top) - resolve_m(&s.margin_bottom);
        let frame_v = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
        if avail_border > 0.5 {
            // 真值单列量测（INFINITY = max-content 列深，2¹⁸ heal 同口径）：
            // 盒行内尺寸 = min(内容 extent, 可用)（§7.3.2 fit-content ≤ stretch-fit）。
            let own_wm_rtl = matches!(c.writing_mode, WritingModeValue::VerticalRl);
            let mut ctx = crate::inline::InlineFormattingContext::new(f32::INFINITY)
                .with_vertical(true)
                .with_vertical_rtl(own_wm_rtl)
                .with_preserve_whitespace(crate::inline_finalization::resolve_preserve_for_ifc_measure(Some(s)))
                .with_break_at_newline(crate::inline_finalization::resolve_break_at_newline_for_ifc_measure(
                    Some(s),
                ))
                .with_vertical_central_baselines(crate::inline_finalization::collect_vertical_central_baselines(
                    c, styles,
                ));
            ctx = crate::inline_finalization::configure_inline_fonts(ctx, inline_fonts, false);
            ctx.layout(doc, id, styles);
            if !ctx.lines.is_empty() {
                let extent = ctx
                    .all_fragments()
                    .iter()
                    .map(|f| f.y + f.height)
                    .fold(0.0_f32, f32::max);
                if extent.is_finite() && extent > 0.5 {
                    let content_avail = (avail_border - frame_v).max(0.0);
                    // 勘验刀 2026-12-23（css-sizing-3 §5.2 fit-content 语义）：
                    // 覆写仅限约束真绑定域（extent > 可用）——INFINITY 单列量测
                    // 是 max-content 口径，与折列域（2⁵/R5471 宽度臂折列语义）在
                    // 无绑定形分歧：span_text_img_mixed_extent 竖排 p（avail=
                    // ICB 600 不绑定）曾被单列值 65.2 覆写折列健康值 47.6
                    //（oracle 45.11 带 [44,51]，勘验刀破点归因刀⑨ 22a24e205）。
                    // rk520 全矩阵长文本 extent ≫ 可用恒绑定，本门不影响刀⑨
                    // 域；短内容 + taffy junk 大值无绑定残留 FIXME 另勘。
                    if extent > content_avail {
                        let new_content = extent.min(content_avail);
                        if (new_content + frame_v - c.height).abs() > 0.5 {
                            c.height = new_content + frame_v;
                            c.content_height = new_content;
                        }
                        // 2¹⁹ paint 通道标记仅定宽（Px）域：折列域（width Auto/关键字，
                        // R5471/宽度臂写 Σ 列宽）ref 画的就是多列，标记单列反而毁 002。
                        if matches!(s.width, LengthValue::Px(_)) {
                            unconstrained.insert(id);
                        }
                    }
                }
            }
        }
    }
    // 物理宽 auto/块轴关键字限定（物理属性不换轴存储，style.width = 物理宽）。
    // R5467 挂账⑤（css-sizing-3 §5.2）：竖排反向域 width:min-content/max-content/
    // fit-content(L) 的块轴值 = 内容块轴 extent——正交交换帧对该反向边无测量臂，
    // 关键字域旧门 bail 保留 taffy 塌值 0 直通终局（kill-switch 探针实得 0；Auto
    // 域由本臂 only-grow 回真值）。oracle 2026-12-04：块轴关键字 = 内容 extent、
    // fit-content arg 无钳语义（fit-content(10px)/fit-content(50px) 终局 = extent
    // 20/60，min-content≡max-content≡auto）。关键字域双向写（塌 0 撤回真值，撤
    // only-grow）；Auto 域维持 only-grow（R5467 缺陷 2 口径，语义已对域不收缩）。
    // 显式 Px/%/stretch 维持不触。
    let is_width_keyword = matches!(
        s.width,
        LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
    );
    if !matches!(s.width, LengthValue::Auto) && !is_width_keyword {
        return; // 显式宽/stretch 域 FIXME
    }
    // 流内块级子 bail（块子嵌套 extent 递归域 FIXME）；inline 元素子放行——collect
    // 竖排不走 FLAT_CHILD_WALK（collect_items :1555），span 等经 build_flatten_run_
    // for_element 整子树扁平化成 run，与本臂 IFC 折列同源（词边界断行；D 域探针
    // 2026-12-04：span 包裹长文本终局趟 depth=20 单 run 正常折 4 列，旧门 bail 致
    // extent 停留 taffy 交换帧塌缩值 20、子内容 80 溢出裁切 = R5467 缺陷 2⁵）。
    // float/abs/fixed 子照旧不计数（float 文本脱流不入容器列宽度量，CSS2 §9.5）。
    // 匿名载体（无 node_id）保守 bail。
    if has_in_flow_block_child {
        // R5467 缺陷 2¹⁰（css-writing-modes-4 §7.1 交换帧轴约定错位，2026-12-04
        // block-child-div oracle 定谳，run.md 20:23 侦察段）：含**流内块级子**的
        // 竖排反向域容器物理高被 taffy 交换帧转置成 Σ子宽（单块 30×70 → 容器高 30
        // 应 70；双块 30×70+20×40 → 高 50 应 70；双块 30×20×2 → 高 60 应 20——
        // junk 可大于真值，双向覆写）。子盒 y/h 为 vertical_block_flow 终局物理值
        //（chrome 同形：块流向水平堆列，oracle w=Σ列宽/max 高）。最小切片：
        // height Auto 域；混排（含 inline-level 子）bail——原子子盒转置域由 2⁶
        // 高写臂/IFC 重测负责，此处读盒会吃到转置值；嵌套竖排容器递归域 FIXME
        //（外层 extent 读内层未矫盒高，沿旧 bail 注记）。min/max-height Px 钳
        //（2⁶ 高写口径）；kill-switch 同 `ZW_ORTHO_REVERSE_EXTENT` 入口门。
        let has_inline_level_child = c.children.iter().any(|ch| {
            if ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None) {
                return false;
            }
            ch.node_id.and_then(|nid| styles.get(&nid)).is_some_and(|st| {
                matches!(
                    st.display,
                    DisplayValue::Inline
                        | DisplayValue::InlineBlock
                        | DisplayValue::InlineFlex
                        | DisplayValue::InlineGrid
                        | DisplayValue::InlineTable
                )
            })
        });
        // css-contain-1 §3：inline-size/size containment 的内联轴（竖排 = 物理高）
        // 尺寸不含内容贡献——extent 读盒即违抑制语义（r4194 红集差分捕获），bail。
        if matches!(s.height, LengthValue::Auto)
            && !has_inline_level_child
            && !s.contain.has_inline_size()
            && !s.contain.has_size()
        {
            let extent = c
                .children
                .iter()
                .filter(|ch| !(ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None)))
                // R5467 缺陷 2¹⁴（CSS2 §10.6.2 auto 高含子 margin box）：extent 计子
                // trailing margin_bottom——旧径 y+h 漏尾 margin（div 30×20 mb:10 →
                // extent 20 应 30，chrome oracle /tmp/zw-oracle214/ vdiv-mb 恒等）；
                // leading margin_top 已随子 y 位移计入（mt 案两轴恒等）。
                .map(|ch| ch.y + ch.height + ch.margin_bottom)
                .fold(0.0_f32, f32::max);
            if extent.is_finite() && extent > 0.5 {
                let frame_v = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
                let (min_h, max_h) = match (&s.min_height, &s.max_height) {
                    (LengthValue::Px(lo), LengthValue::Px(hi)) => (*lo as f32, *hi as f32),
                    (LengthValue::Px(lo), _) => (*lo as f32, f32::MAX),
                    (_, LengthValue::Px(hi)) => (0.0, *hi as f32),
                    _ => (0.0, f32::MAX),
                };
                let new_height = (extent + frame_v).max(min_h).min(max_h);
                if (new_height - c.height).abs() > 0.5 {
                    c.height = new_height;
                    c.content_height = extent;
                }
            }
            // R5467 缺陷 2¹⁵（css-writing-modes-3 §7.1 × CSS2 §10.3.3 块轴 margin-box
            // Σ，2026-12-05 chrome oracle 分型定谳 /tmp/zw-oracle215/）：同域容器物理
            // 宽（块轴）无测量臂——单块 ml-only ZW 30 应 40、ma 40 应 50、双块 69 案
            // junk 直通。真值 = Σ 流内子 margin-box（w+ml+mr；58 双块案 Σ 口径）；
            // vrl 相邻对折叠（R4429 CSS2 §8.3.1，chrome oracle /tmp/zw-oracle4429/
            // 69 案 5/30/max(6,3)/20/8 = 69 逐位；apply_inner ZW_VRL_PAIR 同链）。
            // vlr restack 无 oracle 驱动挂账（宽写回 Σ 与方向无关照写，2¹⁰ extent
            // 无 wm 门先例）。门 = width Auto + !has_size()（inline-size 只抑行内轴
            // 不入宽门）；min/max-width Px 钳同口径；kill-switch 同入口门。
            if matches!(s.width, LengthValue::Auto) && !s.contain.has_size() {
                let inflow: Vec<usize> = c
                    .children
                    .iter()
                    .enumerate()
                    .filter(|(_, ch)| !(ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None)))
                    .map(|(i, _)| i)
                    .collect();
                // R4430：viv 容器子走穿透贡献（内容 extent + eff margin 对，12.0b
                // 时点子 margin 是 taffy junk 配对，读算见
                // [`vrl_through_collapse_parts`]）；叶/不 gate 子维持 raw outer。
                // kill-switch 随 ZW_VRL_PAIR（=0 全 raw 回退，同 apply_inner 链）。
                let through_on = std::env::var("ZW_VRL_PAIR").as_deref() != Ok("0");
                let contrib: Vec<(f32, f32, f32)> = inflow
                    .iter()
                    .map(|&i| {
                        let ch = &c.children[i];
                        match if through_on {
                            vrl_through_collapse_parts(ch, styles)
                        } else {
                            None
                        } {
                            // (border-box 宽, eff_mr, eff_ml)
                            Some((extent, eff_mr, eff_ml)) => {
                                let frame = ch.border_left + ch.border_right + ch.padding_left + ch.padding_right;
                                (extent + frame, eff_mr, eff_ml)
                            }
                            None => (ch.width, ch.margin_right, ch.margin_left),
                        }
                    })
                    .collect();
                let mut block_axis: f32 = contrib.iter().map(|t| t.0 + t.1 + t.2).sum();
                if c.writing_mode == WritingModeValue::VerticalRl {
                    for j in 1..contrib.len() {
                        block_axis -= contrib[j - 1].2 + contrib[j].1
                            - crate::margin_collapse::collapse_two_margins(contrib[j - 1].2, contrib[j].1);
                    }
                } else if c.writing_mode == WritingModeValue::VerticalLr {
                    // R4434：vlr 镜像对 (prev.eff_mr, next.eff_ml)（R4431 同对）。
                    for j in 1..contrib.len() {
                        block_axis -= contrib[j - 1].1 + contrib[j].2
                            - crate::margin_collapse::collapse_two_margins(contrib[j - 1].1, contrib[j].2);
                    }
                }
                if block_axis.is_finite() && block_axis > 0.5 {
                    let frame_h = c.border_left + c.border_right + c.padding_left + c.padding_right;
                    let (min_w, max_w) = match (&s.min_width, &s.max_width) {
                        (LengthValue::Px(lo), LengthValue::Px(hi)) => (*lo as f32, *hi as f32),
                        (LengthValue::Px(lo), _) => (*lo as f32, f32::MAX),
                        (_, LengthValue::Px(hi)) => (0.0, *hi as f32),
                        _ => (0.0, f32::MAX),
                    };
                    let new_width = (block_axis + frame_h).max(min_w).min(max_w);
                    let width_changed = (new_width - c.width).abs() > 0.5;
                    if width_changed {
                        c.width = new_width;
                        c.content_width = block_axis;
                    }
                    // vrl 块流起始 = content 右缘，restack 到 margin-box 列位（子 y
                    // 不动——taffy 行内轴位置终局可信，2¹⁰ extent 案同判）；相邻对
                    // 吃折叠重叠（R4429，同 apply_inner ZW_VRL_PAIR 链）。R4430：
                    // 穿透子按 (border-box 宽, eff margin 对) 列位（chrome viv-nested
                    // q.x = P−eff_mr−extent = 8 逐位）。
                    if width_changed && c.writing_mode == WritingModeValue::VerticalRl && c.content_width > 0.5 {
                        let mut cursor = c.content_width;
                        for (k, &i) in inflow.iter().enumerate() {
                            let (box_w, cur_mr, cur_ml) = contrib[k];
                            if k > 0 {
                                let prev_ml = contrib[k - 1].2;
                                cursor +=
                                    prev_ml + cur_mr - crate::margin_collapse::collapse_two_margins(prev_ml, cur_mr);
                            }
                            let ch = &mut c.children[i];
                            cursor -= cur_mr;
                            ch.x = cursor - box_w;
                            cursor -= box_w + cur_ml;
                        }
                    } else if width_changed && c.writing_mode == WritingModeValue::VerticalLr && c.content_width > 0.5 {
                        // R4434：vlr 镜像 restack——块流左→右，首子 margin-box 左缘 =
                        // content 左缘 0（border-box x = eff_ml，迁出气泡留盒内——正交
                        // 域缘不入穿透），相邻 border-box 推进 = box + fold
                        // (prev.eff_mr, cur.eff_ml)（chrome three-level-vlr Q x3/
                        // D2 local 38 逐位）。
                        let mut border = 0.0_f32;
                        let mut prev_mr = 0.0_f32;
                        for (k, &i) in inflow.iter().enumerate() {
                            let (box_w, cur_mr, cur_ml) = contrib[k];
                            if k == 0 {
                                border = cur_ml;
                            } else {
                                border += crate::margin_collapse::collapse_two_margins(prev_mr, cur_ml);
                            }
                            let ch = &mut c.children[i];
                            ch.x = border;
                            border += box_w;
                            prev_mr = cur_mr;
                        }
                    }
                }
            }
        }
        return;
    }
    // 列断深度 = content_height：compute_final 后终局可信；仍塌 0/inf 则跳过，
    // 不按坏深度断列。
    // R5471（css-writing-modes-3 §7.3 orthogonal-auto）：行内轴 fit-content 约束——
    // htb 父的物理 content 高（−行内轴 margin mt/mb）是竖排子的行内可用空间；
    // 自由值超约束时按约束断列（sizing-orthogonal-percentage-margin-002：Ahem 25px
    // 23 字符自由 575 → 约束 200−50−50=100 → 6 列 150 宽）。gate：**父普通块流
    // CB**（Block/ListItem——grid/flex/table item 的 extent 是轨道基/测量闭包
    // 输入非 CB 约束域，k172 回归定谳）＋height Auto（definite 高域自身即约束）
    // ＋纯文本叶（元素子域 intrinsic 深度另账）＋auto/inf 深度 bail 沿旧。
    // % margin 基 = CB 行内尺寸（父恒 htb → 物理 content 宽，CSS2 §8.3；
    // 002 mt/mb=10%×500=50，taffy 转置槽同值实证）。
    let (parent_cw, parent_ch) = parent_content;
    let pct_base = parent_cw;
    let resolve_m = |value: &LengthValue| -> f32 {
        match value {
            LengthValue::Px(v) => *v as f32,
            LengthValue::Percentage(f) => (f / 100.0 * pct_base as f64) as f32,
            _ => 0.0,
        }
    };
    let depth_constrained = if parent_display_block
        && matches!(s.height, LengthValue::Auto)
        && !doc
            .child_nodes(id)
            .iter()
            .any(|&cid| matches!(doc.get(cid).map(|n| &n.kind), Some(zero_dom::NodeKind::Element(_))))
    {
        let avail_inline = parent_ch - resolve_m(&s.margin_top) - resolve_m(&s.margin_bottom);
        (avail_inline.is_finite() && avail_inline > 0.5 && avail_inline < c.content_height).then_some(avail_inline)
    } else {
        None
    };
    let depth = depth_constrained.unwrap_or(c.content_height);
    if !depth.is_finite() || depth <= 0.5 {
        return;
    }
    // R4463 同源真实 IFC 测量：Σ 列宽与 paint 同源（同 resolver + measure）。
    // R4398 竖排镜像：容器 white-space 旗标传播（pre/pre-line 的 `\n` 强制断列标记
    // 由 split 按此门产出，缺传则多行 pre 塌缩单列——extent 臂与终局 stored IFC
    //（inline_finalization 容器 white_space 同源 resolver）口径一致）。
    let own_wm_rtl = matches!(c.writing_mode, WritingModeValue::VerticalRl);
    let central_baselines = crate::inline_finalization::collect_vertical_central_baselines(c, styles);
    let mut col_ctx = crate::inline::InlineFormattingContext::new(depth)
        .with_vertical(true)
        .with_vertical_rtl(own_wm_rtl)
        .with_preserve_whitespace(crate::inline_finalization::resolve_preserve_for_ifc_measure(Some(s)))
        .with_break_at_newline(crate::inline_finalization::resolve_break_at_newline_for_ifc_measure(
            Some(s),
        ))
        .with_vertical_central_baselines(central_baselines.clone());
    col_ctx = crate::inline_finalization::configure_inline_fonts(col_ctx, inline_fonts, false);
    col_ctx.layout(doc, id, styles);
    if col_ctx.lines.is_empty() {
        return; // 无行盒（空内容），不越权。
    }
    let block_extent = col_ctx.total_height();
    // R5467 缺陷 2⁶（css-writing-modes-4 §7.1 交换帧轴约定错位）：含**原子行内子**
    // （img/inline-block 等）的正交竖排容器物理高（行内 extent）= 最深列深。塌陷机制
    // （ZW_VPROBE_DBG 插桩定谳 2026-12-04）：原子子有 taffy 子盒 → 容器测量闭包不触发
    //（文本-only 容器无子盒走 R4437 测量臂，双轴正确）；子帧按「父书写模式」转置
    //（tree.rs :883 轴交换 gate=父 wm：子帧 taffy h = 物理宽），父帧按「父的父 htb」
    // 不转置（taffy h = 物理高）——子盒以转置尺寸堆进未转置父帧，容器 taffy 高槽吃到
    // 子的物理宽（oracle img 50×30 → 容器高 50 应 30；ib 30×70 → 高 30 应 70；
    // img-css 40×60 → 高 40 应 60）。双向覆写（转置伪影校正域，非 intrinsic sizing；
    // 文本-only 域零扰动——无原子子不触，R4437 现状维持）。
    let inline_extent = col_ctx
        .all_fragments()
        .iter()
        // R5467 缺陷 2¹¹：trailing margin_bottom 计入行内 extent（chrome
        // img-margin 60×40＝5+30+5；margin 字段为 0 的文本 fragment 恒等）。
        .map(|f| f.y + f.height + f.margin_bottom)
        .fold(0.0_f32, f32::max);
    // R5467 缺陷 2⁸（css-writing-modes-4 §7.1 交换帧堆叠错轴，2026-12-05 探针定谳，
    // run.md 2026-12-04T17:43 取证段）：含**非原子 inline 元素子**（纯文本 span 扁平
    // run 域）的容器——测量闭包不触发（有子盒不走 R4437）且原子高写门不中 → 容器
    // taffy 高槽吃到子帧转置物理宽（span 盒 strut 20 → p content_height 20 → 本臂
    // content_height 深度 IFC 每词断列 3 列：Σ列宽 60 写宽、extent 停 20，p 60×20 vs
    // chrome 20×140）。该域 content_height 本身是转置伪影、不能作列断深度：同源
    // col_ctx 无约束测深（INFINITY 单列 max-content，R4437/R4428 同语义）重测双轴。
    // definite height 不触；原子域维持 content_height 深度口径（2⁶ 现状零扰动）。
    fn subtree_has_inline_element_box(
        c: &LayoutBox,
        doc: &zero_dom::Document,
        styles: &HashMap<NodeId, ComputedStyle>,
    ) -> bool {
        for ch in &c.children {
            if ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None) {
                continue;
            }
            if let Some(nid) = ch.node_id {
                let inline_box = styles
                    .get(&nid)
                    .is_some_and(|st| matches!(st.display, DisplayValue::Inline))
                    && !crate::inline_block_split::is_replaced_element(&nid, doc);
                if inline_box {
                    return true;
                }
            }
            if subtree_has_inline_element_box(ch, doc, styles) {
                return true;
            }
        }
        false
    }
    let has_atomic_inline_child = subtree_has_atomic_inline_box(c, doc, styles);
    let viv_span_heal = matches!(s.height, LengthValue::Auto)
        && !has_atomic_inline_child
        && subtree_has_inline_element_box(c, doc, styles)
        && crate::inline_finalization::viv_inline_leaf_extent_enabled();
    let (block_extent, inline_extent) = if viv_span_heal {
        let heal_ctx = crate::inline::InlineFormattingContext::new(f32::INFINITY)
            .with_vertical(true)
            .with_vertical_rtl(own_wm_rtl)
            .with_preserve_whitespace(crate::inline_finalization::resolve_preserve_for_ifc_measure(Some(s)))
            .with_break_at_newline(crate::inline_finalization::resolve_break_at_newline_for_ifc_measure(
                Some(s),
            ))
            .with_vertical_central_baselines(central_baselines.clone());
        let mut heal_ctx = crate::inline_finalization::configure_inline_fonts(heal_ctx, inline_fonts, false);
        heal_ctx.layout(doc, id, styles);
        if heal_ctx.lines.is_empty() {
            (block_extent, inline_extent)
        } else {
            (
                heal_ctx.total_height(),
                heal_ctx
                    .all_fragments()
                    .iter()
                    .map(|f| f.y + f.height)
                    .fold(0.0_f32, f32::max),
            )
        }
    } else {
        (block_extent, inline_extent)
    };
    let frame = c.border_left + c.border_right + c.padding_left + c.padding_right;
    let frame_v = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
    let (min_w, max_w) = match (&s.min_width, &s.max_width) {
        (LengthValue::Px(lo), LengthValue::Px(hi)) => (*lo as f32, *hi as f32),
        (LengthValue::Px(lo), _) => (*lo as f32, f32::MAX),
        (_, LengthValue::Px(hi)) => (0.0, *hi as f32),
        _ => (0.0, f32::MAX),
    };
    let new_width = (block_extent + frame).max(min_w).min(max_w);
    if !new_width.is_finite() {
        return;
    }
    let width_changed = is_width_keyword || new_width > c.width + 0.5;
    // 物理高写门：height:auto + 有原子行内子（转置伪影域限定）；min/max-height Px 钳
    //（5.5 口径同宽）。双向覆写后 content_height = 最深列深（同 viv 域 R4428 语义）。
    // FIXME: direction:rtl 竖排（para_base_rtl）行内轴镜像后 run.y 系镜像坐标，此处
    // extent 读数退化为 c−min(y)（c=max(container_width+s, depth_end)）——shrink 域
    // 恒等写不劣于现状，grow 域仍正确；镜像感知 extent 待 R5503 后续刀。
    let new_height = if matches!(s.height, LengthValue::Auto)
        && (has_atomic_inline_child || viv_span_heal || depth_constrained.is_some())
        && inline_extent.is_finite()
        && inline_extent > 0.5
    {
        let (min_h, max_h) = match (&s.min_height, &s.max_height) {
            (LengthValue::Px(lo), LengthValue::Px(hi)) => (*lo as f32, *hi as f32),
            (LengthValue::Px(lo), _) => (*lo as f32, f32::MAX),
            (_, LengthValue::Px(hi)) => (0.0, *hi as f32),
            _ => (0.0, f32::MAX),
        };
        // R5471：约束域盒高 = fit-content 约束值本体（css-sizing §5.2：盒行内尺寸
        // = 约束，末列溢出余量不入盒——IFC 断列按词边界贪心，末列深 = 约束 + 残段，
        // chrome 盒值恰为约束（002 ref height:100px）。非约束域（原子/span heal）
        // 维持 extent 真值旧径。
        let extent = depth_constrained.unwrap_or(inline_extent);
        Some((extent + frame_v).max(min_h).min(max_h))
    } else {
        None
    };
    // 恒等写（|Δ|≤0.5）视同无变化，保持「语义已对域零扰动」口径。
    let new_height = new_height.filter(|h| (h - c.height).abs() > 0.5);
    if !width_changed && new_height.is_none() {
        return;
    }
    if width_changed {
        c.width = new_width;
        c.content_width = block_extent;
    }
    if let Some(nh) = new_height {
        c.height = nh;
        c.content_height = inline_extent;
    }
    // x 不锚整：htb 父块流起始贴左（oracle dx=0），盒右缘自由伸展。
}

// ─── 刀⑨b：orthogonal forward 行内轴 fit-content（available-size-022 article 面）──────

/// 刀⑨b（css-writing-modes-3 §7.3.2 orthogonal-auto 正向面）：竖排父下块级
/// htb 子 width:auto 的行内轴（物理宽）fit-content——正交交换帧对该边无测量
/// 臂，物理宽塌 taffy 转置 junk（available-size-022 实测 article w＝内容块
/// extent 转置 0，overflow:hidden 0 宽裁剪整页空白；021 junk 300 因 overflow
/// visible 不裁不暴）。全 definite（Px）宽元素子域内 min-content ≡ max-content
/// → fit-content 恒＝max(子 outer margin-box)（§7.3.2 fit-content 定义下
/// min-content 地板使可用参数退场，故无需 §7.3.1 fallback/ICB 链）。子不定宽
/// 或纯文本叶（inline 度量域）不在本臂，保留 junk 直通挂 FIXME 泛化 intrinsic。
/// 脱流盒（abs/fixed/multicol/float）与显式宽维持旧径。kill-switch
/// `ZW_ORTHO_MIRROR_INLINE=0`。
fn orthog_forward_inline_fit_child(c: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    use zero_css_parser::values::LengthValue;
    if std::env::var("ZW_ORTHO_MIRROR_INLINE").as_deref() == Ok("0") {
        return;
    }
    if c.is_absolute || c.is_fixed || c.is_multicol || !matches!(c.float, FloatValue::None) {
        return; // 脱流盒自身 shrink-to-fit，不补偿。
    }
    let Some(id) = c.node_id else {
        return; // 匿名载体保守 bail。
    };
    let Some(s) = styles.get(&id) else {
        return;
    };
    if !matches!(s.display, DisplayValue::Block | DisplayValue::ListItem) {
        return;
    }
    if !matches!(s.width, LengthValue::Auto) {
        return; // 显式宽/stretch/关键字域旧径（物理属性不换轴存储）。
    }
    // 最小 max-content：全部流内元素子 width definite（Px）→ max(outer)；任一
    // 不定宽子或无元素子（文本叶）→ bail（FIXME 泛化 intrinsic/inline 度量）。
    let mut max_content: Option<f32> = None;
    for ch in &c.children {
        if ch.is_absolute || ch.is_fixed || !matches!(ch.float, FloatValue::None) {
            continue; // 脱流子不入容器宽度量（CSS2 §9.5）。
        }
        let Some(ch_id) = ch.node_id else {
            return;
        };
        let Some(st) = styles.get(&ch_id) else {
            return;
        };
        if !matches!(st.width, LengthValue::Px(_)) {
            return;
        }
        let outer =
            ch.width + ortho_px_len(&st.margin_left).unwrap_or(0.0) + ortho_px_len(&st.margin_right).unwrap_or(0.0);
        max_content = Some(max_content.map_or(outer, |m| m.max(outer)));
    }
    let Some(max_content) = max_content.filter(|v| v.is_finite() && *v > 0.5) else {
        return;
    };
    if (max_content - c.width).abs() <= 0.5 {
        return; // 恒等写视同无变化，语义已对域零扰动。
    }
    c.width = max_content;
    let frame_h = c.border_left + c.border_right + c.padding_left + c.padding_right;
    c.content_width = (max_content - frame_h).max(0.0);
    // x 不锚整：块流堆列既有 x 序保持（junk 转置序与真值序同构——两臂同码路径
    // 像素等价，022 ref 臂 div 高同 0 同 junk 序直证）。
}

// ─── R5475：orthogonal forward 行内轴 stretch 伪影修正（postprocess 修正型）────────────

/// R5475 kill-switch（`ZW_ORTHO_VFIX` default-on，`=0` 关闭）。OnceLock 纪律同
/// [`vm_pct_restack_enabled`]。
fn ortho_vfix_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_ORTHO_VFIX").as_deref() != Ok("0"))
}

/// wm 对应的物理高轴 min/max 钳（htb ← CSS height 族；vertical ← CSS width 族，
/// css-writing-modes-3 §7.1 轴映射）。Px 定值才钳。
fn ortho_vfix_clamp(wm_vertical: bool, styles: &HashMap<NodeId, ComputedStyle>, id: NodeId, h: f32) -> f32 {
    let Some(s) = styles.get(&id) else {
        return h;
    };
    let (mn, mx) = if wm_vertical {
        (&s.min_width, &s.max_width)
    } else {
        (&s.min_height, &s.max_height)
    };
    let mut h = h;
    if let LengthValue::Px(v) = mn {
        if v.is_finite() {
            h = h.max(*v as f32);
        }
    }
    if let LengthValue::Px(v) = mx {
        if v.is_finite() {
            h = h.min(*v as f32);
        }
    }
    h
}

/// R5475：正交嵌套链 htb 传导 junk 修正（css-writing-modes-3 §7.3 orthogonal-auto）。
///
/// 病理（nested-orthogonal-001，chrome oracle + ZW_R5475_PROBE 探针 2026-12-06 双帧
/// 恒等定位 taffy/extract 域）：vertical 盒下的 htb 块级子经 tree.rs 轴交换进 taffy
///（交换帧 taffy 逻辑宽 = 物理高 = 行内轴），其 auto 逻辑宽被父 taffy content
/// width stretch，父自身同样被 htb 根链拉高——中 htb h=784 == 外 vlr h=784 == body
/// content width 784 三点互证。CSS 语义：orthogonal 链上父块轴 auto = indefinite →
/// 子行内轴 available indefinite → fit-content。
///
/// 修法（extract 后修正，自底向上）：chain 起点 gate = vertical 父 + htb 块级子 +
/// height auto + stretch 签名（子 h ≈ 父 h）→ 子高重写为内容 extent（max 在流子
/// bottom + frame）；修正后逐层向上收缩 auto 高块容器（同式，与 R5474 收缩同构），
/// vertical 层同步 inline_layout_width（R1978）。html 根不入（根域 R5498 转置语义
/// 另辖）。行内内容（无块级子可测）跳过。kill-switch `ZW_ORTHO_VFIX=0`。调用点
/// engine.rs 12.7b（R5474 同位，只修 h/ch 链不动 x/y）。
pub fn fix_orthogonal_forward_stretch(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    if !ortho_vfix_enabled() {
        return;
    }
    fix_orth_forward_walk(root, styles, true);
}

/// 内容 extent：max 在流子 bottom（abs/fixed/float 不占 auto 高流）。行内内容
///（无块级子可测）返 None 跳过。
fn ortho_vfix_content_extent(c: &LayoutBox) -> Option<f32> {
    let max_bottom = c
        .children
        .iter()
        .filter(|g| !g.is_absolute && !g.is_fixed && matches!(g.float, FloatValue::None))
        .map(|g| g.y + g.height + g.margin_bottom)
        .fold(0.0_f32, f32::max);
    (max_bottom > 0.0).then_some(max_bottom)
}

/// 重写盒物理高 = extent + frame（clamp wm 对应轴 min/max）；|Δ|≤0.5 视同无变化。
/// vertical 盒同步 inline_layout_width（R1978）。
fn ortho_vfix_rewrite_height(
    c: &mut LayoutBox,
    id: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    extent: f32,
    wm_vertical: bool,
) -> bool {
    let frame = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
    let new_h = ortho_vfix_clamp(wm_vertical, styles, id, extent + frame);
    if (new_h - c.height).abs() <= 0.5 {
        return false;
    }
    c.height = new_h;
    c.content_height = (new_h - frame).max(0.0);
    // R1978 同步：vertical 盒物理高 = 行内轴，paint width_matches 比较
    // inline_layout_width 与 content_height。
    if wm_vertical {
        c.inline_layout_width = c.content_height;
    }
    true
}

/// 返回本层或下层是否发生修正。
fn fix_orth_forward_walk(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, is_root: bool) -> bool {
    let mut fixed_below = false;
    for child in &mut b.children {
        fixed_below |= fix_orth_forward_walk(child, styles, false);
    }

    // chain 起点：vertical 父 + htb 块级子 + height auto + stretch 签名（子 h ≈ 父 h）。
    let mut fixed_children = false;
    if b.writing_mode.is_vertical_block_flow() {
        let parent_h = b.height;
        for c in &mut b.children {
            if c.is_absolute || c.is_fixed || !matches!(c.float, FloatValue::None) {
                continue;
            }
            if c.writing_mode.is_vertical_block_flow() {
                continue;
            }
            let Some(cid) = c.node_id else {
                continue;
            };
            let Some(cs) = styles.get(&cid) else {
                continue;
            };
            if !matches!(cs.display, DisplayValue::Block | DisplayValue::ListItem)
                || !matches!(cs.height, LengthValue::Auto)
            {
                continue;
            }
            // stretch 签名：交换帧 taffy 把子 auto 逻辑宽拉到父传导值。
            if (c.height - parent_h).abs() > 0.5 {
                continue;
            }
            let Some(extent) = ortho_vfix_content_extent(c) else {
                continue;
            };
            fixed_children |= ortho_vfix_rewrite_height(c, cid, styles, extent, false);
        }
    }

    if !fixed_below && !fixed_children {
        return false;
    }
    if is_root {
        return true;
    }
    // 向上收缩：auto 高块容器 = max 在流子 bottom + frame（CSS §10.6.3；vertical
    // 盒物理高 = 行内轴 extent 同式，css-writing-modes-3 §7.3）。
    let Some(bid) = b.node_id else {
        return true;
    };
    let Some(bs) = styles.get(&bid) else {
        return true;
    };
    if !matches!(bs.display, DisplayValue::Block | DisplayValue::ListItem) && !b.is_block_level {
        return true;
    }
    if !matches!(bs.height, LengthValue::Auto) || b.is_absolute || b.is_fixed || !matches!(b.float, FloatValue::None) {
        return true;
    }
    let Some(extent) = ortho_vfix_content_extent(b) else {
        return true;
    };
    let wm_vertical = b.writing_mode.is_vertical_block_flow();
    let _shrank = ortho_vfix_rewrite_height(b, bid, styles, extent, wm_vertical);
    true
}

// ─── R5480：orthogonal 嵌套宽度轴（物理宽）fill junk 修正 ────────────────────────────

/// R5480 kill-switch（`ZW_ORTHO_WFIX` default-on，`=0` 关闭）。
fn ortho_wfix_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_ORTHO_WFIX").as_deref() != Ok("0"))
}

/// 内容宽 extent：max 在流子 right（x+width+margin_right；abs/fixed/float 不占流）。
fn ortho_wfix_content_extent(c: &LayoutBox) -> Option<f32> {
    let max_right = c
        .children
        .iter()
        .filter(|g| !g.is_absolute && !g.is_fixed && matches!(g.float, FloatValue::None))
        .map(|g| g.x + g.width + g.margin_right)
        .fold(0.0_f32, f32::max);
    (max_right > 0.0).then_some(max_right)
}

/// 重写 htb 盒物理宽 = extent + frame（CSS width 族 min/max 钳——htb 行内轴=水平）；
/// |Δ|≤0.5 视同无变化。R1978 同步 inline_layout_width = IFC 宽 = content 宽。
fn ortho_wfix_rewrite_width(
    c: &mut LayoutBox,
    id: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    extent: f32,
) -> bool {
    let frame = c.border_left + c.border_right + c.padding_left + c.padding_right;
    let mut new_w = extent + frame;
    if let Some(s) = styles.get(&id) {
        if let LengthValue::Px(v) = &s.min_width {
            if v.is_finite() {
                new_w = new_w.max(*v as f32);
            }
        }
        if let LengthValue::Px(v) = &s.max_width {
            if v.is_finite() {
                new_w = new_w.min(*v as f32);
            }
        }
    }
    if (new_w - c.width).abs() <= 0.5 {
        return false;
    }
    c.width = new_w;
    c.content_width = (new_w - frame).max(0.0);
    c.inline_layout_width = c.content_width;
    true
}

/// R5480：正交嵌套宽度轴链 junk 修正（css-writing-modes-3 §7.3 orthogonal-auto
/// 宽度向姊妹刀）。
///
/// 病理（orthogonal-writing-mode-with-scrollable-descendant，chrome oracle + layout
/// dump 定谳 2026-12-06）：outer vlr → orthogonal htb → parent htb(width auto,
/// overflow:auto) → content 10×80。交换帧 taffy fill 环：orthogonal w=79 == outer
/// w=79（互拉循环）、parent w=784（htb body content width 传导）——chrome 全链
/// shrink-to-fit 收口。reftest 对比是 ZW(test) vs ZW(ref)（ref float 同 overlay
/// 滚动条模型），链修平即双页同几何，无须 classic scrollbar 占位。
///
/// 修法（extract 后修正，自底向上，R5475 同构宽度版）：
/// - W1 chain 起点：orthogonal htb 容器（父 vertical）下 htb 块级子＋width Auto＋
///   junk 签名（子宽 > 父宽——fill 语义下块级子不可能合法超父）→ 子宽重写内容
///   extent（max 在流子 right + frame，CSS width 族 min/max 钳）；
/// - W2 fill 环：vertical 容器下 orthogonal htb 块级子＋width Auto＋fill 环签名
///   （子宽 ≈ 自身宽）→ 子宽重写内容 extent；
/// - resync：fixed 链上 vertical 容器（width Auto）块轴 Σ 收口（Σ 在流子
///   w+ml+mr + frame）；htb 宽 fill 语义不动、html 根不入。
///
/// 行内内容（无块级子可测）跳过（extent 不可测不回退父宽，防 frame 双计——
/// R5462/R5463 旧钉锁 336=196+70+70 教训）。kill-switch `ZW_ORTHO_WFIX=0`。
/// 调用点 engine.rs 12.7d（R5475 同位后，只修 w/cw 链不动 h/y）。
pub fn fix_orthogonal_cross_width_stretch(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    if !ortho_wfix_enabled() {
        return;
    }
    fix_orth_w_walk(root, styles, true, WritingModeValue::HorizontalTb);
}

/// 返回本层或下层是否发生修正。
fn fix_orth_w_walk(
    b: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    is_root: bool,
    parent_wm: WritingModeValue,
) -> bool {
    let own_wm = b.writing_mode.clone();
    let mut fixed_below = false;
    for child in &mut b.children {
        fixed_below |= fix_orth_w_walk(child, styles, false, own_wm.clone());
    }

    let mut fixed_children = false;
    if parent_wm.is_vertical_block_flow() && !own_wm.is_vertical_block_flow() {
        // W1：orthogonal htb 容器下 htb 块级子宽 junk（子宽 > 父宽签名）。
        // fill 目标按父宽 provenance：父 definite → fill 父 content 宽；父 auto
        //（fit-content 链）→ 子内容 extent（=父 fit-content 终值）。
        let own_w = b.width;
        let own_definite = b
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.width, LengthValue::Px(_)));
        let own_content_w = b.content_width;
        for c in &mut b.children {
            if c.is_absolute || c.is_fixed || !matches!(c.float, FloatValue::None) {
                continue;
            }
            if c.writing_mode.is_vertical_block_flow() {
                continue;
            }
            let Some(cid) = c.node_id else {
                continue;
            };
            let Some(cs) = styles.get(&cid) else {
                continue;
            };
            if !matches!(cs.display, DisplayValue::Block | DisplayValue::ListItem)
                || !matches!(cs.width, LengthValue::Auto)
            {
                continue;
            }
            // junk 签名：fill 语义下块级子不可能合法超父。
            if c.width <= own_w + 0.5 {
                continue;
            }
            // fill 目标＝子 content 宽。definite 父：可用空间＝父 content 宽，
            // 子 border-box=可用→content=可用−子 frame（rewrite 再加回，防双计）；
            // auto 父：fit-content＝子内容 extent，行内-only（无块级子可测）跳过
            //（R5462/R5463 旧钉锁：extent 回退父宽会把 R5463 已勘误的 frame 双计
            // 值 336=196+70+70 带回）。
            let extent = if own_definite {
                let c_frame = c.border_left + c.border_right + c.padding_left + c.padding_right;
                Some((own_content_w - c_frame).max(0.0))
            } else {
                ortho_wfix_content_extent(c)
            };
            let Some(extent) = extent else {
                continue;
            };
            fixed_children |= ortho_wfix_rewrite_width(c, cid, styles, extent);
        }
    }
    if own_wm.is_vertical_block_flow() {
        // W2：vertical 容器下 orthogonal htb 块级子 fill 环（子宽 ≈ 自身宽）。
        // fill 目标 provenance 同 W1（自身 definite → fill content 宽＝no-op 回退，
        // auto → 子内容 extent）。
        let own_w = b.width;
        let own_definite = b
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.width, LengthValue::Px(_)));
        let own_content_w = b.content_width;
        for c in &mut b.children {
            if c.is_absolute || c.is_fixed || !matches!(c.float, FloatValue::None) {
                continue;
            }
            if c.writing_mode.is_vertical_block_flow() {
                continue;
            }
            let Some(cid) = c.node_id else {
                continue;
            };
            let Some(cs) = styles.get(&cid) else {
                continue;
            };
            if !matches!(cs.display, DisplayValue::Block | DisplayValue::ListItem)
                || !matches!(cs.width, LengthValue::Auto)
            {
                continue;
            }
            if (c.width - own_w).abs() > 0.5 {
                continue;
            }
            // fill 目标＝子 content 宽（definite→可用−子 frame 防 rewrite 双计；
            // auto→子内容 extent，行内-only 跳过——同 W1 注记）。
            let extent = if own_definite {
                let c_frame = c.border_left + c.border_right + c.padding_left + c.padding_right;
                Some((own_content_w - c_frame).max(0.0))
            } else {
                ortho_wfix_content_extent(c)
            };
            let Some(extent) = extent else {
                continue;
            };
            fixed_children |= ortho_wfix_rewrite_width(c, cid, styles, extent);
        }
    }

    if !fixed_below && !fixed_children {
        return false;
    }
    if is_root {
        return true;
    }
    // resync：vertical 容器块轴 Σ 收口（width Auto 才动；htb 宽 fill 语义不动）。
    if !own_wm.is_vertical_block_flow() {
        return true;
    }
    let Some(bid) = b.node_id else {
        return true;
    };
    let Some(bs) = styles.get(&bid) else {
        return true;
    };
    if !matches!(bs.display, DisplayValue::Block | DisplayValue::ListItem) && !b.is_block_level {
        return true;
    }
    if !matches!(bs.width, LengthValue::Auto) || b.is_absolute || b.is_fixed || !matches!(b.float, FloatValue::None) {
        return true;
    }
    let sum: f32 = b
        .children
        .iter()
        .filter(|c| !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None))
        .map(|c| c.width + c.margin_left + c.margin_right)
        .sum();
    if sum <= 0.0 {
        return true;
    }
    let frame = b.border_left + b.border_right + b.padding_left + b.padding_right;
    let mut new_w = sum + frame;
    if let Some(s) = styles.get(&bid) {
        if let LengthValue::Px(v) = &s.min_width {
            if v.is_finite() {
                new_w = new_w.max(*v as f32);
            }
        }
        if let LengthValue::Px(v) = &s.max_width {
            if v.is_finite() {
                new_w = new_w.min(*v as f32);
            }
        }
    }
    if (new_w - b.width).abs() > 0.5 {
        b.width = new_w;
        b.content_width = (new_w - frame).max(0.0);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R1541 V2：vertical-rl，2 个 50×150 block，gap 0。
    /// chromium 实测：B1 x[52-101]（右），B2 x[2-51]（左），container 100×150（+border）。
    #[test]
    fn test_v2_vertical_rl_two_blocks() {
        let r = compute_vertical_block_flow(&[(50.0, 150.0), (50.0, 150.0)], WritingModeValue::VerticalRl, 0.0);
        assert!(
            (r.content_width - 100.0).abs() < 0.5,
            "content_width {}",
            r.content_width
        );
        assert!(
            (r.content_height - 150.0).abs() < 0.5,
            "content_height {}",
            r.content_height
        );
        // B1 右（x=50），B2 左（x=0）。
        assert!(
            (r.child_offsets[0].0 - 50.0).abs() < 0.5,
            "B1.x {}",
            r.child_offsets[0].0
        );
        assert!((r.child_offsets[1].0).abs() < 0.5, "B2.x {}", r.child_offsets[1].0);
        assert!(
            r.child_offsets[0].1.abs() < 0.5 && r.child_offsets[1].1.abs() < 0.5,
            "y=0"
        );
    }

    /// R1541 V3：vertical-lr，2 个 50×150 block，gap 0。
    /// chromium 实测：B1 x[2-51]（左），B2 x[52-101]（右）。
    #[test]
    fn test_v3_vertical_lr_two_blocks() {
        let r = compute_vertical_block_flow(&[(50.0, 150.0), (50.0, 150.0)], WritingModeValue::VerticalLr, 0.0);
        assert!((r.content_width - 100.0).abs() < 0.5);
        assert!((r.content_height - 150.0).abs() < 0.5);
        // B1 左（x=0），B2 右（x=50）。
        assert!((r.child_offsets[0].0).abs() < 0.5, "B1.x {}", r.child_offsets[0].0);
        assert!(
            (r.child_offsets[1].0 - 50.0).abs() < 0.5,
            "B2.x {}",
            r.child_offsets[1].0
        );
    }

    /// rl 三子：验证 right-to-left 累计（content_width=150，B1 x=100/B2 x=50/B3 x=0）。
    #[test]
    fn test_vertical_rl_three_blocks() {
        let r = compute_vertical_block_flow(
            &[(50.0, 100.0), (50.0, 100.0), (50.0, 100.0)],
            WritingModeValue::VerticalRl,
            0.0,
        );
        assert!((r.content_width - 150.0).abs() < 0.5);
        assert!((r.content_height - 100.0).abs() < 0.5);
        let xs: Vec<f32> = r.child_offsets.iter().map(|(x, _)| *x).collect();
        assert!((xs[0] - 100.0).abs() < 0.5 && (xs[1] - 50.0).abs() < 0.5 && xs[2].abs() < 0.5);
    }

    /// gap 非零：content_width 含 (n−1)×gap，子位置含累计 gap。
    #[test]
    fn test_vertical_lr_with_gap() {
        let r = compute_vertical_block_flow(&[(50.0, 100.0), (50.0, 100.0)], WritingModeValue::VerticalLr, 10.0);
        assert!(
            (r.content_width - 110.0).abs() < 0.5,
            "content_width {}",
            r.content_width
        );
        assert!((r.child_offsets[0].0).abs() < 0.5);
        assert!(
            (r.child_offsets[1].0 - 60.0).abs() < 0.5,
            "B2.x with gap {}",
            r.child_offsets[1].0
        );
    }

    /// content_height = max（非 sum）。
    #[test]
    fn test_content_height_is_max() {
        let r = compute_vertical_block_flow(&[(50.0, 100.0), (50.0, 200.0)], WritingModeValue::VerticalRl, 0.0);
        assert!((r.content_height - 200.0).abs() < 0.5);
    }

    /// 空子：零宽高，无 panic。
    #[test]
    fn test_empty_children() {
        let r = compute_vertical_block_flow(&[], WritingModeValue::VerticalRl, 0.0);
        assert!(r.child_offsets.is_empty());
        assert_eq!(r.content_width, 0.0);
        assert_eq!(r.content_height, 0.0);
    }

    // ── Phase 2 接线（apply_inner）测试 ───────────────────────────────
    // 用真实 Document 取 NodeId，构造 LayoutBox 树模拟 R1541 V2/V3 ground truth，
    // 验证 apply_inner 把 taffy 的对角堆叠重定位到 chromium 正确的水平 block-flow。

    use zero_css_parser::values::DisplayValue;
    use zero_css_parser::values::LengthValue;
    use zero_dom::Document;

    /// 构造一个 vertical 容器 + 2 个 50×150 block 子（border 2px，无 margin），
    /// writing_mode 由参数指定。返回 (container_box, styles)。
    fn build_v2v3_tree(wm: WritingModeValue) -> (LayoutBox, HashMap<zero_dom::NodeId, ComputedStyle>) {
        let mut doc = Document::new();
        let container_id = doc.create_element("div");
        let b1 = doc.create_element("div");
        let b2 = doc.create_element("div");

        let mut styles = HashMap::new();
        let mut cs = ComputedStyle::default();
        cs.display = DisplayValue::Block;
        cs.writing_mode = wm.clone();
        styles.insert(container_id, cs);
        let mut bs = ComputedStyle::default();
        bs.display = DisplayValue::Block;
        bs.width = LengthValue::Px(50.0);
        bs.height = LengthValue::Px(150.0);
        styles.insert(b1, bs.clone());
        styles.insert(b2, bs);

        let mut container = LayoutBox::default();
        container.node_id = Some(container_id);
        container.writing_mode = wm;
        container.border_left = 2.0;
        container.border_right = 2.0;
        container.width = 800.0; // taffy 拉伸到满宽（待修正）
        container.content_width = 796.0;

        for id in [b1, b2] {
            let mut child = LayoutBox::default();
            child.node_id = Some(id);
            child.writing_mode = WritingModeValue::HorizontalTb;
            child.width = 50.0;
            child.height = 150.0;
            // 模拟 taffy 对角堆叠：B2 既右移又下移（R1541 V2 ZW 实测）。
            container.children.push(child);
        }
        // 给 B2 一个错误的「对角」初值，验证 apply_inner 覆盖之。
        container.children[1].x = 50.0;
        container.children[1].y = 150.0;

        (container, styles)
    }

    /// V2 vertical-rl：apply_inner 后 B1 右（x≈50）、B2 左（x≈0）、同 y=0，
    /// 容器物理 width 修正为 Σ(100) + frame(4) = 104。
    #[test]
    fn test_apply_inner_v2_vertical_rl() {
        let (mut container, styles) = build_v2v3_tree(WritingModeValue::VerticalRl);
        apply_inner(
            &mut container,
            &styles,
            &WritingModeValue::HorizontalTb,
            false,
            &mut Vec::new(),
            true,
            false,
            true,
        );
        let b1 = &container.children[0];
        let b2 = &container.children[1];
        assert!((b1.x - 50.0).abs() < 0.5, "B1.x 右侧应≈50，实 {}", b1.x);
        assert!(b2.x.abs() < 0.5, "B2.x 左侧应≈0，实 {}", b2.x);
        assert!(b1.y.abs() < 0.5 && b2.y.abs() < 0.5, "同 y=0（{} {}）", b1.y, b2.y);
        assert!(
            (container.width - 104.0).abs() < 0.5,
            "容器 width 应≈104，实 {}",
            container.width
        );
        assert!(
            (container.content_width - 100.0).abs() < 0.5,
            "content_width 应≈100，实 {}",
            container.content_width
        );
    }

    /// V3 vertical-lr：apply_inner 后 B1 左（x≈0）、B2 右（x≈50）、同 y=0。
    #[test]
    fn test_apply_inner_v3_vertical_lr() {
        let (mut container, styles) = build_v2v3_tree(WritingModeValue::VerticalLr);
        apply_inner(
            &mut container,
            &styles,
            &WritingModeValue::HorizontalTb,
            false,
            &mut Vec::new(),
            true,
            false,
            true,
        );
        let b1 = &container.children[0];
        let b2 = &container.children[1];
        assert!(b1.x.abs() < 0.5, "B1.x 左侧应≈0，实 {}", b1.x);
        assert!((b2.x - 50.0).abs() < 0.5, "B2.x 右侧应≈50，实 {}", b2.x);
        assert!(b1.y.abs() < 0.5 && b2.y.abs() < 0.5, "同 y=0");
    }

    /// gate：HorizontalTb 容器不触发（apply_inner 应 no-op）。
    #[test]
    fn test_apply_inner_skips_horizontal_container() {
        let (mut container, styles) = build_v2v3_tree(WritingModeValue::HorizontalTb);
        // build 用 HorizontalTb 时容器非 vertical，apply_inner 应早返回不改 B2 对角初值。
        apply_inner(
            &mut container,
            &styles,
            &WritingModeValue::HorizontalTb,
            false,
            &mut Vec::new(),
            true,
            false,
            true,
        );
        assert_eq!(container.children[1].x, 50.0, "HorizontalTb 容器不应被改");
        assert_eq!(container.width, 800.0, "HorizontalTb 容器 width 不变");
    }

    /// gate：正交单子容器 R4440 起**触发** width 修正（single_child_orthog_ok 放开，
    /// taffy junk ml 丢失域——vlr-017 驱动）；width = Σ outer + frame = 50 + 4。
    #[test]
    fn test_apply_inner_restacks_single_block_child() {
        let (mut container, styles) = build_v2v3_tree(WritingModeValue::VerticalRl);
        container.children.truncate(1); // 仅留 B1
        apply_inner(
            &mut container,
            &styles,
            &WritingModeValue::HorizontalTb,
            false,
            &mut Vec::new(),
            true,
            false,
            true,
        );
        assert_eq!(container.width, 54.0, "正交单子 width 修正＝折叠 Σ（R4440 放开）");
    }

    /// gate：abspos 容器不触发（vrl-009 回归实证，§10.3.7 shrink-to-fit 自有尺寸）。
    #[test]
    fn test_apply_inner_skips_abspos_container() {
        // R4439 订正：width Auto 的 vertical abs-pos 容器**不再跳过**——taffy 绝对定位
        // 路径不经 §7.1 轴交换，块级子须 RTL 重排 + 子高钳容器 content_height +
        // 容器宽收缩（block-flow-direction-vrl-009 驱动）。
        let (mut container, styles) = build_v2v3_tree(WritingModeValue::VerticalRl);
        container.is_absolute = true;
        container.content_height = 150.0;
        apply_inner(
            &mut container,
            &styles,
            &WritingModeValue::HorizontalTb,
            false,
            &mut Vec::new(),
            true,
            false,
            true,
        );
        // B1（DOM 首）右起：B1.x > B2.x（RTL），容器宽 = Σ 子宽 + frame = 104。
        assert!(
            container.children[0].x > container.children[1].x,
            "abspos 容器块级子应 RTL 重排（B1.x {} 应 > B2.x {}）",
            container.children[0].x,
            container.children[1].x
        );
        assert!(
            (container.width - 104.0).abs() < 0.5,
            "abspos 容器 width 应收缩到 Σ 子宽 + frame = 104，got {}",
            container.width
        );
        assert!(
            (container.children[0].height - 150.0).abs() < 0.5,
            "子物理高应钳到容器 content_height=150，got {}",
            container.children[0].height
        );
    }

    /// R4439 gate 负例：definite width 的 abs-pos 容器维持跳过（宽改写仅 Auto 语义合法）。
    #[test]
    fn test_apply_inner_skips_abspos_definite_width() {
        let (mut container, mut styles) = build_v2v3_tree(WritingModeValue::VerticalRl);
        if let Some(id) = container.node_id {
            if let Some(s) = styles.get_mut(&id) {
                s.width = LengthValue::Px(400.0);
            }
        }
        container.is_absolute = true;
        apply_inner(
            &mut container,
            &styles,
            &WritingModeValue::HorizontalTb,
            false,
            &mut Vec::new(),
            true,
            false,
            true,
        );
        assert_eq!(container.children[1].x, 50.0, "definite-width abspos 容器不应被改");
        assert_eq!(container.width, 800.0, "definite-width abspos 容器 width 不变");
    }

    /// gate：table-cell 容器不触发（vlr-018 回归实证，table 布局自有算法）。
    #[test]
    fn test_apply_inner_skips_table_cell_container() {
        // R4441 订正：vertical table-cell（RL/LR）**不再排除**——R1844 时代的 LR 排除
        //（vlr-018/020 +5.83pp 回归）经 R4436/R4439/R4440 后前提失效，全量 A/B 净零翻转
        // 零回归且 vlr-018/slr-058 各 −15pp。断言 vlr table-cell 现走 restack（宽收缩）。
        let (mut container, mut styles) = build_v2v3_tree(WritingModeValue::VerticalLr);
        if let Some(id) = container.node_id {
            if let Some(s) = styles.get_mut(&id) {
                s.display = DisplayValue::TableCell;
            }
        }
        apply_inner(
            &mut container,
            &styles,
            &WritingModeValue::HorizontalTb,
            false,
            &mut Vec::new(),
            true,
            false,
            true,
        );
        assert!(
            (container.width - 104.0).abs() < 0.5,
            "vertical table-cell 容器应 restack 收缩到 Σ 子宽 + frame = 104，got {}",
            container.width
        );

        // gate 负例：horizontal-tb table-cell 仍排除（非竖排帧）。
        let (mut h_container, mut h_styles) = build_v2v3_tree(WritingModeValue::HorizontalTb);
        if let Some(id) = h_container.node_id {
            if let Some(s) = h_styles.get_mut(&id) {
                s.display = DisplayValue::TableCell;
            }
        }
        apply_inner(
            &mut h_container,
            &h_styles,
            &WritingModeValue::HorizontalTb,
            false,
            &mut Vec::new(),
            true,
            false,
            true,
        );
        assert_eq!(h_container.width, 800.0, "horizontal table-cell 容器 width 不变");
    }

    /// R4465 订正：pct-margin 子不再跳过整容器——taffy 侧百分比基已按 §7.2 换
    /// 物理高（ZW_VM_PCT_INLINE_BASE，converter 置位），restack 列序修复可达
    ///（percent-margin-vrl-004/006 chrome oracle 逐位吻合）。旧「跳过整容器」
    /// 行为仅 kill-switch（ZW_VM_PCT_RESTACK=0 或 INLINE_BASE=0）保留，独立 bin
    /// 钉见 tests/r4465_pct_margin_vrl_basis_kill_switch.rs。
    #[test]
    fn test_apply_inner_restacks_percent_margin_children() {
        let (mut container, mut styles) = build_v2v3_tree(WritingModeValue::VerticalRl);
        // 给 B2 加一个百分比 margin（gate 判据；restack 用 LayoutBox 已解析 margin）。
        if let Some(id) = container.children[1].node_id {
            if let Some(s) = styles.get_mut(&id) {
                s.margin_top = LengthValue::Percentage(12.5);
            }
        }
        apply_inner(
            &mut container,
            &styles,
            &WritingModeValue::HorizontalTb,
            false,
            &mut Vec::new(),
            true,
            false,
            true,
        );
        // 容器照常 restack：RTL 列序（B1 右起），width 收缩到 Σ 子宽 + frame = 104。
        assert!(
            container.children[0].x > container.children[1].x,
            "percent-margin 容器块级子应 RTL 重排（B1.x {} 应 > B2.x {}）",
            container.children[0].x,
            container.children[1].x
        );
        assert!(
            (container.width - 104.0).abs() < 0.5,
            "percent-margin 容器 width 应收缩到 Σ 子宽 + frame = 104，got {}",
            container.width
        );
    }

    // ── Phase 2 layout-time sizing（apply_vertical_block_flow_sizing_inner）测试 ──
    // 验证两阶段 sizing 把 vertical 容器的 Auto 维度喂回 taffy（width=Σ / height=max），
    // 且尊重 definite 维度（不覆盖 height:8em 等）。

    use taffy::TaffyTree;

    /// sizing 测试夹具：taffy 树 + LayoutBox + dom_to_taffy + styles + container NodeId。
    struct SizingFixture {
        taffy: TaffyTree<zero_dom::NodeId>,
        container: LayoutBox,
        dom_to_taffy: HashMap<zero_dom::NodeId, taffy::NodeId>,
        styles: HashMap<zero_dom::NodeId, ComputedStyle>,
        container_id: zero_dom::NodeId,
    }

    /// 构造 taffy 树 + LayoutBox + dom_to_taffy，模拟 vertical-rl 容器（width/height Auto）
    /// 含 2 个 50×150 block 子（border 2px 左右）。container_style_height 控制 height 维度。
    fn build_sizing_fixture(wm: WritingModeValue, container_height: LengthValue) -> SizingFixture {
        let mut doc = Document::new();
        let container_id = doc.create_element("div");
        let b1 = doc.create_element("div");
        let b2 = doc.create_element("div");

        let mut styles = HashMap::new();
        let mut cs = ComputedStyle::default();
        cs.display = DisplayValue::Block;
        cs.writing_mode = wm.clone();
        cs.width = LengthValue::Auto;
        cs.height = container_height;
        styles.insert(container_id, cs);
        let mut bs = ComputedStyle::default();
        bs.display = DisplayValue::Block;
        bs.width = LengthValue::Px(50.0);
        bs.height = LengthValue::Px(150.0);
        styles.insert(b1, bs.clone());
        styles.insert(b2, bs);

        // taffy 树：2 leaf 子 + 1 容器（with_children）。
        let mut taffy_tree: TaffyTree<zero_dom::NodeId> = TaffyTree::new();
        let b1_t = taffy_tree.new_leaf_with_context(taffy::Style::default(), b1).unwrap();
        let b2_t = taffy_tree.new_leaf_with_context(taffy::Style::default(), b2).unwrap();
        let container_t = taffy_tree
            .new_with_children(taffy::Style::default(), &[b1_t, b2_t])
            .unwrap();
        let mut dom_to_taffy = HashMap::new();
        dom_to_taffy.insert(container_id, container_t);
        dom_to_taffy.insert(b1, b1_t);
        dom_to_taffy.insert(b2, b2_t);

        // LayoutBox 树（模拟第一趟 taffy：容器 800 宽 / Σ=300 高堆叠，子 50×150）。
        let mut container = LayoutBox::default();
        container.node_id = Some(container_id);
        container.writing_mode = wm;
        container.border_left = 2.0;
        container.border_right = 2.0;
        container.width = 800.0;
        container.height = 300.0; // taffy vertical-stack Σ
        container.content_width = 796.0;
        for id in [b1, b2] {
            let mut child = LayoutBox::default();
            child.node_id = Some(id);
            child.writing_mode = WritingModeValue::HorizontalTb;
            child.width = 50.0;
            child.height = 150.0;
            container.children.push(child);
        }

        SizingFixture {
            taffy: taffy_tree,
            container,
            dom_to_taffy,
            styles,
            container_id,
        }
    }

    /// Auto w/h + height_enabled：sizing 把容器 width→Σ(100)+frame(4)=104、
    /// height→max(150)+frame(0)=150 喂回 taffy。
    #[test]
    fn test_sizing_sets_auto_dimensions() {
        let mut f = build_sizing_fixture(WritingModeValue::VerticalRl, LengthValue::Auto);
        let changed =
            apply_vertical_block_flow_sizing_inner(&mut f.taffy, &f.container, &f.dom_to_taffy, &f.styles, true, false);
        assert!(changed, "Auto 容器应触发 sizing");
        let size = f.taffy.style(f.dom_to_taffy[&f.container_id]).unwrap().size;
        // Dimension 是 newtype struct，用相等比较（length/auto 构造子）。
        assert_eq!(
            size.width,
            taffy::style::Dimension::length(104.0),
            "width 应=Σ(100)+frame(4)=104"
        );
        assert_eq!(
            size.height,
            taffy::style::Dimension::length(150.0),
            "height 应=max(150)+frame(0)=150"
        );
    }

    /// definite height（height:8em→Px）：sizing **不覆盖** height（保留 definite），仅覆盖 width。
    #[test]
    fn test_sizing_respects_definite_height() {
        let mut f = build_sizing_fixture(WritingModeValue::VerticalRl, LengthValue::Px(80.0));
        let changed =
            apply_vertical_block_flow_sizing_inner(&mut f.taffy, &f.container, &f.dom_to_taffy, &f.styles, true, false);
        assert!(changed, "width Auto 仍应触发 sizing");
        let size = f.taffy.style(f.dom_to_taffy[&f.container_id]).unwrap().size;
        // width 被设为 Σ+frame；height 保持 Auto（definite Px 不覆盖）。
        assert_eq!(size.width, taffy::style::Dimension::length(104.0), "width 应≈104");
        assert_eq!(
            size.height,
            taffy::style::Dimension::auto(),
            "definite height 不应被覆盖（应保持 Auto 由 taffy 按 definite style 解析）"
        );
    }

    /// height_enabled=false（default）：width-only，不设 height（避 float/inline-block 回归）。
    #[test]
    fn test_sizing_width_only_when_height_disabled() {
        let mut f = build_sizing_fixture(WritingModeValue::VerticalRl, LengthValue::Auto);
        let changed = apply_vertical_block_flow_sizing_inner(
            &mut f.taffy,
            &f.container,
            &f.dom_to_taffy,
            &f.styles,
            false,
            false,
        );
        assert!(changed, "width Auto 应触发 sizing");
        let size = f.taffy.style(f.dom_to_taffy[&f.container_id]).unwrap().size;
        assert_eq!(size.width, taffy::style::Dimension::length(104.0), "width 应≈104");
        assert_eq!(
            size.height,
            taffy::style::Dimension::auto(),
            "height_disabled 时 height 保持 Auto"
        );
    }

    /// env kill-switch：`ZW_VERTICAL_BLOCK_FLOW_LAYOUT=0` 禁用 sizing（default-on，=0 关闭）。
    #[test]
    fn test_sizing_env_kill_switch() {
        // env 操作在 edition 2024 为 unsafe。SAFETY: 测试串行段，set 后立即读。
        unsafe {
            std::env::set_var("ZW_VERTICAL_BLOCK_FLOW_LAYOUT", "0");
        }
        let mut f = build_sizing_fixture(WritingModeValue::VerticalRl, LengthValue::Auto);
        let changed = apply_vertical_block_flow_sizing(&mut f.taffy, &f.container, &f.dom_to_taffy, &f.styles);
        assert!(!changed, "kill-switch=0 时不应触发 sizing");
        unsafe {
            std::env::remove_var("ZW_VERTICAL_BLOCK_FLOW_LAYOUT");
        }
    }

    /// R5455：vrl 根锚定右移量对视口-CB abspos 盒等量回退（background-position-vrl-018
    /// @12.50% 形态直钉）。018 实测链：html(427, w=373) > body(静态, b.x=8) >
    /// abs 绿条(b.x=427 双计态，paint 854 出视口)。修正后 abs/fixed 盒 b.x −= 427；
    /// positioned 祖先 CB 的 abs 盒不动（CB 随 restack 同帧移动）；abs 盒的静态后代
    /// 坐标不变（随父整体平移）。
    #[test]
    fn test_refix_icb_abspos_x_after_vrl_anchor() {
        use zero_css_parser::values::PositionValue;

        let mut styles = HashMap::new();
        let rel_id = NodeId::default();
        styles.insert(
            rel_id,
            ComputedStyle {
                position: PositionValue::Relative,
                ..Default::default()
            },
        );

        // 流内 div（body 直接子，静态）。
        let mut in_flow = LayoutBox::default();
        in_flow.x = 0.0;
        // abs 绿条（018 形态：b.x=427 = taffy 静态父帧解析值，含根锚 delta 双计）。
        let mut abs_bar = LayoutBox::default();
        abs_bar.x = 427.0;
        abs_bar.is_absolute = true;
        // abs 盒内静态后代（应随父平移，自身 b.x 不动）。
        let mut abs_child = LayoutBox::default();
        abs_child.x = 5.0;
        abs_bar.children.push(abs_child);
        // fixed 条（同域回退）。
        let mut fixed_bar = LayoutBox::default();
        fixed_bar.x = 611.0;
        fixed_bar.is_fixed = true;
        // positioned 祖先（relative）> 其 CB 域 abs 盒（不应回退）。
        let mut rel_ancestor = LayoutBox::default();
        rel_ancestor.x = 40.0;
        rel_ancestor.node_id = Some(rel_id);
        let mut abs_under_rel = LayoutBox::default();
        abs_under_rel.x = 300.0;
        abs_under_rel.is_absolute = true;
        rel_ancestor.children.push(abs_under_rel);

        let mut body = LayoutBox::default();
        body.x = 8.0;
        body.children.push(in_flow);
        body.children.push(abs_bar);
        body.children.push(fixed_bar);
        body.children.push(rel_ancestor);

        let mut root = LayoutBox::default();
        root.writing_mode = WritingModeValue::VerticalRl;
        root.x = 427.0;
        root.width = 373.0;
        root.children.push(body);

        refix_icb_abspos_x_after_vrl_anchor(&mut root, &styles, 427.0);

        let body = &root.children[0];
        assert_eq!(body.x, 8.0, "静态链盒不动");
        let abs_bar = &body.children[1];
        assert_eq!(abs_bar.x, 0.0, "视口-CB abs 盒回退 −427（427→0，paint 427 不再双计）");
        assert_eq!(abs_bar.children[0].x, 5.0, "abs 盒静态后代自身坐标不变（随父整体平移）");
        assert_eq!(body.children[2].x, 184.0, "fixed 盒同域回退（611→184）");
        let rel_ancestor = &body.children[3];
        assert_eq!(rel_ancestor.x, 40.0, "positioned 祖先盒不动");
        assert_eq!(
            rel_ancestor.children[0].x, 300.0,
            "positioned-CB 域 abs 盒不回退（CB 随 restack 同帧移动，回退会过度修正）"
        );
    }
}
